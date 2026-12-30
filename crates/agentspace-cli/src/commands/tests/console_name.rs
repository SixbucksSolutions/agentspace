//! The name a `ready` `create` gives its host in the console, against a stand-in for the AWS CLI in a
//! throwaway folder (docs/operator.md, "The host's name in the EC2 console"; lease-api.md, `create`,
//! Output and Messages; D210; E1.15-T02-S14, #0585).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. What the tags hold and the
//! call's bound are the EC2 driver's, in agentspace-driver-ec2/tests/console_name.rs. The driver here is
//! a fake named `ec2`, which answers its own sign-in check, so the only call of the AWS CLI a command
//! can make is the one that names its host.

use super::wait::{lock_is_free, run_waiting_on};
use super::*;
use aws_stand_in::{AwsStandIn, EXPIRED};

const CREATE: [&str; 10] = [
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
];

/// The made-up instance of `demo`'s host.
const INSTANCE: &str = "i-0123456789abcdef0";

/// The call's arguments for `demo`'s host in us-east-2.
const CALL: [&str; 11] = [
    "ec2",
    "create-tags",
    "--region",
    "us-east-2",
    "--output",
    "json",
    "--resources",
    INSTANCE,
    "--tags",
    "Key=Name,Value=agentspace - project: demo - Linux/arm64 - architect",
    "Key=agentspace,Value=true",
];

/// The one warning line, with its line feed.
fn warning(why: &str) -> String {
    format!(
        "agentspace lease create: warning: The lease is ready, but its host's name in the console \
         could not be set: {why}. The next lease made ready on that host sets it.\n"
    )
}

/// A world where `demo` is listed and has a host, whose record holds `more` after its stack.
fn known_with(more: &str) -> Env {
    let env = Env::new();
    let dir = env.dir.path().join(".agentspace");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("projects.json"),
        r#"{"version":0,"projects":[{"name":"demo","approved":"2026-11-20"}]}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("hosts.json"),
        format!(
            r#"{{"version":0,"hosts":[{{"project":"demo",{more}"stack":"agentspace-host-demo","state":"ready","instance_id":"{INSTANCE}"}}]}}"#
        ),
    )
    .unwrap();
    env
}

fn known() -> Env {
    known_with("")
}

/// A fake EC2 driver, which writes the alias file of the lease `ID_B` when it places one `ready`, as
/// the real one does, so the project's stable alias has a file to copy.
fn ec2(env: &Env, log: &Log) -> Fake {
    let mut fake = Fake::new("ec2", log);
    let aliases = env.dir.path().join(".ssh").join("agentspace.d");
    fake.on_place = Box::new(move || {
        let alias = format!("agentspace-demo-{}", &ID_B[..8]);
        std::fs::create_dir_all(&aliases).unwrap();
        std::fs::write(
            aliases.join(&alias),
            format!(
                "# agentspace lease {ID_B}; Written by agentspace. Do not edit.\nHost {alias}\n  \
                 User ubuntu\n"
            ),
        )
        .unwrap();
    });
    fake
}

/// What a command found, and what had been done by each time it looked for the AWS CLI.
struct Ran {
    out: Outcome,
    looks: Vec<Look>,
}

/// The moment a command looks for the AWS CLI, which is just before it starts it.
#[derive(Debug, PartialEq, Eq)]
struct Look {
    lock_is_free: bool,
    recorded: Vec<String>,
    stable_alias: bool,
}

/// Runs `line` with `fake` as its one driver.
fn run(env: &Env, line: &[&str], fake: Fake) -> Ran {
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let looks = RefCell::new(Vec::new());
    let var = |name: &str| {
        if name == AWS_VAR {
            looks.borrow_mut().push(Look {
                lock_is_free: lock_is_free(&env.state_dir()),
                recorded: env.records().into_iter().map(|r| r.state).collect(),
                stable_alias: env
                    .dir
                    .path()
                    .join(".ssh")
                    .join("agentspace.d")
                    .join("agentspace-project.demo")
                    .is_file(),
            });
        }
        env.vars.get(name).cloned()
    };
    let now = || NOW;
    let new_id = || ID_B.to_owned();
    let world = World {
        var: &var,
        cwd: Some(env.dir.path()),
        own_exe: &env.own_exe,
        now: &now,
        sleep: &|_: std::time::Duration| {},
        reach_bound: env.reach_bound,
        new_id: &new_id,
        drivers: &drivers,
        token: &crate::commands::NoTokenStep,
        talk: &env.talk,
    };
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    let out = execute_in(&args, &world);
    Ran {
        out,
        looks: looks.into_inner(),
    }
}

/// Names `aws` as the AWS CLI of this world's commands.
fn with_aws(mut env: Env, aws: &AwsStandIn) -> Env {
    env.vars.insert(AWS_VAR.to_owned(), aws.value());
    env
}

fn stderr_of(out: &Outcome) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// A `create` whose lease is `ready` makes the one call and says nothing of it.
#[test]
fn a_ready_create_names_its_host_by_one_call_and_says_nothing() {
    let env = known();
    let aws = AwsStandIn::works(&env.dir.path().join("aws"));
    let env = with_aws(env, &aws);
    let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
    assert_eq!(doc(&ran.out)["state"], "ready");
    assert_eq!(stderr_of(&ran.out), "");
    assert_eq!(aws.starts(), 1);
    assert_eq!(aws.args(), CALL);
}

/// The call with the hostname and any following label as its last part.
fn call_for(last: &str) -> Vec<String> {
    CALL.iter().map(|a| a.replace("architect", last)).collect()
}

/// D210 Y9: a `ready` `create` names its host by its own label, a ticket or a keyword, which is in the
/// record by the time the call is made. With none, an older lease's label that is still live names it.
#[test]
fn a_ready_create_names_its_host_by_the_label() {
    for (label, before, last) in [
        (Some("0553"), None, "architect - #0553"),
        (Some("Security_Test"), None, "architect - Security_Test"),
        (Some("0553"), Some("architect"), "architect - #0553"),
        (None, Some("architect"), "architect - architect"),
        (None, None, "architect"),
    ] {
        let env = known();
        if let Some(before) = before {
            let mut older = record(ID_A, "ready", Some("ec2"));
            older.label = Some(before.to_owned());
            env.put(vec![older]);
        }
        let aws = AwsStandIn::works(&env.dir.path().join("aws"));
        let env = with_aws(env, &aws);
        let mut line = CREATE.to_vec();
        line.extend(label.iter().flat_map(|l| ["--label", l]));
        let ran = run(&env, &line, ec2(&env, &Log::default()));
        assert_eq!(doc(&ran.out)["state"], "ready");
        assert_eq!(stderr_of(&ran.out), "");
        assert_eq!(aws.starts(), 1);
        assert_eq!(aws.args(), call_for(last), "{label:?} {before:?}");
    }
}

/// D248 and D259 H8. The project override and label each come from the newest lease
/// that says it, though the host's instance is its own project's as before.
#[test]
fn a_ready_create_names_its_host_by_whom_it_is_for() {
    const NAME: &str = "Key=Name,Value=agentspace - project: agentspace - Linux/arm64 - ";
    for (given, older, last) in [
        (
            &["--for", "agentspace", "--label", "0660-win-11"][..],
            None,
            "architect - #0660-win-11",
        ),
        (&["--for", "Agentspace"][..], None, "architect"),
        // An older lease's is kept when the new one says nothing of it.
        (
            &["--label", "0660-win-11"][..],
            Some("agentspace"),
            "architect - #0660-win-11",
        ),
        (&["--for", "agentspace"][..], Some("swimcoach"), "architect"),
    ] {
        let env = known();
        if let Some(older) = older {
            let mut lease = record(ID_A, "ready", Some("ec2"));
            lease.for_project = Some(older.to_owned());
            env.put(vec![lease]);
        }
        let aws = AwsStandIn::works(&env.dir.path().join("aws"));
        let env = with_aws(env, &aws);
        let ran = run(
            &env,
            &[&CREATE[..], given].concat(),
            ec2(&env, &Log::default()),
        );
        assert_eq!(doc(&ran.out)["state"], "ready");
        assert_eq!(stderr_of(&ran.out), "");
        let want: Vec<String> = CALL
            .iter()
            .map(|a| match a.starts_with("Key=Name,") {
                true => format!("{NAME}{last}"),
                false => (*a).to_owned(),
            })
            .collect();
        assert_eq!(aws.args(), want, "{given:?} {older:?}");
    }
}

/// It is made once the lease is recorded, the stable alias is written and the lease state lock is let
/// go: the call can take seconds, and another command MUST NOT wait on it.
#[test]
fn the_call_is_made_after_the_record_and_the_stable_alias_with_the_lock_let_go() {
    let env = known();
    let aws = AwsStandIn::works(&env.dir.path().join("aws"));
    let env = with_aws(env, &aws);
    let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
    assert_eq!(ran.out.exit_code, 0);
    assert_eq!(
        ran.looks,
        [Look {
            lock_is_free: true,
            recorded: vec!["ready".to_owned()],
            stable_alias: true,
        }]
    );
}

/// The call names the region of the host's record.
#[test]
fn a_ready_create_names_a_host_in_the_hosts_own_region() {
    let env = known_with(r#""region":"us-east-1","#);
    let aws = AwsStandIn::works(&env.dir.path().join("aws"));
    let env = with_aws(env, &aws);
    let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
    assert_eq!(ran.out.exit_code, 0);
    let mut want = CALL;
    want[3] = "us-east-1";
    assert_eq!(aws.args(), want);
}

/// A call that fails leaves the exit code, the document and the record as they are without it, and is
/// one line that holds nothing AWS said and no instance.
#[test]
fn a_call_that_fails_fails_no_create_and_is_one_warning() {
    let refused = format!(
        "An error occurred (UnauthorizedOperation) when calling the CreateTags operation: not \
         authorized on {INSTANCE}\n"
    );
    let clear = {
        let env = known();
        let aws = AwsStandIn::works(&env.dir.path().join("aws"));
        let env = with_aws(env, &aws);
        let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
        (ran.out.exit_code, ran.out.stdout, env.records())
    };
    for (code, say, why) in [
        (254, refused.as_str(), "the call that sets it was refused"),
        (255, EXPIRED, "the sign-in has expired"),
    ] {
        let env = known();
        let aws = AwsStandIn::failing(&env.dir.path().join("aws"), code, say);
        let env = with_aws(env, &aws);
        let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
        assert_eq!(stderr_of(&ran.out), warning(why));
        assert_eq!(aws.starts(), 1, "No second try");
        assert!(
            (ran.out.exit_code, ran.out.stdout, env.records()) == clear,
            "{why}: the result is not the same"
        );
    }
}

/// A program that is not there, and a host whose instance the registry does not have, are the same one
/// line, the second with no call at all.
#[test]
fn a_call_that_cannot_be_made_is_one_warning() {
    let mut env = known();
    let nothing = env.dir.path().join("no-such-aws");
    env.vars
        .insert(AWS_VAR.to_owned(), nothing.into_os_string());
    let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
    assert_eq!(doc(&ran.out)["state"], "ready");
    assert_eq!(
        stderr_of(&ran.out),
        warning("the program that sets it could not be started")
    );

    // This world's AWS CLI is the tripwire, which fails the test when it is started.
    let env = Env::new();
    let ran = run(&env, &CREATE, ec2(&env, &Log::default()));
    assert_eq!(doc(&ran.out)["state"], "ready");
    assert_eq!(stderr_of(&ran.out), warning("the host is not known"));
    assert_eq!(ran.looks, []);
}

/// No other command makes the call, nor a `create` whose lease is not `ready`: each runs with the
/// tripwire as its AWS CLI.
#[test]
fn a_create_that_is_not_ready_and_every_other_command_make_no_call() {
    let unsatisfiable = Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "no_capacity",
            message: "No capacity can be found for project 'demo'.".to_owned(),
        }],
    };
    for (line, placed, state) in [
        (&CREATE[..], Some(Placed::Pending), "pending"),
        (&CREATE[..], Some(unsatisfiable), "unsatisfiable"),
        (&["lease", "renew", ID_A][..], None, "ready"),
        (&["lease", "touch", ID_A][..], None, "ready"),
        (&["lease", "get", ID_A][..], None, "ready"),
        (&["lease", "release", ID_A][..], None, "released"),
    ] {
        let mut env = known();
        env.quiet_ssh();
        env.put(vec![record(ID_A, "ready", Some("ec2"))]);
        let log = Log::default();
        let mut fake = Fake::new("ec2", &log);
        if let Some(placed) = placed {
            fake.placed = placed;
        }
        let ran = run(&env, line, fake);
        assert_eq!(doc(&ran.out)["state"], state, "{line:?}");
        assert_eq!(ran.looks, [], "{line:?}");
        assert!(
            !stderr_of(&ran.out).contains("console"),
            "{line:?}: a warning"
        );
    }
}

/// A `create --wait` whose lease a provisioning run makes `ready` makes no call: the run names the host.
#[test]
fn a_create_that_waits_for_a_run_leaves_the_naming_to_the_run() {
    let env = known();
    let mut fake = Fake::new("ec2", &Log::default());
    fake.placed = Placed::Pending;
    let state = env.state_dir();
    let checks = Cell::new(0);
    fake.on_sign_in = Box::new(move || {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            let mut file = agentspace_state::read(&state).unwrap();
            for r in &mut file.leases {
                *r = record(&r.id, "ready", Some("ec2"));
            }
            std::fs::write(state.join("leases.json"), serialize(&file).unwrap()).unwrap();
        }
        SignIn::Works
    });
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let clock = Rc::new(Cell::new(NOW));
    let line = [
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
        "--wait",
    ];
    let w = run_waiting_on(&clock, &env, &line, &drivers, &[ID_B], &[]);
    assert_eq!(doc(&w.out)["state"], "ready");
    assert_eq!(env.aws_tripwire.starts(), 0);
}

/// A lease of another driver has no host in the console.
#[test]
fn a_ready_create_of_another_driver_makes_no_call() {
    let env = known();
    let ran = run(&env, &CREATE, Fake::new("fake", &Log::default()));
    assert_eq!(doc(&ran.out)["state"], "ready");
    assert_eq!((ran.looks, stderr_of(&ran.out)), (vec![], String::new()));
}

include!("named_host_console_name.rs");
