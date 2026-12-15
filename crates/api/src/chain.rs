//! What the database holds, bucket by bucket: each bucket's start time and SOL/USD price, the newest slot
//! (`as_of`) and the oldest retained bucket, and how a wall-clock window resolves to buckets.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{params::Window, time::iso8601};

/// Slots per storage bucket: `intDiv(slot, 9000)` in the `agg_token_*_hourly` views.
pub(crate) const BUCKET_SLOTS: u64 = 9_000;

/// The longest window the API serves; buckets older than it are never read.
pub(crate) const MAX_WINDOW_SECS: i64 = 2_592_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bucket {
    pub(crate) epoch: u32,
    /// Block time of the first block produced in the bucket.
    pub(crate) start_time: i64,
    /// Average of the per-block SOL/USD stamps, carried forward from the previous bucket when no
    /// block of this one is stamped.
    pub(crate) sol_usd: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct AsOf {
    pub(crate) slot: u64,
    pub(crate) time: i64,
}

/// The oldest bucket still covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Coverage {
    pub(crate) epoch: u32,
    pub(crate) bucket: u64,
    pub(crate) time: i64,
}

#[derive(Clone, Debug)]
pub(crate) struct Chain {
    pub(crate) as_of: AsOf,
    pub(crate) coverage: Coverage,
    /// Every bucket from `max(coverage, as_of - MAX_WINDOW)` to the one holding `as_of`.
    pub(crate) buckets: BTreeMap<u64, Bucket>,
}

/// A window resolved to whole buckets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Resolved {
    pub(crate) window: Window,
    pub(crate) first_bucket: u64,
    pub(crate) last_bucket: u64,
    pub(crate) first_epoch: u32,
    pub(crate) last_epoch: u32,
    pub(crate) start_time: i64,
    pub(crate) as_of: AsOf,
    pub(crate) partial: bool,
}

/// The contract's `Window` object.
#[derive(Serialize)]
pub(crate) struct WindowJson {
    requested: &'static str,
    first_slot: u64,
    last_slot: u64,
    start_time: String,
    end_time: String,
    covered_seconds: i64,
    partial: bool,
}

/// The contract's `AsOf` object.
#[derive(Serialize)]
pub(crate) struct AsOfJson {
    slot: u64,
    time: String,
}

impl From<AsOf> for AsOfJson {
    fn from(a: AsOf) -> Self {
        Self {
            slot: a.slot,
            time: iso8601(a.time),
        }
    }
}

impl Chain {
    /// The whole buckets whose start time falls in `[as_of - window, as_of]`, the newest bucket
    /// always included (it holds `as_of`). `None` only when the index holds no bucket at all.
    pub(crate) fn resolve(&self, window: Window) -> Option<Resolved> {
        let last_bucket = self.as_of.slot / BUCKET_SLOTS;
        let from = self.as_of.time - window.seconds();
        let (&first_bucket, first) = self
            .buckets
            .range(..=last_bucket)
            .find(|(_, b)| b.start_time >= from)
            .or_else(|| self.buckets.range(..=last_bucket).next_back())?;
        let last = self.buckets.get(&last_bucket).unwrap_or(first);
        Some(Resolved {
            window,
            first_bucket,
            last_bucket,
            first_epoch: first.epoch,
            last_epoch: last.epoch,
            start_time: first.start_time,
            as_of: self.as_of,
            partial: self.coverage.time > from,
        })
    }

    /// The window's buckets and their SOL/USD prices, as two arrays for SQL `transform`.
    pub(crate) fn prices(&self, r: &Resolved) -> (Vec<u64>, Vec<f64>) {
        self.buckets
            .range(r.first_bucket..=r.last_bucket)
            .map(|(&id, b)| (id, b.sol_usd))
            .unzip()
    }

    /// Adds or replaces buckets read from `blocks`, drops the ones no window can reach any more,
    /// and fills unpriced buckets from the previous one.
    pub(crate) fn merge(&mut self, fresh: impl IntoIterator<Item = (u64, Bucket)>) {
        self.buckets.extend(fresh);
        let keep_from = self.as_of.time - MAX_WINDOW_SECS;
        let cov = self.coverage.bucket;
        self.buckets
            .retain(|&id, b| id >= cov && b.start_time >= keep_from);
        let mut last = 0.0;
        for b in self.buckets.values_mut() {
            if b.sol_usd > 0.0 {
                last = b.sol_usd;
            } else {
                b.sol_usd = last;
            }
        }
    }
}

impl Resolved {
    pub(crate) fn first_slot(&self) -> u64 {
        self.first_bucket * BUCKET_SLOTS
    }

    pub(crate) fn json(&self) -> WindowJson {
        WindowJson {
            requested: self.window.name(),
            first_slot: self.first_slot(),
            last_slot: self.as_of.slot,
            start_time: iso8601(self.start_time),
            end_time: iso8601(self.as_of.time),
            covered_seconds: (self.as_of.time - self.start_time).max(0),
            partial: self.partial,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A synthetic chain: `n` buckets from bucket 1000, each `secs` long, epoch 7, price 100.
    pub(crate) fn chain(n: u64, secs: i64) -> Chain {
        let t0 = 1_000_000;
        let buckets: BTreeMap<u64, Bucket> = (0..n)
            .map(|i| {
                (
                    1_000 + i,
                    Bucket {
                        epoch: 7,
                        start_time: t0 + i as i64 * secs,
                        sol_usd: 100.0,
                    },
                )
            })
            .collect();
        let last = 1_000 + n - 1;
        Chain {
            as_of: AsOf {
                slot: last * BUCKET_SLOTS + 4_000,
                time: t0 + (n as i64 - 1) * secs + secs / 2,
            },
            coverage: Coverage {
                epoch: 7,
                bucket: 1_000,
                time: t0,
            },
            buckets,
        }
    }

    #[test]
    fn whole_buckets_inside_the_window() {
        // 100 buckets of 1,800 s; as_of sits 900 s into the last one.
        let c = chain(100, 1_800);
        let r = c.resolve(Window::H1).expect("buckets");
        // [as_of - 3600, as_of] holds the starts of the last two buckets only.
        assert_eq!((r.first_bucket, r.last_bucket), (1_098, 1_099));
        assert_eq!(r.as_of.time - r.start_time, 2_700);
        assert!(!r.partial);
        assert_eq!(r.first_slot(), 1_098 * BUCKET_SLOTS);
        let r = c.resolve(Window::H24).expect("buckets");
        // 86,400 / 1,800 = 48 starts strictly after as_of - 24h, plus the one at 900 s past it.
        assert_eq!(r.first_bucket, 1_099 - 47);
        assert!(!r.partial);
        assert_eq!(c.prices(&r).0.len(), 48);
    }

    #[test]
    fn short_history_is_partial() {
        let c = chain(10, 1_800);
        let r = c.resolve(Window::D7).expect("buckets");
        assert_eq!(r.first_bucket, 1_000);
        assert!(r.partial);
        assert_eq!(r.json().covered_seconds, 9 * 1_800 + 900);
    }

    #[test]
    fn the_newest_bucket_is_always_included() {
        // One bucket that started 2 h before as_of (a stalled chain): 1h still answers with it.
        let mut c = chain(1, 0);
        c.as_of.time += 7_200;
        let r = c.resolve(Window::H1).expect("buckets");
        assert_eq!((r.first_bucket, r.last_bucket), (1_000, 1_000));
    }

    #[test]
    fn unpriced_buckets_take_the_previous_price() {
        let mut c = chain(3, 1_800);
        let mut b = c.buckets[&1_002];
        b.sol_usd = 0.0;
        c.merge([(1_002, b)]);
        assert_eq!(c.buckets[&1_002].sol_usd, 100.0);
    }
}
