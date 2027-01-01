//! Black-box helpers: run the built `agentspace-operator` against a throwaway home and read the
//! help blocks from docs/operator.md. This file calls nothing in the crate's own API, so the
//! command-line tests build whatever the library looks like (docs/operator.md, Command line).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![expect(
    dead_code,
    reason = "Every test program that takes it has the messages of all command lines, and checks its own"
)]

#[path = "host_given.rs"]
mod host_given;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// The text every unknown-command and no-command message ends with.
pub const COMMANDS_SENTENCE: &str = "The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles.";
pub const ALIAS_APPLIES: &str = "agentspace: -Alias applies to up alone.";
pub const ALIAS_INVALID: &str = "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'.";
pub const COMMANDS: [&str; 20] = [
    "deploy",
    "up",
    "sync",
    "bootstrap",
    "provision",
    "ca",
    "down",
    "status",
    "grow",
    "guard",
    "retire",
    "github-token",
    "region",
    "network",
    "shared",
    "disk",
    "boot-disk",
    "desktop",
    "tailscale-client",
    "aws-roles",
];

/// The host checks' messages (docs/operator.md, Command line, "The host checks run next").
pub const HOST_NOT_FOR_CA: &str = "agentspace: -Host does not apply to ca.";
/// Check 1 for `guard`: `ca`'s message with the command's name changed (architect, 2026-11-21,
/// for v0.08-T01, S01 batch).
pub const HOST_NOT_FOR_GUARD: &str = "agentspace: -Host does not apply to guard.";
pub const ALL_APPLIES: &str = "agentspace: -All applies to status, down and sync alone.";
pub const HOST_AND_ALL: &str = "agentspace: -Host and -All cannot be given together.";
pub const PROVISION_NEEDS_HOST: &str = "agentspace: provision needs -Host <project>.";
pub const INSTANCE_TYPE_APPLIES: &str = "agentspace: -InstanceType applies to deploy alone.";

/// The checks v0.12 adds, each right after the `-Host` check it mirrors (docs/operator.md, Command
/// line, checks 1a, 3a and 4a; architect, 2026-11-26, for v0.12-T01, pin P55).
pub const PLATFORM_NOT_FOR_CA: &str = "agentspace: -Platform does not apply to ca.";
pub const PLATFORM_NOT_FOR_GUARD: &str = "agentspace: -Platform does not apply to guard.";
pub const PLATFORM_AND_ALL: &str = "agentspace: -Platform and -All cannot be given together.";
pub const PLATFORM_NEEDS_HOST: &str = "agentspace: -Platform needs -Host <project>.";

/// A command line that names `command` and holds nothing else that its checks need: `provision`
/// requires `-Host`, so it gets one (operator.md, the host checks, check 4), `retire` requires
/// `-Host` and `-Confirm` with the host's name (checks 4 and 7; retire, its command line), and from
/// D128 every command but `ca` and `guard` needs `-Host` or `-All` (the last command-line check).
pub fn command_args(command: &str) -> Vec<&str> {
    if command.eq_ignore_ascii_case("provision") {
        vec![command, "-Host", "x"]
    } else if command.eq_ignore_ascii_case("retire") {
        vec![command, "-Host", "x", "-Confirm", "x"]
    } else if ["ca", "guard"]
        .iter()
        .any(|c| command.eq_ignore_ascii_case(c))
    {
        vec![command]
    } else if command.eq_ignore_ascii_case("github-token") {
        // From v1.10 (D181 G4): `-Project` alone, and `-Remove`, so no stdin is read.
        vec![command, "-Project", "x", "-Remove"]
    } else if command.eq_ignore_ascii_case("tailscale-client") {
        // From v1.15 (D208 S11): no host, and `-Remove`, so no stdin is read.
        vec![command, "-Remove"]
    } else if command.eq_ignore_ascii_case("aws-roles") {
        // From v1.16 (D215 U1): no host, and `-Check`, so no console is needed.
        vec![command, "-Check"]
    } else if command.eq_ignore_ascii_case("region") {
        // From v1.11 (D183 R4): no host, and `-Set` is optional.
        vec![command]
    } else if command.eq_ignore_ascii_case("network") {
        // From v1.11 (D183 R4): no host, and `-Region` is required.
        vec![command, "-Region", "us-east-1"]
    } else if command.eq_ignore_ascii_case("shared") {
        // From v1.19 (D244 B1): no host, and `-Region` is required.
        vec![command, "-Region", "us-east-1"]
    } else if command.eq_ignore_ascii_case("boot-disk") {
        vec![command, "-Host", "x", "-PutAway", "-DryRun"]
    } else if command.eq_ignore_ascii_case("disk") {
        // From v1.15 (D206 E2): `windows/amd64` alone, and with no action it lists.
        vec![command, "-Host", "x", "-Platform", "windows/amd64"]
    } else {
        vec![command, "-Host", "x"]
    }
}

pub fn no_command() -> String {
    format!("agentspace: No command given. {COMMANDS_SENTENCE}")
}
pub fn unknown_command(arg: &str) -> String {
    format!("agentspace: Unknown command '{arg}'. {COMMANDS_SENTENCE}")
}
pub fn unexpected(arg: &str) -> String {
    format!("agentspace: Unexpected argument '{arg}'.")
}
pub fn unknown_parameter(arg: &str) -> String {
    format!("agentspace: Unknown parameter '{arg}'.")
}
pub fn given_twice(name: &str) -> String {
    format!("agentspace: {name} is given more than once.")
}
pub fn needs_value(name: &str) -> String {
    format!("agentspace: {name} needs a value.")
}
pub fn not_a_number(arg: &str) -> String {
    format!("agentspace: -GiB MUST be a whole number, not '{arg}'.")
}
/// `grow`'s refusal of a `-GiB` of 0 or less (operator.md, Command line, Usage errors).
pub fn gib_not_positive(arg: &str) -> String {
    format!("agentspace: -GiB MUST be 1 or more for grow, not '{arg}'.")
}
pub fn not_a_project(arg: &str) -> String {
    format!(
        "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '{arg}'."
    )
}
pub fn not_an_instance_type(arg: &str) -> String {
    format!(
        "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '{arg}'."
    )
}
/// The family message (operator.md, Command line; D138, O2) for the platform the command runs
/// on, its list written out as the page writes it, not derived, so a change to the size map's
/// families shows here: `c9g, m9g, r9g, c9gd, m9gd or r9gd` on `linux/arm64`, `c8a, m8a, r8a, c8id, m8id or r8id` on the amd64
/// platforms.
pub fn not_a_latest_family(platform: &str, arg: &str) -> String {
    let families = if platform == "linux/arm64" {
        "c9g, m9g, r9g, c9gd, m9gd or r9gd"
    } else {
        "c8a, m8a, r8a, c8id, m8id or r8id"
    };
    format!(
        "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for {platform} ({families}; never T class), not '{arg}'."
    )
}
/// The refusal on `windows/amd64`, which takes agentspace's own types alone (operator.md, Command
/// line; D206 G4b), its list written out as the page writes it.
pub fn not_a_windows_type(arg: &str) -> String {
    format!(
        "agentspace: -InstanceType MUST be, for windows/amd64, one of agentspace's types there: m8a.2xlarge, m8a.4xlarge, c8a.8xlarge, c8a.16xlarge, m8a.8xlarge, m8a.16xlarge, r8a.2xlarge, r8a.4xlarge, r8a.8xlarge, r8a.16xlarge, g6.4xlarge, g6.8xlarge, g6.16xlarge, g6e.4xlarge, g6e.8xlarge, g6e.16xlarge, m8id.2xlarge, m8id.4xlarge, c8id.8xlarge, c8id.16xlarge, m8id.8xlarge, m8id.16xlarge, r8id.2xlarge, r8id.4xlarge, r8id.8xlarge or r8id.16xlarge, not '{arg}'."
    )
}
pub fn no_host(project: &str) -> String {
    format!("agentspace: Project '{project}' has no host; provision -Host {project} makes one.")
}
/// A `-Platform` value that the lease CLI's parser accepts and that is not supported: the lease
/// CLI's `unsupported_platform` message with `agentspace: ` before it (docs/operator.md, Command
/// line; `<platform>` is the value as the parser normalizes it).
pub fn platform_unsupported(platform: &str) -> String {
    format!(
        "agentspace: Platform '{platform}' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64."
    )
}
/// A `-Platform` value that the parser refuses, reported as given (control characters as `?`).
pub fn platform_not_a_pair(arg: &str) -> String {
    format!("agentspace: Platform '{arg}' is not an os/arch pair. Give one as in 'linux/arm64'.")
}
/// The no-record message for a host on `platform` (normalized, not `linux/arm64`): the host is
/// named by its host name, and the command it suggests holds `-Platform` (docs/operator.md, From
/// the command line; Messages; pins P12 and P44).
pub fn no_host_on(project: &str, platform: &str) -> String {
    format!(
        "agentspace: Project '{project}.{}' has no host; provision -Host {project} -Platform {platform} makes one.",
        platform.replace('/', "-")
    )
}

/// What one run of the program gave.
#[derive(Debug)]
pub struct Run {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// What the throwaway home held after the run, beyond what the harness made.
    pub leftovers: Vec<String>,
    /// The command line the run was given, as the program's own arguments.
    pub args: Vec<String>,
    /// Every file and folder the throwaway home held after the run, beyond the harness's five
    /// folders, each as a `/`-separated path from the home's root.
    pub written: Vec<String>,
}

/// What a `deploy` command line MAY leave in the throwaway home, and nothing else (architect,
/// 2026-11-23, for v0.09-T03, pin P44): the host's `provision.lock` that `deploy` takes before its
/// steps 1 to 3 (operator.md, deploy; P34), and the folders it is made in. A `grow` line MAY leave the
/// same, since it takes that lock first too (D252 A8). The host is the one
/// `-Host` names, lower-cased, and `swimcoach` when `-Host` is not given. No other
/// command may leave any of them.
pub fn run_lock_paths(args: &[String]) -> Vec<String> {
    let mut command: Option<&str> = None;
    let mut host: Option<String> = None;
    let mut platform: Option<String> = None;
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let valued = ["-GiB", "-Alias", "-Host", "-InstanceType", "-Platform"]
            .iter()
            .any(|p| word.eq_ignore_ascii_case(p));
        if valued {
            let value = words.next();
            if word.eq_ignore_ascii_case("-Host") {
                host = value.map(|v| v.trim().to_lowercase());
            }
            if word.eq_ignore_ascii_case("-Platform") {
                platform = value.map(|v| v.trim().to_lowercase());
            }
        } else if !word.starts_with('-') && command.is_none() {
            command = Some(word);
        }
    }
    if !command.is_some_and(|c| ["deploy", "grow"].iter().any(|t| c.eq_ignore_ascii_case(t))) {
        return Vec::new();
    }
    let mut project = host.unwrap_or_else(|| "swimcoach".to_string());
    // A host off `linux/arm64` has its own folder, `<project>.<os>-<arch>` (operator.md, A host's
    // platform and its names). A line this helper is given never names a form but the three
    // supported platforms' normalized ones, since a refused value writes nothing.
    if let Some(p) = platform.filter(|p| p != "linux/arm64" && p.matches('/').count() == 1) {
        project = format!("{project}.{}", p.replace('/', "-"));
    }
    let hosts = "profile/.agentspace/hosts";
    vec![
        "profile/.agentspace".to_string(),
        hosts.to_string(),
        format!("{hosts}/{project}"),
        format!("{hosts}/{project}/provision.lock"),
    ]
}

/// Every path under `dir`, as `/`-separated paths from `root`, folders before what they hold.
fn walk(root: &Path, dir: &Path, into: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("a folder lists") {
        let path = entry.expect("an entry").path();
        let relative = path.strip_prefix(root).expect("under the root");
        into.push(
            relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/"),
        );
        if path.is_dir() {
            walk(root, &path, into);
        }
    }
}

impl Run {
    pub fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    pub fn err(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// A throwaway home, with `USERPROFILE`, `HOME`, `LOCALAPPDATA` and `APPDATA` pointing into it.
/// Nothing the operator names (the AWS CLI, ssh, scp) can run: each seam variable names a path
/// that does not exist, so a program that starts one fails with the seam's own message instead of
/// reaching anything real.
pub struct Home {
    dir: tempfile::TempDir,
    /// The host registry [`Home::with_registry`] made, when it did.
    seed: Option<Vec<u8>>,
}

/// swimcoach's ordinary record, `ready`, the one `-Host swimcoach` reaches (D128).
pub const SWIMCOACH_REGISTRY: &[u8] = b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n";

const HARNESS_FOLDERS: [&str; 5] = ["profile", "home", "localappdata", "appdata", "systemroot"];

pub const USERPROFILE_UNSET: &str =
    "agentspace: USERPROFILE is not set, so there is no home folder.";
pub const SYSTEMROOT_UNSET: &str =
    "agentspace: SystemRoot is not set, so Windows' programs cannot be found.";

impl Home {
    /// A home with no host registry, which reads as no records (D128).
    pub fn new() -> Home {
        let dir = tempfile::tempdir().expect("a throwaway home");
        for name in HARNESS_FOLDERS {
            std::fs::create_dir(dir.path().join(name)).expect("a throwaway folder");
        }
        Home { dir, seed: None }
    }

    /// A home whose registry is [`SWIMCOACH_REGISTRY`], so that `-Host swimcoach` names a host.
    /// The registry is not counted among what a run wrote or left, and
    /// [`Home::registry_is_as_seeded`] says it is still as it was made.
    pub fn with_swimcoach() -> Home {
        Home::with_registry(SWIMCOACH_REGISTRY)
    }

    /// A home whose registry is `bytes`, treated as [`Home::with_swimcoach`]'s is.
    pub fn with_registry(bytes: &[u8]) -> Home {
        let mut home = Home::new();
        let folder = home.dir.path().join("profile").join(".agentspace");
        std::fs::create_dir(&folder).expect("the agentspace folder");
        std::fs::write(folder.join("hosts.json"), bytes).expect("the registry");
        home.seed = Some(bytes.to_vec());
        home
    }

    /// A home for a command line that names a host: swimcoach's ordinary record, and a `ready`
    /// record of the host `-Host` (and `-Platform`) names when it is not swimcoach's `linux/arm64`
    /// host, so that the host lookup of a command that gets past the command line finds it (D128;
    /// a project with no record fails every command but `provision`). `provision` is given no
    /// record of its own: its cases are about a project that has none.
    pub fn for_line<S: AsRef<OsStr>>(args: &[S], command: &str) -> Home {
        let words: Vec<String> = args
            .iter()
            .map(|a| a.as_ref().to_string_lossy().into_owned())
            .collect();
        let value_of = |name: &str| {
            words
                .iter()
                .position(|w| w.eq_ignore_ascii_case(name))
                .and_then(|i| words.get(i + 1))
                .map(|v| v.trim().to_lowercase())
        };
        let mut records = vec![String::from(
            "{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}",
        )];
        // From v1.15 (D206 V4) `desktop` means the project's Windows host without `-Platform`.
        let default = match command {
            "desktop" => "windows/amd64",
            _ => "linux/arm64",
        };
        let platform = value_of("-Platform").unwrap_or_else(|| default.to_string());
        if let Some(project) = value_of("-Host")
            && command != "provision"
            && !(project == "swimcoach" && platform == "linux/arm64")
            && project
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            && !project.is_empty()
            && ["linux/arm64", "linux/amd64", "windows/amd64"].contains(&platform.as_str())
        {
            let (member, stack) = if platform == "linux/arm64" {
                (String::new(), format!("agentspace-host-{project}"))
            } else {
                (
                    format!(",\"platform\":\"{platform}\""),
                    format!("agentspace-{}-host-{project}", platform.replace('/', "-")),
                )
            };
            records.push(format!(
                "{{\"project\":\"{project}\"{member},\"stack\":\"{stack}\",\"state\":\"ready\",\"instance_type\":\"m9g.xlarge\"}}"
            ));
        }
        let text = format!("{{\"version\":0,\"hosts\":[{}]}}\n", records.join(","));
        Home::with_registry(text.as_bytes())
    }

    /// Whether the registry is byte for byte what the home was seeded with.
    pub fn registry_is_as_seeded(&self) -> bool {
        let path = self.registry_path();
        match &self.seed {
            Some(bytes) => std::fs::read(path).ok().as_deref() == Some(bytes.as_slice()),
            None => !path.exists(),
        }
    }

    fn registry_path(&self) -> PathBuf {
        self.dir
            .path()
            .join("profile")
            .join(".agentspace")
            .join("hosts.json")
    }

    /// Whether `relative`, a `/`-separated path from the home's root, is the seeded registry or the
    /// folder that holds it.
    fn is_seeded(&self, relative: &str) -> bool {
        self.seed.is_some()
            && (relative == "profile/.agentspace/hosts.json" || relative == "profile/.agentspace")
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn missing_program(&self) -> PathBuf {
        self.dir.path().join("no-such-program")
    }

    /// The command, ready to run: environment pointed into the home, the three seam variables
    /// naming nothing, and the rest of the operator's variables removed, `AGENTSPACE_STATE_DIR`,
    /// `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` among them.
    pub fn command<S: AsRef<OsStr>>(&self, args: &[S]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_agentspace-operator"));
        c.args(args)
            .env("USERPROFILE", self.dir.path().join("profile"))
            .env("HOME", self.dir.path().join("home"))
            .env("LOCALAPPDATA", self.dir.path().join("localappdata"))
            .env("APPDATA", self.dir.path().join("appdata"))
            .env("SystemRoot", self.dir.path().join("systemroot"))
            // An empty folder: no run can find a real program on PATH, `go` among them
            // (rulings for E0.06-T03-S02), nor the AWS CLI's fallback.
            .env("PATH", self.dir.path().join("systemroot"))
            .env("AGENTSPACE_AWS_CMD", self.missing_program())
            .env("AGENTSPACE_SSH_CMD", self.missing_program())
            .env("AGENTSPACE_SCP_CMD", self.missing_program())
            .env_remove("AGENTSPACE_NESTED")
            .env_remove("AGENTSPACE_DIAGNOSTIC")
            .env_remove("AGENTSPACE_TIMEZONE")
            // Every other seam a run reads: the real guard reads the state folder, and MUST NOT
            // read the test runner's own.
            .env_remove("AGENTSPACE_STATE_DIR")
            .env_remove("AGENTSPACE_SSH_DIR")
            .env_remove("AGENTSPACE_PROXY_COMMAND")
            .env_remove("AGENTSPACE_GUARD_CMD")
            .env_remove("AGENTSPACE_OPERATOR_CMD")
            // The AWS CLI's settings file is the home's own, never the one the runner's names.
            .env_remove("AWS_CONFIG_FILE")
            .env_remove("AWS_PROFILE")
            .env_remove("RUST_BACKTRACE")
            .current_dir(self.dir.path())
            .stdin(Stdio::null());
        c
    }

    fn written(&self) -> Vec<String> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(self.dir.path()).expect("the home lists") {
            let path = entry.expect("an entry").path();
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            if HARNESS_FOLDERS.contains(&name.as_str()) {
                walk(self.dir.path(), &path, &mut found);
            } else {
                found.push(name);
            }
        }
        found.retain(|p| !self.is_seeded(p));
        found.sort();
        found
    }

    fn leftovers(&self) -> Vec<String> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(self.dir.path()).expect("the home lists") {
            let entry = entry.expect("an entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            if !HARNESS_FOLDERS.contains(&name.as_str()) {
                found.push(name);
            } else if std::fs::read_dir(entry.path())
                .expect("a folder lists")
                .next()
                .is_some()
            {
                let mut inside = Vec::new();
                walk(self.dir.path(), &entry.path(), &mut inside);
                inside.retain(|p| !self.is_seeded(p));
                if !inside.is_empty() {
                    found.push(format!("{name}/..."));
                }
            }
        }
        found.sort();
        found
    }

    pub fn run<S: AsRef<OsStr>>(&self, args: &[S]) -> Run {
        self.run_command(self.command(args))
    }

    /// Runs a command built by `command`, after the caller changed its environment.
    pub fn run_command(&self, mut command: Command) -> Run {
        let out = command.output().expect("the program starts");
        Run {
            code: out.status.code(),
            stdout: out.stdout,
            stderr: out.stderr,
            leftovers: self.leftovers(),
            args: command
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
            written: self.written(),
        }
    }
}

/// Runs `args` with the environment changed by `change`: `env_remove("USERPROFILE")` and the like.
pub fn run_with_env<S: AsRef<OsStr>>(args: &[S], change: impl FnOnce(&mut Command)) -> Run {
    let home = Home::new();
    let mut c = home.command(args);
    change(&mut c);
    home.run_command(c)
}

/// `args` with `-Host swimcoach` added by [`host_given::host_given_words`]'s rule: the cases that
/// show a line is accepted, whatever its command then does, use it.
pub fn host_given<S: AsRef<OsStr>>(args: &[S]) -> Vec<String> {
    host_given::host_given_words(
        args.iter()
            .map(|a| a.as_ref().to_string_lossy().into_owned())
            .collect(),
    )
}

/// Runs the program with `args` in a fresh throwaway home.
pub fn run<S: AsRef<OsStr>>(args: &[S]) -> Run {
    Home::new().run(args)
}

/// Splits a shown command line into arguments on single spaces: `"up -Alias x"`.
pub fn words(line: &str) -> Vec<&str> {
    line.split(' ').filter(|w| !w.is_empty()).collect()
}

/// A usage error or a refusal: one `agentspace: ` line on stderr, nothing on stdout, exit 1,
/// no program started and nothing written.
pub fn assert_failure<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S], message: &str) {
    let r = run(args);
    assert_failure_run(&format!("{args:?}"), &r, message);
}

pub fn assert_failure_run(shown: &str, r: &Run, message: &str) {
    assert_eq!(
        r.code,
        Some(1),
        "{shown}: exit code; stderr was {:?}",
        r.err()
    );
    assert_eq!(r.out(), "", "{shown}: stdout MUST be empty on a failure");
    assert_eq!(r.err(), format!("{message}\n"), "{shown}: stderr");
    // A `deploy` or `grow` line MAY leave its host's provision.lock and the folders it is in (P44).
    let allowed = run_lock_paths(&r.args);
    let beyond: Vec<&String> = r.written.iter().filter(|p| !allowed.contains(p)).collect();
    assert!(
        beyond.is_empty(),
        "{shown}: wrote into the throwaway home: {beyond:?}"
    );
}

/// A command line that passes every check reaches its command. In the harness's throwaway home no
/// instance-ID cache exists and the seam's three variables name nothing, so each command that
/// needs the AWS CLI stops at its first call with the seam's own failure, and `ca` stops at its
/// first step, the missing `ssh-keygen.exe` of the throwaway `SystemRoot`. `desktop` stops before any
/// program, at a host with no GPU, and `shared` before any, at a region with no network. `deploy`, `sync`, `bootstrap` and `provision` are
/// agentspace-sync's: see [`assert_reaches_sync_crate`].
pub fn assert_reaches_command<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S], command: &str) {
    if matches!(command, "deploy" | "sync" | "bootstrap" | "provision") {
        assert_reaches_sync_crate(args, command);
        return;
    }
    if command == "guard" {
        assert_reaches_guard(args);
        return;
    }
    if command == "retire" {
        assert_reaches_retire(args);
        return;
    }
    if command == "github-token" {
        assert_reaches_a_removal(args, "No GitHub token is stored for x.\n");
        return;
    }
    if command == "tailscale-client" {
        assert_reaches_a_removal(args, "No Tailscale client is stored.\n");
        return;
    }
    if command == "region" {
        assert_reaches_region(args);
        return;
    }
    let args = host_given(args);
    let args = args.as_slice();
    let home = Home::for_line(args, command);
    let r = home.run(args);
    let expected = match command {
        "ca" => format!(
            "agentspace: {} is missing; install the Windows OpenSSH client.",
            home.path()
                .join("systemroot")
                .join("System32")
                .join("OpenSSH")
                .join("ssh-keygen.exe")
                .display()
        ),
        // The seeded host's type has no GPU, which `desktop` says before it starts any program.
        "desktop" => {
            let mut from = args.iter().skip_while(|w| !w.eq_ignore_ascii_case("-Host"));
            let project = from.nth(1).expect("desktop is given -Host");
            format!(
                "agentspace: Host '{}.windows-amd64' has no GPU, so it has no desktop to open. Ask for a lease with --gpu l4 or --gpu l40s.",
                project.trim().to_lowercase()
            )
        }
        // The dry run refuses a missing lock without making one or calling AWS.
        "boot-disk" => "Nothing was changed: The provisioning lock is missing, busy or unreadable.".to_string(),
        // It finds the region's network in the laptop's files before any AWS call (D244 B1).
        "shared" => "agentspace: Region 'us-east-1' has no network; run 'agentspace-operator network -Region us-east-1' first.".to_string(),
        _ => format!(
            "agentspace: AGENTSPACE_AWS_CMD names {}, which cannot be run.",
            home.missing_program().display()
        ),
    };
    assert_failure_run(&format!("{args:?}"), &r, &expected);
}

/// `deploy`, `sync`, `bootstrap` or `provision` reaches agentspace-sync, and stops there in the
/// throwaway home at the earliest step the home cannot meet, with that step's own message
/// (docs/operator.md, deploy, sync, bootstrap, provision):
/// - `deploy` at its existence check, the `describe-stacks` a host's deploy makes before step 1
///   (D111), which the seam's AWS CLI, naming nothing, cannot make;
/// - `sync` at its step 1, the CA check's missing `ssh-keygen.exe`;
/// - `bootstrap` at its step 1, the start-and-wait's first AWS call, which the seam's AWS CLI,
///   naming nothing, cannot make;
/// - `provision -Host <project>`, a project with no record, at its step 1: the project is not in
///   the missing project list.
///
/// Each is exit 1, the one line, nothing on stdout and nothing written in the home. `PATH` names an
/// empty folder ([`Home::command`]), so no run can find the real `go`, and none gets as far as the
/// localswim checkout.
pub fn assert_reaches_sync_crate<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S], command: &str) {
    let args = host_given(args);
    let args = args.as_slice();
    let home = Home::for_line(args, command);
    let r = home.run(args);
    let profile = home.path().join("profile");
    let expected = match command {
        "sync" => format!(
            "agentspace: {} is missing; install the Windows OpenSSH client.",
            home.path()
                .join("systemroot")
                .join("System32")
                .join("OpenSSH")
                .join("ssh-keygen.exe")
                .display()
        ),
        "deploy" | "bootstrap" => format!(
            "agentspace: AGENTSPACE_AWS_CMD names {}, which cannot be run.",
            home.missing_program().display()
        ),
        "provision" => {
            let words: Vec<String> = args.to_vec();
            let project = words
                .iter()
                .position(|w| w.eq_ignore_ascii_case("-Host"))
                .and_then(|i| words.get(i + 1))
                .map(|p| p.trim().to_lowercase())
                .expect("provision is given -Host");
            format!(
                "agentspace: Project '{project}' has no host and is not in {}, so no host is made for it.",
                profile.join(".agentspace").join("projects.json").display()
            )
        }
        other => panic!("{other} is not one of agentspace-sync's commands"),
    };
    assert_failure_run(&format!("{args:?}"), &r, &expected);
}

/// `guard` reaches its real run, and in the harness's empty throwaway home the run ends at its step
/// 3 (docs/operator.md, guard):
/// - **Step 1** takes `%USERPROFILE%\.agentspace\guard.lock`, making the folder first. Nothing
///   holds it, so the run goes on.
/// - **Step 2** finds no `hosts.json`, which holds no records (D128), and goes on.
/// - **Step 3** finds no `leases.json` in the state folder (`AGENTSPACE_STATE_DIR` is removed by
///   [`Home::command`], so it is `%USERPROFILE%\.agentspace`). **A missing lease state file fails
///   the run** (P18): it prints `agentspace: The lease state file <path> cannot be read: the file
///   does not exist.`, makes no AWS call, logs one `failed step=leases` line with no `host=`
///   field, and exits 1. The seam variables name nothing, so a call would have given the seam's
///   own message instead, and no ssh or scp is started.
///
/// So the run gives exit 1, that one line on stderr, nothing on stdout, and leaves exactly two
/// files in the home, both in `profile\.agentspace`: `guard.lock`, empty, and `guard.log`, one line.
/// `github-token -Project x -Remove`, or `tailscale-client -Remove`, runs in a throwaway home with
/// nothing stored, and says so: stdout `nothing`, or nothing at all under `-Quiet`, nothing on stderr,
/// exit 0 (operator.md, each one's section; D181 G4, D208 S11). It reaches no program and writes nothing.
pub fn assert_reaches_a_removal<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S], nothing: &str) {
    let home = Home::new();
    let r = home.run(args);
    let shown = format!("{args:?}");
    let quiet = args
        .iter()
        .any(|a| a.as_ref().eq_ignore_ascii_case("-Quiet"));
    assert_eq!(
        r.code,
        Some(0),
        "{shown}: exit code; stderr was {:?}",
        r.err()
    );
    assert_eq!(r.out(), if quiet { "" } else { nothing }, "{shown}: stdout");
    assert_eq!(r.err(), "", "{shown}: stderr");
}

/// `region`, from v1.11 (D183 R4): in a home with no regions.json it lists the default, us-east-2
/// and no network, on stderr, whatever `-Quiet` says, exit 0, and writes nothing.
pub fn assert_reaches_region<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S]) {
    let home = Home::new();
    let r = home.run(args);
    let shown = format!("{args:?}");
    assert_eq!(r.code, Some(0), "{shown}: exit code");
    assert_eq!(r.out(), "", "{shown}: stdout");
    assert_eq!(
        r.err(),
        "Current region: us-east-2\nNo region has a network listed.\n",
        "{shown}: stderr"
    );
    assert!(
        !home
            .path()
            .join("profile")
            .join(".agentspace")
            .join("regions.json")
            .exists(),
        "{shown}: nothing written"
    );
}

pub fn assert_reaches_guard<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S]) {
    let home = Home::new();
    let r = home.run(args);
    let shown = format!("{args:?}");
    let state = home.path().join("profile").join(".agentspace");
    let message = format!(
        "agentspace: The lease state file {} cannot be read: the file does not exist.",
        state.join("leases.json").display()
    );
    assert_eq!(
        r.code,
        Some(1),
        "{shown}: exit code; stderr was {:?}",
        r.err()
    );
    assert_eq!(r.out(), "", "{shown}: stdout MUST be empty on a failure");
    assert_eq!(r.err(), format!("{message}\n"), "{shown}: stderr");
    // The run writes only into the throwaway profile's `.agentspace` folder.
    assert_eq!(
        r.leftovers,
        ["profile/..."],
        "{shown}: wrote beyond the profile folder"
    );
    let mut names: Vec<String> = std::fs::read_dir(&state)
        .expect("the guard made its state folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["guard.lock", "guard.log"],
        "{shown}: exactly the lock and the log are left"
    );
    assert_eq!(
        std::fs::read(state.join("guard.lock")).expect("the lock file"),
        Vec::<u8>::new(),
        "{shown}: the lock is empty"
    );
    let log = std::fs::read_to_string(state.join("guard.log")).expect("the log");
    let line = log
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("{shown}: the log's line ends in a line feed: {log:?}"));
    assert!(!line.contains('\n'), "{shown}: one log line: {log:?}");
    // `<time>` is `YYYY-MM-DDTHH:MM:SSZ`, 20 characters, then a space.
    let (time, rest) = line.split_at(20.min(line.len()));
    assert!(
        time.len() == 20
            && time.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b'-',
                10 => b == b'T',
                13 | 16 => b == b':',
                19 => b == b'Z',
                _ => b.is_ascii_digit(),
            }),
        "{shown}: the log's time is UTC to the whole second: {time:?}"
    );
    let reason = message.strip_prefix("agentspace: ").expect("the prefix");
    assert_eq!(
        rest,
        format!(" failed step=leases reason={reason}"),
        "{shown}: the log's one line, with no host= field"
    );
}

/// `retire -Host <project> -Confirm <host name>` reaches its command, and in the harness's empty
/// throwaway home the host has no record (operator.md, retire, A host with no record): no AWS call,
/// no folder to lock, no laptop file to remove, so exit 0 with one line on stderr,
/// `Host '<host name>' has no record; there is nothing to retire.`, none with `-Quiet`, nothing on
/// stdout and nothing written in the home.
pub fn assert_reaches_retire<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S]) {
    let words: Vec<String> = args
        .iter()
        .map(|a| a.as_ref().to_string_lossy().into_owned())
        .collect();
    let shown = format!("{args:?}");
    let name = words
        .iter()
        .position(|w| w.eq_ignore_ascii_case("-Confirm"))
        .and_then(|i| words.get(i + 1))
        .expect("retire is given -Confirm")
        .clone();
    let quiet = words.iter().any(|w| w.eq_ignore_ascii_case("-Quiet"));
    let r = run(args);
    assert_eq!(
        r.code,
        Some(0),
        "{shown}: exit code; stderr was {:?}",
        r.err()
    );
    assert_eq!(r.out(), "", "{shown}: stdout MUST be empty");
    let expected = if quiet {
        String::new()
    } else {
        format!("Host '{name}' has no record; there is nothing to retire.\n")
    };
    assert_eq!(r.err(), expected, "{shown}: stderr");
    assert!(
        r.written.is_empty(),
        "{shown}: wrote into the throwaway home: {:?}",
        r.written
    );
}

/// A command line given as a string of words, and the failure it MUST give.
pub fn assert_line_fails(line: &str, message: &str) {
    assert_failure(&words(line), message);
}

/// Help: the expected block on stdout, nothing on stderr, exit 0.
pub fn assert_help<S: AsRef<OsStr> + std::fmt::Debug>(args: &[S], level: &str) {
    let r = run(args);
    let expected = help_text(level);
    assert_eq!(
        r.code,
        Some(0),
        "{args:?}: exit code; stderr was {:?}",
        r.err()
    );
    assert_eq!(r.err(), "", "{args:?}: help writes nothing to stderr");
    assert_eq!(
        r.out(),
        expected,
        "{args:?}: help for {level:?} byte for byte"
    );
    assert!(
        r.stdout.ends_with(b"\n"),
        "{args:?}: the last line ends in a line feed"
    );
    assert!(!r.stdout.contains(&b'\r'), "{args:?}: no carriage return");
    assert!(
        r.leftovers.is_empty(),
        "{args:?}: wrote into the throwaway home: {:?}",
        r.leftovers
    );
}

pub fn assert_line_help(line: &str, level: &str) {
    assert_help(&words(line), level);
}

/// docs/operator.md, found from this crate's folder.
pub fn operator_md_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/operator.md")
}

/// Every help block of docs/operator.md's Commands section, by level: `top` and each command's
/// name. A block is the fenced code that follows a line `**Help:**`. Each is returned with a
/// line feed after every line, the last included, and no carriage return, whatever the checkout's
/// line endings are.
pub fn help_blocks() -> &'static HashMap<String, String> {
    static BLOCKS: OnceLock<HashMap<String, String>> = OnceLock::new();
    BLOCKS.get_or_init(|| {
        let path = operator_md_path();
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut blocks = HashMap::new();
        let mut in_commands = false;
        let mut level: Option<String> = None;
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if let Some(h2) = line.strip_prefix("## ") {
                in_commands = h2.trim() == "Commands";
                level = None;
                continue;
            }
            if !in_commands {
                continue;
            }
            if let Some(h3) = line.strip_prefix("### ") {
                level = Some(if h3.trim() == "The top level" {
                    "top".to_string()
                } else {
                    h3.trim().to_string()
                });
                continue;
            }
            // `**Help:**` for a command; the top level's marker names the architect's ruling
            // (`**Help** (architect, ...):`), so a marker that starts `**Help** (` counts too.
            let marker = line.trim_end();
            if marker == "**Help:**" || marker.starts_with("**Help** (") {
                let level = level.clone().expect("a Help block under a level heading");
                // The marker's paragraph MAY run over more than one line, as `retire`'s does
                // (v0.12-T06): it ends at the first of its lines that ends with `:`, or `:**` for
                // `**Help:**`.
                let mut end = marker;
                while !(end.ends_with(':') || end.ends_with(":**")) {
                    end = lines
                        .next()
                        .expect("the Help marker's paragraph ends with ':'")
                        .trim_end();
                    assert!(
                        !end.is_empty(),
                        "the Help marker's paragraph for {level} ends with ':'"
                    );
                }
                // The fence opens on the next non-empty line.
                let mut fence = lines.next().expect("a fence after Help:");
                while fence.trim().is_empty() {
                    fence = lines.next().expect("a fence after Help:");
                }
                assert!(
                    fence.trim_end().starts_with("```"),
                    "Help: for {level} is followed by a fence"
                );
                let mut block = String::new();
                for body in lines.by_ref() {
                    if body.trim_end().starts_with("```") {
                        break;
                    }
                    block.push_str(body);
                    block.push('\n');
                }
                let was = blocks.insert(level.clone(), block);
                assert!(was.is_none(), "two Help: blocks for {level}");
            }
        }
        blocks
    })
}

pub fn help_text(level: &str) -> String {
    help_blocks()
        .get(level)
        .unwrap_or_else(|| panic!("docs/operator.md has no help block for {level:?}"))
        .clone()
}
