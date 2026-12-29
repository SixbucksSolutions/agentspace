//! A project's GitHub token, kept on the laptop (docs/state.md, A project's GitHub token; D181
//! G3, G4, G7; D182 L4; E1.10-T01-S04, #0490): the reader and the writer in `agentspace-state`'s
//! `github` module, and the shape of the file at `<home>\.agentspace\github\<project>.json`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Where each case runs.** The cases in the first two sections are portable and run on every
//! system: the name and token forms, what a missing folder or file reads as, what is never written,
//! and the debug text. The next section is `#[cfg(not(windows))]`: the reader and the writer say
//! `Unsupported` there, and `remove_github_token` still works. The last section is
//! `#[cfg(windows)]` and needs DPAPI and access rules, so on `linux/arm64` it is built by the
//! cross-check alone (`cargo check --tests --target x86_64-pc-windows-msvc`) and never run.
//!
//! **A test MUST NOT print a token, a path or a captured environment.** Every assertion here
//! reports a mismatch by name, kind or count. `GithubToken` has no `Display` and its `Debug` hides
//! the token, which is a compile-time fact: nothing here formats one with `{}`, and a test that did
//! would not build.
//!
//! **Plants.** A case that MUST fail under a plant of docs/conformance.md ("v1.10-T01-S04's cases
//! and plants") carries the plant's id, `gt1` to `gt11`, at the start of its name. A case no plant
//! reaches carries none.
#![allow(
    dead_code,
    reason = "Its last section is built on Windows alone, and some helpers are for that section"
)]

/// This file's `assert_eq!`, in place of the standard one, which prints both values on a mismatch:
/// an output, a path or a made-up token would then reach a run's log under a plant. This one
/// compares the same way and reports a mismatch by its message alone (the file's rule above).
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

use std::path::{Path, PathBuf};

use agentspace_state::{
    GithubToken, StateFailure, github_token, github_token_path, is_github_token,
    remove_github_token, store_github_token,
};

/// The marker every made-up token holds, so that a search of any output can find it.
const CORE: &str = "11S04TESTMARKER";

/// A made-up token of the pinned shape: `github_pat_`, the marker, `suffix`, and `x` to 50 characters.
fn token_with(suffix: &str) -> String {
    let mut t = format!("github_pat_{CORE}{suffix}");
    while t.len() < 50 {
        t.push('x');
    }
    t
}

fn token() -> String {
    token_with("A")
}

fn home() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("agentspace-github-token-test-")
        .tempdir()
        .expect("A throwaway home must be made")
}

fn github_folder(home: &Path) -> PathBuf {
    home.join(".agentspace").join("github")
}

fn file_of(home: &Path, project: &str) -> PathBuf {
    github_folder(home).join(format!("{project}.json"))
}

/// The failure of a call that MUST have failed. It never prints a value of the call's success.
fn failure<T>(r: Result<T, StateFailure>) -> StateFailure {
    match r {
        Err(e) => e,
        Ok(_) => panic!("The call was expected to fail, and it succeeded"),
    }
}

/// The names of the entries directly in `dir`, sorted. A missing folder has none.
fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .map(|e| {
                e.expect("An entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    v.sort();
    v
}

/// Whether `haystack` holds `needle`, as UTF-8 or as UTF-16LE.
fn holds(haystack: &[u8], needle: &str) -> bool {
    let utf8 = needle.as_bytes();
    let utf16: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [utf8, utf16.as_slice()]
        .iter()
        .any(|n| !n.is_empty() && haystack.windows(n.len()).any(|w| w == *n))
}

const BAD_NAMES: &[&str] = &[
    "", "..", ".", "A", "Demo", "a/b", "a\\b", "../a", "..\\a", "a/../b", "/a", "a/", "-a", "a-",
    "a_b", "a.b", "a b", " a", "a ", "a\n", "a\r", "a\0", "a:b", "\u{e9}", "ab\u{e9}",
];

fn long_name() -> String {
    "a".repeat(33)
}

// ---- The place of the file, and which names have one ----

#[test]
fn the_file_is_under_agentspace_github_and_named_for_the_project() {
    let t = home();
    assert_eq!(
        github_token_path(t.path(), "demo"),
        Some(file_of(t.path(), "demo"))
    );
    assert_eq!(
        github_token_path(t.path(), "a"),
        Some(file_of(t.path(), "a"))
    );
    assert_eq!(
        github_token_path(t.path(), "ab-1-cd"),
        Some(file_of(t.path(), "ab-1-cd"))
    );
    let longest = "a".repeat(32);
    assert_eq!(
        github_token_path(t.path(), &longest),
        Some(file_of(t.path(), &longest))
    );
}

#[test]
fn gt11_a_name_not_in_the_contracts_form_has_no_path() {
    let t = home();
    for name in BAD_NAMES {
        assert_eq!(
            github_token_path(t.path(), name),
            None,
            "A bad name of {} bytes",
            name.len()
        );
    }
    assert_eq!(github_token_path(t.path(), &long_name()), None);
}

#[test]
fn naming_a_path_makes_nothing() {
    let t = home();
    let _ = github_token_path(t.path(), "demo");
    assert!(names_in(t.path()).is_empty());
}

// ---- A name that is not in the form (plant gt11) ----

#[test]
fn gt11_a_name_not_in_the_form_is_not_valid_in_every_function() {
    let t = home();
    let good = token();
    let mut names: Vec<String> = BAD_NAMES.iter().map(|n| n.to_string()).collect();
    names.push(long_name());
    for name in &names {
        let label = format!("A bad name of {} bytes", name.len());
        assert_eq!(
            failure(github_token(t.path(), name)),
            StateFailure::NotValid,
            "{label}: the reader"
        );
        assert_eq!(
            failure(store_github_token(t.path(), name, &good, 1_765_000_000)),
            StateFailure::NotValid,
            "{label}: the writer"
        );
        assert_eq!(
            failure(remove_github_token(t.path(), name)),
            StateFailure::NotValid,
            "{label}: the remover"
        );
    }
    assert!(
        names_in(t.path()).is_empty(),
        "A bad name MUST NOT make a file or a folder"
    );
}

#[test]
fn gt11_a_name_that_climbs_out_of_the_folder_removes_nothing() {
    let t = home();
    let agentspace = t.path().join(".agentspace");
    std::fs::create_dir_all(github_folder(t.path())).unwrap();
    // Files a climbing name would reach: one beside the github folder, one in the home, and one in
    // a sibling folder of the github folder.
    let beside = agentspace.join("victim.json");
    let in_home = t.path().join("victim.json");
    std::fs::write(&beside, b"keep").unwrap();
    std::fs::write(&in_home, b"keep").unwrap();
    for name in ["../victim", "..\\victim", "../../victim", "./../victim"] {
        assert_eq!(
            failure(remove_github_token(t.path(), name)),
            StateFailure::NotValid,
            "A climbing name of {} bytes",
            name.len()
        );
    }
    assert_eq!(std::fs::read(&beside).unwrap(), b"keep");
    assert_eq!(std::fs::read(&in_home).unwrap(), b"keep");
}

#[test]
fn a_name_of_one_to_thirty_two_characters_is_valid() {
    let t = home();
    let longest = "a".repeat(32);
    for name in ["a", "7", "ab", "a-b", "ab-1-cd", "a--b", longest.as_str()] {
        // No file is stored under any of them, so the reader says `None`, never `NotValid`.
        assert!(
            matches!(github_token(t.path(), name), Ok(None)),
            "A valid name of {} bytes",
            name.len()
        );
    }
}

// ---- What a token looks like (plants gt2) ----

#[test]
fn a_fine_grained_token_is_the_prefix_and_word_characters() {
    let longest = format!("github_pat_{}", "a".repeat(255 - 11));
    assert_eq!(longest.len(), 255);
    let accepted = [
        "github_pat_a",
        "github_pat_A",
        "github_pat_0",
        "github_pat__",
        "github_pat_a_b_9",
        "github_pat_11S04TESTMARKERxxxxxxxxxxxxxxxxxxxxxxxx",
        longest.as_str(),
    ];
    for text in accepted {
        assert!(
            is_github_token(text),
            "A token of {} characters",
            text.len()
        );
    }
}

#[test]
fn gt2_a_text_without_the_prefix_is_not_a_token() {
    for text in [
        "abcdefghijklmnop",
        "TESTMARKERnoprefix1234",
        "11S04TESTMARKER_a_b_c",
        "_pat_abcdef",
        "pat_abcdef",
        "git_pat_abcdef",
        "github_abcdef",
        "githubpat_abcdef",
        "github_pat",
        "Github_pat_abcdef",
        "GITHUB_PAT_abcdef",
        "xgithub_pat_abcdef",
        "_github_pat_abcdef",
        "ghp_abcdefghijklmnop",
        "gho_abcdefghijklmnop",
        "ghu_abcdefghijklmnop",
        "ghs_abcdefghijklmnop",
        "ghr_abcdefghijklmnop",
        "a",
        "",
    ] {
        assert!(
            !is_github_token(text),
            "A text of {} characters without the prefix",
            text.len()
        );
    }
}

#[test]
fn a_text_that_is_not_the_prefix_and_word_characters_is_not_a_token() {
    let too_long = format!("github_pat_{}", "a".repeat(256 - 11));
    assert_eq!(too_long.len(), 256);
    for text in [
        "github_pat_",
        " github_pat_abc",
        "github_pat_abc ",
        "github_pat_a b",
        "github_pat_ab-cd",
        "github_pat_ab.cd",
        "github_pat_ab/cd",
        "github_pat_ab=",
        "github_pat_ab\n",
        "github_pat_ab\r",
        "github_pat_ab\r\n",
        "github_pat_ab\ncd",
        "github_pat_ab\rcd",
        "github_pat_ab\tcd",
        "github_pat_ab\0",
        "github_pat_\u{e9}",
        "github_pat_ab\u{e9}",
        "github_pat_abc github_pat_abc",
        too_long.as_str(),
    ] {
        assert!(
            !is_github_token(text),
            "A text of {} characters that is not word characters",
            text.len()
        );
    }
}

// ---- What a missing folder or file reads as ----

#[test]
fn no_folder_reads_as_no_token() {
    let t = home();
    assert!(
        matches!(github_token(t.path(), "demo"), Ok(None)),
        "No github folder is no token"
    );
    assert!(names_in(t.path()).is_empty(), "Reading writes nothing");
}

#[test]
fn no_agentspace_folder_in_a_missing_home_reads_as_no_token() {
    let t = home();
    let missing = t.path().join("no-such-home");
    assert!(matches!(github_token(&missing, "demo"), Ok(None)));
    assert!(!missing.exists());
}

// This case needs the folder to be there but not owner-only, which a Windows reader may check
// before it looks for the file, so it runs where a folder has no access rules to check.
#[cfg(not(windows))]
#[test]
fn a_folder_with_no_file_reads_as_no_token() {
    let t = home();
    std::fs::create_dir_all(github_folder(t.path())).unwrap();
    assert!(matches!(github_token(t.path(), "demo"), Ok(None)));
    assert!(
        names_in(&github_folder(t.path())).is_empty(),
        "Reading writes nothing"
    );
}

// ---- What a bad shape or name refuses before anything else, and never writes ----

#[test]
fn gt2_a_token_that_is_not_in_the_form_is_not_valid_and_writes_nothing() {
    let t = home();
    let too_long = format!("github_pat_{}", "a".repeat(256 - 11));
    for bad in [
        "",
        "not a token",
        "github_pat_",
        "github_pat_ab-cd",
        "github_pat_ab cd",
        "github_pat_ab\n",
        "ghp_abcdefghijklmnop",
        "xgithub_pat_abcdef",
        too_long.as_str(),
    ] {
        assert_eq!(
            failure(store_github_token(t.path(), "demo", bad, 1_765_000_000)),
            StateFailure::NotValid,
            "A text of {} characters",
            bad.len()
        );
    }
    assert!(
        names_in(t.path()).is_empty(),
        "A token that is not valid MUST NOT make a file or a folder"
    );
}

#[test]
fn gt2_a_text_without_the_prefix_is_not_stored() {
    let t = home();
    for bad in ["TESTMARKERnoprefix1234", "abcdefghijklmnop", "pat_abcdef"] {
        assert_eq!(
            failure(store_github_token(t.path(), "demo", bad, 1_765_000_000)),
            StateFailure::NotValid,
            "A text of {} characters",
            bad.len()
        );
    }
    assert!(names_in(t.path()).is_empty());
}

// ---- What a token, and a failure, print (plant gt8) ----

#[test]
fn gt8_the_debug_text_of_a_token_hides_the_token_and_shows_the_time() {
    let secret = token();
    let t = GithubToken::new(secret.clone(), 1_765_000_000);
    assert_eq!(
        format!("{t:?}"),
        "GithubToken { token: <redacted>, stored_at: 1765000000 }"
    );
    let negative = GithubToken::new(secret.clone(), -5);
    assert_eq!(
        format!("{negative:?}"),
        "GithubToken { token: <redacted>, stored_at: -5 }"
    );
    let pretty = format!("{t:#?}");
    assert!(
        !holds(pretty.as_bytes(), CORE),
        "The pretty debug text holds the planted token"
    );
    // A result that holds a token prints the same way, so an `unwrap` or `expect` that fails
    // never prints it.
    let wrapped: Result<Option<GithubToken>, StateFailure> = Ok(Some(t));
    let shown = format!("{wrapped:?}");
    assert!(
        !holds(shown.as_bytes(), CORE),
        "The debug text of a result holds the planted token"
    );
}

#[test]
fn a_token_gives_back_what_it_was_made_with() {
    let secret = token();
    let t = GithubToken::new(secret.clone(), 42);
    assert_eq!(t.token(), secret);
    assert_eq!(t.stored_at(), 42);
}

#[test]
fn every_failure_is_one_capitalized_sentence_that_names_no_path_and_no_token() {
    let all = [
        StateFailure::Unreadable,
        StateFailure::NotValid,
        StateFailure::NotOwnerOnly,
        StateFailure::NotDecrypted,
        StateFailure::Unwritable,
        StateFailure::Unsupported,
    ];
    let mut seen = Vec::new();
    for f in &all {
        let text = f.to_string();
        let first = text.chars().next().expect("A message is not empty");
        assert!(
            first.is_uppercase(),
            "{f:?}'s message starts with a capital"
        );
        assert!(text.ends_with('.'), "{f:?}'s message ends with a full stop");
        assert!(
            !text.contains('\n') && !text.contains('\r'),
            "{f:?}'s message is one line"
        );
        assert!(
            !text.contains('\\') && !text.contains(":/") && !text.contains("github_pat_"),
            "{f:?}'s message names no path and no token"
        );
        assert!(
            !text.contains(&*std::env::temp_dir().to_string_lossy()),
            "{f:?}'s message names no temp folder"
        );
        assert!(!seen.contains(&text), "{f:?}'s message is its own");
        seen.push(text);
    }
    assert_eq!(StateFailure::NotValid.clone(), StateFailure::NotValid);
    assert_ne!(StateFailure::NotValid, StateFailure::NotDecrypted);
}

// ---- Off Windows: nothing is kept, and a file can still be removed ----

#[cfg(not(windows))]
mod off_windows {
    use super::*;

    fn put_file(home: &Path, project: &str, bytes: &[u8]) -> PathBuf {
        std::fs::create_dir_all(github_folder(home)).unwrap();
        let path = file_of(home, project);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn storing_is_unsupported_and_writes_nothing() {
        let t = home();
        assert_eq!(
            failure(store_github_token(
                t.path(),
                "demo",
                &token(),
                1_765_000_000
            )),
            StateFailure::Unsupported
        );
        assert!(
            names_in(t.path()).is_empty(),
            "An unsupported store MUST NOT make a file or a folder"
        );
    }

    #[test]
    fn gt11_a_bad_name_or_shape_is_not_valid_before_it_is_unsupported() {
        let t = home();
        assert_eq!(
            failure(store_github_token(t.path(), "A", &token(), 1)),
            StateFailure::NotValid
        );
        assert_eq!(
            failure(store_github_token(t.path(), "demo", "not a token", 1)),
            StateFailure::NotValid
        );
        assert!(names_in(t.path()).is_empty());
    }

    #[test]
    fn the_reader_on_an_existing_file_is_unsupported_and_leaves_it() {
        let t = home();
        let path = put_file(t.path(), "demo", b"{}\n");
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::Unsupported
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{}\n",
            "Reading changes nothing"
        );
    }

    #[test]
    fn the_reader_never_returns_a_token_off_windows_even_for_a_file_that_looks_stored() {
        let t = home();
        let text = format!(
            "{{\"version\":0,\"project\":\"demo\",\"stored_at\":\"2025-12-06T00:00:00Z\",\"token_dpapi_hex\":\"{}\"}}\n",
            "ab".repeat(8)
        );
        put_file(t.path(), "demo", text.as_bytes());
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::Unsupported
        );
    }

    #[test]
    fn removing_deletes_the_file_and_says_so_once() {
        let t = home();
        let path = put_file(t.path(), "demo", b"{}\n");
        assert_eq!(remove_github_token(t.path(), "demo"), Ok(true));
        assert!(!path.exists(), "The file is deleted");
        assert_eq!(remove_github_token(t.path(), "demo"), Ok(false));
    }

    #[test]
    fn removing_with_no_folder_reports_false_and_makes_nothing() {
        let t = home();
        assert_eq!(remove_github_token(t.path(), "demo"), Ok(false));
        assert!(names_in(t.path()).is_empty());
    }

    #[test]
    fn removing_one_project_leaves_the_others() {
        let t = home();
        let a = put_file(t.path(), "alpha", b"{}\n");
        let b = put_file(t.path(), "bravo", b"{}\n");
        assert_eq!(remove_github_token(t.path(), "alpha"), Ok(true));
        assert!(!a.exists());
        assert!(b.exists(), "Another project's file stays");
        assert_eq!(remove_github_token(t.path(), "alpha"), Ok(false));
    }
}

// ---- On Windows: DPAPI, access rules and the file's form ----

#[cfg(windows)]
mod on_windows {
    use super::*;

    use std::os::windows::ffi::OsStrExt;

    use agentspace_state::format_time;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        PSID, UNPROTECTED_DACL_SECURITY_INFORMATION,
    };

    const T0: i64 = 1_765_000_000;

    // ---- Helpers: DPAPI ----

    /// The entropy of a project's token (D181 G4): the UTF-8 of "agentspace github token " and the
    /// project.
    fn entropy_of(project: &str) -> Vec<u8> {
        format!("agentspace github token {project}").into_bytes()
    }

    /// `CryptProtectData` on `plain` with `entropy` (none when empty) and `flags`.
    fn protect(plain: &[u8], entropy: &[u8], flags: u32) -> Vec<u8> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr().cast_mut(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy.len() as u32,
            pbData: entropy.as_ptr().cast_mut(),
        };
        let entropy_ptr: *const CRYPT_INTEGER_BLOB = if entropy.is_empty() {
            std::ptr::null()
        } else {
            &entropy_blob
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: `input` and `entropy_blob` point at slices that outlive the call; `out` is
        // written by the call and freed below with `LocalFree`, as the API requires.
        unsafe {
            let ok = CryptProtectData(
                &input,
                std::ptr::null(),
                entropy_ptr,
                std::ptr::null(),
                std::ptr::null(),
                flags,
                &mut out,
            );
            assert!(
                ok != 0 && !out.pbData.is_null(),
                "CryptProtectData failed for a made-up token"
            );
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData.cast::<core::ffi::c_void>());
            bytes
        }
    }

    fn user_blob(project: &str, plain: &[u8]) -> Vec<u8> {
        protect(plain, &entropy_of(project), CRYPTPROTECT_UI_FORBIDDEN)
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len().is_multiple_of(2), "The hex has an even length");
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("A hex digit pair"))
            .collect()
    }

    /// The text of a stored file, in the pinned form (schema: four members, one line, LF).
    fn file_text(project: &str, stored_at: &str, blob_hex: &str) -> String {
        format!(
            "{{\"version\":0,\"project\":\"{project}\",\"stored_at\":\"{stored_at}\",\"token_dpapi_hex\":\"{blob_hex}\"}}\n"
        )
    }

    fn read_file(home: &Path, project: &str) -> String {
        std::fs::read_to_string(file_of(home, project)).expect("The stored file reads as text")
    }

    /// Writes over a file the writer made, keeping its access rules, which a truncating write
    /// does not change.
    fn put_file(home: &Path, project: &str, text: &str) {
        std::fs::write(file_of(home, project), text).expect("The stored file is written over");
    }

    /// The hex of the blob in a stored file's text.
    fn blob_hex_of(text: &str) -> String {
        let marker = "\"token_dpapi_hex\":\"";
        let start = text.find(marker).expect("The file has its blob") + marker.len();
        let end = start + text[start..].find('"').expect("The blob's hex ends");
        text[start..end].to_string()
    }

    fn stored(home: &Path, project: &str, secret: &str) {
        store_github_token(home, project, secret, T0).expect("A token is stored");
    }

    /// Stores a token, then puts `blob` in the file in its place, in the pinned form.
    fn store_then_put_blob(home: &Path, project: &str, blob: &[u8]) {
        stored(home, project, &token());
        put_file(
            home,
            project,
            &file_text(project, &format_time(T0), &hex(blob)),
        );
    }

    fn reads_back_equal(home: &Path, project: &str, secret: &str) {
        let got = github_token(home, project)
            .expect("The file reads")
            .expect("There is a token");
        assert_eq!(got.token(), secret, "The token read is the one stored");
    }

    // ---- Helpers: access rules ----

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn wide_str(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn string_of(p: *const u16) -> String {
        let mut len = 0;
        // SAFETY: `p` is a NUL-ended string that Windows returned.
        unsafe {
            while *p.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        }
    }

    /// The owner's SID and the descriptor's owner and DACL in SDDL, for a file or folder.
    fn rules(path: &Path) -> (String, String) {
        let name = wide(path);
        let mut owner: PSID = std::ptr::null_mut();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `name` is NUL-ended, and each out pointer is a valid local.
        let status = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                std::ptr::null_mut(),
                &mut dacl,
                std::ptr::null_mut(),
                &mut descriptor,
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "The rules of a path are read");
        // SAFETY: `owner` points into `descriptor`, which is freed after both strings are made.
        unsafe {
            let mut sid_text: *mut u16 = std::ptr::null_mut();
            assert!(ConvertSidToStringSidW(owner, &mut sid_text) != 0);
            let sid = string_of(sid_text);
            LocalFree(sid_text.cast::<core::ffi::c_void>());
            let mut sddl_text: *mut u16 = std::ptr::null_mut();
            assert!(
                ConvertSecurityDescriptorToStringSecurityDescriptorW(
                    descriptor,
                    SDDL_REVISION_1,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &mut sddl_text,
                    std::ptr::null_mut(),
                ) != 0
            );
            let sddl = string_of(sddl_text);
            LocalFree(sddl_text.cast::<core::ffi::c_void>());
            LocalFree(descriptor);
            (sid, sddl)
        }
    }

    /// Whether a file or folder has the rules of state.md, "Access rules": a protected DACL with one
    /// entry, which is the owner's. Read from the SDDL, so it holds for aliases and SIDs alike.
    fn assert_owner_only(path: &Path, what: &str) {
        let (_sid, sddl) = rules(path);
        let owner = sddl[2..].split("D:").next().expect("An owner").to_string();
        assert!(
            sddl.starts_with("O:"),
            "{what}: the descriptor names an owner"
        );
        assert!(sddl.contains("D:P("), "{what}: the DACL is protected");
        assert_eq!(
            sddl.matches('(').count(),
            1,
            "{what}: the DACL holds one entry"
        );
        assert!(
            sddl.starts_with("O:") && sddl.ends_with(&format!(";;;{owner})")),
            "{what}: the one entry is the owner's"
        );
        assert!(
            sddl.contains("(A;"),
            "{what}: the one entry is an allow entry"
        );
    }

    /// Replaces a path's DACL with the SDDL list, protected or not, keeping its owner.
    fn set_dacl(path: &Path, sddl: &str, protected: bool) {
        let text = wide_str(sddl);
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `text` is NUL-ended, and `descriptor` receives a LocalAlloc'd descriptor.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        assert!(ok != 0, "The made-up rules are valid SDDL");
        let mut present: i32 = 0;
        let mut defaulted: i32 = 0;
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: `descriptor` is the valid descriptor just made.
        let ok = unsafe {
            GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted)
        };
        assert!(ok != 0 && present != 0 && !dacl.is_null());
        let flag = if protected {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        let mut name = wide(path);
        // SAFETY: `name` is NUL-ended and `dacl` is valid until `descriptor` is freed below.
        let status = unsafe {
            SetNamedSecurityInfoW(
                name.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | flag,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null(),
            )
        };
        // SAFETY: `descriptor` was LocalAlloc'd by the conversion above.
        unsafe { LocalFree(descriptor) };
        assert_eq!(status, ERROR_SUCCESS, "The made-up rules are set");
    }

    /// Sets a path's owner to `sid` and its DACL to one protected full-control entry for `sid`:
    /// the rules state.md, "Access rules", asks of the github folder.
    fn set_owner_only(path: &Path, sid: &str) {
        let text = wide_str(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})"));
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `text` is NUL-ended, and `descriptor` receives a LocalAlloc'd descriptor.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        assert!(ok != 0, "The owner-only rules are valid SDDL");
        let mut owner: PSID = std::ptr::null_mut();
        let mut owner_defaulted: i32 = 0;
        let mut present: i32 = 0;
        let mut defaulted: i32 = 0;
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: `descriptor` is the valid descriptor just made.
        let ok = unsafe {
            GetSecurityDescriptorOwner(descriptor, &mut owner, &mut owner_defaulted) != 0
                && GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted)
                    != 0
        };
        assert!(ok && !owner.is_null() && present != 0 && !dacl.is_null());
        let mut name = wide(path);
        // SAFETY: `name` is NUL-ended; `owner` and `dacl` are valid until `descriptor` is freed.
        let status = unsafe {
            SetNamedSecurityInfoW(
                name.as_mut_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION
                    | DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                owner,
                std::ptr::null_mut(),
                dacl,
                std::ptr::null(),
            )
        };
        // SAFETY: `descriptor` was LocalAlloc'd by the conversion above.
        unsafe { LocalFree(descriptor) };
        assert_eq!(status, ERROR_SUCCESS, "The owner-only rules are set");
    }

    // ---- A token stored and read back ----

    #[test]
    fn a_stored_token_reads_back_equal_with_its_time() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        let got = github_token(t.path(), "demo")
            .expect("The file reads")
            .expect("There is a token");
        assert_eq!(got.token(), secret);
        assert_eq!(got.stored_at(), T0);
        assert!(file_of(t.path(), "demo").is_file());
    }

    #[test]
    fn a_token_of_the_longest_shape_and_a_time_of_zero_round_trip() {
        let t = home();
        let longest = format!("github_pat_{}", "a".repeat(255 - 11));
        store_github_token(t.path(), "demo", &longest, 0).expect("A token is stored");
        let got = github_token(t.path(), "demo").unwrap().unwrap();
        assert_eq!(got.token(), longest);
        assert_eq!(got.stored_at(), 0);
        assert_eq!(
            failure(store_github_token(
                t.path(),
                "other",
                &format!("{longest}a"),
                T0
            )),
            StateFailure::NotValid
        );
    }

    #[test]
    fn two_projects_keep_two_tokens() {
        let t = home();
        let (a, b) = (token_with("a"), token_with("b"));
        stored(t.path(), "alpha", &a);
        stored(t.path(), "bravo", &b);
        reads_back_equal(t.path(), "alpha", &a);
        reads_back_equal(t.path(), "bravo", &b);
        assert!(matches!(github_token(t.path(), "charlie"), Ok(None)));
        assert_eq!(
            names_in(&github_folder(t.path())),
            ["alpha.json", "bravo.json"]
        );
    }

    #[test]
    fn a_second_store_replaces_the_first_and_leaves_no_other_file() {
        let t = home();
        stored(t.path(), "demo", &token_with("one"));
        store_github_token(t.path(), "demo", &token_with("two"), T0 + 60).expect("A second store");
        let got = github_token(t.path(), "demo").unwrap().unwrap();
        assert_eq!(got.token(), token_with("two"));
        assert_eq!(got.stored_at(), T0 + 60);
        assert_eq!(names_in(&github_folder(t.path())), ["demo.json"]);
    }

    #[test]
    fn reading_twice_gives_the_same_and_changes_nothing() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        let before = std::fs::read(file_of(t.path(), "demo")).unwrap();
        reads_back_equal(t.path(), "demo", &secret);
        reads_back_equal(t.path(), "demo", &secret);
        assert_eq!(std::fs::read(file_of(t.path(), "demo")).unwrap(), before);
        assert_eq!(names_in(&github_folder(t.path())), ["demo.json"]);
    }

    // ---- The file's form ----

    #[test]
    fn the_file_is_four_members_on_one_line_and_a_line_feed() {
        let t = home();
        stored(t.path(), "demo", &token());
        let text = read_file(t.path(), "demo");
        assert!(text.ends_with('\n') && !text[..text.len() - 1].contains('\n'));
        let hex_text = blob_hex_of(&text);
        assert_eq!(
            text,
            file_text("demo", &format_time(T0), &hex_text),
            "The file is exactly the pinned form"
        );
        assert!(hex_text.len() >= 2 && hex_text.len().is_multiple_of(2));
        assert!(
            hex_text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "The blob's hex is lowercase"
        );
        let doc: serde_json::Value = serde_json::from_str(&text).expect("The file is JSON");
        let members: Vec<&str> = doc
            .as_object()
            .expect("An object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(members.len(), 4);
        assert_eq!(doc["version"].as_i64(), Some(0));
        assert_eq!(doc["project"].as_str(), Some("demo"));
    }

    #[test]
    fn the_blob_is_not_machine_scope() {
        let t = home();
        stored(t.path(), "demo", &token());
        let blob = unhex(&blob_hex_of(&read_file(t.path(), "demo")));
        assert!(blob.len() > 44, "A blob has its header");
        let flags = u32::from_le_bytes([blob[40], blob[41], blob[42], blob[43]]);
        assert_eq!(
            flags & CRYPTPROTECT_LOCAL_MACHINE,
            0,
            "The blob is for this user alone"
        );
    }

    #[test]
    fn gt10_the_file_and_its_blob_hold_no_copy_of_the_token() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        let bytes = std::fs::read(file_of(t.path(), "demo")).unwrap();
        assert!(
            !holds(&bytes, &secret) && !holds(&bytes, CORE),
            "The file holds the planted token"
        );
        let blob = unhex(&blob_hex_of(&read_file(t.path(), "demo")));
        assert!(
            !holds(&blob, &secret) && !holds(&blob, CORE),
            "The blob holds the planted token"
        );
        // Nothing else in the home holds it either.
        let mut stack = vec![t.path().to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    assert!(
                        !holds(&std::fs::read(&path).unwrap(), CORE),
                        "A file of the home holds the planted token"
                    );
                }
            }
        }
    }

    #[test]
    fn the_folder_and_the_file_are_owner_only_after_a_store() {
        let t = home();
        stored(t.path(), "demo", &token());
        assert_owner_only(&github_folder(t.path()), "The github folder");
        assert_owner_only(&file_of(t.path(), "demo"), "The file");
        store_github_token(t.path(), "demo", &token_with("two"), T0 + 1).unwrap();
        assert_owner_only(&file_of(t.path(), "demo"), "The file, replaced");
    }

    // ---- A file that was changed, or is another's, does not read ----

    #[test]
    fn a_changed_byte_of_the_blob_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let original = read_file(t.path(), "demo");
        let blob = unhex(&blob_hex_of(&original));
        // The last byte, one in the middle and the first of the ciphertext's part of the blob.
        for at in [blob.len() - 1, blob.len() / 2, 44] {
            let mut changed = blob.clone();
            changed[at] ^= 0x01;
            put_file(
                t.path(),
                "demo",
                &file_text("demo", &format_time(T0), &hex(&changed)),
            );
            assert_eq!(
                failure(github_token(t.path(), "demo")),
                StateFailure::NotDecrypted,
                "A changed byte at offset {at}"
            );
        }
        put_file(t.path(), "demo", &original);
        reads_back_equal(t.path(), "demo", &token());
    }

    #[test]
    fn a_blob_that_is_cut_short_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let blob = unhex(&blob_hex_of(&read_file(t.path(), "demo")));
        for keep in [44, blob.len() / 2, blob.len() - 1] {
            put_file(
                t.path(),
                "demo",
                &file_text("demo", &format_time(T0), &hex(&blob[..keep])),
            );
            assert_eq!(
                failure(github_token(t.path(), "demo")),
                StateFailure::NotDecrypted,
                "A blob cut to {keep} bytes"
            );
        }
    }

    // A real second Windows user cannot be made by a test: that takes an administrator's token,
    // a profile and a logon, and the suite MUST NOT run elevated. What another user's file looks
    // like to this user is a blob sealed with a master key this user does not hold, and a blob's
    // `guidMasterKey` (bytes 24 to 39) names the master key it was sealed with, so a blob whose
    // `guidMasterKey` is changed stands in for it. DPAPI looks the key up by that name and finds
    // none, which is what it does with another user's blob.
    #[test]
    fn another_users_blob_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let blob = unhex(&blob_hex_of(&read_file(t.path(), "demo")));
        let mut other = blob.clone();
        for byte in &mut other[24..40] {
            *byte ^= 0xA5;
        }
        assert_ne!(other[24..40], blob[24..40]);
        put_file(
            t.path(),
            "demo",
            &file_text("demo", &format_time(T0), &hex(&other)),
        );
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotDecrypted
        );
    }

    #[test]
    fn gt5_a_file_moved_to_another_project_does_not_read() {
        let t = home();
        let (a, b) = (token_with("alpha"), token_with("bravo"));
        stored(t.path(), "alpha", &a);
        stored(t.path(), "bravo", &b);
        // Alpha's file, with the project member changed to bravo's name, saved as bravo's file:
        // the file is in the form and for the right project, and only the entropy tells it is not
        // bravo's blob.
        let moved =
            read_file(t.path(), "alpha").replace("\"project\":\"alpha\"", "\"project\":\"bravo\"");
        assert!(moved.contains("\"project\":\"bravo\""));
        put_file(t.path(), "bravo", &moved);
        assert_eq!(
            failure(github_token(t.path(), "bravo")),
            StateFailure::NotDecrypted
        );
        reads_back_equal(t.path(), "alpha", &a);
    }

    #[test]
    fn a_file_whose_project_member_is_another_project_is_not_valid() {
        let t = home();
        stored(t.path(), "alpha", &token());
        stored(t.path(), "bravo", &token());
        let moved = read_file(t.path(), "alpha");
        put_file(t.path(), "bravo", &moved);
        assert_eq!(
            failure(github_token(t.path(), "bravo")),
            StateFailure::NotValid
        );
    }

    #[test]
    fn gt6_a_machine_scope_blob_does_not_read() {
        let t = home();
        let secret = token();
        // The control first: a blob made as a test makes it, for this user alone, in the same file
        // and form, reads. It shows that the form and the entropy are right, so the refusal below
        // is the flag's.
        let user = user_blob("demo", secret.as_bytes());
        store_then_put_blob(t.path(), "demo", &user);
        reads_back_equal(t.path(), "demo", &secret);

        let machine = protect(
            secret.as_bytes(),
            &entropy_of("demo"),
            CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE,
        );
        let flags = u32::from_le_bytes([machine[40], machine[41], machine[42], machine[43]]);
        assert_eq!(
            flags & CRYPTPROTECT_LOCAL_MACHINE,
            CRYPTPROTECT_LOCAL_MACHINE,
            "The made-up blob is machine scope"
        );
        put_file(
            t.path(),
            "demo",
            &file_text("demo", &format_time(T0), &hex(&machine)),
        );
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotDecrypted
        );
    }

    #[test]
    fn gt5_a_blob_sealed_with_no_entropy_does_not_read() {
        let t = home();
        let secret = token();
        let blob = protect(secret.as_bytes(), &[], CRYPTPROTECT_UI_FORBIDDEN);
        store_then_put_blob(t.path(), "demo", &blob);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotDecrypted
        );
    }

    #[test]
    fn a_blob_that_holds_something_that_is_not_a_token_is_not_valid() {
        let t = home();
        let good = token();
        let with_lf = format!("{good}\n");
        let no_prefix = "TESTMARKERnoprefix1234".to_string();
        for (label, plain) in [
            ("text that is not a token", b"not a token".to_vec()),
            ("a newline after a token", with_lf.into_bytes()),
            ("a token with no prefix", no_prefix.into_bytes()),
            ("bytes that are not UTF-8", vec![0xFF, 0xFE, 0xFD]),
        ] {
            let blob = user_blob("demo", &plain);
            store_then_put_blob(t.path(), "demo", &blob);
            assert_eq!(
                failure(github_token(t.path(), "demo")),
                StateFailure::NotValid,
                "A blob of {label}"
            );
        }
    }

    // ---- A file that is not in the form is not valid ----

    #[test]
    fn a_file_that_is_not_in_the_form_is_not_valid() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        let good = read_file(t.path(), "demo");
        let blob_hex = blob_hex_of(&good);
        let time = format_time(T0);
        let mut odd = blob_hex.clone();
        odd.pop();
        let mut not_hex = blob_hex.clone();
        not_hex.replace_range(0..2, "zz");
        let full = |version: &str, project: &str, stored_at: &str, hex_value: &str| {
            format!(
                "{{\"version\":{version},\"project\":{project},\"stored_at\":{stored_at},\"token_dpapi_hex\":{hex_value}}}\n"
            )
        };
        let q = |s: &str| format!("\"{s}\"");
        let bad: Vec<(&str, String)> = vec![
            ("an empty file", String::new()),
            ("text that is not JSON", "agentspace\n".to_string()),
            ("an array", "[]\n".to_string()),
            ("null", "null\n".to_string()),
            ("a cut-off document", good[..good.len() / 2].to_string()),
            (
                "no version",
                format!(
                    "{{\"project\":\"demo\",\"stored_at\":\"{time}\",\"token_dpapi_hex\":\"{blob_hex}\"}}\n"
                ),
            ),
            (
                "no project",
                format!(
                    "{{\"version\":0,\"stored_at\":\"{time}\",\"token_dpapi_hex\":\"{blob_hex}\"}}\n"
                ),
            ),
            (
                "no stored_at",
                format!(
                    "{{\"version\":0,\"project\":\"demo\",\"token_dpapi_hex\":\"{blob_hex}\"}}\n"
                ),
            ),
            (
                "no blob",
                format!("{{\"version\":0,\"project\":\"demo\",\"stored_at\":\"{time}\"}}\n"),
            ),
            (
                "an extra member",
                format!(
                    "{{\"version\":0,\"project\":\"demo\",\"stored_at\":\"{time}\",\"token_dpapi_hex\":\"{blob_hex}\",\"extra\":1}}\n"
                ),
            ),
            (
                "a member twice",
                format!(
                    "{{\"version\":0,\"project\":\"demo\",\"project\":\"demo\",\"stored_at\":\"{time}\",\"token_dpapi_hex\":\"{blob_hex}\"}}\n"
                ),
            ),
            ("version 1", full("1", &q("demo"), &q(&time), &q(&blob_hex))),
            (
                "version as text",
                full("\"0\"", &q("demo"), &q(&time), &q(&blob_hex)),
            ),
            (
                "version null",
                full("null", &q("demo"), &q(&time), &q(&blob_hex)),
            ),
            (
                "another project",
                full("0", &q("other"), &q(&time), &q(&blob_hex)),
            ),
            (
                "a project that is not text",
                full("0", "1", &q(&time), &q(&blob_hex)),
            ),
            (
                "a date for the time",
                full("0", &q("demo"), &q("2025-12-06"), &q(&blob_hex)),
            ),
            (
                "an offset for the time",
                full(
                    "0",
                    &q("demo"),
                    &q("2025-12-06T00:00:00+00:00"),
                    &q(&blob_hex),
                ),
            ),
            (
                "an empty time",
                full("0", &q("demo"), &q(""), &q(&blob_hex)),
            ),
            (
                "a time that is not text",
                full("0", &q("demo"), "1765000000", &q(&blob_hex)),
            ),
            (
                "a day that does not exist",
                full("0", &q("demo"), &q("2025-02-30T00:00:00Z"), &q(&blob_hex)),
            ),
            (
                "an odd number of hex digits",
                full("0", &q("demo"), &q(&time), &q(&odd)),
            ),
            ("no hex digits", full("0", &q("demo"), &q(&time), &q(""))),
            (
                "a character that is not hex",
                full("0", &q("demo"), &q(&time), &q(&not_hex)),
            ),
            (
                "hex that is not text",
                full("0", &q("demo"), &q(&time), "12"),
            ),
        ];
        for (label, text) in &bad {
            put_file(t.path(), "demo", text);
            assert_eq!(
                failure(github_token(t.path(), "demo")),
                StateFailure::NotValid,
                "A file with {label}"
            );
        }
        // The control: the original text, put back the same way, reads.
        put_file(t.path(), "demo", &good);
        reads_back_equal(t.path(), "demo", &secret);
    }

    // ---- Access rules (plant gt7) ----

    #[test]
    fn gt7_a_file_with_a_second_entry_does_not_read() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        reads_back_equal(t.path(), "demo", &secret);
        let path = file_of(t.path(), "demo");
        let (sid, _) = rules(&path);
        set_dacl(&path, &format!("D:P(A;;FA;;;{sid})(A;;FR;;;WD)"), true);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A file that Everyone can read"
        );
    }

    #[test]
    fn gt7_a_file_whose_one_entry_is_not_the_users_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        set_dacl(&file_of(t.path(), "demo"), "D:P(A;;FA;;;WD)", true);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A file whose one entry is Everyone's"
        );
    }

    #[test]
    fn gt7_a_file_whose_one_entry_is_less_than_full_control_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let path = file_of(t.path(), "demo");
        let (sid, _) = rules(&path);
        set_dacl(&path, &format!("D:P(A;;FR;;;{sid})"), true);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A file whose one entry is read alone"
        );
    }

    #[test]
    fn gt7_a_file_that_is_not_protected_from_inheritance_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let path = file_of(t.path(), "demo");
        let (sid, _) = rules(&path);
        set_dacl(&path, &format!("D:(A;;FA;;;{sid})"), false);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A file that takes its parent's rules in"
        );
    }

    #[test]
    fn gt7_a_folder_with_a_second_entry_does_not_read() {
        let t = home();
        let secret = token();
        stored(t.path(), "demo", &secret);
        reads_back_equal(t.path(), "demo", &secret);
        let folder = github_folder(t.path());
        let (sid, _) = rules(&folder);
        set_dacl(
            &folder,
            &format!("D:P(A;OICI;FA;;;{sid})(A;OICI;FR;;;WD)"),
            true,
        );
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A folder that Everyone can read"
        );
    }

    #[test]
    fn gt7_a_folder_that_is_not_protected_from_inheritance_does_not_read() {
        let t = home();
        stored(t.path(), "demo", &token());
        let folder = github_folder(t.path());
        let (sid, _) = rules(&folder);
        set_dacl(&folder, &format!("D:(A;OICI;FA;;;{sid})"), false);
        assert_eq!(
            failure(github_token(t.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A folder that takes its parent's rules in"
        );
    }

    #[test]
    fn a_folder_that_exists_and_is_not_owner_only_refuses_a_store_and_is_not_repaired() {
        let t = home();
        let folder = github_folder(t.path());
        std::fs::create_dir_all(&folder).unwrap();
        let before = rules(&folder);
        assert_eq!(
            failure(store_github_token(t.path(), "demo", &token(), T0)),
            StateFailure::NotOwnerOnly
        );
        assert_eq!(
            failure(store_github_token(t.path(), "demo", &token(), T0)),
            StateFailure::NotOwnerOnly,
            "A second store is refused the same"
        );
        assert!(
            names_in(&folder).is_empty(),
            "A refused store MUST NOT leave a file or a temp file"
        );
        assert_eq!(
            rules(&folder),
            before,
            "The folder's rules are not repaired"
        );
    }

    // ---- A link is never followed (plant gt12) ----

    /// Makes `link` a junction to the folder `target` with Windows' own `mklink /J`, which needs no
    /// privilege, as a symbolic link would. Its output names both paths, so none of it is kept.
    fn junction(link: &Path, target: &Path) {
        use std::os::windows::fs::MetadataExt;
        let system_root = std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows");
        let cmd = Path::new(&system_root).join("System32").join("cmd.exe");
        let status = std::process::Command::new(cmd)
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .expect("cmd.exe starts");
        assert!(status.success(), "mklink /J made no junction");
        let attributes = std::fs::symlink_metadata(link)
            .expect("The junction is there")
            .file_attributes();
        assert!(attributes & 0x400 != 0, "The junction is a reparse point");
    }

    // The junction's target is an owner-only folder that holds a token stored the ordinary way,
    // and the junction itself is given owner-only rules, so D17's check alone passes it: only the
    // refusal of the link itself keeps the token from being read through it, or a store from
    // writing through it. A junction made by mklink inherits its parent's rules, which D17's check
    // refuses whether the link is followed or not, so without its own rules this case could not
    // tell a followed link from a refused one (plant gt12 passed on Windows that way).
    #[test]
    fn gt12_a_link_in_place_of_the_github_folder_is_never_followed() {
        let real = home();
        let secret = token();
        stored(real.path(), "demo", &secret);
        reads_back_equal(real.path(), "demo", &secret);
        let (sid, _) = rules(&github_folder(real.path()));
        let linked = home();
        std::fs::create_dir_all(linked.path().join(".agentspace")).unwrap();
        let link = github_folder(linked.path());
        junction(&link, &github_folder(real.path()));
        set_owner_only(&link, &sid);
        assert!(
            agentspace_credential::owner_only(&link)
                && agentspace_credential::owner_only(&file_of(linked.path(), "demo")),
            "D17's check alone passes the junction and the file through it"
        );
        assert_eq!(
            failure(github_token(linked.path(), "demo")),
            StateFailure::NotOwnerOnly,
            "A token is not read through a junction"
        );
        assert_eq!(
            failure(store_github_token(
                linked.path(),
                "demo",
                &token_with("B"),
                T0
            )),
            StateFailure::NotOwnerOnly,
            "A token is not stored through a junction"
        );
        reads_back_equal(real.path(), "demo", &secret);
        // `linked` is dropped first, and its removal deletes the junction, never what it names.
    }

    // ---- Removing ----

    #[test]
    fn removing_a_stored_token_deletes_the_file_and_says_so_once() {
        let t = home();
        stored(t.path(), "alpha", &token());
        stored(t.path(), "bravo", &token());
        assert_eq!(remove_github_token(t.path(), "alpha"), Ok(true));
        assert!(!file_of(t.path(), "alpha").exists(), "The file is deleted");
        assert!(matches!(github_token(t.path(), "alpha"), Ok(None)));
        assert_eq!(remove_github_token(t.path(), "alpha"), Ok(false));
        reads_back_equal(t.path(), "bravo", &token());
    }

    #[test]
    fn a_token_stored_again_after_a_removal_reads() {
        let t = home();
        stored(t.path(), "demo", &token_with("one"));
        assert_eq!(remove_github_token(t.path(), "demo"), Ok(true));
        stored(t.path(), "demo", &token_with("two"));
        reads_back_equal(t.path(), "demo", &token_with("two"));
    }

    #[test]
    fn removing_deletes_a_file_that_is_not_in_the_form_too() {
        let t = home();
        stored(t.path(), "demo", &token());
        put_file(t.path(), "demo", "agentspace\n");
        assert_eq!(remove_github_token(t.path(), "demo"), Ok(true));
        assert!(!file_of(t.path(), "demo").exists());
    }
}
