# Library Readiness V1 — Plan

> Status: implemented. Make the core crates embeddable (cell grid + ratatui
> widget), correct for any tick size, fast at any zoom and on any seek, with a
> stable options API, and ready for crates.io (prepare only — no publish).

## Context

A review of finchart from the point of view of someone building an app on it found that it works as a showcase but is hard to adopt as a library:

- **Price format:** prices are always shown with 2 decimals, which garbles forex and small crypto prices.
- **Output format:** the only output is an ANSI `String`, so ratatui and other TUI frameworks cannot embed the chart as a widget.
- **Zoomed-out cost:** level-of-detail (LOD) aggregation and autoscale read every visible candle each frame. Zoomed all the way out, a frame costs O(n), and no benchmark covers that case.
- **Seeking back:** a backward seek in replay refolds the whole session from the start. `WasmChart::seek` refolds even when seeking forward.
- **API stability:** `ChartOptions` has public fields and is built as a struct literal at about 10 call sites, so any new option breaks every caller.
- **Publishing:** the library crates have no crates.io metadata and depend on each other by path only. `render-core` is also already taken on crates.io.

The goal is to make the core crates embeddable, correct for any tick size and fast at any zoom, then get them ready to publish. **Prepare only: the user runs `cargo publish`.**

These items are out of scope: millisecond timestamps, local-time axes, line or overlay series, repainting only changed cells, and splitting `render.rs`.

This plan is a new milestone. Step 0 writes it to `docs/library-readiness-v1-plan.md` and adds it to the milestone list in CLAUDE.md.

## Ground rules (every step)

- **TDD:** write a failing test first. Then `cargo test`, `cargo clippy --workspace --all-targets -D warnings` and `cargo fmt --check` must all be clean.
- **Golden fixtures:** they must stay byte-identical, because no step changes default output. Never re-bless them. A golden diff means a bug.
- **One commit per step**, made on a feature branch, not on `main`.
- **Dependencies:** the cores stay zero-dependency. Check with `cargo tree -p market-core -p render-core -p backend-terminal`.

## Step 1 — Make `ChartOptions` future-proof (foundation)

The other steps add new options, so this goes first.

- **`crates/backend-terminal/src/render.rs`:**
  - Add `#[non_exhaustive]` to `ChartOptions`, `Style` and `ColorMode`.
  - Add `ChartOptions::new(width, height)`, which is `Default` with that size.
  - External crates cannot use `..Default::default()` on a `#[non_exhaustive]` struct. Convert the literal sites to `let mut o = ChartOptions::new(w, h); o.style = …;` instead.
  - The sites are `finchart/src/{browse.rs:150, frame.rs:60, live/scenarios.rs:152, live/replay.rs:248, bench/mod.rs:44,108, bench/snapshot.rs:51}`, `finchart-web/src/lib.rs:359` and `examples-matching-engine/src/render.rs:63`.
- **Enums that will grow:** add `#[non_exhaustive]` to `MarketEvent`, `ApplyResult` and `ScenarioKind` (`crates/market-core/src/{event,state,scenario}.rs`). Add `_ =>` arms where other crates match on them.
- **Leave stable data shapes exhaustive:** `Candle`, `Bar`, `Viewport` and `CulledView`.
- **Test:** a compile-level test in `finchart` that builds options via `new` and mutates them.

## Step 2 — Configurable price precision

- **New field:** `ChartOptions.price_decimals: usize`, defaulting to 2.
- **New helper:** `pub fn decimals_for_tick(tick: f64) -> usize` in backend-terminal. It counts decimals until `tick` is an integer, within an epsilon: 0.01 → 2, 0.00001 → 5, 1.0 → 0, 0.25 → 2.
- **Route every price string through `price_label(v, decimals)`** (`render.rs:593`):
  - gutter labels and `gutter_for` (:599), so the gutter widens with more decimals
  - the crosshair gutter price (:352)
  - `readout` (:556)
  - the status line range in `compose_status` (:1081, hardcoded `.2` today)
  - the depth panel spread (:943, `spr {s:.2}`)
  - `fmt_depth_level` (:965, `{price:>8.2}`)
- **Depth panel width:** `DEPTH_PANEL_COLS = 18` becomes a width computed in `Geometry::new`. It is `max(18, price width + size width + bar)`, so long prices squeeze the plot instead of overflowing. Total width stays `width × height`.
- **Callers pass `decimals_for_tick(tick)` from the tick size they already have:**
  - `finchart` (Player `Settings.tick`, `ReplayConfig`, scenarios, browse)
  - `finchart-web` (`WasmChart`'s tick)
  - `examples-matching-engine`
  - the hardcoded `.2` strings in `finchart/src/live/replay.rs:352,371`
- **Tests:**
  - `decimals_for_tick` cases.
  - A series near 1.08 with `price_decimals = 5` shows `1.08345`-style labels in the gutter, status, depth and readout, and the frame is still `w × h`.
  - The existing `@ {:.2}` test (`render.rs:1859`) still passes.
  - The goldens stay unchanged, because tick 0.01 → 2.

## Step 3 — Public cell grid (`render_cells`)

- **`crates/backend-terminal/src/grid.rs`:**
  - Make it public as `CellGrid`.
  - Rename the colours to semantic, themeable roles: `pub enum CellColor { Default, Up, Down, Note }`, marked `#[non_exhaustive]`. Up is green (up and bid), Down is red, Note is yellow.
  - Add `pub struct Cell { pub ch: char, pub color: CellColor }`.
  - Public API: `cols()`, `rows()`, `get(col, row) -> Option<Cell>`, `row(r) -> impl Iterator<Item = Cell>`, `to_plain()` and `to_ansi()`.
  - `to_plain` is `#[cfg(test)]` today and becomes public.
- **`render.rs`:**
  - Add `pub fn render_cells(view, opts) -> CellGrid`, which holds the current body of `render_chart` up to the grid.
  - `render_chart` becomes `render_cells(..)` serialised by `grid_to_string(.., opts.color)` (:1091). This keeps it byte-identical, which the goldens guard.
  - Re-export `CellGrid`, `Cell`, `CellColor` and `render_cells` from `lib.rs`.
- **Tests:**
  - For several option sets, `render_cells(..).to_ansi()` and `to_plain()` equal `render_chart` with `Ansi` and `Plain`.
  - `get` returns `Up` and `Down` on known bars.

## Step 4 — `finchart-ratatui` adapter crate

- **New workspace member `finchart-ratatui/`:**
  - Depends on the three cores and `ratatui-core` 0.1.x. That is ratatui 0.30's crate for widget libraries, so it is lighter than full ratatui.
  - Full `ratatui` is a dev-dependency, used only by the example.
- **API:**
  - `ChartWidget<'a> { view: CulledView<'a>, opts: ChartOptions, theme: Theme }` implements `Widget`.
  - `render(area, buf)` sets `opts.width/height` from `area`, calls `render_cells` and copies each cell into `buf[(area.x + c, area.y + r)]` with `set_char` and `set_fg(theme.fg(color))`.
  - `Theme` maps `CellColor` to a ratatui `Color`. The default is Green / Red / Yellow / Reset.
  - `ChartWidget::layout(area)` wraps `backend_terminal::layout` and offsets it by `area.x/y`, so mouse hit-testing works inside a sub-area.
- **Example:** `examples/basic.rs` is a ratatui app that draws `generate()` data with pan keys.
- **Tests:**
  - Render into `Buffer::empty(Rect::new(3, 2, 120, 30))`. The symbols match `render_cells(..).to_plain()` row by row at the offset, and up and down cells carry the theme colours.
  - A zero-size area does nothing.
- **Dependency rule:** ratatui lives only in this crate. Update CLAUDE.md (dependency rules, layout, commands) and confirm with `cargo tree` that the core crates did not gain it.

## Step 5 — Zoomed-out frames independent of the visible count

- **Range index in `CandleSeries`** (new private module `crates/market-core/src/summary.rs`, owned by `candle.rs`):
  - Store block summaries for blocks of 64 candles: min low, max high, and sums of volume, buy and sell.
  - Add a second level of blocks of 4,096 candles.
  - It lives inside `CandleSeries`, so live updates keep it current:
    - `push` folds the new candle into the last block.
    - `update_last` and `add_flow_last` recompute the last L1 block (≤ 64 reads) and the last L2 block (≤ 64 reads).
  - Memory is about 1% of the columns. Report it separately as `CandleSeries::index_bytes()`.
- **Range query:** add `CandleSeries::range_summary(start, end) -> RangeSummary`. It scans the partial edges and uses whole blocks in between, so it costs O(64 + 64 + blocks).
- **Expose it to the renderer:**
  - `CulledView` gains a borrowed handle to the index plus its base offset.
  - `cull` (`crates/render-core/src/viewport.rs:128`) sets both.
  - `price_extent()` (:115) uses the index.
  - `aggregate` (`crates/render-core/src/aggregate.rs:36`) uses the index for any bucket of 256 candles or more. Smaller buckets use the existing linear loop.
  - Min and max are exact in any order. Sums can differ in the last bits, so the threshold keeps small zoom levels byte-identical.
- **Running CVD:** `CandleBuilder::cumulative_delta()` (`crates/market-core/src/live.rs:138`) sums the whole series every frame. Read the totals from the index instead.
- **Benchmark (`finchart/src/bench/mod.rs`):**
  - Add a "zoomed out" column that renders a full-series viewport for 10k, 100k and 1M candles.
  - Add `index_bytes` to the table and to `metrics.json`.
  - Update the README Performance table and wording.
- **Tests:**
  - Property-style tests over seeded random series and ranges: `range_summary` equals a linear scan (min and max exact, sums within 1e-9 relative).
  - The same holds after interleaved `push`, `update_last` and `add_flow_last`.
  - Indexed and linear `aggregate` agree.
  - The goldens are unchanged.

## Step 6 — Seek checkpoints (shared replay timeline)

- **New `crates/market-core/src/timeline.rs`:**
  - `Timeline { events: Vec<MarketEvent>, applied, checkpoints }`.
  - API: `fold_to(ts)`, `seek(ts)` and `append(events)`.
  - Both `finchart/src/player.rs` (:148-308, `fold_to_position`/`seek`/`append`) and `finchart-web/src/lib.rs` (:120-142, 302-318) use it. This removes the duplicate folding code and fixes the web full refold on forward seeks.
- **Cheap checkpoints:** don't clone `ChartState`, because its series grows with the session. Add `ChartState::checkpoint() -> Checkpoint` and `restore(&Checkpoint)` in `state.rs`/`live.rs`. A checkpoint stores:
  - the candle count and the forming last candle with its flow
  - the builder's scalars
  - clones of the book, the capped heatmap and the trade ring
- **Restore:** call `CandleSeries::truncate(len)` (new; it keeps the index consistent), then put back the last candle and the rest. This works because candles that have rolled over never change.
- **Spacing:** take a checkpoint every 2,000 applied events, keeping at most 128. When the list is full, drop every other one and double the spacing. A backward seek finds the latest checkpoint at or before the target with `partition_point`, restores it and folds forward.
- **Tests:**
  - For seeded random sequences of seeks back and forth over a long `synth::events` stream (including across appends), the state equals a fresh fold, using `ChartState: PartialEq`. This extends `player.rs:663`.
  - Events re-applied after a backward seek are at most the spacing.
  - `WasmChart` forward seek folds incrementally.
- **Benchmark:** add a "seek back" row to `finchart bench` that runs a 1M-event synthetic session and seeks from the end to the middle.

## Step 7 — crates.io readiness (prepare only)

- **Rename the packages.** `render-core` is taken, and the other names are generic. Proposed names:
  - `market-core` → `finchart-market`
  - `render-core` → `finchart-render`
  - `backend-terminal` → `finchart-terminal`
  - `finchart-ratatui` keeps its name
- **Keep internal imports unchanged.** The workspace deps keep their aliases, for example `market-core = { package = "finchart-market", path = "crates/market-core", version = "0.1.0" }`. Code keeps `use market_core::…`. Outside users import `finchart_market`.
- **Per-crate manifests:** `description`, `readme`, `keywords`, `categories` (e.g. `visualization`, `finance`, `command-line-interface`), `documentation`, and the inherited repository, homepage and license.
- **Per-crate README:** each gets a short README with a minimal example.
- **Docs:**
  - Each core `lib.rs` gets a crate-level doc with a runnable doctest: generate → cull → `render_chart` / `render_cells`.
  - Enable `#![warn(missing_docs)]` in the cores and document every public item, so CI's `-D warnings` keeps it enforced.
- **Check:** `cargo publish --dry-run -p <crate>` for each, in dependency order (market → render → terminal → ratatui), and `cargo package --list` to make sure no goldens or media get packaged.
- **Release docs:**
  - Update the README "Limitations and status" section and add a "Use it as a library" section (plain render, cell grid, ratatui widget).
  - Update CHANGELOG under a new minor version.
  - Update CLAUDE.md for the new names, crate, `render_cells`, the index and `Timeline`.
  - Give the user the exact publish commands. Do not run them.

## Verification (end to end)

1. After every step run `cargo test` (goldens byte-identical, with no `FINCHART_BLESS`), clippy and fmt. Also run `cargo test -p finchart-web` and `./web/build.sh` (WASM still builds with the index and `Timeline`).
2. **Precision:** run `finchart replay web/scenarios/large_buy_sweep.txt --tick 0.00001 --at 1:28` (`replay` already takes `--tick`). The gutter, status line and ladder all show 5 decimals, and the frame is still the terminal's size. Without `--tick`, the output is identical to before.
3. **Speed:** `finchart bench`. The zoomed-out 1M render is in the same order of magnitude as the 200-candle render, and the seek-back row is far below a full refold. Record both before and after the change in the commit message and README.
4. **Embedding:** `cargo run -p finchart-ratatui --example basic`. The chart draws inside a bordered ratatui block, resizes, and pans.
5. **Interactive:** `finchart replay web/scenarios/large_buy_sweep.txt`. Repeated `←` and `↓` seeks respond instantly, and the frames match the pre-change ones at the same timestamps (golden replay tests cover this too).
6. **Dependencies:** `cargo tree -p market-core -p render-core -p backend-terminal` shows no external dependencies.
7. **Publishing:** `cargo publish --dry-run` succeeds for all four library crates.
