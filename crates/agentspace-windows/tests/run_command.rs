//! D255 H6. Run Command supplies the outer shell. Both engines see the
//! same fixtures and have one exact expected exit, pair of streams and set of files.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

#![cfg(windows)]

mod common;

use common::platform;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const SEVEN: &str = r"C:\Program Files\PowerShell\7\pwsh.exe";
const DATA: &str = r"C:\ProgramData\agentspace";
const PARTS: [&str; 4] = [
    "agentspace-gpu.ps1",
    "agentspace-desktop-setup.ps1",
    "agentspace-dcv.ps1",
    "agentspace-tailscale.ps1",
];

// The real wrapper starts its own PowerShell 7, collects the last line and
// handles the child's 3010 without ever returning it to the agent.
const PART: &str = r"param([switch]$Check, [switch]$Install, [switch]$Fetch, [string]$Gpu)
$name = [IO.Path]::GetFileNameWithoutExtension($PSCommandPath)
if ($Gpu) { $name += ' ' + $Gpu }
if ($Fetch) { exit 0 }
if ($Check) {
    $bytes = [Text.Encoding]::UTF8.GetBytes('Missing ' + $name + ' ' + [char]233)
    [Console]::OpenStandardError().Write($bytes, 0, $bytes.Length)
    exit 10
}
if ($Install) { Write-Output 'First'; Write-Output ('Installed ' + $name); exit 3010 }
exit 1
";

// A volatile key lives for one simulated boot. The stand-in key uses
// a file and its handle for CreateSubKey, Close and the read-back.
const ROOT: &str = r"[Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine, [Microsoft.Win32.RegistryView]::Registry64)";
const TEST_ROOT: &str = r"[pscustomobject]@{}
$root | Add-Member ScriptMethod CreateSubKey { [IO.File]::Create('state\mark') }
$root | Add-Member ScriptMethod OpenSubKey { if ([IO.File]::Exists('state\mark')) { return $true } }";
const RESTART: &str = r"& ($env:SystemRoot + '\System32\shutdown.exe')";
const RECORD: &str = r"& { [IO.File]::WriteAllText('state\request', ($args -join ' ')) }";
const PROBE: &str =
    r#"Get-CimInstance -ClassName Win32_Process -Filter "Name = 'pwsh.exe'" -ErrorAction Stop"#;

fn isolate(command: &str) -> String {
    let mut text = command
        .replace(ROOT, TEST_ROOT)
        .replace(RESTART, RECORD)
        .replace(PROBE, "@()")
        .replace(
            r"New-Object System.Threading.Mutex($false, 'Global\agentspace-gpu-install')",
            "[System.Threading.Mutex]::new()",
        )
        .replace(
            r"($env:SystemRoot + '\System32\cmd.exe')",
            "$env:ComSpec -WorkingDirectory $PWD.Path",
        )
        .replace(r"C:\ProgramData\agentspace\alive", r".\state\alive")
        .replace(r"C:\ProgramData\agentspace\", r".\scripts\")
        .replace(DATA, r".\state");

    if text.contains("function Test-AheadScripts") {
        // The check of the length and digest runs on the stand-ins. The elapsed
        // time shown in each piece's line comes from a fixed pair of times.
        let hash: String = Sha256::digest(PART.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        for file in PARTS {
            let entry = text
                .lines()
                .find(|line| line.starts_with(&format!("'{file} ")))
                .unwrap();
            text = text.replace(
                entry.trim_end_matches(','),
                &format!("'{file} {} {hash}'", PART.len()),
            );
        }
        text = text
            .replace("$lateSeconds = 420", "$lateSeconds = 20")
            .replace(
                "$Piece.Child.ExitTime - $Piece.Child.StartTime",
                "[TimeSpan]::FromSeconds(2)",
            );
    }

    // Check the resulting text before writing or running it, including when a
    // future edit spells a system action differently and a replacement misses.
    let rest = text.replace(SEVEN, "").to_ascii_lowercase();
    for risk in [
        "programdata",
        "commonapplicationdata",
        "getfolderpath",
        r":\",
        ":/",
        "systemroot",
        "system32",
        "shutdown",
        "restart-computer",
        "stop-computer",
        "registrykey]::",
        "localmachine",
        "hklm",
        "registry:",
        "global\\",
        "ciminstance",
        "wmiobject",
        "win32_process",
        "get-process",
        "service",
    ] {
        assert!(!rest.contains(risk), "Unisolated command refused ({risk})");
    }
    text
}

#[test]
#[should_panic(expected = "Unisolated command refused")]
fn a_restart_spelled_another_way_is_refused_before_it_runs() {
    let restart = platform().gpu_setup("l4").unwrap().restart_command;
    assert!(restart.contains(RESTART));
    let _ = isolate(&restart.replace(RESTART, "Restart-Computer"));
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shell(engine: &Path, dir: &Path) -> Command {
    let home = dir.join("home");
    let mut command = Command::new(engine);
    command
        .current_dir(dir)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .stdin(Stdio::null())
        .env("PSExecutionPolicyPreference", "Bypass")
        .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
        .env("POWERSHELL_UPDATECHECK", "Off")
        .env("USERPROFILE", &home)
        .env("HOME", &home)
        .env("APPDATA", home.join(r"AppData\Roaming"))
        .env("LOCALAPPDATA", home.join(r"AppData\Local"))
        .env("AGENTSPACE_PATCH_STATE", dir.join("state"))
        .env("AGENTSPACE_PATCH_FACTS", dir.join("state/facts.json"))
        .env("AGENTSPACE_STATE_DIR", home.join(".agentspace"))
        .env("AGENTSPACE_SSH_DIR", home.join(".ssh"))
        .env("AWS_CONFIG_FILE", home.join(r".aws\config"))
        .env(
            "AWS_SHARED_CREDENTIALS_FILE",
            home.join(r".aws\credentials"),
        )
        .env("AWS_EC2_METADATA_DISABLED", "true")
        .env("ProgramData", home.join("pd"))
        .env("TMP", dir.join("tmp"))
        .env("TEMP", dir.join("tmp"))
        .env("ComSpec", system().join("cmd.exe"));
    command
}

fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}

type Files = BTreeMap<String, Vec<u8>>;

fn files(entries: &[(&str, &str)]) -> Files {
    entries
        .iter()
        .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
        .collect()
}

fn compare(
    name: &str,
    command: &str,
    before: Option<&[(&str, &str)]>,
    after: &[(&str, &str)],
    code: i32,
    stdout: &str,
    stderr: &str,
) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let text = isolate(command);
    let legacy = system().join(r"WindowsPowerShell\v1.0\powershell.exe");
    for (version, engine) in [(5, legacy.as_path()), (7, Path::new(SEVEN))] {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(base).unwrap();
        let dir = base.join(format!(
            "command-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // cmd expands percent names even within the quoted TEMP paths.
        assert!(dir.is_absolute() && !dir.to_string_lossy().contains(['%', '!']));
        fs::create_dir(&dir).unwrap();
        let _scratch = Scratch(dir.clone());
        for folder in [
            "scripts",
            "tmp",
            r"home\AppData\Local",
            r"home\AppData\Roaming",
            r"home\pd",
        ] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        // None starts with the directory itself missing.
        if let Some(entries) = before {
            fs::create_dir(dir.join("state")).unwrap();
            for (file, contents) in entries {
                fs::write(dir.join("state").join(file), contents).unwrap();
            }
        }
        let scripts = dir.join("scripts");
        for file in PARTS {
            fs::write(scripts.join(file), PART).unwrap();
        }
        fs::write(
            scripts.join("agentspace-patch-check.ps1"),
            include_bytes!("../../../box/windows/agentspace-patch-check.ps1"),
        )
        .unwrap();
        let program = scripts.join("wrapper.ps1");
        fs::write(
            &program,
            format!("if ($PSVersionTable.PSVersion.Major -ne {version}) {{ exit 99 }}\n{text}"),
        )
        .unwrap();
        let checker =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-alias-names.ps1");
        let checked = shell(Path::new(SEVEN), &dir)
            .arg(checker)
            .arg(&scripts)
            .output()
            .unwrap();
        assert!(checked.status.success(), "Alias check failed for {name}");

        let output = shell(engine, &dir).arg(program).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(code),
            "Exit for {name} under {version}"
        );
        assert!(
            output.stderr == stderr.as_bytes(),
            "Unexpected stderr for {name} under {version}"
        );
        assert!(
            output.stdout == stdout.as_bytes(),
            "Wrong line for {name} under {version}"
        );
        let actual: Files = fs::read_dir(dir.join("state"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let file = entry.file_name().into_string().unwrap();
                (file, fs::read(entry.path()).unwrap())
            })
            .collect();
        assert!(
            actual == files(after),
            "Wrong files for {name} under {version}"
        );
    }
}

#[test]
fn horizon_matches_in_both_shells() {
    let command = platform().horizon_command(1_795_000_123).unwrap();
    let expected = [("lease-horizon", "1795000123\n")];
    compare("Create", &command, None, &expected, 0, "", "");
    compare(
        "Replace",
        &command,
        Some(&[("lease-horizon", "old")]),
        &expected,
        0,
        "",
        "",
    );
    compare(
        "Maximum",
        &platform().horizon_command(u64::MAX).unwrap(),
        Some(&[]),
        &[("lease-horizon", "18446744073709551615\n")],
        0,
        "",
        "",
    );
    // A file where the command needs a directory makes the first write fail.
    let blocked = [("blocked", "unchanged")];
    compare(
        "Blocked",
        &command.replace(DATA, r".\state\blocked"),
        Some(&blocked),
        &blocked,
        1,
        "",
        "",
    );
}

#[test]
fn patch_check_matches_in_both_shells() {
    // The shipped script reads the task from its test seam. An unreadable
    // task is still pending, with a diagnostic on the other stream.
    let command = platform().patch_check_command().unwrap();
    for (state, diagnostic) in [
        ("running", ""),
        (
            "unreadable",
            "agentspace-patch-check: the patch task could not be read\r\n",
        ),
    ] {
        let facts = format!(
            r#"{{"boot":1,"task_state":"{state}","task_last_run":null,"task_last_result":null}}"#
        );
        let entries = [("facts.json", facts.as_str())];
        compare(
            state,
            &command,
            Some(&entries),
            &entries,
            0,
            "pending\r\n",
            diagnostic,
        );
    }
}

#[test]
fn gpu_checks_and_installs_match_in_both_shells() {
    let gpu = platform().gpu_setup("l40s").unwrap();
    let mut look = String::new();
    assert_eq!(gpu.parts.len(), 3);
    for (part, script) in gpu.parts.iter().zip([
        "agentspace-gpu l40s",
        "agentspace-desktop-setup",
        "agentspace-dcv",
    ]) {
        let check = format!("agentspace-result 10 Missing {script} ?\r\n");
        let install = format!("agentspace-result 3010 Installed {script}\r\n");
        compare(
            part.name,
            &part.check_command,
            Some(&[]),
            &[],
            0,
            &check,
            "",
        );
        compare(
            part.name,
            &part.install_command,
            Some(&[]),
            &[("alive", "")],
            0,
            &install,
            "",
        );
        look.push_str(&check);
    }
    compare("Look", &gpu.look_command, Some(&[]), &[], 0, &look, "");
    compare(
        "Fetch",
        &gpu.ahead_fetch_command,
        Some(&[]),
        &[],
        0,
        "agentspace-result 0 fetched: driver 0 in 2 s, viewer 0 in 2 s, route 0 in 2 s\r\n",
        "",
    );
    compare(
        "Install",
        &gpu.ahead_install_command,
        Some(&[]),
        &[],
        0,
        "agentspace-result 0 fetched: viewer 0 in 2 s, route 0 in 2 s; installed: route restart in 2 s, viewer restart in 2 s, desktop restart in 2 s, driver restart in 2 s\r\n",
        "",
    );
}

#[test]
fn gpu_boot_mark_and_restart_match_in_both_shells() {
    let gpu = platform().gpu_setup("l4").unwrap();
    let marked = [("mark", "")];
    compare(
        "Mark",
        &gpu.mark_command,
        Some(&[]),
        &marked,
        0,
        "marked\r\n",
        "",
    );
    compare(
        "Before restart",
        &gpu.boot_command,
        Some(&marked),
        &marked,
        0,
        "same-boot\r\n",
        "",
    );
    compare(
        "Restart",
        &gpu.restart_command,
        Some(&marked),
        &[("mark", ""), ("request", "/r /t 1")],
        0,
        "",
        "",
    );
    compare(
        "After restart",
        &gpu.boot_command,
        Some(&[]),
        &[],
        0,
        "restarted\r\n",
        "",
    );
    compare(
        "Do not restart again",
        &gpu.restart_command,
        Some(&[]),
        &[],
        0,
        "",
        "",
    );
}
