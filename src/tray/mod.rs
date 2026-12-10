//! Tray icon: green while NMEA arrives, red otherwise. Its menu opens the
//! settings page in the browser, or quits.

use crate::hub::{LinkState, Status};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::run;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::run;

pub const ICON_SIZE: u32 = 32;
const GREEN: [u8; 3] = [46, 204, 64];
const RED: [u8; 3] = [231, 76, 60];
const OUTLINE: [u8; 3] = [40, 40, 40];

/// What the tray shows. Changes rarely, so the tray only redraws on change.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub receiving: bool,
    pub headline: String,
    pub detail: String,
}

impl Summary {
    pub fn of(status: &Status) -> Self {
        let headline = if status.receiving {
            "Receiving NMEA"
        } else {
            "No NMEA data"
        };
        Self {
            receiving: status.receiving,
            headline: headline.into(),
            detail: detail(status),
        }
    }
}

fn detail(status: &Status) -> String {
    if !status.receiving {
        return match &status.input {
            LinkState::Starting => "input: starting".into(),
            LinkState::Up { detail } => format!("input: {detail}"),
            LinkState::Down { error } => format!("input: {error}"),
        };
    }
    let fix = &status.fix;
    match (fix.valid, fix.latitude, fix.longitude) {
        (true, Some(lat), Some(lon)) => format!("{lat:.5}, {lon:.5}"),
        _ => "no position fix".into(),
    }
}

/// Opens the settings page in the default browser, without waiting for it.
pub fn open_settings(url: &str) {
    #[cfg(windows)]
    let mut command = {
        let mut c = std::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    match command.spawn() {
        // Reaped on its own thread, so no zombie is left behind.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => log::warn!("cannot open {url}: {e}"),
    }
}

/// RGBA pixels of a filled, outlined, anti-aliased dot.
pub fn dot_rgba(receiving: bool) -> Vec<u8> {
    let fill = if receiving { GREEN } else { RED };
    let center = ICON_SIZE as f32 / 2.0;
    let radius = center - 2.0;
    let mut pixels = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let distance = (x as f32 + 0.5 - center).hypot(y as f32 + 0.5 - center);
            let color = if distance < radius - 2.0 {
                fill
            } else {
                OUTLINE
            };
            let alpha = (radius + 0.5 - distance).clamp(0.0, 1.0);
            pixels.extend_from_slice(&color);
            pixels.push((alpha * 255.0) as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::Snapshot;

    fn pixel(rgba: &[u8], x: u32, y: u32) -> &[u8] {
        let at = ((y * ICON_SIZE + x) * 4) as usize;
        &rgba[at..at + 4]
    }

    #[test]
    fn dot_is_green_or_red_in_center_and_transparent_in_corner() {
        let mid = ICON_SIZE / 2;
        assert_eq!(pixel(&dot_rgba(true), mid, mid), [46, 204, 64, 255]);
        assert_eq!(pixel(&dot_rgba(false), mid, mid), [231, 76, 60, 255]);
        assert_eq!(pixel(&dot_rgba(true), 0, 0)[3], 0);
    }

    #[test]
    fn summary_explains_why_there_is_no_data() {
        let mut status = Snapshot::empty().status;
        status.input = LinkState::Down {
            error: "no NMEA on []".into(),
        };
        let summary = Summary::of(&status);
        assert!(!summary.receiving);
        assert_eq!(summary.detail, "input: no NMEA on []");
    }

    #[test]
    fn summary_shows_position_while_receiving() {
        let mut status = Snapshot::empty().status;
        status.receiving = true;
        status.fix.valid = true;
        status.fix.latitude = Some(48.117_3);
        status.fix.longitude = Some(-11.5);
        assert_eq!(Summary::of(&status).detail, "48.11730, -11.50000");
    }
}
