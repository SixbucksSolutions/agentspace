//! The sync plan and the set-up over two connections (docs/operator.md, The platform seam; The set-up over
//! two connections; The host agent's files). What the two commands do is in setup_commands.rs.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Of a `box/windows` file's content only setup.ps1's table of steps is read.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use agentspace_operator_api::{Delivery, HostSetup, SyncPlan};
use common::{
    MAX_LINE, PREFIX, SETUP_PREFIX, assert_agentspace_words, platform, script_of, setup_script_of,
};

fn plan() -> SyncPlan {
    platform().sync_plan().expect("the sync plan")
}

fn names(plan: &SyncPlan) -> BTreeSet<String> {
    plan.files
        .iter()
        .map(|(name, _)| name.replace('\\', "/"))
        .collect()
}

fn box_windows() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../box/windows")
}

/// The files `box/windows` holds at the top and below, as names, but those under `tests`.
fn files_on_disk(folder: &Path, prefix: &str, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(folder).expect("box/windows") {
        let entry = entry.expect("an entry");
        let name = entry.file_name().to_string_lossy().to_string();
        let path = format!("{prefix}{name}");
        if entry.file_type().expect("a type").is_dir() {
            if prefix.is_empty() && name == "tests" {
                continue;
            }
            files_on_disk(&entry.path(), &format!("{path}/"), out);
        } else {
            out.insert(path);
        }
    }
}

const STAMP: &str = "k7m2p9x4q1";

fn setup() -> HostSetup {
    platform().host_setup(STAMP).expect("the set-up")
}

// The sync plan's files

#[test]
fn sync_carries_exactly_the_files_box_windows_files_names() {
    // D138, B1: the files a list in the crate names, never every file the folder holds, so a cache
    // a tool left under box/windows is not carried. A listed file missing from the folder fails
    // the build itself.
    let mut on_disk = BTreeSet::new();
    files_on_disk(&box_windows(), "", &mut on_disk);
    let listed: BTreeSet<String> = include_str!("../box_windows.files")
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with('!'))
        .map(String::from)
        .collect();
    assert!(!listed.is_empty());
    assert!(
        listed.is_subset(&on_disk),
        "A listed file is not in box/windows"
    );
    assert_eq!(names(&plan()), listed);
}

// Plant [W-LIST] (cloudwatch-agent.json removed from box_windows.files) fails the case below, since
// the list is what the plan carries.
#[test]
fn sync_carries_the_host_agents_files_of_the_spec() {
    let carried = names(&plan());
    for name in [
        "powershell-7.ps1",
        "bootstrap.ps1",
        "install.ps1",
        "setup.ps1",
        "agentspace-boot.ps1",
        "agentspace-dcv.ps1",
        "agentspace-disk.ps1",
        "agentspace-scratch.ps1",
        "agentspace-forwards.ps1",
        "agentspace-patch.ps1",
        "agentspace-patch-check.ps1",
        "agentspace-idle-check.ps1",
        "agentspace-tools.ps1",
        "agentspace-gpu.ps1",
        "localswim.ps1",
        "localswim",
        "agentspace",
        "agentspace.ps1",
        "agentspace-touch",
        "agentspace-touch.ps1",
        "agentspace-desktop",
        "agentspace-desktop.ps1",
        "agentspace-desktop-setup.ps1",
        "agentspace-tailscale.ps1",
        "sshd_config.agentspace",
        "idle.conf",
        "cloudwatch-agent.json",
    ] {
        assert!(carried.contains(name), "{name}");
    }
}

#[test]
fn sync_carries_nothing_from_the_tests_folder() {
    for name in names(&plan()) {
        assert!(
            name != "tests" && !name.starts_with("tests/"),
            "carried: {name}"
        );
    }
}

#[test]
fn sync_carries_no_test_script() {
    for name in names(&plan()) {
        assert!(!name.starts_with("test-"), "carried: {name}");
        assert!(!name.contains("/test-"), "carried: {name}");
    }
}

#[test]
fn each_carried_name_is_a_plain_relative_name_once() {
    let plan = plan();
    let mut seen = BTreeSet::new();
    for (name, _) in plan.files {
        assert!(!name.is_empty());
        assert!(!name.starts_with('/') && !name.starts_with('\\'), "{name}");
        assert!(!name.contains(".."), "{name}");
        assert!(!name.contains(':'), "{name}");
        assert!(seen.insert(*name), "twice: {name}");
    }
}

#[test]
fn the_localswim_cli_is_built_for_windows_amd64_into_the_exe() {
    let target = plan().localswim;
    assert_eq!(target.goos, "windows");
    assert_eq!(target.goarch, "amd64");
    assert_eq!(target.file_name, "localswim-windows-amd64.exe");
}

// The set-up

/// setup.ps1 takes every file from beside itself, so the archive is flat, and it is one of sync's own files.
#[test]
fn the_archive_is_flat_and_has_no_script_that_sync_does_not_carry() {
    let setup = setup();
    assert_eq!(setup.files_folder, "");
    assert!(setup.scripts.is_empty());
    for name in names(&plan()) {
        assert!(!name.contains('/'), "{name}");
        // What archive.rs adds beside them.
        let own = ["manifest.json", "steps", "agentspace_ca.pub", "CLAUDE.md"];
        assert!(!own.contains(&name.as_str()), "{name}");
    }
}

/// The steps are the ones of setup.ps1's own table, in its order, and each kind of run's are among them.
#[test]
fn the_steps_are_setup_ps1s() {
    let script = include_str!("../../../box/windows/setup.ps1");
    let table: Vec<&str> = script
        .lines()
        .filter_map(|line| line.strip_prefix("    @{ Name = '")?.split('\'').next())
        .collect();
    let setup = setup();
    assert_eq!(setup.steps, table);
    assert_eq!(
        setup.sync_steps.join(" "),
        "powershell-7 rules install cloudwatch tools patch"
    );
    assert_eq!(
        setup.bootstrap_steps.join(" "),
        "powershell-7 git uv claude-code node gh tools"
    );
}

#[test]
fn a_failure_names_the_output_file_that_setup_ps1_writes() {
    assert_eq!(setup().output, r"C:\ProgramData\agentspace\setup\output");
    let script = include_str!("../../../box/windows/setup.ps1");
    assert!(script.contains(r"$stateFolder = 'C:\ProgramData\agentspace\setup'"));
    assert!(script.contains("$outputPath = Join-Path $stateFolder 'output'"));
}

/// Each copy has the stamp in its name, and its command names that copy and no other stamp's.
#[test]
fn each_connections_bytes_are_copied_to_a_name_of_its_own() {
    let Delivery::File { archive, localswim } = setup().delivery else {
        panic!("sent on stdin");
    };
    assert_eq!(archive, ".agentspace-setup-k7m2p9x4q1.tgz");
    assert_eq!(localswim, ".agentspace-localswim-k7m2p9x4q1.gz");
    let run = setup_script_of(&setup().run_command);
    assert!(run.contains("'.agentspace-setup-k7m2p9x4q1'") && run.contains("$d + '.tgz'"));
    assert!(script_of(&setup().localswim_command).contains(&format!("'{localswim}'")));
    let other = platform().host_setup("0000000000").expect("the set-up");
    assert!(!setup_script_of(&other.run_command).contains(STAMP));
    assert!(!script_of(&other.localswim_command).contains(STAMP));
}

/// Both are in the encoded form, and each has 200 characters free, so that a small fix still fits.
#[test]
fn both_commands_are_in_the_encoded_form_and_leave_room() {
    let setup = setup();
    assert!(setup.run_command.starts_with(SETUP_PREFIX));
    assert!(setup.localswim_command.starts_with(PREFIX));
    for (command, script) in [
        (&setup.run_command, setup_script_of(&setup.run_command)),
        (
            &setup.localswim_command,
            script_of(&setup.localswim_command),
        ),
    ] {
        assert!(!command.contains('='));
        assert!(command.len() + 200 <= MAX_LINE, "{}", command.len());
        assert!(!script.contains("<STAMP>"));
        assert!(!script.contains("<POWERSHELL>"));
        if command.starts_with(SETUP_PREFIX) {
            assert!(script.contains(r"& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile"));
        }
    }
}

/// A stamp goes inside a script and into a file's name, so one out of its form is refused. (plant w-stamp)
#[test]
fn a_stamp_that_is_not_in_its_form_is_refused() {
    for stamp in [
        "",
        "k7m2p9x4q",
        "k7m2p9x4q12",
        "K7m2p9x4q1",
        "k7m2p9x4q'",
        "k7m2p9x4\u{e9}",
        "k7m2/9x4q1",
    ] {
        let failure = platform().host_setup(stamp).expect_err(stamp);
        assert_agentspace_words(&failure);
    }
}
