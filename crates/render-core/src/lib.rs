//! Backend-agnostic chart geometry for
//! [finchart](https://github.com/chiefmanny/finchart): which candles are visible,
//! how they fit the screen, and where a price or a candle lands on it. It knows
//! [`finchart_market`]'s data but nothing about any renderer.
//!
//! - [`Viewport`]: an index window over a series, with pure, clamped
//!   [`pan`](Viewport::pan) / [`zoom`](Viewport::zoom) / [`tail`](Viewport::tail).
//! - [`cull`]: a zero-copy [`CulledView`] of the visible columns.
//! - [`aggregate`]: display-resolution level of detail. More candles than columns
//!   become OHLC [`Bar`]s that keep the true open, high, low, close and volume;
//!   long buckets read the series' block index, so a zoomed-out frame costs about
//!   the same at a million candles as at ten thousand.
//! - [`PriceScale`] / [`TimeScale`]: value ↔ row/column mapping.
//!
//! ```
//! use finchart_market::{generate, GenConfig};
//! use finchart_render::{aggregate, cull, Viewport};
//!
//! let series = generate(&GenConfig {
//!     seed: 1,
//!     count: 100_000,
//!     start_ts: 1_700_000_000,
//!     interval_secs: 60,
//!     start_price: 100.0,
//!     volatility: 0.02,
//!     drift: 0.0,
//! });
//! let view = cull(&series, &Viewport::full(series.len()));
//! let bars = aggregate(&view, 40); // 100,000 candles → 40 bars
//! assert_eq!(bars.len(), 40);
//! let (low, high) = view.price_extent().unwrap();
//! assert!(bars.iter().all(|b| b.low >= low && b.high <= high));
//! ```

#![warn(missing_docs)]

mod aggregate;
mod scale;
mod viewport;

pub use aggregate::{aggregate, Bar};
pub use scale::{PriceScale, TimeScale};
pub use viewport::{cull, CulledView, Viewport, MIN_CANDLES};

/// The README's examples, compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;
