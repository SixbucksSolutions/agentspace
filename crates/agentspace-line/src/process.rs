//! A request owns its child and the processes that inherit its job. The CLI's detached
//! work starts separately through WMI and outlives both (D138 J1, D262 P3, Y11).

use std::io;
use std::process::{Child, Command, Stdio};

pub(super) struct Tree {
    pub(super) child: Child,
    #[cfg(windows)]
    job: agentspace_keeper_win::KillJob,
    finished: bool,
}

impl Tree {
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<Self> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        let job = {
            use std::os::windows::process::CommandExt;
            // No console window. A suspended child cannot race the job assignment.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const CREATE_SUSPENDED: u32 = 0x0000_0004;
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
            agentspace_keeper_win::KillJob::new()?
        };
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        agentspace_run::prepare_child_env(cmd);
        // Both entry points run on behalf of the host. In particular the proxy
        // MUST recheck its lease and refresh the token as for a direct user ssh.
        cmd.env_remove("AGENTSPACE_NESTED");
        cmd.env_remove("AGENTSPACE_NO_PROOF");
        let child = agentspace_run::start_guarded(cmd)?;
        let tree = Self {
            child,
            #[cfg(windows)]
            job,
            finished: false,
        };
        // Drop also ends a suspended child when adoption failed before it joined.
        #[cfg(windows)]
        tree.job.adopt_suspended(&tree.child)?;
        Ok(tree)
    }

    /// The request has collected the child's status.
    pub(super) fn finished(&mut self) {
        self.finished = true;
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        #[cfg(windows)]
        let _ = self.job.terminate(std::time::Duration::from_secs(2));
        #[cfg(unix)]
        {
            use rustix::process::{Pid, Signal, kill_process_group};
            // This group belongs to our child. Until the child is reaped its number
            // cannot be reused, even if it exits between the check and the signal.
            if let Ok(None) = self.child.try_wait() {
                let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
            }
        }
        agentspace_run::end_or_leave(&mut self.child);
    }
}
