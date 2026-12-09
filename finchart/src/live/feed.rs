//! Event recording (`finchart record`): run the synthetic [`MarketEvent`] source
//! and write the stream to a text file that `finchart replay` (or the browser
//! player) folds back through a [`ChartState`] — the same neutral path every
//! source uses.

use std::fs;
use std::io;
use std::path::Path;

use finchart_market::{
    events, serialize_events, DepthConfig, EventConfig, LiveConfig, MarketEvent,
};

const TICK_SIZE: f64 = 0.05;
const INTERVAL: i64 = 60;

/// A fixed, deterministic synthetic event source config.
fn feed_config() -> EventConfig {
    EventConfig {
        live: LiveConfig {
            seed: 42,
            start_ts: 1_600_000_000,
            start_price: 100.0,
            interval_secs: INTERVAL,
            ticks_per_candle: 30,
            volatility: 0.0015,
            drift: 0.0002,
            volume_per_tick: 40.0,
        },
        depth: DepthConfig {
            seed: 99,
            tick_size: TICK_SIZE,
            levels: 12,
            base_size: 50.0,
            size_jitter: 0.5,
            recenter_band: 0.5,
            updates_per_step: 6,
        },
        depth_every: 5,
    }
}

/// The same source with a different per-tick drift (the trend of the walk).
fn with_drift(drift: f64) -> EventConfig {
    let mut cfg = feed_config();
    cfg.live.drift = drift;
    cfg
}

/// Collect events spanning `trades` trades (the seeding snapshot plus the
/// interleaved depth/heartbeat events come along for free).
fn collect_events(cfg: &EventConfig, trades: usize) -> Vec<MarketEvent> {
    let mut out = Vec::new();
    let mut seen = 0;
    for ev in events(cfg) {
        let is_trade = matches!(ev, MarketEvent::Trade(_));
        out.push(ev);
        if is_trade {
            seen += 1;
            if seen >= trades {
                break;
            }
        }
    }
    out
}

/// The `#` header `record` writes first, so `finchart replay` can pick up the
/// candle interval and tick size the stream was generated with.
pub(crate) fn header() -> String {
    format!("# finchart interval={INTERVAL} tick={TICK_SIZE}\n")
}

/// Record `trades` trades of the synthetic event stream to `path` (one event per
/// line), with the default trend unless `drift` is given; returns the number of
/// events written.
pub(crate) fn record(path: &Path, trades: usize, drift: Option<f64>) -> io::Result<usize> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let cfg = drift.map_or_else(feed_config, with_drift);
    let evs = collect_events(&cfg, trades);
    fs::write(path, header() + &serialize_events(&evs))?;
    Ok(evs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finchart_market::{parse_events, replay_events, CandleSeries, ChartState};

    use crate::player::Player;

    /// Fold events into a fresh state with the recording's own settings.
    fn fold(evs: &[MarketEvent]) -> ChartState {
        let mut state =
            ChartState::from_history(CandleSeries::new(), INTERVAL, TICK_SIZE, Some(8), 8);
        replay_events(&mut state, evs);
        state
    }

    #[test]
    fn recorded_then_replayed_matches_direct_fold() {
        let evs = collect_events(&feed_config(), 300);
        // Round-trip through the text format and re-fold.
        let parsed = parse_events(&serialize_events(&evs));
        assert_eq!(fold(&evs), fold(&parsed));
    }

    #[test]
    fn a_recording_replays_with_the_settings_in_its_header() {
        let dir = std::env::temp_dir().join(format!("finchart_header_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("events.txt");
        record(&file, 400, None).unwrap();

        // No flags: interval and tick must come from the header.
        let mut player = Player::open(&file, None, None, None, true).unwrap();
        player.seek(player.duration());
        let direct = fold(&collect_events(&feed_config(), 400));
        assert_eq!(player.state().series(), direct.series());
        assert_eq!(player.state().book(), direct.book());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn drift_changes_only_the_trend() {
        let flat = collect_events(&with_drift(0.0), 600);
        let default = collect_events(&feed_config(), 600);
        // The depth around the price differs with the path, but the trades don't.
        let trades = |evs: &[MarketEvent]| {
            evs.iter()
                .filter(|e| matches!(e, MarketEvent::Trade(_)))
                .count()
        };
        assert_eq!(trades(&flat), 600);
        assert_eq!(trades(&default), 600);
        let last_price = |evs: &[MarketEvent]| {
            evs.iter()
                .rev()
                .find_map(|e| match e {
                    MarketEvent::Trade(t) => Some(t.price),
                    _ => None,
                })
                .unwrap()
        };
        // Both walks take the same random steps, so they part by the trend alone:
        // 600 ticks of 0.0002 compound to about 12.7%.
        let ratio = last_price(&default) / last_price(&flat);
        assert!((1.10..1.15).contains(&ratio), "ratio {ratio}");
        assert!((last_price(&flat) - 100.0).abs() < 10.0);
    }

    #[test]
    fn record_writes_a_header_and_every_event() {
        let dir = std::env::temp_dir().join(format!("finchart_feed_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("events.txt");

        let n = record(&file, 50, None).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(&header()), "missing header");
        let events = parse_events(&text);
        assert_eq!(events.len(), n);
        assert_eq!(events, collect_events(&feed_config(), 50));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn collect_events_starts_with_seed_and_covers_requested_trades() {
        let evs = collect_events(&feed_config(), 50);
        assert!(matches!(
            evs[0],
            finchart_market::MarketEvent::DepthSnapshot(_)
        ));
        let trades = evs
            .iter()
            .filter(|e| matches!(e, finchart_market::MarketEvent::Trade(_)))
            .count();
        assert_eq!(trades, 50);
    }
}
