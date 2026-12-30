//! Every refusal docs/state.md gives for the host registry, the project list and a host's run
//! lock, as a typed error. Each message is in agentspace's own words and names no path: a caller
//! prints it, and a path outside the home folder MUST NOT reach it (D1). The shape follows
//! agentspace-state's `StoreError`: a variant for the lock, one for a file that cannot be read, one
//! for a file that is not valid and one for a file that cannot be written, each saying why.

use agentspace_state::{WriteFailure, with_system_code};
use std::fmt;

/// Why a file is not valid (docs/state.md, "What makes a file not valid, beyond its schema", and
/// the project list's rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// The bytes are not UTF-8.
    NotUtf8,
    /// The text is not one JSON value.
    NotJson,
    /// An object names one member twice.
    RepeatedMember,
    /// The document fails its schema, a `version` other than 0 and a `null` member included.
    Schema,
    /// Two records of the registry share a `project` and a platform, a record without `platform`
    /// counting as `linux/arm64` (D91). The name is the one it had when the key was the project
    /// alone, so every caller that matches it keeps its meaning.
    RepeatedProject,
    /// A record's stack is not D91's name for its own project and platform: `agentspace-host-<p>`
    /// with `<p>` other than a `linux/arm64` record's project, or for a record of another platform,
    /// anything but `agentspace-<os>-<arch>-host-<project>` of its own.
    StackOfAnotherProject,
    /// Two approvals of one entry of the project list name one `platform` (pin P4 of v0.12-T01).
    /// A reader treats the file as one that fails its schema.
    RepeatedPlatform,
    /// A `last_attempt_at` that matches its pattern but names no real instant.
    TimeNamesNoInstant,
    /// Two entries of the project list share a `name`.
    RepeatedName,
    /// An `approved` date that matches its pattern but names no real day.
    DateNamesNoDay,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Invalid::NotUtf8 => "its bytes are not UTF-8",
            Invalid::NotJson => "it is not JSON",
            Invalid::RepeatedMember => "an object names one member twice",
            Invalid::Schema => "it does not match its schema",
            Invalid::RepeatedProject => "two records share a project and a platform",
            Invalid::StackOfAnotherProject => {
                "a stack names a project or a platform other than its record's"
            }
            Invalid::RepeatedPlatform => "two approvals of one entry share a platform",
            Invalid::TimeNamesNoInstant => "a time names no real instant",
            Invalid::RepeatedName => "two entries share a name",
            Invalid::DateNamesNoDay => "a date names no real day",
        })
    }
}

/// Why a file or folder could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// A file is where agentspace's folder, a host's folder or the home folder belongs.
    FolderIsAFile,
    /// A folder could not be made, with the system's own error number where it gave one.
    CannotMakeFolder(Option<u32>),
    /// Something that is not a file, such as a folder, is where a file belongs. Nothing in
    /// agentspace repairs, rewrites or removes it, and a reader treats it as a file that is not
    /// valid, never as a missing file (docs/state.md).
    NotAFile,
    /// The file cannot be opened.
    CannotOpen,
    /// The file was opened and cannot be read.
    CannotRead,
    /// A lock file could not be opened, for a reason other than another process holding it, such as
    /// access denied or a folder at its path. It is never a free lock.
    CannotOpenLock,
    /// The file could not be replaced: which step failed, and the system's own error number where
    /// it gave one (docs/state.md, Replacing a file).
    CannotWrite(WriteFailure),
    /// A change that would not be valid. Nothing was written.
    ChangeNotValid(Invalid),
    /// A change to one host's record, for a project that has none. No operator command adds a
    /// record, so nothing was written (docs/state.md, "Who writes it").
    NoSuchRecord,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::FolderIsAFile => f.write_str("a file is where a folder belongs"),
            Failure::CannotMakeFolder(code) => {
                f.write_str(&with_system_code("the folder could not be made", *code))
            }
            Failure::NotAFile => {
                f.write_str("something that is not a file is where the file belongs")
            }
            Failure::CannotOpen => f.write_str("the file could not be opened"),
            Failure::CannotRead => f.write_str("the file could not be read"),
            Failure::CannotOpenLock => f.write_str("the lock file could not be opened"),
            Failure::CannotWrite(why) => write!(f, "{why}"),
            Failure::ChangeNotValid(why) => write!(f, "the change is not valid: {why}"),
            Failure::NoSuchRecord => f.write_str("the registry has no record of that project"),
        }
    }
}

/// Why a read, a lock or a write failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostsError {
    /// Another process held the host registry lock until the wait of 30 seconds ran out.
    Busy,
    /// The host registry lock could not be taken for a reason other than another process holding
    /// it. It is never reported as busy.
    CannotLock(Failure),
    /// The registry or the project list could not be read, or a folder is where it belongs. A
    /// reader treats it as a file that is not valid (docs/state.md).
    Unreadable(Failure),
    /// The registry or the project list is not valid.
    NotValid(Invalid),
    /// The registry could not be written, or the change would not be valid.
    Unwritable(Failure),
    /// A project that is not in the lease contract's normalized form, so no path is made from it.
    BadProject,
    /// A host's run lock could not be taken for a reason other than another process holding it. It
    /// is not a free lock: the caller starts or runs nothing (docs/state.md).
    CannotLockRun(Failure),
    /// The guard's lock could not be taken, or tried, for a reason other than another process
    /// holding it. It is not a free lock: the caller runs nothing (docs/state.md, The guard's
    /// lock).
    CannotLockGuard(Failure),
}

impl fmt::Display for HostsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostsError::Busy => f.write_str("The host registry is in use by another command."),
            HostsError::CannotLock(why) => {
                write!(f, "The host registry could not be locked: {why}.")
            }
            HostsError::Unreadable(why) => write!(f, "The file could not be read: {why}."),
            HostsError::NotValid(why) => write!(f, "The file is not valid: {why}."),
            HostsError::Unwritable(why) => {
                write!(f, "The host registry could not be written: {why}.")
            }
            HostsError::BadProject => {
                f.write_str("The project's name is not in its normalized form.")
            }
            HostsError::CannotLockRun(why) => {
                write!(f, "The provisioning run's lock could not be taken: {why}.")
            }
            HostsError::CannotLockGuard(why) => {
                write!(f, "The guard's lock could not be taken: {why}.")
            }
        }
    }
}

impl std::error::Error for HostsError {}

/// What a replace that failed says of the file: a folder at its path is [`Failure::NotAFile`], as
/// it is for a reader, and everything else is [`Failure::CannotWrite`].
impl From<WriteFailure> for Failure {
    fn from(why: WriteFailure) -> Failure {
        match why {
            WriteFailure::FolderInItsPlace => Failure::NotAFile,
            why => Failure::CannotWrite(why),
        }
    }
}

/// Why a project could not be added to the project list, by [`crate::add_project`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectsError {
    /// The list could not be read, or a folder is where it belongs.
    Unreadable(Failure),
    /// The list is not valid.
    NotValid(Invalid),
    /// The project is on the list already.
    AlreadyListed,
    /// The list could not be written, or the change would not be valid.
    Unwritable(Failure),
}

impl fmt::Display for ProjectsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectsError::Unreadable(why) => {
                write!(f, "The project list could not be read: {why}.")
            }
            ProjectsError::NotValid(why) => {
                write!(f, "The project list could not be read: {why}.")
            }
            ProjectsError::AlreadyListed => {
                f.write_str("The project is on the project list already.")
            }
            ProjectsError::Unwritable(why) => {
                write!(f, "The project list could not be written: {why}.")
            }
        }
    }
}

impl std::error::Error for ProjectsError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_could_not_be_made_says_the_systems_number() {
        assert_eq!(
            HostsError::Unwritable(Failure::CannotMakeFolder(Some(5))).to_string(),
            if cfg!(windows) {
                "The host registry could not be written: the folder could not be made: Windows error 5."
            } else {
                "The host registry could not be written: the folder could not be made: error 5."
            }
        );
        assert_eq!(
            Failure::CannotMakeFolder(None).to_string(),
            "the folder could not be made"
        );
    }

    #[test]
    fn a_file_where_a_folder_belongs_names_no_one_folder() {
        // The failure covers `.agentspace`, `hosts`, a host's folder and the home folder.
        assert_eq!(
            Failure::FolderIsAFile.to_string(),
            "a file is where a folder belongs"
        );
        assert_eq!(
            HostsError::CannotLockRun(Failure::FolderIsAFile).to_string(),
            "The provisioning run's lock could not be taken: a file is where a folder belongs."
        );
        assert_eq!(
            HostsError::CannotLockGuard(Failure::CannotOpenLock).to_string(),
            "The guard's lock could not be taken: the lock file could not be opened."
        );
    }
}
