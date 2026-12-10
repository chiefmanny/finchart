//! The standard finchart frame for a [`ChartState`]: the price plot (with an
//! optional liquidity heatmap behind it), volume and order-flow delta panels, and
//! a Level 2 ladder on the right.

use finchart_market::{BookSide, ChartState};
use finchart_render::{cull, CulledView, Viewport};
use finchart_terminal::{
    decimals_for_tick, layout as chart_layout, render_chart, ChartOptions, ColorMode, Crosshair,
    DepthPanel, HeatmapView, Layout, Style,
};

/// Levels shown per side in the depth ladder.
pub const DEPTH_LEVELS: usize = 6;

/// Size, color and layers of one frame.
pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    pub color: ColorMode,
    pub heatmap: bool,
    pub crosshair: Option<Crosshair>,
    pub title: &'a str,
}

/// Render `state` over `viewport` (clamped to the series).
pub fn render(state: &ChartState, viewport: &Viewport, frame: &Frame) -> String {
    let series = state.series();
    let view = cull(series, &viewport.clamp(series.len()));
    render_chart(&view, &options(state, &view, frame))
}

/// Where [`render`] puts the plot and each bar for the same inputs.
pub fn layout(state: &ChartState, viewport: &Viewport, frame: &Frame) -> Option<Layout> {
    let series = state.series();
    let view = cull(series, &viewport.clamp(series.len()));
    chart_layout(&view, &options(state, &view, frame))
}

fn options(state: &ChartState, view: &CulledView, frame: &Frame) -> ChartOptions {
    let (lo, hi) = view.price_extent().unwrap_or((0.0, 1.0));
    let heatmap = state
        .heatmap()
        .filter(|_| frame.heatmap)
        .map(|h| HeatmapView::from_heatmap(h, lo, hi));

    let to_tuples = |side| {
        state
            .book()
            .top_n(side, DEPTH_LEVELS)
            .into_iter()
            .map(|l| (l.price, l.size))
            .collect()
    };
    let depth = DepthPanel {
        bids: to_tuples(BookSide::Bid),
        asks: to_tuples(BookSide::Ask),
        spread: state.spread(),
    };

    ChartOptions::new(frame.width, frame.height)
        .with_color(frame.color)
        .with_style(Style::OhlcBars)
        .with_volume(true)
        .with_delta(true)
        .with_depth(Some(depth))
        .with_heatmap(heatmap)
        .with_crosshair(frame.crosshair)
        .with_title(frame.title)
        .with_price_decimals(decimals_for_tick(state.tick_size()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finchart_market::{Candle, CandleSeries};

    fn decimals_of(label: &str) -> usize {
        label.split('.').nth(1).map_or(0, str::len)
    }

    fn state_with_tick(tick: f64) -> ChartState {
        let mut s = CandleSeries::new();
        for i in 0..10 {
            let p = 1.08 + i as f64 * 0.0001;
            s.push(Candle {
                ts: i * 60,
                open: p,
                high: p + 0.00003,
                low: p - 0.00003,
                close: p + 0.00001,
                volume: 1.0,
            });
        }
        ChartState::from_history(s, 60, tick, None, 8)
    }

    fn top_gutter_label(state: &ChartState) -> String {
        let frame = Frame {
            width: 100,
            height: 20,
            color: ColorMode::Plain,
            heatmap: false,
            crosshair: None,
            title: "t",
        };
        let out = render(state, &Viewport::full(state.series().len()), &frame);
        let line = out.lines().nth(1).unwrap().to_string();
        line.split_whitespace().next().unwrap().to_string()
    }

    #[test]
    fn prices_use_the_states_tick_size() {
        assert_eq!(decimals_of(&top_gutter_label(&state_with_tick(0.00001))), 5);
        assert_eq!(decimals_of(&top_gutter_label(&state_with_tick(0.01))), 2);
    }
}
