//! What the ProxyCommand answers when `up`'s start-and-wait step asks whether it may start the host
//! (docs/operator.md, The ProxyCommand; D171 G1 and G2, D172 K2 to K5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **A connection MUST start a host only for a lease that is live at that moment**, through
//! whichever alias it came: a lease means a running host (D153), and a host whose last lease was
//! released MUST stay stopped. So the question is answered afresh each time the step asks it, right
//! before `ec2 start-instances` and, for a host that is `stopping`, before the wait for `stopped`
//! too. Each time, in this order:
//!
//! 1. **`AGENTSPACE_NO_START` set and not empty: refused** ([`START_NOT_ALLOWED`]), whatever else is
//!    set. A check that only looks at a host gives it, and so does this program's own token push.
//! 2. **`AGENTSPACE_NESTED` set and not empty: allowed**, and no lease is read: an `up`, a `sync` or
//!    a provisioning run is this connection's own caller, and has started the host itself.
//! 3. **The lease state file is read**, as step 3 of the ProxyCommand reads it
//!    ([`crate::host::lease_key`]): without its lock, with the same retries. One that cannot be read
//!    or is not valid is refused ([`crate::host::unreadable_refusal`]): it starts nothing.
//! 4. **A record of the host's own project and platform that is live: allowed.** Live is
//!    [`agentspace_state::is_live`], which the last release's stop and the guard go by too, `pending`
//!    included, at a reading of the clock taken after the file was read. With none, or with no
//!    file: refused ([`NO_LIVE_LEASE`]).
//!
//! A host that is `running` or `pending` is never asked about, so it is reached as it always was. A
//! person starts a host that has no lease with `agentspace-operator up -Host`, whose gate allows
//! every start ([`agentspace_operator::LoggedStart::operator`]). This gate writes nothing: `up_over`
//! gives it to a [`agentspace_operator::LoggedStart`], which logs each start it allows (D171 G3).
//!
//! **What is left** (D172 K5): a release that ends between the read and `start-instances` can still
//! leave a started host, for the length of that one call. The guard stops it.

use std::path::PathBuf;

use agentspace_box::StartGate;
use agentspace_hosts::HostKey;
use agentspace_operator_api::{CallerFailure, Context, Failure, Say};
use agentspace_push::NO_START_VAR;
use agentspace_state::is_live;

use crate::Env;
use crate::host::{self, LeaseClock};

/// The refusal to start a host no live lease is for (D172 K4), the same for a caller and a person.
pub const NO_LIVE_LEASE: &str = "agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.";

/// The refusal to start a host while `AGENTSPACE_NO_START` is set (D172 K4), the same for a caller
/// and a person.
pub const START_NOT_ALLOWED: &str = "agentspace: The host is not running, and this connection may not start it; no connection was opened.";

fn refusal(line: &str) -> Failure {
    Failure {
        message: line.to_string(),
        caller: CallerFailure::Same,
    }
}

/// The ProxyCommand's [`StartGate`] for one connection: both of the step's questions have the
/// module's one answer.
pub struct LiveLeaseGate<'a> {
    no_start: bool,
    nested: bool,
    state_dir: PathBuf,
    alias: &'a str,
    key: HostKey,
    say: &'a dyn Say,
    clock: &'a dyn LeaseClock,
}

impl<'a> LiveLeaseGate<'a> {
    /// The gate of a connection through `alias` to the host `key`. The two variables and the state
    /// folder are `env`'s and `ctx`'s, the environment as the program started; `say` gets what only
    /// `AGENTSPACE_DIAGNOSTIC` shows of a read; and `clock` is asked each time the leases are.
    pub fn new(
        ctx: &Context,
        env: &Env,
        alias: &'a str,
        key: HostKey,
        say: &'a dyn Say,
        clock: &'a dyn LeaseClock,
    ) -> LiveLeaseGate<'a> {
        LiveLeaseGate {
            no_start: env.get(NO_START_VAR).is_some_and(|v| !v.is_empty()),
            nested: ctx.nested,
            state_dir: host::state_dir(env.get("AGENTSPACE_STATE_DIR"), &ctx.home),
            alias,
            key,
            say,
            clock,
        }
    }

    /// The module's four questions, in order, each time from the start.
    fn may_start(&self) -> Result<(), Failure> {
        if self.no_start {
            return Err(refusal(START_NOT_ALLOWED));
        }
        if self.nested {
            return Ok(());
        }
        let file = host::leases_now(self.alias, &self.state_dir, self.say, self.clock)?;
        let now = self.clock.now();
        let live = file
            .leases
            .iter()
            .any(|lease| agentspace_hosts::lease_on_host(lease, &self.key) && is_live(lease, now));
        if live {
            Ok(())
        } else {
            Err(refusal(NO_LIVE_LEASE))
        }
    }
}

impl StartGate for LiveLeaseGate<'_> {
    fn before_wait(&self, _: &str) -> Result<(), Failure> {
        self.may_start()
    }

    fn before_start(&self, _: &str) -> Result<(), Failure> {
        self.may_start()
    }
}

/// `up`'s steps in process, through `up_over`, on a stand-in EC2 whose host stops, and on lease
/// records the test changes while the steps run. Everything is in a throwaway home, and no program
/// is started: no case has a receipt, so no token push gets as far as its ssh.
#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::ffi::OsString;
    use std::io::Write;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    use agentspace_box::Clock;
    use agentspace_hosts::{Host, HostState};
    use agentspace_operator::Printer;
    use agentspace_operator_api::{Aws, AwsError, Call, Mode};
    use agentspace_push::SshStderr;
    use agentspace_state::{Record, Ssh, StateFile, format_time, parse_time};
    use serde_json::{Value, json};

    use super::*;
    use crate::host::unreadable_refusal;

    const ID: &str = "i-0123456789abcdef0";
    const HOST_ALIAS: &str = "agentspace-host.orchard";
    const LEASE_ALIAS: &str = "agentspace-orchard-aaaaaaaa";
    const ARM: &str = "linux/arm64";

    /// The instant every case starts at.
    fn start() -> i64 {
        parse_time("2026-12-14T19:01:30Z").unwrap()
    }

    /// Everything that happens in a run, in order: the AWS calls by operation, and each reading of
    /// the wall clock the gate makes, `clock`.
    type Events = RefCell<Vec<String>>;

    /// What the test does to the home while the host stops.
    type DuringWait<'a> = Box<dyn Fn(&Path) + 'a>;

    /// A launch time more than 20 minutes ago: a `running` host is not waited for.
    const LONG_AGO: &str = "2020-01-01T00:00:00Z";
    /// 10 minutes before [`start`]: a `running` host is waited for.
    const YOUNG: &str = "2026-12-14T18:51:30Z";

    /// The lines of `start.log` in `home` after its first `before`, each without its time and
    /// without the names above, which are the machine's own on Windows and `-` on any other system.
    /// With no file, or a folder in its place, none.
    fn start_lines(home: &Path, before: usize) -> Vec<String> {
        let path = agentspace_hosts::start_log_path(home);
        if !path.is_file() {
            return Vec::new();
        }
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .skip(before)
            .map(|line| {
                let (time, rest) = line.split_once(' ').unwrap();
                assert!(parse_time(time).is_some(), "{time}");
                let (fields, above) = rest.split_once(" above=").unwrap();
                assert!(!above.is_empty());
                assert!(cfg!(windows) || above == "-", "{above}");
                fields.to_string()
            })
            .collect()
    }

    /// An EC2 whose host is in `state`, launched at `launched`, and ready at its first check once it
    /// is started. While its `ec2 wait` runs, `during_wait` runs. Its `start-instances` fails when
    /// `start_fails`, and counts the lines `start.log` has gained since its first `before`.
    struct Ec2<'a> {
        state: &'a str,
        launched: &'a str,
        home: &'a Path,
        before: usize,
        start_fails: bool,
        at_start: Cell<Option<usize>>,
        during_wait: &'a DuringWait<'a>,
        events: &'a Events,
    }

    impl Aws for Ec2<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            self.events.borrow_mut().push(call.operation.to_string());
            Ok(match call.operation {
                "describe-instances" => json!({"Reservations":[{"Instances":[{
                    "State": {"Name": self.state}, "LaunchTime": self.launched}]}]}),
                "wait" => {
                    (self.during_wait)(self.home);
                    Value::Null
                }
                "start-instances" => {
                    let gained = start_lines(self.home, self.before).len();
                    self.at_start.set(Some(gained));
                    if self.start_fails {
                        return Err(AwsError::Failed("no capacity".to_string()));
                    }
                    json!({})
                }
                "describe-instance-information" => {
                    json!({"InstanceInformationList":[{"PingStatus":"Online"}]})
                }
                "send-command" => json!({"Command":{"CommandId":"c-0123"}}),
                "get-command-invocation" => {
                    json!({"Status":"Success","StandardOutputContent":"patched"})
                }
                other => panic!("Unexpected call {other}"),
            })
        }
    }

    /// The step's clock, which never waits.
    struct NoWait;

    impl Clock for NoWait {
        fn now(&self) -> Duration {
            Duration::ZERO
        }
        fn utc_now(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + Duration::from_secs(start().unsigned_abs())
        }
        fn sleep(&self, _: Duration) {}
    }

    /// The clock the leases are judged by: `now` at every reading, each of them an event.
    struct Wall<'a> {
        now: &'a Cell<i64>,
        events: &'a Events,
    }

    impl LeaseClock for Wall<'_> {
        fn now(&self) -> i64 {
            self.events.borrow_mut().push("clock".to_string());
            self.now.get()
        }
        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }
        fn pause(&self, _: Duration) {}
    }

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

    /// A throwaway home, removed when it drops, with its state folder made.
    struct Home(PathBuf);

    impl Home {
        fn new() -> Home {
            static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let home = std::env::temp_dir().join(format!(
                "agentspace-ssh-proxy-gate-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&home);
            std::fs::create_dir_all(home.join(".agentspace")).unwrap();
            Home(home)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn leases_path(home: &Path) -> PathBuf {
        home.join(".agentspace").join("leases.json")
    }

    /// A record of `project` on `platform` in `state`, whose alias ends `aaaaaaaa`, with the members
    /// state.md gives that state, expiring an hour after the start.
    fn lease_of(project: &str, platform: &str, state: &str) -> Record {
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
            id: "aaaaaaaa-0000-4000-8000-000000000001".to_string(),
            project: project.to_string(),
            state: state.to_string(),
            platform: platform.to_string(),
            host: None,
            profile: "agent-linux".to_string(),
            size: "medium".to_string(),
            ttl_seconds: 3600,
            created_at: format_time(start() - 600),
            expires_at: matches!(state, "ready" | "released").then(|| format_time(start() + 3600)),
            released_at: (state == "released").then(|| format_time(start() - 1)),
            ssh: ready.then(|| Ssh {
                host_alias: format!("agentspace-{project}-aaaaaaaa"),
                user: "ubuntu".to_string(),
            }),
            reasons: (state == "unsatisfiable").then(|| {
                vec![agentspace_state::Reason {
                    code: "no_capacity".to_string(),
                    message: "No host can hold the lease.".to_string(),
                }]
            }),
            driver: Some("ec2".to_string()),
        }
    }

    /// `orchard`'s lease on `linux/arm64`, the case's own host, in `state`.
    fn lease(state: &str) -> Record {
        lease_of("orchard", ARM, state)
    }

    /// The lease state file's bytes, which MUST be valid: a file that is not would be refused for
    /// that, and hide what the case is about.
    fn file_of(leases: &[Record]) -> Vec<u8> {
        let bytes = agentspace_state::serialize(&StateFile {
            leases: leases.to_vec(),
        })
        .unwrap();
        agentspace_state::parse(&bytes).expect("A valid lease state file");
        bytes
    }

    fn write_leases(home: &Path, leases: &[Record]) {
        std::fs::write(leases_path(home), file_of(leases)).unwrap();
    }

    /// One connection, as a test sets it up.
    struct Case<'a> {
        state: &'a str,
        launched: &'a str,
        ready_instance: Option<&'a str>,
        platform: &'a str,
        alias: &'a str,
        nested: bool,
        no_start: Option<&'a str>,
        state_dir: Option<PathBuf>,
        start_fails: bool,
        during_wait: DuringWait<'a>,
        now: &'a Cell<i64>,
        diagnostic: bool,
    }

    /// What came of it: `up`'s answer, the events, and what the caller saw, the failure as the
    /// program prints it included. `logged` is what the run added to `start.log`, `at_start` how many
    /// of its lines were there as `start-instances` was called, and `line` the one a start of this
    /// case leaves.
    struct Seen {
        result: Result<String, Failure>,
        events: Vec<String>,
        lines: Vec<String>,
        logged: Vec<String>,
        at_start: Option<usize>,
        line: String,
    }

    impl<'a> Case<'a> {
        fn new(state: &'a str, now: &'a Cell<i64>) -> Case<'a> {
            now.set(start());
            Case {
                state,
                launched: LONG_AGO,
                ready_instance: None,
                platform: ARM,
                alias: HOST_ALIAS,
                nested: false,
                no_start: None,
                state_dir: None,
                start_fails: false,
                during_wait: Box::new(|_| {}),
                now,
                diagnostic: false,
            }
        }

        /// The line a start of this case leaves in `start.log` (D171 G3), without its time and its
        /// names above.
        fn line(&self) -> String {
            let host = match self.platform {
                ARM => "orchard",
                "linux/amd64" => "orchard.linux-amd64",
                "windows/amd64" => "orchard.windows-amd64",
                other => panic!("No host name for {other}"),
            };
            let alias = match self.alias {
                HOST_ALIAS => "host",
                LEASE_ALIAS => "lease",
                _ => panic!("An alias of neither kind"),
            };
            let nested = if self.nested { "yes" } else { "no" };
            format!(
                "host={host} start asked program=agentspace-ssh-proxy alias={alias} nested={nested}"
            )
        }

        fn run(&self, home: &Home) -> Seen {
            let before = start_lines(&home.0, 0).len();
            let events = Events::default();
            let missing = home.0.join("no-such-program").into_os_string();
            let mut pairs: Vec<(&str, OsString)> = vec![
                ("AGENTSPACE_AWS_CMD", missing.clone()),
                ("AGENTSPACE_SSH_CMD", missing),
                ("AGENTSPACE_TIMEZONE", "America/New_York".into()),
            ];
            if let Some(value) = self.no_start {
                pairs.push(("AGENTSPACE_NO_START", value.into()));
            }
            if let Some(value) = self.ready_instance {
                pairs.push((agentspace_run::READY_INSTANCE_VAR, value.into()));
            }
            if let Some(dir) = &self.state_dir {
                pairs.push(("AGENTSPACE_STATE_DIR", dir.clone().into_os_string()));
            }
            let ctx = Context {
                home: home.0.clone(),
                local_app_data: None,
                system_root: home.0.join("no-system-root"),
                nested: self.nested,
            };
            let mut host = Host::new(&HostKey::new("orchard", self.platform), HostState::Ready);
            host.instance_id = Some(ID.to_string());
            let cap = Capture::default();
            let say = Printer::new(Mode::Caller, false, self.diagnostic, Box::new(cap.clone()));
            let ec2 = Ec2 {
                state: self.state,
                launched: self.launched,
                home: &home.0,
                before,
                start_fails: self.start_fails,
                at_start: Cell::new(None),
                during_wait: &self.during_wait,
                events: &events,
            };
            let result = crate::up_over(
                &ctx,
                &say,
                &ec2,
                &NoWait,
                &Wall {
                    now: self.now,
                    events: &events,
                },
                self.alias,
                &host,
                crate::platform_of(&host).unwrap(),
                &Arc::new(Env::from_pairs(pairs)),
                &SshStderr::Inherit,
            );
            if let Err(failure) = &result {
                crate::report(&say, failure);
            }
            let text = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
            let at_start = ec2.at_start.get();
            Seen {
                logged: start_lines(&home.0, before),
                at_start,
                line: self.line(),
                result,
                events: events.into_inner(),
                lines: text.lines().map(str::to_string).collect(),
            }
        }
    }

    impl Seen {
        fn started(&self) -> bool {
            self.events.iter().any(|e| e == "start-instances")
        }

        /// The host was started, once, and reached, and its one line was in `start.log` before the
        /// start.
        fn assert_started(&self, what: &str) {
            assert_eq!(self.result, Ok(ID.to_string()), "{what}");
            let starts = self.events.iter().filter(|e| *e == "start-instances");
            assert_eq!(starts.count(), 1, "{what}: {:?}", self.events);
            assert_eq!(self.logged, [self.line.as_str()], "{what}");
            assert_eq!(self.at_start, Some(1), "{what}");
        }

        /// Refused with `line` alone after `before`, and nothing was started: exactly `events`, and
        /// no line in `start.log`.
        fn assert_refused(&self, line: &str, before: &[&str], events: &[&str], what: &str) {
            assert_eq!(
                self.result,
                Err(Failure {
                    message: line.to_string(),
                    caller: CallerFailure::Same
                }),
                "{what}"
            );
            assert_eq!(self.events, events, "{what}");
            assert!(self.logged.is_empty(), "{what}: {:?}", self.logged);
            let want: Vec<&str> = before.iter().copied().chain([line]).collect();
            assert_eq!(self.lines, want, "{what}");
        }
    }

    const STARTING: &str = "Starting the host...";

    /// The two lines, word for word (D172 K4).
    #[test]
    fn the_refusals_are_the_contracts_lines() {
        assert_eq!(
            NO_LIVE_LEASE,
            "agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease."
        );
        assert_eq!(
            START_NOT_ALLOWED,
            "agentspace: The host is not running, and this connection may not start it; no connection was opened."
        );
    }

    /// With no live lease the host is not started, and a `stopping` one is not waited for, whatever
    /// the records hold: no file at all, none, and one in each state that is not live.
    /// (plant sl1-no-lease) (plant sl8-wait-first)
    #[test]
    fn no_live_lease_starts_nothing_and_waits_for_nothing() {
        let now = Cell::new(0);
        let mut expired = lease("ready");
        expired.expires_at = Some(format_time(start()));
        let files: [(&str, Option<Vec<Record>>); 5] = [
            ("no file", None),
            ("no record", Some(vec![])),
            ("released", Some(vec![lease("released")])),
            ("unsatisfiable", Some(vec![lease("unsatisfiable")])),
            ("expired at this second", Some(vec![expired])),
        ];
        for (what, leases) in files {
            for state in ["stopped", "stopping"] {
                let home = Home::new();
                if let Some(leases) = &leases {
                    write_leases(&home.0, leases);
                }
                Case::new(state, &now).run(&home).assert_refused(
                    NO_LIVE_LEASE,
                    &[],
                    &["describe-instances", "clock"],
                    &format!("{what}, {state}"),
                );
            }
        }
    }

    /// A missing state folder holds no lease either.
    #[test]
    fn a_missing_state_folder_starts_nothing() {
        let now = Cell::new(0);
        let home = Home::new();
        std::fs::remove_dir_all(home.0.join(".agentspace")).unwrap();
        Case::new("stopped", &now).run(&home).assert_refused(
            NO_LIVE_LEASE,
            &[],
            &["describe-instances", "clock"],
            "no folder",
        );
    }

    /// A live lease starts the host, `pending` as much as `ready`, through its host alias and through
    /// its lease alias, and the leases are read once for a `stopped` host and twice for a `stopping`
    /// one. (plant sl3-pending)
    #[test]
    fn a_live_lease_starts_the_host_pending_included() {
        let now = Cell::new(0);
        let mut to_the_second = lease("ready");
        to_the_second.expires_at = Some(format_time(start() + 1));
        for (what, live) in [
            ("ready", lease("ready")),
            ("pending", lease("pending")),
            ("a second left", to_the_second),
        ] {
            for alias in [HOST_ALIAS, LEASE_ALIAS] {
                let home = Home::new();
                // A live record behind ones that are not.
                let mut old = lease("released");
                old.id = "bbbbbbbb-0000-4000-8000-000000000002".to_string();
                write_leases(&home.0, &[old, live.clone()]);
                let mut case = Case::new("stopped", &now);
                case.alias = alias;
                let seen = case.run(&home);
                seen.assert_started(what);
                assert_eq!(
                    seen.events[..3],
                    ["describe-instances", "clock", "start-instances"],
                    "{what}"
                );
                assert_eq!(seen.lines, [STARTING, "The host is ready."], "{what}");

                let mut case = Case::new("stopping", &now);
                case.alias = alias;
                let seen = case.run(&home);
                seen.assert_started(what);
                assert_eq!(
                    seen.events[..5],
                    [
                        "describe-instances",
                        "clock",
                        "wait",
                        "clock",
                        "start-instances"
                    ],
                    "{what}"
                );
            }
        }
    }

    /// #0467's order: the connection is past its lease check, the last release stops the host, and
    /// it reads `stopped` half a minute later. The lease is gone by then, so the host stays stopped.
    /// (plant sl2-after-wait)
    #[test]
    fn a_lease_released_while_the_host_stops_starts_nothing() {
        let now = Cell::new(0);
        let waited = ["describe-instances", "clock", "wait", "clock"];
        for alias in [HOST_ALIAS, LEASE_ALIAS] {
            // Released in its record, and gone with the whole file.
            let released: DuringWait = Box::new(|home| write_leases(home, &[lease("released")]));
            let removed: DuringWait =
                Box::new(|home| std::fs::remove_file(leases_path(home)).unwrap());
            for (what, during_wait) in [("released", released), ("removed", removed)] {
                let home = Home::new();
                write_leases(&home.0, &[lease("ready")]);
                let mut case = Case::new("stopping", &now);
                case.alias = alias;
                case.during_wait = during_wait;
                case.run(&home)
                    .assert_refused(NO_LIVE_LEASE, &[STARTING], &waited, what);
            }
        }
        // Not released, but expired by the second reading of the clock.
        let home = Home::new();
        write_leases(&home.0, &[lease("ready")]);
        let mut case = Case::new("stopping", &now);
        case.during_wait = Box::new(|_| now.set(start() + 3600));
        case.run(&home)
            .assert_refused(NO_LIVE_LEASE, &[STARTING], &waited, "expired");
        // No longer readable.
        let home = Home::new();
        write_leases(&home.0, &[lease("ready")]);
        let mut case = Case::new("stopping", &now);
        case.during_wait = Box::new(|home| std::fs::write(leases_path(home), b"{").unwrap());
        case.run(&home).assert_refused(
            &unreadable_refusal(HOST_ALIAS).message,
            &[STARTING],
            &waited[..3],
            "unreadable",
        );
    }

    /// Lease records that cannot be read, or are not valid, start nothing, with the refusal a lease
    /// alias gets for them; the line that names the file comes first, under the diagnostic alone.
    /// (plant sl4-unreadable)
    #[test]
    fn lease_records_that_cannot_be_read_start_nothing() {
        let now = Cell::new(0);
        let line = unreadable_refusal(HOST_ALIAS).message;
        assert_eq!(
            line,
            "agentspace: The lease records could not be read; no connection was opened for agentspace-host.orchard. Run 'agentspace lease list' to see the error."
        );
        for state in ["stopped", "stopping"] {
            for folder in [false, true] {
                let home = Home::new();
                if folder {
                    std::fs::create_dir(leases_path(&home.0)).unwrap();
                } else {
                    std::fs::write(leases_path(&home.0), b"not json").unwrap();
                }
                let mut case = Case::new(state, &now);
                case.run(&home)
                    .assert_refused(&line, &[], &["describe-instances"], state);
                case.diagnostic = true;
                let seen = case.run(&home);
                assert!(!seen.started(), "{state}");
                assert_eq!(seen.lines.len(), 2, "{state}");
                // The line holds the home's path, so a failure here does not print it.
                assert!(
                    seen.lines[0].starts_with("agentspace: The lease state file ")
                        && seen.lines[0].contains("leases.json cannot be used: "),
                    "{state}: the line does not name the file"
                );
                assert_eq!(seen.lines[1], line, "{state}");
            }
        }
    }

    /// `AGENTSPACE_NO_START` refuses a start with a live lease, and under `AGENTSPACE_NESTED` too,
    /// before the leases are read or the wait is made. (plant sl5-no-start-nested)
    /// (plant sl11-no-start)
    #[test]
    fn no_start_refuses_whatever_the_leases_and_nested_say() {
        let now = Cell::new(0);
        for state in ["stopped", "stopping"] {
            for nested in [false, true] {
                for value in ["1", "0", "no"] {
                    let home = Home::new();
                    write_leases(&home.0, &[lease("ready")]);
                    let mut case = Case::new(state, &now);
                    case.nested = nested;
                    case.no_start = Some(value);
                    case.run(&home).assert_refused(
                        START_NOT_ALLOWED,
                        &[],
                        &["describe-instances"],
                        &format!("{state}, nested {nested}, {value}"),
                    );
                }
            }
        }
    }

    /// An empty `AGENTSPACE_NO_START` is an unset one, as an empty `AGENTSPACE_NESTED` is.
    #[test]
    fn an_empty_no_start_is_unset() {
        let now = Cell::new(0);
        let home = Home::new();
        write_leases(&home.0, &[lease("ready")]);
        let mut case = Case::new("stopped", &now);
        case.no_start = Some("");
        case.run(&home).assert_started("a live lease");
        // It allows nothing by itself.
        std::fs::remove_file(leases_path(&home.0)).unwrap();
        case.run(&home).assert_refused(
            NO_LIVE_LEASE,
            &[],
            &["describe-instances", "clock"],
            "no lease",
        );
    }

    /// A nested connection starts its host with no lease, and reads none: not a missing file, nor one
    /// that is not valid, which any read would refuse. (plant sl7-nested)
    #[test]
    fn a_nested_connection_starts_its_host_and_reads_no_lease() {
        let now = Cell::new(0);
        for state in ["stopped", "stopping"] {
            for broken in [false, true] {
                let home = Home::new();
                if broken {
                    std::fs::write(leases_path(&home.0), b"not json").unwrap();
                }
                let mut case = Case::new(state, &now);
                case.nested = true;
                let seen = case.run(&home);
                seen.assert_started(state);
                assert!(!seen.events.iter().any(|e| e == "clock"), "{state}");
            }
        }
    }

    /// A live lease of the project's host on another platform is not this host's.
    /// (plant sl9-platform)
    #[test]
    fn a_live_lease_on_another_platform_starts_nothing() {
        let now = Cell::new(0);
        for (host, other) in [
            (ARM, "linux/amd64"),
            (ARM, "windows/amd64"),
            ("linux/amd64", ARM),
            ("windows/amd64", ARM),
        ] {
            for state in ["ready", "pending"] {
                let home = Home::new();
                write_leases(&home.0, &[lease_of("orchard", other, state)]);
                let mut case = Case::new("stopped", &now);
                case.platform = host;
                let what = format!("{host} with a {state} lease on {other}");
                case.run(&home).assert_refused(
                    NO_LIVE_LEASE,
                    &[],
                    &["describe-instances", "clock"],
                    &what,
                );
                // The same record on the host's own platform starts it.
                write_leases(&home.0, &[lease_of("orchard", host, state)]);
                case.run(&home).assert_started(&what);
            }
        }
    }

    /// Another project's live lease on the same platform is not this host's, however near its name.
    /// (plant sl10-project)
    #[test]
    fn a_live_lease_of_another_project_starts_nothing() {
        let now = Cell::new(0);
        for project in ["quarry", "orchard-2", "orchar"] {
            for state in ["ready", "pending"] {
                let home = Home::new();
                write_leases(&home.0, &[lease_of(project, ARM, state)]);
                Case::new("stopped", &now).run(&home).assert_refused(
                    NO_LIVE_LEASE,
                    &[],
                    &["describe-instances", "clock"],
                    &format!("{project}, {state}"),
                );
            }
        }
    }

    /// A host that is `running` or `pending` is reached as it always was: with no lease, with
    /// records that are not valid, and with `AGENTSPACE_NO_START`, and nothing reads a lease.
    #[test]
    fn a_host_that_is_not_stopped_is_reached_and_the_gate_is_not_asked() {
        let now = Cell::new(0);
        for state in ["running", "pending"] {
            for broken in [false, true] {
                for no_start in [None, Some("1")] {
                    let home = Home::new();
                    if broken {
                        std::fs::write(leases_path(&home.0), b"not json").unwrap();
                    }
                    let mut case = Case::new(state, &now);
                    case.no_start = no_start;
                    case.diagnostic = true;
                    let seen = case.run(&home);
                    assert_eq!(seen.result, Ok(ID.to_string()), "{state}");
                    assert!(!seen.started(), "{state}");
                    assert!(seen.logged.is_empty(), "{state}: {:?}", seen.logged);
                    assert!(
                        !seen.events.iter().any(|e| e == "clock" || e == "wait"),
                        "{state}: {:?}",
                        seen.events
                    );
                    assert!(
                        !seen.lines.iter().any(|l| l.contains("lease")),
                        "{state}: a line names the leases"
                    );
                }
            }
        }
    }

    /// Each start leaves one line, right before its call, with the host's name, the kind of alias the
    /// connection came through and whether it was nested; a `stopping` host's comes after the wait,
    /// and a start that fails keeps its line. (plant st1-proxy) (plant st9-alias)
    /// (plant st10-nested) (plant st11-program)
    #[test]
    fn each_start_leaves_one_line_saying_what_asked_for_it() {
        let now = Cell::new(0);
        for (platform, host) in [
            (ARM, "orchard"),
            ("linux/amd64", "orchard.linux-amd64"),
            ("windows/amd64", "orchard.windows-amd64"),
        ] {
            for (alias, kind) in [(HOST_ALIAS, "host"), (LEASE_ALIAS, "lease")] {
                for (nested, says) in [(false, "no"), (true, "yes")] {
                    for state in ["stopped", "stopping"] {
                        for start_fails in [false, true] {
                            let what = format!("{host}, {kind}, {says}, {state}, {start_fails}");
                            let logged_in_the_wait = Cell::new(0);
                            let home = Home::new();
                            write_leases(&home.0, &[lease_of("orchard", platform, "ready")]);
                            let mut case = Case::new(state, &now);
                            case.platform = platform;
                            case.alias = alias;
                            case.nested = nested;
                            case.start_fails = start_fails;
                            case.during_wait = Box::new(|home| {
                                logged_in_the_wait.set(start_lines(home, 0).len());
                            });
                            let seen = case.run(&home);
                            assert_eq!(seen.result.is_err(), start_fails, "{what}");
                            assert_eq!(
                                seen.logged,
                                [format!(
                                    "host={host} start asked program=agentspace-ssh-proxy alias={kind} nested={says}"
                                )],
                                "{what}"
                            );
                            assert_eq!(seen.at_start, Some(1), "{what}");
                            assert_eq!(logged_in_the_wait.get(), 0, "{what}");
                        }
                    }
                }
            }
        }
    }

    /// A log that cannot be written changes nothing the connection does or says.
    /// (plant st8-fails-start)
    #[test]
    fn a_start_whose_line_cannot_be_written_goes_on_and_says_nothing() {
        let now = Cell::new(0);
        let home = Home::new();
        write_leases(&home.0, &[lease("ready")]);
        let log = agentspace_hosts::start_log_path(&home.0);
        std::fs::create_dir(&log).unwrap();
        let mut case = Case::new("stopped", &now);
        case.diagnostic = true;
        let seen = case.run(&home);
        assert_eq!(seen.result, Ok(ID.to_string()));
        assert!(seen.started());
        assert!(
            !seen.lines.iter().any(|l| l.contains("start.log")),
            "A line names the log"
        );
        assert!(log.is_dir());
        // With the folder gone, the next start's line is written.
        std::fs::remove_dir(&log).unwrap();
        case.run(&home).assert_started("The folder is gone");
    }

    /// The lease records are those of the state folder `AGENTSPACE_STATE_DIR` names, as for a lease
    /// alias.
    #[test]
    fn the_gate_reads_the_state_folder_the_variable_names() {
        let now = Cell::new(0);
        let home = Home::new();
        let moved = home.0.join("moved-state");
        std::fs::create_dir_all(&moved).unwrap();
        // Live in the home's own folder, which is not the one named.
        write_leases(&home.0, &[lease("ready")]);
        let mut case = Case::new("stopped", &now);
        case.state_dir = Some(moved.clone());
        case.run(&home).assert_refused(
            NO_LIVE_LEASE,
            &[],
            &["describe-instances", "clock"],
            "moved",
        );
        std::fs::rename(leases_path(&home.0), moved.join("leases.json")).unwrap();
        case.run(&home).assert_started("moved");
    }

    /// A held `provision.lock` still gives its own line first (D138 O1), before any question of the
    /// gate's, with no live lease and with `AGENTSPACE_NO_START` set.
    #[test]
    fn a_held_provision_lock_gives_its_own_line_first() {
        let now = Cell::new(0);
        for state in ["stopped", "stopping"] {
            for no_start in [None, Some("1")] {
                let home = Home::new();
                let held =
                    agentspace_hosts::try_run_lock_keyed(&home.0, &HostKey::new("orchard", ARM))
                        .unwrap()
                        .expect("The test takes a free lock");
                let mut case = Case::new(state, &now);
                case.no_start = no_start;
                case.run(&home).assert_refused(
                    "agentspace: A provisioning run or resize for 'orchard' is under way; the host was not started.",
                    &[],
                    &["describe-instances"],
                    state,
                );
                drop(held);
            }
        }
    }

    // The instance the connection's command found ready (D171 G7, D172 K13; #0474).

    /// The whole of a connection to a host that is running and not waited for again.
    const ONE_READ: [&str; 1] = ["describe-instances"];
    /// The whole of a connection that waits for a young running host: its state, its launch time,
    /// then the patch check.
    const WAITED: [&str; 5] = [
        "describe-instances",
        "describe-instances",
        "describe-instance-information",
        "send-command",
        "get-command-invocation",
    ];

    /// A young host, nested or not, with `AGENTSPACE_READY_INSTANCE` as `value` has it.
    fn young<'a>(
        state: &'a str,
        nested: bool,
        value: Option<&'a str>,
        now: &'a Cell<i64>,
    ) -> Case<'a> {
        let mut case = Case::new(state, now);
        case.launched = YOUNG;
        case.nested = nested;
        case.ready_instance = value;
        case
    }

    /// A nested connection told its running instance is ready reads its state and nothing more: no
    /// launch time, and no Session Manager call. (plant ri3-step-ignores)
    #[test]
    fn a_nested_connection_does_not_wait_again_for_the_instance_found_ready() {
        let now = Cell::new(0);
        let home = Home::new();
        let seen = young("running", true, Some(ID), &now).run(&home);
        assert_eq!(seen.result, Ok(ID.to_string()));
        assert_eq!(seen.events, ONE_READ);
        assert_eq!(seen.lines, ["The host is ready."]);
        // The same connection told nothing waits, so the one read above is the variable's doing.
        let seen = young("running", true, None, &now).run(&home);
        assert_eq!(seen.events, WAITED);
    }

    /// Another instance, an empty value and a value that only holds the ID wait as a connection told
    /// nothing does, and so does one that is not nested, whatever it is told.
    /// (plant ri4-any-instance) (plant ri6-not-nested)
    #[test]
    fn any_other_value_and_a_connection_that_is_not_nested_wait_as_before() {
        let now = Cell::new(0);
        let longer = format!("{ID}0");
        for (what, nested, value) in [
            ("another instance", true, "i-0fedcba9876543210"),
            ("empty", true, ""),
            ("longer", true, longer.as_str()),
            ("the first half", true, &ID[..10]),
            ("not nested", false, ID),
        ] {
            let home = Home::new();
            let seen = young("running", nested, Some(value), &now).run(&home);
            assert_eq!(seen.result, Ok(ID.to_string()), "{what}");
            assert_eq!(seen.events, WAITED, "{what}");
        }
    }

    /// The instance found ready changes nothing for a host that is not `running`: it is started and
    /// waited for, or waited for, with the very calls and lines of a connection told nothing.
    /// (plant ri5-any-state)
    #[test]
    fn the_instance_found_ready_is_waited_for_again_unless_it_is_running() {
        let now = Cell::new(0);
        for state in ["pending", "stopped", "stopping"] {
            let home = Home::new();
            let told = young(state, true, Some(ID), &now).run(&home);
            let untold = young(state, true, None, &now).run(&home);
            assert_eq!(told.result, Ok(ID.to_string()), "{state}");
            assert_eq!(told.events, untold.events, "{state}");
            assert_eq!(told.lines, untold.lines, "{state}");
            assert!(told.events.iter().any(|e| e == "send-command"), "{state}");
            assert_eq!(told.started(), state != "pending", "{state}");
        }
    }

    /// `AGENTSPACE_NO_START` stands beside it: a stopped host is not started.
    #[test]
    fn the_instance_found_ready_is_not_started_under_no_start() {
        let now = Cell::new(0);
        for state in ["stopped", "stopping"] {
            let home = Home::new();
            let mut case = young(state, true, Some(ID), &now);
            case.no_start = Some("1");
            case.run(&home)
                .assert_refused(START_NOT_ALLOWED, &[], &["describe-instances"], state);
        }
    }

    /// During a full provisioning run the run holds the host's lock, so step 1a reads the state once
    /// more before the step's own read, and a connection told the instance is ready makes those two
    /// reads and no Session Manager call. (plant ri3-step-ignores)
    #[test]
    fn under_a_run_s_lock_the_instance_found_ready_takes_two_reads() {
        let now = Cell::new(0);
        let home = Home::new();
        let _held = agentspace_hosts::try_run_lock_keyed(&home.0, &HostKey::new("orchard", ARM))
            .unwrap()
            .expect("The test takes a free lock");
        let seen = young("running", true, Some(ID), &now).run(&home);
        assert_eq!(seen.result, Ok(ID.to_string()));
        assert_eq!(seen.events, ["describe-instances", "describe-instances"]);
    }

    /// A connection leaves no instance noted, whether it waited or was told its instance is ready,
    /// nested or not: the note is the operator's own wait's (D172 K13).
    #[test]
    fn a_connection_never_notes_the_instance_it_waited_for() {
        let now = Cell::new(0);
        for (what, nested, value) in [
            ("nested, told nothing", true, None),
            ("nested, told its own", true, Some(ID)),
            ("not nested", false, None),
        ] {
            agentspace_run::forget_ready_instance();
            let home = Home::new();
            let seen = young("running", nested, value, &now).run(&home);
            assert!(seen.result.is_ok(), "{what}");
            assert!(agentspace_run::ready_instance().is_none(), "{what}");
        }
    }

    /// A value that is not text names no instance.
    #[cfg(unix)]
    #[test]
    fn a_value_that_is_not_text_names_no_instance() {
        use std::os::unix::ffi::OsStringExt;
        let ctx = Context {
            home: std::path::PathBuf::from("no-home"),
            local_app_data: None,
            system_root: std::path::PathBuf::from("no-system-root"),
            nested: true,
        };
        let name = agentspace_run::READY_INSTANCE_VAR;
        let not_text = Env::from_pairs([(name, OsString::from_vec(vec![0xff]))]);
        assert!(crate::known_ready(&ctx, &not_text).is_none());
        let text = Env::from_pairs([(name, ID)]);
        assert!(crate::known_ready(&ctx, &text).is_some());
    }

    /// The program reads the variable as it starts, and its [`Env`] never shows a value.
    #[test]
    fn the_program_reads_the_instance_found_ready() {
        assert!(crate::NAMES.contains(&agentspace_run::READY_INSTANCE_VAR));
        let env = Env::from_pairs([(agentspace_run::READY_INSTANCE_VAR, ID)]);
        assert!(!format!("{env:?}").contains(ID), "A value was formatted");
    }

    /// The token push's ssh is given `AGENTSPACE_NO_START=1` (plant sl6-push), and before its own
    /// arguments the option that asks the host for no proof of life (D252 A13; plant
    /// np1-push-proves): the choices `up_over` gives the push, on a real child that says both.
    #[test]
    fn the_token_pushs_ssh_may_not_start_the_host_and_proves_nothing() {
        use agentspace_push::{Lookup, SshResult, SshRun};

        let home = Home::new();
        let ctx = Context {
            home: home.0.clone(),
            local_app_data: None,
            system_root: home.0.clone(),
            nested: false,
        };
        #[cfg(windows)]
        let program = {
            let program = home.0.join("ssh-says.cmd");
            let text = "@echo off\r\necho AGENTSPACE_NO_START=%AGENTSPACE_NO_START%\r\necho %*\r\n";
            std::fs::write(&program, text).unwrap();
            program
        };
        // In the repository, since a script written here could be busy when it is started.
        #[cfg(not(windows))]
        let program = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stand-ins/ssh-says.sh");
        let program = program.into_os_string();
        let lookup: Arc<Lookup> =
            Arc::new(move |name| (name == "AGENTSPACE_SSH_CMD").then(|| program.clone()));
        let own_home = home.0.clone();
        let ssh =
            agentspace_push::SystemSsh::with_lookup(&ctx, lookup).with_command_setup(move |cmd| {
                cmd.env_remove("AGENTSPACE_NO_START")
                    .env("HOME", &own_home)
                    .env("USERPROFILE", &own_home);
            });
        let args = ["-o", "BatchMode=yes", "an-alias", "true"];
        match crate::push_ssh(ssh, &SshStderr::Inherit).run(&args, b"content\n") {
            SshResult::Exited { code, stdout } => {
                assert_eq!(code, 0);
                let said = String::from_utf8(stdout).unwrap().replace('"', "");
                assert_eq!(
                    said.lines().map(str::trim).collect::<Vec<_>>(),
                    [
                        "AGENTSPACE_NO_START=1",
                        "-o SetEnv=AGENTSPACE_NO_PROOF=1 -o BatchMode=yes an-alias true"
                    ]
                );
            }
            other => panic!("The child did not run to its end: {other:?}"),
        }
    }

    include!("named_host_gate.rs");
}
