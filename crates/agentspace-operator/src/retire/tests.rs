//! `retire` against stand-ins (docs/operator.md, retire; D104): its command line, its refusals and
//! their order, each `StackStatus` row, the delete's wait, the removals in their order, each
//! failure part way and its rerun, the real `ssh-keygen` over a throwaway `known_hosts`, the alias
//! that is not agentspace's, a host with no record, `-Quiet`, and pin P16's lease made while the
//! stack is deleted.
//!
//! Every test runs in a throwaway home. The AWS CLI is a stand-in that answers from a script; the
//! one program started for real is `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe`, against the
//! throwaway home's files alone (pin P18). Off Windows it is a link of that name, in the throwaway
//! home, to the system's own `ssh-keygen`; the tests of what Windows' file sharing alone does run on
//! Windows only.

use super::*;

#[path = "boot_tests.rs"]
mod boot_tests;
use crate::testing::{FakeRemote, FakeSay, TempHome};
use crate::{Outcome, Parsed, dispatch, parse};
use agentspace_box::Clock;
use agentspace_ca::CaEnv;
use agentspace_hosts::{HostState, Hosts, LINUX_ARM64, host_for_keyed, hosts_path};
use agentspace_operator_api::{Context, SIGN_IN_MESSAGE};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

#[path = "../../../agentspace-hosts/tests/common/free_within.rs"]
mod free_within;
use free_within::{FREE_WITHIN, free_within};

const PROJECT: &str = "demo";
const WINDOWS: &str = "windows/amd64";
const INSTANCE: &str = "i-0123456789abcdef0";

// ---- The rig ------------------------------------------------------------------------------------

/// A monotonic clock that moves only when told: by each sleep, and by [`TestClock::advance`].
#[derive(Default)]
struct TestClock<'a> {
    now: Cell<Duration>,
    slept: RefCell<Vec<Duration>>,
    /// Called in each sleep, with how many there have been, this one counted.
    on_sleep: Option<Box<dyn Fn(usize) + 'a>>,
}

impl<'a> TestClock<'a> {
    fn hooked(on_sleep: impl Fn(usize) + 'a) -> Self {
        TestClock {
            on_sleep: Some(Box::new(on_sleep)),
            ..TestClock::default()
        }
    }
    fn advance(&self, by: Duration) {
        self.now.set(self.now.get() + by);
    }
    fn slept(&self) -> Vec<Duration> {
        self.slept.borrow().clone()
    }
}

impl Clock for TestClock<'_> {
    fn now(&self) -> Duration {
        self.now.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, duration: Duration) {
        self.slept.borrow_mut().push(duration);
        self.advance(duration);
        if let Some(on_sleep) = &self.on_sleep {
            on_sleep(self.slept.borrow().len());
        }
    }
}

type Hook<'a> = Box<dyn Fn(&str) + 'a>;

/// An AWS CLI that records each call as `service operation args...`, runs the test's hook with that
/// line before it answers, and answers from a script.
struct HookAws<'a> {
    calls: RefCell<Vec<String>>,
    /// Each call's region, in the order of the calls (D183 R2).
    regions: RefCell<Vec<String>>,
    answers: RefCell<VecDeque<Result<Value, AwsError>>>,
    hook: Hook<'a>,
}

impl<'a> HookAws<'a> {
    /// `answers` are those of the calls after step 4a's read of the host's disks, which finds none
    /// (D206 E5, D209 X14). With no answer at all, no call is expected.
    fn new(answers: Vec<Result<Value, AwsError>>) -> Self {
        Self::hooked(answers, Box::new(|_| {}))
    }
    fn hooked(answers: Vec<Result<Value, AwsError>>, hook: Hook<'a>) -> Self {
        let mut answers = VecDeque::from(answers);
        if !answers.is_empty() {
            answers.push_front(Ok(json!({"Volumes": []})));
        }
        HookAws {
            calls: RefCell::default(),
            regions: RefCell::default(),
            answers: RefCell::new(answers),
            hook,
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Aws for HookAws<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        // The volume-only scripts keep their call numbers. The operator's
        // kept-disk tests script and count this additional inventory separately.
        if call.service == "ec2"
            && call.operation == "describe-snapshots"
            && call.args.contains(&"Name=tag-key,Values=agentspace-kept")
        {
            return Ok(serde_json::json!({"Snapshots": []}));
        }
        let mut line = format!("{} {}", call.service, call.operation);
        for arg in call.args {
            line.push(' ');
            line.push_str(arg);
        }
        self.calls.borrow_mut().push(line.clone());
        self.regions.borrow_mut().push(call.region.to_string());
        (self.hook)(&line);
        if line.contains("Name=tag:agentspace-boot,Values=") {
            return match call.operation {
                "describe-volumes" => Ok(json!({"Volumes": []})),
                "describe-snapshots" => Ok(json!({"Snapshots": []})),
                _ => panic!("Unexpected boot inventory operation"),
            };
        }
        let mut answer = self
            .answers
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err(AwsError::Failed("No answer was scripted.".to_string())));
        // The same script serves several platforms and host names.
        if call.operation == "describe-stacks" {
            match &mut answer {
                Ok(doc) if doc["Stacks"][0]["StackName"] == "agentspace-host-demo" => {
                    doc["Stacks"][0]["StackName"] = json!(call.args[1]);
                }
                Err(AwsError::Failed(text)) => {
                    *text = text.replace("agentspace-host-demo", call.args[1]);
                }
                _ => {}
            }
        }
        answer
    }
}

fn status(s: &str) -> Result<Value, AwsError> {
    Ok(json!({"Stacks": [{"StackName":"agentspace-host-demo","StackStatus": s}]}))
}

fn gone() -> Result<Value, AwsError> {
    Err(AwsError::Failed(
        "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-demo does not exist".to_string(),
    ))
}

/// Step 4a's one read of the disks a project added to its host on `platform`.
fn disk_read(platform: &str) -> String {
    format!(
        "ec2 describe-volumes --filters Name=tag:agentspace-project,Values=demo Name=tag:agentspace-platform,Values={platform}"
    )
}

fn boot_volumes(key: &HostKey) -> String {
    format!(
        "ec2 describe-volumes --filters Name=tag:agentspace-boot,Values={}",
        key.host_name()
    )
}

fn boot_snapshots(key: &HostKey) -> String {
    format!(
        "ec2 describe-snapshots --owner-ids self --filters Name=tag:agentspace-boot,Values={}",
        key.host_name()
    )
}

fn deleted() -> Result<Value, AwsError> {
    Ok(json!({}))
}

/// The real `SystemRoot`, so that `ssh-keygen` is the real one; nothing else is read from it.
#[cfg(windows)]
fn real_system_root(_: &TempHome) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from("C:\\Windows")))
}

/// A system folder in the throwaway home whose `ssh-keygen.exe` is a link to this system's real
/// one, so that `retire` runs a real `ssh-keygen` here too.
#[cfg(unix)]
fn real_system_root(home: &TempHome) -> PathBuf {
    let root = home.path().join("system");
    let program = keygen_in(&root);
    if !program.exists() {
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/usr/bin/ssh-keygen", &program).unwrap();
    }
    root
}

fn keygen_in(system_root: &Path) -> PathBuf {
    system_root
        .join("System32")
        .join("OpenSSH")
        .join("ssh-keygen.exe")
}

/// A throwaway home holding swimcoach's record and the host's, `ready` at `m9g.xlarge`, an empty
/// lease state file, and the user's ssh `config` with agentspace's `Include` line.
struct World {
    home: TempHome,
    ctx: Context,
    key: HostKey,
}

impl World {
    fn new(name: &str, platform: &str) -> World {
        let home = TempHome::new(name);
        let mut ctx = home.ctx();
        ctx.system_root = real_system_root(&home);
        let key = HostKey::new(PROJECT, platform);
        let w = World { home, ctx, key };
        let mut record = Host::new(&w.key, HostState::Ready);
        record.instance_id = Some(INSTANCE.to_string());
        record.instance_type = Some("m9g.xlarge".to_string());
        let mut hosts = legacy_hosts();
        hosts.hosts.push(record);
        w.write_hosts(&hosts);
        w.write_leases(&[]);
        fs::create_dir_all(w.ssh_dir()).unwrap();
        fs::write(w.ssh_dir().join("config"), b"Include agentspace.d/*\n").unwrap();
        w
    }

    fn write_hosts(&self, hosts: &Hosts) {
        let held = agentspace_hosts::lock(&self.ctx.home).unwrap();
        agentspace_hosts::write(&self.ctx.home, hosts, &held).unwrap();
    }
    fn hosts(&self) -> Hosts {
        agentspace_hosts::read(&self.ctx.home).unwrap()
    }
    fn record(&self) -> Option<Host> {
        host_for_keyed(&self.hosts(), &self.key).cloned()
    }
    fn hosts_bytes(&self) -> Option<Vec<u8>> {
        fs::read(hosts_path(&self.ctx.home)).ok()
    }
    fn state_dir(&self) -> PathBuf {
        self.ctx.home.join(".agentspace")
    }
    fn write_leases(&self, leases: &[agentspace_state::Record]) {
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
            leases: leases.to_vec(),
        })
        .unwrap();
        fs::create_dir_all(self.state_dir()).unwrap();
        fs::write(self.state_dir().join("leases.json"), bytes).unwrap();
    }
    fn ssh_dir(&self) -> PathBuf {
        self.ctx.home.join(".ssh")
    }
    fn alias(&self) -> PathBuf {
        self.ssh_dir()
            .join("agentspace.d")
            .join(self.key.operator_alias())
    }
    fn alias_temp(&self) -> PathBuf {
        self.ssh_dir().join(format!(
            "{}.agentspace-tmp-0123456789abcdef0123456789abcdef",
            self.key.operator_alias()
        ))
    }
    fn folder(&self) -> PathBuf {
        host_dir_keyed(&self.ctx.home, &self.key)
    }
    fn lock_file(&self) -> PathBuf {
        host_run_lock_path_keyed(&self.ctx.home, &self.key)
    }
    fn known_hosts(&self) -> PathBuf {
        known_hosts_path(&self.ctx.home)
    }
    fn alias_bytes(&self) -> Vec<u8> {
        format!(
            "# agentspace host {}; written by agentspace; it MUST NOT be edited\nHost {}\n",
            self.key.host_name(),
            self.key.operator_alias()
        )
        .into_bytes()
    }

    /// The files of the host's folder, the alias and its temporary file, as commands leave them.
    fn folder_files(&self) -> Vec<PathBuf> {
        let dir = self.folder();
        [
            "id_ed25519",
            "id_ed25519.pub",
            "id_ed25519-cert.pub",
            "provision.log",
            "boot-disk.json",
            "boot-disk.json.abc123.tmp",
            "localswim-pushed.json",
            "sign-00ff.pub",
            "sign-00ff-cert.pub",
            "localswim-pushed.json.abc123.tmp",
            "desktop-00ff.dcv",
            "provision.lock",
        ]
        .iter()
        .map(|n| dir.join(n))
        .collect()
    }
    fn make_laptop_files(&self) {
        fs::create_dir_all(self.folder()).unwrap();
        for path in self.folder_files() {
            fs::write(&path, b"x").unwrap();
        }
        fs::create_dir_all(self.alias().parent().unwrap()).unwrap();
        fs::write(self.alias(), self.alias_bytes()).unwrap();
        fs::write(self.alias_temp(), self.alias_bytes()).unwrap();
    }
    /// Every path of the host's laptop files that is still there.
    fn left(&self) -> Vec<PathBuf> {
        let mut all = self.folder_files();
        all.extend([self.alias(), self.alias_temp(), self.folder()]);
        all.into_iter().filter(|p| p.exists()).collect()
    }
    fn config(&self) -> Vec<u8> {
        fs::read(self.ssh_dir().join("config")).unwrap()
    }

    fn args(key: &HostKey, quiet: bool) -> Vec<String> {
        let mut args = vec![
            "retire".to_string(),
            "-Host".to_string(),
            key.operator_host(),
        ];
        if !key.is_linux_arm64() {
            args.extend(["-Platform".to_string(), key.platform.clone()]);
        }
        args.extend(["-Confirm".to_string(), key.host_name()]);
        if quiet {
            args.push("-Quiet".to_string());
        }
        args
    }

    fn retire(
        &self,
        aws: &dyn Aws,
        clock: &dyn Clock,
        quiet: bool,
    ) -> (Result<(), Failure>, Vec<String>) {
        self.retire_with(aws, clock, quiet, &crate::testing::FakeReach::default())
    }

    fn retire_with(
        &self,
        aws: &dyn Aws,
        clock: &dyn Clock,
        quiet: bool,
        reach: &crate::testing::FakeReach,
    ) -> (Result<(), Failure>, Vec<String>) {
        self.retire_host(&self.key, aws, clock, quiet, reach)
    }

    /// `retire` of any host of this home.
    fn retire_host(
        &self,
        key: &HostKey,
        aws: &dyn Aws,
        clock: &dyn Clock,
        quiet: bool,
        reach: &crate::testing::FakeReach,
    ) -> (Result<(), Failure>, Vec<String>) {
        let request = match parse(&Self::args(key, quiet)) {
            Parsed::Run(request) => request,
            other => panic!("The line is refused: {other:?}"),
        };
        let say = FakeSay::new(quiet);
        let remote = FakeRemote::new(0);
        let result = dispatch(
            &request,
            &Parts {
                ctx: &self.ctx,
                ca_env: &CaEnv::default(),
                say: &say,
                report: &say,
                aws,
                remote: &remote,
                clock,
                reach,
            },
        )
        .map(|outcome| assert_eq!(outcome, Outcome::Done));
        (result, say.lines())
    }
}

fn lease(
    state: &str,
    platform: &str,
    project: &str,
    expires: Option<i64>,
) -> agentspace_state::Record {
    let now = agentspace_state::now();
    agentspace_state::Record {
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
        id: "00000000-0000-4000-8000-000000000001".into(),
        project: project.into(),
        state: state.into(),
        platform: platform.into(),
        host: None,
        profile: "agent-linux".into(),
        size: "m".into(),
        ttl_seconds: 3600,
        created_at: agentspace_state::format_time(now - 7200),
        expires_at: expires.map(agentspace_state::format_time),
        released_at: (state == "released").then(|| agentspace_state::format_time(now - 60)),
        ssh: (state == "ready").then(|| agentspace_state::Ssh {
            host_alias: "agentspace-lease-00000000".into(),
            user: "ubuntu".into(),
        }),
        reasons: None,
        driver: Some("ec2".into()),
    }
}

fn the_retire_lines(w: &World, stack: &str) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Deleting stack '{stack}' in us-east-2, and with it the host's instance and its disk..."
        ),
        format!("Stack '{stack}' is deleted."),
        format!(
            "Retired '{}': its stack '{stack}', its record and its laptop files are gone.",
            w.key.host_name()
        ),
    ];
    lines.extend(tailscale_lines(&w.key));
    lines
}

// ---- Its command line -----------------------------------------------------------------------------

fn line(words: &[&str]) -> Parsed {
    parse(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>())
}

fn refused(words: &[&str]) -> String {
    match line(words) {
        Parsed::Failure(message) => message,
        other => panic!("{words:?} was not refused: {other:?}"),
    }
}

#[test]
fn retire_needs_host_then_confirm_and_any_other_command_refuses_confirm() {
    // Check 4's `retire` form, check 6 and check 7, in their order (pins P1 and P21).
    assert_eq!(
        refused(&["retire"]),
        "agentspace: retire needs -Host <project>."
    );
    assert_eq!(
        refused(&["retire", "-Platform", "linux/amd64", "-Confirm", "x"]),
        "agentspace: retire needs -Host <project>."
    );
    assert_eq!(
        refused(&["retire", "-Host", "x"]),
        "agentspace: retire needs -Confirm <host name>."
    );
    assert_eq!(
        refused(&["status", "-Confirm", "x"]),
        "agentspace: -Confirm applies to retire, disk and aws-roles alone."
    );
    assert_eq!(
        refused(&["provision", "-Host", "x", "-Confirm", "x"]),
        "agentspace: -Confirm applies to retire, disk and aws-roles alone."
    );
    // Check 5 before checks 6 and 7.
    assert_eq!(
        refused(&["retire", "-Host", "x", "-InstanceType", "m8a.large"]),
        "agentspace: -InstanceType applies to deploy alone."
    );
    // The other parameters keep the refusals every command gives them (pin P12).
    assert_eq!(
        refused(&["retire", "-All", "-Confirm", "x"]),
        "agentspace: -All applies to status, down and sync alone."
    );
    assert_eq!(
        refused(&["retire", "-Host", "x", "-Alias", "a", "-Confirm", "x"]),
        "agentspace: -Alias applies to up alone."
    );
    assert_eq!(
        refused(&["retire", "-Host", "x", "-Confirm"]),
        "agentspace: -Confirm needs a value."
    );
    assert_eq!(
        refused(&["retire", "-Host", "x", "-confirm", "x", "-CONFIRM", "x"]),
        "agentspace: -Confirm is given more than once."
    );
    assert_eq!(
        refused(&["retire", "-Host", "x", "-Confirm", "x", "-GiB", "abc"]),
        "agentspace: -GiB MUST be a whole number, not 'abc'."
    );
    // -GiB's value is ignored, and -Quiet is a switch.
    assert!(matches!(
        line(&["RETIRE", "-host", "x", "-gib", "0", "-confirm", "x", "-quiet"]),
        Parsed::Run(r) if r.command == crate::Command::Retire && r.quiet && r.confirm.as_deref() == Some("x")
    ));
}

#[test]
fn swimcoach_is_refused_by_no_name_and_its_line_is_decided_by_the_confirmation_alone() {
    // D128: retire's only check of its own is the confirmation; swimcoach passes the command line
    // as any project does, and the registry decides.
    assert!(matches!(
        line(&["retire", "-Host", "swimcoach", "-Confirm", "swimcoach"]),
        Parsed::Run(r) if r.host_key() == Some(HostKey::linux_arm64("swimcoach"))
    ));
    assert_eq!(
        refused(&["retire", "-Host", "SwimCoach", "-Confirm", "nope"]),
        "agentspace: -Confirm 'nope' is not the host's name, 'swimcoach'; nothing was retired."
    );
    assert_eq!(
        refused(&[
            "retire",
            "-Host",
            "swimcoach",
            "-Platform",
            "linux/arm64",
            "-Confirm",
            "x"
        ]),
        "agentspace: -Confirm 'x' is not the host's name, 'swimcoach'; nothing was retired."
    );
    assert!(matches!(
        line(&["retire", "-Host", "swimcoach", "-Platform", "windows/amd64", "-Confirm", "swimcoach.windows-amd64"]),
        Parsed::Run(r) if r.host_key() == Some(HostKey::new("swimcoach", WINDOWS))
    ));
}

#[test]
fn the_confirmation_is_the_host_name_byte_for_byte() {
    // Pin P2: no trim, no case fold, the host's name by its platform.
    let not = |given: &str, name: &str| {
        format!(
            "agentspace: -Confirm '{given}' is not the host's name, '{name}'; nothing was retired."
        )
    };
    for given in [
        "Agentspace",
        " agentspace",
        "agentspace ",
        "",
        "agentspace.linux-arm64",
    ] {
        assert_eq!(
            refused(&["retire", "-Host", "Agentspace", "-Confirm", given]),
            not(given, "agentspace"),
            "{given:?}"
        );
    }
    assert_eq!(
        refused(&["retire", "-Host", "agentspace", "-Confirm", "a\nb"]),
        not("a?b", "agentspace")
    );
    // The argument after -Confirm is its value, whatever it looks like.
    assert_eq!(
        refused(&["retire", "-Host", "agentspace", "-Confirm", "-x"]),
        not("-x", "agentspace")
    );
    assert_eq!(
        refused(&[
            "retire",
            "-Host",
            "agentspace",
            "-Platform",
            "windows/amd64",
            "-Confirm",
            "agentspace"
        ]),
        not("agentspace", "agentspace.windows-amd64")
    );
    assert!(matches!(
        line(&[
            "retire",
            "-Host",
            "agentspace",
            "-Platform",
            "Windows/AMD64",
            "-Confirm",
            "agentspace.windows-amd64"
        ]),
        Parsed::Run(_)
    ));
    assert!(matches!(
        line(&["retire", "-Host", "Agentspace", "-Confirm", "agentspace"]),
        Parsed::Run(_)
    ));
}

#[test]
fn help_reads_confirms_value_as_a_value() {
    use crate::HelpLevel;
    assert_eq!(
        line(&["retire", "-h"]),
        Parsed::Help(HelpLevel::Command(crate::Command::Retire))
    );
    assert_eq!(
        line(&["-Confirm", "-h", "retire"]),
        Parsed::Help(HelpLevel::Command(crate::Command::Retire))
    );
    assert_eq!(
        line(&["-Confirm", "retire", "-h"]),
        Parsed::Help(HelpLevel::Top)
    );
}

// ---- The whole retire, in order ------------------------------------------------------------------

#[test]
fn a_retire_deletes_the_stack_waits_and_removes_the_files_then_the_record() {
    let w = World::new("retire-whole", LINUX_ARM64);
    w.make_laptop_files();
    let config = w.config();
    let stack = w.key.stack_name();
    let aws = HookAws::new(vec![
        status("CREATE_COMPLETE"),
        deleted(),
        status("DELETE_IN_PROGRESS"),
        status("DELETE_IN_PROGRESS"),
        gone(),
    ]);
    let clock = TestClock::default();
    let (result, lines) = w.retire(&aws, &clock, false);
    result.unwrap();
    let describe = format!("cloudformation describe-stacks --stack-name {stack}");
    assert_eq!(
        aws.calls(),
        vec![
            disk_read(LINUX_ARM64),
            describe.clone(),
            format!("cloudformation delete-stack --stack-name {stack}"),
            describe.clone(),
            describe.clone(),
            describe,
            boot_volumes(&w.key),
            boot_snapshots(&w.key),
        ]
    );
    assert_eq!(lines, the_retire_lines(&w, &stack));
    assert_eq!(
        clock.slept(),
        vec![Duration::from_secs(10); 2],
        "A 10-second pause after each check that did not end the wait"
    );
    assert_eq!(
        w.left(),
        Vec::<PathBuf>::new(),
        "Every laptop file and the folder are gone"
    );
    assert_eq!(w.record(), None, "The host's record is gone");
    assert_eq!(
        w.hosts(),
        legacy_hosts(),
        "swimcoach's record is kept as it was"
    );
    assert_eq!(w.config(), config, "The Include line is never touched");
    assert!(
        w.state_dir().join("leases.json").is_file(),
        "The lease state file is kept"
    );
}

/// D183 R2: a host whose record names a region is retired in it: every call about its stack names
/// that region, and the delete's line says it.
#[test]
fn a_host_in_another_region_is_retired_in_it_and_the_line_names_it() {
    let w = World::new("retire-region", LINUX_ARM64);
    let mut hosts = w.hosts();
    let at = hosts.hosts.iter().position(|h| h.is_for(&w.key)).unwrap();
    hosts.hosts[at].region = Some("eu-west-3".to_string());
    w.write_hosts(&hosts);
    let stack = w.key.stack_name();
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(*aws.regions.borrow(), ["eu-west-3"; 6]);
    assert_eq!(
        lines[0],
        format!(
            "Deleting stack '{stack}' in eu-west-3, and with it the host's instance and its disk..."
        )
    );
}

/// What a region's hosts share outlives each of them (D244 B1): a retire asks AWS about its host's own
/// stack and disks alone, for a host of each platform and for a project called `shared`, and no line of
/// it names the shared stack.
#[test]
fn a_retire_never_names_the_stack_that_hosts_share() {
    for platform in [LINUX_ARM64, "linux/amd64", WINDOWS] {
        let w = World::new("retire-shares", platform);
        w.make_laptop_files();
        let stack = w.key.stack_name();
        let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), gone()]);
        let (result, lines) = w.retire(&aws, &TestClock::default(), false);
        result.unwrap();
        let describe = format!("cloudformation describe-stacks --stack-name {stack}");
        assert_eq!(
            aws.calls(),
            [
                disk_read(platform),
                describe.clone(),
                format!("cloudformation delete-stack --stack-name {stack}"),
                describe,
                boot_volumes(&w.key),
                boot_snapshots(&w.key),
            ],
            "{platform}"
        );
        for line in aws.calls().iter().chain(&lines) {
            assert!(!line.contains("agentspace-shared"), "{platform}: {line}");
        }
        assert_ne!(
            HostKey::new("shared", platform).stack_name(),
            "agentspace-shared"
        );
    }
}

#[test]
fn a_windows_hosts_names_are_its_host_names() {
    let w = World::new("retire-windows", WINDOWS);
    w.make_laptop_files();
    let stack = w.key.stack_name();
    assert_eq!(stack, "agentspace-windows-amd64-host-demo");
    let aws = HookAws::new(vec![status("UPDATE_COMPLETE"), deleted(), gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(aws.calls()[0], disk_read(WINDOWS));
    assert_eq!(lines, the_retire_lines(&w, &stack));
    assert_eq!(w.left(), Vec::<PathBuf>::new());
    assert_eq!(w.record(), None);
    assert!(w.folder().ends_with("demo.windows-amd64"));
}

// ---- The refusals, before any AWS call and changing no file ------------------------------------

/// What a refusal MUST leave: no AWS call, and the registry, the lease state file and the files as
/// they were.
fn assert_refused(w: &World, leases: &[agentspace_state::Record], message: &str) {
    w.write_leases(leases);
    let hosts = w.hosts_bytes();
    let leases_bytes = fs::read(w.state_dir().join("leases.json")).ok();
    let left = w.left();
    let aws = HookAws::new(vec![]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(result.unwrap_err().message, message);
    assert_eq!(aws.calls(), Vec::<String>::new(), "No AWS call: {message}");
    assert_eq!(lines, Vec::<String>::new());
    assert_eq!(
        w.hosts_bytes(),
        hosts,
        "The registry is as it was, its type kept"
    );
    assert_eq!(
        fs::read(w.state_dir().join("leases.json")).ok(),
        leases_bytes
    );
    assert_eq!(w.left(), left, "Every file is kept");
}

const WAITING: &str =
    "Another command is working on host 'demo'; waiting up to 60 seconds for it...";
const HELD: &str = "agentspace: A provisioning run or deploy for 'demo' is already running; the retire did not run.";

/// The host's `provision.lock`, held as another program holds it.
fn hold(w: &World) -> RunLock {
    agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &w.key)
        .unwrap()
        .expect("The lock is free")
}

/// D252 A11: a lock that is never let go of is tried once a second, and refuses `retire` at exactly
/// 60 seconds, with a record and with none, having called nothing and changed nothing.
#[test]
fn a_provision_lock_held_for_60_seconds_refuses_retire() {
    for (recorded, quiet) in [(true, false), (false, false), (true, true)] {
        let w = World::new("retire-held", LINUX_ARM64);
        if !recorded {
            w.write_hosts(&legacy_hosts());
        }
        w.make_laptop_files();
        fs::write(w.known_hosts(), b"agentspace-host.demo ssh-ed25519 AAAA\n").unwrap();
        let (hosts, left) = (w.hosts_bytes(), w.left());
        let held = hold(&w);
        let aws = HookAws::new(vec![]);
        let clock = TestClock::default();
        let (result, lines) = w.retire(&aws, &clock, quiet);
        assert_eq!(result.unwrap_err().message, HELD);
        assert_eq!(clock.slept(), vec![Duration::from_secs(1); 60]);
        let said: &[&str] = if quiet { &[] } else { &[WAITING] };
        assert_eq!(lines, said, "The line is said once, and never with -Quiet");
        assert_eq!(aws.calls(), Vec::<String>::new());
        assert_eq!(w.hosts_bytes(), hosts);
        assert_eq!(w.left(), left);
        assert_eq!(
            fs::read(w.known_hosts()).unwrap(),
            b"agentspace-host.demo ssh-ed25519 AAAA\n"
        );
        drop(held);
    }
}

#[test]
fn a_provision_lock_let_go_of_within_the_wait_is_taken() {
    for recorded in [true, false] {
        let w = World::new("retire-let-go", LINUX_ARM64);
        if !recorded {
            w.write_hosts(&legacy_hosts());
        }
        w.make_laptop_files();
        let held = Cell::new(Some(hold(&w)));
        let clock = TestClock::hooked(|slept| {
            if slept == 3 {
                drop(held.take());
            }
        });
        let aws = HookAws::hooked(
            if recorded { vec![gone()] } else { vec![] },
            Box::new(|call| {
                assert!(
                    agentspace_hosts::run_is_running_keyed(&w.ctx.home, &w.key).unwrap(),
                    "{call}: No call to AWS before the lock is this command's"
                );
                assert_eq!(clock.slept().len(), 3, "{call}");
            }),
        );
        let (result, lines) = w.retire(&aws, &clock, false);
        result.unwrap();
        assert_eq!(aws.calls().len(), if recorded { 4 } else { 0 });
        assert_eq!(lines[0], WAITING);
        assert_eq!(lines.iter().filter(|l| *l == WAITING).count(), 1);
        assert_eq!(clock.slept(), vec![Duration::from_secs(1); 3]);
        assert_eq!(w.left(), Vec::<PathBuf>::new(), "Recorded: {recorded}");
        assert_eq!(w.record(), None);
    }
}

/// The command that held the lock was a `retire` of the same host: once it is done there is no record,
/// so this one makes no AWS call, and ends well.
#[test]
fn a_record_that_went_while_retire_waited_leaves_nothing_to_retire() {
    let w = World::new("retire-waited-gone", LINUX_ARM64);
    let held = Cell::new(Some(hold(&w)));
    let clock = TestClock::hooked(|_| {
        w.write_hosts(&legacy_hosts());
        drop(held.take());
    });
    let aws = HookAws::new(vec![]);
    let (result, lines) = w.retire(&aws, &clock, false);
    result.unwrap();
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(lines[0], WAITING);
    assert!(lines[1].starts_with("Host 'demo' had no record"));
    assert!(!w.folder().exists());
}

/// The command that held the lock was the run of a new host of the same name, which had no record when
/// this one looked: its lease refuses `retire`, and its files are kept.
#[test]
fn a_record_that_came_while_retire_waited_is_not_taken_for_none() {
    let w = World::new("retire-waited-made", LINUX_ARM64);
    let made = w.hosts();
    w.write_hosts(&legacy_hosts());
    w.make_laptop_files();
    let left = w.left();
    let held = Cell::new(Some(hold(&w)));
    let clock = TestClock::hooked(|_| {
        w.write_hosts(&made);
        w.write_leases(&[lease("pending", LINUX_ARM64, PROJECT, None)]);
        drop(held.take());
    });
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire(&aws, &clock, false);
    assert_eq!(
        result.unwrap_err().message,
        "agentspace: Project 'demo' has a live lease on linux/arm64, so its host 'demo' is not retired."
    );
    assert_eq!(w.left(), left);
    assert_eq!(w.hosts(), made);
}

#[test]
fn a_live_lease_of_the_project_on_the_platform_refuses_retire() {
    let w = World::new("retire-live", LINUX_ARM64);
    w.make_laptop_files();
    let now = agentspace_state::now();
    let message = "agentspace: Project 'demo' has a live lease on linux/arm64, so its host 'demo' is not retired.";
    assert_refused(&w, &[lease("pending", LINUX_ARM64, PROJECT, None)], message);
    assert_refused(
        &w,
        &[lease("ready", LINUX_ARM64, PROJECT, Some(now + 600))],
        message,
    );
    let w = World::new("retire-live-windows", WINDOWS);
    w.make_laptop_files();
    assert_refused(
        &w,
        &[lease("pending", WINDOWS, PROJECT, None)],
        "agentspace: Project 'demo' has a live lease on windows/amd64, so its host 'demo.windows-amd64' is not retired.",
    );
}

#[test]
fn a_lease_that_is_not_live_or_not_the_hosts_does_not_refuse() {
    let now = agentspace_state::now();
    for (n, leases) in [
        vec![lease("ready", LINUX_ARM64, PROJECT, Some(now - 600))],
        vec![lease("released", LINUX_ARM64, PROJECT, Some(now - 600))],
        vec![lease("pending", WINDOWS, PROJECT, None)],
        vec![lease("pending", LINUX_ARM64, "other", None)],
    ]
    .into_iter()
    .enumerate()
    {
        let w = World::new(&format!("retire-not-live-{n}"), LINUX_ARM64);
        w.write_leases(&leases);
        let aws = HookAws::new(vec![gone()]);
        let (result, _) = w.retire(&aws, &TestClock::default(), false);
        result.unwrap_or_else(|f| panic!("{n}: {}", f.message));
        assert_eq!(w.record(), None, "{n}");
    }
}

#[test]
fn a_missing_or_unreadable_lease_state_file_refuses_retire() {
    // Pin P19: a missing file is not "no leases".
    let w = World::new("retire-no-leases", LINUX_ARM64);
    let path = w.state_dir().join("leases.json");
    fs::remove_file(&path).unwrap();
    w.make_laptop_files();
    let hosts = w.hosts_bytes();
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: The lease state file {} cannot be read: the file does not exist.",
            path.display()
        )
    );
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(w.hosts_bytes(), hosts);
    assert!(!path.exists(), "The lease state file is not made");

    // While it is being replaced it is not there, and is not a missing one (#0691).
    let temporary = path.with_file_name("leases.json.0123456789abcdef0123456789abcdef.tmp");
    fs::write(&temporary, b"x").unwrap();
    let (result, _) = w.retire(&HookAws::new(vec![]), &TestClock::default(), false);
    let message = result.unwrap_err().message;
    assert!(!message.contains("does not exist"), "{message}");
    fs::remove_file(&temporary).unwrap();

    fs::write(&path, b"{not json").unwrap();
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    let message = result.unwrap_err().message;
    assert!(
        message.starts_with(&format!(
            "agentspace: The lease state file {} cannot be read: ",
            path.display()
        )),
        "{message}"
    );
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(w.hosts_bytes(), hosts);
}

#[test]
fn a_missing_lease_state_file_is_refused_before_the_lease_state_lock_is_taken() {
    // Pin P24: the lockless check comes first, so the refusal leaves no `leases.lock` behind, in
    // the home's state folder or in a state folder that does not exist, which is not made.
    let w = World::new("retire-no-leases-no-lock", LINUX_ARM64);
    let path = w.state_dir().join("leases.json");
    fs::remove_file(&path).unwrap();
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: The lease state file {} cannot be read: the file does not exist.",
            path.display()
        )
    );
    assert!(
        !w.state_dir().join("leases.lock").exists(),
        "No leases.lock is left in the home's state folder"
    );

    let moved = w.ctx.home.join("moved-state");
    let reach = crate::testing::FakeReach::default().with_state_dir(moved.clone());
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire_with(&aws, &TestClock::default(), false, &reach);
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: The lease state file {} cannot be read: the file does not exist.",
            moved.join("leases.json").display()
        )
    );
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert!(!moved.exists(), "No state folder is made for the refusal");
}

#[test]
fn a_lease_state_file_that_vanishes_under_the_lock_is_refused_there() {
    // Pin P24: the re-read under the lock refuses a file gone since the lockless check. Another
    // holder of the lock removes the file before it lets go, so the file is there for the check
    // and gone for the read.
    let w = World::new("retire-leases-vanish", LINUX_ARM64);
    let state_dir = w.state_dir();
    let path = state_dir.join("leases.json");
    let held = agentspace_state::lock(&state_dir).unwrap();
    let remover = std::thread::spawn({
        let path = path.clone();
        move || {
            std::thread::sleep(Duration::from_secs(2));
            fs::remove_file(&path).unwrap();
            drop(held);
        }
    });
    let aws = HookAws::new(vec![]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    remover.join().unwrap();
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: The lease state file {} cannot be read: the file does not exist.",
            path.display()
        )
    );
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(
        w.record().and_then(|r| r.instance_type),
        Some("m9g.xlarge".to_string()),
        "The type is kept"
    );
}

#[test]
fn a_lease_state_lock_that_cannot_be_taken_refuses_retire() {
    let w = World::new("retire-lease-lock", LINUX_ARM64);
    w.make_laptop_files();
    let lock = w.state_dir().join("leases.lock");
    fs::create_dir_all(&lock).unwrap();
    assert_refused(
        &w,
        &[],
        &format!(
            "agentspace: Cannot take {}: the lock file could not be opened.",
            lock.display()
        ),
    );
}

#[test]
fn every_refusal_is_before_any_aws_call_and_the_type_goes_only_once_all_have_passed() {
    // Pin P3's order and pin P16: at every AWS call the lease state lock and `hosts.lock` are free, and
    // the host's `provision.lock` is held. At the first, step 4a's read of the disks, nothing is
    // changed; at every later one, through the delete, the record holds no `instance_type`.
    let w = World::new("retire-order", LINUX_ARM64);
    w.make_laptop_files();
    let home = w.ctx.home.clone();
    let key = w.key.clone();
    let seen = RefCell::new(Vec::new());
    let aws = HookAws::hooked(
        vec![
            status("CREATE_COMPLETE"),
            deleted(),
            status("DELETE_IN_PROGRESS"),
            gone(),
        ],
        Box::new(|call| {
            let hosts = agentspace_hosts::read(&home).unwrap();
            let record = host_for_keyed(&hosts, &key)
                .cloned()
                .expect("The record is kept through the delete");
            let lease_lock_free = lease_lock_is_free(&home.join(".agentspace"));
            let hosts_lock_free = free_within(FREE_WITHIN, || {
                agentspace_hosts::try_lock(&home).unwrap().is_some()
            });
            let run_lock_held = agentspace_hosts::run_is_running_keyed(&home, &key).unwrap();
            seen.borrow_mut().push((
                call.split(' ').nth(1).unwrap().to_string(),
                record.instance_type,
                lease_lock_free,
                hosts_lock_free,
                run_lock_held,
            ));
        }),
    );
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    let seen = seen.borrow().clone();
    assert_eq!(seen.len(), 7);
    assert_eq!(seen[0].0, "describe-volumes");
    for (n, (call, instance_type, lease_lock_free, hosts_lock_free, run_lock_held)) in
        seen.into_iter().enumerate()
    {
        assert_eq!(
            instance_type.is_some(),
            n == 0,
            "{call}: The record holds an instance_type until the disks are read, and none after"
        );
        assert!(
            lease_lock_free,
            "{call}: The lease state lock is released before any AWS call"
        );
        assert!(
            hosts_lock_free,
            "{call}: hosts.lock is released before any AWS call"
        );
        assert!(
            run_lock_held,
            "{call}: provision.lock is held through the AWS calls"
        );
    }
}

/// Whether the lease state lock is free: one try to open `leases.lock` with no sharing.
#[cfg(windows)]
fn lease_lock_is_free(state_dir: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(state_dir.join("leases.lock"))
        .is_ok()
}

/// Whether the lease state lock is free: a child another test's thread forks MAY hold a duplicate of
/// it for a moment here, so it is tried again (see [`free_within`]).
#[cfg(unix)]
fn lease_lock_is_free(state_dir: &Path) -> bool {
    let file = fs::File::open(state_dir.join("leases.lock")).unwrap();
    free_within(FREE_WITHIN, || file.try_lock().is_ok())
}

// ---- Each StackStatus row (pin P15) -------------------------------------------------------------

#[test]
fn a_stack_that_is_gone_is_not_deleted_and_its_record_and_files_are_removed() {
    for (n, answer) in [gone(), status("DELETE_COMPLETE")].into_iter().enumerate() {
        let w = World::new(&format!("retire-gone-{n}"), LINUX_ARM64);
        w.make_laptop_files();
        let stack = w.key.stack_name();
        let aws = HookAws::new(vec![answer]);
        let (result, lines) = w.retire(&aws, &TestClock::default(), false);
        result.unwrap();
        assert_eq!(
            aws.calls(),
            vec![
                disk_read(LINUX_ARM64),
                format!("cloudformation describe-stacks --stack-name {stack}"),
                boot_volumes(&w.key),
                boot_snapshots(&w.key),
            ],
            "{n}"
        );
        assert_eq!(
            lines,
            vec![
                format!(
                    "Stack '{stack}' does not exist; removing the host's record and laptop files."
                ),
                format!(
                    "Retired 'demo': its stack '{stack}', its record and its laptop files are gone."
                ),
            ],
            "{n}"
        );
        assert_eq!(w.left(), Vec::<PathBuf>::new(), "{n}");
        assert_eq!(w.record(), None, "{n}");
    }
}

#[test]
fn a_stack_already_being_deleted_is_waited_for_with_no_delete_call() {
    let w = World::new("retire-deleting", LINUX_ARM64);
    let stack = w.key.stack_name();
    let aws = HookAws::new(vec![
        status("DELETE_IN_PROGRESS"),
        status("DELETE_IN_PROGRESS"),
        gone(),
    ]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    let describe = format!("cloudformation describe-stacks --stack-name {stack}");
    assert_eq!(
        aws.calls(),
        vec![
            disk_read(LINUX_ARM64),
            describe.clone(),
            describe.clone(),
            describe,
            boot_volumes(&w.key),
            boot_snapshots(&w.key),
        ]
    );
    assert_eq!(
        lines[0],
        format!("Stack '{stack}' is already being deleted; waiting for it...")
    );
    assert_eq!(lines[1], format!("Stack '{stack}' is deleted."));
}

#[test]
fn a_stack_in_another_operation_is_refused_and_nothing_more_is_removed() {
    for s in [
        "CREATE_IN_PROGRESS",
        "UPDATE_IN_PROGRESS",
        "ROLLBACK_IN_PROGRESS",
        "UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS",
        "IMPORT_IN_PROGRESS",
    ] {
        let w = World::new("retire-busy", LINUX_ARM64);
        w.make_laptop_files();
        let left = w.left();
        let stack = w.key.stack_name();
        let aws = HookAws::new(vec![status(s)]);
        let (result, _) = w.retire(&aws, &TestClock::default(), false);
        assert_eq!(
            result.unwrap_err().message,
            format!(
                "agentspace: Stack '{stack}' is {s}; try again once that operation has finished."
            ),
        );
        assert_eq!(aws.calls().len(), 2, "{s}: No delete call");
        assert_eq!(w.left(), left, "{s}");
        let record = w.record().expect("The record is kept");
        assert_eq!(
            record.instance_type, None,
            "{s}: The record is left without its type (step 5)"
        );
    }
}

#[test]
fn every_other_status_is_deleted() {
    for s in [
        "REVIEW_IN_PROGRESS",
        "CREATE_COMPLETE",
        "UPDATE_COMPLETE",
        "UPDATE_ROLLBACK_COMPLETE",
        "ROLLBACK_COMPLETE",
        "IMPORT_COMPLETE",
        "CREATE_FAILED",
        "ROLLBACK_FAILED",
        "UPDATE_ROLLBACK_FAILED",
        "DELETE_FAILED",
    ] {
        let w = World::new("retire-delete", LINUX_ARM64);
        let stack = w.key.stack_name();
        let aws = HookAws::new(vec![status(s), deleted(), gone()]);
        let (result, _) = w.retire(&aws, &TestClock::default(), false);
        result.unwrap_or_else(|f| panic!("{s}: {}", f.message));
        assert_eq!(
            aws.calls()[2],
            format!("cloudformation delete-stack --stack-name {stack}"),
            "{s}"
        );
    }
}

#[test]
fn a_failed_or_unexpected_status_read_fails_and_removes_nothing() {
    let unexpected = "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.";
    for (answer, message) in [
        (Err(AwsError::SignIn), SIGN_IN_MESSAGE.to_string()),
        (
            Err(AwsError::Failed("Throttling: Rate exceeded".to_string())),
            "agentspace: Throttling: Rate exceeded".to_string(),
        ),
        (Ok(json!({"Stacks": []})), unexpected.to_string()),
        (
            Ok(json!({"Stacks": [{"StackStatus": 7}]})),
            unexpected.to_string(),
        ),
    ] {
        let w = World::new("retire-read-fails", LINUX_ARM64);
        w.make_laptop_files();
        let left = w.left();
        let aws = HookAws::new(vec![answer]);
        let (result, _) = w.retire(&aws, &TestClock::default(), false);
        assert_eq!(result.unwrap_err().message, message);
        assert_eq!(aws.calls().len(), 2);
        assert_eq!(w.left(), left);
        assert!(w.record().is_some());
    }
}

#[test]
fn a_failed_delete_call_fails_and_removes_nothing() {
    let w = World::new("retire-delete-fails", LINUX_ARM64);
    w.make_laptop_files();
    let left = w.left();
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), Err(AwsError::SignIn)]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(result.unwrap_err().message, SIGN_IN_MESSAGE);
    assert_eq!(aws.calls().len(), 3);
    assert_eq!(lines.len(), 1, "The delete's line alone: {lines:?}");
    assert_eq!(w.left(), left);
    assert!(w.record().is_some());
}

// ---- The delete's wait (pin P4) ------------------------------------------------------------------

#[test]
fn delete_failed_fails_with_the_command_to_run_again() {
    for platform in [LINUX_ARM64, WINDOWS] {
        let w = World::new("retire-delete-failed", platform);
        w.make_laptop_files();
        let left = w.left();
        let stack = w.key.stack_name();
        let aws = HookAws::new(vec![
            status("CREATE_COMPLETE"),
            deleted(),
            status("DELETE_IN_PROGRESS"),
            status("DELETE_FAILED"),
        ]);
        let (result, lines) = w.retire(&aws, &TestClock::default(), false);
        let rerun = if platform == LINUX_ARM64 {
            "agentspace-operator retire -Host demo -Confirm demo".to_string()
        } else {
            "agentspace-operator retire -Host demo -Platform windows/amd64 -Confirm demo.windows-amd64".to_string()
        };
        assert_eq!(
            result.unwrap_err().message,
            format!(
                "agentspace: Stack '{stack}' is DELETE_FAILED; the host's record and laptop files are kept. Read its events, fix the cause, then run '{rerun}' again."
            )
        );
        assert_eq!(
            lines.len(),
            1,
            "Nothing is printed while it waits: {lines:?}"
        );
        assert_eq!(w.left(), left);
        assert!(w.record().is_some());
    }
}

#[test]
fn another_status_in_the_wait_fails_it() {
    let w = World::new("retire-other-status", LINUX_ARM64);
    let stack = w.key.stack_name();
    let aws = HookAws::new(vec![
        status("CREATE_COMPLETE"),
        deleted(),
        status("UPDATE_COMPLETE"),
    ]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: Stack '{stack}' is UPDATE_COMPLETE, not being deleted; the host's record and laptop files are kept. Look at its events."
        )
    );
    assert!(w.record().is_some());
}

#[test]
fn a_failed_check_in_the_wait_fails_it_and_keeps_everything() {
    let w = World::new("retire-wait-check", LINUX_ARM64);
    w.make_laptop_files();
    let left = w.left();
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), Ok(json!({}))]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(
        result.unwrap_err().message,
        "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
    );
    assert_eq!(w.left(), left);
    assert!(w.record().is_some());
}

#[test]
fn the_wait_ends_at_its_30_minute_deadline_with_the_last_pause_cut_short() {
    // Each AWS call takes 3 seconds of the clock, so the pauses do not land on the deadline: every
    // pause is 10 seconds but the last, which ends on the deadline, and the last check starts there.
    let w = World::new("retire-deadline", LINUX_ARM64);
    w.make_laptop_files();
    let left = w.left();
    let stack = w.key.stack_name();
    let clock = TestClock::default();
    let started = RefCell::new(Vec::new());
    let mut answers = vec![status("CREATE_COMPLETE"), deleted()];
    answers.extend((0..400).map(|_| status("DELETE_IN_PROGRESS")));
    let aws = HookAws::hooked(
        answers,
        Box::new(|_| {
            started.borrow_mut().push(clock.now());
            clock.advance(Duration::from_secs(3));
        }),
    );
    let (result, lines) = w.retire(&aws, &clock, false);
    assert_eq!(
        result.unwrap_err().message,
        format!(
            "agentspace: Stack '{stack}' is still DELETE_IN_PROGRESS after 30 minutes; the host's record and laptop files are kept. Run 'agentspace-operator retire -Host demo -Confirm demo' again to go on waiting."
        )
    );
    let started = started.borrow().clone();
    // The wait starts when the delete call has returned.
    let wait_start = started[2] + Duration::from_secs(3);
    let last = *started.last().unwrap();
    assert_eq!(
        last - wait_start,
        Duration::from_secs(30 * 60),
        "The last check starts on the deadline"
    );
    let slept = clock.slept();
    let (final_pause, rest) = slept.split_last().unwrap();
    assert!(
        rest.iter().all(|p| *p == Duration::from_secs(10)),
        "Every pause but the last is 10 seconds"
    );
    assert!(
        *final_pause < Duration::from_secs(10) && *final_pause > Duration::ZERO,
        "The last pause is cut short: {final_pause:?}"
    );
    assert_eq!(lines.len(), 1, "Nothing is printed while it waits");
    assert_eq!(w.left(), left);
    assert!(w.record().is_some());
}

// ---- The removals, part way, and a rerun (pins P5 and P7) ---------------------------------------

#[test]
fn a_file_that_cannot_be_removed_fails_with_the_record_kept_and_a_rerun_finishes() {
    let w = World::new("retire-stuck-file", LINUX_ARM64);
    w.make_laptop_files();
    let stuck = w.folder().join("id_ed25519");
    fs::remove_file(&stuck).unwrap();
    fs::create_dir_all(stuck.join("in the way")).unwrap();
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), gone()]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    assert_eq!(
        result.unwrap_err().message,
        format!("agentspace: Cannot remove {}.", stuck.display())
    );
    assert!(w.record().is_some(), "The record is kept");
    assert!(
        !w.alias().exists(),
        "The alias, removed before the folder's files, is gone"
    );
    assert!(w.folder().join("provision.lock").exists());

    fs::remove_dir_all(&stuck).unwrap();
    let aws = HookAws::new(vec![gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        aws.calls().len(),
        4,
        "The rerun finds no stack, and deletes nothing"
    );
    assert!(lines.last().unwrap().starts_with("Retired 'demo'"));
    assert_eq!(w.left(), Vec::<PathBuf>::new());
    assert_eq!(w.record(), None);
}

#[test]
fn a_record_that_cannot_be_removed_fails_after_the_files_and_a_rerun_removes_it() {
    // The registry becomes unreadable at the wait's last check, so step 10 fails once the files are
    // gone (pin P7); a rerun finds no stack, every file absent, and removes the record.
    let w = World::new("retire-stuck-record", LINUX_ARM64);
    w.make_laptop_files();
    let registry = hosts_path(&w.ctx.home);
    let good = w.hosts_bytes().unwrap();
    let calls = Cell::new(0);
    let aws = HookAws::hooked(
        vec![status("CREATE_COMPLETE"), deleted(), gone()],
        Box::new(|_| {
            calls.set(calls.get() + 1);
            if calls.get() == 4 {
                fs::write(&registry, b"{not json").unwrap();
            }
        }),
    );
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    let message = result.unwrap_err().message;
    assert!(
        message.starts_with(&format!(
            "agentspace: The host registry {} cannot be read: ",
            registry.display()
        )),
        "{message}"
    );
    let mut left = w.left();
    left.retain(|p| *p != w.folder() && *p != w.lock_file());
    assert_eq!(
        left,
        Vec::<PathBuf>::new(),
        "The files are gone, but the lock and its folder"
    );

    fs::write(&registry, &good).unwrap();
    let aws = HookAws::new(vec![gone()]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(w.record(), None);
    assert_eq!(w.left(), Vec::<PathBuf>::new());
}

#[test]
fn a_record_already_gone_after_step_10_leaves_its_lock_and_folder_to_a_rerun() {
    // Killed after step 10: no record, the folder holding its provision.lock alone. The path of a
    // host with no record removes them (operator.md, What a failure part way leaves).
    let w = World::new("retire-after-10", LINUX_ARM64);
    w.write_hosts(&legacy_hosts());
    fs::create_dir_all(w.folder()).unwrap();
    fs::write(w.lock_file(), b"").unwrap();
    let aws = HookAws::new(vec![]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(
        lines,
        vec!["Host 'demo' had no record; removed the laptop files it left.".to_string()]
    );
    assert!(!w.folder().exists());
}

// ---- The known-hosts file, through the real ssh-keygen (pins P6 and P18) -------------------------
//
// Off Windows a test here that starts a program is left out of a plain run. The child holds a duplicate
// of every lock of this process until it execs (agentspace-hosts, sys.rs), and a command another test
// runs beside it then finds its own lock held. `cargo test -p agentspace-operator --lib retire --
// --ignored --test-threads=1` runs them there. tests/retire_known_hosts.rs, a process of its own, has
// the main ones for every run.

/// The real `ssh-keygen`, run on the throwaway home's files alone, for the test's own setup.
fn keygen(w: &World, args: &[&OsStr]) -> std::process::Output {
    Command::new(keygen_in(&real_system_root(&w.home)))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("ssh-keygen runs")
}

/// A fresh public key line, `ssh-ed25519 <base64>`, made in the throwaway home.
fn public_key(w: &World, name: &str) -> String {
    let dir = w.home.path().join("keys");
    fs::create_dir_all(&dir).unwrap();
    let key = dir.join(name);
    let out = keygen(
        w,
        &[
            OsStr::new("-q"),
            OsStr::new("-t"),
            OsStr::new("ed25519"),
            OsStr::new("-N"),
            OsStr::new(""),
            OsStr::new("-C"),
            OsStr::new(""),
            OsStr::new("-f"),
            key.as_os_str(),
        ],
    );
    assert!(out.status.success(), "A throwaway key is made");
    let text = fs::read_to_string(key.with_extension("pub")).unwrap();
    text.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The exit code of the real `ssh-keygen -F <name>` over the home's file: 0 when it holds a key of the
/// name, and 1 when it holds none.
fn look_for(w: &World, name: &str) -> Option<i32> {
    let file = w.known_hosts();
    let args = [
        OsStr::new("-F"),
        OsStr::new(name),
        OsStr::new("-f"),
        file.as_os_str(),
    ];
    keygen(w, &args).status.code()
}

/// `line` as `retire` leaves a line of its host: a comment, its other bytes as they were.
fn marked(line: &str) -> String {
    format!("#{}", &line[1..])
}

/// Every file beside `known_hosts` that a change of it could leave.
fn beside_known_hosts(w: &World) -> Vec<String> {
    names_in(&w.state_dir())
        .unwrap()
        .into_iter()
        .filter(|n| n.starts_with("known_hosts") && n != "known_hosts")
        .collect()
}

/// `retire` of the world's host, its stack gone already.
fn retire_with_no_stack(w: &World) -> Result<(), Failure> {
    w.retire(&HookAws::new(vec![gone()]), &TestClock::default(), false)
        .0
}

/// D252 A11, #0682: the whole file is as it was but for the first byte of each line of the host.
#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn the_hosts_lines_hashed_and_plain_are_made_comments_and_no_other_byte_changes() {
    let w = World::new("retire-known-hosts", LINUX_ARM64);
    let alias = w.key.operator_alias();
    let mine = public_key(&w, "mine");
    let theirs = public_key(&w, "theirs");
    // A hashed line for the host, as `ssh-keygen -H` writes it.
    let hashed_file = w.home.path().join("keys").join("hashed");
    fs::write(&hashed_file, format!("{alias} {mine}\n")).unwrap();
    let hash = [OsStr::new("-H"), OsStr::new("-f"), hashed_file.as_os_str()];
    assert!(keygen(&w, &hash).status.success());
    let hashed = fs::read_to_string(&hashed_file).unwrap();
    assert!(hashed.starts_with("|1|"), "The line is hashed");
    let hashed = format!("{}\r\n", hashed.trim_end());
    let plain = format!("{alias} {mine}\r\n");
    // Another platform's host of the same project, whose name begins with this one's.
    let other = format!("{alias}.linux-amd64 {theirs}\r\n# A person's own comment\r\n");
    let last = format!("{alias} {mine}");
    let text = [&hashed, &other, &plain, &other, &last]
        .map(String::as_str)
        .concat();
    fs::write(w.known_hosts(), &text).unwrap();
    assert_eq!(look_for(&w, &alias), Some(0));

    retire_with_no_stack(&w).unwrap();
    assert_eq!(
        fs::read_to_string(w.known_hosts()).unwrap(),
        [
            marked(&hashed),
            other.clone(),
            marked(&plain),
            other.clone(),
            marked(&last)
        ]
        .concat()
    );
    assert_eq!(look_for(&w, &alias), Some(1), "The host's key is gone");
    assert_eq!(look_for(&w, &format!("{alias}.linux-amd64")), Some(0));
    assert_eq!(beside_known_hosts(&w), Vec::<String>::new());
}

#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn another_hosts_line_keeps_its_line_end() {
    for end in ["\n", "\r\n"] {
        let w = World::new("retire-known-hosts-line-end", LINUX_ARM64);
        let alias = w.key.operator_alias();
        let mine = format!("{alias} {}{end}", public_key(&w, "mine"));
        let other = format!("agentspace-host.other {}{end}", public_key(&w, "theirs"));
        fs::write(w.known_hosts(), format!("{mine}{other}")).unwrap();

        retire_with_no_stack(&w).unwrap();
        assert_eq!(
            fs::read_to_string(w.known_hosts()).unwrap(),
            format!("{}{other}", marked(&mine)),
            "{end:?}"
        );
        assert_eq!(look_for(&w, &alias), Some(1));
        assert_eq!(look_for(&w, "agentspace-host.other"), Some(0));
    }
}

/// `ssh-keygen -F` finds a line a person marked `@cert-authority` or `@revoked` too. It holds no key ssh
/// accepted for the host, and `-R` left it as well.
#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn a_line_a_person_marked_is_left_beside_the_hosts_own() {
    let w = World::new("retire-known-hosts-marked", LINUX_ARM64);
    let alias = w.key.operator_alias();
    let key = public_key(&w, "mine");
    let persons = format!("@cert-authority {alias} {key}\n@revoked {alias} {key}\n");
    let mine = format!("{alias} {key}\n");
    fs::write(w.known_hosts(), format!("{persons}{mine}")).unwrap();
    retire_with_no_stack(&w).unwrap();
    assert_eq!(
        fs::read_to_string(w.known_hosts()).unwrap(),
        format!("{persons}{}", marked(&mine))
    );
    // With those two alone there is nothing to mark, and nothing was removed.
    w.write_hosts(&legacy_hosts());
    fs::write(w.known_hosts(), &persons).unwrap();
    let (result, lines) = w.retire(&HookAws::new(vec![]), &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        ["Host 'demo' has no record; there is nothing to retire."]
    );
    assert_eq!(fs::read_to_string(w.known_hosts()).unwrap(), persons);
}

#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn a_known_hosts_with_no_line_of_the_host_is_left_and_a_left_old_file_is_removed() {
    let w = World::new("retire-known-hosts-none", LINUX_ARM64);
    let other = format!("agentspace-host.other {}\n", public_key(&w, "theirs"));
    fs::write(w.known_hosts(), &other).unwrap();
    let old = w.known_hosts().with_file_name("known_hosts.old");
    fs::write(&old, b"from an ssh-keygen -R that a person ran").unwrap();
    retire_with_no_stack(&w).unwrap();
    assert_eq!(fs::read_to_string(w.known_hosts()).unwrap(), other);
    assert!(
        !old.exists(),
        "A known_hosts.old is removed, whoever left it"
    );
}

/// A run that ended between two marks: a rerun marks the line that is left. The next host of the same
/// name adds a line, and its `retire` marks that one alone.
#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn a_retire_ended_between_two_marks_is_finished_by_a_rerun() {
    let w = World::new("retire-known-hosts-part-way", LINUX_ARM64);
    let alias = w.key.operator_alias();
    let line = |name: &str| format!("{alias} {}\n", public_key(&w, name));
    let (first, second, third) = (line("first"), line("second"), line("third"));
    fs::write(w.known_hosts(), marked(&first) + &second).unwrap();
    retire_with_no_stack(&w).unwrap();
    let after = marked(&first) + &marked(&second);
    assert_eq!(fs::read_to_string(w.known_hosts()).unwrap(), after);
    assert_eq!(w.record(), None);

    fs::write(w.known_hosts(), after.clone() + &third).unwrap();
    let (result, lines) = w.retire(&HookAws::new(vec![]), &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        ["Host 'demo' had no record; removed the laptop files it left."],
        "A mark is a removal"
    );
    assert_eq!(
        fs::read_to_string(w.known_hosts()).unwrap(),
        after + &marked(&third)
    );
    // With every line marked already there is nothing left to do.
    let (result, lines) = w.retire(&HookAws::new(vec![]), &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        ["Host 'demo' has no record; there is nothing to retire."]
    );
}

#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn a_known_hosts_that_cannot_be_opened_fails_retire_and_a_rerun_finishes() {
    let w = World::new("retire-known-hosts-stuck", LINUX_ARM64);
    w.make_laptop_files();
    // A folder at its path, which no wait helps.
    fs::create_dir_all(w.known_hosts()).unwrap();
    let message = retire_with_no_stack(&w).unwrap_err().message;
    let head = format!(
        "agentspace: Could not remove the host key of 'agentspace-host.demo' from {}: ",
        w.known_hosts().display()
    );
    let why = message.strip_prefix(&head).expect("The failure's own form");
    assert_eq!(why, "it is not a file");
    assert!(w.record().is_some(), "The record is kept");
    assert!(w.folder().join("id_ed25519").exists());

    fs::remove_dir(w.known_hosts()).unwrap();
    let line = format!("agentspace-host.demo {}\n", public_key(&w, "mine"));
    fs::write(w.known_hosts(), &line).unwrap();
    retire_with_no_stack(&w).unwrap();
    assert_eq!(fs::read_to_string(w.known_hosts()).unwrap(), marked(&line));
    assert_eq!(w.left(), Vec::<PathBuf>::new());
    assert_eq!(w.record(), None);
}

/// #0628: eight hosts of one home retired at once, while ssh adds other hosts' keys. Each comes to the
/// known-hosts file together with the others, held back at its last AWS call until all are there.
#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn eight_retires_at_once_all_end_well_and_no_line_of_another_host_is_lost() {
    const RETIRES: usize = 8;
    let w = World::new("retire-eight", LINUX_ARM64);
    let keys: Vec<HostKey> = (0..RETIRES)
        .map(|n| HostKey::new(format!("demo{n}"), LINUX_ARM64))
        .collect();
    let mut hosts = legacy_hosts();
    hosts
        .hosts
        .extend(keys.iter().map(|k| Host::new(k, HostState::Ready)));
    w.write_hosts(&hosts);
    let key = public_key(&w, "any");
    let mut before = Vec::new();
    for (n, k) in keys.iter().enumerate() {
        for kept in 0..4 {
            before.push(format!("agentspace-host.kept{n}-{kept} {key}\r\n"));
        }
        before.push(format!("{} {key}\n", k.operator_alias()));
    }
    fs::write(w.known_hosts(), before.concat()).unwrap();
    fs::write(w.known_hosts().with_file_name("known_hosts.old"), b"x").unwrap();

    let there = AtomicUsize::new(0);
    let done = AtomicBool::new(false);
    let added = std::thread::scope(|s| {
        let retires: Vec<_> = keys
            .iter()
            .map(|k| {
                let (w, there) = (&w, &there);
                s.spawn(move || {
                    let aws = HookAws::hooked(
                        vec![gone()],
                        Box::new(|call| {
                            if call.contains("describe-stacks") {
                                there.fetch_add(1, Ordering::SeqCst);
                                // One that failed before this MUST NOT hang the others.
                                let from = Instant::now();
                                while there.load(Ordering::SeqCst) < RETIRES
                                    && from.elapsed() < Duration::from_secs(30)
                                {
                                    std::thread::sleep(Duration::from_millis(1));
                                }
                            }
                        }),
                    );
                    let reach = crate::testing::FakeReach::default();
                    w.retire_host(k, &aws, &TestClock::default(), false, &reach)
                        .0
                        .map_err(|f| f.message)
                })
            })
            .collect();
        let ssh = s.spawn(|| {
            use std::io::Write;
            let mut added = Vec::new();
            while !done.load(Ordering::SeqCst) {
                let line = format!("agentspace-host.new{} {key}\n", added.len());
                // On Windows it cannot be opened while an `ssh-keygen` reads it.
                let from = std::time::Instant::now();
                let mut file = loop {
                    let opened = fs::OpenOptions::new().append(true).open(w.known_hosts());
                    if let Ok(file) = opened {
                        break file;
                    }
                    assert!(from.elapsed().as_secs() < 60, "The file is let go of");
                    std::thread::yield_now();
                };
                file.write_all(line.as_bytes()).unwrap();
                drop(file); // As ssh closes it at once: nobody reads the file while it is open to write.
                added.push(line);
                std::thread::sleep(Duration::from_millis(1));
            }
            added
        });
        let ends: Vec<_> = retires.into_iter().map(|r| r.join().unwrap()).collect();
        done.store(true, Ordering::SeqCst);
        assert_eq!(ends, vec![Ok(()); RETIRES]);
        ssh.join().unwrap()
    });
    assert_eq!(
        there.load(Ordering::SeqCst),
        RETIRES,
        "All were there at once"
    );
    let after: Vec<String> = before
        .into_iter()
        .map(|l| {
            let mine = keys
                .iter()
                .any(|k| l.starts_with(&format!("{} ", k.operator_alias())));
            if mine { marked(&l) } else { l }
        })
        .chain(added)
        .collect();
    assert!(
        fs::read_to_string(w.known_hosts()).unwrap() == after.concat(),
        "Every other line is there, whole and in its place"
    );
    assert_eq!(beside_known_hosts(&w), Vec::<String>::new());
    assert_eq!(w.hosts(), legacy_hosts());
}

#[test]
fn a_missing_known_hosts_starts_no_program_and_is_not_made() {
    // The system folder names no ssh-keygen, so any start would fail the retire.
    let mut w = World::new("retire-known-hosts-missing", LINUX_ARM64);
    w.ctx.system_root = w.home.path().join("no system folder");
    let aws = HookAws::new(vec![gone()]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert!(!w.known_hosts().exists());
}

#[test]
#[cfg_attr(unix, ignore = "Starts programs; see this section's head")]
fn an_ssh_keygen_that_fails_fails_retire_with_its_output() {
    let mut w = World::new("retire-known-hosts-fails", LINUX_ARM64);
    fs::write(w.known_hosts(), b"").unwrap();
    w.ctx.system_root = w.home.path().join("no system folder");
    let aws = HookAws::new(vec![gone()]);
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    let message = result.unwrap_err().message;
    assert!(
        message.starts_with(&format!(
            "agentspace: Could not remove the host key of 'agentspace-host.demo' from {}: ",
            w.known_hosts().display()
        )),
        "{message}"
    );
    assert!(w.record().is_some(), "The record is kept");
}

// ---- What is not agentspace's is left (pin P20) --------------------------------------------------

#[test]
fn an_alias_that_is_not_agentspaces_and_a_persons_file_are_left_with_left_lines() {
    let w = World::new("retire-left", LINUX_ARM64);
    w.make_laptop_files();
    fs::write(
        w.alias(),
        b"# a person's own alias\nHost agentspace-host.demo\n",
    )
    .unwrap();
    fs::write(
        w.alias_temp(),
        b"# agentspace host other; written by agentspace\n",
    )
    .unwrap();
    let persons = w.folder().join("notes.txt");
    fs::write(&persons, b"mine").unwrap();
    let aws = HookAws::new(vec![gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        vec![
            "Stack 'agentspace-host-demo' does not exist; removing the host's record and laptop files.".to_string(),
            format!("Left {}: it is not agentspace's alias for 'demo'.", w.alias().display()),
            format!("Left {}: it is not agentspace's alias for 'demo'.", w.alias_temp().display()),
            format!("Left {}: it holds files that are not agentspace's.", w.folder().display()),
            "Retired 'demo': its stack 'agentspace-host-demo', its record and its laptop files are gone.".to_string(),
        ]
    );
    assert_eq!(
        fs::read(w.alias()).unwrap(),
        b"# a person's own alias\nHost agentspace-host.demo\n"
    );
    assert_eq!(fs::read(&persons).unwrap(), b"mine");
    assert!(!w.folder().join("id_ed25519").exists());
    assert!(!w.lock_file().exists());
    assert_eq!(w.record(), None);
}

/// A copy of the host's install warnings that a killed provisioning run or a failed removal left
/// (D138 S1, ruled a third time for #0350) is agentspace's file, not a person's: `retire` removes
/// it and then the folder, and prints no line that the folder holds files not agentspace's.
#[test]
fn a_leftover_install_warnings_copy_is_removed_and_its_folder_with_it() {
    let w = World::new("retire-install-warnings", LINUX_ARM64);
    w.make_laptop_files();
    let copy = w.folder().join("install-warnings");
    fs::write(&copy, b"install.sh: warning: left by a killed run\n").unwrap();
    let aws = HookAws::new(vec![gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        vec![
            "Stack 'agentspace-host-demo' does not exist; removing the host's record and laptop files.".to_string(),
            "Retired 'demo': its stack 'agentspace-host-demo', its record and its laptop files are gone.".to_string(),
        ]
    );
    assert!(!copy.exists(), "The leftover copy is removed");
    assert!(!w.folder().exists(), "The folder is removed whole");
    assert_eq!(w.left(), Vec::<PathBuf>::new());
    assert_eq!(w.record(), None);
}

/// The note a run AWS refused left (D195 R4) is agentspace's file too, and goes with the folder.
#[test]
fn a_run_refused_note_is_removed_and_its_folder_with_it() {
    let w = World::new("retire-run-refused", LINUX_ARM64);
    w.make_laptop_files();
    agentspace_hosts::write_run_note(
        &w.ctx.home,
        &w.key,
        agentspace_hosts::SetupCause::Refused,
        1_795_075_954,
    )
    .unwrap();
    let note = agentspace_hosts::host_run_refused_path_keyed(&w.ctx.home, &w.key);
    assert!(note.exists());
    let aws = HookAws::new(vec![gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(lines.len(), 2, "No line of files that are not agentspace's");
    assert!(!note.exists() && !w.folder().exists());
    assert_eq!(w.record(), None);
}

#[test]
fn a_folder_at_the_alias_is_left_and_never_followed() {
    let w = World::new("retire-left-folder", LINUX_ARM64);
    fs::create_dir_all(w.alias()).unwrap();
    fs::write(w.alias().join("inside"), w.alias_bytes()).unwrap();
    let aws = HookAws::new(vec![gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert!(lines.contains(&format!(
        "Left {}: it is not agentspace's alias for 'demo'.",
        w.alias().display()
    )));
    assert!(w.alias().join("inside").is_file());
}

/// Windows alone refuses the removal of a file that is held.
#[cfg(windows)]
#[test]
fn a_lock_file_another_program_holds_by_step_11_is_left_with_its_folder() {
    // Pin P17: a remove of a lock file a new run holds fails rather than going delete-pending,
    // since the lock is opened with no FILE_SHARE_DELETE (agentspace-hosts, sys.rs).
    let w = World::new("retire-step-11", LINUX_ARM64);
    let held = agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &w.key)
        .unwrap()
        .unwrap();
    let say = FakeSay::new(false);
    let reach = crate::testing::FakeReach::default();
    let remote = FakeRemote::new(0);
    let aws = HookAws::new(vec![]);
    let clock = TestClock::default();
    let parts = Parts {
        ctx: &w.ctx,
        ca_env: &CaEnv::default(),
        say: &say,
        report: &say,
        aws: &aws,
        remote: &remote,
        clock: &clock,
        reach: &reach,
    };
    let mut tally = Tally::default();
    release_and_remove_the_lock(&parts, &w.key, None, true, &mut tally).unwrap();
    assert_eq!(
        say.lines(),
        vec![format!(
            "Left {}: a provisioning run or deploy for 'demo' holds it.",
            w.lock_file().display()
        )]
    );
    assert!(w.lock_file().is_file() && w.folder().is_dir());
    assert!(
        agentspace_hosts::run_is_running_keyed(&w.ctx.home, &w.key).unwrap(),
        "The holder still holds it"
    );
    drop(held);
}

// ---- A host with no record (pin P8) ---------------------------------------------------------------

#[test]
fn a_host_with_no_record_has_nothing_to_retire_and_nothing_is_written() {
    let w = World::new("retire-no-record", LINUX_ARM64);
    fs::remove_file(hosts_path(&w.ctx.home)).unwrap();
    let aws = HookAws::new(vec![]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines,
        vec!["Host 'demo' has no record; there is nothing to retire.".to_string()]
    );
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert!(
        !hosts_path(&w.ctx.home).exists(),
        "The registry is not written"
    );
    assert!(!w.folder().exists(), "No folder is made");
}

#[test]
fn a_host_with_no_record_has_its_leftover_files_removed() {
    let w = World::new("retire-no-record-files", WINDOWS);
    w.write_hosts(&legacy_hosts());
    w.make_laptop_files();
    let hosts = w.hosts_bytes();
    let aws = HookAws::new(vec![]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    assert_eq!(
        lines[0],
        "Host 'demo.windows-amd64' had no record; removed the laptop files it left."
    );
    assert_eq!(lines[1..], tailscale_lines(&w.key));
    assert_eq!(aws.calls(), Vec::<String>::new());
    assert_eq!(w.left(), Vec::<PathBuf>::new());
    assert_eq!(w.hosts_bytes(), hosts, "The registry is not written");
}

/// A run that failed before its log was open leaves only its note and the empty `provision.lock` it
/// held to write it (#0529, D197 W1). `retire` removes both, and the folder, which is then empty,
/// whether the host has a record or none.
#[test]
fn a_folder_of_only_the_lock_file_and_a_note_goes_whole() {
    for recorded in [true, false] {
        let w = World::new("retire-lock-and-note", LINUX_ARM64);
        if !recorded {
            w.write_hosts(&legacy_hosts());
        }
        drop(hold(&w));
        let cause = agentspace_hosts::SetupCause::Unreadable;
        agentspace_hosts::write_run_note(&w.ctx.home, &w.key, cause, 1_795_075_954).unwrap();
        assert_eq!(fs::read_dir(w.folder()).unwrap().count(), 2);
        let aws = HookAws::new(if recorded { vec![gone()] } else { vec![] });
        let (result, _) = w.retire(&aws, &TestClock::default(), false);
        result.unwrap();
        assert!(!w.folder().exists(), "Recorded: {recorded}");
    }
}

// ---- -Quiet (pin P20) -----------------------------------------------------------------------------

#[test]
fn quiet_hides_every_line_but_a_failure() {
    let w = World::new("retire-quiet", LINUX_ARM64);
    w.make_laptop_files();
    fs::write(w.alias(), b"# a person's\n").unwrap();
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), true);
    result.unwrap();
    assert_eq!(
        lines,
        Vec::<String>::new(),
        "No progress, Left or last line"
    );
    assert_eq!(w.record(), None);

    let w = World::new("retire-quiet-fails", LINUX_ARM64);
    let aws = HookAws::new(vec![
        status("CREATE_COMPLETE"),
        deleted(),
        status("DELETE_FAILED"),
    ]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), true);
    assert!(result.unwrap_err().message.contains("is DELETE_FAILED"));
    assert_eq!(lines, Vec::<String>::new());
}

// ---- The program: its streams and exit codes (pin P10) ------------------------------------------

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_program_writes_nothing_to_stdout_and_exits_0_or_1() {
    let home = TempHome::new("retire-program");
    let profile = home.path().join("profile");
    let missing = home.path().join("no-such-program");
    let root = real_system_root(&home);
    let vars: Vec<(&str, OsString)> = vec![
        ("USERPROFILE", profile.clone().into_os_string()),
        ("SystemRoot", root.into_os_string()),
        ("AGENTSPACE_AWS_CMD", missing.into_os_string()),
    ];
    let lookup = move |name: &str| {
        vars.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    };
    let go = |words: &[&str]| {
        let args: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        let mut out = Vec::new();
        let err = Capture::default();
        let code = crate::run(&args, &lookup, &mut out, Box::new(err.clone()));
        let err = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
        (code, out, err)
    };
    let (code, out, err) = go(&["retire", "-Host", "demo", "-Confirm", "demo"]);
    assert_eq!(
        (code, out.as_slice(), err.as_str()),
        (
            0,
            &b""[..],
            "Host 'demo' has no record; there is nothing to retire.\n"
        )
    );
    let (code, out, err) = go(&["retire", "-Host", "demo", "-Confirm", "demo", "-Quiet"]);
    assert_eq!((code, out.as_slice(), err.as_str()), (0, &b""[..], ""));
    // D128: swimcoach is refused by no name; with no record there is nothing to retire.
    let (code, out, err) = go(&["retire", "-Host", "swimcoach", "-Confirm", "swimcoach"]);
    assert_eq!(
        (code, out.as_slice(), err.as_str()),
        (
            0,
            &b""[..],
            "Host 'swimcoach' has no record; there is nothing to retire.\n"
        )
    );
    assert!(
        !profile.join(".agentspace").exists(),
        "Nothing is written for a host with no record"
    );
}

// ---- Pin P16: a lease made while the stack is deleted --------------------------------------------

/// A detached start that starts nothing, and counts.
#[cfg(windows)]
#[derive(Default)]
struct CountingStart(Mutex<usize>);

#[cfg(windows)]
impl agentspace_detach::Detach for CountingStart {
    fn start(
        &self,
        _program: &Path,
        _args: &[&str],
        _cwd: &Path,
        _env: &[(&str, &OsStr)],
    ) -> Result<(), String> {
        *self.0.lock().unwrap() += 1;
        Ok(())
    }
}

/// Windows alone has the access rules the throwaway CA is made with.
#[cfg(windows)]
#[test]
fn a_lease_created_while_the_stack_is_deleted_answers_pending_never_ready() {
    use agentspace_driver_api::{Driver, PlaceRequest, Placed};
    let w = World::new("retire-p16", LINUX_ARM64);
    // The throwaway CA, made by the operator's own `ca` in process, as the driver's tests make it.
    let ca_env = CaEnv {
        user_name: Some("someone".to_string()),
        computer_name: Some("EXAMPLEPC".to_string()),
        ..CaEnv::default()
    };
    agentspace_ca::ca(&w.ctx, &ca_env, &FakeSay::new(true)).expect("The throwaway CA is made");
    let bin = w.home.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in [
        "agentspace.exe",
        "agentspace-operator.exe",
        "agentspace-ssh-proxy.exe",
    ] {
        fs::write(bin.join(name), b"").unwrap();
    }
    let driver_ctx = agentspace_driver_api::Context {
        home: w.ctx.home.clone(),
        ssh_dir: w.ssh_dir(),
        proxy_override: None,
        system_root: Some(w.ctx.system_root.to_string_lossy().into_owned()),
        own_exe: bin.join("agentspace.exe"),
        state_dir: w.state_dir(),
        operator_program: Some(bin.join("agentspace-operator.exe")),
        state_dir_env: None,
        ssh_dir_env: None,
    };
    let start = Arc::new(CountingStart::default());
    let driver = agentspace_driver_ec2::Ec2Driver::with_detach(start.clone())
        .with_walk_under(w.home.path().join("no clients"));
    // Without retire, this lease's size meets the record's type exactly: row 3, `ready`.
    assert_eq!(
        w.record().unwrap().instance_type.as_deref(),
        Some("m9g.xlarge")
    );

    let placed = RefCell::new(None);
    let checks = Cell::new(0);
    let aws = HookAws::hooked(
        vec![
            status("CREATE_COMPLETE"),
            deleted(),
            status("DELETE_IN_PROGRESS"),
            gone(),
        ],
        Box::new(|call| {
            if call.contains("describe-stacks") {
                checks.set(checks.get() + 1);
            }
            // The wait's first check: the stack is being deleted. A `create` takes the lease
            // state lock, as the lease CLI does, and places the lease under it.
            if checks.get() == 2 && placed.borrow().is_none() {
                let held = agentspace_state::lock(&driver_ctx.state_dir)
                    .expect("retire released the lease state lock");
                let request = PlaceRequest {
                    id: "00000000-0000-4000-8000-0000000000a1",
                    project: PROJECT,
                    platform: LINUX_ARM64,
                    host: None,
                    profile: "agent-linux",
                    size: "m",
                    ttl_seconds: 3600,
                    gpu: None,
                    class: None,
                    memory_gib: None,
                    disks: &[],
                    fast_scratch: false,
                };
                *placed.borrow_mut() = Some(driver.place(&driver_ctx, &request));
                drop(held);
            }
        }),
    );
    let (result, _) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    match placed.borrow_mut().take() {
        Some(Ok(Placed::Pending)) => {}
        other => panic!("A lease created mid-delete MUST answer pending, never ready: {other:?}"),
    }
    assert_eq!(
        *start.0.lock().unwrap(),
        0,
        "Its run is not started: provision.lock is held"
    );
    assert_eq!(w.record(), None, "Once retire ends, the record is gone");
}

/// swimcoach's ordinary record alone, `agentspace-host-swimcoach` (D128).
fn legacy_hosts() -> agentspace_hosts::Hosts {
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

include!("named_host_tests.rs");

/// Three hosts share a project and the original Linux host has a live lease.
fn retire_world() -> World {
    let mut w = World::new("retire-named", LINUX_ARM64);
    let desktop = HostKey::new(PROJECT, WINDOWS);
    let build = HostKey::named(PROJECT, LINUX_ARM64, "build");
    let mut target = Host::new(&build, HostState::Ready);
    target.instance_type = Some("m9g.2xlarge".into());
    w.write_hosts(&Hosts {
        hosts: vec![
            w.record().unwrap(),
            target,
            Host::new(&desktop, HostState::Ready),
        ],
    });
    w.write_leases(&[lease(
        "ready",
        LINUX_ARM64,
        PROJECT,
        Some(agentspace_state::now() + 900),
    )]);
    for key in [HostKey::linux_arm64(PROJECT), desktop, build] {
        w.key = key;
        w.make_laptop_files();
    }
    w
}

#[test]
fn named_host_retire() {
    let mut w = retire_world();
    let mut kept = w.hosts();
    let removed = kept.hosts.remove(1);
    // D104 P9. Even the retired host's holder record and log belong to the keeper.
    let holders: Vec<_> = w
        .hosts()
        .hosts
        .into_iter()
        .flat_map(|host| {
            let name = host.key().host_name();
            [
                w.state_dir().join(format!("board-holder.{name}.json")),
                w.state_dir().join(format!("board-holder-ssh.{name}.log")),
            ]
        })
        .collect();
    for path in &holders {
        fs::write(path, b"keeper").unwrap();
    }
    let aws = HookAws::new(vec![status("CREATE_COMPLETE"), deleted(), gone()]);
    let (result, lines) = w.retire(&aws, &TestClock::default(), false);
    result.unwrap();
    let calls = aws.calls();
    assert_eq!(calls.len(), 6);
    assert!(calls[0].starts_with(&disk_read(LINUX_ARM64)));
    let describe = "cloudformation describe-stacks --stack-name agentspace-host-demo--build";
    assert_eq!(
        &calls[1..4],
        [
            describe,
            "cloudformation delete-stack --stack-name agentspace-host-demo--build",
            describe,
        ]
    );
    assert_eq!(calls[4], boot_volumes(&w.key));
    assert_eq!(calls[5], boot_snapshots(&w.key));
    assert_eq!(lines, the_retire_lines(&w, &removed.stack));
    assert!(w.left().is_empty());
    assert!(w.hosts() == kept);
    for path in holders {
        assert_eq!(fs::read(path).unwrap(), b"keeper");
    }
    for host in kept.hosts {
        w.key = host.key();
        for path in w.folder_files() {
            assert_eq!(fs::read(path).unwrap(), b"x");
        }
        assert!(fs::read(w.alias()).unwrap() == w.alias_bytes());
        assert!(fs::read(w.alias_temp()).unwrap() == w.alias_bytes());
    }
}

#[test]
#[cfg_attr(
    unix,
    ignore = "Starts ssh-keygen, so runs alone with the other known_hosts tests"
)]
fn named_host_retire_marks_only_its_own_key() {
    let w = retire_world();
    let public = public_key(&w, "throwaway");
    let lines: Vec<_> = w
        .hosts()
        .hosts
        .iter()
        .map(|h| format!("{} {public}\n", h.key().operator_alias()))
        .collect();
    fs::write(w.known_hosts(), lines.concat()).unwrap();
    retire_with_no_stack(&w).unwrap();
    let expected = format!("{}{}{}", lines[0], marked(&lines[1]), lines[2]);
    assert!(fs::read_to_string(w.known_hosts()).unwrap() == expected);
}
