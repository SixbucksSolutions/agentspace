//! A user's name is looked for as a word of its own (E1.18-T01-S02, #0630; docs/conformance.md,
//! "The shared mask").
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The first tests are of the
//! helper, `name_is_in`, and the last of the lease CLI's own check, `leak_problems`. A name is planted as an
//! argument, or in the environment of a process of the test's own: no test here changes this process's.

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;
#[path = "common/planted_names.rs"]
mod planted_names;

use lab::name_in::name_is_in;
use lab::{leak_problems, leak_problems_for};
use std::path::{Path, PathBuf};

/// The text and name pairs of `cases` for which `name_is_in` does not answer `want`.
fn wrong<'a>(cases: &[(&'a str, &'a str)], want: bool) -> Vec<(&'a str, &'a str)> {
    let all = cases.iter().copied();
    all.filter(|(text, name)| name_is_in(text, name) != want)
        .collect()
}

#[track_caller]
fn assert_found(cases: &[(&str, &str)]) {
    let missed = wrong(cases, true);
    assert!(missed.is_empty(), "Not found: {missed:?}");
}

#[track_caller]
fn assert_not_found(cases: &[(&str, &str)]) {
    let hits = wrong(cases, false);
    assert!(hits.is_empty(), "Found: {hits:?}");
}

#[test]
fn a_name_that_stands_alone_is_found_in_any_case() {
    assert_found(&[
        ("agent", "agent"),
        ("AGENT", "agent"),
        ("agent", "Agent"),
        ("agent could not write", "agent"),
        ("The file belongs to agent", "agent"),
        ("It belongs to PlantedUser99, it says", "planteduser99"),
        ("A name of two words, Planted User, here", "planted user"),
        // No minimum length: a short name matches as a word alone.
        ("The user al has it", "al"),
    ]);
}

#[test]
fn a_name_beside_a_mark_is_found() {
    assert_found(&[
        ("'agent'", "agent"),
        ("\"agent\"", "agent"),
        ("`agent`", "agent"),
        ("(agent)", "agent"),
        ("agent.", "agent"),
        ("agent, then", "agent"),
        ("user=agent;", "agent"),
        ("x_agent_y", "agent"),
        ("x-agent-y", "agent"),
        ("agent@PLANTED-PC7", "planted-pc7"),
        ("two\nagent\nlines", "agent"),
    ]);
}

#[test]
fn a_name_that_is_a_folder_of_a_path_is_found() {
    assert_found(&[
        ("C:\\Users\\agent\\.ssh\\config", "agent"),
        ("C:\\Users\\agent", "agent"),
        ("C:/Users/Agent/.ssh", "agent"),
        ("/home/agent/.ssh/config", "agent"),
        ("home/agent", "agent"),
        ("\\\\PLANTED-PC7\\share", "planted-pc7"),
    ]);
}

#[test]
fn every_occurrence_is_looked_at() {
    assert_found(&[
        ("agentspace for agent", "agent"),
        ("agentspace agents agent7 xagent agent", "agent"),
        ("C:\\agentspace\\agent", "agent"),
        // The second starts inside the first, which has a letter before it.
        ("xab ab ab", "ab ab"),
    ]);
}

#[test]
fn a_name_inside_another_word_is_not_found() {
    assert_not_found(&[
        ("agentspace", "agent"),
        ("Agentspace cannot do that", "agent"),
        ("AGENTSPACE_STATE_DIR", "agent"),
        ("agentspace-host-swimcoach", "agent"),
        ("C:\\Users\\someone\\.agentspace\\leases", "agent"),
        ("agents", "agent"),
        ("agent7", "agent"),
        ("7agent", "agent"),
        ("xagent", "agent"),
        ("éagent", "agent"),
        ("agenté", "agent"),
        ("the space", "pace"),
        ("agen", "agent"),
        ("", "agent"),
    ]);
}

#[test]
fn a_name_inside_a_profile_of_agentspace_is_not_found() {
    assert_not_found(&[
        (
            "Profile 'agent-windows' is not supported; agentspace supports Agent-Linux",
            "agent",
        ),
        ("agent-linux", "linux"),
        ("agent-linux", "AGENT"),
    ]);
    assert_found(&[
        ("agent-linux for agent", "agent"),
        ("agent for agent-linux", "agent"),
        ("agent-linux-agent", "agent"),
        ("It belongs to Agent-Linux.", "agent-linux"),
        ("It belongs to agent-linux-7", "agent-linux-7"),
        ("It is agent-laptop", "agent"),
        ("It is agent-linuxbox", "agent"),
    ]);
}

#[test]
fn an_empty_name_is_never_found() {
    assert_not_found(&[("", ""), ("agentspace", ""), ("a b", "")]);
}

#[test]
fn letters_whose_lowercase_is_longer_move_nothing() {
    assert_found(&[
        // The lowercase of İ is two characters, and three bytes for its two.
        ("İİİİ agent", "agent"),
        ("agent İİİİ", "agent"),
        ("İİİİ/agent/İİİİ", "agent"),
        ("for İrem, it says", "İrem"),
        ("for i\u{307}rem, it says", "İrem"),
        ("İİ ÉMILE", "émile"),
        ("ΝΙΚΟΣ", "νικος"),
        ("for Straße.", "STRASSE"),
        // An emoji of four bytes.
        ("\u{1F600}agent\u{1F600}", "agent"),
    ]);
    assert_not_found(&[
        ("İagent", "agent"),
        ("agentİ", "agent"),
        ("İİİİagentspace", "agent"),
        ("İremİ", "İrem"),
        // A name that ends inside a character's folded form.
        ("ß", "s"),
        ("İ", "i"),
    ]);
}

/// The throwaway folder the check is given. It is only text here: nothing is made.
fn root() -> PathBuf {
    Path::new("made-up").join("agentspace-lab-planted")
}

const HOLDS_THE_NAME: &str = "The message holds the user's name";

/// How often the lease CLI's own check says that `message` holds the name of `user`.
fn reported(message: &str, user: Option<&str>) -> usize {
    let problems = leak_problems_for(message, &root(), user);
    problems.iter().filter(|p| *p == HOLDS_THE_NAME).count()
}

#[test]
fn the_lease_cli_check_reports_a_planted_name() {
    for message in [
        "The file could not be written for PlantedUser99.",
        "The file could not be written for planteduser99.",
        "The folder C:\\Users\\PlantedUser99\\.agentspace cannot be read.",
        "The folder ~/x/PlantedUser99/y cannot be read.",
    ] {
        assert_eq!(reported(message, Some("PlantedUser99")), 1, "{message}");
        assert_eq!(reported(message, None), 0, "{message}");
        assert_eq!(reported(message, Some("")), 0, "{message}");
    }
}

#[test]
fn the_lease_cli_check_reports_agent_as_a_word_and_not_in_agentspace() {
    for message in [
        "agentspace could not write the file for agent.",
        "The folder C:\\Users\\agent\\.agentspace cannot be read.",
        "The folder /home/agent/.agentspace cannot be read.",
    ] {
        assert_eq!(reported(message, Some("agent")), 1, "{message}");
    }
    let plain = "agentspace's certificate authority is not usable. Agentspace changed nothing.";
    let problems = leak_problems_for(plain, &root(), Some("agent"));
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn the_lease_cli_check_takes_the_name_from_the_environment() {
    let test = "the_lease_cli_check_takes_the_name_from_the_environment";
    if !planted_names::planted(test, "PlantedUser99", "PLANTED-PC7") {
        return;
    }
    let problems = leak_problems("It could not be written for PlantedUser99.", &root());
    assert_eq!(problems, [HOLDS_THE_NAME]);
}
