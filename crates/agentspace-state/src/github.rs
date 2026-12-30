//! A project's GitHub token (docs/state.md, A project's GitHub token; D181 G4, D182 L4): the file
//! `%USERPROFILE%\.agentspace\github\<project>.json`, its one writer ([`store_github_token`]), its
//! one reader ([`github_token`]) and its removal ([`remove_github_token`]).
//!
//! RFC 2119 keywords in this module's comments, and the capitals are load-bearing.
//!
//! - **The token MUST NOT appear in `Debug`, in `Display`, in a [`StateFailure`] or in any file but
//!   the encrypted one.** [`GithubToken`] holds it in memory that zeroes itself when dropped.
//! - **The file holds the token encrypted with DPAPI for the Windows user alone**, with this
//!   module's entropy (`agentspace github token <project>`), and the folder and the file are
//!   owner-only by D17's rules. The DPAPI calls and the owner-only create are the Windows module's
//!   (`github_windows.rs`); every other part is here and portable.
//! - **Off Windows nothing is stored and nothing is read**: a file that exists is
//!   [`StateFailure::Unsupported`] (D8: a caller that is not Windows is not the contract's).

#![cfg_attr(
    all(not(windows), not(test)),
    expect(
        dead_code,
        reason = "What reads and writes the file is used on Windows alone, and tested on every system"
    )
)]

use serde::de::{self, DeserializeSeed, MapAccess, Visitor};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

use crate::unwritten::{Unwritten, system_code};

/// The file's `version`, compared as an integer.
const VERSION: u64 = 0;
/// The file's four members, each present exactly once, and no others.
const MEMBERS: [&str; 4] = ["version", "project", "stored_at", "token_dpapi_hex"];
/// What every fine-grained GitHub token starts with (D181 G2, G4).
const TOKEN_PREFIX: &str = "github_pat_";
/// A token's greatest length, in characters, the prefix included.
const TOKEN_MAX: usize = 255;
/// The DPAPI entropy's first part; the project follows it (state.md, A project's GitHub token).
const ENTROPY_PREFIX: &str = "agentspace github token ";
/// Where a DPAPI blob's `dwFlags` starts: after `dwVersion` (4 bytes), `guidProvider` (16),
/// `dwMasterKeyVersion` (4) and `guidMasterKey` (16).
const BLOB_FLAGS_AT: usize = 40;
/// `CRYPTPROTECT_LOCAL_MACHINE`: a blob any user of the computer can decrypt.
const LOCAL_MACHINE: u32 = 0x4;

/// Why a project's GitHub token could not be read, stored or removed (state.md, A project's
/// GitHub token). Its `Display` is one sentence in agentspace's own words, naming no path and no
/// token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateFailure {
    /// The file exists and could not be read.
    Unreadable,
    /// The project name is not in the contract's form, the token is not a fine-grained GitHub
    /// token, or the file is not in the form this module writes.
    NotValid,
    /// The github folder or the file is not owner-only (D17).
    NotOwnerOnly,
    /// The DPAPI blob is not one this Windows user's own DPAPI keys decrypt with this module's
    /// entropy, or it is machine-scoped.
    NotDecrypted,
    /// The folder or the file could not be written, or the file not deleted, and why.
    Unwritable(Unwritten),
    /// GitHub tokens are kept only on Windows.
    Unsupported,
}

impl fmt::Display for StateFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = match self {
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
            StateFailure::Unwritable(why) => {
                return write!(f, "The GitHub token file could not be written: {why}.");
            }
            StateFailure::Unsupported => "GitHub tokens are kept only on Windows.",
        };
        f.write_str(words)
    }
}

impl std::error::Error for StateFailure {}

/// A project's decrypted GitHub token and when it was stored. It is not `Clone`, and neither
/// `Debug` nor any other formatting shows the token: `Debug` prints
/// `GithubToken { token: <redacted>, stored_at: <the integer> }`, and there is no `Display`. The
/// token's text zeroes itself when dropped.
pub struct GithubToken {
    token: Zeroizing<String>,
    stored_at: i64,
}

impl GithubToken {
    /// A token and its stored time, UTC Unix seconds.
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

/// A project as the contract names it, `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`, which is also one
/// plain path component. No path is built from a name that fails it.
fn valid_project(project: &str) -> bool {
    let bytes = project.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes.iter().all(|b| plain(b) || *b == b'-')
        && bytes.first().is_some_and(plain)
        && bytes.last().is_some_and(plain)
}

/// Whether `text` has a fine-grained GitHub token's shape (D181 G4): `github_pat_`, then one or
/// more ASCII letters, digits and underscores, 255 characters at most in all. Nothing is trimmed.
pub fn is_github_token(text: &str) -> bool {
    let Some(rest) = text.strip_prefix(TOKEN_PREFIX) else {
        return false;
    };
    !rest.is_empty()
        && text.len() <= TOKEN_MAX
        && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The token file's path, `<home>\.agentspace\github\<project>.json`, where `home` is
/// `USERPROFILE` (`AGENTSPACE_STATE_DIR` never moves it). `None` for a project name that is not in
/// the contract's form.
pub fn github_token_path(home: &Path, project: &str) -> Option<PathBuf> {
    if !valid_project(project) {
        return None;
    }
    Some(github_dir(home).join(format!("{project}.json")))
}

/// `<home>\.agentspace\github`.
fn github_dir(home: &Path) -> PathBuf {
    home.join(".agentspace").join("github")
}

/// The DPAPI entropy for a project's token: the UTF-8 bytes of `agentspace github token `, then
/// the project.
fn entropy(project: &str) -> Vec<u8> {
    format!("{ENTROPY_PREFIX}{project}").into_bytes()
}

/// Whether a DPAPI blob is the user's alone: at least 44 bytes, and its `dwFlags`, at byte 40,
/// without `CRYPTPROTECT_LOCAL_MACHINE`. A blob any user of the computer could decrypt is refused.
pub(crate) fn user_scoped(blob: &[u8]) -> bool {
    let Some(flags) = blob.get(BLOB_FLAGS_AT..BLOB_FLAGS_AT + 4) else {
        return false;
    };
    let flags = u32::from_le_bytes([flags[0], flags[1], flags[2], flags[3]]);
    flags & LOCAL_MACHINE == 0
}

/// The file's one line, then LF: `{"version":0,"project":"<project>","stored_at":"<time>",
/// "token_dpapi_hex":"<lowercase hex>"}`. The project is one the contract's form allows and the
/// time is `format_time`'s, so neither needs escaping.
fn render(project: &str, stored_at: i64, blob: &[u8]) -> String {
    let hex = hex_of(blob);
    format!(
        "{{\"version\":{VERSION},\"project\":\"{project}\",\"stored_at\":\"{}\",\"token_dpapi_hex\":\"{hex}\"}}\n",
        crate::format_time(stored_at)
    )
}

/// The top-level object's members, every one in the order given, a repeated name included.
/// serde_json alone keeps a repeated name's last value, so the members are collected here and the
/// duplicates found by [`parse`] itself.
struct TopLevel;

impl<'de> DeserializeSeed<'de> for TopLevel {
    type Value = Vec<(String, Value)>;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for TopLevel {
    type Value = Vec<(String, Value)>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut members = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            members.push((key, map.next_value::<Value>()?));
        }
        Ok(members)
    }
}

/// `blob` as lowercase hex digits.
pub(crate) fn hex_of(blob: &[u8]) -> String {
    let mut hex = String::with_capacity(blob.len() * 2);
    for b in blob {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

/// An even number of hex digits, at least two, in either case, as bytes.
pub(crate) fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if digits.is_empty() || !digits.len().is_multiple_of(2) {
        return None;
    }
    let nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let (pairs, _) = digits.as_chunks::<2>();
    pairs
        .iter()
        .map(|&[high, low]| Some((nibble(high)? << 4) | nibble(low)?))
        .collect()
}

/// What the file holds once read: when the token was stored, and its DPAPI blob.
#[derive(Debug, PartialEq, Eq)]
struct Parsed {
    stored_at: i64,
    blob: Vec<u8>,
}

/// Reads the file's bytes, strictly (state.md, A project's GitHub token). `None` is
/// [`StateFailure::NotValid`].
/// - UTF-8, after an optional UTF-8 byte order mark; one JSON object, whitespace around it only.
/// - Exactly `version`, `project`, `stored_at` and `token_dpapi_hex`, each once and named exactly
///   so; a repeated name, and one that differs from another only in ASCII case, are refused.
/// - `version` the integer 0; `project` equal to `project`; `stored_at` a time `parse_time` reads;
///   `token_dpapi_hex` an even number of hex digits, at least two, in either case.
fn parse(bytes: &[u8], project: &str) -> Option<Parsed> {
    let members = members_of(bytes, &MEMBERS)?;
    let member = |name: &str| members.iter().find(|(n, _)| n == name).map(|(_, v)| v);

    if member("version")?.as_u64() != Some(VERSION) {
        return None;
    }
    if member("project")?.as_str() != Some(project) {
        return None;
    }
    let stored_at = crate::parse_time(member("stored_at")?.as_str()?)?;
    let blob = hex_bytes(member("token_dpapi_hex")?.as_str()?)?;
    Some(Parsed { stored_at, blob })
}

/// The members of the one JSON object `bytes` holds, as UTF-8 after an optional byte order mark and
/// with only whitespace around it, when they are exactly `names`, each once: a repeated name, and one
/// that differs from another only in ASCII case, are refused.
pub(crate) fn members_of(bytes: &[u8], names: &[&str]) -> Option<Vec<(String, Value)>> {
    let rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(rest).ok()?;
    let mut de = serde_json::Deserializer::from_str(text);
    let members = TopLevel.deserialize(&mut de).ok()?;
    de.end().ok()?;

    if members.len() != names.len() {
        return None;
    }
    let mut seen = HashSet::new();
    for (name, _) in &members {
        if !names.contains(&name.as_str()) || !seen.insert(name.to_ascii_lowercase()) {
            return None;
        }
    }
    Some(members)
}

/// Reads a project's GitHub token (D182 L4; state.md, A project's GitHub token). `home` is
/// `USERPROFILE`.
/// - **A project name not in the contract's form:** [`StateFailure::NotValid`], and no path is
///   built from it.
/// - **The file, or its github folder, missing:** `Ok(None)`, on every system.
/// - **Off Windows, a file that exists:** [`StateFailure::Unsupported`].
/// - **On Windows:** the folder and the file MUST each be owner-only (D17), else
///   [`StateFailure::NotOwnerOnly`]; a file that cannot be read is [`StateFailure::Unreadable`];
///   the JSON MUST be valid, else [`StateFailure::NotValid`]; the blob MUST be the user's alone
///   and MUST decrypt for this user with the project's entropy, else
///   [`StateFailure::NotDecrypted`]; the plaintext MUST be the UTF-8 of a token that
///   [`is_github_token`] accepts, else [`StateFailure::NotValid`].
pub fn github_token(home: &Path, project: &str) -> Result<Option<GithubToken>, StateFailure> {
    let path = github_token_path(home, project).ok_or(StateFailure::NotValid)?;
    match crate::present::settled(&path, || std::fs::symlink_metadata(&path)) {
        Ok(_) => {}
        Err(e) if missing(&e) => return Ok(None),
        Err(_) => return Err(StateFailure::Unreadable),
    }
    read_existing(&path, project)
}

/// Whether an error says the file, or a folder on its way, is not there.
pub(crate) fn missing(e: &io::Error) -> bool {
    // A file in place of the github folder makes Windows answer "path not found" and Unix
    // "not a directory"; neither is a token file that exists.
    e.kind() == io::ErrorKind::NotFound || e.kind() == io::ErrorKind::NotADirectory
}

#[cfg(not(windows))]
fn read_existing(_path: &Path, _project: &str) -> Result<Option<GithubToken>, StateFailure> {
    Err(StateFailure::Unsupported)
}

#[cfg(windows)]
fn read_existing(path: &Path, project: &str) -> Result<Option<GithubToken>, StateFailure> {
    use crate::github_windows as win;

    // D17: the folder and the file, each owner-only, a link never followed.
    let folder = path.parent().ok_or(StateFailure::Unreadable)?;
    if !win::owner_only(folder) || !win::owner_only(path) {
        return Err(StateFailure::NotOwnerOnly);
    }
    let bytes = crate::read_state(path).map_err(|_| StateFailure::Unreadable)?;
    let parsed = parse(&bytes, project).ok_or(StateFailure::NotValid)?;
    // A machine-scoped blob is refused before it is decrypted.
    if !user_scoped(&parsed.blob) {
        return Err(StateFailure::NotDecrypted);
    }
    let plain =
        win::unprotect(&parsed.blob, &entropy(project)).ok_or(StateFailure::NotDecrypted)?;
    let text = std::str::from_utf8(&plain).map_err(|_| StateFailure::NotValid)?;
    if !is_github_token(text) {
        return Err(StateFailure::NotValid);
    }
    Ok(Some(GithubToken::new(text.to_string(), parsed.stored_at)))
}

/// Stores a project's GitHub token (D181 G4; state.md, A project's GitHub token), with `stored_at`
/// in UTC Unix seconds. The project name is checked first, then the token's shape
/// ([`is_github_token`]), each [`StateFailure::NotValid`]; then, off Windows,
/// [`StateFailure::Unsupported`], and nothing is written.
///
/// On Windows the token is encrypted with DPAPI for the user (`CryptProtectData`, the project's
/// entropy, `CRYPTPROTECT_UI_FORBIDDEN`); `<home>\.agentspace` is made when missing; the github
/// folder is made owner-only in its create call when missing, and an existing one that is not
/// owner-only is refused with [`StateFailure::NotOwnerOnly`] and never repaired; the file is
/// written through a temporary file in the same folder, made owner-only in its create call, then
/// replaced atomically. A failure to write is [`StateFailure::Unwritable`] with the step and the
/// system's error number, and leaves no temporary file. The token is never written in plain text.
pub fn store_github_token(
    home: &Path,
    project: &str,
    token: &str,
    stored_at: i64,
) -> Result<(), StateFailure> {
    let path = github_token_path(home, project).ok_or(StateFailure::NotValid)?;
    if !is_github_token(token) {
        return Err(StateFailure::NotValid);
    }
    store_checked(home, &path, project, token, stored_at)
}

#[cfg(not(windows))]
fn store_checked(
    _home: &Path,
    _path: &Path,
    _project: &str,
    _token: &str,
    _stored_at: i64,
) -> Result<(), StateFailure> {
    Err(StateFailure::Unsupported)
}

/// The failure of a folder that could not be made, or not looked at.
#[cfg(windows)]
fn cannot_make_folder(e: &io::Error) -> StateFailure {
    StateFailure::Unwritable(Unwritten::CannotMakeFolder(system_code(e)))
}

#[cfg(windows)]
fn store_checked(
    home: &Path,
    path: &Path,
    project: &str,
    token: &str,
    stored_at: i64,
) -> Result<(), StateFailure> {
    use crate::github_windows as win;

    let blob = win::protect(token.as_bytes(), &entropy(project))
        .map_err(|e| StateFailure::Unwritable(Unwritten::CannotEncrypt(system_code(&e))))?;

    let agentspace = home.join(".agentspace");
    match std::fs::create_dir(&agentspace) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && agentspace.is_dir() => {}
        Err(e) => return Err(cannot_make_folder(&e)),
    }

    let folder = github_dir(home);
    match std::fs::symlink_metadata(&folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match win::create_owner_only_dir(&folder) {
                Ok(()) => {}
                // Made by another process between the look and the create: checked as found.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(cannot_make_folder(&e)),
            }
        }
        Err(e) => return Err(cannot_make_folder(&e)),
        Ok(_) => {}
    }
    // Never repaired: a folder that is not owner-only is refused.
    if !win::owner_only(&folder) {
        return Err(StateFailure::NotOwnerOnly);
    }

    let line = render(project, stored_at, &blob);
    crate::atomic::write_atomically_creating(path, line.as_bytes(), &win::create_owner_only_file)
        .map_err(|why| StateFailure::Unwritable(why.into()))
}

/// Deletes a project's GitHub token file, on every system: `Ok(true)` when a file was deleted,
/// `Ok(false)` when there was none. A project name not in the contract's form is
/// [`StateFailure::NotValid`]; a file that could not be deleted, [`StateFailure::Unwritable`].
pub fn remove_github_token(home: &Path, project: &str) -> Result<bool, StateFailure> {
    let path = github_token_path(home, project).ok_or(StateFailure::NotValid)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if missing(&e) => Ok(false),
        Err(e) => Err(StateFailure::Unwritable(Unwritten::CannotDelete(
            system_code(&e),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This module's `assert_eq!`, in place of the standard one, which prints both values on a
    /// mismatch: a `Debug` text or a path holding a made-up token would then reach a run's log under
    /// a plant. This one compares the same way and reports a mismatch by its message alone.
    macro_rules! assert_eq {
        ($left:expr, $right:expr $(,)?) => {{
            let (left, right) = (&$left, &$right);
            assert!(*left == *right, "Two values differ; neither is shown");
        }};
        ($left:expr, $right:expr, $($message:tt)+) => {{
            let (left, right) = (&$left, &$right);
            assert!(*left == *right, $($message)+);
        }};
    }

    const TOKEN: &str = "github_pat_11S04TESTMARKERxxxxxxxxxxxxxxxxxxxxxxxx";

    fn file(project: &str, stored_at: &str, hex: &str) -> String {
        format!(
            "{{\"version\":0,\"project\":\"{project}\",\"stored_at\":\"{stored_at}\",\"token_dpapi_hex\":\"{hex}\"}}\n"
        )
    }

    #[test]
    fn the_shape_is_the_prefix_then_letters_digits_and_underscores() {
        assert!(is_github_token(TOKEN));
        assert!(is_github_token("github_pat_x"));
        assert!(is_github_token("github_pat__"));
        let longest = format!("github_pat_{}", "a".repeat(TOKEN_MAX - TOKEN_PREFIX.len()));
        assert!(is_github_token(&longest));
        let too_long = format!("{longest}a");
        assert!(!is_github_token(&too_long));
        for bad in [
            "",
            "github_pat_",
            "ghp_abc",
            "GITHUB_PAT_abc",
            " github_pat_abc",
            "github_pat_abc ",
            "github_pat_abc\n",
            "github_pat_abc\r",
            "github_pat_a-b",
            "github_pat_a.b",
            "github_pat_\u{e9}",
            "xgithub_pat_abc",
        ] {
            assert!(!is_github_token(bad), "case {:?} accepted", bad.len());
        }
    }

    #[test]
    fn only_a_contract_project_name_makes_a_path() {
        let home = Path::new("home");
        assert_eq!(
            github_token_path(home, "agentspace"),
            Some(
                home.join(".agentspace")
                    .join("github")
                    .join("agentspace.json")
            )
        );
        assert!(github_token_path(home, "a").is_some());
        assert!(github_token_path(home, &"a".repeat(32)).is_some());
        assert!(github_token_path(home, "a-1").is_some());
        for bad in [
            "",
            "-a",
            "a-",
            "A",
            "a_b",
            "a.b",
            "..",
            "a/b",
            "a\\b",
            "a b",
            &"a".repeat(33),
        ] {
            assert_eq!(github_token_path(home, bad), None, "{bad:?}");
            assert_eq!(github_token(home, bad).err(), Some(StateFailure::NotValid));
            assert_eq!(
                store_github_token(home, bad, TOKEN, 0).err(),
                Some(StateFailure::NotValid)
            );
            assert_eq!(
                remove_github_token(home, bad).err(),
                Some(StateFailure::NotValid)
            );
        }
    }

    #[test]
    fn debug_never_shows_the_token() {
        let t = GithubToken::new(TOKEN.to_string(), 1_765_929_600);
        let shown = format!("{t:?}");
        assert_eq!(
            shown,
            "GithubToken { token: <redacted>, stored_at: 1765929600 }"
        );
        assert!(!shown.contains("github_pat_"));
        assert_eq!(format!("{t:#?}"), shown);
        assert_eq!(t.token(), TOKEN);
        assert_eq!(t.stored_at(), 1_765_929_600);
    }

    #[test]
    fn every_failure_reads_as_one_sentence_with_no_path_or_token() {
        for f in [
            StateFailure::Unreadable,
            StateFailure::NotValid,
            StateFailure::NotOwnerOnly,
            StateFailure::NotDecrypted,
            StateFailure::Unwritable(Unwritten::CannotEncrypt(Some(5))),
            StateFailure::Unwritable(Unwritten::CannotDelete(None)),
            StateFailure::Unsupported,
        ] {
            let text = f.to_string();
            assert!(text.starts_with(|c: char| c.is_ascii_uppercase()), "{f:?}");
            assert!(text.ends_with('.'), "{f:?}");
            assert_eq!(text.matches(". ").count(), 0, "{f:?}");
            assert!(!text.contains('\\') && !text.contains('/'), "{f:?}");
            assert!(!text.contains("github_pat_"), "{f:?}");
        }
    }

    #[test]
    fn the_written_line_is_exactly_the_form_and_reads_back() {
        let blob: Vec<u8> = (0u8..=255).collect();
        let line = render("agentspace", 1_765_929_600, &blob);
        assert!(line.ends_with("}\n") && line.matches('\n').count() == 1);
        assert!(line.starts_with(
            "{\"version\":0,\"project\":\"agentspace\",\"stored_at\":\"2025-12-17T00:00:00Z\",\"token_dpapi_hex\":\"000102"
        ));
        assert!(line.contains("fdfeff\"}"));
        assert_eq!(
            parse(line.as_bytes(), "agentspace"),
            Some(Parsed {
                stored_at: 1_765_929_600,
                blob
            })
        );
    }

    #[test]
    fn the_reader_takes_a_mark_either_case_and_whitespace() {
        let ok = Some(Parsed {
            stored_at: 0,
            blob: vec![0xAB, 0x01],
        });
        let base = file("p", "1970-01-01T00:00:00Z", "ab01");
        assert_eq!(parse(base.as_bytes(), "p"), ok);
        assert_eq!(
            parse(file("p", "1970-01-01T00:00:00Z", "AB01").as_bytes(), "p"),
            ok
        );
        let marked = [&[0xEF, 0xBB, 0xBF][..], base.as_bytes()].concat();
        assert_eq!(parse(&marked, "p"), ok);
        let spaced = format!("  \r\n{}\r\n  ", base.trim_end());
        assert_eq!(parse(spaced.as_bytes(), "p"), ok);
        let reordered = "{\"token_dpapi_hex\":\"ab01\",\"stored_at\":\"1970-01-01T00:00:00Z\",\"project\":\"p\",\"version\":0}";
        assert_eq!(parse(reordered.as_bytes(), "p"), ok);
    }

    #[test]
    fn the_reader_refuses_anything_else() {
        let t = "1970-01-01T00:00:00Z";
        let cases: Vec<(String, &str)> = vec![
            (file("q", t, "ab"), "another project"),
            (
                file("p", "1970-01-01T00:00:00", "ab"),
                "a time not in the form",
            ),
            (
                file("p", "1970-02-30T00:00:00Z", "ab"),
                "a day the month lacks",
            ),
            (file("p", t, ""), "no hex"),
            (file("p", t, "abc"), "an odd count"),
            (file("p", t, "zz"), "not hex"),
            (file("p", t, "ab cd"), "a space"),
            (
                format!(
                    "{{\"version\":1,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\"}}"
                ),
                "version 1",
            ),
            (
                format!(
                    "{{\"version\":0.0,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\"}}"
                ),
                "version 0.0",
            ),
            (
                format!(
                    "{{\"version\":\"0\",\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\"}}"
                ),
                "version a string",
            ),
            (
                format!(
                    "{{\"version\":-0,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\"}}"
                ),
                "version -0",
            ),
            (
                format!("{{\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\"}}"),
                "a member missing",
            ),
            (
                format!(
                    "{{\"version\":0,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\",\"x\":1}}"
                ),
                "a member more",
            ),
            (
                format!(
                    "{{\"version\":0,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\",\"version\":0}}"
                ),
                "a member twice",
            ),
            (
                format!(
                    "{{\"version\":0,\"project\":\"p\",\"stored_at\":\"{t}\",\"Token_dpapi_hex\":\"ab\"}}"
                ),
                "a member in another case",
            ),
            (
                format!(
                    "{{\"version\":0,\"project\":\"p\",\"stored_at\":\"{t}\",\"token_dpapi_hex\":\"ab\",\"VERSION\":0}}"
                ),
                "a member twice in two cases",
            ),
            (format!("[{}]", file("p", t, "ab").trim_end()), "an array"),
            (format!("{}{{}}", file("p", t, "ab")), "two values"),
            (String::new(), "empty"),
        ];
        for (text, why) in &cases {
            assert_eq!(parse(text.as_bytes(), "p"), None, "{why}");
        }
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(file("p", t, "ab").encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(parse(&utf16, "p"), None, "UTF-16");
        let two_marks = [
            &[0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF][..],
            file("p", t, "ab").as_bytes(),
        ]
        .concat();
        assert_eq!(parse(&two_marks, "p"), None, "two marks");
    }

    /// The schema's samples (schemas/state/samples, and its invalid folder): the reader takes every
    /// valid one and refuses every invalid one, so it is never looser than the schema.
    #[test]
    fn the_reader_agrees_with_the_schemas_samples() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples");
        let mut seen = (0, 0);
        for (dir, valid) in [(samples.clone(), true), (samples.join("invalid"), false)] {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                if !name.starts_with("github-token.state.") {
                    continue;
                }
                let bytes = std::fs::read(dir.join(&name)).unwrap();
                assert_eq!(parse(&bytes, "agentspace").is_some(), valid, "{name}");
                if valid {
                    seen.0 += 1;
                } else {
                    seen.1 += 1;
                }
            }
        }
        assert!(seen.0 >= 1 && seen.1 >= 10, "Samples found: {seen:?}");
    }

    #[test]
    fn a_machine_scoped_or_short_blob_is_not_the_users() {
        let mut blob = vec![0u8; 44];
        assert!(user_scoped(&blob));
        blob[40] = 0x01; // CRYPTPROTECT_UI_FORBIDDEN, the user's own
        assert!(user_scoped(&blob));
        blob[40] = 0x04;
        assert!(!user_scoped(&blob));
        blob[40] = 0x05;
        assert!(!user_scoped(&blob));
        blob[40] = 0;
        blob[41] = 0x04; // A higher byte of the flags, not the machine bit
        assert!(user_scoped(&blob));
        assert!(!user_scoped(&[0u8; 43]));
        assert!(!user_scoped(&[]));
    }

    #[test]
    fn the_entropy_names_the_project() {
        assert_eq!(entropy("agentspace"), b"agentspace github token agentspace");
    }

    #[test]
    fn a_missing_file_or_folder_is_none_on_every_system() {
        let home = tempfile::tempdir().unwrap();
        assert!(matches!(github_token(home.path(), "p"), Ok(None)));
        std::fs::create_dir_all(home.path().join(".agentspace").join("github")).unwrap();
        assert!(matches!(github_token(home.path(), "p"), Ok(None)));
        assert_eq!(remove_github_token(home.path(), "p"), Ok(false));
    }

    #[test]
    fn a_token_that_is_being_replaced_is_never_no_token() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".agentspace").join("github");
        std::fs::create_dir_all(&folder).unwrap();
        let temporary = "p.json.0123456789abcdef0123456789abcdef.tmp";
        std::fs::write(folder.join(temporary), b"x").unwrap();
        assert!(matches!(
            github_token(home.path(), "p"),
            Err(StateFailure::Unreadable)
        ));
    }

    #[test]
    fn a_file_in_place_of_the_folder_is_no_token() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".agentspace")).unwrap();
        std::fs::write(home.path().join(".agentspace").join("github"), b"x").unwrap();
        assert!(matches!(github_token(home.path(), "p"), Ok(None)));
        assert_eq!(remove_github_token(home.path(), "p"), Ok(false));
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_an_existing_file_is_unsupported_and_nothing_is_stored() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(".agentspace").join("github");
        assert_eq!(
            store_github_token(home.path(), "p", TOKEN, 0),
            Err(StateFailure::Unsupported)
        );
        assert!(!home.path().join(".agentspace").exists(), "Nothing written");
        assert_eq!(
            store_github_token(home.path(), "p", "ghp_x", 0),
            Err(StateFailure::NotValid),
            "The shape is checked before the system"
        );
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p.json"), file("p", "1970-01-01T00:00:00Z", "ab")).unwrap();
        assert_eq!(
            github_token(home.path(), "p").err(),
            Some(StateFailure::Unsupported)
        );
        assert_eq!(remove_github_token(home.path(), "p"), Ok(true));
        assert!(!dir.join("p.json").exists());
        assert_eq!(remove_github_token(home.path(), "p"), Ok(false));
    }
}
