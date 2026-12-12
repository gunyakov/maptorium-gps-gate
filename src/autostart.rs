//! Start the gate when the user logs in: an XDG autostart entry on Linux, a value
//! under HKCU\...\Run on Windows. The Windows installer's "Start with Windows"
//! writes that same value, so the page always shows what the system will do.

use serde::Serialize;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AutostartState {
    pub supported: bool,
    pub enabled: bool,
}

/// Where this user's autostart entry lives, and what it starts.
pub struct Autostart {
    exe: PathBuf,
    #[cfg(target_os = "linux")]
    entry: PathBuf,
    #[cfg(windows)]
    value_name: String,
}

#[cfg(target_os = "linux")]
impl Autostart {
    pub fn for_this_user() -> Option<Self> {
        let dir = dirs::config_dir()?.join("autostart");
        Some(Self::in_dir(&dir, std::env::current_exe().ok()?))
    }

    fn in_dir(dir: &Path, exe: PathBuf) -> Self {
        Self {
            exe,
            entry: dir.join("maptorium-gps-gate.desktop"),
        }
    }

    pub fn enabled(&self) -> bool {
        std::fs::read_to_string(&self.entry)
            .is_ok_and(|text| !text.lines().any(|l| l.trim() == "Hidden=true"))
    }

    pub fn set(&self, enabled: bool) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", self.entry.display());
        if !enabled {
            return match std::fs::remove_file(&self.entry) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(e)),
                _ => Ok(()),
            };
        }
        if let Some(dir) = self.entry.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        std::fs::write(&self.entry, desktop_entry(&self.exe)).map_err(fail)
    }
}

/// The Exec value quoted as the Desktop Entry spec asks, so any path works.
#[cfg(target_os = "linux")]
fn desktop_entry(exe: &Path) -> String {
    let mut quoted = String::from('"');
    for ch in exe.to_string_lossy().chars() {
        if matches!(ch, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    // A backslash is itself escaped once more in a desktop file string value.
    let exec = quoted.replace('\\', "\\\\");
    format!(
        "[Desktop Entry]\nType=Application\nName=Maptorium GPS Gate\n\
         Comment=NMEA splitter for Maptorium\nExec={exec}\nIcon=maptorium-gps-gate\n\
         Terminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

#[cfg(windows)]
mod registry {
    use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn exists(name: &str) -> bool {
        let (key, name) = (wide(RUN_KEY), wide(name));
        let mut size = 0u32;
        // SAFETY: null-terminated strings; a null buffer only asks for the size.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        status == 0
    }

    pub fn write(name: &str, data: &str) -> Result<(), String> {
        let (key, name, data) = (wide(RUN_KEY), wide(name), wide(data));
        // SAFETY: null-terminated strings; the byte count includes the terminator.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        match status {
            0 => Ok(()),
            code => Err(format!("cannot write the Run key (error {code})")),
        }
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let (key, name) = (wide(RUN_KEY), wide(name));
        // SAFETY: null-terminated strings.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        match status {
            0 | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(format!("cannot change the Run key (error {code})")),
        }
    }
}

#[cfg(windows)]
impl Autostart {
    /// The value name the installer uses too (see packaging/windows/*.iss).
    const VALUE_NAME: &str = "Maptorium GPS Gate";

    pub fn for_this_user() -> Option<Self> {
        Some(Self {
            exe: std::env::current_exe().ok()?,
            value_name: Self::VALUE_NAME.into(),
        })
    }

    pub fn enabled(&self) -> bool {
        registry::exists(&self.value_name)
    }

    pub fn set(&self, enabled: bool) -> Result<(), String> {
        if enabled {
            registry::write(&self.value_name, &format!("\"{}\"", self.exe.display()))
        } else {
            registry::delete(&self.value_name)
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
impl Autostart {
    pub fn for_this_user() -> Option<Self> {
        None
    }
    pub fn enabled(&self) -> bool {
        false
    }
    pub fn set(&self, _enabled: bool) -> Result<(), String> {
        Err("autostart is not supported here".into())
    }
}

/// What the page shows; `None` means this system has no autostart to offer.
pub fn state(autostart: Option<&Autostart>) -> AutostartState {
    AutostartState {
        supported: autostart.is_some(),
        enabled: autostart.is_some_and(Autostart::enabled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_entry_is_written_and_removed() {
        let dir = std::env::temp_dir().join(format!("gps-gate-autostart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let autostart = Autostart::in_dir(&dir, PathBuf::from("/opt/my gate/maptorium-gps-gate"));
        assert!(!autostart.enabled());

        autostart.set(true).unwrap();
        assert!(autostart.enabled());
        let text = std::fs::read_to_string(dir.join("maptorium-gps-gate.desktop")).unwrap();
        assert!(
            text.contains("Exec=\"/opt/my gate/maptorium-gps-gate\"\n"),
            "{text}"
        );

        autostart.set(false).unwrap();
        assert!(!autostart.enabled());
        autostart.set(false).unwrap(); // already off: still fine
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn special_characters_in_the_path_are_escaped() {
        let text = desktop_entry(Path::new("/a/$b\"c"));
        assert!(text.contains(r#"Exec="/a/\\$b\\"c""#), "{text}");
    }

    #[cfg(windows)]
    #[test]
    fn windows_run_value_is_written_and_removed() {
        let autostart = Autostart {
            exe: PathBuf::from(r"C:\Program Files\Gate\maptorium-gps-gate.exe"),
            value_name: "Maptorium GPS Gate test".into(),
        };
        autostart.set(true).unwrap();
        assert!(autostart.enabled());
        autostart.set(false).unwrap();
        assert!(!autostart.enabled());
        autostart.set(false).unwrap();
    }
}
