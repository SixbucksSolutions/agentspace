//! Questions from refused requests, shared by placement and the keeper (D261 G7).
//! RFC 2119 keywords apply. Every reader and writer MUST hold hosts.lock.

use std::io::{self, ErrorKind};
use std::path::Path;

use serde_json::{Value, json};

use crate::ProjectLimits;

const FILE: &str = "limit-requests.json";

fn invalid() -> io::Error {
    io::Error::from(ErrorKind::InvalidData)
}

fn read(dir: &Path) -> io::Result<Value> {
    match agentspace_state::open_state(&dir.join(FILE)) {
        Ok(file) => Ok(serde_json::from_reader(file)?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

fn save(dir: &Path, doc: &Value) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    agentspace_state::write_atomically(&dir.join(FILE), &serde_json::to_vec(doc)?)
}

/// Remember the largest numeric request per limit. Sizes and GPU names are distinct questions.
/// A settings change starts a new set without losing undelivered questions.
/// No part of a command line, credential or AWS identifier is stored.
pub fn note_limit(
    dir: &Path,
    project: &str,
    limits: &ProjectLimits,
    member: &str,
    asked: &str,
    allowed: &str,
) -> io::Result<()> {
    let mut doc = read(dir)?;
    let entry = doc
        .as_object_mut()
        .ok_or_else(invalid)?
        .entry(project)
        .or_insert_with(|| json!({"next":1,"pending":[],"seen":[]}));
    let bounds = limits.json();
    if entry.get("limits") != Some(&bounds) {
        let obj = entry.as_object_mut().ok_or_else(invalid)?;
        obj.insert("limits".to_owned(), bounds);
        obj.insert("seen".to_owned(), json!([]));
    }
    let question = format!("{member} asked={asked} limit={allowed}");
    let seen = entry["seen"].as_array_mut().ok_or_else(invalid)?;
    if matches!(member, "most_hosts" | "most_disk_gib" | "most_copies") {
        let amount = asked.parse::<u64>().map_err(|_| invalid())?;
        let prefix = format!("{member} asked=");
        for old in seen.iter().filter_map(Value::as_str) {
            if let Some(text) = old.strip_prefix(&prefix) {
                let (count, _) = text.split_once(" limit=").ok_or_else(invalid)?;
                if count.parse::<u64>().map_err(|_| invalid())? >= amount {
                    return Ok(());
                }
            }
        }
        seen.retain(|old| !old.as_str().is_some_and(|s| s.starts_with(&prefix)));
    } else if seen.iter().any(|s| s == &question) {
        return Ok(());
    }
    seen.push(json!(question));
    let n = entry["next"].as_u64().ok_or_else(invalid)?;
    entry["next"] = json!(n.checked_add(1).ok_or_else(invalid)?);
    entry["pending"]
        .as_array_mut()
        .ok_or_else(invalid)?
        .push(json!({"number":n, "question":question}));
    save(dir, &doc)
}

/// Notice a *previous* completed change before a possible change back. The
/// proposed settings have not been written yet, so invalidating their predecessor
/// here would repeat questions after a failed write. An ordinary first edit
/// needs no journal write: note_limit compares the next request's effective limits.
pub(crate) fn forget_old_bounds(
    dir: &Path,
    project: &str,
    current: &ProjectLimits,
) -> io::Result<()> {
    let mut doc = read(dir)?;
    if let Some(entry) = doc.get_mut(project)
        && let Some(bounds) = entry.get("limits")
        && bounds != &current.json()
    {
        entry.as_object_mut().ok_or_else(invalid)?.remove("limits");
        save(dir, &doc)?;
    }
    Ok(())
}

/// Only the five known forms can become a log line. A damaged record never
/// supplies arbitrary text to the keeper's session.
fn valid_question(question: &str) -> bool {
    let Some((member, values)) = question.split_once(" asked=") else {
        return false;
    };
    let Some((asked, allowed)) = values.split_once(" limit=") else {
        return false;
    };
    match member {
        "most_hosts" | "most_disk_gib" | "most_copies" => [asked, allowed]
            .iter()
            .all(|s| s.parse::<u64>().is_ok_and(|n| n.to_string() == *s)),
        "largest_size" => [asked, allowed]
            .iter()
            .all(|s| matches!(*s, "xs" | "s" | "m" | "l" | "xl" | "2xl" | "4xl")),
        "gpus" => {
            matches!(asked, "l4" | "l40s")
                && matches!(allowed, "none" | "l4" | "l40s" | "l4,l40s" | "l40s,l4")
        }
        _ => false,
    }
}

/// Try once, without delaying a keeper pass for a busy registry. The callback
/// MUST count an already written line as delivered (a crash before the save).
pub fn deliver_limits(
    home: &Path,
    dir: &Path,
    mut deliver: impl FnMut(&str) -> io::Result<()>,
) -> io::Result<()> {
    if !dir.join(FILE).try_exists()? {
        return Ok(());
    }
    let Some(_held) = crate::try_lock(home).map_err(|_| invalid())? else {
        return Ok(());
    };
    let mut doc = read(dir)?;
    let mut changed = false;
    for (project, entry) in doc.as_object_mut().ok_or_else(invalid)? {
        if !crate::model::is_normalized_project(project) {
            return Err(invalid());
        }
        let pending = entry
            .get_mut("pending")
            .and_then(Value::as_array_mut)
            .ok_or_else(invalid)?;
        for request in pending.iter() {
            let number = request["number"].as_u64().ok_or_else(invalid)?;
            let question = request["question"]
                .as_str()
                .filter(|q| valid_question(q))
                .ok_or_else(invalid)?;
            deliver(&format!(
                "limit project={project} request={number} {question}"
            ))?;
        }
        changed |= !pending.is_empty();
        pending.clear();
    }
    if changed {
        save(dir, &doc)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_larger_number_repeats_a_question_until_a_change() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let _held = crate::lock(dir).unwrap();
        let mut limits = ProjectLimits::defaults();
        for (member, bound, large, small, more) in [
            ("most_hosts", "8", "10", "9", "11"),
            ("most_copies", "10", "12", "11", "13"),
            ("most_disk_gib", "1024", "1200", "1100", "1300"),
        ] {
            for asked in [large, small, large, more, small] {
                note_limit(dir, "demo", &limits, member, asked, bound).unwrap();
            }
        }
        let doc = read(dir).unwrap();
        assert_eq!(doc["demo"]["seen"].as_array().unwrap().len(), 3);
        let pending = doc["demo"]["pending"].as_array().unwrap();
        assert_eq!(pending.len(), 6);
        assert_eq!(
            pending[4]["question"],
            "most_disk_gib asked=1200 limit=1024"
        );
        assert_eq!(
            pending[5]["question"],
            "most_disk_gib asked=1300 limit=1024"
        );
        limits.most_hosts += 1;
        note_limit(dir, "demo", &limits, "most_disk_gib", "1100", "1024").unwrap();
        assert_eq!(read(dir).unwrap()["demo"]["next"], 8);
    }

    #[test]
    fn only_a_completed_change_allows_the_same_question_again() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path();
        let _held = crate::lock(dir).unwrap();
        let first = ProjectLimits::defaults();
        let mut second = first.clone();
        second.most_copies += 1;
        let ask = || note_limit(dir, "demo", &first, "most_hosts", "9", "8").unwrap();
        ask();
        // Prepare a change but do not write it, as on a failed rename.
        forget_old_bounds(dir, "demo", &first).unwrap();
        ask();
        assert_eq!(read(dir).unwrap()["demo"]["next"], 2);
        // A successful change followed by a change back, with no request between.
        forget_old_bounds(dir, "demo", &second).unwrap();
        ask();
        assert_eq!(read(dir).unwrap()["demo"]["next"], 3);
    }
}
