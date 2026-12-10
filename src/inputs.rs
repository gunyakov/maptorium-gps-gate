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
        InputConfig::File { path, interval_ms } => {
            let text = tokio::fs::read(path)
                .await
                .map_err(|e| format!("{}: {e}", path.display()))?;
            report_up(report, format!("replaying {}", path.display()));
            replay(path, &text, Duration::from_millis(*interval_ms), lines).await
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

async fn replay(path: &Path, text: &[u8], interval: Duration, lines: &Lines) -> Result<(), String> {
    let all = LineFramer::default().push(&[text, b"\n"].concat());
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
