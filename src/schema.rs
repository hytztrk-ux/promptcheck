//! A deliberately small subset of JSON Schema.
//!
//! Supported keywords: `type` (a name or a list of names), `properties`,
//! `required`, `additionalProperties` (boolean or schema), `items`, `enum`,
//! `const`, `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`,
//! `minLength`, `maxLength`, `pattern`, `minItems`, `maxItems`. `title`,
//! `description`, `$schema` and `$id` are accepted and ignored. Any other
//! keyword is rejected when the test file is loaded, so a schema never
//! silently checks less than it appears to.

use serde_json::{Map, Value};

const TYPES: &[&str] = &[
    "object", "array", "string", "number", "integer", "boolean", "null",
];

const IGNORED: &[&str] = &["title", "description", "$schema", "$id", "examples"];

/// Check that `schema` only uses supported keywords and well-formed values.
pub fn check(schema: &Value) -> Result<(), String> {
    check_at(schema, "schema")
}

fn check_at(schema: &Value, at: &str) -> Result<(), String> {
    let obj = schema
        .as_object()
        .ok_or_else(|| format!("{at}: a schema must be a table/object"))?;
    for (k, v) in obj {
        let here = format!("{at}.{k}");
        match k.as_str() {
            "type" => {
                let names: Vec<&Value> = match v {
                    Value::Array(a) => a.iter().collect(),
                    other => vec![other],
                };
                for n in names {
                    match n.as_str() {
                        Some(s) if TYPES.contains(&s) => {}
                        _ => return Err(format!("{here}: unknown type {n}")),
                    }
                }
            }
            "properties" => {
                let props = v
                    .as_object()
                    .ok_or_else(|| format!("{here}: must be a table"))?;
                for (name, sub) in props {
                    check_at(sub, &format!("{here}.{name}"))?;
                }
            }
            "required" => {
                let ok = v
                    .as_array()
                    .is_some_and(|a| a.iter().all(|x| x.is_string()));
                if !ok {
                    return Err(format!("{here}: must be a list of strings"));
                }
            }
            "additionalProperties" => {
                if !v.is_boolean() {
                    check_at(v, &here)?;
                }
            }
            "items" => check_at(v, &here)?,
            "enum" => {
                if !v.is_array() {
                    return Err(format!("{here}: must be a list"));
                }
            }
            "const" => {}
            "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => {
                if !v.is_number() {
                    return Err(format!("{here}: must be a number"));
                }
            }
            "minLength" | "maxLength" | "minItems" | "maxItems" => {
                if !v.is_u64() {
                    return Err(format!("{here}: must be a non-negative integer"));
                }
            }
            "pattern" => {
                let p = v
                    .as_str()
                    .ok_or_else(|| format!("{here}: must be a string"))?;
                regex::Regex::new(p).map_err(|e| {
                    let reason = e.to_string();
                    format!(
                        "{here}: invalid regex: {}",
                        reason.lines().last().unwrap_or("").trim()
                    )
                })?;
            }
            other if IGNORED.contains(&other) => {}
            other => {
                return Err(format!(
                    "{here}: unsupported keyword `{other}` (promptcheck supports a small subset of JSON Schema, see docs/reference.md)"
                ))
            }
        }
    }
    Ok(())
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn type_matches(v: &Value, name: &str) -> bool {
    match name {
        "number" => v.is_number(),
        "integer" => match v {
            Value::Number(n) => {
                n.is_i64() || n.is_u64() || n.as_f64().is_some_and(|f| f.fract() == 0.0)
            }
            _ => false,
        },
        other => type_name(v) == other,
    }
}

/// Validate `value` against a schema that passed [`check`]. Returns every
/// violation found, each prefixed with a path such as `$.items[0].name`.
pub fn validate(schema: &Value, value: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    validate_at(schema, value, "$", &mut errors);
    errors
}

fn validate_at(schema: &Value, value: &Value, at: &str, errors: &mut Vec<String>) {
    let Some(obj) = schema.as_object() else {
        return;
    };
    if let Some(t) = obj.get("type") {
        let names: Vec<&str> = match t {
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
            other => other.as_str().into_iter().collect(),
        };
        if !names.iter().any(|n| type_matches(value, n)) {
            errors.push(format!(
                "{at}: expected {}, got {}",
                names.join(" or "),
                type_name(value)
            ));
            return;
        }
    }
    if let Some(Value::Array(options)) = obj.get("enum") {
        if !options.iter().any(|o| json_eq(o, value)) {
            errors.push(format!(
                "{at}: {value} is not one of {}",
                Value::Array(options.clone())
            ));
        }
    }
    if let Some(c) = obj.get("const") {
        if !json_eq(c, value) {
            errors.push(format!("{at}: expected {c}, got {value}"));
        }
    }
    match value {
        Value::Number(n) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            let bound = |k: &str| obj.get(k).and_then(Value::as_f64);
            if let Some(m) = bound("minimum") {
                if x < m {
                    errors.push(format!("{at}: {x} is less than the minimum {m}"));
                }
            }
            if let Some(m) = bound("maximum") {
                if x > m {
                    errors.push(format!("{at}: {x} is greater than the maximum {m}"));
                }
            }
            if let Some(m) = bound("exclusiveMinimum") {
                if x <= m {
                    errors.push(format!("{at}: {x} must be greater than {m}"));
                }
            }
            if let Some(m) = bound("exclusiveMaximum") {
                if x >= m {
                    errors.push(format!("{at}: {x} must be less than {m}"));
                }
            }
        }
        Value::String(s) => {
            let len = s.chars().count() as u64;
            if let Some(m) = obj.get("minLength").and_then(Value::as_u64) {
                if len < m {
                    errors.push(format!("{at}: string is shorter than {m} characters"));
                }
            }
            if let Some(m) = obj.get("maxLength").and_then(Value::as_u64) {
                if len > m {
                    errors.push(format!("{at}: string is longer than {m} characters"));
                }
            }
            if let Some(p) = obj.get("pattern").and_then(Value::as_str) {
                if let Ok(re) = regex::Regex::new(p) {
                    if !re.is_match(s) {
                        errors.push(format!("{at}: string does not match pattern `{p}`"));
                    }
                }
            }
        }
        Value::Array(items) => {
            let len = items.len() as u64;
            if let Some(m) = obj.get("minItems").and_then(Value::as_u64) {
                if len < m {
                    errors.push(format!("{at}: array has fewer than {m} items"));
                }
            }
            if let Some(m) = obj.get("maxItems").and_then(Value::as_u64) {
                if len > m {
                    errors.push(format!("{at}: array has more than {m} items"));
                }
            }
            if let Some(item_schema) = obj.get("items") {
                for (i, item) in items.iter().enumerate() {
                    validate_at(item_schema, item, &format!("{at}[{i}]"), errors);
                }
            }
        }
        Value::Object(map) => validate_object(obj, map, at, errors),
        _ => {}
    }
}

fn validate_object(
    schema: &Map<String, Value>,
    map: &Map<String, Value>,
    at: &str,
    errors: &mut Vec<String>,
) {
    if let Some(Value::Array(req)) = schema.get("required") {
        for r in req.iter().filter_map(Value::as_str) {
            if !map.contains_key(r) {
                errors.push(format!("{at}: missing required property `{r}`"));
            }
        }
    }
    let props = schema.get("properties").and_then(Value::as_object);
    for (k, v) in map {
        let child = format!("{at}.{k}");
        match props.and_then(|p| p.get(k)) {
            Some(sub) => validate_at(sub, v, &child, errors),
            None => match schema.get("additionalProperties") {
                Some(Value::Bool(false)) => {
                    errors.push(format!("{at}: unexpected property `{k}`"));
                }
                Some(sub @ Value::Object(_)) => validate_at(sub, v, &child, errors),
                _ => {}
            },
        }
    }
}

/// Equality that treats `1` and `1.0` as the same number.
pub fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => x == y,
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| json_eq(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w)))
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn person() -> Value {
        json!({
            "type": "object",
            "required": ["name", "age"],
            "additionalProperties": false,
            "properties": {
                "name": {"type": "string", "minLength": 1},
                "age": {"type": "integer", "minimum": 0, "maximum": 150},
                "tags": {"type": "array", "items": {"type": "string"}, "maxItems": 3},
                "mood": {"enum": ["happy", "sad"]}
            }
        })
    }

    #[test]
    fn accepts_supported_keywords_and_rejects_others() {
        check(&person()).unwrap();
        let err = check(&json!({"type": "object", "oneOf": []})).unwrap_err();
        assert!(err.contains("oneOf"), "{err}");
        assert!(check(&json!({"type": "thing"})).is_err());
        assert!(check(&json!({"pattern": "("})).is_err());
        assert!(check(&json!("string")).is_err());
    }

    #[test]
    fn valid_document_has_no_errors() {
        let doc = json!({"name": "Ayşe", "age": 31, "tags": ["a"], "mood": "happy"});
        assert!(validate(&person(), &doc).is_empty());
    }

    #[test]
    fn reports_every_violation_with_a_path() {
        let doc = json!({"name": "", "age": 200.5, "tags": ["a", 1], "extra": 1, "mood": "meh"});
        let errs = validate(&person(), &doc);
        let all = errs.join("\n");
        assert!(all.contains("$.name: string is shorter than 1"), "{all}");
        assert!(all.contains("$.age: expected integer, got number"), "{all}");
        assert!(
            all.contains("$.tags[1]: expected string, got integer"),
            "{all}"
        );
        assert!(all.contains("unexpected property `extra`"), "{all}");
        assert!(all.contains("$.mood"), "{all}");
        let errs = validate(&person(), &json!({"name": "x"}));
        assert_eq!(errs, vec!["$: missing required property `age`"]);
    }

    #[test]
    fn numbers_compare_by_value() {
        assert!(json_eq(&json!(1), &json!(1.0)));
        assert!(!json_eq(&json!(1), &json!("1")));
        assert!(validate(&json!({"type": "integer"}), &json!(3.0)).is_empty());
    }
}
