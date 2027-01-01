//! Disk deadlines on the new terms (D265 H16). A lease's JSON stays the same.

use agentspace_state::{format_time, parse_time};
use agentspace_zone::{clock_time_at, local_utc_offset};
use serde_json::Value;

/// Show the minute containing the deadline. Rounding up would tell the
/// caller there is time left when the disks could already be gone.
pub(super) fn local_time(unix: i64) -> String {
    let minute = unix.div_euclid(60) * 60;
    let offset = local_utc_offset(minute);
    let seconds = offset.unwrap_or(0);
    let date = format_time(minute + i64::from(seconds));
    let clock = clock_time_at(minute, seconds);
    let suffix = if offset.is_some() { "" } else { " UTC" };
    format!("{} {clock}{suffix}", &date[..10])
}

/// Use the final document so a wait that reached ready gives the actual
/// expiry. A pending lease's clock has yet to start.
pub(super) fn notice(disks_end: bool, doc: &Value) {
    if !disks_end {
        return;
    }
    let when = match doc["state"].as_str() {
        Some("ready") => {
            let Some(expiry) = doc["expires_at"].as_str().and_then(parse_time) else {
                return;
            };
            format!("This lease expires at {}.", local_time(expiry))
        }
        Some("pending") => "The expiry is set when this lease becomes ready.".to_owned(),
        _ => return,
    };
    crate::run::warn(format!(
        "{when} Data disks end with the last lease. To keep a disk, use agentspace lease release <id> --retain-data-dir <name>."
    ));
}
