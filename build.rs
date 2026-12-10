//! Gives the Windows exe its icon, for Explorer, shortcuts and the installer's uninstall entry.

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/maptorium-gps-gate.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/maptorium-gps-gate.ico");
        res.compile().expect("compile the Windows resources");
    }
}
