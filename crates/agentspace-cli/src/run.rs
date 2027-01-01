//! The program: reads the command line, runs the command, and prints one document (lease-api.md,
//! The program and Output).

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Once;

use agentspace_driver_api::Driver;
use serde_json::{Map, Value};

use crate::parse::{Parsed, parse};
use crate::quote::escape_controls;
use crate::talk::Console;
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, Talk, commands};

/// What a run produced, before any of it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The exit code, one of the table's.
    pub exit_code: u8,
    /// What goes to stdout: help, or one JSON document and a line feed; nothing on failure.
    pub stdout: Vec<u8>,
    /// What goes to stderr: one error document and a line feed on failure; on success nothing, or
    /// a line and a line feed for each warning (lease-api.md, Output): from v1.0-T00, for a
    /// `create`, `renew` or `release` that could not update its project's stable alias (pin
    /// S-WARN), from v1.08, after it, for a `renew` or `touch` that could not reach the lease's
    /// host (D172 K6), from v1.13, for a `project create` whose project has no usable GitHub token
    /// (D191 P6), and from v1.15, last, for a `create` that could not name its lease's host in the
    /// console (#0585). The line that says how a `create` was read is not here: the run writes it as it
    /// goes ([`World::talk`]), so it comes before all of this.
    pub stderr: Vec<u8>,
    /// The subcommand the run reached, which a failure to write stdout names in its message.
    pub sub: Option<Sub>,
}

/// What a run that did not fail printed.
enum Printed {
    Help(&'static str),
    Document(Value),
}

thread_local! {
    /// Set while a run is under `catch_unwind`, so a panic prints nothing of its own.
    static SILENT: Cell<bool> = const { Cell::new(false) };
    /// The warning lines a run raised, in order and without their line feeds: from v1.0-T00,
    /// S-WARN's line when a project's stable alias could not be updated, from v1.08 the line of
    /// a host that could not be reached, from v1.13 `project create`'s line on a GitHub token that
    /// is missing, and from v1.15 `create`'s line on a host it could not name. Emptied when a run starts.
    static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Raises one warning line for the run on this thread (lease-api.md, Output). It
/// reaches stderr only when the run succeeds with a document: of a run that fails, only its one error
/// document does, and its warnings are dropped.
pub(crate) fn warn(line: String) {
    WARNINGS.with(|w| w.borrow_mut().push(line));
}

/// The warnings raised so far, each with one line feed, and none kept.
fn take_warnings() -> Vec<u8> {
    let lines = WARNINGS.with(|w| std::mem::take(&mut *w.borrow_mut()));
    let mut bytes = Vec::new();
    for line in lines {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

static HOOK: Once = Once::new();

type Hook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;

/// A hook that passes a panic to `previous` unless a run is under way on this thread.
fn silenced_during_a_run(previous: Hook) -> Hook {
    Box::new(move |info| {
        if !SILENT.with(Cell::get) {
            previous(info);
        }
    })
}

/// Keeps the default panic report away from stderr while a run is under way, and leaves it alone
/// for every other panic in the process.
fn install_hook() {
    HOOK.call_once(|| {
        std::panic::set_hook(silenced_during_a_run(std::panic::take_hook()));
    });
}

/// Sets `SILENT` for as long as it lives.
struct Silence;

impl Silence {
    fn begin() -> Silence {
        SILENT.with(|s| s.set(true));
        Silence
    }
}

impl Drop for Silence {
    fn drop(&mut self) {
        SILENT.with(|s| s.set(false));
    }
}

/// Everything a run reads from the world, so a test can supply its own. In the product only
/// `execute` builds one, from the real process (the architect's conditions on the seam,
/// 2026-11-19).
pub struct World<'a> {
    /// Looks up an environment variable; `None` when it is unset. It is the only way the commands
    /// read the environment.
    pub var: &'a dyn Fn(&str) -> Option<OsString>,
    /// The current folder, against which a relative path in a variable is made full. `None` when
    /// the working folder cannot be read: a command that needs a folder whose variable is relative
    /// then fails `internal`, and an absolute folder is unaffected.
    pub cwd: Option<&'a Path>,
    /// The running program's own file, a full path.
    pub own_exe: &'a Path,
    /// The time now, in whole seconds since the Unix epoch, UTC. A command reads it once, but for
    /// `--wait`, which reads it again after each sleep to keep its bound (lease-api.md, `get`), and
    /// after each sign-in check, to count the time to the next (The sign-in check).
    pub now: &'a dyn Fn() -> i64,
    /// Sleeps for the time given: `--wait`'s poll interval, and nothing else (D153 F2). A test
    /// gives a stand-in that moves its own clock, so no test waits in real time.
    pub sleep: &'a dyn Fn(std::time::Duration),
    /// The most that `touch` and `renew` wait for their one ssh connection to the lease's host
    /// before they end it, whatever the platform's own bound (`commands::reach`; D172 K6, D252
    /// A14). It is a cap for a test, which gives a short one, since the wait is real time, read from
    /// the system's own clock and never from `now`. The program's own never cuts a bound short.
    pub reach_bound: std::time::Duration,
    /// Draws a new lease ID: a random lowercase hyphenated UUIDv4.
    pub new_id: &'a dyn Fn() -> String,
    /// The drivers this run can use, found by `Driver::name()`.
    pub drivers: &'a [Box<dyn Driver>],
    /// The GitHub token's step of `project create`, which no other command takes: the token's store,
    /// the console, and the installed operator (D191 P6). A test gives a stand-in.
    pub token: &'a dyn commands::TokenStep,
    /// Where `create` says how it read the request, and asks (D249 W5, W6). A test gives a stand-in.
    pub talk: &'a dyn Talk,
}

type Runner<'a> = &'a dyn Fn(ParsedCommand, &World<'_>) -> Result<Value, LeaseError>;

fn work(
    args: &[OsString],
    world: &World<'_>,
    sub: &Cell<Option<Sub>>,
    runner: Runner<'_>,
) -> Result<Printed, LeaseError> {
    match parse(args, |project| commands::missing_host(world, project)) {
        Parsed::Help(text, at) => {
            sub.set(at);
            Ok(Printed::Help(text))
        }
        Parsed::Error(error) => Err(error),
        Parsed::Command(cmd) => {
            sub.set(Some(cmd.sub));
            runner(cmd, world).map(Printed::Document)
        }
    }
}

/// The error document: compact, on one line, with a line feed after it.
fn error_document(error: &LeaseError) -> Vec<u8> {
    // The message is agentspace's own words, but it MUST NOT hold a control character, MUST NOT
    // be empty and MUST NOT start with a space, whoever built it.
    let escaped = escape_controls(&error.message);
    let mut message = escaped.trim_start_matches(' ').to_owned();
    if message.is_empty() {
        message = "agentspace lease failed.".to_owned();
    }
    let mut doc = Map::new();
    doc.insert("code".to_owned(), Value::from(error.code.as_str()));
    doc.insert("message".to_owned(), Value::from(message));
    for (name, value) in [
        ("field", &error.field),
        ("lease_id", &error.lease_id),
        ("state", &error.state),
    ] {
        if let Some(value) = value {
            doc.insert(name.to_owned(), Value::from(value.as_str()));
        }
    }
    let mut bytes = Value::Object(doc).to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

fn failure(error: &LeaseError, sub: Option<Sub>) -> Outcome {
    Outcome {
        exit_code: error.code.exit_code(),
        stdout: Vec::new(),
        stderr: error_document(error),
        sub,
    }
}

/// Runs the program on `args`, which are the arguments after the program's name, and returns what
/// it would print at its end; `talk` takes what a `create` says and asks before that. A panic anywhere in
/// the run ends as one `internal` error document and exit 1.
///
/// The world is the real process's: its environment, its working folder, `own_exe`, the system
/// clock in UTC, a UUIDv4 from the operating system's random source, `commands::drivers()`, and the
/// stored tokens, the console and the installed operator.
pub fn execute(args: &[OsString], own_exe: &Path, talk: &dyn Talk) -> Outcome {
    let var = |name: &str| std::env::var_os(name);
    // A working folder the system cannot name is passed on as `None`, never as an empty path.
    let cwd = std::env::current_dir().ok();
    let drivers = commands::drivers();
    let world = World {
        var: &var,
        cwd: cwd.as_deref(),
        own_exe,
        now: &agentspace_state::now,
        sleep: &std::thread::sleep,
        reach_bound: std::time::Duration::MAX,
        new_id: &random_uuid_v4,
        drivers: &drivers,
        token: &commands::Installed,
        talk,
    };
    execute_in(args, &world)
}

/// Runs the program on `args` (the arguments after the program's name) in `world`, and returns
/// what it would print. Exactly what `execute` does, with the world given.
pub fn execute_in(args: &[OsString], world: &World<'_>) -> Outcome {
    execute_with(args, world, &commands::run)
}

/// A random UUIDv4, lowercase and hyphenated, from the operating system's random source. When the
/// source fails, the empty string, which `create` refuses as a drawn ID (`internal`).
fn random_uuid_v4() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        return String::new();
    }
    uuid_v4_from(b)
}

/// The UUIDv4 text of 16 random bytes: the version nibble set to 4 and the variant bits to `10`.
fn uuid_v4_from(mut b: [u8; 16]) -> String {
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let mut out = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// [`execute_in`] with the runner given, which the commands' unit tests use to give `create` a
/// stand-in board read.
pub(crate) fn execute_with(args: &[OsString], world: &World<'_>, runner: Runner<'_>) -> Outcome {
    install_hook();
    // A warning left by an earlier run on this thread is never this run's.
    drop(take_warnings());
    let sub = Cell::new(None);
    let result = {
        let _quiet = Silence::begin();
        catch_unwind(AssertUnwindSafe(|| work(args, world, &sub, runner)))
    };
    let warnings = take_warnings();
    match result {
        Ok(Ok(Printed::Help(text))) => Outcome {
            exit_code: 0,
            stdout: text.as_bytes().to_vec(),
            stderr: Vec::new(),
            sub: sub.get(),
        },
        Ok(Ok(Printed::Document(value))) => {
            let mut stdout = value.to_string().into_bytes();
            stdout.push(b'\n');
            // Neither a failed write of the stable alias (pin S-WARN) nor a host that could not be
            // reached or named fails a command: the exit code and the document stay as they are, and each
            // one's warning line goes to stderr, in the order they were raised.
            Outcome {
                exit_code: 0,
                stdout,
                stderr: warnings,
                sub: sub.get(),
            }
        }
        Ok(Err(error)) => failure(&error, sub.get()),
        Err(_) => {
            let place = match sub.get() {
                Some(sub) => format!("{} failed", sub.line()),
                None => "agentspace lease failed".to_owned(),
            };
            failure(
                &LeaseError {
                    code: ErrorCode::Internal,
                    message: format!("{place}: An unexpected failure stopped the command."),
                    field: None,
                    lease_id: None,
                    state: None,
                },
                sub.get(),
            )
        }
    }
}

/// Runs the program on `args`, the arguments after the program's name, and writes its output to
/// stdout and stderr. `own_exe` is the program's own executable, from the operating system and
/// never from the first argument.
pub fn main_with(args: Vec<OsString>, own_exe: PathBuf) -> ExitCode {
    let outcome = execute(&args, &own_exe, &Console);
    let mut stdout = std::io::stdout().lock();
    let out: Option<&mut dyn Write> = if stdout_is_missing(&stdout) {
        None
    } else {
        Some(&mut stdout)
    };
    let code = deliver(outcome, out, &mut std::io::stderr().lock());
    ExitCode::from(code)
}

/// Whether the program was started without a stdout. On Windows, `std` reports a write to a missing
/// handle (none, or an invalid one) as done, so the handle is looked at here (lease-api.md, Output;
/// architect, 2026-11-19).
#[cfg(windows)]
fn stdout_is_missing(stdout: &std::io::StdoutLock<'_>) -> bool {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    let handle = stdout.as_raw_handle();
    handle.is_null() || handle == (-1isize) as RawHandle
}

/// Whether the program was started without a stdout. On a system other than Windows, a closed
/// stdout MAY read as one that discards its output, because Rust's runtime reopens it on
/// `/dev/null` before `main`, so there is nothing to see (lease-api.md, Output; architect,
/// 2026-11-19).
#[cfg(not(windows))]
fn stdout_is_missing(_stdout: &std::io::StdoutLock<'_>) -> bool {
    false
}

/// What to say of the change a run made, when it made one and its document did not reach stdout: a
/// `create`, `renew`, `release` or `touch` that succeeded has recorded its change, which stays recorded
/// when the document cannot be written (lease-api.md, Output). A `release` whose lease is not `released`
/// (an `unsatisfiable` one) changed nothing, and help, which is not a lease document, records
/// nothing. A `project create` made one when its document says `created`.
fn recorded_change(outcome: &Outcome) -> Option<String> {
    if outcome.exit_code != 0 {
        return None;
    }
    let doc: Value = serde_json::from_slice(&outcome.stdout).ok()?;
    let done = match outcome.sub? {
        Sub::Create => "recorded",
        Sub::Renew => "renewed",
        Sub::Release => "released",
        Sub::Resize => "replaced",
        Sub::Touch => "touched",
        Sub::Get | Sub::List | Sub::ProjectShow | Sub::CopyList => return None,
        Sub::ProjectDisks => {
            return Some(
                "The document could not be written. Run 'agentspace project disks <project>' without flags to check the disk terms.".to_owned(),
            );
        }
        Sub::ProjectLimits => {
            return Some(
                "The document could not be written. Run 'agentspace project limits <project>' \
                 without flags to see the current limits."
                    .to_owned(),
            );
        }
        Sub::CopyMake | Sub::CopyDelete => return Some(
            "The copy changed, but the answer could not be written. Run 'agentspace copy list' to check it.".to_owned()
        ),
        Sub::ProjectCreate => {
            return doc.get("created")?.as_bool()?.then(|| {
                "The project was added, but its document could not be written. Run the command \
                 again to see it."
                    .to_owned()
            });
        }
    };
    let state = doc.get("state")?.as_str()?;
    (done != "released" || state == "released").then(|| {
        format!(
            "The lease was {done}, but its document could not be written. Run 'agentspace lease \
             list --all' to see it."
        )
    })
}

/// Writes `data` and flushes, so a failure at either step is a failed write.
fn write_all(out: &mut dyn Write, data: &[u8]) -> std::io::Result<()> {
    out.write_all(data)?;
    out.flush()
}

/// Writes an outcome to the two streams and returns the exit code. A write to stdout that fails,
/// at the write or at the flush, is a failure whatever the run's result was: 0 MUST mean done
/// (lease-api.md, Output; D36), so the caller gets one `internal` error document on stderr and
/// exit 1. When stderr cannot be written either, the exit code is still 1. `out` is `None` when
/// the program has no stdout at all, which counts as a failed write.
fn deliver(outcome: Outcome, out: Option<&mut dyn Write>, err: &mut dyn Write) -> u8 {
    // An empty stdout is never written, so a run that failed has nothing to fail at.
    let wrote =
        outcome.stdout.is_empty() || out.is_some_and(|out| write_all(out, &outcome.stdout).is_ok());
    if !wrote {
        let place = match outcome.sub {
            Some(sub) => format!("{} failed", sub.line()),
            None => "agentspace lease failed".to_owned(),
        };
        let what = recorded_change(&outcome)
            .unwrap_or_else(|| "The document could not be written.".to_owned());
        let failed = failure(
            &LeaseError::internal(format!("{place}: {what}")),
            outcome.sub,
        );
        let _ = write_all(err, &failed.stderr);
        return failed.exit_code;
    }
    if !outcome.stderr.is_empty() {
        // The error document is the only report of the failure, and the exit code carries it when
        // this write fails.
        let _ = write_all(err, &outcome.stderr);
    }
    outcome.exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::{NoTokenStep, TalkStandIn};

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    /// A world with no environment at all, no drivers and a fixed clock. It names no ssh, and with
    /// no `SystemRoot` there is no Windows OpenSSH to find, so a run in it can start none (D172 K7).
    fn bare_world<R>(f: impl FnOnce(&World<'_>) -> R) -> R {
        let var = |_: &str| None;
        let now = || 1_800_000_000;
        let new_id = || "3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f".to_owned();
        let world = World {
            var: &var,
            cwd: None,
            own_exe: Path::new(""),
            now: &now,
            sleep: &|_: std::time::Duration| {},
            reach_bound: std::time::Duration::from_secs(60),
            new_id: &new_id,
            drivers: &[],
            token: &NoTokenStep,
            talk: &TalkStandIn::default(),
        };
        f(&world)
    }

    fn run_with(list: &[&str], runner: Runner<'_>) -> Outcome {
        bare_world(|world| execute_with(&args(list), world, runner))
    }

    #[test]
    fn a_panic_in_a_command_is_one_internal_document_and_exit_1() {
        let out = run_with(&["lease", "get", "x"], &|_, _| {
            panic!("a path /home/someone/secret")
        });
        assert_eq!(out.exit_code, 1);
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "{\"code\":\"internal\",\"message\":\"agentspace lease get failed: An unexpected failure stopped the command.\"}\n"
        );
    }

    #[test]
    fn a_panic_in_project_create_names_it_and_no_lease_command() {
        let out = run_with(&["project", "create", "x"], &|_, _| panic!("unexpected"));
        assert_eq!(out.exit_code, 1);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "{\"code\":\"internal\",\"message\":\"agentspace project create failed: An unexpected failure stopped the command.\"}\n"
        );
    }

    #[test]
    fn success_is_one_compact_document_and_a_line_feed_in_the_given_order() {
        let value: Value = serde_json::from_str(r#"{"id":"1","state":"ready","a":1}"#).unwrap();
        let out = run_with(&["lease", "list"], &move |_, _| Ok(value.clone()));
        assert_eq!(out.exit_code, 0);
        assert_eq!(out.stdout, b"{\"id\":\"1\",\"state\":\"ready\",\"a\":1}\n");
        assert!(out.stderr.is_empty());
    }

    #[test]
    fn an_error_document_carries_its_fields_and_the_codes_exit_code() {
        let out = run_with(&["lease", "get", "x"], &|_, _| {
            Err(LeaseError {
                code: ErrorCode::InvalidState,
                message: "Lease is ready.".to_owned(),
                field: None,
                lease_id: Some("3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f".to_owned()),
                state: Some("ready".to_owned()),
            })
        });
        assert_eq!(out.exit_code, 4);
        assert!(out.stdout.is_empty());
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "{\"code\":\"invalid_state\",\"message\":\"Lease is ready.\",\"lease_id\":\"3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f\",\"state\":\"ready\"}\n"
        );
    }

    #[test]
    fn a_message_is_never_empty_never_starts_with_a_space_and_never_holds_a_control_character() {
        for (given, shown) in [
            ("", "agentspace lease failed."),
            ("  x", "x"),
            ("a\nb", "a\\u000ab"),
        ] {
            let doc = error_document(&LeaseError::internal(given));
            let value: Value = serde_json::from_slice(&doc).unwrap();
            assert_eq!(value["message"], shown);
        }
    }

    #[test]
    fn exit_codes_are_the_tables() {
        let codes = [
            (ErrorCode::Internal, 1),
            (ErrorCode::Usage, 2),
            (ErrorCode::InvalidValue, 2),
            (ErrorCode::OutOfRange, 2),
            (ErrorCode::NotFound, 3),
            (ErrorCode::InvalidState, 4),
            (ErrorCode::SignInExpired, 1),
        ];
        for (code, exit) in codes {
            assert_eq!(code.exit_code(), exit);
        }
    }

    #[test]
    fn execute_in_runs_the_commands_in_the_world_given() {
        // No home and no state folder: list needs the default state folder, so it is the no-home
        // failure, and nothing on this machine is read.
        let out = bare_world(|world| execute_in(&args(&["lease", "list"]), world));
        assert_eq!(out.exit_code, 1);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            "{\"code\":\"internal\",\"message\":\"agentspace lease list failed: The home folder is not set (USERPROFILE is unset or empty), so agentspace cannot find its files. Nothing was changed.\"}\n"
        );
    }

    #[test]
    fn a_drawn_id_is_a_lowercase_uuid_v4() {
        assert_eq!(
            uuid_v4_from([0xff; 16]),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        assert_eq!(
            uuid_v4_from([0; 16]),
            "00000000-0000-4000-8000-000000000000"
        );
        let drawn = random_uuid_v4();
        assert_eq!(
            agentspace_values::lease_id(&drawn).as_deref(),
            Ok(drawn.as_str())
        );
        assert_ne!(drawn, random_uuid_v4());
    }

    #[test]
    fn a_recorded_change_whose_document_fails_says_it_was_made() {
        let failed = |sub: Sub, doc: &str| {
            let outcome = Outcome {
                exit_code: 0,
                stdout: format!("{doc}\n").into_bytes(),
                stderr: Vec::new(),
                sub: Some(sub),
            };
            let mut out = Broken::new(true, false);
            let mut err = Broken::new(false, false);
            assert_eq!(deliver(outcome, Some(&mut out), &mut err), 1);
            let value: Value = serde_json::from_slice(&err.got).unwrap();
            value["message"].as_str().unwrap().to_owned()
        };
        let made = |sub: &str, done: &str| {
            format!(
                "agentspace lease {sub} failed: The lease was {done}, but its document could not \
                 be written. Run 'agentspace lease list --all' to see it."
            )
        };
        assert_eq!(
            failed(Sub::Create, r#"{"state":"ready"}"#),
            made("create", "recorded")
        );
        assert_eq!(
            failed(Sub::Renew, r#"{"state":"ready"}"#),
            made("renew", "renewed")
        );
        assert_eq!(
            failed(Sub::Release, r#"{"state":"released"}"#),
            made("release", "released")
        );
        assert_eq!(
            failed(Sub::Release, r#"{"state":"unsatisfiable"}"#),
            "agentspace lease release failed: The document could not be written."
        );
        assert_eq!(
            failed(Sub::Get, r#"{"state":"ready"}"#),
            "agentspace lease get failed: The document could not be written."
        );
        assert_eq!(
            failed(Sub::ProjectCreate, r#"{"name":"demo","created":true}"#),
            "agentspace project create failed: The project was added, but its document could not be \
             written. Run the command again to see it."
        );
        assert_eq!(
            failed(Sub::ProjectCreate, r#"{"name":"demo","created":false}"#),
            "agentspace project create failed: The document could not be written."
        );
    }

    /// A writer that fails at the write, or at the flush only.
    struct Broken {
        fail_write: bool,
        fail_flush: bool,
        got: Vec<u8>,
    }

    impl Broken {
        fn new(fail_write: bool, fail_flush: bool) -> Broken {
            Broken {
                fail_write,
                fail_flush,
                got: Vec::new(),
            }
        }
    }

    impl Write for Broken {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.fail_write {
                return Err(std::io::Error::other("no space"));
            }
            self.got.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            if self.fail_flush {
                Err(std::io::Error::other("no space"))
            } else {
                Ok(())
            }
        }
    }

    fn good_outcome(sub: Option<Sub>) -> Outcome {
        Outcome {
            exit_code: 0,
            stdout: b"{\"a\":1}\n".to_vec(),
            stderr: Vec::new(),
            sub,
        }
    }

    const FAILED_WRITE: &str = "{\"code\":\"internal\",\"message\":\"agentspace lease failed: The document could not be written.\"}\n";

    #[test]
    fn a_stdout_write_that_fails_is_one_internal_document_on_stderr_and_exit_1() {
        let mut out = Broken::new(true, false);
        let mut err = Broken::new(false, false);
        assert_eq!(deliver(good_outcome(None), Some(&mut out), &mut err), 1);
        assert_eq!(String::from_utf8(err.got).unwrap(), FAILED_WRITE);
        assert!(out.got.is_empty());
    }

    #[test]
    fn a_stdout_flush_that_fails_is_a_failed_write() {
        let mut out = Broken::new(false, true);
        let mut err = Broken::new(false, false);
        assert_eq!(deliver(good_outcome(None), Some(&mut out), &mut err), 1);
        assert_eq!(String::from_utf8(err.got).unwrap(), FAILED_WRITE);
    }

    #[test]
    fn a_failed_write_after_a_subcommand_names_it() {
        let mut out = Broken::new(true, false);
        let mut err = Broken::new(false, false);
        assert_eq!(
            deliver(good_outcome(Some(Sub::Create)), Some(&mut out), &mut err),
            1
        );
        assert_eq!(
            String::from_utf8(err.got).unwrap(),
            "{\"code\":\"internal\",\"message\":\"agentspace lease create failed: The document could not be written.\"}\n"
        );
    }

    #[test]
    fn exit_1_stands_when_stderr_cannot_be_written_either() {
        for (fail_write, fail_flush) in [(true, false), (false, true)] {
            let mut out = Broken::new(true, false);
            let mut err = Broken::new(fail_write, fail_flush);
            assert_eq!(deliver(good_outcome(None), Some(&mut out), &mut err), 1);
        }
    }

    #[test]
    fn a_stdout_that_works_leaves_the_exit_code_alone() {
        let mut out = Broken::new(false, false);
        let mut err = Broken::new(false, false);
        assert_eq!(deliver(good_outcome(None), Some(&mut out), &mut err), 0);
        assert_eq!(out.got, b"{\"a\":1}\n");
        assert!(err.got.is_empty());
    }

    #[test]
    fn a_failed_run_keeps_its_own_exit_code_when_stderr_cannot_be_written() {
        let outcome = failure(
            &LeaseError {
                code: ErrorCode::NotFound,
                message: "x".to_owned(),
                field: None,
                lease_id: None,
                state: None,
            },
            Some(Sub::Get),
        );
        let mut out = Broken::new(true, false);
        let mut err = Broken::new(true, false);
        assert_eq!(deliver(outcome, Some(&mut out), &mut err), 3);
    }

    #[test]
    fn no_stdout_at_all_is_a_failed_write() {
        let mut err = Broken::new(false, false);
        assert_eq!(deliver(good_outcome(None), None, &mut err), 1);
        assert_eq!(String::from_utf8(err.got).unwrap(), FAILED_WRITE);
    }

    #[test]
    fn no_stdout_at_all_leaves_a_run_with_nothing_to_write_alone() {
        let outcome = failure(&LeaseError::internal("x"), None);
        let mut err = Broken::new(false, false);
        assert_eq!(deliver(outcome, None, &mut err), 1);
        assert_eq!(
            String::from_utf8(err.got).unwrap(),
            "{\"code\":\"internal\",\"message\":\"x\"}\n"
        );
    }

    fn no_runner(_: ParsedCommand, _: &World<'_>) -> Result<Value, LeaseError> {
        panic!("help never reaches a command")
    }
    const NO_RUNNER: Runner<'static> = &no_runner;

    #[test]
    fn help_names_the_subcommand_only_when_read_before_the_first_help_request() {
        let at = |list: &[&str]| run_with(list, NO_RUNNER).sub;
        assert_eq!(at(&["lease", "create", "--help"]), Some(Sub::Create));
        assert_eq!(at(&["lease", "--help", "create"]), None);
        assert_eq!(at(&["--help", "lease", "create"]), None);
        assert_eq!(at(&["--help"]), None);
    }

    #[test]
    fn a_failed_write_of_help_names_the_subcommand_read_before_the_help_request() {
        let failed = |list: &[&str]| {
            let outcome = run_with(list, NO_RUNNER);
            assert_eq!(outcome.exit_code, 0);
            let mut out = Broken::new(true, false);
            let mut err = Broken::new(false, false);
            assert_eq!(deliver(outcome, Some(&mut out), &mut err), 1);
            String::from_utf8(err.got).unwrap()
        };
        assert_eq!(
            failed(&["lease", "create", "--help"]),
            "{\"code\":\"internal\",\"message\":\"agentspace lease create failed: The document could not be written.\"}\n"
        );
        assert_eq!(failed(&["lease", "--help", "create"]), FAILED_WRITE);
        assert_eq!(failed(&["--help", "lease", "create"]), FAILED_WRITE);
    }

    thread_local! {
        /// How many panics the recording hook was handed on this thread.
        static REPORTED: Cell<u32> = const { Cell::new(0) };
    }

    #[test]
    fn a_panic_in_a_run_is_not_reported_and_one_outside_a_run_is() {
        // Puts a recording hook under the same wrapping, so this test sees what the wrapping hands
        // on. A panic on another thread reaches the recording hook but is counted on that thread
        // only. This test MUST NOT call `install_hook` itself: the next test needs to see that a
        // run does.
        let installed = std::panic::take_hook();
        std::panic::set_hook(silenced_during_a_run(Box::new(|_| {
            REPORTED.with(|n| n.set(n.get() + 1));
        })));

        let out = run_with(&["lease", "get", "x"], &|_, _| panic!("inside a run"));
        assert_eq!(out.exit_code, 1);
        let inside = REPORTED.with(Cell::get);

        let outside = catch_unwind(|| panic!("outside a run"));
        assert!(outside.is_err());
        let after = REPORTED.with(Cell::get);

        std::panic::set_hook(installed);
        assert_eq!(inside, 0, "A panic in a run MUST NOT be reported");
        assert_eq!(after, 1, "A panic outside a run MUST be reported");
    }

    #[test]
    fn a_run_installs_the_hook_that_keeps_a_panic_report_off_stderr() {
        run_with(&["lease", "get", "x"], &|_, _| panic!("inside a run"));
        assert!(HOOK.is_completed());
    }
}
