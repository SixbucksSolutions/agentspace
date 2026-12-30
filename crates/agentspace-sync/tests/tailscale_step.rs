//! The tests of a full run's `tailscale` step and of its two requests to Tailscale (`tailscale.rs`,
//! `tailscale_key.rs`; D208 S11, S12, #0562).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **They are here, and not in the library, because they start real programs** (D162 R2, #0402;
//!   `tailscale_step/stand_in.rs`). No test here takes a lock.
//! - **The code under test is the library's own source**, compiled into this binary by its path, since the
//!   step is private to the library. The one function it uses from elsewhere there, `log_reason`, is held
//!   to the library's text by [`log_reason_is_the_librarys_own`].
//! - **No test reaches Tailscale, AWS or a host.** `ssh` and `curl` are one stand-in program, built here
//!   (`tailscale_step/stand_in.rs.txt`), and the client is made up.
//! - **Every case is held to the step's secrecy at its end** ([`Done::check_secrecy`]): the three made-up
//!   secrets are looked for in all it said, logged, passed as an argument, put in an environment or left
//!   in a file, and each stdin is held to the one secret that MAY be in it.
//! - **A test MUST NOT print a secret**, though each here is made up.

#[path = "../src/limited.rs"]
mod limited;
#[path = "tailscale_step/provision.rs"]
mod provision;
#[expect(
    dead_code,
    reason = "What only the library itself calls is unused here"
)]
#[path = "../src/tailscale.rs"]
mod tailscale;
#[expect(
    dead_code,
    reason = "The library alone gives a request its whole time, and a test gives one its own"
)]
#[path = "../src/tailscale_key.rs"]
mod tailscale_key;

#[path = "tailscale_step/key.rs"]
mod key;
#[path = "tailscale_step/stand_in.rs"]
mod stand_in;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use agentspace_hosts::HostKey;
use agentspace_operator_api::{CallerFailure, CallerLine, Failure, Mode, Say};
use agentspace_run::Program;
use agentspace_state::{TailscaleClient, TailscaleFailure};

use stand_in::{KEY, MARKER, Said, StandIn, client, key_answer, token_answer};
use tailscale::{Limits, Told, Tools, set_up};

/// The function the step uses from `provision.rs` is a copy here, and MUST stay the library's own.
#[test]
fn log_reason_is_the_librarys_own() {
    let text = |source: &str| source.replace("\r\n", "\n");
    let copy = text(include_str!("tailscale_step/provision.rs"));
    let function = copy.split_once("pub(crate) fn ").expect("The copy").1;
    let library = text(include_str!("../src/provision.rs"));
    assert!(function.starts_with("log_reason("));
    assert!(library.contains(function), "The copy is not the library's");
}

// ---- The step --------------------------------------------------------------------------------

/// What a person is told and what the log gets, in the order they come.
#[derive(Default)]
struct Lines(RefCell<Vec<String>>);

impl Lines {
    fn add(&self, line: String) {
        self.0.borrow_mut().push(line);
    }
}

impl Say for Lines {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _: Option<CallerLine>) {
        self.add(format!("progress: {person}"));
    }
    fn warning(&self, person: &str) {
        self.add(format!("warning: {person}"));
    }
    fn detail(&self, text: &str) {
        self.add(format!("detail: {text}"));
    }
}

/// One case: what the host and Tailscale answer, whether the host is held at each read of the leases,
/// and the client stored.
struct Case {
    ssh: Vec<Said>,
    curl: Vec<Said>,
    /// The reads that answer `true`, or fail, from 1.
    held_at: Option<usize>,
    unread_at: Option<usize>,
    client: fn() -> Result<Option<TailscaleClient>, TailscaleFailure>,
    limits: Limits,
    /// What the check of the viewer gives.
    viewer_works: bool,
    curl_is_missing: bool,
}

const ADDRESS: &str = "100.101.102.103\r\n";
const INSTALLED: &str = "Tailscale is set up.\r\n";
const JOINED: &str = "The host is joined.\r\n";

fn not_joined() -> Said {
    Said::with(11, "This host is not joined.\r\n")
}

const LONG: Duration = Duration::from_secs(20);

impl Case {
    /// A host that has not joined, and all goes well.
    fn new() -> Case {
        Case {
            ssh: vec![not_joined(), Said::ok(INSTALLED), Said::ok(JOINED)],
            curl: vec![token_answer(), key_answer()],
            held_at: None,
            unread_at: None,
            client: || Ok(Some(client())),
            limits: Limits {
                address: LONG,
                install: LONG,
                join: LONG,
                request: LONG,
            },
            viewer_works: true,
            curl_is_missing: false,
        }
    }

    fn run(&self) -> Done {
        let key = HostKey::new("gpu", "windows/amd64");
        let (ssh, curl) = (
            StandIn::new("ssh", &self.ssh),
            StandIn::new("curl", &self.curl),
        );
        let lines = Lines::default();
        let (reads, checks) = (Cell::new(0), Cell::new(0));
        let result = set_up(
            &Tools {
                client: &self.client,
                ssh: &|| Ok(ssh.program()),
                curl: &|| {
                    Ok(if self.curl_is_missing {
                        Program::default(PathBuf::from("no-such-curl"))
                    } else {
                        curl.program()
                    })
                },
                limits: self.limits,
            },
            &Told {
                say: &lines,
                note: &|outcome, reason| {
                    let reason = reason.map(|r| format!(" reason={r}")).unwrap_or_default();
                    lines.add(format!("log: {outcome}{reason}"));
                },
                held: &|| {
                    reads.set(reads.get() + 1);
                    if self.unread_at == Some(reads.get()) {
                        return Err(failure("agentspace: The leases could not be read."));
                    }
                    Ok(self.held_at == Some(reads.get()))
                },
            },
            &key,
            &|| {
                checks.set(checks.get() + 1);
                if self.viewer_works {
                    Ok(())
                } else {
                    Err(failure("agentspace: The viewer does not work."))
                }
            },
        );
        let done = Done {
            result: result.map_err(|f| f.message),
            lines: lines.0.into_inner(),
            checks: checks.get(),
            reads: reads.get(),
            ssh,
            curl,
        };
        done.check_secrecy();
        done
    }
}

fn failure(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        caller: CallerFailure::Same,
    }
}

struct Done {
    result: Result<(), String>,
    lines: Vec<String>,
    /// How many times the viewer was checked again.
    checks: usize,
    reads: usize,
    ssh: StandIn,
    curl: StandIn,
}

impl Done {
    /// D208 S11's secrecy, for every case: no secret where none MAY be.
    fn check_secrecy(&self) {
        let said = self.lines.iter().chain(self.result.as_ref().err());
        for line in said {
            assert!(
                !line.contains(MARKER) && !line.contains("tskey-") && !line.contains("://"),
                "A secret or a link was said or logged"
            );
        }
        self.ssh.check_secrecy();
        self.curl.check_secrecy();
        for n in 1..=self.ssh.runs() {
            let stdin = self.ssh.stdin(n);
            let is_join = self.ssh.args(n).last().unwrap().contains(" -Join ");
            let want = if is_join {
                format!("{KEY}\n")
            } else {
                String::new()
            };
            assert!(
                stdin == want || (is_join && stdin.is_empty()),
                "A host was sent something else than its key"
            );
        }
        if self.curl.runs() > 1 {
            assert!(!self.curl.stdin(2).contains("tskey-client-"));
        }
    }

    /// The step's own lines, after its first two.
    fn after_begun(&self) -> &[String] {
        assert_eq!(
            self.lines[..2],
            [
                "progress: Setting up Tailscale on the host of 'gpu.windows-amd64'...",
                "log: begun"
            ]
        );
        &self.lines[2..]
    }

    /// Holds the case to a warning alone, and the run to going on.
    fn assert_warned(&self, message: &str) {
        assert_eq!(self.result, Ok(()));
        let lines = self.after_begun();
        let lines = match lines.first() {
            Some(first) if first.starts_with("log: installed") => &lines[1..],
            _ => lines,
        };
        assert_eq!(
            lines,
            [
                format!("log: warning reason={message}"),
                format!("warning: agentspace: {message}")
            ]
        );
    }

    fn assert_skipped(&self, why: &str) {
        assert_eq!(self.result, Ok(()));
        let lines = self.after_begun();
        assert_eq!(
            lines[lines.len() - 2..],
            [
                format!("log: skipped reason={why}"),
                format!("progress: {why}")
            ]
        );
    }

    /// How many times ssh and curl ran, and how many times the viewer was checked.
    fn counts(&self) -> [usize; 3] {
        [self.ssh.runs(), self.curl.runs(), self.checks]
    }
}

const HELD: &str = "The host is serving other leases, so its Tailscale was left as it is.";
const SCRIPT: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1";

#[test]
fn a_host_that_has_not_joined_joins_by_its_own_key() {
    let done = Case::new().run();
    assert_eq!(done.result, Ok(()));
    assert_eq!(
        done.after_begun(),
        [
            "log: installed reason=Tailscale is set up.",
            "log: done reason=The host is joined."
        ]
    );
    assert_eq!(done.counts(), [3, 2, 1]);
    assert_eq!(done.reads, 4);
    for (n, form) in [
        (1, "-Address"),
        (2, "-Install"),
        (3, "-Join -Name gpu-windows-amd64 -KeyStdin"),
    ] {
        assert_eq!(
            done.ssh.args(n),
            [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "ClearAllForwardings=yes",
                "agentspace-host.gpu.windows-amd64",
                &format!("{SCRIPT} {form}")
            ]
        );
    }
    assert!(
        done.ssh.stdin(3) == format!("{KEY}\n"),
        "The key was not sent"
    );
}

#[test]
fn a_host_that_has_joined_is_set_up_and_asks_for_no_key() {
    for address in ["100.64.0.0\n", "100.127.255.255\r\n", ADDRESS] {
        let mut case = Case::new();
        case.ssh = vec![Said::ok(address), Said::ok(INSTALLED)];
        let done = case.run();
        assert_eq!(done.result, Ok(()));
        assert_eq!(
            done.after_begun(),
            [
                "log: installed reason=Tailscale is set up.",
                "log: done reason=The host had joined already."
            ]
        );
        assert_eq!(
            done.counts(),
            [2, 0, 1],
            "The viewer is checked after an install"
        );
    }
}

#[test]
fn without_a_client_the_host_is_set_up_and_no_key_is_asked_for() {
    for client in [
        (|| Ok(None)) as fn() -> Result<Option<TailscaleClient>, TailscaleFailure>,
        || Err(TailscaleFailure::Unsupported),
    ] {
        let mut case = Case::new();
        case.client = client;
        let done = case.run();
        done.assert_skipped("No Tailscale client is stored, so the host was not joined. To join it, run agentspace-operator desktop -Host gpu -Join.");
        assert_eq!(done.counts(), [2, 0, 1]);
    }
}

#[test]
fn a_client_that_cannot_be_used_is_a_warning() {
    let mut case = Case::new();
    case.client = || Err(TailscaleFailure::NotDecrypted);
    let done = case.run();
    done.assert_warned("The stored Tailscale client could not be used, so the host was not joined: The Tailscale client could not be decrypted for this Windows user.");
    assert_eq!(done.counts(), [2, 0, 1]);
}

/// The leases are read at the start, and again right before the install, the key and the join: nothing
/// after the read that found one is done.
#[test]
fn a_held_host_is_left_as_it_is_at_every_step() {
    for (at, counts) in [
        (1, [0, 0, 0]),
        (2, [1, 0, 0]),
        (3, [2, 0, 1]),
        (4, [2, 2, 1]),
    ] {
        let mut case = Case::new();
        case.held_at = Some(at);
        let done = case.run();
        done.assert_skipped(HELD);
        assert_eq!(done.counts(), counts, "Held at read {at}");
        case.held_at = None;
        case.unread_at = Some(at);
        let done = case.run();
        done.assert_warned("Whether the host is serving other leases could not be read, so its Tailscale was left as it is: The leases could not be read.");
        assert_eq!(done.counts(), counts, "Unread at read {at}");
    }
}

/// DCV is checked again after an install or a join that was started, however it ended, and its failure
/// is the step's.
#[test]
fn a_viewer_that_no_longer_works_fails_the_run_whatever_became_of_the_join() {
    let mut cases = [Case::new(), Case::new(), Case::new(), Case::new()];
    cases[1].ssh[1] = Said::with(1, "Tailscale was not installed.\n");
    cases[2].ssh[2] = Said::with(255, "");
    cases[3].ssh = vec![Said::ok(ADDRESS), Said::ok(INSTALLED)];
    for (n, case) in cases.iter_mut().enumerate() {
        case.viewer_works = false;
        let done = case.run();
        assert_eq!(done.checks, 1, "Case {n}");
        assert_eq!(
            done.result,
            Err("agentspace: The viewer does not work.".to_string()),
            "Case {n}"
        );
    }
    // Where nothing was started, nothing can have stopped it.
    let mut unasked = Case::new();
    unasked.viewer_works = false;
    unasked.ssh[0] = Said::with(255, "");
    let done = unasked.run();
    assert_eq!((done.checks, done.result), (0, Ok(())));
}

#[test]
fn a_host_that_cannot_be_asked_is_a_warning_and_nothing_more_is_done() {
    for (said, what) in [
        (Said::with(255, "x\n"), "the connection failed."),
        (Said::ok(""), "its answer could not be read."),
        (Said::ok("192.168.1.1\n"), "its answer could not be read."),
        (Said::ok("100.63.0.1\n"), "its answer could not be read."),
        (Said::ok("100.128.0.1\n"), "its answer could not be read."),
        (Said::ok("a\n100.64.0.1\n"), "its answer could not be read."),
        (Said::with(1, "It broke.\n"), "its script ended with 1."),
        (Said::with(12, "https://x\n"), "its script ended with 12."),
    ] {
        let mut case = Case::new();
        case.ssh = vec![said];
        let done = case.run();
        done.assert_warned(&format!(
            "The host could not be asked about Tailscale: {what}"
        ));
        assert_eq!(done.counts(), [1, 0, 0]);
    }
}

#[test]
fn a_host_that_is_not_set_up_yet_is_not_joined_and_goes_on() {
    let mut case = Case::new();
    case.ssh[0] = Said::with(10, "Tailscale is not set up.\n");
    assert_eq!(case.run().counts(), [3, 2, 1]);
}

#[test]
fn an_install_that_fails_or_needs_a_restart_is_a_warning_and_no_join() {
    for code in [3010, 194] {
        if cfg!(not(windows)) && code > 255 {
            // A system whose exit codes have 8 bits makes the other of it.
            continue;
        }
        let mut case = Case::new();
        case.ssh[1] = Said::with(code, "A restart is needed.\n");
        let done = case.run();
        done.assert_warned("Tailscale was installed on the host, which needs a restart before it can join, so it was not joined.");
        assert_eq!(done.counts(), [2, 0, 1]);

        // One that had joined is not said not to have.
        let mut case = Case::new();
        case.ssh[0] = Said::ok("100.64.0.1\n");
        case.ssh[1] = Said::with(code, "A restart is needed.\n");
        let done = case.run();
        done.assert_warned(
            "Tailscale was installed on the host, which has joined and needs a restart.",
        );
        assert_eq!(done.counts(), [2, 0, 1]);
    }
    for (said, what) in [
        (
            Said::with(1, "one\nThe download\tfailed.\r\n\r\n"),
            "The download?failed.",
        ),
        (Said::with(2, ""), "its script ended with 2."),
        (Said::with(255, "x\n"), "the connection failed."),
    ] {
        let mut case = Case::new();
        case.ssh[1] = said;
        let done = case.run();
        done.assert_warned(&format!("Tailscale was not set up on the host: {what}"));
        assert_eq!(done.counts(), [2, 0, 1]);
    }
}

/// The client's secret is given to no program where there is no curl, and the host is not disturbed by it.
#[test]
fn a_missing_curl_is_a_warning() {
    let mut case = Case::new();
    case.curl_is_missing = true;
    let done = case.run();
    done.assert_warned(
        "Tailscale gave no key for the host, so it was not joined: Could not run no-such-curl.",
    );
    assert_eq!(done.counts(), [2, 0, 1]);
}

#[test]
fn tailscales_refusals_are_warnings() {
    let refusal = Said::ok(&format!("{{\"message\":\"{KEY}\"}}\n403"));
    for (curl, runs, what) in [
        (
            vec![refusal.clone()],
            1,
            "it answered HTTP 403 when asked for an access token. The stored client may have been revoked: agentspace-operator tailscale-client stores another.",
        ),
        (
            vec![token_answer(), refusal],
            2,
            "it answered HTTP 403 when asked for a key. The stored client needs Write for Auth Keys and the tag tag:agentspace-gpu, which must be in the tailnet's policy.",
        ),
        (
            vec![Said::ok("no\n200")],
            1,
            "its answer could not be read when asked for an access token.",
        ),
    ] {
        let mut case = Case::new();
        case.curl = curl;
        let done = case.run();
        done.assert_warned(&format!(
            "Tailscale gave no key for the host, so it was not joined: {what}"
        ));
        assert_eq!(done.counts(), [2, runs, 1]);
    }
}

/// A line of the host's that could hold the key or a link is never shown, on a success or a failure.
#[test]
fn what_a_join_says_is_shown_only_when_it_holds_no_key_and_no_link() {
    let not_shown = "and what it said is not shown.";
    for hidden in [
        KEY.to_string(),
        "Open https://login.example/a".to_string(),
        format!("bad key {}", &KEY[KEY.len() - 12..]),
        "tskey-auth-x".to_string(),
    ] {
        for code in [0, 1] {
            let mut case = Case::new();
            case.ssh[2] = Said::with(code, &format!("{hidden}\r\n"));
            let done = case.run();
            let what = format!("its script ended with {code}, {not_shown}");
            if code == 0 {
                assert_eq!(done.lines.last(), Some(&format!("log: done reason={what}")));
            } else {
                done.assert_warned(&format!("The host did not join Tailscale: {what}"));
            }
        }
    }
    for (said, what) in [
        (
            Said::with(1, "This host was not joined.\n"),
            "This host was not joined.",
        ),
        (Said::with(12, ""), "its script ended with 12."),
        (Said::with(255, ""), "the connection failed."),
    ] {
        let mut case = Case::new();
        case.ssh[2] = said;
        let done = case.run();
        done.assert_warned(&format!("The host did not join Tailscale: {what}"));
        assert_eq!(done.counts(), [3, 2, 1]);
    }
}

#[test]
fn each_thing_that_does_not_end_is_ended_at_its_limit() {
    let short = Duration::from_millis(400);
    let slow = |mut said: Said| {
        said.wait_ms = 60_000;
        said
    };
    let mut cases = [Case::new(), Case::new(), Case::new(), Case::new()];
    cases[0].ssh[0] = slow(not_joined());
    cases[0].limits.address = short;
    cases[1].ssh[1] = slow(Said::ok(INSTALLED));
    cases[1].limits.install = short;
    cases[2].ssh[2] = slow(Said::ok(JOINED));
    cases[2].limits.join = short;
    cases[3].curl[1] = slow(key_answer());
    // The first of the two requests MUST end by it, on a loaded machine too.
    cases[3].limits.request = Duration::from_secs(8);
    for (case, (message, checks)) in cases.iter().zip([
        ("The host could not be asked about Tailscale: it did not end within 120 seconds.", 0),
        ("Tailscale was not set up on the host: it did not end within 15 minutes.", 1),
        ("The host did not join Tailscale: it did not end within 10 minutes.", 1),
        ("Tailscale gave no key for the host, so it was not joined: no answer came within 40 seconds when asked for a key.", 1),
    ]) {
        let started = Instant::now();
        let done = case.run();
        assert!(started.elapsed() < Duration::from_secs(30), "It was waited for");
        done.assert_warned(message);
        assert_eq!(done.checks, checks);
    }
}

#[test]
fn a_program_that_cannot_be_started_is_a_warning_and_disturbs_nothing() {
    let missing = || Ok(Program::default(PathBuf::from("no-such-program")));
    let unfound = || {
        Err(failure(
            "agentspace: AGENTSPACE_SSH_CMD names x, which cannot be run.",
        ))
    };
    for (ssh, what) in [
        (
            &missing as &dyn Fn() -> Result<Program, Failure>,
            "Could not run no-such-program.",
        ),
        (&unfound, "AGENTSPACE_SSH_CMD names x, which cannot be run."),
    ] {
        let lines = Lines::default();
        let result = set_up(
            &Tools {
                client: &|| Ok(Some(client())),
                ssh,
                curl: &|| panic!("curl is not looked for"),
                limits: Case::new().limits,
            },
            &Told {
                say: &lines,
                note: &|_, _| {},
                held: &|| Ok(false),
            },
            &HostKey::new("gpu", "windows/amd64"),
            &|| panic!("The viewer is not checked"),
        );
        assert!(result.is_ok());
        assert_eq!(
            lines.0.borrow()[1],
            format!("warning: agentspace: The host could not be asked about Tailscale: {what}")
        );
    }
}
