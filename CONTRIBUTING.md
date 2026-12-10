# Contributing to finchart

Thanks for your interest. Bug reports, small fixes and work from the
[Roadmap](README.md#roadmap) are all welcome. For anything bigger than a bug fix,
please open an issue first so we can agree on the shape before you spend time on
it.

[`ARCHITECTURE.md`](ARCHITECTURE.md) explains how the code fits together and
where each kind of change goes.

## Setup

You need Rust **1.96** or newer (`rustup update stable`). Nothing else: the gRPC
adapter's `protoc` is vendored.

```bash
git clone https://github.com/chiefmanny/finchart && cd finchart
cargo test                              # the whole workspace
cargo run --release -p finchart -- live # try it (q to quit)
```

The browser demo is optional. It needs `rustup target add wasm32-unknown-unknown`
and `cargo install wasm-pack`; then run `./web/build.sh && python3 -m http.server
--directory web`.

## Before you open a pull request

CI runs exactly these, and all must pass:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

CI also builds the WebAssembly bundle (`./web/build.sh`). If you touch
`finchart-web/` or the core crates, `cargo test -p finchart-web` runs the WASM
binding's logic on your machine without needing a wasm toolchain.

## How we work

**Tests first.** Every behavior in this repo was written test-first: add a failing
test, then the code that passes it. A pull request that adds behavior without a
test will be asked for one. Benchmark timings are never asserted; test structure
(counts, sizes, bytes) instead.

**Determinism is a requirement.** The same inputs must give byte-identical output:
generators are seeded, the renderer has no clock, and replaying a recording
reproduces the original state exactly. Don't introduce wall-clock time,
`HashMap` iteration order or anything else that varies between runs into the core
crates or the renderer.

**Golden files.** `finchart/tests/golden/` holds the exact bytes of every
deterministic frame (snapshots, scenarios and replay frames). If your change
alters what gets drawn, `cargo test` fails and shows the first line that differs
in each file. If the change is intended, re-bless the fixtures and look over the
diff before committing:

```bash
FINCHART_BLESS=1 cargo test -p finchart golden
git diff finchart/tests/golden
```

Mention visual changes in the pull request; a before/after frame helps review.

**Dependencies stay at the edges.** `market-core`, `render-core` and
`backend-terminal` depend only on `std` and each other. Don't add crates to them;
hand-write the small thing instead (the RNG, ANSI and HTML output and the date
formatter already are). Third-party crates belong in the binaries only:
`crossterm` in `finchart`/`examples-matching-engine`, `tonic`/`prost`/`tokio` in
`examples-matching-engine`, `wasm-bindgen` in `finchart-web`, `ratatui-core`
(and `ratatui` for its example) in `finchart-ratatui`. Check with
`cargo tree -p finchart-market` (and the others).

**Scope.** Indicators, drawing tools, persistence, plugin systems, and exchange or
broker API clients are out of scope for now. A graphical backend and live exchange
feeds are on the roadmap but need a design discussion first: please open an issue
rather than a pull request.

## Commits and pull requests

- Keep each pull request to one change, with tests and any doc updates
  (README, `ARCHITECTURE.md`, `finchart help` text) in the same pull request.
- Commit messages follow a light Conventional Commits style:
  `feat(replay): …`, `fix(bench): …`, `docs: …`, `test: …`, `refactor: …`,
  `perf: …`, `ci: …`. The summary says what changed, in the imperative; the
  body says why.
- If a change affects a recorded demo GIF, re-recording it is welcome but not
  required (`docs/media/render.sh`, needs `vhs` and `ffmpeg`).

## Reporting bugs

Please include the command you ran, your terminal and its size, your OS, and
what you expected. For rendering bugs, `finchart replay FILE --at M:SS` (or a
`finchart snapshot`) prints a single frame as plain text, which is ideal to paste.

## License

By contributing, you agree that your contributions are dual licensed under
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at the user's option, as the
rest of the project is, without any additional terms or conditions.
