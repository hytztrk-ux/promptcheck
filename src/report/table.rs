//! The human-readable terminal report.

use std::fmt::Write as _;

use super::{fmt_duration, fmt_int, fmt_usd, model_summaries, note, status_word};
use crate::assertions::Verdict;
use crate::diff::{self, Line};
use crate::i18n::{fill, Texts};
use crate::runner::{RunReport, Status};

/// Colors on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub color: bool,
}

impl Style {
    fn paint(&self, code: &str, s: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_owned()
        }
    }
    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    fn dim(&self, s: &str) -> String {
        self.paint("2", s)
    }
    fn red(&self, s: &str) -> String {
        self.paint("31", s)
    }
    fn green(&self, s: &str) -> String {
        self.paint("32", s)
    }
    fn yellow(&self, s: &str) -> String {
        self.paint("33", s)
    }
    fn accent(&self, s: &str) -> String {
        self.paint("1;34", s)
    }
    fn status(&self, st: Status, word: &str) -> String {
        match st {
            Status::Pass => self.paint("1;32", word),
            Status::Fail => self.paint("1;31", word),
            Status::Error => self.paint("1;33", word),
        }
    }
}

fn width(s: &str) -> usize {
    s.chars().count()
}

fn pad(s: &str, w: usize) -> String {
    let n = width(s);
    if n >= w {
        s.to_owned()
    } else {
        format!("{s}{}", " ".repeat(w - n))
    }
}

fn clip(s: &str, max: usize) -> String {
    if width(s) <= max {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// A plain table: the first column may be colored by the caller through
/// `paint_first`, widths are computed on the uncolored text.
fn grid(
    out: &mut String,
    header: &[&str],
    rows: &[Vec<String>],
    style: Style,
    paint_first: &dyn Fn(usize, &str) -> String,
) {
    let cols = header.len();
    let mut w: Vec<usize> = header.iter().map(|h| width(h)).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(cols) {
            w[i] = w[i].max(width(c));
        }
    }
    let line = |cells: Vec<String>| -> String {
        let mut s = String::new();
        for (i, c) in cells.into_iter().enumerate() {
            if i + 1 == cols {
                s.push_str(&c);
            } else {
                s.push_str(&c);
                s.push_str("  ");
            }
        }
        s.trim_end().to_owned()
    };
    let hdr: Vec<String> = header
        .iter()
        .enumerate()
        .map(|(i, h)| style.dim(&pad(h, if i + 1 == cols { 0 } else { w[i] })))
        .collect();
    let _ = writeln!(out, "{}", line(hdr));
    for (ri, r) in rows.iter().enumerate() {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let padded = pad(c, if i + 1 == cols { 0 } else { w[i] });
                if i == 0 {
                    // Pad first, then color, so escape codes do not shift columns.
                    let colored = paint_first(ri, c);
                    format!("{colored}{}", &padded[c.len()..])
                } else {
                    padded
                }
            })
            .collect();
        let _ = writeln!(out, "{}", line(cells));
    }
}

pub fn render(report: &RunReport, file: &str, t: &Texts, style: Style) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{} {} {}",
        style.accent("promptcheck"),
        style.dim("·"),
        fill(
            t.plan,
            &[
                &report.planned_tests,
                &report.planned_models,
                &report.planned_calls
            ]
        ) + &style.dim(&format!(" · {file}")),
    );
    let _ = writeln!(out);

    if report.results.is_empty() && report.not_run == 0 {
        let _ = writeln!(out, "{}", t.no_match);
        return out;
    }

    // Main table.
    let rows: Vec<Vec<String>> = report
        .results
        .iter()
        .map(|r| {
            vec![
                status_word(r.status, t).to_owned(),
                clip(&r.display_name(), 56),
                r.model.clone(),
                r.mean_latency()
                    .map(fmt_duration)
                    .unwrap_or_else(|| "-".into()),
                r.mean_tokens().map(fmt_int).unwrap_or_else(|| "-".into()),
                note(r, t),
            ]
        })
        .collect();
    let statuses: Vec<Status> = report.results.iter().map(|r| r.status).collect();
    grid(
        &mut out,
        &[
            t.h_status,
            t.h_test,
            t.h_model,
            t.h_latency,
            t.h_tokens,
            t.h_note,
        ],
        &rows,
        style,
        &|ri, s| style.status(statuses[ri], s),
    );

    // Failure details.
    let bad: Vec<_> = report
        .results
        .iter()
        .filter(|r| r.status != Status::Pass)
        .collect();
    if !bad.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", style.bold(t.failures));
        for r in bad {
            let _ = writeln!(out);
            let _ = writeln!(
                out,
                "{} {} {} {}",
                style.status(r.status, status_word(r.status, t)),
                style.bold(&r.display_name()),
                style.dim(t.on_model),
                r.model
            );
            let Some((idx, run)) = r
                .runs
                .iter()
                .enumerate()
                .find(|(_, x)| x.status != Status::Pass)
            else {
                continue;
            };
            if r.runs.len() > 1 {
                let _ = writeln!(
                    out,
                    "  {}",
                    style.dim(&format!("{} {}/{}", t.run_label, idx + 1, r.runs.len()))
                );
            }
            if let Some(e) = &run.error {
                let _ = writeln!(out, "  {} {e}", style.yellow("!"));
                continue;
            }
            for a in run.assertions.iter().filter(|a| a.verdict == Verdict::Fail) {
                let _ = writeln!(out, "  {} {}", style.red("x"), a.label);
                for line in a.message.lines() {
                    let _ = writeln!(out, "      {line}");
                }
                if a.diff {
                    let exp = a.expected.as_deref().unwrap_or("");
                    let got = a.got.as_deref().unwrap_or("");
                    let left = if a.kind == "snapshot" {
                        t.snapshot
                    } else {
                        t.expected
                    };
                    let _ = writeln!(
                        out,
                        "      {} {}",
                        style.red(&format!("- {left}")),
                        style.green(&format!("+ {}", t.got))
                    );
                    let d = diff::lines(exp, got);
                    let compacted = diff::compact(&d, 2);
                    for (shown, item) in compacted.iter().enumerate() {
                        if shown >= 40 {
                            let _ = writeln!(
                                out,
                                "      {}",
                                style.dim(&fill(t.more_lines, &[&(compacted.len() - shown)]))
                            );
                            break;
                        }
                        let text = match item {
                            None => style.dim("  ..."),
                            Some(Line::Same(s)) => format!("  {s}"),
                            Some(Line::Removed(s)) => style.red(&format!("- {s}")),
                            Some(Line::Added(s)) => style.green(&format!("+ {s}")),
                        };
                        let _ = writeln!(out, "      {text}");
                    }
                } else if let Some(got) = &a.got {
                    let _ = writeln!(out, "      {} {}", style.dim(&format!("{}:", t.got)), got);
                }
            }
        }
    }

    // Model comparison when more than one model ran.
    let models = model_summaries(&report.results);
    if models.len() > 1 {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", style.bold(t.models));
        let rows: Vec<Vec<String>> = models
            .iter()
            .map(|m| {
                vec![
                    m.model.clone(),
                    format!("{}/{}", m.passed, m.total),
                    m.mean_latency
                        .map(fmt_duration)
                        .unwrap_or_else(|| "-".into()),
                    m.tokens.map(fmt_int).unwrap_or_else(|| "-".into()),
                    m.cost.map(fmt_usd).unwrap_or_else(|| "-".into()),
                ]
            })
            .collect();
        grid(
            &mut out,
            &[t.h_model, t.h_passed, t.h_avg_latency, t.h_tokens, t.h_cost],
            &rows,
            style,
            &|_, s| s.to_owned(),
        );
    }

    // Summary.
    let c = report.counts();
    let _ = writeln!(out);
    let summary = fill(
        t.summary,
        &[
            &c.passed,
            &c.failed,
            &c.errors,
            &fmt_duration(report.duration),
        ],
    );
    let summary = if c.failed > 0 {
        style.red(&summary)
    } else if c.errors > 0 {
        style.yellow(&summary)
    } else {
        style.green(&summary)
    };
    let _ = writeln!(out, "{}", style.bold(&summary));
    if c.cached_answers > 0 {
        let _ = writeln!(
            out,
            "{}",
            style.dim(&fill(t.from_cache, &[&c.cached_answers]))
        );
    }
    if c.not_run > 0 {
        let _ = writeln!(out, "{}", fill(t.not_run, &[&c.not_run]));
    }
    if report.has_judge() {
        let _ = writeln!(out, "{}", style.dim(t.judge_note));
    }
    out
}
