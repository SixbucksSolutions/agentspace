//! What a run does for the leases that ask for a disk, through its own step 9, in a quick start and at a
//! full run's end, over a stand-in for EC2 and one for ssh (docs/operator.md, provision, step 9; D217 K3 to
//! K6, D219 N3), on a Linux host and a Windows one.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Off Windows no certificate can be issued** (agentspace-credential, `other.rs`), so a lease that step 9
//!   would make `ready` fails there for want of a certificate authority. [`Case::is_placed`] takes that
//!   failure for the placing: a lease whose disks are not ready never gets as far.
//! - **Every call of AWS and of ssh first shows that no lock is held**, by taking both.
//! - A run that is cut off is one whose stand-in panics as a call returns, so that nothing after it happens.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use agentspace_hosts::{Fingerprint, Host, HostState, SetupCause};
use agentspace_operator_api::{AwsError, Call, DiskStep};
use agentspace_state::Record;
use serde_json::{Value, json};

use super::*;
use crate::disks::ec2_stand_in::{
    Ec2, INSTANCE, PROJECT, REGION, SECOND, VOLUME, Vol, is_change, vol,
};
use crate::tests::{FakeAws, FakeSay, World};

struct NoHost;

impl Remote for NoHost {
    fn ssh(&self, _: &[&str], _: Option<&str>) -> Result<i32, Failure> {
        panic!("No ssh was expected");
    }
    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        panic!("No scp was expected");
    }
}

impl Clock for NoHost {
    fn now(&self) -> Duration {
        panic!("No wait was expected");
    }
    fn utc_now(&self) -> SystemTime {
        panic!("No wait was expected");
    }
    fn sleep(&self, _: Duration) {
        panic!("No wait was expected");
    }
}

fn no_sign() -> Result<(), Failure> {
    panic!("No connection was expected");
}

fn no_scratch() -> Result<(), Failure> {
    panic!("No scratch check was expected");
}

/// Tools for a run whose leases ask for no disk: whatever uses one of them fails its test.
pub(crate) fn no_host_tools(platform: &str) -> Tools<'static> {
    Tools {
        end: None,
        restore: None,
        place: agentspace_driver_ec2::place_pending_after_end,
        remote: &NoHost,
        clock: &NoHost,
        seam: agentspace_platforms::for_platform(platform).unwrap(),
        sign: &no_sign,
        scratch: &no_scratch,
    }
}

/// Runs `act` on the host `key` with [`no_host_tools`].
pub(crate) fn with_no_host<T>(
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    act: impl FnOnce(&On<'_>) -> T,
) -> T {
    act(&On {
        tools: &no_host_tools(&key.platform),
        aws,
        say,
        key,
        id: crate::tests::ID,
        region: "us-east-2",
        stack: &key.stack_name(),
    })
}

/// A platform, its hosts' type, and two disks a lease on it can ask for.
type On1 = (&'static str, &'static str, [&'static str; 2]);
const LINUX: On1 = ("linux/arm64", "m9g.xlarge", ["git-repo", "9876-scratch"]);
const WINDOWS: On1 = ("windows/amd64", "m8a.4xlarge", ["D", "E"]);
const EACH: [On1; 2] = [LINUX, WINDOWS];

const STACKS: &str = "cloudformation describe-stacks";
const LIVE: &str = "2099-01-01T00:00:00Z";
/// The start of the reason of a lease that step 9 tried to make `ready` where there is no certificate
/// authority.
const NO_CA: &str = "agentspace's certificate authority has not been set up";

/// Whether a run is a quick start or a full run, which is asked of its step 9 and end alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Quick,
    Full,
}
const FULL: Run = Run::Full;

/// The clock, where a sleep takes no time.
#[derive(Default)]
struct Slept(Cell<Duration>);

impl Clock for Slept {
    fn now(&self) -> Duration {
        self.0.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.0.set(self.0.get() + d);
    }
}

/// What a run is cut off after, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    After(&'static str),
    /// The host's step that sets a disk up.
    SetUp,
}

/// A project's host with its disks, its leases and what its last run left.
struct Case {
    world: World,
    key: HostKey,
    ec2: Ec2,
    machine_type: &'static str,
    rest: FakeAws,
    /// The previous hold seen at run start and the inventory of kept disks.
    settled: Option<i64>,
    kept: Option<Value>,
    /// Every AWS call, those that are not EC2's among them.
    operations: RefCell<Vec<String>>,
    ssh: RefCell<Vec<String>>,
    signed: Cell<usize>,
    /// The disks whose set-up exits with a code of its own on the host.
    broken: RefCell<Vec<(&'static str, i32)>>,
    cut: Cell<Option<Cut>>,
    /// The leases that take the file's place as the host first sets a disk up.
    then: RefCell<Option<Vec<Record>>>,
    /// What every check of a GPU answers.
    gpu_line: Option<&'static str>,
    last_is_gpu: Cell<bool>,
    /// The status of the host's stack, or the text a read of it fails with, in place of one that is done.
    stack: Cell<Option<Result<&'static str, &'static str>>>,
}

fn requested_disks(disks: &[(&str, i32)]) -> Vec<agentspace_state::Disk> {
    disks
        .iter()
        .map(|(name, gib)| agentspace_state::Disk {
            name: name.to_string(),
            from: None,
            gib: *gib,
            iops: None,
            mbps: None,
        })
        .collect()
}

fn lease(n: u32, (platform, ..): On1, state: &str, disks: &[(&str, i32)]) -> Record {
    let windows = platform == "windows/amd64";
    let ready = state == "ready";
    Record {
        gpu: None,
        class: None,
        memory_gib: None,
        fast_scratch: false,
        disks: disks
            .iter()
            .map(|(name, gib)| agentspace_state::Disk {
                name: name.to_string(),
                from: None,
                gib: *gib,
                iops: None,
                mbps: None,
            })
            .collect(),
        for_project: None,
        label: None,
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        touched_at: None,
        disks_end: false,
        retain: Vec::new(),
        silent: false,
        continues: None,
        id: id(n),
        project: PROJECT.to_string(),
        state: state.to_string(),
        platform: platform.to_string(),
        host: None,
        profile: if windows {
            "agent-windows"
        } else {
            "agent-linux"
        }
        .to_string(),
        size: if windows { "xl" } else { "m" }.to_string(),
        ttl_seconds: 3600,
        created_at: "2026-12-27T10:00:00Z".to_string(),
        expires_at: ready.then(|| LIVE.to_string()),
        released_at: (state == "released").then(|| "2026-12-27T11:00:00Z".to_string()),
        ssh: ready.then(|| agentspace_state::Ssh {
            host_alias: format!("agentspace-demo-{}", &id(n)[..8]),
            user: if windows { "agent" } else { "ubuntu" }.to_string(),
        }),
        reasons: None,
        driver: Some("ec2".to_string()),
    }
}

fn id(n: u32) -> String {
    format!("8d41b6{n:02x}-0c3e-4f57-a1d9-2e6b7c8f9000")
}

/// A disk of the host's, attached and faster than a disk is made.
fn there(volume: &str, name: &str, gib: i64) -> Vol {
    let device = if name.len() == 1 { "xvdf" } else { "/dev/sdf" };
    vol(volume, name, gib).on(INSTANCE, "attached").at(device)
}

fn print() -> Fingerprint {
    Fingerprint {
        system: "1".repeat(64),
        ca: format!("SHA256:{}", "B".repeat(43)),
        claude_md: "absent".to_string(),
        localswim: "absent".to_string(),
        operator: "2".repeat(64),
    }
}

impl Case {
    fn new((platform, instance_type, _): On1, volumes: Vec<Vol>, leases: Vec<Record>) -> Case {
        let world = World::new("lease-disks");
        let key = HostKey::new(PROJECT, platform);
        let home = std::path::absolute(&world.ctx.home).unwrap();
        let mut host = Host::new(&key, HostState::Ready);
        host.region = Some(REGION.to_string());
        host.instance_id = Some(INSTANCE.to_string());
        host.instance_type = Some(instance_type.to_string());
        host.last_attempt_at = Some("2026-12-27T10:00:00Z".to_string());
        let hosts = agentspace_hosts::Hosts { hosts: vec![host] };
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &hosts, &held).unwrap();
        drop(held);
        let case = Case {
            world,
            ec2: Ec2::new(platform, volumes),
            machine_type: instance_type,
            key,
            rest: FakeAws::default(),
            settled: None,
            kept: None,
            operations: RefCell::default(),
            ssh: RefCell::default(),
            signed: Cell::new(0),
            broken: RefCell::default(),
            cut: Cell::new(None),
            then: RefCell::default(),
            gpu_line: None,
            last_is_gpu: Cell::new(false),
            stack: Cell::new(None),
        };
        case.write(leases);
        case
    }

    fn home(&self) -> PathBuf {
        std::path::absolute(&self.world.ctx.home).unwrap()
    }

    fn state_dir(&self) -> PathBuf {
        self.home().join(".agentspace")
    }

    fn write(&self, leases: Vec<Record>) {
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
        std::fs::write(self.state_dir().join("leases.json"), bytes).unwrap();
    }

    fn leases(&self) -> Vec<Record> {
        agentspace_state::read(&self.state_dir()).unwrap().leases
    }

    fn lease(&self, n: u32) -> Record {
        let mut leases = self.leases().into_iter();
        leases.find(|l| l.id == id(n)).expect("The lease")
    }

    fn host(&self) -> Host {
        let hosts = agentspace_hosts::read(&self.home()).unwrap();
        agentspace_hosts::host_for_keyed(&hosts, &self.key)
            .unwrap()
            .clone()
    }

    fn note(&self) -> Option<SetupCause> {
        agentspace_hosts::read_run_note(&self.home(), &self.key).map(|n| n.cause)
    }

    fn volumes(&self) -> Vec<Vol> {
        self.ec2.volumes.borrow().clone()
    }

    /// A person's own file at the alias of the lease `n`, so that nothing of the lease's MAY be written.
    fn put_a_persons_alias(&self, n: u32) {
        let aliases = self.home().join(".ssh").join("agentspace.d");
        std::fs::create_dir_all(&aliases).unwrap();
        let alias = format!("agentspace-demo-{}", &id(n)[..8]);
        std::fs::write(aliases.join(alias), "# a person's file\n").unwrap();
    }

    /// Neither the lease state lock nor `hosts.lock` is held.
    fn no_lock_is_held(&self) {
        let hosts = agentspace_hosts::try_lock(&self.home()).unwrap();
        assert!(hosts.is_some(), "hosts.lock is held at a call");
        drop(hosts);
        // One that is held would be waited for, and then fail.
        assert!(
            agentspace_state::lock(&self.state_dir()).is_ok(),
            "The lease state lock is held at a call"
        );
    }

    fn cut_after(&self, cut: Cut) {
        if self.cut.get() == Some(cut) {
            self.cut.set(None);
            panic!("The run was cut off");
        }
    }

    fn try_run(&self, run: Run) {
        self.run_using(
            run,
            agentspace_driver_ec2::place_pending_after_end,
            &no_scratch,
        );
    }

    fn run_using(
        &self,
        run: Run,
        place: crate::provision::Place,
        scratch: &dyn Fn() -> Result<(), Failure>,
    ) {
        let platform = agentspace_platforms::for_platform(&self.key.platform).unwrap();
        let clock = Slept::default();
        let keep = self.leases().into_iter().flat_map(|r| r.retain).collect();
        let tools = Tools {
            end: self.settled,
            restore: self.kept.is_some().then_some(&keep),
            place,
            remote: self,
            clock: &clock,
            seam: platform,
            sign: &|| {
                self.signed.set(self.signed.get() + 1);
                Ok(())
            },
            scratch,
        };
        let say = FakeSay::default();
        let env = |name: &str| (name == "AGENTSPACE_PROXY_COMMAND").then(|| "proxy %h".into());
        let _run_lock = agentspace_hosts::try_run_lock_keyed(&self.home(), &self.key)
            .unwrap()
            .expect("No run is left holding the host");
        let ctx = &self.world.ctx;
        match run {
            Run::Quick => {
                let ended = self.world.run(|seams| {
                    crate::provision::start_quickly_of(
                        ctx,
                        &self.key,
                        &self.host(),
                        &say,
                        self,
                        seams,
                        &tools,
                        &env,
                    )
                });
                assert_eq!(ended, Ok(true));
            }
            Run::Full => {
                let on = On {
                    tools: &tools,
                    aws: self,
                    say: &say,
                    key: &self.key,
                    id: INSTANCE,
                    region: REGION,
                    stack: &self.host().stack,
                };
                crate::provision::finish_full_run_of(ctx, &on, &print(), &env).unwrap();
            }
        }
    }

    /// One run to its end, which every run here has, and its log's lines from the record on.
    fn run(&self, run: Run) -> Vec<String> {
        let _ = std::fs::remove_file(self.log());
        self.operations.borrow_mut().clear();
        self.ssh.borrow_mut().clear();
        self.ec2.calls();
        self.try_run(run);
        let head = ["quick begun", "start done", "record done", "run done"];
        let mut lines = self.lines();
        lines.retain(|l| !head.contains(&l.as_str()));
        lines
    }

    fn log(&self) -> PathBuf {
        agentspace_hosts::host_log_path_keyed(&self.home(), &self.key)
    }

    fn lines(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.log()).unwrap_or_default();
        text.lines().map(crate::tests::said).collect()
    }

    /// Whether step 9 made the lease `n` `ready`, or off Windows, as far as it goes there ([`NO_CA`]).
    fn is_placed(&self, n: u32) -> bool {
        if cfg!(windows) {
            return self.lease(n).state == "ready";
        }
        let tried = format!("place failed lease={} reason={NO_CA}", id(n));
        self.lines().iter().any(|l| l.starts_with(&tried))
    }

    /// The calls of the last run that change something.
    fn changes(&self) -> Vec<String> {
        let calls = self.operations.borrow();
        let changes = calls
            .iter()
            .filter(|c| is_change(c) && !c.contains(" create-tags"));
        changes.filter(|c| c.starts_with("ec2 ")).cloned().collect()
    }

    /// The calls of the last run about a volume, an instance or the host's stack.
    fn reads(&self) -> usize {
        let calls = self.operations.borrow();
        let reads = |c: &&String| c.starts_with("ec2 describe-") || c.starts_with(STACKS);
        calls.iter().filter(reads).count()
    }

    /// The reads of the host's stack in the last run.
    fn stack_reads(&self) -> Vec<String> {
        let calls = self.operations.borrow();
        let reads = calls.iter().filter(|c| c.starts_with(STACKS));
        reads.cloned().collect()
    }

    fn restore(&self, volume: &str, name: &str, gib: i64) -> String {
        let seam = agentspace_platforms::for_platform(&self.key.platform).unwrap();
        let script = seam
            .disk_script(DiskStep::Restore { volume, name, gib })
            .unwrap();
        assert!(script.contains(if self.key.platform == WINDOWS.0 {
            "-Restore -Volume "
        } else {
            "restore --volume "
        }));
        seam.remote_command(&script).unwrap()
    }

    /// The text ssh sends for the set-up of a disk.
    fn set_up(&self, volume: &str, name: &str, gib: i64) -> String {
        let seam = agentspace_platforms::for_platform(&self.key.platform).unwrap();
        let step = DiskStep::SetUp { volume, name, gib };
        seam.remote_command(&seam.disk_script(step).unwrap())
            .unwrap()
    }
}

impl Aws for Case {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        self.no_lock_is_held();
        let line = format!(
            "{} {} {}",
            call.service,
            call.operation,
            call.args.join(" ")
        );
        if call.operation == "create-volume"
            && let Some(due) = self.settled
        {
            assert!(line.contains(&format!(
                "Key=agentspace-made-after,Value={}",
                agentspace_state::format_time(due)
            )));
        }
        self.operations.borrow_mut().push(line);
        let answer = match call.operation {
            "describe-instances" => self.ec2.call(call).map(|mut answer| {
                let machine = &mut answer["Reservations"][0]["Instances"][0];
                machine["InstanceId"] = json!(INSTANCE);
                machine["InstanceType"] = json!(self.machine_type);
                machine["LaunchTime"] = json!("2020-01-01T00:00:00+00:00");
                answer
            }),
            "describe-snapshots"
                if self.kept.is_some()
                    && call.args.contains(&"Name=tag-key,Values=agentspace-kept") =>
            {
                assert_eq!(call.region, REGION);
                assert!(
                    agentspace_hosts::try_run_lock_keyed(&self.home(), &self.key)
                        .unwrap()
                        .is_none()
                );
                Ok(self.kept.clone().unwrap())
            }
            // The tags of a volume too, which a rename changes, and not the instance's.
            operation
                if operation == "describe-snapshots"
                    || operation.contains("volume")
                    || call.args.iter().any(|a| a.starts_with("vol-")) =>
            {
                assert_eq!(call.region, REGION);
                self.ec2.call(call)
            }
            "describe-stacks" if self.stack.get().is_some() => {
                assert_eq!(call.region, REGION);
                match self.stack.get().unwrap() {
                    Ok(status) => Ok(json!({"Stacks": [{"StackStatus": status}]})),
                    Err(text) => Err(AwsError::Failed(text.to_string())),
                }
            }
            "send-command" => {
                let gpu = call.args.contains(&crate::gpu::GPU_COMMENT);
                self.last_is_gpu.set(gpu);
                self.rest.call(call)
            }
            "get-command-invocation" if self.last_is_gpu.get() => Ok(json!({
                "Status": "Success",
                "StandardOutputContent": format!("{}\r\n", self.gpu_line.unwrap())
            })),
            _ => self.rest.call(call),
        };
        if let Some(Cut::After(operation)) = self.cut.get()
            && operation == call.operation
        {
            self.cut_after(Cut::After(operation));
        }
        answer
    }
}

impl Remote for Case {
    fn ssh(&self, _: &[&str], command: Option<&str>) -> Result<i32, Failure> {
        self.no_lock_is_held();
        let command = command.unwrap().to_string();
        self.ssh.borrow_mut().push(command.clone());
        let set_up = self.volumes().into_iter().find(|v| {
            if v.snapshot.is_some() {
                command == self.restore(&v.id, &v.name, v.figures.0)
            } else {
                command == self.set_up(&v.id, &v.name, v.figures.0)
            }
        });
        let Some(volume) = set_up else {
            return Ok(0);
        };
        assert!(
            matches!(&volume.attached, Some((i, s)) if i == INSTANCE && s == "attached"),
            "A disk is set up once it is attached"
        );
        if let Some(leases) = self.then.take() {
            self.write(leases);
        }
        self.cut_after(Cut::SetUp);
        let broken = self.broken.borrow();
        let code = broken.iter().find(|(name, _)| *name == volume.name);
        Ok(code.map_or(0, |(_, code)| *code))
    }

    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        panic!("Nothing is copied for a disk");
    }
}

fn done(placed: usize) -> String {
    format!("place done placed={placed}")
}

/// `lines` without the ones that say that a lease failed for want of a certificate authority, and with each
/// count of leases placed left out, which differ off Windows.
fn told(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| !l.contains(NO_CA))
        .map(|l| match l.strip_prefix("place done") {
            Some(_) => "place done".to_string(),
            None => l.clone(),
        })
        .collect()
}

// D261 G9. The data disk the copy came from can still be on the target host.
fn restore_lease(n: u32, on: On1, gib: i32) -> Record {
    let mut record = lease(n, on, "pending", &[(on.2[1], gib)]);
    record.disks[0].from = Some(format!("snap-{}", "a".repeat(17)));
    record
}

fn after_a_hold(on: On1, asks: &[(&str, i32)]) -> Case {
    let name = on.2[0];
    let mut prior = lease(1, on, "released", &[(name, 64)]);
    prior.disks_end = true;
    prior.expires_at = Some("2026-12-27T12:00:00Z".into());
    prior.retain = vec![name.to_owned()];
    let mut next = lease(2, on, "pending", asks);
    next.disks_end = true;
    next.created_at = "2026-12-27T11:01:00Z".into();
    let end = prior.released_at.clone().unwrap();
    let mut case = Case::new(on, vec![], vec![prior, next]);
    case.settled = agentspace_state::parse_time(&end);
    case.kept = Some(json!({"Snapshots": [{
        "SnapshotId": format!("snap-{}", "a".repeat(17)),
        "VolumeId": SECOND, "VolumeSize": 64, "State": "completed",
        "StartTime": "2026-12-27T11:00:10Z",
        "Tags": [
            {"Key":"agentspace-project", "Value":PROJECT},
            {"Key":"agentspace-platform", "Value":on.0},
            {"Key":"agentspace-kept", "Value":name},
            {"Key":"agentspace-kept-volume", "Value":SECOND},
            {"Key":"agentspace-kept-end", "Value":end}
        ]
    }]}));
    case
}

#[test]
fn even_a_plain_lease_waits_for_the_kept_disk_and_retries_the_same_volume() {
    for on in EACH {
        let name = on.2[0];
        for run in [Run::Quick, FULL] {
            let case = after_a_hold(on, &[]);
            case.broken.borrow_mut().push((name, 9));
            case.run(run);
            assert!(!case.is_placed(2));
            assert!(case.volumes().len() == 1 && case.volumes()[0].snapshot.is_some());
            assert!(case.ssh.borrow().contains(&case.restore(VOLUME, name, 64)));

            case.broken.borrow_mut().clear();
            case.run(run);
            assert!(case.is_placed(2));
            assert!(case.changes().is_empty());
            assert!(case.ssh.borrow().contains(&case.restore(VOLUME, name, 64)));
        }
    }
}

#[test]
fn a_larger_request_sets_the_size_of_the_return_itself() {
    for on in EACH {
        let name = on.2[0];
        let case = after_a_hold(on, &[(name, 128)]);
        case.run(FULL);
        assert!(case.is_placed(2));
        let disks = case.volumes();
        assert!(disks.len() == 1 && disks[0].snapshot.is_some());
        assert_eq!(disks[0].figures.0, 128);
        assert!(!case.changes().iter().any(|c| c.contains("modify-volume")));
        assert!(case.ssh.borrow().contains(&case.restore(VOLUME, name, 128)));
    }
}

#[test]
fn only_the_leases_this_host_can_take_size_a_return() {
    for on in EACH {
        let name = on.2[0];
        let case = after_a_hold(on, &[]);
        let mut leases = case.leases();
        let mut larger = lease(3, on, "pending", &[(name, 128)]);
        larger.size = "4xl".into();
        larger.created_at.clone_from(&leases[1].created_at);
        larger.disks_end = true;
        leases.push(larger);
        case.write(leases);
        case.run(FULL);
        assert!(case.is_placed(2));
        assert!(!case.is_placed(3));
        assert_eq!(case.volumes()[0].figures.0, 64);
    }
}

#[test]
fn a_pending_save_uses_the_attached_source_at_once() {
    for on in EACH {
        let name = on.2[0];
        let mut case = after_a_hold(on, &[(name, 64)]);
        case.kept.as_mut().unwrap()["Snapshots"][0]["State"] = json!("pending");
        case.ec2
            .volumes
            .borrow_mut()
            .push(there(SECOND, name, 64).tagged("agentspace-platform", on.0));
        case.run(Run::Quick);
        assert!(case.is_placed(2));
        assert!(case.changes().is_empty());
        assert!(case.ssh.borrow().contains(&case.restore(SECOND, name, 64)));
        assert!(!case.ssh.borrow().contains(&case.set_up(SECOND, name, 64)));
    }
}

#[test]
fn a_plain_lease_before_the_first_snapshot_mounts_the_original_without_formatting() {
    for on in EACH {
        let name = on.2[0];
        let mut case = after_a_hold(on, &[]);
        case.kept = Some(json!({"Snapshots":[]}));
        case.ec2
            .volumes
            .borrow_mut()
            .push(there(SECOND, name, 64).tagged("agentspace-platform", on.0));
        case.run(Run::Quick);
        assert!(case.is_placed(2));
        assert!(case.changes().is_empty());
        assert!(case.ssh.borrow().contains(&case.restore(SECOND, name, 64)));
        assert!(!case.ssh.borrow().contains(&case.set_up(SECOND, name, 64)));
    }
}

#[test]
fn an_end_new_since_the_run_began_leaves_the_new_lease_for_the_next_run() {
    for run in [Run::Quick, FULL] {
        let mut case = after_a_hold(LINUX, &[]);
        case.settled = None;
        case.kept = None;
        case.run(run);
        assert!(!case.is_placed(2));
        assert!(
            case.lines()
                .iter()
                .any(|line| line.contains("A hold ended during setup"))
        );
    }
}

#[test]
fn a_grow_limit_on_existing_disk_cannot_hold_plain_lease() {
    let on = LINUX;
    let name = on.2[0];
    let mut case = after_a_hold(on, &[]);
    case.kept.as_mut().unwrap()["Snapshots"][0]["State"] = json!("pending");
    case.ec2
        .volumes
        .borrow_mut()
        .push(there(SECOND, name, 64).tagged("agentspace-platform", on.0));
    let mut rows = case.leases();
    let mut larger = lease(3, on, "pending", &[(name, 128)]);
    larger.disks_end = true;
    larger.created_at.clone_from(&rows[1].created_at);
    let failure = crate::disks::ec2_stand_in::refusal("VolumeModificationRateExceeded");
    case.ec2.answers.borrow_mut().push((
        "ec2 modify-volume".to_string(),
        Err(AwsError::Failed(failure)),
    ));
    case.run(FULL);
    assert!(case.is_placed(2), "Plain lease alone failed control");
    rows.push(larger);
    case.write(rows);
    case.run(FULL);
    assert!(
        case.operations
            .borrow()
            .iter()
            .any(|s| s.starts_with("ec2 modify-volume"))
    );
    assert!(!case.is_placed(3));
    assert!(
        case.is_placed(2),
        "Failed grow on a pending save blocked a plain lease"
    );
}

#[test]
fn a_rejected_fifth_disk_does_not_grow_the_kept_disk() {
    let on = LINUX;
    let name = on.2[0];
    let mut case = after_a_hold(on, &[(name, 128), ("extra-disk", 32)]);
    case.kept.as_mut().unwrap()["Snapshots"][0]["State"] = json!("pending");
    for (idx, n) in [name, "second-src", "third-src", "fourth-src"]
        .iter()
        .enumerate()
    {
        let v = if idx == 0 {
            SECOND.to_owned()
        } else {
            format!("vol-{:017x}", 100 + idx)
        };
        let mut existing = there(&v, n, 64).tagged("agentspace-platform", on.0);
        existing = existing.at(["/dev/sdf", "/dev/sdg", "/dev/sdh", "/dev/sdi"][idx]);
        case.ec2.volumes.borrow_mut().push(existing);
    }
    case.run(FULL);
    assert!(
        case.lease(2).state == "unsatisfiable",
        "Request for fifth disk was not refused"
    );
    assert!(
        case.volumes()[0].figures.0 == 64,
        "An unsatisfiable lease grew the kept disk"
    );
}

#[test]
fn a_pending_sibling_bridges_the_hold_even_if_its_setup_fails() {
    let mut case = after_a_hold(LINUX, &[]);
    case.settled = None;
    case.kept = None;
    let mut rows = case.leases();
    rows[0].retain.clear();
    let mut earlier = lease(3, LINUX, "pending", &[(LINUX.2[1], 32)]);
    earlier.disks_end = true;
    case.broken.borrow_mut().push((LINUX.2[1], 9));
    earlier.created_at = "2026-12-27T10:59:00Z".to_string();
    rows.insert(1, earlier);
    case.write(rows);
    case.ec2
        .volumes
        .borrow_mut()
        .push(there(VOLUME, LINUX.2[0], 64).tagged("agentspace-platform", LINUX.0));
    assert!(matches!(
        agentspace_state::ends_before_run(&case.leases(), &case.key, agentspace_state::now()),
        agentspace_state::Ends::Live
    ));
    case.run(FULL);
    assert!(!case.is_placed(3));
    // W15. The pending sibling protected the hold at its end. Its
    // disk failure does not keep a plain lease from taking it over.
    assert!(case.is_placed(2));
    assert!(case.volumes().iter().any(|d| d.id == VOLUME));
}

fn offer_copy(case: &Case, source: &str, project: &str, state: &str) {
    let answer = json!({"Snapshots": [{
        "SnapshotId": format!("snap-{}", "a".repeat(17)),
        "StartTime": "2026-12-27T10:00:00Z", "State": state, "VolumeSize": 64,
        "Tags": [
            {"Key":"agentspace-project", "Value":project},
            {"Key":"agentspace-platform", "Value":case.key.platform},
            {"Key":"agentspace-copy", "Value":source}
        ]
    }]});
    case.ec2
        .answers
        .borrow_mut()
        .push(("ec2 describe-snapshots".into(), Ok(answer)));
}

#[test]
fn restore_beside_the_source_and_plain_growth_both_prohibit_formatting() {
    for on in EACH {
        let [source, target] = on.2;
        let original = there(VOLUME, source, 64);
        let record = restore_lease(1, on, 96);
        let case = Case::new(on, vec![original.clone()], vec![record.clone()]);
        offer_copy(&case, source, PROJECT, "completed");
        assert!(make(&case).0.ready().contains(&id(1)));
        let volumes = case.volumes();
        assert!(volumes.len() == 2 && volumes[0] == original);
        assert!(volumes[1].snapshot == record.disks[0].from);
        assert_eq!(volumes[1].figures, (96, 3_000, 125));
        assert!(case.ssh.borrow().last() == Some(&case.restore(SECOND, target, 96)));

        // The snapshot has since been deleted. Its origin stays on the volume.
        case.ec2.answers.borrow_mut().clear();
        case.write(vec![lease(2, on, "pending", &[(target, 128)])]);
        assert!(make(&case).0.ready().contains(&id(2)));
        assert!(case.ssh.borrow().last() == Some(&case.restore(SECOND, target, 128)));
        assert!(case.volumes()[0] == original);
    }
}

#[test]
fn a_cut_after_create_can_only_resume_the_same_restore_request() {
    for on in EACH {
        let [source, target] = on.2;
        let request = restore_lease(1, on, 64);
        let case = Case::new(on, vec![], vec![request.clone()]);
        offer_copy(&case, source, PROJECT, "completed");
        case.cut.set(Some(Cut::After("create-volume")));
        assert!(catch_unwind(AssertUnwindSafe(|| make(&case))).is_err());
        assert_eq!(case.volumes().len(), 1);
        case.operations.borrow_mut().clear();
        case.ec2.answers.borrow_mut().clear();
        case.write(vec![restore_lease(2, on, 64)]);
        assert!(make(&case).0.ready().is_empty());
        assert!(case.changes().is_empty());
        case.write(vec![request.clone()]);
        case.ec2.volumes.borrow_mut()[0].snapshot = Some(format!("snap-{}", "b".repeat(17)));
        assert!(make(&case).0.ready().is_empty());
        assert!(case.changes().is_empty());
        case.ec2.volumes.borrow_mut()[0].snapshot = request.disks[0].from.clone();
        case.broken.borrow_mut().push((target, 1));
        assert!(make(&case).0.ready().is_empty());
        case.broken.borrow_mut().clear();
        assert!(make(&case).0.ready().contains(&id(1)));
        assert!(case.ssh.borrow().last() == Some(&case.restore(VOLUME, target, 64)));
        assert_eq!(case.volumes().len(), 1);
        assert!(!case.changes().iter().any(|c| c.contains("create-volume")));
    }
}

#[test]
fn a_refused_restore_makes_no_sibling_or_empty_replacement_disk() {
    for on in EACH {
        let [source, target] = on.2;
        for (project, state, gib, exists) in [
            ("another", "completed", 64, false),
            (PROJECT, "pending", 64, false),
            (PROJECT, "completed", 32, false),
            (PROJECT, "completed", 64, true),
        ] {
            let mut request = restore_lease(1, on, gib);
            request
                .disks
                .insert(0, requested_disks(&[(source, 64)]).remove(0));
            let volumes = if exists {
                vec![there(VOLUME, target, 32)]
            } else {
                vec![]
            };
            let plain = lease(2, on, "pending", &[(target, 128)]);
            let case = Case::new(on, volumes, vec![request, plain]);
            offer_copy(&case, source, project, state);
            let progress = make(&case).0;
            assert!(progress.ready().is_empty());
            assert_eq!(progress.unready().len(), 2);
            assert!(case.changes().is_empty() && case.ssh.borrow().is_empty());
        }
    }
}

// ---- The order at step 9 --------------------------------------------------------------------------

/// B1 and B7: the lease with no disk is placed first, then the disk made, then its lease placed.
#[test]
fn a_lease_with_no_disk_is_placed_before_any_disk_is_made() {
    for on in EACH {
        let name = on.2[0];
        for run in [Run::Quick, FULL] {
            let leases = vec![
                lease(1, on, "pending", &[(name, 100)]),
                lease(2, on, "pending", &[]),
            ];
            let case = Case::new(on, vec![], leases);
            let lines = case.run(run);
            assert_eq!(
                told(&lines),
                [
                    "place done".to_string(),
                    format!("disk begun disk={name}"),
                    format!("disk done disk={name}"),
                    "place done".to_string(),
                ],
                "{run:?} {lines:?}"
            );
            assert!(case.is_placed(1) && case.is_placed(2), "{lines:?}");
            let first = |start: &str| lines.iter().position(|l| l.starts_with(start)).unwrap();
            if cfg!(windows) {
                assert_eq!(lines[0], done(1));
            } else {
                let plain = first(&format!("place failed lease={}", id(2)));
                assert!(plain < first("disk begun"), "{lines:?}");
            }
            // The disk is there, attached, of the size asked and at the lowest speed.
            let made = &case.volumes()[0];
            assert_eq!(made.figures, (100, 3_000, 125));
            assert_eq!(
                *case.ssh.borrow().last().unwrap(),
                case.set_up(VOLUME, name, 100)
            );
            assert_eq!(case.signed.get(), case.ssh.borrow().len());
        }
    }
}

/// B1: with no lease that asks for a disk, a run is what it was before v1.16, whatever disks the host has,
/// and K4: nothing touches one that no lease asks for.
#[test]
fn a_run_with_no_lease_that_asks_for_a_disk_asks_nothing_of_the_hosts_disks() {
    for on in EACH {
        for run in [Run::Quick, FULL] {
            for leases in [
                vec![],
                vec![lease(1, on, "pending", &[])],
                // One that asked for the disk is released, or is there no longer.
                vec![
                    lease(1, on, "released", &[(on.2[0], 100)]),
                    lease(2, on, "pending", &[]),
                ],
                vec![lease(1, on, "ready", &[(on.2[0], 500)])],
            ] {
                let case = Case::new(on, vec![there(VOLUME, on.2[0], 100)], leases);
                let before = format!("{:?}", case.volumes());
                let lines = case.run(run);
                assert_eq!(told(&lines), ["place done"], "{lines:?}");
                let operations = case.operations.borrow();
                assert!(
                    operations.iter().all(|o| !o.contains("volume")),
                    "{operations:?}"
                );
                assert!(case.ssh.borrow().is_empty() && case.signed.get() == 0);
                assert_eq!(format!("{:?}", case.volumes()), before);
            }
        }
    }
}

/// B2: a stopped host whose disk is there and right costs four AWS calls, all reads, the stack's among them
/// (D252 A8), and nothing is asked to change. A second disk costs one more, since the instance, the stack and
/// the host's disks are read once.
#[test]
fn a_disk_that_is_there_and_right_costs_four_reads_and_no_change() {
    for on in EACH {
        let [one, two] = on.2;
        let volumes = || vec![there(VOLUME, one, 100), there(SECOND, two, 100).at("xvdg")];
        let reads = |disks: &[(&str, i32)]| {
            let case = Case::new(on, volumes(), vec![lease(1, on, "pending", disks)]);
            let before = format!("{:?}", case.volumes());
            case.run(Run::Quick);
            assert!(case.is_placed(1));
            assert_eq!(case.changes(), Vec::<String>::new(), "{disks:?}");
            assert_eq!(format!("{:?}", case.volumes()), before);
            let ssh = case.ssh.borrow().len();
            assert_eq!(case.signed.get(), ssh);
            (case.reads(), ssh)
        };
        let (none, no_ssh) = reads(&[]);
        assert_eq!(no_ssh, 0);
        // A Linux host is asked first whether it can take the name.
        let each = if on == LINUX { 2 } else { 1 };
        assert_eq!(reads(&[(one, 100)]), (none + 4, each));
        // Less than is there is asked for nothing: a disk is never shrunk or slowed.
        assert_eq!(reads(&[(one, 32)]), (none + 4, each));
        assert_eq!(reads(&[(one, 100), (two, 64)]), (none + 5, 2 * each));
    }
}

/// B1 (4): a lease that arrives while a disk is made is served by the same run, and one that is released
/// meanwhile is neither placed nor said to have failed.
#[test]
fn a_lease_that_comes_or_goes_while_a_disk_is_made_is_seen() {
    for on in EACH {
        let [one, two] = on.2;
        let first = lease(1, on, "pending", &[(one, 100)]);
        let case = Case::new(on, vec![], vec![first.clone()]);
        *case.then.borrow_mut() = Some(vec![first, lease(2, on, "pending", &[(two, 64)])]);
        let lines = case.run(Run::Quick);
        assert_eq!(
            told(&lines),
            [
                "place done".to_string(),
                format!("disk begun disk={one}"),
                format!("disk done disk={one}"),
                "place done".to_string(),
                format!("disk begun disk={two}"),
                format!("disk done disk={two}"),
                "place done".to_string(),
            ]
        );
        assert!(case.is_placed(1) && case.is_placed(2));

        let case = Case::new(on, vec![], vec![lease(1, on, "pending", &[(one, 100)])]);
        case.broken.borrow_mut().push((one, 1));
        *case.then.borrow_mut() = Some(vec![lease(1, on, "released", &[(one, 100)])]);
        let lines = case.run(Run::Quick);
        assert_eq!(told(&lines).len(), 4, "{lines:?}");
        assert!(lines.iter().all(|l| !l.starts_with("place failed")));
        // The disk stays with the project.
        assert_eq!(case.volumes().len(), 1);
        assert_eq!(case.lease(1).state, "released");
    }
}

/// D217 K3: a lease that is released while its first disk is made has no second one made, and another lease
/// that asks for that second one still gets it.
#[test]
fn a_lease_that_is_released_has_no_more_disks_made() {
    for on in EACH {
        let [one, two] = on.2;
        let both = |state: &str| lease(1, on, state, &[(one, 100), (two, 64)]);
        let other = lease(2, on, "pending", &[(two, 32)]);
        for shared in [false, true] {
            let leases = |state: &str| match shared {
                true => vec![both(state), other.clone()],
                false => vec![both(state)],
            };
            let case = Case::new(on, vec![], leases("pending"));
            *case.then.borrow_mut() = Some(leases("released"));
            let lines = case.run(Run::Quick);
            let made: Vec<_> = case.volumes().iter().map(|v| v.figures.0).collect();
            // The second is made at the size of the lease that is still there.
            let want: &[i64] = if shared { &[100, 32] } else { &[100] };
            assert_eq!(made, want, "{lines:?}");
            assert_eq!(case.lease(1).state, "released");
            assert!(!shared || case.is_placed(2));
        }
    }
}

/// D217 R1: between two disks the run places again, so a plain lease that comes while the first is made, and
/// a lease whose own disk is done, are placed before the second is begun.
#[test]
fn no_lease_waits_for_a_disk_it_did_not_ask_for() {
    for on in EACH {
        let [one, two] = on.2;
        let (first, both) = (
            lease(1, on, "pending", &[(one, 100)]),
            lease(2, on, "pending", &[(one, 100), (two, 64)]),
        );
        let plain = lease(3, on, "pending", &[]);
        let case = Case::new(on, vec![], vec![first.clone(), both.clone()]);
        *case.then.borrow_mut() = Some(vec![first, both, plain]);
        let lines = case.run(Run::Quick);
        let begun = format!("disk begun disk={two}");
        let second = lines.iter().position(|l| *l == begun).unwrap();
        let placed = lines[..second]
            .iter()
            .rposition(|l| l.starts_with("place done"));
        let between = &lines[placed.unwrap()..second];
        // Off Windows a lease that is tried fails, for want of a CA, and is named.
        if cfg!(windows) {
            assert_eq!(between[0], done(2), "{lines:?}");
        } else {
            let tried = |n: u32| between.iter().any(|l| l.contains(&id(n)));
            assert!(tried(1) && tried(3) && !tried(2), "{lines:?}");
        }
        assert!(case.is_placed(1) && case.is_placed(2) && case.is_placed(3));
        // The first `place done`, one after each disk.
        let calls = lines.iter().filter(|l| l.starts_with("place done"));
        assert_eq!(calls.count(), 3, "{lines:?}");
    }
}

/// D217 M2 and K3: a lease that asks for memory and a disk gets the disk only on a host with the memory. On one
/// without, no disk is read or made for it, and it is refused while another lease holds the host.
#[test]
fn a_lease_with_too_little_memory_on_its_host_has_no_disk_made() {
    for on in EACH {
        let name = on.2[0];
        // The most its size can have is more than its host has.
        let most = if on.0 == "windows/amd64" { 128 } else { 32 };
        for (gib, held, met) in [(1, true, true), (1, false, true), (most, true, false)] {
            let mut asks = lease(1, on, "pending", &[(name, 100)]);
            asks.memory_gib = Some(gib);
            let mut leases = vec![asks];
            leases.extend(held.then(|| lease(2, on, "ready", &[])));
            let case = Case::new(on, vec![], leases);
            let lines = case.run(Run::Quick);
            assert_eq!(case.volumes().len(), usize::from(met), "{lines:?}");
            if met {
                assert!(case.is_placed(1), "{lines:?}");
                continue;
            }
            let made = case.operations.borrow();
            assert!(made.iter().all(|o| !o.contains("volume")), "{made:?}");
            let after = case.lease(1);
            assert_eq!(after.state, "unsatisfiable");
            assert_eq!(after.reasons.unwrap()[0].code, "no_capacity");
            assert_eq!(case.note(), None);
        }
    }
}

// ---- Failures ------------------------------------------------------------------------------------

/// B5, B6, B9 and B10: a disk whose step on the host does not exit 0 leaves its lease `pending`, everything
/// made for it as it is, and the host `ready`; a lease that does not ask for it is placed.
#[test]
fn a_lease_is_not_placed_with_a_disk_whose_host_step_failed() {
    for on in EACH {
        let [one, two] = on.2;
        for code in [1, 2, 255] {
            for run in [Run::Quick, FULL] {
                let leases = vec![
                    lease(1, on, "pending", &[(one, 100), (two, 64)]),
                    lease(2, on, "pending", &[(two, 64)]),
                ];
                let case = Case::new(on, vec![], leases);
                case.broken.borrow_mut().push((one, code));
                let lines = case.run(run);
                let why = format!(
                    "The host did not set disk {} up; the volume is made and attached, and running the same command again goes on from there. The line above says why.",
                    crate::disks::label(one)
                );
                assert_eq!(
                    told(&lines),
                    [
                        "place done".to_string(),
                        format!("disk begun disk={one}"),
                        format!("disk failed disk={one} reason={why}"),
                        "place done".to_string(),
                        format!("disk begun disk={two}"),
                        format!("disk done disk={two}"),
                        "place done".to_string(),
                        format!(
                            "place failed lease={} reason=Its disk {one} is not ready on the host.",
                            id(1)
                        ),
                    ]
                );
                assert!(!case.is_placed(1) && case.is_placed(2));
                assert_eq!(case.lease(1).state, "pending");
                assert_eq!(case.host().state, HostState::Ready);
                let volumes = case.volumes();
                assert_eq!(volumes.len(), 2);
                assert!(volumes.iter().all(|v| v.attached.is_some()));
                assert_eq!(case.host().last_success_at, None);
                assert!(
                    !case
                        .changes()
                        .iter()
                        .any(|c| c.contains("detach") || c.contains("delete"))
                );
            }
        }
    }
}

/// Two disks of one lease that both fail are one line, and one note of both.
#[test]
fn two_disks_that_failed_are_named_together() {
    for on in EACH {
        let [one, two] = on.2;
        let leases = vec![lease(1, on, "pending", &[(one, 100), (two, 64)])];
        let case = Case::new(on, vec![], leases);
        case.broken.borrow_mut().extend([(one, 1), (two, 1)]);
        let lines = case.run(Run::Quick);
        assert_eq!(
            *lines.last().unwrap(),
            format!(
                "place failed lease={} reason=Its disks {one} and {two} are not ready on the host.",
                id(1)
            )
        );
        let fault = |name: &str| DiskFault {
            name: name.to_string(),
            why: DiskWhy::Failed,
        };
        let want = Some(SetupCause::Disks(vec![fault(one), fault(two)]));
        assert_eq!(case.note(), want);
    }
}

/// B9: a full run that did everything but a disk records its fingerprint without a success, so that the next
/// try is a quick start; one that left another lease records nothing.
#[test]
fn a_full_run_that_only_a_disk_kept_from_success_records_its_fingerprint_alone() {
    for on in EACH {
        let name = on.2[0];
        let waits = lease(1, on, "pending", &[(name, 100)]);
        // A lease of a larger size, which waits for the next run to resize the host.
        let mut larger = lease(2, on, "pending", &[]);
        larger.size = "4xl".to_string();
        for (run, leases, records) in [
            (FULL, vec![waits.clone()], true),
            (FULL, vec![waits.clone(), larger], false),
        ] {
            let case = Case::new(on, vec![], leases);
            case.broken.borrow_mut().push((name, 1));
            let before = case.host();
            case.run(run);
            let host = case.host();
            assert_eq!(host.last_success_at, None);
            assert_eq!(host.full_run_at.is_some(), records, "{run:?}");
            assert_eq!(host.fingerprint, records.then(print), "{run:?}");
            // And nothing else of the record.
            let mut rest = host;
            rest.full_run_at = None;
            rest.fingerprint = None;
            assert_eq!(rest, before);
            assert!(matches!(case.note(), Some(SetupCause::Disks(_))));
        }
        // With nothing left to do, the end is a success as it always was.
        let case = Case::new(on, vec![], vec![]);
        case.run(FULL);
        let host = case.host();
        assert!(host.last_success_at.is_some() && host.full_run_at == host.last_success_at);
        assert_eq!(case.note(), None);
    }
}

/// The host is not running, or starts, or its stack changes (D252 A8), or AWS cannot say what it asks of the
/// stack or the disks: each disk is begun and fails with why, its leases wait, and nothing is
/// asked to change.
#[test]
fn a_host_that_cannot_be_looked_at_has_no_disk_changed() {
    const NO_STACK: &str = "The host's stack is not read";
    for on in EACH {
        let [one, two] = on.2;
        let host = HostKey::new(PROJECT, on.0).host_name();
        for (state, stack, volumes, why) in [
            (
                "stopping",
                Err(NO_STACK),
                true,
                format!("Host '{host}' is not running, so no disk was changed."),
            ),
            (
                "pending",
                Ok("UPDATE_COMPLETE"),
                true,
                format!(
                    "Host '{host}' is starting, so no disk was changed; run the same command again once it runs."
                ),
            ),
            (
                "running",
                Ok("UPDATE_IN_PROGRESS"),
                true,
                format!(
                    "The stack of host '{host}' is changing (UPDATE_IN_PROGRESS), so no disk was changed; run the same command again once it has finished."
                ),
            ),
            (
                "running",
                Err("Rate exceeded"),
                true,
                "Rate exceeded".to_string(),
            ),
            (
                "running",
                Ok("UPDATE_ROLLBACK_FAILED"),
                false,
                "Unexpected answer from ec2 describe-volumes: no Volumes.".to_string(),
            ),
        ] {
            let leases = vec![
                lease(1, on, "pending", &[(one, 100)]),
                lease(2, on, "pending", &[(one, 200), (two, 64)]),
            ];
            let case = Case::new(on, vec![], leases);
            *case.ec2.instance_state.borrow_mut() = state.to_string();
            case.stack.set(Some(stack));
            if !volumes {
                *case.ec2.answer.borrow_mut() = Some(json!({}));
            }
            // At a full run's end alone: a quick start's own wait would see the state first.
            let lines = case.run(FULL);
            let place_failed = |n: u32, names: &str| {
                let id = id(n);
                format!("place failed lease={id} reason=Its {names} not ready on the host.")
            };
            assert_eq!(
                told(&lines),
                [
                    "place done".to_string(),
                    format!("disk begun disk={one}"),
                    format!("disk failed disk={one} reason={why}"),
                    format!("disk begun disk={two}"),
                    format!("disk failed disk={two} reason={why}"),
                    "place done".to_string(),
                    place_failed(1, &format!("disk {one} is")),
                    place_failed(2, &format!("disks {one} and {two} are")),
                ]
            );
            assert!(!case.is_placed(1) && !case.is_placed(2));
            assert!(case.changes().is_empty() && case.ssh.borrow().is_empty());
            // One read for all the leases of the run, of this host's own stack.
            let read = format!("{STACKS} --stack-name {}", case.key.stack_name());
            let reads = if stack == Err(NO_STACK) {
                vec![]
            } else {
                vec![read]
            };
            assert_eq!(case.stack_reads(), reads);
            let fault = |name: &str| DiskFault {
                name: name.to_string(),
                why: DiskWhy::Failed,
            };
            let want = Some(SetupCause::Disks(vec![fault(one), fault(two)]));
            assert_eq!(case.note(), want);
        }
    }
}

/// A placement that failed for any other reason wins the note (D).
#[test]
fn a_lease_that_failed_for_another_reason_wins_the_note() {
    let on = LINUX;
    let four = ["a-one", "a-two", "a-three", "a-four"].map(|n| (n, 32));
    let leases = vec![
        lease(1, on, "pending", &four),
        lease(2, on, "pending", &[("git-repo", 100)]),
    ];
    let case = Case::new(on, vec![], leases);
    case.put_a_persons_alias(2);
    case.broken.borrow_mut().push(("a-one", 1));
    let lines = case.run(FULL);
    let failed = |n: u32| {
        let start = format!("place failed lease={} ", id(n));
        lines.iter().filter(|l| l.starts_with(&start)).count()
    };
    assert_eq!((failed(1), failed(2)), (1, 1), "{lines:?}");
    assert_eq!(case.lease(2).state, "pending");
    assert_eq!(case.note(), Some(SetupCause::Place));
    assert_eq!(case.host().full_run_at, None);
}

// ---- One disk, several leases ----------------------------------------------------------------------

/// Gives the disk `at` of a lease the speed that a record made before v1.17 can hold.
fn of_before(mut lease: Record, at: usize, iops: Option<i32>, mbps: Option<i32>) -> Record {
    (lease.disks[at].iops, lease.disks[at].mbps) = (iops, mbps);
    lease
}

/// B3: the largest GiB is asked for once, for a new disk and for a raise, whichever lease is first.
#[test]
fn leases_that_ask_for_one_name_share_it_at_the_largest_gib() {
    for on in EACH {
        let name = on.2[0];
        let [large, small] =
            [(1, 200), (2, 100)].map(|(n, gib)| lease(n, on, "pending", &[(name, gib)]));
        for (volumes, change, speed) in [
            (vec![], "create-volume", (3_000, 125)),
            (
                vec![there(VOLUME, name, 50)],
                "modify-volume",
                (16_000, 1_000),
            ),
        ] {
            for leases in [[&large, &small], [&small, &large]] {
                let leases = leases.into_iter().cloned().collect();
                let case = Case::new(on, volumes.clone(), leases);
                let lines = case.run(Run::Quick);
                assert_eq!(case.volumes()[0].figures, (200, speed.0, speed.1));
                let changes = case.changes();
                let asked = changes.iter().filter(|c| c.contains(change)).count();
                assert_eq!(asked, 1, "{changes:?}");
                assert_eq!(changes.len(), if change == "create-volume" { 2 } else { 1 });
                assert_eq!(lines.iter().filter(|l| l.starts_with("disk ")).count(), 2);
                assert!(case.is_placed(1) && case.is_placed(2));
            }
        }
    }
}

/// D230 X4: a record that holds a speed is asked for by its GiB alone, for a new disk, one that is there
/// and is slower, and one that has fewer GiB. The record itself keeps what it holds.
#[test]
fn a_lease_of_before_v1_17_is_asked_for_by_its_gib_alone() {
    for on in EACH {
        let name = on.2[0];
        for (iops, mbps) in [
            (Some(16_000), Some(1_000)),
            (Some(80_000), None),
            (None, Some(2_000)),
        ] {
            let old = of_before(lease(1, on, "pending", &[(name, 200)]), 0, iops, mbps);
            let slow = |gib| there(VOLUME, name, gib).speed(3_000, 125);
            for (volumes, change) in [
                (
                    vec![],
                    Some("--size 200 --iops 3000 --throughput 125 --encrypted"),
                ),
                (vec![slow(200)], None),
                (vec![slow(100)], Some("--size 200")),
            ] {
                let case = Case::new(on, volumes, vec![old.clone()]);
                case.run(Run::Quick);
                assert!(case.is_placed(1));
                assert_eq!(case.volumes()[0].figures, (200, 3_000, 125));
                let changes = case.changes();
                let of_figures: Vec<&String> = changes
                    .iter()
                    .filter(|c| !c.contains("attach-volume"))
                    .collect();
                match change {
                    None => assert!(of_figures.is_empty(), "{changes:?}"),
                    Some(change) => {
                        assert_eq!(of_figures.len(), 1, "{changes:?}");
                        assert!(of_figures[0].contains(change), "{changes:?}");
                        let speeds = of_figures[0].matches("--iops").count();
                        assert_eq!(speeds, usize::from(change.contains("--iops")));
                    }
                }
                assert_eq!(case.lease(1).disks, old.disks);
            }
        }
    }
}

/// Runs [`Progress::make`] alone over the waiting leases of `case`, and gives what it came to, its `disk`
/// lines and the leases it refused.
fn make(case: &Case) -> (Progress, Vec<String>, Vec<(String, String)>) {
    let waiting: Vec<DiskLease> = case
        .leases()
        .into_iter()
        .map(|l| DiskLease {
            lease_id: l.id,
            disks: l.disks,
        })
        .collect();
    let (lines, refused) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let mut progress = Progress::default();
    make_waiting(
        case,
        &mut progress,
        &no_scratch,
        &Told {
            note: &|outcome, name, _| lines.borrow_mut().push(format!("{outcome} {name}")),
            refuse: &|id, message| {
                refused
                    .borrow_mut()
                    .push((id.to_string(), message.to_string()));
                true
            },
            place: &|_| None,
        },
        &waiting,
    );
    assert!(!progress.is_due(&waiting));
    (progress, lines.into_inner(), refused.into_inner())
}

fn make_waiting(
    case: &Case,
    progress: &mut Progress,
    scratch: &dyn Fn() -> Result<(), Failure>,
    told: &Told<'_>,
    waiting: &[DiskLease],
) {
    let (clock, say) = (Slept::default(), FakeSay::default());
    let tools = Tools {
        end: None,
        restore: None,
        place: agentspace_driver_ec2::place_pending_after_end,
        remote: case,
        clock: &clock,
        seam: agentspace_platforms::for_platform(&case.key.platform).unwrap(),
        sign: &|| {
            case.no_lock_is_held();
            case.signed.set(case.signed.get() + 1);
            Ok(())
        },
        scratch,
    };
    let _lock = agentspace_hosts::try_run_lock_keyed(&case.home(), &case.key)
        .unwrap()
        .expect("No run is left holding the host");
    progress.make(
        &On {
            tools: &tools,
            aws: case,
            say: &say,
            key: &case.key,
            id: INSTANCE,
            region: REGION,
            stack: &case.host().stack,
        },
        told,
        waiting,
    );
}

// ---- Fast scratch ---------------------------------------------------------------------------------

const SCRATCH: &str = "fast-scratch";
const SCRATCH_PLATFORMS: [On1; 3] = [LINUX, ("linux/amd64", "m8a.xlarge", LINUX.2), WINDOWS];

// The driver passes the scratch marker to the disk step. It is not stored as a 0 GiB EBS disk.
fn disk_lease(n: u32, disks: &[(&str, i32)]) -> DiskLease {
    DiskLease {
        lease_id: id(n),
        disks: requested_disks(disks),
    }
}

fn make_scratch(
    case: &Case,
    progress: &mut Progress,
    waiting: &[DiskLease],
    scratch: &dyn Fn() -> Result<(), Failure>,
    place: &dyn Fn(&HashSet<String>) -> Option<Vec<DiskLease>>,
) -> Vec<String> {
    let lines = RefCell::new(Vec::new());
    make_waiting(
        case,
        progress,
        scratch,
        &Told {
            note: &|outcome, name, reason| {
                let mut line = format!("{outcome} {name}");
                if let Some(reason) = reason {
                    line.push_str(": ");
                    line.push_str(reason);
                }
                lines.borrow_mut().push(line);
            },
            refuse: &|_, _| panic!("The lease fits within the disk limit"),
            place,
        },
        waiting,
    );
    lines.into_inner()
}

/// The real placing call with one fixture volume replaced in its waiting list by the
/// driver's transient marker. No zero-sized volume is written to lease state.
fn waiting_for_scratch(
    ctx: &agentspace_driver_api::Context,
    key: &HostKey,
    ready: &HashSet<String>,
    end: Option<i64>,
) -> Result<agentspace_driver_ec2::PendingPlaced, agentspace_driver_api::Failure> {
    let mut result = agentspace_driver_ec2::place_pending_after_end(ctx, key, ready, end)?;
    for lease in &mut result.waiting {
        if lease.lease_id == id(1) {
            lease.disks = requested_disks(&[(SCRATCH, 0)]);
        }
    }
    Ok(result)
}

#[test]
fn quick_and_full_runs_place_a_plain_lease_before_scratch_and_log_the_host_line() {
    for on in EACH {
        for run in [Run::Quick, FULL] {
            let case = Case::new(
                on,
                vec![],
                vec![
                    lease(1, on, "pending", &[(on.2[0], 32)]),
                    lease(2, on, "pending", &[]),
                ],
            );
            case.run_using(run, waiting_for_scratch, &|| {
                case.no_lock_is_held();
                assert!(case.is_placed(2), "The plain lease went first");
                assert!(!case.is_placed(1));
                Err(crate::step_failed("The host refused scratch."))
            });
            assert_eq!(case.signed.get(), 1);
            assert_eq!(case.lease(1).state, "pending");
            assert!(case.lines().iter().any(
                |line| line == "disk failed disk=fast-scratch reason=The host refused scratch."
            ));
            assert!(case.lines().iter().any(|line| {
                line.ends_with("reason=Its disk fast-scratch is not ready on the host.")
            }));
            if cfg!(windows) {
                assert!(
                    matches!(case.note(), Some(SetupCause::Disks(faults)) if faults.len() == 1 && faults[0].name == SCRATCH)
                );
            }
            case.run_using(Run::Quick, waiting_for_scratch, &|| Ok(()));
            assert_eq!(case.signed.get(), 2);
            assert!(case.is_placed(1));
            assert!(
                case.operations
                    .borrow()
                    .iter()
                    .all(|line| !line.contains(SCRATCH))
            );
            assert!(case.volumes().is_empty());
        }
    }
}

#[test]
fn a_late_ebs_only_lease_gets_its_shared_volume_before_scratch() {
    let case = Case::new(LINUX, vec![], vec![]);
    let mixed = disk_lease(1, &[("git-repo", 64), (SCRATCH, 0)]);
    let first = disk_lease(2, &[("build-cache", 32)]);
    let late = disk_lease(3, &[("git-repo", 32)]);
    let placed = Cell::new(false);
    let place = |ready: &HashSet<String>| {
        assert!(ready.contains(&first.lease_id));
        assert!(!ready.contains(&mixed.lease_id));
        if ready.contains(&late.lease_id) {
            placed.set(true);
            Some(vec![mixed.clone()])
        } else {
            Some(vec![mixed.clone(), late.clone()])
        }
    };
    let check = || {
        assert!(
            placed.get(),
            "The late lease is placed before the host can block"
        );
        Ok(())
    };
    let mut progress = Progress::default();
    let lines = make_scratch(
        &case,
        &mut progress,
        &[mixed.clone(), first.clone()],
        &check,
        &place,
    );
    assert_eq!(
        lines,
        [
            "begun build-cache",
            "done build-cache",
            "begun git-repo",
            "done git-repo",
            "begun fast-scratch",
            "done fast-scratch"
        ]
    );
    assert_eq!(case.volumes()[1].figures.0, 64);
    assert_eq!(progress.ready().len(), 3);
}

#[test]
fn arrivals_before_scratch_keep_their_slot_order_and_share_at_the_largest_size() {
    for shared in [false, true] {
        let case = Case::new(LINUX, vec![], vec![]);
        let first = disk_lease(1, &[("one-repo", 32), ("two-repo", 32), ("three-repo", 32)]);
        let scratch = disk_lease(2, &[(SCRATCH, 0)]);
        let mixed = disk_lease(3, &[("four-repo", 64), (SCRATCH, 0)]);
        let last = disk_lease(4, &[(if shared { "four-repo" } else { "five-repo" }, 32)]);
        let refused = Cell::new(false);
        let place = |_: &HashSet<String>| {
            Some(vec![
                first.clone(),
                scratch.clone(),
                mixed.clone(),
                last.clone(),
            ])
        };
        let mut progress = Progress::default();
        make_waiting(
            &case,
            &mut progress,
            &|| Ok(()),
            &Told {
                note: &|_, _, _| {},
                refuse: &|id, _| {
                    assert!(id == last.lease_id);
                    refused.set(true);
                    true
                },
                place: &place,
            },
            &[first.clone(), scratch.clone()],
        );
        assert_eq!(refused.get(), !shared);
        assert!(progress.ready().contains(&mixed.lease_id));
        assert_eq!(progress.ready().contains(&last.lease_id), shared);
        let volumes = case.volumes();
        assert_eq!(volumes.len(), 4);
        assert_eq!(volumes[3].name, "four-repo");
        assert_eq!(volumes[3].figures.0, 64);
    }
}

#[test]
fn a_shared_disk_precedes_scratch_and_is_made_once_at_the_largest_size() {
    let name = LINUX.2[0];
    let waiting = [
        disk_lease(1, &[(name, 64), (SCRATCH, 0)]),
        disk_lease(2, &[(name, 32)]),
    ];
    let case = Case::new(LINUX, vec![], vec![]);
    let mut progress = Progress::default();
    let lines = make_scratch(&case, &mut progress, &waiting, &|| Ok(()), &|ready| {
        assert!(ready.contains(&waiting[1].lease_id));
        assert!(!ready.contains(&waiting[0].lease_id));
        Some(waiting.to_vec())
    });
    assert_eq!(
        lines,
        [
            "begun git-repo",
            "done git-repo",
            "begun fast-scratch",
            "done fast-scratch"
        ]
    );
    assert_eq!(case.volumes()[0].figures.0, 64);
    assert_eq!(progress.ready().len(), 2);
}

#[test]
fn an_older_lease_with_a_positive_size_for_fast_scratch_still_asks_for_ebs() {
    let case = Case::new(LINUX, vec![there(VOLUME, SCRATCH, 32)], vec![]);
    let waiting = [disk_lease(1, &[(SCRATCH, 32)])];
    let mut progress = Progress::default();
    make_scratch(&case, &mut progress, &waiting, &no_scratch, &|_| None);
    assert!(progress.ready().contains(&waiting[0].lease_id));
    assert!(case.reads() > 0);
    assert!(case.ssh.borrow().last() == Some(&case.set_up(VOLUME, SCRATCH, 32)));
}

#[test]
fn scratch_never_sends_its_name_to_aws_even_beside_a_new_volume() {
    let case = Case::new(LINUX, vec![], vec![]);
    let waiting = [disk_lease(1, &[("build-cache", 32), (SCRATCH, 0)])];
    let mut progress = Progress::default();
    make_scratch(&case, &mut progress, &waiting, &|| Ok(()), &|_| None);
    let calls = case.operations.borrow();
    assert!(
        calls.iter().all(|line| !line.contains(SCRATCH)),
        "AWS saw the scratch name"
    );
    assert!(
        calls
            .iter()
            .any(|line| line.contains("create-volume") && line.contains("build-cache"))
    );
    assert!(progress.ready().contains(&waiting[0].lease_id));
}

#[test]
fn a_failed_aws_look_does_not_block_a_scratch_only_lease() {
    let case = Case::new(LINUX, vec![], vec![]);
    case.stack.set(Some(Err("Rate exceeded")));
    let waiting = [
        disk_lease(1, &[("build-cache", 32), (SCRATCH, 0)]),
        disk_lease(2, &[(SCRATCH, 0)]),
    ];
    let mut progress = Progress::default();
    make_scratch(&case, &mut progress, &waiting, &|| Ok(()), &|_| None);
    assert!(!progress.ready().contains(&waiting[0].lease_id));
    assert!(progress.ready().contains(&waiting[1].lease_id));
    assert_eq!(progress.faults().len(), 1);
    assert_eq!(progress.faults()[0].name, "build-cache");
    assert!(case.volumes().is_empty());
}

/// D257 F6: the host is asked once for all scratch leases in a run, including a lease that joins later.
#[test]
fn scratch_is_checked_once_per_run_without_aws() {
    for on in SCRATCH_PLATFORMS {
        let case = Case::new(on, vec![], vec![]);
        let initial = [
            disk_lease(1, &[(SCRATCH, 0)]),
            disk_lease(2, &[(SCRATCH, 0)]),
        ];
        let late = disk_lease(3, &[(SCRATCH, 0)]);
        let checks = Cell::new(0);
        let check = || {
            case.no_lock_is_held();
            assert_eq!(case.signed.get(), 1, "The check needs a signed connection");
            checks.set(checks.get() + 1);
            Ok(())
        };
        let mut progress = Progress::default();
        let lines = make_scratch(&case, &mut progress, &initial, &check, &|_| None);
        assert_eq!(lines, ["begun fast-scratch", "done fast-scratch"]);
        assert!(
            initial
                .iter()
                .all(|lease| progress.ready().contains(&lease.lease_id))
        );
        make_scratch(
            &case,
            &mut progress,
            std::slice::from_ref(&late),
            &check,
            &|_| None,
        );
        assert!(progress.ready().contains(&late.lease_id));
        assert_eq!(checks.get(), 1);
        assert!(
            case.operations.borrow().is_empty(),
            "Scratch alone uses no AWS calls"
        );
    }
}

/// D257 R4: scratch precedes EBS changes needed by mixed leases alone. A mixed lease needs both disks, while each independent
/// lease can be placed as soon as its own disk succeeds.
#[test]
fn scratch_follows_independent_volumes_and_a_mixed_lease_needs_both_disks() {
    for on in SCRATCH_PLATFORMS {
        let [ebs, independent] = on.2;
        let waiting = [
            disk_lease(1, &[(ebs, 32), (SCRATCH, 0)]),
            disk_lease(2, &[(SCRATCH, 0)]),
            disk_lease(3, &[(independent, 32)]),
        ];
        let [mixed, scratch_only, ebs_only] = &waiting;
        for (scratch_ok, ebs_ok) in [(true, true), (false, true), (true, false)] {
            let case = Case::new(on, vec![], vec![]);
            if !ebs_ok {
                case.broken.borrow_mut().push((ebs, 1));
            }
            let placements = Cell::new(0);
            let check = || {
                assert_eq!(placements.get(), 1, "An EBS-only lease went first");
                assert_eq!(case.volumes().len(), 1);
                assert_eq!(case.volumes()[0].name, independent);
                if scratch_ok {
                    Ok(())
                } else {
                    Err(Failure {
                        message: "agentspace: No scratch disk was found.".to_string(),
                        caller: CallerFailure::Same,
                    })
                }
            };
            let place = |ready: &HashSet<String>| {
                placements.set(placements.get() + 1);
                assert!(ready.contains(&ebs_only.lease_id));
                assert!(!ready.contains(&mixed.lease_id));
                assert_eq!(
                    ready.contains(&scratch_only.lease_id),
                    placements.get() == 2 && scratch_ok
                );
                Some(waiting.to_vec())
            };
            let mut progress = Progress::default();
            let lines = make_scratch(&case, &mut progress, &waiting, &check, &place);
            assert_eq!(placements.get(), 2);
            assert_eq!(lines[2], "begun fast-scratch");
            assert_eq!(
                progress.ready().contains(&mixed.lease_id),
                scratch_ok && ebs_ok
            );
            assert_eq!(
                progress.ready().contains(&scratch_only.lease_id),
                scratch_ok
            );
            assert!(progress.ready().contains(&ebs_only.lease_id));
            assert!(
                case.operations
                    .borrow()
                    .iter()
                    .all(|call| !call.contains(SCRATCH))
            );
        }
    }
}

/// D217 K3: a lease released during scratch setup does not get the EBS disk that only it asked for.
#[test]
fn a_lease_released_during_scratch_has_no_more_disks_made() {
    let [released, kept] = LINUX.2;
    let case = Case::new(LINUX, vec![], vec![]);
    let waiting = [
        disk_lease(1, &[(released, 32), (SCRATCH, 0)]),
        disk_lease(2, &[(kept, 32), (SCRATCH, 0)]),
    ];
    let checked = Cell::new(false);
    let check = || {
        checked.set(true);
        Ok(())
    };
    let place = |_: &HashSet<String>| {
        assert!(
            checked.get(),
            "Placement recognizes the release after the scratch check"
        );
        Some(vec![waiting[1].clone()])
    };
    let mut progress = Progress::default();
    make_scratch(&case, &mut progress, &waiting, &check, &place);
    let names: Vec<_> = case
        .volumes()
        .into_iter()
        .map(|volume| volume.name)
        .collect();
    assert_eq!(names, [kept]);
    assert!(!progress.ready().contains(&waiting[0].lease_id));
    assert!(progress.ready().contains(&waiting[1].lease_id));
}

/// D217 R2: a failed scratch check leaves its own lease waiting and records an ordinary disk failure
/// under the reserved name on every platform. The next run checks again.
#[test]
fn a_failed_scratch_check_leaves_a_disk_note_and_is_retried_by_the_next_run() {
    const HOST_LINE: &str = "Scratch setup could not find the instance store.";
    for on in SCRATCH_PLATFORMS {
        let case = Case::new(on, vec![], vec![]);
        let waiting = [disk_lease(1, &[(SCRATCH, 0)])];
        let checks = Cell::new(0);
        let check = || {
            if checks.replace(checks.get() + 1) == 0 {
                Err(Failure {
                    message: format!("agentspace: {HOST_LINE}"),
                    caller: CallerFailure::Same,
                })
            } else {
                Ok(())
            }
        };
        let mut progress = Progress::default();
        let lines = make_scratch(&case, &mut progress, &waiting, &check, &|_| None);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "begun fast-scratch");
        assert!(lines[1].starts_with("failed fast-scratch: ") && lines[1].ends_with(HOST_LINE));
        assert!(progress.ready().is_empty());
        assert!(!progress.is_due(&waiting));
        let [(lease_id, disks)] = progress.unready() else {
            panic!("One lease is waiting for scratch");
        };
        assert!(lease_id == &waiting[0].lease_id);
        assert_eq!(disks, &[SCRATCH]);

        let late = [disk_lease(2, &[(SCRATCH, 0)])];
        make_scratch(&case, &mut progress, &late, &check, &|_| None);
        assert_eq!(checks.get(), 1);
        assert!(progress.ready().is_empty());
        assert!(!progress.is_due(&late));

        let note = SetupCause::Disks(progress.faults().to_vec());
        agentspace_hosts::write_run_note(&case.home(), &case.key, note, 1).unwrap();
        assert_eq!(
            case.note(),
            Some(SetupCause::Disks(vec![DiskFault {
                name: SCRATCH.to_string(),
                why: DiskWhy::Failed,
            }]))
        );

        let mut next_run = Progress::default();
        make_scratch(&case, &mut next_run, &waiting, &check, &|_| None);
        assert!(next_run.ready().contains(&waiting[0].lease_id));
        assert!(next_run.faults().is_empty());
        assert_eq!(checks.get(), 2);
        assert!(case.operations.borrow().is_empty());
    }
}

/// D258 P4: scratch does not use any of the four EBS slots even if the same lease asks for all four.
#[test]
fn scratch_fits_beside_four_added_disks() {
    for (on, names) in [
        (
            LINUX,
            ["git-repo", "build-cache", "test-inputs", "build-results"],
        ),
        (WINDOWS, ["D", "E", "F", "G"]),
    ] {
        let case = Case::new(on, vec![], vec![]);
        let mut disks = names.map(|name| (name, 32)).to_vec();
        disks.push((SCRATCH, 0));
        let waiting = [disk_lease(1, &disks)];
        let mut progress = Progress::default();
        make_scratch(&case, &mut progress, &waiting, &|| Ok(()), &|_| None);
        assert!(progress.ready().contains(&waiting[0].lease_id));
        let names_made: Vec<_> = case
            .volumes()
            .into_iter()
            .map(|volume| volume.name)
            .collect();
        assert_eq!(names_made, names);
        assert!(
            case.operations
                .borrow()
                .iter()
                .all(|call| !call.contains(SCRATCH))
        );
    }
}

/// B3: when AWS will not make the shared change now, a lease the disk serves already is ready all the same,
/// and each that asks for more is not; two that ask for the same are one try.
#[test]
fn a_change_aws_will_not_make_yet_keeps_only_the_leases_that_need_it() {
    for on in EACH {
        let name = on.2[0];
        for (code, why) in [
            ("IncorrectModificationState", DiskWhy::Changing),
            ("VolumeModificationRateExceeded", DiskWhy::NoMoreChanges),
        ] {
            let leases = [200, 100, 100, 150, 200]
                .iter()
                .zip(1..)
                .map(|(gib, n)| lease(n, on, "pending", &[(name, *gib)]))
                .collect();
            let case = Case::new(on, vec![there(VOLUME, name, 100)], leases);
            let refusal = crate::disks::ec2_stand_in::refusal(code);
            case.ec2.answers.borrow_mut().push((
                "ec2 modify-volume".to_string(),
                Err(AwsError::Failed(refusal)),
            ));
            let (progress, lines, _) = make(&case);
            let ready: Vec<&String> = progress.ready().iter().collect();
            assert_eq!(ready.len(), 2);
            assert!(progress.ready().contains(&id(2)) && progress.ready().contains(&id(3)));
            let of = |n: u32| (id(n), vec![name.to_string()]);
            assert_eq!(progress.unready(), [of(1), of(4), of(5)]);
            // The shared size, then 100 GiB and 150 GiB once each.
            let (begun, failed) = (format!("begun {name}"), format!("failed {name}"));
            let done = format!("done {name}");
            let want = [&begun, &failed, &begun, &done, &begun, &failed];
            assert_eq!(lines.iter().collect::<Vec<_>>(), want);
            assert_eq!(
                progress.faults(),
                [DiskFault {
                    name: name.to_string(),
                    why
                }]
            );
            assert_eq!(case.volumes()[0].figures.0, 100);
        }
    }
}

/// B3: any other failure is every lease's, and is not tried again.
#[test]
fn any_other_failure_of_a_shared_disk_is_not_tried_again() {
    for on in EACH {
        let name = on.2[0];
        let leases = vec![
            lease(1, on, "pending", &[(name, 200)]),
            lease(2, on, "pending", &[(name, 100)]),
        ];
        let case = Case::new(on, vec![there(VOLUME, name, 100)], leases);
        case.broken.borrow_mut().push((name, 1));
        let (progress, lines, _) = make(&case);
        assert!(progress.ready().is_empty());
        assert_eq!(lines, [format!("begun {name}"), format!("failed {name}")]);
        assert_eq!(progress.unready().len(), 2);
        // The host's step comes after the raise, which stands.
        assert_eq!(case.volumes()[0].figures.0, 200);
    }
}

/// A disk is in the note once, by the reason that says the most, whichever came first.
#[test]
fn a_refusal_wins_over_any_other_failure_of_the_same_disk() {
    use DiskWhy::{Changing, Failed, NoMoreChanges};
    for (seen, want) in [
        (vec![Failed, Changing], Changing),
        (vec![Changing, Failed], Changing),
        (vec![NoMoreChanges, Changing, Failed], NoMoreChanges),
        (vec![Changing, NoMoreChanges], NoMoreChanges),
        (vec![Failed, Failed], Failed),
    ] {
        let mut progress = Progress::default();
        for why in seen {
            progress.fault("git-repo", why);
        }
        progress.fault("another-one", Failed);
        let faults = progress.faults();
        assert_eq!(faults.len(), 2);
        assert_eq!((faults[0].name.as_str(), faults[0].why), ("git-repo", want));
    }
}

// ---- Four disks a host -----------------------------------------------------------------------------

/// B4: a lease that asks for more than the host can have is refused, in the file's order, before anything is
/// made; a name that is there, or that an earlier lease was granted, takes no room.
#[test]
fn a_lease_past_the_four_disks_of_a_host_is_refused_by_name() {
    let on = LINUX;
    let four = || {
        vec![
            there(VOLUME, "D", 32),
            there(SECOND, "a-first", 32),
            there("vol-0c1", "b-second", 32),
            there("vol-0c2", "c-third", 32),
        ]
    };
    let two = || four().into_iter().take(2).collect::<Vec<_>>();
    // The host's disks, what each lease asks for, each refused lease's message, and what is made.
    type Asks = Vec<Vec<&'static str>>;
    type Full<'a> = (Vec<Vol>, Asks, Vec<(u32, &'a str)>, &'a [&'a str]);
    let cases: [Full<'_>; 6] = [
        (
            four(),
            vec![vec!["git-repo"], vec!["a-first"]],
            vec![(
                1,
                "Disk 'git-repo' cannot be added: a host can have four disks, and the project's host already has D, a-first, b-second and c-third. Ask for one of those by its name.",
            )],
            &[],
        ),
        (
            four(),
            vec![vec!["a-first", "git-repo", "9876-scratch"]],
            vec![(
                1,
                "Disks 'git-repo' and '9876-scratch' cannot be added: a host can have four disks, and the project's host already has D, a-first, b-second and c-third. Ask for one of those by its name.",
            )],
            &[],
        ),
        // The first two leases fill the host, and the third asks for what the second was granted.
        (
            two(),
            vec![
                vec!["git-repo"],
                vec!["9876-scratch"],
                vec!["9876-scratch", "git-repo"],
                vec!["one-more"],
            ],
            vec![(
                4,
                "Disk 'one-more' cannot be added: a host can have four disks, and the project's host already has D, a-first, git-repo and 9876-scratch. Ask for one of those by its name.",
            )],
            &["git-repo", "9876-scratch"],
        ),
        // One that is refused takes no room from the one after it.
        (
            two(),
            vec![vec!["x-one", "x-two", "x-three"], vec!["git-repo", "x-one"]],
            vec![(
                1,
                "Disks 'x-one', 'x-two' and 'x-three' cannot be added: a host can have four disks, and the project's host already has D and a-first. Ask for one of those by its name.",
            )],
            &["git-repo", "x-one"],
        ),
        (
            vec![],
            vec![vec!["x-one", "x-two", "x-three", "x-four"]],
            vec![],
            &["x-one", "x-two", "x-three", "x-four"],
        ),
        (four(), vec![vec!["a-first", "c-third"]], vec![], &[]),
    ];
    for (volumes, asks, want, made) in cases {
        let leases: Vec<Record> = asks
            .iter()
            .zip(1..)
            .map(|(names, n)| {
                let disks: Vec<(&str, i32)> = names.iter().map(|name| (*name, 32)).collect();
                lease(n, on, "pending", &disks)
            })
            .collect();
        let was = volumes.len();
        let case = Case::new(on, volumes, leases);
        let (progress, _, refused) = make(&case);
        let want: Vec<(String, String)> = want
            .into_iter()
            .map(|(n, message)| (id(n), message.to_string()))
            .collect();
        assert_eq!(refused, want);
        assert_eq!(progress.ready().len(), asks.len() - refused.len());
        let names: Vec<String> = case.volumes().into_iter().map(|v| v.name).collect();
        assert_eq!(names[was..], *made);
    }
}

/// D219 N5: a disk that a rename was giving a new name when it stopped is one disk by both names, so a lease
/// that asks for the new one is met by it on a host with four, and no other is made. A lease that asks for a
/// fifth is refused all the same, before and after the rename is finished.
#[test]
fn a_disk_in_a_rename_that_stopped_takes_one_place_by_both_names() {
    let old = there(VOLUME, "D", 32).tagged("agentspace-new-name", "git-repo");
    let volumes = vec![
        old,
        there(SECOND, "a-first", 32),
        there("vol-0c1", "b-second", 32),
        there("vol-0c2", "c-third", 32),
    ];
    let on = LINUX;
    let case = Case::new(
        on,
        volumes,
        vec![
            lease(1, on, "pending", &[("git-repo", 32)]),
            lease(2, on, "pending", &[("9876-scratch", 32)]),
        ],
    );
    let (progress, lines, refused) = make(&case);
    assert_eq!(
        progress.ready().len(),
        1,
        "{lines:?} {:?}",
        case.ec2.calls()
    );
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, id(2));
    let names: Vec<String> = case.volumes().into_iter().map(|v| v.name).collect();
    assert_eq!(names, ["git-repo", "a-first", "b-second", "c-third"]);
    case.write(vec![lease(
        3,
        on,
        "pending",
        &[("9876-scratch", 32), ("git-repo", 32)],
    )]);
    let (_, _, refused) = make(&case);
    assert_eq!(
        refused,
        [(id(3), "Disk '9876-scratch' cannot be added: a host can have four disks, and the project's host already has a-first, b-second, c-third and git-repo. Ask for one of those by its name.".to_string())]
    );
    assert_eq!(case.volumes().len(), 4);
}

/// B4 through the run: the lease is `unsatisfiable` with one reason, `unsupported_disk`, one `place refused`
/// line, no call that changes anything, and the run has succeeded.
#[test]
fn a_refused_lease_is_answered_and_the_run_succeeds() {
    let on = LINUX;
    let names = ["a-first", "b-second", "c-third", "d-fourth"];
    let volumes = names
        .iter()
        .zip([VOLUME, SECOND, "vol-0c1", "vol-0c2"])
        .map(|(name, volume)| there(volume, name, 32))
        .collect();
    let leases = vec![lease(1, on, "pending", &[("git-repo", 100)])];
    let case = Case::new(on, volumes, leases);
    let lines = case.run(FULL);
    assert_eq!(
        lines,
        [done(0), format!("place refused lease={}", id(1)), done(0),]
    );
    let answered = case.lease(1);
    assert_eq!(answered.state, "unsatisfiable");
    let reasons = answered.reasons.unwrap();
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].code, "unsupported_disk");
    assert_eq!(
        reasons[0].message,
        "Disk 'git-repo' cannot be added: a host can have four disks, and the project's host already has a-first, b-second, c-third and d-fourth. Ask for one of those by its name."
    );
    assert!(case.changes().is_empty() && case.ssh.borrow().is_empty());
    assert_eq!(case.note(), None);
    let host = case.host();
    assert!(host.last_success_at.is_some() && host.fingerprint.is_some());
}

/// B4: a lease that has to be refused and cannot be stays `pending`, with one line that says why, and the run
/// has not succeeded. Nothing is made for it.
#[test]
fn a_lease_that_cannot_be_refused_leaves_place_and_no_success() {
    let volumes = [
        ("a-first", VOLUME),
        ("b-second", SECOND),
        ("c-third", "vol-0c1"),
    ]
    .map(|(name, volume)| there(volume, name, 32))
    .to_vec();
    let asks = [("git-repo", 32), ("9876-scratch", 32)];
    let case = Case::new(LINUX, volumes, vec![lease(1, LINUX, "pending", &asks)]);
    case.put_a_persons_alias(1);
    let lines = case.run(FULL);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[1].starts_with(&format!("place failed lease={} ", id(1))));
    assert_eq!(case.lease(1).state, "pending");
    assert!(case.changes().is_empty());
    assert_eq!(case.note(), Some(SetupCause::Place));
    let host = case.host();
    assert_eq!((host.last_success_at, host.full_run_at), (None, None));
}

// ---- Cut off, then finished --------------------------------------------------------------------------

/// F: a run cut off after the volume was made, after it was attached, or after the host set it up is
/// finished by the next run, which makes no second volume and places the lease.
#[test]
fn a_run_that_was_cut_off_is_finished_by_the_next_one() {
    for on in EACH {
        let name = on.2[0];
        for cut in [
            Cut::After("create-volume"),
            Cut::After("attach-volume"),
            Cut::SetUp,
        ] {
            for (first, second) in [
                (Run::Quick, Run::Quick),
                (FULL, Run::Quick),
                (Run::Quick, FULL),
                (FULL, FULL),
            ] {
                let what = format!("{} {cut:?} {first:?} {second:?}", on.0);
                let leases = vec![lease(1, on, "pending", &[(name, 100)])];
                let case = Case::new(on, vec![], leases);
                case.cut.set(Some(cut));
                assert!(
                    catch_unwind(AssertUnwindSafe(|| case.try_run(first))).is_err(),
                    "{what}"
                );
                assert_eq!(case.cut.get(), None, "{what}: It was cut off there");
                assert!(!case.is_placed(1), "{what}");
                assert_eq!(case.lease(1).state, "pending");
                assert_eq!(case.volumes().len(), 1, "{what}");

                let lines = case.run(second);
                let changes = case.changes();
                assert!(
                    changes.iter().all(|c| c.starts_with("ec2 attach-volume")),
                    "{what}: {changes:?}"
                );
                let volumes = case.volumes();
                assert_eq!(volumes.len(), 1, "{what}");
                assert_eq!(volumes[0].id, VOLUME);
                let on_host = Some((INSTANCE.to_string(), "attached".to_string()));
                assert_eq!(volumes[0].attached, on_host);
                assert!(case.is_placed(1), "{what}: {lines:?}");
                assert_eq!(
                    *case.ssh.borrow().last().unwrap(),
                    case.set_up(VOLUME, name, 100)
                );
            }
        }
    }
}

// ---- What never happens to a disk --------------------------------------------------------------------

/// K3 and K4: whatever is asked, a change never lowers a disk's size and names nothing else of it, and
/// nothing is detached or deleted.
#[test]
fn no_run_lowers_detaches_or_deletes_a_disk() {
    for on in EACH {
        let name = on.2[0];
        for (iops, mbps) in [(20_000, 500), (3_000, 125)] {
            for (gib, now) in [(32, 300), (300, 300), (400, 400)] {
                let volume = there(VOLUME, name, 300).speed(iops, mbps);
                let asks = lease(1, on, "pending", &[(name, gib)]);
                let case = Case::new(on, vec![volume], vec![asks]);
                case.run(Run::Quick);
                assert!(case.is_placed(1));
                assert_eq!(case.volumes()[0].figures, (now, iops, mbps));
                let raise = format!("ec2 modify-volume --volume-id {VOLUME} --size {now}");
                let changes = if now == 300 { vec![] } else { vec![raise] };
                assert_eq!(case.changes(), changes);
            }
        }
    }
}

/// B1 for a plain lease on a host whose GPU cannot be set up while another lease holds it: its disk is made
/// there too, and the GPU's step fails as before.
#[test]
fn a_plain_lease_on_a_held_host_whose_gpu_failed_gets_its_disk() {
    let on = (WINDOWS.0, "g6.4xlarge", WINDOWS.2);
    let leases = vec![
        lease(1, on, "ready", &[]),
        lease(2, on, "pending", &[("D", 100)]),
    ];
    let mut case = Case::new(on, vec![], leases);
    // The look at the three parts.
    case.gpu_line = Some(
        "agentspace-result 10 It does not work.\r\nagentspace-result 0 It works.\r\nagentspace-result 0 It works.\r\n",
    );
    let clock = Slept::default();
    let tools = Tools {
        end: None,
        restore: None,
        place: agentspace_driver_ec2::place_pending_after_end,
        remote: &case,
        clock: &clock,
        seam: agentspace_platforms::for_platform(on.0).unwrap(),
        sign: &|| Ok(()),
        scratch: &no_scratch,
    };
    let ended = case.world.run(|seams| {
        let say = FakeSay::default();
        crate::provision::set_gpu_up_of(
            &case.world.ctx,
            &case.key,
            INSTANCE,
            &say,
            &case,
            seams,
            &tools,
        )
    });
    assert!(ended.is_err());
    let lines = case.lines();
    let told: Vec<&str> = lines
        .iter()
        .map(|l| l.split(" reason=").next().unwrap())
        .filter(|l| l.starts_with("disk ") || l.starts_with("place done"))
        .collect();
    assert_eq!(
        told,
        [
            "place done placed=0",
            "disk begun disk=D",
            "disk done disk=D",
            "place done placed=0"
        ]
    );
    assert_eq!(case.volumes().len(), 1);
}

/// B8: the access a real run gives its disks is `sync`'s own, the CA first. A CA that fails its check stops
/// it before any key is made.
#[test]
fn a_connection_is_prepared_only_after_the_ca_is_checked() {
    let world = World::new("lease-disks-access");
    let key = HostKey::linux_arm64(PROJECT);
    let platform = agentspace_platforms::for_platform(&key.platform).unwrap();
    let refused = Failure {
        message: "agentspace: The CA is not usable.".to_string(),
        caller: CallerFailure::Same,
    };
    let ended = world.run(|seams| {
        let seams = Seams {
            ca_check: &|_, _| Err(refused.clone()),
            clock: seams.clock,
            find_go: seams.find_go,
            localswim_checkout: seams.localswim_checkout.clone(),
            push: seams.push,
            folder: crate::folder::CommandFolder::new(),
            ssh_dir: seams.ssh_dir.clone(),
            operator_dir: seams.operator_dir.clone(),
            find_git: seams.find_git,
            read_output: seams.read_output,
            operator_hash: seams.operator_hash,
        };
        prepare(&world.ctx, &CaEnv::default(), &key, platform, &seams)
    });
    assert_eq!(ended, Err(refused));
    let folder = agentspace_hosts::host_dir_keyed(Path::new(&world.ctx.home), &key);
    assert!(!folder.exists());
}

include!("named_host_lease_disks_tests.rs");
