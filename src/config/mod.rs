//! The test file: loading `promptcheck.toml`, `${ENV}` substitution, defaults
//! and validation.
//!
//! Loading happens in four steps:
//!
//! 1. the file is parsed into the raw structures as written (syntax errors and
//!    unknown keys carry line numbers),
//! 2. `${VAR}` references in string values are substituted,
//! 3. the tree is parsed again with the substituted values,
//! 4. everything is converted into typed structures and validated. All
//!    validation problems are collected and reported together.

mod env;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};

pub use env::{substitute, EnvLookup};

use crate::jsonpath::JsonPath;
use crate::template;

/// The commented example written by `promptcheck init`.
pub const EXAMPLE_CONFIG: &str = include_str!("../../promptcheck.example.toml");

/// Upper bound on the number of variable combinations of one test.
pub const MAX_CASES: usize = 256;

/// Errors produced while loading a test file.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid TOML: {0}")]
    Syntax(#[from] toml::de::Error),
    #[error("in `{path}`: {message}")]
    Env { path: String, message: String },
    #[error("invalid test file:\n{}", format_list(.0))]
    Invalid(Vec<String>),
}

fn format_list(items: &[String]) -> String {
    items
        .iter()
        .map(|s| format!("  - {s}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// How to treat `${VAR}` references to unset variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvMode {
    /// An unset variable is an error (used by `run`).
    Strict,
    /// An unset variable becomes an empty string and a warning (used by
    /// `check` and `list`, which never send a request).
    Lenient,
}

/// Output language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    En,
    Tr,
}

impl Language {
    pub fn parse(s: &str) -> Option<Language> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Some(Language::En),
            "tr" | "turkish" | "türkçe" | "turkce" => Some(Language::Tr),
            _ => None,
        }
    }
}

/// API shape a provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "openai",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Gemini => "gemini",
        }
    }

    fn default_base_url(self) -> &'static str {
        match self {
            ProviderKind::OpenAi => "https://api.openai.com/v1",
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::Gemini => "https://generativelanguage.googleapis.com",
        }
    }
}

/// A configured endpoint.
#[derive(Clone)]
pub struct Provider {
    pub name: String,
    pub kind: ProviderKind,
    /// Base URL without a trailing slash.
    pub base_url: String,
    /// Secret. Never printed; see the `Debug` impl.
    pub api_key: Option<String>,
    /// Extra request headers. Values are treated as secrets as well.
    pub headers: Vec<(String, String)>,
    /// OpenAI-compatible only: name of the output-limit field.
    pub max_tokens_field: String,
    /// Anthropic only: value of the `anthropic-version` header.
    pub anthropic_version: String,
}

impl fmt::Debug for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Provider")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .field(
                "headers",
                &self
                    .headers
                    .iter()
                    .map(|(k, _)| (k.as_str(), "<redacted>"))
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl Provider {
    /// Every secret value this provider may send, so error messages can be
    /// scrubbed before they are shown.
    pub fn secrets(&self) -> Vec<&str> {
        let mut s: Vec<&str> = Vec::new();
        if let Some(k) = &self.api_key {
            if k.len() >= 4 {
                s.push(k);
            }
        }
        for (_, v) in &self.headers {
            if v.len() >= 4 {
                s.push(v);
            }
        }
        s
    }
}

/// Price in US dollars per one million tokens, as entered by the user.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
}

/// A model alias that tests refer to.
#[derive(Debug, Clone)]
pub struct Model {
    pub name: String,
    /// Index into [`Config::providers`].
    pub provider: usize,
    /// Model identifier sent to the API.
    pub model: String,
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
    pub timeout: Option<Duration>,
    pub price: Option<Price>,
}

/// Run-wide defaults.
#[derive(Debug, Clone)]
pub struct Defaults {
    pub temperature: Option<f64>,
    pub max_tokens: u32,
    pub timeout: Duration,
    pub retries: u32,
    pub retry_delay: Duration,
    pub concurrency: usize,
    pub repeat: u32,
    pub pass_rate: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

/// A chat message; `content` may contain `{{var}}` placeholders.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

/// One combination of variables.
#[derive(Debug, Clone)]
pub struct Case {
    /// Short human label, empty when the test has a single case.
    pub label: String,
    pub vars: BTreeMap<String, String>,
    /// Stable short id derived from the variables (for snapshot files).
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    #[default]
    Chars,
    Words,
}

/// One expectation. String values may contain `{{var}}` placeholders.
#[derive(Debug, Clone)]
pub enum Assertion {
    Contains {
        values: Vec<String>,
        ignore_case: bool,
        any: bool,
    },
    NotContains {
        values: Vec<String>,
        ignore_case: bool,
    },
    Equals {
        value: String,
        ignore_case: bool,
        trim: bool,
    },
    Regex {
        pattern: String,
        ignore_case: bool,
    },
    StartsWith {
        value: String,
        ignore_case: bool,
    },
    EndsWith {
        value: String,
        ignore_case: bool,
    },
    Length {
        min: Option<usize>,
        max: Option<usize>,
        unit: LengthUnit,
    },
    IsJson,
    JsonSchema {
        schema: serde_json::Value,
    },
    JsonPath {
        path: JsonPath,
        equals: Option<serde_json::Value>,
    },
    Latency {
        max: Duration,
    },
    Tokens {
        max_total: Option<u64>,
        max_input: Option<u64>,
        max_output: Option<u64>,
    },
    Cost {
        max: f64,
    },
    Judge {
        rubric: String,
        /// Index into [`Config::models`].
        model: usize,
    },
    Snapshot,
}

impl Assertion {
    /// The `type` name as written in the test file.
    pub fn type_name(&self) -> &'static str {
        match self {
            Assertion::Contains { .. } => "contains",
            Assertion::NotContains { .. } => "not_contains",
            Assertion::Equals { .. } => "equals",
            Assertion::Regex { .. } => "regex",
            Assertion::StartsWith { .. } => "starts_with",
            Assertion::EndsWith { .. } => "ends_with",
            Assertion::Length { .. } => "length",
            Assertion::IsJson => "is_json",
            Assertion::JsonSchema { .. } => "json_schema",
            Assertion::JsonPath { .. } => "json_path",
            Assertion::Latency { .. } => "latency",
            Assertion::Tokens { .. } => "tokens",
            Assertion::Cost { .. } => "cost",
            Assertion::Judge { .. } => "judge",
            Assertion::Snapshot => "snapshot",
        }
    }

    /// `false` only for assertions whose verdict can change between runs
    /// for the same answer.
    pub fn deterministic(&self) -> bool {
        !matches!(self, Assertion::Judge { .. } | Assertion::Latency { .. })
    }

    /// Strings in this assertion that may contain placeholders.
    fn templates(&self) -> Vec<&str> {
        match self {
            Assertion::Contains { values, .. } | Assertion::NotContains { values, .. } => {
                values.iter().map(String::as_str).collect()
            }
            Assertion::Equals { value, .. }
            | Assertion::StartsWith { value, .. }
            | Assertion::EndsWith { value, .. } => vec![value],
            Assertion::Regex { pattern, .. } => vec![pattern],
            Assertion::Judge { rubric, .. } => vec![rubric],
            _ => Vec::new(),
        }
    }
}

/// A test with all defaults applied.
#[derive(Debug, Clone)]
pub struct Test {
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    /// Indexes into [`Config::models`].
    pub models: Vec<usize>,
    /// Messages, with the `system` / `prompt` shorthand already expanded.
    pub messages: Vec<Message>,
    pub cases: Vec<Case>,
    pub assertions: Vec<Assertion>,
    pub repeat: Option<u32>,
    pub pass_rate: Option<f64>,
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
    pub timeout: Option<Duration>,
}

/// A fully loaded and validated test file.
#[derive(Debug, Clone)]
pub struct Config {
    pub path: PathBuf,
    pub language: Option<Language>,
    pub defaults: Defaults,
    pub cache_dir: PathBuf,
    pub snapshot_dir: PathBuf,
    pub providers: Vec<Provider>,
    pub models: Vec<Model>,
    pub tests: Vec<Test>,
    /// Non-fatal findings, e.g. unset variables in lenient mode.
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Raw structures, as written in the file.

/// A duration written as `"30s"`, `"500ms"`, `"2m"`, `"1h"` or a plain number
/// of seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dur(pub Duration);

impl<'de> Deserialize<'de> for Dur {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Int(u64),
            Float(f64),
            Str(String),
        }
        match Raw::deserialize(d)? {
            Raw::Int(n) => Ok(Dur(Duration::from_secs(n))),
            Raw::Float(f) if f >= 0.0 && f.is_finite() => Ok(Dur(Duration::from_secs_f64(f))),
            Raw::Float(_) => Err(serde::de::Error::custom("duration must be positive")),
            Raw::Str(s) => parse_duration(&s)
                .map(Dur)
                .map_err(serde::de::Error::custom),
        }
    }
}

/// Parse `"1h 30m"`, `"250ms"`, `"2.5s"`, `"45"`.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("empty duration".to_owned());
    }
    if let Ok(n) = t.parse::<f64>() {
        if n >= 0.0 && n.is_finite() {
            return Ok(Duration::from_secs_f64(n));
        }
    }
    let mut total = Duration::ZERO;
    for part in t.split_whitespace() {
        let split = part
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .ok_or_else(|| format!("missing unit in duration `{s}` (use ms, s, m or h)"))?;
        let (num, unit) = part.split_at(split);
        let n: f64 = num
            .parse()
            .map_err(|_| format!("invalid number in duration `{s}`"))?;
        let secs = match unit {
            "ms" => n / 1000.0,
            "s" | "sec" => n,
            "m" | "min" => n * 60.0,
            "h" => n * 3600.0,
            _ => {
                return Err(format!(
                    "unknown unit `{unit}` in duration `{s}` (use ms, s, m or h)"
                ))
            }
        };
        total += Duration::from_secs_f64(secs);
    }
    Ok(total)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    language: Option<String>,
    #[serde(default)]
    defaults: RawDefaults,
    #[serde(default)]
    storage: RawStorage,
    #[serde(default, rename = "provider")]
    providers: Vec<RawProvider>,
    #[serde(default, rename = "model")]
    models: Vec<RawModel>,
    #[serde(default, rename = "test")]
    tests: Vec<RawTest>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDefaults {
    temperature: Option<f64>,
    max_tokens: Option<u32>,
    timeout: Option<Dur>,
    retries: Option<u32>,
    retry_delay: Option<Dur>,
    concurrency: Option<usize>,
    models: Option<Vec<String>>,
    judge: Option<String>,
    repeat: Option<u32>,
    pass_rate: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStorage {
    cache_dir: Option<PathBuf>,
    snapshot_dir: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProvider {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    base_url: Option<String>,
    api_key: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    max_tokens_field: Option<String>,
    anthropic_version: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPrice {
    input: f64,
    output: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModel {
    name: String,
    provider: String,
    model: String,
    temperature: Option<f64>,
    max_tokens: Option<u32>,
    timeout: Option<Dur>,
    price: Option<RawPrice>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTest {
    name: String,
    description: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    models: Option<Vec<String>>,
    system: Option<String>,
    prompt: Option<String>,
    messages: Option<Vec<Message>>,
    #[serde(default)]
    vars: BTreeMap<String, toml::Value>,
    #[serde(default)]
    matrix: BTreeMap<String, Vec<toml::Value>>,
    #[serde(default)]
    cases: Vec<BTreeMap<String, toml::Value>>,
    #[serde(default, rename = "assert")]
    assertions: Vec<RawAssertion>,
    repeat: Option<u32>,
    pass_rate: Option<f64>,
    temperature: Option<f64>,
    max_tokens: Option<u32>,
    timeout: Option<Dur>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RawAssertion {
    Contains {
        value: Option<String>,
        values: Option<Vec<String>>,
        #[serde(default)]
        ignore_case: bool,
        #[serde(default)]
        any: bool,
    },
    NotContains {
        value: Option<String>,
        values: Option<Vec<String>>,
        #[serde(default)]
        ignore_case: bool,
    },
    Equals {
        value: String,
        #[serde(default)]
        ignore_case: bool,
        #[serde(default = "default_true")]
        trim: bool,
    },
    Regex {
        pattern: String,
        #[serde(default)]
        ignore_case: bool,
    },
    StartsWith {
        value: String,
        #[serde(default)]
        ignore_case: bool,
    },
    EndsWith {
        value: String,
        #[serde(default)]
        ignore_case: bool,
    },
    Length {
        min: Option<usize>,
        max: Option<usize>,
        #[serde(default)]
        unit: LengthUnit,
    },
    IsJson {},
    JsonSchema {
        schema: toml::Value,
    },
    JsonPath {
        path: String,
        equals: Option<toml::Value>,
    },
    Latency {
        max: Dur,
    },
    Tokens {
        max: Option<u64>,
        max_input: Option<u64>,
        max_output: Option<u64>,
    },
    Cost {
        max: f64,
    },
    Judge {
        rubric: String,
        model: Option<String>,
    },
    Snapshot {},
}

// ---------------------------------------------------------------------------
// Loading.

impl Config {
    /// Load from a file using the process environment.
    pub fn load(path: &Path, mode: EnvMode) -> Result<Config, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        let lookup = |name: &str| std::env::var(name).ok();
        Self::parse(&text, path, mode, &lookup)
    }

    /// Parse from a string. `path` is used to resolve relative directories.
    pub fn parse(
        text: &str,
        path: &Path,
        mode: EnvMode,
        env: EnvLookup<'_>,
    ) -> Result<Config, ConfigError> {
        // Step 1: structure check with line numbers.
        let _: RawConfig = toml::from_str(text)?;
        // Step 2: substitution.
        let mut value: toml::Value = toml::from_str(text)?;
        let missing = std::cell::RefCell::new(Vec::<String>::new());
        let lenient = |name: &str| match env(name) {
            Some(v) => Some(v),
            None => {
                let mut m = missing.borrow_mut();
                if !m.iter().any(|x| x == name) {
                    m.push(name.to_owned());
                }
                Some(String::new())
            }
        };
        match mode {
            EnvMode::Strict => env::substitute_value(&mut value, "", env)?,
            EnvMode::Lenient => env::substitute_value(&mut value, "", &lenient)?,
        }
        // Step 3: typed parse of the substituted tree.
        let raw = RawConfig::deserialize(value)?;
        let mut cfg = build(raw, path)?;
        for name in missing.into_inner() {
            cfg.warnings.push(format!(
                "environment variable `{name}` is not set (needed by `promptcheck run`)"
            ));
        }
        Ok(cfg)
    }

    pub fn provider_of(&self, model: &Model) -> &Provider {
        &self.providers[model.provider]
    }

    /// Number of model calls a full run makes, judge calls not included.
    pub fn planned_calls(&self, tests: &[&Test], repeat_override: Option<u32>) -> usize {
        tests
            .iter()
            .map(|t| {
                let repeat = repeat_override.or(t.repeat).unwrap_or(self.defaults.repeat) as usize;
                t.cases.len() * t.models.len() * repeat
            })
            .sum()
    }
}

fn toml_scalar_to_string(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::String(s) => Some(s.clone()),
        toml::Value::Integer(i) => Some(i.to_string()),
        toml::Value::Float(f) => Some(f.to_string()),
        toml::Value::Boolean(b) => Some(b.to_string()),
        toml::Value::Datetime(d) => Some(d.to_string()),
        _ => None,
    }
}

fn toml_to_json(v: &toml::Value) -> serde_json::Value {
    match v {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::from(*i),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
        toml::Value::Array(a) => serde_json::Value::Array(a.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => serde_json::Value::Object(
            t.iter()
                .map(|(k, v)| (k.clone(), toml_to_json(v)))
                .collect(),
        ),
    }
}

fn short_hash(s: &str) -> String {
    let digest = Sha256::digest(s.as_bytes());
    digest[..4].iter().map(|b| format!("{b:02x}")).collect()
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn check_temperature(t: Option<f64>, at: &str, errors: &mut Vec<String>) {
    if let Some(t) = t {
        if !(0.0..=2.0).contains(&t) {
            errors.push(format!("{at}: temperature must be between 0 and 2"));
        }
    }
}

fn check_max_tokens(m: Option<u32>, at: &str, errors: &mut Vec<String>) {
    if m == Some(0) {
        errors.push(format!("{at}: max_tokens must be at least 1"));
    }
}

fn check_pass_rate(p: Option<f64>, at: &str, errors: &mut Vec<String>) {
    if let Some(p) = p {
        if !(p > 0.0 && p <= 1.0) {
            errors.push(format!(
                "{at}: pass_rate must be greater than 0 and at most 1"
            ));
        }
    }
}

fn check_repeat(r: Option<u32>, at: &str, errors: &mut Vec<String>) {
    if let Some(r) = r {
        if !(1..=100).contains(&r) {
            errors.push(format!("{at}: repeat must be between 1 and 100"));
        }
    }
}

fn build(raw: RawConfig, path: &Path) -> Result<Config, ConfigError> {
    let mut errors = Vec::new();
    let base_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let language = match raw.language.as_deref() {
        None | Some("") => None,
        Some(s) => match Language::parse(s) {
            Some(l) => Some(l),
            None => {
                errors.push(format!(
                    "language: `{s}` is not supported (use \"en\" or \"tr\")"
                ));
                None
            }
        },
    };

    // Defaults.
    let d = &raw.defaults;
    check_temperature(d.temperature, "defaults", &mut errors);
    check_max_tokens(d.max_tokens, "defaults", &mut errors);
    check_pass_rate(d.pass_rate, "defaults", &mut errors);
    check_repeat(d.repeat, "defaults", &mut errors);
    let concurrency = d.concurrency.unwrap_or(4);
    if !(1..=64).contains(&concurrency) {
        errors.push("defaults: concurrency must be between 1 and 64".to_owned());
    }
    let retries = d.retries.unwrap_or(2);
    if retries > 10 {
        errors.push("defaults: retries must be at most 10".to_owned());
    }
    let timeout = d.timeout.map(|x| x.0).unwrap_or(Duration::from_secs(60));
    if timeout.is_zero() {
        errors.push("defaults: timeout must be greater than zero".to_owned());
    }
    let defaults = Defaults {
        temperature: d.temperature,
        max_tokens: d.max_tokens.unwrap_or(512),
        timeout,
        retries,
        retry_delay: d.retry_delay.map(|x| x.0).unwrap_or(Duration::from_secs(1)),
        concurrency,
        repeat: d.repeat.unwrap_or(1),
        pass_rate: d.pass_rate.unwrap_or(1.0),
    };

    // Providers.
    let mut providers = Vec::new();
    let mut seen = HashSet::new();
    for (i, p) in raw.providers.into_iter().enumerate() {
        let at = if p.name.is_empty() {
            format!("provider[{i}]")
        } else {
            format!("provider `{}`", p.name)
        };
        if p.name.trim().is_empty() {
            errors.push(format!("{at}: name must not be empty"));
        } else if !seen.insert(p.name.clone()) {
            errors.push(format!("{at}: duplicate provider name"));
        }
        let kind = match p.kind.as_str() {
            "openai" | "openai-compatible" | "openai_compatible" => ProviderKind::OpenAi,
            "anthropic" => ProviderKind::Anthropic,
            "gemini" => ProviderKind::Gemini,
            other => {
                errors.push(format!(
                    "{at}: unknown type `{other}` (use \"openai\", \"anthropic\" or \"gemini\")"
                ));
                ProviderKind::OpenAi
            }
        };
        let base_url = p
            .base_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| kind.default_base_url().to_owned());
        let base_url = base_url.trim().trim_end_matches('/').to_owned();
        match reqwest::Url::parse(&base_url) {
            Ok(u) if u.scheme() == "http" || u.scheme() == "https" => {}
            _ => errors.push(format!("{at}: base_url `{base_url}` is not an http(s) URL")),
        }
        let api_key = p.api_key.filter(|k| !k.is_empty());
        let mut headers = Vec::new();
        for (k, v) in p.headers {
            if reqwest::header::HeaderName::from_bytes(k.as_bytes()).is_err() {
                errors.push(format!("{at}: `{k}` is not a valid header name"));
            } else if reqwest::header::HeaderValue::from_str(&v).is_err() {
                errors.push(format!("{at}: the value of header `{k}` is not valid"));
            }
            headers.push((k, v));
        }
        if let Some(k) = &api_key {
            if reqwest::header::HeaderValue::from_str(k).is_err() {
                errors.push(format!(
                    "{at}: api_key contains characters not allowed in a header"
                ));
            }
        }
        let max_tokens_field = p
            .max_tokens_field
            .unwrap_or_else(|| "max_tokens".to_owned());
        if kind == ProviderKind::OpenAi
            && max_tokens_field != "max_tokens"
            && max_tokens_field != "max_completion_tokens"
        {
            errors.push(format!(
                "{at}: max_tokens_field must be \"max_tokens\" or \"max_completion_tokens\""
            ));
        }
        providers.push(Provider {
            name: p.name,
            kind,
            base_url,
            api_key,
            headers,
            max_tokens_field,
            anthropic_version: p
                .anthropic_version
                .unwrap_or_else(|| "2023-06-01".to_owned()),
        });
    }

    // Models.
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    for (i, m) in raw.models.into_iter().enumerate() {
        let at = if m.name.is_empty() {
            format!("model[{i}]")
        } else {
            format!("model `{}`", m.name)
        };
        if m.name.trim().is_empty() {
            errors.push(format!("{at}: name must not be empty"));
        } else if !seen.insert(m.name.clone()) {
            errors.push(format!("{at}: duplicate model name"));
        }
        if m.model.trim().is_empty() {
            errors.push(format!("{at}: model must not be empty"));
        }
        let provider = match providers.iter().position(|p| p.name == m.provider) {
            Some(i) => i,
            None => {
                errors.push(format!("{at}: unknown provider `{}`", m.provider));
                0
            }
        };
        check_temperature(m.temperature, &at, &mut errors);
        check_max_tokens(m.max_tokens, &at, &mut errors);
        let price = m.price.map(|p| Price {
            input: p.input,
            output: p.output,
        });
        if let Some(p) = price {
            if p.input < 0.0 || p.output < 0.0 {
                errors.push(format!("{at}: prices must not be negative"));
            }
        }
        models.push(Model {
            name: m.name,
            provider,
            model: m.model,
            temperature: m.temperature,
            max_tokens: m.max_tokens,
            timeout: m.timeout.map(|x| x.0),
            price,
        });
    }

    let model_index = |name: &str| models.iter().position(|m| m.name == name);
    let default_models: Vec<usize> = match &d.models {
        Some(names) => names
            .iter()
            .filter_map(|n| match model_index(n) {
                Some(i) => Some(i),
                None => {
                    errors.push(format!("defaults.models: unknown model `{n}`"));
                    None
                }
            })
            .collect(),
        None => (0..models.len()).collect(),
    };
    let default_judge = match &d.judge {
        Some(n) => match model_index(n) {
            Some(i) => Some(i),
            None => {
                errors.push(format!("defaults.judge: unknown model `{n}`"));
                None
            }
        },
        None => None,
    };

    if models.is_empty() {
        errors.push("no [[model]] defined".to_owned());
    }
    if raw.tests.is_empty() {
        errors.push("no [[test]] defined".to_owned());
    }

    // Tests.
    let mut tests = Vec::new();
    let mut seen = HashSet::new();
    for (i, t) in raw.tests.into_iter().enumerate() {
        let at = if t.name.is_empty() {
            format!("test[{i}]")
        } else {
            format!("test `{}`", t.name)
        };
        if t.name.trim().is_empty() {
            errors.push(format!("{at}: name must not be empty"));
        } else if !seen.insert(t.name.clone()) {
            errors.push(format!("{at}: duplicate test name"));
        }
        check_temperature(t.temperature, &at, &mut errors);
        check_max_tokens(t.max_tokens, &at, &mut errors);
        check_pass_rate(t.pass_rate, &at, &mut errors);
        check_repeat(t.repeat, &at, &mut errors);

        let test_models: Vec<usize> = match &t.models {
            Some(names) => names
                .iter()
                .filter_map(|n| match model_index(n) {
                    Some(i) => Some(i),
                    None => {
                        errors.push(format!("{at}: unknown model `{n}`"));
                        None
                    }
                })
                .collect(),
            None => default_models.clone(),
        };
        if test_models.is_empty() && !models.is_empty() {
            errors.push(format!("{at}: no models to run against"));
        }

        // Messages.
        let mut messages = Vec::new();
        if let Some(s) = &t.system {
            messages.push(Message {
                role: Role::System,
                content: s.clone(),
            });
        }
        match (&t.prompt, &t.messages) {
            (Some(p), None) => messages.push(Message {
                role: Role::User,
                content: p.clone(),
            }),
            (None, Some(list)) => {
                if t.system.is_some() && list.iter().any(|m| m.role == Role::System) {
                    errors.push(format!(
                        "{at}: use either `system` or a system message in `messages`, not both"
                    ));
                }
                messages.extend(list.iter().cloned());
                if !list.iter().any(|m| m.role == Role::User) {
                    errors.push(format!("{at}: `messages` needs at least one user message"));
                }
            }
            (Some(_), Some(_)) => {
                errors.push(format!("{at}: set either `prompt` or `messages`, not both"))
            }
            (None, None) => errors.push(format!("{at}: `prompt` or `messages` is required")),
        }

        // Variables and cases.
        let mut base = BTreeMap::new();
        for (k, v) in &t.vars {
            match toml_scalar_to_string(v) {
                Some(s) => {
                    base.insert(k.clone(), s);
                }
                None => errors.push(format!(
                    "{at}: vars.{k} must be a string, number or boolean"
                )),
            }
        }
        let mut combos: Vec<BTreeMap<String, String>> = vec![BTreeMap::new()];
        for (k, values) in &t.matrix {
            if values.is_empty() {
                errors.push(format!("{at}: matrix.{k} must not be empty"));
                continue;
            }
            let mut next = Vec::new();
            for combo in &combos {
                for v in values {
                    let Some(s) = toml_scalar_to_string(v) else {
                        errors.push(format!(
                            "{at}: matrix.{k} values must be strings, numbers or booleans"
                        ));
                        break;
                    };
                    let mut c = combo.clone();
                    c.insert(k.clone(), s);
                    next.push(c);
                }
            }
            combos = next;
            if combos.len() > MAX_CASES {
                break;
            }
        }
        let mut rows: Vec<BTreeMap<String, String>> = Vec::new();
        if t.cases.is_empty() {
            rows = combos;
        } else {
            for (ci, case) in t.cases.iter().enumerate() {
                let mut row = BTreeMap::new();
                for (k, v) in case {
                    match toml_scalar_to_string(v) {
                        Some(s) => {
                            row.insert(k.clone(), s);
                        }
                        None => errors.push(format!(
                            "{at}: cases[{ci}].{k} must be a string, number or boolean"
                        )),
                    }
                }
                for combo in &combos {
                    let mut r = row.clone();
                    r.extend(combo.clone());
                    rows.push(r);
                }
            }
        }
        if rows.len() > MAX_CASES {
            errors.push(format!(
                "{at}: {} variable combinations; the limit is {MAX_CASES}",
                rows.len()
            ));
            rows.truncate(MAX_CASES);
        }
        let multi = rows.len() > 1;
        // Label cases by the variables the prompt uses (expected values used
        // only in assertions are noise), unless that makes labels collide.
        let input_vars: Vec<String> = messages
            .iter()
            .flat_map(|m| template::variables(&m.content))
            .collect();
        let make_label = |varying: &BTreeMap<String, String>, inputs_only: bool| {
            varying
                .iter()
                .filter(|(k, _)| !inputs_only || input_vars.contains(k))
                .map(|(k, v)| format!("{k}={}", truncate_chars(&v.replace('\n', " "), 24)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let short: Vec<String> = rows.iter().map(|r| make_label(r, true)).collect();
        let unique = short.iter().collect::<HashSet<_>>().len() == short.len()
            && short.iter().all(|l| !l.is_empty());
        let cases: Vec<Case> = rows
            .into_iter()
            .map(|varying| {
                let label = if multi {
                    make_label(&varying, unique)
                } else {
                    String::new()
                };
                let mut vars = base.clone();
                vars.extend(varying);
                let id_src = vars
                    .iter()
                    .map(|(k, v)| format!("{k}\u{1f}{v}"))
                    .collect::<Vec<_>>()
                    .join("\u{1e}");
                Case {
                    label,
                    id: short_hash(&id_src),
                    vars,
                }
            })
            .collect();

        // Assertions.
        if t.assertions.is_empty() {
            errors.push(format!("{at}: at least one [[test.assert]] is required"));
        }
        let mut assertions = Vec::new();
        for (ai, a) in t.assertions.into_iter().enumerate() {
            let aat = format!("{at}, assert[{ai}]");
            if let Some(a) = convert_assertion(a, &aat, default_judge, &models, &mut errors) {
                assertions.push(a);
            }
        }

        // Every placeholder must resolve in every case; rendered regexes must compile.
        let mut templates: Vec<&str> = messages.iter().map(|m| m.content.as_str()).collect();
        for a in &assertions {
            templates.extend(a.templates());
        }
        for case in &cases {
            for tpl in &templates {
                for v in template::variables(tpl) {
                    if !case.vars.contains_key(&v) {
                        let msg = format!("{at}: unknown variable `{{{{{v}}}}}`");
                        if !errors.contains(&msg) {
                            errors.push(msg);
                        }
                    }
                }
            }
            for a in &assertions {
                if let Assertion::Regex { pattern, .. } = a {
                    if let Ok(p) = template::render(pattern, &case.vars) {
                        if let Err(e) = regex::Regex::new(&p) {
                            let reason = e.to_string();
                            let reason = reason.lines().last().unwrap_or("").trim();
                            let msg = format!("{at}: invalid regex `{p}`: {reason}");
                            if !errors.contains(&msg) {
                                errors.push(msg);
                            }
                        }
                    }
                }
            }
        }
        // Cost needs a price for every model the test runs against.
        if assertions
            .iter()
            .any(|a| matches!(a, Assertion::Cost { .. }))
        {
            for &mi in &test_models {
                if let Some(m) = models.get(mi) {
                    if m.price.is_none() {
                        errors.push(format!(
                            "{at}: a cost assertion needs `price` on model `{}`",
                            m.name
                        ));
                    }
                }
            }
        }

        tests.push(Test {
            name: t.name,
            description: t.description,
            tags: t.tags,
            models: test_models,
            messages,
            cases,
            assertions,
            repeat: t.repeat,
            pass_rate: t.pass_rate,
            temperature: t.temperature,
            max_tokens: t.max_tokens,
            timeout: t.timeout.map(|x| x.0),
        });
    }

    if !errors.is_empty() {
        return Err(ConfigError::Invalid(errors));
    }

    let storage = raw.storage;
    let resolve = |p: Option<PathBuf>, default: &str| {
        let p = p.unwrap_or_else(|| PathBuf::from(default));
        if p.is_absolute() {
            p
        } else {
            base_dir.join(p)
        }
    };
    Ok(Config {
        path: path.to_owned(),
        language,
        defaults,
        cache_dir: resolve(storage.cache_dir, ".promptcheck/cache"),
        snapshot_dir: resolve(storage.snapshot_dir, ".promptcheck/snapshots"),
        providers,
        models,
        tests,
        warnings: Vec::new(),
    })
}

fn convert_assertion(
    a: RawAssertion,
    at: &str,
    default_judge: Option<usize>,
    models: &[Model],
    errors: &mut Vec<String>,
) -> Option<Assertion> {
    let values_of =
        |value: Option<String>, values: Option<Vec<String>>, errors: &mut Vec<String>| {
            let mut v = Vec::new();
            v.extend(value);
            v.extend(values.unwrap_or_default());
            if v.is_empty() {
                errors.push(format!("{at}: `value` or `values` is required"));
            }
            if v.iter().any(String::is_empty) {
                errors.push(format!("{at}: values must not be empty strings"));
            }
            v
        };
    Some(match a {
        RawAssertion::Contains {
            value,
            values,
            ignore_case,
            any,
        } => Assertion::Contains {
            values: values_of(value, values, errors),
            ignore_case,
            any,
        },
        RawAssertion::NotContains {
            value,
            values,
            ignore_case,
        } => Assertion::NotContains {
            values: values_of(value, values, errors),
            ignore_case,
        },
        RawAssertion::Equals {
            value,
            ignore_case,
            trim,
        } => Assertion::Equals {
            value,
            ignore_case,
            trim,
        },
        RawAssertion::Regex {
            pattern,
            ignore_case,
        } => Assertion::Regex {
            pattern,
            ignore_case,
        },
        RawAssertion::StartsWith { value, ignore_case } => {
            Assertion::StartsWith { value, ignore_case }
        }
        RawAssertion::EndsWith { value, ignore_case } => Assertion::EndsWith { value, ignore_case },
        RawAssertion::Length { min, max, unit } => {
            if min.is_none() && max.is_none() {
                errors.push(format!("{at}: set `min`, `max` or both"));
            }
            if let (Some(a), Some(b)) = (min, max) {
                if a > b {
                    errors.push(format!("{at}: min is greater than max"));
                }
            }
            Assertion::Length { min, max, unit }
        }
        RawAssertion::IsJson {} => Assertion::IsJson,
        RawAssertion::JsonSchema { schema } => {
            let schema = match schema {
                toml::Value::String(s) => match serde_json::from_str(&s) {
                    Ok(v) => v,
                    Err(e) => {
                        errors.push(format!("{at}: schema is not valid JSON: {e}"));
                        return None;
                    }
                },
                other => toml_to_json(&other),
            };
            if let Err(e) = crate::schema::check(&schema) {
                errors.push(format!("{at}: {e}"));
            }
            Assertion::JsonSchema { schema }
        }
        RawAssertion::JsonPath { path, equals } => match JsonPath::parse(&path) {
            Ok(p) => Assertion::JsonPath {
                path: p,
                equals: equals.as_ref().map(toml_to_json),
            },
            Err(e) => {
                errors.push(format!("{at}: {e}"));
                return None;
            }
        },
        RawAssertion::Latency { max } => {
            if max.0.is_zero() {
                errors.push(format!("{at}: max must be greater than zero"));
            }
            Assertion::Latency { max: max.0 }
        }
        RawAssertion::Tokens {
            max,
            max_input,
            max_output,
        } => {
            if max.is_none() && max_input.is_none() && max_output.is_none() {
                errors.push(format!("{at}: set `max`, `max_input` or `max_output`"));
            }
            Assertion::Tokens {
                max_total: max,
                max_input,
                max_output,
            }
        }
        RawAssertion::Cost { max } => {
            if max.is_nan() || max < 0.0 {
                errors.push(format!("{at}: max must not be negative"));
            }
            Assertion::Cost { max }
        }
        RawAssertion::Judge { rubric, model } => {
            if rubric.trim().is_empty() {
                errors.push(format!("{at}: rubric must not be empty"));
            }
            let model = match model {
                Some(n) => match models.iter().position(|m| m.name == n) {
                    Some(i) => i,
                    None => {
                        errors.push(format!("{at}: unknown judge model `{n}`"));
                        return None;
                    }
                },
                None => match default_judge {
                    Some(i) => i,
                    None => {
                        errors.push(format!(
                            "{at}: no judge model (set `model` here or `judge` in [defaults])"
                        ));
                        return None;
                    }
                },
            };
            Assertion::Judge { rubric, model }
        }
        RawAssertion::Snapshot {} => Assertion::Snapshot,
    })
}
