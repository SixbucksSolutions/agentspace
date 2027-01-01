//! The platform seam (docs/operator.md, The platform seam; D94, D96, D101).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Pinned by the architect before v0.12-T03, from operator.md's seam table as v0.12-T01 and T02
//! left it (D101). Each method is one row of that table: its input is the row's input, and what it
//! returns is the row's output. A method returns data or text only: the operator and
//! `agentspace-sync` run every program and every AWS call, and a platform never does. The two
//! Linux platforms' implementation is `agentspace-platforms`' (E0.12-T03-S03), and
//! `windows/amd64`'s is `agentspace-windows`' (E0.12-T03-S06); every caller picks one by the host's
//! platform through `agentspace_platforms::for_platform`. A change to this trait is the architect's, on a dev lead's pin.

use std::net::Ipv4Addr;

use crate::{CallerFailure, Failure};

/// Where a platform's localswim CLI is built for and installed (operator.md, The platform seam,
/// the sync row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalswimTarget {
    /// `GOOS` for the build.
    pub goos: &'static str,
    /// `GOARCH` for the build.
    pub goarch: &'static str,
    /// The built file's name in the command's folder, such as `localswim-linux-arm64` or
    /// `localswim-windows-amd64.exe`.
    pub file_name: &'static str,
}

/// What a platform's host is given (operator.md, The platform seam, the sync row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPlan {
    /// The host agent's files, each as its name and its bytes: the files of `box/system` on Linux, of
    /// `box/windows/` on Windows, carried in the program.
    pub files: &'static [(&'static str, &'static [u8])],
    /// The localswim CLI's build.
    pub localswim: LocalswimTarget,
}

/// How the bytes of one connection reach a host (D244 B3; #0652).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// On the stdin of the one ssh that runs the command (both Linux platforms).
    Stdin,
    /// Copied by one `scp` first, then one ssh with an empty stdin runs the command, which removes the copy
    /// (`windows/amd64`, whose ssh did not come to the end of a binary stdin on a real host). Each name is new
    /// for every connection and relative to the login user's home.
    File {
        /// The copy of the first connection's archive.
        archive: String,
        /// The copy of the second connection's localswim CLI.
        localswim: String,
    },
}

/// What a host is set up with, brought up to date with and given its tools with, over two connections (D244 B3,
/// D245 P3; #0647, #0652): the scripts that travel beside the sync row's files, the two remote commands, and the
/// steps of each kind of run.
///
/// **What the first connection brings is one gzip'd tar.** Its first entry is `manifest.json`, then come
/// `steps`, [`HostSetup::scripts`], each file of [`SyncPlan::files`] as [`HostSetup::files_folder`] and its name,
/// the CA's line as `agentspace_ca.pub` in the same folder, and the laptop's `CLAUDE.md` under that name when
/// there is one. The manifest is these lines and no other, each ending in one line feed:
/// `{"format":1,"entries":[`, then `{"path":"<path>","sha256":"<64 lowercase hex digits>"}` for each
/// other entry in its order, a comma after every one but the last, then `]}`. A path holds letters,
/// digits, `.`, `_`, `-` and `/` alone, starts with none of `.`, `-` and `/`, and has no `..`.
///
/// **`steps` is one line**, the names of the steps to run with one space between, ending in one line feed. The
/// host's script runs those alone, in its own order, and refuses an empty line, a name twice and a name that it
/// does not know before it starts a step. Runs of other steps have other archives, so none joins the other.
///
/// **The first connection's stdout holds lines that start `agentspace-setup: ` and no other**, and everything
/// else the host says goes to stderr. After that prefix a line is one of:
/// - `waiting`: a run of another archive is under way, and this connection waits for its end before it has a run
///   of its own. It is said once, as the wait begins, and is no line of a run: it comes before `begun`. It asks a
///   reader for nothing, and says that the host was heard.
/// - `begun <run>`: a run of the script on the host, `<run>` its own number, 1 to 20 digits. The lines
///   of that run follow **from its first**, also on a connection that found it under way.
/// - `step <name>`: a step starts. `done <name> <seconds>`: it is done, in whole seconds. **Steps MAY overlap**, as
///   they do on Windows.
/// - `warning <text>`: a warning of the host's, without the name of the script it is printed with. **The host MUST
///   have printed it on stderr too**, since a reader prints none of these lines.
/// - `patch-failed`: this boot's patch run ended as failed. It fails nothing.
/// - `failed <name> <seconds> <why>`: a step failed, and the run with it. Nothing follows it.
/// - `finished <seconds>`: every step is done. Nothing follows it.
/// - `lost`: the run ended with neither, as one that a restart or a kill ends does. Nothing follows it.
///
/// **A reader MUST pass over a line it does not know, and MUST take only `finished` for a host that is
/// set up**, whatever the exit code is. The exit code is 0 after `finished`, 1 after `failed`, 4 after
/// `lost`, and anything else is a connection that ended early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSetup {
    /// The scripts of the archive that are not the sync row's, each as its path there and its bytes,
    /// carried in the program: `setup.sh` and `bootstrap.sh` on Linux, none on Windows, whose scripts are
    /// among the sync row's files.
    pub scripts: &'static [(&'static str, &'static [u8])],
    /// Where the sync row's files are in the archive: `system/` on Linux, and empty on Windows, whose
    /// `setup.ps1` takes every file from beside itself.
    pub files_folder: &'static str,
    /// How each connection's bytes get there.
    pub delivery: Delivery,
    /// The first connection's remote command, in the platform's remote form: it unpacks the archive into a
    /// new folder (root's under /run on Linux), checks it, and runs the set-up's script from it.
    pub run_command: String,
    /// The second connection's remote command, in the same form: it takes the gzip'd localswim CLI and puts
    /// it in place, whole or not at all. It MUST exit 0 only when it is there, 3 when it came whole and could not be
    /// put there, and 255 when what came was cut or the host told it to stop. Any exit but 0 and 3 is a lost
    /// connection, which the run makes again.
    pub localswim_command: String,
    /// The steps of a provisioning run, of `sync`, and of `bootstrap` by hand.
    pub steps: &'static [&'static str],
    pub sync_steps: &'static [&'static str],
    pub bootstrap_steps: &'static [&'static str],
    /// The file on the host that holds what the steps print, which a failure's message names.
    pub output: &'static str,
}

/// A platform's patch messages (operator.md, The platform seam, the patch messages row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchMessages {
    /// The phase message of a `pending` answer, such as
    /// `Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...`.
    pub phase: String,
    /// The command named in the deadline's and a failed run's messages, such as
    /// `journalctl -u agentspace-patch`.
    pub log_command: String,
}

/// One part of a platform's GPU setup (D206 N2): each command is the whole text of one Run Command,
/// which prints one `agentspace-result <code> <line>` line and never exits with the part's own code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuPart {
    /// Its name in the run's messages and log: `driver`, `desktop` or `viewer`.
    pub name: &'static str,
    /// Asks whether the part works: `0` when it does, `10` when it does not.
    pub check_command: String,
    /// Installs the part: `0` when done, `3010` when it needs a restart, `1` when it failed.
    pub install_command: String,
}

/// A platform's GPU setup (D206 N2, N3), whose commands are Run Commands sent through
/// [`HostPlatform::ssm_document`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuSetup {
    /// The parts, in the order they are checked and installed: the driver, which MUST be the first,
    /// then the desktop and the viewer.
    pub parts: Vec<GpuPart>,
    /// Asks whether the parts work, all at the same time, in one command (#0650). It prints one
    /// `agentspace-result <code> <line>` line for each of `parts`, in their order, as that part's own
    /// [`GpuPart::check_command`] does, and changes nothing.
    pub look_command: String,
    /// Marks this boot, and prints `marked` only once the mark is there. The mark MUST be one the
    /// host loses at a restart.
    pub mark_command: String,
    /// Asks for the restart. Its result is not judged, since the restart can end it.
    pub restart_command: String,
    /// Prints `same-boot` while the mark is there, else `restarted`.
    pub boot_command: String,
    /// The ahead command that only fetches (D244 B5): sent once as a run begins, while the first sync still
    /// runs, and never waited for. It waits for the scripts by itself, fetches what the parts' installs need
    /// and prints one `agentspace-result <code> <words>` line. It installs nothing.
    pub ahead_fetch_command: String,
    /// The ahead command that fetches, and installs meanwhile the parts and the host's Tailscale, for a host
    /// that no lease can hold. No install command of [`GpuSetup::parts`] runs beside its installs: each waits
    /// until the last of them has ended. Its code is `0` only when nothing of it runs any more.
    pub ahead_install_command: String,
}

/// What a host is told to do with one of its own disks (operator.md, disk; D206 E2 to E5, D219 N1). A
/// volume is named by its ID, never by its number, size or place on the host. **A disk's `name` is its
/// letter, `D` to `G` in upper case, or, on Linux alone, its name.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskStep<'a> {
    /// Say whether a disk can be mounted at a name's place, `/data/<name>`, and change nothing. It is
    /// asked before the volume is made or changed. A letter has no such step.
    Check {
        /// The disk's name.
        name: &'a str,
    },
    /// Find the volume, make its file system when the disk is new, grow it to `gib`, and give it its
    /// place last: its letter on Windows, and `/data/<name>` or `/data/<letter>` on Linux. On a disk
    /// already set up it changes nothing.
    SetUp {
        /// The volume's ID, `vol-<hex>`.
        volume: &'a str,
        /// The disk's name or letter.
        name: &'a str,
        /// The size the volume has, in GiB.
        gib: i64,
    },
    /// Grow and mount an existing file system copied from a snapshot. A host with
    /// no support for this step rejects it before any setup can run (D261 G9).
    Restore {
        volume: &'a str,
        name: &'a str,
        gib: i64,
    },
    /// Let go of the volume before it is detached. It deletes no data. On Windows its disk is taken
    /// offline. On Linux the step first looks for work that is only on the disk, and fails when it
    /// finds any (D209 X13); then it unmounts the disk.
    Release {
        /// The volume's ID, `vol-<hex>`.
        volume: &'a str,
        /// The disk's name or letter, which the Windows step does not need.
        name: &'a str,
        /// Whether a Linux host lets go with no look for work. The Windows step looks for none.
        discard_work: bool,
    },
    /// Move the volume's disk from where the host's own record has it to `/data/<to>`, and change
    /// nothing on it (D219 N5). It names no old name. A Windows host has no such step.
    Rename {
        /// The volume's ID, `vol-<hex>`.
        volume: &'a str,
        /// The disk's new name.
        to: &'a str,
    },
}

/// [`HostPlatform::disk_script`]'s failure for a platform that has no such step, in the words of
/// `agentspace_platforms::NOT_BUILT`, a crate this one cannot name.
const NO_DISK_STEP: &str = "agentspace: this platform's step is not built yet.";

/// One platform's rows of the seam (operator.md, The platform seam). Every method is pure: it
/// reads only its arguments and the platform's own constants, writes nothing, starts nothing, and
/// never panics. A method that can fail returns the [`Failure`] the row names, or, where the row
/// names none, the one the same step gives on Linux.
pub trait HostPlatform: Sync {
    /// The normalized platform this serves: `linux/arm64`, `linux/amd64` or `windows/amd64`.
    fn platform(&self) -> &'static str;

    /// Its image parameter: the public Systems Manager parameter whose value is the `ImageId` a
    /// stack that `deploy` creates is given, read once at creation; `None` passes no `ImageId`.
    /// Every platform names one, `linux/arm64` and the box included (D111), since the template's
    /// `ImageId` has no default.
    fn image_parameter(&self) -> Option<&'static str>;

    /// A new stack's instance type when `deploy` is given no `-InstanceType`; `None` for the
    /// template's default (`linux/arm64`).
    fn new_stack_instance_type(&self) -> Option<&'static str>;

    /// A new stack's other creation parameters, each one `Name=Value` argument, in order, after
    /// `ImageId=<image>` and before `InstanceType` (`windows/amd64`: `RootVolumeGiB=100`, then
    /// `HostOs=windows`). Empty for both Linux platforms.
    fn new_stack_extra_parameters(&self) -> &'static [&'static str];

    /// Its login user: the operator alias's `User` and the operator certificate's principal
    /// (`ubuntu`, `ubuntu`, `agent`; D95). Never stored in the registry or the alias.
    fn login_user(&self) -> &'static str;

    /// Its Session Manager document, for `up`'s patch check, the GPU setup's patch wait and the
    /// guard's horizon (`AWS-RunShellScript` or `AWS-RunPowerShellScript`). On `windows/amd64` every Run
    /// Command is sent as a JSON value of `--parameters`, never the shorthand (pin P17 and P18 of
    /// v0.12-T02), which the caller does for every platform whose document this names.
    fn ssm_document(&self) -> &'static str;

    /// Its remote command form: the one ssh argument that runs `script`, which is the operator's
    /// own text for the step (a POSIX shell script on Linux; a PowerShell script on Windows,
    /// returned as PowerShell 7 by its full path with `-NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text
    /// -EncodedCommand <b64>`, at most 8,191 characters, with no `=`). A script too long for the
    /// form fails with the row's message.
    fn remote_command(&self, script: &str) -> Result<String, Failure>;

    /// Its host's files, and the localswim CLI's build.
    fn sync_plan(&self) -> Result<SyncPlan, Failure>;

    /// What a provisioning run, `sync` and `bootstrap` each send its host over two connections (D244 B3).
    /// `stamp` is 10 lowercase letters and digits, and MUST be new for every connection: it names what is
    /// copied. Nothing inside the archive MAY hold it, since a run is joined by the archive's own bytes.
    fn host_setup(&self, stamp: &str) -> Result<HostSetup, Failure>;

    /// Its patch check's question: the `commands` value that `up`'s wait and the GPU setup's
    /// wait after its restart send through [`HostPlatform::ssm_document`].
    fn patch_check_command(&self) -> Result<String, Failure>;

    /// Its patch messages.
    fn patch_messages(&self) -> PatchMessages;

    /// Its horizon command: the `commands` value the guard sends to write `horizon`, the Unix time
    /// in seconds, as the host's lease horizon. On `windows/amd64` it writes the digits and an
    /// LF, or the digits alone, never with a CR (pin P12 of v0.12-T02).
    fn horizon_command(&self, horizon: u64) -> Result<String, Failure>;

    /// Its online grow: the script of `grow`'s remote step, before
    /// [`HostPlatform::remote_command`] wraps it.
    fn grow_script(&self) -> Result<String, Failure>;

    /// Its push's zone: the zone the host is given, from the laptop's own Windows zone ID and the
    /// IANA name `agentspace-zone` converts it to. Both Linux platforms return `iana`;
    /// `windows/amd64` returns `windows_zone_id`, checked by its own pattern, or fails.
    fn push_zone(&self, windows_zone_id: &str, iana: &str) -> Result<String, Failure>;

    /// Its push's remote half: the script that, given the token on its stdin, writes the board's
    /// credential and sets `zone`, before [`HostPlatform::remote_command`] wraps it.
    fn push_script(&self, zone: &str) -> Result<String, Failure>;

    /// Its GPU setup for a host whose GPU is `gpu`, `l4` or `l40s` (D206 N2, N3). `None`, the
    /// default and both Linux platforms' answer, when the platform can set no such GPU up.
    fn gpu_setup(&self, gpu: &str) -> Option<GpuSetup> {
        let _ = gpu;
        None
    }

    /// Its disk step: the script that sets one of the host's own disks up, renames it, lets go of it, or asks
    /// whether one can have a place there, before
    /// [`HostPlatform::remote_command`] wraps it (operator.md, disk; D206 E2 to E5, D209 X7). Every
    /// platform has one; the default fails as not built.
    fn disk_script(&self, step: DiskStep<'_>) -> Result<String, Failure> {
        let _ = step;
        Err(Failure {
            message: NO_DISK_STEP.to_string(),
            caller: CallerFailure::NotAvailable,
        })
    }

    /// Its desktop's proof command: the whole remote command of the one connection that `desktop`
    /// holds (D206 V4; #0552). **It is not [`HostPlatform::remote_command`]'s form**, whose shell on
    /// `windows/amd64` does not read a stdin that is held open. For each line of its stdin it
    /// stamps the host's proof of life once and answers `ok` or `failed`, and it ends when its
    /// stdin does. **It MUST NOT stamp on a timer or by itself.** The default is the failure of a
    /// platform whose hosts have no desktop, which is every one but `windows/amd64`.
    fn desktop_proof_command(&self) -> Result<String, Failure> {
        Err(no_desktop())
    }

    /// Its desktop's certificate script: it prints one line, the SHA-1 of the certificate the
    /// host's DCV presents at `address`, one of the host's own, as 40 hexadecimal digits, or fails.
    /// **It ends with [`NOTHING_LISTENS`] when nothing listens on DCV's port there, with
    /// [`NOTHING_ANSWERS`] when an answer took more than 10 seconds, and MUST NOT end with either
    /// for any other failure.** A person compares it with what DCV's viewer shows. Its default is
    /// [`HostPlatform::desktop_proof_command`]'s.
    fn desktop_certificate_script(&self, _address: Ipv4Addr) -> Result<String, Failure> {
        Err(no_desktop())
    }
}

/// The exit code of [`HostPlatform::desktop_certificate_script`] that says that the host's DCV does
/// not run at the address. PowerShell itself ends with 1 when a script fails.
pub const NOTHING_LISTENS: i32 = 3;

/// The one that says that the host's DCV was given a connection and did not answer it, as one that
/// hangs does.
pub const NOTHING_ANSWERS: i32 = 4;

/// The failure of a platform whose hosts have no desktop.
fn no_desktop() -> Failure {
    Failure {
        message: "agentspace: desktop is for a windows/amd64 host alone.".to_string(),
        caller: CallerFailure::Same,
    }
}
