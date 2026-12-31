//! D259 H5, H9 and H10. EC2 sees one project and platform. Its answer
//! mixes disks that have the same name but belong to different hosts.

use super::*;

const HOST: &str = "agentspace-host";
const BUILD: &str = "build-tools";
const TEST: &str = "build-tools-test";
const PLATFORMS: [(&str, &str); 3] = [
    (LINUX_ARM64, NAMED.2),
    ("linux/amd64", NAMED.2),
    (WINDOWS_AMD64, WINDOWS.2),
];

#[test]
fn each_host_reads_only_its_disk_of_the_same_name() {
    for (platform, name) in PLATFORMS {
        let third = format!("vol-{:017x}", 3);
        let volumes = vec![
            vol(SECOND, name, 64).tagged(HOST, TEST),
            vol(VOLUME, name, 64),
            vol(&third, name, 64).tagged(HOST, BUILD),
        ];
        let ec2 = Ec2::new(platform, volumes);
        let say = Lines::default();
        for (key, id) in [
            (HostKey::new(PROJECT, platform), VOLUME),
            (HostKey::named(PROJECT, platform, BUILD), third.as_str()),
            (HostKey::named(PROJECT, platform, TEST), SECOND),
        ] {
            let disks = read(&ec2, REGION, &key, &say).unwrap();
            assert_eq!(disks.len(), 1);
            assert!(disks[0].id == id);
            assert_eq!(disks[0].name, name);
            assert!(ec2.calls() == [read_call(platform)]);
        }
        assert!(say.0.borrow().is_empty());
    }
}

#[test]
fn a_named_host_tags_the_create_itself_and_finds_its_own_disk_on_every_poll() {
    for (platform, name) in PLATFORMS {
        let previous = [
            vol(SECOND, name, 64),
            vol(&format!("vol-{:017x}", 3), name, 64)
                .tagged(HOST, TEST)
                .on(OTHER, "attached"),
        ];
        let mut w = World::new(platform, previous.to_vec());
        w.key = HostKey::named(PROJECT, platform, BUILD);
        let ran = w.run(asked(name, 128), &[]);
        assert!(ran.result.is_ok());
        let changes = ran.changes();
        assert_eq!(changes.len(), 2);
        let create = changes[0];
        assert!(create.starts_with("ec2 create-volume "));
        let (_, tags) = create.split_once(" --tag-specifications ").unwrap();
        assert!(tags.starts_with("ResourceType=volume,Tags=["));
        assert!(tags.contains("{Key=agentspace-host,Value=build-tools}"));
        assert_eq!(tags.matches("Key=agentspace-host,").count(), 1);
        assert!(tags.contains("{Key=agentspace-project,Value=demo}"));
        assert!(tags.contains(&format!("{{Key=agentspace-platform,Value={platform}}}")));
        assert!(changes[1] == attach_call(first_device(platform)));
        assert!(ran.ssh == w.whole(name, 128));
        let volumes = w.volumes();
        assert_eq!(volumes.len(), 3);
        assert!(volumes[..2] == previous);
        assert!(volumes[2].id == VOLUME);
        assert!(volumes[2].more_tags == [(HOST.to_string(), BUILD.to_string())]);
        let poll = read_call(platform);
        assert_eq!(ran.calls.iter().filter(|c| **c == poll).count(), 5);

        // A second run sees the same disk, without another create or attach.
        let again = w.run(asked(name, 128), &[]);
        assert!(again.result.is_ok());
        assert!(again.changes().is_empty());
        assert!(again.ssh == w.whole(name, 128));
    }
}

#[test]
fn only_the_selected_disk_is_grown_attached_and_set_up_even_if_another_tag_is_bad() {
    for (platform, name) in PLATFORMS {
        for owner in [None, Some(BUILD), Some(TEST)] {
            let mut own = vol(VOLUME, name, 64);
            if let Some(host) = owner {
                own = own.tagged(HOST, host);
            }
            let mut others = vec![vol(SECOND, name, 64).tagged(HOST, "Bad-Host")];
            for sibling in [None, Some(BUILD), Some(TEST)] {
                if sibling == owner {
                    continue;
                }
                let id = format!("vol-{:017x}", others.len() + 2);
                let mut disk = vol(&id, name, 32);
                if let Some(host) = sibling {
                    disk = disk.tagged(HOST, host);
                }
                others.push(disk);
            }
            let mut disks = others.clone();
            disks.insert(1, own);
            let mut w = World::new(platform, disks);
            w.key = HostKey::from_parts(PROJECT, platform, owner);
            let ran = w.run(asked(name, 128), &[]);
            assert!(ran.result.is_ok());
            assert!(ran.changes() == [modify_call(128), attach_call(first_device(platform))]);
            assert!(ran.ssh == w.whole(name, 128));
            let mut after = w.volumes();
            let raised = after.remove(1);
            assert!(raised.id == VOLUME);
            assert_eq!(raised.figures.0, 128);
            assert!(after == others);
            // The attach takes two more reads. They do not repeat the warning.
            assert_eq!(
                ran.lines.iter().filter(|line| line.contains(HOST)).count(),
                1
            );
            assert!(
                ran.lines
                    .iter()
                    .all(|line| !line.contains("Bad-Host") && !line.contains(SECOND))
            );
        }
    }
}

#[test]
fn a_bad_tag_neither_belongs_to_a_named_host_nor_means_no_tag() {
    for (platform, _) in PLATFORMS {
        let old = HostKey::new(PROJECT, platform);
        let named = HostKey::named(PROJECT, platform, BUILD);
        for invalid in [
            json!([{"Key": HOST}]),
            json!([{"Key": HOST, "Value": null}]),
            json!([{"Key": HOST, "Value": 42}]),
            json!([{"Key": HOST, "Value": ""}]),
            json!([{"Key": HOST, "Value": " build-tools "}]),
            json!([{"Key": HOST, "Value": "BUILD-TOOLS"}]),
            json!([{"Key": HOST, "Value": "build--tools"}]),
            json!([{"Key": HOST, "Value": old.host}]),
            json!([{"Key": HOST, "Value": BUILD}, {"Key": HOST, "Value": BUILD}]),
            json!([{"Key": HOST, "Value": TEST}, {"Key": HOST, "Value": BUILD}]),
            json!([{"Key": HOST, "Value": BUILD}, {"Key": HOST, "Value": TEST}]),
        ] {
            let mut answer = described(&[]);
            let tags = answer["Volumes"][0]["Tags"].as_array_mut().unwrap();
            tags.extend(invalid.as_array().unwrap().iter().cloned());
            let ec2 = Ec2::new(platform, vec![]);
            *ec2.answer.borrow_mut() = Some(answer);
            for key in [&old, &named] {
                let say = Lines::default();
                assert!(read(&ec2, REGION, key, &say).unwrap().is_empty());
                let lines = say.0.borrow();
                assert_eq!(lines.len(), 1);
                assert!(lines[0].contains(HOST));
                assert!(!lines[0].contains(VOLUME));
            }
        }
    }
}

#[test]
fn a_siblings_unfinished_rename_is_never_finished_for_this_host() {
    let name = NAMED.2;
    let sibling = vol(SECOND, "D", 64).tagged(HOST, TEST).tagged(MARK, name);
    let mut w = World::new(LINUX_ARM64, vec![sibling.clone()]);
    w.key = HostKey::named(PROJECT, LINUX_ARM64, BUILD);
    let ran = w.run(asked(name, 128), &[]);
    assert!(ran.result.is_ok());
    assert!(ran.changes()[0].starts_with("ec2 create-volume "));
    assert!(ran.ssh == w.whole(name, 128));
    assert!(w.volumes()[0] == sibling);
}
