# finchart-render

Backend-agnostic chart geometry for
[finchart](https://github.com/chiefmanny/finchart): which candles are visible,
how they fit the screen, and where a price or candle lands on it. No
dependencies beyond [`finchart-market`](https://crates.io/crates/finchart-market).

- **`Viewport`**: an index window with pure, clamped pan, zoom and tail.
- **`cull`**: a zero-copy view of the visible columns.
- **`aggregate`**: display-resolution level of detail. More candles than columns
  become OHLC bars that keep the true open, high, low, close and volume. Long
  buckets read the series' block index, so a zoomed-out frame costs about the
  same at a million candles as at ten thousand.
- **`PriceScale` / `TimeScale`**: value ↔ row/column mapping.

```rust
use finchart_market::{generate, GenConfig};
use finchart_render::{aggregate, cull, Viewport};

let series = generate(&GenConfig {
    seed: 1, count: 100_000, start_ts: 1_700_000_000, interval_secs: 60,
    start_price: 100.0, volatility: 0.02, drift: 0.0,
});
let view = cull(&series, &Viewport::full(series.len()));
let bars = aggregate(&view, 40); // 100,000 candles → 40 bars
assert_eq!(bars.len(), 40);
```

Licensed under either of Apache-2.0 or MIT at your option.
