//! The push as the operator runs it: the system's own [`Files`], [`Unprotect`] and [`SshRun`], and
//! the one entry point that wires them, [`push_using_with_host`], to
//! [`crate::push_with_host_zone`] (operator.md, The token push).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The Windows calls are in `win.rs`. What is here is portable: the pipes, the threads, the clock
//! and the outcomes of the push's ssh, which never touch the token anywhere but its stdin.
//!
//! **The push's ssh MUST have execution-speed throttling turned off right after its spawn**, before
//! anything waits on it, with `agentspace_run::unthrottle_child` (D161 P1): it is started here, not
//! through `agentspace-run`'s own start.

use crate::relay::{Relay, SshStderr};
use crate::{
    COULD_NOT_SEND, Context, FileRead, Files, Outcome, Say, Seams, SshResult, SshRun, Unprotect,
    Unwritten, make_folder, push_with_host_zone, read_file,
};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

use crate::platform;

/// The seam variable that names the zone the push sends in place of the laptop's (operator.md,
/// The test seam). The only variable this crate reads, and it reads it as the push works out its
/// zone.
const TIMEZONE_VAR: &str = "AGENTSPACE_TIMEZONE";

/// The variable that, set and not empty, keeps a ProxyCommand from starting any host (operator.md,
/// Environment variables; D171 G2, D172 K3). The ProxyCommand reads it; this crate only sets it, for
/// the ssh of the ProxyCommand's own push ([`SystemSsh::with_no_start`]).
pub const NO_START_VAR: &str = "AGENTSPACE_NO_START";

/// The push's limit, from the moment its ssh starts: the content written, stdin closed, and the
/// ssh's exit (operator.md, What the laptop sends, steps 3 and 4).
pub const SSH_LIMIT: Duration = Duration::from_secs(20);

/// How long the ssh's stdout is waited for once the ssh has exited on its own (step 5). It does
/// not apply after a kill.
pub const STDOUT_WAIT: Duration = Duration::from_secs(10);

/// How long a stamp that is in use is tried again: `agentspace_state::write_atomically`'s 5 seconds
/// (docs/state.md, Replacing a file).
const STAMP_WAIT: Duration = Duration::from_secs(5);

/// A look-up of an environment variable by name: the process's own for the operator, or a
/// stand-in's in a test. A library reads no variable but the seam's.
pub type Lookup = dyn Fn(&str) -> Option<OsString> + Send + Sync;

/// The laptop's files as the operator reads and writes them: a file is read afresh whole, and the
/// stamp is replaced with `agentspace-state`'s `write_atomically_within` (docs/state.md, Replacing a
/// file), after its folder has been made.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemFiles;

impl Files for SystemFiles {
    fn read(&self, path: &Path) -> FileRead {
        read_file(path)
    }

    fn write_stamp(&self, path: &Path, bytes: &[u8]) -> Result<(), Unwritten> {
        // A replace never creates a folder: the push makes `%USERPROFILE%\.agentspace` first.
        if let Some(dir) = path.parent() {
            make_folder(dir)?;
        }
        agentspace_state::write_atomically_within(path, bytes, STAMP_WAIT).map_err(Unwritten::from)
    }
}

/// The decryption of the credential's DPAPI blob with `CryptUnprotectData` for the Windows user
/// the program runs as (operator.md, The Bot credential). On any other system every blob is
/// refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct DpapiUnprotect;

impl Unprotect for DpapiUnprotect {
    fn unprotect(&self, blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        platform::unprotect(blob)
    }
}

/// The option by which an ssh tells the host's `sshrc` to stamp no proof of life for its connection
/// (operator.md, The proof of life). A Windows host does not take it and stamps nothing at a
/// connection.
pub const NO_PROOF_OPTION: [&str; 2] = ["-o", "SetEnv=AGENTSPACE_NO_PROOF=1"];

/// A change to the ssh's command before it starts, for a test.
type Setup = dyn Fn(&mut Command) + Send + Sync;

/// The push's one ssh (operator.md, What the laptop sends, steps 2 to 5).
///
/// - **The program** is `agentspace-run`'s `ssh_program`: the one `AGENTSPACE_SSH_CMD` names, read
///   when the ssh is about to start, or Windows OpenSSH's `ssh.exe` by full path. A value that
///   names nothing runnable never falls back to the default: the push does not start.
/// - **The environment** is the operator's with `agentspace-run`'s `prepare_child_env` applied,
///   so the ssh sees no `*_POSIX_FD_STATE` variable and sees `AGENTSPACE_NESTED=1`. The token is in
///   no argument and no variable: it goes to the ssh's stdin pipe, in a thread of its own, and
///   nowhere else. The ProxyCommand's push adds `AGENTSPACE_NO_START=1`
///   ([`SystemSsh::with_no_start`]), and one option before the arguments, by which it proves nothing
///   to the host ([`SystemSsh::with_no_proof`]).
/// - **The wiring** is a pipe for its stdin and one for its stdout. Its stderr is the caller's
///   choice ([`SystemSsh::with_stderr`]): the operator's, inherited, unless the caller asks for
///   the caller-mode relay (operator.md, What the laptop sends, step 2; #0167).
/// - **The clock** starts before the ssh does, and covers the write, the close and the wait. At
///   the limit the relay, if any, stops reading at once, and the ssh and every process descended
///   from it are terminated through the system's API, the ssh last ([`SshResult::TimedOut`], or
///   [`SshResult::LeftRunning`] when one of them may still run).
///   Otherwise the exit code and the stdout, which is waited for at most [`STDOUT_WAIT`] more and
///   taken as empty if it does not end; then the relay passes on what its pipe already holds and
///   stops, without waiting for more.
pub struct SystemSsh {
    ctx: Context,
    lookup: Arc<Lookup>,
    limit: Duration,
    stdout_wait: Duration,
    setup: Option<Arc<Setup>>,
    stderr: SshStderr,
    no_start: bool,
    no_proof: bool,
}

impl SystemSsh {
    /// The operator's ssh: the seam variable is read from the real environment, each time the ssh
    /// is about to start.
    pub fn new(ctx: &Context) -> Self {
        Self::with_lookup(ctx, Arc::new(|name| std::env::var_os(name)))
    }

    /// An ssh whose seam variable is read through `lookup`, which MUST answer for a variable's
    /// name as the process environment would.
    pub fn with_lookup(ctx: &Context, lookup: Arc<Lookup>) -> Self {
        SystemSsh {
            ctx: ctx.clone(),
            lookup,
            limit: SSH_LIMIT,
            stdout_wait: STDOUT_WAIT,
            setup: None,
            stderr: SshStderr::Inherit,
            no_start: false,
            no_proof: false,
        }
    }

    /// Where the ssh's stderr goes (operator.md, What the laptop sends, step 2). The default is
    /// [`SshStderr::Inherit`], the operator's own stderr, which a person's `up`, `up -Host` and
    /// `sync` keep. The ProxyCommand passes [`SshStderr::Relay`] through its `configure`, so that
    /// its push's ssh's lines reach the caller with the nested `The host is ready.` dropped. The
    /// choice changes nothing else: the limits, the stdout wait, the tree stop and every warning
    /// are the same.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_stderr(mut self, stderr: SshStderr) -> Self {
        self.stderr = stderr;
        self
    }

    /// Gives the ssh `AGENTSPACE_NO_START=1`, so that its own ProxyCommand starts no host, whatever
    /// the leases say and though it is nested (D172 K3). **The ProxyCommand's push MUST use it:** its
    /// host was ready a moment ago, and one that is stopping by now was released, which a push
    /// MUST NOT undo. A person's `up` and `sync` do not, and their push's ssh gets no such variable
    /// from the push.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_no_start(mut self) -> Self {
        self.no_start = true;
        self
    }

    /// Asks the host to take the connection for no proof of life (D252 A13): the ssh is given
    /// [`NO_PROOF_OPTION`] first. **The ProxyCommand's push MUST use it.** A connection that opens a
    /// session proves life by itself, and one that asked for no proof MUST NOT give any by its push,
    /// which cannot know what was asked: ssh tells the host of a `SetEnv`, and not its ProxyCommand. A
    /// person's `up` and `sync` do not use it.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_no_proof(mut self) -> Self {
        self.no_proof = true;
        self
    }

    /// Shortens the two limits. For a test: the operator never calls it, and keeps the spec's 20
    /// and 10 seconds.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_limits(mut self, limit: Duration, stdout_wait: Duration) -> Self {
        self.limit = limit;
        self.stdout_wait = stdout_wait;
        self
    }

    /// Changes the ssh's [`Command`] after its arguments are set and before the environment rules
    /// apply, so that a test can give the program a throwaway working folder and home. For a test:
    /// the operator never calls it. It is given the command alone, never the content.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_command_setup(
        mut self,
        setup: impl Fn(&mut Command) + Send + Sync + 'static,
    ) -> Self {
        self.setup = Some(Arc::new(setup));
        self
    }

    fn command(&self, program: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(program);
        if self.no_proof {
            cmd.args(NO_PROOF_OPTION);
        }
        cmd.args(args);
        if let Some(setup) = &self.setup {
            setup(&mut cmd);
        }
        if self.no_start {
            cmd.env(NO_START_VAR, "1");
        }
        // The operator never changes its own environment: the one function that removes every
        // `*_POSIX_FD_STATE` variable and sets `AGENTSPACE_NESTED=1` is applied to the child's.
        agentspace_run::prepare_child_env(&mut cmd);
        let stderr = match self.stderr {
            SshStderr::Inherit => Stdio::inherit(),
            // Never the null device, which would swallow a failed push's ssh errors.
            SshStderr::Relay { .. } => Stdio::piped(),
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr);
        cmd
    }

    /// Starts the caller-mode relay on the child's stderr pipe, when the caller chose it. `Err`
    /// when it was chosen and cannot be started.
    fn relay(&self, child: &mut Child) -> Result<Option<Relay>, ()> {
        let SshStderr::Relay { sink, diagnostic } = &self.stderr else {
            return Ok(None);
        };
        child
            .stderr
            .take()
            .and_then(platform::stderr_pipe)
            .and_then(|pipe| Relay::start(pipe, Arc::clone(sink), *diagnostic))
            .map(Some)
            .ok_or(())
    }
}

/// Whether an argument reaches the ssh whole on a Windows command line, whatever program takes it
/// (operator.md, What the laptop sends, gap FA-15): no `%`, no double quote, no control character,
/// and no trailing backslash.
fn survives_the_command_line(arg: &str) -> bool {
    !arg.contains(['%', '"']) && !arg.chars().any(char::is_control) && !arg.ends_with('\\')
}

/// Stops a child that was started and cannot be used, or that reached the limit: its whole tree,
/// the ssh last. The push then ends at once (operator.md, What the laptop sends, step 4): nothing
/// waits for the terminated processes to finish ending, but for those that Windows refused to end, and
/// the 10 seconds of step 5 never apply after a kill. `false` when one of them may still run.
#[must_use = "`false` is a process that may still run, which has to be told or waited for"]
fn abandon(child: &mut Child) -> bool {
    platform::terminate_tree(child)
}

/// Stops `child` as the push stops its own ssh: on Windows its whole tree, `child` last, and no
/// other process, through the Windows API; on any other system `child` alone, waited for a moment.
/// On Windows the caller MUST still wait for `child` to finish ending, for a bounded time. `false`
/// when one of them may still run.
///
/// For a caller that starts an ssh of its own under a bound: the lease CLI's `touch` and `renew`
/// (docs/lease-api.md; E1.08-T01-S02, #0469).
#[must_use = "`false` is a process that may still run, which has to be told or waited for"]
pub fn end_process_tree(child: &mut Child) -> bool {
    platform::terminate_tree(child)
}

impl SshRun for SystemSsh {
    fn run(&self, args: &[&str], stdin: &[u8]) -> SshResult {
        if !args.iter().all(|arg| survives_the_command_line(arg)) {
            return SshResult::CouldNotStart;
        }
        let Ok(program) = agentspace_run::ssh_program_with(&self.ctx, &*self.lookup) else {
            return SshResult::CouldNotStart;
        };

        // The clock starts as the ssh does.
        let deadline = Instant::now() + self.limit;
        let Ok(mut child) = self.command(&program, args).spawn() else {
            return SshResult::CouldNotStart;
        };
        // Right after the spawn, before anything waits on it (D161 P1).
        agentspace_run::unthrottle_child(&child);
        let (Some(mut to_ssh), Some(mut from_ssh)) = (child.stdin.take(), child.stdout.take())
        else {
            // Nothing was written to it yet, and what is told is that the push did not start.
            let _ = abandon(&mut child);
            return SshResult::CouldNotStart;
        };
        // In caller mode the stderr is a pipe, read by a thread of its own from now on, so a full
        // pipe never stops the ssh. Dropped on any early return below, it stops reading at once.
        let Ok(relay) = self.relay(&mut child) else {
            // Nothing was written to it yet, and what is told is that the push did not start.
            let _ = abandon(&mut child);
            return SshResult::CouldNotStart;
        };

        // The stdout is read as it is written, so a chatty ssh never fills the pipe, and by a
        // thread that is not waited for after a kill.
        let (sent, received) = mpsc::channel::<Vec<u8>>();
        let reader = std::thread::Builder::new().spawn(move || {
            let mut bytes = Vec::new();
            let _ = from_ssh.read_to_end(&mut bytes);
            let _ = sent.send(bytes);
        });
        // The content is written, and stdin closed, by a thread too, so that a write that blocks
        // is cut off by the same limit. The copy it holds is zeroed when it is dropped. A write
        // that fails because the ssh has already exited is not an error here: the missing
        // confirmation reports it.
        let content = Zeroizing::new(stdin.to_vec());
        let writer = std::thread::Builder::new().spawn(move || {
            let _ = to_ssh.write_all(&content);
            drop(to_ssh);
        });
        if reader.is_err() || writer.is_err() {
            // Nothing was written to it yet, and what is told is that the push did not start.
            let _ = abandon(&mut child);
            return SshResult::CouldNotStart;
        }

        if !platform::wait_for_exit(&mut child, deadline) {
            // At the limit: the relay stops reading at once, a line still unread dropped, and the
            // ssh's whole tree is stopped, the ssh last. Nothing more is read and nothing recorded.
            if let Some(relay) = relay {
                relay.stop();
            }
            if abandon(&mut child) {
                return SshResult::TimedOut;
            }
            return SshResult::LeftRunning;
        }
        let Ok(status) = child.wait() else {
            return SshResult::CouldNotStart;
        };
        // The stdout ends only when every process holding its pipe has closed it, and one the
        // ssh started can outlive the ssh, so the wait is bounded.
        let stdout = received.recv_timeout(self.stdout_wait).unwrap_or_default();
        // Then what the stderr pipe already holds is passed on, so a failed push's last error
        // lines are not lost to a race with its exit, and nothing more is waited for.
        if let Some(relay) = relay {
            relay.drain();
        }
        SshResult::Exited {
            code: status.code().unwrap_or(-1),
            stdout,
        }
    }
}

/// One push to one host as the operator runs it, over a look-up of the environment (operator.md,
/// The token push). It never fails; returns how the push ended, so a test can see it.
///
/// - The seam variables are read through `lookup`: `AGENTSPACE_SSH_CMD`, when the ssh is about to
///   start, and `AGENTSPACE_TIMEZONE`, as the push works out its zone.
/// - The laptop's own zone is read from the system only when no override is set.
/// - `configure` is given the push's [`SystemSsh`] before it is used, for a test that shortens its
///   limits or gives its program a throwaway working folder ([`SystemSsh::with_limits`],
///   [`SystemSsh::with_command_setup`]). The operator passes none, and the ProxyCommand its relay
///   and [`SystemSsh::with_no_start`].
/// - `host` is the host's name ([`crate::parse_host_name`]: `<project>` on `linux/arm64`,
///   `<project>.<os>-<arch>` on any other platform), which keeps its own stamp
///   ([`crate::stamp_path_for`]) and never reads or writes another's (architect, 2026-11-20, for
///   v0.07-T02). A name that is not valid is refused with [`crate::BAD_HOST`], and nothing is read
///   or written.
///
/// A host not on Linux is given the laptop's Windows zone ID, or `AGENTSPACE_TIMEZONE`'s value in
/// its place, read only for it ([`crate::push_with_host_zone`]).
#[expect(
    clippy::too_many_arguments,
    reason = "Six say what is pushed and where, as for `push_with_host`, and a test gives its own of the other two"
)]
pub fn push_using_with_host(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    lookup: Arc<Lookup>,
    configure: &dyn Fn(SystemSsh) -> SystemSsh,
    host: &str,
) -> Outcome {
    let ssh = configure(SystemSsh::with_lookup(ctx, Arc::clone(&lookup)));
    let override_value = {
        let lookup = Arc::clone(&lookup);
        move || lookup(TIMEZONE_VAR).map(|v| v.to_string_lossy().into_owned())
    };
    let zone = || agentspace_zone::laptop_zone(override_value().as_deref());
    // A Windows host's zone (operator.md, The token push to a Windows host): the zone crate's rule,
    // its one copy, read afresh each time it is asked.
    let windows_zone = || agentspace_zone::laptop_windows_zone(override_value().as_deref());
    let seams = Seams {
        files: &SystemFiles,
        unprotect: &DpapiUnprotect,
        ssh: &ssh,
        zone: &zone,
    };
    push_with_host_zone(
        ctx,
        say,
        instance_id,
        alias,
        forced,
        &seams,
        host,
        &windows_zone,
    )
}

/// One token push to one host (operator.md, The token push), as `sync` runs it. **It never fails a
/// command:** every outcome is a warning through `say`, or nothing.
///
/// - `instance_id` is the instance's ID, which the stamp covers.
/// - `alias` is `up`'s `-Alias`, or the host's alias for `sync`.
/// - `forced` is `sync`'s push: due whatever the stamp says, and not stopped by
///   `AGENTSPACE_NESTED`. Unforced, a nested `up` (`ctx.nested`) does not push.
/// - `host` is the host's name, whose own stamp ([`crate::stamp_path_for`]) is the only one the
///   push reads and writes, its folder created if missing (architect, 2026-11-20, for v0.07-T02).
///
/// The Bot token is decrypted with DPAPI, sent on the ssh's stdin and nowhere else, and dropped
/// when the push ends. A panic anywhere in the push, which it is not meant to have, becomes the
/// "Could not send" warning rather than a failed command.
pub fn push_to_host(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    host: &str,
) {
    let lookup: Arc<Lookup> = Arc::new(|name| std::env::var_os(name));
    push_to_host_using(ctx, say, instance_id, alias, forced, host, lookup, &|ssh| {
        ssh
    });
}

/// [`push_to_host`] over an injectable look-up of the environment, as [`push_using_with_host`] is,
/// and with `configure` given the push's [`SystemSsh`] before it is used. It
/// never fails a command: a panic anywhere in the push, which it is not meant to have, becomes the
/// "Could not send" warning, and the returned [`Outcome`] is then `None`. `push_to_host` builds the
/// process's look-up and calls this, so a test reaches `host` through here.
#[expect(
    clippy::too_many_arguments,
    reason = "What `push_to_host` takes, in its order, and the environment and the ssh, which a test gives its own of"
)]
pub fn push_to_host_using(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    host: &str,
    lookup: Arc<Lookup>,
    configure: &dyn Fn(SystemSsh) -> SystemSsh,
) -> Option<Outcome> {
    let pushed = std::panic::catch_unwind(AssertUnwindSafe(|| {
        push_using_with_host(
            ctx,
            say,
            instance_id,
            alias,
            forced,
            lookup,
            configure,
            host,
        )
    }));
    match pushed {
        Ok(outcome) => Some(outcome),
        Err(_) => {
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| say.warning(COULD_NOT_SEND)));
            None
        }
    }
}

#[test]
fn the_push_sets_the_real_ssh_and_stdout_limits_before_any_test_override() {
    let root = tempfile::tempdir().unwrap();
    let ctx = Context {
        home: root.path().to_owned(),
        local_app_data: Some(root.path().to_owned()),
        system_root: root.path().to_owned(),
        nested: false,
    };
    let ssh = SystemSsh::with_lookup(&ctx, Arc::new(|_| None));
    assert_eq!(ssh.limit, Duration::from_secs(20));
    assert_eq!(ssh.stdout_wait, Duration::from_secs(10));
}

/// The caller-mode relay on a real child: a `.cmd` stand-in for ssh, named through the seam
/// variable and run in a throwaway folder (operator.md, The test seam; What the laptop sends,
/// step 2).
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::relay::StderrSink;
    use std::path::PathBuf;
    use std::sync::Mutex;

    const SECOND: Duration = Duration::from_secs(1);

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Capture {
        fn bytes(&self) -> Vec<u8> {
            self.0.lock().unwrap().clone()
        }
        fn relay(&self, diagnostic: bool) -> SshStderr {
            let sink: StderrSink = Arc::new(Mutex::new(self.clone()));
            SshStderr::Relay { sink, diagnostic }
        }
    }

    /// A stand-in ssh: a `.cmd` file of `body`'s lines, in a throwaway folder under %TEMP%.
    struct StandIn {
        dir: tempfile::TempDir,
        script: PathBuf,
    }

    impl StandIn {
        fn new(body: &[&str]) -> StandIn {
            let dir = tempfile::Builder::new()
                .prefix("agentspace-push-relay-")
                .tempdir()
                .expect("A throwaway folder");
            let script = dir.path().join("ssh-standin.cmd");
            let mut text = String::from("@echo off\r\n");
            for line in body {
                text.push_str(line);
                text.push_str("\r\n");
            }
            std::fs::write(&script, text).expect("The stand-in");
            StandIn { dir, script }
        }

        /// The push's ssh over the stand-in: its home, working folder and profile folders are the
        /// throwaway folder, and the system root is too, so that nothing can fall back to a real
        /// ssh.
        fn ssh(&self, stderr: SshStderr, limit: Duration, stdout_wait: Duration) -> SystemSsh {
            let home = self.dir.path().to_path_buf();
            let ctx = Context {
                home: home.clone(),
                local_app_data: Some(home.clone()),
                system_root: home.clone(),
                nested: false,
            };
            let script = self.script.clone().into_os_string();
            let lookup: Arc<Lookup> =
                Arc::new(move |name| (name == "AGENTSPACE_SSH_CMD").then(|| script.clone()));
            SystemSsh::with_lookup(&ctx, lookup)
                .with_limits(limit, stdout_wait)
                .with_command_setup(move |cmd| {
                    cmd.current_dir(&home)
                        .env("USERPROFILE", &home)
                        .env("HOME", &home)
                        .env("LOCALAPPDATA", &home)
                        .env("APPDATA", &home);
                })
                .with_stderr(stderr)
        }
    }

    const ARGS: [&str; 6] = [
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "BatchMode=yes",
        "agentspace",
        "true",
    ];

    /// A push whose ssh fails: a host key line, its nested ProxyCommand's ready line, an answer on
    /// stdout, and its last error line written just before it exits.
    const FAILING: [&str; 5] = [
        ">&2 echo Warning: Permanently added 'example' to the list of known hosts.",
        ">&2 echo The host is ready.",
        "echo answer",
        ">&2 echo ssh: the last error",
        "exit /b 255",
    ];

    #[test]
    fn the_nested_ready_line_is_dropped_and_a_failed_push_keeps_its_last_error_line() {
        let standin = StandIn::new(&FAILING);
        // Several runs, so that a race between the last line and the exit would show.
        for run in 0..5 {
            let out = Capture::default();
            let ssh = standin.ssh(out.relay(false), 20 * SECOND, 10 * SECOND);
            let result = ssh.run(&ARGS, b"content\n");
            assert_eq!(
                result,
                SshResult::Exited {
                    code: 255,
                    stdout: b"answer\r\n".to_vec()
                },
                "run {run}"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.bytes()),
                "Warning: Permanently added 'example' to the list of known hosts.\r\n\
                 ssh: the last error\r\n",
                "run {run}"
            );
        }
    }

    #[test]
    fn with_diagnostic_the_ready_line_passes_too() {
        let standin = StandIn::new(&FAILING);
        let out = Capture::default();
        let ssh = standin.ssh(out.relay(true), 20 * SECOND, 10 * SECOND);
        let result = ssh.run(&ARGS, b"content\n");
        assert!(matches!(result, SshResult::Exited { code: 255, .. }));
        assert_eq!(
            String::from_utf8_lossy(&out.bytes()),
            "Warning: Permanently added 'example' to the list of known hosts.\r\n\
             The host is ready.\r\n\
             ssh: the last error\r\n"
        );
    }

    #[test]
    fn at_the_limit_the_relay_stops_and_passes_nothing_more() {
        // The stand-in writes a line, then hangs in a child of its own, and would write another
        // after it. The limit's tree stop ends both processes.
        let standin = StandIn::new(&[
            ">&2 echo first",
            "\"%SystemRoot%\\System32\\PING.EXE\" -n 30 127.0.0.1 >nul",
            ">&2 echo after",
        ]);
        let out = Capture::default();
        let ssh = standin.ssh(out.relay(false), 2 * SECOND, 10 * SECOND);
        let started = Instant::now();
        let result = ssh.run(&ARGS, b"content\n");
        let took = started.elapsed();
        assert_eq!(result, SshResult::TimedOut);
        assert!(took >= 2 * SECOND && took < 6 * SECOND, "It took {took:?}");
        assert_eq!(out.bytes(), b"first\r\n");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(
            out.bytes(),
            b"first\r\n",
            "A line was passed on after the stop"
        );
    }

    #[test]
    fn a_full_pipe_never_stops_the_ssh() {
        // Far more than a pipe holds, which the ssh writes without waiting for anyone.
        let standin = StandIn::new(&[
            "for /L %%i in (1,1,3000) do (>&2 echo line %%i)",
            ">&2 echo The host is ready.",
            "exit /b 0",
        ]);
        let out = Capture::default();
        let ssh = standin.ssh(out.relay(false), 20 * SECOND, 10 * SECOND);
        let result = ssh.run(&ARGS, b"content\n");
        assert!(matches!(result, SshResult::Exited { code: 0, .. }));
        let want: String = (1..=3000).map(|i| format!("line {i}\r\n")).collect();
        let got = out.bytes();
        assert_eq!(got.len(), want.len(), "Not every line was passed on");
        assert_eq!(String::from_utf8_lossy(&got), want);
    }
}

/// `AGENTSPACE_NO_START` for the push's ssh (D172 K3), on a real child that says which of the two
/// variables it was given. No script file is made: the program is the system's own shell.
#[cfg(test)]
mod no_start {
    use super::*;

    /// What the push's ssh sees of `AGENTSPACE_NO_START` and `AGENTSPACE_NESTED`, with a child that
    /// prints each, or an empty string in its place when it is unset.
    fn seen(configure: impl Fn(SystemSsh) -> SystemSsh) -> (String, String) {
        let home = std::env::temp_dir().join("agentspace-push-no-such-home");
        let ctx = Context {
            home: home.clone(),
            local_app_data: None,
            system_root: home.clone(),
            nested: false,
        };
        #[cfg(windows)]
        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"))
            .join("System32")
            .join("cmd.exe");
        #[cfg(not(windows))]
        let shell = std::path::PathBuf::from("/bin/sh");
        let of = |name: &str| {
            let program = shell.clone().into_os_string();
            let lookup: Arc<Lookup> =
                Arc::new(move |asked| (asked == "AGENTSPACE_SSH_CMD").then(|| program.clone()));
            let home = home.clone();
            // A test's setup, which the method MUST add to and not replace. It removes a variable
            // the test's own process may have been given.
            let ssh = SystemSsh::with_lookup(&ctx, lookup).with_command_setup(move |cmd| {
                cmd.env_remove(NO_START_VAR)
                    .env("USERPROFILE", &home)
                    .env("HOME", &home)
                    .env("SETUP_RAN", "1");
            });
            let ssh = configure(ssh);
            let command = if cfg!(windows) {
                format!("set {name}")
            } else {
                // With no quote, which the push refuses in an argument: an unset name is no word.
                format!("test ${{{name}:+set}} && echo {name}=${name}")
            };
            let flag = if cfg!(windows) { "/c" } else { "-c" };
            match ssh.run(&[flag, &command], b"content\n") {
                // `set <name>` with none set, and `test`, exit non-zero, and their stdout is empty.
                SshResult::Exited { stdout, .. } => {
                    String::from_utf8(stdout).unwrap().trim().to_string()
                }
                other => panic!("The child did not run to its end: {other:?}"),
            }
        };
        assert_eq!(of("SETUP_RAN"), "SETUP_RAN=1");
        (of(NO_START_VAR), of("AGENTSPACE_NESTED"))
    }

    #[test]
    fn a_push_s_ssh_has_no_start_only_when_asked_for_and_is_nested_either_way() {
        let nested = "AGENTSPACE_NESTED=1".to_string();
        // A person's `up` and `sync` ask for nothing.
        assert_eq!(seen(|ssh| ssh), (String::new(), nested.clone()));
        // The ProxyCommand's push, in either order with its other choice.
        let with = (format!("{NO_START_VAR}=1"), nested);
        assert_eq!(NO_START_VAR, "AGENTSPACE_NO_START");
        assert_eq!(seen(SystemSsh::with_no_start), with);
        assert_eq!(
            seen(|ssh| ssh.with_no_start().with_stderr(SshStderr::Inherit)),
            with
        );
    }
}

/// [`SystemSsh::with_no_proof`], on the command as it is made: no program is started.
#[cfg(test)]
mod no_proof {
    use super::*;

    #[test]
    fn the_option_is_given_first_and_only_when_it_is_asked_for() {
        let home = std::env::temp_dir().join("agentspace-push-no-such-home");
        let ctx = Context {
            home: home.clone(),
            local_app_data: None,
            system_root: home,
            nested: false,
        };
        let args_of = |ssh: SystemSsh| -> Vec<String> {
            ssh.command(
                Path::new("ssh"),
                &["-o", "BatchMode=yes", "an-alias", "true"],
            )
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
        };
        let own = ["-o", "BatchMode=yes", "an-alias", "true"];
        assert_eq!(args_of(SystemSsh::new(&ctx)), own);
        assert_eq!(args_of(SystemSsh::new(&ctx).with_no_start()), own);
        let asked = args_of(SystemSsh::new(&ctx).with_no_proof());
        assert_eq!(asked[..2], ["-o", "SetEnv=AGENTSPACE_NO_PROOF=1"]);
        assert_eq!(asked[2..], own);
    }
}

/// D161 P2 for the push's ssh: it is started here, not through `agentspace-run`, so its own start
/// MUST turn execution-speed throttling off right after the spawn (D161 P1). A runtime check would
/// need a stand-in ssh that reads its own throttling state and takes the push's arguments, and no
/// such program can be started here cheaply; `agentspace-run`'s tests show the call itself working
/// on a running child, so this checks that the call follows the spawn.
#[cfg(test)]
mod start_shape {
    /// The markers that start test code. The first of them in a source ends the code the check
    /// reads.
    const TEST_MARKERS: [&str; 2] = ["#[cfg(test)]", "#[cfg(all(test"];

    /// `source`'s code: everything before the first of [`TEST_MARKERS`], or the whole source. The
    /// count of spawns and the scan for throttled starts MUST both read this, so that a spawn a
    /// marker hides is hidden from both, and the count then fails.
    fn code(source: &str) -> &str {
        let end = TEST_MARKERS
            .iter()
            .filter_map(|marker| source.find(marker))
            .min()
            .unwrap_or(source.len());
        &source[..end]
    }

    /// What the check finds wrong in `source`, empty when it passes: a count of `.spawn()` in its
    /// [`code`] other than exactly 1, which is how a spawn hidden behind a test marker above it
    /// shows (the scan alone would pass over it), and each start [`throttled_starts`] finds.
    fn start_shape_faults(source: &str) -> Vec<String> {
        let mut faults = Vec::new();
        let spawns = code(source).matches(".spawn()").count();
        if spawns != 1 {
            faults.push(format!(
                "{spawns} spawns before the first test marker, where 1 is expected: a start was \
                 added, or a test marker above the one start hides it; check each start"
            ));
        }
        faults.extend(
            throttled_starts(source)
                .into_iter()
                .map(|line| format!("A start left throttled: {}", line.trim())),
        );
        faults
    }

    /// The lines of `source`'s [`code`] that start a program without turning throttling off right
    /// after: a `.status()` or `.output()`, which waits before anything can be set, or a
    /// `.spawn()` with no `agentspace_run::unthrottle_child(` within the 4 lines after it. Pure, so
    /// that planted sources can show that it finds one.
    fn throttled_starts(source: &str) -> Vec<&str> {
        let lines: Vec<&str> = code(source).lines().collect();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.trim_start().starts_with("//"))
            .filter(|(i, line)| {
                if line.contains(".status()") || line.contains(".output()") {
                    return true;
                }
                line.contains(".spawn()")
                    && !lines[i + 1..(i + 5).min(lines.len())]
                        .iter()
                        .any(|after| after.contains("agentspace_run::unthrottle_child("))
            })
            .map(|(_, line)| *line)
            .collect()
    }

    #[test]
    fn the_push_s_ssh_has_throttling_turned_off_right_after_its_spawn() {
        assert_eq!(
            start_shape_faults(include_str!("system.rs")),
            Vec::<String>::new(),
            "The push's ssh is no longer the one start here, or is left throttled"
        );
    }

    #[test]
    fn a_test_marker_above_the_spawn_fails_the_check() {
        let spawn = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nagentspace_run::unthrottle_child(&child);\n";
        assert_eq!(start_shape_faults(spawn), Vec::<String>::new());
        for marker in ["#[cfg(test)]", "#[cfg(all(test, windows))]"] {
            let hidden = format!("{marker}\nfn helper() {{}}\n{spawn}");
            assert_eq!(
                throttled_starts(&hidden),
                Vec::<&str>::new(),
                "The scan alone passes over the hidden spawn: {hidden:?}"
            );
            assert_eq!(start_shape_faults(&hidden).len(), 1, "{hidden:?}");
        }
        let two = format!("{spawn}{spawn}");
        assert_eq!(start_shape_faults(&two).len(), 1, "{two:?}");
    }

    #[test]
    fn the_start_check_finds_planted_starts_left_throttled() {
        let missing = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nlet a = 1;\nlet b = 2;\nagentspace_run::unthrottle_child(&child);\n";
        assert_eq!(throttled_starts(missing).len(), 1);
        for planted in ["let s = cmd.status();\n", "let o = cmd.output();\n"] {
            assert_eq!(throttled_starts(planted).len(), 1, "{planted:?}");
        }
        let fine = "let Ok(mut child) = cmd.spawn() else {\n    return x;\n};\nagentspace_run::unthrottle_child(&child);\n// cmd.status()\nstd::thread::spawn(|| {});\n#[cfg(test)]\nmod tests { fn t() { c.status(); } }\n";
        assert_eq!(throttled_starts(fine), Vec::<&str>::new());
    }
}
