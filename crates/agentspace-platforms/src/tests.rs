//! The Linux rows against today's steps (E0.12-T03-S03, part 1; the dev lead's pin P1): each row,
//! for both Linux platforms, equals the fixture copied from today's producer, and the two
//! platforms differ only in the image, a new stack's instance type and the localswim target.

use std::path::{Path, PathBuf};

use agentspace_operator_api::{HostPlatform, ScriptDelivery};

use crate::{LINUX_AMD64, LINUX_ARM64, embedded, fixtures};

const BOTH: [&crate::Linux; 2] = [&LINUX_ARM64, &LINUX_AMD64];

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
            "bash -s",
            fixtures::GROW_SCRIPT,
            fixtures::PUSH_SCRIPTS[1].1,
            "",
        ] {
            assert_eq!(remote(platform, script), script, "{}", platform.platform());
        }
    }
}

#[test]
fn the_bootstrap_is_box_bootstrap_sh_on_stdin_with_todays_remote_command() {
    let on_disk = std::fs::read(repo().join("box/bootstrap.sh")).unwrap();
    for platform in BOTH {
        let bootstrap = platform.bootstrap().unwrap();
        assert!(
            bootstrap.script == on_disk.as_slice(),
            "{}: the embedded bootstrap differs from box/bootstrap.sh",
            platform.platform()
        );
        assert!(bootstrap.script.starts_with(b"#!/bin/bash\n"));
        assert!(!bootstrap.script.contains(&b'\r'));
        assert_eq!(
            bootstrap.delivery,
            ScriptDelivery::Stdin {
                remote_command: fixtures::BOOTSTRAP_REMOTE_COMMAND.to_string()
            },
            "{}",
            platform.platform()
        );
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
fn the_list_holds_the_thirty_four_files_of_box_system_at_v1_15() {
    // D138's 17 files, the 3 that E1.05-T01-S02 adds (D153 F11, F12; D156 T9): agentspace-touch,
    // agentspace-alive.service and sshrc, the 1 that E1.10-T01-S02 adds (D181 H7):
    // agentspace-sshd-restore, the 2 that E1.10-T01-S05 adds (D181 G6): gh and git, the 2 that
    // E1.13-T01-S02 adds (D191 F1): agentspace-forwards and agentspace-forwards.service, the 2
    // that E1.14-T01-S04 adds (D197 S2, S3): agentspace-codex-settings and codex-config.toml, the 2
    // that E1.14-T01-S05 adds (D197 K4, K6): agentspace-ask and agentspace-answer, the 2 that E1.14-T02-S01
    // adds (D197 R2, R3): agentspace-codex-rules and codex-rules.md, the 2 that E1.15-T02-S09 adds
    // (D209 X11): agentspace-disk and agentspace-disks.service, and the 1 that E1.15-T02-S10 adds
    // (D209 X16): 60-agentspace-journal.conf.
    let names: Vec<String> = listed_files().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), 34);
    for name in [
        "install.sh",
        "idle.conf",
        "agentspace-idle-check",
        "localswim",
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

#[test]
fn the_sync_plans_steps_are_todays() {
    for platform in BOTH {
        let plan = platform.sync_plan().unwrap();
        assert_eq!(plan.staging, fixtures::STAGING);
        assert_eq!(plan.install_command, remote(platform, fixtures::INSTALL));
        assert_eq!(
            plan.clear_command.as_deref(),
            Some(remote(platform, fixtures::REMOVE_STAGING).as_str())
        );
        assert_eq!(
            plan.claude_folder_command,
            remote(platform, fixtures::MAKE_CLAUDE_FOLDER)
        );
        assert_eq!(plan.claude_md_path, fixtures::CLAUDE_MD_PATH);
        assert_eq!(
            plan.codex_rules_command.as_deref(),
            Some(remote(platform, fixtures::CODEX_RULES).as_str())
        );
        assert_eq!(plan.localswim_staging, fixtures::LOCALSWIM_STAGING);
        assert_eq!(
            plan.localswim_install_command,
            remote(platform, fixtures::INSTALL_LOCALSWIM)
        );
        assert_eq!(
            plan.install_warnings_path.as_deref(),
            Some(fixtures::INSTALL_WARNINGS)
        );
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
        let setup = platform.host_setup().unwrap().unwrap();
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

#[test]
fn windows_has_no_host_setup_yet() {
    let windows = crate::for_platform("windows/amd64").unwrap();
    assert_eq!(windows.host_setup().unwrap(), None);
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
        let plan = platform.sync_plan().unwrap();
        let ScriptDelivery::Stdin { remote_command } = platform.bootstrap().unwrap().delivery
        else {
            panic!("A Linux bootstrap goes on stdin");
        };
        let mut commands = vec![
            remote_command,
            plan.install_command,
            plan.clear_command.unwrap(),
            plan.claude_folder_command,
            plan.codex_rules_command.unwrap(),
            plan.localswim_install_command,
            platform.grow_script().unwrap(),
            platform.push_script("").unwrap(),
            platform.push_script("Etc/GMT+5").unwrap(),
        ];
        commands.push(platform.patch_check_command().unwrap());
        let setup = platform.host_setup().unwrap().unwrap();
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
    assert_eq!(arm.bootstrap().unwrap(), amd.bootstrap().unwrap());

    let mut arm_plan = arm.sync_plan().unwrap();
    let amd_plan = amd.sync_plan().unwrap();
    assert_ne!(arm_plan.localswim, amd_plan.localswim);
    // With the localswim target set aside, the two plans are equal.
    arm_plan.localswim = amd_plan.localswim;
    assert_eq!(arm_plan, amd_plan);
    assert_eq!(arm.host_setup().unwrap(), amd.host_setup().unwrap());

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

#[test]
fn the_embedded_bootstrap_is_the_one_the_row_gives() {
    assert!(LINUX_ARM64.bootstrap().unwrap().script == embedded::BOOTSTRAP);
}

/// D181 H8 (#0489): a Linux host stages in the login user's home, never under `/tmp`.
#[test]
fn the_linux_staging_is_in_the_login_users_home_never_under_tmp() {
    for platform in BOTH {
        let name = platform.platform();
        let plan = platform.sync_plan().unwrap();
        for staging in [plan.staging.as_str(), plan.localswim_staging.as_str()] {
            assert!(
                !staging.starts_with('/') && !staging.starts_with('~'),
                "{name}: {staging}"
            );
            assert!(!staging.contains("tmp"), "{name}: {staging}");
        }
        let clear = plan.clear_command.as_deref().unwrap();
        let clear_ends = format!("&& test ! -e ~/{}", plan.staging);
        assert!(clear.ends_with(&clear_ends), "{name}: {clear}");
        for (command, staging) in [
            (clear, plan.staging.as_str()),
            (plan.install_command.as_str(), plan.staging.as_str()),
            (
                plan.localswim_install_command.as_str(),
                plan.localswim_staging.as_str(),
            ),
        ] {
            let home_form = format!("~/{staging}");
            assert!(command.contains(&home_form), "{name}: {command}");
            // Every mention of the folder is its `~/` form.
            assert_eq!(
                command.matches(staging).count(),
                command.matches(&home_form).count(),
                "{name}: {command}"
            );
        }
        for field in [
            plan.staging.as_str(),
            plan.install_command.as_str(),
            clear,
            plan.claude_folder_command.as_str(),
            plan.claude_md_path.as_str(),
            plan.localswim_staging.as_str(),
            plan.localswim_install_command.as_str(),
            plan.install_warnings_path.as_deref().unwrap(),
        ] {
            assert!(!field.contains("/tmp/"), "{name}: {field}");
        }
    }
}

/// The real-shell test (D181 H8; #0489): the plan's clear and install commands, run by bash against
/// a throwaway home, with a stand-in `sudo` first on `PATH` so the real one never starts. Nothing
/// of the environment is printed.
#[cfg(unix)]
mod real_shell {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::{Command, Output};

    use agentspace_operator_api::HostPlatform;

    use super::BOTH;

    /// Why `command` MUST NOT run, or `None` when it may. The test's shell runs a Linux plan's
    /// command against a throwaway home, so a command that could reach a path outside it is
    /// refused before anything starts: a word, split on whitespace, with a `/` that does not
    /// begin `~/`; a word with `..`; and any `/sudo`, so every `sudo` is the bare word, which
    /// `command -v sudo` shows is the stand-in.
    fn refusal(command: &str) -> Option<String> {
        if command.contains("/sudo") {
            return Some("a path to sudo".to_string());
        }
        command.split_whitespace().find_map(|word| {
            if word.contains("..") {
                Some(format!("a word with ..: {word}"))
            } else if word.contains('/') && !word.starts_with("~/") {
                Some(format!("a path outside the home: {word}"))
            } else {
                None
            }
        })
    }

    /// Runs `command` as `bash --noprofile --norc -c` in `home`, with only `PATH` (the stand-in's
    /// folder, then the system's) and `HOME` set, unless `refusal` refuses it, which starts nothing.
    fn try_run(bin: &Path, home: &Path, command: &str) -> Result<Output, String> {
        if let Some(why) = refusal(command) {
            return Err(why);
        }
        Ok(Command::new("/bin/bash")
            .args(["--noprofile", "--norc", "-c", command])
            .current_dir(home)
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("HOME", home)
            .output()
            .unwrap())
    }

    /// `try_run` for a command the test expects to be allowed.
    fn run(bin: &Path, home: &Path, command: &str) -> Output {
        try_run(bin, home, command).unwrap_or_else(|why| panic!("The guard refused: {why}"))
    }

    /// Writes the stand-in `sudo` into `bin`: it appends a line to `log` each time it runs, drops
    /// a leading `-n` and runs the rest as the user.
    fn write_sudo(bin: &Path, log: &Path) -> std::path::PathBuf {
        let sudo = bin.join("sudo");
        std::fs::write(
            &sudo,
            format!(
                "#!/bin/sh\necho x >> '{}'\n[ \"$1\" = -n ] && shift\nexec \"$@\"\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&sudo, std::fs::Permissions::from_mode(0o755)).unwrap();
        sudo
    }

    /// Replaces the staged `install.sh` in `home` with one that records its run and exits `code`.
    fn stage(home: &Path, code: i32) {
        let folder = home.join(".agentspace-system");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("install.sh"),
            format!("echo ran >> \"$HOME/ran\"\nexit {code}\n"),
        )
        .unwrap();
    }

    #[test]
    fn the_staging_commands_run_in_the_login_users_home_and_remove_it_only_after_a_good_install() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let bin = temp.path().join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let sudo = write_sudo(&bin, &temp.path().join("sudo.log"));

        // The real sudo MUST NEVER run: `sudo` here is the stand-in.
        let found = run(&bin, &home, "command -v sudo");
        assert!(found.status.success());
        assert_eq!(
            String::from_utf8(found.stdout).unwrap().trim_end(),
            sudo.to_str().unwrap(),
            "sudo MUST be the stand-in"
        );

        for platform in BOTH {
            let name = platform.platform();
            let plan = platform.sync_plan().unwrap();
            let clear = plan.clear_command.as_deref().unwrap();
            let staged = home.join(&plan.staging);
            let ran = home.join("ran");
            let _ = std::fs::remove_file(&ran);

            // (i) `~` is the login user's HOME.
            let tilde = run(&bin, &home, "printf %s ~");
            assert_eq!(
                String::from_utf8(tilde.stdout).unwrap(),
                home.to_str().unwrap(),
                "{name}: ~ MUST be HOME"
            );

            // (ii) An install that exits 1 fails the command and leaves the staging folder.
            stage(&home, 1);
            let failed = run(&bin, &home, &plan.install_command);
            assert!(
                !failed.status.success(),
                "{name}: a failed install MUST fail"
            );
            assert!(ran.exists(), "{name}: install.sh MUST run from the home");
            assert!(
                staged.exists(),
                "{name}: a failed install MUST leave the folder"
            );

            // (iii) The clear removes it and exits 0.
            let cleared = run(&bin, &home, clear);
            assert!(cleared.status.success(), "{name}: the clear MUST exit 0");
            assert!(!staged.exists(), "{name}: the clear MUST remove the folder");

            // (iv) An install that exits 0 succeeds and removes the folder.
            let _ = std::fs::remove_file(&ran);
            stage(&home, 0);
            let good = run(&bin, &home, &plan.install_command);
            assert!(good.status.success(), "{name}: a good install MUST exit 0");
            assert!(ran.exists(), "{name}: install.sh MUST run from the home");
            assert!(
                !staged.exists(),
                "{name}: a good install MUST remove the folder"
            );
        }
    }

    /// The guard refuses a command that could reach outside the throwaway home, and nothing runs:
    /// the stand-in `sudo` writes no line to its log.
    #[test]
    fn the_guard_refuses_a_command_that_reaches_outside_the_home_and_runs_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let bin = temp.path().join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let log = temp.path().join("sudo.log");
        write_sudo(&bin, &log);

        // Each planted command names only a path that does not exist, or one inside the temp
        // folder, so a loosened guard MUST NOT reach a real sudo or a real file of the host.
        for planted in [
            "sudo -n rm -rf -- /tmp/nonexistent-agentspace-guard-x",
            "sudo -n rm -rf -- ~/../x",
            "/nonexistent-agentspace-guard/sudo -n true",
            "cat /nonexistent-agentspace-guard/hostname",
        ] {
            assert!(
                try_run(&bin, &home, planted).is_err(),
                "The guard MUST refuse {planted}"
            );
        }
        assert!(!log.exists(), "A refused command MUST start nothing");

        // The guard does not refuse the stand-in's own use, so the log is a real witness.
        let allowed = try_run(&bin, &home, "sudo -n true").unwrap();
        assert!(allowed.status.success());
        assert!(log.exists(), "The stand-in MUST log a run");
    }
}
