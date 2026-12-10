//! The hub is the one writer of gate status: it validates every incoming line,
//! fans valid sentences out to the outputs and publishes snapshots.

use crate::config::OutputConfig;
use crate::nmea::{self, Fix};
use bytes::Bytes;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, watch};

const RECENT_LINES: usize = 50;
const PUBLISH_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkState {
    Starting,
    Up { detail: String },
    Down { error: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct OutputStatus {
    pub config: OutputConfig,
    pub link: LinkState,
    pub clients: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// Green tray icon: a valid sentence arrived within the timeout.
    pub receiving: bool,
    pub last_sentence_age_ms: Option<u64>,
    pub sentences: u64,
    pub invalid_lines: u64,
    pub input: LinkState,
    pub outputs: Vec<OutputStatus>,
    pub fix: Fix,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub status: Status,
    /// Latest lines as received, valid or not, oldest first.
    pub recent: Vec<String>,
}

impl Snapshot {
    pub fn empty() -> Self {
        HubState::new(&[]).snapshot(Instant::now(), Duration::ZERO)
    }
}

pub enum Event {
    Input(LinkState),
    Output {
        index: usize,
        link: LinkState,
        clients: usize,
    },
}

/// Lets input and output tasks report their link state to the hub.
#[derive(Clone)]
pub struct Reporter(mpsc::UnboundedSender<Event>);

impl Reporter {
    pub fn input(&self, link: LinkState) {
        let _ = self.0.send(Event::Input(link));
    }

    pub fn output(&self, index: usize, link: LinkState, clients: usize) {
        let _ = self.0.send(Event::Output {
            index,
            link,
            clients,
        });
    }
}

pub fn reporter() -> (Reporter, mpsc::UnboundedReceiver<Event>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (Reporter(tx), rx)
}

struct HubState {
    last_valid: Option<Instant>,
    sentences: u64,
    invalid_lines: u64,
    input: LinkState,
    outputs: Vec<OutputStatus>,
    fix: Fix,
    recent: VecDeque<String>,
}

impl HubState {
    fn new(outputs: &[OutputConfig]) -> Self {
        let outputs = outputs
            .iter()
            .map(|config| OutputStatus {
                config: config.clone(),
                link: LinkState::Starting,
                clients: 0,
            })
            .collect();
        Self {
            last_valid: None,
            sentences: 0,
            invalid_lines: 0,
            input: LinkState::Starting,
            outputs,
            fix: Fix::default(),
            recent: VecDeque::with_capacity(RECENT_LINES),
        }
    }

    /// Returns whether the line is a valid sentence that outputs should get.
    fn ingest(&mut self, line: &[u8], now: Instant) -> bool {
        if self.recent.len() == RECENT_LINES {
            self.recent.pop_front();
        }
        self.recent
            .push_back(String::from_utf8_lossy(line).into_owned());
        if !nmea::is_valid(line) {
            self.invalid_lines += 1;
            return false;
        }
        self.sentences += 1;
        self.last_valid = Some(now);
        self.fix.apply(line);
        true
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Input(link) => self.input = link,
            Event::Output {
                index,
                link,
                clients,
            } => {
                if let Some(output) = self.outputs.get_mut(index) {
                    output.link = link;
                    output.clients = clients;
                }
            }
        }
    }

    fn snapshot(&self, now: Instant, timeout: Duration) -> Snapshot {
        let age = self.last_valid.map(|at| now.duration_since(at));
        Snapshot {
            status: Status {
                receiving: age.is_some_and(|age| age <= timeout),
                last_sentence_age_ms: age.map(|age| age.as_millis() as u64),
                sentences: self.sentences,
                invalid_lines: self.invalid_lines,
                input: self.input.clone(),
                outputs: self.outputs.clone(),
                fix: self.fix.clone(),
            },
            recent: self.recent.iter().cloned().collect(),
        }
    }
}

pub struct Hub {
    pub outputs: Vec<OutputConfig>,
    pub timeout: Duration,
    pub lines: mpsc::Receiver<Bytes>,
    pub events: mpsc::UnboundedReceiver<Event>,
    pub fan_out: broadcast::Sender<Bytes>,
    pub snapshots: Arc<watch::Sender<Snapshot>>,
}

impl Hub {
    /// Runs until cancelled from outside.
    pub async fn run(mut self) {
        let mut state = HubState::new(&self.outputs);
        let mut tick = tokio::time::interval(PUBLISH_EVERY);
        loop {
            tokio::select! {
                Some(line) = self.lines.recv() => {
                    if state.ingest(&line, Instant::now()) {
                        let _ = self.fan_out.send(line);
                    }
                }
                Some(event) = self.events.recv() => state.on_event(event),
                _ = tick.tick() => {
                    self.snapshots.send_replace(state.snapshot(Instant::now(), self.timeout));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GGA: &[u8] = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";
    const TIMEOUT: Duration = Duration::from_secs(5);

    #[test]
    fn receiving_only_within_timeout_of_last_valid_sentence() {
        let mut state = HubState::new(&[]);
        let start = Instant::now();
        assert!(!state.snapshot(start, TIMEOUT).status.receiving);

        assert!(state.ingest(GGA, start));
        let status = state.snapshot(start + TIMEOUT, TIMEOUT).status;
        assert!(status.receiving);
        assert_eq!(status.fix.satellites, Some(8));
        assert!(
            !state
                .snapshot(start + TIMEOUT * 2, TIMEOUT)
                .status
                .receiving
        );
    }

    #[test]
    fn garbage_counts_as_invalid_and_does_not_refresh() {
        let mut state = HubState::new(&[]);
        assert!(!state.ingest(b"$GPGGA,broken*00", Instant::now()));
        let snapshot = state.snapshot(Instant::now(), TIMEOUT);
        assert!(!snapshot.status.receiving);
        assert_eq!(snapshot.status.invalid_lines, 1);
        assert_eq!(snapshot.recent, vec!["$GPGGA,broken*00".to_string()]);
    }

    #[test]
    fn recent_keeps_only_last_lines() {
        let mut state = HubState::new(&[]);
        for i in 0..RECENT_LINES + 5 {
            state.ingest(i.to_string().as_bytes(), Instant::now());
        }
        let recent = state.snapshot(Instant::now(), TIMEOUT).recent;
        assert_eq!(recent.len(), RECENT_LINES);
        assert_eq!(recent[0], "5");
    }

    #[test]
    fn output_event_updates_its_slot_only() {
        let config = OutputConfig::File {
            path: "x.nmea".into(),
        };
        let mut state = HubState::new(&[config.clone(), config]);
        let up = LinkState::Up {
            detail: "ok".into(),
        };
        state.on_event(Event::Output {
            index: 1,
            link: up.clone(),
            clients: 3,
        });
        state.on_event(Event::Output {
            index: 9,
            link: up.clone(),
            clients: 1,
        });
        let outputs = state.snapshot(Instant::now(), TIMEOUT).status.outputs;
        assert_eq!(outputs[0].link, LinkState::Starting);
        assert_eq!((outputs[1].link.clone(), outputs[1].clients), (up, 3));
    }
}
