//! `sync` for one host, and `sync -All` (docs/operator.md, sync, and Every host at once: `-All`;
//! D46, D49, D50, D55, D91, D94).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **`sync`'s order decides what reaches the host, and MUST be operator.md's steps 1 to 8**: the
//!   CA check before the host is touched, the operator's key, certificate and alias for the host,
//!   the start-and-wait, then the ten calls of its table in that order, each with
//!   its step's message, the first failure ending the command with nothing after it run. Row 6a,
//!   Codex's rules, is the exception: it only warns, and the calls after it still run.
//! - **Every step a platform supplies is its seam's** (operator.md, The platform seam, the sync
//!   row): the host's files and staging folder, the clear, install and folder commands, `CLAUDE.md`'s
//!   path, the command for Codex's rules, the localswim CLI's target, staging path and install, and
//!   the patch wait's document, question and messages. On both Linux platforms those are today's, byte for byte. A platform
//!   whose sync row fails ends the host's part with that failure before the CA check.
//! - **Every connection goes through the host's alias**: `agentspace-host.<host name>`, with that
//!   host's push stamp, in the host's folder named by its host name (D91; pin P3 of v0.12-T03;
//!   D128).
//! - **The host is looked up once, as the command starts**, before any program starts: a registry
//!   that cannot be read, or a host with no record, fails the command at once.
//! - **`sync -All` acts on every record in file order, every platform's**, prints
//!   `Host      <host name> (<stack>), <state>` to stderr before each one whatever `-Quiet` says,
//!   syncs only the `ready` ones, goes on past a host that failed, and ends with `agentspace: <n> of
//!   <m> hosts failed.` when any did. #0034's sign-in message ends it at once. It writes each
//!   platform's host files once, and builds the localswim CLI once per platform, in the first part
//!   that gets to them; the skip message prints once.
//! - **The instance a part's own start and wait found ready is noted for the programs after it**
//!   (`agentspace_run::note_ready_instance`; D171 G7, D172 K13), so their nested `up` does not wait
//!   for it again. It is forgotten as each host's part of `sync -All` begins, before the start step,
//!   and once the install's ssh has returned, however it ended, since an install can start a patch
//!   run that reboots the host; it is noted again when the patch wait has returned, so the warnings'
//!   read-back between the two waits as it always did.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};

use agentspace_box::{Clock, start_and_wait_on};
use agentspace_ca::CaEnv;
use agentspace_hosts::{Host, HostKey, HostState, Hosts};
use agentspace_operator_api::{
    Aws, CallerFailure, Context, Failure, HostPlatform, LocalswimTarget, Remote, SIGN_IN_MESSAGE,
    Say, SyncPlan,
};

use crate::files::{self, Places};
use crate::patch_wait::{self, PatchOutcome};
use crate::registry::{self, RegistryCache};
use crate::{Seams, check, go, host, scp, ssh_to, step_failed, steps, text};

/// The message of a localswim build that failed.
pub(crate) const BUILD_FAILED: &str = "agentspace: Building the localswim CLI failed.";

/// What `sync` and `bootstrap` take from the host they act on.
pub(crate) struct Plan {
    pub(crate) host: Host,
    /// The host's key: its project and its record's platform.
    pub(crate) key: HostKey,
    /// The alias every ssh and scp goes through: the host's operator alias (D47, D91, D128).
    pub(crate) alias: String,
    pub(crate) cache: RegistryCache,
    /// The host's platform seam, or `None` for a record whose platform agentspace has no seam for.
    seam: Option<&'static dyn HostPlatform>,
}

impl Plan {
    pub(crate) fn for_record(places: &Places, host: &Host) -> Plan {
        let key = host.key();
        Plan {
            alias: key.operator_alias(),
            cache: RegistryCache::new(places.home(), host),
            host: host.clone(),
            key,
            seam: agentspace_platforms::for_platform(host.platform()),
        }
    }

    /// The host's platform seam, or the unsupported platform's message.
    pub(crate) fn platform(&self) -> Result<&'static dyn HostPlatform, Failure> {
        match self.seam {
            Some(seam) => Ok(seam),
            None => crate::seam_for(self.host.platform()),
        }
    }

    /// The host's folder name, which its push stamp is under (D91; pin P3 of v0.12-T03).
    fn push_host(&self) -> String {
        self.key.host_name()
    }
}

/// The `linux/arm64` host of `project`, read once as the command starts.
pub(crate) fn plan(places: &Places, project: &str) -> Result<Plan, Failure> {
    let hosts = registry::read(places.home())?;
    let host = registry::find(&hosts, project)?;
    Ok(Plan::for_record(places, &host))
}

/// The host `key` names, read once as the command starts (D91). A platform agentspace has no seam
/// for is refused before the registry is read.
pub(crate) fn plan_keyed(places: &Places, key: &HostKey) -> Result<Plan, Failure> {
    crate::seam_for(&key.platform)?;
    let hosts = registry::read(places.home())?;
    let host = registry::find_keyed(&hosts, key)?;
    Ok(Plan::for_record(places, &host))
}

/// The localswim build, shared by the parts of one `sync -All`.
#[derive(Clone)]
enum Localswim {
    Untried,
    /// Go or the checkout is missing, and the skip message has been printed: every platform skips.
    Skipped,
    /// `go` was found, and the checkout is there.
    Found(PathBuf),
}

/// What the parts of one command share: each platform's host files written out once, and the
/// localswim CLI built once per platform.
pub(crate) struct Shared {
    /// Each folder written, by its name in the command's folder (`system`, `windows`).
    systems: RefCell<Vec<(&'static str, PathBuf)>>,
    /// The CA's derived public key line, written into the command's folder once for all the parts
    /// of one command (step 4).
    ca_line: RefCell<Option<PathBuf>>,
    localswim: RefCell<Localswim>,
    /// Each build tried, by its file name: the built file, or `None` for a build that failed.
    builds: RefCell<Vec<(&'static str, Option<PathBuf>)>>,
}

impl Shared {
    pub(crate) fn new() -> Shared {
        Shared {
            systems: RefCell::new(Vec::new()),
            ca_line: RefCell::new(None),
            localswim: RefCell::new(Localswim::Untried),
            builds: RefCell::new(Vec::new()),
        }
    }

    /// [`Shared::new`] with the localswim CLI of `file_name` built already, as `built`: a test of the other steps
    /// starts no `go` with it, which it MUST NOT do in the library's test process (D162 R2, #0595).
    #[cfg(test)]
    pub(crate) fn with_build(file_name: &'static str, built: PathBuf) -> Shared {
        let shared = Shared::new();
        shared.builds.borrow_mut().push((file_name, Some(built)));
        shared
    }
}

/// The resync's hook (D138 S1, "Ruled a third time for #0350"): after its staged install exited 0,
/// the host's install warnings file is copied back to `copy` with one plain `scp`, and each of its
/// lines is given to `line`, in file order; when the copy or its read failed, `unread` is called
/// once instead. Only a provisioning run's resync is given one: step 6's `sync`, `sync`, `sync
/// -All` and `deploy` copy nothing back.
pub(crate) struct InstallWatch<'a> {
    /// The local copy's path: `install-warnings` in the host's own folder, beside its
    /// `provision.log`.
    pub(crate) copy: &'a Path,
    /// Given each line of the copied file, without its line feed or a carriage return before it.
    pub(crate) line: &'a dyn Fn(&[u8]),
    /// Called once when the file could not be copied back or read.
    pub(crate) unread: &'a dyn Fn(),
}

/// `sync` for `project` over [`Seams`], and how its patch wait ended, which `provision`'s step 6
/// logs.
pub(crate) fn sync_target(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<PatchOutcome, Failure> {
    let places = Places::new(ctx);
    let plan = plan(&places, project)?;
    run(
        ctx,
        ca_env,
        &places,
        &plan,
        say,
        aws,
        remote,
        seams,
        &Shared::new(),
        None,
    )
}

/// `sync` for the host `key` over [`Seams`] (D91), and how its patch wait ended.
pub(crate) fn sync_key(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<PatchOutcome, Failure> {
    sync_key_watching(ctx, ca_env, key, say, aws, remote, seams, None)
}

/// [`sync_key`], with `watch` given the host's install warnings after the staged install exited 0
/// (D138 S1, "Ruled a third time for #0350"; [`install_step`]). Every call's streams, the install's
/// included, are inherited as they are for every other ssh.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_key_watching(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    watch: Option<&InstallWatch<'_>>,
) -> Result<PatchOutcome, Failure> {
    let places = Places::new(ctx);
    let plan = plan_keyed(&places, key)?;
    run(
        ctx,
        ca_env,
        &places,
        &plan,
        say,
        aws,
        remote,
        seams,
        &Shared::new(),
        watch,
    )
}

/// `sync -All` over [`Seams`].
pub(crate) fn sync_all(
    ctx: &Context,
    ca_env: &CaEnv,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
) -> Result<(), Failure> {
    let places = Places::new(ctx);
    let hosts: Hosts = registry::read(places.home())?;
    let total = hosts.hosts.len();
    let shared = Shared::new();
    let mut failed = 0usize;
    for record in &hosts.hosts {
        // The programs of this host's part MUST NOT be given the last one's instance.
        agentspace_run::forget_ready_instance();
        // Whatever `-Quiet` says, so every line after it is that host's. The host is named by its
        // host name, which on `linux/arm64` is its project (pins P12 and P44 of v0.12-T01).
        let _ = writeln!(
            std::io::stderr(),
            "{:<10}{} ({}), {}",
            "Host",
            record.key().host_name(),
            record.stack,
            record.state.as_str()
        );
        if record.state != HostState::Ready {
            say.progress(
                &format!(
                    "Skipping: the host is {}; its next provisioning run syncs it.",
                    record.state.as_str()
                ),
                None,
            );
            continue;
        }
        let plan = Plan::for_record(&places, record);
        // A part whose patch wait ended on `failed` is not a failed part (P21).
        if let Err(failure) = run(
            ctx, ca_env, &places, &plan, say, aws, remote, seams, &shared, None,
        ) {
            // #0034's message ends the command at once: every later host's AWS call would fail the
            // same way.
            if failure.message == SIGN_IN_MESSAGE {
                return Err(failure);
            }
            let _ = writeln!(std::io::stderr(), "{}", failure.message);
            failed += 1;
        }
    }
    if failed > 0 {
        return Err(Failure {
            message: format!("agentspace: {failed} of {total} hosts failed."),
            caller: CallerFailure::CouldNotReach,
        });
    }
    Ok(())
}

/// The name of the folder a platform's host files are written to in the command's folder:
/// `windows` for `windows/amd64`'s `box/windows`, and `system` for both Linux platforms'
/// `box/system` (operator.md, sync on a Windows host; The operator's folder, one per command).
/// Step 3's message names the folder by it too.
fn files_folder_name(platform: &dyn HostPlatform) -> &'static str {
    if platform.platform().starts_with("windows/") {
        "windows"
    } else {
        "system"
    }
}

/// One host's part of `sync`: operator.md's steps 1 to 8, with `plan`'s alias in every call, and
/// the patch wait between rows 4 and 5, each platform step from the host's seam. Returns how the
/// patch wait ended.
#[allow(clippy::too_many_arguments)]
fn run(
    ctx: &Context,
    ca_env: &CaEnv,
    places: &Places,
    plan: &Plan,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    shared: &Shared,
    watch: Option<&InstallWatch<'_>>,
) -> Result<PatchOutcome, Failure> {
    let platform = plan.platform()?;

    // Step 1: the CA, before the host is touched. A missing, half-made, mismatched or loosened CA
    // never becomes a host's trusted CA (D17).
    let fingerprint = (seams.ca_check)(ctx, ca_env)?;

    // Between steps 1 and 2: the operator's key, certificate and alias (operator.md, sync and How
    // the operator reaches a host), whatever the platform's rows then give.
    host::prepare_keyed(ctx, places, &plan.key, platform, seams)?;

    // The platform's rows are read before the host is started: a row that fails ends the part
    // before any AWS call, ssh or scp.
    let rows = platform.sync_plan()?;

    run_from_start(
        ctx,
        places,
        plan,
        platform,
        &rows,
        &fingerprint,
        say,
        aws,
        remote,
        seams,
        shared,
        watch,
    )
}

/// Steps 2 to 8 of one host's part, [`run`]'s, once its CA is checked, its access prepared and its
/// rows read. `fingerprint` is the CA's. It is its own function so that what its programs are given
/// can be checked off Windows, where [`run`] cannot prepare a host's access.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_from_start(
    ctx: &Context,
    places: &Places,
    plan: &Plan,
    platform: &dyn HostPlatform,
    rows: &SyncPlan,
    fingerprint: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    shared: &Shared,
    watch: Option<&InstallWatch<'_>>,
) -> Result<PatchOutcome, Failure> {
    let alias = plan.alias.as_str();

    // Step 2: start the host and wait for it, ending with `Ready: <id>`.
    let instance_id = start_step(ctx, plan, platform, aws, say, seams.clock)?;

    // Step 3: remove the staging folder, then copy the host's files there whole. A failed removal
    // fails before the copy, since a folder left behind would take the copy one level down (D36).
    // The carried files are written out just before the copy, once per platform for all the parts
    // of one command.
    say.progress(
        &format!(
            "Copying box/{} to the instance...",
            files_folder_name(platform)
        ),
        None,
    );
    if let Some(clear) = &rows.clear_command {
        check(
            ssh_to(remote, alias, clear)?,
            "agentspace: Removing the old staging folder on the instance failed.",
        )?;
    }
    let system = host_files(places, seams, shared, platform, rows)?;
    let staging_target = format!("{alias}:{}", rows.staging);
    check(
        scp(remote, &["-r", &text(&system), &staging_target])?,
        "agentspace: Copy to the instance failed.",
    )?;

    // Step 4: the CA's public key into the staging folder. What is copied is the key derived, never
    // the laptop's file as it is: check 4 of step 1 has shown that the laptop file's first two
    // words equal, exactly, those of the public key derived from the CA's private key, so sending
    // exactly those two words and one line feed is sending the derived key, with no comment, no
    // carriage return and no second line for a host to trust (D181 H1).
    say.progress(
        &format!("Copying the agentspace SSH CA's public key ({fingerprint}) to the instance..."),
        None,
    );
    let ca_target = format!("{alias}:{}/agentspace_ca.pub", rows.staging);
    check(
        scp(
            remote,
            &[&text(&ca_file(places, seams, shared)?), &ca_target],
        )?,
        "agentspace: Copying the CA's public key to the instance failed.",
    )?;

    // Step 5: the staged install; the staging folder is removed only if it succeeded. For the
    // resync alone, its warnings are then read back from the host (D138 S1).
    install_step(remote, alias, rows, watch)?;

    // Then, before step 6, the patch wait, only after an install that exited 0 (D61's change,
    // #0163): until the host answers `patched`, or `failed`, which warns and goes on (P21). Its
    // deadline fails `sync` here, with nothing after row 4 run.
    let outcome = patch_wait::wait_on(
        aws,
        plan.host.region(),
        say,
        seams.clock,
        &instance_id,
        alias,
        platform,
    )?;
    // The patch run the install may have started is over, so the host is ready again (D172 K13).
    agentspace_run::note_ready_instance(&instance_id);

    // Step 6: CLAUDE.md, when the laptop has one. The folder step's exit code is not checked
    // (B-34): the copy after it is the check.
    let claude_md = places.claude_md();
    if claude_md.exists() {
        say.progress("Copying ~/.claude/CLAUDE.md to the instance...", None);
        let _ = ssh_to(remote, alias, &rows.claude_folder_command)?;
        let target = format!("{alias}:{}", rows.claude_md_path);
        check(
            scp(remote, &[&text(&claude_md), &target])?,
            "agentspace: Copying CLAUDE.md to the instance failed.",
        )?;
    }

    // Then Codex's rules, with or without a CLAUDE.md on the laptop: the host's file is joined again
    // from what is there now (D197 R3).
    codex_rules(remote, alias, rows, say);

    // Step 7: the localswim CLI, when the laptop can build it, for the host's platform.
    localswim(places, plan, platform, rows, say, remote, seams, shared)?;

    // Step 8: the push over the host's alias, forced, with the host's own stamp. It never fails
    // `sync`.
    let push_host = plan.push_host();
    (seams.push)(ctx, say, &instance_id, alias, &push_host);
    Ok(outcome)
}

/// The exit code with which the host's program says that `~/.codex/AGENTS.md` is not agentspace's.
const RULES_NOT_OURS: i32 = 3;

/// Step 6's second part, row 6a: the host's program joins agentspace's preface and the copied
/// `CLAUDE.md` into the file Codex reads. It never fails `sync`: any exit but 0, ssh's own 255
/// included, and an ssh that cannot be started are one warning, and what follows still runs. A
/// platform with no command runs nothing.
pub(crate) fn codex_rules(remote: &dyn Remote, alias: &str, rows: &SyncPlan, say: &dyn Say) {
    let Some(command) = &rows.codex_rules_command else {
        return;
    };
    match remote.ssh(&["-o", steps::CLEAR_FORWARDS, alias], Some(command)) {
        Ok(0) => {}
        Ok(RULES_NOT_OURS) => say.warning(
            "agentspace: ~/.codex/AGENTS.md on the instance is not agentspace's, so it was left \
             alone and Codex does not get the global rules there.",
        ),
        Ok(_) | Err(_) => say.warning(&format!(
            "agentspace: Codex's rules on the instance could not be brought up to date; sync goes \
             on without them. Check: ssh {alias} agentspace-codex-rules"
        )),
    }
}

/// Step 2 of one host's part: start the host and wait for it, ending with `Ready: <id>`, and return
/// its instance ID. The step is given the host's operator alias, `plan.alias`, which its
/// deadline's hint names (operator.md, From the command line; D144 C1). It is its own function so
/// that its deadline can be checked off Windows, where [`run`] cannot reach it. The instance is
/// noted for the programs after it once the step succeeds, and a failed step leaves none noted.
pub(crate) fn start_step(
    ctx: &Context,
    plan: &Plan,
    platform: &dyn HostPlatform,
    aws: &dyn Aws,
    say: &dyn Say,
    clock: &dyn Clock,
) -> Result<String, Failure> {
    agentspace_run::forget_ready_instance();
    // In the host's own region, its record's (D183 R2).
    start_and_wait_on(
        aws,
        plan.host.region(),
        say,
        clock,
        &plan.cache,
        &plan.host.stack,
        &plan.alias,
        platform,
        &crate::LoggedStart::operator(ctx, &plan.key),
    )
    .inspect(|id| agentspace_run::note_ready_instance(id))
}

/// The message of a staged install that did not exit 0.
const INSTALL_FAILED: &str = "agentspace: Install on the instance failed.";

/// Step 5: the staged install, its streams inherited, which fails with [`INSTALL_FAILED`] unless it
/// exited 0. Only then, and only when `watch` is given and the platform's install keeps a warnings
/// file, are the install's warnings read back from the host ([`read_back_warnings`]; D138 S1,
/// "Ruled a third time for #0350"). A failed install copies nothing back.
///
/// **The instance noted ready is forgotten as soon as the install's ssh has returned, before its exit
/// code is looked at**, so the read-back's connection waits as it always did: the install can have
/// started this boot's patch run, which may reboot the host. A failed install can have started it too,
/// since that is its last step and an ssh cut off after it reads as a failure, so one leaves nothing
/// noted. The caller MUST note the instance again only once the patch wait has returned.
pub(crate) fn install_step(
    remote: &dyn Remote,
    alias: &str,
    rows: &SyncPlan,
    watch: Option<&InstallWatch<'_>>,
) -> Result<(), Failure> {
    let installed = ssh_to(remote, alias, &rows.install_command);
    agentspace_run::forget_ready_instance();
    check(installed?, INSTALL_FAILED)?;
    if let (Some(watch), Some(path)) = (watch, rows.install_warnings_path.as_deref()) {
        read_back_warnings(remote, alias, path, watch);
    }
    Ok(())
}

/// The read-back of the host's install warnings (D138 S1, "Ruled a third time for #0350"): the
/// local copy is removed first, a missing one ignored; then one `scp -o ClearAllForwardings=yes -q
/// <alias>:<path> <copy>`, its streams inherited; then each line of the copy is given to
/// `watch.line`, in file order ([`warning_file_lines`]), and the copy is removed, a failure
/// ignored. An `scp` that cannot be started or does not exit 0, or a copy that cannot be read,
/// calls `watch.unread` once and gives no line. It never fails the step: whatever happens, `sync`
/// goes on.
pub(crate) fn read_back_warnings(
    remote: &dyn Remote,
    alias: &str,
    path: &str,
    watch: &InstallWatch<'_>,
) {
    let _ = remove_if_there(watch.copy);
    let source = format!("{alias}:{path}");
    let copied = matches!(scp(remote, &[&source, &text(watch.copy)]), Ok(true));
    match copied.then(|| std::fs::read(watch.copy).ok()).flatten() {
        Some(bytes) => {
            for line in warning_file_lines(&bytes) {
                (watch.line)(line);
            }
        }
        None => (watch.unread)(),
    }
    let _ = remove_if_there(watch.copy);
}

/// Removes the file at `path`; a file that is not there is not an error.
fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The lines of a copied warnings file, in order: split at each line feed, a carriage return just
/// before it dropped, and a last line with no line feed kept as it is. An empty file has no line.
pub(crate) fn warning_file_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut rest = bytes;
    while let Some(at) = rest.iter().position(|b| *b == b'\n') {
        let line = &rest[..at];
        lines.push(line.strip_suffix(b"\r").unwrap_or(line));
        rest = &rest[at + 1..];
    }
    if !rest.is_empty() {
        lines.push(rest);
    }
    lines
}

/// The file step 4 copies: the CA's derived public key line, `<type> <base64>` and one line feed,
/// written into the command's folder once for all the parts of one command. The line is built from
/// the laptop's checked public key file by [`crate::deploy::ca_key_for_stack`], the same reading the
/// stack's `CaPublicKey` takes (P8).
fn ca_file(places: &Places, seams: &Seams, shared: &Shared) -> Result<PathBuf, Failure> {
    let written = shared.ca_line.borrow().clone();
    if let Some(path) = written {
        return Ok(path);
    }
    let line = crate::deploy::ca_key_for_stack(&places.ca_public_key())?;
    let folder = seams.folder.path(places)?;
    let path = files::write_ca_line(&folder, &line)?;
    *shared.ca_line.borrow_mut() = Some(path.clone());
    Ok(path)
}

/// The host's files written out into the command's folder, once per platform for one command:
/// `<folder>\system\` on Linux and `<folder>\windows\` on Windows, holding exactly the seam's
/// files.
fn host_files(
    places: &Places,
    seams: &Seams,
    shared: &Shared,
    platform: &dyn HostPlatform,
    rows: &SyncPlan,
) -> Result<PathBuf, Failure> {
    let name = files_folder_name(platform);
    let written = shared
        .systems
        .borrow()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, path)| path.clone());
    if let Some(path) = written {
        return Ok(path);
    }
    let folder = seams.folder.path(places)?;
    let path = files::write_system(&folder, name, rows.files)?;
    shared.systems.borrow_mut().push((name, path.clone()));
    Ok(path)
}

/// Step 7: builds (once per platform for the command), copies and installs the localswim CLI.
#[allow(clippy::too_many_arguments)]
fn localswim(
    places: &Places,
    plan: &Plan,
    platform: &dyn HostPlatform,
    rows: &SyncPlan,
    say: &dyn Say,
    remote: &dyn Remote,
    seams: &Seams,
    shared: &Shared,
) -> Result<(), Failure> {
    let alias = plan.alias.as_str();
    let state = shared.localswim.borrow().clone();
    let go_exe = match state {
        Localswim::Skipped => return Ok(()),
        Localswim::Found(go_exe) => go_exe,
        Localswim::Untried => match (seams.find_go)() {
            Some(go_exe) if seams.localswim_checkout.is_dir() => {
                *shared.localswim.borrow_mut() = Localswim::Found(go_exe.clone());
                go_exe
            }
            _ => {
                say.progress(
                    "Skipping the localswim CLI: Go or C:\\Projects\\localswim is missing on the laptop.",
                    None,
                );
                *shared.localswim.borrow_mut() = Localswim::Skipped;
                return Ok(());
            }
        },
    };
    let built = build_once(
        places,
        platform,
        &rows.localswim,
        &go_exe,
        say,
        seams,
        shared,
    )?;
    say.progress("Copying the localswim CLI to the instance...", None);
    let target = format!("{alias}:{}", rows.localswim_staging);
    check(
        scp(remote, &[&text(&built), &target])?,
        "agentspace: Copying the localswim CLI failed.",
    )?;
    check(
        ssh_to(remote, alias, &rows.localswim_install_command)?,
        "agentspace: Installing the localswim CLI failed.",
    )
}

/// The platform's localswim build, made once per command: `Building the localswim CLI for
/// <platform>...`, then `go build` with the platform's `GOOS` and `GOARCH` into its file name in
/// the command's folder. A build that failed fails every later part of its platform at once.
fn build_once(
    places: &Places,
    platform: &dyn HostPlatform,
    target: &LocalswimTarget,
    go_exe: &std::path::Path,
    say: &dyn Say,
    seams: &Seams,
    shared: &Shared,
) -> Result<PathBuf, Failure> {
    let tried = shared
        .builds
        .borrow()
        .iter()
        .find(|(name, _)| *name == target.file_name)
        .map(|(_, built)| built.clone());
    match tried {
        Some(Some(built)) => return Ok(built),
        Some(None) => return Err(step_failed(BUILD_FAILED)),
        None => {}
    }
    say.progress(
        &format!("Building the localswim CLI for {}...", platform.platform()),
        None,
    );
    let folder = seams.folder.path(places)?;
    let out = files::localswim_build(&folder, target);
    if !go::build(go_exe, &seams.localswim_checkout, &out, target) {
        shared.builds.borrow_mut().push((target.file_name, None));
        return Err(step_failed(BUILD_FAILED));
    }
    shared
        .builds
        .borrow_mut()
        .push((target.file_name, Some(out.clone())));
    Ok(out)
}
