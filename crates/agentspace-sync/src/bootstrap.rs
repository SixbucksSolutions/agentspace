//! `bootstrap` by hand (docs/operator.md, bootstrap; D46, D49; #0652).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It is [`crate::setup`] with the platform's bootstrap steps**, over the one connection that brings the
//!   archive. It sends no localswim CLI and pushes no token.
//! - **Its order before that is its own**: the platform's rows, the start and wait, the CA's check, then the
//!   host's key, certificate and alias.
//! - **A start that fails MUST answer with the line the finder gave** (#0227): `agentspace:
//!   AGENTSPACE_SSH_CMD names <value>, which cannot be run.` for an ssh the seam variable names,
//!   since a file the system cannot start is one that names nothing runnable (operator.md, The test
//!   seam), and `agentspace: Could not run <path>.` for the default (Programs it starts).

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, Context, Failure, Say};

use crate::Seams;
use crate::files::Places;
use crate::setup::{self, Builds, What};
use crate::syncing::{Access, do_to, plan_keyed, start_step};

/// `bootstrap` for the host `key` (operator.md, bootstrap; bootstrap on a Windows host).
pub fn run_key(
    ctx: &Context,
    access: &Access<'_>,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<(), Failure> {
    // Check the host and platform before any program starts.
    let plan = plan_keyed(&Places::new(ctx), key)?;
    let platform = plan.platform()?;
    // The platform's rows are read before anything runs.
    platform.sync_plan()?;
    setup::row(platform)?;
    let plan = crate::syncing::returned_plan(ctx, aws, key)?;
    let id = start_step(ctx, &plan, platform, aws, say, seams.clock)?;
    access(&plan.key, platform)?;
    let builds = Builds::default();
    do_to(
        What::Bootstrap,
        ctx,
        access,
        &plan,
        platform,
        &id,
        say,
        aws,
        seams,
        &builds,
    )?;
    say.progress(&format!("Bootstrapped: {id}"), None);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::delivery::{self, Connection, Started};
    use crate::tests::{Scratch, ctx_in};
    use agentspace_operator_api::CallerFailure;
    use agentspace_run::Program;
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    use std::sync::Arc;

    const SSH_VAR: &str = "AGENTSPACE_SSH_CMD";

    /// A connection as the command starts it, with the ssh found by `agentspace-run`'s finder over a lookup in
    /// which `AGENTSPACE_SSH_CMD` is `seam` (unset for `None`) and nothing else is set, in place of the real
    /// environment.
    fn bootstrap_ssh(ctx: &Context, seam: Option<&OsStr>) -> Result<(), Failure> {
        let seam = seam.map(OsStr::to_os_string);
        let lookup = move |name: &str| if name == SSH_VAR { seam.clone() } else { None };
        connection(unstartable(agentspace_run::ssh_found_with(ctx, &lookup)?))
    }

    /// The start of a connection by `ssh`, which no test here lets succeed.
    fn connection(ssh: Program) -> Result<(), Failure> {
        let on = Connection {
            ssh: &ssh,
            scp: &ssh,
            alias: "agentspace-host.demo",
            folder: Path::new(""),
        };
        let started = delivery::start(&on, None, "true", Arc::default(), Stdio::null(), None)?;
        assert!(!matches!(started, Started::Ssh(_)), "An ssh was started");
        Ok(())
    }

    /// `found` as it is on Windows, where a failed start makes no child. Elsewhere the system makes the child
    /// before it finds that the file cannot be started, and no test here MAY make one (D162 R2, #0595), so the
    /// path becomes one with a NUL in it, which `Command` refuses first. The start fails either way, and the
    /// line it gives was made by the finder.
    fn unstartable(mut found: Program) -> Program {
        if cfg!(not(windows)) {
            found.path.push("\0");
        }
        found
    }

    /// The seam's line (operator.md, The test seam), for a value given as `value`.
    fn seam_line(value: &Path) -> String {
        format!(
            "agentspace: {SSH_VAR} names {}, which cannot be run.",
            value.display()
        )
    }

    /// A file named `ssh.exe` in `dir` that holds no PE image, which Windows takes for a 16-bit
    /// program and cannot start. The process's error mode is made quiet first (#0225), so that its
    /// start fails at once under any runner and never waits at a modal dialog.
    fn not_a_program(dir: &Path) -> PathBuf {
        agentspace_launch::quiet_hard_errors();
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("ssh.exe");
        std::fs::write(&path, b"not a program").unwrap();
        path
    }

    /// The default ssh's path under the context's `SystemRoot` (operator.md, Programs it starts).
    fn default_ssh(ctx: &Context) -> PathBuf {
        ctx.system_root
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe")
    }

    /// #0227: a seam value that names a file that does not exist answers with the seam's line.
    #[test]
    fn a_seam_naming_a_missing_file_fails_with_the_seams_line() {
        let dir = Scratch::new("bootstrap-seam-missing");
        let missing = dir.path().join("nowhere").join("ssh.exe");
        let failure = bootstrap_ssh(&ctx_in(dir.path()), Some(missing.as_os_str())).unwrap_err();
        assert_eq!(failure.message, seam_line(&missing));
        assert!(matches!(failure.caller, CallerFailure::CouldNotReach));
    }

    /// #0227: a seam value that names a folder answers with the seam's line.
    #[test]
    fn a_seam_naming_a_folder_fails_with_the_seams_line() {
        let dir = Scratch::new("bootstrap-seam-folder");
        let folder = dir.path().join("ssh.exe");
        std::fs::create_dir_all(&folder).unwrap();
        let failure = bootstrap_ssh(&ctx_in(dir.path()), Some(folder.as_os_str())).unwrap_err();
        assert_eq!(failure.message, seam_line(&folder));
        assert!(matches!(failure.caller, CallerFailure::CouldNotReach));
    }

    /// #0227: a seam value that names a file the system cannot start (a file named `ssh.exe` that
    /// holds no program) names nothing runnable, and answers with the seam's line, never the
    /// default's "Could not run" (operator.md, The test seam).
    #[test]
    fn a_seam_naming_a_file_that_is_not_a_program_fails_with_the_seams_line() {
        let dir = Scratch::new("bootstrap-seam-not-a-program");
        let ctx = ctx_in(dir.path());
        let file = not_a_program(&dir.path().join("bin"));
        let failure = bootstrap_ssh(&ctx, Some(file.as_os_str())).unwrap_err();
        assert_eq!(failure.message, seam_line(&file));
        assert!(matches!(failure.caller, CallerFailure::CouldNotReach));
    }

    /// The default ssh, which exists but cannot be started, keeps the default's line (operator.md,
    /// Programs it starts, "When a default program cannot be run").
    #[test]
    fn a_default_ssh_that_is_not_a_program_fails_with_could_not_run() {
        let dir = Scratch::new("bootstrap-default-not-a-program");
        let ctx = ctx_in(dir.path());
        let path = default_ssh(&ctx);
        assert_eq!(not_a_program(path.parent().unwrap()), path);
        let failure = bootstrap_ssh(&ctx, None).unwrap_err();
        assert_eq!(
            failure.message,
            format!("agentspace: Could not run {}.", path.display())
        );
        assert!(matches!(failure.caller, CallerFailure::CouldNotReach));
    }

    /// The default ssh, found and then gone before its start, keeps the default's line too.
    #[test]
    fn a_default_ssh_gone_before_its_start_fails_with_could_not_run() {
        let dir = Scratch::new("bootstrap-default-gone");
        let ctx = ctx_in(dir.path());
        let path = default_ssh(&ctx);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"").unwrap();
        let found = agentspace_run::ssh_found_with(&ctx, &|_| None).unwrap();
        std::fs::remove_file(&path).unwrap();
        let failure = connection(unstartable(found)).unwrap_err();
        assert_eq!(
            failure.message,
            format!("agentspace: Could not run {}.", path.display())
        );
    }

    /// The lines of `source`'s code, before its test module, that start a program other than
    /// through [`agentspace_run::start_guarded`]: a `Command`'s own `spawn`, `output` or `status`.
    /// Pure, so that planted sources can show that it finds one.
    pub(crate) fn unguarded_starts(source: &str) -> Vec<&str> {
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        let starts = [
            ".spawn()",
            ".output()",
            ".status()",
            "Command::spawn(",
            "Command::output(",
            "Command::status(",
        ];
        code.lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| starts.iter().any(|start| line.contains(start)))
            .collect()
    }

    /// The one start of a connection is `delivery.rs`'s, through `agentspace-run`'s guarded start (#0225).
    #[test]
    fn nothing_here_starts_a_program_itself() {
        let source = include_str!("bootstrap.rs");
        assert_eq!(unguarded_starts(source), Vec::<&str>::new());
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert!(!code.contains("Command::new("));
    }

    #[test]
    fn the_start_check_finds_planted_unguarded_starts() {
        // Main's `run_ssh` (8037465), which started its ssh itself.
        let main = "fn run_ssh() {\n    let mut child = command\n        .spawn()\n        .map_err(|_| x)?;\n}\n#[cfg(test)]\nmod tests {}\n";
        assert_eq!(unguarded_starts(main), vec!["        .spawn()"]);
        for planted in [
            "let child = command.spawn()?;\n",
            "let out = command.output()?;\n",
            "let status = command.status()?;\n",
            "let child = Command::spawn(&mut command)?;\n",
        ] {
            assert_eq!(unguarded_starts(planted).len(), 1, "{planted:?}");
        }
        // A thread's spawn, a comment, and a start in the test module are not the code's starts.
        let fine = "std::thread::spawn(move || {});\n// command.spawn()\n#[cfg(test)]\nmod tests { fn t() { c.spawn(); } }\n";
        assert_eq!(unguarded_starts(fine), Vec::<&str>::new());
    }
}
