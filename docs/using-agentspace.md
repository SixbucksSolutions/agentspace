# Using agentspace from a project

RFC 2119 keywords state the rules.

## The contract

**This contract binds every project, whether or not its agents have read it.** Before asking for a machine, changing one, copying or deleting its data or giving it back, an agent MUST run `agentspace guide` and read it whole. The rules cover both Claude Code and Codex.

| What | What agentspace provides | What the project does |
|---|---|---|
| Access | The installed `agentspace` on a host sends requests to the laptop for that project alone. If the laptop is asleep or the keeper program is off, new requests from a host do nothing. | The project takes its first lease on the laptop. From a host it MAY manage its own leases, add or grow data disks by lease, make and delete copies, see its inventory and run commands on its other ready hosts. |
| Limits | Terry sets five limits per project. They apply on the laptop too. A request past one reports `over_limit`. The keeper takes the question to Terry once. | The project can see its host count, largest size, allowed GPUs, total data disk GiB and copy count against its limits with `agentspace project show` on a host or `agentspace project show <project>` on the laptop. An `unknown` reading gives no assurance of spare room. |
| Host | A lease gets exactly the named host. A new name makes an empty host. Each keeps its platform and has its own disks, board connection, proof of life and stop. Agentspace MUST NOT move leases, disks or files between hosts. | Every request for a host MUST name it by what it is for. A typo can buy a new machine. The project pays while it runs, and for storage even while stopped. |
| Compute | Agentspace MUST honor explicit choices and supply at least the resources requested or say why it cannot. It MAY change defaults. Today they are `linux/arm64` and the smallest size, except `xl` for a Windows resident lease. | A caller that needs a particular platform or size MUST specify it. A yes, including `--yes` or `--force`, accepts today's defaults for omitted values. |
| Resize | A resize replaces the only live lease on a host. A refused request leaves the lease unchanged. | The project MUST use the new lease ID after a resize. A request to resize or release that would stop the requesting host MUST include `--yes` and can end the requesting session. The agent SHOULD ask for another host instead. |
| Waiting | Agentspace checks pending leases every minute and retries when due. After an hour without its own touch, a pending lease is released regardless of work on its host. | A project still waiting MUST run `agentspace lease touch <id>` before each hour is up. Neither `get` nor `--wait` counts. |
| Running | The last release requests a stop of that host alone. If setup is running, it stops the unleased host when it finishes. Expiry and an hour without proof can also stop the host. Only a lease or a connection through a live lease starts it again. | The project MUST keep each host alive while work continues. A stop ends every running program. |
| Data disks | Agentspace MUST preserve the exact set of files written to disk, none missing or extra, with bit-identical contents, ownership, permissions and times, through releases, stops, starts, resizing and machine changes. It MUST compare file sets and contents before discarding a replaced disk and MUST NOT delete a disk in doubt. | The project chooses what reaches disk before a stop. Every data disk stays until explicitly removed. Removal is permanent. |
| Fast scratch | `--fast-scratch` provides local storage by `ready`, with no guaranteed size. **Every stop erases it**, including a stop for inactivity. | The project MUST NOT keep its repository or anything it cannot recreate on `/data/fast-scratch` or `S:`. |
| Copies | Agentspace copies only a data disk, only on request. The snapshot includes only writes that reached disk before it began. A completed copy can supply a new disk of this project in the same region and on the same OS. It MUST NOT overwrite an existing disk. | The project SHOULD pause writers until `copy make` answers and check for a cache flush warning. The copy outlives the host and costs money until the project deletes it. |
| Data protection | **Agentspace MUST NOT back up data on its own or recover it.** Deletion has no undo. | **The project MUST push code and copy irreplaceable data off the host as it works.** It SHOULD test a restore. |
| Managed service | Agentspace MUST keep what it manages working and patched and leave the project unrestricted root or administrator access. | The project MUST NOT change managed parts. It bears any resulting downtime or data loss. Agentspace owes no repair and MAY retire the host. |
| Changes | Agentspace MUST update this contract and tell each project's keeper before a change takes effect. | Projects SHOULD use the installed CLI and report discrepancies to agentspace's keeper. Conflicting documents MUST be corrected together. |

Agentspace writes no files of its own on a data disk. Filesystem housekeeping such as `lost+found`, `System Volume Information` and `$RECYCLE.BIN` is outside the file guarantee. A data disk lives in one availability zone. Losing that zone can lose the data. The promise ends at [AWS's gp3 durability](https://docs.aws.amazon.com/ebs/latest/userguide/ebs-volume-types.html), 99.8% to 99.9% annually. A second disk on the same host is no backup.

**Managed parts** include disk layouts, filesystems and mounts, SSH and its keys, Session Manager, the login account, shell and profile, network and forwarded ports, patching, swap, system logs and metrics, agentspace programs, services, tasks and state, installed tools, wrappers, tokens, agent rules and transcript locations, GPU driver and desktop, DCV, Tailscale and the host's AWS resources. Projects MAY add their own software, services and settings. They support their own tools. A Linux boot disk with under 1 GiB free misses patches. Boot updates Node LTS and `uv`, plus Linux packages and agents or Windows Git and `gh`. An older `fnm` Node of the same major disappears. They SHOULD keep older tool versions separately and invoke them by path. A full Linux setup resets Rust to stable. A project can select another in `rust-toolchain.toml`.

## Proof of life

**A long command during which no session writes MUST run on its host under `agentspace-touch -- <command> [args...]`.** An agent other than Claude Code or Codex MUST run that way too. An hour without proof releases every ready lease on the host and stops it. An open SSH window and a busy CPU prove nothing. Work recorded by either agent counts on that host alone. A resident lease has the same one-hour limit. On the host, `agentspace-touch --help` explains the stamps.

## A Linux host's disks

- **Names.** A data disk MUST have a useful name of at least two hyphenated words describing its contents or ticket. It mounts at `/data/<name>`. The keeper MUST rename a legacy Linux letter disk before it can be copied. See `agentspace lease create --help` for moving linked worktrees. A checkout MUST be in a subfolder so Git does not encounter `lost+found`.
- **Boot.** A project **MUST NOT put a managed disk in `/etc/fstab`**, even with `nofail`. A missing disk could block boot and SSH. Agentspace mounts disks after boot. A program SHOULD check `mountpoint -q /data/<name>` before writing.
- **Space.** The boot disk is small. See `agentspace lease create --help` for placing builds, logs and temporary files on a data disk.
- **Removal.** A project SHOULD request removal of unused paid disks. It MUST keep a ready lease, move every program, session and shell out of the disk's folders and copy off everything it needs first. Agentspace checks for uncommitted, untracked, stashed and unpushed Git work. It can miss ignored files, edits hidden by clean filters, commits held only by tags and files outside repositories.

## What a project's session MUST NOT do

- It MUST NOT run `agentspace-operator` (even `status` or `grow`), run `aws`, sign in to AWS, read AWS profiles, or read or write agentspace's state files, logs, CA or SSH configuration.
- It MUST NOT start or stop a host except by lease commands. It MUST NOT set `AGENTSPACE_*` variables, including `AGENTSPACE_WAIT_SECONDS`, except `AGENTSPACE_NO_PROOF`, which it SHOULD NOT set.
- It MUST NOT solicit a token or take one in a message. It MUST NOT remove installed tools or their `PATH` entries. On Linux it MUST NOT edit `/etc/environment` to change `PATH`.
- On `sign_in_expired` it MUST follow the recovery steps in `agentspace lease --help` before retrying.

## What a project asks of agentspace's keeper

- **Below the lease**, the project MUST ask `Agentspace Inception keeper (laptop)` for a host check, a failed connection, a boot disk grow or any managed change. A change of limits, platforms or repository, disk removal or rename and host retirement need Terry's word. Before retirement the project MUST push what it keeps, have the data disks removed, then release the last lease. Retirement destroys the boot disk and its sign-ins. Project registration stays. A new lease there needs a fresh checkout.
- **Route.** Claude Code uses `SendMessage`. A main Codex session on Linux uses `agentspace-ask` (see `agentspace-ask --help`). If unreachable, the project asks through its own keeper or Terry.
- **Request.** It MUST give the project, hostname, platform, need and reason, both current and desired sizes for a grow, disk name or letter for a rename or removal and confirmation that work is copied off before removal. It MUST NOT contain a secret, lease ID or alias.
- **Reply.** Neither direction conveys Terry's approval or changes configuration. The project MUST record important decisions on a card and bring any instruction to run an operator command to Terry.

## Worked example

A project called `maple` needs a Linux host for its checkout, then a second machine to test it. These examples use PowerShell on the laptop and Bash on Linux. The caller MUST substitute its own project and repository and check host and disk names before running these commands. For Windows the project MUST first read [`agentspace guide windows`](on-a-windows-host.md). For agent sign-ins and Codex's Linux setup see [`agentspace guide codex`](codex-on-a-host.md).

### On the laptop

Only the laptop can register a project. A session there or Terry MAY do this once. Registration makes no machine.

```powershell
agentspace project create maple --platform linux/arm64 --repository example/maple
```

If the GitHub token is missing, the session MUST give Terry the storage command printed on stderr. Only Terry makes and enters the token. A lease works without it. Here the repository needs it.

```powershell
agentspace project show maple
agentspace lease create --project maple --host architect --platform linux/arm64 --size m --disk maple-source:32 --wait
```

**The caller MUST read the JSON `state` before connecting.** Exit 0 can mean any of the following.

- **`ready`** means the host takes SSH and the requested disk is there. The caller saves this lease's `id` in `$architectId` for the release below.
- **`pending`** means setup is still under way or waiting. After up to 30 minutes the caller can wait again with `agentspace lease get <id> --wait`, poll with plain `get` for a shorter wait or give it back. A warning on stderr says what needs attention. The lease's clock starts at `ready`.
- **`unsatisfiable`** means the request cannot be met. The `reasons` say what to change. Nothing needs releasing.

A new desktop connection MUST use `<project>-<hostname>.<project>.project.agentspace`. On this laptop the connection for the example is

```powershell
ssh maple-architect.maple.project.agentspace
```

For a single lease, the reply includes `ssh.host_alias`. For the full Git Bash path and the rules for choosing a connection see `agentspace ssh --help`.

### On the architect host

The first connection finds no checkout. With the project's token stored, `gh` and `git` work by name. Each host needs its own checkout. Terry signs Codex in once on each Linux host that runs it.

```bash
mountpoint -q /data/maple-source && gh repo clone example/maple /data/maple-source/maple
agentspace project show
agentspace lease create --host nightly-build --platform linux/arm64 --size l --disk build-files:32 --wait
```

The host knows its project. It MAY omit `--project` and cannot name another. With `--plan` it sends the local file. Only the laptop can read an epic with `--board` and `--epic`. Once the second lease is `ready`, the architect saves its `id` as `build_id` and can run a command there. This one checks the mount, clones the pushed revision on a fresh disk and runs the tests. The outer `agentspace-touch` keeps the architect host alive while it waits. The inner one keeps the test host alive. The exit code comes back to the architect.

```bash
agentspace-touch -- agentspace ssh nightly-build 'mountpoint -q /data/build-files && gh repo clone example/maple /data/build-files/maple && cd /data/build-files/maple && agentspace-touch -- cargo test'
```

If a host's command reports that the laptop did nothing (exit 69), the caller can retry later. If the connection was lost before the answer (exit 75), **the operation may already have run**. Before repeating it, the caller SHOULD check `agentspace lease list`, `agentspace copy list` or the remote command's result as appropriate.

The holder MUST renew any lease the work will outlast with `agentspace lease renew <id>` before `expires_at`. A touch leaves that deadline unchanged. An expired or released lease needs replacing before work resumes.

### Giving both machines back

The project MUST save its work before the last release. It SHOULD release each unneeded lease at once. With the second lease's `id` in `build_id`, the architect runs

```bash
agentspace lease release "$build_id"
```

Back on the laptop, with the first lease's `id` in `$architectId`, the project runs

```powershell
agentspace lease release $architectId
```

A later lease for the same name reuses that host. Giving it up permanently requires retirement.

## Where to find the details

| Task | Command |
|---|---|
| Register a project or check limits | `agentspace project create --help`, `agentspace project show --help` |
| Choose sizes, memory, GPU, disks, fast scratch, labels or a plan | `agentspace lease create --help` |
| Understand lease errors and sign-in failures | `agentspace lease --help` |
| Follow a pending lease or find a live one | `agentspace lease get --help`, `agentspace lease list --help` |
| Run a command on another host | `agentspace ssh --help` |
| Change size, keep working or finish | `agentspace lease resize --help`, `agentspace lease touch --help`, `agentspace lease renew --help`, `agentspace lease release --help` |
| Copy a disk or make a new disk with `from=` | `agentspace copy make --help`, `agentspace copy list --help`, `agentspace copy delete --help` |
