//! The three API shapes against local mock servers, including error paths:
//! 401, 429 with retry, 5xx, timeouts, malformed bodies, connection refused.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use serde_json::json;

const KEY: &str = "sk-mock-0123456789abcdef";

fn capital_test(models: &str) -> String {
    format!(
        r#"
[[test]]
name = "capital"
models = {models}
system = "Answer with one word."
prompt = "Capital of France?"
[[test.assert]]
type = "equals"
value = "Paris"
[[test.assert]]
type = "tokens"
max = 100
"#
    )
}

fn answer_paris(req: &Request) -> Reply {
    if req.last_user_text().contains("France") {
        Reply::answer(req, "Paris")
    } else {
        Reply::answer(req, "I don't know")
    }
}

#[test]
fn all_three_shapes_pass_and_send_the_right_request() {
    let server = MockServer::start(answer_paris);
    let config = format!(
        "{FAST_DEFAULTS}{}{}{}{}",
        provider_block("oa", "openai", &server.url("/v1"), Some("${OA_KEY}")),
        provider_block("an", "anthropic", &server.url(""), Some("${AN_KEY}")),
        provider_block("ge", "gemini", &server.url(""), Some("${GE_KEY}")),
        capital_test(r#"["oa", "an", "ge"]"#),
    );
    let p = Project::new(&config);
    let out = p.run_env(
        &["run", "--no-cache"],
        &[
            ("OA_KEY", "key-oa-1234"),
            ("AN_KEY", "key-an-1234"),
            ("GE_KEY", "key-ge-1234"),
        ],
    );
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(
        out.stdout().contains("3 passed, 0 failed, 0 errors"),
        "{out:?}"
    );

    let reqs = server.requests();
    assert_eq!(reqs.len(), 3);
    for r in &reqs {
        assert_eq!(r.method, "POST");
        assert_eq!(r.system_text(), "Answer with one word.");
        assert_eq!(r.last_user_text(), "Capital of France?");
        match r.shape() {
            Shape::OpenAi => {
                assert_eq!(r.path, "/v1/chat/completions");
                assert_eq!(r.header("authorization"), Some("Bearer key-oa-1234"));
                assert_eq!(r.json()["model"], "mock-oa");
                assert_eq!(r.json()["max_tokens"], 512);
            }
            Shape::Anthropic => {
                assert_eq!(r.path, "/v1/messages");
                assert_eq!(r.header("x-api-key"), Some("key-an-1234"));
                assert_eq!(r.header("anthropic-version"), Some("2023-06-01"));
                assert_eq!(r.json()["model"], "mock-an");
            }
            Shape::Gemini => {
                assert_eq!(r.path, "/v1beta/models/mock-ge:generateContent");
                assert_eq!(r.header("x-goog-api-key"), Some("key-ge-1234"));
                assert_eq!(r.json()["generationConfig"]["maxOutputTokens"], 512);
            }
            Shape::Unknown => panic!("unexpected path {}", r.path),
        }
        assert!(r
            .header("user-agent")
            .unwrap_or("")
            .starts_with("promptcheck/"));
    }
}

#[test]
fn unauthorized_is_not_retried_and_the_key_is_never_printed() {
    // The mock echoes the key back in its error message, as some APIs do.
    let server = MockServer::start(|req| {
        let key = req.header("x-api-key").unwrap_or("").to_owned();
        Reply::api_error(req, 401, &format!("invalid x-api-key: {key}"))
    });
    let config = format!(
        "{FAST_DEFAULTS}{}{}",
        provider_block("an", "anthropic", &server.url(""), Some("${AN_KEY}")),
        capital_test(r#"["an"]"#),
    );
    let p = Project::new(&config);
    for format in ["table", "json", "junit", "markdown"] {
        let out = p.run_env(
            &["run", "--no-cache", "--format", format],
            &[("AN_KEY", KEY)],
        );
        assert_eq!(out.code(), 3, "{out:?}");
        assert!(!out.all().contains(KEY), "key leaked in {format}: {out:?}");
        assert!(out.stdout().contains("401"), "{out:?}");
    }
    assert_eq!(server.count(), 4, "401 must not be retried");
    let out = p.run_env(&["run", "--no-cache"], &[("AN_KEY", KEY)]);
    assert!(out.stdout().contains("invalid x-api-key: ***"), "{out:?}");
    assert!(out.stdout().contains("check the API key"), "{out:?}");
}

#[test]
fn rate_limit_is_retried_honouring_retry_after() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let server = MockServer::start(move |req| {
        if c.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::api_error(req, 429, "slow down").header("retry-after", "0")
        } else {
            answer_paris(req)
        }
    });
    let config = format!(
        "{FAST_DEFAULTS}{}{}",
        provider_block("oa", "openai", &server.url("/v1"), None),
        capital_test(r#"["oa"]"#),
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache", "--format", "json"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert_eq!(server.count(), 2);
    let v: serde_json::Value = serde_json::from_str(&out.stdout()).unwrap();
    assert_eq!(v["results"][0]["runs"][0]["http_attempts"], 2);
}

#[test]
fn persistent_rate_limit_gives_up_after_the_configured_retries() {
    let server = MockServer::start(|req| Reply::api_error(req, 429, "quota exceeded"));
    let config = format!(
        "{FAST_DEFAULTS}{}{}",
        provider_block("ge", "gemini", &server.url(""), Some("k-1234")),
        capital_test(r#"["ge"]"#),
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 3, "{out:?}");
    assert_eq!(server.count(), 3, "1 attempt + 2 retries");
    let s = out.stdout();
    assert!(s.contains("HTTP 429"), "{s}");
    assert!(s.contains("quota exceeded"), "{s}");
    assert!(s.contains("gave up after 3 attempts"), "{s}");
}

#[test]
fn server_errors_are_retried() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let server = MockServer::start(move |req| {
        if c.fetch_add(1, Ordering::SeqCst) < 2 {
            Reply::raw(503, "upstream unavailable")
        } else {
            answer_paris(req)
        }
    });
    let config = format!(
        "{FAST_DEFAULTS}{}{}",
        provider_block("an", "anthropic", &server.url(""), Some("k-1234")),
        capital_test(r#"["an"]"#),
    );
    let out = Project::new(&config).run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert_eq!(server.count(), 3);
}

#[test]
fn timeouts_are_retried_then_reported() {
    let server = MockServer::start(|req| answer_paris(req).delay(Duration::from_millis(1500)));
    let config = format!(
        "[defaults]\nretries = 1\nretry_delay = \"10ms\"\ntimeout = \"300ms\"\n\n{}{}",
        provider_block("oa", "openai", &server.url("/v1"), None),
        capital_test(r#"["oa"]"#),
    );
    let out = Project::new(&config).run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 3, "{out:?}");
    assert_eq!(server.count(), 2);
    assert!(out.stdout().contains("timed out after 300 ms"), "{out:?}");
}

#[test]
fn malformed_bodies_are_errors_without_retry() {
    for (name, kind, base) in [
        ("oa", "openai", "/v1"),
        ("an", "anthropic", ""),
        ("ge", "gemini", ""),
    ] {
        for body in ["this is not json", r#"{"unexpected": true}"#] {
            let server = MockServer::start(move |_| Reply::raw(200, body));
            let config = format!(
                "{FAST_DEFAULTS}{}{}",
                provider_block(name, kind, &server.url(base), Some("k-1234")),
                capital_test(&format!("[\"{name}\"]")),
            );
            let out = Project::new(&config).run(&["run", "--no-cache"]);
            assert_eq!(out.code(), 3, "{kind}: {out:?}");
            assert!(
                out.stdout().contains("malformed response"),
                "{kind}: {out:?}"
            );
            assert_eq!(
                server.count(),
                1,
                "{kind}: malformed bodies are not retried"
            );
        }
    }
}

#[test]
fn connection_refused_is_an_error() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let config = format!(
        "[defaults]\nretries = 1\nretry_delay = \"10ms\"\n\n{}{}",
        provider_block("oa", "openai", &format!("http://127.0.0.1:{port}/v1"), None),
        capital_test(r#"["oa"]"#),
    );
    let out = Project::new(&config).run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 3, "{out:?}");
    assert!(out.stdout().contains("connection failed"), "{out:?}");
    assert!(out.stdout().contains("gave up after 2 attempts"), "{out:?}");
}

#[test]
fn custom_headers_and_max_completion_tokens() {
    let server = MockServer::start(answer_paris);
    let config = format!(
        r#"{FAST_DEFAULTS}
[[provider]]
name = "gw"
type = "openai"
base_url = "{}"
max_tokens_field = "max_completion_tokens"
headers = {{ "x-gateway-token" = "${{GW_TOKEN}}" }}

[[model]]
name = "gw"
provider = "gw"
model = "routed-model"
max_tokens = 64
{}"#,
        server.url("/v1"),
        capital_test(r#"["gw"]"#),
    );
    let out =
        Project::new(&config).run_env(&["run", "--no-cache"], &[("GW_TOKEN", "gw-secret-99")]);
    assert_eq!(out.code(), 0, "{out:?}");
    let r = &server.requests()[0];
    assert_eq!(r.header("x-gateway-token"), Some("gw-secret-99"));
    assert_eq!(r.header("authorization"), None);
    assert_eq!(r.json()["max_completion_tokens"], 64);
    assert!(r.json().get("max_tokens").is_none());
}

#[test]
fn provider_error_messages_are_extracted_for_each_shape() {
    for (name, kind, base) in [
        ("oa", "openai", "/v1"),
        ("an", "anthropic", ""),
        ("ge", "gemini", ""),
    ] {
        let server = MockServer::start(|req| Reply::api_error(req, 400, "model not found: mock"));
        let config = format!(
            "{FAST_DEFAULTS}{}{}",
            provider_block(name, kind, &server.url(base), Some("k-1234")),
            capital_test(&format!("[\"{name}\"]")),
        );
        let out = Project::new(&config).run(&["run", "--no-cache"]);
        assert_eq!(out.code(), 3, "{out:?}");
        assert!(out.stdout().contains("HTTP 400"), "{out:?}");
        assert!(out.stdout().contains("model not found: mock"), "{out:?}");
        assert_eq!(server.count(), 1);
    }
}

#[test]
fn gemini_blocked_prompt_is_reported() {
    let server = MockServer::start(|_| {
        Reply::json(200, json!({"promptFeedback": {"blockReason": "SAFETY"}}))
    });
    let config = format!(
        "{FAST_DEFAULTS}{}{}",
        provider_block("ge", "gemini", &server.url(""), Some("k-1234")),
        capital_test(r#"["ge"]"#),
    );
    let out = Project::new(&config).run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 3, "{out:?}");
    assert!(out.stdout().contains("blockReason: SAFETY"), "{out:?}");
}
