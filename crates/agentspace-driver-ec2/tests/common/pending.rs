//! Helpers for the EC2 driver's v0.07 tests (E0.07-T03-S01, #0150): a fake detached start, seeds
//! for the host registry, the project list and the lease state file, and the alias bytes a lease
//! has on a host.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every file lives in a throwaway folder
//! under the temp folder. A test MUST NOT start a real process, and MUST NOT print, log or format
//! the values of an environment a fake start captured: `Start` has no `Debug`, and an assertion
//! about a variable names it and never shows its value.
#![allow(
    dead_code,
    reason = "A test of a pending lease seeds only the files that its own case reads"
)]

use crate::common::{Fx, ID, now, parse_time};
use agentspace_detach::Detach;
use agentspace_driver_api::{Context, Failure, PlaceRequest, Placed};
use agentspace_driver_ec2::Ec2Driver;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[path = "../../../agentspace-hosts/tests/common/free_within.rs"]
mod free_within;
use free_within::{FREE_WITHIN, free_within};

// ---- Times --------------------------------------------------------------------------------------

/// A time in the contract's form, `YYYY-MM-DDTHH:MM:SSZ`.
pub fn iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The Unix seconds of a time in the contract's form.
pub fn epoch_of(text: &str) -> i64 {
    assert!(text.ends_with('Z'), "A time ends in Z: {text}");
    parse_time(text.trim_end_matches('Z'))
}

// ---- The fake detached start ----------------------------------------------------------------------

/// What a test sees of the world at the moment a start is made.
#[derive(Clone, Debug, Default)]
pub struct Observed {
    /// Whether `hosts.lock` could be taken from outside: the driver MUST have let it go.
    pub hosts_lock_free: bool,
    pub host_dir_exists: bool,
    pub provision_lock_exists: bool,
    pub provision_log_exists: bool,
    /// `hosts.json` as it was at the start, or none.
    pub hosts_json: Option<Vec<u8>>,
}

/// Looks at the throwaway home as a start would find it.
pub fn observe(home: &Path, project: &str) -> Observed {
    Observed {
        hosts_lock_free: free_within(FREE_WITHIN, || {
            agentspace_hosts::try_lock(home)
                .map(|l| l.is_some())
                .unwrap_or(false)
        }),
        host_dir_exists: agentspace_hosts::host_dir(home, project).is_dir(),
        provision_lock_exists: agentspace_hosts::host_run_lock_path(home, project).exists(),
        provision_log_exists: agentspace_hosts::host_log_path(home, project).exists(),
        hosts_json: fs::read(agentspace_hosts::hosts_path(home)).ok(),
    }
}

/// One start the driver made. It has no `Debug`: its environment is never printed.
#[derive(Clone)]
pub struct Start {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    env: Vec<(String, OsString)>,
    pub seen: Observed,
}

impl Start {
    /// The names of the variables the start was given, in upper case.
    pub fn env_names(&self) -> Vec<String> {
        self.env.iter().map(|(n, _)| n.to_uppercase()).collect()
    }

    /// What the process would have for `name`: the last pair of that name wins, and an empty value
    /// makes the variable absent.
    pub fn effective(&self, name: &str) -> Option<OsString> {
        let mut out = None;
        for (n, v) in &self.env {
            if n.eq_ignore_ascii_case(name) {
                out = if v.is_empty() { None } else { Some(v.clone()) };
            }
        }
        out
    }
}

type Probe = Arc<dyn Fn() -> Observed + Send + Sync>;

/// A `Detach` that starts nothing: it records each start, and can be told to look at the home
/// when one is made, to fail, or to take its time.
pub struct FakeDetach {
    starts: Mutex<Vec<Start>>,
    fail: Mutex<Option<String>>,
    probe: Mutex<Option<Probe>>,
    block: Mutex<Duration>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl FakeDetach {
    pub fn new() -> Arc<FakeDetach> {
        Arc::new(FakeDetach {
            starts: Mutex::new(Vec::new()),
            fail: Mutex::new(None),
            probe: Mutex::new(None),
            block: Mutex::new(Duration::ZERO),
        })
    }

    /// A fake that looks at `home` and `project`'s folder at the moment of each start.
    pub fn observing(home: &Path, project: &str) -> Arc<FakeDetach> {
        let d = FakeDetach::new();
        let (home, project) = (home.to_path_buf(), project.to_string());
        *locked(&d.probe) = Some(Arc::new(move || observe(&home, &project)));
        d
    }

    /// A fake whose every start fails with this reason, after it is recorded.
    pub fn failing(reason: &str) -> Arc<FakeDetach> {
        let d = FakeDetach::new();
        *locked(&d.fail) = Some(reason.to_string());
        d
    }

    /// A fake whose every start takes this long to return, after it is recorded.
    pub fn blocking(time: Duration) -> Arc<FakeDetach> {
        let d = FakeDetach::new();
        *locked(&d.block) = time;
        d
    }

    /// How many starts were made.
    pub fn count(&self) -> usize {
        locked(&self.starts).len()
    }

    /// Every start, in order.
    pub fn all(&self) -> Vec<Start> {
        locked(&self.starts).clone()
    }

    /// The one start, with a failure that says how many there were when there was not one.
    #[track_caller]
    pub fn only(&self) -> Start {
        let all = self.all();
        assert_eq!(
            all.len(),
            1,
            "Expected exactly one start, got {}",
            all.len()
        );
        all.into_iter().next().expect("One start")
    }
}

impl Detach for FakeDetach {
    fn start(
        &self,
        program: &Path,
        args: &[&str],
        cwd: &Path,
        env: &[(&str, &OsStr)],
    ) -> Result<(), String> {
        let probe = locked(&self.probe).clone();
        let seen = probe.map(|p| p()).unwrap_or_default();
        locked(&self.starts).push(Start {
            program: program.to_path_buf(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: cwd.to_path_buf(),
            env: env
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_os_string()))
                .collect(),
            seen,
        });
        let wait = *locked(&self.block);
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        match locked(&self.fail).clone() {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }
}

/// What a run's environment MUST be for a context (driver.md, The detached start; the architect's
/// amended pin of 2026-11-21): `USERPROFILE` is the context's home; `AGENTSPACE_STATE_DIR` is
/// present, and the context's `state_dir_env`, if and only if that is `Some`; `AGENTSPACE_SSH_DIR`
/// likewise with `ssh_dir_env`; `AGENTSPACE_PROXY_COMMAND` is the override exactly when there is
/// one; and no other variable is given. A failure names a variable and never shows a value.
#[track_caller]
pub fn assert_run_env(s: &Start, ctx: &Context) {
    let allowed = [
        "USERPROFILE",
        "AGENTSPACE_STATE_DIR",
        "AGENTSPACE_SSH_DIR",
        "AGENTSPACE_PROXY_COMMAND",
    ];
    for name in s.env_names() {
        assert!(
            allowed.contains(&name.as_str()),
            "The run was given a variable that is not one of the four: {name}"
        );
    }
    assert!(
        s.effective("USERPROFILE").as_deref() == Some(ctx.home.as_os_str()),
        "USERPROFILE is not the context's home"
    );
    assert!(
        s.effective("AGENTSPACE_STATE_DIR").as_deref()
            == ctx.state_dir_env.as_deref().map(Path::as_os_str),
        "AGENTSPACE_STATE_DIR is not present exactly when the CLI had it, with its value"
    );
    assert!(
        s.effective("AGENTSPACE_SSH_DIR").as_deref()
            == ctx.ssh_dir_env.as_deref().map(Path::as_os_str),
        "AGENTSPACE_SSH_DIR is not present exactly when the CLI had it, with its value"
    );
    assert!(
        s.effective("AGENTSPACE_PROXY_COMMAND").as_deref()
            == ctx.proxy_override.as_deref().map(OsStr::new),
        "AGENTSPACE_PROXY_COMMAND is not the context's override, exactly"
    );
}

// ---- The fixture ----------------------------------------------------------------------------------

impl Fx {
    /// A driver that starts through `detach`, and whose release, should a test make one, walks only
    /// inside a folder of the throwaway root that holds nothing (driver.md, "How it is checked").
    pub fn driver_with(&self, detach: &Arc<FakeDetach>) -> Ec2Driver {
        Ec2Driver::with_detach(detach.clone()).with_walk_under(self.root.join("no clients"))
    }

    /// Puts an empty `agentspace-operator.exe` beside the program and names it as the context's
    /// operator program. It is never run: the start is a fake's.
    pub fn install_operator(&mut self) -> PathBuf {
        let program = self.bin.join("agentspace-operator.exe");
        fs::write(&program, b"").unwrap();
        self.ctx.operator_program = Some(program.clone());
        program
    }

    /// An existing stand-in file with this extension, named as the context's operator program.
    pub fn install_stand_in(&mut self, ext: &str) -> PathBuf {
        let program = self.bin.join(format!("stand in.{ext}"));
        fs::write(&program, b"@exit /b 0\r\n").unwrap();
        self.ctx.operator_program = Some(program.clone());
        program
    }

    /// A state folder that is not the default, which does not exist yet.
    pub fn state_elsewhere(&mut self) -> PathBuf {
        let state = self.root.join("state dir");
        self.ctx.state_dir = state.clone();
        state
    }

    /// A supported request.
    pub fn req<'a>(&self, project: &'a str, id: &'a str, ttl: u32) -> PlaceRequest<'a> {
        self.request_for(project, id, "linux/arm64", "agent-linux", "m", ttl)
    }

    pub fn request_for<'a>(
        &self,
        project: &'a str,
        id: &'a str,
        platform: &'a str,
        profile: &'a str,
        size: &'a str,
        ttl: u32,
    ) -> PlaceRequest<'a> {
        PlaceRequest {
            id,
            project,
            platform,
            host: None,
            profile,
            size,
            ttl_seconds: ttl,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: &[],
            fast_scratch: false,
        }
    }

    /// Places a supported lease for `project` with a TTL of an hour.
    pub fn place_project(
        &self,
        driver: &Ec2Driver,
        project: &str,
        id: &str,
    ) -> Result<Placed, Failure> {
        use agentspace_driver_api::Driver;
        driver.place(&self.ctx, &self.req(project, id, 3600))
    }

    /// Places a supported lease for `project` of this size, with a TTL of an hour.
    pub fn place_sized(
        &self,
        driver: &Ec2Driver,
        project: &str,
        id: &str,
        size: &str,
    ) -> Result<Placed, Failure> {
        use agentspace_driver_api::Driver;
        driver.place(
            &self.ctx,
            &self.request_for(project, id, "linux/arm64", "agent-linux", size, 3600),
        )
    }

    /// The same, for the ID `ID`.
    pub fn place_for(&self, driver: &Ec2Driver, project: &str) -> Result<Placed, Failure> {
        self.place_project(driver, project, ID)
    }

    /// `hosts.json`'s bytes, or none.
    pub fn hosts_bytes(&self) -> Option<Vec<u8>> {
        fs::read(agentspace_hosts::hosts_path(&self.home)).ok()
    }

    /// The registry's record of `project`, read through agentspace-hosts.
    pub fn host(&self, project: &str) -> Option<agentspace_hosts::Host> {
        let hosts = agentspace_hosts::read(&self.home).expect("The registry reads");
        agentspace_hosts::host_for(&hosts, project).cloned()
    }

    /// Writes `hosts.json` with these records, in order, and no other.
    pub fn write_hosts(&self, extra: &[H]) {
        let dir = agentspace_hosts::agentspace_dir(&self.home);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            agentspace_hosts::hosts_path(&self.home),
            hosts_text(extra).as_bytes(),
        )
        .unwrap();
    }

    /// Writes `hosts.json` with these exact bytes.
    pub fn write_hosts_raw(&self, bytes: &[u8]) {
        fs::create_dir_all(agentspace_hosts::agentspace_dir(&self.home)).unwrap();
        fs::write(agentspace_hosts::hosts_path(&self.home), bytes).unwrap();
    }

    /// Writes `projects.json` listing these names.
    pub fn write_projects(&self, names: &[&str]) {
        let items: Vec<String> = names
            .iter()
            .map(|n| format!("{{\"name\":\"{n}\",\"approved\":\"2026-11-20\"}}"))
            .collect();
        fs::create_dir_all(agentspace_hosts::agentspace_dir(&self.home)).unwrap();
        fs::write(
            agentspace_hosts::projects_path(&self.home),
            format!("{{\"version\":0,\"projects\":[{}]}}\n", items.join(",")).as_bytes(),
        )
        .unwrap();
    }

    pub fn write_projects_raw(&self, bytes: &[u8]) {
        fs::create_dir_all(agentspace_hosts::agentspace_dir(&self.home)).unwrap();
        fs::write(agentspace_hosts::projects_path(&self.home), bytes).unwrap();
    }

    /// The capacity table tests the whole size and GPU ladder (D261 G7).
    pub fn permit_full_ladder(&self, name: &str, platforms: &[&str]) {
        let mut entry: serde_json::Value =
            serde_json::from_str(&PE::approving(name, platforms).json()).unwrap();
        entry["largest_size"] = serde_json::json!("4xl");
        entry["gpus"] = serde_json::json!(["l4", "l40s"]);
        let list = serde_json::json!({"version":0, "projects":[entry]});
        self.write_projects_raw(&serde_json::to_vec(&list).unwrap());
    }

    /// Writes the lease state file in `ctx.state_dir`.
    pub fn write_leases(&self, leases: &[L]) {
        write_leases(&self.ctx.state_dir, leases);
    }

    pub fn leases_bytes(&self) -> Option<Vec<u8>> {
        fs::read(self.ctx.state_dir.join("leases.json")).ok()
    }

    /// Every record of the lease state file, in order.
    pub fn lease_values(&self) -> Vec<serde_json::Value> {
        let bytes = self.leases_bytes().expect("The lease state file exists");
        let doc: serde_json::Value =
            serde_json::from_slice(&bytes).expect("The lease state file is JSON");
        doc["leases"]
            .as_array()
            .expect("The file has leases")
            .clone()
    }

    pub fn lease_value(&self, id: &str) -> serde_json::Value {
        self.lease_values()
            .into_iter()
            .find(|r| r["id"] == id)
            .unwrap_or_else(|| panic!("No record has the ID {id}"))
    }

    /// The names in the OpenSSH folder, or none when it does not exist.
    pub fn ssh_names(&self) -> Vec<String> {
        if self.ssh_dir.is_dir() {
            Fx::names(&self.ssh_dir)
        } else {
            Vec::new()
        }
    }

    /// The alias file of the lease `id` of `project`.
    pub fn alias_file_of(&self, project: &str, id: &str) -> PathBuf {
        self.alias_dir().join(alias_for(project, id))
    }

    pub fn lease_files(&self, id: &str) -> Vec<String> {
        let dir = self.lease_dir(id);
        if dir.is_dir() {
            Fx::names(&dir)
        } else {
            Vec::new()
        }
    }

    /// Whether anything of lease `id` of `project` is on the disk: its folder or its alias file.
    pub fn has_files_of(&self, project: &str, id: &str) -> bool {
        self.lease_dir(id).exists() || self.alias_file_of(project, id).exists()
    }
}

/// A well-formed lease ID, version 4, whose first 8 hex digits are `n` (so each is its own alias).
pub fn id_n(n: u32) -> String {
    format!("{n:08x}-1111-4111-8111-111111111111")
}

/// The alias of a lease: `agentspace-<project>-<first 8 hex digits of the id>`.
pub fn alias_for(project: &str, id: &str) -> String {
    format!("agentspace-{project}-{}", &id[..8])
}

// ---- The host registry and the project list ---------------------------------------------------------

/// One record a test writes into `hosts.json`.
#[derive(Clone)]
pub struct H {
    pub project: String,
    pub state: &'static str,
    pub instance_id: Option<String>,
    /// The record's `instance_type` (D67). A `ready` record from `H::ready` holds the default
    /// size's type, `c9g.xlarge`, as a host does that was deployed or run once since v1.16, so a
    /// test that seeds one and expects `ready` keeps its meaning (the P3 ruling).
    /// `H::ready_untyped` is a record that predates v0.09, which meets no size.
    pub instance_type: Option<String>,
    pub attempt: Option<i64>,
    /// The record's `full_run_at`, which a held GPU host needs for place to answer a GPU lease `ready`
    /// (D206 N3).
    pub full_run: Option<i64>,
    /// The record's `platform`, written only when it is not `linux/arm64` (state.md, The host
    /// registry; D91, D101), with the stack name D91's table gives it.
    pub platform: Option<String>,
}

/// `m`'s type on `linux/arm64`, the default size's (D217 M1).
pub const DEFAULT_TYPE: &str = "c9g.xlarge";

impl H {
    fn of(project: &str, state: &'static str) -> H {
        H {
            project: project.to_string(),
            state,
            instance_id: None,
            instance_type: None,
            attempt: None,
            full_run: None,
            platform: None,
        }
    }
    /// On this platform: a host of the project on `platform`, whose record carries `platform` and
    /// the stack name of D91's table. `linux/arm64` is the record with no `platform`.
    pub fn on(mut self, platform: &str) -> H {
        self.platform = (platform != "linux/arm64").then(|| platform.to_string());
        self
    }
    /// A `ready` record at the default size's type, [`DEFAULT_TYPE`].
    pub fn ready(project: &str) -> H {
        H::of(project, "ready").typed(DEFAULT_TYPE)
    }
    /// A `ready` record with no `instance_type`, as a program before v0.09 wrote it.
    pub fn ready_untyped(project: &str) -> H {
        H::of(project, "ready")
    }
    /// With this `instance_type`.
    pub fn typed(mut self, instance_type: &str) -> H {
        self.instance_type = Some(instance_type.to_string());
        self
    }
    pub fn creating(project: &str) -> H {
        H::of(project, "creating")
    }
    pub fn failed(project: &str) -> H {
        H::of(project, "failed")
    }
    /// With `last_attempt_at` this many Unix seconds.
    pub fn attempt(mut self, secs: i64) -> H {
        self.attempt = Some(secs);
        self
    }
    /// With `last_attempt_at` this many seconds before now.
    pub fn attempted_ago(self, secs: i64) -> H {
        let at = now() - secs;
        self.attempt(at)
    }
    /// With `full_run_at` this many seconds before now: a host whose last full run succeeded.
    pub fn full_run_ago(mut self, secs: i64) -> H {
        self.full_run = Some(now() - secs);
        self
    }
    pub fn instance(mut self, id: &str) -> H {
        self.instance_id = Some(id.to_string());
        self
    }
}

/// An instance ID that is made up, and matches no real one.
pub const INSTANCE: &str = "i-1234567890abcdef0";

/// The registry's bytes as state.md writes them, these records in order and no other (a missing
/// file reads as no records, D128).
pub fn hosts_text(extra: &[H]) -> String {
    let mut out = String::from("{\"version\":0,\"hosts\":[");
    for (i, h) in extra.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&record_text(h));
    }
    out.push_str("]}\n");
    out
}

/// One record's text, its members in the order of state.md's table.
fn record_text(h: &H) -> String {
    let mut out = String::new();
    let (member, stack) = match &h.platform {
        None => (String::new(), format!("agentspace-host-{}", h.project)),
        Some(platform) => (
            format!(",\"platform\":\"{platform}\""),
            format!(
                "agentspace-{}-host-{}",
                platform.replace('/', "-"),
                h.project
            ),
        ),
    };
    out.push_str(&format!(
        "{{\"project\":\"{p}\"{member},\"stack\":\"{stack}\",\"state\":\"{s}\"",
        p = h.project,
        s = h.state
    ));
    if let Some(id) = &h.instance_id {
        out.push_str(&format!(",\"instance_id\":\"{id}\""));
    }
    if let Some(t) = &h.instance_type {
        out.push_str(&format!(",\"instance_type\":\"{t}\""));
    }
    if let Some(at) = h.attempt {
        out.push_str(&format!(",\"last_attempt_at\":\"{}\"", iso(at)));
    }
    if let Some(at) = h.full_run {
        out.push_str(&format!(",\"full_run_at\":\"{}\"", iso(at)));
    }
    out.push('}');
    out
}

// ---- The lease state file -----------------------------------------------------------------------------

/// One record a test writes into the lease state file: `pending`, or `released` from pending.
#[derive(Clone)]
pub struct L {
    pub id: String,
    pub project: String,
    state: &'static str,
    pub ttl: u32,
    pub created_at: i64,
    pub driver: Option<String>,
    /// The size asked for, as stored: its platform's default unless a test says otherwise.
    pub size: String,
    /// `expires_at`, as Unix seconds: a `ready` record's, or a `released` one's that was ready.
    pub expires: Option<i64>,
    /// The platform the lease was placed on, `linux/arm64` unless a test says otherwise.
    pub platform: String,
    /// The profile it was placed with: `agent-linux`, or `agent-windows` on `windows/amd64`.
    pub profile: String,
    /// The GPU model it asked for, none unless a test says otherwise (D206 G2).
    pub gpu: Option<String>,
    pub class: Option<String>,
    /// The GiB of memory it asks for, none unless a test says otherwise (D217 M2).
    pub memory_gib: Option<u32>,
    /// The project its host is for, nothing unless a test says otherwise (D248).
    pub for_project: Option<String>,
    /// What its host is for, nothing unless a test says otherwise (D210 Y9).
    pub label: Option<String>,
}

/// The message of D66's `no_capacity` for a project and a size, byte for byte as lease-api.md and
/// driver.md give it.
pub fn no_capacity_at_size(project: &str, size: &str) -> String {
    format!(
        "No capacity can be found for project '{project}' at size '{size}': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
    )
}

impl L {
    fn of(id: &str, project: &str, state: &'static str) -> L {
        L {
            id: id.to_string(),
            project: project.to_string(),
            state,
            ttl: 3600,
            created_at: now() - 7200,
            driver: Some("ec2".to_string()),
            size: "m".to_string(),
            expires: None,
            platform: "linux/arm64".to_string(),
            profile: "agent-linux".to_string(),
            gpu: None,
            class: None,
            memory_gib: None,
            for_project: None,
            label: None,
        }
    }
    /// The project its host is for.
    pub fn for_project(mut self, project: &str) -> L {
        self.for_project = Some(project.to_string());
        self
    }
    /// What its host is for.
    pub fn label(mut self, label: &str) -> L {
        self.label = Some(label.to_string());
        self
    }
    /// The GPU model asked for.
    pub fn gpu(mut self, model: &str) -> L {
        self.gpu = Some(model.to_string());
        self
    }
    /// The class asked for.
    pub fn class(mut self, class: &str) -> L {
        self.class = Some(class.to_string());
        self
    }
    /// The memory asked for, in GiB.
    pub fn memory(mut self, gib: u32) -> L {
        self.memory_gib = Some(gib);
        self
    }
    /// On this platform, with its default profile and its default size, as the lease CLI records it
    /// (D93, D206 G4b).
    pub fn on(mut self, platform: &str) -> L {
        self.platform = platform.to_string();
        self.profile = default_profile(platform).to_string();
        self.size = default_size(platform).to_string();
        self
    }
    /// A `ready` lease, live for another hour, placed by the `ec2` driver.
    pub fn ready(id: &str, project: &str) -> L {
        let mut l = L::of(id, project, "ready");
        l.expires = Some(now() + 3600);
        l
    }
    /// A lease stored `ready` whose `expires_at` has passed: `expired` when it is read.
    pub fn expired(id: &str, project: &str) -> L {
        let mut l = L::of(id, project, "ready");
        l.expires = Some(now() - 60);
        l
    }
    /// A lease released after it was `ready`, with an `expires_at` still in the future.
    pub fn released_after_ready(id: &str, project: &str) -> L {
        let mut l = L::of(id, project, "released");
        l.expires = Some(now() + 3600);
        l
    }
    /// An `unsatisfiable` lease with the one reason `no_capacity`.
    pub fn unsatisfiable(id: &str, project: &str) -> L {
        L::of(id, project, "unsatisfiable")
    }
    /// The size asked for.
    pub fn size(mut self, size: &str) -> L {
        self.size = size.to_string();
        self
    }
    /// A `pending` lease placed by the `ec2` driver, created two hours ago.
    pub fn pending(id: &str, project: &str) -> L {
        L::of(id, project, "pending")
    }
    /// A lease released while it was pending.
    pub fn released(id: &str, project: &str) -> L {
        L::of(id, project, "released")
    }
    pub fn ttl(mut self, secs: u32) -> L {
        self.ttl = secs;
        self
    }
    pub fn driver(mut self, name: Option<&str>) -> L {
        self.driver = name.map(str::to_string);
        self
    }
    pub fn json(&self) -> String {
        let mut out = format!(
            "{{\"id\":\"{}\",\"project\":\"{}\",\"state\":\"{}\",\"platform\":\"{}\",\"profile\":\"{}\",\"size\":\"{}\"{}{}{}{}{},\"ttl_seconds\":{},\"created_at\":\"{}\"",
            self.id,
            self.project,
            self.state,
            self.platform,
            self.profile,
            self.size,
            self.gpu
                .as_ref()
                .map(|g| format!(",\"gpu\":\"{g}\""))
                .unwrap_or_default(),
            self.class
                .as_ref()
                .map(|c| format!(",\"class\":\"{c}\""))
                .unwrap_or_default(),
            self.memory_gib
                .map(|gib| format!(",\"memory_gib\":{gib}"))
                .unwrap_or_default(),
            self.for_project
                .as_ref()
                .map(|p| format!(",\"for\":\"{p}\""))
                .unwrap_or_default(),
            self.label
                .as_ref()
                .map(|l| format!(",\"label\":\"{l}\""))
                .unwrap_or_default(),
            self.ttl,
            iso(self.created_at)
        );
        if let Some(at) = self.expires {
            out.push_str(&format!(",\"expires_at\":\"{}\"", iso(at)));
        }
        if self.state == "ready" {
            out.push_str(&format!(
                ",\"ssh\":{{\"host_alias\":\"{}\",\"user\":\"{}\"}}",
                alias_for(&self.project, &self.id),
                login_user_of(&self.platform)
            ));
        }
        if self.state == "unsatisfiable" {
            out.push_str(&format!(
                ",\"reasons\":[{{\"code\":\"no_capacity\",\"message\":\"{}\"}}]",
                no_capacity_at_size(&self.project, &self.size)
            ));
        }
        if self.state == "released" {
            out.push_str(&format!(
                ",\"released_at\":\"{}\"",
                iso(self.created_at + 60)
            ));
        }
        if let Some(d) = &self.driver {
            out.push_str(&format!(",\"driver\":\"{d}\""));
        }
        out.push('}');
        out
    }
}

/// Writes `<state dir>\leases.json` with these records, as the CLI writes it.
pub fn write_leases(state_dir: &Path, leases: &[L]) {
    fs::create_dir_all(state_dir).unwrap();
    let items: Vec<String> = leases.iter().map(L::json).collect();
    fs::write(
        state_dir.join("leases.json"),
        format!("{{\"version\":0,\"leases\":[{}]}}\n", items.join(",")).as_bytes(),
    )
    .unwrap();
}

/// Holds the lease state lock the way state.md says it is held: `leases.lock` open for reading and
/// writing with share mode 0. It is let go when the file is dropped.
pub fn hold_lease_lock(state_dir: &Path) -> fs::File {
    fs::create_dir_all(state_dir).unwrap();
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(state_dir.join("leases.lock"))
        .expect("The test can take the lease state lock")
}

// ---- The alias file's bytes ---------------------------------------------------------------------------

/// A path as an alias file holds it: every `\` as `/` and every `%` as `%%`.
fn alias_path(text: &str) -> String {
    text.replace('%', "%%").replace('\\', "/")
}

/// What an alias file holds after its first line, exactly (state.md, The alias file; A lease alias
/// for a host).
pub fn expected_alias_tail(fx: &Fx, id: &str, project: &str) -> String {
    let home = fx.ctx.home.display().to_string();
    let key = alias_path(&format!("{home}\\.agentspace\\leases\\{id}\\id_ed25519"));
    let cert = alias_path(&format!(
        "{home}\\.agentspace\\leases\\{id}\\id_ed25519-cert.pub"
    ));
    let alias = alias_for(project, id);
    let proxy = match &fx.ctx.proxy_override {
        Some(line) => line.replace('%', "%%"),
        None => format!(
            "\"{}\" {alias}",
            fx.bin.join("agentspace-ssh-proxy.exe").display()
        )
        .replace('%', "%%"),
    };
    let known = alias_path(&format!("{home}\\.agentspace\\known_hosts"));
    let host_key =
        format!("  HostKeyAlias agentspace-host.{project}\n  UserKnownHostsFile \"{known}\"\n");
    format!(
        "Host {alias}\n  User ubuntu\n  IdentityFile \"{key}\"\n  CertificateFile \"{cert}\"\n  IdentitiesOnly yes\n{host_key}  StrictHostKeyChecking yes\n  ProxyCommand {proxy}\n  ServerAliveInterval 30\n  ServerAliveCountMax 4\n  RemoteForward 127.0.0.1:8811 127.0.0.1:8811\n  RemoteForward 127.0.0.1:53147 127.0.0.1:53147\n"
    )
}

/// The lease's alias file holds the owner mark, then exactly the form for its host, byte for byte.
#[track_caller]
pub fn assert_alias_bytes(fx: &Fx, id: &str, project: &str) {
    let path = fx.alias_file_of(project, id);
    let bytes = fs::read(&path).expect("The alias file exists");
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "The alias file has a byte order mark"
    );
    let text = String::from_utf8(bytes).expect("The alias file is UTF-8");
    let (first, rest) = text.split_once('\n').expect("The alias file has lines");
    assert!(
        first.starts_with(&format!("# agentspace lease {id}; ")) && !first.contains('\r'),
        "The first line is not the owner mark"
    );
    assert_eq!(
        rest,
        expected_alias_tail(fx, id, project),
        "The alias file's bytes after the owner mark"
    );
}

/// A foreign file at a lease's alias place: no owner mark, so it is nobody's.
pub fn plant_foreign_alias(fx: &Fx, project: &str, id: &str) -> Vec<u8> {
    fs::create_dir_all(fx.alias_dir()).unwrap();
    let bytes = format!("Host {}\n  User someone\n", alias_for(project, id)).into_bytes();
    fs::write(fx.alias_file_of(project, id), &bytes).unwrap();
    bytes
}

/// The Unix seconds of a record's `expires_at`.
#[track_caller]
pub fn expires_of(record: &serde_json::Value) -> i64 {
    epoch_of(record["expires_at"].as_str().expect("expires_at is text"))
}

// ---- Platforms (E0.12-T03-S01, #0254) ---------------------------------------------------------------

/// The login user of a platform, from driver.md, What it supports: `agent` on `windows/amd64`, and
/// `ubuntu` on both Linux platforms.
pub fn login_user_of(platform: &str) -> &'static str {
    if platform == "windows/amd64" {
        "agent"
    } else {
        "ubuntu"
    }
}

/// The profile a platform's lease has when none was named (lease-api.md, Profile).
pub fn default_profile(platform: &str) -> &'static str {
    if platform == "windows/amd64" {
        "agent-windows"
    } else {
        "agent-linux"
    }
}

/// The size these tests give a platform's lease when they name none: `xl` on `windows/amd64`, which takes no
/// `m` (D249 W1), and `m` on the others. It is not what `create` gives one that names none.
pub fn default_size(platform: &str) -> &'static str {
    if platform == "windows/amd64" {
        "xl"
    } else {
        "m"
    }
}

/// The message of `unsupported_size` on `windows/amd64` (D206 G4b; D249 W1), byte for byte as driver.md gives it.
pub fn unsupported_windows_size(size: &str) -> String {
    format!(
        "Size '{size}' is not supported on windows/amd64, where every host has at least 32 GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
    )
}

/// A host's key name in agentspace's `known_hosts`, from D91's table: `agentspace-host.<project>`
/// on `linux/arm64` and `agentspace-host.<project>.<os>-<arch>` on any other platform.
pub fn host_key_name(project: &str, platform: &str) -> String {
    if platform == "linux/arm64" {
        format!("agentspace-host.{project}")
    } else {
        format!("agentspace-host.{project}.{}", platform.replace('/', "-"))
    }
}

/// The alias file's bytes after the owner mark for a lease on a host, on
/// `platform`: the user is the platform's, and the host-key name is the host's own (state.md, A
/// lease alias for a host; D91).
pub fn expected_alias_tail_on(fx: &Fx, id: &str, project: &str, platform: &str) -> String {
    let home = fx.ctx.home.display().to_string();
    let key = alias_path(&format!("{home}\\.agentspace\\leases\\{id}\\id_ed25519"));
    let cert = alias_path(&format!(
        "{home}\\.agentspace\\leases\\{id}\\id_ed25519-cert.pub"
    ));
    let alias = alias_for(project, id);
    let proxy = match &fx.ctx.proxy_override {
        Some(line) => line.replace('%', "%%"),
        None => format!(
            "\"{}\" {alias}",
            fx.bin.join("agentspace-ssh-proxy.exe").display()
        )
        .replace('%', "%%"),
    };
    let known = alias_path(&format!("{home}\\.agentspace\\known_hosts"));
    let name = host_key_name(project, platform);
    let user = login_user_of(platform);
    format!(
        "Host {alias}\n  User {user}\n  IdentityFile \"{key}\"\n  CertificateFile \"{cert}\"\n  IdentitiesOnly yes\n  HostKeyAlias {name}\n  UserKnownHostsFile \"{known}\"\n  StrictHostKeyChecking yes\n  ProxyCommand {proxy}\n  ServerAliveInterval 30\n  ServerAliveCountMax 4\n  RemoteForward 127.0.0.1:8811 127.0.0.1:8811\n  RemoteForward 127.0.0.1:53147 127.0.0.1:53147\n"
    )
}

/// The lease's alias file holds the owner mark, then exactly the form for a host that is not the
/// box on `platform`, byte for byte.
#[track_caller]
pub fn assert_alias_bytes_on(fx: &Fx, id: &str, project: &str, platform: &str) {
    let text = fs::read_to_string(fx.alias_file_of(project, id)).expect("The alias file exists");
    let (first, rest) = text.split_once('\n').expect("The alias file has lines");
    assert!(
        first.starts_with(&format!("# agentspace lease {id}; ")) && !first.contains('\r'),
        "The first line is not the owner mark"
    );
    assert_eq!(
        rest,
        expected_alias_tail_on(fx, id, project, platform),
        "The alias file's bytes after the owner mark, on {platform}"
    );
}

/// One entry of the project list a test writes.
pub struct PE {
    pub name: String,
    /// `None` is an entry with no `platforms` member, which approves `linux/arm64` alone.
    pub platforms: Option<Vec<String>>,
}

impl PE {
    /// An entry with no `platforms`.
    pub fn plain(name: &str) -> PE {
        PE {
            name: name.to_string(),
            platforms: None,
        }
    }
    /// An entry whose `platforms` lists exactly these.
    pub fn approving(name: &str, platforms: &[&str]) -> PE {
        PE {
            name: name.to_string(),
            platforms: Some(platforms.iter().map(|p| p.to_string()).collect()),
        }
    }
    fn json(&self) -> String {
        let mut out = format!("{{\"name\":\"{}\",\"approved\":\"2026-11-20\"", self.name);
        if let Some(platforms) = &self.platforms {
            let items: Vec<String> = platforms
                .iter()
                .map(|p| format!("{{\"platform\":\"{p}\",\"approved\":\"2026-11-26\"}}"))
                .collect();
            out.push_str(&format!(",\"platforms\":[{}]", items.join(",")));
        }
        out.push('}');
        out
    }
}

impl Fx {
    /// Writes `projects.json` with these entries, in state.md's form.
    pub fn write_project_entries(&self, entries: &[PE]) {
        let items: Vec<String> = entries.iter().map(PE::json).collect();
        fs::create_dir_all(agentspace_hosts::agentspace_dir(&self.home)).unwrap();
        fs::write(
            agentspace_hosts::projects_path(&self.home),
            format!("{{\"version\":0,\"projects\":[{}]}}\n", items.join(",")).as_bytes(),
        )
        .unwrap();
    }

    /// The registry's record of `project` on `platform`, read through agentspace-hosts.
    pub fn host_on(&self, project: &str, platform: &str) -> Option<agentspace_hosts::Host> {
        let hosts = agentspace_hosts::read(&self.home).expect("The registry reads");
        agentspace_hosts::host_for_keyed(&hosts, &agentspace_hosts::HostKey::new(project, platform))
            .cloned()
    }

    /// Places a request for `project` on `platform` with `profile` and `size`, for the ID `id`.
    pub fn place_on(
        &self,
        driver: &Ec2Driver,
        project: &str,
        id: &str,
        platform: &str,
        profile: &str,
        size: &str,
    ) -> Result<Placed, Failure> {
        use agentspace_driver_api::Driver;
        driver.place(
            &self.ctx,
            &self.request_for(project, id, platform, profile, size, 3600),
        )
    }

    /// Places a request for `project` on `platform` with that platform's default profile.
    pub fn place_default_on(
        &self,
        driver: &Ec2Driver,
        project: &str,
        id: &str,
        platform: &str,
        size: &str,
    ) -> Result<Placed, Failure> {
        self.place_on(
            driver,
            project,
            id,
            platform,
            default_profile(platform),
            size,
        )
    }
}

/// The arguments a run is started with: the three of `linux/arm64`'s, and, off `linux/arm64`, the
/// five that add `-Platform` and the platform (driver.md, Starting a provisioning run).
pub fn run_args(project: &str, platform: &str) -> Vec<String> {
    let mut args = vec![
        "provision".to_string(),
        "-Host".to_string(),
        project.to_string(),
    ];
    if platform != "linux/arm64" {
        args.push("-Platform".to_string());
        args.push(platform.to_string());
    }
    args
}

/// The amd64 M types with the vCPUs of `s` to `4xl`. Until v1.16 they were `linux/amd64`'s own for those
/// sizes; from then on they have twice the memory of its own, which are the C types ([`C_M`]; D217 M1), and
/// still meet the same sizes. On `windows/amd64` only the last four are in the map (D249 W1), and its own
/// `2xl` and `4xl` are [`W_2XL`] and [`W_4XL`].
pub const U_S: &str = "m8a.large";
pub const U_M: &str = "m8a.xlarge";
pub const U_L: &str = "m8a.2xlarge";
pub const U_XL: &str = "m8a.4xlarge";
pub const U_2XL: &str = "m8a.8xlarge";
pub const U_4XL: &str = "m8a.16xlarge";
/// `linux/amd64`'s own type for `m` (D217 M1).
pub const C_M: &str = "c8a.xlarge";
/// `windows/amd64`'s types for a plain `2xl` and `4xl` (D206 G4f).
pub const W_2XL: &str = "c8a.8xlarge";
pub const W_4XL: &str = "c8a.16xlarge";
