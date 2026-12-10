# finchart-market

Market data for [finchart](https://github.com/chiefmanny/finchart), a
terminal-first financial charting engine. No dependencies, no rendering.

- **`CandleSeries`**: columnar OHLCV plus aggressive buy and sell volume per
  candle, with a block index so summaries of long runs stay cheap.
- **`OrderBook`**: a Level 2 book keyed by integer price ticks.
- **`LiquidityHeatmap`**: a bounded per-side history of the book.
- **`MarketEvent` → `ChartState`**: one ingestion path. Trades fold into the
  forming candle, depth events into the book, heartbeats advance the clock. A
  line-based text format records and replays any source exactly.
- **`Timeline`**: a recording plus the state folded to a point in it, with
  checkpoints so seeking back is cheap.
- **`generate`, `events`, `scenario`**: seeded synthetic data.

```rust
use finchart_market::{parse_events, CandleSeries, ChartState};

let mut state = ChartState::from_history(CandleSeries::new(), 1, 0.01, Some(64), 32);
for event in parse_events("T 100 100.01 3 B\nT 101 100.00 4 S\nH 102\n") {
    state.apply(&event);
}
assert_eq!(state.series().len(), 3);
assert_eq!(state.cumulative_delta(), -1.0);
```

Draw it with [`finchart-render`](https://crates.io/crates/finchart-render) and
[`finchart-terminal`](https://crates.io/crates/finchart-terminal), or in a ratatui
app with [`finchart-ratatui`](https://crates.io/crates/finchart-ratatui).

Licensed under either of Apache-2.0 or MIT at your option.
