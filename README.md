<p align="center">
  <img src="assets/banner.svg" alt="promptcheck: a test runner for prompts" width="820">
</p>

<p align="center">
  A test runner for prompts: write prompts and what you expect back in a TOML file, run them against one or more models, see what broke.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/promptcheck/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

Prompts are code that nobody tests. You tweak a system prompt, or switch to a
cheaper model, and find out a week later that the JSON is no longer valid or
the answer forgot the refund policy. promptcheck keeps prompts and their
expected answers in one TOML file next to your code. `promptcheck run` sends
them to the models you list (any OpenAI-compatible endpoint, including
local servers such as Ollama, plus Anthropic and Gemini), checks every answer,
and exits non-zero when something broke, so it works the same on your laptop
and in CI. It is one binary with no runtime to install, no account and no
telemetry.

<p align="center">
  <img src="assets/run.svg" alt="Output of promptcheck run: eight results for three tests on two models, two failures with an expected/got diff and a JSON schema violation, then a model comparison and the summary" width="720">
</p>

<p align="center"><sub>Real output of the release binary. The two "models" here are a local mock
server that answers in the OpenAI-compatible and the Anthropic API shape, so the answers, latencies and
token counts come from the mock, not from real models. The prices are made up for the example.</sub></p>

## Quick start

Building from source is the way to install it today (Rust 1.88 or newer).
Prebuilt binaries for Linux, macOS and Windows are on the [Releases page](https://github.com/hytztrk-ux/promptcheck/releases).

```sh
cargo install --git https://github.com/hytztrk-ux/promptcheck --locked

promptcheck init     # writes a commented promptcheck.toml
$EDITOR promptcheck.toml
promptcheck check    # validates the file, calls nothing
promptcheck run      # runs the tests, exit code 1 if one fails
```

A small test file:

```toml
[[provider]]
name = "local"
type = "openai"                          # any OpenAI-compatible endpoint
base_url = "http://localhost:11434/v1"   # here: a local Ollama server

[[provider]]
name = "hosted"
type = "anthropic"                       # or "gemini"
api_key = "${ANTHROPIC_API_KEY}"         # keys come from the environment

[[model]]
name = "local"
provider = "local"
model = "your-local-model"               # placeholder: use an ID your server lists

[[model]]
name = "hosted"
provider = "hosted"
model = "your-hosted-model"              # placeholder

[[test]]
name = "capital-city"
prompt = "What is the capital of {{country}}? Answer with the city name only."
cases = [
  { country = "France", capital = "Paris" },
  { country = "Türkiye", capital = "Ankara" },
]

[[test.assert]]
type = "equals"
value = "{{capital}}"
ignore_case = true

[[test]]
name = "extract-order"
system = "Extract the order as JSON: customer, items (name, quantity). JSON only."
prompt = "Hi, this is Deniz. Please send me 2 bags of Turkish coffee."

[[test.assert]]
type = "json_path"
path = "$.items[0].quantity"
equals = 2
```

Every test runs against every model unless it lists its own `models`, and
the report compares them side by side.

## What it does

- **Providers:** any OpenAI-compatible chat endpoint (hosted APIs, gateways,
  Ollama, llama.cpp's server, LM Studio), the Anthropic Messages API and the
  Gemini API. Custom headers for gateways. Keys come from `${ENV_VAR}`
  references, are never printed, and are scrubbed from error messages even
  when an API echoes them back.
- **Tests:** a system prompt and a user prompt, or a full message list;
  `{{variables}}` with `cases` and a `matrix` to run one test over several
  inputs; per-test model list, temperature, output limit and timeout.
- **Assertions:** `contains` (all or any, optional case folding),
  `not_contains`, `equals`, `regex`, `starts_with`, `ends_with`, `length` in
  characters or words, `is_json`, `json_schema` (a documented subset),
  `json_path` with an expected value, `latency`, `tokens` and `cost` where the
  provider reports usage, and `snapshot`.
- **Judge:** an optional assertion where another configured model grades the
  answer against a rubric. It is marked as non-deterministic everywhere it
  shows up, because its verdict can change between runs.
- **Flaky outputs:** `--repeat 5 --pass-rate 0.8` runs every test five times
  and passes it if four runs pass.
- **Reports:** a terminal table with per-assertion detail and an
  expected-vs-got line diff, a model comparison (pass count, latency, tokens,
  cost from the prices you enter), `--format json`, JUnit XML for CI and a
  Markdown report for pull requests or job summaries.
- **Cache:** answers are cached by provider, endpoint, model and exact request
  body, so unchanged tests do not spend tokens again. `--no-cache` skips it.
- **Snapshots:** `--update-snapshots` records answers as plain text files you
  commit; later runs show a diff when an answer changes.
- **Run control:** concurrency limit, `--filter`, `--tag`, `--model`,
  `--fail-fast`, retries with backoff on 429 / 5xx / timeouts that honour
  `Retry-After`.
- English and Turkish output (`--lang tr`, or picked up from `LANG`), and
  documented exit codes:

| Code | Meaning |
|---|---|
| `0` | Every selected test passed. |
| `1` | At least one test failed. |
| `2` | Invalid test file or command line, unset `${VAR}`, or no test matched the filters. |
| `3` | Nothing failed, but some requests could not be completed (network, timeout, HTTP error). |

`promptcheck check` validates the file without sending anything; an unset
key variable is only a warning there, so CI jobs without secrets can still
lint the file. `promptcheck list` shows the tests and how many calls a run
will make.

## How it works

```mermaid
flowchart LR
    file[promptcheck.toml] --> plan[Plan<br/>tests x cases x models x repeats]
    plan --> cache{Cache hit?}
    cache -->|yes| check
    cache -->|no| api[OpenAI-compatible /<br/>Anthropic / Gemini API<br/>timeouts, retries]
    api --> store[(.promptcheck/cache)]
    api --> check[Assertions<br/>text, JSON, latency, usage]
    check -->|judge| judge[Judge model]
    check -->|snapshot| snaps[(.promptcheck/snapshots)]
    check --> report[Table / JSON / JUnit / Markdown<br/>exit code]
```

Each combination of test, variable case, model and repeat is one request.
Requests run concurrently up to the limit; each one is checked as soon as its
answer arrives. The cache key is a SHA-256 of the provider type, base URL,
model ID, the exact JSON body and the repeat index; keys and headers are not
part of it and are never written to disk.

## Compared with the usual options

| | promptcheck | Ad-hoc scripts against an API | Hosted evaluation platform | Evaluation library in a scripting language |
|---|---|---|---|---|
| Where tests live | One TOML file in your repository | Scattered code | The vendor's web app or database | Code and config in your repository |
| What you install | One binary | A language runtime and SDKs | Nothing locally; an account | A runtime and its packages |
| CI integration | Exit codes, JUnit, Markdown | Whatever you write | Usually an API or a plugin | Usually good |
| Assertions | Fixed set: text, JSON, latency, usage, judge, snapshot | Anything you code | Usually broad, with dashboards and datasets | Usually broad and extensible in code |
| Data leaves your machine | Only to the model APIs you configure | Same | Also to the platform | Same as promptcheck |

promptcheck is deliberately small. If you need custom scoring code, large
datasets, human review queues or dashboards over time, a library or a
platform is the better fit. promptcheck is for keeping a set of prompts
honest while you change them.

## Measured numbers

Measured on this build, on the machine it was built on (Linux x86_64, glibc,
2 cores shared with other builds). They are measurements, not guarantees.

| | |
|---|---|
| Release binary (`target/release/promptcheck`, stripped) | 4.2 MiB (4 436 504 bytes) |
| 200 requests (100 cases × 2 models, concurrency 8) against a local mock with no artificial delay | 1.03 to 1.08 s wall time in three runs, peak RSS (`VmHWM`) 7.1 to 7.4 MiB, 3 threads |
| The same 200 tests again, all answers from the cache | 5 to 9 ms |

The mock is a Python HTTP server and is likely the bottleneck in the
uncached number, so treat it as an upper bound for promptcheck's own work. With real models the time is whatever the model
takes; what promptcheck adds per request is small next to that. Memory was
read from `/proc/<pid>/status` while the run was going.

## Documentation

The full reference is in [docs/reference.md](docs/reference.md): every
command and option, every key of the test file, each assertion type, the
JSON Schema subset, how the judge, cache and snapshots work, the report
formats and a GitHub Actions example. A commented example is in
[`promptcheck.example.toml`](promptcheck.example.toml); `promptcheck init`
writes the same file.

## Limitations

Things promptcheck 0.1 does not do, or does in a limited way:

- **Real provider APIs were only exercised against local mock servers.** The
  test suite and the screenshots use mocks that imitate the OpenAI-compatible,
  Anthropic and Gemini request and response shapes, including their error
  bodies, 401, 429 with retry, timeouts and malformed responses. No request
  was sent to a real hosted API or a real local model server while building
  this release. API shapes change; if a provider changes its format,
  promptcheck may need an update.
- **No streaming, tools, images or structured-output modes.** promptcheck
  sends plain text chat requests and reads the text of the reply. Provider
  features such as JSON mode, function calling or vision inputs are not
  exposed; `headers` and `max_tokens_field` are the only per-provider knobs.
- **Model names are yours to supply.** promptcheck has no list of models or
  prices. The examples use placeholders on purpose.
- **The judge is a model.** Its verdict can change between runs and is only as
  good as the judge model and the rubric. It is marked as non-deterministic,
  but it still counts towards pass or fail.
- **Snapshots assume repeatable answers.** Even at temperature 0, providers do
  not promise identical output; expect some churn.
- **The cache never expires** and keeps one sample per request and repeat
  index. Delete `.promptcheck/cache` or use `--no-cache` when you want fresh
  answers.
- **Token counts and costs come from the provider's reported usage** and your
  own prices. If a server reports no usage, `tokens` and `cost` assertions are
  skipped (visible in the JSON report), not failed.
- **JSON Schema is a subset** (no `$ref`, `oneOf`, `anyOf`, `allOf`,
  `format`). Unsupported keywords are rejected at load time rather than
  ignored.
- **`ignore_case` uses Unicode lower-casing without language rules**, so the
  Turkish `İ`/`i` and `I`/`ı` pairs are not folded together.
- Partly English in Turkish mode: `--help`, validation errors of the test
  file, assertion labels (they use the test-file syntax), JSON Schema
  violation details and request error messages are in English.
- Only checked against the Rust version that built it here (1.97); the
  1.88 minimum comes from `rust-version` and the dependencies' declared
  minimums and was not compiled with a 1.88 toolchain.

## Roadmap

Ideas, not promises:

- A `promptcheck diff` that compares two JSON reports (before and after a
  prompt change).
- Reading prompts from separate files (`prompt_file = "prompts/support.md"`).
- Cache expiry and a `cache prune` command.
- A `similar_to` assertion based on embeddings, clearly marked as fuzzy.
- Streaming requests to measure time to first token.
- More provider shapes where the OpenAI-compatible one does not fit.

## Contributing

Bug reports and pull requests are welcome, in English or Turkish. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE) © The promptcheck contributors

---

<p align="center"><sub>Built and maintained at <a href="https://nexnexus.com">NEXNEXUS</a>.</sub></p>
