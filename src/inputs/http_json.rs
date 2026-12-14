//! Polled JSON navigation data (FOS Bridge and the like) turned into NMEA.

use super::Lines;
use crate::config::HttpJsonSource;
use crate::hub::Reporter;
use crate::nmea;
use crate::utc::Utc;
use bytes::Bytes;
use serde_json::Value;
use std::time::Duration;
use tokio::time::MissedTickBehavior;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MIN_INTERVAL: Duration = Duration::from_millis(50);

/// Polls the source's URL every interval; returns on the first failure, with the reason.
pub async fn poll(source: &HttpJsonSource, lines: &Lines, report: &Reporter) -> Result<(), String> {
    let url = &source.url;
    let client = client(url, source.accept_invalid_certs)?;
    let interval = Duration::from_millis(source.interval_ms);
    let mut tick = tokio::time::interval(interval.max(MIN_INTERVAL));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut up = false;
    loop {
        tick.tick().await;
        let answer = fetch(&client, url).await?;
        let batch = sentences(&answer, source, Utc::now())?;
        if !up {
            super::report_up(report, format!("polling {url}"));
            up = true;
        }
        super::forward(batch.into_iter().map(Bytes::from).collect(), lines).await;
    }
}

fn client(url: &str, accept_invalid_certs: bool) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .tls_danger_accept_invalid_certs(accept_invalid_certs);
    if is_plain_http(url) {
        // No TLS, so no certificates: without this, a system with no CA store
        // (a minimal Linux, a build chroot) could not even build the client.
        builder = builder.tls_certs_only([]);
    }
    builder.build().map_err(|e| {
        let text = chain(&e);
        if text.contains("No CA certificates") {
            format!(
                "{text}; install the system CA certificates (ca-certificates), \
                 or allow a self-signed certificate for a device on your own network"
            )
        } else {
            text
        }
    })
}

fn is_plain_http(url: &str) -> bool {
    url.get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<Value, String> {
    let fail = |e: reqwest::Error| format!("{url}: {}", chain(&e.without_url()));
    let response = client.get(url).send().await.map_err(fail)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{url}: HTTP {status}"));
    }
    let body = response.bytes().await.map_err(fail)?;
    serde_json::from_slice(&body).map_err(|e| format!("{url}: not JSON: {e}"))
}

/// The error and its causes; reqwest keeps the useful part (TLS, DNS) in the causes.
fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
}

/// RMC, plus HDT when a heading is found. Fails without a valid position.
pub fn sentences(answer: &Value, source: &HttpJsonSource, at: Utc) -> Result<Vec<String>, String> {
    let latitude = number(answer, &source.latitude)
        .filter(|lat| (-90.0..=90.0).contains(lat))
        .ok_or_else(|| format!("no latitude at {}", source.latitude))?;
    let longitude = number(answer, &source.longitude)
        .filter(|lon| (-180.0..=180.0).contains(lon))
        .ok_or_else(|| format!("no longitude at {}", source.longitude))?;
    let optional = |path: &Option<String>| path.as_deref().and_then(|path| number(answer, path));
    let field = |value: Option<f64>, digits: usize| {
        value.map_or(String::new(), |v| format!("{v:.digits$}"))
    };
    let rmc = format!(
        "GPRMC,{:02}{:02}{:02}.{:02},A,{},{},{},{},{:02}{:02}{:02},,,A",
        at.hour,
        at.minute,
        at.second,
        at.millis / 10,
        degrees_minutes(latitude, 2, ['N', 'S']),
        degrees_minutes(longitude, 3, ['E', 'W']),
        field(optional(&source.speed_knots), 2),
        field(optional(&source.course), 1),
        at.day,
        at.month,
        at.year % 100,
    );
    let mut out = vec![nmea::sentence(&rmc)];
    if let Some(heading) = optional(&source.heading) {
        out.push(nmea::sentence(&format!("HEHDT,{heading:.1},T")));
    }
    Ok(out)
}

/// A finite number, or a string holding one, at `path`.
fn number(answer: &Value, path: &str) -> Option<f64> {
    let value = answer.pointer(path)?;
    let number = match value {
        Value::String(text) => text.trim().parse().ok(),
        other => other.as_f64(),
    };
    number.filter(|n: &f64| n.is_finite())
}

/// `ddmm.mmmmm,N`: counted in 1e-5 minutes so rounding carries into the degrees.
fn degrees_minutes(value: f64, degree_digits: usize, hemispheres: [char; 2]) -> String {
    let units = (value.abs() * 60.0 * 100_000.0).round() as u64;
    let (degrees, minutes) = (units / 6_000_000, units % 6_000_000);
    let hemisphere = hemispheres[usize::from(value < 0.0)];
    format!(
        "{degrees:0degree_digits$}{:02}.{:05},{hemisphere}",
        minutes / 100_000,
        minutes % 100_000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_http_goes_without_certificates() {
        assert!(is_plain_http("http://10.0.0.5/nav"));
        assert!(is_plain_http("HTTP://10.0.0.5/nav"));
        assert!(!is_plain_http("https://10.0.0.5/nav"));
        assert!(!is_plain_http("htt"));
    }
    use crate::nmea::{self, Fix};
    use serde_json::json;

    /// The pointers the settings page proposes for FOS Bridge.
    fn fos_source() -> HttpJsonSource {
        HttpJsonSource {
            url: String::new(),
            interval_ms: 1000,
            accept_invalid_certs: true,
            latitude: "/lat/value".into(),
            longitude: "/lon/value".into(),
            speed_knots: Some("/sog/value".into()),
            course: Some("/cog/value".into()),
            heading: Some("/hdg/value".into()),
        }
    }
    const AT: u64 = 1_796_819_719_123; // 2026-12-09T12:35:19.123Z

    /// Shaped like the FOS Bridge 5.03 answer Maptorium reads.
    fn fos(lat: f64, lon: f64) -> Value {
        json!({
            "lat": { "status": "ok", "value": lat }, "lon": { "status": "ok", "value": lon },
            "sog": { "status": "ok", "value": 12.3 }, "cog": { "status": "ok", "value": 84.4 },
            "hdg": { "correction": 0, "offset": 0, "status": "ok", "value": 86.1 },
            "productName": "FOS Bridge", "time": 0
        })
    }

    fn fix_of(sentences: &[String]) -> Fix {
        let mut fix = Fix::default();
        for sentence in sentences {
            assert!(nmea::is_valid(sentence.as_bytes()), "{sentence}");
            fix.apply(sentence.as_bytes());
        }
        fix
    }

    #[test]
    fn fos_answer_becomes_rmc_and_hdt_that_the_gate_reads_back() {
        let out = sentences(
            &fos(40.258331, 121.390708),
            &fos_source(),
            Utc::from_unix_millis(AT),
        )
        .unwrap();
        assert_eq!(out.len(), 2);
        assert!(out[0].starts_with("$GPRMC,123519.12,A,"), "{}", out[0]);
        assert!(out[1].starts_with("$HEHDT,86.1,T*"), "{}", out[1]);
        let fix = fix_of(&out);
        assert!(fix.valid);
        assert!((fix.latitude.unwrap() - 40.258331).abs() < 1e-6);
        assert!((fix.longitude.unwrap() - 121.390708).abs() < 1e-6);
        assert_eq!((fix.speed_knots, fix.course), (Some(12.3), Some(84.4)));
        assert_eq!(fix.date.as_deref(), Some("091226"));
    }

    #[test]
    fn southern_and_western_positions_keep_their_sign() {
        let out = sentences(
            &fos(-33.8568, -70.25),
            &fos_source(),
            Utc::from_unix_millis(AT),
        )
        .unwrap();
        let fix = fix_of(&out);
        assert!((fix.latitude.unwrap() + 33.8568).abs() < 1e-6);
        assert!((fix.longitude.unwrap() + 70.25).abs() < 1e-6);
    }

    #[test]
    fn minutes_that_round_up_carry_into_the_degrees() {
        let out = sentences(
            &fos(10.9999999999, 20.0),
            &fos_source(),
            Utc::from_unix_millis(AT),
        )
        .unwrap();
        assert!(out[0].contains(",1100.00000,N,"), "{}", out[0]);
    }

    #[test]
    fn missing_optional_values_leave_fields_empty_and_skip_hdt() {
        let answer =
            json!({ "lat": { "value": 1.5 }, "lon": { "value": "2.5" }, "hdg": { "value": null } });
        let out = sentences(&answer, &fos_source(), Utc::from_unix_millis(AT)).unwrap();
        assert_eq!(out.len(), 1);
        let fix = fix_of(&out);
        assert_eq!((fix.latitude, fix.longitude), (Some(1.5), Some(2.5)));
        assert_eq!((fix.speed_knots, fix.course), (None, None));
    }

    #[test]
    fn no_or_impossible_position_is_an_error() {
        let at = Utc::from_unix_millis(AT);
        let error = sentences(&json!({ "lon": { "value": 2.0 } }), &fos_source(), at).unwrap_err();
        assert!(error.contains("/lat/value"), "{error}");
        assert!(sentences(&fos(91.0, 0.0), &fos_source(), at).is_err());
        assert!(sentences(&fos(0.0, 180.5), &fos_source(), at).is_err());
    }
}
