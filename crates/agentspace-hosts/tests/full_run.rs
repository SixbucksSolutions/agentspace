//! A record's `full_run_at` and `fingerprint`, and their three setters (docs/state.md, "The host
//! registry"; docs/decisions.md D162 Q2 and Q3; E1.06-T02-S01, card #0443): the sample that holds
//! them, the file written back byte for byte, every other writer keeping them as read, and
//! `set_full_run_keyed`, `set_full_run_alone_keyed` and `remove_full_run_keyed`, each one write under `hosts.lock` that
//! changes nothing else.

mod common;

use agentspace_hosts::{
    ABSENT, Fingerprint, HostKey, HostState, Hosts, HostsError, read, remove_full_run_keyed,
    set_full_run_alone_keyed, set_full_run_keyed, set_instance_keyed, set_instance_type_keyed,
    set_last_success_at_keyed, try_lock, write,
};
use common::*;

const SAMPLE: &str = include_str!("../../../schemas/state/samples/hosts.state.fingerprint.json");

const HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const CA: &str = "SHA256:abcdefghijklmnopqrstuvwxyzABCDEFGHIJ+/01234";

fn print() -> Fingerprint {
    Fingerprint {
        system: HEX.to_string(),
        ca: CA.to_string(),
        claude_md: ABSENT.to_string(),
        localswim: format!("{} go version go1.23.4 windows/amd64", &OTHER[..40]),
        operator: OTHER.to_string(),
    }
}

/// Two records: swimcoach's with a full run recorded, and agentspace's with a type and none.
const FILE: &str = "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m9g.xlarge\",\"last_attempt_at\":\"2026-12-13T18:30:00Z\",\"last_success_at\":\"2026-12-13T18:41:07Z\",\"full_run_at\":\"2026-12-13T18:41:07Z\",\"fingerprint\":{\"system\":\"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\",\"ca\":\"SHA256:abcdefghijklmnopqrstuvwxyzABCDEFGHIJ+/01234\",\"claude_md\":\"absent\",\"localswim\":\"absent\",\"operator\":\"fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210\"}},{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-0fedcba9876543210\",\"instance_type\":\"m9g.large\",\"last_attempt_at\":\"2026-12-13T19:05:42Z\"}]}\n";

fn put_file() -> TempHome {
    let t = TempHome::new();
    t.put_hosts(FILE);
    t
}

fn file_text(t: &TempHome) -> String {
    String::from_utf8(t.hosts_bytes()).unwrap()
}

fn swimcoach() -> HostKey {
    HostKey::linux_arm64("swimcoach")
}

fn agentspace() -> HostKey {
    HostKey::linux_arm64("agentspace")
}

fn record(t: &TempHome, project: &str) -> agentspace_hosts::Host {
    read(t.path())
        .unwrap()
        .hosts
        .into_iter()
        .find(|h| h.project == project)
        .unwrap()
}

#[test]
fn the_sample_is_read_with_both_members_and_written_back_byte_for_byte() {
    let h: Hosts = read_doc(SAMPLE);
    let first = &h.hosts[0];
    assert_eq!(first.full_run_at.as_deref(), Some("2026-12-13T18:41:07Z"));
    assert_eq!(first.full_run_at, first.last_success_at);
    let f = first.fingerprint.as_ref().unwrap();
    assert!(f.localswim.ends_with(" go version go1.23.4 windows/amd64"));
    assert_eq!(f.bad_part(), None);
    // A record whose success is later than its full run: a quick start's (D162 Q2).
    let second = &h.hosts[1];
    assert_ne!(second.full_run_at, second.last_success_at);
    assert_eq!(second.fingerprint.as_ref().unwrap().localswim, ABSENT);

    let t = put_file();
    let held = agentspace_hosts::lock(t.path()).unwrap();
    let read_back = read(t.path()).unwrap();
    write(t.path(), &read_back, &held).unwrap();
    drop(held);
    assert_eq!(file_text(&t), FILE);
}

/// The file as `read` would give it, through a throwaway home.
fn read_doc(text: &str) -> Hosts {
    let t = TempHome::new();
    t.put_hosts(text);
    read(t.path()).unwrap()
}

#[test]
fn every_other_setter_keeps_both_members_as_read() {
    let t = put_file();
    set_last_success_at_keyed(t.path(), &swimcoach(), "2026-12-14T09:00:40Z").unwrap();
    set_instance_type_keyed(t.path(), &swimcoach(), Some("m9g.large")).unwrap();
    set_instance_keyed(
        t.path(),
        &swimcoach(),
        Some("i-0123456789abcdef1"),
        Some("m9g.large"),
    )
    .unwrap();
    let r = record(&t, "swimcoach");
    assert_eq!(r.full_run_at.as_deref(), Some("2026-12-13T18:41:07Z"));
    assert_eq!(r.last_success_at.as_deref(), Some("2026-12-14T09:00:40Z"));
    let mut kept = print();
    kept.localswim = ABSENT.to_string();
    assert_eq!(r.fingerprint, Some(kept));
}

#[test]
fn a_full_run_sets_its_three_members_in_one_write_and_nothing_else() {
    let t = put_file();
    let before = read(t.path()).unwrap();
    set_full_run_keyed(t.path(), &agentspace(), "2026-12-14T10:00:00Z", &print()).unwrap();
    let after = read(t.path()).unwrap();
    let mut expected = before.clone();
    let r = &mut expected.hosts[1];
    r.last_success_at = Some("2026-12-14T10:00:00Z".to_string());
    r.full_run_at = Some("2026-12-14T10:00:00Z".to_string());
    r.fingerprint = Some(print());
    assert_eq!(after, expected);
    assert!(file_text(&t).ends_with(&format!(
        "\"last_attempt_at\":\"2026-12-13T19:05:42Z\",\"last_success_at\":\"2026-12-14T10:00:00Z\",\"full_run_at\":\"2026-12-14T10:00:00Z\",\"fingerprint\":{{\"system\":\"{HEX}\",\"ca\":\"{CA}\",\"claude_md\":\"absent\",\"localswim\":\"{} go version go1.23.4 windows/amd64\",\"operator\":\"{OTHER}\"}}}}]}}\n",
        &OTHER[..40]
    )));
    // The lock is free again.
    assert!(try_lock(t.path()).unwrap().is_some());
}

#[test]
fn a_full_run_with_a_part_not_of_its_form_or_a_bad_time_writes_nothing() {
    let t = put_file();
    let mut bad = print();
    bad.ca = "SHA256:short".to_string();
    let e = set_full_run_keyed(t.path(), &agentspace(), "2026-12-14T10:00:00Z", &bad).unwrap_err();
    assert!(is_change_not_valid(&e), "{e:?}");
    let e =
        set_full_run_keyed(t.path(), &agentspace(), "2026-12-14 10:00:00", &print()).unwrap_err();
    assert!(is_change_not_valid(&e), "{e:?}");
    assert_eq!(file_text(&t), FILE);
}

/// D217 K6: the full run's two members alone, in one write, whether or not the record holds a success; the
/// other setter's rules for a bad value and a host with no record are this one's too.
#[test]
fn a_full_run_that_left_a_disk_sets_its_two_members_and_no_success() {
    let t = put_file();
    let mut expected = read(t.path()).unwrap();
    for (key, at) in [(agentspace(), 1), (swimcoach(), 0)] {
        set_full_run_alone_keyed(t.path(), &key, "2026-12-14T10:00:00Z", &print()).unwrap();
        let r = &mut expected.hosts[at];
        r.full_run_at = Some("2026-12-14T10:00:00Z".to_string());
        r.fingerprint = Some(print());
        assert_eq!(read(t.path()).unwrap(), expected);
    }
    assert!(try_lock(t.path()).unwrap().is_some());

    let t = put_file();
    let mut bad = print();
    bad.ca = "SHA256:short".to_string();
    let at = "2026-12-14T10:00:00Z";
    let e = set_full_run_alone_keyed(t.path(), &agentspace(), at, &bad).unwrap_err();
    assert!(is_change_not_valid(&e), "{e:?}");
    let e = set_full_run_alone_keyed(t.path(), &agentspace(), "today", &print()).unwrap_err();
    assert!(is_change_not_valid(&e), "{e:?}");
    let none = HostKey::linux_arm64("nothing");
    let e = set_full_run_alone_keyed(t.path(), &none, at, &print()).unwrap_err();
    assert!(matches!(e, HostsError::Unwritable(_)), "{e:?}");
    assert_eq!(file_text(&t), FILE);
}

#[test]
fn the_removal_takes_both_members_and_the_type_only_when_asked() {
    let t = put_file();
    remove_full_run_keyed(t.path(), &swimcoach(), false).unwrap();
    let r = record(&t, "swimcoach");
    assert_eq!((r.full_run_at, r.fingerprint), (None, None));
    assert_eq!(r.instance_type.as_deref(), Some("m9g.xlarge"));
    assert_eq!(r.last_success_at.as_deref(), Some("2026-12-13T18:41:07Z"));
    assert_eq!(record(&t, "agentspace"), read_doc(FILE).hosts[1]);

    let t = put_file();
    remove_full_run_keyed(t.path(), &swimcoach(), true).unwrap();
    let r = record(&t, "swimcoach");
    assert_eq!(
        (r.full_run_at, r.fingerprint, r.instance_type),
        (None, None, None)
    );
    assert_eq!(r.state, HostState::Ready);
    assert_eq!(r.instance_id.as_deref(), Some("i-0123456789abcdef0"));
}

#[test]
fn a_removal_with_nothing_to_remove_writes_nothing_and_a_host_with_no_record_fails() {
    let t = put_file();
    // agentspace's record holds neither member: with no type asked, nothing changes.
    let modified = std::fs::metadata(t.hosts_json())
        .unwrap()
        .modified()
        .unwrap();
    remove_full_run_keyed(t.path(), &agentspace(), false).unwrap();
    assert_eq!(file_text(&t), FILE);
    assert_eq!(
        std::fs::metadata(t.hosts_json())
            .unwrap()
            .modified()
            .unwrap(),
        modified
    );
    let e = remove_full_run_keyed(t.path(), &HostKey::linux_arm64("nothing"), true).unwrap_err();
    assert!(matches!(e, HostsError::Unwritable(_)), "{e:?}");
    let e = set_full_run_keyed(
        t.path(),
        &HostKey::linux_arm64("nothing"),
        "2026-12-14T10:00:00Z",
        &print(),
    )
    .unwrap_err();
    assert!(matches!(e, HostsError::Unwritable(_)), "{e:?}");
    assert_eq!(file_text(&t), FILE);
}
