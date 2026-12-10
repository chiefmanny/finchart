//! Timeline tests: any sequence of seeks leaves exactly the state a fresh fold of
//! the same prefix gives, and a backward seek re-applies at most one spacing.

use crate::candle::CandleSeries;
use crate::event::MarketEvent;
use crate::live::{Side, Tick};
use crate::rng::SplitMix64;
use crate::state::{replay_events, ChartState};
use crate::synth::{events, DepthConfig, EventConfig, LiveConfig};
use crate::timeline::Timeline;

fn cfg() -> EventConfig {
    EventConfig {
        live: LiveConfig {
            seed: 9,
            start_ts: 10_000,
            start_price: 100.0,
            interval_secs: 1,
            ticks_per_candle: 4,
            volatility: 0.002,
            drift: 0.0,
            volume_per_tick: 5.0,
        },
        depth: DepthConfig {
            seed: 4,
            tick_size: 0.05,
            levels: 6,
            base_size: 10.0,
            size_jitter: 0.5,
            recenter_band: 0.5,
            updates_per_step: 4,
        },
        depth_every: 3,
    }
}

fn fresh() -> ChartState {
    ChartState::from_history(CandleSeries::new(), 1, 0.05, Some(32), 16)
}

/// The state a player gets by folding, from scratch, every event up to the first
/// one after `ts`.
fn fresh_fold(evs: &[MarketEvent], ts: i64) -> ChartState {
    let end = evs.iter().position(|e| e.ts() > ts).unwrap_or(evs.len());
    let mut st = fresh();
    replay_events(&mut st, &evs[..end]);
    st
}

fn session(n: usize) -> Vec<MarketEvent> {
    events(&cfg()).take(n).collect()
}

#[test]
fn random_seeks_match_a_fresh_fold() {
    let evs = session(6_000);
    let (first, last) = (evs[0].ts(), evs[evs.len() - 1].ts());
    let mut tl = Timeline::new(fresh(), evs.clone()).with_checkpoints(250, 8);
    let mut rng = SplitMix64::new(77);
    for step in 0..150 {
        let span = (last - first + 20) as u64;
        let ts = first - 10 + (rng.next_u64() % span) as i64;
        tl.seek(ts);
        assert_eq!(*tl.state(), fresh_fold(&evs, ts), "step {step}: seek {ts}");
    }
}

#[test]
fn a_backward_seek_reapplies_at_most_one_spacing() {
    let evs = session(20_000);
    let last = evs[evs.len() - 1].ts();
    let mut tl = Timeline::new(fresh(), evs.clone()).with_checkpoints(500, 1_000);
    tl.seek(last);
    assert_eq!(tl.applied(), evs.len());
    let mid = evs[evs.len() / 2].ts();
    tl.seek(mid);
    assert!(tl.last_seek_applied() <= 500, "{}", tl.last_seek_applied());
    assert_eq!(*tl.state(), fresh_fold(&evs, mid));
}

#[test]
fn checkpoints_thin_out_and_stay_bounded() {
    let evs = session(20_000);
    let last = evs[evs.len() - 1].ts();
    let mut tl = Timeline::new(fresh(), evs.clone()).with_checkpoints(100, 16);
    tl.seek(last);
    assert!(tl.checkpoint_count() <= 16, "{}", tl.checkpoint_count());
    // Still correct after thinning, both near the start and in the middle.
    for ts in [evs[50].ts(), evs[12_345].ts(), evs[0].ts() - 1] {
        tl.seek(ts);
        assert_eq!(*tl.state(), fresh_fold(&evs, ts));
    }
}

#[test]
fn appended_events_fold_like_one_recording() {
    let evs = session(5_000);
    let mut tl = Timeline::new(fresh(), evs[..2_000].to_vec()).with_checkpoints(300, 64);
    let edge = evs[1_999].ts();
    tl.seek(edge);
    tl.append(evs[2_000..].iter().cloned());
    let last = evs[evs.len() - 1].ts();
    tl.seek(last);
    assert_eq!(*tl.state(), fresh_fold(&evs, last));
    let back = evs[1_000].ts();
    tl.seek(back);
    assert_eq!(*tl.state(), fresh_fold(&evs, back));
}

#[test]
fn out_of_order_events_fold_like_a_fresh_pass() {
    // A late event (ts earlier than the one before it) must not let a checkpoint
    // skip it: a fresh fold stops at the first event past the target.
    let trade = |ts, price| {
        MarketEvent::Trade(Tick {
            ts,
            price,
            size: 1.0,
            side: Some(Side::Buy),
        })
    };
    let mut evs = Vec::new();
    for i in 0..400 {
        evs.push(trade(1_000 + i, 100.0 + (i % 7) as f64));
        if i % 50 == 0 {
            evs.push(trade(990 + i, 90.0)); // late print
        }
    }
    let mut tl = Timeline::new(fresh(), evs.clone()).with_checkpoints(20, 64);
    let mut rng = SplitMix64::new(5);
    for _ in 0..200 {
        let ts = 985 + (rng.next_u64() % 430) as i64;
        tl.seek(ts);
        assert_eq!(*tl.state(), fresh_fold(&evs, ts), "seek {ts}");
    }
}

#[test]
fn an_empty_timeline_is_the_initial_state() {
    let mut tl = Timeline::new(fresh(), Vec::new());
    tl.seek(5);
    tl.seek(-5);
    assert_eq!(*tl.state(), fresh());
    assert_eq!(tl.applied(), 0);
}
