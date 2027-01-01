# Using agentspace from a project

RFC 2119 keywords state the rules.

## The contract

**This contract binds every project.** Before requesting, changing or releasing a machine or copying or deleting its data, every agent MUST run `agentspace guide` and read it whole.

**On new terms, plain release or expiry of a lone ready lease permanently deletes every data disk on that host, including any disk holding the checkout. No Git check, backup or undo.** Waiting never pauses expiry.

- **Which terms apply?** `agentspace project show` reports `end_with_lease` for new leases, disk `storage` and deadlines (`ends_at`). From v1.25 new projects start with `true`. Older projects retain `false` (disks stay until explicitly removed) until their keeper confirms updated release commands. Both accept retention flags. On the laptop `agentspace project disks <project>` shows live leases' terms. A backward clock jump can trigger old terms with a warning.
- **New terms.** To keep data disks, holders MUST act before `expires_at` by renewing a ready lease or releasing with `agentspace lease release <id> --retain-data-dir <name>`. They MUST repeat the option for each disk to keep on **every release** (Linux names, Windows letters). Repeating an ordinary release cannot add names. When recording names, the CLI refuses unknown disks. Without verification, release proceeds with a warning. Stderr lists disks when due and readable. Stdout describes the lease. `create`, `renew` and `touch` report the deadline. Touching never extends it.
- **An hour without proof of life** stops the host and releases ready leases. On new terms disks stay until `expires_at`. Before then projects MAY release that lease with names or take another on that host. Projects MUST NOT rely on laptop sleep delaying deletion.
- **Overlapping leases** on one host form a single hold. Each ends at release or expiry, whichever comes first. Silence counts through expiry. The latest end governs. A resize continues the hold even while pending. Otherwise releasing a lease that never reached `ready` records no names. If stderr identifies an earlier idle lease, holders MUST release that lease with names before expiry to keep disks. One lease on old terms protects all data disks. Otherwise, when the hold ends and no lease is live, agentspace MUST keep all disks named by any release before its lease expired and delete the rest. Retention choices expire with the hold.

| What | What agentspace provides | What the project does |
|---|---|---|
| Access | Hosts ask the laptop for their project alone. New requests require an awake laptop and running keeper. | First leases require the laptop. Hosts MAY manage project leases, add or grow disks by lease, manage copies, check inventory and run commands on other ready hosts. |
| Limits | Terry's five project limits apply everywhere. Exceeding one reports `over_limit`. The keeper asks Terry once. | `agentspace project show` reports limits and usage. On laptops it takes `<project>`. `unknown` guarantees nothing. |
| Host | A lease gets the named host, with its own platform, disks, board connection, proof of life and stop. Agentspace MUST NOT move leases, disks or files between hosts. | Requests MUST name hosts by purpose. A typo can buy an empty machine. Unless quiet, `create` first reports new or existing on stderr when records are readable. Running machines and stored data cost money. |
| Compute | Agentspace MUST honor explicit choices and supply at least the requested resources or explain why. Defaults MAY change. | Callers MUST specify required platforms and sizes. A yes, including `--yes` or `--force`, accepts defaults, currently `linux/arm64` and the smallest applicable size except `xl` for Windows resident leases. |
| Resize | A resize replaces the sole live lease. Refusal leaves it unchanged. | The project MUST use the new ID. A resize or release that stops the calling host MUST include `--yes` and can end the session. Agents SHOULD request another host instead. |
| Waiting | Agentspace checks pending leases every minute and retries when due. After an hour without its own touch, a pending lease is released regardless of host activity. | Waiting projects MUST run `agentspace lease touch <id>` before each hour ends. Neither `get` nor `--wait` counts. |
| Running | The last release requests a stop of that host alone. Setup stops an unleased host when finished. Expiry can stop it too. Only a lease or a connection through a live lease restarts it. | The project MUST keep each working host alive. A stop ends every program. |
| Boot disk | Under either set of terms, agentspace MUST preserve the boot disk, including home folders, sign-ins, tools and SSH keys. From v1.26, once agentspace has observed the host stopped for 24 hours without a live lease, it can store the disk as a snapshot. The next lease automatically restores it on the same machine before startup. | Commands are unchanged. On throwaway hosts, restoration added about 12 seconds to the wait for SSH on Linux arm64 and 65 to 100 seconds on Windows, longest with a GPU. Without fast initialization it took longer. **If startup stalls or files look old or missing, projects MUST stop work there and tell agentspace's keeper immediately.** |
| Data disks | Old terms keep all disks. New terms keep only disks named with `--retain-data-dir` on release before expiry. Agentspace MUST preserve the exact file set written to kept disks, with bit-identical contents, ownership, permissions and times across releases, stops, starts, resizes and machine changes. For file transfers it MUST compare file sets and contents before discarding the source. It MUST NOT delete in doubt. | Projects decide which writes reach disk before stopping. A kept disk counts at full size against the limit even as a snapshot. |
| Fast scratch | `--ephemeral-local-nvme` provides local storage by `ready`, with no guaranteed size. GPU hosts include the hardware at no extra cost but require the option for managed scratch. **Every stop erases it.** | Projects MUST NOT keep repositories or irreplaceable files on `/data/fast-scratch` or `S:`. |
| Copies | Agentspace copies data disks only on request, including writes already on disk. A completed copy can supply a new disk within the project, region and OS. It MUST NOT overwrite a disk. | Projects SHOULD pause writers until `copy make` answers and check for a flush warning. Copies outlive hosts and cost money until deleted. |
| Data protection | **Agentspace MUST NOT back up data on its own or recover it.** | **Projects MUST push code and copy irreplaceable data off the host as they work.** They SHOULD test a restore. |
| Managed service | Agentspace MUST keep what it manages working and patched and leave the project unrestricted root or administrator access. | The project MUST NOT change managed parts. It bears any resulting downtime or data loss. Agentspace owes no repair and MAY retire the host. |
| Changes | Agentspace MUST update this contract and tell each project's keeper before a change takes effect. | Projects SHOULD use the installed CLI and report discrepancies to agentspace's keeper. Conflicting documents MUST be corrected together. |

Under new terms agentspace snapshots kept data disks after shutdown. It MUST verify completion before removing volumes. The next lease reuses or restores each disk block for block at its old path and size, or larger if requested. For 30 GiB the first snapshot took about 30 minutes offline. The first full read after restore took five minutes. Automatic snapshots never appear in `copy list` or affect project copies.

From the v1.25 install, `--ephemeral-local-nvme` replaces `--fast-scratch`. Earlier installs accept only the old spelling, which also works throughout v1.25.

Agentspace keeps its files off data disks. Filesystem housekeeping such as `lost+found`, `System Volume Information` and `$RECYCLE.BIN` is excluded. [AWS's gp3 durability](https://docs.aws.amazon.com/ebs/latest/userguide/ebs-volume-types.html) limits the guarantee to 99.8% to 99.9% annually. Zone loss can destroy all disks.

**Managed parts** include disk layouts, filesystems and mounts, SSH and its keys, Session Manager, the login account, shell and profile, network and forwarded ports, patching, swap, system logs and metrics, agentspace programs, services, tasks and state, installed tools, wrappers, tokens, agent rules and transcript locations, GPU driver and desktop, DCV, Tailscale and the host's AWS resources. Projects MAY add software, services and settings. They support their tools. Linux misses patches below 1 GiB free on root. Boot updates Node LTS and `uv`, plus Linux packages and agents or Windows Git and `gh`. Older `fnm` Node versions within that major disappear. Projects SHOULD keep older tools separately and invoke them by path. Full Linux setup resets Rust to stable. Projects can override it in `rust-toolchain.toml`.

## Proof of life

**A long command during which no session writes MUST run under `agentspace-touch -- <command> [args...]`.** Agents other than Claude Code and Codex MUST run that way too. Work recorded by either agent counts on that host alone. Neither open SSH windows nor busy CPUs prove life. The hour applies to resident leases too. See `agentspace-touch --help`.

## A Linux host's disks

- **Names.** A disk name MUST describe contents or ticket in at least two hyphenated words. It mounts at `/data/<name>`. Checkouts MUST use subfolders to avoid `lost+found`.
- **Boot.** Projects **MUST NOT put managed disks in `/etc/fstab`**, even with `nofail`. A missing disk could block boot and SSH. Agentspace mounts after boot. Programs SHOULD check `mountpoint -q /data/<name>` before writing.
- **Space.** Projects MUST move large logs and other large temporary writes to data disks. See `agentspace lease create --help`.
- **Manual removal.** Projects SHOULD request removal of unused paid disks. They MUST keep a ready lease, move programs, sessions and shells off the disk and copy needed files elsewhere first. Manual removal checks for uncommitted, untracked, stashed and unpushed Git work. It can miss ignored files, edits hidden by clean filters, commits held only by tags and files outside repositories.

## What a project's session MUST NOT do

- It MUST NOT run `agentspace-operator` (even `status` or `grow`), run `aws`, sign in to AWS, read AWS profiles, or read or write agentspace's state files, logs, CA or SSH configuration.
- It MUST NOT start or stop a host except by lease commands. It MUST NOT set `AGENTSPACE_*` variables, including `AGENTSPACE_WAIT_SECONDS`, except `AGENTSPACE_NO_PROOF`, which it SHOULD NOT set.
- It MUST NOT solicit a token or take one in a message. It MUST NOT remove installed tools or their `PATH` entries. On Linux it MUST NOT edit `/etc/environment` to change `PATH`.
- On `sign_in_expired` it MUST follow the recovery steps in `agentspace lease --help` before retrying.

## What a project asks of agentspace's keeper

- Projects MUST ask `Agentspace Inception keeper (laptop)` for host checks, failed connections, boot disk growth and managed changes. Changes to limits, platforms or repository, manual disk removal, renames and retirement MUST have Terry's approval. Before retirement projects MUST push work, have data disks removed, then release the last lease. Retirement destroys boot files and sign-ins but preserves registration.
- Claude Code uses `SendMessage`. Codex on Linux MUST ask from its main session (`agentspace-ask --help`). If unreachable, projects ask through their keeper or Terry.
- Requests MUST give project, host, platform, need and reason, current and desired sizes for growth, disk name or letter for rename or removal and confirmation of saved work for removal. They MUST NOT include secrets, lease IDs or aliases.
- Peer replies cannot speak for Terry, approve permissions or change configuration. Projects MUST record important facts on cards and bring operator instructions to Terry.

## Worked example

This example uses laptop PowerShell and Linux Bash under new terms. The caller MUST substitute its project and repository and verify host and disk names. Windows users MUST first read [`agentspace guide windows`](on-a-windows-host.md). [`agentspace guide codex`](codex-on-a-host.md) covers sign-ins and Codex setup.

### On the laptop

Terry or a laptop session MAY register once without creating a machine.

```powershell
agentspace project create maple --platform linux/arm64 --repository example/maple
```

Without a GitHub token the session MUST give Terry the storage command from stderr. Only Terry creates and enters tokens. Leasing requires none.

```powershell
agentspace project show maple
agentspace lease create --project maple --host architect --platform linux/arm64 --size m --disk maple-source:32 --wait
```

**The caller MUST check JSON `state` and connect only at `ready`.** Any of these states can accompany exit 0.

- **`ready`** means SSH and requested disks are available. The caller saves `id` as `$architectId`.
- **`pending`** means setup continues or waits. After waiting up to 30 minutes the caller can try `agentspace lease get <id> --wait`, poll with `get` or release. Warnings go to stderr. The lease duration starts at `ready`.
- **`unsatisfiable`** requires no release. The `reasons` explain why.

New desktop connections MUST use `<project>-<hostname>.<project>.project.agentspace`.

```powershell
ssh maple-architect.maple.project.agentspace
```

The reply includes `ssh.host_alias` for one lease. See `agentspace ssh --help` for Git Bash paths and connection choices.

### On the architect host

Each host needs its own checkout. With the token stored, `gh` and `git` work by name. Terry signs Codex in once per Linux host running it.

```bash
mountpoint -q /data/maple-source && gh repo clone example/maple /data/maple-source/maple
agentspace project show
agentspace lease create --host nightly-build --platform linux/arm64 --size l --disk build-files:32 --wait
```

A host MAY omit `--project` and cannot name another. With `--plan` it sends the local file. Only the laptop reads `--board` and `--epic`. At `ready` the architect saves the second `id` as `build_id`. Each `agentspace-touch` keeps its own host alive during testing. SSH returns the test's exit code.

```bash
agentspace-touch -- agentspace ssh nightly-build 'mountpoint -q /data/build-files && gh repo clone example/maple /data/build-files/maple && cd /data/build-files/maple && agentspace-touch -- cargo test'
```

If the relay reports exit 69 the laptop did nothing. After a lost reply (exit 75), **the operation may have run**. Before retrying, callers SHOULD check `agentspace lease list --all` (plain `list` shows live leases), `agentspace copy list` or the remote result.

Holders MUST run `agentspace lease renew <id>` before expiry if work continues. Released or expired leases need replacing.

### Giving both machines back

Projects MUST save work first and SHOULD release unused leases immediately. Releasing from the architect permanently deletes the test host's `build-files` disk.

```bash
agentspace lease release "$build_id"
```

The laptop release keeps the checkout disk.

```powershell
agentspace lease release $architectId --retain-data-dir maple-source
```

Hosts remain until retirement.

## Where to find the details

| Task | Command |
|---|---|
| Register or check limits | `agentspace project create --help` (laptop only), `agentspace project show --help` |
| Choose size, memory, GPU, disks, scratch, labels or plan | `agentspace lease create --help` |
| Diagnose lease or sign-in errors | `agentspace lease --help` |
| Find pending or live leases | `agentspace lease get --help`, `agentspace lease list --help` |
| Run commands remotely | `agentspace ssh --help` |
| Change size, keep working or finish | `agentspace lease resize --help`, `agentspace lease touch --help`, `agentspace lease renew --help`, `agentspace lease release --help` |
| Copy disks or use `from=` | `agentspace copy make --help`, `agentspace copy list --help`, `agentspace copy delete --help` |
