//! A whole `sync` with its own CA check, access, clock and push: its calls, its messages and its programs'
//! environment (docs/operator.md, sync; The test seam; Environment variables). What it sends over each
//! connection is in `sync_and_bootstrap.rs`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every test runs `sync` in a child of the
//! test binary under a throwaway home, with stand-ins for the AWS CLI, ssh, scp and go (see
//! `common`). The push is off unless a test turns it on, since `LOCALAPPDATA` is then
//! unset and so there is no receipt.
//!
//! No test here reaches the real `go` or `C:\Projects\localswim` (operator.md, The test seam, "Not
//! covered"): `go` is the rig's stand-in, handed to `sync` by the rig's `go` finder, and the
//! localswim checkout is a folder of the rig's own (`common`).
#![cfg(windows)]

mod common;

use common::expect::*;
use common::*;

#[test]
fn sync_makes_one_connection_for_the_archive_and_one_for_the_cli() {
    let rig = Rig::new(true);
    rig.make_ca();
    rig.with_claude_md();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
        let log = rig.log();
        rig.same_list(
            "sync's messages",
            &sync_lines(&say),
            &expected_sync_lines("linux/arm64", true),
        );
        check_sync(rig, &log, "agentspace-host.swimcoach", true);
        rig.check(
            say.warnings().is_empty(),
            "sync, with the push off, MUST print no warning",
        );
        rig.check(
            say.progress_lines()
                .iter()
                .any(|l| l == "Installed the localswim CLI."),
            "sync MUST say that the CLI is installed",
        );
    });
}

#[test]
fn sync_starts_the_host_before_it_touches_it() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
        let log = rig.log();
        let first_remote = log
            .items
            .iter()
            .position(|i| matches!(i, Item::Call(r) if r.name != "aws"))
            .expect("sync started no ssh or scp");
        let aws_before = log.items[..first_remote]
            .iter()
            .filter(|i| matches!(i, Item::Call(r) if r.name == "aws"))
            .count();
        rig.check(
            aws_before >= 1,
            "The start-and-wait step MUST run before the first ssh or scp",
        );
        let first = log.calls("aws");
        rig.same_list(
            "The first AWS call",
            &first[0].args,
            &describe_instances_args(ID),
        );
        rig.check(
            log.calls("aws").iter().all(|c| {
                c.args.len() >= 2 && c.args.windows(2).any(|w| w == ["--region", "us-east-2"])
            }),
            "Every AWS call MUST pass --region us-east-2",
        );
    });
}

#[test]
fn sync_skips_the_localswim_cli_when_go_is_missing() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.with_claude_md();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "A missing go is not a failure");
        let log = rig.log();
        rig.same_list(
            "sync's messages",
            &sync_lines(&say),
            &expected_sync_lines("linux/arm64", false),
        );
        rig.check(log.calls("go").is_empty(), "Without go, nothing is built");
        check_sync(rig, &log, "agentspace-host.swimcoach", false);
        rig.check(
            say.progress_lines().iter().any(|l| l == SKIP_LINE),
            "The skip message MUST be printed as a progress line, exactly",
        );
    });
}

#[test]
fn sync_skips_the_localswim_cli_when_the_checkout_is_missing() {
    // `go` is found, and the rig's localswim folder is not there.
    let rig = Rig::new(true);
    rig.make_ca();
    rig.without_checkout();
    rig.run(|rig| {
        rig.check(
            !rig.localswim().exists() && !built(rig),
            "The rig's localswim folder MUST be gone for this case",
        );
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "A missing checkout is not a failure");
        let log = rig.log();
        rig.same_list(
            "sync's messages",
            &sync_lines(&say),
            &expected_sync_lines("linux/arm64", false),
        );
        rig.check(
            log.calls("go").is_empty(),
            "Without the checkout, go MUST NOT run",
        );
        check_sync(rig, &log, "agentspace-host.swimcoach", false);
        rig.check(
            say.progress_lines().iter().any(|l| l == SKIP_LINE),
            "The skip message MUST be printed as a progress line, exactly",
        );
        rig.check(
            !rig.localswim().exists(),
            "sync MUST NOT create the localswim checkout",
        );
    });
}

#[test]
fn sync_builds_the_localswim_cli_exactly_as_fb14_gives_it() {
    // The stand-in go runs in the rig's own localswim folder, and writes the output file.
    let rig = Rig::new(true);
    rig.make_ca();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
        let log = rig.log();
        let go = log.calls("go");
        rig.check(go.len() == 1, "sync MUST run go once");
        // From v0.07 the build's output is in the command's own folder (operator.md, The operator's
        // folder, one per command).
        let out = rig
            .home
            .join(".agentspace")
            .join("operator");
        let folder = command_folder_of(&go[0].args[4]).expect("The command's own folder");
        rig.check(
            go[0].args.len() == 6
                && go[0].args[0] == "build"
                && go[0].args[1] == "-trimpath"
                && go[0].args[2] == "-ldflags=-s -w"
                && go[0].args[3] == "-o"
                && go[0].args[5] == "./cmd/localswim",
            "The build MUST be exactly `go build -trimpath \"-ldflags=-s -w\" -o <out> ./cmd/localswim`, with no other flag",
        );
        let out = out.join(folder).join("localswim-linux-arm64");
        rig.same_path("The build's output file", &go[0].args[4], &out);
        rig.same_folder(
            "The folder the build runs in, the localswim checkout",
            &go[0].cwd,
            &rig.localswim(),
        );
        rig.check(
            listing(&rig.localswim()).is_empty(),
            "The build MUST write nothing into the checkout but what go itself writes: the output goes to the operator's folder",
        );
        rig.check(
            go[0].goos == "linux" && go[0].goarch == "arm64" && go[0].cgo == "0",
            "The build MUST see GOOS=linux, GOARCH=arm64 and CGO_ENABLED=0",
        );
        // The three variables are for go build only: nothing started afterwards sees them.
        let all = log.all_calls();
        let at = all.iter().position(|c| c.name == "go").unwrap();
        let leaked = all[at + 1..]
            .iter()
            .filter(|c| c.goos != "<unset>" || c.goarch != "<unset>" || c.cgo != "<unset>")
            .count();
        rig.check(
            leaked == 0,
            "GOOS, GOARCH and CGO_ENABLED MUST be for go build only, and none of them may reach a later program",
        );
        let before = all[..at]
            .iter()
            .filter(|c| c.goos != "<unset>" || c.goarch != "<unset>" || c.cgo != "<unset>")
            .count();
        rig.check(before == 0, "The three variables MUST NOT be set before the build");
        // And the build's progress line.
        rig.check(
            say.progress_lines()
                .iter()
                .any(|l| l == "Building the localswim CLI for linux/arm64..."),
            "sync MUST print `Building the localswim CLI for linux/arm64...`",
        );
    });
}

#[test]
fn the_pinned_sync_is_that_sync_and_skips_the_cli_when_no_go_is_on_path() {
    // The pinned entry point itself, which finds `go` on `PATH` and builds from the spec's fixed
    // folder. It runs only where no `go` can be found (the rig refuses otherwise), so it skips the
    // build without looking at that folder; everything else is the same sync: the real CA check,
    // the start-and-wait, the calls in order, and the forced push over the host's own alias.
    let rig = Rig::new(false);
    rig.make_ca();
    rig.with_claude_md();
    rig.enable_push();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_pinned_sync(&say), "The pinned sync");
        let log = rig.log();
        rig.same_list(
            "The pinned sync's messages",
            &sync_lines(&say),
            &expected_sync_lines("linux/arm64", false),
        );
        let names: Vec<&str> = log.remote_calls().iter().map(|c| c.name.as_str()).collect();
        rig.check(
            names == ["ssh", "ssh"],
            "The pinned sync MUST make the archive's connection and the push's",
        );
        rig.same_list(
            "The first AWS call",
            &log.calls("aws")[0].args,
            &describe_instances_args(ID),
        );
        let last = log.remote_calls().into_iter().last().unwrap();
        rig.check(
            last.args.len() == 6
                && last.args[..5]
                    == svec(&[
                        "-o",
                        "ClearAllForwardings=yes",
                        "-o",
                        "BatchMode=yes",
                        "agentspace-host.swimcoach",
                    ])[..],
            "The pinned sync's last call MUST be the push's ssh over `agentspace-host.swimcoach`",
        );
        rig.check(log.calls("go").is_empty(), "No go was on PATH, so none ran");
        rig.check(
            say.progress_lines().iter().any(|l| l == SKIP_LINE),
            "With no go on PATH the pinned sync MUST print the skip message",
        );
        check_environment(rig, &log);
        // Its push is forced: a second run pushes again, whatever the stamp says.
        rig.succeeded(rig.do_pinned_sync(&say), "The second pinned sync");
        let pushes = rig
            .log()
            .calls("ssh")
            .iter()
            .filter(|c| c.args.iter().any(|a| a == "BatchMode=yes"))
            .count();
        rig.check(
            pushes == 2,
            &format!("The pinned sync's push is forced, so two runs MUST push twice; they pushed {pushes} times"),
        );
    });
}

#[test]
fn every_program_sync_starts_gets_the_environment_rules() {
    let rig = Rig::new(true);
    rig.make_ca();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
        let log = rig.log();
        check_environment(rig, &log);
        // An scp is a Windows host's alone, in `platform_sync.rs`.
        for name in ["aws", "ssh", "go"] {
            rig.check(
                !log.calls(name).is_empty(),
                &format!("No {name} call was seen"),
            );
        }
    });
}

/// What the host's steps print comes on the connection's stderr and goes to sync's. The host's own lines, on its
/// stdout, are read and not passed on.
#[test]
fn sync_passes_the_hosts_output_through_and_not_its_lines() {
    let rig = Rig::new(false);
    rig.make_ca();
    let said = "install.sh: stand-in line\\n";
    rig.rule("ssh", 0, SETUP, 0, &setup_good(1), said);
    let out = rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
    });
    let Some(out) = out else { return };
    assert!(
        out.stderr.contains("install.sh: stand-in line"),
        "The host's output MUST reach sync's stderr"
    );
    assert!(
        !out.stdout.contains("agentspace-setup: ") && !out.stderr.contains("agentspace-setup: "),
        "The host's lines are the operator's to read"
    );
}

#[test]
fn sync_with_a_quiet_say_prints_nothing_of_its_own() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.with_claude_md();
    let Some(out) = rig.run(|rig| {
        let say = rig.quiet_say();
        rig.succeeded(rig.do_sync(&say), "sync");
    }) else {
        return;
    };
    for text in [SYNCING, "Syncing the host: ", "Skipping the localswim CLI"] {
        assert!(
            !out.stdout.contains(text) && !out.stderr.contains(text),
            "sync MUST speak only through its Say: `{text}` reached the streams"
        );
    }
}

#[test]
fn sync_pushes_the_token_forced() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.with_claude_md();
    rig.enable_push();
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync");
        let log = rig.log();
        let last = log.remote_calls().into_iter().last().unwrap();
        rig.check(
            last.name == "ssh" && last.args.len() == 6,
            "The push's ssh MUST be started after the archive's, with six arguments",
        );
        rig.check(
            last.args[0] == "-o"
                && last.args[1] == "ClearAllForwardings=yes"
                && last.args[2] == "-o"
                && last.args[3] == "BatchMode=yes"
                && last.args[4] == "agentspace-host.swimcoach",
            "The push MUST be `ssh -o ClearAllForwardings=yes -o BatchMode=yes agentspace-host.swimcoach <remote command>`",
        );
        rig.check(
            last.args[5].contains(ZONE) && !last.args[5].contains(TOKEN),
            "The push's remote command MUST name the zone and MUST NOT carry the token",
        );
        let stdin = std::fs::read(rig.root.join("stdin.bin")).unwrap();
        rig.check(
            stdin == format!("LOCALSWIM_URL={BASE}\nLOCALSWIM_TOKEN={TOKEN}\n").as_bytes(),
            "The push's stdin MUST be exactly the two lines",
        );
        rig.check(
            !log.calls("aws").iter().any(|c| c.args.iter().any(|a| a.contains(TOKEN)))
                && !log
                    .all_calls()
                    .iter()
                    .any(|c| c.args.iter().any(|a| a.contains(TOKEN))),
            "The token MUST NOT be in any program's arguments",
        );
        rig.check(say.warnings().is_empty(), "A confirmed push prints no warning");
        let ssh_before = log.calls("ssh").len();
        // The push is confirmed and stamped now, so an unforced push would be skipped. sync's is
        // forced: the second run MUST push again.
        rig.succeeded(rig.do_sync(&say), "The second sync");
        let log = rig.log();
        let pushes = log
            .calls("ssh")
            .iter()
            .filter(|c| c.args.iter().any(|a| a == "BatchMode=yes"))
            .count();
        rig.check(
            pushes == 2 && log.calls("ssh").len() > ssh_before,
            &format!("sync's push is forced, so two runs MUST push twice; they pushed {pushes} times"),
        );
    });
}

#[test]
fn a_push_that_the_host_does_not_confirm_warns_and_does_not_fail_sync() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.enable_push();
    // The host prints no hash line.
    rig.rule("ssh", 0, "BatchMode=yes", 0, "", "");
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_sync(&say), "sync MUST NOT fail on the push");
        let warnings = say.warnings();
        rig.check(
            warnings
                .iter()
                .any(|w| w.contains("The instance did not confirm the localswim token")),
            "An unconfirmed push MUST warn that the instance did not confirm the localswim token",
        );
    });
}
