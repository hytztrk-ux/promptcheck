//! Running tests: selection, concurrency, repeats, cache, judge calls and
//! snapshots.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Semaphore;

use crate::assertions::{self, Answer, AssertionResult, Verdict};
use crate::cache::{self, Cache};
use crate::config::{Assertion, Config, Message, Role, Test};
use crate::i18n::Texts;
use crate::provider::{self, CallError, ChatRequest, RetryPolicy, Usage};
use crate::snapshot;
use crate::template;

/// Options from the command line.
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub concurrency: Option<usize>,
    /// Substrings; a test runs if its name contains any of them.
    pub filters: Vec<String>,
    /// A test runs if it has any of these tags.
    pub tags: Vec<String>,
    /// Restrict to these model aliases.
    pub models: Vec<String>,
    pub repeat: Option<u32>,
    pub pass_rate: Option<f64>,
    pub fail_fast: bool,
    pub use_cache: bool,
    pub update_snapshots: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Error,
}

/// One call to the model and the checks on its answer.
#[derive(Debug, Clone, Serialize)]
pub struct RunResult {
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub latency_ms: Option<u64>,
    pub cached: bool,
    pub usage: Option<Usage>,
    pub cost_usd: Option<f64>,
    pub finish_reason: Option<String>,
    /// HTTP attempts made (retries included); 0 for cached answers.
    pub http_attempts: u32,
    pub assertions: Vec<AssertionResult>,
}

/// One test, one variable combination, one model, all repeats.
#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    pub test: String,
    pub tags: Vec<String>,
    pub case: String,
    pub vars: BTreeMap<String, String>,
    pub model: String,
    pub provider: String,
    pub model_id: String,
    pub status: Status,
    pub passed_runs: u32,
    pub required_passes: u32,
    pub runs: Vec<RunResult>,
}

impl CaseResult {
    pub fn display_name(&self) -> String {
        if self.case.is_empty() {
            self.test.clone()
        } else {
            format!("{} [{}]", self.test, self.case)
        }
    }

    /// Mean latency of the runs that got an answer.
    pub fn mean_latency(&self) -> Option<Duration> {
        let l: Vec<u64> = self.runs.iter().filter_map(|r| r.latency_ms).collect();
        if l.is_empty() {
            None
        } else {
            Some(Duration::from_millis(
                l.iter().sum::<u64>() / l.len() as u64,
            ))
        }
    }

    /// Mean total tokens per run, where reported.
    pub fn mean_tokens(&self) -> Option<u64> {
        let t: Vec<u64> = self
            .runs
            .iter()
            .filter_map(|r| r.usage.and_then(|u| u.total()))
            .collect();
        if t.is_empty() {
            None
        } else {
            Some(t.iter().sum::<u64>() / t.len() as u64)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Counts {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub errors: usize,
    pub not_run: usize,
    pub cached_answers: usize,
}

#[derive(Debug, Clone)]
pub struct RunReport {
    pub started_unix: u64,
    pub duration: Duration,
    pub results: Vec<CaseResult>,
    /// Test/case/model combinations skipped because of `--fail-fast`.
    pub not_run: usize,
    pub planned_tests: usize,
    pub planned_models: usize,
    pub planned_calls: usize,
}

impl RunReport {
    pub fn counts(&self) -> Counts {
        let mut c = Counts {
            total: self.results.len() + self.not_run,
            not_run: self.not_run,
            ..Counts::default()
        };
        for r in &self.results {
            match r.status {
                Status::Pass => c.passed += 1,
                Status::Fail => c.failed += 1,
                Status::Error => c.errors += 1,
            }
            c.cached_answers += r.runs.iter().filter(|x| x.cached).count();
        }
        c
    }

    pub fn has_judge(&self) -> bool {
        self.results
            .iter()
            .flat_map(|r| &r.runs)
            .flat_map(|r| &r.assertions)
            .any(|a| a.kind == "judge")
    }

    /// 0: everything passed. 1: at least one test failed. 3: nothing failed
    /// but at least one request could not be completed.
    pub fn exit_code(&self) -> u8 {
        let c = self.counts();
        if c.failed > 0 {
            1
        } else if c.errors > 0 {
            3
        } else {
            0
        }
    }
}

/// Tests (and their models) that pass the filters, in file order.
pub fn select<'a>(cfg: &'a Config, opts: &RunOptions) -> Vec<(&'a Test, Vec<usize>)> {
    let filters: Vec<String> = opts.filters.iter().map(|f| f.to_lowercase()).collect();
    cfg.tests
        .iter()
        .filter(|t| {
            filters.is_empty() || {
                let name = t.name.to_lowercase();
                filters.iter().any(|f| name.contains(f))
            }
        })
        .filter(|t| opts.tags.is_empty() || t.tags.iter().any(|tag| opts.tags.contains(tag)))
        .filter_map(|t| {
            let models: Vec<usize> = t
                .models
                .iter()
                .copied()
                .filter(|&m| opts.models.is_empty() || opts.models.contains(&cfg.models[m].name))
                .collect();
            (!models.is_empty()).then_some((t, models))
        })
        .collect()
}

/// Number of passes needed out of `runs` for `rate`.
pub fn required_passes(runs: u32, rate: f64) -> u32 {
    ((runs as f64 * rate) - 1e-9).ceil().max(1.0) as u32
}

struct Job {
    test: usize,
    case: usize,
    model: usize,
    repeat: u32,
    required: u32,
}

struct Shared {
    cfg: Config,
    client: reqwest::Client,
    cache: Cache,
    texts: &'static Texts,
    update_snapshots: bool,
    fail_fast: bool,
    stop: AtomicBool,
    failures: Mutex<Vec<u32>>,
}

/// Run the selected tests. Returns an error only if the HTTP client cannot
/// be created; request failures are part of the report.
pub async fn run(
    cfg: &Config,
    opts: &RunOptions,
    texts: &'static Texts,
) -> Result<RunReport, String> {
    let started_unix = crate::timefmt::now_unix();
    let started = Instant::now();
    let selected = select(cfg, opts);

    let mut jobs = Vec::new();
    let mut model_set = Vec::new();
    for (t, models) in &selected {
        let ti = cfg
            .tests
            .iter()
            .position(|x| std::ptr::eq(x, *t))
            .unwrap_or(0);
        let repeat = opts
            .repeat
            .or(t.repeat)
            .unwrap_or(cfg.defaults.repeat)
            .max(1);
        let rate = opts
            .pass_rate
            .or(t.pass_rate)
            .unwrap_or(cfg.defaults.pass_rate);
        for ci in 0..t.cases.len() {
            for &mi in models {
                if !model_set.contains(&mi) {
                    model_set.push(mi);
                }
                jobs.push(Job {
                    test: ti,
                    case: ci,
                    model: mi,
                    repeat,
                    required: required_passes(repeat, rate),
                });
            }
        }
    }
    let planned_calls: usize = jobs.iter().map(|j| j.repeat as usize).sum();

    let shared = Arc::new(Shared {
        cfg: cfg.clone(),
        client: provider::http_client()?,
        cache: Cache::new(&cfg.cache_dir, opts.use_cache),
        texts,
        update_snapshots: opts.update_snapshots,
        fail_fast: opts.fail_fast,
        stop: AtomicBool::new(false),
        failures: Mutex::new(vec![0; jobs.len()]),
    });
    let jobs = Arc::new(jobs);
    let concurrency = opts.concurrency.unwrap_or(cfg.defaults.concurrency).max(1);
    let semaphore = Arc::new(Semaphore::new(concurrency));

    // Permits are taken here, in plan order, so requests start in the order
    // of the test file and no more tasks exist than requests in flight.
    let mut set = tokio::task::JoinSet::new();
    'plan: for (ji, job) in jobs.iter().enumerate() {
        for attempt in 0..job.repeat {
            let Ok(permit) = Arc::clone(&semaphore).acquire_owned().await else {
                break 'plan;
            };
            if shared.stop.load(Ordering::SeqCst) {
                break 'plan;
            }
            let shared = Arc::clone(&shared);
            let jobs = Arc::clone(&jobs);
            set.spawn(async move {
                let _permit = permit;
                let job = &jobs[ji];
                let result = run_one(&shared, job, attempt).await;
                if shared.fail_fast && result.status != Status::Pass {
                    let mut f = shared.failures.lock().unwrap_or_else(|e| e.into_inner());
                    f[ji] += 1;
                    if f[ji] > job.repeat - job.required {
                        shared.stop.store(true, Ordering::SeqCst);
                    }
                }
                (ji, attempt, result)
            });
        }
    }

    let mut collected: Vec<Vec<(u32, RunResult)>> = (0..jobs.len()).map(|_| Vec::new()).collect();
    while let Some(joined) = set.join_next().await {
        if let Ok((ji, attempt, result)) = joined {
            collected[ji].push((attempt, result));
        }
    }

    let mut results = Vec::new();
    let mut not_run = 0;
    for (ji, mut runs) in collected.into_iter().enumerate() {
        let job = &jobs[ji];
        if runs.is_empty() {
            not_run += 1;
            continue;
        }
        runs.sort_by_key(|(a, _)| *a);
        let runs: Vec<RunResult> = runs.into_iter().map(|(_, r)| r).collect();
        let passed = runs.iter().filter(|r| r.status == Status::Pass).count() as u32;
        let status = if passed >= job.required && runs.len() as u32 == job.repeat {
            Status::Pass
        } else if runs.iter().any(|r| r.status == Status::Fail) {
            Status::Fail
        } else if passed >= job.required {
            // Some repeats were cut by fail-fast, but enough passed.
            Status::Pass
        } else {
            Status::Error
        };
        let test = &cfg.tests[job.test];
        let case = &test.cases[job.case];
        let model = &cfg.models[job.model];
        results.push(CaseResult {
            test: test.name.clone(),
            tags: test.tags.clone(),
            case: case.label.clone(),
            vars: case.vars.clone(),
            model: model.name.clone(),
            provider: cfg.provider_of(model).name.clone(),
            model_id: model.model.clone(),
            status,
            passed_runs: passed,
            required_passes: job.required,
            runs,
        });
    }

    Ok(RunReport {
        started_unix,
        duration: started.elapsed(),
        results,
        not_run,
        planned_tests: selected.len(),
        planned_models: model_set.len(),
        planned_calls,
    })
}

/// Outcome of fetching an answer, from the cache or the API.
struct Fetched {
    completion: provider::Completion,
    latency: Duration,
    cached: bool,
    http_attempts: u32,
}

async fn fetch(
    shared: &Shared,
    model_idx: usize,
    req: &ChatRequest,
    timeout: Duration,
    attempt: u32,
) -> Result<Fetched, CallError> {
    let cfg = &shared.cfg;
    let model = &cfg.models[model_idx];
    let prov = cfg.provider_of(model);
    let prepared = provider::prepare(prov, &model.model, req);
    let key = provider::cache_key(prov, &model.model, &prepared.body, attempt);
    if let Some(hit) = shared.cache.get(&key) {
        return Ok(Fetched {
            latency: hit.latency(),
            completion: hit.completion,
            cached: true,
            http_attempts: 0,
        });
    }
    let policy = RetryPolicy {
        timeout,
        retries: cfg.defaults.retries,
        base_delay: cfg.defaults.retry_delay,
    };
    let ok = provider::send(&shared.client, prov, &prepared, policy).await?;
    let entry = cache::Entry {
        completion: ok.completion.clone(),
        latency_ms: ok.latency.as_millis() as u64,
        created_unix: crate::timefmt::now_unix(),
    };
    // A cache that cannot be written only costs tokens next time.
    let _ = shared.cache.put(&key, &entry);
    Ok(Fetched {
        completion: ok.completion,
        latency: ok.latency,
        cached: false,
        http_attempts: ok.attempts,
    })
}

async fn run_one(shared: &Shared, job: &Job, attempt: u32) -> RunResult {
    let cfg = &shared.cfg;
    let t = shared.texts;
    let test = &cfg.tests[job.test];
    let case = &test.cases[job.case];
    let model = &cfg.models[job.model];

    let error_result = |msg: String, http_attempts: u32| RunResult {
        status: Status::Error,
        answer: None,
        error: Some(msg),
        latency_ms: None,
        cached: false,
        usage: None,
        cost_usd: None,
        finish_reason: None,
        http_attempts,
        assertions: Vec::new(),
    };

    let mut messages = Vec::with_capacity(test.messages.len());
    for m in &test.messages {
        match template::render(&m.content, &case.vars) {
            Ok(content) => messages.push(Message {
                role: m.role,
                content,
            }),
            Err(e) => return error_result(e, 0),
        }
    }
    let req = ChatRequest {
        messages,
        temperature: test
            .temperature
            .or(model.temperature)
            .or(cfg.defaults.temperature),
        max_tokens: test
            .max_tokens
            .or(model.max_tokens)
            .unwrap_or(cfg.defaults.max_tokens),
    };
    let timeout = test
        .timeout
        .or(model.timeout)
        .unwrap_or(cfg.defaults.timeout);

    let fetched = match fetch(shared, job.model, &req, timeout, attempt).await {
        Ok(f) => f,
        Err(e) => return error_result(e.message, e.attempts),
    };
    let completion = &fetched.completion;
    let cost = match (completion.usage, model.price) {
        (Some(u), Some(p)) => match (u.input, u.output) {
            (Some(i), Some(o)) => Some((i as f64 * p.input + o as f64 * p.output) / 1_000_000.0),
            _ => None,
        },
        _ => None,
    };
    let answer = Answer {
        text: &completion.text,
        latency: fetched.latency,
        usage: completion.usage,
        cost,
        cached: fetched.cached,
    };

    let question = req
        .messages
        .iter()
        .rev()
        .find(|m| m.role == Role::User)
        .map(|m| m.content.clone())
        .unwrap_or_default();

    let mut results = Vec::with_capacity(test.assertions.len());
    for a in &test.assertions {
        let rendered = match assertions::render(a, &case.vars) {
            Ok(r) => r,
            Err(e) => {
                results.push(assertions::judge_call_failed(a, &e, t));
                continue;
            }
        };
        let r = match &rendered {
            Assertion::Judge { rubric, model: jm } => {
                let jreq = ChatRequest {
                    messages: assertions::judge_messages(&question, &completion.text, rubric),
                    temperature: Some(0.0),
                    max_tokens: cfg.models[*jm].max_tokens.unwrap_or(300),
                };
                let jtimeout = cfg.models[*jm].timeout.unwrap_or(cfg.defaults.timeout);
                match fetch(shared, *jm, &jreq, jtimeout, attempt).await {
                    Ok(f) => assertions::judge_result(
                        &rendered,
                        assertions::parse_judge(&f.completion.text),
                        t,
                    ),
                    Err(e) => assertions::judge_call_failed(&rendered, &e.message, t),
                }
            }
            Assertion::Snapshot => {
                let multi = test.cases.len() > 1;
                let path = snapshot::path(
                    &cfg.snapshot_dir,
                    &test.name,
                    &model.name,
                    multi.then_some(case.id.as_str()),
                );
                if shared.update_snapshots {
                    if attempt == 0 {
                        match snapshot::write(&path, &completion.text) {
                            Ok(()) => assertions::snapshot_written(t),
                            Err(e) => assertions::snapshot_error(t, &e),
                        }
                    } else {
                        assertions::snapshot_written(t)
                    }
                } else {
                    match snapshot::read(&path) {
                        Ok(rec) => {
                            assertions::compare_snapshot(rec.as_deref(), &completion.text, t)
                        }
                        Err(e) => assertions::snapshot_error(t, &e),
                    }
                }
            }
            other => assertions::evaluate(other, &answer, t),
        };
        results.push(r);
    }

    let status = if results.iter().any(|r| r.verdict == Verdict::Fail) {
        Status::Fail
    } else {
        Status::Pass
    };
    RunResult {
        status,
        answer: Some(completion.text.clone()),
        error: None,
        latency_ms: Some(fetched.latency.as_millis() as u64),
        cached: fetched.cached,
        usage: completion.usage,
        cost_usd: cost,
        finish_reason: completion.finish_reason.clone(),
        http_attempts: fetched.http_attempts,
        assertions: results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_passes_rounds_up() {
        assert_eq!(required_passes(1, 1.0), 1);
        assert_eq!(required_passes(5, 1.0), 5);
        assert_eq!(required_passes(5, 0.8), 4);
        assert_eq!(required_passes(5, 0.81), 5);
        assert_eq!(required_passes(3, 0.5), 2);
        assert_eq!(required_passes(10, 0.01), 1);
    }
}
