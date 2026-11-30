//! Gemini API (`POST {base_url}/v1beta/models/{model}:generateContent`).
//!
//! The key is sent in the `x-goog-api-key` header rather than in the query
//! string, so it never appears in a URL or an error message.

use serde_json::{json, Map, Value};

use super::{ChatRequest, Completion, Prepared, Usage};
use crate::config::{Provider, Role};

pub fn prepare(provider: &Provider, model: &str, req: &ChatRequest) -> Prepared {
    let system: Vec<&str> = req
        .messages
        .iter()
        .filter(|m| m.role == Role::System)
        .map(|m| m.content.as_str())
        .collect();
    let contents: Vec<Value> = req
        .messages
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| {
            let role = if m.role == Role::Assistant {
                "model"
            } else {
                "user"
            };
            json!({"role": role, "parts": [{"text": m.content}]})
        })
        .collect();
    let mut body = Map::new();
    body.insert("contents".into(), Value::Array(contents));
    if !system.is_empty() {
        body.insert(
            "systemInstruction".into(),
            json!({"parts": [{"text": system.join("\n\n")}]}),
        );
    }
    let mut gen = Map::new();
    gen.insert("maxOutputTokens".into(), json!(req.max_tokens));
    if let Some(t) = req.temperature {
        gen.insert("temperature".into(), json!(t));
    }
    body.insert("generationConfig".into(), Value::Object(gen));
    let mut headers = Vec::new();
    if let Some(key) = &provider.api_key {
        headers.push(("x-goog-api-key".to_owned(), key.clone()));
    }
    let base = &provider.base_url;
    let versioned = if base.ends_with("/v1beta") || base.ends_with("/v1") {
        base.clone()
    } else {
        format!("{base}/v1beta")
    };
    let model = model.strip_prefix("models/").unwrap_or(model);
    Prepared {
        url: format!("{versioned}/models/{model}:generateContent"),
        headers,
        body: Value::Object(body),
    }
}

pub fn parse(body: &Value) -> Result<Completion, String> {
    let Some(candidate) = body.get("candidates").and_then(|c| c.get(0)) else {
        let reason = body
            .get("promptFeedback")
            .and_then(|f| f.get("blockReason"))
            .and_then(Value::as_str);
        return Err(match reason {
            Some(r) => format!("the prompt was blocked (blockReason: {r})"),
            None => "missing `candidates[0]`".to_owned(),
        });
    };
    let finish_reason = candidate
        .get("finishReason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let parts = candidate
        .get("content")
        .and_then(|c| c.get("parts"))
        .and_then(Value::as_array);
    let texts: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
        .filter_map(|p| p.get("text").and_then(Value::as_str))
        .collect();
    if texts.is_empty() {
        return Err(format!(
            "no text in `candidates[0].content.parts` (finishReason: {})",
            finish_reason.as_deref().unwrap_or("none")
        ));
    }
    let usage = body.get("usageMetadata").map(|u| Usage {
        input: u.get("promptTokenCount").and_then(Value::as_u64),
        output: u.get("candidatesTokenCount").and_then(Value::as_u64),
    });
    Ok(Completion {
        text: texts.join(""),
        usage: usage.filter(|u| u.input.is_some() || u.output.is_some()),
        finish_reason,
    })
}
