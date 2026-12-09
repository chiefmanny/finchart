//! Market data for [finchart](https://github.com/chiefmanny/finchart): the data
//! types a chart is drawn from, and the one path they are filled through. No
//! rendering or viewport logic lives here, and the crate has no dependencies.
//!
//! - [`CandleSeries`]: columnar OHLCV plus aggressive buy/sell volume per candle,
//!   with a block index ([`CandleSeries::range_summary`]) so summaries of long
//!   runs cost about the same as short ones.
//! - [`OrderBook`]: a Level 2 book keyed by integer price ticks.
//! - [`LiquidityHeatmap`]: a bounded history of the book, per side.
//! - [`MarketEvent`] → [`ChartState`]: the neutral feed boundary. Trades fold into
//!   the forming candle, depth events into the book, heartbeats advance the clock.
//!   A line-based text format ([`parse_events`], [`serialize_events`]) records and
//!   replays any source exactly.
//! - [`Timeline`]: a recording plus the state folded to a point in it, with
//!   checkpoints so seeking back is cheap.
//! - [`generate`], [`events`], [`scenario`]: seeded synthetic data.
//!
//! ```
//! use finchart_market::{parse_events, CandleSeries, ChartState};
//!
//! // One-second candles, a 0.01 tick, a 64-column heatmap, 32 recent trades.
//! let mut state = ChartState::from_history(CandleSeries::new(), 1, 0.01, Some(64), 32);
//! let recording = "\
//! S 100 99.99:50|100.01:40
//! T 100 100.01 3 B
//! T 100 100.02 2 B
//! T 101 100.00 4 S
//! H 102
//! ";
//! for event in parse_events(recording) {
//!     state.apply(&event);
//! }
//! assert_eq!(state.series().len(), 3); // 100, 101, and a flat candle at 102
//! assert_eq!(state.cumulative_delta(), 1.0); // 5 bought − 4 sold
//! assert!((state.best_bid().unwrap() - 99.99).abs() < 1e-9); // stored as price ticks
//! ```

#![warn(missing_docs)]

mod candle;
mod depth;
mod event;
mod heatmap;
mod live;
mod rng;
mod scenario;
mod state;
mod summary;
mod synth;
mod timeline;
#[cfg(test)]
mod timeline_tests;

pub use candle::{Candle, CandleSeries, RangeSummary};
pub use depth::{BestBidAsk, BookSide, DepthLevel, DepthSnapshot, DepthUpdate, OrderBook};
pub use event::{parse_event, parse_events, serialize_event, serialize_events, MarketEvent};
pub use heatmap::LiquidityHeatmap;
pub use live::{CandleBuilder, CandleUpdate, Flow, Side, Tick, MAX_GAP_FILL};
pub use scenario::{scenario, ScenarioConfig, ScenarioKind, ScenarioStep};
pub use state::{replay_events, ApplyResult, ChartState, Checkpoint};
pub use synth::{
    events, generate, ticks, DepthConfig, DepthDelta, DepthGen, EventConfig, EventSource,
    GenConfig, LiveConfig, TickStream,
};
pub use timeline::{Timeline, DEFAULT_CHECKPOINT_SPACING, DEFAULT_MAX_CHECKPOINTS};

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
