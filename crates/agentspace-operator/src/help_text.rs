//! The help texts, byte for byte from docs/operator.md (Command line; each command's "Help" block).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Each text MUST equal its block in docs/operator.md, with a line feed after every line, the last
//! included and no carriage return (gap FA-13). A change to either MUST change both.

use std::sync::LazyLock;

pub(crate) const TOP: &str = r"Usage: agentspace-operator <command> [-Host <project> | -All] [-Platform <os/arch>] [-GiB <n>] [-Alias <alias>] [-InstanceType <type>] [-Confirm <host name>] [-Unleased] [-Project <project>] [-Remove] [-Set <region>] [-Region <region>] [-Add <disk>] [-Grow <disk>] [-Rename <disk>] [-Name <new name>] [-DiscardWork] [-End | -PutAway | -BringBack] [-DryRun] [-Join] [-Check] [-Quiet] [--help]

Manages agentspace's hosts from the laptop: each host's stack, its power, its
system files and toolchain, the SSH CA they trust, the localswim Bot token
and each project's GitHub token they use, the region and network new hosts are
made in, and the disks a project adds to each host. A project can have
several hosts on one platform. Every command but ca, guard, github-token, region,
network, shared, tailscale-client and aws-roles names its host with -Host, or
every host with -All.

Commands:
  deploy     Create or update a host's stack, then run sync
  up         Start a host if needed, wait until it has patched, push the
             Bot token
  sync       Check the CA, install a host's system files, CLAUDE.md and the
             localswim CLI, and push the Bot token
  bootstrap  Install the agent toolchain on a host; safe to run again
  provision  Make a project's host: deploy, start, sync and bootstrap it
  ca         Create the agentspace SSH CA once; later, check it and print it
  down       Stop a host
  status     Show a host's state, type, disk and Session Manager reachability
  grow       Grow a host's disk by -GiB (default 2), and its filesystem with it
  guard      Stop every running host no live lease explains, after a
             15-minute grace, and send each running host its lease horizon
  retire     Destroy a host for good: its stack, its disk, its record and
             its laptop files
  github-token
             Store a project's GitHub token on this laptop, encrypted, read
             from stdin; or remove it
  region     Show the current region and the regions with a network, or
             set the current region
  network    Make agentspace's network in a region that has none
  shared     Make what the new hosts of a region share: roles, instance
             profiles and a security group; or bring it up to date
  disk       List, add, grow, rename or remove the disks a project adds to
             its host
  boot-disk  Put away a stopped host's boot disk or bring it back
  desktop    Open the desktop of a project's Windows GPU host in Amazon
             DCV's viewer
  tailscale-client
             Store the Tailscale client that lets a new Windows GPU host
             join your Tailscale network, encrypted, read from stdin; or
             remove it
  aws-roles  Make agentspace's two AWS roles and their profiles in your AWS
             settings, after a yes; check them; or remove them

Parameters:
  -Host <project>.<hostname>
                   Select one host. With just <project>, select the
                   platform's default host even if others exist
  -Platform <os/arch>
                   With -Host: that host's platform, linux/arm64 (default),
                   linux/amd64 or windows/amd64, the one desktop is for and
                   means without it; disk has no default; ca, guard and -All
                   take none
  -All             For status, down and sync: every host, one at a time
  -GiB <n>         For grow: the GiB to add (default 2); for disk -Add: the
                   disk's size; for disk -Grow: the GiB to add
  -Alias <alias>   For up: the SSH host alias the token push uses
                   (default: the host's own)
  -InstanceType <type>
                   For deploy: the instance type to give the host
  -Confirm <host name>
                   For retire: the host's name, typed out; for disk
                   -Remove: <host name>:<disk>; for aws-roles:
                   agentspace-stacks
  -Unleased        For down: stop the host only if it has no live lease
                   and no run is making it
  -Project <project>
                   For github-token: the project whose GitHub token to store
                   or remove
  -Remove          For github-token: remove the project's token; for
                   tailscale-client: remove the client; for aws-roles:
                   remove the profiles, then the roles
  -Remove <disk>   For disk: the disk to remove, with everything on it
  -Set <region>    For region: the region new hosts are made in
  -Region <region> For network and shared: the region to make them in
  -Add <disk>      For disk: the disk to make or raise, by its name on Linux
                   and its letter, D, E, F or G, on Windows
  -Grow <disk>     For disk: the disk to grow
  -Rename <disk>   For disk on a Linux host: the disk to give another name
  -Name <new name> For disk -Rename: the disk's new name
  -DiscardWork     For disk -Remove on a Linux host: look for no unsaved work
  -End             For disk: apply the terms of the host's last lease hold
  -PutAway         For boot-disk, take one step to save the disk as a snapshot
  -BringBack       For boot-disk, return the disk to the same machine
  -DryRun          For disk -End and boot-disk, report without making changes
  -Join            For desktop: let the host join Tailscale first
  -Check           For aws-roles: change nothing, and say what differs
  -Quiet           Print no progress or warnings; failures, status and
                   disk's list, dry runs and boot-disk's result still print
  -h, --help       Print this help, or a command's, and exit

The operator's own messages go to stderr; deploy, sync, bootstrap, provision,
grow, network, shared and disk pass other programs' output through. up writes
nothing to stdout, so it is safe in an SSH ProxyCommand. github-token and
tailscale-client print their link and their result to stdout. A GitHub token
or a Tailscale secret on the command line is refused, by every command.

Exit codes:
  0  Success
  1  Failure or usage error; the message on stderr says which
";

/// `deploy`'s help. A new host is made in the current region, which is
/// [`DEFAULT_REGION`](agentspace_operator_api::DEFAULT_REGION) unless `region -Set` chose another
/// (D183 R7, Z1 to Z3). That literal is the one region literal in product code, so the text is put
/// together once, at its first use (D183 R2); it reads no file.
pub(crate) static DEPLOY: LazyLock<String> = LazyLock::new(|| {
    let default = agentspace_operator_api::DEFAULT_REGION;
    [
        r"Usage: agentspace-operator deploy -Host <project> [-Platform <os/arch>] [-InstanceType <type>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Creates or updates a host's CloudFormation stack in the host's region from its
template, records the host's instance type in ~/.agentspace/hosts.json, then
runs sync. It deploys the stack of -Host's project's host: when there is
none, it creates it in the current region (region shows it; ",
        default,
        r" unless
region -Set chose another), in the zone with the fewest agentspace hosts that
offers the platform's whole size ladder, with that region's network's subnet
and VPC, or, with no network listed for ",
        default,
        r", the SubnetId and VpcId in
~/.agentspace/stack-parameters.json, whose InstanceType is ignored, your
~/.ssh/id_ed25519.pub and the SSH CA's public key; when there is one, it
keeps every parameter but -InstanceType's as it was.

  -Host <project>       The project whose host to deploy; required.
  -Platform <os/arch>   With -Host: the host's platform (default:
                        linux/arm64). A new linux/amd64 host gets the
                        current Ubuntu 26.04 amd64 image, and keeps it.
  -InstanceType <type>  The instance type to give the host, such as
                        m9g.2xlarge. Without it, a host keeps its
                        type, and a new host gets m9g.xlarge, m8a.xlarge
                        on linux/amd64, or m8a.4xlarge on windows/amd64.
                        On windows/amd64 it takes agentspace's own types
                        alone, each with at least 32 GiB of memory.

Never change the template's ImageId on a live stack: it replaces the instance
and its disk.

Exit codes: 0 success, 1 failure.
",
    ]
    .concat()
});

pub(crate) const UP: &str = r"Usage: agentspace-operator up -Host <project> [-Platform <os/arch>] [-Alias <alias>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Starts a host if it is stopped, waits until its boot-time patch run has
finished, and sends the localswim Bot token and the laptop's time zone if
either has changed since the last confirmed send.

  -Host <project>  The project whose host to start; required.
  -Platform <os/arch>
                   With -Host: that host's platform (default: linux/arm64).
  -Alias <alias>   The SSH host alias the token push connects with
                   (default: agentspace-host.<host name>, including
                   .<os>-<arch>.<hostname> for a named host). Letters,
                   digits, '.', '_' and '-', not starting with '-'.

Writes nothing to stdout, so it is safe inside an SSH ProxyCommand.
A failed token push warns and still exits 0.

Exit codes: 0 the host is ready, 1 failure.
";

pub(crate) const SYNC: &str = r"Usage: agentspace-operator sync (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Checks the agentspace SSH CA, then installs box/system and the CA's public
key on a host, waits until the host has finished this boot's patch run,
copies ~/.claude/CLAUDE.md there, builds the localswim CLI for the host's
platform from C:\Projects\localswim and installs it, and sends the localswim
Bot token and the laptop's time zone. Starts the host first if it is
stopped. It needs -Host or -All; -Platform picks the host's platform
(default: linux/arm64); -All syncs every ready host, one at a time.

Fails before touching a host if the CA is missing, half-made, mismatched or
readable by anyone else.

Exit codes: 0 success, 1 failure.
";

pub(crate) const BOOTSTRAP: &str = r"Usage: agentspace-operator bootstrap -Host <project> [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Runs the agent toolchain's bootstrap on a host as its login user: gh, Node
through fnm, Claude Code, Codex, uv, build-essential, and Rust through
rustup. Starts the host first if it is stopped. Safe to run again. It needs
-Host; -Platform picks the host's platform (default: linux/arm64).

Exit codes: 0 success, 1 failure.
";

pub(crate) const PROVISION: &str = r"Usage: agentspace-operator provision -Host <project> [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Makes a project's host, or makes it again: deploys its stack, starts it and
waits, runs sync and bootstrap, records it ready in ~/.agentspace/hosts.json,
and places this host's pending leases. Its deploy gives the host the
instance type the largest of those leases needs, unless a ready lease holds
the host. -Platform picks the host's platform (default: linux/arm64). A
project's host on a platform is made only if ~/.agentspace/projects.json
approves that platform for it. One run per host at a time; each run logs to
provision.log in the host's folder under ~/.agentspace/hosts.

Lease commands start a run on their own when a lease needs a host; you can
also run it yourself. When the run has ended, good or bad, and no lease on
this host is live, it stops the host.

Exit codes: 0 the host is ready, 1 failure.
";

pub(crate) const CA: &str = r#"Usage: agentspace-operator ca [-Quiet]

Creates the agentspace SSH CA (ed25519, no passphrase) in
%USERPROFILE%\.agentspace\ca the first time, locked to the current user.
Later runs change nothing: they check the key pair and its access rules, and
print its paths and fingerprint.

A half-made, mismatched or loosened CA fails with what is wrong. ca never
repairs or overwrites a CA. Run it without "Run as administrator".

Exit codes: 0 the CA exists and is sound, 1 failure.
"#;

pub(crate) const DOWN: &str = r"Usage: agentspace-operator down (-Host <project> [-Unleased] | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Stops a host, or with -All every host. Does not wait for it to stop. Open
sessions on it end. A connection starts it again only while a lease on that
host is live. The up command starts it without one. It needs -Host or
-All; -Platform picks the host's platform (default: linux/arm64).

With -Unleased, which needs -Host and never -All, it stops the host only when
no live lease on that host exists and no provisioning run or deploy
holds the host; otherwise it stops nothing, exits 0 and says why on stderr,
-Quiet or not. It writes no alias and signs no certificate. A lease's last
release asks for this stop.

Exit codes: 0 the stop was requested, or none was needed; 1 failure.
";

pub(crate) const STATUS: &str = r"Usage: agentspace-operator status (-Host <project> | -All) [-Platform <os/arch>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Shows the hostname, when a ready lease last used the host if the lease
file can be read, the instance ID, state, type, root disk and volume, and
whether Session Manager can reach it. With -All, each host's report starts
with its full name and ends with its count of live leases and any guard stop.
Never starts a host. Prints to stderr. It needs -Host or -All; -Platform
picks the host's platform (default: linux/arm64).

With -Host, it signs a fresh one-hour certificate for ssh to
agentspace-host.<host name>. For a named host the full name is
<project>.<os>-<arch>.<hostname>. The guard stops an unleased host.

Exit codes: 0 success, 1 failure.
";

pub(crate) const GROW: &str = r"Usage: agentspace-operator grow -Host <project> [-Platform <os/arch>] [-GiB <n>] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Grows a host's root volume by -GiB, a whole number of 1 or more (default 2),
and, if the host is running, its filesystem online; a stopped host grows its
filesystem at next boot. EBS volumes never shrink, and AWS allows four
changes of one in 24 hours, each once the one before has completed. It needs
-Host; -Platform picks the host's platform (default: linux/arm64).

Exit codes: 0 success, 1 failure.
";

pub(crate) const GUARD: &str = r"Usage: agentspace-operator guard [-Quiet]

Stops every running host that no live lease explains, once 15 minutes have
passed since the later of its start and its project's last lease end, and
sends every running host its lease horizon, the end of its project's leases
on its platform. Leaves a host whose provisioning run is working on it. Acts
on every host in ~/.agentspace/hosts.json, and takes no -Host or -All. Logs
each stop, each unexplained host and each failure to ~/.agentspace/guard.log.

The keeper runs it every 5 minutes; you can also run it yourself. A guard
that finds another one running exits at once.

Exit codes: 0 success, or another guard is running; 1 failure.
";

pub(crate) const RETIRE: &str = r"Usage: agentspace-operator retire -Host <project> [-Platform <os/arch>] -Confirm <host name> [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Destroys a host for good: deletes its CloudFormation stack in the host's
region, which deletes the host's instance and its root volume, waits for the
delete to end, then removes the host's record from ~/.agentspace/hosts.json,
its folder in ~/.agentspace/hosts, its SSH alias and its host key. The root
volume, and everything on it, is gone for good. The next lease for that name
makes a new host.

  -Host <project>       The project whose host to retire.
  -Platform <os/arch>   The host's platform (default: linux/arm64).
  -Confirm <host name>  For a named host, <project>.<os>-<arch>.<hostname>.
                        For the original host, <project> on linux/arm64 or
                        <project>.<os>-<arch> on any other platform.

Refuses, before any AWS call, a host with a live lease,
and a host that a provisioning run or a deploy is working
on. It then reads the host's volumes and kept snapshots before its first
change. It refuses a host that still has a disk or whose disks cannot be
read. Use disk -Remove to remove one. A host with no record has
nothing to retire. Run it again to finish a retire that stopped part way.

Exit codes: 0 retired, or nothing to retire; 1 failure.
";

pub(crate) const GITHUB_TOKEN: &str = r#"Usage: agentspace-operator github-token -Project <project> [-Remove] [-Quiet]

Stores the GitHub token of a project's hosts on this laptop, in
%USERPROFILE%\.agentspace\github\<project>.json, encrypted with DPAPI for this
Windows user alone. The project's entry in projects.json MUST name its
repository first, as "repository": "<owner>/<name>". It prints a link that
fills in GitHub's form for a fine-grained token for that repository, then
reads the token from stdin, one line, never from the command line. The token
push carries it to the project's hosts.

  -Project <project>  The project whose token to store or remove.
  -Remove             Delete the project's stored token instead; nothing is
                      read from stdin and projects.json is not read.
  -Quiet              Print nothing to stdout, the link included; failures
                      still print.

Refuses a token that does not start with github_pat_, and a token given on
the command line, by every command. The token is never printed.

Exit codes: 0 stored or removed, or nothing to remove; 1 failure.
"#;

pub(crate) const REGION: &str = r"Usage: agentspace-operator region [-Set <region>] [-Quiet]

Shows the current region, the one a new host's stack is made in, and each
region that has a network in %USERPROFILE%\.agentspace\regions.json, by its
zones' names. With -Set, makes another region the current one. A host keeps
the region it was made in: a project's host moves to the current region only
when it is retired and made again. No VPC or subnet ID is ever printed.

  -Set <region>  The region to make current, such as us-east-1. A region
                 with no network needs network -Region <region> first.
  -Quiet         Print nothing after -Set; the listing and failures still
                 print.

Makes no AWS call and changes no host.

Exit codes: 0 success; 1 failure.
";

pub(crate) const NETWORK: &str = r"Usage: agentspace-operator network -Region <region> [-Quiet]

Makes agentspace's network in a region that has none: deploys the
CloudFormation stack agentspace-network in <region>, with one VPC, an
internet gateway and one public subnet in each of the region's available
zones, then records the VPC and each zone's subnet in
%USERPROFILE%\.agentspace\regions.json. It does not change the current
region; region -Set does.

  -Region <region>  The region to make the network in, such as us-east-1.
  -Quiet            Print no progress; the deploy's own output and failures
                    still print.

Refuses, before any AWS call, a region that already has a network in
regions.json, and before the deploy a region with no available zone or with
more than six. No VPC or subnet ID is ever printed.

Exit codes: 0 success; 1 failure.
";

pub(crate) const SHARED: &str = r"Usage: agentspace-operator shared -Region <region> [-Quiet]

Makes what every new host of <region> shares, or brings it up to date: the
CloudFormation stack agentspace-shared, with an IAM role and an instance
profile for Linux hosts, the same for Windows hosts, and one security group
with no inbound rule. A new host's stack is then given them and makes its
machine and its alarm alone, about 2 minutes sooner. A host that has its own
role keeps it, and no host is changed or restarted. Safe to run again.

  -Region <region>  The region to make them in, such as us-east-2.
  -Quiet            Print no progress; the deploy's own output and failures
                    still print.

A region with no network is refused; network makes one. Without
agentspace-shared a new host gets a role and a security group of its own.
No VPC, security group or role is ever named in its own lines.

Exit codes: 0 success; 1 failure.
";

pub(crate) const DISK: &str = r"Usage: agentspace-operator disk -Host <project> -Platform <os/arch> [-Add <disk> -GiB <n> | -Grow <disk> -GiB <n> | -Rename <disk> -Name <new name> | -Remove <disk> -Confirm <host name>:<disk> [-DiscardWork] | -End [-DryRun]] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Lists, adds, grows, renames or removes the disks a project adds to its host,
up to four. Each has its own encrypted gp3 volume. A disk put away between
leases is a snapshot. With no action this lists both kinds of disk.

<disk> is a disk's name on Linux, where the disk is at /data/<name>, and its
letter on Windows, D, E, F or G, which is the drive's. A name is 3 to 40
lower-case letters, digits and single hyphens, of two words or more, and says
what is on the disk, such as agentspace-git-repo, or which ticket it is for,
such as 9876-scratch-storage. A Linux disk that was made with a letter keeps
it, at /data/<letter> in lower case, until -Rename gives it a name, and no
new one gets a letter.

  -Host <project>   The project whose host it is; required.
  -Platform <os/arch>
                    The host's platform, linux/arm64, linux/amd64 or
                    windows/amd64; required.
  -Add <disk>       Make a disk of -GiB GiB and give it its place on the
                    host. One that is there already is raised to the size
                    asked, and is never shrunk, slowed or formatted anew.
                    Run it again to finish an add that stopped part way.
  -Grow <disk>      Add -GiB GiB to the disk, and to its file system.
  -Rename <disk>    Give a Linux host's disk the name -Name says, and move it
                    to /data/<new name>, with everything on it. Refused while
                    anything uses the disk. Run it again to finish one that
                    stopped part way. What names the old place MUST be
                    changed by hand.
  -Name <new name>  For -Rename: the disk's new name.
  -Remove <disk>    Delete the disk and everything on it, for good. A Linux
                    host first looks for work in git that is only there, and
                    refuses when it finds any.
  -DiscardWork      Skip the check for work on Linux. Required to remove
                    a Linux disk with a kept snapshot.
  -End              Apply the terms of the host's last lease hold.
  -DryRun           With -End, report what would happen without changes.
  -GiB <n>          For -Add, the disk's size, 32 to 512 on Linux and 32 to
                    16384 on Windows; for -Grow, the GiB to add.
  -Confirm <host name>:<disk>
                    For -Remove: the host's name and the disk, typed out,
                    such as orchard.linux-arm64.build:build-cache for a
                    named host or orchard.windows-amd64:D for the original
                    Windows host.
  -Quiet            Print no progress. The list, dry run and failures still print.

-Add, -Grow and -Rename of a volume need the host running. So does -Remove
on Linux without -DiscardWork. To remove a disk with a kept snapshot, the
host MUST be stopped or gone. To rename it, its volume MUST also be gone.
All but the list refuse a host that a provisioning run, a deploy or
another disk command is working on. AWS allows four changes of a disk in 24
hours, each only once the one before is completed, which can take hours. A
disk that holds anything is never formatted. retire refuses a host that still
has a disk.

Exit codes: 0 success, or no disk to remove; 1 failure.
";

pub(crate) const BOOT_DISK: &str = r"Usage: agentspace-operator boot-disk -Host <host> [-Platform <os/arch>] -PutAway | -BringBack [-DryRun] [-Quiet]

Puts a stopped host's boot disk away as a snapshot or brings it back to
the same machine. Neither action starts the host. Choose exactly one.

  -Host <host>     Select <project>.<hostname> or just <project> for the
                   original host on that platform.
  -Platform <os/arch>
                   linux/arm64 (default), linux/amd64 or windows/amd64.
  -PutAway         Take one step now, even before the host has been off for
                   a day. A live lease prevents this. The result says which
                   step ran or why it waits. Repeat to continue.
  -BringBack       Reattach the boot disk or restore it from its snapshot.
  -DryRun          Report what would happen without changing anything.
  -Quiet           Suppress progress and warnings. The result still prints.

Exit codes: 0 done, nothing to do or waiting. 1 refusal or failure.
";

pub(crate) const DESKTOP: &str = r"Usage: agentspace-operator desktop -Host <project> [-Platform windows/amd64] [-Join] [-Quiet]

Use -Host <project>.<hostname> for a named host. The project alone selects
the original host on that platform.

Opens the desktop of a project's Windows GPU host in Amazon DCV's viewer on
this laptop: over Tailscale when the host has joined it, and through an ssh
tunnel, which is slower, when it has not. The viewer must be installed here.

  -Host <project>  The project whose host's desktop to open; required.
  -Platform <os/arch>
                   Only windows/amd64, which is also the default.
  -Join            Let the host join Tailscale first, which is installed on
                   a host that has none: print a link for you to open and
                   approve, wait for at most 10 minutes, and then open the
                   desktop over Tailscale. It stops the desktop until the
                   host has joined, so who is looking at it loses the
                   picture. It also starts a desktop that does not run on a
                   host that has joined. This laptop needs Tailscale too.
  -Quiet           Print no progress or warnings; a link to join Tailscale,
                   the certificate's fingerprint, what the command holds
                   open and failures still print.

It needs a ready lease on this Windows host. The host has a GPU
and is running, and starts no host. While it runs, it keeps the host's proof
of life, so the host does not stop for idleness. Closing the viewer ends it
and changes nothing on the desktop.

Exit codes: 0 the viewer was closed; 1 failure, or the connection was lost.
";

pub(crate) const TAILSCALE_CLIENT: &str = r"Usage: agentspace-operator tailscale-client [-Remove] [-Quiet]

Stores the secret of a Tailscale OAuth client on this laptop, in
%USERPROFILE%\.agentspace\tailscale-client.json, encrypted with DPAPI for this
Windows user alone. There is one for the laptop, for every project. With it, a
new Windows GPU host joins your Tailscale network with nobody clicking, by a
key made for that host, which works once and for 10 minutes. The secret is
read from stdin, one line, never from the command line, and never reaches a
host.

  -Remove  Delete the stored client instead; nothing is read from stdin.
  -Quiet   Print nothing to stdout; failures still print.

Give the client the scope to write auth keys and the tag tag:agentspace-gpu,
each alone. Refuses a secret that does not start with tskey-client-, and one
given on the command line, by every command. The secret is never printed, and
Tailscale is not asked whether it is good.

Exit codes: 0 stored or removed, or nothing to remove; 1 failure.
";

pub(crate) const AWS_ROLES: &str = r"Usage: agentspace-operator aws-roles [-Check | [-Remove] [-Confirm agentspace-stacks]] [-Quiet]

Makes the two AWS roles agentspace works through, agentspace-run-command and
agentspace-stacks, and a profile of the same name for each in your AWS
settings file. Your IAM user alone may take them. It prints every change
first, and makes none before you type yes, or without -Confirm. Run it again
at any time: what is already right is left as it is.

  -Check   Change nothing, and say what differs. It needs no console.
  -Remove  Take the two profiles out of the settings file, and then delete the
           two roles. agentspace then calls AWS as your own sign-in.
  -Confirm agentspace-stacks
           Ask nothing, and need no console. A session MUST NOT give it
           without Terry's explicit word for these roles.
  -Quiet   Print no progress; the changes, the question, what -Check finds and
           failures still print.

Only the two profiles are changed in the settings file, and a copy of the file
as it was is kept beside it. With neither a console to type at nor -Confirm,
it changes nothing.

Exit codes: 0 success, or nothing to change; 1 failure, no yes, or -Check
found something that differs.
";
