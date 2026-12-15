//! The keeper's own execution-speed throttling (D161 P1 and P2, D171 G6; docs/keeper.md, Streams and
//! environment).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The keeper's `main` MUST turn Windows' execution-speed power throttling off for its own process
//! first thing, beside the error mode it sets. The test starts the built keeper plainly, so nothing
//! of the test's own sets its state, in a throwaway home (`Bin` of the shared harness) with every
//! seam a stand-in. Its guard's stand-in names no file, so the keeper's first iteration writes one
//! line of its log and starts nothing; once that line is there `main` is long past its first lines,
//! and the running keeper's state is read through its handle (a process that has exited reads as all
//! clear). The test then ends the keeper by its own handle.
#![cfg(windows)]

mod common;

use agentspace_run::throttling_of;
use common::Bin;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// How long the keeper has to write its first line. The margin covers a loaded machine.
const LIMIT: Duration = Duration::from_secs(60);

/// Ends the keeper by its own handle when the test leaves, whatever the outcome.
struct EndOnDrop(Child);

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// Plant: the `unthrottle_current_process` call in src/main.rs is removed.
#[test]
fn the_keeper_turns_execution_speed_throttling_off_for_itself() {
    let mut b = Bin::without_registry();
    let no_guard = b.home.join("no-guard.exe");
    b.set("AGENTSPACE_GUARD_CMD", &no_guard);
    let ssh = b.ssh.to_string_lossy().into_owned();
    let log = b.state.join("board-holder.log");
    let mut keeper = EndOnDrop(
        b.command(&["-Watch", "-SshExe", &ssh, "-IntervalSeconds", "1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("The keeper starts"),
    );
    let until = Instant::now() + LIMIT;
    while !std::fs::metadata(&log).is_ok_and(|m| m.len() > 0) {
        assert!(
            keeper.0.try_wait().expect("It can be waited for").is_none(),
            "The keeper ended before it wrote a line"
        );
        assert!(Instant::now() < until, "The keeper wrote no line");
        std::thread::sleep(Duration::from_millis(50));
    }
    let state = throttling_of(&keeper.0);
    assert!(
        keeper.0.try_wait().expect("It can be waited for").is_none(),
        "The keeper ended before its state was read"
    );
    let state = state.expect("The keeper's throttling state reads");
    assert!(
        state.execution_speed_off(),
        "EXECUTION_SPEED is not off under the keeper's own control: {state:?}"
    );
}
