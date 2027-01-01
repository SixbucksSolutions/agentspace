//! The operator's `sync` and `deploy` (docs/operator.md, sync and deploy; D37, D40, D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! # Public API
//!
//! - [`sync`] and [`fn@deploy`], the pinned entry points (D42; the `CaEnv` parameter was added to
//!   the pin by the architect on 2026-11-19, and the project parameter on 2026-11-20, before
//!   v0.07-T03, D55; D144 C2 made it a plain `&str`, the project whose `linux/arm64` host the
//!   command acts on), and [`fn@bootstrap`] and [`fn@provision`], stubs pinned the same day for
//!   E0.07-T03-S03 to build. Their signatures are the pin, and a change to them is the
//!   architect's.
//! - [`sync_keyed`], [`deploy_keyed`], [`bootstrap_keyed`] and [`provision_keyed`]: the same four
//!   commands for a host named by its [`HostKey`] (D91, D101; the dev lead's pin P2 for
//!   E0.12-T03-S03), on every supported platform, each step a platform supplies taken from the
//!   platform seam through `agentspace_platforms::for_platform` (operator.md, The platform seam).
//!   A `linux/arm64` key is today's command for its project's host, byte for byte,
//!   swimcoach's included (D128). Each has a hidden `<name>_using` twin over `Seams`.
//!   The functions that take a project mean that project's `linux/arm64` host.
//! - [`LoggedStart`], the start gate of every program of agentspace's, which leaves a line in
//!   `start.log` for each start its inner gate allows (D171 G3).
//! - [`disks`]: a host's extra disks, for the operator's `disk` and a lease's setup (D217, D219).
//! - [`disk_gate`]: whether a host's disks may be changed now, for those two and the operator's `grow`
//!   (D252 A8).
//! - `sync_target_using` and `deploy_target_sized_using`, the same over `Seams`, and
//!   `Seams::real_except_go`, which
//!   gives them the operator's own clock, CA check and push with a `go` finder and a localswim
//!   folder of the test's: hidden from the docs, for tests alone, since `go`, the localswim
//!   checkout, the clock, the CA check and the push have no variable in the test seam
//!   (operator.md, The test seam, "Not covered"). The operator calls the pinned pair.
//!
//! # Rules
//!
//! - **`sync`, `bootstrap` and a provisioning run's set-up take one way to a host**, `setup.rs`, over two
//!   connections, and differ in the steps they name (#0652). **`sync`'s order before it MUST be operator.md's**:
//!   the CA's check before the host is touched, the host's access, then the start and wait.
//! - **The template is the repository's own, embedded at build time byte for byte** (D37's
//!   addendum), and a host's files (`box\system`, or `box\windows`) are its platform's, from the
//!   seam's sync row. The template is written out under `%USERPROFILE%\.agentspace\operator` just before
//!   the call that reads it, and the host's files travel in one archive (`archive.rs`). **Every remote command, script and host path a platform supplies is
//!   the seam's**, and this crate keeps no second copy of any (D101): its own text is the steps'
//!   order, their messages and their checks.
//! - **Every program this crate starts gets its environment through `agentspace-run`'s
//!   `prepare_child_env`**: the AWS CLI, ssh and scp through the pinned [`Aws`] and [`Remote`], a set-up's own ssh and scp
//!   through `delivery.rs`,
//!   `go` through this crate's build, and the push's ssh through `agentspace-push`.
//! - **`sync` and `bootstrap` reach a host over its own alias**,
//!   `agentspace-host.<host name>`, written with the operator's key and a fresh one-hour
//!   certificate whose principal is the platform's login user (`host.rs`). **`sync_all`** is
//!   `sync -All` (`syncing.rs`). Each command writes what it sends into a folder of its own under
//!   the operator's, removed as the command ends (`folder.rs`).
//! - **Every `deploy` that is not a provisioning run's own deploy step MUST take its host's
//!   `provision.lock` without waiting and hold it for its whole life, `sync` included, and MUST
//!   refuse before any AWS call while another holds it** (D67's change note; pin P34). A run's
//!   deploy step takes nothing more.
//! - **The library reads no environment variable but `PATH`, only to find `go`,
//!   `AGENTSPACE_SSH_DIR` to find the ssh folder, `AGENTSPACE_STATE_DIR` for a boot disk return,
//!   and, in [`fn@provision`] alone,
//!   `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` for its last
//!   step's driver context, and `AGENTSPACE_SSH_CMD` and `AGENTSPACE_CURL_CMD`, which name the two
//!   programs of its `tailscale` step, and `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD`, which name a set-up's**, and takes every other path from the [`Context`]. It writes to stdout and stderr only through [`Say`] and the streams the spec
//!   passes through (`sync -All`'s `Host` lines and its failed hosts' messages, and the passed-through
//!   output of the programs it starts), and never panics on bad input.
//! - **A test MUST NOT reach the real `go` or `C:\Projects\localswim`** (operator.md, The test
//!   seam, "Not covered"): a test that could reach step 7 MUST go through `sync_target_using` or
//!   `deploy_target_sized_using` with a `go` finder and a localswim folder of its own, and a test MUST NOT call
//!   [`sync`] or [`fn@deploy`] in a process whose `PATH` could hold a `go`.

#![forbid(unsafe_code)]

mod archive;
pub mod boot_disk;
pub mod boot_return;
mod bootstrap;
mod capacity;
mod console;
mod delivery;
mod deploy;
mod deploy_events;
pub mod disk_gate;
pub mod disks;
pub mod disks_end;
mod embedded;
mod files;
mod fingerprint;
mod folder;
mod go;
mod gpu;
#[cfg(test)]
mod gpu_tests;
mod host;
pub mod host_key;
mod lease_disks;
mod limited;
mod logged_start;
mod machine_look;
mod params;
mod patch_wait;
mod provision;
mod quick;
mod registry;
// The real-process test of the deadline runs in a binary of its own (D162 R2).
#[doc(hidden)]
pub mod scratch;
mod setup;
pub mod shared;
mod stack_refusal;
mod steps;
mod syncing;
mod tailscale;
mod tailscale_key;
mod zone;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod zz_last_tests;

use std::path::{Path, PathBuf};

use agentspace_box::{Clock, SystemClock};
use agentspace_ca::CaEnv;
use agentspace_operator_api::{Aws, CallerFailure, Context, Failure, HostPlatform, Remote, Say};

use files::Places;
use folder::CommandFolder;

use agentspace_hosts::HostKey;

pub use logged_start::LoggedStart;

#[doc(hidden)]
pub use fingerprint::ProgramRun;
/// The fingerprint's reading of `git status --porcelain -z`, for its test over a real git in
/// tests/fingerprint_git_own_files.rs alone, which starts children and so is a binary of its own
/// (D162 R2).
#[doc(hidden)]
pub use fingerprint::has_counted_change;
/// The operator's own program reader, for its test in tests/fingerprint_read_output.rs alone, which
/// starts real programs in a binary of its own (D162 R2; #0402).
#[doc(hidden)]
pub use fingerprint::read_output;

/// `sync`, `sync -All` and `bootstrap` with a host's access made by the test, for tests/two_connections.rs alone,
/// which runs them off Windows, where none can be made.
#[doc(hidden)]
pub use bootstrap::run_key as bootstrap_with_access;
#[doc(hidden)]
pub use syncing::{Access, sync_all as sync_all_with_access, sync_key as sync_with_access};

/// A run's set-up over two connections and its end, for tests/two_connections.rs alone, which starts programs and so
/// is a binary of its own (D162 R2).
#[doc(hidden)]
pub use provision::set_up_and_finish;

/// Starts a program and gives its standard output: the bytes it wrote when it started and exited 0,
/// and `None` otherwise (D162 Q3; `fingerprint.rs`).
#[doc(hidden)]
pub type ReadOutputFn<'a> = dyn Fn(&ProgramRun) -> Option<Vec<u8>> + 'a;

/// A forced push: the context, where to speak, the instance ID, the alias to push over and the
/// host's folder name, under which its stamp is kept (D50, D91, D128).
#[doc(hidden)]
pub type PushFn<'a> = dyn Fn(&Context, &dyn Say, &str, &str, &str) + 'a;

/// What `sync` and `deploy` use that the test seam does not cover. The pinned entry points use
/// the real ones.
#[doc(hidden)]
pub struct Seams<'a> {
    /// The clock of the start-and-wait step.
    pub clock: &'a dyn Clock,
    /// `sync`'s step 1: `agentspace-ca`'s `check_for_sync`, returning the CA's fingerprint.
    pub ca_check: &'a dyn Fn(&Context, &CaEnv) -> Result<String, Failure>,
    /// `go` on `PATH`, or `None`.
    pub find_go: &'a dyn Fn() -> Option<PathBuf>,
    /// The localswim checkout, `C:\Projects\localswim`.
    pub localswim_checkout: PathBuf,
    /// `sync`'s step 8: the forced push over a host's alias, for an instance ID, an alias and the
    /// host's project.
    pub push: &'a PushFn<'a>,
    /// The command's own folder under the operator's, `operator\<hex>\`, made on first use and
    /// removed as the command ends (operator.md, The operator's folder, one per command). Every
    /// step of one command shares it.
    pub folder: CommandFolder,
    /// The ssh folder `AGENTSPACE_SSH_DIR` names, or `None` for `%USERPROFILE%\.ssh` (state.md,
    /// What moves which files).
    pub ssh_dir: Option<PathBuf>,
    /// The folder of the running operator, where `agentspace-ssh-proxy.exe` is looked for
    /// (operator.md, How each program finds the others).
    pub operator_dir: Option<PathBuf>,
    /// From v1.06 (D162 Q3): `git` on `PATH`, or `None`, which the fingerprint's `localswim` part
    /// reads the checkout with. The seams for tests give none, so no test reaches a real `git`.
    pub find_git: &'a dyn Fn() -> Option<PathBuf>,
    /// From v1.06 (D162 Q3): how the fingerprint starts `git` and `go` and reads their output.
    /// The operator's starts them as it starts its other programs (`fingerprint.rs`).
    pub read_output: &'a ReadOutputFn<'a>,
    /// From v1.06 (D162 Q3): the SHA-256, in lowercase hex, of the running operator's own
    /// executable, or the failure's message. The operator's reads `current_exe`; a test gives it.
    pub operator_hash: &'a dyn Fn() -> Result<String, String>,
}

/// The CA's check and then a host's access, as `sync` and `bootstrap` make them.
fn real_access<'a>(
    ctx: &'a Context,
    ca_env: &'a CaEnv,
    seams: &'a Seams<'a>,
) -> impl Fn(&HostKey, &dyn HostPlatform) -> Result<(), Failure> + 'a {
    move |key, platform| lease_disks::prepare(ctx, ca_env, key, platform, seams)
}

/// The process's `PATH`, which `go` and `git` are found on: the one read of it.
fn real_path() -> Option<std::ffi::OsString> {
    std::env::var_os("PATH")
}

fn real_find_go() -> Option<PathBuf> {
    go::find_on_path(real_path())
}

fn real_find_git() -> Option<PathBuf> {
    go::find_git_on_path(real_path())
}

/// No `git`: what the seams for tests give, so that a test never reaches a real one.
fn no_git() -> Option<PathBuf> {
    None
}

/// The operator's own hash the seams for tests give (D162 Q3): no test hashes a program, the
/// running test's own included.
#[doc(hidden)]
pub const TEST_OPERATOR_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

fn test_operator_hash() -> Result<String, String> {
    Ok(TEST_OPERATOR_HASH.to_string())
}

fn real_push(ctx: &Context, say: &dyn Say, instance_id: &str, alias: &str, host: &str) {
    agentspace_push::push_to_host(ctx, say, instance_id, alias, true, host);
}

/// `AGENTSPACE_SSH_DIR`, made full, when it is set and not empty.
fn real_ssh_dir() -> Option<PathBuf> {
    let value = std::env::var_os("AGENTSPACE_SSH_DIR").filter(|v| !v.is_empty())?;
    let path = PathBuf::from(value);
    Some(std::path::absolute(&path).unwrap_or(path))
}

/// The folder of the executable the operating system started, as a full path.
fn real_operator_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

/// Runs `run` with what the operator uses: a system clock whose origin is now, the real CA check,
/// `go` on the process's `PATH`, `C:\Projects\localswim`, and `agentspace-push`'s push.
fn with_real_seams<T>(run: impl FnOnce(&Seams) -> T) -> T {
    let clock = SystemClock::new();
    Seams::build(
        &real_find_go,
        &real_find_git,
        &fingerprint::operator_hash,
        PathBuf::from(go::LOCALSWIM_CHECKOUT),
        &clock,
        run,
    )
}

impl Seams<'_> {
    /// Runs `run` with the operator's own clock, CA check and forced push, and with the `go`
    /// finder and the localswim folder it is given. For tests alone: a test MUST NOT reach the
    /// real `go` or `C:\Projects\localswim` (operator.md, The test seam, "Not covered"), and this
    /// leaves a test everything of the pinned [`sync`] and [`deploy`] but those two. **It finds no
    /// `git`** (D162 Q3), so a run whose `go` finder gives a program and whose localswim folder is
    /// there can make no fingerprint, and no test reaches a real `git`. Its operator's own hash is
    /// [`TEST_OPERATOR_HASH`], so no test hashes a program; the operator's own `read_output` is
    /// kept.
    #[doc(hidden)]
    pub fn real_except_go<T>(
        find_go: &dyn Fn() -> Option<PathBuf>,
        localswim_checkout: PathBuf,
        run: impl FnOnce(&Seams) -> T,
    ) -> T {
        let clock = SystemClock::new();
        Seams::real_except_go_and_clock(find_go, localswim_checkout, &clock, run)
    }

    /// [`Seams::real_except_go`], with the clock it is given in place of the operator's own: the
    /// clock of the start-and-wait step and of a set-up's new tries, whose pauses and limits a test can then
    /// pass without waiting. For tests alone.
    #[doc(hidden)]
    pub fn real_except_go_and_clock<T>(
        find_go: &dyn Fn() -> Option<PathBuf>,
        localswim_checkout: PathBuf,
        clock: &dyn Clock,
        run: impl FnOnce(&Seams) -> T,
    ) -> T {
        Seams::build(
            find_go,
            &no_git,
            &test_operator_hash,
            localswim_checkout,
            clock,
            run,
        )
    }

    /// The seams over the operator's own CA check, push, ssh folder, operator folder and program
    /// reader, with the `go` and `git` finders, the operator's hash, the localswim folder and the
    /// clock it is given.
    fn build<T>(
        find_go: &dyn Fn() -> Option<PathBuf>,
        find_git: &dyn Fn() -> Option<PathBuf>,
        operator_hash: &dyn Fn() -> Result<String, String>,
        localswim_checkout: PathBuf,
        clock: &dyn Clock,
        run: impl FnOnce(&Seams) -> T,
    ) -> T {
        let seams = Seams {
            clock,
            ca_check: &agentspace_ca::check_for_sync,
            find_go,
            localswim_checkout,
            push: &real_push,
            folder: CommandFolder::new(),
            ssh_dir: real_ssh_dir(),
            operator_dir: real_operator_dir(),
            find_git,
            read_output: &fingerprint::read_output,
            operator_hash,
        };
        let result = run(&seams);
        // The command's folder goes as the command ends, whether it succeeded or failed.
        seams.folder.remove();
        result
    }
}

/// `operator sync` (docs/operator.md, sync): checks the CA, starts the host and waits for it, then over two
/// connections has it install its platform's files and the CA's public key, wait for its patch run and take
/// `CLAUDE.md`, installs the localswim CLI when the laptop can build it, and pushes the token, forced.
///
/// `remote` is not used: the connections are the crate's own (`delivery.rs`), as [`fn@bootstrap`]'s are.
///
/// `project` names the host (D49): the project's `linux/arm64` host. A host is reached over its own
/// alias, `agentspace-host.<project>`, which `sync` writes with the operator's key and a fresh
/// certificate, and its push uses that host's own stamp (operator.md, sync; D128).
pub fn sync(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| sync_target_using(ctx, ca_env, project, say, aws, remote, seams))
}

/// `operator sync -All` (docs/operator.md, Every host at once): `sync` for every `ready` host in the
/// registry, one at a time, in the file's order. It makes one archive and builds the localswim CLI
/// once for each platform, prints `Host      <project> (<stack>), <state>` to stderr before each host, goes on past a
/// host that failed, and ends with `agentspace: <n> of <m> hosts failed.` when any did; #0034's
/// sign-in message ends it at once.
pub fn sync_all(
    ctx: &Context,
    ca_env: &CaEnv,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| sync_all_using(ctx, ca_env, say, aws, remote, seams))
}

/// [`sync_all`] over [`Seams`].
#[doc(hidden)]
pub fn sync_all_using(
    ctx: &Context,
    ca_env: &CaEnv,
    say: &dyn Say,
    aws: &dyn Aws,
    _remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    syncing::sync_all(ctx, &real_access(ctx, ca_env, seams), say, aws, seams)
}

/// [`sync`] for `project` over [`Seams`].
#[doc(hidden)]
pub fn sync_target_using(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    _remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let access = real_access(ctx, ca_env, seams);
    syncing::sync_target(ctx, &access, project, say, aws, seams)
}

/// `operator deploy` (docs/operator.md, deploy): creates or updates the host's stack, refreshes the
/// instance ID in the host's record, then runs `sync` with the same [`Say`], so `deploy -Quiet`
/// quiets it too.
///
/// `project` as for [`sync`] (the pin before v0.07-T03, D55). Without `-InstanceType`; see
/// [`deploy_with_instance_type`].
pub fn deploy(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    deploy_with_instance_type(ctx, ca_env, project, None, say, aws, remote)
}

/// `operator deploy [-Host <project>] [-InstanceType <type>]` (docs/operator.md, deploy):
/// [`fn@deploy`], with `instance_type` the value of `-InstanceType`, which every host takes (D67,
/// D71; architect, 2026-11-23, for v0.09-T01, pin P5). Every `deploy` takes its host's
/// `provision.lock` without waiting and holds it for its life, and refuses before any AWS call
/// while another holds it (pin P34). Public API
/// confirmed by the architect, 2026-11-21, for v0.07-T03, since the pinned [`fn@deploy`] has no
/// way to pass `-InstanceType`.
pub fn deploy_with_instance_type(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| {
        deploy_target_sized_using(ctx, ca_env, project, instance_type, say, aws, remote, seams)
    })
}

/// [`deploy`] for `project` over [`Seams`].
#[doc(hidden)]
pub fn deploy_target_using(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    deploy_target_sized_using(ctx, ca_env, project, None, say, aws, remote, seams)
}

/// [`deploy_with_instance_type`] over [`Seams`].
#[doc(hidden)]
#[expect(
    clippy::too_many_arguments,
    reason = "What `deploy_with_instance_type` takes, in its order, and the seams, which only a test gives"
)]
pub fn deploy_target_sized_using(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    // The project's `linux/arm64` key, swimcoach's included (D128).
    deploy_keyed_using(
        ctx,
        ca_env,
        &HostKey::linux_arm64(project),
        instance_type,
        say,
        aws,
        remote,
        seams,
    )
}

/// `operator bootstrap` (docs/operator.md, bootstrap): runs the embedded toolchain bootstrap on
/// the project's `linux/arm64` host (D46), over the host's alias, as the login user.
pub fn bootstrap(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| bootstrap_using(ctx, ca_env, project, say, aws, remote, seams))
}

/// [`bootstrap`] over [`Seams`].
#[doc(hidden)]
pub fn bootstrap_using(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let key = HostKey::linux_arm64(project);
    bootstrap_keyed_using(ctx, ca_env, &key, say, aws, remote, seams)
}

/// `operator provision -Host <project>` (docs/operator.md, provision): the provisioning run
/// (D46, D48, D55). Deploys the host's stack, starts it and waits, sets the host up (`setup.rs`), records it `ready`, and places the project's pending leases, under the host's run lock and
/// logging to its `provision.log`. `project` is normalized, as the operator's `-Host` gives it.
///
/// Step 9's driver context reads `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and
/// `AGENTSPACE_PROXY_COMMAND` from the process's environment (operator.md, Environment variables),
/// as its detached start gave them, and carries the two folders' variables, made full when set
/// and not empty, as its `state_dir_env` and `ssh_dir_env` (driver.md, The detached start, C7).
pub fn provision(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| {
        provision::run(ctx, ca_env, project, say, aws, remote, seams, &PROCESS_ENV)
    })
}

/// [`provision`] over [`Seams`]. Step 9's driver context is built from the context's home alone:
/// a test never reaches the process's `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` or
/// `AGENTSPACE_PROXY_COMMAND`, so its leases are those of its throwaway home.
// Architect's to confirm: the hidden entry reads none of the three variables, since a test MUST
// NOT change its own environment (#0137) and so cannot set them for an in-process run.
#[doc(hidden)]
pub fn provision_using(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let none = |_: &str| None;
    provision::run(ctx, ca_env, project, say, aws, remote, seams, &none)
}

/// A variable of the process's environment, which step 9's driver context of the pinned
/// [`fn@provision`] and [`provision_keyed`] reads, AGENTSPACE_STATE_DIR, AGENTSPACE_SSH_DIR and
/// AGENTSPACE_PROXY_COMMAND, and a full run's `tailscale` step, AGENTSPACE_SSH_CMD and
/// AGENTSPACE_CURL_CMD (operator.md, Environment variables).
const PROCESS_ENV: fn(&str) -> Option<std::ffi::OsString> = |name: &str| std::env::var_os(name);

/// The platforms agentspace supports, as the unsupported platform's message lists them.
const SUPPORTED: &str = "linux/arm64, linux/amd64 and windows/amd64";

/// The seam of `platform` (operator.md, The platform seam), picked by
/// `agentspace_platforms::for_platform` alone, or the unsupported platform's message for a
/// platform agentspace has no seam for (operator.md, Command line, the `-Platform` row), each
/// control character in it written `?`.
pub(crate) fn seam_for(platform: &str) -> Result<&'static dyn HostPlatform, Failure> {
    agentspace_platforms::for_platform(platform).ok_or_else(|| {
        let shown: String = platform
            .chars()
            .map(|c| if c.is_control() { '?' } else { c })
            .collect();
        Failure {
            message: format!(
                "agentspace: Platform '{shown}' is not supported; agentspace supports {SUPPORTED}."
            ),
            caller: CallerFailure::NotAvailable,
        }
    })
}

/// The project only when a project alone names this host (D259 H5).
pub(crate) fn linux_arm64_project(key: &HostKey) -> Option<&str> {
    (key.is_linux_arm64() && key.is_default()).then_some(key.project.as_str())
}

/// [`sync`] for the host `key` names (D91, D101): its record is the one whose project and
/// platform are the key's, and every step its platform supplies is the seam's (operator.md, sync;
/// The platform seam). A `linux/arm64` key is [`sync`] of its project, byte for byte. A
/// platform agentspace has no seam for is refused before anything is read or run.
pub fn sync_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    // [`sync`]'s own body, since the pinned pair is called by the integration rig alone (tests.rs,
    // `no_test_calls_the_pinned_pair_but_the_rigs_guarded_two`).
    with_real_seams(|seams| sync_keyed_using(ctx, ca_env, key, say, aws, remote, seams))
}

/// [`sync_keyed`] over [`Seams`].
#[doc(hidden)]
pub fn sync_keyed_using(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    _remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let access = real_access(ctx, ca_env, seams);
    syncing::sync_key(ctx, &access, key, say, aws, seams)
}

/// [`deploy_with_instance_type`] for the host `key` names (D91, D94, D101): a stack it creates on a
/// platform whose seam names an image parameter is given that image, read once with
/// `ssm get-parameter`, the platform's other creation parameters, and its instance type when no
/// `instance_type` is given (operator.md, deploy, step 3). A `linux/arm64` key is today's.
pub fn deploy_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| {
        deploy_keyed_using(ctx, ca_env, key, instance_type, say, aws, remote, seams)
    })
}

/// [`deploy_keyed`] over [`Seams`].
#[doc(hidden)]
#[expect(
    clippy::too_many_arguments,
    reason = "What `deploy_keyed` takes, in its order, and the seams, which only a test gives"
)]
pub fn deploy_keyed_using(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    _remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let platform = seam_for(&key.platform)?;
    // The host is looked up first (a registry that is not valid, or a host with no record, is
    // refused before anything), then its `provision.lock` is tried without waiting and held for the
    // whole life of this `deploy`, its `sync` step included (operator.md, deploy; D67's change
    // note; pin P34).
    let home = deploy::full_home(ctx);
    let hosts = deploy::read_hosts(&home)?;
    registry::find_keyed(&hosts, key)?;
    let held = provision::take_person_lock_keyed(&home, key)?;
    // A stack change can restart the machine. Restore its boot disk first (D268 J10).
    let state = provision::state_dir_for(ctx, &PROCESS_ENV)?;
    boot_return::ensure(aws, &home, &state, key)?;
    // Steps 1 to 5, then step 6: sync, as if run with deploy's own -Quiet; its failure is deploy's.
    deploy::host_stack_keyed(ctx, ca_env, key, platform, instance_type, say, aws, seams)?;
    let access = real_access(ctx, ca_env, seams);
    let plan = syncing::plan_keyed(&Places::new(ctx), key)?;
    syncing::run(
        ctx,
        &access,
        &plan,
        say,
        aws,
        seams,
        &syncing::Invocation::Deploy(&held),
    )
}

/// [`fn@bootstrap`] for the host `key` names (D91, D101): the steps of the platform's bootstrap
/// (operator.md, bootstrap on a Windows host). A `linux/arm64` key is today's.
pub fn bootstrap_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| bootstrap_keyed_using(ctx, ca_env, key, say, aws, remote, seams))
}

/// [`bootstrap_keyed`] over [`Seams`].
#[doc(hidden)]
pub fn bootstrap_keyed_using(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    _remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let access = real_access(ctx, ca_env, seams);
    bootstrap::run_key(ctx, &access, key, say, aws, seams)
}

/// [`fn@provision`] for the host `key` names (D91, D101): every step acts on that host alone, its
/// record, its folder's log and lock, its stack and its platform's steps (operator.md,
/// provision). A `linux/arm64` key is [`fn@provision`] of its project.
pub fn provision_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
) -> Result<(), Failure> {
    with_real_seams(|seams| {
        provision::run_keyed(ctx, ca_env, key, say, aws, remote, seams, &PROCESS_ENV)
    })
}

/// [`provision_keyed`] over [`Seams`], with step 9's driver context built from the context's home
/// alone, as [`provision_using`]'s is.
#[doc(hidden)]
pub fn provision_keyed_using(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let none = |_: &str| None;
    provision::run_keyed(ctx, ca_env, key, say, aws, remote, seams, &none)
}

/// A failure of one of `sync`'s or `deploy`'s own steps, with its exact message.
fn step_failed(message: &str) -> Failure {
    Failure {
        message: message.to_string(),
        caller: CallerFailure::CouldNotReach,
    }
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

/// Reads `%USERPROFILE%\.ssh\id_ed25519.pub`, trimmed (operator.md, deploy, step 1). A missing
/// file fails with `agentspace: <path> does not exist.`, one that cannot be opened or is not UTF-8
/// with `agentspace: Cannot read <path>.`, and an empty one with `agentspace: <path> is empty.`
/// A file of whitespace alone is empty, since the key is read trimmed.
fn read_public_key(places: &Places) -> Result<String, Failure> {
    let path = places.user_public_key();
    let cannot_read = || step_failed(&format!("agentspace: Cannot read {}.", path.display()));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(step_failed(&format!(
                "agentspace: {} does not exist.",
                path.display()
            )));
        }
        Err(_) => return Err(cannot_read()),
    };
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let key = std::str::from_utf8(bytes)
        .map_err(|_| cannot_read())?
        .trim();
    if key.is_empty() {
        return Err(step_failed(&format!(
            "agentspace: {} is empty.",
            path.display()
        )));
    }
    Ok(key.to_string())
}

#[cfg(test)]
mod keyed_tests {
    //! The `_keyed` entry points of E0.12-T03-S03's part 1: a `linux/arm64` key is today's
    //! command for its target, and a key on any other platform names its own host.

    use std::cell::RefCell;

    use agentspace_operator_api::{AwsError, Call, CallerLine, Mode};
    use serde_json::Value;

    use super::*;
    use crate::tests::{Scratch, ctx_in};

    /// An AWS CLI whose every call fails, recording each. Since nothing can succeed, no run here
    /// can reach `sync`'s localswim step or `provision`'s step 9.
    #[derive(Default)]
    struct FailingAws(RefCell<Vec<String>>);

    impl Aws for FailingAws {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            let mut line = vec![call.service, call.operation];
            line.extend(call.args);
            self.0.borrow_mut().push(line.join(" "));
            Err(AwsError::Failed("refused by the test".to_string()))
        }
    }

    /// An ssh and scp whose every start exits 255, recording each.
    #[derive(Default)]
    struct FailingRemote(RefCell<Vec<String>>);

    impl Remote for FailingRemote {
        fn ssh(&self, options: &[&str], remote_command: Option<&str>) -> Result<i32, Failure> {
            self.0
                .borrow_mut()
                .push(format!("ssh {} | {remote_command:?}", options.join(" ")));
            Ok(255)
        }
        fn scp(&self, args: &[&str]) -> Result<i32, Failure> {
            self.0.borrow_mut().push(format!("scp {}", args.join(" ")));
            Ok(255)
        }
    }

    /// Records every line.
    #[derive(Default)]
    struct Lines(RefCell<Vec<String>>);

    impl Say for Lines {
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

    /// What one run did: its failure's message and caller, its AWS calls, its ssh and scp, and
    /// its lines.
    type Outcome = (
        Option<(String, CallerFailure)>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
    );

    /// Runs `run` in a fresh throwaway home at `dir`, with seams that find no `go`, and returns
    /// what it did. The home is emptied first, so two runs in the same `dir` start alike.
    fn outcome(
        dir: &Path,
        run: impl FnOnce(&Context, &dyn Say, &dyn Aws, &dyn Remote, &Seams) -> Result<(), Failure>,
    ) -> Outcome {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let ctx = ctx_in(dir);
        let (say, aws, remote) = (
            Lines::default(),
            FailingAws::default(),
            FailingRemote::default(),
        );
        let clock = SystemClock::new();
        let result =
            Seams::real_except_go_and_clock(&|| None, dir.join("no-localswim"), &clock, |seams| {
                run(&ctx, &say, &aws, &remote, seams)
            });
        (
            result.err().map(|f| (f.message, f.caller)),
            aws.0.take(),
            remote.0.take(),
            say.0.take(),
        )
    }

    /// Writes the project list into the context's home.
    fn write_projects(ctx: &Context, text: &str) {
        let path = agentspace_hosts::projects_path(&deploy::full_home(ctx));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_linux_arm64_key_names_todays_target() {
        assert_eq!(
            linux_arm64_project(&HostKey::linux_arm64("swimcoach")),
            Some("swimcoach")
        );
        assert_eq!(
            linux_arm64_project(&HostKey::linux_arm64("demo")),
            Some("demo")
        );
        for platform in ["linux/amd64", "windows/amd64"] {
            assert_eq!(
                linux_arm64_project(&HostKey::new("swimcoach", platform)),
                None
            );
            assert_eq!(linux_arm64_project(&HostKey::new("demo", platform)), None);
        }
        // The project a key names and the `linux/arm64` key of that project are each other's
        // inverse, which replaces `key_of`'s two assertions (D144 C2).
        for project in ["swimcoach", "demo"] {
            let key = HostKey::linux_arm64(project);
            assert_eq!(linux_arm64_project(&key), Some(project));
            assert_eq!(
                HostKey::linux_arm64(linux_arm64_project(&key).unwrap()),
                key
            );
        }
    }

    /// Each `_keyed` twin of a `linux/arm64` key does what today's function does for its target,
    /// and two projects' keys do different things, so the comparison tells them apart. swimcoach's
    /// key is an ordinary one (D128).
    #[test]
    fn a_linux_arm64_key_runs_todays_command_for_its_target() {
        let scratch = Scratch::new("keyed-today");
        let dir = scratch.path().join("home-run");
        let ca = CaEnv::default();
        let keys = [
            (HostKey::linux_arm64("swimcoach"), "swimcoach"),
            (HostKey::linux_arm64("demo"), "demo"),
        ];
        for (key, target) in &keys {
            let target = *target;
            assert_eq!(
                outcome(&dir, |c, s, a, r, seams| {
                    sync_keyed_using(c, &ca, key, s, a, r, seams)
                }),
                outcome(&dir, |c, s, a, r, seams| {
                    sync_target_using(c, &ca, target, s, a, r, seams)
                }),
                "sync {target:?}"
            );
            assert_eq!(
                outcome(&dir, |c, s, a, r, seams| {
                    deploy_keyed_using(c, &ca, key, Some("m9g.large"), s, a, r, seams)
                }),
                outcome(&dir, |c, s, a, r, seams| {
                    deploy_target_sized_using(c, &ca, target, Some("m9g.large"), s, a, r, seams)
                }),
                "deploy {target:?}"
            );
            assert_eq!(
                outcome(&dir, |c, s, a, r, seams| {
                    bootstrap_keyed_using(c, &ca, key, s, a, r, seams)
                }),
                outcome(&dir, |c, s, a, r, seams| {
                    bootstrap_using(c, &ca, target, s, a, r, seams)
                }),
                "bootstrap {target:?}"
            );
        }
        let demo = HostKey::linux_arm64("demo");
        let today = outcome(&dir, |c, s, a, r, seams| {
            provision_using(c, &ca, "demo", s, a, r, seams)
        });
        let keyed = outcome(&dir, |c, s, a, r, seams| {
            provision_keyed_using(c, &ca, &demo, s, a, r, seams)
        });
        assert_eq!(keyed.0, today.0, "provision's failure");
        assert_eq!(keyed.1, today.1, "provision's AWS calls");
        assert!(keyed.0.is_some(), "provision with no registry fails");
        assert_ne!(
            keyed.0.as_ref().map(|(m, _)| m.as_str()),
            Some(agentspace_platforms::NOT_BUILT)
        );

        // Two projects differ, so each comparison above names its own target.
        let swimcoach = outcome(&dir, |c, s, a, r, seams| {
            sync_target_using(c, &ca, "swimcoach", s, a, r, seams)
        });
        let other = outcome(&dir, |c, s, a, r, seams| {
            sync_target_using(c, &ca, "demo", s, a, r, seams)
        });
        assert_ne!(swimcoach, other);
    }

    /// A key on another platform reads its own record and no other: with no `hosts.json`, which
    /// reads as no hosts (D128), swimcoach's and demo's `linux/amd64` and `windows/amd64` hosts
    /// have none, and each command but `provision` fails with the "has no host" message naming the
    /// host by its host name and its `provision` command with `-Platform`, before any call, ssh,
    /// scp or line (operator.md, From the command line; Messages).
    #[test]
    fn a_key_on_another_platform_has_its_own_record_and_names_its_host() {
        let scratch = Scratch::new("keyed-no-record");
        let dir = scratch.path().join("home-run");
        let ca = CaEnv::default();
        for (platform, part) in [
            ("linux/amd64", "linux-amd64"),
            ("windows/amd64", "windows-amd64"),
        ] {
            for project in ["swimcoach", "demo"] {
                let key = HostKey::new(project, platform);
                let want: Outcome = (
                    Some((
                        format!(
                            "agentspace: Project '{project}.{part}' has no host; provision -Host {project} -Platform {platform} makes one."
                        ),
                        CallerFailure::CouldNotReach,
                    )),
                    vec![],
                    vec![],
                    vec![],
                );
                let runs: Vec<Outcome> = vec![
                    outcome(&dir, |c, s, a, r, seams| {
                        sync_keyed_using(c, &ca, &key, s, a, r, seams)
                    }),
                    outcome(&dir, |c, s, a, r, seams| {
                        deploy_keyed_using(c, &ca, &key, None, s, a, r, seams)
                    }),
                    outcome(&dir, |c, s, a, r, seams| {
                        bootstrap_keyed_using(c, &ca, &key, s, a, r, seams)
                    }),
                ];
                for (n, run) in runs.into_iter().enumerate() {
                    assert_eq!(run, want, "{project} on {platform}, entry {n}");
                }
            }
        }
    }

    /// A platform agentspace has no seam for is refused by every `_keyed` entry point with the
    /// unsupported platform's message, before anything is read or run.
    #[test]
    fn a_key_on_an_unsupported_platform_is_refused_before_anything() {
        let scratch = Scratch::new("keyed-unsupported");
        let dir = scratch.path().join("home-run");
        let ca = CaEnv::default();
        let key = HostKey::new("demo", "windows/arm64");
        let want: Outcome = (
            Some((
                "agentspace: Platform 'windows/arm64' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.".to_string(),
                CallerFailure::NotAvailable,
            )),
            vec![],
            vec![],
            vec![],
        );
        let runs: Vec<Outcome> = vec![
            outcome(&dir, |c, s, a, r, seams| {
                sync_keyed_using(c, &ca, &key, s, a, r, seams)
            }),
            outcome(&dir, |c, s, a, r, seams| {
                deploy_keyed_using(c, &ca, &key, None, s, a, r, seams)
            }),
            outcome(&dir, |c, s, a, r, seams| {
                bootstrap_keyed_using(c, &ca, &key, s, a, r, seams)
            }),
            outcome(&dir, |c, s, a, r, seams| {
                provision_keyed_using(c, &ca, &key, s, a, r, seams)
            }),
        ];
        for (n, run) in runs.into_iter().enumerate() {
            assert_eq!(run, want, "entry {n}");
        }
        assert!(!dir.join("home").join(".agentspace").exists());
    }

    /// `provision` on another platform checks the project list by platform (operator.md,
    /// provision, step 1): an entry that does not approve the platform is refused, naming the
    /// project and the platform, writing nothing; one that approves it goes on to its run.
    #[test]
    fn provision_checks_the_project_list_by_platform() {
        let scratch = Scratch::new("keyed-provision-list");
        let ca = CaEnv::default();
        let key = HostKey::new("demo", "linux/amd64");

        let dir = scratch.path().join("home-refused");
        let refused = outcome(&dir, |c, s, a, r, seams| {
            write_projects(
                c,
                r#"{"version":0,"projects":[{"name":"demo","approved":"2026-11-20"}]}"#,
            );
            provision_keyed_using(c, &ca, &key, s, a, r, seams)
        });
        let list = agentspace_hosts::projects_path(&deploy::full_home(&ctx_in(&dir)));
        assert_eq!(
            refused.0,
            Some((
                format!(
                    "agentspace: Project 'demo' has no host on linux/amd64, and {} does not approve that platform for it, so no host is made for it.",
                    list.display()
                ),
                CallerFailure::CouldNotReach,
            ))
        );
        assert!(refused.1.is_empty());
        let hosts = dir.join("home").join(".agentspace").join("hosts");
        assert!(!hosts.exists(), "A refused run writes no host's folder");

        // Approved: the run begins in the host's own folder, by its host name.
        let dir = scratch.path().join("home-approved");
        let approved = outcome(&dir, |c, s, a, r, seams| {
            write_projects(
                c,
                r#"{"version":0,"projects":[{"name":"demo","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-26"}]}]}"#,
            );
            provision_keyed_using(c, &ca, &key, s, a, r, seams)
        });
        assert!(approved.0.is_some());
        assert!(
            approved
                .3
                .contains(&"progress: Provisioning the host of 'demo.linux-amd64'...".to_string()),
            "{:?}",
            approved.3
        );
        let folder = dir.join("home").join(".agentspace").join("hosts");
        assert!(
            folder
                .join("demo.linux-amd64")
                .join("provision.log")
                .is_file()
        );
        assert!(!folder.join("demo").exists());
        let record = agentspace_hosts::read(&deploy::full_home(&ctx_in(&dir))).unwrap();
        let host = agentspace_hosts::host_for_keyed(&record, &key).unwrap();
        assert_eq!(host.stack, "agentspace-linux-amd64-host-demo");
        assert_eq!(host.platform.as_deref(), Some("linux/amd64"));
    }
}
