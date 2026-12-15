//! Every ClickHouse read the API makes. Each one is bounded by epoch partitions and the sort key
//! prefix (`(epoch, token, bucket)` for the atlas rollups, `slot` for the raw tables) and carries
//! `max_execution_time`. Values only ever reach SQL as bound parameters.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use clickhouse::{Client, Row, error::Error};
use serde::Deserialize;

use crate::chain::{BUCKET_SLOTS, Bucket, Coverage};

/// Seconds a query triggered by a request may run.
pub(crate) const REQUEST_QUERY_SECS: &str = "5";
/// Seconds a background aggregate (a whole window's ranking) may run.
pub(crate) const BACKGROUND_QUERY_SECS: &str = "60";
/// Largest query text: room for every mint of a busy window.
const MAX_QUERY_BYTES: &str = "16777216";

#[derive(Clone)]
pub(crate) struct Store {
    client: Client,
}

/// The window bounds every windowed read takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    pub(crate) first_epoch: u32,
    pub(crate) last_epoch: u32,
    pub(crate) first_bucket: u64,
    pub(crate) last_bucket: u64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct BucketRow {
    pub(crate) bucket: u64,
    pub(crate) epoch: u32,
    pub(crate) start_time: i64,
    pub(crate) last_slot: u64,
    pub(crate) last_time: i64,
    pub(crate) sol_usd: f64,
}

/// Non-wash and wash volume in USD of one token (or one bucket).
#[derive(Debug, Row, Deserialize)]
pub(crate) struct VolumeRow<K> {
    pub(crate) key: K,
    pub(crate) volume_usd: f64,
    pub(crate) wash_usd: f64,
}

#[derive(Debug, Default, Row, Deserialize)]
pub(crate) struct ArbAggRow<K> {
    pub(crate) key: K,
    pub(crate) arbs: u64,
    pub(crate) searchers: u64,
    pub(crate) sol_usd: f64,
    pub(crate) stable_micro: i64,
    pub(crate) legs2: u64,
    pub(crate) legs3: u64,
    pub(crate) legs4p: u64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct PoolCountRow {
    pub(crate) token: String,
    pub(crate) pools: u64,
    pub(crate) dexes: u64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct PoolRow {
    pub(crate) pool: String,
    pub(crate) dex: String,
    pub(crate) swaps: u64,
    pub(crate) volume_usd: f64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct ArbRow {
    pub(crate) signature: String,
    pub(crate) slot: u64,
    pub(crate) profit: i64,
    pub(crate) profit_mint: String,
    pub(crate) sol_price_usd: f64,
    pub(crate) leg_count: u32,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct KeyCount<K> {
    pub(crate) key: K,
    pub(crate) n: u64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct KeyUsd {
    pub(crate) key: String,
    pub(crate) usd: f64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct LeaderClient {
    pub(crate) identity: String,
    pub(crate) client: String,
}

#[derive(Debug, Row, Deserialize)]
struct SlotTime {
    slot: u64,
    time: i64,
}

#[derive(Debug, Row, Deserialize)]
struct CoverageRow {
    epoch: u32,
    bucket: u64,
}

/// The `WITH` clause binding the window's bucket ids and SOL/USD prices: `px(bucket)` prices one
/// bucket's lamports.
pub(crate) const PRICES: &str = "WITH ? AS pb, ? AS pp";
pub(crate) const PX: &str = "transform(bucket, pb, pp, 0.)";

/// What a token filter binds.
pub(crate) enum Tokens<'a> {
    One(&'a str),
    Any(&'a [String]),
}

impl Tokens<'_> {
    fn clause(&self) -> &'static str {
        match self {
            Self::One(_) => "token = ?",
            Self::Any(_) => "token IN ?",
        }
    }

    fn bind(&self, q: clickhouse::query::Query) -> clickhouse::query::Query {
        match self {
            Self::One(t) => q.bind(*t),
            Self::Any(ts) => q.bind(*ts),
        }
    }
}

impl Store {
    pub(crate) fn new(client: Client) -> Self {
        Self { client }
    }

    pub(crate) fn query(&self, sql: &str, secs: &str) -> clickhouse::query::Query {
        self.client
            .query(sql)
            .with_option("max_execution_time", secs)
            // Mint lists are bound inline: past ~5,500 mints a query outgrows the 256 KiB default.
            .with_option("max_query_size", MAX_QUERY_BYTES)
    }

    /// The oldest retained bucket: the first bucket of the oldest epoch partition of the volume
    /// rollup, timed by its first block. `None` before anything was written.
    pub(crate) async fn coverage(&self) -> Result<Option<Coverage>, Error> {
        let row = timed(
            "coverage",
            self.query(
                "SELECT epoch, bucket FROM agg_token_hourly
                 WHERE epoch = (SELECT min(epoch) FROM agg_token_hourly)
                 ORDER BY bucket LIMIT 1",
                REQUEST_QUERY_SECS,
            )
            .fetch_optional::<CoverageRow>(),
        )
        .await?;
        let Some(row) = row else { return Ok(None) };
        let start = row.bucket * BUCKET_SLOTS;
        let time = timed(
            "coverage_time",
            self.query(
                "SELECT slot, assumeNotNull(block_time) AS time FROM blocks
                 WHERE slot BETWEEN ? AND ? AND block_time IS NOT NULL
                 ORDER BY slot LIMIT 1",
                REQUEST_QUERY_SECS,
            )
            .bind(start)
            .bind(start + BUCKET_SLOTS - 1)
            .fetch_optional::<SlotTime>(),
        )
        .await?;
        Ok(time.map(|t| Coverage {
            epoch: row.epoch,
            bucket: row.bucket,
            time: t.time,
        }))
    }

    /// The newest slot with a block time, and that time: the boot-time `as_of`.
    pub(crate) async fn newest_block(&self) -> Result<Option<(u64, i64)>, Error> {
        let row = timed(
            "newest_block",
            self.query(
                "SELECT slot, assumeNotNull(block_time) AS time FROM blocks
                 WHERE epoch = (SELECT max(epoch) FROM blocks) AND block_time IS NOT NULL
                 ORDER BY slot DESC LIMIT 1",
                REQUEST_QUERY_SECS,
            )
            .fetch_optional::<SlotTime>(),
        )
        .await?;
        Ok(row.map(|r| (r.slot, r.time)))
    }

    /// The first slot at or after `from_slot` whose block time is at or after `from_time`: where
    /// the bucket index starts at boot. Scans `blocks` from `from_slot` once.
    pub(crate) async fn first_slot_since(
        &self,
        from_slot: u64,
        from_time: i64,
    ) -> Result<u64, Error> {
        timed(
            "first_slot_since",
            self.query(
                "SELECT min(slot) FROM blocks WHERE slot >= ? AND block_time >= ?",
                BACKGROUND_QUERY_SECS,
            )
            .bind(from_slot)
            .bind(from_time)
            .fetch_one::<u64>(),
        )
        .await
    }

    /// Per bucket from the one holding `from_slot`: epoch, first block time, newest slot and its
    /// time, mean SOL/USD stamp (0 when no block is stamped).
    pub(crate) async fn buckets(
        &self,
        from_slot: u64,
    ) -> Result<Vec<(u64, Bucket, u64, i64)>, Error> {
        let rows = timed(
            "buckets",
            self.query(
                "SELECT intDiv(slot, 9000) AS bucket, any(epoch) AS epoch,
                        argMin(assumeNotNull(block_time), slot) AS start_time,
                        max(slot) AS last_slot, argMax(assumeNotNull(block_time), slot) AS last_time,
                        ifNotFinite(avgIf(sol_price_usd, sol_price_usd > 0), 0.) AS sol_usd
                 FROM blocks WHERE slot >= ? AND block_time IS NOT NULL
                 GROUP BY bucket ORDER BY bucket",
                BACKGROUND_QUERY_SECS,
            )
            .bind(from_slot / BUCKET_SLOTS * BUCKET_SLOTS)
            .fetch_all::<BucketRow>(),
        )
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let b = Bucket {
                    epoch: r.epoch,
                    start_time: r.start_time,
                    sol_usd: r.sol_usd,
                };
                (r.bucket, b, r.last_slot, r.last_time)
            })
            .collect())
    }

    /// Non-wash and wash USD volume per token over the window, the tokens at or above `floor`
    /// only. SOL legs are priced at their bucket's price.
    pub(crate) async fn volume_by_token(
        &self,
        s: Span,
        prices: &(Vec<u64>, Vec<f64>),
        floor: f64,
    ) -> Result<Vec<VolumeRow<String>>, Error> {
        let sql = volume_sql("token", "", "HAVING volume_usd >= ?");
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed(
            "volume_by_token",
            bind_span(q.bind(&prices.0).bind(&prices.1), s)
                .bind(floor)
                .fetch_all(),
        )
        .await
    }

    /// Non-wash and wash USD volume of each of `tokens` over the window, and of all the others
    /// together under no token.
    pub(crate) async fn volume_split(
        &self,
        s: Span,
        prices: &(Vec<u64>, Vec<f64>),
        tokens: &[String],
    ) -> Result<Vec<VolumeRow<String>>, Error> {
        let sql = volume_sql("if(token IN ?, token, '')", "", "");
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed(
            "volume_split",
            bind_span(q.bind(&prices.0).bind(&prices.1).bind(tokens), s).fetch_all(),
        )
        .await
    }

    /// One token's USD volume, grouped by `token` (at most one row) or by `bucket`.
    pub(crate) async fn token_volume<K>(
        &self,
        group: &str,
        s: Span,
        prices: &(Vec<u64>, Vec<f64>),
        mint: &str,
    ) -> Result<Vec<VolumeRow<K>>, Error>
    where
        K: for<'b> Deserialize<'b>,
    {
        let sql = volume_sql(group, "AND token = ?", "");
        let q = self.query(&sql, REQUEST_QUERY_SECS);
        timed(
            "token_volume",
            bind_span(q.bind(&prices.0).bind(&prices.1), s)
                .bind(mint)
                .fetch_all(),
        )
        .await
    }

    /// Arb aggregates per `group` (`token` or `bucket`) for the given tokens.
    pub(crate) async fn arbs<K>(
        &self,
        group: &str,
        s: Span,
        tokens: Tokens<'_>,
        background: bool,
    ) -> Result<Vec<ArbAggRow<K>>, Error>
    where
        K: for<'b> Deserialize<'b>,
    {
        let sql = format!(
            "SELECT {group} AS key, countMerge(arbs) AS arbs, uniqMerge(searchers) AS searchers,
                    sumMerge(profit_sol_usd) AS sol_usd, sumMerge(profit_stable) AS stable_micro,
                    sumMerge(legs2) AS legs2, sumMerge(legs3) AS legs3, sumMerge(legs4p) AS legs4p
             FROM agg_token_arb_hourly
             WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? AND {}
             GROUP BY key",
            tokens.clause()
        );
        let secs = if background {
            BACKGROUND_QUERY_SECS
        } else {
            REQUEST_QUERY_SECS
        };
        let q = bind_span(self.query(&sql, secs), s);
        timed("arbs", tokens.bind(q).fetch_all()).await
    }

    /// Distinct identified pools and DEX labels per token over the window.
    pub(crate) async fn pool_counts(
        &self,
        s: Span,
        tokens: &[String],
    ) -> Result<Vec<PoolCountRow>, Error> {
        let q = self.query(
            "SELECT token, uniqExact(pool) AS pools, uniqExact(dex) AS dexes
             FROM agg_token_pool_hourly
             WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? AND token IN ? AND pool != ''
             GROUP BY token",
            BACKGROUND_QUERY_SECS,
        );
        timed("pool_counts", bind_span(q, s).bind(tokens).fetch_all()).await
    }

    /// Every identified pool of one token over the window, with its swaps and USD volume (wash
    /// included: the pool rollup has no wash split).
    pub(crate) async fn pools(
        &self,
        s: Span,
        prices: &(Vec<u64>, Vec<f64>),
        mint: &str,
    ) -> Result<Vec<PoolRow>, Error> {
        let sql = format!(
            "{PRICES}
             SELECT pool, dex, sum(swaps) AS swaps,
                    sum(toFloat64(sol) / 1e9 * {PX} + toFloat64(usd) / 1e6) AS volume_usd
             FROM (SELECT pool, toString(dex) AS dex, bucket, countMerge(swaps) AS swaps,
                          sumMerge(sol_vol) AS sol, sumMerge(usd_vol) AS usd
                   FROM agg_token_pool_hourly
                   WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? AND token = ? AND pool != ''
                   GROUP BY pool, dex, bucket)
             GROUP BY pool, dex"
        );
        let q = self.query(&sql, REQUEST_QUERY_SECS);
        timed(
            "pools",
            bind_span(q.bind(&prices.0).bind(&prices.1), s)
                .bind(mint)
                .fetch_all(),
        )
        .await
    }

    /// Whether the mint has a counted swap leg or an arb anywhere in retained history.
    pub(crate) async fn token_exists(&self, mint: &str) -> Result<bool, Error> {
        let n = timed(
            "token_exists",
            self.query(
                "SELECT (SELECT count() FROM (SELECT 1 FROM agg_token_hourly WHERE token = ? LIMIT 1))
                      + (SELECT count() FROM (SELECT 1 FROM agg_token_arb_hourly WHERE token = ? LIMIT 1))",
                REQUEST_QUERY_SECS,
            )
            .bind(mint)
            .bind(mint)
            .fetch_one::<u64>(),
        )
        .await?;
        Ok(n > 0)
    }

    /// The token's newest arbs, newest first, read only from the buckets that hold them.
    pub(crate) async fn latest_arbs(
        &self,
        mint: &str,
        limit: usize,
    ) -> Result<Vec<(ArbRow, i64)>, Error> {
        let per_bucket = timed(
            "latest_arbs_buckets",
            self.query(
                "SELECT bucket AS key, countMerge(arbs) AS n FROM agg_token_arb_hourly
                 WHERE token = ? GROUP BY bucket ORDER BY bucket DESC",
                REQUEST_QUERY_SECS,
            )
            .bind(mint)
            .fetch_all::<KeyCount<u64>>(),
        )
        .await?;
        let mut buckets = Vec::new();
        let mut seen = 0;
        for b in per_bucket {
            if seen >= limit as u64 {
                break;
            }
            seen += b.n;
            buckets.push(b.key);
        }
        if buckets.is_empty() {
            return Ok(Vec::new());
        }
        // One slot range per bucket, so the primary key skips the buckets in between.
        let ranges = vec!["slot BETWEEN ? AND ?"; buckets.len()].join(" OR ");
        let sql = format!(
            "SELECT signature, slot, profit, profit_mint, sol_price_usd, leg_count
             FROM arbs FINAL WHERE ({ranges}) AND token = ?
             ORDER BY slot DESC, signature DESC LIMIT ?"
        );
        let mut q = self.query(&sql, REQUEST_QUERY_SECS);
        for b in &buckets {
            q = q
                .bind(b * BUCKET_SLOTS)
                .bind(b * BUCKET_SLOTS + BUCKET_SLOTS - 1);
        }
        let arbs: Vec<ArbRow> =
            timed("latest_arbs", q.bind(mint).bind(limit as u64).fetch_all()).await?;
        let slots: Vec<u64> = arbs.iter().map(|a| a.slot).collect();
        let times = self.block_times(&slots).await?;
        Ok(arbs
            .into_iter()
            .filter_map(|a| match times.get(&a.slot) {
                Some(&t) => Some((a, t)),
                None => {
                    tracing::warn!(slot = a.slot, "arb in a slot with no block time, left out");
                    None
                }
            })
            .collect())
    }

    /// The block time of each slot; a slot without one is absent.
    pub(crate) async fn block_times(&self, slots: &[u64]) -> Result<HashMap<u64, i64>, Error> {
        Ok(timed(
            "block_times",
            self.query(
                "SELECT slot, any(assumeNotNull(block_time)) AS time FROM blocks
                 WHERE slot IN ? AND block_time IS NOT NULL GROUP BY slot",
                REQUEST_QUERY_SECS,
            )
            .bind(slots)
            .fetch_all::<SlotTime>(),
        )
        .await?
        .into_iter()
        .map(|r| (r.slot, r.time))
        .collect())
    }

    /// Distinct produced slots per leader over `[first_slot, last_slot]`.
    pub(crate) async fn leader_slots(
        &self,
        first_slot: u64,
        last_slot: u64,
    ) -> Result<Vec<KeyCount<String>>, Error> {
        timed(
            "leader_slots",
            self.query(
                "SELECT leader AS key, uniqExact(slot) AS n FROM blocks
                 WHERE slot BETWEEN ? AND ? GROUP BY leader",
                BACKGROUND_QUERY_SECS,
            )
            .bind(first_slot)
            .bind(last_slot)
            .fetch_all(),
        )
        .await
    }

    /// Every arb token over `[first_slot, last_slot]`.
    pub(crate) async fn arb_tokens(
        &self,
        first_slot: u64,
        last_slot: u64,
    ) -> Result<Vec<String>, Error> {
        timed(
            "arb_tokens",
            self.query(
                "SELECT DISTINCT token FROM arbs WHERE slot BETWEEN ? AND ? AND token != ''",
                BACKGROUND_QUERY_SECS,
            )
            .bind(first_slot)
            .bind(last_slot)
            .fetch_all(),
        )
        .await
    }

    /// Each validator's client over a wall-clock span: the client its snapshots reported most
    /// within the span, falling back to its newest snapshot.
    pub(crate) async fn leader_clients(
        &self,
        first_epoch: u32,
        last_epoch: u32,
        from_time: i64,
        to_time: i64,
    ) -> Result<Vec<LeaderClient>, Error> {
        timed(
            "leader_clients",
            self.query(
                "SELECT identity, argMax(client, (n, last_ts)) AS client
                 FROM (SELECT identity, client, countIf(ts BETWEEN ? AND ?) AS n, max(ts) AS last_ts
                       FROM validator_snapshots
                       WHERE epoch BETWEEN ? AND ? AND client != ''
                       GROUP BY identity, client)
                 GROUP BY identity",
                BACKGROUND_QUERY_SECS,
            )
            .bind(from_time.max(0) as u64)
            .bind(to_time.max(0) as u64)
            // The epoch before the window too: a leader's latest snapshot may predate it.
            .bind(first_epoch.saturating_sub(1))
            .bind(last_epoch)
            .fetch_all(),
        )
        .await
    }
}

fn volume_sql(group: &str, token_filter: &str, having: &str) -> String {
    format!(
        "{PRICES}
         SELECT {group} AS key,
                sum(toFloat64(sol - wsol) / 1e9 * {PX} + toFloat64(usd - wusd) / 1e6) AS volume_usd,
                sum(toFloat64(wsol) / 1e9 * {PX} + toFloat64(wusd) / 1e6) AS wash_usd
         FROM (SELECT token, bucket, sumMerge(sol_vol) AS sol, sumMerge(usd_vol) AS usd,
                      sumMerge(wash_sol_vol) AS wsol, sumMerge(wash_usd_vol) AS wusd
               FROM agg_token_hourly
               WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? {token_filter}
               GROUP BY token, bucket)
         GROUP BY key {having}"
    )
}

pub(crate) fn bind_span(q: clickhouse::query::Query, s: Span) -> clickhouse::query::Query {
    q.bind(s.first_epoch)
        .bind(s.last_epoch)
        .bind(s.first_bucket)
        .bind(s.last_bucket)
}

/// Runs a read and logs how long it took.
pub(crate) async fn timed<T>(
    what: &'static str,
    f: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    let t = Instant::now();
    let out = f.await;
    let ms = t.elapsed().as_secs_f64() * 1e3;
    tracing::debug!(query = what, ms, ok = out.is_ok(), "clickhouse");
    if t.elapsed() > Duration::from_secs(1) {
        tracing::info!(query = what, ms, "slow clickhouse read");
    }
    out
}
