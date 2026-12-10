# Architecture

This is a guide for working on finchart's code. For the overview diagram and the
main design choices, read [How it works](README.md#how-it-works) in the README
first; this page builds on it. It covers what each crate owns, the rules the code
keeps, and where each kind of change goes.

## Crates and what they own

```text
market-core  ◄──  render-core  ◄──  backend-terminal      (std only)
     ▲                ▲                    ▲
     └────────────────┴────────────────────┴───  finchart                 (+ crossterm)
                                                  examples-matching-engine (+ crossterm, tonic, tokio)
                                                  finchart-web             (+ wasm-bindgen)
```

| Crate | Owns | Doesn't do |
|---|---|---|
| `crates/market-core` | Market data and its state: `MarketEvent`, `ChartState`, `CandleSeries` / `CandleBuilder`, `OrderBook`, `LiquidityHeatmap`, the event text format, seeded generators (`synth`) and scripted scenarios | Know about screens, viewports or rendering |
| `crates/render-core` | Turning a series into something drawable: `Viewport` (index range, pan/zoom/tail), `cull` → `CulledView` (borrowed column slices), `aggregate` → LOD `Bar`s, price/time scales | Draw characters |
| `crates/backend-terminal` | `render_chart(&CulledView, &ChartOptions) -> String`, `layout` (the same geometry for mouse mapping), the HTML export, the UTC time formatter | I/O, clocks, terminal control |
| `finchart` | The CLI: argument parsing, raw-mode terminal, the interactive viewers, snapshots, golden tests | Charting logic that a library user would also need |
| `examples-matching-engine` | One real feed adapter: gRPC streams → `MarketEvent`s | Anything the core depends on |
| `finchart-web` | `WasmChart`, a `wasm-bindgen` wrapper that runs the same pipeline in a browser | Depend on the CLI or the adapter |

## Rules the code keeps

These hold everywhere. A change that breaks one needs a good reason and a
discussion first.

1. **One ingestion path.** Every source, whether synthetic, a recorded file or the
   gRPC adapter, produces `MarketEvent`s, and only `ChartState::apply` turns them
   into candles, book state and heatmap columns. No viewer mutates the
   `CandleBuilder`, `OrderBook` or `LiquidityHeatmap` directly.
2. **Determinism.** Same inputs, same bytes. Generators take a seed; the renderer
   takes no clock; replaying a recorded file into a fresh `ChartState` gives a
   state equal (`PartialEq`) to the original. The golden tests depend on this.
3. **A pure renderer.** `render_chart` takes data and options and returns a
   `String`. Width × height are exact: optional panels (depth, delta, volume)
   take space from the plot, never add to the frame.
4. **Columnar, zero-copy reads.** `CandleSeries` stores one `Vec` per field.
   `cull` borrows slices; it never copies candles. The forming candle is just the
   last element, updated in place, so live and historical data take the same path.
5. **A time-linear axis.** Every candle interval has a candle (quiet ones are
   flat with zero volume), and anything with a timestamp (heatmap columns, trade
   markers, annotations) is drawn under the bar whose interval contains it.
6. **Integer price keys.** The book and heatmap key levels by
   `round(price / tick_size)` as `i64`, never by `f64`.
7. **Zero dependencies in the three core crates.** Third-party crates live only
   in the binaries and the WASM wrapper (see the table above). `cargo tree -p
   finchart-market` should list nothing but the workspace.

## Where changes go

**A new data source** (a file format, an exchange, a simulator). Write a function
or iterator that yields `MarketEvent`s and fold them with `ChartState::apply` (or
`replay_events` for a slice). `finchart_market::synth::events` and
`examples-matching-engine/src/translate.rs` are the two existing examples. Keep
the translation pure and unit-tested, and keep the source's own dependencies out
of the core crates. A source with heavy dependencies belongs in its own binary,
like the gRPC adapter. If the source has no notion of "end of interval", emit
`Heartbeat`s: they advance the candle clock and record heatmap columns.

**A new kind of market data** (something `MarketEvent` can't express). Add a
variant to `MarketEvent` in `market-core/src/event.rs`, give it a line in the
text format (`serialize_event` / `parse_event`, with a round-trip test), and
handle it in `ChartState::apply`. Recorded files must keep parsing.

**A new layer or panel in the chart.** Add an `Option<…>` (or an empty-by-default
`Vec`) to `ChartOptions` in `backend-terminal/src/render.rs`, so existing callers
are unchanged, and a `draw_…` function called from `render_chart`. Order matters:
heatmap, then trade markers, then the bars, then annotations, panels, status line
and time axis. Anything with a timestamp should place itself with `BarSpans`, the
same timestamp→bar mapping the other layers use. If it changes the geometry, put
that in `Geometry` so `layout` (used for mouse and crosshair mapping) agrees with
what is drawn. Add golden coverage through a snapshot or scenario.

**A new bar style.** Add a `Style` variant and a `draw_…_bar` alongside
`draw_ohlc_bar` / `draw_candle_bar`. Encode direction in the glyph, not only in
color, so plain output still reads.

**A new CLI command or flag.** Parsing is hand-written and pure in
`finchart/src/cli.rs` (`Command`, with unit tests); dispatch is in
`finchart/src/main.rs`; update the help text in the same file as the parser.
Viewers share `term::Screen` (raw mode, alternate screen, in-place repaint),
`frame::render` (the standard ChartState frame), `nav::Navigator` (follow or hold
the latest candle) and `pointer::Pointer` (crosshair and mouse). Keep the logic
in terminal-free types like `player::Player` so it can be tested without a
terminal.

**The browser demo.** `finchart-web/src/lib.rs` wraps the pipeline for
JavaScript; `web/main.js` is the player. The WASM crate duplicates the small frame
assembly from `finchart/src/frame.rs` on purpose, so it never depends on the CLI.

## How it is tested

- **Unit tests** sit next to the code in every crate and cover the logic:
  folding, the book, LOD, scales, parsing, the player's clock.
- **Golden files** (`finchart/src/golden.rs`, fixtures in
  `finchart/tests/golden/`) compare every deterministic frame byte for byte. See
  [CONTRIBUTING.md](CONTRIBUTING.md#how-we-work) for re-blessing them.
- **Snapshots** (`finchart snapshot chart|live`, `finchart scenario`) write the
  same frames to disk with metrics, for looking at by eye.
  [`docs/verification.md`](docs/verification.md) has the checklists for what each
  frame should show.

## Design history

Each milestone was planned in writing before it was built. The plans in
[`docs/`](docs/) record why things are the way they are; they describe the code
as it was planned at the time, and this page and the README describe it as it is
now.

| Milestone | Plan |
|---|---|
| MVP: synthetic OHLCV, culling, terminal rendering, benchmarks | [`mvp.md`](docs/mvp.md), [`mvp-implementation-plan.md`](docs/mvp-implementation-plan.md) |
| Terminal renderer V2: styles, LOD, laid-out chart, viewer | [`terminal-renderer-v2-plan.md`](docs/terminal-renderer-v2-plan.md) |
| Live replay: incremental candle building | [`live-replay-plan.md`](docs/live-replay-plan.md) |
| Order flow: buy/sell volume, delta, CVD | [`order-flow-v1-plan.md`](docs/order-flow-v1-plan.md) |
| Level 2 depth | [`depth-v1-plan.md`](docs/depth-v1-plan.md) |
| Liquidity heatmap, then side-aware scenarios and trade markers | [`heatmap-v1-plan.md`](docs/heatmap-v1-plan.md), [`heatmap-v1.1-plan.md`](docs/heatmap-v1.1-plan.md) |
| Feed boundary: `MarketEvent`, `ChartState`, record/replay | [`feed-adapter-v1-plan.md`](docs/feed-adapter-v1-plan.md) |
| Matching-engine gRPC adapter | [`matching-engine-adapter-v1-plan.md`](docs/matching-engine-adapter-v1-plan.md), [`future-integrations.md`](docs/future-integrations.md) |
| WebAssembly showcase | [`web-showcase-v1-plan.md`](docs/web-showcase-v1-plan.md) |

[`docs/research.md`](docs/research.md) surveys existing charting engines and
sets out the long-term direction.
