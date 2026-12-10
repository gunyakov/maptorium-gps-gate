//! A pseudo-terminal that programs open like a COM port, via a stable symlink.

use nix::errno::Errno;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use nix::pty::openpty;
use nix::sys::termios::{SetArg, cfmakeraw, tcgetattr, tcsetattr};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

pub struct VirtualPort {
    master: File,
    slave_name: PathBuf,
    link: PathBuf,
}

impl VirtualPort {
    /// Opens a raw-mode pty and points `link` at its slave side.
    pub fn create(link: &Path) -> Result<Self, String> {
        let pty = openpty(None, None).map_err(|e| format!("openpty: {e}"))?;
        let mut termios = tcgetattr(&pty.slave).map_err(|e| e.to_string())?;
        cfmakeraw(&mut termios);
        tcsetattr(&pty.slave, SetArg::TCSANOW, &termios).map_err(|e| e.to_string())?;
        let slave_name = nix::unistd::ttyname(&pty.slave).map_err(|e| e.to_string())?;
        // Not keeping the slave open: a reader that connects later must not get stale data.
        drop(pty.slave);
        fcntl(&pty.master, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).map_err(|e| e.to_string())?;
        replace_symlink(&slave_name, link)?;
        Ok(Self {
            master: File::from(pty.master),
            slave_name,
            link: link.to_path_buf(),
        })
    }

    pub fn slave_name(&self) -> String {
        self.slave_name.display().to_string()
    }

    /// Drops the data when nobody reads the port; that is not an error.
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        if !self.has_reader() {
            return Ok(());
        }
        match (&self.master).write(data) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
            Err(e) if e.raw_os_error() == Some(Errno::EIO as i32) => Ok(()),
            Err(e) => Err(format!("{}: {e}", self.link.display())),
        }
    }
}

impl VirtualPort {
    /// The master side reports a hang-up while no process has the slave open.
    fn has_reader(&self) -> bool {
        let mut fds = [PollFd::new(self.master.as_fd(), PollFlags::POLLOUT)];
        let polled = poll(&mut fds, PollTimeout::ZERO);
        let hung_up = fds[0]
            .revents()
            .is_some_and(|r| r.contains(PollFlags::POLLHUP));
        polled.is_ok() && !hung_up
    }
}

impl Drop for VirtualPort {
    fn drop(&mut self) {
        if std::fs::read_link(&self.link).is_ok_and(|target| target == self.slave_name) {
            let _ = std::fs::remove_file(&self.link);
        }
    }
}

/// Refuses to replace anything but a symlink, so a typo never deletes a real file.
fn replace_symlink(target: &Path, link: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", link.display());
    match std::fs::symlink_metadata(link) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(link).map_err(fail)?,
        Ok(_) => return Err(format!("{} exists and is not a symlink", link.display())),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(target, link).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn reader_of_link_gets_written_bytes_and_link_goes_away() {
        let link = std::env::temp_dir().join(format!("gps-gate-vport-{}", std::process::id()));
        let port = VirtualPort::create(&link).unwrap();
        port.write(b"dropped, nobody listens\r\n").unwrap();

        let mut reader = File::open(&link).unwrap();
        port.write(b"$A*41\r\n").unwrap();
        let mut buf = [0u8; 7];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"$A*41\r\n");

        drop(port);
        assert!(std::fs::symlink_metadata(&link).is_err());
    }

    #[test]
    fn refuses_to_replace_a_regular_file() {
        let path = std::env::temp_dir().join(format!("gps-gate-regular-{}", std::process::id()));
        std::fs::write(&path, "keep me").unwrap();
        assert!(VirtualPort::create(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep me");
        std::fs::remove_file(path).unwrap();
    }
}
