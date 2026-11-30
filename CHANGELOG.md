# Changelog

All notable changes to this project are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-30

First public release.

### Added

- Single `promptcheck` binary with the commands `init`, `check`, `list` and `run`.
- Tests in one TOML file: system prompt, user prompt or a full message list,
  `{{variable}}` placeholders, `vars`, `cases` and a `matrix` that expands into
  every combination. `${ENV_VAR}` / `${ENV_VAR:-default}` substitution, strict
  unknown-key checking and all validation errors reported together.
- Providers: any OpenAI-compatible chat endpoint (with `max_tokens_field` for
  servers that expect `max_completion_tokens`), the Anthropic Messages API and
  the Gemini API. Custom headers, keys from the environment, keys never printed
  and scrubbed from error messages.
- Timeouts and retries with exponential backoff on 408, 409, 429, 5xx,
  timeouts and connection errors; `Retry-After` is honoured.
- Assertions: `contains` (all or any, optional case folding), `not_contains`,
  `equals`, `regex`, `starts_with`, `ends_with`, `length` (characters or
  words), `is_json`, `json_schema` (documented subset), `json_path`,
  `latency`, `tokens`, `cost` (from prices you enter), `judge` (graded by
  another configured model, marked as non-deterministic) and `snapshot`.
- `run` options: concurrency limit, `--filter`, `--tag`, `--model`,
  `--repeat` with `--pass-rate` for flaky outputs, `--fail-fast`,
  `--no-cache`, `--update-snapshots`.
- Reports: terminal table with per-assertion detail and line diffs, model
  comparison, JSON, JUnit XML and Markdown (`--format`, or extra files with
  `--json`, `--junit`, `--markdown`).
- Response cache keyed by provider, endpoint, model and request body.
- English and Turkish output (`--lang`, `language` in the file, or the locale).
- Documented exit codes: 0 passed, 1 failed, 2 invalid file or usage,
  3 request errors only.
- CI and release workflows for Linux, macOS and Windows.

[Unreleased]: https://github.com/hytztrk-ux/promptcheck/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/hytztrk-ux/promptcheck/releases/tag/v0.1.0
