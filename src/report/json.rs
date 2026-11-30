//! `--format json`: everything in the report, keys always in English.

use serde_json::{json, Value};

use crate::runner::RunReport;
use crate::timefmt::rfc3339;

pub fn render(report: &RunReport, file: &str) -> String {
    let results: Vec<Value> = report
        .results
        .iter()
        .map(|r| {
            let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
            if let Some(runs) = v.get_mut("runs").and_then(Value::as_array_mut) {
                for run in runs {
                    if let Some(u) = run.get_mut("usage").filter(|u| !u.is_null()) {
                        let total = match (
                            u.get("input").and_then(Value::as_u64),
                            u.get("output").and_then(Value::as_u64),
                        ) {
                            (Some(a), Some(b)) => json!(a + b),
                            _ => Value::Null,
                        };
                        u["total"] = total;
                    }
                }
            }
            v
        })
        .collect();
    let doc = json!({
        "tool": "promptcheck",
        "version": env!("CARGO_PKG_VERSION"),
        "file": file,
        "started_at": rfc3339(report.started_unix),
        "duration_ms": report.duration.as_millis() as u64,
        "exit_code": report.exit_code(),
        "summary": report.counts(),
        "results": results,
    });
    let mut s = serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_owned());
    s.push('\n');
    s
}
