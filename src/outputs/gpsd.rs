//! gpsd JSON protocol (3.x) for programs that talk to gpsd: OpenCPN, Navit,
//! cgps, chrony, Python `gps`. The pure part turns requests and the fix into
//! replies; the session part runs one client.

use crate::nmea::Fix;
use bytes::Bytes;
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, watch};

/// The one device this server reports; every TPV and SKY names it.
pub const DEVICE: &str = "maptorium-gps-gate";
const MAX_REQUEST: usize = 1024;
const MPS_PER_KNOT: f64 = 1852.0 / 3600.0;

/// What a client asked to receive with `?WATCH`.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Watch {
    pub enable: bool,
    pub json: bool,
    pub nmea: bool,
}

impl Watch {
    fn apply(&mut self, args: &Map<String, Value>) {
        let flag = |key: &str| args.get(key).and_then(Value::as_bool);
        self.enable = flag("enable").unwrap_or(true);
        if let Some(json) = flag("json") {
            self.json = json;
        }
        if let Some(nmea) = flag("nmea") {
            self.nmea = nmea;
        }
        // NMEA is text already, so raw mode is the same stream.
        if args
            .get("raw")
            .and_then(Value::as_u64)
            .is_some_and(|raw| raw > 0)
        {
            self.nmea = true;
        }
        if self.enable && !self.json && !self.nmea {
            self.json = true;
        }
    }

    fn reply(&self) -> Value {
        json!({
            "class": "WATCH", "enable": self.enable, "json": self.json, "nmea": self.nmea,
            "raw": 0, "scaled": false, "timing": false, "split24": false, "pps": false,
        })
    }
}

/// Splits the client's bytes into requests ended by `;` or a newline.
#[derive(Default)]
pub struct Requests {
    buf: Vec<u8>,
}

impl Requests {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut requests = Vec::new();
        for &byte in chunk {
            if byte == b';' || byte == b'\n' {
                let text = String::from_utf8_lossy(&self.buf).trim().to_string();
                self.buf.clear();
                if !text.is_empty() {
                    requests.push(text);
                }
            } else if self.buf.len() < MAX_REQUEST {
                self.buf.push(byte);
            }
        }
        requests
    }
}

/// Replies to one request; `now` is the current UTC time in gpsd format.
pub fn respond(request: &str, watch: &mut Watch, fix: &Fix, now: &str) -> Vec<Value> {
    let (command, args) = match request.split_once('=') {
        Some((command, args)) => (command, args),
        None => (request, "{}"),
    };
    match command {
        "?WATCH" => watch_request(args, watch, now),
        "?POLL" => vec![json!({
            "class": "POLL", "time": now, "active": 1,
            "tpv": [tpv(fix)], "sky": sky(fix).into_iter().collect::<Vec<_>>(),
        })],
        "?VERSION" => vec![version()],
        "?DEVICES" => vec![devices(now)],
        "?DEVICE" => vec![device(now)],
        _ => vec![error(&format!("Unrecognized request '{request}'"))],
    }
}

fn watch_request(args: &str, watch: &mut Watch, now: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(args) {
        Ok(Value::Object(args)) => {
            watch.apply(&args);
            vec![devices(now), watch.reply()]
        }
        _ => vec![error(&format!("Invalid WATCH: {args}"))],
    }
}

pub fn version() -> Value {
    json!({
        "class": "VERSION", "release": "3.25",
        "rev": concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION")),
        "proto_major": 3, "proto_minor": 15,
    })
}

fn device(now: &str) -> Value {
    json!({
        "class": "DEVICE", "path": DEVICE, "driver": "NMEA0183",
        "activated": now, "flags": 1, "native": 0,
    })
}

fn devices(now: &str) -> Value {
    json!({ "class": "DEVICES", "devices": [device(now)] })
}

fn error(message: &str) -> Value {
    json!({ "class": "ERROR", "message": message })
}

/// 1 no fix, 2 position only, 3 with altitude (GGA does not say more).
fn mode(fix: &Fix) -> u8 {
    match (fix.valid, fix.altitude) {
        (false, _) => 1,
        (true, None) => 2,
        (true, Some(_)) => 3,
    }
}

/// Time, position and motion. Fields the receiver did not send are left out.
pub fn tpv(fix: &Fix) -> Value {
    let mode = mode(fix);
    let mut tpv = Map::new();
    tpv.insert("class".into(), "TPV".into());
    tpv.insert("device".into(), DEVICE.into());
    tpv.insert("mode".into(), mode.into());
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            tpv.insert(key.into(), value);
        }
    };
    put("time", fix_time(fix).map(Value::from));
    if mode >= 2 {
        put("lat", fix.latitude.map(Value::from));
        put("lon", fix.longitude.map(Value::from));
        put("track", fix.course.map(Value::from));
        put(
            "speed",
            fix.speed_knots.map(|knots| (knots * MPS_PER_KNOT).into()),
        );
    }
    if mode == 3 {
        // GGA altitude is above mean sea level; older clients read "alt".
        put("altMSL", fix.altitude.map(Value::from));
        put("alt", fix.altitude.map(Value::from));
    }
    Value::Object(tpv)
}

/// Satellites used and HDOP, when GGA gave them; no per-satellite list.
pub fn sky(fix: &Fix) -> Option<Value> {
    if fix.satellites.is_none() && fix.hdop.is_none() {
        return None;
    }
    let mut sky = json!({ "class": "SKY", "device": DEVICE, "satellites": [] });
    if let Some(used) = fix.satellites {
        sky["uSat"] = used.into();
    }
    if let Some(hdop) = fix.hdop {
        sky["hdop"] = hdop.into();
    }
    Some(sky)
}

/// `ddmmyy` + `hhmmss.ss` into `2026-12-09T12:35:19.000Z`; needs both.
fn fix_time(fix: &Fix) -> Option<String> {
    let (date, time) = (fix.date.as_deref()?, fix.time.as_deref()?);
    let digits = |s: &str| s.len() >= 6 && s[..6].bytes().all(|b| b.is_ascii_digit());
    if !digits(date) || !digits(time) {
        return None;
    }
    let seconds: f64 = time[4..].parse().ok()?;
    Some(format!(
        "20{}-{}-{}T{}:{}:{seconds:06.3}Z",
        &date[4..6],
        &date[2..4],
        &date[..2],
        &time[..2],
        &time[2..4],
    ))
}

/// Serves one client until it disconnects: greeting, requests, then what it watches.
pub async fn session(
    socket: TcpStream,
    lines: broadcast::Receiver<Bytes>,
    fix: watch::Receiver<Fix>,
) {
    if let Err(e) = converse(socket, lines, fix).await {
        log::debug!("gpsd client: {e}");
    }
}

async fn converse(
    socket: TcpStream,
    mut lines: broadcast::Receiver<Bytes>,
    mut fix: watch::Receiver<Fix>,
) -> std::io::Result<()> {
    let (mut reader, mut writer) = socket.into_split();
    let mut watch = Watch::default();
    let mut requests = Requests::default();
    let mut chunk = [0u8; 512];
    let mut sky_sent = None;
    send(&mut writer, &version()).await?;
    loop {
        tokio::select! {
            read = reader.read(&mut chunk) => {
                let read = read?;
                if read == 0 {
                    return Ok(());
                }
                for request in requests.push(&chunk[..read]) {
                    let current = fix.borrow().clone();
                    for reply in respond(&request, &mut watch, &current, &now()) {
                        send(&mut writer, &reply).await?;
                    }
                }
            }
            line = super::next_line(&mut lines), if watch.enable && watch.nmea => {
                writer.write_all(&line).await?;
            }
            Ok(()) = fix.changed(), if watch.enable && watch.json => {
                let current = fix.borrow_and_update().clone();
                send(&mut writer, &tpv(&current)).await?;
                let sky = sky(&current);
                if sky != sky_sent {
                    if let Some(sky) = &sky {
                        send(&mut writer, sky).await?;
                    }
                    sky_sent = sky;
                }
            }
        }
    }
}

/// gpsd ends every JSON object with CRLF.
async fn send(writer: &mut (impl AsyncWrite + Unpin), object: &Value) -> std::io::Result<()> {
    writer.write_all(format!("{object}\r\n").as_bytes()).await
}

/// Current UTC time in gpsd format, from the system clock.
pub fn now() -> String {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format_utc(since_epoch.as_millis() as u64)
}

/// Milliseconds since 1970 into `YYYY-MM-DDThh:mm:ss.sssZ` (civil-from-days).
fn format_utc(millis: u64) -> String {
    let (days, ms_of_day) = (millis / 86_400_000, millis % 86_400_000);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let secs = ms_of_day / 1000;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        ms_of_day % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-09T12:35:20.000Z";

    fn fix() -> Fix {
        let mut fix = Fix::default();
        fix.apply(b"$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,091226,003.1,W*6B");
        fix.apply(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47");
        fix
    }

    #[test]
    fn requests_split_on_semicolon_and_newline_across_chunks() {
        let mut requests = Requests::default();
        assert!(requests.push(b"?WATCH={\"enable\":tr").is_empty());
        assert_eq!(
            requests.push(b"ue};?POLL;\n?VERSION\n"),
            vec!["?WATCH={\"enable\":true}", "?POLL", "?VERSION"]
        );
    }

    #[test]
    fn watch_json_answers_devices_then_watch_and_turns_json_on() {
        let mut watch = Watch::default();
        let replies = respond(
            r#"?WATCH={"enable":true,"json":true}"#,
            &mut watch,
            &fix(),
            NOW,
        );
        assert_eq!(replies[0]["class"], "DEVICES");
        assert_eq!(replies[0]["devices"][0]["path"], DEVICE);
        assert_eq!(replies[1]["class"], "WATCH");
        assert_eq!(
            watch,
            Watch {
                enable: true,
                json: true,
                nmea: false
            }
        );
    }

    #[test]
    fn watch_nmea_or_raw_selects_raw_sentences_and_disable_stops() {
        let mut watch = Watch::default();
        respond(
            r#"?WATCH={"enable":true,"nmea":true}"#,
            &mut watch,
            &fix(),
            NOW,
        );
        assert_eq!(
            watch,
            Watch {
                enable: true,
                json: false,
                nmea: true
            }
        );

        let mut watch = Watch::default();
        respond(r#"?WATCH={"raw":1}"#, &mut watch, &fix(), NOW);
        assert!(watch.nmea);

        respond(r#"?WATCH={"enable":false}"#, &mut watch, &fix(), NOW);
        assert!(!watch.enable);
    }

    #[test]
    fn bare_watch_enables_json() {
        let mut watch = Watch::default();
        respond("?WATCH", &mut watch, &fix(), NOW);
        assert_eq!(
            watch,
            Watch {
                enable: true,
                json: true,
                nmea: false
            }
        );
    }

    #[test]
    fn poll_carries_current_tpv_and_sky() {
        let replies = respond("?POLL", &mut Watch::default(), &fix(), NOW);
        assert_eq!(replies[0]["class"], "POLL");
        assert_eq!(replies[0]["time"], NOW);
        assert_eq!(replies[0]["tpv"][0]["lat"], 48.1173);
        assert_eq!(replies[0]["sky"][0]["uSat"], 8);
    }

    #[test]
    fn unknown_or_malformed_requests_get_an_error() {
        let mut watch = Watch::default();
        assert_eq!(
            respond("?FOO", &mut watch, &fix(), NOW)[0]["class"],
            "ERROR"
        );
        assert_eq!(
            respond("?WATCH={bad", &mut watch, &fix(), NOW)[0]["class"],
            "ERROR"
        );
        assert_eq!(watch, Watch::default());
    }

    #[test]
    fn tpv_converts_units_and_formats_time() {
        let tpv = tpv(&fix());
        assert_eq!(tpv["mode"], 3);
        assert_eq!(tpv["time"], "2026-12-09T12:35:19.000Z");
        assert_eq!(tpv["lon"], 11.516666666666667);
        assert_eq!(tpv["track"], 84.4);
        assert!((tpv["speed"].as_f64().unwrap() - 11.5235).abs() < 1e-3);
        assert_eq!(tpv["altMSL"], 545.4);
    }

    #[test]
    fn tpv_without_fix_has_mode_one_and_no_position() {
        let mut fix = fix();
        fix.valid = false;
        let tpv = tpv(&fix);
        assert_eq!(tpv["mode"], 1);
        assert!(tpv.get("lat").is_none() && tpv.get("alt").is_none());
        assert_eq!(tpv["time"], "2026-12-09T12:35:19.000Z");
    }

    #[test]
    fn no_sky_before_gga() {
        assert_eq!(sky(&Fix::default()), None);
    }

    #[test]
    fn utc_formatting_matches_known_instants() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(format_utc(1_796_819_719_123), "2026-12-09T12:35:19.123Z");
    }
}
