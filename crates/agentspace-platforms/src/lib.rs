//! The platform seam's implementations for `linux/arm64` and `linux/amd64`, and [`for_platform`],
//! which picks a host's (docs/operator.md, The platform seam; D94, D101).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The architect's skeleton, committed before v0.12-T03 (D101's change before T03), built by
//! E0.12-T03-S03 (#0256): every caller that needs a platform's rows (the operator's front, sync,
//! the guard, the push and the ProxyCommand) reaches them through [`for_platform`], and none
//! depends on another's crate for them.
//!
//! - **Every Linux row MUST produce exactly the text or bytes today's step produces**, so that
//!   what reaches ssh or Run Command is unchanged byte for byte when a caller switches to the seam
//!   (operator.md, The platform seam: "Every step this page states for 'today's box' ... is both
//!   Linux columns' step"). Each text below is carried from today's producer unchanged, and named
//!   with it; the unit tests compare each row with a literal fixture copied from that producer, for
//!   both Linux platforms.
//! - **The two Linux platforms MUST differ only in the image, a new stack's instance type and the
//!   localswim CLI's target** (D94; pin P41 of v0.12-T01). A test shows every other row equal.
//! - **The remote command form on Linux is the operator's own POSIX shell text** (operator.md,
//!   What the laptop sends), so [`HostPlatform::remote_command`] gives the script back unchanged,
//!   and the remote command of every row is the row's text itself.
//! - **The bootstrap and `box\system` are the repository's own, embedded at build time byte for
//!   byte**, as `agentspace-sync` embeds them today (D37's addendum, D46).
//! - **A row never prints, starts a program, touches a file or panics**: it returns data or text.

#![forbid(unsafe_code)]

use agentspace_operator_api::{
    Bootstrap, CallerFailure, DiskStep, Failure, HostPlatform, HostSetup, LocalswimTarget,
    PatchMessages, ScriptDelivery, SyncPlan,
};

mod embedded;

// The build script's own rule (D138, B1), compiled here so its unit tests run.
#[cfg(test)]
mod embed_list;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod tests;

/// The skeleton's answer for a step a platform does not build yet. No row gives it, and from
/// E0.12-T03-S03's second part no step of `agentspace-sync` does: its provisioning run calls the
/// EC2 driver's keyed pair for every host (the dev lead's pin P7 of v0.12-T03).
pub const NOT_BUILT: &str = "agentspace: this platform's step is not built yet.";

/// A Linux platform: `linux/arm64` or `linux/amd64`. The two share every row but the image, a new
/// stack's instance type and the localswim CLI's `GOARCH` (D94; pin P41 of v0.12-T01).
#[derive(Debug, Clone, Copy)]
pub struct Linux {
    platform: &'static str,
    image_parameter: Option<&'static str>,
    new_stack_instance_type: Option<&'static str>,
    localswim: LocalswimTarget,
}

/// Canonical's public parameter for Ubuntu 26.04 LTS `server-minimal` on `arm64`, the image a new
/// `linux/arm64` stack is given (D183 M1, M2).
pub const LINUX_ARM64_MINIMAL_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id";

/// Canonical's public parameter for the full Ubuntu 26.04 LTS server image on `arm64`, the image
/// before D183 (D111), kept beside the minimal one so a return to it is one line (D183 M2).
pub const LINUX_ARM64_FULL_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id";

/// Canonical's public parameter for Ubuntu 26.04 LTS `server-minimal` on `amd64`, the image a new
/// `linux/amd64` stack is given (D183 M1, M2).
pub const LINUX_AMD64_MINIMAL_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id";

/// Canonical's public parameter for the full Ubuntu 26.04 LTS server image on `amd64`, the image
/// before D183 (D91's reading, D94), kept beside the minimal one so a return to it is one line
/// (D183 M2).
pub const LINUX_AMD64_FULL_IMAGE: &str =
    "/aws/service/canonical/ubuntu/server/26.04/stable/current/amd64/hvm/ebs-gp3/ami-id";

/// `linux/arm64`: Canonical's public parameter for Ubuntu 26.04 LTS `server-minimal` on `arm64`
/// (D183 M1), and the template's own type.
///
/// The image is this one setting (D183 M2): a return to the full image is one line of product
/// code, `image_parameter` below set to [`LINUX_ARM64_FULL_IMAGE`]; the tests, conformance cases
/// and docs/operator.md rows that pin the minimal parameter change with it. Either way only a new
/// stack takes it: a live stack keeps its image, since an update never passes `ImageId`.
pub static LINUX_ARM64: Linux = Linux {
    platform: "linux/arm64",
    image_parameter: Some(LINUX_ARM64_MINIMAL_IMAGE),
    new_stack_instance_type: None,
    localswim: LocalswimTarget {
        goos: "linux",
        goarch: "arm64",
        file_name: "localswim-linux-arm64",
    },
};

/// `linux/amd64`: Canonical's public parameter for Ubuntu 26.04 LTS `server-minimal` on `amd64`
/// (D183 M1), and `m8a.xlarge`.
///
/// The image is this one setting (D183 M2): a return to the full image is one line of product
/// code, `image_parameter` below set to [`LINUX_AMD64_FULL_IMAGE`]; the tests, conformance cases
/// and docs/operator.md rows that pin the minimal parameter change with it. Either way only a new
/// stack takes it: a live stack keeps its image, since an update never passes `ImageId`.
pub static LINUX_AMD64: Linux = Linux {
    platform: "linux/amd64",
    image_parameter: Some(LINUX_AMD64_MINIMAL_IMAGE),
    new_stack_instance_type: Some("m8a.xlarge"),
    localswim: LocalswimTarget {
        goos: "linux",
        goarch: "amd64",
        file_name: "localswim-linux-amd64",
    },
};

/// The seam for a normalized platform, or `None` for one agentspace does not support.
pub fn for_platform(platform: &str) -> Option<&'static dyn HostPlatform> {
    match platform {
        "linux/arm64" => Some(&LINUX_ARM64),
        "linux/amd64" => Some(&LINUX_AMD64),
        "windows/amd64" => Some(&agentspace_windows::WINDOWS),
        _ => None,
    }
}

/// The bootstrap's remote command: bash reads the script from stdin, to its end, and exits with
/// its status. Today's `agentspace-sync` `bootstrap.rs`, `REMOTE_COMMAND`.
const BOOTSTRAP_REMOTE_COMMAND: &str = "bash -s";

/// The staging folder, in the login user's home (D181 H8; #0489), as `scp` names it after
/// `<alias>:`: relative to the home, with no tilde. The remote commands name the same folder as
/// `~/.agentspace-system`, which the login user's shell expands before `sudo` runs. It MUST NOT be
/// under `/tmp`, where any other login user of the host could put files first.
const STAGING: &str = ".agentspace-system";

/// Sync's row 1: remove the staging folder and everything in it, as root; exit 0 only when it is
/// gone. The folder is named `~/.agentspace-system` (D181 H8; #0489).
const REMOVE_STAGING: &str =
    "sudo -n rm -rf -- ~/.agentspace-system && test ! -e ~/.agentspace-system";

/// Sync's row 4: as root, the staged install with bash, then, only if it exited 0, the staging
/// folder's removal. The folder is named `~/.agentspace-system` (D181 H8; #0489).
const INSTALL: &str = "sudo -n bash ~/.agentspace-system/install.sh \
&& sudo -n rm -rf -- ~/.agentspace-system";

/// Sync's row 5: as the login user, make sure `~/.claude` exists, with its parents. Today's
/// `agentspace-sync` `steps.rs`, `MAKE_CLAUDE_FOLDER` (pin P9 of v0.12-T03).
const MAKE_CLAUDE_FOLDER: &str = "mkdir -p -- ~/.claude";

/// Where `CLAUDE.md` is copied to, as scp names it after `<alias>:`, relative to the login user's
/// home. Today's `agentspace-sync` `syncing.rs`, step 6's target, `{alias}:.claude/CLAUDE.md`.
const CLAUDE_MD_PATH: &str = ".claude/CLAUDE.md";

/// Sync's row 6a: as the login user, the program that joins the preface and `CLAUDE.md` into
/// `~/.codex/AGENTS.md` (D197 R3; #0530). Its own line on stderr is dropped, since `sync` gives one
/// warning in its place, by the exit code.
const CODEX_RULES: &str = "/usr/local/bin/agentspace-codex-rules 2>/dev/null";

/// Where scp puts the built localswim CLI, after `<alias>:`, before row 8 installs it: a file in
/// the login user's home, relative to it with no tilde (D181 H8; #0489). Row 8 names it
/// `~/.agentspace-localswim`. It MUST NOT be under `/tmp`.
const LOCALSWIM_STAGING: &str = ".agentspace-localswim";

/// The file `install.sh` appends each of its `install.sh: warning: ` lines to, emptied as it
/// begins, which a provisioning run's resync copies back after an install that exited 0 (D138 S1,
/// "Ruled a third time for #0350"; operator.md, provision, step 7).
const INSTALL_WARNINGS: &str = "/var/lib/agentspace/install-warnings";

/// Sync's row 8: as root, the staged localswim CLI installed at
/// `/usr/local/lib/localswim/localswim`, then its staged copy removed. The staged copy is named
/// `~/.agentspace-localswim` (D181 H8; #0489).
const INSTALL_LOCALSWIM: &str = "sudo -n install -d -o root -g root -m 0755 \
/usr/local/lib/localswim \
&& sudo -n install -o root -g root -m 0755 ~/.agentspace-localswim /usr/local/lib/localswim/localswim \
&& sudo -n rm -f -- ~/.agentspace-localswim";

/// The set-up's first remote command (D244 B3, D245 P3; [`HostSetup`]): the archive on its stdin,
/// unpacked, checked and handed to its own `setup.sh`.
///
/// - The folder is `~/.agentspace-setup.<10 characters>`, 0700, made new, as the login user.
/// - It refuses, with one line `agentspace-setup: failed unpack 0 <why>` and exit 1, an archive that does
///   not unpack to its end, a first line that is not the known format's, a manifest not in its form, a
///   file that is missing, one whose SHA-256 differs and one the manifest does not name. **The hashes
///   MUST be checked here, before anything of the archive runs.**
/// - **It removes the folder on every refusal, and MUST NOT once `setup.sh` has it**: from there the
///   folder is `setup.sh`'s, whose unit may outlive this connection. So its last act is an `exec`.
/// - `\x22` is the double quote, which FA-15 keeps out of the text. No path it expands holds a blank:
///   the home is reached by a tilde alone, and the rest is relative to it.
const SETUP_RUN: &str = "\
umask 077; export LC_ALL=C; f=; m=manifest.json; \
no() { echo agentspace-setup: failed unpack 0 $*; exit 1; }; \
trap 'case $f in .agentspace-setup.*) cd ~ && rm -rf -- $f;; esac' EXIT; \
trap 'exit 1' HUP INT TERM PIPE; \
cd ~ && f=$(mktemp -d .agentspace-setup.XXXXXXXXXX) && cd $f || no no folder could be made for the archive; \
tar -xzmf - || no the archive could not be unpacked; \
test -f $m && test ! -L $m || no the archive has no manifest; \
sed -n '1{/^{\\x22format\\x22:1,\\x22entries\\x22:\\[$/q};q3' $m || no the format of the archive is not one this host knows; \
sed -znE '\\#^\\{\\x22format\\x22:1,\\x22entries\\x22:\\[\\n(\\{\\x22path\\x22:\\x22[A-Za-z0-9_][A-Za-z0-9._/-]*\\x22,\\x22sha256\\x22:\\x22[0-9a-f]{64}\\x22\\},\\n)*\\{\\x22path\\x22:\\x22[A-Za-z0-9_][A-Za-z0-9._/-]*\\x22,\\x22sha256\\x22:\\x22[0-9a-f]{64}\\x22\\}\\n\\]\\}\\n$#!q3' $m || no a line of the manifest is not in its form; \
b=$(sed -nE 's#^\\{\\x22path\\x22:\\x22([^\\x22]*)\\x22.*$#./\\1#p' $m | sort); \
set -- $(sed -nE 's#^\\{\\x22path\\x22:\\x22([^\\x22]*)\\x22,\\x22sha256\\x22:\\x22([0-9a-f]*)\\x22.*$#\\2 \\1#p' $m); \
while test $# -gt 0; do \
test -f $2 && test ! -L $2 || no the file $2 of the manifest is missing; \
test x$(sha256sum <$2 | cut -c 1-64) = x$1 || no the SHA-256 of $2 is not the one in the manifest; \
shift 2; done; \
a=$(find . ! -type d ! -path ./$m | sort); \
case $a in $b) ;; *) no the archive holds a file that the manifest does not name;; esac; \
test -f setup.sh || no the archive has no setup.sh; \
sudo -n true </dev/null || no sudo could not run a program as root; \
trap - EXIT; exec sudo -n bash ~/$f/setup.sh start ~/$f </dev/null";

/// The set-up's second remote command: the localswim CLI, gzip'd, on its stdin, put at
/// `/usr/local/lib/localswim/localswim`, whole or not at all.
///
/// **Nothing is put in its place unless gzip read the stream to its end and exited 0.** The CLI is then
/// installed beside its place under a name of its own, written to the disk, and renamed over it. Both
/// temporary files are removed on every exit but a kill, and what an earlier kill left is removed first.
///
/// **It exits 255, as a lost connection does, when its stream was cut or it was told to stop**, which is what
/// a restart of the host in the middle of the copy looks like from here, so that the run sends the CLI again.
/// A copy that is there whole and cannot be put in place exits 1, which fails the run.
const SETUP_LOCALSWIM: &str = "\
umask 077; t=; n=; d=/usr/local/lib/localswim; \
trap 'rm -f -- $t; case $n in ?*) sudo -n rm -f -- $n;; esac' EXIT; \
trap 'exit 255' HUP INT TERM PIPE; \
cd ~ && rm -f -- .agentspace-localswim.* && t=$(mktemp .agentspace-localswim.XXXXXXXXXX) || exit 1; \
gzip -dc >$t && test -s $t || exit 255; \
sudo -n install -d -o root -g root -m 0755 $d || exit 1; \
sudo -n find $d -maxdepth 1 -name .agentspace-localswim.\\* -delete; \
n=$d/$t; \
sudo -n install -o root -g root -m 0755 $t $n && sudo -n sync -d $n \
&& sudo -n mv -fT -- $n $d/localswim || exit 1; n=";

/// The patch question, run as root by `AWS-RunShellScript`. Today's `agentspace-box` `wait.rs`,
/// `PATCH_QUESTION`, which `up`'s wait and `sync`'s patch wait both send (operator.md, What up
/// waits for).
const PATCH_QUESTION: &str = "if test -e /run/agentspace/patched; then echo patched; \
elif systemctl is-failed --quiet agentspace-patch.service; then \
if systemctl list-jobs --no-legend agentspace-patch.service | grep -qw -e start -e restart; \
then echo pending; else echo failed; fi; \
elif systemctl is-enabled --quiet agentspace-patch.service; then echo pending; \
else echo unknown; fi";

/// `grow`'s remote step: the root partition and its filesystem grown online. Today's
/// `agentspace-operator` `commands.rs`, `GROW_REMOTE_COMMAND` (operator.md, grow, step 3).
const GROW_SCRIPT: &str = "sudo -n sh -c 'dev=$(findmnt -n -o SOURCE /); \
disk=/dev/$(lsblk -n -o PKNAME $dev); part=$(cat /sys/class/block/${dev##*/}/partition); \
growpart $disk $part; resize2fs $dev && df -h /'";

/// The failure of a disk step whose volume, letter or name is not in its form, which is never sent.
pub const BAD_DISK: &str = "agentspace: A disk's volume ID, letter or name is not in its form, so \
nothing was sent to this Linux host.";

/// `disk`'s remote step (operator.md, disk; D209 X7): run `agentspace-disk`, which holds every check,
/// as root, and exit with its status. A host that has not been synced since the program was added has
/// none: one line on stderr says so, and it exits 1. `None` for a volume, a letter or a name that is
/// not in its form, since each goes inside the script and is refused rather than quoted.
///
/// **A name's step and a rename say more when the program exits 2, its usage error**: an
/// `agentspace-disk` older than names has no `--name`, one older than the rename has no `rename`, and
/// either changes nothing. A letter's step is as it was before names.
fn disk_script(step: DiskStep<'_>) -> Option<String> {
    const PROGRAM: &str = "/usr/local/sbin/agentspace-disk";
    let (DiskStep::Check { name }
    | DiskStep::SetUp { name, .. }
    | DiskStep::Release { name, .. }
    | DiskStep::Rename { to: name, .. }) = step;
    let named = agentspace_values::is_disk_name_form(name);
    let place = match name {
        "D" | "E" | "F" | "G" => format!("--letter {name}"),
        _ if named => format!("--name {name}"),
        _ => return None,
    };
    let arguments = match step {
        DiskStep::Check { .. } | DiskStep::Rename { .. } if !named => return None,
        DiskStep::Check { .. } => format!("check {place}"),
        DiskStep::SetUp { volume, .. }
        | DiskStep::Release { volume, .. }
        | DiskStep::Rename { volume, .. }
            if !is_volume_id(volume) =>
        {
            return None;
        }
        DiskStep::SetUp { volume, gib, .. } => {
            format!("set-up --volume {volume} {place} --gib {gib}")
        }
        DiskStep::Release {
            volume,
            discard_work,
            ..
        } => {
            let discard = if discard_work { " --discard-work" } else { "" };
            format!("release --volume {volume} {place}{discard}")
        }
        DiskStep::Rename { volume, to } => format!("rename --volume {volume} --to {to}"),
    };
    let too_old = if matches!(step, DiskStep::Rename { .. }) {
        "cannot rename a disk yet"
    } else {
        "is older than disks with names"
    };
    let run = if named {
        format!(
            "sudo -n {PROGRAM} {arguments}; c=$?; if test $c -eq 2; then \
             echo 'agentspace-disk on this host {too_old}; run agentspace-operator sync first' >&2; \
             fi; exit $c"
        )
    } else {
        format!("exec sudo -n {PROGRAM} {arguments}")
    };
    Some(format!(
        "if test -x {PROGRAM}; then {run}; fi; \
         echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
    ))
}

/// `vol-<hex>`, the one form of a volume ID that goes inside a script.
fn is_volume_id(volume: &str) -> bool {
    volume.strip_prefix("vol-").is_some_and(|hex| {
        !hex.is_empty()
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The horizon command for `horizon` Unix seconds (operator.md, guard, step 7). Today's
/// `agentspace-box` `guard.rs`, `horizon_command`, whose `i64` the seam's `u64` replaces: a
/// negative horizon is the caller's refusal, as `send_horizon`'s is today, and the digits of every
/// horizon both types hold are the same.
fn horizon_command(horizon: u64) -> String {
    format!(
        "umask 022; mkdir -p -m 755 /run/agentspace \
&& echo {horizon} > /run/agentspace/lease-horizon.new \
&& chmod 644 /run/agentspace/lease-horizon.new \
&& mv -f /run/agentspace/lease-horizon.new /run/agentspace/lease-horizon"
    )
}

/// The push's remote half in the login user's POSIX shell, naming `zone` when it passes the zone
/// check, and the command for the empty zone otherwise (operator.md, What the host does; The time
/// zone). Today's `agentspace-push` `boxside.rs`, `remote_command(zone)`, as #0491 (D181 G5; its
/// pins P7 to P11) widened it to a third line, a project's GitHub token:
/// - **At most three lines are read**, normalized as before (every CR removed, a BOM at the start of
///   the first line removed, empty lines dropped), and only two or three whole lines, each ending in
///   an LF, are accepted. Lines 1 and 2 MUST hold the two `LOCALSWIM_` prefixes, in either order,
///   and a third line MUST start `GITHUB_TOKEN=` and hold a character after it.
/// - **Three lines:** line 3 goes to a temporary file in `~/.config/agentspace` (made 0700 when
///   missing, an existing folder used as it is), renamed over `github.env`; then lines 1 and 2 go
///   to a temporary file in `~/.config/localswim`, renamed over `bot.env`. **Two lines:**
///   `~/.config/agentspace/github.env` is removed first, so a token the laptop no longer sends
///   leaves the host. Either failure exits 1 before `bot.env` is replaced, with no hash line.
/// - **The hash line** is the SHA-256 of `bot.env`'s bytes, then `github.env`'s when one was
///   written: the content's own bytes, as the laptop expects.
/// - Under `umask 077`, so every file is 0600 from the moment it exists. Every temporary file is
///   removed on every exit but its rename, the script prints no part of the content, and the
///   command keeps FA-15's rule: no `%`, no double quote, no control character, and no backslash
///   at its end.
/// - **No path it expands is split into words**, though no double quote may hold one: it works in
///   `~/.config`, reached by a tilde form, whose expansion is never split, and every other path,
///   the temporary files' included, is relative to it (`mktemp localswim/bot.env.XXXXXXXXXX` prints
///   the name as relative as its template). So a home whose path holds a space works.
fn push_script(zone: &str) -> String {
    let mut cmd = String::from(
        "umask 077; export LC_ALL=C; t=; b=; g=; trap 'rm -f -- $t $b $g' EXIT; \
         trap 'exit 1' HUP INT TERM PIPE; \
         mkdir -p ~/.config/localswim && cd ~/.config || exit 1; \
         t=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; \
         timeout 30 head -n 3 | tr -d '\\r' | sed '1s/^\\xEF\\xBB\\xBF//' | sed '/^$/d' >$t || exit 1; \
         n=$(wc -l <$t) || exit 1; \
         case $n in 2|3) ;; *) exit 1;; esac; \
         test $(grep -c '' <$t) -eq $n || exit 1; \
         head -n 2 <$t | grep -q '^LOCALSWIM_URL=.' || exit 1; \
         head -n 2 <$t | grep -q '^LOCALSWIM_TOKEN=.' || exit 1; \
         b=$(mktemp localswim/bot.env.XXXXXXXXXX) || exit 1; \
         head -n 2 <$t >$b || exit 1; \
         if test $n -eq 3; then \
         sed -n 3p <$t | grep -q '^GITHUB_TOKEN=.' || exit 1; \
         mkdir -p agentspace || exit 1; \
         g=$(mktemp agentspace/github.env.XXXXXXXXXX) || exit 1; \
         sed -n 3p <$t >$g || exit 1; \
         mv -f -- $g agentspace/github.env || exit 1; g=; \
         else rm -f -- agentspace/github.env || exit 1; fi; \
         mv -f -- $b localswim/bot.env || exit 1; b=; \
         if test $n -eq 3; then cat localswim/bot.env agentspace/github.env; \
         else cat localswim/bot.env; fi | sha256sum || exit 1;",
    );
    // The last guard: only a zone that passes the zone check is ever put on the host's command
    // line (operator.md, The time zone), whoever calls this.
    if !agentspace_zone::is_valid_zone(zone) {
        cmd.push_str(" exit 0");
    } else {
        cmd.push_str(&format!(
            " if timeout -k 1 5 sudo -n timedatectl set-timezone {zone} </dev/null >/dev/null 2>&1; \
             then echo zone {zone}; else echo zone-failed; fi; exit 0"
        ));
    }
    cmd
}

impl HostPlatform for Linux {
    fn platform(&self) -> &'static str {
        self.platform
    }

    fn image_parameter(&self) -> Option<&'static str> {
        self.image_parameter
    }

    fn new_stack_instance_type(&self) -> Option<&'static str> {
        self.new_stack_instance_type
    }

    fn new_stack_extra_parameters(&self) -> &'static [&'static str] {
        &[]
    }

    fn login_user(&self) -> &'static str {
        "ubuntu"
    }

    fn ssm_document(&self) -> &'static str {
        "AWS-RunShellScript"
    }

    /// The operator's own POSIX shell text, unchanged: on Linux the script is the remote command.
    fn remote_command(&self, script: &str) -> Result<String, Failure> {
        Ok(script.to_string())
    }

    fn bootstrap(&self) -> Result<Bootstrap, Failure> {
        Ok(Bootstrap {
            script: embedded::BOOTSTRAP,
            delivery: ScriptDelivery::Stdin {
                remote_command: self.remote_command(BOOTSTRAP_REMOTE_COMMAND)?,
            },
        })
    }

    fn sync_plan(&self) -> Result<SyncPlan, Failure> {
        Ok(SyncPlan {
            files: embedded::BOX_SYSTEM,
            staging: STAGING.to_string(),
            install_command: self.remote_command(INSTALL)?,
            clear_command: Some(self.remote_command(REMOVE_STAGING)?),
            claude_folder_command: self.remote_command(MAKE_CLAUDE_FOLDER)?,
            claude_md_path: CLAUDE_MD_PATH.to_string(),
            codex_rules_command: Some(self.remote_command(CODEX_RULES)?),
            localswim: self.localswim,
            localswim_staging: LOCALSWIM_STAGING.to_string(),
            localswim_install_command: self.remote_command(INSTALL_LOCALSWIM)?,
            install_warnings_path: Some(INSTALL_WARNINGS.to_string()),
        })
    }

    fn host_setup(&self) -> Result<Option<HostSetup>, Failure> {
        Ok(Some(HostSetup {
            scripts: embedded::SETUP_SCRIPTS,
            run_command: self.remote_command(SETUP_RUN)?,
            localswim_command: self.remote_command(SETUP_LOCALSWIM)?,
        }))
    }

    fn patch_check_command(&self) -> Result<String, Failure> {
        Ok(PATCH_QUESTION.to_string())
    }

    fn patch_messages(&self) -> PatchMessages {
        PatchMessages {
            phase: "Patching Ubuntu (dist-upgrade, reboot if the kernel changed)...".to_string(),
            log_command: "journalctl -u agentspace-patch".to_string(),
        }
    }

    fn horizon_command(&self, horizon: u64) -> Result<String, Failure> {
        Ok(horizon_command(horizon))
    }

    fn grow_script(&self) -> Result<String, Failure> {
        Ok(GROW_SCRIPT.to_string())
    }

    fn disk_script(&self, step: DiskStep<'_>) -> Result<String, Failure> {
        disk_script(step).ok_or_else(|| Failure {
            message: BAD_DISK.to_string(),
            caller: CallerFailure::NotAvailable,
        })
    }

    /// Both Linux platforms give the host the IANA name `agentspace-zone` converted the laptop's
    /// zone to; the Windows zone ID is not used.
    fn push_zone(&self, _windows_zone_id: &str, iana: &str) -> Result<String, Failure> {
        Ok(iana.to_string())
    }

    fn push_script(&self, zone: &str) -> Result<String, Failure> {
        Ok(push_script(zone))
    }
}
