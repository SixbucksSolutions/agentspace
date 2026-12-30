//! The read of the sign-in's end (docs/keeper.md, The sign-in's end; D215 E1 to E3; D216 P7),
//! against a fake runner and a fake clock, and against the real runner with a `/bin/sh` stand-in on
//! Linux.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every file is in a throwaway
//! folder under the test's temp folder, the environment is the test's own map, and no test reaches
//! AWS or reads a real AWS settings file. Fixtures name made-up values.

use crate::idle::{IdleCall, IdleRun, IdleRunError, IdleRunner, IdleSetup};
use crate::sign_in::{
    READ_FILE, SignInChecks, ThreadSignInChecks, end_line, newest_end, read_record,
};
use agentspace_keeper_api::Clock;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 2026-12-27T15:00:00Z, the read's time unless a test moves it: 10:00am at [`est`].
const NOW_TEXT: &str = "2026-12-27T15:00:00Z";
const DAY: i64 = 86_400;
const LIMIT: Duration = Duration::from_secs(60);

fn now_s() -> i64 {
    agentspace_state::parse_time(NOW_TEXT).unwrap()
}

/// A zone 5 hours west of UTC at every instant.
fn est(_: i64) -> Option<i32> {
    Some(-5 * 3600)
}

/// The instant the daylight saving zone below changes at, 2027-03-14T07:00:00Z.
const SPRING: i64 = 1_805_007_600;

/// A zone 5 hours west of UTC before [`SPRING`] and 4 hours west from it on.
fn eastern(unix: i64) -> Option<i32> {
    Some(if unix < SPRING { -5 } else { -4 } * 3600)
}

/// A system that gives no offset.
fn no_zone(_: i64) -> Option<i32> {
    None
}

// ---------------------------------------------------------------------------------------------
// The fakes.

struct FakeClock {
    s: AtomicI64,
    mono_s: AtomicU64,
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        self.s.load(Ordering::SeqCst) * 1000
    }
    fn monotonic(&self) -> Duration {
        Duration::from_secs(self.mono_s.load(Ordering::SeqCst))
    }
    fn sleep(&self, _: Duration) {}
}

type Answer = Result<IdleRun, IdleRunError>;

fn out(exit: i32, stdout: &str) -> Answer {
    Ok(IdleRun {
        exit,
        stdout: stdout.as_bytes().to_vec(),
        stderr: Vec::new(),
    })
}

fn err(exit: i32, stderr: &str) -> Answer {
    Ok(IdleRun {
        exit,
        stdout: Vec::new(),
        stderr: stderr.as_bytes().to_vec(),
    })
}

/// One `items` entry.
fn entry(issued: i64, expires: i64) -> String {
    entry_of("ACTIVE", issued, expires)
}

/// One `items` entry of the given status.
fn entry_of(status: &str, issued: i64, expires: i64) -> String {
    format!(r#"{{"status":"{status}","issuedAt":{issued},"expiresAt":{expires}}}"#)
}

/// An answer that holds these entries, as they are written.
fn answer(entries: &[String]) -> String {
    format!("{{\"items\":[{}]}}\n", entries.join(","))
}

fn items(entries: &[(i64, i64)]) -> String {
    let all: Vec<String> = entries.iter().map(|(i, e)| entry(*i, *e)).collect();
    answer(&all)
}

/// An answer with one sign-in that ends `seconds` after [`NOW_TEXT`].
fn ends_in(seconds: i64) -> Answer {
    out(0, &items(&[(now_s() - 100 * DAY, now_s() + seconds)]))
}

/// What a call recorded.
#[derive(Debug, Clone)]
struct Seen {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    bound: Duration,
    may_be_cut: bool,
    env: usize,
}

/// The settings the fake `aws` answers from, and what it was asked.
struct Script {
    stacks: Mutex<Answer>,
    run_command: Mutex<Answer>,
    region: Mutex<Answer>,
    list: Mutex<Answer>,
    calls: Mutex<Vec<Seen>>,
    /// How many seconds of the clock each call takes.
    takes_s: AtomicU64,
    /// A call panics.
    panics: AtomicBool,
    /// Each call waits for the keeper's end, then answers what it would have.
    blocks: AtomicBool,
    clock: Arc<FakeClock>,
}

impl IdleRunner for Script {
    fn run(&self, call: &IdleCall) -> Answer {
        self.calls.lock().unwrap().push(Seen {
            program: call.program.to_path_buf(),
            args: call.args.to_vec(),
            cwd: call.cwd.to_path_buf(),
            bound: call.bound,
            may_be_cut: call.ending.is_some(),
            env: call.env.len(),
        });
        assert!(!self.panics.load(Ordering::SeqCst), "Boom in the read.");
        if self.blocks.load(Ordering::SeqCst) {
            let until = Instant::now() + LIMIT;
            while !call.ending.is_some_and(|e| e.load(Ordering::SeqCst)) {
                assert!(Instant::now() < until, "The keeper never ended");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        self.clock
            .mono_s
            .fetch_add(self.takes_s.load(Ordering::SeqCst), Ordering::SeqCst);
        // The call's own arguments follow a batch's three.
        let own: Vec<&str> = call
            .args
            .iter()
            .map(String::as_str)
            .skip_while(|a| *a != "configure" && *a != "signin")
            .collect();
        let answer = match own.as_slice() {
            [
                "configure",
                "get",
                "source_profile",
                "--profile",
                "agentspace-stacks",
            ] => &self.stacks,
            [
                "configure",
                "get",
                "source_profile",
                "--profile",
                "agentspace-run-command",
            ] => &self.run_command,
            ["configure", "get", "region", ..] => &self.region,
            ["signin", "list-sessions", ..] => &self.list,
            _ => return out(99, ""),
        };
        answer.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------------------------
// The place and the world.

struct Place {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    state: PathBuf,
    vars: Vec<(&'static str, OsString)>,
}

/// Writes a file that the finder of the AWS CLI takes for a program. No fake runner starts it.
fn program_file(path: &Path) {
    std::fs::write(path, b"stand-in").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

impl Place {
    /// A place whose `AGENTSPACE_AWS_CMD` names a stand-in's file.
    fn new() -> Place {
        let mut p = Place::bare();
        let aws = p.root.join("planted-aws-stand-in.exe");
        program_file(&aws);
        p.vars.push(("AGENTSPACE_AWS_CMD", aws.into_os_string()));
        p
    }

    /// A place with no variable of the AWS CLI's.
    fn bare() -> Place {
        let tmp = tempfile::Builder::new()
            .prefix("agentspace-keeper-unit-sign-in-planted-")
            .tempdir()
            .unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        let state = root.join("state");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        Place {
            _tmp: tmp,
            root,
            home,
            state,
            vars: Vec::new(),
        }
    }

    fn setup(&self) -> IdleSetup {
        let var = |name: &str| {
            self.vars
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
        };
        IdleSetup::new(
            &var,
            &self.root,
            &self.root.join("bin").join("agentspace-keeper.exe"),
            &self.home,
            &self.state,
            &self.root.join("ssh"),
        )
    }

    /// `idle.log`'s lines without their times.
    fn lines(&self) -> Vec<String> {
        std::fs::read_to_string(self.state.join("idle.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    }

    fn record(&self) -> Option<String> {
        std::fs::read_to_string(self.state.join(READ_FILE)).ok()
    }

    /// The state folder's names, sorted.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.state)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

struct World {
    script: Arc<Script>,
    clock: Arc<FakeClock>,
}

/// A world whose settings give `agentspace-stacks` the source profile `planted-profile`, the region
/// `us-west-2`, and one sign-in that ends in 6 days.
fn world() -> World {
    let clock = Arc::new(FakeClock {
        s: AtomicI64::new(now_s()),
        mono_s: AtomicU64::new(1000),
    });
    let script = Arc::new(Script {
        stacks: Mutex::new(out(0, "planted-profile\n")),
        run_command: Mutex::new(out(0, "planted-other\n")),
        region: Mutex::new(out(0, "us-west-2\n")),
        list: Mutex::new(ends_in(6 * DAY)),
        calls: Mutex::new(Vec::new()),
        takes_s: AtomicU64::new(0),
        panics: AtomicBool::new(false),
        blocks: AtomicBool::new(false),
        clock: clock.clone(),
    });
    World { script, clock }
}

/// The line of the sign-in that ends in 6 days, at [`est`].
const SIX_DAYS: &str = "sign-in ends at=2027-01-02 10:00am do=aws login --remote";

fn failed(reason: &str) -> Vec<String> {
    vec![format!("idle failed step=sign-in reason={reason}")]
}

impl World {
    fn checks(&self) -> ThreadSignInChecks {
        let mut checks = ThreadSignInChecks::new(self.script.clone(), self.clock.clone());
        checks.set_offset(est);
        checks
    }

    /// One start, and its read waited for.
    fn read(&self, checks: &ThreadSignInChecks, p: &Place) {
        checks.start(&p.setup());
        checks.wait();
    }

    /// One new keeper's one read, and `idle.log`'s lines.
    fn once(&self, p: &Place) -> Vec<String> {
        self.read(&self.checks(), p);
        p.lines()
    }

    fn calls(&self) -> Vec<Seen> {
        self.script.calls.lock().unwrap().clone()
    }

    fn args(&self) -> Vec<String> {
        self.calls().iter().map(|c| c.args.join(" ")).collect()
    }

    fn pass_time(&self, seconds: i64) {
        self.clock.s.fetch_add(seconds, Ordering::SeqCst);
    }

    fn stacks(&self, a: Answer) {
        *self.script.stacks.lock().unwrap() = a;
    }
    fn run_command(&self, a: Answer) {
        *self.script.run_command.lock().unwrap() = a;
    }
    fn region(&self, a: Answer) {
        *self.script.region.lock().unwrap() = a;
    }
    fn list(&self, a: Answer) {
        *self.script.list.lock().unwrap() = a;
    }
}

/// The lines a new keeper writes for one read, with `change` made to the world first.
fn lines_after(change: impl FnOnce(&World)) -> Vec<String> {
    let (p, w) = (Place::new(), world());
    change(&w);
    w.once(&p)
}

// ---------------------------------------------------------------------------------------------
// The line and its limit.

// Plants: si-limit-7-days, si-limit-exclusive, si-end-inclusive.
#[test]
fn a_line_is_written_from_8_days_before_the_end() {
    let none: Vec<String> = Vec::new();
    let ends = |date: &str| vec![format!("sign-in ends at={date} do=aws login --remote")];
    let ended = |date: &str| vec![format!("sign-in ended at={date} do=aws login --remote")];
    for (seconds, want) in [
        (9 * DAY, none.clone()),
        (8 * DAY + 1, none),
        (8 * DAY, ends("2027-01-04 10:00am")),
        (7 * DAY, ends("2027-01-03 10:00am")),
        (DAY, ends("2026-12-28 10:00am")),
        (1, ends("2026-12-27 10:00am")),
        (0, ended("2026-12-27 10:00am")),
        (-DAY, ended("2026-12-26 10:00am")),
    ] {
        assert_eq!(
            lines_after(|w| w.list(ends_in(seconds))),
            want,
            "{seconds} seconds"
        );
    }
}

/// Cut down to the whole minute, never rounded up; and in UTC, said so, when the system gives no
/// offset.
// Plants: si-minute-rounded-up, si-utc-unsaid.
#[test]
fn the_time_is_cut_down_to_its_minute() {
    let end = now_s() + DAY + 59;
    assert_eq!(
        end_line(end, now_s(), est).unwrap(),
        "sign-in ends at=2026-12-28 10:00am do=aws login --remote"
    );
    assert_eq!(
        end_line(end, now_s(), no_zone).unwrap(),
        "sign-in ends at=2026-12-28 3:00pm UTC do=aws login --remote"
    );
}

/// The date is the zone's, which can be the evening before or the morning after UTC's.
// Plant: si-date-of-utc.
#[test]
fn the_date_is_the_zones_own() {
    let at = |text: &str| agentspace_state::parse_time(text).unwrap();
    let now = at("2027-01-01T00:00:00Z");
    assert_eq!(
        end_line(at("2027-01-03T03:30:00Z"), now, est).unwrap(),
        "sign-in ends at=2027-01-02 10:30pm do=aws login --remote"
    );
    assert_eq!(
        end_line(at("2027-01-02T20:00:00Z"), now, |_| Some(9 * 3600)).unwrap(),
        "sign-in ends at=2027-01-03 5:00am do=aws login --remote"
    );
}

/// The offset is that of the end's instant, not of now: a daylight saving change can lie between.
// Plant: si-offset-of-now.
#[test]
fn the_offset_is_that_of_the_end() {
    let (p, w) = (Place::new(), world());
    w.clock.s.store(SPRING - 3 * DAY, Ordering::SeqCst);
    w.list(out(0, &items(&[(now_s(), SPRING + DAY)])));
    let mut checks = w.checks();
    checks.set_offset(eastern);
    w.read(&checks, &p);
    assert_eq!(
        p.lines(),
        vec!["sign-in ends at=2027-03-15 3:00am do=aws login --remote"]
    );
    assert_eq!(
        end_line(SPRING - DAY, SPRING + DAY, eastern).unwrap(),
        "sign-in ended at=2027-03-13 2:00am do=aws login --remote"
    );
}

// Plants: si-oldest-taken, si-longest-taken, si-tie-later.
#[test]
fn the_newest_sign_in_is_the_one_read() {
    let base = now_s();
    // The newest, issued last, ends sooner than the older ones.
    let entries = [
        (base - 3000, base + 30 * DAY),
        (base - 2000, base + 20 * DAY),
        (base - 1000, base + 5 * DAY),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let listed: Vec<(i64, i64)> = order.iter().map(|i| entries[*i]).collect();
        assert_eq!(
            newest_end(items(&listed).as_bytes()),
            Ok(base + 5 * DAY),
            "{order:?}"
        );
    }
    for listed in [
        [(base, base + DAY), (base, base + 2 * DAY)],
        [(base, base + 2 * DAY), (base, base + DAY)],
    ] {
        assert_eq!(newest_end(items(&listed).as_bytes()), Ok(base + DAY));
    }
}

const NONE_ACTIVE: &str = "aws signin list-sessions listed no active sign-in.";
const NOT_OF_FORM: &str = "The answer of aws signin list-sessions is not of its form.";

// Plants: si-empty-is-ended, si-bad-entry-skipped, si-next-token-taken, si-floats-taken,
// si-end-before-start-taken.
#[test]
fn an_answer_not_of_its_form_is_a_failed_read() {
    for empty in ["", "\r\n", "  \n", r#"{"items":[]}"#] {
        assert_eq!(newest_end(empty.as_bytes()), Err(NONE_ACTIVE), "{empty:?}");
    }
    let good = entry(100, 200);
    let bad = [
        "not JSON".to_string(),
        "[]".to_string(),
        "7".to_string(),
        "{}".to_string(),
        r#"{"sessions":[]}"#.to_string(),
        r#"{"items":null}"#.to_string(),
        r#"{"items":{}}"#.to_string(),
        r#"{"items":[],"nextToken":"more"}"#.to_string(),
        format!(r#"{{"items":[{good}],"nextToken":"more"}}"#),
    ];
    let entries = [
        "1",
        "null",
        "[100,200]",
        r#"{"status":"ACTIVE","issuedAt":"100","expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":100,"expiresAt":"200"}"#,
        r#"{"status":"ACTIVE","issuedAt":100.0,"expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":100,"expiresAt":2e2}"#,
        r#"{"status":"ACTIVE","issuedAt":100}"#,
        r#"{"status":"ACTIVE","expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":0,"expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":-5,"expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":200,"expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":300,"expiresAt":200}"#,
        r#"{"status":"ACTIVE","issuedAt":100,"expiresAt":253402300800}"#,
        r#"{"status":"ACTIVE","issuedAt":100,"expiresAt":99999999999999999999}"#,
    ];
    // One bad entry beside a good one, on either side of it, spoils the whole answer.
    let spoiled = entries.iter().flat_map(|e| {
        [
            format!(r#"{{"items":[{e}]}}"#),
            format!(r#"{{"items":[{good},{e}]}}"#),
            format!(r#"{{"items":[{e},{good}]}}"#),
        ]
    });
    for text in bad.into_iter().chain(spoiled) {
        assert_eq!(newest_end(text.as_bytes()), Err(NOT_OF_FORM), "{text}");
    }
    // The last time there is, a null token and other members are all of the form.
    assert_eq!(
        newest_end(
            br#"{"items":[{"status":"ACTIVE","issuedAt":100,"expiresAt":253402300799}],"nextToken":null}"#
        ),
        Ok(253_402_300_799)
    );
    assert_eq!(
        lines_after(|w| w.list(out(0, ""))),
        failed(NONE_ACTIVE),
        "Never one that has ended"
    );
    assert_eq!(lines_after(|w| w.list(out(0, "{}"))), failed(NOT_OF_FORM));
}

// ---------------------------------------------------------------------------------------------
// Only an active sign-in counts (D216 P7 as changed).

/// A newer entry of another status is passed over, on either side of an older active one.
// Plant: si-status-not-looked-at.
#[test]
fn a_newer_entry_of_another_status_is_passed_over() {
    let base = now_s();
    let active = entry(base - 3000, base + 3 * DAY);
    let other = entry_of("REVOKED", base - 1000, base + 70 * DAY);
    for listed in [[active.clone(), other.clone()], [other, active]] {
        assert_eq!(
            newest_end(answer(&listed).as_bytes()),
            Ok(base + 3 * DAY),
            "{listed:?}"
        );
    }
}

/// Entries of which none is active are a failed read, never a sign-in that has ended.
// Plant: si-none-active-is-ended.
#[test]
fn entries_of_which_none_is_active_are_a_failed_read() {
    let listed = answer(&[entry_of("REVOKED", 100, 200), entry_of("EXPIRED", 300, 400)]);
    assert_eq!(newest_end(listed.as_bytes()), Err(NONE_ACTIVE));
    assert_eq!(
        lines_after(|w| w.list(out(0, &listed))),
        failed(NONE_ACTIVE)
    );
}

// Plant: si-no-status-passed-over.
#[test]
fn an_entry_with_no_status_spoils_the_answer() {
    let good = entry(100, 200);
    let bare = r#"{"issuedAt":100,"expiresAt":200}"#.to_string();
    for listed in [
        vec![bare.clone()],
        vec![good.clone(), bare.clone()],
        vec![bare, good],
    ] {
        assert_eq!(
            newest_end(answer(&listed).as_bytes()),
            Err(NOT_OF_FORM),
            "{listed:?}"
        );
    }
}

// Plant: si-odd-status-passed-over.
#[test]
fn a_status_that_is_not_a_string_spoils_the_answer() {
    let good = entry(100, 200);
    for status in ["1", "null", "true", r#"["ACTIVE"]"#, r#"{"is":"ACTIVE"}"#] {
        let odd = format!(r#"{{"status":{status},"issuedAt":100,"expiresAt":200}}"#);
        for listed in [
            vec![odd.clone()],
            vec![good.clone(), odd.clone()],
            vec![odd, good.clone()],
        ] {
            assert_eq!(
                newest_end(answer(&listed).as_bytes()),
                Err(NOT_OF_FORM),
                "{listed:?}"
            );
        }
    }
}

/// An entry of another status is passed over whole, whatever its times are.
// Plant: si-times-before-status.
#[test]
fn the_times_of_another_status_are_not_looked_at() {
    let good = entry(100, 200);
    for other in [
        r#"{"status":"REVOKED"}"#,
        r#"{"status":"REVOKED","issuedAt":"x","expiresAt":-1}"#,
        r#"{"status":"REVOKED","issuedAt":900,"expiresAt":5}"#,
        r#"{"status":""}"#,
    ] {
        let other = other.to_string();
        for listed in [[good.clone(), other.clone()], [other.clone(), good.clone()]] {
            assert_eq!(
                newest_end(answer(&listed).as_bytes()),
                Ok(200),
                "{listed:?}"
            );
        }
    }
}

/// The word is `ACTIVE` exactly.
// Plant: si-status-any-case.
#[test]
fn a_status_in_another_case_does_not_count() {
    for status in ["active", "Active", "ACTIVE ", "INACTIVE"] {
        let listed = answer(&[entry_of(status, 100, 200)]);
        assert_eq!(
            newest_end(listed.as_bytes()),
            Err(NONE_ACTIVE),
            "{status:?}"
        );
    }
}

/// A call that failed is a failed read, whatever it wrote on its stdout.
// Plant: si-exit-unread-with-an-answer.
#[test]
fn a_failed_list_with_a_good_answer_is_a_failed_read() {
    for exit in [1, 254, 255] {
        assert_eq!(
            lines_after(|w| w.list(out(exit, &items(&[(now_s(), now_s() + 6 * DAY)])))),
            failed(&format!("aws signin list-sessions exited {exit}.")),
            "{exit}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The calls.

// Plants: si-profile-flag-on-list, si-region-of-default, si-call-not-cut.
#[test]
fn the_calls_are_these_three() {
    let (p, w) = (Place::new(), world());
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    assert_eq!(
        w.args(),
        vec![
            "configure get source_profile --profile agentspace-stacks",
            "configure get region --profile planted-profile",
            "signin list-sessions --region us-west-2 --output json",
        ]
    );
    let stand_in = p.root.join("planted-aws-stand-in.exe");
    for call in w.calls() {
        assert_eq!(call.program, stand_in);
        assert_eq!(call.cwd, p.home);
        assert_eq!(call.env, 0);
        assert!(call.may_be_cut);
    }
}

// Plants: si-no-run-command-profile, si-bad-profile-taken.
#[test]
fn the_region_is_that_of_the_profile_he_signs_in_to() {
    let second = |stacks: Answer| {
        let (p, w) = (Place::new(), world());
        w.stacks(stacks);
        assert_eq!(w.once(&p), vec![SIX_DAYS]);
        w.args()
    };
    for stacks in [
        out(255, ""),
        out(0, ""),
        out(0, "\n"),
        out(0, "-x\n"),
        out(0, "a\nb\n"),
        out(0, "a\u{1}b\n"),
    ] {
        assert_eq!(
            second(stacks),
            vec![
                "configure get source_profile --profile agentspace-stacks",
                "configure get source_profile --profile agentspace-run-command",
                "configure get region --profile planted-other",
                "signin list-sessions --region us-west-2 --output json",
            ]
        );
    }
    let (p, w) = (Place::new(), world());
    w.stacks(out(255, ""));
    w.run_command(out(255, ""));
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    assert_eq!(
        w.args()[2..],
        [
            "configure get region".to_string(),
            "signin list-sessions --region us-west-2 --output json".to_string(),
        ]
    );
}

/// agentspace's own regions file and host registry name where hosts are, which is not where he
/// signs in (D215 E1's correction).
#[test]
fn the_region_of_agentspaces_hosts_is_never_asked() {
    let (p, w) = (Place::new(), world());
    let dir = p.home.join(".agentspace");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("regions.json"),
        r#"{"version":0,"current":"us-east-1"}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("hosts.json"),
        r#"{"version":0,"hosts":[{"project":"demo","stack":"agentspace-host-demo","state":"ready","region":"us-east-1"}]}"#,
    )
    .unwrap();
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    assert!(w.args().iter().all(|a| !a.contains("us-east")));
}

const NO_REGION: &str = "The AWS settings name no region.";
const BAD_REGION: &str = "The region in the AWS settings is not of a region's form.";

// Plants: si-region-unchecked.
#[test]
fn a_region_that_is_missing_or_not_of_its_form_ends_the_read() {
    for none in [out(255, ""), out(0, ""), out(0, " \n"), out(1, "us-west-2")] {
        let (p, w) = (Place::new(), world());
        w.region(none);
        assert_eq!(w.once(&p), failed(NO_REGION));
        assert_eq!(w.calls().len(), 2, "No list-sessions without a region");
    }
    let long = "a".repeat(65);
    for bad in [
        "US-West-2",
        "us west",
        "-us-west-2",
        "us-west-2\nus-east-1",
        "us_west",
        "us-west-2;x",
        long.as_str(),
    ] {
        let (p, w) = (Place::new(), world());
        w.region(out(0, bad));
        assert_eq!(w.once(&p), failed(BAD_REGION), "{bad:?}");
        assert_eq!(w.calls().len(), 2);
    }
    let longest = "a".repeat(64);
    assert_eq!(lines_after(|w| w.region(out(0, &longest))), vec![SIX_DAYS]);
}

// Plants: si-expired-unsaid, si-certificate-as-expired.
#[test]
fn each_failed_call_has_its_reason() {
    let cannot = || Err(IdleRunError::CannotStart("Windows error 5.".to_string()));
    assert_eq!(
        lines_after(|w| w.stacks(cannot())),
        failed("aws configure get could not be started: Windows error 5.")
    );
    assert_eq!(
        lines_after(|w| w.region(cannot())),
        failed("aws configure get could not be started: Windows error 5.")
    );
    assert_eq!(
        lines_after(|w| w.list(cannot())),
        failed("aws signin list-sessions could not be started: Windows error 5.")
    );
    let too_long = "The read of the AWS sign-in's end did not end within 60 seconds.";
    assert_eq!(
        lines_after(|w| w.stacks(Err(IdleRunError::PastBound))),
        failed(too_long)
    );
    assert_eq!(
        lines_after(|w| w.list(Err(IdleRunError::PastBound))),
        failed(too_long)
    );
    for text in [
        "An error occurred (ExpiredTokenException): the security token has expired",
        "Your session has expired. Please reauthenticate using aws login.",
        "Unable to locate credentials",
    ] {
        assert_eq!(
            lines_after(|w| w.list(err(255, text))),
            failed(
                "aws signin list-sessions exited 255: the AWS sign-in has expired. Run aws login --remote."
            ),
            "{text}"
        );
    }
    for text in [
        "Access denied",
        "SSL validation failed: certificate has expired",
        "SIGNATURE EXPIRED: check the clock",
        "",
    ] {
        assert_eq!(
            lines_after(|w| w.list(err(254, text))),
            failed("aws signin list-sessions exited 254."),
            "{text}"
        );
    }
}

/// A seam that names nothing is said by its variable's name, never its value, and nothing falls
/// back to another `aws`.
// Plant: si-seam-said-as-missing.
#[test]
fn a_seam_that_names_nothing_is_one_line_and_no_call() {
    let mut p = Place::bare();
    p.vars.push((
        "AGENTSPACE_AWS_CMD",
        p.root.join("planted-missing.exe").into_os_string(),
    ));
    let w = world();
    assert_eq!(
        w.once(&p),
        failed("The program that AGENTSPACE_AWS_CMD names does not exist.")
    );
    assert!(w.calls().is_empty());
}

/// On Windows the finder has a fixed path of its own, which the laptop's real AWS CLI is at.
// Plant: si-blank-seam-taken.
#[cfg(not(windows))]
#[test]
fn no_aws_cli_anywhere_is_one_line() {
    for seam in [None, Some("  ")] {
        let mut p = Place::bare();
        p.vars.push(("PATH", p.root.join("empty").into_os_string()));
        if let Some(blank) = seam {
            p.vars.push(("AGENTSPACE_AWS_CMD", blank.into()));
        }
        let w = world();
        assert_eq!(w.once(&p), failed("The AWS CLI is not installed."));
        assert!(w.calls().is_empty());
    }
}

/// A relative seam is made full against the keeper's working folder.
// Plant: si-seam-not-full.
#[test]
fn a_relative_seam_is_made_full() {
    let mut p = Place::bare();
    program_file(&p.root.join("relative-aws.exe"));
    p.vars
        .push(("AGENTSPACE_AWS_CMD", "relative-aws.exe".into()));
    let w = world();
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    assert_eq!(w.calls()[0].program, p.root.join("relative-aws.exe"));
}

// Plant: si-batch-started-bare.
#[test]
fn a_batch_runs_through_cmd_exe() {
    let mut p = Place::bare();
    let batch = p.root.join("aws stand-in.cmd");
    program_file(&batch);
    p.vars
        .push(("AGENTSPACE_AWS_CMD", batch.clone().into_os_string()));
    let w = world();
    assert_eq!(
        w.once(&p),
        failed("Windows' command interpreter cannot be found, because SystemRoot is not set.")
    );
    assert!(w.calls().is_empty());

    p.vars.push(("SystemRoot", r"C:\Windows\".into()));
    std::fs::remove_file(p.state.join(READ_FILE)).unwrap();
    std::fs::remove_file(p.state.join("idle.log")).unwrap();
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    let call = &w.calls()[0];
    assert_eq!(call.program, PathBuf::from(r"C:\Windows\System32\cmd.exe"));
    assert_eq!(
        call.args,
        vec![
            "/d",
            "/c",
            batch.to_str().unwrap(),
            "configure",
            "get",
            "source_profile",
            "--profile",
            "agentspace-stacks",
        ]
    );
}

/// One limit of 60 seconds holds all the calls: each has what is left, and none is started with
/// nothing left.
// Plants: si-limit-per-call, si-started-with-nothing-left.
#[test]
fn one_limit_holds_every_call() {
    let (p, w) = (Place::new(), world());
    w.script.takes_s.store(25, Ordering::SeqCst);
    assert_eq!(w.once(&p), vec![SIX_DAYS]);
    let bounds: Vec<u64> = w.calls().iter().map(|c| c.bound.as_secs()).collect();
    assert_eq!(bounds, vec![60, 35, 10]);

    let (p, w) = (Place::new(), world());
    w.script.takes_s.store(30, Ordering::SeqCst);
    assert_eq!(
        w.once(&p),
        failed("The read of the AWS sign-in's end did not end within 60 seconds.")
    );
    assert_eq!(w.calls().len(), 2);
}

// ---------------------------------------------------------------------------------------------
// Once a day.

const RECORD: &str = "{\"version\":0,\"read_at\":\"2026-12-27T15:00:00Z\"}\n";

// Plants: si-every-pass, si-day-exclusive.
#[test]
fn a_read_is_made_once_a_day_and_its_line_with_it() {
    let (p, w) = (Place::new(), world());
    let checks = w.checks();
    w.read(&checks, &p);
    assert_eq!(p.record().as_deref(), Some(RECORD));
    assert_eq!(p.names(), vec!["idle.log", READ_FILE]);
    for seconds in [1, DAY - 2] {
        w.pass_time(seconds);
        w.read(&checks, &p);
    }
    assert_eq!((w.calls().len(), p.lines().len()), (3, 1));
    // Exactly 24 hours after the first.
    w.pass_time(1);
    w.read(&checks, &p);
    assert_eq!((w.calls().len(), p.lines().len()), (6, 2));
}

/// A clock that notes, each time the time is read, whether the line and the record are there yet.
struct Watching {
    clock: Arc<FakeClock>,
    state: PathBuf,
    seen: Mutex<Vec<(bool, bool)>>,
}

impl Clock for Watching {
    fn utc_now_ms(&self) -> i64 {
        let line =
            std::fs::read_to_string(self.state.join("idle.log")).is_ok_and(|t| t.ends_with('\n'));
        let record = self.state.join(READ_FILE).exists();
        self.seen.lock().unwrap().push((line, record));
        self.clock.utc_now_ms()
    }
    fn monotonic(&self) -> Duration {
        self.clock.monotonic()
    }
    fn sleep(&self, d: Duration) {
        self.clock.sleep(d);
    }
}

/// The read's line is written before its record, so a record that is there has its line. The read
/// takes the time for the line and then for the record, so each reading sees what was written.
// Plant: si-record-before-line.
#[test]
fn the_line_is_written_before_the_record() {
    let (p, w) = (Place::new(), world());
    let watching = Arc::new(Watching {
        clock: w.clock.clone(),
        state: p.state.clone(),
        seen: Mutex::new(Vec::new()),
    });
    let mut checks = ThreadSignInChecks::new(w.script.clone(), watching.clone());
    checks.set_offset(est);
    w.read(&checks, &p);
    assert_eq!(p.lines(), vec![SIX_DAYS]);
    assert_eq!(p.record().as_deref(), Some(RECORD));
    let seen = watching.seen.lock().unwrap().clone();
    assert!(
        !seen.contains(&(false, true)),
        "A record with no line: {seen:?}"
    );
    assert!(
        seen.contains(&(true, false)),
        "No reading between the line and the record: {seen:?}"
    );
}

/// A new sign-in ends the line: it is never written from a stored end.
#[test]
fn a_new_sign_in_ends_the_line() {
    let (p, w) = (Place::new(), world());
    let checks = w.checks();
    w.read(&checks, &p);
    w.pass_time(DAY);
    w.list(out(0, &items(&[(now_s(), now_s() + 90 * DAY)])));
    w.read(&checks, &p);
    assert_eq!(
        (w.calls().len(), p.lines()),
        (6, vec![SIX_DAYS.to_string()])
    );
}

// Plants: si-record-unread, si-record-unwritten.
#[test]
fn a_restart_within_the_day_reads_nothing() {
    let (p, w) = (Place::new(), world());
    w.once(&p);
    w.pass_time(DAY - 1);
    w.once(&p);
    assert_eq!(w.calls().len(), 3);
    w.pass_time(1);
    w.once(&p);
    assert_eq!(w.calls().len(), 6);
}

// Plants: si-future-trusted, si-record-form-loose.
#[test]
fn a_record_that_is_no_known_read_is_read_past() {
    for text in [
        "",
        "not JSON",
        "[]",
        r#"{"version":1,"read_at":"2026-12-27T15:00:00Z"}"#,
        r#"{"version":0,"read_at":"yesterday"}"#,
        r#"{"version":0,"read_at":1798383600}"#,
        r#"{"version":0}"#,
        r#"{"version":0,"read_at":"2026-12-27T15:00:00Z","end":1}"#,
        // In the future: the clock was set back.
        r#"{"version":0,"read_at":"2026-12-27T15:00:01Z"}"#,
    ] {
        let (p, w) = (Place::new(), world());
        std::fs::write(p.state.join(READ_FILE), text).unwrap();
        assert_eq!(w.once(&p), vec![SIX_DAYS], "{text}");
        assert_eq!(p.record().as_deref(), Some(RECORD), "{text}");
    }
    let p = Place::new();
    std::fs::write(p.state.join(READ_FILE), RECORD).unwrap();
    assert_eq!(read_record(&p.state), Some(now_s()));
    let w = world();
    assert_eq!(w.once(&p), Vec::<String>::new(), "A fresh record: no read");
    assert!(w.calls().is_empty());
}

// ---------------------------------------------------------------------------------------------
// The record and its schema (schemas/state/sign-in-read.state.schema.json). The schema and its
// samples are read from the repository at test time; no program carries them.

fn state_schemas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state")
}

fn record_schema() -> jsonschema::Validator {
    let text = std::fs::read_to_string(state_schemas().join("sign-in-read.state.schema.json"))
        .expect("The schema is readable");
    let schema: serde_json::Value = serde_json::from_str(&text).expect("The schema is JSON");
    jsonschema::draft202012::new(&schema).expect("The schema compiles")
}

/// The schema's samples in `schemas/state/samples` (`sub` is `""` or `"invalid"`): each name and
/// its bytes. It MUST find one, so an empty or renamed folder is no pass.
fn record_samples(sub: &str) -> Vec<(String, Vec<u8>)> {
    let mut samples: Vec<(String, Vec<u8>)> =
        std::fs::read_dir(state_schemas().join("samples").join(sub))
            .expect("The samples folder is readable")
            .map(|e| e.unwrap())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(name, _)| name.starts_with("sign-in-read.state.") && name.ends_with(".json"))
            .map(|(name, path)| (name, std::fs::read(path).expect("The sample is readable")))
            .collect();
    samples.sort();
    assert!(!samples.is_empty(), "No sample in samples/{sub}");
    samples
}

/// #0691: a record that is being replaced is waited for, so the day's read is not made again.
#[test]
fn a_record_that_is_being_replaced_is_read_when_it_is_there_again() {
    let p = Place::bare();
    let path = p.state.join(READ_FILE);
    let temporary = p
        .state
        .join(format!("{READ_FILE}.0123456789abcdef0123456789abcdef.tmp"));
    let text = r#"{"version":0,"read_at":"2026-12-30T10:00:00Z"}"#;
    std::fs::write(&temporary, text).unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::fs::rename(temporary, path).unwrap();
    });
    let read = read_record(&p.state);
    writer.join().unwrap();
    assert_eq!(read, agentspace_state::parse_time("2026-12-30T10:00:00Z"));
}

/// What a keeper reads from a record of these bytes.
fn read_of(bytes: &[u8]) -> Option<i64> {
    let p = Place::bare();
    std::fs::write(p.state.join(READ_FILE), bytes).unwrap();
    read_record(&p.state)
}

/// What the keeper writes at the end of a read meets the schema, and is its sample byte for byte
/// when the clock says the sample's time.
#[test]
fn the_record_the_keeper_writes_meets_its_schema() {
    let (p, w) = (Place::new(), world());
    w.once(&p);
    let written = std::fs::read(p.state.join(READ_FILE)).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&written).unwrap();
    let errors: Vec<String> = record_schema()
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "Schema errors: {errors:?} in {value}");
    let sample = record_samples("")
        .into_iter()
        .find(|(name, _)| name == "sign-in-read.state.keeper-written.json")
        .expect("The sample of the keeper's bytes");
    assert_eq!(
        String::from_utf8(written).unwrap(),
        String::from_utf8(sample.1).unwrap()
    );
}

/// Every valid sample meets the schema and is read as its time. Every invalid one is refused by the
/// schema and is no known read to the keeper.
#[test]
fn the_keeper_reads_the_schemas_samples_as_the_schema_says() {
    let schema = record_schema();
    for (name, bytes) in record_samples("") {
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect(&name);
        assert!(schema.is_valid(&value), "{name} does not meet the schema");
        let time = value["read_at"].as_str().expect(&name);
        let time = agentspace_state::parse_time(time).expect(&name);
        assert_eq!(read_of(&bytes), Some(time), "{name}");
    }
    for (name, bytes) in record_samples("invalid") {
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect(&name);
        assert!(!schema.is_valid(&value), "invalid/{name} meets the schema");
        assert_eq!(read_of(&bytes), None, "invalid/{name}");
    }
}

/// Where the reader and the schema differ, as the schema's description says: what a schema cannot
/// refuse and the reader does, and a member named twice, which the reader takes.
#[test]
fn the_reader_is_stricter_than_the_schema_where_said() {
    let schema = record_schema();
    for text in [
        r#"{"version":0.0,"read_at":"2026-12-27T15:00:00Z"}"#,
        r#"{"version":0e0,"read_at":"2026-12-27T15:00:00Z"}"#,
        r#"{"version":-0,"read_at":"2026-12-27T15:00:00Z"}"#,
        r#"{"version":0,"read_at":"2026-02-30T15:00:00Z"}"#,
        r#"{"version":0,"read_at":"2026-02-29T15:00:00Z"}"#,
    ] {
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(schema.is_valid(&value), "{text}");
        assert_eq!(read_of(text.as_bytes()), None, "{text}");
    }
    // Both refuse these.
    for text in [
        r#"{"version":0,"read_at":"2026-12-31T23:59:60Z"}"#,
        r#"{"version":0,"read_at":"2026-12-27T24:00:00Z"}"#,
        r#"{"version":0,"read_at":"2026-12-27T15:00:00z"}"#,
        r#"{"version":0,"read_at":"2026-12-27t15:00:00Z"}"#,
    ] {
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(!schema.is_valid(&value), "{text}");
        assert_eq!(read_of(text.as_bytes()), None, "{text}");
    }
    // A byte order mark is no matter of the document's, so no schema's; the reader refuses it.
    assert_eq!(read_of(format!("\u{feff}{RECORD}").as_bytes()), None);
    // A member named twice: the reader takes the last.
    let twice = r#"{"version":1,"version":0,"read_at":"2026-12-27T15:00:00Z"}"#;
    assert_eq!(read_of(twice.as_bytes()), Some(now_s()));
    let twice = r#"{"version":0,"version":1,"read_at":"2026-12-27T15:00:00Z"}"#;
    assert_eq!(read_of(twice.as_bytes()), None);
}

/// A clock set back after a read makes it due.
#[test]
fn a_clock_set_back_reads_again() {
    let (p, w) = (Place::new(), world());
    let checks = w.checks();
    w.read(&checks, &p);
    w.pass_time(-1);
    w.read(&checks, &p);
    assert_eq!(w.calls().len(), 6);
}

/// A record that cannot be written changes nothing else: memory holds the day.
// Plant: si-memory-unkept.
#[test]
fn a_record_that_cannot_be_written_still_gives_one_read_a_day() {
    let (p, w) = (Place::new(), world());
    std::fs::create_dir(p.state.join(READ_FILE)).unwrap();
    let checks = w.checks();
    w.read(&checks, &p);
    w.read(&checks, &p);
    assert_eq!(
        (w.calls().len(), p.lines()),
        (3, vec![SIX_DAYS.to_string()])
    );
    w.pass_time(DAY);
    w.read(&checks, &p);
    assert_eq!(w.calls().len(), 6);
    assert_eq!(p.names(), vec!["idle.log", READ_FILE], "No file left over");
}

// Plant: si-failure-retried.
#[test]
fn a_failed_read_counts_as_the_days_read() {
    let (p, w) = (Place::new(), world());
    w.list(out(0, ""));
    let checks = w.checks();
    w.read(&checks, &p);
    w.read(&checks, &p);
    assert_eq!((w.calls().len(), p.lines()), (3, failed(NONE_ACTIVE)));
    assert_eq!(p.record().as_deref(), Some(RECORD));
    // Nor by a keeper started in its place.
    w.once(&p);
    assert_eq!(w.calls().len(), 3);
}

/// No line holds AWS's own text, an ARN, an account, a session, a region, a profile or a path.
#[test]
fn no_line_holds_what_aws_or_the_settings_said() {
    const SAID: &str = "arn:aws:iam::123456789012:user/planted-user session planted-session \
                        us-planted-7 /planted/path certificate";
    type Change = Box<dyn Fn(&World)>;
    let changes: Vec<Change> = vec![
        Box::new(|_| {}),
        Box::new(|w| w.stacks(err(255, SAID))),
        Box::new(|w| w.region(out(0, "us-planted-7"))),
        Box::new(|w| w.region(out(0, SAID))),
        Box::new(|w| w.region(out(255, SAID))),
        Box::new(|w| w.list(out(0, SAID))),
        Box::new(|w| w.list(err(254, SAID))),
        Box::new(|w| w.list(err(255, &format!("token expired {SAID}")))),
        Box::new(|w| {
            w.list(out(
                0,
                &format!(
                    r#"{{"items":[{{"status":"ACTIVE","issuedAt":1,"expiresAt":2,"sessionArn":"{SAID}"}}]}}"#
                ),
            ))
        }),
        Box::new(|w| w.list(out(0, &answer(&[entry_of(SAID, 1, 2)])))),
    ];
    for change in changes {
        let (p, w) = (Place::new(), world());
        change(&w);
        let lines = w.once(&p);
        assert_eq!(lines.len(), 1);
        let text = std::fs::read_to_string(p.state.join("idle.log")).unwrap();
        for marker in ["planted", "123456789012", "arn:", "us-west", "certificate"] {
            assert!(!text.contains(marker), "{marker} in {lines:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The read's thread.

/// `start` returns while a program runs, starts no second read, and `end` ends it: no further
/// program, no line and no record.
// Plants: si-start-blocks, si-second-read, si-cut-writes, si-end-leaves-the-read.
#[test]
fn end_cuts_a_read_that_is_under_way() {
    for answered in [out(255, ""), out(0, "planted-profile")] {
        let (p, w) = (Place::new(), world());
        w.script.blocks.store(true, Ordering::SeqCst);
        w.stacks(answered);
        let checks = w.checks();
        let began = Instant::now();
        checks.start(&p.setup());
        checks.start(&p.setup());
        assert!(checks.is_reading());
        assert!(began.elapsed() < LIMIT / 2, "start waited for the read");
        let until = Instant::now() + LIMIT;
        while w.calls().is_empty() {
            assert!(Instant::now() < until, "No program was started");
            std::thread::sleep(Duration::from_millis(1));
        }
        checks.end();
        assert!(!checks.is_reading(), "end joins the read");
        assert_eq!(w.calls().len(), 1, "No further program is started");
        assert_eq!(p.names(), Vec::<String>::new(), "No line and no record");
        checks.start(&p.setup());
        checks.wait();
        assert_eq!(w.calls().len(), 1, "Nothing is started once ending");
    }
}

/// A program the runner ends for the keeper's end is a read cut short.
#[test]
fn a_program_ended_by_the_keepers_end_writes_nothing() {
    let (p, w) = (Place::new(), world());
    w.list(Err(IdleRunError::Ended));
    assert_eq!(w.once(&p), Vec::<String>::new());
    assert_eq!(p.record(), None);
}

// Plant: si-panic-uncounted.
#[test]
fn a_panic_is_one_line_and_counts_as_the_days_read() {
    let (p, w) = (Place::new(), world());
    w.script.panics.store(true, Ordering::SeqCst);
    let checks = w.checks();
    w.read(&checks, &p);
    w.read(&checks, &p);
    assert_eq!(
        p.lines(),
        failed("The read of the AWS sign-in's end stopped on an error: Boom in the read.")
    );
    assert_eq!(w.calls().len(), 1);
    assert_eq!(p.record().as_deref(), Some(RECORD));
    assert!(!checks.is_reading());
}

// Plant: si-no-thread-uncounted.
#[test]
fn a_thread_that_cannot_be_started_is_one_line_and_counts() {
    let (p, w) = (Place::new(), world());
    let checks = w.checks();
    checks.not_started(&p.setup(), &std::io::Error::from_raw_os_error(8));
    w.read(&checks, &p);
    assert_eq!(
        p.lines(),
        failed("The read of the AWS sign-in's end could not be started: Windows error 8.")
    );
    assert!(w.calls().is_empty());
    assert_eq!(p.record().as_deref(), Some(RECORD));
}

/// A thread that did not start leaves no read marked as under way: a day later a read is made.
// Plant: si-no-thread-stays-running.
#[test]
fn a_read_is_made_a_day_after_a_thread_that_cannot_be_started() {
    let (p, w) = (Place::new(), world());
    let checks = w.checks();
    checks.mark_reading();
    checks.not_started(&p.setup(), &std::io::Error::from_raw_os_error(8));
    assert!(!checks.is_reading());
    w.pass_time(DAY);
    w.read(&checks, &p);
    assert_eq!((w.calls().len(), p.lines().len()), (3, 2));
}

/// A clock that panics the first time it is read.
struct PanicsOnce {
    clock: Arc<FakeClock>,
    panicked: AtomicBool,
}

impl Clock for PanicsOnce {
    fn utc_now_ms(&self) -> i64 {
        assert!(
            self.panicked.swap(true, Ordering::SeqCst),
            "Boom in the start."
        );
        self.clock.utc_now_ms()
    }
    fn monotonic(&self) -> Duration {
        self.clock.monotonic()
    }
    fn sleep(&self, d: Duration) {
        self.clock.sleep(d);
    }
}

/// A panic in `start` itself is one line and the day's read, and a day later a read is made.
// Plant: si-start-panic-stays-running.
#[test]
fn a_read_is_made_a_day_after_a_panic_in_start() {
    let (p, w) = (Place::new(), world());
    let clock = Arc::new(PanicsOnce {
        clock: w.clock.clone(),
        panicked: AtomicBool::new(false),
    });
    let mut checks = ThreadSignInChecks::new(w.script.clone(), clock);
    checks.set_offset(est);
    w.read(&checks, &p);
    w.read(&checks, &p);
    assert_eq!(
        p.lines(),
        failed("The read of the AWS sign-in's end stopped on an error: Boom in the start.")
    );
    assert!(w.calls().is_empty());
    assert!(!checks.is_reading());
    w.pass_time(DAY);
    w.read(&checks, &p);
    assert_eq!((w.calls().len(), p.lines().len()), (3, 2));
}

// ---------------------------------------------------------------------------------------------
// The real runner, with a `/bin/sh` stand-in named `aws`.

#[cfg(target_os = "linux")]
mod sh {
    use super::*;
    use crate::idle::ProcessIdleRunner;
    use std::process::Command;

    /// The real clock.
    struct Real(Instant);

    impl Clock for Real {
        fn utc_now_ms(&self) -> i64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64
        }
        fn monotonic(&self) -> Duration {
            self.0.elapsed()
        }
        fn sleep(&self, d: Duration) {
            std::thread::sleep(d);
        }
    }

    /// Writes `aws` into a folder of the place and names that folder alone in `PATH`. A child
    /// writes the file, so that no process of this test holds it open for writing when it runs.
    fn stand_in(p: &mut Place, body: &str) -> PathBuf {
        let dir = p.root.join("path");
        std::fs::create_dir_all(&dir).unwrap();
        let ok = Command::new("/bin/sh")
            .args(["-c", "printf '%s' \"$2\" >\"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(dir.join("aws"))
            .arg(format!("#!/bin/sh\n{body}"))
            .status()
            .unwrap();
        assert!(ok.success());
        p.vars.push(("PATH", dir.clone().into_os_string()));
        dir
    }

    fn real_checks() -> ThreadSignInChecks {
        ThreadSignInChecks::new(
            Arc::new(ProcessIdleRunner::new()),
            Arc::new(Real(Instant::now())),
        )
    }

    /// Whether the process whose PID `file` holds has ended and been reaped.
    fn reaped(file: &Path) -> bool {
        let pid = std::fs::read_to_string(file).unwrap_or_default();
        pid.ends_with('\n') && !Path::new("/proc").join(pid.trim()).exists()
    }

    /// The whole read, found on `PATH`, its answers read from the programs' own streams. Off
    /// Windows the system gives no offset, so the end is written in UTC.
    #[test]
    fn the_whole_read_runs_the_program_on_the_path() {
        let mut p = Place::bare();
        let end = Real(Instant::now()).utc_now_ms() / 1000 + 6 * DAY;
        let dir = stand_in(
            &mut p,
            &format!(
                "printf '%s\\n' \"$*\" >>\"${{0%/*}}/calls\"\n\
                 case \"$1 $2 $3\" in\n\
                 'configure get source_profile') echo signed-in ;;\n\
                 'configure get region') echo us-west-2 ;;\n\
                 'signin list-sessions --region') printf '%s' '{}' ;;\n\
                 esac\n",
                items(&[(end - 90 * DAY, end)])
            ),
        );
        let checks = real_checks();
        checks.start(&p.setup());
        checks.wait();
        assert_eq!(
            p.lines(),
            vec![end_line(end, end - 6 * DAY, no_zone).unwrap()]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("calls")).unwrap(),
            "configure get source_profile --profile agentspace-stacks\n\
             configure get region --profile signed-in\n\
             signin list-sessions --region us-west-2 --output json\n"
        );
    }

    /// A program that hangs is ended at the limit and is not left running.
    // Plant: si-limit-per-call.
    #[test]
    fn a_program_that_hangs_is_ended_at_the_limit() {
        let mut p = Place::bare();
        let dir = stand_in(&mut p, "echo $$ >\"${0%/*}/pid\"\nexec /bin/sleep 600\n");
        let mut checks = real_checks();
        checks.set_limit(Duration::from_secs(2));
        let began = Instant::now();
        checks.start(&p.setup());
        checks.wait();
        assert!(began.elapsed() < LIMIT, "The limit did not end it");
        assert_eq!(
            p.lines(),
            failed("The read of the AWS sign-in's end did not end within 60 seconds.")
        );
        assert!(reaped(&dir.join("pid")), "The stand-in still runs");
    }

    /// The keeper's end ends it at once, long before the limit, with no line and no record.
    #[test]
    fn the_keepers_end_ends_a_program_that_hangs() {
        let mut p = Place::bare();
        let dir = stand_in(&mut p, "echo $$ >\"${0%/*}/pid\"\nexec /bin/sleep 600\n");
        let checks = real_checks();
        checks.start(&p.setup());
        let pid = dir.join("pid");
        let until = Instant::now() + LIMIT;
        while !std::fs::read_to_string(&pid).is_ok_and(|t| t.ends_with('\n')) {
            assert!(Instant::now() < until, "The stand-in never started");
            std::thread::sleep(Duration::from_millis(5));
        }
        let began = Instant::now();
        checks.end();
        assert!(began.elapsed() < LIMIT / 2, "end waited for the limit");
        assert!(reaped(&pid), "The stand-in still runs");
        assert_eq!(p.names(), Vec::<String>::new());
    }

    #[test]
    fn an_expired_sign_in_is_read_from_the_programs_stderr() {
        let mut p = Place::bare();
        stand_in(
            &mut p,
            "case \"$1 $2\" in\n\
             'configure get') echo us-west-2 ;;\n\
             *) echo 'Your session has expired. Run aws login.' >&2; exit 255 ;;\n\
             esac\n",
        );
        let checks = real_checks();
        checks.start(&p.setup());
        checks.wait();
        assert_eq!(
            p.lines(),
            failed(
                "aws signin list-sessions exited 255: the AWS sign-in has expired. Run aws login --remote."
            )
        );
    }
}
