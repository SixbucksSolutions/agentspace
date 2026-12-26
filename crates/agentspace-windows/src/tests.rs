//! The crate's own tests of its rows: the pure rows, and, on Windows, each script run by the
//! laptop's Windows PowerShell 5.1 in a throwaway folder under the checkout's `target`, with every
//! path that names the host's folders replaced by one in that folder first. No test runs a script
//! with a zone, so none can change the laptop's time zone, and none names a real home.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use super::*;

const SAMPLE_ZONE: &str = "Pacific Standard Time (Mexico)";

const VOLUME: &str = "vol-0a40b1c2d3e4f5a60";
const LONGEST_VOLUME: &str = "vol-0a40b1c2d3e4f5a600a40b1c2d3e4f5a6";

fn longest_zone() -> String {
    format!("A{}b", "x".repeat(62))
}

/// #0551, H9: with the longest zone the push's line keeps at least 40 characters free, so a small
/// fix to the script still fits.
#[test]
fn the_push_with_the_longest_zone_keeps_40_characters_free() {
    let line = WINDOWS
        .remote_command(&WINDOWS.push_script(&longest_zone()).unwrap())
        .unwrap();
    let free = MAX_LINE - line.len();
    assert!(free >= 40, "{free} characters free");
}

#[test]
fn every_encoded_row_fits_the_form() {
    let plan = WINDOWS.sync_plan().unwrap();
    let bootstrap = WINDOWS.bootstrap().unwrap();
    let ScriptDelivery::CopyThenRun { remote_command, .. } = bootstrap.delivery else {
        panic!("the bootstrap is copied then run");
    };
    let set_up = DiskStep::SetUp {
        volume: LONGEST_VOLUME,
        letter: 'G',
        gib: 16384,
    };
    let lines = [
        WINDOWS
            .remote_command(&WINDOWS.disk_script(set_up).unwrap())
            .unwrap(),
        remote_command,
        plan.install_command,
        plan.clear_command.unwrap(),
        plan.localswim_install_command,
        plan.claude_folder_command,
        WINDOWS
            .remote_command(&WINDOWS.grow_script().unwrap())
            .unwrap(),
        WINDOWS
            .remote_command(&WINDOWS.push_script("").unwrap())
            .unwrap(),
        WINDOWS
            .remote_command(
                &WINDOWS
                    .desktop_certificate_script(Ipv4Addr::new(100, 127, 255, 255))
                    .unwrap(),
            )
            .unwrap(),
        WINDOWS
            .remote_command(&WINDOWS.push_script(&longest_zone()).unwrap())
            .unwrap(),
    ];
    for line in lines {
        assert!(line.starts_with(PREFIX));
        assert!(line.len() <= MAX_LINE, "{} characters", line.len());
        assert!(!line.contains('='));
    }
}

/// Windows PowerShell 5.1 does not read a stdin that is held open over ssh, which only a Windows host
/// shows (2026-12-25), so the one command that holds its stdin open names `pwsh`.
#[test]
fn the_desktops_proof_command_is_run_by_powershell_7_alone() {
    let line = WINDOWS.desktop_proof_command().unwrap();
    assert!(line.starts_with("pwsh -NoProfile -NonInteractive "));
    assert_eq!(
        line.strip_prefix(encoded::PWSH_PREFIX),
        encoded::remote_command(scripts::DESKTOP_PROOF)
            .unwrap()
            .strip_prefix(PREFIX)
    );
    assert!(line.len() <= MAX_LINE && !line.contains('='));
}

/// D206 V4; #0552, H2: the script stamps for a line of its stdin alone, and answers in one word.
#[test]
fn the_desktops_proof_script_stamps_for_a_line_and_on_no_timer() {
    let script = scripts::DESKTOP_PROOF;
    assert!(script.is_ascii() && !script.contains('\r'));
    let touch = format!("& '{PROGRAM_DATA}\\bin\\agentspace-touch.ps1'");
    assert_eq!(script.matches(&touch).count(), 1);
    assert_eq!(script.matches("agentspace-touch").count(), 1);
    let (read, stamp) = (script.find(".ReadByte()"), script.find(&touch));
    assert!(read.is_some() && read < stamp, "it reads before it stamps");
    for timer in [
        "Start-Sleep",
        "Timer",
        "Start-Job",
        "Start-Process",
        "BeginInvoke",
    ] {
        assert!(!script.contains(timer), "{timer}");
    }
    assert!(script.contains("'ok'") && script.contains("'failed'"));
}

/// Pin P9 of v0.12-T03: row 5's folder step is the script the run tests below run, encoded, and
/// row 7's target is the name row 8's script installs from.
#[test]
fn sync_plans_claude_folder_step_and_localswim_staging_are_rows_5_and_7() {
    let plan = WINDOWS.sync_plan().unwrap();
    assert_eq!(
        plan.claude_folder_command,
        encoded::remote_command(scripts::MAKE_CLAUDE_FOLDER).unwrap()
    );
    assert_eq!(plan.localswim_staging, ".agentspace-localswim.exe");
    assert!(
        scripts::INSTALL_LOCALSWIM
            .contains(&format!("Join-Path $HOME '{}'", plan.localswim_staging))
    );
}

/// D138 S1, "Ruled a third time for #0350", from v1.15 for Windows too (#0551): the plan names the
/// file install.ps1 adds its warnings to, so a resync copies it back.
#[test]
fn sync_plan_names_the_file_install_ps1_adds_its_warnings_to() {
    let path = WINDOWS.sync_plan().unwrap().install_warnings_path.unwrap();
    assert_eq!(path, "C:/ProgramData/agentspace/install-warnings");
    let install = include_str!("../../../box/windows/install.ps1");
    let (folder, name) = path.rsplit_once('/').unwrap();
    assert!(install.contains(&format!("$agentspaceDir = '{}'", folder.replace('/', "\\"))));
    assert!(install.contains(&format!(
        "$installWarnings = Join-Path $agentspaceDir '{name}'"
    )));
}

/// D97, D197 R3: agentspace gives Codex no rules on Windows, so `sync` runs nothing for them there.
/// (plant cr5-rules-on-windows)
#[test]
fn sync_plan_has_no_command_for_codexs_rules() {
    assert_eq!(WINDOWS.sync_plan().unwrap().codex_rules_command, None);
}

#[test]
fn the_push_carries_its_zone_inside_the_script_and_no_zone_as_empty() {
    assert!(scripts::push(SAMPLE_ZONE).contains(&format!("AddArgument('{SAMPLE_ZONE}')")));
    assert!(!WINDOWS.push_script("").unwrap().contains("Set-TimeZone"));
    let line = WINDOWS
        .remote_command(&WINDOWS.push_script(SAMPLE_ZONE).unwrap())
        .unwrap();
    assert!(!line.contains("Pacific"), "the zone is not on the line");
}

/// D206 E2: the host's own script holds every check, so the step is its path, its arguments and its
/// exit code, and a host with no such script says what brings it.
#[test]
fn the_disk_steps_run_the_hosts_script_under_powershell_7_and_exit_with_its_code() {
    let set_up = WINDOWS
        .disk_script(DiskStep::SetUp {
            volume: VOLUME,
            letter: 'D',
            gib: 200,
        })
        .unwrap();
    let release = WINDOWS
        .disk_script(DiskStep::Release {
            volume: VOLUME,
            letter: 'E',
            discard_work: false,
        })
        .unwrap();
    for (script, arguments) in [
        (
            &set_up,
            "-SetUp -Volume vol-0a40b1c2d3e4f5a60 -Letter D -GiB 200",
        ),
        (&release, "-Release -Volume vol-0a40b1c2d3e4f5a60"),
    ] {
        assert_eq!(
            script,
            &[
                "$ProgressPreference = 'SilentlyContinue'",
                r"$f = 'C:\ProgramData\agentspace\agentspace-disk.ps1'",
                "if (-not [IO.File]::Exists($f)) {",
                "[Console]::Error.WriteLine('agentspace-disk.ps1 is not on this host; run agentspace-operator sync first')",
                "exit 1",
                "}",
                &format!(
                    r"& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $f {arguments}"
                ),
                "$c = $LASTEXITCODE",
                "if ($null -eq $c) { $c = 1 }",
                "exit $c",
                "",
            ]
            .join("\n")
        );
    }
}

/// The volume and the letter go inside the script, so one outside its form is refused, not quoted.
#[test]
fn a_disk_step_with_a_volume_or_a_letter_outside_its_form_is_refused() {
    for volume in ["", "vol-", "i-0a", "vol-0A", "vol-0a; exit 0", "vol-0a\n"] {
        for step in [
            DiskStep::Release {
                volume,
                letter: 'D',
                discard_work: false,
            },
            DiskStep::SetUp {
                volume,
                letter: 'D',
                gib: 32,
            },
        ] {
            assert_eq!(WINDOWS.disk_script(step).unwrap_err().message, BAD_DISK);
        }
    }
    for letter in ['C', 'H', 'd'] {
        let step = DiskStep::SetUp {
            volume: VOLUME,
            letter,
            gib: 32,
        };
        assert_eq!(WINDOWS.disk_script(step).unwrap_err().message, BAD_DISK);
    }
}

#[test]
fn the_push_refuses_a_zone_outside_the_pattern() {
    for zone in ["It's", "America/Denver", "Zone'; Remove-Item x; '"] {
        assert_eq!(WINDOWS.push_script(zone).unwrap_err().message, NO_ZONE);
    }
}

#[test]
fn the_push_zone_is_the_windows_id_itself_never_the_iana_name() {
    assert_eq!(
        WINDOWS
            .push_zone("Mountain Standard Time", "America/Denver")
            .unwrap(),
        "Mountain Standard Time"
    );
    assert!(
        WINDOWS
            .push_zone("America/Denver", "America/Denver")
            .is_err()
    );
    assert!(WINDOWS.push_zone("", "America/Denver").is_err());
}

#[test]
fn the_horizon_command_holds_its_digits_as_one_word_and_no_cr() {
    let command = WINDOWS.horizon_command(1_795_000_000).unwrap();
    assert!(
        command.split(' ').any(|word| word == "1795000000"),
        "{command}"
    );
    assert!(command.contains("[IO.File]::WriteAllText"));
    assert!(!command.contains("Set-Content") && !command.contains("Out-File"));
    assert!(
        !command.contains('\r') && !command.contains('\n'),
        "one line"
    );
    assert!(!command.contains("`r"), "never a CR");
    assert!(!command.contains("-EncodedCommand"));
    // The largest horizon is still its digits.
    let largest = WINDOWS.horizon_command(u64::MAX).unwrap();
    assert!(largest.split(' ').any(|word| word == u64::MAX.to_string()));
}

#[test]
fn the_patch_check_is_operator_mds_command_byte_for_byte() {
    assert_eq!(
        WINDOWS.patch_check_command().unwrap(),
        r"& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:\ProgramData\agentspace\agentspace-patch-check.ps1"
    );
}

#[test]
fn sync_carries_the_listed_box_windows_files_byte_for_byte() {
    // D138, B1: the embedded set is `box_windows.files`'s, and a file under box/windows the list
    // does not name, a cache above all, is not in it.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../box/windows");
    let mut names = crate::embed_list::parse_list(include_str!("../box_windows.files"))
        .unwrap()
        .embedded;
    names.sort();
    let on_disk: Vec<(String, Vec<u8>)> = names
        .into_iter()
        .map(|name| {
            let bytes = std::fs::read(root.join(&name)).unwrap();
            (name, bytes)
        })
        .collect();
    let carried: Vec<(String, Vec<u8>)> = BOX_WINDOWS
        .iter()
        .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
        .collect();
    assert_eq!(carried, on_disk);
    assert_eq!(carried.len(), 21);
    assert!(carried.iter().any(|(name, _)| name == "install.ps1"));
    assert!(carried.iter().all(|(name, _)| !name.starts_with("tests/")));
    assert!(carried.iter().all(
        |(name, _)| !name.split('/').any(|part| part == "__pycache__") && !name.ends_with(".pyc")
    ));
    assert_eq!(
        WINDOWS.bootstrap().unwrap().script,
        std::fs::read(root.join("bootstrap.ps1")).unwrap()
    );
}

#[test]
fn the_tests_folder_is_left_out_by_the_lists_own_lines_and_a_planted_cache_in_it_is_a_stray() {
    // D138, B1: box_windows.files names the tracked files of box/windows/tests as excluded, and
    // that is the only reason the build does not warn about them. Mirror the list in a throwaway
    // folder, plant tests/x.pyc and a cache at the top, and run the build's own rule on it.
    let listing = crate::embed_list::parse_list(include_str!("../box_windows.files")).unwrap();
    assert!(!listing.excluded.is_empty());
    assert!(
        listing
            .excluded
            .iter()
            .all(|name| name.starts_with("tests/"))
    );
    let folder = std::env::temp_dir().join(format!("as-windows-list-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    for name in listing.embedded.iter().chain(listing.excluded.iter()) {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }
    let clean = crate::embed_list::plan(&folder, &listing).unwrap();
    assert!(clean.strays.is_empty(), "{:?}", clean.strays);
    assert_eq!(clean.embedded.len(), listing.embedded.len());
    std::fs::write(folder.join("tests/x.pyc"), b"x").unwrap();
    std::fs::create_dir_all(folder.join("__pycache__")).unwrap();
    std::fs::write(folder.join("__pycache__/y.pyc"), b"x").unwrap();
    let planted = crate::embed_list::plan(&folder, &listing).unwrap();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(planted.strays, ["__pycache__/y.pyc", "tests/x.pyc"]);
    assert!(
        planted
            .embedded
            .iter()
            .all(|name| !name.starts_with("tests/"))
    );
}

const GPUS: [&str; 2] = ["l4", "l40s"];

/// Every command of `gpu`'s setup, each with whether it is an install.
fn gpu_commands(gpu: &str) -> Vec<(String, bool)> {
    let setup = WINDOWS.gpu_setup(gpu).unwrap();
    let mut commands: Vec<(String, bool)> = Vec::new();
    for part in setup.parts {
        commands.push((part.check_command, false));
        commands.push((part.install_command, true));
    }
    commands.push((setup.mark_command, false));
    commands.push((setup.restart_command, false));
    commands.push((setup.boot_command, false));
    commands
}

#[test]
fn the_gpu_setup_is_of_the_two_gpus_and_of_no_other_word() {
    for gpu in GPUS {
        assert!(WINDOWS.gpu_setup(gpu).is_some());
    }
    for word in [
        "",
        "L4",
        "l4 ",
        "l40",
        "a10g",
        "t4",
        "l4; exit",
        "g6.xlarge",
    ] {
        assert!(WINDOWS.gpu_setup(word).is_none(), "{word}");
    }
}

/// D206 N2: the three parts in order, each its own script, checked and installed; the GPU's model goes
/// to the driver's alone.
#[test]
fn the_gpu_setups_parts_are_the_three_scripts_in_order() {
    for gpu in GPUS {
        let setup = WINDOWS.gpu_setup(gpu).unwrap();
        let names: Vec<&str> = setup.parts.iter().map(|p| p.name).collect();
        assert_eq!(names, ["driver", "desktop", "viewer"]);
        let model = format!(" -Gpu {gpu}");
        for (part, (script, model)) in setup.parts.iter().zip([
            ("agentspace-gpu.ps1", model.as_str()),
            ("agentspace-desktop-setup.ps1", ""),
            ("agentspace-dcv.ps1", ""),
        ]) {
            for (command, switch) in [
                (&part.check_command, "-Check"),
                (&part.install_command, "-Install"),
            ] {
                let run = format!(
                    "'/d /s /c \"\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoProfile -NonInteractive -File \"C:\\ProgramData\\agentspace\\{script}\" {switch}{model} > \"' + $outPath + '\" 2> \"' + $errPath + '\"\"'"
                );
                assert_eq!(command.matches(&run).count(), 1, "{script} {switch}");
                assert_eq!(command.contains("-Gpu"), !model.is_empty(), "{script}");
            }
        }
    }
}

/// The SSM Agent on Windows takes an exit code of 3010 as an order to restart the host and run the
/// command again, so no command MAY pass a script's code on; and Run Command reads two braces in a row
/// as a parameter.
#[test]
fn every_gpu_command_ends_by_exiting_zero_and_holds_no_double_brace() {
    for gpu in GPUS {
        for (command, _) in gpu_commands(gpu) {
            assert!(command.ends_with("\nexit 0\n"), "{command}");
            assert_eq!(command.matches("exit ").count(), 1, "{command}");
            assert!(!command.contains("{{") && !command.contains("}}"));
            assert!(!command.contains("3010"));
            assert!(!command.contains('\r') && command.is_ascii());
            for left in ["<FIRST>", "<SCRIPT>", "<ARGUMENTS>"] {
                assert!(!command.contains(left), "{left}");
            }
        }
    }
}

/// The host's proof of life is stamped by an install, first, and by nothing else.
#[test]
fn an_install_alone_stamps_the_proof_of_life() {
    for gpu in GPUS {
        for (command, installs) in gpu_commands(gpu) {
            let stamp = command.find("SetLastWriteTimeUtc");
            assert_eq!(stamp.is_some(), installs, "{command}");
            assert_eq!(command.contains(r"agentspace\alive"), installs);
            if let Some(stamp) = stamp {
                assert!(stamp < command.find("Start-Process").unwrap());
            }
        }
    }
}

/// Two installs MUST NOT run at once: an install alone takes the machine's mutex, before its script, and
/// what it waits for leaves the script half its execution time.
#[test]
fn an_install_alone_waits_for_any_other_install() {
    for gpu in GPUS {
        for (command, installs) in gpu_commands(gpu) {
            let lock = command.find(r"'Global\agentspace-gpu-install'");
            assert_eq!(lock.is_some(), installs, "{command}");
            assert_eq!(command.contains("Win32_Process"), installs);
            if let Some(lock) = lock {
                assert!(lock < command.find("Start-Process").unwrap());
                assert!(command.contains("WaitOne(900000)"));
                assert!(command.contains("AddMinutes(15)"));
                assert!(command.contains("AbandonedMutexException"));
                // A list that fails leaves `$others` as it was, which is not empty.
                assert!(command.contains("$others = @('not known')\ntry { $others = "));
            }
        }
    }
}

/// D206 N3: one volatile key is the boot mark. The three commands name it alike, the mark alone makes
/// it, and the restart alone restarts, in 5 seconds and by the program's full path.
#[test]
fn the_restarts_three_commands_read_one_volatile_key() {
    let setup = WINDOWS.gpu_setup("l4").unwrap();
    let (mark, restart, boot) = (
        &setup.mark_command,
        &setup.restart_command,
        &setup.boot_command,
    );
    for command in [mark, restart, boot] {
        assert!(command.contains(r"'SOFTWARE\agentspace-restart'"));
        assert!(command.contains("[Microsoft.Win32.RegistryHive]::LocalMachine"));
        assert!(command.contains("[Microsoft.Win32.RegistryView]::Registry64"));
    }
    assert!(mark.contains("[Microsoft.Win32.RegistryOptions]::Volatile"));
    // Made, then read back, and only then `marked`.
    let at = |text: &str| mark.find(text).unwrap();
    assert!(at("CreateSubKey") < at("OpenSubKey") && at("OpenSubKey") < at("'marked'"));
    assert!(!restart.contains("CreateSubKey") && !boot.contains("CreateSubKey"));
    assert!(restart.contains(r"($env:SystemRoot + '\System32\shutdown.exe') /r /t 5"));
    assert!(!mark.contains("shutdown") && !boot.contains("shutdown"));
    assert!(boot.contains("'same-boot'") && boot.contains("'restarted'"));
}

#[cfg(windows)]
mod run {
    //! Each script run by Windows PowerShell 5.1, as a host would run it, in a throwaway folder.

    use super::super::*;
    use super::SAMPLE_ZONE;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// A new, empty folder under the checkout's `target`, never the system's temporary folder.
    fn scratch(name: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/s06impl-unit")
            .join(format!("{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        std::fs::canonicalize(&dir).unwrap()
    }

    /// A path as the scripts' PowerShell reads it: no `\\?\` prefix.
    fn plain(path: &Path) -> String {
        let text = path.display().to_string();
        text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
    }

    fn powershell() -> PathBuf {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }

    /// Windows PowerShell with the throwaway home in place of every home variable, and `TMP` and
    /// `TEMP` kept as they are.
    fn command(dir: &Path) -> Command {
        let home = dir.join("home");
        let mut command = Command::new(powershell());
        command
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("LOCALAPPDATA", &home)
            .env("APPDATA", &home)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    /// Runs one encoded remote command line, its program and arguments split at its spaces as the
    /// login shell splits them, with `stdin` on its stdin.
    fn run_line(dir: &Path, line: &str, stdin: &[u8]) -> Output {
        let mut words = line.split(' ');
        assert_eq!(words.next(), Some("powershell"));
        let mut child = command(dir)
            .args(words)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(stdin).unwrap();
        child.wait_with_output().unwrap()
    }

    /// Refuses, before anything runs, a script that still names the laptop's real `ProgramData`
    /// or can change its time zone, so a replacement that missed its text fails the test instead
    /// of reaching the laptop.
    fn isolated(script: &str) -> &str {
        let folded = script.to_lowercase();
        for risk in ["programdata", "set-timezone", "$home"] {
            assert!(
                !folded.contains(risk),
                "the script still names {risk}; not run"
            );
        }
        script
    }

    /// A script with `$HOME` replaced by the throwaway home, run through the encoded form.
    fn run_at_home(dir: &Path, script: &str, stdin: &[u8]) -> Output {
        let home = plain(&dir.join("home"));
        let script = script.replace("$HOME", &format!("'{home}'"));
        let line = WINDOWS.remote_command(isolated(&script)).unwrap();
        run_line(dir, &line, stdin)
    }

    fn code(output: &Output) -> Option<i32> {
        output.status.code()
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    #[test]
    fn every_script_parses_under_windows_powershell() {
        let dir = scratch("parse");
        let mut scripts = vec![
            scripts::bootstrap_run(),
            scripts::install(),
            scripts::CLEAR_STAGING.to_string(),
            scripts::MAKE_CLAUDE_FOLDER.to_string(),
            scripts::INSTALL_LOCALSWIM.to_string(),
            scripts::GROW.to_string(),
            scripts::push(""),
            scripts::push(SAMPLE_ZONE),
            scripts::horizon(1_795_000_000),
            scripts::PATCH_CHECK.to_string(),
            scripts::disk(DiskStep::Release {
                volume: super::VOLUME,
                letter: 'D',
                discard_work: false,
            }),
        ];
        scripts.extend(super::gpu_commands("l40s").into_iter().map(|(c, _)| c));
        for (n, script) in scripts.iter().enumerate() {
            std::fs::write(dir.join(format!("s{n}.txt")), script).unwrap();
        }
        let check = format!(
            "$bad = 0; foreach ($n in 0..{last}) {{ $e = $null; $t = $null; \
             [void][System.Management.Automation.Language.Parser]::ParseInput(\
             [IO.File]::ReadAllText('{dir}\\s' + $n + '.txt'), [ref]$t, [ref]$e); \
             if ($e.Count -gt 0) {{ [Console]::Out.Write([string]$n + ' ') ; $bad++ }} }}; exit $bad",
            last = scripts.len() - 1,
            dir = plain(&dir),
        );
        let output = command(&dir)
            .args(["-NoProfile", "-NonInteractive", "-Command", &check])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(
            code(&output),
            Some(0),
            "scripts that do not parse: {}",
            stdout(&output)
        );
    }

    /// Runs a part's command of the GPU setup under Windows PowerShell 5.1, as Run Command does, from a
    /// script file, with `script` in place of the part's script (none there for `None`). Its PowerShell
    /// 7 is Windows PowerShell's own program, or one that is not there, and its `alive` file is in the
    /// throwaway folder; it gives the command's stdout. The host's registry and its restart are never
    /// reached: only a part's command is run here.
    fn gpu_part(
        dir: &Path,
        install: bool,
        script: Option<&str>,
        interpreter: Option<&Path>,
    ) -> String {
        let part = &WINDOWS.gpu_setup("l4").unwrap().parts[0];
        let command = if install {
            &part.install_command
        } else {
            &part.check_command
        };
        let stand_in = dir.join("part.ps1");
        let _ = std::fs::remove_file(&stand_in);
        if let Some(script) = script {
            let params = "param([switch]$Check, [switch]$Install, [string]$Gpu)\r\n";
            std::fs::write(&stand_in, format!("{params}{script}\r\n")).unwrap();
        }
        let missing = dir.join("no-pwsh.exe");
        let text = command
            .replace(
                r"C:\ProgramData\agentspace\agentspace-gpu.ps1",
                &plain(&stand_in),
            )
            .replace(
                r"C:\Program Files\PowerShell\7\pwsh.exe",
                &plain(interpreter.unwrap_or(&missing)),
            )
            .replace(
                r"C:\ProgramData\agentspace\alive",
                &plain(&dir.join("alive")),
            );
        let file = dir.join("command.ps1");
        std::fs::write(&file, isolated(&text)).unwrap();
        let output = self::command(dir)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(plain(&file))
            .env("PSExecutionPolicyPreference", "Bypass")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        // The agent would restart the host for a command that exits 3010.
        assert_eq!(code(&output), Some(0), "{}", stdout(&output));
        stdout(&output)
    }

    #[test]
    fn a_gpu_parts_command_exits_zero_and_prints_its_scripts_code_and_last_line() {
        let dir = scratch("gpu-part");
        let powershell = powershell();
        for (script, want) in [
            ("Write-Output 'It works.'; exit 0", "0 It works."),
            (
                "Write-Output ('Checked ' + $Gpu + ' ' + $Check); exit 10",
                "10 Checked l4 True",
            ),
            (
                "Write-Output 'It needs a restart.'; exit 3010",
                "3010 It needs a restart.",
            ),
            (
                "Write-Output 'One.'; [Console]::Error.WriteLine('Two.'); exit 1",
                "1 One.",
            ),
            ("[Console]::Error.WriteLine('Broken.'); exit 1", "1 Broken."),
            (
                "Write-Output 'Last.'; Write-Output ''; Write-Output '  '; exit 0",
                "0 Last.",
            ),
            (
                "Write-Output ('A' + [char]9 + 'B' + [char]7 + 'C'); exit 0",
                "0 A B C",
            ),
            ("Write-Output 'No exit.'", "0 No exit."),
        ] {
            let printed = gpu_part(&dir, false, Some(script), Some(&powershell));
            assert_eq!(printed, format!("agentspace-result {want}\r\n"), "{script}");
            assert!(!dir.join("alive").exists(), "A check stamps nothing");
        }
        let long = gpu_part(
            &dir,
            false,
            Some("[Console]::Out.WriteLine('x' * 1000); exit 0"),
            Some(&powershell),
        );
        assert_eq!(long, format!("agentspace-result 0 {}\r\n", "x".repeat(300)));
        let thrown = gpu_part(&dir, false, Some("throw 'It broke'"), Some(&powershell));
        assert!(thrown.starts_with("agentspace-result 1 "), "{thrown}");
        assert_eq!(thrown.lines().count(), 1, "{thrown}");
    }

    #[test]
    fn a_gpu_parts_command_whose_script_or_powershell_is_not_there_answers_none() {
        let dir = scratch("gpu-part-none");
        let powershell = powershell();
        for (script, interpreter) in [(None, Some(powershell.as_path())), (Some("exit 0"), None)] {
            let printed = gpu_part(&dir, false, script, interpreter);
            assert!(printed.starts_with("agentspace-result none "), "{printed}");
            assert_eq!(printed.lines().count(), 1, "{printed}");
        }
    }

    /// A program an install leaves running holds the output it inherited, which MUST NOT hold the command.
    #[test]
    fn a_program_a_gpu_parts_script_leaves_running_does_not_hold_its_command() {
        let dir = scratch("gpu-part-left");
        let powershell = powershell();
        let script = format!(
            "Start-Process -FilePath '{}' -ArgumentList '-NoProfile -Command Start-Sleep 60' -NoNewWindow\r\nWrite-Output 'Done.'; exit 3010",
            plain(&powershell)
        );
        let began = std::time::Instant::now();
        let printed = gpu_part(&dir, false, Some(&script), Some(&powershell));
        assert_eq!(printed, "agentspace-result 3010 Done.\r\n");
        assert!(began.elapsed().as_secs() < 45, "{:?}", began.elapsed());
    }

    /// Two installs asked at once run one after the other.
    #[test]
    fn two_gpu_installs_never_run_at_once() {
        let dir = scratch("gpu-part-two");
        let powershell = powershell();
        let marker = dir.join("running");
        let script = format!(
            "if (Test-Path -LiteralPath '{0}') {{ Write-Output 'Beside another.'; exit 1 }}\r\n\
             [IO.File]::WriteAllText('{0}', 'x'); Start-Sleep -Seconds 5\r\n\
             Remove-Item -LiteralPath '{0}'; Write-Output 'Alone.'; exit 0",
            plain(&marker)
        );
        let (one, two) = (dir.join("one"), dir.join("two"));
        for folder in [&one, &two] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::thread::scope(|scope| {
            let runs = [&one, &two].map(|folder| {
                scope.spawn(|| gpu_part(folder, true, Some(&script), Some(&powershell)))
            });
            for run in runs {
                assert_eq!(run.join().unwrap(), "agentspace-result 0 Alone.\r\n");
            }
        });
    }

    #[test]
    fn a_gpu_parts_install_stamps_alive_and_a_stamp_that_fails_changes_nothing() {
        let dir = scratch("gpu-part-stamp");
        let powershell = powershell();
        let alive = dir.join("alive");
        let install = || {
            gpu_part(
                &dir,
                true,
                Some("Write-Output 'Done.'; exit 0"),
                Some(&powershell),
            )
        };
        assert_eq!(install(), "agentspace-result 0 Done.\r\n");
        // Made when it is missing, and its time moved to now when it is old.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        std::fs::File::options()
            .write(true)
            .open(&alive)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(install(), "agentspace-result 0 Done.\r\n");
        let age = std::fs::metadata(&alive)
            .unwrap()
            .modified()
            .unwrap()
            .elapsed()
            .unwrap_or_default();
        assert!(age.as_secs() < 600);
        // A folder in its place cannot be written as a file.
        std::fs::remove_file(&alive).unwrap();
        std::fs::create_dir(&alive).unwrap();
        assert_eq!(install(), "agentspace-result 0 Done.\r\n");
    }

    #[test]
    fn the_horizon_command_writes_the_digits_and_one_lf_over_the_old_file() {
        let dir = scratch("horizon");
        let folder = dir.join("agentspace");
        let run = |horizon: u64| {
            let text = WINDOWS
                .horizon_command(horizon)
                .unwrap()
                .replace(PROGRAM_DATA, &plain(&folder));
            command(&dir)
                .args(["-NoProfile", "-NonInteractive", "-Command", isolated(&text)])
                .stdin(Stdio::null())
                .output()
                .unwrap()
        };
        let first = run(1_795_000_000);
        assert_eq!(code(&first), Some(0));
        assert_eq!(
            std::fs::read(folder.join("lease-horizon")).unwrap(),
            b"1795000000\n"
        );
        let second = run(7);
        assert_eq!(code(&second), Some(0));
        assert_eq!(std::fs::read(folder.join("lease-horizon")).unwrap(), b"7\n");
        let mut left: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["lease-horizon"], "no temporary file is left");
    }

    #[test]
    fn the_horizon_command_exits_non_zero_when_its_folder_cannot_be_made() {
        let dir = scratch("horizon-fails");
        let blocker = dir.join("a-file");
        std::fs::write(&blocker, b"x").unwrap();
        let text = WINDOWS
            .horizon_command(5)
            .unwrap()
            .replace(PROGRAM_DATA, &plain(&blocker.join("agentspace")));
        let output = command(&dir)
            .args(["-NoProfile", "-NonInteractive", "-Command", isolated(&text)])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(code(&output), Some(1));
    }

    /// #0546, found on a live host: the disk script's one line MUST be all that reaches stderr. A
    /// CLIXML header before it, which 5.1 writes for a progress record, makes a PowerShell 7 that runs
    /// the operator show an XML error in the line's place.
    #[test]
    fn the_disk_steps_failure_line_is_all_that_reaches_stderr() {
        let dir = scratch("disk-line");
        // The control: 5.1 does write that header here when progress is on.
        let line = WINDOWS
            .remote_command("Write-Progress -Activity x -Status y\nexit 0\n")
            .unwrap();
        let control = run_line(&dir, &line, b"");
        assert!(
            String::from_utf8_lossy(&control.stderr).contains("CLIXML"),
            "the control wrote no CLIXML, so this test shows nothing"
        );

        let folder = dir.join("agentspace");
        std::fs::create_dir_all(&folder).unwrap();
        let step = scripts::disk(DiskStep::SetUp {
            volume: super::VOLUME,
            letter: 'D',
            gib: 32,
        })
        .replace(PROGRAM_DATA, &plain(&folder));
        let missing = run_at_home(&dir, &step, b"");
        assert_eq!(code(&missing), Some(1));
        assert_eq!(
            String::from_utf8_lossy(&missing.stderr).trim_end(),
            "agentspace-disk.ps1 is not on this host; run agentspace-operator sync first"
        );

        std::fs::write(
            folder.join("agentspace-disk.ps1"),
            "[Console]::Error.WriteLine('Disk 2 was not set up.')\nexit 1\n",
        )
        .unwrap();
        let refused = run_at_home(&dir, &step, b"");
        assert_eq!(code(&refused), Some(1));
        assert_eq!(
            String::from_utf8_lossy(&refused.stderr).trim_end(),
            "Disk 2 was not set up."
        );
    }

    #[test]
    fn the_bootstrap_runs_the_copy_removes_it_and_exits_with_its_status() {
        let dir = scratch("bootstrap");
        let copy = dir.join("home").join(BOOTSTRAP_COPY);
        std::fs::write(&copy, "Write-Output 'ran'\nexit 5\n").unwrap();
        let output = run_at_home(&dir, &scripts::bootstrap_run(), b"");
        assert_eq!(code(&output), Some(5));
        assert!(stdout(&output).contains("ran"));
        assert!(!copy.exists(), "the copy is removed");
    }

    #[test]
    fn the_install_removes_the_staging_folder_only_after_it_exits_zero() {
        let dir = scratch("install");
        let staging = dir.join("home").join(STAGING);
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("install.ps1"), "exit 3\n").unwrap();
        let failed = run_at_home(&dir, &scripts::install(), b"");
        assert_eq!(code(&failed), Some(3));
        assert!(staging.exists(), "kept after a failed install");

        std::fs::write(
            staging.join("install.ps1"),
            "Write-Output 'Installed: x'\nexit 0\n",
        )
        .unwrap();
        let passed = run_at_home(&dir, &scripts::install(), b"");
        assert_eq!(code(&passed), Some(0));
        assert!(stdout(&passed).contains("Installed: x"));
        assert!(!staging.exists(), "removed after the install exited 0");
    }

    #[test]
    fn the_clear_step_removes_the_staging_folder_and_a_missing_one_is_no_error() {
        let dir = scratch("clear");
        let staging = dir.join("home").join(STAGING);
        std::fs::create_dir_all(staging.join("sub")).unwrap();
        std::fs::write(staging.join("sub").join("f"), b"x").unwrap();
        assert_eq!(
            code(&run_at_home(&dir, scripts::CLEAR_STAGING, b"")),
            Some(0)
        );
        assert!(!staging.exists());
        assert_eq!(
            code(&run_at_home(&dir, scripts::CLEAR_STAGING, b"")),
            Some(0)
        );
    }

    #[test]
    fn the_claude_folder_step_makes_the_folder_and_keeps_one_already_there() {
        let dir = scratch("claude");
        let folder = dir.join("home").join(".claude");
        assert_eq!(
            code(&run_at_home(&dir, scripts::MAKE_CLAUDE_FOLDER, b"")),
            Some(0)
        );
        assert!(folder.is_dir());
        std::fs::write(folder.join("keep"), b"x").unwrap();
        assert_eq!(
            code(&run_at_home(&dir, scripts::MAKE_CLAUDE_FOLDER, b"")),
            Some(0)
        );
        assert!(folder.join("keep").exists());
    }

    #[test]
    fn the_localswim_step_moves_the_old_copy_aside_installs_and_removes_the_staged_one() {
        let dir = scratch("localswim");
        let folder = dir.join("localswim");
        let script = scripts::INSTALL_LOCALSWIM
            .replace(r"C:\ProgramData\agentspace\localswim", &plain(&folder));
        let staged = dir
            .join("home")
            .join(WINDOWS.sync_plan().unwrap().localswim_staging);
        std::fs::write(&staged, b"new").unwrap();
        assert_eq!(code(&run_at_home(&dir, &script, b"")), Some(0));
        assert_eq!(std::fs::read(folder.join("localswim.exe")).unwrap(), b"new");
        assert!(!staged.exists());

        std::fs::write(&staged, b"newer").unwrap();
        assert_eq!(code(&run_at_home(&dir, &script, b"")), Some(0));
        assert_eq!(
            std::fs::read(folder.join("localswim.exe")).unwrap(),
            b"newer"
        );
        assert!(
            !folder.join("localswim.exe.old").exists(),
            "removed when it can be"
        );
        assert!(!staged.exists());

        // No staged copy: the install fails, and the installed copy is put back.
        assert_eq!(code(&run_at_home(&dir, &script, b"")), Some(1));
        assert_eq!(
            std::fs::read(folder.join("localswim.exe")).unwrap(),
            b"newer"
        );
    }

    const URL: &str = "LOCALSWIM_URL=http://127.0.0.1:9";
    const TOKEN: &str = "LOCALSWIM_TOKEN=planted-not-a-token";
    /// Two made-up GitHub tokens, each on the line that carries it.
    const GITHUB: &str = "GITHUB_TOKEN=github_pat_planted_one";
    const GITHUB_NEW: &str = "GITHUB_TOKEN=github_pat_planted_two";

    fn credential(dir: &Path) -> PathBuf {
        dir.join("home")
            .join(".config")
            .join("localswim")
            .join("bot.env")
    }

    /// gh's sign-in file, which the push puts the project's GitHub token in.
    fn sign_in(dir: &Path) -> PathBuf {
        dir.join("home")
            .join(".config")
            .join("agentspace")
            .join("gh")
            .join("hosts.yml")
    }

    /// The sign-in file's whole content for the token on `line`.
    fn sign_in_for(line: &str) -> Vec<u8> {
        let token = line.strip_prefix("GITHUB_TOKEN=").unwrap();
        format!("github.com:\n    oauth_token: {token}\n    git_protocol: https\n").into_bytes()
    }

    /// Writes `content` as the sign-in file, in a folder with its parent's rules.
    fn plant_sign_in(dir: &Path, content: &[u8]) {
        let path = sign_in(dir);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    /// One push of `content` with no zone.
    fn push(dir: &Path, content: &str) -> Output {
        run_at_home(dir, &WINDOWS.push_script("").unwrap(), content.as_bytes())
    }

    /// Whether the run was accepted with the hash of `sent` and showed no part of a token. A
    /// failure names the case alone.
    fn assert_accepted(case: &str, output: &Output, sent: &str) {
        assert_eq!(code(output), Some(0), "{case}: the exit code");
        let want = format!("{}  -", sha256_hex(sent.as_bytes()));
        assert!(
            stdout(output).lines().eq([want.as_str()]),
            "{case}: stdout is not the hash line alone"
        );
        for stream in [&output.stdout, &output.stderr] {
            assert!(
                !String::from_utf8_lossy(stream).contains("planted"),
                "{case}: a token was shown"
            );
        }
    }

    /// A path's access rules as `<inheritance off> <rules> <rules of an account it names>
    /// <full control rules> <inherited rules>`, the accounts being the running user, Administrators
    /// and, with `system`, SYSTEM.
    fn access(dir: &Path, path: &Path, system: bool) -> String {
        let check = format!(
            "$n = '{}'; $a = if ([IO.Directory]::Exists($n)) {{ [IO.Directory]::GetAccessControl($n) }} else {{ [IO.File]::GetAccessControl($n) }}; \
             $r = @($a.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])); \
             $who = @([Security.Principal.WindowsIdentity]::GetCurrent().User.Value, 'S-1-5-32-544'{}); \
             $ok = @($r | ForEach-Object {{ $_.IdentityReference.Value }} | Where-Object {{ $who -contains $_ }} | Select-Object -Unique).Count; \
             $full = @($r | Where-Object {{ [string]$_.FileSystemRights -eq 'FullControl' -and [string]$_.AccessControlType -eq 'Allow' }}).Count; \
             $kept = @($r | Where-Object {{ $_.IsInherited }}).Count; \
             [Console]::Out.Write([string]$a.AreAccessRulesProtected + ' ' + $r.Count + ' ' + $ok + ' ' + $full + ' ' + $kept)",
            plain(path),
            if system { ", 'S-1-5-18'" } else { "" }
        );
        let output = command(dir)
            .args(["-NoProfile", "-NonInteractive", "-Command", &check])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        stdout(&output)
    }

    /// The two rules of `bot.env` and its folder, and the three of `hosts.yml` and its folder.
    const TWO_RULES: &str = "True 2 2 2 0";
    const THREE_RULES: &str = "True 3 3 3 0";

    fn files_beside(path: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_push_writes_the_credential_normalized_and_prints_its_hash() {
        let dir = scratch("push");
        let content = format!("\u{feff}{URL}\r\n{TOKEN}\r\n");
        let output = run_at_home(&dir, &WINDOWS.push_script("").unwrap(), content.as_bytes());
        assert_eq!(code(&output), Some(0));
        let want = format!("{URL}\n{TOKEN}\n");
        let written = std::fs::read(credential(&dir)).unwrap();
        assert_eq!(written, want.as_bytes());
        let printed = stdout(&output);
        assert!(
            printed
                .lines()
                .any(|line| line == format!("{}  -", sha256_hex(&written))),
            "the hash line: {printed}"
        );
        assert!(!printed.contains("zone"), "no zone line without a zone");
        assert!(!printed.contains("planted-not-a-token"));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("planted-not-a-token"));
        assert_eq!(files_beside(&credential(&dir)), ["bot.env"]);

        // The folder the push made, and the file, hold exactly the two rules, inheritance off.
        for path in [
            credential(&dir),
            credential(&dir).parent().unwrap().to_path_buf(),
        ] {
            assert_eq!(access(&dir, &path, false), TWO_RULES);
        }
    }

    /// #0551, H2: anything but the two lines, or the two and `GITHUB_TOKEN=` with a token's own
    /// characters, each line ended, is refused whole: both files stay, and nothing is printed.
    #[test]
    fn the_push_refuses_any_other_content_and_keeps_both_files() {
        let dir = scratch("push-refused");
        let first = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("the first push", &push(&dir, &first), &first);
        let before = std::fs::read(credential(&dir)).unwrap();
        for (case, content) in [
            ("one line", format!("{URL}\n")),
            ("the URL twice", format!("{URL}\n{URL}\n")),
            (
                "an empty URL",
                "LOCALSWIM_URL=\nLOCALSWIM_TOKEN=x\n".to_string(),
            ),
            ("nothing", String::new()),
            (
                "two empty lines among three",
                format!("\n\n{URL}\n{TOKEN}\n"),
            ),
            ("an unterminated second line", format!("{URL}\n{TOKEN}")),
            (
                "an unterminated third line",
                format!("{URL}\n{TOKEN}\n{GITHUB_NEW}"),
            ),
            (
                "an unknown third line",
                format!("{URL}\n{TOKEN}\nLOCALSWIM_EXTRA=x\n"),
            ),
            (
                "a third line in another case",
                format!("{URL}\n{TOKEN}\nGitHub_Token=x\n"),
            ),
            (
                "a space before the third line",
                format!("{URL}\n{TOKEN}\n {GITHUB_NEW}\n"),
            ),
            (
                "an empty GitHub token",
                format!("{URL}\n{TOKEN}\nGITHUB_TOKEN=\n"),
            ),
            (
                "a character no token has",
                format!("{URL}\n{TOKEN}\nGITHUB_TOKEN=a-b\n"),
            ),
            (
                "the GitHub token on the second line",
                format!("{URL}\n{GITHUB_NEW}\n{TOKEN}\n"),
            ),
        ] {
            let output = push(&dir, &content);
            assert_eq!(code(&output), Some(1), "{case}");
            assert!(output.stdout.is_empty(), "{case}: something on stdout");
            assert!(
                std::fs::read(credential(&dir)).unwrap() == before,
                "{case}: bot.env changed"
            );
            assert!(
                std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB),
                "{case}: hosts.yml changed"
            );
            assert_eq!(files_beside(&credential(&dir)), ["bot.env"], "{case}");
            assert_eq!(
                files_beside(&sign_in(&dir)),
                ["hosts.yml", "pushed"],
                "{case}"
            );
        }
    }

    #[test]
    fn the_push_takes_the_two_lines_in_either_order_and_reads_no_more_than_three() {
        let dir = scratch("push-order");
        let sent = format!("{TOKEN}\n{URL}\n{GITHUB}\n");
        let output = push(&dir, &format!("{sent}LOCALSWIM_EXTRA=never-read\n"));
        assert_accepted("a fourth line", &output, &sent);
        assert!(std::fs::read(credential(&dir)).unwrap() == format!("{TOKEN}\n{URL}\n").as_bytes());
    }

    /// What the host does, step 2: the three lines are counted before the empty ones are dropped.
    #[test]
    fn the_push_counts_an_empty_line_among_the_three_it_reads() {
        let dir = scratch("push-empty-line");
        let two = format!("{URL}\n{TOKEN}\n");
        assert_accepted("ahead of two", &push(&dir, &format!("\n{two}")), &two);
        let output = push(&dir, &format!("\n{two}{GITHUB}\n"));
        assert_accepted("ahead of three", &output, &two);
        assert!(!sign_in(&dir).exists(), "a token that was never read");
    }

    /// #0551, H3, H6 and H7: the third line becomes gh's own sign-in file, open to three accounts
    /// alone, and the hash is the whole content's.
    #[test]
    fn the_push_puts_the_github_token_in_ghs_sign_in_file_with_three_rules() {
        let dir = scratch("push-github");
        let sent = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("three lines", &push(&dir, &sent), &sent);
        assert!(std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB));
        assert!(
            std::fs::read(credential(&dir)).unwrap() == format!("{URL}\n{TOKEN}\n").as_bytes(),
            "bot.env holds the two lines alone"
        );
        let folder = sign_in(&dir).parent().unwrap().to_path_buf();
        for path in [sign_in(&dir), folder] {
            assert_eq!(access(&dir, &path, true), THREE_RULES);
        }
        assert_eq!(access(&dir, &credential(&dir), false), TWO_RULES);

        // A changed token replaces it, and nothing else is left in either folder.
        let sent = format!("{URL}\n{TOKEN}\n{GITHUB_NEW}\n");
        assert_accepted("a changed token", &push(&dir, &sent), &sent);
        assert!(std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB_NEW));
        assert_eq!(access(&dir, &sign_in(&dir), true), THREE_RULES);
        assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml", "pushed"]);
        assert_eq!(files_beside(&credential(&dir)), ["bot.env"]);
    }

    /// #0551, H4 and H6: with three lines the file is replaced whatever it held, and takes the three
    /// rules though the one it replaces had its folder's.
    #[test]
    fn the_push_with_a_github_token_replaces_a_sign_in_gh_made() {
        let dir = scratch("push-github-over");
        plant_sign_in(&dir, b"github.com:\n    user: someone\n");
        let sent = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("over gh's own", &push(&dir, &sent), &sent);
        assert!(std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB));
        assert_eq!(access(&dir, &sign_in(&dir), true), THREE_RULES);
    }

    /// #0551, K3: a push of two lines takes out the sign-in file a push made, whatever has been made
    /// of it since, and then the marker beside it; `gh config set -h github.com` makes the first.
    #[test]
    fn the_push_of_two_lines_removes_a_pushed_sign_in_file_whatever_it_became() {
        let dir = scratch("push-github-removed");
        let two = format!("{URL}\n{TOKEN}\n");
        let three = format!("{two}{GITHUB}\n");
        let own = String::from_utf8(sign_in_for(GITHUB)).unwrap();
        for (case, content) in [
            ("as it was pushed", own.clone()),
            ("another protocol", own.replace("https", "ssh")),
            ("one line more", format!("{own}    user: someone\n")),
            ("CR LF line ends", own.replace('\n', "\r\n")),
            ("an empty file", String::new()),
        ] {
            assert_accepted(case, &push(&dir, &three), &three);
            assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml", "pushed"]);
            std::fs::write(sign_in(&dir), &content).unwrap();
            assert_accepted(case, &push(&dir, &two), &two);
            assert!(files_beside(&sign_in(&dir)).is_empty(), "{case}");
        }
        assert_accepted("two lines again", &push(&dir, &two), &two);
    }

    /// #0551, K3: a push with a token replaces a pushed file that was changed since.
    #[test]
    fn the_push_with_a_github_token_replaces_a_pushed_file_that_was_changed() {
        let dir = scratch("push-github-changed");
        let three = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("three lines", &push(&dir, &three), &three);
        let own = String::from_utf8(sign_in_for(GITHUB)).unwrap();
        std::fs::write(sign_in(&dir), own.replace("https", "ssh")).unwrap();
        let sent = format!("{URL}\n{TOKEN}\n{GITHUB_NEW}\n");
        assert_accepted("a changed token", &push(&dir, &sent), &sent);
        assert!(std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB_NEW));
        assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml", "pushed"]);
    }

    /// #0551, K3: with no marker the sign-in file is a person's own, and two lines leave it.
    #[test]
    fn the_push_of_two_lines_leaves_a_sign_in_file_no_push_marked() {
        let dir = scratch("push-github-by-hand");
        let two = format!("{URL}\n{TOKEN}\n");
        for content in ["github.com:\n    user: someone\n", ""] {
            plant_sign_in(&dir, content.as_bytes());
            assert_accepted("by hand", &push(&dir, &two), &two);
            assert!(std::fs::read(sign_in(&dir)).unwrap() == content.as_bytes());
            assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml"]);
        }
    }

    /// #0551: the marker holds no token and takes the sign-in file's three rules.
    #[test]
    fn the_pushs_marker_holds_no_token_and_has_three_rules() {
        let dir = scratch("push-github-marker");
        let three = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("three lines", &push(&dir, &three), &three);
        let marker = sign_in(&dir).with_file_name("pushed");
        assert!(std::fs::read(&marker).unwrap() == b"agentspace");
        assert_eq!(access(&dir, &marker, true), THREE_RULES);
    }

    /// #0551: a push deletes the temporary files a killed one left, of either file, and never the
    /// sign-in file itself, which Windows' own matching of `hosts.yml.*` would cover. One written
    /// this moment is left to the push that is writing it.
    #[test]
    fn the_push_deletes_what_a_killed_push_left_and_no_other_file() {
        let dir = scratch("push-github-left");
        let two = format!("{URL}\n{TOKEN}\n");
        assert_accepted("two lines", &push(&dir, &two), &two);
        plant_sign_in(&dir, b"");
        let left = "00000000-0000-4000-8000-000000000001";
        let minute = std::time::Duration::from_secs(60);
        let now = std::time::SystemTime::now();
        // The sign-in file is as old as what is left, so that only its name spares it.
        let plant = |path: PathBuf, at: std::time::SystemTime| {
            let file = std::fs::File::create(path).unwrap();
            file.set_modified(at).unwrap();
        };
        plant(sign_in(&dir), now - minute);
        plant(
            sign_in(&dir).with_file_name(format!("hosts.yml.{left}")),
            now - minute,
        );
        plant(
            credential(&dir).with_file_name(format!("bot.env.{left}")),
            now - minute,
        );
        assert_accepted("two lines again", &push(&dir, &two), &two);
        assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml"]);
        assert_eq!(files_beside(&credential(&dir)), ["bot.env"]);

        let live = format!("hosts.yml.{left}");
        plant(sign_in(&dir).with_file_name(&live), now + minute);
        assert_accepted("one being written", &push(&dir, &two), &two);
        assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml", live.as_str()]);
    }

    /// #0551, H4: a pushed sign-in file that cannot be deleted fails the push, and
    /// the old `bot.env` stays.
    #[test]
    fn the_push_fails_when_its_own_sign_in_file_cannot_be_removed() {
        let dir = scratch("push-github-held");
        let two = format!("{URL}\n{TOKEN}\n");
        let three = format!("{two}{GITHUB}\n");
        assert_accepted("three lines", &push(&dir, &three), &three);
        let before = std::fs::read(credential(&dir)).unwrap();
        let mut rules = std::fs::metadata(sign_in(&dir)).unwrap().permissions();
        rules.set_readonly(true);
        std::fs::set_permissions(sign_in(&dir), rules.clone()).unwrap();
        let output = push(&dir, &format!("{TOKEN}\n{URL}\n"));
        #[allow(clippy::permissions_set_readonly_false)]
        rules.set_readonly(false);
        std::fs::set_permissions(sign_in(&dir), rules).unwrap();
        assert_eq!(code(&output), Some(1));
        assert!(output.stdout.is_empty(), "something on stdout");
        assert!(std::fs::read(credential(&dir)).unwrap() == before);
        assert_eq!(files_beside(&credential(&dir)), ["bot.env"]);
    }

    /// #0551, H5 and H8: when `bot.env` cannot be replaced, the new sign-in file is in place beside
    /// the old `bot.env`, with no hash line, so the laptop pushes again.
    #[test]
    fn the_push_that_cannot_replace_bot_env_leaves_the_new_sign_in_file_and_no_hash() {
        let dir = scratch("push-github-bot-held");
        let sent = format!("{URL}\n{TOKEN}\n{GITHUB}\n");
        assert_accepted("three lines", &push(&dir, &sent), &sent);
        let before = std::fs::read(credential(&dir)).unwrap();
        let mut rules = std::fs::metadata(credential(&dir)).unwrap().permissions();
        rules.set_readonly(true);
        std::fs::set_permissions(credential(&dir), rules.clone()).unwrap();
        let output = push(&dir, &format!("{TOKEN}\n{URL}\n{GITHUB_NEW}\n"));
        #[allow(clippy::permissions_set_readonly_false)]
        rules.set_readonly(false);
        std::fs::set_permissions(credential(&dir), rules).unwrap();
        assert_eq!(code(&output), Some(1));
        assert!(output.stdout.is_empty(), "something on stdout");
        assert!(std::fs::read(credential(&dir)).unwrap() == before);
        assert!(std::fs::read(sign_in(&dir)).unwrap() == sign_in_for(GITHUB_NEW));
        assert_eq!(files_beside(&credential(&dir)), ["bot.env"]);
        assert_eq!(files_beside(&sign_in(&dir)), ["hosts.yml", "pushed"]);
    }

    /// #0551, H1: the end of the input ends the read, so two lines never wait out the 30 seconds.
    #[test]
    fn the_push_of_two_lines_ends_at_once_at_the_end_of_its_input() {
        let dir = scratch("push-end-of-input");
        let two = format!("{URL}\n{TOKEN}\n");
        let started = std::time::Instant::now();
        let output = push(&dir, &two);
        let took = started.elapsed().as_secs();
        assert_accepted("two lines", &output, &two);
        assert!(took < 25, "the run took {took} seconds");
    }

    /// The push with a zone, its setter replaced by `stand_in` so no test can change the laptop's
    /// time zone ([`isolated`] refuses any script that still holds `Set-TimeZone`), and how long
    /// the one run took.
    fn push_with_setter(dir: &Path, stand_in: &str) -> (Output, std::time::Duration) {
        let script = WINDOWS
            .push_script(SAMPLE_ZONE)
            .unwrap()
            .replace("Set-TimeZone -Id $n -ErrorAction Stop", stand_in);
        let started = std::time::Instant::now();
        let output = run_at_home(dir, &script, format!("{URL}\n{TOKEN}\n").as_bytes());
        (output, started.elapsed())
    }

    /// The hash line's place and the zone answer's place in the push's stdout.
    fn hash_then(printed: &str, answer: &str) -> bool {
        let lines: Vec<&str> = printed.lines().collect();
        let hash = lines.iter().position(|line| {
            line.len() == 67
                && line.ends_with("  -")
                && line[..64]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        let zone = lines.iter().position(|line| *line == answer);
        matches!((hash, zone), (Some(h), Some(z)) if h < z)
    }

    #[test]
    fn the_push_prints_zone_and_the_zone_after_the_hash_when_the_setter_succeeds() {
        let dir = scratch("push-zone-set");
        let (output, _) = push_with_setter(&dir, "$null = $n");
        assert_eq!(code(&output), Some(0));
        let printed = stdout(&output);
        assert!(
            hash_then(&printed, &format!("zone {SAMPLE_ZONE}")),
            "{printed}"
        );
        assert!(!printed.contains("zone-failed"));
    }

    #[test]
    fn the_push_answers_zone_failed_and_exits_zero_when_the_setter_fails() {
        let dir = scratch("push-zone-failed");
        let (output, _) = push_with_setter(&dir, "Write-Error x");
        assert_eq!(code(&output), Some(0));
        let printed = stdout(&output);
        assert!(hash_then(&printed, "zone-failed"), "{printed}");
        assert!(!printed.contains(&format!("zone {SAMPLE_ZONE}")));
    }

    /// What the host does, step 7: given up after 5 seconds, and a setter still running 1 second
    /// later is killed. The stand-in sleeps in a call no stop can interrupt, so only the kill ends
    /// the run before the stand-in's 60 seconds.
    #[test]
    fn the_push_kills_a_setter_still_running_a_second_after_its_5_seconds() {
        let dir = scratch("push-zone-hung");
        let (output, took) = push_with_setter(&dir, "[Threading.Thread]::Sleep(60000)");
        assert_eq!(code(&output), Some(0));
        let printed = stdout(&output);
        assert!(hash_then(&printed, "zone-failed"), "{printed}");
        assert!(
            took < std::time::Duration::from_secs(30),
            "the run took {} seconds",
            took.as_secs()
        );
    }

    /// SHA-256, the test's own (FIPS 180-4), so the hash line is checked against no code of the
    /// script's.
    #[allow(clippy::needless_range_loop)]
    fn sha256_hex(data: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let mut message = data.to_vec();
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
        for block in message.chunks(64) {
            let mut w = [0u32; 64];
            for (i, word) in block.chunks(4).enumerate() {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let mut v = h;
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7]
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(maj);
                v = [
                    t1.wrapping_add(t2),
                    v[0],
                    v[1],
                    v[2],
                    v[3].wrapping_add(t1),
                    v[4],
                    v[5],
                    v[6],
                ];
            }
            for (a, b) in h.iter_mut().zip(v) {
                *a = a.wrapping_add(b);
            }
        }
        h.iter().map(|word| format!("{word:08x}")).collect()
    }

    #[test]
    fn the_tests_sha256_is_right() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
