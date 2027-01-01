//! Scope of a forwarded command (D261 G4, D262 P1).
//! RFC 2119 keywords state requirements.

use std::ffi::{OsStr, OsString};

use agentspace_values::HostKey;

use crate::{ErrorCode, LeaseError, Sub};

/// Only the laptop's end of the connection supplies this prefix. A second
/// one MUST fail even on a line on which help would otherwise win.
pub fn split(args: &[OsString]) -> Result<(Option<HostKey>, &[OsString]), LeaseError> {
    let bad = || {
        super::parse::usage(
            "Option --asked-by takes one host name before the command, once.".to_owned(),
            None,
        )
    };
    let (caller, rest) = match args {
        [flag, host, rest @ ..] if flag.eq_ignore_ascii_case("--asked-by") => {
            let key = host
                .to_str()
                .and_then(HostKey::parse_supported)
                .ok_or_else(bad)?;
            (Some(key), rest)
        }
        _ => (None, args),
    };
    if rest.iter().any(|arg| {
        arg.as_encoded_bytes()
            .split(|&b| b == b'=')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(b"--asked-by"))
    }) {
        return Err(bad());
    }
    Ok((caller, rest))
}

pub fn denied() -> LeaseError {
    LeaseError {
        code: ErrorCode::NotAllowed,
        message: "This request is not allowed from a host. Nothing was done.".to_owned(),
        field: None,
        lease_id: None,
        state: None,
    }
}

fn check_project(key: &HostKey, value: &OsStr) -> Result<(), LeaseError> {
    if value
        .to_str()
        .and_then(|v| agentspace_values::project(v).ok())
        .as_ref()
        == Some(&key.project)
    {
        Ok(())
    } else {
        Err(LeaseError {
            message: "A host can ask only for its own project. Nothing was done.".to_owned(),
            field: Some("project".to_owned()),
            ..denied()
        })
    }
}

/// Apply the scope to parsed words before any command-specific lookup,
/// including the list of hosts in the diagnostic for a missing --host.
pub fn bind(
    key: &HostKey,
    sub: Sub,
    flags: &mut Vec<(String, OsString)>,
    id: &mut Option<OsString>,
) -> Result<(), LeaseError> {
    match sub {
        Sub::Create | Sub::List | Sub::CopyMake | Sub::CopyList | Sub::CopyDelete => {
            if let Some((_, value)) = flags.iter().find(|(name, _)| name == "project") {
                check_project(key, value)?;
            } else {
                flags.push(("project".to_owned(), OsString::from(&key.project)));
            }
        }
        Sub::ProjectShow => {
            check_project(key, id.get_or_insert_with(|| OsString::from(&key.project)))?;
        }
        Sub::Get | Sub::Touch | Sub::Renew | Sub::Release | Sub::Resize => {}
        Sub::ProjectCreate | Sub::ProjectLimits | Sub::ProjectDisks => return Err(denied()),
    }
    Ok(())
}
