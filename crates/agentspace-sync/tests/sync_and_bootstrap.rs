//! `sync`, `sync -All` and `bootstrap` over the connections of a set-up (`src/syncing.rs`, `src/bootstrap.rs`,
//! `src/setup.rs`; docs/operator.md, sync and bootstrap; #0652).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **They are here, and not in the library, because they start programs** (D162 R2, #0402).
//! - **No test reaches a host, AWS, `go` or a localswim checkout.** `ssh`, `scp` and `go` are one stand-in
//!   program, which does what a case's plan says (`two_connections/stand_in.rs.txt`), and AWS is a value of this
//!   file's. Every file is in a throwaway folder.
//! - **The platforms are the real ones**, `windows/amd64` among them, on every system the tests run on.
//! - **What makes a host's access stands in**, since none can be made off Windows. The whole commands are in the
//!   files of `tests/` that are for Windows.
//! - What every connection does, and what a lost one comes to, is in `two_connections.rs`.

#[path = "two_connections/stand_in.rs"]
mod stand_in;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_hosts::{Host, HostKey, HostState, Hosts};
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, CallerLine, Context, Failure, HostPlatform, Mode,
    SIGN_IN_MESSAGE, Say,
};
use agentspace_sync::Seams;
use serde_json::{Value, json};

const ARM: &str = "linux/arm64";
const AMD: &str = "linux/amd64";
const WINDOWS: &str = "windows/amd64";
const EACH: [&str; 3] = [ARM, AMD, WINDOWS];
const CA_LINE: &str = "ssh-ed25519 AAAAcakey";
const CLI: &str = "FAKE-LOCALSWIM";
const SKIP: &str =
    "progress: Skipping the localswim CLI: Go or C:\\Projects\\localswim is missing on the laptop.";
const BUILD_FAILED: &str = "agentspace: Building the localswim CLI failed.";

/// The made-up instance of the `n`th host, outside the identifier scan's pattern.
fn instance(n: usize) -> String {
    format!("i-{n}234567890abcdef0")
}

fn seam(platform: &str) -> &'static dyn HostPlatform {
    agentspace_platforms::for_platform(platform).unwrap()
}

/// What a command did, in its order: `access <alias>`, `aws <operation> <instance>`, `push <alias> <instance>`,
/// and each line it said.
#[derive(Default)]
struct Seen(RefCell<Vec<String>>);

impl Seen {
    fn add(&self, line: String) {
        self.0.borrow_mut().push(line);
    }
}

impl Say for Seen {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _: Option<CallerLine>) {
        self.add(format!("progress: {person}"));
    }
    fn warning(&self, person: &str) {
        self.add(format!("warning: {person}"));
    }
    fn detail(&self, _: &str) {}
}

/// Hosts that run since long ago. One read of the root precedes the two start and wait calls.
struct Running<'a> {
    seen: &'a Seen,
    /// The instance whose every call finds AWS signed out.
    signed_out: Option<String>,
    /// How many of that instance's calls are still answered before that.
    answered: Cell<usize>,
}

impl Aws for Running<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let id = call
            .args
            .windows(2)
            .find(|p| p[0] == "--instance-ids")
            .unwrap()[1];
        self.seen.add(format!("aws {} {id}", call.operation));
        assert!(
            agentspace_run::ready_instance().is_none(),
            "A start and wait MUST be given no instance, an earlier host's least of all"
        );
        if self.signed_out.as_deref() == Some(id) {
            match self.answered.get() {
                0 => return Err(AwsError::SignIn),
                n => self.answered.set(n - 1),
            }
        }
        assert_eq!(call.operation, "describe-instances");
        Ok(json!({"Reservations": [{"Instances": [{
            "InstanceId": id, "Placement":{"AvailabilityZone":"us-east-2a"},
            "RootDeviceName":"/dev/sda1","RootDeviceType":"ebs",
            "BlockDeviceMappings":[{"DeviceName":"/dev/sda1","Ebs":{
                "VolumeId":format!("vol-{:017x}", 1), "Status":"attached",
                "AttachTime":"2020-01-01T00:00:00Z","DeleteOnTermination":true
            }}],
            "State": {"Name": "running"}, "LaunchTime": "2020-01-01T00:00:00+00:00"
        }]}]}))
    }
}

/// A clock that never waits.
#[derive(Default)]
struct Fast(Cell<Duration>);

impl Clock for Fast {
    fn now(&self) -> Duration {
        self.0.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.0.set(self.0.get() + d);
    }
}

/// Which command a case runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    /// Each on the first host.
    Sync,
    Bootstrap,
    All,
}

/// Hosts in a throwaway folder, in their order in the registry.
struct Case {
    folder: tempfile::TempDir,
    hosts: Vec<Host>,
    has_go: bool,
    signed_out: Option<String>,
    /// How many of its calls are answered before that.
    answered: usize,
    /// The host whose access cannot be made.
    no_access: Option<HostKey>,
}

struct Ended {
    failed: Option<Failure>,
    seen: Vec<String>,
}

impl Ended {
    /// The message of the failure, or an empty text.
    fn message(&self) -> &str {
        self.failed.as_ref().map_or("", |f| f.message.as_str())
    }

    /// What was seen that starts with `head`.
    fn of(&self, head: &str) -> Vec<&str> {
        let lines = self.seen.iter().map(String::as_str);
        lines.filter(|l| l.starts_with(head)).collect()
    }

    fn assert_good(&self) {
        assert_eq!(self.message(), "", "{:?}", self.seen);
    }
}

/// The acts of a good run, number `run`, of `steps`.
fn good(run: u32, steps: &[&str]) -> Vec<String> {
    let mut acts = vec!["read".to_string(), format!("line begun {run}")];
    for step in steps {
        acts.push(format!("line step {step}"));
        acts.push(format!("line done {step} 1"));
    }
    acts.extend(["line finished 1".to_string(), "exit 0".to_string()]);
    acts
}

impl Case {
    /// A `ready` host of the project `demo-<n>` on each of `platforms`. Every connection goes well.
    fn new(platforms: &[&str]) -> Case {
        for name in ["AGENTSPACE_SSH_CMD", "AGENTSPACE_SCP_CMD"] {
            assert!(
                std::env::var_os(name).is_none(),
                "{name} MUST NOT be set, or it names another program than the case's"
            );
        }
        let hosts = platforms.iter().enumerate().map(|(n, platform)| {
            let key = HostKey::new(format!("demo-{}", n + 1), *platform);
            let mut host = Host::new(&key, HostState::Ready);
            host.instance_id = Some(instance(n + 1));
            host
        });
        let case = Case {
            folder: stand_in::case_folder(),
            hosts: hosts.collect(),
            has_go: true,
            signed_out: None,
            answered: 0,
            no_access: None,
        };
        std::fs::create_dir_all(case.programs()).unwrap();
        std::fs::create_dir_all(case.checkout()).unwrap();
        for name in ["ssh.exe", "scp.exe", &case.go_name()] {
            stand_in::place(&case.programs().join(name));
        }
        case.write(".agentspace/ca/agentspace_ca.pub", CA_LINE.as_bytes());
        case.write(".claude/CLAUDE.md", b"# Notes\n");
        case.plan("go", &[&format!("build {CLI}")]);
        for kind in ["localswim", "scp-setup", "scp-localswim"] {
            case.plan(kind, &["read", "exit 0"]);
        }
        case.plan_good("setup", 1, &["install", "patch"]);
        case
    }

    fn go_name(&self) -> String {
        format!("go{}", std::env::consts::EXE_SUFFIX)
    }

    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    fn checkout(&self) -> PathBuf {
        self.folder.path().join("localswim")
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.home().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn programs(&self) -> PathBuf {
        let root = self.folder.path().join("root");
        root.join("System32").join("OpenSSH")
    }

    fn plan(&self, name: &str, acts: &[&str]) {
        let path = self.programs().join(format!("{name}.plan"));
        std::fs::write(path, acts.join("\n")).unwrap();
    }

    fn plan_good(&self, name: &str, run: u32, steps: &[&str]) {
        let acts = good(run, steps);
        self.plan(name, &acts.iter().map(String::as_str).collect::<Vec<_>>());
    }

    fn calls(&self, kind: &str) -> usize {
        let is_there = |n: &usize| self.programs().join(format!("{kind}-{n}.call")).exists();
        (1..).take_while(is_there).count()
    }

    /// The calls of the kinds `setup`, `localswim`, `scp-setup`, `scp-localswim` and `go`.
    fn counts(&self) -> [usize; 5] {
        ["setup", "localswim", "scp-setup", "scp-localswim", "go"].map(|kind| self.calls(kind))
    }

    /// The arguments of the call `name`.
    fn args(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.programs().join(format!("{name}.call"))).unwrap();
        text.lines().skip(2).map(str::to_string).collect()
    }

    fn given(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.programs().join(format!("{name}.stdin"))).unwrap()
    }

    /// The instance the call `name` was given.
    fn instance_of(&self, name: &str) -> String {
        std::fs::read_to_string(self.programs().join(format!("{name}.instance"))).unwrap()
    }

    fn run(&self, what: Do) -> Ended {
        let ctx = Context {
            home: self.home(),
            local_app_data: None,
            system_root: self.folder.path().join("root"),
            nested: false,
        };
        let held = agentspace_hosts::lock(&self.home()).unwrap();
        let hosts = Hosts {
            hosts: self.hosts.clone(),
        };
        agentspace_hosts::write(&self.home(), &hosts, &held).unwrap();
        drop(held);

        let (seen, clock) = (Seen::default(), Fast::default());
        let aws = Running {
            seen: &seen,
            signed_out: self.signed_out.clone(),
            answered: Cell::new(self.answered),
        };
        let go = self.programs().join(self.go_name());
        let seams = Seams {
            clock: &clock,
            ca_check: &|_, _| panic!("The CA is checked with the host's access"),
            find_go: &|| {
                seen.add("go looked for".to_string());
                self.has_go.then(|| go.clone())
            },
            localswim_checkout: self.checkout(),
            push: &|_, _, id, alias, _| seen.add(format!("push {alias} {id}")),
            folder: Default::default(),
            ssh_dir: None,
            operator_dir: None,
            find_git: &|| None,
            read_output: &|_| None,
            operator_hash: &|| Err("No operator in this test.".to_string()),
        };
        let access = |key: &HostKey, platform: &dyn HostPlatform| {
            assert_eq!(platform.platform(), key.platform);
            seen.add(format!("access {}", key.operator_alias()));
            if self.no_access.as_ref() == Some(key) {
                return Err(Failure {
                    message: "agentspace: The test gives no access.".to_string(),
                    caller: CallerFailure::CouldNotReach,
                });
            }
            Ok(())
        };
        let first = self.hosts[0].key();
        agentspace_run::forget_ready_instance();
        let ended = match what {
            Do::Sync => {
                agentspace_sync::sync_with_access(&ctx, &access, &first, &seen, &aws, &seams)
            }
            Do::Bootstrap => {
                agentspace_sync::bootstrap_with_access(&ctx, &access, &first, &seen, &aws, &seams)
            }
            Do::All => agentspace_sync::sync_all_with_access(&ctx, &access, &seen, &aws, &seams),
        };
        self.no_copy_is_left(&ctx);
        seams.folder.remove();
        Ended {
            failed: ended.err(),
            seen: seen.0.into_inner(),
        }
    }

    /// The command's own folder holds built CLIs and nothing else once the command has ended.
    fn no_copy_is_left(&self, ctx: &Context) {
        let operator = ctx.home.join(".agentspace").join("operator");
        let folders = std::fs::read_dir(operator).into_iter().flatten().flatten();
        for file in folders.flat_map(|f| std::fs::read_dir(f.path()).unwrap().flatten()) {
            let name = file.file_name().to_string_lossy().into_owned();
            assert!(name.starts_with("localswim-"), "{name} is left");
        }
    }
}

/// The files of a gzip'd tar, by their names.
fn files_of(archive: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut tar = Vec::new();
    let mut zipped = flate2::read::GzDecoder::new(archive);
    zipped.read_to_end(&mut tar).unwrap();
    let text = |field: &[u8]| {
        let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
        String::from_utf8(field[..end].to_vec()).unwrap()
    };
    let (mut files, mut at) = (BTreeMap::new(), 0);
    while tar[at] != 0 {
        let size = usize::from_str_radix(&text(&tar[at + 124..at + 136]), 8).unwrap();
        let name = text(&tar[at..at + 100]);
        at += 512;
        files.insert(name, tar[at..at + size].to_vec());
        at += size.next_multiple_of(512);
    }
    files
}

/// Where the archive of the `n`th first connection to a host of `platform` is found.
fn archive_call(platform: &str, n: usize) -> String {
    match platform {
        WINDOWS => format!("scp-setup-{n}"),
        _ => format!("setup-{n}"),
    }
}

fn alias(n: usize, platform: &str) -> String {
    HostKey::new(format!("demo-{n}"), platform).operator_alias()
}

/// The root check and the two calls of a start and wait that finds the `n`th host ready, and what is said then.
fn start_and_wait(n: usize) -> Vec<String> {
    let id = instance(n);
    let ask = format!("aws describe-instances {id}");
    vec![
        ask.clone(),
        ask.clone(),
        ask,
        format!("progress: Ready: {id}"),
    ]
}

/// `sync`: the access, then the start and wait, then the connections, with the platform's sync steps, the CLI
/// and one push. (plants sy10, sy11, sy12)
#[test]
fn a_sync_makes_the_access_first_and_sends_its_steps_the_cli_and_the_tokens() {
    for platform in EACH {
        let case = Case::new(&[platform]);
        let steps = seam(platform).host_setup("abcdefghij").unwrap().sync_steps;
        case.plan_good("setup", 1, steps);
        let ended = case.run(Do::Sync);
        ended.assert_good();
        let alias = alias(1, platform);

        let mut want = vec![format!("access {alias}")];
        want.extend(start_and_wait(1));
        want.push("progress: Syncing the host...".to_string());
        assert_eq!(ended.seen[..want.len()], want, "{platform}");
        let mut said = vec![
            "progress: Syncing the host...".to_string(),
            format!("progress: Building the localswim CLI for {platform}..."),
        ];
        said.extend(
            steps
                .iter()
                .map(|s| format!("progress: Syncing the host: {s}...")),
        );
        let installed = "progress: Installed the localswim CLI.";
        let mut progress = ended.of("progress: ")[1..].to_vec();
        progress.retain(|l| *l != installed);
        assert_eq!(progress, said, "{platform}");
        assert_eq!(ended.of(installed).len(), 1, "{platform}");
        assert_eq!(ended.of("access ").len(), 1, "{platform}");
        assert_eq!(
            ended.of("push "),
            [format!("push {alias} {}", instance(1))],
            "{platform}"
        );
        assert!(ended.of("warning").is_empty());

        let scps = usize::from(platform == WINDOWS);
        assert_eq!(case.counts(), [1, 1, scps, scps, 1], "{platform}");
        let files = files_of(&case.given(&archive_call(platform, 1)));
        assert_eq!(files["steps"], format!("{}\n", steps.join(" ")).as_bytes());
        assert_eq!(files["CLAUDE.md"], b"# Notes\n");
        for (name, bytes) in seam(platform).sync_plan().unwrap().files {
            let folder = if platform == WINDOWS { "" } else { "system/" };
            assert!(files[&format!("{folder}{name}")] == *bytes, "{name}");
        }
        for name in ["setup-1", "localswim-1"] {
            assert_eq!(case.instance_of(name), instance(1), "{platform} {name}");
        }
    }
}

/// `bootstrap`: the start and wait, then the access, then one connection with the platform's bootstrap steps. No
/// CLI is built or looked for, and no token is pushed. (plants sy13, sy14, sy15)
#[test]
fn a_bootstrap_starts_the_host_first_and_makes_one_connection() {
    for platform in EACH {
        let case = Case::new(&[platform]);
        let row = seam(platform).host_setup("abcdefghij").unwrap();
        let mut steps = row.bootstrap_steps.to_vec();
        // A host that names a patch step has its tokens pushed by a sync, and never by a bootstrap.
        steps.push("patch");
        case.plan_good("setup", 1, &steps);
        let ended = case.run(Do::Bootstrap);
        ended.assert_good();
        let mut want = start_and_wait(1);
        want.push(format!("access {}", alias(1, platform)));
        want.push("progress: Running the toolchain bootstrap on the instance...".to_string());
        want.extend(
            steps
                .iter()
                .map(|s| format!("progress: Bootstrapping the host: {s}...")),
        );
        want.push(format!("progress: Bootstrapped: {}", instance(1)));
        assert_eq!(ended.seen, want, "{platform}");
        let scps = usize::from(platform == WINDOWS);
        assert_eq!(case.counts(), [1, 0, scps, 0, 0], "{platform}");
        let files = files_of(&case.given(&archive_call(platform, 1)));
        let asked = format!("{}\n", row.bootstrap_steps.join(" "));
        assert_eq!(files["steps"], asked.as_bytes(), "{platform}");
    }
}

/// A step that failed ends either command with its own name, the step's and the host's reason. (plant sy05)
#[test]
fn a_failed_step_says_which_command_failed_where_and_why() {
    for (platform, output) in [
        (ARM, "/run/agentspace-setup/output"),
        (WINDOWS, r"C:\ProgramData\agentspace\setup\output"),
    ] {
        for (what, name) in [(Do::Sync, "sync"), (Do::Bootstrap, "bootstrap")] {
            let case = Case::new(&[platform]);
            let failed = "line failed tools 7 it ended with exit code 3";
            // Another step is still open, and is not the one that failed.
            let open = [
                "read",
                "line begun 1",
                "line step tools",
                "line step node",
                failed,
            ];
            case.plan("setup", &open);
            let ended = case.run(what);
            assert_eq!(
                ended.message(),
                format!(
                    "agentspace: The {name} of the host failed at its step 'tools': it ended with exit code 3. Its output is in {output} on the host."
                )
            );
            assert!(ended.failed.as_ref().unwrap().caller == CallerFailure::CouldNotReach);
            assert_eq!(case.calls("setup"), 1);
            assert!(ended.of("push ").is_empty());
            assert!(ended.of("progress: Bootstrapped").is_empty());
        }
    }
}

/// Nothing is asked of AWS and no program is started for a host whose access cannot be made, and `bootstrap` asks
/// for it only once the host runs. (plants sy10, sy13)
#[test]
fn a_host_with_no_access_is_not_connected_to() {
    for (what, asked) in [(Do::Sync, 0), (Do::Bootstrap, 3)] {
        let mut case = Case::new(&[ARM]);
        case.no_access = Some(case.hosts[0].key());
        let ended = case.run(what);
        assert_eq!(ended.message(), "agentspace: The test gives no access.");
        assert_eq!(ended.of("aws ").len(), asked, "{what:?}");
        assert_eq!(case.counts(), [0; 5], "{what:?}");
    }
}

/// A failed patch run is one warning in the command's own words, and fails nothing. (plant sy16)
#[test]
fn a_failed_patch_run_is_one_warning_and_the_sync_goes_on() {
    let acts = [
        "read",
        "line begun 1",
        "line step patch",
        "line patch-failed",
        "line done patch 1",
        "line finished 1",
    ];
    for (platform, log) in [
        (ARM, "journalctl -u agentspace-patch"),
        (WINDOWS, "cat C:/ProgramData/agentspace/patch.log"),
    ] {
        for what in [Do::Sync, Do::All] {
            let case = Case::new(&[platform]);
            case.plan("setup", &acts);
            let ended = case.run(what);
            ended.assert_good();
            let warned = format!(
                "warning: agentspace: The patch run on {} failed; sync goes on without it. Check: ssh {} {log}",
                instance(1),
                alias(1, platform)
            );
            assert_eq!(ended.of("warning"), [warned]);
            assert_eq!(ended.of("push ").len(), 1);
        }
    }
}

/// A lost connection is made again in the command's own words, with the host's access made anew, the same archive
/// and, on Windows, copies of other names. Steps that overlap are all named. (plants sy01, sy17)
#[test]
fn a_lost_connection_names_every_open_step_and_is_made_again() {
    let lost = [
        "read",
        "line begun 1",
        "line step install",
        "line step node",
        "line step gh",
        "line done install 4",
        "exit 255",
    ];
    for platform in EACH {
        for (what, who) in [(Do::Sync, "sync"), (Do::Bootstrap, "bootstrap")] {
            let case = Case::new(&[platform]);
            case.plan("setup-1", &lost);
            case.plan_good("setup-2", 2, &["install"]);
            let ended = case.run(what);
            ended.assert_good();
            let said = format!(
                "progress: The connection ended with exit code 255, at the steps 'node' and 'gh'; {who} connects again."
            );
            assert_eq!(ended.of("progress: The connection"), [said]);
            assert_eq!(ended.of("access ").len(), 2, "{platform} {what:?}");
            // The host was heard, so it is not started and waited for again.
            assert_eq!(ended.of("aws ").len(), 3, "{platform} {what:?}");
            let archives = [1, 2].map(|n| case.given(&archive_call(platform, n)));
            assert!(archives[0] == archives[1], "The same bytes");
            if platform == WINDOWS {
                let copies = [1, 2].map(|n| case.args(&archive_call(platform, n)).pop());
                assert_ne!(copies[0], copies[1], "Each copy has a name of its own");
            }
        }
    }
}

/// On Windows the copy comes first, and its scp and ssh are each given the options, the alias and the names that
/// the platform's row has for one stamp. (plants sy17, sy18)
#[test]
fn a_windows_host_is_given_a_copy_and_then_the_command_of_the_same_stamp() {
    let case = Case::new(&[WINDOWS]);
    case.run(Do::Sync).assert_good();
    let alias = alias(1, WINDOWS);
    let options = ["-o", "ClearAllForwardings=yes", "-o", "ConnectTimeout=120"];
    let mut stamps = Vec::new();
    for (kind, head, tail) in [
        ("setup", ".agentspace-setup-", ".tgz"),
        ("localswim", ".agentspace-localswim-", ".gz"),
    ] {
        let copy = case.args(&format!("scp-{kind}-1"));
        assert_eq!(copy[..4], options);
        assert_eq!((copy.len(), copy[4].as_str()), (7, "-q"));
        let to = copy[6].strip_prefix(&format!("{alias}:{head}")).unwrap();
        let stamp = to.strip_suffix(tail).unwrap().to_string();
        assert!(copy[5].ends_with(&format!("{head}{stamp}{tail}")));
        assert!(!PathBuf::from(&copy[5]).exists(), "The local copy is gone");
        let row = seam(WINDOWS).host_setup(&stamp).unwrap();
        let command = match kind {
            "setup" => row.run_command,
            _ => row.localswim_command,
        };
        let ssh = case.args(&format!("{kind}-1"));
        assert_eq!(ssh[..4], options);
        assert_eq!(ssh[4..], [alias.clone(), command]);
        assert!(case.given(&format!("{kind}-1")).is_empty(), "No stdin");
        stamps.push(stamp);
    }
    assert_ne!(stamps[0], stamps[1]);
    let mut cli = Vec::new();
    let zipped = case.given("scp-localswim-1");
    flate2::read::GzDecoder::new(&zipped[..])
        .read_to_end(&mut cli)
        .unwrap();
    assert_eq!(cli, CLI.as_bytes());
}

/// A copy that did not get there is a lost connection that gave no line: no ssh is started for it, and the host
/// is started and waited for before the next one. The CLI's is tried three times more. (plant sy19)
#[test]
fn a_copy_that_was_cut_is_sent_again() {
    let case = Case::new(&[WINDOWS]);
    case.plan("scp-setup-1", &["exit 1"]);
    case.plan("scp-localswim-1", &["exit 255"]);
    let ended = case.run(Do::Sync);
    ended.assert_good();
    assert_eq!(case.counts(), [1, 1, 2, 2, 1]);
    assert_eq!(ended.of("aws ").len(), 5);
    let said = "progress: The connection ended with exit code 1, at the step 'connect'; sync connects again.";
    assert_eq!(ended.of("progress: The connection"), [said]);

    let case = Case::new(&[WINDOWS]);
    case.plan("scp-localswim", &["exit 1"]);
    let ended = case.run(Do::Sync);
    let message = "agentspace: Installing the localswim CLI failed.";
    assert_eq!(ended.message(), message);
    assert_eq!(case.counts(), [1, 0, 1, 4, 1]);
}

/// `sync -All` syncs each `ready` host in the file's order, whatever its platform, with its own access and its own
/// instance, and skips the others. Hosts of one platform are given the same archive and the same CLI, which are
/// made once. (plants sy20, sy21)
#[test]
fn sync_all_makes_one_archive_and_one_cli_for_each_platform() {
    let mut case = Case::new(&[ARM, WINDOWS, ARM, AMD, WINDOWS]);
    case.hosts[3].state = HostState::Creating;
    // The second host's part is begun after the first's CLI was built, so a later build would show this.
    case.plan("go-3", &["exit 3"]);
    let ended = case.run(Do::All);
    ended.assert_good();
    let synced = [(1, ARM), (2, WINDOWS), (3, ARM), (5, WINDOWS)];
    let access: Vec<String> = synced
        .iter()
        .map(|(n, p)| format!("access {}", alias(*n, p)))
        .collect();
    assert_eq!(ended.of("access "), access);
    let pushed: Vec<String> = synced
        .iter()
        .map(|(n, p)| format!("push {} {}", alias(*n, p), instance(*n)))
        .collect();
    assert_eq!(ended.of("push "), pushed);
    let skipped = "progress: Skipping: the host is creating; its next provisioning run syncs it.";
    assert_eq!(ended.of("progress: Skipping"), [skipped]);
    assert_eq!(case.counts(), [4, 4, 2, 2, 2]);
    assert_eq!(ended.of("progress: Building").len(), 2);
    assert_eq!(ended.of("go looked for").len(), 1);
    for (n, (host, _)) in synced.iter().enumerate() {
        assert_eq!(
            case.instance_of(&format!("setup-{}", n + 1)),
            instance(*host)
        );
        assert_eq!(
            case.instance_of(&format!("localswim-{}", n + 1)),
            instance(*host)
        );
    }
    // The Linux hosts are the first and the third to be connected to, and the Windows ones made copies.
    for (one, other) in [
        ("setup-1", "setup-3"),
        ("localswim-1", "localswim-3"),
        ("scp-setup-1", "scp-setup-2"),
        ("scp-localswim-1", "scp-localswim-2"),
    ] {
        assert!(case.given(one) == case.given(other), "{one} and {other}");
    }
    assert!(case.given("setup-1") != case.given("scp-setup-1"));
}

/// A build that failed fails every part of its platform and no other's, each after its host was synced, and is
/// not tried again. (plant sy22)
#[test]
fn a_cli_that_could_not_be_built_fails_each_part_of_its_platform() {
    let case = Case::new(&[ARM, ARM, AMD]);
    case.plan("go-1", &["exit 3"]);
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), "agentspace: 2 of 3 hosts failed.");
    // One build of each platform, and no connection for the one that failed.
    assert_eq!(case.counts(), [3, 1, 0, 0, 2]);
    assert_eq!(case.run(Do::Sync).message(), "");

    let case = Case::new(&[ARM]);
    case.plan("go", &["exit 3"]);
    assert_eq!(case.run(Do::Sync).message(), BUILD_FAILED);
    assert_eq!(case.counts(), [1, 0, 0, 0, 1]);
}

/// An archive that cannot be made fails every part of its platform, and says why each time.
#[test]
fn an_archive_that_cannot_be_made_fails_each_part_and_connects_to_none() {
    let case = Case::new(&[ARM, ARM]);
    let claude = case.home().join(".claude").join("CLAUDE.md");
    std::fs::remove_file(&claude).unwrap();
    std::fs::create_dir(&claude).unwrap();
    assert_eq!(
        case.run(Do::All).message(),
        "agentspace: 2 of 2 hosts failed."
    );
    assert_eq!(case.counts(), [0; 5]);
    let ended = case.run(Do::Sync);
    let head = format!("agentspace: Cannot read {}: ", claude.display());
    assert!(ended.message().starts_with(&head), "{}", ended.message());
}

/// A laptop that cannot build the CLI says so once, for one host and for all, and that is no failure. (plant sy24)
#[test]
fn a_laptop_that_cannot_build_the_cli_says_so_once() {
    for what in [Do::Sync, Do::All] {
        for no_checkout in [false, true] {
            let mut case = Case::new(&[ARM, WINDOWS]);
            if no_checkout {
                std::fs::remove_dir(case.checkout()).unwrap();
            } else {
                case.has_go = false;
            }
            let ended = case.run(what);
            ended.assert_good();
            assert_eq!(ended.of("progress: Skipping the localswim"), [SKIP]);
            assert_eq!((case.calls("go"), case.calls("localswim")), (0, 0));
            let hosts = if what == Do::All { 2 } else { 1 };
            assert_eq!(ended.of("push ").len(), hosts);
        }
    }
}

/// `-All` goes on past a host that failed, at its access or at a step, and counts it. The sign-in message ends it
/// at once. (plants sy25, sy26)
#[test]
fn sync_all_goes_on_past_a_failed_host_but_not_past_a_lost_sign_in() {
    let mut case = Case::new(&[ARM, ARM, ARM]);
    case.no_access = Some(case.hosts[0].key());
    case.plan(
        "setup-1",
        &["read", "line begun 1", "line failed install 1 x"],
    );
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), "agentspace: 2 of 3 hosts failed.");
    assert_eq!(ended.of("push ").len(), 1);
    assert_eq!(case.calls("setup"), 2);

    let mut case = Case::new(&[ARM, ARM, ARM]);
    case.signed_out = Some(instance(2));
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), SIGN_IN_MESSAGE);
    assert_eq!(ended.of("access ").len(), 2);
    assert_eq!(case.calls("setup"), 1);
}

/// A sign-in that expired while a host's part is under way is met when a lost connection is made again, by the
/// start and wait before it. It ends the whole command at once, as one met at a part's start does. (plant sy27)
#[test]
fn a_sign_in_lost_between_two_connections_of_a_part_ends_sync_all() {
    let mut case = Case::new(&[ARM, ARM, ARM]);
    case.plan("setup-2", &["exit 255"]);
    case.signed_out = Some(instance(2));
    case.answered = start_and_wait(2).len() - 1;
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), SIGN_IN_MESSAGE);
    assert_eq!(case.calls("setup"), 2, "No third host is connected to");
    assert_eq!(ended.of("access ").len(), 2, "No access is made anew");
    assert_eq!(ended.of("push ").len(), 1);
    // The part's own start and wait, then the one call that AWS refused.
    let id = instance(2);
    let asked = ended.of("aws ");
    assert_eq!(asked.iter().filter(|l| l.ends_with(&id)).count(), 4);
    assert!(!ended.seen.iter().any(|l| l.contains(&instance(3))));
}

/// A host that ssh or scp cannot reach at all fails either command at the second connection, and `-All` goes on
/// with the next host. (plant sy28)
#[test]
fn a_host_that_is_never_heard_fails_at_the_second_connection() {
    for platform in EACH {
        // On Windows the ssh is reached only where the scp was, and each may be the one that fails.
        let kinds: &[(&str, &str)] = match platform {
            WINDOWS => &[("scp-setup", "exit 1"), ("setup", "exit 255")],
            _ => &[("setup", "exit 255")],
        };
        for (kind, exit) in kinds {
            for (what, name) in [(Do::Sync, "sync"), (Do::Bootstrap, "bootstrap")] {
                let case = Case::new(&[platform]);
                case.plan(kind, &[exit]);
                let ended = case.run(what);
                let code = exit.replace("exit", "exit code");
                assert_eq!(
                    ended.message(),
                    format!(
                        "agentspace: The {name} of the host failed at its step 'connect': the host said nothing, and the last connection ended with {code}."
                    ),
                    "{platform} {kind}"
                );
                assert_eq!(case.calls(kind), 2, "{platform} {kind} {name}");
                assert_eq!(ended.of("progress: The connection").len(), 1);
                assert!(ended.of("push ").is_empty());
            }
        }
    }
    let case = Case::new(&[ARM, ARM]);
    case.plan("setup-1", &["exit 255"]);
    case.plan("setup-2", &["exit 255"]);
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), "agentspace: 1 of 2 hosts failed.");
    assert_eq!(case.calls("setup"), 3);
    assert_eq!(ended.of("push ").len(), 1);
}

/// Once the host gave a line, which its `waiting` is too, either command tries for the 10 minutes. (plant sy29)
#[test]
fn a_host_that_was_heard_once_is_tried_for_longer() {
    for line in ["line waiting", "line begun 1"] {
        for what in [Do::Sync, Do::Bootstrap] {
            let case = Case::new(&[ARM]);
            case.plan("setup", &["exit 255"]);
            case.plan("setup-2", &["read", line, "exit 255"]);
            case.plan_good("setup-6", 2, &["install"]);
            case.run(what).assert_good();
            assert_eq!(case.calls("setup"), 6, "{line} {what:?}");
        }
    }
}

/// The next host's part begins only once every program of the one before has ended, also when that one failed
/// early. (plant l12)
#[test]
fn no_program_of_one_part_is_left_when_the_next_begins() {
    let case = Case::new(&[ARM, ARM]);
    case.plan(
        "setup-1",
        &[
            "await localswim-1.call",
            "line begun 1",
            "line failed install 1 x",
        ],
    );
    case.plan("localswim-1", &["read", "sleep 1500", "touch sent"]);
    let ended = case.run(Do::All);
    assert_eq!(ended.message(), "agentspace: 1 of 2 hosts failed.");
    let when = |name: &str| {
        let file = std::fs::metadata(case.programs().join(name)).unwrap();
        file.modified().unwrap()
    };
    assert!(when("sent") <= when("setup-2.call"));
}

/// The host is sent the CA's derived line, and never the laptop's file as it is (D181 H1).
#[test]
fn the_cas_line_is_derived_whatever_the_laptops_file_has_after_it() {
    for laptop in [
        "ssh-ed25519 AAAAcakey a comment\r\n",
        "ssh-ed25519 AAAAcakey\nssh-ed25519 AAAAother\n",
        "  ssh-ed25519\tAAAAcakey  \r\n\r\n",
    ] {
        for (platform, name) in [
            (ARM, "system/agentspace_ca.pub"),
            (WINDOWS, "agentspace_ca.pub"),
        ] {
            let case = Case::new(&[platform]);
            case.write(".agentspace/ca/agentspace_ca.pub", laptop.as_bytes());
            case.run(Do::Sync).assert_good();
            let files = files_of(&case.given(&archive_call(platform, 1)));
            assert_eq!(files[name], format!("{CA_LINE}\n").as_bytes(), "{laptop:?}");
        }
    }
}

/// An ssh or scp that is not there fails either command with the finder's line, and an scp is looked for only for
/// a platform that takes one.
#[test]
fn a_missing_program_is_named() {
    for (platform, name, fails) in [
        (ARM, "ssh.exe", true),
        (ARM, "scp.exe", false),
        (WINDOWS, "ssh.exe", true),
        (WINDOWS, "scp.exe", true),
    ] {
        for what in [Do::Sync, Do::Bootstrap] {
            let case = Case::new(&[platform]);
            let path = case.programs().join(name);
            std::fs::remove_file(&path).unwrap();
            let ended = case.run(what);
            let want = format!(
                "agentspace: {} is missing; install the Windows OpenSSH client.",
                path.display()
            );
            assert_eq!(ended.message(), if fails { want.as_str() } else { "" });
        }
    }
}
