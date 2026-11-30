//! promptcheck: a test runner for prompts.
//!
//! The binary is a thin layer over this library. The pieces are:
//!
//! * [`config`]: loading and validating `promptcheck.toml`,
//! * [`provider`]: request building and response parsing for the
//!   OpenAI-compatible, Anthropic and Gemini APIs, with retries,
//! * [`assertions`]: checking one answer against the expectations,
//! * [`runner`]: planning, concurrency, repeats, cache and snapshots,
//! * [`report`]: terminal table, JSON, JUnit XML and Markdown output.

pub mod assertions;
pub mod cache;
pub mod config;
pub mod diff;
pub mod i18n;
pub mod jsonpath;
pub mod provider;
pub mod report;
pub mod runner;
pub mod schema;
pub mod snapshot;
pub mod template;
pub mod timefmt;
