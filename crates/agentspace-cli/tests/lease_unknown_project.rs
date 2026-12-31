//! The built program's `create` for a project agentspace does not know, with the build's own EC2
//! driver, in throwaway homes (lease-api.md, The project check, Exit codes and errors and Messages;
//! driver.md, check_project and Where it places a lease; D191 U1 to U4; E1.13-T01-S07, #0515).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The rest of the rule is checked
//! in process, in src/commands/tests/known_project.rs, and the driver's own check in
//! agentspace-driver-ec2/src/host.rs. Each test names the plant it MUST fail on, `up1` to `up9`
//! (conformance/lease-cli/plants/README.md), or says that none is meant for it.
//!
//! **Every run here MUST name its stand-in for the AWS CLI**, a tripwire where no call is allowed, and
//! none can start a provisioning run: the provisioning program each names does not exist, so a
//! `create` that wanted one would say so.

mod common;

use common::aws_stand_in::{AWS_VAR, AwsStandIn, AwsTripwire};
use common::{MSG_NO_CA, Run, args, command, naming_all, run_command};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The one error document, byte for byte.
const REFUSAL: &str = "{\"code\":\"unknown_project\",\"message\":\"Project 'demo' is not known to \
     agentspace. No lease was made. Check the name, or create the project with 'agentspace project \
     create demo', then run this command again.\",\"field\":\"project\"}\n";

/// The `no_capacity` message of a listed project whose platform is not approved, unchanged by v1.13.
const NOT_APPROVED: &str = "No capacity can be found for project 'demo' on platform 'linux/arm64': \
     it has no host 'architect' there and is not approved for that platform on agentspace's project list.";

/// One released lease of another project, as the state file holds it.
const LEASES: &str = r#"{"version":0,"leases":[{"id":"0b9f1c52-7d1e-4a8f-9c55-3e1a2b4c5d6e","project":"another","state":"released","platform":"linux/arm64","profile":"agent-linux","size":"m","ttl_seconds":3600,"created_at":"2026-11-21T08:00:00Z","expires_at":"2026-11-21T09:00:00Z","released_at":"2026-11-21T08:30:00Z","driver":"ec2"}]}"#;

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

/// `create --project demo` and then `rest`, with the platform and the size named where it names none.
fn create<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    [&CREATE[..6], &naming_all(rest)].concat()
}

/// A throwaway folder that holds a home, its stand-ins and its plans, each apart from the others.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        let home = Home(tempfile::tempdir().expect("A throwaway home can be made"));
        fs::create_dir_all(home.home()).expect("The home can be made");
        home
    }

    fn home(&self) -> PathBuf {
        self.0.path().join("home")
    }

    fn dot(&self) -> PathBuf {
        self.home().join(".agentspace")
    }

    fn beside(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::create_dir_all(self.dot()).unwrap();
        fs::write(self.dot().join(name), text).unwrap();
    }

    /// Lists `demo` for these platforms, or with no `platforms` member for none.
    fn list(&self, name: &str, platforms: &[&str]) {
        let approvals: Vec<String> = platforms
            .iter()
            .map(|p| format!(r#"{{"platform":"{p}","approved":"2026-11-26"}}"#))
            .collect();
        let member = if platforms.is_empty() {
            String::new()
        } else {
            format!(r#","platforms":[{}]"#, approvals.join(","))
        };
        self.write(
            "projects.json",
            &format!(
                r#"{{"version":0,"projects":[{{"name":"{name}","approved":"2026-11-20"{member}}}]}}"#
            ),
        );
    }

    /// One host of `demo`, on linux/amd64 or else on linux/arm64, in `state`.
    fn host(&self, amd64: bool, state: &str) {
        let (platform, stack) = if amd64 {
            (
                r#""platform":"linux/amd64","#,
                "agentspace-linux-amd64-host-demo",
            )
        } else {
            ("", "agentspace-host-demo")
        };
        self.write(
            "hosts.json",
            &format!(
                r#"{{"version":0,"hosts":[{{"project":"demo",{platform}"stack":"{stack}","state":"{state}"}}]}}"#
            ),
        );
    }

    fn run(&self, line: &[&str], aws: OsString) -> Run {
        let mut cmd = command(&args(line));
        cmd.env("USERPROFILE", self.home())
            .env("HOME", self.home())
            .env(AWS_VAR, aws)
            .env(
                "AGENTSPACE_PROVISION_CMD",
                self.beside("no-such-provisioner"),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        run_command(cmd)
    }

    /// Every file and folder under the home, with each file's bytes. A file that cannot be read has
    /// words in their place, the same before and after: on Windows a lock that is held is one.
    fn tree(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.home()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).expect("The home can be read") {
                let path = entry.expect("An entry can be read").path();
                if path.is_dir() {
                    found.insert(path.clone(), None);
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path);
                    found.insert(
                        path,
                        Some(bytes.unwrap_or_else(|_| b"(unreadable)".to_vec())),
                    );
                }
            }
        }
        found
    }
}

#[track_caller]
fn assert_refused(run: &Run, what: &str) {
    assert_eq!(String::from_utf8_lossy(&run.stderr), REFUSAL, "{what}");
    assert_eq!(run.status, Some(3), "{what}");
    assert!(run.stdout.is_empty(), "{what}: nothing on stdout");
}

/// Runs `line` in `home`, and shows the whole outcome of an unknown project: the exact document and
/// exit code, no AWS call, and every file under the home, the lease state file and the OpenSSH folder
/// included, as it was, with none made.
#[track_caller]
fn assert_leaves_nothing(home: &Home, line: &[&str], what: &str) {
    let before = home.tree();
    let aws = AwsTripwire::new(&home.beside(&format!("aws-{}", what.replace(' ', "-"))));
    let run = home.run(line, aws.value());
    assert_refused(&run, what);
    assert_eq!(aws.starts(), 0, "{what}: the AWS CLI was started");
    assert!(
        home.tree() == before,
        "{what}: a file was made, changed or removed"
    );
}

/// The error of a run that failed: its code and its message.
#[track_caller]
fn error_of(run: &Run) -> (String, String) {
    assert!(run.stdout.is_empty());
    let doc: Value = serde_json::from_slice(&run.stderr).expect("One error document");
    let text = |k: &str| doc[k].as_str().unwrap_or_default().to_owned();
    (text("code"), text("message"))
}

/// The lines that ask for a project agentspace does not know, each with its name: plain, waiting, on
/// each other platform, for what agentspace does not support, and with a plan that fits and one that
/// no size holds.
fn lines(home: &Home) -> Vec<(&'static str, Vec<String>)> {
    let plan = |name: &str, agents: usize| {
        let list: Vec<Value> = (0..agents)
            .map(
                |i| serde_json::json!({"name": format!("a{i}"), "model": "Opus", "effort": "high"}),
            )
            .collect();
        let doc = serde_json::json!({"turns": [{"name": "T01", "stories": [{"name": "S01", "subagents": list}]}]});
        let path = home.beside(name);
        fs::write(&path, doc.to_string()).unwrap();
        path.to_str().expect("The temp folder is text").to_owned()
    };
    let (fits, large) = (plan("fits.json", 3), plan("large.json", 32));
    [
        ("plain", vec![]),
        ("wait", vec!["--wait"]),
        ("windows", vec!["--platform", "windows/amd64"]),
        ("platform", vec!["--platform", "windows/arm64"]),
        ("profile", vec!["--profile", "agent-other"]),
        ("size", vec!["--size", "xxl"]),
        ("plan that fits", vec!["--plan", &fits]),
        ("plan too large", vec!["--plan", &large]),
    ]
    .into_iter()
    .map(|(name, rest)| (name, create(&rest).into_iter().map(str::to_owned).collect()))
    .collect()
}

/// With no `.agentspace` at all, nothing is made: the home is empty after it. Plants up1, up2, up3
/// (which starts the AWS CLI), up8 and up9 (which makes the state folder).
#[test]
fn an_unknown_project_leaves_an_empty_home_empty() {
    let home = Home::new();
    for (name, line) in lines(&home) {
        let line: Vec<&str> = line.iter().map(String::as_str).collect();
        assert_leaves_nothing(&home, &line, name);
        assert_eq!(fs::read_dir(home.home()).unwrap().count(), 0, "{name}");
    }
}

/// With records, a list that names another project, a host of `demo` on another platform and an
/// OpenSSH folder of the person's own, every file stays byte for byte. Plants up1, up2, up3, up5, up8
/// and up9.
#[test]
fn an_unknown_project_leaves_every_file_as_it_was() {
    let home = Home::new();
    home.write("leases.json", LEASES);
    home.list("another", &[]);
    home.host(true, "ready");
    fs::create_dir_all(home.home().join(".ssh").join("agentspace.d")).unwrap();
    fs::write(home.home().join(".ssh").join("config"), b"Host mine\n").unwrap();
    for (name, line) in lines(&home) {
        let line: Vec<&str> = line.iter().map(String::as_str).collect();
        assert_leaves_nothing(&home, &line, name);
    }
}

/// An unknown project is said so before an expired sign-in, which is never asked about. Plant up3.
#[test]
fn an_unknown_project_is_reported_before_an_expired_sign_in() {
    let home = Home::new();
    let aws = AwsStandIn::expired(&home.beside("aws"));
    assert_refused(&home.run(&CREATE, aws.value()), "an expired sign-in");
    assert_eq!(aws.starts(), 0);
}

/// Another command holds the lease state lock, for which `create` waits 30 seconds: the error comes at
/// once, with a sign-in that works, and no file is made or changed. Plant up9.
#[test]
fn an_unknown_project_never_waits_for_the_lease_state_lock() {
    let home = Home::new();
    home.write("leases.json", LEASES);
    let held = agentspace_state::lock(&home.dot()).unwrap();
    let before = home.tree();
    let aws = AwsStandIn::works(&home.beside("aws"));
    let begun = Instant::now();
    let run = home.run(&CREATE, aws.value());
    let took = begun.elapsed();
    let after = home.tree();
    drop(held);
    assert_refused(&run, "the lock is held");
    assert!(after == before, "A file was made, changed or removed");
    assert!(took < Duration::from_secs(15), "It took {took:?}");
}

/// The host passes the project check (plant up4). A damaged list fails the later
/// limit check, while a missing list supplies defaults and placement reaches the CA.
#[test]
fn a_known_host_passes_the_project_check_but_needs_readable_limits() {
    for state in ["ready", "creating", "failed"] {
        for list in [None, Some("not json")] {
            let home = Home::new();
            home.host(false, state);
            if let Some(text) = list {
                home.write("projects.json", text);
            }
            let aws = AwsStandIn::works(&home.beside("aws"));
            let run = home.run(&CREATE, aws.value());
            assert_eq!(
                error_of(&run),
                (
                    "internal".to_owned(),
                    if list.is_some() {
                        "agentspace lease create failed: The lease's host could not be looked up: agentspace's project list is not valid. Nothing was recorded.".to_owned()
                    } else {
                        MSG_NO_CA.to_owned()
                    }
                ),
                "{state} {list:?}"
            );
            assert_eq!(aws.starts(), 1, "{state} {list:?}: the sign-in is checked");
        }
    }
}

/// A listed project goes on as before: to the certificate authority on a platform its entry approves,
/// and on another to an `unsatisfiable` lease, exit 0, with `no_capacity` and its message unchanged,
/// which is recorded. Plant up7 for the second.
#[test]
fn a_listed_project_is_answered_as_before() {
    let home = Home::new();
    home.list("demo", &[]);
    let aws = AwsStandIn::works(&home.beside("aws"));
    let run = home.run(&CREATE, aws.value());
    assert_eq!(
        error_of(&run),
        ("internal".to_owned(), MSG_NO_CA.to_owned())
    );

    let home = Home::new();
    home.list("demo", &["linux/amd64"]);
    let aws = AwsStandIn::works(&home.beside("aws"));
    let run = home.run(&CREATE, aws.value());
    assert_eq!(run.status, Some(0));
    assert!(run.stderr.is_empty());
    let doc: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(doc["state"], "unsatisfiable");
    assert_eq!(
        doc["reasons"],
        serde_json::json!([{"code": "no_capacity", "message": NOT_APPROVED}])
    );
    assert_eq!(aws.starts(), 1);
    let records = fs::read_to_string(home.dot().join("leases.json")).unwrap();
    let records: Value = serde_json::from_str(&records).unwrap();
    assert_eq!(records["leases"][0]["id"], doc["id"], "It is recorded");
}

/// A list or a registry that cannot be read or is not valid is `internal`, from the place, as before,
/// and with an expired sign-in `sign_in_expired`: never an unknown project. Plant up6.
#[test]
fn a_file_that_cannot_be_read_never_makes_a_project_unknown() {
    for (name, whose) in [
        ("projects.json", "project list is"),
        ("hosts.json", "host records are"),
    ] {
        for folder in [false, true] {
            let home = Home::new();
            let why = if folder {
                fs::create_dir_all(home.dot().join(name)).unwrap();
                format!("{} could not be read", whose.rsplit_once(' ').unwrap().0)
            } else {
                home.write(name, "{}");
                format!("{whose} not valid")
            };
            let expired = AwsStandIn::expired(&home.beside("expired"));
            let run = home.run(&CREATE, expired.value());
            assert_eq!(error_of(&run).0, "sign_in_expired", "{name} {folder}");
            let works = AwsStandIn::works(&home.beside("works"));
            let run = home.run(&CREATE, works.value());
            assert_eq!(
                error_of(&run),
                (
                    "internal".to_owned(),
                    format!(
                        "agentspace lease create failed: The lease's host could not be looked up: \
                         agentspace's {why}. Nothing was recorded."
                    )
                ),
                "{name} {folder}"
            );
            assert_eq!(run.status, Some(1), "{name} {folder}");
            assert!(!home.dot().join("leases.json").exists(), "{name} {folder}");
        }
    }
}

/// With the state folder named and no home, there is no list to read, so the check is not sure, and
/// the failure is the one it was: no home. (no plant: up6 is about files.)
#[test]
fn with_no_home_the_failure_is_the_missing_home() {
    let home = Home::new();
    let aws = AwsStandIn::works(&home.beside("aws"));
    let mut cmd = command(&args(&CREATE));
    cmd.env_remove("USERPROFILE")
        .env_remove("HOME")
        .env("AGENTSPACE_STATE_DIR", home.beside("state"))
        .env(AWS_VAR, aws.value())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (code, message) = error_of(&run_command(cmd));
    assert_eq!(code, "internal");
    assert!(
        message.starts_with("agentspace lease create failed: The home folder is not set"),
        "{message}"
    );
}
