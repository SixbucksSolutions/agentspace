//! The commands' order of checks, locks, driver calls, writes and undo, against a fake driver in
//! throwaway folders under the temp folder.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use agentspace_driver_api::{
    Context, Driver, Failure, LeaseRef, PendingCheck, PlaceRequest, Placed, ProjectCheck, Reason,
    Renewal, SetupCheck, SignIn,
};
use agentspace_state::{Record, Ssh, StateFile, format_time, serialize};
use serde_json::Value;

use crate::{Outcome, Talk, World, execute_in};

/// The stand-in for the AWS CLI that every world here is given (#0502), shared as the next one is.
#[path = "../../tests/common/aws_stand_in.rs"]
mod aws_stand_in;
/// The stand-in for ssh that every world here is given (D172 K7), shared with the integration tests.
#[path = "../../tests/common/ssh_stand_in.rs"]
mod ssh_stand_in;
/// The stand-in for what a run says and asks as it goes (D249), shared with the integration tests.
#[path = "../../tests/common/talk_stand_in.rs"]
pub(crate) mod talk_stand_in;

use aws_stand_in::{AWS_VAR, AwsTripwire};
use ssh_stand_in::{SSH_VAR, SshStandIn, Tripwire};
use talk_stand_in::TalkStandIn;

pub(super) const NOW: i64 = 1_800_000_000;
pub(super) const ID_A: &str = "3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f";
pub(super) const ID_B: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

type Log = Rc<RefCell<Vec<String>>>;

/// How a [`Fake`] answers the project check: from the home folder, the project and the platform.
type ProjectAnswer = Box<dyn Fn(Option<&Path>, &str, &str) -> ProjectCheck>;

/// A driver that records every call and answers as it is told.
struct Fake {
    name: &'static str,
    log: Log,
    placed: Placed,
    /// Runs when cleanup starts, after the call is logged.
    on_release: Box<dyn Fn()>,
    /// How many of the next `release` calls fail.
    release_failures: Cell<u32>,
    leftovers: Vec<String>,
    /// Runs inside `renew`, after the renewal is made.
    on_renew: Box<dyn Fn()>,
    /// Runs inside `check_pending`, after the call is logged (the `--wait` tests, D153 F2).
    on_check: Box<dyn Fn()>,
    /// Runs inside `place`, after the call is logged (the `--wait` tests: a place that takes time).
    on_place: Box<dyn Fn()>,
    on_observe: Box<dyn Fn()>,
    stale_observations: Cell<usize>,
    /// Answers `check_sign_in`, which is not logged unless this does it (#0502).
    on_sign_in: Box<dyn Fn() -> SignIn>,
    /// Answers `check_project` for a project and a platform, which is not logged unless this does it
    /// (#0515).
    on_project: ProjectAnswer,
    /// Answers `check_setup`, which is not logged unless this does it (#0509).
    on_setup: Box<dyn Fn() -> SetupCheck>,
    /// What `check_pending` answers, asked once `on_check` has run (#0532).
    on_pending: Box<dyn Fn() -> PendingCheck>,
    rollback_fails: bool,
    check_panics: bool,
}

impl Fake {
    fn new(name: &'static str, log: &Log) -> Fake {
        Fake {
            name,
            log: log.clone(),
            // An empty alias is filled from the request in `place`.
            placed: Placed::Ready {
                host_alias: String::new(),
                user: "ubuntu".to_owned(),
                expires_at: NOW + 3600,
            },
            on_release: Box::new(|| {}),
            release_failures: Cell::new(0),
            leftovers: Vec::new(),
            on_renew: Box::new(|| {}),
            on_check: Box::new(|| {}),
            on_place: Box::new(|| {}),
            on_observe: Box::new(|| {}),
            stale_observations: Cell::new(0),
            on_sign_in: Box::new(|| SignIn::Works),
            on_project: Box::new(|_, _, _| ProjectCheck::Known),
            on_setup: Box::new(|| SetupCheck::Unsure),
            on_pending: Box::new(|| PendingCheck::Nothing),
            rollback_fails: false,
            check_panics: false,
        }
    }
}

struct FakeRenewal {
    log: Log,
    expires_at: i64,
    rollback_fails: bool,
}

impl Renewal for FakeRenewal {
    fn expires_at(&self) -> i64 {
        self.expires_at
    }
    fn commit(self: Box<Self>) {
        self.log.borrow_mut().push("commit".to_owned());
    }
    fn rollback(self: Box<Self>) -> Result<(), Failure> {
        self.log.borrow_mut().push("rollback".to_owned());
        if self.rollback_fails {
            Err(Failure {
                message: "The previous certificate could not be put back.".to_owned(),
                leftovers: Vec::new(),
            })
        } else {
            Ok(())
        }
    }
}

impl Drop for FakeRenewal {
    fn drop(&mut self) {
        self.log.borrow_mut().push("renewal dropped".to_owned());
    }
}

impl Driver for Fake {
    fn name(&self) -> &'static str {
        self.name
    }
    fn place(&self, ctx: &Context, req: &PlaceRequest) -> Result<Placed, Failure> {
        // The GPU, the class, the memory and the disks are logged only when one is asked, so a test that
        // compares a whole line without them fails when a lease that asked for none passes one (D206 G1,
        // G4c; D217).
        let gpu = req.gpu.map(|g| format!(" gpu={g}")).unwrap_or_default();
        let class = req.class.map(|c| format!(" class={c}")).unwrap_or_default();
        let memory = req
            .memory_gib
            .map(|n| format!(" memory={n}"))
            .unwrap_or_default();
        let disks: String = req
            .disks
            .iter()
            .map(|d| format!(" disk={}:{}", d.name, d.gib))
            .collect();
        self.log.borrow_mut().push(format!(
            "place {} {} {} {} {} {} proxy={:?}{gpu}{class}{memory}{disks}",
            req.id,
            req.project,
            req.platform,
            req.profile,
            req.size,
            req.ttl_seconds,
            ctx.proxy_override
        ));
        (self.on_place)();
        Ok(match self.placed.clone() {
            Placed::Ready {
                host_alias,
                user,
                expires_at,
            } if host_alias.is_empty() => Placed::Ready {
                host_alias: format!("agentspace-{}-{}", req.project, &req.id[..8]),
                user,
                expires_at,
            },
            other => other,
        })
    }
    fn observe(
        &self,
        _req: &agentspace_driver_api::ObserveRequest<'_>,
        _var: &dyn Fn(&str) -> Option<OsString>,
    ) -> Result<agentspace_driver_api::Observation, Failure> {
        (self.on_observe)();
        Ok(agentspace_driver_api::Observation::default())
    }

    fn replace(
        &self,
        ctx: &Context,
        req: &PlaceRequest<'_>,
        old_id: &str,
        _seen: &agentspace_driver_api::Observation,
    ) -> Result<Option<Placed>, Failure> {
        self.log.borrow_mut().push(format!("replace {old_id}"));
        if let Some(left) = self.stale_observations.get().checked_sub(1) {
            self.stale_observations.set(left);
            return Ok(None);
        }
        self.place(ctx, req).map(Some)
    }
    fn renew(
        &self,
        _ctx: &Context,
        lease: &LeaseRef,
        ttl_seconds: u32,
    ) -> Result<Box<dyn Renewal>, Failure> {
        self.log
            .borrow_mut()
            .push(format!("renew {} {}", lease.id, ttl_seconds));
        let renewal = FakeRenewal {
            log: self.log.clone(),
            expires_at: NOW + i64::from(ttl_seconds),
            rollback_fails: self.rollback_fails,
        };
        (self.on_renew)();
        Ok(Box::new(renewal))
    }
    fn check_release(&self, _ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.log
            .borrow_mut()
            .push(format!("check_release {}", lease.id));
        Ok(())
    }
    fn check_pending(&self, ctx: &Context, lease: &LeaseRef) -> PendingCheck {
        self.log.borrow_mut().push(format!(
            "check_pending {} {} operator={:?} proxy={:?} ssh={:?}",
            lease.id,
            lease.project,
            ctx.operator_program.as_ref().map(|p| p.file_name()),
            ctx.proxy_override,
            ctx.ssh_dir.file_name()
        ));
        (self.on_check)();
        assert!(!self.check_panics, "check_pending panics");
        (self.on_pending)()
    }
    fn check_sign_in(
        &self,
        _home: Option<&Path>,
        _var: &dyn Fn(&str) -> Option<OsString>,
    ) -> SignIn {
        (self.on_sign_in)()
    }
    fn check_project(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        _host: Option<&str>,
    ) -> ProjectCheck {
        (self.on_project)(home, project, platform)
    }
    fn check_setup(
        &self,
        _home: Option<&Path>,
        project: &str,
        platform: &str,
        _host: Option<&str>,
    ) -> SetupCheck {
        assert_eq!((project, platform), ("demo", "linux/arm64"));
        (self.on_setup)()
    }
    fn release_without_stop(&self, _ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.log
            .borrow_mut()
            .push(format!("release_without_stop {}", lease.id));
        Ok(())
    }
    fn release(&self, _ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.log.borrow_mut().push(format!("release {}", lease.id));
        self.release_result()
    }

    fn release_self(
        &self,
        _ctx: &Context,
        lease: &LeaseRef,
        allow_stop: bool,
    ) -> Result<(), Failure> {
        self.log
            .borrow_mut()
            .push(format!("release_self {allow_stop} {}", lease.id));
        self.release_result()
    }
}

impl Fake {
    fn release_result(&self) -> Result<(), Failure> {
        (self.on_release)();
        let left = self.release_failures.get();
        if left > 0 {
            self.release_failures.set(left - 1);
            return Err(Failure {
                message: "The lease's local key, certificate or host alias could not be \
                          deleted: a file is held open. Run release again to finish."
                    .to_owned(),
                leftovers: self.leftovers.clone(),
            });
        }
        Ok(())
    }
}

/// A throwaway home, and the variables that point into it.
///
/// `AGENTSPACE_SSH_CMD` names a [`Tripwire`] in it, which fails a test whose command starts an ssh
/// the test did not name ([`Env::quiet_ssh`] and [`Env::name_ssh`] name one; D172 K7), and
/// `AGENTSPACE_AWS_CMD` names one for the AWS CLI, which no command here starts, since the fake driver
/// answers its sign-in check itself (#0502): only console_name.rs names a stand-in, for the call that a
/// `ready` `create` of the driver named `ec2` makes (#0585). They are the first fields, so that they are checked
/// before the folder they record in is removed.
struct Env {
    tripwire: Tripwire,
    aws_tripwire: AwsTripwire,
    dir: tempfile::TempDir,
    vars: HashMap<String, OsString>,
    /// The world's own executable: `agentspace`, relative, unless a test sets a full one.
    own_exe: PathBuf,
    /// The world's bound on reaching a host: long, unless a test sets a short one.
    reach_bound: std::time::Duration,
    /// What the world's commands say as they go, and the answer they get: at no console, unless a test
    /// says so.
    talk: TalkStandIn,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::TempDir::new().unwrap();
        let mut vars = HashMap::new();
        vars.insert("USERPROFILE".to_owned(), dir.path().as_os_str().to_owned());
        let tripwire = Tripwire::new(&dir.path().join("ssh-tripwire"));
        vars.insert(SSH_VAR.to_owned(), tripwire.value());
        let aws_tripwire = AwsTripwire::new(&dir.path().join("aws-tripwire"));
        vars.insert(AWS_VAR.to_owned(), aws_tripwire.value());
        Env {
            tripwire,
            aws_tripwire,
            dir,
            vars,
            own_exe: PathBuf::from("agentspace"),
            reach_bound: std::time::Duration::from_secs(60),
            talk: TalkStandIn::default(),
        }
    }

    /// No home, and the state folder set inside the throwaway folder.
    fn without_home() -> Env {
        let mut env = Env::new();
        env.vars.remove("USERPROFILE");
        let state = env.dir.path().join("state");
        env.vars
            .insert("AGENTSPACE_STATE_DIR".to_owned(), state.into_os_string());
        env
    }

    /// Names the stand-in `ssh` as the one this world's commands start.
    fn name_ssh(&mut self, ssh: &SshStandIn) {
        self.vars.insert(SSH_VAR.to_owned(), ssh.value());
    }

    /// A folder of this world for a stand-in that a test makes itself.
    fn ssh_folder(&self) -> PathBuf {
        self.dir.path().join("ssh-stand-in")
    }

    /// Names a stand-in that records its starts and exits 0, as a host that is reached does: for a
    /// test that renews or touches a ready lease on a host that is reached and is about something
    /// else.
    fn quiet_ssh(&mut self) -> SshStandIn {
        let ssh = SshStandIn::exiting(&self.ssh_folder(), 0);
        self.name_ssh(&ssh);
        ssh
    }

    fn state_dir(&self) -> PathBuf {
        match self.vars.get("AGENTSPACE_STATE_DIR") {
            Some(v) => PathBuf::from(v),
            None => self.dir.path().join(".agentspace"),
        }
    }

    fn put(&self, records: Vec<Record>) {
        let bytes = serialize(&StateFile { leases: records }).unwrap();
        std::fs::create_dir_all(self.state_dir()).unwrap();
        std::fs::write(self.state_dir().join("leases.json"), bytes).unwrap();
    }

    fn records(&self) -> Vec<Record> {
        agentspace_state::read(&self.state_dir()).unwrap().leases
    }

    fn run(&self, args: &[&str], drivers: &[Box<dyn Driver>], ids: &[&str]) -> Outcome {
        let ids: RefCell<Vec<String>> =
            RefCell::new(ids.iter().rev().map(|s| (*s).to_owned()).collect());
        let vars = self.vars.clone();
        let var = move |name: &str| vars.get(name).cloned();
        let now = || NOW;
        let new_id = || ids.borrow_mut().pop().unwrap_or_default();
        let world = World {
            var: &var,
            cwd: Some(self.dir.path()),
            own_exe: &self.own_exe,
            now: &now,
            sleep: &|_: std::time::Duration| {},
            reach_bound: self.reach_bound,
            new_id: &new_id,
            drivers,
            token: &crate::commands::NoTokenStep,
            talk: &self.talk,
        };
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        execute_in(&args, &world)
    }
}

pub(super) fn record(id: &str, state: &str, driver: Option<&str>) -> Record {
    let mut r = Record {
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
        id: id.to_owned(),
        project: "demo".to_owned(),
        state: state.to_owned(),
        platform: "linux/arm64".to_owned(),
        host: None,
        profile: "agent-linux".to_owned(),
        size: "m".to_owned(),
        ttl_seconds: 3600,
        created_at: format_time(NOW - 600),
        expires_at: None,
        released_at: None,
        ssh: None,
        reasons: None,
        driver: driver.map(str::to_owned),
    };
    match state {
        "ready" => {
            r.expires_at = Some(format_time(NOW + 3000));
            r.ssh = Some(Ssh {
                host_alias: format!("agentspace-demo-{}", &id[..8]),
                user: "ubuntu".to_owned(),
            });
        }
        "released" => {
            r.expires_at = Some(format_time(NOW + 3000));
            r.released_at = Some(format_time(NOW - 60));
        }
        "unsatisfiable" => {
            r.reasons = Some(vec![agentspace_state::Reason {
                code: "unsupported_size".to_owned(),
                message: "Size 'xxl' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64."
                    .to_owned(),
            }]);
        }
        _ => {}
    }
    r
}

/// `lease create --project demo` and then `rest`, naming `linux/arm64` and `m` where `rest` names no platform
/// and no size, since a line that leaves one out makes no lease here (D249 W6). Beside `--resident` it names
/// `xs`, beside a GPU or a class `2xl`, which each of them has, and beside a plan none. It names nothing
/// beside `--yes`, for a test of what is taken then.
fn create<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    let has = |flags: &[&str]| {
        rest.iter().any(|arg| {
            let name = arg.split('=').next().unwrap_or_default();
            flags.iter().any(|flag| name.eq_ignore_ascii_case(flag))
        })
    };
    let mut line = vec![
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "demo",
    ];
    if !has(&["--yes"]) {
        if !has(&["--platform"]) {
            line.extend(["--platform", "linux/arm64"]);
        }
        if !has(&["--size", "--plan", "--board", "--epic"]) {
            let size = if has(&["--resident"]) {
                "xs"
            } else if has(&["--gpu", "--class"]) {
                "2xl"
            } else {
                "m"
            };
            line.extend(["--size", size]);
        }
    }
    line.extend_from_slice(rest);
    line
}

fn expired(id: &str) -> Record {
    let mut r = record(id, "ready", Some("fake"));
    r.expires_at = Some(format_time(NOW - 1));
    r
}

fn err(out: &Outcome) -> Value {
    assert!(out.stdout.is_empty());
    serde_json::from_slice(&out.stderr).unwrap()
}

fn doc(out: &Outcome) -> Value {
    assert_eq!(out.exit_code, 0, "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn log_of(log: &Log) -> Vec<String> {
    log.borrow().clone()
}

// The order examples of lease-api.md, Exit codes and errors.

#[test]
fn renew_of_an_expired_lease_with_a_ttl_out_of_range_is_out_of_range() {
    let env = Env::new();
    env.put(vec![expired(ID_A)]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(&["lease", "renew", ID_A, "--ttl", "48h"], &drivers, &[]);
    assert_eq!(out.exit_code, 2);
    assert_eq!(err(&out)["code"], "out_of_range");
    assert!(log_of(&log).is_empty());
}

#[test]
fn renew_of_an_unknown_id_with_a_bare_ttl_is_invalid_value_for_ttl() {
    let env = Env::new();
    let out = env.run(&["lease", "renew", ID_A, "--ttl", "8"], &[], &[]);
    let e = err(&out);
    assert_eq!(e["code"], "invalid_value");
    assert_eq!(e["field"], "ttl");
}

#[test]
fn get_with_a_bad_id_and_a_ttl_is_usage() {
    let env = Env::new();
    let out = env.run(&["lease", "get", "nope", "--ttl", "8h"], &[], &[]);
    assert_eq!(err(&out)["code"], "usage");
}

#[test]
fn renew_of_an_expired_lease_is_invalid_state_with_its_advice() {
    let env = Env::new();
    env.put(vec![expired(ID_A)]);
    let out = env.run(&["lease", "renew", ID_A], &[], &[]);
    assert_eq!(out.exit_code, 4);
    let e = err(&out);
    assert_eq!(e["state"], "expired");
    assert_eq!(e["lease_id"], ID_A);
    assert_eq!(
        e["message"],
        format!(
            "Lease '{ID_A}' is expired, and only a ready lease can be renewed. Create a new lease."
        )
    );
}

// create

#[test]
fn create_undoes_a_ready_place_the_records_refuse_and_reports_the_records_failure() {
    let env = Env::new();
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    fake.placed = Placed::Ready {
        host_alias: String::new(),
        user: "Ubuntu".to_owned(),
        expires_at: NOW + 3600,
    };
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
    );
    assert_eq!(
        err(&out)["message"],
        "agentspace lease create failed: The lease records could not be written: the change is \
         not valid. No lease was recorded."
    );
    assert_eq!(log_of(&log)[1], format!("release {ID_A}"));
    assert!(env.records().is_empty());
}

#[test]
fn create_releases_nothing_for_an_unsatisfiable_result_the_records_refuse() {
    let env = Env::new();
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    fake.placed = Placed::Unsatisfiable {
        reasons: Vec::new(),
    };
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
    );
    assert_eq!(
        err(&out)["message"],
        "The lease records could not be written: the change is not valid. Nothing was changed."
    );
    assert_eq!(log_of(&log).len(), 1);
}

#[test]
fn create_with_no_driver_fails_and_records_nothing() {
    let env = Env::new();
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &[],
        &[ID_A],
    );
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        err(&out)["message"],
        "agentspace lease create failed: No lease driver is available. Nothing was recorded."
    );
    assert!(env.records().is_empty());
}

#[test]
fn create_records_the_driver_name_and_never_prints_it() {
    let mut env = Env::new();
    env.vars
        .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy %h".into());
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("secretname", &log))];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            " Demo ",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
            "--ttl",
            "1h",
        ],
        &drivers,
        &[ID_A],
    );
    let d = doc(&out);
    assert_eq!(d["state"], "ready");
    assert_eq!(d["id"], ID_A);
    assert_eq!(d["created_at"], format_time(NOW));
    assert!(
        !String::from_utf8(out.stdout)
            .unwrap()
            .contains("secretname")
    );
    assert_eq!(
        log_of(&log),
        vec![format!(
            "place {ID_A} demo linux/arm64 agent-linux m 3600 proxy=Some(\"proxy %h\")"
        )]
    );
    let records = env.records();
    assert_eq!(records[0].driver.as_deref(), Some("secretname"));
}

/// Runs `create --project demo --yes` with `extra` flags against a fake driver, and gives the platform and
/// profile the driver was asked for and the printed document's own (lease-api.md, Profile; D93).
fn platform_and_profile_of(extra: &[&str]) -> (String, String, String, String) {
    let env = Env::new();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let mut args = vec![
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "demo",
        "--yes",
    ];
    args.extend_from_slice(extra);
    let out = env.run(&args, &drivers, &[ID_A]);
    let d = doc(&out);
    let placed = log_of(&log);
    assert_eq!(placed.len(), 1, "{placed:?}");
    let words: Vec<&str> = placed[0].split(' ').collect();
    (
        words[3].to_owned(),
        words[4].to_owned(),
        d["platform"].as_str().unwrap().to_owned(),
        d["profile"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn create_on_windows_amd64_with_no_profile_asks_for_agent_windows() {
    let (asked_platform, asked_profile, printed_platform, printed_profile) =
        platform_and_profile_of(&["--platform", "windows/amd64"]);
    assert_eq!(asked_platform, "windows/amd64");
    assert_eq!(asked_profile, "agent-windows");
    assert_eq!(printed_platform, "windows/amd64");
    assert_eq!(printed_profile, "agent-windows");
}

#[test]
fn create_on_a_spelling_of_windows_amd64_with_no_profile_asks_for_agent_windows() {
    let (asked_platform, asked_profile, _, printed_profile) =
        platform_and_profile_of(&["--platform", " Windows/X86_64 "]);
    assert_eq!(asked_platform, "windows/amd64");
    assert_eq!(asked_profile, "agent-windows");
    assert_eq!(printed_profile, "agent-windows");
}

#[test]
fn create_on_either_linux_platform_with_no_profile_asks_for_agent_linux() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let (_, asked_profile, _, printed_profile) =
            platform_and_profile_of(&["--platform", platform]);
        assert_eq!(asked_profile, "agent-linux", "{platform}");
        assert_eq!(printed_profile, "agent-linux", "{platform}");
    }
}

#[test]
fn create_with_no_platform_and_no_profile_is_linux_arm64_with_agent_linux() {
    let (asked_platform, asked_profile, _, printed_profile) = platform_and_profile_of(&[]);
    assert_eq!(asked_platform, "linux/arm64");
    assert_eq!(asked_profile, "agent-linux");
    assert_eq!(printed_profile, "agent-linux");
}

#[test]
fn create_on_a_platform_agentspace_does_not_support_with_no_profile_prints_agent_linux() {
    // No default profile of its own (lease-api.md, Profile; pin P2): `windows/arm64` prints what v2
    // printed for every platform.
    for platform in ["windows/arm64", "linux/arm64/v8", "freebsd/amd64"] {
        let (_, asked_profile, _, printed_profile) =
            platform_and_profile_of(&["--platform", platform]);
        assert_eq!(asked_profile, "agent-linux", "{platform}");
        assert_eq!(printed_profile, "agent-linux", "{platform}");
    }
}

#[test]
fn create_names_the_profile_it_was_given_whatever_the_platform() {
    // The default never overrides a profile asked for: `agent-linux` on windows/amd64 and
    // `agent-windows` on linux/amd64 stay as asked, for the driver to refuse (D93).
    let (_, asked_profile, _, printed_profile) =
        platform_and_profile_of(&["--platform", "windows/amd64", "--profile", "Agent-Linux"]);
    assert_eq!(asked_profile, "agent-linux");
    assert_eq!(printed_profile, "agent-linux");
    let (_, asked_profile, _, printed_profile) =
        platform_and_profile_of(&["--platform", "linux/amd64", "--profile", "agent-windows"]);
    assert_eq!(asked_profile, "agent-windows");
    assert_eq!(printed_profile, "agent-windows");
}

#[test]
fn create_on_windows_amd64_with_a_plan_and_no_profile_asks_for_agent_windows() {
    let env = Env::new();
    std::fs::write(
        env.dir.path().join("plan.json"),
        r#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}"#,
    )
    .unwrap();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "gpu-desktop",
            "--project",
            "demo",
            "--platform",
            "windows/amd64",
            "--plan",
            "plan.json",
        ],
        &drivers,
        &[ID_A],
    );
    assert_eq!(doc(&out)["profile"], "agent-windows");
    assert!(log_of(&log)[0].contains(" windows/amd64 agent-windows "));
}

#[test]
fn create_draws_again_while_a_kept_leases_alias_is_the_same() {
    let env = Env::new();
    env.put(vec![record(ID_A, "released", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    // Same first 8 hex digits as ID_A, so the same alias, twice; then a free one.
    let twin = "3f2a9c1e-0000-4000-8000-000000000000";
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A, twin, ID_B],
    );
    assert_eq!(doc(&out)["id"], ID_B);
    // Another project's lease with the same first 8 digits has another alias.
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "other",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[twin],
    );
    assert_eq!(doc(&out)["id"], twin);
}

#[test]
fn create_fails_after_a_hundred_draws_with_no_free_alias() {
    let env = Env::new();
    env.put(vec![record(ID_A, "unsatisfiable", None)]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let ids = vec![ID_A; super::create::MAX_DRAWS];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &ids,
    );
    assert_eq!(out.exit_code, 1);
    assert!(log_of(&log).is_empty());
    let mut more = ids.clone();
    more.push(ID_B);
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &more,
    );
    assert_eq!(
        out.exit_code,
        1,
        "Only {} draws are made",
        super::create::MAX_DRAWS
    );
}

#[test]
fn create_releases_a_ready_lease_whose_record_cannot_be_written() {
    let env = Env::new();
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    // The output allows an uppercase user; the record does not, so the write is refused.
    fake.placed = Placed::Ready {
        host_alias: "agentspace-demo-3f2a9c1e".to_owned(),
        user: "Ubuntu".to_owned(),
        expires_at: NOW + 3600,
    };
    fake.release_failures.set(1);
    fake.leftovers = vec![
        format!("~/.agentspace/leases/{ID_A}/id_ed25519"),
        "the host alias file agentspace-demo-3f2a9c1e".to_owned(),
    ];
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
    );
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        err(&out)["message"],
        format!(
            "agentspace lease create failed: The lease records could not be written: the change \
             is not valid. No lease was recorded, and these could not be removed: \
             ~/.agentspace/leases/{ID_A}/id_ed25519, the host alias file agentspace-demo-3f2a9c1e."
        )
    );
    assert_eq!(log_of(&log)[1], format!("release {ID_A}"));
    assert!(env.records().is_empty());
}

#[test]
fn create_records_an_unsatisfiable_lease_with_its_reasons() {
    let env = Env::new();
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    fake.placed = Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "unsupported_size",
            message: "Size 'xxl' is not supported; v0 supports sizes s, m, l, xl, 2xl and 4xl, and xs on linux/arm64 and linux/amd64.".to_owned(),
        }],
    };
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "XXL",
        ],
        &drivers,
        &[ID_A],
    );
    let d = doc(&out);
    assert_eq!(d["state"], "unsatisfiable");
    assert_eq!(d["size"], "xxl");
    assert_eq!(env.records()[0].driver.as_deref(), Some("fake"));
}

#[test]
fn create_with_a_state_folder_and_no_home_reads_the_records_then_fails_with_no_home() {
    let env = Env::without_home();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
    );
    assert!(
        err(&out)["message"]
            .as_str()
            .unwrap()
            .contains("The home folder is not set")
    );
    assert!(log_of(&log).is_empty());
}

// get and list

#[test]
fn get_shows_a_ready_lease_past_its_expiry_as_expired_without_ssh_or_driver() {
    let env = Env::new();
    env.put(vec![expired(ID_A)]);
    let d = doc(&env.run(&["lease", "get", &ID_A.to_uppercase()], &[], &[]));
    assert_eq!(d["state"], "expired");
    assert!(d.get("ssh").is_none() && d.get("driver").is_none());
}

#[test]
fn get_and_list_need_no_home_when_the_state_folder_is_set() {
    let env = Env::without_home();
    env.put(vec![record(ID_A, "pending", None)]);
    assert_eq!(
        doc(&env.run(&["lease", "get", ID_A], &[], &[]))["state"],
        "pending"
    );
    let d = doc(&env.run(&["lease", "list", "--state", "pending"], &[], &[]));
    assert_eq!(d["leases"].as_array().unwrap().len(), 1);
}

#[test]
fn get_and_list_do_not_take_the_lock() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", None)]);
    let _held = agentspace_state::lock(&env.state_dir()).unwrap();
    let start = std::time::Instant::now();
    assert_eq!(env.run(&["lease", "get", ID_A], &[], &[]).exit_code, 0);
    assert_eq!(env.run(&["lease", "list"], &[], &[]).exit_code, 0);
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn get_of_an_unknown_id_is_not_found() {
    let env = Env::new();
    let out = env.run(&["lease", "get", ID_A], &[], &[]);
    assert_eq!(out.exit_code, 3);
    assert_eq!(err(&out)["message"], format!("No lease has ID '{ID_A}'."));
}

#[test]
fn list_checks_the_project_before_the_state() {
    let env = Env::new();
    let out = env.run(
        &["lease", "list", "--state", "nope", "--project", "-x"],
        &[],
        &[],
    );
    assert_eq!(err(&out)["field"], "project");
}

#[test]
fn list_decides_every_state_at_one_instant() {
    let env = Env::new();
    env.put(vec![expired(ID_A), record(ID_B, "ready", Some("fake"))]);
    let calls = Cell::new(0);
    let vars = env.vars.clone();
    let var = move |name: &str| vars.get(name).cloned();
    let now = || {
        calls.set(calls.get() + 1);
        NOW
    };
    let new_id = String::new;
    let world = World {
        var: &var,
        cwd: Some(env.dir.path()),
        own_exe: Path::new("agentspace"),
        now: &now,
        sleep: &|_: std::time::Duration| {},
        reach_bound: std::time::Duration::from_secs(60),
        new_id: &new_id,
        drivers: &[],
        token: &crate::commands::NoTokenStep,
        talk: &TalkStandIn::default(),
    };
    let out = execute_in(
        &[
            "lease".into(),
            "list".into(),
            "--state".into(),
            "ready".into(),
        ],
        &world,
    );
    let d = doc(&out);
    assert_eq!(d["leases"].as_array().unwrap().len(), 1);
    assert_eq!(calls.get(), 1);
}

// renew

#[test]
fn renew_writes_the_record_then_commits() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let d = doc(&env.run(&["lease", "renew", ID_A, "--ttl", "2h"], &drivers, &[]));
    assert_eq!(d["expires_at"], format_time(NOW + 7200));
    assert_eq!(d["ttl_seconds"], 7200);
    assert_eq!(
        log_of(&log),
        vec![
            format!("renew {ID_A} 7200"),
            "commit".to_owned(),
            "renewal dropped".to_owned()
        ]
    );
    assert_eq!(env.records()[0].ttl_seconds, 7200);
}

#[test]
fn renew_without_a_ttl_uses_the_leases_own() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    doc(&env.run(&["lease", "renew", ID_A], &drivers, &[]));
    assert_eq!(log_of(&log)[0], format!("renew {ID_A} 3600"));
}

fn block_the_state_file(state_dir: &Path) {
    let file = state_dir.join("leases.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
}

#[test]
fn renew_rolls_back_when_the_record_cannot_be_written() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    let dir = env.state_dir();
    fake.on_renew = Box::new(move || block_the_state_file(&dir));
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(&["lease", "renew", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        err(&out)["message"],
        "The lease records could not be written: a folder is where the state file belongs. \
         Nothing was changed."
    );
    assert_eq!(
        log_of(&log)[1..],
        ["rollback".to_owned(), "renewal dropped".to_owned()]
    );
}

#[test]
fn renew_says_so_when_the_rollback_fails_too() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    fake.rollback_fails = true;
    let dir = env.state_dir();
    fake.on_renew = Box::new(move || block_the_state_file(&dir));
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(&["lease", "renew", ID_A], &drivers, &[]);
    assert_eq!(
        err(&out)["message"],
        "agentspace lease renew failed: The lease records could not be written: a folder is \
         where the state file belongs. Its previous certificate could not be put back; renew the \
         lease again."
    );
}

#[test]
fn a_ready_record_without_a_driver_is_the_default_drivers() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![record(ID_A, "ready", None)]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("ec2", &log))];
    doc(&env.run(&["lease", "renew", ID_A], &drivers, &[]));
    doc(&env.run(&["lease", "release", ID_A], &drivers, &[]));
    // Neither renew nor release adds the field.
    assert_eq!(env.records()[0].driver, None);
    assert_eq!(log_of(&log).len(), 5);
}

#[test]
fn a_driver_this_build_does_not_have_fails_without_its_name() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("secretname"))]);
    let before = std::fs::read(env.state_dir().join("leases.json")).unwrap();
    for sub in ["renew", "release"] {
        let out = env.run(&["lease", sub, ID_A], &[], &[]);
        assert_eq!(out.exit_code, 1);
        assert_eq!(
            err(&out)["message"],
            format!(
                "agentspace lease {sub} failed: The lease was placed by a driver this agentspace \
                 does not have. Nothing was changed."
            )
        );
    }
    assert_eq!(
        std::fs::read(env.state_dir().join("leases.json")).unwrap(),
        before
    );
}

#[test]
fn renew_with_a_state_folder_and_no_home_finds_its_errors_first() {
    let env = Env::without_home();
    env.put(vec![record(ID_B, "pending", None)]);
    assert_eq!(env.run(&["lease", "renew", ID_A], &[], &[]).exit_code, 3);
    assert_eq!(env.run(&["lease", "renew", ID_B], &[], &[]).exit_code, 4);
}

// release

#[test]
fn release_records_released_before_it_deletes_and_a_retry_finishes() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let fake = Fake::new("fake", &log);
    fake.release_failures.set(1);
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(&["lease", "release", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 1);
    assert!(
        err(&out)["message"]
            .as_str()
            .unwrap()
            .starts_with("agentspace lease release failed: The lease's local key")
    );
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(
        log_of(&log),
        vec![format!("check_release {ID_A}"), format!("release {ID_A}")]
    );
    let first = env.records()[0].released_at.clone();

    let d = doc(&env.run(&["lease", "release", ID_A], &drivers, &[]));
    assert_eq!(d["state"], "released");
    assert_eq!(d["released_at"].as_str(), first.as_deref());
    assert!(d.get("ssh").is_none() && d.get("expires_at").is_some());
    assert_eq!(log_of(&log).len(), 4);
}

#[test]
fn release_of_a_pending_lease_asks_no_driver_and_needs_no_home() {
    let env = Env::without_home();
    env.put(vec![record(ID_A, "pending", None)]);
    let d = doc(&env.run(&["lease", "release", ID_A], &[], &[]));
    assert_eq!(d["state"], "released");
    assert_eq!(d["released_at"], format_time(NOW));
    assert!(d.get("expires_at").is_none());
}

#[test]
fn release_of_an_unsatisfiable_lease_changes_nothing() {
    let env = Env::without_home();
    env.put(vec![record(ID_A, "unsatisfiable", Some("gone"))]);
    let before = std::fs::read(env.state_dir().join("leases.json")).unwrap();
    let d = doc(&env.run(&["lease", "release", ID_A], &[], &[]));
    assert_eq!(d["state"], "unsatisfiable");
    assert_eq!(
        std::fs::read(env.state_dir().join("leases.json")).unwrap(),
        before
    );
}

#[test]
fn release_of_a_ready_lease_with_no_home_fails_with_no_home() {
    let env = Env::without_home();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(&["lease", "release", ID_A], &drivers, &[]);
    assert!(
        err(&out)["message"]
            .as_str()
            .unwrap()
            .starts_with("agentspace lease release failed: The home folder is not set")
    );
    assert_eq!(env.records()[0].state, "ready");
}

/// The build holds the EC2 driver, and only it (E0.05-T04-S01): without the registration, no
/// command can place a lease.
#[test]
fn the_build_holds_the_ec2_driver() {
    let names: Vec<&str> = super::drivers().iter().map(|d| d.name()).collect();
    assert_eq!(names, vec!["ec2"]);
}

// check_pending, release of a pending lease, and the operator program

/// The log's `check_pending` lines.
fn checks(log: &Log) -> Vec<String> {
    log_of(log)
        .into_iter()
        .filter(|l| l.starts_with("check_pending"))
        .collect()
}

#[test]
fn get_of_a_pending_lease_checks_it_and_never_writes_the_state_file() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let before = std::fs::read(env.state_dir().join("leases.json")).unwrap();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(&["lease", "get", ID_A], &drivers, &[]);
    assert_eq!(doc(&out)["state"], "pending");
    assert_eq!(
        checks(&log),
        vec![format!(
            "check_pending {ID_A} demo operator=Some(Some(\"agentspace-operator.exe\")) \
             proxy=None ssh=Some(\".ssh\")"
        )]
    );
    assert_eq!(
        std::fs::read(env.state_dir().join("leases.json")).unwrap(),
        before
    );
}

#[test]
fn get_of_a_pending_lease_passes_the_transport_override_and_ssh_folder() {
    let mut env = Env::new();
    env.vars
        .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "stand-in ssh".into());
    env.vars.insert(
        "AGENTSPACE_SSH_DIR".to_owned(),
        env.dir.path().join("sshdir").into_os_string(),
    );
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    env.run(&["lease", "get", ID_A], &drivers, &[]);
    let line = checks(&log).remove(0);
    assert!(line.contains("proxy=Some(\"stand-in ssh\")"), "{line}");
    assert!(line.contains("ssh=Some(\"sshdir\")"), "{line}");
}

/// A check that panics is dropped: nothing is said of it. What a check answers is told on stderr alone
/// (wait.rs, #0532).
#[test]
fn get_drops_a_check_that_panics() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let mut fake = Fake::new("fake", &log);
    fake.check_panics = true;
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(&["lease", "get", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 0);
    assert!(out.stderr.is_empty());
    assert_eq!(doc(&out)["state"], "pending");
    assert_eq!(checks(&log).len(), 1);
}

#[test]
fn get_checks_only_a_pending_lease_with_a_driver_this_build_has() {
    let env = Env::new();
    env.put(vec![
        record(ID_A, "ready", Some("fake")),
        record(ID_B, "pending", None),
    ]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    env.run(&["lease", "get", ID_A], &drivers, &[]);
    env.run(&["lease", "get", ID_B], &drivers, &[]);
    env.put(vec![record(ID_A, "pending", Some("gone"))]);
    let out = env.run(&["lease", "get", ID_A], &drivers, &[]);
    assert_eq!(doc(&out)["state"], "pending");
    assert!(checks(&log).is_empty());
}

#[test]
fn get_prints_a_pending_lease_when_its_check_has_no_context() {
    // No home, so no context: the check is dropped and the lease is printed.
    let env = Env::without_home();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let out = env.run(&["lease", "get", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 0);
    assert!(checks(&log).is_empty());
}

#[test]
fn list_never_checks_a_pending_lease() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    env.run(&["lease", "list"], &drivers, &[]);
    assert!(log_of(&log).is_empty());
}

#[test]
fn release_of_a_pending_lease_with_a_driver_hands_it_to_the_driver() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let d = doc(&env.run(&["lease", "release", ID_A], &drivers, &[]));
    assert_eq!(d["state"], "released");
    assert_eq!(
        log_of(&log),
        vec![format!("check_release {ID_A}"), format!("release {ID_A}")]
    );
    assert_eq!(env.records()[0].state, "released");
}

#[test]
fn release_of_a_pending_lease_whose_delete_fails_stays_released_and_a_retry_finishes() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let log = Log::default();
    let fake = Fake::new("fake", &log);
    fake.release_failures.set(1);
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let out = env.run(&["lease", "release", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 1);
    assert_eq!(env.records()[0].state, "released");
    let d = doc(&env.run(&["lease", "release", ID_A], &drivers, &[]));
    assert_eq!(d["state"], "released");
}

/// The Context's operator program in a world with the given variables, own executable and
/// working folder.
fn operator_program_of(
    vars: &[(&str, &str)],
    own_exe: &Path,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    let map: HashMap<String, OsString> = vars
        .iter()
        .map(|(k, v)| ((*k).to_owned(), OsString::from(*v)))
        .collect();
    // No ssh is named and no `SystemRoot` is given, so this world can find no ssh; and no command
    // runs in it.
    let var = move |name: &str| map.get(name).cloned();
    let now = || NOW;
    let new_id = String::new;
    let world = World {
        var: &var,
        cwd,
        own_exe,
        now: &now,
        sleep: &|_: std::time::Duration| {},
        reach_bound: std::time::Duration::from_secs(60),
        new_id: &new_id,
        drivers: &[],
        token: &crate::commands::NoTokenStep,
        talk: &TalkStandIn::default(),
    };
    super::support::context_operator_program(&world)
}

#[test]
fn the_operator_program_is_beside_the_cli_by_default() {
    let dir = tempfile::TempDir::new().unwrap();
    let exe = dir.path().join("bin").join("agentspace.exe");
    let beside = dir.path().join("bin").join("agentspace-operator.exe");
    assert_eq!(
        operator_program_of(&[], &exe, Some(dir.path())),
        Some(beside.clone())
    );
    // Empty is unset, and AGENTSPACE_OPERATOR_CMD is not read.
    assert_eq!(
        operator_program_of(
            &[
                ("AGENTSPACE_PROVISION_CMD", ""),
                ("AGENTSPACE_OPERATOR_CMD", "other.exe")
            ],
            &exe,
            Some(dir.path())
        ),
        Some(beside)
    );
}

#[test]
fn the_operator_program_is_agentspace_provision_cmd_made_full() {
    let dir = tempfile::TempDir::new().unwrap();
    let exe = dir.path().join("bin").join("agentspace.exe");
    let full = dir.path().join("stand-in.cmd");
    assert_eq!(
        operator_program_of(
            &[("AGENTSPACE_PROVISION_CMD", full.to_str().unwrap())],
            &exe,
            None
        ),
        Some(full)
    );
    assert_eq!(
        operator_program_of(
            &[("AGENTSPACE_PROVISION_CMD", "rel.cmd")],
            &exe,
            Some(dir.path())
        ),
        Some(dir.path().join("rel.cmd"))
    );
    assert_eq!(
        operator_program_of(&[("AGENTSPACE_PROVISION_CMD", "rel.cmd")], &exe, None),
        None
    );
}

/// The lease CLI's `touch`, and `touched_at` (E1.05-T01-S03, #0432).
mod touch;

/// What `create` says of how it read a request, and what it asks (E1.20-T01-S08, #0685).
mod reading;

mod asked_by;
mod board;
/// The name a `ready` `create` gives its host in the console (E1.15-T02-S14, #0585).
mod console_name;
/// The lease CLI's `--gpu` (E1.15-T01-S01, #0544).
mod gpu;

/// The lease CLI's `--class` (E1.15-T02-S12, #0574).
mod class;
/// The lease CLI's `--for` (#0664).
mod for_project;
/// The project check (E1.13-T01-S07, #0515).
mod known_project;
/// The lease CLI's `--label` (E1.15-T02-S15, #0586).
mod label;
/// The lease CLI's `--memory` and `--disk` (E1.16-T01-S06, #0606).
mod memory_disk;
/// The lease CLI's `--plan` (E0.10-T03-S01, #0219).
mod plan;
/// The memory a plan's lease asks for (E1.16-T02-S01, #0608).
mod plan_memory;
/// `project create` (E1.13-T01-S06, #0510).
pub(crate) mod project;
/// How `touch` and `renew` reach the lease's host (E1.08-T01-S02, #0469).
mod reach;
/// The lease CLI's `--resident` (E1.2-T03-S03, #0352).
mod resident;
/// Disk retention across a lease change (D265, #0747).
mod retention;
/// The sign-in check (E1.12-T01-S01, #0502).
mod sign_in;
/// The lease CLI's `--wait` (E1.05-T01-S01, #0429).
mod wait;

include!("named_host_tests.rs");
