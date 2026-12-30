//! The laptop files `sync` and `deploy` read and write (docs/operator.md, Laptop files, What the
//! prototype took from its checkout; docs/state.md, Files in the checkout).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Every path is built from [`Context::home`]**, made full against the working folder, and
//!   never from an environment variable.
//! - **A file the operator writes under `%USERPROFILE%\.agentspace\operator` that cannot be
//!   written MUST fail the command before anything reads it**, with exactly
//!   `agentspace: Cannot write <path>: <code>.`, `<code>` the system's error number (`Windows error
//!   5`; [`cannot_write_for`]) and `<path>` the file's or folder's full path (FA-16): the
//!   first one whose creation or write failed, so an `operator` folder that cannot be made is
//!   named itself, never a file or folder below it (operator.md, What the prototype took from
//!   its checkout).

use std::path::{Path, PathBuf};

use agentspace_operator_api::{CallerFailure, Context, Failure, LocalswimTarget};

use crate::embedded::TEMPLATE;

/// The places under the home folder.
pub(crate) struct Places {
    /// `%USERPROFILE%\.agentspace`.
    pub(crate) agentspace: PathBuf,
    /// `%USERPROFILE%\.agentspace\operator`.
    pub(crate) operator: PathBuf,
}

impl Places {
    pub(crate) fn new(ctx: &Context) -> Places {
        let home = std::path::absolute(&ctx.home).unwrap_or_else(|_| ctx.home.clone());
        let agentspace = home.join(".agentspace");
        Places {
            operator: agentspace.join("operator"),
            agentspace,
        }
    }

    /// `%USERPROFILE%\.agentspace\ca\agentspace_ca.pub`.
    pub(crate) fn ca_public_key(&self) -> PathBuf {
        self.agentspace.join("ca").join("agentspace_ca.pub")
    }

    /// `%USERPROFILE%\.agentspace\stack-parameters.json`.
    pub(crate) fn stack_parameters(&self) -> PathBuf {
        self.agentspace.join("stack-parameters.json")
    }

    /// `%USERPROFILE%\.claude\CLAUDE.md`.
    pub(crate) fn claude_md(&self) -> PathBuf {
        self.home().join(".claude").join("CLAUDE.md")
    }

    /// `%USERPROFILE%\.ssh\id_ed25519.pub`.
    pub(crate) fn user_public_key(&self) -> PathBuf {
        self.home().join(".ssh").join("id_ed25519.pub")
    }

    /// `%USERPROFILE%`, made full.
    pub(crate) fn home(&self) -> &Path {
        self.agentspace.parent().unwrap_or(&self.agentspace)
    }
}

/// FA-16's failure for a file or folder that cannot be written, where the system gave no error.
pub(crate) fn cannot_write(path: &Path) -> Failure {
    Failure {
        message: format!("agentspace: Cannot write {}.", path.display()),
        caller: CallerFailure::CouldNotReach,
    }
}

/// FA-16's failure with the system's error number of `e`: `agentspace: Cannot write <path>: Windows
/// error 5.` The path is the step, so nothing but the number follows it (D252 A12).
pub(crate) fn cannot_write_for(path: &Path, e: &std::io::Error) -> Failure {
    let step = format!("agentspace: Cannot write {}", path.display());
    let code = agentspace_state::system_code(e);
    Failure {
        message: format!("{}.", agentspace_state::with_system_code(&step, code)),
        caller: CallerFailure::CouldNotReach,
    }
}

/// The localswim CLI's build output in the command's folder (operator.md, The operator's folder,
/// one per command): `<folder>\<file name>`, the platform's, `localswim-linux-arm64`,
/// `localswim-linux-amd64` or `localswim-windows-amd64.exe` (the seam's sync row; D94).
pub(crate) fn localswim_build(folder: &Path, target: &LocalswimTarget) -> PathBuf {
    folder.join(target.file_name)
}

/// Writes the carried template to `<folder>\agentspace.yaml`, the command's own folder
/// ([`crate::folder::CommandFolder`]), replacing whatever was there, and returns its path.
pub(crate) fn write_template(_places: &Places, folder: &Path) -> Result<PathBuf, Failure> {
    let path = folder.join("agentspace.yaml");
    std::fs::write(&path, TEMPLATE).map_err(|e| cannot_write_for(&path, &e))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Scratch, ctx_in};

    #[test]
    fn a_template_path_that_is_a_folder_fails_with_fa16() {
        let dir = Scratch::new("files-template");
        let places = Places::new(&ctx_in(dir.path()));
        let command = dir.path().join("command");
        let path = command.join("agentspace.yaml");
        std::fs::create_dir_all(&path).unwrap();
        // Access denied: Windows error 5, and EISDIR elsewhere.
        let code = if cfg!(windows) {
            "Windows error 5"
        } else {
            "error 21"
        };
        assert_eq!(
            write_template(&places, &command).unwrap_err().message,
            format!("agentspace: Cannot write {}: {code}.", path.display())
        );
        assert_eq!(
            cannot_write_for(&path, &std::io::Error::other("made up")).message,
            cannot_write(&path).message
        );
        std::fs::remove_dir(&path).unwrap();
        let written = write_template(&places, &command).unwrap();
        assert!(std::fs::read(written).unwrap() == TEMPLATE);
    }
}
