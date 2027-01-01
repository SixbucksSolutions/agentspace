# New hosts: how to make them, time them and compare them

RFC 2119 keywords; the capitals are load-bearing.

## What it is for

A change to how a host is set up MUST be shown on new hosts: how long each takes, and that a fast one is the same as one
made the old way ([D244](decisions.md#d244-v119s-design-the-laptop-says-it-once-aws-makes-only-the-machine-and-there-is-no-image)
B8 and B9, [D245](decisions.md#d245-v119s-layout-six-stories-at-once-then-two) P5). A host is made by the pushed commit's own
programs, under a folder of its own on the laptop, never by the installed ones, and never for a project that somebody works in.

| Program | Runs on | Who runs it | For what |
|---|---|---|---|
| `scripts\live\new-host-times.py relay`, `here` | The laptop, with `uv run` | Agentspace's keeper | Take jobs; look at or retire hosts |
| `scripts/live/new-host-times.py`, the rest | Agentspace's EC2 host | A dev lead, or the architect | Make, time, change, script, retire |
| `scripts/live/compare-hosts.py` | Agentspace's EC2 host | A dev lead, or the architect | Whether two hosts are the same |
| `scripts/live/secret-places.py` | Agentspace's EC2 host | A dev lead, or the architect | Whether a secret is where none belongs |

## The keeper's steps on the laptop

Before the relay starts:
- The checkout MUST hold the program. Its builds are of pushed commits, from GitHub's archive, with the laptop's Rust.
- `%USERPROFILE%\.ssh\config` MUST have `Include agentspace.d/*` above its first `Host` or `Match` line, or the relay refuses.
- The AWS sign-in MUST be fresh ([README, The Run Command role](../README.md#the-run-command-role)).
- C: MUST have 200 GB free for a build ([AGENTS.md, The laptop's disk](../AGENTS.md#the-laptops-disk)), or none is made.

```
uv run scripts\live\new-host-times.py relay --from host-001.agentspace.project.agentspace
```

- It runs until Ctrl+C. It MUST stay running while any host is there, since only it retires an old one.
- The program that it starts on the EC2 host is the one in `/data/d/agentspace`; `--ec2-script <path>` names another.
- `--most <n>` (16) and `--most-gpu <n>` (2) limit the hosts that are there at one time.
- **A second relay beside the first** MUST have a folder of its own (`--work`), a spool of its own (`--feed-command "python3 -I
  /data/d/agentspace/scripts/live/new-host-times.py --spool <dir> feed"`), and hosts' numbers that the first does not reach
  (`--first 51`), since a host's name is its project's. Each command on the EC2 host then gives `--spool <dir>`.
- A change of the ssh configuration while it runs stops all work but `status` and `retire`. Start the relay again.
- A relay that starts after one that ended early names each host that was not made to its end. Retire those.

With no relay, or beside one, `uv run scripts\live\new-host-times.py here status`, `here retire <host> ...` and
`here retire --all` look at the hosts and retire them.

## The lead's commands

On agentspace's EC2 host. A new commit's first job waits for its build on the laptop, so run `make` in the background.

```
N="uv run scripts/live/new-host-times.py"
$N make --card <card> --system arm --commit <new> --against <old>      # A pair, started at the same moment
$N make --card <card> --system arm,amd,win --commit <new> --against <old> --times 3 --first-work
$N make --card <card> --system win --bare --commit <new>                # The first boot alone, with nothing of agentspace on it
$N build --commit <sha>                                                 # The laptop's build alone, ahead of a make
$N make --card <card> --system arm --commit <sha> --disk size-change-proof:32   # D:32 on Windows; 32 to 512 GiB, 4 at most
$N size <host> ... --size l
$N restart <host> ...
$N update <host> ... --commit <sha>
$N sync <host> ... --commit <sha>
$N first-work <host> ...
$N script <host> < x.sh                                                 # Or x.ps1 on Windows; --timeout <seconds>
$N status
$N times <host> ...
$N retire <host> ...
```

- `size`, `restart` and `update` stop the host first and wait until AWS says `stopped`, so that each time begins at one place.
- `update` to a commit older than v1.20 is refused for a host that has had a lease with `--for`, before the host is stopped: that
  commit's programs could not read the host's leases, nor retire it ([state.md, What `for` adds](state.md#what-for-adds)).
  `--against <old>` has no such limit, since each host has leases of its own.
- `script` runs bash on Linux, PowerShell 7 on Windows, 5.1 on a bare host. Its output is masked, and its exit is the script's.
- Exit 0 is all done, 1 a host failed, 2 refused with nothing done, 3 no answer in time.

## Fast scratch

From v1.25, `make` and `size` take `--ephemeral-local-nvme`. The relay reads the help of each build under test and uses its spelling of the option. The flag applies to that lease alone. A
`size` at the same size without it asks for a plain machine again. So do `restart` and `update`.
A bare host has no lease and cannot take the flag. Once any lease has asked for it, the relay
refuses a `sync` or `update` to programs whose help lacks both spellings.

For the fast scratch part of D258 L4 the keeper MUST run the updated relay, with room for seven
hosts at once and two with GPUs. The architect runs the following on agentspace's EC2 host
with the approved pushed commit. It makes eight throwaway hosts for #0640 and retires them.

```
uv run scripts/live/fast-scratch.py --commit <sha>
```

- On each platform, the check writes 512 MiB and a marker to the machine's own disk and a second
  marker to a 32 GiB data disk. The write including the flush MUST beat 125 MiB/s. A reboot MUST
  keep both files. The relay then stops the host with the lease held and waits for a confirmed stop.
  The next SSH connection starts it. The scratch file MUST be gone and the data hash unchanged.
- On each Linux architecture, two hosts start side by side three times. Each time shown runs from
  the lease request to `ready`, excluding the stop. The plain host MUST refuse a second request for
  scratch with `no_capacity`, take scratch after release and give it back on the following lease.
  The check tries a write with no disk, holds the other host's disk open during setup and checks SSH.
- A Windows GPU host at `xl` shows that an unclaimed disk stays raw. The check formats that
  throwaway local disk as a project's own, then verifies that setup refuses it and preserves its file.
  Two other GPU hosts show one disk at `xl` and two as one drive at `2xl`.
- The final line is `Yes` (exit 0) only with all evidence and retirements confirmed. A failure or
  missing check gives `No` (exit 1). With `--trial arm`, `--trial amd` or `--trial win`, only the first
  check runs on one new host and the answer is always `No`. An interrupted run or unconfirmed
  retirement MUST be checked by the keeper with `here status` and any remaining hosts retired.

## Sync without a restart

`sync` uses the requested commit's operator on a running, provisioned host. It leaves the host running
and records the commit for the next job. It reports the PowerShell warning and counts other install
warnings without copying their text. `update` stops the host first. Both refuse a build too old to read
its leases.

The [PowerShell rehearsal](new-powershell.md) gives each group of new hosts a separate mark. The
relay records it with the reservation, so a retire can find the group even after a lost reply.
An older relay refuses this kind of make. The keeper MUST use the relay from the checkout that
supports the rehearsal. Ordinary makes, scripts and retires still use the same spool.

## A host's life

A host's name is `v<card>-<arm|amd|win|gpu>-<nn><letter>`. The letters of one `make` go `a` for `--commit`, `b` for
`--against`, and on in turns with `--times`. `compare-hosts.py` and `secret-places.py` take these names.

**In the EC2 console a host reads `agentspace - project: agentspace - Linux/arm64 - #0660-arm-01a`**, since each lease is asked
for with `--for agentspace --label <card>-<system>-<nn><letter>` ([D248](decisions.md#d248-a-throwaway-hosts-name-in-ec2-says-whom-it-is-for-and-what-it-is)).
A commit older than v1.20 knows less of that. Its host's name then says less, and the relay says so. A bare host has no lease,
and no such name.

| System | Platform | Size when none is named |
|---|---|---|
| `arm` | `linux/arm64` | `m` |
| `amd` | `linux/amd64` | `m` |
| `win` | `windows/amd64` | `xl` |
| `gpu` | `windows/amd64`, one `l4` | `xl` |

- **Nobody else ends these hosts.** The installed keeper and guard do not know them. Retire each as soon as it has been read.
- A host stops itself after an hour without proof of life, as any does, and its disk is still paid for. **A bare host does not
  stop itself for a day,** so with no relay running each MUST be retired by hand: `here retire --all`.
- A host older than 4 hours takes no work but `retire`, and the relay retires it, once its work is done. When that fails, the
  relay tries again every 10 minutes, and each command on the EC2 host says `ALARM:` with the reason for an hour.
- A data disk is asked for again at each `size`, `restart` and `update`. The retire deletes it with everything on it.
- A retire waits for a run that is still under way, since such a run goes on when its relay has ended.
- One work at a time on a host: a second one is refused. A retire of several leaves out the one at work, and names it.
  A host that is retired already is no fault in it.
- A host's home on the laptop holds copies of the public key, `CLAUDE.md`, `regions.json` and `stack-parameters.json`, its
  own CA, and links to the real `.aws` and `go`. It has no GitHub token.
- The home of a host with a GPU also has a second name (a hard link) of the laptop's `tailscale-client.json`, so that the host
  joins Tailscale. The retire takes that name away. The device stays listed in Tailscale until a person removes it there.
- `LOCALAPPDATA` is the laptop's own, so a new host is given the localswim credential as any new host is. It goes with the disk.
- A host that failed stays, named `FAILED`, so that it can be looked at. It counts toward the limit until it is retired.

**What is left on the laptop** is `%USERPROFILE%\as-new-hosts`: the hosts' file, each host's home under `h\` and each
commit's programs under `b\`. The program deletes no home. **The folder MUST NOT be deleted while a link is in it,** since a
delete that follows a link would empty the real `.aws` or `go`. A person MAY delete it once `here status` says
`No host is there` and no link is left. In `cmd`, `dir /AL /S %USERPROFILE%\as-new-hosts\h` MUST find nothing first.

## A host that AWS seems to have no room for

A shortage cannot be ordered from AWS. `scripts\live\no-room.py` plays one on a real host that `make` made, so that what a lease
says then, and the try that ends it, are seen for real (#0679, [D253](decisions.md#d253-v120s-layout-ten-stories-at-once-in-one-turn)
P6). It answers `ec2 start-instances` alone, in AWS's own words, for some minutes. Every other call goes to AWS as it came. The
keeper runs it on the laptop, from the same checkout as the relay:

```
uv run scripts\live\no-room.py show <host> --minutes 10
uv run scripts\live\no-room.py prepare <host> --minutes 10
```

- `show` stops the host, asks for a lease at the size and GPU it was made with, reads it every 10 seconds, and prints each new line and each try with its seconds.
  Exit 0 is a lease that said that AWS has no room and was then `ready`. 1 is anything else, and 2 is refused.
- `prepare` stops nothing and asks for nothing. It prints `AGENTSPACE_PROVISION_CMD=<path>`, for a check in which another
  program starts the tries. That program, and whatever asks for the lease, MUST be given that variable. The path is printed with
  `%USERPROFILE%` in the profile's place, so that no user name is shown. The minutes begin at once.
- The host has to be stopped for a start to be asked at all. One with a data disk is refused, since `show` asks for none.
- The lease and the host are left as they are, for the host's retire.
- Its tests, `scripts/test-no-room.py`, run it against stand-ins, on Linux. On 2026-12-30 it ran once from the laptop, on a
  `linux/arm64` host: 11 tries, each about a minute after the last, and the lease was `ready` 30 seconds after the first try
  past the 10 minutes. `prepare` has not run on the laptop, and no Windows host has been shown with either.

## How a table is read

- One column is a host, with its commit and size; one row is a time in seconds, the laptop's for `create` to `ready` and
  `ready` to the first ssh. The log's rows are each step's seconds since the line before it. A line that says its own
  `seconds=` is told by them, a `setup part` among those, since the parts run side by side. The log's times are whole seconds,
  so each row is right to about one. An empty cell is a step that the host's log does not have.
- `Slower:` names each row where one host took at least 10 seconds and a fifth more than the host made beside it.
- A build on the laptop slows the hosts that are made beside it. It runs at low priority, and the table names each host that
  had one beside it. Such a time SHOULD NOT be used.
- Hosts made at the same moment slow each other down, so hosts SHOULD be compared only within one command.
- `times` prints every kept timing of the named hosts side by side. They are kept in `~/.new-hosts/times` on the EC2 host,
  with the log's steps and the stack's events.

## The first work

With `make --first-work`, or `first-work <host>`: what comes right after `ready`
([D244](decisions.md#d244-v119s-design-the-laptop-says-it-once-aws-makes-only-the-machine-and-there-is-no-image) B9). The host
clones agentspace's public repository, with no credential, at its own commit, into a new folder that is removed however it
ends. Each part is timed on the host, and `create` to the end of it on the laptop.

| System | What runs | Why |
|---|---|---|
| Linux | The clone, then `cargo build --workspace` | The bootstrap installs Rust. The first build fetches the toolchain the repository pins |
| Windows | The clone, then `cargo fetch --locked` if the host has `cargo` | See below |

- A Windows host has Git, and no Rust: [`bootstrap.ps1`](../box/windows/bootstrap.ps1) installs none. So a new one has the
  clone alone, and the table says so. Rust is the project's to install, and this program installs nothing.
- No build is tried on Windows: the C++ build tools need Microsoft's license, which nobody accepted for these hosts.
- The script reads the machine's and the user's `PATH` again, since `sshd` MAY still hold the one from before the bootstrap.
- A long command runs under `agentspace-touch --` when the host has it, so that the host does not stop itself.
- A second `first-work` on a host is not a first build: the crates are there already.

## Comparing two hosts

```
uv run scripts/live/compare-hosts.py pair <a> <b> --out <folder>
uv run scripts/live/secret-places.py look <host> --out <file>
uv run scripts/live/secret-places.py judge <file>
```

- `pair` takes two hosts of one system, collects both, compares them, and looks for secrets on each. Its folder MUST NOT hold
  a document of either host yet, and two documents of one host are refused.
- `look` writes what a host answered to a file that MUST NOT exist yet, and `judge` reads it. Neither holds a secret's value.
- Exit 0 is nothing amiss, 1 names each fault, and 2 means that something could not be read or compared, which is no pass.

A fault MUST be fixed, or listed with its reason:

| List | Holds |
|---|---|
| `scripts/live/compare-hosts-differences.json` | What MAY differ between two hosts, by section and pattern |
| `scripts/live/secret-places.json` | Where a secret belongs, and what the look passes over |

An entry is added as the file's others are written: the narrowest pattern that takes it, the systems it holds for, and a
`reason` that says why the difference or the secret is right. An entry MUST NOT be added only to make a run pass. The entry
goes in the pull request, where its reason is read.

## What was tried, and what was not

On 2026-12-28 six dev leads made hosts of every system with it. Pairs that main's programs made on both sides compared as the
same, with no secret out of its place, on `linux/arm64`, `linux/amd64` and `windows/amd64`. Data disks, resizes, updates,
scripts on bare hosts and the retires ran on real hosts.

- The retire that the relay makes by itself after 4 hours, and its alarm, have run only against stand-ins. So has `restart`.
- No fault was planted on a real host: that a difference, a secret or a slow step is found is shown by the tests.
- No GPU pair has been compared.
- On Windows a process's own environment, the event logs but PowerShell's, files that Windows holds locked, and the registry
  but for Winlogon and the services' own variables are not read. The look says so in its output. A host that has no
  `PowerShellCore/Operational`, PowerShell 7's log, has nothing of it read, and its look says that too.
- Two programs with the same `--help` text and nearly one size, such as two builds of the board's program, MAY pass as one.
- A tool fetched from the internet that moved between two hosts is told as `Moved`, however far and in whichever direction,
  and what changed inside it is not judged.
