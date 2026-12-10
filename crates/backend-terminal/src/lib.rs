//! The terminal renderer for [finchart](https://github.com/chiefmanny/finchart):
//! a candle or OHLC chart with a price gutter, time axis, volume and order-flow
//! delta panels, a Level 2 ladder, a liquidity heatmap, trade markers,
//! annotations and a crosshair readout. Pure compute: [`render_chart`] returns
//! exactly `width × height` cells as a `String` (plain or ANSI) to print;
//! [`render_cells`] returns the same frame as a [`CellGrid`] of glyphs and color
//! roles for hosts that place and theme cells themselves (see the
//! `finchart-ratatui` crate for a ratatui widget). [`layout`] gives the same
//! geometry for mapping a mouse position onto bars and prices.
//!
//! ```
//! use finchart_market::{generate, GenConfig};
//! use finchart_render::{cull, Viewport};
//! use finchart_terminal::{render_chart, ChartOptions, Style};
//!
//! let series = generate(&GenConfig {
//!     seed: 7,
//!     count: 500,
//!     start_ts: 1_700_000_000,
//!     interval_secs: 60,
//!     start_price: 1.0835,
//!     volatility: 0.001,
//!     drift: 0.0,
//! });
//! let view = cull(&series, &Viewport::tail(series.len(), 120));
//! let opts = ChartOptions::new(100, 24)
//!     .with_style(Style::Candles)
//!     .with_volume(true)
//!     .with_price_decimals(5) // or finchart_terminal::decimals_for_tick(0.00001)
//!     .with_title("EURUSD · 1m");
//! let frame = render_chart(&view, &opts);
//! assert_eq!(frame.lines().count(), 24);
//! assert!(frame.lines().all(|l| l.chars().count() == 100));
//! println!("{frame}");
//! ```

#![warn(missing_docs)]

pub mod html;

mod grid;
mod render;
mod timefmt;

pub use grid::{Cell, CellColor, CellGrid};
pub use render::{
    decimals_for_tick, layout, render_cells, render_chart, rendered_bar_count, Annotation,
    ChartOptions, ColorMode, Crosshair, DepthPanel, HeatmapColumn, HeatmapView, Layout, Style,
    TradeMarker, TradeMarkers,
};

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
