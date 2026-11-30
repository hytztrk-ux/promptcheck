//! Anthropic Messages API (`POST {base_url}/v1/messages`).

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
    let messages: Vec<Value> = req
        .messages
        .iter()
        .filter(|m| m.role != Role::System)
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .collect();
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("max_tokens".into(), json!(req.max_tokens));
    if !system.is_empty() {
        body.insert("system".into(), json!(system.join("\n\n")));
    }
    body.insert("messages".into(), Value::Array(messages));
    if let Some(t) = req.temperature {
        body.insert("temperature".into(), json!(t));
    }
    let mut headers = vec![(
        "anthropic-version".to_owned(),
        provider.anthropic_version.clone(),
    )];
    if let Some(key) = &provider.api_key {
        headers.push(("x-api-key".to_owned(), key.clone()));
    }
    let url = if provider.base_url.ends_with("/v1") {
        format!("{}/messages", provider.base_url)
    } else {
        format!("{}/v1/messages", provider.base_url)
    };
    Prepared {
        url,
        headers,
        body: Value::Object(body),
    }
}

pub fn parse(body: &Value) -> Result<Completion, String> {
    let blocks = body
        .get("content")
        .and_then(Value::as_array)
        .ok_or("missing `content`")?;
    let finish_reason = body
        .get("stop_reason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let texts: Vec<&str> = blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    if texts.is_empty() {
        return Err(format!(
            "no text block in `content` (stop_reason: {})",
            finish_reason.as_deref().unwrap_or("none")
        ));
    }
    let usage = body.get("usage").map(|u| Usage {
        input: u.get("input_tokens").and_then(Value::as_u64),
        output: u.get("output_tokens").and_then(Value::as_u64),
    });
    Ok(Completion {
        text: texts.join(""),
        usage: usage.filter(|u| u.input.is_some() || u.output.is_some()),
        finish_reason,
    })
}
