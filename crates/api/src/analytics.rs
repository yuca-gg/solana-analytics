//! The window's arbs looked at several ways: per trading app, one by one, added up, per market, by
//! how they landed (`landing`) and per searcher (`searchers`). Every view counts the same arbs as
//! `/schedulers`: those whose token is long tail. `/arbs/feed` (`feed`) reads and labels its arbs
//! with the same queries.

use std::collections::{BTreeMap, HashMap};

use clickhouse::{Row, error::Error, query::Query};
use serde::{Deserialize, Serialize};

use crate::{
    chain::{BUCKET_SLOTS, Chain, Resolved},
    feed::{SwapLeg, trade_route},
    landing::{Landing, landing},
    longtail::Reason,
    params::{SOL_MINT, STABLE_MINTS, is_base_mint},
    searchers::{Searchers, searcher_list},
    state::{client_name, pct, round2},
    store::{BACKGROUND_QUERY_SECS, KeyUsd, PRICES, PX, Span, Store, VolumeRow, bind_span, timed},
    time::iso8601,
};

/// How many of the largest searchers are served.
const TOP_SEARCHERS: usize = 25;

/// Lower edges in USD of the size bands after the first, which starts at 0.
pub(crate) const SIZE_EDGES: [f64; 6] = [0.01, 0.1, 1.0, 10.0, 100.0, 1_000.0];
/// Lower edges of the trigger-distance bands after the first, which starts at 1.
pub(crate) const DISTANCE_EDGES: [u32; 4] = [2, 4, 11, 51];
/// The searcher counts whose share of the arb value is reported.
const SEARCHER_TOPS: [usize; 6] = [1, 5, 10, 25, 50, 100];
const TOP_TOKENS: usize = 5;

/// The arbs of a window whose token passes the filter, one row each, with `usd` valued as the arb
/// rollup values it: SOL at the arb's own price stamp, stablecoins at 1 USD. Binds as
/// `ArbScope::bind` does.
macro_rules! arbs_where {
    ($token_filter:literal) => {
        concat!(
            "(SELECT *, multiIf(profit_mint = ?, profit / 1e9 * sol_price_usd,
                                profit_mint IN ?, profit / 1e6, 0.) AS usd
              FROM arbs FINAL
              WHERE epoch BETWEEN ? AND ? AND slot BETWEEN ? AND ? AND ",
            $token_filter,
            ")"
        )
    };
}
pub(crate) const LONG_TAIL_ARBS: &str = arbs_where!("token != '' AND token NOT IN ?");
/// Every arb `LONG_TAIL_ARBS` leaves out.
const OTHER_ARBS: &str = arbs_where!("(token = '' OR token IN ?)");

/// What `TopArbRow` reads of an arb.
const ARB_COLUMNS: &str = "signature, slot, token, profit, profit_mint, usd, sol_price_usd,
                    (base_fee + priority_fee + jito_tip) / 1e9 * sol_price_usd AS cost_usd,
                    leg_count, pools, arrayMap(v -> splitByChar('@', v)[1], route) AS venues,
                    leg_mint_in, leg_mint_out, trigger_sig, trigger_gap, trigger_app, leader";

/// Which arbs count: a slot range, less the arbs on tokens that are not long tail.
#[derive(Clone, Copy)]
pub(crate) struct ArbScope<'a> {
    /// The epochs and buckets the slots fall in.
    pub(crate) span: Span,
    pub(crate) first_slot: u64,
    pub(crate) last_slot: u64,
    pub(crate) excluded: &'a [String],
}

impl ArbScope<'_> {
    pub(crate) fn bind(&self, q: Query) -> Query {
        q.bind(SOL_MINT)
            .bind(&STABLE_MINTS[..])
            .bind(self.span.first_epoch)
            .bind(self.span.last_epoch)
            .bind(self.first_slot)
            .bind(self.last_slot)
            .bind(self.excluded)
    }
}

/// Arbs of one bucket, size band and distance band, with or without a Jito tip.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct CellRow {
    pub(crate) bucket: u64,
    pub(crate) size_band: u32,
    /// 0 when the arb is not a back-run, else 1 + the distance band.
    pub(crate) distance: u32,
    /// 1 when the arbs paid a Jito tip.
    pub(crate) tipped: u8,
    pub(crate) arbs: u64,
    pub(crate) usd: f64,
    pub(crate) base_fee_usd: f64,
    pub(crate) priority_fee_usd: f64,
    pub(crate) jito_tip_usd: f64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct SearcherRow {
    pub(crate) fee_payer: String,
    pub(crate) arbs: u64,
    pub(crate) usd: f64,
    pub(crate) backrun_usd: f64,
    pub(crate) cost_usd: f64,
    /// How many of the arbs paid a Jito tip.
    pub(crate) tipped: u64,
    /// Distinct tokens of the arbs.
    pub(crate) tokens: u64,
    /// How many searchers the window has.
    pub(crate) searchers: u64,
}

/// The arbs on one token that is not long tail; `token` is empty when they traded base mints only.
#[derive(Debug, Row, Deserialize)]
struct OtherArbsRow {
    token: String,
    arbs: u64,
    usd: f64,
}

#[derive(Debug, Row, Deserialize)]
pub(crate) struct TopArbRow {
    pub(crate) signature: String,
    pub(crate) slot: u64,
    pub(crate) token: String,
    profit: i64,
    profit_mint: String,
    usd: f64,
    pub(crate) sol_price_usd: f64,
    cost_usd: f64,
    leg_count: u32,
    /// The distinct pools, sorted: not in leg order.
    pub(crate) pools: Vec<String>,
    venues: Vec<String>,
    pub(crate) leg_mint_in: Vec<String>,
    pub(crate) leg_mint_out: Vec<String>,
    /// Empty when the arb is not a back-run.
    pub(crate) trigger_sig: String,
    trigger_gap: u32,
    /// The app `arbs` has for the trigger's fee wallet, empty when it has none.
    trigger_app: String,
    pub(crate) leader: String,
}

#[derive(Debug, Row, Deserialize)]
struct MarketPoolRow {
    pool: String,
    token: String,
    arbs: u64,
    usd: f64,
    pool_count: u64,
}

#[derive(Debug, Row, Deserialize)]
struct PairRow {
    buy: String,
    sell: String,
    arbs: u64,
    usd: f64,
}

/// What is known of a pool: its DEX, and the tokens it trades against a base mint (empty when
/// only its arbs are known).
#[derive(Debug, Row, Deserialize)]
pub(crate) struct PoolLabel {
    pool: String,
    dex: String,
    tokens: Vec<String>,
}

/// Back-runs on one token; `app` is empty when no app's trade triggered them.
#[derive(Debug, Row, Deserialize)]
struct BackrunRow {
    app: String,
    token: String,
    arbs: u64,
    usd: f64,
}

#[derive(Debug, Row, Deserialize)]
struct AppVolumeRow {
    app: String,
    /// Empty for the tokens not asked for by name.
    token: String,
    trades: u64,
    volume_usd: f64,
}

#[derive(Debug, Row, Deserialize)]
struct ArbApp {
    signature: String,
    app: String,
}

impl Store {
    async fn arb_cells(&self, scope: ArbScope<'_>) -> Result<Vec<CellRow>, Error> {
        let sql = format!(
            "SELECT intDiv(slot, {BUCKET_SLOTS}) AS bucket,
                    toUInt32(arrayCount(e -> usd >= e, ?)) AS size_band,
                    toUInt32(if(trigger_sig = '', 0, 1 + arrayCount(e -> trigger_gap >= e, ?)))
                        AS distance,
                    jito_tip > 0 AS tipped, count() AS arbs, sum(usd) AS usd_sum,
                    sum(base_fee / 1e9 * sol_price_usd), sum(priority_fee / 1e9 * sol_price_usd),
                    sum(jito_tip / 1e9 * sol_price_usd)
             FROM {LONG_TAIL_ARBS} GROUP BY bucket, size_band, distance, tipped"
        );
        let q = self
            .query(&sql, BACKGROUND_QUERY_SECS)
            .bind(&SIZE_EDGES[..])
            .bind(&DISTANCE_EDGES[..]);
        timed("arb_cells", scope.bind(q).fetch_all()).await
    }

    /// The 100 fee payers with the most arb value, descending.
    async fn searchers(&self, scope: ArbScope<'_>) -> Result<Vec<SearcherRow>, Error> {
        let sql = format!(
            "SELECT fee_payer, count() AS arbs, sum(usd) AS total, sumIf(usd, trigger_sig != ''),
                    sum((base_fee + priority_fee + jito_tip) / 1e9 * sol_price_usd),
                    countIf(jito_tip > 0), uniqExact(token), count() OVER () AS searchers
             FROM {LONG_TAIL_ARBS} GROUP BY fee_payer ORDER BY total DESC, fee_payer LIMIT 100"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("searchers", scope.bind(q).fetch_all()).await
    }

    /// What each of `fee_payers` made from the arbs that are not long tail.
    async fn other_usd(
        &self,
        scope: ArbScope<'_>,
        fee_payers: &[&str],
    ) -> Result<Vec<KeyUsd>, Error> {
        let sql = format!(
            "SELECT fee_payer AS key, sum(usd) AS total FROM {OTHER_ARBS}
             WHERE fee_payer IN ? GROUP BY key"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("other_usd", scope.bind(q).bind(fee_payers).fetch_all()).await
    }

    /// The arbs that are not long tail, per token.
    async fn other_arbs(&self, scope: ArbScope<'_>) -> Result<Vec<OtherArbsRow>, Error> {
        let sql = format!(
            "SELECT token, count() AS arbs, sum(usd) AS total FROM {OTHER_ARBS} GROUP BY token"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("other_arbs", scope.bind(q).fetch_all()).await
    }

    async fn top_arbs(&self, scope: ArbScope<'_>) -> Result<Vec<TopArbRow>, Error> {
        let sql = format!(
            "SELECT {ARB_COLUMNS} FROM {LONG_TAIL_ARBS} ORDER BY usd DESC, signature LIMIT 100"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("top_arbs", scope.bind(q).fetch_all()).await
    }

    /// Every arb of the scope worth at least `min_usd`.
    pub(crate) async fn arbs_from(
        &self,
        scope: ArbScope<'_>,
        min_usd: f64,
    ) -> Result<Vec<TopArbRow>, Error> {
        let sql = format!("SELECT {ARB_COLUMNS} FROM {LONG_TAIL_ARBS} WHERE usd >= ?");
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("arbs_from", scope.bind(q).bind(min_usd).fetch_all()).await
    }

    /// The app whose trade triggered each of `arbs` (slots and signatures), where there is one.
    pub(crate) async fn apps_of(
        &self,
        span: Span,
        slots: &[u64],
        signatures: &[&str],
    ) -> Result<HashMap<String, String>, Error> {
        let q = self.query(
            "SELECT signature, app FROM app_backruns
             WHERE epoch BETWEEN ? AND ? AND slot IN ? AND signature IN ?",
            BACKGROUND_QUERY_SECS,
        );
        let rows: Vec<ArbApp> = timed(
            "apps_of",
            q.bind(span.first_epoch)
                .bind(span.last_epoch)
                .bind(slots)
                .bind(signatures)
                .fetch_all(),
        )
        .await?;
        Ok(rows.into_iter().map(|a| (a.signature, a.app)).collect())
    }

    /// The pools with the most arb value. `arbs.pools` holds each pool once and in sorted order,
    /// so an arb's value splits evenly over its distinct pools.
    async fn market_pools(&self, scope: ArbScope<'_>) -> Result<Vec<MarketPoolRow>, Error> {
        let sql = format!(
            "SELECT pool, argMax(token, (part, token)) AS top_token, sum(n) AS arbs,
                    sum(part) AS total, count() OVER () AS pool_count
             FROM (SELECT pool, token, count() AS n, sum(usd / length(pools)) AS part
                   FROM {LONG_TAIL_ARBS} ARRAY JOIN pools AS pool GROUP BY pool, token)
             GROUP BY pool ORDER BY total DESC, pool LIMIT 100"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("market_pools", scope.bind(q).fetch_all()).await
    }

    /// Two-leg arbs per DEX pair. Only the ones whose two legs are decoded, one buying the token
    /// and one selling it: `leg_count` also has arbs with a leg missing from the route.
    async fn dex_pairs(&self, scope: ArbScope<'_>) -> Result<Vec<PairRow>, Error> {
        let sql = format!(
            "SELECT splitByChar('@', route[indexOf(leg_mint_out, token)])[1] AS buy,
                    splitByChar('@', route[indexOf(leg_mint_in, token)])[1] AS sell,
                    count() AS arbs, sum(usd) AS total
             FROM {LONG_TAIL_ARBS}
             WHERE leg_count = 2 AND length(route) = 2
               AND has(leg_mint_out, token) AND has(leg_mint_in, token)
               AND indexOf(leg_mint_out, token) != indexOf(leg_mint_in, token)
             GROUP BY buy, sell ORDER BY total DESC, buy, sell"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("dex_pairs", scope.bind(q).fetch_all()).await
    }

    /// The DEX of each of `pools`, from the pool rollup. A pool only arbs traded is not there:
    /// its DEX is the one venue in the route of most of its arbs, unlabelled when several tie.
    pub(crate) async fn pool_labels(
        &self,
        scope: ArbScope<'_>,
        pools: &[String],
    ) -> Result<HashMap<String, PoolLabel>, Error> {
        let q = self.query(
            "SELECT pool, argMax(label, n) AS dex, groupUniqArray(token) AS tokens
             FROM (SELECT pool, toString(dex) AS label, token, countMerge(swaps) AS n
                   FROM agg_token_pool_hourly
                   WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? AND pool IN ?
                   GROUP BY pool, label, token)
             GROUP BY pool",
            BACKGROUND_QUERY_SECS,
        );
        let rows: Vec<PoolLabel> = timed(
            "pool_labels",
            bind_span(q, scope.span).bind(pools).fetch_all(),
        )
        .await?;
        let mut labels: HashMap<String, PoolLabel> =
            rows.into_iter().map(|l| (l.pool.clone(), l)).collect();
        let missing: Vec<&str> = pools
            .iter()
            .filter(|p| !labels.contains_key(*p))
            .map(String::as_str)
            .collect();
        if missing.is_empty() {
            return Ok(labels);
        }
        let sql = format!(
            "SELECT pool, any(venue) AS dex, CAST([], 'Array(String)') AS tokens
             FROM (SELECT pool, venue, count() AS n, max(n) OVER (PARTITION BY pool) AS most
                   FROM {LONG_TAIL_ARBS} ARRAY JOIN pools AS pool
                   ARRAY JOIN arrayDistinct(arrayMap(v -> splitByChar('@', v)[1], route)) AS venue
                   WHERE pool IN ? GROUP BY pool, venue)
             WHERE n = most GROUP BY pool HAVING count() = 1"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        let rows: Vec<PoolLabel> = timed(
            "pool_labels_from_arbs",
            scope.bind(q).bind(&missing).fetch_all(),
        )
        .await?;
        labels.extend(rows.into_iter().map(|l| (l.pool.clone(), l)));
        Ok(labels)
    }

    async fn backruns(&self, scope: ArbScope<'_>) -> Result<Vec<BackrunRow>, Error> {
        let sql = format!(
            "SELECT toString(app) AS app_name, token, count() AS arbs, sum(usd) AS total
             FROM (SELECT slot, signature, token, usd FROM {LONG_TAIL_ARBS}
                   WHERE trigger_sig != '') AS a
             ANY LEFT JOIN (SELECT slot, signature, app FROM app_backruns
                            WHERE epoch BETWEEN ? AND ?) AS b USING (slot, signature)
             GROUP BY app_name, token"
        );
        let q = scope.bind(self.query(&sql, BACKGROUND_QUERY_SECS));
        timed(
            "backruns",
            q.bind(scope.span.first_epoch)
                .bind(scope.span.last_epoch)
                .fetch_all(),
        )
        .await
    }

    /// Each app's long-tail trades and volume: a row per token in `named`, and one for the rest.
    async fn app_volumes(
        &self,
        scope: ArbScope<'_>,
        prices: &(Vec<u64>, Vec<f64>),
        named: &[&str],
    ) -> Result<Vec<AppVolumeRow>, Error> {
        let sql = format!(
            "{PRICES}
             SELECT toString(app) AS app_name, if(token IN ?, token, '') AS name,
                    sum(trades) AS n,
                    sum(toFloat64(sol_vol) / 1e9 * {PX} + toFloat64(usd_vol) / 1e6) AS volume_usd
             FROM agg_app_token_hourly
             WHERE epoch BETWEEN ? AND ? AND bucket BETWEEN ? AND ? AND token NOT IN ?
             GROUP BY app_name, name"
        );
        let q = self
            .query(&sql, BACKGROUND_QUERY_SECS)
            .bind(&prices.0)
            .bind(&prices.1)
            .bind(named);
        timed(
            "app_volumes",
            bind_span(q, scope.span).bind(scope.excluded).fetch_all(),
        )
        .await
    }
}

/// One window's answers, as served.
pub(crate) struct Analytics {
    pub(crate) apps: Apps,
    /// The 100 largest arbs.
    pub(crate) top_arbs: Vec<TopArb>,
    pub(crate) summary: ArbSummary,
    pub(crate) markets: Markets,
    pub(crate) landing: Landing,
    pub(crate) searchers: Searchers,
}

/// Computes the views of a window. `scope` leaves out its tokens that are not long tail, `reasons`
/// has why each is not (`None` while undecided), `unique_tokens` counts its long-tail arb tokens,
/// and `clients` has each leader's client.
pub(crate) async fn compute(
    store: &Store,
    chain: &Chain,
    r: &Resolved,
    scope: ArbScope<'_>,
    reasons: &HashMap<String, Option<Reason>>,
    unique_tokens: u64,
    clients: &HashMap<String, String>,
) -> Result<Analytics, Error> {
    let prices = chain.prices(r);
    // One read at a time, here and below: each can take hundreds of megabytes in ClickHouse.
    let cells = store.arb_cells(scope).await?;
    let searchers = store.searchers(scope).await?;
    let top = store.top_arbs(scope).await?;
    let pools = store.market_pools(scope).await?;
    let pairs = store.dex_pairs(scope).await?;
    let backruns = store.backruns(scope).await?;
    let others = store.other_arbs(scope).await?;
    let class_volumes = store
        .volume_split(scope.span, &prices, scope.excluded)
        .await?;
    let cost_bands = store.cost_bands(scope).await?;
    let programs = store.programs(scope).await?;

    let mut used: Vec<String> = top.iter().flat_map(|a| a.pools.iter().cloned()).collect();
    used.extend(pools.iter().map(|p| p.pool.clone()));
    used.sort_unstable();
    used.dedup();
    let slots: Vec<u64> = top.iter().map(|a| a.slot).collect();
    let signatures: Vec<&str> = top.iter().map(|a| a.signature.as_str()).collect();
    let triggers: Vec<&str> = top
        .iter()
        .map(|a| a.trigger_sig.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    let top_tokens = top_tokens(&backruns);
    let mut named: Vec<&str> = top_tokens
        .values()
        .flat_map(|rows| rows.iter().map(|t| t.token.as_str()))
        .collect();
    named.sort_unstable();
    named.dedup();
    let fee_payers: Vec<&str> = searchers.iter().map(|s| s.fee_payer.as_str()).collect();
    let labels = store.pool_labels(scope, &used).await?;
    let times = store.block_times(&slots).await?;
    let trades = store.legs_of(scope.span, &slots, &triggers).await?;
    let apps = store.apps_of(scope.span, &slots, &signatures).await?;
    let volumes = store.app_volumes(scope, &prices, &named).await?;
    let other_usd = store.other_usd(scope, &fee_payers).await?;
    let parts = store.searcher_parts(scope, &fee_payers).await?;

    let by_token_class = token_classes(tally(&cells, |_| true), reasons, &others, &class_volumes);
    let value_usd = tally(&cells, |_| true).1;
    let top_searchers = top_searchers(&searchers, &other_usd, value_usd);
    let summary = arb_summary(
        chain,
        r,
        &cells,
        &searchers,
        &top_searchers,
        by_token_class,
        unique_tokens,
    );
    Ok(Analytics {
        landing: landing(chain, r, &cells, &cost_bands),
        searchers: searcher_list(&searchers, top_searchers, &parts, programs, value_usd),
        markets: markets(pools, pairs, &labels, value_usd),
        summary,
        apps: app_list(
            &backruns,
            &top_tokens,
            &volumes,
            r.window.volume_floor_usd(),
        ),
        top_arbs: top_arbs(top, &times, &trades, &apps, &labels, clients),
    })
}

/// The contract's `ArbSummaryResponse`, less the window.
#[derive(Debug, Serialize)]
pub(crate) struct ArbSummary {
    bucket_slots: u64,
    totals: ArbTotals,
    series: Vec<ArbTimePoint>,
    by_size: Vec<SizeBand>,
    by_distance: Vec<DistanceBand>,
    searcher_concentration: Vec<SearcherShare>,
    top_searchers: Vec<TopSearcher>,
    by_token_class: Vec<TokenClassArbs>,
}

#[derive(Debug, Serialize)]
struct ArbTotals {
    arb_count: u64,
    arb_value_usd: f64,
    backrun_count: u64,
    backrun_value_usd: f64,
    unique_searchers: u64,
    unique_tokens: u64,
    base_fee_usd: f64,
    priority_fee_usd: f64,
    jito_tip_usd: f64,
}

#[derive(Debug, Serialize)]
struct ArbTimePoint {
    bucket_start_slot: u64,
    bucket_start_time: String,
    arb_count: u64,
    arb_value_usd: f64,
    backrun_value_usd: f64,
}

#[derive(Debug, Serialize)]
struct SizeBand {
    min_usd: f64,
    max_usd: Option<f64>,
    arb_count: u64,
    arb_value_usd: f64,
}

#[derive(Debug, Serialize)]
struct DistanceBand {
    min: u32,
    max: Option<u32>,
    arb_count: u64,
    arb_value_usd: f64,
}

#[derive(Debug, Serialize)]
struct SearcherShare {
    top: usize,
    arb_value_share: f64,
}

/// The contract's `TopSearcher`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct TopSearcher {
    address: String,
    arb_count: u64,
    arb_value_usd: f64,
    arb_value_share: f64,
    backrun_value_usd: f64,
    cost_usd: f64,
    all_arb_value_usd: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum TokenClass {
    LongTail,
    BaseOnly,
    Unclassified,
    #[serde(untagged)]
    NotLongTail(Reason),
}

#[derive(Debug, PartialEq, Serialize)]
struct TokenClassArbs {
    class: TokenClass,
    arb_count: u64,
    arb_value_usd: f64,
    volume_usd: Option<f64>,
}

/// Every arb of the window by its token's class: the long tail (its arbs and their value) first,
/// then the others by value. `volumes` has each excluded token's volume and, with no token, the
/// volume of all the others.
fn token_classes(
    (long_tail_arbs, long_tail_usd): (u64, f64),
    reasons: &HashMap<String, Option<Reason>>,
    others: &[OtherArbsRow],
    volumes: &[VolumeRow<String>],
) -> Vec<TokenClassArbs> {
    let class = |token: &str| match reasons.get(token) {
        None => TokenClass::LongTail,
        Some(None) => TokenClass::Unclassified,
        Some(&Some(reason)) => TokenClass::NotLongTail(reason),
    };
    let mut sums = vec![(TokenClass::LongTail, long_tail_arbs, long_tail_usd)];
    for o in others {
        let c = if o.token.is_empty() {
            TokenClass::BaseOnly
        } else {
            class(&o.token)
        };
        match sums.iter_mut().find(|s| s.0 == c) {
            Some(s) => {
                s.1 += o.arbs;
                s.2 += o.usd;
            }
            None => sums.push((c, o.arbs, o.usd)),
        }
    }
    sums[1..].sort_by(|a, b| b.2.total_cmp(&a.2));
    sums.into_iter()
        .filter(|s| s.1 > 0)
        .map(|(c, arb_count, usd)| TokenClassArbs {
            class: c,
            arb_count,
            arb_value_usd: round2(usd),
            volume_usd: (c != TokenClass::BaseOnly).then(|| {
                let of_class = volumes.iter().filter(|v| class(&v.key) == c);
                round2(of_class.map(|v| v.volume_usd).sum())
            }),
        })
        .collect()
}

/// Arbs and their USD value over the cells that pass `keep`.
pub(crate) fn tally(cells: &[CellRow], keep: impl Fn(&CellRow) -> bool) -> (u64, f64) {
    cells
        .iter()
        .filter(|c| keep(c))
        .fold((0, 0.0), |(n, usd), c| (n + c.arbs, usd + c.usd))
}

/// `searchers` as served; `other_usd` has what they made off the long tail.
pub(crate) fn top_searchers(
    searchers: &[SearcherRow],
    other_usd: &[KeyUsd],
    value_usd: f64,
) -> Vec<TopSearcher> {
    searchers
        .iter()
        .map(|s| {
            let other = other_usd.iter().find(|o| o.key == s.fee_payer);
            TopSearcher {
                address: s.fee_payer.clone(),
                arb_count: s.arbs,
                arb_value_usd: round2(s.usd),
                arb_value_share: pct(s.usd, value_usd),
                backrun_value_usd: round2(s.backrun_usd),
                cost_usd: round2(s.cost_usd),
                all_arb_value_usd: round2(s.usd + other.map_or(0.0, |o| o.usd)),
            }
        })
        .collect()
}

fn arb_summary(
    chain: &Chain,
    r: &Resolved,
    cells: &[CellRow],
    searchers: &[SearcherRow],
    top_searchers: &[TopSearcher],
    by_token_class: Vec<TokenClassArbs>,
    unique_tokens: u64,
) -> ArbSummary {
    let (arb_count, value_usd) = tally(cells, |_| true);
    let (backrun_count, backrun_value) = tally(cells, |c| c.distance > 0);
    let fee = |f: fn(&CellRow) -> f64| round2(cells.iter().map(f).sum());
    let mut by_bucket: HashMap<u64, (u64, f64, f64)> = HashMap::new();
    for c in cells {
        let b = by_bucket.entry(c.bucket).or_default();
        b.0 += c.arbs;
        b.1 += c.usd;
        if c.distance > 0 {
            b.2 += c.usd;
        }
    }
    ArbSummary {
        bucket_slots: BUCKET_SLOTS,
        totals: ArbTotals {
            arb_count,
            arb_value_usd: round2(value_usd),
            backrun_count,
            backrun_value_usd: round2(backrun_value),
            unique_searchers: searchers.first().map_or(0, |s| s.searchers),
            unique_tokens,
            base_fee_usd: fee(|c| c.base_fee_usd),
            priority_fee_usd: fee(|c| c.priority_fee_usd),
            jito_tip_usd: fee(|c| c.jito_tip_usd),
        },
        series: chain
            .buckets
            .range(r.first_bucket..=r.last_bucket)
            .map(|(&id, b)| {
                let (n, usd, backruns) = by_bucket.get(&id).copied().unwrap_or_default();
                ArbTimePoint {
                    bucket_start_slot: id * BUCKET_SLOTS,
                    bucket_start_time: iso8601(b.start_time),
                    arb_count: n,
                    arb_value_usd: round2(usd),
                    backrun_value_usd: round2(backruns),
                }
            })
            .collect(),
        by_size: (0..=SIZE_EDGES.len())
            .map(|i| {
                let (n, usd) = tally(cells, |c| c.size_band as usize == i);
                SizeBand {
                    min_usd: if i == 0 { 0.0 } else { SIZE_EDGES[i - 1] },
                    max_usd: SIZE_EDGES.get(i).copied(),
                    arb_count: n,
                    arb_value_usd: round2(usd),
                }
            })
            .collect(),
        by_distance: (0..=DISTANCE_EDGES.len())
            .map(|i| {
                let (n, usd) = tally(cells, |c| c.distance as usize == i + 1);
                DistanceBand {
                    min: if i == 0 { 1 } else { DISTANCE_EDGES[i - 1] },
                    max: DISTANCE_EDGES.get(i).map(|e| e - 1),
                    arb_count: n,
                    arb_value_usd: round2(usd),
                }
            })
            .collect(),
        searcher_concentration: SEARCHER_TOPS
            .iter()
            .map(|&top| SearcherShare {
                top,
                arb_value_share: pct(searchers.iter().take(top).map(|s| s.usd).sum(), value_usd),
            })
            .collect(),
        top_searchers: top_searchers.iter().take(TOP_SEARCHERS).cloned().collect(),
        by_token_class,
    }
}

/// The contract's `TopArb`.
#[derive(Debug, Serialize)]
pub(crate) struct TopArb {
    signature: String,
    pub(crate) slot: u64,
    time: String,
    mint: String,
    profit_mint: String,
    profit_atomic: String,
    profit_usd: f64,
    cost_usd: f64,
    legs: u32,
    pub(crate) route: Vec<Hop>,
    trigger_signature: Option<String>,
    trigger_distance: Option<u32>,
    trigger_route: Option<&'static str>,
    app: Option<String>,
    client: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Hop {
    pub(crate) dex: String,
    pub(crate) pool: Option<String>,
}

fn top_arbs(
    rows: Vec<TopArbRow>,
    times: &HashMap<u64, i64>,
    trades: &HashMap<String, Vec<SwapLeg>>,
    apps: &HashMap<String, String>,
    labels: &HashMap<String, PoolLabel>,
    clients: &HashMap<String, String>,
) -> Vec<TopArb> {
    let mut arbs: Vec<TopArb> = rows
        .into_iter()
        .filter_map(|a| {
            let Some(&time) = times.get(&a.slot) else {
                tracing::warn!(slot = a.slot, "arb in a slot with no block time, left out");
                return None;
            };
            let trade = trades.get(&a.trigger_sig).map_or(&[][..], Vec::as_slice);
            Some(TopArb::new(a, time, trade, apps, labels, clients))
        })
        .collect();
    // ClickHouse ranked the unrounded values; ties are broken on the served ones.
    arbs.sort_by(|a, b| {
        b.profit_usd
            .total_cmp(&a.profit_usd)
            .then_with(|| a.signature.cmp(&b.signature))
    });
    arbs
}

impl TopArb {
    pub(crate) fn new(
        a: TopArbRow,
        time: i64,
        trade: &[SwapLeg],
        apps: &HashMap<String, String>,
        labels: &HashMap<String, PoolLabel>,
        clients: &HashMap<String, String>,
    ) -> Self {
        let backrun = !a.trigger_sig.is_empty();
        Self {
            route: route(&a, labels),
            // `app_backruns` knows every app `arbs` does and more, but is filled an epoch at a time.
            app: apps
                .get(&a.signature)
                .cloned()
                .or_else(|| (!a.trigger_app.is_empty()).then_some(a.trigger_app)),
            client: client_name(clients.get(&a.leader).map(String::as_str)),
            signature: a.signature,
            slot: a.slot,
            time: iso8601(time),
            mint: a.token,
            profit_mint: a.profit_mint,
            profit_atomic: a.profit.to_string(),
            profit_usd: round2(a.usd),
            cost_usd: round2(a.cost_usd),
            legs: a.leg_count,
            trigger_signature: backrun.then_some(a.trigger_sig),
            trigger_distance: backrun.then_some(a.trigger_gap),
            trigger_route: trade_route(trade),
        }
    }
}

/// The arb's legs in execution order, each with its pool where that is certain. `arbs` has the
/// arb's pools as a sorted set, so a leg's pool is the one whose DEX and tokens fit it. With as
/// many pools as legs each pool has one leg, and the pools already placed narrow the others.
fn route(a: &TopArbRow, labels: &HashMap<String, PoolLabel>) -> Vec<Hop> {
    let mut fits: Vec<Vec<&str>> = a
        .venues
        .iter()
        .enumerate()
        .map(|(i, venue)| {
            let trades = |l: &PoolLabel, mint: Option<&String>| {
                l.tokens.is_empty() || mint.is_none_or(|m| is_base_mint(m) || l.tokens.contains(m))
            };
            a.pools
                .iter()
                .filter(|p| {
                    labels.get(*p).is_none_or(|l| {
                        l.dex == *venue
                            && trades(l, a.leg_mint_in.get(i))
                            && trades(l, a.leg_mint_out.get(i))
                    })
                })
                .map(String::as_str)
                .collect()
        })
        .collect();
    if a.pools.len() == a.venues.len() {
        loop {
            let before: usize = fits.iter().map(Vec::len).sum();
            for p in &a.pools {
                let sole = fits.iter().position(|f| f[..] == [p.as_str()]);
                let mut takers = (0..fits.len()).filter(|&i| fits[i].contains(&p.as_str()));
                let owner = sole.or_else(|| takers.next().filter(|_| takers.next().is_none()));
                if let Some(owner) = owner {
                    for (i, f) in fits.iter_mut().enumerate() {
                        f.retain(|q| (*q == p) == (i == owner));
                    }
                }
            }
            if fits.iter().map(Vec::len).sum::<usize>() == before {
                break;
            }
        }
    }
    a.venues
        .iter()
        .zip(&fits)
        .map(|(venue, fits)| Hop {
            dex: venue.clone(),
            pool: match fits[..] {
                [only] => Some(only.to_owned()),
                _ => None,
            },
        })
        .collect()
}

/// The contract's `MarketsResponse`, less the window.
#[derive(Debug, Serialize)]
pub(crate) struct Markets {
    pool_count: u64,
    pools: Vec<MarketPool>,
    two_leg_value_usd: f64,
    dex_pairs: Vec<DexPair>,
}

#[derive(Debug, Serialize)]
struct MarketPool {
    pool: String,
    dex: String,
    mint: String,
    arb_count: u64,
    arb_value_usd: f64,
    arb_value_share: f64,
}

#[derive(Debug, Serialize)]
struct DexPair {
    buy_dex: String,
    sell_dex: String,
    arb_count: u64,
    arb_value_usd: f64,
}

fn markets(
    pools: Vec<MarketPoolRow>,
    pairs: Vec<PairRow>,
    labels: &HashMap<String, PoolLabel>,
    total_usd: f64,
) -> Markets {
    Markets {
        pool_count: pools.first().map_or(0, |p| p.pool_count),
        two_leg_value_usd: round2(pairs.iter().map(|p| p.usd).sum()),
        pools: pools
            .into_iter()
            .map(|p| MarketPool {
                dex: labels
                    .get(&p.pool)
                    .map(|l| l.dex.clone())
                    .unwrap_or_default(),
                pool: p.pool,
                mint: p.token,
                arb_count: p.arbs,
                arb_value_usd: round2(p.usd),
                arb_value_share: pct(p.usd, total_usd),
            })
            .collect(),
        dex_pairs: pairs
            .into_iter()
            .map(|p| DexPair {
                buy_dex: p.buy,
                sell_dex: p.sell,
                arb_count: p.arbs,
                arb_value_usd: round2(p.usd),
            })
            .collect(),
    }
}

/// The contract's `AppListResponse`, less the window.
#[derive(Debug, Serialize)]
pub(crate) struct Apps {
    volume_floor_usd: f64,
    attributed_backrun_share: f64,
    apps: Vec<App>,
}

#[derive(Debug, Serialize)]
struct App {
    app: String,
    trades: u64,
    volume_usd: f64,
    volume_share: f64,
    backrun_count: u64,
    backrun_value_usd: f64,
    backrun_value_share: f64,
    leakage_rate: Option<f64>,
    top_tokens: Vec<AppToken>,
}

#[derive(Debug, Serialize)]
struct AppToken {
    mint: String,
    arb_value_usd: f64,
    volume_usd: f64,
}

/// Per app, its tokens with the most back-run value, descending.
fn top_tokens(backruns: &[BackrunRow]) -> BTreeMap<&str, Vec<&BackrunRow>> {
    let mut by: BTreeMap<&str, Vec<&BackrunRow>> = BTreeMap::new();
    for b in backruns.iter().filter(|b| !b.app.is_empty()) {
        by.entry(&b.app).or_default().push(b);
    }
    for rows in by.values_mut() {
        rows.sort_by(|a, b| b.usd.total_cmp(&a.usd).then_with(|| a.token.cmp(&b.token)));
        rows.truncate(TOP_TOKENS);
    }
    by
}

fn app_list(
    backruns: &[BackrunRow],
    top_tokens: &BTreeMap<&str, Vec<&BackrunRow>>,
    volumes: &[AppVolumeRow],
    floor: f64,
) -> Apps {
    #[derive(Default)]
    struct Sums {
        trades: u64,
        volume: f64,
        backruns: u64,
        value: f64,
    }
    let mut by: BTreeMap<&str, Sums> = BTreeMap::new();
    for v in volumes {
        let s = by.entry(&v.app).or_default();
        s.trades += v.trades;
        s.volume += v.volume_usd;
    }
    for b in backruns.iter().filter(|b| !b.app.is_empty()) {
        let s = by.entry(&b.app).or_default();
        s.backruns += b.arbs;
        s.value += b.usd;
    }
    let volume: f64 = by.values().map(|s| s.volume).sum();
    let value: f64 = by.values().map(|s| s.value).sum();
    let token_volume: HashMap<(&str, &str), f64> = volumes
        .iter()
        .map(|v| ((v.app.as_str(), v.token.as_str()), v.volume_usd))
        .collect();
    let mut apps: Vec<App> = by
        .into_iter()
        .map(|(app, s)| App {
            app: app.to_owned(),
            trades: s.trades,
            volume_usd: round2(s.volume),
            volume_share: pct(s.volume, volume),
            backrun_count: s.backruns,
            backrun_value_usd: round2(s.value),
            backrun_value_share: pct(s.value, value),
            leakage_rate: (round2(s.volume) >= floor)
                .then(|| (s.value / s.volume * 1e7).round() / 1e4),
            top_tokens: top_tokens
                .get(app)
                .into_iter()
                .flatten()
                .map(|t| AppToken {
                    mint: t.token.clone(),
                    arb_value_usd: round2(t.usd),
                    volume_usd: round2(
                        token_volume
                            .get(&(app, t.token.as_str()))
                            .copied()
                            .unwrap_or_default(),
                    ),
                })
                .collect(),
        })
        .collect();
    // Already in app order; a stable sort keeps it for equal volumes.
    apps.sort_by(|a, b| b.volume_usd.total_cmp(&a.volume_usd));
    Apps {
        volume_floor_usd: floor,
        attributed_backrun_share: pct(value, backruns.iter().map(|b| b.usd).sum()),
        apps,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{chain::tests::chain, params::Window};

    pub(crate) fn cell(bucket: u64, size_band: u32, distance: u32, arbs: u64, usd: f64) -> CellRow {
        CellRow {
            bucket,
            size_band,
            distance,
            tipped: 0,
            arbs,
            usd,
            base_fee_usd: 0.25,
            priority_fee_usd: 0.5,
            jito_tip_usd: 1.0,
        }
    }

    pub(crate) fn searcher(fee_payer: &str, usd: f64) -> SearcherRow {
        SearcherRow {
            fee_payer: fee_payer.into(),
            arbs: 1,
            usd,
            backrun_usd: 0.0,
            cost_usd: 0.0,
            tipped: 0,
            tokens: 1,
            searchers: 7,
        }
    }

    #[test]
    fn bands_and_series_sum_to_the_totals() {
        let chain = chain(5, 600);
        let r = chain.resolve(Window::H1).expect("window");
        let (first, last) = (r.first_bucket, r.last_bucket);
        let cells = [
            cell(first, 0, 0, 100, 0.5),
            cell(first, 3, 1, 4, 16.0),
            cell(last, 3, 5, 2, 8.0),
            cell(last, 6, 2, 1, 1_500.0),
        ];
        let searchers = [
            searcher("Aaa", 1_524.5 / 2.0),
            searcher("Bbb", 1_524.5 / 4.0),
            searcher("Ccc", 1_524.5 / 4.0),
        ];
        let other_usd = [KeyUsd {
            key: "Bbb".into(),
            usd: 100.0,
        }];
        let classes = token_classes(tally(&cells, |_| true), &HashMap::new(), &[], &[]);
        let top = top_searchers(&searchers, &other_usd, 1_524.5);
        let s = arb_summary(&chain, &r, &cells, &searchers, &top, classes, 3);
        assert_eq!((s.totals.arb_count, s.totals.arb_value_usd), (107, 1_524.5));
        assert_eq!(
            (s.totals.backrun_count, s.totals.backrun_value_usd),
            (7, 1_524.0)
        );
        assert_eq!(s.totals.jito_tip_usd, 4.0);

        assert_eq!(s.by_size.len(), 7);
        assert_eq!(s.by_size.iter().map(|b| b.arb_count).sum::<u64>(), 107);
        assert_eq!(
            s.by_size.iter().map(|b| b.arb_value_usd).sum::<f64>(),
            1_524.5
        );
        assert_eq!(
            (s.by_size[6].min_usd, s.by_size[6].max_usd),
            (1_000.0, None)
        );
        let edges: Vec<_> = s.by_distance.iter().map(|b| (b.min, b.max)).collect();
        assert_eq!(
            edges,
            [
                (1, Some(1)),
                (2, Some(3)),
                (4, Some(10)),
                (11, Some(50)),
                (51, None)
            ]
        );
        assert_eq!(s.by_distance.iter().map(|b| b.arb_count).sum::<u64>(), 7);

        // Every bucket of the window, the quiet ones at zero.
        let slots: Vec<u64> = s.series.iter().map(|p| p.bucket_start_slot).collect();
        let want: Vec<u64> = (first..=last).map(|b| b * BUCKET_SLOTS).collect();
        assert!(want.len() > 2);
        assert_eq!(slots, want);
        assert_eq!(s.series[1].arb_count, 0);
        assert_eq!(s.series.iter().map(|p| p.arb_count).sum::<u64>(), 107);

        // 3 searchers hold everything, so every larger group does too.
        let shares: Vec<f64> = s
            .searcher_concentration
            .iter()
            .map(|c| c.arb_value_share)
            .collect();
        assert_eq!(shares, [50.0, 100.0, 100.0, 100.0, 100.0, 100.0]);
        assert_eq!(s.totals.unique_searchers, 7);

        let top: Vec<_> = s
            .top_searchers
            .iter()
            .map(|t| {
                (
                    t.address.as_str(),
                    t.arb_value_usd,
                    t.arb_value_share,
                    t.all_arb_value_usd,
                )
            })
            .collect();
        // Only Bbb also has arbs off the long tail.
        assert_eq!(
            top,
            [
                ("Aaa", 762.25, 50.0, 762.25),
                ("Bbb", 381.13, 25.0, 481.13),
                ("Ccc", 381.13, 25.0, 381.13)
            ]
        );
        let long_tail = &s.by_token_class[0];
        assert_eq!(long_tail.class, TokenClass::LongTail);
        assert_eq!(
            (long_tail.arb_count, long_tail.arb_value_usd),
            (s.totals.arb_count, s.totals.arb_value_usd)
        );
    }

    #[test]
    fn at_most_25_searchers_are_served() {
        let chain = chain(5, 600);
        let r = chain.resolve(Window::H1).expect("window");
        let rows: Vec<_> = (0..100).map(|i| searcher(&format!("P{i}"), 1.0)).collect();
        let cells = [cell(r.first_bucket, 3, 0, 100, 100.0)];
        let top = top_searchers(&rows, &[], 100.0);
        let s = arb_summary(&chain, &r, &cells, &rows, &top, Vec::new(), 1);
        assert_eq!(s.top_searchers.len(), 25);
        assert_eq!(s.searcher_concentration[5].arb_value_share, 100.0);
    }

    #[test]
    fn token_classes_put_the_long_tail_first_then_the_largest() {
        let reasons = HashMap::from([
            ("Jup".to_owned(), Some(Reason::TopMarketCap)),
            ("Bonk".to_owned(), Some(Reason::TopMarketCap)),
            ("Wbtc".to_owned(), Some(Reason::Wrapped)),
            ("Tsla".to_owned(), Some(Reason::TokenizedAsset)),
            ("New".to_owned(), None),
        ]);
        let other = |token: &str, arbs, usd| OtherArbsRow {
            token: token.into(),
            arbs,
            usd,
        };
        let others = [
            other("New", 1, 1.0),
            other("Jup", 2, 20.0),
            other("", 5, 50.0),
            other("Wbtc", 3, 30.0),
            other("Bonk", 4, 40.0),
        ];
        let volume = |key: &str, volume_usd| VolumeRow {
            key: key.to_owned(),
            volume_usd,
            wash_usd: 9.0,
        };
        let volumes = [
            volume("", 1_000.0),
            volume("Jup", 10.0),
            volume("Bonk", 5.0),
            volume("New", 2.0),
            // No arb: its class is left out.
            volume("Tsla", 7.0),
        ];
        let got = token_classes((10, 12.344), &reasons, &others, &volumes);
        let row = |class, arb_count, arb_value_usd, volume_usd| TokenClassArbs {
            class,
            arb_count,
            arb_value_usd,
            volume_usd,
        };
        let majors = TokenClass::NotLongTail(Reason::TopMarketCap);
        assert_eq!(
            got,
            [
                row(TokenClass::LongTail, 10, 12.34, Some(1_000.0)),
                row(majors, 6, 60.0, Some(15.0)),
                row(TokenClass::BaseOnly, 5, 50.0, None),
                row(TokenClass::NotLongTail(Reason::Wrapped), 3, 30.0, Some(0.0)),
                row(TokenClass::Unclassified, 1, 1.0, Some(2.0)),
            ]
        );
        let names: Vec<_> = got
            .iter()
            .map(|c| serde_json::to_value(c.class).expect("class"))
            .collect();
        assert_eq!(
            names,
            [
                "long_tail",
                "top_market_cap",
                "base_only",
                "wrapped",
                "unclassified"
            ]
        );
    }

    #[test]
    fn a_window_without_arbs_is_all_zeros() {
        let chain = chain(3, 600);
        let r = chain.resolve(Window::H1).expect("window");
        // Volume but no arb.
        let volumes = [VolumeRow {
            key: String::new(),
            volume_usd: 5.0,
            wash_usd: 0.0,
        }];
        let classes = token_classes((0, 0.0), &HashMap::new(), &[], &volumes);
        let s = arb_summary(&chain, &r, &[], &[], &[], classes, 0);
        assert_eq!(s.totals.arb_value_usd, 0.0);
        assert_eq!(s.totals.unique_searchers, 0);
        assert!(s.top_searchers.is_empty() && s.by_token_class.is_empty());
        assert!(
            s.searcher_concentration
                .iter()
                .all(|c| c.arb_value_share == 0.0)
        );
        let a = app_list(&[], &BTreeMap::new(), &[], 417.0);
        assert_eq!((a.attributed_backrun_share, a.apps.len()), (0.0, 0));
        assert_eq!(
            markets(Vec::new(), Vec::new(), &HashMap::new(), 0.0).pool_count,
            0
        );
    }

    #[test]
    fn app_shares_sum_to_100_and_small_apps_have_no_rate() {
        let backrun = |app: &str, token: &str, arbs, usd| BackrunRow {
            app: app.into(),
            token: token.into(),
            arbs,
            usd,
        };
        let volume = |app: &str, token: &str, trades, volume_usd| AppVolumeRow {
            app: app.into(),
            token: token.into(),
            trades,
            volume_usd,
        };
        let mut backruns = vec![
            backrun("", "T1", 10, 60.0),
            backrun("Small", "T1", 1, 10.0),
            backrun("Big", "T9", 1, 5.0),
        ];
        backruns.extend((1..=5).map(|i| backrun("Big", &format!("T{i}"), 1, 5.0)));
        let volumes = [
            volume("Big", "", 900, 29_000.0),
            volume("Big", "T1", 100, 1_000.0),
            volume("Small", "", 9, 9_999.0),
            volume("Small", "T1", 1, 0.99),
        ];
        let top = top_tokens(&backruns);
        let a = app_list(&backruns, &top, &volumes, 10_000.0);
        assert_eq!(a.attributed_backrun_share, 40.0);
        let names: Vec<&str> = a.apps.iter().map(|a| a.app.as_str()).collect();
        assert_eq!(names, ["Big", "Small"]);
        let (big, small) = (&a.apps[0], &a.apps[1]);
        assert_eq!((big.trades, big.volume_usd), (1_000, 30_000.0));
        assert_eq!((big.backrun_count, big.backrun_value_usd), (6, 30.0));
        assert_eq!(big.leakage_rate, Some(1.0));
        assert_eq!(small.leakage_rate, None);
        assert!((big.volume_share + small.volume_share - 100.0).abs() < 1e-9);
        assert_eq!(big.backrun_value_share + small.backrun_value_share, 100.0);
        let tokens: Vec<&str> = big.top_tokens.iter().map(|t| t.mint.as_str()).collect();
        assert_eq!(tokens, ["T1", "T2", "T3", "T4", "T5"]);
        assert_eq!(big.top_tokens[0].volume_usd, 1_000.0);
        assert_eq!(big.top_tokens[1].volume_usd, 0.0);
    }

    /// An arb over `venues` whose pools are stored sorted, with `mints` the route's mints in order.
    pub(crate) fn arb(venues: &[&str], mints: &[&str], pools: &[&str]) -> TopArbRow {
        let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        TopArbRow {
            signature: "sig".into(),
            slot: 1,
            token: "T".into(),
            profit: 1,
            profit_mint: SOL_MINT.into(),
            usd: 1.0,
            sol_price_usd: 100.0,
            cost_usd: 0.0,
            leg_count: venues.len() as u32,
            pools: own(pools),
            venues: own(venues),
            leg_mint_in: own(&mints[..venues.len()]),
            leg_mint_out: own(&mints[1..]),
            trigger_sig: String::new(),
            trigger_gap: 0,
            trigger_app: String::new(),
            leader: String::new(),
        }
    }

    fn labels(pools: &[(&str, &str, &[&str])]) -> HashMap<String, PoolLabel> {
        pools
            .iter()
            .map(|(pool, dex, tokens)| {
                let l = PoolLabel {
                    pool: (*pool).to_owned(),
                    dex: (*dex).to_owned(),
                    tokens: tokens.iter().map(|t| (*t).to_owned()).collect(),
                };
                (l.pool.clone(), l)
            })
            .collect()
    }

    fn placed(a: &TopArbRow, l: &HashMap<String, PoolLabel>) -> Vec<Option<String>> {
        route(a, l).into_iter().map(|h| h.pool).collect()
    }

    #[test]
    fn route_pools_follow_the_legs_not_the_sorted_set() {
        let some = |p: &str| Some(p.to_owned());
        // Same DEX twice, told apart by token; the unlabelled pool is what is left.
        let a = arb(
            &["dlmm", "clmm", "dlmm"],
            &[SOL_MINT, "X", "Y", SOL_MINT],
            &["A", "B", "C"],
        );
        let l = labels(&[("A", "dlmm", &["Y"]), ("C", "dlmm", &["X"])]);
        assert_eq!(placed(&a, &l), [some("C"), some("B"), some("A")]);
        // Two pools that both fit both legs stay unknown.
        let a = arb(&["dlmm", "dlmm"], &[SOL_MINT, "X", SOL_MINT], &["A", "B"]);
        let l = labels(&[("A", "dlmm", &["X"]), ("B", "dlmm", &["X"])]);
        assert_eq!(placed(&a, &l), [None, None]);
        // One pool used twice: fewer pools than legs, both legs get it.
        let a = arb(
            &["amm", "dlmm", "amm"],
            &[SOL_MINT, "X", SOL_MINT, "X"],
            &["A", "B"],
        );
        let l = labels(&[("A", "amm", &["X"]), ("B", "dlmm", &["X"])]);
        assert_eq!(placed(&a, &l), [some("A"), some("B"), some("A")]);
    }

    #[test]
    fn top_arbs_tell_backruns_apart() {
        let mut a = arb(&["amm", "dlmm"], &[SOL_MINT, "X", SOL_MINT], &["A", "B"]);
        let mut b = arb(&["amm", "dlmm"], &[SOL_MINT, "X", SOL_MINT], &["A", "B"]);
        a.signature = "b".into();
        b.signature = "a".into();
        b.trigger_sig = "t".into();
        b.trigger_gap = 2;
        b.trigger_app = "Photon".into();
        // Labelled in `arbs` only.
        let mut c = arb(&["amm", "dlmm"], &[SOL_MINT, "X", SOL_MINT], &["A", "B"]);
        c.signature = "c".into();
        c.trigger_sig = "u".into();
        c.trigger_gap = 1;
        c.trigger_app = "Photon".into();
        let rows = top_arbs(
            vec![a, b, c],
            &HashMap::from([(1, 0)]),
            &HashMap::new(),
            &HashMap::from([("a".to_owned(), "Axiom".to_owned())]),
            &HashMap::new(),
            &HashMap::new(),
        );
        let got: Vec<_> = rows
            .iter()
            .map(|a| {
                (
                    a.signature.as_str(),
                    a.trigger_signature.as_deref(),
                    a.trigger_distance,
                    a.app.as_deref(),
                    a.client.as_str(),
                )
            })
            .collect();
        // Equal value: signature ascending.
        assert_eq!(
            got,
            [
                ("a", Some("t"), Some(2), Some("Axiom"), "Unknown"),
                ("b", None, None, None, "Unknown"),
                ("c", Some("u"), Some(1), Some("Photon"), "Unknown")
            ]
        );
    }
}
