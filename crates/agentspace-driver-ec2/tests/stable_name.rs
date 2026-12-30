//! The number of the name a session connects to, from the project list under the home folder
//! (docs/state.md, "A project's stable alias", Its number; D194 and the architect's rulings Y2 and
//! Y3; #0519).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. The home and the OpenSSH
//! client folder are throwaway ones, and no test starts a process. Each `Host` line expected is
//! written out here from the spec.

use agentspace_driver_ec2::{StableDone, keep_stable_alias};
use agentspace_state::{Record, Ssh};
use std::fs;
use std::path::PathBuf;

const ID: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const ALIAS: &str = "agentspace-swim-aaaaaaaa";
/// 2027-01-15T08:00:00Z.
const NOW: i64 = 1_800_000_000;

/// A throwaway home, and a throwaway OpenSSH client folder holding the lease's alias file.
struct World {
    root: tempfile::TempDir,
}

impl World {
    fn new() -> World {
        let root = tempfile::tempdir().unwrap();
        let world = World { root };
        fs::create_dir_all(world.ssh().join("agentspace.d")).unwrap();
        fs::write(
            world.ssh().join("agentspace.d").join(ALIAS),
            format!("# agentspace lease {ID}; x\nHost {ALIAS}\n  User ubuntu\n"),
        )
        .unwrap();
        world
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn ssh(&self) -> PathBuf {
        self.root.path().join("ssh")
    }

    /// Writes `projects.json` with these bytes.
    fn list(&self, bytes: &[u8]) {
        let path = agentspace_hosts::projects_path(&self.home());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// One write of `swim`'s stable alias on `platform`, and the `Host` line it leaves.
    fn host_line(&self, with_home: bool, platform: &str, file: &str) -> String {
        let home = self.home();
        let done = keep_stable_alias(
            with_home.then_some(home.as_path()),
            &self.ssh(),
            &[ready(platform)],
            &agentspace_hosts::HostKey::new("swim", platform),
            NOW,
        );
        assert!(
            matches!(done, Ok(StableDone::Written | StableDone::Unchanged)),
            "{done:?}"
        );
        fs::read_to_string(self.ssh().join("agentspace.d").join(file))
            .unwrap()
            .lines()
            .nth(1)
            .unwrap()
            .to_string()
    }
}

/// A `ready` lease of `swim` on `platform`.
fn ready(platform: &str) -> Record {
    Record {
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        gpu: None,
        class: None,
        memory_gib: None,
        disks: Vec::new(),
        fast_scratch: false,
        for_project: None,
        label: None,
        touched_at: None,
        id: ID.to_string(),
        project: "swim".to_string(),
        state: "ready".to_string(),
        platform: platform.to_string(),
        host: None,
        profile: "agent-linux".to_string(),
        size: "m".to_string(),
        ttl_seconds: 3600,
        created_at: "2027-01-15T07:00:00Z".to_string(),
        expires_at: Some("2027-01-15T09:00:00Z".to_string()),
        released_at: None,
        ssh: Some(Ssh {
            host_alias: ALIAS.to_string(),
            user: "ubuntu".to_string(),
        }),
        reasons: None,
        driver: Some("ec2".to_string()),
    }
}

const ARM: (&str, &str) = ("linux/arm64", "agentspace-project.swim");
const AMD: (&str, &str) = ("linux/amd64", "agentspace-project.swim.linux-amd64");

const BOTH: &[u8] = br#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-26"}]}]}"#;

/// N1: two platforms of one project have two files, each with its place's number, so their new
/// names differ.
#[test]
fn two_platforms_of_one_project_have_two_new_names() {
    let w = World::new();
    w.list(BOTH);
    assert_eq!(
        [
            w.host_line(true, ARM.0, ARM.1),
            w.host_line(true, AMD.0, AMD.1)
        ],
        [
            "Host host-001.swim.project.agentspace agentspace-project.swim",
            "Host host-002.swim.project.agentspace agentspace-project.swim.linux-amd64",
        ]
    );
}

/// Y2: a missing list, a list without the project and an entry without the platform are one case:
/// the old name alone, also where the file had a number.
#[test]
fn a_missing_list_a_missing_entry_and_a_missing_platform_give_the_old_name_alone() {
    let other: &[u8] = br#"{"version":0,"projects":[{"name":"other","approved":"2026-11-20"}]}"#;
    let arm_only: &[u8] = br#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20"}]}"#;
    for list in [None, Some(other), Some(arm_only)] {
        let w = World::new();
        w.list(BOTH);
        assert!(w.host_line(true, AMD.0, AMD.1).contains("host-002."));
        match list {
            Some(bytes) => w.list(bytes),
            None => fs::remove_file(agentspace_hosts::projects_path(&w.home())).unwrap(),
        }
        assert_eq!(
            w.host_line(true, AMD.0, AMD.1),
            "Host agentspace-project.swim.linux-amd64"
        );
    }
}

/// Y3: a list that is not valid, one that cannot be read, and a home that cannot be used each keep
/// the number the file carries, and give the old name alone where there is no file. None fails the
/// write.
#[test]
fn a_list_that_cannot_be_read_keeps_the_files_number() {
    let not_json = |w: &World| w.list(b"{");
    let not_valid = |w: &World| w.list(br#"{"version":1,"projects":[]}"#);
    let a_folder = |w: &World| {
        let path = agentspace_hosts::projects_path(&w.home());
        let _ = fs::remove_file(&path);
        fs::create_dir_all(path).unwrap();
    };
    let nothing = |_: &World| ();
    type Spoil<'a> = &'a dyn Fn(&World);
    let cases: [(&str, bool, Spoil<'_>); 4] = [
        ("Not JSON", true, &not_json),
        ("Not valid", true, &not_valid),
        ("A folder", true, &a_folder),
        ("No home", false, &nothing),
    ];
    for (what, with_home, spoil) in cases {
        let w = World::new();
        w.list(BOTH);
        w.host_line(true, AMD.0, AMD.1);
        spoil(&w);
        assert_eq!(
            w.host_line(with_home, AMD.0, AMD.1),
            "Host host-002.swim.project.agentspace agentspace-project.swim.linux-amd64",
            "{what}"
        );
        assert_eq!(
            w.host_line(with_home, ARM.0, ARM.1),
            "Host agentspace-project.swim",
            "{what}"
        );
    }
}

/// Y3: the list is read without the host registry lock, so a holder of `hosts.lock` delays no write.
#[test]
fn a_held_host_registry_lock_does_not_stop_the_write() {
    let w = World::new();
    w.list(BOTH);
    let held = agentspace_hosts::lock(&w.home()).unwrap();
    let started = std::time::Instant::now();
    let line = w.host_line(true, ARM.0, ARM.1);
    let took = started.elapsed();
    drop(held);
    assert_eq!(
        line,
        "Host host-001.swim.project.agentspace agentspace-project.swim"
    );
    assert!(took.as_secs() < 20, "{took:?}");
}
