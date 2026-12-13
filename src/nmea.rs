//! NMEA 0183 framing, checksum and the few sentences the status needs.

use bytes::Bytes;
use serde::Serialize;

/// A line longer than this cannot be NMEA (spec limit is 82) and is dropped.
const MAX_LINE: usize = 256;

/// Splits a byte stream into lines without CR/LF. Garbage between lines is kept
/// as lines too; validity is decided by [`is_valid`].
#[derive(Default)]
pub struct LineFramer {
    buf: Vec<u8>,
    overflowed: bool,
}

impl LineFramer {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Bytes> {
        let mut lines = Vec::new();
        for &byte in chunk {
            if byte == b'\n' {
                self.finish_line(&mut lines);
            } else if self.buf.len() < MAX_LINE {
                self.buf.push(byte);
            } else {
                self.overflowed = true;
            }
        }
        lines
    }

    fn finish_line(&mut self, lines: &mut Vec<Bytes>) {
        let line = std::mem::take(&mut self.buf);
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        if !self.overflowed && !line.is_empty() {
            lines.push(Bytes::copy_from_slice(line));
        }
        self.overflowed = false;
    }
}

/// `$...*HH` with a matching XOR checksum. AIS (`!...`) is not passed on.
pub fn is_valid(line: &[u8]) -> bool {
    let Some((&start, rest)) = line.split_first() else {
        return false;
    };
    if start != b'$' || rest.len() < 3 {
        return false;
    }
    let (body, tail) = rest.split_at(rest.len() - 3);
    if tail[0] != b'*' {
        return false;
    }
    let expected = std::str::from_utf8(&tail[1..])
        .ok()
        .and_then(|hex| u8::from_str_radix(hex, 16).ok());
    expected == Some(checksum(body))
}

/// XOR of the bytes between `$` and `*`.
fn checksum(body: &[u8]) -> u8 {
    body.iter().fold(0u8, |acc, b| acc ^ b)
}

/// `$body*HH`: frames a sentence the gate builds itself.
pub fn sentence(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body.as_bytes()))
}

/// What the gate knows about the position, merged from RMC and GGA.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Fix {
    pub valid: bool,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub speed_knots: Option<f64>,
    pub course: Option<f64>,
    /// `hhmmss.ss` UTC as sent by the receiver.
    pub time: Option<String>,
    /// `ddmmyy` as sent by the receiver.
    pub date: Option<String>,
    pub satellites: Option<u32>,
    pub hdop: Option<f64>,
    pub altitude: Option<f64>,
}

impl Fix {
    /// Applies a checksum-valid sentence; other sentence types leave it unchanged.
    pub fn apply(&mut self, line: &[u8]) {
        let Ok(text) = std::str::from_utf8(line) else {
            return;
        };
        let fields: Vec<&str> = text[1..text.len() - 3].split(',').collect();
        match fields[0].get(2..) {
            Some("RMC") => self.apply_rmc(&fields),
            Some("GGA") => self.apply_gga(&fields),
            _ => {}
        }
    }

    fn apply_rmc(&mut self, f: &[&str]) {
        if f.len() < 10 {
            return;
        }
        self.valid = f[2] == "A";
        self.time = non_empty(f[1]);
        self.latitude = coordinate(f[3], f[4]);
        self.longitude = coordinate(f[5], f[6]);
        self.speed_knots = f[7].parse().ok();
        self.course = f[8].parse().ok();
        self.date = non_empty(f[9]);
    }

    fn apply_gga(&mut self, f: &[&str]) {
        if f.len() < 10 {
            return;
        }
        self.time = non_empty(f[1]);
        self.latitude = coordinate(f[2], f[3]);
        self.longitude = coordinate(f[4], f[5]);
        self.valid = f[6].parse::<u8>().is_ok_and(|quality| quality > 0);
        self.satellites = f[7].parse().ok();
        self.hdop = f[8].parse().ok();
        self.altitude = f[9].parse().ok();
    }
}

fn non_empty(field: &str) -> Option<String> {
    (!field.is_empty()).then(|| field.to_string())
}

/// `ddmm.mmmm` / `dddmm.mmmm` plus hemisphere into signed decimal degrees.
fn coordinate(value: &str, hemisphere: &str) -> Option<f64> {
    let dot = value.find('.').unwrap_or(value.len());
    if dot < 3 {
        return None;
    }
    let degrees: f64 = value[..dot - 2].parse().ok()?;
    let minutes: f64 = value[dot - 2..].parse().ok()?;
    let magnitude = degrees + minutes / 60.0;
    match hemisphere {
        "N" | "E" => Some(magnitude),
        "S" | "W" => Some(-magnitude),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RMC: &[u8] = b"$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A";
    const GGA: &[u8] = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";

    #[test]
    fn framer_splits_crlf_lines_across_chunks() {
        let mut framer = LineFramer::default();
        assert!(framer.push(b"$GPA*00\r\n$GP").len() == 1);
        let lines = framer.push(b"B*00\r\n\r\n");
        assert_eq!(lines, vec![Bytes::from_static(b"$GPB*00")]);
    }

    #[test]
    fn framer_drops_overlong_line_and_recovers() {
        let mut framer = LineFramer::default();
        let junk = vec![b'x'; MAX_LINE + 10];
        assert!(framer.push(&junk).is_empty());
        assert_eq!(framer.push(b"\nok\n"), vec![Bytes::from_static(b"ok")]);
    }

    #[test]
    fn checksum_accepts_good_and_rejects_bad() {
        assert!(is_valid(RMC));
        assert!(is_valid(GGA));
        assert!(!is_valid(b"$GPRMC,123519,A*00"));
        assert!(!is_valid(b"GPRMC*6A"));
        assert!(!is_valid(b"$*"));
        assert!(!is_valid(b""));
    }

    #[test]
    fn ais_sentences_are_not_passed_on_even_with_a_good_checksum() {
        let body = b"AIVDM,1,1,,A,15M67FC000G?ufbE`FepT@3n00Sa,0";
        let checksum = body.iter().fold(0u8, |acc, b| acc ^ b);
        let ais = format!("!{}*{checksum:02X}", std::str::from_utf8(body).unwrap());
        let same_as_nmea = format!("${}*{checksum:02X}", std::str::from_utf8(body).unwrap());
        assert!(is_valid(same_as_nmea.as_bytes()));
        assert!(!is_valid(ais.as_bytes()));
    }

    #[test]
    fn rmc_and_gga_merge_into_fix() {
        let mut fix = Fix::default();
        fix.apply(RMC);
        fix.apply(GGA);
        assert!(fix.valid);
        assert!((fix.latitude.unwrap() - 48.1173).abs() < 1e-4);
        assert!((fix.longitude.unwrap() - 11.516_666).abs() < 1e-4);
        assert_eq!(fix.speed_knots, Some(22.4));
        assert_eq!(fix.course, Some(84.4));
        assert_eq!(fix.date.as_deref(), Some("230394"));
        assert_eq!(fix.satellites, Some(8));
        assert_eq!(fix.altitude, Some(545.4));
    }

    #[test]
    fn southern_western_hemispheres_are_negative() {
        assert!((coordinate("3351.000", "S").unwrap() + 33.85).abs() < 1e-9);
        assert!((coordinate("15112.000", "W").unwrap() + 151.2).abs() < 1e-9);
        assert_eq!(coordinate("", ""), None);
    }

    #[test]
    fn void_rmc_marks_fix_invalid() {
        let mut fix = Fix::default();
        fix.apply(b"$GPRMC,,V,,,,,,,,,,N*53");
        assert!(!fix.valid);
        assert_eq!(fix.latitude, None);
    }
}
