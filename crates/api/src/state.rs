//! The served state: the bucket index, the per-window rankings and scheduler breakdowns a
//! background job keeps fresh, and a TTL cache for per-token answers.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::{Duration, Instant},
};

use axum::body::Bytes;
use serde::Serialize;

use crate::{
    analytics::{self, Analytics, ArbScope},
    chain::{AsOf, BUCKET_SLOTS, Chain, MAX_WINDOW_SECS, Resolved},
    error::{ApiError, from_store},
    feed::Feed,
    longtail::{Classifier, ClassifyError, CopyOf, Excluded, TokenType},
    params::{Sort, Window},
    store::{ArbAggRow, KeyCount, Span, Store, Tokens, VolumeRow},
    validators::{LeaderArbs, Names, Validator, validator_list},
};

/// How often the background job reads the newest blocks and checks the windows' age.
pub(crate) const TICK: Duration = Duration::from_secs(15);
/// A window short of some tokens' classification is recomputed at least this often.
const HELD_BACK_RETRY_SECS: u64 = 300;
/// Per-token answers kept at most; past it, expired entries go, then everything.
const CACHE_MAX_ENTRIES: usize = 50_000;

/// `x` as a percentage of `total`, as served; 0 of nothing is 0.
pub(crate) fn pct(x: f64, total: f64) -> f64 {
    if total > 0.0 {
        round2(x / total * 100.0)
    } else {
        0.0
    }
}

/// USD and rates on the wire: 2 decimal places, never `-0`.
pub(crate) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0 + 0.0
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Legs {
    two: u64,
    three: u64,
    four_plus: u64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ByProfitMint {
    sol: f64,
    stablecoin: f64,
}

/// The contract's `TokenSummary`, rounded as served.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct TokenSummary {
    pub(crate) mint: String,
    pub(crate) leakage_rate: Option<f64>,
    pub(crate) arb_value_usd: f64,
    pub(crate) volume_usd: f64,
    pub(crate) wash_volume_usd: f64,
    pub(crate) arb_count: u64,
    pub(crate) unique_searchers: u64,
    pub(crate) pool_count: u64,
    pub(crate) dex_count: u64,
    arb_count_by_legs: Legs,
    arb_value_usd_by_profit_mint: ByProfitMint,
}

impl TokenSummary {
    /// From the unrounded sums; a token with no row in a rollup has zeros there.
    pub(crate) fn new<K>(
        mint: String,
        volume: Option<&VolumeRow<K>>,
        arbs: Option<&ArbAggRow<K>>,
        pools: u64,
        dexes: u64,
    ) -> Self {
        let (vol, wash) = volume.map_or((0.0, 0.0), |v| (v.volume_usd, v.wash_usd));
        let (sol, stable, n, searchers, l2, l3, l4) = arbs.map_or((0.0, 0.0, 0, 0, 0, 0, 0), |a| {
            (
                a.sol_usd,
                a.stable_micro as f64 / 1e6,
                a.arbs,
                a.searchers,
                a.legs2,
                a.legs3,
                a.legs4p,
            )
        });
        let value = sol + stable;
        Self {
            mint,
            leakage_rate: (vol > 0.0).then(|| round2(value / vol * 1_000.0)),
            arb_value_usd: round2(value),
            volume_usd: round2(vol),
            wash_volume_usd: round2(wash),
            arb_count: n,
            unique_searchers: searchers,
            pool_count: pools,
            dex_count: dexes,
            arb_count_by_legs: Legs {
                two: l2,
                three: l3,
                four_plus: l4,
            },
            arb_value_usd_by_profit_mint: ByProfitMint {
                sol: round2(sol),
                stablecoin: round2(stable),
            },
        }
    }

    /// The value `/tokens` sorts by, as served.
    pub(crate) fn sort_value(&self, sort: Sort) -> f64 {
        match sort {
            Sort::LeakageRate => self.leakage_rate.unwrap_or(0.0),
            Sort::ArbValueUsd => self.arb_value_usd,
            Sort::VolumeUsd => self.volume_usd,
            Sort::ArbCount => self.arb_count as f64,
            Sort::UniqueSearchers => self.unique_searchers as f64,
            Sort::PoolCount => self.pool_count as f64,
        }
    }
}

/// The contract's `RankedToken`: a summary and how CoinGecko lists the token.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct RankedToken {
    #[serde(flatten)]
    pub(crate) summary: TokenSummary,
    pub(crate) coingecko_coin_id: Option<String>,
    pub(crate) token_type: TokenType,
    pub(crate) copy_of: Option<CopyOf>,
}

/// The contract's `Scheduler`.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Scheduler {
    client: String,
    leader_slots: u64,
    leader_slot_share: f64,
    arb_value_usd: f64,
    arb_value_share: f64,
    usd_per_1000_leader_slots: f64,
}

/// One window's precomputed ranking, scheduler breakdown and arb views.
pub(crate) struct WindowSnap {
    pub(crate) resolved: Resolved,
    pub(crate) computed: Instant,
    /// Tokens left out because CoinGecko could not be asked about them.
    held_back: usize,
    /// Long-tail tokens at or above the volume floor.
    pub(crate) tokens: Vec<RankedToken>,
    /// Per `Sort`, indices into `tokens` sorted by that value descending, then mint ascending.
    pub(crate) order: [Vec<u32>; 6],
    pub(crate) schedulers: Vec<Scheduler>,
    pub(crate) validators: Vec<Validator>,
    pub(crate) analytics: Analytics,
}

pub(crate) struct Cached {
    pub(crate) body: Bytes,
    pub(crate) computed: Instant,
    pub(crate) max_age: u64,
}

/// Why a window was not recomputed; logged by the refresher.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RefreshError {
    #[error("clickhouse read failed")]
    Store(#[from] clickhouse::error::Error),
    #[error("no long-tail classification")]
    Classify(#[from] ClassifyError),
}

pub(crate) struct AppState {
    pub(crate) store: Store,
    pub(crate) classifier: Classifier,
    pub(crate) feed: Feed,
    names: Names,
    chain: RwLock<Option<(Arc<Chain>, Instant)>>,
    windows: RwLock<[Option<Arc<WindowSnap>>; 4]>,
    cache: Mutex<HashMap<String, Arc<Cached>>>,
}

impl AppState {
    pub(crate) fn new(store: Store, feed: Feed, classifier: Classifier, names: Names) -> Self {
        Self {
            store,
            classifier,
            feed,
            names,
            chain: RwLock::new(None),
            windows: RwLock::new([None, None, None, None]),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// The bucket index and when it was read; `unavailable` before the first successful read.
    pub(crate) fn chain(&self) -> Result<(Arc<Chain>, Instant), ApiError> {
        self.chain
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or(ApiError::Unavailable)
    }

    pub(crate) fn window(&self, w: Window) -> Result<Arc<WindowSnap>, ApiError> {
        self.windows.read().unwrap_or_else(PoisonError::into_inner)[w.index()]
            .clone()
            .ok_or(ApiError::Unavailable)
    }

    /// A cached JSON answer under `key`, computed by `f` when missing or older than `ttl`.
    pub(crate) async fn cached<T: Serialize>(
        &self,
        key: String,
        ttl: u64,
        f: impl Future<Output = Result<T, ApiError>>,
    ) -> Result<Arc<Cached>, ApiError> {
        let hit = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .filter(|c| c.computed.elapsed().as_secs() < ttl)
            .cloned();
        if let Some(c) = hit {
            return Ok(c);
        }
        let value = f.await?;
        let body = serde_json::to_vec(&value).map_err(|e| {
            tracing::error!(error = %e, "serializing a response");
            ApiError::Internal
        })?;
        let entry = Arc::new(Cached {
            body: Bytes::from(body),
            computed: Instant::now(),
            max_age: ttl,
        });
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= CACHE_MAX_ENTRIES {
            cache.retain(|_, c| c.computed.elapsed().as_secs() < c.max_age);
            if cache.len() >= CACHE_MAX_ENTRIES {
                cache.clear();
            }
        }
        cache.insert(key, entry.clone());
        Ok(entry)
    }

    fn purge_cache(&self) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, c| c.computed.elapsed().as_secs() < c.max_age);
    }

    /// Whether the mint has any recorded activity, cached for 5 minutes either way.
    pub(crate) async fn token_exists(&self, mint: &str) -> Result<bool, ApiError> {
        let c = self
            .cached(format!("exists:{mint}"), 300, async {
                self.store
                    .token_exists(mint)
                    .await
                    .map_err(|e| from_store("token_exists", &e))
            })
            .await?;
        Ok(c.body.as_ref() == b"true")
    }

    /// The background job: reads new blocks every tick, then recomputes each window whose
    /// aggregate is about to outlive its TTL. Runs until the task is dropped.
    pub(crate) async fn run_refresher(self: Arc<Self>, limits: Arc<crate::ratelimit::RateLimits>) {
        loop {
            self.classifier.refresh_if_due().await;
            self.names.refresh_if_due().await;
            match self.refresh_chain().await {
                Ok(()) => {
                    for w in Window::ALL {
                        let stale = self.window(w).map_or(true, |s| {
                            let ttl = if s.held_back > 0 {
                                w.ttl_secs().min(HELD_BACK_RETRY_SECS)
                            } else {
                                w.ttl_secs()
                            };
                            s.computed.elapsed() + TICK >= Duration::from_secs(ttl)
                        });
                        if stale && let Err(e) = self.refresh_window(w).await {
                            tracing::warn!(
                                window = w.name(),
                                error = &e as &dyn std::error::Error,
                                "window not refreshed"
                            );
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "bucket index not refreshed"),
            }
            self.purge_cache();
            limits.forget_idle();
            tokio::time::sleep(TICK).await;
        }
    }

    pub(crate) async fn refresh_chain(&self) -> Result<(), clickhouse::error::Error> {
        let Some(coverage) = self.store.coverage().await? else {
            tracing::warn!("no atlas data in ClickHouse yet");
            return Ok(());
        };
        let current = self.chain().ok().map(|(c, _)| c);
        let from_slot = match &current {
            Some(c) => c.as_of.slot / BUCKET_SLOTS * BUCKET_SLOTS,
            None => {
                let Some((_, newest_time)) = self.store.newest_block().await? else {
                    return Ok(());
                };
                let from = coverage.bucket * BUCKET_SLOTS;
                self.store
                    .first_slot_since(from, newest_time - MAX_WINDOW_SECS)
                    .await?
                    .max(from)
            }
        };
        let rows = self.store.buckets(from_slot).await?;
        let Some(&(_, _, last_slot, last_time)) = rows.last() else {
            return Ok(());
        };
        let mut chain = current.map_or_else(
            || Chain {
                as_of: AsOf {
                    slot: last_slot,
                    time: last_time,
                },
                coverage,
                buckets: BTreeMap::new(),
            },
            |c| (*c).clone(),
        );
        chain.as_of = AsOf {
            slot: last_slot,
            time: last_time,
        };
        chain.coverage = coverage;
        chain.merge(rows.into_iter().map(|(id, b, _, _)| (id, b)));
        *self.chain.write().unwrap_or_else(PoisonError::into_inner) =
            Some((Arc::new(chain), Instant::now()));
        Ok(())
    }

    /// Recomputes one window's ranking, scheduler breakdown and arb views, long-tail tokens only.
    /// Fails, keeping the previous snapshot, before the long-tail classification is first
    /// available.
    pub(crate) async fn refresh_window(&self, w: Window) -> Result<(), RefreshError> {
        let t = Instant::now();
        let Ok((chain, _)) = self.chain() else {
            return Ok(());
        };
        let Some(r) = chain.resolve(w) else {
            return Ok(());
        };
        let prices = chain.prices(&r);
        let span = span(&r);
        let floor = w.volume_floor_usd();
        // Half a cent under the floor: a token passes on its rounded, served volume.
        let mut vols = self
            .store
            .volume_by_token(span, &prices, floor - 0.005)
            .await?;
        vols.retain(|v| round2(v.volume_usd) >= floor);
        let (first, last) = (r.first_slot(), r.as_of.slot);
        let arb_tokens = self.store.arb_tokens(first, last).await?;
        let candidates: Vec<String> = vols
            .iter()
            .map(|v| &v.key)
            .chain(&arb_tokens)
            .collect::<HashSet<_>>()
            .into_iter()
            .cloned()
            .collect();
        let Excluded {
            mints: reasons,
            held_back,
        } = self.classifier.not_long_tail(&candidates).await?;
        vols.retain(|v| !reasons.contains_key(&v.key));
        let long_tail_arb_tokens = arb_tokens
            .iter()
            .filter(|t| !reasons.contains_key(*t))
            .count() as u64;
        // An app's token outside `candidates` has no arb and a volume under the floor: it is
        // counted as long tail without a lookup.
        let excluded: Vec<String> = reasons.keys().cloned().collect();
        let mints: Vec<String> = vols.iter().map(|v| v.key.clone()).collect();
        let (arbs, pools) = if mints.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            let arbs = self
                .store
                .arbs::<String>("token", span, Tokens::Any(&mints), true)
                .await?;
            (arbs, self.store.pool_counts(span, &mints).await?)
        };
        let arbs: HashMap<&str, &ArbAggRow<String>> =
            arbs.iter().map(|a| (a.key.as_str(), a)).collect();
        let pools: HashMap<&str, (u64, u64)> = pools
            .iter()
            .map(|p| (p.token.as_str(), (p.pools, p.dexes)))
            .collect();
        let tokens: Vec<RankedToken> = vols
            .iter()
            .map(|v| {
                let (p, d) = pools.get(v.key.as_str()).copied().unwrap_or_default();
                let listing = self.classifier.listing(&v.key);
                Ok(RankedToken {
                    summary: TokenSummary::new(
                        v.key.clone(),
                        Some(v),
                        arbs.get(v.key.as_str()).copied(),
                        p,
                        d,
                    ),
                    token_type: self.classifier.token_type(&listing)?,
                    coingecko_coin_id: listing.coin,
                    copy_of: listing.copy_of,
                })
            })
            .collect::<Result<_, ClassifyError>>()?;
        let order = Sort::ALL.map(|s| sorted(&tokens, s));
        let clients: HashMap<String, String> = self
            .store
            .leader_clients(r.first_epoch, r.last_epoch, r.start_time, r.as_of.time)
            .await?
            .into_iter()
            .map(|c| (c.identity, c.client))
            .collect();
        let scope = ArbScope {
            span,
            first_slot: first,
            last_slot: last,
            excluded: &excluded,
        };
        let slots = self.store.leader_slots(first, last).await?;
        let leader_arbs = self.store.leader_arbs(scope).await?;
        let places = self.store.places(r.first_epoch, r.last_epoch).await?;
        let schedulers = schedulers(&slots, &leader_arbs, &clients);
        let names = self.names.current();
        let validators = validator_list(&slots, &leader_arbs, &clients, places, &names);
        let analytics = analytics::compute(
            &self.store,
            &chain,
            &r,
            scope,
            &reasons,
            long_tail_arb_tokens,
            &clients,
        )
        .await?;
        let n = tokens.len();
        self.windows.write().unwrap_or_else(PoisonError::into_inner)[w.index()] =
            Some(Arc::new(WindowSnap {
                resolved: r,
                computed: Instant::now(),
                held_back,
                tokens,
                order,
                schedulers,
                validators,
                analytics,
            }));
        tracing::info!(
            window = w.name(),
            tokens = n,
            excluded = excluded.len(),
            held_back,
            ms = t.elapsed().as_millis() as u64,
            "window refreshed"
        );
        Ok(())
    }
}

/// Leader slots and long-tail arb value per client; `clients` has each leader's client.
fn schedulers(
    slots: &[KeyCount<String>],
    arbs: &[LeaderArbs],
    clients: &HashMap<String, String>,
) -> Vec<Scheduler> {
    let name = |leader: &str| client_name(clients.get(leader).map(String::as_str));
    let mut by: BTreeMap<String, (u64, f64)> = BTreeMap::new();
    for s in slots {
        by.entry(name(&s.key)).or_default().0 += s.n;
    }
    for a in arbs {
        by.entry(name(&a.leader)).or_default().1 += a.usd;
    }
    scheduler_rows(by)
}

/// `validator_snapshots` has a leader's client by name; an id outside the client registry stays
/// `Unknown(N)`. Those, empty names and leaders without a snapshot are one `Unknown` group.
pub(crate) fn client_name(c: Option<&str>) -> String {
    match c {
        Some(c) if !c.is_empty() && !c.starts_with("Unknown") => c.to_owned(),
        _ => "Unknown".to_owned(),
    }
}

/// Shares and rates per client from `(leader slots, arb USD)`, sorted by slots descending, then
/// client ascending.
fn scheduler_rows(by: BTreeMap<String, (u64, f64)>) -> Vec<Scheduler> {
    let total_slots: u64 = by.values().map(|v| v.0).sum();
    let total_usd: f64 = by.values().map(|v| v.1).sum();
    let mut rows: Vec<Scheduler> = by
        .into_iter()
        .map(|(client, (slots, usd))| Scheduler {
            client,
            leader_slots: slots,
            leader_slot_share: pct(slots as f64, total_slots as f64),
            arb_value_usd: round2(usd),
            arb_value_share: pct(usd, total_usd),
            usd_per_1000_leader_slots: if slots > 0 {
                round2(usd / slots as f64 * 1_000.0)
            } else {
                0.0
            },
        })
        .collect();
    // BTreeMap iteration already ordered the clients; a stable sort keeps that for equal slots.
    rows.sort_by_key(|r| std::cmp::Reverse(r.leader_slots));
    rows
}

pub(crate) fn span(r: &Resolved) -> Span {
    Span {
        first_epoch: r.first_epoch,
        last_epoch: r.last_epoch,
        first_bucket: r.first_bucket,
        last_bucket: r.last_bucket,
    }
}

fn sorted(tokens: &[RankedToken], sort: Sort) -> Vec<u32> {
    let mut idx: Vec<u32> = (0..tokens.len() as u32).collect();
    idx.sort_by(|&a, &b| {
        let (a, b) = (&tokens[a as usize].summary, &tokens[b as usize].summary);
        b.sort_value(sort)
            .total_cmp(&a.sort_value(sort))
            .then_with(|| a.mint.cmp(&b.mint))
    });
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_is_two_places_without_negative_zero() {
        assert_eq!(round2(1.005_1), 1.01);
        assert_eq!(round2(2.344), 2.34);
        assert!(round2(-0.001).is_sign_positive());
    }

    #[test]
    fn summary_leakage_from_unrounded_sums() {
        let v = VolumeRow {
            key: (),
            volume_usd: 3_000.004,
            wash_usd: 10.0,
        };
        let a = ArbAggRow {
            key: (),
            arbs: 3,
            searchers: 2,
            sol_usd: 1.004,
            stable_micro: 2_000_000,
            legs2: 1,
            legs3: 1,
            legs4p: 1,
        };
        let s = TokenSummary::new("m".into(), Some(&v), Some(&a), 2, 1);
        assert_eq!(s.arb_value_usd, 3.0);
        assert_eq!(s.leakage_rate, Some(1.0));
        let quiet = TokenSummary::new::<()>("m".into(), None, None, 0, 0);
        assert_eq!(quiet.leakage_rate, None);
        assert_eq!(quiet.volume_usd, 0.0);
    }

    #[test]
    fn scheduler_shares_sum_to_100_with_unknown() {
        let mut by = BTreeMap::new();
        by.insert(client_name(Some("Jito Labs")), (300, 30.0));
        by.insert(client_name(Some("Unknown(16)")), (50, 0.0));
        by.entry(client_name(None)).or_insert((0, 0.0)).0 += 50;
        let rows = scheduler_rows(by);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].client, "Jito Labs");
        assert_eq!(rows[1].client, "Unknown");
        assert_eq!(rows[1].leader_slots, 100);
        let slot_share: f64 = rows.iter().map(|r| r.leader_slot_share).sum();
        assert_eq!(slot_share, 100.0);
        assert_eq!(rows[0].arb_value_share, 100.0);
        assert_eq!(rows[0].usd_per_1000_leader_slots, 100.0);
    }
}
