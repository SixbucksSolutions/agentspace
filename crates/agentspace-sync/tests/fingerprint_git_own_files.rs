//! The fingerprint's reading of a localswim checkout's changes, over a real `git` (D171 G8, D172
//! K10; E1.08-T01-S04, #0471): an untracked `.gitignore` that hides a new `.go` file counts.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **This test MUST stay in a binary of its own, and MUST be its only test** (D162 R2), as
//!   tests/fingerprint_read_output.rs says: it starts child processes.
//! - **It runs the machine's real `git`, in a throwaway repository alone**: git reads no system and
//!   no user configuration, and never looks for a repository above the throwaway folder.

use std::ffi::OsString;
use std::path::PathBuf;

use agentspace_sync::{ProgramRun, has_counted_change, read_output};

#[test]
fn an_untracked_gitignore_that_hides_a_new_go_file_counts() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("localswim");
    std::fs::create_dir_all(&repo).unwrap();
    let no_config = dir.path().join("no-config");
    std::fs::write(&no_config, "").unwrap();
    let git = |args: &[&str]| {
        read_output(&ProgramRun {
            program: PathBuf::from("git"),
            args: args.iter().map(OsString::from).collect(),
            dir: repo.clone(),
            env: vec![
                ("GIT_CEILING_DIRECTORIES".to_string(), dir.path().into()),
                ("GIT_CONFIG_NOSYSTEM".to_string(), "1".into()),
                ("GIT_CONFIG_GLOBAL".to_string(), no_config.clone().into()),
            ],
        })
        .expect("git starts and exits 0")
    };
    // The arguments localswim_part reads the changes with, after its `-C <checkout>`.
    let status = || git(&["status", "--porcelain", "-z"]);
    git(&["init", "-q"]);
    assert_eq!(status(), b"", "A new repository lists nothing");

    // A folder Go never builds is passed over.
    std::fs::create_dir_all(repo.join(".worktrees")).unwrap();
    std::fs::write(repo.join(".worktrees").join("a.go"), "package a\n").unwrap();
    assert_eq!(status(), b"?? .worktrees/\0");
    assert!(!has_counted_change(&status()));

    // A new .go file counts.
    std::fs::write(repo.join("new.go"), "package main\n").unwrap();
    assert!(has_counted_change(&status()));

    // Hidden by an untracked .gitignore, it is in no entry, so the .gitignore itself counts.
    std::fs::write(repo.join(".gitignore"), "new.go\n").unwrap();
    assert_eq!(status(), b"?? .gitignore\0?? .worktrees/\0");
    assert!(
        has_counted_change(&status()),
        "An untracked .gitignore hides new.go, which Go builds"
    );
}
