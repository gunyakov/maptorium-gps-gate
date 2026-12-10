//! StatusNotifierItem over D-Bus (KDE, XFCE, GNOME with AppIndicator); no GTK needed.

use super::{ICON_SIZE, Summary, dot_rgba, open_settings};
use crate::hub::Snapshot;
use ksni::TrayMethods;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

struct GateTray {
    summary: Summary,
    settings_url: String,
    shutdown: CancellationToken,
}

impl ksni::Tray for GateTray {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn title(&self) -> String {
        "Maptorium GPS Gate".into()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        open_settings(&self.settings_url);
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let mut data = dot_rgba(self.summary.receiving);
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1); // RGBA -> ARGB
        }
        vec![ksni::Icon {
            width: ICON_SIZE as i32,
            height: ICON_SIZE as i32,
            data,
        }]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.summary.headline.clone(),
            description: self.summary.detail.clone(),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let label = |text: &str| StandardItem {
            label: text.into(),
            enabled: false,
            ..Default::default()
        };
        vec![
            label(&self.summary.headline).into(),
            label(&self.summary.detail).into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Open settings".into(),
                activate: Box::new(|tray: &mut Self| open_settings(&tray.settings_url)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|tray: &mut Self| tray.shutdown.cancel()),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Blocks until shutdown. Without a tray host the gate keeps running headless.
pub fn run(
    runtime: &Runtime,
    mut snapshots: watch::Receiver<Snapshot>,
    settings_url: String,
    shutdown: CancellationToken,
) {
    runtime.block_on(async move {
        let summary = Summary::of(&snapshots.borrow_and_update().status);
        let tray = GateTray {
            summary: summary.clone(),
            settings_url,
            shutdown: shutdown.clone(),
        };
        let handle = match tray.spawn().await {
            Ok(handle) => handle,
            Err(e) => {
                log::warn!("no tray icon: {e}");
                return shutdown.cancelled().await;
            }
        };
        let mut shown = summary;
        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                Ok(()) = snapshots.changed() => {
                    let summary = Summary::of(&snapshots.borrow_and_update().status);
                    if summary != shown {
                        shown = summary.clone();
                        handle.update(|tray| tray.summary = summary).await;
                    }
                }
            }
        }
        handle.shutdown().await;
    });
}
