//! Output sinks. Each subscribes to the hub's fan-out and restarts on failure.

use crate::config::OutputConfig;
use crate::hub::{LinkState, Reporter};
use crate::nmea::Fix;
use crate::serial;
use bytes::Bytes;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;
use tokio::task::JoinSet;

mod gpsd;
#[cfg(unix)]
mod virtual_serial;

const RETRY_DELAY: Duration = Duration::from_secs(3);

pub type Feed = broadcast::Sender<Bytes>;

/// One output slot, identified to the hub by its index in the config list.
struct Slot {
    index: usize,
    report: Reporter,
}

impl Slot {
    fn up(&self, detail: impl Into<String>, clients: usize) {
        let link = LinkState::Up {
            detail: detail.into(),
        };
        self.report.output(self.index, link, clients);
    }
}

/// Runs until cancelled from outside; a failed sink is reopened forever.
pub async fn run(index: usize, config: OutputConfig, feed: Feed, report: Reporter) {
    let slot = Slot { index, report };
    loop {
        slot.report.output(index, LinkState::Starting, 0);
        let error = session(&config, &feed, &slot).await;
        log::warn!("output {index}: {error}");
        slot.report.output(index, LinkState::Down { error }, 0);
        tokio::time::sleep(RETRY_DELAY).await;
    }
}

/// Returns only on failure.
async fn session(config: &OutputConfig, feed: &Feed, slot: &Slot) -> String {
    let result = match config {
        OutputConfig::TcpServer { bind } => tcp_server(*bind, feed, slot).await,
        OutputConfig::Gpsd { bind } => gpsd_server(*bind, feed, slot).await,
        OutputConfig::Udp { target } => udp(*target, feed, slot).await,
        OutputConfig::Serial { port, baud_rate } => {
            let stream = serial::open(port, *baud_rate);
            stream_to(stream, format!("{port} @ {baud_rate} baud"), feed, slot).await
        }
        OutputConfig::File { path } => {
            let file = open_append(path).await;
            stream_to(file, format!("appending to {}", path.display()), feed, slot).await
        }
        OutputConfig::VirtualSerial { link } => virtual_serial(link, feed, slot).await,
    };
    result.err().unwrap_or_else(|| "stopped".into())
}

/// Next sentence as received. Skips what a slow sink missed.
async fn next_sentence(rx: &mut broadcast::Receiver<Bytes>) -> Bytes {
    loop {
        match rx.recv().await {
            Ok(line) => return line,
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => std::future::pending().await,
        }
    }
}

/// Next sentence, terminated for the wire.
async fn next_line(rx: &mut broadcast::Receiver<Bytes>) -> Bytes {
    [&next_sentence(rx).await[..], b"\r\n"].concat().into()
}

async fn tcp_server(bind: SocketAddr, feed: &Feed, slot: &Slot) -> Result<(), String> {
    accept_loop(bind, slot, |socket| serve_client(socket, feed.subscribe())).await
}

/// Accepts clients forever, each served by its own task; reports the count.
async fn accept_loop<F, C>(bind: SocketAddr, slot: &Slot, mut serve: F) -> Result<(), String>
where
    F: FnMut(TcpStream) -> C,
    C: Future<Output = ()> + Send + 'static,
{
    let listener = TcpListener::bind(bind)
        .await
        .map_err(|e| format!("{bind}: {e}"))?;
    let detail = format!("listening on {bind}");
    let mut clients = JoinSet::new();
    slot.up(&detail, 0);
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (socket, peer) = accepted.map_err(|e| e.to_string())?;
                log::info!("output {}: client {peer} connected", slot.index);
                let _ = socket.set_nodelay(true);
                clients.spawn(serve(socket));
            }
            Some(_) = clients.join_next() => {}
        }
        slot.up(&detail, clients.len());
    }
}

/// One task keeps the fix (the only writer) and publishes it once per
/// navigation cycle; every client reads it and sends one TPV per publication.
/// A client that falls behind gets the latest cycle, not a backlog.
async fn gpsd_server(bind: SocketAddr, feed: &Feed, slot: &Slot) -> Result<(), String> {
    let (fix_tx, fix_rx) = watch::channel(Fix::default());
    let mut sentences = feed.subscribe();
    let track = async move {
        let mut fix = Fix::default();
        let mut cycle = gpsd::Cycle::default();
        loop {
            let sentence = next_sentence(&mut sentences).await;
            let Some((kind, time)) = gpsd::fix_sentence(&sentence) else {
                continue;
            };
            let step = cycle.step(kind, time);
            if step.before {
                fix_tx.send_replace(fix.clone());
            }
            fix.apply(&sentence);
            if step.after {
                fix_tx.send_replace(fix.clone());
            }
        }
    };
    let serve = accept_loop(bind, slot, |socket| {
        gpsd::session(socket, feed.subscribe(), fix_rx.clone())
    });
    tokio::select! {
        result = serve => result,
        () = track => Err("gpsd fix tracker stopped".into()),
    }
}

async fn serve_client(mut socket: TcpStream, mut rx: broadcast::Receiver<Bytes>) {
    while socket.write_all(&next_line(&mut rx).await).await.is_ok() {}
}

async fn udp(target: SocketAddr, feed: &Feed, slot: &Slot) -> Result<(), String> {
    let local: SocketAddr = match target {
        SocketAddr::V4(_) => ([0, 0, 0, 0], 0).into(),
        SocketAddr::V6(_) => (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let socket = UdpSocket::bind(local).await.map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    let mut rx = feed.subscribe();
    slot.up(format!("sending to {target}"), 0);
    loop {
        let line = next_line(&mut rx).await;
        socket
            .send_to(&line, target)
            .await
            .map_err(|e| format!("{target}: {e}"))?;
    }
}

async fn stream_to(
    sink: Result<impl AsyncWrite + Unpin, String>,
    detail: String,
    feed: &Feed,
    slot: &Slot,
) -> Result<(), String> {
    let mut sink = sink?;
    let mut rx = feed.subscribe();
    slot.up(detail, 0);
    loop {
        sink.write_all(&next_line(&mut rx).await)
            .await
            .map_err(|e| e.to_string())?;
        sink.flush().await.map_err(|e| e.to_string())?;
    }
}

async fn open_append(path: &Path) -> Result<tokio::fs::File, String> {
    tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(unix)]
async fn virtual_serial(link: &Path, feed: &Feed, slot: &Slot) -> Result<(), String> {
    let port = virtual_serial::VirtualPort::create(link)?;
    let mut rx = feed.subscribe();
    slot.up(format!("{} -> {}", link.display(), port.slave_name()), 0);
    loop {
        port.write(&next_line(&mut rx).await)?;
    }
}

#[cfg(not(unix))]
async fn virtual_serial(_link: &Path, _feed: &Feed, _slot: &Slot) -> Result<(), String> {
    Err(
        "virtual_serial works on Linux only; on Windows create a com0com pair \
         and use a serial output on one end of it"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};

    /// Waits until the slot reports Up and returns its detail.
    async fn wait_up(events: &mut tokio::sync::mpsc::UnboundedReceiver<hub::Event>) -> String {
        loop {
            match events.recv().await.unwrap() {
                hub::Event::Output {
                    link: LinkState::Up { detail },
                    ..
                } => return detail,
                hub::Event::Output {
                    link: LinkState::Down { error },
                    ..
                } => panic!("{error}"),
                _ => {}
            }
        }
    }

    #[tokio::test]
    async fn tcp_server_sends_crlf_sentences_to_each_client() {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bind = probe.local_addr().unwrap();
        drop(probe);
        let (feed, _) = broadcast::channel(16);
        let (report, mut events) = hub::reporter();
        let config = OutputConfig::TcpServer { bind };
        let task = tokio::spawn(run(0, config, feed.clone(), report));
        wait_up(&mut events).await;

        let mut a = TcpStream::connect(bind).await.unwrap();
        let mut b = TcpStream::connect(bind).await.unwrap();
        while feed.receiver_count() < 2 {
            tokio::task::yield_now().await;
        }
        feed.send(Bytes::from_static(b"$A*41")).unwrap();
        for client in [&mut a, &mut b] {
            let mut buf = [0u8; 7];
            client.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"$A*41\r\n");
        }
        task.abort();
    }

    /// Connects, sends `watch` after the greeting, returns the reply classes.
    async fn gpsd_client(bind: SocketAddr, watch: &str) -> tokio::io::BufReader<TcpStream> {
        let mut client = tokio::io::BufReader::new(TcpStream::connect(bind).await.unwrap());
        let mut classes = Vec::new();
        for _ in 0..3 {
            if classes.len() == 1 {
                client.get_mut().write_all(watch.as_bytes()).await.unwrap();
            }
            let mut line = String::new();
            client.read_line(&mut line).await.unwrap();
            let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
            classes.push(reply["class"].as_str().unwrap().to_string());
        }
        assert_eq!(classes, ["VERSION", "DEVICES", "WATCH"]);
        client
    }

    #[tokio::test]
    async fn gpsd_sends_one_tpv_per_cycle_to_json_watchers_and_sentences_to_nmea_watchers() {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bind = probe.local_addr().unwrap();
        drop(probe);
        let (feed, _) = broadcast::channel(16);
        let (report, mut events) = hub::reporter();
        let task = tokio::spawn(run(0, OutputConfig::Gpsd { bind }, feed.clone(), report));
        wait_up(&mut events).await;

        let mut json = gpsd_client(bind, "?WATCH={\"enable\":true,\"json\":true};").await;
        let mut nmea = gpsd_client(bind, "?WATCH={\"enable\":true,\"nmea\":true};\n").await;
        let with_checksum = |body: &str| {
            let sum = body.bytes().fold(0u8, |acc, b| acc ^ b);
            format!("${body}*{sum:02X}")
        };
        let cycles: Vec<String> = ["123519", "123520", "123521"]
            .iter()
            .flat_map(|time| {
                [
                    format!("GPRMC,{time},A,4807.038,N,01131.000,E,022.4,084.4,091226,003.1,W"),
                    format!("GPGGA,{time},4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,"),
                ]
            })
            .map(|body| with_checksum(&body))
            .collect();
        // Cycles a second apart in reality; a burst would be coalesced to the latest.
        for cycle in cycles.chunks(2) {
            for sentence in cycle {
                feed.send(Bytes::from(sentence.clone())).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let mut tpv_times = Vec::new();
        while tpv_times.len() < 3 {
            let mut line = String::new();
            let read = tokio::time::timeout(Duration::from_millis(300), json.read_line(&mut line));
            if read.await.is_err() {
                break; // nothing more within the window
            }
            let object: serde_json::Value = serde_json::from_str(&line).unwrap();
            if object["class"] == "TPV" {
                assert_eq!(
                    (object["mode"].as_u64(), &object["lat"]),
                    (Some(3), &48.1173.into())
                );
                tpv_times.push(object["time"].as_str().unwrap().to_string());
            }
        }
        // Cycle :19 completes only when :20 begins, and :20 ends a moment later,
        // so the client gets the fresher one; from then on one TPV per cycle.
        assert_eq!(
            tpv_times,
            ["2026-12-09T12:35:20.000Z", "2026-12-09T12:35:21.000Z"]
        );
        let mut line = String::new();
        let read = tokio::time::timeout(Duration::from_secs(1), nmea.read_line(&mut line));
        read.await.unwrap().unwrap();
        assert_eq!(line, format!("{}\r\n", cycles[0]));
        task.abort();
    }

    #[tokio::test]
    async fn file_output_appends_lines() {
        let path = std::env::temp_dir().join(format!("gps-gate-out-{}.nmea", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let (feed, _) = broadcast::channel(16);
        let (report, mut events) = hub::reporter();
        let task = tokio::spawn(run(
            0,
            OutputConfig::File { path: path.clone() },
            feed.clone(),
            report,
        ));
        wait_up(&mut events).await;

        feed.send(Bytes::from_static(b"$A*41")).unwrap();
        feed.send(Bytes::from_static(b"$B*42")).unwrap();
        let expected = "$A*41\r\n$B*42\r\n";
        while std::fs::read_to_string(&path).unwrap_or_default() != expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        task.abort();
        std::fs::remove_file(path).unwrap();
    }
}
