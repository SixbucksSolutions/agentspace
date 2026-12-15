//! A host's fingerprint: what a full provisioning run would send the host now (D162 Q3; docs/state.md,
//! The host registry; docs/operator.md, provision).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A run computes it once, after its step 2's lock and before its step 4**, as five strings or
//!   the reason it could not be made ([`compute`]). A quick start is made only while all five equal
//!   the ones the last full run recorded; a full run records the ones it computed at its start.
//! - **`system`** is the SHA-256 of the platform's host files (`SyncPlan.files`), sorted by name,
//!   each as its name's UTF-8 bytes, one NUL byte, its length as 8 bytes little-endian, then its
//!   bytes ([`system_hash`]). The order the list is given in MUST NOT change it.
//! - **`ca`** is what `sync`'s CA check gives; its failure makes no fingerprint.
//! - **`claude_md`** is the SHA-256 of the laptop's `CLAUDE.md`, or `absent` when `sync`'s own test
//!   finds none (`exists()`, its step 6); a file that is there and cannot be read makes none.
//! - **`localswim`** is `absent` exactly when `sync`'s step 7 skips: no `go`, or no checkout
//!   folder, checked first, and then nothing more runs. Otherwise it is the checkout's commit,
//!   `git rev-parse HEAD`, 40 lowercase hex digits, one space, then `go version`'s output trimmed.
//!   **No `git` while `go` and the checkout are there, a start that fails, an exit that is not 0 or
//!   output not of its form makes no fingerprint**, and a checkout with an uncommitted change that
//!   counts (`git status --porcelain -z` lists an entry [`has_counted_change`] does not pass over:
//!   everything but an untracked path Go never builds, D171 G8, D172 K10) makes none either, with
//!   its own reason. Each `git` runs
//!   with `-C <checkout>` and `GIT_CEILING_DIRECTORIES` set to the checkout's parent, so a checkout
//!   inside another repository never reads that one's commit. The localswim CLI is never built for
//!   it (D162 Q3).
//! - **`operator`** is the SHA-256 of the running operator's own executable, through a seam: the
//!   operator's reads `current_exe`, and a test gives its value. No test hashes an installed
//!   program.
//! - **Every program it starts is started as the operator starts its others** ([`read_output`]):
//!   through `agentspace-run`'s guarded start, which turns execution-speed throttling off right
//!   after the spawn (D161 P1), with the environment `prepare_child_env` gives, a null stdin, a
//!   null stderr, and never through a shell. Its stderr is never shown: a `git` that fails can name
//!   the checkout's path there, and the run's `quick skipped` reason says what failed.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use agentspace_ca::CaEnv;
use agentspace_hosts::{ABSENT, Fingerprint};
use agentspace_operator_api::{Context, HostPlatform};
use sha2::{Digest, Sha256};

use crate::Seams;
use crate::files::Places;

/// One program to start and read: its path, its arguments, its working folder and the variables
/// set on its own environment beside what `prepare_child_env` gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRun {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub dir: PathBuf,
    pub env: Vec<(String, OsString)>,
}

/// Why a run has no fingerprint (D162 Q3, Q5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoFingerprint {
    /// The localswim checkout has an uncommitted change that counts: `git status --porcelain -z`
    /// listed an entry [`has_counted_change`] does not pass over.
    Uncommitted,
    /// A part could not be read: the failure's message, with its `agentspace: ` prefix and its
    /// final period.
    Failed(String),
}

/// No `git` while `go` and the checkout are there.
pub(crate) const GIT_MISSING: &str =
    "agentspace: No git is on PATH, so the localswim checkout's commit cannot be read.";
/// `git rev-parse HEAD` did not start or did not exit 0.
pub(crate) const HEAD_FAILED: &str = "agentspace: Reading the localswim checkout's commit failed.";
/// `git rev-parse HEAD` gave something other than 40 lowercase hex digits and a line end.
pub(crate) const HEAD_NOT_OF_ITS_FORM: &str =
    "agentspace: The localswim checkout's commit is not 40 lowercase hex digits.";
/// `git status --porcelain -z` did not start or did not exit 0.
pub(crate) const STATUS_FAILED: &str =
    "agentspace: Reading the localswim checkout's changes failed.";
/// `go version` did not start or did not exit 0.
pub(crate) const GO_VERSION_FAILED: &str = "agentspace: Reading Go's version failed.";
/// `go version` gave something not of its form.
pub(crate) const GO_VERSION_NOT_OF_ITS_FORM: &str = "agentspace: Go's version is not of its form.";
/// The CA check gave a fingerprint not of its form.
pub(crate) const CA_NOT_OF_ITS_FORM: &str = "agentspace: The CA's fingerprint is not of its form.";
/// The operator's own hash was not of its form.
pub(crate) const OPERATOR_NOT_OF_ITS_FORM: &str =
    "agentspace: The operator's own hash is not of its form.";

/// The SHA-256 of `bytes`, in lowercase hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The `system` part: the SHA-256 of `files` sorted by name, each as its name's UTF-8 bytes, one
/// NUL byte, its length as 8 bytes little-endian, then its bytes.
pub(crate) fn system_hash(files: &[(&str, &[u8])]) -> String {
    let mut sorted: Vec<&(&str, &[u8])> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut hasher = Sha256::new();
    for (name, bytes) in sorted {
        hasher.update(name.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hex(&hasher.finalize())
}

/// The `claude_md` part, for the laptop's `CLAUDE.md` at `path`: `absent` when `sync`'s own test,
/// `exists()`, finds none, and otherwise the SHA-256 of its bytes. One that is there and cannot be
/// read makes no fingerprint.
pub(crate) fn claude_md_part(path: &Path) -> Result<String, NoFingerprint> {
    if !path.exists() {
        return Ok(ABSENT.to_string());
    }
    std::fs::read(path).map(|b| sha256_hex(&b)).map_err(|e| {
        NoFingerprint::Failed(format!(
            "agentspace: Cannot read {}: {}.",
            path.display(),
            crate::provision::error_text(&e)
        ))
    })
}

/// Whether `s` is `n` lowercase hex digits and nothing else.
fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A program's output as one line of text: UTF-8, with one trailing line end (`\n` or `\r\n`)
/// dropped, and `None` for anything else, a second line among it.
fn one_line(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    (!text.contains(['\r', '\n'])).then_some(text)
}

/// Whether `git status --porcelain -z`'s output `status` lists a change that counts (D171 G8, D172
/// K10).
///
/// It works on bytes, since a path need not be UTF-8. Each entry ends in NUL. Empty output is no
/// change. Output whose last byte is not NUL is not of its form and counts.
///
/// An entry is passed over only when it starts with the three bytes `?? ` (an untracked path), some
/// `/`-separated component of its path starts with `.` or `_`, or equals `testdata` exactly, the
/// case-sensitive whole component, and it is not one of [`GIT_OWN_FILES`]. Go passes over files and
/// folders so named when it builds, so such a path does not change the CLI sync builds, but for the
/// limits docs/operator.md, The quick start, names. A folder entry ends in `/`, so its empty last
/// component means nothing. Every other entry counts: any other status, whatever its path, and a
/// rename (`R  to NUL from NUL`) among them.
///
/// The first entry that is not passed over already answers yes, so a rename's second field, which
/// is a bare path with no status, is never read as an entry of its own.
pub fn has_counted_change(status: &[u8]) -> bool {
    if status.is_empty() {
        return false;
    }
    if status.last() != Some(&0) {
        return true;
    }
    let entries = &status[..status.len() - 1];
    entries.split(|b| *b == 0).any(|entry| {
        let Some(path) = entry.strip_prefix(b"?? ") else {
            return true;
        };
        let mut components = path.split(|b| *b == b'/');
        let own = components
            .clone()
            .next_back()
            .is_some_and(|last| GIT_OWN_FILES.contains(&last));
        own || !components
            .any(|c| c.first().is_some_and(|b| *b == b'.' || *b == b'_') || c == b"testdata")
    })
}

/// The files git itself reads, which can hide another change from the list `git status` gives, so an
/// untracked one counts although its name starts with a dot: an untracked `.gitignore` can hide a
/// new file that Go builds, and an untracked `.gitmodules` a changed submodule, with no entry for
/// either.
const GIT_OWN_FILES: [&[u8]; 3] = [b".gitignore", b".gitattributes", b".gitmodules"];

/// The `localswim` part (D162 Q3), read through `seams`: `absent` when `sync`'s step 7 would skip,
/// checked first, and otherwise the checkout's commit, one space and `go version`'s output, each
/// read with [`Seams::read_output`].
pub(crate) fn localswim_part(seams: &Seams) -> Result<String, NoFingerprint> {
    let failed = |message: &str| NoFingerprint::Failed(message.to_string());
    // Exactly when sync's step 7 skips, and then nothing more runs.
    let Some(go) = (seams.find_go)() else {
        return Ok(ABSENT.to_string());
    };
    let checkout = seams.localswim_checkout.as_path();
    if !checkout.is_dir() {
        return Ok(ABSENT.to_string());
    }
    let git = (seams.find_git)().ok_or_else(|| failed(GIT_MISSING))?;
    let ceiling = checkout.parent().unwrap_or(checkout);
    let git_run = |args: &[&str]| ProgramRun {
        program: git.clone(),
        args: ["-C".into(), checkout.as_os_str().to_os_string()]
            .into_iter()
            .chain(args.iter().map(OsString::from))
            .collect(),
        dir: checkout.to_path_buf(),
        env: vec![(
            "GIT_CEILING_DIRECTORIES".to_string(),
            ceiling.as_os_str().to_os_string(),
        )],
    };
    let head =
        (seams.read_output)(&git_run(&["rev-parse", "HEAD"])).ok_or_else(|| failed(HEAD_FAILED))?;
    let head = one_line(&head)
        .filter(|h| is_hex(h, 40))
        .ok_or_else(|| failed(HEAD_NOT_OF_ITS_FORM))?
        .to_string();
    let status = (seams.read_output)(&git_run(&["status", "--porcelain", "-z"]))
        .ok_or_else(|| failed(STATUS_FAILED))?;
    if has_counted_change(&status) {
        return Err(NoFingerprint::Uncommitted);
    }
    let version = (seams.read_output)(&ProgramRun {
        program: go,
        args: vec!["version".into()],
        dir: checkout.to_path_buf(),
        env: Vec::new(),
    })
    .ok_or_else(|| failed(GO_VERSION_FAILED))?;
    let version = one_line(&version)
        .map(str::trim_end)
        .filter(|v| v.starts_with("go") && v.len() > 2)
        .ok_or_else(|| failed(GO_VERSION_NOT_OF_ITS_FORM))?;
    Ok(format!("{head} {version}"))
}

/// The fingerprint a full run would send now (D162 Q3), for a host of `platform`, or why there is
/// none. Every part is read, in the order of the record's parts; the first that could not be read
/// is the reason, and an uncommitted change is the reason only when every part could be read.
pub(crate) fn compute(
    ctx: &Context,
    ca_env: &CaEnv,
    platform: &dyn HostPlatform,
    seams: &Seams,
) -> Result<Fingerprint, NoFingerprint> {
    let system = platform
        .sync_plan()
        .map(|rows| system_hash(rows.files))
        .map_err(|f| NoFingerprint::Failed(f.message));
    let ca = (seams.ca_check)(ctx, ca_env)
        .map_err(|f| NoFingerprint::Failed(f.message))
        .and_then(|ca| {
            let fine = Fingerprint {
                ca: ca.clone(),
                ..placeholder()
            }
            .bad_part()
            .is_none();
            if fine {
                Ok(ca)
            } else {
                Err(NoFingerprint::Failed(CA_NOT_OF_ITS_FORM.to_string()))
            }
        });
    let claude_md = claude_md_part(&Places::new(ctx).claude_md());
    let localswim = localswim_part(seams);
    let operator = (seams.operator_hash)()
        .map_err(NoFingerprint::Failed)
        .and_then(|h| {
            if is_hex(&h, 64) {
                Ok(h)
            } else {
                Err(NoFingerprint::Failed(OPERATOR_NOT_OF_ITS_FORM.to_string()))
            }
        });
    let parts = [system, ca, claude_md, localswim, operator];
    if let Some(NoFingerprint::Failed(message)) = parts
        .iter()
        .filter_map(|p| p.as_ref().err())
        .find(|e| matches!(e, NoFingerprint::Failed(_)))
    {
        return Err(NoFingerprint::Failed(message.clone()));
    }
    let [system, ca, claude_md, localswim, operator] = parts;
    let print = Fingerprint {
        system: system?,
        ca: ca?,
        claude_md: claude_md?,
        localswim: localswim?,
        operator: operator?,
    };
    // Every part is made of its form above; a part that is not would make the record not valid.
    match print.bad_part() {
        None => Ok(print),
        Some(part) => Err(NoFingerprint::Failed(format!(
            "agentspace: The fingerprint's {part} is not of its form."
        ))),
    }
}

/// A fingerprint each of whose parts is of its form, for checking one part alone.
fn placeholder() -> Fingerprint {
    let zeros = "0".repeat(64);
    Fingerprint {
        system: zeros.clone(),
        ca: format!("SHA256:{}", "A".repeat(43)),
        claude_md: ABSENT.to_string(),
        localswim: ABSENT.to_string(),
        operator: zeros,
    }
}

/// The operator's `read_output`: starts `run.program` with its arguments, in its folder, with its
/// variables and the environment `prepare_child_env` gives, a null stdin, its stdout read and a
/// null stderr, through `agentspace-run`'s guarded start, which turns execution-speed throttling
/// off right after the spawn (D161 P1). Its stdout when it started and exited 0, and `None`
/// otherwise. **Its stderr MUST NOT reach the person**: a `git` that fails, such as one that finds
/// the checkout's ownership dubious, names the checkout's path there, and the run's `quick
/// skipped` reason already says what failed.
#[doc(hidden)]
pub fn read_output(run: &ProgramRun) -> Option<Vec<u8>> {
    let mut cmd = Command::new(&run.program);
    cmd.args(&run.args)
        .current_dir(&run.dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (name, value) in &run.env {
        cmd.env(name, value);
    }
    agentspace_run::prepare_child_env(&mut cmd);
    let child = agentspace_run::start_guarded(&mut cmd).ok()?;
    let out = child.wait_with_output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// The operator's `operator_hash`: the SHA-256 of the running executable, `current_exe`
/// ([`file_hash`]). A program that cannot be found or read gives the failure's message.
pub(crate) fn operator_hash() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| cannot_read_operator(&e))?;
    file_hash(&exe).map_err(|e| cannot_read_operator(&e))
}

fn cannot_read_operator(e: &std::io::Error) -> String {
    format!(
        "agentspace: The operator's own program cannot be read: {}.",
        crate::provision::error_text(e)
    )
}

/// The SHA-256 of the file at `path`, in lowercase hex, read in pieces of 64 KiB.
pub(crate) fn file_hash(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Scratch;

    /// SHA-256 of nothing.
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn the_system_hash_is_of_each_file_framed_by_its_name_and_length() {
        assert_eq!(system_hash(&[]), EMPTY);
        // One file: its name, a NUL, its length in 8 bytes little-endian, then its bytes.
        let mut framed = b"a\0".to_vec();
        framed.extend_from_slice(&1u64.to_le_bytes());
        framed.extend_from_slice(b"x");
        assert_eq!(system_hash(&[("a", b"x")]), sha256_hex(&framed));
        // A name and a body that run together another way are another hash.
        assert_ne!(system_hash(&[("ab", b"c")]), system_hash(&[("a", b"bc")]));
        assert_ne!(
            system_hash(&[("a", b"b"), ("c", b"")]),
            system_hash(&[("a", b""), ("bc", b"")])
        );
    }

    #[test]
    fn the_system_hash_does_not_depend_on_the_order_given_and_sees_one_byte() {
        let files: [(&str, &[u8]); 3] = [
            ("install.sh", b"#!/bin/bash\necho one\n"),
            ("agentspace-idle.service", b"[Unit]\n"),
            ("bin/agentspace-touch", b"#!/bin/sh\n"),
        ];
        let forward = system_hash(&files);
        let mut reversed = files;
        reversed.reverse();
        assert_eq!(system_hash(&reversed), forward);
        let rotated = [files[1], files[2], files[0]];
        assert_eq!(system_hash(&rotated), forward);
        assert!(forward.len() == 64 && is_hex(&forward, 64));
        // One byte changed, added or taken away in one file, or one name changed.
        let changed: [(&str, &[u8]); 3] = [files[0], (files[1].0, b"[Unit]\r"), files[2]];
        let longer: [(&str, &[u8]); 3] = [files[0], (files[1].0, b"[Unit]\n\n"), files[2]];
        let renamed: [(&str, &[u8]); 3] =
            [files[0], ("agentspace-idle.servicf", files[1].1), files[2]];
        for other in [&changed, &longer, &renamed] {
            assert_ne!(system_hash(other), forward);
        }
        assert_ne!(system_hash(&files[..2]), forward);
        // Every platform's own files make a hash of the form.
        for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            let seam = agentspace_platforms::for_platform(platform).unwrap();
            let rows = seam.sync_plan().unwrap();
            assert!(is_hex(&system_hash(rows.files), 64), "{platform}");
        }
    }

    #[test]
    fn claude_md_is_absent_hashed_or_unreadable() {
        let dir = Scratch::new("fingerprint-claude-md");
        let path = dir.path().join("CLAUDE.md");
        assert_eq!(claude_md_part(&path), Ok(ABSENT.to_string()));
        std::fs::write(&path, b"").unwrap();
        assert_eq!(claude_md_part(&path), Ok(EMPTY.to_string()));
        std::fs::write(&path, b"# Notes\n").unwrap();
        assert_eq!(claude_md_part(&path), Ok(sha256_hex(b"# Notes\n")));
        // A folder by that name is there and cannot be read: no fingerprint.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        match claude_md_part(&path) {
            Err(NoFingerprint::Failed(m)) => {
                assert!(m.starts_with("agentspace: Cannot read "), "{m}");
                assert!(m.ends_with('.') && !m.ends_with(".."), "{m}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_hash_is_its_sha256_read_in_pieces() {
        let dir = Scratch::new("fingerprint-file-hash");
        let path = dir.path().join("program");
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(file_hash(&path).unwrap(), sha256_hex(&bytes));
        std::fs::write(&path, b"").unwrap();
        assert_eq!(file_hash(&path).unwrap(), EMPTY);
        assert!(file_hash(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn one_line_takes_one_line_end_and_nothing_else() {
        assert_eq!(one_line(b"abc\n"), Some("abc"));
        assert_eq!(one_line(b"abc\r\n"), Some("abc"));
        assert_eq!(one_line(b"abc"), Some("abc"));
        assert_eq!(one_line(b"abc\n\n"), None);
        assert_eq!(one_line(b"a\nb\n"), None);
        assert_eq!(one_line(b"a\rb"), None);
        assert_eq!(one_line(b"\xff\n"), None);
    }

    /// The starts the code makes outside its tests: every one through `start_guarded`, and none
    /// through `spawn`, `output` or `status` itself (D161 P1).
    fn unguarded_starts(source: &str) -> Vec<&str> {
        let code = source.split("#[cfg(test)]").next().unwrap();
        code.lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| {
                [".spawn()", ".output()", ".status()", "Command::spawn("]
                    .iter()
                    .any(|start| line.contains(start))
            })
            .collect()
    }

    #[test]
    fn every_program_is_started_through_the_guarded_start() {
        let source = include_str!("fingerprint.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert_eq!(
            code.matches("agentspace_run::start_guarded(&mut cmd)")
                .count(),
            1
        );
        assert_eq!(
            code.matches("agentspace_run::prepare_child_env(&mut cmd)")
                .count(),
            1
        );
        assert!(code.contains(".stdin(Stdio::null())"));
        // Its stderr is never shown (a failing `git` names the checkout's path there).
        assert!(code.contains(".stderr(Stdio::null())"));
        assert!(!code.contains("Stdio::inherit()"));
        assert_eq!(unguarded_starts(source), Vec::<&str>::new());
        // The check finds a planted start.
        assert_eq!(unguarded_starts("let o = cmd.output()?;\n").len(), 1);
        assert_eq!(unguarded_starts("let c = cmd.spawn()?;\n").len(), 1);
    }

    // The test of `read_output`, which starts real programs, is in tests/fingerprint_read_output.rs,
    // its own binary, so that no child it forks can hold another test's lock (D162 R2; #0402).
}
