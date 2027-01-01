//! The project list (docs/state.md, The project list; D54, D191 P1 to P7): the projects that may
//! have a host made. [`add_project`] appends an entry. [`set_limits`] changes only a listed
//! project's five bounds. [`set_disks_end`] sets the terms for its future leases.

use crate::error::{Failure, HostsError, Invalid, ProjectsError};
use crate::folder;
use crate::json;
use crate::key::LINUX_ARM64;
use crate::paths::{agentspace_dir, projects_path};
use crate::registry::{HostsLock, REPLACE_WAIT, Writer};
use agentspace_state::{parse_time, validate_schema};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io::{ErrorKind, Read};
use std::path::Path;

/// The schema's name in agentspace-state.
const SCHEMA: &str = "projects.state";

/// One entry of the project list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The project, in the lease contract's normalized form.
    pub name: String,
    /// The date it was added, `YYYY-MM-DD`. Nothing compares it with the clock.
    pub approved: String,
    /// From v0.12, the entry's `platforms` (D91, D101; docs/state.md, The project list): `None`
    /// when the member is absent, which approves `linux/arm64` alone, and the approvals in the
    /// order they are stored when it is present, which approve exactly the platforms they name.
    pub platforms: Option<Vec<ApprovedPlatform>>,
    /// From v1.10, the entry's `repository` (D181 G3; docs/state.md, The project list): the
    /// project's one GitHub repository, `<owner>/<name>`, as stored, or `None` when the member is
    /// absent. Its form is the schema's; nothing here reaches GitHub.
    pub repository: Option<String>,
    /// All five effective limits, including defaults for omitted members.
    pub limits: ProjectLimits,
    /// Whether new leases take the disk terms of D265 H19. Absent on older entries.
    pub disks_end: bool,
}

/// The bounds Terry sets for one project (D261 G7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectLimits {
    pub most_hosts: usize,
    pub largest_size: String,
    pub gpus: Vec<String>,
    pub most_disk_gib: u64,
    pub most_copies: usize,
}

impl ProjectLimits {
    /// Defaults apply independently, even on a host whose project is no longer listed.
    pub fn defaults() -> Self {
        Self {
            most_hosts: 8,
            largest_size: "2xl".to_owned(),
            gpus: vec!["l4".to_owned()],
            most_disk_gib: 1024,
            most_copies: 10,
        }
    }

    /// The five members as seen by the CLI and by the keeper.
    pub fn json(&self) -> Value {
        json!({
            "most_hosts": self.most_hosts, "largest_size": self.largest_size,
            "gpus": self.gpus, "most_disk_gib": self.most_disk_gib, "most_copies": self.most_copies
        })
    }

    fn read(item: &Value) -> Result<Self, Invalid> {
        let mut limits = Self::defaults();
        // The schema accepts 8.0 too. All three integers fit exactly in f64 and u32.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The schema checked a whole number within u32"
        )]
        let count = |n: &Value| n.as_f64().map(|x| x as u32).ok_or(Invalid::Schema);
        if let Some(n) = item.get("most_hosts") {
            limits.most_hosts = count(n)? as usize;
        }
        if let Some(size) = item.get("largest_size") {
            limits.largest_size = size.as_str().ok_or(Invalid::Schema)?.to_owned();
        }
        if let Some(gpus) = item.get("gpus") {
            limits.gpus = gpus
                .as_array()
                .ok_or(Invalid::Schema)?
                .iter()
                .map(|gpu| gpu.as_str().map(str::to_owned).ok_or(Invalid::Schema))
                .collect::<Result<_, _>>()?;
        }
        if let Some(n) = item.get("most_disk_gib") {
            limits.most_disk_gib = u64::from(count(n)?);
        }
        if let Some(n) = item.get("most_copies") {
            limits.most_copies = count(n)? as usize;
        }
        Ok(limits)
    }
}

impl Projects {
    /// Effective bounds for a normalized project. This grants no platform approval.
    pub fn limits(&self, project: &str) -> ProjectLimits {
        self.projects
            .iter()
            .find(|p| p.name == project)
            .map_or_else(ProjectLimits::defaults, |p| p.limits.clone())
    }
}

/// One approval of an entry's `platforms`: a platform, and the date it was added to the entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedPlatform {
    /// The normalized platform approved, as stored. A reader never normalizes it.
    pub platform: String,
    /// The date that platform was added to the entry, `YYYY-MM-DD`.
    pub approved: String,
}

/// The project list. Its `version` is always 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projects {
    pub projects: Vec<Project>,
}

/// Whether a project is listed: an entry's `name` equals `project`, exactly. A name is never
/// normalized here. A listed project need not be approved for a given platform: that is
/// [`is_approved`].
pub fn is_listed(projects: &Projects, project: &str) -> bool {
    projects.projects.iter().any(|p| p.name == project)
}

/// Whether the list approves a host of `project` on `platform` (docs/state.md, "Which platforms an
/// entry approves"; D91, D101): the entry whose `name` equals `project` exactly, when it has no
/// `platforms`, approves `linux/arm64` alone, and when it has `platforms`, approves exactly the
/// platforms an approval's `platform` equals, exactly; `linux/arm64` is then approved only if it is
/// listed. A project with no entry is approved on no platform. Neither value is normalized here.
pub fn is_approved(projects: &Projects, project: &str, platform: &str) -> bool {
    projects
        .projects
        .iter()
        .find(|p| p.name == project)
        .is_some_and(|p| match &p.platforms {
            None => platform == LINUX_ARM64,
            Some(approvals) => approvals.iter().any(|a| a.platform == platform),
        })
}

/// A platform's place, from 1, in `project`'s entry: the number of the name a session connects to
/// (docs/state.md, "A project's stable alias", Its number; D194). It is the platform's place in the
/// entry's `platforms`, in the order they are stored, and 1 for `linux/arm64` when the entry has no
/// `platforms`. `None` when the project has no entry, or its entry does not list the platform.
/// Neither value is normalized here.
pub fn platform_place(projects: &Projects, project: &str, platform: &str) -> Option<usize> {
    let entry = projects.projects.iter().find(|p| p.name == project)?;
    match &entry.platforms {
        None => (platform == LINUX_ARM64).then_some(1),
        Some(approvals) => approvals
            .iter()
            .position(|a| a.platform == platform)
            .map(|i| i + 1),
    }
}

/// Reads the project list's bytes: a leading byte order mark and any JSON whitespace are accepted.
/// Bytes that are not UTF-8, a document that fails its schema, an object naming a member twice, two
/// entries of one `name`, two approvals of one entry naming one `platform`, and a date that names
/// no real day, an approval's as well as an entry's, each make it not valid.
pub fn parse(bytes: &[u8]) -> Result<Projects, Invalid> {
    let doc = json::parse(bytes)?;
    if validate_schema(SCHEMA, &doc) != Some(true) {
        return Err(Invalid::Schema);
    }
    let items = doc
        .get("projects")
        .and_then(Value::as_array)
        .ok_or(Invalid::Schema)?;
    let field = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or(Invalid::Schema)
    };
    let mut projects = Vec::with_capacity(items.len());
    for item in items {
        let platforms = match item.get("platforms") {
            None => None,
            Some(list) => Some(
                list.as_array()
                    .ok_or(Invalid::Schema)?
                    .iter()
                    .map(|a| {
                        Ok(ApprovedPlatform {
                            platform: field(a, "platform")?,
                            approved: field(a, "approved")?,
                        })
                    })
                    .collect::<Result<Vec<_>, Invalid>>()?,
            ),
        };
        let repository = match item.get("repository") {
            None => None,
            Some(_) => Some(field(item, "repository")?),
        };
        let name = field(item, "name")?;
        let limits = ProjectLimits::read(item)?;
        projects.push(Project {
            name,
            approved: field(item, "approved")?,
            platforms,
            repository,
            limits,
            disks_end: item.get("disks_end").is_some(),
        });
    }
    let mut seen = HashSet::new();
    if !projects.iter().all(|p| seen.insert(p.name.as_str())) {
        return Err(Invalid::RepeatedName);
    }
    for p in &projects {
        let mut seen = HashSet::new();
        if !p
            .platforms
            .iter()
            .flatten()
            .all(|a| seen.insert(a.platform.as_str()))
        {
            return Err(Invalid::RepeatedPlatform);
        }
    }
    // A date is a real day when it is one at midnight of the contract's time form, counted in the
    // proleptic Gregorian calendar.
    let real_day = |date: &str| parse_time(&format!("{date}T00:00:00Z")).is_some();
    if !projects.iter().all(|p| {
        real_day(&p.approved) && p.platforms.iter().flatten().all(|a| real_day(&a.approved))
    }) {
        return Err(Invalid::DateNamesNoDay);
    }
    Ok(Projects { projects })
}

/// Reads `<home>\.agentspace\projects.json`, sharing read, write and delete. It takes no lock and
/// writes nothing. A missing file, and a missing `.agentspace`, list nothing. Something at the path
/// that is not a file, a file that cannot be opened or read, and a file that is not valid list
/// nothing either, but are errors (docs/state.md).
pub fn read_projects(home: &Path) -> Result<Projects, HostsError> {
    match read_bytes(home).map_err(HostsError::Unreadable)? {
        Some(bytes) => parse(&bytes).map_err(HostsError::NotValid),
        None => Ok(Projects {
            projects: Vec::new(),
        }),
    }
}

/// The project list's bytes, or `None` when there is no file, which only a missing file gives.
fn read_bytes(home: &Path) -> Result<Option<Vec<u8>>, Failure> {
    if folder::is_blocked(&agentspace_dir(home)) {
        return Err(Failure::FolderIsAFile);
    }
    let path = projects_path(home);
    let mut file = match agentspace_state::open_state(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) if path.is_dir() => return Err(Failure::NotAFile),
        Err(_) => return Err(Failure::CannotOpen),
    };
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(Failure::NotAFile);
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|_| Failure::CannotRead)?;
    Ok(Some(bytes))
}

/// What [`add_project`] adds: an entry's values, each already in the form the list holds it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewProject<'a> {
    /// The project's normalized name.
    pub name: &'a str,
    /// The day it is added, `YYYY-MM-DD`, which is each platform's date too.
    pub approved: &'a str,
    /// Its normalized platforms, at least one, in the order to write them.
    pub platforms: &'a [String],
    /// Its GitHub repository, `<owner>/<name>`.
    pub repository: &'a str,
}

impl NewProject<'_> {
    /// The entry, its members in the order of docs/state.md's table. `platforms` is left out for
    /// `linux/arm64` alone, which an entry without it approves.
    fn entry(&self) -> Value {
        let mut entry = Map::new();
        entry.insert("name".to_string(), json!(self.name));
        entry.insert("approved".to_string(), json!(self.approved));
        if self.platforms != [LINUX_ARM64] {
            let approvals: Vec<Value> = self
                .platforms
                .iter()
                .map(|platform| json!({"platform": platform, "approved": self.approved}))
                .collect();
            entry.insert("platforms".to_string(), Value::Array(approvals));
        }
        entry.insert("repository".to_string(), json!(self.repository));
        entry.insert("disks_end".to_string(), Value::Bool(true));
        Value::Object(entry)
    }
}

/// Adds one entry at the end of the project list, and changes no other: each keeps its members,
/// their order and their values (docs/state.md, The project list, "Who writes it"; D191 P2). `_held`
/// is the proof that the caller holds the host registry lock; it is not checked against `home`.
///
/// The file is read again under the lock. A missing one starts a list; one that cannot be read or is
/// not valid is an error, and MUST NOT be written over. A project that is listed is
/// [`ProjectsError::AlreadyListed`]. The new list is checked as a reader checks it before anything is
/// written, then replaced atomically, as the host registry is: compact JSON and one LF.
pub fn add_project(
    home: &Path,
    project: &NewProject<'_>,
    held: &HostsLock,
) -> Result<(), ProjectsError> {
    add_with(
        home,
        project,
        held,
        &mut agentspace_state::write_atomically_within,
    )
}

/// [`add_project`] over `writer`, which a test passes in place of agentspace-state's.
fn add_with(
    home: &Path,
    project: &NewProject<'_>,
    _held: &HostsLock,
    writer: &mut Writer,
) -> Result<(), ProjectsError> {
    let mut doc = match read_bytes(home).map_err(ProjectsError::Unreadable)? {
        None => json!({"version": 0, "projects": []}),
        Some(bytes) => {
            let listed = parse(&bytes).map_err(ProjectsError::NotValid)?;
            if is_listed(&listed, project.name) {
                return Err(ProjectsError::AlreadyListed);
            }
            json::parse(&bytes).map_err(ProjectsError::NotValid)?
        }
    };
    doc.get_mut("projects")
        .and_then(Value::as_array_mut)
        .ok_or(ProjectsError::NotValid(Invalid::Schema))?
        .push(project.entry());
    let mut bytes = doc.to_string().into_bytes();
    bytes.push(b'\n');
    parse(&bytes).map_err(|why| ProjectsError::Unwritable(Failure::ChangeNotValid(why)))?;
    folder::ensure(&agentspace_dir(home)).map_err(ProjectsError::Unwritable)?;
    writer(&projects_path(home), &bytes, REPLACE_WAIT)
        .map_err(|why| ProjectsError::Unwritable(Failure::from(why)))
}

/// Set the disk terms of one listed project for future leases (D265 H19).
/// The caller holds the lease lock and then the registry lock through the
/// change. A missing entry returns `None`. A repeat leaves the bytes alone.
pub fn set_disks_end(
    home: &Path,
    project: &str,
    enabled: bool,
    _held: &HostsLock,
) -> Result<Option<()>, HostsError> {
    let Some(bytes) = read_bytes(home).map_err(HostsError::Unreadable)? else {
        return Ok(None);
    };
    let old = parse(&bytes).map_err(HostsError::NotValid)?;
    let Some(index) = old.projects.iter().position(|p| p.name == project) else {
        return Ok(None);
    };
    if old.projects[index].disks_end != enabled {
        let mut doc = json::parse(&bytes).map_err(HostsError::NotValid)?;
        let entry = doc["projects"][index]
            .as_object_mut()
            .ok_or(HostsError::NotValid(Invalid::Schema))?;
        if enabled {
            entry.insert("disks_end".to_owned(), Value::Bool(true));
        } else {
            entry.shift_remove("disks_end");
        }
        let mut bytes = doc.to_string().into_bytes();
        bytes.push(b'\n');
        parse(&bytes).map_err(|why| HostsError::Unwritable(Failure::ChangeNotValid(why)))?;
        agentspace_state::write_atomically_within(&projects_path(home), &bytes, REPLACE_WAIT)
            .map_err(|why| HostsError::Unwritable(Failure::from(why)))?;
    }
    Ok(Some(()))
}

/// Change only limit fields of one listed project. The registry lock covers
/// the read, validation of the whole new list, and its atomic replacement.
pub fn set_limits(
    home: &Path,
    state_dir: &Path,
    project: &str,
    changes: &Map<String, Value>,
) -> Result<Option<ProjectLimits>, HostsError> {
    let _held = crate::lock(home)?;
    let Some(bytes) = read_bytes(home).map_err(HostsError::Unreadable)? else {
        return Ok(None);
    };
    let old = parse(&bytes).map_err(HostsError::NotValid)?;
    let Some(index) = old.projects.iter().position(|p| p.name == project) else {
        return Ok(None);
    };
    let invalid = || HostsError::NotValid(Invalid::Schema);
    let mut doc = json::parse(&bytes).map_err(HostsError::NotValid)?;
    let entry = doc["projects"][index].as_object_mut().ok_or_else(invalid)?;
    let current = &old.projects[index].limits;
    let allowed = current.json();
    for (field, value) in changes {
        if allowed.get(field).is_none() {
            return Err(invalid());
        }
        entry.insert(field.clone(), value.clone());
    }
    let mut bytes = doc.to_string().into_bytes();
    bytes.push(b'\n');
    let updated = parse(&bytes).map_err(HostsError::NotValid)?.limits(project);
    if &updated != current {
        // Account for any previous successful edit, even on a change back.
        crate::limit_requests::forget_old_bounds(state_dir, project, current)
            .map_err(|_| HostsError::Unwritable(Failure::CannotOpen))?;
        agentspace_state::write_atomically_within(&projects_path(home), &bytes, REPLACE_WAIT)
            .map_err(|e| HostsError::Unwritable(Failure::from(e)))?;
    }
    Ok(Some(updated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_state::WriteFailure;
    use std::fs;

    fn put(home: &Path, bytes: &[u8]) {
        fs::create_dir_all(agentspace_dir(home)).unwrap();
        fs::write(projects_path(home), bytes).unwrap();
    }

    /// On Windows a file that is being replaced is not there for a moment, with the writer's temporary file
    /// beside it: a file that could not be read, and never a list with no projects.
    #[test]
    fn a_list_that_is_being_replaced_is_never_one_with_no_projects() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(agentspace_dir(t.path())).unwrap();
        let temporary =
            agentspace_dir(t.path()).join("projects.json.0123456789abcdef0123456789abcdef.tmp");
        fs::write(&temporary, b"{}").unwrap();
        assert_eq!(
            read_projects(t.path()).unwrap_err(),
            HostsError::Unreadable(Failure::CannotOpen)
        );
        fs::remove_file(temporary).unwrap();
        assert!(read_projects(t.path()).unwrap().projects.is_empty());
    }

    #[test]
    fn a_missing_file_or_folder_lists_nothing() {
        let t = tempfile::tempdir().unwrap();
        let none = read_projects(t.path()).unwrap();
        assert!(none.projects.is_empty());
        assert!(!is_listed(&none, "agentspace"));
        assert!(!agentspace_dir(t.path()).exists());
    }

    #[test]
    fn a_listed_project_is_found_by_its_exact_name_only() {
        let t = tempfile::tempdir().unwrap();
        put(
            t.path(),
            b"\xEF\xBB\xBF {\"version\":0,\r\n \"projects\":[{\"name\":\"agentspace\",\"approved\":\"2026-11-20\"}]}",
        );
        let list = read_projects(t.path()).unwrap();
        assert_eq!(list.projects.len(), 1);
        assert_eq!(list.projects[0].approved, "2026-11-20");
        assert!(is_listed(&list, "agentspace"));
        for other in ["Agentspace", "agentspace ", "agentspac", "swimcoach", ""] {
            assert!(!is_listed(&list, other), "{other:?}");
        }
    }

    #[test]
    fn host_limit_defaults_to_eight_and_accepts_only_integers_from_one_to_five_hundred() {
        let list = |member: &str| {
            let doc = format!(
                r#"{{"version":0,"projects":[{{"name":"demo","approved":"2026-12-30"{member}}}]}}"#
            );
            parse(doc.as_bytes())
        };
        assert_eq!(list("").unwrap().projects[0].limits.most_hosts, 8);
        for (value, limit) in [("1", 1), ("100", 100), ("12.0", 12), ("500", 500)] {
            let doc = list(&format!(r#","most_hosts":{value}"#)).unwrap();
            assert_eq!(doc.projects[0].limits.most_hosts, limit);
        }
        for value in ["0", "-1", "501", "1.5", "null", "false", r#""2""#] {
            assert_eq!(
                list(&format!(r#","most_hosts":{value}"#)),
                Err(Invalid::Schema)
            );
        }
    }

    #[test]
    fn a_date_in_the_future_is_valid_and_a_leap_day_counts() {
        for date in ["2999-12-31", "2028-02-29", "2000-02-29"] {
            let doc = format!(r#"{{"version":0,"projects":[{{"name":"a","approved":"{date}"}}]}}"#);
            assert!(parse(doc.as_bytes()).is_ok(), "{date}");
        }
    }

    #[test]
    fn each_refusal_is_an_error_with_its_reason() {
        let cases: [(&str, Invalid); 9] = [
            (
                r#"{"version":0,"projects":[{"name":"a","approved":"2026-02-30"}]}"#,
                Invalid::DateNamesNoDay,
            ),
            (
                r#"{"version":0,"projects":[{"name":"a","approved":"2026-04-31"}]}"#,
                Invalid::DateNamesNoDay,
            ),
            (
                r#"{"version":0,"projects":[{"name":"a","approved":"2026-02-29"}]}"#,
                Invalid::DateNamesNoDay,
            ),
            (
                r#"{"version":0,"projects":[{"name":"a","approved":"2026-11-20"},{"name":"a","approved":"2026-11-21"}]}"#,
                Invalid::RepeatedName,
            ),
            (
                r#"{"version":0,"projects":[{"name":"A","approved":"2026-11-20"}]}"#,
                Invalid::Schema,
            ),
            (r#"{"version":1,"projects":[]}"#, Invalid::Schema),
            (r#"{"version":0,"projects":["a"]}"#, Invalid::Schema),
            (
                r#"{"version":0,"projects":[{"name":"a","name":"a","approved":"2026-11-20"}]}"#,
                Invalid::RepeatedMember,
            ),
            (
                r#"{"version":0,"projects":[{"name":"a","approved":"2026-11-20T00:00:00Z"}]}"#,
                Invalid::Schema,
            ),
        ];
        for (text, why) in cases {
            let t = tempfile::tempdir().unwrap();
            put(t.path(), text.as_bytes());
            assert_eq!(
                read_projects(t.path()),
                Err(HostsError::NotValid(why)),
                "{text}"
            );
        }
        let t = tempfile::tempdir().unwrap();
        put(t.path(), b"\xFF\xFE");
        assert_eq!(
            read_projects(t.path()),
            Err(HostsError::NotValid(Invalid::NotUtf8))
        );
    }

    // The platforms an entry approves (docs/state.md, The project list; D91, D101, pin P4).

    const WITH_PLATFORMS: &str = r#"{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-26"},{"platform":"windows/amd64","approved":"2026-11-26"}]},{"name":"other","approved":"2026-11-21"},{"name":"amd-only","approved":"2026-11-21","platforms":[{"platform":"linux/amd64","approved":"2026-11-26"}]}]}"#;

    #[test]
    fn an_entry_without_platforms_approves_linux_arm64_alone() {
        let list = parse(br#"{"version":0,"projects":[{"name":"other","approved":"2026-11-21"}]}"#)
            .unwrap();
        assert_eq!(list.projects[0].platforms, None);
        assert!(is_approved(&list, "other", "linux/arm64"));
        for p in [
            "linux/amd64",
            "windows/amd64",
            "linux/arm64/v8",
            "Linux/arm64",
            "",
        ] {
            assert!(!is_approved(&list, "other", p), "{p:?}");
        }
        assert!(!is_approved(&list, "nobody", "linux/arm64"));
    }

    #[test]
    fn an_entry_with_platforms_approves_exactly_those_it_lists() {
        let list = parse(WITH_PLATFORMS.as_bytes()).unwrap();
        assert_eq!(
            list.projects[0].platforms.as_deref().map(<[_]>::len),
            Some(3)
        );
        assert_eq!(
            list.projects[0].platforms.as_ref().unwrap()[1],
            ApprovedPlatform {
                platform: "linux/amd64".to_string(),
                approved: "2026-11-26".to_string()
            }
        );
        for p in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            assert!(is_approved(&list, "agentspace", p), "{p}");
        }
        // linux/arm64 is approved only if listed, whatever the entry's `approved` says.
        assert!(is_approved(&list, "amd-only", "linux/amd64"));
        assert!(!is_approved(&list, "amd-only", "linux/arm64"));
        assert!(!is_approved(&list, "agentspace", "linux/amd64 "));
        assert!(is_listed(&list, "amd-only"));
    }

    #[test]
    fn a_platform_with_a_variant_may_be_approved_and_is_compared_exactly() {
        let list = parse(br#"{"version":0,"projects":[{"name":"a","approved":"2026-11-20","platforms":[{"platform":"linux/amd64/v3","approved":"2026-11-27"}]}]}"#).unwrap();
        assert!(is_approved(&list, "a", "linux/amd64/v3"));
        assert!(!is_approved(&list, "a", "linux/amd64"));
        assert!(!is_approved(&list, "a", "linux/arm64"));
    }

    #[test]
    fn each_platforms_refusal_is_an_error_with_its_reason() {
        let entry = |platforms: &str| {
            format!(
                r#"{{"version":0,"projects":[{{"name":"a","approved":"2026-11-20","platforms":{platforms}}}]}}"#
            )
        };
        let cases: [(String, Invalid); 9] = [
            (
                entry(
                    r#"[{"platform":"example/one","approved":"2026-11-20"},{"platform":"example/one","approved":"2026-11-21"}]"#,
                ),
                Invalid::RepeatedPlatform,
            ),
            (
                entry(
                    r#"[{"platform":"linux/amd64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-21"}]"#,
                ),
                Invalid::Schema,
            ),
            (
                entry(r#"[{"platform":"linux/amd64","approved":"2026-02-30"}]"#),
                Invalid::DateNamesNoDay,
            ),
            (entry("[]"), Invalid::Schema),
            (entry("null"), Invalid::Schema),
            (entry(r#"["linux/arm64"]"#), Invalid::Schema),
            (
                entry(r#"[{"platform":"linux/aarch64","approved":"2026-11-20"}]"#),
                Invalid::Schema,
            ),
            (
                entry(r#"[{"platform":"linux/arm64","approved":"2026-11-20","note":"x"}]"#),
                Invalid::Schema,
            ),
            (
                entry(
                    r#"[{"platform":"linux/arm64","platform":"linux/arm64","approved":"2026-11-20"}]"#,
                ),
                Invalid::RepeatedMember,
            ),
        ];
        for (text, why) in cases {
            assert_eq!(parse(text.as_bytes()), Err(why), "{text}");
        }
    }

    #[test]
    fn a_folder_at_the_path_is_an_error_not_an_empty_list() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(projects_path(t.path())).unwrap();
        assert_eq!(
            read_projects(t.path()),
            Err(HostsError::Unreadable(Failure::NotAFile))
        );
    }

    // The list's one writer (docs/state.md, The project list, "Who writes it"; D191 P2).

    fn add(home: &Path, project: &NewProject<'_>) -> Result<(), ProjectsError> {
        let held = crate::registry::lock(home).unwrap();
        add_project(home, project, &held)
    }

    fn bytes(home: &Path) -> Vec<u8> {
        fs::read(projects_path(home)).unwrap()
    }

    fn text(home: &Path) -> String {
        String::from_utf8(bytes(home)).unwrap()
    }

    fn platforms(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| p.to_string()).collect()
    }

    /// `demo`, on `platforms`, in `Example/demo`.
    fn demo(platforms: &[String]) -> NewProject<'_> {
        NewProject {
            name: "demo",
            approved: "2026-12-23",
            platforms,
            repository: "Example/demo",
        }
    }

    #[test]
    fn a_first_entry_starts_the_list_and_platforms_is_written_unless_it_is_linux_arm64_alone() {
        for (given, member) in [
            (platforms(&["linux/arm64"]), ""),
            (
                platforms(&["linux/amd64"]),
                r#""platforms":[{"platform":"linux/amd64","approved":"2026-12-23"}],"#,
            ),
            (
                platforms(&["windows/amd64", "linux/arm64"]),
                r#""platforms":[{"platform":"windows/amd64","approved":"2026-12-23"},{"platform":"linux/arm64","approved":"2026-12-23"}],"#,
            ),
        ] {
            let t = tempfile::tempdir().unwrap();
            add(t.path(), &demo(&given)).unwrap();
            assert_eq!(
                text(t.path()),
                format!(
                    "{{\"version\":0,\"projects\":[{{\"name\":\"demo\",\"approved\":\"2026-12-23\",{member}\"repository\":\"Example/demo\",\"disks_end\":true}}]}}\n"
                )
            );
            let list = read_projects(t.path()).unwrap();
            assert!(list.projects[0].disks_end);
            for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
                assert_eq!(
                    is_approved(&list, "demo", platform),
                    given.iter().any(|p| p == platform),
                    "{platform}"
                );
            }
        }
    }

    #[test]
    fn disk_terms_require_an_explicit_true_and_default_to_the_old_terms() {
        let entry = json!({"name":"demo","approved":"2026-12-23"});
        let mut list = json!({"version":0,"projects":[entry]});
        assert!(!parse(&serde_json::to_vec(&list).unwrap()).unwrap().projects[0].disks_end);
        for value in [json!(false), json!(null), json!("true"), json!(1)] {
            list["projects"][0]["disks_end"] = value;
            assert!(parse(&serde_json::to_vec(&list).unwrap()).is_err());
        }
    }

    #[test]
    fn a_later_entry_goes_last_and_every_other_keeps_its_members_and_their_order() {
        let t = tempfile::tempdir().unwrap();
        put(
            t.path(),
            b"\xEF\xBB\xBF\t{ \"projects\":[ {\"approved\":\"2026-11-20\",\r\n\"platforms\":[{\"approved\":\"2026-11-21\",\"platform\":\"linux/amd64/v3\"}],\"repository\":\"a/B.c\",\"name\":\"one\"}, {\"name\":\"two\",\"approved\":\"2999-12-31\"}],\n\"version\": 0 } \n",
        );
        add(t.path(), &demo(&platforms(&["linux/arm64"]))).unwrap();
        assert_eq!(
            text(t.path()),
            "{\"projects\":[{\"approved\":\"2026-11-20\",\"platforms\":[{\"approved\":\"2026-11-21\",\"platform\":\"linux/amd64/v3\"}],\"repository\":\"a/B.c\",\"name\":\"one\"},{\"name\":\"two\",\"approved\":\"2999-12-31\"},{\"name\":\"demo\",\"approved\":\"2026-12-23\",\"repository\":\"Example/demo\",\"disks_end\":true}],\"version\":0}\n"
        );
    }

    #[test]
    fn a_list_that_is_not_valid_or_has_the_project_is_never_written_over() {
        for (before, why) in [
            (&b""[..], ProjectsError::NotValid(Invalid::NotJson)),
            (b"\xFF", ProjectsError::NotValid(Invalid::NotUtf8)),
            (
                br#"{"version":1,"projects":[]}"#,
                ProjectsError::NotValid(Invalid::Schema),
            ),
            (
                br#" {"version":0,"projects":[{"name":"demo","approved":"2026-11-20"}]}"#,
                ProjectsError::AlreadyListed,
            ),
        ] {
            let t = tempfile::tempdir().unwrap();
            put(t.path(), before);
            assert_eq!(add(t.path(), &demo(&platforms(&["linux/arm64"]))), Err(why));
            assert_eq!(bytes(t.path()), before);
        }
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(projects_path(t.path())).unwrap();
        assert_eq!(
            add(t.path(), &demo(&platforms(&["linux/arm64"]))),
            Err(ProjectsError::Unreadable(Failure::NotAFile))
        );
    }

    #[test]
    fn an_entry_that_would_not_be_valid_is_refused_before_anything_is_written() {
        let arm = platforms(&["linux/arm64"]);
        let twice = platforms(&["linux/amd64", "linux/amd64"]);
        for (project, why) in [
            (
                NewProject {
                    repository: "no-owner",
                    ..demo(&arm)
                },
                Invalid::Schema,
            ),
            (
                NewProject {
                    approved: "2026-02-30",
                    ..demo(&arm)
                },
                Invalid::DateNamesNoDay,
            ),
            (demo(&twice), Invalid::Schema),
            (demo(&[]), Invalid::Schema),
        ] {
            let t = tempfile::tempdir().unwrap();
            assert_eq!(
                add(t.path(), &project),
                Err(ProjectsError::Unwritable(Failure::ChangeNotValid(why)))
            );
            assert!(!projects_path(t.path()).exists());
        }
    }

    #[test]
    fn a_write_that_fails_is_an_error_and_the_write_waits_as_the_registrys_does() {
        let t = tempfile::tempdir().unwrap();
        let before = br#"{"version":0,"projects":[{"name":"one","approved":"2026-11-20"}]}"#;
        put(t.path(), before);
        let held = crate::registry::lock(t.path()).unwrap();
        let mut seen = Vec::new();
        let mut failing = |path: &Path, _: &[u8], wait: std::time::Duration| {
            seen.push((path.to_path_buf(), wait));
            Err(WriteFailure::StayedInUse(32))
        };
        assert_eq!(
            add_with(
                t.path(),
                &demo(&platforms(&["linux/arm64"])),
                &held,
                &mut failing
            ),
            Err(ProjectsError::Unwritable(Failure::CannotWrite(
                WriteFailure::StayedInUse(32)
            )))
        );
        assert_eq!(seen, [(projects_path(t.path()), REPLACE_WAIT)]);
        assert_eq!(bytes(t.path()), before);
    }

    #[test]
    fn no_error_of_the_list_speaks_of_the_host_registry() {
        for (error, words) in [
            (
                ProjectsError::Unreadable(Failure::CannotOpen),
                "The project list could not be read: the file could not be opened.",
            ),
            (
                ProjectsError::NotValid(Invalid::NotJson),
                "The project list could not be read: it is not JSON.",
            ),
            (
                ProjectsError::AlreadyListed,
                "The project is on the project list already.",
            ),
            (
                ProjectsError::Unwritable(Failure::CannotWrite(WriteFailure::CannotReplace(5))),
                if cfg!(windows) {
                    "The project list could not be written: the file could not be replaced: Windows error 5."
                } else {
                    "The project list could not be written: the file could not be replaced: error 5."
                },
            ),
        ] {
            assert_eq!(error.to_string(), words);
        }
    }
}
