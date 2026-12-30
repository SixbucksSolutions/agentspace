//! The laptop's Tailscale client (docs/state.md, The Tailscale client; D208 S11): the file
//! `%USERPROFILE%\.agentspace\tailscale-client.json`, its one writer ([`store_tailscale_client`]), its
//! one reader ([`tailscale_client`]) and its removal ([`remove_tailscale_client`]).
//!
//! RFC 2119 keywords in this module's comments, and the capitals are load-bearing.
//!
//! - **The secret MUST NOT appear in `Debug`, in `Display`, in a [`TailscaleFailure`] or in any file
//!   but the encrypted one.** [`TailscaleClient`] holds it in memory that zeroes itself when dropped.
//! - **It is kept as a project's GitHub token is** (`github.rs`), with an entropy of its own, so that
//!   neither file's blob decrypts as the other's. There is one for the laptop, so nothing names a
//!   project, and the file alone is owner-only: it stands in the agentspace folder itself.
//! - **Off Windows nothing is stored and nothing is read**: a file that exists is
//!   [`TailscaleFailure::Unsupported`].

#![cfg_attr(
    not(windows),
    expect(
        dead_code,
        unused_imports,
        reason = "What reads and writes the file is used on Windows alone, and tested on every system"
    )
)]

use std::fmt;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::github::{hex_bytes, hex_of, members_of, missing, user_scoped};
use crate::unwritten::{Unwritten, system_code};

/// The file's `version`, compared as an integer.
const VERSION: u64 = 0;
/// The file's three members, each present exactly once, and no others.
const MEMBERS: [&str; 3] = ["version", "stored_at", "secret_dpapi_hex"];
/// What every client's secret starts with.
const SECRET_PREFIX: &str = "tskey-client-";
/// The greatest length of the client's ID in a secret.
const ID_MAX: usize = 64;
/// The greatest length of what follows the ID and its hyphen.
const REST_MAX: usize = 128;
/// The DPAPI entropy.
const ENTROPY: &[u8] = b"agentspace tailscale client";

/// Why the Tailscale client could not be read, stored or removed. Its `Display` is one sentence in
/// agentspace's own words, naming no path and no secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailscaleFailure {
    /// The file exists and could not be read.
    Unreadable,
    /// The secret is not a client's, or the file is not in the form this module writes.
    NotValid,
    /// The file is not owner-only (D17), or is a link.
    NotOwnerOnly,
    /// The DPAPI blob is not one this Windows user's own keys decrypt with this module's entropy, or
    /// it is machine-scoped.
    NotDecrypted,
    /// The file could not be written or deleted, and why.
    Unwritable(Unwritten),
    /// A client is kept only on Windows.
    Unsupported,
}

impl fmt::Display for TailscaleFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = match self {
            TailscaleFailure::Unreadable => "The Tailscale client's file could not be read.",
            TailscaleFailure::NotValid => {
                "The Tailscale client's secret or its file is not in agentspace's form."
            }
            TailscaleFailure::NotOwnerOnly => {
                "The Tailscale client's file is not owner-only, so it was not used."
            }
            TailscaleFailure::NotDecrypted => {
                "The Tailscale client could not be decrypted for this Windows user."
            }
            TailscaleFailure::Unwritable(why) => {
                return write!(
                    f,
                    "The Tailscale client's file could not be written: {why}."
                );
            }
            TailscaleFailure::Unsupported => "Tailscale clients are kept only on Windows.",
        };
        f.write_str(words)
    }
}

impl std::error::Error for TailscaleFailure {}

/// The stored client, decrypted, and when it was stored. It is not `Clone`, and no formatting shows
/// the secret or the client's ID: `Debug` prints `TailscaleClient { secret: <redacted>, stored_at:
/// <the integer> }`, and there is no `Display`. The secret's text zeroes itself when dropped.
pub struct TailscaleClient {
    secret: Zeroizing<String>,
    stored_at: i64,
}

impl TailscaleClient {
    /// The client whose secret is `secret`, stored at `stored_at`, UTC Unix seconds. `None` for a text
    /// that [`is_tailscale_client_secret`] refuses, so that every client there is has the form.
    pub fn new(secret: Zeroizing<String>, stored_at: i64) -> Option<TailscaleClient> {
        is_tailscale_client_secret(&secret).then_some(TailscaleClient { secret, stored_at })
    }

    /// The secret itself. It MUST NOT be printed, logged, passed as an argument, put in an environment
    /// or sent to a host.
    pub fn secret(&self) -> &str {
        &self.secret
    }

    /// The client's ID, which is a part of the secret. The same holds for it.
    pub fn id(&self) -> &str {
        parts(&self.secret).map_or("", |(id, _)| id)
    }

    /// When it was stored, UTC Unix seconds.
    pub fn stored_at(&self) -> i64 {
        self.stored_at
    }
}

impl fmt::Debug for TailscaleClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TailscaleClient {{ secret: <redacted>, stored_at: {} }}",
            self.stored_at
        )
    }
}

/// The client's ID in `text` and what follows it, by the hyphen between them.
fn parts(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix(SECRET_PREFIX)?.split_once('-')
}

/// Whether `text` has the form of a client's secret: `tskey-client-`, then 1 to 64 ASCII letters and
/// digits, a hyphen, and 1 to 128 ASCII letters, digits and hyphens. Nothing is trimmed. **So it holds
/// nothing that a quoted value, a form body or a line can be changed by.**
pub fn is_tailscale_client_secret(text: &str) -> bool {
    parts(text).is_some_and(|(id, rest)| {
        (1..=ID_MAX).contains(&id.len())
            && id.bytes().all(|b| b.is_ascii_alphanumeric())
            && (1..=REST_MAX).contains(&rest.len())
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// The file's path, `<home>\.agentspace\tailscale-client.json`, where `home` is `USERPROFILE`
/// (`AGENTSPACE_STATE_DIR` never moves it).
pub fn tailscale_client_path(home: &Path) -> PathBuf {
    home.join(".agentspace").join("tailscale-client.json")
}

/// The file's one line, then LF.
fn render(stored_at: i64, blob: &[u8]) -> String {
    format!(
        "{{\"version\":{VERSION},\"stored_at\":\"{}\",\"secret_dpapi_hex\":\"{}\"}}\n",
        crate::format_time(stored_at),
        hex_of(blob)
    )
}

/// What the file holds once read: when the client was stored, and its DPAPI blob. Strict, as the
/// GitHub token's reader is. `None` is [`TailscaleFailure::NotValid`].
fn parse(bytes: &[u8]) -> Option<(i64, Vec<u8>)> {
    let members = members_of(bytes, &MEMBERS)?;
    let member = |name: &str| members.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    if member("version")?.as_u64() != Some(VERSION) {
        return None;
    }
    let stored_at = crate::parse_time(member("stored_at")?.as_str()?)?;
    Some((stored_at, hex_bytes(member("secret_dpapi_hex")?.as_str()?)?))
}

/// Reads the stored client (state.md, The Tailscale client). `home` is `USERPROFILE`. A missing file is
/// `Ok(None)` on every system; off Windows a file that exists is [`TailscaleFailure::Unsupported`]. On
/// Windows the file MUST be owner-only and no link, then readable, then in the form, then a blob that is
/// the user's alone and decrypts, then a client's secret, each with its own failure.
pub fn tailscale_client(home: &Path) -> Result<Option<TailscaleClient>, TailscaleFailure> {
    let path = tailscale_client_path(home);
    match crate::present::settled(&path, || std::fs::symlink_metadata(&path)) {
        Ok(_) => read_existing(&path).map(Some),
        Err(e) if missing(&e) => Ok(None),
        Err(_) => Err(TailscaleFailure::Unreadable),
    }
}

#[cfg(not(windows))]
fn read_existing(_path: &Path) -> Result<TailscaleClient, TailscaleFailure> {
    Err(TailscaleFailure::Unsupported)
}

#[cfg(windows)]
fn read_existing(path: &Path) -> Result<TailscaleClient, TailscaleFailure> {
    use crate::github_windows as win;

    if !win::owner_only(path) {
        return Err(TailscaleFailure::NotOwnerOnly);
    }
    let bytes = crate::read_state(path).map_err(|_| TailscaleFailure::Unreadable)?;
    let (stored_at, blob) = parse(&bytes).ok_or(TailscaleFailure::NotValid)?;
    // A machine-scoped blob is refused before it is decrypted.
    if !user_scoped(&blob) {
        return Err(TailscaleFailure::NotDecrypted);
    }
    let plain = win::unprotect(&blob, ENTROPY).ok_or(TailscaleFailure::NotDecrypted)?;
    let text = std::str::from_utf8(&plain).map_err(|_| TailscaleFailure::NotValid)?;
    TailscaleClient::new(Zeroizing::new(text.to_string()), stored_at)
        .ok_or(TailscaleFailure::NotValid)
}

/// Stores `secret` as the laptop's one client, over any that is there, with `stored_at` in UTC Unix
/// seconds. A secret not of the form is [`TailscaleFailure::NotValid`]; then, off Windows,
/// [`TailscaleFailure::Unsupported`], and nothing is written.
///
/// On Windows it is encrypted with DPAPI for the user, and written through a temporary file beside the
/// file, made owner-only in its create call and then moved over it. A failure is
/// [`TailscaleFailure::Unwritable`] with the step and the system's error number, and leaves no temporary
/// file. The secret is never written in plain text.
pub fn store_tailscale_client(
    home: &Path,
    secret: &str,
    stored_at: i64,
) -> Result<(), TailscaleFailure> {
    if !is_tailscale_client_secret(secret) {
        return Err(TailscaleFailure::NotValid);
    }
    store_checked(home, secret, stored_at)
}

#[cfg(not(windows))]
fn store_checked(_home: &Path, _secret: &str, _stored_at: i64) -> Result<(), TailscaleFailure> {
    Err(TailscaleFailure::Unsupported)
}

#[cfg(windows)]
fn store_checked(home: &Path, secret: &str, stored_at: i64) -> Result<(), TailscaleFailure> {
    use crate::github_windows as win;

    let blob = win::protect(secret.as_bytes(), ENTROPY)
        .map_err(|e| TailscaleFailure::Unwritable(Unwritten::CannotEncrypt(system_code(&e))))?;
    let agentspace = home.join(".agentspace");
    match std::fs::create_dir(&agentspace) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && agentspace.is_dir() => {}
        Err(e) => {
            let why = Unwritten::CannotMakeFolder(system_code(&e));
            return Err(TailscaleFailure::Unwritable(why));
        }
    }
    crate::atomic::write_atomically_creating(
        &tailscale_client_path(home),
        render(stored_at, &blob).as_bytes(),
        &win::create_owner_only_file,
    )
    .map_err(|why| TailscaleFailure::Unwritable(why.into()))
}

/// Deletes the stored client's file, on every system: `Ok(true)` when one was deleted, `Ok(false)` when
/// there was none.
pub fn remove_tailscale_client(home: &Path) -> Result<bool, TailscaleFailure> {
    match std::fs::remove_file(tailscale_client_path(home)) {
        Ok(()) => Ok(true),
        Err(e) if missing(&e) => Ok(false),
        Err(e) => Err(TailscaleFailure::Unwritable(Unwritten::CannotDelete(
            system_code(&e),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "tskey-client-kT02S08TESTMARKER-secretT02S08xxxxxxxxxxxxxxxx";
    const AT: &str = "1970-01-01T00:00:00Z";

    #[test]
    fn the_secrets_form_is_the_prefix_an_id_a_hyphen_and_the_rest() {
        let longest = format!("tskey-client-{}-{}", "a".repeat(64), "b".repeat(128));
        for good in [SECRET, "tskey-client-a-b", "tskey-client-a-b-c", &longest] {
            assert!(
                is_tailscale_client_secret(good),
                "One of {} was refused",
                good.len()
            );
        }
        let (long_id, long_rest) = (
            format!("tskey-client-{}-b", "a".repeat(65)),
            format!("tskey-client-a-{}", "b".repeat(129)),
        );
        for (n, bad) in [
            "",
            "tskey-client-",
            "tskey-client-a",
            "tskey-client-a-",
            "tskey-client--b",
            "tskey-auth-a-b",
            "tskey-api-a-b",
            "TSKEY-client-a-b",
            " tskey-client-a-b",
            "tskey-client-a-b ",
            "tskey-client-a-b\n",
            "tskey-client-a-b\r",
            "tskey-client-a-b\"",
            "tskey-client-a-b\\",
            "tskey-client-a-b&c=d",
            "tskey-client-a-b?preauthorized=false",
            "tskey-client-a_a-b",
            "tskey-client-a-\u{e9}",
            &long_id,
            &long_rest,
        ]
        .into_iter()
        .enumerate()
        {
            assert!(!is_tailscale_client_secret(bad), "Case {n} was accepted");
            assert!(TailscaleClient::new(Zeroizing::new(bad.to_string()), 0).is_none());
        }
    }

    #[test]
    fn a_client_gives_its_id_and_its_debug_shows_neither() {
        let client = TailscaleClient::new(Zeroizing::new(SECRET.to_string()), 7).unwrap();
        assert!(client.id() == "kT02S08TESTMARKER" && client.secret() == SECRET);
        assert_eq!(client.stored_at(), 7);
        let shown = format!("{client:?}{client:#?}");
        let once = "TailscaleClient { secret: <redacted>, stored_at: 7 }";
        assert!(
            shown == format!("{once}{once}"),
            "Its Debug text is another"
        );
    }

    #[test]
    fn every_failure_reads_as_one_sentence_with_no_path() {
        for f in [
            TailscaleFailure::Unreadable,
            TailscaleFailure::NotValid,
            TailscaleFailure::NotOwnerOnly,
            TailscaleFailure::NotDecrypted,
            TailscaleFailure::Unwritable(Unwritten::CannotEncrypt(Some(5))),
            TailscaleFailure::Unwritable(Unwritten::CannotDelete(None)),
            TailscaleFailure::Unsupported,
        ] {
            let text = f.to_string();
            assert!(
                text.starts_with('T') && text.ends_with('.') && !text.contains(". "),
                "{f:?}"
            );
            assert!(
                !text.contains(['\\', '/']) && !text.contains("tskey"),
                "{f:?}"
            );
        }
    }

    #[test]
    fn the_written_line_is_exactly_the_form_and_reads_back() {
        let line = render(1_765_929_600, &[0, 1, 0xfe]);
        assert_eq!(
            line,
            "{\"version\":0,\"stored_at\":\"2025-12-17T00:00:00Z\",\"secret_dpapi_hex\":\"0001fe\"}\n"
        );
        assert_eq!(
            parse(line.as_bytes()),
            Some((1_765_929_600, vec![0, 1, 0xfe]))
        );
    }

    #[test]
    fn the_reader_refuses_anything_else() {
        let ok = format!("{{\"version\":0,\"stored_at\":\"{AT}\",\"secret_dpapi_hex\":\"ab\"}}");
        assert!(parse(ok.as_bytes()).is_some());
        for (from, to) in [
            ("\"version\":0", "\"version\":1"),
            ("\"version\":0", "\"version\":\"0\""),
            ("\"version\":0", "\"version\":0.0"),
            ("\"version\":0,", ""),
            ("\"version\":0", "\"version\":0,\"version\":0"),
            ("\"version\":0", "\"version\":0,\"project\":\"p\""),
            ("secret_dpapi_hex", "Secret_dpapi_hex"),
            ("secret_dpapi_hex", "token_dpapi_hex"),
            (AT, "1970-02-30T00:00:00Z"),
            ("\"ab\"", "\"\""),
            ("\"ab\"", "\"abc\""),
            ("\"ab\"", "\"zz\""),
            ("}", "}{}"),
        ] {
            assert!(
                parse(ok.replacen(from, to, 1).as_bytes()).is_none(),
                "{from} as {to}"
            );
        }
    }

    /// The schema's samples: the reader takes every valid one and refuses every invalid one, so it is
    /// never looser than the schema.
    #[test]
    fn the_reader_agrees_with_the_schemas_samples() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples");
        let mut seen = [0, 0];
        for (dir, valid) in [(samples.clone(), true), (samples.join("invalid"), false)] {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                if name.starts_with("tailscale-client.state.") {
                    let bytes = std::fs::read(dir.join(&name)).unwrap();
                    assert_eq!(parse(&bytes).is_some(), valid, "{name}");
                    seen[usize::from(!valid)] += 1;
                }
            }
        }
        assert!(seen[0] >= 1 && seen[1] >= 5, "Samples found: {seen:?}");
    }

    #[test]
    fn a_missing_file_is_no_client_and_a_removal_says_so() {
        let home = tempfile::tempdir().unwrap();
        assert!(matches!(tailscale_client(home.path()), Ok(None)));
        assert_eq!(remove_tailscale_client(home.path()), Ok(false));
        std::fs::create_dir(home.path().join(".agentspace")).unwrap();
        let path = tailscale_client_path(home.path());
        assert!(path.ends_with(Path::new(".agentspace").join("tailscale-client.json")));
        std::fs::write(&path, b"x").unwrap();
        assert_eq!(remove_tailscale_client(home.path()), Ok(true));
        assert!(!path.exists());
    }

    #[test]
    fn a_client_that_is_being_replaced_is_never_no_client() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join(".agentspace");
        std::fs::create_dir(&folder).unwrap();
        let temporary = "tailscale-client.json.0123456789abcdef0123456789abcdef.tmp";
        std::fs::write(folder.join(temporary), b"x").unwrap();
        assert!(matches!(
            tailscale_client(home.path()),
            Err(TailscaleFailure::Unreadable)
        ));
    }

    #[test]
    fn a_secret_not_of_the_form_is_not_stored_and_nothing_is_written() {
        let home = tempfile::tempdir().unwrap();
        for bad in ["", "tskey-auth-a-b", "tskey-client-a-b\n"] {
            assert_eq!(
                store_tailscale_client(home.path(), bad, 0),
                Err(TailscaleFailure::NotValid)
            );
        }
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_nothing_is_stored_or_read() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            store_tailscale_client(home.path(), SECRET, 0),
            Err(TailscaleFailure::Unsupported)
        );
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
        std::fs::create_dir(home.path().join(".agentspace")).unwrap();
        std::fs::write(tailscale_client_path(home.path()), render(0, &[0; 44])).unwrap();
        assert_eq!(
            tailscale_client(home.path()).err(),
            Some(TailscaleFailure::Unsupported)
        );
    }

    #[cfg(windows)]
    mod on_windows {
        use super::*;
        use crate::github_windows as win;

        fn names(home: &Path) -> Vec<String> {
            std::fs::read_dir(home.join(".agentspace"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        }

        #[test]
        fn a_stored_client_reads_back_and_its_file_is_owner_only_and_holds_no_plain_text() {
            let home = tempfile::tempdir().unwrap();
            for (secret, at) in [("tskey-client-old-old", 1), (SECRET, 1_765_929_600)] {
                assert_eq!(store_tailscale_client(home.path(), secret, at), Ok(()));
            }
            assert_eq!(names(home.path()), ["tailscale-client.json"]);
            let path = tailscale_client_path(home.path());
            assert!(win::owner_only(&path), "The file is not owner-only");
            let bytes = std::fs::read(&path).unwrap();
            assert!(
                !bytes.windows(13).any(|w| w == b"tskey-client-"),
                "The file holds plain text"
            );
            let client = tailscale_client(home.path()).unwrap().unwrap();
            assert!(client.secret() == SECRET && client.stored_at() == 1_765_929_600);
            assert_eq!(remove_tailscale_client(home.path()), Ok(true));
            assert!(matches!(tailscale_client(home.path()), Ok(None)));
        }

        /// Writes a client's file whose blob is `plain` under `entropy`, owner-only when `ours`.
        fn write(home: &Path, plain: &[u8], entropy: &[u8], ours: bool) {
            let path = tailscale_client_path(home);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let line = render(0, &win::protect(plain, entropy).unwrap());
            if ours {
                use std::io::Write as _;
                let mut file = win::create_owner_only_file(&path).unwrap();
                file.write_all(line.as_bytes()).unwrap();
            } else {
                std::fs::write(&path, line).unwrap();
            }
        }

        #[test]
        fn a_file_with_inherited_rules_other_entropy_or_no_client_is_refused() {
            for (plain, entropy, ours, want) in [
                (
                    SECRET.as_bytes(),
                    ENTROPY,
                    false,
                    TailscaleFailure::NotOwnerOnly,
                ),
                (
                    SECRET.as_bytes(),
                    &b"agentspace github token agentspace"[..],
                    true,
                    TailscaleFailure::NotDecrypted,
                ),
                (b"tskey-auth-a-b", ENTROPY, true, TailscaleFailure::NotValid),
            ] {
                let home = tempfile::tempdir().unwrap();
                write(home.path(), plain, entropy, ours);
                assert_eq!(tailscale_client(home.path()).err(), Some(want));
            }
        }
    }
}
