//! Per-tier request limits: keyless callers per client IP, API keys per key, the Atlas' own keys
//! per key at a higher quota. One governor keyed limiter per tier, since a single tower_governor
//! layer has one quota.

use std::{collections::HashMap, net::IpAddr, num::NonZeroU32, sync::Arc};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue},
    middleware::Next,
    response::{IntoResponse, Response},
};
use governor::{
    Quota, RateLimiter,
    clock::{Clock, DefaultClock},
    middleware::StateInformationMiddleware,
    state::keyed::DefaultKeyedStateStore,
};

use crate::error::ApiError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    Keyless,
    Keyed,
    Atlas,
}

impl Tier {
    pub(crate) fn per_minute(self) -> u32 {
        match self {
            Self::Keyless => 30,
            Self::Keyed => 300,
            Self::Atlas => 3_000,
        }
    }
}

type Limiter<K> =
    RateLimiter<K, DefaultKeyedStateStore<K>, DefaultClock, StateInformationMiddleware>;

fn limiter<K: std::hash::Hash + Eq + Clone>(tier: Tier) -> Limiter<K> {
    let n = NonZeroU32::new(tier.per_minute()).unwrap_or(NonZeroU32::MIN);
    RateLimiter::keyed(Quota::per_minute(n)).with_middleware::<StateInformationMiddleware>()
}

pub(crate) struct RateLimits {
    keys: HashMap<String, Tier>,
    by_ip: Limiter<IpAddr>,
    keyed: Limiter<String>,
    atlas: Limiter<String>,
}

/// What one request is allowed: through with `remaining` calls left this minute, or not.
enum Verdict {
    Pass { limit: u32, remaining: u32 },
    Limited { limit: u32, retry_after_secs: u64 },
}

impl RateLimits {
    /// `keys` maps each accepted `X-API-Key` value to its tier (`Keyed` or `Atlas`).
    pub(crate) fn new(keys: HashMap<String, Tier>) -> Self {
        Self {
            keys,
            by_ip: limiter(Tier::Keyless),
            keyed: limiter(Tier::Keyed),
            atlas: limiter(Tier::Atlas),
        }
    }

    fn check<K: std::hash::Hash + Eq + Clone>(l: &Limiter<K>, key: &K, tier: Tier) -> Verdict {
        let limit = tier.per_minute();
        match l.check_key(key) {
            Ok(snap) => Verdict::Pass {
                limit,
                remaining: snap.remaining_burst_capacity(),
            },
            Err(not_until) => {
                let wait = not_until.wait_time_from(l.clock().now());
                Verdict::Limited {
                    limit,
                    retry_after_secs: wait.as_secs() + u64::from(wait.subsec_nanos() > 0),
                }
            }
        }
    }

    /// Drops the state of callers idle long enough to be back at a full quota.
    pub(crate) fn forget_idle(&self) {
        self.by_ip.retain_recent();
        self.keyed.retain_recent();
        self.atlas.retain_recent();
    }
}

/// The rate-limit middleware for every route. An unknown key is `invalid_api_key`, never
/// downgraded to keyless; the attempt still counts against the caller's IP, so guessing keys is
/// as limited as keyless use.
pub(crate) async fn layer(
    State(limits): State<Arc<RateLimits>>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    let ip = peer.ip();
    let verdict = match api_key(req.headers()) {
        None => RateLimits::check(&limits.by_ip, &ip, Tier::Keyless),
        Some(key) => match key.and_then(|k| limits.keys.get_key_value(k)) {
            Some((k, Tier::Atlas)) => RateLimits::check(&limits.atlas, k, Tier::Atlas),
            Some((k, _)) => RateLimits::check(&limits.keyed, k, Tier::Keyed),
            None => match RateLimits::check(&limits.by_ip, &ip, Tier::Keyless) {
                Verdict::Pass { .. } => return ApiError::InvalidApiKey.into_response(),
                limited => limited,
            },
        },
    };
    match verdict {
        Verdict::Pass { limit, remaining } => {
            let mut res = next.run(req).await;
            set_headers(res.headers_mut(), limit, remaining);
            res
        }
        Verdict::Limited {
            limit,
            retry_after_secs,
        } => {
            let mut res = ApiError::RateLimited { retry_after_secs }.into_response();
            set_headers(res.headers_mut(), limit, 0);
            res
        }
    }
}

/// `None` without the header, `Some(None)` when it is present but not text.
fn api_key(h: &HeaderMap) -> Option<Option<&str>> {
    h.get("x-api-key").map(|v| v.to_str().ok())
}

fn set_headers(h: &mut HeaderMap, limit: u32, remaining: u32) {
    h.insert("x-ratelimit-limit", HeaderValue::from(limit));
    h.insert("x-ratelimit-remaining", HeaderValue::from(remaining));
}
