//! `init`, `check`, `list`, help texts and exit codes, using the real binary.

mod common;

use common::*;

#[test]
fn init_writes_the_example_and_refuses_to_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Out(promptcheck()
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap())
    };
    let out = run(&["init"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(out.stdout().contains("Wrote promptcheck.toml"), "{out:?}");
    let written = std::fs::read_to_string(dir.path().join("promptcheck.toml")).unwrap();
    assert_eq!(written, promptcheck::config::EXAMPLE_CONFIG);

    let out = run(&["init"]);
    assert_eq!(out.code(), 2);
    assert!(out.stderr().contains("already exists"), "{out:?}");
    assert_eq!(run(&["init", "--force"]).code(), 0);

    let out = run(&["check"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(
        out.stdout()
            .contains("Test file OK: 3 test(s), 1 model(s), 1 provider(s)."),
        "{out:?}"
    );
    assert!(
        out.stdout()
            .contains("A full run makes 5 model call(s) plus up to 1 judge call(s)."),
        "{out:?}"
    );

    let out = run(&["--lang", "tr", "init", "--force", "-c", "other.toml"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(out.stdout().contains("other.toml yazıldı"), "{out:?}");
}

#[test]
fn check_warns_about_unset_variables_but_run_refuses() {
    let p = Project::new(&format!(
        "{}[[test]]\nname = \"t\"\nprompt = \"x\"\n[[test.assert]]\ntype = \"is_json\"\n",
        provider_block(
            "p",
            "anthropic",
            "http://127.0.0.1:9",
            Some("${PC_TEST_UNSET_KEY}")
        )
    ));
    let out = p.run(&["check"]);
    assert_eq!(out.code(), 0, "{out:?}");
    assert!(
        out.stderr()
            .contains("warning: environment variable `PC_TEST_UNSET_KEY` is not set"),
        "{out:?}"
    );
    let out = p.run(&["run"]);
    assert_eq!(out.code(), 2, "{out:?}");
    assert!(out.stderr().contains("PC_TEST_UNSET_KEY"), "{out:?}");
}

#[test]
fn invalid_files_exit_2_with_every_problem_listed() {
    let p = Project::new(
        r#"
[[provider]]
name = "p"
type = "openai"
[[model]]
name = "m"
provider = "q"
model = "x"
[[test]]
name = "t"
prompt = "{{who}}"
[[test.assert]]
type = "regex"
pattern = "(unclosed"
"#,
    );
    for cmd in ["check", "list", "run"] {
        let out = p.run(&[cmd]);
        assert_eq!(out.code(), 2, "{cmd}: {out:?}");
        let e = out.stderr();
        assert!(e.contains("invalid test file"), "{e}");
        assert!(e.contains("unknown provider `q`"), "{e}");
        assert!(e.contains("unknown variable `{{who}}`"), "{e}");
    }

    let p = Project::new("[[test]\nname = ");
    let out = p.run(&["check"]);
    assert_eq!(out.code(), 2);
    assert!(out.stderr().contains("invalid TOML"), "{out:?}");

    let out = Project::new("").run(&["check", "-c", "missing.toml"]);
    assert_eq!(out.code(), 2);
    assert!(out.stderr().contains("cannot read missing.toml"), "{out:?}");
}

#[test]
fn list_shows_tests_models_and_cases() {
    let p = Project::new(&format!(
        r#"{}{}
[[test]]
name = "greet"
tags = ["smoke", "i18n"]
prompt = "Say hi in {{{{lang}}}}"
matrix = {{ lang = ["en", "tr", "de"] }}
[[test.assert]]
type = "contains"
value = "hi"
[[test.assert]]
type = "length"
max = 20
[[test.assert]]
type = "contains"
value = "!"
"#,
        provider_block("a", "openai", "http://127.0.0.1:9/v1", None),
        provider_block("b", "gemini", "http://127.0.0.1:9", Some("k")),
    ));
    let out = p.run(&["list"]);
    assert_eq!(out.code(), 0, "{out:?}");
    let s = out.stdout();
    let lines: Vec<&str> = s.lines().collect();
    assert!(lines[0].starts_with("TEST"), "{s}");
    assert!(lines[1].starts_with("greet"), "{s}");
    assert!(lines[1].contains("smoke, i18n"), "{s}");
    assert!(lines[1].contains("a, b"), "{s}");
    assert!(lines[1].contains("  3  "), "{s}");
    assert!(lines[1].ends_with("contains, length"), "{s}");

    let out = p.run(&["check"]);
    assert!(out.stdout().contains("6 model call(s)."), "{out:?}");
}

#[test]
fn every_command_has_help() {
    for args in [
        vec!["--help"],
        vec!["init", "--help"],
        vec!["check", "--help"],
        vec!["list", "--help"],
        vec!["run", "--help"],
    ] {
        let out = Out(promptcheck().args(&args).output().unwrap());
        assert_eq!(out.code(), 0, "{args:?}");
        assert!(out.stdout().contains("Usage: promptcheck"), "{args:?}");
    }
    let out = Out(promptcheck().arg("--help").output().unwrap());
    assert!(out.stdout().contains("Exit codes"), "{out:?}");
    let out = Out(promptcheck().args(["run", "--help"]).output().unwrap());
    for flag in [
        "--repeat",
        "--pass-rate",
        "--fail-fast",
        "--no-cache",
        "--update-snapshots",
        "--format",
        "--junit",
    ] {
        assert!(out.stdout().contains(flag), "{flag}");
    }
    let out = Out(promptcheck().arg("--version").output().unwrap());
    assert_eq!(out.stdout().trim(), "promptcheck 0.1.0");
}

#[test]
fn usage_errors_exit_2() {
    for args in [
        vec!["run", "--pass-rate", "1.5"],
        vec!["run", "--repeat", "0"],
        vec!["frobnicate"],
        vec!["--lang", "de", "check"],
    ] {
        let out = Out(promptcheck().args(&args).output().unwrap());
        assert_eq!(out.code(), 2, "{args:?}: {out:?}");
    }
}
