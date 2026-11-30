//! `promptcheck run` end to end against a local mock: assertions, output
//! formats, cache, snapshots, repeats, judge, filters, concurrency.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use serde_json::Value;

fn local(server: &MockServer) -> String {
    format!(
        "{FAST_DEFAULTS}{}",
        provider_block("local", "openai", &server.url("/v1"), None)
    )
}

#[test]
fn failing_assertions_show_detail_and_exit_1() {
    let server = echo_server(|q| {
        if q.contains("capital") {
            "Paris, France".to_owned()
        } else {
            "Dear customer,\nwe are sorry.\nKind regards".to_owned()
        }
    });
    let config = format!(
        r#"{}
[[test]]
name = "capital"
prompt = "What is the capital of France?"
[[test.assert]]
type = "equals"
value = "Paris"
[[test.assert]]
type = "contains"
value = "paris"
ignore_case = true

[[test]]
name = "letter"
prompt = "Write a letter"
[[test.assert]]
type = "regex"
pattern = "refund"
[[test.assert]]
type = "starts_with"
value = "Dear"
[[test.assert]]
type = "length"
max = 3
unit = "words"
"#,
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&["run"]);
    assert_eq!(out.code(), 1, "{out:?}");
    let s = out.stdout();
    assert!(s.contains("FAIL    capital"), "{s}");
    assert!(s.contains("1 of 2 assertion(s) failed"), "{s}");
    assert!(s.contains("x equals \"Paris\""), "{s}");
    assert!(s.contains("- expected + got"), "{s}");
    assert!(s.contains("- Paris\n"), "{s}");
    assert!(s.contains("+ Paris, France"), "{s}");
    assert!(s.contains("x regex /refund/"), "{s}");
    assert!(s.contains("does not match /refund/"), "{s}");
    assert!(s.contains("7 words, at most 3 allowed"), "{s}");
    assert!(!s.contains("x starts_with"), "{s}");
    assert!(s.contains("0 passed, 2 failed, 0 errors"), "{s}");
}

#[test]
fn json_junit_and_markdown_reports() {
    let server = echo_server(|q| {
        if q.contains("order") {
            r#"```json
{"customer": "Deniz", "items": [{"name": "coffee", "quantity": 2}]}
```"#
                .to_owned()
        } else {
            "{\"customer\": 7}".to_owned()
        }
    });
    let config = format!(
        r#"{}
[[test]]
name = "order"
tags = ["json"]
prompt = "Extract the order"
[[test.assert]]
type = "json_schema"
schema = {{ type = "object", required = ["customer", "items"], properties = {{ customer = {{ type = "string" }} }} }}
[[test.assert]]
type = "json_path"
path = "$.items[0].quantity"
equals = 2

[[test]]
name = "broken <json> & co"
prompt = "Something else"
[[test.assert]]
type = "json_schema"
schema = {{ type = "object", required = ["customer", "items"], properties = {{ customer = {{ type = "string" }} }} }}
"#,
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&[
        "run",
        "--format",
        "json",
        "--junit",
        "reports/junit.xml",
        "--markdown",
        "reports/report.md",
    ]);
    assert_eq!(out.code(), 1, "{out:?}");
    let v: Value = serde_json::from_str(&out.stdout()).expect("valid JSON on stdout");
    assert_eq!(v["tool"], "promptcheck");
    assert_eq!(v["exit_code"], 1);
    assert_eq!(v["summary"]["passed"], 1);
    assert_eq!(v["summary"]["failed"], 1);
    let r0 = &v["results"][0];
    assert_eq!(r0["test"], "order");
    assert_eq!(r0["status"], "pass");
    assert_eq!(r0["runs"][0]["usage"]["total"], 17);
    assert_eq!(r0["runs"][0]["assertions"][1]["type"], "json_path");
    let r1 = &v["results"][1];
    assert_eq!(r1["status"], "fail");
    let msg = r1["runs"][0]["assertions"][0]["message"].as_str().unwrap();
    assert!(
        msg.contains("$.customer: expected string, got integer"),
        "{msg}"
    );
    assert!(msg.contains("missing required property `items`"), "{msg}");

    let xml = std::fs::read_to_string(p.file("reports/junit.xml")).unwrap();
    assert!(xml.starts_with("<?xml"), "{xml}");
    assert!(
        xml.contains(r#"<testsuites name="promptcheck" tests="2" failures="1" errors="0""#),
        "{xml}"
    );
    assert!(
        xml.contains(r#"<testsuite name="broken &lt;json&gt; &amp; co""#),
        "{xml}"
    );
    assert!(
        xml.contains("<failure message=\"json_schema: 2 schema violation(s)\""),
        "{xml}"
    );
    assert!(
        xml.contains("<system-out>{&quot;customer&quot;: 7}</system-out>"),
        "{xml}"
    );

    let md = std::fs::read_to_string(p.file("reports/report.md")).unwrap();
    assert!(md.starts_with("## promptcheck"), "{md}");
    assert!(md.contains("| PASS | order | local |"), "{md}");
    assert!(
        md.contains("#### FAIL `broken <json> & co` on `local`"),
        "{md}"
    );
}

#[test]
fn cache_avoids_repeat_requests_until_the_prompt_changes() {
    let server = echo_server(|_| "Paris".to_owned());
    let config = |prompt: &str| {
        format!(
            "{}\n[[test]]\nname = \"t\"\nprompt = \"{prompt}\"\n[[test.assert]]\ntype = \"contains\"\nvalue = \"Paris\"\n",
            local(&server)
        )
    };
    let p = Project::new(&config("Capital of France?"));
    assert_eq!(p.run(&["run"]).code(), 0);
    assert_eq!(server.count(), 1);
    let out = p.run(&["run"]);
    assert_eq!(out.code(), 0);
    assert_eq!(server.count(), 1, "second run must come from the cache");
    assert!(out.stdout().contains("cached"), "{out:?}");
    assert!(out.stdout().contains("1 answer(s) from cache"), "{out:?}");
    assert!(p.file(".promptcheck/cache").is_dir());

    let out = p.run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 0);
    assert_eq!(server.count(), 2, "--no-cache always calls the model");

    std::fs::write(
        p.file("promptcheck.toml"),
        config("Capital of France? One word."),
    )
    .unwrap();
    assert_eq!(p.run(&["run"]).code(), 0);
    assert_eq!(server.count(), 3, "a changed prompt is a new request");

    // The cache never stores keys or headers.
    let mut files = Vec::new();
    for e in walk(&p.file(".promptcheck/cache")) {
        files.push(std::fs::read_to_string(e).unwrap());
    }
    assert!(!files.is_empty());
    assert!(files.iter().all(|f| f.contains("\"text\": \"Paris\"")));
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn snapshots_record_then_flag_changes() {
    let answer = Arc::new(Mutex::new(
        "Version 2 fixes the crash.\nThanks to all.".to_owned(),
    ));
    let a = answer.clone();
    let server = MockServer::start(move |req| Reply::answer(req, &a.lock().unwrap()));
    let config = format!(
        "{}\n[[test]]\nname = \"Release note\"\nprompt = \"Write it\"\n[[test.assert]]\ntype = \"snapshot\"\n",
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 1, "{out:?}");
    assert!(out.stdout().contains("--update-snapshots"), "{out:?}");

    let out = p.run(&["run", "--no-cache", "--update-snapshots"]);
    assert_eq!(out.code(), 0, "{out:?}");
    let snap = p.file(".promptcheck/snapshots/release-note/local.txt");
    assert_eq!(
        std::fs::read_to_string(&snap).unwrap(),
        "Version 2 fixes the crash.\nThanks to all.\n"
    );
    assert_eq!(p.run(&["run", "--no-cache"]).code(), 0);

    *answer.lock().unwrap() = "Version 2 fixes the crash.\nThanks, everyone.".to_owned();
    let out = p.run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 1, "{out:?}");
    let s = out.stdout();
    assert!(
        s.contains("the answer differs from the recorded snapshot"),
        "{s}"
    );
    assert!(s.contains("- snapshot + got"), "{s}");
    assert!(s.contains("  Version 2 fixes the crash."), "{s}");
    assert!(s.contains("- Thanks to all."), "{s}");
    assert!(s.contains("+ Thanks, everyone."), "{s}");
}

#[test]
fn repeat_with_pass_rate_handles_flaky_answers() {
    // Every third answer is wrong.
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    let server = MockServer::start(move |req| {
        let i = c.fetch_add(1, Ordering::SeqCst);
        Reply::answer(req, if i % 3 == 2 { "Lyon" } else { "Paris" })
    });
    let config = format!(
        "{}\n[[test]]\nname = \"flaky\"\nprompt = \"Capital?\"\n[[test.assert]]\ntype = \"equals\"\nvalue = \"Paris\"\n",
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&[
        "run",
        "--no-cache",
        "--repeat",
        "6",
        "--pass-rate",
        "0.6",
        "-j",
        "1",
    ]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(out.stdout().contains("4/6 runs passed, needs 4"), "{out:?}");
    assert_eq!(server.count(), 6);

    let out = p.run(&["run", "--no-cache", "--repeat", "6", "-j", "1"]);
    assert_eq!(out.code(), 1, "{out:?}");
    assert!(out.stdout().contains("4/6 runs passed, needs 6"), "{out:?}");
    assert!(out.stdout().contains("run 3/6"), "{out:?}");

    // Repeats are cached one by one, so a cached rerun is stable and free.
    let before = server.count();
    let first = p.run(&["run", "--repeat", "3", "-j", "1"]);
    let second = p.run(&["run", "--repeat", "3", "-j", "1"]);
    assert_eq!(server.count(), before + 3);
    assert_eq!(first.code(), second.code());
}

#[test]
fn judge_assertion_uses_the_judge_model() {
    let server = MockServer::start(|req| {
        if req.model() == "mock-judge" {
            let q = req.last_user_text();
            assert!(q.contains("Rubric:"), "{q}");
            if q.contains("rude") {
                Reply::answer(req, r#"{"pass": false, "reason": "The reply is rude."}"#)
            } else {
                Reply::answer(req, r#"{"pass": true, "reason": "Polite."}"#)
            }
        } else if req.last_user_text().contains("angry") {
            Reply::answer(req, "Go away, this is rude.")
        } else {
            Reply::answer(req, "Happy to help!")
        }
    });
    let config = format!(
        r#"[defaults]
judge = "judge"
models = ["local"]
retry_delay = "10ms"

{}{}
[[test]]
name = "polite"
prompt = "{{{{msg}}}}"
cases = [{{ msg = "hello" }}, {{ msg = "angry customer" }}]
[[test.assert]]
type = "judge"
rubric = "The reply is polite."
"#,
        provider_block("local", "openai", &server.url("/v1"), None),
        provider_block("judge", "openai", &server.url("/v1"), None),
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 1, "{out:?}");
    let s = out.stdout();
    assert!(s.contains("PASS    polite [msg=hello]"), "{s}");
    assert!(s.contains("FAIL    polite [msg=angry customer]"), "{s}");
    assert!(s.contains("judge says no: The reply is rude."), "{s}");
    assert!(s.contains("their verdicts can change between runs"), "{s}");
    assert_eq!(server.count(), 4, "two answers and two judge calls");
}

#[test]
fn filters_tags_and_models_select_tests() {
    let server = echo_server(|_| "ok".to_owned());
    let config = format!(
        r#"{FAST_DEFAULTS}{}{}
[[test]]
name = "alpha-one"
tags = ["smoke"]
prompt = "a"
[[test.assert]]
type = "equals"
value = "ok"

[[test]]
name = "beta-two"
tags = ["slow"]
prompt = "b"
[[test.assert]]
type = "equals"
value = "ok"
"#,
        provider_block("m1", "openai", &server.url("/v1"), None),
        provider_block("m2", "anthropic", &server.url(""), Some("k-1234")),
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache", "--filter", "ALPHA"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert_eq!(server.count(), 2);
    assert!(
        out.stdout().contains("Models"),
        "two models: comparison shown"
    );

    let out = p.run(&["run", "--no-cache", "--tag", "slow", "--model", "m2"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert_eq!(server.count(), 3);
    assert!(out.stdout().contains("beta-two"), "{out:?}");
    assert!(!out.stdout().contains("alpha-one"), "{out:?}");

    let out = p.run(&["run", "--filter", "nothing-matches"]);
    assert_eq!(out.code(), 2, "{out:?}");
    assert!(out.stderr().contains("No tests match"), "{out:?}");

    let out = p.run(&["run", "--model", "ghost"]);
    assert_eq!(out.code(), 2, "{out:?}");
}

#[test]
fn concurrency_limit_is_respected() {
    let server =
        MockServer::start(|req| Reply::answer(req, "ok").delay(Duration::from_millis(150)));
    let config = format!(
        "{}\n[[test]]\nname = \"t\"\nprompt = \"{{{{n}}}}\"\nmatrix = {{ n = [1, 2, 3, 4, 5, 6] }}\n[[test.assert]]\ntype = \"equals\"\nvalue = \"ok\"\n",
        local(&server)
    );
    let p = Project::new(&config);
    assert_eq!(p.run(&["run", "--no-cache", "-j", "2"]).code(), 0);
    assert_eq!(server.count(), 6);
    assert!(server.max_in_flight() <= 2, "{}", server.max_in_flight());
    assert!(server.max_in_flight() >= 1);
}

#[test]
fn fail_fast_stops_scheduling() {
    let server = echo_server(|_| "wrong".to_owned());
    let config = format!(
        "{}\n[[test]]\nname = \"t\"\nprompt = \"{{{{n}}}}\"\nmatrix = {{ n = [1, 2, 3, 4, 5, 6, 7, 8] }}\n[[test.assert]]\ntype = \"equals\"\nvalue = \"ok\"\n",
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache", "-j", "1", "--fail-fast"]);
    assert_eq!(out.code(), 1, "{out:?}");
    assert_eq!(server.count(), 1, "{out:?}");
    assert!(out.stdout().contains("7 not run (fail-fast)"), "{out:?}");
}

#[test]
fn usage_cost_and_latency_assertions() {
    let server = MockServer::start(|req| {
        if req.last_user_text().contains("nousage") {
            Reply::answer_with_usage(req, "fine", None)
        } else {
            Reply::answer_with_usage(req, "fine", Some((1000, 500)))
        }
    });
    let config = format!(
        r#"{FAST_DEFAULTS}
[[provider]]
name = "p"
type = "openai"
base_url = "{}"

[[model]]
name = "priced"
provider = "p"
model = "mock-priced"
price = {{ input = 1.0, output = 4.0 }}

[[test]]
name = "budget"
prompt = "{{{{q}}}}"
cases = [{{ q = "usage" }}, {{ q = "nousage" }}]
[[test.assert]]
type = "cost"
max = 0.002
[[test.assert]]
type = "tokens"
max_output = 400
[[test.assert]]
type = "latency"
max = "10s"
"#,
        server.url("/v1")
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--no-cache", "--format", "json"]);
    assert_eq!(out.code(), 1, "{out:?}");
    let v: Value = serde_json::from_str(&out.stdout()).unwrap();
    let with = &v["results"][0]["runs"][0];
    assert_eq!(with["cost_usd"], 0.003);
    let a = &with["assertions"];
    assert_eq!(a[0]["verdict"], "fail");
    assert_eq!(a[0]["message"], "cost $0.003, limit $0.002");
    assert_eq!(a[1]["message"], "500 output tokens, limit 400");
    assert_eq!(a[2]["verdict"], "pass");
    assert_eq!(a[2]["deterministic"], false);
    let without = &v["results"][1];
    assert_eq!(without["status"], "pass");
    assert_eq!(without["runs"][0]["assertions"][0]["verdict"], "skip");
    assert_eq!(without["runs"][0]["assertions"][1]["verdict"], "skip");
}

#[test]
fn turkish_output() {
    let server = echo_server(|_| "Lyon".to_owned());
    let config = format!(
        "{}\n[[test]]\nname = \"başkent\"\nprompt = \"Fransa'nın başkenti?\"\n[[test.assert]]\ntype = \"contains\"\nvalue = \"Paris\"\n",
        local(&server)
    );
    let p = Project::new(&config);
    let out = p.run(&["run", "--lang", "tr"]);
    assert_eq!(out.code(), 1, "{out:?}");
    let s = out.stdout();
    assert!(s.contains("DURUM"), "{s}");
    assert!(s.contains("KALDI"), "{s}");
    assert!(s.contains("Başarısız olanlar"), "{s}");
    assert!(s.contains("\"Paris\" içermiyor"), "{s}");
    assert!(s.contains("0 geçti, 1 kaldı, 0 hata"), "{s}");

    let out = p.run_env(&["run"], &[("LANG", "tr_TR.UTF-8")]);
    assert!(out.stdout().contains("KALDI"), "{out:?}");
    let out = p.run_env(&["run", "--lang", "en"], &[("LANG", "tr_TR.UTF-8")]);
    assert!(out.stdout().contains("FAIL"), "{out:?}");
}

#[test]
fn messages_and_variables_are_sent_as_written() {
    let server = echo_server(|q| format!("echo: {q}"));
    let config = format!(
        r#"{}
[[test]]
name = "conversation"
vars = {{ city = "İzmir" }}
messages = [
  {{ role = "system", content = "You are a guide for {{{{city}}}}." }},
  {{ role = "user", content = "Hi" }},
  {{ role = "assistant", content = "Hello! Ask me about {{{{city}}}}." }},
  {{ role = "user", content = "Best food in {{{{city}}}}?" }},
]
[[test.assert]]
type = "ends_with"
value = "{{{{city}}}}?"
"#,
        local(&server)
    );
    let out = Project::new(&config).run(&["run", "--no-cache"]);
    assert_eq!(out.code(), 0, "{out:?}");
    let r = &server.requests()[0];
    let msgs = r.json()["messages"].as_array().unwrap().clone();
    assert_eq!(msgs.len(), 4);
    assert_eq!(msgs[0]["content"], "You are a guide for İzmir.");
    assert_eq!(msgs[2]["role"], "assistant");
    assert_eq!(msgs[3]["content"], "Best food in İzmir?");
    assert_eq!(r.json()["temperature"], Value::Null);
}
