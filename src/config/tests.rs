use std::path::Path;
use std::time::Duration;

use super::*;

fn env(name: &str) -> Option<String> {
    match name {
        "KEY" => Some("sk-test".into()),
        _ => None,
    }
}

fn parse(text: &str) -> Result<Config, ConfigError> {
    Config::parse(
        text,
        Path::new("dir/promptcheck.toml"),
        EnvMode::Strict,
        &env,
    )
}

fn errors(text: &str) -> String {
    match parse(text) {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.to_string(),
    }
}

const BASE: &str = r#"
[[provider]]
name = "p"
type = "openai"
base_url = "http://127.0.0.1:9/v1/"
api_key = "${KEY}"

[[model]]
name = "m"
provider = "p"
model = "some-model"
"#;

fn with_base(rest: &str) -> String {
    format!("{BASE}\n{rest}")
}

#[test]
fn example_config_is_valid_without_any_environment() {
    let cfg = Config::parse(
        EXAMPLE_CONFIG,
        Path::new("promptcheck.toml"),
        EnvMode::Lenient,
        &|_| None,
    )
    .unwrap();
    assert_eq!(cfg.tests.len(), 3);
    assert_eq!(cfg.tests[0].cases.len(), 3);
    assert!(cfg.warnings.is_empty(), "{:?}", cfg.warnings);
}

#[test]
fn minimal_test_and_defaults() {
    let cfg = parse(&with_base(
        r#"
[[test]]
name = "t"
prompt = "hi"
[[test.assert]]
type = "contains"
value = "hello"
"#,
    ))
    .unwrap();
    assert_eq!(cfg.providers[0].base_url, "http://127.0.0.1:9/v1");
    assert_eq!(cfg.providers[0].api_key.as_deref(), Some("sk-test"));
    assert_eq!(cfg.defaults.max_tokens, 512);
    assert_eq!(cfg.defaults.timeout, Duration::from_secs(60));
    assert_eq!(cfg.defaults.retries, 2);
    assert_eq!(cfg.defaults.concurrency, 4);
    assert_eq!(cfg.tests[0].models, vec![0]);
    assert_eq!(cfg.tests[0].cases.len(), 1);
    assert_eq!(cfg.tests[0].cases[0].label, "");
    assert_eq!(cfg.tests[0].messages.len(), 1);
    assert!(cfg.cache_dir.ends_with(".promptcheck/cache"));
    assert!(cfg.cache_dir.starts_with("dir"));
}

#[test]
fn debug_output_never_contains_the_key() {
    let cfg = parse(&with_base(
        "[[test]]\nname = \"t\"\nprompt = \"x\"\n[[test.assert]]\ntype = \"is_json\"\n",
    ))
    .unwrap();
    let dbg = format!("{cfg:?}");
    assert!(!dbg.contains("sk-test"), "{dbg}");
    assert!(dbg.contains("<redacted>"));
}

#[test]
fn missing_env_is_strict_error_and_lenient_warning() {
    let text = BASE.replace("${KEY}", "${MISSING_KEY}")
        + "[[test]]\nname = \"t\"\nprompt = \"x\"\n[[test.assert]]\ntype = \"is_json\"\n";
    let err = parse(&text).unwrap_err().to_string();
    assert!(err.contains("MISSING_KEY"), "{err}");
    let cfg = Config::parse(&text, Path::new("x.toml"), EnvMode::Lenient, &env).unwrap();
    assert_eq!(cfg.warnings.len(), 1);
    assert!(cfg.warnings[0].contains("MISSING_KEY"));
    assert_eq!(cfg.providers[0].api_key, None);
}

#[test]
fn matrix_and_cases_expand() {
    let cfg = parse(&with_base(
        r#"
[[test]]
name = "t"
prompt = "{{greeting}} in {{lang}}, {{tone}}"
vars = { tone = "formal" }
matrix = { lang = ["en", "tr"] }
cases = [{ greeting = "hello" }, { greeting = "bye" }]
[[test.assert]]
type = "contains"
value = "{{greeting}}"
"#,
    ))
    .unwrap();
    let cases = &cfg.tests[0].cases;
    assert_eq!(cases.len(), 4);
    assert_eq!(cases[0].label, "greeting=hello, lang=en");
    assert_eq!(cases[0].vars["tone"], "formal");
    let ids: std::collections::HashSet<_> = cases.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids.len(), 4);
}

#[test]
fn unknown_keys_are_rejected_with_a_line_number() {
    let err = errors(&with_base(
        "[[test]]\nname = \"t\"\nprompt = \"x\"\npromt = \"typo\"\n[[test.assert]]\ntype = \"is_json\"\n",
    ));
    assert!(err.contains("promt"), "{err}");
    assert!(err.contains("line"), "{err}");
    let err = errors(&with_base(
        "[[test]]\nname = \"t\"\nprompt = \"x\"\n[[test.assert]]\ntype = \"contains\"\nvalue = \"a\"\nignorecase = true\n",
    ));
    assert!(err.contains("ignorecase"), "{err}");
    let err = errors(&with_base(
        "[[test]]\nname = \"t\"\nprompt = \"x\"\n[[test.assert]]\ntype = \"sentiment\"\n",
    ));
    assert!(err.contains("sentiment"), "{err}");
}

#[test]
fn all_problems_are_reported_together() {
    let err = errors(
        r#"
language = "de"
[defaults]
temperature = 3
concurrency = 0
[[provider]]
name = "p"
type = "cohere"
base_url = "ftp://x"
[[provider]]
name = "p"
type = "openai"
[[model]]
name = "m"
provider = "nope"
model = ""
[[test]]
name = "a"
models = ["ghost"]
prompt = "{{undefined}}"
[[test]]
name = "b"
prompt = "x"
messages = [{ role = "user", content = "x" }]
[[test]]
name = "a"
[[test.assert]]
type = "regex"
pattern = "("
[[test.assert]]
type = "length"
min = 5
max = 2
[[test.assert]]
type = "judge"
rubric = "be nice"
[[test.assert]]
type = "cost"
max = 0.01
[[test.assert]]
type = "json_schema"
schema = { type = "object", oneOf = [] }
[[test.assert]]
type = "json_path"
path = "$.a["
"#,
    );
    for needle in [
        "language",
        "temperature",
        "concurrency",
        "unknown type `cohere`",
        "ftp://x",
        "duplicate provider name",
        "unknown provider `nope`",
        "model must not be empty",
        "unknown model `ghost`",
        "not both",
        "duplicate test name",
        "`prompt` or `messages` is required",
        "invalid regex",
        "min is greater than max",
        "no judge model",
        "needs `price`",
        "oneOf",
        "missing `]`",
        "unknown variable `{{undefined}}`",
    ] {
        assert!(err.contains(needle), "missing {needle:?} in:\n{err}");
    }
}

#[test]
fn messages_form_and_roles() {
    let cfg = parse(&with_base(
        r#"
[[test]]
name = "t"
messages = [
  { role = "system", content = "Be brief." },
  { role = "user", content = "Hi" },
  { role = "assistant", content = "Hello" },
  { role = "user", content = "Bye" },
]
[[test.assert]]
type = "snapshot"
"#,
    ))
    .unwrap();
    assert_eq!(cfg.tests[0].messages.len(), 4);
    let err = errors(&with_base(
        "[[test]]\nname = \"t\"\nmessages = [{ role = \"system\", content = \"x\" }]\n[[test.assert]]\ntype = \"snapshot\"\n",
    ));
    assert!(err.contains("at least one user message"), "{err}");
    let err = errors(&with_base(
        "[[test]]\nname = \"t\"\nmessages = [{ role = \"tool\", content = \"x\" }]\n[[test.assert]]\ntype = \"snapshot\"\n",
    ));
    assert!(err.contains("tool"), "{err}");
}

#[test]
fn judge_and_cost_resolve_models() {
    let cfg = parse(&with_base(
        r#"
[defaults]
judge = "m"
[[model]]
name = "priced"
provider = "p"
model = "x"
price = { input = 1.0, output = 2.0 }
[[test]]
name = "t"
models = ["priced"]
prompt = "x"
[[test.assert]]
type = "judge"
rubric = "ok"
[[test.assert]]
type = "cost"
max = 0.5
[[test.assert]]
type = "judge"
rubric = "ok"
model = "priced"
"#,
    ))
    .unwrap();
    let a = &cfg.tests[0].assertions;
    assert!(matches!(a[0], Assertion::Judge { model: 0, .. }));
    assert!(matches!(a[2], Assertion::Judge { model: 1, .. }));
    assert_eq!(
        cfg.models[1].price,
        Some(Price {
            input: 1.0,
            output: 2.0
        })
    );
}

#[test]
fn durations() {
    assert_eq!(parse_duration("30s").unwrap(), Duration::from_secs(30));
    assert_eq!(parse_duration("250ms").unwrap(), Duration::from_millis(250));
    assert_eq!(parse_duration("1m 30s").unwrap(), Duration::from_secs(90));
    assert_eq!(parse_duration("2").unwrap(), Duration::from_secs(2));
    assert_eq!(parse_duration("1.5s").unwrap(), Duration::from_millis(1500));
    assert!(parse_duration("5 parsecs").is_err());
    assert!(parse_duration("").is_err());
    assert!(parse_duration("10").is_ok());
}

#[test]
fn json_schema_may_be_a_json_string() {
    let cfg = parse(&with_base(
        r#"
[[test]]
name = "t"
prompt = "x"
[[test.assert]]
type = "json_schema"
schema = '{"type": "object", "required": ["a"]}'
"#,
    ))
    .unwrap();
    match &cfg.tests[0].assertions[0] {
        Assertion::JsonSchema { schema } => assert_eq!(schema["required"][0], "a"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn too_many_cases_is_an_error() {
    let err = errors(&with_base(
        r#"
[[test]]
name = "t"
prompt = "{{a}}{{b}}{{c}}"
matrix = { a = [1,2,3,4,5,6,7], b = [1,2,3,4,5,6,7], c = [1,2,3,4,5,6] }
[[test.assert]]
type = "is_json"
"#,
    ));
    assert!(err.contains("limit is 256"), "{err}");
}
