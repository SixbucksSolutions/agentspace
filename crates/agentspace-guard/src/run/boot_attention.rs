//! The guard alone writes the boot disk word, under guard.lock. A timer
//! survives a restart. Only a complete log line counts as a sent notice.

use std::collections::BTreeMap;
use std::fs;
use std::io;

use agentspace_hosts::{HostKey, Hosts};
use agentspace_operator_api::Failure;
use agentspace_state::{format_time, parse_time, write_atomically};
use agentspace_sync::boot_disk::Step;

use super::{Input, failure};
use crate::log::{append, reason};

type Timers = BTreeMap<String, String>;
const FILE: &str = "boot-attention.json";
const RESOLVED: &str = "The boot disk is no longer waiting.";

fn failed(_: io::Error) -> Failure {
    failure("The boot disk notices could not be read or written.".into())
}

fn read(input: &Input) -> io::Result<Timers> {
    match fs::read(input.state_dir.join(FILE)) {
        // No disk action depends on a timer. Unreadable JSON starts a new wait.
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Timers::new()),
        Err(e) => Err(e),
    }
}

fn save(input: &Input, timers: &Timers) -> io::Result<()> {
    let bytes = serde_json::to_vec(timers).map_err(io::Error::other)?;
    write_atomically(&input.state_dir.join(FILE), &bytes)
}

/// A changed reason is still one wait. A successful step, a lease or
/// Nothing ends it. Holding the guard lock makes this one writer even
/// while the keeper appends other words to the same log.
pub(super) fn report(input: &Input, key: &HostKey, step: Step) -> Result<(), Failure> {
    let mut timers = read(input).map_err(failed)?;
    let name = key.host_name();
    let start = timers.get(&name).and_then(|v| parse_time(v));
    if let Step::Held(why) | Step::Waiting(why) = step {
        if let Some(first) = start.filter(|t| *t <= input.now) {
            if input.now.saturating_sub(first) >= 3600 {
                notice(input, key, Some(why)).map_err(failed)?;
            }
            return Ok(());
        }
        timers.insert(name, format_time(input.now));
    } else if timers.remove(&name).is_some() {
        notice(input, key, None).map_err(failed)?;
    } else {
        return Ok(());
    }
    save(input, &timers).map_err(failed)
}

/// A host that left the registry gets no further steps.
pub(super) fn retired(input: &Input, registry: &Hosts) -> Result<(), Failure> {
    let mut timers = read(input).map_err(failed)?;
    let before = timers.len();
    for name in timers.keys().cloned().collect::<Vec<_>>() {
        if let Some(key) = HostKey::parse_host_name(&name)
            && !registry.hosts.iter().any(|host| host.key() == key)
        {
            notice(input, &key, None).map_err(failed)?;
            timers.remove(&name);
        }
    }
    if before != timers.len() {
        save(input, &timers).map_err(failed)?;
    }
    Ok(())
}

fn notice(input: &Input, key: &HostKey, why: Option<&str>) -> io::Result<()> {
    let path = input.state_dir.join("attention.log");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let identity = format!("project={} host={} reason=", key.project, key.host_name());
    let mut open = false;
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let Some((at, rest)) = line
            .strip_suffix(b"\n")
            .and_then(|s| std::str::from_utf8(s).ok())
            .and_then(|s| s.split_once(" boot-disk "))
        else {
            continue;
        };
        if parse_time(at).is_some()
            && let Some((event, text)) = rest.split_once(' ')
            && matches!(event, "begun" | "over")
            && text.strip_prefix(&identity).is_some_and(|s| !s.is_empty())
        {
            open = event == "begun";
        }
    }
    if open == why.is_some() {
        return Ok(());
    }
    let prefix = if bytes.is_empty() || bytes.ends_with(b"\n") {
        ""
    } else {
        "\n"
    };
    let event = if open { "over" } else { "begun" };
    let line = format!(
        "{prefix}{} boot-disk {event} {identity}{}\n",
        format_time(input.now),
        reason(why.unwrap_or(RESOLVED))
    );
    append(&input.ctx.home, &path, line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::Context;

    #[test]
    fn delays_both_kinds_across_passes_and_retries_a_failed_write() {
        for first in [Step::Waiting("Not complete."), Step::Held("Unknown.")] {
            let home = tempfile::tempdir().unwrap();
            let ctx = Context {
                home: home.path().into(),
                local_app_data: None,
                system_root: home.path().into(),
                nested: false,
            };
            let mut input = Input {
                ctx: &ctx,
                state_dir: home.path(),
                now: 1_700_000_000,
            };
            let key = HostKey::named("sample", "linux/arm64", "build");
            let log = input.state_dir.join("attention.log");
            report(&input, &key, Step::Nothing("Too soon.")).unwrap();
            assert!(!input.state_dir.join(FILE).exists());
            fs::write(input.state_dir.join(FILE), b"{").unwrap();
            report(&input, &key, first).unwrap();
            assert_eq!(
                read(&input).unwrap()[&key.host_name()],
                format_time(input.now)
            );
            input.now += 3599;
            report(&input, &key, first).unwrap();
            assert!(!log.exists());
            input.now += 1;
            fs::create_dir(&log).unwrap();
            assert!(report(&input, &key, first).is_err());
            fs::remove_dir(&log).unwrap();
            fs::write(&log, b"A keeper line\nTorn").unwrap();
            report(&input, &key, Step::Held("Changed.")).unwrap();
            report(&input, &key, first).unwrap();
            let text = fs::read_to_string(&log).unwrap();
            assert_eq!(
                text,
                format!(
                    "A keeper line\nTorn\n{} boot-disk begun project=sample host={} reason=Changed.\n",
                    format_time(input.now),
                    key.host_name()
                )
            );
            input.now += 1;
            if matches!(first, Step::Held(_)) {
                retired(&input, &Hosts { hosts: vec![] }).unwrap();
            } else {
                report(&input, &key, Step::Saving).unwrap();
            }
            report(&input, &key, Step::Nothing("Too soon.")).unwrap();
            assert_eq!(
                fs::read_to_string(&log)
                    .unwrap()
                    .matches(" boot-disk over ")
                    .count(),
                1
            );
            assert!(read(&input).unwrap().is_empty());
        }
    }
}
