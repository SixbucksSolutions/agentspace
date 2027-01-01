//! The command line (docs/operator.md, Command line).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! [`parse`] checks, in this order, and the first failure ends the command: from v1.10, the token
//! guard, an argument that looks like a GitHub token (D181 G4); help; the arguments
//! read from left to right, the first usage error found among them reported (a missing command is
//! found only once the whole line is read); then the two `-Alias` checks; then the five host checks,
//! with v0.12's checks 1a, 3a and 4a each right after the check it mirrors (D91; pin P39 and P55 of
//! v0.12-T01), and v0.12-T06's `retire` form of check 4 and its checks 6 and 7 (D104); then `grow`'s
//! `-GiB` check; then `retire`'s own check, the confirmation (operator.md, retire, its command line;
//! pins P1, P2, P3 and P21 of v0.12-T06); then the last check,
//! a command that needs `-Host`, or `-Host` or `-All`, and was given neither (D128). From v1.10
//! `github-token`'s own checks come right after the command is found, before the `-Alias` checks:
//! `-Project` and `-Remove` are its alone, and it takes no other parameter but `-Quiet`, which
//! every command takes (D181 G4). From v1.11 the checks of `region` and `network` follow them
//! (D183 R4): `-Set` is `region`'s alone and `-Region` `network`'s alone, each a region's name, and
//! neither command takes any other parameter but `-Quiet`; `network` needs `-Region`. From v1.19
//! `shared` takes and needs `-Region` as `network` does (D244 B1). From v1.15 the
//! checks of `disk` follow those (D206 E2): `-Add`, `-Grow` and `-DiscardWork` are its alone, and from
//! v1.16 `-Rename` and `-Name` (D219 N5); `-Remove` takes a value on its line, and it takes no `-All`,
//! `-Alias`, `-InstanceType` or `-Unleased`. A disk's name or letter is checked there and not as it is
//! read, since only there is the platform known (D219 N1). `-Iops` and `-Mbps` are refused as the line is
//! read, whatever its command, since a disk has a size alone (D230 X3, D234 P4). From v1.15
//! `desktop` is for a `windows/amd64` host alone, which it means without `-Platform` too (D206 V4):
//! any other platform is refused right after `retire`'s checks 6 and 7. `-Join` is `desktop`'s alone
//! (D208 S4), checked right after `-Region`. From v1.15 the token guard refuses a Tailscale secret too,
//! and `tailscale-client` takes `-Remove` and `-Quiet` alone (D208 S11). From v1.16 `-Check` is
//! `aws-roles`' alone (D215 U1), checked right after `-Join`, and `aws-roles` takes it or `-Remove`, and
//! `-Quiet`. From v1.26 only `boot-disk` takes `-PutAway` and `-BringBack` (D269 P3). It requires
//! one action after the host checks and accepts `-DryRun`, as `disk -End` does.

use agentspace_hosts::{HostKey, LINUX_ARM64};
use agentspace_values::{
    DISK_MIN_GIB, DISK_NAME_ADVICE, DiskNameError, disk_letter, disk_max_gib, disk_name,
};

use crate::help_text;

/// The commands, in the order operator.md lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Deploy,
    Up,
    Sync,
    Bootstrap,
    Provision,
    Ca,
    Down,
    Status,
    Grow,
    Guard,
    /// From v0.12-T06 (D104): removes one host for good.
    Retire,
    /// From v1.10 (D181 G4): stores or removes a project's GitHub token on the laptop.
    GithubToken,
    /// From v1.11 (D183 R3, R4): shows the current region and the regions with a network, or sets
    /// the current region.
    Region,
    /// From v1.11 (D183 R4, R5): makes agentspace's network in a region that has none.
    Network,
    /// From v1.19 (D244 B1): makes what the new hosts of a region share, or brings it up to date.
    Shared,
    /// From v1.15 (D206 E2, D209 X7): lists, adds, grows or removes the disks a project adds.
    Disk,
    /// From v1.26 (D268 J16), put away or bring back a host's boot disk.
    BootDisk,
    /// From v1.15 (D206 V4, D208 S5): opens the desktop of a project's Windows GPU host in Amazon
    /// DCV's viewer.
    Desktop,
    /// From v1.15 (D208 S11): stores or removes the laptop's Tailscale client.
    TailscaleClient,
    /// From v1.16 (D215 U1): makes, checks or removes agentspace's two AWS roles and their profiles.
    AwsRoles,
}

impl Command {
    /// Every command, in operator.md's order.
    pub const ALL: [Command; 20] = [
        Command::Deploy,
        Command::Up,
        Command::Sync,
        Command::Bootstrap,
        Command::Provision,
        Command::Ca,
        Command::Down,
        Command::Status,
        Command::Grow,
        Command::Guard,
        Command::Retire,
        Command::GithubToken,
        Command::Region,
        Command::Network,
        Command::Shared,
        Command::Disk,
        Command::BootDisk,
        Command::Desktop,
        Command::TailscaleClient,
        Command::AwsRoles,
    ];

    /// The command's name as operator.md spells it: lowercase.
    pub fn name(self) -> &'static str {
        match self {
            Command::Deploy => "deploy",
            Command::Up => "up",
            Command::Sync => "sync",
            Command::Bootstrap => "bootstrap",
            Command::Provision => "provision",
            Command::Ca => "ca",
            Command::Down => "down",
            Command::Status => "status",
            Command::Grow => "grow",
            Command::Guard => "guard",
            Command::Retire => "retire",
            Command::GithubToken => "github-token",
            Command::Region => "region",
            Command::Network => "network",
            Command::Shared => "shared",
            Command::Disk => "disk",
            Command::BootDisk => "boot-disk",
            Command::Desktop => "desktop",
            Command::TailscaleClient => "tailscale-client",
            Command::AwsRoles => "aws-roles",
        }
    }

    /// Matches a whole command name without regard to case; an abbreviation is unknown.
    pub fn from_arg(arg: &str) -> Option<Command> {
        Command::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(arg))
    }
}

/// Which help text an argument list asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpLevel {
    /// The top level's.
    Top,
    /// One command's.
    Command(Command),
}

/// The text printed to stdout for `level`, byte for byte as docs/operator.md gives it, with a line
/// feed after every line.
pub fn help(level: HelpLevel) -> &'static str {
    match level {
        HelpLevel::Top => help_text::TOP,
        HelpLevel::Command(Command::Deploy) => help_text::DEPLOY.as_str(),
        HelpLevel::Command(Command::Up) => help_text::UP,
        HelpLevel::Command(Command::Sync) => help_text::SYNC,
        HelpLevel::Command(Command::Bootstrap) => help_text::BOOTSTRAP,
        HelpLevel::Command(Command::Provision) => help_text::PROVISION,
        HelpLevel::Command(Command::Ca) => help_text::CA,
        HelpLevel::Command(Command::Down) => help_text::DOWN,
        HelpLevel::Command(Command::Status) => help_text::STATUS,
        HelpLevel::Command(Command::Grow) => help_text::GROW,
        HelpLevel::Command(Command::Guard) => help_text::GUARD,
        HelpLevel::Command(Command::Retire) => help_text::RETIRE,
        HelpLevel::Command(Command::GithubToken) => help_text::GITHUB_TOKEN,
        HelpLevel::Command(Command::Region) => help_text::REGION,
        HelpLevel::Command(Command::Network) => help_text::NETWORK,
        HelpLevel::Command(Command::Shared) => help_text::SHARED,
        HelpLevel::Command(Command::Disk) => help_text::DISK,
        HelpLevel::Command(Command::BootDisk) => help_text::BOOT_DISK,
        HelpLevel::Command(Command::Desktop) => help_text::DESKTOP,
        HelpLevel::Command(Command::TailscaleClient) => help_text::TAILSCALE_CLIENT,
        HelpLevel::Command(Command::AwsRoles) => help_text::AWS_ROLES,
    }
}

/// What a `disk` line asks for (D206 E2, E4). `name` is a disk's letter, `D` to `G` in upper case, or,
/// on a Linux platform, its name (D219 N1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskAction {
    /// With no action the host's disks are listed.
    List,
    /// `-End [-DryRun]` applies the hold's terms, or only reports what would happen.
    End { dry_run: bool },
    /// `-Add <name or letter> -GiB <n>`: a disk of at least `gib` GiB, 32 to `disk_max_gib`.
    Add { name: String, gib: i32 },
    /// `-Grow <name or letter> -GiB <n>`: `gib` GiB more, 1 to `disk_max_gib`.
    Grow { name: String, gib: i32 },
    /// `-Rename <name or letter> -Name <new name>`, a Linux host's alone (D219 N5): the disk's name is
    /// `to` from then on.
    Rename { name: String, to: String },
    /// `-Remove <name or letter>`, confirmed: the disk and everything on it. With `-DiscardWork`, a Linux
    /// host's alone, nobody looks for work on it first (D209 X13).
    Remove { name: String, discard_work: bool },
}

/// The one action selected on a `boot-disk` line (D269 P3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootDiskAction {
    PutAway { dry_run: bool },
    BringBack { dry_run: bool },
}

/// A command line that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub command: Command,
    /// `-GiB`, default 2. Only `grow` uses it, and for `grow` it is 1 or more.
    pub gib: i32,
    /// `-Alias`, as given, or `None` when it was not: `up` then pushes over the host's own alias
    /// (D128). Only `up` takes it.
    pub alias: Option<String>,
    /// The normalized `-Host` argument, a project with an optional hostname (D259 H12).
    /// Its platform may follow it on the command line.
    pub host: Option<String>,
    /// `-All`: every host in the host registry.
    pub all: bool,
    /// `-InstanceType`. Only `deploy` takes it, for every host.
    pub instance_type: Option<String>,
    pub quiet: bool,
    /// `-Platform`, normalized by the lease CLI's own parser, and one of [`PLATFORMS`];
    /// `linux/arm64` without it (D91), and `windows/amd64` for `desktop` (D206 V4). It is given only with `-Host`, so with no `-Host` it is
    /// always `linux/arm64`, and with `-Host`, `-Platform linux/arm64` is the same as none.
    pub platform: String,
    /// `-Confirm`, as given: `retire`'s, which compares it byte for byte with the host's name
    /// (D104; pins P1 and P2 of v0.12-T06), and from v1.15 `disk -Remove`'s, which compares it with
    /// the disk's (D206 E2). Every other command given it is refused by check 6.
    pub confirm: Option<String>,
    /// `-Unleased`, from v1.05 (D153 F3, D158 U4): `down`'s alone, with `-Host`. The stop stops
    /// nothing when a live lease of the project on the platform exists, or the host's
    /// `provision.lock` is held, and writes no alias and signs no certificate.
    pub unleased: bool,
    /// `-Project`, from v1.10 (D181 G4): `github-token`'s alone, which needs it, in its normalized
    /// form as `-Host`'s is. `None` for every other command.
    pub project: Option<String>,
    /// `-Remove`, from v1.10 (D181 G4): `github-token`'s alone, which then deletes the project's
    /// token in place of storing one. From v1.15 `tailscale-client`'s too, for the Tailscale client
    /// (D208 S11), and from v1.16 `aws-roles`', for the two profiles and the two roles (D215 U1).
    /// `disk`'s `-Remove`, which takes a value, is in [`Request::disk`].
    pub remove: bool,
    /// `-Set`, from v1.11 (D183 R4): `region`'s alone, a region's name as given, which becomes the
    /// current region. `None` for every other command, and for `region` without it.
    pub set: Option<String>,
    /// `-Region`, from v1.11 (D183 R4, R5): `network`'s, and from v1.19 `shared`'s (D244 B1), which
    /// both need it, a region's name as given. `None` for every other command.
    pub network_region: Option<String>,
    /// From v1.15 (D206 E2): what `disk` is to do. `None` for every other command.
    pub disk: Option<DiskAction>,
    /// Only `boot-disk` sets this.
    pub boot_disk: Option<BootDiskAction>,
    /// `-Join`, from v1.15 (D208 S4): `desktop`'s alone. The host joins Tailscale first, once a
    /// person has approved it.
    pub join: bool,
    /// `-Check`, from v1.16 (D215 U1): `aws-roles`' alone, which then changes nothing and says what
    /// differs.
    pub check: bool,
}

impl Request {
    /// The host the line names, once the platform and its default are known.
    pub fn host_key(&self) -> Option<HostKey> {
        self.host
            .as_deref()
            .map(|host| host_key(host, &self.platform))
    }
}

/// The same key for dispatch and for both destructive confirmations (D259 H12).
fn host_key(host: &str, platform: &str) -> HostKey {
    match host.split_once('.') {
        Some((project, name)) => HostKey::named(project, platform, name),
        None => HostKey::new(host, platform),
    }
}

/// A bare project retains its normalization. The hostname is taken verbatim.
fn host_argument(value: &str) -> Option<String> {
    let Some((project, name)) = value.split_once('.') else {
        return agentspace_values::project(value).ok();
    };
    if project.trim_end() != project || !agentspace_values::is_host_name_form(name) {
        return None;
    }
    Some(format!(
        "{}.{name}",
        agentspace_values::project(project).ok()?
    ))
}

/// The platforms agentspace supports, as `-Platform` normalizes them (D91, D98; pin P21 of
/// v0.12-T01).
pub const PLATFORMS: [&str; 3] = [LINUX_ARM64, "linux/amd64", "windows/amd64"];

/// What a command line asks for. One is made in a run, so its size costs nothing.
#[expect(
    clippy::large_enum_variant,
    reason = "A run makes one, so the room that a small variant wastes costs nothing"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// Print this help to stdout, exit 0, and do nothing else.
    Help(HelpLevel),
    /// Run this request.
    Run(Request),
    /// A usage error or an `-Alias` refusal: the whole `agentspace: ` line, without its line feed.
    /// Nothing is written to stdout, nothing is started, and the exit code is 1.
    Failure(String),
}

/// The default `-GiB`.
pub const DEFAULT_GIB: i32 = 2;

const COMMANDS_TEXT: &str = "The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles.";
const ALIAS_APPLIES: &str = "agentspace: -Alias applies to up alone.";
const ALL_APPLIES: &str = "agentspace: -All applies to status, down and sync alone.";
const HOST_AND_ALL: &str = "agentspace: -Host and -All cannot be given together.";
const PROVISION_NEEDS_HOST: &str = "agentspace: provision needs -Host <project>.";
const INSTANCE_TYPE_APPLIES: &str = "agentspace: -InstanceType applies to deploy alone.";
const PLATFORM_AND_ALL: &str = "agentspace: -Platform and -All cannot be given together.";
/// The one platform `desktop` is for, and the one it means without `-Platform` (D206 V4).
pub(crate) const WINDOWS_AMD64: &str = "windows/amd64";
const PLATFORM_NEEDS_HOST: &str = "agentspace: -Platform needs -Host <project>.";
const RETIRE_NEEDS_HOST: &str = "agentspace: retire needs -Host <project>.";
const CONFIRM_APPLIES: &str = "agentspace: -Confirm applies to retire, disk and aws-roles alone.";
const RETIRE_NEEDS_CONFIRM: &str = "agentspace: retire needs -Confirm <host name>.";
const DESKTOP_PLATFORM: &str = "agentspace: desktop is for a windows/amd64 host alone.";
const UNLEASED_APPLIES: &str = "agentspace: -Unleased applies to down alone.";
const UNLEASED_AND_ALL: &str = "agentspace: -Unleased and -All cannot be given together.";
const UNLEASED_NEEDS_HOST: &str = "agentspace: down -Unleased needs -Host <project>.";
const ALIAS_INVALID: &str = "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'.";
/// The token guard's refusal (D181 G4): a GitHub token never stands on a command line.
const TOKEN_ON_LINE: &str = "agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.";
/// The same guard's refusal of a Tailscale secret, from v1.15 (D208 S11).
const TAILSCALE_ON_LINE: &str = "agentspace: A Tailscale secret MUST NOT be given on the command line. tailscale-client reads it from stdin.";
/// What every secret of Tailscale's holds: a client's, a key's and an access token's alike.
const TAILSCALE_MARK: &str = "tskey-";
const GITHUB_TOKEN_NEEDS_PROJECT: &str = "agentspace: github-token needs -Project <project>.";
/// From v1.11 (D183 R4): `network` without `-Region`.
const NETWORK_NEEDS_REGION: &str = "agentspace: network needs -Region <region>.";
/// From v1.19 (D244 B1): `shared` without `-Region`.
const SHARED_NEEDS_REGION: &str = "agentspace: shared needs -Region <region>.";
/// `aws-roles`' own refusal, from v1.16 (D215 U1).
const CHECK_AND_REMOVE: &str = "agentspace: -Check and -Remove cannot be given together.";
const CHECK_AND_CONFIRM: &str = "agentspace: -Check and -Confirm cannot be given together.";
/// `disk`'s own refusals, from v1.15 (D206 E2).
const DISK_PLATFORM: &str =
    "agentspace: disk needs -Platform linux/arm64, linux/amd64 or windows/amd64.";
const DISK_ONE_OF: &str = "agentspace: disk takes one of -Add, -Grow, -Rename and -Remove.";
/// `-Rename`'s and `-Name`'s, from v1.16 (D219 N5).
const NAME_APPLIES: &str = "agentspace: -Name applies to disk's -Rename alone.";
const RENAME_NOT_WINDOWS: &str =
    "agentspace: -Rename is not for a windows/amd64 host, whose disks have letters.";
const RENAME_NEEDS_NAME: &str = "agentspace: disk -Rename needs -Name <new name>.";
const DISK_GIB_APPLIES: &str = "agentspace: -GiB applies to disk's -Add and -Grow alone.";
const DISK_CONFIRM_APPLIES: &str = "agentspace: -Confirm applies to disk's -Remove alone.";
const DISK_NEEDS_CONFIRM: &str = "agentspace: disk -Remove needs -Confirm <host name>:<disk>.";
/// `-DiscardWork`'s, from v1.15 (D209 X13).
const DISCARD_APPLIES: &str = "agentspace: -DiscardWork applies to disk's -Remove alone.";
const DISCARD_NOT_WINDOWS: &str = "agentspace: -DiscardWork is not for a windows/amd64 host, whose disks are removed with no look for work.";
/// What a region's name is, for the refusal of a `-Set` or `-Region` value that is not one
/// (`agentspace_state::is_region`).
const REGION_FORM: &str = "an AWS region's name such as us-east-1: two lowercase letters, one or more lowercase words and one or two digits, joined by hyphens";
/// What a GitHub token's text holds anywhere in it, and what its classic forms start with (D181
/// G4): an argument that holds the one, or one of the others where a word starts, is refused before
/// anything else is read.
const TOKEN_MARK: &str = "github_pat_";
const TOKEN_STARTS: [&str; 5] = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"];

/// Which parameter an argument names, matched without regard to case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Param {
    Gib,
    Alias,
    Host,
    InstanceType,
    Platform,
    Confirm,
    Quiet,
    All,
    Unleased,
    /// From v1.10: `github-token`'s project (D181 G4).
    Project,
    /// From v1.10: `github-token`'s switch that deletes the token (D181 G4). From v1.15, on a line
    /// whose command is `disk`, it takes the name or letter of the disk to remove (D206 E2).
    Remove,
    /// From v1.11: `region`'s new current region (D183 R4).
    Set,
    /// From v1.11: `network`'s region (D183 R4, R5), and from v1.19 `shared`'s (D244 B1).
    Region,
    /// From v1.15: the name or letter of the disk `disk` makes or raises (D206 E2).
    Add,
    /// From v1.15: the name or letter of the disk `disk` grows (D206 E2).
    Grow,
    /// From v1.16: the name or letter of the disk `disk` renames, and its new name (D219 N5).
    Rename,
    Name,
    /// From v1.15: `disk -Remove`'s switch that has nobody look for work first (D209 X13).
    DiscardWork,
    End,
    PutAway,
    BringBack,
    DryRun,
    /// What v1.16's `disk -Add` took for a disk's speed. Each still takes a value, so that help finds the
    /// line's command after it, and is refused as the line is read (D234 P4).
    Iops,
    Mbps,
    /// From v1.15: `desktop`'s switch that lets the host join Tailscale (D208 S4).
    Join,
    /// From v1.16: `aws-roles`' switch that changes nothing (D215 U1).
    Check,
}

impl Param {
    fn from_arg(arg: &str) -> Option<Param> {
        if arg.eq_ignore_ascii_case("-GiB") {
            Some(Param::Gib)
        } else if arg.eq_ignore_ascii_case("-Alias") {
            Some(Param::Alias)
        } else if arg.eq_ignore_ascii_case("-Host") {
            Some(Param::Host)
        } else if arg.eq_ignore_ascii_case("-InstanceType") {
            Some(Param::InstanceType)
        } else if arg.eq_ignore_ascii_case("-Platform") {
            Some(Param::Platform)
        } else if arg.eq_ignore_ascii_case("-Confirm") {
            Some(Param::Confirm)
        } else if arg.eq_ignore_ascii_case("-Quiet") {
            Some(Param::Quiet)
        } else if arg.eq_ignore_ascii_case("-All") {
            Some(Param::All)
        } else if arg.eq_ignore_ascii_case("-Unleased") {
            Some(Param::Unleased)
        } else if arg.eq_ignore_ascii_case("-Project") {
            Some(Param::Project)
        } else if arg.eq_ignore_ascii_case("-Remove") {
            Some(Param::Remove)
        } else if arg.eq_ignore_ascii_case("-Set") {
            Some(Param::Set)
        } else if arg.eq_ignore_ascii_case("-Region") {
            Some(Param::Region)
        } else if arg.eq_ignore_ascii_case("-Add") {
            Some(Param::Add)
        } else if arg.eq_ignore_ascii_case("-Grow") {
            Some(Param::Grow)
        } else if arg.eq_ignore_ascii_case("-Rename") {
            Some(Param::Rename)
        } else if arg.eq_ignore_ascii_case("-Name") {
            Some(Param::Name)
        } else if arg.eq_ignore_ascii_case("-DiscardWork") {
            Some(Param::DiscardWork)
        } else if arg.eq_ignore_ascii_case("-End") {
            Some(Param::End)
        } else if arg.eq_ignore_ascii_case("-PutAway") {
            Some(Param::PutAway)
        } else if arg.eq_ignore_ascii_case("-BringBack") {
            Some(Param::BringBack)
        } else if arg.eq_ignore_ascii_case("-DryRun") {
            Some(Param::DryRun)
        } else if arg.eq_ignore_ascii_case("-Iops") {
            Some(Param::Iops)
        } else if arg.eq_ignore_ascii_case("-Mbps") {
            Some(Param::Mbps)
        } else if arg.eq_ignore_ascii_case("-Join") {
            Some(Param::Join)
        } else if arg.eq_ignore_ascii_case("-Check") {
            Some(Param::Check)
        } else {
            None
        }
    }

    /// The parameter as operator.md spells it, whatever case was given.
    fn name(self) -> &'static str {
        match self {
            Param::Gib => "-GiB",
            Param::Alias => "-Alias",
            Param::Host => "-Host",
            Param::InstanceType => "-InstanceType",
            Param::Platform => "-Platform",
            Param::Confirm => "-Confirm",
            Param::Quiet => "-Quiet",
            Param::All => "-All",
            Param::Unleased => "-Unleased",
            Param::Project => "-Project",
            Param::Remove => "-Remove",
            Param::Set => "-Set",
            Param::Region => "-Region",
            Param::Add => "-Add",
            Param::Grow => "-Grow",
            Param::Rename => "-Rename",
            Param::Name => "-Name",
            Param::DiscardWork => "-DiscardWork",
            Param::End => "-End",
            Param::PutAway => "-PutAway",
            Param::BringBack => "-BringBack",
            Param::DryRun => "-DryRun",
            Param::Iops => "-Iops",
            Param::Mbps => "-Mbps",
            Param::Join => "-Join",
            Param::Check => "-Check",
        }
    }

    /// Whether the next argument is this parameter's value. `-Remove` takes one on a line whose
    /// command is `disk` ([`names_disk`]), and is a switch on every other.
    fn takes_value(self, for_disk: bool) -> bool {
        match self {
            Param::Quiet
            | Param::All
            | Param::Unleased
            | Param::DiscardWork
            | Param::End
            | Param::PutAway
            | Param::BringBack
            | Param::DryRun
            | Param::Join
            | Param::Check => false,
            Param::Remove => for_disk,
            _ => true,
        }
    }
}

/// Whether the line's command is `disk`, found before the line is read, since `-Remove` takes a
/// value for `disk` alone and may stand before the command (D206 E2): the command is the first
/// argument that is a command's name and is not another parameter's value. `-Remove` is read as a
/// switch here, so its value is passed over as an argument that names no command.
fn names_disk(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if let Some(p) = Param::from_arg(arg) {
            if p.takes_value(false) && i < args.len() && !is_help(&args[i]) {
                i += 1;
            }
        } else if let Some(command) = Command::from_arg(arg) {
            return command == Command::Disk;
        }
    }
    false
}

/// Whether an argument looks like a GitHub token (D181 G4): it holds `github_pat_` anywhere, or
/// `ghp_`, `gho_`, `ghu_`, `ghs_` or `ghr_` at its start or right after a character that is not an
/// ASCII letter, a digit or `_`, so `-Project=ghp_...` and `-ghp_...`, which a usage error would
/// echo, are refused too. Compared exactly, case and all.
fn looks_like_a_token(arg: &str) -> bool {
    arg.contains(TOKEN_MARK)
        || TOKEN_STARTS.iter().any(|start| {
            arg.match_indices(start).any(|(at, _)| {
                arg[..at]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
            })
        })
}

fn is_help(arg: &str) -> bool {
    arg.eq_ignore_ascii_case("-h") || arg.eq_ignore_ascii_case("--help")
}

/// The argument as given, with each control character written as `?`, so that a message stays one
/// line.
fn shown(arg: &str) -> String {
    arg.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Which help a line that holds a help argument gets (gap FB-11): the line is read from left to
/// right, the argument after `-GiB`, `-Alias`, `-Host`, `-InstanceType`, `-Platform`, `-Confirm`,
/// from v1.10 `-Project`, from v1.11 `-Set` or `-Region`, from v1.15 `-Add` or `-Grow`, or from v1.16
/// `-Rename`, `-Name`, `-Iops` or `-Mbps`, though the last two are refused on any other line, and
/// `-Remove` on a line whose command is `disk`, is that parameter's value unless it is help, an
/// argument that starts with `-` and is not a value counts as a parameter, known or not, and the
/// command is the first argument that is none of a parameter, a parameter's value and help.
fn help_level(args: &[String]) -> HelpLevel {
    let for_disk = names_disk(args);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if is_help(arg) {
            i += 1;
            continue;
        }
        if let Some(p) = Param::from_arg(arg) {
            i += 1;
            if p.takes_value(for_disk) && i < args.len() && !is_help(&args[i]) {
                i += 1;
            }
            continue;
        }
        // An argument that starts with `-` and is not a parameter's value counts as a parameter,
        // known or not, so it is skipped: `-Foo up -h` prints `up`'s help.
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        return match Command::from_arg(arg) {
            Some(c) => HelpLevel::Command(c),
            None => HelpLevel::Top,
        };
    }
    HelpLevel::Top
}

/// The form of `-GiB`: an optional `+` or `-`, one or more ASCII digits, within the range of a 32-bit
/// signed integer.
fn parse_whole(value: &str) -> Option<i32> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // `i64` holds the range with room for the sign. A longer run of digits has leading zeros or is
    // out of range, and the trimmed form tells which.
    let trimmed = digits.trim_start_matches('0');
    if trimmed.len() > 10 {
        return None;
    }
    let magnitude: i64 = if trimmed.is_empty() {
        0
    } else {
        trimmed.parse().ok()?
    };
    let signed = if value.starts_with('-') {
        -magnitude
    } else {
        magnitude
    };
    i32::try_from(signed).ok()
}

/// `^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*\z`, case-sensitively: an EC2 instance type's form.
fn valid_instance_type(value: &str) -> bool {
    let part = |p: &str| {
        let b = p.as_bytes();
        let plain = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
        b.first().is_some_and(|&c| plain(c)) && b.iter().all(|&c| plain(c) || c == b'-')
    };
    // The class `[a-z0-9-]` holds no `.`, so the one dot is the one the pattern names.
    match value.split_once('.') {
        Some((family, size)) => part(family) && part(size),
        None => false,
    }
}

/// Whether the family of `value`, an instance type of the form above, the part before its dot, is
/// one of the latest-generation C, M and R families of `platform` in the EC2 driver's size map
/// (D138, O2). The families are the map's own, never restated here.
fn latest_family_type(platform: &str, value: &str) -> bool {
    let family = value.split('.').next().unwrap_or("");
    agentspace_driver_ec2::is_latest_family_on(platform, family)
}

/// Whether `-InstanceType` takes `value`, of the form above, on `platform`: on `windows/amd64` a type
/// the driver's map holds there, exactly, a GPU type included, since no smaller one is a Windows host's
/// (D206 G7; D249 W1); on a Linux platform a type of one of the latest-generation
/// families.
fn takes_instance_type(platform: &str, value: &str) -> bool {
    if platform == WINDOWS_AMD64 {
        return agentspace_driver_ec2::is_mapped_on(platform, value);
    }
    latest_family_type(platform, value)
}

/// The refusal of `value`, which [`takes_instance_type`] does not take on `platform`. The types and
/// the families it lists are the driver's own, never restated here.
fn instance_type_refused(platform: &str, value: &str) -> String {
    let value = shown(value);
    if platform == WINDOWS_AMD64 {
        let types = one_of(&agentspace_driver_ec2::types_on(platform));
        return format!(
            "agentspace: -InstanceType MUST be, for {platform}, one of agentspace's types there: {types}, not '{value}'."
        );
    }
    let families = one_of(&agentspace_driver_ec2::latest_families_on(platform));
    format!(
        "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for {platform} ({families}; never T class), not '{value}'."
    )
}

/// `names` as a refusal lists them: `c9g, m9g, r9g, c9gd, m9gd or r9gd`.
fn one_of<T: AsRef<str>>(names: &[T]) -> String {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// `^[A-Za-z0-9._-]+\z`, case-sensitively, and not starting with `-`.
fn valid_alias(alias: &str) -> bool {
    !alias.is_empty()
        && !alias.starts_with('-')
        && alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Reads a command line, the program's own name excluded.
pub fn parse(args: &[String]) -> Parsed {
    // The token guard, first of all, for every command and for none (D181 G4): no argument is
    // echoed, and nothing else is read.
    if args.iter().any(|a| looks_like_a_token(a)) {
        return Parsed::Failure(TOKEN_ON_LINE.to_string());
    }
    if args.iter().any(|a| a.contains(TAILSCALE_MARK)) {
        return Parsed::Failure(TAILSCALE_ON_LINE.to_string());
    }
    if args.iter().any(|a| is_help(a)) {
        return Parsed::Help(help_level(args));
    }

    let mut command: Option<Command> = None;
    let mut gib: Option<i32> = None;
    let mut gib_text: Option<String> = None;
    let mut alias: Option<String> = None;
    let mut host: Option<String> = None;
    let mut instance_type: Option<String> = None;
    let mut platform: Option<String> = None;
    let mut confirm: Option<String> = None;
    let mut quiet = false;
    let mut all = false;
    let mut unleased = false;
    let mut project: Option<String> = None;
    let mut remove = false;
    let mut join = false;
    let mut check = false;
    let mut seen_project = false;
    let mut seen_gib = false;
    let mut seen_alias = false;
    let mut seen_host = false;
    let mut seen_instance_type = false;
    let mut seen_platform = false;
    let mut seen_confirm = false;
    let mut set: Option<String> = None;
    let mut network_region: Option<String> = None;
    let mut seen_set = false;
    let mut seen_region = false;
    let for_disk = names_disk(args);
    let mut add: Option<String> = None;
    let mut grow: Option<String> = None;
    let mut remove_disk: Option<String> = None;
    let mut seen_add = false;
    let mut seen_grow = false;
    let mut rename: Option<String> = None;
    let mut new_name: Option<String> = None;
    let mut seen_rename = false;
    let mut seen_name = false;
    let mut discard_work = false;
    let mut end = false;
    let mut put_away = false;
    let mut bring_back = false;
    let mut dry_run = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if let Some(p) = Param::from_arg(arg) {
            let seen = match p {
                Param::Gib => &mut seen_gib,
                Param::Alias => &mut seen_alias,
                Param::Host => &mut seen_host,
                Param::InstanceType => &mut seen_instance_type,
                Param::Platform => &mut seen_platform,
                Param::Confirm => &mut seen_confirm,
                Param::Quiet => &mut quiet,
                Param::All => &mut all,
                Param::Unleased => &mut unleased,
                Param::Project => &mut seen_project,
                Param::Remove => &mut remove,
                Param::Set => &mut seen_set,
                Param::Region => &mut seen_region,
                Param::Add => &mut seen_add,
                Param::Grow => &mut seen_grow,
                Param::Rename => &mut seen_rename,
                Param::Name => &mut seen_name,
                Param::DiscardWork => &mut discard_work,
                Param::End => &mut end,
                Param::PutAway => &mut put_away,
                Param::BringBack => &mut bring_back,
                Param::DryRun => &mut dry_run,
                Param::Iops | Param::Mbps => {
                    return Parsed::Failure(format!(
                        "agentspace: A disk has a size alone, so leave {} out.",
                        p.name()
                    ));
                }
                Param::Join => &mut join,
                Param::Check => &mut check,
            };
            // At each argument a repeated name is found before a missing value, so
            // `-GiB 1 -GiB` reports the repeat.
            if *seen {
                return Parsed::Failure(format!(
                    "agentspace: {} is given more than once.",
                    p.name()
                ));
            }
            *seen = true;
            if p.takes_value(for_disk) {
                let Some(value) = args.get(i) else {
                    return Parsed::Failure(format!("agentspace: {} needs a value.", p.name()));
                };
                i += 1;
                match p {
                    Param::Gib => {
                        let Some(n) = parse_whole(value) else {
                            return Parsed::Failure(format!(
                                "agentspace: -GiB MUST be a whole number, not '{}'.",
                                shown(value)
                            ));
                        };
                        gib = Some(n);
                        gib_text = Some(value.clone());
                    }
                    Param::Host => match host_argument(value) {
                        Some(argument) => host = Some(argument),
                        None if value.contains('.') => {
                            return Parsed::Failure(format!(
                                "agentspace: -Host MUST be <project>.<hostname> or <project>. Use 3 to 30 lowercase letters, digits and single internal hyphens for the hostname. Received '{}'.",
                                shown(value)
                            ));
                        }
                        None => {
                            return Parsed::Failure(format!(
                                "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '{}'.",
                                shown(value)
                            ));
                        }
                    },
                    Param::InstanceType => {
                        if !valid_instance_type(value) {
                            return Parsed::Failure(format!(
                                "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '{}'.",
                                shown(value)
                            ));
                        }
                        // The family check is not made here: it needs -Platform, which may stand
                        // after this value, and comes after the command's own check (below).
                        instance_type = Some(value.clone());
                    }
                    Param::Platform => match parse_platform(value) {
                        Ok(normalized) => platform = Some(normalized),
                        Err(message) => return Parsed::Failure(message),
                    },
                    // `-Host`'s form and normalization, with its own name (D181 G4).
                    Param::Project => match agentspace_values::project(value) {
                        Ok(name) => project = Some(name),
                        Err(_) => {
                            return Parsed::Failure(format!(
                                "agentspace: -Project MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '{}'.",
                                shown(value)
                            ));
                        }
                    },
                    // A region's name, as given, from v1.11 (D183 R4): never normalized.
                    Param::Set | Param::Region => {
                        if !agentspace_state::is_region(value) {
                            return Parsed::Failure(format!(
                                "agentspace: {} MUST be {REGION_FORM}, not '{}'.",
                                p.name(),
                                shown(value)
                            ));
                        }
                        if p == Param::Set {
                            set = Some(value.clone());
                        } else {
                            network_region = Some(value.clone());
                        }
                    }
                    // A disk, from v1.15 (D206 E2), checked by `disk_action`, where the platform is
                    // known (D219 N1). `-Remove` is here for `disk` alone.
                    Param::Add => add = Some(value.clone()),
                    Param::Grow => grow = Some(value.clone()),
                    Param::Rename => rename = Some(value.clone()),
                    Param::Name => new_name = Some(value.clone()),
                    Param::Remove => remove_disk = Some(value.clone()),
                    // Any argument, with no form of its own to check (operator.md, Command line).
                    Param::Confirm => confirm = Some(value.clone()),
                    Param::Alias => alias = Some(value.clone()),
                    // None of these comes here: a switch takes no value, and the last two are refused above.
                    Param::Quiet
                    | Param::All
                    | Param::Unleased
                    | Param::DiscardWork
                    | Param::End
                    | Param::PutAway
                    | Param::BringBack
                    | Param::DryRun
                    | Param::Join
                    | Param::Check
                    | Param::Iops
                    | Param::Mbps => {}
                }
            }
        } else if arg.starts_with('-') {
            return Parsed::Failure(format!("agentspace: Unknown parameter '{}'.", shown(arg)));
        } else if command.is_some() {
            return Parsed::Failure(format!("agentspace: Unexpected argument '{}'.", shown(arg)));
        } else {
            match Command::from_arg(arg) {
                Some(c) => command = Some(c),
                None => {
                    return Parsed::Failure(format!(
                        "agentspace: Unknown command '{}'. {COMMANDS_TEXT}",
                        shown(arg)
                    ));
                }
            }
        }
    }

    let Some(command) = command else {
        return Parsed::Failure(format!("agentspace: No command given. {COMMANDS_TEXT}"));
    };

    // `github-token`'s checks, from v1.10 (D181 G4), before the `-Alias` checks: every line that
    // holds `-Project`, `-Remove` or `github-token` was refused by the reading above before v1.10,
    // so no line refused before changes its message.
    if command != Command::GithubToken {
        if seen_project {
            return Parsed::Failure(format!(
                "agentspace: -Project does not apply to {}.",
                command.name()
            ));
        }
        if remove
            && !matches!(
                command,
                Command::Disk | Command::TailscaleClient | Command::AwsRoles
            )
        {
            return Parsed::Failure(format!(
                "agentspace: -Remove does not apply to {}.",
                command.name()
            ));
        }
    }
    // The checks of `region` and `network`, from v1.11 (D183 R4), right after them: every line
    // that holds `-Set`, `-Region`, `region` or `network` was refused by the reading above before
    // v1.11, so no line refused before changes its message.
    if seen_set && command != Command::Region {
        return Parsed::Failure(format!(
            "agentspace: -Set does not apply to {}.",
            command.name()
        ));
    }
    if seen_region && !matches!(command, Command::Network | Command::Shared) {
        return Parsed::Failure(format!(
            "agentspace: -Region does not apply to {}.",
            command.name()
        ));
    }
    // `-Add` and `-Grow` (D206 E2), then `-DiscardWork` (D209 X13), from v1.15, and `-Rename` and `-Name`
    // (D219 N5), from v1.16, in the same words and beside them.
    for (given, p) in [
        (seen_add, Param::Add),
        (seen_grow, Param::Grow),
        (discard_work, Param::DiscardWork),
        (seen_rename, Param::Rename),
        (seen_name, Param::Name),
        (end, Param::End),
        (dry_run && command != Command::BootDisk, Param::DryRun),
    ] {
        if given && command != Command::Disk {
            return Parsed::Failure(format!(
                "agentspace: {} does not apply to {}.",
                p.name(),
                command.name()
            ));
        }
    }
    for (given, p) in [(put_away, Param::PutAway), (bring_back, Param::BringBack)] {
        if given && command != Command::BootDisk {
            return Parsed::Failure(format!(
                "agentspace: {} does not apply to {}.",
                p.name(),
                command.name()
            ));
        }
    }
    // `desktop`'s `-Join`, from v1.15 (D208 S4), right after them for the same reason.
    if join && command != Command::Desktop {
        return Parsed::Failure(format!(
            "agentspace: -Join does not apply to {}.",
            command.name()
        ));
    }
    // `aws-roles`' `-Check`, from v1.16 (D215 U1), right after it for the same reason.
    if check && command != Command::AwsRoles {
        return Parsed::Failure(format!(
            "agentspace: -Check does not apply to {}.",
            command.name()
        ));
    }
    if matches!(
        command,
        Command::Region
            | Command::Network
            | Command::Shared
            | Command::TailscaleClient
            | Command::AwsRoles
    ) {
        // `-Project` was refused just above, and `-Remove` for all but `tailscale-client` and
        // `aws-roles`, with the same words.
        let given = [
            (host.is_some(), Param::Host),
            (platform.is_some(), Param::Platform),
            (all, Param::All),
            (seen_gib, Param::Gib),
            (alias.is_some(), Param::Alias),
            (instance_type.is_some(), Param::InstanceType),
            (
                confirm.is_some() && command != Command::AwsRoles,
                Param::Confirm,
            ),
            (unleased, Param::Unleased),
        ];
        if let Some((_, p)) = given.iter().find(|(is_given, _)| *is_given) {
            return Parsed::Failure(format!(
                "agentspace: {} does not apply to {}.",
                p.name(),
                command.name()
            ));
        }
        if command == Command::Network && network_region.is_none() {
            return Parsed::Failure(NETWORK_NEEDS_REGION.to_string());
        }
        if command == Command::Shared && network_region.is_none() {
            return Parsed::Failure(SHARED_NEEDS_REGION.to_string());
        }
        if check && remove {
            return Parsed::Failure(CHECK_AND_REMOVE.to_string());
        }
        // The go-ahead given in words (D215 U2): compared byte for byte, as `retire`'s is.
        if let Some(given) = confirm.as_deref() {
            if check {
                return Parsed::Failure(CHECK_AND_CONFIRM.to_string());
            }
            let name = agentspace_operator_api::STACKS_PROFILE;
            if given != name {
                return Parsed::Failure(format!(
                    "agentspace: -Confirm '{}' is not '{name}'; nothing was changed.",
                    shown(given)
                ));
            }
        }
        return Parsed::Run(Request {
            command,
            gib: DEFAULT_GIB,
            alias: None,
            host: None,
            all: false,
            instance_type: None,
            quiet,
            platform: LINUX_ARM64.to_string(),
            confirm,
            unleased: false,
            project: None,
            remove,
            set,
            network_region,
            disk: None,
            boot_disk: None,
            join: false,
            check,
        });
    }
    if command == Command::Disk {
        // `-Project`, `-Set` and `-Region` were refused just above.
        let given = [
            (all, Param::All),
            (alias.is_some(), Param::Alias),
            (instance_type.is_some(), Param::InstanceType),
            (unleased, Param::Unleased),
        ];
        if let Some((_, p)) = given.iter().find(|(is_given, _)| *is_given) {
            return Parsed::Failure(format!("agentspace: {} does not apply to disk.", p.name()));
        }
        let Some(argument) = host else {
            return Parsed::Failure(needs_host(command).unwrap_or_default());
        };
        // An unsupported value was refused as it was read.
        let Some(platform) = platform else {
            return Parsed::Failure(DISK_PLATFORM.to_string());
        };
        if dry_run && !end {
            return Parsed::Failure(
                "agentspace: -DryRun applies to disk's -End alone.".to_string(),
            );
        }
        if end && (seen_add || seen_grow || seen_rename || remove) {
            return Parsed::Failure(
                "agentspace: disk takes one of -End, -Add, -Grow, -Rename and -Remove.".to_string(),
            );
        }
        let key = host_key(&argument, &platform);
        let size = gib.zip(gib_text.as_deref());
        let action = match disk_action(
            [add, grow, rename, remove_disk],
            new_name.as_deref(),
            size,
            confirm.as_deref(),
            discard_work,
            &key,
        ) {
            Ok(DiskAction::List) if end => DiskAction::End { dry_run },
            Ok(action) => action,
            Err(message) => return Parsed::Failure(message),
        };
        return Parsed::Run(Request {
            command,
            gib: gib.unwrap_or(DEFAULT_GIB),
            alias: None,
            host: Some(argument),
            all: false,
            instance_type: None,
            quiet,
            platform,
            confirm,
            unleased: false,
            project: None,
            remove: false,
            set: None,
            network_region: None,
            disk: Some(action),
            boot_disk: None,
            join: false,
            check: false,
        });
    }
    if command == Command::GithubToken {
        let given = [
            (host.is_some(), Param::Host),
            (platform.is_some(), Param::Platform),
            (all, Param::All),
            (seen_gib, Param::Gib),
            (alias.is_some(), Param::Alias),
            (instance_type.is_some(), Param::InstanceType),
            (confirm.is_some(), Param::Confirm),
            (unleased, Param::Unleased),
        ];
        if let Some((_, p)) = given.iter().find(|(is_given, _)| *is_given) {
            return Parsed::Failure(format!(
                "agentspace: {} does not apply to github-token.",
                p.name()
            ));
        }
        if project.is_none() {
            return Parsed::Failure(GITHUB_TOKEN_NEEDS_PROJECT.to_string());
        }
        return Parsed::Run(Request {
            command,
            gib: DEFAULT_GIB,
            alias: None,
            host: None,
            all: false,
            instance_type: None,
            quiet,
            platform: LINUX_ARM64.to_string(),
            confirm: None,
            unleased: false,
            project,
            remove,
            set: None,
            network_region: None,
            disk: None,
            boot_disk: None,
            join: false,
            check: false,
        });
    }

    // The two -Alias checks, in their order, before anything runs.
    if alias.is_some() && command != Command::Up {
        return Parsed::Failure(ALIAS_APPLIES.to_string());
    }
    if alias.as_deref().is_some_and(|a| !valid_alias(a)) {
        return Parsed::Failure(ALIAS_INVALID.to_string());
    }

    // The five host checks, in their order (D49, D55; v0.09 deleted the sixth, D67, D71), with
    // v0.12's checks 1a, 3a and 4a each right after the check it mirrors (D91; pin P39 and P55 of
    // v0.12-T01), so no line refused before v0.12 changes its message.
    if host.is_some() && matches!(command, Command::Ca | Command::Guard) {
        return Parsed::Failure(format!(
            "agentspace: -Host does not apply to {}.",
            command.name()
        ));
    }
    // Check 1a.
    if platform.is_some() && matches!(command, Command::Ca | Command::Guard) {
        return Parsed::Failure(format!(
            "agentspace: -Platform does not apply to {}.",
            command.name()
        ));
    }
    if all && !matches!(command, Command::Status | Command::Down | Command::Sync) {
        return Parsed::Failure(ALL_APPLIES.to_string());
    }
    if host.is_some() && all {
        return Parsed::Failure(HOST_AND_ALL.to_string());
    }
    // Check 3a.
    if platform.is_some() && all {
        return Parsed::Failure(PLATFORM_AND_ALL.to_string());
    }
    // The checks of `-Unleased`, from v1.05 (D158 U4): `down`'s alone, never with `-All`, and with
    // `-Host`. They come after the checks of every flag before it, so no line refused before v1.05
    // changes its message.
    if unleased && command != Command::Down {
        return Parsed::Failure(UNLEASED_APPLIES.to_string());
    }
    if unleased && all {
        return Parsed::Failure(UNLEASED_AND_ALL.to_string());
    }
    if unleased && host.is_none() {
        return Parsed::Failure(UNLEASED_NEEDS_HOST.to_string());
    }
    if command == Command::Provision && host.is_none() {
        return Parsed::Failure(PROVISION_NEEDS_HOST.to_string());
    }
    // Check 4's `retire` form, from v0.12-T06 (D104; pins P1 and P21).
    if command == Command::Retire && host.is_none() {
        return Parsed::Failure(RETIRE_NEEDS_HOST.to_string());
    }
    // Check 4a.
    if platform.is_some() && host.is_none() {
        return Parsed::Failure(PLATFORM_NEEDS_HOST.to_string());
    }
    if instance_type.is_some() && command != Command::Deploy {
        return Parsed::Failure(INSTANCE_TYPE_APPLIES.to_string());
    }
    // The type check, right after the check above, so a flag given to the wrong command is reported
    // as that whatever its value, and before any AWS call (operator.md, Command line; D138, O2;
    // #0314). It holds the value to the command's own platform, `-Platform` or its default
    // `linux/arm64`, wherever `-Platform` stood on the line: to its families on Linux, and from v1.15
    // to the driver's own types on `windows/amd64` (D206 G4b, G7).
    if let Some(value) = instance_type.as_deref() {
        let on = platform.as_deref().unwrap_or(LINUX_ARM64);
        if !takes_instance_type(on, value) {
            return Parsed::Failure(instance_type_refused(on, value));
        }
    }
    // Checks 6 and 7, from v0.12-T06 (D104; pins P1 and P21), after check 5, renumbering none.
    if confirm.is_some() && command != Command::Retire {
        return Parsed::Failure(CONFIRM_APPLIES.to_string());
    }
    if command == Command::Retire && confirm.is_none() {
        return Parsed::Failure(RETIRE_NEEDS_CONFIRM.to_string());
    }

    // `desktop`'s platform, from v1.15 (D206 V4): a desktop is a Windows host's alone.
    if command == Command::Desktop && platform.as_deref().is_some_and(|p| p != WINDOWS_AMD64) {
        return Parsed::Failure(DESKTOP_PLATFORM.to_string());
    }

    // Then `grow`'s `-GiB` check (D61, #0164; operator.md, Command line): a value of 0 or less is a
    // usage error, found after the host checks and before anything runs. Every other command
    // checks the form alone.
    if command == Command::Grow
        && let Some((n, text)) = gib.as_ref().zip(gib_text.as_deref())
        && *n < 1
    {
        return Parsed::Failure(format!(
            "agentspace: -GiB MUST be 1 or more for grow, not '{}'.",
            shown(text)
        ));
    }

    let platform = platform.unwrap_or_else(|| {
        let default = if command == Command::Desktop {
            WINDOWS_AMD64
        } else {
            LINUX_ARM64
        };
        default.to_string()
    });

    // Then `retire`'s own check, by the command line alone, before the home and the system folder
    // (operator.md, retire, its command line; pins P2, P3 and P21 of v0.12-T06; D128): the
    // confirmation, compared byte for byte with the host's name, with no trim and no case fold.
    if command == Command::Retire
        && let (Some(argument), Some(given)) = (host.as_deref(), confirm.as_deref())
    {
        let name = host_key(argument, &platform).host_name();
        if given != name {
            return Parsed::Failure(format!(
                "agentspace: -Confirm '{}' is not the host's name, '{name}'; nothing was retired.",
                shown(given)
            ));
        }
    }

    // The missing host check (D128): no command acts on a host it was not given. Every
    // command but `ca` and `guard` needs `-Host`, or `-All` where `-All` applies; `provision` and
    // `retire` were refused above, by check 4.
    if host.is_none()
        && !all
        && let Some(message) = needs_host(command)
    {
        return Parsed::Failure(message);
    }

    let boot_disk = if command == Command::BootDisk {
        if seen_gib {
            return Parsed::Failure("agentspace: -GiB does not apply to boot-disk.".to_string());
        }
        Some(match (put_away, bring_back) {
            (true, false) => BootDiskAction::PutAway { dry_run },
            (false, true) => BootDiskAction::BringBack { dry_run },
            _ => {
                return Parsed::Failure(
                    "agentspace: boot-disk needs exactly one of -PutAway and -BringBack."
                        .to_string(),
                );
            }
        })
    } else {
        None
    };

    Parsed::Run(Request {
        command,
        gib: gib.unwrap_or(DEFAULT_GIB),
        alias,
        host,
        all,
        instance_type,
        quiet,
        platform,
        confirm,
        unleased,
        project: None,
        remove: false,
        set: None,
        network_region: None,
        disk: None,
        boot_disk,
        join,
        check: false,
    })
}

/// The disk that `param`'s value names on `platform` (D206 E2, D219 N1): a letter, held in upper case,
/// or, on a Linux platform, a name. A letter passes there with `-Add` too, since a disk that is there may
/// have one. A reserved or uninformative name can identify an old disk but cannot name a new one.
fn disk_of(param: Param, value: &str, platform: &str) -> Result<String, String> {
    if let Some(letter) = disk_letter(value) {
        return Ok(letter.to_string());
    }
    if platform == WINDOWS_AMD64 {
        return Err(format!(
            "agentspace: {} MUST be a disk's letter, D, E, F or G, not '{}'.",
            param.name(),
            shown(value)
        ));
    }
    let name = match disk_name(value) {
        Err(DiskNameError::SaysNothing | DiskNameError::Reserved) if param != Param::Add => {
            Ok(value.to_string())
        }
        name => name,
    };
    name.map_err(|why| not_a_name(param, value, why))
}

/// `-Name`'s value: a new disk's name, by every rule of one, so a letter is refused too (D219 N5).
fn new_disk_name(value: &str) -> Result<String, String> {
    disk_name(value).map_err(|why| not_a_name(Param::Name, value, why))
}

fn not_a_name(param: Param, value: &str, why: DiskNameError) -> String {
    format!(
        "agentspace: {} MUST be a disk's name, not '{}': it {why}. {DISK_NAME_ADVICE}",
        param.name(),
        shown(value)
    )
}

/// `disk`'s own checks from its fourth on (D206 E2; operator.md, Command line), in their order, with the
/// values of `-Add`, `-Grow`, `-Rename` and `-Remove`, `to` the `-Name` as given, `size` the `-GiB` as read and
/// as given, and `key` the host: what the line asks for, or its whole usage error.
fn disk_action(
    [add, grow, rename, remove]: [Option<String>; 4],
    to: Option<&str>,
    size: Option<(i32, &str)>,
    confirm: Option<&str>,
    discard_work: bool,
    key: &HostKey,
) -> Result<DiskAction, String> {
    let max = disk_max_gib(&key.platform);
    let mut asked = [
        (Param::Add, add),
        (Param::Grow, grow),
        (Param::Rename, rename),
        (Param::Remove, remove),
    ]
    .into_iter()
    .filter_map(|(param, value)| value.map(|value| (param, value)));
    let asked = match (asked.next(), asked.next()) {
        (_, Some(_)) => return Err(DISK_ONE_OF.to_string()),
        (one, None) => one,
    };
    let renames = matches!(asked, Some((Param::Rename, _)));
    if to.is_some() && !renames {
        return Err(NAME_APPLIES.to_string());
    }
    if renames && key.platform == WINDOWS_AMD64 {
        return Err(RENAME_NOT_WINDOWS.to_string());
    }
    if renames && to.is_none() {
        return Err(RENAME_NEEDS_NAME.to_string());
    }
    let asked = match asked {
        Some((param, value)) => Some((param, disk_of(param, &value, &key.platform)?)),
        None => None,
    };
    let to = to.map(new_disk_name).transpose()?;
    if let (Some((_, name)), Some(to)) = (&asked, &to)
        && name == to
    {
        return Err(format!(
            "agentspace: Disk {name} already has that name, so nothing was changed."
        ));
    }
    if size.is_some() && !matches!(asked, Some((Param::Add | Param::Grow, _))) {
        return Err(DISK_GIB_APPLIES.to_string());
    }
    let sized = |name: &str| {
        size.ok_or_else(|| format!("agentspace: disk {name} needs -GiB <n>."))
            .map(|(gib, text)| (gib, shown(text)))
    };
    let action = match asked {
        Some((Param::Add, name)) => {
            let (gib, text) = sized("-Add")?;
            if !(DISK_MIN_GIB..=max).contains(&gib) {
                return Err(format!(
                    "agentspace: -GiB MUST be from {DISK_MIN_GIB} to {max} for disk -Add, not '{text}'; both limits are agentspace's own."
                ));
            }
            DiskAction::Add { name, gib }
        }
        Some((Param::Grow, name)) => {
            let (gib, text) = sized("-Grow")?;
            if !(1..=max).contains(&gib) {
                return Err(format!(
                    "agentspace: -GiB MUST be from 1 to {max} for disk -Grow, not '{text}'."
                ));
            }
            DiskAction::Grow { name, gib }
        }
        Some((Param::Rename, name)) => DiskAction::Rename {
            name,
            to: to.unwrap_or_default(),
        },
        Some((_, name)) => DiskAction::Remove { name, discard_work },
        None => DiskAction::List,
    };
    let removes = matches!(action, DiskAction::Remove { .. });
    if confirm.is_some() && !removes {
        return Err(DISK_CONFIRM_APPLIES.to_string());
    }
    if discard_work && !removes {
        return Err(DISCARD_APPLIES.to_string());
    }
    if discard_work && key.platform == WINDOWS_AMD64 {
        return Err(DISCARD_NOT_WINDOWS.to_string());
    }
    if let DiskAction::Remove { name, .. } = &action {
        // Compared byte for byte, with no trim and no case fold, as `retire` compares its own.
        let name = format!("{}:{name}", key.host_name());
        match confirm {
            None => return Err(DISK_NEEDS_CONFIRM.to_string()),
            Some(given) if given != name => {
                return Err(format!(
                    "agentspace: -Confirm '{}' is not the disk's name, '{name}'; nothing was removed.",
                    shown(given)
                ));
            }
            Some(_) => {}
        }
    }
    Ok(action)
}

/// The refusal of a command given neither `-Host` nor `-All` (D128; operator.md, Command line), or
/// `None` for `ca` and `guard`, which take no host. `<project>` is written as it stands.
pub fn needs_host(command: Command) -> Option<String> {
    let all_too = matches!(command, Command::Sync | Command::Down | Command::Status);
    match command {
        // `github-token` takes no host; its `-Project` is checked by `parse` (D181 G4). From v1.11
        // `region` and `network` take none either; `network`'s `-Region` is checked by `parse`.
        // Nor does `tailscale-client` (D208 S11), nor `shared`, from v1.19 (D244 B1).
        Command::Ca
        | Command::Guard
        | Command::GithubToken
        | Command::Region
        | Command::Network
        | Command::Shared
        | Command::TailscaleClient
        | Command::AwsRoles => None,
        _ if all_too => Some(format!(
            "agentspace: {} needs -Host <project> or -All.",
            command.name()
        )),
        _ => Some(format!(
            "agentspace: {} needs -Host <project>.",
            command.name()
        )),
    }
}

/// `-Platform`'s value, read through the lease CLI's own parser (pin P38 of v0.12-T01) and
/// normalized by it, then held to the three supported platforms (pin P21). `Err` is the whole
/// usage error: a value the parser accepts and that is not supported names the normalized value
/// (pins P2 and P9); a value it refuses as no `os/arch` pair names the argument as given, each
/// control character written `?`, as every other row does (pin P54).
fn parse_platform(value: &str) -> Result<String, String> {
    match agentspace_values::platform(value) {
        Ok(normalized) if PLATFORMS.contains(&normalized.as_str()) => Ok(normalized),
        Ok(normalized) => Err(format!(
            "agentspace: Platform '{}' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.",
            shown(&normalized)
        )),
        Err(_) => Err(format!(
            "agentspace: Platform '{}' is not an os/arch pair. Give one as in 'linux/arm64'.",
            shown(value)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(line: &[&str]) -> Parsed {
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        parse(&args)
    }

    fn fails(line: &[&str]) -> String {
        match p(line) {
            Parsed::Failure(m) => m,
            other => panic!("expected a failure for {line:?}, got {other:?}"),
        }
    }

    /// D128: no command acts on a host it was not given. The check is the last of the command
    /// line's, so every line refused before it keeps its message.
    #[test]
    fn every_command_but_ca_and_guard_needs_host_or_all() {
        for (command, message) in [
            ("deploy", "agentspace: deploy needs -Host <project>."),
            ("up", "agentspace: up needs -Host <project>."),
            ("sync", "agentspace: sync needs -Host <project> or -All."),
            ("bootstrap", "agentspace: bootstrap needs -Host <project>."),
            ("down", "agentspace: down needs -Host <project> or -All."),
            (
                "status",
                "agentspace: status needs -Host <project> or -All.",
            ),
            ("grow", "agentspace: grow needs -Host <project>."),
        ] {
            assert_eq!(fails(&[command]), message, "{command}");
            assert_eq!(fails(&[command, "-Quiet"]), message, "{command}");
            assert!(matches!(
                p(&[command, "-Host", "swimcoach"]),
                Parsed::Run(_)
            ));
        }
        for command in ["sync", "down", "status"] {
            assert!(matches!(p(&[command, "-All"]), Parsed::Run(r) if r.host.is_none() && r.all));
        }
        assert_eq!(
            fails(&["provision"]),
            "agentspace: provision needs -Host <project>."
        );
        assert_eq!(
            fails(&["retire"]),
            "agentspace: retire needs -Host <project>."
        );
        assert!(matches!(p(&["ca"]), Parsed::Run(r) if r.host.is_none()));
        assert!(matches!(p(&["guard"]), Parsed::Run(r) if r.host.is_none()));
        // The checks before it keep their messages.
        assert_eq!(
            fails(&["status", "-InstanceType", "m9g.xlarge"]),
            "agentspace: -InstanceType applies to deploy alone."
        );
        assert_eq!(
            fails(&["grow", "-GiB", "0"]),
            "agentspace: -GiB MUST be 1 or more for grow, not '0'."
        );
        assert_eq!(
            fails(&["up", "-Platform", "linux/amd64"]),
            PLATFORM_NEEDS_HOST
        );
        assert_eq!(fails(&["status", "-Alias", "x"]), ALIAS_APPLIES);
        assert!(matches!(p(&["status", "--help"]), Parsed::Help(_)));
        assert_eq!(needs_host(Command::Ca), None);
        assert_eq!(needs_host(Command::Guard), None);
    }

    #[test]
    fn commands_match_whole_without_regard_to_case() {
        assert!(matches!(p(&["STATUS", "-All"]), Parsed::Run(r) if r.command == Command::Status));
        assert_eq!(
            fails(&["st"]),
            "agentspace: Unknown command 'st'. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles."
        );
    }

    #[test]
    fn usage_errors_have_their_texts() {
        assert_eq!(
            fails(&[]),
            "agentspace: No command given. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles."
        );
        assert_eq!(
            fails(&["up", "down"]),
            "agentspace: Unexpected argument 'down'."
        );
        assert_eq!(
            fails(&["up", "-Zed"]),
            "agentspace: Unknown parameter '-Zed'."
        );
        assert_eq!(
            fails(&["up", "-quiet", "-QUIET"]),
            "agentspace: -Quiet is given more than once."
        );
        assert_eq!(
            fails(&["grow", "-gib", "1", "-GIB", "2"]),
            "agentspace: -GiB is given more than once."
        );
        assert_eq!(fails(&["grow", "-gib"]), "agentspace: -GiB needs a value.");
        assert_eq!(
            fails(&["up", "-alias"]),
            "agentspace: -Alias needs a value."
        );
    }

    #[test]
    fn a_value_is_taken_whatever_it_looks_like() {
        assert_eq!(
            fails(&["up", "-Alias", "-Fx"]),
            ALIAS_INVALID,
            "the value -Fx is the alias, and its leading dash is refused"
        );
        assert!(matches!(p(&["status", "-All", "-GiB", "-1"]), Parsed::Run(r) if r.gib == -1));
    }

    #[test]
    fn gib_form_and_range() {
        for (text, n) in [
            ("0", 0),
            ("+5", 5),
            ("-5", -5),
            ("007", 7),
            ("2147483647", i32::MAX),
            ("-2147483648", i32::MIN),
            ("-0000000000000000000000002147483648", i32::MIN),
        ] {
            assert!(
                matches!(p(&["status", "-All", "-GiB", text]), Parsed::Run(r) if r.gib == n),
                "{text}"
            );
        }
        for text in [
            "",
            "+",
            "-",
            "abc",
            "0x10",
            "1e1",
            "2.5",
            " 1",
            "1 ",
            "2147483648",
            "-2147483649",
            "99999999999999999999999999",
            "１",
            "+-1",
        ] {
            assert_eq!(
                fails(&["status", "-GiB", text]),
                format!("agentspace: -GiB MUST be a whole number, not '{text}'."),
                "{text}"
            );
        }
    }

    #[test]
    fn control_characters_are_shown_as_question_marks() {
        assert_eq!(
            fails(&["up", "a\nb\u{7f}"]),
            "agentspace: Unexpected argument 'a?b?'."
        );
    }

    #[test]
    fn the_first_usage_error_from_the_left_wins() {
        assert_eq!(
            fails(&["status", "-GiB", "abc", "-Alias", "bad!"]),
            "agentspace: -GiB MUST be a whole number, not 'abc'."
        );
        assert_eq!(
            fails(&["foo", "-GiB", "abc"]),
            "agentspace: Unknown command 'foo'. The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles."
        );
        assert_eq!(
            fails(&["-GiB", "abc"]),
            "agentspace: -GiB MUST be a whole number, not 'abc'."
        );
        // The -Alias checks run after the arguments are read.
        assert_eq!(
            fails(&["status", "-Alias", "x", "-Zed"]),
            "agentspace: Unknown parameter '-Zed'."
        );
        assert!(fails(&["-Alias", "x"]).starts_with("agentspace: No command"));
    }

    #[test]
    fn the_alias_checks_run_in_order() {
        assert_eq!(fails(&["status", "-Alias", "x"]), ALIAS_APPLIES);
        assert_eq!(fails(&["status", "-Alias", "bad!"]), ALIAS_APPLIES);
        for bad in [
            "a;b", "a b", "a&b", "", "a|b", "a\"b", "-Fx", "a/b", "a%b", "\u{212a}", "\u{130}",
            "a\n",
        ] {
            assert_eq!(fails(&["up", "-Alias", bad]), ALIAS_INVALID, "{bad:?}");
        }
        assert!(
            matches!(p(&["up", "-Host", "p", "-Alias", "dev.box_1-x"]), Parsed::Run(r) if r.alias.as_deref() == Some("dev.box_1-x"))
        );
        // With no -Alias, up pushes over the host's own alias (D128): nothing is defaulted here.
        assert!(matches!(p(&["up", "-Host", "p"]), Parsed::Run(r) if r.alias.is_none()));
        // An alias that is not valid is refused before the -Host check.
        assert_eq!(fails(&["up", "-Alias", "a;b"]), ALIAS_INVALID);
    }

    #[test]
    fn help_is_checked_first_and_wherever_it_stands() {
        assert_eq!(
            p(&["sync", "-Alias", "x", "--help"]),
            Parsed::Help(HelpLevel::Command(Command::Sync))
        );
        assert_eq!(p(&["-H"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(
            p(&["nonsense", "-GiB", "abc", "-h"]),
            Parsed::Help(HelpLevel::Top)
        );
        assert_eq!(
            p(&["UP", "extra", "-Zed", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Up))
        );
    }

    #[test]
    fn help_names_the_command_by_gap_fb_11() {
        assert_eq!(p(&["-Alias", "up", "-h"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(
            p(&["-Alias", "-h", "up"]),
            Parsed::Help(HelpLevel::Command(Command::Up))
        );
        assert_eq!(p(&["-GiB", "grow", "-h"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(
            p(&["-Quiet", "grow", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Grow))
        );
    }

    #[test]
    fn an_unknown_parameter_is_skipped_when_finding_the_command_for_help() {
        assert_eq!(
            p(&["-Foo", "up", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Up))
        );
        assert_eq!(
            p(&["-h", "-Foo", "grow"]),
            Parsed::Help(HelpLevel::Command(Command::Grow))
        );
        // As a value, `-Foo` is not skipped as a parameter: the next argument is the command.
        assert_eq!(
            p(&["-Alias", "-Foo", "up", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Up))
        );
        assert_eq!(p(&["-Foo", "-h"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(p(&["-Foo", "nonsense", "-h"]), Parsed::Help(HelpLevel::Top));
        // Without help, the unknown parameter is still a usage error.
        assert_eq!(
            fails(&["-Foo", "up"]),
            "agentspace: Unknown parameter '-Foo'."
        );
    }

    #[test]
    fn a_repeated_name_is_found_before_a_missing_value() {
        assert_eq!(
            fails(&["status", "-GiB", "1", "-GiB"]),
            "agentspace: -GiB is given more than once."
        );
        assert_eq!(
            fails(&["up", "-Alias", "a", "-alias"]),
            "agentspace: -Alias is given more than once."
        );
    }

    fn run(line: &[&str]) -> Request {
        match p(line) {
            Parsed::Run(r) => r,
            other => panic!("expected a run for {line:?}, got {other:?}"),
        }
    }

    #[test]
    fn host_all_and_instance_type_are_read_and_the_host_is_normalized() {
        let r = run(&["status", "-host", "  Agentspace "]);
        assert_eq!(r.host.as_deref(), Some("agentspace"));
        assert!(!r.all);
        assert!(run(&["sync", "-ALL"]).all);
        let r = run(&[
            "deploy",
            "-Host",
            "agentspace",
            "-InstanceType",
            "m9g.2xlarge",
        ]);
        assert_eq!(r.instance_type.as_deref(), Some("m9g.2xlarge"));
        assert_eq!(
            run(&["bootstrap", "-Host", "p"]).command,
            Command::Bootstrap
        );
        assert_eq!(
            run(&["provision", "-Host", "x"]).command,
            Command::Provision
        );
        // `-Host swimcoach` and `-Host` with an `-Alias` are read as given.
        let r = run(&["up", "-Host", "swimcoach", "-Alias", "mine"]);
        assert_eq!(r.host.as_deref(), Some("swimcoach"));
        assert_eq!(r.alias.as_deref(), Some("mine"));
    }

    #[test]
    fn a_value_after_host_or_instance_type_is_taken_whatever_it_looks_like() {
        assert_eq!(
            fails(&["status", "-Host", "-All"]),
            "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '-All'."
        );
        assert_eq!(
            fails(&["deploy", "-InstanceType", "-Host"]),
            "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '-Host'."
        );
    }

    #[test]
    fn the_new_usage_errors_have_their_texts() {
        assert_eq!(fails(&["up", "-Host"]), "agentspace: -Host needs a value.");
        assert_eq!(
            fails(&["up", "-InstanceType"]),
            "agentspace: -InstanceType needs a value."
        );
        assert_eq!(
            fails(&["up", "-host", "a", "-HOST", "b"]),
            "agentspace: -Host is given more than once."
        );
        assert_eq!(
            fails(&["status", "-All", "-all"]),
            "agentspace: -All is given more than once."
        );
        for bad in ["", "-a", "a-", "a b!", "a_b", &"a".repeat(33)] {
            assert_eq!(
                fails(&["status", "-Host", bad]),
                format!(
                    "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '{bad}'."
                ),
                "{bad:?}"
            );
        }
        assert_eq!(
            run(&["status", "-Host", &"a".repeat(32)])
                .host
                .unwrap()
                .len(),
            32
        );
        for bad in [
            "m9g",
            "M9g.xlarge",
            "m9g.",
            ".xlarge",
            "m9g.x.y",
            "-m9g.x",
            "m9g.-x",
            "m9g.x ",
            "",
        ] {
            assert_eq!(
                fails(&["deploy", "-Host", "p", "-InstanceType", bad]),
                format!(
                    "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '{bad}'."
                ),
                "{bad:?}"
            );
        }
        for good in [
            "m9g.2xlarge",
            "m9g.metal-24xl",
            "m9g.large",
            "c9g.large",
            "r9g.xlarge",
        ] {
            assert!(
                run(&["deploy", "-Host", "p", "-InstanceType", good])
                    .instance_type
                    .is_some(),
                "{good}"
            );
        }
        for (platform, good) in [
            ("linux/amd64", ["m8a.large", "c8a.large", "r8a.4xlarge"]),
            // The smallest Windows host is an m8a.2xlarge (D249 W1).
            (
                "windows/amd64",
                ["m8a.2xlarge", "m8a.8xlarge", "g6.4xlarge"],
            ),
        ] {
            for good in good {
                assert!(
                    run(&[
                        "deploy",
                        "-Host",
                        "p",
                        "-Platform",
                        platform,
                        "-InstanceType",
                        good
                    ])
                    .instance_type
                    .is_some(),
                    "{platform} {good}"
                );
            }
        }
    }

    /// D138, O2 (#0314): a value of the form whose family is not one of the latest-generation C, M
    /// and R families of the command's platform is refused with the family message, T class among
    /// them, and on `windows/amd64` one that is not a type of agentspace's there with that platform's
    /// own (D206 G4b). `-Platform` decides, defaulting to `linux/arm64`.
    #[test]
    fn an_instance_type_of_another_family_is_refused_with_the_rule() {
        let arm = |bad: &str| {
            format!(
                "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for linux/arm64 (c9g, m9g, r9g, c9gd, m9gd or r9gd; never T class), not '{bad}'."
            )
        };
        let amd = |platform: &str, bad: &str| {
            if platform == "windows/amd64" {
                return windows_types_message(bad);
            }
            format!(
                "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for {platform} (c8a, m8a, r8a, c8id, m8id or r8id; never T class), not '{bad}'."
            )
        };
        for bad in [
            "t3.micro",
            "t4g.small",
            "t3a.nano",
            "m8g.large",
            "m7i.metal-24xl",
            "c8g.large",
            "m9a.large",
            "a.b",
            "x2idn.16xlarge",
        ] {
            assert_eq!(
                fails(&["deploy", "-Host", "p", "-InstanceType", bad]),
                arm(bad),
                "{bad:?}"
            );
            for platform in ["linux/amd64", "windows/amd64"] {
                assert_eq!(
                    fails(&[
                        "deploy",
                        "-Host",
                        "p",
                        "-Platform",
                        platform,
                        "-InstanceType",
                        bad
                    ]),
                    amd(platform, bad),
                    "{platform} {bad:?}"
                );
            }
        }
        // The form check comes first: a value of no instance type's form gets the form's message.
        assert_eq!(
            fails(&["deploy", "-Host", "p", "-InstanceType", "T3.micro"]),
            "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not 'T3.micro'."
        );
        // The platform decides: the other architecture's families are refused, wherever
        // `-Platform` stands on the line (D138, O2).
        assert_eq!(
            fails(&["deploy", "-Host", "p", "-InstanceType", "m8a.large"]),
            arm("m8a.large")
        );
        // From v1.15 a GPU type too: with no `-Platform` it is refused as for linux/arm64 (D206 G7).
        for gpu in ["g6.4xlarge", "g6e.8xlarge", "g6.16xlarge"] {
            assert_eq!(
                fails(&["deploy", "-Host", "p", "-InstanceType", gpu]),
                arm(gpu),
                "{gpu}"
            );
        }
        assert_eq!(
            fails(&[
                "deploy",
                "-Host",
                "p",
                "-Platform",
                "linux/arm64",
                "-InstanceType",
                "m8a.large"
            ]),
            arm("m8a.large")
        );
        assert_eq!(
            fails(&[
                "deploy",
                "-Host",
                "p",
                "-InstanceType",
                "m9g.large",
                "-Platform",
                "linux/amd64"
            ]),
            amd("linux/amd64", "m9g.large")
        );
        assert_eq!(
            fails(&[
                "deploy",
                "-Platform",
                "windows/amd64",
                "-Host",
                "p",
                "-InstanceType",
                "r9g.large"
            ]),
            amd("windows/amd64", "r9g.large")
        );
        for (platform, good) in [
            ("linux/arm64", "c9gd.large"),
            ("linux/arm64", "m9gd.xlarge"),
            ("linux/arm64", "r9gd.4xlarge"),
            ("linux/amd64", "c8id.large"),
            ("linux/amd64", "m8id.xlarge"),
            ("linux/amd64", "r8id.4xlarge"),
            ("windows/amd64", "m8id.2xlarge"),
            ("windows/amd64", "c8id.8xlarge"),
            ("windows/amd64", "r8id.4xlarge"),
            ("linux/amd64", "m8a.large"),
            ("linux/amd64", "c8a.xlarge"),
            ("windows/amd64", "m8a.8xlarge"),
            ("linux/arm64", "m9g.large"),
        ] {
            assert!(
                run(&[
                    "deploy",
                    "-InstanceType",
                    good,
                    "-Host",
                    "p",
                    "-Platform",
                    platform
                ])
                .instance_type
                .is_some(),
                "{platform} {good}"
            );
        }
        // A flag given to the wrong command is reported as that, whatever its value, so the
        // family check comes after the check that it applies to deploy alone (D138, O2).
        assert_eq!(
            fails(&["up", "-InstanceType", "t3.micro"]),
            INSTANCE_TYPE_APPLIES
        );
        assert_eq!(
            fails(&["status", "-Host", "p", "-InstanceType", "m7i.metal-24xl"]),
            INSTANCE_TYPE_APPLIES
        );
        // The lists the messages give are the size map's own, per platform.
        let families = |platform| one_of(&agentspace_driver_ec2::latest_families_on(platform));
        assert_eq!(families("linux/arm64"), "c9g, m9g, r9g, c9gd, m9gd or r9gd");
        assert_eq!(families("linux/amd64"), "c8a, m8a, r8a, c8id, m8id or r8id");
        assert_eq!(
            families("windows/amd64"),
            "c8a, m8a, r8a, c8id, m8id or r8id"
        );
        assert_eq!(
            agentspace_driver_ec2::latest_families_on("linux/arm64"),
            ["c9g", "m9g", "r9g", "c9gd", "m9gd", "r9gd"]
        );
        // One name, and none, list as themselves.
        assert_eq!(one_of(&["a"]), "a");
        assert_eq!(one_of::<&str>(&[]), "");
    }

    /// `windows/amd64`'s refusal of `-InstanceType <bad>`, written out here rather than taken from the
    /// code (D206 G4b).
    fn windows_types_message(bad: &str) -> String {
        format!(
            "agentspace: -InstanceType MUST be, for windows/amd64, one of agentspace's types there: m8a.2xlarge, m8a.4xlarge, c8a.8xlarge, c8a.16xlarge, m8a.8xlarge, m8a.16xlarge, r8a.2xlarge, r8a.4xlarge, r8a.8xlarge, r8a.16xlarge, g6.4xlarge, g6.8xlarge, g6.16xlarge, g6e.4xlarge, g6e.8xlarge, g6e.16xlarge, m8id.2xlarge, m8id.4xlarge, c8id.8xlarge, c8id.16xlarge, m8id.8xlarge, m8id.16xlarge, r8id.2xlarge, r8id.4xlarge, r8id.8xlarge or r8id.16xlarge, not '{bad}'."
        )
    }

    /// D206 G4b (#0573) and G7 (#0545): on `windows/amd64` `-InstanceType` takes the driver's own types
    /// there and nothing else, exactly, every class's among them (G4c, #0574; G4f, #0594), and the refusal
    /// lists them. A smaller type of any family, a larger one and one between two of them are refused alike. On
    /// a Linux platform no GPU type is taken.
    #[test]
    fn windows_amd64_takes_agentspaces_own_types_alone_and_the_gpu_types_there_alone() {
        let on = |platform: &str, value: &str| {
            parse(
                &[
                    "deploy",
                    "-Host",
                    "p",
                    "-Platform",
                    platform,
                    "-InstanceType",
                    value,
                ]
                .map(str::to_string),
            )
        };
        for value in [
            "m8a.2xlarge",
            "m8a.4xlarge",
            "c8a.8xlarge",
            "c8a.16xlarge",
            "m8a.8xlarge",
            "m8a.16xlarge",
            "r8a.2xlarge",
            "r8a.4xlarge",
            "r8a.8xlarge",
            "r8a.16xlarge",
        ] {
            assert!(
                matches!(on("windows/amd64", value), Parsed::Run(_)),
                "{value}"
            );
        }
        for family in ["g6", "g6e"] {
            for size in ["4xlarge", "8xlarge", "16xlarge"] {
                let value = format!("{family}.{size}");
                assert!(
                    matches!(on("windows/amd64", &value), Parsed::Run(_)),
                    "{value}"
                );
                for (platform, families) in [
                    ("linux/arm64", "c9g, m9g, r9g, c9gd, m9gd or r9gd"),
                    ("linux/amd64", "c8a, m8a, r8a, c8id, m8id or r8id"),
                ] {
                    assert_eq!(
                        on(platform, &value),
                        Parsed::Failure(format!(
                            "agentspace: -InstanceType MUST be of a latest-generation C, M or R family for {platform} ({families}; never T class), not '{value}'."
                        ))
                    );
                }
            }
        }
        for bad in [
            "m8a.large",
            "m8a.xlarge",
            "m8a.12xlarge",
            "m8a.metal",
            "c8a.large",
            "c8a.4xlarge",
            "c8a.12xlarge",
            "c8a.24xlarge",
            "m8a.24xlarge",
            "r8a.xlarge",
            "r8a.12xlarge",
            "r8a.24xlarge",
            "g6.xlarge",
            "g6.2xlarge",
            "g6e.xlarge",
            "g6e.2xlarge",
            "g6.large",
            "g6.12xlarge",
            "g6.24xlarge",
            "g6e.12xlarge",
            "g6e.24xlarge",
            "g6.metal",
            "g5.xlarge",
            "gr6.4xlarge",
            "g6f.xlarge",
            "c6.xlarge",
            "r6e.xlarge",
            "t3.micro",
            "m9g.large",
        ] {
            assert_eq!(
                on("windows/amd64", bad),
                Parsed::Failure(windows_types_message(bad)),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_host_checks_run_in_their_order_after_the_alias_checks() {
        assert_eq!(
            fails(&["ca", "-Host", "y"]),
            "agentspace: -Host does not apply to ca."
        );
        // `-Alias` comes first, then the host checks.
        assert_eq!(
            fails(&["ca", "-Alias", "x", "-Host", "y"]),
            "agentspace: -Alias applies to up alone."
        );
        // 1 before 2: `ca -Host y -All`.
        assert_eq!(
            fails(&["ca", "-Host", "y", "-All"]),
            "agentspace: -Host does not apply to ca."
        );
        // 2 before 3: `-All` with a command it does not apply to is found before `-Host` with it.
        for command in ["up", "deploy", "grow", "ca", "bootstrap", "provision"] {
            assert_eq!(
                fails(&[command, "-All"]),
                "agentspace: -All applies to status, down and sync alone.",
                "{command}"
            );
        }
        assert_eq!(
            fails(&["up", "-All", "-Host", "y"]),
            "agentspace: -All applies to status, down and sync alone."
        );
        assert_eq!(
            fails(&["status", "-Host", "y", "-All"]),
            "agentspace: -Host and -All cannot be given together."
        );
        assert_eq!(
            fails(&["provision"]),
            "agentspace: provision needs -Host <project>."
        );
        assert_eq!(
            fails(&["provision", "-All"]),
            "agentspace: -All applies to status, down and sync alone."
        );
        assert_eq!(
            fails(&["up", "-InstanceType", "m9g.xlarge"]),
            "agentspace: -InstanceType applies to deploy alone."
        );
        assert_eq!(
            fails(&["provision", "-InstanceType", "m9g.xlarge"]),
            "agentspace: provision needs -Host <project>."
        );
    }

    /// v0.09 deleted the sixth host check (D67, D71): `deploy -InstanceType` is read for every
    /// host, `-Host swimcoach` included; with no `-Host` the last check refuses the line (D128).
    #[test]
    fn deploy_instance_type_is_accepted_for_every_host_the_box_included() {
        // With no -Host, the line is refused by the last check (D128).
        assert_eq!(
            fails(&["deploy", "-InstanceType", "m9g.xlarge"]),
            "agentspace: deploy needs -Host <project>."
        );
        let r = run(&[
            "deploy",
            "-Host",
            "SwimCoach",
            "-InstanceType",
            "m9g.xlarge",
        ]);
        assert_eq!(r.instance_type.as_deref(), Some("m9g.xlarge"));
        assert_eq!(r.host.as_deref(), Some("swimcoach"));
        let r = run(&["deploy", "-Host", "p", "-InstanceType", "m9g.xlarge"]);
        assert_eq!(r.instance_type.as_deref(), Some("m9g.xlarge"));
        assert_eq!(run(&["deploy", "-Host", "p"]).instance_type, None);
        // The `-Alias` checks and host check 2 still refuse a `deploy` line that holds
        // `-InstanceType`, in their order.
        assert_eq!(
            fails(&[
                "deploy",
                "-Quiet",
                "-Alias",
                "x",
                "-InstanceType",
                "m9g.xlarge"
            ]),
            ALIAS_APPLIES
        );
        assert_eq!(
            fails(&["deploy", "-All", "-InstanceType", "m9g.xlarge"]),
            ALL_APPLIES
        );
        assert_eq!(
            fails(&[
                "deploy",
                "-Host",
                "y",
                "-All",
                "-InstanceType",
                "m9g.xlarge"
            ]),
            ALL_APPLIES
        );
    }

    #[test]
    fn a_usage_error_in_an_argument_comes_before_the_host_checks() {
        assert_eq!(
            fails(&["ca", "-Host", "y", "-GiB", "abc"]),
            "agentspace: -GiB MUST be a whole number, not 'abc'."
        );
        assert_eq!(
            fails(&["status", "-Host", "bad!", "-GiB", "abc"]),
            "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not 'bad!'."
        );
        assert!(fails(&["-Host", "y"]).starts_with("agentspace: No command given."));
    }

    #[test]
    fn help_reads_host_and_instance_type_values_as_values() {
        assert_eq!(p(&["-Host", "up", "-h"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(
            p(&["-InstanceType", "-h", "deploy"]),
            Parsed::Help(HelpLevel::Command(Command::Deploy))
        );
        assert_eq!(
            p(&["-All", "status", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Status))
        );
        assert_eq!(
            p(&["bootstrap", "-Host", "x", "--help"]),
            Parsed::Help(HelpLevel::Command(Command::Bootstrap))
        );
    }

    /// Every `**Help` marker of docs/operator.md's Commands section is followed by one fenced
    /// block: the top level's marker is `**Help** (...)`, every command's `**Help:**`.
    #[test]
    fn each_help_text_is_the_block_in_operator_md_byte_for_byte() {
        let doc = include_str!("../../../docs/operator.md").replace("\r\n", "\n");
        let commands = doc.split_once("\n## Commands\n").unwrap().1;
        let commands = commands.split_once("\n## ").unwrap().0;
        let mut blocks = Vec::new();
        let mut lines = commands.lines();
        while let Some(line) = lines.next() {
            if line.starts_with("**Help") {
                // The marker's paragraph MAY run over more than one line, as `retire`'s does: it
                // ends at the first of its lines that ends with `:`, or `:**` for `**Help:**`.
                let mut end = line;
                while !(end.ends_with(':') || end.ends_with(":**")) {
                    end = lines
                        .next()
                        .expect("the Help marker's paragraph ends with ':'");
                    assert!(!end.is_empty(), "the Help marker's paragraph ends with ':'");
                }
                assert_eq!(lines.by_ref().find(|l| !l.is_empty()), Some("```"));
                let mut block = String::new();
                for body in lines.by_ref().take_while(|l| *l != "```") {
                    block.push_str(body);
                    block.push('\n');
                }
                blocks.push(block);
            }
        }
        let mut levels = vec![HelpLevel::Top];
        levels.extend(Command::ALL.map(HelpLevel::Command));
        assert_eq!(blocks.len(), levels.len(), "One block per level");
        // Doc order: the top level, then deploy, up, sync, bootstrap, provision, ca, down, status,
        // grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles,
        // which is `Command::ALL`'s order.
        for (block, level) in blocks.iter().zip(levels) {
            assert_eq!(help(level), block, "{level:?}");
        }
    }

    #[test]
    fn guard_is_a_command_and_takes_no_host_or_all() {
        assert_eq!(run(&["GUARD", "-quiet"]).command, Command::Guard);
        assert!(run(&["guard", "-Quiet"]).quiet);
        assert_eq!(
            fails(&["guard", "-Host", "y"]),
            "agentspace: -Host does not apply to guard."
        );
        // Check 1 comes before check 3.
        assert_eq!(
            fails(&["guard", "-Host", "x", "-All"]),
            "agentspace: -Host does not apply to guard."
        );
        assert_eq!(
            fails(&["guard", "-All"]),
            "agentspace: -All applies to status, down and sync alone."
        );
        assert_eq!(
            fails(&["guard", "-Alias", "x"]),
            "agentspace: -Alias applies to up alone."
        );
        assert_eq!(
            fails(&["guard", "-InstanceType", "m9g.xlarge"]),
            "agentspace: -InstanceType applies to deploy alone."
        );
        // `guard` ignores the value of -GiB, and checks its form alone.
        assert_eq!(run(&["guard", "-GiB", "0"]).gib, 0);
        assert!(fails(&["guard", "-GiB", "abc"]).starts_with("agentspace: -GiB MUST be a whole"));
        assert_eq!(
            p(&["guard", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Guard))
        );
    }

    #[test]
    fn grow_refuses_a_gib_of_0_or_less_after_the_host_checks() {
        for text in ["0", "-1", "+0", "-0", "-2147483648", "000"] {
            assert_eq!(
                fails(&["grow", "-GiB", text]),
                format!("agentspace: -GiB MUST be 1 or more for grow, not '{text}'."),
                "{text}"
            );
        }
        assert_eq!(run(&["grow", "-Host", "p", "-GiB", "1"]).gib, 1);
        assert_eq!(run(&["grow", "-Host", "p", "-GiB", "+7"]).gib, 7);
        assert_eq!(run(&["grow", "-Host", "p"]).gib, DEFAULT_GIB);
        // A -GiB that is valid leaves the line to the last check (D128).
        assert_eq!(
            fails(&["grow", "-GiB", "1"]),
            "agentspace: grow needs -Host <project>."
        );
        // Every other command ignores the value.
        assert_eq!(run(&["status", "-All", "-GiB", "0"]).gib, 0);
        assert_eq!(run(&["down", "-All", "-GiB", "-3"]).gib, -3);
        // The form is checked first, and the host checks come before the value check.
        assert!(fails(&["grow", "-GiB", "abc"]).starts_with("agentspace: -GiB MUST be a whole"));
        assert_eq!(
            fails(&["grow", "-All", "-GiB", "0"]),
            "agentspace: -All applies to status, down and sync alone."
        );
        assert_eq!(
            fails(&["grow", "-Alias", "x", "-GiB", "0"]),
            "agentspace: -Alias applies to up alone."
        );
        assert_eq!(
            fails(&["grow", "-InstanceType", "m9g.xlarge", "-GiB", "0"]),
            "agentspace: -InstanceType applies to deploy alone."
        );
        // Before the host registry is read, so a host that does not exist is not reached.
        assert_eq!(
            fails(&["grow", "-Host", "nobody", "-GiB", "0"]),
            "agentspace: -GiB MUST be 1 or more for grow, not '0'."
        );
    }

    const NOT_SUPPORTED: &str =
        "is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.";

    #[test]
    fn platform_is_normalized_by_the_lease_clis_parser_and_defaults_to_linux_arm64() {
        for (given, normalized) in [
            ("linux/arm64", "linux/arm64"),
            (" Linux/AMD64 ", "linux/amd64"),
            ("linux/x86_64", "linux/amd64"),
            ("linux/x86-64", "linux/amd64"),
            ("linux/aarch64", "linux/arm64"),
            ("linux/arm64/v8", "linux/arm64"),
            ("WINDOWS/AMD64", "windows/amd64"),
        ] {
            let r = run(&["status", "-Host", "p", "-platform", given]);
            assert_eq!(r.platform, normalized, "{given:?}");
            assert_eq!(r.host_key().unwrap().platform, normalized, "{given:?}");
            assert_eq!(r.host_key().unwrap().project, "p");
        }
        for command in [
            "deploy",
            "up",
            "sync",
            "bootstrap",
            "provision",
            "down",
            "status",
            "grow",
        ] {
            let r = run(&[command, "-Host", "p", "-Platform", "windows/amd64"]);
            assert_eq!(r.platform, "windows/amd64", "{command}");
            let r = run(&[command, "-Host", "p"]);
            assert_eq!(r.platform, "linux/arm64", "{command}");
        }
        // Without -Host, -All names no one host (D128).
        let r = run(&["status", "-All"]);
        assert_eq!(r.platform, "linux/arm64");
        assert_eq!(r.host_key(), None);
        // swimcoach's key is an ordinary one.
        let r = run(&["status", "-Host", "swimcoach"]);
        assert_eq!(r.host_key(), Some(HostKey::linux_arm64("swimcoach")));
        // -Platform linux/arm64 is the same as none.
        assert_eq!(
            run(&["up", "-Host", "p", "-Platform", "linux/arm64"]),
            run(&["up", "-Host", "p"])
        );
    }

    #[test]
    fn named_host_and_default_share_platform_rules_but_not_confirmations() {
        for (platform, default, full) in [
            ("linux/arm64", "architect", "garden.linux-arm64.build"),
            ("linux/amd64", "architect-amd64", "garden.linux-amd64.build"),
            ("windows/amd64", "gpu-desktop", "garden.windows-amd64.build"),
        ] {
            let original = run(&["status", "-Host", "garden", "-Platform", platform]);
            assert_eq!(
                original.host_key(),
                run(&[
                    "status",
                    "-Host",
                    &format!("garden.{default}"),
                    "-Platform",
                    platform
                ])
                .host_key()
            );
            let key = HostKey::named("garden", platform, "build");
            let retire = |confirm: &str| {
                p(&[
                    "retire",
                    "-Host",
                    "Garden.build",
                    "-Platform",
                    platform,
                    "-Confirm",
                    confirm,
                ])
            };
            assert!(matches!(retire(full), Parsed::Run(r) if r.host_key().as_ref() == Some(&key)));
            let disk = |confirm: &str| {
                p(&[
                    "disk",
                    "-Platform",
                    platform,
                    "-Host",
                    "garden.build",
                    "-Remove",
                    "D",
                    "-Confirm",
                    confirm,
                ])
            };
            assert!(
                matches!(disk(&format!("{full}:D")), Parsed::Run(r) if r.host_key().as_ref() == Some(&key))
            );
            for wrong in [
                "garden.build",
                &original.host_key().unwrap().host_name(),
                &full.to_uppercase(),
            ] {
                assert!(matches!(retire(wrong), Parsed::Failure(_)));
                assert!(matches!(disk(&format!("{wrong}:D")), Parsed::Failure(_)));
            }
        }
    }

    #[test]
    fn invalid_qualified_hosts_never_fall_back_to_the_default() {
        for bad in [
            ".build",
            "p.",
            "p.x",
            "p.a.b",
            "p.build.cache",
            "p.abc--def",
            "p.abc-",
            "p .abc",
            "p. abc",
            "p.a/b",
            "p.Build",
            "p.abc ",
            &format!("p.{}", "a".repeat(31)),
        ] {
            assert!(fails(&["down", "-Host", bad]).starts_with("agentspace: -Host MUST"));
        }
    }

    #[test]
    fn a_platform_the_parser_accepts_and_agentspace_does_not_support_names_the_normalized_value() {
        for (given, normalized) in [
            ("windows/arm64", "windows/arm64"),
            ("Windows/AArch64", "windows/arm64"),
            ("linux/amd64/v3", "linux/amd64/v3"),
            ("darwin/arm64", "darwin/arm64"),
            (" linux/riscv64", "linux/riscv64"),
        ] {
            assert_eq!(
                fails(&["status", "-Host", "p", "-Platform", given]),
                format!("agentspace: Platform '{normalized}' {NOT_SUPPORTED}"),
                "{given:?}"
            );
        }
    }

    #[test]
    fn a_platform_the_parser_refuses_names_the_argument_as_given() {
        for given in [
            "linux",
            "linux-amd64",
            "",
            " Linux ",
            "a/b/c/d",
            "linux/",
            "/amd64",
        ] {
            assert_eq!(
                fails(&["status", "-Host", "p", "-Platform", given]),
                format!(
                    "agentspace: Platform '{given}' is not an os/arch pair. Give one as in 'linux/arm64'."
                ),
                "{given:?}"
            );
        }
        assert_eq!(
            fails(&["status", "-Host", "p", "-Platform", "linux\n/amd64"]),
            "agentspace: Platform 'linux?/amd64' is not an os/arch pair. Give one as in 'linux/arm64'."
        );
    }

    #[test]
    fn platform_takes_the_next_argument_whatever_it_looks_like_and_is_checked_from_the_left() {
        assert_eq!(
            fails(&["status", "-Host", "p", "-Platform", "-All"]),
            "agentspace: Platform '-All' is not an os/arch pair. Give one as in 'linux/arm64'."
        );
        assert_eq!(
            fails(&["status", "-Platform"]),
            "agentspace: -Platform needs a value."
        );
        assert_eq!(
            fails(&["status", "-Platform", "linux/amd64", "-PLATFORM"]),
            "agentspace: -Platform is given more than once."
        );
        assert_eq!(
            fails(&["status", "-Platform", "linux", "-GiB", "abc"]),
            "agentspace: Platform 'linux' is not an os/arch pair. Give one as in 'linux/arm64'."
        );
        assert_eq!(
            fails(&["status", "-GiB", "abc", "-Platform", "linux"]),
            "agentspace: -GiB MUST be a whole number, not 'abc'."
        );
        // A value's check comes before every host check.
        assert_eq!(
            fails(&["ca", "-Platform", "windows/arm64"]),
            format!("agentspace: Platform 'windows/arm64' {NOT_SUPPORTED}")
        );
    }

    #[test]
    fn checks_1a_3a_and_4a_run_right_after_the_checks_they_mirror() {
        for command in ["ca", "guard"] {
            assert_eq!(
                fails(&[command, "-Platform", "linux/amd64"]),
                format!("agentspace: -Platform does not apply to {command}."),
                "{command}"
            );
        }
        // Check 1 before 1a, and 1a before 2.
        assert_eq!(
            fails(&["guard", "-Host", "x", "-Platform", "linux/amd64"]),
            "agentspace: -Host does not apply to guard."
        );
        assert_eq!(
            fails(&["ca", "-Platform", "linux/amd64", "-All"]),
            "agentspace: -Platform does not apply to ca."
        );
        // The -Alias checks come before every host check.
        assert_eq!(
            fails(&["ca", "-Alias", "x", "-Platform", "linux/amd64"]),
            ALIAS_APPLIES
        );
        for command in ["status", "down", "sync"] {
            assert_eq!(
                fails(&[command, "-All", "-Platform", "linux/amd64"]),
                PLATFORM_AND_ALL,
                "{command}"
            );
        }
        // Check 2 before 3a, check 3 before 3a, and 3a before 5.
        assert_eq!(
            fails(&["up", "-All", "-Platform", "linux/amd64"]),
            ALL_APPLIES
        );
        assert_eq!(
            fails(&["status", "-Host", "p", "-All", "-Platform", "linux/amd64"]),
            HOST_AND_ALL
        );
        assert_eq!(
            fails(&[
                "status",
                "-All",
                "-Platform",
                "linux/amd64",
                "-InstanceType",
                "m8a.large"
            ]),
            PLATFORM_AND_ALL
        );
        // Check 4 before 4a, and 4a before 5.
        assert_eq!(
            fails(&["provision", "-Platform", "linux/amd64"]),
            PROVISION_NEEDS_HOST
        );
        assert_eq!(
            fails(&[
                "status",
                "-Platform",
                "linux/amd64",
                "-InstanceType",
                "m8a.large"
            ]),
            PLATFORM_NEEDS_HOST
        );
        assert_eq!(
            PLATFORM_NEEDS_HOST,
            "agentspace: -Platform needs -Host <project>."
        );
        for command in [
            "deploy",
            "up",
            "sync",
            "bootstrap",
            "down",
            "status",
            "grow",
        ] {
            assert_eq!(
                fails(&[command, "-Platform", "linux/arm64"]),
                PLATFORM_NEEDS_HOST,
                "{command}"
            );
        }
        // Then grow's -GiB check.
        assert_eq!(
            fails(&["grow", "-Platform", "linux/amd64", "-GiB", "0"]),
            PLATFORM_NEEDS_HOST
        );
        assert_eq!(
            fails(&[
                "grow",
                "-Host",
                "p",
                "-Platform",
                "linux/amd64",
                "-GiB",
                "0"
            ]),
            "agentspace: -GiB MUST be 1 or more for grow, not '0'."
        );
    }

    #[test]
    fn unleased_is_downs_alone_with_a_host_and_never_with_all() {
        let r = run(&["down", "-Host", "Swim", "-unleased", "-Quiet"]);
        assert!(r.unleased && r.quiet && r.host.as_deref() == Some("swim") && !r.all);
        assert_eq!(r.platform, LINUX_ARM64);
        let r = run(&[
            "down",
            "-Host",
            "swim",
            "-Platform",
            "linux/amd64",
            "-Unleased",
        ]);
        assert!(r.unleased && r.platform == "linux/amd64");
        // Without it, the flag is off.
        assert!(!run(&["down", "-Host", "swim"]).unleased);
        assert_eq!(
            fails(&["down", "-Unleased"]),
            "agentspace: down -Unleased needs -Host <project>."
        );
        assert_eq!(
            fails(&["down", "-All", "-Unleased"]),
            "agentspace: -Unleased and -All cannot be given together."
        );
        for command in [
            "up",
            "status",
            "sync",
            "grow",
            "provision",
            "deploy",
            "bootstrap",
        ] {
            assert_eq!(
                fails(&[command, "-Host", "swim", "-Unleased"]),
                "agentspace: -Unleased applies to down alone.",
                "{command}"
            );
        }
        assert_eq!(
            fails(&["down", "-Host", "swim", "-Unleased", "-unleased"]),
            "agentspace: -Unleased is given more than once."
        );
        // The checks before it keep their messages.
        assert_eq!(
            fails(&["down", "-Host", "swim", "-All", "-Unleased"]),
            "agentspace: -Host and -All cannot be given together."
        );
        assert_eq!(
            fails(&["up", "-All", "-Unleased"]),
            "agentspace: -All applies to status, down and sync alone."
        );
        // Help names down's, and the flag takes no value.
        assert_eq!(
            p(&["-Unleased", "down", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Down))
        );
    }

    #[test]
    fn help_reads_a_platform_value_as_a_value() {
        assert_eq!(p(&["-Platform", "up", "-h"]), Parsed::Help(HelpLevel::Top));
        assert_eq!(
            p(&["-Platform", "-h", "grow"]),
            Parsed::Help(HelpLevel::Command(Command::Grow))
        );
        assert_eq!(
            p(&["status", "-Platform", "nonsense", "--help"]),
            Parsed::Help(HelpLevel::Command(Command::Status))
        );
    }

    #[test]
    fn every_help_text_ends_with_a_line_feed_and_has_no_carriage_return() {
        let mut levels = vec![HelpLevel::Top];
        levels.extend(Command::ALL.map(HelpLevel::Command));
        for level in levels {
            let text = help(level);
            assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{level:?}");
            assert!(!text.contains('\r'), "{level:?}");
            assert!(text.starts_with("Usage: agentspace-operator "), "{level:?}");
        }
    }

    /// From v1.11 (D183 R4): `region` takes `-Set` alone, `network` needs `-Region`, each a
    /// region's name as given, and neither takes a host or any other parameter but `-Quiet`.
    #[test]
    fn region_and_network_take_their_own_parameter_alone() {
        let r = run(&["region"]);
        assert_eq!(r.command, Command::Region);
        assert_eq!((r.set, r.network_region), (None, None));
        let r = run(&["Region", "-set", "us-east-1", "-Quiet"]);
        assert_eq!(r.set.as_deref(), Some("us-east-1"));
        assert!(r.quiet);
        let r = run(&["network", "-Region", "eu-west-3"]);
        assert_eq!(r.command, Command::Network);
        assert_eq!(r.network_region.as_deref(), Some("eu-west-3"));
        assert_eq!(r.set, None);
        assert_eq!(r.host, None);

        assert_eq!(
            fails(&["network"]),
            "agentspace: network needs -Region <region>."
        );
        assert_eq!(
            fails(&["network", "-Quiet"]),
            "agentspace: network needs -Region <region>."
        );
        for (line, message) in [
            (
                vec!["status", "-Host", "x", "-Set", "us-east-1"],
                "agentspace: -Set does not apply to status.",
            ),
            (
                vec!["network", "-Set", "us-east-1"],
                "agentspace: -Set does not apply to network.",
            ),
            (
                vec!["github-token", "-Project", "x", "-Set", "us-east-1"],
                "agentspace: -Set does not apply to github-token.",
            ),
            (
                vec!["region", "-Region", "us-east-1"],
                "agentspace: -Region does not apply to region.",
            ),
            (
                vec!["deploy", "-Host", "x", "-Region", "us-east-1"],
                "agentspace: -Region does not apply to deploy.",
            ),
            (
                vec!["region", "-Host", "x"],
                "agentspace: -Host does not apply to region.",
            ),
            (
                vec!["network", "-Region", "us-east-1", "-All"],
                "agentspace: -All does not apply to network.",
            ),
            (
                vec![
                    "network",
                    "-Region",
                    "us-east-1",
                    "-Platform",
                    "linux/amd64",
                ],
                "agentspace: -Platform does not apply to network.",
            ),
            (
                vec!["region", "-GiB", "3", "-Alias", "a"],
                "agentspace: -GiB does not apply to region.",
            ),
            (
                vec!["region", "-Confirm", "x"],
                "agentspace: -Confirm does not apply to region.",
            ),
            (
                vec!["region", "-Unleased"],
                "agentspace: -Unleased does not apply to region.",
            ),
            (
                vec!["region", "-InstanceType", "m9g.large"],
                "agentspace: -InstanceType does not apply to region.",
            ),
            (
                vec!["region", "-Project", "x"],
                "agentspace: -Project does not apply to region.",
            ),
            (
                vec!["network", "-Region", "us-east-1", "-Remove"],
                "agentspace: -Remove does not apply to network.",
            ),
            (vec!["region", "-Set"], "agentspace: -Set needs a value."),
            (
                vec!["region", "-Set", "us-east-1", "-set", "us-west-2"],
                "agentspace: -Set is given more than once.",
            ),
        ] {
            assert_eq!(fails(&line), message, "{line:?}");
        }
    }

    /// From v1.19 (D244 B1): `shared` needs `-Region`, as `network` does, and takes nothing else but
    /// `-Quiet`, each refused in `network`'s words.
    #[test]
    fn shared_takes_region_and_quiet_alone() {
        let r = run(&["Shared", "-region", "us-east-1", "-Quiet"]);
        assert_eq!(r.command, Command::Shared);
        assert_eq!(r.network_region.as_deref(), Some("us-east-1"));
        assert!(r.quiet);
        assert_eq!((r.host, r.set), (None, None));
        assert_eq!(needs_host(Command::Shared), None);
        assert_eq!(
            p(&["shared", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Shared))
        );
        for line in [&["shared"][..], &["shared", "-Quiet"]] {
            assert_eq!(
                fails(line),
                "agentspace: shared needs -Region <region>.",
                "{line:?}"
            );
        }
        for (name, value) in [
            ("-Host", Some("x")),
            ("-Platform", Some("linux/amd64")),
            ("-All", None),
            ("-GiB", Some("3")),
            ("-Alias", Some("a")),
            ("-InstanceType", Some("m9g.large")),
            ("-Confirm", Some("x")),
            ("-Unleased", None),
            ("-Project", Some("x")),
            ("-Remove", None),
            ("-Set", Some("us-east-1")),
            ("-Add", Some("d")),
            ("-Grow", Some("d")),
            ("-Rename", Some("d")),
            ("-Name", Some("d")),
            ("-DiscardWork", None),
            ("-Join", None),
            ("-Check", None),
        ] {
            let mut line = vec!["shared", "-Region", "us-east-1", name];
            line.extend(value);
            assert_eq!(
                fails(&line),
                format!("agentspace: {name} does not apply to shared."),
                "{line:?}"
            );
        }
    }

    #[test]
    fn a_set_or_region_value_that_is_not_a_regions_name_is_a_usage_error() {
        for bad in [
            "",
            "us-east",
            "us-east-2a",
            "US-EAST-2",
            " us-east-2",
            "us_east_2",
            "us-east-200",
        ] {
            for (command, name) in [
                ("region", "-Set"),
                ("network", "-Region"),
                ("shared", "-Region"),
            ] {
                assert_eq!(
                    fails(&[command, name, bad]),
                    format!(
                        "agentspace: {name} MUST be an AWS region's name such as us-east-1: two lowercase letters, one or more lowercase words and one or two digits, joined by hyphens, not '{bad}'."
                    ),
                    "{command} {name} {bad:?}"
                );
            }
        }
        assert_eq!(
            fails(&["region", "-Set", "us\neast-1"]),
            "agentspace: -Set MUST be an AWS region's name such as us-east-1: two lowercase letters, one or more lowercase words and one or two digits, joined by hyphens, not 'us?east-1'."
        );
    }

    #[test]
    fn help_reads_a_set_or_region_value_as_a_value() {
        assert_eq!(
            p(&["-Set", "network", "region", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Region))
        );
        assert_eq!(
            p(&["-Region", "region", "-h"]),
            Parsed::Help(HelpLevel::Top)
        );
        assert_eq!(
            p(&["network", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::Network))
        );
        assert_eq!(needs_host(Command::Region), None);
        assert_eq!(needs_host(Command::Network), None);
    }

    #[test]
    fn boot_disk_needs_one_action_for_one_host_and_keeps_dry_run() {
        for (flag, dry_run, expected) in [
            (
                "-PutAway",
                false,
                BootDiskAction::PutAway { dry_run: false },
            ),
            ("-putaway", true, BootDiskAction::PutAway { dry_run: true }),
            (
                "-BringBack",
                false,
                BootDiskAction::BringBack { dry_run: false },
            ),
            (
                "-BRINGBACK",
                true,
                BootDiskAction::BringBack { dry_run: true },
            ),
        ] {
            let mut args = vec![flag, "BOOT-disk", "-Host", "Example.build-host"];
            if dry_run {
                args.push("-dryrun");
            }
            let request = run(&args);
            assert_eq!(request.command, Command::BootDisk);
            assert_eq!(request.boot_disk, Some(expected));
            assert_eq!(request.disk, None);
            assert_eq!(request.platform, "linux/arm64");
            assert_eq!(request.host.as_deref(), Some("example.build-host"));
            assert!(!request.quiet);
            args.extend(["-Quiet", "-Platform", "Windows/x86_64"]);
            let request = run(&args);
            assert_eq!(request.boot_disk, Some(expected));
            assert_eq!(request.platform, "windows/amd64");
            assert!(request.quiet);
        }
        assert_eq!(
            p(&["-DryRun", "-BringBack", "-h", "boot-disk"]),
            Parsed::Help(HelpLevel::Command(Command::BootDisk))
        );
    }

    #[test]
    fn boot_disk_refuses_ambiguous_and_unrelated_switches() {
        let base = &["boot-disk", "-Host", "example"][..];
        for extra in [&[][..], &["-DryRun"], &["-PutAway", "-BringBack"]] {
            assert_eq!(
                fails(&[base, extra].concat()),
                "agentspace: boot-disk needs exactly one of -PutAway and -BringBack."
            );
        }
        for flag in ["-PutAway", "-BringBack", "-DryRun"] {
            assert_eq!(
                fails(&[base, &[flag, &flag.to_uppercase()]].concat()),
                format!("agentspace: {flag} is given more than once.")
            );
            for command in Command::ALL {
                if command == Command::BootDisk || (command == Command::Disk && flag == "-DryRun") {
                    continue;
                }
                assert_eq!(
                    fails(&[command.name(), flag]),
                    format!("agentspace: {flag} does not apply to {}.", command.name())
                );
            }
        }
        assert_eq!(
            fails(&["boot-disk", "-BringBack"]),
            "agentspace: boot-disk needs -Host <project>."
        );
        assert_eq!(fails(&["boot-disk", "-All", "-PutAway"]), ALL_APPLIES);
        for extra in [&["-GiB", "2"][..], &["-Add", "D"], &["-End"], &["-Remove"]] {
            assert_eq!(
                fails(&[base, &["-PutAway"], extra].concat()),
                format!("agentspace: {} does not apply to boot-disk.", extra[0])
            );
        }
        let end = run(&[
            "disk",
            "-Host",
            "example",
            "-Platform",
            "linux/amd64",
            "-End",
            "-DryRun",
        ]);
        assert_eq!(end.boot_disk, None);
        assert_eq!(end.disk, Some(DiskAction::End { dry_run: true }));
    }

    // ---- disk (D206 E2) ----

    const ON: [&str; 5] = ["disk", "-Host", "Xpired", "-Platform", "windows/amd64"];
    /// Each Linux platform, and the name of its host.
    const LINUX: [(&str, &str); 2] = [
        ("linux/arm64", "xpired"),
        ("linux/amd64", "xpired.linux-amd64"),
    ];

    fn disk(rest: &[&str]) -> Vec<String> {
        ON.iter().chain(rest).map(|s| s.to_string()).collect()
    }

    fn linux_disk(platform: &str, rest: &[&str]) -> Parsed {
        let mut line = disk(rest);
        line[4] = platform.to_string();
        parse(&line)
    }

    fn disk_fails(rest: &[&str]) -> String {
        match parse(&disk(rest)) {
            Parsed::Failure(m) => m,
            other => panic!("expected a failure for {rest:?}, got {other:?}"),
        }
    }

    const REPO: &str = "agentspace-git-repo";

    fn added(name: &str, gib: i32) -> DiskAction {
        DiskAction::Add {
            name: name.to_string(),
            gib,
        }
    }

    fn action(rest: &[&str]) -> DiskAction {
        match parse(&disk(rest)) {
            Parsed::Run(r) => {
                assert_eq!(r.command, Command::Disk);
                assert_eq!(r.host.as_deref(), Some("xpired"));
                assert_eq!(r.platform, "windows/amd64");
                assert!(!r.remove);
                r.disk.expect("an action")
            }
            other => panic!("expected a request for {rest:?}, got {other:?}"),
        }
    }

    #[test]
    fn disk_reads_each_of_its_forms_and_holds_a_letter_in_upper_case() {
        assert_eq!(action(&[]), DiskAction::List);
        for (letter, held) in [("D", "D"), ("e", "E"), ("F", "F"), ("g", "G")] {
            for (size, gib) in [("32", 32), ("16384", 16384), ("+200", 200)] {
                assert_eq!(action(&["-Add", letter, "-GiB", size]), added(held, gib));
            }
            let name = format!("xpired.windows-amd64:{held}");
            assert_eq!(
                action(&["-remove", letter, "-Confirm", &name, "-Quiet"]),
                DiskAction::Remove {
                    name: held.to_string(),
                    discard_work: false
                }
            );
        }
        assert_eq!(
            action(&["-GiB", "1", "-Grow", "d"]),
            DiskAction::Grow {
                name: "D".to_string(),
                gib: 1
            }
        );
        // Every other command has none.
        assert!(matches!(p(&["ca"]), Parsed::Run(r) if r.disk.is_none()));
    }

    /// The command is found first, so `-Remove` takes its letter wherever `disk` stands, and is
    /// `github-token`'s switch on every other line.
    #[test]
    fn remove_takes_a_value_on_a_line_whose_command_is_disk_alone() {
        for line in [
            &[
                "-Remove",
                "D",
                "disk",
                "-Host",
                "xpired",
                "-Platform",
                "windows/amd64",
                "-Confirm",
                "xpired.windows-amd64:D",
            ][..],
            &[
                "-Host",
                "disk",
                "-Remove",
                "D",
                "disk",
                "-Platform",
                "windows/amd64",
                "-Confirm",
                "disk.windows-amd64:D",
            ],
        ] {
            assert!(
                matches!(p(line), Parsed::Run(r) if r.disk == Some(DiskAction::Remove { name: "D".to_string(), discard_work: false })),
                "{line:?}"
            );
        }
        // `disk` as another command's value or later argument makes no line `disk`'s.
        assert!(
            matches!(p(&["github-token", "-Remove", "-Project", "disk"]), Parsed::Run(r) if r.remove && r.disk.is_none())
        );
        assert_eq!(
            fails(&["github-token", "-Remove", "disk"]),
            "agentspace: Unexpected argument 'disk'."
        );
        assert_eq!(
            fails(&["up", "-Host", "disk", "-Remove"]),
            "agentspace: -Remove does not apply to up."
        );
        assert_eq!(
            disk_fails(&["-Remove"]),
            "agentspace: -Remove needs a value."
        );
        assert_eq!(
            disk_fails(&["-Remove", "D", "-Remove"]),
            "agentspace: -Remove is given more than once."
        );
        // Help reads the line by the same rule.
        for line in [
            &["-Remove", "D", "disk", "-h"][..],
            &["disk", "-Remove", "up", "--help"],
            &["-Remove", "-h", "disk"],
            &["-Add", "up", "-h", "disk"],
            &["-Grow", "up", "disk", "-h"],
            &["-Rename", "up", "-Name", "down", "disk", "-h"],
        ] {
            assert_eq!(
                p(line),
                Parsed::Help(HelpLevel::Command(Command::Disk)),
                "{line:?}"
            );
        }
        assert_eq!(
            p(&["-Remove", "github-token", "-h"]),
            Parsed::Help(HelpLevel::Command(Command::GithubToken))
        );
    }

    #[test]
    fn disks_refusals_have_their_texts_and_their_order() {
        for name in ["-Add", "-Grow", "-Remove"] {
            for value in ["C", "H", "DD", "D:", "", "-GiB", "\u{d8}"] {
                assert_eq!(
                    disk_fails(&[name, value]),
                    format!(
                        "agentspace: {name} MUST be a disk's letter, D, E, F or G, not '{value}'."
                    )
                );
            }
        }
        assert_eq!(
            disk_fails(&["-Add", "D\n"]),
            "agentspace: -Add MUST be a disk's letter, D, E, F or G, not 'D?'."
        );
        // 1, before everything after it.
        for (rest, name) in [
            (&["-All"][..], "-All"),
            (&["-Alias", "x"], "-Alias"),
            (&["-InstanceType", "t4g.nano"], "-InstanceType"),
            (&["-Unleased"], "-Unleased"),
        ] {
            let mut line = vec!["disk", "-GiB", "1"];
            line.extend(rest);
            assert_eq!(
                fails(&line),
                format!("agentspace: {name} does not apply to disk.")
            );
        }
        // The disk itself is checked after check 4, where the platform is known, and before check 5.
        for (line, message) in [
            (
                &["disk", "-Add", "C"][..],
                "agentspace: disk needs -Host <project>.",
            ),
            (&["disk", "-Host", "x", "-Add", "C"], DISK_PLATFORM),
        ] {
            assert_eq!(fails(line), message);
        }
        assert_eq!(disk_fails(&["-Add", "C", "-Grow", "C"]), DISK_ONE_OF);
        for more in [&["-GiB", "1"][..], &["-Confirm", "x"], &[]] {
            assert_eq!(
                disk_fails(&[&["-Remove", "C"], more].concat()),
                "agentspace: -Remove MUST be a disk's letter, D, E, F or G, not 'C'."
            );
        }
        for (rest, name) in [
            (["-Project", "x"], "-Project"),
            (["-Set", "us-east-1"], "-Set"),
            (["-Region", "us-east-1"], "-Region"),
        ] {
            assert_eq!(
                disk_fails(&rest),
                format!("agentspace: {name} does not apply to disk.")
            );
        }
        // 2 and 3.
        assert_eq!(
            fails(&["disk", "-Platform", "linux/arm64"]),
            "agentspace: disk needs -Host <project>."
        );
        assert_eq!(fails(&["disk", "-Host", "x", "-GiB", "1"]), DISK_PLATFORM);
        assert_eq!(
            fails(&["disk", "-Host", "x", "-Platform", "darwin/arm64"]),
            fails(&["up", "-Host", "x", "-Platform", "darwin/arm64"])
        );
        // 4 to 10.
        let below = "agentspace: -GiB MUST be from 32 to 16384 for disk -Add, not '31'; both limits are agentspace's own.";
        for (rest, message) in [
            (&["-Add", "D", "-Grow", "D"][..], DISK_ONE_OF),
            (&["-Add", "D", "-Remove", "E"], DISK_ONE_OF),
            (&["-GiB", "64", "-Confirm", "x"], DISK_GIB_APPLIES),
            (&["-Remove", "D", "-GiB", "64"], DISK_GIB_APPLIES),
            (
                &["-Add", "D", "-Confirm", "x"],
                "agentspace: disk -Add needs -GiB <n>.",
            ),
            (&["-Grow", "D"], "agentspace: disk -Grow needs -GiB <n>."),
            (&["-Add", "D", "-GiB", "31", "-Confirm", "x"], below),
            (
                &["-Add", "D", "-GiB", "16385"],
                "agentspace: -GiB MUST be from 32 to 16384 for disk -Add, not '16385'; both limits are agentspace's own.",
            ),
            (
                &["-Grow", "D", "-GiB", "0"],
                "agentspace: -GiB MUST be from 1 to 16384 for disk -Grow, not '0'.",
            ),
            (
                &["-Grow", "D", "-GiB", "+16385"],
                "agentspace: -GiB MUST be from 1 to 16384 for disk -Grow, not '+16385'.",
            ),
            (&["-Confirm", "x"], DISK_CONFIRM_APPLIES),
            (
                &["-Add", "D", "-GiB", "64", "-Confirm", "x"],
                DISK_CONFIRM_APPLIES,
            ),
            (&["-Remove", "D"], DISK_NEEDS_CONFIRM),
        ] {
            assert_eq!(disk_fails(rest), message, "{rest:?}");
        }
        for given in [
            "xpired.windows-amd64",
            "xpired.windows-amd64:d",
            "xpired.windows-amd64:E",
            "Xpired.windows-amd64:D",
            " xpired.windows-amd64:D",
            "xpired:D",
        ] {
            assert_eq!(
                disk_fails(&["-Remove", "D", "-Confirm", given]),
                format!(
                    "agentspace: -Confirm '{given}' is not the disk's name, 'xpired.windows-amd64:D'; nothing was removed."
                )
            );
        }
    }

    /// D209 X7, X13: a Linux host's disks have their own largest size and their own names, and its
    /// `-Remove` alone takes `-DiscardWork`.
    #[test]
    fn a_linux_hosts_disks_have_their_own_limit_and_discard_work() {
        for (platform, name) in LINUX {
            let on = |rest: &[&str]| match linux_disk(platform, rest) {
                Parsed::Run(r) => {
                    assert_eq!(r.host_key(), Some(HostKey::new("xpired", platform)));
                    r.disk.expect("an action")
                }
                other => panic!("expected a request for {rest:?}, got {other:?}"),
            };
            let not = |rest: &[&str]| match linux_disk(platform, rest) {
                Parsed::Failure(m) => m,
                other => panic!("expected a failure for {rest:?}, got {other:?}"),
            };
            assert_eq!(on(&[]), DiskAction::List);
            for gib in [32, 512] {
                // A letter passes, since a disk that is there may have it (D219 N4).
                for (given, name) in [("d", "D"), (REPO, REPO)] {
                    let add = on(&["-Add", given, "-GiB", &gib.to_string()]);
                    assert_eq!(add, added(name, gib));
                }
            }
            assert_eq!(
                on(&["-Grow", "G", "-GiB", "512"]),
                DiskAction::Grow {
                    name: "G".to_string(),
                    gib: 512
                }
            );
            for given in ["31", "513"] {
                assert_eq!(
                    not(&["-Add", "D", "-GiB", given]),
                    format!(
                        "agentspace: -GiB MUST be from 32 to 512 for disk -Add, not '{given}'; both limits are agentspace's own."
                    )
                );
            }
            assert_eq!(
                not(&["-Grow", "D", "-GiB", "513"]),
                "agentspace: -GiB MUST be from 1 to 512 for disk -Grow, not '513'."
            );
            for (disk, given) in [("D", "d"), (REPO, REPO), ("data-2", "data-2")] {
                let confirm = format!("{name}:{disk}");
                for (more, discard_work) in [(&[][..], false), (&["-discardwork"], true)] {
                    let mut line = vec!["-Remove", given, "-Confirm", &confirm];
                    line.extend(more);
                    let name = disk.to_string();
                    assert_eq!(on(&line), DiskAction::Remove { name, discard_work });
                }
                // Of every other disk, and of this one in another case, it is no confirmation.
                for wrong in [
                    format!("{name}:{}", disk.to_lowercase() + "x"),
                    format!("{name}:{}", disk.to_lowercase()).to_uppercase(),
                    name.to_string(),
                ] {
                    assert_eq!(
                        not(&["-Remove", given, "-Confirm", &wrong]),
                        format!(
                            "agentspace: -Confirm '{wrong}' is not the disk's name, '{confirm}'; nothing was removed."
                        )
                    );
                }
            }
            let disk_name = format!("{name}:D");
            // Its checks are between checks 8 and 9.
            assert_eq!(
                not(&["-Confirm", "x", "-DiscardWork"]),
                DISK_CONFIRM_APPLIES
            );
            for line in [
                &["-DiscardWork"][..],
                &["-Add", "D", "-GiB", "64", "-DiscardWork"],
                &["-Grow", "D", "-GiB", "64", "-DiscardWork"],
            ] {
                assert_eq!(not(line), DISCARD_APPLIES);
            }
            assert_eq!(not(&["-Remove", "D", "-DiscardWork"]), DISK_NEEDS_CONFIRM);
            assert_eq!(
                not(&["-Remove", "D", "-DiscardWork", "-Confirm", "x"]),
                format!(
                    "agentspace: -Confirm 'x' is not the disk's name, '{disk_name}'; nothing was removed."
                )
            );
        }
        assert_eq!(disk_fails(&["-DiscardWork"]), DISCARD_APPLIES);
        for line in [
            &["-Remove", "D", "-DiscardWork"][..],
            &[
                "-DiscardWork",
                "-Remove",
                "D",
                "-Confirm",
                "xpired.windows-amd64:D",
            ],
        ] {
            assert_eq!(disk_fails(line), DISCARD_NOT_WINDOWS);
        }
        assert_eq!(
            disk_fails(&["-DiscardWork", "-DiscardWork"]),
            "agentspace: -DiscardWork is given more than once."
        );
    }

    /// D219 N1, N2: a Linux disk's name, and the letter a disk that is there may have.
    #[test]
    fn a_linux_disk_is_named_and_a_text_that_is_neither_a_name_nor_a_letter_is_refused() {
        const ADVICE: &str = "Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.";
        for (platform, _) in LINUX {
            let not = |rest: &[&str]| match linux_disk(platform, rest) {
                Parsed::Failure(m) => m,
                other => panic!("expected a failure for {rest:?}, got {other:?}"),
            };
            for name in ["-Add", "-Grow", "-Remove"] {
                for value in ["C", "H", "D:", "", "data", "Git-Repo", "git-repo\n", "a--b"] {
                    assert_eq!(
                        not(&[name, value, "-GiB", "64"]),
                        format!(
                            "agentspace: {name} MUST be a disk's name, not '{}': it MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more. {ADVICE}",
                            value.replace('\n', "?")
                        )
                    );
                }
            }
            // One that says nothing is refused for a disk that may be made, and not for one that is there.
            assert_eq!(
                not(&["-Add", "data-2", "-GiB", "64"]),
                format!(
                    "agentspace: -Add MUST be a disk's name, not 'data-2': it says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not. {ADVICE}"
                )
            );
            assert!(matches!(
                linux_disk(platform, &["-Grow", "data-2", "-GiB", "1"]),
                Parsed::Run(r) if r.disk == Some(DiskAction::Grow { name: "data-2".to_string(), gib: 1 })
            ));
        }
        // A name is not for Windows.
        assert_eq!(
            disk_fails(&["-Add", REPO, "-GiB", "64"]),
            "agentspace: -Add MUST be a disk's letter, D, E, F or G, not 'agentspace-git-repo'."
        );
    }

    #[test]
    fn fast_scratch_is_reserved_for_new_disks_only() {
        for (platform, _) in LINUX {
            for args in [
                ["-Add", "fast-scratch", "-GiB", "64"],
                ["-Rename", REPO, "-Name", "fast-scratch"],
            ] {
                assert!(matches!(linux_disk(platform, &args), Parsed::Failure(m)
                    if m.contains("reserved for --ephemeral-local-nvme")));
            }
            assert!(matches!(
                linux_disk(platform, &["-Rename", "fast-scratch", "-Name", REPO]),
                Parsed::Run(r) if matches!(r.disk, Some(DiskAction::Rename { .. }))
            ));
        }
    }

    /// D219 N5: `-Rename` and its `-Name`, a Linux host's alone.
    #[test]
    fn a_rename_takes_a_disk_that_is_there_and_a_new_disks_name() {
        for (platform, host) in LINUX {
            let line = |rest: &[&str]| linux_disk(platform, rest);
            for (old, held) in [
                ("d", "D"),
                ("G", "G"),
                ("photo-raw", "photo-raw"),
                // One that says nothing may be there, and this is how it gets a better one.
                ("data-2", "data-2"),
            ] {
                let wanted = DiskAction::Rename {
                    name: held.to_string(),
                    to: REPO.to_string(),
                };
                for rest in [
                    ["-Rename", old, "-Name", REPO],
                    ["-name", REPO, "-RENAME", old],
                ] {
                    assert!(
                        matches!(line(&rest), Parsed::Run(r) if r.disk.as_ref() == Some(&wanted)
                            && r.host_key() == Some(HostKey::new("xpired", platform))),
                        "{rest:?}"
                    );
                }
            }
            let not = |rest: &[&str]| match line(rest) {
                Parsed::Failure(m) => m,
                other => panic!("expected a failure for {rest:?}, got {other:?}"),
            };
            const FORM: &str = "it MUST be 3 to 40 lower-case letters, digits and single hyphens, of two words or more";
            const NOTHING: &str = "it says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not";
            for (rest, message) in [
                // Check 4 and what follows it, before either value is looked at.
                (
                    &["-Rename", "C", "-Add", "C"][..],
                    "agentspace: disk takes one of -Add, -Grow, -Rename and -Remove.",
                ),
                (&["-Rename", "D", "-Remove", "E", "-Name", "x"], DISK_ONE_OF),
                (&["-Name", "C"], NAME_APPLIES),
                (&["-Add", "C", "-Name", REPO], NAME_APPLIES),
                (&["-Grow", "D", "-Name", REPO], NAME_APPLIES),
                (&["-Remove", "D", "-Name", REPO], NAME_APPLIES),
                (
                    &["-Rename", "C"],
                    "agentspace: disk -Rename needs -Name <new name>.",
                ),
                (
                    &["-Rename", REPO, "-Name", REPO],
                    "agentspace: Disk agentspace-git-repo already has that name, so nothing was changed.",
                ),
                (
                    &["-Rename", "D", "-Name", REPO, "-GiB", "64"],
                    DISK_GIB_APPLIES,
                ),
                (
                    &["-Rename", "D", "-Name", REPO, "-Confirm", "x"],
                    DISK_CONFIRM_APPLIES,
                ),
                (
                    &["-Rename", "D", "-Name", REPO, "-DiscardWork"],
                    DISCARD_APPLIES,
                ),
                (&["-Rename"], "agentspace: -Rename needs a value."),
                (
                    &["-Rename", "D", "-Name"],
                    "agentspace: -Name needs a value.",
                ),
                (
                    &["-Name", REPO, "-Name", REPO],
                    "agentspace: -Name is given more than once.",
                ),
                (
                    &["-Rename", "D", "-Rename", "E"],
                    "agentspace: -Rename is given more than once.",
                ),
            ] {
                assert_eq!(not(rest), message, "{host}: {rest:?}");
            }
            // The old name is checked before the new one, and by its form alone.
            for (rest, param, given, why) in [
                (["C", "x"], "-Rename", "C", FORM),
                ([REPO, "d"], "-Name", "d", FORM),
                (["D", "E"], "-Name", "E", FORM),
                (["D", "Git-Repo"], "-Name", "Git-Repo", FORM),
                (["D", "a-b\n"], "-Name", "a-b?", FORM),
                (["D", "data-2"], "-Name", "data-2", NOTHING),
                (["data-2", "data-2"], "-Name", "data-2", NOTHING),
            ] {
                assert_eq!(
                    not(&["-Rename", rest[0], "-Name", rest[1]]),
                    format!(
                        "agentspace: {param} MUST be a disk's name, not '{given}': {why}. {DISK_NAME_ADVICE}"
                    )
                );
            }
        }
        // Windows' disks have letters, whatever the values are.
        for rest in [
            &["-Rename", "D", "-Name", REPO][..],
            &["-Rename", "D"],
            &["-Rename", REPO, "-Name", "x"],
        ] {
            assert_eq!(
                disk_fails(rest),
                "agentspace: -Rename is not for a windows/amd64 host, whose disks have letters."
            );
        }
        assert_eq!(disk_fails(&["-Name", REPO]), NAME_APPLIES);
        // With every other command each is refused right after -DiscardWork, and in that order.
        for command in Command::ALL.iter().filter(|c| **c != Command::Disk) {
            let name = command.name();
            for (rest, param) in [
                (&["-Name", "x", "-Rename", "D", "-Join"][..], "-Rename"),
                (&["-Join", "-Name", "x"], "-Name"),
                (&["-Rename", "D", "-DiscardWork"], "-DiscardWork"),
            ] {
                assert_eq!(
                    fails(&[&[name], rest].concat()),
                    format!("agentspace: {param} does not apply to {name}.")
                );
            }
        }
    }

    const NO_IOPS: &str = "agentspace: A disk has a size alone, so leave -Iops out.";
    const NO_MBPS: &str = "agentspace: A disk has a size alone, so leave -Mbps out.";

    /// D230 X3, D234 P4: in any case, with any value or none, and in each of `disk`'s forms.
    #[test]
    fn a_disks_speed_is_refused_in_each_form_of_disk() {
        for (platform, name) in [("linux/arm64", REPO), ("windows/amd64", "D")] {
            for form in [
                &["-Add", name, "-GiB", "64"][..],
                &["-Grow", name, "-GiB", "64"],
                &["-Rename", name, "-Name", REPO],
                &["-Remove", name, "-Confirm", "x"],
                &[],
            ] {
                for (param, message) in [("-Iops", NO_IOPS), ("-Mbps", NO_MBPS)] {
                    for given in [
                        param.to_string(),
                        param.to_uppercase(),
                        param.to_lowercase(),
                    ] {
                        for value in [&["3000"][..], &["fast"], &["-1"], &[""], &[]] {
                            let line = [form, &[given.as_str()], value].concat();
                            assert_eq!(
                                linux_disk(platform, &line),
                                Parsed::Failure(message.to_string()),
                                "{line:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Where the line's reader meets it: before what is after it on the line and every check of the whole
    /// line, and after what is before it.
    #[test]
    fn a_disks_speed_is_refused_where_it_stands_on_any_line() {
        for command in Command::ALL {
            let name = command.name();
            for (line, message) in [
                (&[name, "-Iops", "1"][..], NO_IOPS),
                (&[name, "-Mbps"], NO_MBPS),
                (&["-mbps", "1", name], NO_MBPS),
                (&[name, "-Mbps", "1", "-Iops", "1"], NO_MBPS),
                (&[name, "-Iops", "1", "-Iops", "2"], NO_IOPS),
                (&[name, "-Iops", "1", "-Foo"], NO_IOPS),
                (&[name, "-Quiet", "-Iops", "1", "-Quiet"], NO_IOPS),
                (
                    &[name, "-Foo", "-Iops", "1"],
                    "agentspace: Unknown parameter '-Foo'.",
                ),
                (
                    &[name, "-Quiet", "-Quiet", "-Iops", "1"],
                    "agentspace: -Quiet is given more than once.",
                ),
                (
                    &[name, "-GiB", "x", "-Iops", "1"],
                    "agentspace: -GiB MUST be a whole number, not 'x'.",
                ),
            ] {
                assert_eq!(fails(line), message, "{line:?}");
            }
        }
        // With no command at all.
        assert_eq!(fails(&["-Iops", "1"]), NO_IOPS);
        // A secret on the line is refused first.
        assert_eq!(
            fails(&["disk", "-Iops", "github_pat_x"]),
            TOKEN_ON_LINE.to_string()
        );
    }

    /// Help wins over it, and passes over its value to find the command.
    #[test]
    fn help_wins_over_a_disks_speed_and_takes_its_value_for_no_command() {
        for (line, level) in [
            (
                &["-Iops", "up", "-Mbps", "down", "disk", "-h"][..],
                HelpLevel::Command(Command::Disk),
            ),
            (
                &["disk", "-Add", "D", "-Iops", "1", "--help"],
                HelpLevel::Command(Command::Disk),
            ),
            (&["up", "-Mbps", "-h"], HelpLevel::Command(Command::Up)),
            (&["-Iops", "disk", "-h"], HelpLevel::Top),
        ] {
            assert_eq!(p(line), Parsed::Help(level), "{line:?}");
        }
    }

    #[test]
    fn discard_work_is_disks_alone_and_is_checked_right_after_grow() {
        for command in Command::ALL.iter().filter(|c| **c != Command::Disk) {
            assert_eq!(
                fails(&[command.name(), "-DiscardWork", "-Join"]),
                format!(
                    "agentspace: -DiscardWork does not apply to {}.",
                    command.name()
                )
            );
            assert_eq!(
                fails(&[command.name(), "-DiscardWork", "-Grow", "D"]),
                format!("agentspace: -Grow does not apply to {}.", command.name())
            );
        }
    }

    #[test]
    fn add_and_grow_are_disks_alone() {
        for (line, message) in [
            (
                &["up", "-Host", "x", "-Add", "D"][..],
                "agentspace: -Add does not apply to up.",
            ),
            (
                &["grow", "-Host", "x", "-Grow", "D"],
                "agentspace: -Grow does not apply to grow.",
            ),
            (
                &["region", "-Add", "D"],
                "agentspace: -Add does not apply to region.",
            ),
            (
                &["github-token", "-Project", "x", "-Grow", "D"],
                "agentspace: -Grow does not apply to github-token.",
            ),
        ] {
            assert_eq!(fails(line), message);
        }
        assert_eq!(
            fails(&["status", "-Host", "x", "-Confirm", "x"]),
            CONFIRM_APPLIES
        );
    }

    /// D215 U1: `-Check` is `aws-roles`' alone, and its check comes right after `-Join`'s.
    #[test]
    fn aws_roles_takes_check_or_remove_confirm_and_quiet_alone() {
        for (line, check, remove, quiet) in [
            (&["aws-roles"][..], false, false, false),
            (&["AWS-Roles", "-check", "-Quiet"], true, false, true),
            (&["-Remove", "aws-roles"], false, true, false),
        ] {
            let r = run(line);
            assert_eq!(r.command, Command::AwsRoles);
            assert_eq!((r.check, r.remove, r.quiet), (check, remove, quiet));
            assert_eq!((r.host, r.all, r.disk), (None, false, None));
        }
        assert_eq!(
            fails(&["aws-roles", "-Remove", "-Check"]),
            "agentspace: -Check and -Remove cannot be given together."
        );
        // D215 U2: the go-ahead given in words, compared byte for byte.
        for (line, remove) in [
            (&["aws-roles", "-Confirm", "agentspace-stacks"][..], false),
            (
                &["-confirm", "agentspace-stacks", "aws-roles", "-Remove"],
                true,
            ),
        ] {
            let r = run(line);
            assert_eq!((r.check, r.remove), (false, remove));
            assert_eq!(r.confirm.as_deref(), Some("agentspace-stacks"));
        }
        assert_eq!(run(&["aws-roles"]).confirm, None);
        for given in [
            "x",
            "",
            "Agentspace-Stacks",
            "agentspace-stacks ",
            "agentspace-run-command",
            "yes",
            "-Remove",
        ] {
            for line in [&["aws-roles"][..], &["aws-roles", "-Remove"]] {
                assert_eq!(
                    fails(&[line, &["-Confirm", given]].concat()),
                    format!(
                        "agentspace: -Confirm '{given}' is not 'agentspace-stacks'; nothing was changed."
                    )
                );
            }
        }
        assert_eq!(
            fails(&["aws-roles", "-Check", "-Confirm", "agentspace-stacks"]),
            "agentspace: -Check and -Confirm cannot be given together."
        );
        assert_eq!(
            fails(&["aws-roles", "-Confirm"]),
            fails(&["retire", "-Confirm"])
        );
        assert_eq!(
            fails(&["aws-roles", "-Check", "-CHECK"]),
            "agentspace: -Check is given more than once."
        );
        assert_eq!(
            fails(&["aws-roles", "-Remove", "D"]),
            "agentspace: Unexpected argument 'D'."
        );
        for command in Command::ALL.iter().filter(|c| **c != Command::AwsRoles) {
            let does_not =
                |name: &str| format!("agentspace: {name} does not apply to {}.", command.name());
            assert_eq!(fails(&[command.name(), "-Check"]), does_not("-Check"));
            let first = if *command == Command::Desktop {
                "-Check"
            } else {
                "-Join"
            };
            assert_eq!(fails(&[command.name(), "-Check", "-Join"]), does_not(first));
        }
        for (given, name) in [
            (&["-Host", "x"][..], "-Host"),
            (&["-Platform", "linux/arm64"], "-Platform"),
            (&["-All"], "-All"),
            (&["-GiB", "7"], "-GiB"),
            (&["-Alias", "x"], "-Alias"),
            (&["-InstanceType", "m9g.large"], "-InstanceType"),
            (&["-Unleased"], "-Unleased"),
            (&["-Project", "x"], "-Project"),
            (&["-Set", "us-east-1"], "-Set"),
            (&["-Region", "us-east-1"], "-Region"),
            (&["-Add", "D"], "-Add"),
            (&["-Grow", "D"], "-Grow"),
            (&["-DiscardWork"], "-DiscardWork"),
            (&["-Join"], "-Join"),
            // The table's order, and before the two of its own.
            (&["-Unleased", "-Remove", "-All", "-Host", "x"], "-Host"),
        ] {
            assert_eq!(
                fails(&[&["aws-roles", "-Check"][..], given].concat()),
                format!("agentspace: {name} does not apply to aws-roles.")
            );
        }
    }

    /// D206 V4; #0552, C1: `desktop` names a Windows host with or without `-Platform`, and refuses
    /// every other platform in its own words, after the checks that were there before it.
    #[test]
    fn desktop_means_the_windows_host_and_refuses_any_other_platform() {
        for line in [
            &["desktop", "-Host", "Xpired"][..],
            &["DESKTOP", "-Platform", "Windows/x86_64", "-Host", "xpired"],
        ] {
            let r = run(line);
            assert_eq!(r.command, Command::Desktop);
            assert_eq!(r.host_key(), Some(HostKey::new("xpired", "windows/amd64")));
            assert!(!r.quiet);
        }
        assert!(run(&["desktop", "-Host", "x", "-Quiet"]).quiet);
        // `-Join` is a switch, and `desktop`'s alone (D208 S4).
        assert!(!run(&["desktop", "-Host", "x"]).join);
        let joining = run(&["desktop", "-join", "-Host", "x", "-Quiet"]);
        assert!(joining.join && joining.quiet && joining.host.as_deref() == Some("x"));
        assert_eq!(
            fails(&["desktop", "-Join", "-Host", "x", "-JOIN"]),
            "agentspace: -Join is given more than once."
        );
        for command in Command::ALL.iter().filter(|c| **c != Command::Desktop) {
            assert_eq!(
                fails(&[command.name(), "-Join"]),
                format!("agentspace: -Join does not apply to {}.", command.name())
            );
        }
        for other in ["linux/arm64", "linux/amd64"] {
            assert_eq!(
                fails(&["desktop", "-Host", "x", "-Platform", other]),
                "agentspace: desktop is for a windows/amd64 host alone."
            );
        }
        for (line, message) in [
            (
                &["desktop"][..],
                "agentspace: desktop needs -Host <project>.",
            ),
            (
                &["desktop", "-Platform", "linux/arm64"],
                PLATFORM_NEEDS_HOST,
            ),
            (&["desktop", "-All"], ALL_APPLIES),
            (&["desktop", "-Host", "x", "-Alias", "y"], ALIAS_APPLIES),
            (
                &["desktop", "-Host", "x", "-InstanceType", "m8a.large"],
                INSTANCE_TYPE_APPLIES,
            ),
            (&["desktop", "-Host", "x", "-Confirm", "x"], CONFIRM_APPLIES),
            (&["desktop", "-Host", "x", "-Unleased"], UNLEASED_APPLIES),
            (
                &["desktop", "-Host", "x", "-Remove"],
                "agentspace: -Remove does not apply to desktop.",
            ),
        ] {
            assert_eq!(fails(line), message, "{line:?}");
        }
        // No other command's default moved.
        assert_eq!(run(&["status", "-Host", "x"]).platform, LINUX_ARM64);
    }
}
