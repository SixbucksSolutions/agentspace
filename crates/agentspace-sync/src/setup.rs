//! How a host is set up by a provisioning run, brought up to date by `sync` and given its tools by
//! `bootstrap`: over two connections that are open at the same time (docs/operator.md, provision; D244 B3), by
//! the seam's set-up row ([`HostSetup`], whose text gives the form of the archive and of the host's lines).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The three differ in their steps and in their words** ([`What`]). `bootstrap` makes the first connection
//!   alone, and pushes no token.
//! - **The first connection** brings the archive ([`crate::archive`]), and its stdout is read line by line. The
//!   host's script does every step the archive names. **The second** brings the localswim CLI, which is built and
//!   compressed beside the first. On Windows its copy goes at once, but its install MUST wait for the
//!   first `begun`, when PowerShell 7 is available (D255 H5). How the bytes of each get there is [`crate::delivery`]'s.
//! - **Each connection asks the platform for its commands with a stamp of its own** ([`stamp`]), and all of them
//!   send the same archive.
//! - **One command makes one archive and one compressed CLI for each platform** ([`Builds`]), in the first part
//!   that gets to it. One that could not be made fails each later part of its platform.
//! - **Nothing here signs before the first connection**: each caller has made the host's access by then, in its
//!   own order.
//! - **Only the line `finished` says that a host is set up**, whatever the connection's exit code is.
//! - **No child's stderr is read through a pipe** (D138 S1). It and the second connection's stdout go where
//!   the run's own go.
//! - **A run MUST NOT wait for a pipe or an ssh that has nothing more to say**: once the ssh has ended, its
//!   pipe has, or a last line is read, the rest is waited for [`GRACE`] and no longer. An ssh that is still
//!   there then is ended, by the child that this module holds and in no other way.
//! - **A connection that ends with neither `finished` nor `failed` is lost**, and the whole archive is sent
//!   again over a new one. The host's lines of a run that this one has read are passed over as far as they
//!   were read, so each is acted on once.
//!   - **A lost connection that gave a line of the script's is made again at once**, with the instance still
//!     noted ready and no call of AWS's. The host was there a moment ago, and its patch run may still be under
//!     way, which the start and wait would wait for.
//!   - **One that gave none is made again only after the host is started and waited for** as the run's step 5
//!     does. So when a host restarts for its patch run, the new connection made at once fails without a line,
//!     and the one after it waits for the host.
//!   - An ssh waits 2 minutes at most for the host's first line, so a host that is restarting holds none.
//! - **It gives up when [`LOST_LIMIT`] connections that gave a line were lost, the ones the host itself calls
//!   `lost` among them, or when no connection has said anything for [`AWAY_LIMIT`]**, counted from the loss.
//!   The time a connection was open and silent, as in a long patch run, MUST NOT count, and neither MUST a
//!   start and wait that ended well. Each loss is on one of the two, so the new tries end.
//! - **`sync` and `bootstrap` give up sooner on a host that was never heard**: while no connection of theirs has
//!   given a line, the [`UNHEARD_LIMIT`]th that gives none is the last. A person waits for them, and their host
//!   was started and waited for a moment before. Once a line was heard, and for a provisioning run always, the
//!   [`AWAY_LIMIT`] holds.
//! - **`waiting`, which the host's script says while it waits for another archive's run, is a line heard** like
//!   any other, and asks for nothing. So that wait may take as long as the other run does.
//! - **The operator's certificate is signed anew for each new try**, since it is good for one hour and a
//!   patch run may take half of one.
//! - **Steps can overlap.** A lost connection names every step that had started and not ended.
//! - **A set-up that fails MUST NOT return while the localswim CLI is still built or sent**, so that no
//!   program of the run's is left behind it.
//! - **This file starts no ssh and no scp itself**: [`crate::delivery`] does.

use std::cell::RefCell;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use agentspace_hosts::{HostKey, SetupCause};
use agentspace_operator_api::{
    Aws, Context, Delivery, Failure, HostPlatform, HostSetup, LocalswimTarget, Say,
};
use agentspace_run::Program;

use crate::delivery::{self, Connection, Started};
use crate::files::{self, Places};
use crate::provision::error_text;
use crate::{Seams, archive, go, step_failed};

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
/// The connection that is the last of a `sync` or a `bootstrap` when none has given a line.
const UNHEARD_LIMIT: u32 = 2;
/// The pause before a new try.
const PAUSE: Duration = Duration::from_secs(5);
/// How often a localswim connection that was lost is made again.
const LOCALSWIM_TRIES: u32 = 3;
/// The exit code of the CLI's connection when the CLI came whole and could not be put in place.
const NOT_IN_PLACE: i32 = 3;
/// The step a failure names before the host has named one.
const FIRST_STEP: &str = "connect";
/// The step the host names for an archive it refuses.
const UNPACK_STEP: &str = "unpack";
/// The step after whose end the tokens are pushed.
const PATCH_STEP: &str = "patch";
/// The steps that are never the cause `bootstrap`, though a platform's `bootstrap` may do them.
const SYNC_CAUSES: [&str; 2] = ["patch", "install"];
/// The message of a localswim CLI that was not built.
const BUILD_FAILED: &str = "agentspace: Building the localswim CLI failed.";
const LOCALSWIM_FAILED: &str = "agentspace: Installing the localswim CLI failed.";

/// Writes one `setup` line of the run's log: its outcome, a field, and the reason.
pub(crate) type Note<'a> = dyn Fn(&str, Option<&str>, Option<&str>) + 'a;

/// What is done to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    /// A provisioning run's set-up.
    SetUp,
    /// `sync`, `sync -All` and `deploy`'s own sync.
    Sync,
    /// `bootstrap` by hand.
    Bootstrap,
}

impl What {
    /// Its name in the messages.
    fn name(self) -> &'static str {
        match self {
            What::SetUp => "set-up",
            What::Sync => "sync",
            What::Bootstrap => "bootstrap",
        }
    }

    /// What goes on without a failed patch run.
    fn goes_on(self) -> &'static str {
        match self {
            What::SetUp => "the set-up",
            What::Sync => "sync",
            What::Bootstrap => "bootstrap",
        }
    }

    /// Who connects again.
    fn again(self) -> &'static str {
        match self {
            What::SetUp => "the run",
            What::Sync => "sync",
            What::Bootstrap => "bootstrap",
        }
    }

    /// What it says as it begins, and before the name of each step.
    fn says(self) -> (&'static str, &'static str) {
        match self {
            What::SetUp => ("Setting the host up...", "Setting the host up"),
            What::Sync => ("Syncing the host...", "Syncing the host"),
            What::Bootstrap => (
                "Running the toolchain bootstrap on the instance...",
                "Bootstrapping the host",
            ),
        }
    }

    /// Its steps on the host.
    fn steps(self, row: &HostSetup) -> &'static [&'static str] {
        match self {
            What::SetUp => row.steps,
            What::Sync => row.sync_steps,
            What::Bootstrap => row.bootstrap_steps,
        }
    }
}

/// What the parts of one command share (`sync -All`; W10 of #0652): each platform's archive and each
/// compressed localswim CLI, made by the first part that gets to it. A later part is given what that one made,
/// or its failure.
#[derive(Default)]
pub(crate) struct Builds {
    /// By platform.
    archives: Made,
    /// The `go` the CLI is built with: `None` until it was looked for, and `Some(None)` on a laptop that
    /// cannot build one, which has been said.
    go: RefCell<Option<Option<PathBuf>>>,
    /// By the build's file name.
    clis: Made,
}

/// Bytes that are sent more than once, or why they could not be made.
type Sendable = Result<Arc<Vec<u8>>, Failure>;

/// What was made, each under its name.
#[derive(Default)]
struct Made(RefCell<Vec<(&'static str, Sendable)>>);

impl Made {
    fn get(&self, name: &str) -> Option<Sendable> {
        let made = self.0.borrow();
        let one = made.iter().find(|(of, _)| *of == name);
        one.map(|(_, what)| what.clone())
    }

    fn keep(&self, name: &'static str, what: Sendable) {
        self.0.borrow_mut().push((name, what));
    }
}

impl Builds {
    /// The archive for `on`'s platform.
    fn archive(&self, on: &On<'_>, row: &HostSetup) -> Sendable {
        let platform = on.platform.platform();
        self.archives.get(platform).unwrap_or_else(|| {
            let made = archive_for(on, row).map(Arc::new);
            self.archives.keep(platform, made.clone());
            made
        })
    }

    /// The `go` to build the CLI with, or `None` on a laptop that has none or no checkout, which is said once.
    fn go(&self, on: &On<'_>) -> Option<PathBuf> {
        let look = || {
            let go = (on.seams.find_go)().filter(|_| on.seams.localswim_checkout.is_dir());
            if go.is_none() {
                on.say.progress(
                    "Skipping the localswim CLI: Go or C:\\Projects\\localswim is missing on the laptop.",
                    None,
                );
            }
            go
        };
        self.go.borrow_mut().get_or_insert_with(look).clone()
    }
}

/// The host a run sets up, and what it is reached through.
pub(crate) struct On<'a> {
    pub what: What,
    pub builds: &'a Builds,
    pub ctx: &'a Context,
    pub aws: &'a dyn Aws,
    pub say: &'a dyn Say,
    pub seams: &'a Seams<'a>,
    pub platform: &'a dyn HostPlatform,
    pub key: &'a HostKey,
    /// Its instance, and its region.
    pub id: &'a str,
    pub region: &'a str,
    /// The CA's check, then the host's access, made anew before each new try: `lease_disks::prepare` in a real
    /// run.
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

/// The seam's row for one connection, whose copies have a name of its own.
pub(crate) fn row(platform: &dyn HostPlatform) -> Result<HostSetup, Failure> {
    platform.host_setup(&stamp())
}

/// 10 random lowercase letters and digits, new for each call.
fn stamp() -> String {
    const OF: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    let now = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH);
    hasher.write_u128(now.map(|d| d.as_nanos()).unwrap_or(0));
    let mut left = hasher.finish();
    let mut next = || {
        let one = OF[(left % 36) as usize];
        left /= 36;
        char::from(one)
    };
    (0..10).map(|_| next()).collect()
}

/// The programs a connection is made with, and the command's own folder. The scp and the folder are found and made
/// only for a platform whose bytes go as a file.
#[derive(Clone)]
struct Tools {
    ssh: Program,
    scp: Program,
    folder: PathBuf,
    alias: String,
}

impl Tools {
    fn find(on: &On<'_>, row: &HostSetup) -> Result<Tools, Failure> {
        let ssh = agentspace_run::ssh_found(on.ctx)?;
        let (scp, folder) = match row.delivery {
            // Neither is looked at.
            Delivery::Stdin => (ssh.clone(), PathBuf::new()),
            Delivery::File { .. } => (
                delivery::scp_found(on.ctx)?,
                on.seams.folder.path(&Places::new(on.ctx))?,
            ),
        };
        Ok(Tools {
            ssh,
            scp,
            folder,
            alias: on.key.operator_alias(),
        })
    }

    fn connection(&self) -> Connection<'_> {
        Connection {
            ssh: &self.ssh,
            scp: &self.scp,
            alias: &self.alias,
            folder: &self.folder,
        }
    }
}

/// Does `on.what` to the host, with the token push beside its later steps, and writes `setup done`, or
/// `setup done; the patch run failed, see the host's journal`. The caller logs a failure, as `setup failed`.
/// **`Ok` means that the host's script said `finished`, and that the localswim CLI is in place or the laptop has
/// none to send**, which `bootstrap` never does.
///
/// The instance MUST be noted ready, as it is once the host was started and waited for, and **the CA MUST be
/// checked and the host's access made before it is called**.
pub(crate) fn set_up(on: &On<'_>) -> Result<(), Stopped> {
    let row = row(on.platform)?;
    let archive = on.builds.archive(on, &row)?;
    let tools = Tools::find(on, &row)?;
    (on.note)("begun", None, None);
    on.say.progress(on.what.says().0, None);
    let mut localswim = Localswim::start(on, &tools)?;
    let mut run = Run::default();
    let followed = follow(on, &row, &tools, &archive, &mut run, &mut localswim);
    // Whatever came of the set-up, nothing of the localswim CLI's is still running after this.
    // Disconnect the waiting installer before joining it. Even a stray finished line without
    // begun cannot authorize a retry if the first copy was lost.
    let never_began = localswim.install.take().is_some();
    localswim.wait(on);
    followed?;
    if never_began {
        return Err(step_failed(LOCALSWIM_FAILED).into());
    }
    localswim.settle(on)?;
    push(on, &mut run);
    let done = if run.patch_failed {
        "done; the patch run failed, see the host's journal"
    } else {
        "done"
    };
    (on.note)(done, None, None);
    if on.what == What::SetUp {
        on.say.progress(&format!("Set up: {}", on.id), None);
    }
    Ok(())
}

/// The token push, once for each run of the host's script. It needs nothing that the bootstrap brings, so it
/// is made beside it, as soon as the patch run is over and no restart is due. `bootstrap` pushes none.
fn push(on: &On<'_>, run: &mut Run) {
    if on.what != What::Bootstrap && !std::mem::replace(&mut run.pushed, true) {
        let alias = on.key.operator_alias();
        (on.seams.push)(on.ctx, on.say, on.id, &alias, &on.key.host_name());
    }
}

/// The archive for the host: the platform's own files, the CA's derived public key line, which is never the
/// laptop's file as it is (D181 H1), and the laptop's `CLAUDE.md`.
fn archive_for(on: &On<'_>, row: &HostSetup) -> Result<Vec<u8>, Failure> {
    let places = Places::new(on.ctx);
    let rows = on.platform.sync_plan()?;
    let ca_line = crate::deploy::ca_key_for_stack(&places.ca_public_key())?;
    let path = places.claude_md();
    let claude_md = path.exists().then(|| read(&path)).transpose()?;
    let ca_line = format!("{ca_line}\n");
    let steps = on.what.steps(row);
    archive::build(row, steps, &rows, ca_line.as_bytes(), claude_md.as_deref())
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
    /// The steps of the last run that have started and not ended, in the order they started.
    open: Vec<String>,
    /// The last step that was started, which stands for a run between two steps.
    last: Option<String>,
    /// Whether this boot's patch run ended as failed, by the last run of the script.
    patch_failed: bool,
    /// Whether the tokens were pushed since that run began.
    pushed: bool,
}

impl Run {
    /// The steps a failure names: every open one, or else the last that was started.
    fn steps(&self) -> Vec<&str> {
        if self.open.is_empty() {
            vec![self.last.as_deref().unwrap_or(FIRST_STEP)]
        } else {
            self.open.iter().map(String::as_str).collect()
        }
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
                self.open.clear();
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

/// `steps` in a message: `step 'node'`, `steps 'node' and 'gh'`, or `steps 'node', 'gh' and 'uv'`.
fn named(steps: &[&str]) -> String {
    let quoted: Vec<String> = steps.iter().map(|step| format!("'{step}'")).collect();
    match quoted.split_last() {
        Some((last, before)) if !before.is_empty() => {
            format!("steps {} and {last}", before.join(", "))
        }
        _ => format!("step {}", quoted.concat()),
    }
}

/// The failure of the steps `steps`, `why` being what follows them, with the cause it leaves. The host has its
/// output only for a step of the script's own.
fn stopped(what: What, row: &HostSetup, steps: &[&str], why: &str) -> Stopped {
    let output = match steps {
        [FIRST_STEP | UNPACK_STEP | "powershell-7"] => String::new(),
        _ => format!(" Its output is in {} on the host.", row.output),
    };
    let (name, at) = (what.name(), named(steps));
    // Only Linux sends the boot disk reading. A truncated or malformed line stays a step failure.
    if matches!(row.delivery, Delivery::Stdin)
        && let Some(value) = why.strip_prefix("disk-full ")
        && let Ok(free_mib) = value.parse::<u64>()
        && free_mib.to_string() == value
    {
        return Stopped {
            failure: step_failed(&format!(
                "agentspace: The {name} of the host failed at its {at}: the boot disk is full ({free_mib} MiB free for the login user).{output}"
            )),
            cause: SetupCause::DiskFull { free_mib },
        };
    }
    Stopped {
        failure: step_failed(&format!(
            "agentspace: The {name} of the host failed at its {at}: {why}.{output}"
        )),
        cause: cause_at(row, steps),
    }
}

/// The cause that a failure at the steps `steps` leaves for a lease that waits: `bootstrap` when each of them is
/// one of the platform's `bootstrap`, but for a patch run and an install, and `sync` otherwise.
fn cause_at(row: &HostSetup, steps: &[&str]) -> SetupCause {
    let is_bootstraps =
        |step: &&str| row.bootstrap_steps.contains(step) && !SYNC_CAUSES.contains(step);
    if steps.iter().all(is_bootstraps) {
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
    row: &HostSetup,
    tools: &Tools,
    archive: &Arc<Vec<u8>>,
    run: &mut Run,
    localswim: &mut Localswim,
) -> Result<(), Stopped> {
    let clock = on.seams.clock;
    let mut lost = 0;
    // The connections that gave no line, while none has given one.
    let mut unheard = 0;
    let mut away_since = None;
    loop {
        let (heard, how) = match connect(on, tools, archive, run, localswim)? {
            End::Finished => return Ok(()),
            End::Failed(step, why) => {
                let steps = step
                    .as_deref()
                    .map_or_else(|| run.steps(), |step| vec![step]);
                return Err(stopped(on.what, row, &steps, &why));
            }
            End::Lost { heard, how } => (heard, how),
        };
        let now = clock.now();
        if heard {
            away_since = None;
            lost += 1;
        } else if lost == 0 {
            unheard += 1;
        }
        let since = *away_since.get_or_insert(now);
        if lost >= LOST_LIMIT {
            let why = format!("its connection was lost {lost} times, and the last one {how}");
            return Err(stopped(on.what, row, &run.steps(), &why));
        }
        if on.what != What::SetUp && unheard >= UNHEARD_LIMIT {
            let why = format!("the host said nothing, and the last connection {how}");
            return Err(stopped(on.what, row, &run.steps(), &why));
        }
        if now.saturating_sub(since) >= AWAY_LIMIT {
            let minutes = AWAY_LIMIT.as_secs() / 60;
            let why = format!(
                "the host said nothing for {minutes} minutes, and the last connection {how}"
            );
            return Err(stopped(on.what, row, &run.steps(), &why));
        }
        let reason = format!(
            "The connection {how}, at the {}; {} connects again.",
            named(&run.steps()),
            on.what.again()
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
                cause: cause_at(row, &run.steps()),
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
    tools: &Tools,
    archive: &Arc<Vec<u8>>,
    run: &mut Run,
    localswim: &mut Localswim,
) -> Result<End, Failure> {
    let row = row(on.platform)?;
    let copy = match &row.delivery {
        Delivery::Stdin => None,
        Delivery::File { archive, .. } => Some(archive.as_str()),
    };
    let archive = Arc::clone(archive);
    let started = delivery::start(
        &tools.connection(),
        copy,
        &row.run_command,
        archive,
        Stdio::piped(),
        None,
    )?;
    let mut child = match started {
        Started::Ssh(child) => child,
        Started::Lost(how) => return Ok(End::Lost { heard: false, how }),
    };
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
                    if matches!(line, Line::Begun(_))
                        && let Some(install) = localswim.install.take()
                    {
                        // A failed build or copy may already have dropped the receiver.
                        let _ = install.send(());
                    }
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
        agentspace_run::end_or_leave(&mut child);
    }
    Ok(match last {
        Some(Last::Finished) => End::Finished,
        Some(Last::Failed(step, why)) => End::Failed(step, why),
        Some(Last::Lost) => End::Lost {
            heard,
            how: format!(
                "said that the {} had stopped before its end",
                on.what.name()
            ),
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
                .progress(&format!("{}: {name}...", on.what.says().1), None);
            if !run.open.contains(&name) {
                run.open.push(name.clone());
            }
            run.last = Some(name);
        }
        Line::Done { name, seconds } => {
            note_part(on, &name, seconds);
            run.open.retain(|open| *open != name);
            if name == PATCH_STEP {
                push(on, run);
            }
        }
        // It is not printed: the host's own output, which goes to stderr, has said it.
        Line::Warning(text) => (on.note)("warning", None, Some(&text)),
        Line::PatchFailed => {
            run.patch_failed = true;
            on.say.warning(&format!(
                "agentspace: The patch run on {} failed; {} goes on without it. Check: ssh {} {}",
                on.id,
                on.what.goes_on(),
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
    /// One buffered signal across all connections, so neither side has to finish its copy first.
    install: Option<SyncSender<()>>,
    /// The thread, while it has not been seen to end.
    thread: Option<JoinHandle<Came>>,
    /// The build's file name, which [`Builds`] keeps it under.
    name: &'static str,
    /// When it was started, by the seams' clock.
    started: Duration,
    /// What it came to, `None` while it runs and for a laptop with nothing to send.
    sent: Option<Sent>,
    tools: Tools,
}

/// What the thread came to: the compressed CLI, or why there is none, and what its connection came to.
struct Came {
    zipped: Sendable,
    sent: Sent,
}

/// What the thread needs, all its own.
struct Job {
    after_copy: Option<Receiver<()>>,
    cli: Cli,
    row: HostSetup,
    tools: Tools,
    instance_id: String,
}

/// Where the thread has the CLI from.
enum Cli {
    /// An earlier part of the command made it.
    Made(Arc<Vec<u8>>),
    ToBuild {
        go: PathBuf,
        checkout: PathBuf,
        out: PathBuf,
        target: LocalswimTarget,
    },
}

impl Localswim {
    /// Starts the build and what follows it, or what follows it alone when an earlier part of the command has
    /// built it. There is nothing to start for `bootstrap`, for a laptop that cannot build it, and after a build
    /// that failed, which is this part's failure too.
    fn start(on: &On<'_>, tools: &Tools) -> Result<Localswim, Failure> {
        let target = on.platform.sync_plan()?.localswim;
        let mut localswim = Localswim {
            install: None,
            thread: None,
            name: target.file_name,
            started: on.seams.clock.now(),
            sent: None,
            tools: tools.clone(),
        };
        if on.what == What::Bootstrap {
            return Ok(localswim);
        }
        let cli = match on.builds.clis.get(target.file_name) {
            Some(Ok(zipped)) => Cli::Made(zipped),
            Some(Err(failure)) => {
                localswim.sent = Some(Sent::Failed(failure));
                return Ok(localswim);
            }
            None => {
                let Some(go) = on.builds.go(on) else {
                    return Ok(localswim);
                };
                let folder = on.seams.folder.path(&Places::new(on.ctx))?;
                let platform = on.platform.platform();
                on.say.progress(
                    &format!("Building the localswim CLI for {platform}..."),
                    None,
                );
                Cli::ToBuild {
                    go,
                    checkout: on.seams.localswim_checkout.clone(),
                    out: files::localswim_build(&folder, &target),
                    target,
                }
            }
        };
        let row = row(on.platform)?;
        let after_copy = match row.delivery {
            Delivery::Stdin => None,
            Delivery::File { .. } => {
                let (install, ready) = sync_channel(1);
                localswim.install = Some(install);
                Some(ready)
            }
        };
        let job = Job {
            after_copy,
            cli,
            row,
            tools: tools.clone(),
            instance_id: on.id.to_string(),
        };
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
        let sent = match thread.join() {
            Ok(came) => {
                if on.builds.clis.get(self.name).is_none() {
                    on.builds.clis.keep(self.name, came.zipped);
                }
                came.sent
            }
            Err(_) => Sent::Failed(step_failed(LOCALSWIM_FAILED)),
        };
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
    ///
    /// **From the second try on the host is started and waited for first**, as [`follow`] does after a connection
    /// that gave no line: a host that restarts as its set-up ends takes longer than all the tries would.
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
                        start_and_wait(on)?;
                    }
                    tries += 1;
                    on.say
                        .progress("Sending the localswim CLI to the instance again...", None);
                    (on.sign)()?;
                    let sent = send(&self.tools, &row(on.platform)?, zipped, None);
                    self.end(on, sent);
                }
            }
        }
    }
}

impl Job {
    fn run(self) -> Came {
        // The note is a thread's own, and this one's ssh goes to the same instance.
        agentspace_run::note_ready_instance(&self.instance_id);
        let zipped = self.cli.zipped();
        let sent = match &zipped {
            Ok(zipped) => send(&self.tools, &self.row, Arc::clone(zipped), self.after_copy),
            Err(failure) => Sent::Failed(failure.clone()),
        };
        Came { zipped, sent }
    }
}

impl Cli {
    fn zipped(self) -> Sendable {
        match self {
            Cli::Made(zipped) => Ok(zipped),
            Cli::ToBuild {
                go,
                checkout,
                out,
                target,
            } => {
                if !go::build(&go, &checkout, &out, &target) {
                    return Err(step_failed(BUILD_FAILED));
                }
                read(&out)
                    .and_then(|built| archive::gzip(&built))
                    .map(Arc::new)
            }
        }
    }
}

/// One connection that gives `zipped` to the host's own install of the CLI, by the commands of `row`.
fn send(
    tools: &Tools,
    row: &HostSetup,
    zipped: Arc<Vec<u8>>,
    after_copy: Option<Receiver<()>>,
) -> Sent {
    let copy = match &row.delivery {
        Delivery::Stdin => None,
        Delivery::File { localswim, .. } => Some(localswim.as_str()),
    };
    let started = delivery::start(
        &tools.connection(),
        copy,
        &row.localswim_command,
        Arc::clone(&zipped),
        Stdio::inherit(),
        after_copy,
    );
    let ended = match started {
        Ok(Started::Ssh(mut child)) => child.wait().ok().and_then(|status| status.code()),
        Ok(Started::Lost(_)) => return Sent::Lost(zipped),
        Err(failure) => return Sent::Failed(failure),
    };
    match ended {
        Some(0) => Sent::InPlace,
        Some(NOT_IN_PLACE) => Sent::Failed(step_failed(LOCALSWIM_FAILED)),
        // ssh's own 255, or the 1 that a real host's ssh gave as the host restarted.
        _ => Sent::Lost(zipped),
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
            "waiting",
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

    /// It says that the host was heard, and asks for nothing. (plant l36)
    #[test]
    fn a_waiting_before_a_run_is_passed_over_and_not_counted_to_the_run() {
        let mut run = Run::default();
        let begun = Line::Begun("7".to_string());
        let step = |n: &str| Line::Step(n.to_string());
        let first = ["waiting", "begun 7", "step a"];
        assert_eq!(connection(&mut run, &first), [begun.clone(), step("a")]);
        let again = ["waiting", "begun 7", "step a", "step b"];
        assert_eq!(connection(&mut run, &again), [begun, step("b")]);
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

    /// A run whose steps `open` are open and whose last one was `last`.
    fn with_open(open: &[&str], last: Option<&str>) -> Run {
        Run {
            open: open.iter().map(|s| s.to_string()).collect(),
            last: last.map(str::to_string),
            ..Run::default()
        }
    }

    /// (plant sy01)
    #[test]
    fn a_failure_names_every_open_step_or_else_the_last_one() {
        for (open, last, want) in [
            (&[][..], None, "step 'connect'"),
            (&[][..], Some("swap"), "step 'swap'"),
            (&["node"][..], Some("node"), "step 'node'"),
            (&["node", "gh"][..], Some("gh"), "steps 'node' and 'gh'"),
            (
                &["node", "gh", "uv"][..],
                Some("uv"),
                "steps 'node', 'gh' and 'uv'",
            ),
        ] {
            assert_eq!(named(&with_open(open, last).steps()), want);
        }
    }

    /// Another run's `begun` ends every step of the one before; the same run's ends none. (plant sy02)
    #[test]
    fn another_runs_begun_empties_the_open_steps() {
        let mut run = with_open(&["node", "gh"], Some("gh"));
        run.take(b"agentspace-setup: begun 7");
        assert_eq!(run.steps(), ["gh"]);
        run.open.push("uv".to_string());
        run.take(b"agentspace-setup: begun 7");
        assert_eq!(run.steps(), ["uv"]);
    }

    /// `linux/arm64`'s row, and one whose `bootstrap` does what `windows/amd64`'s does.
    fn rows() -> (HostSetup, HostSetup) {
        let linux = agentspace_platforms::LINUX_ARM64
            .host_setup("abcdefghij")
            .unwrap();
        let other = HostSetup {
            bootstrap_steps: &["powershell-7", "node", "gh", "tools", "patch", "install"],
            ..linux.clone()
        };
        (linux, other)
    }

    /// (plants sy03, sy04)
    #[test]
    fn only_the_bootstraps_steps_leave_the_cause_bootstrap() {
        let (linux, other) = rows();
        for step in ["connect", "unpack", "install", "patch", "swap", "rules"] {
            assert!(cause_at(&linux, &[step]) == SetupCause::Sync, "{step}");
            assert!(cause_at(&other, &[step]) == SetupCause::Sync, "{step}");
        }
        assert!(cause_at(&linux, &["bootstrap"]) == SetupCause::Bootstrap);
        for (steps, cause) in [
            (&["tools"][..], SetupCause::Bootstrap),
            (&["node", "gh"][..], SetupCause::Bootstrap),
            (&["node", "cloudwatch"][..], SetupCause::Sync),
            (&["node", "patch"][..], SetupCause::Sync),
        ] {
            assert!(cause_at(&other, steps) == cause, "{steps:?}");
        }
    }

    #[test]
    fn only_a_disk_full_report_with_a_reading_replaces_the_step_cause() {
        let (linux, _) = rows();
        for step in ["unpack", "install", "bootstrap", "rules"] {
            let Some(Line::Failed { name, why }) = text(&format!("failed {step} 1 disk-full 0"))
            else {
                panic!("Expected a failure line");
            };
            assert_eq!(name.as_deref(), Some(step));
            let stop = stopped(What::SetUp, &linux, &[step], &why);
            assert_eq!(stop.cause, SetupCause::DiskFull { free_mib: 0 });
            assert!(
                stop.failure
                    .message
                    .contains("boot disk is full (0 MiB free")
            );
        }
        for why in [
            "disk-full",
            "disk-full -1",
            "disk-full +1",
            "disk-full 0 trailing",
        ] {
            assert_eq!(
                stopped(What::SetUp, &linux, &["bootstrap"], why).cause,
                SetupCause::Bootstrap
            );
        }
    }

    /// (plant sy05)
    #[test]
    fn a_message_says_what_failed_and_names_the_output_only_where_there_is_some() {
        let (linux, _) = rows();
        let said = |what, steps: &[&str]| stopped(what, &linux, steps, "it broke").failure.message;
        let output = " Its output is in /run/agentspace-setup/output on the host.";
        for (what, name) in [
            (What::SetUp, "set-up"),
            (What::Sync, "sync"),
            (What::Bootstrap, "bootstrap"),
        ] {
            let at = format!("agentspace: The {name} of the host failed at its");
            assert_eq!(
                said(what, &["install"]),
                format!("{at} step 'install': it broke.{output}")
            );
            assert_eq!(
                said(what, &["node", "gh"]),
                format!("{at} steps 'node' and 'gh': it broke.{output}")
            );
            for step in ["connect", "unpack", "powershell-7"] {
                assert_eq!(
                    said(what, &[step]),
                    format!("{at} step '{step}': it broke.")
                );
            }
        }
    }

    /// (plant sy06)
    #[test]
    fn each_connections_stamp_is_new_and_in_its_form() {
        let mut stamps: Vec<String> = (0..200).map(|_| stamp()).collect();
        for stamp in &stamps {
            let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
            assert!(stamp.len() == 10 && stamp.bytes().all(plain), "{stamp}");
        }
        stamps.sort();
        stamps.dedup();
        assert_eq!(stamps.len(), 200);
    }

    /// Every ssh and scp is started by `delivery.rs`, and nothing here starts a program.
    #[test]
    fn nothing_here_starts_a_program_itself() {
        let source = include_str!("setup.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert_eq!(code.matches("delivery::start(").count(), 2);
        assert_eq!(code.matches("Command::new(").count(), 0);
        let unguarded = crate::bootstrap::tests::unguarded_starts(source);
        assert_eq!(unguarded, Vec::<&str>::new());
        // The one program that is ended is a child that this module holds.
        assert_eq!(code.matches("end_or_leave(").count(), 1);
        assert_eq!(code.matches(".kill()").count(), 0);
    }
}
