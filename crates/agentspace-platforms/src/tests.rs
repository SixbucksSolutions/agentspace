//! The Linux rows against today's steps (E0.12-T03-S03, part 1; the dev lead's pin P1): each row,
//! for both Linux platforms, equals the fixture copied from today's producer, and the two
//! platforms differ only in the image, a new stack's instance type and the localswim target.

use std::path::{Path, PathBuf};

use agentspace_operator_api::{Delivery, HostPlatform};

use crate::{LINUX_AMD64, LINUX_ARM64, fixtures};

const BOTH: [&crate::Linux; 2] = [&LINUX_ARM64, &LINUX_AMD64];
/// A connection's stamp, made up.
const STAMP: &str = "abcdefghij";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files `box_system.files` names, sorted by path, each with its path in the repository
/// (D138, B1).
fn listed_files() -> Vec<(String, PathBuf)> {
    let mut names = crate::embed_list::parse_list(include_str!("../box_system.files"))
        .unwrap()
        .embedded;
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let path = repo().join("box/system").join(&name);
            (name, path)
        })
        .collect()
}

/// The remote command of `script` on `platform`, which every row's text passes through.
fn remote(platform: &dyn HostPlatform, script: &str) -> String {
    platform.remote_command(script).unwrap()
}

#[test]
fn the_remote_command_is_the_script_itself_on_both_linux_platforms() {
    for platform in BOTH {
        for script in [
            "true",
            fixtures::GROW_SCRIPT,
            fixtures::PUSH_SCRIPTS[1].1,
            "",
        ] {
            assert_eq!(remote(platform, script), script, "{}", platform.platform());
        }
    }
}

#[test]
fn the_sync_plans_files_are_the_listed_box_system_files_byte_for_byte() {
    // D138, B1: the embedded set is the list's, and a file under box/system the list does not
    // name, a cache above all, is not in it.
    let on_disk = listed_files();
    let names: Vec<&str> = on_disk.iter().map(|(n, _)| n.as_str()).collect();
    for platform in BOTH {
        let plan = platform.sync_plan().unwrap();
        let embedded: Vec<&str> = plan.files.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            embedded,
            names,
            "{}: the file list differs",
            platform.platform()
        );
        for ((name, bytes), (_, path)) in plan.files.iter().zip(&on_disk) {
            let disk = std::fs::read(path).unwrap();
            assert!(*bytes == disk.as_slice(), "Embedded {name} differs");
        }
        assert!(names.contains(&"install.sh"));
    }
}

#[test]
fn no_embedded_file_is_a_cache_a_tool_left() {
    // #0343: a __pycache__ under box/system once shipped through sync.
    for platform in BOTH {
        let plan = platform.sync_plan().unwrap();
        for (name, _) in plan.files {
            assert!(
                !name.split('/').any(|part| part == "__pycache__") && !name.ends_with(".pyc"),
                "{}: {name} is a cache",
                platform.platform()
            );
        }
    }
}

#[test]
fn the_list_holds_the_files_of_box_system_at_v1_24() {
    // D138's 17 files, the 3 that E1.05-T01-S02 adds (D153 F11, F12; D156 T9): agentspace-touch,
    // agentspace-alive.service and sshrc, the 1 that E1.10-T01-S02 adds (D181 H7):
    // agentspace-sshd-restore, the 2 that E1.10-T01-S05 adds (D181 G6): gh and git, the 2 that
    // E1.13-T01-S02 adds (D191 F1): agentspace-forwards and agentspace-forwards.service, the 2
    // that E1.14-T01-S04 adds (D197 S2, S3): agentspace-codex-settings and codex-config.toml, the 2
    // that E1.14-T01-S05 adds (D197 K4, K6): agentspace-ask and agentspace-answer, the 2 that E1.14-T02-S01
    // adds (D197 R2, R3): agentspace-codex-rules and codex-rules.md, the 2 that E1.15-T02-S09 adds
    // (D209 X11): agentspace-disk and agentspace-disks.service, the 1 that E1.15-T02-S10 adds
    // (D209 X16): 60-agentspace-journal.conf, and the host command (D262 P2).
    let names: Vec<String> = listed_files().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), 35);
    for name in [
        "install.sh",
        "idle.conf",
        "agentspace-idle-check",
        "localswim",
        "agentspace",
        "agentspace-touch",
        "agentspace-alive.service",
        "sshrc",
        "agentspace-sshd-restore",
        "gh",
        "git",
        "agentspace-forwards",
        "agentspace-forwards.service",
        "agentspace-codex-settings",
        "codex-config.toml",
        "agentspace-ask",
        "agentspace-answer",
        "agentspace-codex-rules",
        "codex-rules.md",
        "agentspace-disk",
        "agentspace-disks.service",
        "60-agentspace-journal.conf",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} MUST be listed");
    }
}

/// The set-up over two connections (D244 B3; #0647): `setup.sh` first, then `bootstrap.sh`, each the
/// repository's own bytes, and the two commands `box/tests/test_agentspace_setup.py` runs.
#[test]
fn the_host_setup_is_the_repositorys_two_scripts_and_the_two_tested_commands() {
    let on_disk: Vec<(&str, Vec<u8>)> = ["setup.sh", "bootstrap.sh"]
        .into_iter()
        .map(|name| (name, std::fs::read(repo().join("box").join(name)).unwrap()))
        .collect();
    for platform in BOTH {
        let name = platform.platform();
        let setup = platform.host_setup(STAMP).unwrap();
        assert_eq!(setup.scripts.len(), 2, "{name}");
        for ((got, bytes), (want, disk)) in setup.scripts.iter().zip(&on_disk) {
            assert_eq!(got, want, "{name}");
            assert!(*bytes == disk.as_slice(), "{name}: {want} differs");
            assert!(bytes.starts_with(b"#!/bin/bash\n") && !bytes.contains(&b'\r'));
        }
        assert_eq!(
            setup.run_command,
            remote(platform, fixtures::SETUP_RUN),
            "{name}"
        );
        assert_eq!(
            setup.localswim_command,
            remote(platform, fixtures::SETUP_LOCALSWIM),
            "{name}"
        );
    }
}

/// What each kind of run does, in the names of `setup.sh` (#0652). (plants pl01 to pl03)
#[test]
fn the_steps_of_each_kind_of_run_are_setup_shs_own() {
    let script = std::fs::read_to_string(repo().join("box/setup.sh")).unwrap();
    for platform in BOTH {
        let setup = platform.host_setup(STAMP).unwrap();
        assert_eq!(
            setup.steps,
            ["install", "patch", "bootstrap", "swap", "rules"]
        );
        assert_eq!(setup.sync_steps, ["install", "patch", "swap", "rules"]);
        assert_eq!(setup.bootstrap_steps, ["bootstrap"]);
        // Every step the script has is in a set-up, in the script's own order.
        let known = format!("\nknown_steps=({})\n", setup.steps.join(" "));
        assert!(script.contains(&known));
        assert_eq!(setup.files_folder, "system/");
        assert!(script.contains("\"$folder/system/install.sh\""));
        assert_eq!(setup.output, "/run/agentspace-setup/output");
        assert_eq!(setup.delivery, Delivery::Stdin);
        // The stamp changes nothing here, where each command names its own temporary files.
        assert_eq!(setup, platform.host_setup("zyxwvutsrq").unwrap());
    }
}

/// D181 H8: nothing is unpacked or copied under `/tmp`, where any login user could put files first. (plant pl04)
#[test]
fn the_set_ups_commands_name_nothing_under_tmp() {
    for platform in BOTH {
        let setup = platform.host_setup(STAMP).unwrap();
        for command in [&setup.run_command, &setup.localswim_command] {
            assert!(!command.contains("tmp"), "{command}");
            assert!(!command.contains("cd ~"), "{command}");
            assert!(command.contains("exec sudo -n bash -c "), "{command}");
            assert!(command.contains("/run"), "{command}");
        }
    }
}

#[test]
fn the_localswim_target_follows_the_architecture() {
    let (goos, goarch, file_name) = fixtures::LOCALSWIM_ARM64;
    let arm = LINUX_ARM64.sync_plan().unwrap().localswim;
    assert_eq!(
        (arm.goos, arm.goarch, arm.file_name),
        (goos, goarch, file_name)
    );
    let amd = LINUX_AMD64.sync_plan().unwrap().localswim;
    assert_eq!(
        (amd.goos, amd.goarch, amd.file_name),
        ("linux", "amd64", "localswim-linux-amd64")
    );
}

#[test]
fn the_patch_check_and_its_messages_are_todays() {
    for platform in BOTH {
        assert_eq!(
            platform.patch_check_command().unwrap(),
            fixtures::PATCH_QUESTION
        );
        let messages = platform.patch_messages();
        assert_eq!(messages.phase, fixtures::PATCH_PHASE);
        assert_eq!(messages.log_command, fixtures::PATCH_LOG_COMMAND);
        assert_eq!(platform.ssm_document(), "AWS-RunShellScript");
    }
}

#[test]
fn the_horizon_command_is_todays_for_each_horizon() {
    for platform in BOTH {
        for (horizon, want) in fixtures::HORIZONS {
            assert_eq!(
                platform.horizon_command(*horizon).unwrap(),
                *want,
                "{} {horizon}",
                platform.platform()
            );
        }
    }
}

#[test]
fn the_grow_script_is_todays() {
    for platform in BOTH {
        assert_eq!(
            remote(platform, &platform.grow_script().unwrap()),
            fixtures::GROW_SCRIPT
        );
    }
}

#[test]
fn the_push_zone_is_the_iana_name() {
    for platform in BOTH {
        assert_eq!(
            platform
                .push_zone("W. Europe Standard Time", "Europe/Paris")
                .unwrap(),
            "Europe/Paris"
        );
        assert_eq!(platform.push_zone("UTC", "").unwrap(), "");
    }
}

#[test]
fn the_push_script_is_todays_for_each_zone() {
    for platform in BOTH {
        for (zone, want) in fixtures::PUSH_SCRIPTS {
            assert_eq!(
                remote(platform, &platform.push_script(zone).unwrap()),
                *want,
                "{} {zone:?}",
                platform.platform()
            );
        }
    }
}

#[test]
fn a_zone_that_fails_the_check_gives_the_empty_zones_push_script() {
    let empty = LINUX_ARM64.push_script("").unwrap();
    for bad in ["UTC; reboot", "-UTC", "a b", "$(x)", "a\"b", "a%b", "UTC\n"] {
        assert_eq!(LINUX_ARM64.push_script(bad).unwrap(), empty, "{bad:?}");
    }
    assert_ne!(LINUX_ARM64.push_script("UTC").unwrap(), empty);
}

/// Every remote command a Linux row gives keeps FA-15's rule, as today's do: no `%`, no double
/// quote, no control character, and no backslash at its end.
#[test]
fn every_linux_remote_command_keeps_fa15s_rule() {
    for platform in BOTH {
        let mut commands = vec![
            platform.grow_script().unwrap(),
            platform.push_script("").unwrap(),
            platform.push_script("Etc/GMT+5").unwrap(),
        ];
        commands.push(platform.patch_check_command().unwrap());
        let setup = platform.host_setup(STAMP).unwrap();
        commands.push(setup.run_command);
        commands.push(setup.localswim_command);
        commands.push(platform.horizon_command(1764201600).unwrap());
        for command in commands {
            assert!(!command.contains('%'), "{command}");
            assert!(!command.contains('"'), "{command}");
            assert!(!command.chars().any(char::is_control), "{command}");
            assert!(!command.ends_with('\\'), "{command}");
        }
    }
}

/// The two Linux platforms differ only in the image, a new stack's instance type and the localswim
/// target (D94; pin P41 of v0.12-T01): every other row is equal. `linux/arm64`'s image is the
/// `server-minimal` parameter (D183 M1, M2).
#[test]
fn the_two_linux_platforms_differ_only_in_image_type_and_localswim_target() {
    let (arm, amd) = (&LINUX_ARM64, &LINUX_AMD64);
    assert_ne!(arm.image_parameter(), amd.image_parameter());
    assert_ne!(arm.new_stack_instance_type(), amd.new_stack_instance_type());
    assert_eq!(
        arm.image_parameter(),
        Some(
            "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id"
        )
    );
    assert_eq!(arm.new_stack_instance_type(), None);
    assert_eq!(
        arm.new_stack_extra_parameters(),
        amd.new_stack_extra_parameters()
    );
    assert!(arm.new_stack_extra_parameters().is_empty());
    assert_eq!(arm.login_user(), amd.login_user());
    assert_eq!(arm.ssm_document(), amd.ssm_document());

    let mut arm_plan = arm.sync_plan().unwrap();
    let amd_plan = amd.sync_plan().unwrap();
    assert_ne!(arm_plan.localswim, amd_plan.localswim);
    // With the localswim target set aside, the two plans are equal.
    arm_plan.localswim = amd_plan.localswim;
    assert_eq!(arm_plan, amd_plan);
    assert_eq!(
        arm.host_setup(STAMP).unwrap(),
        amd.host_setup(STAMP).unwrap()
    );

    assert_eq!(
        arm.patch_check_command().unwrap(),
        amd.patch_check_command().unwrap()
    );
    assert_eq!(arm.patch_messages(), amd.patch_messages());
    for horizon in [0, 1, 1764201600, u64::MAX] {
        assert_eq!(
            arm.horizon_command(horizon).unwrap(),
            amd.horizon_command(horizon).unwrap()
        );
    }
    assert_eq!(arm.grow_script().unwrap(), amd.grow_script().unwrap());
    assert_eq!(
        arm.push_zone("UTC", "Etc/UTC").unwrap(),
        amd.push_zone("UTC", "Etc/UTC").unwrap()
    );
    for (zone, _) in fixtures::PUSH_SCRIPTS {
        assert_eq!(
            arm.push_script(zone).unwrap(),
            amd.push_script(zone).unwrap()
        );
    }
    assert_eq!(
        arm.remote_command("x").unwrap(),
        amd.remote_command("x").unwrap()
    );
}

/// Each Linux platform's image is Canonical's `server-minimal` parameter, one setting a platform,
/// and the full image's parameter is kept beside it, differing only in `server` against
/// `server-minimal`, so a return to it is one line (D183 M1, M2).
#[test]
fn each_linux_platform_takes_the_minimal_image_with_the_full_one_kept_beside_it() {
    assert_eq!(
        LINUX_ARM64.image_parameter(),
        Some(
            "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id"
        ),
        "linux/arm64's image is the server-minimal parameter (D183 M1)"
    );
    assert_eq!(
        LINUX_AMD64.image_parameter(),
        Some(
            "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id"
        ),
        "linux/amd64's image is the server-minimal parameter (D183 M1)"
    );
    assert_eq!(
        crate::LINUX_ARM64_FULL_IMAGE,
        "/aws/service/canonical/ubuntu/server/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id",
        "linux/arm64's full image parameter is kept beside it (D183 M2)"
    );
    assert_eq!(
        crate::LINUX_AMD64_FULL_IMAGE,
        "/aws/service/canonical/ubuntu/server/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id",
        "linux/amd64's full image parameter is kept beside it (D183 M2)"
    );
    for (minimal, full) in [
        (
            crate::LINUX_ARM64_MINIMAL_IMAGE,
            crate::LINUX_ARM64_FULL_IMAGE,
        ),
        (
            crate::LINUX_AMD64_MINIMAL_IMAGE,
            crate::LINUX_AMD64_FULL_IMAGE,
        ),
    ] {
        assert_ne!(minimal, full);
        assert_eq!(
            minimal.replacen("/ubuntu/server-minimal/", "/ubuntu/server/", 1),
            full,
            "The full and minimal parameters differ only in server against server-minimal (D183 M2)"
        );
    }
}
