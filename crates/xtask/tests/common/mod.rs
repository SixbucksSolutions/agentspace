//! What the tests that run `cargo xtask` whole share: a throwaway folder, and commands that reach
//! nothing outside it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A throwaway folder that removes itself.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let path =
            std::env::temp_dir().join(format!("agentspace-xtask-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("home")).expect("A throwaway folder is made");
        fs::create_dir_all(path.join("repo").join("docs")).expect("A planted repository is made");
        Scratch(path)
    }

    pub fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    pub fn repo(&self) -> PathBuf {
        self.0.join("repo")
    }

    pub fn write(&self, name: &str, text: &str) {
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
pub fn isolated(program: impl AsRef<std::ffi::OsStr>, scratch: &Scratch, folder: &Path) -> Command {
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

pub fn git(scratch: &Scratch, args: &[&str]) {
    let status = isolated("git", scratch, &scratch.repo())
        .args(args)
        .output()
        .expect("git runs")
        .status;
    assert!(status.success(), "git {args:?} failed");
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
