//! Long-tail arb value per block leader (`/validators`), with the names validators publish about
//! themselves on chain.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::{Duration, Instant},
};

use clickhouse::{Row, error::Error};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    analytics::{ArbScope, LONG_TAIL_ARBS},
    state::{client_name, pct, round2},
    store::{BACKGROUND_QUERY_SECS, KeyCount, Store, timed},
};

/// The long-tail arbs in one leader's blocks.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct LeaderArbs {
    pub(crate) leader: String,
    arbs: u64,
    pub(crate) usd: f64,
    backrun_usd: f64,
    jito_tip_usd: f64,
}

/// A validator's newest recorded vote account, place and stake in lamports.
#[derive(Debug, Row, Deserialize)]
pub(crate) struct Place {
    identity: String,
    vote_account: String,
    country: String,
    country_code: String,
    city: String,
    stake: u64,
}

impl Store {
    pub(crate) async fn leader_arbs(&self, scope: ArbScope<'_>) -> Result<Vec<LeaderArbs>, Error> {
        let sql = format!(
            "SELECT leader, count() AS arbs, sum(usd) AS total, sumIf(usd, trigger_sig != ''),
                    sum(jito_tip / 1e9 * sol_price_usd)
             FROM {LONG_TAIL_ARBS} GROUP BY leader"
        );
        let q = self.query(&sql, BACKGROUND_QUERY_SECS);
        timed("leader_arbs", scope.bind(q).fetch_all()).await
    }

    pub(crate) async fn places(
        &self,
        first_epoch: u32,
        last_epoch: u32,
    ) -> Result<Vec<Place>, Error> {
        let q = self.query(
            "SELECT identity, newest.1, newest.2, newest.3, newest.4, newest.5
             FROM (SELECT identity,
                          argMax((vote_pubkey, country, country_code, city, stake), ts) AS newest
                   FROM validator_snapshots WHERE epoch BETWEEN ? AND ? GROUP BY identity)",
            BACKGROUND_QUERY_SECS,
        );
        // The epoch before the window too, as for the clients.
        let q = q.bind(first_epoch.saturating_sub(1)).bind(last_epoch);
        timed("places", q.fetch_all()).await
    }
}

/// The contract's `Validator`.
#[derive(Debug, Serialize)]
pub(crate) struct Validator {
    identity: String,
    vote_account: Option<String>,
    name: Option<String>,
    client: String,
    country: Option<String>,
    country_code: Option<String>,
    city: Option<String>,
    stake_sol: Option<f64>,
    leader_slots: u64,
    arb_count: u64,
    arb_value_usd: f64,
    arb_value_share: f64,
    backrun_value_usd: f64,
    arb_value_per_1k_slots_usd: f64,
    jito_tips_usd: f64,
}

/// Every leader of `slots`, and of `arbs` should a block not be recorded yet.
pub(crate) fn validator_list(
    slots: &[KeyCount<String>],
    arbs: &[LeaderArbs],
    clients: &HashMap<String, String>,
    places: Vec<Place>,
    names: &HashMap<String, String>,
) -> Vec<Validator> {
    let total: f64 = arbs.iter().map(|a| a.usd).sum();
    let arbs: HashMap<&str, &LeaderArbs> = arbs.iter().map(|a| (a.leader.as_str(), a)).collect();
    let slots: HashMap<&str, u64> = slots.iter().map(|s| (s.key.as_str(), s.n)).collect();
    let mut places: HashMap<String, Place> = places
        .into_iter()
        .map(|p| (p.identity.clone(), p))
        .collect();
    let known = |s: String| (!s.is_empty()).then_some(s);
    let leaders: HashSet<&str> = slots.keys().chain(arbs.keys()).copied().collect();
    let mut rows: Vec<Validator> = leaders
        .into_iter()
        .map(|id| {
            let n = slots.get(id).copied().unwrap_or_default();
            let a = arbs.get(id);
            let usd = a.map_or(0.0, |a| a.usd);
            let stake_sol = places.get(id).map(|p| round2(p.stake as f64 / 1e9));
            let (vote, country, code, city) = places.remove(id).map_or_else(
                || (None, None, None, None),
                |p| {
                    (
                        known(p.vote_account),
                        known(p.country),
                        known(p.country_code),
                        known(p.city),
                    )
                },
            );
            Validator {
                identity: id.to_owned(),
                vote_account: vote,
                name: names.get(id).cloned(),
                client: client_name(clients.get(id).map(String::as_str)),
                country,
                country_code: code,
                city,
                stake_sol,
                leader_slots: n,
                arb_count: a.map_or(0, |a| a.arbs),
                arb_value_usd: round2(usd),
                arb_value_share: pct(usd, total),
                backrun_value_usd: round2(a.map_or(0.0, |a| a.backrun_usd)),
                arb_value_per_1k_slots_usd: if n > 0 {
                    round2(usd / n as f64 * 1_000.0)
                } else {
                    0.0
                },
                jito_tips_usd: round2(a.map_or(0.0, |a| a.jito_tip_usd)),
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.arb_value_usd
            .total_cmp(&a.arb_value_usd)
            .then_with(|| a.identity.cmp(&b.identity))
    });
    rows
}

const NAMES_EVERY: Duration = Duration::from_secs(86_400);
/// Wait after a failed read of the names.
const NAMES_RETRY: Duration = Duration::from_secs(600);
const NAMES_TIMEOUT: Duration = Duration::from_secs(30);
/// Largest answer read: about ten times today's.
const NAMES_MAX_BYTES: usize = 20 << 20;
/// Characters of a name at most, the limit of the Solana CLI that publishes them.
const NAME_MAX_CHARS: usize = 80;
/// The key every validator-info account starts with.
const VALIDATOR_INFO: &str = "Va1idator1nfo111111111111111111111111111111";
/// Every account of the config program: validator-info accounts, and a few others.
const NAMES_REQUEST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"getProgramAccounts","params":["Config1111111111111111111111111111111111111",{"encoding":"jsonParsed"}]}"#;

#[derive(Debug, thiserror::Error)]
enum NamesError {
    #[error("the Solana RPC request failed")]
    Request(#[source] reqwest::Error),
    #[error("the Solana RPC answer is over {NAMES_MAX_BYTES} bytes")]
    TooLarge,
    #[error("the Solana RPC answer is not JSON")]
    Decode(#[from] serde_json::Error),
    #[error("the Solana RPC answer lists no accounts")]
    NoAccounts,
}

impl From<reqwest::Error> for NamesError {
    /// Without the URL: a private node's holds a key.
    fn from(e: reqwest::Error) -> Self {
        Self::Request(e.without_url())
    }
}

/// The validators' names by identity, read from a Solana RPC node once a day.
pub(crate) struct Names {
    url: Option<String>,
    client: reqwest::Client,
    due: Mutex<Instant>,
    by_identity: RwLock<Arc<HashMap<String, String>>>,
}

impl Names {
    /// Without a `url` there are no names.
    pub(crate) fn new(url: Option<String>) -> Result<Self, reqwest::Error> {
        Ok(Self {
            url,
            client: reqwest::Client::builder().timeout(NAMES_TIMEOUT).build()?,
            due: Mutex::new(Instant::now()),
            by_identity: RwLock::default(),
        })
    }

    pub(crate) fn current(&self) -> Arc<HashMap<String, String>> {
        self.by_identity
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Reads the names when a day has passed; a failure keeps the ones there are.
    pub(crate) async fn refresh_if_due(&self) {
        let Some(url) = &self.url else { return };
        if Instant::now() < *self.due.lock().unwrap_or_else(PoisonError::into_inner) {
            return;
        }
        let next = match self.read(url).await {
            Ok(names) => {
                tracing::info!(names = names.len(), "validator names read");
                *self
                    .by_identity
                    .write()
                    .unwrap_or_else(PoisonError::into_inner) = Arc::new(names);
                NAMES_EVERY
            }
            Err(e) => {
                let error = &e as &dyn std::error::Error;
                tracing::warn!(error, "validator names not read");
                NAMES_RETRY
            }
        };
        *self.due.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now() + next;
    }

    async fn read(&self, url: &str) -> Result<HashMap<String, String>, NamesError> {
        let mut res = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(NAMES_REQUEST)
            .send()
            .await?
            .error_for_status()?;
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await? {
            if body.len() + chunk.len() > NAMES_MAX_BYTES {
                return Err(NamesError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        parse_names(&body)
    }
}

/// The names in a `getProgramAccounts` answer. Only an account its identity signed counts: anyone
/// can write one that lists someone else's key.
fn parse_names(body: &[u8]) -> Result<HashMap<String, String>, NamesError> {
    let answer: Value = serde_json::from_slice(body)?;
    let accounts = answer["result"].as_array().ok_or(NamesError::NoAccounts)?;
    Ok(accounts
        .iter()
        .filter_map(|a| {
            let info = &a["account"]["data"]["parsed"]["info"];
            let [kind, identity] = info["keys"].as_array()?.as_slice() else {
                return None;
            };
            if kind["pubkey"] != VALIDATOR_INFO || identity["signer"] != true {
                return None;
            }
            let name = clean_name(info["configData"]["name"].as_str()?)?;
            Some((identity["pubkey"].as_str()?.to_owned(), name))
        })
        .collect())
}

/// A name as one line of plain text: no control characters, and none of the invisible ones that
/// reorder or hide text around them. `None` when nothing is left.
fn clean_name(raw: &str) -> Option<String> {
    let visible: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| {
            !matches!(c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
        })
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(NAME_MAX_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_plain_line() {
        let clean = |s| clean_name(s);
        assert_eq!(clean("\n Two\t words ").as_deref(), Some("Two words"));
        assert_eq!(clean("a\u{202E}b\u{200B}c\0").as_deref(), Some("abc"));
        // A joined emoji keeps its joiner.
        assert_eq!(
            clean("\u{1F469}\u{200D}\u{1F4BB}").as_deref(),
            Some("\u{1F469}\u{200D}\u{1F4BB}")
        );
        assert_eq!(clean(" \u{2066} "), None);
        assert_eq!(clean(&"x".repeat(200)).map(|n| n.len()), Some(80));
    }

    #[test]
    fn only_names_signed_by_the_identity_count() {
        let account = |identity: &str, signer: bool, data: Value| {
            serde_json::json!({"account": {"data": {"parsed": {"info": {
                "configData": data,
                "keys": [{"pubkey": VALIDATOR_INFO, "signer": false},
                         {"pubkey": identity, "signer": signer}]
            }}}}})
        };
        let body = serde_json::json!({"result": [
            account("A", true, serde_json::json!({"name": "Node A"})),
            account("B", false, serde_json::json!({"name": "Not B"})),
            account("C", true, serde_json::json!({"name": 7})),
            account("D", true, serde_json::json!({"name": " "})),
            // Another kind of config account, and one the node could not parse.
            {"account": {"data": {"parsed": {"info": {"warmupCooldownRate": 0.25}}}}},
            {"account": {"data": ["AAAA", "base64"]}},
        ]});
        let names = parse_names(body.to_string().as_bytes()).expect("names");
        assert_eq!(
            names,
            HashMap::from([("A".to_owned(), "Node A".to_owned())])
        );
        let refused = br#"{"error": {"code": 429, "message": "Too many requests"}}"#;
        assert!(matches!(parse_names(refused), Err(NamesError::NoAccounts)));
        assert!(matches!(parse_names(b"<html>"), Err(NamesError::Decode(_))));
    }

    #[test]
    fn every_leader_has_a_row_most_value_first() {
        let slots = |key: &str, n| KeyCount {
            key: key.to_owned(),
            n,
        };
        let arbs = |leader: &str, usd| LeaderArbs {
            leader: leader.into(),
            arbs: 2,
            usd,
            backrun_usd: usd / 2.0,
            jito_tip_usd: 1.0,
        };
        let place = Place {
            identity: "B".into(),
            vote_account: "VoteB".into(),
            country: "Germany".into(),
            country_code: "DE".into(),
            city: String::new(),
            stake: 1_234_567_000_000,
        };
        let rows = validator_list(
            &[slots("C", 4), slots("A", 100), slots("B", 400)],
            &[arbs("A", 25.0), arbs("B", 75.0)],
            &HashMap::from([
                ("B".to_owned(), "Agave".to_owned()),
                ("A".to_owned(), "Unknown(16)".to_owned()),
            ]),
            vec![place],
            &HashMap::from([("B".to_owned(), "Node B".to_owned())]),
        );
        let ids: Vec<&str> = rows.iter().map(|r| r.identity.as_str()).collect();
        assert_eq!(ids, ["B", "A", "C"]);
        let b = &rows[0];
        assert_eq!(
            (b.name.as_deref(), b.client.as_str(), b.stake_sol),
            (Some("Node B"), "Agave", Some(1_234.57))
        );
        assert_eq!(
            (b.country.as_deref(), b.city.as_deref()),
            (Some("Germany"), None)
        );
        assert_eq!(
            (b.arb_value_share, b.arb_value_per_1k_slots_usd),
            (75.0, 187.5)
        );
        assert_eq!(
            (rows[1].client.as_str(), rows[1].stake_sol),
            ("Unknown", None)
        );
        // A leader without an arb is listed at zero.
        assert_eq!((rows[2].arb_count, rows[2].leader_slots), (0, 4));
    }
}
