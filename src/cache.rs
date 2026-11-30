//! Response cache: one small JSON file per request, keyed by
//! [`crate::provider::cache_key`]. Nothing secret is stored, only the answer,
//! the reported usage and the measured latency.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::provider::Completion;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub completion: Completion,
    pub latency_ms: u64,
    pub created_unix: u64,
}

impl Entry {
    pub fn latency(&self) -> Duration {
        Duration::from_millis(self.latency_ms)
    }
}

#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
    enabled: bool,
}

impl Cache {
    pub fn new(dir: &Path, enabled: bool) -> Cache {
        Cache {
            dir: dir.to_owned(),
            enabled,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    fn path(&self, key: &str) -> PathBuf {
        let prefix = key.get(..2).unwrap_or("00");
        self.dir.join(prefix).join(format!("{key}.json"))
    }

    /// A cached entry, or `None` if missing, disabled or unreadable.
    pub fn get(&self, key: &str) -> Option<Entry> {
        if !self.enabled {
            return None;
        }
        let text = std::fs::read_to_string(self.path(key)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Store an entry. Errors are returned but callers may ignore them: a
    /// cache that cannot be written only costs tokens, not correctness.
    pub fn put(&self, key: &str, entry: &Entry) -> std::io::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        let path = self.path(key);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("tmp{}-{n}", std::process::id()));
        let json = serde_json::to_string_pretty(entry).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            completion: Completion {
                text: "Paris".into(),
                usage: None,
                finish_reason: Some("stop".into()),
            },
            latency_ms: 120,
            created_unix: 1,
        }
    }

    #[test]
    fn round_trip_and_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cache::new(dir.path(), true);
        assert!(c.get("abcdef").is_none());
        c.put("abcdef", &entry()).unwrap();
        let e = c.get("abcdef").unwrap();
        assert_eq!(e.completion.text, "Paris");
        assert_eq!(e.latency(), Duration::from_millis(120));
        assert!(dir.path().join("ab").join("abcdef.json").exists());

        let off = Cache::new(dir.path(), false);
        assert!(off.get("abcdef").is_none());
        off.put("zzzz", &entry()).unwrap();
        assert!(!dir.path().join("zz").exists());
    }

    #[test]
    fn corrupt_entries_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cache::new(dir.path(), true);
        std::fs::create_dir_all(dir.path().join("ab")).unwrap();
        std::fs::write(dir.path().join("ab").join("abcd.json"), "{not json").unwrap();
        assert!(c.get("abcd").is_none());
    }
}
