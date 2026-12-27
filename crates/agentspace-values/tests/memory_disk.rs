//! The memory and the disks a lease asks for (docs/lease-api.md, Memory and Disk; docs/decisions.md,
//! D217 M2, K1 and K2, D219 N1 and N2; #0606). Each message is written out here, never taken from the
//! code.

use agentspace_values::{Disk, ValueCode, disk, disks_named_once, memory, quote};

const LINUX: &str = "linux/arm64";
const WINDOWS: &str = "windows/amd64";

fn a_disk(name: &str, gib: i32, iops: Option<i32>, mbps: Option<i32>) -> Disk {
    Disk {
        name: name.to_owned(),
        gib,
        iops,
        mbps,
    }
}

/// The message a disk is refused with, whose code and field are always the same two.
fn refused(platform: &str, v: &str) -> String {
    let e = disk(platform, v).expect_err(v);
    assert_eq!((e.code, e.field), (ValueCode::InvalidValue, "disk"), "{v}");
    e.message
}

#[test]
fn memory_is_a_whole_number_of_gib_from_1_to_65536() {
    for (given, gib) in [
        ("1", 1),
        ("64", 64),
        (" 64\n", 64),
        ("\u{3000}0064", 64),
        ("65536", 65536),
        ("00000000000000065536", 65536),
    ] {
        assert_eq!(memory(given), Ok(gib), "{given:?}");
    }
    for bad in [
        "",
        " ",
        "0",
        "000",
        "65537",
        "4294967296",
        "4294967297",
        "99999999999999999999999",
        "-1",
        "+64",
        "64.0",
        "6 4",
        "64GiB",
        "64g",
        "0x40",
        "1e3",
        "\u{0666}\u{0664}",
        "\u{ff16}4",
        "64\u{feff}",
        "m",
    ] {
        let e = memory(bad).unwrap_err();
        assert_eq!((e.code, e.field), (ValueCode::InvalidValue, "memory"));
        assert_eq!(
            e.message,
            format!(
                "Memory {} is not a whole number of GiB that agentspace takes. Give 1 to 65536, as \
                 in '64'.",
                quote(bad)
            )
        );
    }
    // Written out, with the value as given and not as normalized.
    assert_eq!(
        memory(" 64G\n").unwrap_err().message,
        "Memory ' 64G\\u000a' is not a whole number of GiB that agentspace takes. Give 1 to 65536, as \
         in '64'."
    );
}

#[test]
fn a_disk_on_linux_has_a_name_kept_in_lower_case_and_the_figures_given() {
    for (given, want) in [
        (
            "agentspace-git-repo:128",
            a_disk("agentspace-git-repo", 128, None, None),
        ),
        (
            " 9876-Scratch-STORAGE:0512\n",
            a_disk("9876-scratch-storage", 512, None, None),
        ),
        (
            "9876-scratch:32,iops=16000",
            a_disk("9876-scratch", 32, Some(16000), None),
        ),
        (
            "agentspace-data:32,MBPS=0125",
            a_disk("agentspace-data", 32, None, Some(125)),
        ),
        (
            "disk-images:160,Mbps=2000,IOPS=80000",
            a_disk("disk-images", 160, Some(80000), Some(2000)),
        ),
        // The MiB/s that are not given are what the IOPS allow, so 3000 IOPS alone are taken.
        (
            "disk-images:32,iops=3000",
            a_disk("disk-images", 32, Some(3000), None),
        ),
        (
            "disk-images:32,iops=3000,mbps=750",
            a_disk("disk-images", 32, Some(3000), Some(750)),
        ),
    ] {
        for platform in [LINUX, "linux/amd64", "linux/arm64/v9", "freebsd/amd64"] {
            assert_eq!(
                disk(platform, given),
                Ok(want.clone()),
                "{platform} {given:?}"
            );
        }
    }
}

#[test]
fn a_disk_on_any_windows_platform_has_a_letter_kept_in_upper_case_and_up_to_16384_gib() {
    for (given, want) in [
        ("D:128", a_disk("D", 128, None, None)),
        ("\tg:16384 ", a_disk("G", 16384, None, None)),
        (
            "e:32,mbps=1000,iops=16000",
            a_disk("E", 32, Some(16000), Some(1000)),
        ),
    ] {
        for platform in [WINDOWS, "windows/arm64", "windows/arm64/v9"] {
            assert_eq!(
                disk(platform, given),
                Ok(want.clone()),
                "{platform} {given:?}"
            );
        }
    }
}

#[test]
fn a_text_that_has_not_the_form_is_refused_with_each_systems_own_example() {
    for bad in [
        "",
        " ",
        "git-repo",
        "128",
        ":128",
        ":",
        "git-repo:128:",
        "git-repo:128:iops=3000",
        "git-repo:128,",
        "git-repo:128,,iops=3000",
        "git-repo:128,iops",
        "git-repo:128,3000",
        "git-repo:128,=3000",
        "git-repo:128,size=3000",
        "git-repo:128,iops=3000,iops=3000",
        "git-repo:128,mbps=125,MBPS=125",
        "git-repo:128,iops=3000,mbps=125,",
        "git-repo:128;iops=3000 ,mbps=125",
        "git repo:128",
        "git-repo :128",
        "git-repo: 128",
        "git-repo:128, iops=3000",
        "git-repo:128,iops =3000",
        "git-repo:128,iops=\u{3000}3000",
    ] {
        assert_eq!(
            refused(LINUX, bad),
            format!(
                "Disk {} is not a disk. Give <name>:<GiB>, and after it ',iops=<n>' or ',mbps=<n>' or \
                 both, as in 'agentspace-git-repo:128,iops=16000,mbps=1000'.",
                quote(bad)
            )
        );
        assert_eq!(
            refused(WINDOWS, bad),
            format!(
                "Disk {} is not a disk. Give <letter>:<GiB>, and after it ',iops=<n>' or ',mbps=<n>' \
                 or both, as in 'D:128,iops=16000,mbps=1000'.",
                quote(bad)
            )
        );
    }
}

#[test]
fn a_letter_on_linux_is_refused_and_told_what_to_give() {
    for bad in ["D:128", "d:128", " Z:128", "g:nonsense"] {
        assert_eq!(
            refused(LINUX, bad),
            format!(
                "Disk {} is named by a letter, which is for Windows alone. Name it for what is on it or \
                 for its ticket, as in 'agentspace-git-repo' or '9876-scratch-storage'.",
                quote(bad)
            )
        );
    }
}

#[test]
fn a_name_that_says_nothing_or_is_out_of_form_is_refused_on_linux() {
    let too_long = format!("ab-{}:64", "c".repeat(38));
    for bad in [
        "data-disk:64",
        "new-volume:64",
        "Disk-2:64",
        "9876-data:64",
        "9876-storage:64",
        "data-d:64",
        "a-b:64",
        "scratch:64",
        "data:64",
        "9876:64",
        "7:64",
        "ab:64",
        "-git-repo:64",
        "git-repo-:64",
        "git--repo:64",
        "git_repo:64",
        "git/repo:64",
        "../x-y:64",
        "caf\u{e9}-menus:64",
        "\u{212a}ernel-builds:64",
        "\u{e9}:64",
        "git-repo\u{feff}:64",
        "git-repo\u{0}:64",
        too_long.as_str(),
    ] {
        assert_eq!(
            refused(LINUX, bad),
            format!(
                "Disk {} has no useful name. Use at least two words of lowercase letters and digits with \
                 single hyphens between them, 3 to 40 characters in all, that say what is on it or \
                 which ticket it is for, as in 'agentspace-git-repo' or '9876-scratch-storage'.",
                quote(bad)
            )
        );
    }
}

#[test]
fn a_disk_on_windows_that_is_not_d_to_g_is_refused() {
    for bad in ["C:128", "H:128", "h:128", "DD:128", "4:128", "git-repo:128"] {
        for platform in [WINDOWS, "windows/arm64"] {
            assert_eq!(
                refused(platform, bad),
                format!(
                    "Disk {} is not named by a letter from D to G, which every disk on Windows is, as in \
                     'D:128'.",
                    quote(bad)
                )
            );
        }
    }
}

#[test]
fn a_size_an_iops_or_an_mbps_that_is_no_whole_number_in_range_is_refused_as_that() {
    let no_number = [
        "",
        "0",
        "-64",
        "+64",
        "64.0",
        "64GiB",
        "1e3",
        "x",
        "\u{0666}4",
        "4294967360",
    ];
    for figure in no_number.iter().copied().chain(["31", "513", "16384"]) {
        let bad = format!("git-repo:{figure}");
        assert_eq!(
            refused(LINUX, &bad),
            format!(
                "Disk '{bad}' has no size that agentspace takes. Give a whole number of GiB from 32 to \
                 512."
            )
        );
    }
    for figure in no_number.iter().copied().chain(["31", "16385"]) {
        for platform in [WINDOWS, "windows/arm64"] {
            let bad = format!("D:{figure}");
            assert_eq!(
                refused(platform, &bad),
                format!(
                    "Disk '{bad}' has no size that agentspace takes. Give a whole number of GiB from 32 \
                     to 16384."
                )
            );
        }
    }
    for figure in no_number.iter().copied().chain(["2999", "80001"]) {
        let bad = format!("git-repo:512,iops={figure}");
        assert_eq!(
            refused(LINUX, &bad),
            format!(
                "Disk '{bad}' has no iops that agentspace takes. Give a whole number from 3000 to 80000."
            )
        );
    }
    for figure in no_number.iter().copied().chain(["124", "2001"]) {
        let bad = format!("git-repo:512,mbps={figure}");
        assert_eq!(
            refused(LINUX, &bad),
            format!(
                "Disk '{bad}' has no mbps that agentspace takes. Give a whole number from 125 to 2000."
            )
        );
    }
}

/// The smallest disk is a rule of its own, and not only what 16000 IOPS ask for.
#[test]
fn a_disk_under_32_gib_is_refused_for_its_size_though_its_iops_would_fit_it() {
    for (platform, bad, most) in [
        (LINUX, "git-repo:31,iops=3000", 512),
        (LINUX, "git-repo:6,iops=3000,mbps=125", 512),
        (WINDOWS, "D:31,iops=3000", 16384),
    ] {
        assert_eq!(
            refused(platform, bad),
            format!(
                "Disk '{bad}' has no size that agentspace takes. Give a whole number of GiB from 32 to \
                 {most}."
            )
        );
    }
}

#[test]
fn a_speed_the_size_or_the_iops_do_not_allow_is_refused_with_the_most_that_they_do() {
    for (platform, bad) in [
        (LINUX, "git-repo:32,iops=16001"),
        (WINDOWS, "D:32,iops=16001"),
    ] {
        assert_eq!(
            refused(platform, bad),
            format!(
                "Disk '{bad}' asks for too many IOPS for its size: 32 GiB takes at most 16000. Give \
                 fewer, or a larger disk."
            )
        );
    }
    assert_eq!(
        refused(LINUX, "git-repo:64,iops=3001,mbps=751"),
        "Disk 'git-repo:64,iops=3001,mbps=751' asks for too many MiB/s for its IOPS: 3001 IOPS takes at \
         most 750. Give mbps=750 or less, or more iops."
    );
}

/// The checks are made in one order, so a disk with several faults is told the first.
#[test]
fn a_disk_with_several_faults_is_refused_for_the_first_of_them() {
    for (bad, says) in [
        ("d:0,iops=0,mbps=0,", "is not a disk"),
        ("d:0,iops=0,mbps=0", "is named by a letter"),
        ("a-b:0,iops=0,mbps=0", "has no useful name"),
        ("git-repo:0,iops=0,mbps=0", "has no size"),
        ("git-repo:32,iops=0,mbps=0", "has no iops"),
        ("git-repo:32,mbps=0,iops=0", "has no iops"),
        ("git-repo:32,iops=80000,mbps=0", "asks for too many IOPS"),
        ("git-repo:32,iops=3000,mbps=0", "has no mbps"),
        ("git-repo:32,iops=3000,mbps=2000", "asks for too many MiB/s"),
    ] {
        let message = refused(LINUX, bad);
        assert!(
            message.starts_with(&format!("Disk '{bad}' {says}")),
            "{message}"
        );
    }
    // A value is quoted as given, untrimmed, with a control character escaped.
    assert!(refused(LINUX, " D:64\n").starts_with("Disk ' D:64\\u000a' is named by a letter"));
}

#[test]
fn one_disk_named_twice_is_refused_by_its_normal_name() {
    let of = |platform, given: &[&str]| -> Vec<Disk> {
        given.iter().map(|v| disk(platform, v).unwrap()).collect()
    };
    let once = of(LINUX, &["git-repo:64", "git-repos:64", "build-cache:64"]);
    assert_eq!(disks_named_once(&once), Ok(()));
    assert_eq!(disks_named_once(&[]), Ok(()));
    for (platform, given, name) in [
        (
            LINUX,
            &["git-repo:64", "build-cache:64", " GIT-Repo:128"][..],
            "git-repo",
        ),
        (WINDOWS, &["D:64", "e:64", "E:64", "d:64"][..], "E"),
    ] {
        let e = disks_named_once(&of(platform, given)).unwrap_err();
        assert_eq!((e.code, e.field), (ValueCode::InvalidValue, "disk"));
        assert_eq!(
            e.message,
            format!("Disk '{name}' is given twice. Give each disk once.")
        );
    }
}
