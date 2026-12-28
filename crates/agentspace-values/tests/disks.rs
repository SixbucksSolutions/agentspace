//! A disk's name, letter and size (docs/decisions.md, D219 N2, D234 P6).

use agentspace_values::{
    DISK_NAME_ADVICE, DiskNameError, DiskSizeError, check_disk_gib, disk_letter, disk_max_gib,
    disk_name, is_disk_name_form,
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
fn a_size_holds_at_each_edge_and_is_refused_one_past_it() {
    for (platform, max) in [(LINUX, 512), ("linux/amd64", 512), (WINDOWS, 16_384)] {
        assert_eq!(disk_max_gib(platform), max);
        for gib in [32, 33, max] {
            assert_eq!(check_disk_gib(platform, gib), Ok(()), "{platform} {gib}");
        }
        for given in [i32::MIN, -1, 0, 31, max + 1, i32::MAX] {
            let refused = check_disk_gib(platform, given).unwrap_err();
            assert_eq!(refused, DiskSizeError { given, max });
            assert_eq!(
                refused.to_string(),
                format!("A disk's size MUST be from 32 to {max} GiB, not {given}")
            );
        }
    }
}
