//! Checks that need a real process environment and a real stdin: the test binary runs itself as a
//! child (`child_*` tests, which do nothing unless `AGENTSPACE_TEST_CHILD` is set), because a test
//! cannot call `set_var` (edition 2024) and the library must be seen reading the real environment.
//!
//! Covers: no program inherits a stdin; `AGENTSPACE_NESTED=1` for every program started; every
//! `*_POSIX_FD_STATE` variable removed; `ssh_program` (docs/operator.md: Environment variables).

mod common;

use agentspace_operator_api::{Aws, Call, Context, Output, Remote};
use common::{Rig, Standin};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CHILD: &str = "AGENTSPACE_TEST_CHILD";
const DIR: &str = "AGENTSPACE_TEST_DIR";
const NESTED: &str = "AGENTSPACE_TEST_NESTED";

fn child_ctx(dir: &Path) -> Context {
    Context {
        home: dir.join("home"),
        local_app_data: None,
        system_root: dir.join("root"),
        nested: std::env::var_os(NESTED).is_some_and(|v| v == "1"),
    }
}

/// Runs this test binary again, running only `test`, with a throwaway home and the given extra
/// environment, and with a pipe on its stdin that holds data nobody should read.
fn run_child(test: &str, dir: &Path, extra: &[(&str, &std::ffi::OsStr)]) -> std::process::Output {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD, test)
        .env(DIR, dir)
        .env("USERPROFILE", &home)
        .env("HOME", &home)
        .env("LOCALAPPDATA", home.join("local"))
        .env("APPDATA", home.join("roaming"))
        .env_remove("AGENTSPACE_NESTED")
        .env_remove("AWS_DEFAULT_PROFILE")
        .env_remove("AWS_MAX_ATTEMPTS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // Held open: a program that inherited this pipe would read it or wait on it.
    let _ = stdin.write_all(b"LEAKED-STDIN-DATA\n");
    let _ = stdin.flush();
    let out = child.wait_with_output().unwrap();
    drop(stdin);
    assert!(
        out.status.success(),
        "Child {test} failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn is_child(test: &str) -> Option<PathBuf> {
    (std::env::var(CHILD).as_deref() == Ok(test))
        .then(|| PathBuf::from(std::env::var(DIR).unwrap()))
}

// ---------------------------------------------------------------- The child side

#[test]
fn child_start_every_program() {
    let Some(dir) = is_child("child_start_every_program") else {
        return;
    };
    let r = common::make_runner_real_env(child_ctx(&dir));
    let aws_call = Call {
        region: agentspace_operator_api::DEFAULT_REGION,
        service: "ec2",
        operation: "describe-instances",
        args: &[],
        output: Output::Json,
    };
    r.call(&aws_call).unwrap();
    let pass = Call {
        region: agentspace_operator_api::DEFAULT_REGION,
        output: Output::PassThrough,
        ..aws_call
    };
    r.call(&pass).unwrap();
    let ignore = Call {
        region: agentspace_operator_api::DEFAULT_REGION,
        output: Output::Ignore,
        ..aws_call
    };
    r.call(&ignore).unwrap();
    assert_eq!(r.ssh(&["devbox"], Some("true")), Ok(0));
    assert_eq!(r.scp(&["a", "devbox:b"]), Ok(0));
}

/// Set to `1` for the child to build its runner with `passing_ignored_stderr`.
const PASS: &str = "AGENTSPACE_TEST_PASS_IGNORED_STDERR";

#[test]
fn child_ignore_call() {
    let Some(dir) = is_child("child_ignore_call") else {
        return;
    };
    let ctx = child_ctx(&dir);
    let ignore = Call {
        region: agentspace_operator_api::DEFAULT_REGION,
        service: "ec2",
        operation: "wait",
        args: &["instance-stopped", "--instance-ids", "i-1234567890abcdef0"],
        output: Output::Ignore,
    };
    let got = if std::env::var_os(PASS).is_some_and(|v| v == "1") {
        common::make_runner_real_env_passing_ignored_stderr(ctx).call(&ignore)
    } else {
        common::make_runner_real_env(ctx).call(&ignore)
    };
    // The exit code is not checked, whichever way the runner was built.
    assert_eq!(got, Ok(serde_json::Value::Null));
}

#[test]
fn child_ssh_program() {
    let Some(dir) = is_child("child_ssh_program") else {
        return;
    };
    let ctx = child_ctx(&dir);
    let found = common::ssh_program(&ctx);
    let text = std::fs::read_to_string(dir.join("expect.txt")).unwrap();
    match text.trim().strip_prefix("err:") {
        Some(message) => assert_eq!(found.unwrap_err().message, message),
        None => assert_eq!(found.unwrap(), PathBuf::from(text.trim())),
    }
}

// ---------------------------------------------------------------- The parent side

fn start_rig(nested: bool) -> (Rig, Standin, Standin, Standin) {
    let rig = Rig::with_nested(nested);
    let aws = rig.standin("aws").stdout("{}").write();
    let ssh = rig.standin("ssh").write();
    let scp = rig.standin("scp").write();
    (rig, aws, ssh, scp)
}

fn run_start_every_program(nested: bool) -> (Rig, Standin, Standin, Standin) {
    let (rig, aws, ssh, scp) = start_rig(nested);
    run_child(
        "child_start_every_program",
        rig.dir.path(),
        &[
            ("AGENTSPACE_AWS_CMD", &aws.value()),
            ("AGENTSPACE_SSH_CMD", &ssh.value()),
            ("AGENTSPACE_SCP_CMD", &scp.value()),
            (NESTED, if nested { "1".as_ref() } else { "0".as_ref() }),
            // Windows OpenSSH hands each process a variable like these (card #0026), and the
            // operator must remove every one, whatever the GUID.
            ("0B1F7A52_9C3D_4E8A_POSIX_FD_STATE", "1".as_ref()),
            ("BAR_POSIX_FD_STATE", "2".as_ref()),
            ("KEEP_ME_FD_STATE_NOT", "kept".as_ref()),
        ],
    );
    (rig, aws, ssh, scp)
}

#[test]
fn no_program_inherits_a_stdin() {
    let (_rig, aws, ssh, scp) = run_start_every_program(false);
    for (name, s) in [("aws", &aws), ("ssh", &ssh), ("scp", &scp)] {
        assert!(s.ran(), "{name} was not started");
        assert_eq!(s.stdin(), "", "{name} read the test process's stdin");
        assert!(!s.stdin().contains("LEAKED"), "{name}");
    }
}

#[test]
fn every_program_gets_nested_set_to_one() {
    for nested in [false, true] {
        let (_rig, aws, ssh, scp) = run_start_every_program(nested);
        for (name, s) in [("aws", &aws), ("ssh", &ssh), ("scp", &scp)] {
            assert_eq!(
                s.env_var("AGENTSPACE_NESTED").as_deref(),
                Some("1"),
                "{name} (nested={nested}) lacks AGENTSPACE_NESTED=1"
            );
        }
    }
}

#[test]
fn no_program_gets_a_variable_ending_posix_fd_state() {
    let (_rig, aws, ssh, scp) = run_start_every_program(false);
    for (name, s) in [("aws", &aws), ("ssh", &ssh), ("scp", &scp)] {
        let names = s.fd_state_names();
        assert!(
            names.is_empty(),
            "{name} got {} *_POSIX_FD_STATE variable(s), named {names:?}",
            names.len()
        );
        // Sanity: the rest of the environment still reaches the program.
        assert_eq!(
            s.env_var("KEEP_ME_FD_STATE_NOT").as_deref(),
            Some("kept"),
            "{name} lost an unrelated variable"
        );
    }
}

/// Runs `child_ignore_call` against an AWS stand-in that writes to both streams and exits 255,
/// and returns the child's own stdout and stderr.
fn run_ignore_call(pass: bool) -> (String, String) {
    let rig = Rig::new();
    let aws = rig
        .standin("aws")
        .stdout("IGNORED-CALL-STDOUT")
        .stderr("IGNORED-CALL-STDERR")
        .exit(255)
        .write();
    let out = run_child(
        "child_ignore_call",
        rig.dir.path(),
        &[
            ("AGENTSPACE_AWS_CMD", &aws.value()),
            (PASS, if pass { "1".as_ref() } else { "0".as_ref() }),
        ],
    );
    assert!(aws.ran(), "The stand-in was not started");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn an_ignore_calls_streams_are_withheld_by_default() {
    // The ProxyCommand's caller mode relies on it (operator.md, Starting a host, step 1).
    let (stdout, stderr) = run_ignore_call(false);
    for (name, text) in [("stdout", &stdout), ("stderr", &stderr)] {
        assert!(
            !text.contains("IGNORED-CALL-STDERR"),
            "The Ignore call's stderr reached the program's {name}"
        );
        assert!(
            !text.contains("IGNORED-CALL-STDOUT"),
            "The Ignore call's stdout reached the program's {name}"
        );
    }
}

#[test]
fn an_opted_in_runner_passes_an_ignore_calls_stderr_and_never_its_stdout() {
    let (stdout, stderr) = run_ignore_call(true);
    assert!(
        stderr.contains("IGNORED-CALL-STDERR"),
        "The Ignore call's stderr did not reach the program's stderr"
    );
    assert!(
        !stdout.contains("IGNORED-CALL-STDERR"),
        "The Ignore call's stderr reached the program's stdout"
    );
    for (name, text) in [("stdout", &stdout), ("stderr", &stderr)] {
        assert!(
            !text.contains("IGNORED-CALL-STDOUT"),
            "The Ignore call's stdout reached the program's {name}"
        );
    }
}

#[test]
fn ssh_program_reads_the_seam_whole_and_defaults_to_open_ssh_under_system_root() {
    // A value: the path, taken whole.
    let rig = Rig::new();
    let ssh = rig.standin("spaced dir/ssh").write();
    std::fs::write(
        rig.dir.path().join("expect.txt"),
        ssh.path().display().to_string(),
    )
    .unwrap();
    run_child(
        "child_ssh_program",
        rig.dir.path(),
        &[("AGENTSPACE_SSH_CMD", &ssh.value())],
    );

    // Unset: Windows OpenSSH's ssh.exe under the context's SystemRoot, by full path.
    drop(rig); // The rig's lock is held until it drops; a shadowed one would deadlock.
    let rig = Rig::new();
    let expected = rig
        .ctx
        .system_root
        .join("System32")
        .join("OpenSSH")
        .join("ssh.exe");
    rig.default_openssh("ssh.exe").write();
    std::fs::write(
        rig.dir.path().join("expect.txt"),
        expected.display().to_string(),
    )
    .unwrap();
    run_child("child_ssh_program", rig.dir.path(), &[]);

    // Whitespace: the same default.
    run_child(
        "child_ssh_program",
        rig.dir.path(),
        &[("AGENTSPACE_SSH_CMD", " \t ".as_ref())],
    );
}

#[test]
fn ssh_program_fails_with_the_seam_message_for_a_value_naming_nothing() {
    let rig = Rig::new();
    let value = rig.dir.path().join("no such ssh").display().to_string();
    // A working default is there to be (wrongly) fallen back to.
    rig.default_openssh("ssh.exe").write();
    std::fs::write(
        rig.dir.path().join("expect.txt"),
        format!(
            "err:{}",
            common::cannot_run_message("AGENTSPACE_SSH_CMD", &value)
        ),
    )
    .unwrap();
    run_child(
        "child_ssh_program",
        rig.dir.path(),
        &[("AGENTSPACE_SSH_CMD", value.as_ref())],
    );
}

/// The stand-in checks the count in the child itself. Neither its value nor any other
/// environment entry is captured in the test output.
#[test]
fn child_stack_retries() {
    let Some(dir) = is_child("child_stack_retries") else {
        return;
    };
    let aws = PathBuf::from(std::env::var_os("AGENTSPACE_AWS_CMD").unwrap());
    assert!(aws.is_file() && aws.starts_with(dir.join("retry")));
    let config = PathBuf::from(std::env::var_os("AWS_CONFIG_FILE").unwrap());
    assert!(config.is_file() && config.starts_with(dir.join("home")));
    let runner = common::make_runner_real_env(child_ctx(&dir));
    for (service, operation) in [
        ("cloudformation", "deploy"),
        ("cloudformation", "list-stack-resources"),
        ("ec2", "start-instances"),
        ("ssm", "get-parameter"),
    ] {
        let call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service,
            operation,
            args: &[],
            output: Output::Checked,
        };
        assert!(
            runner.call(&call).is_ok(),
            "Wrong retry count for {operation}"
        );
    }
}

#[test]
fn only_stack_calls_get_more_attempts_and_only_without_a_setting() {
    let rig = Rig::new();
    let aws = rig.standin("retry").write();
    let script = if cfg!(windows) {
        "@echo off\r\n\
         setlocal EnableDelayedExpansion\r\n\
         set want=\r\n\
         if \"%~1\"==\"cloudformation\" if \"%EXPECTED%\"==\"default\" set want=10\r\n\
         if \"%EXPECTED%\"==\"inherited\" set want=4\r\n\
         if not \"!AWS_MAX_ATTEMPTS!\"==\"!want!\" exit /b 1\r\n\
         exit /b 0\r\n"
    } else {
        "#!/bin/sh\n\
         want=''\n\
         if [ \"$1\" = cloudformation ] && [ \"$EXPECTED\" = default ]; then want=10; fi\n\
         if [ \"$EXPECTED\" = inherited ]; then want=4; fi\n\
         test \"$AWS_MAX_ATTEMPTS\" = \"$want\"\n"
    };
    std::fs::write(aws.path(), script).unwrap();
    let config = rig.ctx.home.join("test-config");
    for (case, settings) in [
        ("default", "[default]\nmax_attempts=5"),
        ("inherited", ""),
        ("profile", "[profile selected]\nmax_attempts=5"),
    ] {
        std::fs::write(&config, settings).unwrap();
        let mut vars = vec![
            ("AGENTSPACE_AWS_CMD", aws.path().into_os_string()),
            ("AWS_CONFIG_FILE", config.as_os_str().to_owned()),
            ("AWS_PROFILE", "selected".into()),
            ("EXPECTED", case.into()),
        ];
        if case == "inherited" {
            vars.push(("AWS_MAX_ATTEMPTS", "4".into()));
        }
        let extra: Vec<_> = vars.iter().map(|(k, v)| (*k, v.as_os_str())).collect();
        run_child("child_stack_retries", rig.dir.path(), &extra);
    }
}
