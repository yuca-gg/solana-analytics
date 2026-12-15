//! CoinGecko Pro, read server side for the long-tail rule (`longtail`): the top coins by market
//! cap, the coins of a category, every listed coin's name and symbol, the CoinGecko coin behind
//! Solana mints, the chain a coin is native to, and a mint's holder count. Every call goes through
//! one paced client, so the API never exceeds the plan's rate limit.

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    time::{Duration, Instant},
};

use reqwest::{
    StatusCode,
    header::{HeaderValue, RETRY_AFTER},
};
use serde::{Deserialize, Serialize, de::IgnoredAny};

const BASE: &str = "https://pro-api.coingecko.com/api/v3";
/// Least time between two calls: at most 400 a minute, under the Analyst plan's 500.
const CALL_GAP: Duration = Duration::from_millis(150);
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Times a call answered 429 is sent again before it fails.
const MAX_RETRIES: u32 = 5;
/// Longest wait before one of them: the rate limit counts calls per minute.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);
/// Addresses per `tokens/multi` call on the Analyst plan.
pub(crate) const MINTS_PER_CALL: usize = 50;
/// Rows per `/coins/markets` page, the endpoint's maximum.
const PAGE_ROWS: usize = 250;
/// Pages read per category at most, only so that faulty paging cannot loop forever: 25,000 coins,
/// more than CoinGecko lists in all.
const MAX_PAGES: usize = 100;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CgError {
    #[error("CoinGecko {endpoint} request failed")]
    Request {
        endpoint: &'static str,
        #[source]
        source: reqwest::Error,
    },
    #[error("CoinGecko {endpoint} answered HTTP {status}")]
    Status { endpoint: &'static str, status: u16 },
    #[error("CoinGecko {endpoint} answered an unexpected body")]
    Decode {
        endpoint: &'static str,
        #[source]
        source: serde_json::Error,
    },
    #[error("CoinGecko category {0} has more than {MAX_PAGES} pages")]
    CategoryTooLarge(String),
    /// A short top list or an empty category (renamed?) would let majors through as long tail.
    #[error("CoinGecko returned too few coins for {0}")]
    TooFew(String),
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The one network call the classifier makes; tests substitute canned answers.
pub(crate) trait Http: Send + Sync {
    /// GET `path` (relative to the API base, query included) and return a 2xx answer's body.
    fn get(&self, endpoint: &'static str, path: String) -> BoxFuture<'_, Result<Vec<u8>, CgError>>;
}

/// The Pro API client: calls are serialized and spaced by `CALL_GAP`, and wait out a 429.
pub(crate) struct Pro {
    base: String,
    client: reqwest::Client,
    key: HeaderValue,
    last_call: tokio::sync::Mutex<Option<Instant>>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ProInitError {
    #[error("ATLAS_API_COINGECKO_KEY holds characters not allowed in an HTTP header")]
    Key,
    #[error("cannot build the HTTPS client")]
    Client(#[source] reqwest::Error),
}

impl Pro {
    pub(crate) fn new(key: &str) -> Result<Self, ProInitError> {
        let mut key = HeaderValue::from_str(key).map_err(|_| ProInitError::Key)?;
        key.set_sensitive(true);
        let client = reqwest::Client::builder()
            .timeout(CALL_TIMEOUT)
            .build()
            .map_err(ProInitError::Client)?;
        Ok(Self {
            base: BASE.to_owned(),
            client,
            key,
            last_call: tokio::sync::Mutex::new(None),
        })
    }
}

/// How long to wait after the 429 number `retry` (from 0): what `Retry-After` asks for in seconds,
/// else 5 s doubling, never over `MAX_RETRY_WAIT`.
fn retry_wait(retry_after: Option<&HeaderValue>, retry: u32) -> Duration {
    retry_after
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map_or_else(
            || Duration::from_secs(5).saturating_mul(2u32.saturating_pow(retry)),
            Duration::from_secs,
        )
        .min(MAX_RETRY_WAIT)
}

impl Http for Pro {
    fn get(&self, endpoint: &'static str, path: String) -> BoxFuture<'_, Result<Vec<u8>, CgError>> {
        Box::pin(async move {
            // Held across the request on purpose: one call at a time, spaced by CALL_GAP, and
            // none while a 429 is waited out.
            let mut last = self.last_call.lock().await;
            let mut retry = 0;
            let sent = loop {
                if let Some(t) = *last {
                    tokio::time::sleep_until((t + CALL_GAP).into()).await;
                }
                let sent = self
                    .client
                    .get(format!("{}/{path}", self.base))
                    .header("x-cg-pro-api-key", self.key.clone())
                    .send()
                    .await;
                *last = Some(Instant::now());
                match &sent {
                    Ok(r) if r.status() == StatusCode::TOO_MANY_REQUESTS && retry < MAX_RETRIES => {
                        let wait = retry_wait(r.headers().get(RETRY_AFTER), retry);
                        tracing::warn!(
                            endpoint,
                            wait_secs = wait.as_secs(),
                            "coingecko rate limit"
                        );
                        tokio::time::sleep(wait).await;
                        retry += 1;
                    }
                    _ => break sent,
                }
            };
            drop(last);
            // `without_url`: the URL lists up to 50 mints, noise in every log line.
            let request = |source: reqwest::Error| CgError::Request {
                endpoint,
                source: source.without_url(),
            };
            let res = sent.map_err(request)?;
            if !res.status().is_success() {
                return Err(CgError::Status {
                    endpoint,
                    status: res.status().as_u16(),
                });
            }
            Ok(res.bytes().await.map_err(request)?.to_vec())
        })
    }
}

fn decode<T: for<'de> Deserialize<'de>>(endpoint: &'static str, body: &[u8]) -> Result<T, CgError> {
    serde_json::from_slice(body).map_err(|source| CgError::Decode { endpoint, source })
}

#[derive(Deserialize)]
struct Coin {
    id: String,
}

/// The ids of the `n` (at most 250) largest coins by market cap, in either of CoinGecko's rankings:
/// the default one leaves out rehypothecated coins (those backed by coins it already counts, such
/// as JLP), and the one with them pushes others below `n`. A coin in both is repeated.
pub(crate) async fn top_coins(http: &dyn Http, n: usize) -> Result<Vec<String>, CgError> {
    let mut ids = Vec::with_capacity(2 * n);
    for rehypothecated in [false, true] {
        let path = format!(
            "coins/markets?vs_currency=usd&order=market_cap_desc&per_page={n}&page=1\
             &include_rehypothecated={rehypothecated}"
        );
        let coins: Vec<Coin> = decode("coins/markets", &http.get("coins/markets", path).await?)?;
        if coins.len() < n {
            return Err(CgError::TooFew(format!("the top {n}")));
        }
        ids.extend(coins.into_iter().map(|c| c.id));
    }
    Ok(ids)
}

/// The ids of every coin in a category, page by page.
pub(crate) async fn category_coins(
    http: &dyn Http,
    category: &str,
) -> Result<Vec<String>, CgError> {
    let mut ids = Vec::new();
    for page in 1..=MAX_PAGES {
        let path = format!(
            "coins/markets?vs_currency=usd&category={category}&per_page={PAGE_ROWS}&page={page}"
        );
        let coins: Vec<Coin> = decode("coins/markets", &http.get("coins/markets", path).await?)?;
        let last = coins.len() < PAGE_ROWS;
        ids.extend(coins.into_iter().map(|c| c.id));
        if last {
            if ids.is_empty() {
                return Err(CgError::TooFew(format!("category {category}")));
            }
            return Ok(ids);
        }
    }
    Err(CgError::CategoryTooLarge(category.to_owned()))
}

#[derive(Deserialize)]
struct ListRow {
    id: String,
    symbol: String,
    name: String,
    #[serde(default)]
    platforms: HashMap<String, IgnoredAny>,
}

/// Every coin CoinGecko lists, with the name and symbol it gives it.
pub(crate) async fn listed_coins(http: &dyn Http) -> Result<Vec<ListedCoin>, CgError> {
    const ENDPOINT: &str = "coins/list";
    let path = "coins/list?include_platform=true".to_owned();
    let rows: Vec<ListRow> = decode(ENDPOINT, &http.get(ENDPOINT, path).await?)?;
    Ok(rows
        .into_iter()
        .map(|r| ListedCoin {
            id: r.id,
            symbol: r.symbol,
            name: r.name,
            multichain: r.platforms.len() > 1,
        })
        .collect())
}

#[derive(Deserialize)]
struct Detail {
    asset_platform_id: Option<String>,
}

/// The chain a coin is native to; `None` for a coin with a chain of its own (XRP, Quantus).
pub(crate) async fn native_chain(http: &dyn Http, coin: &str) -> Result<Option<String>, CgError> {
    const ENDPOINT: &str = "coins/id";
    let path = format!(
        "coins/{coin}?localization=false&tickers=false&market_data=false&community_data=false\
         &developer_data=false"
    );
    let detail: Detail = decode(ENDPOINT, &http.get(ENDPOINT, path).await?)?;
    Ok(detail.asset_platform_id.filter(|p| !p.is_empty()))
}

/// One `/coins/list` row; also kept in the classifier's cache file.
#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ListedCoin {
    pub(crate) id: String,
    pub(crate) symbol: String,
    pub(crate) name: String,
    /// On more than one chain, so it may not be native to Solana.
    #[serde(default)]
    pub(crate) multichain: bool,
}

#[derive(Deserialize)]
struct Multi {
    data: Vec<TokenData>,
}

#[derive(Deserialize)]
struct TokenData {
    attributes: TokenAttributes,
}

#[derive(Deserialize)]
struct TokenAttributes {
    address: String,
    name: Option<String>,
    symbol: Option<String>,
    coingecko_coin_id: Option<String>,
    /// Left out for a token not created on a launchpad.
    launchpad_details: Option<IgnoredAny>,
}

/// What CoinGecko's on-chain data says of a mint; all empty for a mint it does not know.
#[derive(Debug, Default)]
pub(crate) struct Onchain {
    /// The CoinGecko coin id, `None` when CoinGecko has no coin for the mint.
    pub(crate) coin: Option<String>,
    pub(crate) name: String,
    pub(crate) symbol: String,
    /// Created on a launchpad (Pump.fun and others).
    pub(crate) launchpad: bool,
}

/// The on-chain data of each of at most `MINTS_PER_CALL` base58 mints, every one of them in the
/// answer.
pub(crate) async fn tokens(
    http: &dyn Http,
    mints: &[String],
) -> Result<HashMap<String, Onchain>, CgError> {
    const ENDPOINT: &str = "onchain/tokens/multi";
    let path = format!("onchain/networks/solana/tokens/multi/{}", mints.join(","));
    let multi: Multi = decode(ENDPOINT, &http.get(ENDPOINT, path).await?)?;
    let mut found: HashMap<String, Onchain> = multi
        .data
        .into_iter()
        .map(|t| {
            let a = t.attributes;
            let onchain = Onchain {
                coin: a.coingecko_coin_id.filter(|id| !id.is_empty()),
                name: a.name.unwrap_or_default(),
                symbol: a.symbol.unwrap_or_default(),
                launchpad: a.launchpad_details.is_some(),
            };
            (a.address, onchain)
        })
        .collect();
    Ok(mints
        .iter()
        .map(|m| (m.clone(), found.remove(m).unwrap_or_default()))
        .collect())
}

#[derive(Deserialize)]
struct Info {
    data: InfoData,
}

#[derive(Deserialize)]
struct InfoData {
    attributes: InfoAttributes,
}

#[derive(Deserialize)]
struct InfoAttributes {
    holders: Option<Holders>,
}

#[derive(Deserialize)]
struct Holders {
    count: Option<u64>,
}

/// How many wallets hold the mint, `None` when CoinGecko has not counted them or has no page for
/// the mint.
pub(crate) async fn holders(http: &dyn Http, mint: &str) -> Result<Option<u64>, CgError> {
    const ENDPOINT: &str = "onchain/tokens/info";
    let path = format!("onchain/networks/solana/tokens/{mint}/info");
    let body = match http.get(ENDPOINT, path).await {
        Err(CgError::Status { status: 404, .. }) => return Ok(None),
        res => res?,
    };
    let info: Info = decode(ENDPOINT, &body)?;
    Ok(info.data.attributes.holders.and_then(|h| h.count))
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    };

    use axum::{Router, http::header, routing::get};

    use super::*;

    /// A client of a local server that answers 429 to the first `limited` calls, and its count of
    /// calls.
    async fn limited(limited: u32) -> (Pro, Arc<AtomicU32>) {
        let calls = Arc::new(AtomicU32::new(0));
        let seen = calls.clone();
        let answer = move || async move {
            if seen.fetch_add(1, Ordering::Relaxed) < limited {
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(header::RETRY_AFTER, "0")],
                    "",
                )
            } else {
                (StatusCode::OK, [(header::RETRY_AFTER, "0")], "body")
            }
        };
        let app = Router::new().route("/x", get(answer));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move { axum::serve(listener, app).await });
        let mut pro = Pro::new("key").expect("client");
        pro.base = base;
        (pro, calls)
    }

    #[tokio::test]
    async fn a_rate_limited_call_is_sent_again() {
        let (pro, calls) = limited(2).await;
        assert_eq!(pro.get("x", "x".into()).await.expect("body"), b"body");
        assert_eq!(calls.load(Ordering::Relaxed), 3);

        let (pro, calls) = limited(u32::MAX).await;
        assert!(matches!(
            pro.get("x", "x".into()).await,
            Err(CgError::Status { status: 429, .. })
        ));
        assert_eq!(calls.load(Ordering::Relaxed), MAX_RETRIES + 1);
    }

    #[test]
    fn the_wait_follows_retry_after_within_a_minute() {
        let wait = |v: Option<&'static str>, retry| {
            retry_wait(v.map(HeaderValue::from_static).as_ref(), retry).as_secs()
        };
        assert_eq!(wait(Some("12"), 3), 12);
        assert_eq!(wait(Some("86400"), 0), 60);
        assert_eq!(wait(None, 0), 5);
        assert_eq!(wait(Some("Sat, 12 Dec 2026 20:00:00 GMT"), 2), 20);
        assert_eq!(wait(None, 40), 60);
    }
}
