//! A small path syntax for picking one value out of a JSON document.
//!
//! `$.items[0].name`, `items[0].name`, `$["key with dots"]` and `$` (the whole
//! document) are accepted. There are no wildcards, filters or slices.

use std::fmt;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    Key(String),
    Index(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonPath {
    pub segments: Vec<Segment>,
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("$")?;
        for s in &self.segments {
            match s {
                Segment::Key(k) if is_plain_key(k) => write!(f, ".{k}")?,
                Segment::Key(k) => write!(f, "[{}]", Value::String(k.clone()))?,
                Segment::Index(i) => write!(f, "[{i}]")?,
            }
        }
        Ok(())
    }
}

fn is_plain_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

impl JsonPath {
    pub fn parse(input: &str) -> Result<JsonPath, String> {
        let s = input.trim();
        let mut rest = s.strip_prefix('$').unwrap_or(s);
        let mut segments = Vec::new();
        let mut first = !s.starts_with('$');
        while !rest.is_empty() {
            if let Some(r) = rest.strip_prefix('[') {
                let close = r
                    .find(']')
                    .ok_or_else(|| format!("missing `]` in path `{input}`"))?;
                let inner = r[..close].trim();
                if inner.starts_with('"') || inner.starts_with('\'') {
                    let quote = inner.chars().next().unwrap_or('"');
                    let key = inner
                        .strip_prefix(quote)
                        .and_then(|x| x.strip_suffix(quote))
                        .ok_or_else(|| format!("unterminated quoted key in path `{input}`"))?;
                    segments.push(Segment::Key(key.to_owned()));
                } else {
                    let idx: usize = inner
                        .parse()
                        .map_err(|_| format!("`[{inner}]` is not an array index in `{input}`"))?;
                    segments.push(Segment::Index(idx));
                }
                rest = &r[close + 1..];
            } else {
                let r = match rest.strip_prefix('.') {
                    Some(r) => r,
                    None if first => rest,
                    None => return Err(format!("expected `.` or `[` in path `{input}`")),
                };
                let end = r.find(['.', '[']).unwrap_or(r.len());
                let key = &r[..end];
                if key.is_empty() {
                    return Err(format!("empty key in path `{input}`"));
                }
                segments.push(Segment::Key(key.to_owned()));
                rest = &r[end..];
            }
            first = false;
        }
        Ok(JsonPath { segments })
    }

    /// Follow the path. `None` if any step is missing.
    pub fn lookup<'a>(&self, mut value: &'a Value) -> Option<&'a Value> {
        for s in &self.segments {
            value = match (s, value) {
                (Segment::Key(k), Value::Object(map)) => map.get(k)?,
                (Segment::Index(i), Value::Array(items)) => items.get(*i)?,
                _ => return None,
            };
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_common_forms() {
        let p = JsonPath::parse("$.items[0].name").unwrap();
        assert_eq!(
            p.segments,
            vec![
                Segment::Key("items".into()),
                Segment::Index(0),
                Segment::Key("name".into())
            ]
        );
        assert_eq!(JsonPath::parse("items[0].name").unwrap(), p);
        assert_eq!(p.to_string(), "$.items[0].name");
        let q = JsonPath::parse(r#"$["a.b"]"#).unwrap();
        assert_eq!(q.segments, vec![Segment::Key("a.b".into())]);
        assert!(JsonPath::parse("$").unwrap().segments.is_empty());
    }

    #[test]
    fn rejects_malformed_paths() {
        assert!(JsonPath::parse("$.a[").is_err());
        assert!(JsonPath::parse("$.a[x]").is_err());
        assert!(JsonPath::parse("$..a").is_err());
        assert!(JsonPath::parse("$a").is_err());
    }

    #[test]
    fn looks_up_values() {
        let doc = json!({"items": [{"name": "tea", "qty": 2}], "a.b": true});
        let p = JsonPath::parse("items[0].qty").unwrap();
        assert_eq!(p.lookup(&doc), Some(&json!(2)));
        assert_eq!(JsonPath::parse("items[3]").unwrap().lookup(&doc), None);
        assert_eq!(JsonPath::parse("items.name").unwrap().lookup(&doc), None);
        assert_eq!(
            JsonPath::parse(r#"["a.b"]"#).unwrap().lookup(&doc),
            Some(&json!(true))
        );
    }
}
