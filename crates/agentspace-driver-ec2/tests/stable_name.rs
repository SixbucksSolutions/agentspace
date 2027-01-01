//! The preferred name of a host and the names it keeps from earlier releases
//! (docs/state.md, "A project's stable alias", Its number; D194 and the architect's rulings Y2 and
//! Y3; D259 H4, H6; #0519 and #0725).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. The home and the OpenSSH
//! client folder are throwaway ones. Only `ssh -G` starts, with a private config. Each `Host` line expected is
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
    fn empty() -> World {
        let root = tempfile::tempdir().unwrap();
        let world = World { root };
        fs::create_dir_all(world.ssh().join("agentspace.d")).unwrap();
        world
    }

    fn new() -> World {
        let world = World::empty();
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
        disks_end: false,
        retain: Vec::new(),
        silent: false,
        continues: None,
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

/// Two platforms have distinct preferred names and retain their own numbers.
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
            "Host swim-architect.swim.project.agentspace host-001.swim.project.agentspace agentspace-project.swim",
            "Host swim-architect-amd64.swim.project.agentspace host-002.swim.project.agentspace agentspace-project.swim.linux-amd64",
        ]
    );
}

/// Y2: a missing list, a list without the project and an entry without the platform are one case:
/// the preferred name and the file name remain, even where the file had a number.
#[test]
fn a_missing_list_a_missing_entry_and_a_missing_platform_give_no_number() {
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
            "Host swim-architect-amd64.swim.project.agentspace agentspace-project.swim.linux-amd64"
        );
    }
}

/// Y3: a list that is not valid, one that cannot be read, and a home that cannot be used each keep
/// the number the file carries, and give no number where there is no file. None fails the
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
            "Host swim-architect-amd64.swim.project.agentspace host-002.swim.project.agentspace agentspace-project.swim.linux-amd64",
            "{what}"
        );
        assert_eq!(
            w.host_line(with_home, ARM.0, ARM.1),
            "Host swim-architect.swim.project.agentspace agentspace-project.swim",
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
        "Host swim-architect.swim.project.agentspace host-001.swim.project.agentspace agentspace-project.swim"
    );
    assert!(took.as_secs() < 20, "{took:?}");
}

/// D259 H4, H6. Two original hosts and a second ARM host share one project.
/// Every name has to select the right host key and the right lease's proxy,
/// identity and certificate with the other hosts' files in view.
#[test]
fn openssh_routes_every_saved_and_preferred_name_to_its_own_lease() {
    use agentspace_alias::{AliasFile, alias_file_bytes};
    use agentspace_hosts::HostKey;
    use std::process::Command;

    let w = World::empty();
    let aliases = w.ssh().join("agentspace.d");
    w.list(br#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20","platforms":[{"platform":"windows/amd64","approved":"2026-11-20"},{"platform":"linux/arm64","approved":"2026-11-26"}]}]}"#);
    let routes = [
        (
            "linux/arm64",
            None,
            "ubuntu",
            "agentspace-host.swim",
            "swim-architect.swim.project.agentspace host-002.swim.project.agentspace \
             agentspace-project.swim",
        ),
        (
            "linux/arm64",
            Some("0725-build"),
            "ubuntu",
            "agentspace-host.swim.linux-arm64.0725-build",
            "swim-0725-build.swim.project.agentspace agentspace-project.swim.linux-arm64.0725-build",
        ),
        (
            "windows/amd64",
            Some("gpu-desktop"),
            "agent",
            "agentspace-host.swim.windows-amd64",
            "swim-gpu-desktop.swim.project.agentspace host-001.swim.project.agentspace \
             agentspace-project.swim.windows-amd64",
        ),
    ];
    let mut leases = Vec::with_capacity(routes.len());
    for (index, (platform, host, user, host_key, _)) in routes.into_iter().enumerate() {
        let mut lease = ready(platform);
        if platform == "windows/amd64" {
            lease.profile = "agent-windows".to_owned();
            lease.size = "xl".to_owned();
        }
        lease.host = host.map(str::to_owned);
        lease.id = format!("{index:08x}-0000-4000-8000-000000000000");
        let alias = format!("agentspace-swim-{index:08x}");
        lease.ssh = Some(Ssh {
            host_alias: alias.clone(),
            user: user.to_owned(),
        });
        let bytes = alias_file_bytes(&AliasFile {
            id: &lease.id,
            comment: "Written by agentspace.",
            alias: &alias,
            user,
            key_path: &format!("key-{index}"),
            cert_path: &format!("cert-{index}"),
            host_key_alias: host_key,
            known_hosts: "known_hosts",
            proxy_command: &format!("proxy {alias}"),
        })
        .unwrap();
        fs::write(aliases.join(alias), bytes).unwrap();
        leases.push(lease);
    }
    for (platform, host, _, _, names) in routes {
        let key = HostKey::from_parts("swim", platform, host);
        let done = keep_stable_alias(Some(&w.home()), &w.ssh(), &leases, &key, NOW);
        assert_eq!(done, Ok(StableDone::Written));
        let path = aliases.join(names.split_ascii_whitespace().next_back().unwrap());
        let text = fs::read_to_string(path).unwrap();
        let expected = format!("Host {names}");
        assert!(text.lines().nth(1) == Some(expected.as_str()));
    }

    // Materialize the entire Include in filename order so even a client that
    // expands ~ from the system account reads only this temporary directory.
    let config = w.ssh().join("config");
    let mut files: Vec<_> = fs::read_dir(&aliases)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort_unstable();
    let mut contents = Vec::new();
    for file in files {
        contents.extend(fs::read(file).unwrap());
    }
    fs::write(&config, contents).unwrap();
    for (index, (_, _, user, host_key, names)) in routes.into_iter().enumerate() {
        for (slot, name) in names.split_ascii_whitespace().enumerate() {
            let out = Command::new("ssh")
                .current_dir(w.home())
                .env("HOME", w.home())
                .env("USERPROFILE", w.home())
                .args(["-G", "-F"])
                .arg(&config)
                .arg(name)
                .output()
                .expect("OpenSSH is required for the routing check");
            assert!(
                out.status.success(),
                "OpenSSH rejected the test configuration"
            );
            let text = String::from_utf8(out.stdout).unwrap();
            for (option, expected) in [
                ("user", user.to_owned()),
                ("hostkeyalias", host_key.to_owned()),
                ("identityfile", format!("key-{index}")),
                ("certificatefile", format!("cert-{index}")),
                ("proxycommand", format!("proxy agentspace-swim-{index:08x}")),
            ] {
                let prefix = format!("{option} ");
                let mut values = text.lines().filter_map(|line| line.strip_prefix(&prefix));
                assert!(
                    values.next() == Some(expected.as_str()) && values.next().is_none(),
                    "Wrong {option} for route {index}, name {slot}"
                );
            }
        }
    }
}
