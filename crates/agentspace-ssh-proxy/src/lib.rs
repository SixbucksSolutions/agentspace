//! The ProxyCommand, `agentspace-ssh-proxy.exe` (docs/operator.md, The ProxyCommand; What a caller
//! sees; D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! ssh runs the ProxyCommand in place of a TCP connection and talks SSH over its standard input
//! and output, so **nothing but the tunnel MUST write to standard output**, and nothing before
//! the tunnel MUST read standard input. Everything the ProxyCommand says goes to standard error,
//! in caller mode ([`agentspace_operator::Printer`] with [`Mode::Caller`]): the caller's progress
//! lines, the caller's failure lines, and no backend text unless `AGENTSPACE_DIAGNOSTIC` is set.
//!
//! # What it does, in order (operator.md, The ProxyCommand)
//!
//! 1. Refuses a second argument, `agentspace: agentspace-ssh-proxy.exe takes at most one argument,
//!    the SSH host alias.`, exit 1. The alias is checked exactly as `up -Alias <alias>` checks
//!    it, before anything starts.
//! 2. Puts the Session Manager plugin's folder and the AWS CLI's folder first on `PATH`, in that
//!    order ([`proxy_path`]).
//! 3. Finds the host from the argument ([`host`]: no argument is refused, D128;
//!    `agentspace-host.<host name>` is that host, by its project and platform; a lease alias is
//!    looked up in the lease state file, read without its lock, and then the `ready` host of its
//!    record's project on its record's platform; an alias no lease record has, a lease alias whose
//!    lease is not `ready`, or any argument while the lease state file cannot be read or is not
//!    valid, is refused with exit 1 before the host registry is read, #0229 and D128, and a
//!    `ready` lease with no `ready` host on its platform is refused once the registry is read, on
//!    every platform, D91, pin P13 of v0.12-T01 and D128), then picks the host's platform seam
//!    with `agentspace_platforms::for_platform` ([`platform_of`]), then runs `up`'s steps on that
//!    host in its own process, in caller mode (D42): the instance ID from the host's record in the
//!    host registry or its stack, the start-and-wait step of `agentspace-box`, which starts a host
//!    that is not running only for a lease live at that moment, or for a nested connection, and
//!    never while `AGENTSPACE_NO_START` is set ([`gate`]; D171 G1 and G2), which leaves a line in
//!    `start.log` for each start ([`agentspace_operator::LoggedStart`]; D171 G3), and which does not
//!    wait again for the running instance that the command which started this connection has already
//!    found ready (`AGENTSPACE_READY_INSTANCE`, read only when nested; `known_ready`; D172 K13),
//!    and, unless
//!    `AGENTSPACE_NESTED` was set as the program started, the token push of `agentspace-push` over
//!    the alias, with that host's push stamp (D50). The push's ssh is given
//!    `AGENTSPACE_NO_START=1`, so the push never starts the host again, and asks the host for no
//!    proof of life, which is the connection's own to give ([`push_ssh`]; D252 A13). Anything
//!    they write to standard output goes to standard error. The push decides by its stamp alone,
//!    so a start of the host makes it due no more than any other connection does (#0167). Its
//!    ssh's stderr is relayed to the ProxyCommand's standard error line by line, with its nested
//!    ProxyCommand's `The host is ready.` dropped unless `AGENTSPACE_DIAGNOSTIC` is set
//!    ([`push_stderr`]; operator.md, What the laptop sends, step 2).
//! 4. A failure of step 3 is exit 1, and no tunnel.
//! 5. Reads that host's instance ID from its record again. A registry or a record that cannot be
//!    read here is not a failure when step 3 has the ID: the connection uses the one it read
//!    (operator.md, The host registry, as the operator uses it).
//! 6. Runs the tunnel ([`tunnel`]) with its own standard input and output and exits with its code.
//!    Before it starts, and before a failure exits, a console on standard error is left with the
//!    output mode ssh needs (What it MUST NOT do: "Leave the console broken"; Q17).
//!
//! **The program reads its environment once**, in `main`, into an [`Env`]. Every program it starts
//! gets its environment through `agentspace-run`'s `prepare_child_env`: every `*_POSIX_FD_STATE`
//! variable removed, `AGENTSPACE_NESTED` set to `1`, and `AGENTSPACE_READY_INSTANCE` removed. **The
//! ProxyCommand MUST NOT note a ready instance**: that is the operator's own wait's (D172 K13), so
//! its token push's connection waits as it always did.

#![deny(unsafe_code)]

pub mod gate;
pub mod host;
// The Windows calls, and the only module with `unsafe` (the Windows one, `win.rs`). On any other
// system `other.rs` stands in, which is NOT THE CONTRACT'S: it exists so that the crate builds and
// its portable logic is tested on Linux.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Windows has no safe call for the standard output handle, the console's mode or the process's own PATH"
)]
#[path = "win.rs"]
mod platform;
#[cfg(not(windows))]
#[path = "other.rs"]
mod platform;
pub mod tunnel;

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::sync::{Arc, Mutex};

use agentspace_box::{Clock, SystemClock, start_and_wait_known_ready_on};
use agentspace_hosts::{Host, StartProgram, host_for_keyed};
use agentspace_operator::{LoggedStart, Parsed, Printer, context_from, diagnostic_from, parse};
use agentspace_operator_api::{Aws, CallerFailure, Context, Failure, HostPlatform, Mode, Say};
use agentspace_push::{Lookup, NO_START_VAR, SshStderr, StderrSink, SystemSsh, push_to_host_using};
use agentspace_run::{READY_INSTANCE_VAR, Runner};

pub use agentspace_operator::COULD_NOT_REACH;
pub use host::{HOST_ALIAS_PREFIX, HostCache};

/// The program's file name, which the second-argument refusal names (operator.md, The programs).
pub const PROGRAM_NAME: &str = "agentspace-ssh-proxy.exe";
/// The Session Manager plugin's folder, first on `PATH` (operator.md, The ProxyCommand, step 2).
pub const PLUGIN_FOLDER: &str = r"C:\Program Files\Amazon\SessionManagerPlugin\bin";
/// The AWS CLI's folder, second on `PATH`.
pub const AWS_FOLDER: &str = r"C:\Program Files\Amazon\AWSCLIV2";

/// The variables the program reads, once, as it starts (operator.md, Environment variables).
/// `AWS_CONFIG_FILE` and `HOME`, with `USERPROFILE`, find the AWS CLI's settings file, which the
/// runner looks in for the Run Command profile (D195 R3).
const NAMES: [&str; 14] = [
    "USERPROFILE",
    "LOCALAPPDATA",
    "SystemRoot",
    "AGENTSPACE_NESTED",
    NO_START_VAR,
    READY_INSTANCE_VAR,
    "AGENTSPACE_STATE_DIR",
    "AGENTSPACE_DIAGNOSTIC",
    "AGENTSPACE_AWS_CMD",
    "AGENTSPACE_SSH_CMD",
    "AGENTSPACE_SCP_CMD",
    "AGENTSPACE_TIMEZONE",
    "AWS_CONFIG_FILE",
    "HOME",
];

/// The environment the program reads once, as it starts. A library below it reads none but through
/// this, so that the rest of the program never reads the process's environment again.
#[derive(Clone, Default)]
pub struct Env {
    vars: HashMap<String, OsString>,
}

/// Names the variables and never shows a value (AGENTS.md: a captured environment's values MUST
/// NOT be printed, logged or formatted).
impl std::fmt::Debug for Env {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&str> = self.vars.keys().map(String::as_str).collect();
        names.sort_unstable();
        f.debug_struct("Env").field("names", &names).finish()
    }
}

impl Env {
    /// The process's own environment: the variables the program reads, and `PATH`. A variable that
    /// is unset is absent.
    pub fn from_process() -> Env {
        let mut vars = HashMap::new();
        for name in NAMES.iter().copied().chain(["PATH"]) {
            if let Some(value) = std::env::var_os(name) {
                vars.insert(name.to_string(), value);
            }
        }
        Env { vars }
    }

    /// An environment of exactly these variables, for a test.
    pub fn from_pairs<I, K, V>(pairs: I) -> Env
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<OsString>,
    {
        Env {
            vars: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }

    /// A variable's value, or `None` when it is unset.
    pub fn get(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).cloned()
    }

    fn set(&mut self, name: &str, value: OsString) {
        self.vars.insert(name.to_string(), value);
    }
}

/// The `PATH` step 2 gives: the Session Manager plugin's folder and the AWS CLI's folder, in that
/// order, each followed by `;`, then `PATH` as it was (gap FB-10).
pub fn proxy_path(old: Option<&OsStr>) -> OsString {
    let mut path = OsString::from(format!("{PLUGIN_FOLDER};{AWS_FOLDER};"));
    if let Some(old) = old {
        path.push(old);
    }
    path
}

/// The refusal of a second argument (operator.md, The ProxyCommand, step 1).
pub fn second_argument_refusal() -> String {
    format!("agentspace: {PROGRAM_NAME} takes at most one argument, the SSH host alias.")
}

/// Checks `alias` exactly as `up -Alias <alias>` does (operator.md, Command line): the failure is
/// the operator's own `-Alias` message, whatever the alias.
///
/// The operator's parser reads an argument after `-Alias` as the alias, except help, so an alias
/// that starts with `-` (which `-Alias` refuses whatever follows) is checked as a stand-in that
/// the rule refuses for another reason, and gives the same message. The line is given a `-Host`
/// after the alias, which `up` needs (D128) and which no `-Alias` check reads, so only the alias
/// decides.
pub fn check_alias(alias: &str) -> Result<(), Failure> {
    let probe = if alias.starts_with('-') { "!" } else { alias };
    let line = ["up", "-Alias", probe, "-Host", "p"].map(str::to_string);
    match parse(&line) {
        Parsed::Failure(message) => Err(Failure {
            message,
            caller: CallerFailure::Same,
        }),
        _ => Ok(()),
    }
}

/// The ProxyCommand's standard error, shared by its printer and its token push's relay, so that
/// each write reaches it whole and the two keep their order.
#[derive(Clone)]
struct SharedStderr(Arc<Mutex<Box<dyn Write + Send>>>);

impl Write for SharedStderr {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut out = self.0.lock().unwrap_or_else(|e| e.into_inner());
        out.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).flush()
    }
}

/// Where the caller-mode token push sends its ssh's stderr (operator.md, What the laptop sends,
/// step 2; #0167): a pipe whose lines reach `stderr` as they arrive, the nested ProxyCommand's
/// `The host is ready.` dropped, and nothing dropped when `diagnostic`, `AGENTSPACE_DIAGNOSTIC`
/// as the program started, is set. Never the operator's inherited stderr, and never the null
/// device. A person's `up`, `up -Host` and `sync` do not come here: they keep the default,
/// [`SshStderr::Inherit`].
pub fn push_stderr(stderr: StderrSink, diagnostic: bool) -> SshStderr {
    SshStderr::Relay {
        sink: stderr,
        diagnostic,
    }
}

/// The ProxyCommand's own choices for its token push's ssh: its stderr goes to `stderr`
/// ([`push_stderr`]), and it is given `AGENTSPACE_NO_START=1`. That ssh is nested, so without the
/// variable its ProxyCommand would start a host released during the push (D172 K3). It asks the host
/// for no proof of life too, since a connection that asked for none MUST NOT give any by its push
/// (D252 A13), and one that opens a session stamps the host itself.
pub fn push_ssh(ssh: SystemSsh, stderr: &SshStderr) -> SystemSsh {
    ssh.with_stderr(stderr.clone())
        .with_no_start()
        .with_no_proof()
}

/// The instance the command that started this connection has already started and waited for
/// (`AGENTSPACE_READY_INSTANCE`; operator.md, Starting a host and waiting for it, step 2; D171 G7,
/// D172 K13). **It is read only when the connection is nested**, so a value a person's shell holds
/// means nothing. An empty value is an unset one, and one that is not text names no instance. Its
/// value MUST NOT be printed.
fn known_ready(ctx: &Context, env: &Env) -> Option<String> {
    if !ctx.nested {
        return None;
    }
    let id = env.get(READY_INSTANCE_VAR)?.into_string().ok()?;
    (!id.is_empty()).then_some(id)
}

/// Prints a failure as a caller sees it: the caller's line, then, only under
/// `AGENTSPACE_DIAGNOSTIC`, the person's message after it.
fn report(say: &Printer, failure: &Failure) {
    say.failure(failure);
    if failure.caller != CallerFailure::Same {
        say.detail(&failure.message);
    }
}

/// `up`'s steps in caller mode (operator.md, up; What a caller sees) on `host`: the start-and-wait
/// step, which reads the instance ID from the host's record or its stack, and the token push with
/// the host's own stamp unless this is a nested `up`. Returns the instance ID once the host is
/// ready. A host that is not running is started only as [`gate::LiveLeaseGate`] allows.
///
/// The push is unforced whether or not the host was started: its stamp alone decides whether it
/// is due (operator.md, The stamp; #0167). Its ssh's stderr goes to `push_stderr`.
fn up(
    ctx: &Context,
    say: &dyn Say,
    alias: &str,
    host: &Host,
    platform: &dyn HostPlatform,
    env: &Arc<Env>,
    push_stderr: &SshStderr,
) -> Result<String, Failure> {
    let lookup_env = Arc::clone(env);
    let runner = Runner::with_lookup(ctx.clone(), move |name| lookup_env.get(name));
    up_over(
        ctx,
        say,
        &runner,
        &SystemClock::new(),
        &host::SystemLeaseClock::new(),
        alias,
        host,
        platform,
        env,
        push_stderr,
    )
}

/// [`up`] over `aws`, `clock` and `lease_clock`, which the program gives as its AWS CLI runner and
/// the real clocks, and a test as its own. `lease_clock` is the one the gate reads the leases by.
///
/// `alias` is the one the connection was made through, which the token push connects with. **The
/// start-and-wait step is given the host's own operator alias instead**, `agentspace-host.<project>`,
/// or `agentspace-host.<project>.<os>-<arch>` off `linux/arm64`, which its deadline's hint names
/// (operator.md, Starting a host and waiting for it, "At the deadline"; D144 C1): a lease alias
/// MUST NOT reach it, and under `AGENTSPACE_DIAGNOSTIC` [`report`] prints that hint as it stands.
#[expect(
    clippy::too_many_arguments,
    reason = "What `up` takes, and the AWS CLI and the two clocks, which a test gives its own of"
)]
fn up_over(
    ctx: &Context,
    say: &dyn Say,
    aws: &dyn Aws,
    clock: &dyn Clock,
    lease_clock: &dyn host::LeaseClock,
    alias: &str,
    host: &Host,
    platform: &dyn HostPlatform,
    env: &Arc<Env>,
    push_stderr: &SshStderr,
) -> Result<String, Failure> {
    let cache = HostCache::new(&ctx.home, host);
    // Step 1a (operator.md, up; D138, O1; #0342): the host's `provision.lock` is tried, without
    // waiting, before a stopped host is started, so a connection made while a provisioning run or
    // a resize holds it never restarts the host the run just stopped. The ProxyCommand's own `up`
    // makes the try, as `operator up` does; the shared step below never does, since a
    // provisioning run's own start runs there under its lock.
    agentspace_operator::refuse_while_a_run_holds_the_lock(
        aws,
        host.region(),
        &ctx.home,
        &host.key(),
        &cache,
        &host.stack,
    )?;
    // The start-and-wait step on the host's own platform: its patch check, sent through its own
    // Session Manager document, and its phase message and deadline (operator.md, The platform
    // seam). A platform whose patch check fails ends the step before any call. Its deadline names
    // the host's own operator alias, never the connection's (D144 C1). The gate is asked about a
    // host that is not running, each time from a fresh read of the lease records (D171 G1).
    let gate = gate::LiveLeaseGate::new(ctx, env, alias, host.key(), say, lease_clock);
    // Each start it allows leaves a line in `start.log` (D171 G3).
    let gate = LoggedStart::new(
        ctx,
        &host.key(),
        StartProgram::SshProxy,
        host::alias_kind(alias),
        &gate,
    );
    // A nested connection does not wait again for the instance its command has found ready.
    let ready = known_ready(ctx, env);
    let id = start_and_wait_known_ready_on(
        aws,
        host.region(),
        say,
        clock,
        &cache,
        &host.stack,
        &host.key().operator_alias(),
        platform,
        &gate,
        ready.as_deref(),
    )?;
    if !ctx.nested {
        let lookup_env = Arc::clone(env);
        let lookup: Arc<Lookup> = Arc::new(move |name| lookup_env.get(name));
        // Every host has a stamp of its own, under its host name, which carries its platform (D50,
        // D91, D128).
        let push_host = push_host_name(host);
        // The push never fails a command; a panic in it is the "Could not send" warning, which
        // `push_to_host_using` says itself.
        let _ = push_to_host_using(ctx, say, &id, alias, false, &push_host, lookup, &|ssh| {
            push_ssh(ssh, push_stderr)
        });
    }
    Ok(id)
}

/// Step 3's lookup of the host, before `up`'s steps start anything (operator.md, From the
/// ProxyCommand): the context, then a lease alias's lease, so that a lease that is not `ready`, or
/// an argument of lease alias form while the lease records cannot be read, is refused before the
/// host registry is read and before anything is started (#0229; pin P21). Then the registry is
/// read for every argument, so one that is not valid fails here, and the host is chosen from it.
fn find_host(
    alias: Option<&str>,
    env: &Env,
    say: &dyn Say,
    clock: &dyn host::LeaseClock,
) -> Result<(Context, Host), Failure> {
    let ctx = context_from(&|name| env.get(name))?;
    let state_dir = host::state_dir(env.get("AGENTSPACE_STATE_DIR"), &ctx.home);
    let lease = host::lease_key(alias, &state_dir, say, clock)?;
    let hosts = agentspace_hosts::read(&ctx.home)
        .map_err(|error| host::registry_failure(&ctx.home, &error))?;
    let found = host::choose(alias, &hosts, lease.as_ref())?.clone();
    Ok((ctx, found))
}

/// The platform seam of `host`, by its record's platform and through
/// `agentspace_platforms::for_platform` alone (D101's change at T03's start). A record whose
/// platform agentspace does not support fails as a failed `up` does in caller mode, before anything
/// is started. **For the dev lead:** operator.md gives no text for that record, which only a
/// person's edit of the registry makes (a writer adds a record only for a supported platform); the
/// detail line here is this story's reading.
pub fn platform_of(host: &Host) -> Result<&'static dyn HostPlatform, Failure> {
    agentspace_platforms::for_platform(host.platform()).ok_or_else(|| Failure {
        message: format!(
            "agentspace: The host registry's record for {} names a platform agentspace does not support.",
            host.project
        ),
        caller: CallerFailure::CouldNotReach,
    })
}

/// The host name the push to `host` keeps its stamp under: the host's folder name, `<project>` on
/// `linux/arm64` and `<project>.<os>-<arch>` on any other platform (D50, D91, D128; pin P3 of
/// v0.12-T03). So two hosts of one project on two platforms never share a stamp.
pub fn push_host_name(host: &Host) -> String {
    host.key().folder_name()
}

/// Steps 1 to 6. `Ok` is the exit code, which is the tunnel's.
fn proxy(
    args: &[OsString],
    mut env: Env,
    say: &Printer,
    diagnostic: bool,
    push_stderr: &SshStderr,
) -> Result<i32, Failure> {
    // Step 1.
    if args.len() > 1 {
        return Err(Failure {
            message: second_argument_refusal(),
            caller: CallerFailure::Same,
        });
    }
    let alias = args.first().map(|a| a.to_string_lossy().into_owned());
    // The alias is checked before anything starts: `up`'s check is the gate before any ssh.
    if let Some(alias) = &alias {
        check_alias(alias)?;
    }

    // Step 2. The tunnel's own command is given the path too, so a system whose process
    // environment cannot be changed still starts it right.
    let path = proxy_path(env.get("PATH").as_deref());
    platform::set_path(&path);
    env.set("PATH", path.clone());

    // Steps 3 to 5, with standard output sent to standard error. The host is found after the alias
    // check.
    let (ctx, found) = find_host(alias.as_deref(), &env, say, &host::SystemLeaseClock::new())?;
    let seam = platform_of(&found)?;
    let env = Arc::new(env);
    let mut stdout_guard = platform::StdoutGuard::new();
    let read_id = up(
        &ctx,
        say,
        // `find_host` refuses no argument (D128), so the alias is always given here.
        alias.as_deref().unwrap_or_default(),
        &found,
        seam,
        &env,
        push_stderr,
    )?;
    // Step 5: the record's own ID, which the tunnel MUST target, the record being the host's by its
    // project and platform (D91). Architect's to confirm: when the registry or the record cannot
    // give one here, such as after a write of `up`'s that failed (which does not fail the
    // connection), the ID `up` read is used rather than a failure.
    let id = agentspace_hosts::read(&ctx.home)
        .ok()
        .and_then(|now| host_for_keyed(&now, &found.key()).and_then(|h| h.instance_id.clone()))
        .unwrap_or(read_id);
    // The tunnel's standard output is the ProxyCommand's own.
    stdout_guard
        .restore()
        .map_err(|error| stdout_not_back(&error))?;

    // Step 6.
    let program = tunnel::resolve(env.get(tunnel::AWS_VAR).as_deref())?;
    // The ProxyCommand's own work ends here: a console on stderr gets the output mode ssh needs
    // before the tunnel starts (What it MUST NOT do).
    platform::repair_console();
    // The tunnel is started in the host's own region, its record's (D183 R2).
    let code = tunnel::run(&program, found.region(), &id, &path, diagnostic)?;
    if code != 0 {
        say.failure(&Failure {
            message: tunnel::CONNECTION_FAILED.to_string(),
            caller: CallerFailure::Same,
        });
    }
    Ok(code)
}

/// Step 5's failure when the ProxyCommand's own standard output cannot be put back. The tunnel's
/// bytes would then go to standard error, and ssh would wait for them without a word.
fn stdout_not_back(error: &std::io::Error) -> Failure {
    Failure {
        message: format!(
            "agentspace: The connection was not started: the program's own standard output could not \
             be put back: {error}"
        ),
        caller: CallerFailure::Same,
    }
}

/// The whole program: `args` are its arguments without its own name, `env` the environment read
/// as it started, and `stderr` where every message goes. Returns the exit code: the tunnel's, or
/// 1 for any failure before it.
///
/// It runs `up`'s steps for real, starts the tunnel with the process's own standard input and
/// output, and, on Windows, changes the process's `PATH`, so a test runs the program, and does
/// not call this in its own process.
pub fn run(args: &[OsString], env: Env, stderr: Box<dyn Write + Send>) -> i32 {
    let diagnostic = diagnostic_from(&|name| env.get(name));
    // The printer and the token push's relayed ssh stderr write to the same stream.
    let stderr = Arc::new(Mutex::new(stderr));
    let say = Printer::new(
        Mode::Caller,
        false,
        diagnostic,
        Box::new(SharedStderr(Arc::clone(&stderr))),
    );
    let relay = push_stderr(stderr, diagnostic);
    match proxy(args, env, &say, diagnostic, &relay) {
        Ok(code) => code,
        Err(failure) => {
            report(&say, &failure);
            platform::repair_console();
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    /// Runs the program in process. Every case here fails before step 2; even so, the home is a
    /// throwaway one, every seam variable names a program that does not exist (so nothing can
    /// fall back to a real one), and `SystemRoot` is unset, so the home check stops anything that
    /// got past the arguments.
    fn go(args: &[&str]) -> (i32, String) {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let home =
            std::env::temp_dir().join(format!("agentspace-ssh-proxy-lib-{}", std::process::id()));
        let missing = home.join("no-such-program.cmd");
        let env = Env::from_pairs([
            ("USERPROFILE", home.clone().into_os_string()),
            ("HOME", home.clone().into_os_string()),
            ("LOCALAPPDATA", home.clone().into_os_string()),
            ("APPDATA", home.into_os_string()),
            ("AGENTSPACE_AWS_CMD", missing.clone().into_os_string()),
            ("AGENTSPACE_SSH_CMD", missing.clone().into_os_string()),
            ("AGENTSPACE_SCP_CMD", missing.into_os_string()),
            ("AGENTSPACE_TIMEZONE", OsString::from("America/New_York")),
        ]);
        let cap = Capture::default();
        let code = run(&args, env, Box::new(cap.clone()));
        (code, cap.text())
    }

    const ALIAS_TEXT: &str = "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'.\n";

    #[test]
    fn a_standard_output_that_is_not_put_back_says_so_and_why() {
        let failure = stdout_not_back(&std::io::Error::other("no"));
        assert_eq!(
            failure.message,
            "agentspace: The connection was not started: the program's own standard output could \
             not be put back: no"
        );
        assert!(matches!(failure.caller, CallerFailure::Same));
    }

    #[test]
    fn a_second_argument_is_refused_before_anything_else() {
        let (code, err) = go(&["a/b", "extra"]);
        assert_eq!(code, 1);
        assert_eq!(
            err,
            "agentspace: agentspace-ssh-proxy.exe takes at most one argument, the SSH host alias.\n"
        );
        // Two arguments are refused whatever they are, a bad alias among them.
        let (code, err) = go(&["-Fx", ""]);
        assert_eq!(code, 1);
        assert!(err.contains("takes at most one argument"), "{err}");
    }

    #[test]
    fn a_bad_alias_fails_with_the_alias_message_whatever_it_is() {
        for bad in [
            "-Fx", "", "a b", "a/b", "a;b", "-h", "--help", "-Quiet", "a\nb", "é",
        ] {
            let (code, err) = go(&[bad]);
            assert_eq!((code, err.as_str()), (1, ALIAS_TEXT), "{bad:?}");
        }
    }

    #[test]
    fn a_good_alias_passes_the_check() {
        for good in ["agentspace", "conformance-proxy-alias", "dev.box_1-x", "up"] {
            assert_eq!(check_alias(good), Ok(()), "{good}");
        }
    }

    #[test]
    fn the_two_folders_come_first_on_path_in_order() {
        let path = proxy_path(Some(OsStr::new("old1;old2")));
        assert_eq!(
            path,
            OsString::from(
                r"C:\Program Files\Amazon\SessionManagerPlugin\bin;C:\Program Files\Amazon\AWSCLIV2;old1;old2"
            )
        );
        assert_eq!(
            proxy_path(None),
            OsString::from(
                r"C:\Program Files\Amazon\SessionManagerPlugin\bin;C:\Program Files\Amazon\AWSCLIV2;"
            )
        );
    }

    #[test]
    fn the_push_relays_its_ssh_stderr_and_drops_nothing_only_under_diagnostic() {
        let cap = Capture::default();
        for diagnostic in [false, true] {
            let sink: StderrSink = Arc::new(Mutex::new(cap.clone()));
            let choice = push_stderr(sink, diagnostic);
            assert!(
                matches!(choice, SshStderr::Relay { diagnostic: d, .. } if d == diagnostic),
                "{choice:?}"
            );
        }
    }

    #[test]
    fn the_printer_and_the_relay_share_one_stream() {
        let cap = Capture::default();
        let shared: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(Box::new(cap.clone())));
        let mut printer_side = SharedStderr(Arc::clone(&shared));
        printer_side.write_all(b"one\n").unwrap();
        let sink: StderrSink = shared;
        sink.lock().unwrap().write_all(b"two\r\n").unwrap();
        printer_side.write_all(b"three\n").unwrap();
        printer_side.flush().unwrap();
        assert_eq!(cap.text(), "one\ntwo\r\nthree\n");
    }

    /// A clock fixed before the leases' expiry, which never reads the real clock or sleeps.
    struct FixedClock;

    impl host::LeaseClock for FixedClock {
        fn now(&self) -> i64 {
            agentspace_state::parse_time("2026-11-20T10:30:00Z").unwrap()
        }
        fn elapsed(&self) -> std::time::Duration {
            std::time::Duration::ZERO
        }
        fn pause(&self, _: std::time::Duration) {}
    }

    /// Step 3's lookup in process, then the failure printed as `run` prints it, against a throwaway
    /// home of `name` that holds `leases` as its lease state file (none when `None`) and a host
    /// registry that is not valid, so that a lookup that gets past the lease fails on the registry.
    /// It never reaches step 2, which changes the process's `PATH`. Returns 1 for a failure, as
    /// `run` does, and 0 for a host found.
    fn go_home(name: &str, alias: &str, leases: Option<&[u8]>, diagnostic: bool) -> (i32, String) {
        let home = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-lib-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&home);
        let state = home.join(".agentspace");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(agentspace_hosts::hosts_path(&home), b"not json").unwrap();
        if let Some(bytes) = leases {
            std::fs::write(state.join("leases.json"), bytes).unwrap();
        }
        let env = Env::from_pairs([
            ("USERPROFILE", home.clone().into_os_string()),
            ("HOME", home.clone().into_os_string()),
            ("LOCALAPPDATA", home.clone().into_os_string()),
            ("APPDATA", home.clone().into_os_string()),
            ("SystemRoot", home.join("no-system-root").into_os_string()),
        ]);
        let cap = Capture::default();
        let say = Printer::new(Mode::Caller, false, diagnostic, Box::new(cap.clone()));
        let code = match find_host(Some(alias), &env, &say, &FixedClock) {
            Ok(_) => 0,
            Err(failure) => {
                report(&say, &failure);
                1
            }
        };
        let _ = std::fs::remove_dir_all(&home);
        (code, cap.text())
    }

    /// A lease state file holding one `released` lease whose alias is `agentspace-agentspace-3a9c5e21`.
    fn released_file() -> Vec<u8> {
        let record = agentspace_state::Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            touched_at: None,
            disks_end: false,
            retain: Vec::new(),
            silent: false,
            continues: None,
            id: "3a9c5e21-0000-4000-8000-000000000001".to_string(),
            project: "agentspace".to_string(),
            state: "released".to_string(),
            platform: "linux/arm64".to_string(),
            host: None,
            profile: "agent-linux".to_string(),
            size: "medium".to_string(),
            ttl_seconds: 3600,
            created_at: "2026-11-20T10:00:00Z".to_string(),
            expires_at: Some("2026-11-20T11:00:00Z".to_string()),
            released_at: Some("2026-11-20T10:30:00Z".to_string()),
            ssh: None,
            reasons: None,
            driver: Some("ec2".to_string()),
        };
        agentspace_state::serialize(&agentspace_state::StateFile {
            leases: vec![record],
        })
        .unwrap()
    }

    const LEASE: &str = "agentspace-agentspace-3a9c5e21";

    #[test]
    fn a_lease_that_is_not_ready_is_refused_before_the_registry_is_read() {
        let refused = format!(
            "agentspace: The lease for {LEASE} has been released; no connection was opened. Create a new lease.\n"
        );
        for diagnostic in [false, true] {
            let (code, err) = go_home("released", LEASE, Some(&released_file()), diagnostic);
            // The refusal's one line alone: the registry, which is not valid, was never read.
            assert_eq!((code, err.as_str()), (1, refused.as_str()), "{diagnostic}");
        }
        // The same home with no lease state file is refused too, by the alias no lease has,
        // before the registry is read (D128).
        let (code, err) = go_home("nolease", LEASE, None, false);
        assert_eq!(
            (code, err.as_str()),
            (
                1,
                format!("agentspace: No lease has the alias {LEASE}; no connection was opened. Run 'agentspace lease list --all' to see your leases.\n").as_str()
            )
        );
    }

    #[test]
    fn a_lease_form_argument_is_refused_while_the_lease_records_cannot_be_read() {
        let refused = format!(
            "agentspace: The lease records could not be read; no connection was opened for {LEASE}. Run 'agentspace lease list' to see the error.\n"
        );
        let (code, err) = go_home("broken", LEASE, Some(b"not json"), false);
        assert_eq!((code, err.as_str()), (1, refused.as_str()));
        // With the diagnostic, the line naming the file comes first, and the refusal stays last.
        let (code, err) = go_home("brokendiag", LEASE, Some(b"not json"), true);
        assert_eq!(code, 1);
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines.len(), 2, "{err}");
        assert!(
            lines[0].starts_with("agentspace: The lease state file "),
            "{err}"
        );
        assert_eq!(format!("{}\n", lines[1]), refused);
        // An argument not of lease alias form is refused the same way (D128): no argument but a
        // lease's reaches a host.
        let (code, err) = go_home(
            "brokenother",
            "conformance-proxy-alias",
            Some(b"not json"),
            false,
        );
        assert_eq!(
            (code, err.as_str()),
            (
                1,
                "agentspace: The lease records could not be read; no connection was opened for conformance-proxy-alias. Run 'agentspace lease list' to see the error.\n"
            )
        );
    }

    #[test]
    fn the_env_reads_only_what_it_was_given() {
        let env = Env::from_pairs([("USERPROFILE", "home")]);
        assert_eq!(env.get("USERPROFILE"), Some(OsString::from("home")));
        assert_eq!(env.get("PATH"), None);
    }

    // A host by its project and platform (D91, D101).

    use agentspace_hosts::{HostKey, HostState, Hosts};

    /// Step 3 in process, as [`go_home`] runs it, but with a valid host registry holding `hosts`,
    /// so a lookup that gets past the lease chooses from it. Returns 0 and the chosen host's key
    /// for a host found, and 1 and what was printed for a failure.
    fn go_registry(
        name: &str,
        alias: &str,
        leases: &[agentspace_state::Record],
        hosts: &Hosts,
    ) -> (i32, String, Option<HostKey>) {
        let home = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-lib-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&home);
        let state = home.join(".agentspace");
        std::fs::create_dir_all(&state).unwrap();
        {
            let held = agentspace_hosts::lock(&home).unwrap();
            agentspace_hosts::write(&home, hosts, &held).unwrap();
        }
        let file = agentspace_state::StateFile {
            leases: leases.to_vec(),
        };
        std::fs::write(
            state.join("leases.json"),
            agentspace_state::serialize(&file).unwrap(),
        )
        .unwrap();
        let env = Env::from_pairs([
            ("USERPROFILE", home.clone().into_os_string()),
            ("HOME", home.clone().into_os_string()),
            ("LOCALAPPDATA", home.clone().into_os_string()),
            ("APPDATA", home.clone().into_os_string()),
            ("SystemRoot", home.join("no-system-root").into_os_string()),
        ]);
        let cap = Capture::default();
        let say = Printer::new(Mode::Caller, false, true, Box::new(cap.clone()));
        let found = match find_host(Some(alias), &env, &say, &FixedClock) {
            Ok((_, host)) => (0, cap.text(), Some(host.key())),
            Err(failure) => {
                report(&say, &failure);
                (1, cap.text(), None)
            }
        };
        let _ = std::fs::remove_dir_all(&home);
        found
    }

    /// A `ready` lease of `agentspace` on `platform`, alias `agentspace-agentspace-<hex8>`.
    fn ready_on(platform: &str, hex8: &str) -> agentspace_state::Record {
        let mut leases = agentspace_state::parse(&released_file()).unwrap().leases;
        let mut record = leases.remove(0);
        record.id = format!("{hex8}-0000-4000-8000-000000000001");
        record.state = "ready".to_string();
        record.released_at = None;
        record.platform = platform.to_string();
        record.ssh = Some(agentspace_state::Ssh {
            host_alias: format!("agentspace-agentspace-{hex8}"),
            user: "ubuntu".to_string(),
        });
        record
    }

    fn two_platforms() -> Hosts {
        let mut hosts = swimcoach_hosts();
        for platform in ["windows/amd64", "linux/arm64"] {
            hosts.hosts.push(agentspace_hosts::Host::new(
                &HostKey::new("agentspace", platform),
                HostState::Ready,
            ));
        }
        hosts
    }

    #[test]
    fn two_leases_of_one_project_on_two_platforms_reach_two_hosts() {
        let leases = [
            ready_on("windows/amd64", "0e1e2e3e"),
            ready_on("linux/arm64", "0a1a2a3a"),
        ];
        let hosts = two_platforms();
        let (code, err, key) =
            go_registry("twowin", "agentspace-agentspace-0e1e2e3e", &leases, &hosts);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(key, Some(HostKey::new("agentspace", "windows/amd64")));
        let (code, err, key) = go_registry(
            "twolinux",
            "agentspace-agentspace-0a1a2a3a",
            &leases,
            &hosts,
        );
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(key, Some(HostKey::linux_arm64("agentspace")));
        // Each host's push keeps its own stamp, under its own host name.
        let windows = &hosts.hosts[1];
        let linux = &hosts.hosts[2];
        assert_eq!(push_host_name(windows), "agentspace.windows-amd64");
        assert_eq!(push_host_name(linux), "agentspace");
        assert_eq!(push_host_name(&hosts.hosts[0]), "swimcoach");
    }

    #[test]
    fn a_ready_windows_lease_with_no_ready_windows_host_is_refused_with_its_one_line() {
        let leases = [ready_on("windows/amd64", "0e1e2e3e")];
        let mut hosts = swimcoach_hosts();
        hosts.hosts.push(agentspace_hosts::Host::new(
            &HostKey::linux_arm64("agentspace"),
            HostState::Ready,
        ));
        // `AGENTSPACE_DIAGNOSTIC` is set in `go_registry`, and adds no line.
        let (code, err, key) = go_registry(
            "noreadywin",
            "agentspace-agentspace-0e1e2e3e",
            &leases,
            &hosts,
        );
        assert_eq!(
            (code, err.as_str()),
            (
                1,
                "agentspace: The lease for agentspace-agentspace-0e1e2e3e has no ready host on its platform; no connection was opened.\n"
            )
        );
        assert_eq!(key, None);
    }

    /// A stand-in `windows/amd64` row set for `up`'s start-and-wait: a patch check that is given,
    /// or that fails with [`STAND_IN_REFUSES`]. Every other row fails. The real Windows rows are
    /// `agentspace-windows`' (E0.12-T03-S06), so `up` is shown on the platform it is handed.
    #[cfg(windows)]
    struct StandInWindows {
        refuses: bool,
    }

    #[cfg(windows)]
    const STAND_IN_REFUSES: &str = "agentspace: The stand-in's patch check cannot be made.";

    #[cfg(windows)]
    fn stand_in_failure(message: &str) -> Failure {
        Failure {
            message: message.to_string(),
            caller: CallerFailure::CouldNotReach,
        }
    }

    #[cfg(windows)]
    impl HostPlatform for StandInWindows {
        fn platform(&self) -> &'static str {
            "windows/amd64"
        }
        fn image_parameter(&self) -> Option<&'static str> {
            None
        }
        fn new_stack_instance_type(&self) -> Option<&'static str> {
            None
        }
        fn new_stack_extra_parameters(&self) -> &'static [&'static str] {
            &[]
        }
        fn login_user(&self) -> &'static str {
            "agent"
        }
        fn ssm_document(&self) -> &'static str {
            "AWS-RunPowerShellScript"
        }
        fn remote_command(&self, _script: &str) -> Result<String, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn host_setup(&self, _: &str) -> Result<agentspace_operator_api::HostSetup, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn sync_plan(&self) -> Result<agentspace_operator_api::SyncPlan, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn patch_check_command(&self) -> Result<String, Failure> {
            if self.refuses {
                Err(stand_in_failure(STAND_IN_REFUSES))
            } else {
                Ok("stand-in patch question".to_string())
            }
        }
        fn patch_messages(&self) -> agentspace_operator_api::PatchMessages {
            agentspace_operator_api::PatchMessages {
                phase: "Patching the stand-in...".to_string(),
                log_command: "stand-in log".to_string(),
            }
        }
        fn horizon_command(&self, _horizon: u64) -> Result<String, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn grow_script(&self) -> Result<String, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn push_zone(&self, _windows_zone_id: &str, _iana: &str) -> Result<String, Failure> {
            Err(stand_in_failure("not used"))
        }
        fn push_script(&self, _zone: &str) -> Result<String, Failure> {
            Err(stand_in_failure("not used"))
        }
    }

    /// `up` on a Windows host's record, in process, with `platform` as its rows: a throwaway home,
    /// and a stand-in `aws` that logs every call and answers `ec2 describe-instances` with a host
    /// that has run for long, so no patch call is made. Returns what `up` gave and the calls.
    #[cfg(windows)]
    fn up_on(name: &str, platform: &dyn HostPlatform) -> (Result<String, Failure>, Vec<String>) {
        let (result, calls, _) = up_with(name, platform, "running", Lock::Free, None);
        (result, calls)
    }

    /// What the test does to the host's `provision.lock` before `up` runs.
    #[cfg(windows)]
    #[derive(Clone, Copy, PartialEq)]
    enum Lock {
        /// Nothing: no folder, no file.
        Free,
        /// Held by the test, in this process, for the whole run of `up`.
        Held,
        /// A folder at the lock's path, so it cannot be tried.
        Blocked,
    }

    /// [`up_on`] with the host in `state` and the lock as `lock` says, and, when `lease` names a
    /// state, the host's one lease in it as the lease state file, which is missing otherwise.
    /// Returns what `up` gave, the stand-in `aws`'s calls, and whether the lock was free and its
    /// host folder as `up` left it after the test let go of it (`None` when it was `Blocked`).
    #[cfg(windows)]
    fn up_with(
        name: &str,
        platform: &dyn HostPlatform,
        state: &str,
        lock: Lock,
        lease: Option<&str>,
    ) -> (Result<String, Failure>, Vec<String>, Option<bool>) {
        const WIN_ID: &str = "i-11112222333344445";
        let root = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-up-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let tmp = root.join("tmp");
        for folder in [&home, &tmp] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let aws = root.join("aws.cmd");
        let describe = format!(
            r#"echo {{"Reservations":[{{"Instances":[{{"State":{{"Name":"{state}"}},"LaunchTime":"2020-01-01T00:00:00+00:00"}}]}}]}}"#
        );
        let script = [
            "@echo off",
            ">>\"%~dp0calls.log\" echo aws %*",
            "if \"%~1\"==\"ec2\" if \"%~2\"==\"describe-instances\" goto describe",
            "if \"%~1\"==\"ec2\" if \"%~2\"==\"start-instances\" goto started",
            "exit /b 9",
            ":describe",
            describe.as_str(),
            "exit /b 0",
            ":started",
            "echo {}",
            "exit /b 0",
        ]
        .map(|line| format!("{line}\r\n"))
        .concat();
        std::fs::write(&aws, script).unwrap();
        let missing = root.join("no-such-program.cmd");
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let system32 = system.join("System32");
        let env = Env::from_pairs([
            ("USERPROFILE", home.clone().into_os_string()),
            ("HOME", home.clone().into_os_string()),
            ("LOCALAPPDATA", root.join("localapp").into_os_string()),
            ("APPDATA", root.join("roaming").into_os_string()),
            ("TEMP", tmp.clone().into_os_string()),
            ("TMP", tmp.into_os_string()),
            ("SystemRoot", system.clone().into_os_string()),
            ("windir", system.clone().into_os_string()),
            ("ComSpec", system32.join("cmd.exe").into_os_string()),
            (
                "PATH",
                OsString::from(format!("{};{}", system32.display(), system.display())),
            ),
            ("AGENTSPACE_AWS_CMD", aws.into_os_string()),
            ("AGENTSPACE_SSH_CMD", missing.clone().into_os_string()),
            ("AGENTSPACE_SCP_CMD", missing.into_os_string()),
            ("AGENTSPACE_TIMEZONE", OsString::from("America/New_York")),
        ]);
        let ctx = context_from(&|name| env.get(name)).unwrap();
        let mut host = agentspace_hosts::Host::new(
            &HostKey::new("orchard", "windows/amd64"),
            HostState::Ready,
        );
        host.instance_id = Some(WIN_ID.to_string());
        let key = host.key();
        if let Some(stored) = lease {
            // The real clock judges it, so a `ready` one ends long after any run of this test.
            let mut record = ready_on("windows/amd64", "0e1e2e3e");
            record.project = key.project.clone();
            record.state = stored.to_string();
            record.expires_at = Some("2999-01-01T00:00:00Z".to_string());
            if stored == "released" {
                record.released_at = Some("2026-11-20T10:30:00Z".to_string());
                record.ssh = None;
            }
            let state_dir = home.join(".agentspace");
            std::fs::create_dir_all(&state_dir).unwrap();
            let file = agentspace_state::StateFile {
                leases: vec![record],
            };
            let bytes = agentspace_state::serialize(&file).unwrap();
            agentspace_state::parse(&bytes).expect("A valid lease state file");
            std::fs::write(state_dir.join("leases.json"), bytes).unwrap();
        }
        // The throwaway home's lock: held by this test in this process, or blocked by a folder.
        let held = match lock {
            Lock::Held => Some(
                agentspace_hosts::try_run_lock_keyed(&ctx.home, &key)
                    .unwrap()
                    .expect("The test takes a free lock"),
            ),
            Lock::Blocked => {
                std::fs::create_dir_all(agentspace_hosts::host_run_lock_path_keyed(
                    &ctx.home, &key,
                ))
                .unwrap();
                None
            }
            Lock::Free => None,
        };
        let cap = Capture::default();
        let say = Printer::new(Mode::Caller, false, true, Box::new(cap.clone()));
        let env = Arc::new(env);
        let result = up(
            &ctx,
            &say,
            "agentspace-host.orchard.windows-amd64",
            &host,
            platform,
            &env,
            &SshStderr::Inherit,
        );
        let calls = std::fs::read_to_string(root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|line| line.trim().to_string())
            .collect();
        // Whether `up` kept the lock: it holds nothing, so once the test lets go the lock is free.
        drop(held);
        let free_after = (lock != Lock::Blocked).then(|| {
            agentspace_hosts::try_run_lock_keyed(&ctx.home, &key)
                .unwrap()
                .is_some()
        });
        let _ = std::fs::remove_dir_all(&root);
        (result, calls, free_after)
    }

    /// The message of D138's O1 (operator.md, up, step 1a), exactly.
    #[cfg(windows)]
    const UNDER_WAY: &str = "agentspace: A provisioning run or resize for 'orchard' is under way; the host was not started.";

    /// D138, O1 (#0342), the ProxyCommand's own `up`: with the host's `provision.lock` held and the
    /// host `stopped` or `stopping`, it starts nothing (no `start-instances`, no `wait`, no wait for
    /// Session Manager), fails with the one message, as a caller sees it, and holds nothing.
    #[cfg(windows)]
    #[test]
    fn up_starts_no_stopped_host_while_its_provision_lock_is_held() {
        for state in ["stopped", "stopping"] {
            let (result, calls, free_after) = up_with(
                &format!("held-{state}"),
                &StandInWindows { refuses: false },
                state,
                Lock::Held,
                None,
            );
            let failure = result.unwrap_err();
            assert_eq!(failure.message, UNDER_WAY, "{state}");
            assert_eq!(failure.caller, CallerFailure::Same, "{state}");
            // One read of the state, by the instance ID the record holds, and nothing else.
            assert_eq!(calls.len(), 1, "{state}: {calls:?}");
            assert!(
                calls[0].starts_with("aws ec2 describe-instances ")
                    && calls[0].ends_with(" --instance-ids i-11112222333344445"),
                "{state}: {calls:?}"
            );
            assert_eq!(free_after, Some(true), "{state}");
        }
    }

    /// D138, O1: a host that is `running` or `pending` is unchanged by a held lock: it is waited
    /// for and connected to as before, and nothing is started.
    #[cfg(windows)]
    #[test]
    fn up_of_a_running_host_is_unchanged_by_a_held_provision_lock() {
        for state in ["running", "pending"] {
            let (result, calls, _) = up_with(
                &format!("held-{state}"),
                &StandInWindows { refuses: false },
                state,
                Lock::Held,
                None,
            );
            assert!(
                !calls.iter().any(|c| c.contains("start-instances")),
                "{state}: {calls:?}"
            );
            if state == "running" {
                assert_eq!(result, Ok("i-11112222333344445".to_string()));
                // The lock's state read, then the shared step's two describes.
                assert_eq!(calls.len(), 3, "{calls:?}");
            } else {
                // A `pending` host is waited for through Session Manager, which the stand-in does
                // not answer; whatever it ends with, the lock's message is not it.
                assert_ne!(result.unwrap_err().message, UNDER_WAY);
            }
        }
    }

    /// D138, O1: a free lock goes on as today. `up` starts the stopped host, which a live lease is
    /// for, and holds nothing.
    #[cfg(windows)]
    #[test]
    fn up_starts_a_stopped_host_when_its_provision_lock_is_free() {
        let (result, calls, free_after) = up_with(
            "free-stopped",
            &StandInWindows { refuses: false },
            "stopped",
            Lock::Free,
            Some("ready"),
        );
        assert!(
            calls.iter().any(|c| c.contains("ec2 start-instances ")),
            "{calls:?}"
        );
        // The stand-in answers no Session Manager call, so the wait after the start fails.
        assert_ne!(result.unwrap_err().message, UNDER_WAY);
        assert_eq!(free_after, Some(true));
    }

    /// D171 G1: the same run with no live lease, the file missing or its one lease released, starts
    /// nothing and waits for nothing. `up` reads the leases here by the real clock and through the
    /// real AWS CLI runner, as the program does. (plant sl1-no-lease)
    #[cfg(windows)]
    #[test]
    fn up_starts_no_host_that_no_live_lease_is_for() {
        for state in ["stopped", "stopping"] {
            for (n, lease) in [None, Some("released")].into_iter().enumerate() {
                let (result, calls, free_after) = up_with(
                    &format!("no-lease-{state}-{n}"),
                    &StandInWindows { refuses: false },
                    state,
                    Lock::Free,
                    lease,
                );
                let failure = result.unwrap_err();
                assert_eq!(failure.message, gate::NO_LIVE_LEASE, "{state}");
                assert_eq!(failure.caller, CallerFailure::Same, "{state}");
                assert_eq!(calls.len(), 1, "{state}: {calls:?}");
                assert!(
                    calls[0].starts_with("aws ec2 describe-instances "),
                    "{state}: {calls:?}"
                );
                assert_eq!(free_after, Some(true), "{state}");
            }
        }
    }

    /// D138, O1: a lock that cannot be tried is not a free lock. `up` starts nothing and calls
    /// nothing, and a caller sees the "could not reach" line's failure.
    #[cfg(windows)]
    #[test]
    fn up_starts_nothing_when_its_provision_lock_cannot_be_tried() {
        let (result, calls, _) = up_with(
            "blocked-stopped",
            &StandInWindows { refuses: false },
            "stopped",
            Lock::Blocked,
            Some("ready"),
        );
        let failure = result.unwrap_err();
        // The message holds the lock's full path, so a failure here does not print it.
        assert!(
            failure.message.starts_with("agentspace: Cannot take ")
                && failure.message.contains("provision.lock: "),
            "The failure is not the lock's"
        );
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        assert!(calls.is_empty(), "{calls:?}");
    }

    /// `up` starts and waits for a host through the platform it is handed (operator.md, The
    /// platform seam; `agentspace_box::start_and_wait_on`), a Windows host's included: its rows'
    /// patch check is read before any call, so one that fails ends the step with nothing called,
    /// and one that is given lets a host that has run for long be ready with its two describes,
    /// its state and then its launch time, and no patch call.
    #[cfg(windows)]
    #[test]
    fn up_starts_a_host_through_the_platform_it_is_handed() {
        let (result, calls) = up_on("given", &StandInWindows { refuses: false });
        assert_eq!(result, Ok("i-11112222333344445".to_string()));
        assert_eq!(calls.len(), 2, "{calls:?}");
        for call in &calls {
            assert!(
                call.starts_with("aws ec2 describe-instances ")
                    && call.ends_with(" --instance-ids i-11112222333344445"),
                "{calls:?}"
            );
        }
        let (result, calls) = up_on("refused", &StandInWindows { refuses: true });
        let failure = result.unwrap_err();
        assert_eq!(failure.message, STAND_IN_REFUSES);
        assert!(calls.is_empty(), "No call is made: {calls:?}");
    }

    #[test]
    fn a_record_on_a_platform_agentspace_does_not_support_cannot_be_reached() {
        let supported = agentspace_hosts::Host::new(
            &HostKey::new("agentspace", "windows/amd64"),
            HostState::Ready,
        );
        assert_eq!(
            platform_of(&supported).map(|seam| seam.platform()),
            Ok("windows/amd64")
        );
        let other = agentspace_hosts::Host::new(
            &HostKey::new("agentspace", "example/one"),
            HostState::Ready,
        );
        let failure = platform_of(&other).map(|seam| seam.platform()).unwrap_err();
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
    }

    /// swimcoach's record alone.
    fn swimcoach_hosts() -> agentspace_hosts::Hosts {
        agentspace_hosts::Hosts {
            hosts: vec![agentspace_hosts::Host {
                project: "swimcoach".to_string(),
                platform: None,
                host: None,
                region: None,
                stack: "agentspace-host-swimcoach".to_string(),
                state: agentspace_hosts::HostState::Ready,
                instance_id: None,
                instance_type: None,
                last_attempt_at: None,
                last_success_at: None,
                full_run_at: None,
                fingerprint: None,
            }],
        }
    }

    // `up`'s deadline under `AGENTSPACE_DIAGNOSTIC` (D144 C1): the detail line names the host's own
    // operator alias, never the lease alias the connection was made through, nor the bare one.

    use agentspace_operator_api::{AwsError, Call};
    use std::cell::Cell;
    use std::time::{Duration, SystemTime};

    const DEADLINE_ID: &str = "i-0123456789abcdef0";
    /// A lease alias of the lease form, which the connection was made through.
    const LEASE_ALIAS: &str = "agentspace-orchard-aaaaaaaa";

    /// An instance that is `pending` and whose Session Manager agent never comes online, so the
    /// wait runs to its deadline. Any other call is refused.
    struct NeverReady;

    impl Aws for NeverReady {
        fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError> {
            match (call.service, call.operation) {
                ("ec2", "describe-instances") => Ok(serde_json::json!({
                    "Reservations": [{"Instances": [{"State": {"Name": "pending"}}]}]
                })),
                ("ssm", "describe-instance-information") => {
                    Ok(serde_json::json!({"InstanceInformationList": []}))
                }
                _ => Err(AwsError::Failed("refused by the test".to_string())),
            }
        }
    }

    /// A clock that never waits: a sleep moves it on at once.
    #[derive(Default)]
    struct NoWait(Cell<Duration>);

    impl Clock for NoWait {
        fn now(&self) -> Duration {
            self.0.get()
        }
        fn utc_now(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + self.0.get()
        }
        fn sleep(&self, duration: Duration) {
            self.0.set(self.0.get() + duration);
        }
    }

    /// What the caller sees when `up` on the `orchard` host of `platform`, reached through
    /// [`LEASE_ALIAS`], runs out its wait: every line printed, with `diagnostic` as
    /// `AGENTSPACE_DIAGNOSTIC`. Nested, so no push is tried, in a throwaway home with no registry.
    fn deadline_lines(name: &str, platform: &str, diagnostic: bool) -> Vec<String> {
        let (result, lines) = up_lines(name, platform, diagnostic, &NeverReady);
        assert!(result.is_err());
        lines
    }

    /// [`deadline_lines`]' run with the AWS CLI given: whether `up` succeeded, and every line
    /// printed, a failure's own report included.
    fn up_lines(
        name: &str,
        platform: &str,
        diagnostic: bool,
        aws: &dyn Aws,
    ) -> (Result<(), ()>, Vec<String>) {
        /// The throwaway home, removed when it drops, so a run that panics removes it too.
        struct ThrowawayHome(std::path::PathBuf);
        impl Drop for ThrowawayHome {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let home = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-deadline-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let _guard = ThrowawayHome(home.clone());
        let ctx = Context {
            home: home.clone(),
            local_app_data: None,
            system_root: home.join("no-system-root"),
            nested: true,
        };
        let mut host = Host::new(&HostKey::new("orchard", platform), HostState::Ready);
        host.instance_id = Some(DEADLINE_ID.to_string());
        let seam = platform_of(&host).unwrap();
        let cap = Capture::default();
        let say = Printer::new(Mode::Caller, false, diagnostic, Box::new(cap.clone()));
        let result = up_over(
            &ctx,
            &say,
            aws,
            &NoWait::default(),
            &FixedClock,
            LEASE_ALIAS,
            &host,
            seam,
            &Arc::new(Env::default()),
            &SshStderr::Inherit,
        )
        .map(|_| ())
        .map_err(|failure| report(&say, &failure));
        (result, cap.text().lines().map(str::to_string).collect())
    }

    /// A running, online instance, launched as the test's clock starts, whose patch check AWS
    /// refuses: in its result, or at its send with the CLI's text and through the profile.
    struct Refuses {
        at_send: Option<&'static str>,
        sends: Cell<u32>,
    }

    impl Aws for Refuses {
        fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError> {
            match (call.service, call.operation) {
                ("ec2", "describe-instances") => Ok(serde_json::json!({
                    "Reservations": [{"Instances": [{
                        "State": {"Name": "running"},
                        "LaunchTime": "1970-01-01T00:00:00+00:00"
                    }]}]
                })),
                ("ssm", "describe-instance-information") => Ok(serde_json::json!({
                    "InstanceInformationList": [{"PingStatus": "Online"}]
                })),
                ("ssm", "send-command") => {
                    self.sends.set(self.sends.get() + 1);
                    match self.at_send {
                        Some(words) => Err(AwsError::Failed(words.to_string())),
                        None => Ok(serde_json::json!({"Command": {"CommandId": "c-0123"}})),
                    }
                }
                ("ssm", "get-command-invocation") => Ok(serde_json::json!({
                    "Status": "Failed", "StatusDetails": "AccessDenied"
                })),
                _ => Err(AwsError::Failed("refused by the test".to_string())),
            }
        }
        fn call_routed(&self, call: &Call) -> (Result<serde_json::Value, AwsError>, bool) {
            let routed = self.at_send.is_some() && call.operation == "send-command";
            (self.call(call), routed)
        }
    }

    /// D195 R4: a patch check AWS refused does not hold the connection up. The caller is told once,
    /// in one line that names neither AWS's words nor the instance, and the refusal itself follows
    /// as detail under `AGENTSPACE_DIAGNOSTIC` alone.
    #[test]
    fn a_refused_patch_check_goes_on_and_is_told_in_one_line() {
        // The last is a profile with no role: AWS CLI v2 names `aws login`, and it is no lost sign-in.
        let sends = [
            None,
            Some("(AccessDeniedException)"),
            Some(
                "Unable to locate credentials. You can configure credentials by running \"aws login\".",
            ),
        ];
        for (n, at_send) in sends.into_iter().enumerate() {
            for diagnostic in [false, true] {
                let aws = Refuses {
                    at_send,
                    sends: Cell::new(0),
                };
                let name = format!("refused-{n}-{diagnostic}");
                let (result, lines) = up_lines(&name, "linux/arm64", diagnostic, &aws);
                assert!(result.is_ok(), "{lines:?}");
                assert_eq!(aws.sends.get(), 1);
                let told: Vec<&String> = lines
                    .iter()
                    .filter(|l| l.contains("connecting anyway"))
                    .collect();
                assert_eq!(told.len(), 1, "{lines:?}");
                assert_eq!(
                    told[0],
                    "agentspace: Could not check that the host has finished its updates; connecting anyway. Set AGENTSPACE_DIAGNOSTIC=1 and connect again to see why."
                );
                assert!(
                    !lines
                        .iter()
                        .any(|l| l == agentspace_operator_api::SIGN_IN_MESSAGE),
                    "{lines:?}"
                );
                assert_eq!(
                    lines.iter().any(|l| l.contains("aws login")),
                    diagnostic && at_send.is_none_or(|w| w.contains("aws login")),
                    "{lines:?}"
                );
                let detail = lines
                    .iter()
                    .filter(|l| agentspace_box::is_refused_check(l))
                    .count();
                assert_eq!(detail, usize::from(diagnostic), "{lines:?}");
                assert_eq!(
                    lines.iter().any(|l| l.contains(DEADLINE_ID)),
                    diagnostic,
                    "{lines:?}"
                );
            }
        }
    }

    /// The two variables that find the AWS CLI's settings file, with `USERPROFILE`, are read
    /// (D195 R3).
    #[test]
    fn the_variables_that_find_the_aws_settings_file_are_read() {
        for name in ["AWS_CONFIG_FILE", "HOME", "USERPROFILE"] {
            assert!(NAMES.contains(&name), "{name}");
        }
    }

    /// Under `AGENTSPACE_DIAGNOSTIC`, the deadline's detail line names the host's own operator
    /// alias with its platform's log command, on `linux/arm64` and off it, and never the lease
    /// alias or the bare `agentspace`; without it, no detail line is printed.
    #[test]
    fn the_deadlines_detail_line_names_the_hosts_operator_alias_never_the_lease_alias() {
        let bare = format!("ssh {} ", "agentspace");
        for (name, platform, alias, log) in [
            (
                "arm64",
                "linux/arm64",
                "agentspace-host.orchard",
                "journalctl -u agentspace-patch",
            ),
            (
                "amd64",
                "linux/amd64",
                "agentspace-host.orchard.linux-amd64",
                "journalctl -u agentspace-patch",
            ),
            (
                "windows",
                "windows/amd64",
                "agentspace-host.orchard.windows-amd64",
                "cat C:/ProgramData/agentspace/patch.log",
            ),
        ] {
            let lines = deadline_lines(name, platform, true);
            assert_eq!(
                lines,
                vec![
                    "Waiting for the host to be ready...".to_string(),
                    "agentspace: The host was not ready within 15 minutes; try again later."
                        .to_string(),
                    format!(
                        "agentspace: {DEADLINE_ID} was not ready within 15 minutes; check: ssh {alias} {log}"
                    ),
                ],
                "{platform}"
            );
            assert!(
                lines
                    .iter()
                    .all(|l| !l.contains(LEASE_ALIAS) && !l.contains(&bare)),
                "{platform}"
            );

            let quiet = deadline_lines(&format!("{name}-quiet"), platform, false);
            assert_eq!(
                quiet,
                vec![
                    "Waiting for the host to be ready...".to_string(),
                    "agentspace: The host was not ready within 15 minutes; try again later."
                        .to_string(),
                ],
                "{platform}"
            );
        }
    }
}
