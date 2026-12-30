//! The token push: its portable half, and its Windows half (docs/operator.md, The token push; D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The portable half (v0.06-T01) is everything about the push that is not a Windows call: when it
//! runs and when it is due, what the laptop reads (the receipt, and the Bot credential, `bot.json`,
//! down to its `token_dpapi_hex` member's bytes, and the host's project's GitHub token),
//! the content and the stamp, the ssh's arguments and remote command, what
//! the laptop checks in the box's answer, and every warning, through the pinned [`Say`]. What
//! needs Windows, touches the disk or starts a program is behind three small traits: [`Files`],
//! [`Unprotect`] and [`SshRun`].
//!
//! The Windows half (v0.06-T02) implements them: [`DpapiUnprotect`] (`CryptUnprotectData`),
//! [`SystemSsh`] (the push's one ssh, its pipes, its 20-second limit and the tree kill through the
//! Windows API) and [`SystemFiles`] (the stamp's atomic replace), and wires them to
//! [`push_with_host_zone`] in [`push_using_with_host`], which the operator's `up` calls, and which
//! `sync` reaches through [`push_to_host`] and the ProxyCommand through [`push_to_host_using`].
//!
//! # The public API
//!
//! - Every push is to one host, named by its host name, which keeps its own stamp
//!   ([`stamp_path_for`]): [`push_to_host`], [`push_to_host_using`], [`push_using_with_host`],
//!   [`push_with_host`] and [`push_with_host_zone`] never fail a command and return their
//!   [`Outcome`] where a test needs it. The host name is its folder's name, `<project>` on
//!   `linux/arm64` and `<project>.<os>-<arch>` on any other platform (D91), and a name that is not
//!   [`host_name_is_valid`] is refused. **There is no push without a host** (D128): v0.06's root
//!   stamp, `%USERPROFILE%\.agentspace\localswim-pushed.json`, is no host's, and nothing reads or
//!   writes it.
//! - A host's platform (v0.12, D91, D101): [`parse_host_name`] and [`host_platform`] read it from
//!   the host's name, and the push takes the platform's rows from
//!   `agentspace_platforms::for_platform` alone. [`push_with_host_zone`] adds the laptop's Windows
//!   zone ID, which a host not on Linux is given, and [`push_on`] takes the platform as a
//!   [`HostPlatform`], so a test MAY pass a stand-in.
//! - A project's GitHub token (D181 G5, G7; #0491): [`push_on_with_github`] is [`push_on`] with
//!   its reader and clock as a [`GithubSeam`], which a test MAY replace; [`push_on`] passes the
//!   real reader and the system clock. The token is read for a host of every platform, a Windows
//!   one since v1.15 (D206 K; #0551), and goes on the content's third line
//!   ([`content_with_github`]). [`GithubToken`] and [`StateFailure`] are the reader's types.
//! - [`Seams`], holding the three traits and the zone: [`Files`] (with [`FileRead`], and
//!   [`StdFiles`], a portable `Files` that T02 MAY use or replace), [`Unprotect`] and [`SshRun`]
//!   (with [`SshResult`]).
//! - The push's ssh's stderr (v0.08, #0167): [`SshStderr`], which a caller gives
//!   [`SystemSsh::with_stderr`] through its `configure`, inherited by default and relayed in the
//!   ProxyCommand's caller mode; [`StderrFilter`], the relay's line rule, which drops
//!   [`HOST_READY_LINE`]; and [`StderrSink`], where the relayed lines go.
//! - [`Token`], [`Bearer`] and [`Content`], the three types that hold the token; each redacts it in
//!   `Debug`, has no `Display` and zeroes it when dropped. [`Token::bearer`] gives the [`Bearer`],
//!   `Bearer <token>`, for the board read's `Authorization` header alone (docs/lease-api.md, The
//!   board read; architect, 2026-11-25, for v0.11-T02, pin P1).
//! - The steps, for a caller that needs one alone: [`receipt_path`], [`parse_receipt`] and
//!   [`Receipt`]; [`credential_path`], [`parse_credential_blob`] and [`read_token`];
//!   [`check_zone`], the zone's guard; [`content`] and [`content_with_github`]; [`fn@stamp`],
//!   [`stamp_path_for`],
//!   [`parse_stamp_file`] and [`stamp_file_bytes`]; [`alias_is_valid`] and [`ssh_args`]. The
//!   remote half is the host's platform's row of the seam, `remote_command(push_script(zone))`,
//!   on every platform, both Linux ones included (D101's change at T03's start): this crate keeps
//!   no copy of its text.
//! - The warnings' texts, as a person's command prints them: [`COULD_NOT_READ`], [`NO_ZONE`],
//!   [`TIMED_OUT`], [`LEFT_RUNNING`], [`NOT_CONFIRMED`], [`zone_not_taken`], [`COULD_NOT_SEND`], [`stamp_not_written`], [`BAD_ALIAS`] and [`BAD_HOST`];
//!   the GitHub token's [`github_not_read`] (with [`GITHUB_TOKEN_NOT_SENDABLE`]),
//!   [`github_token_ages`], [`github_token_ran_out`] and [`github_not_installed`]; and the
//!   progress line [`SENDING`]. In
//!   caller mode, [`Say`] rewrites `the instance`.
//!
//! The zone is `agentspace-zone`'s: [`Seams::zone`] gives it already mapped and checked, and this
//! crate only guards it again before it goes on a command line.
//!
//! # Secrecy (operator.md, Secrecy)
//!
//! The token MUST travel only to two places: the push's stdin, and the board read's
//! `Authorization` header (docs/lease-api.md, The board read), and nowhere else. This crate passes
//! it to nothing but [`SshRun::run`]'s `stdin` and, through [`Token::bearer`], to the [`Bearer`]
//! that the board read sends as that header; it puts it in no argument, environment variable,
//! file, message or panic, and keeps it only in [`Token`], [`Bearer`] and [`Content`], which never
//! print it. **A project's GitHub token MUST travel only on the push's stdin** (D181 G5): this
//! crate keeps it only in [`GithubToken`] and [`Content`], which never print it, and passes it to
//! nothing but [`SshRun::run`]'s `stdin`. No warning quotes the failure behind it: each is a fixed
//! text, but for [`github_not_read`], which quotes the reader's own sentence, one that names no
//! path and no token. A [`SshRun`] MUST write `stdin` to the ssh's stdin
//! pipe and nowhere else, and an [`Unprotect`] MUST hand the plaintext to nothing but its return
//! value. The `Debug` of [`FileRead`] and [`SshResult`] gives byte counts, never the bytes, so
//! that no file's content and nothing the box printed reaches a log through them.

#![deny(unsafe_code)]

mod boxside;
mod credential;
// The Windows half's calls, and the only module with `unsafe` (the Windows one, `win.rs`). On any
// other system `other.rs` stands in, which is NOT THE CONTRACT'S: it exists so that the crate
// builds and its portable logic is tested on Linux.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "Windows has no safe call for DPAPI, for the end of a whole process tree or for what a pipe holds"
)]
#[path = "win.rs"]
mod platform;
#[cfg(not(windows))]
#[path = "other.rs"]
mod platform;
mod receipt;
mod relay;
mod stamp;
mod system;
mod text;
mod zone;

pub use agentspace_operator_api::{Context, Say};
pub use boxside::{alias_is_valid, ssh_args};
pub use credential::{parse_credential_blob, read_token};
// The reader of a project's GitHub token is agentspace-state's (D182 L4, #0490).
pub use agentspace_state::{GithubToken, StateFailure, Unwritten};
pub use receipt::{Receipt, parse_receipt};
pub use relay::{HOST_READY_LINE, SshStderr, StderrFilter, StderrSink};
pub use stamp::{content, content_with_github, parse_stamp_file, stamp, stamp_file_bytes};
pub use system::{
    DpapiUnprotect, Lookup, NO_PROOF_OPTION, NO_START_VAR, SSH_LIMIT, STDOUT_WAIT, SystemFiles,
    SystemSsh, end_process_tree, push_to_host, push_to_host_using, push_using_with_host,
};
pub use zeroize::Zeroizing;
pub use zone::check_zone;

use agentspace_operator_api::{HostPlatform, Mode};
use agentspace_state::{WriteFailure, system_code};
use boxside::Answer;
use std::ffi::OsString;
use std::fmt;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

/// The push's progress line. In caller mode it prints nothing.
pub const SENDING: &str = "Sending the localswim Bot token to the instance...";
/// The receipt or the credential could not be read or was refused, or the URL or the token is
/// missing, empty, or holds a CR, an LF or a NUL.
pub const COULD_NOT_READ: &str = "agentspace: Could not read the localswim Bot token; the board will not work on the box this session.";
/// A due push with the empty zone.
pub const NO_ZONE: &str =
    "agentspace: Could not work out the laptop's time zone; times on the box stay in its own zone.";
/// The ssh ran past the 20 seconds and its tree was stopped.
pub const TIMED_OUT: &str = "agentspace: Sending the localswim token took over 20 seconds and was stopped; the board will not work on the box this session.";
/// The ssh ran past the 20 seconds and could not be stopped whole (#0672).
pub const LEFT_RUNNING: &str = "agentspace: Sending the localswim token took over 20 seconds, and its ssh could not be stopped, so it may still run; the board will not work on the box this session.";
/// A non-zero exit, or no first hash line carrying the expected hash.
pub const NOT_CONFIRMED: &str = "agentspace: The instance did not confirm the localswim token; the board will not work on the box this session.";
/// Any other failure: an ssh that cannot be started, or a stamp that cannot be written.
pub const COULD_NOT_SEND: &str = "agentspace: Could not send the localswim token; the board will not work on the box this session.";
/// The warning right after [`COULD_NOT_SEND`] for a stamp that cannot be written: which step failed, and
/// the system's error number where it gave one (D252 A12). It names no path.
pub fn stamp_not_written(why: Unwritten) -> String {
    format!("agentspace: The push's stamp could not be written: {why}.")
}

/// An alias that breaks `-Alias`'s rule and still reached the push, by any path but the command
/// line (architect, 2026-11-19, for E0.06-T01-S04).
pub const BAD_ALIAS: &str = "agentspace: The SSH host alias for the localswim token is not valid; the board will not work on the box this session.";

/// A host's name that is not a host name, which reached a push for a host (see
/// [`host_name_is_valid`]), or a platform that is not the one the name names. Its text names no
/// path and no value.
pub const BAD_HOST: &str =
    "agentspace: The host's name is not valid; the board will not work on that host this session.";

/// The warning for a zone the box did not take.
pub fn zone_not_taken(zone: &str) -> String {
    format!(
        "agentspace: The instance did not take the time zone {zone}; times on the box stay in its own zone."
    )
}

/// The warning for a project's GitHub token that could not be read, or that cannot be sent
/// (architect, 2026-12-17, for #0491, ruling (a)): `sentence` is the reader's failure's `Display`
/// with one trailing `.` removed, or [`GITHUB_TOKEN_NOT_SENDABLE`]. The push then sends its two
/// lines, which remove the host's copy (operator.md, What the host does).
pub fn github_not_read(project: &str, sentence: &str) -> String {
    format!(
        "agentspace: Could not read {project}'s GitHub token ({sentence}); gh and git on the host will not use it this session."
    )
}

/// [`github_not_read`]'s sentence for a token that is empty or holds a CR, an LF or a NUL, any of
/// which would break the content's framing.
pub const GITHUB_TOKEN_NOT_SENDABLE: &str = "it is empty or holds a CR, an LF or a NUL";

/// The line that follows a failed push's warning when the content held the project's GitHub token
/// (architect, 2026-12-17, for #0491, fix pass 4): after [`NOT_CONFIRMED`], [`TIMED_OUT`], [`LEFT_RUNNING`], or
/// [`COULD_NOT_SEND`] for a remote half that cannot be built or an ssh that cannot be started. It
/// is a warning like the one it follows, through the same [`Say::warning`], in the same modes.
/// It is not printed where no content was built ([`BAD_HOST`], [`BAD_ALIAS`],
/// [`COULD_NOT_READ`]), nor after a host confirmed the content's hash ([`zone_not_taken`], or
/// [`COULD_NOT_SEND`] for a stamp that cannot be written), since that hash covers the token.
pub fn github_not_installed(project: &str) -> String {
    format!(
        "agentspace: {project}'s GitHub token may not have reached the host either; gh and git there use whatever copy it had before, if any."
    )
}

/// G7's warning for a token at least 351 days old that has not run out yet (D181 G7): `day` is
/// the day it runs out, its stored time and 366 days, as a UTC date `YYYY-MM-DD`.
pub fn github_token_ages(project: &str, day: &str) -> String {
    format!(
        "agentspace: {project}'s GitHub token runs out on {day}; store a new one with agentspace-operator github-token -Project {project}."
    )
}

/// G7's warning for a token on or after the day it runs out (D181 G7), `day` as
/// [`github_token_ages`] gives it.
pub fn github_token_ran_out(project: &str, day: &str) -> String {
    format!(
        "agentspace: {project}'s GitHub token ran out on {day}; store a new one with agentspace-operator github-token -Project {project}."
    )
}

/// Seconds in a day, for G7's ages.
const DAY_SECONDS: i64 = 86_400;
/// G7's age from which the push warns (D181 G7).
const GITHUB_WARN_DAYS: i64 = 351;
/// G7's lifetime of a fine-grained token, after which it has run out (D181 G2).
const GITHUB_LIFE_DAYS: i64 = 366;

/// The proleptic Gregorian date of a count of days since 1970-01-01, as `(year, month, day)`:
/// Howard Hinnant's `civil_from_days`, in whole-number arithmetic alone.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = yoe + era * 400 + i64::from(month <= 2);
    // Both are in range by the bounds above, so the conversions never fail.
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// The UTC date of `unix_seconds`, as `YYYY-MM-DD`.
fn utc_date(unix_seconds: i64) -> String {
    let (year, month, day) = civil_from_days(unix_seconds.div_euclid(DAY_SECONDS));
    format!("{year:04}-{month:02}-{day:02}")
}

/// G7's warning for a token stored at `stored_at` when it is `now` (UTC Unix seconds both), or
/// `None` while it is younger than 351 days.
fn github_age_warning(project: &str, stored_at: i64, now: i64) -> Option<String> {
    if now.saturating_sub(stored_at) < GITHUB_WARN_DAYS * DAY_SECONDS {
        return None;
    }
    let runs_out = stored_at.saturating_add(GITHUB_LIFE_DAYS * DAY_SECONDS);
    let day = utc_date(runs_out);
    Some(if now >= runs_out {
        github_token_ran_out(project, &day)
    } else {
        github_token_ages(project, &day)
    })
}

/// The system clock as UTC Unix seconds; a clock before 1970 reads as 0.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The project's GitHub token reader and the clock, as the push takes them (D181 G5, G7).
/// [`push_on`] passes the real reader and the system clock; a test MAY pass stand-ins.
pub struct GithubSeam<'a> {
    /// The reader, `agentspace_state::github_token`'s signature: the home folder (`ctx.home`) and
    /// the host's project. Called at most once per push, whatever the host's platform.
    #[expect(
        clippy::type_complexity,
        reason = "The signature of `agentspace_state::github_token`, written out whole and not behind an alias"
    )]
    pub read: &'a dyn Fn(&Path, &str) -> Result<Option<GithubToken>, StateFailure>,
    /// Now, as UTC Unix seconds, for G7's age.
    pub now: &'a dyn Fn() -> i64,
}

/// The Bot token. Its `Debug` redacts it, it has no `Display`, and it is zeroed when dropped.
pub struct Token(pub(crate) Zeroizing<String>);

impl Token {
    /// The token's text, for [`content`] and [`Token::bearer`] alone. It is not public: outside
    /// this crate a token can only go to the two places it MUST go and nowhere else, the push's
    /// stdin through [`content`], and the board read's `Authorization` header through
    /// [`Token::bearer`] (docs/lease-api.md, The board read).
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    /// The `Authorization` header's value for the board read, exactly `Bearer <token>`
    /// (docs/lease-api.md, The board read; architect, 2026-11-25, for v0.11-T02, pin P5).
    pub fn bearer(&self) -> Bearer {
        let token = self.expose();
        // Room for the whole value at once, so no reallocation leaves a copy of the token behind.
        let mut value = Zeroizing::new(String::with_capacity(BEARER_PREFIX.len() + token.len()));
        value.push_str(BEARER_PREFIX);
        value.push_str(token);
        Bearer(value)
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// The scheme and space before the token in [`Bearer`].
const BEARER_PREFIX: &str = "Bearer ";

/// The board read's `Authorization` header value, `Bearer <token>` (architect, 2026-11-25, for
/// v0.11-T02, pin P5). Its `Debug` redacts it, it has no `Display` and no `Clone`, and it is zeroed
/// when dropped.
pub struct Bearer(Zeroizing<String>);

impl Bearer {
    /// The header value's text, for an HTTP `Authorization` header alone, the one place besides
    /// the push's stdin that the token MUST go (docs/lease-api.md, The board read).
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Bearer {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Bearer(<redacted>)")
    }
}

/// The content, the two lines that carry the URL and the token. Its `Debug` redacts it, and it is
/// zeroed when dropped.
pub struct Content(pub(crate) Zeroizing<Vec<u8>>);

impl Content {
    /// The content's bytes, for the push's stdin and nothing else.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Content(<redacted>)")
    }
}

/// One whole-file read. Its `Debug` gives the bytes' count, never the bytes: a file read here is
/// the receipt or the credential, and no message or log may quote either (operator.md, Secrecy).
#[derive(Clone, PartialEq, Eq)]
pub enum FileRead {
    /// Nothing exists at the path, neither a file nor a folder.
    Missing,
    /// Something is there and cannot be read as a file: a folder, a file the user may not read,
    /// or one held without sharing read access.
    Unreadable,
    /// The file's bytes.
    Bytes(Vec<u8>),
}

impl fmt::Debug for FileRead {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            FileRead::Missing => f.write_str("Missing"),
            FileRead::Unreadable => f.write_str("Unreadable"),
            FileRead::Bytes(bytes) => write!(f, "Bytes(<{} bytes>)", bytes.len()),
        }
    }
}

/// The laptop's files, as the push reads and writes them.
pub trait Files {
    /// Reads a whole file afresh. It MUST NOT keep what it read for a later push.
    fn read(&self, path: &Path) -> FileRead;
    /// Replaces the stamp file with `bytes` atomically (docs/state.md, The push stamp; Replacing
    /// a file), creating its folder if needed. When it could not, it says which step failed, and the
    /// push warns "Could not send" and then [`stamp_not_written`].
    fn write_stamp(&self, path: &Path, bytes: &[u8]) -> Result<(), Unwritten>;
}

/// The portable [`Files`], with std's own calls.
///
/// - `read` is `agentspace_state::read_state`, which on Windows opens the file sharing read, write and
///   delete, and waits for one that is being replaced (docs/state.md, A file that is being replaced).
///   It gives `Missing` when nothing exists at the path (a folder on the way that is not a folder
///   included), and `Unreadable` for anything else that cannot be read as a file.
/// - `write_stamp` creates the folder if needed, writes the whole content to
///   `<file name>.<hex>.tmp` in the same folder, flushes it, and renames it over the file with
///   `std::fs::rename`, which on current Windows is the POSIX rename docs/state.md, Replacing a
///   file, asks for. The temporary file is removed when anything fails before the rename. It is
///   one attempt, with no retry, and a failure is named by the steps of
///   [`agentspace_state::WriteFailure`].
#[derive(Debug, Clone, Copy, Default)]
pub struct StdFiles;

impl Files for StdFiles {
    fn read(&self, path: &Path) -> FileRead {
        read_file(path)
    }

    fn write_stamp(&self, path: &Path, bytes: &[u8]) -> Result<(), Unwritten> {
        use std::io::Write;
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(WriteFailure::NoFileName.into());
        };
        make_folder(dir)?;
        let mut temp_name = name.to_os_string();
        temp_name.push(format!(".{}.tmp", unique_hex()));
        let temp = dir.join(temp_name);
        let written = (|| -> Result<(), WriteFailure> {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(|e| WriteFailure::CannotMakeTemporary(system_code(&e)))?;
            f.write_all(bytes)
                .map_err(|e| WriteFailure::CannotWriteTemporary(system_code(&e)))?;
            f.sync_all()
                .map_err(|e| WriteFailure::CannotFlushTemporary(system_code(&e)))?;
            drop(f);
            std::fs::rename(&temp, path).map_err(|e| {
                if path.is_dir() {
                    WriteFailure::FolderInItsPlace
                } else {
                    // A rename that the system was asked for always gives a number.
                    WriteFailure::CannotReplace(system_code(&e).unwrap_or(0))
                }
            })
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        written.map_err(Unwritten::from)
    }
}

/// Makes `dir`, the stamp's folder, and every missing folder above it. The empty path is the working
/// folder.
pub(crate) fn make_folder(dir: &Path) -> Result<(), Unwritten> {
    if dir.as_os_str().is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| Unwritten::CannotMakeFolder(system_code(&e)))
}

/// Hex that no other temporary file of this process, and almost surely no other process's, has:
/// the process ID, the time and a counter. `create_new` refuses a name that exists anyway.
fn unique_hex() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{nanos:x}{count:x}", std::process::id())
}

pub(crate) fn read_file(path: &Path) -> FileRead {
    match agentspace_state::read_state(path) {
        Ok(bytes) => FileRead::Bytes(bytes),
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
                // A dangling link is something at the path.
                if std::fs::symlink_metadata(path).is_ok() {
                    FileRead::Unreadable
                } else {
                    FileRead::Missing
                }
            }
            _ => FileRead::Unreadable,
        },
    }
}

/// The decryption of the credential's DPAPI blob (operator.md, The Bot credential):
/// `CryptUnprotectData` on Windows, which [`DpapiUnprotect`] implements.
pub trait Unprotect {
    /// The plaintext, the token in UTF-16LE, or `None` when the call fails.
    fn unprotect(&self, blob: &[u8]) -> Option<Zeroizing<Vec<u8>>>;
}

/// How the push's ssh ended. Its `Debug` gives the stdout's byte count, never the bytes, so that
/// the output of a box that broke its own rule and printed the content reaches no log through it.
#[derive(Clone, PartialEq, Eq)]
pub enum SshResult {
    /// It could not be started at all.
    CouldNotStart,
    /// It ran past the 20 seconds, and it and every process descended from it were stopped.
    TimedOut,
    /// It ran past the 20 seconds, and it or a process descended from it may still run: the system
    /// refused to end one, or did not say which there are.
    LeftRunning,
    /// It exited on its own: its exit code, and its stdout (empty when the stdout did not end
    /// within 10 more seconds).
    Exited { code: i32, stdout: Vec<u8> },
}

impl fmt::Debug for SshResult {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SshResult::CouldNotStart => f.write_str("CouldNotStart"),
            SshResult::TimedOut => f.write_str("TimedOut"),
            SshResult::LeftRunning => f.write_str("LeftRunning"),
            SshResult::Exited { code, stdout } => write!(
                f,
                "Exited {{ code: {code}, stdout: <{} bytes> }}",
                stdout.len()
            ),
        }
    }
}

/// The push's one ssh (operator.md, What the laptop sends, steps 2 to 5), which [`SystemSsh`]
/// implements.
pub trait SshRun {
    /// Starts ssh with `args`, exactly these and in this order, under the 20-second limit: a pipe
    /// for its stdin and one for its stdout, and its stderr the operator's, or in the
    /// ProxyCommand's caller mode the relay its caller chose ([`SshStderr`]). Writes `stdin` to it
    /// and closes it, inside the limit. `stdin` is the content, which holds the token: it MUST go
    /// nowhere else.
    fn run(&self, args: &[&str], stdin: &[u8]) -> SshResult;
}

/// What the push needs from outside this crate.
pub struct Seams<'a> {
    pub files: &'a dyn Files,
    pub unprotect: &'a dyn Unprotect,
    pub ssh: &'a dyn SshRun,
    /// The time zone (operator.md, The time zone), as `agentspace_zone::zone` gives it: the
    /// laptop's zone, or `AGENTSPACE_TIMEZONE`'s value in its place, already mapped and checked
    /// (steps 1 to 3); `None` for the empty zone. Called once for each push considered, after
    /// the credential is read. The push checks step 3 again as a guard ([`check_zone`]), and
    /// maps no legacy name itself (architect, 2026-11-19, for E0.06-T01-S04).
    pub zone: &'a dyn Fn() -> Option<String>,
}

/// How a push ended. `Nested`, `NoReceipt`, `NotDue` and `Pushed` print no warning of their own;
/// every other outcome prints the one it names. The GitHub token's warnings ([`github_not_read`],
/// [`github_token_ages`] and [`github_token_ran_out`]) are no outcome's: each MAY print beside any
/// outcome of a push that read the token ([`push_on_with_github`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A nested `up`, not forced: nothing read, nothing printed.
    Nested,
    /// No `LOCALAPPDATA`, or nothing at the receipt's path: skipped without a message.
    NoReceipt,
    /// [`COULD_NOT_READ`].
    CouldNotRead,
    /// The stored stamp matches: nothing sent, nothing printed.
    NotDue,
    /// [`BAD_ALIAS`]: an alias that breaks `-Alias`'s rule. Nothing read, no [`SENDING`] line.
    /// Also [`BAD_HOST`]: a host's name that is not a host name ([`host_name_is_valid`]), which is
    /// the same kind of skip (a name that breaks its rule, refused before anything is read or
    /// written), so it has no outcome of its own (architect to confirm, E0.07-T02-S04 review).
    BadAlias,
    /// [`COULD_NOT_SEND`]: an ssh that could not be started, a stamp that could not be written, or
    /// a platform's remote half that could not be made.
    CouldNotSend,
    /// [`TIMED_OUT`], or [`LEFT_RUNNING`].
    TimedOut,
    /// [`NOT_CONFIRMED`].
    NotConfirmed,
    /// The token was confirmed and the zone was not: [`zone_not_taken`].
    ZoneNotTaken,
    /// Confirmed, and the stamp written.
    Pushed,
}

/// The receipt's path, `<LOCALAPPDATA>\localswim-v2\service.json`, or `None` when
/// `LOCALAPPDATA` is unset, empty or only whitespace. A relative value stays relative, so the
/// read resolves it against the working folder.
pub fn receipt_path(ctx: &Context) -> Option<PathBuf> {
    let dir = ctx.local_app_data.as_ref()?;
    if dir.as_os_str().to_string_lossy().trim().is_empty() {
        return None;
    }
    Some(dir.join("localswim-v2").join("service.json"))
}

/// `bot.json`'s path: `credential_directory`, then a separator unless it already ends in `\` or
/// `/`, then `bot.json`, taken literally (localswim's `docs/windows-operations.md`, "The credential
/// files": the file names are fixed).
pub fn credential_path(credential_directory: &str) -> PathBuf {
    let mut p = OsString::from(credential_directory);
    if !credential_directory.ends_with(['\\', '/']) {
        p.push(MAIN_SEPARATOR.to_string());
    }
    p.push("bot.json");
    PathBuf::from(p)
}

/// The stamp file's path for one host (docs/state.md, A host's push stamp; architect, 2026-11-20,
/// for v0.07-T02): `%USERPROFILE%\.agentspace\hosts\<host name>\localswim-pushed.json`, the host
/// name being its folder's name: `<project>` on `linux/arm64`, and `<project>.<os>-<arch>` on every
/// other platform (D91; operator.md, A host's platform and its names). `AGENTSPACE_STATE_DIR` does
/// not move it. A push for a host MUST read and write its own stamp alone, never another host's nor
/// another platform's, and no push reads or writes v0.06's root stamp (D128).
///
/// **The caller MUST pass a valid host name** ([`host_name_is_valid`]): this function does no
/// check, and a name such as `..` or the empty string resolves outside the host's folder or into
/// `hosts\` itself. Every push goes through [`push_on`], which refuses any other name before it
/// calls this.
pub fn stamp_path_for(ctx: &Context, host: &str) -> PathBuf {
    ctx.home
        .join(".agentspace")
        .join("hosts")
        .join(host)
        .join("localswim-pushed.json")
}

/// The platform every host had before v0.12, and the one a host name without a `.` names (D91).
pub const LINUX_ARM64: &str = "linux/arm64";

/// Whether `project` is the host registry's normalized form, `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`
/// with no trailing newline: 1 to 32 bytes of lowercase ASCII letters, digits and hyphens, that
/// neither begin nor end with a hyphen.
fn project_is_valid(project: &str) -> bool {
    let bytes = project.as_bytes();
    let edge = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let (Some(&first), Some(&last)) = (bytes.first(), bytes.last()) else {
        return false;
    };
    bytes.len() <= 32 && edge(first) && edge(last) && bytes.iter().all(|&b| edge(b) || b == b'-')
}

/// The normalized platform a name part names: exactly `linux-amd64` or `windows-amd64`, the name
/// parts of D91's two non-default platforms, written `<os>-<arch>` (operator.md, A host's platform
/// and its names: `linux/arm64` never appears in a name; pin P3 of v0.12-T03). A name part is
/// compared exactly, so `linux-arm64`, an upper-case one and `windows-arm64` name none.
fn platform_of_name_part(part: &str) -> Option<&'static str> {
    match part {
        "linux-amd64" => Some("linux/amd64"),
        "windows-amd64" => Some("windows/amd64"),
        _ => None,
    }
}

/// A host name's project and normalized platform (operator.md, A host's platform and its names;
/// architect, 2026-11-26, for v0.12-T01, pins P1 and P12), or `None` when `name` is not one.
///
/// A host name is `<project>` for a `linux/arm64` host, and `<project>.<os>-<arch>` for a host of
/// any other supported platform. A project holds no `.`, so the last `.` always starts the
/// platform's name part. The project MUST be in the normalized form, and the name part MUST be
/// `linux-amd64` or `windows-amd64` exactly: the name parts of the supported platforms other than
/// `linux/arm64`.
pub fn parse_host_name(name: &str) -> Option<(&str, &'static str)> {
    match name.rsplit_once('.') {
        None => project_is_valid(name).then_some((name, LINUX_ARM64)),
        Some((project, part)) => {
            let platform = platform_of_name_part(part)?;
            project_is_valid(project).then_some((project, platform))
        }
    }
}

/// Whether `name` is a host name ([`parse_host_name`]): a normalized project, optionally followed
/// by `.` and `linux-amd64` or `windows-amd64`, and never `linux-arm64` as a suffix (pin P3 of
/// v0.12-T03). A host's name MUST pass this before it is a folder name.
pub fn host_name_is_valid(name: &str) -> bool {
    parse_host_name(name).is_some()
}

/// The normalized platform of the host a push names: the platform a valid host name names, or
/// `None` for a name that is not valid.
pub fn host_platform(host: &str) -> Option<&'static str> {
    parse_host_name(host).map(|(_, platform)| platform)
}

/// Whether a host of `platform` is given the laptop's Windows zone ID (operator.md, The token push
/// to a Windows host; D96): a Windows host alone. Both Linux rows of `push_zone` ignore it, so it
/// is not read from the system for them.
fn takes_windows_zone(platform: &dyn HostPlatform) -> bool {
    platform.platform().starts_with("windows/")
}

/// The receipt's base URL and the Bot token, checked as [`content`] checks them; `Err` is the
/// outcome when they cannot be had.
fn read_bot(
    ctx: &Context,
    files: &dyn Files,
    unprotect: &dyn Unprotect,
) -> Result<(Option<String>, Token), Outcome> {
    let Some(path) = receipt_path(ctx) else {
        return Err(Outcome::NoReceipt);
    };
    let receipt = match files.read(&path) {
        FileRead::Missing => return Err(Outcome::NoReceipt),
        FileRead::Unreadable => return Err(Outcome::CouldNotRead),
        FileRead::Bytes(bytes) => parse_receipt(&bytes).ok_or(Outcome::CouldNotRead)?,
    };
    let token = match files.read(&credential_path(&receipt.credential_directory)) {
        FileRead::Bytes(bytes) => read_token(&bytes, unprotect).ok_or(Outcome::CouldNotRead)?,
        FileRead::Missing | FileRead::Unreadable => return Err(Outcome::CouldNotRead),
    };
    if content(receipt.base.as_deref(), &token).is_none() {
        return Err(Outcome::CouldNotRead);
    }
    Ok((receipt.base, token))
}

/// The content for `host`, from the base URL and the Bot token [`read_bot`] gave: the host's
/// project's GitHub token is read here, once, and goes on a third line when it can be sent, on
/// every platform alike (D181 G5; D206 K); a project with no token, or one that cannot be read or
/// sent, gets the two lines. The reader's failure and G7's age are warned here, before the due
/// check, so they print on every push that reads the token, due or not. G7's warning is a person's
/// alone: the ProxyCommand's caller mode never prints it. With the content comes the project whose
/// token its third line holds, or `None` for two lines, so a failed push can say the token was not
/// installed ([`github_not_installed`]) without the token.
fn content_for<'h>(
    say: &dyn Say,
    home: &Path,
    host: &'h str,
    base: Option<&str>,
    token: &Token,
    github: &GithubSeam,
) -> Option<(Content, Option<&'h str>)> {
    let two = || content(base, token).map(|c| (c, None));
    let Some((project, _)) = parse_host_name(host) else {
        return two();
    };
    match (github.read)(home, project) {
        Ok(None) => two(),
        Ok(Some(github_token)) => {
            if stamp::refused(github_token.token()) {
                say.warning(&github_not_read(project, GITHUB_TOKEN_NOT_SENDABLE));
                return two();
            }
            let three =
                content_with_github(base, token, Some(&github_token)).map(|c| (c, Some(project)));
            if say.mode() == Mode::Person
                && let Some(text) =
                    github_age_warning(project, github_token.stored_at(), (github.now)())
            {
                say.warning(&text);
            }
            three
        }
        // Every failure alike, by its own sentence: no variant is matched by name.
        Err(failure) => {
            let sentence = failure.to_string();
            let sentence = sentence.strip_suffix('.').unwrap_or(&sentence);
            say.warning(&github_not_read(project, sentence));
            two()
        }
    }
}

/// Whether a push is due: forced, or no stored stamp that matches its schema and equals `stamp`.
fn is_due(files: &dyn Files, path: &Path, stamp: &str, forced: bool) -> bool {
    if forced {
        return true;
    }
    match files.read(path) {
        FileRead::Bytes(bytes) => parse_stamp_file(&bytes).as_deref() != Some(stamp),
        FileRead::Missing | FileRead::Unreadable => true,
    }
}

/// One push to one host (operator.md, The token push). It never fails: every outcome is a warning
/// through `say`, or nothing.
///
/// - `instance_id` is the instance's ID, which the stamp covers.
/// - `alias` is `up`'s `-Alias`, or the host's alias for `sync`.
/// - `forced` is `sync`'s push: due whatever the stamp says, and not stopped by
///   `AGENTSPACE_NESTED`. Unforced, a nested `up` (`ctx.nested`) does not push.
/// - `host` is the host's name ([`parse_host_name`]), whose own stamp ([`stamp_path_for`]) is the
///   only one the push reads and writes, its folder created if missing (architect, 2026-11-20, for
///   v0.07-T02). A `host` that is not [`host_name_is_valid`] is refused first: the
///   [`BAD_HOST`] warning, [`Outcome::BadAlias`], and nothing read or written.
///
/// The host's platform comes from its name ([`host_platform`]), and its rows from
/// `agentspace_platforms::for_platform` alone (D101). **A host not on Linux is given the laptop's
/// Windows zone ID, which this entry point does not have**, so its zone is the empty zone here;
/// [`push_with_host_zone`] and [`push_on`] take it, and [`push_using_with_host`], which
/// [`push_to_host`] and [`push_to_host_using`] go through, reads it from the system or
/// `AGENTSPACE_TIMEZONE`.
pub fn push_with_host(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    seams: &Seams,
    host: &str,
) -> Outcome {
    push_with_host_zone(ctx, say, instance_id, alias, forced, seams, host, &|| None)
}

/// [`push_with_host`], with `windows_zone` the laptop's Windows zone ID, or
/// `AGENTSPACE_TIMEZONE`'s value in its place (operator.md, The token push to a Windows host),
/// asked only for a host whose platform takes it. The platform is picked by
/// `agentspace_platforms::for_platform` from the host's name.
#[expect(
    clippy::too_many_arguments,
    reason = "What `push_with_host` takes, in its order, and the zone, which only a Windows host asks for"
)]
pub fn push_with_host_zone(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    seams: &Seams,
    host: &str,
    windows_zone: &dyn Fn() -> Option<String>,
) -> Outcome {
    if ctx.nested && !forced {
        return Outcome::Nested;
    }
    let Some(platform) = host_platform(host).and_then(agentspace_platforms::for_platform) else {
        say.warning(BAD_HOST);
        return Outcome::BadAlias;
    };
    push_on(
        ctx,
        say,
        instance_id,
        alias,
        forced,
        seams,
        host,
        platform,
        windows_zone,
    )
}

/// One push to `host` on `platform`, whose rows of the seam give the zone and the remote half
/// (operator.md, The platform seam, the push's zone and remote half row; The token push to a
/// Windows host). The operator's entry points pass the platform `agentspace_platforms::for_platform`
/// gives for the host's name; a test MAY pass a stand-in. `platform` MUST be the host's own: one
/// whose `platform()` is not the one `host`'s name names is refused as a bad host name is, before
/// anything is read.
///
/// **The laptop's side is the same on every platform** (operator.md, The token push to a Windows
/// host): the reads, the stamp, the ssh, its limits, what the laptop checks and every warning.
/// What differs is the platform's rows alone, taken the same way on every platform:
/// - **The zone** is its `push_zone(windows_zone, iana)`, `iana` being the name `seams.zone`
///   gives, guarded by [`check_zone`]. Both Linux rows return `iana`, as before v0.12. `windows_zone`
///   is asked only for a Windows host, and is the empty string for any other. A row that fails
///   gives the empty zone, which is not sent, as on Linux. The stamp covers the zone as sent.
/// - **The remote command** is its `remote_command(push_script(zone))`; a row that fails warns
///   [`COULD_NOT_SEND`] after the `Sending` line, as any other failure to send does, and records
///   nothing.
///
/// The host's project's GitHub token is read with the real reader and the system clock
/// ([`push_on_with_github`]).
#[expect(
    clippy::too_many_arguments,
    reason = "What `push_with_host_zone` takes, and the platform that it finds from the name of the host"
)]
pub fn push_on(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    seams: &Seams,
    host: &str,
    platform: &dyn HostPlatform,
    windows_zone: &dyn Fn() -> Option<String>,
) -> Outcome {
    let github = GithubSeam {
        read: &agentspace_state::github_token,
        now: &unix_now,
    };
    push_on_with_github(
        ctx,
        say,
        instance_id,
        alias,
        forced,
        seams,
        host,
        platform,
        windows_zone,
        &github,
    )
}

/// [`push_on`], with the project's GitHub token reader and the clock as `github` (D181 G5, G7;
/// operator.md, What the laptop reads, The project's GitHub token).
///
/// - **The reader is called at most once per push, for a host of every platform** (D206 K; #0551:
///   until then a `windows/*` host's push never called it), with `ctx.home` and the host name's
///   project, and only once the receipt and the Bot credential were read and accepted: the order is
///   the receipt, the credential, the GitHub token, then the zone. A nested unforced `up`, a bad
///   host name and a bad alias never call it.
/// - **`Ok(None)` is the two lines**, with no warning. **A token that can be sent is the third
///   line** ([`content_with_github`]), which the stamp covers; then, when it is at least 351 days
///   old by `github.now` and the command is a person's, one of G7's warnings,
///   [`github_token_ran_out`] on or after its stored time and 366 days, else
///   [`github_token_ages`]. **A token that cannot be sent, or any `Err`**, warns
///   [`github_not_read`] once and is the two lines, which remove the host's copy.
/// - **Its warnings print before the due check**, on every push that reads the token, due or not:
///   so before the `Sending` line of a push that is due, and alone in one that is not.
/// - **A push whose content held the token and that then fails before the host confirmed its
///   hash** prints [`github_not_installed`] right after its warning: after [`NOT_CONFIRMED`],
///   [`TIMED_OUT`], [`LEFT_RUNNING`], and [`COULD_NOT_SEND`] for a remote half that cannot be built or an ssh that
///   cannot be started. A confirmed hash covers the token, so [`zone_not_taken`] and a stamp that
///   cannot be written are not followed by it.
#[expect(
    clippy::too_many_arguments,
    reason = "What `push_on` takes, in its order, and the reader of the GitHub token, which a test gives its own of"
)]
pub fn push_on_with_github(
    ctx: &Context,
    say: &dyn Say,
    instance_id: &str,
    alias: &str,
    forced: bool,
    seams: &Seams,
    host: &str,
    platform: &dyn HostPlatform,
    windows_zone: &dyn Fn() -> Option<String>,
    github: &GithubSeam,
) -> Outcome {
    let warn = |text: &str, outcome: Outcome| {
        say.warning(text);
        outcome
    };
    // The push checks `AGENTSPACE_NESTED`, unless forced, and the alias before it reads anything
    // (operator.md, What the laptop checks; architect, 2026-11-19, for E0.06-T01-S04).
    // `AGENTSPACE_NESTED` stops `up`'s push alone: `sync`'s forced push runs whatever it says.
    if ctx.nested && !forced {
        return Outcome::Nested;
    }
    // A host whose name is not a host name is refused before anything is read or written: its name
    // would otherwise reach a folder name (`..` is outside the host's folder, the empty name is
    // `hosts\` itself). So is a platform that is not the one the name names, whose rows would push to the
    // wrong kind of host under that host's stamp.
    if host_platform(host) != Some(platform.platform()) {
        return warn(BAD_HOST, Outcome::BadAlias);
    }
    // An alias that breaks `-Alias`'s rule, if one ever reaches the push, warns its own fixed
    // text, with no `Sending` line, and skips (the same ruling).
    if !alias_is_valid(alias) {
        return warn(BAD_ALIAS, Outcome::BadAlias);
    }

    // What the laptop reads, in its order: the receipt, the credential, the host's project's GitHub
    // token, then the zone.
    let (base, token) = match read_bot(ctx, seams.files, seams.unprotect) {
        Ok(read) => read,
        Err(Outcome::NoReceipt) => return Outcome::NoReceipt,
        Err(o) => return warn(COULD_NOT_READ, o),
    };
    let Some((content, github_project)) =
        content_for(say, &ctx.home, host, base.as_deref(), &token, github)
    else {
        // `read_bot` accepted the base URL and the Bot token, and `content_for` sends a GitHub
        // token only once it is known to be sendable, so this is not reached.
        return warn(COULD_NOT_READ, Outcome::CouldNotRead);
    };
    drop(token);
    // A failure after the content was built and before the host confirmed its hash: the warning,
    // then, when the content held the project's GitHub token, the line that says it was not
    // installed either. `github_project` is the project whose token the content holds, so the
    // token itself is not needed again.
    let failed = |text: &str, outcome: Outcome| {
        say.warning(text);
        if let Some(project) = github_project {
            say.warning(&github_not_installed(project));
        }
        outcome
    };
    // The zone is already mapped and checked; step 3's check again is the guard before it goes on
    // the command line. Every platform's zone is its own row's, from the IANA name and, on a
    // Windows host, the laptop's Windows zone ID (D96), read only for a host that is given it. A
    // row that fails, such as the Windows row's refusal of an ID (its NO_ZONE failure), is the
    // empty zone: NO_ZONE's warning, and the push goes on without a zone (architect, 2026-11-26,
    // for v0.12-T03, P9's readings).
    let iana = check_zone((seams.zone)().as_deref());
    let windows_zone = if takes_windows_zone(platform) {
        windows_zone().unwrap_or_default()
    } else {
        String::new()
    };
    let zone = platform.push_zone(&windows_zone, &iana).unwrap_or_default();
    let computed = stamp(instance_id, &zone, &content);
    let path = stamp_path_for(ctx, host);
    if !is_due(seams.files, &path, &computed, forced) {
        return Outcome::NotDue;
    }

    // What the laptop sends.
    say.progress(SENDING, None);
    if zone.is_empty() {
        say.warning(NO_ZONE);
    }
    // The remote half is the platform's row on every platform, both Linux ones included: the
    // seam's text, byte for byte what the push sent before v0.12 on Linux (pin P1 of v0.12-T03).
    let Ok(command) = platform
        .push_script(&zone)
        .and_then(|script| platform.remote_command(&script))
    else {
        return failed(COULD_NOT_SEND, Outcome::CouldNotSend);
    };
    let args = ssh_args(alias, &command);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, stdout) = match seams.ssh.run(&args, content.as_bytes()) {
        SshResult::CouldNotStart => return failed(COULD_NOT_SEND, Outcome::CouldNotSend),
        SshResult::TimedOut => return failed(TIMED_OUT, Outcome::TimedOut),
        SshResult::LeftRunning => return failed(LEFT_RUNNING, Outcome::TimedOut),
        SshResult::Exited { code, stdout } => (code, stdout),
    };

    // What the laptop checks; the stamp is written only once everything sent is confirmed. A
    // confirmed hash covers the GitHub token too, so neither a zone the host did not take nor a
    // stamp that cannot be written is followed by the GitHub token's line.
    match boxside::check_answer(code, &stdout, &stamp::box_hash(&content), &zone) {
        Answer::NotConfirmed => failed(NOT_CONFIRMED, Outcome::NotConfirmed),
        Answer::ZoneNotTaken => warn(&zone_not_taken(&zone), Outcome::ZoneNotTaken),
        Answer::Confirmed => match seams.files.write_stamp(&path, &stamp_file_bytes(&computed)) {
            Ok(()) => Outcome::Pushed,
            Err(why) => {
                say.warning(COULD_NOT_SEND);
                warn(&stamp_not_written(why), Outcome::CouldNotSend)
            }
        },
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod github_tests {
    use super::*;

    #[test]
    fn the_civil_date_of_known_days() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(-1), "1969-12-31");
        assert_eq!(utc_date(86_399), "1970-01-01");
        assert_eq!(utc_date(86_400), "1970-01-02");
        // date -u -d @951782400: the leap day of a year divisible by 400.
        assert_eq!(utc_date(951_782_400), "2000-02-29");
        assert_eq!(utc_date(951_868_800), "2000-03-01");
        // date -u -d @4107456000 and @4107542400: 2100 is not a leap year.
        assert_eq!(utc_date(4_107_456_000), "2100-02-28");
        assert_eq!(utc_date(4_107_542_400), "2100-03-01");
        // date -u -d @1797465600, the day this story was laid out, and a year on.
        assert_eq!(utc_date(1_797_465_600), "2026-12-17");
        assert_eq!(utc_date(1_797_465_600 + 366 * 86_400), "2027-12-18");
        assert_eq!(utc_date(1_798_761_599), "2026-12-31");
        assert_eq!(utc_date(1_798_761_600), "2027-01-01");
        assert_eq!(utc_date(253_402_300_799), "9999-12-31");
    }

    #[test]
    fn the_civil_date_agrees_with_a_day_by_day_count_over_four_centuries() {
        // Every day from 1970 through 2369, counted one at a time with the Gregorian rules.
        let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let mut days = 0;
        for year in 1970..2370 {
            for month in 1..=12u32 {
                let length = match month {
                    2 if leap(year) => 29,
                    2 => 28,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                for day in 1..=length {
                    assert_eq!(civil_from_days(days), (year, month, day));
                    days += 1;
                }
            }
        }
    }

    #[test]
    fn the_civil_date_survives_the_extremes() {
        // No overflow and no panic at the ends of the stored time's range.
        for seconds in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
            let _ = utc_date(seconds);
        }
        assert!(github_age_warning("p", i64::MAX, i64::MIN).is_none());
        assert!(github_age_warning("p", i64::MIN, i64::MAX).is_some());
    }

    #[test]
    fn the_age_warning_starts_at_351_days_and_runs_out_at_366() {
        const STORED: i64 = 1_797_465_600; // 2026-12-17T00:00:00Z
        let at = |days: i64, extra: i64| {
            github_age_warning("proj", STORED, STORED + days * 86_400 + extra)
        };
        assert_eq!(at(0, 0), None);
        assert_eq!(at(351, -1), None);
        let ages = github_token_ages("proj", "2027-12-18");
        let ran_out = github_token_ran_out("proj", "2027-12-18");
        assert_eq!(at(351, 0).as_deref(), Some(ages.as_str()));
        assert_eq!(at(366, -1).as_deref(), Some(ages.as_str()));
        assert_eq!(at(366, 0).as_deref(), Some(ran_out.as_str()));
        assert_eq!(at(5000, 0).as_deref(), Some(ran_out.as_str()));
        // A stored time in the future is no age at all.
        assert_eq!(
            github_age_warning("proj", STORED, STORED - 400 * 86_400),
            None
        );
    }

    #[test]
    fn the_warnings_are_the_pinned_texts() {
        assert_eq!(
            github_not_read("proj", GITHUB_TOKEN_NOT_SENDABLE),
            "agentspace: Could not read proj's GitHub token (it is empty or holds a CR, an LF or a NUL); gh and git on the host will not use it this session."
        );
        assert_eq!(
            github_token_ages("proj", "2027-12-18"),
            "agentspace: proj's GitHub token runs out on 2027-12-18; store a new one with agentspace-operator github-token -Project proj."
        );
        assert_eq!(
            github_token_ran_out("proj", "2027-12-18"),
            "agentspace: proj's GitHub token ran out on 2027-12-18; store a new one with agentspace-operator github-token -Project proj."
        );
    }
}

#[cfg(test)]
mod bearer_tests {
    use super::*;

    /// A planted token: 43 characters of unpadded base64url, drawn only from characters that
    /// neither `Token(<redacted>)` nor `Bearer(<redacted>)` holds, so a check that the two
    /// `Debug`s hold none of its characters can fail.
    const PLANTED: &str = "fghijlmpqsuvwxyzACDEFGHIJKLMNOPQRS0123456_-";

    fn planted() -> Token {
        Token(Zeroizing::new(PLANTED.to_owned()))
    }

    #[test]
    fn bearer_is_the_scheme_a_space_and_the_token() {
        let bearer = planted().bearer();
        // Compared without printing either value: a token is never printed, a planted one included.
        assert!(
            bearer.as_str() == format!("Bearer {PLANTED}"),
            "The bearer is not `Bearer <token>`"
        );
    }

    #[test]
    fn neither_debug_holds_a_character_of_the_token() {
        assert_eq!(PLANTED.len(), 43);
        assert!(
            PLANTED
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "The planted token is base64url"
        );
        // The check can fail: no character of the planted token is in either redaction.
        for redaction in ["Token(<redacted>)", "Bearer(<redacted>)"] {
            assert!(
                !PLANTED.chars().any(|c| redaction.contains(c)),
                "The planted token shares a character with {redaction}"
            );
        }
        let token = planted();
        let bearer = token.bearer();
        for shown in [format!("{token:?}"), format!("{bearer:?}")] {
            let leaked = PLANTED.chars().filter(|&c| shown.contains(c)).count();
            assert_eq!(
                leaked, 0,
                "A Debug holds {leaked} of the token's characters"
            );
        }
        assert!(format!("{token:?}") == "Token(<redacted>)", "Token's Debug");
        assert!(
            format!("{bearer:?}") == "Bearer(<redacted>)",
            "Bearer's Debug"
        );
    }
}
