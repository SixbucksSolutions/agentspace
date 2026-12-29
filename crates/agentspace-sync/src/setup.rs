//! How a provisioning run sets a host up over two connections that are open at the same time
//! (docs/operator.md, provision; D244 B3), on a platform that has the seam's set-up row
//! ([`HostSetup`], whose text gives the form of the archive and of the host's lines).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The first connection** carries the archive ([`crate::archive`]) on its stdin, and its stdout is read
//!   line by line. The host's script does every step. **The second** carries the localswim CLI, which is
//!   built and compressed beside the first.
//! - **Only the line `finished` says that a host is set up**, whatever the connection's exit code is.
//! - **No child's stderr is read through a pipe** (D138 S1). It and the second connection's stdout go where
//!   the run's own go.
//! - **A run MUST NOT wait for a pipe or an ssh that has nothing more to say**: once the ssh has ended, its
//!   pipe has, or a last line is read, the rest is waited for [`GRACE`] and no longer. An ssh that is still
//!   there then is ended, by the [`Child`] that this module holds and in no other way.
//! - **A connection that ends with neither `finished` nor `failed` is lost**, and the whole archive is sent
//!   again over a new one. The host's lines of a run that this one has read are passed over as far as they
//!   were read, so each is acted on once.
//!   - **A lost connection that gave a line of the script's is made again at once**, with the instance still
//!     noted ready and no call of AWS's. The host was there a moment ago, and its patch run may still be under
//!     way, which the start and wait would wait for.
//!   - **One that gave none is made again only after the host is started and waited for** as the run's step 5
//!     does. So when a host restarts for its patch run, the new connection made at once fails without a line,
//!     and the one after it waits for the host.
//!   - An ssh waits 2 minutes at most for the host's first line ([`CONNECT_TIMEOUT`]), so a host that is
//!     restarting holds none.
//! - **It gives up when [`LOST_LIMIT`] connections that gave a line were lost, the ones the host itself calls
//!   `lost` among them, or when no connection has said anything for [`AWAY_LIMIT`]**, counted from the loss.
//!   The time a connection was open and silent, as in a long patch run, MUST NOT count, and neither MUST a
//!   start and wait that ended well. Each loss is on one of the two, so the new tries end.
//! - **The operator's certificate is signed anew for each new try**, since it is good for one hour and a
//!   patch run may take half of one.
//! - **A set-up that fails MUST NOT return while the localswim CLI is still built or sent**, so that no
//!   program of the run's is left behind it.
//! - **Every ssh is started through [`agentspace_run::start_guarded`]**, with the environment
//!   `agentspace-run` gives every program.

use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use agentspace_hosts::{HostKey, SetupCause};
use agentspace_operator_api::{
    Aws, Context, Failure, HostPlatform, HostSetup, LocalswimTarget, Say,
};
use agentspace_run::Program;

use crate::files::{self, Places};
use crate::provision::error_text;
use crate::{Seams, archive, go, step_failed, steps};

/// What every line of the host's starts with.
const PREFIX: &[u8] = b"agentspace-setup: ";
/// The most of one line that is kept. The rest of a longer one is passed over.
const LINE_LIMIT: usize = 64 * 1024;
/// How long the rest of a connection that is over is waited for.
const GRACE: Duration = Duration::from_secs(5);
/// How often a connection's ssh and the localswim CLI are looked at while nothing is read.
const TICK: Duration = Duration::from_millis(100);
/// The lost connection that is the last, of those that gave a line of the script's.
const LOST_LIMIT: u32 = 4;
/// How long the run tries to hear from a host again.
const AWAY_LIMIT: Duration = Duration::from_secs(10 * 60);
/// The pause before a new try.
const PAUSE: Duration = Duration::from_secs(5);
/// How often a localswim connection that was lost is made again.
const LOCALSWIM_TRIES: u32 = 3;
/// ssh's own exit code, for a connection that was not made or was lost.
const SSH_LOST: i32 = 255;
/// How long an ssh waits for the host's first line. A host that restarts can take a connection and never
/// send one, and without this such an ssh waits for ever (D189 H1).
const CONNECT_TIMEOUT: &str = "ConnectTimeout=120";
/// The step a failure names before the host has named one.
const FIRST_STEP: &str = "connect";
/// The step the host names for an archive it refuses.
const UNPACK_STEP: &str = "unpack";
/// The step after whose end the tokens are pushed.
const PATCH_STEP: &str = "patch";
/// The step whose failure is the run's `bootstrap` cause; every other step's is `sync`.
const BOOTSTRAP_STEP: &str = "bootstrap";
const LOCALSWIM_FAILED: &str = "agentspace: Installing the localswim CLI failed.";

/// Writes one `setup` line of the run's log: its outcome, a field, and the reason.
pub(crate) type Note<'a> = dyn Fn(&str, Option<&str>, Option<&str>) + 'a;

/// The host a run sets up, and what it is reached through.
pub(crate) struct On<'a> {
    pub ctx: &'a Context,
    pub aws: &'a dyn Aws,
    pub say: &'a dyn Say,
    pub seams: &'a Seams<'a>,
    pub platform: &'a dyn HostPlatform,
    pub key: &'a HostKey,
    /// Its instance, and its region.
    pub id: &'a str,
    pub region: &'a str,
    /// The CA's check, then the host's access: `lease_disks::prepare` in a real run.
    pub sign: &'a dyn Fn() -> Result<(), Failure>,
    pub note: &'a Note<'a>,
}

/// A set-up that failed: the failure, and the cause it leaves for a lease that waits.
pub(crate) struct Stopped {
    pub failure: Failure,
    pub cause: SetupCause,
}

impl From<Failure> for Stopped {
    /// A failure of no step of the host's.
    fn from(failure: Failure) -> Stopped {
        Stopped {
            failure,
            cause: SetupCause::Sync,
        }
    }
}

/// Sets the host up, its token push beside the bootstrap, and writes `setup done`, or `setup done; the patch run failed, see
/// the host's journal`. The caller logs a failure, as `setup failed`. **`Ok` means that the host's script said
/// `finished`, and that the localswim CLI is in place or the laptop has none to send.**
///
/// The instance MUST be noted ready, as it is after the run's step 5.
pub(crate) fn set_up(on: &On<'_>, setup: &HostSetup) -> Result<(), Stopped> {
    (on.sign)()?;
    let archive = Arc::new(archive_for(on, setup)?);
    let ssh = agentspace_run::ssh_found(on.ctx)?;
    (on.note)("begun", None, None);
    on.say.progress("Setting the host up...", None);
    let mut localswim = Localswim::start(on, setup, &ssh)?;
    let mut run = Run::default();
    let followed = follow(on, setup, &ssh, &archive, &mut run, &mut localswim);
    // Whatever came of the set-up, nothing of the localswim CLI's is still running after this.
    localswim.wait(on);
    followed?;
    localswim.settle(on)?;
    push(on, &mut run);
    let done = if run.patch_failed {
        "done; the patch run failed, see the host's journal"
    } else {
        "done"
    };
    (on.note)(done, None, None);
    on.say.progress(&format!("Set up: {}", on.id), None);
    Ok(())
}

/// The token push, once for each run of the host's script. It needs nothing that the bootstrap brings, so it
/// is made beside it, as soon as the patch run is over and no restart is due.
fn push(on: &On<'_>, run: &mut Run) {
    if !std::mem::replace(&mut run.pushed, true) {
        let alias = on.key.operator_alias();
        (on.seams.push)(on.ctx, on.say, on.id, &alias, &on.key.host_name());
    }
}

/// The archive for the host: the platform's own files, the CA's derived public key line, which is never the
/// laptop's file as it is (D181 H1), and the laptop's `CLAUDE.md`.
fn archive_for(on: &On<'_>, setup: &HostSetup) -> Result<Vec<u8>, Failure> {
    let places = Places::new(on.ctx);
    let rows = on.platform.sync_plan()?;
    let ca_line = crate::deploy::ca_key_for_stack(&places.ca_public_key())?;
    let path = places.claude_md();
    let claude_md = path.exists().then(|| read(&path)).transpose()?;
    let ca_line = format!("{ca_line}\n");
    archive::build(setup, &rows, ca_line.as_bytes(), claude_md.as_deref())
}

/// The bytes of the laptop's file at `path`.
fn read(path: &std::path::Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(path).map_err(|e| {
        step_failed(&format!(
            "agentspace: Cannot read {}: {}.",
            path.display(),
            error_text(&e)
        ))
    })
}

// ---------------------------------------------------------------- The host's lines

/// One line of the host's, without its prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    /// A run of the host's script, by its number.
    Begun(String),
    Step(String),
    Done {
        name: String,
        seconds: u64,
    },
    Warning(String),
    PatchFailed,
    /// Its step, when the line names one, and why.
    Failed {
        name: Option<String>,
        why: String,
    },
    Finished,
    Lost,
}

/// The line `raw` holds after the prefix, or `None` for one that is not known. A byte that is not UTF-8 is
/// U+FFFD, and a control character `?`, so nothing of the host's reaches a terminal or the log as one.
fn parse(raw: &[u8]) -> Option<Line> {
    let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
    let text: String = String::from_utf8_lossy(raw)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    let (word, rest) = text.split_once(' ').unwrap_or((&text, ""));
    let is_number = |s: &str| (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    match word {
        "begun" if is_number(rest) => Some(Line::Begun(rest.to_string())),
        "step" if is_step_name(rest) => Some(Line::Step(rest.to_string())),
        "done" => {
            let (name, seconds) = rest.split_once(' ')?;
            let seconds = Some(seconds).filter(|s| is_number(s))?.parse().ok()?;
            let name = Some(name).filter(|n| is_step_name(n))?.to_string();
            Some(Line::Done { name, seconds })
        }
        "warning" if !rest.is_empty() => Some(Line::Warning(rest.to_string())),
        "patch-failed" if rest.is_empty() => Some(Line::PatchFailed),
        // A failure is one whatever its form is.
        "failed" => {
            let (name, more) = rest.split_once(' ').unwrap_or((rest, ""));
            let (seconds, why) = more.split_once(' ').unwrap_or((more, ""));
            let why = if is_number(seconds) { why } else { more };
            let why = why.trim().trim_end_matches('.');
            Some(Line::Failed {
                name: is_step_name(name).then(|| name.to_string()),
                why: if why.is_empty() {
                    "it gave no reason".to_string()
                } else {
                    why.to_string()
                },
            })
        }
        "finished" if is_number(rest) => Some(Line::Finished),
        "lost" if rest.is_empty() => Some(Line::Lost),
        _ => None,
    }
}

/// Whether `name` can be a step's: 1 to 32 lowercase letters, digits and `-`.
fn is_step_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (1..=32).contains(&name.len()) && name.bytes().all(plain)
}

/// What the host's lines have said so far, over every connection.
#[derive(Default)]
struct Run {
    /// The last run of the host's script that was read, by its number. Runs come one after another, so an
    /// earlier one is never met again.
    number: Option<String>,
    /// How many of its lines after `begun` were read, over every connection.
    read: usize,
    /// How many of them this connection has given, `None` before its `begun`.
    given: Option<usize>,
    /// The last step that was started.
    step: Option<String>,
    /// Whether this boot's patch run ended as failed, by the last run of the script.
    patch_failed: bool,
    /// Whether the tokens were pushed since that run began.
    pushed: bool,
}

impl Run {
    /// The step a failure names.
    fn step(&self) -> &str {
        self.step.as_deref().unwrap_or(FIRST_STEP)
    }

    /// The line in `raw`, one line of the first connection's stdout, when it has to be acted on. A line that
    /// is not the script's or is not known is `None`, and so is one of a run this one has read as far as that.
    /// **A last line is never passed over.**
    fn take(&mut self, raw: &[u8]) -> Option<Line> {
        let line = parse(raw.strip_prefix(PREFIX)?);
        if let Some(Line::Begun(number)) = &line {
            if self.number.as_ref() != Some(number) {
                self.number = Some(number.clone());
                self.read = 0;
                self.patch_failed = false;
                self.pushed = false;
            }
            self.given = Some(0);
            return line;
        }
        // It is the follower's own word and not one of the run's lines, so it takes no place among them: the
        // same run can be met again after it.
        if line == Some(Line::Lost) {
            return line;
        }
        let mut seen = false;
        if let Some(given) = &mut self.given {
            *given += 1;
            seen = *given <= self.read;
            self.read = self.read.max(*given);
        }
        line.filter(|l| !seen || matches!(l, Line::Failed { .. } | Line::Finished))
    }
}

/// The failure of the step `step`, `why` being what follows it, with the cause it leaves. The host has its
/// output only for a step of the script's own.
fn stopped(step: &str, why: &str) -> Stopped {
    let output = match step {
        FIRST_STEP | UNPACK_STEP => "",
        _ => " Its output is in /run/agentspace-setup/output on the host.",
    };
    Stopped {
        failure: step_failed(&format!(
            "agentspace: The set-up of the host failed at its step '{step}': {why}.{output}"
        )),
        cause: cause_at(step),
    }
}

/// The cause that a failure at the step `step` leaves for a lease that waits.
fn cause_at(step: &str) -> SetupCause {
    if step == BOOTSTRAP_STEP {
        SetupCause::Bootstrap
    } else {
        SetupCause::Sync
    }
}

// ---------------------------------------------------------------- The first connection

/// How one connection ended.
enum End {
    Finished,
    /// The step that failed, when the host named one, and why.
    Failed(Option<String>, String),
    Lost {
        /// Whether it had read any line of the script's.
        heard: bool,
        /// What is known of the end.
        how: String,
    },
}

/// Follows the host's script to its end, over as many connections as that takes.
fn follow(
    on: &On<'_>,
    setup: &HostSetup,
    ssh: &Program,
    archive: &Arc<Vec<u8>>,
    run: &mut Run,
    localswim: &mut Localswim,
) -> Result<(), Stopped> {
    let clock = on.seams.clock;
    let mut lost = 0;
    let mut away_since = None;
    loop {
        let (heard, how) = match connect(on, setup, ssh, archive, run, localswim)? {
            End::Finished => return Ok(()),
            End::Failed(step, why) => {
                let step = step.unwrap_or_else(|| run.step().to_string());
                return Err(stopped(&step, &why));
            }
            End::Lost { heard, how } => (heard, how),
        };
        let now = clock.now();
        if heard {
            away_since = None;
            lost += 1;
        }
        let since = *away_since.get_or_insert(now);
        if lost >= LOST_LIMIT {
            let why = format!("its connection was lost {lost} times, and the last one {how}");
            return Err(stopped(run.step(), &why));
        }
        if now.saturating_sub(since) >= AWAY_LIMIT {
            let minutes = AWAY_LIMIT.as_secs() / 60;
            let why = format!(
                "the host said nothing for {minutes} minutes, and the last connection {how}"
            );
            return Err(stopped(run.step(), &why));
        }
        let reason = format!(
            "The connection {how}, at the step '{}'; the run connects again.",
            run.step()
        );
        (on.note)("lost", None, Some(&reason));
        on.say.progress(&reason, None);
        clock.sleep(PAUSE);
        let reached = if heard {
            // The host was there a moment ago, so its instance stays noted and AWS is asked nothing.
            Ok(())
        } else {
            let from = clock.now();
            let reached = start_and_wait(on);
            away_since = Some(since + clock.now().saturating_sub(from));
            reached
        };
        reached
            .and_then(|()| (on.sign)())
            .map_err(|failure| Stopped {
                failure,
                cause: cause_at(run.step()),
            })?;
    }
}

/// The host started and waited for as the run's step 5 does, and noted ready again. What the run knew of the
/// instance is over before that.
fn start_and_wait(on: &On<'_>) -> Result<(), Failure> {
    agentspace_run::forget_ready_instance();
    agentspace_box::start_and_wait_for_on(
        on.aws,
        on.region,
        on.say,
        on.seams.clock,
        on.id,
        &on.key.operator_alias(),
        on.platform,
        &crate::LoggedStart::operator(on.ctx, on.key),
    )?;
    agentspace_run::note_ready_instance(on.id);
    Ok(())
}

/// One connection with the whole archive, its lines acted on as they are read, to its end.
fn connect(
    on: &On<'_>,
    setup: &HostSetup,
    ssh: &Program,
    archive: &Arc<Vec<u8>>,
    run: &mut Run,
    localswim: &mut Localswim,
) -> Result<End, Failure> {
    let alias = on.key.operator_alias();
    let archive = Arc::clone(archive);
    let mut child = start_ssh(ssh, &alias, &setup.run_command, archive, Stdio::piped())?;
    let lines = lines_of(child.stdout.take());
    run.given = None;
    let (mut heard, mut last, mut code) = (false, None, None);
    // Set once the reader has reached the pipe's end.
    let mut read_out = false;
    let mut until = None;
    loop {
        localswim.look(on);
        match lines.recv_timeout(TICK) {
            Ok(raw) => {
                heard |= raw.starts_with(PREFIX);
                if last.is_none()
                    && let Some(line) = run.take(&raw)
                {
                    last = act(on, run, line);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if read_out {
                    std::thread::sleep(TICK);
                }
                read_out = true;
            }
        }
        if code.is_none() {
            code = child.try_wait().ok().flatten();
        }
        // Nothing follows a last line, so only the ssh's own end is still waited for after one.
        let said_all = read_out || last.is_some();
        if code.is_some() && said_all {
            break;
        }
        if code.is_some() || said_all {
            let until = *until.get_or_insert_with(|| Instant::now() + GRACE);
            if Instant::now() >= until {
                break;
            }
        }
    }
    if code.is_none() {
        // This ssh has nothing more to give. It is this function's own child, and is ended by it alone.
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(match last {
        Some(Last::Finished) => End::Finished,
        Some(Last::Failed(step, why)) => End::Failed(step, why),
        Some(Last::Lost) => End::Lost {
            heard,
            how: "said that the set-up had stopped before its end".to_string(),
        },
        None => End::Lost {
            heard,
            how: match code.and_then(|status| status.code()) {
                Some(code) => format!("ended with exit code {code}"),
                None => "ended".to_string(),
            },
        },
    })
}

/// A line that nothing follows.
enum Last {
    Finished,
    Failed(Option<String>, String),
    Lost,
}

/// Does what one line asks for, and gives the last one back.
fn act(on: &On<'_>, run: &mut Run, line: Line) -> Option<Last> {
    match line {
        Line::Begun(_) => {}
        Line::Step(name) => {
            on.say
                .progress(&format!("Setting the host up: {name}..."), None);
            run.step = Some(name);
        }
        Line::Done { name, seconds } => {
            note_part(on, &name, seconds);
            if name == PATCH_STEP {
                push(on, run);
            }
        }
        // It is not printed: the host's own output, which goes to stderr, has said it.
        Line::Warning(text) => (on.note)("warning", None, Some(&text)),
        Line::PatchFailed => {
            run.patch_failed = true;
            on.say.warning(&format!(
                "agentspace: The patch run on {} failed; the set-up goes on without it. Check: ssh {} {}",
                on.id,
                on.key.operator_alias(),
                on.platform.patch_messages().log_command
            ));
        }
        Line::Failed { name, why } => return Some(Last::Failed(name, why)),
        Line::Finished => return Some(Last::Finished),
        Line::Lost => return Some(Last::Lost),
    }
    None
}

/// `setup part name=<name> seconds=<n>`.
fn note_part(on: &On<'_>, name: &str, seconds: u64) {
    let field = format!("name={name} seconds={seconds}");
    (on.note)("part", Some(&field), None);
}

/// One ssh with forwards cleared, `alias`, and `command` as its last argument. Its stdin is a pipe that
/// `stdin` is written to from a thread of its own, and its stderr is the run's.
///
/// That thread is not waited for: a write that fails because the ssh has ended is no error, and one that
/// waits for a pipe somebody else holds open MUST NOT hold the run.
fn start_ssh(
    ssh: &Program,
    alias: &str,
    command: &str,
    stdin: Arc<Vec<u8>>,
    stdout: Stdio,
) -> Result<Child, Failure> {
    let mut cmd = Command::new(&ssh.path);
    let options = ["-o", steps::CLEAR_FORWARDS, "-o", CONNECT_TIMEOUT];
    cmd.args(options)
        .args([alias, command])
        .stdin(Stdio::piped())
        .stdout(stdout);
    agentspace_run::prepare_child_env(&mut cmd);
    let mut child =
        agentspace_run::start_guarded(&mut cmd).map_err(|_| step_failed(&ssh.cannot_start))?;
    if let Some(mut pipe) = child.stdin.take() {
        std::thread::spawn(move || {
            let _ = pipe.write_all(&stdin);
            // Dropping the pipe closes it.
        });
    }
    Ok(child)
}

/// The lines of `from`, as a thread of its own reads them. The channel ends when the pipe does, and the
/// thread when the pipe or the receiver does.
fn lines_of(from: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (give, lines) = sync_channel(256);
    if let Some(from) = from {
        std::thread::spawn(move || read_lines(from, |line| give.send(line).is_ok()));
    }
    lines
}

/// Gives each whole line of `from`, without its line feed, until its end or until `give` wants no more. A line
/// over [`LINE_LIMIT`] is given cut to it, and a last one with no line feed is not whole and is not given.
fn read_lines(mut from: impl Read, mut give: impl FnMut(Vec<u8>) -> bool) {
    let mut buffer = [0u8; 8192];
    let mut line = Vec::new();
    loop {
        let n = match from.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        for piece in buffer[..n].split_inclusive(|b| *b == b'\n') {
            let text = piece.strip_suffix(b"\n").unwrap_or(piece);
            let room = LINE_LIMIT - line.len();
            line.extend_from_slice(&text[..text.len().min(room)]);
            if text.len() < piece.len() && !give(std::mem::take(&mut line)) {
                return;
            }
        }
    }
}

// ---------------------------------------------------------------- The localswim CLI

/// What the second connection came to.
enum Sent {
    InPlace,
    /// The connection was not made or was lost: the compressed CLI, for another try.
    Lost(Arc<Vec<u8>>),
    Failed(Failure),
}

/// The localswim CLI of one set-up, built, compressed and sent by a thread of its own.
struct Localswim {
    /// The thread, while it has not been seen to end.
    thread: Option<JoinHandle<Sent>>,
    /// When it was started, by the seams' clock.
    started: Duration,
    /// What it came to, `None` while it runs and for a laptop with nothing to send.
    sent: Option<Sent>,
    ssh: Program,
    alias: String,
    command: String,
}

/// What the thread needs, all its own.
struct Job {
    go: PathBuf,
    checkout: PathBuf,
    out: PathBuf,
    target: LocalswimTarget,
    ssh: Program,
    alias: String,
    command: String,
    instance_id: String,
}

impl Localswim {
    /// Starts the build and what follows it, or says that the laptop has nothing to build it with, as `sync`
    /// does.
    fn start(on: &On<'_>, setup: &HostSetup, ssh: &Program) -> Result<Localswim, Failure> {
        let mut localswim = Localswim {
            thread: None,
            started: on.seams.clock.now(),
            sent: None,
            ssh: ssh.clone(),
            alias: on.key.operator_alias(),
            command: setup.localswim_command.clone(),
        };
        let checkout = on.seams.localswim_checkout.clone();
        let Some(go) = (on.seams.find_go)().filter(|_| checkout.is_dir()) else {
            on.say.progress(
                "Skipping the localswim CLI: Go or C:\\Projects\\localswim is missing on the laptop.",
                None,
            );
            return Ok(localswim);
        };
        let target = on.platform.sync_plan()?.localswim;
        let folder = on.seams.folder.path(&Places::new(on.ctx))?;
        let job = Job {
            go,
            checkout,
            out: files::localswim_build(&folder, &target),
            target,
            ssh: ssh.clone(),
            alias: localswim.alias.clone(),
            command: localswim.command.clone(),
            instance_id: on.id.to_string(),
        };
        let platform = on.platform.platform();
        on.say.progress(
            &format!("Building the localswim CLI for {platform}..."),
            None,
        );
        localswim.thread = Some(std::thread::spawn(move || job.run()));
        Ok(localswim)
    }

    /// Takes what the thread came to, once it has ended, and writes the part's line.
    fn look(&mut self, on: &On<'_>) {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            self.wait(on);
        }
    }

    /// [`Localswim::look`], which waits for the thread's end.
    fn wait(&mut self, on: &On<'_>) {
        let Some(thread) = self.thread.take() else {
            return;
        };
        let sent = thread
            .join()
            .unwrap_or_else(|_| Sent::Failed(step_failed(LOCALSWIM_FAILED)));
        self.end(on, sent);
    }

    fn end(&mut self, on: &On<'_>, sent: Sent) {
        if matches!(sent, Sent::InPlace) {
            let took = on.seams.clock.now().saturating_sub(self.started);
            note_part(on, "localswim", took.as_secs());
            on.say.progress("Installed the localswim CLI.", None);
        }
        self.sent = Some(sent);
    }

    /// Once the host is set up and the thread has ended: a connection that was lost is made again,
    /// [`LOCALSWIM_TRIES`] times at most. `Ok` when the CLI is in place, or the laptop has none.
    fn settle(mut self, on: &On<'_>) -> Result<(), Failure> {
        let mut tries = 0;
        loop {
            match self.sent.take() {
                None | Some(Sent::InPlace) => return Ok(()),
                Some(Sent::Failed(failure)) => return Err(failure),
                Some(Sent::Lost(_)) if tries == LOCALSWIM_TRIES => {
                    return Err(step_failed(LOCALSWIM_FAILED));
                }
                Some(Sent::Lost(zipped)) => {
                    if tries > 0 {
                        on.seams.clock.sleep(PAUSE);
                    }
                    tries += 1;
                    on.say
                        .progress("Sending the localswim CLI to the instance again...", None);
                    (on.sign)()?;
                    let sent = send(&self.ssh, &self.alias, &self.command, zipped);
                    self.end(on, sent);
                }
            }
        }
    }
}

impl Job {
    fn run(self) -> Sent {
        // The note is a thread's own, and this one's ssh goes to the same instance.
        agentspace_run::note_ready_instance(&self.instance_id);
        if !go::build(&self.go, &self.checkout, &self.out, &self.target) {
            return Sent::Failed(step_failed(crate::syncing::BUILD_FAILED));
        }
        match read(&self.out).and_then(|built| archive::gzip(&built)) {
            Ok(zipped) => send(&self.ssh, &self.alias, &self.command, Arc::new(zipped)),
            Err(failure) => Sent::Failed(failure),
        }
    }
}

/// One connection that gives `zipped` to the host's own install of the CLI.
fn send(ssh: &Program, alias: &str, command: &str, zipped: Arc<Vec<u8>>) -> Sent {
    let started = start_ssh(ssh, alias, command, Arc::clone(&zipped), Stdio::inherit());
    let ended = match started {
        Ok(mut child) => child.wait().ok().and_then(|status| status.code()),
        Err(failure) => return Sent::Failed(failure),
    };
    match ended {
        Some(0) => Sent::InPlace,
        Some(SSH_LOST) => Sent::Lost(zipped),
        _ => Sent::Failed(step_failed(LOCALSWIM_FAILED)),
    }
}

#[cfg(test)]
mod tests {
    // The tests that make a connection start programs, so they are in tests/two_connections.rs, a binary of
    // their own (D162 R2).
    use super::*;

    fn text(s: &str) -> Option<Line> {
        parse(s.as_bytes())
    }

    fn failed(name: Option<&str>, why: &str) -> Option<Line> {
        Some(Line::Failed {
            name: name.map(str::to_string),
            why: why.to_string(),
        })
    }

    #[test]
    fn each_known_line_is_read_and_no_other_is() {
        let done = |name: &str, seconds| {
            Some(Line::Done {
                name: name.to_string(),
                seconds,
            })
        };
        let twenty = "12345678901234567890";
        assert_eq!(text("begun 7"), Some(Line::Begun("7".to_string())));
        assert_eq!(
            text(&format!("begun {twenty}")),
            Some(Line::Begun(twenty.to_string()))
        );
        assert_eq!(text("step patch"), Some(Line::Step("patch".to_string())));
        assert_eq!(text("done patch 0"), done("patch", 0));
        assert_eq!(text("done patch 12\r"), done("patch", 12));
        assert_eq!(text("warning a b"), Some(Line::Warning("a b".to_string())));
        assert_eq!(text("patch-failed"), Some(Line::PatchFailed));
        assert_eq!(text("finished 40"), Some(Line::Finished));
        assert_eq!(text("lost"), Some(Line::Lost));
        for unknown in [
            "",
            " ",
            "begun",
            "begun x",
            "begun 123456789012345678901",
            "step",
            "step Two words",
            "step a b",
            "done patch",
            "done patch x",
            "done patch -1",
            "warning",
            "patch-failed now",
            "finished",
            "finished soon",
            "Finished 40",
            "unfinished 40",
            "lost it",
            "news 1",
        ] {
            assert_eq!(text(unknown), None, "{unknown:?}");
        }
    }

    /// A failure is never passed over for its form, and a step's name reaches a message only in its own. (plant l19)
    #[test]
    fn a_failed_line_of_any_form_is_a_failure() {
        assert_eq!(
            text("failed patch 9 it broke."),
            failed(Some("patch"), "it broke")
        );
        assert_eq!(
            text("failed patch it broke"),
            failed(Some("patch"), "it broke")
        );
        assert_eq!(
            text("failed patch 9"),
            failed(Some("patch"), "it gave no reason")
        );
        assert_eq!(text("failed"), failed(None, "it gave no reason"));
        assert_eq!(text("failed It's 9 it broke"), failed(None, "it broke"));
        assert_eq!(
            parse(b"failed patch 9 \x1b[2J\xff\x07"),
            failed(Some("patch"), "?[2J\u{fffd}?")
        );
    }

    /// What [`read_lines`] gives of `bytes` that come `piece` at a time.
    fn lines(bytes: &[u8], piece: usize) -> Vec<Vec<u8>> {
        struct Pieces<'a>(&'a [u8], usize);
        impl Read for Pieces<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                let n = self.0.len().min(self.1).min(buffer.len());
                buffer[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let mut given = Vec::new();
        read_lines(Pieces(bytes, piece), |line| {
            given.push(line);
            true
        });
        given
    }

    #[test]
    fn a_line_is_whole_whatever_pieces_it_comes_in_and_an_unended_one_is_none() {
        for piece in [1, 2, 5, 9000] {
            let given = lines(b"one\n\ntwo\xff\r\nthr", piece);
            assert_eq!(given, [b"one".to_vec(), Vec::new(), b"two\xff\r".to_vec()]);
        }
        assert!(lines(b"", 1).is_empty());
    }

    /// A line that is too long is cut, not kept, and the next one is whole. (plant l13)
    #[test]
    fn a_line_that_never_ends_is_kept_only_to_its_limit() {
        let mut bytes = vec![b'x'; 3 * LINE_LIMIT];
        bytes.extend_from_slice(b"\nnext\n");
        let given = lines(&bytes, 9000);
        assert_eq!(given.len(), 2);
        assert_eq!(given[0].len(), LINE_LIMIT);
        assert_eq!(given[1], b"next");
    }

    #[test]
    fn no_line_is_read_once_nobody_wants_one() {
        let mut given = 0;
        read_lines(&b"one\ntwo\n"[..], |_| {
            given += 1;
            false
        });
        assert_eq!(given, 1);
    }

    /// Gives `run` each line of one connection, and says which it acts on.
    fn connection(run: &mut Run, lines: &[&str]) -> Vec<Line> {
        run.given = None;
        let raw = lines.iter().map(|l| format!("agentspace-setup: {l}"));
        raw.filter_map(|l| run.take(l.as_bytes())).collect()
    }

    /// The lines of a run that was read before are counted, the unknown ones too, and those after them are
    /// acted on. Another run's are its own.
    #[test]
    fn a_run_met_again_is_read_on_from_where_it_was() {
        let mut run = Run::default();
        let first = ["begun 7", "step a", "news", "done a 1"];
        assert_eq!(connection(&mut run, &first).len(), 3);
        let again = ["begun 7", "step a", "news", "done a 1", "step b"];
        let begun = |n: &str| Line::Begun(n.to_string());
        let step = |n: &str| Line::Step(n.to_string());
        assert_eq!(connection(&mut run, &again), [begun("7"), step("b")]);
        // A shorter look at it forgets nothing.
        assert_eq!(connection(&mut run, &["begun 7", "step a"]), [begun("7")]);
        assert_eq!(connection(&mut run, &again), [begun("7")]);
        assert_eq!(
            connection(&mut run, &["begun 8", "step a"]),
            [begun("8"), step("a")]
        );
    }

    /// (plant l35)
    #[test]
    fn a_followers_lost_takes_no_place_among_the_runs_lines() {
        let mut run = Run::default();
        connection(&mut run, &["begun 7", "step a", "lost"]);
        let done = Line::Done {
            name: "a".to_string(),
            seconds: 1,
        };
        assert_eq!(
            connection(&mut run, &["begun 7", "step a", "done a 1"]),
            [Line::Begun("7".to_string()), done]
        );
    }

    /// (plant l06)
    #[test]
    fn a_last_line_counts_wherever_it_is() {
        let mut run = Run::default();
        connection(&mut run, &["begun 7", "step a", "step b", "step c"]);
        let last = ["finished 1", "failed a 1 x", "lost"];
        for line in last {
            let acted = connection(&mut run, &["begun 7", line]);
            assert_eq!(acted.len(), 2, "{line}");
        }
        // One with no `begun` before it counts too, as the refusal of an archive does.
        assert_eq!(connection(&mut run, &["failed unpack 0 x"]).len(), 1);
    }

    /// (plant l22)
    #[test]
    fn a_line_without_the_prefix_is_not_the_scripts() {
        let mut run = Run::default();
        for raw in [
            "finished 1",
            "agentspace-setup:finished 1",
            " agentspace-setup: finished 1",
        ] {
            assert_eq!(run.take(raw.as_bytes()), None);
        }
        assert_eq!(
            run.take(b"agentspace-setup: finished 1"),
            Some(Line::Finished)
        );
    }

    #[test]
    fn only_the_bootstraps_failure_leaves_the_cause_bootstrap() {
        for step in ["connect", "unpack", "install", "patch", "swap", "rules"] {
            assert!(cause_at(step) == SetupCause::Sync, "{step}");
        }
        assert!(cause_at("bootstrap") == SetupCause::Bootstrap);
    }

    /// Both connections' ssh, the localswim CLI's tries among them, are started in one place, through
    /// `agentspace-run`'s guarded start, and nothing here starts a program in another way.
    #[test]
    fn every_ssh_is_started_through_the_guarded_start() {
        let source = include_str!("setup.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert_eq!(
            code.matches("agentspace_run::start_guarded(&mut cmd)")
                .count(),
            1
        );
        assert_eq!(
            code.matches("agentspace_run::prepare_child_env(&mut cmd)")
                .count(),
            1
        );
        assert_eq!(code.matches("Command::new(").count(), 1);
        let unguarded = crate::bootstrap::tests::unguarded_starts(source);
        assert_eq!(unguarded, Vec::<&str>::new());
        // The one program that is ended is a child that this module holds.
        assert_eq!(code.matches(".kill()").count(), 1);
    }
}
