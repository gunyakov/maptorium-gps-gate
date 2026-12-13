//! Settings: one JSON file, the same shape the HTTP API reads and writes.

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Settings API address. A change takes effect after restart.
    pub http_bind: SocketAddr,
    /// No valid sentence for this long turns the tray icon red.
    pub no_data_timeout_secs: u64,
    pub input: InputConfig,
    pub outputs: Vec<OutputConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputConfig {
    /// `port: null` scans USB serial ports for NMEA; `baud_rate: null` tries common rates.
    Serial {
        port: Option<String>,
        baud_rate: Option<u32>,
    },
    TcpClient {
        host: String,
        port: u16,
    },
    Udp {
        bind: SocketAddr,
    },
    /// Polls a JSON API (e.g. FOS Bridge) and turns the answer into RMC and HDT.
    HttpJson(HttpJsonSource),
    /// Replays an NMEA log in a loop, one line every `interval_ms`.
    File {
        path: PathBuf,
        interval_ms: u64,
    },
}

/// Values are found by JSON Pointer; a missing optional one leaves its field empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpJsonSource {
    pub url: String,
    pub interval_ms: u64,
    /// Accepts a self-signed certificate, as FOS Bridge serves.
    pub accept_invalid_certs: bool,
    /// Decimal degrees, north positive.
    pub latitude: String,
    /// Decimal degrees, east positive.
    pub longitude: String,
    pub speed_knots: Option<String>,
    /// Course over ground, degrees true.
    pub course: Option<String>,
    /// Heading, degrees true; sent as HDT.
    pub heading: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum OutputConfig {
    /// Every connected client gets the stream (Maptorium, OpenCPN, ...).
    TcpServer { bind: SocketAddr },
    /// gpsd JSON protocol for gpsd clients (OpenCPN, Navit, cgps, chrony).
    Gpsd { bind: SocketAddr },
    /// Sends each sentence as a datagram; a broadcast address works.
    Udp { target: SocketAddr },
    /// A real port, or one end of a com0com pair on Windows.
    Serial { port: String, baud_rate: u32 },
    /// Linux only: a pseudo-terminal reachable through the `link` symlink.
    VirtualSerial { link: PathBuf },
    /// Appends every sentence to a log file.
    File { path: PathBuf },
}

impl Default for Config {
    fn default() -> Self {
        Self {
            http_bind: ([127, 0, 0, 1], 8947).into(),
            no_data_timeout_secs: 5,
            input: InputConfig::Serial {
                port: None,
                baud_rate: None,
            },
            outputs: vec![OutputConfig::TcpServer {
                bind: ([0, 0, 0, 0], 2947).into(),
            }],
        }
    }
}

pub fn default_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("maptorium-gps-gate")
        .join("config.json")
}

/// Reads the file, or writes and returns the default when it does not exist.
pub fn load_or_create(path: &Path) -> Result<Config, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let config = Config::default();
            save(path, &config)?;
            Ok(config)
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes through a temp file and rename, so a crash never leaves half a file.
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(config).expect("config always serializes");
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_then_load_round_trips_and_creates_default() {
        let dir = std::env::temp_dir().join(format!("gps-gate-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(load_or_create(&path).unwrap(), Config::default());
        let mut changed = Config::default();
        changed.outputs.push(OutputConfig::Udp {
            target: ([255, 255, 255, 255], 10110).into(),
        });
        save(&path, &changed).unwrap();
        assert_eq!(load_or_create(&path).unwrap(), changed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn http_json_source_reads_the_flat_object_the_settings_page_writes() {
        let json = r#"{"type":"http_json","url":"https://192.168.83.100:8921/x","interval_ms":1000,
            "accept_invalid_certs":true,"latitude":"/lat/value","longitude":"/lon/value",
            "speed_knots":"/sog/value","course":null,"heading":"/hdg/value"}"#;
        let InputConfig::HttpJson(source) = serde_json::from_str(json).unwrap() else {
            panic!("not http_json");
        };
        assert_eq!(
            (source.course.as_deref(), source.heading.as_deref()),
            (None, Some("/hdg/value"))
        );
        let back = serde_json::to_value(InputConfig::HttpJson(source)).unwrap();
        assert_eq!(back["type"], "http_json");
        assert_eq!(back["latitude"], "/lat/value");
        let typo = json.replace("\"heading\"", "\"headnig\"");
        assert!(serde_json::from_str::<InputConfig>(&typo).is_err());
    }

    #[test]
    fn json_uses_tagged_snake_case_and_rejects_unknown_fields() {
        let json = r#"{"type":"tcp_client","host":"10.0.0.5","port":2947}"#;
        let input: InputConfig = serde_json::from_str(json).unwrap();
        assert_eq!(
            input,
            InputConfig::TcpClient {
                host: "10.0.0.5".into(),
                port: 2947
            }
        );
        let typo = r#"{"type":"tcp_client","host":"x","port":1,"prot":2}"#;
        assert!(serde_json::from_str::<InputConfig>(typo).is_err());
    }
}
