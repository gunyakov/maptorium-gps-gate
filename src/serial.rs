//! Serial port listing and NMEA auto-detection.

use crate::nmea::{self, LineFramer};
use serde::Serialize;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio_serial::{SerialPort, SerialPortBuilderExt, SerialPortType, SerialStream};

/// Most receivers ship at 4800 (NMEA standard) or 9600; the rest are common upgrades.
const PROBE_BAUD_RATES: [u32; 6] = [4800, 9600, 38400, 115200, 19200, 57600];
/// Long enough to see one sentence from a 1 Hz receiver.
const PROBE_TIME: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, Serialize)]
pub struct PortInfo {
    pub name: String,
    pub kind: &'static str,
    pub description: Option<String>,
}

pub fn list() -> Vec<PortInfo> {
    let mut ports: Vec<PortInfo> = tokio_serial::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(describe)
        .collect();
    // ttyS2 before ttyS10: shorter names first, then alphabetical.
    ports.sort_by(|a, b| (a.name.len(), &a.name).cmp(&(b.name.len(), &b.name)));
    ports
}

fn describe(port: tokio_serial::SerialPortInfo) -> PortInfo {
    let (kind, description) = match port.port_type {
        SerialPortType::UsbPort(usb) => ("usb", usb.product.or(usb.manufacturer)),
        SerialPortType::BluetoothPort => ("bluetooth", None),
        SerialPortType::PciPort => ("pci", None),
        SerialPortType::Unknown => ("unknown", None),
    };
    PortInfo {
        name: port.port_name,
        kind,
        description,
    }
}

/// Ports worth scanning automatically. Built-in `ttyS*` UARTs are skipped: there
/// are dozens of them on Linux and they are almost never a GPS.
fn looks_like_gps_port(port: &PortInfo) -> bool {
    let name = port.name.to_ascii_lowercase();
    matches!(port.kind, "usb" | "bluetooth")
        || ["ttyacm", "ttyusb", "rfcomm", "com"]
            .iter()
            .any(|prefix| name.rsplit('/').next().unwrap_or("").starts_with(prefix))
}

pub fn open(port: &str, baud_rate: u32) -> Result<SerialStream, String> {
    tokio_serial::new(port, baud_rate)
        .open_native_async()
        .map_err(|e| format!("{port}: {e}"))
}

/// A port that delivered valid NMEA, still open.
pub struct Found {
    pub port: String,
    pub baud_rate: u32,
    pub stream: SerialStream,
}

/// Finds a port and baud rate that deliver valid NMEA. `None` fields are searched.
/// The port stays open: Windows lets one handle at a time hold it, and a closed
/// handle lingers until its cancelled read completes, so opening it again fails.
pub async fn detect(port: Option<&str>, baud_rate: Option<u32>) -> Result<Found, String> {
    let ports: Vec<String> = match port {
        Some(port) => vec![port.to_string()],
        None => list()
            .into_iter()
            .filter(looks_like_gps_port)
            .map(|p| p.name)
            .collect(),
    };
    let rates = baud_rate.map_or(PROBE_BAUD_RATES.to_vec(), |rate| vec![rate]);
    let mut unopened = Vec::new();
    for port in &ports {
        match scan(port, &rates).await {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => {}
            Err(error) => unopened.push(error),
        }
    }
    let mut error = format!("no NMEA on {ports:?} at {rates:?} baud");
    for reason in unopened {
        error += &format!("; {reason}");
    }
    Err(error)
}

/// Tries each rate on one port, through one handle: reopening would race the old one.
async fn scan(port: &str, rates: &[u32]) -> Result<Option<Found>, String> {
    let mut stream = open(port, rates[0])?;
    for &baud_rate in rates {
        stream
            .set_baud_rate(baud_rate)
            .map_err(|e| format!("{port}: {e}"))?;
        if probe(&mut stream).await {
            return Ok(Some(Found {
                port: port.to_string(),
                baud_rate,
                stream,
            }));
        }
    }
    Ok(None)
}

async fn probe(stream: &mut SerialStream) -> bool {
    let search = async {
        let mut framer = LineFramer::default();
        let mut buf = [0u8; 512];
        while let Ok(n @ 1..) = stream.read(&mut buf).await {
            if framer
                .push(&buf[..n])
                .iter()
                .any(|line| nmea::is_valid(line))
            {
                return true;
            }
        }
        false
    };
    tokio::time::timeout(PROBE_TIME, search)
        .await
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(name: &str, kind: &'static str) -> PortInfo {
        PortInfo {
            name: name.into(),
            kind,
            description: None,
        }
    }

    #[test]
    fn auto_scan_picks_usb_like_ports_only() {
        assert!(looks_like_gps_port(&port("/dev/ttyACM0", "unknown")));
        assert!(looks_like_gps_port(&port("/dev/ttyUSB1", "unknown")));
        assert!(looks_like_gps_port(&port("COM7", "unknown")));
        assert!(looks_like_gps_port(&port("/dev/ttyXR0", "usb")));
        assert!(!looks_like_gps_port(&port("/dev/ttyS4", "unknown")));
    }

    #[tokio::test]
    async fn detect_says_why_a_port_would_not_open() {
        let Err(error) = detect(Some("/dev/no-such-gps"), None).await else {
            panic!("a missing port opened");
        };
        // The reason after the name is the OS's own words, which differ by system.
        assert!(error.contains("baud; /dev/no-such-gps: "), "{error}");
    }
}
