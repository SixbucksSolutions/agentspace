//! `tailscale-client`, in a throwaway home (docs/operator.md, tailscale-client; D208 S11; E1.15-T02-S08,
//! #0562): the program itself, with a stdin of its own, and its refusal of a Tailscale secret on any
//! command line.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **A test MUST NOT print a secret, an output or a captured environment.** Every assertion here reports
//! a mismatch by its message alone. Storing one and reading it back needs DPAPI, so that case is Windows'
//! alone. No case reaches Tailscale: the command asks it nothing.
#![allow(dead_code)]

#[path = "common/cli.rs"]
mod cli;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Output, Stdio};

use cli::{COMMANDS, Home};

const MARKER: &str = "T02S08TESTMARKER";
const SECRET: &str = "tskey-client-kT02S08TESTMARKER-secretT02S08xxxxxxxxxxxxxxxx";
const ON_THE_LINE: &str = "agentspace: A Tailscale secret MUST NOT be given on the command line. tailscale-client reads it from stdin.\n";
const PROMPT: &str = "Make an OAuth client in Tailscale's admin console, under Trust credentials (Credential, then OAuth):\nhttps://console.tailscale.com/admin/settings/trust-credentials\nUnder Keys, give it Write for Auth Keys alone, and the tag tag:agentspace-gpu alone.\nThen paste its secret here and press Enter, or pipe it to this command.\n";

/// Runs the program on `args` with `input` as the whole of its stdin.
fn run(home: &Home, args: &[&str], input: &str) -> Output {
    let mut child = home
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("The program starts");
    // The program MAY end before it reads everything; a closed pipe is no failure of the test.
    let _ = child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes());
    child.wait_with_output().expect("The program ends")
}

/// Holds a run to its exit code, its stdout and its stderr, and never prints either.
fn assert_ran(done: &Output, code: i32, stdout: &str, stderr: &str, what: &str) {
    for (name, bytes) in [("stdout", &done.stdout), ("stderr", &done.stderr)] {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(MARKER),
            "{what}: {name} holds the planted secret"
        );
    }
    assert!(done.status.code() == Some(code), "{what}: the exit code");
    assert!(done.stdout == stdout.as_bytes(), "{what}: stdout");
    assert!(done.stderr == stderr.as_bytes(), "{what}: stderr");
}

fn client_file(home: &Home) -> PathBuf {
    agentspace_state::tailscale_client_path(&home.path().join("profile"))
}

#[test]
fn a_tailscale_secret_on_the_line_is_refused_whatever_the_command() {
    let home = Home::new();
    let assigned = format!("-Host={SECRET}");
    let key = format!("tskey-auth-k{MARKER}-x");
    let mut lines: Vec<Vec<&str>> = vec![
        vec![SECRET],
        vec![&assigned],
        vec![&key, "-h"],
        vec!["status", "-Host", &key],
        vec!["no-such-command", SECRET],
        vec!["tailscale-client", "-Remove", SECRET],
    ];
    lines.extend(COMMANDS.iter().map(|command| vec![*command, SECRET]));
    for line in &lines {
        assert_ran(
            &run(&home, line, ""),
            1,
            "",
            ON_THE_LINE,
            line[0].get(..4).unwrap_or(""),
        );
    }
    // A GitHub token on the same line is reported first, as before v1.15.
    let done = run(&home, &["status", SECRET, "github_pat_x"], "");
    assert_ran(
        &done,
        1,
        "",
        "agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.\n",
        "Both",
    );
}

#[test]
fn it_takes_remove_and_quiet_alone() {
    let home = Home::new();
    for (given, name) in [
        (&["-Host", "x"][..], "-Host"),
        (&["-Platform", "windows/amd64"], "-Platform"),
        (&["-All"], "-All"),
        (&["-GiB", "7"], "-GiB"),
        (&["-Alias", "x"], "-Alias"),
        (&["-InstanceType", "m9g.large"], "-InstanceType"),
        (&["-Confirm", "x"], "-Confirm"),
        (&["-Unleased"], "-Unleased"),
        (&["-Project", "x"], "-Project"),
        (&["-Set", "us-east-1"], "-Set"),
        (&["-Region", "us-east-1"], "-Region"),
        (&["-Add", "D"], "-Add"),
        (&["-Grow", "D"], "-Grow"),
        (&["-Join"], "-Join"),
        // The first of the order is named, whatever order the line has them in.
        (&["-Unleased", "-All", "-Host", "x"], "-Host"),
    ] {
        let line = [&["tailscale-client", "-Remove"][..], given].concat();
        assert_ran(
            &run(&home, &line, ""),
            1,
            "",
            &format!("agentspace: {name} does not apply to tailscale-client.\n"),
            name,
        );
    }
}

#[test]
fn remove_deletes_the_file_and_no_other() {
    let home = Home::new();
    let path = client_file(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let beside = path.with_file_name("projects.json");
    for file in [&path, &beside] {
        std::fs::write(file, b"{}\n").unwrap();
    }
    for (quiet, stdout) in [
        (false, "Removed the Tailscale client.\n"),
        (false, "No Tailscale client is stored.\n"),
        (true, ""),
    ] {
        let line = ["TAILSCALE-Client", "-remove", "-Quiet"];
        let done = run(&home, &line[..2 + usize::from(quiet)], SECRET);
        assert_ran(&done, 0, stdout, "", "-Remove");
        assert!(!path.exists() && beside.exists());
    }
}

#[cfg(not(windows))]
#[test]
fn off_windows_nothing_is_stored() {
    let home = Home::new();
    let refusal = "agentspace: Tailscale clients are kept only on Windows. Nothing was stored.\n";
    let done = run(&home, &["tailscale-client"], &format!("{SECRET}\n"));
    assert_ran(&done, 1, PROMPT, refusal, "A secret");
    let done = run(&home, &["tailscale-client", "-Quiet"], SECRET);
    assert_ran(&done, 1, "", refusal, "A secret under -Quiet");
    assert!(!client_file(&home).exists());
}

#[cfg(windows)]
#[test]
fn a_secret_is_stored_encrypted_and_reads_back() {
    let home = Home::new();
    let done = run(&home, &["tailscale-client"], &format!("{SECRET}\r\n"));
    let bytes = std::fs::read(client_file(&home)).expect("The file is written");
    assert!(
        !String::from_utf8_lossy(&bytes).contains(MARKER),
        "The file holds the secret in plain text"
    );
    let client = agentspace_state::tailscale_client(&home.path().join("profile"))
        .expect("The file reads")
        .expect("There is a client");
    assert!(client.secret() == SECRET, "Another secret was stored");
    let day = &agentspace_state::format_time(client.stored_at())[..10];
    let closing = format!(
        "{PROMPT}Stored the Tailscale client, encrypted for this Windows user, on {day}.\n"
    );
    assert_ran(&done, 0, &closing, "", "A secret");
}
