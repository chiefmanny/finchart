# Changelog

All notable changes to finchart are recorded here. The project follows
[Semantic Versioning](https://semver.org/); while it is at 0.x, minor versions
may change the library API and command-line flags.

## [Unreleased]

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
