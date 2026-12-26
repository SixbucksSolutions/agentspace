//! `github-token` (docs/operator.md, github-token; D181 G3, G4): stores a project's GitHub token on
//! the laptop, read from stdin, or removes it. The file and its rules are agentspace-state's
//! (docs/state.md, A project's GitHub token).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The token MUST NOT be printed, logged, passed as an argument to anything, or written
//!   anywhere but the encrypted file.** The line read is held in memory that zeroes itself when
//!   dropped, and no message quotes it.
//! - **`-Remove` reads neither the project list nor stdin.**
//! - **`-Quiet` withholds every line it prints to stdout**, the four lines before stdin is read and
//!   the closing line, as it withholds every command's progress messages; a failure still prints,
//!   and stdin is read the same way.
//! - **A token is stored only for a listed project whose entry names its repository**, checked
//!   before stdin is read.

use std::io::{BufRead, Read, Write};
use std::path::Path;

use agentspace_state::StateFailure;
use zeroize::Zeroizing;

use crate::Request;

/// The most bytes read from stdin for the one line: a token is 255 characters at most, so a longer
/// line is no token, and nothing past this is read.
const LINE_LIMIT: u64 = 4096;

/// A refusal's whole `agentspace: ` line.
type Refusal = String;

/// Runs `github-token` for `request`, whose `project` the command line has checked, with `home`
/// as `USERPROFILE`, `stdin` as the token's source and `now` as UTC Unix seconds. `echo_off` says
/// whether stdin is the process's own, whose console echo is turned off while it is read.
/// Everything it prints goes to `stdout`, and nothing does under `-Quiet`; a failure is returned as
/// its whole `agentspace: ` line.
pub(crate) fn run(
    request: &Request,
    home: &Path,
    stdin: &mut dyn BufRead,
    stdout: &mut dyn Write,
    now: i64,
    echo_off: bool,
) -> Result<(), Refusal> {
    let Some(project) = request.project.as_deref() else {
        return Err("agentspace: github-token needs -Project <project>.".to_string());
    };
    let mut out = Out {
        stdout,
        quiet: request.quiet,
    };
    if request.remove {
        return remove(home, project, &mut out);
    }
    store(home, project, stdin, &mut out, now, echo_off)
}

/// Stdout, and whether `-Quiet` withholds what would be printed to it. `tailscale-client` prints through
/// it too.
pub(crate) struct Out<'a> {
    pub(crate) stdout: &'a mut dyn Write,
    pub(crate) quiet: bool,
}

/// `-Remove`: deletes the file, whether or not the project is listed.
fn remove(home: &Path, project: &str, out: &mut Out) -> Result<(), Refusal> {
    let line = match agentspace_state::remove_github_token(home, project) {
        Ok(true) => format!("Removed the GitHub token of {project}."),
        Ok(false) => format!("No GitHub token is stored for {project}."),
        Err(failure) => {
            return Err(format!(
                "agentspace: The GitHub token of {project} was not removed: {failure}"
            ));
        }
    };
    // The removal is done: a stdout that cannot be written says so, and not that nothing was.
    say(out, std::slice::from_ref(&line)).map_err(|()| format!("{UNWRITABLE_STDOUT} {line}"))
}

/// The start of the failure when stdout cannot be written; what was done, or not, follows it.
pub(crate) const UNWRITABLE_STDOUT: &str = "agentspace: Could not write to stdout.";

/// Prints `lines` to stdout, each with a line feed, and flushes; under `-Quiet` it prints nothing.
/// `Err` is a write or a flush that failed, which the caller words for what it had done.
pub(crate) fn say(out: &mut Out, lines: &[String]) -> Result<(), ()> {
    if out.quiet {
        return Ok(());
    }
    let stdout = &mut *out.stdout;
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
        .map_err(|_| ())
}

/// The project list's error, as `provision` words it (operator.md, provision, step 1): its path,
/// then the reason with no control character and no trailing full stop.
fn list_unreadable(home: &Path, e: &agentspace_hosts::HostsError) -> Refusal {
    let reason: String = e
        .to_string()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let reason = reason
        .trim()
        .trim_start_matches("The file is not valid: ")
        .trim_start_matches("The file could not be read: ")
        .trim_end_matches('.')
        .to_string();
    format!(
        "agentspace: The project list {} cannot be read: {reason}.",
        agentspace_hosts::projects_path(home).display()
    )
}

/// The link that fills in GitHub's form for a fine-grained token (D181 G2): the project's name,
/// its description, the owner, 366 days, and the permissions. The repository itself cannot be
/// picked by a link.
fn token_link(project: &str, owner: &str) -> String {
    format!(
        "https://github.com/settings/personal-access-tokens/new?name={project}&description=agentspace+hosts+of+{project}&target_name={owner}&expires_in=366&contents=write&pull_requests=write&issues=write&workflows=write&statuses=read&metadata=read"
    )
}

/// The store: the project list's entry and its repository, the link, one line from stdin, then
/// the encrypted file.
fn store(
    home: &Path,
    project: &str,
    stdin: &mut dyn BufRead,
    out: &mut Out,
    now: i64,
    echo_off: bool,
) -> Result<(), Refusal> {
    let projects = agentspace_hosts::read_projects(home).map_err(|e| list_unreadable(home, &e))?;
    let Some(entry) = projects.projects.iter().find(|p| p.name == project) else {
        return Err(format!(
            "agentspace: Project {project} is not in the project list."
        ));
    };
    let Some(repository) = entry.repository.as_deref() else {
        return Err(format!(
            "agentspace: Project {project} has no repository in the project list. Add \"repository\": \"<owner>/<name>\" to its entry first."
        ));
    };
    // The schema gives `<owner>/<name>` with one `/`; a value without one is refused there.
    let owner = repository.split('/').next().unwrap_or(repository);

    say(
        out,
        &[
            format!("Make a fine-grained GitHub token for {repository} at:"),
            token_link(project, owner),
            format!(
                "Under \"Repository access\", choose \"Only select repositories\" and pick {repository}: the link cannot pick it."
            ),
            "Then paste the token here and press Enter, or pipe it to this command.".to_string(),
        ],
    )
    .map_err(|()| format!("{UNWRITABLE_STDOUT} Nothing was stored."))?;

    let line = if echo_off {
        agentspace_state::with_stdin_echo_off(|| read_line(stdin))
    } else {
        read_line(stdin)
    }
    .map_err(|()| {
        "agentspace: No token could be read from stdin. Nothing was stored.".to_string()
    })?;

    if line.is_empty() {
        return Err("agentspace: No token was given on stdin. Nothing was stored.".to_string());
    }
    let token = match std::str::from_utf8(&line) {
        Ok(text) if agentspace_state::is_github_token(text) => text,
        // Never echoed: the line may be a token of another kind, or a token with a typo.
        _ => {
            return Err("agentspace: That is not a fine-grained GitHub token, which starts with github_pat_ and holds only letters, digits and underscores. Nothing was stored.".to_string());
        }
    };

    match agentspace_state::store_github_token(home, project, token, now) {
        // The token is stored: a stdout that cannot be written says so, and not that it was not.
        Ok(()) => say(
            out,
            &[format!(
                "Stored the GitHub token of {project}, encrypted for this Windows user, on {}.",
                &agentspace_state::format_time(now)[..10]
            )],
        )
        .map_err(|()| format!("{UNWRITABLE_STDOUT} The GitHub token of {project} was stored.")),
        Err(StateFailure::Unsupported) => Err(
            "agentspace: GitHub tokens are kept only on Windows. Nothing was stored.".to_string(),
        ),
        Err(failure) => Err(format!(
            "agentspace: The GitHub token of {project} was not stored: {failure}"
        )),
    }
}

/// Reads one line from `stdin`, up to [`LINE_LIMIT`] bytes, and drops one trailing LF, then one
/// CR before it; nothing else is trimmed. End of input with nothing read is an empty line. `Err`
/// is a read that failed.
pub(crate) fn read_line(stdin: &mut dyn BufRead) -> Result<Zeroizing<Vec<u8>>, ()> {
    // Room for the whole limit at once, so the vector never grows: a growth would move the bytes
    // read so far and free the old block unzeroed, leaving a copy of part of the token behind.
    let mut line = Zeroizing::new(Vec::with_capacity(LINE_LIMIT as usize));
    stdin
        .take(LINE_LIMIT)
        .read_until(b'\n', &mut line)
        .map_err(|_| ())?;
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "github_pat_11S04TESTMARKERxxxxxxxxxxxxxxxxxxxxxxxx";

    fn line_of(input: &[u8]) -> Vec<u8> {
        read_line(&mut &input[..]).unwrap().to_vec()
    }

    #[test]
    fn one_line_is_read_with_its_lf_or_crlf_dropped_and_nothing_else_trimmed() {
        assert_eq!(line_of(b"abc\n"), b"abc");
        assert_eq!(line_of(b"abc\r\n"), b"abc");
        assert_eq!(line_of(b"abc"), b"abc");
        assert_eq!(line_of(b" abc \n"), b" abc ");
        assert_eq!(line_of(b"abc\r"), b"abc\r");
        assert_eq!(line_of(b"abc\r\r\n"), b"abc\r");
        assert_eq!(line_of(b"abc\ndef\n"), b"abc");
        assert_eq!(line_of(b""), b"");
        assert_eq!(line_of(b"\n"), b"");
        assert_eq!(line_of(b"\r\n"), b"");
    }

    #[test]
    fn a_line_past_the_limit_is_cut_and_so_is_no_token() {
        let long = vec![b'a'; 10_000];
        assert_eq!(line_of(&long).len(), LINE_LIMIT as usize);
    }

    #[test]
    fn the_line_never_grows_out_of_its_first_block() {
        // A growth would free a block that held part of the line without zeroing it.
        for input in [&[b'a'; 10_000][..], &[b'a'; 4096][..], b"github_pat_x\n"] {
            let line = read_line(&mut &input[..]).unwrap();
            assert_eq!(
                line.capacity(),
                LINE_LIMIT as usize,
                "{} bytes",
                input.len()
            );
        }
    }

    /// A stdout that refuses every write.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("closed"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("closed"))
        }
    }

    #[test]
    fn a_stdout_that_cannot_be_written_says_what_was_done() {
        let home = tempfile::tempdir().unwrap();
        let args: Vec<String> = ["github-token", "-Project", "demo", "-Remove"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let crate::Parsed::Run(request) = crate::parse(&args) else {
            panic!("The line must parse");
        };
        let folder = home.path().join(".agentspace").join("github");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("demo.json"), b"{}\n").unwrap();
        let mut stdin: &[u8] = b"";
        assert_eq!(
            run(&request, home.path(), &mut stdin, &mut Closed, 0, false),
            Err(
                "agentspace: Could not write to stdout. Removed the GitHub token of demo."
                    .to_string()
            )
        );
        assert!(!folder.join("demo.json").exists(), "The file is deleted");
        assert_eq!(
            run(&request, home.path(), &mut stdin, &mut Closed, 0, false),
            Err(
                "agentspace: Could not write to stdout. No GitHub token is stored for demo."
                    .to_string()
            )
        );
        // The store's link: nothing is read from stdin, and nothing was stored.
        std::fs::write(
            home.path().join(".agentspace").join("projects.json"),
            "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"o/r\"}]}\n",
        )
        .unwrap();
        let args: Vec<String> = ["github-token", "-Project", "demo"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let crate::Parsed::Run(request) = crate::parse(&args) else {
            panic!("The line must parse");
        };
        let mut stdin: &[u8] = TOKEN.as_bytes();
        assert_eq!(
            run(&request, home.path(), &mut stdin, &mut Closed, 0, false),
            Err("agentspace: Could not write to stdout. Nothing was stored.".to_string())
        );
        assert_eq!(stdin.len(), TOKEN.len(), "Stdin is not read");
    }

    #[test]
    fn the_link_fills_in_the_form() {
        assert_eq!(
            token_link("agentspace", "SixbucksSolutions"),
            "https://github.com/settings/personal-access-tokens/new?name=agentspace&description=agentspace+hosts+of+agentspace&target_name=SixbucksSolutions&expires_in=366&contents=write&pull_requests=write&issues=write&workflows=write&statuses=read&metadata=read"
        );
    }

    #[test]
    fn remove_reads_nothing_and_says_what_it_did() {
        let home = tempfile::tempdir().unwrap();
        let args: Vec<String> = ["github-token", "-Project", "demo", "-Remove"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let crate::Parsed::Run(request) = crate::parse(&args) else {
            panic!("The line must parse");
        };
        let mut stdin: &[u8] = TOKEN.as_bytes();
        let mut out = Vec::new();
        run(&request, home.path(), &mut stdin, &mut out, 0, false).unwrap();
        assert_eq!(out, b"No GitHub token is stored for demo.\n");
        assert_eq!(stdin.len(), TOKEN.len(), "Stdin is not read");
    }
}
