# finchart-ratatui

A [ratatui](https://ratatui.rs) widget for
[finchart](https://github.com/chiefmanny/finchart): candles or OHLC bars, volume,
order-flow delta, a Level 2 ladder and a liquidity heatmap in any area of a
ratatui app. Built on `ratatui-core`, as ratatui recommends for widget
libraries.

```rust,ignore
use finchart_ratatui::{ChartWidget, Theme};
use finchart_render::{cull, Viewport};
use finchart_terminal::ChartOptions;

terminal.draw(|frame| {
    let view = cull(&series, &viewport);
    let chart = ChartWidget::new(view)
        .options(ChartOptions::default().with_volume(true).with_delta(true))
        .theme(Theme::default());
    frame.render_widget(chart, frame.area());
})?;
```

`ChartWidget::layout(area)` returns the plot geometry in buffer coordinates for
mouse hit-testing and crosshairs. Run the demo with
`cargo run -p finchart-ratatui --example basic` from the repository.

Licensed under either of Apache-2.0 or MIT at your option.
