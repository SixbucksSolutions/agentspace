//! `project create` through the built program (lease-api.md, `agentspace project create`, Command
//! lines and Messages; D191 P1 to P7; #0510): its usage errors, and its run with no console.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The command's own rules are
//! tested in process, in `src/commands/tests/project.rs`.

mod common;

use common::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SUB_HELP: &str = "Run 'agentspace project create --help'.";

#[test]
fn each_usage_error_names_project_and_its_field() {
    let twice = msg_twice("repository");
    let cases: Vec<(&[&str], Option<&'static str>, String)> = vec![
        (
            &["project"],
            None,
            "No subcommand given. Run 'agentspace project --help' for the subcommands.".into(),
        ),
        (
            &["project", "list"],
            None,
            "Unknown subcommand 'list'. Run 'agentspace project --help' for the subcommands."
                .into(),
        ),
        (
            &["project", "get", "--help"],
            None,
            "Unknown subcommand 'get'. Run 'agentspace project --help' for the subcommands.".into(),
        ),
        (
            &["project", "--bogus"],
            None,
            "Unknown option '--bogus'. Run 'agentspace project --help' for its options.".into(),
        ),
        (
            &["project", "create"],
            Some("project"),
            format!("No project name given. {SUB_HELP}"),
        ),
        (
            &["Project", "CREATE", "--platform", "linux/arm64"],
            Some("project"),
            format!("No project name given. {SUB_HELP}"),
        ),
        (
            &["project", "create", "demo", "extra"],
            None,
            format!("Unexpected argument 'extra' for agentspace project create. {SUB_HELP}"),
        ),
        (
            &["project", "create", "--project", "demo"],
            None,
            format!("Unknown option '--project' for agentspace project create. {SUB_HELP}"),
        ),
        (
            &["project", "create", "demo", "--wait"],
            None,
            format!("Unknown option '--wait' for agentspace project create. {SUB_HELP}"),
        ),
        (
            &["project", "create", "demo", "--platform"],
            Some("platform"),
            format!("Option --platform needs a value. {SUB_HELP}"),
        ),
        (
            &[
                "project",
                "create",
                "demo",
                "--platform",
                "linux/arm64",
                "--PLATFORM=",
            ],
            Some("platform"),
            format!("Option --platform has an empty value. {SUB_HELP}"),
        ),
        (
            &["project", "create", "demo", "--repository", ""],
            Some("repository"),
            format!("Option --repository has an empty value. {SUB_HELP}"),
        ),
        (
            &["project", "create", "demo", "--repository", "--platform"],
            Some("repository"),
            format!("Option --repository needs a value. {SUB_HELP}"),
        ),
        (
            &[
                "project",
                "create",
                "--repository",
                "a/b",
                "--repository=a/b",
            ],
            Some("repository"),
            twice,
        ),
        // `lease create` keeps its own: `--platform` is given once there.
        (
            &[
                "lease",
                "create",
                "--platform",
                "linux/arm64",
                "--platform",
                "linux/arm64",
            ],
            Some("platform"),
            msg_twice("platform"),
        ),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "x",
                "--repository",
                "a/b",
            ],
            None,
            msg_unknown_option_sub("--repository", "create"),
        ),
    ];
    check_usage_cases(
        cases
            .into_iter()
            .map(|(line, field, message)| case(line, field, &message))
            .collect(),
    );
}

#[test]
fn a_value_that_is_not_unicode_is_refused_for_its_field() {
    for (line, field) in [
        (vec![not_unicode("de", "mo")], "project"),
        (
            vec![os("demo"), os("--platform"), not_unicode("linux/", "arm64")],
            "platform",
        ),
        (
            vec![os("demo"), os("--repository"), not_unicode("a/", "b")],
            "repository",
        ),
    ] {
        let mut all = args(&["project", "create"]);
        all.extend(line);
        let problems = failure_problems(&run_bin(&all), "invalid_value", Some(field), None);
        assert!(problems.is_empty(), "{field}: {problems:?}");
    }
}

/// Starts `cmd`, whose program was just copied: a fork of another test's thread MAY still hold the
/// copy open for writing, for a moment.
fn start(cmd: &mut Command) -> std::process::Child {
    for _ in 0..200 {
        match cmd.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other.expect("The copy starts"),
        }
    }
    panic!("The copy stayed busy");
}

/// A copy of the program in `dir`, with a stand-in beside it for the installed operator, which leaves
/// a trace when it is started: on Windows another copy of the program, whose usage error goes to
/// stderr, and elsewhere a script that makes `operator-ran`.
fn program_beside_an_operator(dir: &Path) -> PathBuf {
    let program = dir.join(Path::new(BIN).file_name().expect("The program has a name"));
    std::fs::copy(BIN, &program).expect("The program can be copied");
    let operator = dir.join("agentspace-operator.exe");
    #[cfg(windows)]
    std::fs::copy(BIN, operator).expect("The program can be copied");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let trace = dir.join("operator-ran");
        std::fs::write(
            &operator,
            format!("#!/bin/sh\n: > '{}'\necho ran\n", trace.display()),
        )
        .expect("The stand-in can be written");
        std::fs::set_permissions(&operator, std::fs::Permissions::from_mode(0o755))
            .expect("The stand-in can be made a program");
    }
    program
}

#[test]
fn with_no_console_it_ends_at_once_and_neither_starts_the_operator_nor_reads_stdin() {
    // A made-up token, waiting in a stdin that stays open.
    const TYPED: &[u8] = b"github_pat_11S06TESTMARKERxxxxxxxxxxxxxxxxxxxx\n";
    let line = args(&["project", "create", "demo", "--repository", "Example/demo"]);
    let mut prepared = command(&line);
    let home = run_home_of(&prepared).expect("The run has a home of its own");
    let program = program_beside_an_operator(&home);

    let (mut stdin, mut typing) = std::io::pipe().expect("A pipe can be made");
    typing.write_all(TYPED).expect("The pipe takes a line");
    let mut cmd = Command::new(&program);
    cmd.args(&line).current_dir(&home);
    for (name, value) in prepared.get_envs() {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    cmd.stdin(stdin.try_clone().expect("The pipe can be cloned"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    prepared.stdin(Stdio::null());

    let mut child = start(&mut cmd);
    let began = Instant::now();
    while child.try_wait().expect("The child can be asked").is_none() {
        if began.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("It waited, with no console");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().expect("Its output can be read");
    drop(cmd);

    // All of what waited in stdin is still there.
    drop(typing);
    let mut left = Vec::new();
    stdin.read_to_end(&mut left).expect("The pipe can be read");
    assert_eq!(left.len(), TYPED.len(), "It read its stdin");

    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "{\"name\":\"demo\",\"created\":true,\"platforms\":[\"linux/arm64\"],\"repository\":\"Example/demo\",\"github_token\":\"missing\"}\n"
    );
    // One line: the operator, had it run, would have added its own on Windows.
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "agentspace project create: The GitHub token of demo is not stored. A lease works without \
         it; gh and git over https on the project's hosts wait for it. To store it, a person runs \
         this at a console: agentspace-operator github-token -Project demo\n"
    );
    assert!(!home.join("operator-ran").exists(), "The operator ran");
    remove_run_home(Some(home), out.status.code());
}

#[cfg(target_os = "linux")]
#[test]
fn a_stdout_that_cannot_be_written_says_that_the_project_was_added_when_it_was() {
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("/dev/full opens");
    let line = args(&["project", "create", "demo", "--repository", "Example/demo"]);
    let first = command(&line);
    let home = run_home_of(&first).expect("The run has a home of its own");
    let message = |created: bool| {
        if created {
            "agentspace project create failed: The project was added, but its document could not be \
             written. Run the command again to see it."
        } else {
            "agentspace project create failed: The document could not be written."
        }
    };
    for created in [true, false] {
        let mut cmd = command(&line);
        let own = run_home_of(&cmd).expect("The run has a home of its own");
        cmd.env("USERPROFILE", &home)
            .stdout(full.try_clone().expect("The handle clones"))
            .stderr(Stdio::piped());
        let out = cmd.output();
        remove_run_home(Some(own), None);
        let out = out.expect("The program runs");
        let run = Run::of(out);
        let problems = failure_problems(&run, "internal", None, Some(message(created)));
        assert!(problems.is_empty(), "{problems:?}");
        assert!(home.join(".agentspace").join("projects.json").is_file());
    }
    remove_run_home(Some(home), None);
}
