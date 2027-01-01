//! What `bootstrap` says when a write of its own is refused (#0683; D252 A12): the host registry's,
//! `agentspace: Cannot write <path>: <why>.` (src/registry.rs), and the command's own folder's,
//! `agentspace: Cannot write <path>: <number>.` (src/folder.rs, src/files.rs). In each test the system
//! itself refuses, and the number is the one that a direct call gets from the same refusal.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **No program is started**: each command ends at the refused write, AWS is a value of this file's,
//! and what makes a host's access stands in, since none can be made off Windows. Every file is in a
//! throwaway folder.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_hosts::{Host, HostKey, HostState, Hosts, hosts_lock_path, hosts_path};
use agentspace_operator_api::{Aws, AwsError, Call, CallerLine, Context, HostPlatform, Mode, Say};
use agentspace_sync::Seams;
use serde_json::{Value, json};

const INSTANCE: &str = "i-1234567890abcdef0";

/// The number of the refusal that a direct call met, as a message names it.
fn number_of<T>(direct: io::Result<T>) -> String {
    let code = match direct {
        Ok(_) => panic!("The system did not refuse the direct call"),
        Err(e) => e.raw_os_error().expect("The system gives a number"),
    };
    if cfg!(windows) {
        format!("Windows error {code}")
    } else {
        format!("error {code}")
    }
}

struct Quiet;

impl Say for Quiet {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, _: &str, _: Option<CallerLine>) {}
    fn warning(&self, _: &str) {}
    fn detail(&self, _: &str) {}
}

/// A host that runs since long ago, whose stack names its instance.
struct Running;

impl Aws for Running {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        match call.operation {
            "describe-stacks" => Ok(
                json!({"Stacks": [{"StackName":call.args.last().unwrap(), "Outputs": [
                    {"OutputKey": "InstanceId", "OutputValue": INSTANCE}
                ]}]}),
            ),
            "describe-instances" => Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": INSTANCE, "InstanceType": "c9g.xlarge",
                "Placement":{"AvailabilityZone":"us-east-2a"},
                "RootDeviceName":"/dev/sda1","RootDeviceType":"ebs",
                "BlockDeviceMappings":[{"DeviceName":"/dev/sda1","Ebs":{
                    "VolumeId":format!("vol-{:017x}", 1), "Status":"attached",
                    "AttachTime":"2020-01-01T00:00:00Z","DeleteOnTermination":true
                }}],
                "State": {"Name": "running"}, "LaunchTime": "2020-01-01T00:00:00+00:00"
            }]}]})),
            other => panic!("No case calls {other}"),
        }
    }
}

/// A clock that never waits.
#[derive(Default)]
struct Fast(Cell<Duration>);

impl Clock for Fast {
    fn now(&self) -> Duration {
        self.0.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.0.set(self.0.get() + d);
    }
}

/// A throwaway home whose registry holds one `ready` host of `demo`.
struct Case {
    folder: tempfile::TempDir,
    platform: &'static str,
}

impl Case {
    fn new(platform: &'static str, instance_id: Option<&str>) -> Case {
        let folder = tempfile::tempdir().unwrap();
        let case = Case { folder, platform };
        let held = agentspace_hosts::lock(&case.home()).unwrap();
        let mut host = Host::new(&case.key(), HostState::Ready);
        host.instance_id = instance_id.map(str::to_string);
        let hosts = Hosts { hosts: vec![host] };
        agentspace_hosts::write(&case.home(), &hosts, &held).unwrap();
        drop(held);
        case
    }

    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    fn key(&self) -> HostKey {
        HostKey::new("demo", self.platform)
    }

    /// `bootstrap` of the host, which fails: its message.
    fn refused(&self) -> String {
        let ctx = Context {
            home: self.home(),
            local_app_data: None,
            system_root: self.folder.path().join("root"),
            nested: false,
        };
        let clock = Fast::default();
        let seams = Seams {
            clock: &clock,
            ca_check: &|_, _| panic!("The CA is checked with the host's access"),
            find_go: &|| None,
            localswim_checkout: self.folder.path().join("localswim"),
            push: &|_, _, _, _, _| panic!("Nothing is pushed"),
            folder: Default::default(),
            ssh_dir: None,
            operator_dir: None,
            find_git: &|| None,
            read_output: &|_| None,
            operator_hash: &|| Err("No operator in this test.".to_string()),
        };
        let access = |_: &HostKey, _: &dyn HostPlatform| Ok(());
        agentspace_run::forget_ready_instance();
        let ended = agentspace_sync::bootstrap_with_access(
            &ctx,
            &access,
            &self.key(),
            &Quiet,
            &Running,
            &seams,
        );
        seams.folder.remove();
        ended.expect_err("A write was refused").message
    }
}

/// The permissions that a path had, put back when this is dropped, whatever became of the test.
struct AsBefore(PathBuf, fs::Permissions);

impl AsBefore {
    /// Changes the permissions of `path` by `change`.
    fn after(path: &Path, change: impl FnOnce(&mut fs::Permissions)) -> AsBefore {
        let before = fs::metadata(path).unwrap().permissions();
        let mut now = before.clone();
        change(&mut now);
        fs::set_permissions(path, now).unwrap();
        AsBefore(path.to_path_buf(), before)
    }
}

impl Drop for AsBefore {
    fn drop(&mut self) {
        // A panic here would end the program when the test is already failing.
        let _ = fs::set_permissions(&self.0, self.1.clone());
    }
}

/// The platform whose bytes go over stdin, so no folder is made for them.
const LINUX: &str = "linux/arm64";
/// The platform whose bytes go as a file, out of the command's own folder.
const WINDOWS: &str = "windows/amd64";

fn expected(path: &Path, why: &str) -> String {
    format!("agentspace: Cannot write {}: {why}.", path.display())
}

#[test]
fn a_lock_that_cannot_be_opened_names_the_locks_path_and_why() {
    // With no instance ID in the record, the command reads it from the stack and records it.
    let case = Case::new(LINUX, None);
    let lock = hosts_lock_path(&case.home());
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    assert_eq!(
        case.refused(),
        expected(&lock, "the lock file could not be opened")
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_takes_no_new_file_names_the_registry_the_step_and_the_number() {
    use std::os::unix::fs::PermissionsExt;
    let case = Case::new(LINUX, None);
    let registry = hosts_path(&case.home());
    let folder = registry.parent().unwrap();
    let before = fs::read(&registry).unwrap();
    // The boot observation can still be written below the registry folder.
    fs::create_dir_all(agentspace_hosts::host_dir_keyed(&case.home(), &case.key())).unwrap();
    let _closed = AsBefore::after(folder, |p| p.set_mode(0o555));
    let direct = fs::File::create_new(folder.join("probe"));
    if direct.is_ok() {
        println!("Skipped: the system refuses this user nothing, as root");
        return;
    }
    let n = number_of(direct);
    assert_eq!(
        case.refused(),
        expected(
            &registry,
            &format!("the temporary file could not be made: {n}")
        )
    );
    assert_eq!(fs::read(&registry).unwrap(), before);
}

#[cfg(windows)]
#[test]
fn a_read_only_registry_names_its_path_the_step_and_the_number() {
    let case = Case::new(LINUX, None);
    let registry = hosts_path(&case.home());
    let before = fs::read(&registry).unwrap();
    let _closed = AsBefore::after(&registry, |p| p.set_readonly(true));
    let n = number_of(fs::OpenOptions::new().write(true).open(&registry));
    assert_eq!(
        case.refused(),
        expected(&registry, &format!("the file could not be replaced: {n}"))
    );
    assert_eq!(fs::read(&registry).unwrap(), before);
}

#[test]
fn a_file_in_the_operator_folders_place_is_named_with_the_systems_number() {
    let case = Case::new(WINDOWS, Some(INSTANCE));
    // The CA's public key is read, and ssh and scp are looked for, before the folder is made. Neither of
    // the two is a program, and neither is started.
    let openssh = case
        .folder
        .path()
        .join("root")
        .join("System32")
        .join("OpenSSH");
    fs::create_dir_all(&openssh).unwrap();
    for name in ["ssh.exe", "scp.exe"] {
        fs::write(openssh.join(name), "not a program").unwrap();
    }
    let ca = case.home().join(".agentspace").join("ca");
    fs::create_dir_all(&ca).unwrap();
    fs::write(ca.join("agentspace_ca.pub"), "ssh-ed25519 AAAAcakey").unwrap();
    let operator = case.home().join(".agentspace").join("operator");
    fs::write(&operator, b"not a folder").unwrap();
    let n = number_of(fs::create_dir_all(&operator));
    assert_eq!(case.refused(), expected(&operator, &n));
}
