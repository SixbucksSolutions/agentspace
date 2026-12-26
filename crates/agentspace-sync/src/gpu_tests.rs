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
    Aws, AwsError, Bootstrap, Call, CallerFailure, CallerLine, Failure, GpuPart, GpuSetup,
    HostPlatform, Mode, Output, PatchMessages, SIGN_IN_MESSAGE, Say, SyncPlan,
};
use serde_json::{Value, json};

use crate::gpu::{On, Stop, check_driver, check_viewer, set_up};

const ID: &str = "i-0123456789abcdef0";
const REGION: &str = "eu-west-3";
const ALIAS: &str = "agentspace-host.made-up.windows-amd64";
const DOCUMENT: &str = "Made-Up-Document";
const COMMENT: &str = "agentspace provision: gpu";
const PATCH_QUESTION: &str = "ask the patch run";
const MARK: &str = "make the boot mark";
const RESTART: &str = "ask for a restart";
const BOOT: &str = "ask which boot";
const PARTS: [&str; 3] = ["driver", "desktop", "viewer"];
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
    fn bootstrap(&self) -> Result<Bootstrap, Failure> {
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
            mark_command: MARK.to_string(),
            restart_command: RESTART.to_string(),
            boot_command: BOOT.to_string(),
        })
    }
}

// ---- The host -------------------------------------------------------------------------------

/// Which command of the platform's a Run Command carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cmd {
    Check(usize),
    Install(usize),
    Mark,
    Restart,
    Boot,
    Patch,
}

impl Cmd {
    fn of(command: &str) -> Cmd {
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
            Cmd::Check(i) => format!("check {}", PARTS[i]),
            Cmd::Install(i) => format!("install {}", PARTS[i]),
            Cmd::Mark => "mark".to_string(),
            Cmd::Restart => "restart".to_string(),
            Cmd::Boot => "boot".to_string(),
            Cmd::Patch => "patch".to_string(),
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
    /// The instance `agentspace-run` held noted as each restart was asked.
    noted_at_restart: Vec<Option<String>>,
    /// The question of the leases, counted from 1, from which another lease holds the host.
    held_from: Option<usize>,
    held_asked: usize,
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
                noted_at_restart: Vec::new(),
                held_from: None,
                held_asked: 0,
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
        self.with(|s| match cmd {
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
        })
    }

    /// The set-up's result, with the noted lines kept.
    fn set_up(&self, gpu: &str) -> Result<(), Failure> {
        self.stopped(gpu).map_err(Stop::failure)
    }

    /// The set-up's result as the run reads it.
    fn stopped(&self, gpu: &str) -> Result<(), Stop> {
        let note = |outcome: &str, reason: Option<&str>| {
            self.with(|s| {
                s.notes
                    .push((outcome.to_string(), reason.map(str::to_string)));
                s.trace.push(match reason {
                    Some(reason) => format!("note {outcome}: {reason}"),
                    None => format!("note {outcome}"),
                });
            });
        };
        let held = || {
            Ok(self.with(|s| {
                s.held_asked += 1;
                s.held_from.is_some_and(|from| s.held_asked >= from)
            }))
        };
        set_up(&self.on(gpu), &note, &held)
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
    fn warning(&self, _: &str) {}
    fn detail(&self, _: &str) {}
}

// ---- What is expected -----------------------------------------------------------------------

const CHECKS: [&str; 3] = ["check driver", "check desktop", "check viewer"];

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
        // Each check is the one of the GPU asked for.
        for (i, sent) in host.sends().iter().enumerate() {
            let parameters = sent.args.last().unwrap();
            let want = format!("check {} {gpu}", PARTS[i]);
            assert!(parameters.contains(&want), "{gpu}: {parameters}");
        }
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
            Cmd::Check(part),
            &[Reply::Result(code, "It broke:  twice over.")],
        );
        let failure = host.set_up("l4").unwrap_err();
        assert_eq!(
            failure.message,
            part_failed(
                PARTS[part],
                &format!("its check ended with {code}: It broke:  twice over.")
            )
        );
        assert_eq!(host.trace(), lines(&CHECKS[..=part]), "{code}");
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
        assert_eq!(host.count(Cmd::Check(0)), 1);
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
        // All three are asked in each pass, so a pass is never cut at the first that fails.
        let driver = host.sends_of(Cmd::Check(0));
        let viewer = host.sends_of(Cmd::Check(2));
        assert_eq!(driver.len(), viewer.len(), "{exit}");
        let passes = &driver[1..];
        assert!(passes.len() >= 3, "{exit}: {} passes", passes.len());
        for pair in passes.windows(2) {
            let gap = pair[1].at - pair[0].at;
            assert!(
                gap >= secs(10) && gap <= secs(20),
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
        Cmd::Check(1),
        &[
            // The first check, then one pass for each way of not being ready.
            Reply::Result("10", "Not there."),
            Reply::Result("10", "Not yet."),
            Reply::Result("1", "A bad exit."),
            Reply::Result("none", "It did not start."),
            Reply::Result("3010", "A restart, asked by a check."),
            Reply::Out(""),
            Reply::Out("something else\r\n"),
            Reply::Ended("Failed", "Failed", "agentspace-result 0 No.\r\n"),
            Reply::Ended("TimedOut", "ExecutionTimedOut", ""),
            Reply::SendFails("An error occurred (ThrottlingException): slow down"),
            Reply::NoId,
        ],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.installs(), 1);
    no_restart(&host);
    assert_eq!(host.count(Cmd::Check(1)), 12, "{:?}", host.trace());
    assert_eq!(host.count(Cmd::Check(0)), 12);
    assert_eq!(host.count(Cmd::Check(2)), 12);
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
    assert_eq!(host.count(Cmd::Check(0)), 1);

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
        assert_eq!(host.count(Cmd::Check(0)), 1);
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
    for part in 0..3 {
        let boots: Vec<u8> = host
            .sends_of(Cmd::Check(part))
            .iter()
            .map(|s| s.boot)
            .collect();
        assert_eq!(boots, [1, 3], "{part}");
    }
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
    assert!(reason.is_some_and(|r| !r.is_empty()));
    assert_eq!(host.count(Cmd::Check(0)), 2);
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
        json!({ "commands": ["check driver l4"], "executionTimeout": ["120"] })
    );
    for sent in host.sends() {
        let limit = match sent.cmd {
            Cmd::Check(_) => "120",
            Cmd::Install(_) => "1800",
            Cmd::Mark | Cmd::Restart | Cmd::Boot => "60",
            // The patch wait's own command, with its own comment and arguments.
            Cmd::Patch => continue,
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
    for (cmd, part, execution) in [(Cmd::Check(1), 1, 120), (Cmd::Install(1), 1, 1800)] {
        let host = Host::missing(part, "0");
        host.always(cmd, Reply::Hang);
        let message = host.set_up("l4").unwrap_err().message;
        let start = part_failed(PARTS[part], "its command got no answer (");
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
        (Cmd::Check(0), "TimedOut"),
        (Cmd::Install(0), "TimedOut"),
        (Cmd::Install(0), "Failed"),
        (Cmd::Check(0), "Cancelled"),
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
        Cmd::Check(0),
        Reply::SendFails("An error occurred (ThrottlingException)"),
    );
    let message = host.set_up("l4").unwrap_err().message;
    assert!(message.starts_with(&start), "{message}");
    let sends = host.sends_of(Cmd::Check(0));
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
        (Cmd::Check(0), 1, "0"),
        (Cmd::Check(2), 1, "0"),
        (Cmd::Install(0), 1, "0"),
        (Cmd::Check(0), 2, "0"),
        (Cmd::Mark, 1, "3010"),
        (Cmd::Restart, 1, "3010"),
        (Cmd::Boot, 1, "3010"),
        (Cmd::Patch, 1, "3010"),
        (Cmd::Check(1), 2, "3010"),
    ];
    for (cmd, attempt, exit) in places {
        for reply in [refused(), Reply::SendFails(DENIED)] {
            let host = Host::missing(0, exit);
            let mut replies = Vec::new();
            for _ in 1..attempt {
                replies.push(Reply::Result("10", "Missing."));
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
    assert_eq!(host.sends().len(), 3);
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
    host.next(Cmd::Check(1), &[Reply::Result("1", "It broke.")]);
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
    host.next(Cmd::Check(0), &[Reply::Ended("Failed", "Failed", "")]);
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
        Cmd::Check(0),
        &[Reply::Result("10", "No driver."), Reply::Hang],
    );
    assert_eq!(host.set_up("l4"), Ok(()));
    assert_eq!(host.count(Cmd::Check(0)), 3);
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
        assert!(pair[1].at - pair[0].at >= secs(10), "{pair:?}");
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
    assert!(set_up(&on, &note, &|| Ok(false)).is_err());
    assert!(check_driver(&on).is_err());
    assert!(check_viewer(&on).is_err());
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
    assert_eq!(check_viewer(&host.on("l40s")), Ok(()));
    assert_eq!(host.count(Cmd::Check(2)), 3);
    assert_eq!(host.sends().len(), 3, "Nothing else is asked or installed");
}

#[test]
fn a_viewer_that_stays_broken_fails_at_five_minutes_and_says_after_what() {
    let host = Host::missing(2, "0");
    let message = check_viewer(&host.on("l4")).unwrap_err().message;
    assert_eq!(
        message,
        format!(
            "agentspace: The GPU setup of {ID} failed at its viewer: it still does not work after Tailscale was set up: {}",
            MISSING[2]
        )
    );
    assert_eq!(host.sends().len(), host.count(Cmd::Check(2)));
    let elapsed = host.since(Cmd::Check(2));
    assert!(elapsed >= secs(300) && elapsed <= secs(320), "{elapsed:?}");
}
