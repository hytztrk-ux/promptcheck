//! `{{name}}` placeholders in prompts and assertion values.
//!
//! Only `{{` followed by an identifier (letters, digits, `_`, `-`), optional
//! spaces and `}}` is a placeholder. Anything else, such as a JSON example
//! with `{{"a": 1}}`, is left as it is.

use std::collections::BTreeMap;

/// One placeholder found in a template: byte range and variable name.
struct Placeholder<'a> {
    start: usize,
    end: usize,
    name: &'a str,
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn placeholders(s: &str) -> Vec<Placeholder<'_>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find("{{") {
        let start = from + rel;
        let inner_start = start + 2;
        match s[inner_start..].find("}}") {
            Some(rel_end) => {
                let inner = &s[inner_start..inner_start + rel_end];
                let name = inner.trim();
                if !name.is_empty() && name.chars().all(is_ident_char) {
                    let end = inner_start + rel_end + 2;
                    out.push(Placeholder { start, end, name });
                    from = end;
                } else {
                    from = start + 1;
                }
            }
            None => break,
        }
    }
    out
}

/// Names of all variables a template refers to, in order of appearance.
pub fn variables(s: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for p in placeholders(s) {
        if !names.iter().any(|n| n == p.name) {
            names.push(p.name.to_owned());
        }
    }
    names
}

/// Replace every placeholder. Unknown variables are an error naming the
/// variable; validation checks this before anything runs.
pub fn render(s: &str, vars: &BTreeMap<String, String>) -> Result<String, String> {
    let found = placeholders(s);
    if found.is_empty() {
        return Ok(s.to_owned());
    }
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for p in found {
        out.push_str(&s[last..p.start]);
        match vars.get(p.name) {
            Some(v) => out.push_str(v),
            None => return Err(format!("unknown variable `{}`", p.name)),
        }
        last = p.end;
    }
    out.push_str(&s[last..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert("city".to_owned(), "Izmir".to_owned());
        m.insert("lang".to_owned(), "Turkish".to_owned());
        m
    }

    #[test]
    fn renders_placeholders_with_and_without_spaces() {
        assert_eq!(
            render("Weather in {{city}} in {{ lang }}.", &vars()).unwrap(),
            "Weather in Izmir in Turkish."
        );
    }

    #[test]
    fn leaves_non_placeholders_alone() {
        let s = r#"Reply like {{"a": 1}} or {{ }} or {{"#;
        assert_eq!(render(s, &vars()).unwrap(), s);
        assert!(variables(s).is_empty());
    }

    #[test]
    fn unknown_variable_is_an_error() {
        let err = render("{{nope}}", &vars()).unwrap_err();
        assert!(err.contains("nope"));
    }

    #[test]
    fn lists_variables_once() {
        assert_eq!(variables("{{a}} {{b}} {{a}}"), vec!["a", "b"]);
    }
}
