//! `finchart bench`: a demo candlestick chart and the 10k/100k/1M
//! generate/cull/render timing table (plus zoomed-out and replay-seek rows). The
//! `snapshot` submodule backs
//! `finchart snapshot chart`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use finchart_market::{
    events as synth_events, generate, CandleSeries, ChartState, DepthConfig, EventConfig,
    GenConfig, LiveConfig, MarketEvent, Timeline,
};
use finchart_render::{cull, CulledView, Viewport};
use finchart_terminal::{render_chart, ChartOptions, ColorMode, Style};

pub(crate) mod snapshot;

/// Visible window (candles) culled from each dataset for the benchmark.
const VISIBLE: usize = 200;
/// Chart size the benchmark renders the visible window into.
const RENDER_W: usize = 120;
const RENDER_H: usize = 40;

/// Deterministic series used for the on-screen demo.
fn demo_series() -> CandleSeries {
    generate(&GenConfig {
        seed: 42,
        count: 240,
        start_ts: 1_600_000_000,
        interval_secs: 60,
        start_price: 100.0,
        volatility: 0.02,
        drift: 0.0003,
    })
}

/// The visible window for the demo: the most recent 120 candles.
fn demo_viewport(series_len: usize) -> Viewport {
    Viewport::new(series_len.saturating_sub(120), series_len)
}

/// Render the demo chart at the given size and color mode.
fn demo_chart(width: usize, height: usize, color: ColorMode) -> String {
    let series = demo_series();
    let view = cull(&series, &demo_viewport(series.len()));
    render_chart(
        &view,
        &ChartOptions::new(width, height)
            .with_color(color)
            .with_style(Style::OhlcBars)
            .with_volume(true)
            .with_title("finchart · SYNTH"),
    )
}

/// Average per-phase timings (and the dataset's columnar footprint) for one
/// benchmark scenario.
struct BenchResult {
    size: usize,
    visible: usize,
    bytes: usize,
    index_bytes: usize,
    gen: Duration,
    cull: Duration,
    render: Duration,
    /// Rendering the whole series (zoomed all the way out), via the range index.
    zoomed: Duration,
    /// The same frame from a view without its series link: a linear scan.
    zoomed_scan: Duration,
}

/// Benchmark one dataset `size`: generate (averaged over `gen_reps`), then cull
/// and render the visible window (each averaged over `hot_reps`).
fn bench_one(size: usize, gen_reps: usize, hot_reps: usize) -> BenchResult {
    let cfg = GenConfig {
        seed: 1,
        count: size,
        start_ts: 1_600_000_000,
        interval_secs: 60,
        start_price: 100.0,
        volatility: 0.02,
        drift: 0.0001,
    };

    // Generate: time the full O(n) build, keeping the last series for the rest.
    let mut gen_total = Duration::ZERO;
    let mut series = CandleSeries::new();
    for _ in 0..gen_reps.max(1) {
        let t = Instant::now();
        series = generate(&cfg);
        gen_total += t.elapsed();
    }

    let vp = Viewport::new(size.saturating_sub(VISIBLE), size);

    // Cull: time selecting the visible columns (zero-copy slice).
    let mut cull_total = Duration::ZERO;
    for _ in 0..hot_reps.max(1) {
        let t = Instant::now();
        let view = cull(&series, &vp);
        cull_total += t.elapsed();
        black_box(&view);
    }

    let view = cull(&series, &vp);

    // Render: time rasterizing the visible window to text.
    let render_opts = ChartOptions::new(RENDER_W, RENDER_H)
        .with_color(ColorMode::Plain)
        .with_style(Style::OhlcBars);
    let mut render_total = Duration::ZERO;
    for _ in 0..hot_reps.max(1) {
        let t = Instant::now();
        let out = render_chart(&view, &render_opts);
        render_total += t.elapsed();
        black_box(&out);
    }

    // Zoomed all the way out: every candle visible, aggregated to the screen.
    // Once through the range index, once as a plain scan (no series link).
    let all = cull(&series, &Viewport::full(size));
    let scan = CulledView {
        source: None,
        ..all
    };
    let time_render = |view: &CulledView| {
        let mut total = Duration::ZERO;
        for _ in 0..hot_reps.max(1) {
            let t = Instant::now();
            black_box(render_chart(view, &render_opts));
            total += t.elapsed();
        }
        total / hot_reps.max(1) as u32
    };
    let zoomed = time_render(&all);
    let zoomed_scan = time_render(&scan);

    BenchResult {
        size,
        visible: view.len(),
        bytes: series.column_bytes(),
        index_bytes: series.index_bytes(),
        gen: gen_total / gen_reps.max(1) as u32,
        cull: cull_total / hot_reps.max(1) as u32,
        render: render_total / hot_reps.max(1) as u32,
        zoomed,
        zoomed_scan,
    }
}

fn print_bench_table() {
    println!("benchmark — generate, cull {VISIBLE}, render {RENDER_W}x{RENDER_H} (averaged)");
    println!("  all(µs): every candle on screen (zoomed out), via the range index");
    println!("  scan(µs): the same frame without the index\n");
    println!(
        "{:>12}  {:>8}  {:>10}  {:>10}  {:>11}  {:>10}  {:>11}  {:>10}  {:>10}",
        "dataset",
        "visible",
        "gen(ms)",
        "cull(µs)",
        "render(µs)",
        "all(µs)",
        "scan(µs)",
        "mem",
        "index"
    );
    for &size in &[10_000usize, 100_000, 1_000_000] {
        let r = bench_one(size, 5, 200);
        println!(
            "{:>12}  {:>8}  {:>10.3}  {:>10.3}  {:>11.3}  {:>10.3}  {:>11.3}  {:>6.2} MiB  {:>6.1} KiB",
            fmt_count(r.size),
            r.visible,
            r.gen.as_secs_f64() * 1e3,
            r.cull.as_secs_f64() * 1e6,
            r.render.as_secs_f64() * 1e6,
            r.zoomed.as_secs_f64() * 1e6,
            r.zoomed_scan.as_secs_f64() * 1e6,
            r.bytes as f64 / (1024.0 * 1024.0),
            r.index_bytes as f64 / 1024.0,
        );
    }
}

/// One replay seek measurement over a synthetic session.
struct SeekResult {
    events: usize,
    /// Seeking from the end back to the middle through the timeline's checkpoints.
    checkpoint: Duration,
    /// The same seek done the old way: a fresh state folded from the start.
    refold: Duration,
    /// Events the checkpointed seek re-applied.
    reapplied: usize,
}

/// Fold a synthetic `events`-long session to its end, then time seeking back to
/// its middle: through checkpoints vs refolding from the start.
fn bench_seek(events: usize) -> SeekResult {
    let cfg = EventConfig {
        live: LiveConfig {
            seed: 3,
            start_ts: 1_700_000_000,
            start_price: 100.0,
            interval_secs: 1,
            ticks_per_candle: 8,
            volatility: 0.002,
            drift: 0.0,
            volume_per_tick: 5.0,
        },
        depth: DepthConfig {
            seed: 4,
            tick_size: 0.01,
            levels: 10,
            base_size: 50.0,
            size_jitter: 0.5,
            recenter_band: 0.5,
            updates_per_step: 6,
        },
        depth_every: 4,
    };
    let evs: Vec<MarketEvent> = synth_events(&cfg).take(events).collect();
    let fresh = || ChartState::from_history(CandleSeries::new(), 1, 0.01, Some(160), 64);
    let (last, mid) = (evs[evs.len() - 1].ts(), evs[evs.len() / 2].ts());

    let mut tl = Timeline::new(fresh(), evs.clone());
    tl.seek(last);
    let t = Instant::now();
    tl.seek(mid);
    let checkpoint = t.elapsed();
    let reapplied = tl.last_seek_applied();

    let t = Instant::now();
    let mut st = fresh();
    for ev in evs.iter().take_while(|e| e.ts() <= mid) {
        st.apply(ev);
    }
    let refold = t.elapsed();
    black_box(&st);

    SeekResult {
        events,
        checkpoint,
        refold,
        reapplied,
    }
}

fn print_seek_row() {
    let r = bench_seek(1_000_000);
    println!(
        "\nreplay seek — {} events, end → middle: {:.3} ms via checkpoints \
         ({} events re-applied) vs {:.3} ms refolding from the start",
        fmt_count(r.events),
        r.checkpoint.as_secs_f64() * 1e3,
        fmt_count(r.reapplied),
        r.refold.as_secs_f64() * 1e3,
    );
}

/// Format an integer with thousands separators (e.g. `1000000` -> `1,000,000`).
fn fmt_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Print the demo chart, then the benchmark table.
pub fn run() {
    println!("finchart demo — synthetic candles, last 120 of 240\n");
    println!("{}", demo_chart(120, 30, ColorMode::Ansi));
    println!();
    print_bench_table();
    print_seek_row();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_measures_a_zoomed_out_frame_both_ways() {
        let r = bench_one(5_000, 1, 2);
        assert_eq!(r.visible, VISIBLE);
        assert!(r.index_bytes > 0);
        assert!(r.zoomed > Duration::ZERO && r.zoomed_scan > Duration::ZERO);
    }

    #[test]
    fn seek_bench_rewinds_through_a_checkpoint() {
        let r = bench_seek(20_000);
        assert_eq!(r.events, 20_000);
        assert!(r.reapplied <= finchart_market::DEFAULT_CHECKPOINT_SPACING);
        assert!(r.checkpoint > Duration::ZERO && r.refold > Duration::ZERO);
    }

    #[test]
    fn demo_chart_has_requested_height() {
        let out = demo_chart(80, 20, ColorMode::Plain);
        assert_eq!(out.lines().count(), 20);
    }

    #[test]
    fn demo_chart_is_deterministic() {
        assert_eq!(
            demo_chart(80, 20, ColorMode::Plain),
            demo_chart(80, 20, ColorMode::Plain)
        );
    }

    #[test]
    fn demo_chart_draws_candles() {
        let out = demo_chart(80, 20, ColorMode::Plain);
        assert!(
            out.chars().any(|c| matches!(c, '│' | '█' | '▒' | '─')),
            "expected candle glyphs in demo output"
        );
    }

    #[test]
    fn bench_one_reports_size_visible_and_memory() {
        let r = bench_one(1_000, 1, 1);
        assert_eq!(r.size, 1_000);
        assert_eq!(r.visible, 200);
        assert_eq!(r.bytes, 1_000 * (8 + 7 * 8)); // ts + OHLC, volume, buy, sell
    }

    #[test]
    fn bench_one_visible_is_clamped_for_tiny_dataset() {
        let r = bench_one(50, 1, 1);
        assert_eq!(r.visible, 50);
        assert_eq!(r.size, 50);
    }
}
