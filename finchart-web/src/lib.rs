//! `finchart-web`: a thin WebAssembly binding that runs the finchart engine in a
//! browser. It folds neutral `MarketEvent` text lines through a `ChartState` and
//! renders the existing terminal chart to an ANSI `String` — the same pure
//! pipeline the terminal binaries use, now compiled to WASM. JS owns the transport
//! (fetch a recorded scenario file, drive a player loop) so this stays pure/sync.
//!
//! All WASM-specific deps (`wasm-bindgen`) live in this crate only; the core crates
//! stay zero-dependency. The render assembly mirrors
//! `examples-matching-engine/src/render.rs` (kept local to avoid depending on that
//! crate's crossterm/gRPC deps). See `docs/web-showcase-v1-plan.md`.

use wasm_bindgen::prelude::*;

use finchart_market::{
    parse_event, parse_events, BookSide, CandleSeries, ChartState, MarketEvent, Timeline,
    DEFAULT_MAX_CHECKPOINTS,
};
use finchart_render::{cull, Viewport};
use finchart_terminal::{
    decimals_for_tick, render_chart, Annotation, ChartOptions, ColorMode, DepthPanel, HeatmapView,
    Style,
};

/// Level 2 levels shown per side in the depth panel.
const DEPTH_LEVELS: usize = 6;
/// Fallback follow-window (candles) when the caller passes 0.
const DEFAULT_WINDOW: usize = 120;
/// Playback speed range, the same as `finchart replay`'s.
const MIN_SPEED: f64 = 0.25;
const MAX_SPEED: f64 = 64.0;
/// Columns taken by the price gutter and depth ladder, and the smallest window,
/// for fitting the window to a width: the same rule as `finchart replay`.
const CHROME_COLS: usize = 26;
const MIN_FIT_WINDOW: usize = 10;

/// Events between seek checkpoints (about 30 s of an engine recording).
const CHECKPOINT_EVERY: usize = 250;

/// An interactive chart driven by streamed `MarketEvent` text lines.
///
/// Follows the newest candle by default; `pan`/`zoom` switch to a manual viewport,
/// and `follow` returns to tailing the live edge.
#[wasm_bindgen]
pub struct WasmChart {
    /// The loaded (or streamed) events and the chart state folded to the clock,
    /// with seek checkpoints so rewinding never refolds the whole recording.
    timeline: Timeline,
    viewport: Viewport,
    following: bool,
    window: usize,
    /// Draw one-column block candles instead of three-column OHLC bars. At a
    /// fixed width this fits about three times as many bars on screen.
    dense_bars: bool,
    /// Labelled moments drawn into the plot. Kept across `reset`, because they
    /// describe the recording rather than the state rebuilt from it.
    annotations: Vec<Annotation>,
    symbol: String,
    trades: usize,
    /// Draw the liquidity heatmap (it is recorded either way).
    show_heatmap: bool,
    // Retained so `reset` can rebuild an identical fresh state.
    interval_secs: i64,
    tick_size: f64,
    heatmap_capacity: Option<usize>,
    trade_cap: usize,
    /// Whether the timeline holds a `load`ed recording. Streamed `apply_line`
    /// events are not one: the clock (`advance`/`seek`) leaves them alone.
    loaded: bool,
    /// The playback clock: seconds since the recording's first event.
    position: f64,
    speed: f64,
}

#[wasm_bindgen]
impl WasmChart {
    /// Create an empty chart. `heatmap_capacity == 0` disables the heatmap;
    /// `window == 0` uses a sensible default follow-window.
    #[wasm_bindgen(constructor)]
    pub fn new(
        interval_secs: i64,
        tick_size: f64,
        heatmap_capacity: usize,
        trade_cap: usize,
        window: usize,
        symbol: String,
    ) -> WasmChart {
        let heatmap_capacity = (heatmap_capacity != 0).then_some(heatmap_capacity);
        let mut chart = WasmChart {
            timeline: Timeline::new(
                ChartState::from_history(CandleSeries::new(), 1, 0.01, None, 0),
                Vec::new(),
            ),
            viewport: Viewport::full(0),
            following: true,
            window: if window == 0 { DEFAULT_WINDOW } else { window },
            dense_bars: false,
            annotations: Vec::new(),
            symbol,
            trades: 0,
            show_heatmap: true,
            interval_secs,
            tick_size,
            heatmap_capacity,
            trade_cap,
            loaded: false,
            position: 0.0,
            speed: 1.0,
        };
        chart.reset();
        chart
    }

    /// Load a whole recording (event lines; `#` lines are skipped) for timed
    /// playback, replacing any state. The clock starts at the first event.
    ///
    /// Playback runs on the recording's own timestamps, like `finchart replay`:
    /// `advance` moves the clock by wall time × speed, so the pace does not depend
    /// on how often the page calls it or on how dense the events are.
    pub fn load(&mut self, text: &str) {
        self.timeline = Timeline::new(self.fresh_state(), parse_events(text))
            .with_checkpoints(CHECKPOINT_EVERY, DEFAULT_MAX_CHECKPOINTS);
        self.trades = 0;
        self.loaded = true;
        self.restart();
    }

    /// Show the recording as it stood `secs` after its first event (clamped to
    /// the recording) and return to follow mode. Seeking forward folds on from
    /// the current point; seeking back restores the nearest checkpoint.
    pub fn seek(&mut self, secs: f64) {
        self.viewport = Viewport::full(0);
        self.following = true;
        self.position = secs.clamp(0.0, self.duration());
        self.fold_to_position();
    }

    /// Rewind the loaded recording to its start.
    pub fn restart(&mut self) {
        self.seek(0.0);
    }

    /// Move the clock forward by `wall_secs` × speed, folding every event up to
    /// it. The clock stops at the end of the recording.
    pub fn advance(&mut self, wall_secs: f64) {
        if wall_secs > 0.0 {
            self.position = (self.position + wall_secs * self.speed).min(self.duration());
        }
        self.fold_to_position();
    }

    /// Set the playback speed (recorded seconds per wall second), clamped to
    /// 0.25–64×.
    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed.clamp(MIN_SPEED, MAX_SPEED);
    }

    /// The playback speed.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// Seconds since the recording's first event.
    pub fn position(&self) -> f64 {
        self.position
    }

    /// Seconds from the recording's first event to its last.
    pub fn duration(&self) -> f64 {
        if !self.loaded {
            return 0.0;
        }
        let events = self.timeline.events();
        match (events.first(), events.last()) {
            (Some(first), Some(last)) => (last.ts() - first.ts()) as f64,
            _ => 0.0,
        }
    }

    /// Whether every event of the loaded recording has been played.
    pub fn finished(&self) -> bool {
        !self.loaded || self.timeline.applied() >= self.timeline.events().len()
    }

    /// Fold one serialized event line (e.g. `T 60 100.0 2 B`) into the chart.
    /// Unparseable lines are ignored.
    pub fn apply_line(&mut self, line: &str) {
        if let Some(ev) = parse_event(line) {
            self.apply(ev);
        }
    }

    /// Fold a multi-line block of serialized events.
    pub fn apply_events(&mut self, text: &str) {
        for line in text.lines() {
            self.apply_line(line);
        }
    }

    /// Clear all state, including a loaded recording (used when switching
    /// scenarios). Returns to follow mode.
    pub fn reset(&mut self) {
        self.timeline = Timeline::new(self.fresh_state(), Vec::new())
            .with_checkpoints(CHECKPOINT_EVERY, DEFAULT_MAX_CHECKPOINTS);
        self.viewport = Viewport::full(0);
        self.following = true;
        self.trades = 0;
        self.loaded = false;
        self.position = 0.0;
    }

    /// Render one ANSI frame of exactly `rows` lines, each `cols` visible chars.
    pub fn render(&self, cols: usize, rows: usize) -> String {
        self.render_with(cols, rows, ColorMode::Ansi)
    }

    /// The same frame as `render`, converted to an HTML fragment.
    ///
    /// The browser assigns this into a `<pre>`, so colors arrive as `.up` / `.down`
    /// classes and the host page's own theme drives them. Every non-escape character
    /// is HTML-escaped by the converter.
    pub fn render_html(&self, cols: usize, rows: usize) -> String {
        finchart_terminal::html::ansi_to_html(&self.render(cols, rows))
    }

    /// Scroll the manual viewport by `delta` candles (leaves follow mode).
    pub fn pan(&mut self, delta: i32) {
        let len = self.timeline.state().series().len();
        self.viewport = self.effective_viewport(len).pan(delta as isize, len);
        self.following = false;
    }

    /// Zoom the manual viewport around its center (leaves follow mode).
    /// `factor < 1.0` zooms in; `> 1.0` zooms out.
    pub fn zoom(&mut self, factor: f64) {
        let len = self.timeline.state().series().len();
        self.viewport = self.effective_viewport(len).zoom(factor, len);
        self.following = false;
    }

    /// Choose the bar style. Dense draws one-column block candles; the default
    /// draws three-column OHLC bars, which are clearer but fit a third as many.
    pub fn set_dense_bars(&mut self, dense: bool) {
        self.dense_bars = dense;
    }

    /// Whether dense one-column bars are in use.
    pub fn dense_bars(&self) -> bool {
        self.dense_bars
    }

    /// Mark a moment (epoch seconds, on the candles' clock) with a short label.
    /// It is drawn once the candle containing it is on screen.
    pub fn add_annotation(&mut self, ts: i64, label: String) {
        self.annotations.push(Annotation { ts, label });
    }

    /// Remove every annotation.
    pub fn clear_annotations(&mut self) {
        self.annotations.clear();
    }

    /// Size the follow window to a terminal `cols` wide so every candle gets its
    /// own bar: `(cols − 26) / 3`, at least 10, as `finchart replay` does. A fixed
    /// window wider than that makes the renderer merge candles into fewer bars.
    pub fn fit_width(&mut self, cols: usize) {
        self.window = (cols.saturating_sub(CHROME_COLS) / 3).max(MIN_FIT_WINDOW);
    }

    /// Draw the liquidity heatmap behind the bars, or not. Only drawing changes;
    /// the heatmap keeps recording, so turning it back on shows the full history.
    pub fn set_heatmap(&mut self, on: bool) {
        self.show_heatmap = on;
    }

    /// Whether the heatmap is drawn.
    pub fn heatmap(&self) -> bool {
        self.show_heatmap
    }

    /// Resume tailing the newest candle.
    pub fn follow(&mut self) {
        self.following = true;
    }

    /// Number of candles currently in the series.
    pub fn series_len(&self) -> usize {
        self.timeline.state().series().len()
    }

    /// Number of candles currently visible in the viewport.
    pub fn visible_candles(&self) -> usize {
        self.effective_viewport(self.timeline.state().series().len())
            .candle_count()
    }

    /// Number of trade events folded so far.
    pub fn trade_count(&self) -> usize {
        self.trades
    }
}

impl WasmChart {
    /// Fold a streamed event now, whatever its time.
    fn apply(&mut self, ev: MarketEvent) {
        self.timeline.append([ev]);
        self.fold_to(i64::MAX);
    }

    /// Fold the timeline to the clock: every event up to the first one stamped
    /// after `start + ⌊position⌋` (timestamps are whole seconds).
    fn fold_to_position(&mut self) {
        if !self.loaded {
            return;
        }
        let Some(start) = self.timeline.events().first().map(MarketEvent::ts) else {
            return;
        };
        self.fold_to(start + self.position.floor() as i64);
    }

    /// Seek the timeline to `ts`, keeping the trade count in step: counted on
    /// for a fold forward, recounted after a rewind.
    fn fold_to(&mut self, ts: i64) {
        let before = self.timeline.applied();
        self.timeline.seek(ts);
        let after = self.timeline.applied();
        let trades_in = |r: std::ops::Range<usize>| {
            self.timeline.events()[r]
                .iter()
                .filter(|e| matches!(e, MarketEvent::Trade(_)))
                .count()
        };
        self.trades = if after >= before {
            self.trades + trades_in(before..after)
        } else {
            trades_in(0..after)
        };
    }

    fn fresh_state(&self) -> ChartState {
        ChartState::from_history(
            CandleSeries::new(),
            self.interval_secs,
            self.tick_size,
            self.heatmap_capacity,
            self.trade_cap,
        )
    }

    /// The viewport to render with: the live tail when following, else the manual
    /// viewport clamped to the current series length.
    fn effective_viewport(&self, len: usize) -> Viewport {
        if self.following {
            Viewport::tail(len, self.window)
        } else {
            self.viewport.clamp(len)
        }
    }

    /// Full render assembly (mirrors `examples-matching-engine::render_state`),
    /// parameterized on color so tests can request plain output.
    fn render_with(&self, cols: usize, rows: usize, color: ColorMode) -> String {
        let series = self.timeline.state().series();
        let view = cull(series, &self.effective_viewport(series.len()));
        let (lo, hi) = view.price_extent().unwrap_or((0.0, 1.0));

        let heatmap = self
            .timeline
            .state()
            .heatmap()
            .filter(|_| self.show_heatmap)
            .map(|h| HeatmapView::from_heatmap(h, lo, hi));

        let to_tuples = |side| {
            self.timeline
                .state()
                .book()
                .top_n(side, DEPTH_LEVELS)
                .into_iter()
                .map(|l| (l.price, l.size))
                .collect()
        };
        let depth = DepthPanel {
            bids: to_tuples(BookSide::Bid),
            asks: to_tuples(BookSide::Ask),
            spread: self.timeline.state().spread(),
        };

        render_chart(
            &view,
            &ChartOptions::new(cols, rows)
                .with_color(color)
                .with_style(if self.dense_bars {
                    Style::Candles
                } else {
                    Style::OhlcBars
                })
                .with_volume(true)
                .with_delta(true)
                .with_depth(Some(depth))
                .with_heatmap(heatmap)
                .with_annotations(self.annotations.clone())
                .with_title(self.status_line())
                .with_price_decimals(decimals_for_tick(self.tick_size)),
        )
    }

    /// Compact status line: symbol, trade count, BBO/spread, CVD.
    /// The status-line title, in the shape of `finchart replay`'s: where the
    /// playback is and the session's cumulative delta. Bid, ask and spread are
    /// left to the depth ladder, so the line fits with the heatmap legend.
    fn status_line(&self) -> String {
        format!(
            "finchart · {} · {}× {}/{} · CVD {:+.0}",
            self.symbol,
            fmt_speed(self.speed),
            clock(self.position),
            clock(self.duration()),
            self.timeline.state().cumulative_delta(),
        )
    }
}

/// `m:ss`, as `finchart replay` prints it.
fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `4` for whole speeds, `0.5` otherwise.
fn fmt_speed(speed: f64) -> String {
    if speed.fract() == 0.0 {
        format!("{speed:.0}")
    } else {
        format!("{speed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart() -> WasmChart {
        WasmChart::new(60, 0.05, 64, 32, 120, "TEST".to_string())
    }

    #[test]
    fn empty_render_has_exact_dimensions_and_no_escapes_in_plain() {
        let out = chart().render_with(120, 30, ColorMode::Plain);
        assert_eq!(out.lines().count(), 30);
        for line in out.lines() {
            assert_eq!(line.chars().count(), 120);
        }
        assert!(!out.contains('\u{1b}'), "plain frame has escapes");
    }

    #[test]
    fn prices_follow_the_tick_size() {
        let mut c = WasmChart::new(60, 0.00001, 64, 32, 120, "FX".to_string());
        for i in 0..5 {
            c.apply_line(&format!("T {} 1.0800{} 2 B", i * 60, i));
        }
        let out = c.render_with(120, 30, ColorMode::Plain);
        let top = out
            .lines()
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        assert_eq!(top.split('.').nth(1).unwrap().len(), 5, "{top}");
    }

    #[test]
    fn trades_build_candles_and_are_counted() {
        let mut c = chart();
        // One trade per interval bucket → one candle each (last forming).
        for i in 0..5 {
            c.apply_line(&format!("T {} 100.{} 2 B", i * 60, i));
        }
        assert_eq!(c.series_len(), 5);
        assert_eq!(c.trade_count(), 5);
        // Still renders to exact dimensions with data present.
        let out = c.render_with(120, 30, ColorMode::Plain);
        assert_eq!(out.lines().count(), 30);
    }

    #[test]
    fn zoom_in_reduces_visible_candles() {
        let mut c = chart();
        for i in 0..20 {
            c.apply_line(&format!("T {} 100.0 1 B", i * 60));
        }
        let before = c.visible_candles(); // following → tail(20, 120) == 20
        c.zoom(0.5);
        let after = c.visible_candles();
        assert!(
            after < before,
            "zoom did not shrink window: {after} !< {before}"
        );
    }

    #[test]
    fn forward_seeks_fold_on_and_backward_seeks_rewind_exactly() {
        let mut text = String::from("# finchart interval=60 tick=0.05\n");
        for i in 0..3_000 {
            text.push_str(&format!(
                "T {} 100.{} 1 {}\n",
                i,
                i % 10,
                if i % 3 == 0 { "S" } else { "B" }
            ));
        }
        let mut c = chart();
        c.load(&text);
        c.seek(1_000.0);
        let at_1000 = c.timeline.applied();
        c.seek(2_000.0);
        // Only the events between the two points were applied.
        assert_eq!(
            c.timeline.last_seek_applied(),
            c.timeline.applied() - at_1000
        );
        let (len, trades) = (c.series_len(), c.trade_count());

        c.seek(500.0);
        let mut fresh = chart();
        fresh.load(&text);
        fresh.seek(500.0);
        assert_eq!(c.timeline.state(), fresh.timeline.state());
        assert_eq!(c.trade_count(), fresh.trade_count());
        assert!(
            c.timeline.last_seek_applied() < 1_000,
            "restored a checkpoint"
        );

        c.seek(2_000.0);
        assert_eq!((c.series_len(), c.trade_count()), (len, trades));
    }

    #[test]
    fn streamed_lines_are_not_a_recording_the_clock_rewinds() {
        let mut c = chart();
        for i in 0..5 {
            c.apply_line(&format!("T {} 100.{} 1 B", i * 60, i));
        }
        let (len, trades) = (c.series_len(), c.trade_count());
        c.advance(1.0);
        c.seek(0.0);
        assert_eq!((c.series_len(), c.trade_count()), (len, trades));
        assert_eq!(c.duration(), 0.0);
    }

    #[test]
    fn reset_clears_state() {
        let mut c = chart();
        for i in 0..5 {
            c.apply_line(&format!("T {} 100.0 1 B", i * 60));
        }
        assert!(c.series_len() > 0);
        c.reset();
        assert_eq!(c.series_len(), 0);
        assert_eq!(c.trade_count(), 0);
    }

    #[test]
    fn render_html_has_no_escapes_and_spans_the_colors() {
        let mut c = chart();
        for i in 0..5 {
            c.apply_line(&format!("T {} 100.{} 1 B", i * 60, i));
        }
        let html = c.render_html(120, 30);
        assert!(!html.contains('\u{1b}'), "raw escape leaked into html");
        assert!(
            html.contains("<span class=\"up\">") || html.contains("<span class=\"down\">"),
            "expected up/down spans in {html:.200}"
        );
    }

    #[test]
    fn render_html_escapes_markup_characters() {
        // The frame is assigned with innerHTML in the browser, so `<` and `&`
        // appearing in axis labels or the title must arrive escaped.
        let html = chart().render_html(120, 30);
        assert!(
            !html.contains("<pre"),
            "unexpected raw markup in {html:.200}"
        );
        for chunk in html.split("<span class=").skip(1) {
            let body = chunk.split_once('>').map(|x| x.1).unwrap_or("");
            assert!(!body.contains('\u{1b}'));
        }
    }

    /// The bar count on screen is set by how many columns each bar occupies, not
    /// by how many candles exist: OHLC bars are three columns wide, block candles
    /// one. At a fixed width the dense style therefore fits roughly three times as
    /// many bars, which is the difference between a chart and a sketch of one.
    #[test]
    fn dense_style_fits_more_bars_in_the_same_width() {
        fn bars(out: &str) -> usize {
            // The title line records "N candles -> M bars".
            let head = out.lines().next().unwrap();
            let after = head.split("\u{2192} ").nth(1).unwrap();
            after.split(' ').next().unwrap().parse().unwrap()
        }

        let mut wide = chart();
        let mut dense = chart();
        for i in 0..120 {
            let line = format!("T {} 100.{} 1 B", i * 60, i % 10);
            wide.apply_line(&line);
            dense.apply_line(&line);
        }
        dense.set_dense_bars(true);

        let wide_bars = bars(&wide.render_with(120, 30, ColorMode::Plain));
        let dense_bars = bars(&dense.render_with(120, 30, ColorMode::Plain));
        assert!(
            dense_bars > wide_bars * 2,
            "dense style drew {dense_bars} bars against {wide_bars}"
        );
    }

    fn filled() -> WasmChart {
        let mut c = chart();
        for i in 0..20 {
            c.apply_line(&format!("T {} 100.{} 1 B", i * 60, i % 10));
        }
        c
    }

    #[test]
    fn an_added_annotation_is_drawn() {
        let mut c = filled();
        c.add_annotation(10 * 60, "SWEEP".to_string());
        assert!(c.render_with(120, 30, ColorMode::Plain).contains("SWEEP"));
        assert!(c.render_html(120, 30).contains("<span class=\"note\">"));
    }

    #[test]
    fn clearing_annotations_removes_them() {
        let mut c = filled();
        c.add_annotation(10 * 60, "SWEEP".to_string());
        c.clear_annotations();
        assert!(!c.render_with(120, 30, ColorMode::Plain).contains("SWEEP"));
    }

    /// Seeking resets the chart and refolds events up to the target, so the
    /// annotations belong to the recording, not to the state being rebuilt.
    #[test]
    fn annotations_survive_a_reset() {
        let mut c = filled();
        c.add_annotation(10 * 60, "SWEEP".to_string());
        c.reset();
        for i in 0..20 {
            c.apply_line(&format!("T {} 100.{} 1 B", i * 60, i % 10));
        }
        assert!(c.render_with(120, 30, ColorMode::Plain).contains("SWEEP"));
    }

    #[test]
    fn bar_style_defaults_to_the_wide_one() {
        assert!(!chart().dense_bars());
    }

    #[test]
    fn ansi_render_carries_color_escapes() {
        let mut c = chart();
        for i in 0..5 {
            c.apply_line(&format!("T {} 100.{} 1 B", i * 60, i));
        }
        let out = c.render(120, 30);
        assert!(out.contains('\u{1b}'), "ansi frame should carry escapes");
    }

    // --- playback clock ------------------------------------------------------

    /// A recording: a header, then one trade per minute starting at ts 1000.
    fn recording(minutes: i64) -> String {
        let mut text = String::from("# finchart interval=60 tick=0.05\n");
        for i in 0..minutes {
            text.push_str(&format!("T {} 100.{} 1 B\n", 1000 + i * 60, i % 10));
        }
        text
    }

    #[test]
    fn a_loaded_recording_starts_at_its_first_event() {
        let mut c = chart();
        c.load(&recording(5));
        assert_eq!(c.position(), 0.0);
        assert_eq!(c.duration(), 240.0);
        // The first event is at the clock, so it is already folded.
        assert_eq!(c.series_len(), 1);
        assert!(!c.finished());
    }

    #[test]
    fn advance_moves_by_recorded_time_not_by_event_count() {
        let mut c = chart();
        c.load(&recording(5));
        c.set_speed(1.0);
        c.advance(59.0);
        assert_eq!(c.series_len(), 1, "the next trade is 60 s in");
        c.advance(1.0);
        assert_eq!(c.series_len(), 2);
        assert_eq!(c.position(), 60.0);
    }

    #[test]
    fn speed_multiplies_wall_time() {
        let mut c = chart();
        c.load(&recording(5));
        c.set_speed(4.0);
        c.advance(30.0); // 120 s of recording
        assert_eq!(c.position(), 120.0);
        assert_eq!(c.series_len(), 3);
    }

    #[test]
    fn playback_does_not_depend_on_frame_size() {
        // 120 frames of 1/120 s and 60 frames of 1/60 s cover the same recording.
        let (mut fast, mut slow) = (chart(), chart());
        for c in [&mut fast, &mut slow] {
            c.load(&recording(20));
            c.set_speed(64.0);
        }
        for _ in 0..120 {
            fast.advance(1.0 / 120.0);
        }
        for _ in 0..60 {
            slow.advance(1.0 / 60.0);
        }
        assert!((fast.position() - slow.position()).abs() < 1e-9);
        assert_eq!(fast.series_len(), slow.series_len());
        assert_eq!(fast.trade_count(), slow.trade_count());
    }

    #[test]
    fn the_clock_stops_at_the_end() {
        let mut c = chart();
        c.load(&recording(5));
        c.set_speed(64.0);
        c.advance(1000.0);
        assert!(c.finished());
        assert_eq!(c.position(), c.duration());
        assert_eq!(c.series_len(), 5);
        assert_eq!(c.trade_count(), 5);
    }

    #[test]
    fn restart_replays_from_the_top_and_keeps_the_recording() {
        let mut c = chart();
        c.load(&recording(5));
        c.set_speed(64.0);
        c.advance(1000.0);
        c.restart();
        assert_eq!(c.position(), 0.0);
        assert_eq!(c.series_len(), 1);
        assert_eq!(c.trade_count(), 1);
        assert!(!c.finished());
        c.advance(1000.0);
        assert_eq!(c.series_len(), 5);
    }

    #[test]
    fn speed_is_clamped_to_the_players_range() {
        let mut c = chart();
        c.set_speed(1000.0);
        assert_eq!(c.speed(), 64.0);
        c.set_speed(0.0);
        assert_eq!(c.speed(), 0.25);
    }

    // --- presentation: window, seek, heatmap, status -------------------------

    /// The "N candles → M bars" counts from a plain frame's status line.
    fn candles_and_bars(frame: &str) -> (usize, usize) {
        let status = frame.lines().next().unwrap();
        let words: Vec<&str> = status.split_whitespace().collect();
        let at = words
            .iter()
            .position(|w| *w == "candles")
            .expect("candle count");
        (
            words[at - 1].parse().unwrap(),
            words[at + 2].parse().unwrap(),
        )
    }

    #[test]
    fn fit_width_gives_every_candle_its_own_bar() {
        let mut c = chart();
        c.load(&recording(100));
        c.set_speed(64.0);
        c.advance(1000.0);
        for cols in [100, 134, 200] {
            c.fit_width(cols);
            let (candles, bars) = candles_and_bars(&c.render_with(cols, 30, ColorMode::Plain));
            // The same rule as `finchart replay`: (cols − 26) / 3 candles.
            assert_eq!(candles, (cols - 26) / 3, "at {cols} cols");
            assert_eq!(bars, candles, "aggregated at {cols} cols");
        }
    }

    #[test]
    fn fit_width_keeps_a_minimum_window() {
        let mut c = chart();
        c.load(&recording(100));
        c.set_speed(64.0);
        c.advance(1000.0);
        c.fit_width(30);
        assert_eq!(c.visible_candles(), 10);
    }

    #[test]
    fn seek_shows_the_state_at_that_moment() {
        let mut played = chart();
        played.load(&recording(10));
        played.set_speed(1.0);
        played.advance(300.0);

        let mut sought = chart();
        sought.load(&recording(10));
        sought.seek(300.0);
        assert_eq!(sought.position(), 300.0);
        assert_eq!(sought.series_len(), played.series_len());
        assert_eq!(sought.trade_count(), played.trade_count());
        assert_eq!(
            sought.render_with(120, 30, ColorMode::Plain),
            played.render_with(120, 30, ColorMode::Plain)
        );
    }

    #[test]
    fn seek_goes_back_and_playback_continues_from_there() {
        let mut c = chart();
        c.load(&recording(10));
        c.seek(500.0);
        c.seek(120.0);
        assert_eq!(c.series_len(), 3);
        c.set_speed(1.0);
        c.advance(60.0);
        assert_eq!(c.position(), 180.0);
        assert_eq!(c.series_len(), 4);
    }

    #[test]
    fn seek_is_clamped_to_the_recording() {
        let mut c = chart();
        c.load(&recording(5));
        c.seek(-10.0);
        assert_eq!(c.position(), 0.0);
        c.seek(1e9);
        assert_eq!(c.position(), c.duration());
        assert!(c.finished());
    }

    /// A recording with a book, so the heatmap has something to draw.
    fn with_book(minutes: i64) -> String {
        let mut text = String::new();
        for i in 0..minutes {
            let ts = 1000 + i * 60;
            text.push_str(&format!("S {ts} 99.95:40;99.9:60|100.05:50;100.1:30\n"));
            text.push_str(&format!("T {ts} 100.0 1 B\nH {ts}\n"));
        }
        text
    }

    #[test]
    fn the_heatmap_can_be_turned_off_and_on() {
        let mut c = chart();
        c.load(&with_book(5));
        c.seek(1e9);
        assert!(c.heatmap(), "on by default");
        let on = c.render_with(134, 30, ColorMode::Plain);
        assert!(on.lines().next().unwrap().contains("heatmap bid/ask"));
        c.set_heatmap(false);
        assert!(!c.heatmap());
        let off = c.render_with(134, 30, ColorMode::Plain);
        assert!(!off.lines().next().unwrap().contains("heatmap"));
        assert_eq!(c.series_len(), 5, "toggling does not touch the state");
    }

    #[test]
    fn the_status_line_shows_speed_position_and_fits_with_the_legend() {
        let mut c = WasmChart::new(1, 0.01, 64, 32, 0, "LARGE-BUY-SWEEP".to_string());
        c.load(&with_book(5));
        c.set_speed(4.0);
        c.seek(84.0);
        c.fit_width(134);
        let frame = c.render_with(134, 30, ColorMode::Plain);
        let status = frame.lines().next().unwrap();
        assert!(
            status.starts_with("finchart · LARGE-BUY-SWEEP · 4× 1:24/4:00 · CVD "),
            "{status}"
        );
        assert!(status.trim_end().ends_with("heatmap bid/ask"), "{status}");
    }

    #[test]
    fn an_empty_recording_is_finished_and_renders() {
        let mut c = chart();
        c.load("# only a header\n");
        assert!(c.finished());
        assert_eq!(c.duration(), 0.0);
        c.advance(1.0);
        assert_eq!(c.render_with(80, 20, ColorMode::Plain).lines().count(), 20);
    }
}
