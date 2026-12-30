//! The platform seam's columns as docs/operator.md, The platform seam, gives them: the rows whose
//! cell is a constant, for each of the three platforms (D91, D94, D95, D97; E0.12-T03-S03, #0256).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. A row that builds a script is the unit
//! tests' (Linux) and `agentspace-windows`' (Windows); this file holds each platform to the
//! table's values for its image parameter, its new stack's type and creation parameters, its login
//! user, its Session Manager document, its patch messages, its localswim target and its set-up's
//! delivery, and shows the two Linux columns equal where the table says they share a row.

use agentspace_operator_api::{Delivery, DiskStep};
use agentspace_platforms::for_platform;

/// Each Linux platform's image: Canonical's `server-minimal` parameter (D183 M1, M2).
const LINUX_ARM64_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id";
const LINUX_AMD64_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id";
const WINDOWS_IMAGE: &str = "/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base";

fn seam(platform: &str) -> &'static dyn agentspace_operator_api::HostPlatform {
    for_platform(platform).unwrap_or_else(|| panic!("{platform} has a seam"))
}

/// Every platform's row names its public parameter, `linux/arm64`'s included (D111), each Linux
/// platform's the `server-minimal` one (D183 M1, M2).
#[test]
fn the_image_parameter_row_is_each_platforms_public_parameter() {
    assert_eq!(
        seam("linux/arm64").image_parameter(),
        Some(LINUX_ARM64_IMAGE)
    );
    assert_eq!(
        seam("linux/amd64").image_parameter(),
        Some(LINUX_AMD64_IMAGE)
    );
    assert_eq!(seam("windows/amd64").image_parameter(), Some(WINDOWS_IMAGE));
}

#[test]
fn the_new_stacks_instance_type_row_is_none_for_arm64_and_each_other_platforms_own_type() {
    assert_eq!(seam("linux/arm64").new_stack_instance_type(), None);
    assert_eq!(
        seam("linux/amd64").new_stack_instance_type(),
        Some("m8a.xlarge")
    );
    assert_eq!(
        seam("windows/amd64").new_stack_instance_type(),
        Some("m8a.4xlarge"),
        "The type of `xl` (D206 G4b)"
    );
}

/// (plants wd1-win-root-64, wd2-win-root-default)
#[test]
fn the_other_creation_parameters_row_is_empty_but_for_windows_two_in_their_order() {
    assert!(seam("linux/arm64").new_stack_extra_parameters().is_empty());
    assert!(seam("linux/amd64").new_stack_extra_parameters().is_empty());
    assert_eq!(
        seam("windows/amd64").new_stack_extra_parameters(),
        &["RootVolumeGiB=100", "HostOs=windows"],
        "RootVolumeGiB=100, then HostOs=windows, each one argument (N3)"
    );
}

#[test]
fn the_login_user_and_the_session_manager_document_rows() {
    for (platform, user, document) in [
        ("linux/arm64", "ubuntu", "AWS-RunShellScript"),
        ("linux/amd64", "ubuntu", "AWS-RunShellScript"),
        ("windows/amd64", "agent", "AWS-RunPowerShellScript"),
    ] {
        assert_eq!(seam(platform).login_user(), user, "{platform}");
        assert_eq!(seam(platform).ssm_document(), document, "{platform}");
    }
}

#[test]
fn the_patch_messages_row() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let m = seam(platform).patch_messages();
        assert_eq!(
            m.phase, "Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...",
            "{platform}"
        );
        assert_eq!(
            m.log_command, "journalctl -u agentspace-patch",
            "{platform}"
        );
    }
    let m = seam("windows/amd64").patch_messages();
    assert_eq!(
        m.phase,
        "Patching Windows (Windows Update, restart if an update needs one)..."
    );
    assert_eq!(m.log_command, "cat C:/ProgramData/agentspace/patch.log");
}

#[test]
fn each_linux_platform_builds_the_localswim_cli_for_its_own_goos_and_goarch() {
    for (platform, arch, file) in [
        ("linux/arm64", "arm64", "localswim-linux-arm64"),
        ("linux/amd64", "amd64", "localswim-linux-amd64"),
    ] {
        let plan = seam(platform).sync_plan().expect("A Linux sync plan");
        assert_eq!(plan.localswim.goos, "linux", "{platform}");
        assert_eq!(plan.localswim.goarch, arch, "{platform}");
        assert_eq!(plan.localswim.file_name, file, "{platform}");
    }
}

#[test]
fn the_linux_sync_plans_agree_but_for_the_localswim_target() {
    let a = seam("linux/arm64").sync_plan().unwrap();
    let b = seam("linux/amd64").sync_plan().unwrap();
    assert_ne!(a.localswim, b.localswim);
    assert_eq!(a.files, b.files);
}

/// Every platform has the set-up row (#0652): Linux takes each connection's bytes on stdin, and Windows as a
/// copy, whose two names are of the login user's home and hold the connection's stamp.
#[test]
fn every_platform_has_a_set_up_and_its_own_delivery() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let setup = seam(platform).host_setup("abcdefghij").unwrap();
        assert_eq!(setup.delivery, Delivery::Stdin, "{platform}");
    }
    let setup = seam("windows/amd64").host_setup("abcdefghij").unwrap();
    assert_eq!(
        setup.delivery,
        Delivery::File {
            archive: ".agentspace-setup-abcdefghij.tgz".to_string(),
            localswim: ".agentspace-localswim-abcdefghij.gz".to_string(),
        }
    );
}

/// Each kind of run has steps, each named once, and `sync`'s and `bootstrap`'s are among the set-up's.
#[test]
fn every_platforms_sync_and_bootstrap_do_steps_of_its_set_up() {
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        let setup = seam(platform).host_setup("abcdefghij").unwrap();
        for steps in [setup.steps, setup.sync_steps, setup.bootstrap_steps] {
            assert!(!steps.is_empty(), "{platform}");
            for (n, step) in steps.iter().enumerate() {
                assert!(!steps[..n].contains(step), "{platform}: {step} twice");
                assert!(setup.steps.contains(step), "{platform}: {step}");
            }
        }
    }
}

#[test]
fn the_linux_remote_command_form_gives_the_script_back_unchanged() {
    for platform in ["linux/arm64", "linux/amd64"] {
        for script in [
            "true",
            "echo 'a b' && ls -la ~",
            "x\ty",
            "mkdir -p -- ~/.claude",
        ] {
            assert_eq!(
                seam(platform).remote_command(script).unwrap(),
                script,
                "{platform}"
            );
        }
    }
}

const VOLUME: &str = "vol-0a40b1c2d3e4f5a60";

/// Every disk step of `name`, and the arguments the host's program gets for each.
fn disk_steps(name: &str) -> Vec<(DiskStep<'_>, String)> {
    let place = if name.len() == 1 {
        format!("--letter {name}")
    } else {
        format!("--name {name}")
    };
    let release = |discard_work| DiskStep::Release {
        volume: VOLUME,
        name,
        discard_work,
    };
    vec![
        (
            DiskStep::SetUp {
                volume: VOLUME,
                name,
                gib: 200,
            },
            format!("set-up --volume {VOLUME} {place} --gib 200"),
        ),
        (release(false), format!("release --volume {VOLUME} {place}")),
        (
            release(true),
            format!("release --volume {VOLUME} {place} --discard-work"),
        ),
    ]
}

/// D209 X7: each Linux platform's disk step runs the host's own program as root, in one text, which for
/// a letter is what it was before a disk had a name (D219).
#[test]
fn the_linux_disk_row_runs_the_hosts_program_as_root() {
    let check = |name| (DiskStep::Check { name }, format!("check --name {name}"));
    for platform in ["linux/arm64", "linux/amd64"] {
        for (step, arguments) in disk_steps("D").into_iter().chain(disk_steps("G")) {
            assert_eq!(
                seam(platform).disk_script(step).unwrap(),
                format!(
                    "if test -x /usr/local/sbin/agentspace-disk; then exec sudo -n /usr/local/sbin/agentspace-disk {arguments}; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
                )
            );
        }
        // A name whose words say nothing is a disk's all the same: that rule is the command's.
        for name in ["agentspace-git-repo", "9876-scratch-storage", "data-2"] {
            for (step, arguments) in disk_steps(name).into_iter().chain([check(name)]) {
                assert_eq!(
                    seam(platform).disk_script(step).unwrap(),
                    format!(
                        "if test -x /usr/local/sbin/agentspace-disk; then sudo -n /usr/local/sbin/agentspace-disk {arguments}; c=$?; if test $c -eq 2; then echo 'agentspace-disk on this host is older than disks with names; run agentspace-operator sync first' >&2; fi; exit $c; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
                    )
                );
            }
        }
        // The remote command is the text itself, and nothing in it needs quoting on its way.
        for (step, _) in disk_steps("D").into_iter().chain(disk_steps("db-1")) {
            let script = seam(platform).disk_script(step).unwrap();
            assert_eq!(seam(platform).remote_command(&script).unwrap(), script);
            assert!(!script.contains(['%', '"', '\\', '\n']));
        }
    }
}

fn rename(volume: &'static str, to: &'static str) -> DiskStep<'static> {
    DiskStep::Rename { volume, to }
}

/// D219 N5: a rename names the volume and the new name alone.
#[test]
fn a_linux_disks_rename_runs_the_hosts_program_as_root() {
    for platform in ["linux/arm64", "linux/amd64"] {
        for name in ["agentspace-git-repo", "9876-scratch-storage", "data-2"] {
            let script = seam(platform).disk_script(rename(VOLUME, name)).unwrap();
            assert_eq!(
                script,
                format!(
                    "if test -x /usr/local/sbin/agentspace-disk; then sudo -n /usr/local/sbin/agentspace-disk rename --volume {VOLUME} --to {name}; c=$?; if test $c -eq 2; then echo 'agentspace-disk on this host cannot rename a disk yet; run agentspace-operator sync first' >&2; fi; exit $c; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
                )
            );
            assert_eq!(seam(platform).remote_command(&script).unwrap(), script);
        }
        for step in [
            rename("vol-0a; x", "agentspace-git-repo"),
            rename("i-0a", "agentspace-git-repo"),
            rename("", "agentspace-git-repo"),
            rename(VOLUME, "D"),
            rename(VOLUME, "d"),
            rename(VOLUME, ""),
            rename(VOLUME, "Git-Repo"),
            rename(VOLUME, "a-b; x"),
            rename(VOLUME, "../a-b"),
        ] {
            let failure = seam(platform).disk_script(step).unwrap_err();
            assert_eq!(failure.message, agentspace_platforms::BAD_DISK, "{step:?}");
        }
    }
    for name in ["agentspace-git-repo", "D"] {
        assert!(
            seam("windows/amd64")
                .disk_script(rename(VOLUME, name))
                .is_err()
        );
    }
}

#[test]
fn a_linux_disk_step_with_a_volume_a_letter_or_a_name_outside_its_form_is_refused() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let refused = |step| {
            let failure = seam(platform).disk_script(step).unwrap_err();
            assert_eq!(failure.message, agentspace_platforms::BAD_DISK);
        };
        for volume in ["", "vol-", "vol-0A", "vol-0a; x", "vol-0a\n", "i-0a"] {
            for name in ["D", "agentspace-git-repo"] {
                refused(DiskStep::Release {
                    volume,
                    name,
                    discard_work: true,
                });
                refused(DiskStep::SetUp {
                    volume,
                    name,
                    gib: 200,
                });
            }
        }
        for name in [
            "", "C", "H", "d", ";", "DE", "data", "Git-Repo", "a-b; x", "a-b\n", "../a-b", "a--b",
        ] {
            for (step, _) in disk_steps(name) {
                refused(step);
            }
            refused(DiskStep::Check { name });
        }
        // The place of a letter is not asked about.
        refused(DiskStep::Check { name: "D" });
    }
    for (step, _) in disk_steps("D") {
        assert!(seam("windows/amd64").disk_script(step).is_ok());
    }
    for (step, _) in disk_steps("agentspace-git-repo") {
        assert!(seam("windows/amd64").disk_script(step).is_err());
    }
}

/// The Linux disk step's text, run by `/bin/sh` over stand-ins for sudo and the host's program, whose
/// paths alone are changed in it.
#[cfg(unix)]
mod disk_step_run {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::process::Command;

    use super::*;

    const NOT_THERE: &str =
        "agentspace-disk is not on this host; run agentspace-operator sync first\n";
    const OLDER: &str = "agentspace-disk on this host is older than disks with names; run agentspace-operator sync first\n";

    fn program(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The step's exit code and stderr, and each start of a stand-in, when the host's program exits
    /// `exit`, or is not there.
    fn run(step: DiskStep<'_>, exit: Option<i32>) -> (Option<i32>, String, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        let (sudo, disk, log) = (at("sudo"), at("agentspace-disk"), at("log"));
        program(
            &sudo,
            &format!(
                "#!/bin/sh\necho \"sudo $1\" >> {}\nshift\nexec \"$@\"\n",
                log.display()
            ),
        );
        if let Some(exit) = exit {
            program(
                &disk,
                &format!(
                    "#!/bin/sh\necho \"disk $*\" >> {}\necho said >&2\nexit {exit}\n",
                    log.display()
                ),
            );
        }
        let script = seam("linux/arm64").disk_script(step).unwrap();
        let script = script
            .replace("/usr/local/sbin/agentspace-disk", &disk.to_string_lossy())
            .replace("sudo -n", &format!("{} -n", sudo.display()));
        let out = Command::new("/bin/sh")
            .args(["-c", &script])
            .env_clear()
            .output()
            .unwrap();
        assert!(out.stdout.is_empty());
        let started = std::fs::read_to_string(&log).unwrap_or_default();
        (
            out.status.code(),
            String::from_utf8(out.stderr).unwrap(),
            started.lines().map(str::to_string).collect(),
        )
    }

    #[test]
    fn a_step_runs_the_program_once_and_exits_with_its_code() {
        for name in ["agentspace-git-repo", "D"] {
            let mut steps = disk_steps(name);
            if name != "D" {
                let check = DiskStep::Check { name };
                steps.push((check, format!("check --name {name}")));
            }
            for (step, arguments) in steps {
                for exit in [0, 1, 2] {
                    let (code, said, started) = run(step, Some(exit));
                    assert_eq!(code, Some(exit), "{step:?}");
                    // Only a program older than names is said to be one.
                    let more = if exit == 2 && name != "D" { OLDER } else { "" };
                    assert_eq!(said, format!("said\n{more}"), "{step:?} {exit}");
                    let once = ["sudo -n".to_string(), format!("disk {arguments}")];
                    assert_eq!(started, once, "{step:?} {exit}");
                }
                let (code, said, started) = run(step, None);
                assert_eq!((code, said.as_str()), (Some(1), NOT_THERE));
                assert!(started.is_empty());
            }
        }
    }

    /// A host's program that has names and no rename exits 2 too, and what is said is not that it is
    /// older than names.
    #[test]
    fn a_rename_says_that_a_host_cannot_do_one_yet() {
        const NOT_YET: &str = "agentspace-disk on this host cannot rename a disk yet; run agentspace-operator sync first\n";
        let step = rename(VOLUME, "agentspace-git-repo");
        for (exit, more) in [(0, ""), (1, ""), (2, NOT_YET)] {
            let (code, said, started) = run(step, Some(exit));
            assert_eq!(code, Some(exit));
            assert_eq!(said, format!("said\n{more}"));
            assert_eq!(
                started,
                [
                    "sudo -n".to_string(),
                    format!("disk rename --volume {VOLUME} --to agentspace-git-repo")
                ]
            );
        }
        let (code, said, started) = run(step, None);
        assert_eq!((code, said.as_str()), (Some(1), NOT_THERE));
        assert!(started.is_empty());
    }
}

/// D258 P4. Each remote command sends the host's own error line on stdout and
/// preserves its exit. Only the host can distinguish an older command from a disk fault.
#[test]
fn scratch_uses_the_hosts_command_on_both_linux_platforms() {
    for platform in ["linux/arm64", "linux/amd64"] {
        let command = agentspace_platforms::scratch_command(seam(platform)).unwrap();
        assert!(command.starts_with("if test ! -x /usr/local/sbin/agentspace-disk;"));
        assert!(command.contains("exit 2; fi;"));
        assert!(command.ends_with("exec sudo -n /usr/local/sbin/agentspace-disk scratch 2>&1"));
    }
}

#[test]
fn scratch_runs_in_powershell_seven_by_full_path_and_preserves_the_exit() {
    let command = agentspace_platforms::scratch_command(seam("windows/amd64")).unwrap();
    assert!(command.starts_with("C:/Progra~1/PowerShell/7/pwsh.exe "));
    let expected = agentspace_windows::remote_command_in_pwsh(r"$ErrorActionPreference = 'Stop'
$f = 'C:\ProgramData\agentspace\agentspace-scratch.ps1'
if (-not [IO.File]::Exists($f)) { Write-Output 'The scratch script is missing.'; exit 2 }
& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File $f -SetUp 2>&1 | ForEach-Object { [Console]::Out.WriteLine($_.ToString()) }
exit $LASTEXITCODE").unwrap();
    assert_eq!(command, expected);
}
