//! Configuration from the environment, validated once at startup. See `.env.example`.

use std::{collections::HashMap, net::SocketAddr, path::PathBuf};

use crate::ratelimit::Tier;

/// Shortest accepted API key: anything shorter is guessable at the keyless rate.
const MIN_KEY_LEN: usize = 24;
/// Solana's public node: no key.
const DEFAULT_SOLANA_RPC_URL: &str = "https://api.mainnet-beta.solana.com";

pub(crate) struct Config {
    pub(crate) bind: SocketAddr,
    pub(crate) ch_url: String,
    pub(crate) ch_user: String,
    pub(crate) ch_password: String,
    pub(crate) ch_database: String,
    /// The database `/arbs/feed` reads.
    pub(crate) ch_feed_database: String,
    pub(crate) keys: HashMap<String, Tier>,
    pub(crate) coingecko_key: String,
    pub(crate) coingecko_cache: Option<PathBuf>,
    /// The Solana RPC node asked for the validators' names; `None` leaves them out.
    pub(crate) solana_rpc_url: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    #[error("{var} is not a socket address: {value:?}")]
    Bind { var: &'static str, value: String },
    #[error("{var} holds a key shorter than {MIN_KEY_LEN} characters")]
    ShortKey { var: &'static str },
    #[error("a key is listed twice across ATLAS_API_KEYS and ATLAS_API_ATLAS_KEYS")]
    DuplicateKey,
    #[error("{var} is required")]
    Missing { var: &'static str },
    #[error("{var} is not valid unicode")]
    NotUnicode { var: &'static str },
}

impl Config {
    pub(crate) fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(std::env::var)
    }

    fn from_lookup(
        get: impl Fn(&'static str) -> Result<String, std::env::VarError>,
    ) -> Result<Self, ConfigError> {
        let var = |k: &'static str, default: &str| match get(k) {
            Ok(v) => Ok(v),
            Err(std::env::VarError::NotPresent) => Ok(default.to_owned()),
            Err(std::env::VarError::NotUnicode(_)) => Err(ConfigError::NotUnicode { var: k }),
        };
        let bind_s = var("ATLAS_API_BIND", "127.0.0.1:8080")?;
        let bind = bind_s.parse().map_err(|_| ConfigError::Bind {
            var: "ATLAS_API_BIND",
            value: bind_s,
        })?;
        let mut keys = HashMap::new();
        for (v, tier) in [
            ("ATLAS_API_KEYS", Tier::Keyed),
            ("ATLAS_API_ATLAS_KEYS", Tier::Atlas),
        ] {
            for k in var(v, "")?
                .split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
            {
                if k.len() < MIN_KEY_LEN {
                    return Err(ConfigError::ShortKey { var: v });
                }
                if keys.insert(k.to_owned(), tier).is_some() {
                    return Err(ConfigError::DuplicateKey);
                }
            }
        }
        let coingecko_key = var("ATLAS_API_COINGECKO_KEY", "")?.trim().to_owned();
        if coingecko_key.is_empty() {
            return Err(ConfigError::Missing {
                var: "ATLAS_API_COINGECKO_KEY",
            });
        }
        let ch_database = var("ATLAS_API_CH_DATABASE", "atlas")?;
        let rpc = var("ATLAS_API_SOLANA_RPC_URL", DEFAULT_SOLANA_RPC_URL)?;
        let cache = var("ATLAS_API_COINGECKO_CACHE", "")?;
        Ok(Self {
            bind,
            ch_url: var("ATLAS_API_CH_URL", "http://127.0.0.1:8123")?,
            ch_user: var("ATLAS_API_CH_USER", "default")?,
            ch_password: var("ATLAS_API_CH_PASSWORD", "")?,
            ch_feed_database: var("ATLAS_API_CH_FEED_DATABASE", &ch_database)?,
            ch_database,
            keys,
            coingecko_key,
            coingecko_cache: (!cache.is_empty()).then(|| PathBuf::from(cache)),
            solana_rpc_url: (!rpc.is_empty()).then_some(rpc),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        // The CoinGecko key is required: present unless a case overrides it.
        let m: HashMap<String, String> = [("ATLAS_API_COINGECKO_KEY", "cg-key")]
            .iter()
            .chain(pairs)
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|k| m.get(k).cloned().ok_or(std::env::VarError::NotPresent))
    }

    #[test]
    fn defaults_and_keys() {
        let k1 = "k".repeat(24);
        let k2 = "a".repeat(30);
        let c = cfg(&[
            ("ATLAS_API_KEYS", &format!(" {k1} ,")),
            ("ATLAS_API_ATLAS_KEYS", &k2),
        ])
        .expect("valid");
        assert_eq!(c.bind.to_string(), "127.0.0.1:8080");
        assert_eq!(c.keys.get(&k1), Some(&Tier::Keyed));
        assert_eq!(c.keys.get(&k2), Some(&Tier::Atlas));
        assert!(matches!(
            cfg(&[("ATLAS_API_KEYS", "short")]),
            Err(ConfigError::ShortKey { .. })
        ));
        assert!(matches!(
            cfg(&[("ATLAS_API_KEYS", &k1), ("ATLAS_API_ATLAS_KEYS", &k1)]),
            Err(ConfigError::DuplicateKey)
        ));
        assert!(matches!(
            cfg(&[("ATLAS_API_BIND", "nope")]),
            Err(ConfigError::Bind { .. })
        ));
        assert_eq!(c.coingecko_key, "cg-key");
        assert_eq!(c.coingecko_cache, None);
        assert_eq!(c.ch_feed_database, "atlas");
        assert_eq!(c.solana_rpc_url.as_deref(), Some(DEFAULT_SOLANA_RPC_URL));
        let no_names = cfg(&[("ATLAS_API_SOLANA_RPC_URL", "")]).expect("valid");
        assert_eq!(no_names.solana_rpc_url, None);
        let c = cfg(&[("ATLAS_API_CH_DATABASE", "other")]).expect("valid");
        assert_eq!(c.ch_feed_database, "other");
        let c = cfg(&[("ATLAS_API_CH_FEED_DATABASE", "feed")]).expect("valid");
        assert_eq!((&*c.ch_database, &*c.ch_feed_database), ("atlas", "feed"));
        assert!(matches!(
            cfg(&[("ATLAS_API_COINGECKO_KEY", " ")]),
            Err(ConfigError::Missing { .. })
        ));
    }
}
