# The architect's handoff: v1.22 (#0640), fast disks for a project that asks

RFC 2119 keywords; the capitals are load-bearing. Written on 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands on the afternoon of 2026-12-30

- **v1.21 (#0658) is installed since 11:59am and in Completed** (Terry, on the board, 12:33pm), its seven stories with it. No host of ours but your own is there, no relay runs, no dev lead runs, and `milestones.json` holds none.
- **v1.22 is not laid out, and nothing of it is written:** no design, no plan, no story. Terry had the architect stop right after it had opened the index and D228, to clear its memory ("before laying out 1.22, write a handoff"). **So laying it out is your first work, and needs no further word** (D241).
- **Your host is small:** `linux/arm64`, 2 CPUs and 8 GiB, a resident lease that ends at 12:11pm on 2026-12-31. Build nothing there but what `uv run check.py` does, and ask for the turn's own size in the key.
- **Every dev lead of 2026-12-30 runs on Astra/high, fast tier, in Codex** (AGENTS.md, "Models by role"). A layout whose turn starts after that day MUST NOT take it as given: ask him with the key.
- **One paste of his is still open, and is his alone to send:** a rule for his global `CLAUDE.md` on the laptop, that an agent which starts `codex exec` passes `--verbosity low` and asks for terse messages. The architect gave it to him at 9:37am.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.21's run record is [runs/v1.21-t01.md](runs/v1.21-t01.md),** its rulings are at the end of D256.
3. **Your job is v1.22, #0640** (D241): lay it out by yourself, without asking whether to, and start nothing that builds before Terry turns the key (D220). Read all of the card first, the two cards folded into it among it.
4. **Read [decisions-index.md](decisions-index.md) whole** before you change something, then the decisions that it names. For this release: D217 to D219, D224, D227, D228, D234, D241 and D252.
5. **What "laid out" means is D214,** and the order of the work is: the design as D257 and the layout as D258 in [decisions.md](decisions.md), each with its entry in the index; `docs/plans/v1.22.json`; a card for each story, a child of #0640, made in Ready For Work; the plan at the top of #0640; AGENTS.md's bullet; `uv run check.py`; the push. [plans/v1.21.json](plans/v1.21.json), D255, D256 and #0698 are the models. Then tell Terry in a few lines, with one paste for the key.
6. **On the small host of between two turns `uv run check.py` takes 3 to 5 minutes,** so give it the 10-minute limit.

## The scope ahead: v1.22

The card has it. In short: a lease asks by one word for a machine with NVMe disks of its own, which agentspace makes ready at each start and which is empty at each start.

- **The measurement comes first, and it can end the release:** one real build of ours, cold and again, with its build folder on NVMe, on EBS at the lowest speed and on EBS at 1,000 MiB/s. If it gains little, the release says so and stops there. It SHOULD be the first step of the first turn, or a turn of its own before the rest is laid out, since everything else stands on it.
- **Two finds of v1.21 are folded in, and the first matters most here:** a brand-new host that AWS has no room for is never made until a person deletes its stack (#0706). Machines with NVMe are rarer, so this release would meet it often. And AWS throttles deploys when many hosts are asked for at once (#0705).
- **What a start owes since v1.20:** no room is said and tried again by itself (D252, D253), for a host that is there already. A change of type to one with NVMe goes the same way.

- **What is settled is D228, N1 to N9,** and it names the releases as they were numbered then. Read again whether each still holds: its N8, a volume that grows under a held lease, went with #0614 (v1.25), and is not this release's.
- **To settle in the design:**
  - The flag's name, and what `create` says about a disk that is erased at each stop, first of all in [the contract](using-agentspace.md#the-contract).
  - The machine types for each size and platform, by AWS's own list of today, and what a lease with `--gpu` gets, since `g6` and `g6e` have such disks always.
  - Its place: one folder under `/data` with a name of two words or more on Linux (D219), one letter on Windows that no `--disk` can take.
  - Where it is made ready: at every start, before a lease is `ready`, by the script that mounts the EBS disks today, and what a start costs by it.
  - Whether #0705 and #0706 are stories of the first turn. Neither needs the measurement, so they can run beside it, and stay if the release ends there.

## Where the code is, by a search of 2026-12-30

Not read, only found, at 6c3b8354.

| What | Where |
|---|---|
| Machine types, sizes and memory | `crates/agentspace-driver-ec2/src/sizes.rs` and `reasons.rs`, `crates/agentspace-platforms/src/lib.rs` |
| A disk made ready on a host | `box/system/agentspace-disk` and `agentspace-disks.service`, `box/windows/agentspace-disk.ps1`, `crates/agentspace-sync/src/disks_tests.rs` for how it is asked |
| Which zone a new host gets, and a type that a zone lacks | `crates/agentspace-sync/src/zone.rs`, `crates/agentspace-operator/src/regions.rs` |
| AWS has no room (#0706) | `crates/agentspace-sync/src/capacity.rs`, `stack_refusal.rs`, `machine_look.rs` and `deploy_events.rs` |
| AWS throttles a deploy (#0705) | No program of ours sets `AWS_RETRY_MODE` or `AWS_MAX_ATTEMPTS`: the aws program's own patience is all there is. Look there first |

## What v1.21 taught, for the next layout

- **Break real hosts on purpose, on hosts that run.** Every test had passed, and only a broken real host showed that a `sync` did not mend it (#0704). `scripts/live/rehearse-powershell.py` is the model of a check that ends in yes or no and counts a missing part as a no.
- **The code was no longer what took the time.** Six stories were written, read and merged in 82 minutes, of the 4 hours estimated. Windows runs, new hosts and the architect's own reading were the rest. More test hosts help only as far as one long file lets them: `test-failed-launch.ps1` takes 9 minutes by itself and SHOULD be cut by its cases.
- **Dev leads in Codex went well** ([architect.md](architect.md#dev-leads-in-codex)), and Terry has every dev lead of 2026-12-30 run there (AGENTS.md, "Models by role"). **For a turn after that day whether they do is his to say:** ask him with the key.
- **Ask at most about 12 new hosts in one second** until #0705 is mended.
- **A stack of pull requests that stand on each other** goes in fast when the architect moves each onto `main` itself, with a tree that is the same, file for file, and says so in the pull request.
- **The scripts of the turn** are in `/data/d/briefs/v1.21/` and `/data/d/briefs/v0658/` on agentspace's host, outside the repository: `common.md` and `codex.md` (the leads' briefs), `run-lead.sh`, `tell.sh`, `inbox.sh`, `full-check.sh`, `review.sh`, `post-win.sh`, `merge.sh`, `when-clean.sh`, `stack.sh`, and `l4/door-live-3.py`. **They name the build disk `0658-build-output`,** which is gone: change the paths to the next turn's disk. `run-lead.sh` needs its folders `bin` (with the small `pwsh` script), `gate`, `uv-cache`, `uv-tools` and `npm-cache` there.

## What only Terry can say

The key that starts a turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
