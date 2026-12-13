//! The ProxyCommand's own execution-speed throttling (D161 P1 and P2; docs/operator.md, Programs
//! it starts, The ProxyCommand).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The ProxyCommand's `main` MUST turn Windows' execution-speed power throttling off for its own
//! process first thing, beside the error mode it sets. The test starts the built ProxyCommand
//! plainly, so nothing of the test's own sets its state, given swimcoach's host's operator alias,
//! with the AWS CLI named through the test seam as a stand-in that waits: its start-and-wait calls
//! it first (operator.md, The ProxyCommand, step 3). Once the stand-in has started, the
//! ProxyCommand is waiting on it, and its state is read through its handle while it runs (a
//! process that has exited reads as all clear). The test then tells the stand-in to stop, ends the
//! ProxyCommand by its own handle, and works only in a throwaway home.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use agentspace_run::{Throttling, throttling_of};

/// How long the ProxyCommand has to reach the stand-in. It starts at once on an idle machine; the
/// margin covers a loaded one.
const LIMIT: Duration = Duration::from_secs(60);

/// A throwaway home that is removed when it goes out of scope.
struct Home {
    root: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("throttling-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("The throwaway home is made");
        Home { root }
    }

    /// A path inside the home, written with `\` between its parts.
    fn path(&self, relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(self.root.clone(), |path, part| path.join(part))
    }

    /// Makes a folder inside the home and returns it.
    fn folder(&self, relative: &str) -> PathBuf {
        let folder = self.path(relative);
        fs::create_dir_all(&folder).expect("A folder of the throwaway home is made");
        folder
    }

    /// Writes a file inside the home and returns its path.
    fn file(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let file = self.path(relative);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).expect("A folder of the throwaway home is made");
        }
        fs::write(&file, bytes).expect("A file of the throwaway home is written");
        file
    }

    /// Hides the home's path in text that is shown.
    fn mask(&self, text: &str) -> String {
        text.replace(self.root.to_string_lossy().as_ref(), "<home>")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A stand-in AWS CLI that, on any call, leaves `waiting.txt` beside itself and then waits, about
/// a second a turn, until `stop.txt` is there, for at most two minutes; it leaves `ended.txt` as it
/// ends. The registry holds swimcoach's record, so the ProxyCommand's start-and-wait calls it.
fn waiting_aws(home: &Home) -> PathBuf {
    home.file(
        ".agentspace/hosts.json",
        b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n",
    );
    home.file(
        "bin/aws.cmd",
        b"@echo off\r\n\
          echo waiting>\"%~dp0waiting.txt\"\r\n\
          for /l %%i in (1,1,120) do (\r\n\
            if exist \"%~dp0stop.txt\" goto ended\r\n\
            \"%SystemRoot%\\System32\\PING.EXE\" -n 2 127.0.0.1 >nul\r\n\
          )\r\n\
          :ended\r\n\
          echo ended>\"%~dp0ended.txt\"\r\n\
          exit /b 0\r\n",
    )
}

/// The ProxyCommand given swimcoach's host's operator alias, ready to run in the home: its
/// environment is the home's, and no seam is set but the AWS CLI's.
fn proxy(home: &Home, aws: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentspace-ssh-proxy"));
    cmd.arg("agentspace-host.swimcoach")
        .current_dir(home.folder("work"))
        .env("USERPROFILE", &home.root)
        .env("HOME", &home.root)
        .env("LOCALAPPDATA", home.folder("local"))
        .env("APPDATA", home.folder("roaming"))
        .env("AGENTSPACE_STATE_DIR", home.folder("state"))
        .env("AGENTSPACE_SSH_DIR", home.folder("ssh"))
        .env("AGENTSPACE_AWS_CMD", aws)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for name in [
        "AGENTSPACE_NESTED",
        "AGENTSPACE_DIAGNOSTIC",
        "AGENTSPACE_SSH_CMD",
        "AGENTSPACE_SCP_CMD",
        "AGENTSPACE_TIMEZONE",
        "AGENTSPACE_PROXY_COMMAND",
    ] {
        cmd.env_remove(name);
    }
    cmd
}

/// Tells the stand-in to stop and ends the ProxyCommand by its own handle when the test leaves,
/// whatever the outcome, then waits a little for the stand-in to end, so the home can go.
struct EndOnDrop<'a> {
    child: Child,
    home: &'a Home,
}

impl Drop for EndOnDrop<'_> {
    fn drop(&mut self) {
        self.home.file("bin/stop.txt", b"stop");
        let _ = self.child.kill();
        let _ = self.child.wait();
        let started = Instant::now();
        while self.home.path("bin/waiting.txt").is_file()
            && !self.home.path("bin/ended.txt").is_file()
            && started.elapsed() < Duration::from_secs(10)
        {
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Whether the state read is execution-speed throttling off, or why not. Pure, so that planted
/// values can show that it rejects.
fn judge(state: Option<Throttling>) -> Result<(), String> {
    let Some(state) = state else {
        return Err("The ProxyCommand's throttling state could not be read".to_string());
    };
    if state.control_mask & Throttling::EXECUTION_SPEED == 0 {
        return Err(format!(
            "EXECUTION_SPEED is not in the ProxyCommand's ControlMask ({:#x}): Windows controls it, and throttles a run no foreground app owns",
            state.control_mask
        ));
    }
    if state.state_mask & Throttling::EXECUTION_SPEED != 0 {
        return Err(format!(
            "EXECUTION_SPEED is set in the ProxyCommand's StateMask ({:#x}): it runs throttled",
            state.state_mask
        ));
    }
    Ok(())
}

#[test]
fn the_judge_rejects_planted_states() {
    let state = |control_mask, state_mask| {
        Some(Throttling {
            control_mask,
            state_mask,
        })
    };
    assert_eq!(judge(state(1, 0)), Ok(()));
    for bad in [None, state(0, 0), state(1, 1), state(0, 1), state(4, 0)] {
        assert!(judge(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_proxy_command_turns_execution_speed_throttling_off_for_itself() {
    let home = Home::new("proxy");
    let aws = waiting_aws(&home);
    // A plain spawn: nothing of the test's sets the child's state.
    let mut running = EndOnDrop {
        child: proxy(&home, &aws).spawn().expect("The ProxyCommand starts"),
        home: &home,
    };
    let deadline = Instant::now() + LIMIT;
    while !home.path("bin/waiting.txt").is_file() {
        if let Some(status) = running
            .child
            .try_wait()
            .expect("The ProxyCommand can be waited for")
        {
            let mut stderr = String::new();
            if let Some(mut pipe) = running.child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut pipe, &mut stderr);
            }
            panic!(
                "The ProxyCommand ended, with {status}, before it called the stand-in:\n{}",
                home.mask(&stderr)
            );
        }
        assert!(
            Instant::now() < deadline,
            "The ProxyCommand did not call the stand-in within {} s",
            LIMIT.as_secs()
        );
        thread::sleep(Duration::from_millis(50));
    }
    let state = throttling_of(&running.child);
    assert_eq!(
        running
            .child
            .try_wait()
            .expect("The ProxyCommand can be waited for"),
        None,
        "The ProxyCommand ended before its state was read"
    );
    if let Err(reason) = judge(state) {
        panic!("{reason}");
    }
}
