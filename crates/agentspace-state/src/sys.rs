//! The system half, chosen by platform: the Windows half is the contract's, and the other is std's
//! nearest equivalent (unix.rs), which is not.

#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

#[cfg(not(windows))]
#[path = "unix.rs"]
mod imp;

pub use imp::{create_temp_file, describe_code, open_lock, open_read, replace};

/// Why the lock file could not be opened.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenFailure {
    /// Another process holds it: the only failure that is tried again.
    Held,
    /// Anything else, such as access denied or a folder at its path.
    Other,
}

/// Why a file could not be moved over another, with the system's own error code, which a caller
/// names in its text (`describe_code`; state.md, Replacing a file).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceFailure {
    /// The target is in use and the rename can succeed later: tried again, up to a deadline. Only
    /// the Windows half makes it: a sharing or lock violation, or access denied on a target that is
    /// a regular file and not read-only, which is a file whose deletion is pending.
    #[cfg_attr(not(windows), allow(dead_code))]
    Held(u32),
    /// Anything else: fails at once.
    Other(u32),
}

impl ReplaceFailure {
    /// The system's error code the rename failed with.
    pub fn code(self) -> u32 {
        match self {
            ReplaceFailure::Held(code) | ReplaceFailure::Other(code) => code,
        }
    }
}
