//! Live market events and incremental candle building.
//!
//! Neutral types (`Tick`, `Side`, `CandleUpdate`) plus a [`CandleBuilder`] that
//! folds a stream of ticks into a `CandleSeries`: it mutates the currently
//! forming candle in place and rolls over to a new candle on each interval
//! boundary. Data-source agnostic — synthetic, file, or (later) network feeds can
//! all produce `Tick`s.

use crate::candle::{Candle, CandleSeries};

/// Aggressor side of an executed trade.
///
/// `Buy` = buyer-initiated (aggressive) trade — its size adds to buy volume.
/// `Sell` = seller-initiated — its size adds to sell volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The buyer was the aggressor (lifted the offer).
    Buy,
    /// The seller was the aggressor (hit the bid).
    Sell,
}

/// A single executed trade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    /// Event time (epoch seconds).
    pub ts: i64,
    /// Trade price.
    pub price: f64,
    /// Traded size; added to the forming candle's total volume, and to buy/sell
    /// volume according to [`side`](Tick::side).
    pub size: f64,
    /// Aggressor side; `None` counts toward total volume only (no flow).
    pub side: Option<Side>,
}

/// Aggressive buy/sell volume for one candle. Per-candle delta is `buy - sell`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flow {
    /// Aggressive buy volume.
    pub buy_volume: f64,
    /// Aggressive sell volume.
    pub sell_volume: f64,
}

impl Flow {
    /// Order-flow delta: buy volume minus sell volume.
    pub fn delta(&self) -> f64 {
        self.buy_volume - self.sell_volume
    }
}

/// What ingesting a tick did to the candle series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CandleUpdate {
    /// The first forming candle was created.
    Opened,
    /// The currently-forming candle was mutated.
    Updated,
    /// An interval boundary was crossed: the prior candle closed (returned here)
    /// and a new forming candle opened.
    /// An interval boundary was crossed: the prior candle closed (returned here) and a new one opened.
    Rolled {
        /// The candle that just closed.
        closed: Candle,
    },
}

/// Longest run of quiet intervals [`CandleBuilder`] fills with flat candles. A
/// longer gap (a feed outage, a timestamp jump) is skipped instead: the series
/// resumes at the new interval, so one bad timestamp cannot allocate millions of
/// candles.
pub const MAX_GAP_FILL: i64 = 100_000;

/// A [`CandleBuilder`] position: the series length, the last candle with its
/// flow, and the clock.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuilderMark {
    len: usize,
    last: Option<(Candle, f64, f64)>,
    current_open_ts: i64,
    forming: bool,
}

/// Folds ticks into a `CandleSeries`. The forming candle is the last element of
/// the series, mutated in place via [`CandleSeries::update_last`].
///
/// The series is **time-linear**: every interval gets a candle. An interval with
/// no trades becomes a flat, zero-volume candle at the previous close, either when
/// the next trade arrives or when [`advance_to`](Self::advance_to) moves the clock.
#[derive(Debug, Clone, PartialEq)]
pub struct CandleBuilder {
    series: CandleSeries,
    interval_secs: i64,
    /// Open time of the forming candle (or the next candle to open).
    current_open_ts: i64,
    /// Whether the last series element is a live forming candle (vs closed
    /// history before the first tick).
    forming: bool,
}

impl CandleBuilder {
    /// Start from preloaded history. The next candle opens one interval after the
    /// last historical candle.
    pub fn from_history(series: CandleSeries, interval_secs: i64) -> Self {
        // A non-positive interval would make every candle boundary meaningless and,
        // before `align_to` was computed rather than walked, hung the caller outright.
        let interval_secs = interval_secs.max(1);
        let current_open_ts = series.last().map(|c| c.ts + interval_secs).unwrap_or(0);
        Self {
            series,
            interval_secs,
            current_open_ts,
            forming: false,
        }
    }

    /// Start empty; the first tick opens a candle at (or after) `start_ts`.
    pub fn new(interval_secs: i64, start_ts: i64) -> Self {
        Self {
            series: CandleSeries::new(),
            interval_secs: interval_secs.max(1),
            current_open_ts: start_ts,
            forming: false,
        }
    }

    /// Where the builder is: enough to rewind it later with [`rewind`](Self::rewind).
    pub(crate) fn mark(&self) -> BuilderMark {
        let last = self.series.last().map(|c| {
            let i = self.series.len() - 1;
            (c, self.series.buy_volume()[i], self.series.sell_volume()[i])
        });
        BuilderMark {
            len: self.series.len(),
            last,
            current_open_ts: self.current_open_ts,
            forming: self.forming,
        }
    }

    /// Rewind to `mark`, taken earlier from this builder. Valid because every
    /// candle before the marked last one is final by the time it is marked: the
    /// series is cut back to the marked length and the last candle (which may
    /// have kept forming) put back as it was.
    pub(crate) fn rewind(&mut self, mark: &BuilderMark) {
        self.series.truncate(mark.len);
        if let Some((c, buy, sell)) = mark.last {
            self.series.update_last(c);
            self.series.set_flow_last(buy, sell);
        }
        self.current_open_ts = mark.current_open_ts;
        self.forming = mark.forming;
    }

    /// The closed candles plus the forming candle (as the last element).
    pub fn series(&self) -> &CandleSeries {
        &self.series
    }

    /// The currently-forming candle, or `None` before the first tick.
    pub fn current(&self) -> Option<Candle> {
        if self.forming {
            self.series.last()
        } else {
            None
        }
    }

    /// Aggressive buy/sell volume of the forming candle, or `None` before the
    /// first tick.
    pub fn current_flow(&self) -> Option<Flow> {
        if !self.forming {
            return None;
        }
        let i = self.series.len().checked_sub(1)?;
        Some(Flow {
            buy_volume: self.series.buy_volume()[i],
            sell_volume: self.series.sell_volume()[i],
        })
    }

    /// Cumulative volume delta (CVD): total buy minus total sell volume over every
    /// candle in the series (closed history + forming). Read from the series'
    /// range index, so it costs about `n / 4096` steps, not `n`.
    pub fn cumulative_delta(&self) -> f64 {
        self.series.range_summary(0, self.series.len()).delta()
    }

    /// Ingest a tick, mutating the forming candle (or rolling to a new one). Quiet
    /// intervals between the forming candle and the tick become flat candles.
    pub fn ingest(&mut self, tick: Tick) -> CandleUpdate {
        if !self.forming {
            if self.series.is_empty() {
                // No price yet to carry forward: the first tick seeds the series.
                self.align_to(tick.ts);
                self.open_candle(tick.price);
            } else if self.advance_to(tick.ts) == 0 {
                // A tick before the next open never rewinds history.
                let prior_close = self.series.last().expect("history exists").close;
                self.open_candle(prior_close);
            }
            self.forming = true;
            self.apply(tick);
            return CandleUpdate::Opened;
        }

        if tick.ts >= self.current_open_ts + self.interval_secs {
            let closed = self.series.last().expect("forming candle exists");
            self.advance_to(tick.ts);
            self.apply(tick);
            return CandleUpdate::Rolled { closed };
        }

        self.apply(tick);
        CandleUpdate::Updated
    }

    /// Move the clock to `ts`: open a flat candle at the last close for every
    /// interval from the next one up to the one containing `ts`, leaving the last
    /// of them as the forming candle. Returns how many candles were opened (0 when
    /// `ts` is still inside the forming interval, or before any price exists).
    ///
    /// Heartbeats call this so a quiet market keeps advancing in time. A gap longer
    /// than [`MAX_GAP_FILL`] intervals is skipped: one candle opens at `ts`.
    pub fn advance_to(&mut self, ts: i64) -> usize {
        let Some(last) = self.series.last() else {
            return 0;
        };
        let next = if self.forming {
            self.current_open_ts + self.interval_secs
        } else {
            self.current_open_ts
        };
        if ts < next {
            return 0;
        }
        let intervals = (ts - next) / self.interval_secs + 1;
        let first = if intervals > MAX_GAP_FILL {
            intervals - 1
        } else {
            0
        };
        for k in first..intervals {
            self.current_open_ts = next + k * self.interval_secs;
            self.open_candle(last.close);
        }
        self.forming = true;
        (intervals - first) as usize
    }

    /// Advance `current_open_ts` to the interval containing `ts`. Used only to
    /// place the very first candle; later gaps go through [`advance_to`](Self::advance_to).
    ///
    /// Computed rather than walked. A chart built from no history opens at 0, so a
    /// first tick bearing a real epoch timestamp sits ~1.8 billion intervals away --
    /// stepping there one interval at a time cost 3.5s per chart construction.
    fn align_to(&mut self, ts: i64) {
        if ts < self.current_open_ts + self.interval_secs {
            return;
        }
        let elapsed = ts - self.current_open_ts;
        self.current_open_ts += (elapsed / self.interval_secs) * self.interval_secs;
    }

    /// Push a fresh candle seeded at `open` (high = low = close = open, vol 0).
    fn open_candle(&mut self, open: f64) {
        self.series.push(Candle {
            ts: self.current_open_ts,
            open,
            high: open,
            low: open,
            close: open,
            volume: 0.0,
        });
    }

    /// Fold `tick` into the forming candle: update OHLCV, then route the size to
    /// buy/sell volume by aggressor side.
    fn apply(&mut self, tick: Tick) {
        let mut c = self.series.last().expect("forming candle exists");
        c.high = c.high.max(tick.price);
        c.low = c.low.min(tick.price);
        c.close = tick.price;
        c.volume += tick.size;
        self.series.update_last(c);

        match tick.side {
            Some(Side::Buy) => self.series.add_flow_last(tick.size, 0.0),
            Some(Side::Sell) => self.series.add_flow_last(0.0, tick.size),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(close: f64) -> CandleSeries {
        let mut s = CandleSeries::new();
        s.push(Candle {
            ts: 0,
            open: close,
            high: close,
            low: close,
            close,
            volume: 0.0,
        });
        s
    }

    fn tick(ts: i64, price: f64, size: f64) -> Tick {
        Tick {
            ts,
            price,
            size,
            side: None,
        }
    }

    #[test]
    fn from_history_has_no_forming_candle_until_first_tick() {
        let b = CandleBuilder::from_history(history(100.0), 60);
        assert_eq!(b.current(), None);
        assert_eq!(b.series().len(), 1);
    }

    #[test]
    fn first_tick_opens_a_candle_seeded_from_prior_close() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        let upd = b.ingest(tick(60, 101.0, 10.0));
        assert_eq!(upd, CandleUpdate::Opened);
        assert_eq!(b.series().len(), 2);
        assert_eq!(
            b.current(),
            Some(Candle {
                ts: 60,
                open: 100.0, // prior close
                high: 101.0,
                low: 100.0,
                close: 101.0,
                volume: 10.0,
            })
        );
    }

    #[test]
    fn ticks_update_current_candle_ohlcv() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        assert_eq!(b.ingest(tick(60, 101.0, 10.0)), CandleUpdate::Opened);
        assert_eq!(b.ingest(tick(63, 99.0, 5.0)), CandleUpdate::Updated);
        assert_eq!(b.ingest(tick(66, 102.0, 2.0)), CandleUpdate::Updated);

        let c = b.current().unwrap();
        assert_eq!(c.open, 100.0);
        assert_eq!(c.high, 102.0); // max tick price (and open)
        assert_eq!(c.low, 99.0); // min tick price
        assert_eq!(c.close, 102.0); // last tick price
        assert_eq!(c.volume, 17.0); // sum of sizes
    }

    #[test]
    fn crossing_interval_boundary_closes_and_appends() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(tick(60, 101.0, 10.0));
        b.ingest(tick(63, 99.0, 5.0));
        b.ingest(tick(66, 102.0, 2.0));

        let upd = b.ingest(tick(120, 103.0, 1.0));
        let closed = Candle {
            ts: 60,
            open: 100.0,
            high: 102.0,
            low: 99.0,
            close: 102.0,
            volume: 17.0,
        };
        assert_eq!(upd, CandleUpdate::Rolled { closed });

        assert_eq!(b.series().len(), 3); // history + closed + new forming
        assert_eq!(b.series().get(1), Some(closed)); // closed candle persisted
        assert_eq!(
            b.current(),
            Some(Candle {
                ts: 120,
                open: 102.0, // prior close
                high: 103.0,
                low: 102.0,
                close: 103.0,
                volume: 1.0,
            })
        );
    }

    #[test]
    fn empty_builder_seeds_first_candle_from_first_tick() {
        let mut b = CandleBuilder::new(60, 60);
        assert_eq!(b.ingest(tick(60, 50.0, 3.0)), CandleUpdate::Opened);
        let c = b.current().unwrap();
        assert_eq!(c.open, 50.0); // no prior close -> first tick price
        assert_eq!(c.close, 50.0);
        assert_eq!(c.volume, 3.0);
    }

    #[test]
    fn ohlcv_invariants_hold_over_a_tick_sequence() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        // Deterministic zig-zag of prices across several intervals.
        let mut price: f64 = 100.0;
        for k in 0..600i64 {
            price += if k % 3 == 0 { 1.5 } else { -1.0 };
            b.ingest(tick(60 + k, price.max(1.0), 1.0));
        }
        for c in b.series().iter() {
            assert!(c.high >= c.open, "high<open: {c:?}");
            assert!(c.high >= c.close, "high<close: {c:?}");
            assert!(c.low <= c.open, "low>open: {c:?}");
            assert!(c.low <= c.close, "low>close: {c:?}");
            assert!(c.high >= c.low, "high<low: {c:?}");
            assert!(c.volume >= 0.0, "negative volume: {c:?}");
        }
    }

    // --- order flow ----------------------------------------------------------

    fn sided(ts: i64, price: f64, size: f64, side: Side) -> Tick {
        Tick {
            ts,
            price,
            size,
            side: Some(side),
        }
    }

    #[test]
    fn current_flow_is_none_before_first_tick() {
        let b = CandleBuilder::from_history(history(100.0), 60);
        assert_eq!(b.current_flow(), None);
    }

    #[test]
    fn buy_and_sell_volume_accumulate_by_side() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(sided(60, 101.0, 10.0, Side::Buy));
        b.ingest(sided(63, 99.0, 4.0, Side::Sell));
        b.ingest(sided(66, 102.0, 6.0, Side::Buy));

        let f = b.current_flow().unwrap();
        assert_eq!(f.buy_volume, 16.0);
        assert_eq!(f.sell_volume, 4.0);
        assert_eq!(f.delta(), 12.0);
        // Total volume still accumulates everything.
        assert_eq!(b.current().unwrap().volume, 20.0);
    }

    #[test]
    fn unsided_tick_counts_volume_but_not_flow() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(sided(60, 101.0, 10.0, Side::Buy));
        b.ingest(tick(63, 100.0, 5.0)); // side: None

        let f = b.current_flow().unwrap();
        assert_eq!(f.buy_volume, 10.0);
        assert_eq!(f.sell_volume, 0.0);
        assert_eq!(b.current().unwrap().volume, 15.0);
    }

    #[test]
    fn rollover_preserves_closed_candle_flow() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(sided(60, 101.0, 10.0, Side::Buy));
        b.ingest(sided(63, 99.0, 4.0, Side::Sell));
        b.ingest(sided(66, 102.0, 6.0, Side::Buy));

        b.ingest(sided(120, 103.0, 5.0, Side::Buy)); // rolls over

        // The closed candle (index 1) keeps its flow stats.
        assert_eq!(b.series().buy_volume()[1], 16.0);
        assert_eq!(b.series().sell_volume()[1], 4.0);
        // The new forming candle starts fresh.
        let f = b.current_flow().unwrap();
        assert_eq!(f.buy_volume, 5.0);
        assert_eq!(f.sell_volume, 0.0);
    }

    #[test]
    fn cumulative_delta_sums_across_candles() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(sided(60, 101.0, 10.0, Side::Buy));
        b.ingest(sided(63, 99.0, 4.0, Side::Sell)); // candle delta +6
        b.ingest(sided(120, 103.0, 5.0, Side::Buy)); // rolls; new candle delta +5
        assert_eq!(b.cumulative_delta(), 11.0);
    }

    /// A chart built from no history starts at `current_open_ts = 0`, so the first
    /// real tick is ~1.8 billion intervals away. Walking there one interval at a
    /// time stalls every chart construction; the answer is one division.
    #[test]
    fn first_tick_from_empty_history_does_not_walk_the_epoch() {
        let start = std::time::Instant::now();
        let mut b = CandleBuilder::from_history(CandleSeries::new(), 1);
        b.ingest(tick(1_789_683_298, 100.0, 5.0));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "aligning to a real epoch timestamp took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn alignment_floors_to_the_containing_interval() {
        let mut b = CandleBuilder::from_history(CandleSeries::new(), 60);
        b.ingest(tick(1_789_683_298, 100.0, 5.0));
        // 1_789_683_298 = 60 * 29_828_054 + 58
        assert_eq!(b.current().unwrap().ts, 1_789_683_240);
    }

    #[test]
    fn a_tick_before_the_open_time_does_not_rewind_the_series() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        // history ends at ts 0, so the next candle opens at 60
        b.ingest(tick(30, 101.0, 5.0));
        assert_eq!(b.current().unwrap().ts, 60);
    }

    #[test]
    fn a_non_positive_interval_is_clamped_rather_than_looping_forever() {
        let start = std::time::Instant::now();
        let mut b = CandleBuilder::from_history(CandleSeries::new(), 0);
        b.ingest(tick(100, 100.0, 5.0));
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(b.current().unwrap().ts, 100);
    }

    // --- time-linear series: quiet intervals become flat candles ----------------

    fn flat(ts: i64, price: f64) -> Candle {
        Candle {
            ts,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: 0.0,
        }
    }

    #[test]
    fn a_tick_after_quiet_intervals_fills_them_with_flat_candles() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(tick(60, 101.0, 10.0));
        let closed = b.current().unwrap();

        // Nothing trades at 120 or 180; the next trade lands in the 240 interval.
        let upd = b.ingest(tick(250, 103.0, 4.0));
        assert_eq!(upd, CandleUpdate::Rolled { closed });

        let s = b.series();
        assert_eq!(s.len(), 5); // history, 60, flat 120, flat 180, 240
        assert_eq!(s.get(2), Some(flat(120, 101.0)));
        assert_eq!(s.get(3), Some(flat(180, 101.0)));
        assert_eq!(
            b.current(),
            Some(Candle {
                ts: 240,
                open: 101.0,
                high: 103.0,
                low: 101.0,
                close: 103.0,
                volume: 4.0,
            })
        );
        // Flat candles carry no order flow.
        assert_eq!(&s.buy_volume()[2..4], &[0.0, 0.0]);
        assert_eq!(&s.sell_volume()[2..4], &[0.0, 0.0]);
    }

    #[test]
    fn advance_to_extends_a_quiet_series_up_to_now() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(tick(60, 101.0, 10.0));

        assert_eq!(b.advance_to(185), 2); // opens 120 and 180
        assert_eq!(b.series().len(), 4);
        assert_eq!(b.current(), Some(flat(180, 101.0)));

        // A trade in the same interval updates that flat candle in place.
        assert_eq!(b.ingest(tick(190, 99.0, 2.0)), CandleUpdate::Updated);
        assert_eq!(b.series().len(), 4);
        let c = b.current().unwrap();
        assert_eq!((c.open, c.low, c.close, c.volume), (101.0, 99.0, 99.0, 2.0));
    }

    #[test]
    fn advance_to_inside_the_forming_interval_changes_nothing() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        b.ingest(tick(60, 101.0, 10.0));
        let before = b.clone();
        assert_eq!(b.advance_to(119), 0);
        assert_eq!(b, before);
    }

    #[test]
    fn advance_to_without_any_price_does_nothing() {
        let mut b = CandleBuilder::new(60, 0);
        assert_eq!(b.advance_to(600), 0);
        assert!(b.series().is_empty());
        assert_eq!(b.current(), None);
    }

    #[test]
    fn advance_from_history_opens_a_flat_forming_candle() {
        let mut b = CandleBuilder::from_history(history(100.0), 60);
        assert_eq!(b.advance_to(60), 1);
        assert_eq!(b.current(), Some(flat(60, 100.0)));
        assert_eq!(b.ingest(tick(70, 101.0, 3.0)), CandleUpdate::Updated);
        assert_eq!(b.series().len(), 2);
    }

    #[test]
    fn a_gap_longer_than_the_fill_cap_is_skipped_not_filled() {
        let start = std::time::Instant::now();
        let mut b = CandleBuilder::from_history(history(100.0), 1);
        b.ingest(tick(1, 100.0, 1.0));
        b.ingest(tick(MAX_GAP_FILL * 10, 101.0, 1.0));
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(b.series().len(), 3); // history, ts 1, and the new candle
        assert_eq!(b.current().unwrap().ts, MAX_GAP_FILL * 10);
    }
}
