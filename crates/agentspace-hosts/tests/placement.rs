//! Which host serves a project (docs/state.md, The host registry and Which host a connection
//! reaches; D55, D128): `host_for` and `target_for`.
//!
//! There is no fallback to the box (D128): a project with no record, or with a record that is not
//! `ready`, has no target. Only a legacy record of the box (stack `agentbox`), which a registry
//! written before v1.0-T04 holds, is the target `Target::Box`.

mod common;

use agentspace_hosts::{HostState, Target, host_for, read, target_for};
use common::*;

#[test]
fn host_for_finds_a_record_by_its_project_in_every_state() {
    let h = with_swimcoach(vec![
        host("a", HostState::Creating),
        host("b", HostState::Ready),
        host("c", HostState::Failed),
    ]);
    assert_eq!(host_for(&h, "a").unwrap().state, HostState::Creating);
    assert_eq!(host_for(&h, "b").unwrap().state, HostState::Ready);
    assert_eq!(host_for(&h, "c").unwrap().state, HostState::Failed);
}

#[test]
fn host_for_returns_the_record_itself() {
    let h = with_swimcoach(vec![full_host(
        "agentspace",
        HostState::Ready,
        "i-1234567890abcdef0",
        "2026-11-20T19:05:42Z",
    )]);
    let found = host_for(&h, "agentspace").unwrap();
    assert_eq!(found, &h.hosts[1]);
    assert_eq!(found.instance_id.as_deref(), Some("i-1234567890abcdef0"));
}

#[test]
fn host_for_finds_swimcoach_by_its_project_like_any_other() {
    let h = swimcoach_only();
    let b = host_for(&h, "swimcoach").unwrap();
    assert_eq!(b.stack, "agentspace-host-swimcoach");
    let legacy = legacy_only();
    assert_eq!(host_for(&legacy, "swimcoach").unwrap().stack, "agentbox");
}

#[test]
fn host_for_a_project_with_no_record_is_none() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert!(host_for(&h, "example-two").is_none());
    assert!(host_for(&swimcoach_only(), "agentspace").is_none());
}

#[test]
fn host_for_compares_the_project_exactly() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert!(host_for(&h, "Agentspace").is_none());
    assert!(host_for(&h, "agent").is_none());
    assert!(host_for(&h, "agentspace-two").is_none());
    assert!(host_for(&h, "agentspace ").is_none());
    assert!(host_for(&h, "").is_none());
}

#[test]
fn host_for_an_empty_registry_is_none() {
    assert!(host_for(&hosts(vec![]), "agentspace").is_none());
}

#[test]
fn a_project_with_no_record_has_no_target() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert_eq!(target_for(&h, "example-two"), None);
    assert_eq!(target_for(&swimcoach_only(), "agentspace"), None);
    assert_eq!(target_for(&empty(), "agentspace"), None);
}

#[test]
fn a_project_whose_host_is_creating_has_no_target() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Creating)]);
    assert_eq!(target_for(&h, "agentspace"), None);
}

#[test]
fn a_project_whose_host_failed_has_no_target() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Failed)]);
    assert_eq!(target_for(&h, "agentspace"), None);
}

#[test]
fn a_project_whose_host_is_ready_goes_to_that_host() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert_eq!(
        target_for(&h, "agentspace"),
        Some(Target::Host("agentspace"))
    );
}

#[test]
fn a_ready_host_needs_no_instance_id_to_be_the_target() {
    // state.md: a ready record need not carry instance_id.
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert!(h.hosts[1].instance_id.is_none());
    assert_eq!(
        target_for(&h, "agentspace"),
        Some(Target::Host("agentspace"))
    );
}

#[test]
fn a_ready_host_with_a_time_and_an_id_is_the_target_too() {
    let h = with_swimcoach(vec![full_host(
        "agentspace",
        HostState::Ready,
        "i-1234567890abcdef0",
        "2026-11-20T19:05:42Z",
    )]);
    assert_eq!(
        target_for(&h, "agentspace"),
        Some(Target::Host("agentspace"))
    );
}

#[test]
fn swimcoachs_ordinary_record_is_a_host_and_never_the_box() {
    // R4: the stack is agentspace-host-swimcoach, so the target is a host named for the project.
    assert_eq!(
        target_for(&swimcoach_only(), "swimcoach"),
        Some(Target::Host("swimcoach"))
    );
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert_eq!(target_for(&h, "swimcoach"), Some(Target::Host("swimcoach")));
}

#[test]
fn a_ready_legacy_box_record_is_the_box_and_a_legacy_one_not_ready_is_nothing() {
    assert_eq!(target_for(&legacy_only(), "swimcoach"), Some(Target::Box));
    let mut creating = legacy_box_host();
    creating.state = HostState::Creating;
    assert_eq!(target_for(&hosts(vec![creating]), "swimcoach"), None);
    // The legacy record is no fallback for any other project.
    assert_eq!(target_for(&legacy_only(), "agentspace"), None);
}

#[test]
fn the_target_follows_each_projects_own_record() {
    let h = with_swimcoach(vec![
        host("a", HostState::Ready),
        host("b", HostState::Creating),
        host("c", HostState::Failed),
        host("d", HostState::Ready),
    ]);
    assert_eq!(target_for(&h, "a"), Some(Target::Host("a")));
    assert_eq!(target_for(&h, "b"), None);
    assert_eq!(target_for(&h, "c"), None);
    assert_eq!(target_for(&h, "d"), Some(Target::Host("d")));
    assert_eq!(target_for(&h, "e"), None);
}

#[test]
fn the_target_compares_the_project_exactly() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    assert_eq!(target_for(&h, "Agentspace"), None);
    assert_eq!(target_for(&h, "agentspace-two"), None);
    assert_eq!(target_for(&h, ""), None);
}

#[test]
fn the_target_names_the_project_the_caller_can_use_for_the_hosts_alias() {
    let h = with_swimcoach(vec![host("agentspace", HostState::Ready)]);
    match target_for(&h, "agentspace") {
        Some(Target::Host(p)) => assert_eq!(
            agentspace_hosts::host_alias(p),
            "agentspace-host.agentspace"
        ),
        other => panic!("A ready host is the target: {other:?}"),
    }
}

#[test]
fn the_target_of_a_registry_read_from_the_disk_follows_the_file() {
    let t = TempHome::new();
    // A laptop with no registry has no host for any project (D128).
    let none = read(t.path()).unwrap();
    assert_eq!(target_for(&none, "agentspace"), None);
    assert_eq!(target_for(&none, "swimcoach"), None);
    t.put_hosts(include_str!(
        "../../../schemas/state/samples/hosts.state.full.json"
    ));
    let h = read(t.path()).unwrap();
    assert_eq!(
        target_for(&h, "agentspace"),
        Some(Target::Host("agentspace"))
    );
    assert_eq!(target_for(&h, "swimcoach"), Some(Target::Host("swimcoach")));
    t.put_hosts(include_str!(
        "../../../schemas/state/samples/hosts.state.creating-and-failed.json"
    ));
    let h = read(t.path()).unwrap();
    assert_eq!(target_for(&h, "agentspace"), None);
    assert_eq!(target_for(&h, "example-two"), None);
    // A registry written before v1.0-T04 still reads, and its box record is the box.
    t.put_hosts(include_str!(
        "../../../schemas/state/samples/hosts.state.legacy-box.json"
    ));
    let h = read(t.path()).unwrap();
    assert_eq!(target_for(&h, "swimcoach"), Some(Target::Box));
}
