//! `tailscale-client` (docs/operator.md, tailscale-client; D208 S11): stores the secret of the laptop's
//! one Tailscale client, read from stdin, or removes it. The file and its rules are agentspace-state's
//! (docs/state.md, The Tailscale client).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The secret MUST NOT be printed, logged, passed as an argument to anything, or written anywhere
//!   but the encrypted file.** The line read is held in memory that zeroes itself when dropped, and no
//!   message quotes it.
//! - **`-Remove` reads no stdin.** `-Quiet` withholds every line it prints to stdout; a failure still
//!   prints.
//! - It reads and prints as [`github_token`](crate::github_token) does, through the same functions.

use std::io::{BufRead, Write};
use std::path::Path;

use agentspace_state::TailscaleFailure;

use crate::Request;
use crate::github_token::{Out, UNWRITABLE_STDOUT, read_line, say};

/// What it prints before it reads stdin. The address is the one Tailscale's own docs give.
const ASK: [&str; 4] = [
    "Make an OAuth client in Tailscale's admin console, under Trust credentials (Credential, then OAuth):",
    "https://console.tailscale.com/admin/settings/trust-credentials",
    "Under Keys, give it Write for Auth Keys alone, and the tag tag:agentspace-gpu alone.",
    "Then paste its secret here and press Enter, or pipe it to this command.",
];

/// Runs `tailscale-client` for `request`, with `home` as `USERPROFILE`, `stdin` as the secret's source
/// and `now` as UTC Unix seconds. `echo_off` says whether stdin is the process's own, whose console echo
/// is turned off while it is read. A failure is returned as its whole `agentspace: ` line.
pub(crate) fn run(
    request: &Request,
    home: &Path,
    stdin: &mut dyn BufRead,
    stdout: &mut dyn Write,
    now: i64,
    echo_off: bool,
) -> Result<(), String> {
    let mut out = Out {
        stdout,
        quiet: request.quiet,
    };
    let done = if request.remove {
        remove(home)?
    } else {
        say(&mut out, &ASK.map(String::from))
            .map_err(|()| format!("{UNWRITABLE_STDOUT} Nothing was stored."))?;
        store(home, stdin, now, echo_off)?
    };
    // It is done: a stdout that cannot be written says so, and not that nothing was.
    say(&mut out, std::slice::from_ref(&done)).map_err(|()| {
        if request.remove {
            format!("{UNWRITABLE_STDOUT} {done}")
        } else {
            format!("{UNWRITABLE_STDOUT} The Tailscale client was stored.")
        }
    })
}

/// `-Remove`: deletes the file, and gives the line that says whether there was one.
fn remove(home: &Path) -> Result<String, String> {
    match agentspace_state::remove_tailscale_client(home) {
        Ok(true) => Ok("Removed the Tailscale client.".to_string()),
        Ok(false) => Ok("No Tailscale client is stored.".to_string()),
        Err(failure) => Err(format!(
            "agentspace: The Tailscale client was not removed: {failure}"
        )),
    }
}

/// Reads one line of stdin, checks its form and stores it, and gives the line that says so.
fn store(home: &Path, stdin: &mut dyn BufRead, now: i64, echo_off: bool) -> Result<String, String> {
    let line = if echo_off {
        agentspace_state::with_stdin_echo_off(|| read_line(stdin))
    } else {
        read_line(stdin)
    }
    .map_err(|()| {
        "agentspace: No client's secret could be read from stdin. Nothing was stored.".to_string()
    })?;
    if line.is_empty() {
        return Err(
            "agentspace: No client's secret was given on stdin. Nothing was stored.".to_string(),
        );
    }
    let secret = match std::str::from_utf8(&line) {
        Ok(text) if agentspace_state::is_tailscale_client_secret(text) => text,
        // Never echoed: the line may be a secret of another kind, or one with a typo.
        _ => {
            return Err("agentspace: That is not a Tailscale client's secret, which starts with tskey-client- and holds only letters, digits and hyphens. Nothing was stored.".to_string());
        }
    };
    match agentspace_state::store_tailscale_client(home, secret, now) {
        Ok(()) => Ok(format!(
            "Stored the Tailscale client, encrypted for this Windows user, on {}.",
            &agentspace_state::format_time(now)[..10]
        )),
        Err(TailscaleFailure::Unsupported) => Err(
            "agentspace: Tailscale clients are kept only on Windows. Nothing was stored."
                .to_string(),
        ),
        Err(failure) => Err(format!(
            "agentspace: The Tailscale client was not stored: {failure}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "tskey-client-kT02S08TESTMARKER-secretT02S08xxxxxxxxxxxxxxxx";

    fn request(line: &[&str]) -> Request {
        let args: Vec<String> = line.iter().map(|a| a.to_string()).collect();
        match crate::parse(&args) {
            crate::Parsed::Run(request) => request,
            _ => panic!("The line must parse"),
        }
    }

    /// Runs `line` with `input` on stdin: the result, what was printed, and what of stdin was left.
    fn ran(line: &[&str], home: &Path, input: &str) -> (Result<(), String>, String, usize) {
        let mut stdin = input.as_bytes();
        let mut out = Vec::new();
        let result = run(
            &request(line),
            home,
            &mut stdin,
            &mut out,
            1_765_929_600,
            false,
        );
        let out = String::from_utf8(out).unwrap();
        assert!(
            !out.contains("TESTMARKER"),
            "The secret was printed to stdout"
        );
        if let Err(message) = &result {
            assert!(
                !message.contains("TESTMARKER"),
                "The secret was put in a failure"
            );
        }
        (result, out, stdin.len())
    }

    /// The refusal of a line, which printed the four lines, or nothing under `-Quiet`, and stored
    /// nothing.
    fn refused(input: &str) -> String {
        let home = tempfile::tempdir().unwrap();
        let (result, out, _) = ran(&["tailscale-client"], home.path(), input);
        assert_eq!(out, format!("{}\n", ASK.join("\n")));
        let (quiet, silent, _) = ran(&["tailscale-client", "-Quiet"], home.path(), input);
        assert!(silent.is_empty() && quiet == result);
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
        result.unwrap_err()
    }

    #[test]
    fn no_line_and_an_empty_one_are_refused() {
        for input in ["", "\n", "\r\n"] {
            assert_eq!(
                refused(input),
                "agentspace: No client's secret was given on stdin. Nothing was stored."
            );
        }
    }

    #[test]
    fn a_line_that_is_no_clients_secret_is_refused_and_never_quoted() {
        for input in [
            "tskey-auth-kT02S08TESTMARKER-x\n",
            "tskey-client-T02S08TESTMARKER\n",
            " tskey-client-kT02S08TESTMARKER-x\n",
            "tskey-client-kT02S08TESTMARKER-x y\n",
            "T02S08TESTMARKER",
        ] {
            assert_eq!(
                refused(input),
                "agentspace: That is not a Tailscale client's secret, which starts with tskey-client- and holds only letters, digits and hyphens. Nothing was stored."
            );
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_a_good_secret_is_not_stored() {
        assert_eq!(
            refused(&format!("{SECRET}\n")),
            "agentspace: Tailscale clients are kept only on Windows. Nothing was stored."
        );
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_good_secret_is_stored_and_the_line_after_it_is_left() {
        let home = tempfile::tempdir().unwrap();
        let input = format!("{SECRET}\r\nmore");
        let (result, out, left) = ran(&["tailscale-client"], home.path(), &input);
        assert_eq!((result, left), (Ok(()), 4));
        assert_eq!(
            out,
            format!(
                "{}\nStored the Tailscale client, encrypted for this Windows user, on 2025-12-17.\n",
                ASK.join("\n")
            )
        );
        let stored = agentspace_state::tailscale_client(home.path())
            .unwrap()
            .unwrap();
        assert!(stored.secret() == SECRET, "Another secret was stored");
    }

    #[test]
    fn remove_reads_nothing_and_says_what_it_did() {
        let home = tempfile::tempdir().unwrap();
        let path = agentspace_state::tailscale_client_path(home.path());
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        for (there, line) in [
            (true, "Removed the Tailscale client.\n"),
            (false, "No Tailscale client is stored.\n"),
        ] {
            for quiet in [false, true] {
                if there {
                    std::fs::write(&path, b"{}\n").unwrap();
                }
                let args = ["tailscale-client", "-Remove", "-Quiet"];
                let (result, out, left) = ran(&args[..2 + usize::from(quiet)], home.path(), SECRET);
                assert_eq!(result, Ok(()));
                assert_eq!(out, if quiet { "" } else { line });
                assert_eq!(left, SECRET.len(), "Stdin was read");
                assert!(!path.exists());
            }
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
        let path = agentspace_state::tailscale_client_path(home.path());
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{}\n").unwrap();
        for (line, message) in [
            (
                &["tailscale-client", "-Remove"][..],
                "agentspace: Could not write to stdout. Removed the Tailscale client.",
            ),
            (
                &["tailscale-client", "-Remove"],
                "agentspace: Could not write to stdout. No Tailscale client is stored.",
            ),
            (
                &["tailscale-client"],
                "agentspace: Could not write to stdout. Nothing was stored.",
            ),
        ] {
            let mut stdin = SECRET.as_bytes();
            assert_eq!(
                run(
                    &request(line),
                    home.path(),
                    &mut stdin,
                    &mut Closed,
                    0,
                    false
                ),
                Err(message.to_string())
            );
            assert_eq!(stdin.len(), SECRET.len(), "Stdin was read");
        }
    }
}
