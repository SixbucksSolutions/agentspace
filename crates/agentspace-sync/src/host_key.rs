//! A host's key in agentspace's `known_hosts` (docs/state.md, Agentspace's host keys; D252 A11, #0682): finding its
//! lines, and making sure that ssh has added one before the host is `ready`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Windows' OpenSSH opens the file with no sharing of writes to read it, and an ssh that cannot open it to add a
//!   key goes on without** ("Failed to add the host to the list of known hosts"). So two first connections at one moment
//!   can leave a host with no line, and a lease's alias, which accepts no new key, would refuse it. [`make_sure`]
//!   looks, and connects once more when the line is missing.
//! - For the same cause a look can fail while another program writes. That is tried again, and is never taken for a
//!   host with no line.
//! - **No program here holds the file open while `ssh-keygen` or ssh runs**, since neither could open it then.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use agentspace_hosts::{FoundLine, HostKey, known_hosts_path, lines_found};
use agentspace_operator_api::{Context, Failure};

use crate::delivery::CONNECT_TIMEOUT;
use crate::{Seams, step_failed, steps};

/// The variable under which the ProxyCommand starts no stopped host (operator.md, A host starts only for a live lease).
const NO_START_VAR: &str = "AGENTSPACE_NO_START";
/// What keeps a connection from being taken for proof that somebody uses the host.
const NO_PROOF: &str = "SetEnv=AGENTSPACE_NO_PROOF=1";
/// How often [`make_sure`] connects once more, and the pause before each.
const CONNECTIONS: usize = 5;
const PAUSE: Duration = Duration::from_secs(1);
/// How long a look that fails, or a line that moved, is tried again, and the pause between two tries.
pub const LOOK_WAIT: Duration = Duration::from_secs(10);
pub const LOOK_PAUSE: Duration = Duration::from_millis(100);

/// What one `ssh-keygen -F` said of a host.
#[derive(Debug, PartialEq, Eq)]
pub enum Look {
    /// The host's lines, as `-F` counted and printed them.
    Found(Vec<FoundLine>),
    /// The file, or a line of the host in it, is not there.
    NotThere,
    /// It could not read the file, with what it said: another program MAY be writing to it at this moment.
    Failed(String),
}

/// Asks the real `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe`, through no seam, for the lines of the host whose
/// name in the file is `alias`, hashed or plain. A missing file holds none, and no program is started for it. `Err` is
/// a file that cannot be looked at, or a program that could not be started or whose answer cannot be read.
pub fn look(ctx: &Context, alias: &str) -> Result<Look, String> {
    let path = known_hosts_path(&ctx.home);
    match std::fs::metadata(&path) {
        Ok(there) if there.is_file() => {}
        Ok(_) => return Err("it is not a file".to_string()),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Look::NotThere);
        }
        Err(e) => return Err(e.to_string()),
    }
    let full = std::path::absolute(&path).unwrap_or(path);
    let mut command = Command::new(program(&ctx.system_root));
    command
        .args([OsStr::new("-F"), OsStr::new(alias), OsStr::new("-f")])
        .arg(&full)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    agentspace_run::prepare_child_env(&mut command);
    let done = agentspace_run::start_guarded(&mut command)
        .and_then(std::process::Child::wait_with_output)
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&done.stdout);
    match done.status.code() {
        Some(0) => lines_found(&stdout, alias)
            .map(Look::Found)
            .ok_or_else(|| "ssh-keygen -F did not say which line it found".to_string()),
        Some(1) => Ok(Look::NotThere),
        _ => Ok(Look::Failed(format!(
            "{stdout}\n{}",
            String::from_utf8_lossy(&done.stderr)
        ))),
    }
}

fn program(system_root: &Path) -> std::path::PathBuf {
    system_root
        .join("System32")
        .join("OpenSSH")
        .join("ssh-keygen.exe")
}

/// Makes sure that ssh has added the key of the host `key`, whose set-up has just connected to it, so that no lease is
/// `ready` with an alias that refuses its host. It fails the run's `setup` step when the line is still missing after 5
/// more connections.
///
/// **A `known_hosts` that is not there at all is left alone:** an ssh that connected makes the file, so nothing here
/// did, as in a test whose ssh is a stand-in.
pub(crate) fn make_sure(ctx: &Context, key: &HostKey, seams: &Seams) -> Result<(), Failure> {
    make_sure_by(
        &|| known_hosts_path(&ctx.home).is_file(),
        &|| look(ctx, &key.operator_alias()),
        &|| connect(ctx, &key.operator_alias()),
        &|pause| seams.clock.sleep(pause),
    )
    .map_err(|why| {
        step_failed(&format!(
            "agentspace: The key of host '{}' could not be added to {}, so its leases could not reach it: {why}.",
            key.host_name(),
            known_hosts_path(&ctx.home).display()
        ))
    })
}

/// [`make_sure`]'s rule, over what looks, connects and waits.
fn make_sure_by(
    file_is_there: &dyn Fn() -> bool,
    look: &dyn Fn() -> Result<Look, String>,
    connect: &dyn Fn() -> Result<(), Failure>,
    sleep: &dyn Fn(Duration),
) -> Result<(), String> {
    if !file_is_there() {
        return Ok(());
    }
    let mut connections = 0;
    let mut waited = Duration::ZERO;
    loop {
        match look()? {
            Look::Found(_) => return Ok(()),
            Look::NotThere if connections == CONNECTIONS => {
                return Err(format!(
                    "ssh did not add it in {CONNECTIONS} more connections"
                ));
            }
            Look::NotThere => {
                sleep(PAUSE);
                connect().map_err(|f| f.message)?;
                connections += 1;
            }
            Look::Failed(said) if waited >= LOOK_WAIT => return Err(one_line(&said)),
            Look::Failed(_) => {
                sleep(LOOK_PAUSE);
                waited += LOOK_PAUSE;
            }
        }
    }
}

/// `<tool output>` on one line: each line trimmed, the empty ones dropped, joined by a space, with no closing period.
fn one_line(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join(" ").trim_end_matches('.').to_string()
}

/// One more connection through the host's operator alias, which accepts a key that is not in the file and adds it. It
/// proves nobody's use of the host and starts none that has stopped. How it ends is not read: the next look tells.
fn connect(ctx: &Context, alias: &str) -> Result<(), Failure> {
    let ssh = agentspace_run::ssh_found(ctx)?;
    let mut command = Command::new(&ssh.path);
    command
        .args(["-o", steps::CLEAR_FORWARDS, "-o", CONNECT_TIMEOUT])
        .args(["-o", NO_PROOF, alias, "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    agentspace_run::prepare_child_env(&mut command);
    command.env(NO_START_VAR, "1");
    agentspace_run::start_guarded(&mut command)
        .and_then(|mut child| child.wait())
        .map(|_| ())
        .map_err(|_| step_failed(&ssh.cannot_start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// What [`make_sure_by`] did over the looks given in turn, the last of them for good: its answer, how often it
    /// connected, and how long it waited.
    fn over(there: bool, looks: Vec<Look>) -> (Result<(), String>, usize, Duration) {
        let looks = RefCell::new(VecDeque::from(looks));
        let (connected, waited) = (Cell::new(0), Cell::new(Duration::ZERO));
        let next = || {
            let mut left = looks.borrow_mut();
            let look = left.pop_front().expect("A look that the test did not give");
            if left.is_empty() {
                left.push_back(match &look {
                    Look::Found(lines) => Look::Found(lines.clone()),
                    Look::NotThere => Look::NotThere,
                    Look::Failed(said) => Look::Failed(said.clone()),
                });
            }
            Ok(look)
        };
        let connect = || {
            connected.set(connected.get() + 1);
            Ok(())
        };
        let done = make_sure_by(&|| there, &next, &connect, &|d| {
            waited.set(waited.get() + d)
        });
        (done, connected.get(), waited.get())
    }

    #[test]
    fn a_key_that_is_there_costs_one_look_and_no_connection() {
        assert_eq!(
            over(true, vec![Look::Found(vec![])]),
            (Ok(()), 0, Duration::ZERO)
        );
    }

    #[test]
    fn a_missing_file_is_not_looked_at() {
        assert_eq!(over(false, vec![]), (Ok(()), 0, Duration::ZERO));
    }

    #[test]
    fn a_missing_line_is_added_by_one_more_connection_after_a_second() {
        let looks = vec![Look::NotThere, Look::NotThere, Look::Found(vec![])];
        assert_eq!(over(true, looks), (Ok(()), 2, Duration::from_secs(2)));
    }

    #[test]
    fn a_line_that_never_comes_fails_after_five_connections() {
        let why = "ssh did not add it in 5 more connections".to_string();
        assert_eq!(
            over(true, vec![Look::NotThere]),
            (Err(why), 5, Duration::from_secs(5))
        );
    }

    #[test]
    fn a_look_that_fails_is_no_missing_line_and_is_tried_again_for_ten_seconds() {
        let busy = || Look::Failed("do_known_hosts: Permission denied\r\n".to_string());
        let (done, connected, _) = over(true, vec![busy(), busy(), Look::Found(vec![])]);
        assert_eq!((done, connected), (Ok(()), 0));
        let why = "do_known_hosts: Permission denied".to_string();
        assert_eq!(over(true, vec![busy()]), (Err(why), 0, LOOK_WAIT));
    }

    /// The connection asks for no proof of life and starts no host, by what it is given.
    #[test]
    fn the_connection_gives_no_proof_and_starts_no_host() {
        let code = include_str!("host_key.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for once in [
            ".args([\"-o\", NO_PROOF, alias, \"exit 0\"])",
            "command.env(NO_START_VAR, \"1\")",
        ] {
            assert_eq!(code.matches(once).count(), 1, "{once}");
        }
    }
}
