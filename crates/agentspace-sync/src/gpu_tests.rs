//! The tests of the GPU setup (`gpu.rs`; #0550, D206 N2 and N3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A fake `Aws` holds a small model of one host**: its parts, its boot, its boot mark and its
//!   clock. Every command a test's platform names is a made-up word, so no test depends on the
//!   Windows text.
//! - **A test MUST NOT sleep**: the fake clock moves when the code sleeps on it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, CallerLine, Failure, GpuPart, GpuSetup, HostPlatform, Mode,
    Output, PatchMessages, SIGN_IN_MESSAGE, Say, SyncPlan,
};
use serde_json::{Value, json};

use crate::gpu::{Ahead, On, Stop, check_driver, check_viewer, set_up, start_ahead};

const ID: &str = "i-0123456789abcdef0";
const REGION: &str = "eu-west-3";
const ALIAS: &str = "agentspace-host.made-up.windows-amd64";
const DOCUMENT: &str = "Made-Up-Document";
const COMMENT: &str = "agentspace provision: gpu";
const AHEAD_COMMENT: &str = "agentspace provision: gpu ahead";
/// What the ahead command says when it has done its work.
const AHEAD_SAYS: &str = "fetched: driver 0 in 55 s, viewer 0 in 4 s, route 0 in 3 s";
const PATCH_QUESTION: &str = "ask the patch run";
const MARK: &str = "make the boot mark";
const RESTART: &str = "ask for a restart";
const BOOT: &str = "ask which boot";
const PARTS: [&str; 3] = ["driver", "desktop", "viewer"];
/// Why the driver is installed before any check.
const AHEAD_UNENDED: &str =
    "The ahead command is not known to have ended, so its end is waited for.";
/// What each part's check says while the part does not work.
const MISSING: [&str; 3] = [
    "No driver: nvidia-smi was not found.",
    "No desktop: nobody is signed in at the console.",
    "No viewer: the DCV service is not there.",
];
/// What each part's check says while the part works.
const WORKS: [&str; 3] = [
    "The driver works.",
    "The desktop works.",
    "The viewer works.",
];
/// What each part's install says.
const INSTALLED: [&str; 3] = [
    "The driver is installed: 621.40.",
    "The desktop is set up.",
    "The viewer is installed.",
];

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

// ---- The platform ---------------------------------------------------------------------------

/// A platform whose GPU setup is three parts of made-up command words, each naming the GPU it was
/// asked for.
struct Made;

fn unused() -> Failure {
    Failure {
        message: "agentspace: The test platform has no such row.".to_string(),
        caller: CallerFailure::NotAvailable,
    }
}

impl HostPlatform for Made {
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
        DOCUMENT
    }
    fn remote_command(&self, script: &str) -> Result<String, Failure> {
        Ok(script.to_string())
    }
    fn host_setup(&self, _: &str) -> Result<agentspace_operator_api::HostSetup, Failure> {
        Err(unused())
    }
    fn sync_plan(&self) -> Result<SyncPlan, Failure> {
        Err(unused())
    }
    fn patch_check_command(&self) -> Result<String, Failure> {
        Ok(PATCH_QUESTION.to_string())
    }
    fn patch_messages(&self) -> PatchMessages {
        PatchMessages {
            phase: "Patching the made-up host...".to_string(),
            log_command: "cat patch.log".to_string(),
        }
    }
    fn horizon_command(&self, _: u64) -> Result<String, Failure> {
        Err(unused())
    }
    fn grow_script(&self) -> Result<String, Failure> {
        Err(unused())
    }
    fn push_zone(&self, _: &str, _: &str) -> Result<String, Failure> {
        Err(unused())
    }
    fn push_script(&self, _: &str) -> Result<String, Failure> {
        Err(unused())
    }
    fn gpu_setup(&self, gpu: &str) -> Option<GpuSetup> {
        if gpu != "l4" && gpu != "l40s" {
            return None;
        }
        Some(GpuSetup {
            parts: PARTS
                .iter()
                .map(|&name| GpuPart {
                    name,
                    check_command: format!("check {name} {gpu}"),
                    install_command: format!("install {name} {gpu}"),
                })
                .collect(),
            look_command: format!("look {gpu}"),
            mark_command: MARK.to_string(),
            restart_command: RESTART.to_string(),
            boot_command: BOOT.to_string(),
            ahead_fetch_command: format!("fetch ahead {gpu}"),
            ahead_install_command: format!("install ahead {gpu}"),
        })
    }
}

// ---- The host -------------------------------------------------------------------------------

/// Which command of the platform's a Run Command carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cmd {
    /// The one look at all three parts.
    Look,
    Check(usize),
    Install(usize),
    Mark,
    Restart,
    Boot,
    Patch,
    /// The ahead command, and whether it installs too.
    Ahead(bool),
}

impl Cmd {
    fn of(command: &str) -> Cmd {
        for (start, installs) in [("fetch ahead ", false), ("install ahead ", true)] {
            if command.starts_with(start) {
                return Cmd::Ahead(installs);
            }
        }
        if command.starts_with("look ") {
            return Cmd::Look;
        }
        for (i, name) in PARTS.iter().enumerate() {
            if command.starts_with(&format!("check {name} ")) {
                return Cmd::Check(i);
            }
            if command.starts_with(&format!("install {name} ")) {
                return Cmd::Install(i);
            }
        }
        match command {
            MARK => Cmd::Mark,
            RESTART => Cmd::Restart,
            BOOT => Cmd::Boot,
            PATCH_QUESTION => Cmd::Patch,
            other => panic!("An unknown command was sent: {other}"),
        }
    }

    fn shown(self) -> String {
        match self {
            Cmd::Look => "look".to_string(),
            Cmd::Check(i) => format!("check {}", PARTS[i]),
            Cmd::Install(i) => format!("install {}", PARTS[i]),
            Cmd::Mark => "mark".to_string(),
            Cmd::Restart => "restart".to_string(),
            Cmd::Boot => "boot".to_string(),
            Cmd::Patch => "patch".to_string(),
            Cmd::Ahead(_) => "ahead".to_string(),
        }
    }
}

/// How one attempt of a command goes, in place of the model's own answer.
#[derive(Debug, Clone)]
enum Reply {
    /// The send fails with these words.
    SendFails(&'static str),
    /// The send answers with no `CommandId`.
    NoId,
    /// The invocation ends in `Success` with this output.
    Out(&'static str),
    /// The invocation ends in `Success` with `agentspace-result <code> <line>`.
    Result(&'static str, &'static str),
    /// A look that ends in `Success` with this result of this part, the others' being the model's own.
    Part(usize, &'static str, &'static str),
    /// The invocation ends in this status, with these details and this output.
    Ended(&'static str, &'static str, &'static str),
    /// The invocation never ends.
    Hang,
}

/// One `send-command`, as it was asked.
#[derive(Debug, Clone)]
struct Sent {
    at: Duration,
    boot: u8,
    cmd: Cmd,
    args: Vec<String>,
}

struct Invocation {
    cmd: Cmd,
    reply: Option<Reply>,
    boot: u8,
    polls: Vec<Duration>,
}

/// The host and everything the run did to it.
struct State {
    /// Whether each part's check answers 0.
    there: [bool; 3],
    /// Each install's exit code: `0`, `3010`, `1`, or `none`.
    exits: [&'static str; 3],
    /// A part its install does not make work.
    stuck: [bool; 3],
    /// A part that asked for a restart, and works from the next boot.
    after_restart: [bool; 3],
    /// How long after the restart is asked the old boot goes down; `None` for never.
    down_after: Option<Duration>,
    /// How long the host is down; `None` for good.
    down_for: Option<Duration>,
    restart_at: Option<Duration>,
    boot: u8,
    marked: bool,
    /// Session Manager's agent reads as not `Online` before this time.
    offline_until: Duration,
    patch: &'static str,
    /// The new boot's patch run restarts the host once more, this long after it is first asked of, and the
    /// host is then down for 90 seconds.
    patch_restarts_after: Option<Duration>,
    patch_asked_at: Option<Duration>,
    /// The replies of the next attempts of a command, in order.
    next: HashMap<Cmd, VecDeque<Reply>>,
    /// The reply of every attempt of a command after those.
    always: HashMap<Cmd, Reply>,
    /// The call, counted from 0, that fails with the lost sign-in.
    sign_in_at: Option<usize>,
    /// Each call: its operation, and the command it is about.
    calls: Vec<(String, Option<Cmd>)>,
    regions: Vec<String>,
    sends: Vec<Sent>,
    invocations: Vec<Invocation>,
    /// The sends and the noted lines, in order.
    trace: Vec<String>,
    notes: Vec<(String, Option<String>)>,
    /// The warnings a person is given.
    warnings: Vec<String>,
    /// The instance `agentspace-run` held noted as each restart was asked.
    noted_at_restart: Vec<Option<String>>,
    /// The question of the leases, counted from 1, from which another lease holds the host.
    held_from: Option<usize>,
    held_asked: usize,
    /// The work before the restart fails.
    before_restart_fails: bool,
}

struct Host {
    now: Cell<Duration>,
    state: RefCell<State>,
}

impl Host {
    /// A host on which `there` says which parts work already, and whose installs exit `exits`.
    fn new(there: [bool; 3], exits: [&'static str; 3]) -> Host {
        Host {
            now: Cell::new(Duration::ZERO),
            state: RefCell::new(State {
                there,
                exits,
                stuck: [false; 3],
                after_restart: [false; 3],
                down_after: Some(secs(20)),
                down_for: Some(secs(90)),
                restart_at: None,
                boot: 1,
                marked: false,
                offline_until: Duration::ZERO,
                patch: "patched",
                patch_restarts_after: None,
                patch_asked_at: None,
                next: HashMap::new(),
                always: HashMap::new(),
                sign_in_at: None,
                calls: Vec::new(),
                regions: Vec::new(),
                sends: Vec::new(),
                invocations: Vec::new(),
                trace: Vec::new(),
                notes: Vec::new(),
                warnings: Vec::new(),
                noted_at_restart: Vec::new(),
                held_from: None,
                held_asked: 0,
                before_restart_fails: false,
            }),
        }
    }

    /// Every part there.
    fn ready() -> Host {
        Host::new([true; 3], ["0"; 3])
    }

    /// `part` alone missing, its install exiting `exit`.
    fn missing(part: usize, exit: &'static str) -> Host {
        let mut there = [true; 3];
        let mut exits = ["0"; 3];
        there[part] = false;
        exits[part] = exit;
        Host::new(there, exits)
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.borrow_mut())
    }

    fn next(&self, cmd: Cmd, replies: &[Reply]) {
        self.with(|s| {
            s.next
                .entry(cmd)
                .or_default()
                .extend(replies.iter().cloned())
        });
    }

    fn always(&self, cmd: Cmd, reply: Reply) {
        self.with(|s| s.always.insert(cmd, reply));
    }

    /// Moves the host to what it is now, and says whether it is up.
    fn up(&self) -> bool {
        let now = self.now.get();
        self.with(|s| {
            let Some(asked) = s.restart_at else {
                return now >= s.offline_until;
            };
            let Some(after) = s.down_after else {
                return now >= s.offline_until;
            };
            if now < asked + after {
                return now >= s.offline_until;
            }
            let Some(down) = s.down_for else {
                return false;
            };
            if now < asked + after + down {
                return false;
            }
            if s.boot == 1 {
                s.boot = 2;
                s.marked = false;
                for i in 0..3 {
                    s.there[i] |= s.after_restart[i];
                }
            }
            if let (Some(after), Some(asked)) = (s.patch_restarts_after, s.patch_asked_at) {
                if now >= asked + after + secs(90) {
                    s.boot = 3;
                } else if now >= asked + after {
                    return false;
                }
            }
            true
        })
    }

    /// The model's own output of a command, which the command's effect goes with.
    fn run(&self, cmd: Cmd) -> String {
        if cmd == Cmd::Look {
            return (0..3).map(|i| self.run(Cmd::Check(i))).collect();
        }
        self.with(|s| match cmd {
            Cmd::Look => unreachable!(),
            Cmd::Check(i) if s.there[i] => format!("agentspace-result 0 {}\r\n", WORKS[i]),
            Cmd::Check(i) => format!("agentspace-result 10 {}\r\n", MISSING[i]),
            Cmd::Install(i) => {
                if !s.stuck[i] {
                    match s.exits[i] {
                        "0" => s.there[i] = true,
                        "3010" => s.after_restart[i] = true,
                        _ => {}
                    }
                }
                format!("agentspace-result {} {}\r\n", s.exits[i], INSTALLED[i])
            }
            Cmd::Mark => {
                s.marked = true;
                "marked\r\n".to_string()
            }
            Cmd::Restart => String::new(),
            Cmd::Boot if s.marked => "same-boot\r\n".to_string(),
            Cmd::Boot => "restarted\r\n".to_string(),
            Cmd::Patch if s.patch_restarts_after.is_some() && s.boot < 3 => {
                s.patch_asked_at.get_or_insert(self.now.get());
                "pending\n".to_string()
            }
            Cmd::Patch => format!("{}\n", s.patch),
            Cmd::Ahead(_) => format!("agentspace-result 0 {AHEAD_SAYS}\r\n"),
        })
    }

    /// The set-up's result, with the noted lines kept.
    fn set_up(&self, gpu: &str) -> Result<(), Failure> {
        self.stopped(gpu).map_err(Stop::failure)
    }

    /// The set-up's result as the run reads it.
    fn stopped(&self, gpu: &str) -> Result<(), Stop> {
        self.stopped_after(gpu, None)
    }

    fn note(&self, outcome: &str, reason: Option<&str>) {
        self.with(|s| {
            s.notes
                .push((outcome.to_string(), reason.map(str::to_string)));
            s.trace.push(match reason {
                Some(reason) => format!("note {outcome}: {reason}"),
                None => format!("note {outcome}"),
            });
        });
    }

    fn start_ahead(&self, installs: bool) -> Option<Ahead> {
        start_ahead(&self.on("l4"), &|o, r| self.note(o, r), installs)
    }

    /// The set-up's result after the ahead command `ahead`.
    fn stopped_after(&self, gpu: &str, ahead: Option<&Ahead>) -> Result<(), Stop> {
        let note = |outcome: &str, reason: Option<&str>| self.note(outcome, reason);
        let before_restart = || {
            self.with(|s| {
                s.trace.push(BEFORE_RESTART.to_string());
                if s.before_restart_fails {
                    return Err(unused());
                }
                Ok(())
            })
        };
        let held = || {
            Ok(self.with(|s| {
                s.held_asked += 1;
                s.held_from.is_some_and(|from| s.held_asked >= from)
            }))
        };
        set_up(&self.on(gpu), &note, &held, ahead, &before_restart)
    }

    fn check_driver(&self) -> Result<(), Failure> {
        check_driver(&self.on("l4"))
    }

    fn on<'a>(&'a self, gpu: &'a str) -> On<'a> {
        On {
            aws: self,
            region: REGION,
            say: self,
            clock: self,
            id: ID,
            alias: ALIAS,
            platform: &Made,
            gpu,
        }
    }

    fn trace(&self) -> Vec<String> {
        self.with(|s| s.trace.clone())
    }

    fn sends(&self) -> Vec<Sent> {
        self.with(|s| s.sends.clone())
    }

    fn sends_of(&self, cmd: Cmd) -> Vec<Sent> {
        self.sends().into_iter().filter(|s| s.cmd == cmd).collect()
    }

    fn count(&self, cmd: Cmd) -> usize {
        self.sends_of(cmd).len()
    }

    fn installs(&self) -> usize {
        (0..3).map(|i| self.count(Cmd::Install(i))).sum()
    }

    /// The time since the first send of `cmd`.
    fn since(&self, cmd: Cmd) -> Duration {
        self.now.get() - self.sends_of(cmd)[0].at
    }
}

impl Aws for Host {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        assert_eq!(call.service, "ssm", "{}", call.operation);
        assert_eq!(call.output, Output::Json, "{}", call.operation);
        let now = self.now.get();
        let up = self.up();
        let operation = call.operation.to_string();
        let number = self.with(|s| {
            s.regions.push(call.region.to_string());
            s.calls.push((operation.clone(), None));
            assert!(s.calls.len() < 20_000, "The run does not end");
            s.calls.len() - 1
        });
        let lost = self.with(|s| s.sign_in_at == Some(number));
        let args: Vec<String> = call.args.iter().map(|a| a.to_string()).collect();
        match call.operation {
            "describe-instance-information" => {
                assert_eq!(args, ["--filters", &format!("Key=InstanceIds,Values={ID}")]);
                if lost {
                    return Err(AwsError::SignIn);
                }
                let status = if up { "Online" } else { "ConnectionLost" };
                Ok(json!({ "InstanceInformationList": [{ "PingStatus": status }] }))
            }
            "send-command" => {
                let at = args
                    .iter()
                    .position(|a| a == "--parameters")
                    .expect("--parameters");
                let parameters: Value =
                    serde_json::from_str(&args[at + 1]).expect("--parameters is JSON");
                let cmd = Cmd::of(parameters["commands"][0].as_str().expect("A command"));
                let (boot, reply) = self.with(|s| {
                    s.calls[number].1 = Some(cmd);
                    s.sends.push(Sent {
                        at: now,
                        boot: s.boot,
                        cmd,
                        args: args.clone(),
                    });
                    s.trace.push(cmd.shown());
                    if cmd == Cmd::Restart {
                        s.noted_at_restart.push(agentspace_run::ready_instance());
                    }
                    let reply = s
                        .next
                        .get_mut(&cmd)
                        .and_then(VecDeque::pop_front)
                        .or_else(|| s.always.get(&cmd).cloned());
                    (s.boot, reply)
                });
                if lost {
                    return Err(AwsError::SignIn);
                }
                // A restart that reaches the host happens, whatever its command's result says.
                let reaches = up
                    && !matches!(
                        reply,
                        Some(
                            Reply::SendFails(_) | Reply::NoId | Reply::Ended(_, "AccessDenied", _)
                        )
                    );
                if cmd == Cmd::Restart && reaches {
                    self.with(|s| {
                        s.restart_at.get_or_insert(now);
                    });
                }
                match reply {
                    Some(Reply::SendFails(words)) => {
                        return Err(AwsError::Failed(words.to_string()));
                    }
                    Some(Reply::NoId) => return Ok(json!({ "Command": {} })),
                    _ if !up => {
                        return Err(AwsError::Failed(
                            "An error occurred (InvalidInstanceId) when calling the SendCommand operation"
                                .to_string(),
                        ));
                    }
                    _ => {}
                }
                let id = self.with(|s| {
                    s.invocations.push(Invocation {
                        cmd,
                        reply,
                        boot,
                        polls: Vec::new(),
                    });
                    s.invocations.len() - 1
                });
                Ok(json!({ "Command": { "CommandId": format!("c-{id}") } }))
            }
            "get-command-invocation" => {
                assert_eq!(args.len(), 4, "{args:?}");
                assert_eq!(
                    (args[0].as_str(), args[2].as_str(), args[3].as_str()),
                    ("--command-id", "--instance-id", ID)
                );
                let id: usize = args[1]
                    .strip_prefix("c-")
                    .and_then(|n| n.parse().ok())
                    .expect("A command ID");
                let (cmd, reply, polls) = self.with(|s| {
                    let invocation = &mut s.invocations[id];
                    invocation.polls.push(now);
                    s.calls[number].1 = Some(invocation.cmd);
                    (
                        invocation.cmd,
                        invocation.reply.clone(),
                        invocation.polls.len(),
                    )
                });
                if lost {
                    return Err(AwsError::SignIn);
                }
                // The first poll finds the command still running, and so does every poll of a
                // command that never ends.
                if polls == 1 || matches!(reply, Some(Reply::Hang)) {
                    return Ok(json!({ "Status": "InProgress", "StatusDetails": "InProgress" }));
                }
                // A command of a boot that has ended does not end.
                if self.with(|s| s.invocations[id].boot != s.boot) {
                    return Ok(json!({ "Status": "InProgress", "StatusDetails": "InProgress" }));
                }
                let success = |out: String| {
                    Ok(json!({
                        "Status": "Success", "StatusDetails": "Success", "ResponseCode": 0,
                        "StandardOutputContent": out, "StandardErrorContent": ""
                    }))
                };
                match reply {
                    Some(Reply::Out(out)) => success(out.to_string()),
                    Some(Reply::Result(code, line)) => {
                        success(format!("agentspace-result {code} {line}\r\n"))
                    }
                    Some(Reply::Part(part, code, line)) => {
                        assert_eq!(cmd, Cmd::Look);
                        let lines = (0..3).map(|i| match i == part {
                            true => format!("agentspace-result {code} {line}\r\n"),
                            false => self.run(Cmd::Check(i)),
                        });
                        success(lines.collect())
                    }
                    Some(Reply::Ended(status, details, out)) => Ok(json!({
                        "Status": status, "StatusDetails": details, "ResponseCode": -1,
                        "StandardOutputContent": out, "StandardErrorContent": ""
                    })),
                    // An install's effect is made at its answer; a restart's was at its send.
                    _ => success(self.run(cmd)),
                }
            }
            other => panic!("An unexpected operation: {other}"),
        }
    }
}

impl Clock for Host {
    fn now(&self) -> Duration {
        self.now.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + self.now.get()
    }
    fn sleep(&self, duration: Duration) {
        self.now.set(self.now.get() + duration);
        assert!(self.now.get() < secs(24 * 3600), "The run does not end");
    }
}

impl Say for Host {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, _: &str, _: Option<CallerLine>) {}
    fn warning(&self, person: &str) {
        self.with(|s| s.warnings.push(person.to_string()));
    }
    fn detail(&self, _: &str) {}
}

// ---- What is expected -----------------------------------------------------------------------

/// One pass of the three checks, which is one command.
const CHECKS: [&str; 1] = ["look"];
/// The work the run gives the set-up to do before a restart.
const BEFORE_RESTART: &str = "before the restart";

fn installing(part: usize) -> String {
    format!("note installing: {}: {}", PARTS[part], MISSING[part])
}

fn installed(part: usize) -> String {
    format!("note installed: {}: {}", PARTS[part], INSTALLED[part])
}

fn lines(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// The trace without the boot questions, which are as many as the wait takes.
fn without_boot(trace: Vec<String>) -> Vec<String> {
    trace.into_iter().filter(|line| line != "boot").collect()
}

/// The trace of an install of `parts`, each asking `restart`.
fn install_trace(parts: &[usize], restart: bool) -> Vec<String> {
    let mut want = lines(&CHECKS);
    for &i in parts {
        want.push(installing(i));
        want.push(format!("install {}", PARTS[i]));
        want.push(installed(i));
    }
    if restart {
        want.push(BEFORE_RESTART.to_string());
        want.extend(lines(&["mark", "note restarting", "restart", "patch"]));
        want.push("note restarted".to_string());
    }
    want.extend(lines(&CHECKS));
    want
}

fn part_failed(part: &str, rest: &str) -> String {
    format!("agentspace: The GPU setup of {ID} failed at its {part}: {rest}")
}

fn restart_failed(rest: &str) -> String {
    format!("agentspace: The GPU setup of {ID} failed at its restart: {rest}")
}

fn no_restart(host: &Host) {
    assert_eq!(host.count(Cmd::Mark), 0, "{:?}", host.trace());
    assert_eq!(host.count(Cmd::Restart), 0, "{:?}", host.trace());
}

// ---- The type's GPU -------------------------------------------------------------------------

// ---- The checks and the installs ------------------------------------------------------------

#[test]
fn with_every_part_there_nothing_is_installed_and_nothing_restarted() {
    for gpu in ["l4", "l40s"] {
        let host = Host::ready();
        assert_eq!(host.set_up(gpu), Ok(()));
        assert_eq!(host.trace(), lines(&CHECKS), "{gpu}");
        // The look is the one of the GPU asked for.
        assert_eq!(
            parameters(&host.sends()[0])["commands"],
            json!([format!("look {gpu}")])
        );
    }
}

#[test]
fn each_part_missing_alone_is_installed_alone_with_no_restart() {
    for (part, name) in PARTS.iter().enumerate() {
        let host = Host::missing(part, "0");
        assert_eq!(host.set_up("l4"), Ok(()));
        assert_eq!(host.trace(), install_trace(&[part], false), "{name}");
        no_restart(&host);
    }
}

#[test]
fn all_three_missing_are_installed_in_order_with_no_restart() {
    let host = Host::new([false; 3], ["0"; 3]);
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.trace(), install_trace(&[0, 1, 2], false));
    no_restart(&host);
    assert_eq!(host.count(Cmd::Boot), 0);
    assert_eq!(host.count(Cmd::Patch), 0);
}

#[test]
fn a_restart_asked_by_one_or_by_all_is_made_once_after_the_last_install() {
    let cases: [([&str; 3], &str); 5] = [
        (["3010", "0", "0"], "the first"),
        (["0", "3010", "0"], "the second"),
        (["0", "0", "3010"], "the last"),
        (["3010", "3010", "0"], "two"),
        (["3010", "3010", "3010"], "all"),
    ];
    for (exits, who) in cases {
        let host = Host::new([false; 3], exits);
        assert_eq!(host.set_up("l4"), Ok(()), "{who}");
        assert_eq!(
            without_boot(host.trace()),
            install_trace(&[0, 1, 2], true),
            "{who}"
        );
        assert_eq!(host.count(Cmd::Restart), 1, "{who}");
        assert_eq!(host.count(Cmd::Mark), 1, "{who}");
    }
    for (part, name) in PARTS.iter().enumerate() {
        let host = Host::missing(part, "3010");
        assert_eq!(host.set_up("l4"), Ok(()), "{name}");
        assert_eq!(without_boot(host.trace()), install_trace(&[part], true));
        assert_eq!(host.count(Cmd::Restart), 1);
    }
}

#[test]
fn a_check_with_an_exit_outside_the_contract_fails_at_once() {
    for (part, code) in [(0, "1"), (1, "3010"), (2, "none"), (0, "none"), (2, "2")] {
        let host = Host::new([false; 3], ["0"; 3]);
        host.next(
            Cmd::Look,
            &[Reply::Part(part, code, "It broke:  twice over.")],
        );
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            part_failed(
                PARTS[part],
                &format!("its check ended with {code}: It broke:  twice over.")
            )
        );
        assert_eq!(host.trace(), lines(&CHECKS), "{code}");
        assert_eq!(host.installs(), 0, "{code}");
        no_restart(&host);
    }
}

#[test]
fn an_install_with_an_exit_outside_the_contract_fails_and_no_later_part_is_installed() {
    for (part, code) in [(0, "1"), (1, "none"), (1, "10"), (2, "1")] {
        let mut exits = ["0"; 3];
        exits[part] = code;
        let host = Host::new([false; 3], exits);
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            part_failed(
                PARTS[part],
                &format!("its install ended with {code}: {}", INSTALLED[part])
            )
        );
        assert_eq!(host.installs(), part + 1, "{code}");
        // The checks were made once, and none again.
        assert_eq!(host.count(Cmd::Look), 1);
        no_restart(&host);
    }
    // An install that asked for a restart before the one that fails restarts nothing.
    let host = Host::new([false; 3], ["3010", "1", "0"]);
    assert!(host.set_up("l4").is_err());
    no_restart(&host);
    assert_eq!(host.installs(), 2);
}

// ---- The checks after the setup -------------------------------------------------------------

#[test]
fn a_part_that_still_fails_after_its_setup_is_named_at_the_five_minute_bound() {
    for (exit, restarts) in [("0", 0), ("3010", 1)] {
        let host = Host::new([true, false, false], ["0", exit, "0"]);
        host.with(|s| s.stuck = [false, true, true]);
        // A restart is asked by the answer alone, so the stuck host restarts too.
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            part_failed(
                "desktop",
                &format!("it still does not work after its setup: {}", MISSING[1])
            ),
            "{exit}"
        );
        assert_eq!(host.installs(), 2, "A second install: {exit}");
        assert_eq!(host.count(Cmd::Restart), restarts, "{exit}");
        // Each pass is one look and nothing else.
        assert!((0..3).all(|part| host.count(Cmd::Check(part)) == 0));
        let looks = host.sends_of(Cmd::Look);
        let passes = &looks[1..];
        assert!(passes.len() >= 3, "{exit}: {} passes", passes.len());
        for pair in passes.windows(2) {
            let gap = pair[1].at - pair[0].at;
            assert!(
                gap >= secs(3) && gap <= secs(5),
                "{exit}: {gap:?} between passes"
            );
        }
        let elapsed = host.now.get() - passes[0].at;
        assert!(
            elapsed >= secs(5 * 60) && elapsed <= secs(5 * 60 + 30),
            "{exit}: failed {elapsed:?} after the first pass"
        );
    }
}

#[test]
fn a_part_that_passes_only_on_a_later_pass_is_passed() {
    let host = Host::missing(1, "0");
    host.next(
        Cmd::Look,
        &[
            // The first check, then one pass for each way of not being ready.
            Reply::Part(1, "10", "Not there."),
            Reply::Part(1, "10", "Not yet."),
            Reply::Part(1, "1", "A bad exit."),
            Reply::Part(1, "none", "It did not start."),
            Reply::Part(1, "3010", "A restart, asked by a check."),
            Reply::Out(""),
            Reply::Out("something else\r\n"),
            Reply::Out(TWO_WORK),
            Reply::Ended("Failed", "Failed", THREE_WORK),
            Reply::Ended("TimedOut", "ExecutionTimedOut", ""),
            Reply::SendFails("An error occurred (ThrottlingException): slow down"),
            Reply::NoId,
        ],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.installs(), 1);
    no_restart(&host);
    assert_eq!(host.count(Cmd::Look), 13, "{:?}", host.trace());
}

/// Three lines of a look, each saying that its part works.
const THREE_WORK: &str =
    "agentspace-result 0 One.\r\nagentspace-result 0 Two.\r\nagentspace-result 0 Three.\r\n";
/// Such a look with a line short.
const TWO_WORK: &str = "agentspace-result 0 One.\r\nagentspace-result 0 Two.\r\n";

/// A look MUST give one result for each part. One that gives fewer, more or something else has answered
/// nothing of any part, so nothing is installed by it, and the message names the first part.
#[test]
fn a_look_that_is_not_one_result_for_each_part_is_no_answer_of_any() {
    for out in [
        "",
        "agentspace-result 10 Missing.\r\n",
        TWO_WORK,
        "agentspace-result 0 1.\r\nagentspace-result 0 2.\r\nagentspace-result 0 3.\r\nagentspace-result 0 4.\r\n",
        "agentspace-result 0 1.\r\nsomething else\r\nagentspace-result 0 3.\r\n",
        "agentspace-result 0 1.\r\nagentspace-result 10 2.\r\nagentspace-result what 3.\r\n",
        "something else\r\nagentspace-result 0 1.\r\nagentspace-result 0 2.\r\nagentspace-result 0 3.\r\n",
    ] {
        let host = Host::ready();
        host.next(Cmd::Look, &[Reply::Out(out)]);
        assert_eq!(
            host.set_up("l4").unwrap_err().message,
            part_failed(
                "driver",
                "its command got no answer (an unexpected answer)."
            ),
            "{out:?}"
        );
        assert_eq!(host.trace(), lines(&CHECKS), "{out:?}");
    }
    // Blank lines count for nothing, and a result with no words is one.
    let host = Host::ready();
    host.next(
        Cmd::Look,
        &[Reply::Out(
            "\r\nagentspace-result 0 1.\r\n\r\nagentspace-result 0 \r\nagentspace-result 0 3.\r\n",
        )],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.installs(), 0);
}

/// Of the parts that do not work in the last pass the first is named; a last pass with no answer names the
/// driver, with why there was none.
#[test]
fn a_last_pass_names_the_first_part_that_does_not_work_or_the_driver_when_it_had_no_answer() {
    let why_after = |reply: Reply| {
        let host = Host::missing(1, "0");
        host.next(Cmd::Look, &[Reply::Part(1, "10", "Not there.")]);
        host.always(Cmd::Look, reply);
        let message = host.set_up("l4").unwrap_err().message;
        assert_eq!(host.installs(), 1, "{message}");
        message
    };
    let still = |part: &str, line: &str| {
        part_failed(
            part,
            &format!("it still does not work after its setup: {line}"),
        )
    };
    assert_eq!(
        why_after(Reply::Out(
            "agentspace-result 0 1.\r\nagentspace-result 10 Two.\r\nagentspace-result 1 Three.\r\n"
        )),
        still("desktop", "Two.")
    );
    assert_eq!(
        why_after(Reply::Part(2, "10", "No viewer.")),
        still("viewer", "No viewer.")
    );
    assert_eq!(
        why_after(Reply::Ended("Failed", "Failed", THREE_WORK)),
        still("driver", "its command got no answer (Failed).")
    );
    assert_eq!(
        why_after(Reply::Out(TWO_WORK)),
        still(
            "driver",
            "its command got no answer (an unexpected answer)."
        )
    );
}

// ---- The restart ----------------------------------------------------------------------------

#[test]
fn the_old_boot_is_never_taken_for_the_new_one() {
    let host = Host::missing(0, "3010");
    host.with(|s| {
        s.down_after = Some(secs(600));
        s.down_for = Some(secs(100));
    });
    // Everything but `restarted` that the old boot can give while it goes down.
    host.next(
        Cmd::Boot,
        &[
            Reply::SendFails("An error occurred (InvalidInstanceId): not in a valid state"),
            Reply::NoId,
            Reply::Out(""),
            Reply::Out("something else\r\n"),
            Reply::Ended("Failed", "Failed", "restarted\r\n"),
            Reply::Ended("Cancelled", "Cancelled", ""),
            Reply::Hang,
        ],
    );
    assert_eq!(host.set_up("l4"), Ok(()), "{:?}", host.trace());
    assert_eq!(host.count(Cmd::Restart), 1);
    let restart_at = host.sends_of(Cmd::Restart)[0].at;
    let after: Vec<Sent> = host
        .sends()
        .into_iter()
        .filter(|s| s.at >= restart_at && !matches!(s.cmd, Cmd::Boot | Cmd::Restart))
        .collect();
    assert!(!after.is_empty());
    for sent in &after {
        assert_eq!(
            sent.boot,
            2,
            "{} was asked of the old boot",
            sent.cmd.shown()
        );
    }
    // The old boot was asked and answered for a while, and the questions are spaced.
    let asked = host.sends_of(Cmd::Boot);
    assert!(
        asked.iter().filter(|s| s.boot == 1).count() > 7,
        "{}",
        asked.len()
    );
    for pair in asked.windows(2) {
        assert!(pair[1].at - pair[0].at >= secs(5), "{pair:?}");
    }
}

/// The restart takes the end of what is running as the old boot goes down, so Run Command shows it
/// `InProgress` for good. Neither the restart's own end nor a question's may be waited for by its
/// execution time and five minutes, which would hide the new boot for that long.
#[test]
fn a_command_the_restart_swallows_costs_seconds_and_not_minutes() {
    let host = Host::missing(0, "3010");
    host.next(Cmd::Restart, &[Reply::Hang]);
    host.next(Cmd::Boot, &[Reply::Hang, Reply::Hang]);
    let set = host.set_up("l4");
    agentspace_run::forget_ready_instance();
    assert_eq!(set, Ok(()), "{:?}", host.trace());
    let asked = host.sends_of(Cmd::Restart)[0].at;
    let patch = host.sends_of(Cmd::Patch)[0].at;
    // The new boot is up 110 seconds after the restart was asked for.
    assert!(patch - asked <= secs(150), "{:?}", patch - asked);
}

#[test]
fn a_host_that_does_not_restart_is_told_apart_from_one_that_does_not_come_back() {
    // It never goes down, and answers `same-boot` to the end.
    let host = Host::missing(0, "3010");
    host.with(|s| s.down_after = None);
    let failure = host.set_up("l4").unwrap_err();
    assert_eq!(
        failure.message,
        restart_failed("the host did not restart within 15 minutes.")
    );
    let elapsed = host.since(Cmd::Restart);
    assert!(elapsed >= secs(900) && elapsed <= secs(930), "{elapsed:?}");
    assert_eq!(host.count(Cmd::Restart), 1);
    assert_eq!(host.count(Cmd::Patch), 0);
    assert_eq!(host.count(Cmd::Look), 1);

    // It answers `same-boot` for a while, goes down and stays down.
    for down_after in [secs(120), secs(0)] {
        let host = Host::missing(0, "3010");
        host.with(|s| {
            s.down_after = Some(down_after);
            s.down_for = None;
        });
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            restart_failed("the host did not come back within 15 minutes."),
            "{down_after:?}"
        );
        let elapsed = host.since(Cmd::Restart);
        assert!(
            elapsed >= secs(900) && elapsed <= secs(930),
            "{down_after:?}: {elapsed:?}"
        );
        assert_eq!(host.count(Cmd::Restart), 1);
        assert_eq!(host.count(Cmd::Patch), 0);
        assert_eq!(host.count(Cmd::Look), 1);
    }

    // It is down when first asked and comes back inside the bound.
    let host = Host::missing(0, "3010");
    host.with(|s| {
        s.down_after = Some(secs(0));
        s.down_for = Some(secs(800));
    });
    assert_eq!(host.set_up("l4"), Ok(()));
}

#[test]
fn a_mark_that_cannot_be_made_asks_for_no_restart() {
    for answer in ["", "same-boot\r\n", "not marked\r\n"] {
        let host = Host::missing(0, "3010");
        host.always(Cmd::Mark, Reply::Out(answer));
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            restart_failed("the restart could not be marked, so none was asked."),
            "{answer:?}"
        );
        assert_eq!(host.count(Cmd::Restart), 0, "{answer:?}");
        assert!(
            !host.trace().contains(&"note restarting".to_string()),
            "{answer:?}"
        );
    }
}

#[test]
fn the_restarts_own_result_is_not_judged() {
    for reply in [
        Reply::Ended("Failed", "Failed", ""),
        Reply::Ended("Cancelled", "Cancelled", ""),
        Reply::Out("anything\r\n"),
        Reply::Hang,
    ] {
        let host = Host::missing(0, "3010");
        host.next(Cmd::Restart, std::slice::from_ref(&reply));
        let set = host.set_up("l4");
        agentspace_run::forget_ready_instance();
        assert_eq!(set, Ok(()), "{reply:?}");
        assert_eq!(host.count(Cmd::Restart), 1, "{reply:?}");
    }
}

#[test]
fn the_ready_note_is_forgotten_at_the_restart_and_made_again_after_it() {
    agentspace_run::note_ready_instance(ID);
    let host = Host::missing(0, "3010");
    let set = host.set_up("l4");
    let after = agentspace_run::ready_instance();
    agentspace_run::forget_ready_instance();
    assert_eq!(set, Ok(()));
    assert_eq!(host.with(|s| s.noted_at_restart.clone()), vec![None]);
    assert_eq!(after.as_deref(), Some(ID));
}

/// The new boot's patch run can restart the host once more, since nobody has signed in by ssh yet. No part
/// is checked before the boot after that one is patched, and the step asks for no second restart of its own.
#[test]
fn a_second_restart_by_the_new_boots_patch_run_is_waited_out() {
    let host = Host::missing(0, "3010");
    host.with(|s| s.patch_restarts_after = Some(secs(60)));
    let set = host.set_up("l4");
    agentspace_run::forget_ready_instance();
    assert_eq!(set, Ok(()), "{:?}", host.trace());
    assert_eq!(host.count(Cmd::Restart), 1);
    let asked: Vec<u8> = host.sends_of(Cmd::Patch).iter().map(|s| s.boot).collect();
    assert_eq!((asked.first(), asked.last()), (Some(&2), Some(&3)));
    let boots: Vec<u8> = host.sends_of(Cmd::Look).iter().map(|s| s.boot).collect();
    assert_eq!(boots, [1, 3]);
}

#[test]
fn a_patch_run_of_the_new_boot_that_failed_is_a_warning_and_no_failure() {
    let host = Host::missing(0, "3010");
    host.with(|s| s.patch = "failed");
    let set = host.set_up("l4");
    agentspace_run::forget_ready_instance();
    assert_eq!(set, Ok(()));
    let outcomes: Vec<String> = host.with(|s| s.notes.iter().map(|n| n.0.clone()).collect());
    assert_eq!(
        outcomes,
        lines(&[
            "installing",
            "installed",
            "restarting",
            "warning",
            "restarted"
        ])
    );
    let reason = host.with(|s| s.notes[3].1.clone());
    // A person is told the same, in the step's own words. (plant gw01)
    let told = "The patch run after the GPU setup's restart failed; the setup goes on. See the host's patch log.";
    assert_eq!(reason.as_deref(), Some(told));
    let warnings = host.with(|s| s.warnings.clone());
    assert_eq!(warnings, [format!("agentspace: {told}")]);
    assert_eq!(host.count(Cmd::Look), 2);
}

// ---- One command ----------------------------------------------------------------------------

/// The `--parameters` of a send, as JSON.
fn parameters(sent: &Sent) -> Value {
    serde_json::from_str(sent.args.last().unwrap()).unwrap()
}

#[test]
fn each_send_has_its_arguments_its_time_limits_and_the_hosts_region() {
    let host = Host::missing(0, "3010");
    let set = host.set_up("l4");
    agentspace_run::forget_ready_instance();
    assert_eq!(set, Ok(()));
    let first = &host.sends()[0];
    assert_eq!(
        first.args[..first.args.len() - 1],
        [
            "--instance-ids",
            ID,
            "--document-name",
            DOCUMENT,
            "--comment",
            COMMENT,
            "--timeout-seconds",
            "300",
            "--parameters",
        ]
    );
    assert_eq!(
        parameters(first),
        json!({ "commands": ["look l4"], "executionTimeout": ["120"] })
    );
    for sent in host.sends() {
        let limit = match sent.cmd {
            Cmd::Look | Cmd::Check(_) => "120",
            Cmd::Install(_) => "1800",
            Cmd::Mark | Cmd::Restart | Cmd::Boot => "60",
            // The patch wait's own command, with its own comment and arguments. No ahead command is sent here.
            Cmd::Patch | Cmd::Ahead(_) => continue,
        };
        let shown = sent.cmd.shown();
        assert_eq!(sent.args.len(), 10, "{shown}: {:?}", sent.args);
        assert_eq!(sent.args[5], COMMENT, "{shown}");
        assert_eq!(sent.args[6..8], ["--timeout-seconds", "300"], "{shown}");
        let parameters = parameters(&sent);
        assert_eq!(parameters["executionTimeout"], json!([limit]), "{shown}");
        assert_eq!(parameters.as_object().unwrap().len(), 2, "{shown}");
    }
    let regions = host.with(|s| s.regions.clone());
    assert!(regions.iter().all(|r| r == REGION), "{regions:?}");
}

#[test]
fn a_command_that_never_ends_fails_after_its_time_and_five_minutes() {
    // A look with no answer says nothing of any part, and names the first.
    for (cmd, named, execution) in [(Cmd::Look, 0, 120), (Cmd::Install(1), 1, 1800)] {
        let host = Host::missing(1, "0");
        host.always(cmd, Reply::Hang);
        let message = host.set_up("l4").unwrap_err().message;
        let start = part_failed(PARTS[named], "its command got no answer (");
        assert!(message.starts_with(&start), "{message}");
        assert!(message.ends_with(")."), "{message}");
        assert_eq!(host.count(cmd), 1, "{message}");
        let elapsed = host.since(cmd);
        let limit = secs(execution + 300);
        assert!(
            elapsed >= limit && elapsed <= limit + secs(10),
            "{execution}: {elapsed:?}"
        );
        // A poll each second for 20 polls, then one every 5 seconds.
        let polls = host.with(|s| {
            let of_cmd = s.invocations.iter().find(|i| i.cmd == cmd).unwrap();
            of_cmd.polls.clone()
        });
        let gaps: Vec<u64> = polls.windows(2).map(|p| (p[1] - p[0]).as_secs()).collect();
        assert!(gaps[..19].iter().all(|&g| g == 1), "{:?}", &gaps[..19]);
        assert!(gaps[20..gaps.len() - 1].iter().all(|&g| g == 5));
        no_restart(&host);
    }
}

#[test]
fn a_status_that_is_not_success_fails_and_is_named() {
    for (cmd, status) in [
        (Cmd::Look, "TimedOut"),
        (Cmd::Install(0), "TimedOut"),
        (Cmd::Install(0), "Failed"),
        (Cmd::Look, "Cancelled"),
    ] {
        let host = Host::missing(0, "0");
        host.always(
            cmd,
            Reply::Ended(status, "Details", "agentspace-result 0 No.\r\n"),
        );
        assert_eq!(
            host.set_up("l4").unwrap_err().message,
            part_failed("driver", &format!("its command got no answer ({status}).")),
            "{}",
            cmd.shown()
        );
        assert_eq!(host.count(cmd), 1);
        assert!(host.installs() <= 1);
    }
}

#[test]
fn an_install_whose_send_named_no_command_is_never_sent_twice() {
    let host = Host::new([false; 3], ["0"; 3]);
    host.next(Cmd::Install(1), &[Reply::NoId]);
    let message = host.set_up("l4").unwrap_err().message;
    let start = part_failed("desktop", "its command got no answer (");
    assert!(message.starts_with(&start), "{message}");
    assert_eq!(host.count(Cmd::Install(1)), 1);
    assert_eq!(host.count(Cmd::Install(2)), 0);
}

#[test]
fn a_host_not_online_or_a_send_that_fails_is_tried_again_for_five_minutes() {
    // Once, and then it goes through.
    let host = Host::missing(0, "0");
    host.with(|s| s.offline_until = secs(30));
    host.next(
        Cmd::Install(0),
        &[Reply::SendFails("An error occurred (ThrottlingException)")],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.count(Cmd::Install(0)), 2);
    assert!(host.sends()[0].at >= secs(30));

    // Never.
    let host = Host::ready();
    host.with(|s| s.offline_until = secs(100_000));
    let message = host.set_up("l4").unwrap_err().message;
    let start = part_failed("driver", "its command got no answer (");
    assert!(message.starts_with(&start), "{message}");
    assert_eq!(host.sends().len(), 0);
    let elapsed = host.now.get();
    assert!(elapsed >= secs(300) && elapsed <= secs(310), "{elapsed:?}");

    let host = Host::ready();
    host.always(
        Cmd::Look,
        Reply::SendFails("An error occurred (ThrottlingException)"),
    );
    let message = host.set_up("l4").unwrap_err().message;
    assert!(message.starts_with(&start), "{message}");
    let sends = host.sends_of(Cmd::Look);
    assert!(sends.len() >= 60 && sends.len() <= 62, "{}", sends.len());
    for pair in sends.windows(2) {
        assert_eq!(pair[1].at - pair[0].at, secs(5));
    }
}

const DENIED: &str =
    "An error occurred (AccessDeniedException) when calling the SendCommand operation: no";

#[test]
fn a_refused_command_fails_at_once_wherever_it_comes_from() {
    let refused = || Reply::Ended("Failed", "AccessDenied", "");
    // The command, its attempt that is refused, and whether the install before asks a restart.
    let places = [
        (Cmd::Look, 1, "0"),
        (Cmd::Install(0), 1, "0"),
        (Cmd::Look, 2, "0"),
        (Cmd::Mark, 1, "3010"),
        (Cmd::Restart, 1, "3010"),
        (Cmd::Boot, 1, "3010"),
        (Cmd::Patch, 1, "3010"),
        (Cmd::Look, 2, "3010"),
    ];
    for (cmd, attempt, exit) in places {
        for reply in [refused(), Reply::SendFails(DENIED)] {
            let host = Host::missing(0, exit);
            let mut replies = Vec::new();
            for _ in 1..attempt {
                replies.push(Reply::Part(0, "10", "Missing."));
            }
            replies.push(reply.clone());
            host.next(cmd, &replies);
            let set = host.set_up("l4");
            agentspace_run::forget_ready_instance();
            let shown = format!("{} {attempt} {reply:?}", cmd.shown());
            let message = set.expect_err(&shown).message;
            assert!(
                agentspace_box::is_refused_check(&message),
                "{shown}: {message}"
            );
            assert_eq!(host.count(cmd), attempt, "{shown}");
            assert_eq!(host.sends().last().unwrap().cmd, cmd, "{shown}");
        }
    }
}

#[test]
fn a_lost_sign_in_fails_at_once_from_any_call() {
    let run = |sign_in_at: Option<usize>| {
        let host = Host::new([false; 3], ["3010", "0", "0"]);
        host.with(|s| s.sign_in_at = sign_in_at);
        let set = host.set_up("l4");
        agentspace_run::forget_ready_instance();
        (host, set)
    };
    let (whole, set) = run(None);
    assert_eq!(set, Ok(()));
    let calls = whole.with(|s| s.calls.clone());
    for (number, (operation, cmd)) in calls.iter().enumerate() {
        // The patch wait asks a failed poll again, as it always has.
        if operation == "get-command-invocation" && *cmd == Some(Cmd::Patch) {
            continue;
        }
        let (host, set) = run(Some(number));
        let shown = format!("call {number}, {operation} {cmd:?}");
        assert_eq!(set.expect_err(&shown).message, SIGN_IN_MESSAGE, "{shown}");
        assert_eq!(host.with(|s| s.calls.len()), number + 1, "{shown}");
    }
}

// ---- The quick start's driver check ---------------------------------------------------------

#[test]
fn the_driver_check_passes_at_once() {
    let host = Host::ready();
    assert_eq!(host.check_driver(), Ok(()));
    assert_eq!(host.trace(), lines(&["check driver"]));
}

/// What a host that serves another lease says, at `part`, with `line` after it.
fn held_message(part: &str, line: &str) -> String {
    format!(
        "agentspace: The GPU setup of {ID} failed at its {part}: the host is serving other leases, so nothing is installed on it and it is not restarted. Release them first. {line}"
    )
}

/// Nothing that changes the host was sent.
fn assert_only_checked(host: &Host) {
    for part in 0..3 {
        assert_eq!(host.count(Cmd::Install(part)), 0);
    }
    assert_eq!(host.count(Cmd::Mark) + host.count(Cmd::Restart), 0);
}

#[test]
fn a_held_host_whose_parts_all_work_is_set_up_with_nothing_installed() {
    let host = Host::ready();
    host.with(|s| s.held_from = Some(1));
    assert_eq!(host.stopped("l4"), Ok(()));
    assert_only_checked(&host);
    assert_eq!(host.trace(), lines(&CHECKS));
}

#[test]
fn a_held_host_whose_check_fails_is_neither_installed_on_nor_restarted() {
    for part in 0..3 {
        let host = Host::missing(part, "3010");
        host.with(|s| s.held_from = Some(1));
        let Err(Stop::Held(failure)) = host.stopped("l4") else {
            panic!("It did not stop for the other lease");
        };
        assert_eq!(failure.message, held_message(PARTS[part], MISSING[part]));
        assert_only_checked(&host);
        assert!(host.with(|s| s.notes.is_empty()));
    }
    // A check that broke has failed as well.
    let host = Host::ready();
    host.with(|s| s.held_from = Some(1));
    host.next(Cmd::Look, &[Reply::Part(1, "1", "It broke.")]);
    let stop = host.stopped("l4").unwrap_err();
    assert_eq!(
        stop.clone().failure().message,
        held_message("desktop", "It broke.")
    );
    assert!(matches!(stop, Stop::Held(_)));
    assert_only_checked(&host);
}

/// The leases are asked right before each install and before the restart, so one that became `ready`
/// since the check stops what is left.
#[test]
fn a_lease_that_becomes_ready_during_the_setup_stops_the_next_install_and_the_restart() {
    let host = Host::new([true, false, false], ["0", "3010", "0"]);
    host.with(|s| s.held_from = Some(2));
    assert!(matches!(host.stopped("l4"), Err(Stop::Held(_))));
    assert_eq!(host.count(Cmd::Install(1)), 1);
    assert_eq!(host.count(Cmd::Install(2)) + host.count(Cmd::Restart), 0);

    let host = Host::missing(1, "3010");
    host.with(|s| s.held_from = Some(2));
    let stop = host.stopped("l4").unwrap_err();
    assert!(matches!(stop, Stop::Held(_)));
    assert_eq!(
        stop.failure().message,
        format!(
            "agentspace: The GPU setup of {ID} failed at its restart: the host is serving other leases, so it is not restarted. Release them first. What was installed needs a restart."
        )
    );
    assert_eq!(host.count(Cmd::Install(1)), 1);
    assert_eq!(host.count(Cmd::Mark) + host.count(Cmd::Restart), 0);
}

/// A command with no answer says nothing of the part, so it is no reason to refuse a lease.
#[test]
fn a_command_with_no_answer_on_a_held_host_is_a_failure_a_later_run_can_put_right() {
    let host = Host::ready();
    host.with(|s| s.held_from = Some(1));
    host.next(Cmd::Look, &[Reply::Ended("Failed", "Failed", "")]);
    assert!(matches!(host.stopped("l4"), Err(Stop::Failed(_))));
}

/// One check whose end is lost takes a minute of the retried time and not all of it.
#[test]
fn a_check_whose_end_is_lost_leaves_time_for_another() {
    let host = Host::ready();
    host.next(Cmd::Check(0), &[Reply::Hang]);
    assert_eq!(host.check_driver(), Ok(()));
    assert_eq!(host.count(Cmd::Check(0)), 2);

    let host = Host::missing(0, "0");
    host.next(
        Cmd::Look,
        &[Reply::Part(0, "10", "No driver."), Reply::Hang],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.count(Cmd::Look), 3);
}

#[test]
fn the_driver_check_passes_later() {
    let host = Host::ready();
    host.with(|s| s.offline_until = secs(30));
    host.next(
        Cmd::Check(0),
        &[
            Reply::Result("10", "Not yet."),
            Reply::Result("none", "It did not start."),
            Reply::Ended("Failed", "Failed", ""),
        ],
    );
    assert_eq!(host.check_driver(), Ok(()));
    assert_eq!(host.count(Cmd::Check(0)), 4);
    assert_eq!(host.sends().len(), 4);
    for pair in host.sends().windows(2) {
        assert!(pair[1].at - pair[0].at >= secs(3), "{pair:?}");
    }
}

#[test]
fn the_driver_check_that_never_passes_fails_at_two_minutes_and_installs_nothing() {
    let host = Host::missing(0, "0");
    assert!(host.check_driver().is_err());
    assert_eq!(host.sends().len(), host.count(Cmd::Check(0)));
    assert!(host.sends().len() >= 3);
    let elapsed = host.since(Cmd::Check(0));
    assert!(elapsed >= secs(120) && elapsed <= secs(140), "{elapsed:?}");
    assert_eq!(host.with(|s| s.notes.len()), 0);

    let host = Host::ready();
    host.with(|s| s.offline_until = secs(100_000));
    assert!(host.check_driver().is_err());
    let elapsed = host.now.get();
    assert!(elapsed >= secs(120) && elapsed <= secs(140), "{elapsed:?}");
}

#[test]
fn the_driver_check_fails_at_once_on_a_refusal_or_a_lost_sign_in() {
    for reply in [
        Reply::Ended("Failed", "AccessDenied", ""),
        Reply::SendFails(DENIED),
    ] {
        let host = Host::ready();
        host.next(Cmd::Check(0), &[reply]);
        let message = host.check_driver().unwrap_err().message;
        assert!(agentspace_box::is_refused_check(&message), "{message}");
        assert_eq!(host.count(Cmd::Check(0)), 1);
    }
    for number in 0..3 {
        let host = Host::ready();
        host.with(|s| s.sign_in_at = Some(number));
        assert_eq!(host.check_driver().unwrap_err().message, SIGN_IN_MESSAGE);
        assert_eq!(host.with(|s| s.calls.len()), number + 1);
    }
}

#[test]
fn a_platform_with_no_gpu_setup_fails_both_with_no_call() {
    let host = Host::ready();
    let on = On {
        platform: &agentspace_platforms::LINUX_ARM64,
        ..host.on("l4")
    };
    let note = |_: &str, _: Option<&str>| {};
    assert!(set_up(&on, &note, &|| Ok(false), None, &|| Ok(())).is_err());
    assert_eq!(start_ahead(&on, &note, true), None);
    assert!(check_driver(&on).is_err());
    assert!(check_viewer(&on, &|_| None).is_err());
    assert_eq!(host.with(|s| s.calls.len()), 0);
}

// ---- The viewer alone, after the host's Tailscale was set up ------------------------------------

/// DCV can be stopped by a join and come back a moment later.
#[test]
fn the_viewer_check_asks_of_the_viewer_alone_and_passes_later() {
    let host = Host::missing(0, "0");
    host.next(
        Cmd::Check(2),
        &[Reply::Result("10", "Not yet."), Reply::Hang],
    );
    assert_eq!(check_viewer(&host.on("l40s"), &|_| None), Ok(()));
    assert_eq!(host.count(Cmd::Check(2)), 3);
    assert_eq!(host.sends().len(), 3, "Nothing else is asked or installed");
}

#[test]
fn a_viewer_that_stays_broken_fails_at_five_minutes_and_says_after_what() {
    let host = Host::missing(2, "0");
    let message = check_viewer(&host.on("l4"), &|_| None).unwrap_err().message;
    assert_eq!(
        message,
        format!(
            "agentspace: The GPU setup of {ID} failed at its viewer: it still does not work after Tailscale was set up: {}",
            MISSING[2]
        )
    );
    // The stand-in answers on the second poll, one second after each send. The last
    // check starts at the real deadline, even though conformance can stop after five.
    let checks = host.sends_of(Cmd::Check(2));
    assert_eq!(host.sends().len(), checks.len());
    assert!(checks.len() >= 5);
    assert_eq!(crate::gpu::RECHECK_LIMIT, secs(300));
    assert_eq!(checks.last().unwrap().at - checks[0].at, secs(300));
    assert_eq!(host.since(Cmd::Check(2)), secs(301));
}

#[test]
fn a_short_viewer_check_needs_both_test_settings_and_a_debug_build() {
    for (flag, stand_in) in [(true, true), (true, false), (false, true)] {
        let host = Host::missing(2, "0");
        let env = |key: &str| match key {
            "AGENTSPACE_VIEWER_TEST_FIVE" if flag => Some("1".into()),
            "AGENTSPACE_AWS_CMD" if stand_in => Some("stand-in".into()),
            _ => None,
        };
        assert!(check_viewer(&host.on("l4"), &env).is_err());
        if cfg!(debug_assertions) && flag && stand_in {
            assert_eq!(host.count(Cmd::Check(2)), 5);
        } else {
            assert_eq!(host.since(Cmd::Check(2)), secs(301));
        }
    }
}

// ---- The ahead command (D244 B5; #0650) ---------------------------------------------------------

/// One send, of the text for what is asked, with its own comment and times, and no question of its end.
#[test]
fn the_ahead_command_is_sent_once_and_not_waited_for() {
    for (installs, does) in [(false, "Fetching"), (true, "Fetching and installing")] {
        let host = Host::new([false; 3], ["0"; 3]);
        assert!(host.start_ahead(installs).is_some());
        assert_eq!(
            host.trace(),
            ["ahead".to_string(), format!("note ahead: {does}")]
        );
        let sent = &host.sends()[0];
        assert_eq!(sent.cmd, Cmd::Ahead(installs));
        let after = |flag: &str| {
            let at = sent.args.iter().position(|a| a == flag).unwrap();
            sent.args[at + 1].clone()
        };
        assert_eq!(after("--comment"), AHEAD_COMMENT);
        // Delivered within 30 seconds or never.
        assert_eq!(after("--timeout-seconds"), "30");
        let parameters: Value = serde_json::from_str(&after("--parameters")).unwrap();
        assert_eq!(parameters["executionTimeout"], json!(["3600"]));
        assert_eq!(host.now.get(), Duration::ZERO);
        let calls = host.with(|s| s.calls.clone());
        let asked: Vec<&str> = calls
            .iter()
            .map(|(operation, _)| operation.as_str())
            .collect();
        assert_eq!(asked, ["describe-instance-information", "send-command"]);
    }
}

/// It is tried again only while AWS surely did not take it, and for 30 seconds.
#[test]
fn the_ahead_command_is_sent_again_only_when_aws_did_not_take_it() {
    const THROTTLED: &str = "An error occurred (ThrottlingException) when calling SendCommand";
    let host = Host::ready();
    host.next(Cmd::Ahead(true), &[Reply::SendFails(THROTTLED)]);
    assert!(host.start_ahead(true).is_some());
    assert_eq!(host.count(Cmd::Ahead(true)), 2);
    assert_eq!(host.now.get(), secs(5));

    let host = Host::ready();
    host.with(|s| s.offline_until = secs(12));
    assert!(host.start_ahead(true).is_some());
    assert_eq!(host.now.get(), secs(15));

    let host = Host::ready();
    host.always(Cmd::Ahead(true), Reply::SendFails(THROTTLED));
    assert_eq!(host.start_ahead(true), None);
    assert_eq!(host.count(Cmd::Ahead(true)), 7);
    assert_eq!(host.now.get(), secs(30));
}

/// One that AWS may have taken is not sent again. When it installs, its installs may run, so the driver's
/// install, which waits for them on the host, is sent though every check passes; and its end, which it has no
/// ID for, is never asked for.
#[test]
fn an_ahead_command_that_aws_may_have_taken_counts_as_one_that_has_not_ended() {
    for reply in [
        Reply::NoId,
        Reply::SendFails("Read timeout on endpoint URL"),
    ] {
        for installs in [true, false] {
            let host = Host::ready();
            host.next(Cmd::Ahead(installs), std::slice::from_ref(&reply));
            let ahead = host.start_ahead(installs);
            assert_eq!(ahead.is_some(), installs, "{reply:?}");
            assert_eq!(host.count(Cmd::Ahead(installs)), 1, "{reply:?}");
            let notes = host.with(|s| s.notes.clone());
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert_eq!(notes[0].0, "warning");
            let why = notes[0].1.as_deref().unwrap();
            assert!(
                why.starts_with("Whether AWS took the ahead command is not known: "),
                "{why}"
            );
            assert_eq!(host.stopped_after("l4", ahead.as_ref()), Ok(()));
            assert_eq!(host.count(Cmd::Install(0)), usize::from(installs));
            assert_eq!(host.installs(), usize::from(installs), "{reply:?}");
            assert_eq!(ahead_asks(&host), 0, "{reply:?}");
            let sent: Vec<Cmd> = host.sends()[1..].iter().map(|sent| sent.cmd).collect();
            let want = [Cmd::Install(0), Cmd::Look];
            assert_eq!(sent, want[usize::from(!installs)..], "{reply:?}");
        }
    }
}

/// Every failure is one warning and nothing else, the lost sign-in and a refusal among them.
#[test]
fn a_failed_ahead_command_is_one_warning() {
    let failing = |change: &dyn Fn(&Host)| {
        let host = Host::ready();
        change(&host);
        assert_eq!(host.start_ahead(false), None);
        let notes = host.with(|s| s.notes.clone());
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(notes[0].0, "warning");
        let why = notes[0].1.clone().unwrap();
        assert!(
            why.starts_with(
                "The ahead command was not sent, so the GPU setup fetches and installs by itself: "
            ),
            "{why}"
        );
        assert!(
            !why.contains('\n') && !why.contains("agentspace: "),
            "{why}"
        );
        why
    };
    for n in 0..2 {
        failing(&|host| host.with(|s| s.sign_in_at = Some(n)));
    }
    let why = failing(&|host| host.next(Cmd::Ahead(false), &[Reply::SendFails(DENIED)]));
    assert!(why.contains("could not be sent"), "{why}");
    let why = failing(&|host| host.with(|s| s.offline_until = secs(1000)));
    assert!(
        why.ends_with("Session Manager does not reach the host"),
        "{why}"
    );
}

/// `host` after an ahead command that has been polled as often as makes it ended, when it ends.
fn after_ahead(host: &Host, installs: bool) -> Result<(), Stop> {
    let ahead = host.start_ahead(installs).unwrap();
    // The model's first poll finds every command running.
    host.with(|s| s.invocations[0].polls.push(Duration::ZERO));
    host.with(|s| s.trace.clear());
    host.stopped_after("l4", Some(&ahead))
}

/// How often the ahead command's end was asked for.
fn ahead_asks(host: &Host) -> usize {
    host.with(|s| {
        s.calls
            .iter()
            .filter(|(operation, cmd)| {
                operation == "get-command-invocation" && matches!(cmd, Some(Cmd::Ahead(_)))
            })
            .count()
    })
}

#[test]
fn an_ahead_command_that_ended_is_noted_and_changes_nothing_else() {
    for installs in [false, true] {
        for (there, due) in [([true; 3], vec![]), ([true, false, true], vec![1])] {
            let host = Host::new(there, ["0"; 3]);
            assert_eq!(after_ahead(&host, installs), Ok(()));
            let mut want = vec![format!("note ahead: {AHEAD_SAYS}")];
            if due.is_empty() {
                want.extend(lines(&CHECKS));
            } else {
                want.extend(install_trace(&due, false));
            }
            assert_eq!(host.trace(), want);
            assert_eq!(ahead_asks(&host), 1);
        }
    }
}

/// Only the result 0 says that nothing of the ahead command runs any more. Any other is noted, and not asked for
/// again, and the driver's install, which waits on the host for what may still run there, is sent before any check
/// and though every part works. One that only fetches has nothing to wait for.
#[test]
fn an_ahead_command_that_gave_another_result_than_0_has_the_driver_installed_first() {
    for code in ["1", "none", "3010"] {
        let refused = || {
            let host = Host::ready();
            let reply = Reply::Result(code, "Another install is running.");
            host.next(Cmd::Ahead(true), std::slice::from_ref(&reply));
            host.next(Cmd::Ahead(false), std::slice::from_ref(&reply));
            host
        };
        let host = refused();
        assert_eq!(after_ahead(&host, true), Ok(()));
        assert_eq!(
            host.trace(),
            [
                "note ahead: Another install is running.",
                &format!("note installing: driver: {AHEAD_UNENDED}"),
                "install driver",
                &installed(0),
                "look"
            ],
            "{code}"
        );
        assert_eq!(ahead_asks(&host), 1, "{code}");

        let host = refused();
        assert_eq!(after_ahead(&host, false), Ok(()));
        assert_eq!(
            host.trace(),
            ["note ahead: Another install is running.", "look"],
            "{code}"
        );
    }
}

/// While one that installs may still run, the driver's install, which waits for it on the host, is sent
/// before the parts are checked and though every one works, and that is the one install more. Nothing is checked
/// again after it when the look finds all three working.
#[test]
fn an_ahead_command_that_may_still_install_has_the_driver_installed() {
    let unended = [
        Reply::Hang,
        Reply::Out("something else\r\n"),
        Reply::Ended("TimedOut", "ExecutionTimedOut", ""),
        Reply::Ended("Failed", "Failed", "agentspace-result 0 fetched\r\n"),
        Reply::Ended("Failed", "AccessDenied", ""),
        Reply::Ended("Cancelling", "Cancelling", ""),
    ];
    for reply in unended {
        let host = Host::ready();
        host.next(Cmd::Ahead(true), std::slice::from_ref(&reply));
        assert_eq!(after_ahead(&host, true), Ok(()), "{reply:?}");
        assert_eq!(host.count(Cmd::Install(0)), 1, "{reply:?}");
        assert_eq!(host.installs(), 1, "{reply:?}");
        assert_eq!(ahead_asks(&host), 2, "{reply:?}");
        no_restart(&host);
        let trace: Vec<String> = host
            .trace()
            .into_iter()
            .filter(|line| !line.starts_with("note ahead"))
            .collect();
        assert_eq!(
            trace,
            [
                &format!("note installing: driver: {AHEAD_UNENDED}"),
                "install driver",
                &installed(0),
                "look"
            ],
            "{reply:?}"
        );

        // One that only fetches changes nothing on the host that the restart could cut off.
        let host = Host::ready();
        host.next(Cmd::Ahead(false), std::slice::from_ref(&reply));
        assert_eq!(after_ahead(&host, false), Ok(()), "{reply:?}");
        assert_eq!(host.installs(), 0, "{reply:?}");
    }
}

/// The question of its end that AWS does not answer is no failure, the lost sign-in's either; the next call
/// meets that by itself.
#[test]
fn a_question_of_the_ahead_commands_end_is_never_a_failure() {
    let host = Host::ready();
    let ahead = host.start_ahead(true).unwrap();
    let next = host.with(|s| s.calls.len());
    host.with(|s| s.sign_in_at = Some(next));
    assert_eq!(host.stopped_after("l4", Some(&ahead)), Ok(()));
    assert_eq!(host.count(Cmd::Install(0)), 1);
}

/// No check is sent before the driver's first install has answered. A look that still says that the driver does not
/// work, as while a restart is due, has it installed no second time; the restart that it asked for is made, once,
/// and whatever the others ask.
#[test]
fn a_driver_installed_before_the_look_is_not_installed_again() {
    for (there, exits, others) in [
        ([false, true, true], ["3010", "0", "0"], vec![]),
        ([true; 3], ["3010", "0", "0"], vec![]),
        ([false; 3], ["3010", "3010", "0"], vec![1, 2]),
        ([false; 3], ["0", "3010", "0"], vec![1, 2]),
    ] {
        let host = Host::new(there, exits);
        host.next(Cmd::Ahead(true), &[Reply::Hang]);
        let set = after_ahead(&host, true);
        agentspace_run::forget_ready_instance();
        assert_eq!(set, Ok(()), "{exits:?}");
        let mut want = vec![
            format!("note installing: driver: {AHEAD_UNENDED}"),
            "install driver".to_string(),
            installed(0),
        ];
        want.extend(install_trace(&others, true));
        assert_eq!(without_boot(host.trace()), want, "{exits:?}");
        // The first poll of the install came before the look was sent, and so did its last.
        let install_ended = host.with(|s| {
            let of_driver = |i: &&Invocation| i.cmd == Cmd::Install(0);
            let polls = &s.invocations.iter().find(of_driver).unwrap().polls;
            *polls.last().unwrap()
        });
        assert!(host.sends_of(Cmd::Look)[0].at >= install_ended);
        assert_eq!(host.count(Cmd::Install(0)), 1, "{exits:?}");
        assert_eq!(host.count(Cmd::Restart), 1, "{exits:?}");
    }

    // With no restart asked for, a driver that still does not work is looked at again to the bound, and named.
    let host = Host::missing(0, "0");
    host.with(|s| s.stuck[0] = true);
    host.next(Cmd::Ahead(true), &[Reply::Hang]);
    assert_eq!(
        after_ahead(&host, true).unwrap_err().failure().message,
        part_failed(
            "driver",
            &format!("it still does not work after its setup: {}", MISSING[0])
        )
    );
    assert_eq!(host.installs(), 1);
    assert!(host.count(Cmd::Look) > 2);
    no_restart(&host);
}

/// The leases are read right before the driver's first install too, and one that fails ends the step there.
#[test]
fn a_driver_is_installed_before_the_look_only_on_a_host_that_no_lease_holds() {
    let host = Host::ready();
    host.with(|s| s.held_from = Some(1));
    host.next(Cmd::Ahead(true), &[Reply::Hang]);
    let Err(Stop::Held(failure)) = after_ahead(&host, true) else {
        panic!("The host is held");
    };
    assert_eq!(failure.message, held_message("driver", AHEAD_UNENDED));
    assert!(host.trace().is_empty(), "{:?}", host.trace());
    assert_eq!(host.with(|s| s.held_asked), 1);

    let host = Host::new([true; 3], ["1", "0", "0"]);
    host.next(Cmd::Ahead(true), &[Reply::Hang]);
    assert_eq!(
        after_ahead(&host, true).unwrap_err().failure().message,
        part_failed(
            "driver",
            &format!("its install ended with 1: {}", INSTALLED[0])
        )
    );
    assert_eq!(host.count(Cmd::Look), 0);
}

/// It is asked once more after the driver's install, before the parts are checked, and its end is noted then, in
/// words of the run's own when it gave none. One that only fetches is asked once more after the installs.
#[test]
fn an_ahead_command_that_ends_during_the_installs_is_noted_after_them() {
    let host = Host::new([true, false, true], ["0", "3010", "0"]);
    let ahead = host.start_ahead(true).unwrap();
    host.with(|s| s.trace.clear());
    assert_eq!(host.stopped_after("l4", Some(&ahead)), Ok(()));
    let trace = without_boot(host.trace());
    let at = |line: &str| {
        trace
            .iter()
            .position(|l| l == line)
            .unwrap_or_else(|| panic!("{line}: {trace:?}"))
    };
    let noted = at(&format!("note ahead: {AHEAD_SAYS}"));
    assert!(at("install driver") < noted && noted < at("look"));
    assert!(at("look") < at("install desktop") && at("install desktop") < at(BEFORE_RESTART));
    assert!(at(BEFORE_RESTART) < at("mark"));
    assert_eq!(host.count(Cmd::Restart), 1);
    assert_eq!(ahead_asks(&host), 2);

    let host = Host::missing(1, "0");
    let ahead = host.start_ahead(false).unwrap();
    host.with(|s| s.trace.clear());
    assert_eq!(host.stopped_after("l4", Some(&ahead)), Ok(()));
    let mut want = install_trace(&[1], false);
    want.insert(want.len() - 1, format!("note ahead: {AHEAD_SAYS}"));
    assert_eq!(host.trace(), want);

    let host = Host::ready();
    host.next(
        Cmd::Ahead(true),
        &[Reply::Ended("TimedOut", "ExecutionTimedOut", "")],
    );
    assert_eq!(after_ahead(&host, true), Ok(()));
    let aheads: Vec<String> = host
        .trace()
        .into_iter()
        .filter(|line| line.starts_with("note ahead"))
        .collect();
    assert_eq!(aheads, ["note ahead: It gave no result (TimedOut)."]);
}

/// The driver's first install that fails ends the step, with the ahead command's words noted before that.
#[test]
fn the_ahead_commands_words_are_noted_though_the_drivers_first_install_fails() {
    let host = Host::new([true; 3], ["1", "0", "0"]);
    let ahead = host.start_ahead(true).unwrap();
    host.with(|s| s.trace.clear());
    assert_eq!(
        host.stopped_after("l4", Some(&ahead))
            .unwrap_err()
            .failure()
            .message,
        part_failed(
            "driver",
            &format!("its install ended with 1: {}", INSTALLED[0])
        )
    );
    assert_eq!(
        host.trace(),
        [
            format!("note installing: driver: {AHEAD_UNENDED}"),
            "install driver".to_string(),
            format!("note ahead: {AHEAD_SAYS}"),
        ]
    );
    no_restart(&host);
}

/// A driver that was installed before the look is passed over there only when its check says that it does not
/// work. A check that did not start, or ended with a code of its own, fails the step at once.
#[test]
fn a_look_at_an_installed_driver_that_gives_another_code_fails_at_once() {
    let looks = [
        (
            "none",
            "agentspace-result none It did not start.\r\nagentspace-result 0 a\r\nagentspace-result 0 b\r\n",
        ),
        (
            "1",
            "agentspace-result 1 It did not start.\r\nagentspace-result 0 a\r\nagentspace-result 0 b\r\n",
        ),
    ];
    for (code, look) in looks {
        let host = Host::ready();
        host.next(Cmd::Ahead(true), &[Reply::Hang]);
        host.next(Cmd::Look, &[Reply::Out(look)]);
        assert_eq!(
            after_ahead(&host, true).unwrap_err().failure().message,
            part_failed(
                "driver",
                &format!("its check ended with {code}: It did not start.")
            )
        );
        assert_eq!(host.count(Cmd::Look), 1, "{code}");
        no_restart(&host);
    }
}

// ---- The work before the restart ----------------------------------------------------------------

/// It is done once and only when a restart is due, and the leases are read after it.
#[test]
fn the_work_before_the_restart_is_done_once_and_the_leases_are_read_after_it() {
    let host = Host::missing(1, "0");
    assert_eq!(host.set_up("l4"), Ok(()));
    assert!(!host.trace().contains(&BEFORE_RESTART.to_string()));

    let host = Host::new([false; 3], ["3010"; 3]);
    assert_eq!(host.set_up("l4"), Ok(()));
    let done = host.trace().iter().filter(|l| *l == BEFORE_RESTART).count();
    assert_eq!(done, 1);

    // The question of the leases right before the install is the first, and the restart's the second.
    let host = Host::missing(1, "3010");
    host.with(|s| s.held_from = Some(2));
    assert!(matches!(host.stopped("l4"), Err(Stop::Held(_))));
    assert_eq!(host.trace().last().unwrap(), BEFORE_RESTART);
    no_restart(&host);
}

#[test]
fn a_failure_before_the_restart_ends_the_step_with_no_restart() {
    let host = Host::missing(1, "3010");
    host.with(|s| s.before_restart_fails = true);
    assert_eq!(host.stopped("l4"), Err(Stop::Failed(unused())));
    no_restart(&host);
}
