# promptcheck reference

**English** | [Türkçe](reference.tr.md) · [Back to the README](../README.md)

- [Commands](#commands)
- [Exit codes](#exit-codes)
- [Test file reference](#test-file-reference)
- [Assertions](#assertions)
- [Repeats and flaky outputs](#repeats-and-flaky-outputs)
- [Cache](#cache)
- [Snapshots](#snapshots)
- [Reports](#reports)
- [Running in CI](#running-in-ci)

## Commands

| Command | What it does |
|---|---|
| `promptcheck init [--force]` | Writes a commented example test file to `promptcheck.toml` (or to the path given with `--config`). |
| `promptcheck check` | Validates the test file and prints how many model calls a full run makes. Sends nothing. |
| `promptcheck list` | Lists the tests with their tags, models, number of variable combinations and assertion types. Sends nothing. |
| `promptcheck run [options]` | Runs the tests and prints a report. |

Global options:

| Option | Description |
|---|---|
| `-c, --config <PATH>` | Test file. Default `promptcheck.toml`, or the `PROMPTCHECK_CONFIG` environment variable. |
| `--lang en\|tr` | Output language. Default: `language` in the test file, then `LC_ALL`, `LC_MESSAGES`, `LANG` (Turkish if the first one set starts with `tr`), then English. `PROMPTCHECK_LANG` works too. |
| `--color auto\|always\|never` | Colors in the terminal report. `auto` uses colors when stdout is a terminal and `NO_COLOR` is not set. |

`run` options:

| Option | Description |
|---|---|
| `-f, --filter <TEXT>` | Only tests whose name contains `TEXT` (case-insensitive). Repeatable; a test runs if any filter matches. |
| `-t, --tag <TAG>` | Only tests with this tag. Repeatable; any tag matches. |
| `-m, --model <NAME>` | Only these model aliases. Repeatable. |
| `-j, --concurrency <N>` | Requests in flight, 1 to 64. Default: `concurrency` in `[defaults]`, or 4. |
| `--repeat <N>` | Run every selected test N times (1 to 100). Overrides `repeat` in the file. |
| `--pass-rate <RATE>` | Share of repeats that must pass, greater than 0 and at most 1. Overrides `pass_rate` in the file. |
| `--fail-fast` | After the first test that can no longer pass, start no new requests. Requests already in flight finish. Skipped combinations are reported as "not run". |
| `--no-cache` | Neither read nor write the response cache. |
| `--update-snapshots` | Record the current answers as the new snapshots instead of comparing. |
| `--format table\|json\|junit\|markdown` | What to print on stdout. Default `table`. |
| `--json <PATH>`, `--junit <PATH>`, `--markdown <PATH>` | Also write that report to a file. Can be combined, e.g. a table on screen and JUnit for the CI. |

Warnings (for example an unset variable during `check`) go to stderr, so
`--format json` output on stdout stays valid JSON.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Every selected test passed. |
| `1` | At least one test failed an assertion. |
| `2` | The test file is invalid, a command-line option is wrong, a `${VAR}` is unset during `run`, or no test matches the filters. |
| `3` | No test failed, but at least one request could not be completed (network error, timeout, HTTP error, unreadable response) after the configured retries. |

If both failures and request errors happen, the code is `1`.

## Test file reference

A complete, commented example is in
[`promptcheck.example.toml`](../promptcheck.example.toml); `promptcheck init`
writes the same file. Unknown keys are rejected, so typos are caught early,
and all problems are reported at once.

Durations are strings such as `"500ms"`, `"30s"`, `"2m"` or `"1m 30s"`. A
plain number means seconds.

### Environment variables

Any string value may contain `${NAME}`, which is replaced with the value of
the environment variable `NAME`. `${NAME:-default}` uses `default` when `NAME`
is unset or empty, and `$${` gives a literal `${`. Substitution happens on
values only, never in comments.

During `run` an unset variable is an error that names it. `check` and `list`
never send a request, so they only warn and continue; that lets CI validate
the file in jobs that have no keys.

`${...}` (environment) and `{{...}}` (test variables) are different things:
the first is resolved once when the file is loaded, the second per case.

### Top level

| Key | Default | Description |
|---|---|---|
| `language` | – | `"en"` or `"tr"`. Output language when `--lang` is not given. |

### `[defaults]`

| Key | Default | Description |
|---|---|---|
| `temperature` | not sent | Sampling temperature, 0 to 2. When unset, the field is left out and the provider's default applies. |
| `max_tokens` | `512` | Output limit per answer. |
| `timeout` | `"60s"` | Per HTTP attempt. |
| `retries` | `2` | Extra attempts after a retryable failure (0 to 10). |
| `retry_delay` | `"1s"` | Wait before the first retry; doubles each time, at most 30 s. A `Retry-After` header in seconds takes precedence. |
| `concurrency` | `4` | Requests in flight (1 to 64). |
| `models` | all models | Model aliases a test runs against when it does not list its own. |
| `judge` | – | Model alias used by `judge` assertions that do not name one. |
| `repeat` | `1` | Runs per test and model (1 to 100). |
| `pass_rate` | `1.0` | Share of repeats that must pass. |

Retryable failures: HTTP 408, 409, 429 and 5xx, timeouts and connection
errors. Other 4xx responses (401, 403, 400, 404 ...) and unreadable bodies
fail at once, because retrying would not change them.

### `[storage]`

| Key | Default | Description |
|---|---|---|
| `cache_dir` | `".promptcheck/cache"` | Response cache. Keep it out of git. |
| `snapshot_dir` | `".promptcheck/snapshots"` | Recorded answers. Commit these. |

Relative paths are resolved against the directory of the test file.

### `[[provider]]`

| Key | Default | Description |
|---|---|---|
| `name` | required | Referenced by models. |
| `type` | required | `"openai"` (any OpenAI-compatible chat endpoint; `"openai-compatible"` is accepted as well), `"anthropic"` or `"gemini"`. |
| `base_url` | per type | See below. A trailing `/` is ignored. |
| `api_key` | – | Use `${ENV_VAR}`. Optional for local servers. |
| `headers` | – | Extra request headers, e.g. for a gateway: `headers = { "x-team" = "${TEAM_TOKEN}" }`. A header with the same name as a built-in one replaces it. Values are treated as secrets. |
| `max_tokens_field` | `"max_tokens"` | `openai` only: set to `"max_completion_tokens"` for servers that expect that field name. |
| `anthropic_version` | `"2023-06-01"` | `anthropic` only: value of the `anthropic-version` header. |

What each type sends:

| `type` | Request | Key header | Default `base_url` |
|---|---|---|---|
| `openai` | `POST {base_url}/chat/completions` | `Authorization: Bearer <key>` | `https://api.openai.com/v1` |
| `anthropic` | `POST {base_url}/v1/messages` (or `{base_url}/messages` if `base_url` ends in `/v1`) | `x-api-key: <key>` | `https://api.anthropic.com` |
| `gemini` | `POST {base_url}/v1beta/models/{model}:generateContent` (no extra version segment if `base_url` already ends in `/v1beta` or `/v1`) | `x-goog-api-key: <key>` | `https://generativelanguage.googleapis.com` |

The Gemini key goes in a header, not in the URL, so it cannot show up in an
error message.

Local servers that speak the OpenAI-compatible shape work with
`type = "openai"`. Typical base URLs (these are the servers' usual defaults;
check yours):

```toml
base_url = "http://localhost:11434/v1"   # Ollama
base_url = "http://localhost:8080/v1"    # llama.cpp server
base_url = "http://localhost:1234/v1"    # LM Studio
```

### `[[model]]`

| Key | Default | Description |
|---|---|---|
| `name` | required | Alias used in tests, reports and snapshot file names. |
| `provider` | required | Name of a `[[provider]]`. |
| `model` | required | Model ID as the provider expects it. promptcheck does not know which IDs exist; use the ones your provider lists. |
| `temperature`, `max_tokens`, `timeout` | from `[defaults]` | Per-model overrides. |
| `price` | – | `{ input = 0.15, output = 0.60 }`: US dollars per million input and output tokens, as you enter them. Needed by `cost` assertions and shown in the model comparison. promptcheck has no price list of its own. |

Precedence for `temperature`, `max_tokens` and `timeout`: test, then model,
then `[defaults]`.

### `[[test]]`

| Key | Default | Description |
|---|---|---|
| `name` | required | Unique. Used for `--filter`, reports and snapshot paths. |
| `description` | – | Free text. |
| `tags` | `[]` | For `--tag`. |
| `models` | `[defaults].models` | Model aliases to run against. With several, the report compares them. |
| `system` | – | System prompt. |
| `prompt` | – | User message. Either `prompt` or `messages` is required. |
| `messages` | – | Full conversation: `[{ role = "system"\|"user"\|"assistant", content = "..." }, ...]`. Needs at least one user message. |
| `vars` | `{}` | Variables shared by all cases. |
| `cases` | – | List of variable tables; one case each. |
| `matrix` | – | Table of lists; every combination is a case. Combined with `cases`, each case is crossed with every combination. |
| `assert` | required | One or more assertions (`[[test.assert]]`). |
| `repeat`, `pass_rate` | from `[defaults]` | See [Repeats](#repeats-and-flaky-outputs). |
| `temperature`, `max_tokens`, `timeout` | from the model | Per-test overrides. |

#### Variables

`{{name}}` in `system`, `prompt`, `messages` and in the string values of
`contains`, `not_contains`, `equals`, `regex`, `starts_with`, `ends_with` and
`judge` rubrics is replaced per case. Only `{{` + a name (letters, digits,
`_`, `-`, spaces around it allowed) + `}}` is a placeholder, so JSON examples
in a prompt are left alone. A placeholder with no value in some case is a
validation error. Values may be strings, numbers or booleans.

```toml
[[test]]
name = "capital-city"
prompt = "What is the capital of {{country}}? Answer with the city name only."
cases = [
  { country = "France", capital = "Paris" },
  { country = "Japan", capital = "Tokyo" },
]
[[test.assert]]
type = "equals"
value = "{{capital}}"
ignore_case = true
```

```toml
[[test]]
name = "greeting"
prompt = "Greet a {{audience}} customer in {{lang}}."
vars = { shop = "Kahve Dünyası" }
matrix = { lang = ["English", "Turkish"], audience = ["new", "returning"] }   # 4 cases
```

A test may have at most 256 cases. In reports a case is labelled by the
variables the prompt uses (`capital-city [country=France]`); if that is not
unique, all varying variables are shown.

## Assertions

Each `[[test.assert]]` has a `type`. All of them run on every answer; a test
passes when none fails. An assertion can also be *skipped* (for example
`tokens` when the provider reports no usage); a skip does not fail the test
and is visible in the JSON report.

| `type` | Keys | Passes when |
|---|---|---|
| `contains` | `value` or `values`, `any` (false), `ignore_case` (false) | The answer contains every value (or any of them with `any = true`). |
| `not_contains` | `value` or `values`, `ignore_case` | The answer contains none of the values. |
| `equals` | `value`, `ignore_case` (false), `trim` (true) | The answer equals the value; with `trim`, surrounding whitespace is ignored on both sides. Failures show a line diff. |
| `regex` | `pattern`, `ignore_case` | The pattern matches somewhere in the answer. Use `^...$` for a full match. [Syntax](https://docs.rs/regex/latest/regex/#syntax). |
| `starts_with` / `ends_with` | `value`, `ignore_case` | Leading / trailing whitespace of the answer is ignored. |
| `length` | `min`, `max`, `unit` (`"chars"` or `"words"`) | Characters (of the trimmed answer) or whitespace-separated words are within the bounds. |
| `is_json` | – | The answer parses as JSON. |
| `json_schema` | `schema` | The answer is JSON and matches the schema (subset below). `schema` is a TOML table or a string containing JSON. |
| `json_path` | `path`, `equals` (optional) | The path exists, and equals the value if given. Numbers compare by value (`2` equals `2.0`). |
| `latency` | `max` (duration) | The successful HTTP attempt took at most `max`. |
| `tokens` | `max` (total), `max_input`, `max_output` | Reported usage is within the limits. Skipped when the provider reports no usage. |
| `cost` | `max` (US dollars) | Usage × the model's `price` is at most `max`. Every model of the test needs a `price`. Skipped without reported usage. |
| `judge` | `rubric`, `model` (default `[defaults].judge`) | Another model says the answer meets the rubric. Not deterministic, see below. |
| `snapshot` | – | The answer equals the recorded snapshot. See [Snapshots](#snapshots). |

For all JSON assertions, a single Markdown code fence around the answer
(```` ```json ... ``` ````) is removed before parsing, because models add one
so often. Anything else around the JSON makes it invalid.

`ignore_case` uses Unicode lower-casing without language rules. In
particular, Turkish dotted/dotless i pairs (`İ`/`i`, `I`/`ı`) are not treated
as the same letter.

### JSON paths

`$.items[0].name`, `items[0].name` (the `$.` is optional), `$["key with
dots"]`, and `$` for the whole document. No wildcards, filters or slices.

### JSON Schema subset

Supported keywords: `type` (a name or a list), `properties`, `required`,
`additionalProperties` (boolean or schema), `items`, `enum`, `const`,
`minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `minLength`,
`maxLength`, `pattern`, `minItems`, `maxItems`. `title`, `description`,
`examples`, `$schema` and `$id` are accepted and ignored.

Any other keyword (`$ref`, `oneOf`, `anyOf`, `allOf`, `format`, ...) is
rejected when the file is loaded, so a schema never silently checks less
than it seems to. Violations are reported with their path: the total count
and the first five.

### Judge

```toml
[defaults]
judge = "grader"          # a model alias defined in [[model]]

[[test.assert]]
type = "judge"
rubric = "The reply offers a return and promises nothing beyond the 30-day policy."
# model = "other-grader"  # per assertion
```

The judge model gets a fixed system prompt, the last user message of the test,
the answer and the rubric, at temperature 0, and is asked to reply with
`{"pass": true|false, "reason": "..."}`. A reply that starts with PASS or FAIL
is accepted too; anything else fails the assertion as unreadable. The judge
call goes through the same cache, retries and timeout as other calls.

The verdict comes from a model, so it can change between runs for the same
answer, and it is only as good as the judge model and the rubric. Reports
mark it as `judge (non-deterministic)`, the JSON has `"deterministic": false`,
and the terminal summary says so when a judge was involved. Prefer the
deterministic assertions where they can express what you want. `latency` is
also marked non-deterministic.

## Repeats and flaky outputs

With `--repeat 5 --pass-rate 0.8` every test and model runs five times and
passes if at least four runs pass (the required number is rounded up). Runs
are independent requests; each repeat has its own cache entry, so a cached
rerun reproduces the same five answers without new calls.

The table shows `4/5 runs passed, needs 4`, and the failure detail shows the
first run that failed.

## Cache

Answers are cached in `cache_dir`, one JSON file per request. The key is a
SHA-256 of the provider type, `base_url`, model ID, the exact request body
(messages, temperature, output limit) and the repeat index. Keys and headers
are not part of the key and are not stored. Changing a prompt, a variable,
the model or a parameter therefore makes a new request; an unchanged test
costs nothing on the next run.

Cached answers keep the latency measured when they were fetched; `latency`
assertions on a cached answer say so. Error responses are never cached.

There is no expiry. Delete the directory to clear it, or use `--no-cache`.
With a temperature above 0 the cache freezes one sample; use `--no-cache`
with `--repeat` to measure how stable an answer really is.

## Snapshots

A `snapshot` assertion compares the answer with a file recorded earlier:

```sh
promptcheck run --update-snapshots   # record (or re-record) answers
promptcheck run                      # fail when an answer changes
```

Files are `snapshot_dir/<test>/<model>.txt`, or
`<model>--<case id>.txt` for tests with several cases (the id is a short hash
of the case's variables). Names are lower-cased and reduced to `a-z`, `0-9`,
`_`, `.` and `-`. Line endings are normalized and trailing whitespace at the
end is ignored. Commit the files: the diff in review shows how the answer
changed. A missing snapshot fails with a hint to run `--update-snapshots`.

Snapshots work best at temperature 0 with a model that answers the same way
for the same request; even then, providers do not guarantee identical output.

## Reports

**Table** (default): one row per test, case and model with status, mean
latency, mean total tokens and a note; then details for every failure (the
assertion, why it failed, what came back, and a line diff for `equals` and
`snapshot`); a model comparison when several models ran; a summary.

**JSON** (`--format json`): keys are always English. An abridged example:

```json
{
  "tool": "promptcheck",
  "version": "0.1.0",
  "file": "promptcheck.toml",
  "started_at": "2026-11-30T10:00:00Z",
  "duration_ms": 1890,
  "exit_code": 1,
  "summary": { "total": 8, "passed": 6, "failed": 2, "errors": 0, "not_run": 0, "cached_answers": 0 },
  "results": [
    {
      "test": "capital-city", "tags": ["smoke"], "case": "country=France",
      "vars": { "country": "France", "capital": "Paris" },
      "model": "local", "provider": "local", "model_id": "your-local-model",
      "status": "pass", "passed_runs": 1, "required_passes": 1,
      "runs": [
        {
          "status": "pass", "answer": "Paris", "latency_ms": 128, "cached": false,
          "usage": { "input": 57, "output": 2, "total": 59 }, "cost_usd": null,
          "finish_reason": "stop", "http_attempts": 1,
          "assertions": [
            { "type": "equals", "label": "equals \"Paris\" (ignore case)", "verdict": "pass",
              "message": "", "deterministic": true }
          ]
        }
      ]
    }
  ]
}
```

`status` is `pass`, `fail` or `error`; an assertion `verdict` is `pass`,
`fail` or `skip`. A run that could not get an answer has `error` instead of
`answer`. Human-readable `message` texts follow `--lang`.

**JUnit XML** (`--format junit` or `--junit report.xml`): one `<testsuite>`
per test, one `<testcase>` per model and case (`name="local [country=France]"`,
`classname` = the test name). Assertion failures are `<failure type="assertion">`,
request errors `<error type="request">`, and the answer is in `<system-out>`.
"Not run" combinations are counted in the `skipped` attribute of
`<testsuites>`.

**Markdown** (`--format markdown` or `--markdown report.md`): summary,
results table, model comparison and failure details with `diff` blocks,
suitable for a pull request comment or a CI job summary.

## Running in CI

A GitHub Actions job that validates the file on every pull request and runs
the tests where the key is available:

```yaml
jobs:
  prompts:
    runs-on: ubuntu-latest
    env:
      OPENAI_API_KEY: ${{ secrets.OPENAI_API_KEY }}
    steps:
      - uses: actions/checkout@v4
      - name: Install promptcheck
        run: cargo install --git https://github.com/hytztrk-ux/promptcheck --locked
      - name: Validate
        run: promptcheck check
      - name: Run prompt tests
        if: env.OPENAI_API_KEY != ''
        run: |
          promptcheck run --no-cache --junit promptcheck.xml --markdown promptcheck.md
      - name: Job summary
        if: always()
        run: test -f promptcheck.md && cat promptcheck.md >> "$GITHUB_STEP_SUMMARY" || true
```

Notes:

- In CI the cache directory usually starts empty, so every run calls the
  model. You can restore `.promptcheck/cache` with your CI's cache action if
  you want unchanged tests to be free there too.
- Use exit code `3` if you want to tell "the API was unreachable" apart from
  "a prompt broke".
- Keep `concurrency` modest for hosted APIs with rate limits; 429 responses
  are retried, but each retry adds delay.
