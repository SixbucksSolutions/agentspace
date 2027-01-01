//! A host's extra disk, as a person or a lease asks for it: its name or letter, and its size
//! (docs/decisions.md, D219 N1, N2 and N4, D230 X2 and X3; docs/operator.md, disk).
//!
//! A Linux disk has a name and a Windows disk a letter. The caller, which knows the platform, says
//! which of the two it takes. Neither check trims.

use std::fmt;

/// The platform whose disks have letters.
const WINDOWS_AMD64: &str = "windows/amd64";

/// Reserved for the host's own disk, requested with `--ephemeral-local-nvme` (D257 F2).
pub const FAST_SCRATCH: &str = "fast-scratch";

/// The smallest disk, which is agentspace's own limit (D234 P6).
pub const DISK_MIN_GIB: i32 = 32;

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
    /// The host's own disk already has that name.
    Reserved,
}

impl fmt::Display for DiskNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DiskNameError::Form => {
                "MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more"
            }
            DiskNameError::Reserved => "is reserved for --ephemeral-local-nvme",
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
    if v == FAST_SCRATCH {
        return Err(DiskNameError::Reserved);
    }
    let empty = |word: &str| {
        word.len() == 1 || word.bytes().all(|b| b.is_ascii_digit()) || EMPTY_WORDS.contains(&word)
    };
    if v.split('-').all(empty) {
        return Err(DiskNameError::SaysNothing);
    }
    Ok(v.to_owned())
}

/// Why a disk cannot be of a size: the GiB given, and the most its platform allows. Its `Display` is a whole
/// sentence with no period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSizeError {
    pub given: i32,
    pub max: i32,
}

impl fmt::Display for DiskSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let DiskSizeError { given, max } = self;
        write!(
            f,
            "A disk's size MUST be from {DISK_MIN_GIB} to {max} GiB, not {given}"
        )
    }
}

/// Whether a disk of `platform` can have `gib` GiB, which is all a disk is asked for with (D230 X2).
pub fn check_disk_gib(platform: &str, gib: i32) -> Result<(), DiskSizeError> {
    let max = disk_max_gib(platform);
    if (DISK_MIN_GIB..=max).contains(&gib) {
        Ok(())
    } else {
        Err(DiskSizeError { given: gib, max })
    }
}
