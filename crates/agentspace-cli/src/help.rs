//! The help texts, byte for byte as docs/lease-api.md prints them, each line ending in LF.
//! A change to either MUST change both; the tests read the doc and compare.

pub const TOP: &str = r"Usage: agentspace <command> [<subcommand>] [<args>] [--help]

Leases compute for coding agents.
A lease is compute for one agent for a bounded time, reached over SSH.

Commands:
  copy        Make, list and delete copies of data disks
  lease       Create, show, renew, release and list leases
  project     Add a project, set limits or show what a project has

Options:
  -h, --help  Print this help and exit

Every command prints one JSON document on stdout, or an error document on stderr.
Run 'agentspace lease --help' for the lease subcommands, states and exit codes.
Run 'agentspace project --help' for the project subcommands.
";

pub const LEASE: &str = r"Usage: agentspace lease <subcommand> [<args>] [--help]

Manages leases. A lease is compute for one agent for a bounded time.
A ready lease carries an SSH host alias, the user it logs in as, and an expiry.

Subcommands:
  create   Request a lease for a project
  get      Show one lease
  renew    Issue a ready lease a new certificate with a new expiry
  touch    Record proof of life for a lease's host
  release  Give a lease back and delete its local credential and alias
  list     Show leases, optionally filtered by project and state

Options:
  -h, --help  Print this help and exit

States:
  pending        Accepted and not yet ready; poll with get
  ready          Connect with 'ssh <host alias>' until the expiry
  expired        The expiry has passed; new connections are refused
  released       Given back; its local credential and alias are gone
  unsatisfiable  Can never be met as asked; the lease's reasons say why

Exit codes:
  0  Success; stdout holds one JSON document
  1  Internal error, or your AWS sign-in has expired or is missing
  2  Usage error, or a value that is malformed or out of range
  3  No lease has that ID, or the project is not known to agentspace
  4  The lease's state does not allow the subcommand
";

pub const CREATE: &str = r"Usage: agentspace lease create --project <name> --host <name>
                               [--platform <os/arch>] [--profile <name>]
                               [--size <size> | --plan <file> | --board <id> --epic <ticket>]
                               [--gpu <model> | --class <class>] [--turn <name>]
                               [--memory <GiB>] [--disk <name>:<GiB>]... [--fast-scratch]
                               [--for <project>] [--label <text>]
                               [--ttl <duration>] [--resident] [--wait]
                               [--yes | --force] [--quiet]

Requests a lease for one agent of a project, and prints it as JSON.
Says on stderr how it parsed the request, before it does anything else.
With no --platform, or no --size and no plan, it then asks whether to go on. Where nobody
can answer it makes no lease and says so: name what you need, or give --yes.
Check the lease's state before connecting: ready, pending or unsatisfiable.
A ready lease's host alias is in your OpenSSH configuration: ssh <host alias>.
A pending lease becomes ready or unsatisfiable; poll it with get, or give --wait.
An unsatisfiable lease lists its reasons. Nothing was issued, and the exit code is still 0.

Options:
  --project <name>      Required. Letters, digits and '-', up to 32; lowercased.
  --host <name>         Required. Name the host for its work, as in architect or
                        0789-win-test-01. Use 3 to 30 lowercase letters, digits and
                        single hyphens, with no hyphen first or last. A new name
                        makes a new host. Each name has one platform in a project.
  --platform <os/arch>  Default linux/arm64. Also accepts aarch64 for arm64,
                        and x86_64 for amd64.
  --profile <name>      Default agent-linux, or agent-windows on windows/amd64.
                        Accepts name or name@version.
  --size <size>         Default the smallest: xs, or l on windows/amd64, xl with --gpu
                        and 2xl with --class c. One of xs, s, m, l, xl, 2xl or 4xl: at
                        least 2, 2, 4, 8, 16, 32 or 64 vCPUs and 4, 4, 8, 16, 32, 64 or
                        128 GiB. windows/amd64 takes l, xl, 2xl and 4xl alone, with at
                        least 32, 64, 64 or 128 GiB. A size is a minimum; --memory asks
                        for more memory.
  --gpu <model>         A GPU for the lease: l4 or l40s. Needs --platform windows/amd64
                        and size xl, 2xl or 4xl. Not with --plan, --board, --epic or
                        --resident.
  --class <class>       The memory the lease asks for, at the least: c, 64 GiB at 2xl or
                        128 at 4xl; m, 32, 64, 128 or 256 at l, xl, 2xl or 4xl; r, 64,
                        128, 256 or 512. With none, the size's own minimum. Needs
                        --platform windows/amd64, and c needs size 2xl or 4xl. Not with
                        --gpu, --plan, --board, --epic or --resident.
  --memory <GiB>        The memory the lease asks for, at the least: 1 to 65536, as in 64.
                        With none, the size's own minimum. The most a size can have is
                        16 GiB at xs and s, then 32, 64, 128, 256 and 512, or half of
                        it with an l4. A plan asks for its own, and the larger counts.
                        Not with --class.
  --disk <name>:<GiB>   A disk for the lease, as in agentspace-git-repo:128. Repeat it
                        for up to 4 disks. The name is two words or more, with
                        hyphens, that say what is on it or which ticket it is for. On
                        Windows it is a letter, D to G, as in D:128. From 32 to 512 GiB,
                        or to 16384 on Windows. A disk has a size alone. The lease is
                        ready only once each disk is on its host, at /data/<name> on
                        Linux. A disk stays when the lease ends, for the next one that
                        names it.
  --fast-scratch        A fast scratch disk at /data/fast-scratch on Linux or S: on
                        Windows. It is empty at every start of the host. Keep only
                        files you can make again there. Its size depends on the host.
  --plan <file>         Size the lease for a plan: a JSON file of turns, stories and
                        subagents. Picks the smallest size that holds its busiest turn,
                        and at least m from 3 agents, or l on windows/amd64. Not with
                        --size.
  --board <id>          Read the plan from an epic on this localswim board, by its UUID.
                        Needs --epic. Only reads the board. Not with --plan or --size.
  --epic <ticket>       The epic's ticket number, as in 52. Its description holds the
                        plan in one agentspace-plan block. Needs --board.
  --turn <name>         Size the lease for this turn of the plan, not its busiest.
                        Needs --plan or --epic.
  --for <project>       The project the lease's host is for, which its host's name in the
                        console shows in place of --project. For a throwaway host, whose
                        own project is a name made up for it. It is not looked up.
  --label <text>        What the lease is for, which its host's name in the console shows:
                        a ticket, as in 0553, kept as #0553, alone or with a word behind
                        it, as in 0553-tests, or a keyword of up to 40 letters, digits,
                        '.', '_' and '-' that starts with a letter, as in security_test.
                        Unquoted, a shell reads #0553 as a comment.
  --ttl <duration>      Default 8h, or with a plan, its turn's budget and half again.
                        From 1m to 24h, never clamped.
                        Examples: 8h, 90m, 1h30m, '2 hours', PT8H.
                        A bare number is refused: give a unit.
  --resident            A long-lived lease, such as an architect's between turns.
                        Size xs by default, or m. On windows/amd64 it is xl: give no
                        --size. TTL 24h by default.
                        Not with --plan, --board or --epic.
  --wait                While the lease is pending, poll as get does, up to 30 minutes,
                        then print it as it stands. Still pending then is not an error.
  -y, --yes             Take the request as it is parsed, and ask nothing. What is taken
                        for a size or a platform left out MAY change with any version.
  -f, --force           The same as --yes.
  -q, --quiet           Leave out the line that says how the request was parsed. It is no
                        yes: a line with no --platform or no --size needs one beside it.
  -h, --help            Print this help and exit

In v3 only these can be met: linux/arm64 and linux/amd64 with agent-linux, at
the sizes xs, s, m, l, xl, 2xl and 4xl, and windows/amd64 with agent-windows, at
l, xl, 2xl and 4xl, since every Windows host has at least 32 GiB of memory.
A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.
A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and m and
r at l, xl, 2xl and 4xl.
Any other well-formed value gives an unsatisfiable lease, never a substitute.
So does a plan whose busiest turn, or the turn --turn names, no size holds.
";

pub const GET: &str = r"Usage: agentspace lease get <id> [--wait]

Prints one lease as JSON, as it stands now. Changes nothing.
A ready lease whose expiry has passed is shown as expired.

Arguments:
  <id>        The lease ID, a UUIDv4 in any case

Options:
  --wait      While the lease is pending, poll until it is not, up to 30 minutes,
              then print it as it stands. Still pending then is not an error.
  -h, --help  Print this help and exit

Exit 3 means no lease has that ID.
";

pub const RENEW: &str = r"Usage: agentspace lease renew <id> [--ttl <duration>]

Issues a ready lease a new certificate, valid from now for the TTL, and prints the lease.
The key, host alias and user stay the same.
The old certificate is not revoked. It stays valid until its own expiry.
If this renew shortens the lease, that expiry is later than the new one.
Only a ready lease can be renewed. An expired lease cannot: create a new one.
It then makes one ssh connection to the host as proof of life, for up to 90 seconds,
or 4 minutes on Windows.
A host that cannot be reached is a warning on stderr; the lease is still renewed.

Arguments:
  <id>              The lease ID, a UUIDv4 in any case

Options:
  --ttl <duration>  Default: the lease's current TTL. From 1m to 24h, never clamped.
                    Examples: 8h, 90m, 1h30m, '2 hours', PT8H.
  -h, --help        Print this help and exit

Exit 3 means no lease has that ID.
Exit 4 means the lease is not ready; the error names its state.
";

pub const TOUCH: &str = r"Usage: agentspace lease touch <id>

Records proof of life for a lease's host, and prints the lease.
Every live lease of a host with no proof of life for an hour is released.
Work on the host is proof of life too.
Only a ready or pending lease can be touched. No certificate is issued, and the expiry stays the same.
A ready lease also makes one ssh connection to the host, for up to 90 seconds, or 4 minutes
on Windows, which records the proof on the host too, and starts the host if it is stopped.
A host that cannot be reached is a warning on stderr; the lease is still touched.

Arguments:
  <id>        The lease ID, a UUIDv4 in any case

Options:
  -h, --help  Print this help and exit

Exit 3 means no lease has that ID.
Exit 4 means the lease is not ready or pending; the error names its state.
";

pub const RELEASE: &str = r"Usage: agentspace lease release <id>

Gives a lease back, and prints it as JSON.
Ends this computer's ssh connections to the lease, then deletes the lease's local key,
certificate and host alias. A pending lease has no connections to end.
No certificate is revoked. Each stays valid until its own expiry.
An older certificate's expiry is later than the lease's if a renew shortened it.
Connections made from other computers are not ended.
Releasing a released or unsatisfiable lease again keeps its record and exits 0.

Arguments:
  <id>        The lease ID, a UUIDv4 in any case

Options:
  -h, --help  Print this help and exit

Exit 3 means no lease has that ID.
";

pub const LIST: &str = r#"Usage: agentspace lease list [--project <name>] [--state <state>[,<state>...]]...

Prints the leases that match every filter, oldest first, as {"leases":[...]}.
Changes nothing. No match prints an empty list and exits 0.

Options:
  --project <name>  Only this project's leases
  --state <state>   Only leases in these states. Repeat it, or separate states with commas.
                    States: pending, ready, expired, released, unsatisfiable.
  -h, --help        Print this help and exit
"#;

pub const PROJECT: &str = r"Usage: agentspace project <subcommand> [<args>] [--help]

Manages the projects that may lease compute.
Adding a project makes no host. The first lease for each hostname does.

Subcommands:
  create   Add a project, and have its GitHub token stored
  limits   Read or change a project's limits on the laptop
  show     Show a project's limits, usage, hosts, leases, disks and copies

Options:
  -h, --help  Print this help and exit

Exit codes:
  0  Success; stdout holds one JSON document
  1  Internal error
  2  Usage error, or a value that is malformed or refused
  3  Unknown project
";

pub const PROJECT_CREATE: &str = r#"Usage: agentspace project create <name> [--platform <os/arch>]... [--repository <owner>/<name>]

Adds a project to those that may lease compute, and prints it as JSON.
Makes no host and needs no sign-in. The first lease for each hostname makes that host.
Run again for a project that is there, it changes nothing in it and exits 0.
A platform or repository that differs from what is there is refused.

Then it has the project's GitHub token stored, which gh and git use on its hosts.
Only a person can make one. At a console it prints the link that makes the token, and
reads the token with the echo off. With no console it reads nothing and never waits:
the JSON says "missing", and stderr says which command stores it.
A lease works without the token. The token is never an argument and never printed.

Arguments:
  <name>                       Up to 32 letters, digits and single hyphens, lowercased.

Options:
  --platform <os/arch>         Default linux/arm64. One of linux/arm64, linux/amd64
                               and windows/amd64. Repeat it for more than one.
  --repository <owner>/<name>  The project's GitHub repository. Default: its name under
                               the one owner that every listed project's repository has.
                               Needed when there is no such owner.
  -h, --help                   Print this help and exit
"#;

pub const PROJECT_LIMITS: &str = r"Usage: agentspace project limits <project> [<limits> --confirm <project>]

Prints the project's five effective limits as JSON. Runs on the laptop.
To change limits, give one or more flags and confirm the same project name.
Other limits stay as they are. A change needs Terry's approval.

Options:
  --most-hosts <n>      Hosts across all platforms, from 1 to 500.
  --largest-size <size> One of xs, s, m, l, xl, 2xl or 4xl.
  --gpus <list>         One of none, l4, l40s or l4,l40s.
  --most-disk-gib <n>   Total data disk GiB, from 0 to 4294967295.
  --most-copies <n>     Copies kept, from 0 to 4294967295.
  --confirm <project>   Required for a change. Omit it to read the limits.
  -h, --help            Print this help and exit
";

pub const PROJECT_SHOW: &str = r#"Usage: agentspace project show [<project>]

Prints a project's limits and usage, hosts, live leases, data disks and copies
as JSON. Give the project name on the laptop. A host shows its own project.
An unavailable observation reads as "unknown", including any affected total.

Options:
  -h, --help  Print this help and exit
"#;

pub const COPY: &str = r"Usage: agentspace copy <subcommand> [<args>]

  make    Copy a data disk in the background
  list    List this project's copies, including those still in progress
  delete  Permanently delete one copy
";

pub const COPY_MAKE: &str = r"Usage: agentspace copy make <disk> --host <hostname> --project <project>

Pause writers until this command answers. Only writes that reached the disk
when the snapshot began are included. A warning says if the cache flush failed.
Use copy list to check when the copy is complete.
";

pub const COPY_LIST: &str = r"Usage: agentspace copy list --project <project>

Lists the project's copies in all known regions. Use a completed copy on
the same OS and in the same region with lease create --disk <name>:from=<id>
or --disk <name>:<GiB>,from=<id>. The name MUST be new on that host.
";

pub const COPY_DELETE: &str = r"Usage: agentspace copy delete <id> --project <project> --yes

Deletes this project's copy permanently. A copy is paid for until it is deleted.
Disks already made from the copy are kept.
";

pub const SSH: &str = "Usage: agentspace ssh <hostname> <command>

Runs one command on another ready host of your project, from a host only.
On the laptop, use ssh with the lease's alias.
A PowerShell object pipeline converts bytes to text. For binary data use
Git Bash, or run this native command in the pipeline on Windows
  pwsh -NoProfile -File C:\\ProgramData\\agentspace\\bin\\agentspace.ps1 ssh <hostname> <command>
";

pub const RESIZE: &str = "Usage: agentspace lease resize <id> --size <size> [--memory <GiB>]
                               [--gpu <model>] [--fast-scratch] [--wait] [--yes]

Replaces the only live lease on a host. The host can stop and restart.
A host resizing itself requires --yes. Reopen the session by hand afterwards.
The new lease keeps the project, host, platform, profile, label, purpose and TTL.
Ask for memory, GPU and fast scratch again if needed. Data disks stay on the host.
The answer includes the new lease ID. From another host or the laptop,
use agentspace lease get <new-id> --wait to follow it through a restart.
Use --wait to wait for the new lease as in lease create.
";
