//! Unit tests of `sync` and `deploy` over fakes of the pinned traits, and the helpers the other
//! modules' tests share. Every test works in its own throwaway folder under the temp folder, starts
//! no real AWS CLI, ssh or scp, and never touches the real home.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_ca::CaEnv;
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, CallerLine, Context, Failure, Mode, Output, Remote,
    SIGN_IN_MESSAGE, Say,
};
use serde_json::{Value, json};

use crate::Seams;
use crate::lease_disks::tests::no_host_tools;

#[path = "../../agentspace-hosts/tests/common/free_within.rs"]
mod free_within;

/// `sync` of swimcoach's host over [`Seams`]: the home is given swimcoach's record first when it
/// has no registry (D128).
fn sync_using(
    ctx: &Context,
    ca_env: &CaEnv,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    hold_swimcoach(&ctx.home);
    crate::sync_target_using(ctx, ca_env, "swimcoach", say, aws, remote, seams)
}

/// `deploy` of swimcoach's host over [`Seams`], as [`sync_using`] is.
fn deploy_using(
    ctx: &Context,
    ca_env: &CaEnv,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    hold_swimcoach(&ctx.home);
    crate::deploy_target_sized_using(ctx, ca_env, "swimcoach", None, say, aws, remote, seams)
}

/// Writes swimcoach's registry into `home` when it has no `hosts.json` (D128).
fn hold_swimcoach(home: &Path) {
    let home = std::path::absolute(home).unwrap();
    if !agentspace_hosts::hosts_path(&home).exists() {
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &swimcoach_hosts(), &held).unwrap();
    }
}

/// The alias every ssh and scp of swimcoach's host goes through (D47, D128).
#[cfg(windows)]
const ALIAS: &str = "agentspace-host.swimcoach";

/// A made-up instance ID, outside the identifier scan's pattern.
pub(crate) const ID: &str = "i-1234567890abcdef0";
/// The `InstanceType` parameter the fake stack reports, as `describe-stacks` reads it back.
pub(crate) const STACK_TYPE: &str = "m9g.xlarge";
const FP: &str = "SHA256:fakefingerprint";

/// A throwaway folder under the temp folder, removed when it drops.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(name: &str) -> Scratch {
        static N: AtomicU64 = AtomicU64::new(0);
        let unique = format!(
            "agentspace-sync-unit-{name}-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A CA in `ctx`'s throwaway home, whose system folder is given an `ssh-keygen.exe` that is looked for and
/// never run. A CA that cannot be made fails the test, its home's path masked.
fn make_ca(ctx: &Context) {
    let openssh = ctx.system_root.join("System32").join("OpenSSH");
    std::fs::create_dir_all(&openssh).unwrap();
    std::fs::write(openssh.join("ssh-keygen.exe"), "never run").unwrap();
    struct Quiet;
    impl Say for Quiet {
        fn mode(&self) -> Mode {
            Mode::Person
        }
        fn progress(&self, _: &str, _: Option<CallerLine>) {}
        fn warning(&self, _: &str) {}
        fn detail(&self, _: &str) {}
    }
    if let Err(failure) = agentspace_ca::ca(ctx, &CaEnv::default(), &Quiet) {
        panic!(
            "{}",
            failure
                .message
                .replace(&ctx.home.display().to_string(), "<home>")
        );
    }
}

/// A line of a run's log as a test compares it: without its time, and without the ` seconds=<n>` that every
/// `done` line MUST have and no other line MAY (D244 B10), both checked here. A `setup part` line gives the
/// host's own seconds, and is left whole. How long a step took is not
/// the same twice.
pub(crate) fn said(line: &str) -> String {
    let (time, rest) = line.split_once(' ').unwrap();
    assert!(agentspace_state::parse_time(time).is_some(), "{line}");
    if rest.starts_with("setup part ") {
        return rest.to_string();
    }
    // A reason runs to the end of the line, whatever it holds.
    let (head, reason) = rest.split_at(rest.find(" reason=").unwrap_or(rest.len()));
    let is_done = head
        .split(' ')
        .any(|word| ["done", "done;"].contains(&word));
    let Some((head, seconds)) = head.rsplit_once(" seconds=") else {
        assert!(!is_done, "A done line has no seconds: {line}");
        return rest.to_string();
    };
    assert!(is_done, "Only a done line has seconds: {line}");
    let is_whole = !seconds.is_empty() && seconds.bytes().all(|b| b.is_ascii_digit());
    assert!(is_whole, "The seconds are a whole number: {line}");
    format!("{head}{reason}")
}

/// A context whose home and every other folder are inside `dir`.
pub(crate) fn ctx_in(dir: &Path) -> Context {
    Context {
        home: dir.join("home"),
        local_app_data: Some(dir.join("local")),
        system_root: dir.join("root"),
        nested: false,
    }
}

/// A stand-in program in `dir`, `name.cmd`, whose body is `body`, as is. **It is for Windows alone**: no test
/// here MAY start a program elsewhere (`zz_last_tests.rs`).
#[cfg(windows)]
pub(crate) fn raw_stand_in(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(format!("{name}.cmd"));
    std::fs::write(&path, body).unwrap();
    path
}

/// A symbolic link at `link` to the system's `true`, a program that exits 0 whatever it is given,
/// made with no file opened and no child started (`World::new`'s `go`; #0402, D162 R2).
#[cfg(not(windows))]
fn true_link(link: &Path) -> PathBuf {
    let target = ["/bin/true", "/usr/bin/true"]
        .into_iter()
        .map(Path::new)
        .find(|p| p.is_file())
        .expect("The system has a true program");
    std::os::unix::fs::symlink(target, link).unwrap();
    link.to_path_buf()
}

/// A stand-in program that exits with `code`.
#[cfg(windows)]
pub(crate) fn exit_stand_in(dir: &Path, name: &str, code: i32) -> PathBuf {
    raw_stand_in(dir, name, &format!("@exit /b {code}\r\n"))
}

/// Records every line, in order, as `progress: `, `warning: ` or `detail: `.
#[derive(Default)]
pub(crate) struct FakeSay(RefCell<Vec<String>>);

impl Say for FakeSay {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _caller: Option<CallerLine>) {
        self.0.borrow_mut().push(format!("progress: {person}"));
    }
    fn warning(&self, person: &str) {
        self.0.borrow_mut().push(format!("warning: {person}"));
    }
    fn detail(&self, text: &str) {
        self.0.borrow_mut().push(format!("detail: {text}"));
    }
}

impl FakeSay {
    pub(crate) fn lines(&self) -> Vec<String> {
        self.0.borrow().clone()
    }
}

/// Answers the calls of `sync` and `deploy`: a box `running` since long ago, a stack that exists,
/// `UPDATE_COMPLETE`, with an `InstanceId` output, and a patch check whose host is `Online` and answers `patched`. Records each
/// call as one line.
pub(crate) struct FakeAws {
    calls: RefCell<Vec<String>>,
    deploy: RefCell<Result<Value, AwsError>>,
    stack: RefCell<Value>,
    describe: RefCell<Result<Value, AwsError>>,
    /// `ssm send-command`'s answer.
    send: RefCell<Result<Value, AwsError>>,
    /// The patch check's answer, the invocation's trimmed stdout.
    answer: RefCell<&'static str>,
    /// `ssm get-parameter`'s answer, a platform's image (a made-up ID).
    image: RefCell<Result<Value, AwsError>>,
    /// `ec2 start-instances`' answer.
    start: RefCell<Result<Value, AwsError>>,
    /// `cloudformation describe-stack-events`' answer.
    events: RefCell<Result<Value, AwsError>>,
    /// `ec2 create-tags`' answer, which names a host (D210).
    tags: RefCell<Result<Value, AwsError>>,
}

impl Default for FakeAws {
    fn default() -> Self {
        FakeAws {
            calls: RefCell::default(),
            deploy: RefCell::new(Ok(Value::Null)),
            stack: RefCell::new(json!({"Stacks": [{
                "StackStatus": "UPDATE_COMPLETE",
                "Outputs": [
                    {"OutputKey": "Other", "OutputValue": "x"},
                    {"OutputKey": "InstanceId", "OutputValue": ID}
                ],
                "Parameters": [
                    {"ParameterKey": "RootVolumeGiB", "ParameterValue": "8"},
                    {"ParameterKey": "InstanceType", "ParameterValue": STACK_TYPE}
                ]
            }]})),
            describe: RefCell::new(Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": STACK_TYPE,
                "State": {"Name": "running"},
                "LaunchTime": "2020-01-01T00:00:00+00:00"
            }]}]}))),
            send: RefCell::new(Ok(json!({"Command": {"CommandId": "c-0123"}}))),
            answer: RefCell::new("patched"),
            image: RefCell::new(Ok(json!({"Parameter": {"Value": "ami-0a0a0a0a"}}))),
            start: RefCell::new(Err(AwsError::Failed("unexpected call".into()))),
            events: RefCell::new(Err(AwsError::Failed("unexpected call".into()))),
            tags: RefCell::new(Ok(Value::Null)),
        }
    }
}

impl Aws for FakeAws {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        if let Some(reply) = boot_read(call) {
            return reply;
        }
        let output = match call.output {
            Output::Json => "json",
            Output::PassThrough => "pass",
            Output::Ignore => "ignore",
            Output::Checked => "checked",
        };
        self.calls.borrow_mut().push(format!(
            "{} {} [{output}] {}",
            call.service,
            call.operation,
            call.args.join(" | ")
        ));
        match (call.service, call.operation) {
            ("cloudformation", "deploy") => self.deploy.borrow().clone(),
            ("cloudformation", "describe-stacks") => Ok(self.stack.borrow().clone()),
            ("ec2", "describe-instances") => self.describe.borrow().clone(),
            ("ssm", "describe-instance-information") => {
                Ok(json!({"InstanceInformationList": [{"PingStatus": "Online"}]}))
            }
            ("ssm", "send-command") => self.send.borrow().clone(),
            ("ssm", "get-parameter") => self.image.borrow().clone(),
            ("ec2", "start-instances") => self.start.borrow().clone(),
            ("cloudformation", "describe-stack-events") => self.events.borrow().clone(),
            ("ec2", "create-tags") => self.tags.borrow().clone(),
            ("ec2", "describe-volumes") => Ok(json!({"Volumes": []})),
            ("ssm", "get-command-invocation") => Ok(json!({
                "Status": "Success",
                "StandardOutputContent": format!("{}\n", self.answer.borrow())
            })),
            _ => Err(AwsError::Failed("unexpected call".into())),
        }
    }
}

/// Records each ssh and scp as one line, `ssh <options> | <remote command>` or `scp <args>`, and
/// answers each with 0.
#[derive(Default)]
struct FakeRemote {
    calls: RefCell<Vec<String>>,
}

impl FakeRemote {
    fn answer(&self, line: String) -> Result<i32, Failure> {
        self.calls.borrow_mut().push(line);
        Ok(0)
    }

    fn lines(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Remote for FakeRemote {
    fn ssh(&self, options: &[&str], remote_command: Option<&str>) -> Result<i32, Failure> {
        self.answer(format!(
            "ssh {} | {}",
            options.join(" "),
            remote_command.unwrap_or("<none>")
        ))
    }
    fn scp(&self, args: &[&str]) -> Result<i32, Failure> {
        self.answer(format!("scp {}", args.join(" ")))
    }
}

/// A clock that never waits: a sleep moves its monotonic time on at once. Its wall clock is the
/// system's, so the fake box is running since long ago.
#[derive(Default)]
struct FakeClock {
    now: Cell<Duration>,
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.now.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d);
    }
}

/// One run's world: a throwaway home, a localswim checkout, a `go` stand-in, and what the CA
/// check and the push did.
pub(crate) struct World {
    dir: Scratch,
    pub(crate) ctx: Context,
    go: Option<PathBuf>,
    checkout: PathBuf,
    ca: Result<String, Failure>,
    pushed: RefCell<Vec<String>>,
    /// Each push as `<alias> <host name>`.
    pushes: RefCell<Vec<String>>,
    ca_checked: Cell<bool>,
    clock: FakeClock,
    /// From v1.06 (D162 Q3): the fingerprint's seams. `git` is the finder's answer, `None` by
    /// default, so a run whose `go` and checkout are there makes no fingerprint unless a test
    /// gives one; each output is what the stand-in `read_output` gives for its program, and
    /// `programs` every program it was asked to start, in order.
    git: Option<PathBuf>,
    head_out: Option<Vec<u8>>,
    status_out: Option<Vec<u8>>,
    go_version_out: Option<Vec<u8>>,
    operator: Result<String, String>,
    programs: RefCell<Vec<crate::ProgramRun>>,
}

/// The stand-in commit, `go version` and operator hash a [`World`] gives by default.
const HEAD: &str = "89abcdef0123456789abcdef0123456789abcdef";
const GO_VERSION: &str = "go version go1.23.4 linux/arm64";
const OPERATOR_HASH: &str = "abababababababababababababababababababababababababababababababab";
/// A CA fingerprint of the form `sync`'s CA check gives.
const GOOD_CA: &str = "SHA256:abcdefghijklmnopqrstuvwxyzABCDEFGHIJ+/01234";

impl World {
    pub(crate) fn new(name: &str) -> World {
        let dir = Scratch::new(name);
        let ctx = ctx_in(dir.path());
        std::fs::create_dir_all(&ctx.home).unwrap();
        // swimcoach's host is signed for as any host is (D128), with a CA made in the throwaway home, which
        // Windows alone can do. **The system folder MUST stay the throwaway one**: it holds no `ssh.exe`, so
        // no run here can start the machine's own, whatever step it reaches.
        if cfg!(windows) {
            make_ca(&ctx);
        }
        let checkout = dir.path().join("localswim");
        std::fs::create_dir_all(&checkout).unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(windows)]
        let go = Some(exit_stand_in(&bin, "go", 0));
        // On Unix `go` is a symbolic link to the system's `true`, which exits 0 as the stand-in
        // would: making it opens no file and starts no child. A child started on one test thread
        // holds a duplicate of another thread's descriptor, a held lock's included, until the
        // child's exec (#0402), so no World MAY start one to make its `go`. From v1.06 every
        // provisioning run asks for `go` at its start, for its fingerprint (D162 Q3, R2), so a
        // `go` made on that ask would start a child in every run's test.
        #[cfg(not(windows))]
        let go = Some(true_link(&bin.join("go")));
        World {
            dir,
            ctx,
            go,
            checkout,
            ca: Ok(FP.to_string()),
            pushed: RefCell::default(),
            pushes: RefCell::default(),
            ca_checked: Cell::new(false),
            clock: FakeClock::default(),
            git: None,
            head_out: Some(format!("{HEAD}\n").into_bytes()),
            status_out: Some(Vec::new()),
            go_version_out: Some(format!("{GO_VERSION}\n").into_bytes()),
            operator: Ok(OPERATOR_HASH.to_string()),
            programs: RefCell::default(),
        }
    }

    /// A world whose fingerprint can be made: a CA of its form and a `git` found.
    fn printable(mut self) -> World {
        self.ca = Ok(GOOD_CA.to_string());
        self.git = Some(self.dir.path().join("bin").join("git"));
        self
    }

    fn home(&self) -> &Path {
        &self.ctx.home
    }

    fn with_claude_md(self) -> World {
        let path = self.home().join(".claude").join("CLAUDE.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "# Notes\n").unwrap();
        self
    }

    fn with_deploy_files(self) -> World {
        let ssh = self.home().join(".ssh");
        std::fs::create_dir_all(&ssh).unwrap();
        std::fs::write(
            ssh.join("id_ed25519.pub"),
            "  ssh-ed25519 AAAAkey me@laptop\r\n",
        )
        .unwrap();
        let agentspace = self.home().join(".agentspace");
        std::fs::create_dir_all(&agentspace).unwrap();
        std::fs::write(
            agentspace.join("stack-parameters.json"),
            r#"{"version":0,"parameters":{"VpcId":"VPC_X","SubnetId":"SUBNET_Y"}}"#,
        )
        .unwrap();
        // swimcoach's deploys find its record (D128); a test that writes its own registry
        // replaces it.
        hold_swimcoach(self.home());
        self
    }

    pub(crate) fn run<T>(&self, f: impl FnOnce(&Seams) -> T) -> T {
        let ca_check = |_: &Context, _: &CaEnv| {
            self.ca_checked.set(true);
            self.ca.clone()
        };
        let find_go = || self.go.clone();
        let push = |_: &Context, _: &dyn Say, id: &str, alias: &str, host: &str| {
            self.pushed.borrow_mut().push(id.into());
            self.pushes.borrow_mut().push(format!("{alias} {host}"));
        };
        let find_git = || self.git.clone();
        let read_output = |run: &crate::ProgramRun| {
            self.programs.borrow_mut().push(run.clone());
            let args: Vec<String> = run
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            if args.iter().any(|a| a == "rev-parse") {
                self.head_out.clone()
            } else if args.iter().any(|a| a == "status") {
                self.status_out.clone()
            } else if args == ["version"] {
                self.go_version_out.clone()
            } else {
                None
            }
        };
        let operator_hash = || self.operator.clone();
        // The command's folder is left in place, so a test finds what the command sent.
        f(&Seams {
            clock: &self.clock,
            ca_check: &ca_check,
            find_go: &find_go,
            localswim_checkout: self.checkout.clone(),
            push: &push,
            folder: crate::folder::CommandFolder::new(),
            ssh_dir: Some(self.home().join(".ssh")),
            operator_dir: Some(self.operator_program()),
            find_git: &find_git,
            read_output: &read_output,
            operator_hash: &operator_hash,
        })
    }

    /// The running operator's folder, with the ProxyCommand's program the host's alias names.
    fn operator_program(&self) -> PathBuf {
        let dir = std::path::absolute(self.dir.path().join("operator-program")).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agentspace-ssh-proxy.exe"), "x").unwrap();
        dir
    }

    fn sync(&self, say: &FakeSay, aws: &FakeAws, remote: &FakeRemote) -> Result<(), Failure> {
        self.run(|seams| sync_using(&self.ctx, &CaEnv::default(), say, aws, remote, seams))
    }

    fn deploy(&self, say: &FakeSay, aws: &FakeAws, remote: &FakeRemote) -> Result<(), Failure> {
        self.run(|seams| deploy_using(&self.ctx, &CaEnv::default(), say, aws, remote, seams))
    }

    /// `%USERPROFILE%\.agentspace\operator`.
    fn operator_root(&self) -> PathBuf {
        std::path::absolute(self.home())
            .unwrap()
            .join(".agentspace")
            .join("operator")
    }

    /// The command's own folder under the operator's, `operator\<hex>\`: the one folder of a
    /// 32-hex-digit name that a run left (the seams here never remove it).
    #[cfg(windows)]
    fn operator(&self) -> PathBuf {
        let root = self.operator_root();
        let mut found: Vec<PathBuf> = std::fs::read_dir(&root)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| {
                        crate::folder::is_command_folder_name(&e.file_name().to_string_lossy())
                    })
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        assert!(found.len() <= 1, "A command makes one folder");
        found
            .pop()
            .unwrap_or_else(|| root.join("no-command-folder"))
    }

    /// `%USERPROFILE%\.agentspace\hosts.json`.
    fn registry(&self) -> PathBuf {
        std::path::absolute(self.home())
            .unwrap()
            .join(".agentspace")
            .join("hosts.json")
    }

    /// The retired instance-ID cache's path. Only the v0.06 deploy tests below still name it, and
    /// they are the deploy implementer's to move to the registry (`box_instance_id`,
    /// `seed_registry`).
    #[cfg(windows)]
    fn cache(&self) -> PathBuf {
        std::path::absolute(self.home())
            .unwrap()
            .join(".agentspace")
            .join("instance-id.json")
    }

    /// The instance ID swimcoach's record, the first, holds, or `None`.
    fn box_instance_id(&self) -> Option<String> {
        let home = std::path::absolute(self.home()).unwrap();
        let hosts = agentspace_hosts::read(&home).unwrap();
        hosts.hosts[0].instance_id.clone()
    }

    /// Writes the registry: swimcoach's record, with `box_id` for its instance ID, and `others`
    /// after it, as `(project, state, instance ID)`.
    fn seed_registry(&self, box_id: Option<&str>, others: &[(&str, agentspace_hosts::HostState)]) {
        let home = std::path::absolute(self.home()).unwrap();
        let mut hosts = swimcoach_hosts();
        hosts.hosts[0].instance_id = box_id.map(str::to_string);
        for (project, state) in others {
            hosts.hosts.push(agentspace_hosts::Host {
                last_success_at: None,
                full_run_at: None,
                fingerprint: None,
                platform: None,
                host: None,
                region: None,
                project: project.to_string(),
                stack: agentspace_hosts::stack_name(project),
                state: *state,
                instance_id: None,
                instance_type: None,
                last_attempt_at: None,
            });
        }
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &hosts, &held).unwrap();
    }
}

#[cfg(windows)]
const READY: &str = "progress: Ready: i-1234567890abcdef0";

#[test]
fn a_failed_ca_check_touches_nothing() {
    let mut w = World::new("sync-ca");
    // swimcoach's registry, as its host's sync finds it (D128); nothing changes it.
    hold_swimcoach(&w.ctx.home);
    let before = std::fs::read(w.registry()).unwrap();
    w.ca = Err(Failure {
        message: "agentspace: C:\\x does not exist; run ca.".into(),
        caller: CallerFailure::CouldNotReach,
    });
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    let failure = w.sync(&say, &aws, &remote).unwrap_err();
    assert_eq!(failure.message, "agentspace: C:\\x does not exist; run ca.");
    assert!(aws.calls.borrow().is_empty());
    assert!(remote.lines().is_empty());
    assert!(say.lines().is_empty());
    assert_eq!(std::fs::read(w.registry()).unwrap(), before);
}

#[cfg(windows)]
#[test]
fn a_failed_start_and_wait_reaches_no_host() {
    let w = World::new("sync-wait");
    let aws = FakeAws::default();
    *aws.describe.borrow_mut() = Err(AwsError::SignIn);
    let remote = FakeRemote::default();
    let failure = w.sync(&FakeSay::default(), &aws, &remote).unwrap_err();
    assert_eq!(failure.message, SIGN_IN_MESSAGE);
    assert!(remote.lines().is_empty());
    assert!(w.pushed.borrow().is_empty());
}

#[cfg(windows)]
#[test]
fn deploy_passes_its_arguments_in_order_then_refreshes_the_cache_and_syncs() {
    let w = World::new("deploy").with_deploy_files();
    w.seed_registry(Some("i-fedcba9876543210f"), &[]);
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    // Its sync gets as far as its own connections: this world has no ssh to start.
    let failure = w.deploy(&say, &aws, &remote).unwrap_err();
    assert!(
        failure
            .message
            .ends_with("ssh.exe is missing; install the Windows OpenSSH client.")
    );
    let template = w.operator().join("agentspace.yaml");
    let calls = aws.calls.borrow().clone();
    // The existence check first, as a host's (D111). The stack exists, so the host's deploy passes
    // no parameter of its own, as every host's update does (D128).
    assert_eq!(
        calls[0],
        "cloudformation describe-stacks [json] --stack-name | agentspace-host-swimcoach"
    );
    assert_eq!(
        calls[1],
        format!(
            "cloudformation deploy [pass] --stack-name | agentspace-host-swimcoach | --template-file | {} | \
             --capabilities | CAPABILITY_IAM | --no-fail-on-empty-changeset | --tags | \
             project=agentspace-host-swimcoach",
            template.display()
        )
    );
    assert_eq!(
        calls[2],
        "cloudformation describe-stacks [json] --stack-name | agentspace-host-swimcoach"
    );
    // The old cache was deleted, so sync read the new one and asked the stack nothing more.
    assert_eq!(
        calls[3],
        format!("ec2 describe-instances [json] --instance-ids | {ID}")
    );
    // After the machine read and before sync, the host is named in the console (D210): this home has no project list.
    assert_eq!(
        calls[4],
        "ec2 create-tags [checked] --resources | i-1234567890abcdef0 | --tags | Key=Name,Value=agentspace - project: swimcoach - Linux/arm64 - architect | Key=agentspace,Value=true"
    );
    assert!(calls[5].starts_with("ec2 describe-instances"));
    assert!(calls[6].starts_with("ec2 describe-instances"));
    assert_eq!(calls.len(), 7);
    assert!(std::fs::read(&template).unwrap() == crate::embedded::TEMPLATE);
    // swimcoach's record holds the ID the stack gave, and the retired cache is never written.
    assert_eq!(w.box_instance_id().as_deref(), Some(ID));
    assert!(!w.cache().exists());
    let lines = say.lines();
    assert_eq!(
        lines[0],
        "progress: Deploying stack 'agentspace-host-swimcoach' in us-east-2..."
    );
    assert_eq!(lines[1], "progress: Instance: i-1234567890abcdef0");
    assert_eq!(lines[2], READY);
    assert!(remote.lines().is_empty() && w.pushed.borrow().is_empty());
}

#[test]
fn deploys_aws_failures() {
    let cases = [
        (AwsError::SignIn, SIGN_IN_MESSAGE.to_string()),
        (
            AwsError::Failed("Waiter StackUpdateComplete failed".into()),
            "agentspace: Stack deploy failed; see the stack events in the console.".to_string(),
        ),
        (
            AwsError::CannotRun("agentspace: Could not run x.".into()),
            "agentspace: Could not run x.".to_string(),
        ),
    ];
    for (error, message) in cases {
        let w = World::new("deploy-aws").with_deploy_files();
        w.seed_registry(Some("i-fedcba9876543210f"), &[]);
        let aws = FakeAws::default();
        *aws.deploy.borrow_mut() = Err(error);
        let remote = FakeRemote::default();
        let failure = w.deploy(&FakeSay::default(), &aws, &remote).unwrap_err();
        assert_eq!(failure.message, message);
        // The existence check, then the deploy.
        assert_eq!(aws.calls.borrow().len(), 2);
        assert!(remote.lines().is_empty());
        assert!(!w.ca_checked.get());
        // A failed deploy leaves the record's instance ID alone.
        assert_eq!(w.box_instance_id().as_deref(), Some("i-fedcba9876543210f"));
    }
}

#[test]
fn a_stack_with_no_instance_id_output_leaves_no_cache() {
    let w = World::new("deploy-no-output").with_deploy_files();
    w.seed_registry(Some("i-fedcba9876543210f"), &[]);
    let aws = FakeAws::default();
    *aws.stack.borrow_mut() =
        json!({"Stacks": [{"StackStatus": "UPDATE_COMPLETE", "Outputs": []}]});
    let failure = w
        .deploy(&FakeSay::default(), &aws, &FakeRemote::default())
        .unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Stack 'agentspace-host-swimcoach' has no InstanceId output."
    );
    // The ID was removed before the read, and a failed read writes none.
    assert_eq!(w.box_instance_id(), None);
}

#[cfg(windows)]
#[test]
fn deploys_messages_go_through_say_so_quiet_quiets_its_sync_too() {
    // Every line deploy and its sync print is a progress line through the one Say, which -Quiet
    // suppresses; none is written anywhere else.
    let w = World::new("deploy-say").with_deploy_files();
    let say = FakeSay::default();
    let _ = w.deploy(&say, &FakeAws::default(), &FakeRemote::default());
    assert!(say.lines().iter().all(|l| l.starts_with("progress: ")));
    assert!(say.lines().contains(&READY.to_string()));
}

/// The operator's own seams, but for `go` and the localswim folder, which are this test's: a test
/// MUST NOT reach the real ones (operator.md, The test seam, "Not covered"). The finder says
/// whether it was asked.
fn with_the_operators_seams<T>(dir: &Scratch, run: impl FnOnce(&Seams) -> T) -> (T, bool) {
    let asked = Cell::new(false);
    let find_go = || {
        asked.set(true);
        None
    };
    let out = Seams::real_except_go(&find_go, dir.path().join("localswim"), run);
    (out, asked.get())
}

#[test]
fn the_operators_own_ca_check_runs_first_and_touches_nothing_when_it_fails() {
    // The real CA check, in a throwaway home whose system folder has no ssh-keygen.exe: `ca`'s
    // step 1 fails before any AWS call or connection.
    let dir = Scratch::new("own-seams-sync");
    let ctx = ctx_in(dir.path());
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    let (result, asked_for_go) = with_the_operators_seams(&dir, |seams| {
        sync_using(&ctx, &CaEnv::default(), &say, &aws, &remote, seams)
    });
    let failure = result.unwrap_err();
    if cfg!(windows) {
        let keygen = ctx
            .system_root
            .join("System32")
            .join("OpenSSH")
            .join("ssh-keygen.exe");
        assert_eq!(
            failure.message,
            format!(
                "agentspace: {} is missing; install the Windows OpenSSH client.",
                std::path::absolute(keygen).unwrap().display()
            )
        );
    }
    assert!(aws.calls.borrow().is_empty());
    assert!(remote.lines().is_empty());
    assert!(say.lines().is_empty());
    assert!(!asked_for_go);
}

/// The pinned `sync` and `deploy` build from operator.md's fixed folder (sync, step 7). The seams
/// are only made here: nothing is looked up, run, read or tested for.
#[test]
fn the_pinned_pair_names_the_specs_localswim_folder() {
    let folder = crate::with_real_seams(|seams| seams.localswim_checkout.clone());
    assert_eq!(folder, PathBuf::from(r"C:\Projects\localswim"));
}

/// Every `.rs` file under `dir`, with its text.
fn rust_files(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            out.push((path, text));
        }
    }
}

/// The lines of `text` that call a function named `name` by that bare name or through a path
/// (`name(`, `crate::name(`, `agentspace_sync::name(`), as `line number: text`. A method call
/// (`.name(`), a longer name (`do_name(`, `name_using(`) and the definition (`fn name(`) are not
/// calls of it, and a comment line is not code.
fn calls_of(name: &str, text: &str) -> Vec<String> {
    let call = format!("{name}(");
    let mut found = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let mut from = 0;
        while let Some(at) = line[from..].find(&call) {
            let at = from + at;
            let before = &line[..at];
            let part_of_a_longer_name = before
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let method = before.ends_with('.');
            let definition = before.trim_end().ends_with("fn");
            if !(part_of_a_longer_name || method || definition) {
                found.push(format!("{}: {}", n + 1, line.trim()));
                break;
            }
            from = at + call.len();
        }
    }
    found
}

/// **No test MAY call the pinned `sync` or `deploy` where a `go` could be found, and no test MAY
/// reach `C:\Projects\localswim`** (operator.md, The test seam, "Not covered"; architect,
/// 2026-11-19, for E0.06-T03-S02). This reads the crate's own source, and holds the tests to it:
/// - The pinned pair is called in two places only, the integration rig's guarded `do_pinned_sync`
///   and `do_pinned_deploy`, each right after the guard that refuses to run unless the process's
///   `PATH` is the rig's one empty folder. Every other test goes through `sync_using` or
///   `deploy_using`, with a `go` finder and a localswim folder of its own.
/// - The fixed folder is named as a path in `go.rs` alone, and outside the library in one
///   constant compare.
///
/// The scans are shown able to find a call and the folder by finding the ones that exist.
#[test]
fn no_test_calls_the_pinned_pair_but_the_rigs_guarded_two() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_files(&manifest.join("src"), &mut files);
    rust_files(&manifest.join("tests"), &mut files);
    files.sort();
    assert!(files.len() >= 12, "The scan found {} files", files.len());

    // The scan itself: it finds a path call and a bare call, and passes over the rest.
    let sample = "    crate::sink(a);\n    w.sink(a);\n    do_sink(a);\n    pub fn sink(\n    // sink(a)\n    sink(b);\n    sink_using(a);\n";
    assert_eq!(
        calls_of("sink", sample),
        vec!["1: crate::sink(a);", "6: sink(b);"]
    );

    let name_of = |path: &Path| {
        path.strip_prefix(manifest)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    };
    for pinned in ["sync", "deploy"] {
        let mut calls = Vec::new();
        for (path, text) in &files {
            for call in calls_of(pinned, text) {
                calls.push((name_of(path), call));
            }
        }
        assert_eq!(
            calls.len(),
            1,
            "The pinned {pinned} MUST be called only by the rig's guarded entry: {calls:?}"
        );
        let (file, call) = &calls[0];
        assert_eq!(file, "tests/common/mod.rs", "{call}");
        assert!(
            call.ends_with(&format!(
                "agentspace_sync::{pinned}(&ctx, &ca_env(), \"swimcoach\", say, &run, &run)"
            )),
            "{call}"
        );
    }

    // The entries pinned beside them in v0.07 use the same `go` finder and localswim folder, and
    // the rig has no guarded entry for them: no test MAY call one. A test goes through its hidden
    // `_using` twin. In the library's own files a bare name can be a module's helper, so a call
    // there is one through `crate::`.
    assert_eq!(
        calls_of("crate::sink", "    crate::sink(a);\n    sink(b);\n"),
        vec!["1: crate::sink(a);"]
    );
    for pinned in [
        "bootstrap",
        "provision",
        "sync_all",
        "deploy_with_instance_type",
    ] {
        for (path, text) in &files {
            let file = name_of(path);
            let calls = if file.starts_with("tests/") {
                calls_of(pinned, text)
            } else {
                calls_of(&format!("crate::{pinned}"), text)
            };
            assert!(
                calls.is_empty(),
                "No test MAY call the pinned {pinned}, which finds the real go: {file}: {calls:?}"
            );
        }
    }

    // The four entry points by host key (E0.12-T03-S03) take the real seams as the pinned pair
    // does, on every platform, a `linux/arm64` key included, and the rig has no guarded entry for
    // them: no test MAY call one, in any file, by any path or none. A test goes through its
    // `_keyed_using` twin. The scan finds such a call through a path, and passes over the twin.
    assert_eq!(
        calls_of(
            "sink_keyed",
            "    agentspace_sync::sink_keyed(&ctx, &ca, &key, s, a, r);\n    sink_keyed_using(x);\n    sink_keyed(y);\n"
        ),
        vec![
            "1: agentspace_sync::sink_keyed(&ctx, &ca, &key, s, a, r);",
            "3: sink_keyed(y);"
        ]
    );
    for keyed in [
        "sync_keyed",
        "deploy_keyed",
        "bootstrap_keyed",
        "provision_keyed",
    ] {
        for (path, text) in &files {
            let file = name_of(path);
            let calls = calls_of(keyed, text);
            assert!(
                calls.is_empty(),
                "No test MAY call {keyed}, which finds the real go: {file}: {calls:?}"
            );
        }
    }

    // Each guarded entry runs the guard first, and the guard holds the child to an empty PATH.
    let rig = &files
        .iter()
        .find(|(path, _)| name_of(path) == "tests/common/mod.rs")
        .unwrap()
        .1;
    for pinned in ["sync", "deploy"] {
        let entry = format!(
            "    pub fn do_pinned_{pinned}(&self, say: &RecSay) -> Result<(), Failure> {{\n        self.refuse_unless_no_go_can_be_found();\n"
        );
        let body = rig
            .split(&entry)
            .nth(1)
            .unwrap_or_else(|| panic!("do_pinned_{pinned} MUST start with the guard"));
        let body = body.split("\n    }\n").next().unwrap();
        assert!(
            body.contains(&format!("agentspace_sync::{pinned}(")),
            "do_pinned_{pinned} MUST hold the pinned call"
        );
    }
    let guard = rig
        .split("    fn refuse_unless_no_go_can_be_found(&self) {\n")
        .nth(1)
        .unwrap()
        .split("\n    }\n")
        .next()
        .unwrap();
    for needed in [
        "self.child",
        "std::env::var_os(\"PATH\")",
        "folders.len() == 1 && folders[0] == empty",
        "entries.next().is_none()",
        "holds_nothing",
    ] {
        assert!(guard.contains(needed), "The guard lost `{needed}`");
    }
    // The child's PATH is that one folder, whatever the rig's `go` is.
    assert!(rig.contains("let path = self.empty_path_folder();\n"));
    assert!(rig.contains("            .env(\"PATH\", &path)\n"));
    assert_eq!(rig.matches(".env(\"PATH\"").count(), 1);

    // The fixed folder, as a path in a string of its own, written either way: `go.rs`'s constant,
    // and this file's constant compare.
    let parts = ["C:", "Projects", "localswim"];
    let spellings = [
        format!("\"{}\"", parts.join("\\")),
        format!("\"{}\"", parts.join("\\\\")),
    ];
    let mut named = Vec::new();
    for (path, text) in &files {
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if !code.starts_with("//") && spellings.iter().any(|s| code.contains(s.as_str())) {
                named.push(format!("{}:{}", name_of(path), n + 1));
            }
        }
    }
    assert_eq!(named.len(), 2, "{named:?}");
    assert!(named[0].starts_with("src/go.rs:"), "{named:?}");
    assert!(named[1].starts_with("src/tests.rs:"), "{named:?}");
}

/// The library reads no environment variable but `PATH`, once, to find `go`,
/// `AGENTSPACE_SSH_DIR`, once, to find the ssh folder a host's operator alias goes in (operator.md,
/// Environment variables); every other value comes from the `Context`. The scan is proven able to
/// find a read by finding the ones that exist.
#[test]
fn the_library_reads_no_environment_variable_but_path_and_the_ssh_folder() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut reads = Vec::new();
    fn collect(folder: &Path, reads: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // The tests' own modules, and the folder of this one's.
            if name.ends_with("tests.rs") || name == "tests" {
                continue;
            }
            if path.is_dir() {
                collect(&path, reads);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // A module's own tests come after the library's code.
            let library = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
            for (n, line) in library.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                if line.contains("env::var") || line.contains("var_os(") {
                    reads.push(format!("{name}:{}: {}", n + 1, line.trim()));
                }
            }
        }
    }
    collect(&src, &mut reads);
    reads.sort();
    // The third is `provision`'s one look-up over the run's own environment, which the driver's
    // context is built from (operator.md, provision).
    assert_eq!(reads.len(), 3, "{reads:?}");
    assert!(
        reads
            .iter()
            .any(|r| r.contains("|name: &str| std::env::var_os(name)")),
        "{reads:?}"
    );
    assert!(
        reads.iter().any(|r| r.contains("var_os(\"PATH\")")),
        "{reads:?}"
    );
    assert!(
        reads
            .iter()
            .any(|r| r.contains("var_os(\"AGENTSPACE_SSH_DIR\")")),
        "{reads:?}"
    );
}

use agentspace_hosts::HostState;

impl World {
    fn sync_target(
        &self,
        project: &str,
        say: &FakeSay,
        aws: &FakeAws,
        remote: &FakeRemote,
    ) -> Result<(), Failure> {
        self.run(|seams| {
            crate::sync_target_using(
                &self.ctx,
                &CaEnv::default(),
                project,
                say,
                aws,
                remote,
                seams,
            )
        })
    }

    fn sync_all(&self, say: &FakeSay, aws: &FakeAws, remote: &FakeRemote) -> Result<(), Failure> {
        self.run(|seams| {
            crate::sync_all_using(&self.ctx, &CaEnv::default(), say, aws, remote, seams)
        })
    }
}

#[test]
fn a_project_with_no_record_fails_before_any_program_starts() {
    let w = World::new("sync-no-host");
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    let failure = w
        .sync_target("agentspace", &say, &aws, &remote)
        .unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Project 'agentspace' has no host; provision -Host agentspace makes one."
    );
    assert!(!w.ca_checked.get());
    assert!(aws.calls.borrow().is_empty() && remote.lines().is_empty());
    assert!(say.lines().is_empty());
}

#[test]
fn a_registry_that_is_not_valid_fails_sync_before_any_program_starts() {
    let w = World::new("sync-bad-registry");
    std::fs::create_dir_all(w.registry().parent().unwrap()).unwrap();
    std::fs::write(w.registry(), "not json").unwrap();
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    let failure = w.sync(&say, &aws, &remote).unwrap_err();
    assert!(
        failure
            .message
            .starts_with("agentspace: The host registry "),
        "{}",
        failure.message
    );
    assert!(!w.ca_checked.get());
    assert!(aws.calls.borrow().is_empty() && remote.lines().is_empty());
}

#[test]
fn sync_all_goes_on_past_a_failed_host_and_counts_the_failures() {
    let w = World::new("sync-all-fail");
    w.seed_registry(None, &[("agentspace", HostState::Failed)]);
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    let failure = w.sync_all(&say, &aws, &remote).unwrap_err();
    assert_eq!(failure.message, "agentspace: 1 of 2 hosts failed.");
    assert!(w.pushed.borrow().is_empty());
    assert_eq!(
        say.lines().last().unwrap(),
        "progress: Skipping: the host is failed; its next provisioning run syncs it."
    );
}

#[cfg(windows)]
#[test]
fn the_sign_in_message_ends_sync_all_at_once() {
    let w = World::new("sync-all-sign-in");
    w.seed_registry(None, &[("agentspace", HostState::Ready)]);
    let aws = FakeAws::default();
    *aws.describe.borrow_mut() = Err(AwsError::SignIn);
    let remote = FakeRemote::default();
    let failure = w.sync_all(&FakeSay::default(), &aws, &remote).unwrap_err();
    assert_eq!(failure.message, SIGN_IN_MESSAGE);
    assert!(remote.lines().is_empty());
}

/// A host's plan carries its own operator alias, which every ssh and scp goes through and which
/// the start-and-wait step's deadline names (D144 C1; the deadline's cases are below).
#[test]
fn a_hosts_plan_carries_its_own_alias() {
    let w = World::new("sync-hint");
    let places = crate::files::Places::new(&w.ctx);
    let hosts = swimcoach_hosts();
    let mut host = hosts.hosts[0].clone();
    let plan = crate::syncing::Plan::for_record(&places, &host);
    assert_eq!(plan.alias, "agentspace-host.swimcoach");
    host.project = "demo".into();
    host.stack = agentspace_hosts::stack_name("demo");
    let plan = crate::syncing::Plan::for_record(&places, &host);
    assert_eq!(plan.alias, "agentspace-host.demo");
}

/// The bare alias as an ssh host, built in pieces so that no source line holds it whole (D144 C1;
/// the bare-alias check of the scripts folder, check 2).
fn bare_ssh_host() -> String {
    format!("ssh {} ", "agentspace")
}

/// `ec2 describe-instances`' answer for an instance that is `pending`, which the start-and-wait
/// step waits on without starting it.
fn pending_instance() -> Result<Value, AwsError> {
    Ok(
        json!({"Reservations": [{"Instances": [{"InstanceId": ID, "InstanceType": STACK_TYPE, "State": {"Name": "pending"}}]}]}),
    )
}

/// `ec2 describe-instances`' answer for an instance that is stopped.
fn stopped_instance() -> Result<Value, AwsError> {
    Ok(
        json!({"Reservations": [{"Instances": [{"InstanceId": ID, "InstanceType": STACK_TYPE, "State": {"Name": "stopped"}}]}]}),
    )
}

/// The start-and-wait deadline's message for the instance [`ID`], naming `alias` and `log`.
fn start_deadline(alias: &str, log: &str) -> String {
    format!("agentspace: {ID} was not ready within 15 minutes; check: ssh {alias} {log}")
}

/// `bootstrap`'s step 1 running out its wait: the deadline names the host's own operator alias with
/// its platform's log command, on `linux/arm64` and off it, and never the bare `agentspace`
/// (operator.md, Starting a host and waiting for it, "At the deadline"; D144 C1). Nothing is run
/// on the host.
#[test]
fn bootstraps_deadline_names_the_hosts_own_alias_on_every_platform() {
    for (name, platform, alias, log) in [
        (
            "arm64",
            "linux/arm64",
            "agentspace-host.demo",
            "journalctl -u agentspace-patch",
        ),
        (
            "amd64",
            "linux/amd64",
            "agentspace-host.demo.linux-amd64",
            "journalctl -u agentspace-patch",
        ),
        (
            "windows",
            "windows/amd64",
            "agentspace-host.demo.windows-amd64",
            "cat C:/ProgramData/agentspace/patch.log",
        ),
    ] {
        let w = World::new(&format!("bootstrap-deadline-{name}"));
        let key = agentspace_hosts::HostKey::new("demo", platform);
        let home = std::path::absolute(w.home()).unwrap();
        let mut hosts = swimcoach_hosts();
        hosts.hosts.push(agentspace_hosts::Host::new(
            &key,
            agentspace_hosts::HostState::Ready,
        ));
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &hosts, &held).unwrap();
        drop(held);
        let aws = FakeAws::default();
        *aws.describe.borrow_mut() = pending_instance();
        *aws.answer.borrow_mut() = "pending";
        let remote = FakeRemote::default();
        let failure = w
            .run(|seams| {
                crate::bootstrap_keyed_using(
                    &w.ctx,
                    &CaEnv::default(),
                    &key,
                    &FakeSay::default(),
                    &aws,
                    &remote,
                    seams,
                )
            })
            .unwrap_err();
        assert_eq!(failure.message, start_deadline(alias, log), "{platform}");
        assert_eq!(failure.caller, CallerFailure::NotReady, "{platform}");
        assert!(!failure.message.contains(&bare_ssh_host()), "{platform}");
        assert_eq!(
            w.clock.now.get(),
            Duration::from_secs(15 * 60),
            "{platform}"
        );
        assert!(remote.lines().is_empty(), "{platform}");
    }
}

/// `sync`'s step 2 running out its wait: the deadline names swimcoach's own operator alias, and
/// never the bare `agentspace` (D144 C1). Rows 1 to 9 are not run.
#[cfg(windows)]
#[test]
fn syncs_deadline_names_the_hosts_own_alias() {
    let w = World::new("sync-start-deadline").with_claude_md();
    let (say, aws, remote) = (
        FakeSay::default(),
        FakeAws::default(),
        FakeRemote::default(),
    );
    *aws.describe.borrow_mut() = pending_instance();
    *aws.answer.borrow_mut() = "pending";
    let failure = w.sync(&say, &aws, &remote).unwrap_err();
    assert_eq!(
        failure.message,
        start_deadline(ALIAS, "journalctl -u agentspace-patch")
    );
    assert!(!failure.message.contains(&bare_ssh_host()));
    assert_eq!(w.clock.now.get(), Duration::from_secs(15 * 60));
    assert!(remote.lines().is_empty());
    assert!(w.pushed.borrow().is_empty());
}

/// `sync`'s step 2 itself running out its wait, off Windows too: the deadline names the plan's
/// own operator alias with its platform's log command, on `linux/arm64` and off it, and never the
/// bare `agentspace` (D144 C1). The step is called as `sync`'s part calls it, with the host's plan.
#[test]
fn syncs_start_step_deadline_names_the_plans_alias_on_every_platform() {
    let w = World::new("sync-start-step-deadline");
    let places = crate::files::Places::new(&w.ctx);
    for (platform, alias, log) in [
        (
            "linux/arm64",
            "agentspace-host.demo",
            "journalctl -u agentspace-patch",
        ),
        (
            "linux/amd64",
            "agentspace-host.demo.linux-amd64",
            "journalctl -u agentspace-patch",
        ),
        (
            "windows/amd64",
            "agentspace-host.demo.windows-amd64",
            "cat C:/ProgramData/agentspace/patch.log",
        ),
    ] {
        w.clock.now.set(Duration::ZERO);
        let key = agentspace_hosts::HostKey::new("demo", platform);
        let mut host = agentspace_hosts::Host::new(&key, agentspace_hosts::HostState::Ready);
        host.instance_id = Some(ID.to_string());
        let plan = crate::syncing::Plan::for_record(&places, &host);
        assert_eq!(plan.alias, alias, "{platform}");
        let aws = FakeAws::default();
        *aws.describe.borrow_mut() = pending_instance();
        *aws.answer.borrow_mut() = "pending";
        let failure = crate::syncing::start_step(
            &w.ctx,
            &plan,
            plan.platform().unwrap(),
            &aws,
            &FakeSay::default(),
            &w.clock,
        )
        .unwrap_err();
        assert_eq!(failure.message, start_deadline(alias, log), "{platform}");
        assert_eq!(failure.caller, CallerFailure::NotReady, "{platform}");
        assert!(!failure.message.contains(&bare_ssh_host()), "{platform}");
        assert_eq!(
            w.clock.now.get(),
            Duration::from_secs(15 * 60),
            "{platform}"
        );
    }
}

/// A host of another platform is reached over its own alias, by its host name (operator.md, From
/// the command line; The platform seam). Its deadline's hint is
/// `bootstraps_deadline_names_the_hosts_own_alias_on_every_platform`'s.
#[test]
fn a_hosts_plan_is_its_platforms() {
    let w = World::new("sync-hint-platform");
    let places = crate::files::Places::new(&w.ctx);
    for (platform, alias) in [
        ("linux/amd64", "agentspace-host.demo.linux-amd64"),
        ("windows/amd64", "agentspace-host.demo.windows-amd64"),
    ] {
        let key = agentspace_hosts::HostKey::new("demo", platform);
        let host = agentspace_hosts::Host::new(&key, agentspace_hosts::HostState::Ready);
        let plan = crate::syncing::Plan::for_record(&places, &host);
        assert_eq!(plan.alias, alias);
        assert_eq!(plan.platform().unwrap().platform(), platform);
    }
    // swimcoach's linux/amd64 host is a host of its own.
    let key = agentspace_hosts::HostKey::new("swimcoach", "linux/amd64");
    let host = agentspace_hosts::Host::new(&key, agentspace_hosts::HostState::Ready);
    let plan = crate::syncing::Plan::for_record(&places, &host);
    assert_eq!(plan.alias, "agentspace-host.swimcoach.linux-amd64");
    // A record of a platform with no seam is refused when its part runs.
    let key = agentspace_hosts::HostKey::new("demo", "windows/arm64");
    let host = agentspace_hosts::Host::new(&key, agentspace_hosts::HostState::Ready);
    let plan = crate::syncing::Plan::for_record(&places, &host);
    assert_eq!(
        plan.platform().err().map(|f| f.message),
        Some(
            "agentspace: Platform 'windows/arm64' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64."
                .to_string()
        )
    );
}

#[test]
fn the_commands_folder_is_removed_as_the_command_ends() {
    let dir = Scratch::new("folder-removed");
    let ctx = ctx_in(dir.path());
    let places = crate::files::Places::new(&ctx);
    let made = with_the_operators_seams(&dir, |seams| seams.folder.path(&places).unwrap()).0;
    assert!(!made.exists());
    assert!(places.operator.is_dir());
}

/// The deploy and provision implementer's tests: `deploy -Host`'s stack steps and the
/// provisioning run's records and log, through the fakes above.
mod host_deploy_and_provision {
    use super::*;
    use agentspace_hosts::HostState;

    /// While the stack waits: the look at the machine, and a rollback that is gone on with (D252 A6, A7).
    mod stack_waits;

    /// Answers `describe-stacks` of a host's stack from a queue, first to last, and every other call as
    /// [`FakeAws`] does; records each call as one line.
    ///
    /// **What the region's hosts share is answered once a creation**, by `shared`, no such stack unless a
    /// test says so: a second read of it with no image read before it fails the test.
    struct ScriptedAws {
        stacks: RefCell<Vec<Result<Value, AwsError>>>,
        shared: RefCell<Result<Value, AwsError>>,
        may_read_shared: Cell<bool>,
        deploy: Result<Value, AwsError>,
        inner: FakeAws,
    }

    impl ScriptedAws {
        fn new(stacks: Vec<Result<Value, AwsError>>) -> ScriptedAws {
            ScriptedAws {
                stacks: RefCell::new(stacks),
                shared: RefCell::new(missing()),
                may_read_shared: Cell::new(false),
                deploy: Ok(Value::Null),
                inner: FakeAws::default(),
            }
        }

        fn calls(&self) -> Vec<String> {
            self.inner.calls.borrow().clone()
        }
    }

    impl Aws for ScriptedAws {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if let Some(reply) = crate::tests::boot_read(call) {
                return reply;
            }
            let answer = self.inner.call(call);
            match (call.service, call.operation) {
                ("cloudformation", "describe-stacks") if call.args[1] == "agentspace-shared" => {
                    assert!(
                        self.may_read_shared.replace(false),
                        "What is shared is read once, right after the image"
                    );
                    self.shared.borrow().clone()
                }
                ("cloudformation", "describe-stacks") => {
                    let mut stacks = self.stacks.borrow_mut();
                    if stacks.is_empty() {
                        answer
                    } else {
                        stacks.remove(0)
                    }
                }
                ("cloudformation", "deploy") => self.deploy.clone(),
                ("ssm", "get-parameter") => {
                    self.may_read_shared.set(true);
                    answer
                }
                _ => answer,
            }
        }
    }

    /// The read of what the region's hosts share, as [`FakeAws`] records it.
    const SHARED_READ: &str =
        "cloudformation describe-stacks [json] --stack-name | agentspace-shared";

    const PROJECT: &str = "example";
    const STACK: &str = "agentspace-host-example";

    /// The naming call for the original Arm host as [`FakeAws`] records it.
    /// The hostname comes from the key even with no project list (D259 H8).
    const TAGGED: &str = "ec2 create-tags [checked] --resources | i-1234567890abcdef0 | --tags | Key=Name,Value=agentspace - project: example - Linux/arm64 - architect | Key=agentspace,Value=true";
    const TAGGED_WIN: &str = "ec2 create-tags [checked] --resources | i-1234567890abcdef0 | --tags | Key=Name,Value=agentspace - project: example - Win/amd64 - gpu-desktop | Key=agentspace,Value=true";

    fn missing() -> Result<Value, AwsError> {
        Err(AwsError::Failed(
            "An error occurred (ValidationError): Stack with id x does not exist".into(),
        ))
    }

    fn status(s: &str) -> Result<Value, AwsError> {
        Ok(json!({"Stacks": [{"StackStatus": s}]}))
    }

    fn outputs() -> Result<Value, AwsError> {
        Ok(json!({"Stacks": [{
            "Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}],
            "Parameters": [{"ParameterKey": "InstanceType", "ParameterValue": STACK_TYPE}]
        }]}))
    }

    fn home(w: &World) -> PathBuf {
        std::path::absolute(w.home()).unwrap()
    }

    fn with_ca(w: World) -> World {
        let ca = w.home().join(".agentspace").join("ca");
        std::fs::create_dir_all(&ca).unwrap();
        std::fs::write(
            ca.join("agentspace_ca.pub"),
            "ssh-ed25519 AAAAcakey agentspace-ca NAME 2026-11-20\r\n",
        )
        .unwrap();
        w
    }

    fn record(w: &World, project: &str) -> agentspace_hosts::Host {
        let hosts = agentspace_hosts::read(&home(w)).unwrap();
        agentspace_hosts::host_for(&hosts, project).unwrap().clone()
    }

    fn host_stack(
        w: &World,
        aws: &ScriptedAws,
        instance_type: Option<&str>,
    ) -> Result<String, Failure> {
        w.run(|seams| {
            crate::deploy::host_stack(
                &w.ctx,
                &CaEnv::default(),
                PROJECT,
                instance_type,
                &FakeSay::default(),
                aws,
                seams,
            )
        })
    }

    #[test]
    fn a_missing_stack_is_created_with_the_creation_parameters_alone() {
        let w = with_ca(World::new("host-create").with_deploy_files());
        // The file's InstanceType never reaches a new host (D67).
        std::fs::write(
            w.home().join(".agentspace").join("stack-parameters.json"),
            r#"{"version":0,"parameters":{"VpcId":"VPC_X","InstanceType":"m9g.4xlarge","SubnetId":"SUBNET_Y"}}"#,
        )
        .unwrap();
        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
        let aws = ScriptedAws::new(vec![missing(), outputs()]);
        assert_eq!(host_stack(&w, &aws, None).unwrap(), ID);
        let calls = aws.calls();
        assert_eq!(
            calls[0],
            format!("cloudformation describe-stacks [json] --stack-name | {STACK}")
        );
        // `linux/arm64`'s image, read once (D111).
        assert_eq!(
            calls[1],
            format!("ssm get-parameter [json] --name | {ARM64_PARAMETER}")
        );
        assert_eq!(calls[2], SHARED_READ);
        assert!(calls[3].starts_with(&format!(
            "cloudformation deploy [pass] --stack-name | {STACK} | --template-file | "
        )));
        assert!(calls[3].ends_with(&format!(
            "--capabilities | CAPABILITY_IAM | --no-fail-on-empty-changeset | --tags | \
             project={STACK} | --parameter-overrides | SshPublicKey=ssh-ed25519 AAAAkey me@laptop | \
             SubnetId=SUBNET_Y | VpcId=VPC_X | HostName={STACK} | CaPublicKey=ssh-ed25519 AAAAcakey | \
             ImageId=ami-0a0a0a0a"
        )));
        assert!(!calls[3].contains("InstanceType") && !calls[3].contains("NAME"));
        assert_eq!(
            calls[5..],
            [
                format!("ec2 describe-instances [json] --instance-ids | {ID}").as_str(),
                TAGGED
            ]
        );
        assert!(w.ca_checked.get());
        let r = record(&w, PROJECT);
        assert_eq!(r.instance_id.as_deref(), Some(ID));
        assert_eq!(r.state, HostState::Creating, "deploy never sets a state");
    }

    /// An update passes `InstanceType` alone and no `RootVolumeGiB`, ever (D132, pin P2).
    /// (plant ds03-update-default)
    #[test]
    fn instance_type_comes_last_on_a_create_and_alone_on_an_update() {
        let w = with_ca(World::new("host-sized").with_deploy_files());
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let aws = ScriptedAws::new(vec![status("REVIEW_IN_PROGRESS"), outputs()]);
        host_stack(&w, &aws, Some("m9g.2xlarge")).unwrap();
        assert!(aws.calls()[3].ends_with(
            "CaPublicKey=ssh-ed25519 AAAAcakey | ImageId=ami-0a0a0a0a | InstanceType=m9g.2xlarge"
        ));
        let aws = ScriptedAws::new(vec![status("UPDATE_ROLLBACK_COMPLETE"), outputs()]);
        host_stack(&w, &aws, Some("m9g.2xlarge")).unwrap();
        assert!(aws.calls()[1].ends_with(&format!(
            "--tags | project={STACK} | --parameter-overrides | InstanceType=m9g.2xlarge"
        )));
    }

    /// `linux/arm64`'s public image parameter, which every `linux/arm64` host's creating deploy
    /// reads (D111).
    const ARM64_PARAMETER: &str = "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id";

    /// Seeds swimcoach's record and `PROJECT`'s host on `platform`, `creating`.
    fn seed_on(w: &World, platform: &str) -> agentspace_hosts::HostKey {
        let key = agentspace_hosts::HostKey::new(PROJECT, platform);
        let home = home(w);
        let mut hosts = swimcoach_hosts();
        hosts
            .hosts
            .push(agentspace_hosts::Host::new(&key, HostState::Creating));
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &hosts, &held).unwrap();
        key
    }

    fn keyed_stack(
        w: &World,
        aws: &ScriptedAws,
        key: &agentspace_hosts::HostKey,
        instance_type: Option<&str>,
        say: &FakeSay,
    ) -> Result<String, Failure> {
        let platform = agentspace_platforms::for_platform(&key.platform).unwrap();
        w.run(|seams| {
            crate::deploy::host_stack_keyed(
                &w.ctx,
                &CaEnv::default(),
                key,
                platform,
                instance_type,
                say,
                aws,
                seams,
            )
        })
    }

    #[test]
    fn named_host_deploy_creates_and_resizes_only_its_stack() {
        use agentspace_hosts::{Host, HostKey, host_for_keyed, lock, read, write};

        for (platform, bigger) in [
            ("linux/arm64", "m9g.2xlarge"),
            ("linux/amd64", "m8a.2xlarge"),
            ("windows/amd64", "m8a.8xlarge"),
        ] {
            let w = with_ca(World::new("named-host-deploy").with_deploy_files());
            let sibling = seed_on(&w, platform);
            let key = HostKey::named(PROJECT, platform, "build");
            let home = home(&w);
            let held = lock(&home).unwrap();
            let mut hosts = read(&home).unwrap();
            hosts.hosts.push(Host::new(&key, HostState::Creating));
            write(&home, &hosts, &held).unwrap();
            drop(held);
            let stack = key.stack_name();
            let check = format!("cloudformation describe-stacks [json] --stack-name | {stack}");
            for (before, size) in [(missing(), None), (status("UPDATE_COMPLETE"), Some(bigger))] {
                let mut answer = outputs().unwrap();
                answer["Stacks"][0]["Parameters"][0]["ParameterValue"] =
                    json!(size.unwrap_or(STACK_TYPE));
                let aws = ScriptedAws::new(vec![before, Ok(answer)]);
                aws.inner.describe.borrow_mut().as_mut().unwrap()["Reservations"][0]["Instances"]
                    [0]["InstanceType"] = json!(size.unwrap_or(STACK_TYPE));
                let instance = keyed_stack(&w, &aws, &key, size, &FakeSay::default()).unwrap();
                assert!(instance == ID);
                let calls = aws.calls();
                assert_eq!(calls.iter().filter(|line| **line == check).count(), 2);
                let deploy = calls
                    .iter()
                    .find(|line| line.starts_with("cloudformation deploy "))
                    .unwrap();
                assert!(deploy.contains(&format!("--stack-name | {stack} |")));
                assert!(deploy.contains(&format!("--tags | project={stack} |")));
                if let Some(size) = size {
                    assert!(deploy.ends_with(&format!("InstanceType={size}")));
                } else {
                    assert!(deploy.contains(&format!("HostName={stack} |")));
                }
                let after = read(&home).unwrap();
                assert!(host_for_keyed(&after, &sibling) == host_for_keyed(&hosts, &sibling));
                let selected = host_for_keyed(&after, &key).unwrap();
                assert!(selected.instance_id.as_deref() == Some(ID));
                if let Some(size) = size {
                    assert!(selected.instance_type.as_deref() == Some(size));
                }
            }
        }
    }

    /// A stack `deploy` creates on `linux/amd64` or `windows/amd64` reads the platform's image once,
    /// after the existence check and the CA's, and before any call that changes anything, and
    /// passes `ImageId=<image>` after `CaPublicKey`, the platform's other creation parameters in
    /// order, then `InstanceType` last (operator.md, deploy, step 3; The platform seam). The image
    /// ID is in no line `deploy` prints. Its update passes no `RootVolumeGiB` either (D132, pin P2).
    /// (plants ds03-update-default, wd1-win-root-64, wd2-win-root-default)
    #[test]
    fn a_new_stack_on_another_platform_gets_its_image_parameters_and_type() {
        for (platform, parameter, stack, extras, [new, sized]) in [
            (
                "linux/amd64",
                "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id",
                "agentspace-linux-amd64-host-example",
                "",
                ["m8a.xlarge", "m8a.2xlarge"],
            ),
            (
                "windows/amd64",
                "/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base",
                "agentspace-windows-amd64-host-example",
                " | RootVolumeGiB=100 | HostOs=windows",
                ["m8a.4xlarge", "m8a.8xlarge"],
            ),
        ] {
            let w = with_ca(World::new("host-create-platform").with_deploy_files());
            let key = seed_on(&w, platform);
            let aws = ScriptedAws::new(vec![missing(), outputs()]);
            let say = FakeSay::default();
            assert_eq!(keyed_stack(&w, &aws, &key, None, &say).unwrap(), ID);
            let calls = aws.calls();
            assert_eq!(
                calls[0],
                format!("cloudformation describe-stacks [json] --stack-name | {stack}")
            );
            assert_eq!(
                calls[1],
                format!("ssm get-parameter [json] --name | {parameter}")
            );
            assert_eq!(calls[2], SHARED_READ);
            assert!(calls[3].ends_with(&format!(
                "--tags | project={stack} | --parameter-overrides | SshPublicKey=ssh-ed25519 AAAAkey me@laptop | \
                 SubnetId=SUBNET_Y | VpcId=VPC_X | HostName={stack} | CaPublicKey=ssh-ed25519 AAAAcakey | \
                 ImageId=ami-0a0a0a0a{extras} | InstanceType={new}"
            )), "{}", calls[3]);
            let expected = if platform == "linux/amd64" {
                TAGGED.replace("Linux/arm64 - architect", "Linux/amd64 - architect-amd64")
            } else {
                TAGGED_WIN.to_owned()
            };
            assert_eq!(
                calls[5..],
                [
                    format!("ec2 describe-instances [json] --instance-ids | {ID}"),
                    expected
                ]
            );
            assert!(
                say.lines().iter().all(|l| !l.contains("ami-")),
                "{:?}",
                say.lines()
            );

            // `-InstanceType` takes the type's place, last.
            let w = with_ca(World::new("host-create-platform-sized").with_deploy_files());
            let key = seed_on(&w, platform);
            let aws = ScriptedAws::new(vec![missing(), outputs()]);
            keyed_stack(&w, &aws, &key, Some(sized), &FakeSay::default()).unwrap();
            assert!(aws.calls()[3].ends_with(&format!(
                "ImageId=ami-0a0a0a0a{extras} | InstanceType={sized}"
            )));

            // An update passes no image, no platform parameter and no platform type.
            let w = World::new("host-update-platform");
            let key = seed_on(&w, platform);
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            keyed_stack(&w, &aws, &key, None, &FakeSay::default()).unwrap();
            let calls = aws.calls();
            assert!(calls.iter().all(|c| !c.contains("get-parameter")));
            assert!(
                calls[1].ends_with(&format!("--tags | project={stack}")),
                "{}",
                calls[1]
            );
        }
    }

    /// A Windows host that exists keeps its `C:`: its update passes no `RootVolumeGiB`, with a type or
    /// without one, though a new host's is 100 GiB (D132, pin P2; D206 E1; #0593).
    /// (plant ds03-update-default)
    #[test]
    fn a_windows_update_passes_no_root_volume() {
        for (instance_type, overrides) in [
            (None, ""),
            (
                Some("m8a.8xlarge"),
                " | --parameter-overrides | InstanceType=m8a.8xlarge",
            ),
        ] {
            let w = World::new("host-update-windows-root");
            let key = seed_on(&w, "windows/amd64");
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            keyed_stack(&w, &aws, &key, instance_type, &FakeSay::default()).unwrap();
            let calls = aws.calls();
            assert!(calls[1].starts_with("cloudformation deploy "), "{calls:?}");
            assert!(
                calls.iter().all(|c| !c.contains("RootVolumeGiB")),
                "{calls:?}"
            );
            assert!(
                calls[1].ends_with(&format!(
                    "--tags | project=agentspace-windows-amd64-host-example{overrides}"
                )),
                "{}",
                calls[1]
            );
        }
    }

    /// A failed or malformed image read fails `deploy` before any call that changes anything, with
    /// AWS's failure or the "no Parameter.Value" message, which holds nothing of the answer.
    #[test]
    fn an_image_that_cannot_be_read_fails_before_any_change() {
        for (answer, message) in [
            (
                Ok(json!({"Parameter": {"Value": "ami-0A0A0A0A"}})),
                "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.",
            ),
            (
                Ok(json!({"Parameter": {"Value": "ami-0a0a0a0a\n"}})),
                "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.",
            ),
            (
                Ok(json!({"Parameter": {}})),
                "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.",
            ),
            (Err(AwsError::SignIn), SIGN_IN_MESSAGE),
            (
                Err(AwsError::Failed("ParameterNotFound".into())),
                "agentspace: ParameterNotFound",
            ),
        ] {
            let w = with_ca(World::new("host-image-bad").with_deploy_files());
            let key = seed_on(&w, "linux/amd64");
            let aws = ScriptedAws::new(vec![missing(), outputs()]);
            *aws.inner.image.borrow_mut() = answer;
            let failure =
                keyed_stack(&w, &aws, &key, Some("m8a.large"), &FakeSay::default()).unwrap_err();
            assert_eq!(failure.message, message);
            assert!(!failure.message.contains("0A0A"));
            let calls = aws.calls();
            assert_eq!(calls.len(), 2, "{calls:?}");
            assert!(calls[1].starts_with("ssm get-parameter"));
        }
    }

    /// A record of another platform never stands in for a project's host: the `linux/arm64`
    /// record of `PROJECT` alone gives `linux/amd64`'s deploy the "has no host" message.
    #[test]
    fn another_platforms_host_with_no_record_has_no_host() {
        let w = World::new("host-no-amd64");
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let key = agentspace_hosts::HostKey::new(PROJECT, "linux/amd64");
        let aws = ScriptedAws::new(vec![]);
        assert_eq!(
            keyed_stack(&w, &aws, &key, None, &FakeSay::default())
                .unwrap_err()
                .message,
            "agentspace: Project 'example.linux-amd64' has no host; provision -Host example -Platform linux/amd64 makes one."
        );
        assert!(aws.calls().is_empty());
    }

    /// An update passes no `RootVolumeGiB`, ever (D132, pin P2). (plant ds03-update-default)
    #[test]
    fn an_existing_stack_is_updated_with_no_parameter_and_reads_no_file() {
        // No public key, no parameters file and no CA: an update reads none of them.
        let w = World::new("host-update");
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let aws = ScriptedAws::new(vec![status("CREATE_COMPLETE"), outputs()]);
        host_stack(&w, &aws, None).unwrap();
        assert!(aws.calls()[1].ends_with(&format!("--tags | project={STACK}")));
        assert!(!w.ca_checked.get());
        assert_eq!(record(&w, PROJECT).instance_id.as_deref(), Some(ID));
    }

    // ---- v1.11: a creation's subnet, and none for an update (D183 Z3, Z4) ----------------------

    /// Whether `call` is one of the zone choice's two reads.
    fn is_zone_read(call: &str) -> bool {
        call.starts_with("ec2 describe-instance-type-offerings ")
            || call.starts_with("ec2 describe-instances [json] --filters ")
    }

    /// Z4: an update is given no `SubnetId` and no `VpcId`, with a type or without one, however the
    /// parameters file reads, and makes neither zone read.
    #[test]
    fn an_update_passes_no_subnet_and_makes_no_zone_read() {
        let w = with_ca(World::new("zone-update").with_deploy_files());
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        for instance_type in [None, Some("m9g.2xlarge")] {
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            host_stack(&w, &aws, instance_type).unwrap();
            let calls = aws.calls();
            let deploy = calls
                .iter()
                .find(|c| c.starts_with("cloudformation deploy "))
                .expect("an update deploys");
            assert!(
                !deploy.contains("SubnetId") && !deploy.contains("VpcId"),
                "{instance_type:?}"
            );
            assert!(!calls.iter().any(|c| is_zone_read(c)), "{instance_type:?}");
        }
    }

    /// Z3: with no network listed for the region (none is, until v1.11's regions are wired), a
    /// creation takes the file's pair, at the same point as before v1.11, and makes neither zone read.
    #[test]
    fn a_creation_with_no_network_takes_the_files_pair_and_makes_no_zone_read() {
        let w = with_ca(World::new("zone-create").with_deploy_files());
        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
        for instance_type in [
            None,
            Some("m9g.4xlarge"),
            Some("m9g.8xlarge"),
            Some("m9g.16xlarge"),
        ] {
            let aws = ScriptedAws::new(vec![missing(), outputs()]);
            host_stack(&w, &aws, instance_type).unwrap();
            let calls = aws.calls();
            assert!(!calls.iter().any(|c| is_zone_read(c)), "{calls:?}");
            assert!(
                calls[3].contains(" | SubnetId=SUBNET_Y | VpcId=VPC_X | "),
                "{instance_type:?}"
            );
            assert_eq!(
                calls[5..],
                [
                    format!("ec2 describe-instances [json] --instance-ids | {ID}").as_str(),
                    TAGGED
                ],
                "{instance_type:?}"
            );
        }
    }

    /// v1.11's regions in a creating deploy (D183 R1, R2, R7, Z1 to Z4; the architect's rulings A,
    /// D and R7, 2026-12-18): the current region a creation reads from `regions.json`, names in each
    /// of its calls and writes into the record before `cloudformation deploy`; the refusal of a
    /// region with no network; and a provisioning run's answer when no zone offers its type. Every
    /// ID is made up, in AWS's shape, with the test marker `0a0a` or `0b0b`.
    mod regions {
        use super::*;
        use agentspace_state::{Network, Regions, Subnet, regions_path, write_regions};

        const VPC_1: &str = "vpc-0a0a0a0a0a0a0a0a1";
        const SUBNET_1A: &str = "subnet-0b0b0b0b0b0b0b0a1";
        const SUBNET_1B: &str = "subnet-0b0b0b0b0b0b0b0b1";
        const VPC_2: &str = "vpc-0a0a0a0a0a0a0a0a2";
        const SUBNET_2A: &str = "subnet-0b0b0b0b0b0b0b0a2";
        const SUBNET_2B: &str = "subnet-0b0b0b0b0b0b0b0b2";
        const SUBNET_2C: &str = "subnet-0b0b0b0b0b0b0b0c2";

        /// `linux/arm64`'s ladder (driver.md, Sizes and instance types): each plain size's type, then those with
        /// more memory (D217 M1, M2).
        const LADDER: [&str; 18] = [
            "c9g.large",
            "c9g.xlarge",
            "c9g.2xlarge",
            "c9g.4xlarge",
            "c9g.8xlarge",
            "c9g.16xlarge",
            "m9g.large",
            "m9g.xlarge",
            "m9g.2xlarge",
            "m9g.4xlarge",
            "m9g.8xlarge",
            "m9g.16xlarge",
            "r9g.large",
            "r9g.xlarge",
            "r9g.2xlarge",
            "r9g.4xlarge",
            "r9g.8xlarge",
            "r9g.16xlarge",
        ];

        fn network(region: &str, vpc: &str, subnets: &[(&str, &str)]) -> Network {
            Network {
                region: region.to_string(),
                vpc: vpc.to_string(),
                subnets: subnets
                    .iter()
                    .map(|(zone, subnet)| Subnet {
                        zone: zone.to_string(),
                        subnet: subnet.to_string(),
                    })
                    .collect(),
            }
        }

        fn east_1() -> Network {
            network(
                "us-east-1",
                VPC_1,
                &[("us-east-1a", SUBNET_1A), ("us-east-1b", SUBNET_1B)],
            )
        }

        fn east_2() -> Network {
            network(
                "us-east-2",
                VPC_2,
                &[
                    ("us-east-2a", SUBNET_2A),
                    ("us-east-2b", SUBNET_2B),
                    ("us-east-2c", SUBNET_2C),
                ],
            )
        }

        /// Writes the throwaway home's `regions.json` through its one writer.
        fn set_regions(w: &World, current: &str, networks: Vec<Network>) {
            let regions = Regions {
                current: current.to_string(),
                networks,
            };
            write_regions(&home(w), &regions).unwrap();
        }

        /// The offerings answer: each of `types` in each of `zones`.
        fn offerings(types: &[&str], zones: &[&str]) -> Value {
            let mut out = Vec::new();
            for z in zones {
                for t in types {
                    out.push(json!({"InstanceType": t, "LocationType": "availability-zone", "Location": z}));
                }
            }
            json!({ "InstanceTypeOfferings": out })
        }

        /// The count's answer: one agentspace instance in each zone of `zones`.
        fn counted(zones: &[&str]) -> Value {
            json!({"Reservations": [{"Instances": zones
                .iter()
                .map(|z| json!({"Placement": {"AvailabilityZone": z}}))
                .collect::<Vec<_>>()}]})
        }

        /// Answers the two zone reads from its own answers and every other call as [`ScriptedAws`]
        /// does, which records each; records each call's region as `<service> <operation>
        /// <region>`; and at `cloudformation deploy` reads the registry, as a person would at that
        /// moment, for the `region` of `PROJECT`'s record.
        struct Zoned {
            inner: ScriptedAws,
            home: PathBuf,
            offerings: Value,
            counted: Value,
            regions: RefCell<Vec<String>>,
            at_deploy: RefCell<Vec<Option<String>>>,
        }

        impl Zoned {
            fn new(w: &World, stacks: Vec<Result<Value, AwsError>>, offerings: Value) -> Zoned {
                Zoned {
                    inner: ScriptedAws::new(stacks),
                    home: home(w),
                    offerings,
                    counted: counted(&["us-east-1a"]),
                    regions: RefCell::default(),
                    at_deploy: RefCell::default(),
                }
            }

            fn regions(&self) -> Vec<String> {
                self.regions.borrow().clone()
            }
        }

        impl Aws for Zoned {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                self.regions.borrow_mut().push(format!(
                    "{} {} {}",
                    call.service, call.operation, call.region
                ));
                let answer = self.inner.call(call);
                match (call.service, call.operation) {
                    ("ec2", "describe-instance-type-offerings") => Ok(self.offerings.clone()),
                    // Z1's count, by its filters; step 5's reads of the instance, by its ID, are
                    // answered as [`ScriptedAws`] answers them.
                    ("ec2", "describe-instances") if call.args.first() == Some(&"--filters") => {
                        Ok(self.counted.clone())
                    }
                    ("cloudformation", "deploy") => {
                        let hosts = agentspace_hosts::read(&self.home).unwrap();
                        let record = agentspace_hosts::host_for(&hosts, PROJECT).unwrap();
                        self.at_deploy.borrow_mut().push(record.region.clone());
                        answer
                    }
                    _ => answer,
                }
            }
        }

        fn deploy_of(w: &World, aws: &Zoned, say: &FakeSay) -> Result<String, Failure> {
            w.run(|seams| {
                crate::deploy::host_stack(&w.ctx, &CaEnv::default(), PROJECT, None, say, aws, seams)
            })
        }

        fn set_record_region(w: &World, region: Option<&str>) {
            let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
            crate::deploy::change_record(&home(w), &key, |r| {
                r.region = region.map(str::to_string);
                true
            })
            .unwrap();
        }

        fn hosts_text(w: &World) -> String {
            std::fs::read_to_string(agentspace_hosts::hosts_path(&home(w))).unwrap()
        }

        /// A creation with us-east-1 current and its network: the existence check names the
        /// record's region, us-east-2 for a record with none; every later call names us-east-1,
        /// the zone reads, the image, `cloudformation deploy` and step 5's read; the chosen zone's
        /// subnet and the network's VPC are passed; and the record names us-east-1 before the
        /// deploy is called, so a deploy that fails leaves it there, and the next existence check,
        /// and its `ROLLBACK_COMPLETE` message, name us-east-1. (ruling D; D183 R1, R2, R7)
        #[test]
        fn a_creation_in_another_region_names_it_in_every_call_and_records_it_first() {
            let w = with_ca(World::new("region-create").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1(), east_2()]);
            let aws = Zoned::new(
                &w,
                vec![missing(), outputs()],
                offerings(&LADDER, &["us-east-1a", "us-east-1b"]),
            );
            let say = FakeSay::default();
            assert_eq!(deploy_of(&w, &aws, &say).unwrap(), ID);
            assert_eq!(
                aws.regions(),
                [
                    "cloudformation describe-stacks us-east-2",
                    "ec2 describe-instance-type-offerings us-east-1",
                    "ec2 describe-instances us-east-1",
                    "ssm get-parameter us-east-1",
                    "cloudformation describe-stacks us-east-1",
                    "cloudformation deploy us-east-1",
                    "cloudformation describe-stacks us-east-1",
                    "ec2 describe-instances us-east-1",
                    "ec2 create-tags us-east-1",
                ]
            );
            // us-east-1a holds the one instance counted: us-east-1b's subnet, the network's VPC.
            let calls = aws.inner.calls();
            assert_eq!(calls[4], SHARED_READ);
            assert!(
                calls[5].contains(&format!(" | SubnetId={SUBNET_1B} | VpcId={VPC_1} | ")),
                "The deploy is given the chosen zone's subnet"
            );
            assert_eq!(*aws.at_deploy.borrow(), [Some("us-east-1".to_string())]);
            assert_eq!(record(&w, PROJECT).region.as_deref(), Some("us-east-1"));
            assert!(
                say.lines().contains(&format!(
                    "progress: Deploying stack '{STACK}' in us-east-1..."
                )),
                "The progress line names the current region"
            );

            // A deploy that fails leaves the region in the record.
            let w = with_ca(World::new("region-create-fails").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1()]);
            let mut aws = Zoned::new(
                &w,
                vec![missing()],
                offerings(&LADDER, &["us-east-1a", "us-east-1b"]),
            );
            aws.inner.deploy = Err(AwsError::Failed("CREATE_FAILED".into()));
            assert_eq!(
                deploy_of(&w, &aws, &FakeSay::default())
                    .unwrap_err()
                    .message,
                "agentspace: Stack deploy failed; see the stack events in the console."
            );
            assert_eq!(*aws.at_deploy.borrow(), [Some("us-east-1".to_string())]);
            assert_eq!(record(&w, PROJECT).region.as_deref(), Some("us-east-1"));
            // The next deploy looks for the stack where it was made, even with us-east-2 current.
            set_regions(&w, "us-east-2", vec![]);
            let aws = Zoned::new(&w, vec![status("ROLLBACK_COMPLETE")], offerings(&[], &[]));
            let m = deploy_of(&w, &aws, &FakeSay::default())
                .unwrap_err()
                .message;
            assert_eq!(aws.regions(), ["cloudformation describe-stacks us-east-1"]);
            assert!(
                m.contains(&format!(
                    "'aws cloudformation delete-stack --region us-east-1 --stack-name {STACK}'"
                )),
                "The message names the stack's own region"
            );
        }

        /// A creation with us-east-2 current and its network chooses a zone, as in another region,
        /// and the record gets no `region` member: a us-east-2 host's record reads as before v1.11.
        #[test]
        fn a_creation_in_us_east_2_with_a_network_chooses_a_zone_and_writes_no_region() {
            let w = with_ca(World::new("region-create-2").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-2", vec![east_2(), east_1()]);
            let mut aws = Zoned::new(
                &w,
                vec![missing(), outputs()],
                offerings(&LADDER, &["us-east-2a", "us-east-2b", "us-east-2c"]),
            );
            aws.counted = counted(&["us-east-2a"; 6]);
            deploy_of(&w, &aws, &FakeSay::default()).unwrap();
            assert!(aws.regions().iter().all(|c| c.ends_with(" us-east-2")));
            assert_eq!(aws.regions().len(), 9);
            assert_eq!(aws.inner.calls()[4], SHARED_READ);
            assert_eq!(aws.inner.calls()[8], TAGGED);
            assert!(
                aws.inner.calls()[5]
                    .contains(&format!(" | SubnetId={SUBNET_2B} | VpcId={VPC_2} | "))
            );
            assert_eq!(*aws.at_deploy.borrow(), [None]);
            assert_eq!(record(&w, PROJECT).region, None);
            assert!(!hosts_text(&w).contains("\"region\""));
        }

        /// R7: another region current with no network listed is refused after the existence
        /// check, with exactly the architect's message, before the CA check, the image read, any
        /// call that changes anything and any record write.
        #[test]
        fn a_current_region_with_no_network_is_refused_before_anything_changes() {
            let w = with_ca(World::new("region-no-network").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            // us-east-2's network is listed; the current region's is not.
            set_regions(&w, "us-east-1", vec![east_2()]);
            let before = hosts_text(&w);
            let aws = Zoned::new(
                &w,
                vec![missing(), outputs()],
                offerings(&LADDER, &["us-east-1a"]),
            );
            let f = deploy_of(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(
                f.message,
                "agentspace: Region 'us-east-1' has no network; run 'agentspace-operator network -Region us-east-1' first."
            );
            assert_eq!(
                f.caller,
                agentspace_operator_api::CallerFailure::CouldNotReach
            );
            assert_eq!(aws.regions(), ["cloudformation describe-stacks us-east-2"]);
            assert!(!w.ca_checked.get());
            assert_eq!(hosts_text(&w), before);
        }

        /// A `regions.json` that is not valid, or cannot be read, fails a creation with its full
        /// path after the existence check and before anything else; an update never reads it.
        #[test]
        fn a_regions_file_that_cannot_be_used_fails_a_creation_before_anything_changes() {
            let w = with_ca(World::new("region-bad-file").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            let path = regions_path(&home(&w));
            let before = hosts_text(&w);
            std::fs::write(&path, b"{").unwrap();
            let aws = Zoned::new(&w, vec![missing()], offerings(&LADDER, &["us-east-2a"]));
            assert_eq!(
                deploy_of(&w, &aws, &FakeSay::default())
                    .unwrap_err()
                    .message,
                format!("agentspace: {} is not valid.", path.display())
            );
            assert_eq!(aws.regions(), ["cloudformation describe-stacks us-east-2"]);
            assert!(!w.ca_checked.get());
            assert_eq!(hosts_text(&w), before);
            // A folder in its place cannot be read.
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
            let aws = Zoned::new(&w, vec![missing()], offerings(&LADDER, &["us-east-2a"]));
            assert_eq!(
                deploy_of(&w, &aws, &FakeSay::default())
                    .unwrap_err()
                    .message,
                format!("agentspace: Cannot read {}.", path.display())
            );
            assert_eq!(aws.inner.calls().len(), 1);
            assert_eq!(hosts_text(&w), before);
            // An update reads no such file, and goes on.
            let aws = Zoned::new(
                &w,
                vec![status("UPDATE_COMPLETE"), outputs()],
                offerings(&[], &[]),
            );
            deploy_of(&w, &aws, &FakeSay::default()).unwrap();
        }

        /// Z4 with a network listed: an update names the record's region in every call, passes no
        /// `SubnetId` and no `VpcId`, makes no zone read, and leaves the record's region as it is.
        #[test]
        fn an_update_names_the_records_region_and_passes_no_subnet() {
            for (record_region, current) in [(None, "us-east-1"), (Some("us-east-1"), "us-east-2")]
            {
                let w = with_ca(World::new("region-update").with_deploy_files());
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                set_record_region(&w, record_region);
                set_regions(&w, current, vec![east_1(), east_2()]);
                let aws = Zoned::new(
                    &w,
                    vec![status("UPDATE_COMPLETE"), outputs()],
                    offerings(&LADDER, &["us-east-1a", "us-east-2a"]),
                );
                deploy_of(&w, &aws, &FakeSay::default()).unwrap();
                let region = record_region.unwrap_or("us-east-2");
                assert_eq!(
                    aws.regions(),
                    [
                        format!("cloudformation describe-stacks {region}"),
                        format!("cloudformation deploy {region}"),
                        format!("cloudformation describe-stacks {region}"),
                        format!("ec2 describe-instances {region}"),
                        format!("ec2 create-tags {region}"),
                    ]
                );
                assert!(
                    aws.inner
                        .calls()
                        .iter()
                        .all(|c| !c.contains("SubnetId") && !c.contains("VpcId"))
                );
                assert_eq!(record(&w, PROJECT).region.as_deref(), record_region);
            }
        }

        fn no_env(_: &str) -> Option<std::ffi::OsString> {
            None
        }

        /// A `pending` `linux/arm64` lease of `PROJECT` placed by the EC2 driver.
        fn pending(n: u32, size: &str) -> agentspace_state::Record {
            agentspace_state::Record {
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
                id: format!("8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f90{n:02x}"),
                project: PROJECT.to_string(),
                state: "pending".to_string(),
                platform: "linux/arm64".to_string(),
                host: None,
                profile: "agent-linux".to_string(),
                size: size.to_string(),
                ttl_seconds: 3600,
                created_at: "2026-11-23T10:00:00Z".to_string(),
                expires_at: None,
                released_at: None,
                ssh: None,
                reasons: None,
                driver: Some("ec2".to_string()),
            }
        }

        fn run_of(w: &World, aws: &Zoned) -> Result<(), Failure> {
            w.run(|seams| {
                crate::provision::run(
                    &w.ctx,
                    &CaEnv::default(),
                    PROJECT,
                    &FakeSay::default(),
                    aws,
                    &FakeRemote::default(),
                    seams,
                    &no_env,
                )
            })
        }

        /// R7 and R2 through the product path: a provisioning run that creates its host with
        /// us-east-1 current and its network listed starts and waits for it in us-east-1. Step 5
        /// reads the host's region from its record after the deploy (S01's `host_region`), so
        /// the record MUST name us-east-1 by then; it is written before `cloudformation deploy`
        /// is called, which the stand-in checks at that call. Every call from the zone reads on,
        /// step 5's and every later one's included, names us-east-1; only the existence check
        /// names the record's region as it stood, us-east-2 for a record with none.
        #[test]
        fn a_run_that_creates_its_host_in_another_region_starts_it_there() {
            let w = with_ca(World::new("region-run-create").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1(), east_2()]);
            let aws = Zoned::new(
                &w,
                vec![missing(), outputs()],
                offerings(&LADDER, &["us-east-1a", "us-east-1b"]),
            );
            let _ = run_of(&w, &aws);
            let lines = log_lines(&w);
            assert!(
                lines.iter().any(|l| l == "deploy done"),
                "The deploy is done: {lines:?}"
            );
            assert!(
                lines.iter().any(|l| l == "start done"),
                "Step 5 is done: {lines:?}"
            );
            // The record named us-east-1 when `cloudformation deploy` was called, and still does.
            assert_eq!(*aws.at_deploy.borrow(), [Some("us-east-1".to_string())]);
            assert_eq!(record(&w, PROJECT).region.as_deref(), Some("us-east-1"));
            let regions = aws.regions();
            assert_eq!(regions[0], "cloudformation describe-stacks us-east-2");
            let deployed = regions
                .iter()
                .position(|c| c == "cloudformation deploy us-east-1")
                .expect("The deploy is made in us-east-1");
            let step_5: Vec<&String> = regions[deployed + 2..].iter().collect();
            assert!(
                step_5
                    .iter()
                    .any(|c| c.starts_with("ec2 describe-instances ")),
                "Step 5 reads the instance: {regions:?}"
            );
            assert!(
                regions[1..].iter().all(|c| c.ends_with(" us-east-1")),
                "Every call after the existence check names us-east-1: {regions:?}"
            );
        }

        /// X6 (D193): a creation in us-east-1 whose `cloudformation deploy` AWS refuses reads the
        /// events in us-east-1, the region the deploy acted in.
        #[test]
        fn a_refused_creation_reads_its_events_in_the_region_it_deployed_in() {
            let w = with_ca(World::new("region-run-refused").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1()]);
            let mut aws = Zoned::new(&w, vec![missing()], offerings(&LADDER, &["us-east-1a"]));
            aws.inner.deploy = Err(AwsError::Failed("boom".into()));
            assert_eq!(run_of(&w, &aws).unwrap_err().message, DEPLOY_FAILED);
            let regions = aws.regions();
            assert_eq!(
                regions[regions.len() - 2..],
                [
                    "cloudformation deploy us-east-1",
                    "cloudformation describe-stack-events us-east-1",
                ]
            );
        }

        /// Z2 through the product path, a provisioning run with a network listed: its type,
        /// `l`'s, is offered in no zone, so the `pending` `l` lease is answered `unsatisfiable`
        /// with the architect's message, the `s` lease stays `pending`, no stack is made, and the
        /// run ends `deploy failed`. A later run never tries the refused lease again: its type is
        /// `s`'s, and the refused record is left as it was. (ruling A)
        #[test]
        fn a_run_whose_type_no_zone_offers_refuses_its_leases_and_makes_no_stack() {
            let w = with_ca(World::new("region-run-no-zone").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1()]);
            let state = home(&w).join(".agentspace");
            let (l, s) = (pending(1, "l"), pending(2, "s"));
            let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
                leases: vec![l.clone(), s.clone()],
            })
            .unwrap();
            std::fs::write(state.join("leases.json"), bytes).unwrap();
            let aws = Zoned::new(
                &w,
                vec![missing()],
                offerings(&["c9g.large", "m9g.large", "m9g.xlarge"], &["us-east-1a"]),
            );
            let message = "agentspace: No zone of region 'us-east-1' offers instance type 'c9g.2xlarge'; no stack was made.";
            assert_eq!(run_of(&w, &aws).unwrap_err().message, message);
            assert!(
                aws.inner
                    .calls()
                    .iter()
                    .all(|c| !c.starts_with("cloudformation deploy")),
                "No stack is made"
            );
            assert_eq!(
                aws.regions(),
                [
                    "cloudformation describe-stacks us-east-2",
                    "ec2 describe-instance-type-offerings us-east-1",
                ]
            );
            assert_eq!(
                log_lines(&w),
                [
                    "run begun".to_string(),
                    format!("place refused lease={}", l.id),
                    format!(
                        "deploy failed type=c9g.2xlarge reason={}",
                        message.trim_start_matches("agentspace: ")
                    ),
                ]
            );
            let after = agentspace_state::read(&state).unwrap().leases;
            assert_eq!(after[0].state, "unsatisfiable");
            assert_eq!(
                after[0].reasons,
                Some(vec![agentspace_state::Reason {
                    code: "no_capacity".to_string(),
                    message: "No capacity for project 'example' at size 'l': no zone of agentspace's current region offers it.".to_string(),
                }])
            );
            assert_eq!(after[1], s);
            assert_eq!(record(&w, PROJECT).state, HostState::Failed);

            // A later run sizes by the lease still pending alone, and leaves the refused one as
            // it was. With no type offered at all, it refuses that one too, and makes no stack.
            let aws = Zoned::new(&w, vec![missing()], offerings(&[], &[]));
            run_of(&w, &aws).unwrap_err();
            let lines = log_lines(&w);
            assert_eq!(
                lines[lines.len() - 2..],
                [
                    format!("place refused lease={}", s.id),
                    "deploy failed type=c9g.large reason=No zone of region 'us-east-1' offers instance type 'c9g.large'; no stack was made.".to_string(),
                ]
            );
            let again = agentspace_state::read(&state).unwrap().leases;
            assert_eq!(again[0], after[0]);
            assert_eq!(again[1].state, "unsatisfiable");
        }

        /// The same where a memory's type is offered nowhere and every plain size's is (D217 M2): the lease that
        /// asks for the memory is answered by its own type, with its memory in the message, and the plain
        /// one of its size waits for the next run, which gives it its own type.
        #[test]
        fn a_run_whose_memorys_type_no_zone_offers_refuses_that_lease_alone() {
            let w = with_ca(World::new("region-run-no-memory").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            set_regions(&w, "us-east-1", vec![east_1()]);
            let state = home(&w).join(".agentspace");
            let plain = pending(2, "m");
            let asks = agentspace_state::Record {
                memory_gib: Some(16),
                ..pending(1, "m")
            };
            let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
                leases: vec![asks.clone(), plain.clone()],
            })
            .unwrap();
            std::fs::write(state.join("leases.json"), bytes).unwrap();
            let without: Vec<&str> = LADDER.into_iter().filter(|t| *t != "m9g.xlarge").collect();
            let aws = Zoned::new(&w, vec![missing()], offerings(&without, &["us-east-1a"]));
            assert_eq!(
                run_of(&w, &aws).unwrap_err().message,
                "agentspace: No zone of region 'us-east-1' offers instance type 'm9g.xlarge'; no stack was made."
            );
            let after = agentspace_state::read(&state).unwrap().leases;
            assert_eq!(after[0].state, "unsatisfiable");
            assert_eq!(after[0].memory_gib, Some(16));
            assert_eq!(
                after[0].reasons,
                Some(vec![agentspace_state::Reason {
                    code: "no_capacity".to_string(),
                    message: "No capacity for project 'example' at size 'm' with 16 GiB of memory: no zone of agentspace's current region offers it.".to_string(),
                }])
            );
            assert_eq!(after[1], plain);

            let aws = Zoned::new(&w, vec![missing()], offerings(&[], &[]));
            assert_eq!(
                run_of(&w, &aws).unwrap_err().message,
                "agentspace: No zone of region 'us-east-1' offers instance type 'c9g.xlarge'; no stack was made."
            );
        }

        /// AWS having no host of the type free, at a run's creation (D206 W7; #0558): what is made,
        /// removed and tried next, over a stand-in that keeps the stack as CloudFormation would.
        mod capacity {
            use super::*;

            use agentspace_hosts::{HostKey, SetupCause, read_run_note};
            use std::collections::VecDeque;

            /// AWS's words, as the Auto Scaling guide gives them, for a creation's instance.
            const FULL: &str = "We currently do not have sufficient c9g.large capacity in the Availability Zone you requested (us-east-2a). Our system will be working on provisioning additional capacity. (Service: Ec2, Status Code: 500, Request ID: 00000000-0000-0000-0000-000000000000)";

            /// The made-up ID of the stack the `n`th deploy made.
            fn id(n: usize) -> String {
                format!(
                    "arn:aws:cloudformation:us-east-2:000000000000:stack/{STACK}/00000000-0000-0000-0000-{n:012}"
                )
            }

            /// The answer a test gives in place of the stand-in's own, to the calls whose line it takes.
            type Instead = Box<dyn Fn(&str) -> Option<Result<Value, AwsError>>>;

            /// CloudFormation with one stack name: each `deploy` makes a stack that ends as `ends` says,
            /// `Some` of AWS's reason for one that fails and is rolled back; a stack is found by its name
            /// or its ID, and is gone once its removal by ID was waited for. Every other call is
            /// [`Zoned`]'s, and `instead` is asked first. Records each call as [`FakeAws`] does.
            struct Cloud {
                zoned: Zoned,
                ends: RefCell<VecDeque<Option<&'static str>>>,
                /// The text of a `deploy` call that failed, which says nothing of why until a test does.
                text: &'static str,
                /// The events of the stack a failed `deploy` made, for its ID and its reason.
                events: fn(&str, &str, i64) -> Value,
                made: Cell<usize>,
                live: RefCell<Option<(String, &'static str, Option<&'static str>)>>,
                removing: Cell<bool>,
                instead: Instead,
                lines: RefCell<Vec<String>>,
                /// The region of each call, beside its operation.
                regions: RefCell<Vec<(String, String)>>,
            }

            impl Cloud {
                fn new(w: &World, offerings: Value, ends: &[Option<&'static str>]) -> Cloud {
                    let mut zoned = Zoned::new(w, Vec::new(), offerings);
                    zoned.counted = counted(&[]);
                    Cloud {
                        zoned,
                        ends: RefCell::new(ends.iter().copied().collect()),
                        text: "boom",
                        events: creation_events,
                        made: Cell::new(0),
                        live: RefCell::default(),
                        removing: Cell::new(false),
                        instead: Box::new(|_| None),
                        lines: RefCell::default(),
                        regions: RefCell::default(),
                    }
                }

                /// The calls that make, read or remove a stack: its name as `<name>`, the `n`th stack's ID
                /// as `<n>`, and a deploy by its subnet alone.
                fn stack_calls(&self) -> Vec<String> {
                    self.lines
                        .borrow()
                        .iter()
                        .filter(|l| l.starts_with("cloudformation "))
                        .map(|l| {
                            if l.starts_with("cloudformation deploy ") {
                                let subnet = l.split(" | ").find(|a| a.starts_with("SubnetId="));
                                return format!("deploy {}", subnet.unwrap_or("with no subnet"));
                            }
                            let l = (1..=self.made.get())
                                .fold(l.clone(), |l, n| l.replace(&id(n), &format!("<{n}>")));
                            l.replace(STACK, "<name>")
                                .replace("cloudformation ", "")
                                .replace("--stack-name | ", "")
                        })
                        .collect()
                }

                /// The stack that is there now, by which deploy made it.
                fn left(&self) -> Option<usize> {
                    let live = self.live.borrow();
                    let (of, ..) = live.as_ref()?;
                    (1..=self.made.get()).find(|n| id(*n) == *of)
                }

                fn stack_answer(&self, call: &Call) -> Result<Value, AwsError> {
                    let asked = call.args[1];
                    let live = self.live.borrow();
                    let Some((of, status, _)) = live
                        .as_ref()
                        .filter(|(of, ..)| of == asked || asked == STACK)
                    else {
                        return missing();
                    };
                    let mut answer = outputs()?;
                    answer["Stacks"][0]["StackName"] = json!(STACK);
                    answer["Stacks"][0]["StackId"] = json!(of);
                    answer["Stacks"][0]["StackStatus"] = json!(status);
                    Ok(answer)
                }
            }

            impl Aws for Cloud {
                fn call(&self, call: &Call) -> Result<Value, AwsError> {
                    if let Some(reply) = crate::tests::boot_read(call) {
                        return reply;
                    }
                    // Every call is answered and recorded by the stand-ins below; a stack's own is
                    // then answered here.
                    let answer = self.zoned.call(call);
                    let line = self.zoned.inner.calls().last().unwrap().clone();
                    self.lines.borrow_mut().push(line.clone());
                    self.regions
                        .borrow_mut()
                        .push((call.operation.to_string(), call.region.to_string()));
                    if let Some(answer) = (self.instead)(&line) {
                        return answer;
                    }
                    match (call.service, call.operation) {
                        ("cloudformation", "deploy") => {
                            let failed = self
                                .ends
                                .borrow_mut()
                                .pop_front()
                                .expect("One deploy too many");
                            self.made.set(self.made.get() + 1);
                            let status = if failed.is_some() {
                                "ROLLBACK_COMPLETE"
                            } else {
                                "CREATE_COMPLETE"
                            };
                            let of = id(self.made.get()).replace("us-east-2", call.region);
                            *self.live.borrow_mut() = Some((of, status, failed));
                            match failed {
                                Some(_) => Err(AwsError::Failed(self.text.into())),
                                None => Ok(Value::Null),
                            }
                        }
                        ("cloudformation", "describe-stacks") => self.stack_answer(call),
                        ("cloudformation", "describe-stack-events") => {
                            let live = self.live.borrow();
                            let Some((of, _, Some(reason))) = live.as_ref() else {
                                return missing();
                            };
                            Ok((self.events)(of, reason, 1))
                        }
                        ("cloudformation", "list-stack-resources") => {
                            assert_eq!(call.output, Output::Json);
                            Ok(json!({"StackResourceSummaries": []}))
                        }
                        ("cloudformation", "delete-stack") => {
                            assert_eq!(call.output, Output::Checked);
                            self.removing.set(true);
                            Ok(Value::Null)
                        }
                        ("cloudformation", "wait") => {
                            assert_eq!(call.args[0], "stack-delete-complete");
                            assert!(self.removing.take(), "Nothing is being removed");
                            *self.live.borrow_mut() = None;
                            Ok(Value::Null)
                        }
                        _ => answer,
                    }
                }
            }

            /// The events of a creation of the stack `of` that failed for `reason`, newest first, begun
            /// `from_now` seconds from now.
            fn creation_events(of: &str, reason: &str, from_now: i64) -> Value {
                let at = agentspace_state::format_time(agentspace_state::now() + from_now);
                let stack = |status: &str| {
                    json!({"ResourceType": "AWS::CloudFormation::Stack", "StackId": of,
                           "PhysicalResourceId": of, "ResourceStatus": status, "Timestamp": at})
                };
                json!({"StackEvents": [
                    stack("ROLLBACK_COMPLETE"),
                    stack("ROLLBACK_IN_PROGRESS"),
                    {"ResourceType": "AWS::EC2::Instance", "ResourceStatus": "CREATE_FAILED",
                     "ResourceStatusReason": reason},
                    stack("CREATE_IN_PROGRESS"),
                    stack("REVIEW_IN_PROGRESS"),
                ]})
            }

            /// A new host of `PROJECT` in us-east-2 with a `pending` `s` lease, so its type is `c9g.large`.
            fn new_host(name: &str) -> World {
                let w = with_ca(World::new(name).with_deploy_files());
                w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
                set_regions(&w, "us-east-2", vec![east_2()]);
                let leases = vec![pending(1, "s")];
                let bytes =
                    agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
                std::fs::write(home(&w).join(".agentspace").join("leases.json"), bytes).unwrap();
                w
            }

            const ZONES: [&str; 3] = ["us-east-2a", "us-east-2b", "us-east-2c"];

            fn run(w: &World, aws: &Cloud, say: &FakeSay) -> Result<(), Failure> {
                w.run(|seams| {
                    crate::provision::run(
                        &w.ctx,
                        &CaEnv::default(),
                        PROJECT,
                        say,
                        aws,
                        &FakeRemote::default(),
                        seams,
                        &no_env,
                    )
                })
            }

            fn cause(w: &World) -> Option<SetupCause> {
                read_run_note(&home(w), &HostKey::linux_arm64(PROJECT)).map(|n| n.cause)
            }

            fn no_capacity(zones: &[&str]) -> Option<SetupCause> {
                Some(SetupCause::NoCapacity {
                    instance_type: "c9g.large".to_string(),
                    zones: zones.iter().map(|z| z.to_string()).collect(),
                })
            }

            /// Every stack's ID holds this, and nothing a run says or logs MAY.
            const ID_MARK: &str = "arn:";

            /// What a run logs of a new host in a region with no `agentspace-shared`, before the `deploy` step's
            /// other lines.
            const UNSHARED: &str = "deploy unshared reason=This host's stack makes its own role and security group, about 2 minutes longer: us-east-2 has no stack agentspace-shared; 'agentspace-operator shared -Region us-east-2' makes one.";

            /// `lines` up to a run's `deploy` step's end, which is what these tests hold, less a first
            /// [`UNSHARED`], which `mod shared` holds.
            fn deploy_lines(w: &World) -> Vec<String> {
                let lines = log_lines(w);
                assert!(!lines.iter().any(|l| l.contains(ID_MARK)), "{lines:?}");
                let mut lines: Vec<String> = lines
                    .into_iter()
                    .filter(|l| l.starts_with("deploy "))
                    .collect();
                if lines.first().is_some_and(|l| l == UNSHARED) {
                    lines.remove(0);
                }
                lines
            }

            /// One full zone: its stack is removed and waited for by its ID, and never by its name, the
            /// next zone is asked with every other parameter unchanged, and the run goes on to its start.
            #[test]
            fn a_full_zones_stack_is_removed_and_the_next_zone_is_used() {
                let w = new_host("full-one");
                let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL), None]);
                let say = FakeSay::default();
                let _ = run(&w, &aws, &say);
                assert_eq!(
                    aws.stack_calls(),
                    [
                        "describe-stacks [json] <name>",
                        "describe-stacks [json] agentspace-shared",
                        &format!("deploy SubnetId={SUBNET_2A}"),
                        "describe-stack-events [json] <name> | --max-items | 100 | --cli-connect-timeout | 5 | --cli-read-timeout | 10",
                        "describe-stacks [json] <1>",
                        "list-stack-resources [json] <1>",
                        "delete-stack [checked] <1>",
                        "wait [checked] stack-delete-complete | <1>",
                        "describe-stacks [json] <name>",
                        &format!("deploy SubnetId={SUBNET_2B}"),
                        "describe-stacks [json] <name>",
                    ]
                );
                assert_eq!(aws.left(), Some(2));
                assert_eq!(
                    deploy_lines(&w),
                    [
                        &format!("deploy aws reason={FULL}"),
                        "deploy full type=c9g.large zone=us-east-2a",
                        "deploy removed stack=agentspace-host-example",
                        "deploy done type=c9g.large",
                    ]
                );
                assert!(log_lines(&w).iter().any(|l| l == "start done"));
                // The two deploys differ in their subnet alone, and the first choice's reads are made once.
                let lines = aws.lines.borrow();
                let deploys: Vec<&String> =
                    lines.iter().filter(|l| l.contains(" deploy ")).collect();
                assert_eq!(deploys[0].replace(SUBNET_2A, SUBNET_2B), *deploys[1]);
                for once in ["describe-instance-type-offerings", "get-parameter"] {
                    assert_eq!(
                        lines.iter().filter(|l| l.contains(once)).count(),
                        1,
                        "{once}"
                    );
                }
                let said = say.lines();
                let at = said
                    .iter()
                    .position(|l| l == "progress: AWS has no c9g.large host free in us-east-2a.")
                    .unwrap();
                assert_eq!(
                    said[at + 1..at + 4],
                    [
                        "progress: Removing stack 'agentspace-host-example', which this try left empty...",
                        "progress: Trying us-east-2b next...",
                        "progress: Deploying stack 'agentspace-host-example' in us-east-2...",
                    ]
                );
                assert!(!said.iter().any(|l| l.contains(ID_MARK)), "{said:?}");
            }

            /// Every zone full: they are tried by their hosts, then their names, every stack is removed, the
            /// run ends with one message, and its note holds the type and the zones in the order tried. The
            /// lease stays `pending`, so a later run tries again.
            #[test]
            fn with_every_zone_full_no_stack_is_left_and_the_note_names_them() {
                let w = new_host("full-all");
                let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL); 3]);
                // us-east-2a holds a host, so it comes last.
                aws.zoned.counted = counted(&["us-east-2a"]);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                let message = "AWS has no c9g.large host free in us-east-2b, us-east-2c and us-east-2a; no stack was left.";
                assert_eq!(f.message, format!("agentspace: {message}"));
                assert_eq!(f.caller, crate::step_failed("agentspace: x").caller);
                assert_eq!(aws.left(), None);
                let mut want = Vec::new();
                for zone in ["us-east-2b", "us-east-2c", "us-east-2a"] {
                    want.push(format!("deploy aws reason={FULL}"));
                    want.push(format!("deploy full type=c9g.large zone={zone}"));
                    want.push("deploy removed stack=agentspace-host-example".to_string());
                }
                want.push(format!("deploy failed type=c9g.large reason={message}"));
                assert_eq!(deploy_lines(&w), want);
                assert_eq!(
                    cause(&w),
                    no_capacity(&["us-east-2b", "us-east-2c", "us-east-2a"])
                );
                assert_eq!(record(&w, PROJECT).state, HostState::Failed);
                let state = home(&w).join(".agentspace");
                assert_eq!(
                    agentspace_state::read(&state).unwrap().leases,
                    [pending(1, "s")]
                );
            }

            /// A zone that offers the type but not every size a host can come to need is not fallen back to
            /// from the zones that offer them all.
            #[test]
            fn a_zone_with_the_size_alone_is_not_used_once_the_others_are_full() {
                let w = new_host("full-ladder");
                let mut offered = offerings(&LADDER, &["us-east-2b"]);
                let alone = offerings(&["c9g.large"], &["us-east-2a", "us-east-2c"]);
                let list = offered["InstanceTypeOfferings"].as_array_mut().unwrap();
                list.extend(alone["InstanceTypeOfferings"].as_array().unwrap().clone());
                let aws = Cloud::new(&w, offered, &[Some(FULL)]);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(
                    f.message,
                    "agentspace: AWS has no c9g.large host free in us-east-2b; no stack was left."
                );
                assert_eq!(aws.left(), None);
                assert_eq!(cause(&w), no_capacity(&["us-east-2b"]));
            }

            /// With no network listed there is one place and no zone's name to give; its stack is removed
            /// all the same.
            #[test]
            fn with_no_network_listed_the_one_place_has_no_zone_to_name() {
                let w = new_host("full-pair");
                std::fs::remove_file(regions_path(&home(&w))).unwrap();
                let aws = Cloud::new(&w, Value::Null, &[Some(FULL)]);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                let message =
                    "AWS has no c9g.large host free in the host's zone; no stack was left.";
                assert_eq!(f.message, format!("agentspace: {message}"));
                assert_eq!(aws.left(), None);
                assert_eq!(
                    deploy_lines(&w),
                    [
                        &format!("deploy aws reason={FULL}"),
                        "deploy full type=c9g.large",
                        "deploy removed stack=agentspace-host-example",
                        &format!("deploy failed type=c9g.large reason={message}"),
                    ]
                );
                assert_eq!(cause(&w), no_capacity(&[]));
            }

            /// Runs a creation whose first zone is full with `instead` answering first, and holds that it
            /// ends as any failed deploy does, with no other zone tried. `kept` is the reason its line
            /// gives, or `None` for no line at all.
            #[track_caller]
            fn is_left(name: &str, instead: Instead, kept: Option<&str>) -> Cloud {
                let told =
                    kept.map(|why| ("kept", format!("Left stack '{STACK}' as it is: {why}")));
                ends_the_run(name, instead, kept.zip(told))
            }

            /// [`is_left`] for a stack told of by the line `deploy <outcome> stack=<stack> reason=<why>` and
            /// by what is printed: `why`, then the outcome and the printed text, or `None` for no line.
            #[track_caller]
            fn ends_the_run(
                name: &str,
                instead: Instead,
                told: Option<(&str, (&str, String))>,
            ) -> Cloud {
                let w = new_host(name);
                let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL)]);
                aws.instead = instead;
                let say = FakeSay::default();
                let f = run(&w, &aws, &say).unwrap_err();
                assert_eq!(f, crate::step_failed(DEPLOY_FAILED), "{name}");
                assert_eq!(cause(&w), Some(SetupCause::Deploy), "{name}");
                let lines = deploy_lines(&w);
                let failed = "deploy failed type=c9g.large reason=Stack deploy failed; see the stack events in the console.";
                assert_eq!(lines.last().unwrap(), failed, "{name}");
                let (line, said) = told
                    .map(|(why, (outcome, said))| {
                        let line = format!("deploy {outcome} stack={STACK} reason={why}");
                        (line, format!("progress: {said}"))
                    })
                    .unzip();
                let found: Vec<String> = lines
                    .into_iter()
                    .filter(|l| l.starts_with("deploy kept ") || l.starts_with("deploy unremoved "))
                    .collect();
                assert_eq!(found, line.into_iter().collect::<Vec<_>>(), "{name}");
                assert!(!say.lines().iter().any(|l| l.contains(ID_MARK)), "{name}");
                let last = say.lines().pop();
                assert!(said.is_none() || said == last, "{name}: {last:?}");
                aws
            }

            /// Whether `aws` was asked to remove a stack.
            fn asked_to_remove(aws: &Cloud) -> bool {
                aws.stack_calls()
                    .iter()
                    .any(|c| c.starts_with("delete-stack "))
            }

            /// The initial check can remove an earlier run's empty stack. By ID, in either
            /// state, it reads the resources then confirms the state. Only then is removal safe.
            #[test]
            fn a_prior_runs_empty_stack_is_removed_and_the_name_is_checked_again() {
                for prior in ["REVIEW_IN_PROGRESS", "ROLLBACK_COMPLETE"] {
                    let w = new_host("leftover");
                    let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[None]);
                    aws.made.set(1);
                    *aws.live.borrow_mut() = Some((id(1), prior, None));
                    let _ = run(&w, &aws, &FakeSay::default());
                    assert_eq!(aws.left(), Some(2));
                    assert_eq!(
                        aws.stack_calls()[..6],
                        [
                            "describe-stacks [json] <name>",
                            "list-stack-resources [json] <1>",
                            "describe-stacks [json] <1>",
                            "delete-stack [checked] <1>",
                            "wait [checked] stack-delete-complete | <1>",
                            "describe-stacks [json] <name>",
                        ]
                    );
                    assert!(
                        deploy_lines(&w)
                            .iter()
                            .any(|l| l == "deploy removed stack=agentspace-host-example")
                    );
                }
            }

            #[test]
            fn an_unreadable_or_nonempty_stack_is_neither_removed_nor_deployed_into() {
                for (answer, why) in [
                    (json!({}), SetupCause::Deploy),
                    (json!({"StackResourceSummaries": null}), SetupCause::Deploy),
                    (
                        json!({"StackResourceSummaries": [], "NextToken": "more"}),
                        SetupCause::Deploy,
                    ),
                    (json!({"StackResourceSummaries": [{}]}), SetupCause::Deploy),
                    (
                        json!({"StackResourceSummaries": [{"ResourceStatus": "DELETE_COMPLETE"}, {"ResourceStatus": "DELETE_SKIPPED"}]}),
                        SetupCause::StackStuck,
                    ),
                ] {
                    for prior in ["REVIEW_IN_PROGRESS", "ROLLBACK_COMPLETE"] {
                        let w = new_host("not-empty");
                        let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                        aws.made.set(1);
                        *aws.live.borrow_mut() = Some((id(1), prior, None));
                        let resources = answer.clone();
                        aws.instead = Box::new(move |line| {
                            line.contains(" list-stack-resources ")
                                .then(|| Ok(resources.clone()))
                        });
                        run(&w, &aws, &FakeSay::default()).unwrap_err();
                        assert_eq!(cause(&w).as_ref(), Some(&why));
                        assert_eq!(aws.left(), Some(1));
                        assert!(!asked_to_remove(&aws));
                        assert!(
                            deploy_lines(&w)
                                .iter()
                                .any(|l| l.starts_with("deploy kept "))
                        );
                    }
                }
            }

            #[test]
            fn a_changed_stack_or_failed_wait_never_permits_another_deploy() {
                for step in [
                    "foreign",
                    "identity",
                    "status",
                    "wait",
                    "replacement",
                    "partial",
                    "missing-name",
                    "missing-status",
                ] {
                    let w = new_host(step);
                    let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                    aws.made.set(1);
                    *aws.live.borrow_mut() = Some((id(1), "ROLLBACK_COMPLETE", None));
                    let reads = Cell::new(0);
                    aws.instead = Box::new(move |line| {
                        if step == "wait" && line.contains(" wait ") {
                            return Some(Err(AwsError::Failed("Wait failed".into())));
                        }
                        if !line.contains(" describe-stacks ") || !line.contains(STACK) {
                            return None;
                        }
                        let answer = |of: String, status: &str| {
                            Some(Ok(json!({"Stacks": [{
                                "StackName": STACK, "StackId": of, "StackStatus": status
                            }]})))
                        };
                        match (step, reads.replace(reads.get() + 1)) {
                            ("foreign", 0) => {
                                answer(id(1).replace(STACK, "other"), "ROLLBACK_COMPLETE")
                            }
                            ("partial", 0) => Some(Ok(
                                json!({"Stacks":[{"StackName":STACK,"StackId":id(1),"StackStatus":"ROLLBACK_COMPLETE"}],"NextToken":"more"}),
                            )),
                            ("missing-name", 0) => Some(Ok(
                                json!({"Stacks":[{"StackId":id(1),"StackStatus":"ROLLBACK_COMPLETE"}]}),
                            )),
                            ("missing-status", 1) => {
                                Some(Ok(json!({"Stacks":[{"StackName":STACK,"StackId":id(1)}]})))
                            }
                            ("identity", 1) => answer(id(2), "ROLLBACK_COMPLETE"),
                            ("status", 1) => answer(id(1), "UPDATE_IN_PROGRESS"),
                            ("replacement", 2) => answer(id(2), "CREATE_COMPLETE"),
                            _ => None,
                        }
                    });
                    run(&w, &aws, &FakeSay::default()).unwrap_err();
                    let expected =
                        if matches!(step, "wait" | "missing-name" | "partial" | "missing-status") {
                            SetupCause::Deploy
                        } else {
                            SetupCause::StackStuck
                        };
                    assert_eq!(cause(&w), Some(expected), "{step}");
                    assert_eq!(
                        asked_to_remove(&aws),
                        matches!(step, "wait" | "replacement"),
                        "{step}"
                    );
                    if step == "wait" {
                        assert!(aws.stack_calls().last().unwrap().starts_with("wait "));
                    }
                    if matches!(step, "foreign" | "partial" | "missing-name") {
                        assert_eq!(aws.stack_calls().len(), 1);
                    }
                }
            }

            #[test]
            fn a_new_run_rechecks_offerings_and_tries_the_last_full_zone_last() {
                let w = new_host("full-last");
                let first = Cloud::new(&w, offerings(&LADDER, &["us-east-2a"]), &[Some(FULL)]);
                run(&w, &first, &FakeSay::default()).unwrap_err();
                assert_eq!(cause(&w), no_capacity(&["us-east-2a"]));
                let second = Cloud::new(
                    &w,
                    offerings(&LADDER, &ZONES),
                    &[Some(FULL), Some(FULL), None],
                );
                let _ = run(&w, &second, &FakeSay::default());
                let deploys: Vec<_> = second
                    .stack_calls()
                    .into_iter()
                    .filter(|s| s.starts_with("deploy "))
                    .collect();
                assert_eq!(
                    deploys,
                    [
                        format!("deploy SubnetId={SUBNET_2B}"),
                        format!("deploy SubnetId={SUBNET_2C}"),
                        format!("deploy SubnetId={SUBNET_2A}"),
                    ]
                );
            }

            #[test]
            fn a_throttled_deploy_cannot_create_over_a_stack_that_has_started_to_change() {
                for changed in ["CREATE_IN_PROGRESS", "CREATE_COMPLETE", "ROLLBACK_COMPLETE"] {
                    let w = new_host("throttle-change");
                    let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                    let deployed = Cell::new(false);
                    aws.instead = Box::new(move |line| {
                        if line.starts_with("cloudformation deploy ") {
                            assert!(!deployed.replace(true), "The deploy was repeated");
                            return Some(Err(AwsError::Failed(
                                "An error occurred (Throttling)".into(),
                            )));
                        }
                        if deployed.get() && line.contains(" describe-stacks ") {
                            return Some(status(changed));
                        }
                        None
                    });
                    run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert!(!asked_to_remove(&aws));
                    assert!(
                        deploy_lines(&w)
                            .iter()
                            .any(|l| l.starts_with("deploy throttled "))
                    );
                    assert!(
                        (Duration::from_secs(1)..Duration::from_secs(3)).contains(&w.clock.now())
                    );
                }
            }

            #[test]
            fn a_throttle_cannot_claim_an_old_or_unrelated_review() {
                for (operation, seconds) in [
                    ("DescribeStacks", Some(5)),
                    ("DescribeChangeSet", Some(-60)),
                    ("DescribeChangeSet", None),
                ] {
                    let w = new_host("old-review");
                    let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                    let deployed = Cell::new(false);
                    aws.instead = Box::new(move |line| {
                        if line.starts_with("cloudformation deploy ") {
                            assert!(!deployed.replace(true));
                            return Some(Err(AwsError::Failed(format!(
                                "Throttling in {operation}"
                            ))));
                        }
                        if deployed.get() && line.contains(" describe-stacks ") {
                            return Some(Ok(json!({"Stacks": [{
                                "StackName": STACK, "StackId": id(1), "StackStatus": "REVIEW_IN_PROGRESS",
                                "CreationTime": seconds.map(|s| agentspace_state::format_time(agentspace_state::now() + s))
                            }]})));
                        }
                        None
                    });
                    run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert!(!asked_to_remove(&aws));
                    assert!(
                        deploy_lines(&w)
                            .iter()
                            .any(|l| l.ends_with("The review could not be tied to this deploy."))
                    );
                }
            }

            /// Each host has its own clock and its own AWS. Count the delay that a run requests,
            /// independent of how long scheduling the twenty simultaneous requests takes.
            #[test]
            fn twenty_throttled_creations_start_in_the_suggested_zone_in_one_run() {
                let start = std::sync::Barrier::new(20);
                std::thread::scope(|scope| {
                    for n in 0..20 {
                        let start = &start;
                        scope.spawn(move || {
                            start.wait();
                            let w = new_host(&format!("wave-{n}"));
                            let full = "InsufficientInstanceCapacity. Try choosing us-east-2c.";
                            let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(full), None]);
                            let throttled = Cell::new(false);
                            let in_review = Cell::new(false);
                            aws.instead = Box::new(move |line| {
                                if line.starts_with("cloudformation deploy ") {
                                    if !throttled.replace(true) {
                                        in_review.set(true);
                                        return Some(Err(AwsError::Failed(
                                            "Throttling when calling DescribeChangeSet: Rate exceeded".into(),
                                        )));
                                    }
                                    in_review.set(false);
                                }
                                if in_review.get() && line.contains(" describe-stacks ") {
                                    return Some(Ok(json!({"Stacks": [{
                                        "StackName": STACK, "StackId": id(1), "StackStatus": "REVIEW_IN_PROGRESS", "CreationTime": agentspace_state::format_time(agentspace_state::now()+5)
                                    }]})));
                                }
                                None
                            });
                            let _ = run(&w, &aws, &FakeSay::default());
                            let deploys: Vec<_> = aws.stack_calls().into_iter().filter(|s| s.starts_with("deploy ")).collect();
                            assert_eq!(deploys, [
                                format!("deploy SubnetId={SUBNET_2A}"),
                                format!("deploy SubnetId={SUBNET_2A}"),
                                format!("deploy SubnetId={SUBNET_2C}"),
                            ]);
                            assert!(log_lines(&w).iter().any(|l| l == "start done"));
                            assert_eq!(aws.left(), Some(2));
                            assert!((Duration::from_secs(1)..Duration::from_secs(3)).contains(&w.clock.now()));
                        });
                    }
                });
            }

            #[test]
            fn a_review_reused_after_throttling_does_not_own_a_different_stack() {
                let w = new_host("review-id");
                let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL)]);
                let throttled = Cell::new(false);
                let in_review = Cell::new(false);
                aws.instead = Box::new(move |line| {
                    if line.starts_with("cloudformation deploy ") {
                        if !throttled.replace(true) {
                            in_review.set(true);
                            return Some(Err(AwsError::Failed(
                                "ThrottlingException in DescribeChangeSet".into(),
                            )));
                        }
                        in_review.set(false);
                    }
                    if in_review.get() && line.contains(" describe-stacks ") {
                        return Some(Ok(
                            json!({"Stacks": [{"StackName": STACK, "StackId": id(2), "StackStatus": "REVIEW_IN_PROGRESS", "CreationTime": agentspace_state::format_time(agentspace_state::now()+5)}]}),
                        ));
                    }
                    None
                });
                run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert!(deploy_lines(&w).iter().any(|l| {
                    l.ends_with("The creation's event is not of the stack this try reviewed.")
                }));
                assert!(!asked_to_remove(&aws));
                assert_eq!(aws.left(), Some(1));
            }

            /// A failed operation that is no creation, or one that began before this try's deploy, is not
            /// this try's, and its stack is left. One that began within the 60 seconds the log's reason
            /// allows for is still told, and an older one gives no reason to act on at all.
            #[test]
            fn a_stack_whose_operation_is_not_this_trys_creation_is_left() {
                let events = |from_now: i64, begun: &'static str| -> Instead {
                    Box::new(move |line| {
                        line.contains(" describe-stack-events ").then(|| {
                            let mut events = creation_events(&id(1), FULL, from_now);
                            events["StackEvents"][3]["ResourceStatus"] = json!(begun);
                            Ok(events)
                        })
                    })
                };
                let aws = is_left(
                    "kept-update",
                    events(1, "UPDATE_IN_PROGRESS"),
                    Some("The operation that failed is not a creation."),
                );
                assert!(!asked_to_remove(&aws));
                for just_before in [-1, -30] {
                    let aws = is_left(
                        "kept-just-before",
                        events(just_before, "CREATE_IN_PROGRESS"),
                        Some("The creation began before this try's deploy."),
                    );
                    assert!(!asked_to_remove(&aws), "{just_before}");
                }
                let aws = is_left("kept-older", events(-120, "CREATE_IN_PROGRESS"), None);
                assert!(!asked_to_remove(&aws));
            }

            /// A creation that failed for anything else, the vCPU limit among it, is left as it is, with no
            /// read of it by its ID.
            #[test]
            fn a_stack_that_failed_for_anything_else_is_left() {
                for reason in [
                    VCPU_EVENT,
                    "Template error: instance of Fn::GetAtt references undefined resource Role",
                ] {
                    let aws = is_left(
                        "kept-else",
                        Box::new(move |line| {
                            line.contains(" describe-stack-events ")
                                .then(|| Ok(creation_events(&id(1), reason, 1)))
                        }),
                        None,
                    );
                    assert!(
                        aws.stack_calls()
                            .last()
                            .unwrap()
                            .starts_with("describe-stack-events ")
                    );
                    assert_eq!(aws.left(), Some(1));
                }
            }

            /// A stack whose ID is not of this stack's name, does not answer with itself, or is not at
            /// `ROLLBACK_COMPLETE`, or that cannot be read, is left.
            #[test]
            fn a_stack_its_id_does_not_show_rolled_back_is_left() {
                let by_id = |answer: Result<Value, AwsError>| -> Instead {
                    let line = format!(
                        "cloudformation describe-stacks [json] --stack-name | {}",
                        id(1)
                    );
                    Box::new(move |l| (l == line).then(|| answer.clone()))
                };
                let answer = |of: &str, status: &str| {
                    Ok(
                        json!({"Stacks": [{"StackName": STACK, "StackId": of, "StackStatus": status}]}),
                    )
                };
                let other = "The stack's ID did not answer with that same stack.";
                let moved_on = "The stack is not ROLLBACK_COMPLETE.";
                for (answer, kept) in [
                    (answer(&id(2), "ROLLBACK_COMPLETE"), other),
                    (Ok(Value::Null), "The stack's identity could not be read."),
                    (answer(&id(1), "ROLLBACK_FAILED"), moved_on),
                    (answer(&id(1), "CREATE_COMPLETE"), moved_on),
                    (answer(&id(1), "DELETE_COMPLETE"), moved_on),
                    (
                        Err(AwsError::Failed(format!(
                            "Stack with id {} is not yours",
                            id(1)
                        ))),
                        "Stack with id agentspace-host-example is not yours",
                    ),
                ] {
                    let aws = is_left("kept-status", by_id(answer), Some(kept));
                    assert!(!asked_to_remove(&aws), "{kept}");
                }
                for of in [
                    id(1).replace(STACK, "agentspace-host-example-2"),
                    STACK.to_string(),
                ] {
                    let aws = is_left(
                        "kept-name",
                        Box::new(move |line| {
                            line.contains(" describe-stack-events ")
                                .then(|| Ok(creation_events(&of, FULL, 1)))
                        }),
                        Some("The creation's event holds no ID of this stack."),
                    );
                    assert!(!asked_to_remove(&aws));
                }
            }

            /// A removal, or its wait, that fails ends the run as any failed deploy, its text logged with
            /// the stack's name for its ID. **The stack is not said to be left**, since AWS may have taken
            /// the removal.
            #[test]
            fn a_removal_that_fails_ends_the_run_with_no_other_zone_tried() {
                for step in [" delete-stack ", " wait "] {
                    let why = format!("Denied for {STACK}");
                    let said = format!("Stack '{STACK}' was not seen removed: {why}");
                    let aws = ends_the_run(
                        "unremoved",
                        Box::new(move |line| {
                            line.contains(step)
                                .then(|| Err(AwsError::Failed(format!("Denied for {}", id(1)))))
                        }),
                        Some((&why, ("unremoved", said))),
                    );
                    assert!(asked_to_remove(&aws));
                    let last = aws.stack_calls().pop().unwrap();
                    assert!(last.starts_with(step.trim_start()), "{last}");
                }
            }

            /// A stack somebody else made under the name once this try's was gone is never touched, and one
            /// that cannot be looked for ends the run with that read's own failure.
            #[test]
            fn a_stack_made_between_two_tries_is_left() {
                let second_look = |answer: Result<Value, AwsError>| -> Instead {
                    let looks = Cell::new(0);
                    let line =
                        format!("cloudformation describe-stacks [json] --stack-name | {STACK}");
                    Box::new(move |l| {
                        (l == line && looks.replace(looks.get() + 1) == 1).then(|| answer.clone())
                    })
                };
                let aws = is_left(
                    "kept-between",
                    second_look(status("CREATE_IN_PROGRESS")),
                    Some("A stack of that name was made since the last try."),
                );
                let removals = aws.stack_calls();
                assert_eq!(
                    removals
                        .iter()
                        .filter(|c| c.starts_with("delete-stack "))
                        .count(),
                    1
                );

                let w = new_host("look-failed");
                let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL)]);
                aws.instead = second_look(Err(AwsError::Failed("Throttled".into())));
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(f.message, "agentspace: Throttled");
                assert_eq!(cause(&w), Some(SetupCause::Deploy));
            }

            /// A second zone that fails for another reason, or whose stack is made and cannot be read back,
            /// ends the run as it would have in the first, and its stack is not removed.
            #[test]
            fn a_second_zones_other_failure_is_its_own_and_its_stack_is_left() {
                let w = new_host("second-else");
                let ends = [Some(FULL), Some(VCPU_EVENT)];
                let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &ends);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(f, crate::step_failed(DEPLOY_FAILED));
                assert_eq!(
                    deploy_lines(&w),
                    [
                        &format!("deploy aws reason={FULL}"),
                        "deploy full type=c9g.large zone=us-east-2a",
                        "deploy removed stack=agentspace-host-example",
                        &format!("deploy aws reason={VCPU_EVENT}"),
                        "deploy failed type=c9g.large reason=Stack deploy failed; see the stack events in the console.",
                    ]
                );
                assert_eq!((aws.left(), cause(&w)), (Some(2), Some(SetupCause::Deploy)));

                let w = new_host("second-unread");
                let mut aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL), None]);
                let by_name =
                    format!("cloudformation describe-stacks [json] --stack-name | {STACK}");
                let looks = Cell::new(0);
                aws.instead = Box::new(move |l| {
                    (l == by_name && looks.replace(looks.get() + 1) == 2)
                        .then(|| Err(AwsError::Failed("Throttled".into())))
                });
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(f.message, "agentspace: Throttled");
                assert_eq!((aws.left(), cause(&w)), (Some(2), Some(SetupCause::Deploy)));
                assert_eq!(
                    deploy_lines(&w).last().unwrap(),
                    "deploy failed type=c9g.large reason=Throttled"
                );
            }

            /// Every call about the stack a creation made names the region it was made in, and the read of a
            /// host's zone the host's own, whichever region is current.
            #[test]
            fn every_call_names_the_region_of_the_stack() {
                let w = new_host("full-region");
                set_regions(&w, "us-east-1", vec![east_1(), east_2()]);
                let offered = offerings(&LADDER, &["us-east-1a", "us-east-1b"]);
                let aws = Cloud::new(&w, offered, &[Some(FULL), Some(FULL)]);
                run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(cause(&w), no_capacity(&["us-east-1a", "us-east-1b"]));
                assert_eq!(aws.left(), None);
                let regions = aws.regions.borrow();
                // The first existence check looks where the record says, before a region is chosen.
                assert_eq!(
                    regions[0],
                    ("describe-stacks".to_string(), "us-east-2".to_string())
                );
                assert!(
                    regions[1..].iter().all(|(_, r)| r == "us-east-1"),
                    "{regions:?}"
                );

                let (w, aws) = resized("resize-region", FULL, "UPDATE_ROLLBACK_COMPLETE");
                set_record_region(&w, Some("us-east-1"));
                run(&w, &aws, &FakeSay::default()).unwrap_err();
                let regions = aws.regions.borrow();
                assert_eq!(
                    aws.lines.borrow().last().map(String::as_str),
                    Some(PLACE_CALL)
                );
                assert!(regions.iter().all(|(_, r)| r == "us-east-1"), "{regions:?}");
            }

            /// A person's `deploy` that meets the same reads no events, removes nothing and tries no other
            /// zone.
            #[test]
            fn a_persons_deploy_reads_removes_and_tries_nothing_more() {
                let w = new_host("full-person");
                let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL)]);
                let f = w.run(|seams| {
                    let env = CaEnv::default();
                    let say = FakeSay::default();
                    crate::deploy::host_stack(
                        &w.ctx,
                        &env,
                        PROJECT,
                        Some("m9g.large"),
                        &say,
                        &aws,
                        seams,
                    )
                });
                assert_eq!(f.unwrap_err(), crate::step_failed(DEPLOY_FAILED));
                assert_eq!(
                    aws.stack_calls(),
                    [
                        "describe-stacks [json] <name>".to_string(),
                        "describe-stacks [json] agentspace-shared".to_string(),
                        format!("deploy SubnetId={SUBNET_2A}"),
                    ]
                );
                assert_eq!((aws.left(), cause(&w)), (Some(1), None));
            }

            /// The place of `PROJECT`'s host, as the read by its stack's tag gives it.
            fn placed(zone: &str, instance_type: Option<&str>) -> Value {
                let mut instance = json!({"Placement": {"AvailabilityZone": zone}});
                if let Some(t) = instance_type {
                    instance["InstanceType"] = json!(t);
                }
                json!({"Reservations": [{"Instances": [instance]}]})
            }

            const PLACE_CALL: &str = "ec2 describe-instances [json] --filters | Name=tag:project,Values=agentspace-host-example | Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped";

            /// A `ready` host in us-east-2 with a `pending` `l` lease, whose update fails for `reason`, its
            /// newest event `newest`.
            fn resized(name: &str, reason: &str, newest: &str) -> (World, Cloud) {
                let w = new_host(name);
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                let leases = vec![pending(1, "l")];
                let bytes =
                    agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
                std::fs::write(home(&w).join(".agentspace").join("leases.json"), bytes).unwrap();
                let mut aws = Cloud::new(&w, Value::Null, &[]);
                *aws.live.borrow_mut() = Some((id(1), "UPDATE_COMPLETE", None));
                let mut events = vcpu_events_at(0).unwrap();
                events["StackEvents"][0]["ResourceStatus"] = json!(newest);
                events["StackEvents"][2]["ResourceStatusReason"] = json!(reason);
                aws.instead = Box::new(move |line| {
                    if line.starts_with("cloudformation deploy ") {
                        return Some(Err(AwsError::Failed("boom".into())));
                    }
                    line.contains(" describe-stack-events ")
                        .then(|| Ok(events.clone()))
                });
                aws.zoned.counted = placed("us-east-2b", Some("m9g.large"));
                (w, aws)
            }

            /// A throttled update may retry only on the same stack. A change in flight,
            /// absence, or a different ID never turns it into a creation.
            #[test]
            fn a_throttled_update_needs_the_same_stack_in_an_updatable_state() {
                for (answer, attempts) in [
                    (Some((1, "UPDATE_COMPLETE")), 2),
                    (Some((1, "UPDATE_IN_PROGRESS")), 1),
                    (Some((2, "UPDATE_COMPLETE")), 1),
                    (None, 1),
                ] {
                    let (w, mut aws) = resized("update-throttle", FULL, "UPDATE_COMPLETE");
                    let tried = Cell::new(false);
                    aws.instead = Box::new(move |line| {
                        if line.starts_with("cloudformation deploy ") {
                            tried.set(true);
                            return Some(Err(AwsError::Failed("Rate exceeded".into())));
                        }
                        if tried.get() && line.contains(" describe-stacks ") {
                            return Some(match answer {
                                None => missing(),
                                Some((n, state)) => Ok(json!({"Stacks": [{
                                    "StackName": STACK, "StackId": id(n), "StackStatus": state,
                                }]})),
                            });
                        }
                        None
                    });
                    run(&w, &aws, &FakeSay::default()).unwrap_err();
                    let calls = aws.stack_calls();
                    assert_eq!(
                        calls
                            .iter()
                            .filter(|c| *c == "deploy with no subnet")
                            .count(),
                        attempts
                    );
                    assert_eq!(
                        calls.iter().filter(|c| c.starts_with("deploy ")).count(),
                        attempts
                    );
                    assert!(!asked_to_remove(&aws));
                    assert!(
                        !deploy_lines(&w)
                            .iter()
                            .any(|l| l.contains("in the console"))
                    );
                }
            }

            /// A resize AWS has no host free for names the type it asked for, not the one the host has, and
            /// the zone the host is in; its message is as before, and nothing is removed.
            #[test]
            fn a_resize_with_no_host_free_is_noted_with_the_hosts_zone() {
                let (w, aws) = resized("resize-full", FULL, "UPDATE_ROLLBACK_COMPLETE");
                let say = FakeSay::default();
                let f = run(&w, &aws, &say).unwrap_err();
                assert_eq!(f, crate::step_failed(DEPLOY_FAILED));
                assert_eq!(
                    aws.lines.borrow().last().map(String::as_str),
                    Some(PLACE_CALL)
                );
                assert!(!asked_to_remove(&aws));
                assert_eq!(
                    deploy_lines(&w),
                    [
                        &format!("deploy aws reason={FULL}"),
                        "deploy full type=c9g.2xlarge zone=us-east-2b",
                        "deploy failed type=c9g.2xlarge reason=Stack deploy failed; see the stack events in the console.",
                    ]
                );
                assert_eq!(
                    cause(&w),
                    Some(SetupCause::NoCapacity {
                        instance_type: "c9g.2xlarge".to_string(),
                        zones: vec!["us-east-2b".to_string()],
                    })
                );
                assert_eq!(record(&w, PROJECT).state, HostState::Ready);
                let want = "progress: AWS has no c9g.2xlarge host free in us-east-2b.";
                assert!(say.lines().iter().any(|l| l == want));
            }

            /// A read of the host's zone that fails, or gives a zone no note can hold, leaves the zone out
            /// and changes nothing else.
            #[test]
            fn a_resize_whose_zone_cannot_be_read_is_noted_without_it() {
                for place in [Value::Null, placed("us east", None)] {
                    let (w, mut aws) = resized("resize-place", FULL, "UPDATE_ROLLBACK_COMPLETE");
                    aws.zoned.counted = place;
                    let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert_eq!(f, crate::step_failed(DEPLOY_FAILED));
                    assert_eq!(deploy_lines(&w)[1], "deploy full type=c9g.2xlarge");
                    assert_eq!(
                        cause(&w),
                        Some(SetupCause::NoCapacity {
                            instance_type: "c9g.2xlarge".to_string(),
                            zones: Vec::new(),
                        })
                    );
                }
            }

            /// A resize whose rollback failed too, and not for want of a free host, and one past the vCPU
            /// limit, which no other time or zone cures, stay the `deploy` step's, with no more read.
            #[test]
            fn a_resize_not_rolled_back_or_past_the_vcpu_limit_stays_the_steps() {
                for (reason, newest) in [
                    (FULL, "UPDATE_ROLLBACK_FAILED"),
                    (VCPU_EVENT, "UPDATE_ROLLBACK_COMPLETE"),
                ] {
                    let (w, aws) = resized("resize-other", reason, newest);
                    let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert_eq!(f, crate::step_failed(DEPLOY_FAILED), "{newest}");
                    assert_eq!(cause(&w), Some(SetupCause::Deploy), "{newest}");
                    let lines = deploy_lines(&w);
                    assert_eq!(lines.len(), 2, "{lines:?}");
                    assert!(
                        !aws.lines.borrow().iter().any(|l| l == PLACE_CALL),
                        "{newest}"
                    );
                }
            }

            /// D252 A4: a run whose creation is refused for want of a network in the current region is noted
            /// `no-network` with that region: another region with none listed, and us-east-2 with none listed
            /// and no stack-parameters.json, which would name one. The message, the log's line and the calls
            /// are what they were.
            #[test]
            fn a_run_in_a_region_with_no_network_is_noted_with_the_region() {
                for region in ["us-east-1", "us-east-2"] {
                    let w = new_host("no-network");
                    let params = home(&w).join(".agentspace").join("stack-parameters.json");
                    let message = if region == "us-east-1" {
                        set_regions(&w, region, vec![east_2()]);
                        "agentspace: Region 'us-east-1' has no network; run 'agentspace-operator network -Region us-east-1' first.".to_string()
                    } else {
                        set_regions(&w, region, vec![east_1()]);
                        std::fs::remove_file(&params).unwrap();
                        format!(
                            "agentspace: Missing {}; copy infra\\stack-parameters.example.json and fill it in.",
                            std::path::absolute(&params).unwrap().display()
                        )
                    };
                    let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                    let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert_eq!(f, crate::step_failed(&message), "{region}");
                    assert_eq!(
                        cause(&w),
                        Some(SetupCause::NoNetwork {
                            region: region.to_string()
                        })
                    );
                    let reason = message.strip_prefix("agentspace: ").unwrap();
                    assert_eq!(
                        deploy_lines(&w),
                        [format!("deploy failed type=c9g.large reason={reason}")]
                    );
                    assert_eq!(aws.stack_calls(), ["describe-stacks [json] <name>"]);
                    assert_eq!(aws.lines.borrow().len(), 1, "{region}");
                    assert_eq!(record(&w, PROJECT).state, HostState::Failed);
                }
            }

            /// Beside them, the fault of a file stays the `deploy` step's: a stack-parameters.json that is there
            /// and cannot be used, and a regions.json that is not valid. With a network listed
            /// for us-east-2, as `network -Region us-east-2` lists it, a run with no such file goes on.
            #[test]
            fn a_file_that_cannot_be_used_stays_the_deploy_steps_and_a_listed_network_needs_none() {
                let w = new_host("no-network-file");
                let dot = home(&w).join(".agentspace");
                let params = dot.join("stack-parameters.json");
                let listed = std::fs::read(regions_path(&home(&w))).unwrap();
                set_regions(&w, "us-east-2", vec![]);
                for text in ["{", r#"{"version":0,"parameters":{"VpcId":"VPC_X"}}"#] {
                    std::fs::write(&params, text).unwrap();
                    let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                    run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert_eq!(cause(&w), Some(SetupCause::Deploy), "{text}");
                }
                std::fs::remove_file(&params).unwrap();
                std::fs::write(regions_path(&home(&w)), "{").unwrap();
                let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[]);
                run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(cause(&w), Some(SetupCause::Deploy));

                std::fs::write(regions_path(&home(&w)), listed).unwrap();
                let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[None]);
                let _ = run(&w, &aws, &FakeSay::default());
                assert_eq!(aws.left(), Some(1), "The stack was made");
            }

            /// An update that passed no type, on a host whose type is not known from anywhere, has none to
            /// name: no `full` line, and the cause stays the step's.
            #[test]
            fn an_update_with_no_type_known_stays_the_steps() {
                let (w, mut aws) = resized("resize-no-type", FULL, "UPDATE_ROLLBACK_COMPLETE");
                let state = agentspace_state::StateFile { leases: Vec::new() };
                let bytes = agentspace_state::serialize(&state).unwrap();
                std::fs::write(home(&w).join(".agentspace").join("leases.json"), bytes).unwrap();
                aws.zoned.counted = placed("us-east-2b", None);
                assert_eq!(record(&w, PROJECT).instance_type, None);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(f, crate::step_failed(DEPLOY_FAILED));
                assert_eq!(
                    aws.lines.borrow().last().map(String::as_str),
                    Some(PLACE_CALL)
                );
                assert_eq!(deploy_lines(&w).len(), 2, "{:?}", deploy_lines(&w));
                assert_eq!(cause(&w), Some(SetupCause::Deploy));
            }

            /// AWS's text for a start with no host free, as #0565 met it.
            const START_FULL: &str = "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity.";

            /// A `ready` host whose stack is as it should be and whose stopped instance's start fails for
            /// `reason`.
            fn stopped(name: &str, reason: &str, quick: bool) -> (World, Cloud) {
                let w = with_ca(World::new(name).with_deploy_files()).printable();
                quick_start::seed(&w, HostState::Ready, |r| {
                    if !quick {
                        r.fingerprint = None;
                        r.full_run_at = None;
                    }
                });
                let mut aws = Cloud::new(&w, Value::Null, &[]);
                *aws.live.borrow_mut() = Some((id(1), "UPDATE_COMPLETE", None));
                aws.instead = Box::new(|line| {
                    line.starts_with("cloudformation deploy ")
                        .then(|| Ok(Value::Null))
                });
                aws.zoned.counted = placed("us-east-2c", Some("m9g.4xlarge"));
                *aws.zoned.inner.inner.describe.borrow_mut() = stopped_instance();
                *aws.zoned.inner.inner.start.borrow_mut() = Err(AwsError::Failed(reason.into()));
                (w, aws)
            }

            fn start_full(instance_type: &str, zones: &[&str]) -> Option<SetupCause> {
                Some(SetupCause::NoCapacity {
                    instance_type: instance_type.to_string(),
                    zones: zones.iter().map(|z| z.to_string()).collect(),
                })
            }

            /// A full run's start AWS has no host free for names the instance's own type and zone, before its
            /// failed line, and its message is AWS's as before. With no answer from the read, the type is the
            /// record's and no zone is named.
            #[test]
            fn a_full_runs_start_with_no_host_free_is_noted() {
                for (place, full, noted) in [
                    (
                        placed("us-east-2c", Some("m9g.4xlarge")),
                        "start full type=m9g.4xlarge zone=us-east-2c".to_string(),
                        start_full("m9g.4xlarge", &["us-east-2c"]),
                    ),
                    (
                        Value::Null,
                        format!("start full type={STACK_TYPE}"),
                        start_full(STACK_TYPE, &[]),
                    ),
                    // A type no note can hold is not taken.
                    (
                        placed("us-east-2c", Some("M9G 4xlarge")),
                        format!("start full type={STACK_TYPE} zone=us-east-2c"),
                        start_full(STACK_TYPE, &["us-east-2c"]),
                    ),
                ] {
                    let (w, mut aws) = stopped("start-full", START_FULL, false);
                    aws.zoned.counted = place;
                    let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                    assert_eq!(f.message, format!("agentspace: {START_FULL}"));
                    assert_eq!(
                        aws.lines.borrow().last().map(String::as_str),
                        Some(PLACE_CALL)
                    );
                    let lines = log_lines(&w);
                    assert_eq!(
                        lines[lines.len() - 3..],
                        [
                            "deploy done".to_string(),
                            full,
                            format!("start failed reason={START_FULL}"),
                        ]
                    );
                    assert_eq!(cause(&w), noted);
                }
            }

            /// A quick start AWS has no host free for ends the run, with no full run after it, and leaves
            /// the record as it was, so the next run is a quick start again. One that fails otherwise goes on
            /// in full as before.
            #[test]
            fn a_quick_start_with_no_host_free_ends_the_run() {
                let (w, aws) = stopped("quick-full", START_FULL, true);
                let before = record(&w, PROJECT);
                let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert_eq!(f.message, format!("agentspace: {START_FULL}"));
                assert_eq!(aws.stack_calls(), [""; 0]);
                assert_eq!(
                    log_lines(&w),
                    [
                        "run begun",
                        "quick begun",
                        "start full type=m9g.4xlarge zone=us-east-2c",
                        &format!("quick failed reason={START_FULL}"),
                    ]
                );
                assert_eq!(cause(&w), start_full("m9g.4xlarge", &["us-east-2c"]));
                let after = record(&w, PROJECT);
                assert_eq!(
                    (after.state, after.fingerprint, after.full_run_at),
                    (before.state, before.fingerprint, before.full_run_at)
                );

                let (w, aws) = stopped("quick-other", VCPU_START, true);
                run(&w, &aws, &FakeSay::default()).unwrap_err();
                assert!(log_lines(&w).iter().any(|l| l == "deploy done"));
                assert_eq!(cause(&w), Some(SetupCause::Start));
                assert!(!aws.lines.borrow().iter().any(|l| l == PLACE_CALL));
            }

            /// What a new host's stack is given of the stack `agentspace-shared` (operator.md, What a new host
            /// shares; D244 B1; #0646), through a creating deploy, a provisioning run and an update. Every ID and
            /// name here is made up, in AWS's shapes.
            mod shared {
                use super::*;

                const LINUX: &str = "agentspace-shared-LinuxInstanceProfile-0Aa1Bb2Cc3Dd";
                const WINDOWS: &str = "agentspace-shared-WindowsInstanceProfile-0Ee1Ff2Gg3Hh";
                const GROUP: &str = "sg-0123456789abcdef0";
                const SHORT_GROUP: &str = "sg-01234567";
                /// The type that the record of a creation's host holds before it.
                const HELD_TYPE: &str = "m9g.large";
                const OWN: &str = "progress: This host's stack makes its own role and security group, about 2 minutes longer: ";

                /// The shared stack in `status` with `outputs`, each a key and its value.
                fn stack_of(status: &str, outputs: &[(&str, Value)]) -> Value {
                    let outputs: Vec<Value> = outputs
                        .iter()
                        .map(|(key, value)| json!({"OutputKey": key, "OutputValue": value}))
                        .collect();
                    json!({"Stacks": [{"StackName": "agentspace-shared", "StackStatus": status, "Outputs": outputs}]})
                }

                fn four(vpc: &str) -> Vec<(&'static str, Value)> {
                    vec![
                        ("SecurityGroup", json!(GROUP)),
                        ("WindowsInstanceProfile", json!(WINDOWS)),
                        ("VpcId", json!(vpc)),
                        ("LinuxInstanceProfile", json!(LINUX)),
                    ]
                }

                fn usable(vpc: &str) -> Result<Value, AwsError> {
                    Ok(stack_of("CREATE_COMPLETE", &four(vpc)))
                }

                /// A creation of `PROJECT`'s host on `platform`, whose VPC, `VPC_2`, is the parameters file's: its
                /// answer, its calls and the lines it printed.
                fn creates(
                    platform: &str,
                    instance_type: Option<&str>,
                    shared: Result<Value, AwsError>,
                ) -> (Result<String, Failure>, Vec<String>, Vec<String>, World) {
                    let w = with_ca(World::new("shared-create").with_deploy_files());
                    std::fs::write(
        w.home().join(".agentspace").join("stack-parameters.json"),
        format!(r#"{{"version":0,"parameters":{{"VpcId":"{VPC_2}","SubnetId":"{SUBNET_2A}"}}}}"#),
    )
    .unwrap();
                    let key = seed_on(&w, platform);
                    // Which step 4 of a deploy given a type takes out before it deploys.
                    let mut hosts = agentspace_hosts::read(&home(&w)).unwrap();
                    hosts.hosts.last_mut().unwrap().instance_type = Some(HELD_TYPE.to_string());
                    let held = agentspace_hosts::lock(&home(&w)).unwrap();
                    agentspace_hosts::write(&home(&w), &hosts, &held).unwrap();
                    drop(held);
                    let aws = ScriptedAws::new(vec![missing(), outputs()]);
                    *aws.shared.borrow_mut() = shared;
                    let say = FakeSay::default();
                    let made = keyed_stack(&w, &aws, &key, instance_type, &say);
                    (made, aws.calls(), say.lines(), w)
                }

                /// The one `cloudformation deploy` among `calls`.
                fn the_deploy(calls: &[String]) -> &String {
                    let deploys: Vec<&String> = calls
                        .iter()
                        .filter(|c| c.starts_with("cloudformation deploy "))
                        .collect();
                    assert_eq!(deploys.len(), 1, "One deploy");
                    deploys[0]
                }

                fn holds_what_is_shared(line: &str) -> bool {
                    [LINUX, WINDOWS, GROUP, VPC_1, VPC_2, "arn:", "Shared"]
                        .iter()
                        .any(|id| line.contains(id))
                }

                /// A usable stack gives a host its own system's profile and the group, in that order, after the
                /// image and the platform's other parameters and before the type, and no line says a word of it.
                #[test]
                fn a_new_host_on_each_platform_is_given_its_systems_profile_and_the_group() {
                    for (platform, instance_type, profile, before, last) in [
                        ("linux/arm64", None, LINUX, "ImageId=ami-0a0a0a0a", ""),
                        (
                            "linux/arm64",
                            Some("c9g.xlarge"),
                            LINUX,
                            "ImageId=ami-0a0a0a0a",
                            " | InstanceType=c9g.xlarge",
                        ),
                        (
                            "linux/amd64",
                            None,
                            LINUX,
                            "ImageId=ami-0a0a0a0a",
                            " | InstanceType=m8a.xlarge",
                        ),
                        (
                            "windows/amd64",
                            None,
                            WINDOWS,
                            "HostOs=windows",
                            " | InstanceType=m8a.4xlarge",
                        ),
                    ] {
                        let (made, calls, said, _w) =
                            creates(platform, instance_type, usable(VPC_2));
                        assert_eq!(made.unwrap(), ID);
                        assert!(
            the_deploy(&calls).ends_with(&format!(
                " | {before} | SharedInstanceProfile={profile} | SharedSecurityGroup={GROUP}{last}"
            )),
            "{platform}"
        );
                        assert_eq!(calls.iter().filter(|c| *c == SHARED_READ).count(), 1);
                        assert!(!said.iter().any(|l| l.starts_with(OWN)), "{said:?}");
                        assert!(!said.iter().any(|l| holds_what_is_shared(l)));
                    }
                }

                /// Each status a stack can be used in, and each form its values can have.
                #[test]
                fn every_sound_stack_is_used() {
                    let with = |key: &str, value: String| {
                        let mut outputs = four(VPC_2);
                        outputs.iter_mut().find(|(k, _)| *k == key).unwrap().1 = json!(value);
                        // Another output is nobody's matter.
                        outputs.push(("Another", json!(7)));
                        stack_of("CREATE_COMPLETE", &outputs)
                    };
                    for (answer, group) in [
                        (stack_of("UPDATE_COMPLETE", &four(VPC_2)), GROUP),
                        (stack_of("UPDATE_ROLLBACK_COMPLETE", &four(VPC_2)), GROUP),
                        (with("SecurityGroup", SHORT_GROUP.to_string()), SHORT_GROUP),
                        (
                            with(
                                "WindowsInstanceProfile",
                                format!("agentspace-shared-{}", "x".repeat(110)),
                            ),
                            GROUP,
                        ),
                    ] {
                        let (made, calls, said, _w) = creates("linux/arm64", None, Ok(answer));
                        assert_eq!(made.unwrap(), ID);
                        assert!(the_deploy(&calls).ends_with(&format!(
                            " | SharedInstanceProfile={LINUX} | SharedSecurityGroup={group}"
                        )));
                        assert!(!said.iter().any(|l| l.starts_with(OWN)), "{said:?}");
                    }
                }

                /// Every stack that cannot be used costs one line, with its own reason and nothing of the answer, and
                /// neither parameter. The deploy goes on as before v1.19.
                #[test]
                fn a_stack_that_cannot_be_used_is_one_line_and_neither_parameter() {
                    let but = |key: &str, value: Option<Value>| {
                        let mut outputs = four(VPC_2);
                        outputs.retain(|(k, _)| *k != key);
                        if let Some(value) = value {
                            let known = [
                                "LinuxInstanceProfile",
                                "WindowsInstanceProfile",
                                "SecurityGroup",
                                "VpcId",
                            ];
                            let key = known.into_iter().find(|k| *k == key).unwrap();
                            outputs.push((key, value));
                        }
                        Ok(stack_of("CREATE_COMPLETE", &outputs))
                    };
                    let missing_or_not = |k: usize| {
                        format!(
                            "{k} of the 4 outputs of agentspace-shared in us-east-2 are missing or not of their form"
                        )
                    };
                    let twice = {
                        let mut outputs = four(VPC_2);
                        outputs.push(("SecurityGroup", json!(GROUP)));
                        Ok(stack_of("CREATE_COMPLETE", &outputs))
                    };
                    let none = "us-east-2 has no stack agentspace-shared; 'agentspace-operator shared -Region us-east-2' makes one".to_string();
                    let unread = "agentspace-shared in us-east-2 could not be read".to_string();
                    let is = |status: &str| format!("agentspace-shared in us-east-2 is {status}");
                    let cases: Vec<(Result<Value, AwsError>, String)> = vec![
                        (missing(), none.clone()),
                        (Err(AwsError::Failed("Stack DOES NOT EXIST".into())), none),
                        (
                            Err(AwsError::Failed(format!("AccessDenied on {GROUP}"))),
                            unread.clone(),
                        ),
                        (Ok(json!({"Stacks": []})), unread.clone()),
                        (Ok(json!({"Stacks": [{"StackStatus": 7}]})), unread),
                        (
                            Ok(stack_of("ROLLBACK_COMPLETE", &four(VPC_2))),
                            is("ROLLBACK_COMPLETE"),
                        ),
                        (
                            Ok(stack_of("UPDATE_IN_PROGRESS", &four(VPC_2))),
                            is("UPDATE_IN_PROGRESS"),
                        ),
                        (
                            Ok(stack_of("IMPORT_COMPLETE", &four(VPC_2))),
                            is("IMPORT_COMPLETE"),
                        ),
                        // The status comes before the outputs, and a control character never reaches a line.
                        (Ok(stack_of("ODD\n\u{7}", &[])), is("ODD??")),
                        (
                            Ok(json!({"Stacks": [{"StackStatus": "CREATE_COMPLETE"}]})),
                            missing_or_not(4),
                        ),
                        (but("LinuxInstanceProfile", None), missing_or_not(1)),
                        // A host is not given what is right for it alone: the Windows one's name is a Linux host's
                        // matter too.
                        (
                            but("WindowsInstanceProfile", Some(json!("agentspace-shared-"))),
                            missing_or_not(1),
                        ),
                        (
                            but(
                                "LinuxInstanceProfile",
                                Some(json!(format!("agentspace-shared-{}", "x".repeat(111)))),
                            ),
                            missing_or_not(1),
                        ),
                        (
                            but("LinuxInstanceProfile", Some(json!(format!("{LINUX}\n")))),
                            missing_or_not(1),
                        ),
                        (
                            but("LinuxInstanceProfile", Some(json!("agentspace-host-x"))),
                            missing_or_not(1),
                        ),
                        (
                            but("LinuxInstanceProfile", Some(json!("agentspace-shared-a b"))),
                            missing_or_not(1),
                        ),
                        (
                            but("SecurityGroup", Some(json!("sg-0123456"))),
                            missing_or_not(1),
                        ),
                        (
                            but("SecurityGroup", Some(json!("sg-0123456789abcdef01"))),
                            missing_or_not(1),
                        ),
                        (
                            but("SecurityGroup", Some(json!("sg-0123456789ABCDEF0"))),
                            missing_or_not(1),
                        ),
                        (
                            but("SecurityGroup", Some(json!(format!("{GROUP}\n")))),
                            missing_or_not(1),
                        ),
                        (
                            but("SecurityGroup", Some(json!([GROUP]))),
                            missing_or_not(1),
                        ),
                        (but("VpcId", Some(json!("VPC_X"))), missing_or_not(1)),
                        (twice, missing_or_not(1)),
                        // The outputs come before the VPC.
                        (
                            Ok(stack_of("CREATE_COMPLETE", &four(VPC_1)[..3])),
                            missing_or_not(1),
                        ),
                        (
                            usable(VPC_1),
                            "agentspace-shared in us-east-2 is for another VPC".to_string(),
                        ),
                    ];
                    for (shared, reason) in cases {
                        let (made, calls, said, _w) = creates("windows/amd64", None, shared);
                        assert_eq!(made.unwrap(), ID, "{reason}");
                        assert!(
            the_deploy(&calls).ends_with(
                " | ImageId=ami-0a0a0a0a | RootVolumeGiB=100 | HostOs=windows | InstanceType=m8a.4xlarge"
            ),
            "{reason}"
        );
                        assert!(!the_deploy(&calls).contains("Shared"), "{reason}");
                        let told: Vec<&String> =
                            said.iter().filter(|l| l.starts_with(OWN)).collect();
                        // A progress line, which `-Quiet` leaves out.
                        assert_eq!(told, [&format!("{OWN}{reason}.")]);
                        assert!(!said.iter().any(|l| holds_what_is_shared(l)), "{reason}");
                    }
                }

                /// A lost sign-in and an AWS CLI that cannot be started fail the deploy at the read, before the
                /// record is written and before anything is deployed.
                #[test]
                fn a_lost_sign_in_ends_the_deploy_at_the_read() {
                    let not_run = "agentspace: The AWS CLI cannot be run.";
                    for (error, message) in [
                        (AwsError::SignIn, SIGN_IN_MESSAGE),
                        (AwsError::CannotRun(not_run.into()), not_run),
                    ] {
                        let (made, calls, said, w) =
                            creates("linux/arm64", Some("c9g.xlarge"), Err(error));
                        assert_eq!(made.unwrap_err().message, message);
                        assert_eq!(calls.last().unwrap(), SHARED_READ);
                        assert_eq!(calls.len(), 3, "{calls:?}");
                        assert!(said.is_empty(), "{said:?}");
                        assert_eq!(
                            record(&w, PROJECT).instance_type.as_deref(),
                            Some(HELD_TYPE)
                        );
                    }
                }

                /// The read is made in the region the host is made in, and compares the VPC of that region's network.
                #[test]
                fn a_host_in_another_region_reads_that_regions_stack() {
                    for (vpc, shares) in [(VPC_1, true), (VPC_2, false)] {
                        let w = with_ca(World::new("shared-region").with_deploy_files());
                        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
                        set_regions(&w, "us-east-1", vec![east_1(), east_2()]);
                        let aws = Zoned::new(
                            &w,
                            vec![missing(), outputs()],
                            offerings(&LADDER, &["us-east-1a", "us-east-1b"]),
                        );
                        *aws.inner.shared.borrow_mut() = usable(vpc);
                        let say = FakeSay::default();
                        deploy_of(&w, &aws, &say).unwrap();
                        let calls = aws.inner.calls();
                        let at = calls.iter().position(|c| c == SHARED_READ).unwrap();
                        assert_eq!(
                            aws.regions()[at],
                            "cloudformation describe-stacks us-east-1"
                        );
                        assert_eq!(
                            the_deploy(&calls).ends_with(&format!(
                                " | SharedInstanceProfile={LINUX} | SharedSecurityGroup={GROUP}"
                            )),
                            shares
                        );
                        assert_eq!(
                            say.lines().contains(&format!(
                                "{OWN}agentspace-shared in us-east-1 is for another VPC."
                            )),
                            !shares
                        );
                    }
                }

                /// An update reads no shared stack and passes neither parameter, with a type or without one, though
                /// there is a usable one.
                #[test]
                fn an_update_reads_nothing_shared_and_passes_neither() {
                    for instance_type in [None, Some("m9g.2xlarge")] {
                        let w = World::new("shared-update");
                        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                        let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
                        *aws.shared.borrow_mut() = usable(VPC_2);
                        host_stack(&w, &aws, instance_type).unwrap();
                        let calls = aws.calls();
                        assert!(
                            calls
                                .iter()
                                .all(|c| !c.contains("agentspace-shared") && !c.contains("Shared")),
                            "{calls:?}"
                        );
                        let overrides = instance_type.map_or(String::new(), |t| {
                            format!(" | --parameter-overrides | InstanceType={t}")
                        });
                        assert!(
                            calls[1].ends_with(&format!("--tags | project={STACK}{overrides}"))
                        );
                        assert_eq!(calls.len(), 5, "{calls:?}");
                    }
                }

                /// A full zone's next try keeps both, and nothing is read again. The stand-in fails the test on a
                /// second read, and the calls hold one.
                #[test]
                fn the_next_zone_keeps_both_and_reads_nothing_more() {
                    let w = new_host("shared-full");
                    let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL), None]);
                    // The run's stand-in for stacks knows the host's alone, so the shared one is answered before it.
                    let aws = Cloud {
                        instead: Box::new(|line| (line == SHARED_READ).then(|| usable(VPC_2))),
                        ..aws
                    };
                    let say = FakeSay::default();
                    let _ = run(&w, &aws, &say);
                    assert_eq!(aws.left(), Some(2));
                    let lines = aws.lines.borrow();
                    let deploys: Vec<&String> =
                        lines.iter().filter(|l| l.contains(" deploy ")).collect();
                    assert_eq!(deploys.len(), 2);
                    for (deploy, subnet) in deploys.iter().zip([SUBNET_2A, SUBNET_2B]) {
                        assert!(deploy.contains(&format!(" | SubnetId={subnet} | ")));
                        assert!(deploy.contains(&format!(
            " | SharedInstanceProfile={LINUX} | SharedSecurityGroup={GROUP} | InstanceType="
        )));
                    }
                    assert_eq!(lines.iter().filter(|l| *l == SHARED_READ).count(), 1);
                    assert!(!say.lines().iter().any(|l| l.starts_with(OWN)));
                    assert!(!log_lines(&w).iter().any(|l| l.contains("unshared")));
                }

                /// A run's log says why its new host shares nothing, once, however many zones it tries, before
                /// anything else of its `deploy` step. The run's own streams reach nobody when a lease starts it.
                #[test]
                fn a_runs_log_says_why_its_new_host_shares_nothing() {
                    let w = new_host("shared-logged");
                    let aws = Cloud::new(&w, offerings(&LADDER, &ZONES), &[Some(FULL), None]);
                    let say = FakeSay::default();
                    let _ = run(&w, &aws, &say);
                    assert_eq!(aws.left(), Some(2));
                    let lines = log_lines(&w);
                    assert_eq!(lines[..2], ["run begun", UNSHARED]);
                    assert_eq!(lines.iter().filter(|l| l.contains("unshared")).count(), 1);
                    let said = UNSHARED.replace("deploy unshared reason=", "progress: ");
                    assert_eq!(say.lines().iter().filter(|l| **l == said).count(), 1);
                }
            }

            /// A deploy AWS refused, or whose role could not be taken (D215 R1 to R3; #0542).
            mod refused {
                use super::*;

                /// The two texts met on 2026-12-25: at two resources of the `agentspace-requests` stack, and on
                /// a new host's stack itself.
                const TOKEN: &str = "The security token included in the request is invalid";
                const DENIED: &str = "AccessDenied. User doesn't have permission to call ec2:DescribeSubnets. Rollback requested by user.";
                /// The runner's form for a role that cannot be taken (D216 P3), with a made-up reason.
                const ROLE: &str =
                    "The role agentspace-stacks could not be taken: The profile names no role";

                /// The events of a creation refused for `text`, begun `from_now` seconds from now, in the two
                /// shapes met on 2026-12-25: [`TOKEN`] at each resource, and any other text on the stack's own
                /// rollback event alone, with no `_FAILED` event at all.
                fn refused_events(of: &str, text: &str, from_now: i64) -> Value {
                    let at = agentspace_state::format_time(agentspace_state::now() + from_now);
                    let event = |kind: &str, status: &str, reason: Option<&str>| {
                        let mut event = json!({"ResourceType": kind, "StackId": of,
                                               "PhysicalResourceId": "", "ResourceStatus": status,
                                               "Timestamp": at});
                        if kind == "AWS::CloudFormation::Stack" {
                            event["PhysicalResourceId"] = json!(of);
                        }
                        if let Some(reason) = reason {
                            event["ResourceStatusReason"] = json!(reason);
                        }
                        event
                    };
                    let stack =
                        |status: &str, reason| event("AWS::CloudFormation::Stack", status, reason);
                    let mut events = vec![stack("ROLLBACK_COMPLETE", None)];
                    if text == TOKEN {
                        let named = "The following resource(s) failed to create: [Queue, Topic]. Rollback requested by user.";
                        events.push(stack("ROLLBACK_IN_PROGRESS", Some(named)));
                        for kind in ["AWS::SQS::Queue", "AWS::SNS::Topic"] {
                            events.push(event(kind, "CREATE_FAILED", Some(TOKEN)));
                        }
                    } else {
                        events.push(stack("ROLLBACK_IN_PROGRESS", Some(text)));
                    }
                    for status in ["CREATE_IN_PROGRESS", "REVIEW_IN_PROGRESS"] {
                        events.push(stack(status, Some("User Initiated")));
                    }
                    json!({"StackEvents": events})
                }

                /// [`Cloud::new`] over every zone, whose refused creations' events are [`refused_events`].
                fn refusing(w: &World, ends: &[Option<&'static str>]) -> Cloud {
                    let mut aws = Cloud::new(w, offerings(&LADDER, &ZONES), ends);
                    aws.events = |of, reason, from_now| {
                        if reason == FULL {
                            creation_events(of, reason, from_now)
                        } else {
                            refused_events(of, reason, from_now)
                        }
                    };
                    aws
                }

                const DO: &str =
                    "Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'.";
                const REFUSED_LINE: &str = "deploy refused stack=agentspace-host-example";
                const REMOVED_LINE: &str = "deploy removed stack=agentspace-host-example";

                /// What a run says of the refusal `text`, without its `agentspace: `.
                fn message(text: &str) -> String {
                    if text == ROLE {
                        format!(
                            "The role agentspace-stacks could not be taken for stack '{STACK}'. {DO}"
                        )
                    } else {
                        format!("AWS refused stack '{STACK}'. {DO}")
                    }
                }

                /// Runs `w`'s host, which MUST end on the refusal `text` with the cause `stack-refused`, and
                /// gives the lines of its deploy step.
                #[track_caller]
                fn ends_refused(w: &World, aws: &Cloud, text: &str) -> Vec<String> {
                    let say = FakeSay::default();
                    let f = run(w, aws, &say).unwrap_err();
                    let message = format!("agentspace: {}", message(text));
                    assert_eq!(f, crate::step_failed(&message), "{text}");
                    assert_eq!(cause(w), Some(SetupCause::StackRefused), "{text}");
                    assert!(!say.lines().iter().any(|l| l.contains(ID_MARK)), "{text}");
                    deploy_lines(w)
                }

                /// The last line of a refused creation, or of an update given `instance_type`.
                fn failed_line(instance_type: &str, text: &str) -> String {
                    format!(
                        "deploy failed type={instance_type} reason={}",
                        message(text)
                    )
                }

                /// `aws`, whose `cloudformation deploy` fails with `text` before it makes or changes anything,
                /// so that the events tell of nothing.
                fn refused_call(aws: &mut Cloud, text: &'static str) {
                    aws.instead = Box::new(move |line| {
                        if line.contains(" describe-stack-events ") {
                            return Some(missing());
                        }
                        line.starts_with("cloudformation deploy ")
                            .then(|| Err(AwsError::Failed(text.into())))
                    });
                }

                /// A creation refused in its events: its stack is removed by its ID, no other zone is tried,
                /// and the next run finds no stack and creates it.
                #[test]
                fn a_creation_refused_in_its_events_is_removed_and_the_next_run_creates() {
                    for text in [TOKEN, DENIED] {
                        let w = new_host("refused-event");
                        let aws = refusing(&w, &[Some(text), None]);
                        let lines = ends_refused(&w, &aws, text);
                        assert_eq!(
                            lines,
                            [
                                format!("deploy aws reason={text}"),
                                REFUSED_LINE.to_string(),
                                REMOVED_LINE.to_string(),
                                failed_line("c9g.large", text),
                            ]
                        );
                        assert_eq!(
                            aws.stack_calls()[4..],
                            [
                                "describe-stacks [json] <1>",
                                "list-stack-resources [json] <1>",
                                "delete-stack [checked] <1>",
                                "wait [checked] stack-delete-complete | <1>",
                            ]
                        );
                        assert_eq!(aws.left(), None);
                        assert_eq!(record(&w, PROJECT).state, HostState::Failed);
                        let state = home(&w).join(".agentspace");
                        assert_eq!(
                            agentspace_state::read(&state).unwrap().leases,
                            [pending(1, "s")]
                        );

                        let _ = run(&w, &aws, &FakeSay::default());
                        assert_eq!(aws.left(), Some(2), "{text}");
                        assert_eq!(
                            deploy_lines(&w).last().unwrap(),
                            "deploy done type=c9g.large"
                        );
                    }
                }

                /// A creation refused in the call's own text, before there is a stack: the text is logged, there
                /// is nothing to remove, and no line of a removal.
                #[test]
                fn a_creation_refused_in_its_calls_text_alone_logs_that_text() {
                    for text in [TOKEN, DENIED, ROLE] {
                        let w = new_host("refused-call");
                        let mut aws = refusing(&w, &[None]);
                        refused_call(&mut aws, text);
                        let lines = ends_refused(&w, &aws, text);
                        assert_eq!(
                            lines,
                            [
                                format!("deploy aws reason={text}"),
                                REFUSED_LINE.to_string(),
                                failed_line("c9g.large", text),
                            ]
                        );
                        let calls = aws.stack_calls();
                        let read = calls[3..]
                            .iter()
                            .map(|c| c.starts_with("describe-stack-events "));
                        // The role's call was never made, so its events are not asked for.
                        let want = if text == ROLE { vec![] } else { vec![true] };
                        assert_eq!(read.collect::<Vec<_>>(), want, "{calls:?}");

                        aws.instead = Box::new(|_| None);
                        let _ = run(&w, &aws, &FakeSay::default());
                        assert_eq!(aws.left(), Some(1), "{text}");
                    }
                }

                /// With the role not taken this try made no stack, so one that somebody else's creation
                /// left in the same seconds is neither read nor removed.
                #[test]
                fn a_role_that_is_not_taken_leaves_a_stack_made_beside_it() {
                    let w = new_host("role-beside");
                    let mut aws = refusing(&w, &[Some(DENIED)]);
                    aws.text = ROLE;
                    let lines = ends_refused(&w, &aws, ROLE);
                    assert_eq!(
                        lines,
                        [
                            format!("deploy aws reason={ROLE}"),
                            REFUSED_LINE.to_string(),
                            failed_line("c9g.large", ROLE),
                        ]
                    );
                    let calls = aws.stack_calls();
                    assert_eq!(calls.len(), 3, "{calls:?}");
                }

                /// A refusal in the call's own text is enough, and wins over no capacity in the events: it is
                /// the reason logged, no zone is told full, and none is tried next.
                #[test]
                fn a_refusal_in_the_calls_text_wins_over_no_capacity_in_the_events() {
                    let w = new_host("refused-both");
                    let mut aws = refusing(&w, &[Some(FULL)]);
                    aws.text = DENIED;
                    let lines = ends_refused(&w, &aws, DENIED);
                    assert_eq!(
                        lines,
                        [
                            format!("deploy aws reason={DENIED}"),
                            REFUSED_LINE.to_string(),
                            REMOVED_LINE.to_string(),
                            failed_line("c9g.large", DENIED),
                        ]
                    );
                    assert_eq!(aws.left(), None);
                }

                /// A refusal in the zone after a full one ends the run as it would have in the first.
                #[test]
                fn a_second_zone_that_is_refused_ends_the_run_and_leaves_no_stack() {
                    let w = new_host("refused-second");
                    let ends = [Some(FULL), Some(TOKEN)];
                    let aws = refusing(&w, &ends);
                    let lines = ends_refused(&w, &aws, TOKEN);
                    assert_eq!(
                        lines[3..],
                        [
                            format!("deploy aws reason={TOKEN}"),
                            REFUSED_LINE.to_string(),
                            REMOVED_LINE.to_string(),
                            failed_line("c9g.large", TOKEN),
                        ]
                    );
                    assert_eq!((aws.left(), aws.made.get()), (None, 2));
                }

                /// An earlier creation's event is not enough to remove a stack, even for a refusal.
                #[test]
                fn a_refused_creations_stack_that_is_not_certainly_this_trys_is_left() {
                    let w = new_host("refused-kept");
                    let mut aws = refusing(&w, &[Some(TOKEN)]);
                    aws.instead = Box::new(|line| {
                        line.contains(" describe-stack-events ")
                            .then(|| Ok(refused_events(&id(1), TOKEN, -30)))
                    });
                    let lines = ends_refused(&w, &aws, TOKEN);
                    assert_eq!(
                        lines[1..],
                        [
                            REFUSED_LINE.to_string(),
                            format!(
                                "deploy kept stack={STACK} reason=The creation began before this try's deploy."
                            ),
                            failed_line("c9g.large", TOKEN),
                        ]
                    );
                    assert!(!asked_to_remove(&aws));
                    assert_eq!(aws.left(), Some(1));
                }

                /// A refused creation whose removal fails too says so once more, and is refused once.
                #[test]
                fn a_refused_creation_whose_removal_fails_is_not_said_to_be_left() {
                    for removal in ["Throttled", DENIED] {
                        let w = new_host("refused-unremoved");
                        let mut aws = refusing(&w, &[Some(TOKEN)]);
                        aws.instead = Box::new(move |line| {
                            line.contains(" delete-stack ")
                                .then(|| Err(AwsError::Failed(removal.into())))
                        });
                        let lines = ends_refused(&w, &aws, TOKEN);
                        assert_eq!(
                            lines[1..],
                            [
                                REFUSED_LINE.to_string(),
                                format!("deploy unremoved stack={STACK} reason={removal}"),
                                failed_line("c9g.large", TOKEN),
                            ]
                        );
                    }
                }

                /// A creation that met no capacity and whose removal, or its wait, AWS refused ends on that
                /// refusal, which is told after the removal's own line. A read before the removal that AWS
                /// refused is none: nothing was asked to be removed.
                #[test]
                fn a_full_zones_removal_that_is_refused_is_the_cause() {
                    for step in [" delete-stack ", " wait "] {
                        for text in [TOKEN, DENIED, ROLE] {
                            let w = new_host("full-refused");
                            let mut aws = refusing(&w, &[Some(FULL)]);
                            aws.instead = Box::new(move |line| {
                                line.contains(step)
                                    .then(|| Err(AwsError::Failed(text.into())))
                            });
                            let lines = ends_refused(&w, &aws, text);
                            assert_eq!(
                                lines,
                                [
                                    format!("deploy aws reason={FULL}"),
                                    "deploy full type=c9g.large zone=us-east-2a".to_string(),
                                    format!("deploy unremoved stack={STACK} reason={text}"),
                                    REFUSED_LINE.to_string(),
                                    failed_line("c9g.large", text),
                                ]
                            );
                        }
                    }
                    let by_id = format!(
                        "cloudformation describe-stacks [json] --stack-name | {}",
                        id(1)
                    );
                    is_left(
                        "full-unread",
                        Box::new(move |line| {
                            (line == by_id).then(|| Err(AwsError::Failed(DENIED.into())))
                        }),
                        Some(DENIED),
                    );
                }

                /// A refused update, in its events or in the call's text, removes nothing and leaves the host
                /// `ready`, and is refused even when its rollback failed too.
                #[test]
                fn a_refused_update_removes_nothing() {
                    for text in [TOKEN, DENIED] {
                        for newest in ["UPDATE_ROLLBACK_COMPLETE", "UPDATE_ROLLBACK_FAILED"] {
                            let (w, mut aws) = resized("refused-update", text, newest);
                            if text == DENIED {
                                rolled_back_alone(&mut aws, newest);
                            }
                            update_is_refused(&w, &aws, text);
                        }
                    }
                    for text in [TOKEN, DENIED, ROLE] {
                        let (w, mut aws) =
                            resized("refused-update-call", FULL, "UPDATE_ROLLBACK_COMPLETE");
                        refused_call(&mut aws, text);
                        update_is_refused(&w, &aws, text);
                    }
                }

                /// Has `aws`'s update refused on the stack's own rollback event alone, as a creation was. That an
                /// update's events have this shape was not met: it is made up.
                fn rolled_back_alone(aws: &mut Cloud, newest: &str) {
                    let mut events = vcpu_events_at(0).unwrap();
                    let list = events["StackEvents"].as_array_mut().unwrap();
                    list[0]["ResourceStatus"] = json!(newest);
                    list[1]["ResourceStatusReason"] = json!(DENIED);
                    list.remove(2);
                    let other = std::mem::replace(&mut aws.instead, Box::new(|_| None));
                    aws.instead = Box::new(move |line| {
                        if line.contains(" describe-stack-events ") {
                            return Some(Ok(events.clone()));
                        }
                        other(line)
                    });
                }

                #[track_caller]
                fn update_is_refused(w: &World, aws: &Cloud, text: &str) {
                    let lines = ends_refused(w, aws, text);
                    assert_eq!(
                        lines,
                        [
                            format!("deploy aws reason={text}"),
                            REFUSED_LINE.to_string(),
                            failed_line("c9g.2xlarge", text),
                        ]
                    );
                    let calls = aws.stack_calls();
                    let read = calls[2..]
                        .iter()
                        .map(|c| c.starts_with("describe-stack-events "));
                    let want = if text == ROLE { vec![] } else { vec![true] };
                    assert_eq!(read.collect::<Vec<_>>(), want, "{calls:?}");
                    assert!(aws.live.borrow().is_some(), "{text}");
                    assert_eq!(record(w, PROJECT).state, HostState::Ready);
                }

                /// A refusal of a call before the deploy, the existence check or the image, stays the `deploy`
                /// step's, with AWS's text as before and no line of a refused stack.
                #[test]
                fn a_refused_read_before_the_deploy_stays_the_steps() {
                    for (read, text) in [
                        (" describe-stacks ", DENIED),
                        ("ssm get-parameter ", "AccessDeniedException"),
                    ] {
                        let w = new_host("refused-read");
                        let mut aws = refusing(&w, &[]);
                        aws.instead = Box::new(move |line| {
                            line.contains(read)
                                .then(|| Err(AwsError::Failed(text.into())))
                        });
                        let f = run(&w, &aws, &FakeSay::default()).unwrap_err();
                        assert_eq!(f.message, format!("agentspace: {text}"));
                        assert_eq!(cause(&w), Some(SetupCause::Deploy), "{read}");
                        let lines = deploy_lines(&w);
                        assert_eq!(lines.len(), 1, "{lines:?}");
                        assert!(lines[0].starts_with("deploy failed "), "{lines:?}");
                    }
                }

                /// The stack's ID in a refusal's text is written as its name, whichever text is logged.
                #[test]
                fn a_refusals_line_holds_no_id() {
                    let named = |of: &str| format!("not authorized on {of} (AccessDenied)");
                    // Leaked, since the stand-in keeps a `&'static str`.
                    let text: &'static str = named(&id(1)).leak();
                    let w = new_host("refused-id-event");
                    let aws = refusing(&w, &[Some(text)]);
                    let lines = ends_refused(&w, &aws, text);
                    assert_eq!(lines[0], format!("deploy aws reason={}", named(STACK)));

                    let w = new_host("refused-id-call");
                    let mut aws = refusing(&w, &[]);
                    refused_call(&mut aws, text);
                    let lines = ends_refused(&w, &aws, text);
                    assert_eq!(lines[0], format!("deploy aws reason={}", named(STACK)));
                }

                /// A person's `deploy` that is refused, or whose role could not be taken, fails as before, since
                /// why was printed. It reads no events and removes nothing.
                #[test]
                fn a_persons_refused_deploy_fails_as_before() {
                    for text in [TOKEN, DENIED, ROLE] {
                        let w = new_host("refused-person");
                        let mut aws = refusing(&w, &[]);
                        refused_call(&mut aws, text);
                        let f = w.run(|seams| {
                            crate::deploy::host_stack(
                                &w.ctx,
                                &CaEnv::default(),
                                PROJECT,
                                Some("m9g.large"),
                                &FakeSay::default(),
                                &aws,
                                seams,
                            )
                        });
                        assert_eq!(f.unwrap_err(), crate::step_failed(DEPLOY_FAILED), "{text}");
                        assert_eq!(aws.stack_calls().len(), 3, "{text}");
                        assert_eq!(cause(&w), None, "{text}");
                    }
                }
            }
        }

        /// v1.15: a `windows/amd64` host that is to be a GPU host (D206 G6; #0545): the zone a new one
        /// goes in, the zone an existing one is in, and what a run answers when neither offers it.
        mod gpu {
            use super::*;
            use agentspace_hosts::HostKey;

            const WIN: &str = "windows/amd64";
            const WIN_STACK: &str = "agentspace-windows-amd64-host-example";
            const PLAIN: [&str; 10] = [
                "m8a.2xlarge",
                "m8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge",
            ];
            const L4: [&str; 3] = ["g6.4xlarge", "g6.8xlarge", "g6.16xlarge"];
            const PLAIN_CALL: &str = "ec2 describe-instance-type-offerings [json] --location-type | availability-zone | --filters | Name=instance-type,Values=m8a.2xlarge,m8a.4xlarge,c8a.8xlarge,c8a.16xlarge,m8a.8xlarge,m8a.16xlarge,r8a.2xlarge,r8a.4xlarge,r8a.8xlarge,r8a.16xlarge";

            /// Answers the zone reads from its own answers, and every other call as [`ScriptedAws`]
            /// does; `at_offerings` runs once, at the first offerings read.
            struct GpuAws {
                inner: ScriptedAws,
                offerings: Value,
                instances: Value,
                regions: RefCell<Vec<String>>,
                at_offerings: RefCell<Option<Box<dyn FnOnce()>>>,
            }

            impl GpuAws {
                fn new(stacks: Vec<Result<Value, AwsError>>, offerings: Value) -> GpuAws {
                    GpuAws {
                        inner: ScriptedAws::new(stacks),
                        offerings,
                        instances: counted(&["us-east-2b"]),
                        regions: RefCell::default(),
                        at_offerings: RefCell::default(),
                    }
                }

                fn calls(&self) -> Vec<String> {
                    self.inner.calls()
                }

                /// The calls' `<service> <operation>`, in order.
                fn names(&self) -> Vec<String> {
                    self.calls()
                        .iter()
                        .map(|c| c.split(' ').take(2).collect::<Vec<_>>().join(" "))
                        .collect()
                }

                fn deploy_call(&self) -> String {
                    let is_deploy = |c: &&String| c.starts_with("cloudformation deploy ");
                    self.calls().iter().find(is_deploy).unwrap().clone()
                }
            }

            impl Aws for GpuAws {
                fn call(&self, call: &Call) -> Result<Value, AwsError> {
                    if let Some(reply) = crate::tests::boot_read(call) {
                        return reply;
                    }
                    self.regions.borrow_mut().push(call.region.to_string());
                    let answer = self.inner.call(call);
                    match (call.service, call.operation) {
                        ("ec2", "describe-instance-type-offerings") => {
                            if let Some(act) = self.at_offerings.borrow_mut().take() {
                                act();
                            }
                            Ok(self.offerings.clone())
                        }
                        ("ec2", "describe-instances")
                            if call.args.first() == Some(&"--filters") =>
                        {
                            Ok(self.instances.clone())
                        }
                        _ => answer,
                    }
                }
            }

            /// The offerings of `types` in us-east-2a, `more` in 2b and `most` in 2c.
            fn by_zone(a: &[&str], b: &[&str], c: &[&str]) -> Value {
                let mut all = Vec::new();
                for (types, zone) in [(a, "us-east-2a"), (b, "us-east-2b"), (c, "us-east-2c")] {
                    let one = offerings(types, &[zone]);
                    all.extend(one["InstanceTypeOfferings"].as_array().unwrap().clone());
                }
                json!({ "InstanceTypeOfferings": all })
            }

            fn both(plain: &[&'static str], gpu: &[&'static str]) -> Vec<&'static str> {
                plain.iter().chain(gpu).copied().collect()
            }

            /// A world with `PROJECT`'s `windows/amd64` record in `state`, and us-east-2's network.
            fn world(
                name: &str,
                state: HostState,
                instance_type: Option<&str>,
            ) -> (World, HostKey) {
                let w = with_ca(World::new(name).with_deploy_files());
                let key = seed_on(&w, WIN);
                crate::deploy::change_record(&home(&w), &key, |r| {
                    r.state = state;
                    r.instance_type = instance_type.map(str::to_string);
                    true
                })
                .unwrap();
                set_regions(&w, "us-east-2", vec![east_2()]);
                (w, key)
            }

            /// A person's `deploy`'s stack steps.
            fn gpu_stack(
                w: &World,
                key: &HostKey,
                aws: &GpuAws,
                instance_type: Option<&str>,
            ) -> Result<String, Failure> {
                let platform = agentspace_platforms::for_platform(&key.platform).unwrap();
                let ca = CaEnv::default();
                let say = FakeSay::default();
                w.run(|seams| {
                    crate::deploy::host_stack_keyed(
                        &w.ctx,
                        &ca,
                        key,
                        platform,
                        instance_type,
                        &say,
                        aws,
                        seams,
                    )
                })
            }

            fn run(w: &World, key: &HostKey, aws: &GpuAws, remote: &FakeRemote) -> Failure {
                w.run(|seams| {
                    crate::provision::run_keyed(
                        &w.ctx,
                        &CaEnv::default(),
                        key,
                        &FakeSay::default(),
                        aws,
                        remote,
                        seams,
                        &no_env,
                    )
                })
                .unwrap_err()
            }

            fn waits(n: u32, size: &str, gpu: Option<&str>) -> agentspace_state::Record {
                agentspace_state::Record {
                    platform: WIN.to_string(),
                    profile: "agent-windows".to_string(),
                    gpu: gpu.map(str::to_string),
                    ..pending(n, size)
                }
            }

            fn write_leases(folder: &Path, leases: Vec<agentspace_state::Record>) {
                let file = agentspace_state::StateFile { leases };
                let bytes = agentspace_state::serialize(&file).unwrap();
                std::fs::write(folder.join("leases.json"), bytes).unwrap();
            }

            fn leases(w: &World) -> Vec<agentspace_state::Record> {
                agentspace_state::read(&home(w).join(".agentspace"))
                    .unwrap()
                    .leases
            }

            /// `lease` answered `no_capacity` with `message`, and nothing else of it changed.
            fn refused(
                lease: &agentspace_state::Record,
                message: &str,
            ) -> agentspace_state::Record {
                agentspace_state::Record {
                    state: "unsatisfiable".to_string(),
                    reasons: Some(vec![agentspace_state::Reason {
                        code: "no_capacity".to_string(),
                        message: message.to_string(),
                    }]),
                    ..lease.clone()
                }
            }

            #[test]
            fn a_new_gpu_host_goes_where_the_plain_ladder_and_its_models_are_both_offered() {
                // 2a has the plain ladder alone and 2c the model's alone: 2b, though it holds a host.
                let (w, key) = world("gpu-create", HostState::Creating, None);
                let answer = by_zone(&PLAIN, &both(&PLAIN, &L4), &L4);
                let aws = GpuAws::new(vec![missing(), outputs()], answer);
                gpu_stack(&w, &key, &aws, Some("g6.4xlarge")).unwrap();
                assert_eq!(
                    aws.calls()[1],
                    format!("{PLAIN_CALL},g6.4xlarge,g6.8xlarge,g6.16xlarge")
                );
                let deployed = aws.deploy_call();
                assert!(deployed.contains(&format!(" | SubnetId={SUBNET_2B} | ")));
                assert!(deployed.ends_with(" | InstanceType=g6.4xlarge"));

                // With no such zone, one that offers the type asked: 2c, which holds none.
                let (w, key) = world("gpu-create-second", HostState::Creating, None);
                let answer = by_zone(&PLAIN, &["g6e.4xlarge"], &["g6e.4xlarge"]);
                let aws = GpuAws::new(vec![missing(), outputs()], answer);
                gpu_stack(&w, &key, &aws, Some("g6e.4xlarge")).unwrap();
                assert_eq!(
                    aws.calls()[1],
                    format!("{PLAIN_CALL},g6e.4xlarge,g6e.8xlarge,g6e.16xlarge")
                );
                let deployed = aws.deploy_call();
                assert!(deployed.contains(&format!(" | SubnetId={SUBNET_2C} | ")));
            }

            #[test]
            fn fast_scratch_creation_needs_the_twin_and_prefers_the_plain_ladder_too() {
                let (w, key) = world("scratch-zone", HostState::Creating, None);
                let twin = "m8id.4xlarge";
                let answer = by_zone(&PLAIN, &both(&PLAIN, &[twin]), &[twin]);
                let aws = GpuAws::new(vec![missing(), outputs()], answer);
                gpu_stack(&w, &key, &aws, Some(twin)).unwrap();
                assert_eq!(aws.calls()[1], format!("{PLAIN_CALL},{twin}"));
                let deployed = aws.deploy_call();
                assert!(deployed.contains(&format!(" | SubnetId={SUBNET_2B} | ")));
                assert!(deployed.ends_with(" | InstanceType=m8id.4xlarge"));
            }

            #[test]
            fn fast_scratch_manual_linux_deploy_checks_sizes_outside_the_lease_table() {
                for (platform, ty) in [
                    ("linux/arm64", "m9gd.12xlarge"),
                    ("linux/amd64", "c8id.12xlarge"),
                ] {
                    let w = with_ca(World::new("scratch-manual").with_deploy_files());
                    let key = seed_on(&w, platform);
                    let aws =
                        GpuAws::new(vec![status("UPDATE_COMPLETE")], by_zone(&[ty], &[], &[]));
                    assert!(!agentspace_driver_ec2::is_mapped_on(platform, ty));
                    let failure = gpu_stack(&w, &key, &aws, Some(ty)).unwrap_err();
                    assert_eq!(
                        failure.message,
                        format!(
                            "agentspace: Zone 'us-east-2b', where the host is, does not offer instance type '{ty}'; nothing was changed."
                        )
                    );
                    assert_eq!(aws.names().len(), 3);
                }
            }

            #[test]
            fn fast_scratch_unoffered_refuses_only_the_scratch_lease_before_deploy() {
                for update in [false, true] {
                    let (w, key) = if update {
                        world("scratch-update", HostState::Ready, Some("m8a.4xlarge"))
                    } else {
                        world("scratch-create", HostState::Creating, None)
                    };
                    let plain = waits(1, "xl", None);
                    let mut scratch = waits(2, "xl", None);
                    scratch.fast_scratch = true;
                    write_leases(
                        &home(&w).join(".agentspace"),
                        vec![plain.clone(), scratch.clone()],
                    );
                    let (stack, offers, why) = if update {
                        (
                            status("UPDATE_COMPLETE"),
                            by_zone(&["m8id.4xlarge"], &PLAIN, &[]),
                            "Its host is in zone 'us-east-2b', which does not offer the requested machine with fast scratch.",
                        )
                    } else {
                        (
                            missing(),
                            by_zone(&PLAIN, &PLAIN, &PLAIN),
                            "No zone of agentspace's current region offers the requested machine with fast scratch.",
                        )
                    };
                    let aws = GpuAws::new(vec![stack], offers);
                    let remote = FakeRemote::default();
                    let failure = run(&w, &key, &aws, &remote);
                    assert!(failure.message.contains("m8id.4xlarge"));
                    assert_eq!(aws.names().len(), if update { 3 } else { 2 });
                    assert!(remote.lines().is_empty() && w.pushed.borrow().is_empty());
                    let message = format!(
                        "No capacity for project 'example' at size 'xl' with fast scratch. {why}"
                    );
                    assert!(leases(&w) == [plain, refused(&scratch, &message)]);
                }
            }

            #[test]
            fn a_new_plain_windows_host_asks_for_what_it_asked_before() {
                for instance_type in [None, Some("m8a.4xlarge")] {
                    let (w, key) = world("gpu-plain-create", HostState::Creating, None);
                    // 2a has no GPU type, and still wins as the emptiest zone.
                    let answer = by_zone(&PLAIN, &both(&PLAIN, &L4), &PLAIN);
                    let aws = GpuAws::new(vec![missing(), outputs()], answer);
                    gpu_stack(&w, &key, &aws, instance_type).unwrap();
                    assert_eq!(aws.calls()[1], PLAIN_CALL);
                    let subnet = format!(" | SubnetId={SUBNET_2A} | ");
                    assert!(aws.deploy_call().contains(&subnet));
                }
            }

            #[test]
            fn a_new_gpu_host_no_zone_offers_makes_no_stack_and_changes_nothing() {
                let (w, key) = world("gpu-create-none", HostState::Creating, None);
                let before = hosts_text(&w);
                let aws = GpuAws::new(vec![missing()], by_zone(&PLAIN, &PLAIN, &["g6e.4xlarge"]));
                assert_eq!(
                    gpu_stack(&w, &key, &aws, Some("g6.4xlarge"))
                        .unwrap_err()
                        .message,
                    "agentspace: No zone of region 'us-east-2' offers instance type 'g6.4xlarge'; no stack was made."
                );
                assert_eq!(
                    aws.names(),
                    [
                        "cloudformation describe-stacks",
                        "ec2 describe-instance-type-offerings"
                    ]
                );
                assert_eq!(hosts_text(&w), before);
            }

            #[test]
            fn a_new_gpu_host_with_no_network_listed_makes_no_zone_read() {
                let (w, key) = world("gpu-create-no-network", HostState::Creating, None);
                set_regions(&w, "us-east-2", vec![]);
                let aws = GpuAws::new(vec![missing(), outputs()], offerings(&[], &[]));
                gpu_stack(&w, &key, &aws, Some("g6.4xlarge")).unwrap();
                assert!(!aws.calls().iter().any(|c| is_zone_read(c)));
                assert!(aws.deploy_call().contains(" | SubnetId=SUBNET_Y | "));
            }

            #[test]
            fn an_update_to_a_gpu_type_asks_the_hosts_zone_first_in_the_hosts_region() {
                let (w, key) = world("gpu-update", HostState::Ready, Some("m8a.4xlarge"));
                // The host is in us-east-1, whatever the current region is.
                crate::deploy::change_record(&home(&w), &key, |r| {
                    r.region = Some("us-east-1".to_string());
                    true
                })
                .unwrap();
                let mut aws = GpuAws::new(
                    vec![status("UPDATE_COMPLETE"), outputs()],
                    offerings(&["g6.4xlarge"], &["us-east-1b"]),
                );
                aws.instances = counted(&["us-east-1b"]);
                gpu_stack(&w, &key, &aws, Some("g6.4xlarge")).unwrap();
                let calls = aws.calls();
                assert_eq!(
                    calls[1..3],
                    [
                        format!("ec2 describe-instances [json] --filters | Name=tag:project,Values={WIN_STACK} | Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped"),
                        "ec2 describe-instance-type-offerings [json] --location-type | availability-zone | --filters | Name=instance-type,Values=g6.4xlarge".to_string(),
                    ]
                );
                assert_eq!(
                    calls[5..],
                    [
                        format!("ec2 describe-instances [json] --instance-ids | {ID}").as_str(),
                        TAGGED_WIN
                    ]
                );
                assert!(calls[3].ends_with(" | --parameter-overrides | InstanceType=g6.4xlarge"));
                assert!(aws.regions.borrow().iter().all(|r| r == "us-east-1"));
            }

            #[test]
            fn an_update_the_hosts_zone_cannot_take_changes_nothing() {
                let (w, key) = world("gpu-update-no", HostState::Ready, Some("m8a.4xlarge"));
                let before = hosts_text(&w);
                // Every other zone offers the type asked, and the host's offers another of its model.
                let answer = by_zone(&L4, &["g6.8xlarge"], &L4);
                let aws = GpuAws::new(vec![status("UPDATE_COMPLETE")], answer);
                assert_eq!(
                    gpu_stack(&w, &key, &aws, Some("g6.4xlarge"))
                        .unwrap_err()
                        .message,
                    "agentspace: Zone 'us-east-2b', where the host is, does not offer instance type 'g6.4xlarge'; nothing was changed."
                );
                assert_eq!(
                    aws.names(),
                    [
                        "cloudformation describe-stacks",
                        "ec2 describe-instances",
                        "ec2 describe-instance-type-offerings"
                    ]
                );
                assert_eq!(hosts_text(&w), before);
            }

            #[test]
            fn an_update_of_a_stack_with_no_instance_makes_one_read_and_goes_on() {
                let (w, key) = world("gpu-update-empty", HostState::Ready, None);
                let mut aws = GpuAws::new(
                    vec![status("UPDATE_COMPLETE"), outputs()],
                    offerings(&[], &[]),
                );
                aws.instances = json!({"Reservations": []});
                gpu_stack(&w, &key, &aws, Some("g6.4xlarge")).unwrap();
                assert_eq!(
                    aws.names()[..3],
                    [
                        "cloudformation describe-stacks",
                        "ec2 describe-instances",
                        "cloudformation deploy"
                    ]
                );
            }

            #[test]
            fn an_update_whose_zone_cannot_be_read_fails_before_anything_changes() {
                let (w, key) = world("gpu-update-bad", HostState::Ready, Some("m8a.4xlarge"));
                let before = hosts_text(&w);
                let mut aws = GpuAws::new(vec![status("UPDATE_COMPLETE")], offerings(&[], &[]));
                aws.instances = json!({"Reservations": [{"Instances": [{"Placement": {}}]}]});
                assert_eq!(
                    gpu_stack(&w, &key, &aws, Some("g6.4xlarge"))
                        .unwrap_err()
                        .message,
                    "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[].Instances[].Placement.AvailabilityZone."
                );
                assert_eq!(aws.calls().len(), 2);
                assert_eq!(hosts_text(&w), before);
            }

            #[test]
            fn an_update_to_a_plain_type_or_none_makes_neither_read() {
                for instance_type in [None, Some("m8a.4xlarge")] {
                    let (w, key) = world("gpu-update-plain", HostState::Ready, Some("g6.4xlarge"));
                    let aws = GpuAws::new(
                        vec![status("UPDATE_COMPLETE"), outputs()],
                        offerings(&[], &[]),
                    );
                    gpu_stack(&w, &key, &aws, instance_type).unwrap();
                    assert!(!aws.calls().iter().any(|c| is_zone_read(c)));
                    assert_eq!(
                        aws.calls()[3..],
                        [
                            format!("ec2 describe-instances [json] --instance-ids | {ID}").as_str(),
                            TAGGED_WIN
                        ],
                        "{instance_type:?}"
                    );
                }
            }

            /// The architect's P3 case through the product path: a plain `2xl` beside an `l4` `xl`, and
            /// `g6.8xlarge` offered nowhere. The `l4` lease alone is refused and no stack is made; the
            /// next run makes the plain one's host.
            #[test]
            fn a_run_no_zone_can_make_a_gpu_host_for_refuses_the_model_and_not_the_plain_lease() {
                let (w, key) = world("gpu-run-none", HostState::Creating, None);
                let seed = vec![
                    waits(1, "2xl", None),
                    waits(2, "xl", Some("l4")),
                    waits(3, "xl", Some("l40s")),
                ];
                // The l40s lease is the younger, so the l4's model is decided.
                let mut seed = seed;
                seed[2].created_at = "2026-11-23T11:00:00Z".to_string();
                write_leases(&home(&w).join(".agentspace"), seed.clone());
                let offered = by_zone(&both(&PLAIN, &["g6.4xlarge"]), &PLAIN, &PLAIN);
                let remote = FakeRemote::default();
                let aws = GpuAws::new(vec![missing()], offered.clone());
                let message = "agentspace: No zone of region 'us-east-2' offers instance type 'g6.8xlarge'; no stack was made.";
                assert_eq!(run(&w, &key, &aws, &remote).message, message);
                assert_eq!(aws.names().len(), 2);
                assert_eq!(
                    log_lines_of(&w, &key),
                    [
                        "run begun".to_string(),
                        format!("place refused lease={}", seed[1].id),
                        format!(
                            "deploy failed type=g6.8xlarge reason={}",
                            message.trim_start_matches("agentspace: ")
                        ),
                    ]
                );
                let l4 = refused(
                    &seed[1],
                    "No capacity for project 'example' at size 'xl' with GPU 'l4': no zone of agentspace's current region offers that GPU at size '2xl', the largest the waiting leases ask.",
                );
                assert_eq!(leases(&w), [seed[0].clone(), l4.clone(), seed[2].clone()]);

                // The next run judges the other model by the same rule, and the one after it makes
                // the plain lease's host.
                let aws = GpuAws::new(vec![missing()], offered.clone());
                run(&w, &key, &aws, &remote);
                let l40s = refused(
                    &seed[2],
                    "No capacity for project 'example' at size 'xl' with GPU 'l40s': no zone of agentspace's current region offers that GPU at size '2xl', the largest the waiting leases ask.",
                );
                assert_eq!(leases(&w), [seed[0].clone(), l4.clone(), l40s.clone()]);
                let aws = GpuAws::new(vec![missing(), outputs()], offered);
                run(&w, &key, &aws, &remote);
                assert_eq!(aws.calls()[1], PLAIN_CALL);
                let deployed = aws.deploy_call();
                assert!(deployed.ends_with(" | InstanceType=c8a.8xlarge"));
                assert_eq!(leases(&w), [seed[0].clone(), l4, l40s]);
            }

            /// A plain type was decided and is offered nowhere: a GPU lease made after the decision,
            /// here as the zones are read, stays `pending` (D206 G6).
            #[test]
            fn a_gpu_lease_made_after_a_plain_decision_stays_pending() {
                let (w, key) = world("gpu-run-late", HostState::Creating, None);
                let state = home(&w).join(".agentspace");
                let plain = waits(1, "xl", None);
                let late = waits(2, "xl", Some("l4"));
                write_leases(&state, vec![plain.clone()]);
                let aws = GpuAws::new(vec![missing()], by_zone(&["m8a.8xlarge"], &[], &[]));
                let both = vec![plain.clone(), late.clone()];
                *aws.at_offerings.borrow_mut() = Some(Box::new(move || write_leases(&state, both)));
                run(&w, &key, &aws, &FakeRemote::default());
                let plain = refused(
                    &plain,
                    "No capacity for project 'example' at size 'xl': no zone of agentspace's current region offers it.",
                );
                assert_eq!(leases(&w), [plain, late]);
            }

            /// A run on a host whose zone does not offer the GPU type it is to become refuses that
            /// model's leases, whatever their size, and calls nothing else: no deploy and nothing sent
            /// to the host. The record keeps its state, and has no type, which step 4.2 took.
            #[test]
            fn a_run_whose_hosts_zone_lacks_the_gpu_refuses_the_model_and_calls_nothing_else() {
                // The other model's `2xl` is never the size named.
                for (larger, asked, offered) in [
                    ("2xl", "g6.8xlarge", "g6.4xlarge"),
                    ("xl", "g6.4xlarge", "g6.8xlarge"),
                ] {
                    let (w, key) = world("gpu-run-zone", HostState::Ready, Some("m8a.4xlarge"));
                    let seed = [
                        waits(1, "xl", Some("l4")),
                        waits(2, "xl", None),
                        waits(3, larger, Some("l4")),
                        waits(4, "2xl", Some("l40s")),
                    ];
                    write_leases(&home(&w).join(".agentspace"), seed.to_vec());
                    let answer = by_zone(&L4, &[offered], &L4);
                    let aws = GpuAws::new(vec![status("UPDATE_COMPLETE")], answer);
                    let remote = FakeRemote::default();
                    let message = format!(
                        "agentspace: Zone 'us-east-2b', where the host is, does not offer instance type '{asked}'; nothing was changed."
                    );
                    assert_eq!(run(&w, &key, &aws, &remote).message, message);
                    assert_eq!(
                        aws.names(),
                        [
                            "cloudformation describe-stacks",
                            "ec2 describe-instances",
                            "ec2 describe-instance-type-offerings"
                        ]
                    );
                    assert!(remote.lines().is_empty() && w.pushed.borrow().is_empty());
                    let lines = log_lines_of(&w, &key);
                    assert_eq!(
                        lines[lines.len() - 3..],
                        [
                            format!("place refused lease={}", seed[0].id),
                            format!("place refused lease={}", seed[2].id),
                            format!(
                                "deploy failed type={asked} reason={}",
                                message.trim_start_matches("agentspace: ")
                            ),
                        ]
                    );
                    let text = |size: &str| {
                        format!(
                            "No capacity for project 'example' at size '{size}' with GPU 'l4': its host is in zone 'us-east-2b', which does not offer that GPU at size '{larger}', the largest the waiting leases ask."
                        )
                    };
                    assert_eq!(
                        leases(&w),
                        [
                            refused(&seed[0], &text("xl")),
                            seed[1].clone(),
                            refused(&seed[2], &text(larger)),
                            seed[3].clone(),
                        ]
                    );
                    let hosts = agentspace_hosts::read(&home(&w)).unwrap();
                    let record = agentspace_hosts::host_for_keyed(&hosts, &key).unwrap();
                    assert_eq!(record.state, HostState::Ready);
                    assert_eq!(record.instance_type, None);
                }
            }

            // ---- A lease that asks for a class (D206 G4c) ----------------------------------------

            /// The four plain types alone, as a zone with no type that only a class has offers them (D206
            /// G4f; D249 W1).
            const SIZED: [&str; 4] = ["m8a.2xlarge", "m8a.4xlarge", "c8a.8xlarge", "c8a.16xlarge"];

            fn of_class(n: u32, size: &str, class: &str) -> agentspace_state::Record {
                agentspace_state::Record {
                    class: Some(class.to_string()),
                    ..waits(n, size, None)
                }
            }

            const NONE_AT_2XL: &str = "No capacity for project 'example' at size '2xl': no zone of agentspace's current region offers it.";

            /// A run makes the host each class asks for, in a zone that offers every class's types and the
            /// platform's own, past an emptier one that lacks the classes'. A plain lease's host goes there
            /// too, since a host keeps its zone for life.
            #[test]
            fn a_new_windows_host_goes_where_the_class_type_is_offered_too() {
                for (lease, want) in [
                    (of_class(1, "2xl", "c"), "c8a.8xlarge"),
                    (of_class(1, "2xl", "m"), "m8a.8xlarge"),
                    (of_class(1, "4xl", "c"), "c8a.16xlarge"),
                    (of_class(1, "4xl", "m"), "m8a.16xlarge"),
                    (of_class(1, "xl", "r"), "r8a.4xlarge"),
                    (of_class(1, "2xl", "r"), "r8a.8xlarge"),
                    (of_class(1, "4xl", "r"), "r8a.16xlarge"),
                    (waits(1, "2xl", None), "c8a.8xlarge"),
                    (waits(1, "4xl", None), "c8a.16xlarge"),
                    (waits(1, "xl", None), "m8a.4xlarge"),
                    (waits(1, "l", None), "m8a.2xlarge"),
                    (of_class(1, "l", "r"), "r8a.2xlarge"),
                ] {
                    let (w, key) = world("class-create", HostState::Creating, None);
                    write_leases(&home(&w).join(".agentspace"), vec![lease]);
                    let answer = by_zone(&SIZED, &PLAIN, &SIZED);
                    let aws = GpuAws::new(vec![missing(), outputs()], answer);
                    run(&w, &key, &aws, &FakeRemote::default());
                    assert_eq!(aws.calls()[1], PLAIN_CALL);
                    let deployed = aws.deploy_call();
                    let subnet = format!(" | SubnetId={SUBNET_2B} | ");
                    assert!(deployed.contains(&subnet), "{want}: {deployed}");
                    assert!(deployed.ends_with(&format!(" | InstanceType={want}")));
                }
            }

            /// With the types only a class has in no zone, a plain host is still made, where its own type is.
            #[test]
            fn a_plain_windows_host_needs_no_zone_with_the_class_type() {
                let (w, key) = world("class-fallback", HostState::Creating, None);
                let aws = GpuAws::new(vec![missing(), outputs()], by_zone(&SIZED, &SIZED, &SIZED));
                gpu_stack(&w, &key, &aws, None).unwrap();
                let subnet = format!(" | SubnetId={SUBNET_2A} | ");
                assert!(aws.deploy_call().contains(&subnet));
            }

            /// Class `r`'s type is decided and offered nowhere: its lease alone is refused and no stack is
            /// made, and the next run makes the plain lease's host.
            #[test]
            fn a_run_no_zone_can_make_a_class_r_host_for_refuses_that_lease_alone() {
                let (w, key) = world("class-run-none", HostState::Creating, None);
                let seed = [waits(1, "xl", None), of_class(2, "2xl", "r")];
                write_leases(&home(&w).join(".agentspace"), seed.to_vec());
                let offered = by_zone(&SIZED, &SIZED, &SIZED);
                let remote = FakeRemote::default();
                let aws = GpuAws::new(vec![missing()], offered.clone());
                assert_eq!(
                    run(&w, &key, &aws, &remote).message,
                    "agentspace: No zone of region 'us-east-2' offers instance type 'r8a.8xlarge'; no stack was made."
                );
                let after = [seed[0].clone(), refused(&seed[1], NONE_AT_2XL)];
                assert_eq!(leases(&w), after);
                let aws = GpuAws::new(vec![missing(), outputs()], offered);
                run(&w, &key, &aws, &remote);
                assert!(aws.deploy_call().ends_with(" | InstanceType=m8a.4xlarge"));
                assert_eq!(leases(&w), after);
            }

            /// Class `c` at both its sizes with class `m`'s `2xl` waiting asks for the larger type (D206 G4d).
            /// Offered nowhere, its `4xl` lease alone is refused, and the next run makes the host that
            /// the two left meet.
            #[test]
            fn a_run_at_4xl_of_class_c_with_no_zone_leaves_the_smaller_leases_for_the_next_run() {
                let (w, key) = world("class-run-4xl", HostState::Creating, None);
                let seed = [
                    of_class(1, "2xl", "m"),
                    of_class(2, "4xl", "c"),
                    of_class(3, "2xl", "c"),
                ];
                write_leases(&home(&w).join(".agentspace"), seed.to_vec());
                let smaller = ["m8a.4xlarge", "m8a.8xlarge", "m8a.16xlarge", "c8a.8xlarge"];
                let offered = by_zone(&smaller, &smaller, &smaller);
                let remote = FakeRemote::default();
                let aws = GpuAws::new(vec![missing()], offered.clone());
                assert_eq!(
                    run(&w, &key, &aws, &remote).message,
                    "agentspace: No zone of region 'us-east-2' offers instance type 'c8a.16xlarge'; no stack was made."
                );
                let none = NONE_AT_2XL.replace("'2xl'", "'4xl'");
                let after = [seed[0].clone(), refused(&seed[1], &none), seed[2].clone()];
                assert_eq!(leases(&w), after);
                let aws = GpuAws::new(vec![missing(), outputs()], offered);
                run(&w, &key, &aws, &remote);
                assert!(aws.deploy_call().ends_with(" | InstanceType=m8a.8xlarge"));
            }

            /// A run gives a host that no lease holds the type the waiting leases need, larger or smaller, though
            /// the host as it is would meet them all (D206 G4f; docs/operator.md, provision; plant rt9).
            #[test]
            fn a_run_on_an_unheld_host_changes_it_to_what_waits_larger_or_smaller() {
                for (have, lease, want) in [
                    ("m8a.8xlarge", waits(1, "2xl", None), "c8a.8xlarge"),
                    ("r8a.16xlarge", waits(1, "xl", None), "m8a.4xlarge"),
                    ("m8a.4xlarge", waits(1, "l", None), "m8a.2xlarge"),
                    ("g6e.4xlarge", waits(1, "xl", None), "m8a.4xlarge"),
                    ("r8a.4xlarge", of_class(1, "2xl", "m"), "m8a.8xlarge"),
                    ("m8a.4xlarge", of_class(1, "xl", "r"), "r8a.4xlarge"),
                ] {
                    let (w, key) = world("class-run-unheld", HostState::Ready, Some(have));
                    write_leases(&home(&w).join(".agentspace"), vec![lease]);
                    let offered = by_zone(&PLAIN, &PLAIN, &PLAIN);
                    let aws = GpuAws::new(vec![status("UPDATE_COMPLETE"), outputs()], offered);
                    run(&w, &key, &aws, &FakeRemote::default());
                    let given = format!(" | InstanceType={want}");
                    assert!(aws.deploy_call().ends_with(&given), "{have} to {want}");
                }
            }

            /// The type picked can be one that no waiting lease asks for by itself (D206 G4f): a plain `2xl`
            /// beside class `r`'s `xl` asks for `m8a.8xlarge`. Offered nowhere while each lease's own type is,
            /// no stack is made and no lease is refused.
            #[test]
            fn a_type_that_no_lease_asks_for_and_no_zone_offers_leaves_every_lease_pending() {
                let (w, key) = world("class-run-between", HostState::Creating, None);
                let seed = [waits(1, "2xl", None), of_class(2, "xl", "r")];
                write_leases(&home(&w).join(".agentspace"), seed.to_vec());
                let own = ["m8a.4xlarge", "c8a.8xlarge", "c8a.16xlarge", "r8a.4xlarge"];
                let aws = GpuAws::new(vec![missing()], by_zone(&own, &own, &own));
                assert_eq!(
                    run(&w, &key, &aws, &FakeRemote::default()).message,
                    "agentspace: No zone of region 'us-east-2' offers instance type 'm8a.8xlarge'; no stack was made."
                );
                assert_eq!(leases(&w), seed);
            }

            /// A class `c` lease made after a plain type was decided, here as the zones are read, is
            /// judged by its own type: left `pending` where that is offered, and refused where it is not.
            #[test]
            fn a_class_lease_made_after_a_plain_decision_is_judged_by_its_own_type() {
                for offered in [&["c8a.8xlarge"][..], &["m8a.8xlarge"][..]] {
                    let (w, key) = world("class-run-late", HostState::Creating, None);
                    let state = home(&w).join(".agentspace");
                    let plain = waits(1, "xl", None);
                    let late = of_class(2, "2xl", "c");
                    write_leases(&state, vec![plain.clone()]);
                    let aws = GpuAws::new(vec![missing()], by_zone(offered, &[], &[]));
                    let both = vec![plain.clone(), late.clone()];
                    *aws.at_offerings.borrow_mut() =
                        Some(Box::new(move || write_leases(&state, both)));
                    run(&w, &key, &aws, &FakeRemote::default());
                    let plain = refused(&plain, &NONE_AT_2XL.replace("'2xl'", "'xl'"));
                    let late = if offered == ["c8a.8xlarge"] {
                        late
                    } else {
                        refused(&late, NONE_AT_2XL)
                    };
                    assert_eq!(leases(&w), [plain, late], "{offered:?}");
                }
            }
        }
    }

    #[test]
    fn a_new_stack_needs_subnet_and_vpc_before_any_change() {
        let w = with_ca(World::new("host-no-subnet").with_deploy_files());
        let params = w.home().join(".agentspace").join("stack-parameters.json");
        std::fs::write(&params, r#"{"version":0,"parameters":{"VpcId":"VPC_X"}}"#).unwrap();
        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
        let aws = ScriptedAws::new(vec![missing()]);
        assert_eq!(
            host_stack(&w, &aws, None).unwrap_err().message,
            format!(
                "agentspace: {} MUST name SubnetId and VpcId for a new host's stack.",
                std::path::absolute(&params).unwrap().display()
            )
        );
        assert_eq!(aws.calls().len(), 1);
    }

    /// swimcoach's existence check, the one call a create's file failures follow (D111, D128).
    const SWIMCOACH_EXISTENCE: &str =
        "cloudformation describe-stacks [json] --stack-name | agentspace-host-swimcoach";

    /// A host's create reads the public key, then the parameters file, and each failure of either
    /// comes after its existence check alone, before any other AWS call or connection (operator.md,
    /// deploy, steps 1 and 2).
    #[test]
    fn deploys_file_failures_come_after_the_existence_check_alone() {
        let w = World::new("deploy-files");
        let key = w.home().join(".ssh").join("id_ed25519.pub");
        let params = w.home().join(".agentspace").join("stack-parameters.json");
        let key_abs = std::path::absolute(&key).unwrap();
        let params_abs = std::path::absolute(&params).unwrap();
        let run = |w: &World| {
            // swimcoach's host has no stack yet, so its deploy creates one.
            let aws = ScriptedAws::new(vec![missing()]);
            let remote = FakeRemote::default();
            let failure = w
                .run(|seams| {
                    deploy_using(
                        &w.ctx,
                        &CaEnv::default(),
                        &FakeSay::default(),
                        &aws,
                        &remote,
                        seams,
                    )
                })
                .unwrap_err();
            assert_eq!(aws.calls(), [SWIMCOACH_EXISTENCE]);
            assert!(remote.lines().is_empty());
            assert!(!w.ca_checked.get());
            failure.message
        };
        assert_eq!(
            run(&w),
            format!("agentspace: {} does not exist.", key_abs.display())
        );
        std::fs::create_dir_all(key.parent().unwrap()).unwrap();
        std::fs::write(&key, " \r\n\t").unwrap();
        assert_eq!(
            run(&w),
            format!("agentspace: {} is empty.", key_abs.display())
        );
        std::fs::write(&key, b"\xff\xfe").unwrap();
        assert_eq!(
            run(&w),
            format!("agentspace: Cannot read {}.", key_abs.display())
        );
        std::fs::remove_file(&key).unwrap();
        std::fs::create_dir(&key).unwrap();
        assert_eq!(
            run(&w),
            format!("agentspace: Cannot read {}.", key_abs.display())
        );
        std::fs::remove_dir(&key).unwrap();
        std::fs::write(&key, "ssh-ed25519 AAAA").unwrap();
        assert_eq!(
            run(&w),
            format!(
                "agentspace: Missing {}; copy infra\\stack-parameters.example.json and fill it in.",
                params_abs.display()
            )
        );
        std::fs::create_dir_all(params.parent().unwrap()).unwrap();
        std::fs::write(&params, r#"{"version":0,"parameters":{"VpcId":""}}"#).unwrap();
        assert_eq!(
            run(&w),
            format!(
                "agentspace: {} is not a valid stack parameters file: the parameter VpcId is empty.",
                params_abs.display()
            )
        );
    }

    /// With the operator's own seams, a host's create checks its stack (D111), then reads the key
    /// before anything else.
    #[test]
    fn deploy_with_the_operators_own_seams_reads_the_key_after_the_existence_check() {
        let dir = Scratch::new("own-seams-deploy");
        let ctx = ctx_in(dir.path());
        let (aws, remote) = (ScriptedAws::new(vec![missing()]), FakeRemote::default());
        let (result, asked_for_go) = with_the_operators_seams(&dir, |seams| {
            deploy_using(
                &ctx,
                &CaEnv::default(),
                &FakeSay::default(),
                &aws,
                &remote,
                seams,
            )
        });
        let key = std::path::absolute(&ctx.home)
            .unwrap()
            .join(".ssh")
            .join("id_ed25519.pub");
        assert_eq!(
            result.unwrap_err().message,
            format!("agentspace: {} does not exist.", key.display())
        );
        assert_eq!(aws.calls(), [SWIMCOACH_EXISTENCE]);
        assert!(remote.lines().is_empty());
        assert!(!asked_for_go);
    }

    #[test]
    fn a_status_no_update_starts_from_fails_before_any_change() {
        let w = World::new("host-rollback");
        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
        let aws = ScriptedAws::new(vec![status("ROLLBACK_COMPLETE")]);
        let m = host_stack(&w, &aws, None).unwrap_err().message;
        assert!(m.starts_with(&format!("agentspace: Stack '{STACK}' is ROLLBACK_COMPLETE")));
        assert_eq!(aws.calls().len(), 1);
        let aws = ScriptedAws::new(vec![Ok(json!({"Stacks": [{}]}))]);
        assert_eq!(
            host_stack(&w, &aws, None).unwrap_err().message,
            "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
        );
        let aws = ScriptedAws::new(vec![Err(AwsError::SignIn)]);
        assert_eq!(
            host_stack(&w, &aws, None).unwrap_err().message,
            SIGN_IN_MESSAGE
        );
    }

    #[test]
    fn a_project_with_no_record_is_refused() {
        let w = World::new("host-no-record");
        let aws = ScriptedAws::new(vec![]);
        assert_eq!(
            host_stack(&w, &aws, None).unwrap_err().message,
            "agentspace: Project 'example' has no host; provision -Host example makes one."
        );
        assert!(aws.calls().is_empty());
    }

    fn provision(w: &World, aws: &dyn Aws, say: &FakeSay) -> Result<(), Failure> {
        w.run(|seams| {
            crate::provision_using(
                &w.ctx,
                &CaEnv::default(),
                PROJECT,
                say,
                aws,
                &FakeRemote::default(),
                seams,
            )
        })
    }

    fn log_lines(w: &World) -> Vec<String> {
        log_lines_of(w, &agentspace_hosts::HostKey::linux_arm64(PROJECT))
    }

    /// AWS's refusal of a resize past the vCPU limit, as the stack's event gives it, and of a
    /// start past it, as `ec2 start-instances` does (made-up request ID; D193 X6).
    const VCPU_EVENT: &str = "You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. (Service: Ec2, Status Code: 400, Request ID: 00000000-0000-0000-0000-000000000000)";
    const VCPU_START: &str = "An error occurred (VcpuLimitExceeded) when calling the StartInstances operation: You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. Please visit http://aws.amazon.com/contact-us/ec2-request to request an adjustment to this limit.";

    const DEPLOY_FAILED: &str =
        "agentspace: Stack deploy failed; see the stack events in the console.";

    const EVENTS_CALL: &str = "cloudformation describe-stack-events [json] --stack-name | agentspace-host-example | --max-items | 100 | --cli-connect-timeout | 5 | --cli-read-timeout | 10";

    /// The events of an update the vCPU limit stopped, newest first, its own after now: the run
    /// reads an operation's events only from 60 seconds before it started its deploy.
    fn vcpu_events() -> Result<Value, AwsError> {
        vcpu_events_at(600)
    }

    /// [`vcpu_events`], stamped `from_now` seconds from the real clock's now.
    fn vcpu_events_at(from_now: i64) -> Result<Value, AwsError> {
        let at = agentspace_state::format_time(agentspace_state::now() + from_now);
        let stack = |status: &str| {
            json!({"ResourceType": "AWS::CloudFormation::Stack", "StackId": "made-up-stack-id",
                   "PhysicalResourceId": "made-up-stack-id", "ResourceStatus": status,
                   "Timestamp": at})
        };
        Ok(json!({"StackEvents": [
            stack("UPDATE_ROLLBACK_COMPLETE"),
            stack("UPDATE_ROLLBACK_IN_PROGRESS"),
            {"ResourceType": "AWS::EC2::Instance", "ResourceStatus": "UPDATE_FAILED",
             "ResourceStatusReason": VCPU_EVENT},
            stack("UPDATE_IN_PROGRESS"),
        ]}))
    }

    /// A `ready` host of `PROJECT`, and a stand-in whose `cloudformation deploy` answers
    /// `deploy` and whose events are `events`.
    fn refused_world(
        name: &str,
        deploy: AwsError,
        events: Result<Value, AwsError>,
    ) -> (World, ScriptedAws) {
        let w = World::new(name);
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
        aws.deploy = Err(deploy);
        *aws.inner.events.borrow_mut() = events;
        (w, aws)
    }

    /// X6 (D193): a run whose `cloudformation deploy` AWS refuses reads the stack's events once and
    /// logs AWS's reason just before `deploy failed`; the failure, its line and the record are as
    /// before. A read that fails, or answers no reason, writes no line.
    #[test]
    fn a_runs_refused_deploy_logs_awss_reason_before_deploy_failed() {
        let failed =
            "deploy failed reason=Stack deploy failed; see the stack events in the console.";
        let cases = [
            (
                vcpu_events(),
                Some(format!("deploy aws reason={VCPU_EVENT}")),
            ),
            (
                Err(AwsError::Failed("Read timeout on endpoint URL".into())),
                None,
            ),
            (Err(AwsError::SignIn), None),
            (Ok(json!({"StackEvents": []})), None),
            (Ok(Value::Null), None),
        ];
        for (events, reason) in cases {
            let what = format!("{events:?}");
            let (w, aws) = refused_world("vcpu-deploy", AwsError::Failed("boom".into()), events);
            let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(f.message, DEPLOY_FAILED, "{what}");
            assert_eq!(f.caller, crate::step_failed(DEPLOY_FAILED).caller, "{what}");
            let mut want = vec!["run begun".to_string()];
            want.extend(reason);
            want.push(failed.to_string());
            // The quick start's skip line, for a run whose own fingerprint could not be made, is not
            // this test's.
            let mut got = log_lines(&w);
            got.retain(|l| !l.starts_with("quick skipped "));
            assert_eq!(got, want, "{what}");
            let calls = aws.calls();
            assert!(
                calls[calls.len() - 2].starts_with("cloudformation deploy "),
                "{what}: {calls:?}"
            );
            assert_eq!(
                calls.last().map(String::as_str),
                Some(EVENTS_CALL),
                "{what}"
            );
            let r = record(&w, PROJECT);
            assert_eq!(
                (r.state, r.instance_type),
                (HostState::Ready, None),
                "{what}"
            );
        }
    }

    /// X6 (D193): a deploy refused before its change set adds no event, so the newest operation in
    /// the stack's events is an older one, whose reason the run MUST NOT log. The events are read,
    /// and no `deploy aws` line is written.
    #[test]
    fn a_runs_deploy_refused_over_an_older_operations_events_logs_no_reason() {
        let (w, aws) = refused_world(
            "vcpu-older",
            AwsError::Failed("boom".into()),
            vcpu_events_at(-6 * 3600),
        );
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        assert_eq!(f.message, DEPLOY_FAILED);
        assert_eq!(aws.calls().last().map(String::as_str), Some(EVENTS_CALL));
        let lines = log_lines(&w);
        assert!(
            !lines.iter().any(|l| l.starts_with("deploy aws ")),
            "{lines:?}"
        );
    }

    /// A sign-in that expired, and an `aws` that cannot be run, make no read; a person's `deploy`
    /// makes none either, and fails as before (D193 X6).
    #[test]
    fn only_a_runs_refused_deploy_reads_the_stacks_events() {
        for deploy in [
            AwsError::SignIn,
            AwsError::CannotRun("agentspace: Could not run x.".into()),
        ] {
            let (w, aws) = refused_world("vcpu-no-read", deploy.clone(), vcpu_events());
            let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(f, Failure::from(deploy.clone()), "{deploy:?}");
            let calls = aws.calls();
            assert!(
                !calls.iter().any(|c| c.contains("describe-stack-events")),
                "{deploy:?}: {calls:?}"
            );
            assert!(
                !log_lines(&w).iter().any(|l| l.starts_with("deploy aws ")),
                "{deploy:?}"
            );
        }
        let (w, aws) = refused_world(
            "vcpu-person",
            AwsError::Failed("boom".into()),
            vcpu_events(),
        );
        let w = with_ca(w);
        let f = host_stack(&w, &aws, Some("m9g.8xlarge")).unwrap_err();
        assert_eq!(f.message, DEPLOY_FAILED);
        let calls = aws.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(calls[1].starts_with("cloudformation deploy "), "{calls:?}");
    }

    /// X6 (D193): a start AWS refuses past the vCPU limit reaches the run's log with AWS's text, as
    /// every failed start does, in a full run.
    #[test]
    fn a_runs_refused_start_logs_awss_text() {
        let w = World::new("vcpu-start");
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
        *aws.inner.describe.borrow_mut() = stopped_instance();
        *aws.inner.start.borrow_mut() = Err(AwsError::Failed(VCPU_START.into()));
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        assert_eq!(f.message, format!("agentspace: {VCPU_START}"));
        assert_eq!(
            log_lines(&w).last(),
            Some(&format!("start failed reason={VCPU_START}"))
        );
    }

    /// The host's name in the console after a deploy (docs/operator.md, "The host's name in the EC2
    /// console"; D210; E1.15-T02-S14, #0585). What the tags hold is checked in
    /// agentspace-driver-ec2/tests/console_name.rs; the region of the call is in the pins of `region`.
    mod console_name {
        use super::*;

        /// The call for a listed `PROJECT`'s `linux/arm64` host.
        const NAMED: &str = TAGGED;

        /// The warning's one line.
        fn warned(why: &str) -> String {
            format!(
                "warning: agentspace: The name of the host of 'example' in the EC2 console could not be set: {why}; its next deploy or ready lease sets it."
            )
        }

        /// Each failure of the call, with an ID in what AWS said, and its reason.
        fn failures() -> [(AwsError, &'static str); 3] {
            [
                (
                    AwsError::Failed(format!("UnauthorizedOperation on {ID}")),
                    "AWS refused the call",
                ),
                (AwsError::SignIn, "the AWS sign-in has expired"),
                (
                    AwsError::CannotRun(format!("agentspace: Could not run {ID}.")),
                    "the AWS CLI could not be started",
                ),
            ]
        }

        /// A listed `PROJECT` with a `ready` host.
        fn world(name: &str) -> World {
            let w = with_ca(World::new(name).with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            std::fs::write(
                home(&w).join(".agentspace").join("projects.json"),
                r#"{"version":0,"projects":[{"name":"example","approved":"2026-11-20"}]}"#,
            )
            .unwrap();
            w
        }

        fn deploy_host(w: &World, aws: &ScriptedAws, say: &FakeSay) -> Result<String, Failure> {
            w.run(|seams| {
                crate::deploy::host_stack(&w.ctx, &CaEnv::default(), PROJECT, None, say, aws, seams)
            })
        }

        /// A stand-in whose start fails, so a full run ends at step 5, after its deploy.
        fn until_start() -> ScriptedAws {
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = Err(AwsError::Failed("no such instance".into()));
            aws
        }

        fn tags(aws: &ScriptedAws) -> Vec<String> {
            aws.calls()
                .into_iter()
                .filter(|c| c.starts_with("ec2 create-tags"))
                .collect()
        }

        /// A deploy that creates the stack and one that updates it name the host once, last, and say
        /// nothing of it.
        #[test]
        fn a_deploy_that_succeeded_names_its_host() {
            for first in [missing(), status("UPDATE_COMPLETE")] {
                let w = world("name-deploy");
                let (aws, say) = (ScriptedAws::new(vec![first, outputs()]), FakeSay::default());
                assert_eq!(deploy_host(&w, &aws, &say).unwrap(), ID);
                assert_eq!(aws.calls().last().unwrap(), NAMED);
                assert_eq!(tags(&aws).len(), 1);
                assert!(say.lines().iter().all(|l| l.starts_with("progress: ")));
            }
        }

        /// D210 Y9: a deploy names its host by the label of the newest `ready` lease there, a ticket or a
        /// keyword. With leases that cannot be read it sets the other tag alone.
        #[test]
        fn a_deploy_names_its_host_by_the_label_of_a_ready_lease() {
            const LEASE: &str = r#"{"version":0,"leases":[{"id":"8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9001","project":"example","state":"ready","platform":"linux/arm64","profile":"agent-linux","size":"m","label":"LABEL","ttl_seconds":3600,"created_at":"2026-11-23T10:00:00Z","expires_at":"2099-01-01T00:00:00Z","ssh":{"host_alias":"agentspace-example-8d41b6a2","user":"ubuntu"},"driver":"ec2"}]}"#;
            let other_tag_alone = NAMED.replace(
                "Key=Name,Value=agentspace - project: example - Linux/arm64 - architect | ",
                "",
            );
            for (leases, want) in [
                (
                    LEASE.replace("LABEL", "#0553"),
                    NAMED.replace("architect", "architect - #0553"),
                ),
                (
                    LEASE.replace("LABEL", "architect"),
                    NAMED.replace("architect", "architect - architect"),
                ),
                // Whom the lease says the host is for, in its own project's place (D248).
                (
                    LEASE.replace(
                        "\"label\":\"LABEL\"",
                        "\"for\":\"agentspace\",\"label\":\"#0660-win-11\"",
                    ),
                    NAMED
                        .replace("project: example", "project: agentspace")
                        .replace("architect", "architect - #0660-win-11"),
                ),
                (
                    LEASE.replace("\"label\":\"LABEL\"", "\"for\":\"agentspace\""),
                    NAMED.replace("project: example", "project: agentspace"),
                ),
                (LEASE.replace("\"label\":\"LABEL\",", ""), NAMED.to_string()),
                ("not json".to_string(), other_tag_alone),
            ] {
                let w = world("name-label");
                let file = home(&w).join(".agentspace").join("leases.json");
                std::fs::write(file, leases).unwrap();
                let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
                assert_eq!(deploy_host(&w, &aws, &FakeSay::default()).unwrap(), ID);
                assert_eq!(tags(&aws), [want]);
            }
        }

        /// D248: a deploy inside a run is made while its lease is `pending`, so a new host is named by that
        /// lease from the first.
        #[test]
        fn a_deploy_names_a_new_host_by_its_pending_lease() {
            const LEASE: &str = r##"{"version":0,"leases":[{"id":"8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9001","project":"example","state":"pending","platform":"linux/arm64","profile":"agent-linux","size":"m","for":"agentspace","label":"#0660-win-11","ttl_seconds":3600,"created_at":"2026-11-23T10:00:00Z","driver":"ec2"}]}"##;
            let w = world("name-pending");
            let file = home(&w).join(".agentspace").join("leases.json");
            std::fs::write(file, LEASE).unwrap();
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            assert_eq!(deploy_host(&w, &aws, &FakeSay::default()).unwrap(), ID);
            let want = NAMED
                .replace("project: example", "project: agentspace")
                .replace("architect", "architect - #0660-win-11");
            assert_eq!(tags(&aws), [want]);
        }

        /// A deploy whose call fails has succeeded all the same, with one warning that holds nothing of
        /// AWS's.
        #[test]
        fn a_deploy_whose_host_cannot_be_named_succeeds_with_one_warning() {
            for (error, why) in failures() {
                let w = world("name-deploy-fails");
                let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
                *aws.inner.tags.borrow_mut() = Err(error);
                let say = FakeSay::default();
                assert_eq!(deploy_host(&w, &aws, &say).unwrap(), ID, "{why}");
                assert_eq!(say.lines().last(), Some(&warned(why)));
                assert_eq!(tags(&aws).len(), 1, "No second try: {why}");
                let r = record(&w, PROJECT);
                assert_eq!(r.instance_id.as_deref(), Some(ID));
            }
        }

        /// A deploy that failed names nothing, a person's or a run's.
        #[test]
        fn a_deploy_that_failed_names_nothing() {
            let refused = || {
                let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
                aws.deploy = Err(AwsError::Failed("boom".into()));
                aws
            };
            let (w, aws) = (world("name-refused"), refused());
            deploy_host(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(tags(&aws), Vec::<String>::new());
            let (w, aws) = (world("name-refused-run"), refused());
            provision(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(tags(&aws), Vec::<String>::new());
        }

        /// A full run names its host once its deploy is done, before it starts it, and logs nothing of
        /// it.
        #[test]
        fn a_runs_deploy_names_its_host_and_logs_nothing_of_it() {
            let (w, aws) = (world("name-run"), until_start());
            provision(&w, &aws, &FakeSay::default()).unwrap_err();
            assert_eq!(tags(&aws), [NAMED]);
            let calls = aws.calls();
            let at = |head: &str| calls.iter().position(|c| c.starts_with(head));
            assert!(at("ec2 create-tags") < at("ec2 describe-instances"));
            let lines = log_lines(&w);
            assert!(lines.contains(&"deploy done".to_owned()), "{lines:?}");
            assert!(!lines.iter().any(|l| l.starts_with("name ")), "{lines:?}");
        }

        /// A run whose call fails goes on to its next step, with the one warning and one log line.
        #[test]
        fn a_run_whose_host_cannot_be_named_goes_on_and_logs_why() {
            for (error, why) in failures() {
                let (w, aws) = (world("name-run-fails"), until_start());
                *aws.inner.tags.borrow_mut() = Err(error);
                let say = FakeSay::default();
                let f = provision(&w, &aws, &say).unwrap_err();
                assert_eq!(f.message, "agentspace: no such instance", "{why}");
                assert_eq!(
                    log_lines(&w)[2..],
                    [
                        "deploy done".to_owned(),
                        format!("name failed reason={why}"),
                        "start failed reason=no such instance".to_owned(),
                    ]
                );
                let warnings: Vec<String> = say
                    .lines()
                    .into_iter()
                    .filter(|l| l.starts_with("warning: "))
                    .collect();
                assert_eq!(warnings, [warned(why)]);
            }
        }
    }

    /// The lines of the host `key`'s `provision.log`, each without its time.
    fn log_lines_of(w: &World, key: &agentspace_hosts::HostKey) -> Vec<String> {
        let path = agentspace_hosts::host_log_path_keyed(&home(w), key);
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(said)
            .collect()
    }

    /// The quick start (D162; E1.06-T02-S01, #0443): a run on a `ready` host whose fingerprint
    /// matches only starts it and waits; any other run is a full run, its log saying why.
    mod quick_start {
        use super::*;
        use crate::fingerprint::{self, NoFingerprint};
        use agentspace_hosts::{Fingerprint, Host};

        /// A change to one part of a fingerprint, or to a world.
        type PrintChange = fn(&mut Fingerprint);
        type WorldChange = fn(&mut World);

        /// What a full run would send now in `w`, computed through `w`'s own seams; the programs
        /// it asked for are forgotten.
        fn now_print(w: &World) -> Result<Fingerprint, NoFingerprint> {
            let print = w.run(|seams| {
                fingerprint::compute(
                    &w.ctx,
                    &CaEnv::default(),
                    &agentspace_platforms::LINUX_ARM64,
                    seams,
                )
            });
            w.programs.borrow_mut().clear();
            print
        }

        pub(super) fn time(offset: i64) -> String {
            agentspace_state::format_time(agentspace_state::now() + offset)
        }

        /// Seeds `PROJECT`'s record in `state` as a full run an hour ago left it, at `m9g.xlarge`
        /// with what a full run would send now, then `change` to it.
        pub(super) fn seed(w: &World, state: HostState, change: impl FnOnce(&mut Host)) {
            w.seed_registry(None, &[(PROJECT, state)]);
            let home = home(w);
            let print = now_print(w).unwrap();
            let held = agentspace_hosts::lock(&home).unwrap();
            let mut hosts = agentspace_hosts::read(&home).unwrap();
            let r = hosts
                .hosts
                .iter_mut()
                .find(|h| h.project == PROJECT)
                .unwrap();
            r.instance_id = Some(ID.to_string());
            r.instance_type = Some("m9g.xlarge".to_string());
            r.last_attempt_at = Some(time(-3700));
            r.last_success_at = Some(time(-3600));
            r.full_run_at = r.last_success_at.clone();
            r.fingerprint = Some(print);
            change(r);
            agentspace_hosts::write(&home, &hosts, &held).unwrap();
        }

        fn run(
            w: &World,
            aws: &dyn Aws,
            say: &FakeSay,
            remote: &FakeRemote,
        ) -> Result<(), Failure> {
            w.run(|seams| {
                crate::provision_using(&w.ctx, &CaEnv::default(), PROJECT, say, aws, remote, seams)
            })
        }

        /// A full run whose deploy succeeds and whose start fails, so it ends at step 5.
        fn full_until_start() -> ScriptedAws {
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = Err(AwsError::Failed("no such instance".into()));
            aws
        }

        fn lines(head: &[&str]) -> Vec<String> {
            head.iter().map(|l| l.to_string()).collect()
        }

        /// The full run's lines after a `quick` line: its deploy, and its start that failed.
        fn full_after(quick: &str) -> Vec<String> {
            lines(&[
                "run begun",
                quick,
                "deploy done",
                "start failed reason=no such instance",
            ])
        }

        #[test]
        fn a_ready_host_whose_fingerprint_matches_is_started_and_nothing_more() {
            let w = World::new("quick-start").printable();
            seed(&w, HostState::Ready, |_| {});
            let before = record(&w, PROJECT);
            let (aws, say, remote) = (
                ScriptedAws::new(vec![]),
                FakeSay::default(),
                FakeRemote::default(),
            );
            run(&w, &aws, &say, &remote).unwrap();
            assert_eq!(
                log_lines(&w),
                lines(&[
                    "run begun",
                    "quick begun",
                    "start done",
                    "record done",
                    "place done placed=0",
                    "run done",
                ])
            );
            // No deploy, no stack read (the record holds its instance ID), no ssh, no push.
            let calls = aws.calls();
            assert!(
                calls.iter().all(|c| !c.starts_with("cloudformation")),
                "{calls:?}"
            );
            assert!(
                calls
                    .iter()
                    .any(|c| c.starts_with("ec2 describe-instances")),
                "{calls:?}"
            );
            // Nor is anything asked of the boot disk, or of any other.
            assert!(calls.iter().all(|c| !c.contains("volume")), "{calls:?}");
            assert!(remote.lines().is_empty(), "{:?}", remote.lines());
            assert!(w.pushed.borrow().is_empty());
            assert!(
                say.lines()
                    .iter()
                    .all(|l| !l.contains("gh in on this host once"))
            );
            // The record: its success is the quick start's; its full run and fingerprint are kept.
            let r = record(&w, PROJECT);
            assert_eq!(r.state, HostState::Ready);
            assert_eq!(r.full_run_at, before.full_run_at);
            assert_eq!(r.fingerprint, before.fingerprint);
            assert_eq!(r.instance_type, before.instance_type);
            assert_eq!(r.instance_id, before.instance_id);
            let attempt =
                agentspace_state::parse_time(r.last_attempt_at.as_deref().unwrap()).unwrap();
            let success =
                agentspace_state::parse_time(r.last_success_at.as_deref().unwrap()).unwrap();
            assert!(success >= attempt && attempt > agentspace_state::now() - 600);
            assert_ne!(r.last_success_at, r.full_run_at);
        }

        /// A full run leaves its host's boot disk at the speed it was made with (D230 X1): it asks AWS
        /// nothing about a volume, logs and warns nothing of a disk, and goes from its start to its set-up.
        fn a_full_run_leaves_the_boot_disk_alone(platform: &str) {
            let w = World::new("full-run-cheap").with_deploy_files();
            let key = seed_on(&w, platform);
            let aws = ScriptedAws::new(vec![status("CREATE_COMPLETE"), outputs()]);
            let say = FakeSay::default();
            // It ends at the set-up's own ssh, which is not there to start, and off Windows before that, where
            // no key can be made.
            let remote = FakeRemote::default();
            w.run(|seams| {
                crate::provision_keyed_using(
                    &w.ctx,
                    &CaEnv::default(),
                    &key,
                    &say,
                    &aws,
                    &remote,
                    seams,
                )
            })
            .unwrap_err();
            assert!(remote.lines().is_empty());
            let lines = log_lines_of(&w, &key);
            assert_eq!(lines[..3], ["run begun", "deploy done", "start done"]);
            let failed = lines.last().unwrap();
            assert!(failed.starts_with("setup failed reason="), "{lines:?}");
            assert_eq!(lines.len(), 4, "{lines:?}");
            let calls = aws.calls();
            assert!(calls.iter().all(|c| !c.contains("volume")), "{calls:?}");
            let said = say.lines();
            assert!(said.iter().all(|l| !l.contains("disk")), "{said:?}");
        }

        #[test]
        fn a_full_run_of_a_linux_arm64_host_leaves_its_boot_disk_alone() {
            a_full_run_leaves_the_boot_disk_alone("linux/arm64");
        }

        #[test]
        fn a_full_run_of_a_windows_host_leaves_its_boot_disk_alone() {
            a_full_run_leaves_the_boot_disk_alone("windows/amd64");
        }

        /// A whole run gives a lease's disks the access `sync` prepares (D217 K3): the CA is checked and the
        /// host's key made before the first ssh, which off Windows cannot be done. The disk fails there, or
        /// on Windows at the call that would make it, and the run still ends well.
        #[test]
        fn a_run_prepares_the_hosts_access_for_a_leases_disks() {
            let w = World::new("quick-disk").printable();
            seed(&w, HostState::Ready, |r| {
                r.instance_type = Some("c9g.xlarge".to_string())
            });
            let mut lease = super::setup_note::pending("m");
            lease.disks = vec![agentspace_state::Disk {
                name: "git-repo".to_string(),
                from: None,
                gib: 100,
                iops: None,
                mbps: None,
            }];
            let id = lease.id.clone();
            let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
                leases: vec![lease],
            })
            .unwrap();
            std::fs::write(home(&w).join(".agentspace").join("leases.json"), bytes).unwrap();
            let (aws, remote) = (ScriptedAws::new(vec![]), FakeRemote::default());
            *aws.inner.describe.borrow_mut() = Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": "c9g.xlarge",
                "State": {"Name": "running"}, "LaunchTime": "2020-01-01T00:00:00+00:00",
                "Placement": {"AvailabilityZone": "us-east-2b"},
                "BlockDeviceMappings": [{"DeviceName": "/dev/sda1"}]
            }]}]}));
            run(&w, &aws, &FakeSay::default(), &remote).unwrap();
            let lines = log_lines(&w);
            let why = if cfg!(windows) {
                "unexpected call"
            } else {
                "Could not make the operator's key "
            };
            let at = lines
                .iter()
                .position(|l| l == "place done placed=0")
                .unwrap();
            assert_eq!(lines[at + 1], "disk begun disk=git-repo", "{lines:?}");
            assert!(
                lines[at + 2].starts_with(&format!("disk failed disk=git-repo reason={why}")),
                "{lines:?}"
            );
            assert_eq!(
                lines[at + 3..],
                [
                    "place done placed=0".to_string(),
                    format!(
                        "place failed lease={id} reason=Its disk git-repo is not ready on the host."
                    ),
                    "run done".to_string(),
                ]
            );
            // The host's own question, and nothing else, reached the host.
            assert_eq!(remote.lines().len(), usize::from(cfg!(windows)));
            let note = agentspace_hosts::read_run_note(
                &home(&w),
                &agentspace_hosts::HostKey::linux_arm64(PROJECT),
            );
            assert!(matches!(
                note.unwrap().cause,
                agentspace_hosts::SetupCause::Disks(_)
            ));
            // The full run before it stands, so the next try is a quick start too.
            let r = record(&w, PROJECT);
            assert!(r.full_run_at.is_some() && r.fingerprint.is_some());
            assert_eq!(r.last_success_at, None);
        }

        #[test]
        fn each_part_that_differs_makes_a_full_run_that_says_which() {
            let cases: [(PrintChange, &str); 5] = [
                (|f| f.system = "f".repeat(64), "The system files differ."),
                (
                    |f| f.ca = format!("SHA256:{}", "Z".repeat(43)),
                    "The CA differs.",
                ),
                (|f| f.claude_md = "e".repeat(64), "CLAUDE.md differs."),
                (
                    |f| f.localswim = "absent".to_string(),
                    "The localswim CLI differs.",
                ),
                (|f| f.operator = "d".repeat(64), "The operator differs."),
            ];
            for (change, reason) in cases {
                let w = World::new("quick-differs").printable();
                seed(&w, HostState::Ready, |r| {
                    change(r.fingerprint.as_mut().unwrap())
                });
                let f = run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(f.message, "agentspace: no such instance");
                assert_eq!(
                    log_lines(&w),
                    full_after(&format!("quick skipped reason={reason}")),
                    "{reason}"
                );
                // Step 4.2 removed both, and the run that failed recorded neither.
                let r = record(&w, PROJECT);
                assert_eq!((r.full_run_at, r.fingerprint), (None, None), "{reason}");
                assert_eq!(r.state, HostState::Ready);
            }
        }

        #[test]
        fn a_full_run_7_days_old_or_after_now_makes_a_full_run() {
            for offset in [-604_800 - 3600, -604_800 * 4, 3600] {
                let w = World::new("quick-old").printable();
                seed(&w, HostState::Ready, |r| r.full_run_at = Some(time(offset)));
                run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(
                    log_lines(&w),
                    full_after("quick skipped reason=The last full run is 7 days old or more."),
                    "{offset}"
                );
            }
        }

        #[test]
        fn a_host_not_at_the_size_asked_for_makes_a_full_run() {
            for instance_type in [None, Some("t4g.small"), Some("m8a.xlarge")] {
                let w = World::new("quick-size").printable();
                seed(&w, HostState::Ready, |r| {
                    r.instance_type = instance_type.map(str::to_string)
                });
                run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(
                    log_lines(&w),
                    full_after("quick skipped reason=The host is not at the size asked for."),
                    "{instance_type:?}"
                );
            }
        }

        /// X6 (D193): a quick start AWS refuses past the vCPU limit logs AWS's text as `quick
        /// failed`, and the full run after it logs its own refused start.
        #[test]
        fn a_quick_start_aws_refuses_logs_awss_text() {
            let w = World::new("quick-vcpu").printable();
            seed(&w, HostState::Ready, |_| {});
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = stopped_instance();
            *aws.inner.start.borrow_mut() = Err(AwsError::Failed(VCPU_START.into()));
            let f = run(&w, &aws, &FakeSay::default(), &FakeRemote::default()).unwrap_err();
            assert_eq!(f.message, format!("agentspace: {VCPU_START}"));
            assert_eq!(
                log_lines(&w),
                [
                    "run begun".to_string(),
                    "quick begun".to_string(),
                    format!("quick failed reason={VCPU_START}"),
                    "deploy done".to_string(),
                    format!("start failed reason={VCPU_START}"),
                ]
            );
        }

        /// D195 R5: a quick start whose patch check AWS refused, at its send or in its result, goes on,
        /// records the host `ready` and leaves no note; its warning is printed, and is one line of the
        /// log, the CLI's own words of a profile with no role included.
        #[test]
        fn a_quick_start_whose_check_is_refused_goes_on_and_logs_its_warning() {
            /// [`FakeAws`] with a host that has just started, whose sends go through the profile.
            struct Refusing {
                inner: FakeAws,
                in_result: bool,
            }
            impl Aws for Refusing {
                fn call(&self, call: &Call) -> Result<Value, AwsError> {
                    if let Some(reply) = crate::tests::boot_read(call) {
                        return reply;
                    }
                    let answer = self.inner.call(call);
                    if self.in_result && call.operation == "get-command-invocation" {
                        return Ok(json!({"Status": "Failed", "StatusDetails": "AccessDenied"}));
                    }
                    answer
                }
                fn call_routed(&self, call: &Call) -> (Result<Value, AwsError>, bool) {
                    (self.call(call), call.operation == "send-command")
                }
            }
            let no_role = AwsError::Failed(
                "Unable to locate credentials. You can configure credentials by running \"aws login\"."
                    .into(),
            );
            for (send, message) in [
                (None, agentspace_box::refused_check(ID, true)),
                (
                    Some(no_role.clone()),
                    agentspace_box::unsent_check(ID, true, &no_role),
                ),
            ] {
                let w = World::new("quick-refused").printable();
                seed(&w, HostState::Ready, |_| {});
                let inner = FakeAws::default();
                *inner.describe.borrow_mut() = Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": STACK_TYPE,
                    "State": {"Name": "running"}, "LaunchTime": time(0)
                }]}]}));
                let in_result = send.is_none();
                if let Some(error) = send {
                    *inner.send.borrow_mut() = Err(error);
                }
                let aws = Refusing { inner, in_result };
                let say = FakeSay::default();
                run(&w, &aws, &say, &FakeRemote::default()).unwrap();
                let bare = message.strip_prefix("agentspace: ").unwrap();
                assert_eq!(
                    log_lines(&w),
                    lines(&[
                        "run begun",
                        "quick begun",
                        &format!("quick warning reason={bare}"),
                        "start done",
                        "record done",
                        "place done placed=0",
                        "run done",
                    ])
                );
                let warned = format!("warning: {message}");
                assert_eq!(say.lines().iter().filter(|l| **l == warned).count(), 1);
                assert_eq!(record(&w, PROJECT).state, HostState::Ready);
                let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
                assert!(!agentspace_hosts::host_run_refused_path_keyed(&home(&w), &key).exists());
            }
        }

        #[test]
        fn a_record_not_ready_or_with_no_fingerprint_gets_no_quick_line() {
            let w = World::new("quick-none").printable();
            seed(&w, HostState::Ready, |r| {
                r.fingerprint = None;
                r.full_run_at = None;
            });
            run(
                &w,
                &full_until_start(),
                &FakeSay::default(),
                &FakeRemote::default(),
            )
            .unwrap_err();
            assert_eq!(
                log_lines(&w),
                lines(&[
                    "run begun",
                    "deploy done",
                    "start failed reason=no such instance"
                ])
            );
            // A record that was not `ready`, with a fingerprint that matches.
            for state in [HostState::Creating, HostState::Failed] {
                let w = World::new("quick-not-ready").printable();
                seed(&w, state, |_| {});
                run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(
                    log_lines(&w),
                    lines(&[
                        "run begun",
                        "deploy done",
                        "start failed reason=no such instance"
                    ]),
                    "{state:?}"
                );
                let r = record(&w, PROJECT);
                assert_eq!(
                    (r.state, r.full_run_at, r.fingerprint),
                    (HostState::Failed, None, None)
                );
            }
        }

        #[test]
        fn a_fingerprint_that_cannot_be_made_makes_a_full_run_that_says_why() {
            let cases: [(WorldChange, &str); 4] = [
                (
                    |w| {
                        w.ca = Err(crate::step_failed(
                            "agentspace: The CA's key cannot be read.",
                        ))
                    },
                    "quick skipped reason=The fingerprint could not be made: The CA's key cannot be read.",
                ),
                (
                    |w| w.status_out = Some(b" M main.go\0".to_vec()),
                    "quick skipped reason=The localswim checkout has uncommitted changes.",
                ),
                (
                    |w| w.git = None,
                    "quick skipped reason=The fingerprint could not be made: No git is on PATH, so the localswim checkout's commit cannot be read.",
                ),
                (
                    |w| {
                        w.operator = Err(
                            "agentspace: The operator's own program cannot be read: denied."
                                .to_string(),
                        )
                    },
                    "quick skipped reason=The fingerprint could not be made: The operator's own program cannot be read: denied.",
                ),
            ];
            for (change, line) in cases {
                let mut w = World::new("quick-no-print").printable();
                seed(&w, HostState::Ready, |_| {});
                change(&mut w);
                run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(log_lines(&w), full_after(line), "{line}");
            }
        }

        #[test]
        fn a_quick_start_that_fails_goes_on_as_a_full_run_under_the_same_lock() {
            let w = World::new("quick-failed").printable();
            seed(&w, HostState::Ready, |_| {});
            let aws = full_until_start();
            let f = run(&w, &aws, &FakeSay::default(), &FakeRemote::default()).unwrap_err();
            assert_eq!(f.message, "agentspace: no such instance");
            assert_eq!(
                log_lines(&w),
                lines(&[
                    "run begun",
                    "quick begun",
                    "quick failed reason=no such instance",
                    "deploy done",
                    "start failed reason=no such instance",
                ])
            );
            // The full run's deploy came after the quick start's one read of the instance.
            let calls = aws.calls();
            assert!(calls[0].starts_with("ec2 describe-instances"), "{calls:?}");
            assert!(
                calls[1].starts_with("cloudformation describe-stacks"),
                "{calls:?}"
            );
            let r = record(&w, PROJECT);
            assert_eq!((r.full_run_at, r.fingerprint), (None, None));
            // Only one run lock was taken: none is left held.
            assert!(
                agentspace_hosts::try_run_lock(&home(&w), PROJECT)
                    .unwrap()
                    .is_some()
            );
        }

        /// #0672: a host whose patch check gives no answer of its own lacks what runs it, such as a Windows
        /// host's PowerShell 7, so the quick start fails and the full run follows, which puts it back. A
        /// check that ran, whatever it found, keeps the quick start.
        #[test]
        fn a_quick_start_whose_patch_check_gives_no_answer_goes_on_in_full() {
            let started = || {
                let aws = FakeAws::default();
                *aws.describe.borrow_mut() = Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": STACK_TYPE,
                    "State": {"Name": "running"}, "LaunchTime": time(0)
                }]}]}));
                aws
            };
            for (answer, is_quick) in [("", false), ("unknown", true), ("failed", true)] {
                let w = World::new("quick-unanswered").printable();
                seed(&w, HostState::Ready, |_| {});
                let aws = started();
                *aws.answer.borrow_mut() = answer;
                // How the full run ends after its deploy is not this test's.
                let ended = run(&w, &aws, &FakeSay::default(), &FakeRemote::default());
                assert!(ended.is_ok() || !is_quick, "{answer:?}");
                let lines = log_lines(&w);
                let next = if is_quick {
                    ["start done", "record done"]
                } else {
                    [
                        "quick failed reason=The host's patch check gave no answer, so a program that the host runs may be missing.",
                        "deploy done",
                    ]
                };
                assert_eq!(lines[1], "quick begun", "{answer:?}: {lines:?}");
                assert_eq!(lines[2..4], next, "{answer:?}: {lines:?}");
            }
        }

        /// Step 4.2 removes both before the lease state file is read, so a run that fails at 4.3,
        /// before any `deploy` of its own, leaves neither (pin P30's rule, D162 Q2).
        #[test]
        fn step_4_2_removes_both_before_the_leases_are_read() {
            let w = World::new("quick-step-4-2").printable();
            seed(&w, HostState::Ready, |_| {});
            let dir = home(&w).join(".agentspace");
            std::fs::write(dir.join("leases.json"), "not json").unwrap();
            let aws = ScriptedAws::new(vec![]);
            let f = run(&w, &aws, &FakeSay::default(), &FakeRemote::default()).unwrap_err();
            assert!(
                f.message.starts_with("agentspace: The lease state file "),
                "{}",
                f.message
            );
            assert!(aws.calls().is_empty());
            // The choice could not read the leases either: no `quick` line.
            assert_eq!(log_lines(&w).len(), 2, "{:?}", log_lines(&w));
            assert_eq!(log_lines(&w)[0], "run begun");
            let r = record(&w, PROJECT);
            assert_eq!(
                (r.full_run_at, r.fingerprint, r.instance_type),
                (None, None, None)
            );
            assert_eq!(r.state, HostState::Ready);
        }

        #[test]
        fn a_failed_deploy_after_step_4_2_leaves_neither_member() {
            let w = World::new("quick-deploy-failed").printable();
            seed(&w, HostState::Ready, |r| r.instance_type = None);
            let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
            aws.deploy = Err(AwsError::Failed("failed".into()));
            run(&w, &aws, &FakeSay::default(), &FakeRemote::default()).unwrap_err();
            let r = record(&w, PROJECT);
            assert_eq!(
                (r.full_run_at, r.fingerprint, r.instance_type),
                (None, None, None)
            );
            assert_eq!(r.state, HostState::Ready);
        }

        #[test]
        fn every_persons_deploy_removes_both_whether_a_type_is_passed_or_none() {
            for instance_type in [None, Some("m9g.2xlarge")] {
                let w = World::new("quick-person-deploy").printable();
                seed(&w, HostState::Ready, |_| {});
                let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
                aws.deploy = Err(AwsError::Failed("failed".into()));
                host_stack(&w, &aws, instance_type).unwrap_err();
                let r = record(&w, PROJECT);
                assert_eq!(
                    (r.full_run_at, r.fingerprint),
                    (None, None),
                    "{instance_type:?}"
                );
                // The type goes only with a type passed (pin P30).
                assert_eq!(
                    r.instance_type.is_none(),
                    instance_type.is_some(),
                    "{instance_type:?}"
                );
            }
        }

        /// The registry lock's message, for the world's own `hosts.lock`.
        fn hosts_lock_held(w: &World) -> String {
            format!(
                "agentspace: The host registry's lock {} is held by another program; try again.",
                agentspace_hosts::hosts_lock_path(&home(w)).display()
            )
        }

        /// D162 R1, pin P30: a person's `deploy` with no type, on a record that holds neither of a
        /// full run's members, takes no `hosts.lock` before `cloudformation deploy`, as before
        /// v1.06. With the lock held, its calls are the existence check, then the deploy, and the
        /// lock's failure comes after them, at the read-back's first write. The lock is held for
        /// the whole 30 seconds: this test takes that long.
        #[test]
        fn a_deploy_with_no_type_and_no_full_run_takes_no_lock_before_its_deploy() {
            let w = World::new("quick-deploy-no-type-lock");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            let before = std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap();
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            let held = agentspace_hosts::lock(&home(&w)).unwrap();
            let f = host_stack(&w, &aws, None).unwrap_err();
            drop(held);
            let calls = aws.calls();
            assert_eq!(calls.len(), 2, "{calls:?}");
            assert!(
                calls[0].starts_with("cloudformation describe-stacks"),
                "{calls:?}"
            );
            assert!(calls[1].starts_with("cloudformation deploy"), "{calls:?}");
            assert_eq!(f.message, hosts_lock_held(&w));
            assert_eq!(
                std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap(),
                before
            );
        }

        /// D162 R1: a person's `deploy` with no type, on a record that holds a full run's members,
        /// removes both before `cloudformation deploy`, under `hosts.lock`, and keeps the type
        /// (pin P30). With the lock held, the removal fails after its 30 seconds and the deploy is
        /// never called; this test takes that long.
        #[test]
        fn a_deploy_with_no_type_removes_a_full_runs_members_before_its_deploy() {
            // The lock free: both removed, the type kept, the deploy called.
            let w = World::new("quick-deploy-no-type-removes").printable();
            seed(&w, HostState::Ready, |_| {});
            let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
            aws.deploy = Err(AwsError::Failed("failed".into()));
            host_stack(&w, &aws, None).unwrap_err();
            let r = record(&w, PROJECT);
            assert_eq!((r.full_run_at, r.fingerprint), (None, None));
            assert_eq!(r.instance_type.as_deref(), Some("m9g.xlarge"));
            assert!(
                aws.calls()
                    .iter()
                    .any(|c| c.starts_with("cloudformation deploy"))
            );
            // The lock held: the removal waits on it before the deploy, and fails; nothing written.
            let w = World::new("quick-deploy-no-type-lock-first").printable();
            seed(&w, HostState::Ready, |_| {});
            let before = std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap();
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            let held = agentspace_hosts::lock(&home(&w)).unwrap();
            let f = host_stack(&w, &aws, None).unwrap_err();
            drop(held);
            let calls = aws.calls();
            assert_eq!(calls.len(), 1, "{calls:?}");
            assert!(
                calls[0].starts_with("cloudformation describe-stacks"),
                "{calls:?}"
            );
            assert_eq!(f.message, hosts_lock_held(&w));
            assert_eq!(
                std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap(),
                before
            );
        }

        /// D162 R3: a `ready` record with no fingerprint recorded, whose fingerprint cannot be
        /// made, is logged `quick skipped` with why: the uncommitted change's own reason, or the
        /// could-not-be-made one, and the run goes on in full.
        #[test]
        fn a_ready_record_with_none_recorded_says_why_its_fingerprint_cannot_be_made() {
            let cases: [(WorldChange, &str); 2] = [
                (
                    |w| w.status_out = Some(b"?? untracked.go\0".to_vec()),
                    "quick skipped reason=The localswim checkout has uncommitted changes.",
                ),
                (
                    |w| {
                        w.ca = Err(crate::step_failed(
                            "agentspace: The CA's key cannot be read.",
                        ))
                    },
                    "quick skipped reason=The fingerprint could not be made: The CA's key cannot be read.",
                ),
            ];
            for (change, line) in cases {
                let mut w = World::new("quick-none-unmade").printable();
                seed(&w, HostState::Ready, |r| {
                    r.fingerprint = None;
                    r.full_run_at = None;
                });
                change(&mut w);
                run(
                    &w,
                    &full_until_start(),
                    &FakeSay::default(),
                    &FakeRemote::default(),
                )
                .unwrap_err();
                assert_eq!(log_lines(&w), full_after(line), "{line}");
                let r = record(&w, PROJECT);
                assert_eq!((r.full_run_at, r.fingerprint), (None, None), "{line}");
            }
        }

        /// D162 R3: a `ready` record with no fingerprint recorded, whose fingerprint is made, gets
        /// no `quick` line, so its log is as a run's before v1.06.
        #[test]
        fn a_ready_record_with_none_recorded_whose_fingerprint_is_made_gets_no_line() {
            let w = World::new("quick-none-made").printable();
            seed(&w, HostState::Ready, |r| {
                r.fingerprint = None;
                r.full_run_at = None;
            });
            assert!(now_print(&w).is_ok());
            run(
                &w,
                &full_until_start(),
                &FakeSay::default(),
                &FakeRemote::default(),
            )
            .unwrap_err();
            assert_eq!(
                log_lines(&w),
                lines(&[
                    "run begun",
                    "deploy done",
                    "start failed reason=no such instance"
                ])
            );
        }

        /// The choice's read takes the lease state lock (D162 Q4): with `leases.lock` held, it
        /// fails with that lock's message after its 30 seconds, and reads nothing without it. This
        /// test takes that long.
        #[test]
        fn the_choices_read_waits_on_the_lease_state_lock() {
            let w = World::new("quick-choice-lease-lock").printable();
            seed(&w, HostState::Ready, |_| {});
            let no_env = |_: &str| -> Option<std::ffi::OsString> { None };
            let dir = home(&w).join(".agentspace");
            let held = agentspace_state::lock(&dir).unwrap();
            let f = crate::provision::read_choice_for(
                &w.ctx,
                &no_env,
                &home(&w),
                &agentspace_hosts::HostKey::linux_arm64(PROJECT),
            )
            .unwrap_err();
            drop(held);
            assert_eq!(
                f.message,
                format!(
                    "agentspace: The lease state lock {} is held by another program; try again.",
                    dir.join("leases.lock").display()
                )
            );
            // Free, the same read succeeds and finds the record.
            let (record, _) = crate::provision::read_choice_for(
                &w.ctx,
                &no_env,
                &home(&w),
                &agentspace_hosts::HostKey::linux_arm64(PROJECT),
            )
            .unwrap();
            assert_eq!(record.map(|r| r.state), Some(HostState::Ready));
        }

        #[test]
        fn the_localswim_part_is_absent_exactly_when_sync_skips_it_and_runs_nothing() {
            let mut w = World::new("quick-localswim-absent").printable();
            w.go = None;
            assert_eq!(w.run(fingerprint::localswim_part), Ok("absent".to_string()));
            assert!(w.programs.borrow().is_empty());
            // `go` is there, the checkout is not, and `git` is never started.
            let w = World::new("quick-localswim-no-checkout").printable();
            std::fs::remove_dir_all(&w.checkout).unwrap();
            assert_eq!(w.run(fingerprint::localswim_part), Ok("absent".to_string()));
            assert!(w.programs.borrow().is_empty());
            // A file where the checkout belongs is no checkout either.
            std::fs::write(&w.checkout, "x").unwrap();
            assert_eq!(w.run(fingerprint::localswim_part), Ok("absent".to_string()));
            // `go` and the checkout there, `git` not: a failed read, and nothing started.
            let mut w = World::new("quick-localswim-no-git").printable();
            w.git = None;
            assert_eq!(
                w.run(fingerprint::localswim_part),
                Err(NoFingerprint::Failed(fingerprint::GIT_MISSING.to_string()))
            );
            assert!(w.programs.borrow().is_empty());
        }

        #[test]
        fn the_localswim_part_is_the_commit_and_go_s_version_read_in_the_checkout() {
            let w = World::new("quick-localswim").printable();
            assert_eq!(
                w.run(fingerprint::localswim_part),
                Ok(format!("{HEAD} {GO_VERSION}"))
            );
            let programs = w.programs.borrow();
            let checkout = w.checkout.clone();
            let ceiling = (
                "GIT_CEILING_DIRECTORIES".to_string(),
                checkout.parent().unwrap().as_os_str().to_os_string(),
            );
            let git_args = |rest: &[&str]| -> Vec<std::ffi::OsString> {
                ["-C".into(), checkout.as_os_str().to_os_string()]
                    .into_iter()
                    .chain(rest.iter().map(|a| a.into()))
                    .collect()
            };
            assert_eq!(programs.len(), 3);
            assert_eq!(programs[0].program, w.git.clone().unwrap());
            assert_eq!(programs[0].args, git_args(&["rev-parse", "HEAD"]));
            assert_eq!(programs[0].env, vec![ceiling.clone()]);
            assert_eq!(programs[0].dir, checkout);
            assert_eq!(programs[1].args, git_args(&["status", "--porcelain", "-z"]));
            assert_eq!(programs[1].env, vec![ceiling]);
            assert_eq!(programs[2].program, w.go.clone().unwrap());
            assert_eq!(programs[2].args, vec![std::ffi::OsString::from("version")]);
            assert!(programs[2].env.is_empty());
            assert_eq!(programs[2].dir, checkout);
        }

        #[test]
        fn a_localswim_read_that_fails_or_is_not_of_its_form_makes_no_fingerprint() {
            let failed = |m: &str| Err(NoFingerprint::Failed(m.to_string()));
            let cases: Vec<(WorldChange, Result<String, NoFingerprint>)> = vec![
                (|w| w.head_out = None, failed(fingerprint::HEAD_FAILED)),
                (
                    |w| w.head_out = Some(format!("{}\n", HEAD.to_uppercase()).into_bytes()),
                    failed(fingerprint::HEAD_NOT_OF_ITS_FORM),
                ),
                (
                    |w| w.head_out = Some(format!("{}\n", &HEAD[..39]).into_bytes()),
                    failed(fingerprint::HEAD_NOT_OF_ITS_FORM),
                ),
                (
                    |w| w.head_out = Some(format!("{HEAD}\n{HEAD}\n").into_bytes()),
                    failed(fingerprint::HEAD_NOT_OF_ITS_FORM),
                ),
                (|w| w.status_out = None, failed(fingerprint::STATUS_FAILED)),
                (
                    |w| w.status_out = Some(b"?? new.go\0".to_vec()),
                    Err(NoFingerprint::Uncommitted),
                ),
                (
                    |w| w.go_version_out = None,
                    failed(fingerprint::GO_VERSION_FAILED),
                ),
                (
                    |w| w.go_version_out = Some(b"version 1.23\n".to_vec()),
                    failed(fingerprint::GO_VERSION_NOT_OF_ITS_FORM),
                ),
                (
                    |w| w.go_version_out = Some(b"go\n".to_vec()),
                    failed(fingerprint::GO_VERSION_NOT_OF_ITS_FORM),
                ),
                (
                    |w| w.go_version_out = Some(b"go version go1\nsecond\n".to_vec()),
                    failed(fingerprint::GO_VERSION_NOT_OF_ITS_FORM),
                ),
                // A line end of either form is taken off.
                (
                    |w| w.go_version_out = Some(format!("{GO_VERSION}\r\n").into_bytes()),
                    Ok(format!("{HEAD} {GO_VERSION}")),
                ),
            ];
            for (change, want) in cases {
                let mut w = World::new("quick-localswim-bad").printable();
                change(&mut w);
                assert_eq!(w.run(fingerprint::localswim_part), want);
            }
        }

        /// The localswim part's reading of `git status --porcelain -z` (D171 G8, D172 K10): through
        /// `localswim_part` and the world's status output, so the whole reading is under test.
        fn status_reading(status: &[u8]) -> Result<String, NoFingerprint> {
            let mut w = World::new("quick-localswim-status").printable();
            w.status_out = Some(status.to_vec());
            w.run(fingerprint::localswim_part)
        }

        #[test]
        fn an_untracked_path_go_never_builds_does_not_count_as_a_change() {
            let cases: [(&str, &[u8]); 11] = [
                ("a folder named with a dot", b"?? .worktrees/\0"),
                (
                    "a file below a folder named with an underscore",
                    b"?? a/_b/c.go\0",
                ),
                ("a file below a folder named testdata", b"?? x/testdata/y\0"),
                ("a file named with an underscore", b"?? _x.go\0"),
                ("a file named with a dot", b"?? a/.hidden\0"),
                ("a name with a space below such a folder", b"?? _x/a b.go\0"),
                (
                    "several of them together",
                    b"?? .worktrees/\0?? a/_b/c.go\0?? x/testdata/y\0?? _x.go\0?? a/.hidden\0",
                ),
                ("a folder named testdata", b"?? testdata/\0"),
                ("a folder named as git's own file", b"?? .gitignore/\0"),
                ("a file named for a .gitignore", b"?? .gitignore.bak\0"),
                ("no entry at all", b""),
            ];
            for (name, status) in cases {
                assert_eq!(
                    status_reading(status),
                    Ok(format!("{HEAD} {GO_VERSION}")),
                    "Case: {name}"
                );
            }
        }

        #[test]
        fn every_other_status_entry_counts_as_a_change() {
            let cases: [(&str, &[u8]); 29] = [
                ("an untracked file", b"?? new.go\0"),
                ("an untracked name with a space", b"?? a b.go\0"),
                ("a modified tracked file", b" M main.go\0"),
                ("a tracked change under a dot folder", b" M .github/x\0"),
                ("an added file named with an underscore", b"A  _x.go\0"),
                ("a staged change under testdata", b"M  x/testdata/y\0"),
                (
                    "a rename out of testdata",
                    b"R  new.go\0x/testdata/old.go\0",
                ),
                ("a rename into testdata", b"R  x/testdata/new.go\0old.go\0"),
                (
                    "a passed-over entry, then one that counts",
                    b"?? .worktrees/\0?? new.go\0",
                ),
                (
                    "one that counts, then a passed-over entry",
                    b"?? new.go\0?? .worktrees/\0",
                ),
                (
                    "passed-over entries, then a tracked change last",
                    b"?? .worktrees/\0?? _x.go\0 M main.go\0",
                ),
                ("a folder named testdata2", b"?? testdata2/x.go\0"),
                ("a folder named my.testdata", b"?? my.testdata/x.go\0"),
                ("a folder named a_b", b"?? a_b/c.go\0"),
                ("a folder named a.b", b"?? a.b/c.go\0"),
                ("a folder named Testdata", b"?? Testdata/x.go\0"),
                ("a wholly untracked folder", b"?? z/\0"),
                ("output with no NUL at its end", b"?? .worktrees/"),
                ("a line end where a NUL belongs", b"?? .worktrees/\n"),
                ("a lone NUL", b"\0"),
                ("a path that is not UTF-8", b"?? \xff.go\0"),
                ("an embedded file", b"?? web/generated/app.js\0"),
                ("an untracked go.work", b"?? go.work\0"),
                ("an unmerged file named with an underscore", b"UU _x.go\0"),
                ("an untracked .gitignore", b"?? .gitignore\0"),
                (
                    "an untracked .gitignore in a folder",
                    b"?? cmd/.gitignore\0",
                ),
                (
                    "an untracked .gitignore below a folder named testdata",
                    b"?? testdata/.gitignore\0",
                ),
                ("an untracked .gitattributes", b"?? .gitattributes\0"),
                ("an untracked .gitmodules", b"?? .gitmodules\0"),
            ];
            for (name, status) in cases {
                assert_eq!(
                    status_reading(status),
                    Err(NoFingerprint::Uncommitted),
                    "Case: {name}"
                );
            }
        }

        #[test]
        fn the_fingerprint_gives_the_first_failure_in_its_parts_order() {
            let mut w = World::new("quick-compute").printable();
            let print = now_print(&w).unwrap();
            assert_eq!(print.ca, GOOD_CA);
            assert_eq!(print.operator, OPERATOR_HASH);
            assert_eq!(print.claude_md, "absent");
            assert_eq!(print.localswim, format!("{HEAD} {GO_VERSION}"));
            assert_eq!(print.bad_part(), None);
            // CLAUDE.md, once there, is hashed.
            let w2 = World::new("quick-compute-claude")
                .printable()
                .with_claude_md();
            assert_eq!(
                now_print(&w2).unwrap().claude_md,
                fingerprint::sha256_hex(b"# Notes\n")
            );
            // An uncommitted change and a CA that fails: the failure is the reason.
            w.status_out = Some(b" M x\0".to_vec());
            assert_eq!(now_print(&w), Err(NoFingerprint::Uncommitted));
            w.ca = Err(crate::step_failed("agentspace: The CA cannot be read."));
            assert_eq!(
                now_print(&w),
                Err(NoFingerprint::Failed(
                    "agentspace: The CA cannot be read.".to_string()
                ))
            );
            // A CA fingerprint not of its form, and an operator hash not of its form.
            let mut w = World::new("quick-compute-forms").printable();
            w.ca = Ok("SHA256:fakefingerprint".to_string());
            assert_eq!(
                now_print(&w),
                Err(NoFingerprint::Failed(
                    fingerprint::CA_NOT_OF_ITS_FORM.to_string()
                ))
            );
            let mut w = World::new("quick-compute-operator").printable();
            w.operator = Ok("ABAB".to_string());
            assert_eq!(
                now_print(&w),
                Err(NoFingerprint::Failed(
                    fingerprint::OPERATOR_NOT_OF_ITS_FORM.to_string()
                ))
            );
        }
    }

    /// A changed size (D244 B4; E1.19-T01-S03, #0648): a run on a `ready` host whose size alone differs
    /// deploys the new type and makes the quick start, and the record holds a full run's members only
    /// outside its deploy.
    mod resize {
        use super::quick_start::{seed, time};
        use super::*;
        use agentspace_hosts::{Fingerprint, Host, HostKey, SetupCause};
        use std::panic::{AssertUnwindSafe, catch_unwind};

        const WINDOWS: &str = "windows/amd64";
        const OTHER_ID: &str = "i-0fedcba0987654321";
        const FAILED_START: &str = "no such instance";
        const NOT_AS_EXPECTED: &str =
            "quick failed reason=The deploy left another instance or another type.";
        const START_FULL: &str = "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity.";

        type Hook<'a> = Box<dyn Fn(&Call) -> Option<Result<Value, AwsError>> + 'a>;

        /// AWS with one stopped host in us-east-2b, whose stack is `UPDATE_COMPLETE` and takes the type a
        /// deploy passes. It records each call as [`FakeAws`] does.
        struct Cloud<'a> {
            inner: FakeAws,
            /// The instance and the type the stack reports.
            stack: RefCell<(String, String)>,
            /// What a deploy leaves instead of the same instance at the type it is passed.
            leaves: Option<(&'static str, &'static str)>,
            /// The parameters each deploy passed, or `none`.
            deploys: RefCell<Vec<String>>,
            started: Cell<bool>,
            /// What the check of a GPU's driver answers, how many commands of the GPU's were sent, and
            /// whether the last command was one.
            gpu: &'static str,
            gpu_sent: Cell<usize>,
            last_is_gpu: Cell<bool>,
            /// Called with each call before it is answered; `Some` is the call's answer.
            on: Hook<'a>,
        }

        impl<'a> Cloud<'a> {
            fn new(instance_type: &str, on: Hook<'a>) -> Cloud<'a> {
                Cloud {
                    inner: FakeAws::default(),
                    stack: RefCell::new((ID.to_string(), instance_type.to_string())),
                    leaves: None,
                    deploys: RefCell::default(),
                    started: Cell::new(false),
                    gpu: "agentspace-result 0 It works.",
                    gpu_sent: Cell::new(0),
                    last_is_gpu: Cell::new(false),
                    on,
                }
            }

            /// Each call's `<service> <operation>`, in order.
            fn names(&self) -> Vec<String> {
                let calls = self.inner.calls.borrow();
                let name = |c: &String| c.split(' ').take(2).collect::<Vec<_>>().join(" ");
                calls.iter().map(name).collect()
            }

            fn deployed(&self, args: &[&str]) {
                let at = args.iter().position(|a| *a == "--parameter-overrides");
                let passed = at.map(|at| args[at + 1..].join(" "));
                let mut stack = self.stack.borrow_mut();
                if let Some((id, instance_type)) = self.leaves {
                    *stack = (id.to_string(), instance_type.to_string());
                } else if let Some(t) = passed.as_deref() {
                    stack.1 = t.strip_prefix("InstanceType=").unwrap().to_string();
                }
                let passed = passed.unwrap_or_else(|| "none".to_string());
                self.deploys.borrow_mut().push(passed);
            }
        }

        impl Aws for Cloud<'_> {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                let own = (self.on)(call);
                let answer = self.inner.call(call);
                if let Some(own) = own {
                    return own;
                }
                match (call.service, call.operation) {
                    ("cloudformation", "deploy") => {
                        self.deployed(call.args);
                        Ok(Value::Null)
                    }
                    ("cloudformation", "describe-stacks") => {
                        let (id, instance_type) = self.stack.borrow().clone();
                        Ok(json!({"Stacks": [{
                            "StackStatus": "UPDATE_COMPLETE",
                            "Outputs": [{"OutputKey": "InstanceId", "OutputValue": id}],
                            "Parameters": [
                                {"ParameterKey": "InstanceType", "ParameterValue": instance_type}
                            ]
                        }]}))
                    }
                    ("ec2", "start-instances") => {
                        self.started.set(true);
                        Ok(Value::Null)
                    }
                    ("ec2", "wait") => Ok(Value::Null),
                    ("ec2", "describe-instances") => Ok(json!({"Reservations": [{"Instances": [{
                        "InstanceId": self.stack.borrow().0, "InstanceType": self.stack.borrow().1,
                        "State": {"Name": if self.started.get() { "running" } else { "stopped" }},
                        "LaunchTime": time(0),
                        "Placement": {"AvailabilityZone": "us-east-2b"}
                    }]}]})),
                    ("ec2", "describe-instance-type-offerings") => {
                        let offers: Vec<Value> = ["g6.4xlarge", "g6.8xlarge", "g6e.4xlarge"]
                            .iter()
                            .map(|t| json!({"InstanceType": t, "Location": "us-east-2b"}))
                            .collect();
                        Ok(json!({ "InstanceTypeOfferings": offers }))
                    }
                    ("ssm", "send-command") => {
                        let is_gpu = call.args.contains(&crate::gpu::GPU_COMMENT);
                        self.last_is_gpu.set(is_gpu);
                        self.gpu_sent.set(self.gpu_sent.get() + usize::from(is_gpu));
                        answer
                    }
                    ("ssm", "get-command-invocation") if self.last_is_gpu.get() => Ok(json!({
                        "Status": "Success",
                        "StandardOutputContent": format!("{}\r\n", self.gpu)
                    })),
                    _ => answer,
                }
            }
        }

        fn arm() -> HostKey {
            HostKey::linux_arm64(PROJECT)
        }

        /// The world of a `ready` `linux/arm64` host at `instance_type`, whose full run an hour ago sent it
        /// what one would send now, with one pending lease of `size`.
        fn host(name: &str, instance_type: &str, size: &str) -> World {
            let w = World::new(name).printable();
            seed(&w, HostState::Ready, |r| {
                r.instance_type = Some(instance_type.to_string())
            });
            write_leases(&w, vec![pending(&arm(), size, None)]);
            w
        }

        /// [`host`] for a `windows/amd64` host, its lease asking for the GPU `gpu`.
        fn windows_host(name: &str, instance_type: &str, size: &str, gpu: Option<&str>) -> World {
            let w = World::new(name).printable();
            let key = seed_on(&w, WINDOWS);
            let platform = agentspace_platforms::for_platform(WINDOWS).unwrap();
            let print = w
                .run(|seams| {
                    crate::fingerprint::compute(&w.ctx, &CaEnv::default(), platform, seams)
                })
                .unwrap();
            crate::deploy::change_record(&home(&w), &key, |r| {
                r.state = HostState::Ready;
                r.instance_id = Some(ID.to_string());
                r.instance_type = Some(instance_type.to_string());
                r.full_run_at = Some(time(-3600));
                r.fingerprint = Some(print);
                true
            })
            .unwrap();
            write_leases(&w, vec![pending(&key, size, gpu)]);
            w
        }

        fn pending(key: &HostKey, size: &str, gpu: Option<&str>) -> agentspace_state::Record {
            let mut lease = super::setup_note::pending(size);
            lease.platform = key.platform.clone();
            lease.gpu = gpu.map(str::to_string);
            lease
        }

        /// A `ready` lease that holds the host.
        fn holding() -> agentspace_state::Record {
            let mut lease = pending(&arm(), "m", None);
            lease.id = "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9002".to_string();
            lease.state = "ready".to_string();
            lease.expires_at = Some("2099-01-01T00:00:00Z".to_string());
            lease.ssh = Some(agentspace_state::Ssh {
                host_alias: "agentspace-example-8d41b6a2".to_string(),
                user: "ubuntu".to_string(),
            });
            lease
        }

        fn write_leases(w: &World, leases: Vec<agentspace_state::Record>) {
            let file = agentspace_state::StateFile { leases };
            let bytes = agentspace_state::serialize(&file).unwrap();
            std::fs::write(home(w).join(".agentspace").join("leases.json"), bytes).unwrap();
        }

        fn host_of(w: &World, key: &HostKey) -> Host {
            let hosts = agentspace_hosts::read(&home(w)).unwrap();
            agentspace_hosts::host_for_keyed(&hosts, key)
                .unwrap()
                .clone()
        }

        fn members(host: &Host) -> (Option<String>, Option<Fingerprint>) {
            (host.full_run_at.clone(), host.fingerprint.clone())
        }

        fn run_with(
            w: &World,
            key: &HostKey,
            aws: &dyn Aws,
            env: crate::provision::Env<'_>,
        ) -> Result<(), Failure> {
            let remote = FakeRemote::default();
            let ended = w.run(|seams| {
                crate::provision::run_keyed(
                    &w.ctx,
                    &CaEnv::default(),
                    key,
                    &FakeSay::default(),
                    aws,
                    &remote,
                    seams,
                    env,
                )
            });
            // No run here gets as far as a `sync`.
            assert!(remote.lines().is_empty(), "{:?}", remote.lines());
            assert!(w.pushed.borrow().is_empty());
            ended
        }

        fn run(w: &World, key: &HostKey, aws: &dyn Aws) -> Result<(), Failure> {
            run_with(w, key, aws, &|_| None)
        }

        /// A hook that takes the leases away as the host is looked at, which is after step 4.3, so that
        /// what placing them would say, which the system decides, is not in the log.
        fn no_lease_at_the_end(w: &World) -> Hook<'_> {
            Box::new(move |call| {
                if call.operation == "describe-instances" {
                    write_leases(w, Vec::new());
                }
                None
            })
        }

        fn fail(text: &str) -> Option<Result<Value, AwsError>> {
            Some(Err(AwsError::Failed(text.to_string())))
        }

        /// A hook whose every look at the host fails.
        fn no_instance<'a>() -> Hook<'a> {
            Box::new(|call| match call.operation {
                "describe-instances" => fail(FAILED_START),
                _ => None,
            })
        }

        fn running_machine(ty: &str) -> Option<Result<Value, AwsError>> {
            Some(Ok(
                json!({"Reservations":[{"Instances":[{"InstanceId":ID, "InstanceType":ty, "State":{"Name":"running"}, "LaunchTime":"2020-01-01T00:00:00+00:00"}]}]}),
            ))
        }

        #[test]
        fn a_second_ec2_read_cannot_shrink_the_machine_unnoticed() {
            let w = host("stale-second", "c9g.xlarge", "m");
            let seen = Cell::new(0);
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| {
                    if call.operation == "describe-instances" {
                        seen.set(seen.get() + 1);
                        if seen.get() == 1 {
                            return running_machine("c9g.xlarge");
                        }
                        write_leases(&w, vec![]);
                        return running_machine("c9g.large");
                    }
                    None
                }),
            );
            let outcome = run(&w, &arm(), &aws);
            assert!(seen.get() >= 2);
            assert!(
                !(outcome.is_ok()
                    && host_of(&w, &arm()).instance_type.as_deref() == Some("c9g.xlarge")),
                "Reported success at the old larger type after a newer EC2 answer showed half the capacity"
            );
        }

        #[test]
        fn an_old_launch_time_cannot_cover_a_stop_during_the_read() {
            let w = host("second-stop", "c9g.xlarge", "m");
            let reads = Cell::new(0);
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| {
                    if call.operation != "describe-instances" {
                        return None;
                    }
                    reads.set(reads.get() + 1);
                    match reads.get() {
                        1 => running_machine("c9g.xlarge"),
                        2 => Some(Ok(json!({"Reservations":[{"Instances":[{
                            "InstanceId": ID, "InstanceType":"c9g.xlarge",
                            "State":{"Name":"stopping"}, "LaunchTime":time(-3600)
                        }]}]}))),
                        _ => fail(FAILED_START),
                    }
                }),
            );
            assert!(run(&w, &arm(), &aws).is_err());
            assert!(reads.get() >= 2);
            assert!(
                log_lines_of(&w, &arm())
                    .iter()
                    .any(|s| s.contains("machine changed during the start"))
            );
        }

        #[test]
        fn a_machine_also_recorded_for_another_host_is_never_repaired() {
            let w = host("duplicate", "c9g.xlarge", "m");
            crate::deploy::change_record(&home(&w), &HostKey::linux_arm64("swimcoach"), |h| {
                h.instance_id = Some(ID.to_string());
                h.state = HostState::Ready;
                true
            })
            .unwrap();
            let mut other = holding();
            other.project = "swimcoach".into();
            write_leases(&w, vec![pending(&arm(), "m", None), other]);
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "describe-instances" => running_machine("c9g.large"),
                    "stop-instances" => fail("Refused simulated stop"),
                    _ => None,
                }),
            );
            let _outcome = run(&w, &arm(), &aws);
            let calls = aws.names();
            assert!(calls.contains(&"ec2 describe-instances".to_string()));
            assert!(
                !calls.contains(&"ec2 stop-instances".to_string()),
                "A machine also recorded for another held host was asked to stop"
            );
        }

        #[test]
        fn unreadable_lease_file_prevents_a_repair() {
            let w = host("malformed", "c9g.xlarge", "m");
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| {
                    if call.operation == "describe-instances" {
                        std::fs::write(home(&w).join(".agentspace").join("leases.json"), "{")
                            .unwrap();
                        return running_machine("c9g.large");
                    }
                    None
                }),
            );
            assert!(run(&w, &arm(), &aws).is_err());
            let calls = aws.names();
            assert!(calls.contains(&"ec2 describe-instances".to_string()));
            assert!(!calls.contains(&"ec2 stop-instances".to_string()));
        }

        #[test]
        fn disappeared_lease_file_prevents_a_repair() {
            let w = host("vanished", "c9g.xlarge", "m");
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "describe-instances" => {
                        let dir = home(&w).join(".agentspace");
                        if !dir.join("leases.old").exists() {
                            std::fs::rename(dir.join("leases.json"), dir.join("leases.old"))
                                .unwrap();
                        }
                        running_machine("c9g.large")
                    }
                    "stop-instances" => fail("Refused simulated stop"),
                    _ => None,
                }),
            );
            let _outcome = run(&w, &arm(), &aws);
            let calls = aws.names();
            assert!(calls.contains(&"ec2 describe-instances".to_string()));
            assert!(
                !calls.contains(&"ec2 stop-instances".to_string()),
                "A lease file that disappeared between choice and authorization allowed a stop"
            );
        }

        fn repair_stopped(quick: bool) {
            let w = host("real-size", "c9g.xlarge", "m");
            if !quick {
                crate::deploy::change_record(&home(&w), &arm(), |r| {
                    r.fingerprint = None;
                    true
                })
                .unwrap();
            }
            let changed = Cell::new(false);
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "describe-instances" => Some(Ok(json!({"Reservations":[{"Instances":[{
                        "InstanceId":ID,"InstanceType":if changed.get() {"c9g.xlarge"}else{"c9g.large"},"State":{"Name":"stopped"}
                    }]}]}))),
                    "modify-instance-attribute" => {
                        assert!(
                            call.args
                                .ends_with(&["--instance-type", "Value=c9g.xlarge"])
                        );
                        assert!(!changed.replace(true));
                        Some(Ok(Value::Null))
                    }
                    "start-instances" => {
                        assert!(changed.get(), "Tried to start the smaller machine");
                        fail("Stop at start")
                    }
                    _ => None,
                }),
            );
            assert!(run(&w, &arm(), &aws).is_err());
            assert!(changed.get());
            assert!(aws.names().iter().any(|name| name == "ec2 start-instances"));
            assert_eq!(
                host_of(&w, &arm()).instance_type.as_deref(),
                Some("c9g.xlarge")
            );
        }

        #[test]
        fn quick_repairs_a_smaller_machine_before_start() {
            repair_stopped(true);
        }

        #[test]
        fn full_repairs_a_smaller_machine_before_start() {
            repair_stopped(false);
        }

        fn quick_lines() -> [&'static str; 5] {
            [
                "quick begun",
                "start done",
                "record done",
                "place done placed=0",
                "run done",
            ]
        }

        /// Larger, smaller and of another class: the new type's one deploy, then the quick start's own calls
        /// and lines, and no ssh. The full run's time and fingerprint are the very strings from before, and
        /// the next run at that size is a plain quick start.
        #[test]
        fn a_size_that_differs_is_one_deploy_and_a_quick_start() {
            for (have, size, want) in [
                ("c9g.xlarge", "l", "c9g.2xlarge"),
                ("c9g.xlarge", "s", "c9g.large"),
                ("m9g.xlarge", "m", "c9g.xlarge"),
            ] {
                let w = host("resize", have, size);
                let before = host_of(&w, &arm());
                let aws = Cloud::new(have, no_lease_at_the_end(&w));
                run(&w, &arm(), &aws).unwrap();
                let mut want_lines = vec![
                    "run begun".to_string(),
                    format!("quick resize type={want}"),
                    format!("deploy done type={want}"),
                ];
                want_lines.extend(quick_lines().map(str::to_string));
                assert_eq!(log_lines(&w), want_lines);
                assert_eq!(*aws.deploys.borrow(), [format!("InstanceType={want}")]);
                let after = host_of(&w, &arm());
                assert_eq!(members(&after), members(&before), "{want}");
                assert!(before.full_run_at.is_some() && before.fingerprint.is_some());
                assert_eq!(after.instance_type.as_deref(), Some(want));
                assert_eq!(after.instance_id.as_deref(), Some(ID));
                assert_eq!(after.state, HostState::Ready);
                assert!(after.last_success_at.is_some());

                // The next run, which the same lease still asks for, only starts the host.
                write_leases(&w, vec![pending(&arm(), size, None)]);
                std::fs::remove_file(agentspace_hosts::host_log_path(&home(&w), PROJECT)).unwrap();
                let next = Cloud::new(want, no_lease_at_the_end(&w));
                run(&w, &arm(), &next).unwrap();
                let mut want_lines = vec!["run begun"];
                want_lines.extend(quick_lines());
                assert_eq!(log_lines(&w), want_lines, "{want}");
                assert_eq!(members(&host_of(&w, &arm())), members(&before));

                // The resize's calls are step 4's, the look's one read before its deploy among them (D252 A6),
                // and then that quick start's own.
                let calls = aws.names();
                assert_eq!(
                    calls[..5],
                    [
                        "cloudformation describe-stacks",
                        "ec2 describe-instances",
                        "cloudformation deploy",
                        "cloudformation describe-stacks",
                        "ec2 create-tags",
                    ]
                );
                assert_eq!(calls[5..], next.names());
                assert!(calls.contains(&"ec2 start-instances".to_string()));
            }
        }

        /// What the record holds at each call to AWS: neither member until the deploy is read back and the
        /// host named, no type while it is deployed, and both members from the quick start on.
        #[test]
        fn neither_member_is_there_while_the_size_is_changed() {
            let w = host("resize-members", "c9g.xlarge", "l");
            let before = members(&host_of(&w, &arm()));
            let seen = RefCell::new(Vec::new());
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| {
                    let host = host_of(&w, &arm());
                    let both = members(&host);
                    assert!(both == before || both == (None, None));
                    seen.borrow_mut().push((
                        call.operation.to_string(),
                        both == before,
                        host.instance_type,
                    ));
                    None
                }),
            );
            run(&w, &arm(), &aws).unwrap();
            let seen = seen.borrow();
            let large = Some("c9g.2xlarge".to_string());
            assert_eq!(
                seen[..6],
                [
                    ("describe-stacks".to_string(), false, None),
                    ("describe-instances".to_string(), false, None),
                    ("deploy".to_string(), false, None),
                    ("describe-stacks".to_string(), false, None),
                    ("create-tags".to_string(), false, None),
                    ("describe-instances".to_string(), true, None),
                ]
            );
            assert!(seen.len() > 6);
            for (operation, both, instance_type) in &seen[6..] {
                assert!(both, "{operation}");
                assert_eq!(*instance_type, large, "{operation}");
            }
        }

        /// A run killed at any call before the members are back leaves neither, so the next run is a full
        /// one. The kill is a panic in the AWS stand-in, which drops the run's locks as its end would.
        #[test]
        fn a_run_killed_before_the_members_are_back_leaves_neither() {
            for killed_at in ["deploy", "create-tags"] {
                let w = host("resize-killed", "c9g.xlarge", "l");
                let aws = Cloud::new(
                    "c9g.xlarge",
                    Box::new(|call| {
                        assert_ne!(call.operation, killed_at, "The run is killed here");
                        None
                    }),
                );
                assert!(catch_unwind(AssertUnwindSafe(|| run(&w, &arm(), &aws))).is_err());
                assert_eq!(members(&host_of(&w, &arm())), (None, None), "{killed_at}");
                std::fs::remove_file(agentspace_hosts::host_log_path(&home(&w), PROJECT)).unwrap();
                let next = Cloud::new("c9g.2xlarge", no_instance());
                run(&w, &arm(), &next).unwrap_err();
                assert_eq!(
                    log_lines(&w),
                    [
                        "run begun",
                        "deploy done type=c9g.2xlarge",
                        "start failed reason=no such instance",
                    ],
                    "{killed_at}"
                );
            }
        }

        #[test]
        fn a_deploy_that_fails_ends_the_run_with_neither_member() {
            let w = host("resize-deploy-failed", "c9g.xlarge", "l");
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "deploy" => fail("failed"),
                    _ => None,
                }),
            );
            let f = run(&w, &arm(), &aws).unwrap_err();
            assert_eq!(f.message, DEPLOY_FAILED);
            assert_eq!(
                log_lines(&w),
                [
                    "run begun",
                    "quick resize type=c9g.2xlarge",
                    "deploy failed type=c9g.2xlarge reason=Stack deploy failed; see the stack events in the console.",
                ]
            );
            let host = host_of(&w, &arm());
            assert_eq!(members(&host), (None, None));
            assert_eq!((host.instance_type, host.state), (None, HostState::Ready));
        }

        /// A deploy that left another instance, or another type, and a host whose instance was not known at
        /// the choice: the run goes on in full from step 5, with neither member.
        #[test]
        fn what_the_deploy_left_is_trusted_only_as_the_same_instance_at_the_type() {
            for (leaves, recorded) in [
                (Some((OTHER_ID, "c9g.2xlarge")), Some(ID)),
                (Some((ID, "c9g.xlarge")), Some(ID)),
                (Some((ID, "c9g.4xlarge")), Some(ID)),
                (None, None),
            ] {
                let w = host("resize-other", "c9g.xlarge", "l");
                crate::deploy::change_record(&home(&w), &arm(), |r| {
                    r.instance_id = recorded.map(str::to_string);
                    true
                })
                .unwrap();
                let mut aws = Cloud::new("c9g.xlarge", no_instance());
                aws.leaves = leaves;
                run(&w, &arm(), &aws).unwrap_err();
                assert_eq!(
                    log_lines(&w),
                    [
                        "run begun",
                        "quick resize type=c9g.2xlarge",
                        "deploy done type=c9g.2xlarge",
                        NOT_AS_EXPECTED,
                        "start failed reason=no such instance",
                    ],
                    "{leaves:?}"
                );
                assert_eq!(aws.deploys.borrow().len(), 1);
                assert_eq!(members(&host_of(&w, &arm())), (None, None), "{leaves:?}");
            }
        }

        /// A record that somebody else changed after the deploy is left as it is: one that holds a member
        /// again, either one alone or both, one that is not `ready` any more, and one with no instance, as
        /// the choice's record has none either.
        #[test]
        fn a_record_somebody_else_changed_is_left_as_it_is() {
            const AT: &str = "2026-12-01T00:00:00Z";
            fn print() -> Fingerprint {
                Fingerprint {
                    system: "a".repeat(64),
                    ca: GOOD_CA.to_string(),
                    claude_md: "absent".to_string(),
                    localswim: "absent".to_string(),
                    operator: "b".repeat(64),
                }
            }
            type Change = fn(&mut Host);
            let changes: [(Change, Option<&str>); 5] = [
                (|r| r.full_run_at = Some(AT.to_string()), Some(ID)),
                (|r| r.fingerprint = Some(print()), Some(ID)),
                (
                    |r| {
                        r.full_run_at = Some(AT.to_string());
                        r.fingerprint = Some(print());
                    },
                    Some(ID),
                ),
                (|r| r.state = HostState::Failed, Some(ID)),
                (|r| r.instance_id = None, None),
            ];
            for (change, recorded) in changes {
                let w = host("resize-changed", "c9g.xlarge", "l");
                crate::deploy::change_record(&home(&w), &arm(), |r| {
                    r.instance_id = recorded.map(str::to_string);
                    true
                })
                .unwrap();
                let left = RefCell::new(None);
                let aws = Cloud::new(
                    "c9g.xlarge",
                    Box::new(|call| match call.operation {
                        "create-tags" => {
                            crate::deploy::change_record(&home(&w), &arm(), |r| {
                                change(r);
                                true
                            })
                            .unwrap();
                            *left.borrow_mut() = Some(host_of(&w, &arm()));
                            None
                        }
                        "describe-instances" => fail(FAILED_START),
                        _ => None,
                    }),
                );
                run(&w, &arm(), &aws).unwrap_err();
                assert_eq!(log_lines(&w)[3], NOT_AS_EXPECTED);
                assert_eq!(Some(host_of(&w, &arm())), left.take());
            }
        }

        /// Members that cannot be written: the write's own failure, and the run goes on from step 5.
        #[test]
        fn members_that_cannot_be_written_make_the_rest_a_full_run() {
            let w = host("resize-unwritten", "c9g.xlarge", "l");
            let lock = agentspace_hosts::hosts_lock_path(&home(&w));
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "create-tags" => {
                        // A folder in the lock's place cannot be opened as one.
                        let _ = std::fs::remove_file(&lock);
                        std::fs::create_dir_all(&lock).unwrap();
                        None
                    }
                    "describe-instances" => fail(FAILED_START),
                    _ => None,
                }),
            );
            run(&w, &arm(), &aws).unwrap_err();
            assert_eq!(
                log_lines(&w)[3..],
                [
                    format!(
                        "quick failed reason=Cannot write {}: the lock file could not be opened.",
                        lock.display()
                    ),
                    "start failed reason=no such instance".to_string(),
                ]
            );
            assert_eq!(aws.deploys.borrow().len(), 1);
            assert_eq!(members(&host_of(&w, &arm())), (None, None));
        }

        /// A start that fails after the resize: a full run from step 4, which reads the leases again,
        /// removes both members before its deploy, and tries no second resize.
        #[test]
        fn a_start_that_fails_goes_on_in_full_from_step_4() {
            let w = host("resize-start-failed", "c9g.xlarge", "l");
            let before = members(&host_of(&w, &arm()));
            let at_deploy = RefCell::new(Vec::new());
            let after_the_stack = Cell::new(false);
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "deploy" => {
                        assert!(at_deploy.borrow().len() < 2, "A second resize was made");
                        at_deploy.borrow_mut().push(host_of(&w, &arm()));
                        None
                    }
                    "describe-stacks" => {
                        after_the_stack.set(true);
                        None
                    }
                    "create-tags" => {
                        after_the_stack.set(false);
                        None
                    }
                    "describe-instances" => {
                        // The look's read before a deploy (D252 A6) comes right after the existence check.
                        if at_deploy.borrow().len() == 1 && !after_the_stack.get() {
                            // The quick start's: both are back. The next deploy is of another size.
                            assert_eq!(members(&host_of(&w, &arm())), before);
                            write_leases(&w, vec![pending(&arm(), "xl", None)]);
                        }
                        fail(FAILED_START)
                    }
                    _ => None,
                }),
            );
            let f = run(&w, &arm(), &aws).unwrap_err();
            assert_eq!(f.message, format!("agentspace: {FAILED_START}"));
            assert_eq!(
                log_lines(&w),
                [
                    "run begun",
                    "quick resize type=c9g.2xlarge",
                    "deploy done type=c9g.2xlarge",
                    "quick begun",
                    "quick failed reason=no such instance",
                    "deploy done type=c9g.4xlarge",
                    "start failed reason=no such instance",
                ]
            );
            let at_deploy = at_deploy.borrow();
            assert_eq!(at_deploy.len(), 2);
            for host in at_deploy.iter() {
                assert_eq!(members(host), (None, None));
                assert_eq!(host.instance_type, None);
            }
            assert_eq!(members(&host_of(&w, &arm())), (None, None));
        }

        /// A start AWS has no host free for ends the run with both members kept, so the next run is a quick
        /// start at the new size.
        #[test]
        fn a_start_with_no_host_free_ends_the_run_and_keeps_both_members() {
            let w = host("resize-full", "c9g.xlarge", "l");
            let before = members(&host_of(&w, &arm()));
            let aws = Cloud::new(
                "c9g.xlarge",
                Box::new(|call| match call.operation {
                    "start-instances" => fail(START_FULL),
                    _ => None,
                }),
            );
            let f = run(&w, &arm(), &aws).unwrap_err();
            assert_eq!(f.message, format!("agentspace: {START_FULL}"));
            assert_eq!(
                log_lines(&w)[3..],
                [
                    "quick begun".to_string(),
                    "start full type=c9g.2xlarge zone=us-east-2b".to_string(),
                    format!("quick failed reason={START_FULL}"),
                ]
            );
            assert_eq!(aws.deploys.borrow().len(), 1);
            assert_eq!(members(&host_of(&w, &arm())), before);
            let note = agentspace_hosts::read_run_note(&home(&w), &arm()).unwrap();
            assert_eq!(
                note.cause,
                SetupCause::NoCapacity {
                    instance_type: "c9g.2xlarge".to_string(),
                    zones: vec!["us-east-2b".to_string()],
                }
            );

            std::fs::remove_file(agentspace_hosts::host_log_path(&home(&w), PROJECT)).unwrap();
            let next = Cloud::new("c9g.2xlarge", no_lease_at_the_end(&w));
            run(&w, &arm(), &next).unwrap();
            assert_eq!(log_lines(&w)[1..], quick_lines());
            assert!(next.deploys.borrow().is_empty());
        }

        /// Runs a resize of `key`'s host at `have` whose leases become `late` after the choice and before step
        /// 4.3 reads them: that step's look for the state folder is the first after the choice's log line.
        fn run_with_late_leases(
            w: &World,
            key: &HostKey,
            aws: &dyn Aws,
            late: Vec<agentspace_state::Record>,
        ) -> Result<(), Failure> {
            let late = RefCell::new(Some(late));
            let log = agentspace_hosts::host_log_path_keyed(&home(w), key);
            let ended = run_with(w, key, aws, &|name| {
                let is_chosen = || {
                    std::fs::read_to_string(&log).is_ok_and(|text| text.contains(" quick resize "))
                };
                if name == "AGENTSPACE_STATE_DIR"
                    && is_chosen()
                    && let Some(late) = late.borrow_mut().take()
                {
                    write_leases(w, late);
                }
                None
            });
            assert!(late.borrow().is_none(), "The leases never came");
            ended
        }

        /// The leases are read again at step 4.3, and what it decides counts: none, for a lease that holds
        /// the host by then, whose type is then the one it had, and another size than the choice's.
        #[test]
        fn a_lease_that_comes_after_the_choice_decides_the_type() {
            let larger = pending(&arm(), "xl", None);
            for (late, passed, field, left) in [
                (holding(), "none", "", "c9g.xlarge"),
                (
                    larger,
                    "InstanceType=c9g.4xlarge",
                    " type=c9g.4xlarge",
                    "c9g.4xlarge",
                ),
            ] {
                let w = host("resize-late", "c9g.xlarge", "l");
                let before = members(&host_of(&w, &arm()));
                let aws = Cloud::new("c9g.xlarge", no_lease_at_the_end(&w));
                run_with_late_leases(&w, &arm(), &aws, vec![late]).unwrap();
                let mut want = vec![
                    "run begun".to_string(),
                    "quick resize type=c9g.2xlarge".to_string(),
                    format!("deploy done{field}"),
                ];
                want.extend(quick_lines().map(str::to_string));
                assert_eq!(log_lines(&w), want);
                assert_eq!(*aws.deploys.borrow(), [passed]);
                let after = host_of(&w, &arm());
                assert_eq!(members(&after), before);
                assert_eq!(after.instance_type.as_deref(), Some(left));
            }
        }

        /// A lease that holds the host by step 4.3 makes the run pass no type. The type its stack then has
        /// MUST be the one recorded at the choice, or nothing says what the last full run set up.
        #[test]
        fn a_lease_that_comes_after_the_choice_trusts_only_the_type_recorded() {
            let w = host("resize-late-drift", "c9g.xlarge", "l");
            let aws = Cloud::new("c9g.4xlarge", no_instance());
            run_with_late_leases(&w, &arm(), &aws, vec![holding()]).unwrap_err();
            assert_eq!(
                log_lines(&w),
                [
                    "run begun",
                    "quick resize type=c9g.2xlarge",
                    "deploy done",
                    NOT_AS_EXPECTED,
                    "start failed reason=no such instance",
                ]
            );
            assert_eq!(*aws.deploys.borrow(), ["none"]);
            let after = host_of(&w, &arm());
            assert_eq!(members(&after), (None, None));
            assert_eq!(after.instance_type.as_deref(), None);
        }

        #[test]
        fn a_resize_losing_its_target_still_checks_the_gpu_of_the_previous_setup() {
            let w = windows_host("resize-no-target", "m8a.4xlarge", "2xl", None);
            let key = HostKey::new(PROJECT, WINDOWS);
            let deployed = Cell::new(false);
            let aws = Cloud::new(
                "m8a.4xlarge",
                Box::new(|call| match call.operation {
                    "deploy" => {
                        deployed.set(true);
                        None
                    }
                    "describe-instances" if deployed.get() => running_machine("g6.4xlarge"),
                    _ => None,
                }),
            );
            let mut late = holding();
            late.platform = WINDOWS.to_string();
            late.profile = "agent-windows".to_string();
            late.ssh.as_mut().unwrap().user = "agent".to_string();
            late.size = "xl".to_string();
            let _outcome = run_with_late_leases(&w, &key, &aws, vec![late]);
            assert!(
                log_lines_of(&w, &key)
                    .iter()
                    .any(|s| s.contains("GPU changed"))
            );
            assert!(
                !aws.names()
                    .iter()
                    .any(|name| name == "ec2 modify-instance-attribute")
            );
        }

        /// A lease for a GPU that comes after the choice of a size with none: the type is the one asked for,
        /// and still nothing has set its GPU up.
        #[test]
        fn a_gpu_that_comes_after_the_choice_makes_the_rest_a_full_run() {
            let w = windows_host("resize-late-gpu", "m8a.4xlarge", "2xl", None);
            let key = HostKey::new(PROJECT, WINDOWS);
            let aws = Cloud::new(
                "m8a.4xlarge",
                Box::new(|call| match call.operation {
                    // Not the zone's read, which a deploy at a GPU type makes first.
                    "describe-instances" if call.args.first() != Some(&"--filters") => {
                        fail(FAILED_START)
                    }
                    _ => None,
                }),
            );
            let late = vec![pending(&key, "xl", Some("l4"))];
            run_with_late_leases(&w, &key, &aws, late).unwrap_err();
            assert_eq!(
                log_lines_of(&w, &key),
                [
                    "run begun",
                    "quick resize type=c8a.8xlarge",
                    "deploy done type=g6.4xlarge",
                    NOT_AS_EXPECTED,
                    "start failed reason=no such instance",
                ]
            );
            assert_eq!(members(&host_of(&w, &key)), (None, None));
        }

        /// Another size of the same GPU is a resize whose quick start asks the driver once and sets nothing
        /// up.
        #[test]
        fn another_size_of_the_same_gpu_checks_its_driver_alone() {
            let w = windows_host("resize-gpu", "g6.4xlarge", "2xl", Some("l4"));
            let key = HostKey::new(PROJECT, WINDOWS);
            let before = members(&host_of(&w, &key));
            let aws = Cloud::new("g6.4xlarge", no_lease_after_the_wait(&w));
            run(&w, &key, &aws).unwrap();
            let mut want = vec![
                "run begun",
                "quick resize type=g6.8xlarge",
                "deploy done type=g6.8xlarge",
            ];
            want.extend(quick_lines());
            assert_eq!(log_lines_of(&w, &key), want);
            assert_eq!(aws.gpu_sent.get(), 1);
            assert_eq!(members(&host_of(&w, &key)), before);
        }

        /// [`no_lease_at_the_end`] for a host with a GPU, which a deploy looks at before step 4.3's leases are
        /// done with.
        fn no_lease_after_the_wait(w: &World) -> Hook<'_> {
            Box::new(move |call| {
                if call.operation == "send-command" {
                    write_leases(w, Vec::new());
                }
                None
            })
        }

        /// A driver that does not work after the resize: a full run from step 4, whose own deploy comes with
        /// neither member there. That deploy is made to fail, since a full run past it ends on Windows alone.
        #[test]
        fn a_driver_that_does_not_work_after_the_resize_makes_a_full_run() {
            let w = windows_host("resize-gpu-bad", "g6.4xlarge", "2xl", Some("l4"));
            let key = HostKey::new(PROJECT, WINDOWS);
            let deploys = Cell::new(0);
            let mut aws = Cloud::new(
                "g6.4xlarge",
                Box::new(|call| {
                    if call.operation != "deploy" {
                        return None;
                    }
                    assert_eq!(members(&host_of(&w, &key)), (None, None));
                    deploys.set(deploys.get() + 1);
                    (deploys.get() == 2).then(|| Err(AwsError::Failed("failed".to_string())))
                }),
            );
            aws.gpu = "agentspace-result 10 It does not work.";
            run(&w, &key, &aws).unwrap_err();
            assert_eq!(
                log_lines_of(&w, &key),
                [
                    "run begun".to_string(),
                    "quick resize type=g6.8xlarge".to_string(),
                    "deploy done type=g6.8xlarge".to_string(),
                    "quick begun".to_string(),
                    "start done".to_string(),
                    format!(
                        "quick failed reason=The GPU setup of {ID} failed at its driver: its check ended with 10: It does not work."
                    ),
                    "deploy failed type=g6.8xlarge reason=Stack deploy failed; see the stack events in the console.".to_string(),
                ]
            );
            assert_eq!(members(&host_of(&w, &key)), (None, None));
        }

        /// A GPU that comes, goes or changes its model, and a part that differs beside a size that does, are
        /// full runs that say why, with no resize.
        #[test]
        fn another_gpu_or_a_stale_fingerprint_is_a_full_run() {
            let gpu = "The host's GPU is not the one asked for.";
            for (have, size, asked, want, stale, reason) in [
                ("m8a.4xlarge", "xl", Some("l4"), "g6.4xlarge", false, gpu),
                ("g6.4xlarge", "2xl", None, "c8a.8xlarge", false, gpu),
                ("g6.4xlarge", "xl", Some("l40s"), "g6e.4xlarge", false, gpu),
                (
                    "g6.4xlarge",
                    "2xl",
                    Some("l4"),
                    "g6.8xlarge",
                    true,
                    "The system files differ.",
                ),
                (
                    "m8a.4xlarge",
                    "2xl",
                    None,
                    "c8a.8xlarge",
                    true,
                    "The system files differ.",
                ),
            ] {
                let w = windows_host("resize-not", have, size, asked);
                let key = HostKey::new(PROJECT, WINDOWS);
                if stale {
                    crate::deploy::change_record(&home(&w), &key, |r| {
                        r.fingerprint.as_mut().unwrap().system = "f".repeat(64);
                        true
                    })
                    .unwrap();
                }
                let aws = Cloud::new(
                    have,
                    Box::new(|call| match call.operation {
                        "deploy" => fail("failed"),
                        _ => None,
                    }),
                );
                run(&w, &key, &aws).unwrap_err();
                assert_eq!(
                    log_lines_of(&w, &key),
                    [
                        "run begun".to_string(),
                        format!("quick skipped reason={reason}"),
                        format!(
                            "deploy failed type={want} reason=Stack deploy failed; see the stack events in the console."
                        ),
                    ]
                );
            }
        }
    }

    #[test]
    fn an_unlisted_project_with_no_record_writes_nothing() {
        let w = World::new("prov-unlisted");
        let aws = ScriptedAws::new(vec![]);
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        assert_eq!(
            f.message,
            format!(
                "agentspace: Project 'example' has no host and is not in {}, so no host is made for it.",
                agentspace_hosts::projects_path(&home(&w)).display()
            )
        );
        assert!(!agentspace_hosts::hosts_dir(&home(&w)).exists());
        assert!(!agentspace_hosts::hosts_path(&home(&w)).exists());
        assert!(aws.calls().is_empty());
    }

    #[test]
    fn a_failed_deploy_records_failed_for_a_listed_new_host() {
        let w = World::new("prov-failed");
        let agentspace = w.home().join(".agentspace");
        std::fs::create_dir_all(&agentspace).unwrap();
        std::fs::write(
            agentspace.join("projects.json"),
            r#"{"version":0,"projects":[{"name":"example","approved":"2026-11-20"}]}"#,
        )
        .unwrap();
        let aws = ScriptedAws::new(vec![status("CREATE_IN_PROGRESS")]);
        let say = FakeSay::default();
        let f = provision(&w, &aws, &say).unwrap_err();
        let want = format!(
            "agentspace: Stack '{STACK}' is CREATE_IN_PROGRESS; try again once that operation has finished."
        );
        assert_eq!(f.message, want);
        let r = record(&w, PROJECT);
        assert_eq!(r.state, HostState::Failed);
        assert_eq!(r.stack, STACK);
        assert!(r.last_attempt_at.is_some());
        assert_eq!(
            log_lines(&w),
            vec![
                "run begun".to_string(),
                format!(
                    "deploy failed reason={}",
                    want.strip_prefix("agentspace: ").unwrap()
                ),
            ]
        );
        assert_eq!(
            say.lines(),
            vec!["progress: Provisioning the host of 'example'...".to_string()]
        );
    }

    #[test]
    fn a_failed_step_leaves_a_ready_host_ready_with_its_start_time() {
        let w = World::new("prov-ready");
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        // A project list that is not valid is never read for a host with a record.
        let agentspace = w.home().join(".agentspace");
        std::fs::write(agentspace.join("projects.json"), "not json").unwrap();
        let aws = ScriptedAws::new(vec![status("CREATE_COMPLETE"), outputs()]);
        let mut describe = Err(AwsError::Failed("no such instance".into()));
        std::mem::swap(&mut *aws.inner.describe.borrow_mut(), &mut describe);
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        assert_eq!(f.message, "agentspace: no such instance");
        let r = record(&w, PROJECT);
        assert_eq!(r.state, HostState::Ready);
        assert_eq!(r.instance_id.as_deref(), Some(ID));
        assert!(r.last_attempt_at.is_some());
        // The world's CA fingerprint is not of its form, so on this `ready` record the run says
        // its fingerprint could not be made (D162 R3).
        assert_eq!(
            log_lines(&w),
            vec![
                "run begun".to_string(),
                "quick skipped reason=The fingerprint could not be made: The CA's fingerprint is not of its form.".to_string(),
                "deploy done".to_string(),
                "start failed reason=no such instance".to_string(),
            ]
        );
    }

    /// Step 5 on a host running out its wait: the start-and-wait's deadline names the host's own
    /// operator alias, which the step is given, and never the bare `agentspace` (operator.md, From
    /// the command line; D144 C1). The run logs it as step 5's failure.
    #[test]
    fn a_hosts_failed_start_names_the_hosts_own_alias_in_its_hint() {
        let w = World::new("prov-hint");
        w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
        let aws = ScriptedAws::new(vec![status("CREATE_COMPLETE"), outputs()]);
        *aws.inner.describe.borrow_mut() = pending_instance();
        *aws.inner.answer.borrow_mut() = "pending";
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        let want = format!(
            "{ID} was not ready within 15 minutes; check: ssh agentspace-host.example journalctl -u agentspace-patch"
        );
        assert_eq!(f.message, format!("agentspace: {want}"));
        assert!(!f.message.contains(&bare_ssh_host()));
        assert_eq!(w.clock.now.get(), Duration::from_secs(15 * 60));
        assert_eq!(
            log_lines(&w).last().unwrap(),
            &format!("start failed reason={want}")
        );
    }

    /// Step 5 on a host off `linux/arm64` running out its wait: the deadline names the host's own
    /// operator alias, its platform in it, with its platform's log command, and never the bare
    /// `agentspace` (operator.md, From the command line; D144 C1). The run logs it as step 5's
    /// failure in the host's own folder.
    #[test]
    fn a_failed_start_off_arm64_names_the_hosts_platform_alias_in_its_hint() {
        for (platform, alias, log) in [
            (
                "linux/amd64",
                "agentspace-host.example.linux-amd64",
                "journalctl -u agentspace-patch",
            ),
            (
                "windows/amd64",
                "agentspace-host.example.windows-amd64",
                "cat C:/ProgramData/agentspace/patch.log",
            ),
        ] {
            let w = World::new("prov-hint-platform");
            let key = seed_on(&w, platform);
            let aws = ScriptedAws::new(vec![status("CREATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = pending_instance();
            *aws.inner.answer.borrow_mut() = "pending";
            let f = w
                .run(|seams| {
                    crate::provision_keyed_using(
                        &w.ctx,
                        &CaEnv::default(),
                        &key,
                        &FakeSay::default(),
                        &aws,
                        &FakeRemote::default(),
                        seams,
                    )
                })
                .unwrap_err();
            let want = format!("{ID} was not ready within 15 minutes; check: ssh {alias} {log}");
            assert_eq!(f.message, format!("agentspace: {want}"), "{platform}");
            assert_eq!(f.caller, CallerFailure::NotReady, "{platform}");
            assert!(!f.message.contains(&bare_ssh_host()), "{platform}");
            assert_eq!(
                w.clock.now.get(),
                Duration::from_secs(15 * 60),
                "{platform}"
            );
            assert_eq!(
                log_lines_of(&w, &key).last().unwrap(),
                &format!("start failed reason={want}"),
                "{platform}"
            );
        }
    }

    #[test]
    fn a_held_run_lock_fails_with_one_log_line_and_no_record() {
        let w = World::new("prov-locked");
        w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
        let before = std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap();
        let held = agentspace_hosts::try_run_lock(&home(&w), PROJECT)
            .unwrap()
            .unwrap();
        let aws = ScriptedAws::new(vec![]);
        let f = provision(&w, &aws, &FakeSay::default()).unwrap_err();
        drop(held);
        assert_eq!(
            f.message,
            "agentspace: A provisioning run for 'example' is already running."
        );
        assert_eq!(
            log_lines(&w),
            vec![
                "run failed reason=A provisioning run for 'example' is already running."
                    .to_string()
            ]
        );
        assert_eq!(
            std::fs::read(agentspace_hosts::hosts_path(&home(&w))).unwrap(),
            before
        );
        assert!(aws.calls().is_empty());
    }

    /// The GPU's part of a run (D206 N3; E1.15-T01-S07, #0550): the full run's step with its own
    /// lines, and the quick start's check. The step itself is in `gpu_tests.rs`. A whole full run past
    /// `sync` ends only on Windows, so the step's place in one is in the conformance suite's
    /// `test-gpu-setup.ps1`.
    mod gpu_step {
        use super::*;
        use agentspace_hosts::{Host, HostKey};

        const WINDOWS: &str = "windows/amd64";
        const NO_TYPE: &str = "agentspace: The GPU setup of i-1234567890abcdef0 failed: the host's type is not recorded.";

        /// Forgets the instance noted on this thread as a test begins and as it ends.
        struct Clean;

        impl Clean {
            fn start() -> Clean {
                agentspace_run::forget_ready_instance();
                Clean
            }
        }

        impl Drop for Clean {
            fn drop(&mut self) {
                agentspace_run::forget_ready_instance();
            }
        }

        /// An AWS CLI that answers each command of the GPU setup with `line`, and a look at all the parts
        /// with one such line for each, notes the command's text, and answers every other call as
        /// [`FakeAws`] does.
        struct GpuAws {
            inner: FakeAws,
            line: &'static str,
            gpu_sent: RefCell<Vec<String>>,
            last_is_gpu: Cell<bool>,
        }

        impl GpuAws {
            fn saying(line: &'static str) -> GpuAws {
                let inner = FakeAws::default();
                inner.describe.borrow_mut().as_mut().unwrap()["Reservations"][0]["Instances"][0]
                    ["InstanceType"] = json!("g6.4xlarge");
                GpuAws {
                    inner,
                    line,
                    gpu_sent: RefCell::default(),
                    last_is_gpu: Cell::new(false),
                }
            }

            fn sent(&self) -> usize {
                self.gpu_sent.borrow().len()
            }
        }

        impl Aws for GpuAws {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                let answer = self.inner.call(call);
                match call.operation {
                    "send-command" => {
                        let gpu = call.args.contains(&crate::gpu::GPU_COMMENT)
                            || call.args.contains(&crate::gpu::AHEAD_COMMENT);
                        self.last_is_gpu.set(gpu);
                        if gpu {
                            let text = call.args.last().unwrap().to_string();
                            self.gpu_sent.borrow_mut().push(text);
                        }
                        answer
                    }
                    "get-command-invocation" if self.last_is_gpu.get() => Ok(json!({
                        "Status": "Success",
                        "StandardOutputContent": format!("{}\r\n", self.line)
                            .repeat(checks_in(self.gpu_sent.borrow().last().unwrap()).max(1))
                    })),
                    _ => answer,
                }
            }
        }

        /// How many parts a command of the GPU setup checks.
        fn checks_in(command: &str) -> usize {
            command.matches(".ps1\\\" -Check").count()
        }

        const WORKS: &str = "agentspace-result 0 It works.";
        const BROKEN: &str = "agentspace-result 10 It does not work.";
        /// Two looks at all the parts.
        const ALL_WORK: &str = "agentspace-result 0 It works.\r\nagentspace-result 0 It works.\r\nagentspace-result 0 It works.\r\n";
        const NO_DESKTOP: &str = "agentspace-result 0 It works.\r\nagentspace-result 10 It does not work.\r\nagentspace-result 0 It works.\r\n";

        /// `PROJECT`'s host on `platform`, `creating`, with `instance_type` recorded.
        fn typed(w: &World, platform: &str, instance_type: Option<&str>) -> (HostKey, Host) {
            let key = seed_on(w, platform);
            let home = home(w);
            let held = agentspace_hosts::lock(&home).unwrap();
            let mut hosts = agentspace_hosts::read(&home).unwrap();
            let record = hosts.hosts.last_mut().unwrap();
            assert_eq!(record.project, PROJECT);
            record.instance_type = instance_type.map(str::to_string);
            record.instance_id = Some(ID.to_string());
            let record = record.clone();
            agentspace_hosts::write(&home, &hosts, &held).unwrap();
            (key, record)
        }

        fn state(w: &World, key: &HostKey) -> HostState {
            let hosts = agentspace_hosts::read(&home(w)).unwrap();
            agentspace_hosts::host_for_keyed(&hosts, key).unwrap().state
        }

        fn step(w: &World, key: &HostKey, aws: &dyn Aws) -> Result<(), Failure> {
            w.run(|seams| {
                let (say, disks) = (FakeSay::default(), no_host_tools(&key.platform));
                crate::provision::set_gpu_up_of(&w.ctx, key, ID, &say, aws, seams, &disks)
            })
        }

        fn quickly(w: &World, key: &HostKey, record: &Host, aws: &dyn Aws) -> bool {
            w.run(|seams| {
                crate::provision::start_quickly_of(
                    &w.ctx,
                    key,
                    record,
                    &FakeSay::default(),
                    aws,
                    seams,
                    &no_host_tools(&key.platform),
                    &|_| None,
                )
            })
            .unwrap()
        }

        #[test]
        fn a_gpu_whose_parts_all_work_logs_its_two_lines_and_names_its_model() {
            for (instance_type, gpu) in [
                ("g6.4xlarge", "l4"),
                ("g6e.8xlarge", "l40s"),
                ("g6.16xlarge", "l4"),
                ("g6e.16xlarge", "l40s"),
                // The map holds neither, and the GPU is there all the same (D206 G4b).
                ("g6.xlarge", "l4"),
                ("g6e.2xlarge", "l40s"),
            ] {
                let w = World::new("gpu-step");
                let (key, _) = typed(&w, WINDOWS, Some(instance_type));
                let aws = GpuAws::saying(WORKS);
                step(&w, &key, &aws).unwrap();
                assert_eq!(
                    log_lines_of(&w, &key),
                    [format!("gpu begun gpu={gpu}"), "gpu done".to_string()]
                );
                let sent = aws.gpu_sent.borrow();
                assert_eq!(sent.len(), 1);
                assert_eq!(checks_in(&sent[0]), 3);
                assert!(sent[0].contains(&format!("-Check -Gpu {gpu} ")), "{gpu}");
            }
        }

        #[test]
        fn a_host_with_no_gpu_gets_no_line_and_no_call() {
            for (platform, instance_type) in [
                (WINDOWS, Some("m8a.4xlarge")),
                ("linux/amd64", Some("m8a.xlarge")),
                // A Linux host is asked nothing whatever its record holds.
                ("linux/amd64", Some("g6.4xlarge")),
                ("linux/amd64", None),
                ("linux/arm64", None),
            ] {
                let w = World::new("gpu-none");
                let (key, _) = typed(&w, platform, instance_type);
                let aws = GpuAws::saying(WORKS);
                step(&w, &key, &aws).unwrap();
                let what = format!("{platform} {instance_type:?}");
                assert!(log_lines_of(&w, &key).is_empty(), "{what}");
                assert!(aws.inner.calls.borrow().is_empty(), "{what}");
            }
        }

        /// A type that is not recorded is not known, and never no GPU.
        #[test]
        fn a_windows_host_whose_type_is_not_recorded_fails_the_step() {
            let w = World::new("gpu-no-type");
            let (key, _) = typed(&w, WINDOWS, None);
            let aws = GpuAws::saying(WORKS);
            assert_eq!(step(&w, &key, &aws).unwrap_err().message, NO_TYPE);
            assert!(log_lines_of(&w, &key).is_empty());
            assert!(aws.inner.calls.borrow().is_empty());
        }

        /// Makes the host's record `ready`, as a run that succeeded leaves it.
        fn make_ready(w: &World, key: &HostKey) {
            crate::deploy::change_record(&home(w), key, |record| {
                record.state = HostState::Ready;
                true
            })
            .unwrap();
        }

        const LIVE: &str = "2099-01-01T00:00:00Z";
        const PAST: &str = "2000-01-01T00:00:00Z";

        /// D244 B5: the ahead command goes to a host with a GPU that no live `ready` lease holds, and to no
        /// other, and installs only when the record was not `ready` as the run began.
        #[test]
        fn the_ahead_command_goes_to_a_gpu_host_that_no_lease_holds() {
            let ahead = |w: &World, key: &HostKey, was_ready: bool| {
                let aws = GpuAws::saying(WORKS);
                let taken = crate::provision::start_gpu_ahead_of(
                    &w.ctx,
                    key,
                    ID,
                    was_ready,
                    &FakeSay::default(),
                    &aws,
                    &crate::lease_disks::Tools {
                        clock: &w.clock,
                        ..no_host_tools(&key.platform)
                    },
                );
                assert_eq!(taken.is_some(), aws.sent() == 1);
                let made = !aws.inner.calls.borrow().is_empty();
                (aws.gpu_sent.take(), made, log_lines_of(w, key))
            };
            let w = World::new("ahead-ready");
            let (key, _) = typed(&w, WINDOWS, Some("g6e.4xlarge"));
            let (sent, _, log) = ahead(&w, &key, true);
            assert_eq!(log, ["gpu ahead reason=Fetching"]);
            assert!(sent[0].contains("-Fetch -Gpu l40s'") && !sent[0].contains("-Install"));

            let w = World::new("ahead-new");
            let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            let (sent, _, log) = ahead(&w, &key, false);
            assert_eq!(log, ["gpu ahead reason=Fetching and installing"]);
            assert!(sent[0].contains("-Install -Gpu l4'"));

            // The leases decide it, and leases that cannot be read are a lease that holds the host.
            for (project, platform, lease, expires, held) in [
                (PROJECT, WINDOWS, "ready", LIVE, true),
                (PROJECT, WINDOWS, "ready", PAST, false),
                (PROJECT, WINDOWS, "pending", LIVE, false),
                (PROJECT, "linux/arm64", "ready", LIVE, false),
                ("another", WINDOWS, "ready", LIVE, false),
            ] {
                for was_ready in [true, false] {
                    let w = World::new("ahead-held");
                    let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
                    write_lease(&w, project, platform, lease, expires);
                    let (sent, made, log) = ahead(&w, &key, was_ready);
                    let what = format!("{project} {platform} {lease} {expires}");
                    assert_eq!((sent.is_empty(), !made), (held, held), "{what}");
                    assert_eq!(log.is_empty(), held, "{what}");
                }
            }
            let w = World::new("ahead-unread");
            let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            let dir = home(&w).join(".agentspace");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("leases.json"), "not json").unwrap();
            assert_eq!(ahead(&w, &key, false), (vec![], false, vec![]));

            // A type that is not recorded is the `gpu` step's to fail.
            for (platform, instance_type) in [
                (WINDOWS, Some("m8a.4xlarge")),
                (WINDOWS, None),
                ("linux/amd64", Some("g6.4xlarge")),
                ("linux/arm64", None),
            ] {
                let w = World::new("ahead-none");
                let (key, _) = typed(&w, platform, instance_type);
                let what = format!("{platform} {instance_type:?}");
                assert_eq!(ahead(&w, &key, false), (vec![], false, vec![]), "{what}");
            }
        }

        /// The ahead command's place in a whole full run: right after the start, and before the set-up,
        /// which fails here before its first connection.
        #[test]
        fn a_full_run_sends_the_ahead_command_between_its_start_and_its_set_up() {
            for (ready, held, want) in [
                (true, false, Some("gpu ahead reason=Fetching")),
                (
                    false,
                    false,
                    Some("gpu ahead reason=Fetching and installing"),
                ),
                (true, true, None),
            ] {
                let _clean = Clean::start();
                let w = with_ca(World::new("ahead-run").with_deploy_files());
                let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
                if ready {
                    make_ready(&w, &key);
                }
                if held {
                    write_lease(&w, PROJECT, WINDOWS, "ready", LIVE);
                }
                let aws = GpuAws::saying(WORKS);
                aws.inner.stack.borrow_mut()["Stacks"][0]["Parameters"] =
                    json!([{ "ParameterKey": "InstanceType", "ParameterValue": "g6.4xlarge" }]);
                let failed = w.run(|seams| {
                    crate::provision::run_keyed(
                        &w.ctx,
                        &CaEnv::default(),
                        &key,
                        &FakeSay::default(),
                        &aws,
                        &FakeRemote::default(),
                        seams,
                        &|_| None,
                    )
                });
                assert!(failed.is_err());
                let lines = log_lines_of(&w, &key);
                let start = lines.iter().position(|l| l == "start done").unwrap();
                let ahead: Vec<&str> = want.into_iter().collect();
                assert_eq!(
                    lines[start + 1..start + 1 + ahead.len()],
                    ahead,
                    "{lines:?}"
                );
                assert!(
                    lines[start + 1 + ahead.len()].starts_with("setup failed"),
                    "{lines:?}"
                );
                assert_eq!(aws.sent(), ahead.len());
            }
        }

        /// A host whose desktop is missing until it has restarted, its install asking for the restart when
        /// `restarts`, and whose other parts work.
        struct DesktopAws {
            inner: FakeAws,
            restarts: bool,
            there: Cell<bool>,
            asked: RefCell<Vec<String>>,
        }

        impl Aws for DesktopAws {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                let answer = self.inner.call(call);
                if call.operation == "send-command" {
                    let gpu = call.args.contains(&crate::gpu::GPU_COMMENT);
                    let text = if gpu { call.args.last().unwrap() } else { "" };
                    self.asked.borrow_mut().push(text.to_string());
                }
                if call.operation != "get-command-invocation" {
                    return answer;
                }
                let asked = self.asked.borrow().last().unwrap().clone();
                let desktop = asked.contains("agentspace-desktop-setup.ps1");
                let out = if asked.is_empty() {
                    return answer;
                } else if asked.contains("-Check") {
                    // The desktop is the second of the three.
                    assert_eq!(checks_in(&asked), 3);
                    if self.there.get() {
                        ALL_WORK
                    } else {
                        NO_DESKTOP
                    }
                } else if asked.contains("-Install") {
                    assert!(desktop, "Another part was installed");
                    self.there.set(!self.restarts);
                    if self.restarts {
                        "agentspace-result 3010 It needs a restart."
                    } else {
                        "agentspace-result 0 It is done."
                    }
                } else if asked.contains("shutdown.exe") {
                    self.there.set(true);
                    ""
                } else if asked.contains("CreateSubKey") {
                    "marked"
                } else {
                    "restarted"
                };
                Ok(json!({ "Status": "Success", "StandardOutputContent": out }))
            }
        }

        /// D244 B5: Tailscale's step is made once, before the restart that is due, and after the setup when
        /// none is.
        #[test]
        fn tailscale_is_set_up_before_the_restart_or_after_the_setup_and_never_twice() {
            let tailscale = "tailscale warning reason=The host could not be asked about Tailscale: There is no program.";
            for restarts in [true, false] {
                let _clean = Clean::start();
                let w = World::new("desktop-up");
                let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
                let aws = DesktopAws {
                    inner: FakeAws::default(),
                    restarts,
                    there: Cell::new(false),
                    asked: RefCell::default(),
                };
                let find = || Err(crate::step_failed("agentspace: There is no program."));
                let tools = crate::tailscale::Tools {
                    client: &|| panic!("The client is not read"),
                    ssh: &find,
                    curl: &find,
                    limits: crate::tailscale::LIMITS,
                };
                w.run(|seams| {
                    crate::provision::set_desktop_up_of(
                        &w.ctx,
                        &key,
                        ID,
                        &FakeSay::default(),
                        &aws,
                        seams,
                        &no_host_tools(&key.platform),
                        &tools,
                    )
                })
                .unwrap();
                let begin = [
                    "gpu begun gpu=l4",
                    "gpu installing reason=desktop: It does not work.",
                ];
                let rest: &[&str] = if restarts {
                    &[
                        "gpu installed reason=desktop: It needs a restart.",
                        "tailscale begun",
                        tailscale,
                        "gpu restarting",
                        "gpu restarted",
                        "gpu done",
                    ]
                } else {
                    &[
                        "gpu installed reason=desktop: It is done.",
                        "gpu done",
                        "tailscale begun",
                        tailscale,
                    ]
                };
                assert_eq!(log_lines_of(&w, &key), [&begin[..], rest].concat());
            }
        }

        /// The host's one lease in the state file: a `ready` one of `project` on `platform`, or a pending one.
        fn write_lease(w: &World, project: &str, platform: &str, state: &str, expires: &str) {
            write_leases(w, vec![lease(1, project, platform, state, expires, None)]);
        }

        fn lease(
            n: u32,
            project: &str,
            platform: &str,
            state: &str,
            expires: &str,
            gpu: Option<&str>,
        ) -> agentspace_state::Record {
            let ready = state == "ready";
            agentspace_state::Record {
                gpu: gpu.map(str::to_string),
                class: None,
                memory_gib: None,
                disks: Vec::new(),
                fast_scratch: false,
                for_project: None,
                label: None,
                sized_for: None,
                plan: None,
                plan_source: None,
                resident: false,
                touched_at: None,
                disks_end: false,
                retain: Vec::new(),
                silent: false,
                continues: None,
                id: format!("8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f90{n:02x}"),
                project: project.to_string(),
                state: state.to_string(),
                platform: platform.to_string(),
                host: None,
                profile: "agent-windows".to_string(),
                size: "xl".to_string(),
                ttl_seconds: 3600,
                created_at: "2026-11-23T10:00:00Z".to_string(),
                expires_at: ready.then(|| expires.to_string()),
                released_at: None,
                ssh: ready.then(|| agentspace_state::Ssh {
                    host_alias: "agentspace-example-0a1b2c3d".to_string(),
                    user: "agent".to_string(),
                }),
                reasons: None,
                driver: Some("ec2".to_string()),
            }
        }

        fn write_leases(w: &World, leases: Vec<agentspace_state::Record>) {
            let dir = home(w).join(".agentspace");
            std::fs::create_dir_all(&dir).unwrap();
            let file = agentspace_state::StateFile { leases };
            std::fs::write(
                dir.join("leases.json"),
                agentspace_state::serialize(&file).unwrap(),
            )
            .unwrap();
        }

        /// The leases in the state file decide it, read as the check fails: a live `ready` one of the
        /// project and the platform, and no other.
        #[test]
        fn a_host_another_ready_lease_holds_is_only_checked() {
            const LIVE: &str = "2099-01-01T00:00:00Z";
            const PAST: &str = "2000-01-01T00:00:00Z";
            for (project, platform, lease, expires, held) in [
                (PROJECT, WINDOWS, "ready", LIVE, true),
                (PROJECT, WINDOWS, "ready", PAST, false),
                (PROJECT, WINDOWS, "pending", LIVE, false),
                (PROJECT, "linux/arm64", "ready", LIVE, false),
                ("another", WINDOWS, "ready", LIVE, false),
            ] {
                let what = format!("{project} {platform} {lease} {expires}");
                let w = World::new("gpu-held");
                let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
                write_lease(&w, project, platform, lease, expires);
                let aws = GpuAws::saying(BROKEN);
                let message = step(&w, &key, &aws).unwrap_err().message;
                assert_eq!(
                    message.contains("the host is serving other leases"),
                    held,
                    "{what}"
                );
                // The leases that wait are placed or refused only there, before the step's failure.
                let logged = log_lines_of(&w, &key);
                assert_eq!(
                    logged.iter().any(|l| l.starts_with("place done placed=")),
                    held,
                    "{what}"
                );
                // The look alone, and else an install too, which answers 10 here and so fails.
                assert_eq!(aws.sent(), if held { 1 } else { 2 }, "{what}");
            }
        }

        /// The states of the leases after the step, in the file's order.
        fn states(w: &World) -> Vec<String> {
            agentspace_state::read(&home(w).join(".agentspace"))
                .unwrap()
                .leases
                .iter()
                .map(|l| l.state.clone())
                .collect()
        }

        /// On a held host the lease that waits for the GPU is refused and the plain one placed, so that
        /// neither waits for ever; on a host no lease holds both wait for the next run. This home has no
        /// certificate authority, so the plain one is tried and not placed.
        #[test]
        fn a_failed_setup_answers_the_waiting_leases_of_a_held_host_alone() {
            const LIVE: &str = "2099-01-01T00:00:00Z";
            for held in [true, false] {
                let w = World::new("gpu-waiting");
                let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
                {
                    let held = agentspace_hosts::lock(&home(&w)).unwrap();
                    let mut hosts = agentspace_hosts::read(&home(&w)).unwrap();
                    hosts.hosts.last_mut().unwrap().state = HostState::Ready;
                    agentspace_hosts::write(&home(&w), &hosts, &held).unwrap();
                }
                let mut leases = vec![
                    lease(2, PROJECT, WINDOWS, "pending", LIVE, Some("l4")),
                    lease(3, PROJECT, WINDOWS, "pending", LIVE, None),
                ];
                if held {
                    leases.insert(0, lease(1, PROJECT, WINDOWS, "ready", LIVE, None));
                }
                write_leases(&w, leases);
                let aws = GpuAws::saying(BROKEN);
                assert!(step(&w, &key, &aws).is_err());
                let want: &[&str] = if held {
                    &["ready", "unsatisfiable", "pending"]
                } else {
                    &["pending", "pending"]
                };
                assert_eq!(states(&w), want, "{:?}", log_lines_of(&w, &key));
                let placed: Vec<String> = log_lines_of(&w, &key)
                    .into_iter()
                    .filter(|l| l.starts_with("place "))
                    .map(|l| l.split(" reason=").next().unwrap().to_string())
                    .collect();
                let want: &[&str] = if held {
                    &[
                        "place refused lease=8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9002",
                        "place done placed=0",
                        "place failed lease=8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9003",
                    ]
                } else {
                    &[]
                };
                assert_eq!(placed, want);
            }
        }

        #[test]
        fn a_held_host_whose_parts_all_work_passes_the_step() {
            let w = World::new("gpu-held-works");
            let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            write_lease(&w, PROJECT, WINDOWS, "ready", "2099-01-01T00:00:00Z");
            let aws = GpuAws::saying(WORKS);
            step(&w, &key, &aws).unwrap();
            assert_eq!(aws.sent(), 1);
        }

        /// Leases that cannot be read are never taken for none.
        #[test]
        fn leases_that_cannot_be_read_stop_the_step_before_any_install() {
            let w = World::new("gpu-held-unread");
            let (key, _) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            let dir = home(&w).join(".agentspace");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("leases.json"), "not json").unwrap();
            let aws = GpuAws::saying(BROKEN);
            assert!(step(&w, &key, &aws).is_err());
            assert_eq!(aws.sent(), 1);
        }

        /// The run's `tailscale` step on `key`'s host, with no program to start: how it ended, what it
        /// said, and how many times `ssh` and `curl` were looked for. **No test here MAY give it a real
        /// one**: a child started in this process holds another test's lock until its exec (D162 R2,
        /// #0402). What the step does with its programs is `tests/tailscale_step.rs`'s.
        fn tailscale(
            w: &World,
            key: &HostKey,
            aws: &dyn Aws,
        ) -> (Result<(), String>, Vec<String>, [usize; 2]) {
            let (say, looked) = (FakeSay::default(), [Cell::new(0), Cell::new(0)]);
            let find = |n: usize| {
                looked[n].set(looked[n].get() + 1);
                Err(crate::step_failed("agentspace: There is no program."))
            };
            let tools = crate::tailscale::Tools {
                client: &|| panic!("The client is not read"),
                ssh: &|| find(0),
                curl: &|| find(1),
                limits: crate::tailscale::LIMITS,
            };
            let ended = w.run(|seams| {
                let disks = no_host_tools(&key.platform);
                crate::provision::set_tailscale_up_of(
                    &w.ctx, key, ID, &say, aws, seams, &disks, &tools,
                )
            });
            let looked = [looked[0].get(), looked[1].get()];
            (ended.map_err(|f| f.message), say.lines(), looked)
        }

        /// The step's lines go in the run's log, and its warning is not the run's failure. Nothing was
        /// started on the host, so its desktop is not checked again.
        #[test]
        fn a_gpu_hosts_tailscale_step_logs_its_lines_and_only_warns() {
            let w = World::new("tailscale-step");
            let (key, _) = typed(&w, WINDOWS, Some("g6.xlarge"));
            let aws = GpuAws::saying(WORKS);
            let (ended, said, looked) = tailscale(&w, &key, &aws);
            assert_eq!((ended, looked, aws.sent()), (Ok(()), [1, 0], 0));
            let why = "The host could not be asked about Tailscale: There is no program.";
            assert_eq!(
                log_lines_of(&w, &key),
                [
                    "tailscale begun".to_string(),
                    format!("tailscale warning reason={why}")
                ]
            );
            assert_eq!(said.last(), Some(&format!("warning: agentspace: {why}")));
        }

        /// A host of a type with no GPU, and any Linux host, is asked nothing, and nothing is asked for it.
        #[test]
        fn a_host_with_no_gpu_is_not_joined_and_makes_no_call() {
            for (platform, instance_type) in [
                (WINDOWS, "m8a.xlarge"),
                ("linux/amd64", "g6.xlarge"),
                ("linux/amd64", "m8a.xlarge"),
                ("linux/arm64", "m9g.xlarge"),
            ] {
                let w = World::new("tailscale-none");
                let (key, _) = typed(&w, platform, Some(instance_type));
                let aws = GpuAws::saying(WORKS);
                let (ended, said, looked) = tailscale(&w, &key, &aws);
                assert_eq!((ended, looked), (Ok(()), [0, 0]), "{platform}");
                assert!(said.is_empty() && log_lines_of(&w, &key).is_empty());
                assert!(aws.inner.calls.borrow().is_empty());
            }
        }

        /// The leases in the state file decide it.
        #[test]
        fn a_gpu_host_another_ready_lease_holds_is_not_joined() {
            let w = World::new("tailscale-held");
            let (key, _) = typed(&w, WINDOWS, Some("g6.xlarge"));
            write_lease(&w, PROJECT, WINDOWS, "ready", "2099-01-01T00:00:00Z");
            let aws = GpuAws::saying(WORKS);
            let (ended, _, looked) = tailscale(&w, &key, &aws);
            assert_eq!((ended, looked, aws.sent()), (Ok(()), [0, 0], 0));
            assert_eq!(
                log_lines_of(&w, &key),
                [
                    "tailscale begun",
                    "tailscale skipped reason=The host is serving other leases, so its Tailscale was left as it is."
                ]
            );
        }

        #[test]
        fn a_quick_start_checks_the_driver_alone_before_its_record() {
            let _clean = Clean::start();
            let w = World::new("gpu-quick");
            let (key, record) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            let aws = GpuAws::saying(WORKS);
            assert!(quickly(&w, &key, &record, &aws));
            assert_eq!(aws.sent(), 1);
            assert!(aws.gpu_sent.borrow()[0].contains("agentspace-gpu.ps1"));
            assert_eq!(
                log_lines_of(&w, &key)[..3],
                ["quick begun", "start done", "record done"]
            );
            assert!(
                !log_lines_of(&w, &key)
                    .iter()
                    .any(|l| l.starts_with("tailscale")),
                "A quick start does nothing of Tailscale's"
            );
            assert_eq!(state(&w, &key), HostState::Ready);
            assert_eq!(agentspace_run::ready_instance().as_deref(), Some(ID));
        }

        /// The run then goes on in full: nothing is recorded, and its programs wait for the host
        /// themselves.
        #[test]
        fn a_quick_start_whose_driver_does_not_work_makes_a_full_run() {
            let _clean = Clean::start();
            let w = World::new("gpu-quick-bad");
            let (key, record) = typed(&w, WINDOWS, Some("g6.4xlarge"));
            let aws = GpuAws::saying(BROKEN);
            assert!(!quickly(&w, &key, &record, &aws));
            assert_eq!(
                log_lines_of(&w, &key),
                [
                    "quick begun".to_string(),
                    "start done".to_string(),
                    format!(
                        "quick failed reason=The GPU setup of {ID} failed at its driver: its check ended with 10: It does not work."
                    ),
                ]
            );
            assert_eq!(state(&w, &key), HostState::Creating);
            assert_eq!(agentspace_run::ready_instance(), None);
        }

        #[test]
        fn a_quick_start_with_no_gpu_asks_nothing_of_it() {
            let _clean = Clean::start();
            for (platform, instance_type) in
                [(WINDOWS, "m8a.4xlarge"), ("linux/amd64", "m8a.xlarge")]
            {
                let w = World::new("gpu-quick-none");
                let (key, record) = typed(&w, platform, Some(instance_type));
                let aws = GpuAws::saying(BROKEN);
                aws.inner.describe.borrow_mut().as_mut().unwrap()["Reservations"][0]["Instances"]
                    [0]["InstanceType"] = json!(instance_type);
                assert!(quickly(&w, &key, &record, &aws), "{platform}");
                assert_eq!(aws.sent(), 0, "{platform}");
                assert_eq!(state(&w, &key), HostState::Ready);
            }
        }
    }

    /// The host's note through whole runs (D195 R4, D197 W1, W2; E1.14-T01-S08, #0529): each cause
    /// a run can end on, what stays while a run works, and what an ended one removes. A whole full
    /// run past `sync` ends only on Windows, so `bootstrap`, a full run's step 8 and its end are in
    /// `tests/provision_failures.rs` and `tests/platform_provision.rs`, and their parts are in
    /// provision.rs's own tests.
    mod setup_note {
        use super::quick_start::seed;
        use super::*;
        use agentspace_hosts::{HostKey, RunNote, SetupCause};
        use std::panic::{AssertUnwindSafe, catch_unwind};

        /// Long before any run here.
        const LONG_AGO: i64 = 1_795_075_954;

        fn key() -> HostKey {
            HostKey::linux_arm64(PROJECT)
        }

        fn folder(w: &World, key: &HostKey) -> PathBuf {
            agentspace_hosts::host_dir_keyed(&home(w), key)
        }

        fn note(w: &World) -> Option<RunNote> {
            agentspace_hosts::read_run_note(&home(w), &key())
        }

        fn cause(w: &World) -> Option<SetupCause> {
            note(w).map(|n| n.cause)
        }

        /// Leaves the host's folder with a note in it, as an earlier run would.
        fn leave(w: &World, key: &HostKey, cause: SetupCause, at: i64) {
            std::fs::create_dir_all(folder(w, key)).unwrap();
            agentspace_hosts::write_run_note(&home(w), key, cause, at).unwrap();
        }

        fn attempt(w: &World) -> i64 {
            let at = record(w, PROJECT).last_attempt_at.unwrap();
            agentspace_state::parse_time(&at).unwrap()
        }

        /// Replaces the file at `path`, there or not, with a folder, so it cannot be opened.
        fn block(path: &Path) {
            let _ = std::fs::remove_file(path);
            std::fs::create_dir_all(path).unwrap();
        }

        /// An AWS CLI that calls `hook` with each call's operation, then answers as `inner` does.
        struct Hooked<'a> {
            inner: ScriptedAws,
            hook: &'a dyn Fn(&str),
        }

        impl Aws for Hooked<'_> {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                (self.hook)(call.operation);
                self.inner.call(call)
            }
        }

        /// A `Say` that calls the hook with each progress line.
        struct HookedSay<'a>(&'a dyn Fn(&str));

        impl Say for HookedSay<'_> {
            fn mode(&self) -> Mode {
                Mode::Person
            }
            fn progress(&self, person: &str, _: Option<CallerLine>) {
                (self.0)(person);
            }
            fn warning(&self, _: &str) {}
            fn detail(&self, _: &str) {}
        }

        fn run_saying(
            w: &World,
            key: &HostKey,
            aws: &dyn Aws,
            say: &dyn Say,
        ) -> Result<(), Failure> {
            w.run(|seams| {
                crate::provision_keyed_using(
                    &w.ctx,
                    &CaEnv::default(),
                    key,
                    say,
                    aws,
                    &FakeRemote::default(),
                    seams,
                )
            })
        }

        fn run(w: &World, aws: &dyn Aws) -> Result<(), Failure> {
            run_saying(w, &key(), aws, &FakeSay::default())
        }

        /// A stack that is there and an instance that runs, as far as `sync`.
        fn sound() -> ScriptedAws {
            ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()])
        }

        /// [`sound`], whose start fails.
        fn no_start() -> ScriptedAws {
            let aws = sound();
            *aws.inner.describe.borrow_mut() = Err(AwsError::Failed("no such instance".into()));
            aws
        }

        /// A host whose next run is a full one, in `state`, with the note of an earlier refused run.
        fn full_host(name: &str, state: HostState) -> World {
            let w = World::new(name);
            w.seed_registry(None, &[(PROJECT, state)]);
            leave(&w, &key(), SetupCause::Refused, LONG_AGO);
            w
        }

        /// A host whose next run is a quick start, with the note of an earlier refused run.
        fn quick_host(name: &str) -> World {
            let w = World::new(name).printable();
            seed(&w, HostState::Ready, |_| {});
            leave(&w, &key(), SetupCause::Refused, LONG_AGO);
            w
        }

        /// A `pending` lease of `PROJECT` at `size`, as the EC2 driver places one.
        pub(super) fn pending(size: &str) -> agentspace_state::Record {
            agentspace_state::Record {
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
                id: "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9001".to_string(),
                project: PROJECT.to_string(),
                state: "pending".to_string(),
                platform: "linux/arm64".to_string(),
                host: None,
                profile: "agent-linux".to_string(),
                size: size.to_string(),
                ttl_seconds: 3600,
                created_at: "2026-11-23T10:00:00Z".to_string(),
                expires_at: None,
                released_at: None,
                ssh: None,
                reasons: None,
                driver: Some("ec2".to_string()),
            }
        }

        /// A run that failed for `want` left that note, as new as its own start, and said nothing of
        /// it in its log.
        #[track_caller]
        fn failed_for(w: &World, want: SetupCause, what: &str) {
            let note = note(w).unwrap_or_else(|| panic!("{what}: no note"));
            assert_eq!(note.cause, want, "{what}");
            assert!(
                note.at >= attempt(w),
                "{what}: the note is older than its run"
            );
            assert!(
                !log_lines(w).iter().any(|l| l.starts_with("note ")),
                "{what}"
            );
        }

        /// What fails a step: a change to the world, the AWS CLI, and a call on each progress line.
        type Spoil = fn(&mut World);
        type MakeAws = fn() -> ScriptedAws;
        type OnSay = fn(&World, &str);

        /// Each step of a full run that can fail here leaves its own cause over the note before, on
        /// a host that was `ready` and on one that was not.
        #[test]
        fn a_run_that_fails_at_a_step_leaves_that_steps_cause() {
            let nothing: OnSay = |_, _| {};
            let sign_in: MakeAws = || ScriptedAws::new(vec![Err(AwsError::SignIn)]);
            let cases: [(&str, SetupCause, Spoil, MakeAws, OnSay); 8] = [
                (
                    "deploy: the leases cannot be read",
                    SetupCause::Deploy,
                    |w| {
                        let dir = home(w).join(".agentspace");
                        std::fs::write(dir.join("leases.json"), "not json").unwrap();
                    },
                    sound,
                    nothing,
                ),
                (
                    "deploy: the stack is in progress",
                    SetupCause::Deploy,
                    |_| {},
                    || ScriptedAws::new(vec![status("UPDATE_IN_PROGRESS")]),
                    nothing,
                ),
                (
                    "deploy: the sign-in has expired",
                    SetupCause::Deploy,
                    |_| {},
                    sign_in,
                    nothing,
                ),
                (
                    "deploy: AWS denies it",
                    SetupCause::StackRefused,
                    |_| {},
                    || {
                        let mut aws = sound();
                        aws.deploy = Err(AwsError::Failed(
                            "An error occurred (AccessDenied) when calling the CreateChangeSet operation"
                                .into(),
                        ));
                        aws
                    },
                    nothing,
                ),
                (
                    "start: the host's region cannot be read",
                    SetupCause::Start,
                    |_| {},
                    sound,
                    // The deploy's last line, between its last write of the record and the read.
                    |w, line| {
                        if line.starts_with("Instance: ") {
                            let hosts = agentspace_hosts::read(&home(w)).unwrap();
                            let left = agentspace_hosts::Hosts {
                                hosts: hosts
                                    .hosts
                                    .into_iter()
                                    .filter(|h| h.project != PROJECT)
                                    .collect(),
                            };
                            let held = agentspace_hosts::lock(&home(w)).unwrap();
                            agentspace_hosts::write(&home(w), &left, &held).unwrap();
                        }
                    },
                ),
                (
                    "start: the instance is gone",
                    SetupCause::Start,
                    |_| {},
                    no_start,
                    nothing,
                ),
                (
                    "setup: the CA check fails",
                    SetupCause::Sync,
                    |w| w.ca = Err(crate::step_failed("agentspace: The CA failed its check.")),
                    sound,
                    nothing,
                ),
                // A lost connection's start and wait, whose patch check AWS can refuse, is in
                // tests/two_connections.rs. The CA check stands in for it here, with its message.
                (
                    "refused: AWS refuses the patch check",
                    SetupCause::Refused,
                    |w| w.ca = Err(crate::step_failed(&agentspace_box::refused_check(ID, true))),
                    sound,
                    nothing,
                ),
            ];
            for (what, want, spoil, aws, on_say) in cases {
                for state in [HostState::Ready, HostState::Creating] {
                    let mut w = full_host("note-step", state);
                    // Another cause than the one this run ends on.
                    let old = if want == SetupCause::Refused {
                        SetupCause::Deploy
                    } else {
                        SetupCause::Refused
                    };
                    leave(&w, &key(), old, LONG_AGO);
                    spoil(&mut w);
                    let begun = agentspace_state::now();
                    let hook = |line: &str| on_say(&w, line);
                    run_saying(&w, &key(), &aws(), &HookedSay(&hook)).unwrap_err();
                    let note = note(&w).unwrap_or_else(|| panic!("{what}: no note"));
                    assert_eq!(note.cause, want, "{what}, {state:?}");
                    assert!(note.at >= begun, "{what}, {state:?}");
                    let lines = log_lines(&w);
                    let step = match want {
                        SetupCause::Refused | SetupCause::Sync => "setup",
                        SetupCause::StackRefused => "deploy",
                        _ => want.word(),
                    };
                    let failed = format!("{step} failed");
                    assert!(
                        lines.iter().any(|l| l.starts_with(&failed)),
                        "{what}: {lines:?}"
                    );
                    assert!(!lines.iter().any(|l| l.starts_with("note ")), "{what}");
                }
            }
        }

        /// A run that cannot record its start leaves `record`.
        #[test]
        fn a_run_that_cannot_record_its_start_leaves_record() {
            let w = full_host("note-record-start", HostState::Ready);
            block(&agentspace_hosts::hosts_lock_path(&home(&w)));
            let aws = sound();
            run(&w, &aws).unwrap_err();
            assert!(aws.calls().is_empty());
            assert_eq!(cause(&w), Some(SetupCause::Record));
            let lines = log_lines(&w);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(lines[0].starts_with("run failed reason="), "{lines:?}");
        }

        /// Nor can a quick start record its host `ready`: `record` too.
        #[test]
        fn a_quick_start_that_cannot_record_its_host_leaves_record() {
            let w = quick_host("note-record-ready");
            let hook = |operation: &str| {
                if operation == "describe-instances" {
                    block(&agentspace_hosts::hosts_lock_path(&home(&w)));
                }
            };
            let aws = Hooked {
                inner: ScriptedAws::new(vec![]),
                hook: &hook,
            };
            run(&w, &aws).unwrap_err();
            let lines = log_lines(&w);
            assert!(
                lines.last().unwrap().starts_with("record failed reason="),
                "{lines:?}"
            );
            failed_for(&w, SetupCause::Record, "A quick start's record");
        }

        /// A quick start that fails leaves no note itself: the full run after it still finds the one
        /// from before, and leaves its own.
        #[test]
        fn a_failed_quick_start_leaves_none_and_the_full_run_after_it_its_own() {
            let w = quick_host("note-quick-failed");
            let seen = RefCell::new(Vec::new());
            let hook = |operation: &str| {
                if operation == "describe-stacks" {
                    seen.borrow_mut().push(note(&w));
                }
            };
            let aws = Hooked {
                inner: no_start(),
                hook: &hook,
            };
            run(&w, &aws).unwrap_err();
            let old = Some(RunNote {
                at: LONG_AGO,
                cause: SetupCause::Refused,
            });
            assert_eq!(seen.into_inner(), [old.clone(), old]);
            assert!(log_lines(&w).iter().any(|l| l.starts_with("quick failed")));
            failed_for(&w, SetupCause::Start, "The full run");
        }

        /// The note stays while the next run works, seen from inside each of its AWS calls, and goes
        /// once a quick start has ended with no failure, just before its last line.
        #[test]
        fn the_note_stays_while_a_run_works_and_a_run_that_ends_well_removes_it() {
            let full = SetupCause::NoCapacity {
                instance_type: "m9g.xlarge".to_string(),
                zones: vec!["us-east-2a".to_string()],
            };
            for old in SetupCause::ALL.into_iter().chain([full]) {
                let w = quick_host("note-success");
                leave(&w, &key(), old.clone(), LONG_AGO);
                let seen = Cell::new(0);
                let hook = |_: &str| {
                    assert_eq!(
                        note(&w),
                        Some(RunNote {
                            at: LONG_AGO,
                            cause: old.clone()
                        })
                    );
                    seen.set(seen.get() + 1);
                };
                let aws = Hooked {
                    inner: ScriptedAws::new(vec![]),
                    hook: &hook,
                };
                // Its last printed line comes after its last AWS call, and before its placing.
                let recorded = Cell::new(false);
                let say = |line: &str| {
                    if line.starts_with("Recorded the host") {
                        recorded.set(true);
                        assert_eq!(cause(&w), Some(old.clone()));
                    }
                };
                run_saying(&w, &key(), &aws, &HookedSay(&say)).unwrap();
                assert!(seen.get() > 0 && recorded.get());
                assert!(!agentspace_hosts::host_run_refused_path_keyed(&home(&w), &key()).exists());
                assert_eq!(
                    log_lines(&w),
                    [
                        "run begun",
                        "quick begun",
                        "start done",
                        "record done",
                        "place done placed=0",
                        "run done"
                    ]
                );
            }
        }

        /// A run whose success cannot be recorded, `success failed`, ended with no failure all the
        /// same: it leaves no note, and removes the one before. From its last write of the record on,
        /// no file can be made beside the registry, which only its placing, with no lease to place,
        /// does without.
        #[cfg(unix)]
        #[test]
        fn a_success_that_cannot_be_recorded_leaves_no_note() {
            use std::os::unix::fs::PermissionsExt;
            let w = quick_host("note-success-failed");
            let dir = home(&w).join(".agentspace");
            std::fs::write(dir.join("leases.lock"), "").unwrap();
            let mode = |mode| {
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            };
            let say = |line: &str| {
                if line.starts_with("Recorded the host") {
                    mode(0o500);
                }
            };
            let ran = run_saying(&w, &key(), &ScriptedAws::new(vec![]), &HookedSay(&say));
            mode(0o700);
            ran.unwrap();
            let lines = log_lines(&w);
            assert_eq!(lines.len(), 7, "{lines:?}");
            assert_eq!(lines[4], "place done placed=0");
            assert!(lines[5].starts_with("success failed reason="), "{lines:?}");
            assert_eq!(lines[6], "run done");
            assert_eq!(note(&w), None);
        }

        /// The leases a quick start finds once its host is ready, and the note it ends with: a
        /// placement that failed, for one lease or as a whole, leaves `place` and the run still
        /// succeeds; a lease left for the next run, or answered, alone removes the note before.
        #[test]
        fn a_failed_placement_leaves_place_and_a_lease_left_or_answered_none() {
            let valid = |leases| {
                agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap()
            };
            let mut holding = pending("m");
            holding.id = "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9002".to_string();
            holding.state = "ready".to_string();
            holding.expires_at = Some("2099-01-01T00:00:00Z".to_string());
            holding.ssh = Some(agentspace_state::Ssh {
                host_alias: "agentspace-example-8d41b6a2".to_string(),
                user: "ubuntu".to_string(),
            });
            let cases = [
                // The host is an `m`, and the throwaway home has nothing to issue a lease with.
                ("place failed lease=", valid(vec![pending("m")]), true),
                ("place failed reason=", b"{".to_vec(), true),
                ("place left lease=", valid(vec![pending("l")]), false),
                (
                    "place refused lease=",
                    valid(vec![holding, pending("l")]),
                    false,
                ),
            ];
            for (line, leases, fails) in cases {
                let w = quick_host("note-place");
                let path = home(&w).join(".agentspace").join("leases.json");
                let hook = |operation: &str| {
                    if operation == "describe-instances" {
                        std::fs::write(&path, &leases).unwrap();
                    }
                };
                let aws = Hooked {
                    inner: ScriptedAws::new(vec![]),
                    hook: &hook,
                };
                run(&w, &aws).unwrap();
                let lines = log_lines(&w);
                assert!(lines.iter().any(|l| l.starts_with(line)), "{lines:?}");
                assert_eq!(lines.last().unwrap(), "run done");
                if fails {
                    failed_for(&w, SetupCause::Place, line);
                } else {
                    assert_eq!(note(&w), None, "{line}");
                }
            }
        }

        /// A run that is killed leaves the note of the run before. The kill is a panic in the AWS
        /// stand-in, in the middle of the start step, which drops the run's lock as its end would.
        #[test]
        fn a_run_that_is_killed_leaves_the_note_before() {
            for quick in [true, false] {
                let w = if quick {
                    quick_host("note-killed")
                } else {
                    full_host("note-killed", HostState::Ready)
                };
                let hook = |operation: &str| {
                    assert!(operation != "describe-instances", "The run is killed here");
                };
                let aws = Hooked {
                    inner: sound(),
                    hook: &hook,
                };
                assert!(catch_unwind(AssertUnwindSafe(|| run(&w, &aws))).is_err());
                assert_eq!(
                    note(&w),
                    Some(RunNote {
                        at: LONG_AGO,
                        cause: SetupCause::Refused
                    })
                );
                assert!(attempt(&w) > LONG_AGO, "The run had begun");
            }
        }

        /// A note that is not older than the run's own start goes as the run begins, before its
        /// first AWS call, so that no reader takes it for this run's: one of the very second, and one
        /// from after it, once the clock has stepped back.
        #[test]
        fn a_note_not_older_than_the_runs_start_goes_as_the_run_begins() {
            /// What the first AWS call of a run found, for a note left at `now` plus `offset`; and
            /// the note's time less the run's start.
            fn first_look(offset: i64) -> (Option<RunNote>, i64) {
                let w = full_host("note-as-new", HostState::Ready);
                let at = agentspace_state::now() + offset;
                leave(&w, &key(), SetupCause::Refused, at);
                let seen = RefCell::new(Vec::new());
                let hook = |_: &str| seen.borrow_mut().push(note(&w));
                let aws = Hooked {
                    inner: no_start(),
                    hook: &hook,
                };
                run(&w, &aws).unwrap_err();
                failed_for(&w, SetupCause::Start, "The run's own");
                (seen.into_inner().remove(0), at - attempt(&w))
            }
            let (seen, ahead) = first_look(86_400);
            assert!(ahead > 0);
            assert_eq!(seen, None, "A note from the future");
            // The second MAY tick over between the note and the start, so a try whose note is older
            // than its run's start says nothing and is made again.
            for _ in 0..200 {
                let (seen, ahead) = first_look(0);
                if ahead == 0 {
                    assert_eq!(seen, None, "A note of the start's own second");
                    return;
                }
                assert!(seen.is_some(), "An older note stays");
            }
            panic!("No try began in the second its note was left");
        }

        /// A run that finds the lock held leaves no note, and leaves the one there as it was.
        #[test]
        fn a_held_lock_leaves_no_note() {
            for old in [None, Some(SetupCause::Deploy)] {
                let w = World::new("note-held");
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                if let Some(old) = old.clone() {
                    leave(&w, &key(), old, LONG_AGO);
                }
                let held = agentspace_hosts::try_run_lock(&home(&w), PROJECT)
                    .unwrap()
                    .unwrap();
                run(&w, &sound()).unwrap_err();
                drop(held);
                assert_eq!(
                    note(&w),
                    old.map(|cause| RunNote {
                        at: LONG_AGO,
                        cause
                    })
                );
                assert_eq!(
                    log_lines(&w),
                    ["run failed reason=A provisioning run for 'example' is already running."]
                );
            }
        }

        /// A lock that cannot be opened, here for a folder in its place, leaves `log`.
        #[test]
        fn a_lock_that_cannot_be_opened_leaves_log() {
            let w = full_host("note-lock", HostState::Ready);
            block(&agentspace_hosts::host_run_lock_path(&home(&w), PROJECT));
            let aws = sound();
            run(&w, &aws).unwrap_err();
            assert!(aws.calls().is_empty());
            assert_eq!(cause(&w), Some(SetupCause::Log));
            let lines = log_lines(&w);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(lines[0].starts_with("run failed reason=Cannot take "));
        }

        /// The failures before the log is open: how the home is spoiled, the host, and the cause.
        fn early_cases() -> [(&'static str, Spoil, HostKey, SetupCause); 4] {
            const OTHERS: &str =
                r#"{"version":0,"projects":[{"name":"another","approved":"2026-11-20"}]}"#;
            const ARM_ALONE: &str =
                r#"{"version":0,"projects":[{"name":"example","approved":"2026-11-20"}]}"#;
            fn list(w: &World, text: &str) {
                std::fs::write(agentspace_hosts::projects_path(&home(w)), text).unwrap();
            }
            [
                (
                    "The registry cannot be read",
                    |w| std::fs::write(agentspace_hosts::hosts_path(&home(w)), "not json").unwrap(),
                    key(),
                    SetupCause::Unreadable,
                ),
                (
                    "The project list cannot be read",
                    |w| list(w, "not json"),
                    key(),
                    SetupCause::Unreadable,
                ),
                (
                    "The project is not listed",
                    |w| list(w, OTHERS),
                    key(),
                    SetupCause::NotListed,
                ),
                (
                    "The platform is not approved",
                    |w| list(w, ARM_ALONE),
                    HostKey::new(PROJECT, "linux/amd64"),
                    SetupCause::NotApproved,
                ),
            ]
        }

        /// A failure at step 1 leaves its cause where the host's folder is there, makes no folder
        /// and no log where it is not, and writes nothing while another run holds the lock.
        #[test]
        fn a_step_1_failure_notes_only_in_a_folder_that_is_there_and_not_held() {
            for (what, spoil, key, want) in early_cases() {
                let world = || {
                    let mut w = World::new("note-early");
                    w.seed_registry(None, &[]);
                    spoil(&mut w);
                    w
                };
                let fails = |w: &World| {
                    let aws = ScriptedAws::new(vec![]);
                    run_saying(w, &key, &aws, &FakeSay::default()).unwrap_err();
                    assert!(aws.calls().is_empty(), "{what}");
                    let log = agentspace_hosts::host_log_path_keyed(&home(w), &key);
                    assert!(!log.exists(), "{what}: a log was made");
                };
                let read = |w: &World| agentspace_hosts::read_run_note(&home(w), &key);

                let w = world();
                fails(&w);
                assert!(
                    !agentspace_hosts::hosts_dir(&home(&w)).exists(),
                    "{what}: a folder was made"
                );

                // The folder is there, with no note, and then with an older run's.
                let w = world();
                std::fs::create_dir_all(folder(&w, &key)).unwrap();
                let begun = agentspace_state::now();
                fails(&w);
                let note = read(&w).unwrap_or_else(|| panic!("{what}: no note"));
                assert_eq!(note.cause, want, "{what}");
                assert!(note.at >= begun, "{what}");
                // In a home of its own: on Unix another test's child MAY hold a dropped lock until
                // it execs, and this failure tries the lock once.
                let w = world();
                leave(&w, &key, SetupCause::Place, LONG_AGO);
                fails(&w);
                assert_eq!(read(&w).map(|n| n.cause), Some(want), "{what}");

                // Another run holds the lock.
                let w = world();
                leave(&w, &key, SetupCause::Place, LONG_AGO);
                let held = agentspace_hosts::try_run_lock_keyed(&home(&w), &key)
                    .unwrap()
                    .unwrap();
                fails(&w);
                drop(held);
                let old = RunNote {
                    at: LONG_AGO,
                    cause: SetupCause::Place,
                };
                assert_eq!(read(&w), Some(old), "{what}, held");
            }
        }

        /// A log that cannot be opened, here for a folder in its place, leaves `log`, and nothing
        /// while another run holds the lock. Where the host's folder cannot be there at all, nothing
        /// is written.
        #[test]
        fn a_log_that_cannot_be_opened_leaves_log_unless_the_lock_is_held() {
            let spoiled = |name: &str| {
                let w = full_host(name, HostState::Ready);
                block(&agentspace_hosts::host_log_path(&home(&w), PROJECT));
                w
            };
            let w = spoiled("note-log");
            let f = run(&w, &sound()).unwrap_err();
            assert!(
                f.message
                    .starts_with("agentspace: Cannot open the provisioning log ")
            );
            assert_eq!(cause(&w), Some(SetupCause::Log));

            let w = spoiled("note-log-held");
            let held = agentspace_hosts::try_run_lock(&home(&w), PROJECT)
                .unwrap()
                .unwrap();
            run(&w, &sound()).unwrap_err();
            drop(held);
            assert_eq!(cause(&w), Some(SetupCause::Refused));

            let w = World::new("note-no-folder");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            let hosts = agentspace_hosts::hosts_dir(&home(&w));
            std::fs::write(&hosts, "A file where the hosts' folders go").unwrap();
            run(&w, &sound()).unwrap_err();
            assert!(hosts.is_file());
        }

        /// No path is made from a name that is not normalized or a platform there is none of, so
        /// neither leaves a note, though the project's own host has a folder.
        #[test]
        fn a_name_or_a_platform_no_host_can_have_leaves_no_note() {
            let w = full_host("note-no-path", HostState::Ready);
            for bad in [
                HostKey::linux_arm64("../example"),
                HostKey::new(PROJECT, "plan9/amd64"),
            ] {
                run_saying(&w, &bad, &sound(), &FakeSay::default()).unwrap_err();
            }
            let dirs = std::fs::read_dir(agentspace_hosts::hosts_dir(&home(&w))).unwrap();
            assert_eq!(dirs.count(), 1);
            let files = std::fs::read_dir(folder(&w, &key())).unwrap();
            assert_eq!(files.count(), 1, "The old note alone");
            assert_eq!(cause(&w), Some(SetupCause::Refused));
        }

        /// A note that cannot be written, or removed, here for a folder in its place, is one line of
        /// the log where the note would have been and changes nothing else of the run.
        #[test]
        fn a_note_that_cannot_be_written_or_removed_is_a_line_of_the_log_and_no_more() {
            let blocked = |w: &World| {
                let path = agentspace_hosts::host_run_refused_path_keyed(&home(w), &key());
                block(&path);
            };
            let w = full_host("note-stuck", HostState::Ready);
            blocked(&w);
            let f = run(&w, &no_start()).unwrap_err();
            assert_eq!(f.message, "agentspace: no such instance");
            let mut lines = log_lines(&w);
            lines.retain(|l| !l.starts_with("quick skipped "));
            assert_eq!(
                lines[..3],
                [
                    "run begun",
                    "deploy done",
                    "start failed reason=no such instance"
                ]
            );
            assert!(lines[3].starts_with("note failed reason="), "{lines:?}");
            assert_eq!(lines.len(), 4, "{lines:?}");

            let w = quick_host("note-stuck-quick");
            blocked(&w);
            run(&w, &ScriptedAws::new(vec![])).unwrap();
            let lines = log_lines(&w);
            assert_eq!(lines.len(), 7, "{lines:?}");
            assert_eq!(lines[4], "place done placed=0");
            assert!(lines[5].starts_with("note failed reason="), "{lines:?}");
            assert_eq!(lines[6], "run done");
        }
    }

    /// The tests of v0.09-T03-S02: the type a deploy records and the one a provisioning run finds,
    /// a host's sizing, and `deploy`'s lock (operator.md, deploy and provision step 4; D67, D68,
    /// D71; pins P5, P11, P22, P23, P24, P26, P30, P32, P34, P35 and P36).
    mod sized {
        use super::*;
        use crate::tests::free_within::{FREE_WITHIN, free_within};
        use std::ffi::OsString;

        /// What one AWS call found when it was made: the registry's text, and whether each lock
        /// was free to take.
        struct Seen {
            call: String,
            hosts: Option<String>,
            run_lock_free: bool,
            hosts_lock_free: bool,
            leases_lock_free: bool,
        }

        /// Records, at each AWS call, the registry's text and the state of the three locks, then
        /// answers as [`ScriptedAws`] does.
        struct Probe {
            inner: ScriptedAws,
            home: PathBuf,
            project: String,
            state_dir: PathBuf,
            seen: RefCell<Vec<Seen>>,
        }

        impl Probe {
            fn new(w: &World, project: &str, stacks: Vec<Result<Value, AwsError>>) -> Probe {
                Probe {
                    inner: ScriptedAws::new(stacks),
                    home: home(w),
                    project: project.to_string(),
                    state_dir: home(w).join(".agentspace"),
                    seen: RefCell::default(),
                }
            }

            fn calls(&self) -> Vec<String> {
                self.inner.calls()
            }

            /// What the first call to `service operation` found.
            fn at(&self, call: &str) -> Seen {
                let mut seen = self.seen.borrow_mut();
                let i = seen
                    .iter()
                    .position(|s| s.call == call)
                    .unwrap_or_else(|| panic!("No call {call}"));
                seen.remove(i)
            }
        }

        /// Whether `hosts.lock` is free, tried again for up to [`FREE_WITHIN`] before it says held
        /// (see [`free_within`]). The run's own lock, which MUST be held, is tried once.
        fn hosts_lock_comes_free(home: &Path) -> bool {
            free_within(FREE_WITHIN, || {
                agentspace_hosts::try_lock(home).is_ok_and(|l| l.is_some())
            })
        }

        impl Aws for Probe {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                let hosts = std::fs::read_to_string(agentspace_hosts::hosts_path(&self.home)).ok();
                let run_lock_free = agentspace_hosts::try_run_lock(&self.home, &self.project)
                    .is_ok_and(|l| l.is_some());
                let hosts_lock_free = hosts_lock_comes_free(&self.home);
                // This waits too, for up to its own 30 seconds, before it says held.
                let leases_lock_free = agentspace_state::lock(&self.state_dir).is_ok();
                self.seen.borrow_mut().push(Seen {
                    call: format!("{} {}", call.service, call.operation),
                    hosts,
                    run_lock_free,
                    hosts_lock_free,
                    leases_lock_free,
                });
                self.inner.call(call)
            }
        }

        fn typed(t: &str) -> Value {
            json!([{"ParameterKey": "InstanceType", "ParameterValue": t}])
        }

        fn answer_with(parameters: Value) -> Result<Value, AwsError> {
            Ok(json!({"Stacks": [{
                "Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}],
                "Parameters": parameters
            }]}))
        }

        fn set_type(w: &World, project: &str, t: Option<&str>) {
            agentspace_hosts::set_instance_type(&home(w), project, t).unwrap();
        }

        fn registry_text(w: &World) -> Option<String> {
            std::fs::read_to_string(agentspace_hosts::hosts_path(&home(w))).ok()
        }

        /// The `deploy` entry, with the pinned seams.
        fn person(
            w: &World,
            aws: &dyn Aws,
            remote: &dyn Remote,
            project: &str,
            instance_type: Option<&str>,
        ) -> Result<(), Failure> {
            w.run(|seams| {
                crate::deploy_target_sized_using(
                    &w.ctx,
                    &CaEnv::default(),
                    project,
                    instance_type,
                    &FakeSay::default(),
                    aws,
                    remote,
                    seams,
                )
            })
        }

        /// [`person`], whose stack is deployed and recorded and whose sync then gets as far as its first
        /// connection: this world has no ssh to start, and the library's test process starts no program
        /// (D162 R2). `tests/deploy_records_type.rs` has the whole deploy, over a stand-in ssh.
        #[cfg(windows)]
        fn person_up_to_the_connection(w: &World, aws: &dyn Aws, instance_type: Option<&str>) {
            let failed = person(w, aws, &FakeRemote::default(), "swimcoach", instance_type);
            let message = failed.unwrap_err().message;
            assert!(
                message.ends_with("ssh.exe is missing; install the Windows OpenSSH client."),
                "{message}"
            );
        }

        fn deploy_call(calls: &[String]) -> String {
            calls
                .iter()
                .find(|c| c.starts_with("cloudformation deploy"))
                .cloned()
                .expect("A cloudformation deploy call")
        }

        // ---- Step 4: the removal before the deploy ----

        #[test]
        fn a_deploy_with_a_type_removes_the_record_type_before_the_stack_changes() {
            let w = with_ca(World::new("sized-remove").with_deploy_files());
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            // The stack reports a type other than the one asked for: the record takes the stack's.
            let aws = Probe::new(
                &w,
                PROJECT,
                vec![status("UPDATE_COMPLETE"), answer_with(typed("m9g.xlarge"))],
            );
            w.run(|seams| {
                crate::deploy::host_stack(
                    &w.ctx,
                    &CaEnv::default(),
                    PROJECT,
                    Some("m9g.2xlarge"),
                    &FakeSay::default(),
                    &aws,
                    seams,
                )
            })
            .unwrap();
            let at_deploy = aws.at("cloudformation deploy");
            let text = at_deploy.hosts.unwrap();
            assert!(!text.contains("instance_type"), "{text}");
            let calls = aws.calls();
            assert!(calls[calls.len() - 3].starts_with("cloudformation describe-stacks"));
            assert_eq!(calls[calls.len() - 1], TAGGED);
            let r = record(&w, PROJECT);
            assert_eq!(r.instance_type.as_deref(), Some("m9g.xlarge"));
            assert_eq!(r.instance_id.as_deref(), Some(ID));
            assert_eq!(r.state, HostState::Ready);
        }

        #[test]
        fn a_deploy_with_the_type_the_record_already_holds_removes_it_all_the_same() {
            let w = World::new("sized-same");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.2xlarge"));
            let aws = Probe::new(
                &w,
                PROJECT,
                vec![status("UPDATE_COMPLETE"), answer_with(typed("m9g.2xlarge"))],
            );
            host_stack_with(&w, &aws, Some("m9g.2xlarge")).unwrap();
            assert!(
                !aws.at("cloudformation deploy")
                    .hosts
                    .unwrap()
                    .contains("instance_type")
            );
        }

        fn host_stack_with(
            w: &World,
            aws: &dyn Aws,
            instance_type: Option<&str>,
        ) -> Result<String, Failure> {
            w.run(|seams| {
                crate::deploy::host_stack(
                    &w.ctx,
                    &CaEnv::default(),
                    PROJECT,
                    instance_type,
                    &FakeSay::default(),
                    aws,
                    seams,
                )
            })
        }

        #[test]
        fn a_deploy_without_a_type_writes_nothing_before_the_stack_and_keeps_the_type_if_it_fails()
        {
            let w = World::new("sized-keep");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let before = registry_text(&w).unwrap();
            let mut aws = Probe::new(&w, PROJECT, vec![status("UPDATE_COMPLETE")]);
            aws.inner.deploy = Err(AwsError::Failed("failed".into()));
            let f = host_stack_with(&w, &aws, None).unwrap_err();
            assert_eq!(
                f.message,
                "agentspace: Stack deploy failed; see the stack events in the console."
            );
            assert_eq!(aws.at("cloudformation deploy").hosts.unwrap(), before);
            // A failed deploy that asked for no change kept the type (pin P30).
            assert_eq!(
                record(&w, PROJECT).instance_type.as_deref(),
                Some("m9g.large")
            );
            assert_eq!(registry_text(&w).unwrap(), before);
        }

        #[test]
        fn a_deploy_with_a_type_that_fails_leaves_the_record_with_none() {
            let w = World::new("sized-fail");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let mut aws = Probe::new(&w, PROJECT, vec![status("UPDATE_COMPLETE")]);
            aws.inner.deploy = Err(AwsError::Failed("failed".into()));
            host_stack_with(&w, &aws, Some("m9g.2xlarge")).unwrap_err();
            assert_eq!(record(&w, PROJECT).instance_type, None);
        }

        #[cfg(windows)]
        #[test]
        fn a_record_holds_no_type_when_the_stack_changes_and_a_plain_deploy_keeps_it() {
            // With -InstanceType: swimcoach's record, with no type, is on disk when the stack
            // changes (pins P11 and P31; D128).
            let w = World::new("sized-seed").with_deploy_files();
            let aws = Probe::new(&w, "swimcoach", vec![]);
            person_up_to_the_connection(&w, &aws, Some("m9g.2xlarge"));
            let text = aws.at("cloudformation deploy").hosts.unwrap();
            assert!(text.contains("\"project\":\"swimcoach\""), "{text}");
            assert!(!text.contains("instance_type"), "{text}");
            // Without it: the registry is not changed before the stack's deploy.
            let w = World::new("sized-seed-plain").with_deploy_files();
            let before = registry_text(&w);
            let aws = Probe::new(&w, "swimcoach", vec![]);
            person_up_to_the_connection(&w, &aws, None);
            assert_eq!(aws.at("cloudformation deploy").hosts, before);
            // After a successful deploy the record holds what EC2 reports, with the ID.
            let r = record(&w, "swimcoach");
            assert_eq!(r.instance_type.as_deref(), Some(STACK_TYPE));
            assert_eq!(r.instance_id.as_deref(), Some(ID));
        }

        // ---- Step 5: the one read ----

        #[test]
        fn a_persons_deploy_can_sync_by_id_before_ec2_reports_the_machine() {
            let w = World::new("delayed-ec2");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = Ok(json!({"Reservations": []}));
            host_stack_with(&w, &aws, None).unwrap();
            let r = record(&w, PROJECT);
            assert_eq!(r.instance_id.as_deref(), Some(ID));
            assert_eq!(r.instance_type, None);
            assert_eq!(aws.calls().last().unwrap(), TAGGED);
        }

        #[test]
        fn a_deploy_takes_the_id_from_the_stack_and_the_type_from_ec2() {
            let w = World::new("sized-one-read");
            w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
            let aws = ScriptedAws::new(vec![
                status("CREATE_COMPLETE"),
                answer_with(json!([
                    {"ParameterKey": "RootVolumeGiB", "ParameterValue": "8"},
                    {"ParameterKey": "InstanceType", "ParameterValue": "m9g.4xlarge"}
                ])),
            ]);
            host_stack_with(&w, &aws, None).unwrap();
            let describes = aws
                .calls()
                .iter()
                .filter(|c| c.starts_with("cloudformation describe-stacks"))
                .count();
            // One for the existence check, one for the read-back that gives both values.
            assert_eq!(describes, 2);
            let r = record(&w, PROJECT);
            assert_eq!(r.instance_type.as_deref(), Some(STACK_TYPE));
            assert_eq!(r.instance_id.as_deref(), Some(ID));
            assert_eq!(r.state, HostState::Creating, "Deploy never sets a state");
        }

        #[test]
        fn a_stack_without_a_usable_instance_type_fails_the_deploy_and_leaves_none() {
            let bad = [
                json!([]),
                json!([{"ParameterKey": "RootVolumeGiB", "ParameterValue": "8"}]),
                json!([{"ParameterKey": "InstanceType"}]),
                json!([{"ParameterKey": "InstanceType", "ParameterValue": 4}]),
                json!([{"ParameterKey": "InstanceType", "ParameterValue": "M9G.xlarge"}]),
                json!([{"ParameterKey": "InstanceType", "ParameterValue": "m9g.xlarge\n"}]),
                json!([{"ParameterKey": "InstanceType", "ParameterValue": "m9g"}]),
                json!([
                    {"ParameterKey": "InstanceType", "ParameterValue": "m9g.xlarge"},
                    {"ParameterKey": "InstanceType", "ParameterValue": "m9g.xlarge"}
                ]),
            ];
            for parameters in bad {
                let w = World::new("sized-bad-type");
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                set_type(&w, PROJECT, Some("m9g.large"));
                let aws =
                    ScriptedAws::new(vec![status("UPDATE_COMPLETE"), answer_with(parameters)]);
                let f = host_stack_with(&w, &aws, None).unwrap_err();
                assert_eq!(
                    f.message,
                    format!("agentspace: Stack '{STACK}' has no InstanceType parameter.")
                );
                // The instance ID it read is written alone; the type is gone.
                let r = record(&w, PROJECT);
                assert_eq!(r.instance_id.as_deref(), Some(ID));
                assert_eq!(r.instance_type, None);
            }
            // The answer holds no Parameters at all.
            let w = World::new("sized-no-parameters");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs_alone()]);
            host_stack_with(&w, &aws, None).unwrap_err();
            assert_eq!(record(&w, PROJECT).instance_type, None);
        }

        fn outputs_alone() -> Result<Value, AwsError> {
            Ok(json!({"Stacks": [{"Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}]}]}))
        }

        #[test]
        fn a_deploy_that_cannot_read_the_type_does_not_go_on_to_sync() {
            let w = World::new("sized-no-sync").with_deploy_files();
            // The existence check finds swimcoach's stack; the read-back gives no type.
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
            *aws.inner.stack.borrow_mut() =
                json!({"Stacks": [{"Outputs": [{"OutputKey": "InstanceId", "OutputValue": ID}]}]});
            let remote = FakeRemote::default();
            let f = person(&w, &aws, &remote, "swimcoach", None).unwrap_err();
            assert_eq!(
                f.message,
                "agentspace: Stack 'agentspace-host-swimcoach' has no InstanceType parameter."
            );
            assert!(remote.lines().is_empty());
            assert!(w.pushed.borrow().is_empty());
            let r = record(&w, "swimcoach");
            assert_eq!(
                (r.instance_id.as_deref(), r.instance_type),
                (Some(ID), None)
            );
        }

        #[test]
        fn a_describe_stacks_that_fails_after_the_deploy_leaves_neither_value() {
            let w = World::new("sized-describe-fails");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), Err(AwsError::SignIn)]);
            assert_eq!(
                host_stack_with(&w, &aws, None).unwrap_err().message,
                SIGN_IN_MESSAGE
            );
            let r = record(&w, PROJECT);
            assert_eq!((r.instance_id, r.instance_type), (None, None));
        }

        #[test]
        fn a_stack_with_no_instance_id_output_writes_neither_value() {
            let w = World::new("sized-no-id");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let aws = ScriptedAws::new(vec![
                status("UPDATE_COMPLETE"),
                Ok(json!({"Stacks": [{"Outputs": [], "Parameters": typed("m9g.xlarge")}]})),
            ]);
            assert_eq!(
                host_stack_with(&w, &aws, None).unwrap_err().message,
                format!("agentspace: Stack '{STACK}' has no InstanceId output.")
            );
            let r = record(&w, PROJECT);
            assert_eq!((r.instance_id, r.instance_type), (None, None));
        }

        #[test]
        fn the_instance_type_form_is_the_registrys() {
            for ok in ["m9g.xlarge", "m9g.2xlarge", "c7g.metal-48xl", "0a.0b"] {
                assert!(crate::deploy::is_instance_type(ok), "{ok}");
            }
            let long = format!("a.{}", "b".repeat(63));
            for bad in [
                "",
                "m9g",
                ".xlarge",
                "m9g.",
                "M9g.xlarge",
                "m9g.xlarge\n",
                "m9g..xlarge",
                "m9g.x.large",
                "-m9g.xlarge",
                "m9g.-xlarge",
                "m9g xlarge",
                "m9g_x.large",
                long.as_str(),
            ] {
                assert!(!crate::deploy::is_instance_type(bad), "{bad:?}");
            }
            assert!(crate::deploy::is_instance_type(&format!(
                "a.{}",
                "b".repeat(62)
            )));
        }

        // ---- A person's deploy: the lock ----

        #[test]
        fn a_held_lock_refuses_every_deploy_before_anything_is_done() {
            let cases: [(&str, &str); 3] = [
                ("swimcoach", "swimcoach"),
                ("swimcoach", "swimcoach"),
                (PROJECT, PROJECT),
            ];
            for (target, project) in cases {
                for instance_type in [None, Some("m9g.2xlarge")] {
                    let w = World::new("sized-refused").with_deploy_files();
                    w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                    set_type(&w, project, Some("m9g.large"));
                    let before = registry_text(&w).unwrap();
                    let held = agentspace_hosts::try_run_lock(&home(&w), project)
                        .unwrap()
                        .unwrap();
                    let aws = ScriptedAws::new(vec![]);
                    let remote = FakeRemote::default();
                    let f = person(&w, &aws, &remote, target, instance_type).unwrap_err();
                    assert_eq!(
                        f.message,
                        format!(
                            "agentspace: A provisioning run or deploy for '{project}' is already running; the deploy did not run."
                        )
                    );
                    assert!(aws.calls().is_empty() && remote.lines().is_empty());
                    assert_eq!(registry_text(&w).unwrap(), before);
                    assert!(!w.operator_root().exists(), "No operator folder is made");
                    assert!(
                        !agentspace_hosts::host_log_path(&home(&w), project).exists(),
                        "The log is the run's alone"
                    );
                    drop(held);
                }
            }
        }

        #[test]
        fn the_lock_comes_before_the_public_key_and_after_the_hosts_lookup() {
            // No id_ed25519.pub in this home: a held lock is reported before the missing key.
            let w = World::new("sized-lock-order");
            hold_swimcoach(w.home());
            let held = agentspace_hosts::try_run_lock(&home(&w), "swimcoach")
                .unwrap()
                .unwrap();
            let aws = ScriptedAws::new(vec![]);
            let f = person(&w, &aws, &FakeRemote::default(), "swimcoach", None).unwrap_err();
            assert!(
                f.message
                    .contains("is already running; the deploy did not run.")
            );
            drop(held);
            // A project with no record is reported first, and makes no lock.
            let f = person(&w, &aws, &FakeRemote::default(), "nothing", None).unwrap_err();
            assert_eq!(
                f.message,
                "agentspace: Project 'nothing' has no host; provision -Host nothing makes one."
            );
            assert!(!agentspace_hosts::host_run_lock_path(&home(&w), "nothing").exists());
            // A registry that is not valid is reported before the lock too.
            std::fs::write(agentspace_hosts::hosts_path(&home(&w)), "not json").unwrap();
            let f = person(&w, &aws, &FakeRemote::default(), "swimcoach", None).unwrap_err();
            assert!(f.message.starts_with("agentspace: The host registry "));
            assert!(aws.calls().is_empty());
        }

        #[test]
        fn a_lock_that_cannot_be_opened_is_not_a_free_lock() {
            let w = World::new("sized-lock-folder").with_deploy_files();
            let path = agentspace_hosts::host_run_lock_path(&home(&w), "swimcoach");
            std::fs::create_dir_all(&path).unwrap();
            let aws = ScriptedAws::new(vec![]);
            let f = person(&w, &aws, &FakeRemote::default(), "swimcoach", None).unwrap_err();
            assert!(
                f.message
                    .starts_with(&format!("agentspace: Cannot take {}: ", path.display()))
                    && f.message.ends_with('.')
                    && !f.message.contains("os error"),
                "{}",
                f.message
            );
            assert!(aws.calls().is_empty());
        }

        /// Its sync's own calls to AWS are among them. That the lock is held at every ssh too is shown in
        /// `tests/deploy_records_type.rs`, whose test process may start one.
        #[cfg(windows)]
        #[test]
        fn a_deploy_holds_its_lock_through_every_aws_call_and_its_syncs_and_frees_it_at_the_end() {
            let w = World::new("sized-lock-life").with_deploy_files();
            let aws = Probe::new(&w, "swimcoach", vec![]);
            person_up_to_the_connection(&w, &aws, Some("m9g.2xlarge"));
            let is_syncs = |s: &Seen| s.call == "ec2 describe-instances";
            assert!(aws.seen.borrow().iter().any(is_syncs));
            assert!(
                aws.seen.borrow().iter().all(|s| !s.run_lock_free),
                "Held at every AWS call"
            );
            // The registry's lock is never held across an AWS call.
            assert!(aws.seen.borrow().iter().all(|s| s.hosts_lock_free));
            // Free once the deploy has ended.
            assert!(
                agentspace_hosts::try_run_lock(&home(&w), "swimcoach")
                    .unwrap()
                    .is_some()
            );
        }

        // ---- A provisioning run: the type it finds ----

        const EC2: &str = "ec2";
        const LIVE: &str = "2099-01-01T00:00:00Z";
        const EXPIRED: &str = "2000-01-01T00:00:00Z";

        fn lease(
            n: u32,
            project: &str,
            state: &str,
            size: &str,
            driver: Option<&str>,
            expires_at: Option<&str>,
        ) -> agentspace_state::Record {
            let ready = state == "ready";
            agentspace_state::Record {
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
                id: format!("8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f90{n:02x}"),
                project: project.to_string(),
                state: state.to_string(),
                platform: "linux/arm64".to_string(),
                host: None,
                profile: "agent-linux".to_string(),
                size: size.to_string(),
                ttl_seconds: 3600,
                created_at: "2026-11-23T10:00:00Z".to_string(),
                expires_at: expires_at.map(str::to_string),
                released_at: (state == "released").then(|| "2026-11-23T11:00:00Z".to_string()),
                ssh: ready.then(|| agentspace_state::Ssh {
                    host_alias: "agentspace-example-0a1b2c3d".to_string(),
                    user: "agent".to_string(),
                }),
                reasons: (state == "unsatisfiable").then(|| {
                    vec![agentspace_state::Reason {
                        code: "no_capacity".to_string(),
                        message: "No capacity.".to_string(),
                    }]
                }),
                driver: driver.map(str::to_string),
            }
        }

        fn pending(n: u32, project: &str, size: &str) -> agentspace_state::Record {
            lease(n, project, "pending", size, Some(EC2), None)
        }

        fn write_leases(dir: &Path, leases: Vec<agentspace_state::Record>) {
            std::fs::create_dir_all(dir).unwrap();
            let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases })
                .expect("Valid leases");
            std::fs::write(dir.join("leases.json"), bytes).unwrap();
        }

        fn no_env(_: &str) -> Option<OsString> {
            None
        }

        /// A run that stops at its start step, after its deploy step.
        fn run_to_start(
            w: &World,
            project: &str,
            aws: &dyn Aws,
            env: &dyn Fn(&str) -> Option<OsString>,
        ) -> Result<(), Failure> {
            w.run(|seams| {
                crate::provision::run(
                    &w.ctx,
                    &CaEnv::default(),
                    project,
                    &FakeSay::default(),
                    aws,
                    &FakeRemote::default(),
                    seams,
                    env,
                )
            })
        }

        /// A `ready` host of `example` that holds `m9g.large`, whose stack exists, and whose AWS
        /// stops the run at its start step.
        fn ready_host(name: &str) -> (World, ScriptedAws) {
            let w = World::new(name);
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
            *aws.inner.describe.borrow_mut() = Err(AwsError::Failed("stop here".into()));
            (w, aws)
        }

        fn deploy_log(w: &World) -> String {
            log_lines(w)
                .into_iter()
                .find(|l| l.starts_with("deploy "))
                .expect("A deploy line")
        }

        /// A `pending` lease of `PROJECT` of `size` that asks for `gib` GiB of memory.
        fn asking(n: u32, size: &str, gib: u32) -> agentspace_state::Record {
            agentspace_state::Record {
                memory_gib: Some(gib),
                ..pending(n, PROJECT, size)
            }
        }

        /// A run's update passes its type alone, or nothing, and no `RootVolumeGiB` (D132, pin P2).
        /// (plant ds03-update-default)
        #[test]
        fn a_run_gives_its_deploy_the_type_of_the_largest_pending_size() {
            let cases: Vec<(Vec<agentspace_state::Record>, Option<&str>)> = vec![
                (
                    vec![pending(1, PROJECT, "s"), pending(2, PROJECT, "l")],
                    Some("c9g.2xlarge"),
                ),
                (vec![pending(1, PROJECT, "m")], Some("c9g.xlarge")),
                (vec![pending(1, PROJECT, "2xl")], Some("c9g.8xlarge")),
                (
                    vec![pending(1, PROJECT, "xl"), pending(2, PROJECT, "2xl")],
                    Some("c9g.8xlarge"),
                ),
                (vec![pending(1, PROJECT, "4xl")], Some("c9g.16xlarge")),
                (
                    vec![pending(1, PROJECT, "4xl"), pending(2, PROJECT, "2xl")],
                    Some("c9g.16xlarge"),
                ),
                (vec![pending(1, PROJECT, "xxl")], None),
                (
                    vec![
                        lease(1, PROJECT, "pending", "l", Some("other"), None),
                        lease(2, PROJECT, "pending", "l", None, None),
                    ],
                    None,
                ),
                (vec![pending(1, "elsewhere", "xl")], None),
                // The memory a lease asks for counts (D217 M2), and more than its size can have is no run's.
                (vec![asking(1, "m", 16)], Some("m9g.xlarge")),
                (
                    vec![asking(1, "m", 32), pending(2, PROJECT, "l")],
                    Some("m9g.2xlarge"),
                ),
                (vec![asking(1, "m", 33)], None),
                (
                    vec![
                        lease(1, PROJECT, "released", "xl", Some(EC2), None),
                        lease(2, PROJECT, "unsatisfiable", "xl", Some(EC2), None),
                    ],
                    None,
                ),
                // An expired `ready` record holds nothing (pin P2(a)), so the type is given.
                (
                    vec![
                        lease(1, PROJECT, "ready", "m", Some(EC2), Some(EXPIRED)),
                        pending(2, PROJECT, "l"),
                    ],
                    Some("c9g.2xlarge"),
                ),
                (vec![], None),
            ];
            for (leases, want) in cases {
                let (w, aws) = ready_host("run-type");
                write_leases(&home(&w).join(".agentspace"), leases);
                run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
                let call = deploy_call(&aws.calls());
                match want {
                    Some(t) => {
                        assert!(
                            call.ends_with(&format!(
                                "--tags | project={STACK} | --parameter-overrides | InstanceType={t}"
                            )),
                            "{call}"
                        );
                        assert_eq!(deploy_log(&w), format!("deploy done type={t}"));
                    }
                    None => {
                        assert!(
                            call.ends_with(&format!("--tags | project={STACK}")),
                            "{call}"
                        );
                        assert_eq!(deploy_log(&w), "deploy done");
                    }
                }
                // The EC2 read failed. The stack alone cannot give the record a type.
                assert_eq!(record(&w, PROJECT).instance_type.as_deref(), None);
            }
        }

        #[test]
        fn a_run_with_no_lease_state_file_passes_no_type_and_goes_on() {
            let (w, aws) = ready_host("run-no-file");
            assert!(!home(&w).join(".agentspace").join("leases.json").exists());
            let f = run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            assert_eq!(f.message, "agentspace: stop here");
            assert!(!deploy_call(&aws.calls()).contains("InstanceType"));
            assert_eq!(deploy_log(&w), "deploy done");
        }

        #[test]
        fn a_live_ready_lease_holds_the_size_and_the_deploy_still_records_the_type() {
            let (w, aws) = ready_host("run-held");
            write_leases(
                &home(&w).join(".agentspace"),
                vec![
                    lease(1, PROJECT, "ready", "m", Some(EC2), Some(LIVE)),
                    pending(2, PROJECT, "l"),
                ],
            );
            run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            let call = deploy_call(&aws.calls());
            assert!(!call.contains("InstanceType"), "{call}");
            assert_eq!(deploy_log(&w), "deploy done");
            assert_eq!(record(&w, PROJECT).instance_type.as_deref(), None);
            // Another project's live lease holds nothing of this host.
            let (w, aws) = ready_host("run-held-elsewhere");
            write_leases(
                &home(&w).join(".agentspace"),
                vec![
                    lease(1, "elsewhere", "ready", "m", Some(EC2), Some(LIVE)),
                    pending(2, PROJECT, "l"),
                ],
            );
            run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            assert!(deploy_call(&aws.calls()).ends_with("InstanceType=c9g.2xlarge"));
        }

        #[test]
        fn a_run_removes_the_type_and_frees_its_locks_before_its_first_aws_call() {
            for leases in [vec![pending(1, PROJECT, "l")], vec![]] {
                let w = World::new("run-order");
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                set_type(&w, PROJECT, Some("m9g.large"));
                write_leases(&home(&w).join(".agentspace"), leases);
                let aws = Probe::new(&w, PROJECT, vec![status("UPDATE_COMPLETE"), outputs()]);
                *aws.inner.inner.describe.borrow_mut() = Err(AwsError::Failed("stop".into()));
                run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
                let seen = aws.seen.borrow();
                let first = &seen[0];
                assert!(first.call.starts_with("cloudformation describe-stacks"));
                let text = first.hosts.as_deref().unwrap();
                assert!(!text.contains("instance_type"), "{text}");
                assert!(first.hosts_lock_free && first.leases_lock_free);
                assert!(
                    !first.run_lock_free,
                    "The run's own lock is held throughout"
                );
                assert!(
                    seen.iter()
                        .all(|s| s.hosts_lock_free && s.leases_lock_free && !s.run_lock_free)
                );
            }
        }

        #[test]
        fn a_run_reads_the_state_folder_its_environment_names_and_locks_there() {
            let (w, aws) = ready_host("run-state-dir");
            let state = w.dir.path().join("elsewhere").join("state");
            write_leases(&state, vec![pending(1, PROJECT, "xl")]);
            // The home's own folder holds a different answer, which must not be read.
            write_leases(
                &home(&w).join(".agentspace"),
                vec![pending(1, PROJECT, "s")],
            );
            let value = state.clone().into_os_string();
            let env = move |name: &str| (name == "AGENTSPACE_STATE_DIR").then(|| value.clone());
            run_to_start(&w, PROJECT, &aws, &env).unwrap_err();
            assert!(deploy_call(&aws.calls()).ends_with("InstanceType=c9g.4xlarge"));
            assert!(state.join("leases.lock").is_file());
        }

        #[test]
        fn a_run_of_swimcoach_finds_its_own_leases_and_ignores_the_files_type() {
            let w = World::new("run-swimcoach").with_deploy_files();
            std::fs::write(
                w.home().join(".agentspace").join("stack-parameters.json"),
                r#"{"version":0,"parameters":{"VpcId":"VPC_X","InstanceType":"m9g.4xlarge","SubnetId":"SUBNET_Y"}}"#,
            )
            .unwrap();
            write_leases(
                &home(&w).join(".agentspace"),
                vec![pending(1, "swimcoach", "l"), pending(2, PROJECT, "xl")],
            );
            let aws = ScriptedAws::new(vec![]);
            *aws.inner.describe.borrow_mut() = Err(AwsError::Failed("stop here".into()));
            run_to_start(&w, "swimcoach", &aws, &no_env).unwrap_err();
            let call = deploy_call(&aws.calls());
            // swimcoach's stack exists, so its lease's type is the one override (D128).
            assert!(
                call.ends_with("| --parameter-overrides | InstanceType=c9g.2xlarge"),
                "{call}"
            );
            assert!(!call.contains("m9g.4xlarge"));
            let lines = log_lines_of(&w, &agentspace_hosts::HostKey::linux_arm64("swimcoach"));
            assert!(
                lines.contains(&"deploy done type=c9g.2xlarge".to_string()),
                "{lines:?}"
            );
        }

        #[test]
        fn a_failed_deploy_step_logs_what_it_was_asked_for_and_leaves_no_type() {
            for (leases, field) in [
                (vec![pending(1, PROJECT, "l")], " type=c9g.2xlarge"),
                (vec![], ""),
            ] {
                let w = World::new("run-failed");
                w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
                set_type(&w, PROJECT, Some("m9g.large"));
                write_leases(&home(&w).join(".agentspace"), leases);
                let mut aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE")]);
                aws.deploy = Err(AwsError::Failed("failed".into()));
                let f = run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
                let message = "Stack deploy failed; see the stack events in the console.";
                assert_eq!(f.message, format!("agentspace: {message}"));
                assert_eq!(
                    deploy_log(&w),
                    format!("deploy failed{field} reason={message}")
                );
                // A `ready` host stays `ready`, and the record is left with no type (pin P30).
                let r = record(&w, PROJECT);
                assert_eq!((r.state, r.instance_type), (HostState::Ready, None));
            }
        }

        #[test]
        fn a_lease_state_file_that_is_not_valid_fails_the_deploy_step_before_any_aws_call() {
            for (state, want) in [
                (HostState::Ready, HostState::Ready),
                (HostState::Creating, HostState::Failed),
            ] {
                let w = World::new("run-bad-leases");
                w.seed_registry(None, &[(PROJECT, state)]);
                set_type(&w, PROJECT, Some("m9g.large"));
                let dir = home(&w).join(".agentspace");
                std::fs::write(dir.join("leases.json"), "not json").unwrap();
                let aws = ScriptedAws::new(vec![]);
                let f = run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
                let prefix = format!(
                    "agentspace: The lease state file {} cannot be read: ",
                    dir.join("leases.json").display()
                );
                assert!(
                    f.message.starts_with(&prefix) && f.message.ends_with('.'),
                    "{}",
                    f.message
                );
                assert!(aws.calls().is_empty());
                // The type was removed before the file was read, and no `type` field is logged.
                let r = record(&w, PROJECT);
                assert_eq!((r.state, r.instance_type), (want, None));
                assert_eq!(
                    deploy_log(&w),
                    format!(
                        "deploy failed reason={}",
                        f.message.strip_prefix("agentspace: ").unwrap()
                    )
                );
            }
        }

        #[test]
        fn a_lease_state_file_with_two_records_of_one_id_fails_the_deploy_step() {
            let (w, aws) = ready_host("run-repeat-id");
            let dir = home(&w).join(".agentspace");
            write_leases(&dir, vec![pending(1, PROJECT, "l")]);
            let text = std::fs::read_to_string(dir.join("leases.json")).unwrap();
            let record = text
                .trim_end()
                .strip_prefix("{\"version\":0,\"leases\":[")
                .and_then(|t| t.strip_suffix("]}"))
                .unwrap()
                .to_string();
            std::fs::write(
                dir.join("leases.json"),
                format!("{{\"version\":0,\"leases\":[{record},{record}]}}"),
            )
            .unwrap();
            let f = run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            assert!(
                f.message.starts_with("agentspace: The lease state file ")
                    && f.message.contains(" cannot be read: ")
            );
            assert!(aws.calls().is_empty());
        }

        #[test]
        fn a_lease_state_lock_that_cannot_be_opened_fails_the_step_and_keeps_the_type() {
            let (w, aws) = ready_host("run-lease-lock-folder");
            let dir = home(&w).join(".agentspace");
            std::fs::create_dir_all(dir.join("leases.lock")).unwrap();
            let f = run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            let prefix = format!(
                "agentspace: Cannot take {}: ",
                dir.join("leases.lock").display()
            );
            assert!(
                f.message.starts_with(&prefix) && f.message.ends_with('.'),
                "{}",
                f.message
            );
            assert!(aws.calls().is_empty());
            // Nothing was written: the record keeps its type, and the host stays `ready`.
            let r = record(&w, PROJECT);
            assert_eq!(
                (r.state, r.instance_type.as_deref()),
                (HostState::Ready, Some("m9g.large"))
            );
            assert_eq!(
                deploy_log(&w),
                format!(
                    "deploy failed reason={}",
                    f.message.strip_prefix("agentspace: ").unwrap()
                )
            );
        }

        /// A lock held for the whole 30 seconds: this test takes that long.
        #[test]
        fn a_lease_state_lock_held_past_its_wait_fails_the_step_and_keeps_the_type() {
            let w = World::new("run-lease-lock-busy");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let dir = home(&w).join(".agentspace");
            let held = agentspace_state::lock(&dir).unwrap();
            let f = crate::provision::find_type(&w.ctx, &no_env, &home(&w), PROJECT).unwrap_err();
            drop(held);
            assert_eq!(
                f.message,
                format!(
                    "agentspace: The lease state lock {} is held by another program; try again.",
                    dir.join("leases.lock").display()
                )
            );
            assert_eq!(
                record(&w, PROJECT).instance_type.as_deref(),
                Some("m9g.large")
            );
        }

        /// A lock held for the whole 30 seconds: this test takes that long.
        #[test]
        fn a_registry_lock_held_past_its_wait_fails_the_step_before_any_removal() {
            let w = World::new("run-hosts-lock-busy");
            w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
            set_type(&w, PROJECT, Some("m9g.large"));
            let before = registry_text(&w).unwrap();
            let held = agentspace_hosts::lock(&home(&w)).unwrap();
            let f = crate::provision::find_type(&w.ctx, &no_env, &home(&w), PROJECT).unwrap_err();
            drop(held);
            assert_eq!(
                f.message,
                format!(
                    "agentspace: The host registry's lock {} is held by another program; try again.",
                    agentspace_hosts::hosts_lock_path(&home(&w)).display()
                )
            );
            assert_eq!(registry_text(&w).unwrap(), before);
            // The lease state lock was let go with the step's failure.
            assert!(agentspace_state::lock(&home(&w).join(".agentspace")).is_ok());
        }

        #[test]
        fn a_run_never_takes_the_provision_lock_a_second_time() {
            // The run holds its own lock; its deploy step runs under it and does not try it.
            let (w, aws) = ready_host("run-own-lock");
            run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            let text = log_lines(&w);
            assert!(
                text.iter().any(|l| l.starts_with("deploy done")),
                "{text:?}"
            );
        }

        // ---- The decision itself ----

        #[test]
        fn a_live_ready_lease_of_the_project_decides_no_type_whatever_it_is() {
            let now = agentspace_state::parse_time("2026-11-23T12:00:00Z").unwrap();
            let live = lease(1, PROJECT, "ready", "m", Some(EC2), Some(LIVE));
            let pending_l = pending(2, PROJECT, "l");
            let decide = |leases: &[agentspace_state::Record]| {
                crate::provision::decide_type(leases, PROJECT, now)
            };
            assert_eq!(
                decide(std::slice::from_ref(&pending_l)),
                Some("c9g.2xlarge")
            );
            assert_eq!(decide(&[live.clone(), pending_l.clone()]), None);
            // Another driver's `ready` record still holds the project's host: it is the project's.
            let other = lease(3, PROJECT, "ready", "m", Some("other"), Some(LIVE));
            assert_eq!(decide(&[other, pending_l.clone()]), None);
            // A `ready` record at or after its expiry holds nothing, to the second.
            let expiring = lease(
                4,
                PROJECT,
                "ready",
                "m",
                Some(EC2),
                Some("2026-11-23T12:00:00Z"),
            );
            assert_eq!(decide(&[expiring, pending_l.clone()]), Some("c9g.2xlarge"));
            let later = lease(
                5,
                PROJECT,
                "ready",
                "m",
                Some(EC2),
                Some("2026-11-23T12:00:01Z"),
            );
            assert_eq!(decide(&[later, pending_l]), None);
        }

        // ---- Smaller pieces ----

        #[test]
        fn the_stack_parameters_file_names_instance_type_and_it_is_dropped_after_its_check() {
            let w = World::new("params-unread").with_deploy_files();
            let path = w.home().join(".agentspace").join("stack-parameters.json");
            std::fs::write(
                &path,
                r#"{"version":0,"parameters":{"VpcId":"VPC_X","InstanceType":"m9g.4xlarge"}}"#,
            )
            .unwrap();
            assert_eq!(
                crate::params::read(&path).unwrap(),
                vec![("VpcId".to_string(), "VPC_X".to_string())]
            );
            // The file is still checked whole: a bad value is refused, never skipped.
            std::fs::write(
                &path,
                r#"{"version":0,"parameters":{"VpcId":"VPC_X","InstanceType":""}}"#,
            )
            .unwrap();
            assert!(
                crate::params::read(&path)
                    .unwrap_err()
                    .message
                    .contains("the parameter InstanceType is empty")
            );
        }

        #[test]
        fn a_change_to_a_project_with_no_record_is_the_has_no_host_message() {
            let w = World::new("registry-no-record");
            let f = crate::registry::set_instance(&home(&w), "nothing", None, None).unwrap_err();
            assert_eq!(
                f.message,
                "agentspace: Project 'nothing' has no host; provision -Host nothing makes one."
            );
            let f = crate::registry::set_instance_type(&home(&w), "nothing", None).unwrap_err();
            assert!(f.message.contains("has no host"));
            let f =
                crate::registry::set_last_success_at(&home(&w), "nothing", "2026-11-24T10:00:00Z")
                    .unwrap_err();
            assert!(f.message.contains("has no host"));
        }

        // ---- v0.10: a run's success (D77; pins P22, P23 and P24) ----
        //
        // A whole run cannot succeed in process here: step 7's ssh is a real program found as
        // agentspace-run finds it. Step 9 and its end are tested in provision.rs's own tests, and a
        // whole run by the operator's integration and conformance tests.

        fn seed_success(w: &World, project: &str, at: &str) {
            agentspace_hosts::set_last_success_at(&home(w), project, at).unwrap();
        }

        #[test]
        fn a_run_that_failed_at_a_step_records_no_success_and_its_start_removed_the_old_one() {
            let (w, aws) = ready_host("run-step-failed");
            seed_success(&w, PROJECT, "2026-01-01T00:00:00Z");
            run_to_start(&w, PROJECT, &aws, &no_env).unwrap_err();
            let r = record(&w, PROJECT);
            assert!(r.last_attempt_at.is_some());
            assert_eq!(r.last_success_at, None);
            assert_eq!(r.state, HostState::Ready);
        }
    }

    /// `start.log` (D171 G3, D172 K12; E1.08-T02-S01, #0473): each of this crate's four starts
    /// leaves one line right before its `ec2 start-instances`, and nothing else leaves any.
    mod start_log {
        use super::*;

        /// The lines of `start.log` in `w`'s home, each without its time, which is checked for its
        /// form, and without the names above, which are the machine's own on Windows and `-` on any
        /// other system. With no file, or a folder in its place, none.
        fn logged(w: &World) -> Vec<String> {
            let path = agentspace_hosts::start_log_path(&home(w));
            if !path.is_file() {
                return Vec::new();
            }
            let text = std::fs::read_to_string(path).unwrap();
            assert!(text.ends_with('\n') && !text.contains('\r'));
            text.lines()
                .map(|line| {
                    let (time, rest) = line.split_once(' ').unwrap();
                    assert!(agentspace_state::parse_time(time).is_some(), "{time}");
                    let (fields, above) = rest.split_once(" above=").unwrap();
                    assert!(!above.is_empty());
                    assert!(cfg!(windows) || above == "-", "{above}");
                    fields.to_string()
                })
                .collect()
        }

        /// An EC2 whose host is in `state`, and whose `start-instances` fails when `refuses`. It
        /// counts the log's lines at each `ec2 wait` and each `ec2 start-instances`.
        struct Ec2<'a> {
            w: &'a World,
            inner: ScriptedAws,
            refuses: bool,
            at_wait: RefCell<Vec<usize>>,
            at_start: RefCell<Vec<usize>>,
        }

        impl<'a> Ec2<'a> {
            fn new(w: &'a World, state: &str, refuses: bool) -> Ec2<'a> {
                let inner = ScriptedAws::new(vec![]);
                *inner.inner.describe.borrow_mut() = Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": STACK_TYPE,
                    "State": {"Name": state},
                    "LaunchTime": "2020-01-01T00:00:00+00:00"
                }]}]}));
                Ec2 {
                    w,
                    inner,
                    refuses,
                    at_wait: RefCell::default(),
                    at_start: RefCell::default(),
                }
            }
        }

        impl Aws for Ec2<'_> {
            fn call(&self, call: &Call) -> Result<Value, AwsError> {
                if let Some(reply) = crate::tests::boot_read(call) {
                    return reply;
                }
                match (call.service, call.operation) {
                    ("ec2", "wait") => {
                        self.at_wait.borrow_mut().push(logged(self.w).len());
                        Ok(Value::Null)
                    }
                    ("ec2", "start-instances") => {
                        self.at_start.borrow_mut().push(logged(self.w).len());
                        if self.refuses {
                            Err(AwsError::Failed("no capacity".into()))
                        } else {
                            Ok(json!({}))
                        }
                    }
                    _ => self.inner.call(call),
                }
            }
        }

        /// Runs the command whose start is checked, on `key`'s host, over the given AWS. What the
        /// command goes on to do after its start is not looked at.
        type Site = fn(&World, &agentspace_hosts::HostKey, &dyn Aws);

        /// `site` leaves exactly one line for a `stopped` host and for a `stopping` one, after its
        /// wait, there as `start-instances` is called and kept when the call fails, and none for a
        /// host that is `running` or `pending`.
        fn one_line_for_each_start(name: &str, site: Site) {
            for (platform, host, nested, says) in [
                ("linux/arm64", "example", false, "no"),
                ("linux/amd64", "example.linux-amd64", true, "yes"),
            ] {
                let want = format!(
                    "host={host} start asked program=agentspace-operator alias=- nested={says}"
                );
                for (state, starts) in [
                    ("stopped", true),
                    ("stopping", true),
                    ("running", false),
                    ("pending", false),
                ] {
                    for refuses in [false, true] {
                        let what = format!("{name}, {host}, {state}, refuses {refuses}");
                        let mut w = World::new(&format!("start-log-{name}"));
                        w.ctx.nested = nested;
                        // The CA check comes after every start, and ends the command there, before
                        // any ssh.
                        w.ca = Err(Failure {
                            message: "agentspace: No CA.".into(),
                            caller: CallerFailure::CouldNotReach,
                        });
                        let key = seed_on(&w, platform);
                        let aws = Ec2::new(&w, state, refuses);
                        site(&w, &key, &aws);
                        let lines = if starts { vec![want.clone()] } else { vec![] };
                        assert_eq!(logged(&w), lines, "{what}");
                        assert_eq!(*aws.at_start.borrow(), vec![1; lines.len()], "{what}");
                        let waits = usize::from(state == "stopping");
                        assert_eq!(*aws.at_wait.borrow(), vec![0; waits], "{what}");
                    }
                }
            }
        }

        /// (plant st5-sync)
        #[test]
        fn syncs_start_leaves_one_line() {
            one_line_for_each_start("sync", |w, key, aws| {
                let places = crate::files::Places::new(&w.ctx);
                let host = agentspace_hosts::Host::new(key, HostState::Ready);
                let plan = crate::syncing::Plan::for_record(&places, &host);
                let _ = crate::syncing::start_step(
                    &w.ctx,
                    &plan,
                    plan.platform().unwrap(),
                    aws,
                    &FakeSay::default(),
                    &w.clock,
                );
            });
        }

        /// (plant st6-bootstrap)
        #[test]
        fn bootstraps_start_leaves_one_line() {
            one_line_for_each_start("bootstrap", |w, key, aws| {
                let remote = FakeRemote::default();
                let failed = w.run(|seams| {
                    crate::bootstrap_keyed_using(
                        &w.ctx,
                        &CaEnv::default(),
                        key,
                        &FakeSay::default(),
                        aws,
                        &remote,
                        seams,
                    )
                });
                assert!(failed.is_err(), "It ends at the CA check at the latest");
                assert!(remote.lines().is_empty());
            });
        }

        /// (plant st3-provision)
        #[test]
        fn a_provisioning_runs_step_5_leaves_one_line() {
            one_line_for_each_start("provision", |w, key, aws| {
                let remote = FakeRemote::default();
                let failed = provision_of(w, key, aws, &remote);
                assert!(
                    failed.is_err(),
                    "It ends at the set-up's CA check at the latest"
                );
                assert!(remote.lines().is_empty());
            });
        }

        fn provision_of(
            w: &World,
            key: &agentspace_hosts::HostKey,
            aws: &dyn Aws,
            remote: &FakeRemote,
        ) -> Result<(), Failure> {
            w.run(|seams| {
                crate::provision::run_keyed(
                    &w.ctx,
                    &CaEnv::default(),
                    key,
                    &FakeSay::default(),
                    aws,
                    remote,
                    seams,
                    &|_| None,
                )
            })
        }

        /// The quick start leaves one line for its start, and the full run that follows one that
        /// failed leaves one more for its own. (plant st4-quick) (plant st3-provision)
        #[test]
        fn a_quick_start_leaves_one_line_and_the_full_run_after_it_its_own() {
            const LINE: &str =
                "host=example start asked program=agentspace-operator alias=- nested=no";
            let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
            for (state, refuses, ends_well, lines) in [
                ("stopped", false, true, 1),
                ("stopping", false, true, 1),
                ("running", false, true, 0),
                ("pending", false, true, 0),
                ("stopped", true, false, 2),
            ] {
                let w = World::new("start-log-quick").printable();
                quick_start::seed(&w, HostState::Ready, |_| {});
                let aws = Ec2::new(&w, state, refuses);
                let result = provision_of(&w, &key, &aws, &FakeRemote::default());
                assert_eq!(result.is_ok(), ends_well, "{state}");
                let log = log_lines(&w);
                assert_eq!(log[1], "quick begun", "{state}");
                assert_eq!(log.contains(&"deploy done".to_string()), refuses, "{state}");
                assert_eq!(logged(&w), vec![LINE; lines], "{state}");
                let at_start: Vec<usize> = (1..=lines).collect();
                assert_eq!(*aws.at_start.borrow(), at_start, "{state}");
            }
        }

        /// A log that cannot be written fails no start, and is left as it was.
        /// (plant st8-fails-start)
        #[test]
        fn a_start_whose_line_cannot_be_written_goes_on() {
            let w = World::new("start-log-blocked").printable();
            quick_start::seed(&w, HostState::Ready, |_| {});
            let log = agentspace_hosts::start_log_path(&home(&w));
            std::fs::create_dir(&log).unwrap();
            let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
            let aws = Ec2::new(&w, "stopped", false);
            provision_of(&w, &key, &aws, &FakeRemote::default()).unwrap();
            // It was started once, with no line there to count.
            assert_eq!(*aws.at_start.borrow(), [0]);
            assert!(log.is_dir());
            // With the folder gone, the next start's line is written.
            std::fs::remove_dir(&log).unwrap();
            provision_of(&w, &key, &aws, &FakeRemote::default()).unwrap();
            assert_eq!(*aws.at_start.borrow(), [0, 1]);
        }
    }
}

/// swimcoach's ordinary record alone, `ready` (D128).
fn swimcoach_hosts() -> agentspace_hosts::Hosts {
    agentspace_hosts::Hosts {
        hosts: vec![agentspace_hosts::Host {
            project: "swimcoach".to_string(),
            platform: None,
            host: None,
            region: None,
            stack: "agentspace-host-swimcoach".to_string(),
            state: agentspace_hosts::HostState::Ready,
            instance_id: None,
            instance_type: None,
            last_attempt_at: None,
            last_success_at: None,
            full_run_at: None,
            fingerprint: None,
        }],
    }
}

/// The instance this command found ready, as each program it starts is given it (D171 G7, D172 K13;
/// #0474). `agentspace-run` gives a program the instance noted on the thread that prepares it, and
/// every fake here is called on the test's own thread, where its real counterpart prepares its
/// program, so each fake records the note as it stands when it is called. A record says `none`,
/// `first`, `second` or `stray`, never an ID.
mod ready_instance {
    use super::*;
    use crate::syncing::Plan;
    use agentspace_hosts::{Host, HostKey};

    /// The second host's made-up instance, and one no host here has.
    const SECOND: &str = "i-0fedcba9876543210";
    const STRAY: &str = "i-00000000000000000";

    /// Forgets the note as a test begins and as it ends, however it ends: under `--test-threads=1`
    /// every test runs on one thread.
    struct Clean;

    impl Clean {
        fn start() -> Clean {
            agentspace_run::forget_ready_instance();
            Clean
        }
    }

    impl Drop for Clean {
        fn drop(&mut self) {
            agentspace_run::forget_ready_instance();
        }
    }

    /// What a program started now would be given, in a word.
    fn given() -> &'static str {
        match agentspace_run::ready_instance().as_deref() {
            None => "none",
            Some(ID) => "first",
            Some(SECOND) => "second",
            Some(STRAY) => "stray",
            Some(_) => "another",
        }
    }

    /// Every program of a run in order, each with what it was given: `<program> <given>`.
    #[derive(Default)]
    struct Seen(RefCell<Vec<String>>);

    impl Seen {
        fn add(&self, program: &str) {
            self.0.borrow_mut().push(format!("{program} {}", given()));
        }
        fn take(&self) -> Vec<String> {
            self.0.take()
        }
    }

    /// An AWS CLI that records, and answers as `inner` does, but that an instance in `refused` gives
    /// no state.
    struct Watched<'a> {
        seen: &'a Seen,
        inner: &'a dyn Aws,
        refused: Option<&'static str>,
    }

    impl Aws for Watched<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if let Some(reply) = crate::tests::boot_read(call) {
                return reply;
            }
            self.seen.add(&format!("aws {}", call.operation));
            let answer = self.inner.call(call);
            if call.operation == "describe-instances"
                && self.refused.is_some_and(|id| call.args.contains(&id))
            {
                return Err(AwsError::Failed("no such instance".into()));
            }
            answer
        }
    }

    /// `w`'s seams, its CA check and its push recording too; `after_ca` runs at each CA check, once
    /// it is recorded.
    fn watched<T>(w: &World, seen: &Seen, after_ca: &dyn Fn(), f: impl FnOnce(&Seams) -> T) -> T {
        w.run(|seams| {
            let ca_check = |ctx: &Context, env: &CaEnv| {
                seen.add("ca");
                after_ca();
                (seams.ca_check)(ctx, env)
            };
            let push = |ctx: &Context, say: &dyn Say, id: &str, alias: &str, host: &str| {
                seen.add("push");
                (seams.push)(ctx, say, id, alias, host);
            };
            f(&Seams {
                clock: seams.clock,
                ca_check: &ca_check,
                find_go: seams.find_go,
                localswim_checkout: seams.localswim_checkout.clone(),
                push: &push,
                folder: crate::folder::CommandFolder::new(),
                ssh_dir: seams.ssh_dir.clone(),
                operator_dir: seams.operator_dir.clone(),
                find_git: seams.find_git,
                read_output: seams.read_output,
                operator_hash: seams.operator_hash,
            })
        })
    }

    /// An AWS CLI whose `running` hosts were launched 5 minutes ago, so each wait is a whole one.
    fn young() -> FakeAws {
        let aws = FakeAws::default();
        let launched = agentspace_state::format_time(agentspace_state::now() - 300);
        *aws.describe.borrow_mut() = Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": STACK_TYPE,
            "State": {"Name": "running"}, "LaunchTime": launched
        }]}]}));
        aws
    }

    /// The calls of a whole start and wait for a young running host, each given nothing.
    const WAIT: [&str; 5] = [
        "aws describe-instances none",
        "aws describe-instances none",
        "aws describe-instance-information none",
        "aws send-command none",
        "aws get-command-invocation none",
    ];

    /// swimcoach's `ready` host as its record has it, its instance in it.
    fn swimcoach() -> Host {
        let mut host = swimcoach_hosts().hosts.remove(0);
        host.instance_id = Some(ID.to_string());
        host
    }

    /// Writes the registry: swimcoach's record, then `agentspace`'s, each `ready` with its instance.
    fn seed_two(w: &World) {
        let home = std::path::absolute(w.home()).unwrap();
        let mut second = Host::new(&HostKey::linux_arm64("agentspace"), HostState::Ready);
        second.instance_id = Some(SECOND.to_string());
        let hosts = agentspace_hosts::Hosts {
            hosts: vec![swimcoach(), second],
        };
        let held = agentspace_hosts::lock(&home).unwrap();
        agentspace_hosts::write(&home, &hosts, &held).unwrap();
    }

    /// The start of `sync` notes the instance once its wait succeeded, and is given nothing before that; one that
    /// fails leaves nothing noted. (plant ri8-sync-no-note)
    #[test]
    fn a_syncs_start_notes_its_instance_and_one_that_fails_leaves_none() {
        let _clean = Clean::start();
        for fails in [false, true] {
            let w = World::new("ready-start");
            let seen = Seen::default();
            agentspace_run::forget_ready_instance();
            let inner = young();
            let aws = Watched {
                seen: &seen,
                inner: &inner,
                refused: fails.then_some(ID),
            };
            let plan = Plan::for_record(&crate::files::Places::new(&w.ctx), &swimcoach());
            let platform = plan.platform().unwrap();
            let say = FakeSay::default();
            let started = crate::syncing::start_step(&w.ctx, &plan, platform, &aws, &say, &w.clock);
            assert_eq!(started.is_err(), fails);
            assert_eq!(seen.take(), WAIT[..if fails { 1 } else { WAIT.len() }]);
            assert_eq!(given(), if fails { "none" } else { "first" });
        }
    }

    /// `sync -All`: each host's part begins with nothing noted, so the programs before its own wait,
    /// the CA check's first, are given no earlier host's instance. Off Windows a host's access cannot
    /// be prepared, so each part ends there, and the CA check notes what an earlier part's wait would
    /// have. (plant ri10-next-host-keeps)
    #[test]
    fn sync_all_gives_no_host_the_one_before_its_instance() {
        let _clean = Clean::start();
        let w = World::new("ready-all");
        seed_two(&w);
        let seen = Seen::default();
        agentspace_run::note_ready_instance(STRAY);
        let inner = young();
        let aws = Watched {
            seen: &seen,
            inner: &inner,
            refused: None,
        };
        let remote = FakeRemote::default();
        let _ = watched(
            &w,
            &seen,
            &|| agentspace_run::note_ready_instance(ID),
            |seams| {
                crate::sync_all_using(
                    &w.ctx,
                    &CaEnv::default(),
                    &FakeSay::default(),
                    &aws,
                    &remote,
                    seams,
                )
            },
        );
        let checks: Vec<String> = seen
            .take()
            .into_iter()
            .filter(|e| e.starts_with("ca "))
            .collect();
        assert_eq!(checks, ["ca none", "ca none"]);
    }

    /// `bootstrap` notes its host's instance once its own wait succeeded, and a wait that fails
    /// leaves none.
    #[test]
    fn bootstraps_programs_after_its_wait_are_given_its_instance() {
        let _clean = Clean::start();
        for fails in [false, true] {
            let w = World::new("ready-bootstrap");
            seed_two(&w);
            // The run ends at the CA check, the first program after the wait.
            let w = World {
                ca: Err(crate::step_failed("agentspace: The test stops here.")),
                ..w
            };
            let seen = Seen::default();
            agentspace_run::forget_ready_instance();
            let inner = young();
            let aws = Watched {
                seen: &seen,
                inner: &inner,
                refused: fails.then_some(ID),
            };
            let remote = FakeRemote::default();
            watched(&w, &seen, &|| {}, |seams| {
                crate::bootstrap_keyed_using(
                    &w.ctx,
                    &CaEnv::default(),
                    &HostKey::linux_arm64("swimcoach"),
                    &FakeSay::default(),
                    &aws,
                    &remote,
                    seams,
                )
            })
            .unwrap_err();
            if fails {
                assert_eq!(seen.take(), ["aws describe-instances none"]);
                assert_eq!(given(), "none");
            } else {
                let mut want = WAIT.to_vec();
                want.push("ca first");
                assert_eq!(seen.take(), want);
            }
        }
    }

    /// A full provisioning run of swimcoach's host, which ends at the set-up's own ssh at the latest: the
    /// world has none to start.
    fn provision(w: &World, seen: &Seen, aws: &dyn Aws) -> Result<(), Failure> {
        let remote = FakeRemote::default();
        watched(w, seen, &|| {}, |seams| {
            crate::provision_using(
                &w.ctx,
                &CaEnv::default(),
                "swimcoach",
                &FakeSay::default(),
                aws,
                &remote,
                seams,
            )
        })
    }

    /// A full run gives the programs before its step 5's wait nothing, the stack's calls among them,
    /// and the first program after it, the set-up's CA check, the instance. (plant ri13-step5-no-note)
    #[test]
    fn a_full_run_gives_nothing_before_its_wait_and_its_instance_after_it() {
        let _clean = Clean::start();
        let w = World::new("ready-provision").with_deploy_files();
        seed_two(&w);
        let seen = Seen::default();
        let inner = young();
        let aws = Watched {
            seen: &seen,
            inner: &inner,
            refused: None,
        };
        provision(&w, &seen, &aws).unwrap_err();
        let events = seen.take();
        // The fingerprint's CA check, the stack's calls, then step 5's whole wait.
        assert_eq!(events[0], "ca none", "{events:?}");
        let waited = events
            .iter()
            .position(|e| e.starts_with("aws get-command-invocation"))
            .unwrap_or_else(|| panic!("The run did not wait: {events:?}"));
        let before = &events[..=waited];
        assert!(
            before
                .iter()
                .any(|e| e.starts_with("aws describe-stacks") || e.starts_with("aws deploy")),
            "{before:?}"
        );
        assert!(before.iter().all(|e| e.ends_with(" none")), "{before:?}");
        assert!(before.ends_with(&WAIT.map(str::to_string)), "{before:?}");
        // The set-up, with no call between.
        assert_eq!(events[waited + 1], "ca first", "{events:?}");
    }

    /// A full run whose step 5 fails leaves nothing noted.
    #[test]
    fn a_full_run_whose_wait_fails_leaves_no_instance_noted() {
        let _clean = Clean::start();
        let w = World::new("ready-provision-fails").with_deploy_files();
        seed_two(&w);
        let seen = Seen::default();
        let inner = young();
        let aws = Watched {
            seen: &seen,
            inner: &inner,
            refused: Some(ID),
        };
        provision(&w, &seen, &aws).unwrap_err();
        assert!(seen.take().iter().all(|e| e.ends_with(" none")));
        assert_eq!(given(), "none");
    }

    /// A quick start notes its instance once its own wait succeeded; one that fails leaves none, so
    /// the full run that follows it changes the stack with none. (plant ri14-quick-no-note)
    #[test]
    fn a_quick_start_notes_its_instance_and_a_failed_one_leaves_none() {
        let _clean = Clean::start();
        for fails in [false, true] {
            // A run is a process of its own, which starts with nothing noted.
            agentspace_run::forget_ready_instance();
            let w = World::new("ready-quick").with_deploy_files().printable();
            seed_two(&w);
            let home = std::path::absolute(w.home()).unwrap();
            let print = w
                .run(|seams| {
                    crate::fingerprint::compute(
                        &w.ctx,
                        &CaEnv::default(),
                        &agentspace_platforms::LINUX_ARM64,
                        seams,
                    )
                })
                .unwrap();
            let held = agentspace_hosts::lock(&home).unwrap();
            let mut hosts = agentspace_hosts::read(&home).unwrap();
            let ago = agentspace_state::format_time(agentspace_state::now() - 3600);
            hosts.hosts[0].instance_type = Some(STACK_TYPE.to_string());
            hosts.hosts[0].last_success_at = Some(ago.clone());
            hosts.hosts[0].full_run_at = Some(ago);
            hosts.hosts[0].fingerprint = Some(print);
            agentspace_hosts::write(&home, &hosts, &held).unwrap();
            drop(held);
            let seen = Seen::default();
            let inner = young();
            let aws = Watched {
                seen: &seen,
                inner: &inner,
                refused: fails.then_some(ID),
            };
            let result = provision(&w, &seen, &aws);
            let events = seen.take();
            assert!(events.iter().all(|e| e.ends_with(" none")), "{events:?}");
            let stack = events.iter().any(|e| e.starts_with("aws describe-stacks"));
            assert_eq!(stack, fails, "Whether the run went on in full: {events:?}");
            assert_eq!(result.is_err(), fails);
            assert_eq!(given(), if fails { "none" } else { "first" });
        }
    }
}

mod boot_lookup {
    include!("../../agentspace-sync/tests/common/boot_lookup.rs");
}

pub(crate) fn boot_read(call: &Call<'_>) -> Option<Result<Value, AwsError>> {
    boot_lookup::boot_lookup(call.service, call.operation, call.args).map(|answer| {
        answer
            .map(|s| serde_json::from_str(&s).unwrap())
            .map_err(AwsError::Failed)
    })
}
