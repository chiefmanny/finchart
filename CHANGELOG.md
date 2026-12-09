# Changelog

All notable changes to finchart are recorded here. The project follows
[Semantic Versioning](https://semver.org/); while it is at 0.x, minor versions
may change the library API and command-line flags.

## [Unreleased]

### Added

- **Library crates ready for crates.io** (not yet published): `finchart-market`,
  `finchart-render`, `finchart-terminal` and the new `finchart-ratatui`, each with
  metadata, a README and documented, doctested public items.
- **`finchart-ratatui`**: `ChartWidget`, the chart as a ratatui widget with a
  `Theme`, plus `examples/basic.rs`.
- **`render_cells`**: the frame as a public `CellGrid` of glyphs and semantic
  colors (`CellColor::Up/Down/Note/Default`) for hosts that draw cells themselves.
- **Configurable price precision**: `ChartOptions.price_decimals` and
  `decimals_for_tick`. `finchart replay --tick 0.00001`, the live view, the web
  demo and the gRPC adapter print prices to the tick's precision.
- **Range index**: `CandleSeries::range_summary` and `index_bytes`. A zoomed-out
  frame costs about the same at 1,000,000 candles as at 10,000 (12.8 µs vs
  1,833 µs scanned), and `finchart bench` shows both.
- **Seek checkpoints**: `market_core`'s new `Timeline` and
  `ChartState::checkpoint`/`restore`. Seeking back in `finchart replay` and the web
  demo restores a checkpoint instead of refolding the session (1,000,000 events:
  0.24 ms vs 21.8 ms); `finchart bench` prints the comparison.
- `ChartOptions::new(w, h)` and `with_*` builders; `ScenarioKind::ALL`, `name` and
  `from_name`; `OrderBook::tick_size` and `ChartState::tick_size`;
  `CandleSeries::truncate`; `metrics.json` gains `index_bytes`.

- `finchart record --trades N --drift D`: record a longer stretch of the synthetic
  feed, and choose its trend (`--drift 0` for a market without one). The defaults
  are unchanged.

### Changed

- **Breaking (library):** the crates are renamed `finchart-market`,
  `finchart-render` and `finchart-terminal` (import them as `finchart_market`, …).
  `ChartOptions`, `Style`, `ColorMode`, `MarketEvent`, `ApplyResult` and
  `ScenarioKind` are `#[non_exhaustive]`: build options with `ChartOptions::new`
  and the `with_*` methods. `CulledView` has a new `source` field (set by `cull`).
  `CellColor` is public with semantic names. Terminal output is unchanged.

- The browser demo now looks like the README recordings:
  - Each candle gets its own bar. The window used to be fixed at 60 candles, which
    merged pairs of candles into one bar at the page's usual width.
  - The colors are the GitHub Dark theme the recordings use.
  - Each example plays the stretch where something happens, starting with history
    on screen.
  - The status line shows the speed and position instead of bid/ask/spread, so
    the heatmap legend is no longer cut off.
  - A Heatmap button (and the `m` key) turns the heatmap on and off.
- The demo's examples are the large buy sweep, the liquidity crisis and a new
  80-candle synthetic market. The quiet "Normal market" and 13-candle "Baseline"
  recordings are no longer on the page.

- The browser demo opens on the large-buy-sweep recording (three minutes of a
  matching engine absorbing a 10,000-share buy) instead of the short synthetic
  baseline, which is still in the scenario list.

### Fixed

- The browser demo played a recording in about a second and then wiped the chart
  and started again. It moved a fixed number of events per animation frame, so
  its pace depended on the display's refresh rate (twice as fast at 120 Hz) and
  on how dense the events were. It now plays on the recording's own clock, like
  `finchart replay`: speed is recorded seconds per second (0.25× to 64×), each
  scenario opens at a speed that suits it, the page shows the position in the
  recording, and the last frame stays up for three seconds before it loops.
  `WasmChart` gains `load`, `advance`, `restart`, `set_speed`, `position`,
  `duration` and `finished`.

## [0.1.0] - 2026-12-08

The first release: prebuilt `finchart` binaries for macOS and Linux.

### The `finchart` command

- `finchart live`: a live synthetic market. Ticks fold into the forming candle,
  with volume, order-flow delta and cumulative delta panels, and a Level 2 depth
  ladder.
- `finchart browse`: pan and zoom through 5,000 candles. Candles are aggregated
  to fit the screen, so nothing is overplotted.
- `finchart replay FILE`: an interactive player for recorded sessions, with
  play/pause, seeking, speed and pan/zoom. `--at M:SS` prints one frame, and
  `--follow` plays a file while it is still being written.
- A crosshair with a readout of the bar under it (time, OHLC, volume, delta,
  price, heatmap liquidity), plus mouse support: hover, wheel to zoom, drag to
  pan.
- `finchart scenario`: six scripted market-structure scenarios (walls, pulled
  walls, a sweep, a bid reload) rendered with the liquidity heatmap and trade
  markers.
- `finchart record`, `finchart snapshot` and `finchart bench`: record a
  synthetic event stream, export deterministic frames, and time the pipeline
  from 10k to 1M candles.

### The engine

- One ingestion path: every source produces `MarketEvent`s (trades, depth
  snapshots and updates, heartbeats) that `ChartState` folds into candles, an
  order book and a liquidity heatmap.
- A line-based event format, so a replay reproduces the recorded state exactly.
- A time-linear axis: quiet intervals become flat candles, and heatmap columns,
  trade markers and annotations sit under the bar that contains their time.
- A pure text renderer with OHLC-bar and candle styles, colored or plain output
  and HTML export.
- The three core crates use only the Rust standard library.

### Also included

- A gRPC adapter for an external matching engine (`examples-matching-engine`),
  built from source.
- The engine compiled to WebAssembly, with a browser demo at
  <https://chiefmanny.github.io/finchart/>.

[Unreleased]: https://github.com/chiefmanny/finchart/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/chiefmanny/finchart/releases/tag/v0.1.0
