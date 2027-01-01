//! The operator's front: command line, help, usage errors and messages (docs/operator.md; D42)
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! # Public API
//!
//! - [`parse`] reads a command line into [`Parsed`]: help ([`HelpLevel`]), a [`Request`] to run,
//!   or the whole `agentspace: ` line of a usage error or an `-Alias` refusal.
//! - [`help`] gives the help text of a [`HelpLevel`], byte for byte as operator.md gives it.
//! - [`Command`] names the twenty commands, `retire` from v0.12-T06 (D104), `github-token` from
//!   v1.10 (D181 G4), `region` and `network` from v1.11 (D183 R4), `shared` from v1.19 (D244 B1), and `disk` (D206 E2),
//!   `desktop` (D206 V4) and `tailscale-client` (D208 S11), from v1.15, a line of `disk`'s having a [`DiskAction`],
//!   `aws-roles` (D215 U1) from v1.16 and `boot-disk` (D269 P3) from v1.26.
//!   [`Command::name`] is operator.md's spelling.
//! - [`Printer`] implements the pinned [`Say`] for a person's command and for caller mode, to any
//!   writer, and prints a [`Failure`] with [`Printer::failure`].
//! - [`context_from`] builds the pinned [`Context`] from an injectable variable lookup, or fails
//!   with the [`Failure`] for an unset or empty `USERPROFILE`, then `SystemRoot` ([`NO_HOME`],
//!   [`NO_SYSTEM_ROOT`]), so a [`Context`] never holds an empty `home` or `system_root`; the
//!   failure's caller line is [`COULD_NOT_REACH`]. [`diagnostic_from`] reads
//!   `AGENTSPACE_DIAGNOSTIC` the same way. [`process_env`] is the process's own environment as
//!   such a lookup.
//! - [`run`] is the program: it parses, checks the home and the system folder, prints and
//!   dispatches, and returns the exit code, 0 or 1. `github-token` and `tailscale-client` run there, not
//!   through [`dispatch`], since they read stdin; [`run_with_stdin`] gives them a test's input. So does
//!   `aws-roles`, which changes nothing unless stdin and stderr are both a console: under
//!   [`run_with_stdin`] there is none (D215 U1).
//! - [`dispatch`] is where a parsed command runs and gives an [`Outcome`] or a [`Failure`], over
//!   [`Parts`]: the pinned [`Aws`], [`Remote`]
//!   and [`Say`], a [`Clock`], a [`Report`] for `status`'s lines and a [`Reach`] for the token
//!   push, `ca`, a host's key, certificate and alias, `sync`, `deploy`, `bootstrap` and
//!   `provision`. The instance ID is the host registry's ([`HostCache`]). [`up`],
//!   [`down`], [`fn@status`] and [`grow`] are the commands themselves.
//! - [`Env`] is the program's environment as it started, copied once from a lookup; [`run`]
//!   builds the [`Context`], the [`CaEnv`] and every program's seam variables from it.
//! - From v0.12 a host is its project's on one platform (D91): [`Request::platform`] is
//!   `-Platform`, one of [`PLATFORMS`], `linux/arm64` without it, and [`Request::host_key`] the
//!   [`HostKey`] the line names. Every step that names a host's folder, alias, stack or record
//!   carries that key, never a bare project; [`Reach::seam`] gives a platform's
//!   [`HostPlatform`] rows, through `agentspace_platforms::for_platform` alone (D101).
//!
//! The library reads no environment variable but through the lookup [`run`] is given, once, and
//! never mutates the process environment (the "environment at start" rule is agentspace-run's,
//! which starts every program). It writes to stdout only the help text, and to stderr only through
//! [`Printer`] and the streams of the programs it starts.

#![forbid(unsafe_code)]

mod access;
mod aws_roles;
mod boot_disk;
mod cache;
mod cli;
mod commands;
mod desktop;
mod disk;
mod github_token;
mod guard;
mod help_text;
mod provision_gate;
mod reach;
mod regions;
mod retire;
mod say;
mod shared;
mod status;
mod tailscale_client;
#[cfg(test)]
mod testing;
mod unleased;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use agentspace_state::StdinConsole;

pub use access::Access;
pub use agentspace_box::{Clock, InstanceIdCache, SystemClock};
pub use agentspace_ca::CaEnv;
pub use agentspace_hosts::HostKey;
pub use agentspace_operator_api::{
    Aws, CallerFailure, CallerLine, Context, Failure, HostPlatform, Mode, Remote, Say,
};
pub use agentspace_sync::LoggedStart;
pub use cache::HostCache;
pub use cli::{
    BootDiskAction, Command, DEFAULT_GIB, DiskAction, HelpLevel, PLATFORMS, Parsed, Request, help,
    needs_host, parse,
};
pub use commands::{HostRef, Outcome, Parts, Reach, Report, dispatch, down, grow, status, up};
#[doc(hidden)]
pub use desktop::{Timing as DesktopTiming, desktop_with_timing};
pub use guard::{GuardRun, GuardSay, guard, guard_with};
pub use provision_gate::refuse_while_a_run_holds_the_lock;
pub use reach::{Env, SystemReach};
pub use say::{COULD_NOT_REACH, NOT_AVAILABLE, NOT_READY, Printer, caller_warning};

/// A source of environment variables: the process's own, or a test's.
pub type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// The process's own environment, as a lookup.
pub fn process_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn non_empty(lookup: EnvLookup, name: &str) -> Option<OsString> {
    lookup(name).filter(|v| !v.is_empty())
}

/// The message for an unset or empty `USERPROFILE`.
pub const NO_HOME: &str = "agentspace: USERPROFILE is not set, so there is no home folder.";
/// The message for an unset or empty `SystemRoot`.
pub const NO_SYSTEM_ROOT: &str =
    "agentspace: SystemRoot is not set, so Windows' programs cannot be found.";
/// The message when help cannot be written to stdout (a closed pipe or a full device). operator.md
/// gives no text for it; the architect rules on this one.
pub const HELP_NOT_WRITTEN: &str = "agentspace: Could not write the help to stdout.";

fn could_not_reach(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        caller: CallerFailure::CouldNotReach,
    }
}

/// Builds the pinned [`Context`] from `lookup`: `USERPROFILE`, `LOCALAPPDATA` (`None` when unset
/// or empty), `SystemRoot`, and whether `AGENTSPACE_NESTED` is set and not empty. The program
/// builds it once, as it starts, after the command line is checked.
///
/// Fails with [`NO_HOME`] when `USERPROFILE` is unset or empty, and then with [`NO_SYSTEM_ROOT`]
/// when `SystemRoot` is, in that order; in caller mode either is the [`COULD_NOT_REACH`] line.
pub fn context_from(lookup: EnvLookup) -> Result<Context, Failure> {
    let home = non_empty(lookup, "USERPROFILE").ok_or_else(|| could_not_reach(NO_HOME))?;
    let system_root =
        non_empty(lookup, "SystemRoot").ok_or_else(|| could_not_reach(NO_SYSTEM_ROOT))?;
    Ok(Context {
        home: PathBuf::from(home),
        local_app_data: non_empty(lookup, "LOCALAPPDATA").map(PathBuf::from),
        system_root: PathBuf::from(system_root),
        nested: non_empty(lookup, "AGENTSPACE_NESTED").is_some(),
    })
}

/// Whether `AGENTSPACE_DIAGNOSTIC` is set and not empty. The program reads it once, as it starts.
pub fn diagnostic_from(lookup: EnvLookup) -> bool {
    non_empty(lookup, "AGENTSPACE_DIAGNOSTIC").is_some()
}

/// The whole program for a person's command: reads `args` (the program's own name excluded),
/// writes help to `stdout` and every other message to `stderr`, and returns the exit code, which
/// is 0 or 1 and nothing else.
///
/// A usage error or an `-Alias` refusal writes nothing to `stdout` and starts nothing. A missing
/// `USERPROFILE` or `SystemRoot` fails every command after those checks and before `dispatch`. A
/// failure is one `agentspace: ` line.
pub fn run(
    args: &[String],
    lookup: EnvLookup,
    stdout: &mut dyn Write,
    stderr: Box<dyn Write + Send>,
) -> i32 {
    run_reading(args, lookup, stdout, stderr, None)
}

/// [`run`], with `stdin` in place of the process's own for `github-token` and `tailscale-client`, the
/// two commands that read it (operator.md, each one's section), so that a test gives them their input. The console's
/// echo is left alone, since `stdin` is not the console. For the same reason `aws-roles` has no
/// console here, whatever the process's own stdin is, and `stdin` is not read for its yes.
pub fn run_with_stdin(
    args: &[String],
    lookup: EnvLookup,
    stdout: &mut dyn Write,
    stderr: Box<dyn Write + Send>,
    stdin: &mut dyn std::io::BufRead,
) -> i32 {
    run_reading(args, lookup, stdout, stderr, Some(stdin))
}

/// [`run`] over `stdin`, or the process's own stdin when it is `None`.
fn run_reading(
    args: &[String],
    lookup: EnvLookup,
    stdout: &mut dyn Write,
    stderr: Box<dyn Write + Send>,
    stdin: Option<&mut dyn std::io::BufRead>,
) -> i32 {
    match parse(args) {
        Parsed::Help(level) => {
            let written = stdout
                .write_all(help(level).as_bytes())
                .and_then(|()| stdout.flush());
            match written {
                Ok(()) => 0,
                // A failure MUST print one `agentspace: ` line (operator.md, Exit codes), even
                // when what failed is help's own write.
                Err(_) => {
                    let say = Printer::new(Mode::Person, false, false, stderr);
                    say.failure(&Failure {
                        message: HELP_NOT_WRITTEN.to_string(),
                        caller: CallerFailure::Same,
                    });
                    1
                }
            }
        }
        Parsed::Failure(message) => {
            let say = Printer::new(Mode::Person, false, false, stderr);
            say.failure(&Failure {
                message,
                caller: CallerFailure::Same,
            });
            1
        }
        Parsed::Run(request)
            if matches!(
                request.command,
                Command::GithubToken | Command::TailscaleClient
            ) =>
        {
            let run = if request.command == Command::GithubToken {
                github_token::run
            } else {
                tailscale_client::run
            };
            let say = Printer::new(Mode::Person, false, false, stderr);
            // The home's check, as for every command; nothing else of the environment is read.
            let result = context_from(lookup).and_then(|context| {
                let now = agentspace_state::now();
                let mut own;
                let (stdin, console): (&mut dyn std::io::BufRead, Option<&dyn StdinConsole>) =
                    match stdin {
                        Some(given) => (given, None),
                        None => {
                            own = std::io::stdin().lock();
                            (&mut own, Some(&agentspace_state::SystemConsole))
                        }
                    };
                let mut input = github_token::Input {
                    stdin,
                    console,
                    warn: &|line| say.report(line),
                };
                let outcome = run(&request, &context.home, &mut input, stdout, now);
                outcome.map_err(|message| Failure {
                    message,
                    caller: CallerFailure::Same,
                })
            });
            match result {
                Ok(()) => 0,
                Err(failure) => {
                    say.failure(&failure);
                    1
                }
            }
        }
        Parsed::Run(request) if request.command == Command::AwsRoles => {
            let say = Printer::new(Mode::Person, request.quiet, false, stderr);
            let result = context_from(lookup).and_then(|context| {
                let env = Env::snapshot(lookup);
                let runner = agentspace_run::Runner::with_lookup(context.clone(), env.lookup());
                let world = aws_roles::World {
                    home: &context.home,
                    lookup: &env.lookup(),
                    aws: &runner,
                    say: &say,
                    report: &say,
                    now: &agentspace_state::now,
                };
                // The process's own console or none: nothing a caller gives stands in for it.
                if stdin.is_some() {
                    aws_roles::run(&request, &world, &mut aws_roles::NoConsole)
                } else {
                    aws_roles::run(&request, &world, &mut aws_roles::SystemConsole)
                }
            });
            match result {
                Ok(()) => 0,
                Err(failure) => {
                    say.failure(&failure);
                    1
                }
            }
        }
        Parsed::Run(request) => {
            let say = Printer::new(Mode::Person, request.quiet, false, stderr);
            let result = context_from(lookup).and_then(|context| {
                // The environment is read once, here; nothing below reads it again.
                let env = Env::snapshot(lookup);
                let ca_env = env.ca_env();
                // A person's command: what `ec2 wait instance-stopped` writes to stderr passes
                // through (operator.md, Starting a host and waiting for it, step 1).
                let runner = agentspace_run::Runner::with_lookup(context.clone(), env.lookup())
                    .passing_ignored_stderr();
                let reach = SystemReach::new(env);
                let clock = SystemClock::new();
                dispatch(
                    &request,
                    &Parts {
                        ctx: &context,
                        ca_env: &ca_env,
                        say: &say,
                        report: &say,
                        aws: &runner,
                        remote: &runner,
                        clock: &clock,
                        reach: &reach,
                    },
                )
            });
            match result {
                Ok(outcome) => outcome.exit_code(),
                Err(failure) => {
                    say.failure(&failure);
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |name: &str| map.get(name).cloned()
    }

    fn go(line: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let err = Capture::default();
        let lookup = env(&[
            ("USERPROFILE", "C:\\Users\\someone"),
            ("SystemRoot", "C:\\Windows"),
        ]);
        let code = run(&args, &lookup, &mut out, Box::new(err.clone()));
        let err_text = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
        (code, String::from_utf8(out).unwrap(), err_text)
    }

    /// Runs `line` in process in a throwaway home, with the AWS CLI, ssh and scp named as files
    /// that do not exist, so that nothing real can be reached.
    fn go_isolated(line: &[&str], name: &str) -> (i32, String, String, String) {
        let home = crate::testing::TempHome::new(name);
        let userprofile = home.path().join("home");
        // swimcoach's registry, so `-Host swimcoach` names a host (D128).
        std::fs::create_dir_all(userprofile.join(".agentspace")).unwrap();
        std::fs::write(
            userprofile.join(".agentspace").join("hosts.json"),
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}"#,
        )
        .unwrap();
        let missing = home.path().join("no-such-program");
        let root = home.path().join("root");
        let lookup = env(&[
            ("USERPROFILE", userprofile.to_str().unwrap()),
            ("SystemRoot", root.to_str().unwrap()),
            ("AGENTSPACE_AWS_CMD", missing.to_str().unwrap()),
            ("AGENTSPACE_SSH_CMD", missing.to_str().unwrap()),
            ("AGENTSPACE_SCP_CMD", missing.to_str().unwrap()),
        ]);
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let err = Capture::default();
        let code = run(&args, &lookup, &mut out, Box::new(err.clone()));
        let err_text = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
        (
            code,
            String::from_utf8(out).unwrap(),
            err_text,
            missing.display().to_string(),
        )
    }

    #[test]
    fn an_aws_command_whose_seam_program_cannot_be_run_fails_and_never_falls_back() {
        for command in ["up", "down", "status", "grow"] {
            let (code, out, err, missing) =
                go_isolated(&[command, "-Host", "swimcoach"], "seam-aws");
            assert_eq!((code, out.as_str()), (1, ""), "{command}");
            assert_eq!(
                err,
                format!("agentspace: AGENTSPACE_AWS_CMD names {missing}, which cannot be run.\n"),
                "{command}"
            );
        }
    }

    #[test]
    fn a_failure_prints_even_with_quiet_and_up_writes_nothing_to_stdout() {
        let (code, out, err, _) =
            go_isolated(&["up", "-Host", "swimcoach", "-Quiet"], "seam-quiet");
        assert_eq!(code, 1);
        assert_eq!(out, "");
        assert_eq!(err.lines().count(), 1);
        assert!(err.starts_with("agentspace: AGENTSPACE_AWS_CMD names"));
    }

    #[test]
    fn help_goes_to_stdout_with_exit_0_and_nothing_on_stderr() {
        let (code, out, err) = go(&["grow", "-h"]);
        assert_eq!(code, 0);
        assert_eq!(out, help(HelpLevel::Command(Command::Grow)));
        assert_eq!(err, "");
    }

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn help_that_cannot_be_written_fails_with_one_agentspace_line() {
        let args = vec!["up".to_string(), "-h".to_string()];
        let err = Capture::default();
        let lookup = env(&[]);
        let code = run(&args, &lookup, &mut Broken, Box::new(err.clone()));
        assert_eq!(code, 1);
        assert_eq!(
            String::from_utf8(err.0.lock().unwrap().clone()).unwrap(),
            format!("{HELP_NOT_WRITTEN}\n")
        );
    }

    #[test]
    fn a_usage_error_writes_one_line_to_stderr_and_nothing_to_stdout() {
        let (code, out, err) = go(&["up", "-Alias", "a b"]);
        assert_eq!(code, 1);
        assert_eq!(out, "");
        assert_eq!(err.lines().count(), 1);
        assert!(err.starts_with("agentspace: -Alias MUST be"));
    }

    #[test]
    fn the_context_is_built_from_the_lookup() {
        let lookup = env(&[
            ("USERPROFILE", "C:\\Users\\someone"),
            ("LOCALAPPDATA", "C:\\Users\\someone\\AppData\\Local"),
            ("SystemRoot", "C:\\Windows"),
            ("AGENTSPACE_NESTED", "1"),
        ]);
        let ctx = context_from(&lookup).unwrap();
        assert_eq!(ctx.home, PathBuf::from("C:\\Users\\someone"));
        assert_eq!(
            ctx.local_app_data,
            Some(PathBuf::from("C:\\Users\\someone\\AppData\\Local"))
        );
        assert_eq!(ctx.system_root, PathBuf::from("C:\\Windows"));
        assert!(ctx.nested);
    }

    #[test]
    fn an_empty_or_unset_variable_is_none_or_false() {
        let lookup = env(&[
            ("USERPROFILE", "C:\\Users\\someone"),
            ("SystemRoot", "C:\\Windows"),
            ("LOCALAPPDATA", ""),
            ("AGENTSPACE_NESTED", ""),
        ]);
        let ctx = context_from(&lookup).unwrap();
        assert_eq!(ctx.local_app_data, None);
        assert!(!ctx.nested);
        assert!(!diagnostic_from(&lookup));
        assert!(!diagnostic_from(&env(&[("AGENTSPACE_DIAGNOSTIC", "")])));
        assert!(diagnostic_from(&env(&[("AGENTSPACE_DIAGNOSTIC", "1")])));
    }

    fn go_with(line: &[&str], pairs: &[(&str, &str)]) -> (i32, String, String) {
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let err = Capture::default();
        let lookup = env(pairs);
        let code = run(&args, &lookup, &mut out, Box::new(err.clone()));
        let err_text = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
        (code, String::from_utf8(out).unwrap(), err_text)
    }

    #[test]
    fn every_command_fails_without_a_home_or_a_system_folder() {
        let no_home = "agentspace: USERPROFILE is not set, so there is no home folder.\n";
        let no_root = "agentspace: SystemRoot is not set, so Windows' programs cannot be found.\n";
        for c in Command::ALL {
            // `provision` needs `-Host`, which a usage error would otherwise report first.
            // `retire` needs `-Host` and `-Confirm` with the host's name (checks 4 and 7, and its
            // own confirmation check), which come before the home too.
            let line: Vec<&str> = if c == Command::Provision {
                vec![c.name(), "-Host", "agentspace"]
            } else if c == Command::Retire {
                vec![c.name(), "-Host", "agentspace", "-Confirm", "agentspace"]
            } else if matches!(c, Command::Ca | Command::Guard) {
                vec![c.name()]
            } else if c == Command::GithubToken {
                // It takes `-Project` alone, and with `-Remove` reads no stdin (D181 G4).
                vec![c.name(), "-Project", "agentspace", "-Remove"]
            } else if c == Command::TailscaleClient {
                // It takes no host, and with `-Remove` reads no stdin (D208 S11).
                vec![c.name(), "-Remove"]
            } else if c == Command::AwsRoles {
                // It takes no host (D215 U1).
                vec![c.name(), "-Check"]
            } else if c == Command::Region {
                // It takes no host, and `-Set` alone (D183 R4).
                vec![c.name()]
            } else if c == Command::Network {
                // It takes no host, and needs `-Region` (D183 R4).
                vec![c.name(), "-Region", "us-east-1"]
            } else if c == Command::Shared {
                // It takes no host, and needs `-Region` (D244 B1).
                vec![c.name(), "-Region", "us-east-1"]
            } else if c == Command::BootDisk {
                vec![c.name(), "-Host", "agentspace", "-PutAway"]
            } else if c == Command::Disk {
                // It needs `-Host` and `-Platform windows/amd64` (D206 E2).
                vec![
                    c.name(),
                    "-Host",
                    "agentspace",
                    "-Platform",
                    "windows/amd64",
                ]
            } else {
                // Every other command needs `-Host` too (D128).
                vec![c.name(), "-Host", "agentspace"]
            };
            // USERPROFILE unset or empty, SystemRoot present or not: the home is checked first.
            for pairs in [
                vec![("SystemRoot", "C:\\Windows")],
                vec![("USERPROFILE", ""), ("SystemRoot", "C:\\Windows")],
                vec![],
                vec![("USERPROFILE", ""), ("SystemRoot", "")],
            ] {
                let (code, out, err) = go_with(&line, &pairs);
                assert_eq!(
                    (code, out.as_str(), err.as_str()),
                    (1, "", no_home),
                    "{c:?}"
                );
            }
            // SystemRoot unset or empty.
            for pairs in [
                vec![("USERPROFILE", "C:\\Users\\someone")],
                vec![("USERPROFILE", "C:\\Users\\someone"), ("SystemRoot", "")],
            ] {
                let (code, out, err) = go_with(&line, &pairs);
                assert_eq!(
                    (code, out.as_str(), err.as_str()),
                    (1, "", no_root),
                    "{c:?}"
                );
            }
        }
    }

    #[test]
    fn the_home_check_comes_after_help_usage_errors_and_alias_checks() {
        let none: &[(&str, &str)] = &[];
        let (code, out, err) = go_with(&["up", "-h"], none);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (0, help(HelpLevel::Command(Command::Up)), "")
        );
        let (code, _, err) = go_with(&["status", "-GiB", "abc"], none);
        assert_eq!(
            (code, err.as_str()),
            (1, "agentspace: -GiB MUST be a whole number, not 'abc'.\n")
        );
        let (code, _, err) = go_with(&["status", "-Alias", "x"], none);
        assert_eq!(
            (code, err.as_str()),
            (1, "agentspace: -Alias applies to up alone.\n")
        );
        let (code, _, err) = go_with(&["up", "-Alias", "bad!"], none);
        assert!(err.starts_with("agentspace: -Alias MUST be"), "{err}");
        assert_eq!(code, 1);
    }

    #[test]
    fn a_missing_home_or_system_folder_is_the_could_not_reach_line_in_caller_mode() {
        for (variable, message) in [("USERPROFILE", NO_HOME), ("SystemRoot", NO_SYSTEM_ROOT)] {
            let pairs: Vec<(&str, &str)> = [
                ("USERPROFILE", "C:\\Users\\someone"),
                ("SystemRoot", "C:\\Windows"),
            ]
            .into_iter()
            .filter(|(k, _)| *k != variable)
            .collect();
            let lookup = env(&pairs);
            let failure = context_from(&lookup).unwrap_err();
            assert_eq!(failure.message, message);
            assert_eq!(failure.caller, CallerFailure::CouldNotReach);
            let cap = Capture::default();
            let say = Printer::new(Mode::Caller, false, false, Box::new(cap.clone()));
            say.failure(&failure);
            assert_eq!(
                String::from_utf8(cap.0.lock().unwrap().clone()).unwrap(),
                format!("{COULD_NOT_REACH}\n")
            );
        }
    }
}
