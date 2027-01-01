//! The last uninterrupted hold on a host's data disks (D265 H1 to H4, D266 P6).
//! RFC 2119 keywords apply. No query reads the clock or a file.

use crate::{Record, is_live, parse_time, times_are_real};
use agentspace_values::{HostKey, is_disk_name_form};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What the lease history alone says about ending a host's data disks.
#[derive(Clone, Debug, Eq, PartialEq)]
#[expect(
    variant_size_differences,
    reason = "D266 P1 keeps the set inline in the only answer that carries names"
)]
pub enum Ends {
    /// No hold, old terms, an open hold, or a history whose end is uncertain.
    Never,
    /// A live lease prevents an end.
    Live,
    /// No live lease, but the disks stay until this Unix second.
    At(i64),
    /// The hold has ended. The separate checks of D265 H5 still apply.
    Due { end: i64, keep: BTreeSet<String> },
}

/// The hold as of `now`, in Unix seconds. The caller MUST supply the whole,
/// validated lease file. A due end stays due until the next hold.
pub fn ends(leases: &[Record], host: &HostKey, now: i64) -> Ends {
    decision(leases, host, now, false)
}

/// As [`ends`], for the first step of a provisioning run alone. An ordinary
/// pending request made after the last end can wait for that end to be
/// carried out. A resize or a request already there at that end cannot.
pub fn ends_before_run(leases: &[Record], host: &HostKey, now: i64) -> Ends {
    decision(leases, host, now, true)
}

/// Estimate for display only (D265 H18). A caller MUST NOT delete anything
/// based on this estimate. It includes future deadlines of live leases.
#[derive(Debug, Eq, PartialEq)]
pub enum DisplayEnd {
    Stays,
    Unknown,
    At { end: i64, keep: BTreeSet<String> },
}

/// Report the current hold assuming no further release, renewal or lease.
/// A pending lease has no deadline yet. Only [`ends`] and [`ends_before_run`]
/// check whether an end can be acted on.
pub fn display_end(leases: &[Record], host: &HostKey, now: i64) -> DisplayEnd {
    // Collect ordinary pending requests separately, as before a run.
    let Some(history) = history(leases, host, now, true) else {
        return DisplayEnd::Unknown;
    };
    let hold = latest(history.spans);
    if hold.old {
        return DisplayEnd::Stays;
    }
    if history.pending.is_some() || hold.open {
        return DisplayEnd::Unknown;
    }
    match hold.end {
        Some(end) => DisplayEnd::At {
            end,
            keep: hold.keep,
        },
        None => DisplayEnd::Stays,
    }
}

fn understood(r: &Record, now: i64) -> bool {
    if r.id.is_empty() || !times_are_real(r) || parse_time(&r.created_at).is_none_or(|at| at > now)
    {
        return false;
    }
    // The stored form sorts by time. A lease with an expiry was once ready.
    if r.expires_at.as_ref().is_some_and(|at| at <= &r.created_at)
        || r.released_at.as_ref().is_some_and(|at| at < &r.created_at)
    {
        return false;
    }
    let mut names = HashSet::new();
    if !r.retain.iter().all(|name| {
        names.insert(name)
            && match r.platform.as_str() {
                "windows/amd64" => matches!(name.as_str(), "D" | "E" | "F" | "G"),
                _ => is_disk_name_form(name),
            }
    }) {
        return false;
    }
    if r.state != "released" && (r.silent || !r.retain.is_empty()) {
        return false;
    }
    match r.state.as_str() {
        "pending" | "unsatisfiable" => r.expires_at.is_none() && r.released_at.is_none(),
        "ready" => r.expires_at.is_some() && r.released_at.is_none(),
        "released" => {
            r.released_at
                .as_deref()
                .and_then(parse_time)
                .is_some_and(|at| at <= now)
                && (!r.silent || r.retain.is_empty())
        }
        _ => false,
    }
}

// One lease and its replacements. A resize ends neither the hold nor
// the old terms. Only the last replacement can make a choice of names.
struct Span<'a> {
    start: i64,
    end: i64,
    open: bool,
    old: bool,
    by_clock: bool,
    retain: &'a [String],
}

struct History<'a> {
    spans: Vec<Span<'a>>,
    live: bool,
    pending: Option<i64>,
}

fn history<'a>(
    leases: &'a [Record],
    host: &HostKey,
    now: i64,
    before_run: bool,
) -> Option<History<'a>> {
    if !host.is_valid() {
        return None;
    }
    let on_host = |r: &Record| host.matches(&r.project, &r.platform, r.host.as_deref());
    let mut roots = Vec::new();
    let mut next = HashMap::new();
    let mut ids = HashSet::new();
    let mut live = false;
    let mut pending: Option<i64> = None;
    for r in leases.iter().filter(|r| on_host(r)) {
        if !ids.insert(&r.id) || !understood(r, now) {
            return None;
        }
        if let Some(previous) = &r.continues {
            if next.insert(previous, r).is_some() {
                return None;
            }
        } else {
            roots.push(r);
        }
        if before_run && r.state == "pending" && r.continues.is_none() {
            let created = parse_time(&r.created_at)?;
            pending = Some(pending.map_or(created, |earliest| earliest.min(created)));
        } else {
            live |= is_live(r, now);
        }
    }

    // An inconsistent host on the replacement would otherwise make its
    // predecessor look like an ordinary release, ending the wrong disks.
    if leases
        .iter()
        .any(|r| r.continues.as_ref().is_some_and(|id| ids.contains(id)) && !on_host(r))
    {
        return None;
    }

    let mut spans = Vec::new();
    for mut r in roots {
        let mut start = None;
        let mut old = false;
        loop {
            if r.expires_at.is_some() {
                start.get_or_insert(parse_time(&r.created_at)?);
            }
            if start.is_some() {
                old |= !r.disks_end;
            }
            let Some(child) = next.remove(&r.id) else {
                break;
            };
            // Both sides of a resize are written together, at the same
            // second, while the previous lease is still live.
            if r.released_at.as_ref() != Some(&child.created_at)
                || r.silent
                || !r.retain.is_empty()
                || r.expires_at
                    .as_ref()
                    .is_some_and(|at| at <= &child.created_at)
            {
                return None;
            }
            r = child;
        }
        let Some(start) = start else {
            continue;
        };
        let expiry = r.expires_at.as_deref().and_then(parse_time);
        let release = r.released_at.as_deref().and_then(parse_time);
        let explicit = !r.silent && release.is_some_and(|at| expiry.is_none_or(|e| at < e));
        // A failed replacement has no expiry. Its last known instant
        // marks an open hold until another lease takes it over.
        let open = expiry.is_none() && !explicit;
        let end = if explicit {
            release?
        } else if let Some(at) = expiry {
            at
        } else {
            release.unwrap_or(parse_time(&r.created_at)?)
        };
        spans.push(Span {
            start,
            end,
            open,
            old,
            by_clock: !explicit && expiry.is_some(),
            retain: if explicit { &r.retain } else { &[] },
        });
    }
    // Every successor was consumed exactly once, or a link points
    // outside this host's history or forms a cycle.
    if !next.is_empty() {
        return None;
    }
    Some(History {
        spans,
        live,
        pending,
    })
}

struct Hold {
    end: Option<i64>,
    open: bool,
    old: bool,
    by_clock: bool,
    keep: BTreeSet<String>,
}

fn latest(mut spans: Vec<Span<'_>>) -> Hold {
    spans.sort_unstable_by_key(|s| (s.start, s.open));
    let mut end = None;
    let mut open_since = None;
    let mut old = false;
    let mut by_clock = false;
    let mut keep = BTreeSet::new();
    for span in spans {
        // At a tie the file cannot show a gap. Keep the union.
        if open_since.is_none() && end.is_some_and(|at| span.start > at) {
            keep.clear();
            by_clock = false;
            old = false;
        }
        // A sibling created and released in that second could have
        // finished before the resize. Only a later start proves otherwise.
        if open_since.is_some_and(|at| span.start > at) {
            open_since = None;
        }
        if span.open {
            open_since = Some(open_since.map_or(span.end, |at| span.end.max(at)));
        }
        end = Some(end.map_or(span.end, |at| span.end.max(at)));
        old |= span.old;
        by_clock |= span.by_clock;
        keep.extend(span.retain.iter().cloned());
    }
    Hold {
        end,
        open: open_since.is_some(),
        by_clock,
        old,
        keep,
    }
}

/// W13. After a due decision on these same rows, require EC2 time if
/// any part of that hold ran to expiry. A later release cannot make a
/// sibling's clock trustworthy. This query alone never permits a change.
pub fn end_needs_clock(leases: &[Record], host: &HostKey, now: i64) -> bool {
    history(leases, host, now, true).is_none_or(|history| latest(history.spans).by_clock)
}

fn decision(leases: &[Record], host: &HostKey, now: i64, before_run: bool) -> Ends {
    let Some(history) = history(leases, host, now, before_run) else {
        return Ends::Never;
    };
    if history.live {
        return Ends::Live;
    }
    let hold = latest(history.spans);
    if history
        .pending
        .is_some_and(|created| hold.open || hold.end.is_none_or(|at| created <= at))
    {
        return Ends::Live;
    }
    match hold.end {
        Some(at) if !hold.old && !hold.open => {
            if now < at {
                Ends::At(at)
            } else {
                Ends::Due {
                    end: at,
                    keep: hold.keep,
                }
            }
        }
        _ => Ends::Never,
    }
}
