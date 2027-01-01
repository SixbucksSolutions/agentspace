# Windows and GPU hosts

RFC 2119 keywords apply. The [project guide](using-agentspace.md) applies on Windows too.
`agentspace guide windows` prints this page.

## Asking for a Windows host

**The project MUST have approval for `windows/amd64` before its first Windows lease.** A project
listed without that platform gets `unsatisfiable` with `no_capacity` for a new Windows host.
Agentspace's keeper adds a platform on Terry's word. A new project registers on the laptop
with `agentspace project create <project> --platform windows/amd64`. For both systems it gives
`--platform linux/arm64` first, then `--platform windows/amd64`.

These are alternative leases for a project named `maple`. The first two use the same build
host. The third requests a separate desktop with an NVIDIA L4. A host's name alone requests
no GPU.

```powershell
agentspace lease create --project maple --host windows-build --platform windows/amd64 --size l --wait
agentspace lease create --project maple --host windows-build --platform windows/amd64 --size 2xl --memory 128 --disk D:200 --wait
agentspace lease create --project maple --host gpu-desktop --platform windows/amd64 --size xl --gpu l4 --wait
```

**The caller MUST specify `--platform windows/amd64`.** The default is Linux, where a GPU
request returns `unsupported_platform`. The figures below are GiB. A project can see its
own limits with `agentspace project show` on a host. The defaults allow up to `2xl` and
only the L4. A lease beyond a project limit reports `over_limit`.

| Size | vCPUs | Minimum | Maximum without GPU | With `--gpu l4` | With `--gpu l40s` |
|---|---|---|---|---|---|
| `l` | 8 | 32 | 64 | Unavailable | Unavailable |
| `xl` | 16 | 64 | 128 | 64 | 128 |
| `2xl` | 32 | 64 | 256 | 128 | 256 |
| `4xl` | 64 | 128 | 512 | 256 | 512 |

- A project SHOULD check that the minimum fits its workload and request extra memory with
  `--memory <GiB>` whenever needed. A plain `2xl` has the same memory floor as `xl`.
  One developer or agent SHOULD start with `l`, several with `xl` or larger. Large builds
  SHOULD ask for `2xl`, work keeping more than 32 CPUs busy for `4xl`. Both need an explicit size.
- Each GPU size has one GPU. A larger size adds CPUs and memory. The models are never
  substituted. A GPU's memory column gives the machine's RAM. Asking for more at that size
  returns `unsupported_memory`. A caller MUST NOT combine `--gpu` with `--plan`, `--board`,
  `--epic` or `--resident`.
- The older Windows option `--class m` asks for 32, 64, 128 or 256 GiB in size order.
  Class `r` doubles each. Class `c` takes only `2xl` and `4xl`, with 64 and 128 GiB.
  A caller MUST NOT combine `--class` with `--memory`, `--gpu`, `--plan`, `--board`,
  `--epic` or `--resident`.
- With consent, an omitted size gives `l`, `xl` for GPU or resident leases, or `2xl` for
  class `c`. A plan gets at least `l`. Explicit `xs`, `s`, `m`, GPU with `l`, and class
  `c` with `l` or `xl` return `unsupported_size`. The full options are in
  `agentspace lease create --help`.

## What to expect of a Windows lease

The first lease is `pending` during setup. A new GPU host gets its driver, a signed-in
desktop and the viewer's server, and can restart once. If the 30-minute wait ends with
`pending`, the caller MAY wait again with `agentspace lease get <id> --wait`.
[The pending lease's own clock](using-agentspace.md#the-contract) still runs.

**Every lease that needs a GPU MUST name `--gpu`, including a resize.** With no ready lease and
none waiting for a GPU, a plain lease can take the GPU off. An idle host can also shrink.
A resize keeps data disks. Changing machine type stops and starts the host, ending
running programs and erasing local scratch. A plain lease on a held host can use its
extra resources, even a GPU that the lease's answer does not name.

A project SHOULD release competing leases on the same host before asking for a GPU.
**A last release can permanently delete the checkout.** Under the
[new disk terms](using-agentspace.md#the-contract) the project MUST name each disk to keep,
even when it intends to request the same host immediately. While another lease holds the host,
the result depends on the actual machine.

| What the host has | What happens |
|---|---|
| The requested model, enough CPU and memory, and a successful full GPU setup | The GPU requirement is met immediately |
| Too few vCPUs, too little memory or the wrong or missing GPU | The lease is `unsatisfiable` with `no_capacity` |
| The right hardware but no successful full setup since the last change | The request waits for checks and returns `no_capacity` if setup would disrupt the live lease |

**When no zone offers a model, or an existing host's zone does not offer it, the reason is
`no_capacity`.** Temporary shortages leave the lease `pending`. A new host can try another zone.
An existing host stays in its zone and agentspace retries a shortage every minute while the lease
lives. The warning names the zone. A project MAY release the waiting lease and try another
size or GPU model.

A project that cannot risk waiting MAY keep the GPU running between sessions. It pays for
the whole interval and MUST renew before `expires_at` and prove life well within every hour,
for example with `agentspace lease touch <id>` every 30 minutes. An average under 1% CPU
for 24 hours can still trigger the CloudWatch stop.

## Shells and tools

SSH opens Git Bash as `agent`, an administrator. A session MUST NOT remove this user from
Administrators or change its password. Doing so can break logins and the GPU desktop's
automatic sign-in.

- Agentspace supplies Git, PowerShell 7 (`pwsh`), Node, `uv`, Claude Code and `gh`. Both shells
  use [the project's GitHub token](codex-on-a-host.md#signing-in-on-a-host).
- Windows PowerShell 5.1 remains installed. A new host has no `PowerShellCore/Operational`
  event log for PowerShell 7. The older shell's log remains.
- A pending PowerShell 7 upgrade takes effect at host start. An installer may report a
  pending restart until then. All-users profiles and changed settings carry over. Other files a
  project puts in `C:\Program Files\PowerShell\7` are lost.
- Agentspace supplies neither Codex nor Rust build tools here. A project installs and supports
  its own tools, including compilers, Unreal Engine and Epic's launcher. For a tool that
  requires interactive sign-in, the project SHOULD ask Terry to open its desktop under a
  ready GPU lease. The user's profile on `C:` survives a stop. A launcher's own sign-in
  across a stop has not been verified.

## The signed-in desktop of a GPU host

Windows signs `agent` in at the console on each GPU boot. SSH has no desktop of its own.
`agentspace-desktop --help` on the host explains launching a window or GPU job, choosing a
screen size, exit codes, and what survives a lost connection. A host that never had a GPU
has no signed-in desktop. A desktop left after GPU removal carries no guarantee and a
project MUST NOT rely on it for graphics.

Windows Firewall blocks outside connections without asking for a click. On a host joined
to Tailscale, the tailnet policy controls access that way.

## Seeing a Windows host's desktop

**Only a person on the laptop uses this operator command.** A project's session MUST NOT
run it. The person needs a running GPU host with a ready lease and
[Amazon DCV's native viewer](https://www.amazondcv.com/) installed on the laptop.
The command starts no host.

```bat
agentspace-operator desktop -Host <project>.<hostname>
```

- **At the first connection the viewer warns about DCV's self-signed certificate.** The command
  prints its fingerprint as read on the host. The person MUST choose `Trust and Connect`
  only if all 20 pairs match. For any difference or missing fingerprint the person MUST choose
  `Go Back`. A failed read calls for another run. The SSH tunnel uses a fresh port each time,
  so the prompt may recur. The person SHOULD NOT trust the certificate in a browser.
- **DCV shares the laptop clipboard by default.** The person SHOULD NOT keep a secret on it
  while the viewer is open.
- The command reports whether it uses Tailscale, a slower relay or an SSH tunnel. It uses
  Tailscale when both ends have joined and the laptop runs it. The slower tunnel works
  without it. A missing or unresponsive DCV server prevents opening and the command says
  what to do next.
- A GPU host joins Tailscale automatically on a full setup with no ready lease once a person
  has stored the Tailscale client on the laptop with `agentspace-operator tailscale-client`.
  Failure to join does not prevent `ready`.
- For a manual join, the person SHOULD wait two minutes after boot and MAY add `-Join`.
  This installs Tailscale if needed, prints an approval link and waits up to ten minutes.
  The link MUST NOT be shared. Viewing stops during the join. If approval times out, the
  person can run with `-Join` again. On success the viewer opens over Tailscale.
- The operator command proves life while connected. Closing the viewer ends that proof and
  leaves desktop applications and the sign-in alone. A DCV server restart closes the viewer.
  If the command reports a lost host connection, even a picture that stays on screen gives
  no proof. The person SHOULD rerun the command to restore the connection.

The native viewer was exercised over Tailscale. The SSH tunnel was checked with a stand-in
viewer only. A first approval through `-Join` has not been verified.

## A Windows host's disks

| Drive | Use | What survives a stop |
|---|---|---|
| `C:` | Windows and installed tools | Files, profiles and sign-ins |
| `D:` through `G:` | Up to four managed data disks for checkouts, builds, tools and data | Files on each retained disk |
| `S:` with `--ephemeral-local-nvme` | Disposable builds and caches | Nothing |

After a day off, `C:` can be a snapshot. The next lease brings it back automatically.
The [contract](using-agentspace.md#the-contract) gives the extra start time measured with
and without a GPU. Only data disks take `--retain-data-dir`.

A new host starts with 100 GiB on `C:`. Earlier hosts keep their original size. Two test hosts
had about 73 GiB free without the GPU software and 63 GiB with it. Growing `C:` requires
agentspace's keeper and Terry's word each time.

- If the checkout and tools need more room than `C:` has, the project SHOULD request data
  storage before cloning. Disk `D:` is `/d` in Git Bash and `D:\` in PowerShell.
  A Git Bash example is `gh repo clone <owner>/<repo> /d/<project>`.
- A new lease can request `--disk D:200` even on a host in use. Each letter accepts 32 to
  16,384 GiB within the project's total limit. A larger request for the same letter grows
  it. A smaller one leaves it alone. AWS permits four changes per disk in 24 hours, each
  after the preceding change completes. The lease waits for the requested capacity.
  On a running host the project MAY take a second lease for this. Renewing adds no disks.
- **The [contract](using-agentspace.md#the-contract) determines which data disks survive.**
  Under the old terms disks stay until removed. Under the new terms, the project MUST use
  the drive letter on every release to keep a disk. For example, from the laptop
  `agentspace lease release <id> --retain-data-dir D --retain-data-dir E` keeps both drives.
  A lease that expires keeps nothing on its own. An idle stop leaves the disks until
  `expires_at`. An explicit release before then can still name them.
- A kept disk costs money even while stopped, as a snapshot under the new terms. The next
  lease restores the same drive letter. A separate project copy can supply a new disk on
  another Windows host of the project in the same region. `agentspace copy make --help`
  explains how.
- **Manual removal permanently deletes the disk.** The project MUST copy off what it needs
  before asking agentspace's keeper for removal and MUST have Terry's approval for it.
  A host with data disks cannot be retired.

### Keeping Windows independent of managed data disks

Windows can start with a data disk missing. A profile on that disk could prevent even SSH
login. On `D:` through `G:` a project MUST NOT put a user profile, a home folder or a page
file. Windows, startup services and startup tasks MUST NOT depend on those drives. A tool
that installs a service starting with Windows belongs on `C:`. A project MUST NOT change a
managed disk's letter, partitions or filesystem, or combine disks in a dynamic or spanned
volume or a Storage Space.

### Local disks

**Every stop erases local disks.** A GPU host includes local NVMe at no extra cost.
Agentspace tells the caller how to request managed scratch. A GPU request by itself
does not enable it. From v1.25 the option for managed `S:` is
`--ephemeral-local-nvme`. For earlier installs the caller SHOULD check
`agentspace lease create --help`. A project MUST disable its own formatter before
requesting managed scratch. Agentspace leaves a project-formatted disk intact until
the next stop.

Only a project that has **never** requested fast scratch MAY format a local disk itself
after each start. It MUST choose an unused letter from `H:` upward and verify **both**
`Amazon EC2 NVMe` in the disk's friendly name **and** partition style `RAW`.
It MUST NOT choose by disk number or bus. Both kinds can use NVMe.
A name beginning `Amazon Elastic B` identifies the boot or a data disk that can hold work.

## Proof of life on a Windows host

**An SSH connection alone gives no proof on Windows.** Claude Code's work, boot, a sync,
`agentspace-touch`, a running `agentspace-desktop` command and the connected viewer command
count. A touch or renewal of a ready lease runs the stamp program on the host.

- **A caller that limits `agentspace lease touch` or `agentspace lease renew` MUST allow at
  least five minutes**, including in an agent shell. Starting a stopped host can take the
  full four-minute connection allowance, especially if the host was still stopping.
- If the warning says the host is still starting, exit 0 means the laptop recorded the
  touch. The host still needs proof. The caller SHOULD touch again in a minute.

The machine's `PATH` has `agentspace-touch.ps1` and a Git Bash wrapper. For the
[quiet command rule](using-agentspace.md#proof-of-life), both shells can run this line.

```sh
agentspace-touch -- pwsh -NoProfile -File build.ps1 > build.log 2>&1
```

- The wrapper MUST precede the long command. A wrapper later in a pipeline stamps too late.
  A caller SHOULD send output to a file and read that file. It MUST NOT pipe into a consumer
  that stops early, such as `Select-Object -First 1`, or put the call in a thread job ended
  by `Stop-Job`. Either can leave the command running without proof.
- The caller MUST name an executable. It MUST NOT give a cmdlet, PowerShell script or shell
  script by itself. A PowerShell script goes through `pwsh -NoProfile -File <script>` and a
  shell script from Git Bash through `bash <script>`.
- PowerShell callers SHOULD put `--` first, unquoted, and MUST quote arguments such as
  `'-p:Configuration=Release'`. An argument list in a variable passes as `@list`. A long or
  complex command line is easier to keep in a script.
- In Git Bash, paths in arguments and in scripts the wrapper runs MUST use Windows spelling
  such as `C:/work`. The wrapper disables Git Bash path conversion.
- Proof ends with the command. PowerShell can still wait on a helper holding output open
  after the command ends. That wait gives no proof.
- Losing SSH can leave the command running and proving life until it ends, costing a GPU
  host for the rest of the lease. A session MUST end only a command tree it verifies as
  its own. In `pwsh` the children of `agentspace-touch.ps1` can be identified by parent and
  creation time. A process ID alone can be reused. Ending just the parent can leave its
  children running without proof.
