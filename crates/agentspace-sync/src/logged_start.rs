//! The gate that leaves a line in `start.log` for each start it allows (D171 G3, D172 K12).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use agentspace_box::{AlwaysStart, StartGate};
use agentspace_hosts::{HostKey, StartAlias, StartAsked, StartProgram, log_start};
use agentspace_operator_api::{Context, Failure};

/// Another gate, and what the line says of a start that gate allows.
///
/// **Every start-and-wait step of agentspace's programs MUST be given one**, so that each
/// `ec2 start-instances` leaves one line in `%USERPROFILE%\.agentspace\start.log` saying what asked
/// for it. The inner gate alone decides: a refusal is returned as it is, with nothing written, and a
/// line that cannot be written changes nothing (`agentspace_hosts::log_start`). The line is written
/// before the call, so a call that fails, or a program that is ended during it, has left its line.
pub struct LoggedStart<'a> {
    inner: &'a dyn StartGate,
    ctx: &'a Context,
    start: StartAsked,
}

impl<'a> LoggedStart<'a> {
    /// `inner`, for starts of the host `key` that `program` makes through an alias of the kind
    /// `alias`. The log is in `ctx`'s home, and `nested=` is `ctx`'s.
    pub fn new(
        ctx: &'a Context,
        key: &HostKey,
        program: StartProgram,
        alias: StartAlias,
        inner: &'a dyn StartGate,
    ) -> LoggedStart<'a> {
        LoggedStart {
            inner,
            ctx,
            start: StartAsked {
                host: key.host_name(),
                program,
                alias,
                nested: ctx.nested,
            },
        }
    }

    /// The gate of `agentspace-operator`'s own commands, `up`, `sync`, `deploy` in its `sync` step,
    /// `bootstrap` and `provision`: [`AlwaysStart`], whatever the leases say (D171 G1), and a line
    /// that names no alias.
    pub fn operator(ctx: &'a Context, key: &HostKey) -> LoggedStart<'a> {
        LoggedStart::new(
            ctx,
            key,
            StartProgram::Operator,
            StartAlias::None,
            &AlwaysStart,
        )
    }
}

impl StartGate for LoggedStart<'_> {
    /// The inner gate's answer. A wait for `stopped` is not a start, so nothing is written.
    fn before_wait(&self, instance_id: &str) -> Result<(), Failure> {
        self.inner.before_wait(instance_id)
    }

    /// The inner gate's answer, and the line once it allows the start.
    fn before_start(&self, instance_id: &str) -> Result<(), Failure> {
        self.inner.before_start(instance_id)?;
        log_start(&self.ctx.home, &self.start);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use agentspace_hosts::start_log_path;
    use agentspace_operator_api::CallerFailure;

    use super::*;
    use crate::tests::{ID, Scratch, ctx_in};

    fn refusal() -> Failure {
        Failure {
            message: "agentspace: Refused.".into(),
            caller: CallerFailure::Same,
        }
    }

    /// The lines of `start.log` in `ctx`'s home, none when there is no file.
    fn lines(ctx: &Context) -> Vec<String> {
        std::fs::read_to_string(start_log_path(&ctx.home))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// A gate that gives `answer` to both questions, and records each with how many lines the log
    /// held as it was asked.
    struct Inner<'a> {
        ctx: &'a Context,
        answer: Result<(), Failure>,
        asked: RefCell<Vec<String>>,
    }

    impl<'a> Inner<'a> {
        fn new(ctx: &'a Context, answer: Result<(), Failure>) -> Inner<'a> {
            Inner {
                ctx,
                answer,
                asked: RefCell::default(),
            }
        }

        fn ask(&self, question: &str, id: &str) -> Result<(), Failure> {
            let held = lines(self.ctx).len();
            self.asked
                .borrow_mut()
                .push(format!("{question} {id}, {held} lines"));
            self.answer.clone()
        }
    }

    impl StartGate for Inner<'_> {
        fn before_wait(&self, id: &str) -> Result<(), Failure> {
            self.ask("wait", id)
        }
        fn before_start(&self, id: &str) -> Result<(), Failure> {
            self.ask("start", id)
        }
    }

    fn logged<'a>(ctx: &'a Context, inner: &'a Inner<'a>) -> LoggedStart<'a> {
        LoggedStart::new(
            ctx,
            &HostKey::new("example", "windows/amd64"),
            StartProgram::SshProxy,
            StartAlias::Lease,
            inner,
        )
    }

    /// A start that is allowed in the same home leaves its line, so a test that found none did not
    /// pass for want of a writer.
    fn assert_a_start_is_logged(ctx: &Context) {
        let inner = Inner::new(ctx, Ok(()));
        assert_eq!(logged(ctx, &inner).before_start(ID), Ok(()));
        assert_eq!(lines(ctx).len(), 1);
    }

    /// (plant st7-before-gate)
    #[test]
    fn a_start_the_inner_gate_refuses_gets_its_refusal_and_no_line() {
        let dir = Scratch::new("logged-start-refused");
        let ctx = ctx_in(dir.path());
        let inner = Inner::new(&ctx, Err(refusal()));
        assert_eq!(logged(&ctx, &inner).before_start(ID), Err(refusal()));
        assert_eq!(*inner.asked.borrow(), [format!("start {ID}, 0 lines")]);
        assert!(!ctx.home.exists(), "Nothing is made");
        assert_a_start_is_logged(&ctx);
    }

    #[test]
    fn the_wait_is_the_inner_gates_question_and_leaves_no_line() {
        for answer in [Ok(()), Err(refusal())] {
            let dir = Scratch::new("logged-start-wait");
            let ctx = ctx_in(dir.path());
            let inner = Inner::new(&ctx, answer.clone());
            assert_eq!(logged(&ctx, &inner).before_wait(ID), answer);
            assert_eq!(*inner.asked.borrow(), [format!("wait {ID}, 0 lines")]);
            assert!(!ctx.home.exists(), "Nothing is made");
            assert_a_start_is_logged(&ctx);
        }
    }

    /// The inner gate is asked first, and once; each start allowed has a line of its own.
    /// (plant st7-before-gate)
    #[test]
    fn a_start_the_inner_gate_allows_leaves_exactly_one_line() {
        let dir = Scratch::new("logged-start-allowed");
        let mut ctx = ctx_in(dir.path());
        ctx.nested = true;
        let inner = Inner::new(&ctx, Ok(()));
        let gate = logged(&ctx, &inner);
        assert_eq!(gate.before_start(ID), Ok(()));
        assert_eq!(lines(&ctx).len(), 1);
        assert!(lines(&ctx)[0].contains(
            "Z host=example.windows-amd64 start asked program=agentspace-ssh-proxy alias=lease nested=yes above="
        ));
        assert_eq!(gate.before_start(ID), Ok(()));
        assert_eq!(lines(&ctx).len(), 2);
        assert_eq!(
            *inner.asked.borrow(),
            [
                format!("start {ID}, 0 lines"),
                format!("start {ID}, 1 lines")
            ]
        );
    }

    #[test]
    fn the_operators_gate_allows_every_start_and_names_no_alias() {
        let dir = Scratch::new("logged-start-operator");
        let ctx = ctx_in(dir.path());
        let gate = LoggedStart::operator(&ctx, &HostKey::linux_arm64("example"));
        assert_eq!(gate.before_wait(ID), Ok(()));
        assert!(lines(&ctx).is_empty());
        assert_eq!(gate.before_start(ID), Ok(()));
        assert_eq!(lines(&ctx).len(), 1);
        assert!(lines(&ctx)[0].contains(
            "Z host=example start asked program=agentspace-operator alias=- nested=no above="
        ));
    }

    /// (plant st8-fails-start)
    #[test]
    fn a_line_that_cannot_be_written_refuses_nothing() {
        let dir = Scratch::new("logged-start-blocked");
        let ctx = ctx_in(dir.path());
        std::fs::create_dir_all(start_log_path(&ctx.home)).unwrap();
        let gate = LoggedStart::operator(&ctx, &HostKey::linux_arm64("example"));
        assert_eq!(gate.before_start(ID), Ok(()));
        assert!(start_log_path(&ctx.home).is_dir());
        std::fs::remove_dir(start_log_path(&ctx.home)).unwrap();
        assert_a_start_is_logged(&ctx);
    }
}
