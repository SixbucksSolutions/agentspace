//! `bootstrap` by platform (docs/operator.md, bootstrap; bootstrap on a Windows host; The platform seam).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `bootstrap_keyed_using` in a child of the test binary, under a throwaway home with a throwaway
//! CA, with stand-ins for the AWS CLI, ssh and scp. What each platform is sent is in `sync_and_bootstrap.rs`.
#![cfg(windows)]

mod common;
mod hostcalls;
mod platformcalls;

use common::expect::*;
use common::*;
use platformcalls::*;

const RUNNING: &str = "Running the toolchain bootstrap on the instance...";
/// The messages bootstrap prints, in order.
fn messages(say: &RecSay) -> Vec<String> {
    say.progress_lines()
        .into_iter()
        .filter(|l| l == RUNNING || l.starts_with("Bootstrapped: "))
        .collect()
}

/// `bootstrap` of a host on `platform`: its own instance, one connection over its own alias, its login user's
/// certificate, and its two messages.
fn bootstraps(platform: &'static str, id: &'static str, user: &'static str) {
    let rig = plat_rig(true, &[PRec::new(platform, "ready").id(id)]);
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_bootstrap_keyed(&say, &key(platform)),
            "bootstrap -Host -Platform",
        );
        let log = rig.log();
        rig.same_list(
            "The first AWS call: the host's own instance, from its record",
            &log.calls("aws")[0].args,
            &describe_instances_args(id),
        );
        check_sync(rig, &log, &alias(platform), false);
        rig.same_list(
            "bootstrap's messages",
            &messages(&say),
            &[RUNNING.to_string(), format!("Bootstrapped: {id}")],
        );
        let host = host_name(platform);
        let info = rig.cert_info(&host);
        rig.same(
            "The operator's certificate's key ID",
            &info.key_id,
            &format!("operator-{host}"),
        );
        rig.same_list("Its principal", &info.principals, &[user.to_string()]);
        check_environment(rig, &log);
    });
}

#[test]
fn a_linux_amd64_bootstrap_makes_one_connection_over_its_alias() {
    bootstraps(AMD64, ID3, "ubuntu");
}

#[test]
fn a_linux_arm64_bootstrap_through_its_key_is_its_projects() {
    bootstraps(ARM64, ID2, "ubuntu");
}

#[test]
fn a_windows_bootstrap_makes_one_scp_and_one_ssh_over_its_alias() {
    bootstraps(WINDOWS, ID4, "agent");
}
