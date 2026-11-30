//! A Markdown report, e.g. for a pull request comment or a CI job summary.

use std::fmt::Write as _;

use super::{fmt_duration, fmt_int, fmt_usd, model_summaries, note, status_word};
use crate::assertions::Verdict;
use crate::diff::{self, Line};
use crate::i18n::{fill, Texts};
use crate::runner::{RunReport, Status};
use crate::timefmt::rfc3339;

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

pub fn render(report: &RunReport, file: &str, t: &Texts) -> String {
    let c = report.counts();
    let mut out = String::new();
    let _ = writeln!(out, "## promptcheck");
    let _ = writeln!(out);
    let icon = if c.failed > 0 {
        t.fail
    } else if c.errors > 0 {
        t.error
    } else {
        t.pass
    };
    let _ = writeln!(
        out,
        "**{icon}**: {}  ",
        fill(
            t.summary,
            &[
                &c.passed,
                &c.failed,
                &c.errors,
                &fmt_duration(report.duration)
            ]
        )
    );
    let _ = writeln!(
        out,
        "`{}` · {} · {}",
        cell(file),
        fill(
            t.plan,
            &[
                &report.planned_tests,
                &report.planned_models,
                &report.planned_calls
            ]
        ),
        rfc3339(report.started_unix)
    );
    if c.cached_answers > 0 {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", fill(t.from_cache, &[&c.cached_answers]));
    }
    if c.not_run > 0 {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", fill(t.not_run, &[&c.not_run]));
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| {} | {} | {} | {} | {} | {} |",
        t.h_status, t.h_test, t.h_model, t.h_latency, t.h_tokens, t.h_note
    );
    let _ = writeln!(out, "|---|---|---|---:|---:|---|");
    for r in &report.results {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} |",
            status_word(r.status, t),
            cell(&r.display_name()),
            cell(&r.model),
            r.mean_latency()
                .map(fmt_duration)
                .unwrap_or_else(|| "-".into()),
            r.mean_tokens().map(fmt_int).unwrap_or_else(|| "-".into()),
            cell(&note(r, t))
        );
    }

    let models = model_summaries(&report.results);
    if models.len() > 1 {
        let _ = writeln!(out);
        let _ = writeln!(out, "### {}", t.models);
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            t.h_model, t.h_passed, t.h_avg_latency, t.h_tokens, t.h_cost
        );
        let _ = writeln!(out, "|---|---:|---:|---:|---:|");
        for m in models {
            let _ = writeln!(
                out,
                "| {} | {}/{} | {} | {} | {} |",
                cell(&m.model),
                m.passed,
                m.total,
                m.mean_latency
                    .map(fmt_duration)
                    .unwrap_or_else(|| "-".into()),
                m.tokens.map(fmt_int).unwrap_or_else(|| "-".into()),
                m.cost.map(fmt_usd).unwrap_or_else(|| "-".into()),
            );
        }
    }

    let bad: Vec<_> = report
        .results
        .iter()
        .filter(|r| r.status != Status::Pass)
        .collect();
    if !bad.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "### {}", t.failures);
        for r in bad {
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "#### {} `{}` {} `{}`",
                status_word(r.status, t),
                r.display_name().replace('`', "'"),
                t.on_model,
                r.model
            );
            let _ = writeln!(out);
            let Some(run) = r.runs.iter().find(|x| x.status != Status::Pass) else {
                continue;
            };
            if let Some(e) = &run.error {
                let _ = writeln!(out, "- {}", cell(e));
                continue;
            }
            for a in run.assertions.iter().filter(|a| a.verdict == Verdict::Fail) {
                let _ = writeln!(out, "- **{}**: {}", cell(&a.label), cell(&a.message));
                if a.diff {
                    let d = diff::lines(
                        a.expected.as_deref().unwrap_or(""),
                        a.got.as_deref().unwrap_or(""),
                    );
                    let _ = writeln!(out);
                    let _ = writeln!(out, "  ```diff");
                    for item in diff::compact(&d, 2).into_iter().take(60) {
                        let line = match item {
                            None => "  ...".to_owned(),
                            Some(Line::Same(s)) => format!("  {s}"),
                            Some(Line::Removed(s)) => format!("- {s}"),
                            Some(Line::Added(s)) => format!("+ {s}"),
                        };
                        let _ = writeln!(out, "  {}", line.replace("```", "'''"));
                    }
                    let _ = writeln!(out, "  ```");
                } else if let Some(g) = &a.got {
                    let _ = writeln!(out, "  - {}: `{}`", t.got, g.replace('`', "'"));
                }
            }
        }
    }
    if report.has_judge() {
        let _ = writeln!(out);
        let _ = writeln!(out, "_{}_", t.judge_note);
    }
    out
}
