//! `cargo xtask anchors` run whole, on a planted git repository in a throwaway folder (D141 A7).
//! Every child process gets a throwaway home, and git reads no system or global configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A throwaway folder that removes itself.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "agentspace-xtask-anchors-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("home")).expect("A throwaway folder is made");
        fs::create_dir_all(path.join("repo").join("docs")).expect("A planted repository is made");
        Scratch(path)
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn repo(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.repo().join(name), text).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A command with a throwaway home, no system git configuration, and no search for a repository
/// above the scratch folder.
fn isolated(program: impl AsRef<std::ffi::OsStr>, scratch: &Scratch, folder: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(folder)
        .env("USERPROFILE", scratch.home())
        .env("HOME", scratch.home())
        .env("LOCALAPPDATA", scratch.home().join("local"))
        .env("APPDATA", scratch.home().join("roaming"))
        .env("XDG_CONFIG_HOME", scratch.home().join("config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", &scratch.0)
        // A global file or command-line configuration named in the environment wins over HOME.
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    command
}

fn git(scratch: &Scratch, args: &[&str]) {
    let status = isolated("git", scratch, &scratch.repo())
        .args(args)
        .output()
        .expect("git runs")
        .status;
    assert!(status.success(), "git {args:?} failed");
}

/// The planted repository: two tracked documents, a link between them and one to itself.
fn planted(scratch: &Scratch, link: &str) {
    scratch.write(
        "README.md",
        "# Top\n\nSee [the guide](docs/guide.md#the-guide).\n",
    );
    scratch.write(
        "docs/guide.md",
        &format!("# The guide\n\n## Notes\n\nBack to [top](../README.md#top), and {link}.\n"),
    );
    git(scratch, &["init", "--quiet"]);
    git(scratch, &["add", "--all"]);
}

fn anchors(scratch: &Scratch, folder: &Path) -> Output {
    isolated(env!("CARGO_BIN_EXE_xtask"), scratch, folder)
        .arg("anchors")
        .output()
        .expect("xtask runs")
}

/// The check run with its standard output set to `stdout` and its standard error captured.
fn anchors_to(scratch: &Scratch, folder: &Path, stdout: Stdio) -> Output {
    isolated(env!("CARGO_BIN_EXE_xtask"), scratch, folder)
        .arg("anchors")
        .stdout(stdout)
        .output()
        .expect("xtask runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_clean_repository_exits_0_with_its_count() {
    let scratch = Scratch::new("clean");
    planted(&scratch, "[notes](#notes)");
    let out = anchors(&scratch, &scratch.repo());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Anchors: 0 broken links in 2 files.\n");
}

#[test]
fn a_planted_broken_link_exits_1_naming_it() {
    let scratch = Scratch::new("broken");
    planted(&scratch, "[gone](#no-such-heading)");
    // Run from a subfolder: the repository's root is found by git, and names are relative to it.
    let out = anchors(&scratch, &scratch.repo().join("docs"));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "docs/guide.md:5: #no-such-heading\n");
    assert_eq!(text(&out.stderr), "Anchors: 1 broken link in 2 files.\n");
}

/// A closed stdout ends the report, and the exit stays the verdict (D144 C6). The read end is
/// closed before the child starts, so the child's first write fails and nothing races. On Windows
/// a write to a pipe with no reader fails with ERROR_NO_DATA, which std maps to `BrokenPipe`.
#[test]
fn a_closed_stdout_ends_the_report_and_the_exit_is_still_1() {
    let scratch = Scratch::new("closed-stdout");
    planted(&scratch, "[gone](#no-such-heading) and [lost](#nowhere)");
    let (reader, writer) = std::io::pipe().expect("A pipe is made");
    drop(reader);
    let out = anchors_to(&scratch, &scratch.repo(), Stdio::from(writer));
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert_eq!(stderr, "Anchors: 2 broken links in 2 files.\n");
}

/// A closed stdout with no broken link leaves the exit 0.
#[test]
fn a_closed_stdout_with_no_broken_link_exits_0() {
    let scratch = Scratch::new("closed-stdout-clean");
    planted(&scratch, "[notes](#notes)");
    let (reader, writer) = std::io::pipe().expect("A pipe is made");
    drop(reader);
    let out = anchors_to(&scratch, &scratch.repo(), Stdio::from(writer));
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

/// A write that fails for any other reason loses the report, so the exit is 2 (D144 C6).
/// `/dev/full` fails every write with ENOSPC.
#[cfg(target_os = "linux")]
#[test]
fn a_stdout_that_fails_to_write_exits_2() {
    let scratch = Scratch::new("full-stdout");
    planted(&scratch, "[gone](#no-such-heading) and [lost](#nowhere)");
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("/dev/full opens");
    let out = anchors_to(&scratch, &scratch.repo(), Stdio::from(full));
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(
        stderr.contains("xtask: The report could not be written"),
        "{stderr}"
    );
}

#[test]
fn an_untracked_file_is_not_checked() {
    let scratch = Scratch::new("untracked");
    planted(&scratch, "[notes](#notes)");
    scratch.write("docs/scratch.md", "[gone](#nowhere)\n");
    let out = anchors(&scratch, &scratch.repo());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
}

#[test]
fn a_tracked_file_that_cannot_be_read_exits_2_naming_it() {
    let scratch = Scratch::new("unreadable");
    planted(&scratch, "[notes](#notes)");
    fs::remove_file(scratch.repo().join("docs").join("guide.md")).unwrap();
    let out = anchors(&scratch, &scratch.repo());
    assert_eq!(out.status.code(), Some(2));
    let stderr = text(&out.stderr);
    assert_eq!(stderr, "xtask: docs/guide.md could not be read.\n");
    assert!(out.stdout.is_empty());
}

#[test]
fn a_folder_outside_any_repository_exits_2() {
    let scratch = Scratch::new("no-repo");
    let out = anchors(&scratch, &scratch.home());
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).starts_with("xtask: The tracked .md files could not be listed"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn the_command_line_takes_anchors_alone() {
    let args = |a: &[&str]| xtask::parse_args(a.iter().map(|s| s.to_string()));
    assert_eq!(args(&["anchors"]), Ok(xtask::Request::Anchors));
    assert_eq!(args(&["anchors", "--help"]), Ok(xtask::Request::Help));
    assert!(args(&["anchors", "docs"]).is_err());
    assert!(xtask::USAGE.contains("cargo xtask anchors"));
}
