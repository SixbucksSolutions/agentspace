//! `desktop`: opens the desktop of a project's Windows GPU host in Amazon DCV's viewer
//! (docs/operator.md, desktop; D206 V1 to V4, D208; #0552).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It starts no host.** Its checks run in the order operator.md gives them, and the instance's
//!   state is read before any ssh, since the ProxyCommand of a lease's name starts a stopped host.
//! - **Exactly one ssh is held for as long as the desktop is open**, whichever way the desktop is
//!   seen. The host's proof of life is stamped through it, a line of this program's for each stamp,
//!   so that nothing left on the host can keep it up.
//! - **No ssh outlives the command, on any path** ([`ssh`]), and the viewer is never ended by it.
//! - **The host's DCV is touched by `-Join` alone** (D208 S4, S5): joining stops it, and it stays stopped
//!   until the host has joined and the join was asked for again.
//! - **A link to join Tailscale goes to the terminal alone**, and MUST NOT be written to any log or
//!   file, or shown in a failure.
//!
//! **What a live run has shown is in operator.md, and it is not all of this**: DCV's own viewer, and a
//! first join with its link, have run against stand-ins alone.

mod mask;
mod route;
mod ssh;
#[cfg(test)]
mod tests;
pub(crate) mod viewer;

use std::cell::Cell;
use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::Child;
use std::time::{Duration, Instant};

use agentspace_alias::{choose_stable, is_valid_alias};
use agentspace_driver_ec2::stable_lease;
use agentspace_hosts::{HostKey, host_dir_keyed, host_for_keyed};
use agentspace_operator_api::{Call, Failure, NOTHING_ANSWERS, NOTHING_LISTENS, Output};
use agentspace_run::Program;
use serde_json::Value;

use crate::cache::read_registry;
use crate::commands::{DESCRIBE_INSTANCES, HostRef, Parts, STATE_NAME, instance_id, resolve};
use crate::retire::fail;
use crate::status::{read_leases, unix_seconds, unreadable_message};
use route::Route;
use ssh::{Asked, Forwarded, Held, Next, Port, Said};
use viewer::ConnectionFile;

/// The variable that names DCV's viewer in place of the installed one: the test seam, in the form of
/// `AGENTSPACE_SSH_CMD`.
pub(crate) const VIEWER_VAR: &str = "AGENTSPACE_DCVVIEWER_CMD";
/// The variable that names Tailscale's program on this laptop in place of the installed one: the
/// same test seam.
pub(crate) const TAILSCALE_VAR: &str = "AGENTSPACE_TAILSCALE_CMD";
/// For tests alone: the seconds between two stamps of the proof of life, in place of 5 minutes. The
/// waits for a join and for a person's approval are as long as two of them, and an install's as three.
pub(crate) const TEST_SECONDS_VAR: &str = "AGENTSPACE_DESKTOP_TEST_SECONDS";

/// The port DCV's server listens on, on the host.
const DCV_PORT: u16 = 8443;
/// The host's script that answers for Tailscale (#0560), as each question of it is asked.
const ASK_ADDRESS: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Address";
const ASK_INSTALL: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Install";
/// The host's name on Tailscale follows it ([`HostKey::tailscale_name`]).
const ASK_JOIN: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Join -Name";
/// The script's exit codes, beside 0.
const NOT_JOINED: i32 = 10;
const NOT_INSTALLED: i32 = 11;
const LINK_PRINTED: i32 = 12;
/// Tailscale's installer asked for a restart: 3010, and what ssh makes of it where an exit code has
/// 8 bits.
const NEEDS_RESTART: [i32; 2] = [3010, 3010 & 0xff];
/// PowerShell 7's own exit code for a `-File` that is not there.
const NO_SCRIPT: i32 = 64;
/// ssh's own exit code: no answer from the host.
const SSH_FAILED: i32 = 255;
/// What a link to join Tailscale starts with.
const LINK_START: &str = "https://login.tailscale.com/";

const ANSWER_UNREADABLE: &str = "agentspace: The host's answer about Tailscale could not be read.";
const PORT_CLOSED: &str = "agentspace: The tunnel's port on this machine could not be opened.";
/// How many ports are tried for one tunnel, each with an ssh of its own.
const PORT_TRIES: usize = 3;
const NOT_STAMPED: &str =
    "agentspace: The host's proof of life could not be stamped; the host may stop within the hour.";
const INSTALLING: &str = "Installing Tailscale on the host. This takes a few minutes, and its desktop is stopped meanwhile.";
const CHECKING: &str = "Having the host check its Tailscale, and set it up again when it is not right. That can take a few minutes, and its desktop is then stopped meanwhile.";
const JOINING: &str = "Asking the host to join Tailscale. This can take some minutes, and its desktop is stopped meanwhile.";
const STARTING: &str =
    "Asking the host to start its desktop on Tailscale. This can take some minutes.";
const JOINED: &str = "The host has joined Tailscale.";
const LOOKING: &str = "Asking whether the host's desktop runs.";
const WAITING_FOR_IT: &str = "Waiting for the host's desktop to start, for at most 60 seconds.";
/// What a failure of the host's script under `-Join` starts with, before the host joined and after.
const NOT_JOINED_YET: &str = "agentspace: Joining Tailscale failed:";
const NOT_STARTED: &str =
    "agentspace: The host has joined Tailscale, and starting its desktop there failed:";
const LINK_TITLE: &str = "To let this host join Tailscale, open this link and approve it:";
const HOLDING: &str = "Opening the connection that keeps the host up.";
/// Said in its place when the connection is opened again for the sake of its port.
const ANOTHER_PORT: &str = "The tunnel's port on this machine could not be opened, so the connection is opened again on another port.";
/// Said with the fingerprint, and in its place.
const SHA1_TITLE: &str = "The SHA-1 fingerprint of the host's certificate, read on the host:";
const COMPARE: &str = "If the viewer asks about the certificate, trust it only when all 20 pairs match. If any pair differs, go back and stop.";
const NO_FINGERPRINT: &str = "The host's certificate could not be read, so there is no fingerprint to compare. Do not trust a certificate that you are asked about: close that window and run desktop again.";
/// What OpenSSH says when it could listen on no port of a `-L` or a `LocalForward`, in its own
/// source's words. It goes on all the same.
const NOT_FORWARDED: &str = "Could not request local forwarding.";
/// What it says, before the port, of each one it could not listen on. It is the only one said when the
/// person's own ssh configuration has another forward that works.
const NOT_LISTENING: &str = "cannot listen to port: ";

/// What ssh says of the tunnel's `port`. **`Local forwarding listening on` is no proof**: OpenSSH says
/// it before it tries the port. The line taken is the one it says, at `LogLevel=DEBUG1`, when its own
/// listener is given a connection.
fn forwarded(port: u16) -> Forwarded {
    Forwarded {
        is_its_own: format!(
            "Connection to port {port} forwarding to 127.0.0.1 port {DCV_PORT} requested."
        ),
        is_not: [NOT_FORWARDED.to_string(), format!("{NOT_LISTENING}{port}")],
    }
}
/// The end of each line that says that the command goes on without a viewer to wait for.
const HOLDS: &str = "This command keeps the connection open until you end it with Ctrl+C.";

/// Every wait of the command. Integration tests pass short ones by argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timing {
    /// For the host's answer about Tailscale.
    pub ask: Duration,
    /// For the fingerprint of the host's certificate.
    pub certificate: Duration,
    /// For a direct connection over Tailscale, before the viewer opens.
    pub direct: Duration,
    /// For the held connection's first answer.
    pub first_answer: Duration,
    /// For each later one.
    pub answer: Duration,
    /// Between two stamps of the proof of life.
    stamp: Duration,
    /// For the tunnel's port to take a connection.
    port: Duration,
    /// For the host's answer once the viewer has ended.
    pub last_answer: Duration,
    /// For ssh to end by itself once its stdin is closed.
    close: Duration,
    /// A viewer that ends sooner than this may have handed over to one already open, or failed.
    pub short_viewer: Duration,
    /// For the host's script to install Tailscale. It is a download of 171 MB, and an installer that
    /// the script never stops.
    install: Duration,
    /// For the host's script to join, which may stop DCV first, for up to 2 minutes, and start it
    /// after, for up to 5. **Cut off between the two, it leaves DCV stopped.**
    join: Duration,
    /// For a person to approve the host on Tailscale.
    approval: Duration,
    /// Between two questions of whether they have.
    pub poll: Duration,
    /// For the host's DCV to listen, once `-Join` had it started.
    pub start: Duration,
}

impl Timing {
    /// The product's waits, with the stamps' interval `AGENTSPACE_DESKTOP_TEST_SECONDS` gives, when it holds 1 to
    /// 4 digits that are not 0. Any other value is as if it were unset.
    pub fn product(lookup: &dyn Fn(&str) -> Option<OsString>) -> Timing {
        let seconds = lookup(TEST_SECONDS_VAR)
            .and_then(|value| value.into_string().ok())
            .filter(|v| (1..=4).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|v| v.parse().ok())
            .filter(|&seconds: &u64| seconds > 0);
        let stamp = Duration::from_secs(seconds.unwrap_or(5 * 60));
        Timing {
            ask: Duration::from_secs(120),
            certificate: Duration::from_secs(30),
            direct: Duration::from_secs(15),
            first_answer: Duration::from_secs(120),
            answer: Duration::from_secs(60),
            stamp,
            port: Duration::from_secs(10),
            last_answer: Duration::from_secs(30),
            close: Duration::from_secs(10),
            short_viewer: Duration::from_secs(5),
            install: 3 * stamp,
            join: 2 * stamp,
            approval: 2 * stamp,
            poll: Duration::from_secs(5),
            start: Duration::from_secs(60),
        }
    }
}

/// The way the desktop is seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Over Tailscale, at the host's address there.
    Tailscale(Ipv4Addr),
    /// The same, through one of Tailscale's relays for now.
    Relayed(Ipv4Addr),
    /// Through an ssh tunnel, since the host has not joined Tailscale.
    NotJoined,
    /// Through an ssh tunnel, since Tailscale is not on the host.
    NotInstalled,
    /// Through an ssh tunnel, since the host has no script to ask: it was last brought in step
    /// before v1.15. That says nothing about Tailscale there.
    NoScript,
    /// Through an ssh tunnel, since the host's script failed, or answered what it MUST NOT.
    Unsaid,
    /// Through an ssh tunnel, since Tailscale is not on this laptop.
    NotHere,
    /// Through an ssh tunnel, since this laptop gets no answer from the host over Tailscale.
    NoAnswer,
}

impl Way {
    /// The host's address on Tailscale, or `None` when the way is a tunnel.
    fn address(self) -> Option<Ipv4Addr> {
        match self {
            Way::Tailscale(address) | Way::Relayed(address) => Some(address),
            _ => None,
        }
    }

    /// What is said when the connection is lost. Over Tailscale the picture does not go through
    /// that connection, so it may stay, which MUST NOT be taken for a host that is kept up.
    fn lost(self, key: &HostKey) -> String {
        let picture = match self.address() {
            Some(_) => " The picture may stay until then.",
            None => "",
        };
        format!(
            "agentspace: The connection to the host has ended, so nothing keeps the host up; it may stop within the hour.{picture} Run {} again.",
            desktop_command(key)
        )
    }
}

/// `desktop` for the host `key` names. With `join`, the host joins Tailscale first.
pub(crate) fn desktop(parts: &Parts, key: &HostKey, join: bool) -> Result<(), Failure> {
    let timing = Timing::product(&|name| parts.reach.variable(name));
    desktop_with_timing(parts, key, join, &timing)
}

/// The same command with waits supplied by the caller. Only the integration tests shorten them.
pub fn desktop_with_timing(
    parts: &Parts,
    key: &HostKey,
    join: bool,
    timing: &Timing,
) -> Result<(), Failure> {
    let registry = read_registry(&parts.ctx.home)?;
    let host = resolve(&registry, key)?;
    let name = key.host_name();
    let instance_type = host_for_keyed(&registry, key).and_then(|h| h.instance_type.as_deref());
    if !instance_type.is_some_and(has_gpu) {
        return Err(fail(format!(
            "agentspace: Host '{name}' has no GPU, so it has no desktop to open. Ask for a lease with --gpu l4 or --gpu l40s."
        )));
    }
    let alias = ready_alias(parts, key)?;
    is_running(parts, &host, &name)?;

    // The programs are found before the first connection, so that a wrong path fails at once.
    let lookup = |name: &str| parts.reach.variable(name);
    let ssh = agentspace_run::ssh_found_with(parts.ctx, &lookup)?;
    let viewer = viewer::find(&lookup)?;
    let tailscale = route::find(&lookup)?;
    // A join stops the host's desktop, and would be for nothing.
    if join && tailscale.is_none() {
        return Err(fail(format!(
            "agentspace: Tailscale is not installed on this laptop, so the host's desktop cannot be seen over it. Install it here first, and then run {} again.",
            joining(key)
        )));
    }
    let folder = host_dir_keyed(&parts.ctx.home, key);
    viewer::remove_left_behind(&folder, parts.clock.utc_now());

    let to = Connection {
        parts,
        key,
        ssh: &ssh,
        alias: &alias,
        timing,
        has_warned: Cell::new(false),
    };
    // Each step below can take a while, so each is said before it starts.
    parts.say.progress(&format!("Connecting to {name}."), None);
    let mut way = to.address()?;
    let mut was_started = false;
    if join {
        (way, was_started) = to.let_join(way)?;
    }
    let way = to.reached(way, tailscale.as_ref());
    let (mut held, address, port) = to.open(way)?;

    parts.say.progress(&opening(&name, key, way), None);
    to.show_fingerprint(way, was_started)?;
    // That took a while. A connection lost meanwhile has let its port go, which another program MAY
    // have by now.
    if held.has_ended() {
        return Err(fail(way.lost(key)));
    }
    let is_tunnel = way.address().is_none();
    let text = viewer::connection_text(address, port, is_tunnel);
    // Removed when this function returns, on every path.
    let file = ConnectionFile::write(&folder, &text)?;
    let started = Instant::now();
    let opened = viewer::open(&viewer, file.path())?;
    to.watch(&mut held, opened)?;
    to.hold(held, started, &way.lost(key))
}

/// Whether an instance type has a GPU a desktop can be drawn on: the families `g6` and `g6e`
/// exactly.
fn has_gpu(instance_type: &str) -> bool {
    matches!(instance_type.split_once('.'), Some(("g6" | "g6e", _)))
}

/// The ssh name of the host's ready lease, chosen as its stable alias's
/// lease is. The lease state file is read without its lock, and never written.
fn ready_alias(parts: &Parts, key: &HostKey) -> Result<String, Failure> {
    let (kind, name) = if key.is_default() {
        ("Project", key.project.clone())
    } else {
        ("Host", key.host_name())
    };
    let no_lease = || {
        fail(format!(
            "agentspace: {kind} '{name}' has no ready lease on {}, and desktop starts no host. Make a lease first.",
            key.platform
        ))
    };
    let folder = parts.reach.lease_state_dir(parts.ctx);
    if matches!(
        agentspace_state::is_there(&folder.join("leases.json")),
        Ok(false)
    ) {
        return Err(no_lease());
    }
    let now = unix_seconds(parts.clock.utc_now());
    let view =
        read_leases(&folder, now).map_err(|reason| fail(unreadable_message(&folder, &reason)))?;
    let leases: Vec<_> = view.records().iter().map(stable_lease).collect();
    let lease = choose_stable(&leases, key, now).ok_or_else(no_lease)?;
    lease
        .host_alias
        .filter(|alias| is_valid_alias(alias))
        .map(str::to_string)
        .ok_or_else(|| {
            fail(format!(
                "agentspace: The ready lease of {} '{name}' has no usable ssh name. Release it and make another.", kind.to_ascii_lowercase()
            ))
        })
}

/// Fails unless the host's instance is `running`, by one `ec2 describe-instances`.
fn is_running(parts: &Parts, host: &HostRef, name: &str) -> Result<(), Failure> {
    let id = instance_id(parts, host)?;
    let answer = parts.aws.call(&Call {
        region: &host.region,
        service: "ec2",
        operation: "describe-instances",
        args: &["--instance-ids", &id],
        output: Output::Json,
    })?;
    let instance = answer.pointer("/Reservations/0/Instances/0");
    let state = instance
        .and_then(|i| i.pointer(STATE_NAME.pointer))
        .and_then(Value::as_str)
        .ok_or_else(|| crate::commands::unexpected(DESCRIBE_INSTANCES, STATE_NAME))?;
    if state == "running" {
        return Ok(());
    }
    Err(fail(format!(
        "agentspace: Host '{name}' is {state}, and desktop starts no host."
    )))
}

/// The line that says which way the desktop of the project's host `name` is seen.
fn opening(name: &str, key: &HostKey, way: Way) -> String {
    match way {
        Way::Tailscale(_) => format!("Opening the desktop of {name} over Tailscale."),
        Way::Relayed(_) => format!(
            "Opening the desktop of {name} over Tailscale, relayed for now, which is slower: no direct connection came in time."
        ),
        _ => format!(
            "Opening the desktop of {name} through the ssh tunnel, which is slower: {}",
            why_a_tunnel(key, way)
        ),
    }
}

/// Why the desktop is not seen over Tailscale, and what mends it when a command does. Empty for a way
/// that is Tailscale's.
fn why_a_tunnel(key: &HostKey, way: Way) -> String {
    match way {
        Way::Tailscale(_) | Way::Relayed(_) => String::new(),
        Way::NotJoined => format!(
            "this host has not joined Tailscale. To let it join, run {}.",
            joining(key)
        ),
        Way::NotInstalled => format!(
            "Tailscale is not installed on this host. To install it and let the host join, run {}.",
            joining(key)
        ),
        Way::NoScript => format!(
            "this host does not have agentspace's Tailscale script yet. To add it, run agentspace-operator sync -Host {} -Platform windows/amd64.",
            key.operator_host()
        ),
        Way::Unsaid => "this host could not say whether it is on Tailscale.".to_string(),
        Way::NotHere => "Tailscale is not installed on this laptop.".to_string(),
        Way::NoAnswer => "this laptop got no answer from the host over Tailscale.".to_string(),
    }
}

/// What is left when a host was cut off while it joined, since its script stops DCV first.
fn stopped_until(key: &HostKey) -> String {
    format!(
        "Its desktop may stay stopped until {} is run again.",
        joining(key)
    )
}

/// `limit` in words, in minutes when it is a number of them.
fn span(limit: Duration) -> String {
    match limit.as_secs() {
        seconds if seconds % 60 == 0 => format!("{} minutes", seconds / 60),
        seconds => format!("{seconds} seconds"),
    }
}

fn desktop_command(key: &HostKey) -> String {
    let platform = if key.is_default() {
        ""
    } else {
        " -Platform windows/amd64"
    };
    format!(
        "agentspace-operator desktop -Host {}{platform}",
        key.operator_host()
    )
}

/// The command that lets a project's host join Tailscale and starts its desktop there.
fn joining(key: &HostKey) -> String {
    format!("{} -Join", desktop_command(key))
}

/// The failure of a host with no desktop to see where it would be seen, and what mends it. `-Join`
/// starts a DCV that does not run on a host that has joined, and joins one that has not. When it was
/// just tried (`was_started`) it is not named. **It is never named for a DCV that hangs**: the host's
/// script leaves a server that runs as it is, and Windows is what starts a hung one again.
fn no_desktop(key: &HostKey, way: Way, why: NoDesktop, was_started: bool) -> Failure {
    let place = match way.address() {
        Some(_) => "on the host's Tailscale address",
        None => "on the host",
    };
    let join = joining(key);
    let has_joined = matches!(way, Way::Tailscale(_) | Way::Relayed(_) | Way::NoAnswer);
    fail(match why {
        NoDesktop::NotRunning => {
            let mend = match way {
                _ if was_started => String::new(),
                _ if has_joined => format!(" To start it, run {join}."),
                Way::NotJoined | Way::NotInstalled => format!(
                    " To let the host join Tailscale, which starts it once you have approved the host, run {join}."
                ),
                Way::NotHere => {
                    format!(" To start it, install Tailscale on this laptop, and then run {join}.")
                }
                _ => String::new(),
            };
            format!(
                "agentspace: DCV does not run {place}, or has not started yet, so the desktop cannot be seen there.{mend}"
            )
        }
        NoDesktop::Hung => format!(
            "agentspace: DCV does not answer {place}, so the desktop cannot be seen there. It may hang, and Windows then starts it again within about a minute. Run {} again in a minute.",
            desktop_command(key)
        ),
    })
}

/// The one line of an answer to `-Address`: an address of Tailscale's own range, 100.64.0.0/10, in
/// plain dotted form.
fn tailscale_address(stdout: &[u8]) -> Option<Ipv4Addr> {
    let text = std::str::from_utf8(stdout).ok()?;
    let line = text.strip_suffix('\n').unwrap_or(text);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let address: Ipv4Addr = line.parse().ok()?;
    // Plain form alone: what is used is what was read.
    (address.to_string() == line && is_tailscales(address)).then_some(address)
}

/// Whether an address is in 100.64.0.0/10.
fn is_tailscales(address: Ipv4Addr) -> bool {
    let [first, second, ..] = address.octets();
    first == 100 && (64..128).contains(&second)
}

/// The link `-Join` printed last, when it is one to Tailscale's own site and holds nothing a terminal
/// would act on.
fn join_link(stdout: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(stdout).ok()?;
    let line = text.lines().rfind(|line| !line.trim().is_empty())?;
    (line.starts_with(LINK_START) && line.bytes().all(|b| b.is_ascii_graphic())).then_some(line)
}

/// The SHA-1 the certificate script printed, a line of 40 hexadecimal digits, as DCV's viewer shows
/// it: 20 pairs of capitals joined by hyphens, in two rows of ten, the first ending in its hyphen.
fn fingerprint(stdout: &[u8]) -> Option<[String; 2]> {
    let text = std::str::from_utf8(stdout).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let &[sha1] = lines.as_slice() else {
        return None;
    };
    if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let sha1 = sha1.to_ascii_uppercase();
    let row = |digits: &str| {
        let pairs: Vec<&str> = (0..10).map(|i| &digits[2 * i..2 * i + 2]).collect();
        pairs.join("-")
    };
    Some([format!("{}-", row(&sha1[..20])), row(&sha1[20..])])
}

/// A port of this laptop's for the tunnel, one the system gives that nothing has, and none of `tried`.
/// The listener that finds it is closed before this returns, since ssh cannot be asked to choose the
/// port of a `-L` itself. **So another program MAY take it before ssh does**, which ssh then says.
///
/// **It MUST NOT be a fixed one, DCV's own included**: two commands that start together would both
/// find it free, and the second would then show the first one's desktop, with nothing said.
fn free_port(tried: &[u16]) -> Option<u16> {
    untried(tried, || {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        Some((port, listener))
    })
}

/// The first port of `next`'s that is none of `tried`. What `next` gave with each is held until then,
/// so that the system gives another.
fn untried<L>(tried: &[u16], mut next: impl FnMut() -> Option<(u16, L)>) -> Option<u16> {
    let mut held = Vec::new();
    loop {
        let (port, listener) = next()?;
        held.push(listener);
        if !tried.contains(&port) {
            return Some(port);
        }
    }
}

/// The answer to the question of the host's certificate.
#[derive(Debug, PartialEq, Eq)]
enum Certificate {
    /// Its fingerprint, in the viewer's two rows.
    Read([String; 2]),
    /// There is no desktop to see at that address of the host's now.
    NoDesktop(NoDesktop),
    /// It could not be read, for any other reason.
    Unread,
}

/// Why the host has no desktop to see at an address of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoDesktop {
    /// Nothing listens on DCV's port there.
    NotRunning,
    /// DCV took the connection and did not answer, as one that hangs does. Windows starts such a one
    /// again after about a minute, by a live run of 2026-12-26.
    Hung,
}

/// When the host's proof of life is stamped next, over a held connection.
struct Stamps {
    next: Instant,
    /// The end of the wait for the last line's answer, while there is one.
    answer_by: Option<Instant>,
}

/// Why [`Connection::keep`] returned.
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    /// The connection has ended, or the host stopped answering.
    Lost,
    ViewerEnded,
    /// The time given is over, and the connection still holds.
    TimeOver,
}

/// The connection that keeps the host up while it joins, and when it is stamped next.
struct KeptUp {
    held: Held,
    stamps: Stamps,
}

/// What every connection to the host shares.
struct Connection<'a> {
    parts: &'a Parts<'a>,
    key: &'a HostKey,
    ssh: &'a Program,
    alias: &'a str,
    timing: &'a Timing,
    /// Whether the person was told that the proof of life could not be stamped, which is said once.
    has_warned: Cell<bool>,
}

impl Connection<'_> {
    /// Runs `remote` on the host to its end, for at most `limit`.
    fn ask(&self, remote: &str, limit: Duration) -> Result<Asked, Failure> {
        self.ask_with(remote, limit, || {})
    }

    /// The same, for a question that can take minutes, with the host kept up meanwhile. **A lost
    /// connection of `up`'s does not cut it off**, since what it does on the host MUST end by itself;
    /// it is seen at the next wait.
    fn ask_kept_up(
        &self,
        remote: &str,
        limit: Duration,
        up: &mut KeptUp,
    ) -> Result<Asked, Failure> {
        let mut is_up = true;
        self.ask_with(remote, limit, || {
            is_up = is_up && self.keep(up, Some(Instant::now())) == Kept::TimeOver;
        })
    }

    fn ask_with(
        &self,
        remote: &str,
        limit: Duration,
        meanwhile: impl FnMut(),
    ) -> Result<Asked, Failure> {
        let args = [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ClearAllForwardings=yes",
            self.alias,
            remote,
        ];
        ssh::ask(self.ssh, &args, limit, meanwhile)
    }

    /// The last line of a program's output, masked.
    fn last_line(&self, bytes: &[u8]) -> Option<String> {
        mask::last_line(bytes, self.alias, &self.parts.ctx.home)
    }

    /// The last line the host said, on stderr before stdout.
    fn hosts_words(&self, stdout: &[u8], stderr: &[u8]) -> Option<String> {
        self.last_line(stderr).or_else(|| self.last_line(stdout))
    }

    /// The failure of a connection that never came up, with ssh's own last line.
    fn failed(&self, stderr: &[u8]) -> Failure {
        fail(match self.last_line(stderr) {
            Some(line) => format!("agentspace: The connection to the host failed: {line}"),
            None => "agentspace: The connection to the host failed.".to_string(),
        })
    }

    /// Why a step that the host was in the middle of ended, with ssh's own last line.
    fn ended(&self, stderr: &[u8]) -> String {
        match self.last_line(stderr) {
            Some(line) => format!("the connection to the host has ended ({line})."),
            None => "the connection to the host has ended.".to_string(),
        }
    }

    /// Why the host's script did not do what was asked: its last line of words, on stdout but for a
    /// form it refuses.
    fn scripts_words(&self, stdout: &Said, stderr: &Said) -> String {
        self.last_line(&stdout.bytes)
            .or_else(|| self.last_line(&stderr.bytes))
            .unwrap_or_else(|| "the host did not say why.".to_string())
    }

    fn no_answer(&self, limit: Duration) -> Failure {
        fail(format!(
            "agentspace: The host did not answer within {} seconds, so the desktop was not opened.",
            limit.as_secs()
        ))
    }

    /// Lets the host join Tailscale, and has its desktop started there. Tailscale is installed first on
    /// a host that has none (D208 S9), and set right on one that has not joined, since an install that
    /// was cut off leaves a program there and no service. **A host that has joined is asked for nothing
    /// unless nothing listens on its address**: a DCV that hangs is one the script leaves alone. Gives the way, and whether the host was asked to start its desktop.
    fn let_join(&self, way: Way) -> Result<(Way, bool), Failure> {
        let key = self.key;
        let (saying, failing) = match way {
            Way::NotJoined | Way::NotInstalled => (JOINING, NOT_JOINED_YET),
            Way::Tailscale(address) => {
                self.parts.say.progress(LOOKING, None);
                match self.certificate(address) {
                    Certificate::NoDesktop(NoDesktop::NotRunning) => (STARTING, NOT_STARTED),
                    // One that could not be read MAY be a desktop that somebody looks at.
                    Certificate::NoDesktop(NoDesktop::Hung)
                    | Certificate::Read(_)
                    | Certificate::Unread => return Ok((way, false)),
                }
            }
            _ => {
                return Err(fail(format!(
                    "agentspace: The host cannot join Tailscale: {}",
                    why_a_tunnel(key, way)
                )));
            }
        };
        let mut up = KeptUp {
            held: self.start_held(HOLDING, &["-o", "ClearAllForwardings=yes"], None)?,
            stamps: Stamps::after(self.timing.stamp),
        };
        if way.address().is_none() {
            let saying = match way {
                Way::NotInstalled => INSTALLING,
                _ => CHECKING,
            };
            self.install(saying, &mut up)?;
            // A join stops the desktop, which would be for nothing when nobody can wait for it.
            if self.keep(&mut up, Some(Instant::now())) != Kept::TimeOver {
                return Err(self.lost_before_the_join());
            }
        }
        if let Some(link) = self.join(saying, failing, &mut up)? {
            // The terminal alone: no log, no file and no failure's message holds it.
            let report = self.parts.report;
            report.report(LINK_TITLE);
            report.report(&link);
            // Said now, since a person who ends this command ends it with no more words.
            report.report(&format!(
                "The host's desktop cannot be seen until it has joined. If this command ends before that, run {} once you have approved it.",
                joining(key)
            ));
            self.wait_for_approval(&mut up)?;
            self.parts.say.progress(JOINED, None);
            // DCV stays stopped while a host waits to join, and this is what starts it.
            if self.join(STARTING, NOT_STARTED, &mut up)?.is_some() {
                return Err(fail(format!(
                    "{NOT_STARTED} it asked to be approved again. {}",
                    stopped_until(key)
                )));
            }
        }
        up.held.close(self.timing.close);
        match self.address()? {
            Way::Tailscale(address) => Ok((Way::Tailscale(address), true)),
            _ => Err(fail(format!(
                "agentspace: The host said that it has joined Tailscale, and then gave no address there. Run {} again.",
                joining(key)
            ))),
        }
    }

    /// The held connection was lost before the host joined.
    fn lost_before_the_join(&self) -> Failure {
        fail(format!(
            "agentspace: The connection to the host has ended before the host joined Tailscale, so its desktop cannot be seen. Run {} again.",
            joining(self.key)
        ))
    }

    /// Has the host install Tailscale, or set it right. One that is not ready for a join by then is a
    /// failure, and no join is asked for. On a host where all is right the script changes nothing.
    fn install(&self, saying: &str, up: &mut KeptUp) -> Result<(), Failure> {
        let again = joining(self.key);
        let limit = self.timing.install;
        // The script stops DCV before the installer runs, and starts it after.
        let cut_off = format!(
            "Its desktop may stay stopped until that is done. Run {again} again; a second run does no harm."
        );
        self.parts.say.progress(saying, None);
        let failed = |why: &str| {
            Err(fail(format!(
                "agentspace: Installing Tailscale on the host failed: {why}"
            )))
        };
        match self.ask_kept_up(ASK_INSTALL, limit, up)? {
            Asked::Ended { code: Some(0), .. } => Ok(()),
            Asked::Ended {
                code: Some(code), ..
            } if NEEDS_RESTART.contains(&code) => Err(fail(format!(
                "agentspace: Tailscale was installed on the host, which needs a restart before it can join. Restart it, and then run {again} again."
            ))),
            Asked::Ended {
                code: Some(SSH_FAILED) | None,
                stderr,
                ..
            } => failed(&format!(
                "{} It may still be going on there. {cut_off}",
                self.ended(&stderr.bytes)
            )),
            Asked::Ended { stdout, stderr, .. } => failed(&self.scripts_words(&stdout, &stderr)),
            Asked::NoAnswer => Err(fail(format!(
                "agentspace: Installing Tailscale on the host did not end within {}, and may still be going on there. {cut_off}",
                span(limit)
            ))),
        }
    }

    /// Waits until the host has joined, which a person approves, and keeps it up meanwhile.
    fn wait_for_approval(&self, up: &mut KeptUp) -> Result<(), Failure> {
        let key = self.key;
        let limit = self.timing.approval;
        let deadline = Instant::now() + limit;
        let waiting = format!("Waiting for the host to join, for at most {}.", span(limit));
        self.parts.say.progress(&waiting, None);
        loop {
            let until = deadline.min(Instant::now() + self.timing.poll);
            if self.keep(up, Some(until)) != Kept::TimeOver {
                return Err(self.lost_before_the_join());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(fail(format!(
                    "agentspace: The host did not join Tailscale within {}. Its desktop cannot be seen until it has joined and {} was run again.",
                    span(limit),
                    joining(key)
                )));
            }
            if self.has_joined(left.min(self.timing.ask)) {
                return Ok(());
            }
        }
    }

    /// Whether the host has an address on Tailscale by now. Any other answer, and none within
    /// `limit`, is a no, so that one connection that fails does not end the wait.
    fn has_joined(&self, limit: Duration) -> bool {
        matches!(
            self.ask(ASK_ADDRESS, limit),
            Ok(Asked::Ended { code: Some(0), stdout, .. })
                if !stdout.cut && tailscale_address(&stdout.bytes).is_some()
        )
    }

    /// The way as this laptop can use it: a host's address on Tailscale is one only when Tailscale
    /// is here too and the host answers over it, and it is given time to turn direct (D208 S5, S6).
    fn reached(&self, way: Way, tailscale: Option<&Program>) -> Way {
        let Some(program) = tailscale else {
            // That is what stands in the way first, and joining the host would not help.
            return match way {
                Way::Tailscale(_) | Way::NotJoined | Way::NotInstalled => Way::NotHere,
                _ => way,
            };
        };
        let Way::Tailscale(address) = way else {
            return way;
        };
        let line = "Trying for a direct connection over Tailscale, for at most 15 seconds.";
        self.parts.say.progress(line, None);
        match route::to(program, address, self.timing.direct) {
            Route::Direct => way,
            Route::Relayed => Way::Relayed(address),
            Route::None => Way::NoAnswer,
        }
    }

    /// Asks for the host's address on Tailscale.
    fn address(&self) -> Result<Way, Failure> {
        match self.ask(ASK_ADDRESS, self.timing.ask)? {
            Asked::NoAnswer => Err(self.no_answer(self.timing.ask)),
            Asked::Ended {
                code: Some(0),
                stdout,
                ..
            } => match tailscale_address(&stdout.bytes) {
                Some(address) if !stdout.cut => Ok(Way::Tailscale(address)),
                _ => Err(fail(ANSWER_UNREADABLE.to_string())),
            },
            // Ended by a signal, it answered nothing either.
            Asked::Ended {
                code: Some(SSH_FAILED) | None,
                stderr,
                ..
            } => Err(self.failed(&stderr.bytes)),
            // PowerShell's words are its help text here, so they are not shown.
            Asked::Ended {
                code: Some(NO_SCRIPT),
                ..
            } => Ok(Way::NoScript),
            Asked::Ended {
                code,
                stdout,
                stderr,
            } => {
                if let Some(line) = self.hosts_words(&stdout.bytes, &stderr.bytes) {
                    let line = format!("The host said about Tailscale: {line}");
                    self.parts.say.progress(&line, None);
                }
                Ok(match code {
                    Some(NOT_JOINED) => Way::NotJoined,
                    Some(NOT_INSTALLED) => Way::NotInstalled,
                    _ => Way::Unsaid,
                })
            }
        }
    }

    /// Has the host join Tailscale, and start its DCV once it has. `None` when it has joined, and the
    /// link to open when a person MUST approve the host first, with its DCV stopped until then. A
    /// failure's line starts with `failing`.
    ///
    /// **A 0 does not say that DCV runs**, only that its start was asked for. The host's line says what
    /// came of it, and the certificate shows it.
    fn join(
        &self,
        saying: &str,
        failing: &str,
        up: &mut KeptUp,
    ) -> Result<Option<String>, Failure> {
        let limit = self.timing.join;
        let stopped = stopped_until(self.key);
        let failed = |why: &str| Err(fail(format!("{failing} {why}")));
        self.parts.say.progress(saying, None);
        let remote = format!("{ASK_JOIN} {}", self.key.tailscale_name());
        let (code, stdout, stderr) = match self.ask_kept_up(&remote, limit, up)? {
            Asked::NoAnswer => {
                return failed(&format!(
                    "the host did not answer within {}. {stopped}",
                    span(limit)
                ));
            }
            Asked::Ended {
                code,
                stdout,
                stderr,
            } => (code, stdout, stderr),
        };
        match code {
            Some(0) => {
                if let Some(line) = self.last_line(&stdout.bytes) {
                    let line = format!("The host said about Tailscale: {line}");
                    self.parts.say.progress(&line, None);
                }
                Ok(None)
            }
            // What the host said is shown nowhere on this path: its last line is the link.
            Some(LINK_PRINTED) => match join_link(&stdout.bytes) {
                Some(link) => Ok(Some(link.to_string())),
                None => failed(&format!(
                    "the host gave no link that can be used. {stopped}"
                )),
            },
            Some(SSH_FAILED) | None => failed(&format!("{} {stopped}", self.ended(&stderr.bytes))),
            Some(_) => {
                let words = self.scripts_words(&stdout, &stderr);
                // The script also fails when the host has joined and something else is not as it
                // should be, with DCV started all the same. The certificate then shows what came of it.
                if self.has_joined(self.timing.ask) {
                    let line =
                        format!("agentspace: The host has joined Tailscale, and said: {words}");
                    self.parts.say.warning(&line);
                    return Ok(None);
                }
                failed(&words)
            }
        }
    }

    /// Opens the one connection that is held, and waits for the host's first answer over it. Gives
    /// it with the address and port DCV answers on.
    fn open(&self, way: Way) -> Result<(Held, Ipv4Addr, u16), Failure> {
        if let Some(address) = way.address() {
            let held = self.start_held(HOLDING, &["-o", "ClearAllForwardings=yes"], None)?;
            return Ok((held, address, DCV_PORT));
        }
        let (held, port) = self.open_tunnel()?;
        Ok((held, Ipv4Addr::LOCALHOST, port))
    }

    /// The same through a tunnel, with its port. **Only a port that ssh said it could not open is
    /// tried again**, on another, for [`PORT_TRIES`] in all: another program MAY have taken it since
    /// it was chosen. Every other failure is one at once.
    fn open_tunnel(&self) -> Result<(Held, u16), Failure> {
        let closed = || fail(PORT_CLOSED.to_string());
        let mut tried = Vec::new();
        loop {
            let port = free_port(&tried).ok_or_else(closed)?;
            let forward = format!("127.0.0.1:{port}:127.0.0.1:{DCV_PORT}");
            // It MUST NOT have `ClearAllForwardings`, which clears its own `-L` too, nor
            // `ExitOnForwardFailure`: the lease's name asks for two forwards that the keeper's
            // connection usually holds already.
            // At `DEBUG1` ssh says when its own listener is given a connection, which is the proof
            // that the port is its own ([`forwarded`]), whatever the person's own configuration says.
            let args = ["-o", "LogLevel=DEBUG1", "-L", &forward];
            let saying = if tried.is_empty() {
                HOLDING
            } else {
                ANOTHER_PORT
            };
            let held = self.start_held(saying, &args, Some(forwarded(port)))?;
            tried.push(port);
            match self.port_said(&held, port) {
                Some(Port::Opened) => return Ok((held, port)),
                // This ssh is ended here, before the next one is started.
                Some(Port::NotOpened) if tried.len() < PORT_TRIES => drop(held),
                _ => return Err(closed()),
            }
        }
    }

    /// Starts the ssh that is held, with `way_args` among its arguments, and waits for the host's
    /// first answer over it. `saying` is said before it.
    fn start_held(
        &self,
        saying: &str,
        way_args: &[&str],
        forwarded: Option<Forwarded>,
    ) -> Result<Held, Failure> {
        let seam = self.parts.reach.seam(&self.key.platform).ok_or_else(|| {
            fail("agentspace: desktop is for a windows/amd64 host alone.".to_string())
        })?;
        let remote = seam.desktop_proof_command()?;
        let mut args = vec!["-T", "-o", "BatchMode=yes"];
        args.extend(way_args);
        args.extend([self.alias, &remote]);
        self.parts.say.progress(saying, None);
        let mut held = Held::start(self.ssh, &args, forwarded)?;

        let deadline = Instant::now() + self.timing.first_answer;
        let first = if held.ask_for_a_stamp() {
            held.next(deadline)
        } else {
            Next::Ended
        };
        match first {
            Next::Answer(stamped) => self.warn_unless(stamped),
            Next::TimeOver => return Err(self.no_answer(self.timing.first_answer)),
            Next::Ended | Next::ViewerEnded => return Err(self.failed(&held.said().bytes)),
        }
        Ok(held)
    }

    /// Asks the host for the certificate its DCV presents at `address`, one of the host's own.
    fn certificate(&self, address: Ipv4Addr) -> Certificate {
        let ask = || {
            let seam = self.parts.reach.seam(&self.key.platform)?;
            let script = seam.desktop_certificate_script(address).ok()?;
            let remote = seam.remote_command(&script).ok()?;
            self.ask(&remote, self.timing.certificate).ok()
        };
        match ask() {
            Some(Asked::Ended {
                code: Some(0),
                stdout,
                ..
            }) => fingerprint(&stdout.bytes).map_or(Certificate::Unread, Certificate::Read),
            Some(Asked::Ended {
                code: Some(NOTHING_LISTENS),
                ..
            }) => Certificate::NoDesktop(NoDesktop::NotRunning),
            Some(Asked::Ended {
                code: Some(NOTHING_ANSWERS),
                ..
            }) => Certificate::NoDesktop(NoDesktop::Hung),
            _ => Certificate::Unread,
        }
    }

    /// Shows the fingerprint of the certificate the host's DCV presents, whatever `-Quiet` says, for
    /// a person to compare with the one the viewer shows. **One that cannot be read is said, and
    /// stops nothing**, but a DCV that does not run there, or hangs, does, since there is nothing to
    /// see. One that `-Join` has just had started (`was_started`) is given time to listen.
    fn show_fingerprint(&self, way: Way, was_started: bool) -> Result<(), Failure> {
        let address = way.address().unwrap_or(Ipv4Addr::LOCALHOST);
        let deadline = Instant::now() + self.timing.start;
        let mut is_first = true;
        let read = loop {
            match self.certificate(address) {
                Certificate::Read(fingerprints) => break Some(fingerprints),
                Certificate::Unread => break None,
                Certificate::NoDesktop(_) if was_started && Instant::now() < deadline => {
                    if std::mem::take(&mut is_first) {
                        self.parts.say.progress(WAITING_FOR_IT, None);
                    }
                    std::thread::sleep(self.timing.poll);
                }
                Certificate::NoDesktop(why) => {
                    return Err(no_desktop(self.key, way, why, was_started));
                }
            }
        };
        let lines = match read {
            Some([one, two]) => vec![SHA1_TITLE.to_string(), one, two, COMPARE.to_string()],
            None => vec![NO_FINGERPRINT.to_string()],
        };
        for line in &lines {
            self.parts.report.report(line);
        }
        Ok(())
    }

    fn warn_unless(&self, stamped: bool) {
        if !stamped && !self.has_warned.replace(true) {
            self.parts.say.warning(NOT_STAMPED);
        }
    }

    /// What ssh says of the tunnel's port once that takes a connection, in time, or `None`. It is this
    /// ssh's only when it says so ([`Forwarded`]): another program that has the port would take a
    /// connection as well.
    fn port_said(&self, held: &Held, port: u16) -> Option<Port> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let deadline = Instant::now() + self.timing.port;
        // Kept open until ssh has said that it has it.
        let mut connection = None;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if connection.is_none() && !left.is_zero() {
                connection = TcpStream::connect_timeout(&address, left).ok();
            }
            let wait = if connection.is_some() {
                deadline.saturating_duration_since(Instant::now())
            } else {
                Duration::from_millis(100).min(left)
            };
            let said = held.port(wait);
            if said.is_some() || Instant::now() >= deadline {
                return said;
            }
        }
    }

    /// Watches the viewer's process beside the connection.
    fn watch(&self, held: &mut Held, viewer: Child) -> Result<(), Failure> {
        held.watch(viewer).map_err(|_| {
            fail("agentspace: The viewer has opened, but this command cannot wait for it. Close it and run desktop again.".to_string())
        })
    }

    /// Stamps the host's proof of life through the connection, each time it is due, until the
    /// connection is lost, the viewer ends or `until` is over.
    fn keep(&self, up: &mut KeptUp, until: Option<Instant>) -> Kept {
        let KeptUp { held, stamps } = up;
        loop {
            let due = stamps.answer_by.unwrap_or(stamps.next);
            let stop = until.filter(|&until| until < due);
            match held.next(stop.unwrap_or(due)) {
                Next::Answer(stamped) => {
                    stamps.answer_by = None;
                    self.warn_unless(stamped);
                }
                Next::TimeOver if stop.is_some() => return Kept::TimeOver,
                Next::TimeOver if stamps.answer_by.is_some() => return Kept::Lost,
                Next::TimeOver => {
                    if !held.ask_for_a_stamp() {
                        return Kept::Lost;
                    }
                    *stamps = Stamps::after(self.timing.stamp);
                    stamps.answer_by = Some(Instant::now() + self.timing.answer);
                }
                Next::Ended => return Kept::Lost,
                // The viewer closes itself when it loses the host, so its end MAY be the
                // connection's.
                Next::ViewerEnded if held.has_ended() => return Kept::Lost,
                Next::ViewerEnded => return Kept::ViewerEnded,
            }
        }
    }

    /// Holds the connection, stamping the host's proof of life through it, until the viewer that
    /// started at `viewer` ends. With one that ended at once, until this command is ended.
    /// A connection that is lost fails with `lost`.
    ///
    /// **The viewer's end is a good one only when the host answers once more after it**: the viewer
    /// closes itself when it loses the host, and MAY notice that well before ssh does. The question
    /// goes over the connection that is held, since a new one could answer while this one is dead. It
    /// stamps the proof of life once more; one that could not be is no matter now, and is not said.
    fn hold(&self, held: Held, viewer: Instant, lost: &str) -> Result<(), Failure> {
        let stamps = Stamps::after(self.timing.stamp);
        let mut up = KeptUp { held, stamps };
        while self.keep(&mut up, None) == Kept::ViewerEnded {
            if viewer.elapsed() >= self.timing.short_viewer {
                if !up.held.answers_once_more(self.timing.last_answer) {
                    break;
                }
                up.held.close(self.timing.close);
                return Ok(());
            }
            self.parts.report.report(&format!(
                "The viewer ended right after it started: it may have handed the desktop to a viewer that was already open, or it may have failed. {HOLDS}"
            ));
        }
        Err(fail(lost.to_string()))
    }
}

impl Stamps {
    /// The next one is due after `interval`.
    fn after(interval: Duration) -> Stamps {
        Stamps {
            next: Instant::now() + interval,
            answer_by: None,
        }
    }
}
