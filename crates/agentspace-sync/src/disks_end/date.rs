//! EC2's independent clock for a lease that expired (D265 H5).
//! RFC 2119 keywords apply. The request MUST be unsigned and HTTPS only.
//! No redirect, user configuration, proxy header or partial response can set the clock.

use std::path::PathBuf;
use std::time::Duration;

use agentspace_run::Program;

use crate::limited::{self, Ran};

/// One unsigned HEAD to this region's EC2 endpoint. A non-2xx response
/// still has a server time. Curl checks the server certificate by default.
pub fn ec2_time(region: &str) -> Option<i64> {
    if !agentspace_state::is_region(region) {
        return None;
    }
    #[cfg(windows)]
    let path = PathBuf::from(std::env::var_os("SystemRoot")?)
        .join("System32")
        .join("curl.exe");
    #[cfg(not(windows))]
    let path = PathBuf::from("/usr/bin/curl");
    if !path.is_absolute() {
        return None;
    }
    let address = format!("https://ec2.{region}.amazonaws.com/");
    let args = [
        "-q",
        "--proto",
        "=https",
        "--noproxy",
        "*",
        "--silent",
        "--head",
        "--connect-timeout",
        "5",
        "--max-time",
        "10",
        &address,
    ];
    let Ran::Ended {
        code: Some(0),
        stdout,
        cut: false,
    } = limited::run(
        &Program::default(path),
        &args,
        None,
        Duration::from_secs(12),
    )
    .ok()?
    else {
        return None;
    };
    date(std::str::from_utf8(&stdout).ok()?)
}

/// Exactly one IMF-fixdate. The weekday is checked too, to avoid treating
/// a damaged timestamp as an instant that agrees with the laptop.
fn date(response: &str) -> Option<i64> {
    let mut lines = response.lines();
    if !lines.next()?.starts_with("HTTP/") || !response.ends_with("\r\n\r\n") {
        return None;
    }
    let mut value = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        let (key, raw) = line.split_once(':')?;
        if key.eq_ignore_ascii_case("Date") && value.replace(raw.trim()).is_some() {
            return None;
        }
    }
    let s = value?;
    let [weekday, day, month, year, time, "GMT"] = s.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| *m == month)?
        + 1;
    let at = agentspace_state::parse_time(&format!("{year}-{month:02}-{day}T{time}Z"))?;
    let index = usize::try_from(at.div_euclid(86400).rem_euclid(7)).ok()?;
    (["Thu,", "Fri,", "Sat,", "Sun,", "Mon,", "Tue,", "Wed,"].get(index) == Some(&weekday))
        .then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_of_an_unsigned_error_or_no_time() {
        let stamp = "Thu, 31 Dec 2026 23:59:59 GMT";
        let answer = |s: &str| format!("HTTP/2 400\r\ndate: {s}\r\n\r\n");
        assert_eq!(
            date(&answer(stamp)),
            agentspace_state::parse_time("2026-12-31T23:59:59Z")
        );
        for wrong in [
            "Fri, 31 Dec 2026 23:59:59 GMT",
            "Thu, 31 Dec 2026 23:59:59 EST",
            "Thu, 31 Dec 2026 23:59:60 GMT",
            "Thu, 31 Feb 2026 23:59:59 GMT",
            &format!("{stamp}\r\nDate: {stamp}"),
            "",
        ] {
            assert_eq!(date(&answer(wrong)), None);
        }
        assert_eq!(date("HTTP/2 400\r\n\r\n"), None);
        assert_eq!(date(answer(stamp).trim_end()), None);
        assert_eq!(ec2_time("us-east-2/other"), None);
    }
}
