//! A host's `run-refused` note: why its last provisioning run failed, in one fixed word
//! (docs/state.md, A host's folder; D195 R4; from v1.14 for every cause, D197 W1, W2, W5), and from
//! v1.15 the instance type and the zones after the word of [`SetupCause::NoCapacity`] (D206 W7), and from
//! v1.16 the disks of [`SetupCause::Disks`], each with a word of its own (D217 K6).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The note holds one sentence and the time it was written, and MUST NOT hold AWS's words or an
//!   ID.** The sentence is fixed but for the type and zones of [`SetupCause::NoCapacity`], the region of
//!   [`SetupCause::NoNetwork`], the free MiB of [`SetupCause::DiskFull`], AWS's code of [`SetupCause::StartFailed`] and the disks of
//!   [`SetupCause::Disks`]. Why the run
//!   failed is in its `provision.log`, when it could open one.
//! - **The sentence of [`SetupCause::Refused`] MUST stay the one v1.13 wrote, byte for byte**, and a
//!   build of v1.13 MUST read no other cause's: it knows that one sentence alone, so it takes every
//!   other note as one it cannot read (D197 W5). The file keeps its name, `run-refused`, for the same
//!   reason. A build before v1.15 reads no [`SetupCause::NoCapacity`] note, and one before v1.16 no
//!   [`SetupCause::StackRefused`] or [`SetupCause::Disks`] note, and one before v1.20 no
//!   [`SetupCause::StackStuck`], [`SetupCause::NoNetwork`] or [`SetupCause::StartFailed`] note. A build before v1.25 reads no
//!   [`SetupCause::DiskFull`] note either.
//! - **Only a provisioning run writes or removes it, under its host's `provision.lock`** (one whose
//!   lock cannot be opened writes it without): a run that fails writes it, over the one that is
//!   there, and a run that ends with no failure removes it, as its last act (D197 W2). From v1.20 a run writes it too
//!   while it still waits for a stack whose machine AWS could not start (D252 A6), and takes it away when that wait
//!   ends well. **A run MUST
//!   NOT remove it as it begins**, but for a note that is not older than the run's own start. `retire`
//!   removes it with the rest of the folder.
//! - **It is written straight to its path, not through a temporary file.** A reader that meets half
//!   of it finds no note it can read, and reads again at its next poll.

use std::io;
use std::path::Path;

use agentspace_state::{format_time, parse_time};
use agentspace_values::is_disk_name_form;

use crate::key::HostKey;
use crate::paths::host_run_refused_path_keyed;

/// Why a host's provisioning run failed: the fixed list a note's word is from (D197 W1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupCause {
    /// AWS refused a command that sets the host up (D195 R4).
    Refused,
    /// The project has no host and is not in the project list.
    NotListed,
    /// The project has no host on the platform, and the project list does not approve it there.
    NotApproved,
    /// The host registry or the project list could not be read.
    Unreadable,
    /// The run's log or its lock could not be opened.
    Log,
    /// The host registry could not be changed, at the run's start or once the host was ready.
    Record,
    /// The boot disk could not be brought back or the host still has a boot snapshot (D268 J11, J12).
    BootDisk,
    /// The deploy step.
    Deploy,
    /// AWS refused the host's stack, or the role that makes stacks could not be taken (D215 R1).
    StackRefused,
    /// The host's stack is stuck in AWS, and the run could not free it (D252 A7).
    StackStuck,
    /// `region`, which new hosts are made in, has no network (D252 A4). It MUST be one that
    /// [`is_zone_name`] takes, or the note cannot be read back.
    NoNetwork { region: String },
    /// The start and its wait.
    Start,
    /// AWS could not start the host's machine, and gave `code` as its state's reason (D252 A6). It MUST be
    /// one that [`is_reason_code`] takes, or the note cannot be read back.
    StartFailed { code: String },
    /// The boot disk lacked room for setup. The figure excludes blocks reserved for root (D265 H24).
    DiskFull { free_mib: u64 },
    /// The `sync` step.
    Sync,
    /// The `bootstrap` step.
    Bootstrap,
    /// The setup of the host's GPU (D206 N3).
    Gpu,
    /// The host is ready, and a pending lease could not be placed on it.
    Place,
    /// AWS had no host of `instance_type` free, at a creation, a resize or a start (D206 W7).
    /// `instance_type` MUST be of the host registry's form, and each of `zones` one that
    /// [`is_zone_name`] takes, or the note cannot be read back. `zones` is empty when none is known.
    NoCapacity {
        instance_type: String,
        zones: Vec<String>,
    },
    /// The host is ready, and each of these disks is not, so no lease that asks for one was placed (D217
    /// K3). It MUST hold at least one, each name once and of a form [`is_disk`] takes, or the note cannot
    /// be read back.
    Disks(Vec<DiskFault>),
}

/// A disk that a run could not make ready ([`SetupCause::Disks`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskFault {
    /// Its name, or its letter, `D` to `G`.
    pub name: String,
    pub why: DiskWhy,
}

/// Why a disk is not ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskWhy {
    /// It could not be made, raised or mounted.
    Failed,
    /// AWS has not finished its last change of the disk.
    Changing,
    /// The disk has had the changes that AWS allows in 24 hours.
    NoMoreChanges,
}

impl DiskWhy {
    const ALL: [DiskWhy; 3] = [DiskWhy::Failed, DiskWhy::Changing, DiskWhy::NoMoreChanges];

    /// Its fixed word.
    fn word(self) -> &'static str {
        match self {
            DiskWhy::Failed => "disk",
            DiskWhy::Changing => "disk-changing",
            DiskWhy::NoMoreChanges => "disk-limit",
        }
    }
}

impl DiskFault {
    /// The fault whose words in a note are `text`, or `None`.
    fn of_text(text: &str) -> Option<DiskFault> {
        let (name, word) = text.split_once(' ')?;
        let why = DiskWhy::ALL.into_iter().find(|why| why.word() == word)?;
        is_disk(name).then(|| DiskFault {
            name: name.to_string(),
            why,
        })
    }
}

/// Whether `name` can be a disk in a [`SetupCause::Disks`] note: of the form of a disk's name, or one
/// letter, `D` to `G`.
fn is_disk(name: &str) -> bool {
    matches!(name, "D" | "E" | "F" | "G") || is_disk_name_form(name)
}

impl SetupCause {
    /// Every cause whose note is one fixed sentence, which is all but [`SetupCause::NoNetwork`],
    /// [`SetupCause::StartFailed`], [`SetupCause::DiskFull`], [`SetupCause::NoCapacity`] and [`SetupCause::Disks`], in the order a run can meet them, after `Refused`.
    pub const ALL: [SetupCause; 15] = [
        SetupCause::Refused,
        SetupCause::NotListed,
        SetupCause::NotApproved,
        SetupCause::Unreadable,
        SetupCause::Log,
        SetupCause::Record,
        SetupCause::BootDisk,
        SetupCause::Deploy,
        SetupCause::StackRefused,
        SetupCause::StackStuck,
        SetupCause::Start,
        SetupCause::Sync,
        SetupCause::Bootstrap,
        SetupCause::Gpu,
        SetupCause::Place,
    ];

    /// The cause's fixed word.
    pub fn word(&self) -> &'static str {
        match self {
            SetupCause::Refused => "refused",
            SetupCause::NotListed => "not-listed",
            SetupCause::NotApproved => "not-approved",
            SetupCause::Unreadable => "unreadable",
            SetupCause::Log => "log",
            SetupCause::Record => "record",
            SetupCause::BootDisk => "boot-disk",
            SetupCause::Deploy => "deploy",
            SetupCause::StackRefused => "stack-refused",
            SetupCause::StackStuck => "stack-stuck",
            SetupCause::NoNetwork { .. } => "no-network",
            SetupCause::StartFailed { .. } => "start-failed",
            SetupCause::DiskFull { .. } => "disk-full",
            SetupCause::Start => "start",
            SetupCause::Sync => "sync",
            SetupCause::Bootstrap => "bootstrap",
            SetupCause::Gpu => "gpu",
            SetupCause::Place => "place",
            SetupCause::NoCapacity { .. } => "no-capacity",
            SetupCause::Disks(_) => "disks",
        }
    }

    /// What follows the time and a space on the note's one line, without its line feed.
    fn sentence(&self) -> String {
        match self {
            SetupCause::Refused => "AWS refused a command that sets this host up.".to_string(),
            SetupCause::NoCapacity {
                instance_type,
                zones,
            } => {
                let zones = match zones.as_slice() {
                    [] => String::new(),
                    zones => format!(" {}", zones.join(",")),
                };
                format!("{NO_CAPACITY}{instance_type}{zones}.")
            }
            SetupCause::Disks(faults) => {
                let faults: Vec<String> = faults
                    .iter()
                    .map(|fault| format!("{} {}", fault.name, fault.why.word()))
                    .collect();
                format!("{DISKS}{}.", faults.join(", "))
            }
            SetupCause::NoNetwork { region } => format!("{NO_NETWORK}{region}."),
            SetupCause::StartFailed { code } => format!("{START_FAILED}{code}."),
            SetupCause::DiskFull { free_mib } => format!("{DISK_FULL}{free_mib}."),
            other => format!("This host's setup failed: {}.", other.word()),
        }
    }

    /// The cause whose [`sentence`](SetupCause::sentence) is `sentence`, or `None`.
    fn of_sentence(sentence: &str) -> Option<SetupCause> {
        if let Some(rest) = sentence.strip_prefix(NO_CAPACITY) {
            let rest = rest.strip_suffix('.')?;
            let (instance_type, zones) = match rest.split_once(' ') {
                Some((instance_type, zones)) => (instance_type, zones.split(',').collect()),
                None => (rest, Vec::new()),
            };
            let (family, size) = instance_type.split_once('.')?;
            let whole = [family, size]
                .iter()
                .chain(&zones)
                .all(|word| is_zone_name(word));
            return whole.then(|| SetupCause::NoCapacity {
                instance_type: instance_type.to_string(),
                zones: zones.into_iter().map(str::to_string).collect(),
            });
        }
        if let Some(rest) = sentence.strip_prefix(NO_NETWORK) {
            let region = rest.strip_suffix('.').filter(|name| is_zone_name(name))?;
            return Some(SetupCause::NoNetwork {
                region: region.to_string(),
            });
        }
        if let Some(rest) = sentence.strip_prefix(START_FAILED) {
            let code = rest.strip_suffix('.').filter(|code| is_reason_code(code))?;
            return Some(SetupCause::StartFailed {
                code: code.to_string(),
            });
        }
        if let Some(rest) = sentence.strip_prefix(DISK_FULL) {
            let value = rest.strip_suffix('.')?;
            let free_mib = value.parse::<u64>().ok()?;
            return (free_mib.to_string() == value).then_some(SetupCause::DiskFull { free_mib });
        }
        if let Some(rest) = sentence.strip_prefix(DISKS) {
            let faults: Vec<DiskFault> = rest
                .strip_suffix('.')?
                .split(", ")
                .map(DiskFault::of_text)
                .collect::<Option<_>>()?;
            let twice = |(at, fault): (usize, &DiskFault)| {
                faults[..at].iter().any(|other| other.name == fault.name)
            };
            return (!faults.iter().enumerate().any(twice)).then_some(SetupCause::Disks(faults));
        }
        SetupCause::ALL
            .into_iter()
            .find(|cause| cause.sentence() == sentence)
    }
}

/// What a [`SetupCause::NoCapacity`] note's sentence starts with, before its type.
const NO_CAPACITY: &str = "This host's setup failed: no-capacity ";

/// What a [`SetupCause::NoNetwork`] note's sentence starts with, before its region.
const NO_NETWORK: &str = "This host's setup failed: no-network ";

/// What a [`SetupCause::StartFailed`] note's sentence starts with, before its code.
const START_FAILED: &str = "This host's setup failed: start-failed ";

/// The number that follows is whole MiB free for the login user.
const DISK_FULL: &str = "This host's setup failed: disk-full ";

/// What a [`SetupCause::Disks`] note's sentence starts with, before its first disk.
const DISKS: &str = "This host's disks failed: ";

/// Whether `text` can be a zone in a [`SetupCause::NoCapacity`] note, or the region in a
/// [`SetupCause::NoNetwork`] one: lowercase letters, digits and
/// `-` alone, and at least one. Each half of its type, on either side of the `.`, is held to the same.
pub fn is_zone_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `text` can be the code in a [`SetupCause::StartFailed`] note, which is AWS's own for why an
/// instance's state changed, such as `Client.InternalError`: words of letters and digits with one `.`
/// between them, and 64 characters at most.
pub fn is_reason_code(text: &str) -> bool {
    text.len() <= 64
        && text
            .split('.')
            .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// A host's note: why its last failed run failed, and the Unix second the note was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunNote {
    pub at: i64,
    pub cause: SetupCause,
}

/// Writes the host `key`'s note of `cause`, as of the Unix second `now`, over one that is there. The
/// host's folder is there already: this makes none.
pub fn write_run_note(home: &Path, key: &HostKey, cause: SetupCause, now: i64) -> io::Result<()> {
    std::fs::write(
        host_run_refused_path_keyed(home, key),
        format!("{} {}\n", format_time(now), cause.sentence()),
    )
}

/// Removes the host `key`'s note. One that is not there is no error.
pub fn remove_run_note(home: &Path, key: &HostKey) -> io::Result<()> {
    match std::fs::remove_file(host_run_refused_path_keyed(home, key)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The host `key`'s note, or `None` when there is none, or it cannot be read or is not a whole note
/// as [`write_run_note`] writes it: its line feed missing, a word that is not on the list, a type, a
/// zone or a disk that is not of its form, or a time that is none.
pub fn read_run_note(home: &Path, key: &HostKey) -> Option<RunNote> {
    let text = std::fs::read_to_string(host_run_refused_path_keyed(home, key)).ok()?;
    let (time, sentence) = text.strip_suffix('\n')?.split_once(' ')?;
    let cause = SetupCause::of_sentence(sentence)?;
    Some(RunNote {
        at: parse_time(time)?,
        cause,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_795_075_954;

    /// Each cause's whole note as of [`T0`], written out, so that a changed word fails here.
    const LINES: [(SetupCause, &str); 15] = [
        (
            SetupCause::Refused,
            "2026-11-19T08:12:34Z AWS refused a command that sets this host up.\n",
        ),
        (
            SetupCause::NotListed,
            "2026-11-19T08:12:34Z This host's setup failed: not-listed.\n",
        ),
        (
            SetupCause::NotApproved,
            "2026-11-19T08:12:34Z This host's setup failed: not-approved.\n",
        ),
        (
            SetupCause::Unreadable,
            "2026-11-19T08:12:34Z This host's setup failed: unreadable.\n",
        ),
        (
            SetupCause::Log,
            "2026-11-19T08:12:34Z This host's setup failed: log.\n",
        ),
        (
            SetupCause::Record,
            "2026-11-19T08:12:34Z This host's setup failed: record.\n",
        ),
        (
            SetupCause::BootDisk,
            "2026-11-19T08:12:34Z This host's setup failed: boot-disk.\n",
        ),
        (
            SetupCause::Deploy,
            "2026-11-19T08:12:34Z This host's setup failed: deploy.\n",
        ),
        (
            SetupCause::StackRefused,
            "2026-11-19T08:12:34Z This host's setup failed: stack-refused.\n",
        ),
        (
            SetupCause::StackStuck,
            "2026-11-19T08:12:34Z This host's setup failed: stack-stuck.\n",
        ),
        (
            SetupCause::Start,
            "2026-11-19T08:12:34Z This host's setup failed: start.\n",
        ),
        (
            SetupCause::Sync,
            "2026-11-19T08:12:34Z This host's setup failed: sync.\n",
        ),
        (
            SetupCause::Bootstrap,
            "2026-11-19T08:12:34Z This host's setup failed: bootstrap.\n",
        ),
        (
            SetupCause::Gpu,
            "2026-11-19T08:12:34Z This host's setup failed: gpu.\n",
        ),
        (
            SetupCause::Place,
            "2026-11-19T08:12:34Z This host's setup failed: place.\n",
        ),
    ];

    fn host() -> (tempfile::TempDir, HostKey, std::path::PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let key = HostKey::new("orchard", "linux/amd64");
        let path = host_run_refused_path_keyed(home.path(), &key);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        (home, key, path)
    }

    /// No capacity for an `m9g.xlarge` in `zones`.
    fn full(zones: &[&str]) -> SetupCause {
        SetupCause::NoCapacity {
            instance_type: "m9g.xlarge".to_string(),
            zones: zones.iter().map(|z| z.to_string()).collect(),
        }
    }

    /// D206 W7: a no-capacity note holds its type and its zones, in their order, or no zone, and is
    /// read back as itself.
    #[test]
    fn a_no_capacity_note_holds_its_type_and_zones_and_is_read_back() {
        let (home, key, path) = host();
        for (zones, rest) in [
            (&[][..], ""),
            (&["us-east-2b"], " us-east-2b"),
            (
                &["us-east-2b", "us-east-2a", "us-east-2c"],
                " us-east-2b,us-east-2a,us-east-2c",
            ),
        ] {
            write_run_note(home.path(), &key, full(zones), T0).unwrap();
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!(
                    "2026-11-19T08:12:34Z This host's setup failed: no-capacity m9g.xlarge{rest}.\n"
                )
            );
            let want = Some(RunNote {
                at: T0,
                cause: full(zones),
            });
            assert_eq!(read_run_note(home.path(), &key), want);
        }
    }

    /// D206 W7: a no-capacity note whose type or zones are not of their form is none.
    #[test]
    fn a_no_capacity_note_not_of_its_form_is_none() {
        let (home, key, path) = host();
        for rest in [
            "",
            ".",
            " .",
            " m9g.",
            " m9gxlarge.",
            " .xlarge.",
            " m9g..",
            " m9g.xlarge",
            " m9g.xlarge..",
            " m9g.x.large.",
            " M9g.xlarge.",
            " m9g.x_large.",
            " m9g.xlarge .",
            " m9g.xlarge  us-east-2a.",
            " m9g.xlarge ,us-east-2a.",
            " m9g.xlarge us-east-2a,.",
            " m9g.xlarge us-east-2a,,us-east-2b.",
            " m9g.xlarge us-east-2a, us-east-2b.",
            " m9g.xlarge us-east-2a us-east-2b.",
            " m9g.xlarge us-east-2A.",
            " m9g.xlarge us-east-2.a.",
            "  m9g.xlarge.",
            " m9g.xlarge us-east-2a.\n",
        ] {
            let text =
                format!("2026-11-19T08:12:34Z This host's setup failed: no-capacity{rest}\n");
            std::fs::write(&path, &text).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "{text:?}");
        }
    }

    /// No network in `region`.
    fn no_network(region: &str) -> SetupCause {
        SetupCause::NoNetwork {
            region: region.to_string(),
        }
    }

    /// D252 A4: a no-network note holds its region and is read back as itself, and one whose region is not
    /// of its form, or that is cut short, is none.
    #[test]
    fn a_no_network_note_holds_its_region_and_is_read_back() {
        const LINE: &str = "2026-11-19T08:12:34Z This host's setup failed: no-network us-east-1.\n";
        let (home, key, path) = host();
        let cause = no_network("us-east-1");
        assert_eq!(cause.word(), "no-network");
        write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), LINE);
        let want = Some(RunNote { at: T0, cause });
        assert_eq!(read_run_note(home.path(), &key), want);
        for end in 0..LINE.len() {
            std::fs::write(&path, &LINE[..end]).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "Cut at {end}");
        }
        for rest in [
            "",
            ".",
            " .",
            " us-east-1",
            " us-east-1..",
            "  us-east-1.",
            " us-east-1 .",
            " us-east-1,us-east-2.",
            " US-east-1.",
            " us_east_1.",
            " us-east-1.\n",
        ] {
            let text = format!("2026-11-19T08:12:34Z This host's setup failed: no-network{rest}\n");
            std::fs::write(&path, &text).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "{text:?}");
        }
    }

    #[test]
    fn a_full_boot_disk_note_carries_only_whole_free_mib() {
        let (home, key, path) = host();
        for free_mib in [0, 17, u64::MAX] {
            let cause = SetupCause::DiskFull { free_mib };
            assert_eq!(cause.word(), "disk-full");
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            let line =
                format!("2026-11-19T08:12:34Z This host's setup failed: disk-full {free_mib}.\n");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), line);
            assert_eq!(
                read_run_note(home.path(), &key),
                Some(RunNote { at: T0, cause })
            );
            for end in 0..line.len() {
                std::fs::write(&path, &line[..end]).unwrap();
                assert_eq!(read_run_note(home.path(), &key), None, "Cut at {end}");
            }
        }
        for bad in ["", "00", "+1", "-1", " 1", "0 MiB", "18446744073709551616"] {
            let line = format!("2026-11-19T08:12:34Z This host's setup failed: disk-full {bad}.\n");
            std::fs::write(&path, line).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None);
        }
    }

    /// AWS's `code` for a machine that did not start.
    fn start_failed(code: &str) -> SetupCause {
        SetupCause::StartFailed {
            code: code.to_string(),
        }
    }

    /// D252 A6: a start-failed note holds AWS's code and is read back as itself, and one whose code is not
    /// of its form, or that is cut short, is none.
    #[test]
    fn a_start_failed_note_holds_awss_code_and_is_read_back() {
        let (home, key, path) = host();
        let longest = "a".repeat(64);
        for code in [
            "Client.InternalError",
            "Server.InternalError",
            "pending",
            &longest,
        ] {
            let cause = start_failed(code);
            assert_eq!(cause.word(), "start-failed");
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            let line =
                format!("2026-11-19T08:12:34Z This host's setup failed: start-failed {code}.\n");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), line);
            let want = Some(RunNote { at: T0, cause });
            assert_eq!(read_run_note(home.path(), &key), want);
            for end in 0..line.len() {
                std::fs::write(&path, &line[..end]).unwrap();
                assert_eq!(read_run_note(home.path(), &key), None, "Cut at {end}");
            }
        }
        for rest in [
            "",
            ".",
            " .",
            " Client.InternalError",
            " Client.InternalError..",
            " .InternalError.",
            " Client..InternalError.",
            "  Client.InternalError.",
            " Client.InternalError: Client error on launch.",
            " Client-InternalError.",
            &format!(" {longest}a."),
        ] {
            let text =
                format!("2026-11-19T08:12:34Z This host's setup failed: start-failed{rest}\n");
            std::fs::write(&path, &text).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "{text:?}");
        }
    }

    fn disks(faults: &[(&str, DiskWhy)]) -> SetupCause {
        let fault = |(name, why): &(&str, DiskWhy)| DiskFault {
            name: name.to_string(),
            why: *why,
        };
        SetupCause::Disks(faults.iter().map(fault).collect())
    }

    /// D217 K6: a disks note holds each disk with its own word, in their order, and is read back as itself.
    #[test]
    fn a_disks_note_holds_each_disk_and_its_word_and_is_read_back() {
        use DiskWhy::{Changing, Failed, NoMoreChanges};
        let (home, key, path) = host();
        let longest = "a-".repeat(19) + "bc";
        for (faults, rest) in [
            (&[("git-repo", Failed)][..], "git-repo disk".to_string()),
            (&[("D", Changing)], "D disk-changing".to_string()),
            (
                &[
                    ("9876-scratch-storage", NoMoreChanges),
                    ("agentspace-git-repo", Failed),
                    ("G", Changing),
                ],
                "9876-scratch-storage disk-limit, agentspace-git-repo disk, G disk-changing"
                    .to_string(),
            ),
            (&[(longest.as_str(), Failed)], format!("{longest} disk")),
        ] {
            let cause = disks(faults);
            assert_eq!(cause.word(), "disks");
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            let line = format!("2026-11-19T08:12:34Z This host's disks failed: {rest}.\n");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), line);
            let want = Some(RunNote { at: T0, cause });
            assert_eq!(read_run_note(home.path(), &key), want);
            for end in 0..line.len() {
                std::fs::write(&path, &line[..end]).unwrap();
                assert_eq!(read_run_note(home.path(), &key), None, "Cut at {end}");
            }
        }
    }

    /// D217 K6: a disks note is none when a name is not a disk's, a word is not on the list, or a name is
    /// there twice.
    #[test]
    fn a_disks_note_not_of_its_form_is_none() {
        let (home, key, path) = host();
        for rest in [
            "",
            ".",
            "git-repo.",
            "git-repo .",
            " disk.",
            "git-repo  disk.",
            "git-repo Disk.",
            "git-repo disks.",
            "git-repo changing.",
            "git-repo disk",
            "git-repo disk..",
            "git-repo disk,.",
            "git-repo disk, .",
            "git-repo disk,D disk.",
            "git-repo disk;D disk.",
            "git-repo disk, git-repo disk-changing.",
            "Git-repo disk.",
            "git_repo-x disk.",
            "repo disk.",
            "C disk.",
            "H disk.",
            "d disk.",
            "D: disk.",
            "../x-y disk.",
            "vol-0a40b1c2d3e4f5a60 vol disk.",
            "git-repo disk.\n",
        ] {
            let text = format!("2026-11-19T08:12:34Z This host's disks failed: {rest}\n");
            std::fs::write(&path, &text).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "{text:?}");
        }
        // One of no disk is never read back.
        write_run_note(home.path(), &key, disks(&[]), T0).unwrap();
        assert_eq!(read_run_note(home.path(), &key), None);
    }

    /// Every cause's note is one fixed line with its time, and is read back as itself.
    #[test]
    fn each_causes_note_is_its_one_fixed_line_and_is_read_back() {
        assert_eq!(LINES.map(|(cause, _)| cause), SetupCause::ALL);
        let (home, key, path) = host();
        assert_eq!(read_run_note(home.path(), &key), None);
        for (cause, line) in LINES {
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), line);
            let word = cause.word();
            let want = Some(RunNote { at: T0, cause });
            assert_eq!(read_run_note(home.path(), &key), want, "{word}");
        }
        // Written again, it holds the later time and cause alone.
        write_run_note(home.path(), &key, SetupCause::Sync, T0 + 60).unwrap();
        assert_eq!(
            read_run_note(home.path(), &key),
            Some(RunNote {
                at: T0 + 60,
                cause: SetupCause::Sync
            })
        );
        // Another platform's host has its own.
        let arm = HostKey::linux_arm64("orchard");
        assert_eq!(read_run_note(home.path(), &arm), None);
    }

    #[test]
    fn a_note_is_removed_and_one_that_is_not_there_is_no_error() {
        let (home, key, path) = host();
        remove_run_note(home.path(), &key).unwrap();
        write_run_note(home.path(), &key, SetupCause::Deploy, T0).unwrap();
        remove_run_note(home.path(), &key).unwrap();
        assert!(!path.exists());
        // A folder in its place is neither removed nor written over.
        std::fs::create_dir(&path).unwrap();
        assert!(remove_run_note(home.path(), &key).is_err());
        assert!(write_run_note(home.path(), &key, SetupCause::Deploy, T0).is_err());
        assert_eq!(read_run_note(home.path(), &key), None);
    }

    /// A host with no folder gets none from its note.
    #[test]
    fn a_note_makes_no_folder() {
        let home = tempfile::tempdir().unwrap();
        let key = HostKey::linux_arm64("orchard");
        assert!(write_run_note(home.path(), &key, SetupCause::Log, T0).is_err());
        remove_run_note(home.path(), &key).unwrap();
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    /// Every beginning of a note short of its line feed, as a reader meets one half written.
    #[test]
    fn a_half_written_note_is_none() {
        let (home, key, path) = host();
        let full = full(&["us-east-2a", "us-east-2b"]);
        let line = "2026-11-19T08:12:34Z This host's setup failed: no-capacity m9g.xlarge us-east-2a,us-east-2b.\n";
        for (cause, line) in LINES.into_iter().chain([(full, line)]) {
            for end in 0..line.len() {
                std::fs::write(&path, &line[..end]).unwrap();
                assert_eq!(
                    read_run_note(home.path(), &key),
                    None,
                    "{} cut at {end}",
                    cause.word()
                );
            }
        }
    }

    #[test]
    fn anything_but_a_whole_note_of_a_known_word_is_none() {
        let (home, key, path) = host();
        for text in [
            // A word that is not on the list, `refused` in the others' sentence included.
            "2026-11-19T08:12:34Z This host's setup failed: resync.\n",
            "2026-11-19T08:12:34Z This host's setup failed: refused.\n",
            "2026-11-19T08:12:34Z This host's setup failed: stack-refused us-east-2a.\n",
            "2026-11-19T08:12:34Z This host's setup failed: Deploy.\n",
            "2026-11-19T08:12:34Z This host's setup failed: .\n",
            "2026-11-19T08:12:34Z This host's setup failed.\n",
            "2026-11-19T08:12:34Z Another sentence.\n",
            // A time that is none, or is missing.
            "yesterday AWS refused a command that sets this host up.\n",
            "2026-13-19T08:12:34Z This host's setup failed: deploy.\n",
            "2026-11-19 08:12:34 This host's setup failed: deploy.\n",
            " AWS refused a command that sets this host up.\n",
            "This host's setup failed: deploy.\n",
            // More than the one line, or another line end.
            "2026-11-19T08:12:34Z This host's setup failed: deploy.\r\n",
            "2026-11-19T08:12:34Z This host's setup failed: deploy.\n\n",
            "2026-11-19T08:12:34Z  This host's setup failed: deploy.\n",
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read_run_note(home.path(), &key), None, "{text:?}");
        }
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read_run_note(home.path(), &key), None);
    }

    /// v1.13's reader, copied from it as it was built: what an older build makes of a note.
    fn v1_13_reads(text: &str) -> Option<i64> {
        const SENTENCE: &str = "AWS refused a command that sets this host up.\n";
        parse_time(text.strip_suffix(SENTENCE)?.strip_suffix(' ')?)
    }

    /// v1.15's reader of a note's sentence, copied from it as it was built, with the word in the place of
    /// the cause.
    fn v1_15_reads(text: &str) -> Option<(i64, String)> {
        const NO_CAPACITY: &str = "This host's setup failed: no-capacity ";
        const WORDS: [&str; 12] = [
            "refused",
            "not-listed",
            "not-approved",
            "unreadable",
            "log",
            "record",
            "deploy",
            "start",
            "sync",
            "bootstrap",
            "gpu",
            "place",
        ];
        fn sentence(word: &str) -> String {
            match word {
                "refused" => "AWS refused a command that sets this host up.".to_string(),
                other => format!("This host's setup failed: {other}."),
            }
        }
        fn of_sentence(sentence_read: &str) -> Option<String> {
            if let Some(rest) = sentence_read.strip_prefix(NO_CAPACITY) {
                let rest = rest.strip_suffix('.')?;
                let (instance_type, zones) = match rest.split_once(' ') {
                    Some((instance_type, zones)) => (instance_type, zones.split(',').collect()),
                    None => (rest, Vec::new()),
                };
                let (family, size) = instance_type.split_once('.')?;
                let whole = [family, size]
                    .iter()
                    .chain(&zones)
                    .all(|word| is_zone_name(word));
                return whole.then(|| "no-capacity".to_string());
            }
            WORDS
                .into_iter()
                .find(|word| sentence(word) == sentence_read)
                .map(str::to_string)
        }
        let (time, sentence) = text.strip_suffix('\n')?.split_once(' ')?;
        let word = of_sentence(sentence)?;
        Some((parse_time(time)?, word))
    }

    /// D215 R1, D217 K6, D252 A4 and A7: v1.15's reader takes a note of a cause that came after it as one
    /// it cannot read, and still reads every other cause's.
    #[test]
    fn the_build_before_reads_every_note_but_those_of_later_causes() {
        let (home, key, path) = host();
        let disk = disks(&[("D", DiskWhy::Failed)]);
        let network = no_network("us-east-1");
        let unstarted = start_failed("Client.InternalError");
        let more = [
            full(&["us-east-2a"]),
            disk.clone(),
            network.clone(),
            unstarted.clone(),
        ];
        let new = [
            SetupCause::BootDisk,
            SetupCause::StackRefused,
            SetupCause::StackStuck,
            network.clone(),
            unstarted.clone(),
            disk,
        ];
        for cause in SetupCause::ALL.into_iter().chain(more) {
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            let read = v1_15_reads(&std::fs::read_to_string(&path).unwrap());
            let want = (!new.contains(&cause)).then(|| (T0, cause.word().to_string()));
            assert_eq!(read, want, "{}", cause.word());
        }
    }

    /// D197 W5: v1.13's reader still reads a `refused` note, and reads no other cause's, which it
    /// takes as a note it cannot read. A note v1.13 wrote is read here as `refused`.
    #[test]
    fn the_build_before_reads_refused_alone_and_its_own_note_is_read() {
        let (home, key, path) = host();
        let more = [
            full(&["us-east-2a"]),
            disks(&[("D", DiskWhy::Failed)]),
            no_network("us-east-1"),
            start_failed("Client.InternalError"),
        ];
        for cause in SetupCause::ALL.into_iter().chain(more) {
            write_run_note(home.path(), &key, cause.clone(), T0).unwrap();
            let read = v1_13_reads(&std::fs::read_to_string(&path).unwrap());
            let want = (cause == SetupCause::Refused).then_some(T0);
            assert_eq!(read, want, "{}", cause.word());
        }
        std::fs::write(
            &path,
            "2026-11-19T08:12:34Z AWS refused a command that sets this host up.\n",
        )
        .unwrap();
        assert_eq!(
            read_run_note(home.path(), &key),
            Some(RunNote {
                at: T0,
                cause: SetupCause::Refused
            })
        );
    }
}
