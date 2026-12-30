//! The built program's sign-in check, with the build's own EC2 driver, against stand-ins for the AWS
//! CLI in throwaway folders (lease-api.md, The sign-in check, Exit codes and errors and Messages;
//! driver.md, check_sign_in; D187, D188; E1.12-T01-S01, #0502).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The rest of the rule is checked
//! in process, in src/commands/tests/sign_in.rs, and the driver's own call in
//! agentspace-driver-ec2/tests/sign_in.rs.
//!
//! **Every run here MUST name its stand-in**, and none can start a provisioning run: each `create` that
//! goes on names a provisioning program that does not exist.

mod common;

use common::aws_stand_in::{ACCOUNT, ARGUMENTS, AWS_VAR, AwsStandIn, AwsTripwire, EXPIRED};
use common::{Run, args, command, run_command};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const ID: &str = "0b9f1c52-7d1e-4a8f-9c55-3e1a2b4c5d6e";

/// The commands that check, each with its refusal's sentence.
const CHECKING: [(&[&str], &str, &str); 5] = [
    (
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
        "create",
        "No lease was made.",
    ),
    (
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
            "--wait",
        ],
        "create",
        "No lease was made.",
    ),
    (
        &["lease", "renew", ID],
        "renew",
        "The lease was not renewed.",
    ),
    (
        &["lease", "touch", ID],
        "touch",
        "The lease was not touched.",
    ),
    (
        &["lease", "get", ID, "--wait"],
        "get",
        "The lease is unchanged.",
    ),
];

/// A throwaway home that a test keeps, to look at after its runs.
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

    /// Lists `demo` for windows/amd64 alone, so that a `create` for it on linux/arm64 passes the
    /// project check, which comes before the sign-in's (D191 U2), and is `unsatisfiable`.
    fn listing_demo() -> Home {
        let home = Home::new();
        let dot = home.home().join(".agentspace");
        fs::create_dir_all(&dot).expect("The folder can be made");
        fs::write(
            dot.join("projects.json"),
            r#"{"version":0,"projects":[{"name":"demo","approved":"2026-11-20","platforms":[{"platform":"windows/amd64","approved":"2026-11-26"}]}]}"#,
        )
        .expect("The project list can be written");
        home
    }

    fn stand_in(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn run(&self, line: &[&str], aws: &Path) -> Run {
        let mut cmd = command(&args(line));
        cmd.env("USERPROFILE", self.home())
            .env(AWS_VAR, aws)
            .env(
                "AGENTSPACE_PROVISION_CMD",
                self.0.path().join("no-such-provisioner"),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        run_command(cmd)
    }

    /// Every file under the home, by its path, with its bytes.
    fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut folders = vec![self.home()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).expect("The home can be read") {
                let path = entry.expect("An entry can be read").path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path).expect("A file can be read");
                    found.push((path, bytes));
                }
            }
        }
        found
    }
}

/// Each command that checks fails with its exact document, exit 1 and an empty stdout, makes the one
/// call, and leaves an empty home empty: no folder either. A `create`'s home holds the project list
/// alone, and holds it alone after.
#[test]
fn an_expired_sign_in_is_one_error_document_and_leaves_an_empty_home_empty() {
    for (line, sub, outcome) in CHECKING {
        let creates = sub == "create";
        let home = if creates {
            Home::listing_demo()
        } else {
            Home::new()
        };
        let before = home.files();
        let aws = AwsStandIn::expired(&home.stand_in("aws"));
        let run = home.run(line, &aws.path());
        assert_eq!(
            String::from_utf8_lossy(&run.stderr),
            format!(
                "{{\"code\":\"sign_in_expired\",\"message\":\"agentspace lease {sub} failed: your AWS \
                 sign-in has expired or is missing, and nothing in agentspace works without it. \
                 {outcome} Run 'aws login --remote', open its link in a fresh Incognito window, then \
                 run this command again.\"}}\n"
            ),
            "{line:?}"
        );
        assert_eq!(run.status, Some(1), "{line:?}");
        assert!(run.stdout.is_empty(), "{line:?}");
        assert_eq!(aws.starts(), 1, "{line:?}");
        assert_eq!(aws.args(), ARGUMENTS, "{line:?}");
        assert!(home.files() == before, "{line:?}: a file was changed");
        let made = fs::read_dir(home.home()).unwrap().count();
        assert_eq!(
            made,
            usize::from(creates),
            "{line:?}: something was made in the home"
        );
        if creates {
            let made = fs::read_dir(home.home().join(".agentspace")).unwrap();
            assert_eq!(made.count(), 1, "{line:?}: the project list alone");
        }
    }
}

/// With a sign-in that works, and with a check that cannot be made, a command goes on to the same
/// answer, and says nothing of the check.
#[test]
fn a_sign_in_that_works_and_a_check_that_fails_give_the_same_answer() {
    for (line, _, _) in &CHECKING[2..] {
        let home = Home::new();
        let works = AwsStandIn::works(&home.stand_in("works"));
        let denied = AwsStandIn::failing(
            &home.stand_in("denied"),
            254,
            "An error occurred (AccessDenied) when calling the GetCallerIdentity operation\n",
        );
        let missing = home.stand_in("no-such-aws");
        let want = format!(
            "{{\"code\":\"not_found\",\"message\":\"No lease has ID '{ID}'.\",\"lease_id\":\"{ID}\"}}\n"
        );
        for aws in [works.path(), denied.path(), missing] {
            let run = home.run(line, &aws);
            assert_eq!(String::from_utf8_lossy(&run.stderr), want, "{line:?}");
            assert_eq!(run.status, Some(3), "{line:?}");
        }
        assert_eq!((works.starts(), denied.starts()), (1, 1), "{line:?}");
    }
}

/// What the call writes, the account on its stdout and its error's text on its stderr, reaches no
/// output and no file, whatever the check found.
#[test]
fn nothing_the_call_writes_reaches_an_output_or_a_file() {
    let secret = "SECRET-FROM-STDERR";
    for (line, _, _) in CHECKING {
        for (code, say) in [
            (0, format!("{secret}\n")),
            (255, format!("{secret} {}", EXPIRED.trim_start())),
            (254, format!("{secret} AccessDenied\n")),
        ] {
            let home = Home::listing_demo();
            let aws = AwsStandIn::failing(&home.stand_in("aws"), code, &say);
            let run = home.run(line, &aws.path());
            assert!(aws.starts() >= 1, "{line:?}: the call was made");
            let mut wrote = vec![
                (PathBuf::from("stdout"), run.stdout),
                (PathBuf::from("stderr"), run.stderr),
            ];
            wrote.extend(home.files());
            for (at, bytes) in wrote {
                let text = String::from_utf8_lossy(&bytes);
                assert!(
                    !text.contains(ACCOUNT) && !text.contains(secret),
                    "{line:?}, exit {code}: something the call wrote is in {}",
                    at.display()
                );
            }
        }
    }
}

/// The commands that make no check start no AWS CLI, and nor does a line refused for its usage or a
/// value. The tripwire fails the test when it drops, and is counted after each run to name the line.
#[test]
fn a_line_that_makes_no_check_starts_no_aws() {
    let home = Home::new();
    let tripwire = AwsTripwire::new(&home.stand_in("aws"));
    for (line, status) in [
        (&["lease", "get", ID][..], 3),
        (&["lease", "list"], 0),
        (&["lease", "release", ID], 3),
        (&["--help"], 0),
        (&["lease", "--help"], 0),
        (&["lease", "create", "--help"], 0),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--bogus",
            ],
            2,
        ),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "Not Valid!",
            ],
            2,
        ),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--ttl",
                "48h",
            ],
            2,
        ),
        (&["lease", "renew", "nope"], 2),
        (&["lease", "touch", "nope"], 2),
        (&["lease", "get", "nope", "--wait"], 2),
    ] {
        let run = home.run(line, Path::new(&tripwire.value()));
        assert_eq!(run.status, Some(status), "{line:?}");
        assert_eq!(tripwire.starts(), 0, "{line:?}");
    }
}
