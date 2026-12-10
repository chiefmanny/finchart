# finchart

[![CI](https://github.com/chiefmanny/finchart/actions/workflows/ci.yml/badge.svg)](https://github.com/chiefmanny/finchart/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

A terminal-first financial charting engine in Rust. Live candles, order flow,
Level 2 depth and a liquidity heatmap, rendered as plain text that runs in any
terminal and over SSH.

**[Try it in your browser →](https://chiefmanny.github.io/finchart/)** The same
engine compiled to WebAssembly, replaying recorded market sessions. Nothing to
install.

<p align="center">
  <img src="docs/media/live.gif" width="100%"
       alt="finchart's live terminal viewer: OHLC bars trending upward with the rightmost bar growing tick by tick, a volume panel, a delta panel of green and red bars around a baseline, and a six-level bid/ask depth ladder updating on the right. The status line shows the forming candle's OHLC, its delta and the session's cumulative delta.">
</p>
<p align="center"><sub>
  <code>finchart live</code>: ticks fold into the forming
  candle, the order-flow panels and the depth ladder in real time.
</sub></p>

<p align="center">
  <img src="docs/media/tui.gif" width="100%"
       alt="finchart's interactive terminal viewer zooming out from 200 candles to all 5,000 and back in. The status line counts candles and bars: '200 candles → 38 bars', then '5000 candles → 38 bars', showing the candles aggregated to fit the screen.">
</p>
<p align="center"><sub>
  <code>finchart browse</code>: zoom from 200 candles to all
  5,000 and back. The bar count stays at what the screen can hold.
</sub></p>

## Why This Exists

Most charting libraries optimize for one lane:

- Generic dashboard charts.
- Basic candlestick charts.
- Commercial trading terminals.
- Scientific high-performance rendering.
- Simple terminal plots.

This project aims at the gap between them: an open, developer-facing,
high-performance financial charting engine that treats order-flow and terminal
workflows as first-class features instead of plugins or afterthoughts.

In practice that means the terminal is the primary backend, not an export path.
The engine is built around market data rather than around a renderer. Trades
carry their aggressor side, so delta and cumulative delta come for free. The
order book is part of the chart. Every frame is a pure function of the data, so
the same output can be tested, diffed, sent over SSH, or compiled to WebAssembly.
I built it to watch my C++ matching engine work. The point there is not the bars
but what they summarize: who was aggressive, where size was resting, and how the
book reacted.

- [In the terminal](#in-the-terminal) · [Quick start](#quick-start) ·
  [How it works](#how-it-works) · [Performance](#performance) ·
  [Limitations](#limitations-and-status) · [Roadmap](#roadmap) ·
  [Layout](#repository-layout) · [License](#license)

## In the terminal

Everything is one binary, `finchart` (install it with `cargo install --path
finchart`; see [Quick start](#quick-start)). `finchart help` lists the commands and
`finchart help <command>` their options. Every view below is a real run, recorded
with [VHS](https://github.com/charmbracelet/vhs) from scripts in `docs/media/` (see
[Re-recording the demos](#re-recording-the-demos)).

### Live candle building — `finchart live`

```bash
finchart live            # c crosshair · h/l k/j pan & zoom · f follow · q quits; --fps N sets the pace
```

A seeded synthetic tick stream (`seed = 42`, so the data is identical every run)
feeds the chart. Each tick mutates the **forming candle** in place; at an interval boundary
it rolls over to a new one. Under the price plot are a volume panel and a
**delta panel**: aggressive buy minus sell volume per bar, green above the
baseline and red below. The status line tracks the forming candle's OHLC, its
delta (`Δ`), the session's cumulative delta (`CVD`), and best bid/ask and spread.
On a wide enough terminal it also shows the last frame's update and render time in
microseconds. On the right is a six-level **Level 2 ladder**. You can pan back or
zoom while new candles keep arriving (`f` returns to the forming candle), and the
[crosshair](#reading-a-bar--the-crosshair) and mouse work here as they do in
`browse` and `replay`.

### Navigating history — `finchart browse`

```bash
finchart browse          # h/l or ←/→ pan · k/j or +/- zoom · c crosshair · r reset · q quit
```

A 5,000-candle deterministic series in a pan-and-zoom viewer. Watch the status
line: `5000 candles → 38 bars`. When the visible candles outnumber the screen
columns, finchart **aggregates** them into bars that keep the true open, high,
low, close and summed volume, instead of overplotting. Render cost therefore
follows the size of the terminal, not the size of the data.

### Replaying recorded sessions — `finchart replay`

```bash
finchart replay web/scenarios/large_buy_sweep.txt --start 0:56 --speed 4
```

An interactive player whose clock is the recording's own timestamps. `space`
pauses, `← →` seek 5 s, `↓ ↑` seek 30 s, `[ ]` change speed (0.25× to 64×),
`h l` and `k j` pan and zoom, `f` follows the newest candle, `m` toggles the
heatmap, `c` shows a [crosshair](#reading-a-bar--the-crosshair), and `?` lists
the keys. Seeking back rewinds to a checkpoint and replays forward from it, so
whatever second you land on shows exactly the chart state at that moment. With `--at 1:28`, or when
its output is piped, it prints that single frame instead. `--follow` plays a file
that is still being written; see [Live from a matching engine](#live-from-a-matching-engine).

<img src="docs/media/sweep.gif" width="100%"
     alt="Terminal replay of a matching-engine session: price flat at 500.00 under a band of red resting ask liquidity, then a single bar with an 11k volume spike, after which the bars climb to about 506 while the heatmap and the depth ladder re-form around the new price.">

**A sweep through a deep book.** For about seventy seconds the market trades
quietly at 500.00 with roughly 19,000 shares resting per side. Then one
participant buys 10,000 shares at once. The volume and delta panels spike on a
single bar, almost all of it buyer-initiated (10,312 of 10,722 shares). Partway
through, the recording rewinds ten seconds (`← ←`) and plays the sweep again. The
**heatmap** behind the bars, where red is resting asks and green is resting bids,
shows the ask band being consumed and the book re-forming higher within seconds.
The ladder recovers its depth; the price does not come back. Each bar is one
second, and every layer in a column describes that same second. A second with no
trades is a flat tick with no volume, not a gap.

```bash
finchart replay web/scenarios/liquidity_crisis.txt --start 2:11 --speed 4
```

<img src="docs/media/crisis.gif" width="100%"
     alt="Terminal replay of a matching-engine session: a two-sided book thins out, the ask side of the depth ladder shrinks to three levels and then disappears with the spread shown as a dash, while a burst of buy volume pushes the last candles up into the empty space.">

**A liquidity crisis.** The same kind of buying against a different book. Two
minutes of calm, then liquidity providers withdraw. The ask ladder thins from six
levels to three, the red shading fades out of the heatmap, and when buying
arrives it runs through the gap. By the end the ask side is empty (`spr —`) and
the last bars jump into the space where liquidity used to be. Put next to the
sweep, it shows that the depth of the book, not the size of the order, decides
how far price moves.

The three sessions in `web/scenarios/` (`normal_market`, `large_buy_sweep`,
`liquidity_crisis`) are three-minute runs of my separate C++ price-time-priority
matching engine (not included here). Every trade in them was matched among
simulated participants: market makers, noise traders, a layering "spoofer" and
large directional orders. They were captured through this repository's gRPC
adapter. They are simulations, not exchange data. Their candles are one second
and their tick 0.01, the replay defaults; files written by `finchart record`
carry their own interval and tick in a `#` header line.

### Reading a bar — the crosshair

```bash
finchart replay web/scenarios/large_buy_sweep.txt --start 1:12 --paused   # then c, and , . to step
```

<img src="docs/media/crosshair.gif" width="100%"
     alt="The paused sweep replay with a dashed crosshair rule. The status line becomes a readout: 09-22 19:06:48, open 499.99, high 500.54, low 499.99, close 500.23, volume 10.7k, delta +9.9k. Stepping back moves the rule across earlier seconds, including a quiet second whose readout shows zero volume.">

In `live`, `browse` and `replay`, `c` drops a crosshair on the newest bar and `,` / `.`
step it a bar at a time. The status line becomes a readout of the bar under it:
its time to the second, OHLC, volume and delta. Above, it lands on the sweep
(10.7k shares, +9.9k delta), then walks back through the quiet seconds before it,
which read out as flat bars with no volume.

The mouse works too: hovering moves the crosshair and adds a price rule, the
price under the pointer and, with the heatmap on, the average resting bid and ask
liquidity in that cell. The wheel zooms and dragging pans. `Esc` hides the
crosshair before it quits.

### Scriptable output

Every view is also available as plain text for files, diffs and CI. Frames are
byte-identical across runs for the same input:

```bash
finchart snapshot chart                     # static chart: plain, candles, ANSI, HTML + metrics.json (artifacts/tui)
finchart snapshot live                      # forming candle before / mid / after roll-over (artifacts/live)
finchart record artifacts/events.txt        # the seeded synthetic event stream, one event per line
finchart replay artifacts/events.txt --at 5:00 > frame.txt          # one plain-text frame of it
finchart replay web/scenarios/normal_market.txt | head -3           # piped: the final frame, plain
```

CI checks every one of these frames, plus replay frames of the recorded
sessions, byte for byte against committed golden files in `finchart/tests/golden/`,
so any visual change shows up as a failing test with the first differing line.

`finchart scenario <name>` renders scripted book structures (`ask-wall`,
`bid-wall`, `ask-wall-pulled`, `bid-wall-pulled`, `sweep`, `bid-reload`) to exercise
the heatmap and trade-marker layers. The price line in those frames is a
placeholder, not built from trades. `artifacts/` is gitignored.

### Live from a matching engine

```bash
cargo run --release -p examples-matching-engine -- --endpoint http://127.0.0.1:50051 --symbol AAPL \
  --interval-secs 1 --tick-size 0.01 --heatmap --record session.txt
```

This needs a running engine reachable over gRPC; the engine is a separate project.
The adapter is its own binary, so `finchart` never builds the gRPC stack. It
streams fills, polls Level 2 snapshots and draws the live chart, and `--record`
writes the session to a file that `finchart replay` plays back.
For unattended capture, `--headless --duration <secs>` records without drawing
the chart.

To watch the engine with the full player instead, record headless and follow the
file as it is written:

```bash
cargo run --release -p examples-matching-engine -- --endpoint http://127.0.0.1:50051 --symbol AAPL \
  --headless --record session.txt            # terminal 1: flushes each batch as it arrives
finchart replay session.txt --follow         # terminal 2
```

`--follow` works like `tail -f`: it reads each line as it is completed (a
half-written line waits for its newline) and stays on the newest event, shown as
`● live`. You can pause, seek back, or inspect a bar with the crosshair while
recording continues; playing again catches up to the live edge at the current
speed. If the file is truncated or replaced, the player reloads it.

## Quick start

**Install a prebuilt binary** (macOS and Linux, Intel or ARM):

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/chiefmanny/finchart/releases/latest/download/finchart-installer.sh | sh
finchart live                     # q to quit
finchart help                     # every command
```

The installer puts `finchart` in `~/.cargo/bin`. The archives and their checksums
are also on the [Releases](https://github.com/chiefmanny/finchart/releases) page.
The recorded sessions used in [Replaying recorded sessions](#replaying-recorded-sessions--finchart-replay)
live in the repository; to replay one without cloning it:

```bash
curl -LO https://raw.githubusercontent.com/chiefmanny/finchart/main/web/scenarios/large_buy_sweep.txt
finchart replay large_buy_sweep.txt --start 0:56 --speed 4
```

**Or build from source.** This needs Rust **1.96** or newer (`rustup update
stable`). No system packages are needed; the gRPC adapter's `protoc` is vendored.

```bash
git clone https://github.com/chiefmanny/finchart && cd finchart
cargo install --path finchart     # builds `finchart` into ~/.cargo/bin
cargo test                        # the whole workspace
```

To try it without installing, use `cargo run --release -p finchart -- live` (or any
other command). The views fill the terminal; 120×31 or larger is best.

## How it works

```text
 sources                     market-core                         render-core           backend-terminal
 ───────                     ───────────                         ───────────           ────────────────
 synth::events(seed) ─┐                                          Viewport (index      render_chart(view, opts)
 recorded .txt file  ─┼─► MarketEvent ─► ChartState::apply ─┐     range; pan/zoom/       → String
 gRPC adapter        ─┘                                     │     tail)                  · status line
                                  ┌─────────────────────────┤        │                   · price gutter + bars
                                  ▼                         ▼        ▼                   · heatmap layer
                        CandleBuilder            OrderBook        cull ─► CulledView       · volume / delta panels
                        · forming candle         (BTreeMap per     (zero-copy column      · depth ladder
                          = last element           side, integer    slices)               · UTC time axis
                        · buy/sell volume          price ticks)        │
                        · CVD                         │                ▼                 consumers:
                              │                       ▼             aggregate ─► Bars      crossterm viewers
                              ▼                  LiquidityHeatmap   (LOD: buckets          HTML export
                        CandleSeries             (bounded VecDeque  candles when they      WASM
                        (one Vec per field)       of bid/ask        exceed columns)
                                                  columns)
```

- **One ingestion path.** Every source produces neutral `MarketEvent`s (`Trade`,
  `DepthSnapshot`, `DepthUpdate`, `Heartbeat`), and a single `ChartState::apply`
  folds them into candles, the book and the heatmap.
- **Columnar storage.** `CandleSeries` keeps one `Vec` per field (`ts`, OHLC,
  `volume`, `buy_volume`, `sell_volume`). Culling a viewport borrows slices of
  those columns; nothing is copied.
- **Incremental updates.** The forming candle is simply the last element and is
  mutated in place. Rendering, aggregation and follow-latest need no special case
  for live data.
- **Exact price keys.** The book and heatmap key levels by integer tick
  (`round(price / tick_size)`), so repeated updates hit the same level and each
  side stays sorted. Prices remain `f64` at the API.
- **A time-linear axis.** Every candle interval gets a bar: a quiet interval
  becomes a flat, zero-volume candle, and each `Heartbeat` moves the clock forward
  even when nothing trades. Heatmap columns, trade markers and annotations carry
  timestamps and are drawn under the bar whose interval contains them, so every
  layer of a column describes the same slice of time.
- **Heartbeats set the heatmap cadence.** `MarketEvent::Heartbeat` records a
  heatmap column. The data source decides the sampling rate, and the book stays a
  faithful mirror of the feed.
- **Deterministic record/replay.** Events serialize to one text line each (`T`,
  `S`, `U`, `H`) using `f64`'s shortest round-trip formatting. Replaying a file
  into a fresh `ChartState` reproduces the original state exactly; tests assert
  this.
- **A pure renderer.** `render_chart(&view, &options) -> String` has no I/O, no
  clock and no terminal dependency. It also draws annotations: a labelled rule at
  a timestamp.
- **Dependencies stay at the edges.** `market-core`, `render-core` and
  `backend-terminal` use only `std`: the RNG, ANSI and HTML output, and the
  epoch→UTC formatter are hand-written. `crossterm` lives only in the `finchart`
  CLI and the gRPC adapter, `tonic`/`prost`/`tokio` only in the adapter, `wasm-bindgen` only
  in `finchart-web`.

Used as a library, the pipeline is a few calls:

```rust
use backend_terminal::{render_chart, ChartOptions};
use market_core::{parse_events, replay_events, CandleSeries, ChartState};
use render_core::{cull, Viewport};

let mut state = ChartState::from_history(CandleSeries::new(), 1, 0.01, Some(160), 64);
replay_events(&mut state, &parse_events(&std::fs::read_to_string("session.txt")?));

let series = state.series();
let view = cull(series, &Viewport::tail(series.len(), 60));
print!("{}", render_chart(&view, &ChartOptions { width: 120, height: 30, ..Default::default() }));
```

## Performance

`finchart bench` generates a series, culls a 200-candle
viewport and renders a 120×40 frame, averaging repeated runs. It then renders the
same frame zoomed all the way out, with every candle on screen, once through the
series' range index (**All**) and once as a plain scan (**Scan**). Measured on an
Apple M4; your numbers will differ, but the pattern should not.

| Candles in series | Generate | Cull | Render (200) | All | Scan | Memory (columns + index) |
|---:|---:|---:|---:|---:|---:|---:|
| 10,000 | 0.32 ms | 22 ns | 11.9 µs | 15.5 µs | 32.0 µs | 0.61 MiB + 6 KiB |
| 100,000 | 1.85 ms | 26 ns | 8.9 µs | 13.7 µs | 197 µs | 6.10 MiB + 62 KiB |
| 1,000,000 | 16.9 ms | 16 ns | 7.1 µs | 12.8 µs | 1,833 µs | 61.04 MiB + 620 KiB |

Culling sets two slice bounds, so it stays flat while the series grows 100×.
Rendering only touches what is on screen, including when everything is: when the
visible candles outnumber the screen columns they are merged into bars, and each
bar's high, low and volume come from a two-level block index (blocks of 64 and
4,096 candles) instead of a scan, so a zoomed-out frame costs about the same at a
million candles as at ten thousand. The index adds about 1% to memory and is kept
current as live candles form; the session's cumulative delta reads it too. A full
frame takes microseconds, well under one 60 Hz refresh (16.7 ms).

Seeking in a replay is cheap in both directions. Forward, the player folds on
from where it is; backward, it restores the nearest checkpoint (the book, the
heatmap window and the forming candle, but not the candle history, which only
grows) and folds forward from there. On a synthetic 1,000,000-event session,
seeking from the end back to the middle takes 0.24 ms (4,010 events re-applied)
against 21.8 ms refolding from the start, and checkpoints stay bounded at 128
however long the session is.

## Use it as a library

The engine is four crates, all pure Rust with no dependencies of their own
except the ratatui widget:

| Crate | What it gives you |
|---|---|
| `finchart-market` | `CandleSeries`, `OrderBook`, `LiquidityHeatmap`, the `MarketEvent` → `ChartState` feed boundary, the event text format, replay `Timeline`s, seeded data |
| `finchart-render` | `Viewport` (pan, zoom, tail), zero-copy `cull`, level-of-detail `aggregate`, price/time scales |
| `finchart-terminal` | `render_chart` (plain or ANSI `String`), `render_cells` (a `CellGrid` of glyphs and color roles), `layout` for mouse hit-testing |
| `finchart-ratatui` | `ChartWidget`, a ratatui widget with a `Theme` |

Feed your own data through `ChartState`, or build a `CandleSeries` directly, then
cull and render:

```rust
use finchart_market::{CandleSeries, ChartState, MarketEvent};
use finchart_render::{cull, Viewport};
use finchart_terminal::{decimals_for_tick, render_chart, ChartOptions, ColorMode};

let mut state = ChartState::from_history(CandleSeries::new(), 60, 0.00001, None, 0);
for event in my_feed() {          // your trades and book updates as MarketEvents
    state.apply(&event);
}
let view = cull(state.series(), &Viewport::tail(state.series().len(), 120));
let opts = ChartOptions::new(120, 30)
    .with_color(ColorMode::Ansi)
    .with_volume(true)
    .with_delta(true)
    .with_price_decimals(decimals_for_tick(state.tick_size())); // 5 for a 0.00001 tick
print!("{}", render_chart(&view, &opts));
```

In a ratatui app, render `finchart_ratatui::ChartWidget::new(view).options(opts)`
into any area instead (`cargo run -p finchart-ratatui --example basic` shows one
inside a bordered block). `render_cells` serves any other host that draws a grid
of characters. Each crate's README and docs have a runnable example.

## Also in the browser

The same renderer compiles to WebAssembly (`finchart-web`). A static page in
`web/` replays the recorded sessions in an [xterm.js](https://xtermjs.org/)
terminal, with play/pause, pan and zoom. It is the terminal output shown in a
browser, not a separate graphics backend. A build of it is live at
**[chiefmanny.github.io/finchart](https://chiefmanny.github.io/finchart/)**,
redeployed on every push to `main` that touches it.

To run it locally:

```bash
rustup target add wasm32-unknown-unknown && cargo install wasm-pack
./web/build.sh && python3 -m http.server --directory web   # http://localhost:8000
```

See [`web/README.md`](web/README.md) for details.

## Limitations and status

This is a personal engineering project at version 0.1. The `finchart` binary is
released (see [`CHANGELOG.md`](CHANGELOG.md)). The library crates are ready for
crates.io (see [Use it as a library](#use-it-as-a-library)) but not yet
published; while they are at 0.x, minor versions may change their API.

- **Text rendering only.** There is no Canvas or WebGPU backend.
- **Arrival-time bucketing.** The engine's fill messages carry no timestamp, so
  the live adapter stamps events on receipt. Live candles therefore depend on
  arrival timing. Replays are deterministic.
- **Placeholder candles in scripted scenarios.** See
  [Scriptable output](#scriptable-output).
- **Not yet built:** footprint charts and exchange feeds are on the
  [Roadmap](#roadmap); indicators, drawing tools and persistence are not planned.

## Roadmap

Planned work, roughly in order. None of it is built yet, and none of it has a
date.

**Next**

- **Footprint chart.** Buy and sell volume at each price inside each candle, the
  classic order-flow view, built from the trades finchart already ingests. It
  needs per-candle volume-at-price storage and a new render style.
- **Labelled moments in replay.** Marks such as `--mark 1:11="10,000-share buy"`,
  or a marks file kept next to a recording, drawn with the annotation layer the
  renderer already has, so a session explains itself as it plays.

**After that**

- **Braille rendering.** Braille characters hold a 2×4 grid of dots, giving price
  lines four times the vertical resolution of one row per character.
- **Repainting only changed cells.** Send just the cells that differ from the
  last frame instead of the whole screen, with bytes per frame as a new
  benchmark, for lighter sessions over SSH.

**Exploring**

- A graphical (Canvas or WebGPU) backend driven by the same core, and live
  exchange WebSocket feeds as further `MarketEvent` sources. Both need their own
  design first.

## Repository layout

```text
crates/market-core/        finchart-market: MarketEvent, ChartState, Timeline, CandleSeries
                           (+ range index), OrderBook, LiquidityHeatmap, generators, scenarios
crates/render-core/        finchart-render: Viewport, cull → CulledView, aggregate (LOD), scales
crates/backend-terminal/   finchart-terminal: render_chart / render_cells, annotations, HTML export
finchart-ratatui/          finchart-ratatui: ChartWidget for ratatui (+ examples/basic.rs)
finchart/                  the `finchart` CLI: live, browse, replay, bench, snapshot, scenario, record
examples-matching-engine/  gRPC adapter (own binary): engine streams → MarketEvent (+ vendored proto)
finchart-web/              wasm-bindgen wrapper (WasmChart)
web/                       browser player + recorded sessions in web/scenarios/
docs/                      design notes per milestone; docs/media/ holds the demo tapes
```

[`ARCHITECTURE.md`](ARCHITECTURE.md) explains what each crate owns, the rules the
code keeps and where each kind of change goes; it also indexes the design notes
written for each milestone in [`docs/`](docs/).
[`docs/verification.md`](docs/verification.md) describes the snapshot workflow,
and [`docs/research.md`](docs/research.md) surveys existing charting engines.

### Re-recording the demos

```bash
brew install vhs            # or see https://github.com/charmbracelet/vhs; also needs ffmpeg
docs/media/render.sh        # all five, or one of: live tui sweep crisis crosshair
```

Each `docs/media/<name>.tape` is the script for one recording. `render.sh` builds
the binaries, runs the tape, and re-encodes the output to a 10 fps, 64-color GIF
plus a static PNG still (`docs/media/*.png`) for places that can't play GIFs.

## Contributing

Issues and pull requests are welcome. [`CONTRIBUTING.md`](CONTRIBUTING.md) covers
setup, the checks CI runs, golden files and the dependency rules; for anything
larger than a fix, please open an issue first.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
