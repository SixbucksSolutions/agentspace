//! Amazon DCV's viewer on the laptop, and the connection file it is given (docs/operator.md,
//! desktop).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use agentspace_operator_api::Failure;
use agentspace_run::Program;

use super::{VIEWER_VAR, fail};
use crate::retire::{fragment, is_temporary};

/// The name of a connection file: `desktop-<hex>.dcv`, which `retire` removes by the same rule
/// (state.md, A host's folder).
pub(crate) const FILE_START: &str = "desktop-";
pub(crate) const FILE_END: &str = ".dcv";
/// Amazon's own page has the client's download.
const NOT_INSTALLED: &str = "agentspace: Amazon DCV's viewer, which opens the desktop, is not installed on this laptop. Install its client from https://www.amazondcv.com/ and run this again.";
/// The age after which a connection file is one that an ended command left behind.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// DCV's viewer: the program [`VIEWER_VAR`] names, or the installed one under `ProgramFiles`, then
/// under `ProgramFiles(x86)`. **With none it fails, and no browser is offered in its place** (D208
/// S10): DCV asks for no password, so a browser that trusts its certificate would let a web page in.
///
/// The client's installer put it under `ProgramFiles(x86)` on Terry's laptop (2026-12-25, DCV Client
/// 2026.0). AWS's page of the client does not give the folder, so a 64-bit one's is looked in first.
pub(super) fn find(lookup: &dyn Fn(&str) -> Option<OsString>) -> Result<Program, Failure> {
    if let Some(named) = agentspace_run::seam_program_with(VIEWER_VAR, lookup)? {
        return Ok(named);
    }
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|name| lookup(name).filter(|folder| !folder.is_empty()))
        .map(|folder| {
            ["NICE", "DCV", "Client", "bin", "dcvviewer.exe"]
                .iter()
                .fold(PathBuf::from(folder), |path, part| path.join(part))
        })
        .find(|path| path.is_file())
        .map(Program::default)
        .ok_or_else(|| fail(NOT_INSTALLED.to_string()))
}

/// Starts the viewer on the connection file, with no stream of this program's. The argument is the
/// form that has opened a desktop on a laptop: `--connection-file=<file>`.
pub(super) fn open(program: &Program, file: &Path) -> Result<Child, Failure> {
    let mut given = OsString::from("--connection-file=");
    given.push(file);
    let mut command = Command::new(&program.path);
    command
        .arg(given)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    agentspace_run::prepare_child_env(&mut command);
    agentspace_run::start_guarded(&mut command).map_err(|_| fail(program.cannot_start.clone()))
}

/// The connection file's text, in DCV's own form
/// (<https://docs.aws.amazon.com/dcv/latest/userguide/using-connection-file.md>). It holds no user
/// and no password: DCV on a host asks for neither (D206 V2).
///
/// - **`ask-user`**: DCV signs its own certificate, so the viewer asks the person whether to trust
///   it. **That question MUST NOT be turned off**, which `accept-untrusted` would do: `desktop`
///   prints the fingerprint to compare instead.
/// - **`websocket` through the tunnel**, since ssh carries no UDP, which QUIC is.
pub(super) fn connection_text(address: Ipv4Addr, port: u16, is_tunnel: bool) -> String {
    let transport = if is_tunnel { "websocket" } else { "auto" };
    format!(
        "[version]\nformat=1.0\n\
         [connect]\nhost={address}\nport={port}\nwebport={port}\nquicport={port}\n\
         proxytype=NONE\ntransport={transport}\ncertificatevalidationpolicy=ask-user\n\
         [options]\npromptreconnect=false\n"
    )
}

/// A connection file, removed when this is dropped.
#[derive(Debug)]
pub(super) struct ConnectionFile(PathBuf);

impl ConnectionFile {
    /// Writes `text` to a new file in `folder`, the host's own, making the folder when it is
    /// missing.
    pub(super) fn write(folder: &Path, text: &str) -> Result<ConnectionFile, Failure> {
        let cannot = |path: &Path, e: std::io::Error| {
            fail(format!(
                "agentspace: Cannot write {}: {}.",
                path.display(),
                fragment(&e.to_string())
            ))
        };
        fs::create_dir_all(folder).map_err(|e| cannot(folder, e))?;
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let number = since.map(|d| d.as_nanos()).unwrap_or_default();
        let id = std::process::id();
        let path = folder.join(format!("{FILE_START}{id:08x}{number:x}{FILE_END}"));
        let mut file = fs::File::create_new(&path).map_err(|e| cannot(&path, e))?;
        // From here on the file is this command's own, so a write that fails removes it too.
        let made = ConnectionFile(path);
        file.write_all(text.as_bytes())
            .map_err(|e| cannot(&made.0, e))?;
        Ok(made)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ConnectionFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Removes the connection files in `folder` that are older than a day at `now`, which a command
/// ended by Ctrl+C left. Nothing else is touched, and a failure is not one of the command's.
pub(super) fn remove_left_behind(folder: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_ours = name
            .to_str()
            .is_some_and(|name| is_temporary(name, FILE_START, FILE_END));
        // The entry's own data, never a link's target's.
        let is_old = entry.metadata().is_ok_and(|data| {
            data.is_file()
                && data
                    .modified()
                    .is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > LEFT_BEHIND))
        });
        if is_ours && is_old {
            let _ = fs::remove_file(entry.path());
        }
    }
}
