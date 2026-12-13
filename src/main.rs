// Release builds on Windows run without a console window; status lives in the tray and API.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Maptorium GPS Gate: reads NMEA from one source and shares it with many clients.

mod auth;
mod autostart;
mod config;
mod engine;
mod http;
mod hub;
mod inputs;
mod nmea;
mod outputs;
mod serial;
#[cfg(any(target_os = "linux", windows))]
mod tray;
mod utc;

use crate::auth::Auth;
use crate::autostart::Autostart;
use crate::config::Config;
use crate::engine::Engine;
use crate::hub::Snapshot;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

const USAGE: &str = "usage: maptorium-gps-gate [--config FILE] [--no-tray]";

struct Args {
    config_path: PathBuf,
    tray: bool,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        config_path: config::default_path(),
        tray: true,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => parsed.config_path = args.next().ok_or(USAGE)?.into(),
            "--no-tray" => parsed.tray = false,
            _ => return Err(USAGE.into()),
        }
    }
    Ok(parsed)
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,zbus=warn,tracing=warn"),
    )
    .init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args(std::env::args().skip(1))?;
    let config = config::load_or_create(&args.config_path)?;
    log::info!("config: {}", args.config_path.display());
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    let shutdown = CancellationToken::new();
    let snapshots = Arc::new(watch::channel(Snapshot::empty()).0);
    let auth = Arc::new(Auth::load(auth::path_for(&args.config_path))?);
    let settings_url = http::settings_url(config.http_bind);

    let gate = runtime.spawn(run_gate(
        config,
        args.config_path,
        auth,
        snapshots.clone(),
        shutdown.clone(),
    ));
    if args.tray {
        show_tray(
            &runtime,
            snapshots.subscribe(),
            settings_url,
            shutdown.clone(),
        );
    }
    runtime.block_on(gate).map_err(|e| e.to_string())?
}

#[cfg(any(target_os = "linux", windows))]
fn show_tray(
    runtime: &Runtime,
    snapshots: watch::Receiver<Snapshot>,
    settings_url: String,
    shutdown: CancellationToken,
) {
    tray::run(runtime, snapshots, settings_url, shutdown);
}

#[cfg(not(any(target_os = "linux", windows)))]
fn show_tray(_: &Runtime, _: watch::Receiver<Snapshot>, _: String, _: CancellationToken) {}

/// Runs the engine and the settings API until shutdown (signal, tray Quit or API failure).
async fn run_gate(
    config: Config,
    config_path: PathBuf,
    auth: Arc<Auth>,
    snapshots: Arc<watch::Sender<Snapshot>>,
    shutdown: CancellationToken,
) -> Result<(), String> {
    let on_signal = shutdown.clone();
    tokio::spawn(async move {
        stop_signal().await;
        on_signal.cancel();
    });
    let bind = config.http_bind;
    let (config_tx, config_rx) = watch::channel(config);
    let (commands_tx, commands_rx) = mpsc::channel(4);
    let api = http::Api {
        snapshots: snapshots.subscribe(),
        config: config_rx,
        commands: commands_tx,
        auth,
        autostart: Autostart::for_this_user().map(Arc::new),
    };
    let engine = Engine {
        path: config_path,
        config: config_tx,
        snapshots,
    };
    let engine = tokio::spawn(engine.run(commands_rx, shutdown.clone()));
    let served = http::serve(bind, api, shutdown.clone()).await;
    shutdown.cancel();
    let _ = engine.await;
    log::info!("stopped");
    served
}

/// Ctrl+C everywhere, plus SIGTERM on Unix so `kill` and systemd stop cleanly.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_config_path_and_no_tray() {
        let parsed = args(&["--no-tray", "--config", "/tmp/g.json"]).unwrap();
        assert!(!parsed.tray);
        assert_eq!(parsed.config_path, PathBuf::from("/tmp/g.json"));
    }

    #[test]
    fn rejects_unknown_and_incomplete_arguments() {
        assert!(args(&["--config"]).is_err());
        assert!(args(&["--verbose"]).is_err());
    }
}
