//! D259 H9. The same disk name on three hosts of one project and platform.
//! Dispatch has already resolved the operator's argument into a host key.

use super::*;

const TAG: &str = "agentspace-host";
const BUILD: &str = "build";
const PEER: &str = "build-test";

fn three_hosts(platform: &str, name: &str) -> World {
    let mut world = World::new(
        "named-host-disks",
        platform,
        vec![
            vol(SECOND, name, 32),
            vol("vol-0c", name, 48)
                .tagged(TAG, PEER)
                .on(OTHER, "attached"),
        ],
    );
    let home = &world.ctx.home;
    let guard = agentspace_hosts::lock(home).unwrap();
    let mut hosts = agentspace_hosts::read(home).unwrap();
    for (hostname, id) in [(PEER, OTHER), (BUILD, INSTANCE)] {
        let key = HostKey::named(PROJECT, platform, hostname);
        let mut record = Host::new(&key, HostState::Ready);
        record.instance_id = Some(id.into());
        record.region = Some(REGION.into());
        hosts.hosts.push(record);
        world.key = key;
    }
    hosts.hosts[0].instance_id = None;
    agentspace_hosts::write(home, &hosts, &guard).unwrap();
    world
}

fn command(w: &World, action: Option<DiskAction>) -> Ran {
    let hosts = agentspace_hosts::read(&w.ctx.home).unwrap();
    let host = crate::commands::resolve(&hosts, &w.key).unwrap();
    let say = FakeSay::new(false);
    let remote = FakeRemote::new(0);
    let parts = Parts {
        ctx: &w.ctx,
        ca_env: &w.ca_env,
        say: &say,
        report: &say,
        aws: &w.ec2,
        remote: &remote,
        clock: &w.clock,
        reach: &w.reach,
    };
    let result = match action {
        Some(action) => disk(&parts, &host, action),
        None => refuse_a_host_with_disks(&parts, &host.key, &host.region),
    };
    let ssh = remote
        .calls
        .borrow()
        .iter()
        .map(|(args, command)| {
            assert!(args.last() == Some(&w.key.operator_alias()));
            command.clone().unwrap()
        })
        .collect();
    Ran {
        result,
        lines: say.lines(),
        ssh,
    }
}

const CASES: [(&str, &str); 3] = [(LINUX_ARM64, REPO), ("linux/amd64", REPO), (PLATFORM, "D")];

fn with_own_disk(platform: &str, name: &str) -> (World, Vec<Vol>) {
    let w = three_hosts(platform, name);
    let siblings = w.volumes();
    w.ec2.volumes.borrow_mut().push(
        vol(VOLUME, name, 100)
            .tagged(TAG, BUILD)
            .on(INSTANCE, "attached"),
    );
    (w, siblings)
}

#[test]
fn named_host_disk_absent_does_not_block_retire_or_remove_its_siblings() {
    for (platform, name) in CASES {
        let w = three_hosts(platform, name);
        let siblings = w.volumes();
        let remove = || DiskAction::Remove {
            name: name.into(),
            discard_work: false,
        };
        // No disk here yet. Only siblings have disks.
        command(&w, None).result.unwrap();
        command(&w, Some(remove())).result.unwrap();
        assert!(w.volumes() == siblings);
        assert!(
            w.ec2
                .calls()
                .iter()
                .all(|call| call.starts_with("ec2 describe-volumes "))
        );
    }
}

#[test]
fn named_host_disk_add_sets_up_only_the_new_disk() {
    for (platform, name) in CASES {
        let w = three_hosts(platform, name);
        let siblings = w.volumes();
        let added = command(
            &w,
            Some(DiskAction::Add {
                name: name.into(),
                gib: 100,
            }),
        );
        added.result.unwrap();
        assert!(added.ssh.last() == Some(&format!("remote-form[set-up {VOLUME} {name} 100]")));
        let calls = w.ec2.calls();
        assert!(
            calls
                .iter()
                .any(|line| line.starts_with("ec2 create-volume ")
                    && line.contains("{Key=agentspace-host,Value=build}"))
        );
        assert!(calls.iter().any(|line| line.ends_with(&w.key.stack_name())));
        assert!(w.volumes()[..2] == siblings);
    }
}

#[test]
fn named_host_disk_list_and_retire_see_only_the_hosts_disk() {
    for (platform, name) in CASES {
        let (w, _) = with_own_disk(platform, name);
        let listed = command(&w, Some(DiskAction::List));
        listed.result.unwrap();
        assert_eq!(listed.lines.len(), 1);
        assert!(listed.lines[0].contains(VOLUME));
        assert!(
            command(&w, None)
                .refusal()
                .contains("-Host demo.build -Platform")
        );
    }
}

#[test]
fn named_host_disk_grow_touches_only_the_hosts_disk() {
    for (platform, name) in CASES {
        let (w, siblings) = with_own_disk(platform, name);
        let grown = command(
            &w,
            Some(DiskAction::Grow {
                name: name.into(),
                gib: 20,
            }),
        );
        grown.result.unwrap();
        assert!(grown.ssh == [format!("remote-form[set-up {VOLUME} {name} 120]")]);
        assert!(w.ec2.calls().contains(&format!(
            "ec2 modify-volume --volume-id {VOLUME} --size 120"
        )));
        assert!(w.volumes()[..2] == siblings);
    }
}

#[test]
fn named_host_disk_remove_releases_and_deletes_only_the_hosts_disk() {
    for (platform, name) in CASES {
        let (w, siblings) = with_own_disk(platform, name);
        let remove = DiskAction::Remove {
            name: name.into(),
            discard_work: false,
        };
        let removed = command(&w, Some(remove));
        removed.result.unwrap();
        let suffix = if platform == PLATFORM {
            String::new()
        } else {
            format!(" {name} false")
        };
        assert!(removed.ssh == [format!("remote-form[release {VOLUME}{suffix}]")]);
        let calls = w.ec2.calls();
        assert!(calls.contains(&DETACH.to_string()));
        assert!(calls.last().is_some_and(|line| line == DELETE));
        command(&w, None).result.unwrap();
        assert!(w.volumes() == siblings);
    }
}

#[test]
fn named_host_disk_rename_and_retire_leave_unowned_volumes_alone() {
    let w = three_hosts(LINUX_ARM64, REPO);
    let mut others = w.volumes();
    others.push(vol("vol-0d", REPO, 80).tagged(TAG, "architect"));
    others.push(vol("vol-0e", REPO, 96).tagged(TAG, "BAD"));
    let mut all = others.clone();
    all.push(
        vol(VOLUME, "D", 64)
            .tagged(TAG, BUILD)
            .on(INSTANCE, "attached"),
    );
    *w.ec2.volumes.borrow_mut() = all;
    let renamed = command(
        &w,
        Some(DiskAction::Rename {
            name: "D".into(),
            to: REPO.into(),
        }),
    );
    renamed.result.unwrap();
    assert_eq!(renamed.lines.iter().filter(|s| s.contains(TAG)).count(), 1);
    assert!(renamed.ssh.len() == 1 && renamed.ssh[0].contains(VOLUME));
    let mut volumes = w.volumes();
    let own = volumes.pop().unwrap();
    assert!(own.id == VOLUME && own.name == REPO);
    assert!(own.more_tags.contains(&(TAG.into(), BUILD.into())));
    assert!(
        own.more_tags
            .contains(&("Name".into(), format!("{}-{REPO}", w.key.host_name())))
    );
    assert!(volumes == others);
    let removed = command(
        &w,
        Some(DiskAction::Remove {
            name: REPO.into(),
            discard_work: false,
        }),
    );
    removed.result.unwrap();
    assert_eq!(removed.lines.iter().filter(|s| s.contains(TAG)).count(), 1);
    command(&w, None).result.unwrap();
    assert!(w.volumes() == others);
}
