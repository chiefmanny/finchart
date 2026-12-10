//! A two-level block index over a [`CandleSeries`](crate::CandleSeries): per block
//! of [`L1`] candles, and per block of [`L2`] candles, the min low, max high and
//! summed volume / buy / sell. A range query reads whole blocks and scans only
//! its ragged edges, so summarizing `k` candles costs about `2·L1 + k/L2` steps
//! instead of `k`. That keeps a zoomed-out frame (LOD aggregation, autoscale) and
//! the session's cumulative delta independent of how many candles they cover.
//!
//! Only **sealed** blocks are indexed: blocks that end before the last candle.
//! Only the last candle ever changes (the forming one), so a sealed block never
//! does: a push seals at most one block of each level (amortized ~1 step per
//! candle), and mutating the last candle costs nothing. An L1 entry is the
//! in-order fold of its candles and an L2 entry the in-order fold of its L1
//! entries, so the index is a pure function of the columns.

/// Candles per first-level block.
pub(crate) const L1: usize = 64;
/// Candles per second-level block (`L1` first-level blocks).
pub(crate) const L2: usize = L1 * L1;

/// The extremes and volume totals of a run of candles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeSummary {
    /// Lowest low (`+∞` when the run is empty).
    pub low: f64,
    /// Highest high (`−∞` when the run is empty).
    pub high: f64,
    /// Summed volume.
    pub volume: f64,
    /// Summed aggressive buy volume.
    pub buy_volume: f64,
    /// Summed aggressive sell volume.
    pub sell_volume: f64,
}

impl RangeSummary {
    /// The summary of no candles: the identity of [`merge`](Self::merge).
    pub const EMPTY: RangeSummary = RangeSummary {
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
        volume: 0.0,
        buy_volume: 0.0,
        sell_volume: 0.0,
    };

    /// Fold `other` (the run that follows this one) into this summary.
    pub fn merge(&mut self, other: &RangeSummary) {
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
        self.volume += other.volume;
        self.buy_volume += other.buy_volume;
        self.sell_volume += other.sell_volume;
    }

    /// Buy volume minus sell volume.
    pub fn delta(&self) -> f64 {
        self.buy_volume - self.sell_volume
    }
}

impl Default for RangeSummary {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// The columns a summary is folded from.
pub(crate) struct Columns<'a> {
    pub low: &'a [f64],
    pub high: &'a [f64],
    pub volume: &'a [f64],
    pub buy: &'a [f64],
    pub sell: &'a [f64],
}

impl Columns<'_> {
    fn len(&self) -> usize {
        self.low.len()
    }

    /// The in-order fold of candles `start..end` onto `acc`.
    fn fold(&self, start: usize, end: usize, acc: &mut RangeSummary) {
        for i in start..end {
            acc.low = acc.low.min(self.low[i]);
            acc.high = acc.high.max(self.high[i]);
            acc.volume += self.volume[i];
            acc.buy_volume += self.buy[i];
            acc.sell_volume += self.sell[i];
        }
    }
}

/// Sealed block summaries; `l1[b]` covers candles `b·L1 .. (b+1)·L1` and
/// `l2[b]` candles `b·L2 .. (b+1)·L2`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SummaryIndex {
    l1: Vec<RangeSummary>,
    l2: Vec<RangeSummary>,
}

/// Blocks of `size` that end before the last of `n` candles.
fn sealed(n: usize, size: usize) -> usize {
    n.saturating_sub(1) / size
}

impl SummaryIndex {
    /// Bring the index in line with `cols` after its length changed (a push or a
    /// truncation): drop blocks that are no longer sealed, seal the new ones.
    pub(crate) fn sync_len(&mut self, cols: &Columns) {
        let n = cols.len();
        let (want1, want2) = (sealed(n, L1), sealed(n, L2));
        self.l1.truncate(want1);
        self.l2.truncate(want2);
        while self.l1.len() < want1 {
            let b = self.l1.len();
            let mut s = RangeSummary::EMPTY;
            cols.fold(b * L1, (b + 1) * L1, &mut s);
            self.l1.push(s);
        }
        while self.l2.len() < want2 {
            let b = self.l2.len();
            let mut s = RangeSummary::EMPTY;
            for blk in &self.l1[b * L1..(b + 1) * L1] {
                s.merge(blk);
            }
            self.l2.push(s);
        }
    }

    /// The summary of candles `start..end` (empty when `start >= end`).
    pub(crate) fn query(&self, cols: &Columns, start: usize, end: usize) -> RangeSummary {
        let end = end.min(cols.len());
        let mut acc = RangeSummary::EMPTY;
        if start >= end {
            return acc;
        }
        let has1 = |i: usize| i + L1 <= end && i / L1 < self.l1.len();
        let has2 = |i: usize| i + L2 <= end && i / L2 < self.l2.len();
        // Ragged head up to the next L1 boundary.
        let mut i = start;
        let head = end.min(i.next_multiple_of(L1));
        cols.fold(i, head, &mut acc);
        i = head;
        // Sealed L1 blocks up to an L2 boundary, sealed L2 blocks, sealed L1 blocks.
        while !i.is_multiple_of(L2) && has1(i) {
            acc.merge(&self.l1[i / L1]);
            i += L1;
        }
        while has2(i) {
            acc.merge(&self.l2[i / L2]);
            i += L2;
        }
        while has1(i) {
            acc.merge(&self.l1[i / L1]);
            i += L1;
        }
        // Ragged tail (at most the unsealed last block plus a partial one).
        cols.fold(i, end, &mut acc);
        acc
    }

    /// Bytes held by the block summaries.
    pub(crate) fn bytes(&self) -> usize {
        std::mem::size_of_val(self.l1.as_slice()) + std::mem::size_of_val(self.l2.as_slice())
    }
}
