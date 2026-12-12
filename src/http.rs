//! Web settings page and its JSON API. Status is open to anyone who reaches the
//! address; the config and the password need a login once a password is set.

use crate::auth::{self, Auth};
use crate::autostart::{self, Autostart, AutostartState};
use crate::config::Config;
use crate::engine::SetConfig;
use crate::hub::{Snapshot, Status};
use crate::serial::{self, PortInfo};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tower_http::cors::{Any, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;

#[derive(Clone)]
pub struct Api {
    pub snapshots: watch::Receiver<Snapshot>,
    pub config: watch::Receiver<Config>,
    pub commands: mpsc::Sender<SetConfig>,
    pub auth: Arc<Auth>,
    /// `None` where the system has no per-user autostart.
    pub autostart: Option<Arc<Autostart>>,
}

const INDEX_HTML: &str = include_str!("web/index.html");
const APP_JS: &str = include_str!("web/app.js");
const APP_CSS: &str = include_str!("web/app.css");
const ICON_SVG: &str = include_str!("../assets/maptorium-gps-gate.svg");

pub fn router(api: Api) -> Router {
    // Other pages may read the status, but only this page may change settings:
    // writes need JSON (a CORS preflight, refused here) and a SameSite cookie.
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET]);
    let admin = Router::new()
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/password", put(set_password).delete(remove_password))
        .route("/api/autostart", get(get_autostart).put(put_autostart))
        .route_layer(middleware::from_fn_with_state(api.clone(), require_admin));
    Router::new()
        .route("/", get(|| async { Html(INDEX_HTML) }))
        .route(
            "/app.js",
            get(|| asset("text/javascript; charset=utf-8", APP_JS)),
        )
        .route(
            "/app.css",
            get(|| asset("text/css; charset=utf-8", APP_CSS)),
        )
        .route("/icon.svg", get(|| asset("image/svg+xml", ICON_SVG)))
        .route("/api/status", get(status))
        .route("/api/nmea", get(nmea))
        .route("/api/serial-ports", get(serial_ports))
        .route("/api/session", get(session))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .merge(admin)
        .layer(cors)
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .with_state(api)
}

pub async fn serve(bind: SocketAddr, api: Api, shutdown: CancellationToken) -> Result<(), String> {
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("settings page {bind}: {e}"))?;
    log::info!("settings page on {}", settings_url(bind));
    axum::serve(listener, router(api))
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await
        .map_err(|e| e.to_string())
}

/// Where a browser on this machine finds the page; 0.0.0.0 is not an address to open.
pub fn settings_url(bind: SocketAddr) -> String {
    let mut local = bind;
    if bind.ip().is_unspecified() {
        local.set_ip(match bind {
            SocketAddr::V4(_) => [127, 0, 0, 1].into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    format!("http://{local}/")
}

async fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, content_type)], body)
}

fn token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(auth::token_from_cookies)
}

async fn require_admin(State(api): State<Api>, request: Request, next: Next) -> Response {
    if api.auth.allows(token(request.headers())) {
        next.run(request).await
    } else {
        (StatusCode::UNAUTHORIZED, "log in first").into_response()
    }
}

fn session_cookie(token: &str) -> HeaderValue {
    let cookie = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
        auth::COOKIE,
        auth::SESSION_TTL.as_secs()
    );
    HeaderValue::from_str(&cookie).expect("hex token is a valid header")
}

fn cleared_cookie() -> HeaderValue {
    let cookie = format!(
        "{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0",
        auth::COOKIE
    );
    HeaderValue::from_str(&cookie).expect("static cookie is a valid header")
}

#[derive(Serialize)]
struct SessionInfo {
    password_set: bool,
    /// May change settings: logged in, or no password to log in with.
    admin: bool,
    logged_in: bool,
    min_password_len: usize,
}

async fn session(State(api): State<Api>, headers: HeaderMap) -> Json<SessionInfo> {
    let token = token(&headers);
    Json(SessionInfo {
        password_set: api.auth.password_set(),
        admin: api.auth.allows(token),
        logged_in: api.auth.has_session(token),
        min_password_len: auth::MIN_PASSWORD_LEN,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Password {
    password: String,
}

async fn login(State(api): State<Api>, Json(body): Json<Password>) -> Response {
    match api.auth.login(body.password).await {
        Some(token) => (
            StatusCode::NO_CONTENT,
            [(header::SET_COOKIE, session_cookie(&token))],
        )
            .into_response(),
        None => (StatusCode::UNAUTHORIZED, "wrong password").into_response(),
    }
}

async fn logout(State(api): State<Api>, headers: HeaderMap) -> Response {
    if let Some(token) = token(&headers) {
        api.auth.logout(token);
    }
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, cleared_cookie())],
    )
        .into_response()
}

async fn set_password(State(api): State<Api>, Json(body): Json<Password>) -> Response {
    password_changed(api.auth.set_password(Some(body.password)).await)
}

async fn remove_password(State(api): State<Api>) -> Response {
    password_changed(api.auth.set_password(None).await)
}

fn password_changed(result: Result<Option<String>, String>) -> Response {
    let cookie = match result {
        Ok(Some(token)) => session_cookie(&token),
        Ok(None) => cleared_cookie(),
        Err(e) => return (StatusCode::UNPROCESSABLE_ENTITY, e).into_response(),
    };
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
}

async fn get_autostart(State(api): State<Api>) -> Json<AutostartState> {
    Json(autostart::state(api.autostart.as_deref()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutostartChange {
    enabled: bool,
}

async fn put_autostart(
    State(api): State<Api>,
    Json(change): Json<AutostartChange>,
) -> Result<Json<AutostartState>, (StatusCode, String)> {
    let Some(entry) = api.autostart.as_deref() else {
        return Err((
            StatusCode::NOT_IMPLEMENTED,
            "autostart is not supported here".into(),
        ));
    };
    entry
        .set(change.enabled)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    log::info!("autostart {}", if change.enabled { "on" } else { "off" });
    Ok(Json(autostart::state(Some(entry))))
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;

    fn api(name: &str) -> Api {
        let dir = std::env::temp_dir().join(format!("gps-gate-http-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (commands, mut rx) = mpsc::channel::<SetConfig>(1);
        tokio::spawn(async move {
            while let Some(command) = rx.recv().await {
                let _ = command.reply.send(Ok(()));
            }
        });
        Api {
            snapshots: watch::channel(Snapshot::empty()).1,
            config: watch::channel(Config::default()).1,
            commands,
            auth: Arc::new(Auth::load(dir.join("config.auth.json")).unwrap()),
            autostart: None,
        }
    }

    async fn call(
        api: &Api,
        method: &str,
        uri: &str,
        cookie: Option<&str>,
        body: &str,
    ) -> Response {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if !body.is_empty() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        router(api.clone())
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    fn cookie_of(response: &Response) -> String {
        let set = response.headers()[header::SET_COOKIE].to_str().unwrap();
        set.split(';').next().unwrap().to_string()
    }

    #[tokio::test]
    async fn page_and_status_are_open() {
        let api = api("open");
        let page = call(&api, "GET", "/", None, "").await;
        assert_eq!(page.status(), StatusCode::OK);
        assert!(
            page.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("'self'")
        );
        assert_eq!(
            call(&api, "GET", "/app.js", None, "").await.status(),
            StatusCode::OK
        );
        assert_eq!(
            call(&api, "GET", "/api/status", None, "").await.status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn password_locks_settings_until_login() {
        let api = api("lock");
        // No password yet: settings are open, and setting one keeps this browser in.
        assert_eq!(
            call(&api, "GET", "/api/config", None, "").await.status(),
            StatusCode::OK
        );
        let set = call(
            &api,
            "PUT",
            "/api/password",
            None,
            r#"{"password":"secret"}"#,
        )
        .await;
        assert_eq!(set.status(), StatusCode::NO_CONTENT);
        let mine = cookie_of(&set);
        assert_eq!(
            call(&api, "GET", "/api/config", Some(&mine), "")
                .await
                .status(),
            StatusCode::OK
        );

        // Anyone else is out, for reading and for writing.
        assert_eq!(
            call(&api, "GET", "/api/config", None, "").await.status(),
            StatusCode::UNAUTHORIZED
        );
        let config = serde_json::to_string(&Config::default()).unwrap();
        assert_eq!(
            call(&api, "PUT", "/api/config", None, &config)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&api, "DELETE", "/api/password", None, "")
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let on = r#"{"enabled":true}"#;
        assert_eq!(
            call(&api, "PUT", "/api/autostart", None, on).await.status(),
            StatusCode::UNAUTHORIZED
        );

        let wrong = call(&api, "POST", "/api/login", None, r#"{"password":"guess"}"#).await;
        assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);
        let right = call(&api, "POST", "/api/login", None, r#"{"password":"secret"}"#).await;
        assert_eq!(right.status(), StatusCode::NO_CONTENT);
        let theirs = cookie_of(&right);
        assert_eq!(
            call(&api, "PUT", "/api/config", Some(&theirs), &config)
                .await
                .status(),
            StatusCode::OK
        );

        call(&api, "POST", "/api/logout", Some(&theirs), "").await;
        assert_eq!(
            call(&api, "GET", "/api/config", Some(&theirs), "")
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn settings_url_points_a_wildcard_bind_at_this_machine() {
        assert_eq!(
            settings_url(([0, 0, 0, 0], 8947).into()),
            "http://127.0.0.1:8947/"
        );
        assert_eq!(
            settings_url(([192, 168, 1, 5], 80).into()),
            "http://192.168.1.5:80/"
        );
    }
}
