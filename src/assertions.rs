//! Checking one answer against one expectation.
//!
//! Everything here is pure: no I/O, no clock. The judge assertion is split
//! into building the grading prompt and reading the grader's reply; the
//! runner makes the call in between. Snapshot comparison gets the recorded
//! text from the runner.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::config::{Assertion, LengthUnit, Message, Role};
use crate::i18n::{fill, Texts};
use crate::provider::{shorten, Usage};
use crate::report::{fmt_duration, fmt_usd};
use crate::template;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
    /// Could not be evaluated (e.g. no usage reported); does not count
    /// against the test.
    Skip,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssertionResult {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub label: String,
    pub verdict: Verdict,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub got: Option<String>,
    /// Show `expected` and `got` as a line diff.
    #[serde(skip)]
    pub diff: bool,
    pub deterministic: bool,
}

impl AssertionResult {
    fn new(a: &Assertion, verdict: Verdict, message: String) -> AssertionResult {
        AssertionResult {
            kind: a.type_name(),
            label: label(a),
            verdict,
            message,
            expected: None,
            got: None,
            diff: false,
            deterministic: a.deterministic(),
        }
    }

    fn pass(a: &Assertion) -> AssertionResult {
        Self::new(a, Verdict::Pass, String::new())
    }

    fn fail(a: &Assertion, message: String) -> AssertionResult {
        Self::new(a, Verdict::Fail, message)
    }

    fn with_got(mut self, got: &str) -> AssertionResult {
        self.got = Some(shorten(got, 300));
        self
    }
}

/// What an assertion looks at.
#[derive(Debug, Clone)]
pub struct Answer<'a> {
    pub text: &'a str,
    pub latency: Duration,
    pub usage: Option<Usage>,
    /// Cost in US dollars, if usage was reported and the model has a price.
    pub cost: Option<f64>,
    pub cached: bool,
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", shorten(s, 40))
}

fn quoted_list(v: &[String]) -> String {
    if v.len() == 1 {
        quoted(&v[0])
    } else {
        format!(
            "[{}]",
            v.iter().map(|s| quoted(s)).collect::<Vec<_>>().join(", ")
        )
    }
}

fn ic(ignore_case: bool) -> &'static str {
    if ignore_case {
        " (ignore case)"
    } else {
        ""
    }
}

/// Short description in test-file terms, e.g. `contains "refund" (ignore case)`.
pub fn label(a: &Assertion) -> String {
    match a {
        Assertion::Contains {
            values,
            ignore_case,
            any,
        } => {
            let kind = match (values.len() > 1, any) {
                (false, _) => "contains",
                (true, false) => "contains all of",
                (true, true) => "contains any of",
            };
            format!("{kind} {}{}", quoted_list(values), ic(*ignore_case))
        }
        Assertion::NotContains {
            values,
            ignore_case,
        } => format!("not_contains {}{}", quoted_list(values), ic(*ignore_case)),
        Assertion::Equals {
            value, ignore_case, ..
        } => format!("equals {}{}", quoted(value), ic(*ignore_case)),
        Assertion::Regex {
            pattern,
            ignore_case,
        } => format!(
            "regex /{}/{}",
            shorten(pattern, 40),
            if *ignore_case { "i" } else { "" }
        ),
        Assertion::StartsWith { value, ignore_case } => {
            format!("starts_with {}{}", quoted(value), ic(*ignore_case))
        }
        Assertion::EndsWith { value, ignore_case } => {
            format!("ends_with {}{}", quoted(value), ic(*ignore_case))
        }
        Assertion::Length { min, max, unit } => {
            let u = match unit {
                LengthUnit::Chars => "chars",
                LengthUnit::Words => "words",
            };
            match (min, max) {
                (Some(a), Some(b)) => format!("length {a}..{b} {u}"),
                (Some(a), None) => format!("length >= {a} {u}"),
                (None, Some(b)) => format!("length <= {b} {u}"),
                (None, None) => "length".to_owned(),
            }
        }
        Assertion::IsJson => "is_json".to_owned(),
        Assertion::JsonSchema { .. } => "json_schema".to_owned(),
        Assertion::JsonPath { path, equals } => match equals {
            Some(v) => format!("json_path {path} == {}", shorten(&v.to_string(), 40)),
            None => format!("json_path {path} exists"),
        },
        Assertion::Latency { max } => format!("latency <= {}", fmt_duration(*max)),
        Assertion::Tokens {
            max_total,
            max_input,
            max_output,
        } => {
            let mut parts = Vec::new();
            if let Some(m) = max_total {
                parts.push(format!("total <= {m}"));
            }
            if let Some(m) = max_input {
                parts.push(format!("input <= {m}"));
            }
            if let Some(m) = max_output {
                parts.push(format!("output <= {m}"));
            }
            format!("tokens {}", parts.join(", "))
        }
        Assertion::Cost { max } => format!("cost <= {}", fmt_usd(*max)),
        Assertion::Judge { .. } => "judge (non-deterministic)".to_owned(),
        Assertion::Snapshot => "snapshot".to_owned(),
    }
}

/// Substitute `{{var}}` placeholders in the assertion's strings.
pub fn render(a: &Assertion, vars: &BTreeMap<String, String>) -> Result<Assertion, String> {
    let r = |s: &String| template::render(s, vars);
    Ok(match a {
        Assertion::Contains {
            values,
            ignore_case,
            any,
        } => Assertion::Contains {
            values: values.iter().map(r).collect::<Result<_, _>>()?,
            ignore_case: *ignore_case,
            any: *any,
        },
        Assertion::NotContains {
            values,
            ignore_case,
        } => Assertion::NotContains {
            values: values.iter().map(r).collect::<Result<_, _>>()?,
            ignore_case: *ignore_case,
        },
        Assertion::Equals {
            value,
            ignore_case,
            trim,
        } => Assertion::Equals {
            value: r(value)?,
            ignore_case: *ignore_case,
            trim: *trim,
        },
        Assertion::Regex {
            pattern,
            ignore_case,
        } => Assertion::Regex {
            pattern: r(pattern)?,
            ignore_case: *ignore_case,
        },
        Assertion::StartsWith { value, ignore_case } => Assertion::StartsWith {
            value: r(value)?,
            ignore_case: *ignore_case,
        },
        Assertion::EndsWith { value, ignore_case } => Assertion::EndsWith {
            value: r(value)?,
            ignore_case: *ignore_case,
        },
        Assertion::Judge { rubric, model } => Assertion::Judge {
            rubric: r(rubric)?,
            model: *model,
        },
        other => other.clone(),
    })
}

fn fold(s: &str, ignore_case: bool) -> String {
    if ignore_case {
        s.to_lowercase()
    } else {
        s.to_owned()
    }
}

/// Parse the answer as JSON. A single surrounding Markdown code fence
/// (```json ... ```) is removed first, because models add one so often.
pub fn extract_json(text: &str) -> Result<Value, String> {
    let t = text.trim();
    let inner = match t.strip_prefix("```") {
        Some(rest) => {
            let body = rest.split_once('\n').map(|x| x.1).unwrap_or("");
            body.trim_end().strip_suffix("```").unwrap_or(body)
        }
        None => t,
    };
    serde_json::from_str(inner.trim()).map_err(|e| e.to_string())
}

/// Evaluate every assertion type except `judge` and `snapshot`, which need
/// the runner. Those two return a skip here.
pub fn evaluate(a: &Assertion, ans: &Answer<'_>, t: &Texts) -> AssertionResult {
    let text = ans.text;
    match a {
        Assertion::Contains {
            values,
            ignore_case,
            any,
        } => {
            let hay = fold(text, *ignore_case);
            let missing: Vec<String> = values
                .iter()
                .filter(|v| !hay.contains(&fold(v, *ignore_case)))
                .cloned()
                .collect();
            let ok = if *any {
                missing.len() < values.len()
            } else {
                missing.is_empty()
            };
            if ok {
                AssertionResult::pass(a)
            } else if *any {
                AssertionResult::fail(a, fill(t.a_none_found, &[&quoted_list(values)]))
                    .with_got(text)
            } else {
                AssertionResult::fail(a, fill(t.a_missing, &[&quoted_list(&missing)]))
                    .with_got(text)
            }
        }
        Assertion::NotContains {
            values,
            ignore_case,
        } => {
            let hay = fold(text, *ignore_case);
            let found: Vec<String> = values
                .iter()
                .filter(|v| hay.contains(&fold(v, *ignore_case)))
                .cloned()
                .collect();
            if found.is_empty() {
                AssertionResult::pass(a)
            } else {
                AssertionResult::fail(a, fill(t.a_found, &[&quoted_list(&found)])).with_got(text)
            }
        }
        Assertion::Equals {
            value,
            ignore_case,
            trim,
        } => {
            let (x, y) = if *trim {
                (value.trim(), text.trim())
            } else {
                (value.as_str(), text)
            };
            if fold(x, *ignore_case) == fold(y, *ignore_case) {
                AssertionResult::pass(a)
            } else {
                let mut r = AssertionResult::fail(a, t.a_not_equal.to_owned());
                r.expected = Some(x.to_owned());
                r.got = Some(y.to_owned());
                r.diff = true;
                r
            }
        }
        Assertion::Regex {
            pattern,
            ignore_case,
        } => match regex::RegexBuilder::new(pattern)
            .case_insensitive(*ignore_case)
            .build()
        {
            Ok(re) if re.is_match(text) => AssertionResult::pass(a),
            Ok(_) => AssertionResult::fail(a, fill(t.a_no_match, &[&format!("/{pattern}/")]))
                .with_got(text),
            Err(e) => AssertionResult::fail(a, e.to_string()),
        },
        Assertion::StartsWith { value, ignore_case } => {
            if fold(text.trim_start(), *ignore_case).starts_with(&fold(value, *ignore_case)) {
                AssertionResult::pass(a)
            } else {
                AssertionResult::fail(a, fill(t.a_not_start, &[&quoted(value)])).with_got(text)
            }
        }
        Assertion::EndsWith { value, ignore_case } => {
            if fold(text.trim_end(), *ignore_case).ends_with(&fold(value, *ignore_case)) {
                AssertionResult::pass(a)
            } else {
                AssertionResult::fail(a, fill(t.a_not_end, &[&quoted(value)])).with_got(text)
            }
        }
        Assertion::Length { min, max, unit } => {
            let (n, u) = match unit {
                LengthUnit::Chars => (text.trim().chars().count(), t.u_chars),
                LengthUnit::Words => (text.split_whitespace().count(), t.u_words),
            };
            if let Some(m) = min.filter(|m| n < *m) {
                AssertionResult::fail(a, fill(t.a_too_short, &[&n, &u, &m])).with_got(text)
            } else if let Some(m) = max.filter(|m| n > *m) {
                AssertionResult::fail(a, fill(t.a_too_long, &[&n, &u, &m])).with_got(text)
            } else {
                AssertionResult::pass(a)
            }
        }
        Assertion::IsJson => match extract_json(text) {
            Ok(_) => AssertionResult::pass(a),
            Err(e) => AssertionResult::fail(a, fill(t.a_not_json, &[&e])).with_got(text),
        },
        Assertion::JsonSchema { schema } => match extract_json(text) {
            Ok(v) => {
                let errors = crate::schema::validate(schema, &v);
                if errors.is_empty() {
                    AssertionResult::pass(a)
                } else {
                    let mut msg = fill(t.a_schema, &[&errors.len()]);
                    for e in errors.iter().take(5) {
                        msg.push('\n');
                        msg.push_str(e);
                    }
                    AssertionResult::fail(a, msg).with_got(text)
                }
            }
            Err(e) => AssertionResult::fail(a, fill(t.a_not_json, &[&e])).with_got(text),
        },
        Assertion::JsonPath { path, equals } => match extract_json(text) {
            Ok(v) => match (path.lookup(&v), equals) {
                (None, _) => {
                    AssertionResult::fail(a, fill(t.a_path_missing, &[path])).with_got(text)
                }
                (Some(_), None) => AssertionResult::pass(a),
                (Some(found), Some(want)) if crate::schema::json_eq(found, want) => {
                    AssertionResult::pass(a)
                }
                (Some(found), Some(want)) => AssertionResult::fail(
                    a,
                    fill(
                        t.a_path_value,
                        &[
                            path,
                            &shorten(&found.to_string(), 80),
                            &shorten(&want.to_string(), 80),
                        ],
                    ),
                ),
            },
            Err(e) => AssertionResult::fail(a, fill(t.a_not_json, &[&e])).with_got(text),
        },
        Assertion::Latency { max } => {
            let mut r = if ans.latency <= *max {
                AssertionResult::pass(a)
            } else {
                AssertionResult::fail(
                    a,
                    fill(t.a_slow, &[&fmt_duration(ans.latency), &fmt_duration(*max)]),
                )
            };
            if ans.cached {
                if !r.message.is_empty() {
                    r.message.push_str("; ");
                }
                r.message.push_str(t.a_skipped_cached_latency);
            }
            r
        }
        Assertion::Tokens {
            max_total,
            max_input,
            max_output,
        } => {
            let Some(u) = ans.usage else {
                return AssertionResult::new(a, Verdict::Skip, t.a_no_usage.to_owned());
            };
            let checks = [
                (*max_total, u.total(), t.a_tokens_total),
                (*max_input, u.input, t.a_tokens_input),
                (*max_output, u.output, t.a_tokens_output),
            ];
            let mut failures = Vec::new();
            for (limit, actual, tpl) in checks {
                let Some(limit) = limit else { continue };
                match actual {
                    None => return AssertionResult::new(a, Verdict::Skip, t.a_no_usage.to_owned()),
                    Some(n) if n > limit => failures.push(fill(tpl, &[&n, &limit])),
                    Some(_) => {}
                }
            }
            if failures.is_empty() {
                AssertionResult::pass(a)
            } else {
                AssertionResult::fail(a, failures.join("; "))
            }
        }
        Assertion::Cost { max } => match ans.cost {
            None => AssertionResult::new(a, Verdict::Skip, t.a_no_usage.to_owned()),
            Some(c) if c <= *max => AssertionResult::pass(a),
            Some(c) => AssertionResult::fail(a, fill(t.a_cost, &[&fmt_usd(c), &fmt_usd(*max)])),
        },
        Assertion::Judge { .. } | Assertion::Snapshot => {
            AssertionResult::new(a, Verdict::Skip, String::new())
        }
    }
}

/// Compare an answer with a recorded snapshot (`None`: nothing recorded).
pub fn compare_snapshot(recorded: Option<&str>, answer: &str, t: &Texts) -> AssertionResult {
    let a = Assertion::Snapshot;
    let got = crate::snapshot::normalize(answer);
    match recorded {
        None => AssertionResult::fail(&a, t.a_no_snapshot.to_owned()),
        Some(r) if r == got => AssertionResult::pass(&a),
        Some(r) => {
            let mut res = AssertionResult::fail(&a, t.a_snapshot_changed.to_owned());
            res.expected = Some(r.to_owned());
            res.got = Some(got);
            res.diff = true;
            res
        }
    }
}

/// Result for a snapshot that was just (re)written.
pub fn snapshot_written(t: &Texts) -> AssertionResult {
    AssertionResult::new(
        &Assertion::Snapshot,
        Verdict::Pass,
        t.n_snapshot_written.to_owned(),
    )
}

pub fn snapshot_error(t: &Texts, err: &std::io::Error) -> AssertionResult {
    AssertionResult::fail(&Assertion::Snapshot, fill(t.a_snapshot_io, &[err]))
}

const JUDGE_SYSTEM: &str = "You grade answers for an automated test suite. You get a question, \
an answer and a rubric. Decide whether the answer satisfies the rubric. Judge only against the \
rubric. Reply with only a JSON object and nothing else: \
{\"pass\": true or false, \"reason\": \"one short sentence\"}";

/// Messages sent to the judge model.
pub fn judge_messages(question: &str, answer: &str, rubric: &str) -> Vec<Message> {
    vec![
        Message {
            role: Role::System,
            content: JUDGE_SYSTEM.to_owned(),
        },
        Message {
            role: Role::User,
            content: format!(
                "Question:\n<<<\n{question}\n>>>\n\nAnswer:\n<<<\n{answer}\n>>>\n\nRubric:\n<<<\n{rubric}\n>>>"
            ),
        },
    ]
}

/// Read the judge's verdict: a JSON object with `pass` (or `verdict`), or
/// failing that a reply that starts with PASS or FAIL.
pub fn parse_judge(reply: &str) -> Result<(bool, String), String> {
    if let (Some(start), Some(end)) = (reply.find('{'), reply.rfind('}')) {
        if start < end {
            if let Ok(v) = serde_json::from_str::<Value>(&reply[start..=end]) {
                let pass = match v.get("pass") {
                    Some(Value::Bool(b)) => Some(*b),
                    Some(Value::String(s)) => parse_word(s),
                    _ => v
                        .get("verdict")
                        .and_then(Value::as_str)
                        .and_then(parse_word),
                };
                if let Some(p) = pass {
                    let reason = v
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    return Ok((p, reason));
                }
            }
        }
    }
    let first = reply
        .trim()
        .split(|c: char| !c.is_alphabetic())
        .find(|w| !w.is_empty())
        .unwrap_or("");
    match parse_word(first) {
        Some(p) => Ok((p, shorten(reply.trim(), 200))),
        None => Err(shorten(reply.trim(), 120)),
    }
}

fn parse_word(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "pass" | "passed" | "true" | "yes" => Some(true),
        "fail" | "failed" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Turn a judge verdict into an assertion result.
pub fn judge_result(
    a: &Assertion,
    verdict: Result<(bool, String), String>,
    t: &Texts,
) -> AssertionResult {
    match verdict {
        Ok((true, reason)) => AssertionResult::new(a, Verdict::Pass, reason),
        Ok((false, reason)) => AssertionResult::fail(a, fill(t.a_judge_fail, &[&reason])),
        Err(raw) => AssertionResult::fail(a, fill(t.a_judge_unreadable, &[&raw])),
    }
}

pub fn judge_call_failed(a: &Assertion, message: &str, t: &Texts) -> AssertionResult {
    AssertionResult::fail(a, fill(t.a_judge_error, &[&message]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{EN, TR};
    use crate::jsonpath::JsonPath;
    use serde_json::json;

    fn ans(text: &str) -> Answer<'_> {
        Answer {
            text,
            latency: Duration::from_millis(300),
            usage: Some(Usage {
                input: Some(100),
                output: Some(20),
            }),
            cost: Some(0.0005),
            cached: false,
        }
    }

    fn check(a: &Assertion, text: &str) -> AssertionResult {
        evaluate(a, &ans(text), &EN)
    }

    #[test]
    fn contains_variants() {
        let a = Assertion::Contains {
            values: vec!["Refund".into()],
            ignore_case: true,
            any: false,
        };
        assert_eq!(check(&a, "we will issue a refund").verdict, Verdict::Pass);
        let a = Assertion::Contains {
            values: vec!["Refund".into(), "days".into()],
            ignore_case: false,
            any: false,
        };
        let r = check(&a, "a refund in 5 days");
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(r.message.contains("\"Refund\""), "{}", r.message);
        assert!(!r.message.contains("days\""), "{}", r.message);
        assert_eq!(r.got.as_deref(), Some("a refund in 5 days"));
        let a = Assertion::Contains {
            values: vec!["yes".into(), "evet".into()],
            ignore_case: false,
            any: true,
        };
        assert_eq!(check(&a, "evet").verdict, Verdict::Pass);
        assert_eq!(check(&a, "hayır").verdict, Verdict::Fail);
    }

    #[test]
    fn not_contains() {
        let a = Assertion::NotContains {
            values: vec!["As an AI".into()],
            ignore_case: true,
        };
        assert_eq!(check(&a, "Sure, here it is").verdict, Verdict::Pass);
        assert_eq!(check(&a, "as an ai model...").verdict, Verdict::Fail);
    }

    #[test]
    fn equals_with_trim_case_and_diff() {
        let a = Assertion::Equals {
            value: "Paris".into(),
            ignore_case: true,
            trim: true,
        };
        assert_eq!(check(&a, "  paris\n").verdict, Verdict::Pass);
        let r = check(&a, "Paris, France");
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(r.diff);
        assert_eq!(r.expected.as_deref(), Some("Paris"));
        let strict = Assertion::Equals {
            value: "Paris".into(),
            ignore_case: false,
            trim: false,
        };
        assert_eq!(check(&strict, "Paris\n").verdict, Verdict::Fail);
    }

    #[test]
    fn regex_starts_ends() {
        let a = Assertion::Regex {
            pattern: r"^\d{4}-\d{2}-\d{2}$".into(),
            ignore_case: false,
        };
        assert_eq!(check(&a, "2026-11-30").verdict, Verdict::Pass);
        assert_eq!(check(&a, "30.11.2026").verdict, Verdict::Fail);
        let s = Assertion::StartsWith {
            value: "dear".into(),
            ignore_case: true,
        };
        assert_eq!(check(&s, "\n Dear customer").verdict, Verdict::Pass);
        let e = Assertion::EndsWith {
            value: "?".into(),
            ignore_case: false,
        };
        assert_eq!(check(&e, "Ready?  ").verdict, Verdict::Pass);
        assert_eq!(check(&e, "Ready.").verdict, Verdict::Fail);
    }

    #[test]
    fn length_bounds() {
        let a = Assertion::Length {
            min: Some(2),
            max: Some(4),
            unit: LengthUnit::Words,
        };
        assert_eq!(check(&a, "one two three").verdict, Verdict::Pass);
        let r = check(&a, "one");
        assert_eq!(r.message, "1 words, at least 2 required");
        let r = evaluate(&a, &ans("a b c d e"), &TR);
        assert_eq!(r.message, "5 kelime; en fazla 4 olabilir");
        let c = Assertion::Length {
            min: None,
            max: Some(5),
            unit: LengthUnit::Chars,
        };
        assert_eq!(check(&c, "çğüşö").verdict, Verdict::Pass);
    }

    #[test]
    fn json_assertions() {
        assert_eq!(
            check(&Assertion::IsJson, "```json\n{\"a\": 1}\n```").verdict,
            Verdict::Pass
        );
        assert_eq!(
            check(&Assertion::IsJson, "{\"a\": 1").verdict,
            Verdict::Fail
        );
        let s = Assertion::JsonSchema {
            schema: json!({"type": "object", "required": ["name"]}),
        };
        assert_eq!(check(&s, r#"{"name": "x"}"#).verdict, Verdict::Pass);
        let r = check(&s, r#"{"nam": "x"}"#);
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(
            r.message.contains("missing required property `name`"),
            "{}",
            r.message
        );
        let p = Assertion::JsonPath {
            path: JsonPath::parse("$.items[0].qty").unwrap(),
            equals: Some(json!(2)),
        };
        assert_eq!(
            check(&p, r#"{"items": [{"qty": 2.0}]}"#).verdict,
            Verdict::Pass
        );
        let r = check(&p, r#"{"items": [{"qty": 3}]}"#);
        assert_eq!(r.message, "$.items[0].qty is 3, expected 2");
        let r = check(&p, r#"{"items": []}"#);
        assert_eq!(r.message, "$.items[0].qty not found");
        let exists = Assertion::JsonPath {
            path: JsonPath::parse("ok").unwrap(),
            equals: None,
        };
        assert_eq!(check(&exists, r#"{"ok": null}"#).verdict, Verdict::Pass);
    }

    #[test]
    fn latency_tokens_cost() {
        let l = Assertion::Latency {
            max: Duration::from_millis(200),
        };
        let r = check(&l, "x");
        assert_eq!(r.verdict, Verdict::Fail);
        assert_eq!(r.message, "took 300 ms, limit 200 ms");
        assert!(!r.deterministic);

        let t = Assertion::Tokens {
            max_total: Some(100),
            max_input: None,
            max_output: Some(50),
        };
        let r = check(&t, "x");
        assert_eq!(r.message, "120 tokens in total, limit 100");
        let mut no_usage = ans("x");
        no_usage.usage = None;
        no_usage.cost = None;
        assert_eq!(evaluate(&t, &no_usage, &EN).verdict, Verdict::Skip);

        let c = Assertion::Cost { max: 0.001 };
        assert_eq!(check(&c, "x").verdict, Verdict::Pass);
        let c = Assertion::Cost { max: 0.0001 };
        assert_eq!(check(&c, "x").message, "cost $0.0005, limit $0.0001");
        assert_eq!(evaluate(&c, &no_usage, &EN).verdict, Verdict::Skip);
    }

    #[test]
    fn templates_in_assertions() {
        let mut vars = BTreeMap::new();
        vars.insert("city".to_owned(), "Ankara".to_owned());
        let a = Assertion::Contains {
            values: vec!["{{city}}".into()],
            ignore_case: false,
            any: false,
        };
        let r = render(&a, &vars).unwrap();
        assert_eq!(check(&r, "The capital is Ankara.").verdict, Verdict::Pass);
    }

    #[test]
    fn snapshots() {
        assert_eq!(
            compare_snapshot(Some("a\nb"), "a\nb\n", &EN).verdict,
            Verdict::Pass
        );
        let r = compare_snapshot(Some("a\nb"), "a\nc", &EN);
        assert_eq!(r.verdict, Verdict::Fail);
        assert!(r.diff);
        let r = compare_snapshot(None, "a", &EN);
        assert!(r.message.contains("--update-snapshots"));
    }

    #[test]
    fn judge_replies() {
        assert_eq!(
            parse_judge(r#"{"pass": true, "reason": "polite"}"#).unwrap(),
            (true, "polite".to_owned())
        );
        assert_eq!(
            parse_judge("Sure!\n```json\n{\"pass\": false, \"reason\": \"rude\"}\n```").unwrap(),
            (false, "rude".to_owned())
        );
        assert!(parse_judge(r#"{"verdict": "PASS"}"#).unwrap().0);
        assert!(!parse_judge("FAIL: it is rude").unwrap().0);
        assert!(parse_judge("I am not sure").is_err());
        let msgs = judge_messages("q?", "a.", "be polite");
        assert_eq!(msgs.len(), 2);
        assert!(msgs[1].content.contains("be polite"));
    }
}
