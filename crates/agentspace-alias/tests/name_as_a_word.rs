//! The disk tests look for the user's name as a word of its own (E1.18-T01-S02, #0630;
//! docs/conformance.md, "The shared mask").
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The names are planted as
//! arguments, or in the environment of a process of the test's own. The helper's own tests
//! are agentspace-cli's `name_as_a_word.rs`, which run on every system.
#![cfg(windows)]

mod common;
#[path = "../../agentspace-cli/tests/common/planted_names.rs"]
mod planted_names;

use common::{Scratch, assert_plain_message, assert_plain_message_for, scratch};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What the check says of `msg` for a user named `user`, or `None` when it is plain.
fn refusal(scratch: &Scratch, msg: &str, user: Option<&str>) -> Option<String> {
    said(|| assert_plain_message_for(msg, scratch, user))
}

/// What a check that fails says, or `None` when it passes.
fn said(check: impl FnOnce()) -> Option<String> {
    catch_unwind(AssertUnwindSafe(check))
        .err()
        .map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
}

#[track_caller]
fn assert_refused(got: Option<String>) {
    let got = got.expect("The check passed a message that holds a planted name");
    let want = "message holds the user name: ";
    assert!(got.starts_with(want), "Refused for another reason: {got}");
}

#[test]
fn a_planted_user_name_is_refused() {
    let s = scratch("planted name");
    for msg in [
        "The file could not be written for PlantedUser99.",
        "The file could not be written for planteduser99.",
        "The folder ~\\x\\PlantedUser99\\y cannot be read.",
        "The folder ~/x/PlantedUser99/y cannot be read.",
    ] {
        assert_refused(refusal(&s, msg, Some("PlantedUser99")));
        assert_eq!(refusal(&s, msg, None), None);
    }
}

#[test]
fn agent_is_refused_as_a_word_and_not_in_agentspace() {
    let s = scratch("agent");
    for msg in [
        "agentspace could not write the file for agent.",
        "The folder ~\\x\\agent\\y cannot be read.",
        "The folder ~/x/agent/y cannot be read.",
    ] {
        assert_refused(refusal(&s, msg, Some("agent")));
    }
    let plain = "agentspace could not write its alias file. Agentspace changed nothing.";
    assert_eq!(refusal(&s, plain, Some("agent")), None);
}

#[test]
fn the_check_takes_the_name_from_the_environment() {
    let test = "the_check_takes_the_name_from_the_environment";
    if !planted_names::planted(test, "PlantedUser99", "PLANTED-PC7") {
        return;
    }
    let s = scratch("environment");
    let msg = "The file could not be written for PlantedUser99.";
    assert_refused(said(|| assert_plain_message(msg, &s)));
    assert_plain_message("The file could not be written.", &s);
}
