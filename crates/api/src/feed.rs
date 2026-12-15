//! The long-tail arbs as they land (`/arbs/feed`). One task polls ClickHouse about once a second
//! and keeps the arbs of the last `SPAN_SECS` in memory, labelled as `/arbs` labels them; requests
//! are answered from there.
//!
//! An arb is added when everything the answer says of it is known: its token's class (looked up at
//! CoinGecko by a second task, so a slow lookup holds back that token's arbs only), its block time
//! and its trigger's swaps. A cursor is a position in the order of adding, so an arb added late
//! still reaches the clients that are past its slot.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, PoisonError, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clickhouse::{Row, error::Error};
use serde::{Deserialize, Serialize};
use solana_analytics_arb::programs::aggregator;
use tokio::{sync::watch, time::sleep};

use crate::{
    analytics::{ArbScope, TopArb, TopArbRow},
    chain::{AsOf, AsOfJson, BUCKET_SLOTS},
    error::ApiError,
    longtail::Classifier,
    params::{SOL_MINT, is_base_mint},
    state::{AppState, round2},
    store::{BACKGROUND_QUERY_SECS, Span, Store, timed},
};

/// How far before the newest block the feed goes.
const SPAN_SECS: i64 = 1_200;
/// More slots than `SPAN_SECS` can hold (a slot lasts about 0.21 s).
const MAX_SPAN_SLOTS: u64 = 12_000;
/// The smallest arb listed, before rounding.
const MIN_PROFIT_USD: f64 = 0.01;
const POLL_EVERY: Duration = Duration::from_secs(1);
/// Wait after a failed poll, and after a failed CoinGecko lookup.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Slots before the newest block read again on every poll (about 30 s): rows may arrive late.
const REREAD_SLOTS: u64 = 150;
/// Slots an arb waits for its trigger's swaps (about 5 s) before it is listed without them.
const TRIGGER_WAIT_SLOTS: u64 = 25;
/// Least time between two CoinGecko lookups: at most 30 batches a minute.
const LOOKUP_EVERY: Duration = Duration::from_secs(2);
/// How often the validators' clients are read again.
const CLIENTS_EVERY: Duration = Duration::from_secs(300);
pub(crate) const SLOTS_PER_EPOCH: u64 = 432_000;

pub(crate) const CURSOR_MAX_LEN: usize = 64;

/// The contract's `FeedTrigger`.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Trigger {
    side: Option<&'static str>,
    value_usd: Option<f64>,
    dexes: Vec<String>,
}

/// The contract's `FeedArb`.
#[derive(Debug, Serialize)]
struct FeedArb {
    #[serde(flatten)]
    arb: TopArb,
    trigger: Option<Trigger>,
}

/// The contract's `ArbFeedResponse`.
#[derive(Serialize)]
pub(crate) struct Page<'a> {
    as_of: AsOfJson,
    span_seconds: i64,
    min_profit_usd: f64,
    next_cursor: String,
    arbs: Vec<&'a FeedArb>,
}

/// A leg of a trigger's transaction.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct SwapLeg {
    signature: String,
    dex: String,
    mint_in: String,
    mint_out: String,
    amount_in: u64,
    amount_out: u64,
    /// The program that called the DEX; empty for a direct call.
    via_program: String,
    /// The DEX instruction's stack height: 1 is a direct call, 0 not known.
    via_depth: u8,
}

/// The contract's `TopArb.trigger_route`: how a trade with these legs reached its DEXes.
pub(crate) fn trade_route(legs: &[SwapLeg]) -> Option<&'static str> {
    let router = |l: &SwapLeg| Some(aggregator(&l.via_program.parse().ok()?)?.name);
    if let Some(name) = legs.iter().find_map(router) {
        return Some(name);
    }
    match legs.iter().map(|l| l.via_depth).max()? {
        0 => None,
        1 => Some("direct"),
        _ => Some("unlisted"),
    }
}

impl Trigger {
    /// The trade behind `a`, from its transaction's legs in order. Only the legs that trade the
    /// arb's token count. A trade that buys and sells the token moves the same money twice: its
    /// value is the larger side. With a leg against a token that has no price here the sum would
    /// be only part of the trade, so there is no value.
    pub(crate) fn new(a: &TopArbRow, legs: &[SwapLeg]) -> Self {
        let usd = |mint: &str, amount: u64| {
            if mint == SOL_MINT {
                amount as f64 / 1e9 * a.sol_price_usd
            } else if is_base_mint(mint) {
                amount as f64 / 1e6
            } else {
                0.0
            }
        };
        let (mut bought, mut sold) = (None, None);
        let mut dexes: Vec<String> = Vec::new();
        let mut priced = true;
        for l in legs {
            let paired = if l.mint_out == a.token {
                *bought.get_or_insert(0.0) += usd(&l.mint_in, l.amount_in);
                &l.mint_in
            } else if l.mint_in == a.token {
                *sold.get_or_insert(0.0) += usd(&l.mint_out, l.amount_out);
                &l.mint_out
            } else {
                continue;
            };
            priced &= is_base_mint(paired);
            if !dexes.contains(&l.dex) {
                dexes.push(l.dex.clone());
            }
        }
        let value = bought.unwrap_or(0.0_f64).max(sold.unwrap_or(0.0));
        Self {
            side: match (bought, sold) {
                (Some(_), None) => Some("buy"),
                (None, Some(_)) => Some("sell"),
                _ => None,
            },
            value_usd: (priced && value > 0.0).then(|| round2(value)),
            dexes,
        }
    }
}

impl Store {
    /// The landed legs of the transactions `signatures`, all in `slots`, in order. Without FINAL,
    /// which would read every partition: the newest version of a leg is picked here.
    pub(crate) async fn legs_of(
        &self,
        span: Span,
        slots: &[u64],
        signatures: &[&str],
    ) -> Result<HashMap<String, Vec<SwapLeg>>, Error> {
        if signatures.is_empty() {
            return Ok(HashMap::new());
        }
        let q = self.query(
            "SELECT signature, dex, mint_in, mint_out, amount_in, amount_out, via_program,
                    via_depth
             FROM (SELECT slot, signature, leg_index, toString(dex_label) AS dex, mint_in, mint_out,
                          amount_in, amount_out, success,
                          toString(via_program) AS via_program, via_depth
                   FROM swaps
                   WHERE epoch BETWEEN ? AND ? AND slot IN ? AND signature IN ?
                   ORDER BY slot, signature, leg_index, parser_version DESC
                   LIMIT 1 BY slot, signature, leg_index)
             WHERE success = 1 ORDER BY slot, signature, leg_index",
            BACKGROUND_QUERY_SECS,
        );
        let legs: Vec<SwapLeg> = timed(
            "legs_of",
            q.bind(span.first_epoch)
                .bind(span.last_epoch)
                .bind(slots)
                .bind(signatures)
                .fetch_all(),
        )
        .await?;
        let mut by: HashMap<String, Vec<SwapLeg>> = HashMap::new();
        for l in legs {
            by.entry(l.signature.clone()).or_default().push(l);
        }
        Ok(by)
    }
}

/// The arbs of the span in the order they were added. The position of an arb is how many were
/// added before it since the start; a cursor holds the position to go on from.
struct Log {
    as_of: AsOf,
    read_at: Instant,
    /// Position of `arbs[0]`.
    base: u64,
    /// Block time and arb.
    arbs: VecDeque<(i64, FeedArb)>,
}

impl Log {
    fn empty(as_of: AsOf) -> Self {
        Self {
            as_of,
            read_at: Instant::now(),
            base: 0,
            arbs: VecDeque::new(),
        }
    }

    fn add(&mut self, as_of: AsOf, mut fresh: Vec<(i64, FeedArb)>) {
        self.as_of = as_of;
        self.read_at = Instant::now();
        fresh.sort_by_key(|(_, a)| a.arb.slot);
        self.arbs.extend(fresh);
        // An expired arb behind one that is not stays until that one goes; `page` skips it.
        let from = self.oldest();
        while self.arbs.front().is_some_and(|(time, _)| *time < from) {
            self.arbs.pop_front();
            self.base += 1;
        }
    }

    fn oldest(&self) -> i64 {
        self.as_of.time - SPAN_SECS
    }

    /// At most `limit` arbs by slot and the position after them: those added from `position` on,
    /// or the latest ones without a position or with one this log does not hold.
    fn page(&self, position: Option<u64>, limit: usize) -> (Vec<&FeedArb>, u64) {
        let end = self.base + self.arbs.len() as u64;
        let known = position.filter(|p| (self.base..=end).contains(p));
        let start = (known.unwrap_or(self.base) - self.base) as usize;
        let stop = match known {
            Some(_) => (start + limit).min(self.arbs.len()),
            None => self.arbs.len(),
        };
        let mut arbs: Vec<&FeedArb> = self
            .arbs
            .range(start..stop)
            .filter(|(time, _)| *time >= self.oldest())
            .map(|(_, a)| a)
            .collect();
        arbs.sort_by_key(|a| a.arb.slot);
        let skip = arbs.len().saturating_sub(limit);
        (arbs.split_off(skip), self.base + stop as u64)
    }
}

pub(crate) struct Feed {
    store: Store,
    /// Tells this process' cursors from an earlier one's.
    run: u64,
    log: RwLock<Option<Log>>,
}

impl Feed {
    pub(crate) fn new(store: Store) -> Self {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
        Self {
            store,
            run: since_epoch.map_or(0, |d| d.as_micros() as u64),
            log: RwLock::new(None),
        }
    }

    fn cursor(&self, position: u64) -> String {
        format!("{:x}-{position:x}", self.run)
    }

    /// The position in a cursor of this process.
    fn position(&self, cursor: &str) -> Option<u64> {
        let (run, position) = cursor.split_once('-')?;
        let hex = |s| u64::from_str_radix(s, 16).ok();
        (hex(run)? == self.run).then(|| hex(position)).flatten()
    }

    /// Hands `f` the page after `cursor`, and says when the data was read; `unavailable` before
    /// the first read.
    pub(crate) fn page<T>(
        &self,
        cursor: Option<&str>,
        limit: usize,
        f: impl FnOnce(Page<'_>) -> T,
    ) -> Result<(T, Instant), ApiError> {
        let log = self.log.read().unwrap_or_else(PoisonError::into_inner);
        let log = log.as_ref().ok_or(ApiError::Unavailable)?;
        let (arbs, position) = log.page(cursor.and_then(|c| self.position(c)), limit);
        let page = Page {
            as_of: log.as_of.into(),
            span_seconds: SPAN_SECS,
            min_profit_usd: MIN_PROFIT_USD,
            next_cursor: self.cursor(position),
            arbs,
        };
        Ok((f(page), log.read_at))
    }
}

/// What the polling task remembers between polls.
#[derive(Default)]
struct Follower {
    as_of: Option<AsOf>,
    /// Slot of every arb read in the last `REREAD_SLOTS`.
    seen: HashMap<String, u64>,
    /// Arbs read and not added yet, with when they were first read.
    waiting: Vec<(Instant, TopArbRow)>,
    /// Each leader's client, and when they were read.
    clients: Option<(Instant, HashMap<String, String>)>,
}

/// Keeps the feed current. Runs until the task is dropped.
pub(crate) async fn run(state: Arc<AppState>) {
    let (undecided, asked) = watch::channel(Vec::new());
    tokio::join!(follow(&state, undecided), look_up(&state.classifier, asked));
}

async fn follow(state: &AppState, undecided: watch::Sender<Vec<String>>) {
    let mut follower = Follower::default();
    loop {
        let polled = follower.poll(&state.feed, &state.classifier).await;
        undecided.send_replace(follower.undecided(&state.classifier));
        if let Err(e) = &polled {
            tracing::warn!(error = e as &dyn std::error::Error, "arb feed not read");
        }
        sleep(polled.map_or(RETRY_AFTER, |()| POLL_EVERY)).await;
    }
}

/// Looks up the tokens arbs wait for.
async fn look_up(classifier: &Classifier, mut asked: watch::Receiver<Vec<String>>) {
    loop {
        let mints = match asked.wait_for(|m| !m.is_empty()).await {
            Ok(m) => m.clone(),
            Err(_) => return,
        };
        let pause = match classifier.learn(&mints).await {
            Ok(()) => LOOKUP_EVERY,
            Err(e) => {
                let error = &e as &dyn std::error::Error;
                tracing::warn!(error, mints = mints.len(), "arb feed tokens not looked up");
                RETRY_AFTER
            }
        };
        sleep(pause).await;
    }
}

impl Follower {
    /// Reads the arbs since the last poll and adds the complete ones to the feed.
    async fn poll(&mut self, feed: &Feed, classifier: &Classifier) -> Result<(), Error> {
        // Before the reference sets load no token has a class.
        if classifier.refreshed_at().is_none() {
            return Ok(());
        }
        let store = &feed.store;
        let Some((slot, time)) = store.newest_block().await? else {
            return Ok(());
        };
        let as_of = AsOf { slot, time };
        let oldest = slot.saturating_sub(MAX_SPAN_SLOTS);
        let first_slot = match self.as_of {
            Some(last) => last.slot.saturating_sub(REREAD_SLOTS).max(oldest),
            None => store.first_slot_since(oldest, time - SPAN_SECS).await?,
        };
        let rows = store
            .arbs_from(scope(first_slot, slot), MIN_PROFIT_USD)
            .await?;
        self.receive(as_of, rows);

        let scope = scope(oldest, slot);
        self.refresh_clients(store, scope.span, as_of).await?;
        self.waiting
            .retain(|(_, a)| a.slot >= oldest && classifier.is_long_tail(&a.token) != Some(false));
        let ready: Vec<_> = self
            .waiting
            .extract_if(.., |(_, a)| classifier.is_long_tail(&a.token) == Some(true))
            .collect();
        match self.complete(store, scope, as_of, ready).await {
            Ok(arbs) => {
                let mut log = feed.log.write().unwrap_or_else(PoisonError::into_inner);
                log.get_or_insert_with(|| Log::empty(as_of))
                    .add(as_of, arbs);
                Ok(())
            }
            Err((ready, e)) => {
                self.waiting.extend(ready);
                Err(e)
            }
        }
    }

    /// Takes the arbs not seen before.
    fn receive(&mut self, as_of: AsOf, rows: Vec<TopArbRow>) {
        for a in rows {
            if self.seen.insert(a.signature.clone(), a.slot).is_none() {
                self.waiting.push((Instant::now(), a));
            }
        }
        // No later poll reads a slot under this one.
        let from = as_of.slot.saturating_sub(REREAD_SLOTS);
        self.seen.retain(|_, slot| *slot >= from);
        self.as_of = Some(as_of);
    }

    /// The waiting arbs' tokens without a class.
    fn undecided(&self, classifier: &Classifier) -> Vec<String> {
        let tokens: BTreeSet<&String> = self
            .waiting
            .iter()
            .map(|(_, a)| &a.token)
            .filter(|t| classifier.is_long_tail(t).is_none())
            .collect();
        tokens.into_iter().cloned().collect()
    }

    async fn refresh_clients(
        &mut self,
        store: &Store,
        span: Span,
        as_of: AsOf,
    ) -> Result<(), Error> {
        if matches!(&self.clients, Some((read_at, _)) if read_at.elapsed() < CLIENTS_EVERY) {
            return Ok(());
        }
        let from = as_of.time - SPAN_SECS;
        let clients = store
            .leader_clients(span.first_epoch, span.last_epoch, from, as_of.time)
            .await?;
        let clients = clients.into_iter().map(|c| (c.identity, c.client));
        self.clients = Some((Instant::now(), clients.collect()));
        Ok(())
    }

    /// Labels `ready` as served. An arb whose block or whose trigger's swaps have not arrived goes
    /// back to waiting; a failed read gives them all back.
    async fn complete(
        &mut self,
        store: &Store,
        scope: ArbScope<'_>,
        as_of: AsOf,
        ready: Vec<(Instant, TopArbRow)>,
    ) -> Result<Vec<(i64, FeedArb)>, (Vec<(Instant, TopArbRow)>, Error)> {
        if ready.is_empty() {
            return Ok(Vec::new());
        }
        let arbs = || ready.iter().map(|(_, a)| a);
        let slots: Vec<u64> = arbs().map(|a| a.slot).collect();
        let signatures: Vec<&str> = arbs().map(|a| a.signature.as_str()).collect();
        let triggers: Vec<&str> = arbs()
            .map(|a| a.trigger_sig.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        let pools: BTreeSet<&String> = arbs().flat_map(|a| &a.pools).collect();
        let pools: Vec<String> = pools.into_iter().cloned().collect();
        let read = tokio::try_join!(
            store.block_times(&slots),
            store.legs_of(scope.span, &slots, &triggers),
            store.apps_of(scope.span, &slots, &signatures),
            store.pool_labels(scope, &pools),
        );
        let (times, legs, apps, labels) = match read {
            Ok(r) => r,
            Err(e) => return Err((ready, e)),
        };
        let no_clients = HashMap::new();
        let clients = self.clients.as_ref().map_or(&no_clients, |(_, c)| c);
        let mut done = Vec::new();
        for (read_at, a) in ready {
            let trade = legs.get(&a.trigger_sig).map(Vec::as_slice);
            let Some(&time) = times.get(&a.slot).filter(|_| has_trigger(&a, trade, as_of)) else {
                self.waiting.push((read_at, a));
                continue;
            };
            tracing::debug!(
                slot = a.slot,
                waited_ms = read_at.elapsed().as_millis() as u64,
                "arb added to the feed"
            );
            let backrun = !a.trigger_sig.is_empty();
            let arb = FeedArb {
                trigger: backrun.then(|| Trigger::new(&a, trade.unwrap_or_default())),
                arb: TopArb::new(a, time, trade.unwrap_or_default(), &apps, &labels, clients),
            };
            done.push((time, arb));
        }
        Ok(done)
    }
}

/// Whether nothing more is to come of the trade `a` followed.
fn has_trigger(a: &TopArbRow, trade: Option<&[SwapLeg]>, as_of: AsOf) -> bool {
    a.trigger_sig.is_empty() || trade.is_some() || a.slot + TRIGGER_WAIT_SLOTS <= as_of.slot
}

/// Every arb from `first_slot` to `last_slot`, whatever its token.
fn scope(first_slot: u64, last_slot: u64) -> ArbScope<'static> {
    ArbScope {
        span: Span {
            first_epoch: (first_slot / SLOTS_PER_EPOCH) as u32,
            last_epoch: (last_slot / SLOTS_PER_EPOCH) as u32,
            first_bucket: first_slot / BUCKET_SLOTS,
            last_bucket: last_slot / BUCKET_SLOTS,
        },
        first_slot,
        last_slot,
        excluded: &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analytics::tests::arb as row, params::STABLE_MINTS};

    const USDC: &str = STABLE_MINTS[0];

    /// A two-leg arb on token `X`, SOL at $100.
    fn read(signature: &str, slot: u64) -> TopArbRow {
        let mut a = row(&["amm", "dlmm"], &[SOL_MINT, "X", SOL_MINT], &["A", "B"]);
        a.signature = signature.into();
        a.slot = slot;
        a.token = "X".into();
        a
    }

    fn arb(signature: &str, slot: u64, time: i64) -> (i64, FeedArb) {
        let none = HashMap::new();
        let arb = TopArb::new(
            read(signature, slot),
            time,
            &[],
            &none,
            &HashMap::new(),
            &HashMap::new(),
        );
        (time, FeedArb { arb, trigger: None })
    }

    fn at(slot: u64, time: i64) -> AsOf {
        AsOf { slot, time }
    }

    fn feed() -> Feed {
        Feed::new(Store::new(clickhouse::Client::default()))
    }

    fn add(feed: &Feed, as_of: AsOf, arbs: Vec<(i64, FeedArb)>) {
        let mut log = feed.log.write().expect("lock");
        log.get_or_insert_with(|| Log::empty(as_of))
            .add(as_of, arbs);
    }

    /// The signatures after `cursor`, and the next cursor.
    fn ask(feed: &Feed, cursor: Option<&str>, limit: usize) -> (Vec<String>, String) {
        let body = feed.page(cursor, limit, |p| serde_json::to_value(p).expect("json"));
        let (body, _) = body.expect("read once");
        let arbs = body["arbs"].as_array().expect("arbs").iter();
        let text = |v: &serde_json::Value| v.as_str().expect("string").to_owned();
        (
            arbs.map(|a| text(&a["signature"])).collect(),
            text(&body["next_cursor"]),
        )
    }

    #[test]
    fn a_cursor_gives_each_arb_once_whatever_its_slot() {
        let f = feed();
        assert!(f.page(None, 50, |_| ()).is_err(), "nothing read yet");
        add(
            &f,
            at(12, 100),
            vec![arb("c", 12, 100), arb("a", 10, 99), arb("b", 11, 100)],
        );
        // Without a cursor: the latest `limit`, oldest first, and nothing before them later.
        let (got, next) = ask(&f, None, 2);
        assert_eq!(got, ["b", "c"]);
        let (got, next) = ask(&f, Some(&next), 2);
        assert!(got.is_empty());
        // A late arb in an old slot, then newer ones than fit a page.
        add(&f, at(13, 101), vec![arb("late", 9, 99)]);
        add(&f, at(15, 101), vec![arb("d", 14, 101), arb("e", 15, 101)]);
        let (got, next) = ask(&f, Some(&next), 2);
        assert_eq!(got, ["late", "d"]);
        let (got, next) = ask(&f, Some(&next), 2);
        assert_eq!(got, ["e"]);
        assert!(ask(&f, Some(&next), 2).0.is_empty());
        assert_eq!(ask(&f, None, 50).0, ["late", "a", "b", "c", "d", "e"]);
    }

    #[test]
    fn an_unknown_cursor_answers_the_latest() {
        let (f, mut before) = (feed(), feed());
        before.run = f.run - 1;
        for f in [&f, &before] {
            add(f, at(11, 100), vec![arb("a", 10, 100), arb("b", 11, 100)]);
        }
        let (_, old_run) = ask(&before, None, 50);
        let ahead = f.cursor(3);
        for cursor in [
            old_run.as_str(),
            &ahead,
            "",
            "-",
            "x",
            "ffffffffffffffffff-0",
        ] {
            assert_eq!(ask(&f, Some(cursor), 50).0, ["a", "b"], "{cursor:?}");
        }
        assert!(f.cursor(u64::MAX).len() <= CURSOR_MAX_LEN);
        // Older than the span: some of what followed it is gone.
        let first = f.cursor(0);
        assert_eq!(ask(&f, Some(&first), 1).0, ["a"]);
        add(
            &f,
            at(9_000, 100 + SPAN_SECS + 1),
            vec![arb("c", 9_000, 1_300)],
        );
        assert_eq!(ask(&f, Some(&first), 50).0, ["c"]);
        assert_eq!(ask(&f, Some(&f.cursor(2)), 50).0, ["c"]);
    }

    #[test]
    fn arbs_leave_after_the_span() {
        let f = feed();
        add(&f, at(10, 1_000), vec![arb("a", 10, 1_000)]);
        add(
            &f,
            at(12, 1_002),
            vec![arb("b", 12, 1_002), arb("late", 9, 900)],
        );
        let end = 1_000 + SPAN_SECS;
        add(&f, at(5_000, end), Vec::new());
        // `late` is past the span though it was added after `a`.
        assert_eq!(ask(&f, None, 50).0, ["a", "b"]);
        add(&f, at(5_001, end + 1), Vec::new());
        assert_eq!(ask(&f, None, 50).0, ["b"]);
        let log = f.log.read().expect("lock");
        let log = log.as_ref().expect("read");
        assert_eq!((log.base, log.arbs.len()), (2, 1));
    }

    #[test]
    fn rereads_bring_only_arbs_not_seen_before() {
        let mut f = Follower::default();
        f.receive(at(1_000, 0), vec![read("a", 990), read("b", 1_000)]);
        f.receive(at(1_003, 0), vec![read("b", 1_000), read("late", 985)]);
        let waiting = |f: &Follower| -> Vec<String> {
            f.waiting.iter().map(|(_, a)| a.signature.clone()).collect()
        };
        assert_eq!(waiting(&f), ["a", "b", "late"]);
        // Only slots a later poll reads again are remembered.
        f.receive(at(1_000 + REREAD_SLOTS, 0), vec![read("b", 1_000)]);
        assert_eq!(waiting(&f).len(), 3);
        assert_eq!(f.seen.keys().collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn an_arb_waits_for_its_trigger_but_not_for_ever() {
        let mut a = read("a", 100);
        assert!(has_trigger(&a, None, at(100, 0)));
        a.trigger_sig = "t".into();
        assert!(!has_trigger(&a, None, at(100, 0)));
        assert!(has_trigger(&a, Some(&[]), at(100, 0)));
        assert!(has_trigger(&a, None, at(100 + TRIGGER_WAIT_SLOTS, 0)));
    }

    fn leg(dex: &str, from: (&str, u64), to: (&str, u64)) -> SwapLeg {
        SwapLeg {
            signature: "t".into(),
            dex: dex.into(),
            mint_in: from.0.into(),
            mint_out: to.0.into(),
            amount_in: from.1,
            amount_out: to.1,
            via_program: String::new(),
            via_depth: 1,
        }
    }

    #[test]
    fn trade_route_names_routers_only() {
        const JUPITER: &str = "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4";
        let via = |program: &str, via_depth| SwapLeg {
            via_program: program.into(),
            via_depth,
            ..leg("amm", (SOL_MINT, 1), ("X", 1))
        };
        assert_eq!(trade_route(&[via("", 1)]), Some("direct"));
        assert_eq!(trade_route(&[via(SOL_MINT, 2)]), Some("unlisted"));
        assert_eq!(
            trade_route(&[via("", 1), via(SOL_MINT, 2)]),
            Some("unlisted")
        );
        assert_eq!(
            trade_route(&[via(SOL_MINT, 2), via(JUPITER, 3)]),
            Some("Jupiter")
        );
        assert_eq!(trade_route(&[via("", 0)]), None);
        assert_eq!(trade_route(&[]), None);
    }

    #[test]
    fn trigger_side_and_value() {
        const SOL: u64 = 1_000_000_000;
        const USD: u64 = 1_000_000;
        let mut a = read("a", 1);
        let of = |a: &TopArbRow, legs: &[SwapLeg]| {
            let t = Trigger::new(a, legs);
            (t.side, t.value_usd, t.dexes.join(","))
        };
        let buy = |dex, sol| leg(dex, (SOL_MINT, sol), ("X", 7));
        let sell = |dex, sol| leg(dex, ("X", 7), (SOL_MINT, sol));
        assert_eq!(
            of(&a, &[buy("amm", SOL)]),
            (Some("buy"), Some(100.0), "amm".into())
        );
        assert_eq!(
            of(&a, &[leg("amm", ("X", 7), (USDC, 5 * USD))]),
            (Some("sell"), Some(5.0), "amm".into())
        );
        // A router's order split over three pools, reached through a first swap that is not of X.
        assert_eq!(
            of(
                &a,
                &[
                    leg("clmm", (USDC, 400 * USD), (SOL_MINT, 4 * SOL)),
                    buy("amm", SOL),
                    buy("dlmm", 2 * SOL),
                    buy("amm", SOL),
                ]
            ),
            (Some("buy"), Some(400.0), "amm,dlmm".into())
        );
        // Bought and sold: no side, and the money is counted once.
        assert_eq!(
            of(&a, &[buy("amm", 3 * SOL), sell("dlmm", 2 * SOL)]),
            (None, Some(300.0), "amm,dlmm".into())
        );
        // Bought with a token that has no price here; then no swap of X at all.
        assert_eq!(
            of(&a, &[leg("amm", ("Y", 9), ("X", 7))]),
            (Some("buy"), None, "amm".into())
        );
        assert_eq!(
            of(&a, &[buy("amm", SOL), leg("dlmm", ("Y", 9), ("X", 7))]),
            (Some("buy"), None, "amm,dlmm".into())
        );
        assert_eq!(
            of(&a, &[leg("amm", ("Y", 9), (SOL_MINT, SOL))]),
            (None, None, String::new())
        );
        assert_eq!(of(&a, &[]), (None, None, String::new()));
        // A slot without a SOL price.
        a.sol_price_usd = 0.0;
        assert_eq!(
            of(&a, &[buy("amm", SOL)]),
            (Some("buy"), None, "amm".into())
        );
    }
}
