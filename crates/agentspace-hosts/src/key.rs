//! Lease records and the host identities they name (D259 H5).

use agentspace_state::Record;
pub use agentspace_values::{
    HostKey, LINUX_ARM64, default_host, is_host_name_form, is_host_platform, platform_in_name,
};

/// The one host of this lease, including for leases made before v1.23.
pub fn lease_key(lease: &Record) -> HostKey {
    HostKey::from_parts(&lease.project, &lease.platform, lease.host.as_deref())
}

/// Whether this lease belongs to this particular host.
pub fn lease_on_host(lease: &Record, key: &HostKey) -> bool {
    key.matches(&lease.project, &lease.platform, lease.host.as_deref())
}
