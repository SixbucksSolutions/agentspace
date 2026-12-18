//! The Linux push script as a host runs it, with the project's GitHub token (E1.10-T01-S05, #0491;
//! D181 G1, G5; D182 L3; the design's P7 to P11): the third line, `github.env`, the hash it prints,
//! every refusal, and what is left behind. Written from the design's pins, never from the script's
//! text.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The script is `for_platform("linux/arm64").push_script("")` run through `bash -c`, with the
//! content on its stdin, a `HOME` in a throwaway folder under the test's own temp folder, and an
//! environment built from nothing: `PATH=/usr/bin:/bin`, `HOME` and `LANG=C`. The throwaway folder
//! is removed when its case ends. No test touches the real home, and every token is a made-up one.
//! A failing assertion names a case and a count, never a token's value.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use agentspace_platforms::for_platform;

/// The planted tokens. None is a real token.
const URL_LINE: &str = "LOCALSWIM_URL=http://127.0.0.1:8811";
const BOT: &str = "botdummy_TESTMARKERb07e3f1a9c_Pq4RsTuVwXy";
const BOT_LINE: &str = "LOCALSWIM_TOKEN=botdummy_TESTMARKERb07e3f1a9c_Pq4RsTuVwXy";
const GH_MARKER: &str = "TESTMARKER4c1e9a7b2d";
const GH: &str = "github_pat_TESTMARKER4c1e9a7b2d_Qw8ZxLm3NvB5tRy6";
const GH_LINE: &str = "GITHUB_TOKEN=github_pat_TESTMARKER4c1e9a7b2d_Qw8ZxLm3NvB5tRy6";

/// What a host holds before a push in the cases that start from one.
const OLD_BOT: &[u8] = b"LOCALSWIM_URL=http://127.0.0.1:1\nLOCALSWIM_TOKEN=old_bot_value\n";
const OLD_GH: &[u8] = b"GITHUB_TOKEN=old_github_value\n";

const BOT_ENV: &str = ".config/localswim/bot.env";
const GH_ENV: &str = ".config/agentspace/github.env";
const BOT_DIR: &str = ".config/localswim";
const GH_DIR: &str = ".config/agentspace";

// ---------------------------------------------------------------------------------------------
// The throwaway home and the run.
// ---------------------------------------------------------------------------------------------

struct Sandbox {
    root: PathBuf,
    /// The home's folder name under `root`.
    home_name: &'static str,
}

/// Puts every folder and file under `dir` back to a mode that can be removed.
fn make_removable(dir: &Path) {
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                make_removable(&p);
            }
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        make_removable(&self.root);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Ran {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Sandbox {
    fn new() -> Sandbox {
        Sandbox::with_home("home")
    }

    /// A sandbox whose home is the folder `home_name` under its root.
    fn with_home(home_name: &'static str) -> Sandbox {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "push-script-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(home_name)).unwrap();
        std::fs::create_dir_all(root.join("work")).unwrap();
        Sandbox { root, home_name }
    }

    fn home(&self) -> PathBuf {
        self.root.join(self.home_name)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.home().join(rel)
    }

    /// A file at `rel` under the home, its folders made as `create_dir_all` makes them.
    fn put(&self, rel: &str, bytes: &[u8], mode: u32) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mkdir(&self, rel: &str, mode: u32) {
        let p = self.path(rel);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn read(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(rel)).ok()
    }

    fn mode(&self, rel: &str) -> Option<u32> {
        std::fs::metadata(self.path(rel))
            .ok()
            .map(|m| m.permissions().mode() & 0o7777)
    }

    /// The names in a folder, sorted, or none when it is not there.
    fn list(&self, rel: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.path(rel))
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Runs the Linux push script, with an empty zone, on `content`.
    fn run(&self, content: &[u8]) -> Ran {
        let platform = for_platform("linux/arm64").expect("linux/arm64");
        let script = platform.push_script("").expect("the Linux row's script");
        let mut child = Command::new("/bin/bash")
            .arg("-c")
            .arg(script)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.home())
            .env("LANG", "C")
            .current_dir(self.root.join("work"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("bash starts");
        {
            let mut stdin = child.stdin.take().unwrap();
            // The script may stop reading before the end, so a write that fails is not an error.
            let _ = stdin.write_all(content);
        }
        let out = child.wait_with_output().expect("bash ends");
        Ran {
            code: out.status.code(),
            stdout: out.stdout,
            stderr: out.stderr,
        }
    }
}

/// SHA-256 of `bytes` as 64 lowercase hex digits, from `sha256sum`, which is no part of the script
/// under test.
fn sha256(bytes: &[u8]) -> String {
    let mut child = Command::new("/usr/bin/sha256sum")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("sha256sum starts");
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()[..64].to_string()
}

fn lines(parts: &[&str]) -> Vec<u8> {
    let mut v = Vec::new();
    for p in parts {
        v.extend_from_slice(p.as_bytes());
        v.push(b'\n');
    }
    v
}

fn hash_line(content: &[u8]) -> Vec<u8> {
    format!("{}  -\n", sha256(content)).into_bytes()
}

/// How many of the planted values are in `bytes`.
fn planted_in(bytes: &[u8]) -> usize {
    [GH, GH_MARKER, BOT]
        .iter()
        .filter(|n| bytes.windows(n.len()).any(|w| w == n.as_bytes()))
        .count()
}

/// Whether any line of stdout looks like the script's hash line.
fn has_hash_line(stdout: &[u8]) -> bool {
    String::from_utf8_lossy(stdout)
        .lines()
        .any(|l| l.len() >= 64 && l.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit))
}

/// What no run may do whatever it ends in: print any part of the content, or leave a temporary file.
fn assert_clean(case: &str, sb: &Sandbox, ran: &Ran) {
    assert_eq!(
        planted_in(&ran.stdout) + planted_in(&ran.stderr),
        0,
        "{case}: the number of planted values on stdout and stderr"
    );
    for dir in [BOT_DIR, GH_DIR] {
        let extra: Vec<String> = sb
            .list(dir)
            .into_iter()
            .filter(|n| n != "bot.env" && n != "github.env")
            .collect();
        assert_eq!(extra.len(), 0, "{case}: the number of other files in {dir}");
    }
    assert!(
        sb.list("").len() <= 1,
        "{case}: the home holds only .config"
    );
}

// ---------------------------------------------------------------------------------------------
// Three lines (P7, P8, P10).
// ---------------------------------------------------------------------------------------------

/// Catches: line 3 written to bot.env (the credential file that localswim's wrapper sources), either
/// file written in a mode wider than 0600, the new folder wider than 0700, and a hash that is not
/// the content's.
#[test]
fn three_lines_put_two_in_bot_env_and_the_third_in_github_env() {
    let sb = Sandbox::new();
    let content = lines(&[URL_LINE, BOT_LINE, GH_LINE]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert_eq!(sb.mode(BOT_ENV), Some(0o600), "bot.env's mode");
    assert_eq!(sb.mode(GH_ENV), Some(0o600), "github.env's mode");
    assert_eq!(sb.mode(GH_DIR), Some(0o700), "the folder the script made");
    assert!(
        ran.stdout == hash_line(&content),
        "stdout is the content's hash line alone"
    );
    assert_eq!(ran.stderr.len(), 0, "the number of bytes on stderr");
    assert_clean("three lines", &sb, &ran);
}

/// Catches: a hash taken of bot.env alone (P10), which the laptop would then reject as not confirmed.
#[test]
fn the_hash_is_of_bot_env_then_github_env() {
    let sb = Sandbox::new();
    let content = lines(&[URL_LINE, BOT_LINE, GH_LINE]);
    let ran = sb.run(&content);
    let mut both = sb.read(BOT_ENV).unwrap();
    both.extend(sb.read(GH_ENV).unwrap());
    assert!(
        ran.stdout == hash_line(&both),
        "the files' bytes, bot.env first"
    );
    assert!(
        ran.stdout != hash_line(&sb.read(BOT_ENV).unwrap()),
        "bot.env alone is not what is hashed"
    );
}

/// Catches: an existing agentspace folder made 0700 (it is used as it is), or a github.env written
/// with the folder's wider mode.
#[test]
fn an_existing_agentspace_folder_keeps_its_own_mode() {
    let sb = Sandbox::new();
    sb.mkdir(GH_DIR, 0o755);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE, GH_LINE]));
    assert_eq!(ran.code, Some(0));
    assert_eq!(sb.mode(GH_DIR), Some(0o755), "the folder's mode");
    assert_eq!(sb.mode(GH_ENV), Some(0o600), "github.env's mode");
}

/// Catches: a github.env that keeps its old mode or its old bytes (the new file is renamed over it
/// and is 0600 from the moment it exists), and an old bot.env that keeps a wider mode.
#[test]
fn a_new_token_replaces_the_old_files_whole_in_mode_0600() {
    let sb = Sandbox::new();
    sb.put(GH_ENV, OLD_GH, 0o644);
    sb.put(BOT_ENV, OLD_BOT, 0o644);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE, GH_LINE]));
    assert_eq!(ran.code, Some(0));
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert_eq!(sb.mode(GH_ENV), Some(0o600), "github.env's mode");
    assert_eq!(sb.mode(BOT_ENV), Some(0o600), "bot.env's mode");
    assert_clean("replace", &sb, &ran);
}

/// Catches: the two LOCALSWIM lines accepted only in today's order, and a third line accepted by
/// its prefix alone (P7 checks each prefix is present among lines 1 and 2, not their order).
#[test]
fn the_first_two_lines_may_come_in_either_order() {
    let sb = Sandbox::new();
    let content = lines(&[BOT_LINE, URL_LINE, GH_LINE]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0));
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[BOT_LINE, URL_LINE])),
        "bot.env"
    );
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert!(ran.stdout == hash_line(&content), "stdout's hash line");
}

/// Catches: the token's bytes passed through a shell or an evaluator on the host (P11: it is data
/// only), a value cut at an `=`, and a quote or a backslash changed.
#[test]
fn a_token_with_shell_syntax_is_written_verbatim_and_never_run() {
    let sb = Sandbox::new();
    let hostile = "GITHUB_TOKEN=a=b $(touch INJECTED1) `touch INJECTED2`;'\"\\ *";
    let content = lines(&[URL_LINE, BOT_LINE, hostile]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(sb.read(GH_ENV) == Some(lines(&[hostile])), "github.env");
    assert!(ran.stdout == hash_line(&content), "stdout's hash line");
    let made: Vec<String> = [sb.list(""), sb.list(BOT_DIR), sb.list(GH_DIR)]
        .concat()
        .into_iter()
        .chain(
            std::fs::read_dir(sb.root.join("work"))
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned()),
        )
        .filter(|n| n.starts_with("INJECTED"))
        .collect();
    assert_eq!(made.len(), 0, "the number of files a token's text made");
}

// ---------------------------------------------------------------------------------------------
// Two lines (P9).
// ---------------------------------------------------------------------------------------------

/// Catches: a two-line push that leaves a stale github.env (fail closed), a hash of anything but the
/// two lines, and bot.env not written.
#[test]
fn two_lines_remove_github_env_and_hash_the_two_lines() {
    let sb = Sandbox::new();
    sb.put(GH_ENV, OLD_GH, 0o600);
    let content = lines(&[URL_LINE, BOT_LINE]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(sb.read(GH_ENV).is_none(), "github.env is removed");
    assert!(sb.read(BOT_ENV) == Some(content.clone()), "bot.env");
    assert_eq!(sb.mode(BOT_ENV), Some(0o600), "bot.env's mode");
    assert!(ran.stdout == hash_line(&content), "stdout's hash line");
    assert_clean("two lines", &sb, &ran);
}

/// Catches: a two-line push that fails when there is nothing to remove, or that makes a github.env.
#[test]
fn two_lines_with_no_github_env_to_remove_still_succeed() {
    let sb = Sandbox::new();
    let content = lines(&[URL_LINE, BOT_LINE]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(sb.read(GH_ENV).is_none(), "github.env");
    assert!(ran.stdout == hash_line(&content), "stdout's hash line");
    assert_clean("two lines, no github.env", &sb, &ran);
}

/// Catches: the removal of github.env deleting its folder, or any file beside it.
#[test]
fn two_lines_leave_the_agentspace_folder_and_its_other_files() {
    let sb = Sandbox::new();
    sb.put(GH_ENV, OLD_GH, 0o600);
    sb.put(".config/agentspace/other", b"keep\n", 0o600);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE]));
    assert_eq!(ran.code, Some(0));
    assert_eq!(sb.list(GH_DIR), vec!["other".to_string()]);
}

/// Catches: a failure to remove github.env that is ignored (P9: exit 1, no hash line, bot.env as it
/// was). A folder is where the file belongs, which `rm -f` cannot remove.
#[test]
fn a_github_env_that_cannot_be_removed_fails_with_bot_env_unchanged() {
    let sb = Sandbox::new();
    sb.put(BOT_ENV, OLD_BOT, 0o600);
    sb.put(".config/agentspace/github.env/inside", b"x\n", 0o600);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE]));
    assert_ne!(ran.code, Some(0), "the exit code");
    assert!(!has_hash_line(&ran.stdout), "a hash line was printed");
    assert!(sb.read(BOT_ENV) == Some(OLD_BOT.to_vec()), "bot.env");
    assert_clean("github.env cannot be removed", &sb, &ran);
}

// ---------------------------------------------------------------------------------------------
// Refusals (P7): non-zero, no hash line, both files byte for byte as before, no temporary file.
// ---------------------------------------------------------------------------------------------

/// Runs `content` against a host that holds the old files, and asserts the refusal.
fn assert_refused(case: &str, content: &[u8]) {
    let sb = Sandbox::new();
    sb.put(BOT_ENV, OLD_BOT, 0o600);
    sb.put(GH_ENV, OLD_GH, 0o600);
    let ran = sb.run(content);
    assert_ne!(ran.code, Some(0), "{case}: the exit code");
    assert!(
        !has_hash_line(&ran.stdout),
        "{case}: a hash line was printed"
    );
    assert!(
        sb.read(BOT_ENV) == Some(OLD_BOT.to_vec()),
        "{case}: bot.env"
    );
    assert!(
        sb.read(GH_ENV) == Some(OLD_GH.to_vec()),
        "{case}: github.env"
    );
    assert_eq!(sb.mode(BOT_ENV), Some(0o600), "{case}: bot.env's mode");
    assert_eq!(sb.mode(GH_ENV), Some(0o600), "{case}: github.env's mode");
    assert_eq!(
        sb.list(BOT_DIR),
        vec!["bot.env".to_string()],
        "{case}: the localswim folder"
    );
    assert_eq!(
        sb.list(GH_DIR),
        vec!["github.env".to_string()],
        "{case}: the agentspace folder"
    );
    assert_clean(case, &sb, &ran);
}

/// Catches: a third line accepted whatever it is (a two-line script's `head -n 2` would drop it).
#[test]
fn a_third_line_that_is_not_github_token_is_refused() {
    for (name, third) in [
        ("another name", "OTHER_TOKEN=abc"),
        ("a prefix of the name", "GITHUB_TOKENS=abc"),
        ("a name in lower case", "github_token=abc"),
        ("no equals sign", "GITHUB_TOKEN"),
        ("a LOCALSWIM line", "LOCALSWIM_URL=http://127.0.0.1:8811"),
        ("a space before the name", " GITHUB_TOKEN=abc"),
    ] {
        assert_refused(name, &lines(&[URL_LINE, BOT_LINE, third]));
    }
}

/// Catches: an empty GITHUB_TOKEN= accepted (the pattern is `^GITHUB_TOKEN=.`), which would put an
/// empty github.env where the wrapper reads it as no token, and CR alone counted as a value.
#[test]
fn github_token_with_nothing_after_it_is_refused() {
    assert_refused("empty", &lines(&[URL_LINE, BOT_LINE, "GITHUB_TOKEN="]));
    assert_refused(
        "only a CR",
        format!("{URL_LINE}\n{BOT_LINE}\nGITHUB_TOKEN=\r\n").as_bytes(),
    );
}

/// Catches: the first two lines taken as any two lines, so that GITHUB_TOKEN could stand in for a
/// LOCALSWIM line, or sit in front of the pair.
#[test]
fn github_token_among_the_first_two_lines_is_refused() {
    assert_refused("first line", &lines(&[GH_LINE, URL_LINE, BOT_LINE]));
    assert_refused(
        "second line, replacing the Bot token",
        &lines(&[URL_LINE, GH_LINE, BOT_LINE]),
    );
    assert_refused(
        "second line, with a third GITHUB_TOKEN",
        &lines(&[URL_LINE, GH_LINE, GH_LINE]),
    );
    assert_refused(
        "the first line, with the token after the URL",
        &lines(&[GH_LINE, BOT_LINE, GH_LINE]),
    );
}

/// Catches: a host that reads or waits for a fourth line (P7: at most three lines are read, as the
/// two-line script before #0491 read at most two, and the host MUST NOT wait beyond them), and a
/// hash that would let the laptop confirm a four-line content. The laptop never sends four; were
/// it to, the first three are installed, and the hash printed is the three lines', which is not the
/// four's, so the laptop's check would not confirm the push.
#[test]
fn a_fourth_line_is_not_read() {
    let sb = Sandbox::new();
    let three = lines(&[URL_LINE, BOT_LINE, GH_LINE]);
    let four = lines(&[URL_LINE, BOT_LINE, GH_LINE, "EXTRA=1"]);
    let ran = sb.run(&four);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert!(ran.stdout == hash_line(&three), "the three lines' hash");
    assert!(ran.stdout != hash_line(&four), "the four lines' hash");
    assert_clean("four lines", &sb, &ran);
}

/// Catches: the behaviour change that reading three lines makes, unrecorded (operator.md, What the
/// host does, step 2): the two-line script before #0491 read two lines, so one blank line ahead of
/// the two left one and was refused; this one reads three, so the blank line is dropped, the two
/// lines are installed with their own hash, and any `github.env` is removed as for any two lines.
#[test]
fn one_blank_line_ahead_of_two_lines_is_accepted_now() {
    for (name, blank) in [("an LF", "\n"), ("a CR and an LF", "\r\n")] {
        let sb = Sandbox::new();
        sb.put(GH_ENV, OLD_GH, 0o600);
        let two = lines(&[URL_LINE, BOT_LINE]);
        let mut sent = blank.as_bytes().to_vec();
        sent.extend_from_slice(&two);
        let ran = sb.run(&sent);
        assert_eq!(ran.code, Some(0), "{name}: the exit code");
        assert!(sb.read(BOT_ENV) == Some(two.clone()), "{name}: bot.env");
        assert!(sb.read(GH_ENV).is_none(), "{name}: github.env is removed");
        assert!(ran.stdout == hash_line(&two), "{name}: the two lines' hash");
        assert_clean(name, &sb, &ran);
    }
}

/// Catches: the other behaviour change that reading three lines makes (operator.md, What the host
/// does, step 2): one blank line anywhere ahead of a three-line content's third line takes that
/// line's place among the three read, so the GITHUB_TOKEN line is never read. The push MUST fail
/// safe: the two lines are installed, the old `github.env` is removed, and the hash printed is the
/// two lines', never the three's, so the laptop, which expects the three's, records nothing.
#[test]
fn one_blank_line_ahead_of_three_lines_fails_safe() {
    let two = lines(&[URL_LINE, BOT_LINE]);
    let three = lines(&[URL_LINE, BOT_LINE, GH_LINE]);
    for (name, sent) in [
        (
            "an LF first",
            format!("\n{URL_LINE}\n{BOT_LINE}\n{GH_LINE}\n"),
        ),
        (
            "a CR and an LF first",
            format!("\r\n{URL_LINE}\n{BOT_LINE}\n{GH_LINE}\n"),
        ),
        (
            "an LF after line 1",
            format!("{URL_LINE}\n\n{BOT_LINE}\n{GH_LINE}\n"),
        ),
        (
            "an LF after line 2",
            format!("{URL_LINE}\n{BOT_LINE}\n\n{GH_LINE}\n"),
        ),
    ] {
        let sb = Sandbox::new();
        sb.put(BOT_ENV, OLD_BOT, 0o600);
        sb.put(GH_ENV, OLD_GH, 0o600);
        let ran = sb.run(sent.as_bytes());
        assert_eq!(ran.code, Some(0), "{name}: the exit code");
        assert!(sb.read(GH_ENV).is_none(), "{name}: github.env is removed");
        assert!(sb.read(BOT_ENV) == Some(two.clone()), "{name}: bot.env");
        assert_eq!(sb.mode(BOT_ENV), Some(0o600), "{name}: bot.env's mode");
        assert!(ran.stdout == hash_line(&two), "{name}: the two lines' hash");
        assert!(
            ran.stdout != hash_line(&three),
            "{name}: the hash the laptop expects for three lines"
        );
        assert_clean(name, &sb, &ran);
    }
}

/// Catches: a last line with no LF after it accepted (operator.md, What the host does, step 4: it
/// is not known to be whole), whether it is the third line, which the token push would install as a
/// cut token, or the second, which would leave one line.
#[test]
fn a_last_line_with_no_lf_is_refused() {
    let mut partial_third = lines(&[URL_LINE, BOT_LINE]);
    partial_third.extend_from_slice(GH_LINE.as_bytes());
    assert_refused("two whole lines and a partial third", &partial_third);
    let mut cut_third = lines(&[URL_LINE, BOT_LINE]);
    cut_third.extend_from_slice(&GH_LINE.as_bytes()[..GH_LINE.len() - 5]);
    assert_refused("two whole lines and a cut third", &cut_third);
    let mut partial_second = lines(&[URL_LINE]);
    partial_second.extend_from_slice(BOT_LINE.as_bytes());
    assert_refused("a partial second line", &partial_second);
}

/// Catches: the partial-line refusal catching the laptop's own content. The laptop's content ends
/// every line in LF, the last included (operator.md, What the laptop reads, "The content"), and
/// both its forms, two lines and three, install with their own hash.
#[test]
fn todays_laptop_content_every_line_lf_ended_installs() {
    for parts in [
        &[URL_LINE, BOT_LINE][..],
        &[URL_LINE, BOT_LINE, GH_LINE][..],
    ] {
        let case = format!("{} lines", parts.len());
        let sb = Sandbox::new();
        sb.put(BOT_ENV, OLD_BOT, 0o600);
        let content = lines(parts);
        let ran = sb.run(&content);
        assert_eq!(ran.code, Some(0), "{case}: the exit code");
        assert!(
            sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
            "{case}: bot.env"
        );
        let github = (parts.len() == 3).then(|| lines(&[GH_LINE]));
        assert!(sb.read(GH_ENV) == github, "{case}: github.env");
        assert!(
            ran.stdout == hash_line(&content),
            "{case}: the content's hash"
        );
        assert_clean(&case, &sb, &ran);
    }
}

/// Catches: one line accepted, or a lone GITHUB_TOKEN line taken for a credential.
#[test]
fn one_line_and_no_lines_are_refused() {
    assert_refused("one LOCALSWIM line", &lines(&[URL_LINE]));
    assert_refused("one GITHUB_TOKEN line", &lines(&[GH_LINE]));
    assert_refused("no lines", b"");
}

/// Catches: today's two-line checks lost: a missing prefix, or a prefix with nothing after it.
#[test]
fn a_pair_that_is_not_the_two_localswim_lines_is_refused_with_or_without_a_third() {
    assert_refused("no token line", &lines(&[URL_LINE, "OTHER=1", GH_LINE]));
    assert_refused("a URL twice", &lines(&[URL_LINE, URL_LINE, GH_LINE]));
    assert_refused(
        "an empty Bot token",
        &lines(&[URL_LINE, "LOCALSWIM_TOKEN=", GH_LINE]),
    );
    assert_refused(
        "an empty URL",
        &lines(&["LOCALSWIM_URL=", BOT_LINE, GH_LINE]),
    );
}

/// Catches: the GitHub file put in place before the content is checked, so that a content refused
/// afterwards leaves a new github.env beside an old bot.env. `assert_refused` compares github.env
/// as it was; this case starts with none, so a file made in front of the check shows as one.
#[test]
fn a_refusal_makes_no_github_env_on_a_host_with_none() {
    let sb = Sandbox::new();
    let ran = sb.run(&lines(&[URL_LINE, "OTHER=1", GH_LINE]));
    assert_ne!(ran.code, Some(0), "the exit code");
    assert!(sb.read(GH_ENV).is_none(), "github.env");
    assert!(sb.read(BOT_ENV).is_none(), "bot.env");
    assert!(!has_hash_line(&ran.stdout), "a hash line was printed");
    assert_clean("a refusal on a bare host", &sb, &ran);
}

// ---------------------------------------------------------------------------------------------
// A failure part way (P8, P11).
// ---------------------------------------------------------------------------------------------

/// Catches: bot.env written before the GitHub file is in place (P8: github.env first, so a failure
/// before bot.env's rename leaves bot.env as it was), a failure that still prints a hash, and a
/// temporary file left in the localswim folder. A file is where the agentspace folder belongs.
#[test]
fn a_github_folder_that_cannot_be_made_leaves_bot_env_as_it_was() {
    let sb = Sandbox::new();
    sb.put(BOT_ENV, OLD_BOT, 0o600);
    sb.put(GH_DIR, b"a file where the folder belongs\n", 0o600);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE, GH_LINE]));
    assert_ne!(ran.code, Some(0), "the exit code");
    assert!(!has_hash_line(&ran.stdout), "a hash line was printed");
    assert!(sb.read(BOT_ENV) == Some(OLD_BOT.to_vec()), "bot.env");
    assert_eq!(
        sb.list(BOT_DIR),
        vec!["bot.env".to_string()],
        "the localswim folder"
    );
    assert_eq!(
        planted_in(&ran.stdout) + planted_in(&ran.stderr),
        0,
        "planted values printed"
    );
}

/// Catches: the same as above for a folder that exists and cannot be written (a temporary file in it
/// fails), and a temporary file left in the localswim folder. Skipped as root, which can write it.
#[test]
fn an_unwritable_github_folder_leaves_bot_env_as_it_was() {
    if Command::new("/usr/bin/id")
        .arg("-u")
        .env_clear()
        .output()
        .map(|o| o.stdout == b"0\n")
        .unwrap_or(false)
    {
        return;
    }
    let sb = Sandbox::new();
    sb.put(BOT_ENV, OLD_BOT, 0o600);
    sb.put(GH_ENV, OLD_GH, 0o600);
    sb.mkdir(GH_DIR, 0o500);
    let ran = sb.run(&lines(&[URL_LINE, BOT_LINE, GH_LINE]));
    assert_ne!(ran.code, Some(0), "the exit code");
    assert!(!has_hash_line(&ran.stdout), "a hash line was printed");
    assert!(sb.read(BOT_ENV) == Some(OLD_BOT.to_vec()), "bot.env");
    assert!(sb.read(GH_ENV) == Some(OLD_GH.to_vec()), "github.env");
    assert_eq!(
        sb.list(BOT_DIR),
        vec!["bot.env".to_string()],
        "the localswim folder"
    );
    assert_eq!(
        sb.list(GH_DIR),
        vec!["github.env".to_string()],
        "the agentspace folder"
    );
    assert_eq!(
        planted_in(&ran.stdout) + planted_in(&ran.stderr),
        0,
        "planted values printed"
    );
}

// ---------------------------------------------------------------------------------------------
// Normalizing, as today (P7).
// ---------------------------------------------------------------------------------------------

/// Catches: CRs or a BOM reaching either file, or the hash taken of the bytes as sent rather than as
/// written (the laptop's expected hash is of the normalized content, operator.md, What the laptop
/// checks).
#[test]
fn crlf_and_a_leading_bom_are_normalized_on_three_lines() {
    let sb = Sandbox::new();
    let mut sent = vec![0xEF, 0xBB, 0xBF];
    sent.extend_from_slice(format!("{URL_LINE}\r\n{BOT_LINE}\r\n{GH_LINE}\r\n").as_bytes());
    let ran = sb.run(&sent);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert!(
        ran.stdout == hash_line(&lines(&[URL_LINE, BOT_LINE, GH_LINE])),
        "stdout's hash line"
    );
    assert_clean("crlf and bom", &sb, &ran);
}

/// Catches: today's normalizing broken for two lines.
#[test]
fn crlf_and_a_leading_bom_are_normalized_on_two_lines() {
    let sb = Sandbox::new();
    let mut sent = vec![0xEF, 0xBB, 0xBF];
    sent.extend_from_slice(format!("{URL_LINE}\r\n{BOT_LINE}\r\n").as_bytes());
    let ran = sb.run(&sent);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert!(
        ran.stdout == hash_line(&lines(&[URL_LINE, BOT_LINE])),
        "stdout's hash line"
    );
}

/// Catches: a BOM removed from any line but the first (it belongs to the first line only): a BOM at
/// the start of the third line is part of its text, so it is not `GITHUB_TOKEN=` and is refused.
#[test]
fn a_bom_on_the_third_line_is_not_removed_and_the_content_is_refused() {
    let mut sent = lines(&[URL_LINE, BOT_LINE]);
    sent.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    sent.extend_from_slice(format!("{GH_LINE}\n").as_bytes());
    assert_refused("a BOM before the third line", &sent);
}

// ---------------------------------------------------------------------------------------------
// A home whose path holds a space.
// ---------------------------------------------------------------------------------------------

/// Catches: a path the script expands unquoted and split at the space (the remote command's rules
/// allow no double quote to hold it), such as an absolute temporary file name: the run fails, or a
/// file is made beside the home in place of in it.
#[test]
fn a_home_whose_path_holds_a_space_installs_three_lines() {
    let sb = Sandbox::with_home("a home");
    sb.put(GH_ENV, OLD_GH, 0o644);
    let content = lines(&[URL_LINE, BOT_LINE, GH_LINE]);
    let ran = sb.run(&content);
    assert_eq!(ran.code, Some(0), "the exit code");
    assert!(
        sb.read(BOT_ENV) == Some(lines(&[URL_LINE, BOT_LINE])),
        "bot.env"
    );
    assert!(sb.read(GH_ENV) == Some(lines(&[GH_LINE])), "github.env");
    assert_eq!(sb.mode(BOT_ENV), Some(0o600), "bot.env's mode");
    assert_eq!(sb.mode(GH_ENV), Some(0o600), "github.env's mode");
    assert!(ran.stdout == hash_line(&content), "the content's hash line");
    assert_eq!(ran.stderr.len(), 0, "the number of bytes on stderr");
    assert_clean("a home with a space", &sb, &ran);
    let mut beside: Vec<String> = std::fs::read_dir(&sb.root)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    beside.sort();
    assert_eq!(
        beside,
        vec!["a home".to_string(), "work".to_string()],
        "the sandbox's own folders alone"
    );
    let in_work = std::fs::read_dir(sb.root.join("work")).unwrap().count();
    assert_eq!(in_work, 0, "the number of files made in the working folder");
}

// ---------------------------------------------------------------------------------------------
// The remote command's rules, and secrecy on every path (P11).
// ---------------------------------------------------------------------------------------------

/// Catches: a `%`, a double quote, a control character or a trailing backslash in the script, on
/// either Linux platform (operator.md, What the laptop sends), and the planted tokens in it.
#[test]
fn the_script_obeys_the_remote_commands_rules_on_both_linux_platforms() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let seam = for_platform(platform).unwrap();
        for zone in ["", "America/Los_Angeles"] {
            let command = seam
                .remote_command(&seam.push_script(zone).unwrap())
                .unwrap();
            let case = format!("{platform}, zone {zone:?}");
            assert!(!command.is_empty(), "{case}: empty");
            assert!(!command.contains('%'), "{case}: a percent sign");
            assert!(!command.contains('"'), "{case}: a double quote");
            assert!(!command.ends_with('\\'), "{case}: a trailing backslash");
            let controls = command.chars().filter(|c| c.is_control()).count();
            assert_eq!(controls, 0, "{case}: the number of control characters");
            assert_eq!(planted_in(command.as_bytes()), 0, "{case}: planted values");
        }
    }
}

/// Catches: the script writing a token to stdout or stderr on a path no other case runs: a content
/// that is mostly the token, and a content of nothing but it.
#[test]
fn no_content_makes_the_script_print_any_part_of_a_token() {
    for (name, content) in [
        ("a token alone", lines(&[GH_LINE])),
        ("a token first", lines(&[GH_LINE, GH_LINE, GH_LINE])),
        (
            "a token in the URL line",
            lines(&[&format!("LOCALSWIM_URL={GH}"), BOT_LINE, GH_LINE]),
        ),
        (
            "a token with no equals sign",
            lines(&[URL_LINE, BOT_LINE, GH]),
        ),
        (
            "a token and a fourth line",
            lines(&[URL_LINE, BOT_LINE, GH_LINE, GH_LINE]),
        ),
    ] {
        let sb = Sandbox::new();
        let ran = sb.run(&content);
        assert_eq!(
            planted_in(&ran.stdout) + planted_in(&ran.stderr),
            0,
            "{name}: planted values printed"
        );
    }
}
