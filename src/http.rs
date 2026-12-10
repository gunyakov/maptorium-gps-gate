//! Settings and status API. JSON only; Maptorium or curl is the interface.

use crate::config::Config;
use crate::engine::SetConfig;
use crate::hub::{Snapshot, Status};
use crate::serial::{self, PortInfo};
use axum::extract::State;
use axum::http::{Method, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use std::net::SocketAddr;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
pub struct Api {
    pub snapshots: watch::Receiver<Snapshot>,
    pub config: watch::Receiver<Config>,
    pub commands: mpsc::Sender<SetConfig>,
}

pub fn router(api: Api) -> Router {
    // Browsers may read from any page, but only non-browser clients may change settings.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET]);
    Router::new()
        .route("/api/status", get(status))
        .route("/api/nmea", get(nmea))
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/serial-ports", get(serial_ports))
        .layer(cors)
        .with_state(api)
}

pub async fn serve(bind: SocketAddr, api: Api, shutdown: CancellationToken) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("settings API {bind}: {e}"))?;
    log::info!("settings API on http://{bind}/api/status");
    axum::serve(listener, router(api))
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await
        .map_err(|e| e.to_string())
}

async fn status(State(api): State<Api>) -> Json<Status> {
    Json(api.snapshots.borrow().status.clone())
}

async fn nmea(State(api): State<Api>) -> Json<Vec<String>> {
    Json(api.snapshots.borrow().recent.clone())
}

async fn get_config(State(api): State<Api>) -> Json<Config> {
    Json(api.config.borrow().clone())
}

/// Malformed JSON is rejected by the extractor before it gets here.
async fn put_config(
    State(api): State<Api>,
    Json(config): Json<Config>,
) -> Result<Json<Config>, (StatusCode, String)> {
    let unavailable = || (StatusCode::SERVICE_UNAVAILABLE, "shutting down".to_string());
    let (reply, answer) = oneshot::channel();
    let command = SetConfig {
        config: config.clone(),
        reply,
    };
    api.commands
        .send(command)
        .await
        .map_err(|_| unavailable())?;
    let saved = answer.await.map_err(|_| unavailable())?;
    saved.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(config))
}

async fn serial_ports() -> Json<Vec<PortInfo>> {
    Json(
        tokio::task::spawn_blocking(serial::list)
            .await
            .unwrap_or_default(),
    )
}
