//! Recorded answers. One plain text file per test, case and model, so changes
//! show up as readable diffs in code review:
//!
//! `<snapshot_dir>/<test>/<model>.txt`, or `<model>--<case id>.txt` for tests
//! with several variable combinations.

use std::path::{Path, PathBuf};

/// File-system friendly version of a name.
pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') || out.ends_with('.') {
        out.pop();
    }
    if out.is_empty() {
        out.push('_');
    }
    out
}

pub fn path(dir: &Path, test: &str, model: &str, case_id: Option<&str>) -> PathBuf {
    let file = match case_id {
        Some(id) => format!("{}--{id}.txt", slug(model)),
        None => format!("{}.txt", slug(model)),
    };
    dir.join(slug(test)).join(file)
}

/// The recorded answer, `Ok(None)` if there is none yet.
pub fn read(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(normalize(&s))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn write(path: &Path, answer: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut text = normalize(answer);
    text.push('\n');
    std::fs::write(path, text)
}

/// Line endings normalized to `\n`, trailing whitespace at the end removed.
/// Snapshots compare equal after this.
pub fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_safe_file_names() {
        assert_eq!(slug("Summarize ticket (v2)"), "summarize-ticket-v2");
        assert_eq!(slug("çay/kahve"), "ay-kahve");
        assert_eq!(slug("///"), "_");
        assert_eq!(slug("gpt.small"), "gpt.small");
    }

    #[test]
    fn write_then_read() {
        let dir = tempfile::tempdir().unwrap();
        let p = path(dir.path(), "My test", "local", Some("ab12cd34"));
        assert!(p.ends_with("my-test/local--ab12cd34.txt"));
        assert_eq!(read(&p).unwrap(), None);
        write(&p, "line one\r\nline two  \n\n").unwrap();
        assert_eq!(read(&p).unwrap().unwrap(), "line one\nline two");
    }
}
