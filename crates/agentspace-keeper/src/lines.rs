//! The third forward of each watched holder (D261 G2, G3 and D262 P3).
//!
//! RFC 2119 keywords denote requirements. A detached holder can outlive the keeper, even if
//! the keeper died **before** it wrote the holder record. A port MUST belong to one host
//! before ssh starts and MUST NOT be reassigned just because it can be bound again.

use agentspace_hosts::HostKey;
use agentspace_keeper_files::HolderMatcher;
use agentspace_line::{Listener, Quotas};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Outside the dynamic range on Windows. The old forwards and the one on the host are
/// outside this range too.
const PORTS: Range<u16> = 32768..49152;

/// Only the keeper thread touches these maps. A listener owns its accept loop.
pub(crate) struct Lines {
    state: PathBuf,
    system: PathBuf,
    cli: PathBuf,
    active: RefCell<HashMap<HostKey, Listener>>,
    quotas: RefCell<Quotas>,
    /// A second old holder waits until the first one's replacement has had its turn.
    replacing: RefCell<Option<HostKey>>,
}

impl Lines {
    pub(crate) fn new(state: &Path, system: &Path, keeper: &Path) -> Self {
        Self {
            state: state.to_owned(),
            system: system.to_owned(),
            cli: keeper.with_file_name("agentspace.exe"),
            active: RefCell::default(),
            quotas: RefCell::default(),
            replacing: RefCell::default(),
        }
    }

    /// Called after the look, also when there will be a wait before the next pass.
    pub(crate) fn retain(&self, tracked: impl Fn(&HostKey) -> bool) {
        self.active.borrow_mut().retain(|h, _| tracked(h));
    }

    /// A project that no longer has the ready lease it needed for a replacement
    /// MUST NOT keep another's old holder from moving over.
    pub(crate) fn begin_pass(&self, ready: impl Fn(&HostKey) -> bool) {
        let mut replacing = self.replacing.borrow_mut();
        if replacing.as_ref().is_some_and(|h| !ready(h)) {
            *replacing = None;
        }
    }

    /// A failed or refused start also lets the next host move over. Each has its own backoff.
    pub(crate) fn finish(&self, host: &HostKey, listening: bool, tried_start: bool) {
        if !listening {
            self.active.borrow_mut().remove(host);
        }
        if (listening || tried_start) && self.replacing.borrow().as_ref() == Some(host) {
            *self.replacing.borrow_mut() = None;
        }
    }

    fn bind(&self, host: &HostKey, port: u16) -> io::Result<Listener> {
        // A holder may be a batch stub. No request ever goes through that stub or a shell.
        let ssh = self.system.join("OpenSSH").join("ssh.exe");
        if !ssh.is_absolute() || !self.cli.is_absolute() {
            return Err(ErrorKind::InvalidInput.into());
        }
        self.quotas
            .borrow_mut()
            .bind(host.clone(), port, &self.state, &self.cli, &ssh)
    }

    /// A self-release can make its lease disappear in the middle of a
    /// reply. Only the listener on this holder's own port can delay it.
    pub(crate) fn drain(&self, host: &HostKey, port: Option<u16>) {
        if let Some(line) = self.active.borrow().get(host)
            && Some(line.port()) == port
        {
            line.drain(agentspace_line::DRAIN_BOUND);
        }
    }

    /// A full host name and LF. A short write, even one ending in another valid name, fails
    /// the comparison. These files stay when the holder record is removed.
    fn owns(&self, host: &HostKey, port: u16) -> bool {
        PORTS.contains(&port)
            && fs::read(self.claim(port)).is_ok_and(|bytes| bytes == owner(host).as_bytes())
    }

    fn claim(&self, port: u16) -> PathBuf {
        self.state.join("line-ports").join(port.to_string())
    }

    /// Only a trusted holder on a matching ready lease gets here. A listener that survived
    /// the last pass stays open. Otherwise try the recorded port before considering a stop.
    pub(crate) fn keep(&self, host: &HostKey, port: Option<u16>) -> bool {
        if let Some(port) = port {
            if self
                .active
                .borrow()
                .get(host)
                .is_some_and(|line| line.port() == port)
            {
                return true;
            }
            if self.owns(host, port)
                && let Ok(line) = self.bind(host, port)
            {
                self.active.borrow_mut().insert(host.clone(), line);
                return true;
            }
        }
        self.active.borrow_mut().remove(host);
        let mut replacing = self.replacing.borrow_mut();
        if replacing.as_ref().is_some_and(|h| h != host) {
            // Keep this board connection until the preceding replacement has been tried.
            return true;
        }
        *replacing = Some(host.clone());
        false
    }

    /// Before launch, bind a free port claimed for this host. The probe is never served.
    /// Another process taking the port between probe and bind just costs one candidate.
    pub(crate) fn start(&self, host: &HostKey) -> io::Result<HolderMatcher> {
        fs::create_dir_all(self.state.join("line-ports"))?;
        for port in candidates(host) {
            let path = self.claim(port);
            if matches!(path.try_exists(), Ok(false)) {
                let probe = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
                    Ok(socket) => socket,
                    Err(e) if taken(&e) => continue,
                    Err(e) => return Err(e),
                };
                let mut file = match File::create_new(path) {
                    Ok(file) => file,
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                };
                file.write_all(owner(host).as_bytes())?;
                file.sync_all()?;
                drop(probe);
            } else if !self.owns(host, port) {
                continue;
            }
            match self.bind(host, port) {
                Ok(line) => {
                    self.active.borrow_mut().insert(host.clone(), line);
                    return Ok(HolderMatcher::new(&self.system).on_port(port));
                }
                Err(e) if taken(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::AddrNotAvailable.into())
    }
}

fn taken(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::AddrInUse | ErrorKind::PermissionDenied
    )
}

fn owner(host: &HostKey) -> String {
    format!("{}\n", host.host_name())
}

/// Spread the first choices over the range. The hash is only a starting point. A fresh
/// check of the claim file, never a hash, establishes whose port this is.
fn candidates(host: &HostKey) -> impl Iterator<Item = u16> {
    let mut hash = DefaultHasher::new();
    host.hash(&mut hash);
    let offset = hash.finish() % u64::from(PORTS.end - PORTS.start);
    let first = PORTS.start + u16::try_from(offset).unwrap_or_default();
    (first..PORTS.end).chain(PORTS.start..first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_keeper_api::Matcher;

    fn lines(home: &Path) -> Lines {
        Lines::new(home, home, &home.join("keeper.exe"))
    }

    // A concurrent test can fork between bind and close. On Linux its
    // inherited socket lives until exec. Wait only for that port to free up.
    fn after_close<T>(mut bind: impl FnMut() -> Option<T>) -> T {
        use std::time::{Duration, Instant};
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(value) = bind() {
                return value;
            }
            assert!(Instant::now() < until, "The listener port stayed busy");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn restart_adopts_only_the_hosts_own_free_recorded_port() {
        let home = tempfile::tempdir().unwrap();
        let first = HostKey::linux_arm64("port-restart");
        let other = HostKey::linux_arm64("other");
        let old = lines(home.path());
        let port = old.start(&first).unwrap().port().unwrap();
        assert!(old.keep(&first, Some(port)));
        assert!(old.owns(&first, port));
        drop(old);
        let next = lines(home.path());
        assert!(!next.keep(&other, Some(port)));
        next.begin_pass(|host| host == &first);
        after_close(|| next.keep(&first, Some(port)).then_some(()));
        next.finish(&first, true, false);
        assert_eq!(next.active.borrow()[&first].port(), port);
        assert!(!next.active.borrow().contains_key(&other));
        next.retain(|_| false);
        let occupied = after_close(|| TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok());
        next.begin_pass(|host| host == &first);
        assert!(!next.keep(&first, Some(port)));
        drop(occupied);
        // A failed stop leaves the holder alive. Rebinding after the port
        // clears must also let the next old holder move over.
        after_close(|| next.keep(&first, Some(port)).then_some(()));
        next.finish(&first, true, false);
        assert!(!next.keep(&other, None));
        next.retain(|_| false);
        let _occupied = after_close(|| TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok());
        assert_ne!(next.start(&first).unwrap().port(), Some(port));
    }

    #[test]
    fn a_claim_outlives_the_keeper_even_before_a_record_is_written() {
        let home = tempfile::tempdir().unwrap();
        let next = lines(home.path());
        let original = HostKey::linux_arm64("first-project");
        let new = HostKey::linux_arm64("second-project");
        let mut ports = candidates(&new);
        let occupied = ports.next().unwrap();
        let incomplete = ports.next().unwrap();
        let unreadable = ports.next().unwrap();
        fs::create_dir_all(next.claim(unreadable)).unwrap();
        fs::write(next.claim(occupied), owner(&original)).unwrap();
        fs::write(next.claim(incomplete), new.host_name()).unwrap();
        let port = next.start(&new).unwrap().port().unwrap();
        assert!(![occupied, incomplete, unreadable].contains(&port));
        assert!(next.owns(&original, occupied));
        assert!(next.owns(&new, port));
    }

    #[test]
    fn old_holders_move_one_at_a_time_even_across_several_passes_of_grace() {
        let home = tempfile::tempdir().unwrap();
        let lines = lines(home.path());
        let a = HostKey::linux_arm64("old-one");
        let b = HostKey::linux_arm64("old-two");
        assert!(!lines.keep(&a, None));
        lines.finish(&a, false, false);
        for _ in 0..3 {
            lines.begin_pass(|_| true);
            assert!(lines.keep(&b, None));
        }
        lines.finish(&a, true, true);
        assert!(!lines.keep(&b, None));
        lines.begin_pass(|host| host != &b);
        assert!(!lines.keep(&a, None));
    }
}
