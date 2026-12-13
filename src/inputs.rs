//! Input sources. Each turns its stream into lines for the hub and reconnects on failure.

use crate::config::InputConfig;
use crate::hub::{LinkState, Reporter};
use crate::nmea::LineFramer;
use crate::serial;
use bytes::Bytes;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;

mod http_json;

const RETRY_DELAY: Duration = Duration::from_secs(3);

type Lines = mpsc::Sender<Bytes>;

/// Runs until cancelled from outside; a lost source is retried forever.
pub async fn run(config: InputConfig, lines: Lines, report: Reporter) {
    loop {
        report.input(LinkState::Starting);
        let error = match session(&config, &lines, &report).await {
            Ok(()) => "source closed the stream".to_string(),
            Err(error) => error,
        };
        log::warn!("input: {error}");
        report.input(LinkState::Down { error });
        tokio::time::sleep(RETRY_DELAY).await;
    }
}

async fn session(config: &InputConfig, lines: &Lines, report: &Reporter) -> Result<(), String> {
    match config {
        InputConfig::Serial { port, baud_rate } => {
            let (port, baud_rate) = serial::detect(port.as_deref(), *baud_rate).await?;
            let stream = serial::open(&port, baud_rate)?;
            report_up(report, format!("{port} @ {baud_rate} baud"));
            pump(stream, lines).await
        }
        InputConfig::TcpClient { host, port } => {
            let address = format!("{host}:{port}");
            let stream = TcpStream::connect(&address)
                .await
                .map_err(|e| format!("{address}: {e}"))?;
            report_up(report, format!("connected to {address}"));
            pump(stream, lines).await
        }
        InputConfig::Udp { bind } => {
            let socket = UdpSocket::bind(bind)
                .await
                .map_err(|e| format!("{bind}: {e}"))?;
            report_up(report, format!("listening on {bind}"));
            receive_datagrams(socket, lines).await
        }
        InputConfig::HttpJson(source) => http_json::poll(source, lines, report).await,
        InputConfig::File { path, interval_ms } => {
            replay(path, Duration::from_millis(*interval_ms), lines, report).await
        }
    }
}

fn report_up(report: &Reporter, detail: String) {
    log::info!("input: {detail}");
    report.input(LinkState::Up { detail });
}

async fn pump(mut reader: impl AsyncRead + Unpin, lines: &Lines) -> Result<(), String> {
    let mut framer = LineFramer::default();
    let mut buf = [0u8; 2048];
    loop {
        let n = reader.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        forward(framer.push(&buf[..n]), lines).await;
    }
}

async fn receive_datagrams(socket: UdpSocket, lines: &Lines) -> Result<(), String> {
    let mut buf = [0u8; 65536];
    loop {
        let (n, _) = socket
            .recv_from(&mut buf)
            .await
            .map_err(|e| e.to_string())?;
        let mut framer = LineFramer::default();
        let mut datagram = framer.push(&buf[..n]);
        datagram.extend(framer.push(b"\n"));
        forward(datagram, lines).await;
    }
}

async fn replay(
    path: &Path,
    interval: Duration,
    lines: &Lines,
    report: &Reporter,
) -> Result<(), String> {
    let text = tokio::fs::read(path)
        .await
        .map_err(|e| format!("{}: {e}", path.display()))?;
    report_up(report, format!("replaying {}", path.display()));
    let all = LineFramer::default().push(&[&text[..], b"\n"].concat());
    if all.is_empty() {
        return Err(format!("{}: no lines", path.display()));
    }
    let mut tick = tokio::time::interval(interval.max(Duration::from_millis(1)));
    for line in all.iter().cycle() {
        tick.tick().await;
        forward(vec![line.clone()], lines).await;
    }
    unreachable!("cycle over a non-empty list never ends")
}

async fn forward(batch: Vec<Bytes>, lines: &Lines) {
    for line in batch {
        // The hub only goes away on shutdown, and then this task is cancelled too.
        let _ = lines.send(line).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tcp_client_input_delivers_lines_and_reports_up() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            socket.write_all(b"$A*41\r\n$B*42\r\n").await.unwrap();
            std::future::pending::<()>().await;
        });
        let (tx, mut rx) = mpsc::channel(8);
        let (report, mut events) = hub::reporter();
        let config = InputConfig::TcpClient {
            host: "127.0.0.1".into(),
            port,
        };
        let task = tokio::spawn(run(config, tx, report));

        assert_eq!(rx.recv().await.unwrap(), Bytes::from_static(b"$A*41"));
        assert_eq!(rx.recv().await.unwrap(), Bytes::from_static(b"$B*42"));
        let mut saw_up = false;
        while let Ok(event) = events.try_recv() {
            saw_up |= matches!(event, hub::Event::Input(LinkState::Up { .. }));
        }
        assert!(saw_up);
        task.abort();
    }

    /// Serves `body` with `status` at /nav on a free local port.
    async fn json_server(status: u16, body: &'static str) -> String {
        use axum::http::StatusCode;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/nav", listener.local_addr().unwrap());
        let reply = (StatusCode::from_u16(status).unwrap(), body);
        let app =
            axum::Router::new().route("/nav", axum::routing::get(move || async move { reply }));
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    fn http_json(url: String) -> InputConfig {
        InputConfig::HttpJson(crate::config::HttpJsonSource {
            url,
            interval_ms: 50,
            accept_invalid_certs: false,
            latitude: "/lat/value".into(),
            longitude: "/lon/value".into(),
            speed_knots: Some("/sog/value".into()),
            course: Some("/cog/value".into()),
            heading: Some("/hdg/value".into()),
        })
    }

    #[tokio::test]
    async fn http_json_input_polls_and_delivers_rmc_and_hdt() {
        let body = r#"{"lat":{"status":"ok","value":40.258331},"lon":{"status":"ok","value":121.390708},
                      "sog":{"value":0.2},"cog":{"value":12.5},"hdg":{"value":86.1}}"#;
        let url = json_server(200, body).await;
        let (tx, mut rx) = mpsc::channel(8);
        let (report, _events) = hub::reporter();
        let task = tokio::spawn(run(http_json(url), tx, report));

        let mut got = Vec::new();
        for _ in 0..4 {
            let line = tokio::time::timeout(Duration::from_secs(5), rx.recv());
            got.push(String::from_utf8(line.await.unwrap().unwrap().to_vec()).unwrap());
        }
        assert!(
            got.iter()
                .all(|line| crate::nmea::is_valid(line.as_bytes()))
        );
        assert!(
            got[0].starts_with("$GPRMC,")
                && got[0].contains(",4015.49986,N,12123.44248,E,0.20,12.5,")
        );
        assert!(got[1].starts_with("$HEHDT,86.1,T*"));
        assert!(got[2].starts_with("$GPRMC,"), "polled again: {got:?}");
        task.abort();
    }

    /// Runs an http_json input and returns its first Down reason.
    async fn http_json_down_reason(url: &str) -> String {
        let (tx, _rx) = mpsc::channel(8);
        let (report, mut events) = hub::reporter();
        let task = tokio::spawn(run(http_json(url.to_string()), tx, report));
        let error = loop {
            let event = tokio::time::timeout(Duration::from_secs(5), events.recv());
            if let hub::Event::Input(LinkState::Down { error }) = event.await.unwrap().unwrap() {
                break error;
            }
        };
        task.abort();
        error
    }

    #[tokio::test]
    async fn http_json_input_reports_why_it_is_down() {
        let url = json_server(503, "busy").await;
        let error = http_json_down_reason(&url).await;
        assert!(error.contains("503"), "{error}");
    }

    #[tokio::test]
    async fn http_json_connection_error_names_the_url_once() {
        let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/nav", closed.local_addr().unwrap());
        drop(closed);
        let error = http_json_down_reason(&url).await;
        assert_eq!(error.matches(&url).count(), 1, "{error}");
    }

    #[tokio::test]
    async fn file_input_replays_in_a_loop() {
        let path =
            std::env::temp_dir().join(format!("gps-gate-replay-{}.nmea", std::process::id()));
        std::fs::write(&path, "$A*41\n$B*42").unwrap();
        let (tx, mut rx) = mpsc::channel(8);
        let (report, _events) = hub::reporter();
        let config = InputConfig::File {
            path: path.clone(),
            interval_ms: 1,
        };
        let task = tokio::spawn(run(config, tx, report));

        let mut got = Vec::new();
        for _ in 0..3 {
            got.push(rx.recv().await.unwrap());
        }
        assert_eq!(got, vec![&b"$A*41"[..], b"$B*42", b"$A*41"]);
        task.abort();
        std::fs::remove_file(path).unwrap();
    }
}
