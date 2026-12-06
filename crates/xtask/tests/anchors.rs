//! `cargo xtask anchors` run whole, on a planted git repository in a throwaway folder (D141 A7).
//! Every child process gets a throwaway home, and git reads no system or global configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
