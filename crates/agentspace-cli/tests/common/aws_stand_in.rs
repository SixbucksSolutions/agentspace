//! The stand-in for the AWS CLI that every world and every run of the built program is given, so that
//! no test's sign-in check ever reaches AWS (lease-api.md, Environment, `AGENTSPACE_AWS_CMD`; D187,
//! D188; E1.12-T01-S01, #0502).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.
//!
//! - **Every `Command` of the built program, and every world that has the build's own drivers, MUST be
//!   given `AGENTSPACE_AWS_CMD`, naming a stand-in inside the test's own throwaway folder.** With none
//!   named, the check looks for the AWS CLI at its fixed path, where the laptop has the real one.
//! - **A command line that makes no check MUST be given an [`AwsTripwire`]**: it records each start,
//!   exits non-zero, and fails the test that started it. One that makes the check is given a stand-in
//!   whose sign-in works, unless the test names its own. [`AwsForRuns`] picks by the line.
//! - **A stand-in records its starts and its arguments, and MUST NOT record a variable.** It writes a
//!   document that names the account [`ACCOUNT`] to its stdout, as the real call does: no output, error
//!   or file of a command MAY hold it.
//!
//! The unit tests include this file too (`src/commands/tests.rs`), and so do the EC2 driver's
//! (`agentspace-driver-ec2/tests/sign_in.rs`), so it uses nothing but `std`.

#![allow(
    dead_code,
    reason = "Built into the unit tests, the tests of the program and the driver's, none of which needs all of it"
)]

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The variable that names the AWS CLI a command starts (docs/operator.md, The test seam).
pub const AWS_VAR: &str = "AGENTSPACE_AWS_CMD";

/// The made-up account every stand-in's stdout names.
pub const ACCOUNT: &str = "111122223333";

/// What the real AWS CLI writes for a sign-in that has expired.
pub const EXPIRED: &str = "\nYour session has expired. Please reauthenticate using 'aws login'.\n";

/// The arguments of the one call a check makes, with no regions file (docs/driver.md, check_sign_in).
pub const ARGUMENTS: [&str; 6] = [
    "sts",
    "get-caller-identity",
    "--region",
    "us-east-2",
    "--output",
    "json",
];

/// The Windows stand-in, in the form of the ssh one (`ssh_stand_in.rs`). `hang` and `linger` start a
/// second `cmd.exe`: `hang` waits for it, and `linger` leaves it behind, holding the stand-in's
/// stderr open.
#[cfg(windows)]
const SCRIPT: &str = "@echo off\r\n\
    setlocal DisableDelayedExpansion\r\n\
    set \"D=%~dp0\"\r\n\
    >>\"%D%starts.txt\" echo started\r\n\
    type nul > \"%D%args.txt\"\r\n\
    :argument\r\n\
    if \"%~1\"==\"\" goto recorded\r\n\
    >>\"%D%args.txt\" echo(%1\r\n\
    shift\r\n\
    goto argument\r\n\
    :recorded\r\n\
    if exist \"%D%inventory.json\" (type \"%D%inventory.json\" & exit /b 0)\r\n\
    echo {\"UserId\":\"AIDAEXAMPLE\",\"Account\":\"111122223333\"}\r\n\
    if exist \"%D%say.txt\" type \"%D%say.txt\" 1>&2\r\n\
    set \"VERB=exit\"\r\n\
    set \"NUMBER=97\"\r\n\
    if exist \"%D%mode.txt\" for /f \"usebackq tokens=1,2\" %%a in (\"%D%mode.txt\") do (\r\n\
    set \"VERB=%%a\"\r\n\
    set \"NUMBER=%%b\"\r\n\
    )\r\n\
    if \"%VERB%\"==\"hang\" goto hang\r\n\
    if \"%VERB%\"==\"linger\" goto linger\r\n\
    exit /b %NUMBER%\r\n\
    :hang\r\n\
    cmd /d /c \"\"%D%child.cmd\"\"\r\n\
    exit /b 0\r\n\
    :linger\r\n\
    start \"\" /b cmd /d /c \"\"%D%child.cmd\"\"\r\n\
    exit /b %NUMBER%\r\n";

/// The process the Windows stand-in leaves or waits for: it runs for about 12 seconds.
#[cfg(windows)]
const CHILD_SCRIPT: &str = "@echo off\r\n\
    >\"%~dp0child-started.txt\" echo started\r\n\
    ping -n 13 127.0.0.1 >nul\r\n\
    >\"%~dp0outlived.txt\" echo outlived\r\n";

/// A stand-in for the AWS CLI in a folder of its own, where it records what it was given.
pub struct AwsStandIn {
    dir: PathBuf,
}

impl AwsStandIn {
    /// A stand-in in `dir`, which is made here, that writes `say` to its stderr and does as `mode`
    /// says: its first word and its number, as the scripts read them. With no mode it exits 97.
    ///
    /// On Unix the program is a link to the committed script, for the reason `SshStandIn::make` gives.
    /// The script is named from this crate's folder or a sibling crate's.
    fn make(dir: &Path, mode: Option<&str>, say: &str) -> AwsStandIn {
        std::fs::create_dir_all(dir).expect("The stand-in's folder can be made");
        if let Some(mode) = mode {
            std::fs::write(dir.join("mode.txt"), format!("{mode}\n"))
                .expect("The stand-in's mode can be written");
        }
        if !say.is_empty() {
            std::fs::write(dir.join("say.txt"), say).expect("The stand-in's text can be written");
        }
        let made = AwsStandIn::made_in(dir);
        made.write_program();
        made
    }

    /// The stand-in made in `dir` before, read again.
    pub fn made_in(dir: &Path) -> AwsStandIn {
        AwsStandIn {
            dir: dir.to_path_buf(),
        }
    }

    #[cfg(unix)]
    fn write_program(&self) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("agentspace-cli")
            .join("tests")
            .join("common")
            .join("aws-stand-in.sh");
        std::os::unix::fs::symlink(script, self.path()).expect("The stand-in can be linked");
    }

    #[cfg(windows)]
    fn write_program(&self) {
        std::fs::write(self.path(), SCRIPT).expect("The stand-in can be written");
        std::fs::write(self.dir.join("child.cmd"), CHILD_SCRIPT)
            .expect("The stand-in's child can be written");
    }

    /// A stand-in whose sign-in works: it exits 0.
    pub fn works(dir: &Path) -> AwsStandIn {
        AwsStandIn::make(dir, Some("exit 0"), "")
    }

    /// A stand-in whose sign-in has expired, in the real AWS CLI's words, with its exit code 255.
    pub fn expired(dir: &Path) -> AwsStandIn {
        AwsStandIn::failing(dir, 255, EXPIRED)
    }

    /// A stand-in that writes `say` to its stderr and exits with `code`.
    pub fn failing(dir: &Path, code: i32, say: &str) -> AwsStandIn {
        AwsStandIn::make(dir, Some(&format!("exit {code}")), say)
    }

    /// A stand-in that writes `say` to its stderr, and then does not end for a good while (30 seconds
    /// on Unix, about 12 on Windows).
    pub fn hanging(dir: &Path, say: &str) -> AwsStandIn {
        AwsStandIn::make(dir, Some("hang 0"), say)
    }

    /// A stand-in that writes `say` to its stderr and exits with `code`, and leaves a process behind
    /// that holds that stderr open (8 seconds on Unix, about 12 on Windows).
    pub fn lingering(dir: &Path, code: i32, say: &str) -> AwsStandIn {
        AwsStandIn::make(dir, Some(&format!("linger {code}")), say)
    }

    /// The program itself.
    pub fn path(&self) -> PathBuf {
        self.dir.join(if cfg!(windows) { "aws.cmd" } else { "aws" })
    }

    /// The value of [`AWS_VAR`] that names it.
    pub fn value(&self) -> OsString {
        self.path().into_os_string()
    }

    fn lines(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.dir.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// How many times it was started.
    pub fn starts(&self) -> usize {
        self.lines("starts.txt").len()
    }

    /// The arguments its last start got. The Windows stand-in records an argument as `cmd.exe` got it,
    /// in quotes when it holds a space, `=` or `,`, so one pair is taken off there.
    pub fn args(&self) -> Vec<String> {
        let mut args = self.lines("args.txt");
        if cfg!(windows) {
            for arg in &mut args {
                if let Some(bare) = arg.strip_prefix('"').and_then(|a| a.strip_suffix('"')) {
                    *arg = bare.to_owned();
                }
            }
        }
        args
    }

    /// The process ID on Unix of one that hangs, or of the process that one that lingers left.
    pub fn pid(&self) -> Option<u32> {
        self.lines("pid.txt").first()?.parse().ok()
    }

    /// Whether the file `name` is beside the stand-in.
    pub fn has(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }

    /// Waits until the file `name` is beside the stand-in, or `limit` has passed. Whether it is.
    pub fn wait_for(&self, name: &str, limit: Duration) -> bool {
        let began = Instant::now();
        while !self.has(name) {
            if began.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }
}

/// The stand-in of a test that expects no check: no command of that test MAY start it.
///
/// **It fails the test when it was started**, as it drops, unless the test is failing already. Its
/// owner MUST drop it, or call [`AwsTripwire::check`], before the folder it is in is removed.
pub struct AwsTripwire(AwsStandIn);

impl AwsTripwire {
    /// A tripwire in `dir`, which is made here.
    pub fn new(dir: &Path) -> AwsTripwire {
        AwsTripwire(AwsStandIn::make(dir, None, ""))
    }

    /// The value of [`AWS_VAR`] that names it.
    pub fn value(&self) -> OsString {
        self.0.value()
    }

    /// How many times it was started.
    pub fn starts(&self) -> usize {
        self.0.starts()
    }

    /// Fails the test when the tripwire was started.
    pub fn check(&self) {
        if std::thread::panicking() {
            return;
        }
        let starts = self.starts();
        assert!(
            starts == 0,
            "A command started the AWS CLI {starts} time(s), in a test that expects no sign-in check"
        );
    }
}

impl Drop for AwsTripwire {
    fn drop(&mut self) {
        self.check();
    }
}

/// Whether a command line is one that checks the sign-in once its values are accepted (lease-api.md,
/// The sign-in check, "Which commands"): `create`, `renew` and `touch`, and `get --wait`, and none
/// that asks for help.
pub fn makes_a_check<S: AsRef<OsStr>>(line: &[S]) -> bool {
    let words: Vec<String> = line
        .iter()
        .map(|a| a.as_ref().to_string_lossy().to_lowercase())
        .collect();
    if words.iter().any(|w| w == "-h" || w == "--help") {
        return false;
    }
    // `project create` makes none (D191 P1).
    if words.first().is_some_and(|w| w == "project") {
        return false;
    }
    match words.get(1).map(String::as_str) {
        Some("create" | "renew" | "touch") => true,
        Some("get") => words.iter().any(|w| w == "--wait"),
        _ => false,
    }
}

/// The two stand-ins of a throwaway home whose runs are of every kind: a tripwire for the lines that
/// make no check, and one whose sign-in works for those that do.
pub struct AwsForRuns {
    tripwire: AwsTripwire,
    works: AwsStandIn,
}

impl AwsForRuns {
    /// Both, in folders of their own in `dir`, which is made here.
    pub fn new(dir: &Path) -> AwsForRuns {
        AwsForRuns {
            tripwire: AwsTripwire::new(&dir.join("tripwire")),
            works: AwsStandIn::works(&dir.join("works")),
        }
    }

    /// The two that [`AwsForRuns::new`] made in `dir`, read again: for a run whose command carries no
    /// more than its folder.
    pub fn made_in(dir: &Path) -> AwsForRuns {
        AwsForRuns {
            tripwire: AwsTripwire(AwsStandIn::made_in(&dir.join("tripwire"))),
            works: AwsStandIn::made_in(&dir.join("works")),
        }
    }

    /// The value of [`AWS_VAR`] for a run of `line`.
    pub fn value_for<S: AsRef<OsStr>>(&self, line: &[S]) -> OsString {
        if makes_a_check(line) {
            self.works.value()
        } else {
            self.tripwire.value()
        }
    }

    /// How many checks its runs made.
    pub fn checks(&self) -> usize {
        self.works.starts()
    }

    /// Fails the test when a run that MUST make no check made one: one whose line makes none, and one
    /// that ended with exit 2, a usage error or a value that was refused.
    pub fn check(&self, exit: Option<i32>) {
        self.tripwire.check();
        if exit == Some(2) && !std::thread::panicking() {
            assert_eq!(
                self.checks(),
                0,
                "A command line refused for its usage or a value made a sign-in check"
            );
        }
    }
}
