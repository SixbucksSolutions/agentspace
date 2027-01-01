//! The command's own folder of a shared stack's deploy that cannot be made: `agentspace: Cannot write
//! <path>: <number>.` (#0683; D252 A12; src/regions.rs), by the built program. The system itself refuses
//! the folder, and the number is the one that a direct call gets from the same refusal. A stand-in is
//! the AWS CLI, and every file is in a throwaway home.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

#[path = "common/cli.rs"]
mod cli;
#[path = "common/standin.rs"]
mod standin;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cli::Home;

/// `common/standin_src.rs` built as `aws` in `dir`: it takes its role from its own file name.
fn standin(dir: &Path) -> PathBuf {
    let exe = dir.join(format!("aws{}", std::env::consts::EXE_SUFFIX));
    let source = dir.join("standin.rs");
    std::fs::write(&source, standin::SOURCE).expect("its source");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let built = Command::new(rustc)
        .args(["--edition", "2024", "--crate-name", "standin"])
        .args(["-C", "debuginfo=0"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("rustc starts, to build the test stand-in");
    assert!(built.status.success(), "rustc could not build the stand-in");
    exe
}

#[test]
fn a_file_in_the_operator_folders_place_is_named_with_the_systems_number() {
    let home = Home::with_registry(b"{\"version\":0,\"hosts\":[]}\n");
    let state = home.path().join("profile").join(".agentspace");
    let regions = r#"{"version":0,"current":"us-east-2","networks":[{"region":"us-east-1","vpc":"vpc-0a0a0a0a0a0a0a0a0","subnets":[{"zone":"us-east-1a","subnet":"subnet-0b0b0b0b0b0b0b0b1"}]}]}"#;
    std::fs::write(state.join("regions.json"), regions).unwrap();
    let operator = state.join("operator");
    std::fs::write(&operator, b"not a folder").unwrap();
    let refusal = std::fs::create_dir_all(&operator).expect_err("A file is there");
    let code = refusal.raw_os_error().expect("The system gives a number");
    let n = if cfg!(windows) {
        format!("Windows error {code}")
    } else {
        format!("error {code}")
    };

    let dir = tempfile::tempdir().unwrap();
    let aws = standin(dir.path());
    let resp = dir.path().join("resp");
    std::fs::create_dir(&resp).unwrap();
    // The stack is not there yet, which is all that is asked before the folder is made.
    std::fs::write(
        resp.join("cloudformation-describe-stacks.1.err"),
        "Stack does not exist\n",
    )
    .unwrap();
    std::fs::write(resp.join("cloudformation-describe-stacks.1.code"), "254").unwrap();

    let mut command = home.command(&["shared", "-Region", "us-east-1"]);
    command
        .env("AGENTSPACE_AWS_CMD", aws)
        .env("STANDIN_DIR", dir.path());
    let run = home.run_command(command);
    assert_eq!(run.code, Some(1));
    let want = format!("agentspace: Cannot write {}: {n}.", operator.display());
    assert_eq!(
        run.err().lines().last(),
        Some(want.as_str()),
        "The last line is the failure"
    );
}
