//! A minimal ratatui app embedding a finchart chart inside a bordered block.
//!
//! ```text
//! cargo run -p finchart-ratatui --example basic
//! ```
//!
//! `h`/`l` (or ←/→) pan, `k`/`j` (or +/-) zoom, `c` toggles candles/OHLC,
//! `q` quits.

use std::io;

use finchart_market::{generate, GenConfig};
use finchart_ratatui::ChartWidget;
use finchart_render::{cull, Viewport};
use finchart_terminal::{ChartOptions, Style};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::widgets::{Block, Paragraph};

fn main() -> io::Result<()> {
    let series = generate(&GenConfig {
        seed: 42,
        count: 2_000,
        start_ts: 1_700_000_000,
        interval_secs: 60,
        start_price: 100.0,
        volatility: 0.02,
        drift: 0.0002,
    });
    let mut viewport = Viewport::tail(series.len(), 120);
    let mut style = Style::Candles;

    let mut terminal = ratatui::init();
    let result = loop {
        let drawn = terminal.draw(|frame| {
            let [chart_area, help_area] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
            let block = Block::bordered().title(" finchart in ratatui ");
            let inner = block.inner(chart_area);
            frame.render_widget(block, chart_area);

            let view = cull(&series, &viewport);
            let opts = ChartOptions::default()
                .with_style(style)
                .with_volume(true)
                .with_delta(true)
                .with_title("SYNTH · 1m");
            frame.render_widget(ChartWidget::new(view).options(opts), inner);
            frame.render_widget(
                Paragraph::new("h/l pan · k/j zoom · c style · q quit"),
                help_area,
            );
        });
        if let Err(e) = drawn {
            break Err(e);
        }

        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let len = series.len();
        let step = (viewport.candle_count() / 10).max(1) as isize;
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break Ok(()),
            KeyCode::Char('h') | KeyCode::Left => viewport = viewport.pan(-step, len),
            KeyCode::Char('l') | KeyCode::Right => viewport = viewport.pan(step, len),
            KeyCode::Char('k') | KeyCode::Char('+') => viewport = viewport.zoom(0.8, len),
            KeyCode::Char('j') | KeyCode::Char('-') => viewport = viewport.zoom(1.25, len),
            KeyCode::Char('c') => {
                style = match style {
                    Style::Candles => Style::OhlcBars,
                    _ => Style::Candles,
                }
            }
            _ => {}
        }
    };
    ratatui::restore();
    result
}
