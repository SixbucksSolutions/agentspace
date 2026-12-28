//! The crate's own tests of its rows: the pure rows, and, on Windows, each script run by the
//! laptop's Windows PowerShell 5.1 in a throwaway folder under the checkout's `target`, with every
//! path that names the host's folders replaced first by a variable that holds one in that folder. A
//! script with a zone runs only with its setter replaced, so no test can change the laptop's time
//! zone, and none names a real home.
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

/// #0556: the header of a script for Windows PowerShell 5.1, written out here, `what` as the script
/// holds it, between single quotes.
fn header(what: &str) -> String {
    format!(
        "$ProgressPreference = 'SilentlyContinue'\n\
         $ErrorActionPreference = 'Stop'\n\
         trap {{ [Console]::Error.WriteLine('{what} failed: ' + ($_.Exception.Message -replace '\\s+', ' ')); exit 1 }}\n"
    )
}

/// The push's own header, after its `using` lines: its trap is silent, since a token is near.
const PUSH_HEADER: &str = "$ProgressPreference=0\n$ErrorActionPreference='Stop'\ntrap{exit 1}\n";

/// The first two lines of the proof script, which PowerShell 7 runs.
const PROOF_HEADER: &str =
    "$ProgressPreference = 'SilentlyContinue'\n$PSStyle.OutputRendering = 'PlainText'\n";

/// One encoded command that the row gives.
struct Sent {
    /// The item of `scripts.rs` that wrote its script.
    item: &'static str,
    /// The line, as the operator sends it.
    line: String,
    /// What its script MUST start with, after any `using` lines.
    header: String,
}

/// #0556: every encoded command the platform row gives, taken from the row itself, so that each is
/// read as it is sent. **A new one MUST be added here**, and two things catch one that is not: a new
/// field of the row's `Bootstrap` or `SyncPlan` fails to compile below, which names every field with
/// no `..`; and a new item of `scripts.rs` fails
/// `every_item_of_scripts_rs_is_an_encoded_script_or_named_as_none`.
fn encoded_commands() -> Vec<Sent> {
    fn sent(item: &'static str, line: String, header: String) -> Sent {
        Sent { item, line, header }
    }
    let encoded =
        |script: Result<String, Failure>| WINDOWS.remote_command(&script.unwrap()).unwrap();

    let Bootstrap {
        script: _,
        delivery,
    } = WINDOWS.bootstrap().unwrap();
    let ScriptDelivery::CopyThenRun {
        remote_name: _,
        remote_command: bootstrap,
    } = delivery
    else {
        panic!("the bootstrap is copied then run");
    };
    let SyncPlan {
        files: _,
        staging: _,
        install_command,
        clear_command,
        claude_folder_command,
        claude_md_path: _,
        codex_rules_command,
        localswim: _,
        localswim_staging: _,
        localswim_install_command,
        install_warnings_path: _,
    } = WINDOWS.sync_plan().unwrap();
    assert_eq!(
        codex_rules_command, None,
        "a command this list does not read"
    );

    let mut all = vec![
        sent("bootstrap_run", bootstrap, header("Starting the bootstrap")),
        sent(
            "clear_staging",
            clear_command.unwrap(),
            header("Removing the old staging folder"),
        ),
        sent("install", install_command, header("Starting the install")),
        sent(
            "make_claude_folder",
            claude_folder_command,
            header("Making the .claude folder"),
        ),
        sent(
            "install_localswim",
            localswim_install_command,
            header("Installing the localswim CLI"),
        ),
        sent(
            "grow",
            encoded(WINDOWS.grow_script()),
            header("Growing the C: partition"),
        ),
        sent(
            "desktop_certificate",
            encoded(WINDOWS.desktop_certificate_script(Ipv4Addr::new(100, 127, 255, 255))),
            header("Reading the desktop''s certificate"),
        ),
        sent(
            "DESKTOP_PROOF",
            WINDOWS.desktop_proof_command().unwrap(),
            PROOF_HEADER.to_string(),
        ),
    ];
    for step in [
        DiskStep::SetUp {
            volume: LONGEST_VOLUME,
            name: "G",
            gib: 16384,
        },
        DiskStep::Release {
            volume: VOLUME,
            name: "D",
            discard_work: false,
        },
    ] {
        all.push(sent(
            "disk",
            encoded(WINDOWS.disk_script(step)),
            header("Starting the disk step"),
        ));
    }
    for zone in [String::new(), longest_zone()] {
        all.push(sent(
            "push",
            encoded(WINDOWS.push_script(&zone)),
            PUSH_HEADER.to_string(),
        ));
    }
    all
}

/// The items of `scripts.rs` that are no script of the encoded form: what Run Command sends, a
/// piece of another script, or no script at all.
const NOT_ENCODED: [&str; 37] = [
    "PROGRAM_DATA",
    "WINDOWS_POWERSHELL",
    "plain_errors",
    "CLEAR_STAGING",
    "MAKE_CLAUDE_FOLDER",
    "INSTALL_LOCALSWIM",
    "PATCH_CHECK",
    "horizon",
    "GROW",
    "PUSH",
    "PUSH_ZONE",
    "gpu_part",
    "gpu_start",
    "GPU_PART",
    "GPU_NEW",
    "GPU_START",
    "GPU_END",
    "GPU_THROWN",
    "GPU_SAY",
    "gpu_look",
    "GPU_LOOK",
    "GPU_LOOK_START",
    "GPU_INSTALL_FIRST",
    "GPU_PARTS",
    "gpu_ahead",
    "ahead_script",
    "GPU_AHEAD_SCRIPTS",
    "GPU_AHEAD",
    "GPU_AHEAD_GATE",
    "GPU_AHEAD_CLEAR",
    "GPU_AHEAD_DRIVER",
    "GPU_AHEAD_INSTALLS",
    "gpu_setup",
    "RESTART_MARK",
    "RESTART",
    "RESTART_BOOT",
    "DESKTOP_CERTIFICATE",
];

/// What a script MUST NOT hold, since each writes a record, which 5.1 sends to a piped stderr as XML
/// whatever the script's header says.
const WRITES_A_RECORD: [&str; 7] = [
    "Write-Error",
    "Write-Warning",
    "Write-Host",
    "Write-Verbose",
    "Write-Progress",
    "-ErrorAction Continue",
    "-ErrorAction Inquire",
];

/// #0556: each encoded command goes by its own form, and its script starts with its header, exactly,
/// after the `using` lines PowerShell wants first. It names progress nowhere else, writes no record
/// itself, and names `$PSStyle`, which 5.1 does not have, only where PowerShell 7 runs it.
#[test]
fn every_encoded_command_of_the_row_starts_with_its_header() {
    for Sent { item, line, header } in encoded_commands() {
        let by_pwsh = item == "DESKTOP_PROOF";
        let prefix = if by_pwsh {
            encoded::PWSH_PREFIX
        } else {
            PREFIX
        };
        let script = encoded::tests::decode_after(prefix, &line);
        let body: String = script
            .split_inclusive('\n')
            .skip_while(|line| line.starts_with("using "))
            .collect();
        assert!(body.starts_with(&header), "{item}: not its header");
        assert_eq!(script.matches("$ProgressPreference").count(), 1, "{item}");
        assert_eq!(script.contains("$PSStyle"), by_pwsh, "{item}");
        for word in WRITES_A_RECORD {
            assert!(!script.contains(word), "{item} holds {word}");
        }
    }
}

/// #0556: an item added to `scripts.rs` MUST be read by [`encoded_commands`] or named in
/// [`NOT_ENCODED`], so that a new script with no header is not missed.
#[test]
fn every_item_of_scripts_rs_is_an_encoded_script_or_named_as_none() {
    let sent = encoded_commands();
    let names: Vec<&str> = include_str!("scripts.rs")
        .lines()
        .filter_map(|line| {
            // `pub`, `pub(crate)` and `pub(super)` alike.
            let item = match line.strip_prefix("pub") {
                Some(rest) => rest.split_once(' ')?.1,
                None => line,
            };
            let item = ["const fn ", "const ", "static ", "fn "]
                .iter()
                .find_map(|kind| item.strip_prefix(kind))?;
            item.split([':', '(', '<']).next()
        })
        .collect();
    assert!(names.len() >= NOT_ENCODED.len() + 10, "{names:?}");
    for name in names {
        assert!(
            NOT_ENCODED.contains(&name) != sent.iter().any(|sent| sent.item == name),
            "{name} is in neither list, or in both"
        );
    }
}

/// #0556: the header is made in one place, and a `'` in a step's name is doubled for PowerShell.
#[test]
fn the_header_is_three_lines_with_the_steps_name_in_single_quotes() {
    assert_eq!(scripts::plain_errors("Testing"), header("Testing"));
    assert_eq!(scripts::plain_errors("A step's"), header("A step''s"));
}

/// #0556: Windows PowerShell 5.1 ignored `-OutputFormat Text` and PowerShell 7 obeyed it, so the
/// flag is in the `pwsh` form alone.
#[test]
fn the_pwsh_form_alone_asks_for_text_output() {
    assert_eq!(
        PREFIX,
        "powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand "
    );
    assert_eq!(
        encoded::PWSH_PREFIX,
        "pwsh -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text \
         -EncodedCommand "
    );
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
        name: "G",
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
        encoded::remote_command(&scripts::make_claude_folder()).unwrap()
    );
    assert_eq!(plan.localswim_staging, ".agentspace-localswim.exe");
    assert!(
        scripts::install_localswim()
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
            name: "D",
            gib: 200,
        })
        .unwrap();
    let release = WINDOWS
        .disk_script(DiskStep::Release {
            volume: VOLUME,
            name: "E",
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
        let body = [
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
        .join("\n");
        assert_eq!(script, &(header("Starting the disk step") + &body));
    }
}

/// The volume and the letter go inside the script, so one outside its form is refused, not quoted.
#[test]
fn a_disk_step_with_a_volume_or_a_letter_outside_its_form_is_refused() {
    for volume in ["", "vol-", "i-0a", "vol-0A", "vol-0a; exit 0", "vol-0a\n"] {
        for step in [
            DiskStep::Release {
                volume,
                name: "D",
                discard_work: false,
            },
            DiskStep::SetUp {
                volume,
                name: "D",
                gib: 32,
            },
        ] {
            assert_eq!(WINDOWS.disk_script(step).unwrap_err().message, BAD_DISK);
        }
    }
    // A name is Linux' alone, and so are the check of one and a rename.
    for name in ["C", "H", "d", "", "DE", "agentspace-git-repo"] {
        for step in [
            DiskStep::SetUp {
                volume: VOLUME,
                name,
                gib: 32,
            },
            DiskStep::Release {
                volume: VOLUME,
                name,
                discard_work: false,
            },
        ] {
            assert_eq!(WINDOWS.disk_script(step).unwrap_err().message, BAD_DISK);
        }
    }
    for name in ["D", "agentspace-git-repo"] {
        for step in [
            DiskStep::Check { name },
            DiskStep::Rename {
                volume: VOLUME,
                to: name,
            },
        ] {
            assert_eq!(WINDOWS.disk_script(step).unwrap_err().message, BAD_DISK);
        }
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
    assert_eq!(carried.len(), 22);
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
    commands.push((setup.look_command, false));
    commands.push((setup.mark_command, false));
    commands.push((setup.restart_command, false));
    commands.push((setup.boot_command, false));
    commands
}

/// The two ahead commands of `gpu`'s setup, each with whether it installs too.
fn ahead_commands(gpu: &str) -> [(String, bool); 2] {
    let setup = WINDOWS.gpu_setup(gpu).unwrap();
    [
        (setup.ahead_fetch_command, false),
        (setup.ahead_install_command, true),
    ]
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

/// #0650: the look runs the very program and arguments of each part's own check, in the parts' order, each
/// once, and every one is started before the first is waited for. It changes nothing on the host.
#[test]
fn the_look_starts_every_parts_own_check_before_it_waits_for_any() {
    for gpu in GPUS {
        let setup = WINDOWS.gpu_setup(gpu).unwrap();
        let look = &setup.look_command;
        let mut last = 0;
        for part in &setup.parts {
            let run = part
                .check_command
                .lines()
                .find(|line| line.starts_with("$run = "))
                .unwrap();
            assert!(run.contains(" -Check"), "{run}");
            assert_eq!(look.matches(run).count(), 1, "{run}");
            let at = look.find(run).unwrap();
            assert!(at > last, "{run}");
            last = at;
        }
        assert_eq!(look.matches("Start-Process").count(), setup.parts.len());
        assert_eq!(look.matches("WaitForExit()").count(), 1);
        assert!(look.rfind("Start-Process") < look.find("WaitForExit()"));
        for word in ["-Install", "-Fetch", "Mutex", "alive"] {
            assert!(!look.contains(word), "{word}");
        }
    }
}

/// The SSM Agent on Windows takes an exit code of 3010 as an order to restart the host and run the
/// command again, so no command MAY pass a script's code on; and Run Command reads two braces in a row
/// as a parameter.
#[test]
fn every_gpu_command_ends_by_exiting_zero_and_holds_no_double_brace() {
    for gpu in GPUS {
        for (command, _) in gpu_commands(gpu).into_iter().chain(ahead_commands(gpu)) {
            assert!(command.ends_with("\nexit 0\n"), "{command}");
            assert_eq!(command.matches("exit ").count(), 1, "{command}");
            assert!(!command.contains("{{") && !command.contains("}}"));
            assert!(!command.contains("3010"));
            assert!(!command.contains('\r') && command.is_ascii());
            for left in [
                "<FIRST>",
                "<SCRIPT>",
                "<ARGUMENTS>",
                "<NEW>",
                "<START>",
                "<STARTS>",
                "<END>",
                "<THROWN>",
                "<SAY>",
                "<GATE>",
                "<CLEAR>",
                "<DRIVER>",
                "<INSTALLS>",
                "<SCRIPTS>",
                "<GPU>",
            ] {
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

/// D244 B5: the ahead command knows each of its four scripts by the bytes that `sync` sends, so it never
/// starts one of another version.
#[test]
fn the_ahead_commands_wait_for_the_scripts_that_sync_sends() {
    for (name, bytes) in scripts::GPU_AHEAD_SCRIPTS {
        let sent = BOX_WINDOWS.iter().find(|(sent, _)| *sent == name).unwrap();
        assert_eq!(sent.1, bytes, "{name}");
        for gpu in GPUS {
            for (command, installs) in ahead_commands(gpu) {
                let line = scripts::ahead_script(name, bytes);
                assert_eq!(command.matches(&line).count(), 1, "{name}");
                assert_eq!(
                    command.contains(&format!(" '{name}' '-Fetch")),
                    // The driver's install fetches for itself.
                    !name.contains("desktop") && !(installs && name.contains("gpu")),
                    "{name}"
                );
            }
        }
    }
    // The empty file's hash is a published one.
    assert_eq!(
        scripts::ahead_script("a.ps1", b""),
        "'a.ps1 0 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'"
    );
}

/// The one that fetches holds nothing of an install. The other starts the driver's install first, which fetches for
/// itself, and the three others in a row beside it, the desktop last, under the mutex of the installs, which it does
/// not wait for and releases before it waits for the fetches.
#[test]
fn an_ahead_command_installs_only_under_the_installs_mutex_and_in_order() {
    for gpu in GPUS {
        let [(fetches, _), (installs, _)] = ahead_commands(gpu);
        let driver_fetch = format!("'agentspace-gpu.ps1' '-Fetch -Gpu {gpu}'");
        assert!(fetches.contains(&driver_fetch) && !installs.contains("-Fetch -Gpu"));
        for word in [
            "-Install",
            "Threading.Mutex",
            "desktop-setup.ps1'",
            "Win32_Process",
        ] {
            assert!(!fetches.contains(word), "{word}");
        }
        let at = |text: &str| installs.find(text).unwrap_or_else(|| panic!("{text}"));
        let driver_install = format!("'agentspace-gpu.ps1' '-Install -Gpu {gpu}'");
        let order = [
            r"'Global\agentspace-gpu-install'",
            "WaitOne(0)",
            "while (-not (Test-AheadScripts)",
            "'agentspace-dcv.ps1' '-Fetch'",
            "'agentspace-tailscale.ps1' '-Fetch'",
            driver_install.as_str(),
            "'agentspace-tailscale.ps1' '-Install'",
            "'agentspace-dcv.ps1' '-Install'",
            "'agentspace-desktop-setup.ps1' '-Install'",
            "(Wait-AheadPiece $driver)",
            "ReleaseMutex()",
            "$fetches | ForEach-Object { Wait-AheadPiece $_ }",
        ];
        for pair in order.windows(2) {
            assert!(at(pair[0]) < at(pair[1]), "{pair:?}");
        }
        assert!(installs.contains("AbandonedMutexException"));
        // A list that fails leaves `$others` as it was, which is not empty.
        assert!(installs.contains("$others = @('not known')\ntry { $others = "));
    }
}

/// The ahead command's one clock begins before all else that it does, and it is 7 minutes: the wait for the scripts
/// ends at it, and every install, and nothing else, is begun by the function that asks it.
#[test]
fn an_ahead_command_begins_no_install_after_seven_minutes() {
    for gpu in GPUS {
        for (command, installs) in ahead_commands(gpu) {
            let clock = command.find("[Diagnostics.Stopwatch]::StartNew()").unwrap();
            assert_eq!(command.matches("StartNew()").count(), 1);
            for later in ["Threading.Mutex", "Start-Process", "Get-CimInstance"] {
                assert!(command.find(later).is_none_or(|at| clock < at), "{later}");
            }
            assert_eq!(command.matches("$lateSeconds = 420\n").count(), 1);
            let asks = command.matches("TotalSeconds -ge $lateSeconds").count();
            assert_eq!(asks, 1 + usize::from(installs));
            assert!(command.contains("not there within 7 minutes"));
            let begun = command.matches("'-Install").count();
            assert_eq!(begun, if installs { 4 } else { 0 });
            assert_eq!(command.matches("Start-AheadInstall '").count(), begun);
        }
    }
}

/// `install.ps1` makes the proof file, with its rules. An ahead command MUST NOT make it: this call throws
/// when the file is not there. It joins nothing and holds no key.
#[test]
fn an_ahead_command_stamps_the_proof_of_life_and_never_makes_it() {
    for gpu in GPUS {
        for (command, _) in ahead_commands(gpu) {
            assert_eq!(command.matches(r"agentspace\alive").count(), 1);
            assert_eq!(command.matches("SetLastWriteTimeUtc").count(), 1);
            for word in [
                "WriteAllBytes",
                "WriteAllText",
                "New-Item",
                "-Join",
                "tskey",
                "-KeyStdin",
            ] {
                assert!(!command.contains(word), "{word}");
            }
        }
    }
}

/// D206 N3: one volatile key is the boot mark. The three commands name it alike, the mark alone makes
/// it, and the restart alone restarts, in 1 second and by the program's full path.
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
    assert!(restart.contains(r"($env:SystemRoot + '\System32\shutdown.exe') /r /t 1"));
    assert!(!mark.contains("shutdown") && !boot.contains("shutdown"));
    assert!(boot.contains("'same-boot'") && boot.contains("'restarted'"));
}

#[cfg(windows)]
mod run {
    //! Each script run by Windows PowerShell 5.1, as a host would run it, in a throwaway folder, and
    //! the two encoded forms' stderr, each line run by cmd.exe.

    use super::super::*;
    use super::SAMPLE_ZONE;
    use std::io::Write;
    use std::os::windows::process::CommandExt;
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
        furnish(&dir);
        std::fs::canonicalize(&dir).unwrap()
    }

    /// Makes the throwaway home and the working folder that a program run in `dir` needs.
    fn furnish(dir: &Path) {
        std::fs::create_dir_all(dir.join("home").join(LOCAL_APP_DATA)).unwrap();
        std::fs::create_dir_all(dir.join(WORK)).unwrap();
    }

    /// The home's folder for its user's application data, which every real home has. Windows PowerShell
    /// 5.1 asks Windows for it, which goes by `USERPROFILE` and not by `LOCALAPPDATA`, and is given an
    /// empty text when it is not there. A 5.1 that runs for more than about 10 seconds then writes its
    /// module cache to `Microsoft\Windows\PowerShell` in its working folder (#0592; measured on a
    /// Windows test host, 2026-12-28).
    const LOCAL_APP_DATA: &str = r"AppData\Local";

    /// The working folder of every program a test starts, in the test's own throwaway folder.
    const WORK: &str = "work";

    /// What the crate's folder holds in the repository. A file added there MUST be added here.
    const CRATE_FOLDER: [&str; 5] = [
        "Cargo.toml",
        "box_windows.files",
        "build.rs",
        "src",
        "tests",
    ];

    /// #0592: a program that a test started has left nothing in its working folder, where a path that
    /// lost its start ends up, and there is nothing new in the crate's folder. The working folder is the
    /// test's own, so of the tests that run side by side the one at fault is the one that fails.
    fn assert_nothing_left(dir: &Path) {
        let left = names(&dir.join(WORK));
        assert!(left.is_empty(), "left in the working folder: {left:?}");
        let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(
            names(crate_folder),
            CRATE_FOLDER,
            "the crate's folder holds something else. A `Microsoft` folder there MAY be one that these \
             tests left before #0592: delete it by hand"
        );
    }

    /// The names in a folder, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// `command` run to its end, with nothing left behind ([`assert_nothing_left`]).
    fn output_of(dir: &Path, command: &mut Command) -> Output {
        let output = command.output().unwrap();
        assert_nothing_left(dir);
        output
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

    /// The variables of a child's environment that hold the throwaway home and the throwaway folder in
    /// place of `C:\ProgramData\agentspace`. A script names a variable and never the folder itself, so
    /// that its length, which the one command line limits, is the same from every checkout (#0592).
    const HOME_NAME: &str = "AS_HOME";
    const DATA_NAME: &str = "AS_DATA";

    /// Windows PowerShell with the throwaway home in place of every home variable, and `TMP` and
    /// `TEMP` kept as they are.
    fn command(dir: &Path) -> Command {
        at_throwaway_home(dir, Command::new(powershell()))
    }

    /// `command` with the throwaway home in place of every home variable, its output kept.
    fn at_throwaway_home(dir: &Path, mut command: Command) -> Command {
        let home = dir.join("home");
        command
            .current_dir(plain(&dir.join(WORK)))
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("LOCALAPPDATA", &home)
            .env("APPDATA", &home)
            .env(HOME_NAME, plain(&home))
            .env(DATA_NAME, plain(&dir.join("agentspace")))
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
        let output = child.wait_with_output().unwrap();
        assert_nothing_left(dir);
        output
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

    /// A script with `$HOME`, and `C:\ProgramData\agentspace` where a single-quoted text starts with
    /// it, named by the variables that hold the throwaway folders. Such a text is given double quotes,
    /// since single ones expand no variable.
    fn housed(script: &str) -> String {
        let script = script.replace("$HOME", &format!("$env:{HOME_NAME}"));
        let start = format!("'{PROGRAM_DATA}");
        let mut parts = script.split(start.as_str());
        let mut housed = parts.next().unwrap().to_string();
        for part in parts {
            let (rest, after) = part.split_once('\'').expect("the text's end");
            assert!(!rest.contains(['$', '`', '"']), "changed by double quotes");
            housed.push_str(&format!("\"$env:{DATA_NAME}{rest}\"{after}"));
        }
        housed
    }

    /// The one line for `script`, [`housed`] and [`isolated`]. A script that names a folder of this
    /// checkout is refused, since its length would be the checkout's to decide.
    fn line_for(script: &str) -> String {
        let script = housed(script);
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(
            !script.contains(&plain(&checkout.canonicalize().unwrap())),
            "the script names the checkout's own folder"
        );
        WINDOWS.remote_command(isolated(&script)).unwrap()
    }

    /// `script` run through the encoded form at the throwaway home ([`line_for`]).
    fn run_at_home(dir: &Path, script: &str, stdin: &[u8]) -> Output {
        run_line(dir, &line_for(script), stdin)
    }

    fn code(output: &Output) -> Option<i32> {
        output.status.code()
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// #0592: a Windows PowerShell 5.1 that runs long enough to write its module cache writes it in the
    /// throwaway home, and nothing in its working folder.
    #[test]
    fn a_powershell_that_runs_for_14_seconds_leaves_its_cache_in_the_throwaway_home() {
        let dir = scratch("cache");
        // The search for a command that is in no module loaded yet is what fills the cache.
        let script = "try { Get-Disk | Out-Null } catch { }; Start-Sleep -Seconds 14";
        output_of(
            &dir,
            command(&dir)
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .stdin(Stdio::null()),
        );
        let cache = dir
            .join("home")
            .join(LOCAL_APP_DATA)
            .join(r"Microsoft\Windows\PowerShell\ModuleAnalysisCache");
        assert!(
            cache.is_file(),
            "no cache was written, so this shows nothing"
        );
    }

    #[test]
    fn every_script_parses_under_windows_powershell() {
        let dir = scratch("parse");
        let mut scripts = vec![
            scripts::bootstrap_run(),
            scripts::install(),
            scripts::clear_staging(),
            scripts::make_claude_folder(),
            scripts::install_localswim(),
            scripts::grow(),
            scripts::push(""),
            scripts::push(SAMPLE_ZONE),
            scripts::desktop_certificate(Ipv4Addr::LOCALHOST),
            scripts::horizon(1_795_000_000),
            scripts::PATCH_CHECK.to_string(),
            scripts::disk(DiskStep::Release {
                volume: super::VOLUME,
                name: "D",
                discard_work: false,
            })
            .unwrap(),
        ];
        scripts.extend(super::gpu_commands("l40s").into_iter().map(|(c, _)| c));
        scripts.extend(super::ahead_commands("l40s").map(|(c, _)| c));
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
        let output = output_of(
            &dir,
            command(&dir)
                .args(["-NoProfile", "-NonInteractive", "-Command", &check])
                .stdin(Stdio::null()),
        );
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
        run_as_agent(dir, "command.ps1", &text)
    }

    /// Runs `text` under Windows PowerShell 5.1 as Run Command does, from the script file `name` in `dir`,
    /// and gives its stdout.
    fn run_as_agent(dir: &Path, name: &str, text: &str) -> String {
        let file = dir.join(name);
        std::fs::write(&file, isolated(text)).unwrap();
        let output = output_of(
            dir,
            command(dir)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(plain(&file))
                .env("PSExecutionPolicyPreference", "Bypass")
                .stdin(Stdio::null()),
        );
        // The agent would restart the host for a command that exits 3010.
        assert_eq!(code(&output), Some(0), "{}", stdout(&output));
        stdout(&output)
    }

    /// Runs the look at all the parts, with `works` in place of the driver's, the desktop's and the viewer's
    /// scripts (none there for `None`), and Windows PowerShell's program, or one that is not there, as its
    /// PowerShell 7. In a stand-in `$dir` is `dir`, `Add-File` makes a file there, and `Wait-File` waits for one
    /// for at most a minute.
    fn gpu_look(dir: &Path, works: [Option<&str>; 3], interpreter: Option<&Path>) -> String {
        let folder = dir.join("agentspace");
        std::fs::create_dir_all(&folder).unwrap();
        let names = [
            "agentspace-gpu.ps1",
            "agentspace-desktop-setup.ps1",
            "agentspace-dcv.ps1",
        ];
        for (name, work) in names.iter().zip(works) {
            let _ = std::fs::remove_file(folder.join(name));
            if let Some(work) = work {
                let stand_in = format!(
                    "param([switch]$Check, [string]$Gpu)\r\n\
                     $dir = '{}'\r\n\
                     function Add-File([string]$File) {{ [IO.File]::WriteAllText($dir + '\\' + $File, '') }}\r\n\
                     function Wait-File([string]$File) {{ foreach ($look in 1..600) {{ if (Test-Path -LiteralPath ($dir + '\\' + $File)) {{ return }}; Start-Sleep -Milliseconds 100 }}; Write-Output ($File + ' never came'); exit 99 }}\r\n\
                     {work}\r\n",
                    plain(dir)
                );
                std::fs::write(folder.join(name), stand_in).unwrap();
            }
        }
        let missing = dir.join("no-pwsh.exe");
        let mut text = WINDOWS.gpu_setup("l4").unwrap().look_command;
        for (real, own) in [
            (PROGRAM_DATA, plain(&folder)),
            (
                r"C:\Program Files\PowerShell\7\pwsh.exe",
                plain(interpreter.unwrap_or(&missing)),
            ),
        ] {
            assert!(text.contains(real), "{real}");
            text = text.replace(real, &own);
        }
        run_as_agent(dir, "look.ps1", &text)
    }

    /// One line for each part, with its own code and its last line, whatever the others came to.
    #[test]
    fn a_look_prints_each_parts_code_and_last_line_in_the_parts_order() {
        let dir = scratch("gpu-look");
        let powershell = powershell();
        let look = |works| gpu_look(&dir, works, Some(&powershell));
        let form = "Write-Output ('Checked [' + $Gpu + '] ' + $Check); exit 0";
        assert_eq!(
            look([Some(form); 3]),
            "agentspace-result 0 Checked [l4] True\r\nagentspace-result 0 Checked [] True\r\nagentspace-result 0 Checked [] True\r\n"
        );
        // One fails, one prints several lines, and one says it on stderr alone.
        assert_eq!(
            look([
                Some(
                    "Write-Output 'One.'; Write-Output 'Two.'; Write-Output ''; Write-Output 'Last.'; exit 0"
                ),
                Some("Write-Output 'Nobody is signed in.'; exit 10"),
                Some("[Console]::Error.WriteLine('Broken.'); exit 3010"),
            ]),
            "agentspace-result 0 Last.\r\nagentspace-result 10 Nobody is signed in.\r\nagentspace-result 3010 Broken.\r\n"
        );
        // A line that is cut, one that prints nothing, and one that throws, each on one line.
        let said = look([
            Some("[Console]::Out.WriteLine('x' * 1000); exit 0"),
            Some("exit 0"),
            Some("throw 'It broke'"),
        ]);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines.len(), 3, "{said}");
        assert_eq!(lines[0], format!("agentspace-result 0 {}", "x".repeat(300)));
        assert_eq!(lines[1], "agentspace-result 0 ");
        assert!(lines[2].starts_with("agentspace-result 1 "), "{said}");
    }

    /// One whose script is not there costs the others nothing, and with no PowerShell 7 none starts.
    #[test]
    fn a_look_gives_none_for_a_part_that_did_not_start() {
        let dir = scratch("gpu-look-none");
        let powershell = powershell();
        let works = Some("Write-Output 'It works.'; exit 0");
        let folder = plain(&dir.join("agentspace"));
        assert_eq!(
            gpu_look(&dir, [works, None, works], Some(&powershell)),
            format!(
                "agentspace-result 0 It works.\r\nagentspace-result none The script {folder}\\agentspace-desktop-setup.ps1 is not there.\r\nagentspace-result 0 It works.\r\n"
            )
        );
        assert_eq!(
            gpu_look(&dir, [works; 3], None),
            "agentspace-result none PowerShell 7 is not there.\r\n".repeat(3)
        );
    }

    /// Each script waits for the other two to have started, so three in a row would never end; and they end in
    /// the other order than the lines': the driver's last and the viewer's first.
    #[test]
    fn a_look_runs_the_checks_side_by_side_and_keeps_the_parts_order() {
        let dir = scratch("gpu-look-order");
        let powershell = powershell();
        let work = |name: &str, after: &str| {
            let after = match after {
                "" => String::new(),
                after => format!("Wait-File '{after}-ends'; "),
            };
            format!(
                "Add-File '{name}-begins'; foreach ($one in 'driver', 'desktop', 'viewer') {{ Wait-File ($one + '-begins') }}; {after}Write-Output 'The {name}.'; Add-File '{name}-ends'; exit 0"
            )
        };
        let works = [
            work("driver", "desktop"),
            work("desktop", "viewer"),
            work("viewer", ""),
        ];
        assert_eq!(
            gpu_look(
                &dir,
                [Some(&works[0]), Some(&works[1]), Some(&works[2])],
                Some(&powershell)
            ),
            "agentspace-result 0 The driver.\r\nagentspace-result 0 The desktop.\r\nagentspace-result 0 The viewer.\r\n"
        );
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
            furnish(folder);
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

    /// A stand-in for each of the ahead command's scripts: it notes its name and its form as it starts and
    /// as it ends, in `log.txt`, and does `$work` between.
    fn ahead_stand_in(dir: &Path, name: &str, work: &str) -> Vec<u8> {
        format!(
            "param([switch]$Install, [switch]$Fetch, [string]$Gpu)\r\n\
             $what = '{name} ' + $(if ($Install) {{ 'install' }} else {{ 'fetch' }}) + $Gpu\r\n\
             $dir = '{dir}'\r\n\
             function Add-Note([string]$Text) {{ foreach ($try in 1..50) {{ try {{ [IO.File]::AppendAllText($dir + '\\log.txt', $Text + \"`n\"); return }} catch {{ Start-Sleep -Milliseconds 100 }} }} }}\r\n\
             function Wait-File([string]$File) {{ foreach ($look in 1..600) {{ if (Test-Path -LiteralPath ($dir + '\\' + $File)) {{ return }}; Start-Sleep -Milliseconds 100 }}; exit 99 }}\r\n\
             Add-Note ($what + ' begins')\r\n\
             {work}\r\n\
             Add-Note ($what + ' ends')\r\n\
             exit 0\r\n",
            dir = plain(dir),
        )
        .into_bytes()
    }

    /// The four stand-ins, each doing `work` of its name.
    fn ahead_stand_ins(dir: &Path, work: impl Fn(&str) -> String) -> Vec<(&'static str, Vec<u8>)> {
        scripts::GPU_AHEAD_SCRIPTS
            .iter()
            .map(|(script, _)| {
                let name = script
                    .trim_start_matches("agentspace-")
                    .trim_end_matches(".ps1");
                (*script, ahead_stand_in(dir, name, &work(name)))
            })
            .collect()
    }

    /// Puts the scripts where the ahead command looks for them.
    fn put(dir: &Path, scripts: &[(&str, Vec<u8>)]) {
        std::fs::create_dir_all(dir.join("agentspace")).unwrap();
        for (name, bytes) in scripts {
            std::fs::write(dir.join("agentspace").join(name), bytes).unwrap();
        }
    }

    /// The mutex that stands for the installs' own in `dir`'s test alone.
    fn ahead_mutex(dir: &Path) -> String {
        format!("s05-{}", dir.file_name().unwrap().to_str().unwrap())
    }

    /// An ahead command's text for the throwaway folder: it waits for `scripts`' own bytes; its clock is of
    /// `seconds`; its mutex and what it takes for an install left behind are this test's own; and its PowerShell 7
    /// is Windows PowerShell's program.
    fn ahead_text(dir: &Path, installs: bool, scripts: &[(&str, Vec<u8>)], seconds: u32) -> String {
        let [(fetch, _), (install, _)] = super::ahead_commands("l4");
        let mut text = if installs { install } else { fetch };
        for ((name, real), (_, stand_in)) in scripts::GPU_AHEAD_SCRIPTS.iter().zip(scripts) {
            let line = scripts::ahead_script(name, real);
            assert_eq!(text.matches(&line).count(), 1);
            text = text.replace(&line, &scripts::ahead_script(name, stand_in));
        }
        let mutex = ahead_mutex(dir);
        for (real, own) in [
            (PROGRAM_DATA, plain(&dir.join("agentspace"))),
            (
                r"C:\Program Files\PowerShell\7\pwsh.exe",
                plain(&powershell()),
            ),
            ("$lateSeconds = 420", format!("$lateSeconds = {seconds}")),
        ] {
            assert!(text.contains(real), "{real}");
            text = text.replace(real, &own);
        }
        text.replace(r"Global\agentspace-gpu-install", &mutex)
            .replace("Name = 'pwsh.exe'", "Name = 'powershell.exe'")
            .replace(
                r"*\agentspace-*.ps1* -Install*",
                &format!("*{mutex}-left.ps1*"),
            )
    }

    /// Runs `text` as Run Command does, from a script file, and gives its stdout.
    fn run_ahead(dir: &Path, text: &str) -> String {
        let said = run_as_agent(dir, "ahead.ps1", text);
        assert_eq!(said.lines().count(), 1, "{said}");
        said
    }

    fn ahead_log(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("log.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The words of an ahead command with each count of seconds as `N`.
    fn without_seconds(said: &str) -> String {
        let mut words: Vec<&str> = said.trim_end().split(' ').collect();
        for n in 1..words.len() {
            if words[n - 1] == "in" && words[n].bytes().all(|b| b.is_ascii_digit()) {
                words[n] = "N";
            }
        }
        words.join(" ")
    }

    /// Each fetch waits for the other, so two in a row would never end. The viewer's waits for the desktop's install,
    /// so the installs do not wait for the fetches. The driver's install waits for the desktop's to end, and
    /// Tailscale's for the driver's to begin, so the driver's goes on beside the three others.
    #[test]
    fn an_ahead_command_fetches_at_the_same_time_and_installs_the_driver_beside_the_others() {
        let dir = scratch("ahead");
        let scripts = ahead_stand_ins(&dir, |name| {
            let more = match name {
                "dcv" => "Wait-File 'desktop-setup-installed'",
                _ => "",
            };
            let first = match name {
                "gpu" => {
                    "[IO.File]::WriteAllText($dir + '\\gpu-installing', ''); Wait-File 'desktop-setup-installed'"
                }
                "tailscale" => "Wait-File 'gpu-installing'",
                _ => "",
            };
            format!(
                "if ($Fetch) {{ [IO.File]::WriteAllText($dir + '\\{name}-fetching', ''); foreach ($one in 'dcv', 'tailscale') {{ Wait-File ($one + '-fetching') }}; {more} }} else {{ {first}; Start-Sleep -Milliseconds 300; [IO.File]::WriteAllText($dir + '\\{name}-installed', '') }}"
            )
        });
        put(&dir, &scripts);
        let alive = dir.join("agentspace").join("alive");
        std::fs::write(&alive, "").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&alive)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let said = run_ahead(&dir, &ahead_text(&dir, true, &scripts, 420));
        assert_eq!(
            without_seconds(&said),
            "agentspace-result 0 fetched: viewer 0 in N s, route 0 in N s; installed: route 0 in N s, viewer 0 in N s, desktop 0 in N s, driver 0 in N s"
        );
        let installs: Vec<String> = ahead_log(&dir)
            .into_iter()
            .filter(|line| line.contains(" install") && !line.starts_with("gpu "))
            .collect();
        assert_eq!(
            installs,
            [
                "tailscale install begins",
                "tailscale install ends",
                "dcv install begins",
                "dcv install ends",
                "desktop-setup install begins",
                "desktop-setup install ends",
            ]
        );
        let log = ahead_log(&dir);
        assert!(log.contains(&"gpu installl4 ends".to_string()));
        assert!(!log.iter().any(|line| line.starts_with("gpu fetch")));
        assert!(
            std::fs::metadata(&alive).unwrap().modified().unwrap()
                > old + std::time::Duration::from_secs(1800)
        );
    }

    /// A code of 3010 is written in a word, a piece that fails stops no other, and the file `alive` is not made.
    #[test]
    fn an_ahead_commands_words_give_each_code_and_it_goes_on_after_a_failure() {
        let dir = scratch("ahead-codes");
        let scripts = ahead_stand_ins(&dir, |name| {
            match name {
                "desktop-setup" => "exit 3010",
                "tailscale" => "Write-Output 'It failed.'; exit 1",
                _ => "",
            }
            .to_string()
        });
        put(&dir, &scripts);
        let said = run_ahead(&dir, &ahead_text(&dir, true, &scripts, 420));
        assert_eq!(
            without_seconds(&said),
            "agentspace-result 0 fetched: viewer 0 in N s, route 1 in N s; installed: route 1 in N s, viewer 0 in N s, desktop restart in N s, driver 0 in N s"
        );
        assert!(!dir.join("agentspace").join("alive").exists());
    }

    /// Tailscale's install ends only once the clock is over, so the two after it are not begun, and the driver's,
    /// which had begun, is waited for to its end.
    #[test]
    fn an_ahead_command_begins_no_install_once_its_clock_is_over() {
        let dir = scratch("ahead-late");
        let scripts = ahead_stand_ins(&dir, |name| {
            match name {
                "tailscale" => "if ($Install) { Start-Sleep -Seconds 32 }",
                "gpu" => "Start-Sleep -Seconds 36",
                _ => "",
            }
            .to_string()
        });
        put(&dir, &scripts);
        let said = run_ahead(&dir, &ahead_text(&dir, true, &scripts, 30));
        assert_eq!(
            without_seconds(&said),
            "agentspace-result 0 fetched: viewer 0 in N s, route 0 in N s; installed: route 0 in N s, viewer late, desktop late, driver 0 in N s"
        );
        let log = ahead_log(&dir);
        assert!(log.contains(&"gpu installl4 ends".to_string()), "{log:?}");
        for never in ["dcv install", "desktop-setup"] {
            assert!(!log.iter().any(|line| line.starts_with(never)), "{log:?}");
        }
    }

    /// The viewer's fetch ends only once this test has had the mutex, which the command so releases before it waits
    /// for the fetches, and after its last install.
    #[test]
    fn an_ahead_command_releases_the_mutex_before_it_waits_for_the_fetches() {
        let dir = scratch("ahead-release");
        let scripts = ahead_stand_ins(&dir, |name| {
            match name {
                "dcv" => "if ($Fetch) { Wait-File 'had' }",
                "gpu" => "[IO.File]::WriteAllText($dir + '\\gpu-installing', '')",
                _ => "",
            }
            .to_string()
        });
        put(&dir, &scripts);
        let text = ahead_text(&dir, true, &scripts, 420);
        let taker = format!(
            r"$gate = New-Object System.Threading.Mutex($false, '{}'); if ($gate.WaitOne(45000)) {{ [IO.File]::AppendAllText('{1}\log.txt', 'had' + [char]10); [IO.File]::WriteAllText('{1}\had', ''); $gate.ReleaseMutex() }}",
            ahead_mutex(&dir),
            plain(&dir)
        );
        let said = std::thread::scope(|scope| {
            let run = scope.spawn(|| run_ahead(&dir, &text));
            // The mutex is the command's by the time that its first install runs.
            for _ in 0..600 {
                if dir.join("gpu-installing").exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let taken = command(&dir)
                .args(["-NoProfile", "-NonInteractive", "-Command", &taker])
                .status()
                .unwrap();
            assert!(taken.success());
            run.join().unwrap()
        });
        assert!(
            said.starts_with("agentspace-result 0 fetched: viewer 0 in "),
            "{said}"
        );
        let log = ahead_log(&dir);
        let at = |line: &str| log.iter().position(|l| l == line).unwrap();
        for before in ["desktop-setup install ends", "gpu installl4 ends"] {
            assert!(at(before) < at("had"), "{log:?}");
        }
        assert!(at("had") < at("dcv fetch ends"), "{log:?}");
    }

    #[test]
    fn an_ahead_command_that_only_fetches_installs_nothing_and_takes_no_mutex() {
        let dir = scratch("ahead-fetch");
        let scripts = ahead_stand_ins(&dir, |_| String::new());
        put(&dir, &scripts);
        let text = ahead_text(&dir, false, &scripts, 420);
        assert!(!text.contains(&ahead_mutex(&dir)));
        assert_eq!(
            without_seconds(&run_ahead(&dir, &text)),
            "agentspace-result 0 fetched: driver 0 in N s, viewer 0 in N s, route 0 in N s"
        );
        assert!(!ahead_log(&dir).iter().any(|line| line.contains("install")));
    }

    /// One script that is not there, or of another version, or half of one, holds all of them back.
    #[test]
    fn an_ahead_command_runs_nothing_until_every_script_is_this_versions() {
        let dir = scratch("ahead-wait");
        let scripts = ahead_stand_ins(&dir, |_| String::new());
        let late = "agentspace-result 1 PowerShell 7 and the scripts of this version were not there within 7 minutes, or another install still ran, so nothing was done.\r\n";
        for (n, installs) in [(0, false), (3, true)] {
            for wrong in [
                None,
                Some(scripts[n].1[..10].to_vec()),
                Some({
                    let mut same_length = scripts[n].1.clone();
                    same_length[0] ^= 1;
                    same_length
                }),
            ] {
                put(&dir, &scripts);
                let path = dir.join("agentspace").join(scripts[n].0);
                match wrong {
                    None => std::fs::remove_file(&path).unwrap(),
                    Some(bytes) => std::fs::write(&path, bytes).unwrap(),
                }
                let text = ahead_text(&dir, installs, &scripts, 4);
                assert_eq!(run_ahead(&dir, &text), late);
                assert!(ahead_log(&dir).is_empty());
            }
        }
        // The last one comes while the command waits.
        let text = ahead_text(&dir, false, &scripts, 120);
        put(&dir, &scripts[1..]);
        let _ = std::fs::remove_file(dir.join("agentspace").join(scripts[0].0));
        let said = std::thread::scope(|scope| {
            let run = scope.spawn(|| run_ahead(&dir, &text));
            std::thread::sleep(std::time::Duration::from_secs(5));
            assert!(ahead_log(&dir).is_empty());
            put(&dir, &scripts[..1]);
            run.join().unwrap()
        });
        assert!(said.starts_with("agentspace-result 0 fetched: "), "{said}");
    }

    /// It does not wait for the mutex, and it waits for an install whose own command is gone.
    #[test]
    fn an_ahead_command_never_installs_beside_another_install() {
        let dir = scratch("ahead-mutex");
        let scripts = ahead_stand_ins(&dir, |_| String::new());
        put(&dir, &scripts);
        let text = ahead_text(&dir, true, &scripts, 4);

        // Holds the mutex until its stdin ends.
        let holder = format!(
            "$gate = New-Object System.Threading.Mutex($false, '{}'); [void]$gate.WaitOne(); [Console]::Out.WriteLine('held'); [void][Console]::In.ReadLine()",
            ahead_mutex(&dir)
        );
        let mut child = command(&dir)
            .args(["-NoProfile", "-NonInteractive", "-Command", &holder])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = [0; 4];
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut first).unwrap();
        let said = run_ahead(&dir, &text);
        drop(child.stdin.take());
        child.wait().unwrap();
        assert_eq!(&first, b"held");
        assert_eq!(
            said,
            "agentspace-result 1 Another install of the GPU setup is running, so nothing was done.\r\n"
        );
        assert!(ahead_log(&dir).is_empty());

        let left = dir.join(format!("{}-left.ps1", ahead_mutex(&dir)));
        std::fs::write(
            &left,
            "[Console]::Out.WriteLine('runs'); [void][Console]::In.ReadLine()\r\n",
        )
        .unwrap();
        let mut child = command(&dir)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(plain(&left))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Read::read_exact(child.stdout.as_mut().unwrap(), &mut first).unwrap();
        let said = run_ahead(&dir, &text);
        drop(child.stdin.take());
        child.wait().unwrap();
        assert_eq!(&first, b"runs");
        assert!(said.starts_with("agentspace-result 1 "), "{said}");
        assert!(ahead_log(&dir).is_empty());

        // Free again, it installs.
        let said = run_ahead(&dir, &ahead_text(&dir, true, &scripts, 420));
        assert!(said.contains("; installed: route 0 in "), "{said}");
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
            let text = housed(&WINDOWS.horizon_command(horizon).unwrap());
            output_of(
                &dir,
                command(&dir)
                    .args(["-NoProfile", "-NonInteractive", "-Command", isolated(&text)])
                    .stdin(Stdio::null()),
            )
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
        assert_eq!(
            names(&folder),
            ["lease-horizon"],
            "no temporary file is left"
        );
    }

    #[test]
    fn the_horizon_command_exits_non_zero_when_its_folder_cannot_be_made() {
        let dir = scratch("horizon-fails");
        let blocker = dir.join("a-file");
        std::fs::write(&blocker, b"x").unwrap();
        let text = housed(&WINDOWS.horizon_command(5).unwrap());
        let output = output_of(
            &dir,
            command(&dir)
                .env(DATA_NAME, plain(&blocker.join("agentspace")))
                .args(["-NoProfile", "-NonInteractive", "-Command", isolated(&text)])
                .stdin(Stdio::null()),
        );
        assert_eq!(code(&output), Some(1));
    }

    /// `line` as cmd.exe runs it, the shell Windows' sshd starts when no `DefaultShell` is set, with an
    /// empty stdin. agentspace's hosts set one, which no test here has.
    fn run_in_cmd(dir: &Path, line: &str) -> Output {
        let mut command = at_throwaway_home(dir, Command::new("cmd"));
        output_of(
            dir,
            command
                .raw_arg(format!("/d /c {line}"))
                .stdin(Stdio::null()),
        )
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// stderr with no line ends, since Windows PowerShell wraps an error record at the console's
    /// width, in the middle of a word too.
    fn unwrapped(output: &Output) -> String {
        stderr(output).replace(['\r', '\n'], "")
    }

    fn assert_no_xml(case: &str, output: &Output) {
        let text = stderr(output);
        assert!(
            !text.contains("CLIXML") && !text.contains("<Objs"),
            "{case}: XML on stderr: {text}"
        );
    }

    /// Asserts that stderr is one plain line alone, which starts with `start` and a reason.
    fn assert_one_line(output: &Output, start: &str) {
        let text = stderr(output);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1, "{text}");
        assert!(
            lines[0]
                .strip_prefix(start)
                .is_some_and(|why| !why.is_empty()),
            "{text}"
        );
        assert_no_xml(start, output);
        assert!(!output.stderr.contains(&0x1b), "a colour code: {text}");
    }

    /// #0556: a step that succeeds writes nothing to stderr, a progress record included.
    fn assert_silent_success(output: &Output) {
        assert_eq!(code(output), Some(0), "{}", stderr(output));
        assert_eq!(stderr(output), "");
    }

    /// #0556: the control of the case below. Under 5.1 an error that nothing takes is XML, with
    /// progress off too.
    #[test]
    fn without_the_header_a_throw_is_xml_under_windows_powershell() {
        let dir = scratch("no-header");
        let script = "$ProgressPreference = 'SilentlyContinue'\nthrow 'thrownword'\n";
        let output = run_in_cmd(&dir, &WINDOWS.remote_command(script).unwrap());
        assert_eq!(code(&output), Some(1));
        assert!(
            stderr(&output).contains("CLIXML"),
            "the control wrote no CLIXML, so the header's cases show nothing: {}",
            stderr(&output)
        );
    }

    /// #0556: whatever ends a script for 5.1, the header's trap makes it one plain line and exit 1.
    #[test]
    fn the_header_makes_every_end_one_plain_line_under_windows_powershell() {
        let dir = scratch("header");
        for (case, body, start, holds) in [
            (
                "a throw",
                "throw 'thrownword'\n".to_string(),
                "Testing failed: ",
                "thrownword",
            ),
            (
                "a program that is not there",
                "& 'C:\\no-such-folder\\no-such.exe'\n".to_string(),
                "Testing failed: ",
                "no-such.exe",
            ),
            (
                "a cmdlet that fails",
                "Get-Item -LiteralPath (Join-Path $HOME 'no-such-item')\n".to_string(),
                "Testing failed: ",
                "no-such-item",
            ),
            (
                "a rethrow out of a catch with a finally",
                "try { throw 'rethrownword' } catch { throw } \
                 finally { [Console]::Out.WriteLine('finally ran') }\n"
                    .to_string(),
                "Testing failed: ",
                "rethrownword",
            ),
            (
                "a message of two lines",
                "throw ('first' + [char]13 + [char]10 + 'second')\n".to_string(),
                "Testing failed: ",
                "first second",
            ),
        ] {
            let script = format!("{}{body}exit 0\n", scripts::plain_errors("Testing"));
            let output = run_in_cmd(&dir, &line_for(&script));
            assert_eq!(code(&output), Some(1), "{case}: {}", stderr(&output));
            assert_one_line(&output, start);
            assert!(
                stderr(&output).contains(holds),
                "{case}: {}",
                stderr(&output)
            );
            let ran_finally = stdout(&output).contains("finally ran");
            assert_eq!(ran_finally, case.ends_with("finally"), "{case}");
        }
        let quoted = format!(
            "{}throw 'x'\n",
            scripts::plain_errors("Reading a step's thing")
        );
        let output = run_in_cmd(&dir, &WINDOWS.remote_command(&quoted).unwrap());
        assert_eq!(
            stderr(&output).trim_end(),
            "Reading a step's thing failed: x"
        );
    }

    /// #0556: under PowerShell 7, with the flag and the proof script's two first lines, an error is
    /// text with no colour code.
    #[test]
    fn an_error_under_pwsh_is_text_with_no_colour_code() {
        let dir = scratch("pwsh-text");
        let first_two: String = scripts::DESKTOP_PROOF
            .split_inclusive('\n')
            .take(2)
            .collect();
        for (body, status, word) in [
            ("throw 'thrownword'\n", 1, "thrownword"),
            ("Write-Error 'errorword'\nexit 0\n", 0, "errorword"),
        ] {
            let script = format!("{first_two}{body}");
            let line = encoded::remote_command_in_pwsh(&script).unwrap();
            let output = run_in_cmd(&dir, &line);
            assert_eq!(code(&output), Some(status), "{body}: {}", stderr(&output));
            assert!(
                stderr(&output).contains(word),
                "{body}: {}",
                stderr(&output)
            );
            assert_no_xml(body, &output);
            assert!(!output.stderr.contains(&0x1b), "{body}: a colour code");
        }
    }

    /// #0556: a program that a step cannot start is that step's own line, and the bootstrap's copy
    /// is removed all the same.
    #[test]
    fn a_step_whose_program_cannot_be_started_says_so_in_one_line() {
        let dir = scratch("no-program");
        let windows_powershell =
            r#""$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe""#;
        let missing = "(Join-Path $HOME 'no-such.exe')";
        let copy = dir.join("home").join(BOOTSTRAP_COPY);
        std::fs::write(&copy, "exit 0\n").unwrap();

        let without = |script: String, program: &str| {
            let changed = script.replace(program, missing);
            assert_ne!(changed, script, "the script does not name {program}");
            changed
        };
        let folder = dir.join("agentspace");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("agentspace-disk.ps1"), "exit 0\n").unwrap();
        let disk = scripts::disk(DiskStep::Release {
            volume: super::VOLUME,
            name: "D",
            discard_work: false,
        })
        .unwrap();

        for (script, start) in [
            (
                without(scripts::bootstrap_run(), windows_powershell),
                "Starting the bootstrap failed: ",
            ),
            (
                without(scripts::install(), windows_powershell),
                "Starting the install failed: ",
            ),
            (
                without(disk, r"'C:\Program Files\PowerShell\7\pwsh.exe'"),
                "Starting the disk step failed: ",
            ),
        ] {
            let output = run_at_home(&dir, &script, b"");
            assert_eq!(code(&output), Some(1), "{start}: {}", stderr(&output));
            assert_one_line(&output, start);
        }
        assert!(!copy.exists(), "the copy is removed");
    }

    /// #0556: a program a step runs MAY write to stderr and succeed; the header's preference, which
    /// ends the script at a cmdlet's error, MUST NOT take that line for one.
    #[test]
    fn a_line_on_stderr_from_a_program_that_succeeds_fails_no_step() {
        let dir = scratch("stderr-success");
        let words = "[Console]::Error.WriteLine('plainword')\nexit 0\n";

        let copy = dir.join("home").join(BOOTSTRAP_COPY);
        std::fs::write(&copy, words).unwrap();
        let bootstrapped = run_at_home(&dir, &scripts::bootstrap_run(), b"");

        let staging = dir.join("home").join(STAGING);
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("install.ps1"), words).unwrap();
        let installed = run_at_home(&dir, &scripts::install(), b"");

        for output in [bootstrapped, installed] {
            assert_eq!(code(&output), Some(0), "{}", stderr(&output));
            assert_eq!(stderr(&output).trim_end(), "plainword");
        }
        assert!(!copy.exists() && !staging.exists());
    }

    /// #0556: a certificate that cannot be read, from a port that takes the connection and drops
    /// it, is rethrown out of the script's `catch` to the header's trap.
    #[test]
    fn the_certificate_script_says_in_one_line_why_it_could_not_read_one() {
        let dir = scratch("certificate");
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        std::thread::spawn(move || drop(listener.accept()));
        let script = scripts::desktop_certificate(Ipv4Addr::LOCALHOST).replace("8443", &port);
        let output = run_at_home(&dir, &script, b"");
        assert_eq!(code(&output), Some(1), "{}", stderr(&output));
        assert_one_line(&output, "Reading the desktop's certificate failed: ");
    }

    /// #0556: a failed install's own words reach stderr as text, through the child's `-File` and
    /// this step's encoded form, and the step adds no line of its own.
    #[test]
    fn a_failed_installs_own_words_reach_stderr_as_text() {
        let dir = scratch("install-words");
        let staging = dir.join("home").join(STAGING);
        std::fs::create_dir_all(&staging).unwrap();
        for (script, status, words) in [
            (
                "[Console]::Error.WriteLine('install.ps1: plainword')\n\
                 Write-Error 'errorword'\nexit 3\n",
                3,
                ["install.ps1: plainword", "errorword"].as_slice(),
            ),
            ("throw 'thrownword'\n", 1, ["thrownword"].as_slice()),
        ] {
            std::fs::write(staging.join("install.ps1"), script).unwrap();
            let output = run_at_home(&dir, &scripts::install(), b"");
            assert_eq!(code(&output), Some(status), "{script}");
            for word in words {
                assert!(unwrapped(&output).contains(word), "{}", stderr(&output));
            }
            assert_no_xml(script, &output);
            assert!(!stderr(&output).contains("The install succeeded"));
            assert!(staging.exists(), "kept after a failed install");
        }
    }

    /// `path` held open with no sharing at all, or with reading alone, so that it cannot be removed.
    fn hold(path: &Path, share: u32) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(path)
            .unwrap()
    }

    /// Windows' `FILE_SHARE_READ`.
    const SHARE_READ: u32 = 1;

    /// #0556: a staging folder that cannot be removed is one line that says why, before the copy
    /// (row 1) and after an install that succeeded (row 4).
    #[test]
    fn a_staging_folder_that_cannot_be_removed_says_why_in_one_line() {
        let dir = scratch("staging-held");
        let staging = dir.join("home").join(STAGING);
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("heldfile"), b"x").unwrap();
        let held = hold(&staging.join("heldfile"), 0);
        let cleared = run_at_home(&dir, &scripts::clear_staging(), b"");
        // Written after the clear, which removes all it can.
        std::fs::write(staging.join("install.ps1"), "exit 0\n").unwrap();
        let installed = run_at_home(&dir, &scripts::install(), b"");
        drop(held);
        for (output, start) in [
            (&cleared, "Removing the old staging folder failed: "),
            (
                &installed,
                "The install succeeded, but its staging folder could not be removed: ",
            ),
        ] {
            assert_eq!(code(output), Some(1), "{start}");
            assert_one_line(output, start);
            assert!(stderr(output).contains("heldfile"), "{}", stderr(output));
        }
        assert!(staging.join("heldfile").exists());
    }

    /// #0556: a `.claude` folder that cannot be made is one line that says why.
    #[test]
    fn the_claude_folder_step_says_why_it_failed() {
        let dir = scratch("claude-file");
        std::fs::write(dir.join("home").join(".claude"), b"x").unwrap();
        let output = run_at_home(&dir, &scripts::make_claude_folder(), b"");
        assert_eq!(code(&output), Some(1));
        assert_one_line(&output, "Making the .claude folder failed: ");
        let text = stderr(&output);
        let why = text.split_once(" failed: ").unwrap().1;
        assert!(why.contains(".claude"), "{text}");
    }

    /// #0556: the localswim CLI installed, and its staged copy held so that it cannot be removed.
    #[test]
    fn the_localswim_step_says_that_its_staged_copy_could_not_be_removed() {
        let dir = scratch("localswim-held");
        let folder = dir.join("agentspace").join("localswim");
        let script = scripts::install_localswim();
        let staged = dir
            .join("home")
            .join(WINDOWS.sync_plan().unwrap().localswim_staging);
        std::fs::write(&staged, b"new").unwrap();
        let held = hold(&staged, SHARE_READ);
        let output = run_at_home(&dir, &script, b"");
        drop(held);
        assert_eq!(code(&output), Some(1));
        assert_one_line(
            &output,
            "The localswim CLI was installed, but its staged copy could not be removed: ",
        );
        assert_eq!(std::fs::read(folder.join("localswim.exe")).unwrap(), b"new");
        assert!(staged.exists());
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
            name: "D",
            gib: 32,
        })
        .unwrap();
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
        assert_silent_success(&run_at_home(&dir, &scripts::clear_staging(), b""));
        assert!(!staging.exists());
        assert_silent_success(&run_at_home(&dir, &scripts::clear_staging(), b""));
    }

    #[test]
    fn the_claude_folder_step_makes_the_folder_and_keeps_one_already_there() {
        let dir = scratch("claude");
        let folder = dir.join("home").join(".claude");
        assert_silent_success(&run_at_home(&dir, &scripts::make_claude_folder(), b""));
        assert!(folder.is_dir());
        std::fs::write(folder.join("keep"), b"x").unwrap();
        assert_silent_success(&run_at_home(&dir, &scripts::make_claude_folder(), b""));
        assert!(folder.join("keep").exists());
    }

    #[test]
    fn the_localswim_step_moves_the_old_copy_aside_installs_and_removes_the_staged_one() {
        let dir = scratch("localswim");
        let folder = dir.join("agentspace").join("localswim");
        let script = scripts::install_localswim();
        let staged = dir
            .join("home")
            .join(WINDOWS.sync_plan().unwrap().localswim_staging);
        std::fs::write(&staged, b"new").unwrap();
        let first = run_at_home(&dir, &script, b"");
        assert_eq!(code(&first), Some(0));
        assert_eq!(stderr(&first), "");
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

        // No staged copy: the install fails, says why, and the installed copy is put back.
        let failed = run_at_home(&dir, &script, b"");
        assert_eq!(code(&failed), Some(1));
        assert_one_line(&failed, "Installing the localswim CLI failed: ");
        assert!(
            stderr(&failed).contains(".agentspace-localswim.exe"),
            "{}",
            stderr(&failed)
        );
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

    /// Whether the run was accepted with the hash of `sent`, wrote nothing to stderr and showed no part
    /// of a token. A failure names the case alone.
    fn assert_accepted(case: &str, output: &Output, sent: &str) {
        assert_eq!(code(output), Some(0), "{case}: the exit code");
        let want = format!("{}  -", sha256_hex(sent.as_bytes()));
        assert!(
            stdout(output).lines().eq([want.as_str()]),
            "{case}: stdout is not the hash line alone"
        );
        assert!(output.stderr.is_empty(), "{case}: stderr is not empty");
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
        let output = output_of(
            dir,
            command(dir)
                .args(["-NoProfile", "-NonInteractive", "-Command", &check])
                .stdin(Stdio::null()),
        );
        stdout(&output)
    }

    /// The two rules of `bot.env` and its folder, and the three of `hosts.yml` and its folder.
    const TWO_RULES: &str = "True 2 2 2 0";
    const THREE_RULES: &str = "True 3 3 3 0";

    fn files_beside(path: &Path) -> Vec<String> {
        names(path.parent().unwrap())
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

    /// The push with `zone`, its setter replaced by `stand_in` so no test can change the laptop's
    /// time zone ([`isolated`] refuses any script that still holds `Set-TimeZone`), and how long
    /// the one run took.
    fn push_with_setter(dir: &Path, zone: &str, stand_in: &str) -> (Output, std::time::Duration) {
        let script = WINDOWS
            .push_script(zone)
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
        // The longest zone too, whose script leaves the line the least room.
        for zone in [SAMPLE_ZONE, &super::longest_zone()] {
            let (output, _) = push_with_setter(&dir, zone, "$null = $n");
            assert_eq!(code(&output), Some(0), "{zone}");
            let printed = stdout(&output);
            assert!(hash_then(&printed, &format!("zone {zone}")), "{printed}");
            assert!(!printed.contains("zone-failed"));
        }
    }

    #[test]
    fn the_push_answers_zone_failed_and_exits_zero_when_the_setter_fails() {
        let dir = scratch("push-zone-failed");
        let (output, _) = push_with_setter(&dir, SAMPLE_ZONE, "Write-Error x");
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
        let (output, took) =
            push_with_setter(&dir, SAMPLE_ZONE, "[Threading.Thread]::Sleep(60000)");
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
