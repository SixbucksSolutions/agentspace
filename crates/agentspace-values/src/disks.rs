//! A host's extra disk, as a person or a lease asks for it: its name or letter, and gp3's limits
//! (docs/decisions.md, D217 K1 and K2, D219 N1, N2 and N4; docs/operator.md, disk).
//!
//! A Linux disk has a name and a Windows disk a letter. The caller, which knows the platform, says
//! which of the two it takes. Neither check trims.

use std::fmt;

/// The platform whose disks have letters.
const WINDOWS_AMD64: &str = "windows/amd64";

/// The smallest disk. AWS allows 500 IOPS a GiB, and a disk asked for with no figures has 16,000.
pub const DISK_MIN_GIB: i32 = 32;
/// The speed of a disk asked for with no figures (D217 K1, D222 V2).
pub const DISK_IOPS: i32 = 16_000;
pub const DISK_MBPS: i32 = 1_000;

/// AWS's limits for a gp3 volume, from
/// <https://docs.aws.amazon.com/ebs/latest/userguide/general-purpose.html>, read 2026-12-27: 3,000 to
/// 80,000 IOPS, at most 500 for each GiB; 125 to 2,000 MiB/s, at most 0.25 for each IOPS.
const IOPS_RANGE: (i32, i32) = (3_000, 80_000);
const IOPS_PER_GIB: i32 = 500;
const MBPS_RANGE: (i32, i32) = (125, 2_000);
const IOPS_PER_MBPS: i32 = 4;

/// The most GiB a disk of `platform` can have: 512 on Linux (D209 X3), and 16,384 on Windows. AWS's
/// own limit, 65,536, is past both.
pub fn disk_max_gib(platform: &str) -> i32 {
    if platform == WINDOWS_AMD64 {
        16_384
    } else {
        512
    }
}

/// A disk's letter, `D` to `G` in either case, in upper case; `None` for anything else.
pub fn disk_letter(v: &str) -> Option<char> {
    match v.as_bytes() {
        [b] if matches!(b.to_ascii_uppercase(), b'D'..=b'G') => {
            Some(char::from(b.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// What a good name says, with an example of each kind, for the end of a refusal.
pub const DISK_NAME_ADVICE: &str = "Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.";

/// Why a text is not a disk's name. Its `Display` goes after `it ` in a caller's sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskNameError {
    /// Not 3 to 40 lower-case letters, digits and single hyphens, of two words or more.
    Form,
    /// Every word of it is one that says nothing.
    SaysNothing,
}

impl fmt::Display for DiskNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DiskNameError::Form => {
                "MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more"
            }
            DiskNameError::SaysNothing => {
                "says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not"
            }
        })
    }
}

/// The words that say nothing by themselves (D219 N2), beside every number and every single letter.
const EMPTY_WORDS: [&str; 14] = [
    "data", "disk", "disks", "drive", "drives", "ebs", "extra", "mount", "new", "storage", "vol",
    "volume", "volumes", "ssd",
];

/// Whether a text has the form of a disk's name, whatever it says: what a disk that is already there
/// is asked for by.
pub fn is_disk_name_form(v: &str) -> bool {
    (3..=40).contains(&v.len())
        && v.contains('-')
        && v.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// A new disk's name (D219 N2): lower-case letters, digits and single hyphens, 3 to 40 characters, of
/// two words or more, with at least one word that says something. It is given back as it is.
pub fn disk_name(v: &str) -> Result<String, DiskNameError> {
    if !is_disk_name_form(v) {
        return Err(DiskNameError::Form);
    }
    let empty = |word: &str| {
        word.len() == 1 || word.bytes().all(|b| b.is_ascii_digit()) || EMPTY_WORDS.contains(&word)
    };
    if v.split('-').all(empty) {
        return Err(DiskNameError::SaysNothing);
    }
    Ok(v.to_owned())
}

/// A disk's speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpeed {
    pub iops: i32,
    /// MiB/s.
    pub mbps: i32,
}

/// Why a disk of a size and a speed cannot be made. Its `Display` is a whole sentence with no period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskLimit {
    /// The size, in GiB, and the most this platform allows.
    Gib { given: i32, max: i32 },
    /// The IOPS are outside gp3's range.
    Iops { given: i32 },
    /// The IOPS are more than this size allows.
    IopsForGib { given: i32, gib: i32, max: i32 },
    /// The MiB/s are outside gp3's range.
    Mbps { given: i32 },
    /// The MiB/s are more than these IOPS allow.
    MbpsForIops { given: i32, iops: i32, max: i32 },
}

impl fmt::Display for DiskLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiskLimit::Gib { given, max } => {
                write!(
                    f,
                    "A disk's size MUST be from {DISK_MIN_GIB} to {max} GiB, not {given}"
                )
            }
            DiskLimit::Iops { given } => write!(
                f,
                "A disk's IOPS MUST be from {} to {}, not {given}",
                IOPS_RANGE.0, IOPS_RANGE.1
            ),
            DiskLimit::IopsForGib { given, gib, max } => write!(
                f,
                "A disk of {gib} GiB can have at most {max} IOPS, {IOPS_PER_GIB} for each GiB, not {given}"
            ),
            DiskLimit::Mbps { given } => write!(
                f,
                "A disk's MiB/s MUST be from {} to {}, not {given}",
                MBPS_RANGE.0, MBPS_RANGE.1
            ),
            DiskLimit::MbpsForIops { given, iops, max } => write!(
                f,
                "A disk of {iops} IOPS can have at most {max} MiB/s, 1 for each {IOPS_PER_MBPS} IOPS, not {given}"
            ),
        }
    }
}

/// The speed a disk of `gib` GiB is asked for, or the first limit it passes. IOPS not given are 16,000.
/// MiB/s not given are 1,000, or as many as the IOPS allow when that is fewer.
pub fn disk_speed(
    platform: &str,
    gib: i32,
    iops: Option<i32>,
    mbps: Option<i32>,
) -> Result<DiskSpeed, DiskLimit> {
    let max = disk_max_gib(platform);
    if !(DISK_MIN_GIB..=max).contains(&gib) {
        return Err(DiskLimit::Gib { given: gib, max });
    }
    let iops = iops.unwrap_or(DISK_IOPS);
    if !(IOPS_RANGE.0..=IOPS_RANGE.1).contains(&iops) {
        return Err(DiskLimit::Iops { given: iops });
    }
    let max = gib * IOPS_PER_GIB;
    if iops > max {
        return Err(DiskLimit::IopsForGib {
            given: iops,
            gib,
            max,
        });
    }
    let max = iops / IOPS_PER_MBPS;
    let mbps = mbps.unwrap_or(DISK_MBPS.min(max));
    if !(MBPS_RANGE.0..=MBPS_RANGE.1).contains(&mbps) {
        return Err(DiskLimit::Mbps { given: mbps });
    }
    if mbps > max {
        return Err(DiskLimit::MbpsForIops {
            given: mbps,
            iops,
            max,
        });
    }
    Ok(DiskSpeed { iops, mbps })
}
