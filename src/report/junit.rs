//! JUnit XML for CI systems. One `<testsuite>` per test, one `<testcase>`
//! per model and variable combination.

use std::fmt::Write as _;

use crate::assertions::Verdict;
use crate::runner::{CaseResult, RunReport, Status};
use crate::timefmt::rfc3339;

/// Escape for XML text and attribute values. Characters XML 1.0 does not
/// allow are dropped.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn secs(ms: u64) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

fn case_time(r: &CaseResult) -> u64 {
    r.runs.iter().filter_map(|x| x.latency_ms).sum()
}

fn details(r: &CaseResult) -> (String, String) {
    let mut message = String::new();
    let mut body = String::new();
    for (i, run) in r.runs.iter().enumerate() {
        if run.status == Status::Pass {
            continue;
        }
        if r.runs.len() > 1 {
            let _ = writeln!(body, "run {}/{}:", i + 1, r.runs.len());
        }
        if let Some(e) = &run.error {
            if message.is_empty() {
                message = e.clone();
            }
            let _ = writeln!(body, "error: {e}");
        }
        for a in run.assertions.iter().filter(|a| a.verdict == Verdict::Fail) {
            if message.is_empty() {
                message = format!("{}: {}", a.label, a.message.lines().next().unwrap_or(""));
            }
            let _ = writeln!(body, "x {}", a.label);
            for l in a.message.lines() {
                let _ = writeln!(body, "    {l}");
            }
            if let Some(e) = &a.expected {
                let _ = writeln!(body, "    expected: {e}");
            }
            if let Some(g) = &a.got {
                let _ = writeln!(body, "    got: {g}");
            }
        }
    }
    if r.runs.len() > 1 {
        message = format!(
            "{}/{} runs passed, needs {}; {message}",
            r.passed_runs,
            r.runs.len(),
            r.required_passes
        );
    }
    (message, body)
}

pub fn render(report: &RunReport) -> String {
    let c = report.counts();
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<testsuites name="promptcheck" tests="{}" failures="{}" errors="{}" skipped="{}" time="{}" timestamp="{}">"#,
        c.total,
        c.failed,
        c.errors,
        c.not_run,
        secs(report.duration.as_millis() as u64),
        rfc3339(report.started_unix)
    );
    let mut tests: Vec<&str> = Vec::new();
    for r in &report.results {
        if !tests.contains(&r.test.as_str()) {
            tests.push(&r.test);
        }
    }
    for test in tests {
        let cases: Vec<&CaseResult> = report.results.iter().filter(|r| r.test == test).collect();
        let failures = cases.iter().filter(|r| r.status == Status::Fail).count();
        let errors = cases.iter().filter(|r| r.status == Status::Error).count();
        let time: u64 = cases.iter().map(|r| case_time(r)).sum();
        let _ = writeln!(
            out,
            r#"  <testsuite name="{}" tests="{}" failures="{failures}" errors="{errors}" time="{}">"#,
            escape(test),
            cases.len(),
            secs(time)
        );
        for r in cases {
            let name = if r.case.is_empty() {
                r.model.clone()
            } else {
                format!("{} [{}]", r.model, r.case)
            };
            let _ = write!(
                out,
                r#"    <testcase classname="{}" name="{}" time="{}""#,
                escape(test),
                escape(&name),
                secs(case_time(r))
            );
            match r.status {
                Status::Pass => {
                    let _ = writeln!(out, "/>");
                }
                Status::Fail | Status::Error => {
                    let (message, body) = details(r);
                    let (tag, kind) = if r.status == Status::Fail {
                        ("failure", "assertion")
                    } else {
                        ("error", "request")
                    };
                    let _ = writeln!(out, ">");
                    let _ = writeln!(
                        out,
                        r#"      <{tag} message="{}" type="{kind}">{}</{tag}>"#,
                        escape(&message),
                        escape(&body)
                    );
                    if let Some(answer) = r.runs.iter().find_map(|x| x.answer.as_deref()) {
                        let _ = writeln!(out, "      <system-out>{}</system-out>", escape(answer));
                    }
                    let _ = writeln!(out, "    </testcase>");
                }
            }
        }
        let _ = writeln!(out, "  </testsuite>");
    }
    let _ = writeln!(out, "</testsuites>");
    out
}

#[cfg(test)]
mod tests {
    use super::escape;

    #[test]
    fn escapes_markup_and_drops_control_characters() {
        assert_eq!(escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
        assert_eq!(escape("line\nnext"), "line\nnext");
    }
}
