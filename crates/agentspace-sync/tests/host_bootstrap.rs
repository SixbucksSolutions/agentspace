//! `bootstrap` of a host with its own CA check, access and clock (docs/operator.md, bootstrap; Programs it
//! starts; The test seam).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `bootstrap_using` in a child of the test binary, under a throwaway home, with stand-ins for the
//! AWS CLI and ssh. What it sends is in `sync_and_bootstrap.rs`.
#![cfg(windows)]

mod common;
mod hostcalls;

use common::expect::*;
use common::hosts::*;
use common::*;
use hostcalls::setup::*;

const RUNNING: &str = "Running the toolchain bootstrap on the instance...";

#[test]
fn bootstrap_starts_the_host_makes_its_access_and_makes_one_connection() {
    let rig = sync_rig(true);
    rig.capture_ssh_stdin();
    rig.watch_file(rig.alias_file(PROJECT));
    rig.watch_file(agentspace_hosts::host_cert_path(&rig.home, PROJECT));
    rig.run(|rig| {
        let alias = alias_of(PROJECT);
        let say = rig.say();
        rig.succeeded(rig.do_bootstrap(&say, PROJECT), "bootstrap -Host");
        let log = rig.log();

        // The host is started and waited for first, from its own record.
        rig.check(
            matches!(log.items.first(), Some(Item::Call(r)) if r.name == "aws"),
            "bootstrap MUST start the host and wait for it before it connects",
        );
        rig.same_list(
            "The first AWS call",
            &log.calls("aws")[0].args,
            &describe_instances_args(ID2),
        );
        // The archive's connection alone, though the laptop could build the CLI.
        check_sync(rig, &log, &alias, false);
        rig.check(log.calls("go").is_empty(), "bootstrap MUST build nothing");
        rig.check(
            log.captured_archive(rig, 1)
                .contains(&"bootstrap.sh".to_string()),
            "The archive MUST hold bootstrap.sh",
        );

        // The operator's key, certificate and alias were there when the ssh started.
        rig.check(
            log.watched("ssh", 1, &alias)
                .is_some_and(|c| c.starts_with(&format!("# agentspace host {PROJECT}; ")))
                && log
                    .watched("ssh", 1, "id_ed25519-cert.pub")
                    .is_some_and(|c| c != "<missing>"),
            "The operator's alias and certificate MUST be written before the ssh starts",
        );
        let lines: Vec<String> = say
            .progress_lines()
            .into_iter()
            .filter(|l| l == RUNNING || l.starts_with("Bootstrapped: "))
            .collect();
        rig.same_list(
            "bootstrap's messages",
            &lines,
            &[RUNNING.to_string(), format!("Bootstrapped: {ID2}")],
        );
        rig.check(
            rig.operator_entries().is_empty(),
            "What a Linux host is sent is never written to a file: no folder of the operator's is made",
        );
        rig.check(say.warnings().is_empty(), "bootstrap MUST print no warning");
        check_environment(rig, &log);
    });
}

#[test]
fn a_bootstrap_whose_script_fails_fails_with_the_steps_name() {
    let rig = sync_rig(false);
    let why = "it ended with exit code 7";
    rig.rule("ssh", 0, SETUP, 1, &setup_failed("bootstrap", why), "");
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_bootstrap(&say, PROJECT), "bootstrap -Host");
        let want = setup_message("bootstrap", why).replace("The set-up of", "The bootstrap of");
        rig.same("The failure message", &f.message, &want);
        let lines = say.progress_lines();
        rig.check(
            lines.iter().any(|l| l == RUNNING)
                && !lines.iter().any(|l| l.starts_with("Bootstrapped: ")),
            "A failed bootstrap MUST print its running message and never `Bootstrapped:`",
        );
    });
}

#[test]
fn a_ca_that_fails_its_check_stops_a_hosts_bootstrap_before_its_ssh() {
    let rig = sync_rig(false);
    rig.remove_home(".agentspace/ca");
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_bootstrap(&say, PROJECT), "bootstrap -Host");
        let want = match agentspace_ca::check_for_sync(&rig.ctx(), &ca_env()) {
            Err(w) => w,
            Ok(_) => panic!("The CA check passed, so this case is not a CA failure"),
        };
        rig.same("The failure message", &f.message, &want.message);
        let log = rig.log();
        rig.check(
            log.calls("ssh").is_empty() && log.calls("scp").is_empty(),
            "No ssh MUST be started when the CA fails its check",
        );
        rig.check(
            !rig.alias_file(PROJECT).exists(),
            "No alias MUST be written when the CA fails its check",
        );
    });
}
