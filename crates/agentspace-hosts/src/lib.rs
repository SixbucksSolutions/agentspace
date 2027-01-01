//! agentspace-hosts (docs/decisions.md, D45, D54, D55, D56, D63).
//!
//! The host registry (`hosts.json`) and its lock, the project list (`projects.json`), every path of
//! a host's folder, a host's provisioning run lock, the guard's log and lock, the log of what
//! asked for each start, `start.log` ([`log_start`]; docs/state.md, The host registry, The project
//! list, A host's folder, The guard's files and Concurrency; D171 G3, D172 K12), and the marks
//! `retire` makes in agentspace's `known_hosts` ([`mark_known_hosts`]; D252 A11, #0682). RFC 2119
//! keywords in this crate's comments, and the capitals are load-bearing.
//!
//! A library crate: it never writes to stdout or stderr, and it never panics on bad input. Every
//! function takes the home folder, which is the value of `USERPROFILE` made full by the caller: the
//! crate reads no environment variable, so a check runs it against a throwaway home. The registry,
//! its lock, the project list and a host's folder all live under `<home>\.agentspace`, and are
//! never moved by `AGENTSPACE_STATE_DIR` (docs/state.md, What moves which files).
//!
//! From v1.23 a host key includes the project, platform and hostname (D259, docs/state.md, "A host's
//! platform and names"), D101's [`HostKey`], whose methods give its names. **Every function that
//! takes a project alone keeps its v0.11 signature and means the project's default `linux/arm64` host**,
//! byte for byte as before; each has a twin named `<name>_keyed` that takes a `&HostKey`.
//!
//! The Windows locks are the contract's: a file opened with share mode 0. On any other system the
//! same interface builds with an advisory lock, which is not the contract's (docs/state.md, D8).
//!
//! **Only `process_table` MAY use `unsafe`**: it reads the running processes on Windows, for the
//! names `start.log` gives, and every other module has none.

#![deny(unsafe_code)]

// Built on every system so that its tests run on each, and called on Windows alone.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "Only `process_table` reads processes, on Windows")
)]
mod ancestors;
mod error;
mod folder;
mod guardlock;
mod json;
mod key;
mod knownhosts;
mod limit_requests;
mod model;
mod paths;
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "The one module that calls Windows, for the names of the processes above"
)]
mod process_table;
pub use limit_requests::{deliver_limits, note_limit};
mod projects;
mod registry;
mod runlock;
mod runrefused;
mod startlog;
mod sys;

pub use error::{Failure, HostsError, Invalid, ProjectsError};
pub use guardlock::{GuardLock, guard_is_running, try_guard_lock};
pub use key::{
    HostKey, LINUX_ARM64, default_host, is_host_name_form, is_host_platform, lease_key,
    lease_on_host, platform_in_name,
};
pub use knownhosts::{FoundLine, Marked, lines_found, mark_known_hosts, remove_known_hosts_old};
pub use model::{
    ABSENT, Fingerprint, Host, HostState, Hosts, host_alias, host_for, host_for_keyed,
    is_normalized_project, stack_name, target_for, target_for_keyed,
};
pub use paths::{
    agentspace_dir, guard_lock_path, guard_log_path, host_cert_path, host_cert_path_keyed,
    host_dir, host_dir_keyed, host_key_path, host_key_path_keyed, host_log_path,
    host_log_path_keyed, host_run_lock_path, host_run_lock_path_keyed, host_run_refused_path_keyed,
    host_stamp_path, host_stamp_path_keyed, hosts_dir, hosts_lock_path, hosts_path,
    known_hosts_old_path, known_hosts_path, projects_path, start_log_path,
};
pub use projects::{
    ApprovedPlatform, NewProject, Project, ProjectLimits, Projects, add_project, is_approved,
    is_listed, platform_place, read_projects, set_disks_end, set_limits,
};
pub use registry::{
    CopiesLock, HostsLock, lock, lock_copies, read, remove_full_run_keyed,
    set_full_run_alone_keyed, set_full_run_keyed, set_instance, set_instance_keyed,
    set_instance_type, set_instance_type_keyed, set_last_success_at, set_last_success_at_keyed,
    try_lock, write,
};
pub use runlock::{
    RunLock, existing_run_lock_keyed, run_is_running, run_is_running_keyed, try_run_lock,
    try_run_lock_keyed,
};
pub use runrefused::{
    DiskFault, DiskWhy, RunNote, SetupCause, is_reason_code, is_zone_name, read_run_note,
    remove_run_note, write_run_note,
};
pub use startlog::{StartAlias, StartAsked, StartProgram, log_start};
