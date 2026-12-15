//! Query and path parameters, validated against the contract's enums and bounds before anything
//! reaches ClickHouse. No parameter value is ever formatted into SQL.

use std::{collections::HashMap, str::FromStr};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use solana_pubkey::Pubkey;

use crate::error::ApiError;

/// The base mints (SOL, USDC, USDT, USD1, USDS), never a long-tail token. Same literals as the
/// materialized views in `clickhouse/rollups.sql`.
pub(crate) const SOL_MINT: &str = "So11111111111111111111111111111111111111112";
pub(crate) const STABLE_MINTS: [&str; 4] = [
    "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
    "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
    "USD1ttGY1N17NEEHLmELoaybftRBUSErhqYiQzvEmuB",
    "USDSwr9ApdHk5bvJKMjzff41FfuX8bSxdKcR81vTwcA",
];

/// The `window` query parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Window {
    H1,
    H24,
    D7,
    D30,
}

impl Window {
    /// Shortest first, as `/meta` lists them.
    pub(crate) const ALL: [Self; 4] = [Self::H1, Self::H24, Self::D7, Self::D30];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::H1 => "1h",
            Self::H24 => "24h",
            Self::D7 => "7d",
            Self::D30 => "30d",
        }
    }

    pub(crate) fn seconds(self) -> i64 {
        match self {
            Self::H1 => 3_600,
            Self::H24 => 86_400,
            Self::D7 => 604_800,
            Self::D30 => 2_592_000,
        }
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// 10,000 USD per 24 hours, prorated to the window and rounded to whole dollars.
    pub(crate) fn volume_floor_usd(self) -> f64 {
        (10_000.0 * self.seconds() as f64 / 86_400.0).round()
    }

    /// Seconds a windowed aggregate stays cached. Short windows move faster relative to their
    /// length (the newest, still-filling bucket is half of `1h`); the long ones are recomputed
    /// about once per bucket (~32 minutes).
    pub(crate) fn ttl_secs(self) -> u64 {
        match self {
            Self::H1 => 60,
            Self::H24 => 300,
            Self::D7 | Self::D30 => 1_800,
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.name() == s)
    }
}

/// The `/tokens` `sort` parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sort {
    LeakageRate,
    ArbValueUsd,
    VolumeUsd,
    ArbCount,
    UniqueSearchers,
    PoolCount,
}

impl Sort {
    pub(crate) const ALL: [Self; 6] = [
        Self::LeakageRate,
        Self::ArbValueUsd,
        Self::VolumeUsd,
        Self::ArbCount,
        Self::UniqueSearchers,
        Self::PoolCount,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::LeakageRate => "leakage_rate",
            Self::ArbValueUsd => "arb_value_usd",
            Self::VolumeUsd => "volume_usd",
            Self::ArbCount => "arb_count",
            Self::UniqueSearchers => "unique_searchers",
            Self::PoolCount => "pool_count",
        }
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == s)
    }
}

/// Raw query parameters, as axum parsed them.
pub(crate) type Query = HashMap<String, String>;

/// `window`, default `24h`.
pub(crate) fn window(q: &Query) -> Result<Window, ApiError> {
    match q.get("window") {
        None => Ok(Window::H24),
        Some(s) => Window::parse(s).ok_or(ApiError::InvalidWindow),
    }
}

/// `sort`, default `leakage_rate`.
pub(crate) fn sort(q: &Query) -> Result<Sort, ApiError> {
    match q.get("sort") {
        None => Ok(Sort::LeakageRate),
        Some(s) => Sort::parse(s).ok_or(ApiError::InvalidParameter(
            "sort must be one of leakage_rate, arb_value_usd, volume_usd, arb_count, \
             unique_searchers, pool_count",
        )),
    }
}

/// `limit` within `1..=max`, default `default`.
pub(crate) fn limit(q: &Query, default: usize, max: usize) -> Result<usize, ApiError> {
    let Some(s) = q.get("limit") else {
        return Ok(default);
    };
    match s.parse::<usize>() {
        Ok(n) if (1..=max).contains(&n) => Ok(n),
        _ => Err(ApiError::InvalidParameter(match max {
            2_000 => "limit must be an integer from 1 to 2000",
            100 => "limit must be an integer from 1 to 100",
            _ => "limit must be an integer from 1 to 50",
        })),
    }
}

/// A path `{mint}`: base58 decoding to exactly 32 bytes, returned in canonical base58.
pub(crate) fn mint(s: &str) -> Result<String, ApiError> {
    Pubkey::from_str(s)
        .map(|pk| pk.to_string())
        .map_err(|_| ApiError::InvalidMint)
}

/// A path `{slot}`. A u32 holds every slot of the next decades.
pub(crate) fn slot(s: &str) -> Result<u64, ApiError> {
    s.parse::<u32>()
        .map(u64::from)
        .map_err(|_| ApiError::InvalidParameter("slot must be a slot number"))
}

/// A path `{signature}`: base58 of the length 64 bytes take.
pub(crate) fn signature(s: &str) -> Result<&str, ApiError> {
    let base58 = |b: u8| b.is_ascii_alphanumeric() && !b"0OIl".contains(&b);
    if (64..=88).contains(&s.len()) && s.bytes().all(base58) {
        Ok(s)
    } else {
        Err(ApiError::InvalidParameter(
            "signature must be base58 of 64 bytes",
        ))
    }
}

pub(crate) fn is_base_mint(mint: &str) -> bool {
    mint == SOL_MINT || STABLE_MINTS.contains(&mint)
}

/// Where a `/tokens` page ends: the last row's sort value as served and its mint. Bound to the
/// window and sort it was issued for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cursor {
    pub(crate) window: Window,
    pub(crate) sort: Sort,
    pub(crate) value: f64,
    pub(crate) mint: String,
}

const CURSOR_MAX_LEN: usize = 256;

impl Cursor {
    pub(crate) fn encode(&self) -> String {
        let raw = format!(
            "{}|{}|{:016x}|{}",
            self.window.name(),
            self.sort.name(),
            self.value.to_bits(),
            self.mint
        );
        URL_SAFE_NO_PAD.encode(raw)
    }

    /// The `cursor` parameter, if any. Rejects anything this server did not issue for the same
    /// window and sort.
    pub(crate) fn from_query(
        q: &Query,
        window: Window,
        sort: Sort,
    ) -> Result<Option<Self>, ApiError> {
        const BAD: ApiError = ApiError::InvalidParameter(
            "cursor is not a next_cursor issued for this window and sort",
        );
        let Some(s) = q.get("cursor") else {
            return Ok(None);
        };
        if s.is_empty() || s.len() > CURSOR_MAX_LEN {
            return Err(BAD);
        }
        let raw = URL_SAFE_NO_PAD.decode(s).map_err(|_| BAD)?;
        let raw = String::from_utf8(raw).map_err(|_| BAD)?;
        let mut parts = raw.split('|');
        let (Some(w), Some(so), Some(bits), Some(m), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(BAD);
        };
        if Window::parse(w) != Some(window) || Sort::parse(so) != Some(sort) {
            return Err(BAD);
        }
        let value = u64::from_str_radix(bits, 16)
            .map(f64::from_bits)
            .ok()
            .filter(|v| v.is_finite())
            .ok_or(BAD)?;
        let mint = mint(m).map_err(|_| BAD)?;
        Ok(Some(Self {
            window,
            sort,
            value,
            mint,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(pairs: &[(&str, &str)]) -> Query {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn floors_match_the_contract() {
        let floors: Vec<f64> = Window::ALL.iter().map(|w| w.volume_floor_usd()).collect();
        assert_eq!(floors, [417.0, 10_000.0, 70_000.0, 300_000.0]);
    }

    #[test]
    fn window_defaults_and_rejects() {
        assert_eq!(window(&q(&[])).ok(), Some(Window::H24));
        assert_eq!(window(&q(&[("window", "7d")])).ok(), Some(Window::D7));
        for bad in ["", "2h", "24H", "1d", "30d "] {
            assert!(matches!(
                window(&q(&[("window", bad)])),
                Err(ApiError::InvalidWindow)
            ));
        }
    }

    #[test]
    fn limit_bounds() {
        assert_eq!(limit(&q(&[]), 50, 100).ok(), Some(50));
        assert_eq!(limit(&q(&[("limit", "1")]), 50, 100).ok(), Some(1));
        assert_eq!(limit(&q(&[("limit", "100")]), 50, 100).ok(), Some(100));
        for bad in ["0", "101", "-1", "abc", "", "1.5"] {
            assert!(limit(&q(&[("limit", bad)]), 50, 100).is_err(), "{bad}");
        }
        assert!(limit(&q(&[("limit", "51")]), 20, 50).is_err());
    }

    #[test]
    fn mint_validation() {
        assert_eq!(mint(SOL_MINT).ok().as_deref(), Some(SOL_MINT));
        // 32 bytes of zeros is a valid key.
        assert!(mint("11111111111111111111111111111111").is_ok());
        for bad in [
            "",
            "not-base58!",
            "0OIl0OIl0OIl0OIl0OIl0OIl0OIl0OIl",
            // 31 bytes
            "1111111111111111111111111111111",
            // a 64-byte signature
            "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW",
        ] {
            assert!(matches!(mint(bad), Err(ApiError::InvalidMint)), "{bad}");
        }
        assert!(is_base_mint(STABLE_MINTS[0]) && !is_base_mint("11111111111111111111111111111111"));
    }

    #[test]
    fn cursor_round_trip_and_binding() {
        let c = Cursor {
            window: Window::D7,
            sort: Sort::ArbValueUsd,
            value: 1234.56,
            mint: SOL_MINT.to_owned(),
        };
        let s = c.encode();
        assert!(s.len() <= CURSOR_MAX_LEN);
        assert!(
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
        let back = Cursor::from_query(&q(&[("cursor", &s)]), Window::D7, Sort::ArbValueUsd);
        assert_eq!(back.ok().flatten(), Some(c));
        // Same cursor, other window or sort.
        assert!(Cursor::from_query(&q(&[("cursor", &s)]), Window::H24, Sort::ArbValueUsd).is_err());
        assert!(Cursor::from_query(&q(&[("cursor", &s)]), Window::D7, Sort::ArbCount).is_err());
        for bad in ["", "!!", "abc", &"A".repeat(300)] {
            assert!(
                matches!(
                    Cursor::from_query(&q(&[("cursor", bad)]), Window::D7, Sort::ArbValueUsd),
                    Err(ApiError::InvalidParameter(_))
                ),
                "{bad}"
            );
        }
        assert_eq!(
            Cursor::from_query(&q(&[]), Window::D7, Sort::ArbCount).ok(),
            Some(None)
        );
    }
}
