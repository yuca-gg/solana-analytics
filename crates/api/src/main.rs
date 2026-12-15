//! Long Tail MEV Atlas public API (`api/openapi.yaml`): read-only leakage metrics for long-tail
//! Solana tokens, read from ClickHouse tables over the network.

mod analytics;
mod api;
mod arb;
mod chain;
mod coingecko;
mod config;
mod error;
mod feed;
mod landing;
mod longtail;
mod params;
mod ratelimit;
mod searchers;
mod state;
mod store;
mod time;
mod validators;

use std::{net::SocketAddr, process::ExitCode, sync::Arc};

use tracing_subscriber::EnvFilter;

use crate::{
    coingecko::Pro, config::Config, feed::Feed, longtail::Classifier, ratelimit::RateLimits,
    state::AppState, store::Store, validators::Names,
};

/// `EX_CONFIG`: a bad configuration, not worth restarting into.
const EXIT_CONFIG: u8 = 78;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "invalid configuration");
            return ExitCode::from(EXIT_CONFIG);
        }
    };
    let client = clickhouse::Client::default()
        .with_url(&cfg.ch_url)
        .with_user(&cfg.ch_user)
        .with_password(&cfg.ch_password)
        .with_database(&cfg.ch_database);
    let coingecko = match Pro::new(&cfg.coingecko_key) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "invalid configuration");
            return ExitCode::from(EXIT_CONFIG);
        }
    };
    let classifier = Classifier::new(Box::new(coingecko), cfg.coingecko_cache.clone());
    let feed = Feed::new(Store::new(
        client.clone().with_database(&cfg.ch_feed_database),
    ));
    let names = match Names::new(cfg.solana_rpc_url) {
        Ok(n) => n,
        Err(e) => {
            tracing::error!(error = %e, "cannot build the HTTPS client");
            return ExitCode::FAILURE;
        }
    };
    let state = Arc::new(AppState::new(Store::new(client), feed, classifier, names));
    let limits = Arc::new(RateLimits::new(cfg.keys));
    let refresher = tokio::spawn(state.clone().run_refresher(limits.clone()));
    let follower = tokio::spawn(feed::run(state.clone()));
    let app = api::router(state, limits).into_make_service_with_connect_info::<SocketAddr>();
    let listener = match tokio::net::TcpListener::bind(cfg.bind).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(bind = %cfg.bind, error = %e, "cannot listen");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(bind = %cfg.bind, clickhouse = %cfg.ch_url, "serving /public/v1");
    let served = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await;
    refresher.abort();
    follower.abort();
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "server failed");
            ExitCode::FAILURE
        }
    }
}

/// Resolves on SIGINT or SIGTERM; in-flight requests then finish before `serve` returns.
async fn shutdown() {
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::warn!(error = %e, "no SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = term => {}
    }
    tracing::info!("shutting down");
}
