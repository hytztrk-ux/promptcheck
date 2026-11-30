# Contributing to promptcheck

Thank you for your interest in promptcheck. Bug reports, ideas and pull
requests are welcome, in English or Turkish.

## Reporting bugs

Please open an issue with:

- the promptcheck version (`promptcheck --version`) and your operating system,
- the relevant part of your `promptcheck.toml` (**remove keys and tokens**;
  promptcheck never prints them, but a copied file might contain one),
- which provider type and server you used (hosted API, Ollama, llama.cpp,
  LM Studio, a gateway),
- what you expected and what happened, ideally with `--format json` output.

## Development

You need a stable Rust toolchain (1.88 or newer). No other system libraries
are required: TLS uses rustls.

```sh
cargo build
cargo test
cargo fmt --all
cargo clippy --all-targets -- -D warnings
```

CI runs exactly these checks on Linux, Windows and macOS, so please run them
before opening a pull request.

### Tests

- Tests must not need the internet or an API key. Provider tests run against
  the mock server in `tests/common/mod.rs`, which listens on `127.0.0.1`
  with an ephemeral port and answers in the OpenAI-compatible, Anthropic or
  Gemini shape depending on the request path.
- Request building and response parsing (`src/provider/`) and assertion
  logic (`src/assertions.rs`) are pure functions with unit tests. Please keep
  I/O out of them.
- A new provider type needs unit tests for its request and response shapes
  and integration tests for success, 401, 429 and a malformed body.

### Project layout

| Path | Contents |
|---|---|
| `src/config/` | TOML loading, `${ENV}` substitution, case expansion, validation |
| `src/provider/` | Request and response shapes per API, retries, key scrubbing |
| `src/assertions.rs` | Every assertion type, judge prompt and verdict parsing |
| `src/schema.rs`, `src/jsonpath.rs` | JSON Schema subset and path lookup |
| `src/runner.rs` | Selection, concurrency, repeats, cache, judge calls, snapshots |
| `src/cache.rs`, `src/snapshot.rs` | Response cache and snapshot files |
| `src/report/` | Terminal table, JSON, JUnit XML, Markdown |
| `src/i18n.rs` | English and Turkish texts |
| `tests/` | Integration tests that run the binary against mock servers |

### Guidelines

- Keep the binary small and the dependency tree lean. Discuss new
  dependencies in an issue first.
- Text printed for people must exist in English and Turkish (`src/i18n.rs`).
  JSON keys, JUnit attributes and exit codes stay the same in both languages.
- Never log, print or cache a key or a header value.
- Update `README.md`, `README.tr.md`, `docs/` and `CHANGELOG.md` when
  behaviour or the file format changes.

## License

By contributing, you agree that your contributions are licensed under the MIT
license of this project.
