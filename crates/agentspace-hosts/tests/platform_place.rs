//! A platform's place in its project's entry of the project list, the number of the name a session
//! connects to (docs/state.md, "A project's stable alias", Its number, and The project list; D194 N1,
//! Y2; #0519).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each place expected is counted by hand in
//! the list the test writes. Every home is a throwaway one.

use agentspace_hosts::{Project, Projects, platform_place, projects_path, read_projects};

/// The list these bytes hold, read from a throwaway home as the writer of a stable alias reads it.
fn list(json: &str) -> Projects {
    let home = tempfile::tempdir().unwrap();
    let path = projects_path(home.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, json).unwrap();
    read_projects(home.path()).unwrap()
}

const LIST: &str = r#"{"version":0,"projects":[{"name":"plain","approved":"2026-11-20"},{"name":"three","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"windows/amd64","approved":"2026-11-26"},{"platform":"linux/amd64","approved":"2026-11-27"}]},{"name":"no-arm","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-26"},{"platform":"windows/amd64","approved":"2026-11-26"}]}]}"#;

/// N1: an entry with no `platforms` is `linux/arm64` alone, so 1.
#[test]
fn an_entry_without_platforms_has_linux_arm64_at_1() {
    assert_eq!(platform_place(&list(LIST), "plain", "linux/arm64"), Some(1));
}

/// N1: the places are the stored order's, from 1, whatever order the platforms' names or dates have.
#[test]
fn three_platforms_have_the_places_of_their_stored_order() {
    let list = list(LIST);
    let places = ["linux/arm64", "windows/amd64", "linux/amd64"]
        .map(|platform| platform_place(&list, "three", platform));
    assert_eq!(places, [Some(1), Some(2), Some(3)]);
}

/// N1: a list that leaves out `linux/arm64` gives 1 to its first platform.
#[test]
fn a_list_without_linux_arm64_starts_at_its_first_platform() {
    let list = list(LIST);
    let places = ["linux/arm64", "linux/amd64", "windows/amd64"]
        .map(|platform| platform_place(&list, "no-arm", platform));
    assert_eq!(places, [None, Some(1), Some(2)]);
}

/// Y2: a project with no entry has no place, on any platform.
#[test]
fn a_project_that_is_not_listed_has_no_place() {
    let list = list(LIST);
    for project in ["nobody", "Plain", "plai", ""] {
        assert_eq!(
            platform_place(&list, project, "linux/arm64"),
            None,
            "{project:?}"
        );
    }
}

/// Y2: a platform the entry does not list has no place, compared exactly.
#[test]
fn a_platform_that_is_not_listed_has_no_place() {
    let list = list(LIST);
    for platform in ["linux/amd64", "windows/amd64", "Linux/arm64", ""] {
        assert_eq!(
            platform_place(&list, "plain", platform),
            None,
            "{platform:?}"
        );
    }
    assert_eq!(platform_place(&list, "three", "linux/amd64/v3"), None);
}

/// Y2: a missing project list, and one with no entries, give no place. Nor does an entry whose
/// `platforms` is empty, which no valid file holds.
#[test]
fn an_empty_list_has_no_place() {
    let home = tempfile::tempdir().unwrap();
    let missing = read_projects(home.path()).unwrap();
    assert_eq!(platform_place(&missing, "plain", "linux/arm64"), None);
    let none = list(r#"{"version":0,"projects":[]}"#);
    assert_eq!(platform_place(&none, "plain", "linux/arm64"), None);
    let no_platform = Projects {
        projects: vec![Project {
            name: "plain".to_string(),
            approved: "2026-11-20".to_string(),
            platforms: Some(Vec::new()),
            repository: None,
            disks_end: false,
            limits: agentspace_hosts::ProjectLimits::defaults(),
        }],
    };
    assert_eq!(platform_place(&no_platform, "plain", "linux/arm64"), None);
}
