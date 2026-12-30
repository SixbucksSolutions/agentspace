//! The line that says how a `create` was read, as the built program writes it: which stream it is on, what
//! stands before and after it, and when it comes (lease-api.md, Output; D249 W5, W6, W9; E1.20-T01-S08,
//! #0685). What the line says is `src/commands/tests/reading.rs`'s, and so are the questions, since **no test
//! here MAY read a real terminal**: a run's stdin is a pipe or nothing.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.

mod common;

use common::*;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::Stdio;
use std::time::Duration;

/// A line that names all it needs, for the project whose host the throwaway home holds.
const NAMED: [&str; 10] = [
    "lease",
    "create",
    "--host",
    "architect",
    "--project",
    "swimcoach",
    "--platform",
    "linux/arm64",
    "--size",
    "m",
];

const LINE: &str = "That request is parsed as CPU: 4, mem: 8 GiB, OS: linux, arch: arm64, GPU: none. Host architect of swimcoach is there already.\n";

/// The raw stdout and stderr of a run of `line`, and its exit code, with `input` on its stdin.
fn raw(line: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut cmd = command(&args(line));
    let home = run_home_of(&cmd);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("The binary starts");
    // The program MAY have ended by now, since it reads nothing here.
    let _ = child
        .stdin
        .take()
        .expect("Its stdin is a pipe")
        .write_all(input.as_bytes());
    let out = child.wait_with_output().expect("Its output can be read");
    remove_run_home(home, out.status.code());
    let text = |bytes| String::from_utf8(bytes).expect("The output is UTF-8");
    (out.status.code(), text(out.stdout), text(out.stderr))
}

/// B13, B14: a lease that is recorded has its document alone on stdout, and stderr's first line is the
/// reading.
#[test]
fn a_recorded_lease_has_the_line_on_stderr_and_its_document_alone_on_stdout() {
    // A size nobody has is `unsatisfiable`, which needs no certificate authority.
    let mut line = NAMED;
    line[9] = "xxl";
    let (status, stdout, stderr) = raw(&line, "");
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(
        stderr,
        "That request is parsed as CPU: unknown, mem: unknown, OS: linux, arch: arm64, GPU: none. Host architect of swimcoach is there already.\n"
    );
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let doc: Value = serde_json::from_str(&stdout).expect("Stdout is one document");
    assert_eq!(doc["state"], "unsatisfiable");
}

/// B13: of a `create` that fails once it has been read, the error document is stderr's last line, after the
/// reading. B12: with `--quiet` it is the only one.
#[test]
fn a_later_failure_is_stderrs_last_line_and_its_only_one_with_quiet() {
    let (status, stdout, stderr) = raw(&NAMED, "");
    assert_eq!((status, stdout.as_str()), (Some(1), ""));
    let document = stderr
        .strip_prefix(LINE)
        .unwrap_or_else(|| panic!("The line is not first: {stderr}"));
    assert_eq!(document.lines().count(), 1, "{stderr}");
    let doc: Value = serde_json::from_str(document).expect("The last line is the document");
    assert_eq!(doc["code"], "internal");
    assert_eq!(doc["message"], MSG_NO_CA);

    let quiet = [&NAMED[..], &["--quiet"]].concat();
    let (status, stdout, stderr) = raw(&quiet, "");
    assert_eq!((status, stdout.as_str()), (Some(1), ""));
    assert_eq!(stderr, document);
}

/// B11: with something left out and no terminal, one document alone, and what stdin holds is no answer.
#[test]
fn with_no_terminal_what_stdin_holds_is_no_answer() {
    for input in ["", "y\n", "yes\nyes\n"] {
        let (status, stdout, stderr) = raw(&NAMED[..6], input);
        assert_eq!((status, stdout.as_str()), (Some(2), ""), "{input:?}");
        let doc: Value = serde_json::from_str(&stderr).expect("One error document alone");
        assert_eq!(
            (&doc["code"], &doc["field"]),
            (&"usage".into(), &"platform".into())
        );
        let message = doc["message"].as_str().expect("A message");
        assert!(
            message.starts_with(
                "No lease was made. That request is parsed as CPU: 2, mem: 4 GiB, OS: linux, "
            ),
            "{message}"
        );
        assert!(error_schema_accepts(&doc), "{doc}");
    }
}

/// Whether the error schema takes `doc`.
fn error_schema_accepts(doc: &Value) -> bool {
    jsonschema::draft202012::new(&error_schema())
        .expect("The schema can be built")
        .is_valid(doc)
}

/// B7: the line is out while the command still runs, and not at its end: another command holds the lease
/// state lock, for which `create` waits.
#[test]
fn the_line_is_out_before_the_command_waits() {
    let mut cmd = command(&args(&NAMED));
    let home = run_home_of(&cmd);
    let state = home
        .as_ref()
        .expect("The run has a home of its own")
        .join(".agentspace");
    let held = agentspace_state::lock(&state).expect("The lock is free");
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("The binary starts");
    let mut stderr = BufReader::new(child.stderr.take().expect("Its stderr is a pipe"));
    let mut line = String::new();
    stderr.read_line(&mut line).expect("The line can be read");
    // Long enough for a program that does not wait to end by itself.
    std::thread::sleep(Duration::from_millis(500));
    let ended = child.try_wait().expect("The child can be polled");
    drop(held);
    let mut rest = String::new();
    stderr
        .read_to_string(&mut rest)
        .expect("The rest can be read");
    let status = child.wait().expect("The child ends");
    remove_run_home(home, status.code());
    assert_eq!(line, LINE);
    assert!(ended.is_none(), "The command had ended: {ended:?}");
    assert!(rest.contains(MSG_NO_CA), "{rest}");
}
