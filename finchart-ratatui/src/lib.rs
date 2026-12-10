//! A [ratatui](https://ratatui.rs) widget for
//! [finchart](https://github.com/chiefmanny/finchart).
//!
//! [`ChartWidget`] renders a finchart frame (candles or OHLC bars, volume, order
//! flow delta, a Level 2 ladder, a liquidity heatmap) into any [`Rect`] of a
//! ratatui [`Buffer`]. It is [`finchart_terminal::render_cells`] copied cell by
//! cell, with each cell's color role mapped through a [`Theme`].
//!
//! ```
//! use finchart_market::{generate, GenConfig};
//! use finchart_ratatui::ChartWidget;
//! use finchart_render::{cull, Viewport};
//! use finchart_terminal::ChartOptions;
//! use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
//!
//! let series = generate(&GenConfig {
//!     seed: 1,
//!     count: 1_000,
//!     start_ts: 1_700_000_000,
//!     interval_secs: 60,
//!     start_price: 100.0,
//!     volatility: 0.02,
//!     drift: 0.0,
//! });
//! let view = cull(&series, &Viewport::tail(series.len(), 200));
//! let area = Rect::new(0, 0, 80, 20);
//! let mut buf = Buffer::empty(area);
//! // In an app: frame.render_widget(ChartWidget::new(view).options(…), area);
//! ChartWidget::new(view)
//!     .options(ChartOptions::default().with_volume(true))
//!     .render(area, &mut buf);
//! ```

#![warn(missing_docs)]

use finchart_render::CulledView;
use finchart_terminal::{render_cells, CellColor, ChartOptions, Layout};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use ratatui_core::style::Color;
use ratatui_core::widgets::Widget;

/// Maps finchart's color roles to ratatui colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Up bars, buying, bid liquidity.
    pub up: Color,
    /// Down bars, selling, ask liquidity.
    pub down: Color,
    /// Annotations.
    pub note: Color,
    /// Everything else (labels, axes, gutter).
    pub default: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            up: Color::Green,
            down: Color::Red,
            note: Color::Yellow,
            default: Color::Reset,
        }
    }
}

impl Theme {
    /// The ratatui color for a cell's color role.
    pub fn fg(&self, color: CellColor) -> Color {
        match color {
            CellColor::Up => self.up,
            CellColor::Down => self.down,
            CellColor::Note => self.note,
            _ => self.default,
        }
    }
}

/// A finchart frame as a ratatui widget.
///
/// `opts.width`/`opts.height` are ignored: the chart fills the area it is
/// rendered into. `opts.color` is ignored too; the [`Theme`] colors it.
#[derive(Debug, Clone)]
pub struct ChartWidget<'a> {
    view: CulledView<'a>,
    opts: ChartOptions,
    theme: Theme,
}

impl<'a> ChartWidget<'a> {
    /// A chart of `view` with default options and theme.
    pub fn new(view: CulledView<'a>) -> Self {
        Self {
            view,
            opts: ChartOptions::default(),
            theme: Theme::default(),
        }
    }

    /// Chart options (panels, style, overlays, crosshair, price decimals).
    pub fn options(mut self, opts: ChartOptions) -> Self {
        self.opts = opts;
        self
    }

    /// Colors for each cell role.
    pub fn theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Where the chart puts its plot and bars when rendered into `area`, in
    /// buffer (screen) coordinates, for mouse hit-testing and crosshairs. `None`
    /// when the area is too small for a plot.
    pub fn layout(&self, area: Rect) -> Option<Layout> {
        let mut l = finchart_terminal::layout(&self.view, &self.sized(area))?;
        let (x, y) = (area.x as usize, area.y as usize);
        l.plot_left += x;
        l.plot_top += y;
        for c in &mut l.bar_centers {
            *c += x;
        }
        Some(l)
    }

    fn sized(&self, area: Rect) -> ChartOptions {
        let mut opts = self.opts.clone();
        opts.width = area.width as usize;
        opts.height = area.height as usize;
        opts
    }
}

impl Widget for ChartWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        (&self).render(area, buf);
    }
}

impl Widget for &ChartWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let grid = render_cells(&self.view, &self.sized(area));
        for r in 0..grid.rows() {
            for (c, cell) in grid.row(r).enumerate() {
                let pos = (area.x + c as u16, area.y + r as u16);
                if let Some(out) = buf.cell_mut(pos) {
                    out.set_char(cell.ch).set_fg(self.theme.fg(cell.color));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finchart_market::{generate, CandleSeries, GenConfig};
    use finchart_render::{cull, Viewport};
    use finchart_terminal::{layout, Crosshair, DepthPanel, Style};

    fn series() -> CandleSeries {
        generate(&GenConfig {
            seed: 3,
            count: 300,
            start_ts: 1_600_000_000,
            interval_secs: 60,
            start_price: 100.0,
            volatility: 0.02,
            drift: 0.0003,
        })
    }

    fn opts() -> ChartOptions {
        ChartOptions::new(0, 0)
            .with_style(Style::Candles)
            .with_volume(true)
            .with_delta(true)
            .with_depth(Some(DepthPanel {
                bids: vec![(99.0, 2.0)],
                asks: vec![(101.0, 3.0)],
                spread: Some(2.0),
            }))
            .with_title("t")
    }

    fn row_text(buf: &Buffer, area: Rect, r: u16) -> String {
        (0..area.width)
            .map(|c| buf[(area.x + c, area.y + r)].symbol().to_string())
            .collect()
    }

    #[test]
    fn renders_the_cell_grid_at_the_area_offset() {
        let s = series();
        let view = cull(&s, &Viewport::new(100, 300));
        let area = Rect::new(3, 2, 120, 30);
        let mut buf = Buffer::empty(Rect::new(0, 0, 130, 35));
        ChartWidget::new(view)
            .options(opts())
            .render(area, &mut buf);

        let mut sized = opts();
        sized.width = 120;
        sized.height = 30;
        let grid = render_cells(&view, &sized);
        for r in 0..30u16 {
            let want: String = grid.row(r as usize).map(|c| c.ch).collect();
            assert_eq!(row_text(&buf, area, r), want, "row {r}");
        }
        // Outside the area is untouched.
        assert_eq!(buf[(0, 0)].symbol(), " ");
        assert_eq!(buf[(129, 34)].symbol(), " ");
    }

    #[test]
    fn cells_carry_the_theme_colors() {
        let s = series();
        let view = cull(&s, &Viewport::new(100, 300));
        let area = Rect::new(0, 0, 100, 24);
        let mut buf = Buffer::empty(area);
        let theme = Theme {
            up: Color::Cyan,
            down: Color::Magenta,
            ..Theme::default()
        };
        ChartWidget::new(view)
            .options(opts())
            .theme(theme)
            .render(area, &mut buf);

        let mut sized = opts();
        sized.width = 100;
        sized.height = 24;
        let grid = render_cells(&view, &sized);
        let (mut ups, mut downs) = (0, 0);
        for r in 0..24 {
            for (c, cell) in grid.row(r).enumerate() {
                let fg = buf[(c as u16, r as u16)].fg;
                assert_eq!(fg, theme.fg(cell.color), "({c}, {r})");
                ups += (cell.color == CellColor::Up) as usize;
                downs += (cell.color == CellColor::Down) as usize;
            }
        }
        assert!(ups > 0 && downs > 0, "both directions drawn");
    }

    #[test]
    fn layout_is_offset_to_the_area() {
        let s = series();
        let view = cull(&s, &Viewport::new(100, 300));
        let area = Rect::new(5, 4, 100, 24);
        let w = ChartWidget::new(view).options(opts());
        let got = w.layout(area).unwrap();
        let mut sized = opts();
        sized.width = 100;
        sized.height = 24;
        let local = layout(&view, &sized).unwrap();
        assert_eq!(got.plot_left, local.plot_left + 5);
        assert_eq!(got.plot_top, local.plot_top + 4);
        assert_eq!(got.bar_centers[0], local.bar_centers[0] + 5);
        assert_eq!(
            got.price_at(local.plot_top + 4),
            local.price_at(local.plot_top)
        );
    }

    #[test]
    fn a_crosshair_in_options_is_drawn() {
        let s = series();
        let view = cull(&s, &Viewport::new(100, 300));
        let area = Rect::new(0, 0, 100, 24);
        let mut buf = Buffer::empty(area);
        let o = opts().with_crosshair(Some(Crosshair {
            col: 50,
            row: Some(6),
        }));
        ChartWidget::new(view).options(o).render(area, &mut buf);
        assert!(
            row_text(&buf, area, 0).contains(" O "),
            "readout replaces the title"
        );
    }

    #[test]
    fn an_empty_area_draws_nothing() {
        let s = series();
        let view = cull(&s, &Viewport::new(100, 300));
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 10));
        ChartWidget::new(view).render(Rect::new(2, 2, 0, 0), &mut buf);
        assert_eq!(buf, Buffer::empty(Rect::new(0, 0, 10, 10)));
    }
}

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
