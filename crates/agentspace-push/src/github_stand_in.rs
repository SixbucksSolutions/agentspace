//! A stand-in for `agentspace-state`'s reader of a project's GitHub token (D182 L4), until #0490
//! (E1.10-T01-S04) merges.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! #0490 builds the real reader in `agentspace-state` (module `github.rs`, re-exported at its
//! root), with the signature and types the architect pinned for #0491: [`github_token`],
//! [`GithubToken`] and [`StateFailure`]. **This module MUST match that surface exactly**, so the
//! push and its tests change nothing but their `use` when the rebase onto #0490 deletes this file
//! and names `agentspace_state`'s in its place. Its [`github_token`] reads nothing and answers
//! `Ok(None)`: a project with no stored token, which gives the push its two lines.

use std::fmt;
use std::path::Path;
use zeroize::Zeroizing;

/// Why a project's GitHub token could not be read. Its `Display` is one sentence, naming no path
/// and no token. The push MUST NOT match a variant by name: every `Err` is treated alike, so a
/// variant added later breaks nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateFailure {
    /// The file exists and could not be read.
    Unreadable,
    /// The project name, the token or the file is not in agentspace's form.
    NotValid,
    /// The folder or the file is not owner-only (D17).
    NotOwnerOnly,
    /// The token could not be decrypted for this Windows user.
    NotDecrypted,
    /// Tokens are kept only on Windows.
    Unsupported,
    /// The folder or the file could not be written.
    Unwritable,
}

impl fmt::Display for StateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StateFailure::Unreadable => "The GitHub token file could not be read.",
            StateFailure::NotValid => {
                "The project name, the token or the GitHub token file is not in agentspace's form."
            }
            StateFailure::NotOwnerOnly => {
                "The GitHub token's folder or file is not owner-only, so it was not used."
            }
            StateFailure::NotDecrypted => {
                "The GitHub token could not be decrypted for this Windows user."
            }
            StateFailure::Unsupported => "GitHub tokens are kept only on Windows.",
            StateFailure::Unwritable => "The GitHub token file could not be written.",
        })
    }
}

impl std::error::Error for StateFailure {}

/// A project's decrypted GitHub token and when it was stored. It has no `Clone` and no `Display`,
/// its `Debug` shows the token as `<redacted>`, and its text is zeroed when dropped.
pub struct GithubToken {
    token: Zeroizing<String>,
    stored_at: i64,
}

impl GithubToken {
    /// A token and when it was stored, UTC Unix seconds; for tests and stand-ins.
    pub fn new(token: String, stored_at: i64) -> GithubToken {
        GithubToken {
            token: Zeroizing::new(token),
            stored_at,
        }
    }

    /// The token itself. It MUST NOT be printed, logged or passed as an argument (D181 G4, G5).
    pub fn token(&self) -> &str {
        &self.token
    }

    /// When it was stored, UTC Unix seconds.
    pub fn stored_at(&self) -> i64 {
        self.stored_at
    }
}

impl fmt::Debug for GithubToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "GithubToken {{ token: <redacted>, stored_at: {} }}",
            self.stored_at
        )
    }
}

/// The stand-in reader: no project has a token until #0490's reader replaces it, so it reads
/// nothing and answers `Ok(None)`.
pub fn github_token(_home: &Path, _project: &str) -> Result<Option<GithubToken>, StateFailure> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up token drawn only from characters `GithubToken { token: <redacted>, stored_at: 7 }`
    /// does not hold, so a check that the `Debug` holds none of them can fail.
    const PLANTED: &str = "github_pat_FAKE_DUMMY_QJVWXYZ_012345689_jlmpqvwxyzHJLMNPQUVWXYZ";

    #[test]
    fn debug_redacts_the_token_and_shows_when_it_was_stored() {
        let token = GithubToken::new(PLANTED.to_owned(), 7);
        let shown = format!("{token:?}");
        assert!(
            shown == "GithubToken { token: <redacted>, stored_at: 7 }",
            "The Debug is not the pinned redaction"
        );
        assert!(!shown.contains(PLANTED), "The Debug holds the token");
        // The planted token's own part, after its fixed prefix, shares no character with the
        // redaction, so a Debug that leaked any of it is seen.
        let own = &PLANTED["github_pat_".len()..];
        let leaked = own
            .chars()
            .filter(|&c| c != '_' && shown.contains(c))
            .count();
        assert_eq!(
            leaked, 0,
            "The Debug holds {leaked} of the token's characters"
        );
        assert!(token.token() == PLANTED, "token() gives the token back");
        assert_eq!(token.stored_at(), 7);
    }

    #[test]
    fn every_failure_is_one_sentence_naming_no_path() {
        for failure in [
            StateFailure::Unreadable,
            StateFailure::NotValid,
            StateFailure::NotOwnerOnly,
            StateFailure::NotDecrypted,
            StateFailure::Unsupported,
            StateFailure::Unwritable,
        ] {
            let text = failure.to_string();
            assert!(text.ends_with('.'), "{failure:?}");
            assert_eq!(text.matches(". ").count(), 0, "{failure:?}");
            assert!(!text.contains('\\') && !text.contains('/'), "{failure:?}");
        }
    }

    #[test]
    fn the_stand_in_reads_no_token() {
        let read = github_token(Path::new("/nonexistent-home"), "proj");
        assert!(matches!(read, Ok(None)));
    }
}
