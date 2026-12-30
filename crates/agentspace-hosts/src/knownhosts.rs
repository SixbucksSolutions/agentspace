//! Taking a retired host's lines out of agentspace's `known_hosts`, in place (docs/state.md,
//! Agentspace's host keys; docs/operator.md, retire, step 9; D252 A11, #0682).
//!
//! **The first byte of each line is overwritten with `#`**, which OpenSSH reads as a comment. No
//! other byte changes, and nothing is copied or renamed.
//!
//! **There is no lock for the file, since none is needed**, and ssh, which appends to it, would take
//! none of ours:
//! - Every other writer appends whole lines, so a line's place in the file never moves, and a write of
//!   one byte inside a line that is already there touches no other writer's bytes.
//! - Two retires mark lines of two hosts, so no two write the same byte. One host's take turns by its
//!   `provision.lock`.
//! - **The file MUST NOT be held open while `ssh-keygen` or ssh runs.** Windows' OpenSSH opens it for
//!   reading with no sharing of writes, so neither could open it then. It is open here for the instant
//!   of the marks alone.
//! - So a line can have moved since `ssh-keygen -F` counted it, as when a person's `ssh-keygen -R`
//!   renamed a copy over the file. **Each line is read again through the handle that marks it, and is
//!   marked only when its bytes are those that `-F` printed**; otherwise nothing is marked, and the
//!   caller looks again ([`Marked::Moved`]). On Windows no rename goes over the file in between.
//!
//! `ssh-keygen -R` MUST NOT be used here: it writes a copy and renames it over the file, so two at
//! once fail each other, and a line that ssh appends between its read and its rename is lost.

use crate::paths::{known_hosts_old_path, known_hosts_path};
use crate::sys;
use std::fs;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a file that another program has open for the moment is tried again.
const HELD_WAIT: Duration = Duration::from_secs(10);
/// The gap between tries. An ssh or an `ssh-keygen` has the file open for some milliseconds.
const RETRY_EVERY: Duration = Duration::from_millis(20);

/// A line that `ssh-keygen -F` found: its number, counted from 1, and its text as `-F` printed it, with
/// no line end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundLine {
    pub line: usize,
    pub text: String,
}

/// What [`mark_known_hosts`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    /// Every line it was given is a comment now.
    All,
    /// A line is not where it was found, or not as it was, so nothing was changed.
    Moved,
}

/// Makes each line of `found` in `<home>\.agentspace\known_hosts` a comment. Every line is found and
/// compared before the first is written. A file that is not there is [`Marked::Moved`], and is not made. One
/// that another program has open, so that it cannot be written to, is tried again every 20 ms for up to 10
/// seconds. The error is the system's own, and names no path.
pub fn mark_known_hosts(home: &Path, found: &[FoundLine]) -> io::Result<Marked> {
    let path = known_hosts_path(home);
    let mut file = match while_it_passes(HELD_WAIT, sys::is_held, || sys::open_in_place(&path)) {
        Ok(file) => file,
        Err(e) if is_missing(&e) => return Ok(Marked::Moved),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let mut starts = Vec::new();
    for wanted in found {
        match line_start(&bytes, wanted) {
            Some(start) => starts.push(start),
            None => return Ok(Marked::Moved),
        }
    }
    for start in starts {
        // No position is wider than 64 bits on a system this builds for.
        file.seek(SeekFrom::Start(start as u64))?;
        file.write_all(b"#")?;
    }
    Ok(Marked::All)
}

/// Removes `<home>\.agentspace\known_hosts.old`, whoever left it, and says whether it was there. It is
/// one file for every host, so another `retire` MAY be removing it at the same moment: a removal
/// that fails for a cause that passes is tried again as [`mark_known_hosts`]'s open is.
pub fn remove_known_hosts_old(home: &Path) -> io::Result<bool> {
    let path = known_hosts_old_path(home);
    let passes = |e: &io::Error| sys::may_be_going(e) && !path.is_dir();
    match while_it_passes(HELD_WAIT, passes, || fs::remove_file(&path)) {
        Ok(()) => Ok(true),
        Err(e) if is_missing(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

fn is_missing(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// Calls `act` until it succeeds, fails for a cause that does not pass, or `wait` is over.
fn while_it_passes<T>(
    wait: Duration,
    passes: impl Fn(&io::Error) -> bool,
    mut act: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let start = Instant::now();
    loop {
        match act() {
            Err(e) if passes(&e) => {
                let elapsed = start.elapsed();
                if elapsed >= wait {
                    return Err(e);
                }
                std::thread::sleep(RETRY_EVERY.min(wait - elapsed));
            }
            done => return done,
        }
    }
}

/// Where the line `wanted` begins, or `None` when the file has another text there, or no such line. The
/// text is compared as ssh-keygen prints it, with no line end and with what is no UTF-8 replaced.
fn line_start(bytes: &[u8], wanted: &FoundLine) -> Option<usize> {
    let mut start = 0;
    for _ in 1..wanted.line {
        start += bytes[start..].iter().position(|&b| b == b'\n')? + 1;
    }
    let rest = &bytes[start..];
    let end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
    let there = String::from_utf8_lossy(&rest[..end]);
    let same = wanted.line > 0 && !wanted.text.is_empty();
    (same && there.trim_end_matches('\r') == wanted.text).then_some(start)
}

/// The lines that hold a key of `name`, by what `ssh-keygen -F <name>` wrote to stdout:
/// `# Host <name> found: line <n> ` before each line it found, and then the line, with `CA` or `REVOKED`
/// at the end of the first for a line a person marked `@cert-authority` or `@revoked`. Those two are left
/// out: they hold no key of the host's own, and `ssh-keygen -R` never removed them. `None` when it names
/// no line at all, or names one in another form, so that a caller never takes an answer it cannot read for
/// no line.
pub fn lines_found(stdout: &str, name: &str) -> Option<Vec<FoundLine>> {
    let head = format!("# Host {name} found: line ");
    let mut named = false;
    let mut found = Vec::new();
    let mut lines = stdout.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix(&head) else {
            continue;
        };
        named = true;
        let mut words = rest.split_whitespace();
        let line = words.next()?.parse().ok()?;
        let text = lines.next()?.to_string();
        match (words.next(), words.next()) {
            (None, _) => found.push(FoundLine { line, text }),
            (Some("CA" | "REVOKED"), None) => {}
            _ => return None,
        }
    }
    named.then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::agentspace_dir;
    use std::fs::{File, OpenOptions};

    /// A throwaway home whose `known_hosts` holds `text`.
    fn home(text: &[u8]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(agentspace_dir(t.path())).unwrap();
        fs::write(known_hosts_path(t.path()), text).unwrap();
        t
    }

    fn text(home: &tempfile::TempDir) -> String {
        fs::read_to_string(known_hosts_path(home.path())).unwrap()
    }

    fn at(line: usize, text: &str) -> FoundLine {
        let text = text.to_string();
        FoundLine { line, text }
    }

    fn mark(home: &tempfile::TempDir, found: &[FoundLine]) -> Marked {
        mark_known_hosts(home.path(), found).unwrap()
    }

    #[test]
    fn a_line_anywhere_is_made_a_comment_and_no_other_byte_changes() {
        let lines = ["one a k1", "two b k2", "three c k3"];
        for end in ["\n", "\r\n"] {
            let before = lines.map(|l| format!("{l}{end}"));
            for n in 1..=3 {
                let t = home(before.concat().as_bytes());
                assert_eq!(mark(&t, &[at(n, lines[n - 1])]), Marked::All);
                let mut after = before.clone();
                after[n - 1].replace_range(0..1, "#");
                assert_eq!(text(&t), after.concat(), "Line {n}, ending in {end:?}");
            }
            let t = home(before.concat().as_bytes());
            assert_eq!(mark(&t, &[at(3, lines[2]), at(1, lines[0])]), Marked::All);
            assert_eq!(
                text(&t),
                format!("#ne a k1{end}two b k2{end}#hree c k3{end}"),
                "Two at once, in any order"
            );
        }
    }

    #[test]
    fn a_last_line_with_no_line_end_a_hashed_and_an_indented_line_are_marked() {
        let t = home(b"one a k1\n|1|x=|y= b k2\n\tthree c k3");
        assert_eq!(
            mark(&t, &[at(2, "|1|x=|y= b k2"), at(3, "\tthree c k3")]),
            Marked::All
        );
        assert_eq!(text(&t), "one a k1\n#1|x=|y= b k2\n#three c k3");
    }

    /// A person's `ssh-keygen -R`, or any other program, wrote the file anew after `-F` had counted.
    #[test]
    fn a_line_that_is_not_what_was_found_is_moved_and_nothing_is_marked() {
        let before = "one a k1\n\ntwo b k2\r\n#hree c k3\ntwo b k2 more";
        for wrong in [
            at(0, "one a k1"),
            at(2, "one a k1"),
            at(1, "two b k2"),
            at(1, "one a k"),
            at(1, "one a k1 "),
            at(2, ""),
            at(4, "three c k3"),
            at(5, "two b k2"),
            at(6, "two b k2"),
            at(99, "one a k1"),
        ] {
            let t = home(before.as_bytes());
            assert_eq!(mark(&t, &[at(1, "one a k1"), wrong.clone()]), Marked::Moved);
            assert_eq!(text(&t), before, "{wrong:?}");
        }
    }

    #[test]
    fn a_missing_file_holds_nothing_and_is_not_made_and_a_folder_is_an_error() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(mark(&t, &[at(1, "one a k1")]), Marked::Moved);
        assert!(!remove_known_hosts_old(t.path()).unwrap());
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 0);
        for folder in [known_hosts_path(t.path()), known_hosts_old_path(t.path())] {
            fs::create_dir_all(folder).unwrap();
        }
        assert!(mark_known_hosts(t.path(), &[]).is_err());
        assert!(remove_known_hosts_old(t.path()).is_err());
    }

    #[test]
    fn the_old_copy_is_removed_and_the_file_itself_is_not() {
        let t = home(b"one a k1\n");
        fs::write(known_hosts_old_path(t.path()), b"x").unwrap();
        assert!(remove_known_hosts_old(t.path()).unwrap());
        assert!(!known_hosts_old_path(t.path()).exists());
        assert_eq!(text(&t), "one a k1\n");
    }

    fn appender(path: &Path) -> File {
        OpenOptions::new().append(true).open(path).unwrap()
    }

    #[test]
    fn no_line_is_lost_beside_a_thread_that_appends_all_the_while() {
        const LINES: usize = 400;
        let old: String = (0..LINES).map(|i| format!("old{i} a key\n")).collect();
        let t = home(old.as_bytes());
        let path = known_hosts_path(t.path());
        std::thread::scope(|s| {
            s.spawn(|| {
                for i in 0..LINES {
                    // Opened for each line, as each ssh does.
                    let line = format!("new{i} a key\n");
                    appender(&path).write_all(line.as_bytes()).unwrap();
                }
            });
            // Two markers, one of the odd lines and one of the even, as two retires at once.
            for from in [1, 2] {
                let home = t.path();
                s.spawn(move || {
                    for line in (from..=LINES).step_by(2) {
                        let found = [at(line, &format!("old{} a key", line - 1))];
                        assert_eq!(mark_known_hosts(home, &found).unwrap(), Marked::All);
                    }
                });
            }
        });
        let marked: String = (0..LINES).map(|i| format!("#ld{i} a key\n")).collect();
        let new: String = (0..LINES).map(|i| format!("new{i} a key\n")).collect();
        assert!(
            text(&t) == marked + &new,
            "Every line is whole and in its place"
        );
    }

    #[test]
    fn the_lines_ssh_keygen_found_are_read_and_a_marked_one_is_left_out() {
        let found = |out: &str| lines_found(out, "agentspace-host.demo");
        let out = "# Host agentspace-host.demo found: line 2 \nagentspace-host.demo ssh-ed25519 AAAA\n\
                   # Host agentspace-host.demo found: line 14 \r\n|1|x=|y= ssh-ed25519 AAAA\r\n\
                   # Host agentspace-host.demo found: line 20 CA\n@cert-authority agentspace-host.* ssh-ed25519 AAAA\n\
                   # Host agentspace-host.demo found: line 21 REVOKED\r\n@revoked agentspace-host.demo ssh-ed25519 AAAA\r\n";
        assert_eq!(
            found(out),
            Some(vec![
                at(2, "agentspace-host.demo ssh-ed25519 AAAA"),
                at(14, "|1|x=|y= ssh-ed25519 AAAA")
            ])
        );
        assert_eq!(
            found("# Host agentspace-host.demo found: line 3 CA\nx\n"),
            Some(vec![])
        );
        for unread in [
            "",
            "agentspace-host.demo ssh-ed25519 AAAA\n",
            "# Host agentspace-host.demo.linux-amd64 found: line 2 \n",
            "# Host agentspace-host.demo found: line \n",
            "# Host agentspace-host.demo found: line 2 \n",
            "# Host agentspace-host.demo found: line x \nx\n",
            "# Host agentspace-host.demo found: line 2 OTHER\nx\n",
            "# Host agentspace-host.demo found: line 2 CA more\nx\n",
        ] {
            assert_eq!(found(unread), None, "{unread:?}");
        }
    }

    #[test]
    fn a_cause_that_passes_is_tried_again_until_the_wait_is_over() {
        let mut tries = 0;
        let done = while_it_passes(
            HELD_WAIT,
            |_| true,
            || {
                tries += 1;
                if tries < 3 {
                    Err(io::Error::other("held"))
                } else {
                    Ok(tries)
                }
            },
        );
        assert_eq!(done.unwrap(), 3);
        let start = Instant::now();
        let wait = Duration::from_millis(300);
        let held = || io::Result::<()>::Err(io::Error::other("held"));
        assert!(while_it_passes(wait, |_| true, held).is_err());
        assert!(start.elapsed() >= wait);
        let mut tries = 0;
        let _ = while_it_passes(
            HELD_WAIT,
            |_| false,
            || {
                tries += 1;
                held()
            },
        );
        assert_eq!(tries, 1, "Any other failure is not tried again");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_for_a_moment_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = home(b"one a k1\n");
        let path = known_hosts_path(t.path());
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ, as Windows' OpenSSH opens it to read.
            .open(&path)
            .unwrap();
        let let_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(holder);
        });
        assert_eq!(mark(&t, &[at(1, "one a k1")]), Marked::All);
        let_go.join().unwrap();
        assert_eq!(text(&t), "#ne a k1\n");
    }
}
