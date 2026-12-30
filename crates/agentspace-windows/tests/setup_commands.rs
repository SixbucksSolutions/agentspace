//! What the two remote commands of the set-up do (docs/operator.md, The set-up over two connections; D244 B3;
//! #0652): each script, as it is sent, run in a throwaway home.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **On Windows** the set-up door runs under Windows PowerShell 5.1 with Windows' own
//!   `tar.exe`. The localswim command runs under PowerShell 7 at its installed path.
//! - **On Linux** it runs under `pwsh`, with Linux's `tar` and with the local path of the PowerShell 7 that
//!   runs `setup.ps1`. That shows the script's own steps and none of what is 5.1's, .NET Framework's or Windows'.
//!   With no `pwsh` on `PATH` each case says that it was skipped.
//! - The home and the localswim folder are named by variables, so nothing here reaches a real one.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use common::{PREFIX, SETUP_PREFIX, platform, script_of, setup_script_of};
use sha2::{Digest, Sha256};

const STAMP: &str = "k7m2p9x4q1";

/// A stand-in for setup.ps1: it leaves its folder's names beside the folder, writes to both streams, and exits 4.
const STAND_IN: &str = "if ($PSVersionTable.PSVersion.Major -ne 7 -or $args.Count -ne 2 -or $args[0] -cne '-DoorSeconds' -or $args[1] -cnotmatch '^[0-9]+$') { exit 8 }\n\
if (-not [IO.File]::Exists($PSScriptRoot + '.checked')) { exit 9 }\n\
$names = [IO.Directory]::GetFiles($PSScriptRoot) | ForEach-Object { [IO.Path]::GetFileName($_) } | Sort-Object\n\
[IO.File]::WriteAllText($PSScriptRoot + '.ran', ($names -join ' '))\n\
[Console]::Error.WriteLine('plainword')\n\
[Console]::Out.Write(\"agentspace-setup: lost`n\")\n\
exit 4\n";

fn setup_shell() -> Option<PathBuf> {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot");
        return Some(PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|folder| folder.join("pwsh"))
        .find(|program| program.is_file())
}

fn tar() -> &'static str {
    if cfg!(windows) {
        r"C:\Windows\System32\tar.exe"
    } else {
        "/usr/bin/tar"
    }
}

/// A throwaway folder with a home, the localswim folder's place and a working folder, removed at the end.
struct Home {
    dir: PathBuf,
    shell: PathBuf,
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Home {
    /// `None`, said on stderr, when there is no shell to run a script with.
    fn new(name: &str) -> Option<Home> {
        let Some(shell) = setup_shell() else {
            eprintln!("Skipped: no pwsh is on PATH");
            return None;
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["home/AppData/Local", "work", "archive"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        Some(Home { dir, shell })
    }

    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    fn copy(&self) -> PathBuf {
        self.home().join(format!(".agentspace-setup-{STAMP}.tgz"))
    }

    fn folder(&self) -> PathBuf {
        self.home().join(format!(".agentspace-setup-{STAMP}"))
    }

    fn zipped(&self) -> PathBuf {
        self.home()
            .join(format!(".agentspace-localswim-{STAMP}.gz"))
    }

    fn cli(&self) -> PathBuf {
        self.dir.join("localswim").join("localswim.exe")
    }

    /// The remote command `line`, its places moved into this home, run with an empty stdin.
    fn run(&self, line: &str, moved: &[(&str, &str)]) -> Output {
        let setup = line.starts_with(SETUP_PREFIX);
        let mut script = if setup {
            setup_script_of(line)
        } else {
            script_of(line)
        };
        let own = [
            ("$HOME", "$env:AS_HOME"),
            (r"'C:\ProgramData\agentspace\localswim'", "$env:AS_DATA"),
        ];
        for (from, to) in own.iter().chain(moved) {
            script = script.replace(from, to);
        }
        if !cfg!(windows) {
            script = script
                .replace(r"C:\Windows\System32\tar.exe", tar())
                .replace(
                    r"'C:\Program Files\PowerShell\7\pwsh.exe'",
                    &format!("'{}'", self.shell.display()),
                );
        }
        let folded = script.to_lowercase();
        for real in ["programdata", "$home"] {
            assert!(!folded.contains(real), "the script still names {real}");
        }
        let encoded = platform().remote_command(&script).unwrap();
        let payload = encoded
            .strip_prefix(PREFIX)
            .expect("The PowerShell 7 command");
        let prefix = if cfg!(windows) && setup {
            SETUP_PREFIX
        } else {
            PREFIX
        };
        let (program, arguments) = prefix
            .split_once(' ')
            .expect("The encoded command's arguments");
        let shell = if cfg!(windows) && !setup {
            Path::new(program)
        } else {
            &self.shell
        };
        let home = self.home();
        Command::new(shell)
            .args(arguments.split_whitespace())
            .arg(payload)
            .current_dir(self.dir.join("work"))
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("LOCALAPPDATA", home.join("AppData/Local"))
            .env("APPDATA", &home)
            .env("AS_HOME", &home)
            .env("AS_DATA", self.dir.join("localswim"))
            .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn set_up(&self) -> Output {
        self.run(&platform().host_setup(STAMP).unwrap().run_command, &[])
    }

    fn send_cli(&self) -> Output {
        self.send_cli_as(STAMP)
    }

    /// [`Home::send_cli`] over a connection of its own, whose stamp is `stamp`.
    fn send_cli_as(&self, stamp: &str) -> Output {
        let copy = self
            .home()
            .join(format!(".agentspace-localswim-{stamp}.gz"));
        if copy != self.zipped() {
            std::fs::rename(self.zipped(), copy).unwrap();
        }
        let setup = platform().host_setup(stamp).unwrap();
        self.run(&setup.localswim_command, &[])
    }

    /// Puts the copy of an archive of `files` in the home, with `manifest` as its first entry.
    fn pack(&self, manifest: Option<&str>, files: &[(&str, &str)]) {
        let from = self.dir.join("archive");
        std::fs::remove_dir_all(&from).unwrap();
        std::fs::create_dir_all(&from).unwrap();
        let mut names = Vec::new();
        for (name, text) in manifest
            .map(|text| ("manifest.json", text))
            .iter()
            .chain(files)
        {
            let path = from.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
            names.push(*name);
        }
        let packed = Command::new(tar())
            .arg("-czf")
            .arg(self.copy())
            .arg("-C")
            .arg(&from)
            .args(names)
            .status()
            .unwrap();
        assert!(packed.success());
    }

    /// The home's own names that a connection makes.
    fn left(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.home())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with(".agentspace-"))
            .collect();
        names.sort();
        names
    }

    fn cli_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.cli().parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn sha256(content: &str) -> String {
    Sha256::digest(content.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The manifest's text for these files, as `archive.rs` writes it.
fn manifest(files: &[(&str, &str)]) -> String {
    let lines: Vec<String> = files
        .iter()
        .map(|(name, content)| format!(r#"{{"path":"{name}","sha256":"{}"}}"#, sha256(content)))
        .collect();
    format!("{{\"format\":1,\"entries\":[\n{}\n]}}\n", lines.join(",\n"))
}

/// Files of an archive, each its path and its text.
type Files = Vec<(&'static str, &'static str)>;

// A successful door marks its run outside the archive. Stray success-stream output MUST
// never be mistaken for a line from the worker.
const DOOR: &str = "if ($args.Count -ne 1 -or $args[0] -cne '-Now') { throw 'wrong form' }\n\
[IO.File]::WriteAllText($PSScriptRoot + '.checked', '')\n\
'stray output'\n";

const FILES: [(&str, &str); 5] = [
    ("steps", "rules\n"),
    ("setup.ps1", STAND_IN),
    ("CLAUDE.md", "rules\n"),
    ("powershell-7.ps1", DOOR),
    ("agentspace_ca.pub", "a key\n"),
];

/// A whole archive: every file is there for setup.ps1, whose exit code and streams are the connection's; the copy is
/// gone and the folder stays, since it is setup.ps1's.
#[test]
fn a_whole_archive_is_unpacked_and_its_setup_ps1_run() {
    let Some(home) = Home::new("whole") else {
        return;
    };
    // A file in a folder of the archive is found by its path.
    let mut files = FILES.to_vec();
    files.push(("deeper/one.txt", "one"));
    home.pack(Some(&manifest(&files)), &files);
    let output = home.set_up();
    assert_eq!(output.status.code(), Some(4), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "agentspace-setup: lost\n");
    assert_eq!(text(&output.stderr).trim_end(), "plainword");
    let folder = home.folder();
    let ran = std::fs::read_to_string(folder.with_extension("ran")).unwrap();
    assert_eq!(
        ran.to_lowercase(),
        "agentspace_ca.pub claude.md manifest.json powershell-7.ps1 setup.ps1 steps"
    );
    assert!(folder.join("deeper").join("one.txt").is_file());
    assert!(!home.copy().exists());
}

/// Whatever is wrong with an archive is one line and exit 1, nothing of it is run, and nothing of it is left.
/// (plants w-hash, w-extra, w-missing, w-form, w-folder)
#[test]
fn an_archive_that_is_not_whole_is_refused_and_removed() {
    let Some(home) = Home::new("refused") else {
        return;
    };
    let good = manifest(&FILES);
    let changed = good.replace(&sha256("a key\n"), &sha256("another key\n"));
    let bad_form = "a line of the manifest is not in its form";
    let format = "the format of the archive is not one this host knows";
    let with = |from: &str, to: &str| {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, good, "{from}");
        text
    };
    let cases: Vec<(&str, Option<String>, Files)> = vec![
        ("the archive has no manifest", None, FILES.to_vec()),
        (
            format,
            Some(with("\"format\":1", "\"format\":2")),
            FILES.to_vec(),
        ),
        (format, Some(String::new()), FILES.to_vec()),
        (bad_form, Some(with("},\n", "}\n")), FILES.to_vec()),
        (bad_form, Some(with("}\n]}\n", "},\n]}\n")), FILES.to_vec()),
        (bad_form, Some(with("]}\n", "]}")), FILES.to_vec()),
        (bad_form, Some(with("]}\n", "]}\nmore\n")), FILES.to_vec()),
        (
            bad_form,
            Some(with("\"steps\"", "\"../steps\"")),
            FILES.to_vec(),
        ),
        (
            bad_form,
            Some(with("\"steps\"", "\"a/../steps\"")),
            FILES.to_vec(),
        ),
        (
            bad_form,
            Some(with("\"steps\"", "\"/steps\"")),
            FILES.to_vec(),
        ),
        (
            bad_form,
            Some(with("\"steps\"", "\"-steps\"")),
            FILES.to_vec(),
        ),
        (
            bad_form,
            Some(with("\"steps\"", "\"c:steps\"")),
            FILES.to_vec(),
        ),
        (
            bad_form,
            Some(with("\"sha256\":\"", "\"sha256\":\"0")),
            FILES.to_vec(),
        ),
        (
            "the SHA-256 of agentspace_ca.pub is not the one in the manifest",
            Some(changed),
            FILES.to_vec(),
        ),
        (
            "the file agentspace_ca.pub of the manifest is missing",
            Some(good.clone()),
            FILES[..4].to_vec(),
        ),
        (
            "the archive holds a file that the manifest does not name",
            Some(manifest(&FILES[..4])),
            FILES.to_vec(),
        ),
        (
            "the archive has no powershell-7.ps1",
            Some(manifest(&FILES[..3])),
            FILES[..3].to_vec(),
        ),
        (
            "the archive has no setup.ps1",
            Some(manifest(&FILES[..1])),
            FILES[..1].to_vec(),
        ),
    ];
    for (why, manifest, files) in cases {
        home.pack(manifest.as_deref(), &files);
        let output = home.set_up();
        let said = text(&output.stdout);
        assert_eq!(
            said,
            format!("agentspace-setup: failed unpack 0 {why}\n"),
            "{manifest:?}: {}",
            text(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(1), "{why}");
        assert_eq!(home.left(), Vec::<String>::new(), "{why}");
    }
}

/// An archive cut anywhere, and one that is not there at all, fail in the same way.
#[test]
fn a_cut_archive_and_a_missing_one_are_refused() {
    let Some(home) = Home::new("cut") else {
        return;
    };
    home.pack(Some(&manifest(&FILES)), &FILES);
    let whole = std::fs::read(home.copy()).unwrap();
    for length in [0, 5, whole.len() / 2, whole.len() - 9] {
        std::fs::write(home.copy(), &whole[..length]).unwrap();
        let output = home.set_up();
        let said = text(&output.stdout);
        assert!(
            said.starts_with("agentspace-setup: failed unpack 0 the arch") && said.ends_with('\n'),
            "{length}: {said}"
        );
        assert_eq!(said.lines().count(), 1, "{said}");
        assert_eq!(output.status.code(), Some(1), "{length}");
        assert_eq!(home.left(), Vec::<String>::new(), "{length}");
    }
    let output = home.set_up();
    assert_eq!(
        text(&output.stdout),
        "agentspace-setup: failed unpack 0 the archive could not be unpacked\n"
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(home.left(), Vec::<String>::new());
}

/// A PowerShell that cannot be started is a refusal too, and never a connection that says nothing.
#[test]
fn a_setup_ps1_that_cannot_be_started_is_a_failed_door() {
    let Some(home) = Home::new("no-shell") else {
        return;
    };
    home.pack(Some(&manifest(&FILES)), &FILES);
    let line = platform().host_setup(STAMP).unwrap().run_command;
    let missing = [(
        r"'C:\Program Files\PowerShell\7\pwsh.exe'",
        "(Join-Path $env:AS_HOME 'no-such.exe')",
    )];
    let output = home.run(&line, &missing);
    let said = text(&output.stdout);
    assert!(
        said.starts_with("agentspace-setup: failed powershell-7 ") && said.contains("no-such.exe"),
        "{said}"
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!home.folder().exists());
    assert!(!home.copy().exists());
}

/// A failed install gives one plain failure and never starts setup.ps1. (Plant door-output.)
#[test]
fn a_failed_door_has_only_its_failure_line() {
    let Some(home) = Home::new("failed-door") else {
        return;
    };
    let mut files = FILES;
    files[3].1 = "'stray output'\nthrow \"a broken`r`nrelease\"\n";
    home.pack(Some(&manifest(&files)), &files);
    let output = home.set_up();
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stdout);
    let seconds = said
        .strip_prefix("agentspace-setup: failed powershell-7 ")
        .and_then(|line| line.strip_suffix(" a broken release\n"));
    assert!(seconds.is_some_and(|s| s.parse::<u64>().is_ok()), "{said}");
    assert!(output.stderr.is_empty());
    assert_eq!(home.left(), Vec::<String>::new());
}

/// Zips `bytes` to the copy of the localswim CLI.
fn zip(home: &Home, bytes: &[u8]) -> Vec<u8> {
    // A gzip of stored blocks, which any reader takes, so that no crate is needed for it.
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    let mut blocks = bytes.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        let length = u16::try_from(block.len()).unwrap();
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(block);
    }
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend((!crc).to_le_bytes());
    out.extend(u32::try_from(bytes.len()).unwrap().to_le_bytes());
    std::fs::write(home.zipped(), &out).unwrap();
    out
}

/// A CLI goes to its place, over none and over an old one, with nothing left beside it or in the home.
#[test]
fn a_whole_cli_is_put_in_place() {
    let Some(home) = Home::new("cli") else {
        return;
    };
    for size in [70_000, 200_000] {
        let bytes: Vec<u8> = (0..size).map(|n| (n % 251) as u8).collect();
        zip(&home, &bytes);
        let output = home.send_cli();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "");
        assert_eq!(text(&output.stdout), "");
        assert!(std::fs::read(home.cli()).unwrap() == bytes, "{size}");
        assert_eq!(home.cli_names(), ["localswim.exe"]);
        assert_eq!(home.left(), Vec::<String>::new());
    }
}

/// A cut copy exits 255, so that the run sends it again, and leaves the CLI that is there. (plant w-cut)
#[test]
fn a_cut_cli_exits_255_and_changes_nothing() {
    let Some(home) = Home::new("cli-cut") else {
        return;
    };
    std::fs::create_dir_all(home.cli().parent().unwrap()).unwrap();
    std::fs::write(home.cli(), "the old one").unwrap();
    let whole = zip(&home, &vec![7; 150_000]);
    for length in [0, 3, 12, 70_000, whole.len() - 8, whole.len() - 1] {
        std::fs::write(home.zipped(), &whole[..length]).unwrap();
        let output = home.send_cli();
        assert_eq!(
            output.status.code(),
            Some(255),
            "{length}: {}",
            text(&output.stderr)
        );
        assert_eq!(
            text(&output.stderr).trim_end(),
            "Installing the localswim CLI failed: its copy was cut"
        );
        assert_eq!(home.cli_names(), ["localswim.exe"], "{length}");
        assert_eq!(std::fs::read(home.cli()).unwrap(), b"the old one");
        assert_eq!(home.left(), Vec::<String>::new());
    }
}

/// One that is whole and cannot be put in place exits 3, with one line that says why.
#[test]
fn a_cli_with_no_place_to_go_exits_3() {
    let Some(home) = Home::new("cli-no-place") else {
        return;
    };
    zip(&home, b"new");
    std::fs::write(home.dir.join("localswim"), "a file").unwrap();
    let output = home.send_cli();
    assert_eq!(output.status.code(), Some(3));
    let said = text(&output.stderr);
    assert!(said.starts_with("Installing the localswim CLI failed: "));
    assert_eq!(said.trim_end().lines().count(), 1, "{said}");
    assert_eq!(home.left(), Vec::<String>::new());
}

/// What earlier connections left beside the CLI goes once it is more than 2 hours old, and no other file does.
/// (plant w-sweep)
#[test]
fn old_leftovers_beside_the_cli_are_removed_and_young_ones_are_not() {
    let Some(home) = Home::new("cli-old") else {
        return;
    };
    let folder = home.cli().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&folder).unwrap();
    let old = SystemTime::now() - Duration::from_secs(3 * 3600);
    for (name, is_old) in [
        ("localswim.exe.old", true),
        ("localswim.exe.old-aaaaaaaaaa", true),
        ("localswim.exe.new-aaaaaaaaaa", true),
        ("localswim.exe.new-bbbbbbbbbb", false),
        ("notes.txt", true),
    ] {
        let mut file = std::fs::File::create(folder.join(name)).unwrap();
        file.write_all(b"x").unwrap();
        if is_old {
            file.set_modified(old).unwrap();
        }
    }
    zip(&home, b"new");
    assert_eq!(home.send_cli().status.code(), Some(0));
    assert_eq!(
        home.cli_names(),
        ["localswim.exe", "localswim.exe.new-bbbbbbbbbb", "notes.txt"]
    );
}

/// Windows lets a running program be renamed and not replaced, so the new CLI goes in while two old ones still run,
/// and a rename that a program holding the file refuses is tried again.
#[cfg(windows)]
#[test]
fn a_cli_goes_in_place_while_old_ones_run_or_are_held() {
    use std::os::windows::fs::OpenOptionsExt;

    let home = Home::new("cli-runs").unwrap();
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let program = std::fs::read(system.join("ping.exe")).unwrap();
    let mut running = Vec::new();
    for stamp in ["aaaaaaaaaa", "bbbbbbbbbb"] {
        zip(&home, &program);
        assert_eq!(home.send_cli_as(stamp).status.code(), Some(0));
        running.push(
            Command::new(home.cli())
                .args(["-n", "60", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
    }
    zip(&home, b"new");
    let output = home.send_cli_as("cccccccccc");
    let ran = running
        .iter_mut()
        .all(|child| child.try_wait().unwrap().is_none());
    for mut child in running {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    assert!(ran, "an old one had ended, so this shows nothing");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(std::fs::read(home.cli()).unwrap(), b"new");

    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(home.cli())
        .unwrap();
    let let_go = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        drop(held);
    });
    zip(&home, b"newer");
    let output = home.send_cli_as("dddddddddd");
    let_go.join().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(std::fs::read(home.cli()).unwrap(), b"newer");
}
