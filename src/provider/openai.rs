//! OpenAI-compatible chat completions (`POST {base_url}/chat/completions`).
//!
//! The same shape is served by many hosted providers and by local servers
//! such as Ollama, llama.cpp's server and LM Studio.

use serde_json::{json, Map, Value};

use super::{ChatRequest, Completion, Prepared, Usage};
use crate::config::Provider;

pub fn prepare(provider: &Provider, model: &str, req: &ChatRequest) -> Prepared {
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
        .collect();
    let mut body = Map::new();
    body.insert("model".into(), json!(model));
    body.insert("messages".into(), Value::Array(messages));
    if let Some(t) = req.temperature {
        body.insert("temperature".into(), json!(t));
    }
    body.insert(provider.max_tokens_field.clone(), json!(req.max_tokens));
    let mut headers = Vec::new();
    if let Some(key) = &provider.api_key {
        headers.push(("authorization".to_owned(), format!("Bearer {key}")));
    }
    Prepared {
        url: format!("{}/chat/completions", provider.base_url),
        headers,
        body: Value::Object(body),
    }
}

pub fn parse(body: &Value) -> Result<Completion, String> {
    let choice = body
        .get("choices")
        .and_then(|c| c.get(0))
        .ok_or("missing `choices[0]`")?;
    let finish_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let message = choice
        .get("message")
        .ok_or("missing `choices[0].message`")?;
    let text = match message.get("content") {
        Some(Value::String(s)) => s.clone(),
        // Some servers return a list of content parts.
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => match message.get("refusal").and_then(Value::as_str) {
            Some(r) => return Err(format!("the model refused: {r}")),
            None => {
                return Err(format!(
                    "no text in `choices[0].message.content` (finish_reason: {})",
                    finish_reason.as_deref().unwrap_or("none")
                ))
            }
        },
    };
    let usage = body.get("usage").map(|u| Usage {
        input: u.get("prompt_tokens").and_then(Value::as_u64),
        output: u.get("completion_tokens").and_then(Value::as_u64),
    });
    Ok(Completion {
        text,
        usage: usage.filter(|u| u.input.is_some() || u.output.is_some()),
        finish_reason,
    })
}
