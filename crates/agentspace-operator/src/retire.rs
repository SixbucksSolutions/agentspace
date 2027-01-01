//! `retire` (docs/operator.md, retire; D104): removes one host for good, its stack by
//! CloudFormation's delete, waited on to the end, then its boot resources, laptop files and record.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Every refusal comes before any call to AWS, and changes no file** (pin P3): the
//!   confirmation is the command line's ([`crate::parse`]), and this module refuses a
//!   `provision.lock` still held after a wait of 60 seconds (step 3; D252 A11) and a live lease of
//!   the host's project on its platform (step 4).
//!   **The one exception is step 4a's, from v1.15** (D206 E5, D209 X14): once step 4 has found no
//!   live lease and let go of its lock, one read of the disks the host's project added, and a host that
//!   has one, or whose disks cannot be read, is refused, still before the first change.
//! - **The first change is step 5's removal of the record's `instance_type`**, under `hosts.lock`
//!   taken within the lease state lock, both released before any call to AWS, so that a lease made
//!   while the stack is deleted answers `pending`, never `ready` (pin P16).
//! - **The host's `provision.lock` is held for the command's whole life**, from step 3 to step 11.
//! - **Every step finds its work done or does it** (pin P5), so a rerun after any failure finishes.
//! - **`ssh-keygen` is the real `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe`**, by its full path
//!   and through no seam (pin P18), and only finds the host's lines in agentspace's `known_hosts`:
//!   they are made comments in place, by [`agentspace_hosts::mark_known_hosts`] (D252 A11, #0682). The AWS
//!   CLI is the pinned [`Aws`], the test seam's included.
//! - Nothing is written to stdout: every line goes through the pinned `Say`, so `-Quiet` hides every
//!   line that is not a failure (pin P20).

mod boot;

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use agentspace_hosts::{
    Host, HostKey, Marked, RunLock, host_dir_keyed, host_run_lock_path_keyed, known_hosts_old_path,
    known_hosts_path,
};
use agentspace_operator_api::{Aws, AwsError, Call, CallerFailure, Failure, Output};
use agentspace_sync::host_key::{self, Look};
use serde_json::Value;

use crate::cache::{read_registry, registry_failure};
use crate::commands::{Parts, checked_record};
use crate::desktop::viewer::{FILE_END, FILE_START};
use crate::status;

/// The pause after each check of the delete's wait (pin P4).
pub(crate) const PAUSE: Duration = Duration::from_secs(10);
/// The delete's wait's deadline, counted from the wait's start (pin P4).
pub(crate) const DEADLINE: Duration = Duration::from_secs(30 * 60);

/// How long step 3 waits for a held `provision.lock` (D252 A11): the stop that a release asks holds
/// it for some seconds.
pub(crate) const LOCK_WAIT: Duration = Duration::from_secs(60);
/// The pause between step 3's tries.
const LOCK_PAUSE: Duration = Duration::from_secs(1);
/// How step 3's failure ends: what this command did not do.
const NOT_RUN: &str = "the retire did not run";

/// How `retire`'s refusal of a live lease ends.
const NOT_RETIRED: &str = "is not retired";

/// ERROR_SHARING_VIOLATION: another program has the file open with no sharing of delete.
const SHARING_VIOLATION: i32 = 32;

/// The files of a host's folder that `retire` removes, but its `provision.lock` (operator.md,
/// retire, step 9.3; state.md, A host's folder). Every other file there is a person's (pin P20).
const FOLDER_FILES: [&str; 8] = [
    "boot-disk.json",
    "id_ed25519",
    "id_ed25519.pub",
    "id_ed25519-cert.pub",
    "provision.log",
    "localswim-pushed.json",
    "install-warnings",
    "run-refused",
];

pub(crate) fn fail(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::Same,
    }
}

fn cannot_remove(path: &Path) -> Failure {
    fail(format!("agentspace: Cannot remove {}.", path.display()))
}

/// A fragment of text as a message carries it: each control character a space, trimmed, Rust's
/// ` (os error <n>)` dropped, and no closing period.
pub(crate) fn fragment(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    without_os_error(text.trim())
        .trim()
        .trim_end_matches('.')
        .to_string()
}

/// `text` without one trailing ` (os error <digits>)`, the suffix Rust's `io::Error` adds.
fn without_os_error(text: &str) -> &str {
    const OPEN: &str = " (os error ";
    if let Some(body) = text.strip_suffix(')')
        && let Some(open) = body.rfind(OPEN)
    {
        let code = &body[open + OPEN.len()..];
        if !code.is_empty() && code.bytes().all(|b| b.is_ascii_digit()) {
            return &text[..open];
        }
    }
    text
}

/// A status as a message shows it: each control character written `?`.
fn shown(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Whether anything of the host's was removed, for [A host with no record]'s last line.
#[derive(Default)]
struct Tally {
    removed: bool,
}

/// `retire` of the host `key`, whose command line passed every check, its own two included, and
/// whose home and system folder are known (steps 2 to 12, or the path of a host with no record).
pub(crate) fn retire(parts: &Parts, key: &HostKey) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    // Step 2: the record, read without the registry's lock.
    let recorded = checked_record(&read_registry(home)?, key)?.is_some();
    // Step 3: provision.lock, held until step 11. A host with no record whose folder is missing has
    // no lock to take, and its folder is not made.
    if !recorded && !host_dir_keyed(home, key).is_dir() {
        return no_record(parts, key, None, false);
    }
    let lock_was_there = host_run_lock_path_keyed(home, key).is_file();
    let run_lock = wait_for_run_lock(parts, key)?;
    // The record again, now that nothing else changes the host: the command that held the lock MAY
    // have removed it, or left the record of a new host, whose files are kept while its lease is live.
    match checked_record(&read_registry(home)?, key)? {
        Some(record) => retire_the_recorded(parts, key, record, run_lock),
        None => no_record(parts, key, Some(run_lock), lock_was_there),
    }
}

/// Steps 4 to 12, for a host with a record, its `provision.lock` held.
fn retire_the_recorded(
    parts: &Parts,
    key: &HostKey,
    record: &Host,
    run_lock: RunLock,
) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    let stack = record.stack.clone();
    // Every call about the stack is made in the host's own region, its record's (D183 R2).
    let region = record.region().to_string();

    // Step 4a: the disks its project added (D206 E5, D209 X14). A host whose lease is live is refused
    // before that call, so step 4's check is made here too, its lock let go of before the call, and
    // made again below in the one hold step 5 needs.
    drop(refuse_a_live_lease(parts, key, NOT_RETIRED)?);
    crate::disk::refuse_a_host_with_disks(parts, key, &region)?;

    // Steps 4 and 5, under the lease state lock, released before any call to AWS.
    refuse_a_live_lease_then_remove_the_type(parts, key)?;

    // Steps 6 to 8: the stack.
    match read_stack(parts.aws, &region, &stack)? {
        Stack::Gone => parts.say.progress(
            &format!(
                "Stack '{stack}' does not exist; removing the host's record and laptop files."
            ),
            None,
        ),
        Stack::Status(status) if status == "DELETE_IN_PROGRESS" => {
            parts.say.progress(
                &format!("Stack '{stack}' is already being deleted; waiting for it..."),
                None,
            );
            wait_for_the_delete(parts, key, &region, &stack)?;
        }
        Stack::Status(status)
            if status.ends_with("_IN_PROGRESS") && status != "REVIEW_IN_PROGRESS" =>
        {
            return Err(fail(format!(
                "agentspace: Stack '{stack}' is {}; try again once that operation has finished.",
                shown(&status)
            )));
        }
        Stack::Status(_) => {
            parts.say.progress(
                &format!(
                    "Deleting stack '{stack}' in {region}, and with it the host's instance and its disk..."
                ),
                None,
            );
            parts
                .aws
                .call(&Call {
                    region: &region,
                    service: "cloudformation",
                    operation: "delete-stack",
                    args: &["--stack-name", &stack],
                    output: Output::Checked,
                })
                .map_err(Failure::from)?;
            wait_for_the_delete(parts, key, &region, &stack)?;
        }
    }

    // Even when the stack was gone on entry, a cut can have left the
    // detached source, a restored volume or a boot snapshot (D268 J19).
    boot::remove(parts, key, record)?;

    // Step 9: the laptop files.
    let mut tally = Tally::default();
    remove_laptop_files(parts, key, &mut tally)?;
    // Step 10: the record, while provision.lock is still held.
    remove_record(home, key)?;
    // Step 11: the lock, then its file, then the folder.
    release_and_remove_the_lock(parts, key, Some(run_lock), true, &mut tally)?;
    // Step 12.
    parts.say.progress(
        &format!(
            "Retired '{}': its stack '{stack}', its record and its laptop files are gone.",
            key.host_name()
        ),
        None,
    );
    say_tailscale(parts, key);
    Ok(())
}

/// The last lines of a Windows host's retire (D208 S11): where to remove its device from Tailscale.
/// agentspace asks Tailscale nothing here, so they are said whether or not the host had joined.
fn say_tailscale(parts: &Parts, key: &HostKey) {
    for line in tailscale_lines(key) {
        parts.say.progress(&line, None);
    }
}

/// [`say_tailscale`]'s two lines, and none for a Linux host, which never joins.
fn tailscale_lines(key: &HostKey) -> Vec<String> {
    if key.platform != "windows/amd64" {
        return Vec::new();
    }
    vec![
        format!(
            "If this host had joined Tailscale, its device '{}' is still listed there; agentspace does not remove it.",
            key.tailscale_name()
        ),
        "Remove it in Tailscale's admin console, if it is there: https://console.tailscale.com/admin/machines".to_string(),
    ]
}

/// [A host with no record]: no AWS call and no write to the host registry; step 9's removals and step
/// 11's, and one last line (pins P8 and P14). `run_lock` is the host's `provision.lock`, and `None`
/// only when its folder is missing; `lock_was_there` says whether the lock's file was there before.
fn no_record(
    parts: &Parts,
    key: &HostKey,
    run_lock: Option<RunLock>,
    lock_was_there: bool,
) -> Result<(), Failure> {
    let mut tally = Tally::default();
    remove_laptop_files(parts, key, &mut tally)?;
    release_and_remove_the_lock(parts, key, run_lock, lock_was_there, &mut tally)?;
    let name = key.host_name();
    let line = if tally.removed {
        format!("Host '{name}' had no record; removed the laptop files it left.")
    } else {
        format!("Host '{name}' has no record; there is nothing to retire.")
    };
    parts.say.progress(&line, None);
    if tally.removed {
        say_tailscale(parts, key);
    }
    Ok(())
}

/// The host's `provision.lock`, one try, creating the host's folder and the file when they are
/// missing, as a person's `deploy` takes it: `disk`'s way, which waits for nothing. `outcome` ends
/// the refusal of a held one: what the command that asked did not do.
pub(crate) fn take_run_lock(home: &Path, key: &HostKey, outcome: &str) -> Result<RunLock, Failure> {
    try_run_lock(home, key)?.ok_or_else(|| lock_is_held(key, outcome))
}

/// Step 3: the host's `provision.lock`, taken as [`take_run_lock`] takes it, but one that another
/// program holds is tried again once a second for up to 60 seconds (D252 A11, #0682), with one line
/// that says so. Nothing else is held while it waits, so the order of the locks holds
/// (docs/state.md, The order of the locks).
fn wait_for_run_lock(parts: &Parts, key: &HostKey) -> Result<RunLock, Failure> {
    let started = parts.clock.now();
    let mut said = false;
    loop {
        if let Some(lock) = try_run_lock(&parts.ctx.home, key)? {
            return Ok(lock);
        }
        let elapsed = parts.clock.now().saturating_sub(started);
        if elapsed >= LOCK_WAIT {
            return Err(lock_is_held(key, NOT_RUN));
        }
        if !said {
            said = true;
            parts.say.progress(
                &format!(
                    "Another command is working on host '{}'; waiting up to {} seconds for it...",
                    key.host_name(),
                    LOCK_WAIT.as_secs()
                ),
                None,
            );
        }
        parts.clock.sleep(LOCK_PAUSE.min(LOCK_WAIT - elapsed));
    }
}

/// One try of the host's `provision.lock`: `None` when another program holds it.
fn try_run_lock(home: &Path, key: &HostKey) -> Result<Option<RunLock>, Failure> {
    agentspace_hosts::try_run_lock_keyed(home, key).map_err(|e| {
        fail(format!(
            "agentspace: Cannot take {}: {}.",
            host_run_lock_path_keyed(home, key).display(),
            fragment(&e.to_string())
        ))
    })
}

fn lock_is_held(key: &HostKey, outcome: &str) -> Failure {
    fail(format!(
        "agentspace: A provisioning run or deploy for '{}' is already running; {outcome}.",
        key.host_name()
    ))
}

/// Step 4: a lockless check that the lease state file exists, a missing one refused as the
/// guard refuses it, with no lock taken, so the refusal leaves no `leases.lock` and no state folder
/// behind (pins P19 and P24); the lease state lock, waited for up to its 30 seconds, with
/// `provision`'s step 4.1's two messages; the lease state file read whole under it, refused there
/// too when it vanished meanwhile; a live lease of the project on the platform refused. With none,
/// the lock is given back still held. `outcome` ends the refusal: what became of the host. `disk` asks here too,
/// before it stops a host that does not answer.
pub(crate) fn refuse_a_live_lease(
    parts: &Parts,
    key: &HostKey,
    outcome: &str,
) -> Result<agentspace_state::LockGuard, Failure> {
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    if matches!(
        agentspace_state::is_there(&state_dir.join("leases.json")),
        Ok(false)
    ) {
        return Err(fail(status::unreadable_message(
            &state_dir,
            "the file does not exist",
        )));
    }
    let lease_lock = take_lease_lock(&state_dir)?;
    let now = status::unix_seconds(parts.clock.utc_now());
    let view = status::read_leases(&state_dir, now)
        .map_err(|reason| fail(status::unreadable_message(&state_dir, &reason)))?;
    if view.live(key) > 0 {
        return Err(fail(format!(
            "agentspace: Project '{}' has a live lease on {}, so its host '{}' {outcome}.",
            key.project,
            key.platform,
            key.host_name()
        )));
    }
    Ok(lease_lock)
}

/// Steps 4 and 5: step 4's check, then, within the same hold of the lease state lock, `hosts.lock`,
/// and the record's `instance_type` removed. `hosts.lock` is released first, then the lease state
/// lock (pins P3 and P16).
fn refuse_a_live_lease_then_remove_the_type(parts: &Parts, key: &HostKey) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    let lease_lock = refuse_a_live_lease(parts, key, NOT_RETIRED)?;
    let held = agentspace_hosts::lock(home).map_err(|e| registry_failure(home, e))?;
    let mut hosts = read_registry(home)?;
    if let Some(record) = hosts.hosts.iter_mut().find(|h| h.is_for(key))
        && record.instance_type.is_some()
    {
        record.instance_type = None;
        agentspace_hosts::write(home, &hosts, &held).map_err(|e| registry_failure(home, e))?;
    }
    drop(held);
    drop(lease_lock);
    Ok(())
}

/// The lease state lock, `<state folder>\leases.lock`, as `provision`'s step 4.1 takes it.
pub(crate) fn take_lease_lock(state_dir: &Path) -> Result<agentspace_state::LockGuard, Failure> {
    let path = state_dir.join("leases.lock");
    agentspace_state::lock(state_dir).map_err(|e| match e {
        agentspace_state::StoreError::Busy => fail(format!(
            "agentspace: The lease state lock {} is held by another program; try again.",
            path.display()
        )),
        agentspace_state::StoreError::CannotLock(why)
        | agentspace_state::StoreError::Unreadable(why)
        | agentspace_state::StoreError::NotValid(why)
        | agentspace_state::StoreError::Unwritable(why) => fail(format!(
            "agentspace: Cannot take {}: {}.",
            path.display(),
            fragment(&why)
        )),
    })
}

/// What `cloudformation describe-stacks` says of the stack (operator.md, Calls by command).
enum Stack {
    /// No stack, or `DELETE_COMPLETE`.
    Gone,
    /// Any other `Stacks[0].StackStatus`.
    Status(String),
}

/// Retirement can remove the only boot snapshot. Only this stack's exact
/// absence or its single, complete DELETE_COMPLETE row permits cleanup.
fn read_stack(aws: &dyn Aws, region: &str, stack: &str) -> Result<Stack, Failure> {
    let answer = match aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", stack],
        output: Output::Json,
    }) {
        Ok(answer) => answer,
        Err(AwsError::Failed(text))
            if text
                .trim_end()
                .ends_with(&format!("Stack with id {stack} does not exist")) =>
        {
            return Ok(Stack::Gone);
        }
        Err(e) => return Err(Failure::from(e)),
    };
    match answer.pointer("/Stacks/0/StackStatus").and_then(Value::as_str) {
        Some(_) if !answer["NextToken"].is_null()
            || answer["Stacks"].as_array().is_none_or(|rows| rows.len() != 1)
            || answer["Stacks"][0]["StackName"] != stack => Err(fail(
                "agentspace: The answer from cloudformation describe-stacks did not identify just the requested stack.".into(),
            )),
        Some("DELETE_COMPLETE") => Ok(Stack::Gone),
        Some(status) => Ok(Stack::Status(status.to_string())),
        None => Err(fail(
            "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
                .to_string(),
        )),
    }
}

/// The command line `retire` suggests on failure. Only the original Linux arm64 host
/// omits `-Platform` (D260 P2).
fn rerun_line(key: &HostKey) -> String {
    if key.is_linux_arm64() && key.is_default() {
        format!(
            "agentspace-operator retire -Host {} -Confirm {}",
            key.operator_host(),
            key.host_name()
        )
    } else {
        format!(
            "agentspace-operator retire -Host {} -Platform {} -Confirm {}",
            key.operator_host(),
            key.platform,
            key.host_name()
        )
    }
}

/// Step 8: the operator's own poll of the delete (pin P4). The first check is at once; a
/// 10-second pause follows each check that did not end the wait; the 30-minute deadline, counted
/// from the wait's start, is tested after each such check, and the last pause is cut short to end
/// on it. It prints nothing while it waits.
fn wait_for_the_delete(
    parts: &Parts,
    key: &HostKey,
    region: &str,
    stack: &str,
) -> Result<(), Failure> {
    let started = parts.clock.now();
    loop {
        match read_stack(parts.aws, region, stack)? {
            Stack::Gone => {
                parts
                    .say
                    .progress(&format!("Stack '{stack}' is deleted."), None);
                return Ok(());
            }
            Stack::Status(status) if status == "DELETE_IN_PROGRESS" => {}
            Stack::Status(status) if status == "DELETE_FAILED" => {
                return Err(fail(format!(
                    "agentspace: Stack '{stack}' is DELETE_FAILED; the host's record and laptop files are kept. Read its events, fix the cause, then run '{}' again.",
                    rerun_line(key)
                )));
            }
            Stack::Status(status) => {
                return Err(fail(format!(
                    "agentspace: Stack '{stack}' is {}, not being deleted; the host's record and laptop files are kept. Look at its events.",
                    shown(&status)
                )));
            }
        }
        let elapsed = parts.clock.now().saturating_sub(started);
        if elapsed >= DEADLINE {
            return Err(fail(format!(
                "agentspace: Stack '{stack}' is still DELETE_IN_PROGRESS after 30 minutes; the host's record and laptop files are kept. Run '{}' again to go on waiting.",
                rerun_line(key)
            )));
        }
        parts.clock.sleep(PAUSE.min(DEADLINE - elapsed));
    }
}

/// Removes one file: an absent one counts as removed, and is no change (pin P5). One that another program
/// has open is waited for, since each ssh that starts reads every alias file (#0681).
fn remove_file(path: &Path, tally: &mut Tally) -> Result<(), Failure> {
    match agentspace_alias::while_held(agentspace_alias::is_held, || fs::remove_file(path)) {
        Ok(()) => {
            tally.removed = true;
            Ok(())
        }
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(()),
        Err(_) => Err(cannot_remove(path)),
    }
}

/// Whether `name` is `<prefix><hex><suffix>`, `<hex>` one or more hexadecimal digits.
pub(crate) fn is_temporary(name: &str, prefix: &str, suffix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(suffix))
        .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The names in a folder, sorted; a missing folder, or a file where it belongs, holds none.
fn names_in(dir: &Path) -> Result<Vec<String>, Failure> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new());
        }
        Err(_) => return Err(cannot_remove(dir)),
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect();
    names.sort();
    Ok(names)
}

/// Step 9: the operator alias and its temporary files, the host's lines in agentspace's
/// known-hosts file, made comments, then the files of the host's folder but its `provision.lock`, in that order
/// (pins P5, P6, P18 and P20).
fn remove_laptop_files(parts: &Parts, key: &HostKey, tally: &mut Tally) -> Result<(), Failure> {
    remove_alias(parts, key, tally)?;
    remove_host_key(parts, key, tally)?;
    remove_folder_files(&parts.ctx.home, key, tally)
}

/// Step 9.1: `<ssh folder>\agentspace.d\<host alias>` when its first line is this host's owner
/// mark, and each `<ssh folder>\<host alias>.agentspace-tmp-<hex>` whose first line is too. A file
/// there with another first line, and anything that is not a file, a link included, is left as it
/// is, never followed, with a `Left` line. The `Include` line is never touched.
fn remove_alias(parts: &Parts, key: &HostKey, tally: &mut Tally) -> Result<(), Failure> {
    let ssh_dir = parts.reach.ssh_dir(parts.ctx);
    let alias = key.operator_alias();
    let mut paths = vec![ssh_dir.join("agentspace.d").join(&alias)];
    let prefix = format!("{alias}.agentspace-tmp-");
    paths.extend(
        names_in(&ssh_dir)?
            .into_iter()
            .filter(|name| is_temporary(name, &prefix, ""))
            .map(|name| ssh_dir.join(name)),
    );
    for path in paths {
        remove_if_this_hosts_alias(parts, key, &path, tally)?;
    }
    Ok(())
}

fn remove_if_this_hosts_alias(
    parts: &Parts,
    key: &HostKey,
    path: &Path,
    tally: &mut Tally,
) -> Result<(), Failure> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(());
        }
        Err(_) => return Err(cannot_remove(path)),
    };
    let mine = meta.file_type().is_file()
        && fs::read(path)
            .map_err(|_| cannot_remove(path))
            .map(|bytes| {
                agentspace_alias::host_owner_mark(&bytes).as_deref()
                    == Some(key.host_name().as_str())
            })?;
    if mine {
        remove_file(path, tally)
    } else {
        parts.say.progress(
            &format!(
                "Left {}: it is not agentspace's alias for '{}'.",
                path.display(),
                key.host_name()
            ),
            None,
        );
        Ok(())
    }
}

/// `<tool output>` on one line: each line trimmed, the empty ones dropped, joined by a space.
fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Step 9.2: the host's lines in `%USERPROFILE%\.agentspace\known_hosts` (pins P6 and P18; D252 A11,
/// #0682). The real `ssh-keygen -F` finds them ([`host_key::look`]), and each is then made a comment in place,
/// when it is still what `-F` printed. Then `known_hosts.old` is removed when it is there, whoever left it: a
/// person's `ssh-keygen -R`, or a `retire` of a build before v1.20.
///
/// **Another program MAY have the file open at that moment**, on Windows an ssh that adds a key among them, so
/// a look that fails and a line that moved are tried again for 10 seconds. After that `retire` fails with the record
/// kept, so that the same command finishes it: a key that stayed would have every alias refuse the next host of
/// this name, whose key is another.
fn remove_host_key(parts: &Parts, key: &HostKey, tally: &mut Tally) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    let path = known_hosts_path(home);
    let alias = key.operator_alias();
    let failed = |output: &str| {
        fail(format!(
            "agentspace: Could not remove the host key of '{alias}' from {}: {}",
            path.display(),
            one_line(output)
        ))
    };
    let started = parts.clock.now();
    loop {
        let over = parts.clock.now().saturating_sub(started) >= host_key::LOOK_WAIT;
        match host_key::look(parts.ctx, &alias).map_err(|e| failed(&e))? {
            Look::NotThere => break,
            Look::Found(lines) => {
                let marked = agentspace_hosts::mark_known_hosts(home, &lines)
                    .map_err(|e| failed(&e.to_string()))?;
                if marked == Marked::All {
                    tally.removed |= !lines.is_empty();
                    break;
                }
                if over {
                    return Err(failed("another program keeps changing the file"));
                }
            }
            Look::Failed(output) if over => return Err(failed(&output)),
            Look::Failed(_) => {}
        }
        parts.clock.sleep(host_key::LOOK_PAUSE);
    }
    tally.removed |= agentspace_hosts::remove_known_hosts_old(home)
        .map_err(|_| cannot_remove(&known_hosts_old_path(home)))?;
    Ok(())
}

/// Step 9.3: exactly the files state.md names in the host's folder, and the temporary files beside
/// them, but its `provision.lock`. Any other file there is a person's, and is left (pin P20).
fn remove_folder_files(home: &Path, key: &HostKey, tally: &mut Tally) -> Result<(), Failure> {
    let dir = host_dir_keyed(home, key);
    for name in FOLDER_FILES {
        remove_file(&dir.join(name), tally)?;
    }
    for name in names_in(&dir)? {
        if is_temporary(&name, "sign-", ".pub")
            || is_temporary(&name, "sign-", "-cert.pub")
            || is_temporary(&name, "localswim-pushed.json.", ".tmp")
            || is_temporary(&name, "boot-disk.json.", ".tmp")
            || is_temporary(&name, FILE_START, FILE_END)
        {
            remove_file(&dir.join(name), tally)?;
        }
    }
    Ok(())
}

/// Step 10: the record whose project and platform are the host's, under `hosts.lock` alone,
/// changing no other record. A record already gone is not an error, and nothing is written then
/// (pins P5 and P13).
fn remove_record(home: &Path, key: &HostKey) -> Result<(), Failure> {
    let held = agentspace_hosts::lock(home).map_err(|e| registry_failure(home, e))?;
    let mut hosts = read_registry(home)?;
    let before = hosts.hosts.len();
    hosts.hosts.retain(|h| !h.is_for(key));
    if hosts.hosts.len() != before {
        agentspace_hosts::write(home, &hosts, &held).map_err(|e| registry_failure(home, e))?;
    }
    Ok(())
}

/// Step 11: releases `provision.lock`, then removes its file, then the host's folder when it is
/// empty (pin P17). A lock file another program has open by then is left, and so is its folder,
/// with one `Left` line; a folder that is not empty is left with its own. Neither is a failure.
/// `count_the_lock` says whether the lock file's removal is a removal of something the host left,
/// which it is not when this run made it (a host with no record).
fn release_and_remove_the_lock(
    parts: &Parts,
    key: &HostKey,
    run_lock: Option<RunLock>,
    count_the_lock: bool,
    tally: &mut Tally,
) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    drop(run_lock);
    let lock_path = host_run_lock_path_keyed(home, key);
    match fs::remove_file(&lock_path) {
        Ok(()) => tally.removed |= count_the_lock,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => {
            parts.say.progress(
                &format!(
                    "Left {}: a provisioning run or deploy for '{}' holds it.",
                    lock_path.display(),
                    key.host_name()
                ),
                None,
            );
            return Ok(());
        }
        Err(_) => return Err(cannot_remove(&lock_path)),
    }
    let dir = host_dir_keyed(home, key);
    match fs::remove_dir(&dir) {
        Ok(()) => tally.removed = true,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => parts.say.progress(
            &format!(
                "Left {}: it holds files that are not agentspace's.",
                dir.display()
            ),
            None,
        ),
        Err(_) => return Err(cannot_remove(&dir)),
    }
    Ok(())
}

#[cfg(test)]
mod tailscale_tests {
    use super::*;

    #[test]
    fn a_windows_hosts_last_lines_name_its_device_and_a_linux_hosts_has_none() {
        assert_eq!(
            tailscale_lines(&HostKey::new("demo", "windows/amd64")),
            [
                "If this host had joined Tailscale, its device 'demo-windows-amd64' is still listed there; agentspace does not remove it.",
                "Remove it in Tailscale's admin console, if it is there: https://console.tailscale.com/admin/machines",
            ]
        );
        for linux in ["linux/arm64", "linux/amd64"] {
            assert!(tailscale_lines(&HostKey::new("demo", linux)).is_empty());
        }
    }
}

#[cfg(test)]
mod tests;
