//! The stop a release asks when it leaves no live lease (docs/driver.md, "The last release's stop";
//! docs/decisions.md, D153 F3 and D158 U1 to U3 and U6).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The stop MUST be asked only after a release step that succeeded** (D158 U3): a failed one
//!   asks nothing. A retry of a lease already `released` succeeds, and asks again when no live
//!   lease remains, which `down -Unleased` makes harmless.
//! - **It MUST be asked only when no live lease (`pending` or `ready`) of this host
//!   remains** (D259 H5), read from the lease state file, without a lock, since the CLI
//!   holds the lease state lock around the release (as `place` reads it, driver.md, "On a `ready`
//!   host"). A lease state file that cannot be read asks nothing: the driver MUST NOT act on a
//!   guess.
//! - **It MUST be asked only when the host registry holds the host's record in state `ready` or, from
//!   v1.20, `failed`** (D158 U1, D252 A9), read without `hosts.lock`, as the alias's ProxyCommand reads
//!   it. The read is a hint; `down -Unleased` is the guard. A `failed` one is of a host whose first run
//!   failed, which can run all the same: that run's end left it to the lease that is released now. A
//!   project with no record asks nothing, nor does a `creating` one, whose run looks for itself as it
//!   ends, and a registry that cannot be read.
//! - **The stop is the provisioning run's operator, started detached and never waited for** (D158
//!   U2), with the run's four variables and bounded start (`host::start_run`): `down -Host
//!   <target> [-Platform <os/arch>] -Unleased -Quiet`, with the same target and platform as
//!   `provision` (D260 P2).
//! - **A stop that cannot be asked, or whose start fails, fails nothing**: the release's answer
//!   does not change (D153 F3). One line is added to `release.log` only when the start was begun
//!   (D158 U6, D259 H10): `<time> lease=<id> stop asked project=<project> platform=<os/arch>`
//!   followed by ` host=<host name>` only for a nondefault host. How the stop
//!   ended is the stop's own line, `<time> host=<host name> <text>`, which `down -Unleased` adds
//!   through [`crate::append_host_line`] (D175 K14); the release never waits for it.

use std::time::Duration;

use agentspace_alias::alias_name;
use agentspace_driver_api::{Context, Failure, LeaseRef};
use agentspace_hosts::{self as hosts, HostKey, HostState};
use agentspace_state::{is_live, now};

use crate::host::{SharedDetach, operator_command, start_run};
use crate::walk::append_release_line;

/// How long the release waits for the stop's start to return, at most: shorter than `place`'s, since
/// the release holds the lease state lock, which another command waits for 30 seconds.
const STOP_START_BOUND: Duration = Duration::from_secs(10);

/// The stop uses the same host arguments as provision (D158 U2, D260 P2).
pub(crate) fn stop_args(key: &HostKey) -> Vec<String> {
    let mut args = crate::host::host_args("down", key);
    args.extend(["-Unleased".to_string(), "-Quiet".to_string()]);
    args
}

/// Whether a live lease of this host is left in the lease state file as
/// of `now`, or `None` when the file cannot be read, which asks nothing.
fn live_lease_remains(ctx: &Context, key: &HostKey, at: i64) -> Option<bool> {
    let file = agentspace_state::read(&ctx.state_dir).ok()?;
    Some(
        file.leases
            .iter()
            .any(|l| hosts::lease_on_host(l, key) && is_live(l, at)),
    )
}

/// Adds to `release.log` why a release could not delete the lease's files, `<time> lease=<id> release failed
/// reason=<message>`, with the alias written `<alias>`, since the log never holds it (docs/state.md, "The
/// release log"). The walks' line says nothing of the files, so without this one the reason is on the
/// caller's stderr alone. A failure that leaves no file, such as another lease's alias file, adds none. It
/// never changes the failure.
pub(crate) fn log_failed(ctx: &Context, lease: &LeaseRef, failure: &Failure) {
    if failure.leftovers.is_empty() {
        return;
    }
    let why: String = failure
        .message
        .replace(&alias_name(lease.project, lease.id), "<alias>")
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    append_release_line(
        &ctx.state_dir,
        &format!("lease={}", lease.id),
        &format!("release failed reason={why}"),
    );
}

/// Asks the stop of D153 F3 after a release step that succeeded, when D158 U1 says to, and returns
/// whether it was begun. Never fails the release.
pub(crate) fn ask_after_release(ctx: &Context, lease: &LeaseRef, detach: &SharedDetach) -> bool {
    let key = HostKey::from_parts(lease.project, lease.platform, lease.host);
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) != Some(false) {
        return false;
    }
    // The registry, read without its lock; a `creating` record's run stops its host itself, and with no
    // record there is nothing to stop (U1; D252 A9).
    let state = hosts::read(&ctx.home)
        .ok()
        .and_then(|registry| hosts::host_for_keyed(&registry, &key).map(|h| h.state));
    if !matches!(state, Some(HostState::Ready | HostState::Failed)) {
        return false;
    }
    // A program that cannot be found asks nothing.
    let Ok(run) = operator_command(ctx, stop_args(&key)) else {
        return false;
    };
    if !start_run(ctx, &key, run, detach, STOP_START_BOUND).begun() {
        return false;
    }
    let host = if key.is_default() {
        String::new()
    } else {
        format!(" host={}", key.host_name())
    };
    append_release_line(
        &ctx.state_dir,
        &format!("lease={}", lease.id),
        &format!(
            "stop asked project={} platform={}{host}",
            key.project, key.platform
        ),
    );
    true
}

#[cfg(test)]
mod tests {
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use agentspace_detach::Detach;
    use agentspace_driver_api::Driver;
    use agentspace_hosts::{Host, Hosts};
    use agentspace_state::{Record, Ssh, StateFile, format_time};

    use super::*;
    use crate::Ec2Driver;
    use crate::look::checked_text;

    const ID: &str = "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    const OTHER: &str = "4f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    const ARM: &str = "linux/arm64";
    const AMD: &str = "linux/amd64";
    const WIN: &str = "windows/amd64";

    /// One start a fake detach was asked for. The environment is kept by name alone.
    #[derive(Clone)]
    struct Started {
        program: PathBuf,
        args: Vec<String>,
        cwd: PathBuf,
        env_names: Vec<String>,
        state_dir: Option<OsString>,
    }

    #[derive(Default)]
    struct Fake {
        starts: Mutex<Vec<Started>>,
        refuse: bool,
    }

    impl Detach for Fake {
        fn start(
            &self,
            program: &Path,
            args: &[&str],
            cwd: &Path,
            env: &[(&str, &OsStr)],
        ) -> Result<(), String> {
            self.starts.lock().unwrap().push(Started {
                program: program.to_path_buf(),
                args: args.iter().map(|a| a.to_string()).collect(),
                cwd: cwd.to_path_buf(),
                env_names: env.iter().map(|(n, _)| n.to_string()).collect(),
                state_dir: env
                    .iter()
                    .find(|(n, _)| *n == "AGENTSPACE_STATE_DIR")
                    .map(|(_, v)| v.to_os_string()),
            });
            if self.refuse {
                Err("Refused.".to_string())
            } else {
                Ok(())
            }
        }
    }

    struct World {
        _root: tempfile::TempDir,
        ctx: Context,
        fake: Arc<Fake>,
        driver: Ec2Driver,
    }

    fn world_with(fake: Fake, with_program: bool) -> World {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let state = root.path().join("state");
        let bin = root.path().join("bin");
        let scope = root.path().join("scope");
        for d in [&home, &state, &bin, &scope] {
            fs::create_dir_all(d).unwrap();
        }
        let operator = bin.join("agentspace-operator.exe");
        fs::write(&operator, b"").unwrap();
        let ctx = Context {
            home: home.clone(),
            ssh_dir: home.join(".ssh"),
            proxy_override: None,
            system_root: None,
            own_exe: bin.join("agentspace.exe"),
            state_dir: state,
            operator_program: with_program.then_some(operator),
            state_dir_env: None,
            ssh_dir_env: None,
        };
        let fake = Arc::new(fake);
        let detach: Arc<dyn Detach + Send + Sync> = fake.clone();
        let driver = Ec2Driver::with_detach(detach).with_walk_under(scope);
        World {
            _root: root,
            ctx,
            fake,
            driver,
        }
    }

    fn world() -> World {
        world_with(Fake::default(), true)
    }

    fn at(delta: i64) -> String {
        format_time(now() + delta)
    }

    /// A stored lease `id` of `project` on `platform`: `ready` and live, `ready` and expired,
    /// `pending`, or `released`.
    fn record(id: &str, project: &str, platform: &str, state: &str, expired: bool) -> Record {
        let ready = state == "ready";
        Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            touched_at: None,
            disks_end: false,
            retain: Vec::new(),
            silent: false,
            continues: None,
            id: id.to_string(),
            project: project.to_string(),
            state: state.to_string(),
            platform: platform.to_string(),
            host: None,
            profile: "agent-linux".to_string(),
            size: "m".to_string(),
            ttl_seconds: 3600,
            created_at: at(-3000),
            expires_at: ready.then(|| at(if expired { -60 } else { 600 })),
            released_at: (state == "released").then(|| at(-5)),
            ssh: ready.then(|| Ssh {
                host_alias: format!("agentspace-{project}-{}", &id[..8]),
                user: "ubuntu".to_string(),
            }),
            reasons: None,
            driver: Some("ec2".to_string()),
        }
    }

    impl World {
        fn leases(&self, records: Vec<Record>) {
            let bytes = agentspace_state::serialize(&StateFile { leases: records }).unwrap();
            fs::write(self.ctx.state_dir.join("leases.json"), bytes).unwrap();
        }

        fn host(&self, platform: &str, state: HostState) {
            let key = HostKey::new("swim", platform);
            let mut host = Host::new(&key, state);
            host.instance_type = Some("m9g.xlarge".to_string());
            let held = hosts::lock(&self.ctx.home).unwrap();
            hosts::write(&self.ctx.home, &Hosts { hosts: vec![host] }, &held).unwrap();
        }

        /// The release of lease `ID` of `swim` on `platform`, as the CLI makes it: the record
        /// stored `released` first, with `others` beside it.
        fn release(&self, platform: &str, others: Vec<Record>) -> Result<(), Failure> {
            let mut records = vec![record(ID, "swim", platform, "released", false)];
            records.extend(others);
            self.leases(records);
            self.driver.release(
                &self.ctx,
                &LeaseRef {
                    id: ID,
                    project: "swim",
                    platform,
                    host: None,
                },
            )
        }

        fn starts(&self) -> Vec<Started> {
            self.fake.starts.lock().unwrap().clone()
        }

        fn log(&self) -> String {
            fs::read_to_string(self.ctx.state_dir.join("release.log")).unwrap_or_default()
        }

        /// The log's lines, each without its time and lease ID, and the release's own without its
        /// look, which is checked: a stop's line MUST have none.
        fn log_texts(&self) -> Vec<String> {
            let prefix = format!(" lease={ID} ");
            self.log()
                .lines()
                .map(|l| {
                    checked_text(
                        &l[l.find(&prefix).expect("A line names the lease") + prefix.len()..],
                    )
                })
                .collect()
        }
    }

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn self_release_still_asks_for_a_stop_only_when_allowed_and_last() {
        for (allow_stop, sibling, expected) in
            [(true, false, 1), (true, true, 0), (false, false, 0)]
        {
            let w = world();
            w.host(ARM, HostState::Ready);
            let mut leases = vec![record(ID, "swim", ARM, "released", false)];
            if sibling {
                leases.push(record(OTHER, "swim", ARM, "ready", false));
            }
            w.leases(leases);
            let lease = LeaseRef {
                id: ID,
                project: "swim",
                platform: ARM,
                host: None,
            };
            w.driver.release_self(&w.ctx, &lease, allow_stop).unwrap();
            let starts = w.starts();
            assert_eq!(starts.len(), expected);
            if let Some(stop) = starts.first() {
                assert_eq!(
                    stop.args,
                    args(&["down", "-Host", "swim", "-Unleased", "-Quiet"])
                );
            }
            assert_eq!(w.log().matches("stop asked ").count(), expected);
        }
    }

    #[test]
    fn the_last_release_starts_one_stop_with_exact_arguments_on_linux_arm64() {
        let w = world();
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        let starts = w.starts();
        assert_eq!(starts.len(), 1, "One stop");
        assert_eq!(
            starts[0].program,
            w.ctx.operator_program.clone().unwrap(),
            "The provisioning run's operator"
        );
        assert_eq!(
            starts[0].args,
            args(&["down", "-Host", "swim", "-Unleased", "-Quiet"]),
            "No -Platform on linux/arm64"
        );
        assert_eq!(starts[0].cwd, w.ctx.home);
        let mut names = starts[0].env_names.clone();
        names.sort();
        assert_eq!(
            names,
            [
                "AGENTSPACE_PROXY_COMMAND",
                "AGENTSPACE_SSH_DIR",
                "AGENTSPACE_STATE_DIR",
                "USERPROFILE"
            ],
            "The provisioning run's four variables"
        );
    }

    #[test]
    fn a_stop_names_the_platform_off_linux_arm64_and_before_unleased() {
        for platform in [AMD, WIN] {
            let w = world();
            w.host(platform, HostState::Ready);
            w.release(platform, vec![]).unwrap();
            let starts = w.starts();
            assert_eq!(starts.len(), 1, "{platform}");
            assert_eq!(
                starts[0].args,
                args(&[
                    "down",
                    "-Host",
                    "swim",
                    "-Platform",
                    platform,
                    "-Unleased",
                    "-Quiet"
                ]),
                "{platform}"
            );
        }
    }

    #[test]
    fn the_stop_is_logged_once_after_the_release_line_in_walks_form() {
        let w = world();
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        assert_eq!(
            w.log_texts(),
            vec![
                "Ended 0 of the lease's connections.".to_string(),
                "stop asked project=swim platform=linux/arm64".to_string(),
            ]
        );
        // The line starts with a time, as the release's own does.
        let line = w.log().lines().nth(1).unwrap().to_string();
        assert!(line.starts_with("20"), "A UTC time first");
        assert!(line.contains(&format!(" lease={ID} stop asked ")));
    }

    #[test]
    fn a_release_with_another_live_lease_of_the_project_on_the_platform_starts_none() {
        for (state, expired) in [("ready", false), ("pending", false)] {
            let w = world();
            w.host(ARM, HostState::Ready);
            w.release(ARM, vec![record(OTHER, "swim", ARM, state, expired)])
                .unwrap();
            assert!(w.starts().is_empty(), "{state}");
            assert_eq!(
                w.log_texts(),
                vec!["Ended 0 of the lease's connections.".to_string()],
                "{state}: no stop line"
            );
        }
    }

    #[test]
    fn a_lease_that_is_not_live_or_is_not_on_the_host_holds_no_stop_back() {
        let leases = [
            // Expired, `released` and another project's or platform's live leases.
            record(OTHER, "swim", ARM, "ready", true),
            record(OTHER, "swim", ARM, "released", false),
            record(OTHER, "other", ARM, "ready", false),
            record(OTHER, "swim", AMD, "ready", false),
            record(OTHER, "swim", AMD, "pending", false),
        ];
        for other in leases {
            let label = format!("{} {} {}", other.project, other.platform, other.state);
            let w = world();
            w.host(ARM, HostState::Ready);
            w.release(ARM, vec![other]).unwrap();
            assert_eq!(w.starts().len(), 1, "{label}");
        }
    }

    #[test]
    fn a_host_whose_first_run_failed_is_asked_to_stop_too() {
        let w = world();
        w.host(ARM, HostState::Failed);
        w.release(ARM, vec![]).unwrap();
        let [start] = &w.starts()[..] else {
            panic!("One stop is asked");
        };
        assert_eq!(start.args, ["down", "-Host", "swim", "-Unleased", "-Quiet"]);
        assert_eq!(
            w.log_texts().last().unwrap(),
            "stop asked project=swim platform=linux/arm64"
        );
    }

    #[test]
    fn a_host_that_is_being_made_or_has_no_record_asks_nothing() {
        let w = world();
        w.host(ARM, HostState::Creating);
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty(), "Its run looks for itself");
        assert_eq!(w.log_texts().len(), 1, "No stop line");
        // No record at all, and the platform's record absent beside another's.
        let w = world();
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty(), "No registry");
        let w = world();
        w.host(AMD, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty(), "Another platform's record");
        // A registry that cannot be read.
        let w = world();
        fs::create_dir_all(w.ctx.home.join(".agentspace")).unwrap();
        fs::write(
            w.ctx.home.join(".agentspace").join("hosts.json"),
            "not json",
        )
        .unwrap();
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty(), "A registry that does not read");
    }

    #[test]
    fn a_release_that_leaves_a_file_says_why_in_the_log_and_never_the_alias() {
        let w = world();
        let alias = agentspace_alias::alias_name("swim", ID);
        let lease = LeaseRef {
            id: ID,
            project: "swim",
            platform: ARM,
            host: None,
        };
        let failed = |leftovers: Vec<String>| Failure {
            message: format!(
                "It could not be deleted: ~/.ssh/agentspace.d/{alias} is\nstill there: Windows error 32."
            ),
            leftovers,
        };
        fs::create_dir_all(&w.ctx.state_dir).unwrap();
        log_failed(&w.ctx, &lease, &failed(vec![]));
        assert!(!w.ctx.state_dir.join("release.log").exists());
        log_failed(&w.ctx, &lease, &failed(vec!["a file".to_string()]));
        assert_eq!(
            w.log_texts(),
            [
                "release failed reason=It could not be deleted: ~/.ssh/agentspace.d/<alias> is?still there: Windows error 32."
            ]
        );
    }

    #[test]
    fn a_failed_release_step_asks_nothing() {
        let w = world();
        w.host(ARM, HostState::Ready);
        // A foreign owner mark on the alias file refuses the release step.
        let alias = agentspace_alias::alias_name("swim", ID);
        let file = w.ctx.ssh_dir.join("agentspace.d").join(alias);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(
            &file,
            format!("# agentspace lease {OTHER}; other\nHost x\n"),
        )
        .unwrap();
        assert!(w.release(ARM, vec![]).is_err());
        assert!(w.starts().is_empty());
        assert!(!w.ctx.state_dir.join("release.log").exists());
    }

    #[test]
    fn a_retry_of_a_released_lease_asks_again_and_a_lease_state_file_that_does_not_read_asks_none()
    {
        let w = world();
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        w.release(ARM, vec![]).unwrap();
        assert_eq!(w.starts().len(), 2, "A retry asks again (U3)");
        // The lease state file is not valid: nothing is asked.
        let w = world();
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        fs::write(w.ctx.state_dir.join("leases.json"), "not json").unwrap();
        let before = w.starts().len();
        w.driver
            .release(
                &w.ctx,
                &LeaseRef {
                    id: ID,
                    project: "swim",
                    platform: ARM,
                    host: None,
                },
            )
            .unwrap();
        assert_eq!(w.starts().len(), before, "A guess is never acted on");
    }

    #[test]
    fn no_program_asks_nothing_and_logs_no_stop() {
        let w = world_with(Fake::default(), false);
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty());
        assert_eq!(w.log_texts().len(), 1);
    }

    #[test]
    fn a_start_that_is_not_begun_logs_no_stop_and_one_that_fails_still_does_and_fails_nothing() {
        // The host's folder cannot be made: a file stands where the folder `hosts` belongs.
        let w = world();
        w.host(ARM, HostState::Ready);
        fs::write(w.ctx.home.join(".agentspace").join("hosts"), b"in the way").unwrap();
        w.release(ARM, vec![]).unwrap();
        assert!(w.starts().is_empty());
        assert_eq!(
            w.log_texts(),
            vec!["Ended 0 of the lease's connections.".to_string()],
            "Not begun: no stop line"
        );
        // A start the detach refuses was begun: the line is written, and the release succeeds.
        let w = world_with(
            Fake {
                refuse: true,
                ..Fake::default()
            },
            true,
        );
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        assert_eq!(w.starts().len(), 1);
        assert_eq!(w.log_texts().len(), 2, "Begun: the stop line is written");
    }

    #[test]
    fn the_stop_passes_the_state_folder_only_when_the_cli_had_it_set() {
        let mut w = world();
        w.host(ARM, HostState::Ready);
        w.ctx.state_dir_env = Some(w.ctx.state_dir.clone());
        w.release(ARM, vec![]).unwrap();
        let s = &w.starts()[0];
        assert!(s.state_dir.as_ref().is_some_and(|v| !v.is_empty()));
        let w = world();
        w.host(ARM, HostState::Ready);
        w.release(ARM, vec![]).unwrap();
        assert!(
            w.starts()[0]
                .state_dir
                .as_ref()
                .is_none_or(|v| v.is_empty())
        );
    }

    include!("named_host_stop.rs");
}
