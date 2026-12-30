//! `project create` (lease-api.md, `agentspace project create`; docs/state.md, The project list;
//! D191 P1 to P7; E1.13-T01-S06, #0510).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **It adds one entry to the project list, or finds the project there and changes nothing**, and
//!   then takes the GitHub token's step.
//! - **It reads the list, decides and writes under the host registry lock**, a repeat too. **The lock
//!   MUST be let go before the token's step**, which waits for a person.
//! - **It makes no AWS call, checks no sign-in, asks no driver and reads no lease record.**
//! - **The token is held only to see that it can be read.** It MUST NOT be printed, logged, passed as
//!   an argument or written: the installed operator's `github-token` alone stores it.
//! - **A token that is missing fails nothing**: it is one line on stderr, and `missing` in the
//!   document.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use agentspace_hosts::{
    Failure, HostsError, HostsLock, LINUX_ARM64, NewProject, Project, ProjectsError,
};
use agentspace_state::{GithubToken, OutputKind, StateFailure, format_time, validate_output};
use agentspace_values::{ValueCode, ValueError};
use serde_json::{Map, Value};

use super::support::{check_value, failed, flag, flags, home_dir, paths, value_error};
use crate::quote::quote_os;
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

const SUB: Sub = Sub::ProjectCreate;

/// The platforms a project MAY be given (lease-api.md, Platform, "Supported").
const PLATFORMS: [&str; 3] = [LINUX_ARM64, "linux/amd64", "windows/amd64"];

/// What the GitHub token's step reads and starts, which a test stands in for.
pub trait TokenStep {
    /// The project's stored token: `None` when none is stored, and an error when it cannot be used.
    fn stored(&self, home: &Path, project: &str) -> Result<Option<GithubToken>, StateFailure>;
    /// Whether stdin and stderr are both a console.
    fn at_console(&self) -> bool;
    /// Runs the operator's `github-token` for `project` and waits for its end, however long that
    /// takes. `own_exe` is this program's file. How it ended is seen in what is stored after it.
    fn run_operator(&self, own_exe: &Path, project: &str);
}

/// The program's own: the token store, the process's console, and the operator installed beside it.
pub struct Installed;

impl TokenStep for Installed {
    fn stored(&self, home: &Path, project: &str) -> Result<Option<GithubToken>, StateFailure> {
        agentspace_state::github_token(home, project)
    }

    fn at_console(&self) -> bool {
        crate::console::is_present()
    }

    fn run_operator(&self, own_exe: &Path, project: &str) {
        let Some(program) = operator_beside(own_exe) else {
            return;
        };
        let mut cmd = Command::new(program);
        cmd.args(["github-token", "-Project", project])
            .stdin(Stdio::inherit())
            // Stdout holds this command's one document and nothing else.
            .stdout(Stdio::from(std::io::stderr()))
            .stderr(Stdio::inherit());
        agentspace_run::prepare_child_env(&mut cmd);
        if let Ok(mut child) = agentspace_run::start_guarded(&mut cmd) {
            let _ = child.wait();
        }
    }
}

/// The operator beside this program. A path that is not full names none, since it would be looked for
/// on the `PATH`.
pub(super) fn operator_beside(own_exe: &Path) -> Option<PathBuf> {
    let program = own_exe.parent()?.join("agentspace-operator.exe");
    program.is_absolute().then_some(program)
}

/// `project create <name>`: the values, the home folder, the list under the host registry lock, the
/// entry found or added, and, once the lock is let go, the token's step.
pub fn create(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    create_locking(cmd, world, &agentspace_hosts::lock)
}

/// [`create`] with the lock's taker given, so that a test of a held lock need not wait 30 seconds.
pub(super) fn create_locking(
    cmd: &ParsedCommand,
    world: &World<'_>,
    lock: &dyn Fn(&Path) -> Result<HostsLock, HostsError>,
) -> Result<Value, LeaseError> {
    let name = check_value(
        cmd.id.as_deref().unwrap_or_default(),
        "project",
        agentspace_values::new_project,
    )?;
    let mut platforms: Vec<String> = Vec::new();
    for value in flags(cmd, "platform") {
        let platform = check_value(value, "platform", supported_platform)?;
        if !platforms.contains(&platform) {
            platforms.push(platform);
        }
    }
    let given = flag(cmd, "repository");
    let repository = given
        .map(|value| check_value(value, "repository", agentspace_values::repository))
        .transpose()?;
    let paths = paths(world)?;
    let home = home_dir(&paths, SUB)?;

    let held = lock(home).map_err(list_error)?;
    let list = agentspace_hosts::read_projects(home).map_err(list_error)?;
    let (entry, created) = match list.projects.iter().find(|p| p.name == name) {
        Some(entry) => {
            agrees(entry, &platforms, given.zip(repository.as_deref()))?;
            (Entry::of(entry), false)
        }
        None => {
            if platforms.is_empty() {
                platforms.push(LINUX_ARM64.to_owned());
            }
            let repository = match repository {
                Some(repository) => repository,
                None => format!("{}/{name}", one_owner(&list.projects)?),
            };
            let entry = Entry {
                name,
                platforms,
                repository: Some(repository),
            };
            // Before the write, so that a document that could not be printed changes nothing.
            document(&entry, true, false)?;
            add(home, &entry, (world.now)(), &held)?;
            (entry, true)
        }
    };
    drop(held);
    let stored = token_step(world, home, &entry);
    document(&entry, created, stored)
}

/// A platform, normalized, that is one of the three supported (lease-api.md, Messages).
fn supported_platform(value: &str) -> Result<String, ValueError> {
    let platform = agentspace_values::platform(value)?;
    if PLATFORMS.contains(&platform.as_str()) {
        return Ok(platform);
    }
    Err(ValueError {
        code: ValueCode::InvalidValue,
        field: "platform",
        message: format!(
            "Platform {} is not one agentspace has. Use linux/arm64, linux/amd64 or windows/amd64.",
            agentspace_values::quote(value)
        ),
    })
}

/// A project's entry, as the document shows it.
struct Entry {
    name: String,
    platforms: Vec<String>,
    repository: Option<String>,
}

impl Entry {
    /// An entry of the list. One with no `platforms` approves `linux/arm64` alone.
    fn of(project: &Project) -> Entry {
        let platforms = match &project.platforms {
            Some(approvals) => approvals.iter().map(|a| a.platform.clone()).collect(),
            None => vec![LINUX_ARM64.to_owned()],
        };
        Entry {
            name: project.name.clone(),
            platforms,
            repository: project.repository.clone(),
        }
    }
}

/// Refuses what a repeat was given when it is not what the entry holds, the platforms first: they
/// MUST be exactly the entry's, in any order, and the repository the entry's, in any ASCII case
/// (D191 P5). `repository` is the value as given and as normalized.
fn agrees(
    project: &Project,
    platforms: &[String],
    repository: Option<(&OsStr, &str)>,
) -> Result<(), LeaseError> {
    let entry = Entry::of(project);
    let differs = |field: &'static str, what: String| {
        value_error(ValueError {
            code: ValueCode::InvalidValue,
            field,
            message: format!(
                "Project '{}' is already listed, {what}. Nothing was changed; agentspace's keeper \
                 changes an entry.",
                entry.name
            ),
        })
    };
    let same = platforms.len() == entry.platforms.len()
        && platforms.iter().all(|p| entry.platforms.contains(p));
    if !platforms.is_empty() && !same {
        return Err(differs(
            "platform",
            format!("for {}, and --platform differs", entry.platforms.join(", ")),
        ));
    }
    match (repository, &entry.repository) {
        (Some((_, given)), Some(listed)) if given.eq_ignore_ascii_case(listed) => Ok(()),
        (Some((value, _)), Some(listed)) => Err(differs(
            "repository",
            format!("with repository '{listed}', not {}", quote_os(value)),
        )),
        (Some(_), None) => Err(differs("repository", "with no repository".to_owned())),
        (None, _) => Ok(()),
    }
}

/// The one owner that every repository on the list has, in any ASCII case, spelled as the first entry
/// with a repository spells it (D191 P4). With none, or more than one, `--repository` is needed.
fn one_owner(projects: &[Project]) -> Result<&str, LeaseError> {
    let mut owners = projects
        .iter()
        .filter_map(|p| p.repository.as_deref()?.split_once('/'))
        .map(|(owner, _)| owner);
    let needed = |why: &str| LeaseError {
        code: ErrorCode::Usage,
        message: format!(
            "Option --repository is needed, as <owner>/<name>: {why}. Nothing was changed. Run \
             'agentspace project create --help'."
        ),
        field: Some("repository".to_owned()),
        lease_id: None,
        state: None,
    };
    let first = owners
        .next()
        .ok_or_else(|| needed("no listed project has a repository to take the owner from"))?;
    if owners.all(|owner| owner.eq_ignore_ascii_case(first)) {
        Ok(first)
    } else {
        Err(needed(
            "the listed projects' repositories have more than one owner",
        ))
    }
}

/// Adds the entry, dated the UTC day of `now`.
fn add(home: &Path, entry: &Entry, now: i64, held: &HostsLock) -> Result<(), LeaseError> {
    let time = format_time(now);
    let project = NewProject {
        name: &entry.name,
        approved: time.split('T').next().unwrap_or(&time),
        platforms: &entry.platforms,
        repository: entry.repository.as_deref().unwrap_or_default(),
    };
    agentspace_hosts::add_project(home, &project, held).map_err(|e| match e {
        ProjectsError::Unreadable(why) => list_failure("read", &why.to_string()),
        ProjectsError::NotValid(why) => list_failure("read", &why.to_string()),
        ProjectsError::Unwritable(Failure::ChangeNotValid(why)) => {
            list_failure("written", &format!("the change is not valid: {why}"))
        }
        ProjectsError::Unwritable(why) => list_failure("written", &why.to_string()),
        ProjectsError::AlreadyListed => list_failure("written", "the project is on it already"),
    })
}

/// A failure of the lock or of the list's read (lease-api.md, Messages).
fn list_error(e: HostsError) -> LeaseError {
    match e {
        HostsError::Busy => failed(
            SUB,
            "The project list is busy: another agentspace command held it for 30 seconds. Nothing \
             was changed; try again.",
        ),
        HostsError::CannotLock(why) => list_failure("locked", &why.to_string()),
        HostsError::Unreadable(why) => list_failure("read", &why.to_string()),
        HostsError::NotValid(why) => list_failure("read", &why.to_string()),
        // No lock and no read of the list gives another.
        _ => list_failure("read", "it could not be used"),
    }
}

/// `The project list could not be <done>: <why>.`
fn list_failure(done: &str, why: &str) -> LeaseError {
    failed(
        SUB,
        &format!("The project list could not be {done}: {why}. Nothing was changed."),
    )
}

/// The GitHub token's step (D191 P6, P7): whether the project's token is stored and can be read, once
/// a person at a console has been asked for one that is not. One that is not raises one line.
fn token_step(world: &World<'_>, home: &Path, entry: &Entry) -> bool {
    let name = &entry.name;
    if entry.repository.is_none() {
        crate::run::warn(format!(
            "agentspace project create: Project {name} has no repository on the project list, so no \
             GitHub token can be stored for it. Agentspace's keeper adds one."
        ));
        return false;
    }
    let mut missing = why_missing(world, home, name);
    if missing.is_some() && world.token.at_console() {
        world.token.run_operator(world.own_exe, name);
        missing = why_missing(world, home, name);
    }
    if let Some(why) = missing {
        crate::run::warn(format!(
            "agentspace project create: The GitHub token of {name} {why}. A lease works without it; \
             gh and git over https on the project's hosts wait for it. To store it, a person runs \
             this at a console: agentspace-operator github-token -Project {name}"
        ));
    }
    missing.is_none()
}

/// Why the project has no GitHub token to use, or `None` when it has one.
fn why_missing(world: &World<'_>, home: &Path, project: &str) -> Option<&'static str> {
    match world.token.stored(home, project) {
        Ok(Some(_)) => None,
        Ok(None) => Some("is not stored"),
        Err(_) => Some("cannot be used"),
    }
}

/// The command's document, checked against its schema (lease-api.md, `agentspace project create`).
fn document(entry: &Entry, created: bool, stored: bool) -> Result<Value, LeaseError> {
    let mut doc = Map::new();
    doc.insert("name".to_owned(), Value::from(entry.name.as_str()));
    doc.insert("created".to_owned(), Value::from(created));
    doc.insert("platforms".to_owned(), Value::from(entry.platforms.clone()));
    if let Some(repository) = &entry.repository {
        doc.insert("repository".to_owned(), Value::from(repository.as_str()));
    }
    let token = if stored { "stored" } else { "missing" };
    doc.insert("github_token".to_owned(), Value::from(token));
    let doc = Value::Object(doc);
    if validate_output(OutputKind::ProjectCreate, &doc) {
        Ok(doc)
    } else {
        Err(failed(SUB, "The project's document is not valid."))
    }
}
