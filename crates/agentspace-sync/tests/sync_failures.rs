//! `sync`'s failures: a step of the host's, the localswim CLI's, the CA check before the host is touched, the
//! start-and-wait step's, and the operator folder's (docs/operator.md, sync; AWS failures; Starting a host and
//! waiting for it; What the prototype took from its checkout, FA-16).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each case runs `sync` in a child of the
//! test binary, with one stand-in call made to fail, and checks the message, and that nothing
//! after the failing call was started (A failure MUST end the command at once).
#![cfg(windows)]

mod common;

use agentspace_operator_api::{CallerFailure, SIGN_IN_MESSAGE};
use common::*;

/// A step of the host's that failed ends `sync` with the step's name, the host's reason and where the output is,
/// and nothing is started after it.
#[test]
fn a_failed_step_of_the_hosts_fails_sync_with_its_name() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.enable_push();
    let why = "it ended with exit code 1";
    rig.rule("ssh", 0, SETUP, 1, &setup_failed("install", why), "");
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        rig.same(
            "The failure message",
            &f.message,
            &sync_message("install", why),
        );
        rig.check(
            rig.log().remote_calls().len() == 1,
            "Nothing MUST be started after the connection whose step failed, the push least of all",
        );
    });
}

/// The localswim CLI's own failures come once the host's steps are done.
#[test]
fn a_cli_that_is_not_built_fails_sync() {
    for_the_cli("go", "", "agentspace: Building the localswim CLI failed.");
}

#[test]
fn a_cli_the_host_does_not_take_fails_sync() {
    for_the_cli(
        "ssh",
        SETUP_CLI,
        "agentspace: Installing the localswim CLI failed.",
    );
}

fn for_the_cli(program: &'static str, call: &'static str, message: &'static str) {
    let rig = Rig::new(true);
    rig.make_ca();
    rig.rule(program, 0, call, 1, "", "");
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        rig.same("The failure message", &f.message, message);
        rig.check(
            say.progress_lines()
                .iter()
                .any(|l| l == "Syncing the host: rules..."),
            "The host's own steps MUST all be done",
        );
    });
}

// ---------------------------------------------------------------- Step 1: the CA, first

fn ca_failure_case(setup: impl Fn(&Rig), spec_text: impl Fn(&Rig) -> Option<String>) {
    let rig = Rig::new(false);
    setup(&rig);
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        let Err(want) = agentspace_ca::check_for_sync(&rig.ctx(), &ca_env()) else {
            panic!("The CA check passed, so this case is not a CA failure");
        };
        rig.same(
            "sync's failure is the CA check's own message",
            &f.message,
            &want.message,
        );
        if let Some(text) = spec_text(rig) {
            rig.same("The spec's message", &f.message, &text);
        }
        let log = rig.log();
        rig.check(
            log.all_calls().is_empty(),
            "A failing CA check MUST end sync before the box, or AWS, is touched",
        );
        rig.check(
            say.progress_lines().is_empty(),
            "A failing CA check prints no progress",
        );
    });
}

#[test]
fn step_1_a_laptop_with_no_ca_fails_and_never_creates_one() {
    ca_failure_case(
        |_rig| {},
        |rig| {
            let key = rig
                .home
                .join(".agentspace")
                .join("ca")
                .join("agentspace_ca");
            Some(format!(
                "agentspace: {} does not exist; run ca.",
                key.display()
            ))
        },
    );
}

#[test]
fn step_1_sync_never_creates_a_ca() {
    let rig = Rig::new(false);
    rig.run(|rig| {
        let say = rig.say();
        let _ = rig.do_sync(&say);
        rig.check(
            !rig.home.join(".agentspace").join("ca").exists(),
            "sync MUST NOT create a CA",
        );
    });
}

#[test]
fn step_1_a_half_made_ca_fails_with_cas_message() {
    ca_failure_case(
        |rig| {
            rig.make_ca();
            rig.remove_home(".agentspace/ca/agentspace_ca.pub");
        },
        |rig| {
            let key = rig
                .home
                .join(".agentspace")
                .join("ca")
                .join("agentspace_ca");
            let public = rig
                .home
                .join(".agentspace")
                .join("ca")
                .join("agentspace_ca.pub");
            Some(format!(
                "agentspace: {} exists but {} does not. ca does not repair a half-made CA: restore the public key, or write it again from the private key with ssh-keygen -y, then run ca again.",
                key.display(),
                public.display()
            ))
        },
    );
}

#[test]
fn step_1_a_missing_ssh_keygen_fails_first_with_cas_step_1_message() {
    ca_failure_case(
        |rig| {
            rig.make_ca();
            rig.set_system_root(rig.root.join("no-system-root"));
        },
        |rig| {
            let keygen = rig
                .root
                .join("no-system-root")
                .join("System32")
                .join("OpenSSH")
                .join("ssh-keygen.exe");
            Some(format!(
                "agentspace: {} is missing; install the Windows OpenSSH client.",
                keygen.display()
            ))
        },
    );
}

#[test]
fn step_1_a_ca_in_a_git_working_tree_fails_as_ca_fails_it() {
    // `ca`'s step 2 is part of sync's check (FA-14): a `.git` entry above the CA's folder.
    ca_failure_case(
        |rig| {
            rig.make_ca();
            rig.mkdir_home(".git");
        },
        |rig| {
            let ca = rig.home.join(".agentspace").join("ca");
            Some(format!(
                "agentspace: {} is inside {}; the CA key MUST NOT live in a synced folder or in the repo.",
                ca.display(),
                rig.home.display()
            ))
        },
    );
}

// ---------------------------------------------------------------- Step 2: start and wait

#[test]
fn step_2_an_expired_sign_in_fails_with_the_sign_in_message_before_the_host_is_touched() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.rule(
        "aws",
        0,
        "describe-instances",
        255,
        "",
        "Unable to locate credentials\\n",
    );
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        rig.same("The failure message", &f.message, SIGN_IN_MESSAGE);
        rig.check(
            f.caller == CallerFailure::Same,
            "The sign-in failure's caller line is the person's message",
        );
        rig.check(
            rig.log().remote_calls().is_empty(),
            "No ssh or scp may start",
        );
    });
}

#[test]
fn step_2_an_instance_in_another_state_fails_without_touching_the_host() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.rule(
        "aws",
        0,
        "describe-instances",
        0,
        &json_instance("terminated"),
        "",
    );
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        rig.same(
            "The failure message",
            &f.message,
            &format!("agentspace: Instance {ID} is terminated."),
        );
        rig.check(
            rig.log().remote_calls().is_empty(),
            "No ssh or scp may start",
        );
    });
}

// ---------------------------------------------------------------- The operator folder (FA-16)

#[test]
fn an_operator_folder_that_cannot_be_written_fails_before_anything_is_copied() {
    // The one file a sync of a Linux host writes there is the CLI's build.
    let rig = Rig::new(true);
    rig.make_ca();
    // A file where the operator's folder has to be.
    rig.write_home(".agentspace/operator", b"not a folder");
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_sync(&say), "sync");
        // The path is the first one whose creation or write failed: the operator's folder
        // itself, never a file or folder below it (operator.md, What the prototype took from its
        // checkout, FA-16; architect, 2026-11-19, for E0.06-T03-S02).
        let operator = rig.home.join(".agentspace").join("operator");
        rig.same(
            "The failure message, which names the operator's folder itself",
            &f.message,
            // A file is there already: Windows error 183.
            &format!(
                "agentspace: Cannot write {}: Windows error 183.",
                operator.display()
            ),
        );
        let log = rig.log();
        rig.check(
            log.remote_calls().is_empty(),
            "Nothing may be built or sent when the build cannot be written",
        );
    });
}
