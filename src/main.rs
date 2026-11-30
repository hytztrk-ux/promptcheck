use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

use promptcheck::config::{Assertion, Config, EnvMode, Language, EXAMPLE_CONFIG};
use promptcheck::i18n::{self, fill, Texts};
use promptcheck::report::{self, Style};
use promptcheck::runner::{self, RunOptions};

/// Test runner for prompts: expectations in one TOML file, checked against
/// one or more models.
///
/// Exit codes: 0 all tests passed, 1 at least one test failed, 2 invalid
/// test file or usage, 3 no test failed but some requests could not be
/// completed.
#[derive(Parser)]
#[command(name = "promptcheck", version, about, long_about)]
struct Cli {
    /// Path of the test file.
    #[arg(
        short,
        long,
        global = true,
        env = "PROMPTCHECK_CONFIG",
        default_value = "promptcheck.toml"
    )]
    config: PathBuf,

    /// Output language: en or tr. Defaults to `language` in the test file,
    /// then to LC_ALL / LC_MESSAGES / LANG.
    #[arg(long, global = true, env = "PROMPTCHECK_LANG")]
    lang: Option<String>,

    /// When to use colors in the terminal report.
    #[arg(long, global = true, value_enum, default_value_t = ColorChoice::Auto)]
    color: ColorChoice,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a commented example test file.
    Init {
        /// Overwrite an existing file.
        #[arg(long)]
        force: bool,
    },
    /// Validate the test file without calling any model.
    Check,
    /// List the tests, their models and variable combinations.
    List,
    /// Run the tests and report what passed and what broke.
    Run(RunArgs),
}

#[derive(clap::Args)]
struct RunArgs {
    /// Only tests whose name contains this text (repeatable).
    #[arg(short, long = "filter", value_name = "TEXT")]
    filter: Vec<String>,

    /// Only tests with this tag (repeatable).
    #[arg(short, long = "tag", value_name = "TAG")]
    tag: Vec<String>,

    /// Only these model aliases (repeatable).
    #[arg(short, long = "model", value_name = "NAME")]
    model: Vec<String>,

    /// Maximum number of requests in flight. Default: `concurrency` in
    /// [defaults], or 4.
    #[arg(short = 'j', long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=64))]
    concurrency: Option<u32>,

    /// Run every test N times (overrides `repeat` in the file).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=100))]
    repeat: Option<u32>,

    /// Share of repeats that must pass, between 0 and 1 (e.g. 0.8).
    #[arg(long, value_name = "RATE", value_parser = parse_rate)]
    pass_rate: Option<f64>,

    /// Stop starting new requests after the first failing test.
    #[arg(long)]
    fail_fast: bool,

    /// Do not read or write the response cache.
    #[arg(long)]
    no_cache: bool,

    /// Record the current answers as the new snapshots.
    #[arg(long)]
    update_snapshots: bool,

    /// Format printed to stdout.
    #[arg(long, value_enum, default_value_t = Format::Table)]
    format: Format,

    /// Also write a JSON report to this file.
    #[arg(long, value_name = "PATH")]
    json: Option<PathBuf>,

    /// Also write a JUnit XML report to this file.
    #[arg(long, value_name = "PATH")]
    junit: Option<PathBuf>,

    /// Also write a Markdown report to this file.
    #[arg(long, value_name = "PATH")]
    markdown: Option<PathBuf>,
}

fn parse_rate(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("`{s}` is not a number"))?;
    if v > 0.0 && v <= 1.0 {
        Ok(v)
    } else {
        Err("must be greater than 0 and at most 1".to_owned())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Table,
    Json,
    Junit,
    Markdown,
}

type CmdResult = Result<ExitCode, String>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let lang_flag = match cli.lang.as_deref().filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => match Language::parse(s) {
            Some(l) => Some(l),
            None => {
                eprintln!("error: unsupported language `{s}` (use en or tr)");
                return ExitCode::from(2);
            }
        },
    };
    let ctx = Ctx {
        lang_flag,
        color: cli.color,
    };
    let result = match &cli.command {
        Command::Init { force } => cmd_init(&ctx, &cli.config, *force),
        Command::Check => cmd_check(&ctx, &cli.config),
        Command::List => cmd_list(&ctx, &cli.config),
        Command::Run(args) => cmd_run(&ctx, &cli.config, args),
    };
    match result {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(2)
        }
    }
}

struct Ctx {
    lang_flag: Option<Language>,
    color: ColorChoice,
}

impl Ctx {
    fn texts(&self, cfg: Option<&Config>) -> &'static Texts {
        let lang = self
            .lang_flag
            .or_else(|| cfg.and_then(|c| c.language))
            .unwrap_or_else(|| i18n::detect(&|v| std::env::var(v).ok()));
        i18n::texts(lang)
    }

    fn style(&self) -> Style {
        let color = match self.color {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
            }
        };
        Style { color }
    }
}

fn load(path: &Path, mode: EnvMode) -> Result<Config, String> {
    Config::load(path, mode).map_err(|e| format!("{}: {e}", path.display()))
}

fn print_warnings(cfg: &Config, t: &Texts) {
    for w in &cfg.warnings {
        eprintln!("{}: {w}", t.warning);
    }
}

fn cmd_init(ctx: &Ctx, path: &Path, force: bool) -> CmdResult {
    let t = ctx.texts(None);
    if path.exists() && !force {
        return Err(format!(
            "{} already exists (use --force to overwrite)",
            path.display()
        ));
    }
    std::fs::write(path, EXAMPLE_CONFIG)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{}", fill(t.wrote, &[&path.display()]));
    println!("{}", t.init_next);
    Ok(ExitCode::SUCCESS)
}

fn judge_calls(cfg: &Config, tests: &[&promptcheck::config::Test], repeat: Option<u32>) -> usize {
    tests
        .iter()
        .map(|t| {
            let judges = t
                .assertions
                .iter()
                .filter(|a| matches!(a, Assertion::Judge { .. }))
                .count();
            let r = repeat.or(t.repeat).unwrap_or(cfg.defaults.repeat) as usize;
            judges * t.cases.len() * t.models.len() * r
        })
        .sum()
}

fn cmd_check(ctx: &Ctx, path: &Path) -> CmdResult {
    let cfg = load(path, EnvMode::Lenient)?;
    let t = ctx.texts(Some(&cfg));
    println!(
        "{}",
        fill(
            t.check_ok,
            &[&cfg.tests.len(), &cfg.models.len(), &cfg.providers.len()]
        )
    );
    let tests: Vec<_> = cfg.tests.iter().collect();
    let judges = judge_calls(&cfg, &tests, None);
    let extra = if judges > 0 {
        fill(t.judge_calls, &[&judges])
    } else {
        String::new()
    };
    println!(
        "{}",
        fill(t.check_calls, &[&cfg.planned_calls(&tests, None), &extra])
    );
    print_warnings(&cfg, t);
    Ok(ExitCode::SUCCESS)
}

fn cmd_list(ctx: &Ctx, path: &Path) -> CmdResult {
    let cfg = load(path, EnvMode::Lenient)?;
    let t = ctx.texts(Some(&cfg));
    let header = [t.h_test, t.h_tags, t.h_model, t.h_cases, t.h_assertions];
    let rows: Vec<[String; 5]> = cfg
        .tests
        .iter()
        .map(|test| {
            let mut kinds: Vec<&str> = Vec::new();
            for a in &test.assertions {
                if !kinds.contains(&a.type_name()) {
                    kinds.push(a.type_name());
                }
            }
            [
                test.name.clone(),
                if test.tags.is_empty() {
                    "-".to_owned()
                } else {
                    test.tags.join(", ")
                },
                test.models
                    .iter()
                    .map(|&m| cfg.models[m].name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                test.cases.len().to_string(),
                kinds.join(", "),
            ]
        })
        .collect();
    let mut w: Vec<usize> = header.iter().map(|h| h.chars().count()).collect();
    for r in &rows {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let line = |cells: &[&str]| {
        let mut s = String::new();
        for (i, c) in cells.iter().enumerate() {
            s.push_str(c);
            if i + 1 < cells.len() {
                s.push_str(&" ".repeat(w[i] - c.chars().count() + 2));
            }
        }
        s
    };
    println!("{}", line(&header));
    for r in &rows {
        let cells: Vec<&str> = r.iter().map(String::as_str).collect();
        println!("{}", line(&cells));
    }
    print_warnings(&cfg, t);
    Ok(ExitCode::SUCCESS)
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn cmd_run(ctx: &Ctx, path: &Path, args: &RunArgs) -> CmdResult {
    let cfg = load(path, EnvMode::Strict)?;
    let t = ctx.texts(Some(&cfg));
    print_warnings(&cfg, t);
    for m in &args.model {
        if !cfg.models.iter().any(|x| &x.name == m) {
            return Err(format!("unknown model `{m}` in --model"));
        }
    }
    let opts = RunOptions {
        concurrency: args.concurrency.map(|c| c as usize),
        filters: args.filter.clone(),
        tags: args.tag.clone(),
        models: args.model.clone(),
        repeat: args.repeat,
        pass_rate: args.pass_rate,
        fail_fast: args.fail_fast,
        use_cache: !args.no_cache,
        update_snapshots: args.update_snapshots,
    };
    if runner::select(&cfg, &opts).is_empty() {
        eprintln!("{}", t.no_match);
        return Ok(ExitCode::from(2));
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start runtime: {e}"))?;
    let report = runtime.block_on(runner::run(&cfg, &opts, t))?;
    runtime.shutdown_background();

    let file = path.display().to_string();
    let stdout = match args.format {
        Format::Table => report::table(&report, &file, t, ctx.style()),
        Format::Json => report::json(&report, &file),
        Format::Junit => report::junit(&report),
        Format::Markdown => report::markdown(&report, &file, t),
    };
    print!("{stdout}");
    if let Some(p) = &args.json {
        write_file(p, &report::json(&report, &file))?;
    }
    if let Some(p) = &args.junit {
        write_file(p, &report::junit(&report))?;
    }
    if let Some(p) = &args.markdown {
        write_file(p, &report::markdown(&report, &file, t))?;
    }
    Ok(ExitCode::from(report.exit_code()))
}
