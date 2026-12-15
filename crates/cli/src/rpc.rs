//! The two RPC calls, and what their errors mean for the person who asked.

use std::{error::Error, time::Duration};

use reqwest::StatusCode;
use serde_json::{Value, json};

/// A full block is several megabytes.
const TIMEOUT: Duration = Duration::from_secs(60);

pub enum Request<'a> {
    Transaction(&'a str),
    Block(u64),
}

#[derive(Debug, thiserror::Error)]
pub enum RpcError {
    #[error(
        "the RPC is limiting how often you can ask. Wait a minute and try again, or use another RPC with --rpc URL"
    )]
    RateLimited,
    #[error("cannot reach the RPC: {0}. Check the network and the URL, or read a saved answer")]
    Unreachable(String),
    #[error("the RPC answered HTTP {0}")]
    Http(StatusCode),
    #[error("not the JSON of an RPC answer: {0}")]
    NotJson(#[from] serde_json::Error),
    #[error(
        "the RPC has no block for that slot: most likely its leader skipped it. Try the next slot"
    )]
    SkippedSlot,
    #[error(
        "the RPC does not have that block: it is too old for this RPC, or not finalized yet. Try another slot, or another RPC with --rpc URL"
    )]
    NoBlock,
    #[error(
        "the RPC has no such transaction: the signature is wrong, not finalized yet, or too old for this RPC"
    )]
    NotFound,
    #[error("the RPC refused: {0}")]
    Refused(String),
}

pub async fn fetch(url: &str, request: &Request<'_>) -> Result<String, RpcError> {
    let mut options = json!({
        "encoding": "json",
        "commitment": "finalized",
        "maxSupportedTransactionVersion": 1,
    });
    let (method, target) = match request {
        Request::Transaction(signature) => ("getTransaction", json!(signature)),
        Request::Block(slot) => {
            options["rewards"] = json!(false);
            ("getBlock", json!(slot))
        }
    };
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": [target, options]});
    let unreachable = |error: reqwest::Error| {
        // The URL may hold a key, and reqwest hides the cause behind its own message.
        let error = error.without_url();
        let mut cause: &dyn Error = &error;
        while let Some(source) = cause.source() {
            cause = source;
        }
        RpcError::Unreachable(cause.to_string())
    };
    let response = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(unreachable)?
        .post(url)
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(unreachable)?;
    let status = response.status();
    let text = response.text().await.map_err(unreachable)?;
    // Some RPCs send a JSON error with an HTTP error status. It says more than the status.
    let is_json = || serde_json::from_str::<Value>(&text).is_ok_and(|v| v["error"].is_object());
    match status {
        StatusCode::TOO_MANY_REQUESTS => Err(RpcError::RateLimited),
        status if status.is_success() || is_json() => Ok(text),
        status => Err(RpcError::Http(status)),
    }
}

/// The `result` of an RPC answer.
pub fn result(text: &str) -> Result<Value, RpcError> {
    let mut answer: Value = serde_json::from_str(text)?;
    let error = &answer["error"];
    if error.is_null() {
        let result = answer["result"].take();
        return if result.is_null() {
            Err(RpcError::NotFound)
        } else {
            Ok(result)
        };
    }
    Err(match error["code"].as_i64() {
        Some(429) => RpcError::RateLimited,
        // Skipped, or skipped according to the long-term storage.
        Some(-32007 | -32009) => RpcError::SkippedSlot,
        // Cleaned up, not available for the slot, no status yet.
        Some(-32001 | -32004 | -32014) => RpcError::NoBlock,
        _ => RpcError::Refused(
            error["message"]
                .as_str()
                .map_or_else(|| error.to_string(), str::to_owned),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_errors_say_what_happened() {
        let error = |text: &str| result(text).expect_err("an error").to_string();
        let coded = |code: i64| {
            error(&format!(
                r#"{{"error":{{"code":{code},"message":"words"}}}}"#
            ))
        };
        assert!(coded(429).contains("Wait a minute"));
        assert!(coded(-32009).contains("skipped"));
        assert!(coded(-32004).contains("does not have that block"));
        assert!(coded(-32602).contains("refused: words"));
        assert!(error(r#"{"result":null}"#).contains("no such transaction"));
        assert!(error("<html>").contains("not the JSON"));
        assert_eq!(result(r#"{"result":{"slot":1}}"#).unwrap()["slot"], 1);
    }
}
