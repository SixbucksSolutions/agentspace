//! The project list's `repository` member (docs/state.md, The project list; D181 G3, D182 L4;
//! E1.10-T01-S04, #0490): an optional `<owner>/<name>` of the GitHub repository a project's token
//! is for. Absent reads as `None`; a value in the form is kept exactly as written; any other value
//! makes the file not valid, as every other bad value of the list does.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

mod common;

use agentspace_hosts::read_projects;
use common::*;

/// The owner's form: 1 to 39 letters, digits and hyphens, not starting or ending with a hyphen.
/// The name's: 1 to 100 letters, digits, `.`, `_` and `-`, and not `.` or `..`.
fn entry_with(repository: &str) -> String {
    format!(
        "{{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":{}}}",
        serde_json::to_string(repository).expect("A string is JSON")
    )
}

fn doc(entries: &[String]) -> String {
    format!("{{\"version\":0,\"projects\":[{}]}}", entries.join(","))
}

fn repository_of(text: &str, project: &str) -> Option<String> {
    let t = TempHome::new();
    t.put_projects(text);
    let list = read_projects(t.path()).expect("The list must be read");
    list.projects
        .iter()
        .find(|p| p.name == project)
        .unwrap_or_else(|| panic!("Project {project} must be listed"))
        .repository
        .clone()
}

fn assert_refused(label: &str, bytes: impl AsRef<[u8]>) {
    let t = TempHome::new();
    t.put_projects(bytes.as_ref());
    let before = std::fs::read(t.projects_json()).unwrap();
    match read_projects(t.path()) {
        Ok(_) => panic!("{label}: a file that is not valid was read"),
        Err(e) => {
            assert!(
                is_not_valid(&e),
                "{label}: expected a not-valid error, got {e:?}"
            );
            assert_message(&e, t.path());
        }
    }
    assert_eq!(
        std::fs::read(t.projects_json()).unwrap(),
        before,
        "{label}: nothing repairs or rewrites the list"
    );
}

#[test]
fn an_entry_with_no_repository_reads_as_none() {
    let text = doc(&["{\"name\":\"demo\",\"approved\":\"2026-12-17\"}".to_string()]);
    assert_eq!(repository_of(&text, "demo"), None);
}

#[test]
fn the_sample_entry_with_no_repository_reads_as_none() {
    let text = include_str!("../../../schemas/state/samples/projects.state.agentspace.json");
    assert_eq!(repository_of(text, "agentspace"), None);
}

#[test]
fn a_valid_repository_is_kept_exactly() {
    let owner39 = format!("a{}b", "-".repeat(37));
    let owner39_digits = "9".repeat(39);
    let name100 = "n".repeat(100);
    let cases: Vec<String> = vec![
        "example-owner/demo-repo".to_string(),
        "Example-Owner/Demo.Repo_2".to_string(),
        "a/b".to_string(),
        "7/7".to_string(),
        "a-b/c".to_string(),
        format!("{owner39}/x"),
        format!("{owner39_digits}/x"),
        format!("o/{name100}"),
        "o/.hidden".to_string(),
        "o/a.b".to_string(),
        "o/...".to_string(),
        "o/-".to_string(),
        "o/_".to_string(),
        "o/..a".to_string(),
        "o/a..".to_string(),
        "o/repo.git".to_string(),
    ];
    for repository in cases {
        assert_eq!(
            repository_of(&doc(&[entry_with(&repository)]), "demo").as_deref(),
            Some(repository.as_str()),
            "A valid repository of {} characters",
            repository.len()
        );
    }
}

#[test]
fn a_repository_is_per_entry() {
    let text = doc(&[
        "{\"name\":\"alpha\",\"approved\":\"2026-12-17\",\"repository\":\"o1/r1\"}".to_string(),
        "{\"name\":\"beta\",\"approved\":\"2026-12-17\"}".to_string(),
        "{\"name\":\"gamma\",\"approved\":\"2026-12-17\",\"repository\":\"o3/r3\"}".to_string(),
    ]);
    assert_eq!(repository_of(&text, "alpha").as_deref(), Some("o1/r1"));
    assert_eq!(repository_of(&text, "beta"), None);
    assert_eq!(repository_of(&text, "gamma").as_deref(), Some("o3/r3"));
}

#[test]
fn a_repository_beside_platforms_is_read() {
    let text = "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"o/r\",\"platforms\":[{\"platform\":\"linux/arm64\",\"approved\":\"2026-12-17\"}]}]}";
    assert_eq!(repository_of(text, "demo").as_deref(), Some("o/r"));
}

#[test]
fn a_repository_that_is_not_in_the_form_is_not_valid() {
    let owner40 = "a".repeat(40);
    let name101 = "n".repeat(101);
    let refused: Vec<(&str, String)> = vec![
        ("a bare name", "repo".to_string()),
        ("an empty value", String::new()),
        ("a slash alone", "/".to_string()),
        ("an empty owner", "/repo".to_string()),
        ("an empty name", "owner/".to_string()),
        ("three parts", "owner/repo/extra".to_string()),
        ("a trailing slash", "owner/repo/".to_string()),
        ("a leading hyphen on the owner", "-owner/repo".to_string()),
        ("a trailing hyphen on the owner", "owner-/repo".to_string()),
        ("an owner of 40 characters", format!("{owner40}/repo")),
        ("a name of one dot", "owner/.".to_string()),
        ("a name of two dots", "owner/..".to_string()),
        ("a name of 101 characters", format!("owner/{name101}")),
        ("a space in the name", "owner/my repo".to_string()),
        ("a space in the owner", "my owner/repo".to_string()),
        ("a leading space", " owner/repo".to_string()),
        ("a trailing space", "owner/repo ".to_string()),
        ("a trailing line feed", "owner/repo\n".to_string()),
        ("a trailing carriage return", "owner/repo\r".to_string()),
        ("an underscore in the owner", "own_er/repo".to_string()),
        ("a dot in the owner", "own.er/repo".to_string()),
        ("a colon in the name", "owner/re:po".to_string()),
        ("a backslash", "owner\\repo".to_string()),
        ("a URL", "https://github.com/owner/repo".to_string()),
        ("a name with an at sign", "owner/re@po".to_string()),
        (
            "a name with a non-ASCII letter",
            "owner/r\u{e9}po".to_string(),
        ),
        (
            "an owner with a non-ASCII letter",
            "\u{f6}wner/repo".to_string(),
        ),
    ];
    for (label, repository) in refused {
        assert_refused(label, doc(&[entry_with(&repository)]));
    }
}

#[test]
fn a_repository_that_is_not_a_string_is_not_valid() {
    for (label, value) in [
        ("a number", "1"),
        ("null", "null"),
        ("true", "true"),
        ("an array", "[\"o/r\"]"),
        ("an object", "{\"owner\":\"o\",\"name\":\"r\"}"),
    ] {
        assert_refused(
            label,
            format!(
                "{{\"version\":0,\"projects\":[{{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":{value}}}]}}"
            ),
        );
    }
}

#[test]
fn a_repository_named_twice_is_not_valid() {
    assert_refused(
        "repository twice, the valid one last",
        "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"bad\",\"repository\":\"o/r\"}]}",
    );
    assert_refused(
        "repository twice, the valid one first",
        "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"o/r\",\"repository\":\"bad\"}]}",
    );
}

#[test]
fn a_member_other_than_the_known_ones_is_still_not_valid() {
    // The new member does not loosen the entry: an unknown one beside it is refused as before.
    assert_refused(
        "an unknown member beside repository",
        "{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-12-17\",\"repository\":\"o/r\",\"repo\":\"o/r\"}]}",
    );
}

#[test]
fn a_repository_that_is_not_valid_in_one_entry_refuses_the_whole_list() {
    assert_refused(
        "one bad repository among good entries",
        doc(&[
            "{\"name\":\"alpha\",\"approved\":\"2026-12-17\",\"repository\":\"o1/r1\"}".to_string(),
            "{\"name\":\"beta\",\"approved\":\"2026-12-17\",\"repository\":\"bare\"}".to_string(),
        ]),
    );
}
