//! The disk tests look for the user's name as a word of its own (E1.18-T01-S02, #0630;
//! docs/conformance.md, "The shared mask").
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The helper's own tests are
//! agentspace-cli's `name_as_a_word.rs`, which run on every system.
#![cfg(windows)]

mod common;
#[path = "../../agentspace-cli/tests/common/planted_names.rs"]
mod planted_names;

use common::names_the_user;

#[test]
fn a_planted_user_name_is_found() {
    if !planted_names::planted(
        "a_planted_user_name_is_found",
        "PlantedUser99",
        "PLANTED-PC7",
    ) {
        return;
    }
    for text in [
        "the key could not be written for PlantedUser99.",
        "the key could not be written for planteduser99.",
        "the folder ~\\x\\PlantedUser99\\y cannot be read.",
    ] {
        assert!(names_the_user(text), "Not found: {text}");
    }
    assert!(!names_the_user("the key could not be written."));
}

#[test]
fn agent_is_found_as_a_word_and_not_in_agentspace() {
    let test = "agent_is_found_as_a_word_and_not_in_agentspace";
    if !planted_names::planted(test, "agent", "PLANTED-PC7") {
        return;
    }
    assert!(names_the_user("agentspace has no key for agent."));
    assert!(names_the_user("the folder ~/x/agent/y cannot be read."));
    let plain = "agentspace's certificate authority is not usable: ~/.agentspace/leases/x.";
    assert!(!names_the_user(plain));
}
