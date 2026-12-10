//! Owns the running pipeline (hub, input, outputs) and the config file.
//! A new config is saved first, then the whole pipeline restarts on it.

use crate::config::{self, Config};
use crate::hub::{self, Hub, Snapshot};
use crate::{inputs, outputs};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

const LINE_QUEUE: usize = 1024;

pub struct SetConfig {
    pub config: Config,
    pub reply: oneshot::Sender<Result<(), String>>,
}

pub struct Engine {
    pub path: PathBuf,
    pub config: watch::Sender<Config>,
    pub snapshots: Arc<watch::Sender<Snapshot>>,
}

impl Engine {
    pub async fn run(self, mut commands: mpsc::Receiver<SetConfig>, shutdown: CancellationToken) {
        let mut pipeline = Pipeline::start(&self.config.borrow(), &self.snapshots);
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                Some(command) = commands.recv() => {
                    let result = self.save(&command.config);
                    if result.is_ok() {
                        pipeline.stop().await;
                        pipeline = Pipeline::start(&command.config, &self.snapshots);
                        self.config.send_replace(command.config);
                    }
                    let _ = command.reply.send(result);
                }
            }
        }
        pipeline.stop().await;
    }

    fn save(&self, config: &Config) -> Result<(), String> {
        config::save(&self.path, config)?;
        log::info!("config saved to {}", self.path.display());
        Ok(())
    }
}

struct Pipeline {
    cancel: CancellationToken,
    tasks: TaskTracker,
}

impl Pipeline {
    fn start(config: &Config, snapshots: &Arc<watch::Sender<Snapshot>>) -> Self {
        let pipeline = Self {
            cancel: CancellationToken::new(),
            tasks: TaskTracker::new(),
        };
        let (lines_tx, lines) = mpsc::channel(LINE_QUEUE);
        let (fan_out, _) = broadcast::channel(LINE_QUEUE);
        let (report, events) = hub::reporter();

        for (index, output) in config.outputs.iter().enumerate() {
            pipeline.spawn(outputs::run(
                index,
                output.clone(),
                fan_out.clone(),
                report.clone(),
            ));
        }
        pipeline.spawn(inputs::run(config.input.clone(), lines_tx, report));
        let hub = Hub {
            outputs: config.outputs.clone(),
            timeout: Duration::from_secs(config.no_data_timeout_secs),
            lines,
            events,
            fan_out,
            snapshots: snapshots.clone(),
        };
        pipeline.spawn(hub.run());
        pipeline
    }

    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.tasks
            .spawn(self.cancel.clone().run_until_cancelled_owned(task));
    }

    /// Returns once every task has dropped its ports and sockets.
    async fn stop(self) {
        self.cancel.cancel();
        self.tasks.close();
        self.tasks.wait().await;
    }
}
