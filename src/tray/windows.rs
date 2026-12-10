//! Win32 notification-area icon. Needs a message pump on the thread that created it,
//! so it runs on the main thread while tokio works on its own threads.

use super::{ICON_SIZE, Summary, dot_rgba, open_settings};
use crate::hub::Snapshot;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

const POLL_EVERY: Duration = Duration::from_millis(50);
/// Windows truncates notification tooltips at 127 characters.
const TOOLTIP_MAX: usize = 127;

struct Widgets {
    tray: TrayIcon,
    headline: MenuItem,
    detail: MenuItem,
    settings: MenuItem,
    quit: MenuItem,
}

/// Blocks until shutdown. Without a tray the gate keeps running headless.
pub fn run(
    runtime: &Runtime,
    snapshots: watch::Receiver<Snapshot>,
    settings_url: String,
    shutdown: CancellationToken,
) {
    let widgets = match build() {
        Ok(widgets) => widgets,
        Err(e) => {
            log::warn!("no tray icon: {e}");
            return runtime.block_on(shutdown.cancelled());
        }
    };
    let mut shown: Option<Summary> = None;
    while !shutdown.is_cancelled() {
        pump_messages();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *widgets.quit.id() {
                shutdown.cancel();
            } else if event.id == *widgets.settings.id() {
                open_settings(&settings_url);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                open_settings(&settings_url);
            }
        }
        let summary = Summary::of(&snapshots.borrow().status);
        if shown.as_ref() != Some(&summary) {
            show(&widgets, &summary);
            shown = Some(summary);
        }
        std::thread::sleep(POLL_EVERY);
    }
}

fn build() -> Result<Widgets, String> {
    let headline = MenuItem::new("", false, None);
    let detail = MenuItem::new("", false, None);
    let settings = MenuItem::new("Open settings", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    let separator = PredefinedMenuItem::separator();
    menu.append_items(&[&headline, &detail, &separator, &settings, &quit])
        .map_err(|e| e.to_string())?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon(false))
        .build()
        .map_err(|e| e.to_string())?;
    Ok(Widgets {
        tray,
        headline,
        detail,
        settings,
        quit,
    })
}

fn show(widgets: &Widgets, summary: &Summary) {
    let _ = widgets.tray.set_icon(Some(icon(summary.receiving)));
    let tooltip: String = format!("{}\n{}", summary.headline, summary.detail)
        .chars()
        .take(TOOLTIP_MAX)
        .collect();
    let _ = widgets.tray.set_tooltip(Some(tooltip));
    widgets.headline.set_text(&summary.headline);
    widgets.detail.set_text(&summary.detail);
}

fn icon(receiving: bool) -> Icon {
    Icon::from_rgba(dot_rgba(receiving), ICON_SIZE, ICON_SIZE).expect("icon size matches pixels")
}

fn pump_messages() {
    // SAFETY: plain Win32 message loop on the thread that owns the tray window.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
