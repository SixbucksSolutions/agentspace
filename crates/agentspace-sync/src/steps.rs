//! What every ssh and scp of this crate's carries (docs/operator.md, Every ssh runs the ProxyCommand).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

/// Every ssh and scp clears the alias's forwards (operator.md, Every ssh runs the ProxyCommand).
pub(crate) const CLEAR_FORWARDS: &str = "ClearAllForwardings=yes";
