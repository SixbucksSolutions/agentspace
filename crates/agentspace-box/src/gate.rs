//! What the start-and-wait step asks before it starts an instance (operator.md, Starting a host
//! and waiting for it; D171 G1, D172 K1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use agentspace_operator_api::Failure;

/// Whether the start-and-wait step may start an instance, asked of the step's caller each time.
///
/// **The step MUST ask, and MUST NOT decide:** it reads no lease and no variable, and knows nothing
/// of why a start is refused. Both questions are given the instance's ID. An `Err` ends the step
/// with that failure, with nothing started and no line printed for the start it refused.
///
/// They are two questions, not one, so that a gate can act on a start alone: `before_wait` MUST NOT
/// be taken for a start.
pub trait StartGate {
    /// Asked of a `stopping` instance, before its line is printed and before the wait for `stopped`,
    /// so that a refusal does not wait first.
    fn before_wait(&self, instance_id: &str) -> Result<(), Failure>;

    /// Asked right before each `ec2 start-instances`, before the start's own line is printed: for a
    /// `stopped` instance, and for a `stopping` one once more after the wait, however that ended,
    /// since what allowed the start may have changed while it waited (#0467).
    fn before_start(&self, instance_id: &str) -> Result<(), Failure>;
}

/// The gate of a command a person or a provisioning run gives, `agentspace-operator`'s `up`,
/// `sync`, `bootstrap` and `provision`: it allows every start, whatever the leases say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlwaysStart;

impl StartGate for AlwaysStart {
    fn before_wait(&self, _: &str) -> Result<(), Failure> {
        Ok(())
    }

    fn before_start(&self, _: &str) -> Result<(), Failure> {
        Ok(())
    }
}
