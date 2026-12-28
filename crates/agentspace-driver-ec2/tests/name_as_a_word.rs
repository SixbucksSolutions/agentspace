//! The EC2 driver's tests look for the user's and the computer's name as a word of its own
//! (E1.18-T01-S02, #0630; docs/conformance.md, "The shared mask").
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The names are planted as
//! arguments: no test here reads or changes this process's environment for one. The helper's own tests
//! are agentspace-cli's `name_as_a_word.rs`, which run on every system.
#![cfg(windows)]

mod common;

use common::Fx;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What the check says of `msg` for a user and a computer of these names, or `None` when it is plain.
fn refusal(fx: &Fx, msg: &str, user: Option<&str>, computer: Option<&str>) -> Option<String> {
    catch_unwind(AssertUnwindSafe(|| {
        fx.assert_plain_for(msg, user, computer)
    }))
    .err()
    .map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default())
}

#[track_caller]
fn assert_refused(got: Option<String>, var: &str) {
    let got = got.expect("The check passed a message that holds a planted name");
    let want = format!("The message holds the {var}: ");
    assert!(got.starts_with(&want), "Refused for another reason: {got}");
}

#[test]
fn a_planted_user_or_computer_name_is_refused() {
    let fx = Fx::without_ca();
    let user = Some("PlantedUser99");
    let computer = Some("PLANTED-PC7");
    for msg in [
        "The file could not be written for PlantedUser99.",
        "The file could not be written for planteduser99.",
        "The folder ~/x/PlantedUser99/y cannot be read.",
    ] {
        assert_refused(refusal(&fx, msg, user, computer), "USERNAME");
        assert_eq!(refusal(&fx, msg, None, computer), None);
    }
    for msg in [
        "The file could not be written on PLANTED-PC7.",
        "The file could not be written on planted-pc7.",
    ] {
        assert_refused(refusal(&fx, msg, user, computer), "COMPUTERNAME");
        assert_eq!(refusal(&fx, msg, user, None), None);
    }
}

#[test]
fn agent_is_refused_as_a_word_and_not_in_agentspace() {
    let fx = Fx::without_ca();
    let agent = Some("agent");
    for msg in [
        "agentspace could not write the file for agent.",
        "The folder ~/x/agent/y cannot be read.",
    ] {
        assert_refused(refusal(&fx, msg, agent, None), "USERNAME");
        assert_refused(refusal(&fx, msg, None, agent), "COMPUTERNAME");
    }
    let plain = "agentspace's certificate authority is not usable. Agentspace changed nothing.";
    assert_eq!(refusal(&fx, plain, agent, agent), None);
}
