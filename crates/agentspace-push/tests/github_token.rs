//! The project's GitHub token on the push (E1.10-T01-S05, #0491; D181 G1, G5, G6, G7; D182 L3, L4):
//! the third line, the stamp that covers it, what each failure of the reader does, G7's age
//! warnings, the line a failed push adds when its content held the token, when the reader is
//! called, and where the token may and may not appear. Written from
//! the pinned surface in the run's `api.md` and the design's P1, P5 and P6, never from the push's code.
//! A `windows/amd64` host is held to what a Linux host is (E1.15-T01-S08, #0551, pin L1): each case
//! about one push runs over [`HOSTS`].
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Every push runs through `push_on_with_github` with a `GithubSeam` whose reader counts its calls
//! and records the home and the project it was given, a fixed clock and a stand-in ssh that
//! records its arguments and its stdin. The token is a made-up one, `github_pat_` and a test
//! marker. A failing assertion reports a count or a name, never a token's value.

mod common;
use agentspace_operator_api::{
    CallerFailure, Context, Failure, HostPlatform, HostSetup, Mode, PatchMessages, SyncPlan,
};
use agentspace_push::{
    COULD_NOT_READ, COULD_NOT_SEND, FileRead, Files, GITHUB_TOKEN_NOT_SENDABLE, GithubSeam,
    GithubToken, NOT_CONFIRMED, Outcome, Seams, SshResult, SshRun, StateFailure, StdFiles,
    TIMED_OUT, Unwritten, Zeroizing, content_with_github, github_not_installed, github_not_read,
    github_token_ages, github_token_ran_out, host_platform, push_on_with_github, read_token,
    stamp_file_bytes, stamp_path_for, zone_not_taken,
};
use common::*;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

const PROJECT: &str = "proj";
const HOST_AMD: &str = "proj.linux-amd64";
const HOST_ARM: &str = "proj";
const HOST_WIN: &str = "proj.windows-amd64";
/// A host of each platform the token is pushed to.
const HOSTS: [&str; 3] = [HOST_ARM, HOST_AMD, HOST_WIN];

/// Names the host a looped case failed on: held for one pass of a loop over [`HOSTS`].
struct OnHost(&'static str);

impl Drop for OnHost {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("The case failed on the host {}", self.0);
        }
    }
}
const WINDOWS_ID: &str = "Pacific Standard Time";

/// The planted GitHub tokens. They are not real tokens.
const MARKER: &str = "TESTMARKER4c1e9a7b2d";
const GH: &str = "github_pat_TESTMARKER4c1e9a7b2d_Qw8ZxLm3NvB5tRy6";
const GH_B: &str = "github_pat_TESTMARKER4c1e9a7b2d_Zz1YyXx2WwVv3UuT4";

/// The fixed clock, and a day.
const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;
/// A token stored a day ago: well inside G7's 351 days.
const FRESH: i64 = NOW - DAY;

// ---------------------------------------------------------------------------------------------
// The oracle: what the content, the hash and the stamp are, worked out apart from the push.
// ---------------------------------------------------------------------------------------------

fn sha_lower(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

/// The stamp as the push writes it: SHA-256 of `<instance> LF <zone> LF <content>`, uppercase.
fn stamp_upper(zone: &str, content: &[u8]) -> String {
    let mut input = format!("{INSTANCE}\n{zone}\n").into_bytes();
    input.extend_from_slice(content);
    sha_lower(&input).to_uppercase()
}

/// The three lines for `token`: today's two, then `GITHUB_TOKEN=<token>` and an LF.
fn three_lines(token: &str) -> Vec<u8> {
    format!("{CONTENT}GITHUB_TOKEN={token}\n").into_bytes()
}

/// Whether the push may send `token`: not empty, and no CR, LF or NUL.
fn sendable(token: &str) -> bool {
    !token.is_empty() && !token.contains(['\r', '\n', '\0'])
}

/// `err`'s Display with one trailing full stop removed, as api.md says the warning carries it.
fn sentence(err: &StateFailure) -> String {
    let text = err.to_string();
    text.strip_suffix('.').unwrap_or(&text).to_string()
}

const ALL_FAILURES: [StateFailure; 6] = [
    StateFailure::Unreadable,
    StateFailure::NotValid,
    StateFailure::NotOwnerOnly,
    StateFailure::NotDecrypted,
    StateFailure::Unsupported,
    StateFailure::Unwritable(Unwritten::CannotEncrypt(Some(5))),
];

// ---------------------------------------------------------------------------------------------
// The rig: the reader, the stand-in ssh and one push.
// ---------------------------------------------------------------------------------------------

/// What the reader answers each time it is called.
#[derive(Clone)]
enum Reply {
    Absent,
    Token(String, i64),
    Fail(StateFailure),
}

/// What the stand-in ssh answers.
#[derive(Clone)]
enum Ssh {
    /// Exit 0, with the hash of these bytes and, when the push sent a zone, its zone line.
    Confirm(Vec<u8>),
    /// Exit 0 with this stdout, which a test makes echo a token.
    Stdout(String),
    TimedOut,
    CouldNotStart,
}

#[derive(Clone, Copy)]
enum Cred {
    Good,
    Missing,
    Garbage,
}

#[derive(Clone)]
struct Params {
    host: &'static str,
    forced: bool,
    nested: bool,
    alias: &'static str,
    reply: Reply,
    now: i64,
    receipt: bool,
    credential: Cred,
    /// `None`: the stand-in confirms what a host of this platform would have written.
    ssh: Option<Ssh>,
    /// A person's `up` or `sync`, or the ProxyCommand's caller mode.
    mode: Mode,
    /// The platform's row cannot build the remote half (`push_script` fails).
    no_script: bool,
    /// The stamp cannot be written.
    stamp_fails: bool,
}

fn params(host: &'static str, reply: Reply) -> Params {
    Params {
        host,
        forced: false,
        nested: false,
        alias: ALIAS,
        reply,
        now: NOW,
        receipt: true,
        credential: Cred::Good,
        ssh: None,
        mode: Mode::Person,
        no_script: false,
        stamp_fails: false,
    }
}

fn token_reply(token: &str) -> Reply {
    Reply::Token(token.to_string(), FRESH)
}

/// What a host is sent for `reply`, by the design's P1: the same on every platform (#0551, L1).
fn expected_stdin(reply: &Reply) -> Vec<u8> {
    match reply {
        Reply::Token(t, _) if sendable(t) => three_lines(t),
        _ => CONTENT.as_bytes().to_vec(),
    }
}

fn zone_of(host: &str) -> &'static str {
    if host.ends_with(".windows-amd64") {
        WINDOWS_ID
    } else {
        ZONE
    }
}

struct RecSsh {
    answer: Ssh,
    zone: &'static str,
    calls: RefCell<Vec<SshCall>>,
}

impl SshRun for RecSsh {
    fn run(&self, args: &[&str], stdin: &[u8]) -> SshResult {
        self.calls.borrow_mut().push(SshCall {
            args: args.iter().map(|a| (*a).to_string()).collect(),
            stdin: stdin.to_vec(),
            env: environment(),
        });
        match &self.answer {
            Ssh::Confirm(bytes) => SshResult::Exited {
                code: 0,
                stdout: format!("{}  -\nzone {}\n", sha_lower(bytes), self.zone).into_bytes(),
            },
            Ssh::Stdout(text) => SshResult::Exited {
                code: 0,
                stdout: text.clone().into_bytes(),
            },
            Ssh::TimedOut => SshResult::TimedOut,
            Ssh::CouldNotStart => SshResult::CouldNotStart,
        }
    }
}

/// The real platform's rows, but for a remote half that cannot be built.
struct NoScript(&'static dyn HostPlatform);

impl HostPlatform for NoScript {
    fn platform(&self) -> &'static str {
        self.0.platform()
    }
    fn image_parameter(&self) -> Option<&'static str> {
        self.0.image_parameter()
    }
    fn new_stack_instance_type(&self) -> Option<&'static str> {
        self.0.new_stack_instance_type()
    }
    fn new_stack_extra_parameters(&self) -> &'static [&'static str] {
        self.0.new_stack_extra_parameters()
    }
    fn login_user(&self) -> &'static str {
        self.0.login_user()
    }
    fn ssm_document(&self) -> &'static str {
        self.0.ssm_document()
    }
    fn remote_command(&self, script: &str) -> Result<String, Failure> {
        self.0.remote_command(script)
    }
    fn host_setup(&self, stamp: &str) -> Result<HostSetup, Failure> {
        self.0.host_setup(stamp)
    }
    fn sync_plan(&self) -> Result<SyncPlan, Failure> {
        self.0.sync_plan()
    }
    fn patch_check_command(&self) -> Result<String, Failure> {
        self.0.patch_check_command()
    }
    fn patch_messages(&self) -> PatchMessages {
        self.0.patch_messages()
    }
    fn horizon_command(&self, horizon: u64) -> Result<String, Failure> {
        self.0.horizon_command(horizon)
    }
    fn grow_script(&self) -> Result<String, Failure> {
        self.0.grow_script()
    }
    fn push_zone(&self, windows_zone_id: &str, iana: &str) -> Result<String, Failure> {
        self.0.push_zone(windows_zone_id, iana)
    }
    fn push_script(&self, _zone: &str) -> Result<String, Failure> {
        Err(Failure {
            message: "agentspace: The stand-in does not build the remote half.".to_string(),
            caller: CallerFailure::Same,
        })
    }
}

/// `StdFiles`, but for a stamp that cannot be written.
struct NoStamp;

impl Files for NoStamp {
    fn read(&self, path: &Path) -> FileRead {
        StdFiles.read(path)
    }
    fn write_stamp(&self, _path: &Path, _bytes: &[u8]) -> Result<(), Unwritten> {
        Err(Unwritten::CannotMakeFolder(Some(5)))
    }
}

struct Out {
    outcome: Outcome,
    printed: Vec<String>,
    events: Vec<Ev>,
    ssh: Vec<SshCall>,
    /// The home and the project each call of the reader was given.
    reads: Vec<(PathBuf, String)>,
    /// The order in which the reader and the zone were asked.
    order: Vec<&'static str>,
    stamp_after: Option<Vec<u8>>,
}

impl Out {
    fn stdin(&self) -> &[u8] {
        assert_eq!(self.ssh.len(), 1, "the number of ssh calls");
        &self.ssh[0].stdin
    }
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// One push in `env`, whose home keeps its stamp from one run to the next.
fn run(env: &Env, p: &Params) -> Out {
    let home = env.home();
    std::fs::create_dir_all(&home).unwrap();
    let _ = std::fs::remove_dir_all(env.lad());
    if p.receipt {
        put(&env.receipt_path(), &env.good_receipt());
    }
    match p.credential {
        Cred::Good => put(&env.bot_json(), &good_credential()),
        Cred::Garbage => put(&env.bot_json(), b"not json"),
        Cred::Missing => {}
    }
    let ctx = Context {
        home: home.clone(),
        local_app_data: Some(env.lad()),
        system_root: env.tmp.path().join("sysroot"),
        nested: p.nested,
    };

    let order = RefCell::new(Vec::<&'static str>::new());
    let reads = RefCell::new(Vec::<(PathBuf, String)>::new());
    let reply = p.reply.clone();
    let read = |h: &Path, project: &str| {
        order.borrow_mut().push("github");
        reads
            .borrow_mut()
            .push((h.to_path_buf(), project.to_string()));
        match &reply {
            Reply::Absent => Ok(None),
            Reply::Token(t, at) => Ok(Some(GithubToken::new(t.clone(), *at))),
            Reply::Fail(e) => Err(e.clone()),
        }
    };
    let now = p.now;
    let clock = move || now;
    let github = GithubSeam {
        read: &read,
        now: &clock,
    };

    let unprotect = FakeUnprotect {
        behavior: UnprotectBehavior::Returns(utf16le(TOKEN)),
        calls: RefCell::new(vec![]),
    };
    let answer = p
        .ssh
        .clone()
        .unwrap_or_else(|| Ssh::Confirm(expected_stdin(&p.reply)));
    let ssh = RecSsh {
        answer,
        zone: zone_of(p.host),
        calls: RefCell::new(vec![]),
    };
    let zone = || {
        order.borrow_mut().push("zone");
        Some(ZONE.to_string())
    };
    let files: &dyn Files = if p.stamp_fails { &NoStamp } else { &StdFiles };
    let seams = Seams {
        files,
        unprotect: &unprotect,
        ssh: &ssh,
        zone: &zone,
    };
    let real = agentspace_platforms::for_platform(host_platform(p.host).unwrap_or("linux/arm64"))
        .expect("a supported platform");
    let no_script = NoScript(real);
    let platform: &dyn HostPlatform = if p.no_script { &no_script } else { real };
    let say = FakeSay::new(p.mode);
    let outcome = push_on_with_github(
        &ctx,
        &say,
        INSTANCE,
        p.alias,
        p.forced,
        &seams,
        p.host,
        platform,
        &|| Some(WINDOWS_ID.to_string()),
        &github,
    );
    let stamp_after = std::fs::read(stamp_path_for(&ctx, p.host)).ok();
    Out {
        outcome,
        printed: say.printed(),
        events: say.events.borrow().clone(),
        ssh: ssh.calls.borrow().clone(),
        reads: reads.borrow().clone(),
        order: order.borrow().clone(),
        stamp_after,
    }
}

/// The stamp file of a confirmed push of `content` to `host`, over the zone that host is given.
fn stamp_of(host: &str, content: &[u8]) -> Vec<u8> {
    stamp_file_bytes(&stamp_upper(zone_of(host), content))
}

fn sending() -> String {
    SENDING.to_string()
}

fn ages(day: &str) -> String {
    github_token_ages(PROJECT, day)
}

fn ran_out(day: &str) -> String {
    github_token_ran_out(PROJECT, day)
}

// ---------------------------------------------------------------------------------------------
// The warnings' texts, as api.md pins them.
// ---------------------------------------------------------------------------------------------

/// Catches: a changed word, name order or full stop in any of the four texts (the only place the
/// literal texts are held).
#[test]
fn the_warning_texts_are_the_pinned_ones() {
    assert_eq!(
        github_not_read("proj", "it is gone"),
        "agentspace: Could not read proj's GitHub token (it is gone); gh and git on the host will not use it this session."
    );
    assert_eq!(
        GITHUB_TOKEN_NOT_SENDABLE,
        "it is empty or holds a CR, an LF or a NUL"
    );
    assert_eq!(
        github_token_ages("proj", "2027-01-02"),
        "agentspace: proj's GitHub token runs out on 2027-01-02; store a new one with agentspace-operator github-token -Project proj."
    );
    assert_eq!(
        github_token_ran_out("proj", "2027-01-02"),
        "agentspace: proj's GitHub token ran out on 2027-01-02; store a new one with agentspace-operator github-token -Project proj."
    );
}

/// Catches: a changed word, name or full stop in the line a failed push adds for the token (the
/// architect, fix pass 4).
#[test]
fn the_not_installed_text_is_the_ruled_one() {
    assert_eq!(
        github_not_installed("proj"),
        "agentspace: proj's GitHub token may not have reached the host either; gh and git there use whatever copy it had before, if any."
    );
}

// ---------------------------------------------------------------------------------------------
// P1: what is sent.
// ---------------------------------------------------------------------------------------------

/// Catches: a third line missing, written before the others, joined by CRLF, or lacking its LF.
#[test]
fn a_due_push_with_a_token_sends_exactly_three_lf_lines() {
    for host in HOSTS {
        let _on = OnHost(host);
        for host in [host, host] {
            let env = Env::new();
            let out = run(&env, &params(host, token_reply(GH)));
            assert_eq!(out.outcome, Outcome::Pushed, "{host}");
            let stdin = out.stdin();
            assert!(
                stdin == three_lines(GH).as_slice(),
                "{host}: the bytes sent"
            );
            assert_eq!(
                stdin.iter().filter(|&&b| b == b'\n').count(),
                3,
                "{host}: the LF count"
            );
            assert!(!stdin.contains(&b'\r'), "{host}: a CR");
            assert!(
                stdin.ends_with(b"\n") && !stdin.ends_with(b"\n\n"),
                "{host}"
            );
            let text = std::str::from_utf8(stdin).unwrap();
            assert!(
                text.lines().nth(2) == Some(format!("GITHUB_TOKEN={GH}").as_str()),
                "{host}: the third line"
            );
        }
    }
}

/// Catches: a third line sent with no token (`GITHUB_TOKEN=` alone), or any change to today's two.
#[test]
fn no_token_sends_todays_two_lines_byte_for_byte() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let out = run(&env, &params(host, Reply::Absent));
        assert_eq!(out.outcome, Outcome::Pushed, "{host}");
        assert!(out.stdin() == CONTENT.as_bytes(), "{host}: the bytes sent");
        assert_eq!(
            out.printed,
            vec![sending()],
            "{host}: no warning for Ok(None)"
        );
    }
}

/// Catches: the Windows platform left without the third line (L1): its project's token not read,
/// read more than once, or read and not sent; a stamp over the two lines, or over the IANA name in
/// place of the Windows zone ID; and G7's warning kept from a Windows host.
#[test]
fn a_windows_host_reads_its_projects_token_once_and_is_sent_three_lines() {
    let env = Env::new();
    // Old enough for G7's warning, which a Windows host's person gets too.
    let stored = NOW - 400 * DAY;
    let reply = Reply::Token(GH.to_string(), stored);
    let out = run(&env, &params(HOST_WIN, reply));
    assert_eq!(out.reads.len(), 1, "the number of reader calls");
    assert_eq!(out.reads[0].0, env.home(), "the home");
    assert_eq!(out.reads[0].1, PROJECT, "the project");
    assert!(out.stdin() == three_lines(GH).as_slice(), "the bytes sent");
    assert_eq!(
        out.printed,
        vec![ran_out(&utc_day(stored + 366 * DAY)), sending()],
        "what is printed, in order"
    );
    assert_eq!(out.outcome, Outcome::Pushed);
    assert_eq!(
        out.stamp_after,
        Some(stamp_file_bytes(&stamp_upper(WINDOWS_ID, &three_lines(GH)))),
        "the stamp over the Windows zone ID and three lines"
    );
    assert_eq!(out.order, vec!["github", "zone"], "the order");
}

/// Catches: the remote half (P11) holding `%`, a double quote, a control character or a trailing
/// backslash, or the token itself, encoded or not: the command is the same whatever the token is,
/// and with none.
#[test]
fn the_remote_command_obeys_its_rules_and_never_holds_the_token() {
    for host in HOSTS {
        let _on = OnHost(host);
        let command = |reply: Reply| {
            let env = Env::new();
            let out = run(&env, &params(host, reply));
            out.ssh[0].args.last().unwrap().clone()
        };
        let cmd = command(token_reply(GH));
        assert_remote_command_ok(&cmd);
        let in_command = [GH, MARKER].iter().filter(|n| cmd.contains(**n)).count();
        assert_eq!(
            in_command, 0,
            "{host}: the number of token forms in the command"
        );
        assert!(
            command(token_reply(GH_B)) == cmd,
            "{host}: the command differs with another token"
        );
        assert!(
            command(Reply::Absent) == cmd,
            "{host}: the command differs with no token"
        );
    }
}

/// Catches: anything put around the row's remote half, such as a step that needs what a later
/// install puts on the host (#0551, I5): the command sent is the row's script, made its own way.
#[test]
fn the_command_sent_is_the_rows_push_script_alone() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let out = run(&env, &params(host, token_reply(GH)));
        let row = agentspace_platforms::for_platform(host_platform(host).unwrap())
            .expect("a supported platform");
        let script = row.push_script(zone_of(host)).expect("the remote half");
        let want = row.remote_command(&script).expect("the remote command");
        assert!(
            out.ssh[0].args.last() == Some(&want),
            "{host}: the ssh's last argument"
        );
    }
}

/// Catches: `content_with_github` leaving out the third line, or sending a token it must refuse.
#[test]
fn content_with_github_gives_three_lines_two_lines_or_none() {
    struct Plain(Vec<u8>);
    impl agentspace_push::Unprotect for Plain {
        fn unprotect(&self, _blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
            Some(Zeroizing::new(self.0.clone()))
        }
    }
    let bot = read_token(&good_credential(), &Plain(utf16le(TOKEN))).expect("a Bot token");
    let github = GithubToken::new(GH.to_string(), FRESH);
    assert!(
        content_with_github(Some(BASE), &bot, Some(&github))
            .expect("three lines")
            .as_bytes()
            == three_lines(GH).as_slice(),
        "the content"
    );
    assert!(
        content_with_github(Some(BASE), &bot, None)
            .expect("two lines")
            .as_bytes()
            == CONTENT.as_bytes(),
        "the content"
    );
    assert!(
        content_with_github(None, &bot, Some(&github)).is_none(),
        "no base URL"
    );
    for bad in ["", "a\rb", "a\nb", "a\0b"] {
        let t = GithubToken::new(bad.to_string(), FRESH);
        assert!(
            content_with_github(Some(BASE), &bot, Some(&t)).is_none(),
            "a token that is not sendable ({} bytes)",
            bad.len()
        );
    }
}

// ---------------------------------------------------------------------------------------------
// P5: the stamp covers the token.
// ---------------------------------------------------------------------------------------------

/// Catches: a stamp over the two lines alone, over another order, or not over the instance and zone.
#[test]
fn the_stamp_is_the_sha256_of_the_instance_the_zone_and_the_three_lines() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let out = run(&env, &params(host, token_reply(GH)));
        assert_eq!(out.outcome, Outcome::Pushed, "{host}");
        assert_eq!(
            out.stamp_after,
            Some(stamp_of(host, &three_lines(GH))),
            "{host}"
        );
        assert_ne!(
            out.stamp_after,
            Some(stamp_of(host, CONTENT.as_bytes())),
            "{host}: the two-line stamp differs"
        );
    }
}

/// Catches: `box_hash` taken over the first two lines, or over the token alone: the host's hash of
/// what it wrote then fails to match, and the push is not confirmed.
#[test]
fn a_host_that_confirms_the_hash_of_two_lines_for_three_is_not_confirmed() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.ssh = Some(Ssh::Confirm(CONTENT.as_bytes().to_vec()));
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::NotConfirmed);
        assert_eq!(
            out.printed,
            vec![
                sending(),
                NOT_CONFIRMED.to_string(),
                github_not_installed(PROJECT)
            ]
        );
        assert_eq!(out.stamp_after, None, "no stamp for a push not confirmed");
    }
}

/// Catches: a stamp that ignores the token (the same token pushing every time).
#[test]
fn the_same_token_is_not_due_again_after_a_confirmed_push() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let first = run(&env, &params(host, token_reply(GH)));
        assert_eq!(first.outcome, Outcome::Pushed);
        let second = run(&env, &params(host, token_reply(GH)));
        assert_eq!(second.outcome, Outcome::NotDue);
        assert_eq!(second.ssh.len(), 0, "the number of ssh calls");
        assert_eq!(second.printed, Vec::<String>::new());
    }
}

/// Catches: a stamp that does not cover the third line (a new token pushing nothing).
#[test]
fn a_new_token_is_due() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, token_reply(GH)));
        let second = run(&env, &params(host, token_reply(GH_B)));
        assert_eq!(second.outcome, Outcome::Pushed);
        assert!(
            second.stdin() == three_lines(GH_B).as_slice(),
            "the bytes sent"
        );
        assert_eq!(second.stamp_after, Some(stamp_of(host, &three_lines(GH_B))));
    }
}

/// Catches: a token that goes away leaving the host's copy of it in place (P9 depends on this push
/// being due and sending two lines).
#[test]
fn a_token_gone_is_due_and_sends_two_lines() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, token_reply(GH)));
        let second = run(&env, &params(host, Reply::Absent));
        assert_eq!(second.outcome, Outcome::Pushed);
        assert!(second.stdin() == CONTENT.as_bytes(), "the bytes sent");
        assert_eq!(second.stamp_after, Some(stamp_of(host, CONTENT.as_bytes())));
    }
}

/// Catches: a token that stops being readable keeping the three-line stamp, so the push is not due
/// and the host's copy of the token is never removed (fail closed).
#[test]
fn a_token_that_stops_being_readable_makes_the_push_due() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, token_reply(GH)));
        let second = run(&env, &params(host, Reply::Fail(StateFailure::Unreadable)));
        assert_eq!(second.outcome, Outcome::Pushed);
        assert!(second.stdin() == CONTENT.as_bytes(), "the bytes sent");
    }
}

/// Catches: a token that appears after a two-line push leaving the push not due.
#[test]
fn a_token_that_appears_after_a_two_line_push_is_due() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, Reply::Absent));
        let second = run(&env, &params(host, token_reply(GH)));
        assert_eq!(second.outcome, Outcome::Pushed);
        assert!(
            second.stdin() == three_lines(GH).as_slice(),
            "the bytes sent"
        );
    }
}

/// Catches: the forced push (sync's) taking the stamp's word for it with a token present.
#[test]
fn a_forced_push_sends_three_lines_though_the_stamp_matches() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, token_reply(GH)));
        let mut p = params(host, token_reply(GH));
        p.forced = true;
        let second = run(&env, &p);
        assert_eq!(second.outcome, Outcome::Pushed);
        assert!(
            second.stdin() == three_lines(GH).as_slice(),
            "the bytes sent"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The reader's failures.
// ---------------------------------------------------------------------------------------------

/// Catches: an `Err` that sends nothing, sends three lines, warns twice, warns without the
/// sentence, or warns after the Sending line; and a variant matched by name and treated apart.
#[test]
fn every_err_warns_once_before_sending_and_sends_two_lines() {
    for host in HOSTS {
        let _on = OnHost(host);
        for failure in ALL_FAILURES {
            let env = Env::new();
            let out = run(&env, &params(host, Reply::Fail(failure.clone())));
            let name = format!("{failure:?}");
            assert_eq!(out.outcome, Outcome::Pushed, "{name}");
            assert_eq!(
                out.printed,
                vec![github_not_read(PROJECT, &sentence(&failure)), sending()],
                "{name}: what is printed, in order"
            );
            assert!(out.stdin() == CONTENT.as_bytes(), "{name}: the bytes sent");
            assert_eq!(out.reads.len(), 1, "{name}: the number of reader calls");
        }
    }
}

/// Catches: a warning that prints only when the push is due.
#[test]
fn an_err_warns_even_when_the_push_is_not_due() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, Reply::Absent));
        let second = run(&env, &params(host, Reply::Fail(StateFailure::NotDecrypted)));
        assert_eq!(second.outcome, Outcome::NotDue);
        assert_eq!(
            second.printed,
            vec![github_not_read(
                PROJECT,
                &sentence(&StateFailure::NotDecrypted)
            )]
        );
        assert_eq!(second.ssh.len(), 0, "the number of ssh calls");
    }
}

/// Catches: a token with an empty value, a CR, an LF or a NUL put on the content (it would break the
/// framing or make the host install another value), or a G7 warning for it.
#[test]
fn a_token_that_cannot_be_sent_warns_with_the_fixed_sentence_and_sends_two_lines() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, bad) in [
            ("empty", ""),
            ("a CR", "github_pat_a\rb"),
            ("an LF", "github_pat_a\nGITHUB_TOKEN=x"),
            ("a NUL", "github_pat_a\0b"),
        ] {
            let env = Env::new();
            // Stored long ago: a G7 warning would show if the push checked age first.
            let reply = Reply::Token(bad.to_string(), NOW - 400 * DAY);
            let out = run(&env, &params(host, reply));
            assert_eq!(
                out.printed,
                vec![
                    github_not_read(PROJECT, GITHUB_TOKEN_NOT_SENDABLE),
                    sending()
                ],
                "{name}"
            );
            assert!(out.stdin() == CONTENT.as_bytes(), "{name}: the bytes sent");
            assert_eq!(out.outcome, Outcome::Pushed, "{name}");
        }
    }
}

/// Catches: the warning of an unsendable token printed only on a due push.
#[test]
fn an_unsendable_token_warns_when_the_push_is_not_due_too() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        run(&env, &params(host, Reply::Absent));
        let second = run(&env, &params(host, token_reply("")));
        assert_eq!(second.outcome, Outcome::NotDue);
        assert_eq!(
            second.printed,
            vec![github_not_read(PROJECT, GITHUB_TOKEN_NOT_SENDABLE)]
        );
    }
}

/// Catches: the reader asked more than once for one push, due or not.
#[test]
fn the_reader_is_asked_once_for_each_push() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let due = run(&env, &params(host, token_reply(GH)));
        assert_eq!(due.reads.len(), 1, "a due push");
        let not_due = run(&env, &params(host, token_reply(GH)));
        assert_eq!(not_due.outcome, Outcome::NotDue);
        assert_eq!(not_due.reads.len(), 1, "a push not due");
    }
}

// ---------------------------------------------------------------------------------------------
// G7: the token's age.
// ---------------------------------------------------------------------------------------------

/// A push to `host` at `NOW` of a token stored `age` seconds before it.
fn aged(host: &'static str, age: i64) -> Out {
    let env = Env::new();
    run(&env, &params(host, Reply::Token(GH.to_string(), NOW - age)))
}

/// Catches: a threshold below 351 days (the 350th day's push already warns).
#[test]
fn a_token_stored_350_days_ago_gets_no_warning() {
    for host in HOSTS {
        let _on = OnHost(host);
        let out = aged(host, 350 * DAY);
        assert_eq!(out.printed, vec![sending()]);
        assert!(out.stdin() == three_lines(GH).as_slice(), "the bytes sent");
    }
}

/// Catches: a threshold of 352 days or a strict comparison at exactly 351 days.
#[test]
fn a_token_stored_exactly_351_days_ago_gets_one_ages_warning_and_is_still_sent() {
    for host in HOSTS {
        let _on = OnHost(host);
        let stored = NOW - 351 * DAY;
        let out = aged(host, 351 * DAY);
        let day = utc_day(stored + 366 * DAY);
        assert_eq!(out.printed, vec![ages(&day), sending()]);
        assert!(out.stdin() == three_lines(GH).as_slice(), "the bytes sent");
        assert_eq!(out.outcome, Outcome::Pushed);
    }
}

/// Catches: a threshold of 351 days minus one second counting as 351.
#[test]
fn a_token_stored_one_second_short_of_351_days_gets_no_warning() {
    for host in HOSTS {
        let _on = OnHost(host);
        let out = aged(host, 351 * DAY - 1);
        assert_eq!(out.printed, vec![sending()]);
    }
}

/// Catches: the day taken as stored_at plus 365 days, or the span not following the leap year, or
/// the date taken in another zone. Each stored_at and its day are worked out by hand: 2026-01-01
/// 00:00 UTC is 1767225600 and plus 366 days is 2027-01-02; 2023-12-15 00:00 UTC is 1702598400, and
/// the span over 2024's leap day ends on 2024-12-15; and 23:59:59 on 2026-01-01 still gives
/// 2027-01-02 (a date, not a rounding).
#[test]
fn the_day_is_stored_at_plus_366_days_as_a_utc_date() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (stored_at, want) in [
            (1_767_225_600_i64, "2027-01-02"),
            (1_702_598_400, "2024-12-15"),
            (1_767_225_600 + 86_399, "2027-01-02"),
        ] {
            let env = Env::new();
            let mut p = params(host, Reply::Token(GH.to_string(), stored_at));
            p.now = stored_at + 351 * DAY;
            let out = run(&env, &p);
            assert_eq!(
                out.printed,
                vec![ages(want), sending()],
                "stored at {stored_at}"
            );
        }
    }
}

/// Catches: the day reached as the last day of use, with the ran-out text a day early or late.
#[test]
fn a_token_one_second_short_of_366_days_is_still_about_to_run_out() {
    for host in HOSTS {
        let _on = OnHost(host);
        let stored = NOW - (366 * DAY - 1);
        let out = aged(host, 366 * DAY - 1);
        assert_eq!(
            out.printed,
            vec![ages(&utc_day(stored + 366 * DAY)), sending()]
        );
    }
}

/// Catches: the ran-out text missing at exactly 366 days, or used from 365.
#[test]
fn a_token_stored_366_days_ago_or_more_gets_the_ran_out_warning() {
    for host in HOSTS {
        let _on = OnHost(host);
        for age in [366 * DAY, 400 * DAY] {
            let stored = NOW - age;
            let out = aged(host, age);
            let day = utc_day(stored + 366 * DAY);
            assert_eq!(out.printed, vec![ran_out(&day), sending()], "age {age}");
            assert!(out.stdin() == three_lines(GH).as_slice(), "age {age}");
        }
    }
}

/// Catches: a token stored in the future counted as old (a negative age used as a magnitude).
#[test]
fn a_token_stored_in_the_future_gets_no_warning() {
    for host in HOSTS {
        let _on = OnHost(host);
        let out = aged(host, -400 * DAY);
        assert_eq!(out.printed, vec![sending()]);
    }
}

/// Catches: G7's warning missing on a push that is not due, which is most pushes.
#[test]
fn the_age_warning_prints_on_a_push_that_is_not_due() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let stored = NOW - 351 * DAY;
        run(&env, &params(host, Reply::Token(GH.to_string(), stored)));
        let second = run(&env, &params(host, Reply::Token(GH.to_string(), stored)));
        assert_eq!(second.outcome, Outcome::NotDue);
        assert_eq!(second.printed, vec![ages(&utc_day(stored + 366 * DAY))]);
        assert_eq!(second.ssh.len(), 0, "the number of ssh calls");
    }
}

/// Catches: a warning for a read failure or an absent token that reads as an age.
#[test]
fn no_age_warning_for_a_read_failure_or_no_token() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, reply) in [
            ("an absent token", Reply::Absent),
            ("a read failure", Reply::Fail(StateFailure::Unreadable)),
        ] {
            let env = Env::new();
            let out = run(&env, &params(host, reply));
            let aged_texts = out
                .printed
                .iter()
                .filter(|l| l.contains("runs out on") || l.contains("ran out on"))
                .count();
            assert_eq!(aged_texts, 0, "{host}, {name}: the number of age warnings");
        }
    }
}

/// Catches: G7's warning printed in the ProxyCommand's caller mode (the architect's amendment: a
/// person's `up` and `sync` alone print it), whether the token is about to run out or has run out,
/// and a caller-mode push that no longer sends the token it does not warn about.
#[test]
fn caller_mode_gets_no_age_warning_at_360_days_or_after_366() {
    for host in HOSTS {
        let _on = OnHost(host);
        for age in [360 * DAY, 366 * DAY] {
            let env = Env::new();
            let mut p = params(host, Reply::Token(GH.to_string(), NOW - age));
            p.mode = Mode::Caller;
            let out = run(&env, &p);
            assert_eq!(out.outcome, Outcome::Pushed, "age {age}");
            let warnings = out
                .events
                .iter()
                .filter(|e| matches!(e, Ev::Warning(_)))
                .count();
            assert_eq!(warnings, 0, "age {age}: the number of warnings asked");
            assert_eq!(
                out.printed,
                Vec::<String>::new(),
                "age {age}: nothing printed"
            );
            assert!(
                out.stdin() == three_lines(GH).as_slice(),
                "age {age}: the bytes sent"
            );
        }
    }
}

/// Catches: the caller-mode gate applied to a person's push too, so that `up` and `sync` lose G7's
/// warning at the threshold.
#[test]
fn a_persons_push_warns_at_351_days() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let stored = NOW - 351 * DAY;
        let mut p = params(host, Reply::Token(GH.to_string(), stored));
        p.mode = Mode::Person;
        let out = run(&env, &p);
        let day = utc_day(stored + 366 * DAY);
        assert_eq!(
            out.events.first(),
            Some(&Ev::Warning(ages(&day))),
            "the first call"
        );
        assert_eq!(out.printed, vec![ages(&day), sending()]);
        assert_eq!(out.outcome, Outcome::Pushed);
    }
}

/// Catches: the read-failure warning gated on a person's mode along with G7's (it prints on every
/// push that reads the token, caller mode included), or printed in caller mode other than through
/// Say's caller-mode form.
#[test]
fn caller_mode_still_warns_a_read_failure() {
    for host in HOSTS {
        let _on = OnHost(host);
        for failure in ALL_FAILURES {
            let env = Env::new();
            let mut p = params(host, Reply::Fail(failure.clone()));
            p.mode = Mode::Caller;
            let out = run(&env, &p);
            let name = format!("{failure:?}");
            let text = github_not_read(PROJECT, &sentence(&failure));
            let warnings: Vec<&Ev> = out
                .events
                .iter()
                .filter(|e| matches!(e, Ev::Warning(_)))
                .collect();
            assert_eq!(
                warnings,
                vec![&Ev::Warning(text.clone())],
                "{name}: the warnings asked"
            );
            assert_eq!(
                out.printed,
                vec![to_caller(&text)],
                "{name}: what is printed"
            );
            assert!(out.stdin() == CONTENT.as_bytes(), "{name}: the bytes sent");
            assert_eq!(out.outcome, Outcome::Pushed, "{name}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// A failed push whose content held the token (the architect, fix pass 4).
// ---------------------------------------------------------------------------------------------

/// The four failures after the content was built and before the host confirmed its hash, each with
/// the warning it prints: `(name, its Params' changes, its warning, its outcome)`.
fn failures_after_content(
    host: &'static str,
    reply: Reply,
) -> Vec<(&'static str, Params, String, Outcome)> {
    let base = || params(host, reply.clone());
    vec![
        (
            "not confirmed",
            Params {
                ssh: Some(Ssh::Stdout(String::new())),
                ..base()
            },
            NOT_CONFIRMED.to_string(),
            Outcome::NotConfirmed,
        ),
        (
            "timed out",
            Params {
                ssh: Some(Ssh::TimedOut),
                ..base()
            },
            TIMED_OUT.to_string(),
            Outcome::TimedOut,
        ),
        (
            "could not start",
            Params {
                ssh: Some(Ssh::CouldNotStart),
                ..base()
            },
            COULD_NOT_SEND.to_string(),
            Outcome::CouldNotSend,
        ),
        (
            "could not build the remote half",
            Params {
                no_script: true,
                ..base()
            },
            COULD_NOT_SEND.to_string(),
            Outcome::CouldNotSend,
        ),
    ]
}

/// The warnings the push asked `Say` for, in order.
fn warnings_asked(out: &Out) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Ev::Warning(w) => Some(w.clone()),
            _ => None,
        })
        .collect()
}

/// Catches: a failed push that sent the token and does not say it was not installed, says it
/// before its warning or more than once, or records a stamp; on each platform.
#[test]
fn each_failure_with_a_token_warns_then_says_the_token_was_not_installed() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, p, warning, outcome) in failures_after_content(host, token_reply(GH)) {
            let env = Env::new();
            let out = run(&env, &p);
            assert_eq!(out.outcome, outcome, "{host}, {name}");
            assert_eq!(
                out.printed,
                vec![sending(), warning, github_not_installed(PROJECT)],
                "{host}, {name}: what is printed, in order"
            );
            assert_eq!(out.stamp_after, None, "{host}, {name}: a stamp was written");
            assert_eq!(
                out.reads.len(),
                1,
                "{host}, {name}: the number of reader calls"
            );
        }
    }
}

/// Catches: the line printed for content that held no token: none stored, one that cannot be
/// read, and one that cannot be sent, each of which sends the two lines.
#[test]
fn a_failure_with_no_token_in_the_content_says_nothing_of_it() {
    let replies = [
        ("no token", Reply::Absent, None),
        (
            "a read failure",
            Reply::Fail(StateFailure::Unreadable),
            Some(github_not_read(
                PROJECT,
                &sentence(&StateFailure::Unreadable),
            )),
        ),
        (
            "a token that cannot be sent",
            token_reply(&format!("{GH}\nx")),
            Some(github_not_read(PROJECT, GITHUB_TOKEN_NOT_SENDABLE)),
        ),
    ];
    for host in HOSTS {
        let _on = OnHost(host);
        for (what, reply, before) in &replies {
            for (name, p, warning, outcome) in failures_after_content(host, reply.clone()) {
                let env = Env::new();
                let out = run(&env, &p);
                assert_eq!(out.outcome, outcome, "{host}, {what}, {name}");
                let mut expected: Vec<String> = before.iter().cloned().collect();
                expected.push(sending());
                expected.push(warning);
                assert_eq!(
                    out.printed, expected,
                    "{host}, {what}, {name}: what is printed"
                );
                // A remote half that cannot be built starts no ssh, so nothing is sent.
                if !p.no_script {
                    assert!(
                        out.stdin() == CONTENT.as_bytes(),
                        "{host}, {what}, {name}: the bytes sent"
                    );
                }
            }
        }
    }
}

/// Catches: the line given to `Say` other than as a warning (as progress or detail), or apart from
/// the warning it follows. `-Quiet` lives in the operator's printer, not in the push: the push asks
/// for both lines through `Say::warning`, one after the other, so whatever the printer does with
/// the first warning, `-Quiet` included, it does with the second.
#[test]
fn the_line_is_asked_as_a_warning_right_after_the_one_it_follows() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, p, warning, _) in failures_after_content(host, token_reply(GH)) {
            let env = Env::new();
            let out = run(&env, &p);
            let n = out.events.len();
            assert!(n >= 2, "{name}: the number of calls");
            assert_eq!(
                out.events[n - 2..].to_vec(),
                vec![
                    Ev::Warning(warning),
                    Ev::Warning(github_not_installed(PROJECT))
                ],
                "{name}: the last two calls"
            );
            let elsewhere = out.events[..n - 2]
                .iter()
                .filter(|e| match e {
                    Ev::Warning(t) | Ev::Detail(t) => t.contains("may not have reached"),
                    Ev::Progress { person, .. } => person.contains("may not have reached"),
                })
                .count();
            assert_eq!(elsewhere, 0, "{name}: the line asked elsewhere");
        }
    }
}

/// Catches: the line gated on a person's mode, as G7's age warning is: it prints in the
/// ProxyCommand's caller mode too, after the caller's form of the warning it follows.
#[test]
fn caller_mode_prints_the_line_too() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, mut p, warning, outcome) in failures_after_content(host, token_reply(GH)) {
            p.mode = Mode::Caller;
            let env = Env::new();
            let out = run(&env, &p);
            assert_eq!(out.outcome, outcome, "{name}");
            assert_eq!(
                warnings_asked(&out),
                vec![warning.clone(), github_not_installed(PROJECT)],
                "{name}: the warnings asked"
            );
            assert_eq!(
                out.printed,
                vec![
                    to_caller(&warning),
                    to_caller(&github_not_installed(PROJECT))
                ],
                "{name}: what is printed"
            );
        }
    }
}

/// Catches: the line printed once the host confirmed the content's hash, which covers
/// the host's copy of the token: a zone the host did not take, and a stamp that cannot be written. And for a bad
/// alias, which comes before any content is built.
#[test]
fn no_line_after_a_confirmed_hash_or_before_the_content() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.ssh = Some(Ssh::Stdout(format!(
            "{}  -\nzone-failed\n",
            sha_lower(&three_lines(GH))
        )));
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::ZoneNotTaken);
        assert_eq!(
            out.printed,
            vec![sending(), zone_not_taken(zone_of(host))],
            "a zone not taken: what is printed"
        );

        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.stamp_fails = true;
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::CouldNotSend);
        assert_eq!(
            out.printed,
            vec![
                sending(),
                COULD_NOT_SEND.to_string(),
                if cfg!(windows) {
                    "agentspace: The push's stamp could not be written: the folder could not be made: Windows error 5."
                } else {
                    "agentspace: The push's stamp could not be written: the folder could not be made: error 5."
                }
                .to_string(),
            ],
            "a stamp not written: what is printed"
        );
        assert!(
            out.stdin() == three_lines(GH).as_slice(),
            "a stamp not written: the bytes sent"
        );

        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.alias = "-oProxyCommand=x";
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::BadAlias);
        assert_eq!(
            warnings_asked(&out).len(),
            1,
            "a bad alias: the number of warnings asked"
        );
        assert!(
            !warnings_asked(&out).contains(&github_not_installed(PROJECT)),
            "a bad alias: the line was asked"
        );
    }
}

/// The UTC date of a unix time, worked out by days since the epoch (the civil-from-days rule).
fn utc_day(unix: i64) -> String {
    let z = unix.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Catches: the helper above being wrong, which would make every G7 date test agree with a wrong push.
#[test]
fn the_date_helper_agrees_with_dates_worked_out_by_hand() {
    assert_eq!(utc_day(1_767_225_600), "2026-01-01");
    assert_eq!(utc_day(1_767_225_600 + 366 * DAY), "2027-01-02");
    assert_eq!(utc_day(1_702_598_400), "2023-12-15");
    assert_eq!(utc_day(1_702_598_400 + 366 * DAY), "2024-12-15");
    assert_eq!(utc_day(0), "1970-01-01");
}

// ---------------------------------------------------------------------------------------------
// When the reader is called.
// ---------------------------------------------------------------------------------------------

/// Catches: the reader asked before the nested check.
#[test]
fn the_reader_is_not_asked_for_a_nested_unforced_push() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.nested = true;
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::Nested);
        assert_eq!(out.reads.len(), 0, "the number of reader calls");
        assert_eq!(out.ssh.len(), 0, "the number of ssh calls");
        assert_eq!(out.printed, Vec::<String>::new());
    }
}

/// Catches: a forced push (sync's) stopped by the nested variable and so never sending the token.
#[test]
fn a_nested_forced_push_asks_the_reader_and_sends() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.nested = true;
        p.forced = true;
        let out = run(&env, &p);
        assert_eq!(out.reads.len(), 1, "the number of reader calls");
        assert!(out.stdin() == three_lines(GH).as_slice(), "the bytes sent");
    }
}

/// Catches: the reader asked before the host's name is checked.
#[test]
fn the_reader_is_not_asked_for_a_bad_host_name() {
    for host in [
        "Bad_Host",
        "..",
        "",
        "proj.linux-arm64",
        "proj.windows-arm64",
        "proj.windows-AMD64",
        ".windows-amd64",
        "Bad_Host.windows-amd64",
    ] {
        let env = Env::new();
        let out = run(&env, &params(host, token_reply(GH)));
        assert_eq!(out.outcome, Outcome::BadAlias, "{host:?}");
        assert_eq!(out.reads.len(), 0, "{host:?}: the number of reader calls");
        assert_eq!(out.ssh.len(), 0, "{host:?}: the number of ssh calls");
    }
}

/// Catches: the reader asked before the alias is checked.
#[test]
fn the_reader_is_not_asked_for_a_bad_alias() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.alias = "-oProxyCommand=x";
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::BadAlias);
        assert_eq!(out.reads.len(), 0, "the number of reader calls");
    }
}

/// Catches: the reader given the host's whole name (`proj.linux-amd64`) in place of its project, or
/// another home than the context's.
#[test]
fn the_reader_gets_the_contexts_home_and_the_hosts_project() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let out = run(&env, &params(host, token_reply(GH)));
        assert_eq!(out.reads.len(), 1, "{host}: the number of reader calls");
        assert_eq!(out.reads[0].0, env.home(), "{host}: the home");
        assert_eq!(out.reads[0].1, PROJECT, "{host}: the project");
    }
}

/// Catches: the reader asked before the receipt (a laptop with no localswim would read the token
/// and, with a G7 warning, print for a push that can never happen).
#[test]
fn the_reader_is_not_asked_when_the_receipt_is_missing() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let mut p = params(host, token_reply(GH));
        p.receipt = false;
        p.credential = Cred::Missing;
        let out = run(&env, &p);
        assert_eq!(out.outcome, Outcome::NoReceipt);
        assert_eq!(out.reads.len(), 0, "the number of reader calls");
        assert_eq!(out.printed, Vec::<String>::new());
    }
}

/// Catches: the reader asked before the Bot credential is read, or a github warning printed beside
/// the credential's own.
#[test]
fn the_reader_is_not_asked_when_the_credential_is_unreadable() {
    for host in HOSTS {
        let _on = OnHost(host);
        for (name, cred) in [("missing", Cred::Missing), ("garbage", Cred::Garbage)] {
            let env = Env::new();
            let mut p = params(host, token_reply(GH));
            p.credential = cred;
            let out = run(&env, &p);
            assert_eq!(out.outcome, Outcome::CouldNotRead, "{name}");
            assert_eq!(out.reads.len(), 0, "{name}: the number of reader calls");
            assert_eq!(out.printed, vec![COULD_NOT_READ.to_string()], "{name}");
            assert_eq!(out.ssh.len(), 0, "{name}: the number of ssh calls");
        }
    }
}

/// Catches: the GitHub token read after the zone, or the zone asked first.
#[test]
fn the_github_token_is_read_after_the_credential_and_before_the_zone() {
    for host in HOSTS {
        let _on = OnHost(host);
        let env = Env::new();
        let out = run(&env, &params(host, token_reply(GH)));
        assert_eq!(out.order, vec!["github", "zone"]);
    }
}

// ---------------------------------------------------------------------------------------------
// P6: secrecy.
// ---------------------------------------------------------------------------------------------

fn count_in(hay: &[u8], needles: &[&str]) -> usize {
    needles
        .iter()
        .filter(|n| hay.windows(n.len()).any(|w| w == n.as_bytes()))
        .count()
}

/// Every file under the throwaway folder as `(name, bytes)`.
fn files_under(dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        out.push((p.to_string_lossy().into_owned(), Vec::new()));
        if p.is_dir() {
            files_under(&p, out);
        } else if let Ok(bytes) = std::fs::read(&p) {
            out.push((String::new(), bytes));
        }
    }
}

/// Counts the places the planted token or its marker is in, outside the ssh's stdin. A place is
/// counted once however often the token is in it.
fn leaks(env: &Env, out: &Out) -> usize {
    let needles = [GH, GH_B, MARKER];
    let mut places: Vec<Vec<u8>> = Vec::new();
    for line in &out.printed {
        places.push(line.clone().into_bytes());
    }
    for event in &out.events {
        places.push(format!("{event:?}").into_bytes());
    }
    places.push(format!("{:?}", out.outcome).into_bytes());
    if let Some(stamp) = &out.stamp_after {
        places.push(stamp.clone());
    }
    for call in &out.ssh {
        for arg in &call.args {
            places.push(arg.clone().into_bytes());
        }
        for (k, v) in &call.env {
            places.push(format!("{k}={v}").into_bytes());
        }
        // `SshCall`'s Debug gives the stdin's byte count and never its bytes.
        places.push(format!("{call:?}").into_bytes());
    }
    for (project, home) in out.reads.iter().map(|(h, p)| (p, h)) {
        places.push(project.clone().into_bytes());
        places.push(home.to_string_lossy().into_owned().into_bytes());
    }
    let mut files = Vec::new();
    files_under(env.tmp.path(), &mut files);
    for (name, bytes) in files {
        places.push(name.into_bytes());
        places.push(bytes);
    }
    places.iter().filter(|p| count_in(p, &needles) > 0).count()
}

/// Catches: the token in an ssh argument, a message, the stamp, any file or the process's
/// environment, on any path, and a check that cannot fail (the planted token must show on stdin).
#[test]
fn the_planted_token_is_on_the_ssh_stdin_and_nowhere_else_on_every_path() {
    for host in HOSTS {
        let _on = OnHost(host);
        let rows: Vec<(&str, Params)> = {
            let base = |ssh: Option<Ssh>| Params {
                ssh,
                ..params(host, token_reply(GH))
            };
            vec![
                ("a confirmed push", base(None)),
                (
                    "a host that echoes the token as junk",
                    base(Some(Ssh::Stdout(format!("banner\n{GH}\n")))),
                ),
                (
                    "a host that echoes the content then confirms",
                    base(Some(Ssh::Stdout(format!(
                        "GITHUB_TOKEN={GH}\n{}  -\nzone {}\n",
                        sha_lower(&three_lines(GH)),
                        zone_of(host)
                    )))),
                ),
                (
                    "a host that gives the token as its hash and zone",
                    base(Some(Ssh::Stdout(format!("{GH}  -\nzone {GH}\n")))),
                ),
                ("a timed out ssh", base(Some(Ssh::TimedOut))),
                ("an ssh that cannot start", base(Some(Ssh::CouldNotStart))),
                (
                    "an old token",
                    Params {
                        reply: Reply::Token(GH.to_string(), NOW - 400 * DAY),
                        ..base(None)
                    },
                ),
                (
                    "a forced push",
                    Params {
                        forced: true,
                        ..base(None)
                    },
                ),
                (
                    "a bad alias",
                    Params {
                        alias: "-oProxyCommand=x",
                        ..base(None)
                    },
                ),
            ]
        };
        let mut on_stdin = 0;
        for (name, p) in rows {
            let env = Env::new();
            let out = run(&env, &p);
            assert_eq!(
                leaks(&env, &out),
                0,
                "{host}, {name}: the number of places with the token"
            );
            for call in &out.ssh {
                on_stdin += count_in(&call.stdin, &[GH]);
            }
            // The same push again, which is not due unless the first was not confirmed: the stamp it
            // keeps and everything it prints hold no token either.
            let again = run(&env, &p);
            assert_eq!(
                leaks(&env, &again),
                0,
                "{host}, {name}, again: the number of places with the token"
            );
        }
        assert!(
            on_stdin > 0,
            "{host}: the planted token is on no ssh stdin, so the search above could not have found it"
        );
    }
}

/// Catches: a read failure's warning that carries the token or a path, and a stamp file for a push
/// whose token could not be read that holds the token.
#[test]
fn a_failure_warning_holds_no_token_and_no_path() {
    for host in HOSTS {
        let _on = OnHost(host);
        for failure in ALL_FAILURES {
            let env = Env::new();
            let out = run(&env, &params(host, Reply::Fail(failure.clone())));
            let text = out.printed.join("\n");
            let home = env.home().to_string_lossy().into_owned();
            let paths = [home.as_str(), "github.env", "hosts.yml", ".config", "/"];
            let hits = paths.iter().filter(|p| text.contains(**p)).count();
            assert_eq!(
                hits, 0,
                "{host}, {failure:?}: the number of paths in what is printed"
            );
            assert_eq!(leaks(&env, &out), 0, "{host}, {failure:?}");
        }
    }
}

/// Catches: a `Debug` of the token, or of the content that holds it, that prints the value.
#[test]
fn neither_the_token_nor_the_content_prints_its_value_in_debug() {
    struct Plain(Vec<u8>);
    impl agentspace_push::Unprotect for Plain {
        fn unprotect(&self, _blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
            Some(Zeroizing::new(self.0.clone()))
        }
    }
    let github = GithubToken::new(GH.to_string(), FRESH);
    let shown = format!("{github:?}");
    assert_eq!(count_in(shown.as_bytes(), &[GH, MARKER]), 0, "GithubToken");
    assert!(shown.contains("<redacted>"), "GithubToken shows <redacted>");
    let bot = read_token(&good_credential(), &Plain(utf16le(TOKEN))).expect("a Bot token");
    let content = content_with_github(Some(BASE), &bot, Some(&github)).expect("content");
    let shown = format!("{content:?}");
    assert_eq!(
        count_in(shown.as_bytes(), &[GH, MARKER, TOKEN]),
        0,
        "Content"
    );
    let wrapped = format!("{:?}", Some(github));
    assert_eq!(
        count_in(wrapped.as_bytes(), &[GH, MARKER]),
        0,
        "Some(GithubToken)"
    );
}
