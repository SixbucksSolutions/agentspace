//! `log_reason` as `src/provision.rs` has it, word for word, for the step's source that `tailscale_step.rs`
//! compiles. It MUST be changed with the library's.

/// A failure message as a log line's reason: without its `agentspace: ` prefix, each control
/// character written `?`.
pub(crate) fn log_reason(message: &str) -> String {
    message
        .strip_prefix("agentspace: ")
        .unwrap_or(message)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}
