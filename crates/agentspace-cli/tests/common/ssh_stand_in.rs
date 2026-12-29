//! The stand-in for ssh that every world and every run of the built program is given, so that no
//! test reaches the real ssh configuration (D172 K7; E1.08-T01-S02, #0469).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.
//!
//! - **Every in-process `World`, and every `Command` of the built program, MUST be given
//!   `AGENTSPACE_SSH_CMD`, naming a stand-in inside the test's own throwaway folder.** The default
//!   is a [`Tripwire`]: it records each start, exits non-zero, and fails the test that started it.
//! - **A world whose `var` returns nothing for every name MAY go without one**: no ssh is named,
//!   and with no `SystemRoot` there is no Windows OpenSSH to fall back to, so it can find none.
//! - **A test that means a command to reach its host MUST name a stand-in of its own**, through the
//!   lab's or the environment's one helper, `quiet_ssh`, or one of the others here.
//! - **A stand-in records its arguments, and which of a fixed list of variables are defined, and
//!   MUST NOT record a variable's value.** It writes a line to its stdout and one to its stderr,
//!   which a command MUST NOT show.
//!
//! The unit tests include this file too (`src/commands/tests.rs`), so it uses nothing but `std`.

#![allow(
    dead_code,
    reason = "Built into the unit tests and the tests of the program, and a test names only the stand-in it means"
)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The variable that names the ssh a command starts (docs/operator.md, The test seam).
pub const SSH_VAR: &str = "AGENTSPACE_SSH_CMD";

/// What a stand-in writes to its stdout and its stderr: a command MUST NOT show either.
pub const CHATTER: [&str; 2] = ["STAND-IN-STDOUT", "STAND-IN-STDERR"];

/// The Windows stand-in. Every argument is taken quoted as `%1`, never `%~1`, and never re-read by
/// `cmd.exe`, since it splits an unquoted argument at `=`. `%~dp0` is read before the first `shift`,
/// which moves `%0` as well. `hang` starts a second `cmd.exe`, so that a tree that is not ended
/// whole leaves one that can be seen: it writes `outlived.txt` when it ends by itself.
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
    type nul > \"%D%defined.txt\"\r\n\
    if defined AGENTSPACE_NESTED >>\"%D%defined.txt\" echo AGENTSPACE_NESTED\r\n\
    if defined AGENTSPACE_NO_PROOF >>\"%D%defined.txt\" echo AGENTSPACE_NO_PROOF\r\n\
    if defined AGENTSPACE_NO_START >>\"%D%defined.txt\" echo AGENTSPACE_NO_START\r\n\
    if defined STAND_IN_POSIX_FD_STATE >>\"%D%defined.txt\" echo STAND_IN_POSIX_FD_STATE\r\n\
    echo STAND-IN-STDOUT\r\n\
    echo STAND-IN-STDERR 1>&2\r\n\
    set \"VERB=exit\"\r\n\
    set \"NUMBER=97\"\r\n\
    if exist \"%D%mode.txt\" for /f \"usebackq tokens=1,2\" %%a in (\"%D%mode.txt\") do (\r\n\
    set \"VERB=%%a\"\r\n\
    set \"NUMBER=%%b\"\r\n\
    )\r\n\
    if \"%VERB%\"==\"hold\" goto hold\r\n\
    if \"%VERB%\"==\"hang\" goto hang\r\n\
    exit /b %NUMBER%\r\n\
    :hold\r\n\
    >\"%D%waiting.txt\" echo waiting\r\n\
    set N=0\r\n\
    :holding\r\n\
    if exist \"%D%go.txt\" exit /b 0\r\n\
    set /a N+=1\r\n\
    if %N% GEQ 30 exit /b 98\r\n\
    ping -n 2 127.0.0.1 >nul\r\n\
    goto holding\r\n\
    :hang\r\n\
    cmd /d /c \"\"%D%child.cmd\"\"\r\n\
    exit /b 0\r\n";

/// The process the Windows stand-in's `hang` starts: it runs for about 12 seconds.
#[cfg(windows)]
const CHILD_SCRIPT: &str = "@echo off\r\n\
    >\"%~dp0child-started.txt\" echo started\r\n\
    ping -n 13 127.0.0.1 >nul\r\n\
    >\"%~dp0outlived.txt\" echo outlived\r\n";

/// A stand-in for ssh in a folder of its own, where it records what it was given.
pub struct SshStandIn {
    dir: PathBuf,
}

impl SshStandIn {
    /// A stand-in in `dir`, which is made here, that does as `mode` says: its first word and its
    /// number, as the scripts read them. With no mode it exits 97.
    ///
    /// On Unix the program is a link to the committed script, so no test ever holds the file it
    /// starts open for writing: a fork on another thread would keep that write descriptor, and the
    /// system would refuse the start with ETXTBSY (as agentspace-sync's tests found, #0378).
    fn make(dir: &Path, mode: Option<&str>) -> SshStandIn {
        std::fs::create_dir_all(dir).expect("The stand-in's folder can be made");
        if let Some(mode) = mode {
            std::fs::write(dir.join("mode.txt"), format!("{mode}\n"))
                .expect("The stand-in's mode can be written");
        }
        let made = SshStandIn {
            dir: dir.to_path_buf(),
        };
        made.write_program();
        made
    }

    #[cfg(unix)]
    fn write_program(&self) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("common")
            .join("ssh-stand-in.sh");
        std::os::unix::fs::symlink(script, self.path()).expect("The stand-in can be linked");
    }

    #[cfg(windows)]
    fn write_program(&self) {
        std::fs::write(self.path(), SCRIPT).expect("The stand-in can be written");
        std::fs::write(self.dir.join("child.cmd"), CHILD_SCRIPT)
            .expect("The stand-in's child can be written");
    }

    /// A stand-in that records its start and exits with `code`.
    pub fn exiting(dir: &Path, code: i32) -> SshStandIn {
        SshStandIn::make(dir, Some(&format!("exit {code}")))
    }

    /// A stand-in that says it is waiting, and exits 0 once [`SshStandIn::let_go`] is called. It
    /// gives up by itself, with exit 98, after about 30 seconds.
    pub fn holding(dir: &Path) -> SshStandIn {
        SshStandIn::make(dir, Some("hold 0"))
    }

    /// A stand-in that does not end for a good while (20 seconds on Unix, about 12 on Windows), and
    /// then exits 0, so that a command with no bound is seen and still ends.
    pub fn hanging(dir: &Path) -> SshStandIn {
        SshStandIn::make(dir, Some("hang 0"))
    }

    /// The program itself.
    pub fn path(&self) -> PathBuf {
        self.dir.join(if cfg!(windows) { "ssh.cmd" } else { "ssh" })
    }

    /// The value of [`SSH_VAR`] that names it.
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

    /// The arguments its last start got. On Windows `Command` quotes an argument that holds a
    /// character such as `=`, and the script records it as it stands, so one enclosing pair is
    /// taken off here.
    pub fn args(&self) -> Vec<String> {
        self.lines("args.txt")
            .into_iter()
            .map(|line| {
                if cfg!(windows) {
                    line.strip_prefix('"')
                        .and_then(|l| l.strip_suffix('"'))
                        .unwrap_or(&line)
                        .to_owned()
                } else {
                    line
                }
            })
            .collect()
    }

    /// The names, among the few the scripts look for, of the variables its last start had defined.
    pub fn defined(&self) -> Vec<String> {
        self.lines("defined.txt")
    }

    /// Waits until a stand-in that holds says it is waiting, or `limit` has passed. Whether it is.
    pub fn wait_until_waiting(&self, limit: Duration) -> bool {
        self.wait_for("waiting.txt", limit)
    }

    /// Waits until the file `name` is beside the stand-in, or `limit` has passed. Whether it is.
    pub fn wait_for(&self, name: &str, limit: Duration) -> bool {
        let began = Instant::now();
        while !self.dir.join(name).exists() {
            if began.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// Lets a stand-in that holds go on.
    pub fn let_go(&self) {
        std::fs::write(self.dir.join("go.txt"), "go\n").expect("The stand-in can be let go");
    }

    /// Whether the file `name` is beside the stand-in.
    pub fn has(&self, name: &str) -> bool {
        self.dir.join(name).exists()
    }

    /// The process ID a hanging stand-in recorded, on Unix.
    pub fn pid(&self) -> Option<u32> {
        self.lines("pid.txt").first()?.parse().ok()
    }
}

/// The stand-in a test that names none has: no command of that test MAY start it.
///
/// **It fails the test when it was started**, as it drops, unless the test is failing already. Its
/// owner MUST drop it, or call [`Tripwire::check`], before the folder it is in is removed.
pub struct Tripwire(SshStandIn);

impl Tripwire {
    /// A tripwire in `dir`, which is made here.
    pub fn new(dir: &Path) -> Tripwire {
        Tripwire(SshStandIn::make(dir, None))
    }

    /// The tripwire that [`Tripwire::new`] made in `dir`, read again: for a run whose command
    /// carries no more than its folder.
    pub fn made_in(dir: &Path) -> Tripwire {
        Tripwire(SshStandIn {
            dir: dir.to_path_buf(),
        })
    }

    /// The value of [`SSH_VAR`] that names it.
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
            "A command started ssh {starts} time(s), in a test that named no stand-in for it"
        );
    }
}

impl Drop for Tripwire {
    fn drop(&mut self) {
        self.check();
    }
}
