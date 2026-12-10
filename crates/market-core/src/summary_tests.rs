//! Range-summary index tests: every query matches a linear scan of the columns,
//! through pushes and live mutation of the last candle.

use crate::candle::{Candle, CandleSeries, RangeSummary};
use crate::rng::SplitMix64;

fn linear(s: &CandleSeries, start: usize, end: usize) -> RangeSummary {
    let mut r = RangeSummary::EMPTY;
    for i in start..end {
        r.low = r.low.min(s.low()[i]);
        r.high = r.high.max(s.high()[i]);
        r.volume += s.volume()[i];
        r.buy_volume += s.buy_volume()[i];
        r.sell_volume += s.sell_volume()[i];
    }
    r
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn assert_matches(s: &CandleSeries, start: usize, end: usize) {
    let got = s.range_summary(start, end);
    let want = linear(s, start, end);
    assert_eq!(got.low, want.low, "low [{start}, {end})");
    assert_eq!(got.high, want.high, "high [{start}, {end})");
    assert!(close(got.volume, want.volume), "volume [{start}, {end})");
    assert!(
        close(got.buy_volume, want.buy_volume),
        "buy [{start}, {end})"
    );
    assert!(
        close(got.sell_volume, want.sell_volume),
        "sell [{start}, {end})"
    );
}

fn candle(rng: &mut SplitMix64, ts: i64) -> Candle {
    let mid = 100.0 + rng.next_f64() * 50.0;
    Candle {
        ts,
        open: mid,
        high: mid + rng.next_f64() * 3.0,
        low: mid - rng.next_f64() * 3.0,
        close: mid,
        volume: rng.next_f64() * 1_000.0,
    }
}

/// A series grown like a live one: pushes, then the last candle mutated and its
/// flow accumulated, many times over.
fn live_series(n: usize, seed: u64) -> CandleSeries {
    let mut rng = SplitMix64::new(seed);
    let mut s = CandleSeries::new();
    for i in 0..n as i64 {
        s.push(candle(&mut rng, i));
        for _ in 0..(rng.next_u64() % 3) {
            let mut c = candle(&mut rng, i);
            c.ts = i;
            s.update_last(c);
            s.add_flow_last(rng.next_f64() * 10.0, rng.next_f64() * 10.0);
        }
    }
    s
}

#[test]
fn empty_and_inverted_ranges_are_empty() {
    let s = live_series(100, 1);
    assert_eq!(s.range_summary(5, 5), RangeSummary::EMPTY);
    assert_eq!(s.range_summary(9, 3), RangeSummary::EMPTY);
    assert_eq!(CandleSeries::new().range_summary(0, 0), RangeSummary::EMPTY);
}

#[test]
fn random_ranges_match_a_linear_scan() {
    let s = live_series(20_000, 7);
    let mut rng = SplitMix64::new(99);
    for _ in 0..2_000 {
        let a = (rng.next_u64() as usize) % s.len();
        let b = (rng.next_u64() as usize) % (s.len() + 1);
        let (start, end) = (a.min(b), a.max(b));
        assert_matches(&s, start, end);
    }
    // Block-aligned and whole-series edges.
    for (start, end) in [
        (0, s.len()),
        (0, 64),
        (64, 4096),
        (4096, 8192),
        (63, 4097),
        (0, 1),
    ] {
        assert_matches(&s, start, end);
    }
}

#[test]
fn the_index_follows_every_mutation_of_the_last_candle() {
    let mut rng = SplitMix64::new(3);
    let mut s = CandleSeries::new();
    for i in 0..9_000i64 {
        s.push(candle(&mut rng, i));
        let mut c = candle(&mut rng, i);
        c.high = 1_000.0 + i as f64; // a new extreme, then lowered again
        s.update_last(c);
        assert_eq!(s.range_summary(0, s.len()).high, 1_000.0 + i as f64);
        c.high = c.open;
        s.update_last(c);
        s.add_flow_last(1.0, 2.0);
        if i % 997 == 0 {
            assert_matches(&s, 0, s.len());
        }
    }
    assert_matches(&s, 0, s.len());
}

#[test]
fn the_index_is_a_function_of_the_columns() {
    // The same candles reached by a different mutation history give an equal series.
    let a = live_series(5_000, 11);
    let mut b = CandleSeries::new();
    for i in 0..a.len() {
        b.push(a.get(i).unwrap());
        b.add_flow_last(a.buy_volume()[i], a.sell_volume()[i]);
    }
    assert_eq!(a, b);
}

#[test]
fn the_index_is_small_next_to_the_columns() {
    let s = live_series(100_000, 5);
    assert!(s.index_bytes() > 0);
    assert!(
        s.index_bytes() * 50 < s.column_bytes(),
        "{} vs {}",
        s.index_bytes(),
        s.column_bytes()
    );
}

#[test]
fn truncate_keeps_a_prefix_with_a_consistent_index() {
    let full = live_series(10_000, 13);
    for len in [0, 1, 63, 64, 65, 4095, 4096, 4097, 8_200, 10_000, 12_000] {
        let mut t = full.clone();
        t.truncate(len);
        let len = len.min(full.len());
        let mut want = CandleSeries::new();
        for i in 0..len {
            want.push(full.get(i).unwrap());
            want.add_flow_last(full.buy_volume()[i], full.sell_volume()[i]);
        }
        assert_eq!(t, want, "truncate({len})");
        assert_matches(&t, 0, t.len());
    }
}
