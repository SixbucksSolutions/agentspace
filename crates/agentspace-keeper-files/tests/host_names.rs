//! Each host's holder record and ssh log names by D55's names, through the crate's public API
//! (docs/state.md, Another host's holder; docs/keeper.md, Hosts, The hosts of a pass, The holder's
//! log; E0.07-T03-S05, #0154).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. A `linux/arm64` host's
//! names carry its normalized project, swimcoach's included (D128). `src/hosts.rs`'s unit tests
//! cover the rest of the names; this file adds what they do not: the names as the crate exports
//! them, and the bounds of a record name's project.

use agentspace_hosts::HostKey;
use agentspace_keeper_files::{
    holder_record_file_keyed, holder_ssh_log_file_keyed, holder_ssh_log_rotated_file_keyed,
    host_of_holder_record_file,
};

/// D55: each host's holder record and log are named by its project, swimcoach's included (D128).
#[test]
fn each_hosts_files_are_named_by_its_project() {
    let alpha = HostKey::linux_arm64("alpha");
    assert_eq!(holder_record_file_keyed(&alpha), "board-holder.alpha.json");
    assert_eq!(
        holder_ssh_log_file_keyed(&alpha),
        "board-holder-ssh.alpha.log"
    );
    assert_eq!(
        holder_ssh_log_rotated_file_keyed(&alpha),
        "board-holder-ssh.alpha.log.1"
    );
    assert_eq!(
        holder_record_file_keyed(&HostKey::linux_arm64("my-project")),
        "board-holder.my-project.json"
    );
    let swim = HostKey::linux_arm64("swimcoach");
    assert_eq!(
        holder_record_file_keyed(&swim),
        "board-holder.swimcoach.json"
    );
    assert_eq!(
        holder_ssh_log_file_keyed(&swim),
        "board-holder-ssh.swimcoach.log"
    );
}

/// keeper.md, The hosts of a pass, item 3: a file named `board-holder.<project>.json` whose
/// `<project>` matches `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$` is a host's record, compared without
/// regard to case and taken in lowercase: from one character to 32.
#[test]
fn a_record_file_is_found_by_its_name_at_the_bounds_of_a_project() {
    assert_eq!(
        host_of_holder_record_file("board-holder.Alpha.json"),
        Some(HostKey::linux_arm64("alpha"))
    );
    assert_eq!(
        host_of_holder_record_file("board-holder.a.json"),
        Some(HostKey::linux_arm64("a"))
    );
    let longest = format!("a{}z", "b".repeat(30));
    assert_eq!(longest.len(), 32);
    assert_eq!(
        host_of_holder_record_file(&format!("board-holder.{longest}.json")),
        Some(HostKey::linux_arm64(longest.as_str()))
    );
}

/// A name that is no host's record: a project that ends in a hyphen, one of 33 characters, and
/// v0.06's `board-holder.json`, which names no host (D128).
#[test]
fn a_name_whose_project_is_not_normalized_is_no_hosts_record() {
    let too_long = "a".repeat(33);
    for name in [
        "board-holder.bad-.json",
        &format!("board-holder.{too_long}.json"),
        "board-holder.json",
    ] {
        assert_eq!(host_of_holder_record_file(name), None, "{name}");
    }
}
