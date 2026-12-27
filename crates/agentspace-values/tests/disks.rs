//! A disk's name, letter, size and speed (docs/decisions.md, D217 K1 and K2, D219 N2).

use agentspace_values::{
    DISK_NAME_ADVICE, DiskLimit, DiskNameError, DiskSpeed, disk_letter, disk_max_gib, disk_name,
    disk_speed, is_disk_name_form,
};

const LINUX: &str = "linux/arm64";
const WINDOWS: &str = "windows/amd64";

#[test]
fn a_name_that_says_something_is_taken_as_it_is() {
    let forty = "a".repeat(20) + "-" + &"b".repeat(19);
    for name in [
        "agentspace-git-repo",
        "9876-scratch-storage",
        "build-disk",
        "3d-assets",
        "db-1",
        "a-bc",
        forty.as_str(),
    ] {
        assert_eq!(disk_name(name).as_deref(), Ok(name));
    }
}

#[test]
fn a_text_that_is_not_in_the_form_is_refused() {
    let forty_one = "a".repeat(20) + "-" + &"b".repeat(20);
    for name in [
        "",
        "d",
        "D",
        "ab",
        "data",
        "scratch",
        "-ab",
        "ab-",
        "a--bc",
        "Git-repo",
        "git_repo",
        "git repo",
        "git-repo ",
        "git-repo\n",
        "git/repo",
        "../git-repo",
        "git-r\u{e9}po",
        "9876",
        "--",
        forty_one.as_str(),
    ] {
        assert_eq!(disk_name(name), Err(DiskNameError::Form), "{name:?}");
        assert!(!is_disk_name_form(name), "{name:?}");
    }
}

#[test]
fn a_name_whose_every_word_says_nothing_is_refused() {
    for name in [
        "data-disk",
        "new-disk",
        "extra-drive",
        "disk-1",
        "1-2",
        "9876-data",
        "9876-5432",
        "d-e",
        "data-d",
        "new-extra-volume",
        "ebs-vol",
        "storage-2",
        "drive-volumes",
    ] {
        assert_eq!(disk_name(name), Err(DiskNameError::SaysNothing), "{name}");
        // One already there by such a name could still be asked for.
        assert!(is_disk_name_form(name));
    }
}

#[test]
fn the_advice_has_a_good_name_of_each_kind() {
    let good: Vec<&str> = DISK_NAME_ADVICE
        .split([' ', ',', '.'])
        .filter(|word| is_disk_name_form(word))
        .collect();
    assert_eq!(good, ["agentspace-git-repo", "9876-scratch-storage"]);
    assert!(good.iter().all(|name| disk_name(name).is_ok()));
}

#[test]
fn a_letter_is_d_to_g_in_either_case() {
    for (given, letter) in [("D", 'D'), ("d", 'D'), ("G", 'G'), ("g", 'G')] {
        assert_eq!(disk_letter(given), Some(letter));
    }
    for given in ["", "C", "H", "DD", "D:", " D", "1", "\u{e9}"] {
        assert_eq!(disk_letter(given), None, "{given:?}");
    }
}

#[test]
fn a_speed_not_given_is_the_default_or_what_the_iops_allow() {
    let speed = |iops, mbps| disk_speed(LINUX, 512, iops, mbps).unwrap();
    assert_eq!(
        speed(None, None),
        DiskSpeed {
            iops: 16_000,
            mbps: 1_000
        }
    );
    assert_eq!(
        speed(Some(3_000), None),
        DiskSpeed {
            iops: 3_000,
            mbps: 750
        }
    );
    assert_eq!(
        speed(Some(4_000), None),
        DiskSpeed {
            iops: 4_000,
            mbps: 1_000
        }
    );
    assert_eq!(
        speed(None, Some(2_000)),
        DiskSpeed {
            iops: 16_000,
            mbps: 2_000
        }
    );
    assert_eq!(
        speed(None, Some(125)),
        DiskSpeed {
            iops: 16_000,
            mbps: 125
        }
    );
    assert_eq!(
        disk_speed(LINUX, 32, None, None),
        Ok(DiskSpeed {
            iops: 16_000,
            mbps: 1_000
        })
    );
}

#[test]
fn each_limit_holds_at_its_edge_and_is_named_one_past_it() {
    assert_eq!(
        (
            disk_max_gib(LINUX),
            disk_max_gib("linux/amd64"),
            disk_max_gib(WINDOWS)
        ),
        (512, 512, 16_384)
    );
    let refused = |platform, gib, iops, mbps| {
        disk_speed(platform, gib, iops, mbps)
            .unwrap_err()
            .to_string()
    };
    for (platform, gib) in [(LINUX, 32), (LINUX, 512), (WINDOWS, 32), (WINDOWS, 16_384)] {
        assert!(disk_speed(platform, gib, None, None).is_ok());
    }
    assert_eq!(
        refused(LINUX, 31, None, None),
        "A disk's size MUST be from 32 to 512 GiB, not 31"
    );
    assert_eq!(
        refused(LINUX, 513, None, None),
        "A disk's size MUST be from 32 to 512 GiB, not 513"
    );
    assert_eq!(
        refused(WINDOWS, 16_385, None, None),
        "A disk's size MUST be from 32 to 16384 GiB, not 16385"
    );

    assert!(disk_speed(LINUX, 160, Some(80_000), Some(2_000)).is_ok());
    assert_eq!(
        refused(LINUX, 512, Some(80_001), None),
        "A disk's IOPS MUST be from 3000 to 80000, not 80001"
    );
    assert_eq!(
        refused(LINUX, 512, Some(2_999), None),
        "A disk's IOPS MUST be from 3000 to 80000, not 2999"
    );
    assert_eq!(
        refused(LINUX, 159, Some(80_000), None),
        "A disk of 159 GiB can have at most 79500 IOPS, 500 for each GiB, not 80000"
    );
    assert_eq!(
        disk_speed(LINUX, 32, Some(16_001), None),
        Err(DiskLimit::IopsForGib {
            given: 16_001,
            gib: 32,
            max: 16_000
        })
    );

    assert!(disk_speed(LINUX, 32, Some(8_000), Some(2_000)).is_ok());
    assert_eq!(
        refused(LINUX, 512, None, Some(2_001)),
        "A disk's MiB/s MUST be from 125 to 2000, not 2001"
    );
    assert_eq!(
        refused(LINUX, 512, None, Some(124)),
        "A disk's MiB/s MUST be from 125 to 2000, not 124"
    );
    assert_eq!(
        refused(LINUX, 512, Some(7_999), Some(2_000)),
        "A disk of 7999 IOPS can have at most 1999 MiB/s, 1 for each 4 IOPS, not 2000"
    );
    // The whole range of the type, and no overflow.
    for gib in [i32::MIN, -1, 0, i32::MAX] {
        assert!(disk_speed(WINDOWS, gib, Some(i32::MAX), Some(i32::MIN)).is_err());
    }
}
