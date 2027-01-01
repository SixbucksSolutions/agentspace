//! What `provision` does once its run has ended and let its `provision.lock` go: it stops a host that no
//! lease wants, as `down -Unleased` does (docs/operator.md, provision and down; D252 A9; E1.20-T01-S04,
//! #0681).
//!
//! In process, over the seams the operator gives a test. The run is a stand-in that holds the host's real
//! `provision.lock` for its life, or agentspace-sync's own. Every path is in a throwaway folder, and
//! nothing here reads the process's environment.
//!
//! **No test here MAY start a program.** On Unix a child keeps a duplicate of every lock file that is open
//! as it is forked, until it is another program, and a lock that was let go in that moment reads as held.
//!
//! Each plant `ne1` to `ne5` (conformance/operator/plants/README.md) fails the tests its row names.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

mod common;

use std::cell::{Cell, RefCell};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use agentspace_operator::{
    Aws, CaEnv, CallerFailure, Clock, Context, Failure, HostKey, Parsed, Parts, Reach, Remote, Say,
    dispatch, parse,
};
use agentspace_operator_api::{AwsError, Call};
use serde_json::{Value, json};

const PROJECT: &str = "example";
const ID: &str = "i-0123456789abcdef0";
const AMD64_ID: &str = "i-0fedcba9876543210";
const RUN_FAILED: &str = "agentspace: The stand-in run failed.";
const STOPPED: [&str; 2] = [
    "No lease is live for 'example', so it is stopped.",
    "Stopping i-0123456789abcdef0.",
];
const HELD_LOGGED: &str =
    "host=example stop not made reason=a provisioning run or deploy for 'example' is running";

// ---- The stand-ins ----

/// How the run ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Run {
    Good,
    Bad,
    /// agentspace-sync's own run, which the AWS stand-in fails at its deploy step.
    Real,
}

/// A run that holds its host's real `provision.lock` until it returns, as agentspace-sync's does.
struct Runs {
    how: Run,
    state_dir: PathBuf,
    /// Whether a run is under way.
    inside: Cell<bool>,
    ran: Cell<u32>,
    /// Holds the host's `provision.lock` from the moment the run has let it go, when there is one.
    next: Option<Looker>,
}

/// The `provision.lock` as a program that only looks holds it, shared with the clock that lets it go.
type Looker = Rc<RefCell<Option<agentspace_hosts::RunLock>>>;

impl Reach for Runs {
    fn lease_state_dir(&self, _: &Context) -> PathBuf {
        self.state_dir.clone()
    }

    fn provision_keyed(
        &self,
        ctx: &Context,
        env: &CaEnv,
        key: &HostKey,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.ran.set(self.ran.get() + 1);
        self.inside.set(true);
        let ended = if self.how == Run::Real {
            let no_checkout = ctx.home.join("no-checkout");
            agentspace_sync::Seams::real_except_go(&|| None, no_checkout, |seams| {
                agentspace_sync::provision_keyed_using(ctx, env, key, say, aws, remote, seams)
            })
        } else {
            let _run_lock = agentspace_hosts::try_run_lock_keyed(&ctx.home, key)
                .unwrap()
                .expect("Nothing else holds the lock as the run starts");
            match self.how {
                Run::Good => Ok(()),
                Run::Bad | Run::Real => Err(failed(RUN_FAILED)),
            }
        };
        self.inside.set(false);
        if let Some(next) = &self.next {
            *next.borrow_mut() = agentspace_hosts::try_run_lock_keyed(&ctx.home, key).unwrap();
            assert!(next.borrow().is_some(), "The run has let the lock go");
        }
        ended
    }

    // `provision` reaches nothing below.
    fn push(&self, _: &Context, _: &dyn Say, _: &str, _: &str, _: &str) {
        unreachable!("A push")
    }
    fn ca(&self, _: &Context, _: &CaEnv, _: &dyn Say) -> Result<(), Failure> {
        unreachable!("A ca")
    }
    fn access(&self, _: &Context, _: &CaEnv, _: &str) -> Result<(), Failure> {
        unreachable!("An access: the stop after a run signs nothing")
    }
    fn sync(
        &self,
        _: &Context,
        _: &CaEnv,
        _: &str,
        _: &dyn Say,
        _: &dyn Aws,
        _: &dyn Remote,
    ) -> Result<(), Failure> {
        unreachable!("A sync")
    }
    fn sync_all(
        &self,
        _: &Context,
        _: &CaEnv,
        _: &dyn Say,
        _: &dyn Aws,
        _: &dyn Remote,
    ) -> Result<(), Failure> {
        unreachable!("A sync -All")
    }
    fn deploy(
        &self,
        _: &Context,
        _: &CaEnv,
        _: &str,
        _: Option<&str>,
        _: &dyn Say,
        _: &dyn Aws,
        _: &dyn Remote,
    ) -> Result<(), Failure> {
        unreachable!("A deploy")
    }
    fn bootstrap(
        &self,
        _: &Context,
        _: &CaEnv,
        _: &str,
        _: &dyn Say,
        _: &dyn Aws,
        _: &dyn Remote,
    ) -> Result<(), Failure> {
        unreachable!("A bootstrap")
    }
    fn provision(
        &self,
        _: &Context,
        _: &CaEnv,
        _: &str,
        _: &dyn Say,
        _: &dyn Aws,
        _: &dyn Remote,
    ) -> Result<(), Failure> {
        unreachable!("The run is asked for by its host's key")
    }
}

fn failed(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        caller: CallerFailure::Same,
    }
}

/// An AWS CLI that fails every call but the stop, which it answers as `stop` says. It records each call,
/// and at the stop what is held.
struct FakeAws<'a> {
    home: &'a Path,
    runs: &'a Runs,
    stop: Result<(), &'a str>,
    /// The stack's status once the run has ended, or `None` for a read that fails.
    stack: Option<&'a str>,
    calls: RefCell<Vec<String>>,
}

impl Aws for FakeAws<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let name = format!("{} {}", call.service, call.operation);
        if name != "ec2 stop-instances" {
            let is_after = name == "cloudformation describe-stacks" && !self.runs.inside.get();
            self.calls.borrow_mut().push(name);
            if let Some(status) = self.stack.filter(|_| is_after) {
                let outputs = json!([{"OutputKey": "InstanceId", "OutputValue": ID}]);
                return Ok(json!({"Stacks": [{"StackStatus": status, "Outputs": outputs}]}));
            }
            return Err(AwsError::Failed("Refused by the test.".to_string()));
        }
        let id = call.args.last().copied().unwrap_or_default();
        self.calls.borrow_mut().push(format!("{name} {id}"));
        assert!(!self.runs.inside.get(), "The stop is after the run");
        let platform = if id == AMD64_ID {
            "linux/amd64"
        } else {
            "linux/arm64"
        };
        let key = HostKey::new(PROJECT, platform);
        assert!(
            agentspace_hosts::try_run_lock_keyed(self.home, &key)
                .unwrap()
                .is_none(),
            "The host's provision.lock is held until the stop is answered"
        );
        self.stop
            .map(|()| json!({}))
            .map_err(|why| AwsError::Failed(why.to_string()))
    }
}

struct NoRemote;

impl Remote for NoRemote {
    fn ssh(&self, _: &[&str], _: Option<&str>) -> Result<i32, Failure> {
        unreachable!("An ssh")
    }
    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        unreachable!("An scp")
    }
}

/// The system's time, and `reading` set at each look at it. The stop looks once, as it reads the leases
/// under the lease state lock.
#[derive(Default)]
struct Looks {
    reading: AtomicBool,
}

impl Clock for Looks {
    fn now(&self) -> Duration {
        Duration::ZERO
    }
    fn utc_now(&self) -> SystemTime {
        self.reading.store(true, Ordering::SeqCst);
        SystemTime::now()
    }
    fn sleep(&self, _: Duration) {}
}

// ---- The rig ----

/// A throwaway home with a record of the project's `linux/arm64` and `linux/amd64` hosts.
struct Rig {
    folder: tempfile::TempDir,
    state_dir: PathBuf,
    /// What EC2 answers a stop.
    stop: Result<(), &'static str>,
    /// What the host's stack is in once the run has ended.
    stack: Option<&'static str>,
    next: Option<Looker>,
}

/// What a command left.
struct Left {
    ended: Result<(), Failure>,
    calls: Vec<String>,
    stderr: Vec<String>,
}

impl Rig {
    fn new(leases: &[Value]) -> Rig {
        let folder = tempfile::tempdir().unwrap();
        let rig = Rig {
            state_dir: folder.path().join("home/.agentspace"),
            folder,
            stop: Ok(()),
            stack: Some("UPDATE_ROLLBACK_COMPLETE"),
            next: None,
        };
        let host = |platform: &str, id: &str| {
            let key = HostKey::new(PROJECT, platform);
            let mut host = json!({"project": PROJECT, "stack": key.stack_name(), "state": "ready", "instance_id": id});
            if !key.is_linux_arm64() {
                host["platform"] = json!(platform);
            }
            host
        };
        let hosts = [host("linux/arm64", ID), host("linux/amd64", AMD64_ID)];
        rig.write(
            ".agentspace/hosts.json",
            &json!({"version": 0, "hosts": hosts}),
        );
        rig.write(
            ".agentspace/leases.json",
            &json!({"version": 0, "leases": leases}),
        );
        rig
    }

    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    fn write(&self, name: &str, value: &Value) {
        let path = self.home().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("{value}\n")).unwrap();
    }

    /// The program's command `line`, whose run, if any, ends as `how` says.
    fn command(&self, how: Run, line: &str, clock: &dyn Clock) -> Left {
        let args: Vec<String> = line.split(' ').map(str::to_string).collect();
        let Parsed::Run(request) = parse(&args) else {
            panic!("The line is a command: {line}");
        };
        let ctx = Context {
            home: self.home(),
            local_app_data: None,
            system_root: self.folder.path().join("root"),
            nested: false,
        };
        let runs = Runs {
            how,
            state_dir: self.state_dir.clone(),
            inside: Cell::new(false),
            ran: Cell::new(0),
            next: self.next.clone(),
        };
        let aws = FakeAws {
            home: &ctx.home,
            runs: &runs,
            stop: self.stop,
            stack: self.stack,
            calls: RefCell::default(),
        };
        let (say, stderr) = common::person(request.quiet);
        let parts = Parts {
            ctx: &ctx,
            ca_env: &CaEnv::default(),
            say: &say,
            report: &say,
            aws: &aws,
            remote: &NoRemote,
            clock,
            reach: &runs,
        };
        let ended = dispatch(&request, &parts).map(|outcome| assert_eq!(outcome.exit_code(), 0));
        assert_eq!(runs.ran.get(), u32::from(line.starts_with("provision")));
        Left {
            ended,
            calls: aws.calls.take(),
            stderr: stderr.text().lines().map(str::to_string).collect(),
        }
    }

    fn provision(&self, how: Run) -> Left {
        self.command(how, "provision -Host example", &Looks::default())
    }

    /// The lines of `release.log`, each without its time.
    fn logged(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.state_dir.join("release.log")).unwrap_or_default();
        text.lines()
            .map(|line| line.split_once(' ').expect("A time first").1.to_string())
            .collect()
    }
}

/// How the run ended is the command's own end.
fn ended_as(how: Run, left: &Left) {
    match how {
        Run::Good => assert_eq!(left.ended, Ok(())),
        _ => assert_eq!(left.ended, Err(failed(RUN_FAILED))),
    }
}

/// A lease of `project` on `platform` in `state`, a `ready` one live for ten minutes yet.
fn lease(project: &str, platform: &str, state: &str) -> Value {
    let now = agentspace_state::now();
    let mut lease = json!({
        "id": "5eedc0de-0000-4000-8000-000000000001",
        "project": project,
        "state": state,
        "platform": platform,
        "profile": "agent-linux",
        "size": "m",
        "ttl_seconds": 3600,
        "created_at": agentspace_state::format_time(now - 60),
        "driver": "ec2",
    });
    if state != "pending" {
        lease["expires_at"] = json!(agentspace_state::format_time(now + 600));
    }
    if state == "ready" {
        lease["ssh"] =
            json!({"host_alias": format!("agentspace-{project}-feed0001"), "user": "ubuntu"});
    }
    if state == "released" {
        lease["released_at"] = json!(agentspace_state::format_time(now - 5));
    }
    lease
}

fn stop_of(id: &str) -> Vec<String> {
    vec![format!("ec2 stop-instances {id}")]
}

// ---- The tests ----

#[test]
fn a_run_that_ends_with_no_live_lease_stops_its_host_once_its_lock_is_free() {
    for how in [Run::Good, Run::Bad] {
        for leases in [
            vec![],
            // The one that a release in the run's last second leaves.
            vec![lease(PROJECT, "linux/arm64", "released")],
        ] {
            let rig = Rig::new(&leases);
            let left = rig.provision(how);
            ended_as(how, &left);
            assert_eq!(left.calls, stop_of(ID), "{how:?}");
            assert_eq!(left.stderr, STOPPED, "{how:?}");
            assert_eq!(rig.logged(), ["host=example stop accepted"], "{how:?}");
            let key = HostKey::linux_arm64(PROJECT);
            let after = agentspace_hosts::try_run_lock_keyed(&rig.home(), &key).unwrap();
            assert!(after.is_some(), "{how:?}: The lock is free at the end");
        }
    }
}

#[test]
fn a_run_that_ends_beside_a_live_lease_stops_nothing_and_says_and_logs_nothing() {
    for how in [Run::Good, Run::Bad] {
        for state in ["ready", "pending"] {
            let rig = Rig::new(&[lease(PROJECT, "linux/arm64", state)]);
            let left = rig.provision(how);
            ended_as(how, &left);
            assert_eq!(left.calls, Vec::<String>::new(), "{how:?}, {state}");
            assert_eq!(left.stderr, Vec::<String>::new(), "{how:?}, {state}");
            assert_eq!(rig.logged(), Vec::<String>::new(), "{how:?}, {state}");
        }
    }
}

#[test]
fn a_lease_of_another_project_or_platform_holds_no_host_of_the_run() {
    for other in [
        lease("other", "linux/arm64", "ready"),
        lease(PROJECT, "linux/amd64", "ready"),
        lease(PROJECT, "linux/amd64", "pending"),
    ] {
        let rig = Rig::new(&[other]);
        assert_eq!(rig.provision(Run::Good).calls, stop_of(ID));
    }
    let rig = Rig::new(&[lease(PROJECT, "linux/arm64", "ready")]);
    let line = "provision -Host example -Platform linux/amd64";
    let left = rig.command(Run::Good, line, &Looks::default());
    assert_eq!(left.calls, stop_of(AMD64_ID));
    let says = "No lease is live for 'example.linux-amd64', so it is stopped.";
    assert_eq!(left.stderr, [says, "Stopping i-0fedcba9876543210."]);
    assert_eq!(rig.logged(), ["host=example.linux-amd64 stop accepted"]);
}

#[test]
fn quiet_hides_the_stop_and_the_log_still_has_it() {
    let rig = Rig::new(&[]);
    let left = rig.command(
        Run::Good,
        "provision -Host example -Quiet",
        &Looks::default(),
    );
    assert_eq!(left.calls, stop_of(ID));
    assert_eq!(left.stderr, Vec::<String>::new());
    assert_eq!(rig.logged(), ["host=example stop accepted"]);
}

#[test]
fn a_run_that_leaves_no_record_asks_nothing_and_logs_nothing() {
    for how in [Run::Good, Run::Bad] {
        let rig = Rig::new(&[]);
        let left = rig.command(how, "provision -Host nobody", &Looks::default());
        ended_as(how, &left);
        assert_eq!(left.calls, Vec::<String>::new());
        assert_eq!(left.stderr, Vec::<String>::new());
        assert_eq!(rig.logged(), Vec::<String>::new());
    }
}

/// Runs with `rig` as it is, whose stop fails for `why`: the run's end is its own, and a person is told
/// only when the run succeeded, whatever `-Quiet` says.
fn stop_fails(rig: &Rig, why: &str, calls: &[String]) {
    let log = rig.state_dir.join("release.log");
    for how in [Run::Good, Run::Bad] {
        for line in ["provision -Host example", "provision -Host example -Quiet"] {
            std::fs::write(&log, "").unwrap();
            let left = rig.command(how, line, &Looks::default());
            ended_as(how, &left);
            assert_eq!(left.calls, calls, "{how:?}");
            let told = format!("agentspace: The host was not stopped after its run: {why}");
            let told = if how == Run::Good { vec![told] } else { vec![] };
            assert_eq!(left.stderr, told, "{how:?}, {line}");
            let logged = format!("host=example stop failed reason={why}");
            assert_eq!(rig.logged(), [logged], "{how:?}");
        }
    }
}

#[test]
fn a_stop_that_fails_leaves_the_runs_own_end_and_is_said_after_a_run_that_succeeded() {
    let mut rig = Rig::new(&[]);
    rig.stop = Err("Refused.");
    stop_fails(&rig, "Refused.", &stop_of(ID));
}

#[test]
fn a_missing_lease_state_file_or_a_registry_that_cannot_be_read_stops_nothing() {
    let rig = Rig::new(&[]);
    let leases = rig.state_dir.join("leases.json");
    std::fs::remove_file(&leases).unwrap();
    let why = format!(
        "The lease state file {} cannot be read: the file does not exist.",
        leases.display()
    );
    stop_fails(&rig, &why, &[]);
    assert!(!leases.exists() && !rig.state_dir.join("leases.lock").exists());

    let rig = Rig::new(&[]);
    std::fs::write(rig.state_dir.join("hosts.json"), "not json").unwrap();
    let left = rig.provision(Run::Good);
    ended_as(Run::Good, &left);
    assert_eq!(left.calls, Vec::<String>::new());
    let [logged] = &rig.logged()[..] else {
        panic!("One line is logged");
    };
    let start = "host=example stop failed reason=The host registry ";
    assert!(logged.starts_with(start), "The registry is named");
}

#[test]
fn a_missing_state_folder_is_not_made() {
    let mut rig = Rig::new(&[]);
    // The registry stays in the home, and the leases are looked for in a folder that is not there.
    rig.state_dir = rig.folder.path().join("moved");
    let left = rig.provision(Run::Good);
    ended_as(Run::Good, &left);
    assert_eq!(left.calls, Vec::<String>::new());
    assert_eq!(left.stderr.len(), 1);
    assert!(!rig.state_dir.exists(), "The state folder was made");
}

/// agentspace-sync's own run, which fails at its boot disk check: its lock is free once it has
/// returned, so its host is stopped.
#[test]
fn the_real_runs_lock_is_free_when_it_has_returned() {
    let rig = Rig::new(&[]);
    let left = rig.provision(Run::Real);
    let message = left.ended.unwrap_err().message;
    assert!(!message.contains("stopped"), "The run's own message");
    assert_eq!(left.calls.last(), stop_of(ID).last());
    assert_eq!(rig.logged(), ["host=example stop accepted"]);
    let last = &left.stderr[left.stderr.len() - 2..];
    assert_eq!(last, STOPPED);
    let log = agentspace_hosts::host_log_path(&rig.home(), PROJECT);
    let log = std::fs::read_to_string(log).unwrap();
    assert!(log.contains(" run begun\n") && log.contains(" boot-disk failed "));
}

/// A clock at whose `at`-th wait whoever holds the host's `provision.lock` lets it go.
struct LetsGo {
    held: Looker,
    at: u32,
    waits: Cell<u32>,
    waited: Cell<Duration>,
}

impl Clock for LetsGo {
    fn now(&self) -> Duration {
        self.waited.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.waits.set(self.waits.get() + 1);
        self.waited.set(self.waited.get() + d);
        if self.waits.get() == self.at {
            drop(self.held.take());
        }
    }
}

/// A program that asks whether a run is running holds the lock for an instant. A run holds it for longer
/// than the second that it is tried for. It is so for a release's own stop and for a run's end.
#[test]
fn a_provision_lock_held_for_an_instant_is_tried_again_and_a_runs_is_not_waited_for() {
    for line in ["down -Host example -Unleased", "provision -Host example"] {
        for (at, calls, logged) in [
            (1, stop_of(ID), "host=example stop accepted"),
            (20, stop_of(ID), "host=example stop accepted"),
            (u32::MAX, vec![], HELD_LOGGED),
        ] {
            let mut rig = Rig::new(&[]);
            let held = Looker::default();
            if line.starts_with("provision") {
                rig.next = Some(held.clone());
            } else {
                let key = HostKey::linux_arm64(PROJECT);
                *held.borrow_mut() =
                    agentspace_hosts::try_run_lock_keyed(&rig.home(), &key).unwrap();
                assert!(held.borrow().is_some());
            }
            let clock = LetsGo {
                held,
                at,
                waits: Cell::new(0),
                waited: Cell::new(Duration::ZERO),
            };
            let left = rig.command(Run::Good, line, &clock);
            assert_eq!((left.ended, left.calls), (Ok(()), calls), "{line}, {at}");
            assert_eq!(rig.logged(), [logged], "{line}, {at}");
            assert_eq!(clock.waits.get(), at.min(20), "{line}, {at}");
            assert!(clock.waited.get() <= Duration::from_secs(1), "{line}, {at}");
        }
    }
}

/// Another handle's one try of a lock file, as the program takes it, on a file already open where the
/// system has one: a try that has to open the file first comes too late to see what this test looks for.
struct Other {
    #[cfg(unix)]
    file: File,
    #[cfg(windows)]
    path: PathBuf,
}

impl Other {
    fn new(path: &Path) -> Other {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .unwrap();
        #[cfg(unix)]
        return Other { file };
        #[cfg(windows)]
        {
            drop(file);
            Other {
                path: path.to_path_buf(),
            }
        }
    }

    #[cfg(unix)]
    fn try_once(&self) -> Option<&File> {
        self.file.try_lock().is_ok().then_some(&self.file)
    }

    #[cfg(unix)]
    fn let_go(held: &File) {
        held.unlock().unwrap();
    }

    #[cfg(windows)]
    fn try_once(&self) -> Option<File> {
        use std::os::windows::fs::OpenOptionsExt;
        let open = OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(&self.path);
        open.ok()
    }

    #[cfg(windows)]
    fn let_go(held: File) {
        drop(held);
    }
}

/// A release that waits for the lease state lock while the leases are read is recorded the moment that
/// lock is free, and its own stop then tries the host's `provision.lock`. A second thread plays it, and
/// tries that lock as soon as it has the first. One try is a matter of a moment, so there are many.
#[test]
fn whoever_has_the_lease_state_lock_after_the_read_of_a_live_lease_finds_provision_lock_free() {
    const TRIES: usize = 400;
    for line in ["provision -Host example", "down -Host example -Unleased"] {
        let rig = Rig::new(&[lease(PROJECT, "linux/arm64", "ready")]);
        let key = HostKey::linux_arm64(PROJECT);
        std::fs::create_dir_all(agentspace_hosts::host_dir_keyed(&rig.home(), &key)).unwrap();
        let lease_lock = Other::new(&rig.state_dir.join("leases.lock"));
        let run_lock = Other::new(&agentspace_hosts::host_run_lock_path_keyed(
            &rig.home(),
            &key,
        ));
        let mut found_held = 0;
        for _ in 0..TRIES {
            let looks = Looks::default();
            let free = std::thread::scope(|scope| {
                let release = scope.spawn(|| {
                    while !looks.reading.load(Ordering::SeqCst) {
                        std::hint::spin_loop();
                    }
                    let lease = loop {
                        if let Some(held) = lease_lock.try_once() {
                            break held;
                        }
                    };
                    let run = run_lock.try_once();
                    let free = run.is_some();
                    if let Some(held) = run {
                        Other::let_go(held);
                    }
                    Other::let_go(lease);
                    free
                });
                let left = rig.command(Run::Good, line, &looks);
                // A command that never came to its read would leave the release waiting for it.
                looks.reading.store(true, Ordering::SeqCst);
                assert_eq!((left.ended, left.calls), (Ok(()), vec![]));
                release.join().unwrap()
            });
            found_held += usize::from(!free);
        }
        assert_eq!(found_held, 0, "{line}: Of {TRIES} tries");
    }
}

/// A run whose deploy step failed can leave AWS changing the stack, for more than an hour when its machine does not
/// start (D252 A6, A7). Such a host is not stopped, whatever the run's cause was; one whose stack has settled is,
/// a stuck one too; and a stack that cannot be read stops nothing.
#[test]
fn a_host_whose_stack_aws_still_changes_is_not_stopped_after_a_run_that_failed() {
    const REFUSED: &str = "host=example stop failed reason=Refused by the test.";
    let changing = |status: &str| {
        format!("host=example stop not made reason=the stack of 'example' is changing ({status})")
    };
    let accepted = || "host=example stop accepted".to_string();
    for (stack, is_stopped, logged) in [
        (
            Some("UPDATE_IN_PROGRESS"),
            false,
            changing("UPDATE_IN_PROGRESS"),
        ),
        (
            Some("UPDATE_ROLLBACK_IN_PROGRESS"),
            false,
            changing("UPDATE_ROLLBACK_IN_PROGRESS"),
        ),
        (Some("UPDATE_ROLLBACK_FAILED"), true, accepted()),
        (Some("UPDATE_ROLLBACK_COMPLETE"), true, accepted()),
        (None, false, REFUSED.to_string()),
    ] {
        let mut rig = Rig::new(&[]);
        rig.stack = stack;
        // A failed boot check can precede settlement of an earlier deploy.
        let left = rig.provision(Run::Real);
        assert!(left.ended.is_err());
        let last = left.calls.last().unwrap();
        assert_eq!(*last == stop_of(ID)[0], is_stopped, "{stack:?}: {last}");
        assert_eq!(rig.logged(), [logged], "{stack:?}");
        let says = left.stderr.iter().any(|l| STOPPED.contains(&l.as_str()));
        assert_eq!(says, is_stopped, "{stack:?}");
    }
}

/// The causes this story gives a run, beside the deploy step's own: each asks the stack. One of a later step does
/// not, since its deploy had ended well.
#[test]
fn every_cause_of_the_deploy_step_asks_the_stack_before_the_stop() {
    use agentspace_hosts::SetupCause;
    let start_failed = SetupCause::StartFailed {
        code: "Client.InvalidKMSKey".to_string(),
    };
    let full = SetupCause::NoCapacity {
        instance_type: "c9g.xlarge".to_string(),
        zones: vec![],
    };
    for (cause, asks) in [
        (SetupCause::BootDisk, true),
        (SetupCause::Deploy, true),
        (SetupCause::StackRefused, true),
        (SetupCause::StackStuck, true),
        (start_failed, true),
        (full, true),
        (SetupCause::Start, false),
        (SetupCause::Bootstrap, false),
    ] {
        for how in [Run::Bad, Run::Good] {
            let mut rig = Rig::new(&[]);
            rig.stack = Some("UPDATE_ROLLBACK_IN_PROGRESS");
            let key = HostKey::linux_arm64(PROJECT);
            std::fs::create_dir_all(agentspace_hosts::host_dir_keyed(&rig.home(), &key)).unwrap();
            let now = agentspace_state::now();
            agentspace_hosts::write_run_note(&rig.home(), &key, cause.clone(), now).unwrap();
            let left = rig.provision(how);
            ended_as(how, &left);
            let want = if asks && how == Run::Bad {
                vec!["cloudformation describe-stacks".to_string()]
            } else {
                stop_of(ID)
            };
            assert_eq!(left.calls, want, "{cause:?}, {how:?}");
        }
    }
}

/// A record with no instance ID has the stack say which machine to stop, and that is the read that says whether AWS
/// is changing it: one read of the stack for both.
#[test]
fn a_host_whose_record_holds_no_instance_id_has_its_stack_read_once() {
    for (stack, last) in [
        ("UPDATE_ROLLBACK_COMPLETE", stop_of(ID)),
        ("UPDATE_IN_PROGRESS", vec![]),
    ] {
        let mut rig = Rig::new(&[]);
        rig.stack = Some(stack);
        let host = HostKey::linux_arm64(PROJECT).stack_name();
        let record = json!({"project": PROJECT, "stack": host, "state": "ready"});
        rig.write(
            ".agentspace/hosts.json",
            &json!({"version": 0, "hosts": [record]}),
        );
        let key = HostKey::linux_arm64(PROJECT);
        std::fs::create_dir_all(agentspace_hosts::host_dir_keyed(&rig.home(), &key)).unwrap();
        let (cause, now) = (
            agentspace_hosts::SetupCause::Deploy,
            agentspace_state::now(),
        );
        agentspace_hosts::write_run_note(&rig.home(), &key, cause, now).unwrap();
        let left = rig.provision(Run::Bad);
        let read = "cloudformation describe-stacks".to_string();
        assert_eq!(left.calls, [vec![read], last].concat(), "{stack}");
    }
}
