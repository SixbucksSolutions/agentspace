# agentspace

RFC 2119 keywords. The capitals are load-bearing.

Agentspace runs coding agents on EC2, off the laptop. Each lease names a project and one host.
A new name starts a new host. A later lease for that name brings back the same boot files and any kept data
disks. The last release requests a stop at once. An hour without proof of life also stops the host
([A host's life](#a-hosts-life)).

**A plain last release can permanently delete every data disk, including the checkout.**
Under the [v1.25 disk terms](docs/lease-api.md#when-data-disks-end), the project MUST name each disk
to keep on every release with `--retain-data-dir <name>`. Letting a lone lease expire loses all its
data disks, even while waiting for an answer. There is no undo.

**Before asking for a machine, changing one, copying or deleting disk contents or giving a machine back,
a project's session MUST run `agentspace guide` and read it whole.** The [guide](docs/using-agentspace.md)
opens with the contract and includes a [worked example](docs/using-agentspace.md#worked-example).
It also comes with two pages for specific jobs.

| To read about | Command |
|---|---|
| [Windows and GPU hosts](docs/on-a-windows-host.md) | `agentspace guide windows` |
| [Claude Code, Codex and sign-ins](docs/codex-on-a-host.md) | `agentspace guide codex` |
| [Lease options](docs/lease-api.md#agentspace-lease-create) | `agentspace lease create --help` |

**A project MAY have several hosts on the same platform.** Each keeps its platform for life.
The default limit is eight hosts across all platforms, including stopped hosts. A Windows host
MAY have an NVIDIA GPU. `agentspace project show` on a host lists the project's limits and usage.

**How it was built, what Terry set up, and how agents on it reach the laptop's localswim board:
[docs/how-it-was-built.md](docs/how-it-was-built.md).**

**Where it is going:** a lease API that lets projects ask for compute without knowing what hosts it.
The plan is in [docs/roadmap.md](docs/roadmap.md), and the reasoning in
[docs/decisions.md](docs/decisions.md). The work is on the `agentspace` localswim board.

**The programs are Rust, and the PowerShell prototype is gone** (D28; removed from the repository
by E0.06-T06-S01, 2026-11-20). The PowerShell that remains is the conformance suite, the
architect's process tools under `scripts\` and a crate's test stand-in. Every command below runs the
installed programs ([Build](#build), [Install it](#install-it)).

| Piece | What |
|---|---|
| Instance | Ubuntu 26.04 LTS on Graviton by default. A lease's `--size` sizes that host alone, and SHOULD be named: a lease that names none gets the smallest, `xs` on Linux and `l` on Windows, and only with a yes ([D249](docs/decisions.md#d249-the-smallest-windows-host-is-set-by-data), [D65](docs/decisions.md#d65-four-sizes-s-to-xl-on-the-m9g-ladder-m-stays-the-default-and-todays-host), [D69](docs/decisions.md#d69-d39-ends-with-v009-the-architect-picks-a-turns-size-by-terrys-per-agent-rule-and-asks-for-it-through-the-lease)). Once v1.16 is installed, a Linux size's own memory is a C type's, 2 GiB for each vCPU, `c9g` on `linux/arm64` and `c8a` on `linux/amd64`: `xs` and `s` (2 vCPUs, 4 GiB), `m` (4, 8), `l` (8, 16), `xl` (16, 32), `2xl` (32, 64) and `4xl` (64, 128), and `--memory` gets an M or R type of the same vCPUs, with 4 or 8 GiB for each. Until then `s` to `4xl` are M types with twice that memory (D217 M1, M2). `xs` is a resident lease's size, and a plan is sized by measured load, never `xs` ([D131](docs/decisions.md#d131-plans-sized-by-the-measured-fit-f1-sizes-keep-their-floors-option-a-and-a-resident-size-xs)); `2xl` ([D193](docs/decisions.md#d193-v113-gains-a-2xl-size-32-vcpus-and-128-gib-asked-by-name)) and `4xl` are asked by name, and never picked by a plan. A `windows/amd64` host takes `l` (8 vCPUs, 32 GiB, `m8a.2xlarge`), `xl` (16, 64, `m8a.4xlarge`), `2xl` (32, 64, `c8a.8xlarge`) and `4xl` (64, 128, `c8a.16xlarge`) alone, with `--memory` or `--class` for more memory, or with `--gpu l4` or `l40s` a host with one such GPU at `xl`, `2xl` and `4xl` ([D206](docs/decisions.md#d206-v115s-design-windows-on-ec2-gpu-instances-with-a-small-c-disks-a-project-adds-and-a-desktop-that-can-be-seen), G4 to G4f). Each figure is a minimum |
| Disk | gp3, encrypted, per host: the box's is 20 GiB and a new Linux host starts at 12 GiB once v1.15 is installed, 20 GiB until then ([operator.md, A new Linux host's boot disk](docs/operator.md#a-new-linux-hosts-boot-disk)), or 100 GiB on `windows/amd64` once v1.15 is installed, 30 GiB until then ([D206](docs/decisions.md#d206-v115s-design-windows-on-ec2-gpu-instances-with-a-small-c-disks-a-project-adds-and-a-desktop-that-can-be-seen) E1). A project adds disks of its own to a Windows host or a Linux one, from v1.16 by asking for them in its lease ([A Linux host's disks](docs/using-agentspace.md#a-linux-hosts-disks)), and [operator.md, disk](docs/operator.md#disk) lists and removes them; each host's own is grown on demand under the disk order ([AGENTS.md](AGENTS.md#growing-the-boxs-disk)), never shrunk |
| Access | Session Manager only: no inbound ports, no key pair, no Elastic IP |
| Patching | On a Linux host, every boot: `apt-get dist-upgrade` (phased updates included) and `snap refresh`, then one reboot if the kernel or another package needs it; then the newest Node LTS, Codex and uv. With less than 1 GiB free on the boot disk it patches nothing. On a Windows host, every boot: Windows Update, with a restart only before the first session, then the newest Node LTS, uv, gh and Git; PowerShell 7 keeps its pinned version ([operator.md, The patch run](docs/operator.md#the-patch-run-and-its-restart-rule)) |
| Lease guard | Once v0.08 is installed: on the laptop, `agentspace-operator guard`, started by the keeper every 5 minutes, stops a host within 25 minutes of its own last live lease's end ([D56](docs/decisions.md#d56-a-host-runs-only-while-its-project-holds-a-live-lease-the-laptops-guard-stops-it-otherwise); [A host's life](#a-hosts-life)) |
| Idle stop | On-host timer: powers off 60 minutes after the host's newest proof of life, a stamp of `agentspace-touch`, a line of a Claude Code transcript, from v1.14 Codex's work (D197), or the boot (D153 F10 to F15, D156 T8; the 480-minute rule of D137 and the CPU reading are gone, and an SSH session no longer holds it off); and, once v0.08 is installed, once the host's lease horizon plus the 15-minute grace has passed, at the first check with no session and no patch run, whatever its CPU is doing ([D57](docs/decisions.md#d57-a-host-bounds-itself-by-its-lease-horizon-while-the-laptop-is-away)) |
| Backstop | CloudWatch alarm: stops it after 24 hours averaging under 1% CPU once v0.08 is installed, 3 hours until then ([D58](docs/decisions.md#d58-the-cloudwatch-backstop-stays-lengthened-from-3-hours-to-24)) |
| Memory | Once E1.0-T00-S03 is installed and a host synced: the Amazon CloudWatch agent, one pinned version, sends memory to CloudWatch every 60 seconds, so the EC2 console's Monitoring tab shows it beside CPU, network and disk, which the hypervisor alone cannot see. A Linux host sends memory used, swap used and the root filesystem's use; a Windows host its committed memory in use and `C:`'s free space. About $0.30 a month per metric per host: about $0.90 for a Linux host and $0.60 for a Windows host ([D120](docs/decisions.md#d120-memory-in-the-ec2-console-the-cloudwatch-agent-on-every-host-as-v10s-t00-s03-0286); [Memory in the console](#memory-in-the-console)) |
| Defined in | [`infra/agentspace.yaml`](infra/agentspace.yaml), deployed as one CloudFormation stack per host. A new name such as `nightly-build` appends `--nightly-build` to the platform's usual stack name, for example `agentspace-host-<project>--nightly-build` on `linux/arm64` (D259 H7) |

**The box ends** ([D128](docs/decisions.md#d128-the-box-ends-swimcoachs-host-becomes-agentspace-host-swimcoach-an-ordinary-project-host)):
swimcoach's host is `agentspace-host-swimcoach`, an ordinary project host, and no program reads
the old box's record, its stack or its files.

## Use it

**A project MUST name the host in every lease creation**, even with `--yes`. Its first lease comes
from the laptop. On any of its hosts a session MAY manage its project's leases, inspect the project,
copy data disks and run commands on another host of the project through `agentspace ssh`.
Sessions MUST NOT run `agentspace-operator` or `aws`, or read agentspace's state files (D261 G17).
The guide lists [what still needs agentspace's keeper](docs/using-agentspace.md#what-a-project-asks-of-agentspaces-keeper).

For a host from before v1.23, the name is `architect` on `linux/arm64`, `architect-amd64` on `linux/amd64`
or `gpu-desktop` on `windows/amd64`. The name change preserves disks and sign-ins. **A mistyped name asks for
a new, empty host.** The [naming rules](docs/lease-api.md#host) say which names the CLI accepts.

A project can run a build beside its architect. With the project's own name in place of `<project>`,
these commands run on the laptop. Each connection MUST wait for its own lease to be `ready`.

```bat
agentspace lease create --project <project> --host architect --platform linux/arm64 --size m --wait
agentspace lease create --project <project> --host nightly-build --platform linux/arm64 --size xl --wait
ssh <project>-architect.<project>.project.agentspace
ssh <project>-nightly-build.<project>.project.agentspace
```

Each host has its own disks, board connection and proof of life. Releasing the last build lease
leaves the architect running. The project MUST check [which disks to keep](#keeping-a-data-disk)
on the build host first. To give a host back for good, the project MUST
[ask for retirement](docs/using-agentspace.md#what-a-project-asks-of-agentspaces-keeper).

The stable name `<project>-<hostname>.<project>.project.agentspace` reaches the `ready` lease on that
host that expires last ([Use a lease from a project](#use-a-lease-from-a-project), step 3).
Its ProxyCommand, `agentspace-ssh-proxy.exe`, starts a stopped host if that host has a live lease ([operator.md, A
host starts only for a live lease](docs/operator.md#a-host-starts-only-for-a-live-lease)), waits
until its boot-time patch run has finished, and tunnels SSH through Session Manager. **From v1.05 a
lease is `ready` only when its host takes SSH now** (D153 F1), so a connection under a `ready`
lease finds the host running, unless it stopped since for want of proof of life ([A host's
life](#a-hosts-life)); the first connection after such a stop takes under a minute, longer when a
new kernel means a reboot. VS Code Remote-SSH and the Claude desktop app's SSH connections can use
the same host name. The operator uses its own alias ([Signing in on a new host](#signing-in-on-a-new-host)).

**Every connection MUST have a live lease on that host.** The guard stops a host without one
within 25 minutes of the later of its launch and its last lease end ([A host's life](#a-hosts-life)).
`agentspace-ssh-proxy.exe` given no
argument refuses the connection (D128).

**The programs are the installed Rust programs** (D28, D37), kept in `%USERPROFILE%\.agentspace\bin`.
A person builds and installs them as [Build](#build) and [Install it](#install-it) below say.

**These commands are agentspace's keeper's and Terry's, never a project's session's** (D155). A
project asks agentspace's keeper for what it needs below the lease, and the keeper runs it:

```bat
agentspace-operator status -Host <project>.<hostname>
agentspace-operator status -All
agentspace-operator down -Host <project>.<hostname>
agentspace-operator grow -Host <project>.<hostname> -GiB 2
agentspace-operator sync -Host <project>.<hostname>
agentspace-operator deploy -Host <project>.<hostname>
agentspace-operator ca
```

The commands are the operator's ([docs/operator.md, Command line](docs/operator.md#command-line)).
For a particular host the keeper SHOULD give `-Host <project>.<hostname>` and the matching `-Platform <os/arch>`.
The examples above are for `linux/arm64`. As before, `-Host <project>` alone selects the original host for
the platform, even when other hosts exist (D259 H12). Commands that support `-All` can address all hosts.
`agentspace-operator` runs once the install folder is on the user's `PATH`, which is persistent
configuration on Terry's laptop and so takes his yes ([Install it](#install-it), step 4). Until
then each runs by its full path, `%USERPROFILE%\.agentspace\bin\agentspace-operator.exe`.

- **`sync`** checks the agentspace SSH CA first, with the same checks `ca` makes, and stops
  before touching the instance if the pair is missing, mismatched or readable by anyone else
  (D17). It then installs `box/system` on the instance:
  - The idle check, the boot-time patch service and the localswim wrapper.
  - The CA's public key, sent from `%USERPROFILE%\.agentspace\ca`, as
    `/etc/ssh/agentspace_ca.pub`. Each sync replaces the file rather than adding to it, so after
    a new CA only the new one is trusted.
  - The sshd drop-in `/etc/ssh/sshd_config.d/50-agentspace-ca.conf`, from
    `box/system/50-agentspace-ca.conf`: `TrustedUserCAKeys` points at that file, so certificates
    the CA signs for `ubuntu` log in beside the `authorized_keys` key, and `PermitRootLogin no`
    closes root login, by certificate or otherwise. `install.sh` runs `sshd -t` before
    `systemctl reload ssh.service`; if the check fails, it puts back the files that were there,
    leaves sshd running as it was, and fails. It leaves every other drop-in alone.
  - The sshd drop-in `/etc/ssh/sshd_config.d/51-agentspace-logins.conf`, from
    `box/system/51-agentspace-logins.conf`: `PerSourcePenaltyExemptList 127.0.0.1`, so refused
    logins, which all arrive from 127.0.0.1 through Session Manager, no longer earn a penalty
    that locks every login out; `LoginGraceTime 30`, so a refused login's connection is dropped
    after 30 seconds rather than 120 (D7, E3.01 finding); and `ClientAliveInterval 15` with
    `ClientAliveCountMax 5`, so a logged-in session whose client has gone, which the Session
    Manager tunnel never reports, is dropped with its forwards about 90 seconds after it goes quiet
    (D12, 0.02.T1.1 finding); and `AllowUsers ubuntu`, so only `ubuntu` logs in, and a
    certificate naming any other user is refused (D181 H3). It shares the CA drop-in's `sshd -t`
    gate and rollback.
  - The Amazon CloudWatch agent, at its pinned version with each package's SHA-256 checked before
    it installs, and its config from `box/system/cloudwatch-agent.json`, enabled so it survives a
    stop and start ([Memory in the console](#memory-in-the-console)). A host that already runs
    the pinned version with that config is left as it is. If this step fails, `sync` prints an
    `install.sh: warning:` line and still succeeds: memory is not reported until the next `sync`,
    and the host is usable (D120, D121).

  It also copies the laptop's `~/.claude/CLAUDE.md` (Terry's global instructions for Claude
  Code) there, builds and installs the localswim CLI, and sends the current localswim Bot token
  with the laptop's time zone.
- **`status -All`** lists every host, each with its live leases' count, and, for a running host
  no live lease explains, the time the guard stops it ([A host's life](#a-hosts-life)).
- **`guard`** is started by the keeper every 5 minutes once v0.08 is installed, and stops every
  host that no live lease explains ([A host's life](#a-hosts-life)).
- **`deploy`** updates the CloudFormation stack and then runs `sync`. The account-specific
  parameters (`VpcId`, `SubnetId`) come from `%USERPROFILE%\.agentspace\stack-parameters.json`,
  JSON that a person writes and that is not committed (D40);
  `infra\stack-parameters.example.json` shows the format
  ([operator.md, deploy](docs/operator.md#deploy)). `deploy` fails before it calls AWS when the
  file is missing or not valid. **Every host is in us-east-2, so the file's `VpcId` and `SubnetId`
  MUST name a VPC and a subnet there** (D107, D111). **The file MUST NOT name `ImageId`**:
  `deploy` gives every stack it creates its platform's image, and the
  template has no default image (dev lead, 2026-11-28, for v1.0-T00, pins L4 and L5). **Once v0.09 is installed, `deploy -InstanceType <type>` sizes
  every host** (D67), and the file's `InstanceType`, if it has one, is ignored:
  it is not passed, and a plain `deploy` keeps the host's type. A lease's `--size` normally sizes
  a host, through its provisioning run, and every `deploy` records the stack's type in
  `hosts.json` ([state.md, The instance type](docs/state.md#the-instance-type)). **The first
  `deploy` of each stack after E1.0-T00-S03's install adds the CloudWatch agent's one statement to
  the host's role**, its only change, and every later `deploy` changes nothing again
  ([Memory in the console](#memory-in-the-console)).
- **`ca`** creates the agentspace SSH CA that signs lease certificates
  ([D7](docs/decisions.md#d7-ssh-access-through-short-lived-certificates-from-an-agentspace-ca)),
  once, as `%USERPROFILE%\.agentspace\ca\agentspace_ca` and `agentspace_ca.pub`, locked to the
  current user (D17). Running it again changes nothing and prints the paths and fingerprint. It
  refuses to overwrite a CA, and fails without repairing anything when the pair is half there,
  mismatched or readable by anyone else.
- **A lease's key, certificate and host alias are the lease CLI's** (D28), no longer a PowerShell
  script's. `agentspace lease create` checks the CA (it never creates one), makes a new ed25519 key
  without a passphrase in `%USERPROFILE%\.agentspace\leases\<id>\`, signs it with principal
  `ubuntu`, the lease ID as key ID and a validity of exactly the TTL, and writes the lease's host
  alias, `agentspace-<project>-<first 8 hex of the lease ID>`, as a file in `~/.ssh/agentspace.d`
  (see "Lease host aliases" below). `renew` signs a new certificate for the existing key, and
  `release` ends the lease's ssh clients on the laptop
  ([D59](docs/decisions.md#d59-a-release-ends-the-leases-own-connections-on-the-laptop)), deletes
  the alias file and the lease's folder, and leaves `~/.ssh/config` alone. The
  rules are [docs/lease-api.md](docs/lease-api.md)'s and [docs/state.md](docs/state.md)'s, and the
  checks are the conformance suite ([docs/conformance.md](docs/conformance.md)). **The prototype's
  scripts for these, `scripts\lease-credential.ps1` and `scripts\lease-alias.ps1`, were removed by
  E0.06-T06-S01 (2026-11-20)**, with the rest of the prototype.

### Keeping a data disk

From the v1.25 install, `agentspace project show <project>` on the laptop or `agentspace project show`
on a host reports `end_with_lease` for **new leases**. New projects start with `true`. Existing
projects keep `false` until their keeper confirms the change. On those terms every disk stays until
explicit removal. A change leaves existing leases alone.

For example, on a host with `project-source` and `build-cache`, the following laptop command keeps
the checkout and lets the cache go under the new terms, assuming a single ready lease.

```bat
agentspace lease release <id> --retain-data-dir project-source
```

The caller MUST use the actual disk name or Windows letter, repeating the flag for each disk to keep.
Under the new terms, agentspace puts a kept disk away as a snapshot while the host is off. It returns
on the next lease. The snapshot serves only to store the disk. The project MUST back up irreplaceable work itself.
[A hold](docs/lease-api.md#when-data-disks-end) covers overlapping leases and resizes.

An hour without proof of life leaves the disks until `expires_at`. Before then the project MAY
release the idle lease explicitly with the names to keep or take a new lease on that host.
A touch cannot extend this deadline. A holder that needs more time MUST renew while the lease
is still ready. The [guide](docs/using-agentspace.md#the-contract) covers the rules on both systems.

### The lease CLI

RFC 2119 keywords; the capitals are load-bearing.

**The installed CLI on the laptop is `%USERPROFILE%\.agentspace\bin\agentspace.exe`** (D38).
On a host, `agentspace` forwards requests to that CLI through the keeper's connection.
The host's project is implicit. Adding a project, changing limits and reading a board plan
require the laptop. The [command reference](docs/lease-api.md) and each command's
`--help` describe the options.
Leases are kept in `%USERPROFILE%\.agentspace\leases.json`, or in the folder that
`AGENTSPACE_STATE_DIR` names.

- **`agentspace` runs the installed CLI once the install folder is on the user's `PATH`.** From cmd
  and PowerShell it is `agentspace.exe`, and from Git Bash it is the `agentspace` wrapper, which
  turns Git Bash's path conversion off ([lease-api.md, The program](docs/lease-api.md#the-program)).
  Putting the folder on `PATH` is persistent configuration on Terry's laptop, and MUST be done only
  with his yes ([operator.md, The install folder](docs/operator.md#the-install-folder)). Until it
  is, the CLI is run by its full path.
- **The checkout no longer holds a lease CLI.** Its `bin\agentspace.cmd` and `bin/agentspace` ran
  the PowerShell prototype, and were removed with it by E0.06-T06-S01 (2026-11-20; v0.06, #0055;
  [operator.md, Until v0.06 retires the prototype's entry points](docs/operator.md#until-v006-retires-the-prototypes-entry-points)).
  Which `agentspace` a person gets is `PATH`'s choice, so a `PATH` that still names a checkout's
  `bin\` SHOULD have that entry taken off, since it names nothing.
- **A lease SHOULD be created by the installed CLI**, since a lease created by a CLI in a build's
  `target\dist` folder, or in a git worktree, names that folder in its alias file, and every
  connection through the alias fails once the folder is gone
  ([operator.md, The install folder](docs/operator.md#the-install-folder)).
- **The lease CLI's checks are the conformance suite**
  ([docs/conformance.md](docs/conformance.md#running-the-suite)), which runs the installed
  programs, or a build's output folder, in a throwaway home
  ([docs/conformance.md, Naming the program under test](docs/conformance.md#naming-the-program-under-test)).
  The prototype's own `scripts\test-*.ps1` checks were removed with it (E0.06-T06-S01,
  2026-11-20). The CLI's first live run through the real box is
  [docs/runs/e0.05-t05-s01.md](docs/runs/e0.05-t05-s01.md).

### Lease host aliases

RFC 2119 keywords; the capitals are load-bearing.

Each lease gets one alias file, `~/.ssh/agentspace.d/agentspace-<project>-<shortid>`, written by
the lease CLI's `create` and deleted by its `release`. `~/.ssh/config` reaches them through one
line:

```
Include agentspace.d/*
```

- **The line MUST be above the first `Host` or `Match` line.** An `Include` after a `Host` line
  belongs to that host's block. `create` adds it as line 1 when it is missing, and refuses,
  changing nothing, when it finds one below a `Host` line: a person has to move it.
- **The path resolves against `~/.ssh`**, not the current directory.
- **The first change backs up the config** as `config.agentspace-backup-<UTC time>` beside it,
  checks the copy, and then inserts the one line. Nothing else in the file changes, byte for byte,
  and its line endings and permissions stay as they were.
- **Removing an alias leaves the `Include` in place**, and leaves the lease's key folder alone.
- **`C:\Windows\System32\OpenSSH\ssh.exe -G <alias>`** prints the settings an alias gives.
- **The alias's ProxyCommand names the alias itself** (card #0057), written out literally at the
  end. The installed CLI writes
  `"%USERPROFILE%\.agentspace\bin\agentspace-ssh-proxy.exe" <alias>`, with the value of
  `USERPROFILE` written out: the ProxyCommand program that sits beside the CLI in the install
  folder (D8, D37). The install folder's `agentspace-ssh-proxy.cmd`, the forwarder that v0.05's
  install ran and that v0.06's replaced with one line running the `.exe`, is kept only for an alias
  file that already names it ([operator.md, Until v0.06 retires the prototype's entry points](docs/operator.md#until-v006-retires-the-prototypes-entry-points)).
  The prototype's lines named `<repo>\scripts\ssh-proxy.cmd`, which was removed by E0.06-T06-S01
  (2026-11-20). The line MUST NOT use ssh's `%n` token, because the Claude desktop app runs the
  ProxyCommand line through its own proxy (D12) and nothing shows that it expands tokens.
  `agentspace-ssh-proxy.exe` runs `up` for the alias (`up -Alias <alias>`), so the token push rides
  the lease's own key and certificate. An alias MUST match
  `^[A-Za-z0-9._-]+\z`, case sensitive, and MUST NOT start with `-`, since it is on a command line;
  the alias names the CLI generates always do, and it refuses one that does not. A project name
  MUST be ASCII. That check is the gate: the ProxyCommand passes its argument on as it is, because
  whoever writes a ProxyCommand line already runs commands, and `up` checks the alias again before
  any ssh ([operator.md, The ProxyCommand](docs/operator.md#the-proxycommand)). Nothing in a
  checkout is read at run time, so no checkout needs to exist for a connection (D37).
- **There is one stable alias per host with a ready lease.** The lease CLI copies one such lease's
  alias file, changing its `Host` line. For the [original names](#use-it)
  the file remains `agentspace-project.<project>` on `linux/arm64` and
  `agentspace-project.<project>.<os>-<arch>` otherwise. For other names the file is
  `agentspace-project.<project>.<os>-<arch>.<hostname>`, including `linux-arm64` in full
  ([state.md, A project's stable alias](docs/state.md#a-projects-stable-alias), D259 H7).

### Use a lease from a project

RFC 2119 keywords; the capitals are load-bearing.

How a project such as swimcoach runs its agents on a lease. **[docs/using-agentspace.md](docs/using-agentspace.md)
is the guide a project's sessions follow**, and this section is the same steps with their
details (D153 F9). The commands are in "The lease CLI"
above and [docs/lease-api.md](docs/lease-api.md), the alias in "Lease host aliases", and the board
in "The localswim board on the box" below. Story E3.03 ran these steps
([D9](docs/decisions.md#d9-reachability-belongs-to-the-driver),
[D12](docs/decisions.md#d12-board-access-is-unchanged)).

1. **Create the lease with the installed CLI**, from any folder, and wait for it:

   ```bat
   agentspace lease create --project swimcoach --host architect --platform linux/arm64 --size m --wait
   ```

   It has 4 vCPUs and 8 GiB of memory. A missing `--host` gives exit 2, even with `--yes`.
   Omitting the size or platform needs a yes (D249 W6).
   [`agentspace lease create --help`](docs/lease-api.md#agentspace-lease-create) gives the options.

   Where the install folder is not yet on `PATH`, call it by its full path,
   `%USERPROFILE%\.agentspace\bin\agentspace.exe`. The default ProxyCommand names the install's
   `agentspace-ssh-proxy.exe`, so no checkout needs to exist ([Install it](#install-it)). The JSON
   gives the lease's `id`, its `state`, its `expires_at` (8 hours from now unless `--ttl` says
   otherwise) and `ssh.host_alias`. **The first live lease
   on a host is `pending` while its host starts, and `--wait` polls
   it until it is `ready`, for up to 30 minutes** (D153 F1, F2); `ready` then means the host takes
   SSH now. **A lease still `pending` after the wait is not an error**, and a session connects only
   to a `ready` one ([worked example](docs/using-agentspace.md#worked-example)).

   **On the laptop, a lease for a turn of an epic MAY be sized from the plan on the
   epic's card** ([D83](docs/decisions.md#d83-an-epic-carries-its-plan-as-one-fenced-agentspace-plan-block-in-its-description-holding-exactly-a-plan-document),
   [D84](docs/decisions.md#d84---turn-names-the-turn-a-lease-is-for-without-it-the-plans-busiest-turn),
   [D86](docs/decisions.md#d86-create---board-id---epic-ticket-reads-the-epics-plan-from-the-board-and-only-reads)):
   `--board` names the localswim board by its ID, a version 4 UUID, and `--epic` the epic's ticket
   number. The board ID below is a sample; a real one is the board's own UUID. The second line is the
   architect's turn lease, which `--turn` sizes for one turn of the epic's plan:

   ```bat
   agentspace lease create --project <project> --host architect --platform linux/arm64 --board 0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f --epic <ticket>
   agentspace lease create --project agentspace --host architect --platform linux/arm64 --board 0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f --epic <ticket> --turn T02
   ```

   Without `--turn` the lease is sized for the plan's busiest turn. Either way its `expires_at` is
   the turn's budget and half again from when it is ready, or 8 hours for a turn with no budget,
   unless `--ttl` says otherwise
   ([D85](docs/decisions.md#d85-a-turn-may-carry-budget_minutes-and-a-plan-leases-ttl-is-its-turns-budget-and-half-again)).
   `--board` and `--epic` MUST be given together, and MUST NOT be given with `--plan` or `--size`;
   the rules are [lease-api.md, Board](docs/lease-api.md#board),
   [Epic](docs/lease-api.md#epic), [Turn](docs/lease-api.md#turn) and
   [The plan block](docs/lease-api.md#the-plan-block). **The board read needs localswim running
   on the laptop:** the CLI finds it through localswim's service receipt, accepts no base in it but
   `http://127.0.0.1:<port>`, and reads Bot's token
   from localswim's own credential for that one request, never printing, logging or keeping it. It
   only reads the board.
2. **Put the project's repo on the box.** Nothing clones it for you. The repo MUST be in the
   folder the agents will open, for example `ssh <alias> "git clone <url> ~/swimcoach"`. Every
   lease on a Windows host is `agent` (D95), and on a Linux host `ubuntu` in the MVP
   ([D3](docs/decisions.md#d3-ssh-credential-per-agent-isolation-per-project)), so the checkout is
   in a home that every lease on that host shares, and it outlives the lease.
3. **A script MAY connect with `ssh <alias>` for the life of the lease.** A new desktop SSH environment
   MUST use the host's [stable name](docs/state.md#a-projects-stable-alias) and open the project's folder.
   The first connection after a stop starts the box, when a lease on that host is live (from
   v1.08), and any connection may push the Bot token, over the alias that connection used. **The
   desktop app's Test connection does not show the proxy's output**, so `Sending the localswim Bot
   token to the instance...` never appears there (E0.02-T03-S01). A push from the app MUST be
   confirmed on the box, by `bot.env`'s modification time, or by the laptop's stamp coming back,
   never from the app's output.
   From cmd or PowerShell, `ssh` is Windows OpenSSH. From Git Bash it MUST be called by its full
   path, `C:\Windows\System32\OpenSSH\ssh.exe`, because MSYS ssh mangles the ProxyCommand.

   **A new desktop SSH environment MUST use the host's stable alias**
   ([state.md, A project's stable alias](docs/state.md#a-projects-stable-alias), D259 H4, H6).
   - **The name is `<project>-<hostname>.<project>.project.agentspace`**. For example, the host in
     step 1 is `swimcoach-architect.swimcoach.project.agentspace`.
   - **Saved connections to the old numbered names keep working for now.** Terry decides when to
     switch them off for each project. Hosts with other names get no number. The older file name
     remains disabled for agentspace's own original host (D199).
   - **The stable alias points at that host's ready lease that expires last**, the newest of
     them on a tie, and the lease CLI moves it whenever that can change: when a lease is created
     ready or placed, renewed, or released. So a long-lived lease, such as an architect's, holds
     it, and a turn's lease released before it leaves it in place.
   - **A desktop SSH environment whose host is the stable alias SHOULD be the one a person keeps**,
     one per host. It keeps working as leases come and go, as long as at least one lease on
     the host is ready when they connect. With none ready the file is
     gone, ssh says the host is unknown, and a new lease brings it back.
   - **The agents, the keeper's holder and every script keep using a lease's own alias**,
     `ssh.host_alias`, which names that lease alone; nothing in a lease's JSON names the stable
     alias.
   - **A release of the lease it points at ends the sessions through it**, as it ends those through
     the lease's own alias (step 5), and a new session then reaches the lease it points at next.
     Whether the desktop app picks the next lease up when it reconnects a session by itself, or
     keeps the released lease's ProxyCommand line until the session is opened again, is not yet
     observed; a session that the ProxyCommand refuses after a release SHOULD be opened again.
   - **A `create`, `renew` or `release` that could not update it still succeeds**, and says so in
     one `warning:` line on stderr. The next of those commands for that host updates it.
4. **A desktop-app session MUST have a holder open on the laptop for as long as it needs the
   board, and the keeper provides it.** The app connects with `ClearAllForwardings=yes`, so the
   alias's `RemoteForward` lines never apply to its own connection (card #0042). The holder holds
   them instead, and nobody starts it by hand
   ([D30](docs/decisions.md#d30-a-keeper-on-the-laptop-holds-the-boards-forwards)):
   - **The keeper runs at logon as the scheduled task `agentspace board holder`.** It runs
     `agentspace-keeper-task.exe -Watch`, a no-window launcher in the install folder, which runs
     `agentspace-keeper.exe` beside it. For each host with a ready lease and no holder, the keeper
     starts `ssh.exe -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>` through the
     ready lease that expires last, and it stops a holder whose lease is no longer ready. A holder
     whose connection never comes up ends itself after about 120 seconds, and the keeper starts
     another.
   - **`agentspace-keeper-install` registers the task.** `-DryRun` prints every field of the task
     it would register and changes nothing, and `-Uninstall` removes the task and the prototype's
     launcher, `BoardHolderLauncher.exe`, if one is left. Registering the task
     is persistent configuration on Terry's laptop, so it MUST only happen with his yes
     (E0.02-T03-S01; [keeper.md, The installer](docs/keeper.md#the-installer)).
   - **The installer MUST be run from the install folder, never from a build's output folder or a
     worktree.** The task points at the programs beside the installer, and a worktree is deleted
     after its branch merges. An install from anywhere else is refused with exit 2, and `-DryRun`
     there prints a `Warning:` line.
   - **The keeper logs to `%USERPROFILE%\.agentspace\board-holder.log`**, and the holder's own
     output goes to `board-holder-ssh.log` beside it, which is rotated to `board-holder-ssh.log.1`
     past 1 MB.
   - **A holder that fails fast is retried with backoff**, from 30 seconds doubling to 5 minutes,
     never in a tight loop. Only a holder seen alive after 60 seconds resets the backoff.
   - **The keeper waits out a dead holder's release before it starts the next one**
     (E0.02-T04-S03, D30). A holder it started, or adopted, that is seen to exit leaves a session on
     the box that holds the forwards until sshd drops it, up to about 90 seconds. So the keeper
     waits `-ReleaseGraceSeconds` (95 by default) first, and logs `grace seconds=<n>`. When a fast
     failure's backoff also applies, it waits the longer of the two, never their sum. This covers
     a holder the keeper stopped because its lease ended too. Only a keeper that has had no holder
     starts one at once.
   - **The keeper never starts a host** (from v1.20, D252 A10). While a host with a ready lease is down, it
     logs one `waiting` line and tries at every interval, so the board is back within about a minute of
     the host being up, or two when the host was down for a moment only or is slow to start.
   - **No error ends the keeper.** It logs the error and carries on at its next interval, so only
     bad arguments or a killed process can stop it.
   - **Once v0.08 is installed, the keeper also starts the guard**
     ([A host's life](#a-hosts-life)); a stopped keeper stops it too, and each host then bounds
     itself by its horizon.
   - **A crashed keeper is started again within about a minute** by the task's second trigger,
     which repeats every minute, indefinitely, from registration (E0.02-T04-S02, D30). With
     `MultipleInstances IgnoreNew`, a firing while the keeper runs is ignored. The task's
     RestartCount did not restart a keeper whose action exited non-zero in E0.02-T03-S01, so the
     repeating trigger, not RestartCount, is what brings a crashed keeper back (D30). The crashed
     keeper's holder keeps running meanwhile, and the new keeper adopts the recorded holder. The
     task runs only while Terry is logged on.
   - **One keeper runs at a time** (E0.02-T05-S01, D30). `-Watch` holds
     `board-holder-keeper.lock`, in the state folder, for its whole life. A second keeper, such as
     one the task's next firing starts, logs `<time> another keeper is running pid=<n>` and exits 0
     at once, without a pass. The lock is released when the keeper's process ends for any reason,
     a kill included. A one-pass run does not use it.
   - **End in Task Scheduler stops only the launcher** and leaves the keeper's process running; the
     next firing's keeper then exits on the lock and does not loop beside it (E0.02-T04-S03,
     E0.02-T05-S01). The first keeper keeps the board held meanwhile, and each firing logs one
     `another keeper is running` line, one a minute, until that keeper is stopped. To stop the
     keeper, its process (`agentspace-keeper.exe`) MUST be stopped by its checked PID after the
     task is ended. To keep it stopped, the task MUST also be disabled (`Disable-ScheduledTask`) or
     removed with `-Uninstall`; `-Uninstall` ends the task the same way, so its keeper's process
     MUST still be stopped by PID. A re-registration is refused while a keeper runs, for the same
     reason ([keeper.md, Stopping and starting the keeper](docs/keeper.md#stopping-and-starting-the-keeper)).

   Only one connection on the box can hold the forwards (D12), so the holder exits rather than
   run without them when another connection already has them. An interactive `ssh <alias>` that
   holds them needs no holder. On the box, `localswim board list` checks the board; the wrapper
   refuses with a stop-and-report message when it is unreachable.
5. **The project SHOULD release the lease when work ends.** From v1.25, it MUST first
   [check which disks to keep](#keeping-a-data-disk). With a checkout on a data disk, the laptop
   command below takes the disk's name. The caller MAY omit the option only when it needs no
   data disk kept.

   ```bat
   agentspace lease release <id> --retain-data-dir <name>
   ```

   It deletes the alias file and the lease's key folder and leaves the `Include` line. It does
   not revoke the certificate
   ([D10](docs/decisions.md#d10-releasing-a-lease-does-not-revoke-its-certificate)). **Once
   v0.08 is installed, it ends every ssh client on the laptop whose destination is the lease's
   alias, the keeper's holder included, before it deletes the alias**
   ([D59](docs/decisions.md#d59-a-release-ends-the-leases-own-connections-on-the-laptop); its
   exact behavior is [lease-api.md](docs/lease-api.md)'s and [driver.md](docs/driver.md)'s), and
   the host drops each ended session about 90 seconds later. **Archiving a desktop-app session
   does not close its SSH connections** (E0.02-T03-S01); the release ends them, and no session
   keeps a host up once it has no live lease. **Releasing a host's last live lease asks that
   host to stop at once** (D153 F3, D158, D259 H10), and the guard stops
   it within 25 minutes of the release if that stop was not made
   ([A host's life](#a-hosts-life)). A desktop SSH environment whose host is the
   lease's own alias SHOULD then be removed, since that alias no longer exists; one whose host is
   the host's stable alias SHOULD be kept (step 3). A checkout on a deleted disk is gone.

   **Once v0.11 is installed, the ProxyCommand refuses the alias of a lease that is released, expired, unsatisfiable or pending**, with exit 1 and no connection, so a client that kept the alias's ProxyCommand line after the release, as the desktop app does, cannot connect through it again (#0229; [operator.md, A lease that is not ready (#0229)](docs/operator.md#a-lease-that-is-not-ready-0229)).

   **A closed holder keeps its forwards on the box for about 90 seconds.** The Session Manager
   tunnel does not tell sshd that the client has gone, so the box drops a dead holder's session,
   and frees 8811 and 53147, about 90 seconds after the session goes quiet (D12's 0.02.T1.1
   finding, card #0044). A new holder started before then exits under `ExitOnForwardFailure`, so
   the keeper retries it with backoff. Only a session still holding them after 2 minutes is cleared by hand:
   it MUST be cleared as D12's E3.03 finding says.

**Between the steps, both [renewal](docs/lease-api.md#agentspace-lease-renew) and
[proof of life](docs/using-agentspace.md#proof-of-life) matter.**
- **A lease MUST be renewed before its `expires_at`** when the work will outlast it:
  `agentspace lease renew <id>`. Nothing renews a lease on its own, and an expired lease cannot be
  renewed.
- **A lease needs proof of life.** A host with no proof for an hour has every live lease on it
  released by the keeper, and powers itself off ([A host's life](#a-hosts-life)). The host's own
  proof is any session's work on it, Claude Code's or, from v1.14, Codex's (D197), a stamp of
  `agentspace-touch` (`agentspace-touch -- <command>` for a long quiet job), a Linux host's SSH
  connection, and its boot; the keeper also counts a
  `lease touch`, a `create` or a `renew` of the host's leases. **From v1.08 a `lease touch` or a
  `renew` of a `ready` lease on a Linux host also makes one ssh connection to it** (D171 G4), which
  the host reads as proof and which starts a stopped host; a host it cannot reach is one warning
  on stderr. **From v1.15 they do so for a `ready` `windows/amd64` lease too**, where the connection
  runs the host's stamp program (D206 W4a). **The host still never reads a `create`'s record**, nor a
  `touch` of a `pending` lease, which reaches no host (D158 U8): a host
  whose only proof for an hour is one of those stops itself while its lease stays live, and the next connection through
  the lease's alias starts it again, so a long command during which no session writes MUST run
  under `agentspace-touch --` on the host.
- **A project uses `agentspace project show` for the host's state** and asks agentspace's keeper
  for a boot disk grow or a host check.

#### Measure a turn

RFC 2119 keywords; the capitals are load-bearing.

How a project's agent measures the CPU and memory of a turn on its lease
([D33](docs/decisions.md#d33-v003-measures-each-agent-sessions-process-tree-split-into-the-session-and-its-tool-calls)).
It is written for any project; agentspace is only the first to use it. Two tools do it:
`agentspace-sample` records every Claude Code session on the box and, from v1.14, every Codex one, and
`agentspace-footprint` summarizes the record. **Both are on Linux hosts alone**: a turn on a
Windows host cannot be measured this way.

- **A turn is the work between `start` and `stop`.** It MUST run in Claude Code or Codex sessions on the
  box, over `ssh <alias>` or the desktop app's SSH environment (lease step 3). A session on the
  laptop is not recorded, so the agent that runs the steps below from the laptop is not part of
  the measurement.
- **The record covers every such session on the box, every project's.** Each session row
  is labelled with the last folder of its cwd and the first 8 characters of its `session` id,
  such as `myproject 41872-35`. A session whose working directory cannot be read is recorded
  with cwd "", and agentspace-footprint labels it `?`. The project's own rows are the ones
  whose folder is its checkout, and `--json` lists each session's cwd in full.
- **Interactive Codex on the box shares one session**, whose row is `Codex shared <the first 8 characters
  of its ID>` and names no folder, so one project's part of it cannot be told from another's. A `codex
  exec`, and a terminal started so that it runs alone, have rows of their own (D197 M1;
  [docs/footprint.md, "Which Codex process is which"](docs/footprint.md#which-codex-process-is-which)).
- **The host and concurrency figures are box-wide.** They include other projects' sessions, the
  sampler, and work outside any session. A project MUST read its turn from its own session rows,
  or make sure no other project's session runs during the turn.
- **`<alias>` is the lease's `ssh.host_alias`** (lease step 1). **`<run>` is a name the agent
  picks**, which MUST match `^[a-z0-9][a-z0-9-]{0,63}$` and MUST be new for every measurement,
  such as `myproject-t05`.
- **A third tool, `agentspace-agents`, divides each session's tool calls among its agents**, from
  the same record and the sessions' transcripts. It joins each session to a transcript its lines
  name. When they name none it can use, it looks for one by working directory and time, and a note
  says so. **When Codex worked in the turn, it MUST be given Codex's session files too**, on the box as
  `--codex ~/.codex/sessions --codex ~/.codex/archived_sessions`; without them it counts none of
  Codex's agents, and a note says so. It leaves out the lines of a session that has ended
  ([docs/footprint.md, "Measure a new project"](docs/footprint.md#measure-a-new-project)).

Before step 1:
- **The lease MUST be created** (lease step 1), and its `expires_at` MUST leave the turn plus a
  margin, since the host is stopped a grace after it ([A host's life](#a-hosts-life)). `--for`
  MUST end before `expires_at`, and SHOULD be the turn's expected length plus about half again:
  when the alias goes, the record is stranded on the box, where only a new lease reaches it.
- **Both tools are installed on the box by agentspace's `sync`, which agentspace's architect
  runs.** A project's agent MUST NOT run `sync`. When a tool is not found on the box, the agent
  MUST report it to agentspace's architect.
- **From Git Bash, `ssh` and `scp` MUST be called by full path**, as in lease step 3.
  `/c/Windows/System32/OpenSSH/ssh.exe` is Git Bash's spelling of
  `C:\Windows\System32\OpenSSH\ssh.exe`. From cmd or PowerShell, plain `ssh` and `scp` are the
  same programs. Every command below passes `-o BatchMode=yes`, so a refused login fails at once
  and MUST NOT be retried in a loop.

The steps MUST run before lease step 5, because the record has to be fetched first.

1. **Start the sampler** before the turn starts, with a `--for` that fits the turn (here 3 hours):

   ```bash
   /c/Windows/System32/OpenSSH/ssh.exe -o BatchMode=yes <alias> "agentspace-sample start <run> --for 3h"
   ```

   It starts the sampler detached, so it keeps running after this connection closes, prints the
   record's path (`~/agentspace-samples/<run>.jsonl`) and the sampler's PID, and exits 0. The
   other defaults suit a turn: a sample every 2 seconds, and the default match. Without `--for`
   the deadline is 8 hours away. They MAY be changed with `--interval <seconds>` (0.5 to 60),
   `--for <duration>` (`30m`, `8h` or `90s` style; above 12h is refused) and `--match <regex>`.
   - **Exit 2** means the record already exists, a sampler is already running (one runs on the
     box at a time), or an argument was refused; the message on stderr says which. For an
     existing record, the agent MUST pick a new `<run>` and repeat step 1. For a running sampler,
     it MUST run `agentspace-sample status` the same way, MUST NOT stop a run it did not start,
     and MUST wait for that run to end or ask agentspace's architect.
   - **Exit 1** means that no sampler is recording the turn. The agent MUST report the message and,
     for a failed write or a disk under 128 MiB free, also what the journal says on the box
     (`journalctl -t agentspace-sample`), as in step 4. The message says which of two things
     happened:
     - **The sampler did not start:** it exited, or wrote no start line within 15 seconds and was
       stopped. The message names `~/agentspace-samples/<run>.error` when the sampler left one, and
       the journal when it could not write its record or the record's disk had under 128 MiB free.
     - **The sampler started and then ended early:** a write to the record failed, the record's disk
       fell under 128 MiB free, the sampler met an unexpected error, or it was killed. When the
       record has no end line, the message names `~/agentspace-samples/<run>.error`, or the journal
       when there is no such file; for a kill it names the signal instead. It also names the partial
       record, which the agent MUST report as partial. To start again, the agent MUST use a new
       `<run>`, since `start` refuses an existing record with exit 2.
   - **`--match` is a Python regex**, searched in each process's full command line with NUL bytes
     read as spaces. The default, `^(?:\S*/)?(?:claude|ccd-cli/[^/\s]+)(?:\s|$)`, matches a
     process whose first argument is `claude` or a path ending in `/claude`, and a desktop-app
     session's `~/.claude/remote/ccd-cli/<version>`. A summary with no session rows means
     the match missed, and the agent MUST NOT read it as a zero footprint.
   - **After `start`, the agent MUST confirm that a backgrounded stub orphan shows up in its
     session's tools:** a tool call in the measured session that leaves `sleep 60` running in the
     background and returns at once, then `tools.orphan_procs` of at least 1 on that session's
     next line of the record. Such an orphan is attributed by the `CLAUDE_PID` in its environment,
     which is undocumented Claude Code behaviour, seen in desktop-app sessions; without it, the
     sampler's other attribution tiers (A to C: the live tree, a process held at an earlier
     sample, and the session ID of a session leader it saw) still hold. When the stub orphan is
     not counted, the agent MUST say so in its report, since that session's orphaned work is then
     missing from its figures.
   - **A session's work is recorded after the session ends, until that work does** (from
     `agentspace-sample 3`, the `sampler` on the record's first line). Its lines then carry
     `"ended": true`, and stop once none of its processes is alive
     ([docs/footprint.md](docs/footprint.md#an-ended-sessions-lines)).
2. **Confirm it is running:**

   ```bash
   /c/Windows/System32/OpenSSH/ssh.exe -o BatchMode=yes <alias> "agentspace-sample status"
   ```

   It prints the running sampler's run, PID, samples so far and deadline, or
   `No sampler is running.`, and exits 0 either way. The agent MUST wait at least one interval
   (2 seconds by default) between two calls, and the samples so far MUST rise. When they do not,
   the agent MUST report it and MUST NOT start a second sampler.
   - **`No sampler is running.` before `stop` means the sampler ended by itself**: at its
     deadline, or early, with the end reason `disk-floor` or `write-failed` (step 4). The agent
     MUST run step 4, which names the reason.
3. **Run the turn.** The agent SHOULD note the box's time at its start and at its end, which
   gives `--from` and `--to` their values in step 6:

   ```bash
   /c/Windows/System32/OpenSSH/ssh.exe -o BatchMode=yes <alias> "date -Iseconds"
   ```
4. **Stop the sampler** as soon as the turn is over:

   ```bash
   /c/Windows/System32/OpenSSH/ssh.exe -o BatchMode=yes <alias> "agentspace-sample stop <run>"
   ```

   The sampler writes its end line within one interval. `stop` waits up to three intervals,
   prints the end line's reason, and exits 0. It does the same for a run that has already ended,
   such as at its deadline.
   - **The end reasons are `stop-file`, `deadline` and `signal`, and two early ones:**
     `disk-floor`, when the record's disk fell under the sampler's floor of 128 MiB free, and
     `write-failed`, when a write to the record failed. For an early one, `stop` prints a second
     line, `The record is partial: the sampler ended early, at <h:mmam>.`, and still exits 0. The
     agent MUST report the record as partial, with that time, and what the journal says on the
     box (`journalctl -t agentspace-sample`).
   - **Exit 1** means the record has no end line: the sampler still runs, or was killed, or the
     record was deleted during the run, which the message says. A message for a sampler that
     exited with no end line names its `.error` file, or, when it left none, the journal
     (`journalctl -t agentspace-sample`). The agent MUST wait one more interval and run
     `status`. If the sampler still runs, the agent MUST end it with `kill <PID>`, the PID that
     `start` printed and `status` shows, which writes the end line with the reason `signal`, and
     MUST report it. A record with no end line is still summarized, and `agentspace-footprint`
     says so.
   - **Exit 2** means no record has that `<run>`.
   - **The sampler also ends by itself at its deadline**, with its end line. A forgotten one runs
     until then, or until the host stops. It is no proof of life: `start` runs it detached, not
     under `scripts/heavy-gate.sh` or `agentspace-touch`, and its CPU work is no longer read (D156
     T8), so it does not keep the host up, and a host with no other proof stops 60 minutes after
     its last one, ending the record early. A `--for` much longer than the turn SHOULD NOT be
     given.
5. **Fetch the record to the laptop**, after `stop` and before the lease is released. The agent
   MUST `cd` to the folder that is to hold the record first, and give `.` as the destination:

   ```bash
   /c/Windows/System32/OpenSSH/scp.exe -o BatchMode=yes <alias>:agentspace-samples/<run>.jsonl .
   ```

   The path after the alias is relative to the box's home. The record stays on the box too, also
   after the lease is released.
6. **Summarize it:**

   ```
   agentspace-footprint <record.jsonl> [--from <ISO 8601>] [--to <ISO 8601>] [--json]
   ```

   - **On the laptop**, from the folder the record was fetched to, the one form that works in
     cmd, PowerShell and Git Bash is:

     ```
     uv run --no-project --python 3.15 python C:/Projects/agentspace/box/system/agentspace-footprint <run>.jsonl
     ```

     The script is in agentspace's main checkout, `C:\Projects\agentspace`, where one exists. A
     project without that checkout MUST summarize on the box instead, over the lease and before
     it is released, which needs no fetch:

     ```bash
     /c/Windows/System32/OpenSSH/ssh.exe -o BatchMode=yes <alias> "agentspace-footprint agentspace-samples/<run>.jsonl"
     ```
   - **`--json`** prints one JSON object instead of Markdown, with the keys `run`, `host`,
     `sessions`, `concurrency` and `notes`.
   - **`--from` and `--to`** keep only the samples inside that window, both ends included. Each
     MUST carry a UTC offset, such as `2026-11-18T01:45:00-08:00`, the form `date -Iseconds`
     prints in step 3. The agent SHOULD use them when the sampler ran longer than the turn.
   - **Exit 0, or 2 with a message on stderr** for a missing file, a record with no valid start
     line, or bad arguments, such as a `--from` or `--to` without a UTC offset. A malformed line
     is skipped and counted in the notes, never fatal. A record with no end line is summarized up
     to its last complete line, and the notes say so.

   The output gives:
   - **A header:** the run's span, its samples, its interval, and the sampler's own overhead.
   - **The host:** CPU cores busy, memory used and swap used in GiB, and the swap's total. A
     record that holds no swap gives `-`, as the notes say.
   - **One row per session:** its own process and its tools, apart, each as CPU cores and PSS in
     MiB, with the most tools processes at once. The own-process figures, the times seen and the
     Samples column come from the session's live lines. The tools figures include the work done
     after the session was last seen, which a record from `agentspace-sample 3` keeps in `ended`
     lines.
   - **The concurrency:** the most sessions alive at once, and the sum of every session's tools
     CPU and PSS at each sample, ended sessions' work included.
   - **The notes:** skipped lines, clamped negative differences, gaps and a missing end line. The
     Markdown also names each session whose work went on after it ended, with when it was last seen
     working; says when the record holds no swap, or leaves some samples out of the swap figures;
     and says when the sampler ended early (`disk-floor` or `write-failed`), and the time its
     record stops.

   Every CPU, memory and swap figure is given as peak, p95 and p50, except the swap total, which is
   the largest seen. The tools processes and the most sessions at once are given as peak only.

### A host's life

RFC 2119 keywords; the capitals are load-bearing.

**This section is v0.08's, and holds once v0.08 is installed** (E0.08-T05-S01, #0186). Until then
no guard runs, no host holds a lease horizon, the backstop stops a host after 3 hours averaging
under 1% CPU, a release ends no connection, and every host a turn starts is stopped at its close
(D51).

**A host runs only while it has a live lease** (D259 H10,
[D56](docs/decisions.md#d56-a-host-runs-only-while-its-project-holds-a-live-lease-the-laptops-guard-stops-it-otherwise),
[D57](docs/decisions.md#d57-a-host-bounds-itself-by-its-lease-horizon-while-the-laptop-is-away),
[D58](docs/decisions.md#d58-the-cloudwatch-backstop-stays-lengthened-from-3-hours-to-24),
[D60](docs/decisions.md#d60-status--all-is-the-one-command-that-lists-every-host-with-its-live-leases)).
A live lease explains its host whatever the host is doing, a quiet lease with no session and no
CPU work included. What counts as a host's live lease, its last lease end and its horizon is
[state.md, Live leases and the lease horizon](docs/state.md#live-leases-and-the-lease-horizon)'s.
**A lease counts only for the host it names.** Two hosts of the same project and platform start,
resize and stop independently. Work on one proves no life on the other.

**From v1.05 (#0434; D153) a lease means a running host, and a lease needs proof of life.**
[docs/using-agentspace.md](docs/using-agentspace.md) is the guide that tells a project what that
asks of it:
- **A lease is `ready` only when its host takes SSH now** (F1): the host is running and its
  boot-time patch run has finished. The first live lease on a host is `pending` while the host
  starts. The `--wait` switch on `create` and `get` polls it (F2). A later lease on the same
  host can be `ready` at once when the host already meets it.
- **Releasing a host's last live lease stops that host alone.** The CLI asks for the stop as the
  release ends and never waits for it. A new live lease on that host prevents the stop. A
  provisioning run still under way checks again when it ends and stops the host if no lease holds it
  (D252 A9, D253 T6).
- **Holding a lease costs a running host** (F8), so a lease that is no longer needed SHOULD be
  released at once.
- **A host with no proof of life for 60 minutes has every live lease on it released, and powers
  itself off** (F10, F13, F14). Proof is any Claude Code or, from v1.14, Codex session's work on
  the host, a stamp of `agentspace-touch`, a Linux host's SSH connection and its boot, and the keeper
  also counts the time a `lease touch`, a `create` or a `renew` recorded
  ([operator.md, The proof of life](docs/operator.md#the-proof-of-life); [keeper.md, The idle
  backstop](docs/keeper.md#the-idle-backstop)). **The keeper releases; it stops no host.** A
  resident lease is no exception, and an open session and CPU work are not proof: a connection
  stamps once, when it is made. **The host never reads a recorded `create`, nor a `lease touch` or
  `renew` that reached no host** (D158 U8), so a host whose only proof for an hour is one stops
  itself while its lease stays `ready`, and the next connection through the lease's alias starts it
  again (D153 F6). **A `lease touch` and a `renew` of a `ready` lease each make one ssh connection
  to the host**, on a Linux host from v1.08 (D171 G4) and on a `windows/amd64` host from v1.15,
  where the connection runs the host's stamp program (D206 W4a). It stamps the host's own proof,
  so those two reach the host's stop; a `pending` lease and a failed connection keep the gap.

Four things stop a host:

| Stop | Where it runs | When |
|---|---|---|
| The last release | The laptop, the lease CLI | At the release of the host's last live lease, asked at once and not waited for (D153 F3; D158) |
| The guard | The laptop, while the keeper runs | Within 25 minutes of the host's last live lease's end, by release or by expiry |
| The idle check | The host | 60 minutes after the host's newest proof of life, a stamp of `agentspace-touch`, a transcript line, from v1.14 Codex's work (D197), or the boot, with no patch run (D153 F14; it was 480 minutes with no session and no CPU work from D137); and, past the host's lease horizon plus the grace, at the first check with no session and no patch run, whatever its CPU is doing |
| The backstop | CloudWatch | After 24 hours averaging under 1% CPU, for a host whose idle check has died |

- **The guard is `agentspace-operator guard`**
  ([operator.md, guard](docs/operator.md#guard)). The keeper starts it at its first pass and then
  at most once every 5 minutes, never while one runs
  ([keeper.md, Starting the guard](docs/keeper.md#starting-the-guard)). In one
  run it reads `hosts.json`, the lease state file and every host's EC2 state, and stops each
  running host that no live lease explains, as `down -Host` stops it, once the grace has passed
  since the later of the host's launch and its last lease end. It never stops a host
  whose provisioning run is under way.
- **The grace is 15 minutes, a constant** (Terry, 2026-11-21). With up to 5 minutes until the next
  guard run and the rest for the stop itself, a host is `stopped` within 25 minutes of its last
  live lease's end. A host started with no lease at all is stopped within 25 minutes of its launch.
- **A stopped host stays `ready`** in the host registry. **The next lease for that name is
  `pending` while a provisioning run starts the host**, and is `ready` once the host takes SSH; a
  connection through the alias of a lease that is still `ready` on a host stopped meanwhile starts
  it again (D153 F1, F6).
- **From v1.26 the guard can put the boot disk away as a snapshot** after observing the host
  stopped for 24 hours with no live lease. The next lease restores it on the same machine before
  startup, including the home folder, tools, sign-ins and SSH host keys. This works on both sets of
  data disk terms and needs no flag. The [contract](docs/using-agentspace.md#the-contract) gives the
  extra start time measured on test hosts. The keeper can check [where the boot disk is](docs/operator.md#a-boot-disk-that-is-away)
  with `agentspace-operator status -All` without starting anything.
- **Retirement permanently deletes that host's boot disk, its snapshots, sign-ins and files.** The project MUST
  save its work off the host, ask agentspace's keeper to remove its data disks while a ready lease
  still holds it, then release its leases there and request retirement. Other hosts are unaffected.
  Only agentspace's keeper MAY retire it, on Terry's word. The keeper uses
  `agentspace-operator retire -Host <project>.<hostname> -Platform <os/arch> -Confirm <host name>`.
  The confirmation is the full `Host` value from `status`, for example
  `<project>.linux-arm64.nightly-build` for `-Host <project>.nightly-build`
  ([operator.md, retire](docs/operator.md#retire)). A live lease or a data disk there blocks retirement.
  Nothing retires a host automatically.
- **Each guard run sends every running host its lease horizon, or its launch time when that is
  later**, in short the latest `expires_at` among its own live leases, which the host keeps
  until its next boot ([operator.md, guard](docs/operator.md#guard)). With the laptop off or
  asleep, the guard cannot run. The host stops itself after 60 minutes without proof of life.
  Even with proof, it stops at the first 5-minute check after its horizon and the grace period have
  passed and its last session or patch run has ended. A newly booted host has no horizon until the
  next guard run. Until then, only the proof stop applies (D153 F14).
- **`agentspace-operator status -All` shows each host's `Hostname` and `Last used`** (D259 H13).
  The latter is `now` for a live ready lease, the local time the last such lease ended, or `never`.
  Pending and unsatisfiable leases do not count as use. `Leases` counts live leases. For a running
  host without one, `Guard` gives `unexplained` and the stop time. When the lease file cannot be read,
  the command omits `Last used`, `Leases` and `Guard` and says why ([operator.md, status](docs/operator.md#status)).
- **The guard logs to `%USERPROFILE%\.agentspace\guard.log`**: one line for each host it stops,
  finds unexplained, or fails on, a failed horizon send included, and nothing for a host that is
  explained or stopped. A run whose AWS call fails, an expired sign-in included, logs that and
  stops nothing. So does a run that cannot read the lease state file, or finds it missing or
  invalid: a missing lease file is never taken as no leases, so a lost `leases.json` never costs a
  working agent its host. The file's form is
  [state.md, The guard's files](docs/state.md#the-guards-files)'s, and each line's text
  [operator.md, guard](docs/operator.md#guard)'s. An unexplained host is reported there and by
  `status -All`, and nowhere else (Terry, 2026-11-21): nothing reaches his phone, since the guard
  stops it on its own.
- **Every start a program asks for is logged to `%USERPROFILE%\.agentspace\start.log`**: one line
  right before each `ec2 start-instances`, with the time, the host's name, the program
  (`agentspace-operator` or `agentspace-ssh-proxy`), the kind of alias, whether the call was nested,
  and the image names of the processes above the program, never a command line. A line says a start
  was asked for, not that it worked, and a start that CloudFormation makes gets none. A line that
  cannot be written is dropped, and the start goes on. The file's form is
  [state.md, The start log](docs/state.md#the-start-log)'s.
- **Nothing renews a lease on its own.** A lease ends at its `expires_at` unless whoever holds it
  renews it
  ([D24](docs/decisions.md#d24-a-leases-ttl-is-8-hours-by-default-at-least-1-minute-and-at-most-24-hours)),
  and its host is stopped by the guard within 25 minutes of the host's last lease end. Whoever
  needs a host past its lease's `expires_at` MUST renew the lease before then. Sessions open at expiry stay open, since a certificate is checked
  only at login, and end when the host stops. The architect's turns SHOULD give a dev lead's lease
  a TTL that covers the turn, and renew it when a turn runs long.
- **Work on a host by hand MUST be done under a live lease on that host**: the sign-in below, a
  `sync`, `grow` or `bootstrap` run by a person, and any direct session. Without one, the guard
  stops the host within 25 minutes of the later of its launch and its last lease end,
  whatever is running there. **A project's sessions run no operator command at all** (D153 F9,
  D155): `sync`, `grow` and the rest are agentspace's keeper's, asked of it.
- **Every host is guarded alike** (Terry, 2026-11-21), swimcoach's included (D128).

### A host's name in the console

RFC 2119 keywords; the capitals are load-bearing.

**From v1.23 the EC2 console shows the project, system, hostname and optional lease label** (D259 H8).
For example, `agentspace - project: swimcoach - Linux/arm64 - architect - #0553` includes
`--host architect` and `--label 0553`. Without a label the name ends in `architect`.
The instance also has the tag `agentspace` with the value `true`.

- **A label describes the lease's work.** It can be a ticket, a ticket with a word behind it
  or a keyword ([lease-api.md, Label](docs/lease-api.md#label)). The newest ready lease with a
  label supplies it. With no ready lease, the newest pending one with a label supplies it.
- **`--for` changes the displayed project.** The [Windows test fleet](docs/windows-tests.md#the-fleets-life)
  uses `--project agentspace-tests --host 0660-win-11-tests --for agentspace --label 0660-win-11`
  for host 11 of #0660. A trial of a pushed commit's own programs keeps a separate throwaway project.

- **It is set after each deploy, and each time a lease becomes `ready`.** A host that has had neither since v1.15 was
  installed shows the name its stack gave it, such as `agentspace-host-swimcoach`. A stopped host keeps its name, and a
  released lease's label stays until the next of the two.
- **It is for a person to read.** It is not a name to connect to, no program finds a host by it, and two hosts MAY have
  the same one.
- **A name set by hand in the console stays until that host's next deploy or ready lease.** So none needs setting by hand.
- **A name that could not be set is one warning**, and fails nothing.

[operator.md, The host's name in the EC2 console](docs/operator.md#the-hosts-name-in-the-ec2-console) has the whole of it.

### Memory in the console

RFC 2119 keywords; the capitals are load-bearing.

**Once E1.0-T00-S03 (#0287) is installed, a host's memory is in the EC2 console**
([D120](docs/decisions.md#d120-memory-in-the-ec2-console-the-cloudwatch-agent-on-every-host-as-v10s-t00-s03-0286),
[D121](docs/decisions.md#d121-t00cs-pins-the-cloudwatch-agents-version-seams-and-failure-rule)).
EC2's own metrics come from the hypervisor, which sees CPU, network and disk traffic but not
memory, so each host runs the Amazon CloudWatch agent, which publishes from inside the host to the
`CWAgent` namespace that the console's Monitoring tab includes.

- **Where to look:** the EC2 console, the instance, its Monitoring tab. The agent's metrics appear
  there beside EC2's own, dimensioned by `InstanceId`, within about 5 minutes of the `sync` that
  installs the agent, and then one point a minute while the host runs. A stopped host sends
  nothing, so its graph has a gap, as EC2's own do.
- **What a Linux host sends, every 60 seconds:** `mem_used_percent` (memory in use) and
  `swap_used_percent` (0 on Ubuntu's image, which has no swap), each by `InstanceId` alone; and
  `disk_used_percent` for the root filesystem, `/`, by `InstanceId`, `path` and `fstype`.
- **What a Windows host sends, every 60 seconds:** `Memory % Committed Bytes In Use`, and
  `LogicalDisk % Free Space` for `C:`, each by `InstanceId` and the agent's own Windows
  dimensions. Windows hosts have run since 2026-12-25, and nobody has yet looked at whether their
  metrics arrive (D120).
- **Nothing else:** no logs, no process lists and no CPU of its own (EC2 already gives CPU).
- **What it costs:** about $0.30 a month per metric per host, for a host that runs all month: about
  $0.90 for a Linux host (three metrics) and $0.60 for a Windows host (two). CloudWatch's free tier
  covers the account's first 10 custom metrics, so the first few hosts' metrics cost nothing while
  the account stays within it. The agent's one `PutMetricData` request a minute, about 43,800 a
  month per host, is inside the free tier's million requests.
- **What it may do:** the host's role gains one statement, `cloudwatch:PutMetricData` on `*` with
  the condition that the namespace is `CWAgent` (D120): it writes metrics to that namespace alone,
  and reads nothing. The first `deploy` of each stack after the install adds it, and changes
  nothing else.
- **It never keeps a host awake**: the idle check finds a host with nothing but the agent running
  idle, as it found it before (D78, D120).
- **The version is pinned, as PowerShell 7's is**: one version with each package's SHA-256,
  checked before it installs, and moved only by a pull request
  ([operator.md, Which CloudWatch agent a host gets](docs/operator.md#which-cloudwatch-agent-a-host-gets)).
  The agent takes about 250 MB of a host's disk.
- **A failed install never fails `sync`**: `sync` prints
  `install.sh: warning: the CloudWatch agent was not set up: <reason>; ...` (or `install.ps1:` on
  Windows), the host stays usable, memory is not reported, and the next `sync` tries again (P4).
  A person who sees the warning SHOULD run `sync` for that host again once the reason is fixed.
- **How long it can hold `sync`**: `sync` has no time limit of its own, so the step bounds what it
  can stop safely (D121, as amended). On Linux the whole download is limited to 600 seconds, the
  wait for dpkg's lock to 300, and the agent's control tool's apply to 130
  (`timeout -k 10 120`): 1,030 seconds at most for the bounded parts, plus the package's install,
  which is not bounded. On Windows the download's connect is limited to 600 seconds and, under
  PowerShell 7, any stall to 60, not the whole body, so a slow but steady download finishes, and
  that is accepted; the control tool's apply is limited to 120, a stopped control tool is given up
  to 10 seconds to end, and the service is then waited for up to 30 seconds to read `Running`:
  about 760 seconds for the bounded parts, plus the download's steady transfer and the package's
  install. The control tool's own output is dropped on both. The package's install itself is never
  stopped, since a killed dpkg leaves the package database half-configured and killing `msiexec`
  does not stop Windows Installer's install, so it takes as long as it takes; the architect's live
  check measures it ([operator.md, sync](docs/operator.md#sync)).

### Signing in on a new host

RFC 2119 keywords; the capitals are load-bearing.

**A host the operator made for a project is `ready` for leases before any tool on it is signed in**
(D52; `ready` means a connection is expected to succeed, not that an agent can work there yet). This
procedure is done by hand, once per new host, by Terry, on his laptop. **From v1.10 it needs almost
no sign-in** (D181 G1 to G8, closing card #0009):
- **Claude Code needs none**: the desktop app signs each SSH session in itself. **A host needs Claude
  Code's own sign-in only for a script or hook that runs `claude` there**, and then step 5 signs it
  in.
- **Every new Linux host starts with Codex signed out.** Terry signs in by hand once on each host
  where Codex runs (D259 H14). A test host that never runs it needs no sign-in. The laptop's
  `uv run scripts/sign-in-hosts.py` offers Terry sign-in on each Linux host with a ready lease.
  An agent MUST use only its `--check` mode (D229 H10). Step 5 gives the single-host procedure.
- **gh and git use the project's GitHub token on a Linux host**, once it is stored on
  the laptop, by `agentspace project create` at a console or by `agentspace-operator github-token
  -Project <project>` (D181 G4, D191 P6): the token push puts it on the host at the next connection,
  and the host's `gh` and `git` wrappers use it
  ([operator.md, A Linux host's files](docs/operator.md#a-linux-hosts-files)). Until then, gh is
  signed in by hand at step 5.

The operator's provisioning run ends by printing where it is:
`If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this
host once, by hand, under a lease: see "Signing in on a new host" in the agentspace README.`
(architect, 2026-11-21, for v0.08-T01, worded for gh alone by D181 G1; an operator from before
v1.10 still prints the line it had). Only a run started by hand shows that line: a run
a lease starts is detached, its output goes to a hidden console that nothing reads, and its log is
its only record
([operator.md, provision](docs/operator.md#provision)).

**The example uses `architect` on `linux/arm64`.** For `architect-amd64` the keeper MUST use
`--host architect-amd64 --platform linux/amd64`, `-Platform linux/amd64` with `-Host <project>.architect-amd64`,
and `agentspace-host.<project>.linux-amd64` for SSH. For a different name on either platform the operator
uses `-Host <project>.<hostname>` with the matching platform. Its log folder is
`<project>.<os>-<arch>.<hostname>` and its operator alias is `agentspace-host.<project>.<os>-<arch>.<hostname>`
(D259 H7). A Windows host has [its own procedure](#signing-in-on-a-new-windows-host).

1. **The keeper MUST take a lease on this host first** and keep it live through step 8
   ([D56](docs/decisions.md#d56-a-host-runs-only-while-its-project-holds-a-live-lease-the-laptops-guard-stops-it-otherwise)).
   Without one, the guard stops the host within 25 minutes of the later of its launch and its
   last lease end, mid sign-in or not ([A host's life](#a-hosts-life)):

   ```bat
   agentspace lease create --project <project> --host architect --platform linux/arm64 --size m
   ```

   The full path, `%USERPROFILE%\.agentspace\bin\agentspace.exe`, is used until the install
   folder is on `PATH`. Its JSON gives the lease's `id` for step 8. A lease that would end before
   the sign-in does MUST be renewed before its `expires_at`, since nothing renews it on its own.
2. **Start once the host is `ready`**: its log,
   `%USERPROFILE%\.agentspace\hosts\<project>\provision.log`, ends `run done`, and step 3's
   `status -Host <project>.architect` shows the host `ready`. Only a project listed in
   `%USERPROFILE%\.agentspace\projects.json` gets a host (D54), and `agentspace project create
   <project>` adds one ([lease-api.md](docs/lease-api.md#agentspace-project-create); D191 P1).
   A lease for that host answers `pending` until its host is ready.
   - **A new host's first provisioning run waits out its first patch run itself**, in the set-up's
     `patch` step, up to 30 minutes, and then makes the host `ready` (#0163, fixed by v0.08, D61;
     shown live in [docs/runs/e0.08-t05-s01.md](docs/runs/e0.08-t05-s01.md), when the wait was in
     `sync`). Before v0.08 the run failed there and needed a second run (E0.07-T05-S01,
     [docs/runs/e0.07-t05-s01.md](docs/runs/e0.07-t05-s01.md), finding 2). A run that still ends
     `setup failed` is a finding. A `lease create` or `lease get` for that host starts the
     next run, at most one every 5 minutes from the last run's start (D48), or from v1.20 one a minute after
     a run that AWS had no host free for (D252 A1). From v1.20 the keeper program asks `lease get` for each
     live `pending` lease once a minute, so the next run comes by itself.
3. **Sign the operator's one-hour certificate:**

   ```bat
   %USERPROFILE%\.agentspace\bin\agentspace-operator.exe status -Host <project>.architect
   ```

   The full path is used until the install folder is on `PATH`
   ([The lease CLI](#the-lease-cli)). The certificate lasts an hour, so the same command MUST be
   run again after an hour, before any new `ssh` to the host
   ([operator.md, How the operator reaches a host](docs/operator.md#how-the-operator-reaches-a-host)).
4. **Connect:**

   ```bat
   ssh agentspace-host.<project>
   ```

   The alias `agentspace-host.<project>` is written by the provisioning run, and written again by
   any operator command given `-Host <project>.architect`, step 3's `status` included, whenever its bytes
   differ ([operator.md, How the operator reaches a host](docs/operator.md#how-the-operator-reaches-a-host)).
5. **Check gh at the host's prompt, and sign in only what still needs it:**
   - **With the project's GitHub token stored**, step 4's connection pushed it, and
     `gh repo view <owner>/<repo>` of the project's repository MUST work with no sign-in. gh SHOULD
     NOT then be signed in by hand: the token replaces it (D181 G2 to G4). A host that already had a
     hand sign-in keeps it until agentspace's keeper logs it out with `gh auth logout`, which revokes
     that sign-in's token, one host at a time, on Terry's word, once gh and git work there with the
     project's token (D181 G8).
   - **With no token stored**, sign gh in by hand: `gh auth login`, HTTPS and the web browser, as
     [Signing the tools in](#signing-the-tools-in) gives it.
   - **Claude Code**, only for a script or hook that runs `claude` on the host: `claude`, then its
     URL-and-code option.
   - **Codex**, only on a host that runs it: `codex login --device-auth`, which prints a link and a
     one-time code for the laptop's browser, then `codex login status` to check it
     ([codex-on-a-host.md, Signing Codex in](docs/codex-on-a-host.md#signing-codex-in)).
6. **Clone the project's checkout once gh works**, with the project's token or its sign-in, never
   before, since a private repository needs gh's credential (D52):

   ```sh
   gh repo clone <owner>/<repo> ~/<project>
   ```

7. **The host's laptop files are agentspace's and MUST NOT be edited by hand:** the operator's alias
   `agentspace-host.<project>` and its key. A new host adds nothing to Terry's `~/.ssh/config` but
   agentspace's `Include` line, when it is missing, and never writes his `known_hosts` (D47);
   agentspace's host keys are in `%USERPROFILE%\.agentspace\known_hosts`, written only by ssh,
   but for `agentspace-operator retire`'s removal of a retired host's lines (D104).
8. **Release the lease** once the check, any sign-in and the clone are done, with step 1's `id`.
   The operator MUST close step 4's connection first. This example uses only the boot disk.
   With data disks, the operator MUST [name those to keep](#keeping-a-data-disk) on release.

   ```bat
   agentspace lease release <id>
   ```

   The last release asks this host to stop at once ([A host's life](#a-hosts-life)).

### Signing in on a new Windows host

RFC 2119 keywords; the capitals are load-bearing.

**A Windows host is signed in as a Linux host is** (D52, above): by hand, once, by Terry, on his
laptop, under a lease (D56), and `ready` for leases before any tool on it is signed in. Claude Code
needs no sign-in there either, but for a script or hook that runs `claude` on the host, and Codex is
not on a Windows host (D181 G1). **gh needs no hand sign-in when the project's GitHub token is
stored on the laptop**, from v1.15, as on a Linux host (D206 K): the token push puts it in gh's own
sign-in file on the host, and git asks gh for it. Without a stored token, gh is signed in by hand.
This example uses a new host named `windows-build`. Terry connects as `agent` over the operator's alias,
`agentspace-host.<project>.windows-amd64.windows-build`. For an existing host named `gpu-desktop`,
the operator alias and folder still omit the hostname (D259 H5). A lease for it MUST include
`--gpu` to keep its GPU when starting it. How the host is made, and what its
files do, is [operator.md, Windows hosts](docs/operator.md#windows-hosts)'s. What differs from the
Linux procedure:
- **The user is `agent`**, the host's one local user, made by the first boot, in Administrators
  ([D95](docs/decisions.md#d95-a-windows-lease-logs-in-as-the-hosts-one-local-user-agent-by-an-agentspace-certificate-through-microsofts-openssh-server)).
  It MUST stay in Administrators: Windows Server 2025's `sshd_config` lets in only
  `administrators` and `openssh users`, so a host whose `agent` has left the group refuses every
  login.
- **The login shell is Git Bash**, Git for Windows's, set as sshd's `DefaultShell` by the
  bootstrap once it has installed Git, with PowerShell 7 on `agent`'s `PATH`
  ([D97](docs/decisions.md#d97-agent-windows-windows-server-2025-with-the-universal-c-runtime-in-place-of-a-libc)).
  Windows PowerShell 5.1 is the fallback if the desktop app's session fails under Git Bash, and the
  change then goes back to D97. Every command below that runs at the host's prompt is typed in Git
  Bash.
- **Codex is not on a Windows host** (D97), where a Linux host has it installed.
- **Sign-ins are kept as files in `agent`'s profile, readable by `agent`, Administrators and SYSTEM
  alone** (Q23, in [decisions.md](docs/decisions.md), closed by Terry on 2026-11-26): gh's token in
  its config file, `hosts.yml` in the folder that the machine variable `GH_CONFIG_DIR` names,
  `.config\agentspace\gh`, whether the token push or `gh auth login` wrote it (D206 K), and, on a host
  whose scripts run `claude`, Claude Code's own credentials file, `.credentials.json` in `.claude`. **A
  key-based logon cannot use the Windows Credential
  Manager** (D95): it has no password, so Windows gives it no saved credentials and no DPAPI. The
  spike's `cmdkey` was refused with "Credentials cannot be saved from this logon session.", DPAPI
  with "Access is denied.", and files written under `.claude`, `%APPDATA%\GitHub CLI` and
  `%USERPROFILE%\.config` were all still there at the next login
  ([docs/runs/e0.12-t01-s05.md, Question 4](docs/runs/e0.12-t01-s05.md#question-4-the-credential-manager-dpapi-and-files-q23)).
- **No patch run restarts the host while a session is open**, the sign-in's included (D96), and
  Windows Update installs nothing and restarts nothing by itself: the first boot, the bootstrap and
  every `sync` turn its own updates off, and the patch run at each start of the host is its one
  updater ([operator.md, Windows hosts](docs/operator.md#windows-hosts)).

1. **The keeper MUST take a lease on the Windows host** and keep it live through step 8
   (D56). Without one, the guard stops the host within 25 minutes of the later of its launch and the
   host's last lease end ([A host's life](#a-hosts-life)):

   ```bat
   agentspace lease create --project <project> --host windows-build --platform windows/amd64 --size l
   ```

   `l` is the smallest a Windows host takes from v1.20: 8 vCPUs and 32 GiB of memory (D249 W1). `--size xl` asks for at least
   16 vCPUs and 64 GiB, and is the smallest with a GPU, `--size 2xl` asks for at least 32 vCPUs and 64 GiB, and `--size 4xl`, the largest, for 64 vCPUs and
   128 GiB (D206 G4d, G4f). `--memory <GiB>` beside a size asks for more memory, from v1.16, and `--class m` or
   `--class r` is the older way ([Windows lease options](docs/lease-api.md#agentspace-lease-create)).

   The full path, `%USERPROFILE%\.agentspace\bin\agentspace.exe`, is used until the install
   folder is on `PATH`. Its JSON gives the lease's `id` for step 8. A lease that would end before
   the sign-in does MUST be renewed before its `expires_at`, since nothing renews it on its own.
2. **Start once the host is `ready`**: its log,
   `%USERPROFILE%\.agentspace\hosts\<project>.windows-amd64.windows-build\provision.log`, ends `run done`, and
   step 3's `status` shows the host `ready`. Only a project listed for `windows/amd64` in
   `%USERPROFILE%\.agentspace\projects.json` gets a Windows host (D91): `agentspace project create
   <project> --platform windows/amd64` adds a new project so, and agentspace's keeper adds the platform
   to a listed one on Terry's word (D191 P1, P5). The keeper MUST add it at the end of the entry's
   `platforms`, and MUST list `linux/arm64` before it when the entry had no `platforms`, since a
   platform's place still determines its old number for saved connections (D194, D259 H6,
   [state.md, The project list](docs/state.md#the-project-list)). For a listed project
   not approved for it, the lease is `unsatisfiable` with `no_capacity`, and its message names the platform; for one that is
   not listed, `create` fails with `unknown_project`. A lease for that host answers `pending` until
   its host is ready.
3. **Sign the operator's one-hour certificate:**

   ```bat
   %USERPROFILE%\.agentspace\bin\agentspace-operator.exe status -Host <project>.windows-build -Platform windows/amd64
   ```

   The certificate names `agent` and the key ID `operator-<project>.windows-amd64.windows-build`. It lasts an
   hour, so the same command MUST be run again after an hour, before any new `ssh` to the host
   ([operator.md, How the operator reaches a host](docs/operator.md#how-the-operator-reaches-a-host)).
4. **Connect:**

   ```bat
   ssh agentspace-host.<project>.windows-amd64.windows-build
   ```

   The alias is written by the provisioning run, and written again by any operator command given
   `-Host <project>.windows-build -Platform windows/amd64`, step 3's `status` included, whenever its bytes
   differ. The prompt is Git Bash's.
5. **Sign gh in at the host's prompt, only when the project has no GitHub token stored**: `gh auth
   login`, HTTPS and the web browser. It is kept in the folder that `GH_CONFIG_DIR` names. A sign-in
   from before v1.15, in `%APPDATA%\GitHub CLI`, is not read once `GH_CONFIG_DIR` is set, so without a
   stored token gh MUST be signed in again. **Such an older sign-in stays valid until it is logged out**,
   which `GH_CONFIG_DIR="$APPDATA/GitHub CLI" gh auth logout` does at the Git Bash prompt. A sign-in made
   by hand in the new folder MUST be logged out with `gh auth logout` before the project's token is stored,
   since the next push replaces it. Claude Code is
   signed in (`claude`, then its URL-and-code option) only for a script or hook that runs `claude`
   on the host, and Codex is not signed in on a Windows host. **Then check who can read each file a
   sign-in or the token push wrote**, which MUST name no account but `agent`, Administrators and SYSTEM: the `icacls`
   check accepts those three, the three a profile's own access list holds, and nothing else
   (architect, 2026-11-26, for v0.12-T02, pin P13):

   ```sh
   pwsh -NoProfile -Command 'icacls "$env:USERPROFILE\.config\agentspace\gh\hosts.yml"'
   ```

   ```sh
   pwsh -NoProfile -Command 'icacls "$env:USERPROFILE\.claude\.credentials.json"'
   ```

   The second check is for a host whose Claude Code was signed in.

   - **A tool that still tries the Credential Manager fails with the spike's messages**:
     "Credentials cannot be saved from this logon session." from the Credential Manager, or "Access
     is denied." from DPAPI. It MUST be made to keep its sign-in in its own file, and it MUST NOT
     be worked around by a password logon for `agent`, whose password is written nowhere (D95), or
     by a task that runs as SYSTEM. For gh the file is `gh auth login --insecure-storage`, which
     writes the token to `hosts.yml`. A tool with no such way MUST be reported to agentspace's
     architect.
   - **gh's own fallback to its file was not shown by the spike**, which had neither tool
     installed: the live check of E0.12-T05-S02 shows it first, and a different result there
     changes this step.
6. **Clone the project's checkout once gh has the project's token or a sign-in**, never before, since
   a private repository needs gh's credential (D52). `~` is `agent`'s profile, `%USERPROFILE%`:

   ```sh
   gh repo clone <owner>/<repo> ~/<project>
   ```

7. **The host's laptop files are agentspace's and MUST NOT be edited by hand**, as the Linux
   procedure's step 7 says, with the alias `agentspace-host.<project>.windows-amd64.windows-build` and its key
   in agentspace's own `known_hosts` under that name (D47).
8. **Release the lease** once the sign-ins and the clone are done, with step 1's `id`. The operator
   MUST close step 4's connection first. This example uses only the boot disk. With data disks,
   the operator MUST [name those to keep](#keeping-a-data-disk) by letter on release.

   ```bat
   agentspace lease release <id>
   ```

   The last release asks this host to stop at once ([A host's life](#a-hosts-life)).

### The localswim board on the box

Terry's localswim board (`127.0.0.1:8811`) and the localpost queue behind its watcher
(`127.0.0.1:53147`) run on the laptop. The two `RemoteForward` lines lend them to the box: while
an `ssh <project>-<hostname>.<project>.project.agentspace` connection is open, both answer at the same addresses on the host's loopback,
so agents there use the board exactly as they would on the laptop. The board stays on the laptop
because the box is stopped most of the time, and a tunnel held open to a board on the box would
keep it from ever stopping (Terry, 2026-11-16).

- **On a Linux host the first connection binds the ports; later ones print "remote port forwarding
  failed" and carry on**, using the first one's forward. When the first connection closes, the board
  disappears from the box until a new connection opens, even if others are still open.
- **On a Windows host a later connection is not refused**: each listens, and the oldest takes every
  request (D206 W6a). From v1.15 the host ends a connection that has died without saying so, so that it does not
  starve a live one (W6b).
- **`agentspace-operator` passes `ClearAllForwardings=yes` to its own ssh and scp calls**, so they
  never take the ports from an interactive session.
- **An agent on the box MUST treat an unreachable board as a reason to stop and report, not to
  work without a card.** The board goes away when Terry disconnects, as it does when the laptop
  sleeps.

**Agents on the box run `localswim` as Bot**, for example `localswim board list`. It is a
wrapper (`box/system/localswim`, installed to `/usr/local/bin`) around the real CLI in
`/usr/local/lib/localswim/localswim`:

- **The CLI is built on the laptop by `sync`** from `C:\Projects\localswim` (Go,
  `CGO_ENABLED=0`, statically linked, for each host's own `GOOS` and `GOARCH`, `linux/arm64` for
  the box ([D94](docs/decisions.md#d94-linuxamd64-on-the-ec2-driver-the-m8a-ladder-the-same-template-an-image-per-platform))),
  so it speaks the same API as the service it talks to. After the service is updated to a newer localswim, `sync` MUST be run again.
- **The Bot token reaches the box when Terry connects.** localswim makes a new token at every
  cold start, so `up` (run by the ProxyCommand of every connection) reads the current one from
  localswim's DPAPI file and, when the instance or the token has changed since the last send,
  writes it with the URL to `~/.config/localswim/bot.env` (mode 0600). The token travels over SSH
  on stdin: it MUST NOT be put on a command line, printed, or stored anywhere else. Nothing about
  it is kept on the laptop except a SHA-256 of what was last sent, in `%USERPROFILE%\.agentspace`.
- **The push rides the alias the caller connected with** (card #0057). A lease alias's
  ProxyCommand runs `agentspace-ssh-proxy.exe <alias>`, which runs `up -Alias <alias>`, so the push
  uses that lease's key and certificate. An operator command's push goes over its host's own
  operator alias, and the ProxyCommand given no alias refuses the connection
  (D128). The push's ssh runs with `BatchMode=yes`, so an alias that
  resolves to an unknown host fails at once rather than waiting on a prompt.
- **A send is recorded only once the box confirms it.** The box reads the lines sent, puts the
  two `LOCALSWIM_` lines in a temporary file it renames over `bot.env`, and the project's GitHub token,
  when one was sent, in its own file, and sends back the SHA-256 of what it was sent, which `up`
  compares with what it meant to write. A failed, unconfirmed or interrupted send leaves the old
  `bot.env` in place, records nothing, and is tried again at the next connection. The send's ssh
  is stopped after 20 seconds, so a hang delays a connection by at most that, or up to 3 seconds
  more when Windows refuses to end the ssh.
  `conformance\operator\test-unmet-push.ps1` checks this without the box
  ([docs/conformance.md, Running the suite](docs/conformance.md#running-the-suite)).
- **The same push sets the box's time zone to the laptop's**
  ([D32](docs/decisions.md#d32-a-leases-box-runs-in-the-laptops-time-zone)), so `date` on the box
  gives Terry's local time and UTC offset. `up` works out the laptop's zone as an IANA name, such
  as `America/Los_Angeles`, and maps the seven legacy names that Windows gives and the box lacks,
  such as `Asia/Calcutta`, to their current ones, such as `Asia/Kolkata`. Once `bot.env` is in place and its SHA-256 sent back, the box runs
  `sudo -n timedatectl set-timezone <zone>` and answers with one more line, `zone <zone>` or
  `zone-failed`.
  - **The zone is part of the stamp**, so a laptop that has changed zone pushes again at its next
    connection.
  - **The zone never puts the token at risk.** A zone the laptop cannot work out is not sent, and
    `up` says so. A zone the box refuses leaves the box's zone as it was, records nothing, and is
    asked again at the next connection. Either way the token is still sent and confirmed as above,
    and the board works.
  - **Only a checked zone reaches the box's command line:** letters, digits, `_`, `+` and `-`, in
    segments joined by `/`, not starting with `-`. The zone travels on the command line, while the
    token stays on stdin.
- **A Windows host's counterparts are D96's**
  ([D96](docs/decisions.md#d96-the-windows-host-agent-is-powershell-under-boxwindows-doing-what-boxsystem-does-on-linux);
  [operator.md, Windows hosts](docs/operator.md#windows-hosts)): `localswim.ps1` and the CLI built
  for `windows/amd64`; the token and URL pushed into `agent`'s profile, readable by `agent` and
  Administrators alone; the laptop's own Windows zone ID, set with `Set-TimeZone`, with no IANA
  name between; and the laptop's `CLAUDE.md` copied to `.claude` in `agent`'s profile.
- **The wrapper sets the URL and token for one run only**, and refuses with a stop-and-report
  message when the board is unreachable, so an agent learns why instead of seeing a timeout.
- **A project's own localswim wrapper still decides how that project's agents call it.**
  swimcoach's `scripts/localswim.sh` runs this wrapper on the box; its Windows twin,
  `scripts/localswim.ps1`, reads the laptop's receipt directly.

## Check it

**`uv run check.py` runs every linter and formatter of ours, and our own checks of the whole tree** (D250). It MUST pass before every push, and takes about a minute on agentspace's host. Exit 0 is a pass, 1 is a find, and 2 is a check that could not run, which is no pass. It fetches the tools that it needs by itself, each at a pinned version with its digest. `uv run check.py --changed` is for the time between two edits.

`uv run scripts/versions.py` says which of our pinned versions are behind their makers' latest stable one, and which have a known fault (D251). It reads the network. A new version of Rust also needs the language servers' install again on each host where agentspace is worked on ([below](#language-servers-for-work-on-agentspace)): until then no session there is shown a mistake in Rust.

### Checking two hosts of one project

`uv run scripts/test-several-hosts.py` rehearses the v1.23 live check with made-up replies. Each
bad reply fails its own row and passes a copy with that check weakened. It starts no host.

**Only the keeper MAY run the live check on the laptop**, with Terry's approval for the hosts
and their retirement (D260 L3, L4). The request watcher MUST be running. The command builds the
pushed commit and v1.22 in the new-host relay's build folder. It uses private project records,
the laptop's SSH include and the relay's sign-in links. Each group has a fresh project name
beginning with `v0615-`. The keeper MUST leave room for up to 14 hosts at once, two with GPUs.

```bat
uv run scripts/live/several-hosts.py --commit <full-sha> --confirm 0615
```

The idle check takes a real hour while the other groups run. The table reports elapsed seconds
from the start. A skipped or failed row gives `No` and exit 1. The shorter trials `--pair` (Linux
disks) and `--stop` (also release, the surviving session and board connection, and
a v1.22 upgrade) always give that overall result. The keeper MUST check the cleanup row and reconcile any remaining resources
against the printed reservations. The Windows suites and Linux Rust tests run separately.

## Build

RFC 2119 keywords; the capitals are load-bearing.

```bat
cargo xtask dist [--release]
cargo xtask anchors
cargo xtask decisions
```

- **`cargo xtask dist` builds the workspace's programs and writes `target\dist\`**, which holds
  exactly eight files, and removes anything else there: the six programs, `agentspace.exe`,
  `agentspace-operator.exe`, `agentspace-ssh-proxy.exe`, `agentspace-keeper.exe`,
  `agentspace-keeper-task.exe` and `agentspace-keeper-install.exe`; the `agentspace` wrapper that
  Git Bash and other POSIX shells find; and `agentspace-ssh-proxy.cmd`, a forwarder of one fixed
  line that runs the `.exe` beside it
  ([operator.md, The programs](docs/operator.md#the-programs);
  [operator.md, Until v0.06 retires the prototype's entry points](docs/operator.md#until-v006-retires-the-prototypes-entry-points)).
  No file holds a path, so a build MAY be run from any checkout or worktree.
- **The output folder is for checks.** A lease that a CLI in it creates names that folder in its
  alias file, so a clean-up breaks the lease's connections. Real leases SHOULD come from the install
  ([operator.md, The install folder](docs/operator.md#the-install-folder)).
- **`cargo xtask anchors` checks the fragment links of every tracked `.md` file** (D141 A7). It
  MUST be run inside a git checkout, since it lists the files with `git ls-files` from the
  repository that holds the current folder, and it reads them as they are in that checkout. A link
  is checked when it carries a `#` fragment and points at the same file or at a `.md` file; its
  fragment MUST name a heading of the target, by GitHub's slug rule (a repeated heading gaining
  `-1`, `-2`), or an explicit id (`<a id="...">` or `<a name="...">`). A link in a code span or a
  fenced block is not checked, nor a URL, nor a link with no fragment. Each rule's edge cases are
  in `crates/xtask/src/anchors.rs`.
- **It exits 0 with no broken link, 1 with one `<file>:<line>: <link>` line per broken link, and 2
  when the check could not run or report** (D144 C6): when a file cannot be read, the file named
  relative to the repository's root, when git cannot list the files, as outside a checkout, or
  when the report cannot be written. A closed stdout, as in `cargo xtask anchors | head -1`, ends
  the report and leaves the exit the verdict, 0 or 1. It runs wherever cargo does, the host and
  the laptop alike.
- **`cargo xtask decisions` checks [docs/decisions-index.md](docs/decisions-index.md) against docs/decisions.md** (D252 A18): every
  decision has an entry in the index's form, each number that the index names is a decision's, one that is marked as replaced names
  what replaced it, and each address leads to its decision. It exits as `anchors` does, and for a missing address prints the line
  to write. It cannot see whether an entry is right.

### Install it

RFC 2119 keywords; the capitals are load-bearing.

**An install is a copy of one build's files into one folder, `%USERPROFILE%\.agentspace\bin`**
(D37; [operator.md, The install folder](docs/operator.md#the-install-folder)). A person or an agent acting
at that person's request copies the files.

**The keeper MUST NOT install a build before v1.26 while any boot disk is away** (D268).
The keeper MUST [bring each disk back and verify it](docs/operator.md#a-boot-disk-that-is-away)
with the current programs first. Earlier restrictions still apply.

**Once a lease or project record has any v1.25 disk member, no build before v1.25 MAY be
installed** (D265 H21). After installation the keeper MUST wait for each existing project's keeper
to confirm that every release command names the disks to keep before enabling the new terms
with `agentspace project disks <project> --end-with-lease on --confirm <project>`.
The install by itself changes no existing project's terms.

**The v1.23 install MUST wait until no lease is pending.** The keeper MUST restart the keeper program,
sync agentspace's host and renew each live lease once so the new connection name appears in its alias file
(D260 L6). **Once a record holds `host`, no build before v1.23 MAY be installed** (D259 H15). An older
program can confuse two hosts' disks. This takes precedence over the historical rollback steps below.

1. **Build in release mode:**

   ```bat
   cargo xtask dist --release
   ```

2. **Copy the files of `target\dist`** into `%USERPROFILE%\.agentspace\bin`, **creating the folder
   when it is missing.** Every file comes from the one build, so the programs in the folder come
   from one version of the repository.
3. **The install MUST NOT be run elevated, MUST NOT go under `%LOCALAPPDATA%` or `%APPDATA%`, and
   MUST NOT stop a running program.** Windows refuses to replace the file of a running program
   but lets it be renamed, and the ProxyCommand runs for as long as any connection through it is
   open. So a file that is running SHOULD be renamed aside in the folder as `<file>.old-<32
   lowercase hex digits>` and the new one copied in, and each `.old-` file that can be removed
   SHOULD be removed on a later install
   ([operator.md, The install folder](docs/operator.md#the-install-folder)). An install SHOULD NOT
   replace `agentspace-keeper.exe` while a keeper runs, and SHOULD stop the keeper first
   ([docs/keeper.md, Stopping and starting the keeper](docs/keeper.md#stopping-and-starting-the-keeper)).
   **After the copy, the person MUST stop, by its checked PID, any keeper the task's repeating
   trigger started during the install, and then start the task.** A running keeper whose start
   time is before the copy's end is the old build (found in E0.07-T05-S01, 2026-11-21: the
   trigger started the old keeper 2 seconds before the copy ended, finding 1 of
   [docs/runs/e0.07-t05-s01.md](docs/runs/e0.07-t05-s01.md)). Disabling the task first stays the
   alternative, and on Terry's laptop it MUST have his yes (D41). An install whose copy fails part
   way SHOULD be run again before any program in the folder is used. **A return to v0.08's
   programs after v0.09's have written `instance_type` into `%USERPROFILE%\.agentspace\hosts.json`
   MUST first remove that member by hand from every record that holds it**, since a program before
   v0.09 refuses such a file (D67;
   [state.md, The instance type](docs/state.md#the-instance-type)).
   - **v0.10's programs MUST be installed together, with no provisioning run running** (D77;
     architect, 2026-11-24, for v0.10-T01, pin P27). v0.10 adds members to the files the programs
     share: `sized_for` and `plan` to a lease record in `leases.json`, and `last_success_at` to a
     host's record in `hosts.json`. **A program before v0.10 refuses a file that holds one of
     them**: v0.09's lease CLI fails every lease command with "the state file is not valid",
     v0.09's `create` fails with "host records are not valid", a v0.09 keeper leaves every holder
     as it is, and a v0.09 guard stops no host. So the install MUST copy every program of the build,
     as step 2 says, and MUST NOT be made while `provision` is running, so that no program of one
     version reads or writes a file in the other's form while the install is under way.
   - **A return to v0.09's programs after v0.10's have written any of those members MUST first
     remove them by hand** (pin P27). No agentspace command does it. With every agentspace program
     stopped and no run running, a person edits the two files, each a JSON document, and keeps the
     rest of each:
     1. **In `leases.json`**, in the state folder (`%USERPROFILE%\.agentspace`, or the folder
        `AGENTSPACE_STATE_DIR` names): delete the `"sized_for"` and `"plan"` members from every
        lease record that has them. `sized_for` is a small object and `plan` a whole document, so
        the file may be much smaller afterwards.
     2. **In `leases.json`, for every record whose `reasons` holds `plan_too_large`**: v0.09 has
        no such reason, so change the `code` of that record's one reason from `plan_too_large` to
        `no_capacity`, keeping its `message`, or delete the whole record. No agentspace command
        forgets a lease, so this is done by hand
        ([state.md, The lease state file](docs/state.md#the-lease-state-file)).
     3. **In `hosts.json`**, in `%USERPROFILE%\.agentspace`: delete the `"last_success_at"` member
        from every host record that has it
        ([state.md, The host registry](docs/state.md#the-host-registry)).

     Each file MUST stay valid JSON, with no trailing comma. v0.09's programs check the files
     when they read them, and a file that still holds one of the members is refused as above.
4. **Add the folder to the user's `PATH`, which MUST be done only with Terry's yes**, so that
   `agentspace` and `agentspace-operator` run by name.

**An install no longer reaches into a checkout** (E0.06-T06-S01, 2026-11-20). v0.05's forwarder,
`agentspace-ssh-proxy.cmd`, ran the prototype's `scripts\ssh-proxy.cmd` from the main checkout,
which the build had to be told about. v0.06's replaced it with one fixed line, and the prototype
was removed from the repository
([operator.md, Until v0.06 retires the prototype's entry points](docs/operator.md#until-v006-retires-the-prototypes-entry-points)).

## Rules

RFC 2119 keywords; the capitals are load-bearing.

- **The box MUST be fully patched at every start** (Terry, 2026-11-16): a dist-upgrade within
  Ubuntu 26.04, and a reboot when the kernel changes. `agentspace-patch.service` does it, and
  `up` MUST NOT report ready before it finishes.
- **Node MUST be the newest LTS, with the npm it ships with** (Terry, 2026-11-16).
  `agentspace-tools` makes it fnm's default at every boot; a project's `.node-version` MAY still
  select another version inside that project.
- **`ImageId` MUST NOT be changed on the live stack.** CloudFormation replaces the instance to
  change its AMI, which destroys the disk and everything on it. The boot-time patch keeps the
  running box current instead.
- **sshd settings MUST be changed through a drop-in in `box/system`, installed by `sync`, never
  by editing the box.** sshd keeps the first value it reads for a keyword, so a new drop-in MUST
  NOT set a keyword that another one already sets.
- **Changes to the box's services MUST be made in `box/system` and installed with `sync`.**
  The template's user data runs only at first boot, so editing it changes nothing on a live box.
- **The laptop's `~/.claude/CLAUDE.md` is the source; the box's copy MUST NOT be edited.**
  `sync` replaces it. After changing the laptop copy, run `sync`; a Claude session already
  running on the box picks it up only when a new session starts. The same `sync` makes Codex's
  `~/.codex/AGENTS.md` from it (D197 R3), which MUST NOT be edited there either.
- **The box MUST run in the laptop's time zone**
  ([D32](docs/decisions.md#d32-a-leases-box-runs-in-the-laptops-time-zone)), so agents there
  report times in Terry's local time and offset under his rule, unchanged. The token push sets it.
  It MUST be set as the system zone, never by exporting `TZ` or by editing the box's copy of
  `CLAUDE.md`. Machine-readable timestamps keep their own form.
- **The disk SHOULD stay above about 70% used**, by Terry's preference: grow it in small steps
  when it passes 85%. EBS volumes cannot shrink, and AWS allows four changes of one in 24 hours, each once the one before has completed.
- **Long agent runs SHOULD run under `agentspace-touch --` or a Claude Code session, or from v1.14
  a Codex one, and MUST run under a live lease that covers them. A long command during which no session
  writes MUST run under `agentspace-touch --`** (D197). The idle check counts a stamp of
  `agentspace-touch`, a transcript line of a Claude Code session, from v1.14 a Codex session's work
  (D197), or the boot as proof of life; a host with none for 60 minutes gets powered off (D153 F14),
  and an SSH or Session Manager session, or CPU work, no longer
  holds it up (D156 T8). An agent run left on a host with the laptop away keeps the host up
  only until its lease horizon, plus the 15-minute grace and one 5-minute check, whatever its CPU
  is doing
  ([D57](docs/decisions.md#d57-a-host-bounds-itself-by-its-lease-horizon-while-the-laptop-is-away)),
  so its lease MUST be renewed to cover the run before the laptop goes away, and SHOULD be renewed
  at least 5 minutes before, since the host learns the new horizon only at the next guard run.
  With the laptop on, the guard stops the host within 25 minutes of the lease's end
  ([A host's life](#a-hosts-life)).
- **Credentials MUST come from `aws login`**, never from long-lived access keys. When a sign-in
  expires, run `aws login --remote` and open the URL it prints in a fresh Incognito window, with
  every other Incognito window closed first; a browser holding another AWS session returns a 400.
  `--remote` prints the URL instead of opening the default browser, and asks for the code the
  page shows. **A sign-in lasts 90 days since 2026-12-23** (D191 K1 to K5), by the IAM user's sign-in
  duration, where it lasted 12 hours. `aws signin list-sessions --region <the region signed in to>`,
  from AWS CLI 2.41.1, shows when each ends, and `aws signin batch-revoke-sessions` ends one early, in
  up to an hour. **The session lasts, and not all that it may do:** on a sign-in about 28 hours old AWS refused to make a new
  host's stack (2026-12-25; #0540), so until that is fixed a new host MAY need a new `aws login --remote` first.
- **The commands agentspace runs on a host through AWS (Run Command) MUST go through the small role**
  (D195; [The Run Command role](#the-run-command-role)). AWS refuses such a command from 12 hours after a
  sign-in, with `AccessDenied`, though the sign-in itself lasts 90 days, and does not refuse one sent
  through a role. Where the role's profile is missing, agentspace sends the command as the sign-in itself,
  and a new `aws login --remote` ends the refusals for 12 hours.
- **Account-specific values and secrets MUST NOT be committed:** this repo is public.
  Account-specific parameters go in `%USERPROFILE%\.agentspace\stack-parameters.json`, outside the
  repo; tokens never touch the repo.
- **Unix-relevant files MUST use LF line endings**; only Windows-specific files (`.cmd`, `.ps1`)
  use CRLF. `.gitattributes` enforces it (Terry, 2026-11-16).

### The Run Command role

**agentspace works through two IAM roles, each with one profile of the same name in the AWS CLI's settings file on the
laptop, and `agentspace-operator aws-roles` makes them** (D195, D215 S1, U1; #0509, #0604):
- **`agentspace-run-command`** can send the two Run Command documents to agentspace's own hosts and do nothing else.
  agentspace's programs look for its profile right before each `ssm send-command` and add `--profile agentspace-run-command`
  to that call alone. Every other call is made as the sign-in, the reading of the command's result included, but for a stack's three
  calls, which go through `agentspace-stacks` ([docs/operator.md, AWS failures](docs/operator.md#aws-failures)).
- **`agentspace-stacks`** can make, change and delete agentspace's own CloudFormation stacks and what is in them (D215 S3).
  agentspace's programs begin a session of it for each `cloudformation deploy`, `cloudformation delete-stack` and, from v1.20, `cloudformation
  continue-update-rollback` whenever its profile is there (D215 S2, D252 A7). **It is not a small role**: it can make another role with any right, since it makes each host's. It
  gives nothing to anyone who is not already signed in as that user, and it cannot directly change either of the two roles.

The IAM user that `aws login` signs in alone may take either, for an hour at a time.

**To make them, or to mend them:** sign in, then run this at a console and read what it says it will do, each role's rights
among it. It changes nothing before you type `yes`:

```
agentspace-operator aws-roles
```

- **It makes the roles first and then the profiles**, in `%USERPROFILE%\.aws\config`, or in the file `AWS_CONFIG_FILE` names. It
  keeps a copy of that file beside it, and changes nothing in it but the two profiles.
- **Run it again at any time**, after a run that failed part way too: what is right already is left as it is.
- **`-Confirm agentspace-stacks` stands for the typed yes**, so that agentspace's keeper can run it: it prints every change, asks
  nothing and needs no console. **A session MUST NOT give it without Terry's explicit word for these roles**, as for a retire
  (D215 U2), and MUST NOT copy the changes it lists, which name the account and the user, to a card, a commit or a message. With neither a console nor `-Confirm` the command fails and changes nothing.
- **A new role can take a short while to work everywhere in AWS.** A call refused within a minute of making the role SHOULD be tried
  again before anything is changed.
- [docs/operator.md, aws-roles](docs/operator.md#aws-roles) gives everything it does.

**To check them,** which changes nothing, needs no console and says what differs:

```
agentspace-operator aws-roles -Check
```

It does not take the roles, so it does not show that AWS lets them work. **To check `agentspace-run-command` before it is relied on:**
1. Check the hosts there are: **every host's `project` tag MUST match one of the policy's patterns**, since an old host's stack can
   have been named before the rule, and the role is refused on a host whose tag matches none. For each region a host is in, this
   prints the tags, and each MUST start with `agentspace-host-`, `agentspace-linux-amd64-host-` or `agentspace-windows-amd64-host-`:

   ```
   aws ec2 describe-instances --region <region> --filters Name=tag-key,Values=project --query "Reservations[].Instances[].Tags[?Key=='project'].Value[]" --output text
   ```

2. Send one harmless command through the profile to one running agentspace Linux host, which prints the command's ID:

   ```
   aws ssm send-command --profile agentspace-run-command --region <region> --instance-ids <instance-id> --document-name AWS-RunShellScript --comment "agentspace: role check" --parameters commands=uptime --query Command.CommandId --output text
   ```

   Then read its result without the profile, a few seconds later. **It MUST end `Success`**; `Pending` and
   `InProgress` mean that it has not ended yet:

   ```
   aws ssm get-command-invocation --region <region> --command-id <command-id> --instance-id <instance-id> --query "[Status, StatusDetails]" --output text
   ```

   This also shows that the plain sign-in can read the result of a command the role sent, as agentspace's
   programs do. The test of 2026-12-24 did not show that, since it read each result the way it was sent.

**To remove them,** on a typed `yes` or with `-Confirm agentspace-stacks`, in the same way. It takes the profiles out first, after which agentspace calls AWS as the
sign-in again, and then deletes the roles:

```
agentspace-operator aws-roles -Remove
```

**What to know of them:**
- **Their rights are the files [`infra/run-command-role-policy.json`](infra/run-command-role-policy.json) and
  [`infra/stacks-role-policy.json`](infra/stacks-role-policy.json)**, built into the program with the two `-trust.json` files beside
  them. After an install that changes one, `aws-roles -Check` says that the role's policy is another, and `aws-roles` puts it right.
- **The Run Command policy tells agentspace's hosts by the instance's `project` tag**, which `deploy` gives each host as
  its stack's name. **A new platform's stack name MUST be added to the policy, in the file and in the role,
  before that platform's first host is made**; `crates/agentspace-hosts/tests/run_command_role.rs` checks
  the file against every platform's names.
- **No program makes the `agentspace-requests` stack, so the command a person runs for it MUST name
  `--profile agentspace-stacks`**, from the repository's root:

  ```
  aws cloudformation deploy --region us-east-2 --stack-name agentspace-requests --template-file infra/agentspace-requests.yaml --tags project=agentspace --profile agentspace-stacks
  ```

- **`cli_history` SHOULD be off in the AWS settings**: with it on, the AWS CLI writes the roles' sessions to a file on the laptop.
  `aws-roles` and `aws-roles -Check` say so when it is on, with the command that turns it off.
- **The AWS CLI keeps the credentials of a role a command names by `--profile`, which last an hour, in
  `%USERPROFILE%\.aws\cli\cache`.** The Run Command role's can send those two documents to those hosts and nothing else.
  `agentspace-stacks`' are there for up to an hour after the command above for the `agentspace-requests` stack, with all its rights;
  agentspace's own programs keep none there. Nothing of agentspace's reads that folder.
- **A profile whose role cannot be taken is an error, never a reason to go on as the sign-in**: the command
  that meets it says so.

## Toolchain

**This is a Linux host's toolchain.** A Windows host's is installed by `box/windows/bootstrap.ps1`,
which `agentspace-operator bootstrap` runs, with no Codex and no Rust ([operator.md, The
tools](docs/operator.md#the-tools)).

`box/bootstrap.sh` installs Ubuntu's `build-essential` and `bubblewrap` (Codex's sandbox needs it), gh,
Node through fnm (the newest LTS by default; a project's `.node-version` picks its own), Claude Code,
Codex, uv and Rust, once per new instance. Its installers run side by side, and each one's output is printed
when it has ended ([operator.md, bootstrap](docs/operator.md#bootstrap)). After that, `agentspace-tools` keeps them
current at every boot, all but Rust. Run the bootstrap again at any time:

```bat
ssh <project>-<hostname>.<project>.project.agentspace "bash -s" < box\bootstrap.sh
```

### Language servers for work on agentspace

RFC 2119 keywords; the capitals are load-bearing. **This is for a developer of agentspace, on Linux.** A project's
host does not get it.

A Claude Code session in this repository sees a mistake shortly after the edit that made it, and can go to a definition
and find every use of a name, in Rust, PowerShell, Python, shell, YAML, JSON, TOML and Markdown. The plugin in
`.claude/skills/language-servers` does it, and a session loads it by itself. Get the servers' programs once per host,
at pinned versions, and again after a change of `install.py`, `package-lock.json` or `rust-toolchain.toml`:

```bash
uv run .claude/skills/language-servers/install.py
```

- **It needs** uv, Node, `pwsh` and rustup, which `box/bootstrap.sh` and the host's own setup give. It takes about 430
  MiB in `~/.local/share/agentspace-dev-tools`, or in the folder that `AGENTSPACE_DEV_TOOLS` names, which MUST then be
  set for the sessions too. A link in its place to a folder on a larger disk needs no setting. About 125 MiB more go
  into rustup's toolchain. With `--check` it only says what is missing.
- **A fresh clone needs one thing more:** the folder MUST be trusted in Claude Code, by its question at the first
  session there. In a folder that is not trusted the plugin is left out without a word.
- **With a program missing,** a session is told so once for each language, with the command above, and not again.
- **A worktree has servers of its own.** Claude Code keeps a plugin's server in the folder where the session began, so
  the plugin's `router.py` starts one for each language and checkout, at the first edit of a file or question there. An
  answer waits until the server has read the checkout, and has what is on disk at that moment.
- **Rust's mistakes come from `cargo check` of the whole workspace,** so a crate that the edit breaks is told of too, and a
  mistake stays until it is mended. The first check in a new worktree took 17 seconds on a `4xl` host, and later a mistake
  came 0.3 to 0.8 seconds after its edit. A smaller host was not timed. Code for Windows alone is not checked.
- **That check builds in `target/rust-analyzer` of the checkout,** so a build of yours does not wait for it. The folder
  takes 750 to 860 MiB in each worktree where a session edits Rust, on the disk that the worktree is on, and goes with
  it. With `CARGO_TARGET_DIR` set for the session it is in there instead.
- **The other languages take 4 seconds at most,** but for a second PowerShell file edited at the same moment, which can take 10.
- **A subagent** is shown the mistakes by the plugin's hooks, since Claude Code shows them to the main session alone:
  what has come so far at each edit, and what still stands when it ends, for which it waits 10 seconds at most. A
  mistake on a line that the last commit has too may have been there before. It is shown once, and named as such.
- **A file that only a shell command has changed** is not reported on, to either. Answers do have its new text.
- **What it costs:** a session that uses all eight languages takes about 2.9 GiB, of which Rust has 1.9, and four such
  sessions at once took 8.7 GiB on an `xl` host. A server that nobody has used for 10 minutes is ended. One session has
  servers for two checkouts of a language, and more only while they are at work. A session that neither edits nor asks
  starts none.
- **To turn it off:** for one session in a terminal, `claude --settings
  '{"enabledPlugins":{"language-servers@skills-dir":false}}'`. For good in one checkout and its worktrees, from the next
  session on, run `claude plugin disable language-servers@skills-dir --scope local` there, and `enable` to have it back.
- **To see what happens,** set `AGENTSPACE_LSP_LOG` to a file for the session. The tests are
  `uv run .claude/skills/language-servers/test_router.py`, about a minute. Those with the real servers are skipped while
  one is missing.

### Signing the tools in

RFC 2119 keywords; the capitals are load-bearing.

**Almost nothing is signed in by hand from v1.10** (D181 G1). A sign-in that is still needed is
done once per host, by Terry, at the host's shell prompt, under the steps of
[Signing in on a new host](#signing-in-on-a-new-host) or
[Signing in on a new Windows host](#signing-in-on-a-new-windows-host).

- **gh on a Linux host:** the project's GitHub token replaces gh's sign-in once it is stored on the
  laptop, by `agentspace project create` at a console or by `agentspace-operator github-token -Project
  <project>`. The token push puts it on the host at the next connection, and the host's `gh` and `git`
  wrappers use it ([operator.md, A Linux host's files](docs/operator.md#a-linux-hosts-files)). gh SHOULD
  NOT then be signed in by hand.
- **gh on a Windows host**, from v1.15: the same stored token replaces gh's sign-in there. The token
  push keeps it in gh's own sign-in file, and git asks gh for it, with no wrapper
  ([operator.md, The token push to a Windows host](docs/operator.md#the-token-push-to-a-windows-host)).
- **gh on any host until the token is stored:** `gh auth login`, choosing HTTPS and the web browser; it
  prints a code to enter at `https://github.com/login/device`.
- **Claude Code needs no sign-in on a host**: the desktop app signs each SSH session in itself. It
  is signed in on a host only for a script or hook that runs `claude` there: run `claude` and
  choose the option that shows a URL and a code.
- **Codex on a Linux host, where it runs:** `codex login --device-auth`, by Terry, once per new
  host, then `codex login status` to check it (D197 A1; [codex-on-a-host.md, Signing Codex
  in](docs/codex-on-a-host.md#signing-codex-in)). It is not on a Windows host (D97).

## Logs

```bat
ssh <project>-<hostname>.<project>.project.agentspace journalctl -u agentspace-idle --since -1h
ssh <project>-<hostname>.<project>.project.agentspace journalctl -u agentspace-patch -b
```

A Windows host keeps the same two logs in files. Each command uses
[the chosen host's name](#use-a-lease-from-a-project).

```bat
ssh -o ClearAllForwardings=yes <project>-<hostname>.<project>.project.agentspace cat C:/ProgramData/agentspace/idle.log
ssh -o ClearAllForwardings=yes <project>-<hostname>.<project>.project.agentspace cat C:/ProgramData/agentspace/patch.log
```

The guard's log is on the laptop, `%USERPROFILE%\.agentspace\guard.log`
([A host's life](#a-hosts-life)). How many connections each release ended, and how each
stop that a last release asked for ended, is in `%USERPROFILE%\.agentspace\release.log`.
Which program asked for each start of a host is in `%USERPROFILE%\.agentspace\start.log`, beside
the guard's log.

### Which lease connected

RFC 2119 keywords; the capitals are load-bearing.

sshd logs the key ID of every certificate login, and a lease's key ID is its lease ID (D7). To
list the last hour's logins and refusals, or those of one lease:

```bat
ssh <project>-<hostname>.<project>.project.agentspace "journalctl -u ssh --since -1h --no-pager -o short-iso | grep -E 'Accepted|Refusing'"
ssh <project>-<hostname>.<project>.project.agentspace "journalctl -u ssh --since -1h --no-pager -o short-iso | grep 'ID.*<lease id>'"
```

- A lease login reads `Accepted publickey for ubuntu from 127.0.0.1 port ... ssh2: ED25519-CERT
  SHA256:... ID <lease id> (serial 0) CA ED25519 SHA256:G05h...`.
- A login with an expired certificate reads `Refusing certificate ID "<lease id>" ...
  Certificate invalid: expired`.
- A login with Terry's own key reads `ED25519 SHA256:...` with no `ID`.
- Every login comes from 127.0.0.1, where Session Manager delivers it, so the address never tells
  two leases apart; the `ID` does. **A Windows host's logins come from `::1`**, not 127.0.0.1, and
  its sshd logs them to the `OpenSSH/Operational` event log with the same key ID
  ([operator.md, Windows hosts](docs/operator.md#windows-hosts)).
- An expired certificate stops new logins only. A session that was open when it expired keeps
  running (D10).
- Refused logins MUST NOT be retried in a loop: after as few as two, sshd can shut every login out
  for a while, Terry's included (D7's E2.04 finding, and D10's E2.08 finding).

## License

[MIT](LICENSE). Copyright (c) 2026 Sixbucks Solutions, LLC.
