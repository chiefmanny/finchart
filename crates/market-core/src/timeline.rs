//! [`Timeline`]: a recording, a [`ChartState`] folded to a point in it, and
//! checkpoints that make seeking backwards cheap.
//!
//! Seeking to time `t` leaves exactly the state a fresh fold gives when it applies
//! events from the start until the first one stamped after `t` (recordings are in
//! time order, but a late print is handled the same way a fresh pass handles it).
//! Seeking forward folds on from the current point; seeking back restores the
//! latest checkpoint that a fresh fold to `t` would pass through, then folds
//! forward from there, so it re-applies at most one checkpoint spacing of events
//! instead of the whole session.

use crate::event::MarketEvent;
use crate::state::{ChartState, Checkpoint};

/// Events between checkpoints, to start with.
pub const DEFAULT_CHECKPOINT_SPACING: usize = 2_000;
/// Most checkpoints kept; past this, every other one is dropped and the spacing
/// doubles, so memory stays bounded on any session length.
pub const DEFAULT_MAX_CHECKPOINTS: usize = 128;

/// A checkpoint taken after `applied` events, all stamped at or before
/// `prefix_max_ts`.
#[derive(Debug, Clone)]
struct Mark {
    applied: usize,
    prefix_max_ts: i64,
    state: Checkpoint,
}

/// A recording plus the chart state folded to a point in it.
#[derive(Debug, Clone)]
pub struct Timeline {
    events: Vec<MarketEvent>,
    state: ChartState,
    /// Events folded into `state`.
    applied: usize,
    /// The latest timestamp among the applied events.
    prefix_max_ts: i64,
    /// The time the state was last folded to.
    target: i64,
    /// Checkpoints in `applied` order; the first is the initial state.
    marks: Vec<Mark>,
    spacing: usize,
    max_marks: usize,
    /// Events the last [`seek`](Self::seek) applied (a diagnostic).
    last_seek_applied: usize,
}

impl Timeline {
    /// A timeline over `events`, starting from `initial` with nothing applied.
    pub fn new(initial: ChartState, events: Vec<MarketEvent>) -> Self {
        let first = Mark {
            applied: 0,
            prefix_max_ts: i64::MIN,
            state: initial.checkpoint(),
        };
        Self {
            events,
            state: initial,
            applied: 0,
            prefix_max_ts: i64::MIN,
            target: i64::MIN,
            marks: vec![first],
            spacing: DEFAULT_CHECKPOINT_SPACING,
            max_marks: DEFAULT_MAX_CHECKPOINTS,
            last_seek_applied: 0,
        }
    }

    /// Use a different checkpoint `spacing` (events, ≥ 1) and cap (`max`, ≥ 2).
    pub fn with_checkpoints(mut self, spacing: usize, max: usize) -> Self {
        self.spacing = spacing.max(1);
        self.max_marks = max.max(2);
        self
    }

    /// The chart state at the current point.
    pub fn state(&self) -> &ChartState {
        &self.state
    }

    /// Every event in the recording.
    pub fn events(&self) -> &[MarketEvent] {
        &self.events
    }

    /// How many events are folded into [`state`](Self::state).
    pub fn applied(&self) -> usize {
        self.applied
    }

    /// Checkpoints currently held (including the initial state).
    pub fn checkpoint_count(&self) -> usize {
        self.marks.len()
    }

    /// How many events the last [`seek`](Self::seek) applied.
    pub fn last_seek_applied(&self) -> usize {
        self.last_seek_applied
    }

    /// Add events to the end (a recording that is still being written).
    pub fn append(&mut self, events: impl IntoIterator<Item = MarketEvent>) {
        self.events.extend(events);
    }

    /// Fold to time `ts`: afterwards the state is what a fresh fold of every
    /// event before the first one stamped after `ts` gives.
    pub fn seek(&mut self, ts: i64) {
        if ts < self.target {
            // The latest checkpoint a fresh fold to `ts` passes through: every
            // event before it is stamped at or before `ts`.
            let i = self.marks.partition_point(|m| m.prefix_max_ts <= ts);
            let mark = &self.marks[i.saturating_sub(1)];
            if mark.applied < self.applied {
                self.state.restore(&mark.state);
                self.applied = mark.applied;
                self.prefix_max_ts = mark.prefix_max_ts;
            }
        }
        self.target = ts;
        let before = self.applied;
        while let Some(ev) = self.events.get(self.applied) {
            if ev.ts() > ts {
                break;
            }
            self.state.apply(ev);
            self.applied += 1;
            self.prefix_max_ts = self.prefix_max_ts.max(ev.ts());
            self.maybe_checkpoint();
        }
        self.last_seek_applied = self.applied - before;
    }

    /// Take a checkpoint on each new multiple of the spacing, thinning old ones
    /// when there are too many.
    fn maybe_checkpoint(&mut self) {
        let newest = self.marks.last().map_or(0, |m| m.applied);
        if !self.applied.is_multiple_of(self.spacing) || self.applied <= newest {
            return;
        }
        self.marks.push(Mark {
            applied: self.applied,
            prefix_max_ts: self.prefix_max_ts,
            state: self.state.checkpoint(),
        });
        if self.marks.len() > self.max_marks {
            let wider = self.spacing * 2;
            self.marks.retain(|m| m.applied.is_multiple_of(wider));
            self.spacing = wider;
        }
    }
}
