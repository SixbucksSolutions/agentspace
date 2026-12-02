//! A command that acts on a host is given one (D128, "the box ends"; docs/operator.md, Command
//! line, the last command-line check; pins P2 and P4 of v1.0-T04-S01). Every command but `ca` and
//! `guard` is refused with its own message when it is given neither `-Host` nor, for `sync`, `down`
//! and `status`, `-All`; the refusal comes after every other command-line check, writes nothing,
//! reads no file and starts nothing.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every expectation is taken from
//! docs/operator.md and the pins, never from the crate's code. The names that start `r1_`, `r1b_`
//! and `r3_` are the plants' own (conformance/operator/plants/README.md): a case that holds a plant
//! fails on it.

#[path = "common/cli.rs"]
mod cli;

use cli::*;

/// The seven commands that take no host from nowhere, each with its message, exactly (P4).
const REFUSALS: [(&str, &str); 7] = [
    ("deploy", "agentspace: deploy needs -Host <project>."),
    ("up", "agentspace: up needs -Host <project>."),
    ("sync", "agentspace: sync needs -Host <project> or -All."),
    ("bootstrap", "agentspace: bootstrap needs -Host <project>."),
    ("down", "agentspace: down needs -Host <project> or -All."),
    (
        "status",
        "agentspace: status needs -Host <project> or -All.",
    ),
    ("grow", "agentspace: grow needs -Host <project>."),
];

#[test]
fn r1_each_of_the_seven_commands_is_refused_with_no_host_and_its_own_message() {
    for (command, message) in REFUSALS {
        // A home with swimcoach's record and one with no registry: the answer is the same, since
        // the refusal reads no file.
        for home in [Home::with_swimcoach(), Home::new()] {
            let r = home.run(&[command]);
            assert_failure_run(command, &r, message);
            assert!(
                home.registry_is_as_seeded(),
                "{command}: the registry was changed or made"
            );
        }
    }
}

#[test]
fn r1_the_refusal_is_the_same_for_the_command_in_any_case_and_with_quiet() {
    for (command, message) in REFUSALS {
        let home = Home::with_swimcoach();
        let upper = command.to_uppercase();
        assert_failure_run(&upper, &home.run(&[upper.as_str()]), message);
        let r = home.run(&[command, "-Quiet"]);
        assert_failure_run(&format!("{command} -Quiet"), &r, message);
        let r = home.run(&["-Quiet", command]);
        assert_failure_run(&format!("-Quiet {command}"), &r, message);
    }
}

#[test]
fn r1_a_parameter_that_belongs_to_the_command_does_not_stand_in_for_a_host() {
    let cases: [(&[&str], &str); 4] = [
        (
            &["up", "-Alias", "lease-1"],
            "agentspace: up needs -Host <project>.",
        ),
        (
            &["deploy", "-InstanceType", "m9g.2xlarge"],
            "agentspace: deploy needs -Host <project>.",
        ),
        (
            &["grow", "-GiB", "4"],
            "agentspace: grow needs -Host <project>.",
        ),
        (
            &["status", "-GiB", "4"],
            "agentspace: status needs -Host <project> or -All.",
        ),
    ];
    for (args, message) in cases {
        let home = Home::with_swimcoach();
        assert_failure_run(&format!("{args:?}"), &home.run(args), message);
    }
}

#[test]
fn r1_a_line_that_names_a_host_is_not_refused_for_having_none() {
    // `-Host swimcoach` and `-All` both get past the check; what follows is the command's own.
    let home = Home::with_swimcoach();
    for (command, _) in REFUSALS {
        let r = home.run(&[command, "-Host", "swimcoach"]);
        assert!(
            !r.err().contains("needs -Host"),
            "{command} -Host swimcoach was refused for having no host"
        );
    }
    for command in ["sync", "down", "status"] {
        let r = home.run(&[command, "-All"]);
        assert!(
            !r.err().contains("needs -Host"),
            "{command} -All was refused for having no host"
        );
    }
}

#[test]
fn r1_ca_and_guard_need_no_host() {
    // `ca` stops at its first step in the throwaway home and `guard` at its lease file; neither is
    // refused for having no host.
    let home = Home::new();
    for command in ["ca", "guard"] {
        let r = home.run(&[command]);
        assert!(
            !r.err().contains("needs -Host"),
            "{command} was refused for having no host"
        );
    }
}

#[test]
fn r1b_the_other_command_line_checks_keep_their_messages_and_come_first() {
    let cases: [(&[&str], String); 8] = [
        (
            &["status", "-InstanceType", "m9g.xlarge"],
            "agentspace: -InstanceType applies to deploy alone.".to_string(),
        ),
        (
            &["down", "-InstanceType", "m9g.xlarge"],
            "agentspace: -InstanceType applies to deploy alone.".to_string(),
        ),
        (
            &["deploy", "-InstanceType", "bad"],
            "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not 'bad'."
                .to_string(),
        ),
        (
            &["status", "-Alias", "x"],
            "agentspace: -Alias applies to up alone.".to_string(),
        ),
        (
            &["up", "-Alias", "bad!"],
            "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'."
                .to_string(),
        ),
        (
            &["grow", "-GiB", "0"],
            "agentspace: -GiB MUST be 1 or more for grow, not '0'.".to_string(),
        ),
        (
            &["grow", "-GiB", "-1"],
            "agentspace: -GiB MUST be 1 or more for grow, not '-1'.".to_string(),
        ),
        (
            &["status", "-Platform", "linux/amd64"],
            PLATFORM_NEEDS_HOST.to_string(),
        ),
    ];
    for (args, message) in cases {
        let home = Home::with_swimcoach();
        assert_failure_run(&format!("{args:?}"), &home.run(args), &message);
    }
}

#[test]
fn r1b_a_provision_with_no_host_keeps_its_own_message() {
    let home = Home::with_swimcoach();
    assert_failure_run("provision", &home.run(&["provision"]), PROVISION_NEEDS_HOST);
}

#[test]
fn r1b_the_help_of_a_command_needs_no_host() {
    for (command, _) in REFUSALS {
        let home = Home::new();
        let r = home.run(&[command, "-h"]);
        assert_eq!(r.code, Some(0), "{command} -h: {:?}", r.err());
        assert_eq!(r.err(), "", "{command} -h");
        assert!(
            r.out().starts_with("Usage: agentspace-operator "),
            "{command} -h"
        );
    }
}

#[test]
fn r3_all_with_a_missing_registry_acts_on_no_host_and_prints_nothing() {
    for command in ["status", "down"] {
        let home = Home::new();
        let r = home.run(&[command, "-All"]);
        assert_eq!(r.code, Some(0), "{command} -All: {:?}", r.err());
        assert_eq!(r.out(), "", "{command} -All: stdout");
        // `status` also reports the lease state file, which the throwaway home does not hold; no
        // host line is printed and no program is started.
        let err = r.err();
        assert!(!err.contains("Host      "), "{command} -All: {err:?}");
        assert!(
            !err.contains("AGENTSPACE_AWS_CMD"),
            "{command} -All: {err:?}"
        );
        if command == "down" {
            assert_eq!(err, "", "{command} -All: stderr");
        }
        assert!(r.written.is_empty(), "{command} -All wrote {:?}", r.written);
    }
}
