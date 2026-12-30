//! Why a file of agentspace's was not written or deleted, and how a failure is said: the step that
//! failed, in agentspace's own words, and then the system's own error number (state.md, Replacing a
//! file; D252 A12).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. **A text made here MUST NOT hold the system's
//! own words or a value**, and it holds a path only when the caller's own words do.

use crate::atomic::WriteFailure;
use crate::sys;
use std::fmt;
use std::io;

/// Why agentspace's file was not written or deleted. Its text names the step and the number, never a
/// path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwritten {
    /// The folder the file belongs in could not be made, or not looked at.
    CannotMakeFolder(Option<u32>),
    /// The content could not be encrypted for the user.
    CannotEncrypt(Option<u32>),
    /// The file could not be deleted.
    CannotDelete(Option<u32>),
    /// The file could not be replaced.
    File(WriteFailure),
}

impl Unwritten {
    /// The system's error number, where the system gave one.
    pub fn code(self) -> Option<u32> {
        match self {
            Unwritten::CannotMakeFolder(code)
            | Unwritten::CannotEncrypt(code)
            | Unwritten::CannotDelete(code) => code,
            Unwritten::File(why) => why.code(),
        }
    }
}

impl fmt::Display for Unwritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let step = match self {
            Unwritten::CannotMakeFolder(_) => "the folder could not be made",
            Unwritten::CannotEncrypt(_) => "it could not be encrypted",
            Unwritten::CannotDelete(_) => "the file could not be deleted",
            Unwritten::File(why) => return why.fmt(f),
        };
        f.write_str(&with_system_code(step, self.code()))
    }
}

impl std::error::Error for Unwritten {}

impl From<WriteFailure> for Unwritten {
    fn from(why: WriteFailure) -> Unwritten {
        Unwritten::File(why)
    }
}

/// The system's error number of `e`, where it has one.
pub fn system_code(e: &io::Error) -> Option<u32> {
    e.raw_os_error().map(i32::cast_unsigned)
}

/// `step`, and then the system's error number where there is one: `<step>: Windows error <n>` on
/// Windows and `<step>: error <n>` elsewhere.
pub fn with_system_code(step: &str, code: Option<u32>) -> String {
    match code {
        Some(code) => format!("{step}: {}", sys::describe_code(code)),
        None => step.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_says_its_step_and_the_number_alone() {
        let n = |code| sys::describe_code(code);
        for (why, code, text) in [
            (
                Unwritten::CannotMakeFolder(Some(5)),
                Some(5),
                format!("the folder could not be made: {}", n(5)),
            ),
            (
                Unwritten::CannotEncrypt(Some(13)),
                Some(13),
                format!("it could not be encrypted: {}", n(13)),
            ),
            (
                Unwritten::CannotDelete(Some(32)),
                Some(32),
                format!("the file could not be deleted: {}", n(32)),
            ),
            (
                Unwritten::from(WriteFailure::CannotReplace(5)),
                Some(5),
                format!("the file could not be replaced: {}", n(5)),
            ),
            (
                Unwritten::from(WriteFailure::NoFileName),
                None,
                "the path names no file".to_string(),
            ),
            (
                Unwritten::CannotMakeFolder(None),
                None,
                "the folder could not be made".to_string(),
            ),
        ] {
            assert_eq!(why.code(), code, "{why:?}");
            assert_eq!(why.to_string(), text);
        }
    }

    #[test]
    fn an_error_with_no_number_has_none() {
        assert_eq!(system_code(&io::Error::other("made up")), None);
        assert_eq!(system_code(&io::Error::from_raw_os_error(5)), Some(5));
        assert_eq!(with_system_code("a step", None), "a step");
    }
}
