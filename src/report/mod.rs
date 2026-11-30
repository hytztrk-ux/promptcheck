//! Output formats: terminal table, JSON, JUnit XML and Markdown.

mod json;
mod junit;
mod markdown;
mod table;

use std::time::Duration;

pub use json::render as json;
pub use junit::render as junit;
pub use markdown::render as markdown;
pub use table::{render as table, Style};

use crate::assertions::Verdict;
use crate::i18n::Texts;
use crate::runner::{CaseResult, RunResult, Status};

/// `850 ms`, `1.2 s`, `2m 05s`.
pub fn fmt_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", d.as_secs_f64())
    } else {
        let s = d.as_secs();
        format!("{}m {:02}s", s / 60, s % 60)
    }
}

/// US dollars with as many decimals as small amounts need.
pub fn fmt_usd(v: f64) -> String {
    if v == 0.0 {
        return "$0".to_owned();
    }
    let s = if v < 0.01 {
        format!("{v:.6}")
    } else {
        format!("{v:.4}")
    };
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("${s}")
}

/// Digits in groups of three, separated by spaces: `12 345`.
pub fn fmt_int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub fn status_word(s: Status, t: &Texts) -> &'static str {
    match s {
        Status::Pass => t.pass,
        Status::Fail => t.fail,
        Status::Error => t.error,
    }
}

/// The short note shown in the table's last column.
pub fn note(r: &CaseResult, t: &Texts) -> String {
    use crate::i18n::fill;
    let mut parts: Vec<String> = Vec::new();
    let repeated = r.runs.len() > 1 || r.required_passes > 1;
    if repeated {
        parts.push(fill(
            t.n_runs_passed,
            &[&r.passed_runs, &r.runs.len(), &r.required_passes],
        ));
    }
    if r.status != Status::Pass {
        if let Some(run) = first_bad_run(r) {
            if let Some(e) = &run.error {
                parts.push(crate::provider::shorten(e, 70));
            } else if !repeated {
                let total = run
                    .assertions
                    .iter()
                    .filter(|a| a.verdict != Verdict::Skip)
                    .count();
                let failed = run
                    .assertions
                    .iter()
                    .filter(|a| a.verdict == Verdict::Fail)
                    .count();
                parts.push(fill(t.n_assertions_failed, &[&failed, &total]));
            }
        }
    }
    if r.runs.iter().all(|x| x.cached) {
        parts.push(t.n_cached.to_owned());
    }
    parts.join("; ")
}

/// The first run that did not pass, for the detail section.
pub fn first_bad_run(r: &CaseResult) -> Option<&RunResult> {
    r.runs.iter().find(|x| x.status != Status::Pass)
}

/// Per-model aggregates for the comparison section.
#[derive(Debug, Clone)]
pub struct ModelSummary {
    pub model: String,
    pub passed: usize,
    pub total: usize,
    pub mean_latency: Option<Duration>,
    pub tokens: Option<u64>,
    pub cost: Option<f64>,
}

pub fn model_summaries(results: &[CaseResult]) -> Vec<ModelSummary> {
    let mut out: Vec<ModelSummary> = Vec::new();
    for r in results {
        let idx = match out.iter().position(|m| m.model == r.model) {
            Some(i) => i,
            None => {
                out.push(ModelSummary {
                    model: r.model.clone(),
                    passed: 0,
                    total: 0,
                    mean_latency: None,
                    tokens: None,
                    cost: None,
                });
                out.len() - 1
            }
        };
        let m = &mut out[idx];
        m.total += 1;
        if r.status == Status::Pass {
            m.passed += 1;
        }
        for run in &r.runs {
            if let Some(total) = run.usage.and_then(|u| u.total()) {
                m.tokens = Some(m.tokens.unwrap_or(0) + total);
            }
            if let Some(c) = run.cost_usd {
                m.cost = Some(m.cost.unwrap_or(0.0) + c);
            }
        }
    }
    for m in &mut out {
        let lat: Vec<u64> = results
            .iter()
            .filter(|r| r.model == m.model)
            .flat_map(|r| r.runs.iter().filter_map(|x| x.latency_ms))
            .collect();
        if !lat.is_empty() {
            m.mean_latency = Some(Duration::from_millis(
                lat.iter().sum::<u64>() / lat.len() as u64,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(fmt_duration(Duration::from_millis(850)), "850 ms");
        assert_eq!(fmt_duration(Duration::from_millis(1250)), "1.2 s");
        assert_eq!(fmt_duration(Duration::from_secs(125)), "2m 05s");
        assert_eq!(fmt_usd(0.0005), "$0.0005");
        assert_eq!(fmt_usd(0.000_123_4), "$0.000123");
        assert_eq!(fmt_usd(1.5), "$1.5");
        assert_eq!(fmt_usd(0.0), "$0");
        assert_eq!(fmt_int(12_345), "12 345");
        assert_eq!(fmt_int(999), "999");
        assert_eq!(fmt_int(1_000_000), "1 000 000");
    }
}
