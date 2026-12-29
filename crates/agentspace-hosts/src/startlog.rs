//! The log of what asked for each start, `%USERPROFILE%\.agentspace\start.log` (D171 G3, D172 K12).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! One line for each `ec2 start-instances`, written right before the call:
//!
//! `<time> host=<host name> start asked program=<program> alias=<host, lease or -> nested=<yes or
//! no> above=<image names>`
//!
//! **Each line is written by opening the file for append, writing the whole line in one write and
//! closing it**, sharing read, write and delete, as the guard's log is: UTF-8 without a byte order
//! mark, one LF, the file made at its first line, after its folder. An open or a write that fails is
//! tried up to 5 times, 50 ms apart, and a line that still cannot be written is dropped.
//!
//! **A dropped line MUST be silent and MUST NOT change the start**, so [`log_start`] returns nothing.
//! A line MUST NOT hold an alias, a lease ID, a path or a command line: the alias is written as its
//! kind, and the names above as image file names ([`crate::ancestors`]).

#![warn(unused_results)]

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use agentspace_state::{format_time, now};

use crate::paths::{agentspace_dir, start_log_path};

/// How many times an open or a write is tried.
const TRIES: u32 = 5;
/// The pause between two tries.
const RETRY_EVERY: Duration = Duration::from_millis(50);

/// The program that makes the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartProgram {
    /// `agentspace-operator`.
    Operator,
    /// `agentspace-ssh-proxy`, the ProxyCommand, which starts a host with the operator's own code.
    SshProxy,
}

impl StartProgram {
    fn field(self) -> &'static str {
        match self {
            StartProgram::Operator => "agentspace-operator",
            StartProgram::SshProxy => "agentspace-ssh-proxy",
        }
    }
}

/// The kind of alias a start came through. The alias itself is never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAlias {
    /// A host's own alias, `agentspace-host.<host name>`.
    Host,
    /// Any other alias the ProxyCommand was given, which is a lease's.
    Lease,
    /// None: the operator starts a host it was given by name.
    None,
}

impl StartAlias {
    fn field(self) -> &'static str {
        match self {
            StartAlias::Host => "host",
            StartAlias::Lease => "lease",
            StartAlias::None => "-",
        }
    }
}

/// One start, as its line says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartAsked {
    /// The host's name, [`crate::HostKey::host_name`], as the guard's log gives it.
    pub host: String,
    /// The program that makes the call.
    pub program: StartProgram,
    /// The kind of alias it came through.
    pub alias: StartAlias,
    /// Whether `AGENTSPACE_NESTED` was set and not empty as the program started.
    pub nested: bool,
}

/// Writes `start`'s line into `<home>\.agentspace\start.log`, its time and the names above this
/// process read now. A caller MUST call it right before the `ec2 start-instances` it is for, once
/// nothing can refuse that start any more. It says nothing of a line it had to drop.
pub fn log_start(home: &Path, start: &StartAsked) {
    let line = format_line(now(), start, &above());
    for attempt in 1..=TRIES {
        if open(home).is_ok_and(|mut file| file.write_all(line.as_bytes()).is_ok()) {
            return;
        }
        if attempt < TRIES {
            std::thread::sleep(RETRY_EVERY);
        }
    }
}

/// The names of the processes above this one. They are read on Windows alone.
fn above() -> String {
    #[cfg(windows)]
    let names = crate::process_table::names_above_this_process();
    #[cfg(not(windows))]
    let names = crate::ancestors::NO_NAMES.to_string();
    names
}

/// The line, its LF included.
fn format_line(time: i64, start: &StartAsked, above: &str) -> String {
    format!(
        "{} host={} start asked program={} alias={} nested={} above={above}\n",
        format_time(time),
        start.host,
        start.program.field(),
        start.alias.field(),
        if start.nested { "yes" } else { "no" },
    )
}

/// Opens the log for append, sharing read, write and delete, making it, and its folder before it,
/// when missing.
fn open(home: &Path) -> std::io::Result<File> {
    let path = start_log_path(home);
    let mut options = OpenOptions::new();
    // Each of these only gives the options back.
    let _ = options.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
        let _ = options.share_mode(1 | 2 | 4);
    }
    options.open(&path).or_else(|first| {
        // A missing folder is made, and the open tried once more; any other failure is the try's.
        let dir = agentspace_dir(home);
        if dir.exists() {
            return Err(first);
        }
        std::fs::create_dir_all(dir)?;
        options.open(&path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    fn home() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn asked(host: &str, program: StartProgram, alias: StartAlias, nested: bool) -> StartAsked {
        StartAsked {
            host: host.to_string(),
            program,
            alias,
            nested,
        }
    }

    fn an_up() -> StartAsked {
        asked("example", StartProgram::Operator, StartAlias::None, false)
    }

    #[test]
    fn a_line_holds_its_fields_in_order_and_ends_in_one_lf() {
        use StartAlias::{Host, Lease, None};
        use StartProgram::{Operator, SshProxy};
        const TIME: i64 = 1_795_075_954;
        for (start, above, line) in [
            (
                asked("example", Operator, None, false),
                "-",
                "2026-11-19T08:12:34Z host=example start asked program=agentspace-operator alias=- nested=no above=-\n",
            ),
            (
                asked("example", Operator, None, true),
                "agentspace.exe<pwsh.exe",
                "2026-11-19T08:12:34Z host=example start asked program=agentspace-operator alias=- nested=yes above=agentspace.exe<pwsh.exe\n",
            ),
            (
                asked("example.linux-amd64", SshProxy, Host, true),
                "ssh.exe<?",
                "2026-11-19T08:12:34Z host=example.linux-amd64 start asked program=agentspace-ssh-proxy alias=host nested=yes above=ssh.exe<?\n",
            ),
            (
                asked("example.windows-amd64", SshProxy, Lease, false),
                "My Tool.exe",
                "2026-11-19T08:12:34Z host=example.windows-amd64 start asked program=agentspace-ssh-proxy alias=lease nested=no above=My Tool.exe\n",
            ),
        ] {
            assert_eq!(format_line(TIME, &start, above), line);
        }
    }

    /// The file and its folder are made at the first line, the time is read for that line, and its
    /// bytes are the line alone, with no byte order mark.
    #[test]
    fn the_first_line_makes_the_file_and_its_folder() {
        let t = home();
        assert!(!agentspace_dir(t.path()).exists());
        let before = now();
        log_start(
            t.path(),
            &asked(
                "example.linux-amd64",
                StartProgram::SshProxy,
                StartAlias::Lease,
                false,
            ),
        );
        let after = now();
        let text = String::from_utf8(fs::read(start_log_path(t.path())).unwrap()).unwrap();
        let (time, rest) = text.split_once(' ').unwrap();
        assert!((before..=after).any(|at| format_time(at) == time), "{time}");
        const FIELDS: &str = "host=example.linux-amd64 start asked program=agentspace-ssh-proxy alias=lease nested=no above=";
        let above = rest.strip_prefix(FIELDS).expect("The line's own fields");
        assert!(above.len() > 1 && above.ends_with('\n') && !above.contains('\r'));
        assert_eq!(text.matches('\n').count(), 1);
        // On Windows what started the tests is running, so a name, or a `?`, is there.
        // (plant st14-above)
        assert_eq!(above == "-\n", cfg!(not(windows)));
    }

    #[test]
    fn a_line_is_appended_to_what_the_file_holds() {
        let t = home();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(start_log_path(t.path()), "An earlier line\n").unwrap();
        log_start(t.path(), &an_up());
        log_start(t.path(), &an_up());
        let text = fs::read_to_string(start_log_path(t.path())).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "An earlier line");
        for line in &lines[1..] {
            assert!(line.contains("Z host=example start asked program=agentspace-operator "));
        }
    }

    /// A folder at the log's path: nothing is written, nothing is made, and the wait is the tries'.
    #[test]
    fn a_line_that_cannot_be_written_is_dropped_after_its_tries() {
        assert_eq!(TRIES, 5);
        assert_eq!(RETRY_EVERY, Duration::from_millis(50));
        let t = home();
        fs::create_dir_all(start_log_path(t.path())).unwrap();
        let begun = Instant::now();
        log_start(t.path(), &an_up());
        let took = begun.elapsed();
        // Four pauses between five tries. The upper bound only says that it ends.
        assert!(took >= Duration::from_millis(200), "{took:?}");
        assert!(took < Duration::from_secs(20), "{took:?}");
        assert!(start_log_path(t.path()).is_dir(), "Left as it was");
        assert_eq!(fs::read_dir(start_log_path(t.path())).unwrap().count(), 0);
        assert_eq!(fs::read_dir(agentspace_dir(t.path())).unwrap().count(), 1);
    }

    /// A file where the folder belongs: nothing is written into it.
    #[test]
    fn a_file_where_the_folder_belongs_is_left_as_it_was() {
        let t = home();
        fs::write(agentspace_dir(t.path()), "A file").unwrap();
        log_start(t.path(), &an_up());
        assert_eq!(
            fs::read_to_string(agentspace_dir(t.path())).unwrap(),
            "A file"
        );
        // With the file gone, the next line is written.
        fs::remove_file(agentspace_dir(t.path())).unwrap();
        log_start(t.path(), &an_up());
        assert!(start_log_path(t.path()).is_file());
    }

    /// While the writer has the log open, others can read it, append to it and remove it.
    #[cfg(windows)]
    #[test]
    fn the_writer_shares_read_write_and_delete() {
        let t = home();
        log_start(t.path(), &an_up());
        let path = start_log_path(t.path());
        let held = open(t.path()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 1);
        log_start(t.path(), &an_up());
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 2);
        fs::remove_file(&path).unwrap();
        drop(held);
    }
}
