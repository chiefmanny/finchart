# finchart-terminal

The terminal renderer for [finchart](https://github.com/chiefmanny/finchart):
candles or OHLC bars with a price gutter and time axis, volume and order-flow
delta panels, a Level 2 ladder, a liquidity heatmap, trade markers, annotations
and a crosshair readout. Pure and dependency-free.

- **`render_chart`** returns exactly `width × height` cells as a `String`, plain
  or ANSI, to print.
- **`render_cells`** returns the same frame as a `CellGrid` of glyphs and color
  roles (`Up`, `Down`, `Note`, `Default`) for hosts that place and theme cells
  themselves. [`finchart-ratatui`](https://crates.io/crates/finchart-ratatui)
  wraps it as a ratatui widget.
- **`layout`** gives the same geometry, for mapping a mouse position onto bars
  and prices.
- **`ChartOptions`** is built with `ChartOptions::new(w, h).with_*(…)`. Prices
  print with `price_decimals` (default 2; `decimals_for_tick(0.00001)` gives 5).

```rust
use finchart_market::{generate, GenConfig};
use finchart_render::{cull, Viewport};
use finchart_terminal::{render_chart, ChartOptions, ColorMode, Style};

let series = generate(&GenConfig {
    seed: 7, count: 500, start_ts: 1_700_000_000, interval_secs: 60,
    start_price: 1.0835, volatility: 0.001, drift: 0.0,
});
let view = cull(&series, &Viewport::tail(series.len(), 120));
let opts = ChartOptions::new(100, 24)
    .with_color(ColorMode::Ansi)
    .with_style(Style::Candles)
    .with_volume(true)
    .with_price_decimals(5);
println!("{}", render_chart(&view, &opts));
```

Licensed under either of Apache-2.0 or MIT at your option.
