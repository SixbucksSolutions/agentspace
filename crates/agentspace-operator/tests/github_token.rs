//! `github-token`, in a throwaway home (docs/operator.md, github-token; D181 G3, G4, G7; D182 L4;
//! E1.10-T01-S04, #0490): `agentspace-operator github-token -Project <project> [-Remove]` keeps a
//! project's GitHub token on the laptop, encrypted for the Windows user, and the program refuses a
//! token on its command line for every command.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Where each case runs.** Every case that does not store a token runs on every system, through
//! the harness `common/cli.rs` holds: the program is started in a throwaway home that holds a
//! `projects.json` this file writes, with a stdin of its own. The cases that store a token and read
//! it back are `#[cfg(windows)]`, since DPAPI is Windows': on `linux/arm64` they are built by the
//! cross-check alone. Off Windows, a valid token is refused with the message D.7 names.
//!
//! **A test MUST NOT print a token, an output or a captured environment.** Every assertion here
//! reports a mismatch by name or count, never by value: an assertion that a token is absent from an
//! output says "the output holds the planted token" and a count, and not the output.
//!
//! **Plants.** A case that MUST fail under a plant of docs/conformance.md ("v1.10-T01-S04's cases
//! and plants") carries the plant's id at the start of its name. A case no plant reaches carries
//! none.

#[path = "common/cli.rs"]
mod cli;

/// This file's `assert_eq!`, in place of the standard one, which prints both values on a mismatch:
/// an output, a path or a made-up token would then reach a run's log under a plant. This one
/// compares the same way and reports a mismatch by its message alone (the file's rule above).
macro_rules! assert_eq {
    ($left:expr, $right:expr $(,)?) => {{
        let (left, right) = (&$left, &$right);
        assert!(*left == *right, "Two values differ; neither is shown");
    }};
    ($left:expr, $right:expr, $($message:tt)+) => {{
        let (left, right) = (&$left, &$right);
        assert!(*left == *right, $($message)+);
    }};
}

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use cli::Home;

/// The marker every made-up token holds, so that a search of any output can find it.
const CORE: &str = "11S04TESTMARKER";

const ARGUMENT_REFUSAL: &str = "agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.";
const NO_TOKEN: &str = "agentspace: No token was given on stdin. Nothing was stored.";
const BAD_SHAPE: &str = "agentspace: That is not a fine-grained GitHub token, which starts with github_pat_ and holds only letters, digits and underscores. Nothing was stored.";
#[cfg_attr(
    windows,
    expect(dead_code, reason = "The words of a refusal that Windows never gives")
)]
const WINDOWS_ONLY: &str =
    "agentspace: GitHub tokens are kept only on Windows. Nothing was stored.";

const OWNER: &str = "example-owner";
const REPO: &str = "demo-repo";

fn token_with(suffix: &str) -> String {
    let mut t = format!("github_pat_{CORE}{suffix}");
    while t.len() < 50 {
        t.push('x');
    }
    t
}

fn token() -> String {
    token_with("A")
}

const PROJECTS_WITH_REPOSITORY: &str = "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"example-owner/demo-repo\"},{\"name\":\"other\",\"approved\":\"2026-12-17\",\"repository\":\"example-owner/other-repo\"}]}\n";
const PROJECTS_WITHOUT_REPOSITORY: &str =
    "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\"}]}\n";
const PROJECTS_OF_ANOTHER: &str = "{\"version\":0,\"projects\":[{\"name\":\"other\",\"approved\":\"2026-12-17\",\"repository\":\"example-owner/other-repo\"}]}\n";

// ---- The harness ----

fn profile(home: &Home) -> PathBuf {
    home.path().join("profile")
}

fn state_dir(home: &Home) -> PathBuf {
    profile(home).join(".agentspace")
}

fn github_folder(home: &Home) -> PathBuf {
    state_dir(home).join("github")
}

fn token_file(home: &Home, project: &str) -> PathBuf {
    github_folder(home).join(format!("{project}.json"))
}

fn put_projects(home: &Home, text: &str) {
    std::fs::create_dir_all(state_dir(home)).expect("The state folder is made");
    std::fs::write(state_dir(home).join("projects.json"), text).expect("The list is written");
}

/// A home whose project list lists `demo` with its repository.
fn listed_home() -> Home {
    let home = Home::new();
    put_projects(&home, PROJECTS_WITH_REPOSITORY);
    home
}

/// Every path under `root`, `/`-separated from it, folders and files, sorted.
fn listing(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, into: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("A folder lists") {
            let path = entry.expect("An entry").path();
            into.push(
                path.strip_prefix(root)
                    .expect("Under the root")
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
            if path.is_dir() {
                walk(root, &path, into);
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

/// Whether `haystack` holds `needle`, as UTF-8 or as UTF-16LE.
fn holds(haystack: &[u8], needle: &str) -> bool {
    let utf8 = needle.as_bytes();
    let utf16: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [utf8, utf16.as_slice()]
        .iter()
        .any(|n| !n.is_empty() && haystack.windows(n.len()).any(|w| w == *n))
}

/// What the program is given on stdin.
enum Stdin<'a> {
    /// These bytes, then the end of the input.
    Bytes(&'a [u8]),
    /// Nothing, and the pipe stays open until the program ends: a program that reads it waits, and
    /// the run fails after a minute.
    Held,
}

/// What one run gave.
struct Done {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Done {
    fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    fn err(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

fn run(home: &Home, args: &[&str], stdin: Stdin) -> Done {
    run_with(home, args, stdin, &[])
}

fn run_with(home: &Home, args: &[&str], stdin: Stdin, env: &[(&str, &Path)]) -> Done {
    let mut command = home.command(args);
    for (name, value) in env {
        command.env(name, value);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("The program starts");
    let mut pipe = child.stdin.take();
    if let Stdin::Bytes(bytes) = stdin
        && let Some(mut p) = pipe.take()
    {
        // The program MAY end before it reads everything; a closed pipe is no failure of the test.
        let _ = p.write_all(bytes);
    }
    let mut so = child.stdout.take().expect("stdout");
    let mut se = child.stderr.take().expect("stderr");
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        b
    });
    let started = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(60) {
                    // The program is this test's own child; nothing else is stopped.
                    let _ = child.kill();
                    let _ = child.wait();
                    drop(pipe.take());
                    let so = t_out.join().unwrap_or_default();
                    let se = t_err.join().unwrap_or_default();
                    panic!(
                        "The program did not end in a minute, and may have waited for its stdin; stdout had {} bytes and stderr {}",
                        so.len(),
                        se.len()
                    );
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("Waiting for the program failed: {e}"),
        }
    };
    drop(pipe.take());
    Done {
        code,
        stdout: t_out.join().unwrap_or_default(),
        stderr: t_err.join().unwrap_or_default(),
    }
}

/// The text the program prints before it reads a token (D.5), for `project` and its repository.
fn prompt(project: &str, owner: &str, name: &str) -> String {
    format!(
        "Make a fine-grained GitHub token for {owner}/{name} at:\n\
         https://github.com/settings/personal-access-tokens/new?name={project}&description=agentspace+hosts+of+{project}&target_name={owner}&expires_in=366&contents=write&pull_requests=write&issues=write&workflows=write&statuses=read&metadata=read\n\
         Under \"Repository access\", choose \"Only select repositories\" and pick {owner}/{name}: the link cannot pick it.\n\
         Then paste the token here and press Enter, or pipe it to this command.\n"
    )
}

fn demo_prompt() -> String {
    prompt("demo", OWNER, REPO)
}

/// A run that MUST be a refusal: exit 1, nothing on stdout, `message` and a line feed on stderr, and
/// nothing made or changed in the throwaway home.
fn assert_refused(home: &Home, args: &[&str], stdin: Stdin, message: &str, what: &str) {
    let before = listing(home.path());
    let r = run(home, args, stdin);
    assert_eq!(r.code, Some(1), "{what}: exit code");
    assert_eq!(r.out(), "", "{what}: stdout MUST be empty on a refusal");
    assert_eq!(r.err(), format!("{message}\n"), "{what}: stderr");
    assert_eq!(
        listing(home.path()),
        before,
        "{what}: nothing is made or changed"
    );
}

// ---- D.1: a token on the command line is refused for every command (plant gt1) ----

#[test]
fn gt1_a_token_given_as_an_argument_is_refused_whatever_the_command() {
    let t = token();
    let assignment = format!("-Project={t}");
    let prefixed = format!("x{t}");
    let embedded = format!("a{t}b");
    let classic: Vec<String> = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"]
        .iter()
        .map(|p| format!("{p}{CORE}abcdefghijklmnopqrstuvwxyz"))
        .collect();
    let mut lines: Vec<Vec<&str>> = vec![
        vec!["github-token", "-Project", &t],
        vec!["github-token", "-Project", &t, "-Remove"],
        vec!["github-token", "-Remove", "-Project", &t],
        vec!["github-token", &t],
        vec!["github-token", "-Project", "demo", &t],
        vec!["github-token", &assignment],
        vec!["github-token", "-Project", &prefixed],
        vec!["github-token", "-Project", &embedded],
        vec!["status", "-Host", &t],
        vec!["status", "-Host", "swimcoach", &t],
        vec!["status", &t, "-Host", "swimcoach"],
        vec![&t],
        vec![&t, "-Quiet"],
        vec!["-Quiet", &t],
        vec![&assignment],
        vec!["bogus-command", &t],
        vec!["up", "-Alias", &t],
        vec!["ca", &t],
        vec!["deploy", "-Host", "swimcoach", "-InstanceType", &t],
        vec!["grow", "-Host", "swimcoach", "-GiB", &t],
    ];
    // A classic token after `=` or `-`, which an unknown parameter's message would echo.
    let classic_assigned: Vec<String> = classic.iter().map(|c| format!("-Project={c}")).collect();
    let classic_flagged: Vec<String> = classic.iter().map(|c| format!("-{c}")).collect();
    for c in &classic {
        lines.push(vec!["github-token", "-Project", c]);
        lines.push(vec!["github-token", c]);
        lines.push(vec![c]);
        lines.push(vec!["status", "-Host", c]);
    }
    for c in classic_assigned.iter().chain(&classic_flagged) {
        lines.push(vec!["github-token", c]);
        lines.push(vec!["status", "-Host", "swimcoach", c]);
    }
    for line in &lines {
        let home = Home::with_swimcoach();
        put_projects(&home, PROJECTS_WITH_REPOSITORY);
        // Held stdin: the program never reads it for a refusal of the command line.
        let r = run(&home, line, Stdin::Held);
        assert_eq!(
            r.code,
            Some(1),
            "A line of {} arguments: exit code",
            line.len()
        );
        assert_eq!(r.out(), "", "A line of {} arguments: stdout", line.len());
        assert_eq!(
            r.err(),
            format!("{ARGUMENT_REFUSAL}\n"),
            "A line of {} arguments: stderr",
            line.len()
        );
        assert!(
            !holds(&r.stderr, CORE) && !holds(&r.stdout, CORE),
            "A line of {} arguments: the output holds the planted token",
            line.len()
        );
        assert!(
            !home
                .path()
                .join("profile")
                .join(".agentspace")
                .join("github")
                .exists(),
            "A line of {} arguments: nothing is stored",
            line.len()
        );
    }
}

#[test]
fn a_classic_mark_inside_a_word_is_no_token() {
    // `ghp_` after a letter, a digit or `_` starts no token: such an alias reaches its command.
    for alias in ["xghp_1", "a_ghs_b", "9gho_x"] {
        let home = Home::with_swimcoach();
        let r = run(&home, &["status", "-Alias", alias], Stdin::Held);
        assert_eq!(r.code, Some(1), "{alias}: exit code");
        assert_eq!(
            r.err(),
            "agentspace: -Alias applies to up alone.\n",
            "{alias}: the -Alias check, not the token guard"
        );
    }
}

#[test]
fn gt1_a_token_on_the_command_line_is_refused_before_a_usage_error_would_echo_it() {
    // Without the guard these lines end in "Unknown parameter", "Unexpected argument" or "Unknown
    // command", each of which names the argument it was given.
    let t = token();
    let flagged = format!("-{t}");
    for line in [
        vec!["status", "-Host", "swimcoach", &flagged],
        vec!["github-token", &flagged],
        vec![&flagged],
    ] {
        let home = Home::with_swimcoach();
        let r = run(&home, &line, Stdin::Held);
        assert_eq!(r.err(), format!("{ARGUMENT_REFUSAL}\n"));
        assert_eq!(r.code, Some(1));
        assert!(
            !holds(&r.stderr, CORE),
            "The output holds the planted token"
        );
    }
}

// ---- D.2: what github-token needs, and what -Project and -Remove apply to ----

#[test]
fn github_token_needs_a_project() {
    for line in [vec!["github-token"], vec!["github-token", "-Remove"]] {
        let home = listed_home();
        assert_refused(
            &home,
            &line,
            Stdin::Held,
            "agentspace: github-token needs -Project <project>.",
            &format!("A line of {} arguments", line.len()),
        );
    }
}

#[test]
fn project_applies_to_github_token_alone() {
    for line in [
        vec!["status", "-Host", "swimcoach", "-Project", "demo"],
        vec!["ca", "-Project", "demo"],
        vec!["up", "-Host", "swimcoach", "-Project", "demo"],
    ] {
        let home = Home::with_swimcoach();
        let r = run(&home, &line, Stdin::Held);
        assert_eq!(r.code, Some(1), "{}: exit code", line[0]);
        assert_eq!(r.out(), "", "{}: stdout", line[0]);
        assert_eq!(
            r.err(),
            format!("agentspace: -Project does not apply to {}.\n", line[0]),
            "{}: stderr",
            line[0]
        );
    }
}

#[test]
fn remove_applies_to_github_token_alone() {
    for line in [
        vec!["status", "-Host", "swimcoach", "-Remove"],
        vec!["ca", "-Remove"],
        vec!["up", "-Host", "swimcoach", "-Remove"],
    ] {
        let home = Home::with_swimcoach();
        let r = run(&home, &line, Stdin::Held);
        assert_eq!(r.code, Some(1), "{}: exit code", line[0]);
        assert_eq!(r.out(), "", "{}: stdout", line[0]);
        assert_eq!(
            r.err(),
            format!("agentspace: -Remove does not apply to {}.\n", line[0]),
            "{}: stderr",
            line[0]
        );
    }
}

// ---- D.3: -Remove deletes the token (plant gt4) ----

fn put_token_file(home: &Home, project: &str) -> PathBuf {
    std::fs::create_dir_all(github_folder(home)).expect("The github folder is made");
    let path = token_file(home, project);
    std::fs::write(&path, b"{}\n").expect("A stand-in file is written");
    path
}

#[test]
fn gt4_remove_deletes_the_file_and_says_so_once() {
    let home = Home::new();
    let file = put_token_file(&home, "demo");
    let other = put_token_file(&home, "other");
    let r = run(
        &home,
        &["github-token", "-Project", "demo", "-Remove"],
        Stdin::Held,
    );
    assert_eq!(r.code, Some(0), "First run: exit code");
    assert_eq!(
        r.out(),
        "Removed the GitHub token of demo.\n",
        "First run: stdout"
    );
    assert_eq!(r.err(), "", "First run: stderr");
    assert!(!file.exists(), "The file MUST be deleted");
    assert!(other.exists(), "Another project's file stays");

    let r = run(
        &home,
        &["github-token", "-Project", "demo", "-Remove"],
        Stdin::Held,
    );
    assert_eq!(r.code, Some(0), "Second run: exit code");
    assert_eq!(
        r.out(),
        "No GitHub token is stored for demo.\n",
        "Second run: stdout"
    );
    assert_eq!(r.err(), "", "Second run: stderr");
    assert!(other.exists(), "Another project's file stays");
}

#[test]
fn remove_with_no_github_folder_says_none_is_stored_and_makes_nothing() {
    let home = Home::new();
    let before = listing(home.path());
    let r = run(
        &home,
        &["github-token", "-Project", "demo", "-Remove"],
        Stdin::Held,
    );
    assert_eq!(r.code, Some(0));
    assert_eq!(r.out(), "No GitHub token is stored for demo.\n");
    assert_eq!(r.err(), "");
    assert_eq!(listing(home.path()), before, "Nothing is made");
}

#[test]
fn gt4_remove_reads_neither_the_project_list_nor_stdin() {
    // A project list that is not valid, and a project it does not list, change nothing: -Remove
    // never reads it. Stdin is held open, so a read would wait.
    for list in [
        None,
        Some("agentspace\n"),
        Some(PROJECTS_OF_ANOTHER),
        Some(PROJECTS_WITHOUT_REPOSITORY),
    ] {
        let home = Home::new();
        if let Some(text) = list {
            put_projects(&home, text);
        }
        let file = put_token_file(&home, "demo");
        let r = run(
            &home,
            &["github-token", "-Project", "demo", "-Remove"],
            Stdin::Held,
        );
        assert_eq!(r.code, Some(0));
        assert_eq!(r.out(), "Removed the GitHub token of demo.\n");
        assert_eq!(r.err(), "");
        assert!(!file.exists());
    }
}

#[test]
fn gt4_remove_finds_the_file_under_the_home_whatever_the_state_folder_variable_says() {
    let home = Home::new();
    let file = put_token_file(&home, "demo");
    let elsewhere = home.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let r = run_with(
        &home,
        &["github-token", "-Project", "demo", "-Remove"],
        Stdin::Held,
        &[("AGENTSPACE_STATE_DIR", elsewhere.as_path())],
    );
    assert_eq!(r.code, Some(0));
    assert_eq!(r.out(), "Removed the GitHub token of demo.\n");
    assert!(
        !file.exists(),
        "AGENTSPACE_STATE_DIR does not move the token's folder"
    );
}

#[test]
fn gt4_remove_takes_the_option_in_any_order() {
    let home = Home::new();
    let file = put_token_file(&home, "demo");
    let r = run(
        &home,
        &["github-token", "-Remove", "-Project", "demo"],
        Stdin::Held,
    );
    assert_eq!(r.code, Some(0));
    assert_eq!(r.out(), "Removed the GitHub token of demo.\n");
    assert!(!file.exists());
}

#[test]
fn remove_refuses_a_project_name_that_is_not_in_the_form_and_deletes_nothing() {
    let home = Home::new();
    std::fs::create_dir_all(github_folder(&home)).unwrap();
    // Files a climbing name would reach: one beside the github folder, and one in the home.
    let beside = state_dir(&home).join("victim.json");
    let in_profile = profile(&home).join("victim.json");
    let inside = put_token_file(&home, "demo");
    std::fs::write(&beside, b"keep").unwrap();
    std::fs::write(&in_profile, b"keep").unwrap();
    let before = listing(home.path());
    for name in ["../victim", "../../victim", "..", "a/b", "a\\b"] {
        let r = run(
            &home,
            &["github-token", "-Project", name, "-Remove"],
            Stdin::Held,
        );
        assert_eq!(
            r.code,
            Some(1),
            "A project name of {} bytes: exit code",
            name.len()
        );
        assert_eq!(
            r.out(),
            "",
            "A project name of {} bytes: stdout",
            name.len()
        );
        assert!(
            r.err().starts_with("agentspace: "),
            "A project name of {} bytes: stderr is agentspace's own line",
            name.len()
        );
    }
    assert_eq!(listing(home.path()), before, "Nothing is made or deleted");
    assert!(beside.exists() && in_profile.exists() && inside.exists());
}

// ---- D.4: the project list ----

#[test]
fn a_project_the_list_does_not_name_is_refused_before_stdin_is_read() {
    // No list at all, and a list of another project.
    for list in [None, Some(PROJECTS_OF_ANOTHER)] {
        let home = Home::new();
        if let Some(text) = list {
            put_projects(&home, text);
        }
        assert_refused(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Held,
            "agentspace: Project demo is not in the project list.",
            "A project that is not listed",
        );
    }
}

#[test]
fn gt3_a_project_with_no_repository_is_refused_before_stdin_is_read() {
    let home = Home::new();
    put_projects(&home, PROJECTS_WITHOUT_REPOSITORY);
    assert_refused(
        &home,
        &["github-token", "-Project", "demo"],
        Stdin::Held,
        "agentspace: Project demo has no repository in the project list. Add \"repository\": \"<owner>/<name>\" to its entry first.",
        "A project with no repository",
    );
}

#[test]
fn gt3_a_project_with_no_repository_is_refused_even_when_a_token_is_piped() {
    let home = Home::new();
    put_projects(&home, PROJECTS_WITHOUT_REPOSITORY);
    let piped = format!("{}\n", token());
    let before = listing(home.path());
    let r = run(
        &home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(piped.as_bytes()),
    );
    assert_eq!(r.code, Some(1));
    assert_eq!(r.out(), "");
    assert_eq!(
        r.err(),
        "agentspace: Project demo has no repository in the project list. Add \"repository\": \"<owner>/<name>\" to its entry first.\n"
    );
    assert_eq!(listing(home.path()), before, "Nothing is stored");
    assert!(!holds(&r.stderr, CORE) && !holds(&r.stdout, CORE));
}

// ---- D.5 and D.6: the prompt, and what stdin may hold ----

#[test]
fn the_prompt_names_the_repository_and_the_link_that_makes_the_token() {
    let home = listed_home();
    let r = run(
        &home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(b""),
    );
    assert_eq!(r.out(), demo_prompt(), "The prompt, line by line");
    assert_eq!(r.err(), format!("{NO_TOKEN}\n"));
    assert_eq!(r.code, Some(1));
    // A second project of the list gets its own name, owner and repository in the same lines.
    let r = run(
        &home,
        &["github-token", "-Project", "other"],
        Stdin::Bytes(b""),
    );
    assert_eq!(r.out(), prompt("other", OWNER, "other-repo"));
}

#[test]
fn the_prompt_is_printed_before_stdin_is_read() {
    let home = listed_home();
    let mut command = home.command(&["github-token", "-Project", "demo"]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("The program starts");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut so = child.stdout.take().expect("stdout");
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        let mut buf = [0u8; 256];
        loop {
            match so.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    all.extend_from_slice(&buf[..n]);
                    let _ = tx.send(all.clone());
                }
            }
        }
        all
    });
    let wanted = demo_prompt();
    let started = Instant::now();
    let mut seen = Vec::new();
    while seen != wanted.as_bytes() && started.elapsed() < Duration::from_secs(30) {
        if let Ok(all) = rx.recv_timeout(Duration::from_millis(100)) {
            seen = all;
        }
    }
    let prompt_came_first = seen == wanted.as_bytes();
    // Only then is the token given.
    let _ = stdin.write_all(b"not-a-token\n");
    drop(stdin);
    let status = child.wait().expect("The program ends");
    let all = reader.join().unwrap_or_default();
    assert!(
        prompt_came_first,
        "The prompt MUST be printed while the program waits for stdin"
    );
    assert_eq!(
        all,
        wanted.as_bytes(),
        "Nothing follows the prompt on stdout"
    );
    assert_eq!(status.code(), Some(1));
}

#[test]
fn no_token_on_stdin_is_refused_and_nothing_is_stored() {
    for (label, given) in [
        ("an empty stdin", ""),
        ("a line feed alone", "\n"),
        ("a carriage return and a line feed", "\r\n"),
    ] {
        let home = listed_home();
        let before = listing(home.path());
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(1), "{label}: exit code");
        assert_eq!(
            r.out(),
            demo_prompt(),
            "{label}: stdout is the prompt alone"
        );
        assert_eq!(r.err(), format!("{NO_TOKEN}\n"), "{label}: stderr");
        assert_eq!(listing(home.path()), before, "{label}: nothing is stored");
    }
}

#[test]
fn gt9_a_text_that_is_not_a_token_is_refused_and_not_echoed() {
    let t = token();
    let mut inputs: Vec<(String, String)> = vec![
        ("a word".to_string(), "not-a-token".to_string()),
        (
            "a near token with a prefix before it".to_string(),
            format!("x{t}"),
        ),
        (
            "a near token with text after it".to_string(),
            format!("{t} trailing"),
        ),
        (
            "a near token with a hyphen".to_string(),
            format!("{t}-more"),
        ),
        ("a near token with a dot".to_string(), format!("{t}.more")),
        ("a near token with a quote".to_string(), format!("{t}\"")),
        (
            "a classic token".to_string(),
            format!("ghp_{CORE}abcdefghijklmnopqrstuvwxyz"),
        ),
        (
            "a token with no prefix".to_string(),
            format!("{CORE}noprefix1234"),
        ),
        ("a prefix alone".to_string(), "github_pat_".to_string()),
        (
            "a token of 256 characters".to_string(),
            format!("github_pat_{CORE}{}", "a".repeat(256 - 11 - CORE.len())),
        ),
        (
            "a token with a space inside".to_string(),
            format!("github_pat_{CORE} abc"),
        ),
    ];
    inputs.push((
        "a token with a tab inside".to_string(),
        format!("github_pat_{CORE}\tabc"),
    ));
    for (label, text) in &inputs {
        for ending in ["\n", "\r\n", ""] {
            let home = listed_home();
            let before = listing(home.path());
            let given = format!("{text}{ending}");
            let r = run(
                &home,
                &["github-token", "-Project", "demo"],
                Stdin::Bytes(given.as_bytes()),
            );
            assert_eq!(r.code, Some(1), "{label}: exit code");
            assert_eq!(
                r.out(),
                demo_prompt(),
                "{label}: stdout is the prompt alone"
            );
            assert_eq!(r.err(), format!("{BAD_SHAPE}\n"), "{label}: stderr");
            assert_eq!(
                (holds(&r.stdout, CORE), holds(&r.stderr, CORE)),
                (false, false),
                "{label}: the output holds the planted token"
            );
            assert_eq!(listing(home.path()), before, "{label}: nothing is stored");
        }
    }
}

#[test]
fn gt2_a_text_without_the_prefix_is_not_taken_for_a_token() {
    for text in ["TESTMARKERnoprefix1234", "abcdefghijklmnop", "pat_abcdef"] {
        let home = listed_home();
        let given = format!("{text}\n");
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(1));
        assert_eq!(r.err(), format!("{BAD_SHAPE}\n"));
        assert!(!github_folder(&home).exists(), "Nothing is stored");
    }
}

// ---- D.7: off Windows, a token is not kept ----

#[cfg(not(windows))]
#[test]
fn a_valid_token_is_not_kept_off_windows_and_nothing_is_stored() {
    let t = token();
    for ending in ["\n", "\r\n", ""] {
        let home = listed_home();
        let before = listing(home.path());
        let given = format!("{t}{ending}");
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(1), "Exit code");
        assert_eq!(r.out(), demo_prompt(), "Stdout is the prompt alone");
        assert_eq!(r.err(), format!("{WINDOWS_ONLY}\n"), "Stderr");
        assert!(
            !holds(&r.stdout, CORE) && !holds(&r.stderr, CORE),
            "The output holds the planted token"
        );
        assert_eq!(listing(home.path()), before, "Nothing is stored");
    }
}

// ---- -Quiet: every command takes it, and github-token prints nothing on stdout under it ----

#[test]
fn quiet_withholds_every_line_on_stdout_and_never_a_failure() {
    for quiet in ["-Quiet", "-QUIET", "-quiet"] {
        // -Remove with nothing stored, then with a file there: exit 0, nothing on either stream.
        let home = Home::new();
        let before = listing(home.path());
        let r = run(
            &home,
            &["github-token", "-Project", "demo", "-Remove", quiet],
            Stdin::Held,
        );
        assert_eq!(r.code, Some(0), "{quiet}, nothing stored: exit code");
        assert!(
            r.stdout.is_empty(),
            "{quiet}, nothing stored: stdout MUST be empty"
        );
        assert!(
            r.stderr.is_empty(),
            "{quiet}, nothing stored: stderr MUST be empty"
        );
        assert_eq!(listing(home.path()), before, "{quiet}: nothing is made");

        let file = put_token_file(&home, "demo");
        let r = run(
            &home,
            &[quiet, "github-token", "-Remove", "-Project", "demo"],
            Stdin::Held,
        );
        assert_eq!(r.code, Some(0), "{quiet}, a file stored: exit code");
        assert!(
            r.stdout.is_empty(),
            "{quiet}, a file stored: stdout MUST be empty"
        );
        assert!(
            r.stderr.is_empty(),
            "{quiet}, a file stored: stderr MUST be empty"
        );
        assert!(!file.exists(), "{quiet}: the file MUST be deleted");

        // The store: no prompt, and a failure still prints, after stdin is read as without -Quiet.
        let home = listed_home();
        let r = run(
            &home,
            &["github-token", quiet, "-Project", "demo"],
            Stdin::Bytes(b"not-a-token\n"),
        );
        assert_eq!(r.code, Some(1), "{quiet}, a bad shape: exit code");
        assert!(
            r.stdout.is_empty(),
            "{quiet}, a bad shape: no prompt on stdout"
        );
        assert!(
            r.stderr == format!("{BAD_SHAPE}\n").as_bytes(),
            "{quiet}, a bad shape: stderr MUST be the shape line"
        );
        let r = run(
            &home,
            &["github-token", "-Project", "demo", quiet],
            Stdin::Bytes(b""),
        );
        assert_eq!(r.code, Some(1), "{quiet}, no token: exit code");
        assert!(
            r.stdout.is_empty(),
            "{quiet}, no token: no prompt on stdout"
        );
        assert!(
            r.stderr == format!("{NO_TOKEN}\n").as_bytes(),
            "{quiet}, no token: stderr MUST be the no-token line"
        );

        let given = format!("{}\n", token());
        let r = run(
            &home,
            &["github-token", "-Project", "demo", quiet],
            Stdin::Bytes(given.as_bytes()),
        );
        assert!(
            r.stdout.is_empty(),
            "{quiet}, a token: stdout MUST be empty"
        );
        assert!(
            !holds(&r.stdout, CORE) && !holds(&r.stderr, CORE),
            "{quiet}: the output holds the planted token"
        );
        #[cfg(not(windows))]
        {
            assert_eq!(r.code, Some(1), "{quiet}, a token off Windows: exit code");
            assert!(
                r.stderr == format!("{WINDOWS_ONLY}\n").as_bytes(),
                "{quiet}, a token off Windows: the failure MUST still print"
            );
            assert!(!github_folder(&home).exists(), "{quiet}: nothing is stored");
        }
        #[cfg(windows)]
        {
            assert_eq!(r.code, Some(0), "{quiet}, a token on Windows: exit code");
            assert!(r.stderr.is_empty(), "{quiet}, a token on Windows: stderr");
            assert!(
                token_file(&home, "demo").is_file(),
                "{quiet}: the token is stored"
            );
        }
    }
}

// ---- On Windows: stored encrypted, read back, removed ----

#[cfg(windows)]
mod on_windows {
    use super::*;

    fn stored_line(project: &str) -> (String, String) {
        (
            format!("Stored the GitHub token of {project}, encrypted for this Windows user, on "),
            ".".to_string(),
        )
    }

    /// Whether `text` is the success line, `date` being `YYYY-MM-DD`.
    fn is_stored_line(text: &str, project: &str) -> bool {
        let (head, tail) = stored_line(project);
        let Some(rest) = text.strip_prefix(&head) else {
            return false;
        };
        let Some(date) = rest.strip_suffix(&format!("{tail}\n")) else {
            return false;
        };
        let b = date.as_bytes();
        b.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && b.iter()
                .enumerate()
                .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    }

    fn stored_text(r: &Done, project: &str) -> bool {
        r.out().starts_with(&demo_prompt())
            && is_stored_line(&r.out()[demo_prompt().len()..], project)
    }

    #[test]
    fn a_token_is_stored_through_the_program_and_reads_back_equal() {
        let home = listed_home();
        let secret = token();
        let given = format!("{secret}\n");
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(0), "Exit code");
        assert_eq!(r.err(), "", "Stderr");
        assert!(
            stored_text(&r, "demo"),
            "Stdout is the prompt and the success line"
        );
        assert!(
            !holds(&r.stdout, CORE) && !holds(&r.stderr, CORE),
            "The output holds the planted token"
        );
        let got = agentspace_state::github_token(&profile(&home), "demo")
            .expect("The file reads")
            .expect("There is a token");
        assert_eq!(got.token(), secret, "The token read is the one given");
        let now = agentspace_state::now();
        assert!(
            (now - got.stored_at()).abs() < 600,
            "The time stored is the time of the run"
        );
        assert!(token_file(&home, "demo").is_file());
    }

    #[test]
    fn a_token_that_ends_in_a_carriage_return_and_a_line_feed_is_stored_without_them() {
        let home = listed_home();
        let secret = token_with("crlf");
        let given = format!("{secret}\r\n");
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(0));
        assert!(stored_text(&r, "demo"));
        let got = agentspace_state::github_token(&profile(&home), "demo")
            .unwrap()
            .unwrap();
        assert_eq!(got.token(), secret);
    }

    #[test]
    fn a_second_token_replaces_the_first() {
        let home = listed_home();
        for suffix in ["one", "two"] {
            let given = format!("{}\n", token_with(suffix));
            let r = run(
                &home,
                &["github-token", "-Project", "demo"],
                Stdin::Bytes(given.as_bytes()),
            );
            assert_eq!(r.code, Some(0));
        }
        let got = agentspace_state::github_token(&profile(&home), "demo")
            .unwrap()
            .unwrap();
        assert_eq!(got.token(), token_with("two"));
    }

    #[test]
    fn remove_after_a_store_deletes_the_encrypted_file_and_the_token_no_longer_reads() {
        let home = listed_home();
        let given = format!("{}\n", token());
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(0));
        assert!(token_file(&home, "demo").is_file());

        let r = run(
            &home,
            &["github-token", "-Project", "demo", "-Remove"],
            Stdin::Held,
        );
        assert_eq!(r.code, Some(0));
        assert_eq!(r.out(), "Removed the GitHub token of demo.\n");
        assert_eq!(r.err(), "");
        assert!(
            !token_file(&home, "demo").exists(),
            "The file MUST be deleted"
        );
        assert!(
            matches!(
                agentspace_state::github_token(&profile(&home), "demo"),
                Ok(None)
            ),
            "The token no longer reads"
        );
        let r = run(
            &home,
            &["github-token", "-Project", "demo", "-Remove"],
            Stdin::Held,
        );
        assert_eq!(r.out(), "No GitHub token is stored for demo.\n");
    }

    #[test]
    fn a_token_stored_for_one_project_is_not_the_others() {
        let home = listed_home();
        let given = format!("{}\n", token());
        let r = run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        );
        assert_eq!(r.code, Some(0));
        assert!(matches!(
            agentspace_state::github_token(&profile(&home), "other"),
            Ok(None)
        ));
    }
}

// ---- No output and no file holds the token ----

/// One case runs every kind of invocation of this file with one planted marker, and searches every
/// stdout, every stderr and every file under the throwaway home for it, as UTF-8 and as UTF-16LE.
/// It reports counts and never a value.
#[test]
fn planted_token_reaches_no_output() {
    let t = token();
    let home = Home::with_swimcoach();
    put_projects(&home, PROJECTS_WITH_REPOSITORY);
    let other_home = Home::with_swimcoach();
    put_projects(&other_home, PROJECTS_WITHOUT_REPOSITORY);
    let unlisted_home = Home::with_swimcoach();

    let piped = format!("{t}\n");
    let piped_crlf = format!("{t}\r\n");
    let near = [
        format!("x{t}"),
        format!("{t} trailing"),
        format!("{t}-hyphen"),
        format!("ghp_{CORE}abcdefghijklmnopqrstuvwxyz"),
        format!("{CORE}noprefix"),
    ];
    let assignment = format!("-Project={t}");

    let mut outputs: Vec<Done> = Vec::new();

    // The token as an argument, for several commands and forms (D.1).
    for line in [
        vec!["github-token", "-Project", &t],
        vec!["github-token", "-Project", &t, "-Remove"],
        vec!["github-token", &t],
        vec!["github-token", &assignment],
        vec!["status", "-Host", &t],
        vec!["status", "-Host", "swimcoach", &t],
        vec![&t],
        vec![&assignment],
        vec!["bogus-command", &t],
    ] {
        outputs.push(run(&home, &line, Stdin::Held));
    }

    // The token on stdin: stored (Windows) or refused (elsewhere), and refused when it is a near
    // token, with stdout and stderr read for each.
    outputs.push(run(
        &home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(piped.as_bytes()),
    ));
    outputs.push(run(
        &home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(piped_crlf.as_bytes()),
    ));
    for text in &near {
        let given = format!("{text}\n");
        outputs.push(run(
            &home,
            &["github-token", "-Project", "demo"],
            Stdin::Bytes(given.as_bytes()),
        ));
    }

    // The refusals of the project list, with the token piped: it is never read, and never echoed.
    outputs.push(run(
        &other_home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(piped.as_bytes()),
    ));
    outputs.push(run(
        &unlisted_home,
        &["github-token", "-Project", "demo"],
        Stdin::Bytes(piped.as_bytes()),
    ));

    // -Remove, with the token piped and unread, and the option and project forms that are refused.
    outputs.push(run(
        &home,
        &["github-token", "-Project", "demo", "-Remove"],
        Stdin::Bytes(piped.as_bytes()),
    ));
    outputs.push(run(
        &home,
        &["status", "-Host", "swimcoach", "-Project", "demo"],
        Stdin::Bytes(piped.as_bytes()),
    ));
    outputs.push(run(
        &home,
        &["github-token"],
        Stdin::Bytes(piped.as_bytes()),
    ));

    // Counts only.
    let mut outputs_that_hold_it = 0;
    for r in &outputs {
        if holds(&r.stdout, CORE) || holds(&r.stderr, CORE) {
            outputs_that_hold_it += 1;
        }
    }
    assert_eq!(
        outputs_that_hold_it,
        0,
        "Of {} runs, some output holds the planted token",
        outputs.len()
    );

    let mut files_that_hold_it = 0;
    for h in [&home, &other_home, &unlisted_home] {
        for relative in listing(h.path()) {
            let path = h.path().join(&relative);
            if path.is_file() {
                let bytes = std::fs::read(&path).unwrap_or_default();
                if holds(&bytes, CORE) {
                    files_that_hold_it += 1;
                }
            }
        }
    }
    assert_eq!(
        files_that_hold_it, 0,
        "Some file under a throwaway home holds the planted token"
    );

    // A run that was given the token on stdin and ended with a refusal stored nothing.
    assert!(
        !github_folder(&other_home).exists() && !github_folder(&unlisted_home).exists(),
        "A refusal of the project list stores nothing"
    );
}
