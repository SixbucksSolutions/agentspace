//! The line every run of `down -Unleased` adds to `release.log` as it ends (docs/state.md, "The
//! release log"; D175 K14; E1.08-T02-S04, #0478), and what it MUST NOT change.
//!
//! Every test works in a throwaway home and state folder under the temp folder. A failure message
//! of the command can hold that folder's path, so a comparison that fails prints it as `<home>`.
//! Each plant `ul1` to `ul12` (conformance/operator/plants/README.md) fails the tests its row names.

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use super::*;

const SIGN_IN_LOGGED: &str = "AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.";
const BUSY_LOGGED: &str = "a provisioning run or deploy for 'swimcoach' is running";
const LIVE_LOGGED: &str = "project 'swimcoach' has a live lease on linux/arm64";

fn state_dir(home: &TempHome) -> PathBuf {
    home.ctx().home.join(".agentspace")
}

fn log_path(dir: &Path) -> PathBuf {
    dir.join("release.log")
}

fn masked(home: &TempHome, text: &str) -> String {
    text.replace(home.path().to_string_lossy().as_ref(), "<home>")
}

/// `got` is `want`, byte for byte; a difference is shown with the home's path masked.
fn same(home: &TempHome, label: &str, got: &str, want: &str) {
    assert!(
        got == want,
        "{label}: got {:?}, want {:?}",
        masked(home, got),
        masked(home, want)
    );
}

/// What the log in `dir` holds after `before`: one line, a UTC time of now and one space first,
/// ending in its one LF. Gives the line without its time and LF.
fn one_new_line(home: &TempHome, label: &str, dir: &Path, before: &str) -> String {
    let bytes = std::fs::read(log_path(dir)).unwrap_or_default();
    let text = String::from_utf8(bytes).expect("The log is UTF-8");
    let Some(new) = text.strip_prefix(before) else {
        panic!("{label}: the lines before it were changed");
    };
    let Some(line) = new.strip_suffix('\n') else {
        panic!("{label}: no whole line was added: {:?}", masked(home, new));
    };
    assert!(
        !line.contains(['\n', '\r']),
        "{label}: more than one line was added: {:?}",
        masked(home, line)
    );
    let (time, rest) = line.split_once(' ').expect("A time, then the text");
    let at = agentspace_state::parse_time(time).expect("The line starts with a UTC time");
    assert_eq!(agentspace_state::format_time(at), time, "{label}");
    assert!((now_unix() - at).abs() < 600, "{label}: the time is now's");
    rest.to_string()
}

/// The log in the home's own state folder holds exactly `host=<host> <text>`, with its time.
fn logged(home: &TempHome, label: &str, host: &str, text: &str) {
    let line = one_new_line(home, label, &state_dir(home), "");
    same(home, label, &line, &format!("host={host} {text}"));
}

#[test]
fn an_accepted_stop_is_logged_as_accepted_after_the_lines_there() {
    let home = home_with_cache("log-accepted");
    write_leases(&home, vec![]);
    let before = "2026-12-16T05:00:00Z lease=x stop asked project=swimcoach platform=linux/arm64\n";
    for quiet in [false, true] {
        std::fs::write(log_path(&state_dir(&home)), before).unwrap();
        let rig = Rig::new(&home, quiet, false, vec![ok(json!({}))]);
        rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
        assert_eq!(rig.aws.calls(), vec![stop_line()]);
        let said = if quiet {
            vec![]
        } else {
            vec![format!("Stopping {ID}.")]
        };
        assert_eq!(rig.say.lines(), said);
        let line = one_new_line(&home, "accepted", &state_dir(&home), before);
        assert_eq!(line, "host=swimcoach stop accepted", "quiet={quiet}");
    }
}

#[test]
fn a_host_off_linux_arm64_is_logged_by_its_host_name() {
    let home = home_with_two_platforms("log-host-name");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("agentspace", "linux/amd64")).unwrap();
    assert_eq!(
        rig.aws.calls(),
        vec![format!("ec2 stop-instances --instance-ids {AMD_ID}")]
    );
    assert_eq!(rig.say.lines(), vec![format!("Stopping {AMD_ID}.")]);
    logged(&home, "amd64", "agentspace.linux-amd64", "stop accepted");
}

#[test]
fn a_live_lease_is_logged_in_the_words_of_the_stderr_line() {
    for (state, expires) in [("ready", Some(now_unix() + 600)), ("pending", None)] {
        for quiet in [false, true] {
            let home = home_with_cache("log-live");
            write_leases(&home, vec![lease(1, "swimcoach", state, expires, None)]);
            let rig = Rig::new(&home, quiet, false, vec![]);
            rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
            assert!(rig.aws.calls().is_empty(), "{state}");
            assert_eq!(rig.say.lines(), vec![NOTHING_LIVE], "{state}");
            assert_eq!(
                NOTHING_LIVE,
                format!("agentspace: down -Unleased stopped nothing: {LIVE_LOGGED}.")
            );
            logged(
                &home,
                state,
                "swimcoach",
                &format!("stop not made reason={LIVE_LOGGED}"),
            );
        }
    }
}

#[test]
fn a_held_provision_lock_is_logged_in_the_words_of_the_stderr_line() {
    let home = home_with_cache("log-held");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, true, false, vec![]);
    let _held = hold_swimcoach_lock(&rig);
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert!(rig.aws.calls().is_empty());
    assert_eq!(
        rig.say.lines(),
        vec![format!(
            "agentspace: down -Unleased stopped nothing: {BUSY_LOGGED}."
        )]
    );
    logged(
        &home,
        "held",
        "swimcoach",
        &format!("stop not made reason={BUSY_LOGGED}"),
    );
}

#[test]
fn an_expired_sign_in_is_logged_as_its_own_message() {
    let home = home_with_cache("log-sign-in");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, true, false, vec![Err(AwsError::SignIn)]);
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    assert_eq!(failure.message, SIGN_IN_MESSAGE);
    assert_eq!(failure.caller, CallerFailure::Same);
    assert_eq!(failure.message, format!("agentspace: {SIGN_IN_LOGGED}"));
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert!(rig.say.lines().is_empty());
    logged(
        &home,
        "sign-in",
        "swimcoach",
        &format!("stop failed reason={SIGN_IN_LOGGED}"),
    );
}

#[test]
fn a_stop_that_ec2_refuses_is_logged_with_its_text() {
    let home = home_with_cache("log-refused");
    write_leases(&home, vec![]);
    let refused = Err(AwsError::Failed("Refused.".to_string()));
    let rig = Rig::new(&home, false, false, vec![refused]);
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    assert_eq!(failure.message, "agentspace: Refused.");
    assert_eq!(failure.caller, CallerFailure::CouldNotReach);
    assert!(rig.say.lines().is_empty());
    logged(&home, "refused", "swimcoach", "stop failed reason=Refused.");
}

#[test]
fn a_message_of_several_lines_is_logged_on_one_line() {
    let home = home_with_cache("log-one-line");
    write_leases(&home, vec![]);
    let text = "First.\r\nSecond\tline\u{7} of it\u{85}.\n";
    let refused = Err(AwsError::Failed(text.to_string()));
    let rig = Rig::new(&home, false, false, vec![refused]);
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    assert_eq!(failure.message, format!("agentspace: {text}"));
    logged(
        &home,
        "several lines",
        "swimcoach",
        "stop failed reason=First.??Second?line? of it?.?",
    );
}

/// A failed run's whole message, less its prefix, is what the log holds.
fn failed_as_it_says(home: &TempHome, label: &str, host: &str, rig: &Rig, starts: &str) {
    let failure = rig.run(&unleased(host, "linux/arm64")).unwrap_err();
    assert!(
        failure.message.starts_with(starts),
        "{label}: {}",
        masked(home, &failure.message)
    );
    assert!(failure.message.ends_with('.'), "{label}");
    assert!(rig.aws.calls().is_empty(), "{label}");
    assert!(rig.say.lines().is_empty(), "{label}");
    let reason = failure.message.strip_prefix("agentspace: ").unwrap();
    logged(home, label, host, &format!("stop failed reason={reason}"));
}

#[test]
fn a_lease_state_file_that_is_not_valid_or_is_missing_is_logged() {
    for (label, body) in [("Not valid", Some("not json")), ("Missing", None)] {
        let home = home_with_cache("log-leases");
        if let Some(body) = body {
            std::fs::write(leases_file(&home), body).unwrap();
        }
        let rig = Rig::new(&home, false, false, vec![]);
        failed_as_it_says(
            &home,
            label,
            "swimcoach",
            &rig,
            "agentspace: The lease state file ",
        );
        assert_eq!(leases_file(&home).exists(), body.is_some(), "{label}");
    }
}

#[test]
fn a_registry_that_cannot_be_read_is_logged() {
    let home = home_with_cache("log-registry");
    write_leases(&home, vec![]);
    std::fs::write(hosts_path(&home.ctx().home), "not json").unwrap();
    let rig = Rig::new(&home, false, false, vec![]);
    failed_as_it_says(&home, "Registry", "swimcoach", &rig, "agentspace: ");
}

#[test]
fn a_host_with_no_record_is_logged() {
    let home = home_with_cache("log-no-record");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![]);
    failed_as_it_says(
        &home,
        "No record",
        "nobody",
        &rig,
        "agentspace: Project 'nobody' has no host; provision -Host nobody makes one.",
    );
}

#[test]
fn a_lock_that_cannot_be_taken_is_logged() {
    // A folder at a lock's path is no lock to take.
    let home = home_with_cache("log-run-lock");
    write_leases(&home, vec![]);
    let lock = agentspace_hosts::host_run_lock_path_keyed(
        &home.ctx().home,
        &HostKey::linux_arm64("swimcoach"),
    );
    std::fs::create_dir_all(lock).unwrap();
    let rig = Rig::new(&home, false, false, vec![]);
    let starts = "agentspace: Cannot take the provisioning run's lock of 'swimcoach': ";
    failed_as_it_says(&home, "The run's lock", "swimcoach", &rig, starts);

    let home = home_with_cache("log-lease-lock");
    write_leases(&home, vec![]);
    std::fs::create_dir_all(state_dir(&home).join("leases.lock")).unwrap();
    let rig = Rig::new(&home, false, false, vec![]);
    let starts = "agentspace: Cannot take ";
    failed_as_it_says(&home, "The lease lock", "swimcoach", &rig, starts);
}

#[test]
fn a_missing_state_folder_is_not_made_for_the_line() {
    let home = home_with_cache("log-no-folder");
    let moved = home.path().join("moved");
    let mut rig = Rig::new(&home, false, false, vec![]);
    rig.reach = FakeReach::default().with_state_dir(moved.clone());
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    let want = status::unreadable_message(&moved, "the file does not exist");
    same(&home, "The message", &failure.message, &want);
    assert!(rig.aws.calls().is_empty());
    assert!(rig.say.lines().is_empty());
    assert!(!moved.exists(), "The state folder was made");
    assert!(
        !log_path(&state_dir(&home)).exists(),
        "The line went to the home's folder"
    );
}

#[test]
fn a_lease_state_file_that_is_being_replaced_is_not_said_to_be_missing() {
    let home = home_with_cache("log-replaced");
    let temporary = "leases.json.0123456789abcdef0123456789abcdef.tmp";
    std::fs::write(state_dir(&home).join(temporary), b"x").unwrap();
    let rig = Rig::new(&home, false, false, vec![]);
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    let missing = status::unreadable_message(&state_dir(&home), "the file does not exist");
    assert!(failure.message != missing, "It is said to be missing");
    assert!(rig.aws.calls().is_empty());
}

#[test]
fn the_line_goes_to_the_state_folder_the_leases_are_read_from() {
    let home = home_with_cache("log-state-dir");
    // The home's own folder holds a live lease, which the moved one does not.
    write_leases(&home, vec![lease(1, "swimcoach", "pending", None, None)]);
    let moved = home.path().join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::write(moved.join("leases.json"), "{\"version\":0,\"leases\":[]}\n").unwrap();
    let mut rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.reach = FakeReach::default().with_state_dir(moved.clone());
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert_eq!(rig.say.lines(), vec![format!("Stopping {ID}.")]);
    let line = one_new_line(&home, "moved", &moved, "");
    assert_eq!(line, "host=swimcoach stop accepted");
    assert!(
        !log_path(&state_dir(&home)).exists(),
        "The line went to the home's folder"
    );
}

#[test]
fn a_log_that_cannot_be_written_changes_nothing_of_the_command() {
    // A folder at the log's path cannot be opened as a file.
    let blocked = |name: &str, leases: Vec<Value>| {
        let home = home_with_cache(name);
        write_leases(&home, leases);
        std::fs::create_dir_all(log_path(&state_dir(&home))).unwrap();
        home
    };
    let untouched = |home: &TempHome| {
        let left = std::fs::read_dir(log_path(&state_dir(home))).unwrap();
        assert_eq!(left.count(), 0, "The folder at the log's path was used");
    };

    let home = blocked("log-blocked-stop", vec![]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("swimcoach", "linux/arm64"))
        .expect("The stop succeeds with no log to write");
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert_eq!(rig.say.lines(), vec![format!("Stopping {ID}.")]);
    untouched(&home);

    let live = vec![lease(1, "swimcoach", "pending", None, None)];
    let home = blocked("log-blocked-live", live);
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&unleased("swimcoach", "linux/arm64"))
        .expect("A stop not made succeeds with no log to write");
    assert!(rig.aws.calls().is_empty());
    assert_eq!(rig.say.lines(), vec![NOTHING_LIVE]);
    untouched(&home);

    let home = blocked("log-blocked-failed", vec![]);
    let rig = Rig::new(&home, false, false, vec![Err(AwsError::SignIn)]);
    let failure = rig.run(&unleased("swimcoach", "linux/arm64")).unwrap_err();
    assert_eq!(failure.message, SIGN_IN_MESSAGE);
    assert!(rig.say.lines().is_empty());
    untouched(&home);
}

#[test]
fn a_down_without_unleased_writes_no_line() {
    let home = home_with_cache("log-plain");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&request(Command::Down)).unwrap();
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert_eq!(rig.reach.calls(), vec!["access swimcoach".to_string()]);
    assert!(!log_path(&state_dir(&home)).exists(), "Plain down");

    let rig = Rig::new(&home, false, false, vec![Err(AwsError::SignIn)]);
    rig.run(&request(Command::Down)).unwrap_err();
    assert!(!log_path(&state_dir(&home)).exists(), "A plain down failed");

    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&all_request(Command::Down)).unwrap();
    assert_eq!(rig.aws.calls(), vec![stop_line()]);
    assert!(!log_path(&state_dir(&home)).exists(), "Down -All");
}

/// An AWS CLI that, at the stop, records whether `release.log` is there yet.
struct LogAtTheStop {
    log: PathBuf,
    seen: std::cell::RefCell<Vec<bool>>,
}

impl Aws for LogAtTheStop {
    fn call(&self, _call: &Call) -> Result<Value, AwsError> {
        self.seen.borrow_mut().push(self.log.exists());
        Ok(json!({}))
    }
}

#[test]
fn the_line_is_written_once_ec2_has_answered_and_not_before() {
    let home = home_with_cache("log-order");
    write_leases(&home, vec![]);
    let rig = Rig::new(&home, false, false, vec![]);
    let aws = LogAtTheStop {
        log: log_path(&state_dir(&home)),
        seen: Default::default(),
    };
    done(dispatch(
        &unleased("swimcoach", "linux/arm64"),
        &Parts {
            ctx: &rig.ctx,
            ca_env: &rig.ca_env,
            say: &rig.say,
            report: &rig.say,
            aws: &aws,
            remote: &rig.remote,
            clock: &rig.clock,
            reach: &rig.reach,
        },
    ))
    .unwrap();
    assert_eq!(*aws.seen.borrow(), vec![false], "One call, and no line yet");
    logged(&home, "after", "swimcoach", "stop accepted");
}

// ---- Through the whole program, `run`, with every variable it reads a test's own ----

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Runs the program on `line` in `home`, with its state folder at `state`, and the AWS CLI, ssh
/// and scp named as a file that does not exist, so nothing real can be reached. Gives the exit
/// code, stdout and stderr.
fn program(home: &TempHome, state: &Path, line: &[&str]) -> (i32, String, String) {
    let missing = home.path().join("no-such-program");
    let vars: Vec<(&str, PathBuf)> = vec![
        ("USERPROFILE", home.ctx().home),
        ("SystemRoot", home.path().join("root")),
        ("AGENTSPACE_STATE_DIR", state.to_path_buf()),
        ("AGENTSPACE_SSH_DIR", home.path().join("ssh")),
        ("AGENTSPACE_AWS_CMD", missing.clone()),
        ("AGENTSPACE_SSH_CMD", missing.clone()),
        ("AGENTSPACE_SCP_CMD", missing),
    ];
    let lookup = |name: &str| {
        vars.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| value.clone().into_os_string())
    };
    let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    let err = Captured::default();
    let code = crate::run(&args, &lookup, &mut out, Box::new(err.clone()));
    let err = err.0.lock().unwrap().clone();
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn the_program_logs_to_its_own_state_folder_and_says_what_it_did() {
    let home = home_with_cache("log-program");
    let state = home.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("leases.json"), "{\"version\":0,\"leases\":[]}\n").unwrap();
    let line = ["down", "-Host", "swimcoach", "-Unleased", "-Quiet"];
    let (code, out, err) = program(&home, &state, &line);
    assert_eq!((code, out.as_str()), (1, ""));
    let missing = home.path().join("no-such-program");
    let said = format!(
        "AGENTSPACE_AWS_CMD names {}, which cannot be run.",
        missing.display()
    );
    same(&home, "Stderr", &err, &format!("agentspace: {said}\n"));
    let logged = one_new_line(&home, "The program", &state, "");
    let want = format!("host=swimcoach stop failed reason={said}");
    same(&home, "The line", &logged, &want);
    assert!(!log_path(&state_dir(&home)).exists());
}

#[test]
fn a_usage_error_of_unleased_writes_no_line() {
    let home = home_with_cache("log-usage");
    let state = home.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("leases.json"), "{\"version\":0,\"leases\":[]}\n").unwrap();
    for (line, said) in [
        (
            vec!["down", "-Unleased"],
            "agentspace: down -Unleased needs -Host <project>.\n",
        ),
        (
            vec!["down", "-All", "-Unleased"],
            "agentspace: -Unleased and -All cannot be given together.\n",
        ),
        (
            vec!["status", "-Host", "swimcoach", "-Unleased"],
            "agentspace: -Unleased applies to down alone.\n",
        ),
    ] {
        let (code, out, err) = program(&home, &state, &line);
        assert_eq!((code, out.as_str(), err.as_str()), (1, "", said));
        assert!(!log_path(&state).exists(), "{line:?}");
        assert!(!log_path(&state_dir(&home)).exists(), "{line:?}");
    }
}
