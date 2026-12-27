//! `aws-roles`, the built program itself, in a throwaway home (docs/operator.md, aws-roles; D215 U1,
//! U4; E1.16-T01-S04, #0604): that it changes nothing without a console, and that a yes typed at a
//! real one is taken.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every account and name is made up, and every
//! answer of AWS's is a stand-in's.
#![allow(dead_code)]

#[path = "common/cli.rs"]
mod cli;

use std::io::Write;
use std::process::Stdio;

use cli::Home;

const NO_CONSOLE: &str = "agentspace: aws-roles needs a yes typed at a console, and there is none here, or -Confirm agentspace-stacks. Nothing was changed. aws-roles -Check needs neither.\n";

/// The harness's AWS CLI names nothing, so a run that called it would say so in other words.
#[test]
fn a_yes_that_is_piped_is_no_yes() {
    for args in [
        &["aws-roles"][..],
        &["aws-roles", "-Quiet"],
        &["aws-roles", "-Remove"],
    ] {
        let home = Home::new();
        let mut child = home
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("The program starts");
        // The program ends without reading it, so a closed pipe is no failure of the test.
        let _ = child.stdin.take().expect("stdin").write_all(b"yes\nyes\n");
        let done = child.wait_with_output().expect("The program ends");
        assert_eq!(done.status.code(), Some(1), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&done.stdout), "", "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&done.stderr),
            NO_CONSOLE,
            "{args:?}"
        );
        let profile = std::fs::read_dir(home.path().join("profile")).expect("the profile");
        assert_eq!(profile.count(), 0, "{args:?}: something was written");
    }
}

#[cfg(target_os = "linux")]
mod at_a_terminal {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    const PYTHON: &str = "/usr/bin/python3";

    /// An AWS CLI that holds roles in a file beside it and logs each call's operation.
    const AWS: &str = r#"#!/usr/bin/python3 -I
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
state = os.path.join(here, "roles.json")
service, operation = sys.argv[1:3]
rest = sys.argv[3:]
given = dict(zip(rest[::2], rest[1::2]))
with open(os.path.join(here, "calls"), "a") as log:
    log.write(service + " " + operation + "\n")
roles = json.load(open(state)) if os.path.exists(state) else {}
name = given.get("--role-name")
def no(text):
    sys.stderr.write("\nAn error occurred (NoSuchEntity) when calling it: " + text + "\n")
    sys.exit(254)
if operation == "get-caller-identity":
    answer = {"Account": "000000000000", "Arn": "arn:aws:iam::000000000000:user/someone"}
elif operation == "create-role":
    roles[name] = {
        "Role": {"Path": "/", "MaxSessionDuration": int(given["--max-session-duration"]),
                 "AssumeRolePolicyDocument": json.loads(given["--assume-role-policy-document"])},
        "Policies": {}}
    answer = roles[name]
elif name not in roles:
    no("The role cannot be found.")
elif operation == "get-role":
    answer = {"Role": roles[name]["Role"]}
elif operation == "list-role-policies":
    answer = {"PolicyNames": list(roles[name]["Policies"])}
elif operation == "list-attached-role-policies":
    answer = {"AttachedPolicies": []}
elif operation == "get-role-policy":
    answer = {"PolicyDocument": roles[name]["Policies"][given["--policy-name"]]}
elif operation == "put-role-policy":
    roles[name]["Policies"][given["--policy-name"]] = json.loads(given["--policy-document"])
    answer = None
elif operation == "delete-role-policy":
    del roles[name]["Policies"][given["--policy-name"]]
    answer = None
elif operation == "delete-role":
    del roles[name]
    answer = None
else:
    sys.exit("Unknown: " + operation)
json.dump(roles, open(state, "w"))
if answer is not None:
    print(json.dumps(answer))
"#;

    /// Runs `argv[3:]` with a pseudo-terminal as the streams `argv[1]` names, types `argv[2]` once the
    /// question stands, prints all it wrote to stderr, and ends with its exit code. An end of input is
    /// typed as Ctrl-D.
    const DRIVER: &str = r#"
import os, pty, select, subprocess, sys, time
streams, answer, command = sys.argv[1], sys.argv[2], sys.argv[3:]
master, slave = pty.openpty()
on = lambda name: slave if name in streams.split(",") else subprocess.PIPE
child = subprocess.Popen(command, stdin=on("stdin"), stdout=subprocess.DEVNULL, stderr=on("stderr"))
os.close(slave)
if child.stdin:
    try:
        child.stdin.write(answer.encode()); child.stdin.close()
    except BrokenPipeError:
        pass
screen = child.stderr.fileno() if child.stderr else master
seen, typed, end = b"", False, time.monotonic() + 60
while time.monotonic() < end:
    if not select.select([screen], [], [], 1)[0]:
        continue
    try:
        got = os.read(screen, 65536)
    except OSError:
        break
    if not got:
        break
    seen += got
    if not typed and b"anything else to stop: " in seen and not child.stdin:
        os.write(master, answer.encode())
        typed = True
else:
    child.kill()
    sys.exit("The program did not end")
sys.stdout.buffer.write(seen)
sys.stdout.flush()
sys.exit(child.wait())
"#;

    struct Rig {
        home: Home,
    }

    impl Rig {
        /// `None`, with a line that says so, on a system without Python.
        fn new() -> Option<Rig> {
            if !Path::new(PYTHON).exists() {
                println!(
                    "SKIPPED: {PYTHON} is not here, so there is no pseudo-terminal to type at."
                );
                return None;
            }
            let home = Home::new();
            let bin = home.path().join("bin");
            std::fs::create_dir(&bin).unwrap();
            std::fs::write(bin.join("aws"), AWS).unwrap();
            std::fs::set_permissions(bin.join("aws"), std::fs::Permissions::from_mode(0o755))
                .unwrap();
            Some(Rig { home })
        }

        /// The exit code and what the terminal showed.
        fn run(&self, streams: &str, answer: &str, args: &[&str]) -> (Option<i32>, String) {
            let program = self.home.command(args);
            let mut driver = Command::new(PYTHON);
            driver
                .args(["-I", "-c", DRIVER, streams, answer])
                .arg(program.get_program())
                .args(program.get_args())
                .env_clear()
                .current_dir(self.home.path());
            for (name, value) in program.get_envs() {
                if let Some(value) = value {
                    driver.env(name, value);
                }
            }
            driver.env(
                "AGENTSPACE_AWS_CMD",
                self.home.path().join("bin").join("aws"),
            );
            let done = driver.output().unwrap();
            assert_eq!(String::from_utf8_lossy(&done.stderr), "");
            (
                done.status.code(),
                String::from_utf8_lossy(&done.stdout).into_owned(),
            )
        }

        fn calls(&self) -> usize {
            std::fs::read_to_string(self.home.path().join("bin").join("calls"))
                .map_or(0, |log| log.lines().count())
        }

        fn settings(&self) -> Option<String> {
            let path = self.home.path().join("profile").join(".aws").join("config");
            std::fs::read_to_string(path).ok()
        }
    }

    #[test]
    fn a_yes_typed_at_a_real_terminal_makes_them_and_another_removes_them() {
        let Some(rig) = Rig::new() else { return };
        let (code, screen) = rig.run("stdin,stderr", "yes\n", &["aws-roles"]);
        assert_eq!(code, Some(0), "{screen}");
        // The terminal echoes what is typed right after the question, which has no line end.
        assert!(
            screen.contains(
                "\r\nType yes to make them, or anything else to stop: yes\r\nDone: 1 of 6.\r\n"
            ),
            "{screen}"
        );
        assert!(
            screen.ends_with("Done: 6 of 6.\r\nThe two AWS roles and their profiles are made. A new role can take a minute to work everywhere in AWS.\r\n"),
            "{screen}"
        );
        let settings = rig.settings().unwrap();
        assert_eq!(settings.matches("[profile agentspace-").count(), 2);

        let (code, screen) = rig.run("", "", &["aws-roles", "-Check"]);
        assert_eq!(code, Some(0), "{screen}");
        let (code, screen) = rig.run("stdin,stderr", "YES\n", &["aws-roles", "-Remove"]);
        assert_eq!(code, Some(0), "{screen}");
        assert_eq!(rig.settings().as_deref(), Some(""));
        let roles = std::fs::read_to_string(rig.home.path().join("bin").join("roles.json"));
        assert_eq!(roles.unwrap(), "{}");
    }

    #[test]
    fn anything_else_typed_there_stops_it() {
        for (typed, shown) in [("y\n", "y"), ("\n", ""), ("\u{4}", "")] {
            let Some(rig) = Rig::new() else { return };
            let (code, screen) = rig.run("stdin,stderr", typed, &["aws-roles"]);
            assert_eq!(code, Some(1), "{screen}");
            let end = format!(
                "to stop: {shown}\r\nagentspace: No yes was given. Nothing was changed.\r\n"
            );
            assert!(screen.ends_with(&end), "{typed:?}: {screen}");
            assert_eq!((rig.calls(), rig.settings()), (3, None));
        }
    }

    /// Both have to be a terminal: the changes are read on the one, and the yes comes from the other.
    #[test]
    fn one_stream_at_a_terminal_is_no_console() {
        for streams in ["stdin", "stderr", ""] {
            for args in [&["aws-roles"][..], &["aws-roles", "-Remove"]] {
                let Some(rig) = Rig::new() else { return };
                let (code, screen) = rig.run(streams, "yes\n", args);
                assert_eq!(code, Some(1), "{streams:?}: {screen}");
                assert_eq!(screen.replace('\r', ""), NO_CONSOLE, "{streams:?}");
                assert_eq!((rig.calls(), rig.settings()), (0, None), "{streams:?}");
            }
        }
    }
}
