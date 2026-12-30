//! The `windows/amd64` platform seam (docs/operator.md, The platform seam and Windows hosts;
//! D95 to D97, D101).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Each method is one row of operator.md's seam table, `windows/amd64`'s column, and returns data
//! or text only: the operator and `agentspace-sync` run every program and every AWS call, and
//! nothing here starts a program, reads a file at run time, writes anything or panics. The host
//! agent's files, the ones `box_windows.files` names in `box/windows/`, `setup.ps1` and
//! `bootstrap.ps1` among them, are carried in the crate by `build.rs`. A file under `box/windows/` that the list
//! does not name, a cache planted in its `tests` folder included, is not carried and gives a build
//! warning (D138, B1); a file added there MUST be added to the list, to embed it or, with a leading
//! `!`, to leave it out.

#![forbid(unsafe_code)]

use std::net::Ipv4Addr;

use agentspace_operator_api::{
    CallerFailure, Delivery, DiskStep, Failure, GpuSetup, HostPlatform, HostSetup, LocalswimTarget,
    PatchMessages, SyncPlan,
};

// The build script's own rule (D138, B1), compiled here so its unit tests run.
#[cfg(test)]
mod embed_list;
mod encoded;
mod scripts;
mod zone;

pub use encoded::{MAX_LINE, PREFIX, SETUP_PREFIX, TOO_LONG, remote_command_in_pwsh};
pub use scripts::PROGRAM_DATA;
pub use zone::{NO_ZONE, is_windows_zone_id};

include!(concat!(env!("OUT_DIR"), "/box_windows.rs"));

/// What the copy of the first connection's archive, and the folder it is unpacked into, are named in the login
/// user's home, before the connection's stamp. `setup.ps1` knows both by this name.
const SETUP_COPY: &str = ".agentspace-setup-";

/// The same for the copy of the second connection's localswim CLI.
const LOCALSWIM_COPY: &str = ".agentspace-localswim-";

/// Every step that `setup.ps1` knows, in its own table's order.
const STEPS: &[&str] = &[
    "rules",
    "powershell-7",
    "git",
    "uv",
    "claude-code",
    "install",
    "node",
    "gh",
    "cloudwatch",
    "tools",
    "patch",
];

/// `sync`'s. PowerShell 7 is among them since `install` and `patch` run under it; on a host that has it, its step
/// changes nothing.
const SYNC_STEPS: &[&str] = &[
    "rules",
    "powershell-7",
    "install",
    "cloudwatch",
    "tools",
    "patch",
];

/// `bootstrap`'s, by hand.
const BOOTSTRAP_STEPS: &[&str] = &[
    "powershell-7",
    "git",
    "uv",
    "claude-code",
    "node",
    "gh",
    "tools",
];

/// The failure of a set-up whose stamp is not in its form, which is never sent.
pub const BAD_STAMP: &str = "agentspace: A set-up's stamp is not in its form, so nothing was sent to this \
Windows host.";

/// The failure of a disk step whose volume or letter is not in its form, which is never sent.
pub const BAD_DISK: &str = "agentspace: A disk's volume ID or letter is not in its form, so nothing \
was sent to this Windows host.";

/// The `windows/amd64` platform.
#[derive(Debug, Clone, Copy, Default)]
pub struct Windows;

/// The one instance the operator picks for a `windows/amd64` host.
pub static WINDOWS: Windows = Windows;

impl HostPlatform for Windows {
    fn platform(&self) -> &'static str {
        "windows/amd64"
    }

    fn image_parameter(&self) -> Option<&'static str> {
        Some("/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base")
    }

    fn new_stack_instance_type(&self) -> Option<&'static str> {
        Some("m8a.4xlarge")
    }

    fn new_stack_extra_parameters(&self) -> &'static [&'static str] {
        &["RootVolumeGiB=100", "HostOs=windows"]
    }

    fn login_user(&self) -> &'static str {
        "agent"
    }

    fn ssm_document(&self) -> &'static str {
        "AWS-RunPowerShellScript"
    }

    fn remote_command(&self, script: &str) -> Result<String, Failure> {
        encoded::remote_command(script)
    }

    fn sync_plan(&self) -> Result<SyncPlan, Failure> {
        Ok(SyncPlan {
            files: BOX_WINDOWS,
            localswim: LocalswimTarget {
                goos: "windows",
                goarch: "amd64",
                file_name: "localswim-windows-amd64.exe",
            },
        })
    }

    fn host_setup(&self, stamp: &str) -> Result<HostSetup, Failure> {
        // It goes inside both scripts and is a part of a file's name, so it is refused rather than quoted.
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        if stamp.len() != 10 || !stamp.bytes().all(plain) {
            return Err(Failure {
                message: BAD_STAMP.to_string(),
                caller: CallerFailure::NotAvailable,
            });
        }
        Ok(HostSetup {
            // setup.ps1 is one of the sync row's files.
            scripts: &[],
            files_folder: "",
            delivery: Delivery::File {
                archive: format!("{SETUP_COPY}{stamp}.tgz"),
                localswim: format!("{LOCALSWIM_COPY}{stamp}.gz"),
            },
            run_command: encoded::setup_command(&scripts::setup_run(stamp))?,
            localswim_command: encoded::remote_command(&scripts::setup_localswim(stamp))?,
            steps: STEPS,
            sync_steps: SYNC_STEPS,
            bootstrap_steps: BOOTSTRAP_STEPS,
            output: r"C:\ProgramData\agentspace\setup\output",
        })
    }

    fn patch_check_command(&self) -> Result<String, Failure> {
        Ok(scripts::PATCH_CHECK.to_string())
    }

    fn patch_messages(&self) -> PatchMessages {
        PatchMessages {
            phase: "Patching Windows (Windows Update, restart if an update needs one)..."
                .to_string(),
            log_command: "cat C:/ProgramData/agentspace/patch.log".to_string(),
        }
    }

    fn horizon_command(&self, horizon: u64) -> Result<String, Failure> {
        Ok(scripts::horizon(horizon))
    }

    fn grow_script(&self) -> Result<String, Failure> {
        Ok(scripts::grow())
    }

    fn push_zone(&self, windows_zone_id: &str, _iana: &str) -> Result<String, Failure> {
        zone::push_zone(windows_zone_id)
    }

    fn push_script(&self, zone: &str) -> Result<String, Failure> {
        // An empty zone is no zone (What the host does, step 8). Any other is checked again here,
        // since it goes inside the script, and a zone outside the pattern is refused rather than
        // quoted.
        if !zone.is_empty() && !is_windows_zone_id(zone) {
            return Err(zone::no_zone());
        }
        Ok(scripts::push(zone))
    }

    fn gpu_setup(&self, gpu: &str) -> Option<GpuSetup> {
        scripts::gpu_setup(gpu)
    }

    fn disk_script(&self, step: DiskStep<'_>) -> Result<String, Failure> {
        scripts::disk(step).ok_or_else(|| Failure {
            message: BAD_DISK.to_string(),
            caller: CallerFailure::NotAvailable,
        })
    }

    fn desktop_proof_command(&self) -> Result<String, Failure> {
        encoded::remote_command_in_pwsh(scripts::DESKTOP_PROOF)
    }

    fn desktop_certificate_script(&self, address: Ipv4Addr) -> Result<String, Failure> {
        Ok(scripts::desktop_certificate(address))
    }
}

#[cfg(test)]
mod tests;
