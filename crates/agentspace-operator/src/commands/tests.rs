//! The commands against stand-ins: each one's calls in order, each failure's message, `-Quiet`,
//! and `up` with `AGENTSPACE_NESTED` set.

use super::*;
use crate::cli::DEFAULT_GIB;
use crate::testing::{FakeAws, FakeClock, FakeReach, FakeRemote, FakeSay, StandinSeam, TempHome};
use agentspace_hosts::hosts_path;
use agentspace_operator_api::AwsError;
use serde_json::json;

mod named_hosts;
mod status_all;
mod unleased_log;

const ID: &str = "i-1234567890abcdef0";
const VOLUME: &str = "vol-1234567890abcdef0";

fn instance(state: &str) -> Value {
    json!({"Reservations": [{"Instances": [{
        "State": {"Name": state},
        "LaunchTime": "2020-01-01T00:00:00+00:00",
        "InstanceType": "m9g.xlarge",
        "RootDeviceName": "/dev/sda1",
        "BlockDeviceMappings": [
            {"DeviceName": "/dev/sdb", "Ebs": {"VolumeId": "vol-fedcba9876543210f"}},
            {"DeviceName": "/dev/sda1", "Ebs": {"VolumeId": VOLUME}}
        ]
    }]}]})
}

fn volume(size: i64) -> Value {
    json!({"Volumes": [{"Size": size}]})
}

/// What `cloudformation describe-stacks` answers for a stack in `status`.
fn stack(status: &str) -> Value {
    json!({"Stacks": [{"StackStatus": status}]})
}

fn ping(status: &str) -> Value {
    json!({"InstanceInformationList": [{"PingStatus": status}]})
}

/// The element of [`instance`]'s answer, or of an answer made from it, as `status -All`'s answers
/// hold it: with its host's instance ID, by which it is matched.
fn of_host(id: &str, mut answer: Value) -> Value {
    let mut element = answer["Reservations"][0]["Instances"][0].take();
    element["InstanceId"] = json!(id);
    element
}

/// The answers of `status -All`'s read of one region whose hosts are these elements ([`of_host`]),
/// in the order of its calls: every instance, each in a reservation of its own as EC2 gives them,
/// every root volume at 8 GiB, and every running instance's agent `Online`. As the read does, it
/// leaves out the volumes' answer when no element has a root volume, and Session Manager's when none
/// is running.
fn region_answers(elements: Vec<Value>) -> Vec<Result<Value, AwsError>> {
    let volumes: Vec<Value> = elements
        .iter()
        .filter_map(|e| e["BlockDeviceMappings"].as_array()?.last())
        .map(|root| json!({"VolumeId": root["Ebs"]["VolumeId"], "Size": 8}))
        .collect();
    let online: Vec<Value> = elements
        .iter()
        .filter(|e| e["State"]["Name"] == "running")
        .map(|e| json!({"InstanceId": e["InstanceId"], "PingStatus": "Online"}))
        .collect();
    let instances: Vec<Value> = elements
        .into_iter()
        .map(|e| json!({"Instances": [e]}))
        .collect();
    let mut answers = vec![ok(json!({"Reservations": instances}))];
    if !volumes.is_empty() {
        answers.push(ok(json!({"Volumes": volumes})));
    }
    if !online.is_empty() {
        answers.push(ok(json!({"InstanceInformationList": online})));
    }
    answers
}

const OTHER_ID: &str = "i-fedcba9876543210f";

/// A region beside the default one, us-east-2.
const OTHER_REGION: &str = "us-east-1";

fn record(project: &str, state: HostState, instance_id: Option<&str>) -> Record {
    Record {
        last_success_at: None,
        full_run_at: None,
        fingerprint: None,
        platform: None,
        host: None,
        region: None,
        project: project.to_string(),
        stack: agentspace_hosts::stack_name(project),
        state,
        instance_id: instance_id.map(str::to_string),
        instance_type: None,
        last_attempt_at: None,
    }
}

/// A throwaway home that holds this host registry.
fn home_with_registry(name: &str, hosts: &Hosts) -> TempHome {
    let home = TempHome::new(name);
    let h = home.ctx().home;
    let held = agentspace_hosts::lock(&h).unwrap();
    agentspace_hosts::write(&h, hosts, &held).unwrap();
    home
}

/// A throwaway home whose host registry holds swimcoach's record with an instance ID.
fn home_with_cache(name: &str) -> TempHome {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    home_with_registry(name, &hosts)
}

/// A throwaway home whose host registry holds swimcoach's record and the `agentspace` project's
/// host, each with an instance ID of its own.
fn home_with_two_hosts(name: &str, state: HostState) -> TempHome {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", state, Some(OTHER_ID)));
    home_with_registry(name, &hosts)
}

fn host_request(command: Command, project: &str) -> Request {
    Request {
        host: Some(project.to_string()),
        ..request(command)
    }
}

fn all_request(command: Command) -> Request {
    Request {
        all: true,
        ..request(command)
    }
}

struct Rig {
    say: FakeSay,
    aws: FakeAws,
    remote: FakeRemote,
    clock: FakeClock,
    reach: FakeReach,
    ctx: Context,
    ca_env: CaEnv,
}

impl Rig {
    fn new(
        home: &TempHome,
        quiet: bool,
        nested: bool,
        answers: Vec<Result<Value, AwsError>>,
    ) -> Self {
        Self::with_exit(home, quiet, nested, answers, 0)
    }

    fn with_exit(
        home: &TempHome,
        quiet: bool,
        nested: bool,
        answers: Vec<Result<Value, AwsError>>,
        exit: i32,
    ) -> Self {
        let ctx = home.ctx_nested(nested);
        // swimcoach's registry (D128), unless the test has written its own.
        let path = hosts_path(&ctx.home);
        if !path.exists() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, SWIMCOACH_REGISTRY).unwrap();
        }
        Rig {
            say: FakeSay::new(quiet),
            aws: FakeAws::new(answers),
            remote: FakeRemote::new(exit),
            clock: FakeClock::new(),
            reach: FakeReach::default(),
            ctx,
            ca_env: CaEnv::default(),
        }
    }

    fn run(&self, request: &Request) -> Result<(), Failure> {
        done(dispatch(
            request,
            &Parts {
                ctx: &self.ctx,
                ca_env: &self.ca_env,
                say: &self.say,
                report: &self.say,
                aws: &self.aws,
                remote: &self.remote,
                clock: &self.clock,
                reach: &self.reach,
            },
        ))
    }
}

/// A command that is not `guard` ends in `Done` or a failure; `guard`'s outcomes are tested in
/// guard.rs and tests/guard_dispatch.rs.
fn done(result: Result<Outcome, Failure>) -> Result<(), Failure> {
    result.map(|outcome| assert_eq!(outcome, Outcome::Done))
}

/// swimcoach's ordinary record alone, `ready` (D128).
const SWIMCOACH_REGISTRY: &[u8] =
    b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n";

fn request(command: Command) -> Request {
    Request {
        command,
        gib: DEFAULT_GIB,
        alias: None,
        // swimcoach's host, named by -Host as every host is (D128).
        host: Some("swimcoach".to_string()),
        all: false,
        instance_type: None,
        quiet: false,
        platform: agentspace_hosts::LINUX_ARM64.to_string(),
        confirm: None,
        unleased: false,
        project: None,
        remove: false,
        set: None,
        network_region: None,
        disk: None,
        boot_disk: None,
        join: false,
        check: false,
    }
}

fn ok(value: Value) -> Result<Value, AwsError> {
    Ok(value)
}

// ---- up ----

#[test]
fn up_starts_nothing_for_a_host_running_a_long_time_signs_and_pushes_over_its_own_alias() {
    let home = home_with_cache("up-running");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("ec2 describe-instances --instance-ids {ID}"),
            format!("ec2 describe-instances --instance-ids {ID}"),
        ]
    );
    assert_eq!(rig.say.lines(), vec![format!("Ready: {ID}")]);
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access swimcoach".to_string(),
            format!("push {ID} agentspace-host.swimcoach swimcoach")
        ]
    );
}

#[test]
fn up_pushes_over_the_alias_it_was_given() {
    let home = home_with_cache("up-alias");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    let mut req = request(Command::Up);
    req.alias = Some("lease-a.b_c".to_string());
    rig.run(&req).unwrap();
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access swimcoach".to_string(),
            format!("push {ID} lease-a.b_c swimcoach")
        ]
    );
}

#[test]
fn a_nested_up_does_not_push() {
    let home = home_with_cache("up-nested");
    let rig = Rig::new(
        &home,
        false,
        true,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(rig.say.lines(), vec![format!("Ready: {ID}")]);
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn quiet_up_prints_nothing_and_still_pushes() {
    let home = home_with_cache("up-quiet");
    let rig = Rig::new(
        &home,
        true,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.run(&request(Command::Up)).unwrap();
    assert!(rig.say.lines().is_empty());
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access swimcoach".to_string(),
            format!("push {ID} agentspace-host.swimcoach swimcoach")
        ]
    );
}

#[test]
fn up_starts_a_stopped_host_waits_for_it_and_then_pushes() {
    let home = home_with_cache("up-stopped");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(json!({})),
            ok(ping("Online")),
            ok(json!({"Command": {"CommandId": "command-1"}})),
            ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
        ],
    );
    rig.run(&request(Command::Up)).unwrap();
    let calls = rig.aws.calls();
    assert_eq!(
        calls[0],
        format!("ec2 describe-instances --instance-ids {ID}")
    );
    assert_eq!(calls[1], format!("ec2 start-instances --instance-ids {ID}"));
    assert!(calls[2].starts_with("ssm describe-instance-information"));
    assert!(calls[3].starts_with("ssm send-command"));
    assert!(calls[4].starts_with("ssm get-command-invocation"));
    assert_eq!(
        rig.say.lines(),
        vec![format!("Starting {ID}..."), format!("Ready: {ID}")]
    );
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access swimcoach".to_string(),
            format!("push {ID} agentspace-host.swimcoach swimcoach")
        ]
    );
}

// ---- up's step 1a: the host's provision.lock (D138, O1; #0342) ----

const UNDER_WAY: &str = "agentspace: A provisioning run or resize for 'swimcoach' is under way; the host was not started.";

/// swimcoach's `provision.lock`, tried and held by the test, in this process.
fn hold_swimcoach_lock(rig: &Rig) -> agentspace_hosts::RunLock {
    agentspace_hosts::try_run_lock_keyed(&rig.ctx.home, &HostKey::linux_arm64("swimcoach"))
        .unwrap()
        .expect("The test takes a free lock")
}

/// Whether swimcoach's lock is free now, tried and let go at once.
fn swimcoach_lock_is_free(rig: &Rig) -> bool {
    agentspace_hosts::try_run_lock_keyed(&rig.ctx.home, &HostKey::linux_arm64("swimcoach"))
        .unwrap()
        .is_some()
}

#[test]
fn up_starts_no_stopped_host_while_its_provision_lock_is_held() {
    for state in ["stopped", "stopping"] {
        let home = home_with_cache(&format!("up-held-{state}"));
        // A start, were one made, would find its answers.
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![
                ok(instance(state)),
                ok(json!({})),
                ok(json!({})),
                ok(ping("Online")),
            ],
        );
        let held = hold_swimcoach_lock(&rig);
        let failure = rig.run(&request(Command::Up)).unwrap_err();
        assert_eq!(failure.message, UNDER_WAY, "{state}");
        assert_eq!(failure.caller, CallerFailure::Same, "{state}");
        // One read of the state and nothing else: no start, no wait, no Ready, no push.
        assert_eq!(
            rig.aws.calls(),
            vec![format!("ec2 describe-instances --instance-ids {ID}")],
            "{state}"
        );
        assert!(rig.say.lines().is_empty(), "{state}");
        assert!(rig.reach.calls().is_empty(), "{state}");
        drop(held);
        assert!(swimcoach_lock_is_free(&rig), "{state}");
    }
}

#[test]
fn up_of_a_running_host_is_unchanged_by_a_held_provision_lock() {
    let home = home_with_cache("up-held-running");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(instance("running")),
            ok(instance("running")),
        ],
    );
    let _held = hold_swimcoach_lock(&rig);
    rig.run(&request(Command::Up)).unwrap();
    // The lock's state read, then the shared step's two reads; nothing started.
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 describe-instances --instance-ids {ID}"); 3]
    );
    assert_eq!(rig.say.lines(), vec![format!("Ready: {ID}")]);
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access swimcoach".to_string(),
            format!("push {ID} agentspace-host.swimcoach swimcoach")
        ]
    );
}

#[test]
fn a_host_in_a_state_the_start_fails_on_fails_there_whoever_holds_the_provision_lock() {
    let home = home_with_cache("up-held-terminated");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("terminated")), ok(instance("terminated"))],
    );
    let _held = hold_swimcoach_lock(&rig);
    let failure = rig.run(&request(Command::Up)).unwrap_err();
    assert_eq!(
        failure.message,
        format!("agentspace: Instance {ID} is terminated.")
    );
    assert_eq!(failure.caller, CallerFailure::NotAvailable);
}

#[test]
fn up_starts_a_stopped_host_when_its_provision_lock_is_free_and_holds_nothing() {
    let home = home_with_cache("up-free-stopped");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(json!({})),
            ok(ping("Online")),
            ok(json!({"Command": {"CommandId": "command-1"}})),
            ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
        ],
    );
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(
        rig.aws.calls()[..2],
        [
            format!("ec2 describe-instances --instance-ids {ID}"),
            format!("ec2 start-instances --instance-ids {ID}")
        ]
    );
    // The try held nothing, and made neither the host's folder nor the lock's file.
    assert!(swimcoach_lock_is_free(&rig));
}

#[test]
fn up_makes_neither_the_lock_file_nor_the_host_folder() {
    let home = home_with_cache("up-no-lock-file");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    let folder = agentspace_hosts::host_run_lock_path_keyed(
        &rig.ctx.home,
        &HostKey::linux_arm64("swimcoach"),
    );
    assert!(!folder.exists());
    rig.run(&request(Command::Up)).unwrap();
    assert!(!folder.exists(), "The try made the lock's file");
    assert!(
        !folder.parent().unwrap().exists(),
        "The try made the host's folder"
    );
}

#[test]
fn up_starts_nothing_when_its_provision_lock_cannot_be_tried() {
    let home = home_with_cache("up-lock-blocked");
    let rig = Rig::new(&home, false, false, vec![ok(instance("stopped"))]);
    // A folder at the lock's path is not a free lock.
    let lock = agentspace_hosts::host_run_lock_path_keyed(
        &rig.ctx.home,
        &HostKey::linux_arm64("swimcoach"),
    );
    std::fs::create_dir_all(&lock).unwrap();
    let failure = rig.run(&request(Command::Up)).unwrap_err();
    // The message holds the lock's full path, so a failure here does not print it.
    let prefix = format!("agentspace: Cannot take {}: ", lock.display());
    assert!(
        failure.message.starts_with(&prefix)
            && failure.message.ends_with('.')
            && !failure.message[prefix.len()..].is_empty(),
        "The failure is not the lock's"
    );
    assert_eq!(failure.caller, CallerFailure::CouldNotReach);
    assert!(rig.aws.calls().is_empty());
}

// ---- The instance found ready (D171 G7, D172 K13; #0474) ----

/// Forgets this thread's noted instance as a test begins and as it ends, however it ends: under
/// `--test-threads=1` every test runs on one thread.
struct CleanNote;

impl CleanNote {
    fn start() -> CleanNote {
        agentspace_run::forget_ready_instance();
        CleanNote
    }
}

impl Drop for CleanNote {
    fn drop(&mut self) {
        agentspace_run::forget_ready_instance();
    }
}

/// What the next program this thread starts would be given, in a word: an assertion shows this and
/// never the value.
fn noted() -> &'static str {
    match agentspace_run::ready_instance().as_deref() {
        None => "none",
        Some(ID) => "swimcoach's",
        Some(OTHER_ID) => "the other host's",
        Some(_) => "something else",
    }
}

/// The answers of an `up` that waits for a running host: its state, its launch time of a minute ago,
/// and a finished patch run.
fn young_running_answers() -> Vec<Result<Value, AwsError>> {
    let young = instance_launched("running", now_unix() - 60);
    vec![
        ok(young.clone()),
        ok(young),
        ok(ping("Online")),
        ok(json!({"Command": {"CommandId": "command-1"}})),
        ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
    ]
}

/// A nested `up` told the instance is ready reads its state and nothing more, and prints `Ready`. The
/// same `up` told nothing, told of another host's instance, or not nested, waits for it.
/// (plant ri3-step-ignores) (plant ri4-any-instance) (plant ri7-up-not-nested)
#[test]
fn a_nested_up_does_not_wait_again_for_the_instance_found_ready() {
    let _clean = CleanNote::start();
    let described = format!("ec2 describe-instances --instance-ids {ID}");
    for (what, nested, value, waits) in [
        ("nested and told", true, Some(ID), false),
        ("nested and told nothing", true, None, true),
        ("nested and told of another", true, Some(OTHER_ID), true),
        ("not nested and told", false, Some(ID), true),
    ] {
        let home = home_with_cache("up-ready-instance");
        let mut rig = Rig::new(&home, false, nested, young_running_answers());
        rig.reach.ready_instance = value.map(str::to_string);
        rig.run(&request(Command::Up)).unwrap();
        let calls = rig.aws.calls();
        if waits {
            assert_eq!(calls.len(), 5, "{what}: {calls:?}");
            assert!(calls[3].starts_with("ssm send-command"), "{what}");
        } else {
            assert_eq!(calls, [described.as_str()], "{what}");
        }
        assert_eq!(rig.say.lines(), [format!("Ready: {ID}")], "{what}");
    }
}

/// A nested `up` told the instance is ready starts and waits for it when it is stopped, as before.
/// (plant ri5-any-state)
#[test]
fn a_nested_up_starts_and_waits_for_the_instance_found_ready_when_it_is_stopped() {
    let _clean = CleanNote::start();
    let home = home_with_cache("up-ready-stopped");
    let mut rig = Rig::new(
        &home,
        false,
        true,
        vec![
            ok(instance("stopped")),
            ok(json!({})),
            ok(ping("Online")),
            ok(json!({"Command": {"CommandId": "command-1"}})),
            ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
        ],
    );
    rig.reach.ready_instance = Some(ID.to_string());
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(rig.aws.calls().len(), 5, "{:?}", rig.aws.calls());
}

/// `up` notes its instance once its wait has succeeded, so its push's ssh is given it, and a failed
/// `up` leaves none noted, an earlier one included. (plant ri16-up-none)
#[test]
fn up_notes_the_instance_it_found_ready_and_a_failed_up_leaves_none() {
    let _clean = CleanNote::start();
    let home = home_with_cache("up-notes");
    let rig = Rig::new(&home, false, false, young_running_answers());
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(noted(), "swimcoach's");

    for earlier in [ID, OTHER_ID] {
        agentspace_run::note_ready_instance(earlier);
        let home = home_with_cache("up-notes-none");
        let rig = Rig::new(&home, false, false, vec![ok(instance("terminated"))]);
        rig.run(&request(Command::Up)).unwrap_err();
        assert_eq!(noted(), "none");
    }
}

/// A stop forgets the instance before its request, so it is forgotten when EC2 refuses it too, and
/// `down -All` forgets with each host. (plant ri11-stop-keeps)
#[test]
fn a_stop_forgets_the_instance_found_ready() {
    let _clean = CleanNote::start();
    for answer in [ok(json!({})), Err(AwsError::Failed("Refused.".to_string()))] {
        agentspace_run::note_ready_instance(ID);
        let home = home_with_cache("down-forgets");
        let rig = Rig::new(&home, false, false, vec![answer]);
        let _ = rig.run(&request(Command::Down));
        assert_eq!(rig.aws.calls().len(), 1);
        assert_eq!(noted(), "none");
    }
    agentspace_run::note_ready_instance(OTHER_ID);
    let home = home_with_two_hosts("down-all-forgets", HostState::Ready);
    let rig = Rig::new(&home, false, false, vec![ok(json!({})), ok(json!({}))]);
    rig.run(&all_request(Command::Down)).unwrap();
    assert_eq!(rig.aws.calls().len(), 2);
    assert_eq!(noted(), "none");
}

/// A provisioning run's own start is the shared step, run under the lock the run holds, and the step
/// MUST NOT try the lock: it starts the stopped host with the lock held (D138, O1).
#[test]
fn the_shared_start_step_starts_a_stopped_host_with_the_provision_lock_held() {
    let home = home_with_cache("shared-step-held");
    let rig = Rig::new(&home, false, false, Vec::new());
    let aws = FakeAws::new(vec![
        ok(instance("stopped")),
        ok(json!({})),
        ok(ping("Online")),
        ok(json!({"Command": {"CommandId": "command-1"}})),
        ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
    ]);
    let _held = hold_swimcoach_lock(&rig);
    agentspace_box::start_and_wait_for(
        &aws,
        agentspace_operator_api::DEFAULT_REGION,
        &rig.say,
        &rig.clock,
        ID,
        "agentspace-host.swimcoach",
        &agentspace_box::AlwaysStart,
    )
    .unwrap();
    assert_eq!(
        aws.calls()[..2],
        [
            format!("ec2 describe-instances --instance-ids {ID}"),
            format!("ec2 start-instances --instance-ids {ID}")
        ]
    );
    assert_eq!(
        rig.say.lines(),
        vec![format!("Starting {ID}..."), format!("Ready: {ID}")]
    );
}

// ---- up's line in start.log (D171 G3, D172 K12; E1.08-T02-S01, #0473) ----

/// An EC2 whose host is in `state`, and whose `start-instances` fails when `refuses`. It counts the
/// log's lines at each `ec2 wait` and each `ec2 start-instances`.
struct LogAws<'a> {
    home: &'a std::path::Path,
    state: &'a str,
    refuses: bool,
    at_wait: std::cell::RefCell<Vec<usize>>,
    at_start: std::cell::RefCell<Vec<usize>>,
}

impl Aws for LogAws<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        match call.operation {
            "describe-instances" => Ok(instance(self.state)),
            "wait" => {
                self.at_wait.borrow_mut().push(start_lines(self.home).len());
                Ok(Value::Null)
            }
            "start-instances" => {
                self.at_start
                    .borrow_mut()
                    .push(start_lines(self.home).len());
                if self.refuses {
                    Err(AwsError::Failed("no capacity".into()))
                } else {
                    Ok(json!({}))
                }
            }
            "describe-instance-information" => Ok(ping("Online")),
            "send-command" => Ok(json!({"Command": {"CommandId": "command-1"}})),
            "get-command-invocation" => {
                Ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"}))
            }
            other => panic!("Unexpected call {other}"),
        }
    }
}

/// The lines of `start.log` in `home`, each without its time and without the names above, which are
/// the machine's own on Windows and `-` on any other system. With no file, none.
fn start_lines(home: &std::path::Path) -> Vec<String> {
    let path = agentspace_hosts::start_log_path(home);
    if !path.exists() {
        return Vec::new();
    }
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| {
            let (time, rest) = line.split_once(' ').unwrap();
            assert!(agentspace_state::parse_time(time).is_some(), "{time}");
            let (fields, above) = rest.split_once(" above=").unwrap();
            assert!(!above.is_empty());
            assert!(cfg!(windows) || above == "-", "{above}");
            fields.to_string()
        })
        .collect()
}

/// `up` of a `stopped` host, and of a `stopping` one after its wait, leaves one line, there as
/// `start-instances` is called and kept when the call fails. It leaves none for a host that is
/// running, or one whose provision lock another holds. (plant st2-up)
#[test]
fn up_leaves_one_line_for_each_start_it_asks_for() {
    for (state, held, starts) in [
        ("stopped", false, true),
        ("stopping", false, true),
        ("running", false, false),
        ("pending", false, false),
        ("stopped", true, false),
        ("stopping", true, false),
    ] {
        for (nested, says) in [(false, "no"), (true, "yes")] {
            for refuses in [false, true] {
                let what = format!("{state}, held {held}, nested {nested}, refuses {refuses}");
                let home = home_with_cache("up-start-log");
                let rig = Rig::new(&home, false, nested, Vec::new());
                let lock = held.then(|| hold_swimcoach_lock(&rig));
                let aws = LogAws {
                    home: &rig.ctx.home,
                    state,
                    refuses,
                    at_wait: Default::default(),
                    at_start: Default::default(),
                };
                let mut up = request(Command::Up);
                // The push's alias is not the start's.
                up.alias = Some("agentspace-swimcoach-aaaaaaaa".to_string());
                let result = done(dispatch(
                    &up,
                    &Parts {
                        ctx: &rig.ctx,
                        ca_env: &rig.ca_env,
                        say: &rig.say,
                        report: &rig.say,
                        aws: &aws,
                        remote: &rig.remote,
                        clock: &rig.clock,
                        reach: &rig.reach,
                    },
                ));
                assert_eq!(result.is_err(), held || (starts && refuses), "{what}");
                let line = format!(
                    "host=swimcoach start asked program=agentspace-operator alias=- nested={says}"
                );
                let lines = if starts { vec![line] } else { vec![] };
                assert_eq!(start_lines(&rig.ctx.home), lines, "{what}");
                assert_eq!(*aws.at_start.borrow(), vec![1; lines.len()], "{what}");
                let waits = usize::from(starts && state == "stopping");
                assert_eq!(*aws.at_wait.borrow(), vec![0; waits], "{what}");
                drop(lock);
            }
        }
    }
}

#[test]
fn up_rebuilds_a_missing_cache_from_the_stack_and_writes_it() {
    let home = TempHome::new("up-rebuild");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(json!({"Stacks": [{"Outputs": [
                {"OutputKey": "Other", "OutputValue": "x"},
                {"OutputKey": "InstanceId", "OutputValue": ID}
            ]}]})),
            ok(instance("running")),
            ok(instance("running")),
        ],
    );
    rig.run(&request(Command::Up)).unwrap();
    assert_eq!(
        rig.aws.calls()[0],
        "cloudformation describe-stacks --stack-name agentspace-host-swimcoach"
    );
    // The change writes the registry, holding swimcoach's record with the ID.
    let hosts = agentspace_hosts::read(&rig.ctx.home).unwrap();
    assert_eq!(hosts.hosts.len(), 1);
    assert_eq!(hosts.hosts[0].instance_id.as_deref(), Some(ID));
    assert_eq!(hosts.hosts[0].stack, "agentspace-host-swimcoach");
}

#[test]
fn a_stack_with_no_instance_id_output_fails_and_writes_no_cache() {
    let home = TempHome::new("up-no-output");
    let rig = Rig::new(&home, false, false, vec![ok(json!({"Stacks": [{}]}))]);
    let failure = rig.run(&request(Command::Up)).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Stack 'agentspace-host-swimcoach' has no InstanceId output."
    );
    assert_eq!(
        std::fs::read(hosts_path(&rig.ctx.home)).unwrap(),
        SWIMCOACH_REGISTRY,
        "No registry is written"
    );
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn a_registry_that_is_not_valid_fails_every_host_command_with_its_name_and_no_aws_call() {
    for command in [
        Command::Up,
        Command::Down,
        Command::Status,
        Command::Grow,
        Command::Sync,
        Command::Deploy,
        Command::Bootstrap,
    ] {
        let home = TempHome::new("registry-invalid");
        let rig = Rig::new(&home, false, false, vec![]);
        let path = hosts_path(&rig.ctx.home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            b"{\"version\":0,\"hosts\":[{\"project\":\"other\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}",
        )
        .unwrap();
        let failure = rig.run(&request(command)).unwrap_err();
        assert!(
            failure.message.starts_with(&format!(
                "agentspace: The host registry {} cannot be read: ",
                path.display()
            )),
            "{command:?}: {}",
            failure.message
        );
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        assert!(rig.aws.calls().is_empty(), "{command:?}");
        assert!(rig.reach.calls().is_empty(), "{command:?}");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{\"version\":0,\"hosts\":[{\"project\":\"other\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}"
        );
    }
}

#[test]
fn ca_ignores_the_registry_and_provision_handles_its_own_read_failure() {
    let home = TempHome::new("registry-ca");
    let rig = Rig::new(&home, false, false, vec![]);
    let path = hosts_path(&rig.ctx.home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not json").unwrap();
    rig.run(&request(Command::Ca)).unwrap();
    rig.run(&host_request(Command::Provision, "agentspace"))
        .unwrap();
    assert_eq!(
        rig.reach.calls(),
        vec!["ca".to_string(), "provision agentspace".to_string()]
    );
}

#[test]
fn an_instance_in_another_state_fails_up_and_nothing_is_pushed() {
    let home = home_with_cache("up-terminated");
    let rig = Rig::new(&home, false, false, vec![ok(instance("terminated"))]);
    let failure = rig.run(&request(Command::Up)).unwrap_err();
    assert_eq!(
        failure.message,
        format!("agentspace: Instance {ID} is terminated.")
    );
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn an_expired_sign_in_fails_every_aws_command_with_the_sign_in_message() {
    for command in [Command::Up, Command::Down, Command::Status, Command::Grow] {
        let home = home_with_cache("sign-in");
        let rig = Rig::new(&home, false, false, vec![Err(AwsError::SignIn)]);
        let failure = rig.run(&request(command)).unwrap_err();
        assert_eq!(
            failure.message,
            agentspace_operator_api::SIGN_IN_MESSAGE,
            "{command:?}"
        );
        assert_eq!(failure.caller, CallerFailure::Same);
    }
}

#[test]
fn another_aws_failure_is_agentspace_and_the_clis_text() {
    let home = home_with_cache("aws-failed");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![Err(AwsError::Failed("It went wrong.".to_string()))],
    );
    let failure = rig.run(&request(Command::Status)).unwrap_err();
    assert_eq!(failure.message, "agentspace: It went wrong.");
}

// ---- down ----

#[test]
fn down_reads_the_stop_answer_no_further_than_its_exit_code() {
    // Operator.md, What is read from each answer: `ec2 stop-instances` is `Checked`, never
    // parsed, so an answer that is not JSON cannot fail the command.
    let home = home_with_cache("down-checked");
    let rig = Rig::new(&home, false, false, vec![ok(Value::Null)]);
    rig.run(&request(Command::Down)).unwrap();
    assert_eq!(rig.aws.outputs(), vec![Output::Checked]);
}

#[test]
fn down_asks_ec2_to_stop_and_says_so() {
    let home = home_with_cache("down");
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&request(Command::Down)).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {ID}")]
    );
    assert_eq!(rig.say.lines(), vec![format!("Stopping {ID}.")]);
}

#[test]
fn quiet_down_prints_nothing() {
    let home = home_with_cache("down-quiet");
    let rig = Rig::new(&home, true, false, vec![ok(json!({}))]);
    rig.run(&request(Command::Down)).unwrap();
    assert!(rig.say.lines().is_empty());
}

#[test]
fn a_down_that_ec2_refuses_prints_no_stopping_line() {
    let home = home_with_cache("down-refused");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![Err(AwsError::Failed("Refused.".to_string()))],
    );
    let failure = rig.run(&request(Command::Down)).unwrap_err();
    assert_eq!(failure.message, "agentspace: Refused.");
    assert!(rig.say.lines().is_empty());
}

// ---- status ----

fn status_lines(ssm: &str, state: &str) -> Vec<String> {
    vec![
        "Hostname  architect".to_string(),
        format!("Instance  {ID}"),
        format!("State     {state}"),
        "Type      m9g.xlarge".to_string(),
        format!("Disk      8 GiB gp3 ({VOLUME})"),
        format!("SSM       {ssm}"),
    ]
}

#[test]
fn status_of_a_running_box_asks_session_manager() {
    for (answer, shown) in [
        (ping("Online"), "online"),
        (ping("ConnectionLost"), "not yet"),
        (json!({"InstanceInformationList": []}), "not yet"),
    ] {
        let home = home_with_cache("status-running");
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![ok(instance("running")), ok(volume(8)), ok(answer)],
        );
        rig.run(&request(Command::Status)).unwrap();
        assert_eq!(
            rig.aws.calls(),
            vec![
                format!("ec2 describe-instances --instance-ids {ID}"),
                format!("ec2 describe-volumes --volume-ids {VOLUME}"),
                format!("ssm describe-instance-information --filters Key=InstanceIds,Values={ID}"),
            ]
        );
        assert_eq!(rig.say.lines(), status_lines(shown, "running"));
    }
}

#[test]
fn status_of_a_box_that_is_not_running_never_asks_session_manager() {
    for state in [
        "pending",
        "stopping",
        "stopped",
        "shutting-down",
        "terminated",
    ] {
        let home = home_with_cache("status-stopped");
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![ok(instance(state)), ok(volume(8))],
        );
        rig.run(&request(Command::Status)).unwrap();
        assert_eq!(rig.aws.calls().len(), 2, "{state}");
        assert_eq!(rig.say.lines(), status_lines("-", state));
    }
}

#[test]
fn status_prints_whatever_quiet_says() {
    let home = home_with_cache("status-quiet");
    let rig = Rig::new(
        &home,
        true,
        false,
        vec![ok(instance("stopped")), ok(volume(8))],
    );
    rig.run(&request(Command::Status)).unwrap();
    assert_eq!(rig.say.lines(), status_lines("-", "stopped"));
}

#[test]
fn status_never_starts_the_box() {
    let home = home_with_cache("status-never-starts");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("stopped")), ok(volume(8))],
    );
    rig.run(&request(Command::Status)).unwrap();
    assert!(
        rig.aws
            .calls()
            .iter()
            .all(|c| !c.starts_with("ec2 start-instances"))
    );
}

#[test]
fn status_prints_no_line_when_a_call_fails() {
    let home = home_with_cache("status-fails");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            Err(AwsError::Failed("No volume.".to_string())),
        ],
    );
    assert!(rig.run(&request(Command::Status)).is_err());
    assert!(rig.say.lines().is_empty());
}

#[test]
fn status_fails_on_the_first_missing_member_by_its_path() {
    let without = |member: &str| {
        let mut answer = instance("running");
        answer["Reservations"][0]["Instances"][0]
            .as_object_mut()
            .unwrap()
            .remove(member);
        answer
    };
    let cases = [
        ("State", "Reservations[0].Instances[0].State.Name"),
        ("InstanceType", "Reservations[0].Instances[0].InstanceType"),
        (
            "RootDeviceName",
            "Reservations[0].Instances[0].RootDeviceName",
        ),
        (
            "BlockDeviceMappings",
            "Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId",
        ),
    ];
    for (member, path) in cases {
        let home = home_with_cache("status-missing");
        let rig = Rig::new(&home, false, false, vec![ok(without(member))]);
        let failure = rig.run(&request(Command::Status)).unwrap_err();
        assert_eq!(
            failure.message,
            format!("agentspace: Unexpected answer from ec2 describe-instances: no {path}."),
            "{member}"
        );
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
    }
}

#[test]
fn status_fails_for_a_volume_with_no_size() {
    let home = home_with_cache("status-no-size");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("stopped")), ok(json!({"Volumes": [{}]}))],
    );
    let failure = rig.run(&request(Command::Status)).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from ec2 describe-volumes: no Volumes[0].Size."
    );
}

/// An instance's answer whose root volume is already detached, in each of the forms pin T02-S03-P1
/// of v1.0-T02 names: no `BlockDeviceMappings`, an empty one, one with no element at the root
/// device name, and one whose root element has no `Ebs.VolumeId` (#0278).
fn without_root_volume(state: &str) -> Vec<(&'static str, Value)> {
    let with_mappings = |mappings: Value| {
        let mut answer = instance(state);
        answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"] = mappings;
        answer
    };
    let mut none = instance(state);
    none["Reservations"][0]["Instances"][0]
        .as_object_mut()
        .unwrap()
        .remove("BlockDeviceMappings");
    vec![
        ("no BlockDeviceMappings", none),
        ("an empty BlockDeviceMappings", with_mappings(json!([]))),
        (
            "no element at the root device name",
            with_mappings(json!([
                {"DeviceName": "/dev/sdb", "Ebs": {"VolumeId": "vol-fedcba9876543210f"}}
            ])),
        ),
        (
            "a root element with no Ebs.VolumeId",
            with_mappings(json!([{"DeviceName": "/dev/sda1"}])),
        ),
    ]
}

#[test]
fn status_of_an_instance_going_away_with_no_root_volume_prints_disk_as_a_dash() {
    for state in ["shutting-down", "terminated"] {
        for (form, answer) in without_root_volume(state) {
            let home = home_with_cache("status-going-away");
            let rig = Rig::new(&home, false, false, vec![ok(answer)]);
            let result = rig.run(&request(Command::Status));
            assert!(result.is_ok(), "{state}, {form}: {result:?}");
            assert_eq!(
                rig.say.lines(),
                vec![
                    "Hostname  architect".to_string(),
                    format!("Instance  {ID}"),
                    format!("State     {state}"),
                    "Type      m9g.xlarge".to_string(),
                    "Disk      -".to_string(),
                    "SSM       -".to_string(),
                ],
                "{state}, {form}"
            );
            assert_eq!(
                rig.aws.calls(),
                vec![format!("ec2 describe-instances --instance-ids {ID}")],
                "{state}, {form}: no volume call"
            );
        }
    }
}

const BOOT_READ: &str =
    "ec2 describe-snapshots --owner-ids self --filters Name=tag-key,Values=agentspace-boot";

fn boot_snapshot(host: &str, machine: &str) -> Value {
    json!({
        "SnapshotId":format!("snap-{}", &machine[2..]), "VolumeId":VOLUME,
        "StartTime":"2020-01-02T00:00:00Z", "VolumeSize":12,
        "FullSnapshotSizeInBytes":9_126_805_504_i64,"State":"completed","Encrypted":true,
        "Tags":[{"Key":"agentspace-boot","Value":host},
                {"Key":"agentspace-boot-machine","Value":machine},
                {"Key":"agentspace-boot-launch","Value":"2020-01-01T00:00:00+00:00"}]
    })
}

fn saved_line() -> String {
    let time = status::saved_since(
        1_577_923_200,
        FakeReach::default().local_offset(1_577_923_200),
    );
    format!("Disk      put away, 8.5 of 12 GiB, since {time}")
}

#[test]
fn a_stopped_host_with_no_mapping_at_its_root_needs_a_save_of_this_launch() {
    for count in [0, 1] {
        let mut answer = instance("stopped");
        answer["Reservations"][0]["Instances"][0]["InstanceId"] = json!(ID);
        // Keep either no mappings or just the data disk.
        answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"]
            .as_array_mut()
            .unwrap()
            .truncate(count);
        let home = home_with_cache("status-no-boot-disk");
        let saved = boot_snapshot("swimcoach", ID);
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![ok(answer.clone()), ok(json!({"Snapshots":[saved]}))],
        );
        rig.run(&request(Command::Status)).unwrap();
        assert_eq!(
            rig.say.lines(),
            [
                "Hostname  architect".to_string(),
                format!("Instance  {ID}"),
                "State     stopped".to_string(),
                "Type      m9g.xlarge".to_string(),
                saved_line(),
                "SSM       -".to_string(),
            ]
        );
        assert_eq!(
            rig.aws.calls(),
            [
                format!("ec2 describe-instances --instance-ids {ID}"),
                BOOT_READ.to_string()
            ]
        );
        for fault in [
            "absent",
            "machine",
            "launch",
            "pending",
            "size",
            "duplicate",
            "truncated",
        ] {
            let mut row = saved.clone();
            match fault {
                "machine" => row["Tags"][1]["Value"] = json!(OTHER_ID),
                "launch" => row["Tags"][2]["Value"] = json!("2019-12-31T00:00:00Z"),
                "pending" => row["State"] = json!("pending"),
                "size" => row["FullSnapshotSizeInBytes"] = Value::Null,
                _ => (),
            }
            let snapshots = match fault {
                "absent" => json!({"Snapshots":[]}),
                "duplicate" => {
                    let mut extra = row.clone();
                    extra["SnapshotId"] = json!(format!("snap-{}", "a".repeat(17)));
                    json!({"Snapshots":[row,extra]})
                }
                "truncated" => json!({"Snapshots":[row],"NextToken":"more"}),
                _ => json!({"Snapshots":[row]}),
            };
            let rig = Rig::new(&home, false, false, vec![ok(answer.clone()), ok(snapshots)]);
            assert!(rig.run(&request(Command::Status)).is_err(), "{fault}");
            assert!(rig.reach.calls().is_empty());
        }
    }
}

#[test]
fn a_stopped_host_with_an_uncertain_root_still_fails_status() {
    let root = json!({"DeviceName":"/dev/sda1", "Ebs":{"VolumeId":VOLUME}});
    for (member, value) in [
        ("RootDeviceName", json!(null)),
        ("RootDeviceName", json!("  ")),
        ("BlockDeviceMappings", json!(null)),
        ("BlockDeviceMappings", json!({})),
        ("BlockDeviceMappings", json!([{}])),
        ("BlockDeviceMappings", json!([{"DeviceName":"/dev/sda1"}])),
        ("BlockDeviceMappings", json!([root, root])),
    ] {
        let mut answer = instance("stopped");
        answer["Reservations"][0]["Instances"][0][member] = value;
        let home = home_with_cache("status-uncertain-root");
        let rig = Rig::new(&home, false, false, vec![ok(answer)]);
        let failure = rig.run(&request(Command::Status)).unwrap_err();
        assert!(failure.message.contains(member));
        assert_eq!(failure.caller, CallerFailure::CouldNotReach);
        assert!(rig.say.lines().is_empty());
        assert_eq!(rig.aws.calls().len(), 1);
    }
}

#[test]
fn up_of_a_host_with_no_boot_disk_leaves_no_start_line() {
    for state in ["stopping", "stopped"] {
        let mut answer = instance(state);
        answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"] = json!([]);
        let home = home_with_cache("up-no-boot-disk");
        let rig = Rig::new(&home, false, false, vec![ok(answer)]);
        let failure = rig.run(&request(Command::Up)).unwrap_err();
        assert_eq!(
            failure.message,
            "agentspace: The boot disk of 'swimcoach' is put away, so its machine was not started. A lease brings it back."
        );
        assert!(start_lines(&rig.ctx.home).is_empty());
        assert!(rig.say.lines().is_empty());
        assert!(rig.reach.calls().is_empty());
        assert_eq!(rig.aws.calls().len(), 1);
    }
}

#[test]
fn status_of_a_pending_running_or_stopping_host_with_no_root_volume_still_fails() {
    for state in ["pending", "running", "stopping"] {
        for (form, answer) in without_root_volume(state) {
            let home = home_with_cache("status-no-root-volume");
            let rig = Rig::new(&home, false, false, vec![ok(answer)]);
            let failure = rig.run(&request(Command::Status)).unwrap_err();
            assert_eq!(
                failure.message,
                "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId.",
                "{state}, {form}"
            );
            assert!(rig.say.lines().is_empty(), "{state}, {form}");
        }
    }
}

#[test]
fn status_of_an_instance_going_away_with_no_root_device_name_still_fails() {
    for state in ["shutting-down", "terminated"] {
        let mut answer = instance(state);
        let members = answer["Reservations"][0]["Instances"][0]
            .as_object_mut()
            .unwrap();
        members.remove("RootDeviceName");
        members.remove("BlockDeviceMappings");
        let home = home_with_cache("status-going-away-no-root-device");
        let rig = Rig::new(&home, false, false, vec![ok(answer)]);
        let result = rig.run(&request(Command::Status));
        assert!(result.is_err(), "{state}: {result:?}");
        let failure = result.unwrap_err();
        assert_eq!(
            failure.message,
            "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].RootDeviceName.",
            "{state}"
        );
        assert_eq!(failure.caller, CallerFailure::CouldNotReach, "{state}");
        assert!(rig.say.lines().is_empty(), "{state}");
        assert_eq!(
            rig.aws.calls(),
            vec![format!("ec2 describe-instances --instance-ids {ID}")],
            "{state}: only describe-instances"
        );
    }
}

// ---- grow ----

/// Both Linux platforms' online grow in its remote command form, as ssh is given it: the literal of
/// the operator's `GROW_REMOTE_COMMAND`, unchanged, which E0.12-T03-S02 deleted when `grow` took
/// every platform's remote step from its seam. Each test below that compares with it runs `grow`
/// over the real seam (`agentspace_platforms::for_platform`), so it shows the seam's row is today's
/// text, byte for byte.
const LINUX_GROW_REMOTE_COMMAND: &str = "sudo -n sh -c 'dev=$(findmnt -n -o SOURCE /); \
disk=/dev/$(lsblk -n -o PKNAME $dev); part=$(cat /sys/class/block/${dev##*/}/partition); \
growpart $disk $part; resize2fs $dev && df -h /'";

#[test]
fn grow_of_an_instance_going_away_with_no_root_volume_still_fails() {
    let mut answer = instance("terminated");
    answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"] = json!([]);
    let home = home_with_cache("grow-going-away");
    let rig = Rig::new(&home, false, false, vec![ok(answer)]);
    let failure = rig.run(&request(Command::Grow)).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId."
    );
}

#[test]
fn grow_of_a_running_host_changes_the_volume_waits_and_grows_the_filesystem_over_its_alias() {
    let home = home_with_cache("grow-running");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&request(Command::Grow)).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("ec2 describe-instances --instance-ids {ID}"),
            "cloudformation describe-stacks --stack-name agentspace-host-swimcoach".to_string(),
            format!("ec2 describe-volumes --volume-ids {VOLUME}"),
            format!("ec2 modify-volume --volume-id {VOLUME} --size 10"),
        ]
    );
    assert_eq!(
        rig.say.lines(),
        vec![
            format!(
                "Growing {VOLUME} from 8 to 10 GiB (AWS allows four changes of a volume in 24 hours, each once the one before has completed)..."
            ),
            "Growing the filesystem online...".to_string(),
        ]
    );
    assert_eq!(*rig.clock.slept.borrow(), vec![Duration::from_secs(10)]);
    let calls = rig.remote.calls.borrow();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].0,
        vec!["-o", "ClearAllForwardings=yes", "agentspace-host.swimcoach"]
    );
    assert_eq!(calls[0].1.as_deref(), Some(LINUX_GROW_REMOTE_COMMAND));
    assert_eq!(rig.reach.calls(), vec!["access swimcoach"]);
}

#[test]
fn grow_reads_the_modify_answer_no_further_than_its_exit_code() {
    // Operator.md, What is read from each answer: `ec2 modify-volume` is `Checked`, never
    // parsed, so an answer that is not JSON cannot fail the command.
    let home = home_with_cache("grow-checked");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(Value::Null),
        ],
    );
    rig.run(&request(Command::Grow)).unwrap();
    assert_eq!(
        rig.aws.outputs(),
        vec![Output::Json, Output::Json, Output::Json, Output::Checked]
    );
}

/// D234 P5: AWS's refusal of a change while it is still making the last one says so, in words of its own,
/// and nothing after it is done; every other refusal is AWS's own text.
#[test]
fn grow_says_when_aws_is_still_making_the_volumes_last_change() {
    let changing = "An error occurred (IncorrectModificationState) when calling the ModifyVolume operation: Made-up words of AWS's.";
    let used_up = "An error occurred (VolumeModificationRateExceeded) when calling the ModifyVolume operation: Made-up words of AWS's.";
    for (text, message) in [
        (
            changing,
            format!(
                "agentspace: AWS is still making its last change of {VOLUME}, which can take hours, so nothing was grown; run the same command again once it is done."
            ),
        ),
        (used_up, format!("agentspace: {used_up}")),
    ] {
        let home = home_with_cache("grow-changing");
        let refused = Err(AwsError::Failed(text.to_string()));
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![
                ok(instance("running")),
                ok(stack("CREATE_COMPLETE")),
                ok(volume(8)),
                refused,
            ],
        );
        let failure = rig.run(&request(Command::Grow)).unwrap_err();
        assert_eq!(failure.message, message);
        assert_eq!(rig.aws.calls().len(), 4);
        assert!(rig.remote.calls.borrow().is_empty());
        assert!(rig.reach.calls().is_empty());
    }
}

#[test]
fn grow_adds_the_given_gib_to_the_size() {
    let home = home_with_cache("grow-gib");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(20)),
            ok(json!({})),
        ],
    );
    let mut req = request(Command::Grow);
    req.gib = 7;
    rig.run(&req).unwrap();
    assert_eq!(
        rig.aws.calls()[3],
        format!("ec2 modify-volume --volume-id {VOLUME} --size 27")
    );
}

#[test]
fn grow_passes_a_size_that_is_not_larger_to_aws_to_refuse() {
    let home = home_with_cache("grow-zero");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            Err(AwsError::Failed("Not larger.".to_string())),
        ],
    );
    let mut req = request(Command::Grow);
    req.gib = 0;
    let failure = rig.run(&req).unwrap_err();
    assert_eq!(
        rig.aws.calls()[3],
        format!("ec2 modify-volume --volume-id {VOLUME} --size 8")
    );
    assert_eq!(failure.message, "agentspace: Not larger.");
    assert!(rig.remote.calls.borrow().is_empty());
}

#[test]
fn grow_of_a_stopped_box_starts_no_ssh_and_says_it_grows_at_boot() {
    let home = home_with_cache("grow-stopped");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&request(Command::Grow)).unwrap();
    assert_eq!(
        rig.say.lines()[1],
        "The filesystem grows on its own at next boot."
    );
    assert!(rig.remote.calls.borrow().is_empty());
    assert!(rig.clock.slept.borrow().is_empty());
    assert!(
        rig.aws
            .calls()
            .iter()
            .all(|c| !c.starts_with("ec2 start-instances"))
    );
}

/// D183 R2: every call `status`, `grow`, `down` and `up` make about a host names the host's own
/// region, its record's, and a record with none acts in us-east-2.
#[test]
fn every_call_about_a_host_names_its_records_region() {
    for (region, want) in [(Some("eu-west-3"), "eu-west-3"), (None, "us-east-2")] {
        let run = |name: &str, command: Command, answers: Vec<Result<Value, AwsError>>| {
            let mut hosts = swimcoach_hosts();
            hosts.hosts[0].instance_id = Some(ID.to_string());
            hosts.hosts[0].region = region.map(str::to_string);
            let home = home_with_registry(name, &hosts);
            let rig = Rig::new(&home, false, false, answers);
            rig.run(&request(command)).unwrap();
            rig.aws.regions()
        };
        let status = run(
            "region-status",
            Command::Status,
            vec![ok(instance("running")), ok(volume(8)), ok(ping("Online"))],
        );
        let grow = run(
            "region-grow",
            Command::Grow,
            vec![
                ok(instance("stopped")),
                ok(stack("CREATE_COMPLETE")),
                ok(volume(8)),
                ok(json!({})),
            ],
        );
        let down = run("region-down", Command::Down, vec![ok(json!({}))]);
        let up = run(
            "region-up",
            Command::Up,
            vec![
                ok(instance("stopped")),
                ok(json!({})),
                ok(ping("Online")),
                ok(json!({"Command": {"CommandId": "command-1"}})),
                ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
            ],
        );
        for (command, regions, calls) in [
            ("status", status, 3),
            ("grow", grow, 4),
            ("down", down, 1),
            ("up", up, 5),
        ] {
            assert_eq!(regions.len(), calls, "{command}");
            assert!(regions.iter().all(|r| r == want), "{command}: {regions:?}");
        }
    }
}

#[test]
fn a_failed_online_grow_fails_grow_and_says_the_volume_stands() {
    for exit in [1, 255] {
        let home = home_with_cache("grow-ssh-fails");
        let rig = Rig::with_exit(
            &home,
            false,
            false,
            vec![
                ok(instance("running")),
                ok(stack("CREATE_COMPLETE")),
                ok(volume(8)),
                ok(json!({})),
            ],
            exit,
        );
        let failure = rig.run(&request(Command::Grow)).unwrap_err();
        assert_eq!(
            failure.message,
            "agentspace: Growing the filesystem online failed; the volume is already 10 GiB, and the filesystem grows on its own at next boot."
        );
    }
}

#[test]
fn quiet_grow_prints_nothing_but_still_waits() {
    let home = home_with_cache("grow-quiet");
    let rig = Rig::new(
        &home,
        true,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&request(Command::Grow)).unwrap();
    assert!(rig.say.lines().is_empty());
    assert_eq!(rig.clock.slept.borrow().len(), 1);
    assert_eq!(rig.remote.calls.borrow().len(), 1);
}

#[test]
fn grow_does_not_read_the_instance_type() {
    let home = home_with_cache("grow-no-type");
    let mut answer = instance("stopped");
    answer["Reservations"][0]["Instances"][0]
        .as_object_mut()
        .unwrap()
        .remove("InstanceType");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(answer),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&request(Command::Grow)).unwrap();
}

/// D252 A8: `grow` changes nothing while the host's stack changes or its machine starts, or when nobody can
/// tell, and any other host is grown as before.
#[test]
fn grow_changes_nothing_while_the_stack_changes_or_the_machine_starts() {
    let changing = |status: &str| {
        format!(
            "agentspace: The stack of host 'swimcoach' is changing ({status}), so no disk was changed; run the same command again once it has finished."
        )
    };
    let starting = "agentspace: Host 'swimcoach' is starting, so no disk was changed; run the same command again once it runs.";
    let failed = |text: &str| Err(AwsError::Failed(text.to_string()));
    for (state, answer, message) in [
        (
            "running",
            ok(stack("UPDATE_IN_PROGRESS")),
            changing("UPDATE_IN_PROGRESS"),
        ),
        (
            "stopped",
            ok(stack("UPDATE_ROLLBACK_IN_PROGRESS")),
            changing("UPDATE_ROLLBACK_IN_PROGRESS"),
        ),
        (
            "pending",
            ok(stack("CREATE_COMPLETE")),
            starting.to_string(),
        ),
        (
            "running",
            failed("Rate exceeded"),
            "agentspace: Rate exceeded".to_string(),
        ),
    ] {
        let home = home_with_cache("grow-gate");
        // A change, were one made, would find its answers.
        let answers = vec![ok(instance(state)), answer, ok(volume(8)), ok(json!({}))];
        let rig = Rig::new(&home, false, false, answers);
        let failure = rig.run(&request(Command::Grow)).unwrap_err();
        assert_eq!(failure.message, message, "{state}");
        assert_eq!(
            rig.aws.calls(),
            vec![
                format!("ec2 describe-instances --instance-ids {ID}"),
                "cloudformation describe-stacks --stack-name agentspace-host-swimcoach".to_string(),
            ],
            "{state}"
        );
        assert!(rig.say.lines().is_empty() && rig.remote.calls.borrow().is_empty());
        assert!(rig.reach.calls().is_empty(), "Nothing is signed");
        assert!(swimcoach_lock_is_free(&rig));
    }
    let gone = failed(
        "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist",
    );
    for (state, answer) in [
        ("running", ok(stack("UPDATE_ROLLBACK_FAILED"))),
        ("stopping", ok(stack("UPDATE_COMPLETE"))),
        ("running", gone),
    ] {
        let home = home_with_cache("grow-gate-open");
        let answers = vec![ok(instance(state)), answer, ok(volume(8)), ok(json!({}))];
        let rig = Rig::new(&home, false, false, answers);
        rig.run(&request(Command::Grow)).unwrap();
        assert_eq!(rig.aws.calls().len(), 4, "{state}");
    }
}

/// D252 A8: no run, deploy or `disk` works on the host beside a `grow`, from before its first read of AWS
/// to the end of its step on the host.
#[test]
fn grow_holds_the_hosts_provision_lock_to_its_end_and_is_refused_while_another_has_it() {
    let home = home_with_cache("grow-lock");
    let rig = Rig::new(&home, false, false, vec![]);
    let held = hold_swimcoach_lock(&rig);
    let failure = rig.run(&request(Command::Grow)).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: A provisioning run or deploy for 'swimcoach' is already running; no disk was changed."
    );
    assert!(rig.aws.calls().is_empty() && rig.reach.calls().is_empty());
    drop(held);

    /// The AWS CLI and ssh, each call of which shows that the lock is held.
    struct Held<'a>(&'a Rig);
    impl Aws for Held<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            assert!(!swimcoach_lock_is_free(self.0), "{}", call.operation);
            self.0.aws.call(call)
        }
    }
    impl Remote for Held<'_> {
        fn ssh(&self, options: &[&str], command: Option<&str>) -> Result<i32, Failure> {
            assert!(!swimcoach_lock_is_free(self.0), "ssh");
            self.0.remote.ssh(options, command)
        }
        fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
            panic!("No scp was expected");
        }
    }
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    let held = Held(&rig);
    let parts = Parts {
        ctx: &rig.ctx,
        ca_env: &rig.ca_env,
        say: &rig.say,
        report: &rig.say,
        aws: &held,
        remote: &held,
        clock: &rig.clock,
        reach: &rig.reach,
    };
    done(dispatch(&request(Command::Grow), &parts)).unwrap();
    assert_eq!(rig.aws.calls().len(), 4);
    assert_eq!(rig.remote.calls.borrow().len(), 1);
    assert!(swimcoach_lock_is_free(&rig), "It is let go at the end");
}

// ---- ca, sync, deploy ----

#[test]
fn ca_sync_and_deploy_go_to_their_libraries_and_their_failures_pass_through() {
    for (command, called) in [
        (Command::Ca, "ca"),
        // The stand-in's own default names the key, swimcoach's host's as every host's (D128).
        (Command::Sync, "sync host:swimcoach"),
        (Command::Deploy, "deploy host:swimcoach -"),
        (Command::Bootstrap, "bootstrap host:swimcoach"),
    ] {
        let home = TempHome::new("reach");
        let mut rig = Rig::new(&home, false, false, vec![]);
        rig.run(&request(command)).unwrap();
        assert_eq!(rig.reach.calls(), vec![called.to_string()]);
        assert!(rig.aws.calls().is_empty());
        rig.reach = FakeReach::default()
            .failing(called.split(' ').next().unwrap(), "agentspace: It failed.");
        let failure = rig.run(&request(command)).unwrap_err();
        assert_eq!(failure.message, "agentspace: It failed.");
    }
}

// ---- -Host ----

const HOST_STACK: &str = "agentspace-host-agentspace";
const HOST_ALIAS: &str = "agentspace-host.agentspace";

#[test]
fn a_project_with_no_record_fails_every_command_but_ca_and_provision_before_anything_starts() {
    for command in [
        Command::Up,
        Command::Down,
        Command::Status,
        Command::Grow,
        Command::Sync,
        Command::Deploy,
        Command::Bootstrap,
    ] {
        let home = home_with_cache("no-record");
        let rig = Rig::new(&home, false, false, vec![]);
        let failure = rig.run(&host_request(command, "nobody")).unwrap_err();
        assert_eq!(
            failure.message,
            "agentspace: Project 'nobody' has no host; provision -Host nobody makes one.",
            "{command:?}"
        );
        assert!(rig.aws.calls().is_empty(), "{command:?}");
        assert!(rig.reach.calls().is_empty(), "{command:?}");
        assert!(rig.remote.calls.borrow().is_empty(), "{command:?}");
    }
}

#[test]
fn up_of_another_host_uses_its_stack_its_record_its_alias_and_its_stamp() {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Creating, None));
    let home = home_with_registry("up-host", &hosts);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(
                json!({"Stacks": [{"Outputs": [{"OutputKey": "InstanceId", "OutputValue": OTHER_ID}]}]}),
            ),
            ok(instance("running")),
            ok(instance("running")),
        ],
    );
    rig.run(&host_request(Command::Up, "agentspace")).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("cloudformation describe-stacks --stack-name {HOST_STACK}"),
            format!("ec2 describe-instances --instance-ids {OTHER_ID}"),
            format!("ec2 describe-instances --instance-ids {OTHER_ID}"),
        ]
    );
    // The key, certificate and alias come before the push, and the push names the host's alias and
    // its own stamp.
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access agentspace".to_string(),
            format!("push {OTHER_ID} {HOST_ALIAS} agentspace"),
        ]
    );
    // The ID is written into that record alone, and nothing else in it changes.
    let read = agentspace_hosts::read(&rig.ctx.home).unwrap();
    assert_eq!(read.hosts[0].instance_id.as_deref(), Some(ID));
    assert_eq!(read.hosts[1].instance_id.as_deref(), Some(OTHER_ID));
    assert_eq!(read.hosts[1].state, HostState::Creating);
}

#[test]
fn up_of_another_host_pushes_over_the_alias_given_and_a_nested_up_signs_and_pushes_nothing() {
    let home = home_with_two_hosts("up-host-alias", HostState::Ready);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    let mut req = host_request(Command::Up, "agentspace");
    req.alias = Some("mine".to_string());
    rig.run(&req).unwrap();
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access agentspace".to_string(),
            format!("push {OTHER_ID} mine agentspace")
        ]
    );

    let home = home_with_two_hosts("up-host-nested", HostState::Ready);
    let rig = Rig::new(
        &home,
        false,
        true,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.run(&host_request(Command::Up, "agentspace")).unwrap();
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn a_failure_to_sign_in_for_up_is_a_push_failure_that_names_its_cause_and_exits_0() {
    let home = home_with_two_hosts("up-host-no-ca", HostState::Ready);
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.reach =
        FakeReach::default().failing("access", "agentspace: The CA does not exist; run ca.");
    rig.run(&host_request(Command::Up, "agentspace")).unwrap();
    assert_eq!(
        rig.say.lines(),
        vec![
            format!("Ready: {OTHER_ID}"),
            "agentspace: Could not send the localswim token, because The CA does not exist; run ca; the board will not work on the host this session."
                .to_string(),
        ]
    );
    assert_eq!(rig.reach.calls(), vec!["access agentspace".to_string()]);
}

/// The bare alias as an ssh host, built in pieces so that no source line holds it whole (D144 C1;
/// the bare-alias check of the scripts folder, check 2).
fn bare_ssh_host() -> String {
    format!("ssh {} ", "agentspace")
}

/// `up`'s deadline names the host's own operator alias, which the shared step is given (D144 C1),
/// and never the bare `agentspace`.
#[test]
fn the_deadline_message_names_each_hosts_own_alias() {
    let swimcoach_failure = {
        let home = home_with_cache("deadline-swimcoach");
        let mut answers = vec![ok(instance("pending"))];
        answers.extend((0..300).map(|_| ok(json!({"InstanceInformationList": []}))));
        let rig = Rig::new(&home, false, false, answers);
        rig.run(&request(Command::Up)).unwrap_err()
    };
    assert_eq!(
        swimcoach_failure.message,
        format!(
            "agentspace: {ID} was not ready within 15 minutes; check: ssh agentspace-host.swimcoach journalctl -u agentspace-patch"
        )
    );
    assert!(!swimcoach_failure.message.contains(&bare_ssh_host()));
    let home = home_with_two_hosts("deadline-host", HostState::Ready);
    let mut answers = vec![ok(instance("pending"))];
    answers.extend((0..300).map(|_| ok(json!({"InstanceInformationList": []}))));
    let rig = Rig::new(&home, false, false, answers);
    let failure = rig
        .run(&host_request(Command::Up, "agentspace"))
        .unwrap_err();
    assert_eq!(
        failure.message,
        format!(
            "agentspace: {OTHER_ID} was not ready within 15 minutes; check: ssh {HOST_ALIAS} journalctl -u agentspace-patch"
        )
    );
    assert!(!failure.message.contains(&bare_ssh_host()));
    assert!(rig.reach.calls().is_empty());
}

/// `-Alias` is the push's alone: `up` given one still names the host's own operator alias at the
/// deadline, never the alias the push would connect with (D128, D144 C1).
#[test]
fn the_deadline_message_names_the_hosts_own_alias_whatever_alias_up_is_given() {
    let home = home_with_cache("deadline-given-alias");
    let mut answers = vec![ok(instance("pending"))];
    answers.extend((0..300).map(|_| ok(json!({"InstanceInformationList": []}))));
    let rig = Rig::new(&home, false, false, answers);
    let mut req = request(Command::Up);
    req.alias = Some("lease-a.b_c".to_string());
    let failure = rig.run(&req).unwrap_err();
    assert_eq!(
        failure.message,
        format!(
            "agentspace: {ID} was not ready within 15 minutes; check: ssh agentspace-host.swimcoach journalctl -u agentspace-patch"
        )
    );
    assert!(!failure.message.contains("lease-a.b_c"));
    assert!(!failure.message.contains(&bare_ssh_host()));
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn down_of_another_host_stops_its_instance_and_then_signs() {
    let home = home_with_two_hosts("down-host", HostState::Ready);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&host_request(Command::Down, "agentspace")).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {OTHER_ID}")]
    );
    assert_eq!(rig.say.lines(), vec![format!("Stopping {OTHER_ID}.")]);
    assert_eq!(rig.reach.calls(), vec!["access agentspace".to_string()]);
}

#[test]
fn a_failed_sign_in_after_down_fails_it_and_the_stop_stands_and_swimcoachs_down_signs_too() {
    let home = home_with_two_hosts("down-host-no-ca", HostState::Ready);
    let mut rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.reach =
        FakeReach::default().failing("access", "agentspace: The CA does not exist; run ca.");
    let failure = rig
        .run(&host_request(Command::Down, "agentspace"))
        .unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The CA does not exist; run ca."
    );
    assert_eq!(rig.say.lines(), vec![format!("Stopping {OTHER_ID}.")]);

    // swimcoach's host is a host like any other (D128): its down signs after the stop.
    let home = home_with_two_hosts("down-swimcoach", HostState::Ready);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&host_request(Command::Down, "swimcoach")).unwrap();
    assert_eq!(rig.reach.calls(), vec!["access swimcoach".to_string()]);
}

#[test]
fn status_of_another_host_reports_it_and_then_signs_and_a_failure_there_follows_the_report() {
    let home = home_with_two_hosts("status-host", HostState::Ready);
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("stopped")), ok(volume(8))],
    );
    rig.reach =
        FakeReach::default().failing("access", "agentspace: The CA does not exist; run ca.");
    let failure = rig
        .run(&host_request(Command::Status, "agentspace"))
        .unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The CA does not exist; run ca."
    );
    assert_eq!(
        rig.say.lines(),
        vec![
            "Hostname  architect".to_string(),
            format!("Instance  {OTHER_ID}"),
            "State     stopped".to_string(),
            "Type      m9g.xlarge".to_string(),
            format!("Disk      8 GiB gp3 ({VOLUME})"),
            "SSM       -".to_string(),
        ]
    );
    assert_eq!(
        rig.aws.calls()[0],
        format!("ec2 describe-instances --instance-ids {OTHER_ID}")
    );
}

#[test]
fn grow_of_another_host_signs_before_its_ssh_and_names_the_hosts_alias() {
    let home = home_with_two_hosts("grow-host", HostState::Ready);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&host_request(Command::Grow, "agentspace")).unwrap();
    assert_eq!(rig.reach.calls(), vec!["access agentspace".to_string()]);
    let calls = rig.remote.calls.borrow();
    assert_eq!(
        calls[0].0,
        vec!["-o", "ClearAllForwardings=yes", HOST_ALIAS]
    );
    assert_eq!(calls[0].1.as_deref(), Some(LINUX_GROW_REMOTE_COMMAND));
}

#[test]
fn grow_of_a_host_that_is_not_running_still_signs_and_a_failure_leaves_the_volume_changed() {
    let home = home_with_two_hosts("grow-host-stopped", HostState::Ready);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&host_request(Command::Grow, "agentspace")).unwrap();
    assert_eq!(rig.reach.calls(), vec!["access agentspace".to_string()]);
    assert!(rig.remote.calls.borrow().is_empty());

    let home = home_with_two_hosts("grow-host-no-ca", HostState::Ready);
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.reach =
        FakeReach::default().failing("access", "agentspace: The CA does not exist; run ca.");
    let failure = rig
        .run(&host_request(Command::Grow, "agentspace"))
        .unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The CA does not exist; run ca."
    );
    assert!(rig.aws.calls()[3].starts_with("ec2 modify-volume"));
    assert!(rig.remote.calls.borrow().is_empty());
}

#[test]
fn sync_deploy_bootstrap_and_provision_name_their_host() {
    let home = home_with_two_hosts("targets", HostState::Ready);
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&host_request(Command::Sync, "agentspace")).unwrap();
    rig.run(&host_request(Command::Sync, "swimcoach")).unwrap();
    rig.run(&host_request(Command::Bootstrap, "agentspace"))
        .unwrap();
    rig.run(&host_request(Command::Deploy, "agentspace"))
        .unwrap();
    let mut with_type = host_request(Command::Deploy, "agentspace");
    with_type.instance_type = Some("m9g.2xlarge".to_string());
    rig.run(&with_type).unwrap();
    rig.run(&host_request(Command::Provision, "agentspace"))
        .unwrap();
    assert_eq!(
        rig.reach.calls(),
        vec![
            "sync host:agentspace",
            "sync host:swimcoach",
            "bootstrap host:agentspace",
            "deploy host:agentspace -",
            "deploy host:agentspace m9g.2xlarge",
            "provision agentspace",
        ]
    );
    assert!(rig.aws.calls().is_empty());
}

// ---- -All ----

fn three_hosts(name: &str) -> TempHome {
    three_hosts_with_swimcoach_in(name, None)
}

/// [`three_hosts`], with swimcoach's record in `region`.
fn three_hosts_with_swimcoach_in(name: &str, region: Option<&str>) -> TempHome {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].region = region.map(str::to_string);
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    hosts
        .hosts
        .push(record("newproject", HostState::Creating, None));
    home_with_registry(name, &hosts)
}

#[test]
fn status_all_reports_every_host_in_the_files_order_and_signs_nothing() {
    let home = three_hosts("status-all");
    let rig = Rig::new(
        &home,
        true,
        false,
        region_answers(vec![
            of_host(ID, instance("stopped")),
            of_host(OTHER_ID, instance("stopped")),
        ]),
    );
    rig.run(&all_request(Command::Status)).unwrap();
    let lines = rig.say.lines();
    assert_eq!(
        lines[0],
        "Host      swimcoach (agentspace-host-swimcoach), ready"
    );
    assert_eq!(lines[1], "Hostname  architect");
    assert_eq!(lines[2], format!("Instance  {ID}"));
    assert_eq!(
        lines[7],
        format!("Host      agentspace ({HOST_STACK}), ready")
    );
    assert_eq!(lines[8], "Hostname  architect");
    assert_eq!(lines[9], format!("Instance  {OTHER_ID}"));
    assert_eq!(
        lines[14..17],
        [
            "Host      newproject (agentspace-host-newproject), creating",
            "Hostname  architect",
            "Instance  none recorded"
        ]
    );
    // The home holds no lease state file: no host gets a `Leases` line, and the report says so
    // once, after the last host, whatever `-Quiet` says (operator.md, status -All).
    let leases_file = home.ctx().home.join(".agentspace").join("leases.json");
    assert_eq!(
        lines[17..],
        [format!(
            "agentspace: The lease state file {} cannot be read: the file does not exist.",
            leases_file.display()
        )]
    );
    assert!(rig.reach.calls().is_empty(), "status -All signs nothing");
    assert_eq!(
        rig.aws.calls(),
        [
            format!("ec2 describe-instances --filters Name=instance-id,Values={ID},{OTHER_ID}"),
            format!("ec2 describe-volumes --filters Name=volume-id,Values={VOLUME},{VOLUME}"),
        ],
        "No call for the skipped host"
    );
}

#[test]
fn status_all_goes_on_past_a_failed_host_and_counts_it() {
    // swimcoach's host is in a region of its own, whose failed call costs it alone.
    let home = three_hosts_with_swimcoach_in("status-all-fails", Some(OTHER_REGION));
    let mut answers = vec![Err(AwsError::Failed("No such instance.".to_string()))];
    answers.extend(region_answers(vec![of_host(OTHER_ID, instance("running"))]));
    let rig = Rig::new(&home, false, false, answers);
    let failure = rig.run(&all_request(Command::Status)).unwrap_err();
    assert_eq!(failure.message, "agentspace: 1 of 3 hosts failed.");
    let lines = rig.say.lines();
    assert_eq!(
        lines[0],
        "Host      swimcoach (agentspace-host-swimcoach), ready"
    );
    assert_eq!(lines[1], "Hostname  architect");
    assert_eq!(lines[2], "agentspace: No such instance.");
    assert_eq!(
        lines[3],
        format!("Host      agentspace ({HOST_STACK}), ready")
    );
    assert_eq!(lines[4], "Hostname  architect");
    assert_eq!(lines[5], format!("Instance  {OTHER_ID}"));
}

#[test]
fn a_sign_in_failure_ends_an_all_command_at_once() {
    let home = three_hosts("status-all-sign-in");
    let rig = Rig::new(&home, false, false, vec![Err(AwsError::SignIn)]);
    let failure = rig.run(&all_request(Command::Status)).unwrap_err();
    assert_eq!(failure.message, agentspace_operator_api::SIGN_IN_MESSAGE);
    assert_eq!(
        rig.say.lines(),
        vec![
            "Host      swimcoach (agentspace-host-swimcoach), ready",
            "Hostname  architect"
        ]
    );
    assert_eq!(rig.aws.calls().len(), 1);
}

#[test]
fn down_all_stops_each_host_that_has_an_instance_and_skips_the_rest_and_signs_nothing() {
    let home = three_hosts("down-all");
    let rig = Rig::new(&home, false, false, vec![ok(json!({})), ok(json!({}))]);
    rig.run(&all_request(Command::Down)).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("ec2 stop-instances --instance-ids {ID}"),
            format!("ec2 stop-instances --instance-ids {OTHER_ID}"),
        ]
    );
    assert_eq!(
        rig.say.lines(),
        vec![
            "Host      swimcoach (agentspace-host-swimcoach), ready".to_string(),
            format!("Stopping {ID}."),
            format!("Host      agentspace ({HOST_STACK}), ready"),
            format!("Stopping {OTHER_ID}."),
            "Host      newproject (agentspace-host-newproject), creating".to_string(),
            "Skipping: no instance is recorded for this host.".to_string(),
        ]
    );
    assert!(rig.reach.calls().is_empty(), "down -All signs nothing");
}

#[test]
fn quiet_down_all_still_prints_the_host_lines() {
    let home = three_hosts("down-all-quiet");
    let rig = Rig::new(&home, true, false, vec![ok(json!({})), ok(json!({}))]);
    rig.run(&all_request(Command::Down)).unwrap();
    assert_eq!(rig.say.lines().len(), 3);
}

#[test]
fn sync_all_is_agentspace_syncs_once_and_the_operator_prints_and_loops_over_nothing() {
    // `sync -All`'s hosts, `Host` lines, skips and count are agentspace-sync's `sync_all`
    // (architect, 2026-11-21, for v0.07-T03): the operator calls it once and adds nothing.
    let home = three_hosts("sync-all");
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&all_request(Command::Sync)).unwrap();
    assert_eq!(rig.reach.calls(), vec!["sync-all"]);
    assert!(rig.say.lines().is_empty(), "{:?}", rig.say.lines());
    assert!(rig.aws.calls().is_empty());
}

#[test]
fn sync_all_fails_with_agentspace_syncs_own_failure_and_nothing_added() {
    let home = three_hosts("sync-all-fails");
    let mut rig = Rig::new(&home, false, false, vec![]);
    rig.reach = FakeReach::default().failing("sync-all", "agentspace: 2 of 3 hosts failed.");
    let failure = rig.run(&all_request(Command::Sync)).unwrap_err();
    assert_eq!(failure.message, "agentspace: 2 of 3 hosts failed.");
    assert_eq!(rig.reach.calls(), vec!["sync-all"]);
    assert!(rig.say.lines().is_empty(), "{:?}", rig.say.lines());
}

#[test]
fn sync_all_is_dispatched_before_the_operator_reads_the_registry() {
    // agentspace-sync reads the registry itself, so an invalid one is its failure to give.
    let home = TempHome::new("sync-all-invalid-registry");
    let registry = agentspace_hosts::hosts_path(&home.ctx().home);
    std::fs::create_dir_all(registry.parent().unwrap()).unwrap();
    std::fs::write(&registry, b"not json").unwrap();
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&all_request(Command::Sync)).unwrap();
    assert_eq!(rig.reach.calls(), vec!["sync-all"]);
}

// ---- status -All's lease lines, in process, in a zone the test chooses ----
//
// `Reach::clock_time` is the seam for the stop time's text (operator.md, status -All: the time is in
// the laptop's local time, read from the system when the line is printed). A test's `Reach` gives
// the text in any zone it likes, made by `agentspace_zone::clock_time_at` (the one formatter, which
// rounds up to the next whole minute), so the cases below fix the zone, and read the real clock
// only for the times they set relative to it. The cases that read the real system's zone are in
// `tests/status_leases.rs`.

/// A [`Reach`] that is a [`FakeReach`], but for the stop time's text in the zone it is given.
struct Zoned {
    inner: FakeReach,
    offset: fn(i64) -> i32,
}

impl Reach for Zoned {
    fn local_offset(&self, unix: i64) -> Option<i32> {
        Some((self.offset)(unix))
    }
    fn clock_time(&self, unix: i64) -> String {
        agentspace_zone::clock_time_at(unix, (self.offset)(unix))
    }
    fn push(&self, ctx: &Context, say: &dyn Say, id: &str, alias: &str, host: &str) {
        self.inner.push(ctx, say, id, alias, host);
    }
    fn ca(&self, ctx: &Context, env: &CaEnv, say: &dyn Say) -> Result<(), Failure> {
        self.inner.ca(ctx, env, say)
    }
    fn access(&self, ctx: &Context, env: &CaEnv, project: &str) -> Result<(), Failure> {
        self.inner.access(ctx, env, project)
    }
    fn sync(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.inner.sync(ctx, env, project, say, aws, remote)
    }
    fn sync_all(
        &self,
        ctx: &Context,
        env: &CaEnv,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.inner.sync_all(ctx, env, say, aws, remote)
    }
    fn deploy(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        instance_type: Option<&str>,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.inner
            .deploy(ctx, env, project, instance_type, say, aws, remote)
    }
    fn bootstrap(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.inner.bootstrap(ctx, env, project, say, aws, remote)
    }
    fn provision(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        self.inner.provision(ctx, env, project, say, aws, remote)
    }
}

fn zoned(offset: fn(i64) -> i32) -> Zoned {
    Zoned {
        inner: FakeReach::default(),
        offset,
    }
}

fn utc(_: i64) -> i32 {
    0
}
fn minus_five_hours(_: i64) -> i32 {
    -5 * 3600
}
fn plus_five_thirty(_: i64) -> i32 {
    5 * 3600 + 1800
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// The civil date and time of a Unix instant in UTC (Howard Hinnant's algorithm), written as EC2
/// writes a launch time (`+00:00`) or as the lease state file's contract does (`Z`).
fn civil_time(unix: i64, zulu: bool) -> String {
    let days = unix.div_euclid(86_400);
    let rest = unix.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
        if zulu { "Z" } else { "+00:00" }
    )
}

fn ceil_minute(unix: i64) -> i64 {
    (unix + 59).div_euclid(60) * 60
}

fn instance_launched(state: &str, launch: i64) -> Value {
    let mut v = instance(state);
    v["Reservations"][0]["Instances"][0]["LaunchTime"] = json!(civil_time(launch, false));
    v
}

fn lease(
    id: u32,
    project: &str,
    state: &str,
    expires: Option<i64>,
    released: Option<i64>,
) -> Value {
    let mut r = json!({
        "id": format!("5eedc0de-0000-4000-8000-{id:012x}"),
        "project": project,
        "state": state,
        "platform": "linux/arm64",
        "profile": "agent-linux",
        "size": "m",
        "ttl_seconds": 3600,
        "created_at": civil_time(now_unix() - 86_400, true),
        "driver": "ec2",
    });
    if let Some(t) = expires {
        r["expires_at"] = json!(civil_time(t, true));
    }
    if let Some(t) = released {
        r["released_at"] = json!(civil_time(t, true));
    }
    if state == "ready" {
        r["ssh"] = json!({
            "host_alias": format!("agentspace-{project}-feed{id:04x}"),
            "user": "ubuntu"
        });
    }
    if state == "unsatisfiable" {
        r["reasons"] = json!([{"code": "no_capacity", "message": "No capacity."}]);
    }
    r
}

fn leases_file(home: &TempHome) -> std::path::PathBuf {
    home.ctx().home.join(".agentspace").join("leases.json")
}

fn write_leases(home: &TempHome, records: Vec<Value>) {
    let path = leases_file(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let doc = json!({"version": 0, "leases": records});
    std::fs::write(path, format!("{doc}\n")).unwrap();
}

impl Rig {
    /// `run`, with the `Reach` (and so the zone) a test chooses.
    fn run_in(&self, request: &Request, reach: &dyn Reach) -> Result<(), Failure> {
        done(dispatch(
            request,
            &Parts {
                ctx: &self.ctx,
                ca_env: &self.ca_env,
                say: &self.say,
                report: &self.say,
                aws: &self.aws,
                remote: &self.remote,
                clock: &self.clock,
                reach,
            },
        ))
    }
}

/// swimcoach's host (stopped) and `agentspace`'s (running since `launch`), with `records` in the lease
/// state file, reported in the zone `offset` gives: the report's `Leases` and `Guard` lines.
fn lease_lines_of_a_running_host(
    launch: i64,
    records: Vec<Value>,
    offset: fn(i64) -> i32,
) -> Vec<String> {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    let home = home_with_registry("status-all-guard", &hosts);
    write_leases(&home, records);
    let rig = Rig::new(
        &home,
        false,
        false,
        region_answers(vec![
            of_host(ID, instance("stopped")),
            of_host(OTHER_ID, instance_launched("running", launch)),
        ]),
    );
    rig.run_in(&all_request(Command::Status), &zoned(offset))
        .unwrap();
    rig.say
        .lines()
        .into_iter()
        .filter(|l| l.starts_with("Guard") || l.starts_with("Leases"))
        .collect()
}

#[test]
fn status_all_prints_the_leases_line_for_every_host_and_the_guard_line_for_a_running_unexplained_one()
 {
    let now = now_unix();
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    hosts
        .hosts
        .push(record("example", HostState::Creating, None));
    let home = home_with_registry("status-all-example", &hosts);
    write_leases(
        &home,
        vec![
            lease(1, "swimcoach", "ready", Some(now + 3600), None),
            lease(2, "example", "pending", None, None),
        ],
    );
    let rig = Rig::new(
        &home,
        false,
        false,
        region_answers(vec![
            of_host(ID, instance("running")),
            of_host(OTHER_ID, instance_launched("running", now - 300)),
        ]),
    );
    rig.run_in(&all_request(Command::Status), &zoned(minus_five_hours))
        .unwrap();
    let stop = agentspace_zone::clock_time_at(now - 300 + 900, -5 * 3600);
    let lines = rig.say.lines();
    let at = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix)).unwrap();
    let (box_at, host_at, making_at) = (
        at("Host      swimcoach"),
        at("Host      agentspace"),
        at("Host      example"),
    );
    assert_eq!(lines[box_at + 2], "Last used now");
    assert_eq!(lines[box_at + 8], "Leases    1 live");
    assert_eq!(lines[host_at + 2], "Last used never");
    assert_eq!(lines[host_at + 8], "Leases    0 live");
    assert_eq!(
        lines[host_at + 9],
        format!("Guard     unexplained; stops at {stop}")
    );
    assert_eq!(lines[making_at + 2], "Last used never");
    assert_eq!(lines[making_at + 3], "Instance  none recorded");
    assert_eq!(lines[making_at + 4], "Leases    1 live");
    assert_eq!(lines.len(), making_at + 5, "nothing more: {lines:?}");
    assert_eq!(rig.aws.calls().len(), 3, "no call beyond the report's own");
}

#[test]
fn status_all_reports_a_host_going_away_with_no_root_volume_and_does_not_count_it_failed() {
    let home = home_with_two_hosts("status-all-going-away", HostState::Ready);
    write_leases(&home, vec![]);
    let mut terminated = instance("terminated");
    terminated["Reservations"][0]["Instances"][0]["BlockDeviceMappings"] = json!([]);
    let rig = Rig::new(
        &home,
        false,
        false,
        region_answers(vec![
            of_host(ID, instance("stopped")),
            of_host(OTHER_ID, terminated),
        ]),
    );
    let result = rig.run(&all_request(Command::Status));
    assert!(result.is_ok(), "{result:?}");
    let lines = rig.say.lines();
    let host_at = lines
        .iter()
        .position(|l| l.starts_with("Host      agentspace"))
        .unwrap();
    assert_eq!(
        lines[host_at + 1..],
        [
            "Hostname  architect".to_string(),
            "Last used never".to_string(),
            format!("Instance  {OTHER_ID}"),
            "State     terminated".to_string(),
            "Type      m9g.xlarge".to_string(),
            "Disk      -".to_string(),
            "SSM       -".to_string(),
            "Leases    0 live".to_string(),
        ]
    );
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("ec2 describe-instances --filters Name=instance-id,Values={ID},{OTHER_ID}"),
            format!("ec2 describe-volumes --filters Name=volume-id,Values={VOLUME}"),
        ]
    );
}

#[test]
fn the_guard_line_is_in_the_zone_the_system_gives_by_whatever_offset() {
    let now = now_unix();
    for (offset, seconds) in [
        (utc as fn(i64) -> i32, 0),
        (minus_five_hours as fn(i64) -> i32, -5 * 3600),
        (plus_five_thirty as fn(i64) -> i32, 5 * 3600 + 1800),
    ] {
        let lines = lease_lines_of_a_running_host(now - 300, vec![], offset);
        assert_eq!(
            lines,
            [
                "Leases    0 live".to_string(),
                "Leases    0 live".to_string(),
                format!(
                    "Guard     unexplained; stops at {}",
                    agentspace_zone::clock_time_at(now - 300 + 900, seconds)
                ),
            ],
            "offset {seconds}"
        );
    }
}

#[test]
fn the_since_is_the_later_of_the_launch_time_and_the_last_lease_end() {
    let now = now_unix();
    let want = |since: i64| {
        vec![
            "Leases    0 live".to_string(),
            "Leases    0 live".to_string(),
            format!(
                "Guard     unexplained; stops at {}",
                agentspace_zone::clock_time_at(since + 900, 0)
            ),
        ]
    };
    // The launch time, for a project with no lease end, and when it is the later.
    assert_eq!(
        lease_lines_of_a_running_host(now - 300, vec![], utc),
        want(now - 300)
    );
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 120,
            vec![lease(
                1,
                "agentspace",
                "released",
                Some(now - 3600),
                Some(now - 3700)
            )],
            utc
        ),
        want(now - 120)
    );
    // A released lease's `released_at` before its `expires_at`, when it is the later.
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 7200,
            vec![lease(
                1,
                "agentspace",
                "released",
                Some(now + 3000),
                Some(now - 120)
            )],
            utc
        ),
        want(now - 120)
    );
    // A lease released while pending: its `released_at`.
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 7200,
            vec![lease(1, "agentspace", "released", None, Some(now - 180))],
            utc
        ),
        want(now - 180)
    );
    // An expired lease: its `expires_at`.
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 7200,
            vec![lease(1, "agentspace", "ready", Some(now - 240), None)],
            utc
        ),
        want(now - 240)
    );
    // Released after it expired: it ended when it expired (P11).
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 7200,
            vec![lease(
                1,
                "agentspace",
                "released",
                Some(now - 200),
                Some(now - 60)
            )],
            utc
        ),
        want(now - 200)
    );
    // An unsatisfiable lease and another project's lease add no end.
    assert_eq!(
        lease_lines_of_a_running_host(
            now - 300,
            vec![
                lease(1, "agentspace", "unsatisfiable", None, None),
                lease(2, "swimcoach", "released", Some(now - 100), Some(now - 100)),
                lease(
                    3,
                    "agentspace-2",
                    "released",
                    Some(now - 100),
                    Some(now - 100)
                ),
            ],
            utc
        ),
        want(now - 300)
    );
}

#[test]
fn seconds_round_up_to_the_next_whole_minute() {
    let now = now_unix();
    let aligned = (now - 300).div_euclid(60) * 60;
    for launch in [aligned, aligned + 1, aligned + 59, aligned - 1] {
        let lines = lease_lines_of_a_running_host(launch, vec![], utc);
        assert_eq!(
            lines[2],
            format!(
                "Guard     unexplained; stops at {}",
                agentspace_zone::clock_time_at(launch + 900, 0)
            ),
            "launch {} seconds after a minute",
            launch - aligned
        );
    }
}

#[test]
fn a_stop_time_that_has_passed_shows_the_reports_minute_or_the_next() {
    for launch in [now_unix() - 7200, 1_577_836_800] {
        let before = now_unix();
        let lines = lease_lines_of_a_running_host(launch, vec![], utc);
        let after = now_unix();
        let mut candidates = Vec::new();
        let mut minute = ceil_minute(before);
        while minute <= ceil_minute(after) {
            candidates.push(format!(
                "Guard     unexplained; stops at {}",
                agentspace_zone::clock_time_at(minute, 0)
            ));
            minute += 60;
        }
        assert!(candidates.contains(&lines[2]), "{:?}", lines[2]);
    }
}

#[test]
fn a_host_a_live_lease_explains_a_stopped_host_and_a_pending_host_get_no_guard_line() {
    let now = now_unix();
    let lines = lease_lines_of_a_running_host(
        now - 300,
        vec![lease(1, "agentspace", "pending", None, None)],
        utc,
    );
    assert_eq!(lines, ["Leases    0 live", "Leases    1 live"]);
    for state in [
        "pending",
        "stopping",
        "stopped",
        "shutting-down",
        "terminated",
    ] {
        let mut hosts = swimcoach_hosts();
        hosts.hosts[0].instance_id = Some(ID.to_string());
        let home = home_with_registry("status-all-states", &hosts);
        write_leases(&home, vec![]);
        let rig = Rig::new(
            &home,
            false,
            false,
            region_answers(vec![of_host(ID, instance(state))]),
        );
        rig.run_in(&all_request(Command::Status), &zoned(utc))
            .unwrap();
        let lines = rig.say.lines();
        assert_eq!(
            lines.last().map(String::as_str),
            Some("Leases    0 live"),
            "{state}"
        );
        assert!(!lines.iter().any(|l| l.starts_with("Guard")), "{state}");
    }
}

#[test]
fn a_running_unexplained_host_with_no_launch_time_fails_its_part_alone() {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    let home = home_with_registry("status-all-no-launch", &hosts);
    write_leases(&home, vec![]);
    let mut running = instance("running");
    running["Reservations"][0]["Instances"][0]
        .as_object_mut()
        .unwrap()
        .remove("LaunchTime");
    // swimcoach's host is stopped, so it never needs a launch time; the running host that no lease
    // explains is the second, and its part fails alone.
    let rig = Rig::new(
        &home,
        false,
        false,
        region_answers(vec![
            of_host(ID, instance("stopped")),
            of_host(OTHER_ID, running),
        ]),
    );
    let failure = rig
        .run_in(&all_request(Command::Status), &zoned(utc))
        .unwrap_err();
    assert_eq!(failure.message, "agentspace: 1 of 2 hosts failed.");
    let lines = rig.say.lines();
    assert_eq!(
        lines[0],
        "Host      swimcoach (agentspace-host-swimcoach), ready"
    );
    assert_eq!(
        lines[8], "Leases    0 live",
        "the report before it is whole"
    );
    assert_eq!(
        lines[9],
        format!("Host      agentspace ({HOST_STACK}), ready")
    );
    assert_eq!(
        lines[12],
        "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].LaunchTime.",
        "before its five lines, and no Leases or Guard line"
    );
    assert_eq!(lines.len(), 13, "{lines:?}");
}

#[test]
fn an_unreadable_lease_state_file_leaves_out_the_lease_lines_and_says_why_once() {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    for quiet in [false, true] {
        let home = home_with_registry("status-all-bad-leases", &hosts);
        let path = leases_file(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"not json").unwrap();
        let rig = Rig::new(
            &home,
            quiet,
            false,
            region_answers(vec![of_host(ID, instance("running"))]),
        );
        rig.run_in(&all_request(Command::Status), &zoned(utc))
            .unwrap();
        let lines = rig.say.lines();
        assert_eq!(lines.len(), 8, "quiet {quiet}: {lines:?}");
        assert!(lines[7].starts_with(&format!(
            "agentspace: The lease state file {} cannot be read: ",
            path.display()
        )));
        assert!(lines[7].ends_with('.'), "{}", lines[7]);
        assert!(!lines.iter().any(|l| l.starts_with("Leases")
            || l.starts_with("Guard")
            || l.starts_with("Last used")));
        assert_eq!(std::fs::read(&path).unwrap(), b"not json", "never written");
    }
}

#[test]
fn status_without_all_omits_last_use_on_a_bad_file_and_needs_no_launch_time() {
    let home = home_with_cache("status-no-leases");
    let path = leases_file(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not json").unwrap();
    let mut running = instance("running");
    running["Reservations"][0]["Instances"][0]
        .as_object_mut()
        .unwrap()
        .remove("LaunchTime");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(running), ok(volume(8)), ok(ping("Online"))],
    );
    rig.run_in(&request(Command::Status), &zoned(utc)).unwrap();
    assert_eq!(rig.say.lines(), status_lines("online", "running"));
    assert_eq!(rig.aws.calls().len(), 3);
}

#[test]
fn down_all_never_reads_the_lease_state_file() {
    let home = three_hosts("down-all-bad-leases");
    let path = leases_file(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not json").unwrap();
    let rig = Rig::new(&home, false, false, vec![ok(json!({})), ok(json!({}))]);
    rig.run(&all_request(Command::Down)).unwrap();
    assert!(
        !rig.say
            .lines()
            .iter()
            .any(|l| l.contains("lease state file"))
    );
}

// ---- -Platform (D91): a host is its project's on one platform ----

const AMD_ID: &str = "i-0aaaabbbbccccdddd";
const WIN_ID: &str = "i-0eeeeffff00001111";

/// A record of `project`'s host on `platform`, with that platform's stack (D91).
fn record_on(project: &str, platform: &str, state: HostState, instance_id: Option<&str>) -> Record {
    let key = HostKey::new(project, platform);
    Record {
        platform: (!key.is_linux_arm64()).then(|| platform.to_string()),
        stack: key.stack_name(),
        ..record(project, state, instance_id)
    }
}

/// swimcoach's host, `agentspace`'s `linux/arm64` host and its `linux/amd64` host, in that order,
/// each with an instance ID of its own.
fn home_with_two_platforms(name: &str) -> TempHome {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    hosts.hosts.push(record_on(
        "agentspace",
        "linux/amd64",
        HostState::Ready,
        Some(AMD_ID),
    ));
    home_with_registry(name, &hosts)
}

fn on(command: Command, project: &str, platform: &str) -> Request {
    Request {
        platform: platform.to_string(),
        ..host_request(command, project)
    }
}

#[test]
fn two_hosts_of_one_project_on_two_platforms_are_each_reached_by_their_own_platform() {
    for (platform, id, access) in [
        (None, OTHER_ID, "access agentspace"),
        (Some("linux/arm64"), OTHER_ID, "access agentspace"),
        (
            Some("linux/amd64"),
            AMD_ID,
            "access key:agentspace.linux-amd64",
        ),
    ] {
        let home = home_with_two_platforms("two-platforms-status");
        let rig = Rig::new(
            &home,
            false,
            false,
            vec![ok(instance("stopped")), ok(volume(8))],
        );
        let request = match platform {
            Some(p) => on(Command::Status, "agentspace", p),
            None => host_request(Command::Status, "agentspace"),
        };
        rig.run(&request).unwrap();
        assert_eq!(
            rig.aws.calls()[0],
            format!("ec2 describe-instances --instance-ids {id}"),
            "{platform:?}"
        );
        assert_eq!(rig.reach.calls(), vec![access.to_string()], "{platform:?}");
        // A host off linux/arm64 gets its platform before its hostname.
        let lines = rig.say.lines();
        if platform == Some("linux/amd64") {
            assert_eq!(lines[0], "Platform  linux/amd64");
            assert_eq!(lines[1], "Hostname  architect-amd64");
            assert_eq!(lines[2], format!("Instance  {AMD_ID}"));
            assert_eq!(lines.len(), 7);
        } else {
            assert_eq!(lines[0], "Hostname  architect");
            assert_eq!(lines[1], format!("Instance  {OTHER_ID}"), "{platform:?}");
            assert_eq!(lines.len(), 6, "{platform:?}");
        }

        let home = home_with_two_platforms("two-platforms-down");
        let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
        let request = Request {
            command: Command::Down,
            ..request
        };
        rig.run(&request).unwrap();
        assert_eq!(
            rig.aws.calls(),
            vec![format!("ec2 stop-instances --instance-ids {id}")],
            "{platform:?}"
        );
        assert_eq!(rig.reach.calls(), vec![access.to_string()], "{platform:?}");
    }
}

#[test]
fn up_of_a_linux_amd64_host_uses_its_stack_its_record_its_alias_and_its_stamp() {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    hosts.hosts.push(record_on(
        "agentspace",
        "linux/amd64",
        HostState::Creating,
        None,
    ));
    let home = home_with_registry("up-amd64", &hosts);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(
                json!({"Stacks": [{"Outputs": [{"OutputKey": "InstanceId", "OutputValue": AMD_ID}]}]}),
            ),
            ok(instance("running")),
            ok(instance("running")),
        ],
    );
    rig.run(&on(Command::Up, "agentspace", "linux/amd64"))
        .unwrap();
    assert_eq!(
        rig.aws.calls()[0],
        "cloudformation describe-stacks --stack-name agentspace-linux-amd64-host-agentspace"
    );
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access key:agentspace.linux-amd64".to_string(),
            format!("push {AMD_ID} agentspace-host.agentspace.linux-amd64 agentspace.linux-amd64"),
        ]
    );
    // The ID is written into that platform's record alone.
    let read = agentspace_hosts::read(&rig.ctx.home).unwrap();
    assert_eq!(read.hosts[1].instance_id.as_deref(), Some(OTHER_ID));
    assert_eq!(read.hosts[2].instance_id.as_deref(), Some(AMD_ID));
    assert_eq!(read.hosts[2].platform.as_deref(), Some("linux/amd64"));
}

#[test]
fn a_host_with_no_record_on_the_commands_platform_fails_naming_it_by_its_host_name() {
    for (project, platform, message) in [
        (
            "agentspace",
            "windows/amd64",
            "agentspace: Project 'agentspace.windows-amd64' has no host; provision -Host agentspace -Platform windows/amd64 makes one.",
        ),
        (
            "swimcoach",
            "linux/amd64",
            "agentspace: Project 'swimcoach.linux-amd64' has no host; provision -Host swimcoach -Platform linux/amd64 makes one.",
        ),
        (
            "nobody",
            "linux/arm64",
            "agentspace: Project 'nobody' has no host; provision -Host nobody makes one.",
        ),
    ] {
        for command in [
            Command::Up,
            Command::Down,
            Command::Status,
            Command::Grow,
            Command::Sync,
            Command::Deploy,
            Command::Bootstrap,
        ] {
            let home = home_with_two_hosts("no-record-on-platform", HostState::Ready);
            let rig = Rig::new(&home, false, false, vec![]);
            let failure = rig.run(&on(command, project, platform)).unwrap_err();
            assert_eq!(failure.message, message, "{command:?} {platform}");
            assert!(rig.aws.calls().is_empty(), "{command:?}");
            assert!(rig.reach.calls().is_empty(), "{command:?}");
            assert!(rig.remote.calls.borrow().is_empty(), "{command:?}");
        }
    }
}

#[test]
fn host_swimcoach_on_linux_arm64_and_on_another_platform_are_two_hosts_each_signed_by_its_key() {
    let home = home_with_cache("swimcoach-arm64");
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&on(Command::Down, "swimcoach", "linux/arm64"))
        .unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {ID}")]
    );
    assert_eq!(
        rig.reach.calls(),
        vec!["access swimcoach".to_string()],
        "swimcoach's linux/arm64 host signs by its project's call (D128)"
    );

    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts.hosts.push(record_on(
        "swimcoach",
        "linux/amd64",
        HostState::Ready,
        Some(AMD_ID),
    ));
    let home = home_with_registry("swimcoach-amd64", &hosts);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&on(Command::Down, "swimcoach", "linux/amd64"))
        .unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {AMD_ID}")]
    );
    assert_eq!(
        rig.reach.calls(),
        vec!["access key:swimcoach.linux-amd64".to_string()]
    );
}

#[test]
fn sync_deploy_bootstrap_and_provision_carry_the_hosts_key() {
    let home = home_with_two_platforms("keyed-targets");
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&on(Command::Sync, "agentspace", "linux/amd64"))
        .unwrap();
    rig.run(&on(Command::Bootstrap, "agentspace", "linux/amd64"))
        .unwrap();
    let mut with_type = on(Command::Deploy, "agentspace", "linux/amd64");
    with_type.instance_type = Some("m8a.2xlarge".to_string());
    rig.run(&with_type).unwrap();
    // provision finds its own record, so a platform with none reaches it too.
    rig.run(&on(Command::Provision, "agentspace", "windows/amd64"))
        .unwrap();
    // linux/arm64 named or not keeps the project's calls.
    rig.run(&on(Command::Sync, "agentspace", "linux/arm64"))
        .unwrap();
    rig.run(&on(Command::Provision, "agentspace", "linux/arm64"))
        .unwrap();
    assert_eq!(
        rig.reach.calls(),
        vec![
            "sync key:agentspace.linux-amd64",
            "bootstrap key:agentspace.linux-amd64",
            "deploy key:agentspace.linux-amd64 m8a.2xlarge",
            "provision key:agentspace.windows-amd64",
            "sync host:agentspace",
            "provision agentspace",
        ]
    );
    assert!(rig.aws.calls().is_empty());
}

#[test]
fn a_reach_with_only_the_projects_methods_keeps_them_for_linux_arm64_and_reaches_no_other_platforms_host()
 {
    let home = home_with_two_platforms("keyed-defaults");
    let rig = Rig::new(&home, false, false, vec![]);
    let reach = zoned(utc);
    for command in [
        Command::Sync,
        Command::Deploy,
        Command::Bootstrap,
        Command::Provision,
    ] {
        let failure = rig
            .run_in(&on(command, "agentspace", "linux/amd64"), &reach)
            .unwrap_err();
        assert_eq!(
            failure.message,
            agentspace_platforms::NOT_BUILT,
            "{command:?}"
        );
    }
    assert!(reach.inner.calls().is_empty(), "No linux/arm64 step ran");
    rig.run_in(&on(Command::Sync, "agentspace", "linux/arm64"), &reach)
        .unwrap();
    rig.run_in(&on(Command::Provision, "agentspace", "linux/arm64"), &reach)
        .unwrap();
    assert_eq!(
        reach.inner.calls(),
        vec!["sync host:agentspace", "provision agentspace"]
    );
    // The default access of another platform's host fails too: status reports, then fails.
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("stopped")), ok(volume(8))],
    );
    let failure = rig
        .run_in(&on(Command::Status, "agentspace", "linux/amd64"), &reach)
        .unwrap_err();
    assert_eq!(failure.message, agentspace_platforms::NOT_BUILT);
}

/// swimcoach's host and `agentspace`'s `windows/amd64` host, running.
fn home_with_a_windows_host(name: &str) -> TempHome {
    home_with_registry(name, &windows_hosts())
}

/// [`home_with_a_windows_host`]'s registry.
fn windows_hosts() -> Hosts {
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts.hosts.push(record_on(
        "agentspace",
        "windows/amd64",
        HostState::Ready,
        Some(WIN_ID),
    ));
    hosts
}

#[test]
fn grow_of_a_windows_host_runs_its_seams_online_grow_in_its_remote_form_over_its_alias() {
    let home = home_with_a_windows_host("grow-windows");
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(30)),
            ok(json!({})),
        ],
    );
    rig.reach = FakeReach::default().with_seam(StandinSeam {
        platform: "windows/amd64",
        grow_fails: false,
        patch_check: false,
    });
    rig.run(&on(Command::Grow, "agentspace", "windows/amd64"))
        .unwrap();
    assert_eq!(
        rig.aws.calls()[0],
        format!("ec2 describe-instances --instance-ids {WIN_ID}")
    );
    assert_eq!(
        rig.reach.calls(),
        vec!["access key:agentspace.windows-amd64".to_string()]
    );
    let calls = rig.remote.calls.borrow();
    assert_eq!(
        calls[0].0,
        vec![
            "-o",
            "ClearAllForwardings=yes",
            "agentspace-host.agentspace.windows-amd64"
        ]
    );
    assert_eq!(
        calls[0].1.as_deref(),
        Some("remote-form[grow-script-of-windows/amd64]")
    );
}

#[test]
fn a_windows_seams_failed_online_grow_fails_grow_after_the_volume_change() {
    let home = home_with_a_windows_host("grow-windows-fails");
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(30)),
            ok(json!({})),
        ],
    );
    rig.reach = FakeReach::default().with_seam(StandinSeam {
        platform: "windows/amd64",
        grow_fails: true,
        patch_check: false,
    });
    let failure = rig
        .run(&on(Command::Grow, "agentspace", "windows/amd64"))
        .unwrap_err();
    assert_eq!(failure.message, crate::testing::STANDIN_GROW_FAILS);
    assert!(rig.aws.calls()[3].starts_with("ec2 modify-volume"));
    assert!(rig.remote.calls.borrow().is_empty(), "No ssh");
}

#[test]
fn grow_of_a_linux_amd64_host_takes_todays_remote_step_from_its_seam() {
    // The real seam's row: today's text, byte for byte (agentspace-platforms).
    let home = home_with_two_platforms("grow-amd64");
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&on(Command::Grow, "agentspace", "linux/amd64"))
        .unwrap();
    let calls = rig.remote.calls.borrow();
    assert_eq!(
        calls[0].0,
        vec![
            "-o",
            "ClearAllForwardings=yes",
            "agentspace-host.agentspace.linux-amd64"
        ]
    );
    assert_eq!(calls[0].1.as_deref(), Some(LINUX_GROW_REMOTE_COMMAND));
}

#[test]
fn grow_of_a_linux_host_runs_whatever_its_seam_gives_and_keeps_no_copy_of_its_own() {
    // A stand-in seam on each Linux platform: the remote step is the stand-in's, so no Linux text
    // of the operator's own stands in for the seam's row (D101).
    for (platform, alias) in [
        ("linux/amd64", "agentspace-host.agentspace.linux-amd64"),
        ("linux/arm64", "agentspace-host.agentspace"),
    ] {
        let home = home_with_two_platforms("grow-linux-standin");
        let mut rig = Rig::new(
            &home,
            false,
            false,
            vec![
                ok(instance("running")),
                ok(stack("CREATE_COMPLETE")),
                ok(volume(8)),
                ok(json!({})),
            ],
        );
        rig.reach = FakeReach::default().with_seam(StandinSeam {
            platform,
            grow_fails: false,
            patch_check: false,
        });
        rig.run(&on(Command::Grow, "agentspace", platform)).unwrap();
        let calls = rig.remote.calls.borrow();
        assert_eq!(
            calls[0].0,
            vec!["-o", "ClearAllForwardings=yes", alias],
            "{platform}"
        );
        assert_eq!(
            calls[0].1.as_deref(),
            Some(format!("remote-form[grow-script-of-{platform}]").as_str()),
            "{platform}"
        );
    }
}

#[test]
fn up_of_a_windows_host_starts_and_waits_through_its_seam_then_signs_and_pushes() {
    // The stand-in's patch check stands in for the Windows row that agentspace-windows does not
    // give yet (E0.12-T03-S06). A host running a long time is not asked it, so the calls are
    // today's two reads, of the Windows host's own instance.
    let home = home_with_a_windows_host("up-windows");
    let mut rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("running")), ok(instance("running"))],
    );
    rig.reach = FakeReach::default().with_seam(StandinSeam {
        platform: "windows/amd64",
        grow_fails: false,
        patch_check: true,
    });
    rig.run(&on(Command::Up, "agentspace", "windows/amd64"))
        .unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![
            format!("ec2 describe-instances --instance-ids {WIN_ID}"),
            format!("ec2 describe-instances --instance-ids {WIN_ID}"),
        ]
    );
    assert_eq!(rig.say.lines(), vec![format!("Ready: {WIN_ID}")]);
    assert_eq!(
        rig.reach.calls(),
        vec![
            "access key:agentspace.windows-amd64".to_string(),
            format!(
                "push {WIN_ID} agentspace-host.agentspace.windows-amd64 agentspace.windows-amd64"
            ),
        ]
    );
}

#[test]
fn the_deadline_message_of_a_windows_host_names_its_alias_before_its_seams_log_command() {
    // operator.md, Starting a host and waiting for it: the deadline's message names the host's
    // alias, `agentspace-host.<host name>`, on every host (D128), whatever command the seam's patch
    // messages name.
    let home = home_with_a_windows_host("deadline-windows");
    let mut answers = vec![ok(instance("pending"))];
    answers.extend((0..300).map(|_| ok(json!({"InstanceInformationList": []}))));
    let mut rig = Rig::new(&home, false, false, answers);
    rig.reach = FakeReach::default().with_seam(StandinSeam {
        platform: "windows/amd64",
        grow_fails: false,
        patch_check: true,
    });
    let failure = rig
        .run(&on(Command::Up, "agentspace", "windows/amd64"))
        .unwrap_err();
    assert_eq!(
        failure.message,
        format!(
            "agentspace: {WIN_ID} was not ready within 15 minutes; check: ssh agentspace-host.agentspace.windows-amd64 {}",
            crate::testing::STANDIN_PATCH_LOG
        )
    );
    assert!(!failure.message.contains(&bare_ssh_host()));
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn a_seams_failed_patch_check_ends_up_before_any_aws_call_and_nothing_is_signed_or_pushed() {
    for platform in ["windows/amd64", "linux/amd64"] {
        let home = if platform == "windows/amd64" {
            home_with_a_windows_host("up-seam-fails")
        } else {
            home_with_two_platforms("up-seam-fails")
        };
        let mut rig = Rig::new(&home, false, false, vec![]);
        rig.reach = FakeReach::default().with_seam(StandinSeam {
            platform,
            grow_fails: false,
            patch_check: false,
        });
        let failure = rig
            .run(&on(Command::Up, "agentspace", platform))
            .unwrap_err();
        assert_eq!(
            failure.message,
            crate::testing::STANDIN_UNUSED,
            "{platform}"
        );
        assert!(rig.aws.calls().is_empty(), "{platform}");
        assert!(
            rig.reach.calls().is_empty(),
            "{platform}: nothing signed or pushed"
        );
    }
}

#[test]
fn status_all_names_each_host_by_its_host_name_and_prints_its_platform_off_linux_arm64() {
    let now = now_unix();
    let mut hosts = swimcoach_hosts();
    hosts.hosts[0].instance_id = Some(ID.to_string());
    hosts
        .hosts
        .push(record("agentspace", HostState::Ready, Some(OTHER_ID)));
    hosts.hosts.push(record_on(
        "agentspace",
        "linux/amd64",
        HostState::Ready,
        Some(AMD_ID),
    ));
    hosts.hosts.push(record_on(
        "example",
        "windows/amd64",
        HostState::Creating,
        None,
    ));
    let home = home_with_registry("status-all-platforms", &hosts);
    // One live lease of agentspace on linux/arm64: it explains that host alone.
    // A released lease of agentspace on linux/amd64, which is not live.
    let mut amd = lease(
        3,
        "agentspace",
        "released",
        Some(now - 7200),
        Some(now - 7200),
    );
    amd["platform"] = json!("linux/amd64");
    let mut windows = lease(4, "example", "pending", None, None);
    windows["platform"] = json!("windows/amd64");
    write_leases(
        &home,
        vec![
            lease(1, "agentspace", "ready", Some(now + 3600), None),
            amd,
            windows,
        ],
    );
    let rig = Rig::new(
        &home,
        true,
        false,
        region_answers(vec![
            of_host(ID, instance("stopped")),
            of_host(OTHER_ID, instance("running")),
            of_host(AMD_ID, instance_launched("running", now - 300)),
        ]),
    );
    rig.run_in(&all_request(Command::Status), &zoned(utc))
        .unwrap();
    let stop = agentspace_zone::clock_time_at(now - 300 + 900, 0);
    let end = now - 7200;
    let local_time = agentspace_zone::clock_time_at(end.div_euclid(60) * 60, 0);
    let date = civil_time(end, true);
    let lines = rig.say.lines();
    assert_eq!(
        lines,
        vec![
            "Host      swimcoach (agentspace-host-swimcoach), ready".to_string(),
            "Hostname  architect".to_string(),
            "Last used never".to_string(),
            format!("Instance  {ID}"),
            "State     stopped".to_string(),
            "Type      m9g.xlarge".to_string(),
            format!("Disk      8 GiB gp3 ({VOLUME})"),
            "SSM       -".to_string(),
            "Leases    0 live".to_string(),
            format!("Host      agentspace ({HOST_STACK}), ready"),
            "Hostname  architect".to_string(),
            "Last used now".to_string(),
            format!("Instance  {OTHER_ID}"),
            "State     running".to_string(),
            "Type      m9g.xlarge".to_string(),
            format!("Disk      8 GiB gp3 ({VOLUME})"),
            "SSM       online".to_string(),
            "Leases    1 live".to_string(),
            "Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready"
                .to_string(),
            "Platform  linux/amd64".to_string(),
            "Hostname  architect-amd64".to_string(),
            format!("Last used {local_time}, {}", &date[..10]),
            format!("Instance  {AMD_ID}"),
            "State     running".to_string(),
            "Type      m9g.xlarge".to_string(),
            format!("Disk      8 GiB gp3 ({VOLUME})"),
            "SSM       online".to_string(),
            "Leases    0 live".to_string(),
            format!("Guard     unexplained; stops at {stop}"),
            "Host      example.windows-amd64 (agentspace-windows-amd64-host-example), creating"
                .to_string(),
            "Platform  windows/amd64".to_string(),
            "Hostname  gpu-desktop".to_string(),
            "Last used never".to_string(),
            "Instance  none recorded".to_string(),
            "Leases    1 live".to_string(),
        ]
    );
    assert!(rig.reach.calls().is_empty(), "status -All signs nothing");
}

#[test]
fn status_all_prints_a_platform_line_before_a_failed_hosts_failure() {
    // The Windows host is in a region of its own, whose failed call costs it alone.
    let mut hosts = windows_hosts();
    hosts.hosts[1].region = Some(OTHER_REGION.to_string());
    let home = home_with_registry("status-all-platform-fails", &hosts);
    let mut answers = region_answers(vec![of_host(ID, instance("stopped"))]);
    answers.push(Err(AwsError::Failed("the call failed".to_string())));
    let rig = Rig::new(&home, false, false, answers);
    let failure = rig.run(&all_request(Command::Status)).unwrap_err();
    assert_eq!(failure.message, "agentspace: 1 of 2 hosts failed.");
    let lines = rig.say.lines();
    let at = lines
        .iter()
        .position(|l| l.starts_with("Host      agentspace.windows-amd64"))
        .unwrap();
    assert_eq!(lines[at + 1], "Platform  windows/amd64");
    assert_eq!(lines[at + 2], "Hostname  gpu-desktop");
    assert!(lines[at + 3].starts_with("agentspace: "), "{lines:?}");
}

#[test]
fn down_all_names_each_host_by_its_host_name_and_prints_no_platform_line() {
    let home = home_with_two_platforms("down-all-platforms");
    let rig = Rig::new(
        &home,
        true,
        false,
        vec![ok(json!({})), ok(json!({})), ok(json!({}))],
    );
    rig.run(&all_request(Command::Down)).unwrap();
    assert_eq!(
        rig.say.lines(),
        vec![
            "Host      swimcoach (agentspace-host-swimcoach), ready".to_string(),
            format!("Host      agentspace ({HOST_STACK}), ready"),
            "Host      agentspace.linux-amd64 (agentspace-linux-amd64-host-agentspace), ready"
                .to_string(),
        ]
    );
    assert_eq!(
        rig.aws.calls()[2],
        format!("ec2 stop-instances --instance-ids {AMD_ID}")
    );
}

/// swimcoach's ordinary record alone, `ready`: its host is a host like any other (D128).
fn swimcoach_hosts() -> agentspace_hosts::Hosts {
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

// ---- down -Unleased (D153 F3; D158 U4 and U5) ----

/// `down -Host <project> -Unleased` on `platform`.
fn unleased(project: &str, platform: &str) -> Request {
    Request {
        unleased: true,
        ..on(Command::Down, project, platform)
    }
}

/// A lease record of `swimcoach` on `platform`, `state`, live or not by `expires`.
fn lease_on_platform(
    id: u32,
    project: &str,
    platform: &str,
    state: &str,
    expires: Option<i64>,
    released: Option<i64>,
) -> Value {
    let mut r = lease(id, project, state, expires, released);
    r["platform"] = json!(platform);
    r
}

fn stop_line() -> String {
    format!("ec2 stop-instances --instance-ids {ID}")
}

const NOTHING_LIVE: &str = "agentspace: down -Unleased stopped nothing: project 'swimcoach' has a live lease on linux/arm64.";

#[test]
fn unleased_with_no_live_lease_stops_the_host_as_down_does_and_signs_nothing() {
    for leases in [
        // The last lease just released.
        vec![lease(
            1,
            "swimcoach",
            "released",
            Some(now_unix() + 600),
            Some(now_unix() - 5),
        )],
        // An expired `ready` one, and an `unsatisfiable` one.
        vec![lease(2, "swimcoach", "ready", Some(now_unix() - 60), None)],
        vec![lease(3, "swimcoach", "unsatisfiable", None, None)],
        // Another project's live lease, and the project's on another platform.
        vec![lease(4, "other", "ready", Some(now_unix() + 600), None)],
        vec![lease_on_platform(
            5,
            "swimcoach",
            "linux/amd64",
            "ready",
            Some(now_unix() + 600),
            None,
        )],
        vec![],
    ] {
        let home = home_with_cache("unleased-stops");
        write_leases(&home, leases);
        let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
        rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
        assert_eq!(rig.aws.calls(), vec![stop_line()]);
        assert_eq!(rig.say.lines(), vec![format!("Stopping {ID}.")]);
        assert!(rig.reach.calls().is_empty(), "No alias, no certificate");
    }
}

#[test]
fn unleased_under_a_live_lease_stops_nothing_and_says_why_whatever_quiet_says() {
    for (state, expires) in [("ready", Some(now_unix() + 600)), ("pending", None)] {
        for quiet in [false, true] {
            let home = home_with_cache("unleased-live");
            write_leases(&home, vec![lease(1, "swimcoach", state, expires, None)]);
            let rig = Rig::new(&home, quiet, false, vec![]);
            rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
            assert!(rig.aws.calls().is_empty(), "{state} quiet={quiet}");
            assert_eq!(rig.say.lines(), vec![NOTHING_LIVE], "{state} quiet={quiet}");
            assert!(rig.reach.calls().is_empty());
        }
    }
}

#[test]
fn unleased_judges_a_live_lease_on_the_hosts_own_platform() {
    // The project's live lease on linux/amd64 holds the amd64 host and not the arm64 one.
    let live_amd = lease_on_platform(
        1,
        "agentspace",
        "linux/amd64",
        "ready",
        Some(now_unix() + 600),
        None,
    );
    let home = home_with_two_platforms("unleased-platforms");
    write_leases(&home, vec![live_amd.clone()]);
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&unleased("agentspace", "linux/amd64")).unwrap();
    assert!(rig.aws.calls().is_empty());
    assert_eq!(
        rig.say.lines(),
        vec![
            "agentspace: down -Unleased stopped nothing: project 'agentspace' has a live lease on linux/amd64."
        ]
    );
    let home = home_with_two_platforms("unleased-platforms-arm");
    write_leases(&home, vec![live_amd]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("agentspace", "linux/arm64")).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {OTHER_ID}")]
    );
    // And the amd64 host with only an arm64 lease is stopped, by its own instance.
    let home = home_with_two_platforms("unleased-platforms-amd");
    write_leases(
        &home,
        vec![lease(
            2,
            "agentspace",
            "ready",
            Some(now_unix() + 600),
            None,
        )],
    );
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("agentspace", "linux/amd64")).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {AMD_ID}")]
    );
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn u5a_a_lease_made_after_the_release_and_before_the_read_wins() {
    // The released lease and, made after it, a `pending` one: the read sees both, and the stop is
    // not made.
    let home = home_with_cache("unleased-u5a");
    write_leases(
        &home,
        vec![
            lease(
                1,
                "swimcoach",
                "released",
                Some(now_unix() + 600),
                Some(now_unix() - 5),
            ),
            lease(2, "swimcoach", "pending", None, None),
        ],
    );
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert!(rig.aws.calls().is_empty());
    assert_eq!(rig.say.lines(), vec![NOTHING_LIVE]);
}

#[test]
fn unleased_under_a_held_provision_lock_stops_nothing_before_it_reads_any_lease() {
    let home = home_with_cache("unleased-lock");
    // A lease state file that does not read: a held lock ends the command before it is read.
    let path = leases_file(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"not json").unwrap();
    let key = HostKey::new("swimcoach", "linux/arm64");
    let held = agentspace_hosts::try_run_lock_keyed(&home.ctx().home, &key)
        .unwrap()
        .unwrap();
    let rig = Rig::new(&home, true, false, vec![]);
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert!(rig.aws.calls().is_empty());
    assert_eq!(
        rig.say.lines(),
        vec![
            "agentspace: down -Unleased stopped nothing: a provisioning run or deploy for 'swimcoach' is running."
        ],
        "Printed whatever -Quiet says"
    );
    assert!(rig.reach.calls().is_empty());
    // Once the lock is free and the file reads, the stop is made.
    drop(held);
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
}

/// An AWS CLI that, at the stop, records whether the host's `provision.lock` is still held and
/// whether the lease state lock is free, which is what a lease made after the read depends on
/// (D158 U5 b, U4).
struct ProbeAws {
    home: std::path::PathBuf,
    state_dir: std::path::PathBuf,
    key: HostKey,
    seen: std::cell::RefCell<Vec<(bool, bool)>>,
}

impl Aws for ProbeAws {
    fn call(&self, _call: &Call) -> Result<Value, AwsError> {
        let run_lock_held = agentspace_hosts::try_run_lock_keyed(&self.home, &self.key)
            .unwrap()
            .is_none();
        let lease_lock_free = agentspace_state::lock(&self.state_dir).is_ok();
        self.seen
            .borrow_mut()
            .push((run_lock_held, lease_lock_free));
        Ok(json!({}))
    }
}

#[test]
fn u5b_the_stop_holds_provision_lock_and_has_released_the_lease_state_lock_before_it_calls_aws() {
    let home = home_with_cache("unleased-u5b");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![]);
    let aws = ProbeAws {
        home: rig.ctx.home.clone(),
        state_dir: rig.ctx.home.join(".agentspace"),
        key: HostKey::new("swimcoach", "linux/arm64"),
        seen: Default::default(),
    };
    done(dispatch(
        &unleased("swimcoach", "linux/arm64"),
        &Parts {
            ctx: &rig.ctx,
            ca_env: &rig.ca_env,
            say: &rig.say,
            report: &rig.say,
            aws: &aws,
            remote: &rig.remote,
            clock: &rig.clock,
            reach: &rig.reach,
        },
    ))
    .unwrap();
    assert_eq!(
        *aws.seen.borrow(),
        vec![(true, true)],
        "One call, the run lock held, the lease state lock free"
    );
    // And the command's own life ends the hold: the lock is free afterwards.
    assert!(
        agentspace_hosts::try_run_lock_keyed(&rig.ctx.home, &aws.key)
            .unwrap()
            .is_some()
    );
}

#[test]
fn unleased_with_a_lease_state_file_that_cannot_be_read_stops_nothing_and_fails() {
    for body in [Some("not json"), None] {
        let home = home_with_cache("unleased-unreadable");
        let path = leases_file(&home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if let Some(body) = body {
            std::fs::write(&path, body).unwrap();
        }
        let rig = Rig::new(&home, true, false, vec![]);
        let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
        assert!(
            failure
                .message
                .starts_with("agentspace: The lease state file "),
            "{}",
            failure.message
        );
        assert!(
            failure.message.contains("cannot be read"),
            "{}",
            failure.message
        );
        assert!(rig.aws.calls().is_empty());
        assert!(rig.reach.calls().is_empty());
        // A missing file is read as missing, and leaves no lease state lock behind.
        assert!(
            !rig.ctx
                .home
                .join(".agentspace")
                .join("leases.lock")
                .exists()
                || body.is_some()
        );
        if body.is_none() {
            assert!(!path.exists(), "Nothing is made");
        }
    }
}

#[test]
fn a_stop_that_ec2_refuses_fails_unleased_as_it_fails_down_and_signs_nothing() {
    let home = home_with_cache("unleased-refused");
    write_leases(&home, vec![]);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![Err(AwsError::Failed("Refused.".to_string()))],
    );
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    assert_eq!(failure.message, "agentspace: Refused.");
    assert!(rig.reach.calls().is_empty());
}

#[test]
fn unleased_for_a_host_with_no_record_fails_as_down_does() {
    let home = home_with_cache("unleased-no-record");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![]);
    let plain = rig.run(&host_request(Command::Down, "nobody")).unwrap_err();
    let rig = Rig::new(&home, false, false, vec![]);
    let flagged = rig.run(&unleased("nobody", "linux/arm64")).unwrap_err();
    assert_eq!(plain.message, flagged.message);
    assert!(rig.aws.calls().is_empty());
}

#[test]
fn plain_down_is_unchanged_by_a_live_lease_and_still_signs() {
    let home = home_with_cache("down-under-live");
    write_leases(
        &home,
        vec![lease(1, "swimcoach", "ready", Some(now_unix() + 600), None)],
    );
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&request(Command::Down)).unwrap();
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert_eq!(rig.reach.calls(), vec!["access swimcoach".to_string()]);
}

include!("named_host_tests.rs");
