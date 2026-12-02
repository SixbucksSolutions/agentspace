//! The push stamp's path for a host (docs/state.md, The push stamp; A host's push stamp), and a push
//! for a host that keeps its own stamp (docs/operator.md, The stamp).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

mod win_support;

use agentspace_push::{BAD_HOST, Context, Outcome, stamp_path_for};
use std::path::PathBuf;
use win_support::*;

fn context(home: &str) -> Context {
    Context {
        home: PathBuf::from(home),
        local_app_data: None,
        system_root: PathBuf::from("system"),
        nested: false,
    }
}

#[test]
fn a_hosts_stamp_path_is_in_its_own_folder() {
    let ctx = context("throwaway-home");
    let want = PathBuf::from("throwaway-home")
        .join(".agentspace")
        .join("hosts")
        .join("alpha")
        .join("localswim-pushed.json");
    assert_eq!(stamp_path_for(&ctx, "alpha"), want);
    assert_ne!(stamp_path_for(&ctx, "alpha"), stamp_path_for(&ctx, "beta"));
    // v0.06's root stamp is no host's (D128).
    assert_ne!(
        stamp_path_for(&ctx, "alpha"),
        PathBuf::from("throwaway-home")
            .join(".agentspace")
            .join("localswim-pushed.json")
    );
}

fn host_stamp(rig: &Rig, project: &str) -> PathBuf {
    stamp_path_for(&rig.context(), project)
}

#[test]
fn a_push_for_a_host_writes_its_own_stamp_and_never_another_hosts() {
    let rig = Rig::new();
    let path = host_stamp(&rig, "alpha");
    assert!(
        !path.parent().unwrap().exists(),
        "The folder exists already"
    );
    let say = FakeSay::person();
    rig.push_for(&say, DEFAULT_ALIAS, false, Some("alpha"));
    assert_eq!(rig.calls(), 1, "The push for a host sent nothing");
    assert_warnings(&say, &[], "A push for a host");
    assert_eq!(
        std::fs::read(&path).ok(),
        Some(rig.expected_stamp_file(DEFAULT_ZONE)),
        "The host's stamp is not the expected one"
    );
    assert!(rig.stamp_bytes().is_none(), "swimcoach's stamp was written");
    let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["localswim-pushed.json".to_string()],
        "The host's folder holds a file besides the stamp"
    );
}

#[test]
fn a_host_stamp_that_matches_makes_the_next_push_for_that_host_not_due() {
    let rig = Rig::new();
    let first = FakeSay::person();
    rig.push_for(&first, DEFAULT_ALIAS, false, Some("alpha"));
    assert_eq!(rig.calls(), 1);
    let second = FakeSay::person();
    rig.push_for(&second, DEFAULT_ALIAS, false, Some("alpha"));
    assert_eq!(
        rig.calls(),
        1,
        "A matching host stamp did not stop the push"
    );
    assert!(second.silent(), "A push that is not due said something");
}

/// v0.06's root stamp, `.agentspace\localswim-pushed.json`, is no host's (D128): a leftover one that
/// matches stops no push, and is never read, written or removed.
#[test]
fn a_push_never_reads_or_writes_v006s_root_stamp() {
    let rig = Rig::new();
    let root = rig.agentspace_dir().join("localswim-pushed.json");
    std::fs::create_dir_all(rig.agentspace_dir()).expect("The .agentspace folder");
    let leftover = rig.expected_stamp_file(DEFAULT_ZONE);
    std::fs::write(&root, &leftover).expect("A leftover root stamp");
    let say = FakeSay::person();
    rig.push_for(&say, DEFAULT_ALIAS, false, Some("alpha"));
    assert_eq!(rig.calls(), 1, "The root stamp stopped a push for a host");
    assert!(host_stamp(&rig, "alpha").is_file());
    let say = FakeSay::person();
    rig.push(&say, DEFAULT_ALIAS, false);
    assert_eq!(rig.calls(), 2, "The root stamp stopped swimcoach's push");
    assert_eq!(
        std::fs::read(&root).ok(),
        Some(leftover),
        "The root stamp was changed"
    );
}

#[test]
fn a_push_for_one_host_never_reads_another_hosts_stamp_and_leaves_it_alone() {
    let rig = Rig::new();
    let host = FakeSay::person();
    rig.push_for(&host, DEFAULT_ALIAS, false, Some("alpha"));
    let before = std::fs::read(host_stamp(&rig, "alpha")).expect("The host's stamp");
    let say = FakeSay::person();
    rig.push(&say, DEFAULT_ALIAS, false);
    assert_eq!(
        rig.calls(),
        2,
        "alpha's matching stamp stopped swimcoach's push"
    );
    assert!(
        rig.stamp_matches(DEFAULT_ZONE),
        "swimcoach's stamp is wrong"
    );
    assert_eq!(
        std::fs::read(host_stamp(&rig, "alpha")).ok(),
        Some(before),
        "swimcoach's push changed alpha's stamp"
    );
}

#[test]
fn two_hosts_keep_two_stamps() {
    let rig = Rig::new();
    for project in ["alpha", "beta"] {
        let say = FakeSay::person();
        rig.push_for(&say, DEFAULT_ALIAS, false, Some(project));
    }
    assert_eq!(rig.calls(), 2, "The second host's push was stopped");
    assert!(host_stamp(&rig, "alpha").is_file());
    assert!(host_stamp(&rig, "beta").is_file());
    assert!(rig.stamp_bytes().is_none(), "swimcoach's stamp was written");
}

#[test]
fn a_host_stamp_that_cannot_be_written_warns_could_not_send_and_leaves_another_hosts_alone() {
    let rig = Rig::new();
    // A file where the host's folder should be.
    let hosts = rig.agentspace_dir().join("hosts");
    std::fs::create_dir_all(&hosts).expect("The hosts folder");
    std::fs::write(hosts.join("alpha"), b"not a folder").expect("A file in the folder's place");
    let say = FakeSay::person();
    rig.push_for(&say, DEFAULT_ALIAS, false, Some("alpha"));
    assert_warnings(&say, &[COULD_NOT_SEND], "A stamp that cannot be written");
    assert!(rig.stamp_bytes().is_none(), "swimcoach's stamp was written");
}

#[test]
fn push_to_host_gives_the_host_to_the_push_and_leaves_another_hosts_stamp_alone() {
    let rig = Rig::new();
    let say = FakeSay::person();
    let outcome = rig.push_to_host(&say, DEFAULT_ALIAS, false, "alpha");
    assert_eq!(outcome, Some(Outcome::Pushed));
    assert_eq!(rig.calls(), 1, "The push for a host sent nothing");
    assert_eq!(
        std::fs::read(host_stamp(&rig, "alpha")).ok(),
        Some(rig.expected_stamp_file(DEFAULT_ZONE)),
        "The host's stamp is not the expected one"
    );
    assert!(rig.stamp_bytes().is_none(), "swimcoach's stamp was written");
    // `None` names no host, so the entry that still takes an `Option` refuses it, reads and writes
    // nothing and sends nothing (D128: there is no root stamp).
    let before = tree(&rig.home);
    let none = FakeSay::person();
    rig.push_for(&none, DEFAULT_ALIAS, true, None);
    assert_eq!(rig.calls(), 1, "A push was sent for no host");
    assert_warnings(&none, &[BAD_HOST], "No host");
    assert_eq!(
        tree(&rig.home),
        before,
        "The push for no host changed the home"
    );
}

/// Every file and folder under `dir`, as paths relative to it, sorted.
fn tree(dir: &std::path::Path) -> Vec<PathBuf> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
            if path.is_dir() {
                walk(root, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn a_name_that_is_not_the_registrys_normalized_form_is_refused_and_writes_nothing() {
    let long = "a".repeat(33);
    for bad in [
        "..",
        ".",
        "",
        "A",
        "a/b",
        "a\\b",
        "-a",
        "a-",
        "a b",
        "a\n",
        "a.b",
        "\u{e9}",
        long.as_str(),
    ] {
        let rig = Rig::new();
        let before = tree(&rig.home);
        let say = FakeSay::person();
        let outcome = rig.push_to_host(&say, DEFAULT_ALIAS, false, bad);
        assert_eq!(
            outcome,
            Some(Outcome::BadAlias),
            "A bad name was not refused (length {})",
            bad.len()
        );
        assert_eq!(rig.calls(), 0, "A push was sent for a bad name");
        assert_warnings(&say, &[BAD_HOST], "A bad host name");
        assert_eq!(
            tree(&rig.home),
            before,
            "The throwaway home changed for a bad name (length {})",
            bad.len()
        );
        assert!(rig.stamp_bytes().is_none(), "swimcoach's stamp was written");
        // The lower entry refuses it too.
        let direct = FakeSay::person();
        rig.push_for(&direct, DEFAULT_ALIAS, false, Some(bad));
        assert_eq!(rig.calls(), 0);
        assert_warnings(&direct, &[BAD_HOST], "A bad host name, direct");
        assert_eq!(tree(&rig.home), before);
    }
}

#[test]
fn a_name_in_the_registrys_normalized_form_is_not_refused() {
    let longest = "a".repeat(32);
    for good in ["a", "0", "alpha", "a-b", "a--b", "9z", longest.as_str()] {
        let rig = Rig::new();
        let say = FakeSay::person();
        let outcome = rig.push_to_host(&say, DEFAULT_ALIAS, false, good);
        assert_eq!(
            outcome,
            Some(Outcome::Pushed),
            "A valid name was refused (length {})",
            good.len()
        );
    }
}

#[test]
fn the_warning_for_a_bad_name_names_no_path() {
    assert!(BAD_HOST.starts_with("agentspace: The host's name is not valid"));
    assert!(!BAD_HOST.contains('\\') && !BAD_HOST.contains('/'));
}
