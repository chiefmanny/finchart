//! `backend-terminal`: rasterizes a culled candle view into a text grid (with
//! optional ANSI color). Pure compute: [`render_chart`] returns a `String` to
//! print; [`render_cells`] returns the same frame as a [`CellGrid`] to place.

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
