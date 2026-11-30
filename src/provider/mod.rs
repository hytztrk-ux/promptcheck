//! Talking to model APIs: request building, response parsing, retries.
//!
//! Each API shape has a `prepare` function (request → URL, headers, JSON body)
//! and a `parse` function (JSON body → text and usage), both free of I/O so
//! they are easy to test. [`send`] does the HTTP part with timeouts and
//! retries.

pub mod anthropic;
pub mod gemini;
pub mod openai;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::config::{Message, Provider, ProviderKind};

/// Longest wait between two attempts, whatever `Retry-After` says.
pub const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

/// A rendered request, independent of the API shape.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
    pub temperature: Option<f64>,
    pub max_tokens: u32,
}

/// Token counts as reported by the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: Option<u64>,
    pub output: Option<u64>,
}

impl Usage {
    pub fn total(&self) -> Option<u64> {
        match (self.input, self.output) {
            (Some(a), Some(b)) => Some(a + b),
            _ => None,
        }
    }
}

/// The useful part of a response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    pub text: String,
    pub usage: Option<Usage>,
    pub finish_reason: Option<String>,
}

/// An HTTP request ready to send. `headers` may contain secrets.
pub struct Prepared {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

pub fn prepare(provider: &Provider, model: &str, req: &ChatRequest) -> Prepared {
    let mut p = match provider.kind {
        ProviderKind::OpenAi => openai::prepare(provider, model, req),
        ProviderKind::Anthropic => anthropic::prepare(provider, model, req),
        ProviderKind::Gemini => gemini::prepare(provider, model, req),
    };
    for (k, v) in &provider.headers {
        p.headers.retain(|(name, _)| !name.eq_ignore_ascii_case(k));
        p.headers.push((k.clone(), v.clone()));
    }
    p
}

pub fn parse(kind: ProviderKind, body: &Value) -> Result<Completion, String> {
    match kind {
        ProviderKind::OpenAi => openai::parse(body),
        ProviderKind::Anthropic => anthropic::parse(body),
        ProviderKind::Gemini => gemini::parse(body),
    }
}

/// Cache key: API shape, endpoint, model and the exact request body, plus
/// the repeat index. Headers (and so keys) are not part of it.
pub fn cache_key(provider: &Provider, model: &str, body: &Value, attempt: u32) -> String {
    let mut h = Sha256::new();
    h.update(b"promptcheck-cache-v1\n");
    h.update(provider.kind.as_str().as_bytes());
    h.update(b"\n");
    h.update(provider.base_url.as_bytes());
    h.update(b"\n");
    h.update(model.as_bytes());
    h.update(b"\n");
    // serde_json maps are sorted by key, so this is canonical.
    h.update(body.to_string().as_bytes());
    h.update(format!("\n{attempt}").as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Replace every secret in `text` with `***`.
pub fn scrub(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_owned();
    for s in secrets {
        if !s.is_empty() {
            out = out.replace(s, "***");
        }
    }
    out
}

/// Pull a readable message out of an error body (`{"error": {"message": ..}}`
/// is common to all three APIs), or fall back to the start of the body.
pub fn error_detail(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        let msg = v
            .get("error")
            .and_then(|e| e.get("message").or(Some(e)))
            .and_then(Value::as_str)
            .or_else(|| v.get("message").and_then(Value::as_str));
        if let Some(m) = msg {
            return shorten(m, 300);
        }
    }
    shorten(body.trim(), 200)
}

pub fn shorten(s: &str, max: usize) -> String {
    let s = s.replace(['\n', '\r'], " ");
    if s.chars().count() <= max {
        s
    } else {
        let mut t: String = s.chars().take(max).collect();
        t.push('…');
        t
    }
}

/// A failed call, after all retries.
#[derive(Debug, Clone)]
pub struct CallError {
    /// Human readable, secrets removed.
    pub message: String,
    pub attempts: u32,
}

/// A successful call.
#[derive(Debug, Clone)]
pub struct CallOk {
    pub completion: Completion,
    /// Duration of the successful attempt only.
    pub latency: Duration,
    pub attempts: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub timeout: Duration,
    pub retries: u32,
    pub base_delay: Duration,
}

enum Failure {
    Retry(String, Option<Duration>),
    Fatal(String),
}

pub fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("promptcheck/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("cannot create HTTP client: {e}"))
}

/// Send `prepared`, retrying on 408, 409, 429, 5xx, timeouts and connection
/// errors. 4xx errors other than those, and unreadable bodies, are not
/// retried.
pub async fn send(
    client: &reqwest::Client,
    provider: &Provider,
    prepared: &Prepared,
    policy: RetryPolicy,
) -> Result<CallOk, CallError> {
    let secrets = provider.secrets();
    let max_attempts = policy.retries + 1;
    let mut attempt = 0;
    loop {
        attempt += 1;
        let started = Instant::now();
        let outcome = send_once(client, provider.kind, prepared, policy.timeout).await;
        let latency = started.elapsed();
        let failure = match outcome {
            Ok(completion) => {
                return Ok(CallOk {
                    completion,
                    latency,
                    attempts: attempt,
                })
            }
            Err(f) => f,
        };
        match failure {
            Failure::Fatal(msg) => {
                return Err(CallError {
                    message: scrub(&msg, &secrets),
                    attempts: attempt,
                })
            }
            Failure::Retry(msg, retry_after) => {
                if attempt >= max_attempts {
                    let msg = if attempt > 1 {
                        format!("{msg} (gave up after {attempt} attempts)")
                    } else {
                        msg
                    };
                    return Err(CallError {
                        message: scrub(&msg, &secrets),
                        attempts: attempt,
                    });
                }
                let backoff = policy
                    .base_delay
                    .saturating_mul(1u32 << (attempt - 1).min(16));
                let wait = retry_after.unwrap_or(backoff).min(MAX_RETRY_WAIT);
                tokio::time::sleep(wait).await;
            }
        }
    }
}

async fn send_once(
    client: &reqwest::Client,
    kind: ProviderKind,
    prepared: &Prepared,
    timeout: Duration,
) -> Result<Completion, Failure> {
    let mut rb = client
        .post(&prepared.url)
        .timeout(timeout)
        .header("content-type", "application/json")
        .body(prepared.body.to_string());
    for (k, v) in &prepared.headers {
        rb = rb.header(k.as_str(), v.as_str());
    }
    let resp = match rb.send().await {
        Ok(r) => r,
        Err(e) => return Err(transport_failure(&e, timeout)),
    };
    let status = resp.status();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let text = match resp.text().await {
        Ok(t) => t,
        Err(e) => return Err(transport_failure(&e, timeout)),
    };
    if !status.is_success() {
        let reason = status.canonical_reason().unwrap_or("");
        let msg = format!("HTTP {} {reason}: {}", status.as_u16(), error_detail(&text));
        let code = status.as_u16();
        return Err(match code {
            408 | 409 | 429 | 500..=599 => Failure::Retry(msg, retry_after),
            401 | 403 => Failure::Fatal(format!("{msg} (check the API key)")),
            _ => Failure::Fatal(msg),
        });
    }
    let body: Value = serde_json::from_str(&text).map_err(|e| {
        Failure::Fatal(format!(
            "malformed response: not JSON ({e}): {}",
            shorten(text.trim(), 120)
        ))
    })?;
    parse(kind, &body).map_err(|e| Failure::Fatal(format!("malformed response: {e}")))
}

fn transport_failure(e: &reqwest::Error, timeout: Duration) -> Failure {
    if e.is_timeout() {
        Failure::Retry(
            format!("timed out after {}", crate::report::fmt_duration(timeout)),
            None,
        )
    } else if e.is_connect() {
        Failure::Retry(format!("connection failed: {}", root_cause(e)), None)
    } else {
        Failure::Retry(format!("request failed: {}", root_cause(e)), None)
    }
}

fn root_cause(e: &(dyn std::error::Error + 'static)) -> String {
    let mut cur = e;
    while let Some(next) = cur.source() {
        cur = next;
    }
    cur.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Role;
    use serde_json::json;

    fn provider(kind: ProviderKind, base: &str) -> Provider {
        Provider {
            name: "p".into(),
            kind,
            base_url: base.into(),
            api_key: Some("sk-secret-value".into()),
            headers: vec![],
            max_tokens_field: "max_tokens".into(),
            anthropic_version: "2023-06-01".into(),
        }
    }

    fn request() -> ChatRequest {
        ChatRequest {
            messages: vec![
                Message {
                    role: Role::System,
                    content: "Be brief.".into(),
                },
                Message {
                    role: Role::User,
                    content: "Hi".into(),
                },
                Message {
                    role: Role::Assistant,
                    content: "Hello".into(),
                },
                Message {
                    role: Role::User,
                    content: "Capital of France?".into(),
                },
            ],
            temperature: Some(0.0),
            max_tokens: 64,
        }
    }

    fn header<'a>(p: &'a Prepared, name: &str) -> Option<&'a str> {
        p.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn openai_request_shape() {
        let p = prepare(
            &provider(ProviderKind::OpenAi, "http://h/v1"),
            "m1",
            &request(),
        );
        assert_eq!(p.url, "http://h/v1/chat/completions");
        assert_eq!(header(&p, "authorization"), Some("Bearer sk-secret-value"));
        assert_eq!(p.body["model"], "m1");
        assert_eq!(p.body["max_tokens"], 64);
        assert_eq!(p.body["messages"][0]["role"], "system");
        assert_eq!(p.body["messages"].as_array().unwrap().len(), 4);

        let mut prov = provider(ProviderKind::OpenAi, "http://h/v1");
        prov.max_tokens_field = "max_completion_tokens".into();
        prov.api_key = None;
        let p = prepare(&prov, "m1", &request());
        assert_eq!(p.body["max_completion_tokens"], 64);
        assert!(p.body.get("max_tokens").is_none());
        assert!(header(&p, "authorization").is_none());
    }

    #[test]
    fn anthropic_request_shape() {
        let p = prepare(
            &provider(ProviderKind::Anthropic, "http://h"),
            "m2",
            &request(),
        );
        assert_eq!(p.url, "http://h/v1/messages");
        assert_eq!(header(&p, "x-api-key"), Some("sk-secret-value"));
        assert_eq!(header(&p, "anthropic-version"), Some("2023-06-01"));
        assert_eq!(p.body["system"], "Be brief.");
        assert_eq!(p.body["messages"].as_array().unwrap().len(), 3);
        assert_eq!(p.body["messages"][1]["role"], "assistant");
        let p = prepare(
            &provider(ProviderKind::Anthropic, "http://h/v1"),
            "m2",
            &request(),
        );
        assert_eq!(p.url, "http://h/v1/messages");
    }

    #[test]
    fn gemini_request_shape() {
        let p = prepare(
            &provider(ProviderKind::Gemini, "http://h"),
            "models/m3",
            &request(),
        );
        assert_eq!(p.url, "http://h/v1beta/models/m3:generateContent");
        assert!(!p.url.contains("sk-secret"));
        assert_eq!(header(&p, "x-goog-api-key"), Some("sk-secret-value"));
        assert_eq!(p.body["systemInstruction"]["parts"][0]["text"], "Be brief.");
        assert_eq!(p.body["contents"][1]["role"], "model");
        assert_eq!(p.body["generationConfig"]["maxOutputTokens"], 64);
    }

    #[test]
    fn custom_headers_override_defaults() {
        let mut prov = provider(ProviderKind::OpenAi, "http://h/v1");
        prov.headers = vec![("Authorization".into(), "Token other".into())];
        let p = prepare(&prov, "m", &request());
        let auth: Vec<_> = p
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .collect();
        assert_eq!(auth.len(), 1);
        assert_eq!(auth[0].1, "Token other");
    }

    #[test]
    fn parses_the_three_response_shapes() {
        let c = parse(
            ProviderKind::OpenAi,
            &json!({"choices": [{"message": {"role": "assistant", "content": "Paris"}, "finish_reason": "stop"}],
                    "usage": {"prompt_tokens": 12, "completion_tokens": 2}}),
        )
        .unwrap();
        assert_eq!(c.text, "Paris");
        assert_eq!(c.usage.unwrap().total(), Some(14));
        assert_eq!(c.finish_reason.as_deref(), Some("stop"));

        let c = parse(
            ProviderKind::Anthropic,
            &json!({"content": [{"type": "text", "text": "Par"}, {"type": "text", "text": "is"}],
                    "stop_reason": "end_turn", "usage": {"input_tokens": 10, "output_tokens": 3}}),
        )
        .unwrap();
        assert_eq!(c.text, "Paris");
        assert_eq!(c.usage.unwrap().input, Some(10));

        let c = parse(
            ProviderKind::Gemini,
            &json!({"candidates": [{"content": {"parts": [{"text": "thinking", "thought": true}, {"text": "Paris"}]},
                    "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 8, "candidatesTokenCount": 1}}),
        )
        .unwrap();
        assert_eq!(c.text, "Paris");
        assert_eq!(c.usage.unwrap().output, Some(1));
    }

    #[test]
    fn missing_usage_is_none() {
        let c = parse(
            ProviderKind::OpenAi,
            &json!({"choices": [{"message": {"content": "x"}}]}),
        )
        .unwrap();
        assert!(c.usage.is_none());
    }

    #[test]
    fn malformed_bodies_are_errors() {
        assert!(parse(ProviderKind::OpenAi, &json!({"choices": []})).is_err());
        assert!(parse(
            ProviderKind::OpenAi,
            &json!({"choices": [{"message": {"content": null}}]})
        )
        .is_err());
        assert!(parse(ProviderKind::Anthropic, &json!({"content": []})).is_err());
        let e = parse(
            ProviderKind::Gemini,
            &json!({"promptFeedback": {"blockReason": "SAFETY"}}),
        )
        .unwrap_err();
        assert!(e.contains("SAFETY"));
    }

    #[test]
    fn error_details_and_scrubbing() {
        assert_eq!(
            error_detail(r#"{"error": {"message": "Invalid key sk-secret-value"}}"#),
            "Invalid key sk-secret-value"
        );
        assert_eq!(error_detail(r#"{"error": "nope"}"#), "nope");
        assert_eq!(error_detail("plain text\nbody"), "plain text body");
        assert_eq!(
            scrub("Invalid key sk-secret-value", &["sk-secret-value"]),
            "Invalid key ***"
        );
    }

    #[test]
    fn cache_key_ignores_secrets_but_not_the_request() {
        let a = provider(ProviderKind::OpenAi, "http://h/v1");
        let mut b = a.clone();
        b.api_key = Some("another-key".into());
        let body = prepare(&a, "m", &request()).body;
        assert_eq!(cache_key(&a, "m", &body, 0), cache_key(&b, "m", &body, 0));
        assert_ne!(cache_key(&a, "m", &body, 0), cache_key(&a, "m", &body, 1));
        assert_ne!(cache_key(&a, "m", &body, 0), cache_key(&a, "m2", &body, 0));
        let mut req = request();
        req.temperature = Some(0.5);
        let body2 = prepare(&a, "m", &req).body;
        assert_ne!(cache_key(&a, "m", &body, 0), cache_key(&a, "m", &body2, 0));
    }
}
