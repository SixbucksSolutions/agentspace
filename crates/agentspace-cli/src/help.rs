//! The help texts match docs/lease-api.md byte for byte. Each line ends in LF.
//! RFC 2119 keywords apply. A change to either MUST change both.

pub const TOP: &str = r"Usage: agentspace <command> [<subcommand>] [<args>] [--help]

Lease a host for a project, work over SSH and give the lease back.
RFC 2119 keywords apply.

Commands
  guide [windows|codex]  Read the installed guide or a page. No checkout needed
  project                Register a project or inspect its limits and usage
  lease                  Take, inspect, extend, resize or release a lease
  copy                   Make, list or delete copies of data disks
  ssh                    Run a command from one project host on another
  -h, --help             Print help at any level and exit

Examples
  agentspace guide
  agentspace guide windows
  agentspace project show demo
  agentspace lease create --help

Answers
  Help and the guide print text. SSH carries the remote streams and exit code.
  Other commands print JSON on stdout on success and an error on stderr on
  failure. Exit 2 means bad usage. Each command's help gives its other exits.

On a host
  The laptop runs requests for this project alone. A host supplies its own
  project when omitted. Another project is refused. The --asked-by prefix
  is reserved for the laptop's relay. Use project show to read limits here.
  Only the laptop can register projects, set limits or read board plans.
  Each host gets up to 60 requests a minute and 16 at once. The request line
  can take 64 KiB including its newline, apart from plan data and SSH input.
  Exit 69 means the request did not run. A host waits up to 10 seconds for
  the first response. A caller SHOULD retry in a minute.
  Exit 75 means the reply was lost and the command may have run. Before
  repeating a change the caller MUST check what happened, for example with
  agentspace lease list --all or agentspace copy list.
";

pub const LEASE: &str = r"Usage: agentspace lease <subcommand> [<args>] [--help]

Manage one agent's time on a named host. RFC 2119 keywords apply.

Subcommands
  create      Request a lease, optionally waiting for the host
  get         Check the state and read any reason for a wait
  list        Find live leases or use --all for the full history
  renew       Give a ready lease a new expiry and certificate
  touch       Record proof of life without changing the expiry
  resize      Replace the only live lease on a host
  release     Give back a lease and remove its local credentials
  -h, --help  Print this help and exit

Examples
  agentspace lease create --help
  agentspace lease list --project demo --state pending,ready
  agentspace lease get <id> --wait

Answers
  0  One JSON document on stdout. Only ready permits a connection.
  1  Internal failure or sign_in_expired
  2  Usage error or invalid value
  3  Unknown lease or project, forbidden request or resize over a limit
  4  Wrong state or cannot_resize
  Errors go to stderr. For lost replies from a host see agentspace --help.

If sign_in_expired appears, the session MUST give Terry the message and MUST NOT
retry until he confirms he has signed in. The message says what happened
to the lease. If it could not be released, the session MUST first release it
with the command given, or a second request could leave two leases.
";

pub const CREATE: &str = r"Usage: agentspace lease create [--project <name>] --host <name> [options]

Ask for one agent's lease. A new hostname makes a new host.
RFC 2119 keywords apply.

Examples in Bash
  agentspace lease create --project demo --host architect \
    --platform linux/arm64 --size xl --memory 64 --disk demo-git-repo:32 \
    --disk demo-build-output:128 --label 0123 --ttl 12h --wait
  agentspace lease create --host nightly-build --platform linux/amd64 \
    --plan plan.json --turn T01 --ephemeral-local-nvme --wait
  agentspace lease create --project demo --host windows-build \
    --platform windows/amd64 --size l --disk D:200 --wait
  agentspace lease create --project demo --host gpu-desktop \
    --platform windows/amd64 --size xl --gpu l4 --wait

Before sending
  The caller MUST substitute its own project and check the hostname, for
  example with agentspace project show demo. A typo creates a separate,
  empty host. An accidental lease SHOULD be released at once. The host's
  boot disk still costs money until retirement. A project whose data
  disks end with its leases MUST name each disk to keep at release.

  --project <name>      Required on the laptop. A host knows its own project.
                        1 to 32 ASCII letters, digits or interior hyphens.
                        Names are stored in lowercase.
  --host <name>         Required even with --yes. An existing host MUST be named
                        exactly. A name MUST say what the host is for.
                        3 to 30 lowercase ASCII letters, digits or single
                        interior hyphens. Numbers alone, host-001 and win-01
                        fail. A 4 to 6 digit ticket with words works, as in
                        0789-win-test-01. Each name has one fixed platform
                        per project. Hosts cannot be renamed. For a Windows
                        Tailscale name collision (invalid_value for host),
                        the caller MUST choose a different name.
  --platform <os/arch>  Default linux/arm64. Also linux/amd64 or windows/amd64.
                        Also aarch64 or arm64/v8 for arm64 and x86_64 or
                        x86-64 for amd64.
                        The hostname never selects the platform. Terry MUST
                        approve an added platform and agentspace's keeper
                        MUST add it to the project before use.
  --profile <name>      Default agent-linux on Linux, agent-windows on Windows.
                        Accepts name or name@version, a positive version.
                        Names take 1 to 64 letters, digits or interior hyphens.
                        Only the defaults without a version can be met.

Size and memory
  --size <size>         Minimum allocation. A plan can take its place.
  --memory <GiB>        Minimum whole GiB, 1 to 65536, without a unit.
                        Cannot be combined with --class.

  Size                  xs     s     m     l    xl    2xl    4xl
  vCPUs                  2     2     4     8    16     32     64
  Linux GiB              4     4     8    16    32     64    128
  Windows GiB            -     -     -    32    64     64    128
  Maximum GiB           16    16    32    64   128    256    512

  The default is xs on Linux and l on Windows, xl with a GPU or a Windows
  resident lease, and 2xl with class c. CPU, memory and disk figures are
  minimums. A larger host can serve a smaller lease. For more memory a caller
  MUST give --memory on every lease that needs it. A smaller figure
  leaves the minimum unchanged.
  The first of 2, 4 or 8 GiB per vCPU that fits is used. Linux xl with 40 gets
  64 GiB. Extra memory never buys extra vCPUs. A host free of ready leases
  can restart at a different size. A held host too small gives no_capacity.
  Before changing size the project SHOULD release competing leases.
  A request beyond the size's maximum gives unsupported_memory. Its reason
  names the ceiling and, when possible, a size with enough memory.
  On first use the project SHOULD check nproc, free -g and df -h on Linux.
  On Windows the checks are Get-Volume and, in PowerShell,
    (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB
  The system keeps a little memory for itself.

Windows options
  --gpu <model>         One l4 or l40s. At xl, 2xl and 4xl, l4 has 64, 128
                        and 256 GiB. The l40s has 128, 256 and 512 GiB. A lease
                        needing a GPU MUST name it each time. Excludes
                        --class, plans and --resident.
  --class <class>       A memory minimum of 2 (c), 4 (m) or 8 (r) GiB per
                        vCPU. Excludes --memory, --gpu, plans and --resident.

A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.
A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and
m and r at l, xl, 2xl and 4xl. See agentspace guide windows.

Plans and duration
  --plan <file>         JSON turns, stories and subagents, up to 262144 bytes.
                        A host sends its local file. A plan excludes --size,
                        --gpu, --class and --resident.
  --board <id>          Laptop only. A localswim board UUIDv4 with --epic
                        reads a plan in place of --plan.
  --epic <ticket>       With --board only. Ticket 1 to 9007199254740991,
                        up to 16 digits. The epic description holds one
                        fenced agentspace-plan block.
  --turn <name>         One exact turn of either plan instead of the busiest.
                        1 to 64 printable ASCII characters, no edge spaces.
  --ttl <duration>      From 1m to 24h after ready. A unit is required, as
                        in 90m, 1h30m, '2 hours' or PT8H. Default 8h.
                        If a plan turn has budget_minutes (1 to 960), its
                        default is that plus half again, rounded up to a
                        minute. The duration SHOULD cover the work.
  --resident            A long-lived session, default 24h. Linux takes xs
                        for a session that builds nothing, or m. On Windows
                        the caller MUST omit --size and give --yes for xl.
                        Excludes plans, --gpu and --class. Proof of life
                        still applies.

  A plan counts agents at once including the lead. Up to 2 gives s, 3 to 12
  gives m, 13 to 28 gives l and 29 to 32 gives xl, with at least l on Windows.
  More gives plan_too_large. Only --size selects 2xl or 4xl. A plan also
  asks for 4 GiB plus 1 per agent, raised to 16 GiB for 3 or 4 agents.
  The larger of that figure and --memory counts.

Purpose in the management console
  --label <text>        An agent SHOULD name its ticket or give one keyword.
                        A ticket has 1 to 6 digits and MAY have a suffix,
                        as in 0123-tests. Digits alone SHOULD be used for
                        #0123 since an unquoted hash starts a shell comment.
                        A keyword has 1 to 40 ASCII letters, digits, dots,
                        underscores or hyphens, starting with a letter.
  --for <project>       A throwaway host SHOULD name the project it serves.
                        Same syntax as --project. Display only, no lookup.

  The console shows the project, hostname and any label. Two names can
  look alike. A warning about the display name leaves a ready lease ready.

Consent and answers
  --wait                Poll for up to 30 minutes as lease get does.
  -y, --yes             Accept omitted values without a prompt.
  -f, --force           Same as --yes.
  -q, --quiet           Omit the request summary. Errors and prompts remain.
  -h, --help            Print this help and exit

  A request SHOULD name the platform and size or plan. Defaults MAY change.
  A caller that needs a particular machine MUST name what it needs.
  Omitting either requires consent, even for --resident. An unattended
  caller MUST supply both or give --yes. A console can wait forever for
  consent. Without a console or consent the command exits 2.

  Stderr reports the parsed request and, when known, whether the host is
  new or existing. A script reading an error as JSON MUST take the last
  stderr line or use --quiet. Early errors can appear alone.
  Exit 2 means invalid input, such as a 20 GiB disk. Exit 3 includes
  unknown_project and not_allowed. See agentspace lease --help for exit 1.

  Exit 0 prints the lease as JSON. The caller MUST read state before
  connecting. Only ready allows SSH. A caller SHOULD use --wait.
  Otherwise it MUST poll agentspace lease get <id> while pending.
  For delays, warnings and early returns see agentspace lease get --help.
  For proof of life during a wait see agentspace lease touch --help.
  An unsatisfiable lease gives reasons instead of a substitute. These
  include no_capacity for an unapproved platform or 64 live leases in
  the project, and over_limit for a project limit. Stopped hosts count
  too. See agentspace project show.

Data disks
  --disk <name>:<GiB>   One disk per flag, up to four distinct disks per host.
                        Linux takes 32 to 512 GiB at /data/<name>. Windows
                        takes D to G and 32 to 16384 GiB, as in D:128.
                        There MUST be no space after the colon.
    --disk <name>:from=<id>
    --disk <name>:<GiB>,from=<id>
                        Start a new disk from a completed copy at its own
                        size or larger. Unknown and other projects' copies
                        both give invalid_value for disk, exit 2.
                        See agentspace copy list --help.

  A pending restore reserves its name. The from= option works only once
  per disk. After restoring, a project MUST use --disk <name>:<GiB> for
  that disk on later leases. Saving the restore command as-is would fail.

  Every lease SHOULD name the disks its work needs. A disk request starts
  pending and reaches ready only with the disks mounted. A fifth disk gives
  unsupported_disk. Leases on the same host share a disk by name. Disks
  stay during a hold even when omitted. A typo can make another paid disk.
  On terms that end disks with the last lease, a project MUST name each
  disk to keep with --retain-data-dir at release, before expiry. A project
  SHOULD save both the lease and release lines in its AGENTS.md.

  A Linux name has 3 to 40 letters, digits and single interior hyphens,
  stored in lowercase. It MUST have at least two words. At least one MUST
  be more than a number, one letter or a generic word like data, disk,
  disks, drive, drives, ebs, extra, mount, new, storage, vol, volume,
  volumes or ssd. A project SHOULD shorten its part of the name to fit.
  A vague name like my-stuff SHOULD NOT be used. The name fast-scratch
  is reserved.

  A disk SHOULD start small. Asking for the same name with more GiB grows
  it in place, even while writing. Less never shrinks it or reformats it.
  Only size is selectable. Speed is 3000 IOPS and 125 MiB/s. Each disk
  allows four changes in 24 hours, each after the last finishes. That
  can take hours. The lease stays pending meanwhile. A project finding a
  disk too slow SHOULD give the keeper the time of one build.

  To add or grow a disk during work a caller SHOULD take a second lease
  at the same size and memory with the new disk request. A renew cannot
  do it. The first lease MUST NOT be released until the second is ready.
  Both SHOULD be released when done. Either release can keep a disk.

Linux storage
  A 12 GiB boot disk has about 5 GiB free and reserves 256 MiB for root.
  Sign-ins, toolchains and session records stay in the home directory.
  A new data disk belongs to ubuntu. A repository MUST be in a subfolder
  such as /data/demo-git-repo/demo. It MUST NOT be at the disk root, where
  lost+found prevents a clean Git check at removal. Large builds SHOULD
  have a separate disk.

  After a restart, or if the lease omitted the disk, a session SHOULD
  check mountpoint /data/demo-git-repo before use. SSH can answer first.
  Until mounted the folder refuses writes. A disk still missing a minute
  after boot SHOULD go to agentspace's keeper. At over 80% used in df -h
  the project SHOULD ask for more. Only the keeper grows the boot disk.

  A project MUST move its large writes under /tmp or /var to a data disk.
  /var/tmp uses the boot disk. A tmpfs in findmnt /tmp uses up to half
  the RAM, competes with builds and agents, and loses its files on stop.
  Large logs MUST go on the data disk, never under /var/log. Temporary,
  log and build folders MUST stay outside the checkout so Git can check
  it at removal. One disk can hold them beside the checkout.
  A job SHOULD set TMPDIR and its build tool's output in the same script
  as the work. A later agent command may lose the settings. For Rust in Bash
    mkdir -p /data/demo-build-output/tmp
    export TMPDIR=/data/demo-build-output/tmp
    export CARGO_TARGET_DIR=/data/demo-build-output/target
    cargo build

Fast scratch
  --ephemeral-local-nvme Local NVMe for disposable builds and caches. Takes no
                        value. Works on all platforms with plans, resident
                        leases, data disks, memory and Windows GPU hosts.

  Scratch is ready with the lease. Its size depends on the machine with
  no promised minimum. A plain lease can use a host that already has it.
  A held host without it gives no_capacity. No suitable type on a supported
  platform gives unsupported_fast_scratch. After the last ready lease a
  new request can change the type either way.
  A reboot keeps files. Every stop erases them, including after release
  or an hour without proof. Repositories and irreplaceable work MUST stay
  on storage that survives a stop. SSH can answer before scratch returns.
  Before writing, a program MUST check that mountpoint -q /data/fast-scratch
  succeeds on Linux or that S:\ exists on Windows. A folder alone is no proof.
";

pub const GET: &str = r"Usage: agentspace lease get <id> [--wait]

Read one lease, including its current state. RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case, as returned by create or list
  --wait      Poll while pending for up to 30 minutes
  -h, --help  Print this help and exit

Examples
  agentspace lease get <id>
  agentspace lease get <id> --wait

Answers
  Exit 0 prints the lease as JSON. The caller MUST keep the id and check
  state. Exit 2 means invalid input, 3 no such lease in scope. For a failed
  sign-in during --wait see agentspace lease --help.

  pending        Accepted. No credential yet and no time used on the TTL.
  ready          Running, boot patching done, requested disks in place and
                 SSH available until expires_at. See agentspace ssh --help.
  expired        Past expires_at. A new lease is needed. Release still works.
  released       Given back. Its credentials and alias are removed locally.
  unsatisfiable  No credential issued and no release needed. The caller
                 SHOULD read reasons and change the request.

How long it takes
  The first live lease waits for startup. A later one can be ready at once
  if a ready lease holds a suitable host, nothing is pending and the new
  lease asks for no data disks. An unchanged host can start in minutes.
  Changing size or memory adds time. A fresh host, GPU change, new setup
  files, incomplete setup or a week since the last full setup means another
  full run. The caller MUST NOT start the host by hand.

While pending
  A plain get, get --wait or create --wait can explain a delay on stderr.
  A plain create does not give this warning. A wait can return
  early for a problem needing help or a disk change. Exit 0 still applies.
  Waiting gives no proof of life. See agentspace lease touch --help.

  No warning           The caller SHOULD wait again or release the lease.
  Setup blocked        For a refused setup command, role or stack, stuck
                       stack, missing network, unreadable records or missing
                       project approval, the caller SHOULD give the warning
                       to agentspace's keeper. After repair, get --wait on
                       the same ID follows recovery. If the same warning
                       returns at once, the caller SHOULD retry in 5 minutes.
  Setup or disk error  A failed start, setup or mount normally retries every
                       5 minutes. For this or 'The lease stays pending' the
                       caller SHOULD wait again and give the keeper any
                       warning that repeats.
  No free machine      Agentspace retries every minute. The caller MAY wait
                       or release and ask for a different size or GPU.
  Disk change blocked  This can last hours. The caller MAY wait with proof
                       of life or release and ask for the disk's current GiB.
";

pub const RENEW: &str = r"Usage: agentspace lease renew <id> [--ttl <duration>]

Give a ready lease a fresh certificate and expiry. RFC 2119 keywords apply.

Arguments and options
  <id>              Lease UUIDv4 in either case
  --ttl <duration>  From now, 1m to 24h. Default is the current TTL again.
                    A unit is required, as in 90m, 1h30m, '2 hours' or PT8H.
  -h, --help        Print this help and exit

Examples
  agentspace lease renew <id>
  agentspace lease renew <id> --ttl 8h

Nothing renews a lease automatically. A holder needing more time MUST renew
before expires_at. The key, alias and user stay the same. An old certificate
remains valid until its own expiry even if this renewal shortens the lease.
An open session survives expiry but the guard stops a host without a live
lease within 25 minutes. After expiry the caller needs a new lease.

Exit 0 prints the updated lease as JSON. Renewal also records proof of life
as lease touch does. A warning about reaching the host leaves the renewal
in force. Exit 2 means invalid input, 3 no such lease, 4 invalid_state
unless ready. For sign_in_expired see agentspace lease --help.
";

pub const TOUCH: &str = r"Usage: agentspace lease touch <id>

Record proof of life and return the lease without extending its expiry.
RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case
  -h, --help  Print this help and exit

Example
  agentspace lease touch <id>

A pending lease has its own clock. The caller MUST touch it at least once
an hour while waiting. Neither get nor --wait counts. Only the laptop
records this touch. Exit 0 alone MUST NOT be taken as permission to connect.

A touch of a ready lease counts for all ready leases on its host. After
recording the touch on the laptop, agentspace connects once over SSH for
up to 90 seconds on Linux or 4 minutes on Windows. This starts a stopped
host and records proof there too. On Windows a program makes the mark.
Renew does the same. A warning means the laptop still recorded the touch.
If the host is still starting the caller SHOULD touch it again in a minute.

Create records proof on the laptop only. Taking another lease does not
reset the idle timer on a running host. A laptop touch alone holds off
release, but a host with no proof of its own for an hour can still stop.
The next connection can take minutes to restart it. A caller SHOULD allow
that long. For quiet work on a host see agentspace-touch --help.

Exit 0 prints the lease as JSON. No certificate is issued. Exit 2 means
invalid input, 3 no such lease, 4 invalid_state unless ready or pending.
A ready lease past expires_at needs replacement. For sign_in_expired see
agentspace lease --help.
";

pub const RELEASE: &str = r"Usage: agentspace lease release <id> [--retain-data-dir <name>]... [--yes]

Give back a lease. The last release can end your session.
RFC 2119 keywords apply.

Arguments and options
  <id>        Lease UUIDv4 in either case
  --retain-data-dir <name>
              Keep this data disk. Repeat for each disk to keep. Windows
              accepts a drive letter with or without a colon, such as D:.
  --yes       A caller on the same host MUST give this when no other ready
              lease there is unexpired. A pending lease is insufficient.
  -h, --help  Print this help and exit

Examples
  agentspace lease release <id>
  agentspace lease release <id> --yes
  agentspace lease release <id> --retain-data-dir demo-git-repo

On terms that end disks with the last lease, each disk that no release
keeps is deleted. Expiry keeps none. After an idle release, the project
can still name disks by releasing again before expiry. A missing disk
name leaves the lease unchanged. If AWS cannot check, release records
the names anyway and warns. On older terms every data disk stays.

A holder SHOULD release an unused lease promptly instead of paying until
expiry or idle release. Sessions SHOULD push or save needed work before
the last release. The stop ends sessions and erases fast scratch. A new
lease restarts the host with its kept disks and sign-ins.

The last release asks for a stop of that host alone and returns without
waiting. The stop proceeds only without a live lease. A new lease prevents
it. Setup also checks at its end, even after failure. The guard stops a
host with no live lease within 25 minutes.

A pending lease has no connections to end. Release ends laptop SSH clients
using this lease's alias. The host drops those sessions about 90 seconds
later. Connections from other computers can continue until the stop.
Certificates stay valid to their own expiry.
Release removes the local key, certificate and alias. A user SHOULD remove
a desktop profile tied to that lease and keep one using the stable name.

Exit 0 prints JSON. An expired lease can be released. Apart from the idle
case, repeating release preserves the recorded choice. A locked file can
delay cleanup by 10 seconds. If deletion still fails, the lease is released
and the caller SHOULD repeat the command to finish cleanup. Exit 2 means
invalid input or missing consent and 3 an unknown lease.
";

pub const LIST: &str = r#"Usage: agentspace lease list [--all] [--project <name>] [--state <states>]...

List live leases (pending or ready), oldest first. This command changes nothing.

Examples
  agentspace lease list
  agentspace lease list --all --project demo
  agentspace lease list --state expired --state released

Exit 0 prints {"leases":[...]} as JSON. No match gives an empty list.
Exit 2 means invalid input and 3 a request outside the caller's project.

Options
  --project <name>  All projects by default on the laptop, own only on a host.
  --all             Include ended and unsatisfiable leases.
  --state <states>  Show only these states, with or without --all.
                    Repeat the option or separate states with commas.
                    Values are pending, ready, expired, released, unsatisfiable.
  -h, --help        Print this help and exit
"#;

pub const PROJECT: &str = r"Usage: agentspace project <subcommand> [<args>] [--help]

Register projects and see what they can use. A host can show its own project.
The other subcommands run on the laptop alone.

Subcommands
  create      Register a project and arrange its GitHub sign-in
  show        See limits, use, hosts, leases, data disks and copies
  limits      Read or change the five limits
  disks       Read or change disk terms for new leases
  -h, --help  Print this help and exit

Examples
  agentspace project create demo --repository team/demo
  agentspace project show demo
  agentspace project limits demo
  agentspace project disks demo

Exit 0 prints JSON. Errors go to stderr. Exit 1 means internal failure,
2 invalid input or refused values and 3 unknown project or forbidden request.
";

pub const PROJECT_CREATE: &str = r#"Usage: agentspace project create <name> [--platform <os/arch>]...
                                        [--repository <owner>/<name>]

Register a project once on the laptop. RFC 2119 keywords apply.
A project session or Terry MAY do this. No cloud sign-in is needed.
Registration makes no host.

Arguments and options
  <name>                       1 to 32 ASCII letters, digits and hyphens.
                               Stored lowercase. Hyphens MUST be single and
                               interior.
  --platform <os/arch>         Default linux/arm64. Also linux/amd64 and
                               windows/amd64. Repeat for multiple platforms.
                               A host running Codex MUST use Linux.
  --repository <owner>/<name>  One GitHub repository. Default is this project
                               under the owner shared by all listed projects.
                               With no common owner this flag is required.
                               Owner has 1 to 39 letters, digits or interior
                               hyphens. Name has 1 to 100 letters, digits,
                               dots, underscores or hyphens, except . or ..
  -h, --help                   Print this help and exit

Examples in Bash
  agentspace project create demo
  agentspace project create demo --repository team/demo \
    --platform linux/arm64 --platform windows/amd64

Exit 0 prints the entry as JSON. Repeating a registration leaves it unchanged.
A different platform set or repository is refused, as is invalid input,
with exit 2. Changes need agentspace's keeper and Terry's approval.
Exit 3 includes a request from a host.

GitHub
  Terry makes the project's token once. The console prints the link and
  reads the token with echo off. Without a console it never waits. For
  "github_token":"missing" the session MUST hand Terry the line on stderr.
  It MUST NOT run that operator command, ask for the token or accept it in
  a message. A token MUST NOT be an argument or appear in output.
  Leases work without it. Only gh and Git over HTTPS wait. For a project
  with no token by choice, gh needs a hand sign-in.

First host
  The project's first lease comes from the laptop and SHOULD ask for its
  disks. For each new hostname the lease makes a host in the current
  region, installs tools and waits for patching. An unregistered project
  gives unknown_project, exit 3. An unapproved platform gives no_capacity
  on an unsatisfiable lease. An example in Bash
    agentspace lease create --project demo --host architect \
      --platform linux/arm64 --size m --disk demo-git-repo:32 --wait

  Once ready, with the token in place, gh repo view team/demo on the host
  MUST work without sign-in. Nothing clones the repository automatically.
  The project SHOULD clone once per host into the folder sessions open.
    gh repo clone team/demo /data/demo-git-repo/demo
  On Windows the checkout can go under D:\, or without a data disk under
  the home folder on either system. Claude Code needs no hand sign-in.
  Terry signs Codex in once per host. See agentspace guide codex.

  New projects have disks that end with the lease. To keep the checkout
  above, the project MUST name its disk when releasing the lease.
    agentspace lease release <id> --retain-data-dir demo-git-repo
  Expiry can erase the disk. The project SHOULD ask for retirement when
  finished with the host. See agentspace guide for the steps.
"#;

pub const PROJECT_LIMITS: &str = r"Usage: agentspace project limits <project> [<limits> --confirm <project>]

Read or change a registered project's limits on the laptop.
RFC 2119 keywords apply. Only the keeper MAY change limits, on Terry's word.

Options and defaults
  --most-hosts <n>       1 to 500 across platforms, including stopped hosts.
                         Default 8.
  --largest-size <size>  xs, s, m, l, xl, 2xl or 4xl. Default 2xl.
  --gpus <list>          none, l4, l40s or l4,l40s. Default l4.
  --most-disk-gib <n>    0 to 4294967295 GiB across data disks. Default 1024.
  --most-copies <n>      0 to 4294967295 copies. Default 10.
  --confirm <project>    Required with any change. The name MUST match.
  -h, --help             Print this help and exit

Examples
  agentspace project limits demo
  agentspace project limits demo --most-hosts 12 --confirm demo

Exit 0 prints all five effective limits as JSON. With no flags the command
only reads them. A change preserves other limits. Exit 2 means invalid
input or missing confirmation, 3 unknown project or request from a host.
";

pub const PROJECT_DISKS: &str = r"Usage: agentspace project disks <project>
       [--end-with-lease on|off --confirm <project>]

Read or change a project's data disk terms on the laptop. RFC 2119 keywords
apply. The keeper MUST wait for the project's confirmation before enabling
these terms. A change affects new leases only. An existing lease keeps its
terms. A hold with even one ready lease on the old terms ends no disks.

Options
  --end-with-lease on    At the end of a hold, delete every data disk that
                         no release kept with --retain-data-dir. An hour
                         of silence leaves disks until the lease expires.
  --end-with-lease off   Leave disks in place when the hold ends.
  --confirm <project>    Required for a change. The project name MUST match.
  -h, --help             Print this help and exit

Examples
  agentspace project disks demo
  agentspace project disks demo --end-with-lease on --confirm demo

Exit 0 prints JSON with the terms for new leases and each live lease's
own terms. Exit 1 means a local failure, 2 invalid input or a missing
confirmation, and 3 an unknown project or a request from a host.
";

pub const PROJECT_SHOW: &str = r#"Usage: agentspace project show [<project>]

See how much room a project has before asking for a host, disk or copy.

Arguments and options
  <project>   Registered name. Required on the laptop. A host can show
              only its own project and supplies that name if omitted.
  -h, --help  Print this help and exit

Examples
  agentspace project show demo
  agentspace project show

Exit 0 prints JSON with limits and use, hosts with platform, size, state
and last use, live leases, data disks and copies. The end_with_lease flag
applies to new leases. For each disk, storage is "there" for a volume or
"kept" for a snapshot alone. The current hold gives ends_at in UTC or
"stays" when it ends no such disk. A release or renewal can change this.
Unavailable observations and totals that depend on them read as "unknown".
Warnings go to stderr.
Exit 2 means invalid input and 3 unknown project or forbidden request.
"#;

pub const COPY: &str = r"Usage: agentspace copy <subcommand> [<args>] [--help]

Keep a point-in-time copy of one data disk for reuse by the same project.
Copies outlive the original disk and host and cost money until deleted.

Subcommands
  make        Start a copy in the background
  list        See copies and whether they are complete
  delete      Permanently remove one copy
  -h, --help  Print this help and exit

Examples
  agentspace copy make demo-git-repo --host architect --project demo
  agentspace copy list --project demo
  agentspace copy delete <id> --project demo --yes

Exit 0 prints JSON. Exit 1 includes service or sign-in failure, 2 invalid
input and 3 missing source or copy, forbidden request or copy limit reached.
For sign_in_expired see agentspace lease --help.
";

pub const COPY_MAKE: &str = r"Usage: agentspace copy make <disk> --host <hostname> [--project <name>]

Start a copy of a project's data disk. RFC 2119 keywords apply.

Arguments and options
  <disk>            Linux disk name or Windows letter D to G without a colon.
                    The boot disk and fast scratch cannot be copied.
  --host <hostname> Required source host, 3 to 30 characters.
  --project <name>  Required on the laptop. A host supplies its own project.
  -h, --help        Print this help and exit

Examples
  agentspace copy make demo-git-repo --host architect --project demo
  agentspace copy make D --host windows-build

The project SHOULD pause writers until this command answers. Only writes
that reached disk when the copy began are included. On a running host
agentspace tries to flush the system cache first. A warning means recent
writes could be missing. Work can resume while copying continues.

Exit 0 prints JSON with id, disk, host, platform, region, gib, time and
complete. The caller SHOULD check agentspace copy list before reuse.
Exit 1 includes service failures, 2 invalid input and 3 not_found for a
missing source or over_limit for too many copies. After a lost reply
the caller SHOULD check copy list before trying again.
";

pub const COPY_LIST: &str = r#"Usage: agentspace copy list [--project <name>]

Find copies in all known regions, including those still being made.
RFC 2119 keywords apply.

Options
  --project <name>  Required on the laptop. A host supplies its own project.
  -h, --help        Print this help and exit

Examples on a host in Bash
  agentspace copy list
  agentspace lease create --host review-build --platform linux/arm64 \
    --size m --disk review-repo:from="$copy_id" --wait
  agentspace lease create --host review-build --platform linux/arm64 \
    --size m --disk larger-repo:128,from="$copy_id" --wait

Exit 0 prints {"copies":[...]} as JSON, empty if none. Each entry has id,
disk, host, platform, region, gib, time and complete. Exit 1 includes service
failures, 2 invalid input and 3 a request outside the caller's project.

The caller MUST use a copy whose complete field is true. The examples use
its id in the Bash variable copy_id. The destination MUST be a new disk
on a host of the same project, region and operating system. Either Linux
architecture works for Linux.
A different zone is fine. The optional GiB MUST be at least the source size.
The first read can be slower. One copy can supply many disks.
"#;

pub const COPY_DELETE: &str = r"Usage: agentspace copy delete <id> [--project <name>] --yes

Delete one copy permanently. Disks already made from it stay intact.
RFC 2119 keywords apply.

A pending restore can still need this copy, even after --wait returns.
Before deleting, the caller SHOULD wait for every intended restore to
reach ready and check the restored files. Deletion does not wait for them.

Arguments and options
  <id>              Copy id from copy list, snap- and 17 lowercase hex digits
  --project <name>  Required on the laptop. A host supplies its own project.
  --yes             Required confirmation. Without it nothing is deleted.
  -h, --help        Print this help and exit

Examples
  agentspace copy list --project demo
  agentspace copy delete <id> --project demo --yes

Exit 0 prints the id and deleted set to true in JSON. Exit 2 means invalid
usage, including missing confirmation. Exit 3 includes not_found for an
absent copy or one outside the project. After a service failure (exit 1)
the caller SHOULD check copy list before retrying.
";

pub const SSH: &str = r"Usage: agentspace ssh <hostname> <command>

Run one command from a host on another ready host of the same project.
The laptop relays SSH. No key leaves it. RFC 2119 keywords apply.

Arguments and options
  <hostname>  Project host name, 3 to 30 characters, as in project show
  <command>   Remote shell command. Words are joined with spaces. A caller
              SHOULD quote the whole command to keep remote shell syntax.
  -h, --help  Print this help and exit

Examples on a host
  agentspace ssh nightly-build 'df -h'
  agentspace ssh windows-build 'hostname'

The command carries stdin, stdout, stderr and the remote exit code without
an interactive terminal. Exit 2 includes missing arguments or use on the
laptop, 3 no ready destination. A local connection error gives 69 before
acceptance or 75 for a lost reply. A remote command can return those codes
too. The caller SHOULD read stderr and check before repeating any change.

Large transfers SHOULD go by Git or a disk copy. PowerShell object pipelines
convert bytes to text. For binary data on Windows a caller SHOULD use Git
Bash or this native command in the pipeline, on one line
  pwsh -NoProfile -File C:\ProgramData\agentspace\bin\agentspace.ps1
    ssh <hostname> <command>

Connecting from the laptop
  A new desktop connection MUST use the stable name
    <project>-<hostname>.<project>.project.agentspace
  It follows the ready lease on that host expiring last and goes away
  without one. A script needing one lease SHOULD use its own ssh.host_alias
  and MUST read it from the lease JSON, never construct it. The ssh.user
  field is ubuntu on Linux and agent on Windows. The laptop command is
    ssh <alias>
  In Git Bash the caller MUST use the full OpenSSH path
    'C:\Windows\System32\OpenSSH\ssh.exe' <alias>

  Only ready leases connect. After a stop, the first connection on a live
  lease starts the host and waits for patching. Timeouts SHOULD allow a
  few minutes. On refusal a caller SHOULD check agentspace lease get <id>
  or ask its project's keeper to do so. A released or expired lease needs
  replacement.
";

pub const RESIZE: &str = r"Usage: agentspace lease resize <id> --size <size> [--memory <GiB>]
                               [--gpu <model>] [--ephemeral-local-nvme]
                               [--wait] [--yes]

Replace the only live lease on a host. A restart can end every session and
erase fast scratch. RFC 2119 keywords apply.

Arguments and options
  <id>            Lease UUIDv4, ready or pending without disk work outstanding
  --size <size>   Required. Linux takes xs, s, m, l, xl, 2xl or 4xl.
                  Windows takes l and up. See lease create --help for GiB.
  --memory <GiB>  Minimum whole GiB, 1 to 65536, up to the machine's limit
  --gpu <model>   l4 or l40s on Windows at xl, 2xl or 4xl
  --ephemeral-local-nvme
                  Ask for local disposable storage
  --wait          Poll as lease get does for up to 30 minutes
                  On the caller's own host, return after the first poll.
  --yes           Required when resizing the caller's own host
  -h, --help      Print this help and exit

Examples
  agentspace lease resize <id> --size xl --memory 64 --ephemeral-local-nvme
  agentspace lease resize <id> --size 2xl --gpu l4 --wait
  agentspace lease resize <id> --size m --yes

An agent SHOULD ask for another host instead of interrupting its own work.
A session stopped by a resize MUST be reopened by hand. The new lease keeps
the project, host, platform, profile, label, purpose and TTL. Disks stay.
The replacement starts pending with no plan, class or resident flag.
The caller MUST ask again for needed memory, GPU or fast scratch.

Exit 0 prints the replacement lease as JSON with a new id. Only ready permits
a connection. If disconnected, lease list finds the new id. From the laptop
or another host, agentspace lease get <new-id> --wait follows the restart.
A refusal leaves the old lease unchanged. Exit 2 includes missing consent,
3 no such lease or over_limit, 4 cannot_resize, including another live lease
or a pending disk request. A sign-in failure during --wait can leave the
replacement in place. See agentspace lease --help before retrying.
";
