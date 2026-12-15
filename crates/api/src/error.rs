//! The contract's single error shape (`components/schemas/Error`) and its status codes.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use serde::Serialize;

/// Seconds a client should wait after `unavailable`: one refresh tick of the server.
pub(crate) const UNAVAILABLE_RETRY_SECS: u64 = 15;

/// Every non-2xx answer the API gives. The message is the contract's human-readable detail.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ApiError {
    #[error("window must be one of 1h, 24h, 7d, 30d")]
    InvalidWindow,
    #[error("mint must be base58 and decode to exactly 32 bytes")]
    InvalidMint,
    #[error("{0}")]
    InvalidParameter(&'static str),
    #[error("unknown API key")]
    InvalidApiKey,
    #[error("no recorded activity for this mint")]
    UnknownToken,
    #[error("no recorded long-tail arb in this slot with this signature")]
    UnknownArb,
    #[error("rate limit exceeded, retry later")]
    RateLimited { retry_after_secs: u64 },
    #[error("data temporarily unavailable")]
    Unavailable,
    #[error("internal error")]
    Internal,
}

impl ApiError {
    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::InvalidWindow => (StatusCode::BAD_REQUEST, "invalid_window"),
            Self::InvalidMint => (StatusCode::BAD_REQUEST, "invalid_mint"),
            Self::InvalidParameter(_) => (StatusCode::BAD_REQUEST, "invalid_parameter"),
            Self::InvalidApiKey => (StatusCode::UNAUTHORIZED, "invalid_api_key"),
            Self::UnknownToken => (StatusCode::NOT_FOUND, "unknown_token"),
            Self::UnknownArb => (StatusCode::NOT_FOUND, "unknown_arb"),
            Self::RateLimited { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

#[derive(Serialize)]
struct Body<'a> {
    error: Detail<'a>,
}

#[derive(Serialize)]
struct Detail<'a> {
    code: &'a str,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let body = Body {
            error: Detail {
                code,
                message: self.to_string(),
            },
        };
        let mut res = (status, Json(body)).into_response();
        let retry = match self {
            Self::RateLimited { retry_after_secs } => Some(retry_after_secs),
            Self::Unavailable => Some(UNAVAILABLE_RETRY_SECS),
            _ => None,
        };
        if let Some(secs) = retry {
            res.headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(secs.max(1)));
        }
        res
    }
}

/// A failed ClickHouse read as the client sees it: the store being down, slow or over its quota
/// is `unavailable` (retry later), anything else is a bug on this side (`internal`). Logged here,
/// where the decision is made, and nowhere else.
pub(crate) fn from_store(what: &str, err: &clickhouse::error::Error) -> ApiError {
    use clickhouse::error::Error as E;
    // TIMEOUT_EXCEEDED, QUOTA_EXCEEDED, TOO_MANY_SIMULTANEOUS_QUERIES, MEMORY_LIMIT_EXCEEDED.
    const TRANSIENT: [&str; 4] = ["Code: 159.", "Code: 201.", "Code: 202.", "Code: 241."];
    let transient = match err {
        E::Network(_) | E::TimedOut => true,
        E::BadResponse(msg) => TRANSIENT.iter().any(|c| msg.contains(c)),
        _ => false,
    };
    if transient {
        tracing::warn!(query = what, error = %err, "clickhouse unavailable");
        ApiError::Unavailable
    } else {
        tracing::error!(query = what, error = %err, "clickhouse query failed");
        ApiError::Internal
    }
}

#[cfg(test)]
mod tests {
    use super::ApiError;
    use axum::{body::to_bytes, http::StatusCode, response::IntoResponse};

    async fn render(e: ApiError) -> (StatusCode, Option<String>, serde_json::Value) {
        let res = e.into_response();
        let status = res.status();
        let retry = res
            .headers()
            .get("retry-after")
            .map(|v| v.to_str().unwrap_or_default().to_owned());
        let body = to_bytes(res.into_body(), 4096).await.expect("small body");
        (
            status,
            retry,
            serde_json::from_slice(&body).expect("json body"),
        )
    }

    #[tokio::test]
    async fn every_error_has_the_contract_shape() {
        let cases = [
            (ApiError::InvalidWindow, 400, "invalid_window"),
            (ApiError::InvalidMint, 400, "invalid_mint"),
            (
                ApiError::InvalidParameter("limit"),
                400,
                "invalid_parameter",
            ),
            (ApiError::InvalidApiKey, 401, "invalid_api_key"),
            (ApiError::UnknownToken, 404, "unknown_token"),
            (ApiError::UnknownArb, 404, "unknown_arb"),
            (
                ApiError::RateLimited {
                    retry_after_secs: 2,
                },
                429,
                "rate_limited",
            ),
            (ApiError::Internal, 500, "internal"),
            (ApiError::Unavailable, 503, "unavailable"),
        ];
        for (err, status, code) in cases {
            let (got, retry, body) = render(err).await;
            assert_eq!(got.as_u16(), status, "{code}");
            assert_eq!(body["error"]["code"], code);
            assert!(
                body["error"]["message"]
                    .as_str()
                    .is_some_and(|m| !m.is_empty())
            );
            assert_eq!(body.as_object().map(|o| o.len()), Some(1));
            assert_eq!(retry.is_some(), status == 429 || status == 503, "{code}");
        }
    }
}
