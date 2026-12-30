//! What one connection sends a host, for both kinds of the seam's [`Delivery`](agentspace_operator_api::Delivery)
//! (docs/operator.md, provision; D244 B3; #0652).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **On stdin** there is one ssh, whose stdin is a pipe that the bytes are written to.
//! - **As a file** the bytes go into a file of the command's own folder, one `scp` copies it to the login user's
//!   home, the local file is removed whatever came of that, and one ssh with an empty stdin runs the command,
//!   which removes the copy on the host. The local file has the copy's own name, so two connections that are open
//!   at the same time MUST be given different ones.
//! - **An `scp` that ends in any way but exit 0 is a lost connection**, since the whole is sent again under a new
//!   name. Only one that cannot be started is a failure.
//! - **Every ssh and scp is started through [`agentspace_run::start_guarded`]**, with the environment
//!   `agentspace-run` gives every program, forwards cleared, and [`CONNECT_TIMEOUT`].
//! - **No child's stderr is read through a pipe** (D138 S1): it goes where the run's own goes.

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use agentspace_operator_api::{Context, Failure};
use agentspace_run::Program;

use crate::{files, step_failed, steps};

/// The seam variable that names `scp` (operator.md, The test seam).
const SCP_VAR: &str = "AGENTSPACE_SCP_CMD";
/// How long an ssh or scp waits for the host's first line. A host that restarts can take a connection and never
/// send one, and without this such a program waits for ever (D189 H1).
pub(crate) const CONNECT_TIMEOUT: &str = "ConnectTimeout=120";

/// What a host is reached with.
pub(crate) struct Connection<'a> {
    pub ssh: &'a Program,
    /// It is started only for bytes that go as a file.
    pub scp: &'a Program,
    /// The alias every ssh and scp goes through.
    pub alias: &'a str,
    /// The command's own folder on the laptop, where the local file is made. It MUST be there when the bytes go
    /// as a file, and is not looked at when they go on stdin.
    pub folder: &'a Path,
}

/// What [`start`] came to.
pub(crate) enum Started {
    /// The ssh that runs the command. The caller reads its stdout, and waits for it or ends it.
    Ssh(Child),
    /// The bytes did not get there: how the `scp` ended, as `ended with exit code 255`. No ssh was started.
    Lost(String),
}

/// Sends `bytes` to the host and starts `command` there. `copy` is the name of the copy in the login user's home,
/// or `None` for bytes that go on the command's stdin. `stdout` is the ssh's.
/// With `after_copy`, the copy starts immediately but the command MUST wait for the signal.
/// If the sender goes away without sending, no ssh starts.
///
/// **It returns once ssh starts, the copy fails or the sender cancels.** The bytes on stdin are written by a
/// thread that is not waited for: a write that fails because the ssh has ended is no error, and one that waits for
/// a pipe somebody else holds open MUST NOT hold the run.
pub(crate) fn start(
    on: &Connection<'_>,
    copy: Option<&str>,
    command: &str,
    bytes: Arc<Vec<u8>>,
    stdout: Stdio,
    after_copy: Option<Receiver<()>>,
) -> Result<Started, Failure> {
    let stdin = if let Some(name) = copy {
        if let Some(how) = copy_over(on, name, &bytes)? {
            return Ok(Started::Lost(how));
        }
        if let Some(ready) = after_copy {
            ready
                .recv()
                .map_err(|_| step_failed("agentspace: The host did not begin its set-up."))?;
        }
        Stdio::null()
    } else {
        Stdio::piped()
    };
    let mut ssh = started(on.ssh, &[on.alias, command], stdin, stdout)?;
    if let Some(mut pipe) = ssh.stdin.take() {
        std::thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
            // Dropping the pipe closes it.
        });
    }
    Ok(Started::Ssh(ssh))
}

/// Copies `bytes` to the host as `name`, in the login user's home. `None` when it is there, else how the `scp`
/// ended.
fn copy_over(on: &Connection<'_>, name: &str, bytes: &[u8]) -> Result<Option<String>, Failure> {
    let local = on.folder.join(name);
    let target = format!("{}:{name}", on.alias);
    let copied = std::fs::write(&local, bytes)
        .map_err(|e| files::cannot_write_for(&local, &e))
        .and_then(|()| {
            let args = ["-q", &local.to_string_lossy(), &target];
            started(on.scp, &args, Stdio::null(), Stdio::inherit())
        })
        .map(|mut scp| scp.wait().ok().and_then(|status| status.code()));
    // One that cannot be removed goes with the folder, as the command ends.
    let _ = std::fs::remove_file(&local);
    Ok(match copied? {
        Some(0) => None,
        Some(code) => Some(format!("ended with exit code {code}")),
        None => Some("ended".to_string()),
    })
}

/// `program`, an ssh or an scp, started with the options of every connection and then `args`.
fn started(
    program: &Program,
    args: &[&str],
    stdin: Stdio,
    stdout: Stdio,
) -> Result<Child, Failure> {
    let mut cmd = Command::new(&program.path);
    cmd.args(["-o", steps::CLEAR_FORWARDS, "-o", CONNECT_TIMEOUT])
        .args(args)
        .stdin(stdin)
        .stdout(stdout);
    agentspace_run::prepare_child_env(&mut cmd);
    agentspace_run::start_guarded(&mut cmd).map_err(|_| step_failed(&program.cannot_start))
}

/// The scp that [`Connection::scp`] takes, found as every other scp of the operator's is (operator.md, Programs it
/// starts; The test seam): the program `AGENTSPACE_SCP_CMD` names, or Windows OpenSSH's `scp.exe` by full path.
pub(crate) fn scp_found(ctx: &Context) -> Result<Program, Failure> {
    let named = agentspace_run::seam_program_with(SCP_VAR, &crate::PROCESS_ENV)
        .map_err(|failure| step_failed(&failure.message))?;
    if let Some(program) = named {
        return Ok(program);
    }
    let path = ctx
        .system_root
        .join("System32")
        .join("OpenSSH")
        .join("scp.exe");
    if path.is_file() {
        return Ok(Program::default(path));
    }
    Err(step_failed(&format!(
        "agentspace: {} is missing; install the Windows OpenSSH client.",
        path.display()
    )))
}

#[cfg(test)]
mod tests {
    // What starts a program is in tests/delivery.rs, a binary of its own (D162 R2).

    /// Every ssh and scp of a set-up is started in one place, through `agentspace-run`'s guarded start, and none is
    /// ended here.
    #[test]
    fn every_program_is_started_through_the_guarded_start() {
        let source = include_str!("delivery.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for once in [
            "agentspace_run::start_guarded(&mut cmd)",
            "agentspace_run::prepare_child_env(&mut cmd)",
            "Command::new(",
        ] {
            assert_eq!(code.matches(once).count(), 1, "{once}");
        }
        for never in [".spawn()", ".output()", ".status()", ".kill()"] {
            assert!(!code.contains(never), "{never}");
        }
    }
}
