//! The remote command form on Windows (docs/operator.md, The remote command on Windows; N4).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The first connection of a set-up runs in Windows PowerShell 5.1 so it can install or repair
//! PowerShell 7. Every other encoded command runs in PowerShell 7 (D255 H2, H4, H9).
//!
//! Each line ends in `-EncodedCommand <b64>` where `<b64>` is the base64 of the script's UTF-16LE
//! bytes without `=`. One or two trailing spaces make the byte count a multiple of 3 when needed.
//! The whole line MUST be at most 8,191 characters, cmd.exe's limit. Longer lines are never sent.
//!
//! **What reaches stderr** (#0556), measured on 2026-12-26 on the laptop and on one Windows host
//! over ssh, with stderr on a pipe:
//!
//! - Windows PowerShell 5.1 wrote an error record and a progress record as XML under a line
//!   `#< CLIXML`, with `-OutputFormat Text` and without it. So [`SETUP_PREFIX`] does not name the flag.
//! - With progress off, and the error caught by the script's own `try`/`catch` or `trap` and
//!   written by `[Console]::Error.WriteLine`, 5.1 wrote that plain line alone. So each script for
//!   5.1 starts as [`crate::scripts::plain_errors`] says.
//! - PowerShell 7 wrote text with the flag, and XML without it. So [`PREFIX`] names it.
//!
//! The XML matters beyond its own lines: with pwsh 7.7.1 on Linux, a PowerShell 7 that read it with
//! `2>&1` took every later stderr line as XML too, and so lost a plain one.

use agentspace_operator_api::{CallerFailure, Failure};

/// The first connection alone can run before PowerShell 7 is there (D255 H2).
pub const SETUP_PREFIX: &str =
    "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand ";

/// The ssh service can still have the PATH from before the install. The short path needs no
/// quoting in either login shell, Windows PowerShell or Git Bash. `-OutputFormat Text` keeps
/// PowerShell 7 from writing XML to a pipe.
pub const PREFIX: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive \
                         -ExecutionPolicy Bypass -OutputFormat Text -EncodedCommand ";

/// The longest line the form allows: cmd.exe's limit on a command line.
pub const MAX_LINE: usize = 8191;

/// The failure of a script too long for the form. For the dev lead: operator.md gives the row no
/// message of its own, and Linux has no such step, so this is the crate's own sentence, naming no
/// backend and never quoting the script, with the caller's "not available" line in caller mode.
pub const TOO_LONG: &str = "agentspace: A step's script is too long to send to this Windows host \
as one command, so it was not sent.";

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Only the first connection enters through Windows PowerShell 5.1.
pub(super) fn setup_command(script: &str) -> Result<String, Failure> {
    encoded(SETUP_PREFIX, script)
}

/// Runs `script` by PowerShell 7 on a Windows host, or returns [`TOO_LONG`]'s failure.
///
/// The desktop holds stdin open between stamps. Windows PowerShell 5.1 answered only at EOF
/// on a real host, so a missing PowerShell 7 MUST NOT send this command back to 5.1.
pub fn remote_command(script: &str) -> Result<String, Failure> {
    encoded(PREFIX, script)
}

/// The public name used by the keeper and the desktop for this same command.
pub use remote_command as remote_command_in_pwsh;

fn encoded(prefix: &str, script: &str) -> Result<String, Failure> {
    let mut units: Vec<u16> = script.encode_utf16().collect();
    // An empty script goes as three spaces: an empty `-EncodedCommand` is refused, and three
    // spaces are six bytes, which encode without `=` and do nothing.
    let pad = if units.is_empty() {
        3
    } else {
        (3 - units.len() % 3) % 3
    };
    units.extend(std::iter::repeat_n(u16::from(b' '), pad));

    // Each 3 units are 6 bytes, which base64 writes as 8 characters, so the line's length is
    // known before anything is encoded.
    let length = prefix.len() + units.len() / 3 * 8;
    if length > MAX_LINE {
        return Err(too_long());
    }

    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let mut line = String::with_capacity(length);
    line.push_str(prefix);
    // The padding made the byte count a multiple of 3, so no bytes are left over.
    let (groups, _) = bytes.as_chunks::<3>();
    for group in groups {
        let word = (u32::from(group[0]) << 16) | (u32::from(group[1]) << 8) | u32::from(group[2]);
        for shift in [18u32, 12, 6, 0] {
            line.push(char::from(ALPHABET[((word >> shift) & 63) as usize]));
        }
    }
    Ok(line)
}

fn too_long() -> Failure {
    Failure {
        message: TOO_LONG.to_string(),
        caller: CallerFailure::NotAvailable,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// This module's own decoder, the test's, never the encoder's inverse by construction.
    pub(crate) fn decode_after(prefix: &str, line: &str) -> String {
        let b64 = line.strip_prefix(prefix).expect("the encoded form");
        assert_eq!(b64.len() % 4, 0, "whole groups");
        let mut bytes = Vec::new();
        for group in b64.as_bytes().chunks(4) {
            let mut word = 0u32;
            for &c in group {
                let value = ALPHABET.iter().position(|&a| a == c).expect("base64");
                word = (word << 6) | value as u32;
            }
            bytes.extend([(word >> 16) as u8, (word >> 8) as u8, word as u8]);
        }
        assert_eq!(bytes.len() % 2, 0);
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).expect("UTF-16LE")
    }

    fn decode(line: &str) -> String {
        decode_after(PREFIX, line)
    }

    #[test]
    fn a_known_script_encodes_as_powershell_reads_it() {
        // "abc" is three units, six bytes: 61 00 62 00 63 00.
        assert_eq!(remote_command("abc").unwrap(), format!("{PREFIX}YQBiAGMA"));
    }

    #[test]
    fn padding_makes_whole_groups_with_no_equals_sign() {
        for len in 1..40 {
            let script = "x".repeat(len);
            let line = remote_command(&script).unwrap();
            assert!(!line.contains('='), "{len}");
            let decoded = decode(&line);
            assert_eq!(decoded.trim_end_matches(' '), script);
            assert!(
                decoded.len() - script.len() <= 2,
                "one or two spaces at most"
            );
        }
    }

    #[test]
    fn an_empty_script_is_three_spaces() {
        assert_eq!(decode(&remote_command("").unwrap()), "   ");
    }

    #[test]
    fn the_longest_line_is_sent_and_one_group_more_is_not() {
        let groups = (MAX_LINE - PREFIX.len()) / 8;
        let fits = "y".repeat(groups * 3);
        let line = remote_command(&fits).unwrap();
        assert!(line.len() <= MAX_LINE);
        assert_eq!(line.len(), PREFIX.len() + groups * 8);
        let over = "y".repeat(groups * 3 + 1);
        let failure = remote_command(&over).unwrap_err();
        assert_eq!(failure.message, TOO_LONG);
        assert_eq!(failure.caller, CallerFailure::NotAvailable);
    }
}
