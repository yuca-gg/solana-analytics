//! Which tokens are long tail. A token is long tail unless CoinGecko ties its mint to a coin that
//! is a stablecoin, a wrapped, bridged or crypto-backed asset, a liquid staking token, a tokenized
//! stock or fund, native to another chain, or one of the top `TOP_N` coins by market cap, with or
//! without rehypothecated coins in the ranking. A mint CoinGecko has no coin for is long tail, but
//! for the few tokenized stocks and wrapped coins of `UNLISTED`. Base mints (SOL and the stablecoins volume is measured in) are never tokens here: the API answers
//! `unknown_token`.
//!
//! The reference sets (top coins, category members) are refreshed daily; a mint's coin id is
//! looked up once, in batches, the first time the mint is seen. A mint CoinGecko had no coin for
//! is asked again after each daily refresh, since coins get listed; its last answer stands until
//! then. A coin on several chains also needs the chain it is native to, one call per coin, kept
//! for good. All of it lives in memory, optionally mirrored to a JSON file so a restart does not
//! refetch everything.
//!
//! A mint CoinGecko has no coin for is a copy when its name and symbol (trimmed, case ignored)
//! are those of a listed coin (`/coins/list`, refreshed with the reference sets). Holders take one
//! call per mint, so no ranking waits for them: copies in a ranking are counted a few per tick,
//! once per daily refresh.
//!
//! Every long-tail token has a type: the first of `TYPE_CATEGORIES` its coin is in, else whether it
//! was created on a launchpad.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::coingecko::{self, CgError, Http, ListedCoin, MINTS_PER_CALL, Onchain};

/// Coins at or above this market cap rank are majors.
pub(crate) const TOP_N: usize = 200;

/// Why a token is not long tail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Reason {
    Stablecoin,
    Wrapped,
    LiquidStaking,
    TokenizedAsset,
    TopMarketCap,
}

/// CoinGecko categories whose coins are not long tail, by precedence: a coin in several takes
/// the first one's reason, and any of them goes before `TopMarketCap`.
///
/// Tokenized stocks and funds are listed by issuer: CoinGecko's broad `tokenized-products` also
/// holds tokens of projects about real-world assets (Parcl, AgriDex), and its `tokenized-stock`
/// misses funds and some Backpack stocks. `tokenized-pre-ipo-stocks` includes PreStocks.
pub(crate) const CATEGORIES: [(&str, Reason); 12] = [
    ("stablecoins", Reason::Stablecoin),
    ("yield-bearing-stablecoins", Reason::Stablecoin),
    ("wrapped-tokens", Reason::Wrapped),
    ("bridged-tokens", Reason::Wrapped),
    ("asset-backed-tokens", Reason::Wrapped),
    ("liquid-staking-tokens", Reason::LiquidStaking),
    ("liquid-staked-sol", Reason::LiquidStaking),
    ("liquid-restaked-sol", Reason::LiquidStaking),
    ("xstocks-ecosystem", Reason::TokenizedAsset),
    ("ondo-tokenized-assets", Reason::TokenizedAsset),
    ("backpack-securities-ecosystem", Reason::TokenizedAsset),
    ("tokenized-pre-ipo-stocks", Reason::TokenizedAsset),
];

/// Tokenized stocks and wrapped coins CoinGecko has no coin for: no category can tell them. By mint
/// only, since memecoins and fakes carry the same names. Each Backpack mint has the issuer's freeze
/// and metadata authority, the freeze authority of its listed stocks; each wrapped coin trades at
/// the price of the coin it stands for. Checked 2026-12-14.
const UNLISTED: [(Reason, &[&str]); 2] = [
    (
        Reason::TokenizedAsset,
        &[
            "ANTBTZQ1EUuTxUs3tfeampxdqTWPHmwyJmcWj4xoAyNe",
            "BXBLRssB9cU9QxHZL9dGZXzXzXergzbpky3pLkb6wK9i",
            "BRKyxuqqxN4ZdGZ5JfQeP4uUCovKy71zqhLDFC3JXFNk",
            "BLKKYfF41c6xRPrtX1rdYbxLE1xxEdZUnxQsB5hcZ8Nf",
            "BEBVfXZ8uCxRBuunEbW9wcq9r7W9ySNo14oJBJkDgpZx",
            "CBRSFBbQPpp77NpMcwbTN6fhBHmZM94oFLJvruytw4Fi",
            "CAKEcebDN4vqwAHBgj4ApzBvYCXsLWdsqCfFHNfW6Rui",
            "NETqruv6aqCknkyHpuMCBiBM3kxkhTEMPqhqNNUWFUe",
            "CRWVJeR2yEZuDUKYfGuKCHvLz8ywn4LGvovHfy5WiFmi",
            "RACEyWiM2ztEZcJx2AHXU2eWjhxU57x3vXn92b39dLD",
            "RENzhrJQgmAnfcLhU1U5XwAMc6TC15UA6jCbPBaasnj",
            "NQ5hSuXQZrbnrwcDVk2qN73njjd3E3v3badYHnj5thF",
            "MSFThX899B1DddH5jkyMpdArWXzP85VXLYDrbGGcRJM",
            "MNSTy46haEN7sEaeXAWBXG6zHaRikCvqf3krAEDzxr2",
            "NFLX7qV57zuVxCoHy3s1jiGZyALraLNwttbxdvmYJLJ",
            "oPNWKYTYJyEs2RbpjUXfCTxrNtiTjTcz3ipvUvBBAH2",
            "PUSAG1stksTcAoK9MjinEHUwAYRJsbovywYCk37m6hy",
            "UVXY4ojmAMTaPwUmrRmcuxWHjMHCbz3BxX2RBMzjYKx",
            "SQQQAa3gUxgnqcEsdjPA4RQNQBgB97TnG2hJhk2WaGE",
            "RUKx7nBgm94pwRPbVm99xYVdcTDTUyGs8Cw3VSYQXHf",
            "EWY4owSJYMpwN33qGDu5gGxpkQkpMJu8ZUsQJaNZG5dv",
        ],
    ),
    // NEAR, Monero and Cardano.
    (
        Reason::Wrapped,
        &[
            "3ZLekZYq2qkZiSpnSvabjit34tUkjSwD1JFuW9as9wBG",
            "WXMRyRZhsa19ety5erZhHg4N3xj3EVN92u94422teJp",
            "cbADAmv9issuPfhFwyQG3xac4DGPd1LDSt1oz7vwJsg",
        ],
    ),
];

/// Why a mint of `UNLISTED` is not long tail.
fn unlisted(mint: &str) -> Option<Reason> {
    let group = UNLISTED.iter().find(|(_, mints)| mints.contains(&mint));
    group.map(|&(reason, _)| reason)
}

/// The contract's `TokenType`: what kind of long-tail token it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TokenType {
    Meme,
    Rwa,
    Ai,
    Depin,
    Gaming,
    Defi,
    Launchpad,
    Other,
}

/// CoinGecko categories that give a coin its type, by precedence: a coin in several takes the
/// first one's.
const TYPE_CATEGORIES: [(&str, TokenType); 7] = [
    ("meme-token", TokenType::Meme),
    ("real-world-assets-rwa", TokenType::Rwa),
    ("artificial-intelligence", TokenType::Ai),
    ("depin", TokenType::Depin),
    ("gaming", TokenType::Gaming),
    ("non-fungible-tokens-nft", TokenType::Gaming),
    ("decentralized-finance-defi", TokenType::Defi),
];

/// Every category the reference sets hold.
pub(crate) fn category_ids() -> impl Iterator<Item = &'static str> {
    let excluded = CATEGORIES.iter().map(|&(cat, _)| cat);
    excluded.chain(TYPE_CATEGORIES.iter().map(|&(cat, _)| cat))
}

/// CoinGecko's id of Solana as an asset platform.
const SOLANA: &str = "solana";
/// Holder counts fetched per refresher tick at most, so a tick stays short.
const HOLDERS_PER_TICK: usize = 40;

const REFRESH_EVERY: Duration = Duration::from_secs(24 * 3600);
const RETRY_AFTER: Duration = Duration::from_secs(300);

/// The contract's `Classification`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Classification {
    pub(crate) long_tail: bool,
    pub(crate) reason: Option<Reason>,
    pub(crate) coingecko_coin_id: Option<String>,
    /// `None` when not long tail.
    pub(crate) token_type: Option<TokenType>,
    pub(crate) copy_of: Option<CopyOf>,
}

/// The contract's `CopyOf`: the listed coin a mint without a coin copies the name and symbol of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct CopyOf {
    pub(crate) coingecko_coin_id: String,
    /// The copy's own name and symbol, as its on-chain data spells them.
    pub(crate) name: String,
    pub(crate) symbol: String,
    /// Holders of the copy, `None` when they were not looked up yet or CoinGecko has no count.
    pub(crate) holders: Option<u64>,
}

/// How CoinGecko lists a looked-up mint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Listing {
    /// The CoinGecko coin id, `None` when CoinGecko has none.
    pub(crate) coin: Option<String>,
    pub(crate) copy_of: Option<CopyOf>,
    /// Created on a launchpad.
    pub(crate) launchpad: bool,
}

/// A looked-up mint; also the cache file's `mints` values.
#[derive(Serialize, Deserialize)]
struct Known {
    #[serde(flatten)]
    listing: Listing,
    /// Unix seconds of the coin lookup.
    #[serde(default = "unix_now")]
    looked_up_at: i64,
    /// Unix seconds of the holder lookup, 0 before it.
    #[serde(default)]
    holders_at: i64,
}

impl Known {
    /// No coin, and not asked since the reference sets were refreshed.
    fn is_stale(&self, refs: &Refs) -> bool {
        self.listing.coin.is_none() && self.looked_up_at < refs.sets.refreshed_at
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ClassifyError {
    #[error("the CoinGecko reference sets have not loaded yet")]
    NotReady,
    #[error("looking up a mint's CoinGecko coin failed")]
    Lookup(#[source] CgError),
}

/// The reference sets as fetched; also the cache file's `refs`.
#[derive(Debug, Serialize, Deserialize)]
struct RefSets {
    /// Unix seconds of the fetch.
    refreshed_at: i64,
    top: Vec<String>,
    categories: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    listed: Vec<ListedCoin>,
}

/// The key a copy and its coin share: name and symbol, trimmed and lowercased.
fn name_key(name: &str, symbol: &str) -> (String, String) {
    (name.trim().to_lowercase(), symbol.trim().to_lowercase())
}

struct Refs {
    sets: RefSets,
    /// Every coin id that is not long tail, with its reason.
    excluded: HashMap<String, Reason>,
    /// Type by coin id, for the coins in a type's category.
    types: HashMap<String, TokenType>,
    /// Listed coin id by `name_key`; the lowest id when several coins share one.
    by_name: HashMap<(String, String), String>,
    /// Coins on more than one chain.
    multichain: HashSet<String>,
}

/// CoinGecko's native chain per coin id, `None` for a coin with a chain of its own.
type NativeChains = HashMap<String, Option<String>>;

impl Refs {
    fn new(sets: RefSets) -> Self {
        let mut excluded = HashMap::new();
        for (cat, reason) in CATEGORIES {
            for id in sets.categories.get(cat).into_iter().flatten() {
                excluded.entry(id.clone()).or_insert(reason);
            }
        }
        for id in &sets.top {
            excluded.entry(id.clone()).or_insert(Reason::TopMarketCap);
        }
        let mut types = HashMap::new();
        for (cat, token_type) in TYPE_CATEGORIES {
            for id in sets.categories.get(cat).into_iter().flatten() {
                types.entry(id.clone()).or_insert(token_type);
            }
        }
        let mut by_name = HashMap::new();
        for c in &sets.listed {
            by_name
                .entry(name_key(&c.name, &c.symbol))
                .and_modify(|id: &mut String| {
                    if c.id < *id {
                        id.clone_from(&c.id);
                    }
                })
                .or_insert_with(|| c.id.clone());
        }
        let multichain = sets
            .listed
            .iter()
            .filter(|c| c.multichain)
            .map(|c| c.id.clone())
            .collect();
        Self {
            sets,
            excluded,
            types,
            by_name,
            multichain,
        }
    }

    /// Whether the coin's native chain decides and is not known yet.
    fn needs_native(&self, coin: &str, native: &NativeChains) -> bool {
        self.multichain.contains(coin)
            && !self.excluded.contains_key(coin)
            && !native.contains_key(coin)
    }

    /// Why a coin is not long tail.
    fn reason(&self, coin: &str, native: &NativeChains) -> Option<Reason> {
        self.excluded.get(coin).copied().or_else(|| {
            let chain = native.get(coin)?;
            (self.multichain.contains(coin) && chain.as_deref() != Some(SOLANA))
                .then_some(Reason::Wrapped)
        })
    }

    /// The type of a long-tail mint.
    fn token_type(&self, l: &Listing) -> TokenType {
        let by_category = l.coin.as_ref().and_then(|id| self.types.get(id).copied());
        by_category.unwrap_or(if l.launchpad {
            TokenType::Launchpad
        } else {
            TokenType::Other
        })
    }

    /// The listed coin a mint copies: it has no coin, and a listed coin has its name and symbol.
    fn copied(&self, t: &Onchain) -> Option<&str> {
        if t.coin.is_some() || t.name.trim().is_empty() || t.symbol.trim().is_empty() {
            return None;
        }
        self.by_name
            .get(&name_key(&t.name, &t.symbol))
            .map(String::as_str)
    }
}

#[derive(Serialize)]
struct CacheOut<'a> {
    refs: Option<&'a RefSets>,
    mints: &'a HashMap<String, Known>,
    native: &'a NativeChains,
}

#[derive(Deserialize)]
struct CacheIn {
    refs: Option<RefSets>,
    mints: HashMap<String, Known>,
    #[serde(default)]
    native: NativeChains,
}

/// The mints to leave out of the long tail.
#[derive(Debug, PartialEq)]
pub(crate) struct Excluded {
    /// Each with its reason, `None` while undecided: CoinGecko could not be asked.
    pub(crate) mints: HashMap<String, Option<Reason>>,
    /// How many of them are undecided.
    pub(crate) held_back: usize,
}

pub(crate) struct Classifier {
    http: Box<dyn Http>,
    cache_path: Option<PathBuf>,
    refs: RwLock<Option<Arc<Refs>>>,
    /// Every looked-up mint.
    coins: Mutex<HashMap<String, Known>>,
    /// The native chain of every coin on several chains met so far.
    native: Mutex<NativeChains>,
    /// Ranked copies whose holders are due.
    uncounted: Mutex<BTreeSet<String>>,
    next_refresh: Mutex<Instant>,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Classifier {
    /// Starts from the cache file when one is given and readable; empty otherwise.
    pub(crate) fn new(http: Box<dyn Http>, cache_path: Option<PathBuf>) -> Self {
        let cached = cache_path.as_ref().and_then(|p| {
            let bytes = match std::fs::read(p) {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(e) => {
                    tracing::warn!(path = %p.display(), error = %e, "coingecko cache unreadable");
                    return None;
                }
            };
            serde_json::from_slice::<CacheIn>(&bytes)
                .inspect_err(|e| {
                    tracing::warn!(path = %p.display(), error = %e, "coingecko cache unparsable");
                })
                .ok()
        });
        let (refs, coins, native) = cached.map_or_else(
            || (None, HashMap::new(), HashMap::new()),
            |c| (c.refs, c.mints, c.native),
        );
        // Sets saved before a category was added are due at once.
        let complete = refs
            .as_ref()
            .filter(|r| category_ids().all(|cat| r.categories.contains_key(cat)));
        let next = complete.map_or_else(Instant::now, |r| {
            let age = Duration::from_secs((unix_now() - r.refreshed_at).max(0) as u64);
            Instant::now() + REFRESH_EVERY.saturating_sub(age)
        });
        if let Some(r) = &refs {
            tracing::info!(
                mints = coins.len(),
                refreshed_at = r.refreshed_at,
                "coingecko cache loaded"
            );
        }
        Self {
            http,
            cache_path,
            refs: RwLock::new(refs.map(|r| Arc::new(Refs::new(r)))),
            coins: Mutex::new(coins),
            native: Mutex::new(native),
            uncounted: Mutex::default(),
            next_refresh: Mutex::new(next),
        }
    }

    fn refs(&self) -> Result<Arc<Refs>, ClassifyError> {
        self.refs
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or(ClassifyError::NotReady)
    }

    /// Unix seconds of the reference sets in use; `None` before they first load.
    pub(crate) fn refreshed_at(&self) -> Option<i64> {
        self.refs().ok().map(|r| r.sets.refreshed_at)
    }

    /// The refresher's work per tick: the reference sets when due, then a few holder counts.
    pub(crate) async fn refresh_if_due(&self) {
        self.refresh_refs_if_due().await;
        self.count_holders().await;
    }

    /// Refetches the reference sets when they are a day old (or missing). On failure the sets in
    /// use stay, and the next try is in 5 minutes.
    async fn refresh_refs_if_due(&self) {
        let now = Instant::now();
        {
            let mut next = self
                .next_refresh
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if now < *next {
                return;
            }
            *next = now + RETRY_AFTER;
        }
        let sets = match self.fetch_refs().await {
            Ok(s) => s,
            Err(e) => {
                let kept = self.refs().is_ok();
                tracing::warn!(
                    error = &e as &dyn std::error::Error,
                    keeping_last = kept,
                    "coingecko reference sets not refreshed"
                );
                return;
            }
        };
        tracing::info!(top = sets.top.len(), "coingecko reference sets refreshed");
        let previous = self.refreshed_at().unwrap_or(0);
        *self.refs.write().unwrap_or_else(PoisonError::into_inner) =
            Some(Arc::new(Refs::new(sets)));
        // Mints without a coin are asked again when next seen; forget those not seen for a day.
        self.coins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, k| k.listing.coin.is_some() || k.looked_up_at >= previous);
        *self
            .next_refresh
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = now + REFRESH_EVERY;
        self.save().await;
    }

    async fn fetch_refs(&self) -> Result<RefSets, CgError> {
        let top = coingecko::top_coins(&*self.http, TOP_N).await?;
        let mut categories = BTreeMap::new();
        for cat in category_ids() {
            categories.insert(
                cat.to_owned(),
                coingecko::category_coins(&*self.http, cat).await?,
            );
        }
        Ok(RefSets {
            refreshed_at: unix_now(),
            top,
            categories,
            listed: coingecko::listed_coins(&*self.http).await?,
        })
    }

    /// Looks up the coin id of every mint not seen before or due again, `MINTS_PER_CALL` per
    /// call, then the native chain of each of their coins that needs it, one call each. Returns
    /// how many it looked up. Stops at the first failed call; what was found until then is kept.
    async fn lookup(&self, refs: &Refs, mints: &[String]) -> Result<usize, CgError> {
        let mut missing: Vec<String> = {
            let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
            mints
                .iter()
                .filter(|m| coins.get(*m).is_none_or(|k| k.is_stale(refs)))
                .cloned()
                .collect()
        };
        missing.sort_unstable();
        missing.dedup();
        for chunk in missing.chunks(MINTS_PER_CALL) {
            for (mint, t) in coingecko::tokens(&*self.http, chunk).await? {
                let mut coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
                // The last holder count stands until the next one.
                let (holders, holders_at) = coins.get(&mint).map_or((None, 0), |k| {
                    let copy = k.listing.copy_of.as_ref();
                    (copy.and_then(|c| c.holders), k.holders_at)
                });
                let copy_of = refs.copied(&t).map(str::to_owned).map(|id| CopyOf {
                    coingecko_coin_id: id,
                    name: t.name,
                    symbol: t.symbol,
                    holders,
                });
                let known = Known {
                    listing: Listing {
                        coin: t.coin,
                        copy_of,
                        launchpad: t.launchpad,
                    },
                    looked_up_at: unix_now(),
                    holders_at,
                };
                coins.insert(mint, known);
            }
        }
        let unplaced: BTreeSet<String> = {
            let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
            let native = self.native.lock().unwrap_or_else(PoisonError::into_inner);
            mints
                .iter()
                .filter_map(|m| coins.get(m)?.listing.coin.as_ref())
                .filter(|id| refs.needs_native(id, &native))
                .cloned()
                .collect()
        };
        let looked_up = missing.len() + unplaced.len();
        for id in unplaced {
            let chain = coingecko::native_chain(&*self.http, &id).await?;
            self.native
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, chain);
        }
        Ok(looked_up)
    }

    /// Counts the holders of up to `HOLDERS_PER_TICK` ranked copies that are due. A failed call
    /// ends the round; its mint is due again the next time a ranking lists it.
    async fn count_holders(&self) {
        let mut counted = 0;
        while counted < HOLDERS_PER_TICK {
            let next = self
                .uncounted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_first();
            let Some(mint) = next else { break };
            let holders = match coingecko::holders(&*self.http, &mint).await {
                Ok(h) => h,
                Err(e) => {
                    tracing::warn!(
                        error = &e as &dyn std::error::Error,
                        "coingecko holder count failed"
                    );
                    break;
                }
            };
            counted += 1;
            let mut coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(k) = coins.get_mut(&mint) {
                k.holders_at = unix_now();
                if let Some(c) = &mut k.listing.copy_of {
                    c.holders = holders;
                }
            }
        }
        if counted > 0 {
            self.save().await;
        }
    }

    /// The mints among `mints` that are not long tail, or that could not be classified (a failed
    /// lookup, logged; retried on the next call). For the refresher only.
    pub(crate) async fn not_long_tail(&self, mints: &[String]) -> Result<Excluded, ClassifyError> {
        let refs = self.refs()?;
        let t = Instant::now();
        match self.lookup(&refs, mints).await {
            Ok(0) => {}
            Ok(n) => {
                tracing::info!(
                    lookups = n,
                    ms = t.elapsed().as_millis() as u64,
                    "coingecko coins looked up"
                );
                self.save().await;
            }
            Err(e) => {
                tracing::warn!(
                    error = &e as &dyn std::error::Error,
                    "coingecko lookup failed, unclassified mints held back"
                );
                self.save().await;
            }
        }
        let mut out = Excluded {
            mints: HashMap::new(),
            held_back: 0,
        };
        for m in mints {
            let reason = match self.known(&refs, m) {
                Some(None) => continue,
                known => known.flatten(),
            };
            if out.mints.insert(m.clone(), reason).is_none() {
                out.held_back += usize::from(reason.is_none());
            }
        }
        Ok(out)
    }

    /// Why a mint is not long tail (`Some(None)`: it is) by what was looked up so far, `None` when
    /// that does not tell.
    fn known(&self, refs: &Refs, mint: &str) -> Option<Option<Reason>> {
        if let Some(reason) = unlisted(mint) {
            return Some(Some(reason));
        }
        let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(coin) = &coins.get(mint)?.listing.coin else {
            return Some(None);
        };
        let native = self.native.lock().unwrap_or_else(PoisonError::into_inner);
        (!refs.needs_native(coin, &native)).then(|| refs.reason(coin, &native))
    }

    /// Whether a mint is long tail, without asking CoinGecko: `None` until `learn` has looked it
    /// up.
    pub(crate) fn is_long_tail(&self, mint: &str) -> Option<bool> {
        self.known(&*self.refs().ok()?, mint)
            .map(|reason| reason.is_none())
    }

    /// Looks up the mints not seen before (kept in memory; the refresher's next save writes them
    /// out).
    pub(crate) async fn learn(&self, mints: &[String]) -> Result<(), ClassifyError> {
        let refs = self.refs()?;
        let n = self
            .lookup(&refs, mints)
            .await
            .map_err(ClassifyError::Lookup)?;
        tracing::debug!(lookups = n, "coingecko coins looked up");
        Ok(())
    }

    /// One mint's classification, looking it up when it was never seen (kept in memory; the
    /// refresher's next save writes it out).
    pub(crate) async fn classify(&self, mint: &str) -> Result<Classification, ClassifyError> {
        self.learn(&[mint.to_owned()]).await?;
        let refs = self.refs()?;
        let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
        let l = coins
            .get(mint)
            .map(|k| k.listing.clone())
            .unwrap_or_default();
        let native = self.native.lock().unwrap_or_else(PoisonError::into_inner);
        let by_coin = || refs.reason(l.coin.as_deref()?, &native);
        let reason = unlisted(mint).or_else(by_coin);
        Ok(Classification {
            long_tail: reason.is_none(),
            token_type: reason.is_none().then(|| refs.token_type(&l)),
            reason,
            coingecko_coin_id: l.coin,
            copy_of: l.copy_of.filter(|_| reason.is_none()),
        })
    }

    /// What the last lookup found for a ranked mint; empty for a mint never looked up. A copy
    /// whose holders were not counted since the last daily refresh is queued for it.
    pub(crate) fn listing(&self, mint: &str) -> Listing {
        let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(k) = coins.get(mint) else {
            return Listing::default();
        };
        if k.listing.copy_of.is_some() && k.holders_at < self.refreshed_at().unwrap_or(0) {
            self.uncounted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(mint.to_owned());
        }
        k.listing.clone()
    }

    /// The type of a ranked mint, by what `listing` says of it.
    pub(crate) fn token_type(&self, listing: &Listing) -> Result<TokenType, ClassifyError> {
        Ok(self.refs()?.token_type(listing))
    }

    /// Mirrors the state to the cache file, through a temporary file and a rename.
    async fn save(&self) {
        let Some(path) = &self.cache_path else { return };
        let refs = self.refs().ok();
        let body = {
            let coins = self.coins.lock().unwrap_or_else(PoisonError::into_inner);
            let native = self.native.lock().unwrap_or_else(PoisonError::into_inner);
            serde_json::to_vec(&CacheOut {
                refs: refs.as_ref().map(|r| &r.sets),
                mints: &coins,
                native: &native,
            })
        };
        let tmp = path.with_extension("tmp");
        let res = match body {
            Ok(b) => match tokio::fs::write(&tmp, b).await {
                Ok(()) => tokio::fs::rename(&tmp, path).await,
                Err(e) => Err(e),
            },
            Err(e) => Err(e.into()),
        };
        if let Err(e) = res {
            tracing::warn!(path = %path.display(), error = %e, "coingecko cache not written");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    type Answer = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

    /// The one coin of `Fake::with`'s ranking with rehypothecated coins.
    const REHYPOTHECATED: &str = "rehypothecated-coin";

    /// Canned CoinGecko: `answer(path)` gives the body, `None` fails the call with HTTP 503.
    pub(crate) struct Fake {
        answer: Answer,
        pub(crate) calls: Arc<AtomicUsize>,
    }

    impl Fake {
        pub(crate) fn new(answer: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Self {
            Self {
                answer: Box::new(answer),
                calls: Arc::new(AtomicUsize::new(0)),
            }
        }

        /// Every call fails.
        pub(crate) fn down() -> Self {
            Self::new(|_| None)
        }

        /// A CoinGecko where `coins` maps mint to coin id; `top` and each category's members are
        /// given as coin ids. The ranking with rehypothecated coins holds `REHYPOTHECATED` and
        /// none of `top`.
        pub(crate) fn with(top: &[&str], cats: &[(&str, &[&str])], coins: &[(&str, &str)]) -> Self {
            let list = |ids: &[&str]| {
                serde_json::to_string(
                    &ids.iter()
                        .map(|id| serde_json::json!({ "id": id }))
                        .collect::<Vec<_>>(),
                )
                .unwrap_or_default()
            };
            // Padded to a full top list with coins no mint maps to.
            let filler: Vec<String> = (top.len()..TOP_N).map(|i| format!("filler-{i}")).collect();
            let padded: Vec<&str> = top
                .iter()
                .copied()
                .chain(filler.iter().map(String::as_str))
                .collect();
            let top = list(&padded);
            let rehypothecated = list(&[REHYPOTHECATED; TOP_N]);
            let cats: HashMap<String, String> = cats
                .iter()
                .map(|(c, ids)| ((*c).to_owned(), list(ids)))
                .collect();
            let coins: HashMap<String, String> = coins
                .iter()
                .map(|(m, c)| ((*m).to_owned(), (*c).to_owned()))
                .collect();
            Self::new(move |path| {
                if let Some(rest) = path.strip_prefix("onchain/networks/solana/tokens/multi/") {
                    let data: Vec<_> = rest
                        .split(',')
                        .filter_map(|m| {
                            let id = coins.get(m)?;
                            Some(serde_json::json!({ "attributes": {
                                "address": m, "symbol": "X", "coingecko_coin_id": id
                            }}))
                        })
                        .collect();
                    return Some(serde_json::json!({ "data": data }).to_string());
                }
                if path == "coins/list?include_platform=true" {
                    return Some("[]".to_owned());
                }
                if path.contains("include_rehypothecated=true") {
                    return Some(rehypothecated.clone());
                }
                if path.contains("order=market_cap_desc") {
                    return Some(top.clone());
                }
                let cat = path.split("category=").nth(1)?.split('&').next()?;
                if !path.ends_with("&page=1") {
                    return Some("[]".to_owned());
                }
                Some(cats.get(cat).cloned().unwrap_or_else(|| "[]".to_owned()))
            })
        }
    }

    impl Http for Fake {
        fn get(
            &self,
            endpoint: &'static str,
            path: String,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<Vec<u8>, CgError>> + Send + '_>> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let out = (self.answer)(&path)
                .map(String::into_bytes)
                .ok_or(CgError::Status {
                    endpoint,
                    status: 503,
                });
            Box::pin(async move { out })
        }
    }

    fn sample() -> Fake {
        Fake::with(
            &["usd-coin", "jupiter", "bitcoin", "jito-staked-sol"],
            &[
                ("stablecoins", &["usd-coin", "global-dollar"]),
                ("yield-bearing-stablecoins", &["syrupusdc"]),
                (
                    "wrapped-tokens",
                    &["coinbase-wrapped-btc", "wrapped-btc-wormhole"],
                ),
                (
                    "bridged-tokens",
                    &["wrapped-btc-wormhole", "ethereum-wormhole"],
                ),
                ("liquid-staking-tokens", &["jito-staked-sol"]),
                ("liquid-staked-sol", &["jito-staked-sol", "msol"]),
                ("liquid-restaked-sol", &["kyros-restaked-sol"]),
                ("asset-backed-tokens", &["zeus-netwok-zbtc"]),
                ("xstocks-ecosystem", &["tesla-xstock"]),
                ("ondo-tokenized-assets", &["ondo-fund"]),
                ("backpack-securities-ecosystem", &["reddit-backpack"]),
                ("tokenized-pre-ipo-stocks", &["openai-prestocks"]),
                ("meme-token", &["some-memecoin", "ai-meme"]),
                ("real-world-assets-rwa", &["parcl", "tesla-xstock"]),
                ("artificial-intelligence", &["ai-meme", "ai-depin"]),
                ("depin", &["ai-depin"]),
                ("gaming", &["some-game"]),
                ("non-fungible-tokens-nft", &["some-nft"]),
                ("decentralized-finance-defi", &["some-nft", "some-dex"]),
            ],
            &[
                ("MintUsdg", "global-dollar"),
                ("MintCbbtc", "coinbase-wrapped-btc"),
                ("MintWbtc", "wrapped-btc-wormhole"),
                ("MintWeth", "ethereum-wormhole"),
                ("MintJito", "jito-staked-sol"),
                ("MintJup", "jupiter"),
                ("MintJlp", REHYPOTHECATED),
                ("MintMeme", "some-memecoin"),
                ("MintZbtc", "zeus-netwok-zbtc"),
                ("MintTesla", "tesla-xstock"),
            ],
        )
    }

    fn strings(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    fn excluded(mints: &[(&str, Option<Reason>)]) -> Excluded {
        Excluded {
            mints: mints.iter().map(|&(m, r)| (m.to_owned(), r)).collect(),
            held_back: mints.iter().filter(|(_, r)| r.is_none()).count(),
        }
    }

    #[tokio::test]
    async fn each_reason_and_its_precedence() {
        let c = Classifier::new(Box::new(sample()), None);
        c.refresh_if_due().await;
        let reason = async |m: &str| c.classify(m).await.expect("classified").reason;
        assert_eq!(reason("MintUsdg").await, Some(Reason::Stablecoin));
        assert_eq!(reason("MintCbbtc").await, Some(Reason::Wrapped));
        assert_eq!(reason("MintWeth").await, Some(Reason::Wrapped));
        assert_eq!(reason("MintZbtc").await, Some(Reason::Wrapped));
        assert_eq!(reason("MintTesla").await, Some(Reason::TokenizedAsset));
        // Each is in only one of the two rankings.
        assert_eq!(reason("MintJup").await, Some(Reason::TopMarketCap));
        assert_eq!(reason("MintJlp").await, Some(Reason::TopMarketCap));
        // In a liquid staking category and in the top list: the category wins.
        assert_eq!(reason("MintJito").await, Some(Reason::LiquidStaking));
        // Wrapped and bridged at once: one reason.
        assert_eq!(reason("MintWbtc").await, Some(Reason::Wrapped));

        let meme = c.classify("MintMeme").await.expect("classified");
        assert_eq!(
            meme,
            Classification {
                long_tail: true,
                reason: None,
                coingecko_coin_id: Some("some-memecoin".into()),
                token_type: Some(TokenType::Meme),
                copy_of: None,
            }
        );
        let unknown = c.classify("MintNobody").await.expect("classified");
        assert!(unknown.long_tail);
        assert_eq!(unknown.coingecko_coin_id, None);
    }

    /// `sample()` with mints named after their coin, `-pad` at the end for one created on a
    /// launchpad; `nobody` has no coin.
    #[tokio::test]
    async fn unlisted_stocks_and_wrapped_coins_are_not_long_tail() {
        let mints: HashSet<&str> = UNLISTED.iter().flat_map(|(_, m)| *m).copied().collect();
        assert_eq!(mints.len(), 24);
        assert!(mints.iter().all(|m| crate::params::mint(m).is_ok()));

        let c = Classifier::new(Box::new(sample()), None);
        c.refresh_if_due().await;
        let (stock, coin) = (UNLISTED[0].1[0], UNLISTED[1].1[0]);
        for (mint, reason) in [(stock, Reason::TokenizedAsset), (coin, Reason::Wrapped)] {
            assert_eq!(c.is_long_tail(mint), Some(false));
            assert_eq!(
                c.classify(mint).await.expect("classified"),
                Classification {
                    long_tail: false,
                    reason: Some(reason),
                    coingecko_coin_id: None,
                    token_type: None,
                    copy_of: None,
                }
            );
        }
        let mints = strings(&[stock, "MintNobody", coin]);
        assert_eq!(
            c.not_long_tail(&mints).await.expect("classified"),
            excluded(&[
                (stock, Some(Reason::TokenizedAsset)),
                (coin, Some(Reason::Wrapped))
            ])
        );
    }

    fn with_launchpads() -> Fake {
        let base = sample();
        Fake::new(move |path| {
            let Some(rest) = path.strip_prefix("onchain/networks/solana/tokens/multi/") else {
                return (base.answer)(path);
            };
            let data: Vec<_> = rest
                .split(',')
                .map(|m| {
                    let coin = m.strip_suffix("-pad").unwrap_or(m);
                    let mut t = serde_json::json!({
                        "address": m,
                        "coingecko_coin_id": (coin != "nobody").then_some(coin),
                    });
                    if coin != m {
                        t["launchpad_details"] = serde_json::json!({
                            "graduation_percentage": null, "completed": false,
                            "completed_at": null, "migrated_destination_pool_address": null
                        });
                    }
                    serde_json::json!({ "attributes": t })
                })
                .collect();
            Some(serde_json::json!({ "data": data }).to_string())
        })
    }

    #[tokio::test]
    async fn each_type_and_its_precedence() {
        let dir = std::env::temp_dir().join(format!("atlas-cg-types-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("cg.json");
        let c = Classifier::new(Box::new(with_launchpads()), Some(path.clone()));
        c.refresh_if_due().await;
        let types = [
            ("ai-meme", TokenType::Meme),
            ("parcl", TokenType::Rwa),
            ("ai-depin", TokenType::Ai),
            ("some-game", TokenType::Gaming),
            ("some-nft", TokenType::Gaming),
            ("some-dex", TokenType::Defi),
            // A category goes before the launchpad.
            ("some-memecoin-pad", TokenType::Meme),
            // Listed, in no category.
            ("uncategorized-pad", TokenType::Launchpad),
            ("uncategorized", TokenType::Other),
            ("nobody-pad", TokenType::Launchpad),
            ("nobody", TokenType::Other),
        ];
        c.not_long_tail(&types.map(|(m, _)| m.to_owned()))
            .await
            .expect("ready");
        // Same types in a ranking and in a token's detail, and again from the cache file.
        let warm = Classifier::new(Box::new(Fake::down()), Some(path));
        for c in [&c, &warm] {
            for (mint, token_type) in types {
                let detail = c.classify(mint).await.expect("classified");
                assert_eq!(detail.token_type, Some(token_type), "{mint}");
                let ranked = c.token_type(&c.listing(mint)).expect("ready");
                assert_eq!(ranked, token_type, "{mint}");
            }
        }
        // Not long tail: no type, even in a type's category and from a launchpad.
        let stock = c.classify("tesla-xstock-pad").await.expect("classified");
        assert_eq!(stock.reason, Some(Reason::TokenizedAsset));
        assert_eq!(stock.token_type, None);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// Sets that only lack a type's category are due at once; complete ones are not.
    #[tokio::test]
    async fn saved_sets_without_a_type_category_are_due() {
        let dir = std::env::temp_dir().join(format!("atlas-cg-due-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("cg.json");
        for (lacks, due) in [("", false), ("depin", true)] {
            let categories: BTreeMap<_, _> = category_ids()
                .filter(|cat| *cat != lacks)
                .map(|cat| (cat, ["some-coin"]))
                .collect();
            let saved = serde_json::json!({
                "refs": { "refreshed_at": unix_now(), "top": [], "categories": categories },
                "mints": {}
            });
            std::fs::write(&path, saved.to_string()).expect("cache");
            let fake = Fake::down();
            let calls = fake.calls.clone();
            Classifier::new(Box::new(fake), Some(path.clone()))
                .refresh_if_due()
                .await;
            assert_eq!(calls.load(Ordering::Relaxed) > 0, due, "without {lacks:?}");
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn stablecoin_outranks_top_market_cap() {
        let mut categories = BTreeMap::new();
        categories.insert("stablecoins".to_owned(), strings(&["usd-coin"]));
        categories.insert("bridged-tokens".to_owned(), strings(&["usd-coin", "weth"]));
        let r = Refs::new(RefSets {
            refreshed_at: 0,
            top: strings(&["usd-coin", "weth"]),
            categories,
            listed: Vec::new(),
        });
        let native = NativeChains::new();
        assert_eq!(r.reason("usd-coin", &native), Some(Reason::Stablecoin));
        assert_eq!(r.reason("weth", &native), Some(Reason::Wrapped));
        assert_eq!(r.reason("some-memecoin", &native), None);
    }

    #[tokio::test]
    async fn not_ready_until_the_reference_sets_load() {
        let c = Classifier::new(Box::new(Fake::down()), None);
        c.refresh_if_due().await;
        assert!(matches!(
            c.not_long_tail(&strings(&["MintMeme"])).await,
            Err(ClassifyError::NotReady)
        ));
        assert!(matches!(
            c.classify("MintMeme").await,
            Err(ClassifyError::NotReady)
        ));
        assert_eq!(c.refreshed_at(), None);
    }

    #[tokio::test]
    async fn batches_once_and_holds_back_what_it_could_not_classify() {
        let fake = sample();
        let calls = fake.calls.clone();
        let c = Classifier::new(Box::new(fake), None);
        c.refresh_if_due().await;
        // 2 top calls + 19 categories, one page each + the coin list.
        assert_eq!(calls.load(Ordering::Relaxed), 22);
        let mut mints = strings(&["MintUsdg", "MintMeme", "MintJup", "MintMeme"]);
        mints.extend((0..120).map(|i| format!("MintNew{i}")));
        let out = c.not_long_tail(&mints).await.expect("ready");
        let usdg = ("MintUsdg", Some(Reason::Stablecoin));
        let jup = ("MintJup", Some(Reason::TopMarketCap));
        assert_eq!(out, excluded(&[usdg, jup]));
        // 123 distinct mints: 3 calls of at most 50.
        assert_eq!(calls.load(Ordering::Relaxed), 25);
        // Seen mints are not asked again.
        c.not_long_tail(&mints).await.expect("ready");
        assert_eq!(calls.load(Ordering::Relaxed), 25);

        // Reference sets loaded, then CoinGecko goes down: a new mint is held back.
        let c = Classifier::new(Box::new(sample()), None);
        c.refresh_if_due().await;
        let down = Classifier {
            http: Box::new(Fake::down()),
            cache_path: None,
            refs: RwLock::new(c.refs().ok()),
            coins: Mutex::default(),
            native: Mutex::default(),
            uncounted: Mutex::default(),
            next_refresh: Mutex::new(Instant::now() + REFRESH_EVERY),
        };
        let out = down
            .not_long_tail(&strings(&["MintMeme"]))
            .await
            .expect("ready");
        assert_eq!(out, excluded(&[("MintMeme", None)]));
        assert!(matches!(
            down.classify("MintMeme").await,
            Err(ClassifyError::Lookup(_))
        ));
    }

    #[tokio::test]
    async fn cache_file_round_trip() {
        let dir = std::env::temp_dir().join(format!("atlas-cg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("cg.json");
        let c = Classifier::new(Box::new(sample()), Some(path.clone()));
        c.refresh_if_due().await;
        c.not_long_tail(&strings(&["MintUsdg", "MintMeme"]))
            .await
            .expect("ready");

        let fake = Fake::down();
        let calls = fake.calls.clone();
        let warm = Classifier::new(Box::new(fake), Some(path));
        // Loaded sets are fresh: no refresh is due, and seen mints need no call.
        warm.refresh_if_due().await;
        let out = warm
            .not_long_tail(&strings(&["MintUsdg", "MintMeme"]))
            .await
            .expect("ready from the file");
        let usdg = ("MintUsdg", Some(Reason::Stablecoin));
        assert_eq!(out, excluded(&[usdg]));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// `sample()` plus a coin list and the on-chain names of four mints: `MintLaura` is the
    /// listed coin, `MintCopy` copies it (spaced and cased differently), `MintSymbol` only shares
    /// its symbol, `MintNameless` has no metadata. Only `MintCopy` has a holder count.
    fn with_copies() -> Fake {
        let base = sample();
        Fake::new(move |path| {
            if path == "coins/list?include_platform=true" {
                return Some(
                    serde_json::json!([
                        { "id": "laura-sats", "symbol": "laura", "name": "Laura Sats" },
                        { "id": "laura-sats-eth", "symbol": "laura", "name": "Laura Sats" },
                        { "id": "laura-inu", "symbol": "linu", "name": "Laura Inu" },
                    ])
                    .to_string(),
                );
            }
            if let Some(rest) = path.strip_prefix("onchain/networks/solana/tokens/multi/") {
                let data: Vec<_> = rest
                    .split(',')
                    .filter_map(|m| {
                        let (name, symbol, coin) = match m {
                            "MintLaura" => ("Laura Sats", "LAURA", Some("laura-sats")),
                            "MintCopy" => (" laura sats ", "Laura", None),
                            "MintSymbol" => ("Laura Inu", "LAURA", None),
                            _ => return None,
                        };
                        Some(serde_json::json!({ "attributes": {
                            "address": m, "name": name, "symbol": symbol, "coingecko_coin_id": coin
                        }}))
                    })
                    .collect();
                return Some(serde_json::json!({ "data": data }).to_string());
            }
            if path == "onchain/networks/solana/tokens/MintCopy/info" {
                return Some(
                    serde_json::json!({ "data": { "attributes": {
                        "holders": { "count": 15 }, "gt_verified": false
                    }}})
                    .to_string(),
                );
            }
            (base.answer)(path)
        })
    }

    #[tokio::test]
    async fn copies_need_no_coin_and_the_name_and_symbol_of_a_listed_one() {
        let dir = std::env::temp_dir().join(format!("atlas-cg-copies-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("cg.json");
        let fake = with_copies();
        let calls = fake.calls.clone();
        let c = Classifier::new(Box::new(fake), Some(path.clone()));
        c.refresh_if_due().await;
        let before = calls.load(Ordering::Relaxed);
        let mints = strings(&["MintLaura", "MintCopy", "MintSymbol", "MintNameless"]);
        c.not_long_tail(&mints).await.expect("ready");
        // The ranking waits for one multi call only.
        assert_eq!(calls.load(Ordering::Relaxed), before + 1);

        let listing = |holders| Listing {
            coin: None,
            copy_of: Some(CopyOf {
                coingecko_coin_id: "laura-sats".into(),
                name: " laura sats ".into(),
                symbol: "Laura".into(),
                holders,
            }),
            launchpad: false,
        };
        // A copy no ranking lists is never counted.
        c.refresh_if_due().await;
        assert_eq!(calls.load(Ordering::Relaxed), before + 1);
        // Listing it queues the count for the next tick, once.
        assert_eq!(c.listing("MintCopy"), listing(None));
        c.refresh_if_due().await;
        let copy = listing(Some(15));
        assert_eq!(c.listing("MintCopy"), copy);
        c.refresh_if_due().await;
        assert_eq!(calls.load(Ordering::Relaxed), before + 2);
        // A listed mint is never a copy, even of its own name.
        assert_eq!(
            c.listing("MintLaura"),
            Listing {
                coin: Some("laura-sats".into()),
                copy_of: None,
                launchpad: false,
            }
        );
        // Sharing only the symbol is not copying.
        assert_eq!(c.listing("MintSymbol"), Listing::default());
        assert_eq!(c.listing("MintNameless"), Listing::default());
        let detail = c.classify("MintCopy").await.expect("classified");
        assert!(detail.long_tail);
        assert_eq!(detail.copy_of, copy.copy_of);

        // The copy and its holders come back from the file, with no call.
        let fake = Fake::down();
        let calls = fake.calls.clone();
        let warm = Classifier::new(Box::new(fake), Some(path));
        warm.refresh_if_due().await;
        assert_eq!(warm.listing("MintCopy"), copy);
        let detail = warm.classify("MintCopy").await.expect("from the file");
        assert_eq!(detail.copy_of, copy.copy_of);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// `sample()` plus three coins on several chains: native to Ethereum, with a chain of its
    /// own, and native to Solana. `native_up` false fails the native chain calls.
    fn with_multichain(native_up: bool) -> Fake {
        let base = sample();
        Fake::new(move |path| {
            if path == "coins/list?include_platform=true" {
                let row = |id: &str| {
                    serde_json::json!({ "id": id, "symbol": id, "name": id,
                        "platforms": { "solana": "a", "ethereum": "b" } })
                };
                return Some(
                    serde_json::json!([
                        row("dogelon-mars"), row("quantus"), row("bonk"), row("jupiter"),
                        { "id": "some-memecoin", "symbol": "m", "name": "m",
                          "platforms": { "solana": "c" } },
                    ])
                    .to_string(),
                );
            }
            if let Some(rest) = path.strip_prefix("onchain/networks/solana/tokens/multi/") {
                let data: Vec<_> = rest
                    .split(',')
                    .filter_map(|m| {
                        let id = match m {
                            "MintElon" => "dogelon-mars",
                            "MintQuantus" => "quantus",
                            "MintBonk" => "bonk",
                            "MintJup" => "jupiter",
                            "MintMeme" => "some-memecoin",
                            _ => return None,
                        };
                        Some(serde_json::json!({ "attributes": {
                            "address": m, "coingecko_coin_id": id
                        }}))
                    })
                    .collect();
                return Some(serde_json::json!({ "data": data }).to_string());
            }
            let coin = path
                .strip_prefix("coins/")
                .and_then(|p| p.split_once("?localization="));
            if let Some((id, _)) = coin {
                let chain = match id {
                    "dogelon-mars" => Some("ethereum"),
                    "quantus" => None,
                    "bonk" => Some("solana"),
                    other => panic!("{other} needs no native chain"),
                };
                return native_up
                    .then(|| serde_json::json!({ "asset_platform_id": chain }).to_string());
            }
            (base.answer)(path)
        })
    }

    #[tokio::test]
    async fn a_coin_native_to_another_chain_is_wrapped() {
        let fake = with_multichain(true);
        let calls = fake.calls.clone();
        let c = Classifier::new(Box::new(fake), None);
        c.refresh_if_due().await;
        let before = calls.load(Ordering::Relaxed);
        let mints = strings(&["MintElon", "MintQuantus", "MintBonk", "MintJup", "MintMeme"]);
        let out = c.not_long_tail(&mints).await.expect("ready");
        let jup = ("MintJup", Some(Reason::TopMarketCap));
        let wrapped = Some(Reason::Wrapped);
        let decided = [("MintElon", wrapped), ("MintQuantus", wrapped), jup];
        assert_eq!(out, excluded(&decided));
        // One multi call and one per coin whose native chain decides, kept for good.
        assert_eq!(calls.load(Ordering::Relaxed), before + 4);
        let elon = c.classify("MintElon").await.expect("classified");
        assert_eq!(elon.reason, Some(Reason::Wrapped));
        assert!(c.classify("MintBonk").await.expect("classified").long_tail);
        assert_eq!(calls.load(Ordering::Relaxed), before + 4);

        // Until its native chain is known, such a coin is held back, not guessed.
        let c = Classifier::new(Box::new(with_multichain(false)), None);
        c.refresh_if_due().await;
        let out = c.not_long_tail(&mints).await.expect("ready");
        let undecided = ["MintElon", "MintQuantus", "MintBonk"].map(|m| (m, None));
        assert_eq!(out, excluded(&[&undecided[..], &[jup]].concat()));
        assert!(matches!(
            c.classify("MintBonk").await,
            Err(ClassifyError::Lookup(_))
        ));
    }

    #[tokio::test]
    async fn an_older_cache_file_is_read_and_its_reference_sets_are_due() {
        let dir = std::env::temp_dir().join(format!("atlas-cg-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("cg.json");
        let old = serde_json::json!({
            "refs": { "refreshed_at": unix_now() - 60, "top": [], "categories": { "stablecoins": [] } },
            "mints": {
                "MintCopy": { "coin": null, "copy_of": { "coingecko_coin_id": "laura-sats",
                    "name": "Laura Sats", "symbol": "LAURA", "holders": 7 }, "launchpad": true },
                "MintMeme": { "coin": "some-memecoin", "copy_of": null, "launchpad": true }
            }
        });
        std::fs::write(&path, old.to_string()).expect("old cache");
        let holders = |c: &Classifier| c.listing("MintCopy").copy_of.and_then(|c| c.holders);
        let c = Classifier::new(Box::new(with_copies()), Some(path));
        assert_eq!(holders(&c), Some(7));
        assert_eq!(c.listing("MintMeme").coin.as_deref(), Some("some-memecoin"));

        c.refresh_refs_if_due().await;
        assert!(
            c.refs()
                .expect("loaded")
                .excluded
                .contains_key("tesla-xstock")
        );
        // Asked again after the refresh; the old count stands until the new one arrives.
        c.coins
            .lock()
            .expect("unpoisoned")
            .values_mut()
            .for_each(|k| k.looked_up_at -= 1);
        c.not_long_tail(&strings(&["MintCopy"]))
            .await
            .expect("ready");
        assert_eq!(holders(&c), Some(7));
        c.count_holders().await;
        assert_eq!(holders(&c), Some(15));
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
