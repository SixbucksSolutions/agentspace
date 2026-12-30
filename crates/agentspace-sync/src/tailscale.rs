//! A full run's `tailscale` step (docs/operator.md, Joining Tailscale by a key; D208 S9, S11, S12): a
//! Windows host with a GPU joins Terry's Tailscale network by a key made for it, with nobody clicking.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Its failure is a warning, never the run's**: the desktop is seen through the ssh tunnel all the
//!   same (D208 S4). **What is the run's failure is a desktop that no longer works after it**, since an
//!   install and a join both can stop Amazon DCV: the `viewer` check runs again whenever either was
//!   started, one whose answer was lost included. When the GPU setup restarts the host, this step comes right
//!   before that restart (D244 B5), and the setup's own checks after it are that check.
//! - **A host that serves another lease is left as it is.** The leases are read again right before each
//!   thing that disturbs its desktop.
//! - **The host is reached over ssh alone, never by Run Command**, which keeps what it is given and what
//!   it answers. The host gets its own key and no other secret, on ssh's stdin.
//! - **What the host's script says is shown only when it can hold no key and no link** ([`Answer::shown`]).

use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Context, Failure, Say};
use agentspace_run::Program;
use agentspace_state::{TailscaleClient, TailscaleFailure};
use zeroize::Zeroizing;

use crate::limited::{self, Ran};
use crate::tailscale_key::{self, KEY_PREFIX, Key};

const ASK_ADDRESS: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Address";
const ASK_INSTALL: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Install";
/// The host's name and ` -KeyStdin` follow it.
const ASK_JOIN: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Join -Name";

const HELD: &str = "The host is serving other leases, so its Tailscale was left as it is.";
const NEEDS_RESTART: &str = "Tailscale was installed on the host, which needs a restart before it can join, so it was not joined.";
const JOINED_ALREADY: &str = "The host had joined already.";
const NEEDS_RESTART_JOINED: &str =
    "Tailscale was installed on the host, which has joined and needs a restart.";
/// The install's exit code for a restart that is due, and what ssh makes of it where a code has 8 bits.
const RESTART_CODES: [i32; 2] = [3010, 194];
/// The codes of `-Address` for a host that has not joined: one that is not set up, and one that is.
const NOT_JOINED_CODES: [i32; 2] = [10, 11];
/// How much of a key in a row a line of the host's MUST NOT hold.
const KEY_PIECE: usize = 8;

/// How long each thing MAY take.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub address: Duration,
    pub install: Duration,
    pub join: Duration,
    /// One request of Tailscale's API.
    pub request: Duration,
}

/// The limits of a real run. The messages name them.
pub(crate) const LIMITS: Limits = Limits {
    address: Duration::from_secs(120),
    install: Duration::from_secs(15 * 60),
    join: Duration::from_secs(10 * 60),
    request: tailscale_key::REQUEST_LIMIT,
};

/// Finds one of the two programs the step starts.
type Find<'a> = &'a dyn Fn() -> Result<Program, Failure>;

/// What the step uses of the laptop's. A test gives its own.
pub(crate) struct Tools<'a> {
    pub client: &'a dyn Fn() -> Result<Option<TailscaleClient>, TailscaleFailure>,
    pub ssh: Find<'a>,
    pub curl: Find<'a>,
    pub limits: Limits,
}

/// Runs `act` with a real run's tools: the client stored under `home`, and the programs `env` or the
/// system names.
pub(crate) fn with_real_tools<T>(
    ctx: &Context,
    env: &dyn Fn(&str) -> Option<OsString>,
    home: &Path,
    act: impl FnOnce(&Tools<'_>) -> T,
) -> T {
    act(&Tools {
        client: &|| agentspace_state::tailscale_client(home),
        ssh: &|| agentspace_run::ssh_found_with(ctx, env),
        curl: &|| tailscale_key::curl(ctx, env),
        limits: LIMITS,
    })
}

/// How the step tells what it does, and asks what it may do.
pub(crate) struct Told<'a> {
    pub say: &'a dyn Say,
    /// Writes one `tailscale` line in the run's log, with its outcome and its reason.
    pub note: &'a dyn Fn(&str, Option<&str>),
    /// Whether a live `ready` lease holds the host now.
    pub held: &'a dyn Fn() -> Result<bool, Failure>,
}

/// How the step ended, with the one line that says so.
enum End {
    Done(String),
    Skipped(String),
    Warning(String),
}

/// The step, on the host `key`, whose recorded type has a GPU. `check_viewer` checks the desktop again,
/// and its failure is the only one this gives. Before the GPU setup's restart it checks nothing, since the
/// setup does so after it.
pub(crate) fn set_up(
    tools: &Tools<'_>,
    told: &Told<'_>,
    key: &HostKey,
    check_viewer: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    told.say.progress(
        &format!(
            "Setting up Tailscale on the host of '{}'...",
            key.host_name()
        ),
        None,
    );
    (told.note)("begun", None);
    let mut disturbed = false;
    let end = join(tools, told, key, &mut disturbed).unwrap_or_else(|end| end);
    match &end {
        End::Done(line) => (told.note)("done", Some(line)),
        End::Skipped(why) => {
            (told.note)("skipped", Some(why));
            told.say.progress(why, None);
        }
        End::Warning(message) => {
            (told.note)("warning", Some(message));
            told.say.warning(&format!("agentspace: {message}"));
        }
    }
    if disturbed { check_viewer() } else { Ok(()) }
}

/// The step's work. `Err` is an end before the last thing it does. `disturbed` is set once an install or
/// a join was started, whatever came of it.
fn join(
    tools: &Tools<'_>,
    told: &Told<'_>,
    key: &HostKey,
    disturbed: &mut bool,
) -> Result<End, End> {
    let free = || match (told.held)() {
        Ok(false) => Ok(()),
        Ok(true) => Err(End::Skipped(HELD.to_string())),
        Err(f) => Err(End::Warning(format!(
            "Whether the host is serving other leases could not be read, so its Tailscale was left as it is: {}",
            crate::provision::log_reason(&f.message)
        ))),
    };
    free()?;
    let host = Host {
        ssh: (tools.ssh)(),
        alias: key.operator_alias(),
    };

    let asked = "The host could not be asked about Tailscale";
    let answer = host
        .run(ASK_ADDRESS, None, tools.limits.address)
        .and_then(|ran| ran.ended("120 seconds"))
        .map_err(|what| warning(asked, &what))?;
    let has_joined = match answer.code {
        0 if answer.alone && is_an_address(&answer.line) => true,
        0 => return Err(warning(asked, "its answer could not be read.")),
        code if NOT_JOINED_CODES.contains(&code) => false,
        code => return Err(warning(asked, &ended_with(code))),
    };

    free()?;
    let not_set_up = "Tailscale was not set up on the host";
    let installed = host
        .run(ASK_INSTALL, None, tools.limits.install)
        .inspect(|_| *disturbed = true)
        .and_then(|ran| ran.ended("15 minutes"))
        .map_err(|what| warning(not_set_up, &what))?;
    if RESTART_CODES.contains(&installed.code) {
        let due = if has_joined {
            NEEDS_RESTART_JOINED
        } else {
            NEEDS_RESTART
        };
        return Err(End::Warning(due.to_string()));
    }
    let line = installed.shown(None);
    if installed.code != 0 {
        return Err(warning(not_set_up, &line));
    }
    (told.note)("installed", Some(&line));
    if has_joined {
        return Ok(End::Done(JOINED_ALREADY.to_string()));
    }

    free()?;
    let client = match (tools.client)() {
        Ok(Some(client)) => client,
        // A file on a system that keeps none is no client there.
        Ok(None) | Err(TailscaleFailure::Unsupported) => {
            return Err(End::Skipped(format!(
                "No Tailscale client is stored, so the host was not joined. To join it, run agentspace-operator desktop -Host {} -Join.",
                if key.is_default() {
                    key.operator_host()
                } else {
                    format!("{} -Platform {}", key.operator_host(), key.platform)
                }
            )));
        }
        Err(failure) => {
            return Err(warning(
                "The stored Tailscale client could not be used, so the host was not joined",
                &failure.to_string(),
            ));
        }
    };
    let name = key.tailscale_name();
    let made = (tools.curl)()
        .map_err(|f| crate::provision::log_reason(&f.message))
        .and_then(|curl| tailscale_key::ask(&curl, &client, &name, tools.limits.request))
        .map_err(|what| {
            warning(
                "Tailscale gave no key for the host, so it was not joined",
                &what,
            )
        })?;
    drop(client);

    free()?;
    let did_not_join = "The host did not join Tailscale";
    let joined = host
        .run(
            &format!("{ASK_JOIN} {name} -KeyStdin"),
            Some(&made),
            tools.limits.join,
        )
        .inspect(|_| *disturbed = true)
        .and_then(|ran| ran.ended("10 minutes"))
        .map_err(|what| warning(did_not_join, &what))?;
    let line = joined.shown(Some(&made));
    if joined.code != 0 {
        return Err(warning(did_not_join, &line));
    }
    Ok(End::Done(line))
}

fn warning(at: &str, what: &str) -> End {
    End::Warning(format!("{at}: {what}"))
}

fn ended_with(code: i32) -> String {
    format!("its script ended with {code}.")
}

/// The one thing `-Address` answers for a host that has joined: an address of a tailnet's,
/// 100.64.0.0/10.
fn is_an_address(line: &str) -> bool {
    line.parse::<Ipv4Addr>()
        .is_ok_and(|a| a.octets()[0] == 100 && a.octets()[1] & 0xC0 == 64)
}

/// The host, as the step reaches it.
struct Host {
    ssh: Result<Program, Failure>,
    alias: String,
}

impl Host {
    /// Runs `command` on the host, `key` and a line end as its stdin, or none. `Err` is an ssh that was
    /// not started, in its finder's words.
    fn run(&self, command: &str, key: Option<&Key>, limit: Duration) -> Result<Ran, String> {
        let ssh = self
            .ssh
            .as_ref()
            .map_err(|f| crate::provision::log_reason(&f.message))?;
        let stdin = key.map(|key| {
            let mut line = Zeroizing::new(Vec::with_capacity(key.text().len() + 1));
            line.extend_from_slice(key.text().as_bytes());
            line.push(b'\n');
            line
        });
        let args = [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ClearAllForwardings=yes",
            &self.alias,
            command,
        ];
        limited::run(ssh, &args, stdin, limit).map_err(|line| crate::provision::log_reason(&line))
    }
}

/// What a script on the host ended with: its exit code, and its last line, which can hold a secret.
struct Answer {
    code: i32,
    line: Zeroizing<String>,
    /// Whether it said that line and no other.
    alone: bool,
}

impl Ran {
    /// The script's own answer. `Err` is what came in place of one, `limit` being its limit in words.
    fn ended(self, limit: &str) -> Result<Answer, String> {
        match self {
            Ran::NoAnswer { stdout } => {
                drop(stdout); // A partial answer can hold a key.
                Err(format!("it did not end within {limit}."))
            }
            // 255 is ssh's own.
            Ran::Ended {
                code: None | Some(255),
                ..
            } => Err("the connection failed.".to_string()),
            Ran::Ended {
                code: Some(code),
                stdout,
                ..
            } => {
                let text = Zeroizing::new(String::from_utf8_lossy(&stdout).into_owned());
                let text = text.trim_start_matches('\u{feff}');
                let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
                let last = lines.next_back().unwrap_or_default();
                Ok(Answer {
                    code,
                    line: Zeroizing::new(last.to_string()),
                    alone: lines.next().is_none(),
                })
            }
        }
    }
}

impl Answer {
    /// The line as it MAY be shown and logged, each control character written `?`, or words of
    /// agentspace's own in its place: when there is none, and when it could hold a key or a link. `key`
    /// is the one the host was given, if any.
    fn shown(&self, key: Option<&Key>) -> String {
        if self.line.is_empty() {
            return ended_with(self.code);
        }
        let holds_a_piece = key.is_some_and(|key| {
            let secret = &key.text().as_bytes()[KEY_PREFIX.len()..];
            secret.windows(KEY_PIECE.min(secret.len())).any(|piece| {
                self.line
                    .as_bytes()
                    .windows(piece.len())
                    .any(|w| w == piece)
            })
        });
        if holds_a_piece || self.line.contains("tskey-") || self.line.contains("://") {
            return format!(
                "its script ended with {}, and what it said is not shown.",
                self.code
            );
        }
        self.line
            .chars()
            .map(|c| if c.is_control() { '?' } else { c })
            .collect()
    }
}
