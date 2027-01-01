//! agentspace-cli (docs/decisions.md, D38): the lease CLI's command line, help, errors and output.
//!
//! RFC 2119 keywords in this crate's comments; the capitals are load-bearing. The library never
//! writes to stdout or stderr, except `main_with`, which is the program's own entry point and gives the
//! run the one [`Talk`] that writes to stderr, and it never panics on bad input.

mod caller;
pub mod commands;
mod console;
mod disk;
mod help;
mod osx;
mod parse;
mod quote;
mod run;
mod talk;

use std::ffi::OsString;

pub use commands::{Installed, TokenStep};
pub use quote::quote_os;
pub use run::{Outcome, World, execute, execute_in, main_with};
pub use talk::Talk;

/// Lease and project subcommands (D153 F11, D191 P1, D261 G7 and G8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Create,
    Get,
    Renew,
    Release,
    Resize,
    List,
    Touch,
    ProjectCreate,
    ProjectLimits,
    ProjectDisks,
    ProjectShow,

    CopyMake,
    CopyList,
    CopyDelete,
}

impl Sub {
    /// The subcommand's name, in lowercase.
    pub fn name(self) -> &'static str {
        match self {
            Sub::Create => "create",
            Sub::Get => "get",
            Sub::Renew => "renew",
            Sub::Release => "release",
            Sub::List | Sub::CopyList => "list",
            Sub::CopyMake => "make",
            Sub::CopyDelete => "delete",
            Sub::Resize => "resize",
            Sub::Touch => "touch",
            Sub::ProjectCreate => "create",
            Sub::ProjectLimits => "limits",
            Sub::ProjectDisks => "disks",
            Sub::ProjectShow => "show",
        }
    }

    /// The command it is a subcommand of, in lowercase.
    pub fn command(self) -> &'static str {
        match self {
            Sub::ProjectCreate | Sub::ProjectLimits | Sub::ProjectDisks | Sub::ProjectShow => {
                "project"
            }
            Sub::CopyMake | Sub::CopyList | Sub::CopyDelete => "copy",
            _ => "lease",
        }
    }

    /// The words that reach it, as every message spells them: `agentspace lease create`.
    pub(crate) fn line(self) -> String {
        format!("agentspace {} {}", self.command(), self.name())
    }
}

/// A command line that has no usage error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub sub: Sub,
    /// The authenticated caller of a forwarded command. Absent on the laptop.
    pub asked_by: Option<agentspace_values::HostKey>,
    /// Each flag's lowercase long name and its value as given, in line order. A switch's value is empty.
    pub flags: Vec<(String, OsString)>,
    /// The one positional argument: a lease ID, a project name, a disk name or a copy ID.
    pub id: Option<OsString>,
}

/// The error codes, each with its exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Internal,
    Usage,
    InvalidValue,
    OutOfRange,
    NotFound,
    NotAllowed,
    CannotResize,
    InvalidState,
    /// From v1.12: the caller's AWS sign-in has expired or is missing (D187, D188 L4).
    SignInExpired,
    /// From v1.13: the project has no host on the lease's platform and is not on the project list
    /// (D191 U1).
    UnknownProject,
    OverLimit,
}

impl ErrorCode {
    pub fn exit_code(self) -> u8 {
        match self {
            ErrorCode::Internal | ErrorCode::SignInExpired => 1,
            ErrorCode::Usage | ErrorCode::InvalidValue | ErrorCode::OutOfRange => 2,
            ErrorCode::NotFound
            | ErrorCode::UnknownProject
            | ErrorCode::NotAllowed
            | ErrorCode::OverLimit => 3,
            ErrorCode::InvalidState | ErrorCode::CannotResize => 4,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Internal => "internal",
            ErrorCode::Usage => "usage",
            ErrorCode::InvalidValue => "invalid_value",
            ErrorCode::OutOfRange => "out_of_range",
            ErrorCode::NotFound => "not_found",
            ErrorCode::NotAllowed => "not_allowed",
            ErrorCode::CannotResize => "cannot_resize",
            ErrorCode::InvalidState => "invalid_state",
            ErrorCode::SignInExpired => "sign_in_expired",
            ErrorCode::UnknownProject => "unknown_project",
            ErrorCode::OverLimit => "over_limit",
        }
    }
}

/// One error document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseError {
    pub code: ErrorCode,
    pub message: String,
    pub field: Option<String>,
    pub lease_id: Option<String>,
    pub state: Option<String>,
}

impl LeaseError {
    pub fn internal(message: impl Into<String>) -> LeaseError {
        LeaseError {
            code: ErrorCode::Internal,
            message: message.into(),
            field: None,
            lease_id: None,
            state: None,
        }
    }
}
