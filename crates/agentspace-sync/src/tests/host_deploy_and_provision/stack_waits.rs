//! What a provisioning run does while its host's stack waits (D252 A6, A7; docs/operator.md, deploy): the look
//! at the machine and its one start, and the rollback that is gone on with.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No run here ends well**: the read of the start step fails, since a host's access can be made on Windows
//!   alone. A deploy that ended well is seen by its `deploy done` line.
//! - **What AWS does with a real machine and a real stack is not shown here.** [`Site`] answers from lists.

use std::panic::{AssertUnwindSafe, catch_unwind};

use agentspace_hosts::{HostKey, SetupCause};

use super::quick_start::{seed, time};
use super::*;
use crate::machine_look::start_failed;

const STUCK: &str = "UPDATE_ROLLBACK_FAILED";
const ROLLING: &str = "UPDATE_ROLLBACK_IN_PROGRESS";
const ROLLED: &str = "UPDATE_ROLLBACK_COMPLETE";
const WELL: &str = "UPDATE_COMPLETE";
const WAITS: &str = "UPDATE_IN_PROGRESS";

const INTERNAL: &str = "Server.InternalError";
const NO_HOST: &str = "Server.InsufficientInstanceCapacity";
const FULL_TEXT: &str = "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity.";
const LIMIT_TEXT: &str =
    "You have requested more vCPU capacity than your current vCPU limit of 32 allows";
const DENIED_TEXT: &str =
    "User: made-up is not authorized to perform: cloudformation:ContinueUpdateRollback";
const ROLE_TEXT: &str = "The role agentspace-stacks could not be taken: The profile names no role";
const DEPLOY_FAILED: &str = "Stack deploy failed; see the stack events in the console.";
const STUCK_MESSAGE: &str = "agentspace: Stack 'agentspace-host-example' is stuck in UPDATE_ROLLBACK_FAILED, and AWS could not go on with its rollback. agentspace's keeper is needed: docs/operator.md, \"A stack that is stuck\".";

/// The `LaunchTime` before the deploy, and two later ones.
const BEFORE: &str = "2026-12-29T10:00:00+00:00";
const FIRST: &str = "2026-12-30T10:00:00+00:00";
const SECOND: &str = "2026-12-30T10:05:00+00:00";

type Reply = Result<Value, AwsError>;

fn failed(text: &str) -> Reply {
    Err(AwsError::Failed(text.to_string()))
}

/// The first of `list`, which stays when it is the last one.
fn next(list: &RefCell<Vec<Reply>>) -> Reply {
    let mut list = list.borrow_mut();
    if list.len() > 1 {
        list.remove(0)
    } else {
        list[0].clone()
    }
}

/// The host's machine as `describe-instances` gives it. `code` is its `StateReason`'s, whose message begins with
/// it as AWS's does.
fn machine(state: &str, code: Option<&str>, launched: &str) -> Reply {
    let mut machine = json!({"InstanceId": ID, "InstanceType": STACK_TYPE, "State": {"Name": state}, "LaunchTime": launched});
    if let Some(code) = code {
        machine["StateReason"] = json!({"Code": code, "Message": format!("{code}: Made up.")});
    }
    Ok(json!({"Reservations": [{"Instances": [machine]}]}))
}

fn running(launched: &str) -> Reply {
    machine("running", None, launched)
}

/// A machine that AWS could not start.
fn unstarted(code: &str, launched: &str) -> Reply {
    machine("stopped", Some(code), launched)
}

/// The stack's events, newest first: each whether it is the stack's own, its status, its reason and when, in
/// seconds from now.
fn events(rows: &[(bool, &str, &str, i64)]) -> Reply {
    let events: Vec<Value> = rows
        .iter()
        .map(|(own, status, reason, at)| {
            let kind = if *own {
                "AWS::CloudFormation::Stack"
            } else {
                "AWS::EC2::Instance"
            };
            json!({"ResourceType": kind, "StackId": "made-up", "PhysicalResourceId": "made-up",
                   "ResourceStatus": status, "ResourceStatusReason": reason, "Timestamp": time(*at)})
        })
        .collect();
    Ok(json!({ "StackEvents": events }))
}

/// The events of an update that failed for `update`, and whose rollback failed for `rollback`.
fn failed_twice(update: &str, rollback: &str) -> Reply {
    events(&[
        (
            true,
            STUCK,
            "The following resource(s) failed to update: [Instance].",
            5,
        ),
        (false, "UPDATE_FAILED", rollback, 4),
        (
            true,
            ROLLING,
            "The following resource(s) failed to update: [Instance].",
            3,
        ),
        (false, "UPDATE_FAILED", update, 2),
        (true, WAITS, "User Initiated", 1),
    ])
}

/// The events of a rollback that was gone on with and failed for `reason`, over the older one's.
fn failed_again(reason: &str) -> Reply {
    events(&[
        (
            true,
            STUCK,
            "The following resource(s) failed to update: [Instance].",
            5,
        ),
        (false, "UPDATE_FAILED", "A later one.", 4),
        (false, "UPDATE_FAILED", reason, 3),
        (true, ROLLING, "User Initiated", 1),
        (
            true,
            STUCK,
            "The following resource(s) failed to update: [Instance].",
            -4000,
        ),
        (false, "UPDATE_FAILED", "The older rollback's.", -4001),
        (
            true,
            ROLLING,
            "The following resource(s) failed to update: [Instance].",
            -4002,
        ),
    ])
}

/// AWS with one host, whose every answer is from a list. It records each call by one word:
/// `stack` for a read of the stack, `look` for one of the machine by the look, `machine` for one by the start
/// step, which begins once the host is named and fails, `deploy` for one that is watched
/// and `deploy-alone` for one that is not, `place` for the read of the host's type and zone, and the operation
/// for any other.
struct Site<'a> {
    /// The stack's statuses, a failed read among them, and the machine as the look finds it, its baseline first.
    stacks: RefCell<Vec<Reply>>,
    machines: RefCell<Vec<Reply>>,
    /// How each deploy ends, and how many looks are made while one is under way.
    deploys: RefCell<Vec<Reply>>,
    looks: usize,
    start: Reply,
    goes_on: Reply,
    events: Reply,
    calls: RefCell<Vec<String>>,
    /// Whether the deploy is done and the start step reads the machine.
    is_named: Cell<bool>,
    /// Called before each call is answered, with its word.
    on: Box<dyn Fn(&str) + 'a>,
    /// Called as a deploy ends, before it answers.
    at_end: Box<dyn Fn() + 'a>,
}

impl<'a> Site<'a> {
    /// One whose stack is in each of `stacks` in turn, whose deploy ends well after `looks` looks, whose machine
    /// is each of `machines` in turn, and which allows every other call.
    fn new(stacks: &[&str], looks: usize, machines: Vec<Reply>) -> Site<'a> {
        Site {
            stacks: RefCell::new(stacks.iter().map(|s| Site::stack(s)).collect()),
            machines: RefCell::new(machines),
            deploys: RefCell::new(vec![Ok(Value::Null)]),
            looks,
            start: Ok(Value::Null),
            goes_on: Ok(Value::Null),
            events: failed("No events"),
            calls: RefCell::default(),
            is_named: Cell::new(false),
            on: Box::new(|_| {}),
            at_end: Box::new(|| {}),
        }
    }

    fn stack(status: &str) -> Reply {
        Ok(json!({"Stacks": [{
            "StackStatus": status,
            "Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}],
            "Parameters": [{"ParameterKey": "InstanceType", "ParameterValue": STACK_TYPE}]
        }]}))
    }

    fn deploy_fails(mut self) -> Site<'a> {
        self.deploys = RefCell::new(vec![failed("boom")]);
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn count(&self, word: &str) -> usize {
        self.calls.borrow().iter().filter(|c| *c == word).count()
    }

    fn note(&self, word: &str) {
        (self.on)(word);
        self.calls.borrow_mut().push(word.to_string());
    }
}

impl Aws for Site<'_> {
    fn call(&self, call: &Call) -> Reply {
        if let Some(reply) = crate::tests::boot_read(call) {
            return reply;
        }
        assert_eq!(call.region, "us-east-2");
        let word = match call.operation {
            "deploy" => "deploy-alone",
            "describe-stacks" => "stack",
            "describe-instances" if call.args[0] == "--filters" => "place",
            "describe-instances" if self.is_named.get() => "machine",
            "describe-instances" => "look",
            other => other,
        };
        // A second deploy of one run begins with a read of the stack.
        self.is_named
            .set(word == "create-tags" || (self.is_named.get() && word != "stack"));
        self.note(word);
        // The whole of each call that this story adds or changes.
        let whole = |args: &[&str], output| {
            assert_eq!(call.args, args, "{word}");
            assert_eq!(call.output, output, "{word}");
        };
        match word {
            "stack" if call.args[1] == "agentspace-shared" => missing(),
            "stack" => next(&self.stacks),
            "look" => {
                whole(&["--instance-ids", ID], Output::Json);
                next(&self.machines)
            }
            "deploy-alone" => next(&self.deploys),
            "start-instances" => {
                whole(&["--instance-ids", ID], Output::Checked);
                self.start.clone()
            }
            "continue-update-rollback" => {
                whole(&["--stack-name", STACK], Output::Checked);
                self.goes_on.clone()
            }
            "describe-stack-events" => self.events.clone(),
            "place" => Ok(json!({"Reservations": [{"Instances": [{
                "InstanceType": "c9g.4xlarge",
                "Placement": {"AvailabilityZone": "us-east-2b"}
            }]}]})),
            "create-tags" => Ok(Value::Null),
            "machine" => failed("no such instance"),
            "get-parameter" => Ok(json!({"Parameter": {"Value": "ami-0a0a0a0a"}})),
            _ => panic!("No such call was expected: {word}"),
        }
    }

    fn call_watched(&self, call: &Call, look: &mut dyn FnMut()) -> Reply {
        assert_eq!(call.operation, "deploy");
        assert_eq!(call.output, Output::PassThrough);
        self.note("deploy");
        for _ in 0..self.looks {
            look();
        }
        (self.at_end)();
        next(&self.deploys)
    }
}

/// A world whose host is in `state`, with an instance and no full run recorded, so that a run is a full one.
fn world(name: &str, state: HostState) -> World {
    let w = World::new(name).printable();
    seed(&w, state, |r| {
        r.fingerprint = None;
        r.full_run_at = None;
    });
    w
}

fn run(w: &World, aws: &Site<'_>, say: &FakeSay) -> Failure {
    let remote = FakeRemote::default();
    w.run(|seams| {
        crate::provision::run(
            &w.ctx,
            &CaEnv::default(),
            PROJECT,
            say,
            aws,
            &remote,
            seams,
            &|_| None,
        )
    })
    .unwrap_err()
}

/// The lines of the run's deploy step, without that word.
fn deploy_lines(w: &World) -> Vec<String> {
    log_lines_of(w, &HostKey::linux_arm64(PROJECT))
        .iter()
        .filter_map(|l| l.strip_prefix("deploy ").map(str::to_string))
        .collect()
}

fn cause(w: &World) -> Option<SetupCause> {
    agentspace_hosts::read_run_note(&home(w), &HostKey::linux_arm64(PROJECT)).map(|n| n.cause)
}

fn full() -> SetupCause {
    SetupCause::NoCapacity {
        instance_type: "c9g.4xlarge".to_string(),
        zones: vec!["us-east-2b".to_string()],
    }
}

// ---------------------------------------------------------------- The look and the one start

/// A failed launch seen twice with the stack waiting in one status is started once, with its line and what the
/// person is told right before it, and a deploy that then ends well is as any other. The whole order of the calls.
#[test]
fn a_failed_launch_is_started_once_at_the_second_look() {
    for status in [WAITS, ROLLING] {
        let w = world("look-start", HostState::Ready);
        let say = FakeSay::default();
        let mut aws = Site::new(
            &[WELL, status, status, WELL],
            4,
            vec![
                running(BEFORE),
                unstarted(INTERNAL, FIRST),
                unstarted(INTERNAL, FIRST),
                machine("pending", None, SECOND),
                running(SECOND),
            ],
        );
        aws.on = Box::new(|word| {
            if word == "start-instances" {
                assert_eq!(
                    deploy_lines(&w),
                    ["start-again reason=Server.InternalError: Made up."]
                );
                let told = "progress: AWS could not start the machine (Server.InternalError), so it is started once more...";
                assert_eq!(say.lines().last().unwrap(), told);
            }
            if word == "create-tags" {
                assert_eq!(
                    cause(&w),
                    None,
                    "No note is left of a deploy that ended well"
                );
            }
        });
        let f = run(&w, &aws, &say);
        assert_eq!(f.message, "agentspace: no such instance");
        assert_eq!(
            aws.calls()[..13],
            [
                "stack",
                "look",
                "deploy",
                "look",
                "stack",
                "look",
                "stack",
                "start-instances",
                "look",
                "look",
                "stack",
                "create-tags",
                "machine",
            ]
        );
        assert_eq!(deploy_lines(&w)[1..], ["done"]);
        assert_eq!(cause(&w), Some(SetupCause::Start), "The start step's own");
    }
}

/// **A machine that somebody or something stopped is never started**, nor one that failed before the deploy, one
/// that is not stopped, one whose stack does not wait, and one that only one look saw so. **The log says why, once, of
/// one whose start failed or whose reason is not known**, and nothing of one that was stopped (D253).
#[test]
fn no_other_machine_is_started() {
    let stopped = |code| vec![running(BEFORE), machine("stopped", code, FIRST)];
    let twice = [WELL, WAITS];
    for (what, stacks, machines) in [
        (
            "A person stopped it",
            &twice[..],
            stopped(Some("Client.UserInitiatedShutdown")),
        ),
        (
            "A person sent it to sleep",
            &twice,
            stopped(Some("Client.UserInitiatedHibernate")),
        ),
        (
            "It stopped itself",
            &twice,
            stopped(Some("Client.InstanceInitiatedShutdown")),
        ),
        (
            "AWS stopped it by a schedule",
            &twice,
            stopped(Some("Server.ScheduledStop")),
        ),
        (
            "A code that is not known",
            &twice,
            stopped(Some("Server.Unknown")),
        ),
        ("No reason", &twice, stopped(None)),
        (
            "A start from before",
            &twice,
            vec![unstarted(INTERNAL, FIRST)],
        ),
        (
            "It is being started",
            &twice,
            vec![running(BEFORE), machine("pending", Some(INTERNAL), FIRST)],
        ),
        (
            "It is gone",
            &twice,
            vec![
                running(BEFORE),
                machine("terminated", Some(INTERNAL), FIRST),
            ],
        ),
        (
            "The stack has ended",
            &[WELL, ROLLED],
            vec![running(BEFORE), unstarted(INTERNAL, FIRST)],
        ),
        (
            "The stack cleans up",
            &[WELL, "UPDATE_COMPLETE_CLEANUP_IN_PROGRESS"],
            vec![running(BEFORE), unstarted(INTERNAL, FIRST)],
        ),
        (
            "The stack goes from one status to the other at each look",
            &[WELL, WAITS, ROLLING, WAITS, ROLLING, WAITS, WELL],
            vec![running(BEFORE), unstarted(INTERNAL, FIRST)],
        ),
        (
            "Another start failed at each look",
            &twice,
            vec![
                running(BEFORE),
                unstarted(INTERNAL, FIRST),
                unstarted(INTERNAL, SECOND),
                unstarted(INTERNAL, FIRST),
                unstarted(INTERNAL, SECOND),
                running(SECOND),
            ],
        ),
        (
            "A read failed between each two looks",
            &twice,
            vec![
                running(BEFORE),
                unstarted(INTERNAL, FIRST),
                failed("No answer"),
                unstarted(INTERNAL, FIRST),
                failed("No answer"),
            ],
        ),
        (
            "No baseline",
            &twice,
            vec![failed("No answer"), unstarted(INTERNAL, FIRST)],
        ),
    ] {
        let w = world("look-none", HostState::Ready);
        let aws = Site::new(stacks, 5, machines);
        run(&w, &aws, &FakeSay::default());
        assert_eq!(aws.count("start-instances"), 0, "{what}");
        let why = match what {
            "A code that is not known" => {
                "Server.Unknown: Made up; agentspace does not know this reason of a stop."
            }
            "A start from before" => {
                "Server.InternalError: Made up; That start was before this deploy."
            }
            "The stack has ended" => {
                "Server.InternalError: Made up; Its stack is UPDATE_ROLLBACK_COMPLETE."
            }
            "The stack cleans up" => {
                "Server.InternalError: Made up; Its stack is UPDATE_COMPLETE_CLEANUP_IN_PROGRESS."
            }
            _ => "",
        };
        let mut lines = vec!["done".to_string()];
        if !why.is_empty() {
            lines.insert(0, format!("not-started reason={why}"));
        }
        assert_eq!(deploy_lines(&w), lines, "{what}");
        if what == "No baseline" {
            assert_eq!(aws.count("look"), 1, "With no baseline there is no look");
        }
    }
}

/// A look whose every read fails, and one of a host whose record names no instance, leave the deploy's own
/// result, good or bad, and its cause.
#[test]
fn a_look_changes_nothing_of_the_deploys_result() {
    for has_machine in [true, false] {
        for ends_well in [true, false] {
            let w = world("look-fails", HostState::Ready);
            if !has_machine {
                crate::deploy::change_record(&home(&w), &HostKey::linux_arm64(PROJECT), |r| {
                    r.instance_id.take().is_some()
                })
                .unwrap();
            }
            let mut aws = Site::new(&[WELL], 3, vec![running(BEFORE), failed("No answer")]);
            if !ends_well {
                aws = aws.deploy_fails();
            }
            let f = run(&w, &aws, &FakeSay::default());
            assert_eq!(aws.count("look"), if has_machine { 4 } else { 0 });
            if ends_well {
                assert_eq!(deploy_lines(&w), ["done"]);
            } else {
                assert_eq!(f.message, format!("agentspace: {DEPLOY_FAILED}"));
                assert_eq!(deploy_lines(&w), [format!("failed reason={DEPLOY_FAILED}")]);
                assert_eq!(cause(&w), Some(SetupCause::Deploy));
            }
        }
    }
}

/// The second failure: its line once, no second start however many looks follow, and the note at once, while the
/// stack still waits. A deploy that fails then ends the run with that cause, and one that ends well does not.
#[test]
fn a_second_failed_launch_is_noted_at_once_and_not_started() {
    for (code, want) in [(INTERNAL, start_failed(INTERNAL)), (NO_HOST, full())] {
        for ends_well in [true, false] {
            let w = world("look-second", HostState::Ready);
            let (noted, during) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
            let mut aws = Site::new(
                &[WELL, WAITS],
                7,
                vec![
                    running(BEFORE),
                    unstarted(INTERNAL, FIRST),
                    unstarted(INTERNAL, FIRST),
                    // AWS has not begun the start yet.
                    unstarted(INTERNAL, FIRST),
                    unstarted(code, SECOND),
                ],
            );
            if !ends_well {
                aws = aws.deploy_fails();
            }
            aws.on = Box::new(|word| {
                if ["create-tags", "describe-stack-events"].contains(&word) {
                    noted.borrow_mut().push(cause(&w));
                }
            });
            aws.at_end = Box::new(|| during.borrow_mut().push(cause(&w)));
            run(&w, &aws, &FakeSay::default());
            assert_eq!(aws.count("start-instances"), 1);
            // The baseline, the four that saw something, and none after them.
            assert_eq!(aws.count("look"), 5);
            // It is there while the stack waits, and gone once the deploy has ended well.
            let then = if ends_well { None } else { Some(want.clone()) };
            assert_eq!(*noted.borrow(), [then]);
            assert_eq!(*during.borrow(), [Some(want.clone())]);
            let mut lines = vec![
                format!("start-again reason={INTERNAL}: Made up."),
                format!("start-failed reason={code}: Made up."),
            ];
            if code == NO_HOST {
                lines.push("full type=c9g.4xlarge zone=us-east-2b".to_string());
            }
            if ends_well {
                lines.push("done".to_string());
            } else {
                lines.push(format!("failed reason={DEPLOY_FAILED}"));
                assert_eq!(cause(&w), Some(want.clone()));
            }
            assert_eq!(deploy_lines(&w), lines);
            assert_eq!(record(&w, PROJECT).state, HostState::Ready);
        }
    }
}

/// A start call that AWS refuses has used the one start, and its cause is noted at once: no host free when its
/// text or the machine's own code says so, and the machine's code otherwise.
#[test]
fn a_refused_start_is_not_tried_again() {
    for (code, reply, text, want) in [
        (
            INTERNAL,
            failed(LIMIT_TEXT),
            LIMIT_TEXT,
            start_failed(INTERNAL),
        ),
        (INTERNAL, failed(FULL_TEXT), FULL_TEXT, full()),
        (NO_HOST, failed(LIMIT_TEXT), LIMIT_TEXT, full()),
        (
            INTERNAL,
            Err(AwsError::SignIn),
            "AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.",
            start_failed(INTERNAL),
        ),
    ] {
        let w = world("look-refused", HostState::Creating);
        let mut aws = Site::new(
            &[WELL, WAITS],
            6,
            vec![running(BEFORE), unstarted(code, FIRST)],
        )
        .deploy_fails();
        aws.start = reply;
        aws.on = Box::new(|word| {
            if word == "describe-stack-events" {
                assert!(cause(&w).is_some(), "It is noted while the stack waits");
            }
        });
        run(&w, &aws, &FakeSay::default());
        assert_eq!(aws.count("start-instances"), 1, "{text}");
        let mut lines = vec![
            format!("start-again reason={code}: Made up."),
            format!("start-refused reason={text}"),
        ];
        if want == full() {
            lines.push("full type=c9g.4xlarge zone=us-east-2b".to_string());
        }
        lines.push(format!("failed reason={DEPLOY_FAILED}"));
        assert_eq!(deploy_lines(&w), lines);
        assert_eq!(cause(&w), Some(want), "{text}");
        assert_eq!(record(&w, PROJECT).state, HostState::Failed);
    }
}

/// What AWS says of the stack itself comes before what the look saw: a refusal is the run's cause, and its
/// message says what to do.
#[test]
fn a_refusal_comes_before_a_machine_that_did_not_start() {
    let w = world("look-and-refusal", HostState::Ready);
    let machines = vec![running(BEFORE), unstarted(INTERNAL, FIRST)];
    let mut aws = Site::new(&[WELL, WAITS], 3, machines).deploy_fails();
    aws.start = failed("made up");
    aws.events = failed_twice(DENIED_TEXT, "Made up.");
    let f = run(&w, &aws, &FakeSay::default());
    assert!(f.message.contains("aws-roles -Check"), "{}", f.message);
    assert_eq!(cause(&w), Some(SetupCause::StackRefused));
}

/// After a refused start the looks go on, since AWS can try by itself: a failed launch after it is the second
/// failure, which is told, with the cause it gives, and one that says no host free stays the cause.
#[test]
fn a_failed_launch_after_a_refused_start_is_the_second_failure() {
    for (text, lines, want) in [
        ("made up", vec![], start_failed("Client.InternalError")),
        (
            FULL_TEXT,
            vec!["full type=c9g.4xlarge zone=us-east-2b".to_string()],
            full(),
        ),
    ] {
        let w = world("look-refused-then", HostState::Ready);
        let machines = vec![
            running(BEFORE),
            unstarted(INTERNAL, FIRST),
            unstarted(INTERNAL, FIRST),
            unstarted("Client.InternalError", SECOND),
        ];
        let mut aws = Site::new(&[WELL, WAITS], 6, machines).deploy_fails();
        aws.start = failed(text);
        // The events say so too, and the host is said to be full once at the most.
        aws.events = events(&[
            (false, "UPDATE_FAILED", FULL_TEXT, 2),
            (true, WAITS, "User Initiated", 1),
        ]);
        run(&w, &aws, &FakeSay::default());
        assert_eq!(aws.count("start-instances"), 1);
        let mut all = vec![
            format!("start-again reason={INTERNAL}: Made up."),
            format!("start-refused reason={text}"),
        ];
        all.extend(lines);
        all.push("start-failed reason=Client.InternalError: Made up.".to_string());
        all.push(format!("aws reason={FULL_TEXT}"));
        all.push(format!("failed reason={DEPLOY_FAILED}"));
        assert_eq!(deploy_lines(&w), all);
        assert_eq!(cause(&w), Some(want), "{text}");
    }
}

/// A creation makes no look, even when the host's record names an instance from before.
#[test]
fn a_creation_makes_no_look() {
    let w = with_ca(World::new("look-creation").with_deploy_files()).printable();
    seed(&w, HostState::Ready, |r| {
        r.fingerprint = None;
        r.full_run_at = None;
    });
    let aws = Site::new(
        &[WELL],
        3,
        vec![running(BEFORE), unstarted(INTERNAL, FIRST)],
    );
    aws.stacks.borrow_mut().insert(0, missing());
    run(&w, &aws, &FakeSay::default());
    assert_eq!(
        aws.calls(),
        [
            "stack",
            "get-parameter",
            "stack",
            "deploy-alone",
            "stack",
            "create-tags",
            "machine"
        ]
    );
}

/// A person's `deploy` reads the machine once after the stack has settled.
#[test]
fn a_persons_deploy_reads_the_type_once() {
    let w = world("look-person", HostState::Ready);
    let aws = Site::new(
        &[WELL],
        3,
        vec![running(BEFORE), unstarted(INTERNAL, FIRST)],
    );
    let id = w.run(|seams| {
        let (env, say) = (CaEnv::default(), FakeSay::default());
        crate::deploy::host_stack(&w.ctx, &env, PROJECT, None, &say, &aws, seams)
    });
    assert_eq!(id.unwrap(), ID);
    assert_eq!(
        aws.calls(),
        ["stack", "deploy-alone", "stack", "look", "create-tags"]
    );
}

// ---------------------------------------------------------------- The rollback that is gone on with

/// The rollback goes on: its one call, the reads about 10 seconds apart through the status from before the call,
/// a failed read and the clean-up, and then the deploy as an update of the host as it is.
#[test]
fn a_stuck_stack_is_gone_on_with_and_then_deployed() {
    let w = world("stuck-well", HostState::Ready);
    let say = FakeSay::default();
    let mut aws = Site::new(&[WELL], 1, vec![running(BEFORE)]);
    aws.stacks = RefCell::new(vec![
        Site::stack(STUCK),
        Site::stack(STUCK),
        failed("No answer"),
        Site::stack(ROLLING),
        Site::stack("UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS"),
        Site::stack(ROLLED),
        Site::stack(WELL),
    ]);
    let f = run(&w, &aws, &say);
    assert_eq!(f.message, "agentspace: no such instance");
    assert_eq!(
        aws.calls(),
        [
            "stack",
            "look",
            "continue-update-rollback",
            "stack",
            "look",
            "stack",
            "look",
            "stack",
            "look",
            "stack",
            "look",
            "stack",
            "look",
            "deploy",
            "look",
            "stack",
            "create-tags",
            "machine",
        ]
    );
    assert_eq!(w.clock.now.get(), Duration::from_secs(40));
    let stack = "stack=agentspace-host-example";
    assert_eq!(
        deploy_lines(&w),
        [
            format!("continue {stack}"),
            format!("continued {stack}"),
            "done".to_string()
        ]
    );
    let told = "progress: Going on with the rollback of stack 'agentspace-host-example'...";
    assert_eq!(say.lines().iter().filter(|l| *l == told).count(), 1);
}

/// The record of a run that goes on with a stack is any full run's: `creating` until it ends and `failed` when it
/// fails, or `ready` all along; the instance as it was; and no type, full run or fingerprint from before the first
/// call that changes anything, so that a run killed there is followed by a full one.
#[test]
fn a_run_that_goes_on_with_a_stack_keeps_its_record_as_any_other() {
    for (state, at_the_end) in [
        (HostState::Ready, HostState::Ready),
        (HostState::Creating, HostState::Failed),
        (HostState::Failed, HostState::Failed),
    ] {
        for ends_well in [true, false] {
            let w = World::new("stuck-record").printable();
            seed(&w, state, |r| r.full_run_at = Some(time(-8 * 86_400)));
            let as_run = if state == HostState::Ready {
                HostState::Ready
            } else {
                HostState::Creating
            };
            let stacks = if ends_well {
                [STUCK, ROLLED, WELL]
            } else {
                [STUCK, ROLLING, STUCK]
            };
            let mut aws = Site::new(&stacks, 0, vec![running(BEFORE)]);
            aws.on = Box::new(|word| {
                let r = record(&w, PROJECT);
                assert_eq!(r.state, as_run, "{word}");
                assert_eq!((r.full_run_at, r.fingerprint), (None, None), "{word}");
                if ["continue-update-rollback", "deploy"].contains(&word) {
                    assert_eq!(r.instance_type, None);
                    assert_eq!(r.instance_id.as_deref(), Some(ID));
                }
            });
            run(&w, &aws, &FakeSay::default());
            let r = record(&w, PROJECT);
            assert_eq!((r.state, r.last_success_at), (at_the_end, None));
            assert_eq!(r.instance_id.as_deref(), Some(ID));
            // The start step could not read the machine even if the deploy succeeded.
            assert_eq!(r.instance_type, None);
            assert_eq!(aws.count("deploy"), usize::from(ends_well));
        }
    }
}

/// A run killed at any call of the wait leaves its locks free and a record that the next run goes on from: that
/// run finds the stack as AWS has it by then, and goes on with it when it is still stuck.
#[test]
fn a_run_killed_at_any_call_leaves_a_next_run_that_goes_on() {
    let calls = [
        "stack",
        "look",
        "continue-update-rollback",
        "stack",
        "look",
        "stack",
        "deploy",
        "stack",
    ];
    for kill_at in 1..calls.len() {
        let w = world("stuck-killed", HostState::Ready);
        let made = Cell::new(0);
        let mut aws = Site::new(&[STUCK, ROLLING, ROLLED, WELL], 0, vec![running(BEFORE)]);
        aws.on = Box::new(|word| {
            assert_eq!(word, calls[made.get()]);
            assert!(made.get() != kill_at, "Killed");
            made.set(made.get() + 1);
        });
        catch_unwind(AssertUnwindSafe(|| run(&w, &aws, &FakeSay::default()))).unwrap_err();

        let after = Site::new(&[STUCK, ROLLED, WELL], 0, vec![running(BEFORE)]);
        let f = run(&w, &after, &FakeSay::default());
        assert_eq!(f.message, "agentspace: no such instance", "{kill_at}");
        assert_eq!(after.count("continue-update-rollback"), 1);
        assert_eq!(after.count("deploy"), 1);
        assert_eq!(record(&w, PROJECT).instance_id.as_deref(), Some(ID));
    }
}

/// Each way a rollback that was gone on with fails: its lines, its message and its cause, and no deploy. The
/// second is the reads of the stack after the call.
#[test]
fn a_rollback_that_fails_again_ends_the_run_with_why() {
    let stack = "stack=agentspace-host-example";
    let refused = "agentspace: AWS refused stack 'agentspace-host-example'. Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'.";
    let role = refused.replace(
        "AWS refused stack 'agentspace-host-example'.",
        "The role agentspace-stacks could not be taken for stack 'agentspace-host-example'.",
    );
    let no_host = "agentspace: Stack 'agentspace-host-example' is still UPDATE_ROLLBACK_FAILED, since AWS has no host free for it.";
    let sign_in = agentspace_operator_api::SIGN_IN_MESSAGE;
    let unknown = |why: &str| {
        format!(
            "agentspace: Stack 'agentspace-host-example' was last read as UPDATE_ROLLBACK_IN_PROGRESS, and how its rollback ends is not known: {why} The next run looks again."
        )
    };
    let (offline, hour) = (
        unknown("No answer."),
        unknown("Its rollback did not end in 60 minutes."),
    );
    let unended = |why: &str| vec![format!("unended {stack} reason={why}")];
    let named = "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example/00000000-0000-0000-0000-000000000000";
    let refusal = |why: &str| vec![format!("aws reason={why}"), format!("refused {stack}")];
    let is_stuck = |why: &str| vec![format!("stuck {stack} reason={why}")];
    let again = || vec![Site::stack(ROLLING), Site::stack(STUCK)];
    let ok = || Ok(Value::Null);
    let none = || failed("No events");
    let five = || vec![Site::stack(ROLLING), failed("No answer")];
    for (what, goes_on, stacks, told, lines, message, want, reads) in [
        (
            "AWS's oldest reason",
            ok(),
            again(),
            failed_again("The first."),
            is_stuck("The first."),
            STUCK_MESSAGE,
            SetupCause::StackStuck,
            2,
        ),
        (
            "No reason",
            ok(),
            again(),
            none(),
            is_stuck("AWS gave no reason."),
            STUCK_MESSAGE,
            SetupCause::StackStuck,
            2,
        ),
        (
            "The call's text, with no ID",
            failed(&format!("No such state of {named}")),
            again(),
            none(),
            is_stuck("No such state of agentspace-host-example"),
            STUCK_MESSAGE,
            SetupCause::StackStuck,
            0,
        ),
        (
            "Refused at the call",
            failed(DENIED_TEXT),
            again(),
            none(),
            refusal(DENIED_TEXT),
            refused,
            SetupCause::StackRefused,
            0,
        ),
        (
            "Refused at the call, in words that name the stack",
            failed(&format!("{DENIED_TEXT} on {named}")),
            again(),
            none(),
            refusal(&format!("{DENIED_TEXT} on agentspace-host-example")),
            refused,
            SetupCause::StackRefused,
            0,
        ),
        (
            "Refused in the events",
            ok(),
            again(),
            failed_again(DENIED_TEXT),
            refusal(DENIED_TEXT),
            refused,
            SetupCause::StackRefused,
            2,
        ),
        (
            "No role",
            failed(ROLE_TEXT),
            again(),
            failed_again("Of another call."),
            refusal(ROLE_TEXT),
            &role,
            SetupCause::StackRefused,
            0,
        ),
        (
            "No host free",
            ok(),
            again(),
            failed_again(FULL_TEXT),
            vec![
                format!("aws reason={FULL_TEXT}"),
                "full type=c9g.4xlarge zone=us-east-2b".to_string(),
            ],
            no_host,
            full(),
            2,
        ),
        (
            "The sign-in at the call",
            Err(AwsError::SignIn),
            again(),
            none(),
            vec![],
            sign_in,
            SetupCause::Deploy,
            0,
        ),
        (
            "The sign-in at a read",
            ok(),
            vec![Err(AwsError::SignIn)],
            none(),
            vec![],
            sign_in,
            SetupCause::Deploy,
            1,
        ),
        // Read at 0, 10, ... and 60 seconds.
        (
            "It never moved",
            ok(),
            vec![Site::stack(STUCK)],
            none(),
            is_stuck("AWS gave no reason."),
            STUCK_MESSAGE,
            SetupCause::StackStuck,
            7,
        ),
        (
            "Five reads fail",
            ok(),
            five(),
            none(),
            unended("No answer"),
            &offline,
            SetupCause::Deploy,
            6,
        ),
        (
            "An hour goes by",
            ok(),
            vec![Site::stack(ROLLING)],
            none(),
            unended("Its rollback did not end in 60 minutes."),
            &hour,
            SetupCause::Deploy,
            361,
        ),
    ] {
        let w = world("stuck-fails", HostState::Ready);
        let mut aws = Site::new(&[STUCK], 0, vec![running(BEFORE)]);
        aws.stacks.borrow_mut().extend(stacks);
        aws.goes_on = goes_on;
        aws.events = told;
        let f = run(&w, &aws, &FakeSay::default());
        assert_eq!(f.message, message, "{what}");
        assert_eq!(cause(&w), Some(want), "{what}");
        let mut all = vec![format!("continue {stack}")];
        all.extend(lines);
        all.push(format!(
            "failed reason={}",
            message.strip_prefix("agentspace: ").unwrap()
        ));
        assert_eq!(deploy_lines(&w), all, "{what}");
        assert_eq!(aws.count("stack"), 1 + reads, "{what}");
        assert_eq!(aws.count("continue-update-rollback"), 1, "{what}");
        assert_eq!(aws.count("deploy"), 0, "{what}");
        // An event cannot be of a call that was not made, and says nothing of a rollback that goes on.
        let is_read = ![
            "No role",
            "The sign-in at the call",
            "The sign-in at a read",
            "Five reads fail",
            "An hour goes by",
        ]
        .contains(&what);
        assert_eq!(
            aws.count("describe-stack-events"),
            usize::from(is_read),
            "{what}"
        );
        assert_eq!(record(&w, PROJECT).state, HostState::Ready);
    }
}

/// Four reads in a row that fail are tried again, and one that answers begins the count anew.
#[test]
fn a_read_that_fails_is_tried_again() {
    let w = world("stuck-reads", HostState::Ready);
    let aws = Site::new(&[STUCK], 0, vec![running(BEFORE)]);
    let four = || std::iter::repeat_n(failed("No answer"), 4);
    let mut stacks: Vec<Reply> = four().collect();
    stacks.push(Site::stack(ROLLING));
    stacks.extend(four());
    stacks.extend([Site::stack(ROLLED), Site::stack(WELL)]);
    aws.stacks.borrow_mut().extend(stacks);
    run(&w, &aws, &FakeSay::default());
    assert_eq!(
        deploy_lines(&w)[1..],
        ["continued stack=agentspace-host-example", "done"]
    );
}

/// The machine of a stack that goes on is looked at too, and **its start is the run's one**: the same failed
/// launch in the deploy after it is a second failure, which is not started.
#[test]
fn one_start_is_made_in_a_run_over_a_rollback_and_a_deploy() {
    let w = world("stuck-start", HostState::Ready);
    let stacks = [STUCK, ROLLING, ROLLING, ROLLING, ROLLING, ROLLED, WAITS];
    let third = "2026-12-30T10:10:00+00:00";
    let aws = Site::new(
        &stacks,
        4,
        vec![
            running(BEFORE),
            unstarted(INTERNAL, FIRST),
            unstarted(INTERNAL, FIRST),
            // The deploy's baseline, and then what it leaves.
            running(SECOND),
            unstarted(INTERNAL, third),
        ],
    )
    .deploy_fails();
    run(&w, &aws, &FakeSay::default());
    assert_eq!(aws.count("start-instances"), 1);
    assert_eq!(
        deploy_lines(&w),
        [
            "continue stack=agentspace-host-example".to_string(),
            "start-again reason=Server.InternalError: Made up.".to_string(),
            "continued stack=agentspace-host-example".to_string(),
            "start-failed reason=Server.InternalError: Made up.".to_string(),
            format!("failed reason={DEPLOY_FAILED}"),
        ]
    );
    assert_eq!(cause(&w), Some(start_failed(INTERNAL)));
}

/// A machine that does not start leaves a rollback that is gone on with stuck, but for one that AWS has no host
/// free for, which a later run can cure. One whose rollback ends well after all leaves no cause for the deploy.
#[test]
fn a_rollback_whose_machine_did_not_start_ends_as_the_stack_does() {
    for (code, ends, want) in [
        (INTERNAL, STUCK, SetupCause::StackStuck),
        (NO_HOST, STUCK, full()),
        (INTERNAL, ROLLED, SetupCause::Deploy),
    ] {
        let w = world("stuck-machine", HostState::Ready);
        let machines = vec![running(BEFORE), unstarted(code, FIRST)];
        let stacks = [STUCK, ROLLING, ROLLING, ROLLING, ROLLING, ends];
        let mut aws = Site::new(&stacks, 0, machines).deploy_fails();
        aws.start = failed("made up");
        run(&w, &aws, &FakeSay::default());
        assert_eq!(aws.count("start-instances"), 1);
        assert_eq!(cause(&w), Some(want), "{code} {ends}");
    }
}

/// A world whose `ready` host is at another size than its one lease asks for, `c9g.2xlarge`, so that a run is a
/// resize and a quick start; and the stack as that deploy leaves it.
fn resizing(name: &str) -> (World, Reply) {
    let w = World::new(name).printable();
    seed(&w, HostState::Ready, |r| {
        r.instance_type = Some("c9g.xlarge".to_string());
    });
    let leases = vec![setup_note::pending("l")];
    let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
    std::fs::write(home(&w).join(".agentspace").join("leases.json"), bytes).unwrap();
    let resized = Ok(json!({"Stacks": [{
        "StackStatus": WELL,
        "Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}],
        "Parameters": [{"ParameterKey": "InstanceType", "ParameterValue": "c9g.2xlarge"}]
    }]}));
    (w, resized)
}

/// What a deploy that ended well was failing for is not the cause of the run's second deploy.
#[test]
fn a_deploy_that_ended_well_leaves_no_cause_for_the_next_one() {
    let (w, resized) = resizing("cause-forgotten");
    let machines = vec![running(BEFORE), unstarted(INTERNAL, FIRST)];
    let mut aws = Site::new(&[WELL, WAITS, WAITS], 2, machines);
    aws.start = failed("made up");
    aws.stacks.borrow_mut().extend([resized, Site::stack(WELL)]);
    aws.deploys.borrow_mut().push(failed("boom"));
    run(&w, &aws, &FakeSay::default());
    assert_eq!(aws.count("deploy"), 2);
    let lines = deploy_lines(&w);
    assert!(lines[1].starts_with("start-refused "), "{lines:?}");
    assert_eq!(lines[2], "done type=c9g.2xlarge");
    assert_eq!(cause(&w), Some(SetupCause::Deploy));
}

/// A run goes on with a rollback once: a resize whose quick start failed comes to its deploy a second time, and
/// a stack that is stuck by then is left, with no call.
#[test]
fn a_second_stuck_stack_in_one_run_is_not_gone_on_with() {
    let (w, resized) = resizing("stuck-twice");
    let aws = Site::new(&[STUCK, ROLLED], 0, vec![running(BEFORE)]);
    aws.stacks
        .borrow_mut()
        .extend([resized, Site::stack(STUCK)]);
    let f = run(&w, &aws, &FakeSay::default());
    assert_eq!(f.message, STUCK_MESSAGE);
    assert_eq!(cause(&w), Some(SetupCause::StackStuck));
    assert_eq!(aws.count("continue-update-rollback"), 1);
    assert_eq!(aws.count("deploy"), 1);
    assert_eq!(
        deploy_lines(&w)[3],
        "stuck stack=agentspace-host-example reason=This run has gone on with its rollback once already."
    );
}

/// A person's `deploy` changes nothing of a stuck stack, and says what goes on with it.
#[test]
fn a_persons_deploy_leaves_a_stuck_stack() {
    let w = world("stuck-person", HostState::Ready);
    let before = std::fs::read(w.registry()).unwrap();
    let aws = Site::new(&[STUCK], 0, vec![running(BEFORE)]);
    let f = w
        .run(|seams| {
            let (env, say) = (CaEnv::default(), FakeSay::default());
            crate::deploy::host_stack(&w.ctx, &env, PROJECT, None, &say, &aws, seams)
        })
        .unwrap_err();
    assert_eq!(aws.calls(), ["stack"]);
    assert!(f.message.contains("which no update can start from"));
    assert!(f.message.ends_with(
        " A lease on the host, or 'agentspace-operator provision -Host example', goes on with it."
    ));
    assert!(!f.message.contains("delete-stack"));
    assert_eq!(std::fs::read(w.registry()).unwrap(), before);
}

/// An update whose rollback failed too is `no-capacity` when the rollback failed for want of a free host,
/// whatever the update itself failed for, and stays the step's for anything else.
#[test]
fn an_update_whose_rollback_failed_for_want_of_a_host_is_no_capacity() {
    for (update, rollback, want) in [
        (FULL_TEXT, FULL_TEXT, full()),
        (LIMIT_TEXT, FULL_TEXT, full()),
        (FULL_TEXT, "Made up.", SetupCause::Deploy),
        (LIMIT_TEXT, "Made up.", SetupCause::Deploy),
    ] {
        let w = world("rollback-full", HostState::Ready);
        let mut aws = Site::new(&[WELL], 0, vec![running(BEFORE)]).deploy_fails();
        aws.events = failed_twice(update, rollback);
        let f = run(&w, &aws, &FakeSay::default());
        assert_eq!(f.message, format!("agentspace: {DEPLOY_FAILED}"));
        assert_eq!(cause(&w), Some(want), "{update} {rollback}");
        assert_eq!(deploy_lines(&w)[0], format!("aws reason={update}"));
    }
}

/// What fails after a deploy that ended well is not the machine's, which had not started for a while.
#[test]
fn a_read_that_fails_after_a_good_deploy_is_the_steps_own() {
    let w = world("look-read-after", HostState::Ready);
    let machines = vec![running(BEFORE), unstarted(INTERNAL, FIRST)];
    let mut aws = Site::new(&[WELL, WAITS, WAITS], 2, machines);
    aws.start = failed("made up");
    aws.stacks.borrow_mut().push(failed("Rate exceeded"));
    let f = run(&w, &aws, &FakeSay::default());
    assert_eq!(f.message, "agentspace: Rate exceeded");
    assert_eq!(cause(&w), Some(SetupCause::Deploy));
}

/// Once an update's rollback has begun, the machine is started only with its old type back: until then AWS is about
/// to change it, which it cannot do to one that runs. A rollback that is gone on with has no such rule, since its
/// machine can have had either type.
#[test]
fn a_machine_is_not_started_before_a_rollback_has_put_its_type_back() {
    let of_type = |reply: Reply, instance_type: &str| {
        let mut answer = reply.unwrap();
        answer["Reservations"][0]["Instances"][0]["InstanceType"] = json!(instance_type);
        Ok(answer)
    };
    let (small, large) = ("c9g.xlarge", "c9g.2xlarge");
    for (what, stacks, then, starts) in [
        ("The type of the update", &[WELL, ROLLING][..], large, 0),
        ("The old type", &[WELL, ROLLING], small, 1),
        ("The update itself", &[WELL, WAITS], large, 1),
        (
            "Gone on with",
            &[STUCK, ROLLING, ROLLING, ROLLING, ROLLING, STUCK],
            large,
            1,
        ),
    ] {
        let machines = vec![
            of_type(running(BEFORE), small),
            of_type(unstarted(INTERNAL, FIRST), then),
        ];
        let aws = Site::new(stacks, 3, machines);
        let w = world("look-type", HostState::Ready);
        run(&w, &aws, &FakeSay::default());
        assert_eq!(aws.count("start-instances"), starts, "{what}");
        let left = deploy_lines(&w).iter().any(|l| {
            l == "not-started reason=Server.InternalError: Made up; AWS has yet to put its old type back."
        });
        assert_eq!(left, starts == 0, "{what}");
    }
}

/// A run that finds the last one's change still under way keeps the reason AWS gave, since it knows nothing newer;
/// and every other cause of the last run is its own.
#[test]
fn a_run_that_finds_the_change_still_under_way_keeps_why_the_machine_did_not_start() {
    let key = HostKey::linux_arm64(PROJECT);
    for (last, status, want) in [
        (Some(start_failed(INTERNAL)), WAITS, start_failed(INTERNAL)),
        (Some(full()), ROLLING, full()),
        (Some(SetupCause::StackStuck), WAITS, SetupCause::Deploy),
        (None, WAITS, SetupCause::Deploy),
        (
            Some(start_failed(INTERNAL)),
            "CREATE_IN_PROGRESS",
            SetupCause::Deploy,
        ),
        (
            Some(start_failed(INTERNAL)),
            "ROLLBACK_COMPLETE",
            SetupCause::Deploy,
        ),
    ] {
        let w = world("last-cause", HostState::Ready);
        if let Some(last) = last {
            std::fs::create_dir_all(agentspace_hosts::host_dir_keyed(&home(&w), &key)).unwrap();
            agentspace_hosts::write_run_note(&home(&w), &key, last, 1_795_075_954).unwrap();
        }
        let aws = Site::new(&[status], 0, vec![running(BEFORE)]);
        let f = run(&w, &aws, &FakeSay::default());
        if status == "ROLLBACK_COMPLETE" {
            // The stand-in gives no stack ID. No previous machine failure authorizes removal.
            assert!(
                f.message
                    .contains("The stack's identity could not be read.")
            );
        } else {
            assert!(f.message.contains(status), "{}", f.message);
        }
        assert_eq!(cause(&w), Some(want), "{status}");
    }
}

/// The type that an update whose rollback failed has no host for is the machine's own by then, and not the one that
/// the update asked for.
#[test]
fn an_update_whose_rollback_failed_names_the_machines_own_type() {
    let (w, _) = resizing("rollback-type");
    let mut aws = Site::new(&[WELL], 0, vec![running(BEFORE)]).deploy_fails();
    aws.events = failed_twice(FULL_TEXT, FULL_TEXT);
    run(&w, &aws, &FakeSay::default());
    let lines = deploy_lines(&w);
    assert!(
        lines.contains(&"full type=c9g.4xlarge zone=us-east-2b".to_string()),
        "{lines:?}"
    );
    assert!(
        lines
            .last()
            .unwrap()
            .starts_with("failed type=c9g.2xlarge "),
        "{lines:?}"
    );
    assert_eq!(cause(&w), Some(full()));
}
