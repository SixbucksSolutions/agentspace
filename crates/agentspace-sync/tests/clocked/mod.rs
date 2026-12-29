//! A clock that takes no time, and a provisioning run over it, for a run whose pauses would take minutes
//! (docs/operator.md, provision; D244 B3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
#![cfg(windows)]

use std::cell::Cell;
use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_operator_api::Failure;
use agentspace_sync::Seams;

use crate::common::{RecSay, Rig, ca_env};

/// A clock whose `sleep` takes no time: it moves its own time on.
pub struct FakeClock {
    elapsed: Cell<Duration>,
    wall: SystemTime,
}

impl FakeClock {
    pub fn new() -> FakeClock {
        FakeClock {
            elapsed: Cell::new(Duration::ZERO),
            wall: SystemTime::now(),
        }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.elapsed.get()
    }
    fn utc_now(&self) -> SystemTime {
        self.wall + self.elapsed.get()
    }
    fn sleep(&self, duration: Duration) {
        self.elapsed.set(self.elapsed.get() + duration);
    }
}

impl Rig {
    /// `provision` for `project` with the fake clock, over the seams the operator uses, but for `go` and the
    /// localswim folder.
    pub fn do_provision_clocked(
        &self,
        say: &RecSay,
        project: &str,
        clock: &FakeClock,
    ) -> Result<(), Failure> {
        let ctx = self.ctx();
        let run = agentspace_run::Runner::new(ctx.clone());
        let find_go = || self.found_go();
        Seams::real_except_go_and_clock(&find_go, self.localswim(), clock, |seams| {
            agentspace_sync::provision_using(&ctx, &ca_env(), project, say, &run, &run, seams)
        })
    }
}
