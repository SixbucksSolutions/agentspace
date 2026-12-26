//! Whether this laptop reaches the host over Tailscale, and by which route (docs/operator.md,
//! desktop; D208 S5 and S6).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! A connection over Tailscale starts relayed for some seconds and is direct after, so the viewer
//! is opened only once it is direct, or once [`super::Timing::direct`] is over. `tailscale ping`
//! stops by itself as soon as it is direct.
//!
//! - **The route is read from its last answer, and its exit code MUST NOT be**: it also exits 0 when
//!   every answer was relayed and the last ping timed out (read in Tailscale's source at v1.106.6,
//!   `cmd/tailscale/cli/ping.go`; not yet seen live).
//! - **What it says MUST NOT be shown**: it names the host and its addresses.

use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use agentspace_operator_api::Failure;
use agentspace_run::Program;

use super::{TAILSCALE_VAR, ssh};

/// How this laptop reaches the host's address on Tailscale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Route {
    Direct,
    /// Answered, through a relay alone.
    Relayed,
    /// No answer: Tailscale is not running here, or the host is not reached.
    None,
}

/// Tailscale's program on this laptop: the one [`TAILSCALE_VAR`] names, or the installed one under
/// `ProgramFiles`, or `None` when there is none.
pub(super) fn find(lookup: &dyn Fn(&str) -> Option<OsString>) -> Result<Option<Program>, Failure> {
    if let Some(named) = agentspace_run::seam_program_with(TAILSCALE_VAR, lookup)? {
        return Ok(Some(named));
    }
    Ok(lookup("ProgramFiles")
        .filter(|folder| !folder.is_empty())
        .map(|folder| {
            PathBuf::from(folder)
                .join("Tailscale")
                .join("tailscale.exe")
        })
        .filter(|path| path.is_file())
        .map(Program::default))
}

/// Pings `address` until the connection is direct, for at most `limit`, and gives the route it
/// ended on. A program that cannot be started reaches nothing.
pub(super) fn to(program: &Program, address: Ipv4Addr, limit: Duration) -> Route {
    let address = address.to_string();
    // More pings than `limit` has seconds, so that the time is what ends them.
    let args = ["ping", "--c", "30", "--timeout", "2s", &address];
    match ssh::heard(program, &args, limit) {
        Ok(said) => last_route(&said.bytes),
        Err(_) => Route::None,
    }
}

/// The route of the last answer, in lines such as
/// `pong from <name> (<address>) via <endpoint> in 24ms`. The endpoint is an address and a port when
/// the answer came directly. **Any other MUST be taken as relayed**, `DERP(<region>)` and
/// `peer-relay(<...>)` among them.
fn last_route(said: &[u8]) -> Route {
    let text = String::from_utf8_lossy(said);
    let endpoint = text.lines().rev().find_map(|line| {
        let (_, rest) = line.strip_prefix("pong from ")?.rsplit_once(" via ")?;
        rest.split_once(" in ").map(|(endpoint, _)| endpoint)
    });
    match endpoint {
        None => Route::None,
        Some(endpoint) if endpoint.parse::<SocketAddr>().is_ok() => Route::Direct,
        Some(_) => Route::Relayed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DERP: &str = "pong from gpu (100.64.0.9) via DERP(ord) in 61ms\n";
    const DIRECT: &str = "pong from gpu (100.64.0.9) via 198.51.100.7:41641 in 24ms\n";
    const NOTHING: &str = "ping \"100.64.0.9\" timed out\n";

    #[test]
    fn the_last_answer_gives_the_route() {
        let v6 = "pong from gpu (100.64.0.9) via [2001:db8::7]:41641 in 24ms\r\n";
        let peer = "pong from gpu (100.64.0.9) via peer-relay(198.51.100.7:7777:vni:1) in 9ms\n";
        for (said, want) in [
            (DIRECT.to_string(), Route::Direct),
            (v6.to_string(), Route::Direct),
            (format!("{NOTHING}{DERP}{DERP}{DIRECT}"), Route::Direct),
            (DERP.to_string(), Route::Relayed),
            (peer.to_string(), Route::Relayed),
            (format!("{DERP}{NOTHING}"), Route::Relayed),
            (format!("{DIRECT}{DERP}"), Route::Relayed),
            (
                "pong from gpu (100.64.0.9) via disco in 9ms\n".to_string(),
                Route::Relayed,
            ),
            (NOTHING.repeat(3), Route::None),
            ("Tailscale is stopped.\n".to_string(), Route::None),
            (
                "100.64.0.9 is local Tailscale IP\n".to_string(),
                Route::None,
            ),
            (String::new(), Route::None),
        ] {
            assert_eq!(last_route(said.as_bytes()), want, "{said:?}");
        }
    }

    #[test]
    fn the_installed_program_is_under_program_files() {
        let temp = crate::testing::TempHome::new("desktop-tailscale-place");
        let folder = temp.path().join("files");
        let lookup = |name: &str| (name == "ProgramFiles").then(|| folder.clone().into_os_string());
        let find = || super::find(&lookup).unwrap().map(|program| program.path);
        assert_eq!(find(), None);
        let place = folder.join("Tailscale").join("tailscale.exe");
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(&place, b"").unwrap();
        assert_eq!(find(), Some(place));
        let named =
            |name: &str| (name == TAILSCALE_VAR).then(|| folder.join("no").into_os_string());
        let message = super::find(&named).unwrap_err().message;
        assert!(message.starts_with("agentspace: AGENTSPACE_TAILSCALE_CMD names "));
    }
}
