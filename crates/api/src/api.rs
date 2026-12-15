//! The `/public/v1` routes of `api/openapi.yaml`.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{HeaderValue, header},
    middleware::from_fn_with_state,
    response::Response,
    routing::get,
};
use serde::Serialize;

use crate::{
    analytics::TopArb,
    arb::{self, ArbDetail},
    chain::{AsOfJson, BUCKET_SLOTS, WindowJson},
    error::{ApiError, from_store},
    feed,
    longtail::{self, Classification, ClassifyError, Reason},
    params::{self, Cursor, SOL_MINT, Window},
    ratelimit::{self, RateLimits},
    state::{AppState, RankedToken, Scheduler, TICK, TokenSummary, WindowSnap, round2, span},
    store::{ArbAggRow, PoolRow, Tokens, VolumeRow},
    time::iso8601,
    validators::Validator,
};

type St = State<Arc<AppState>>;
type Q = Result<Query<params::Query>, QueryRejection>;
type P = Result<Path<String>, PathRejection>;

pub(crate) fn router(state: Arc<AppState>, limits: Arc<RateLimits>) -> Router {
    let v1 = Router::new()
        .route("/meta", get(meta))
        .route("/tokens", get(tokens))
        .route("/tokens/{mint}", get(token))
        .route("/tokens/{mint}/series", get(series))
        .route("/tokens/{mint}/arbs", get(arbs))
        .route("/schedulers", get(schedulers))
        .route("/apps", get(apps))
        .route("/arbs", get(top_arbs))
        .route("/arbs/feed", get(arb_feed))
        .route("/arbs/summary", get(arb_summary))
        .route("/arbs/landing", get(arb_landing))
        .route("/arbs/{slot}/{signature}", get(arb_detail))
        .route("/searchers", get(searchers))
        .route("/validators", get(validators))
        .route("/markets", get(markets))
        .route_layer(from_fn_with_state(limits, ratelimit::layer))
        .with_state(state);
    Router::new().nest("/public/v1", v1)
}

/// A 200 JSON answer with `Cache-Control: public, max-age` and `Age`.
fn json(body: Bytes, max_age: u64, computed: Instant) -> Response {
    let mut res = Response::new(Body::from(body));
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    if let Ok(v) = HeaderValue::from_str(&format!("public, max-age={max_age}")) {
        h.insert(header::CACHE_CONTROL, v);
    }
    h.insert(header::AGE, HeaderValue::from(computed.elapsed().as_secs()));
    res
}

fn serialize(v: &impl Serialize) -> Result<Bytes, ApiError> {
    serde_json::to_vec(v).map(Bytes::from).map_err(|e| {
        tracing::error!(error = %e, "serializing a response");
        ApiError::Internal
    })
}

fn query(q: Q) -> Result<params::Query, ApiError> {
    q.map(|Query(q)| q)
        .map_err(|_| ApiError::InvalidParameter("malformed query string"))
}

/// A long-tail mint with recorded activity, or the matching 400/404.
async fn known_mint(st: &AppState, raw: P) -> Result<String, ApiError> {
    let Path(raw) = raw.map_err(|_| ApiError::InvalidMint)?;
    let mint = params::mint(&raw)?;
    if params::is_base_mint(&mint) || !st.token_exists(&mint).await? {
        return Err(ApiError::UnknownToken);
    }
    Ok(mint)
}

#[derive(Serialize)]
struct MetaResponse {
    as_of: AsOfJson,
    bucket_slots: u64,
    coverage_start: CoverageJson,
    windows: Vec<WindowInfo>,
    long_tail: LongTailInfo,
}

/// The long-tail rule's parameters, for clients explaining it.
#[derive(Serialize)]
struct LongTailInfo {
    top_market_cap: usize,
    excluded_categories: Vec<ExcludedCategory>,
    refreshed_at: Option<String>,
}

#[derive(Serialize)]
struct ExcludedCategory {
    coingecko_category: &'static str,
    reason: Reason,
}

#[derive(Serialize)]
struct CoverageJson {
    epoch: u32,
    slot: u64,
    time: String,
}

#[derive(Serialize)]
struct WindowInfo {
    window: &'static str,
    seconds: i64,
    volume_floor_usd: f64,
}

async fn meta(State(st): St) -> Result<Response, ApiError> {
    let (chain, read_at) = st.chain()?;
    let body = MetaResponse {
        as_of: chain.as_of.into(),
        bucket_slots: BUCKET_SLOTS,
        coverage_start: CoverageJson {
            epoch: chain.coverage.epoch,
            slot: chain.coverage.bucket * BUCKET_SLOTS,
            time: iso8601(chain.coverage.time),
        },
        windows: Window::ALL
            .iter()
            .map(|w| WindowInfo {
                window: w.name(),
                seconds: w.seconds(),
                volume_floor_usd: w.volume_floor_usd(),
            })
            .collect(),
        long_tail: LongTailInfo {
            top_market_cap: longtail::TOP_N,
            excluded_categories: longtail::CATEGORIES
                .iter()
                .map(|&(coingecko_category, reason)| ExcludedCategory {
                    coingecko_category,
                    reason,
                })
                .collect(),
            refreshed_at: st.classifier.refreshed_at().map(iso8601),
        },
    };
    Ok(json(serialize(&body)?, TICK.as_secs(), read_at))
}

#[derive(Serialize)]
struct TokenListResponse<'a> {
    as_of: AsOfJson,
    window: WindowJson,
    volume_floor_usd: f64,
    sort: &'static str,
    total: usize,
    next_cursor: Option<String>,
    tokens: Vec<&'a RankedToken>,
}

async fn tokens(State(st): St, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let w = params::window(&q)?;
    let sort = params::sort(&q)?;
    let limit = params::limit(&q, 50, 100)?;
    let cursor = Cursor::from_query(&q, w, sort)?;
    let snap = st.window(w)?;
    let order = &snap.order[sort.index()];
    // `order` holds indices into `tokens` by construction (`state::sorted`).
    let row = |i: u32| &snap.tokens[i as usize].summary;
    // Rows sort by value descending, then mint ascending: the page starts after the cursor's row.
    let start = cursor.map_or(0, |c| {
        order.partition_point(|&i| {
            let v = row(i).sort_value(sort);
            v > c.value || (v == c.value && row(i).mint <= c.mint)
        })
    });
    let page: Vec<&RankedToken> = order
        .iter()
        .skip(start)
        .take(limit)
        .map(|&i| &snap.tokens[i as usize])
        .collect();
    let next_cursor = (start + page.len() < order.len())
        .then(|| page.last())
        .flatten()
        .map(|last| {
            Cursor {
                window: w,
                sort,
                value: last.summary.sort_value(sort),
                mint: last.summary.mint.clone(),
            }
            .encode()
        });
    let body = TokenListResponse {
        as_of: snap.resolved.as_of.into(),
        window: snap.resolved.json(),
        volume_floor_usd: w.volume_floor_usd(),
        sort: sort.name(),
        total: order.len(),
        next_cursor,
        tokens: page,
    };
    Ok(json(serialize(&body)?, w.ttl_secs(), snap.computed))
}

#[derive(Serialize)]
struct Pool {
    pool: String,
    dex: String,
    swaps: u64,
    volume_usd: f64,
}

#[derive(Serialize)]
struct TokenDetailResponse {
    as_of: AsOfJson,
    window: WindowJson,
    volume_floor_usd: f64,
    passes_volume_floor: bool,
    classification: Classification,
    token: TokenSummary,
    pools: Vec<Pool>,
}

/// A classification that cannot be had now is `unavailable`, never a guess.
pub(crate) fn from_classify(err: &ClassifyError) -> ApiError {
    if let ClassifyError::Lookup(e) = err {
        let e: &dyn std::error::Error = e;
        tracing::warn!(error = e, "coingecko lookup for a token failed");
    }
    ApiError::Unavailable
}

/// One row per pool, sorted as the contract says, plus the token's pool and DEX counts. A pool
/// recorded under two DEX labels is one row with the label of most swaps; both labels count
/// toward `dex_count`, as in the ranking.
fn pool_list(rows: Vec<PoolRow>) -> (Vec<Pool>, u64, u64) {
    let dexes: HashSet<&str> = rows.iter().map(|r| r.dex.as_str()).collect();
    let dex_count = dexes.len() as u64;
    let mut by_pool: HashMap<String, (Pool, u64)> = HashMap::new();
    for r in rows {
        let e = by_pool.entry(r.pool.clone()).or_insert_with(|| {
            let p = Pool {
                pool: r.pool,
                dex: r.dex.clone(),
                swaps: 0,
                volume_usd: 0.0,
            };
            (p, 0)
        });
        let (p, top) = e;
        p.swaps += r.swaps;
        p.volume_usd += r.volume_usd;
        if r.swaps > *top || (r.swaps == *top && r.dex < p.dex) {
            *top = r.swaps;
            p.dex = r.dex;
        }
    }
    let mut pools: Vec<Pool> = by_pool
        .into_values()
        .map(|(mut p, _)| {
            p.volume_usd = round2(p.volume_usd);
            p
        })
        .collect();
    pools.sort_by(|a, b| {
        b.volume_usd
            .total_cmp(&a.volume_usd)
            .then(b.swaps.cmp(&a.swaps))
            .then_with(|| a.pool.cmp(&b.pool))
    });
    let n = pools.len() as u64;
    (pools, n, dex_count)
}

async fn token(State(st): St, raw: P, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let w = params::window(&q)?;
    let mint = known_mint(&st, raw).await?;
    let c = st
        .cached(format!("token:{}:{mint}", w.name()), w.ttl_secs(), async {
            let (chain, _) = st.chain()?;
            let r = chain.resolve(w).ok_or(ApiError::Unavailable)?;
            let prices = chain.prices(&r);
            let s = span(&r);
            let (vol, arbs, pools) = tokio::try_join!(
                st.store.token_volume::<String>("token", s, &prices, &mint),
                st.store
                    .arbs::<String>("token", s, Tokens::One(&mint), false),
                st.store.pools(s, &prices, &mint),
            )
            .map_err(|e| from_store("token", &e))?;
            let classification = st
                .classifier
                .classify(&mint)
                .await
                .map_err(|e| from_classify(&e))?;
            let (pools, np, nd) = pool_list(pools);
            let token = TokenSummary::new(mint.clone(), vol.first(), arbs.first(), np, nd);
            let floor = w.volume_floor_usd();
            Ok(TokenDetailResponse {
                as_of: r.as_of.into(),
                window: r.json(),
                volume_floor_usd: floor,
                passes_volume_floor: token.volume_usd >= floor,
                classification,
                token,
                pools,
            })
        })
        .await?;
    Ok(json(c.body.clone(), c.max_age, c.computed))
}

#[derive(Serialize)]
struct SeriesPoint {
    bucket_start_slot: u64,
    bucket_start_time: String,
    arb_value_usd: f64,
    volume_usd: f64,
    wash_volume_usd: f64,
    arb_count: u64,
}

#[derive(Serialize)]
struct TokenSeriesResponse {
    as_of: AsOfJson,
    window: WindowJson,
    mint: String,
    bucket_slots: u64,
    points: Vec<SeriesPoint>,
}

async fn series(State(st): St, raw: P, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let w = params::window(&q)?;
    let mint = known_mint(&st, raw).await?;
    let c = st
        .cached(format!("series:{}:{mint}", w.name()), w.ttl_secs(), async {
            let (chain, _) = st.chain()?;
            let r = chain.resolve(w).ok_or(ApiError::Unavailable)?;
            let prices = chain.prices(&r);
            let s = span(&r);
            let (vol, arbs) = tokio::try_join!(
                st.store.token_volume::<u64>("bucket", s, &prices, &mint),
                st.store.arbs::<u64>("bucket", s, Tokens::One(&mint), false),
            )
            .map_err(|e| from_store("series", &e))?;
            let vol: HashMap<u64, &VolumeRow<u64>> = vol.iter().map(|v| (v.key, v)).collect();
            let arbs: HashMap<u64, &ArbAggRow<u64>> = arbs.iter().map(|a| (a.key, a)).collect();
            let points = chain
                .buckets
                .range(r.first_bucket..=r.last_bucket)
                .map(|(&id, b)| {
                    let v = vol.get(&id);
                    let a = arbs.get(&id);
                    SeriesPoint {
                        bucket_start_slot: id * BUCKET_SLOTS,
                        bucket_start_time: iso8601(b.start_time),
                        arb_value_usd: round2(
                            a.map_or(0.0, |a| a.sol_usd + a.stable_micro as f64 / 1e6),
                        ),
                        volume_usd: round2(v.map_or(0.0, |v| v.volume_usd)),
                        wash_volume_usd: round2(v.map_or(0.0, |v| v.wash_usd)),
                        arb_count: a.map_or(0, |a| a.arbs),
                    }
                })
                .collect();
            Ok(TokenSeriesResponse {
                as_of: r.as_of.into(),
                window: r.json(),
                mint: mint.clone(),
                bucket_slots: BUCKET_SLOTS,
                points,
            })
        })
        .await?;
    Ok(json(c.body.clone(), c.max_age, c.computed))
}

#[derive(Serialize)]
struct Arb {
    signature: String,
    slot: u64,
    time: String,
    profit_mint: String,
    profit_atomic: String,
    profit_usd: f64,
    legs: u32,
}

#[derive(Serialize)]
struct TokenArbsResponse {
    as_of: AsOfJson,
    mint: String,
    arbs: Vec<Arb>,
}

/// Seconds the latest arbs of a token stay cached.
const ARBS_TTL_SECS: u64 = 60;

async fn arbs(State(st): St, raw: P, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let limit = params::limit(&q, 20, 50)?;
    let mint = known_mint(&st, raw).await?;
    let c = st
        .cached(format!("arbs:{limit}:{mint}"), ARBS_TTL_SECS, async {
            let (chain, _) = st.chain()?;
            let rows = st
                .store
                .latest_arbs(&mint, limit)
                .await
                .map_err(|e| from_store("arbs", &e))?;
            let arbs = rows
                .into_iter()
                .filter(|(a, _)| a.profit > 0)
                .map(|(a, time)| Arb {
                    profit_usd: round2(if a.profit_mint == SOL_MINT {
                        a.profit as f64 / 1e9 * a.sol_price_usd
                    } else if params::is_base_mint(&a.profit_mint) {
                        a.profit as f64 / 1e6
                    } else {
                        0.0
                    }),
                    signature: a.signature,
                    slot: a.slot,
                    time: iso8601(time),
                    profit_mint: a.profit_mint,
                    profit_atomic: a.profit.to_string(),
                    legs: a.leg_count,
                })
                .collect();
            Ok(TokenArbsResponse {
                as_of: chain.as_of.into(),
                mint: mint.clone(),
                arbs,
            })
        })
        .await?;
    Ok(json(c.body.clone(), c.max_age, c.computed))
}

/// What every precomputed answer carries, and the endpoint's own fields.
#[derive(Serialize)]
struct Windowed<T> {
    as_of: AsOfJson,
    window: WindowJson,
    #[serde(flatten)]
    body: T,
}

fn windowed(snap: &WindowSnap, body: impl Serialize) -> Result<Response, ApiError> {
    let r = &snap.resolved;
    let res = Windowed {
        as_of: r.as_of.into(),
        window: r.json(),
        body,
    };
    Ok(json(serialize(&res)?, r.window.ttl_secs(), snap.computed))
}

#[derive(Serialize)]
struct Schedulers<'a> {
    schedulers: &'a [Scheduler],
}

async fn schedulers(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    let schedulers = &snap.schedulers;
    windowed(&snap, Schedulers { schedulers })
}

async fn apps(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    windowed(&snap, &snap.analytics.apps)
}

#[derive(Serialize)]
struct TopArbs<'a> {
    arbs: Vec<&'a TopArb>,
}

async fn top_arbs(State(st): St, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let w = params::window(&q)?;
    let limit = params::limit(&q, 50, 100)?;
    let snap = st.window(w)?;
    let arbs = snap.analytics.top_arbs.iter().take(limit).collect();
    windowed(&snap, TopArbs { arbs })
}

/// Seconds an answer of the feed may be reused: new arbs must reach a client's next poll.
const FEED_TTL_SECS: u64 = 1;

async fn arb_feed(State(st): St, q: Q) -> Result<Response, ApiError> {
    let q = query(q)?;
    let limit = params::limit(&q, 50, 2_000)?;
    let cursor = q.get("cursor").map(String::as_str);
    if cursor.is_some_and(|c| c.len() > feed::CURSOR_MAX_LEN) {
        return Err(ApiError::InvalidParameter(
            "cursor is not a next_cursor of this endpoint",
        ));
    }
    let (body, read_at) = st.feed.page(cursor, limit, |page| serialize(&page))?;
    Ok(json(body?, FEED_TTL_SECS, read_at))
}

async fn arb_summary(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    windowed(&snap, &snap.analytics.summary)
}

async fn arb_landing(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    windowed(&snap, &snap.analytics.landing)
}

async fn searchers(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    windowed(&snap, &snap.analytics.searchers)
}

#[derive(Serialize)]
struct Validators<'a> {
    validators: &'a [Validator],
}

async fn validators(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    let validators = &snap.validators;
    windowed(&snap, Validators { validators })
}

#[derive(Serialize)]
struct ArbDetailResponse {
    as_of: AsOfJson,
    arb: ArbDetail,
}

/// Seconds one arb stays cached: only its token's class and its labels can still change.
const ARB_TTL_SECS: u64 = 300;

async fn arb_detail(
    State(st): St,
    raw: Result<Path<(String, String)>, PathRejection>,
) -> Result<Response, ApiError> {
    let Path((slot, signature)) = raw.map_err(|_| ApiError::InvalidParameter("malformed path"))?;
    let slot = params::slot(&slot)?;
    let signature = params::signature(&signature)?;
    let key = format!("arb:{slot}:{signature}");
    let c = st
        .cached(key, ARB_TTL_SECS, async {
            let (chain, _) = st.chain()?;
            Ok(ArbDetailResponse {
                as_of: chain.as_of.into(),
                arb: arb::detail(&st, slot, signature).await?,
            })
        })
        .await?;
    Ok(json(c.body.clone(), c.max_age, c.computed))
}

async fn markets(State(st): St, q: Q) -> Result<Response, ApiError> {
    let snap = st.window(params::window(&query(q)?)?)?;
    windowed(&snap, &snap.analytics.markets)
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, net::SocketAddr, sync::Arc};

    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::connect_info::MockConnectInfo,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    use super::router;
    use crate::{
        feed::{self, Feed},
        longtail::{Classifier, tests::Fake},
        params::Window,
        ratelimit::{RateLimits, Tier},
        state::AppState,
        store::Store,
        validators::Names,
    };

    const KEY: &str = "test-key-0123456789abcdef";
    const ATLAS: &str = "atlas-key-0123456789abcdef";

    fn app(url: &str) -> (Router, Arc<AppState>) {
        app_with(url, Fake::down())
    }

    fn app_with(url: &str, coingecko: Fake) -> (Router, Arc<AppState>) {
        let client = clickhouse::Client::default()
            .with_url(url)
            .with_database("atlas");
        let classifier = Classifier::new(Box::new(coingecko), None);
        let store = Store::new(client);
        let feed = Feed::new(store.clone());
        let names = Names::new(None).expect("client");
        let state = Arc::new(AppState::new(store, feed, classifier, names));
        let keys = HashMap::from([
            (KEY.to_owned(), Tier::Keyed),
            (ATLAS.to_owned(), Tier::Atlas),
        ]);
        let r = router(state.clone(), Arc::new(RateLimits::new(keys)))
            .layer(MockConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))));
        (r, state)
    }

    struct Got {
        status: StatusCode,
        headers: axum::http::HeaderMap,
        body: serde_json::Value,
    }

    async fn get(app: &Router, path: &str, key: Option<&str>) -> Got {
        let mut req = Request::get(path);
        if let Some(k) = key {
            req = req.header("x-api-key", k);
        }
        let res = app
            .clone()
            .oneshot(req.body(Body::empty()).expect("request"))
            .await
            .expect("infallible");
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = to_bytes(res.into_body(), 1 << 24).await.expect("body");
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        Got {
            status,
            headers,
            body,
        }
    }

    fn header(g: &Got, name: &str) -> Option<String> {
        g.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    }

    // No ClickHouse behind these: every answer is `unavailable`, which is enough for the limits.
    const NOWHERE: &str = "http://127.0.0.1:9";

    #[test]
    fn pools_collapse_to_one_row_each() {
        let row = |pool: &str, dex: &str, swaps, volume_usd| crate::store::PoolRow {
            pool: pool.into(),
            dex: dex.into(),
            swaps,
            volume_usd,
        };
        let (pools, n, d) = super::pool_list(vec![
            row("B", "dex-a", 1, 5.0),
            row("A", "dex-a", 10, 2.0),
            row("A", "dex-b", 30, 3.0),
            row("C", "dex-c", 7, 5.0),
        ]);
        assert_eq!((n, d), (3, 3));
        let got: Vec<_> = pools
            .iter()
            .map(|p| (p.pool.as_str(), p.dex.as_str(), p.swaps, p.volume_usd))
            .collect();
        // Volume descending, then swaps descending, then pool ascending.
        assert_eq!(
            got,
            [
                ("A", "dex-b", 40, 5.0),
                ("C", "dex-c", 7, 5.0),
                ("B", "dex-a", 1, 5.0)
            ]
        );
    }

    #[tokio::test]
    async fn keyless_limit_then_429_with_retry_after() {
        let (app, _) = app(NOWHERE);
        for i in 0..30 {
            let g = get(&app, "/public/v1/meta", None).await;
            assert_eq!(g.status, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(header(&g, "x-ratelimit-limit").as_deref(), Some("30"));
            assert_eq!(
                header(&g, "x-ratelimit-remaining"),
                Some((29 - i).to_string())
            );
            assert!(header(&g, "retry-after").is_some());
        }
        let g = get(&app, "/public/v1/meta", None).await;
        assert_eq!(g.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(g.body["error"]["code"], "rate_limited");
        assert_eq!(header(&g, "x-ratelimit-remaining").as_deref(), Some("0"));
        let retry: u64 = header(&g, "retry-after")
            .and_then(|v| v.parse().ok())
            .expect("retry-after");
        assert!((1..=2).contains(&retry), "{retry}");
        // A key has its own quota, untouched by the IP's.
        let g = get(&app, "/public/v1/meta", Some(KEY)).await;
        assert_eq!(g.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(header(&g, "x-ratelimit-limit").as_deref(), Some("300"));
        assert_eq!(header(&g, "x-ratelimit-remaining").as_deref(), Some("299"));
    }

    #[tokio::test]
    async fn tiers_and_unknown_key() {
        let (app, _) = app(NOWHERE);
        let g = get(&app, "/public/v1/schedulers", Some(ATLAS)).await;
        assert_eq!(header(&g, "x-ratelimit-limit").as_deref(), Some("3000"));
        let g = get(&app, "/public/v1/meta", Some("not-a-key")).await;
        assert_eq!(g.status, StatusCode::UNAUTHORIZED);
        assert_eq!(g.body["error"]["code"], "invalid_api_key");
    }

    /// One character over the contract's 64.
    const LONG_CURSOR: &str = "/public/v1/arbs/feed?cursor=\
         00000000000000000000000000000000000000000000000000000000000000000";

    #[tokio::test]
    async fn parameters_are_checked_before_any_read() {
        let (app, _) = app(NOWHERE);
        let sig = "2".repeat(87);
        for (path, status, code) in [
            ("/public/v1/tokens?window=2h", 400, "invalid_window"),
            ("/public/v1/tokens?sort=mint", 400, "invalid_parameter"),
            ("/public/v1/tokens?limit=0", 400, "invalid_parameter"),
            ("/public/v1/tokens?cursor=zzz", 400, "invalid_parameter"),
            ("/public/v1/tokens/notamint", 400, "invalid_mint"),
            ("/public/v1/tokens/notamint/series", 400, "invalid_mint"),
            ("/public/v1/tokens/notamint/arbs", 400, "invalid_mint"),
            (
                "/public/v1/tokens/So11111111111111111111111111111111111111112",
                404,
                "unknown_token",
            ),
            (
                "/public/v1/tokens/So11111111111111111111111111111111111111112/arbs?limit=51",
                400,
                "invalid_parameter",
            ),
            ("/public/v1/schedulers?window=1d", 400, "invalid_window"),
            ("/public/v1/apps?window=1d", 400, "invalid_window"),
            ("/public/v1/arbs?limit=101", 400, "invalid_parameter"),
            ("/public/v1/arbs/feed?limit=2001", 400, "invalid_parameter"),
            (LONG_CURSOR, 400, "invalid_parameter"),
            ("/public/v1/arbs/feed?cursor=other", 503, "unavailable"),
            ("/public/v1/arbs/summary?window=1d", 400, "invalid_window"),
            ("/public/v1/arbs/landing?window=1d", 400, "invalid_window"),
            ("/public/v1/searchers?window=1d", 400, "invalid_window"),
            ("/public/v1/validators?window=1d", 400, "invalid_window"),
            ("/public/v1/validators", 503, "unavailable"),
            (
                &format!("/public/v1/arbs/-1/{sig}"),
                400,
                "invalid_parameter",
            ),
            (
                &format!("/public/v1/arbs/1/{sig}0"),
                400,
                "invalid_parameter",
            ),
            ("/public/v1/arbs/1/1111", 400, "invalid_parameter"),
            (&format!("/public/v1/arbs/1/{sig}"), 503, "unavailable"),
            ("/public/v1/markets?window=1d", 400, "invalid_window"),
        ] {
            let g = get(&app, path, Some(KEY)).await;
            assert_eq!(g.status.as_u16(), status, "{path}");
            assert_eq!(g.body["error"]["code"], code, "{path}");
        }
    }

    /// Against a ClickHouse holding the source tables. Run with
    /// `ATLAS_API_TEST_CH_URL=http://127.0.0.1:18123 cargo test -p solana-analytics-api -- --ignored`
    /// (database `atlas`, user `default`, no password).
    #[tokio::test]
    #[ignore = "needs a ClickHouse with the source tables (ATLAS_API_TEST_CH_URL)"]
    async fn live_against_clickhouse() {
        let url = std::env::var("ATLAS_API_TEST_CH_URL").expect("ATLAS_API_TEST_CH_URL");

        // CoinGecko never answered: no classification, so no ranking and no breakdown.
        let (app, state) = app(&url);
        state.classifier.refresh_if_due().await;
        state.refresh_chain().await.expect("bucket index");
        assert!(state.refresh_window(Window::H24).await.is_err());
        for path in ["/public/v1/tokens", "/public/v1/schedulers"] {
            let g = get(&app, path, Some(ATLAS)).await;
            assert_eq!(g.status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert_eq!(g.body["error"]["code"], "unavailable");
        }
        let meta = get(&app, "/public/v1/meta", Some(ATLAS)).await;
        assert_eq!(
            meta.body["long_tail"]["refreshed_at"],
            serde_json::Value::Null
        );

        // A CoinGecko that knows no mint: every token is long tail.
        let (app, state) = app_with(&url, coingecko("none"));
        state.classifier.refresh_if_due().await;
        state.refresh_chain().await.expect("bucket index");
        state.refresh_window(Window::H24).await.expect("24h window");

        let meta = get(&app, "/public/v1/meta", Some(ATLAS)).await;
        assert_eq!(meta.status, StatusCode::OK);
        assert_eq!(meta.body["bucket_slots"], 9000);
        assert_eq!(meta.body["windows"][0]["volume_floor_usd"], 417.0);
        assert!(header(&meta, "cache-control").is_some_and(|v| v.starts_with("public, max-age=")));
        assert!(header(&meta, "age").is_some());

        // Two pages of 3 continue each other and repeat no row.
        let p1 = get(&app, "/public/v1/tokens?limit=3", Some(ATLAS)).await;
        assert_eq!(p1.status, StatusCode::OK);
        let rows = p1.body["tokens"].as_array().expect("tokens");
        assert_eq!(rows.len(), 3);
        let cursor = p1.body["next_cursor"].as_str().expect("next page");
        let p2 = get(
            &app,
            &format!("/public/v1/tokens?limit=3&cursor={cursor}"),
            Some(ATLAS),
        )
        .await;
        let p13 = get(&app, "/public/v1/tokens?limit=6", Some(ATLAS)).await;
        let joined: Vec<_> = rows
            .iter()
            .chain(p2.body["tokens"].as_array().expect("tokens"))
            .map(|t| t["mint"].clone())
            .collect();
        let six: Vec<_> = p13.body["tokens"]
            .as_array()
            .expect("tokens")
            .iter()
            .map(|t| t["mint"].clone())
            .collect();
        assert_eq!(joined, six);
        // A cursor issued for another sort is refused.
        let bad = get(
            &app,
            &format!("/public/v1/tokens?sort=arb_count&cursor={cursor}"),
            Some(ATLAS),
        )
        .await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST);

        let mint = rows[0]["mint"].as_str().expect("mint");
        let detail = get(&app, &format!("/public/v1/tokens/{mint}"), Some(ATLAS)).await;
        assert_eq!(detail.status, StatusCode::OK);
        assert_eq!(detail.body["passes_volume_floor"], true);
        assert_eq!(detail.body["classification"]["long_tail"], true);
        // The row is the summary plus how CoinGecko lists the token, which the detail has in
        // `classification`.
        let mut summary = rows[0].clone();
        let listing = summary.as_object_mut().expect("row");
        assert_eq!(
            listing.remove("coingecko_coin_id"),
            Some(detail.body["classification"]["coingecko_coin_id"].clone())
        );
        assert_eq!(
            listing.remove("token_type"),
            Some(detail.body["classification"]["token_type"].clone())
        );
        assert_eq!(
            listing.remove("copy_of"),
            Some(detail.body["classification"]["copy_of"].clone())
        );
        assert_eq!(detail.body["token"], summary);

        let series = get(
            &app,
            &format!("/public/v1/tokens/{mint}/series"),
            Some(ATLAS),
        )
        .await;
        let points = series.body["points"].as_array().expect("points");
        let slots: Vec<u64> = points
            .iter()
            .map(|p| p["bucket_start_slot"].as_u64().expect("slot"))
            .collect();
        assert!(slots.windows(2).all(|w| w[1] == w[0] + 9000), "contiguous");
        assert_eq!(
            slots[0],
            series.body["window"]["first_slot"].as_u64().expect("first")
        );
        let arb_count: u64 = points
            .iter()
            .map(|p| p["arb_count"].as_u64().unwrap_or(0))
            .sum();
        assert_eq!(
            arb_count,
            detail.body["token"]["arb_count"].as_u64().expect("count")
        );

        let arbs = get(
            &app,
            &format!("/public/v1/tokens/{mint}/arbs?limit=5"),
            Some(ATLAS),
        )
        .await;
        let list = arbs.body["arbs"].as_array().expect("arbs");
        assert!(list.len() <= 5);
        let s: Vec<u64> = list
            .iter()
            .map(|a| a["slot"].as_u64().expect("slot"))
            .collect();
        assert!(s.windows(2).all(|w| w[0] >= w[1]), "newest first");

        // A valid mint with no activity.
        let none = get(
            &app,
            "/public/v1/tokens/11111111111111111111111111111111",
            Some(ATLAS),
        )
        .await;
        assert_eq!(none.status, StatusCode::NOT_FOUND);

        let sch = get(&app, "/public/v1/schedulers", Some(ATLAS)).await;
        let share: f64 = sch.body["schedulers"]
            .as_array()
            .expect("schedulers")
            .iter()
            .map(|r| r["leader_slot_share"].as_f64().unwrap_or(0.0))
            .sum();
        assert!((share - 100.0).abs() < 0.2, "{share}");

        // The arb views agree with the breakdown and with each other.
        let sum = |v: &serde_json::Value, field: &str| -> f64 {
            v.as_array()
                .expect("rows")
                .iter()
                .map(|r| r[field].as_f64().unwrap_or(0.0))
                .sum()
        };
        let s = get(&app, "/public/v1/arbs/summary", Some(ATLAS)).await.body;
        let total = s["totals"]["arb_value_usd"].as_f64().expect("total");
        assert!(total > 0.0);
        for (what, part) in [
            ("schedulers", sum(&sch.body["schedulers"], "arb_value_usd")),
            ("series", sum(&s["series"], "arb_value_usd")),
            ("by_size", sum(&s["by_size"], "arb_value_usd")),
        ] {
            assert!((part - total).abs() < 1.0, "{what}: {part} != {total}");
        }
        let arbs = get(&app, "/public/v1/arbs?limit=100", Some(ATLAS))
            .await
            .body;
        let arbs = arbs["arbs"].as_array().expect("arbs");
        assert_eq!(arbs.len(), 100);
        assert!(arbs.iter().all(|a| {
            a["trigger_signature"].is_null() == a["trigger_distance"].is_null()
                && !a["route"].as_array().expect("route").is_empty()
        }));

        let landing = get(&app, "/public/v1/arbs/landing", Some(ATLAS)).await.body;
        let split = |field: &str| {
            let of = |side: &str| landing[side][field].as_f64().expect("split");
            of("tipped") + of("untipped")
        };
        assert!((split("arb_value_usd") - total).abs() < 0.1);
        assert_eq!(Some(split("arb_count")), s["totals"]["arb_count"].as_f64());
        let searchers = get(&app, "/public/v1/searchers", Some(ATLAS)).await.body;
        let top = s["top_searchers"].as_array().expect("top searchers");
        for (a, b) in top
            .iter()
            .zip(searchers["searchers"].as_array().expect("rows"))
        {
            assert_eq!(a["address"], b["address"]);
        }
        let validators = get(&app, "/public/v1/validators", Some(ATLAS)).await.body;
        assert!((sum(&validators["validators"], "arb_value_usd") - total).abs() < 5.0);

        let (slot, sig) = (
            &arbs[0]["slot"],
            arbs[0]["signature"].as_str().expect("signature"),
        );
        let one = get(&app, &format!("/public/v1/arbs/{slot}/{sig}"), Some(ATLAS)).await;
        assert_eq!(one.status, StatusCode::OK);
        assert_eq!(one.body["arb"]["profit_usd"], arbs[0]["profit_usd"]);
        assert!(
            one.body["arb"]["swaps"]
                .as_array()
                .is_some_and(|l| !l.is_empty())
        );
        let other = get(&app, &format!("/public/v1/arbs/1/{sig}"), Some(ATLAS)).await;
        assert_eq!(other.status, StatusCode::NOT_FOUND);
        assert_eq!(other.body["error"]["code"], "unknown_arb");

        // The feed: every arb of its span at or above the least profit, once, oldest first.
        let follower = tokio::spawn(feed::run(state.clone()));
        let mut f = get(&app, "/public/v1/arbs/feed?limit=2000", Some(ATLAS)).await;
        for _ in 0..60 {
            if f.status == StatusCode::OK && f.body["arbs"] != serde_json::json!([]) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            f = get(&app, "/public/v1/arbs/feed?limit=2000", Some(ATLAS)).await;
        }
        follower.abort();
        assert_eq!(
            header(&f, "cache-control").as_deref(),
            Some("public, max-age=1")
        );
        assert_eq!(f.body["as_of"], meta.body["as_of"]);
        let fed = f.body["arbs"].as_array().expect("arbs");
        assert!(!fed.is_empty());
        let slots: Vec<u64> = fed.iter().filter_map(|a| a["slot"].as_u64()).collect();
        assert!(slots.is_sorted());
        let signatures: std::collections::HashSet<&str> =
            fed.iter().filter_map(|a| a["signature"].as_str()).collect();
        assert_eq!(signatures.len(), fed.len());
        assert!(fed.iter().all(|a| {
            a["profit_usd"].as_f64().is_some_and(|usd| usd >= 0.01)
                && a["trigger"].is_null() == a["trigger_signature"].is_null()
        }));
        let m = get(&app, "/public/v1/markets", Some(ATLAS)).await.body;
        assert!(sum(&m["pools"], "arb_value_usd") <= total);
        let pairs = sum(&m["dex_pairs"], "arb_value_usd");
        assert!((pairs - m["two_leg_value_usd"].as_f64().expect("two leg")).abs() < 10.0);
        let a = get(&app, "/public/v1/apps", Some(ATLAS)).await.body;
        assert!((sum(&a["apps"], "volume_share") - 100.0).abs() < 0.2);
        assert!(meta.body["long_tail"]["refreshed_at"].is_string());

        // The same data with the top token made a stablecoin: it leaves the ranking, and its
        // detail says why.
        let all = p13.body["total"].as_u64().expect("total");
        let (app, state) = app_with(&url, coingecko(mint));
        state.classifier.refresh_if_due().await;
        state.refresh_chain().await.expect("bucket index");
        state.refresh_window(Window::H24).await.expect("24h window");
        let p = get(&app, "/public/v1/tokens?limit=100", Some(ATLAS)).await;
        assert_eq!(p.body["total"].as_u64(), Some(all - 1));
        assert!(
            p.body["tokens"]
                .as_array()
                .expect("tokens")
                .iter()
                .all(|t| t["mint"] != mint)
        );
        let d = get(&app, &format!("/public/v1/tokens/{mint}"), Some(ATLAS)).await;
        assert_eq!(d.status, StatusCode::OK);
        assert_eq!(
            d.body["classification"],
            serde_json::json!({
                "long_tail": false, "reason": "stablecoin", "coingecko_coin_id": "test-coin",
                "token_type": null, "copy_of": null
            })
        );
    }

    /// A CoinGecko where `stable_mint` is the only mint with a coin, in every category.
    fn coingecko(stable_mint: &str) -> Fake {
        let cats: Vec<(&str, &[&str])> = crate::longtail::category_ids()
            .map(|c| (c, &["test-coin"][..]))
            .collect();
        Fake::with(&[], &cats, &[(stable_mint, "test-coin")])
    }
}
