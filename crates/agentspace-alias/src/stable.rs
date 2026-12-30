//! A project's stable alias (docs/state.md, "A project's stable alias"; D118, #0281; the
//! architect's rulings P1 to P4 and P11 for v1.0-T00b, which take the pins S-MARK, S-TIE,
//! S-EXPIRED, S-DRIVER, S-WHO and S-WARN as proposed).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Each host has its own file.** A named host uses its canonical host name in the file
//!   name and owner mark and MUST NOT take a number (D259 H6 and H7).
//! - **For the original hosts the file is `<ssh folder>\agentspace.d\agentspace-project.<project>` for `linux/arm64`, and
//!   `agentspace-project.<project>.<os>-<arch>` for any other platform.**
//! - **It MUST be a byte-for-byte copy of the chosen lease's alias file but for its first two
//!   lines**: the owner mark, and its `Host` line. Its ProxyCommand keeps naming the lease's own
//!   alias.
//! - **Its `Host` line names it twice (D194): `host-<nnn>.<project>.project.agentspace`, the name a
//!   session connects to, then the file's own name.** `<nnn>` is the platform's place in the
//!   project's entry of the project list, which the caller gives as a [`StableNumber`]. With no such
//!   place it names the file's name alone. A number MUST NOT be made up.
//! - **The chosen lease is, of the project's leases on the platform that are `ready` at the
//!   reading's time and the EC2 driver's, the one with the latest `expires_at`, then the newest
//!   `created_at`, then the greatest ID**, so two writers that read the same records always choose
//!   the same lease.
//! - **With no such lease the file MUST be removed.** A file at its place that is not its own, and
//!   anything there that is not a file, MUST NOT be followed, replaced or removed.
//! - **Bytes that would not change MUST NOT be written**, and a write goes through a temporary file
//!   in `<ssh folder>`, never in `agentspace.d`, moved into place once no program has the old file open.
//!
//! A function here never writes to stdout or stderr and never panics on bad input. It takes no lock:
//! its caller holds the lease state lock it already holds (P4).

use agentspace_values::HostKey;
use std::fs;
use std::io;
use std::path::Path;

use crate::disk::{
    Deleted, alias_dir, delete, exists_and_not_a_folder, names_lease, replace, write_temp,
};
use crate::is_valid_alias;
use crate::windows::is_reparse_point;

/// The comment of a stable alias's owner mark, exactly (pin S-MARK). It is fixed, so the bytes a
/// writer makes are the same across builds and "nothing is written when the bytes are equal" holds.
pub const STABLE_ALIAS_COMMENT: &str = "written by agentspace; it follows the project's ready lease that expires last, and MUST NOT be edited";

/// The start of a stable alias's owner mark (P1). It starts with neither `# agentspace lease ` nor
/// `# agentspace host `, and neither of those starts with it.
const MARK_PREFIX: &str = "# agentspace project alias ";

/// The platform every name leaves out: the stable alias of a `linux/arm64` lease is
/// `agentspace-project.<project>`, so swimcoach's is `agentspace-project.swimcoach` (D118).
const NAMELESS_PLATFORM: &str = "linux/arm64";

/// The name of a project's stable alias's file in `agentspace.d` for a platform, which its `Host`
/// line always names too: `agentspace-project.<project>` for `linux/arm64`, and
/// `agentspace-project.<project>.<os>-<arch>` for any other platform (docs/state.md, "A project's
/// stable alias", Its names; D118, D91). The name a session connects to is the other name of its
/// `Host` line (D194). `project` and `platform` are the normalized values a lease record stores, and
/// are used as given.
pub fn stable_alias_name(project: &str, platform: &str) -> String {
    if platform == NAMELESS_PLATFORM {
        format!("agentspace-project.{project}")
    } else {
        format!(
            "agentspace-project.{project}.{}",
            platform.replacen('/', "-", 1)
        )
    }
}

/// What the caller knows of a stable alias's number, the `<nnn>` of its new name: its platform's
/// place, from 1, in the project's entry of the project list (docs/state.md, "A project's stable
/// alias", Its number; D194). This crate never reads that list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StableNumber {
    /// The entry lists the platform at this place. Places start at 1, so 0 is no place and is
    /// written as [`StableNumber::NotListed`] is.
    Listed(usize),
    /// The project has no entry, or its entry does not list the platform: the `Host` line has the
    /// file's name alone.
    NotListed,
    /// The list could not be read, or is not valid: the number the stable alias's own file carries
    /// is kept, and with none there the `Host` line has the file's name alone.
    Unreadable,
}

/// The stable alias's `Host` line, with its LF, the one place it is made (docs/state.md, "A
/// project's stable alias", Its bytes; D194): `Host host-<nnn>.<project>.project.agentspace <name>`
/// for a number, padded with zeros to three digits, and `Host <name>` for none. `name` is
/// [`stable_alias_name`]'s.
fn host_line(project: &str, name: &str, number: Option<usize>) -> String {
    match number {
        Some(n) if n > 0 => format!("Host host-{n:03}.{project}.project.agentspace {name}\n"),
        _ => format!("Host {name}\n"),
    }
}

/// The number that `bytes`, a stable alias whose owner mark the caller has checked, carries in its
/// second line. The line MUST be exactly the one [`host_line`] makes for that number, project and
/// name; any other line carries none.
fn carried_number(bytes: &[u8], project: &str, name: &str) -> Option<usize> {
    let line = bytes.split_inclusive(|&b| b == b'\n').nth(1)?;
    let line = std::str::from_utf8(line).ok()?;
    let digits = line.strip_prefix("Host host-")?.split('.').next()?;
    let number = digits.parse().ok()?;
    (host_line(project, name, Some(number)) == line).then_some(number)
}

/// The alias name for the whole key. The original platforms keep their file names.
fn stable_name(key: &HostKey) -> String {
    if key.is_default() {
        stable_alias_name(&key.project, &key.platform)
    } else {
        format!("agentspace-project.{}", key.host_name())
    }
}

/// Validate the key itself before using its name as a path component.
fn checked_name(key: &HostKey) -> Option<String> {
    let name = stable_name(key);
    (key.is_valid() && is_valid_alias(&name)).then_some(name)
}

/// The owner mark's line, without its LF: `# agentspace project alias <project> <platform>;
/// <comment>`, the platform written `<os>/<arch>` for every platform, `linux/arm64` included (P1;
/// pin S-MARK).
pub fn stable_owner_mark_line(project: &str, platform: &str) -> String {
    format!("{MARK_PREFIX}{project} {platform}; {STABLE_ALIAS_COMMENT}")
}

/// The project and the platform a stable alias's owner mark names: its first line, up to the first
/// LF, `# agentspace project alias <project> <platform>;`, the prefix read without regard to ASCII
/// case. `None` for any other first line, a lease's and a host's mark included.
pub fn stable_owner_mark(bytes: &[u8]) -> Option<(String, String)> {
    let line = bytes.split(|&b| b == b'\n').next()?;
    let prefix = MARK_PREFIX.as_bytes();
    if line.len() < prefix.len() || !line[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return None;
    }
    let rest = std::str::from_utf8(&line[prefix.len()..]).ok()?;
    let (named, _) = rest.split_once(';')?;
    let (project, platform) = named.split_once(' ')?;
    if project.is_empty() || platform.is_empty() || platform.contains(' ') {
        return None;
    }
    Some((project.to_owned(), platform.to_owned()))
}

/// Whether the owner mark of `bytes` names this project's stable alias on this platform, exactly.
fn names_stable(bytes: &[u8], project: &str, platform: &str) -> bool {
    stable_owner_mark(bytes).is_some_and(|(p, q)| p == project && q == platform)
}

/// One record of the lease state file, as the choice reads it (docs/state.md, "The lease it points
/// at"). The caller builds it from the records it has just written, under the lock it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableLease<'a> {
    /// The normalized lease ID.
    pub id: &'a str,
    /// The normalized project, as stored.
    pub project: &'a str,
    /// The normalized platform, `<os>/<arch>`, as stored.
    pub platform: &'a str,
    /// An absent name is the original host of the platform (D259 H5).
    pub host: Option<&'a str>,
    /// The state as stored: `ready` is chosen only while its `expires_at` is after the reading's
    /// time.
    pub state: &'a str,
    /// Whether the EC2 driver placed it: `driver` `ec2`, or a stored `ready` record with no `driver`
    /// (pin S-DRIVER). The alias files are that driver's.
    pub ec2: bool,
    /// `created_at` as an instant, or `None` when it does not parse.
    pub created_at: Option<i64>,
    /// `expires_at` as an instant, or `None` when it is absent or does not parse. A lease with none
    /// is never chosen.
    pub expires_at: Option<i64>,
    /// `ssh.host_alias`, the lease's own alias, whose file is copied.
    pub host_alias: Option<&'a str>,
}

/// The lease of `key` that its stable alias points at as of `now`, the reading's time: of
/// the records whose full host key matches, that are stored `ready` with an
/// `expires_at` after `now` (pin S-EXPIRED) and that the EC2 driver placed (pin S-DRIVER), the one
/// with the latest `expires_at`; of those with the same, the newest `created_at`; and of those with
/// the same too, the greatest ID, compared byte by byte (pin S-TIE). `None` when there is no such
/// lease.
pub fn choose_stable<'l, 'a>(
    leases: &'l [StableLease<'a>],
    key: &HostKey,
    now: i64,
) -> Option<&'l StableLease<'a>> {
    leases
        .iter()
        .filter(|l| key.matches(l.project, l.platform, l.host))
        .filter(|l| l.state == "ready" && l.ec2)
        .filter(|l| l.expires_at.is_some_and(|at| now < at))
        .max_by(|a, b| {
            a.expires_at
                .cmp(&b.expires_at)
                .then(a.created_at.cmp(&b.created_at))
                .then(a.id.as_bytes().cmp(b.id.as_bytes()))
        })
}

/// Why a write of a stable alias failed: the `<why>` of S-WARN's line, from docs/state.md's table
/// of seven, in agentspace's own words. None names a path, a lease or a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StableWhy {
    /// The chosen lease's alias file is missing, is not a file, cannot be read, or does not have
    /// the two lines the copy needs.
    CopyFailed,
    /// A file at its place whose first line is not its owner mark.
    Foreign,
    /// Something at its place that is not a file, a link included.
    NotAFile,
    /// A file where `<ssh folder>` has to be.
    SshDirIsFile,
    /// A file where `agentspace.d` has to be.
    AliasDirIsFile,
    /// Its temporary file or its move failed.
    WriteFailed,
    /// Its removal failed.
    RemoveFailed,
}

impl StableWhy {
    /// The `<why>`, exactly as docs/state.md's table gives it.
    pub fn text(self) -> &'static str {
        match self {
            StableWhy::CopyFailed => {
                "the host alias file of the lease it would point at could not be copied"
            }
            StableWhy::Foreign => {
                "a file at its place is not agentspace's, so a person has to move it"
            }
            StableWhy::NotAFile => {
                "something at its place is not a file, so a person has to move it"
            }
            StableWhy::SshDirIsFile => "the OpenSSH client folder is a file, not a folder",
            StableWhy::AliasDirIsFile => "the folder for host aliases is a file, not a folder",
            StableWhy::WriteFailed => "it could not be written",
            StableWhy::RemoveFailed => "it could not be removed",
        }
    }
}

/// What a write of a stable alias did when it did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StableDone {
    /// A lease was chosen and the file was written, new or replaced.
    Written,
    /// A lease was chosen and the file already held its bytes, so nothing was written.
    Unchanged,
    /// No lease was chosen and the file that was there was removed.
    Removed,
    /// No lease was chosen and nothing was there.
    Nothing,
}

/// S-WARN's line, exactly, without its line feed: the one warning a `create`, `renew` or `release`
/// that succeeds MAY write to stderr (lease-api.md, Output; docs/state.md, "A failed write fails no
/// lease command"). `sub` is the subcommand's name. It names the stable alias, which holds the
/// project alone, and never a lease's alias or ID, a path or a user.
pub fn stable_warning(sub: &str, key: &HostKey, why: StableWhy) -> String {
    let platform = &key.platform;
    format!(
        "agentspace lease {sub}: warning: The stable host alias {} could not be updated: {}. The \
         next create, renew or release of the project's leases on {platform} updates it.",
        stable_name(key),
        why.text()
    )
}

/// What is at the stable alias's place, looked at without following a link.
enum At {
    /// Nothing, or a path under a folder that is missing.
    Missing,
    /// This stable alias, with its bytes.
    Mine(Vec<u8>),
}

/// Why the place could not be looked at, before the caller knows whether it writes or removes.
enum NotMine {
    Foreign,
    NotAFile,
    Unreadable,
}

fn look(path: &Path, project: &str, platform: &str) -> Result<At, NotMine> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(At::Missing);
        }
        Err(_) => return Err(NotMine::Unreadable),
    };
    if !meta.file_type().is_file() || is_reparse_point(&meta) {
        return Err(NotMine::NotAFile);
    }
    let bytes = fs::read(path).map_err(|_| NotMine::Unreadable)?;
    if names_stable(&bytes, project, platform) {
        Ok(At::Mine(bytes))
    } else {
        Err(NotMine::Foreign)
    }
}

/// The stable alias's bytes: the chosen lease's alias file as it is now, with its first line, which
/// MUST be that lease's owner mark, replaced by the stable alias's, and its second, which MUST be
/// exactly `Host <alias>` and one LF, by [`host_line`]'s. Every other byte is kept.
fn stable_bytes(
    ssh_dir: &Path,
    lease: &StableLease<'_>,
    project: &str,
    platform: &str,
    name: &str,
    number: Option<usize>,
) -> Result<Vec<u8>, StableWhy> {
    let alias = lease
        .host_alias
        .filter(|a| is_valid_alias(a) && *a != "." && *a != "..")
        .ok_or(StableWhy::CopyFailed)?;
    let path = alias_dir(ssh_dir).join(alias);
    let meta = fs::symlink_metadata(&path).map_err(|_| StableWhy::CopyFailed)?;
    if !meta.file_type().is_file() || is_reparse_point(&meta) {
        return Err(StableWhy::CopyFailed);
    }
    let bytes = fs::read(&path).map_err(|_| StableWhy::CopyFailed)?;
    if !names_lease(&bytes, lease.id) {
        return Err(StableWhy::CopyFailed);
    }
    let first_end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .ok_or(StableWhy::CopyFailed)?
        + 1;
    let lease_line = format!("Host {alias}\n");
    let rest = &bytes[first_end..];
    if !rest.starts_with(lease_line.as_bytes()) {
        return Err(StableWhy::CopyFailed);
    }
    let tail = &rest[lease_line.len()..];
    let mut out = Vec::with_capacity(bytes.len() + 128);
    out.extend_from_slice(stable_owner_mark_line(project, platform).as_bytes());
    out.push(b'\n');
    out.extend_from_slice(host_line(project, name, number).as_bytes());
    out.extend_from_slice(tail);
    Ok(out)
}

/// Writes, leaves alone or removes `project`'s stable alias on `platform` in `ssh_dir`, from
/// `leases`, the lease state file's records as the writer has just written them, as of `now`, the
/// writer's reading's time, its new name's number as `number` says (docs/state.md, "A write, for one
/// project and platform, in order"):
///
/// 1. The lease is chosen as [`choose_stable`] chooses it.
/// 2. First, whether or not a lease was chosen, a file where `ssh_dir` has to be fails with
///    [`StableWhy::SshDirIsFile`], and then a file where `agentspace.d` has to be with
///    [`StableWhy::AliasDirIsFile`], before the choice is acted on, the place is looked at or any
///    copy is made (the architect's ruling P12). Then the place is looked at without following a
///    link: nothing there is nothing; something that is not a file, a link or another reparse point
///    included, fails with [`StableWhy::NotAFile`]; a file whose first line is not this stable
///    alias's owner mark fails with [`StableWhy::Foreign`]. Nothing is changed by any of these.
/// 3. With no lease chosen, this stable alias is removed, once no program has it open, and with nothing
///    there nothing is done.
/// 4. With a lease chosen, the bytes are made from the lease's alias file
///    ([`StableWhy::CopyFailed`] when they cannot be), and for [`StableNumber::Unreadable`] with the
///    number the file at its place carries; equal bytes write nothing; and otherwise the bytes go
///    through
///    `<ssh folder>\<stable name>.agentspace-tmp-<32 hex digits>`, moved into `agentspace.d` once
///    no program has the old file open.
///
/// A failure changes nothing of the stable alias, which stays as it was. It never reads or changes
/// `<ssh folder>\config`.
pub fn keep_stable_alias(
    ssh_dir: &Path,
    leases: &[StableLease<'_>],
    key: &HostKey,
    number: StableNumber,
    now: i64,
) -> Result<StableDone, StableWhy> {
    let chosen = choose_stable(leases, key, now);
    if exists_and_not_a_folder(ssh_dir) {
        return Err(StableWhy::SshDirIsFile);
    }
    if exists_and_not_a_folder(&alias_dir(ssh_dir)) {
        return Err(StableWhy::AliasDirIsFile);
    }
    let Some(name) = checked_name(key) else {
        return Err(if chosen.is_some() {
            StableWhy::WriteFailed
        } else {
            StableWhy::RemoveFailed
        });
    };
    let platform = key.platform.as_str();
    let owner = if key.is_default() {
        key.project.clone()
    } else {
        key.host_name()
    };
    let owner = owner.as_str();
    let number = if key.is_default() {
        number
    } else {
        StableNumber::NotListed
    };
    let path = alias_dir(ssh_dir).join(&name);
    let at = look(&path, owner, platform).map_err(|e| match e {
        NotMine::Foreign => StableWhy::Foreign,
        NotMine::NotAFile => StableWhy::NotAFile,
        NotMine::Unreadable if chosen.is_some() => StableWhy::WriteFailed,
        NotMine::Unreadable => StableWhy::RemoveFailed,
    })?;
    let mine = || look(&path, owner, platform).is_ok();
    let Some(lease) = chosen else {
        return match at {
            At::Missing => Ok(StableDone::Nothing),
            At::Mine(_) => match delete(&path, mine) {
                Ok(Deleted::Done) => Ok(StableDone::Removed),
                Ok(Deleted::Missing) => Ok(StableDone::Nothing),
                Ok(Deleted::NotMine) => Err(StableWhy::Foreign),
                Err(_) => Err(StableWhy::RemoveFailed),
            },
        };
    };
    let number = match (number, &at) {
        (StableNumber::Listed(n), _) => Some(n),
        (StableNumber::Unreadable, At::Mine(old)) => carried_number(old, owner, &name),
        (StableNumber::NotListed, _) | (StableNumber::Unreadable, At::Missing) => None,
    };
    let bytes = stable_bytes(ssh_dir, lease, owner, platform, &name, number)?;
    if let At::Mine(old) = &at
        && *old == bytes
    {
        return Ok(StableDone::Unchanged);
    }
    fs::create_dir_all(alias_dir(ssh_dir)).map_err(|_| StableWhy::WriteFailed)?;
    let tmp = write_temp(ssh_dir, &name, &bytes).map_err(|_| StableWhy::WriteFailed)?;
    let why = match replace(&tmp, &path, mine) {
        Ok(true) => return Ok(StableDone::Written),
        Ok(false) => StableWhy::Foreign,
        Err(_) => StableWhy::WriteFailed,
    };
    let _ = fs::remove_file(&tmp);
    Err(why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{host_owner_mark, owner_mark};

    fn lease(id: &str, expires_at: i64, created_at: i64) -> StableLease<'_> {
        StableLease {
            id,
            project: "p",
            platform: "linux/arm64",
            host: None,
            state: "ready",
            ec2: true,
            created_at: Some(created_at),
            expires_at: Some(expires_at),
            host_alias: Some("agentspace-p-aaaaaaaa"),
        }
    }

    const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
    const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";

    #[test]
    fn the_mark_is_neither_a_leases_nor_a_hosts_and_reads_back_its_project_and_platform() {
        let line = format!("{}\nHost x\n", stable_owner_mark_line("p", "linux/arm64"));
        assert_eq!(owner_mark(line.as_bytes()), None);
        assert_eq!(host_owner_mark(line.as_bytes()), None);
        assert_eq!(
            stable_owner_mark(line.as_bytes()),
            Some(("p".to_owned(), "linux/arm64".to_owned()))
        );
        assert_eq!(stable_owner_mark(b"# agentspace lease x; y\n"), None);
        assert_eq!(stable_owner_mark(b"# agentspace host p; y\n"), None);
        assert_eq!(
            stable_owner_mark(b"# agentspace project alias p; y\n"),
            None
        );
    }

    #[test]
    fn the_choice_leaves_out_another_project_platform_driver_or_state() {
        let mut other_project = lease(A, 100, 0);
        other_project.project = "q";
        let mut other_platform = lease(A, 100, 0);
        other_platform.platform = "linux/amd64";
        let mut other_driver = lease(A, 100, 0);
        other_driver.ec2 = false;
        let mut released = lease(A, 100, 0);
        released.state = "released";
        let mut no_expiry = lease(A, 100, 0);
        no_expiry.expires_at = None;
        let leases = [
            other_project,
            other_platform,
            other_driver,
            released,
            no_expiry,
        ];
        assert_eq!(choose_stable(&leases, &HostKey::linux_arm64("p"), 0), None);
        let leases = [lease(B, 100, 0)];
        assert_eq!(
            choose_stable(&leases, &HostKey::linux_arm64("p"), 0).map(|l| l.id),
            Some(B)
        );
    }
}
