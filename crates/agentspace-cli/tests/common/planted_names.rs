//! Runs a test again in a process of its own whose user and computer have made-up names (E1.18-T01-S02,
//! #0630), so that a test shows that a check reads the names it looks for from the environment.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. A test MUST NOT change its own
//! process's environment, which the tests beside it share, and MUST NOT look for the real names, which a
//! failure would print. The tests of agentspace-driver-ec2, agentspace-alias and agentspace-credential
//! take this file by its path.

use std::process::{Command, Stdio};

const CHILD: &str = "PLANTED_NAMES_CHILD";

/// True in the process whose names are planted, where the caller's checks run. In the first process it
/// runs the test named `test` again as that process, waits for it, and is false. A test MUST call it
/// first, with its own name, and return when it is false.
#[track_caller]
pub fn planted(test: &str, user: &str, computer: &str) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let program = std::env::current_exe().expect("The test program has a path");
    let out = Command::new(program)
        .args([test, "--exact"])
        .env(CHILD, "1")
        .env("USERNAME", user)
        .env("COMPUTERNAME", computer)
        .stdin(Stdio::null())
        .output()
        .expect("The test program can be started again");
    // What the process printed is not shown: it ran under the real profile. Run it by hand to read it.
    assert!(
        out.status.success(),
        "{test} failed for the user {user} on the computer {computer} (run it with {CHILD}, USERNAME and COMPUTERNAME set)"
    );
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains(" 1 passed;"), "No test is named {test}");
    false
}
