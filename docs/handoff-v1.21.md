# The architect's handoff: v1.21 (#0658), nothing of ours needs the old Windows PowerShell

RFC 2119 keywords; the capitals are load-bearing. Written on the morning of 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands since the morning of 2026-12-30

**v1.21 is laid out:** D255 is the design, D256 the layout, [plans/v1.21.json](plans/v1.21.json) the plan, and #0698 to #0703 the six stories, all in one turn. **It waits on Terry's key, and nothing of it is built or tried.** Where this page and those differ, they are right: the idea below, of PowerShell 7 in the first boot, was not taken (D255 H1). When he has turned the key:

1. **Terry's paste to the keeper comes first,** the one below. The keeper makes agentspace's lease anew at the turn's size, and the Windows hosts meanwhile.
2. **When he opens your session again and says to start:** `uv run scripts/versions.py`, and the paths of `/data/d/briefs/v1.20/` and `v0641/`, copied to `v1.21/`, changed to the new build disk. The cards' texts are in `/data/d/briefs/v1.21/cards.py`.
3. **Start five dev leads that say "ready" and end their turn, then the sixth, then send each its "GO"** ([architect.md](architect.md#starting-many-dev-leads-with-no-click)). Once they are confirmed running, put #0658 and its six stories into In Progress, and then the milestones `v1.21` and `v1.21-T01`.
4. **Answer first what S01 and S02 ask FIRST** (D256 P1, P2). Each can change the design. A command that fails on a host which has never restarted is a fault of what is installed, and Terry is told.
5. **The brief of every dev lead MUST have** D255, D256's pins, and names that start with `v0658-` as the only names of hosts.

This is the paste. It approves nothing until he himself has sent it to the keeper:

```text
This is my key for v1.21 (#0658), as laid out in D256. It holds for 12 hours from this message. All of it is approved:
1. agentspace's own lease: linux/arm64, size 4xl, its own 128 GiB, with a new disk 0658-build-output of 128 GiB. When v1.21 is installed, bring the host back to size s with 8 GiB and remove 0658-build-output.
2. 32 Windows test hosts, xl, no GPU, with Microsoft's license of the Build Tools and the plain test user with a password. Make them now, and let them sleep until the architect wakes them.
3. Up to 24 more throwaway hosts at one time, on all three systems, at most 2 with a GPU.
4. Every one of these hosts has a name that starts with v0658-. Retire each when its last use is over, and by 4 hours after it was made, its disks with it. New ones MAY take their place within the 12 hours.
5. The install, once the architect says that D256 L4 has passed and no lease is pending. Restart the keeper program and sync agentspace's host with it.
6. Both relays, for as long as the architect needs them, the one for new hosts with --most 24.
```

## Start here

**This page from here on is what the layout was made from.**

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.20 (#0641) ran on 2026-12-30** and all eleven of its stories are merged. It was installed at 8:08am that day and is in Completed. Its run record is [runs/v1.20-t01.md](runs/v1.20-t01.md), its rulings are at the end of D253.
3. **Your job is v1.21, #0658** (D241): lay it out by yourself, without asking whether to, and start nothing that builds before Terry turns the key (D220). Read all of the card first. **Your host has 2 CPUs and 8 GiB for it, on his word** (2026-12-30), so build nothing there but what `uv run check.py` does, and ask for the turn's own size in the key.
4. **Read [decisions-index.md](decisions-index.md) whole** before you change something, then the decisions that it names. For this release: D96, D103, D206 W5 to W5c, D246, D247 and D254.
5. **What "laid out" means is D214,** and the order of the work is: the design as D255 and the layout as D256 in [decisions.md](decisions.md), each with its entry in the index; `docs/plans/v1.21.json`; a card for each story, a child of #0658, made in Ready For Work (Bot gets HTTP 403 for In Progress); the plan at the top of #0658; AGENTS.md's bullet;
   `uv run check.py`; the push. [plans/v1.20.json](plans/v1.20.json), D252, D253 and #0678 are the models. Then tell Terry in a few lines, with one paste for the key.
6. **On this small host `uv run check.py` takes 3 minutes,** 5 minutes 22 seconds the first time, so give it the 10-minute limit. A card is signed as his global `CLAUDE.md` says ("Sign your localswim card").

## The scope ahead: v1.21

The card has it. What has changed since it was written:

- **The new PowerShell is in:** the laptop and every Windows host made since 2026-12-29 run 7.7.1 (#0660).
- **From 7.8 on only the latest stable LTS version is taken** (Terry, 2026-12-30; D254, #0692). So "who sees a new release" has to know which versions are LTS from then on, and until then the latest stable one counts. #0692 itself is P5, waits in Backlog for late 2027, and is in no release.
- **`uv run scripts/versions.py` says already when our pin is behind.** What is open is how a new version is proven before the pin moves, and who does it.
- **5.1 is still the first shell of every new Windows host,** and of every remote command that the laptop sends in the encoded form. That is the larger half.
- **A Windows host is measured in seconds now:** about 180 to 250 from nothing to `ready`, and 58 to 67 for a change of its size. A change that costs more than a few of them MUST say so.

## What the code does today, read on 2026-12-30

Line numbers are of 0a54268e.

| Where | What runs in Windows PowerShell 5.1 |
|---|---|
| `infra/agentspace.yaml`, lines 208 to 395 | The first boot, eight steps, about 9.4 KB. EC2 takes 16 KB of user data. Step 7 makes 5.1 the login shell, until the bootstrap has Git Bash |
| `crates/agentspace-windows/src/encoded.rs` | Each remote command goes as `powershell ... -EncodedCommand`, at most 8,191 characters. `remote_command_in_pwsh` is there already, and only the desktop's proof uses it |
| `crates/agentspace-windows/src/scripts.rs` | The text of each operator step, each with three lines that keep 5.1's errors from becoming XML (`plain_errors`, #0556) |
| `crates/agentspace-push` | The push of a board token, a script of its own in the encoded form, by the head of `scripts.rs`. Look it up |
| `box/windows/setup.ps1`, 783 lines | All of it, to its end |
| `box/windows/install.ps1`, 1,735 lines | Until PowerShell 7 is there. Line 642 then starts it again in PowerShell 7 |
| `box/windows/bootstrap.ps1`, 560 lines | It is written for 5.1 |

The touch of a Windows host (`crates/agentspace-cli/src/commands/reach.rs`) and the keeper program's proof of life there (D206 W3) use PowerShell 7 already.

A count of files that name 5.1 or `powershell.exe`, without docs and plants, gives about 60, half of them tests.

**Where a new `l`'s 208.6 seconds went,** one host, 2026-12-30: the deploy 52, the start 46, the set-up 105. In the set-up PowerShell 7 took 10 seconds, `install` 9, `patch` 62, and Git, Node, `gh`, `uv` and Claude Code 23 to 36 each, side by side.

## Where the design could go

The architect's first thought, told to Terry that morning. **Nothing of it is decided, measured or built.**

1. **PowerShell 7 comes first, in the first boot itself:** the zip of D247, its digest checked by .NET in 5.1, unpacked before sshd starts. The first-boot script is then all that needs 5.1.
2. **Everything after it runs in PowerShell 7:** `setup.ps1`, `install.ps1`, `bootstrap.ps1` and every command from the laptop. What was written for 5.1 alone goes: the second start of `install.ps1`, `plain_errors`, and the double functions that install PowerShell in two files.
3. **A new version is rehearsed before the pin moves,** on a throwaway host, and `scripts/versions.py` says when one is out, by D254's rule.

**To settle in the design:**
- **What the first boot does when the download fails.** Today a host with no PowerShell 7 still answers ssh, and the set-up is tried again. That MUST NOT get worse: a host that nobody can reach is lost.
- **Hosts that were made before it.** They have PowerShell 7 at a full run, but a laptop with new programs can meet one whose PowerShell 7 is missing or cut off. So a way back to 5.1 is needed, or a proof that none is.
- **The time.** The bar is today's: no new Windows host slower than now. Part 1 takes the download out of what runs side by side, 10 seconds at the most, and it could run while the first boot does its other steps. It is measured on pairs of real hosts in the release, first of all, as v1.17 did.
- **PowerShell 7 that updates itself:** a host gets a new version at its next start (D247 Y4), and it is now the one that does the set-up.
- **Windows Server 2028** (#0659) still has 5.1 in its preview, deprecated. A host that needs it for one script alone is what this release leaves.

## What v1.20 taught, for the next layout

- **Ten dev leads at once went well.** The turn took 3 hours 51 minutes from GO to the last merge, with one story more than was laid out. The `4xl` was at 78 for 64 cores at its worst, and used 22 of its 247 GiB.
- **What cost time was the laptop:** it builds one commit at a time for new hosts, about 5 minutes each. Ask a build ahead (`new-host-times.py build --commit <sha>`).
- **Message a dev lead at work by its name,** never by its session's ID, which waits until its turn ends ([architect.md](architect.md#starting-many-dev-leads-with-no-click)).
- **Have each story read twice.** The architect called S01's program sound, and its reviewer then found five faults. A test that fails once in 23,773 results was the best find of the night (#0691): never run it again and go on.
- **Many stories add to one place of the same docs,** `conformance.md` and the plants' READMEs above all. Merge the ready ones fast, and rebase the next onto the trial of the one before (`git merge-tree` and `git commit-tree`), so that its last run goes on meanwhile.
- **A live check that waits for an hour MUST survive a minute with no network.** Four of them were lost to one.
- **The dev leads' brief, the merge script and the Windows runner's use** are in `/data/d/briefs/v1.20/` and `/data/d/briefs/v0641/` on agentspace's host, outside the repository. `common.md`, `merge.sh`, `review.sh`, `wait-win.sh` and `turn-watch.py` are worth keeping. **They name the build disk `0641-build-output`, which is gone,** so their paths change to the new one. `v0641/rulings.md` has the architect's notes of the whole night.

## What v1.20 left

| Card | What | Where it is |
|---|---|---|
| #0689 | A full boot disk still fails a set-up at its first step, and no word names the disk | v1.25, #0614 |
| #0690 | Whether Ubuntu's own updater stays on beside our patch run | v1.31, #0622 |
| #0693 | Errors that still lose the system's number | v1.31, #0622 |
| #0694 | Stops that can still meet a change of AWS's or of a person's | v1.26, #0338 |
| #0695 | The guard's start can fail on a loaded laptop | v1.26, #0338 |
| #0696 | A test of the ssh proxy that fails once in some hundred runs | v1.31, #0622 |
| #0697 | The tools for test hosts | v1.27, #0626 |

#0675, what OpsFloor needs, waits in Backlog on Terry's word for its release.

## What to know of today's state

- **A `create` MUST name its platform and its size.** The keeper program tries a waiting lease again by itself, and `attention.log` says what needs a look.
- **No build before v1.20 MAY be installed** once a lease of an `l` on Windows is in the records, since an older one does not know that size there.
- **xpired's keeper has not been told of v1.20:** its session was not running. agentspace's keeper has it on a list.
- **agentspace's own board connection was gone from 8:06 to 8:08am on 2026-12-30,** before the install, and came back by itself. Nobody knows why.

## What only Terry can say

The key that starts the turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). **The key asks for the turn's own host:** by D221 a size above what the staffing needs, its memory doubled, and a build disk with a useful name; then Windows test hosts made ahead (D235, D249), the license of the Build Tools among it, and what v1.20's paste in [handoff-v1.20.md](handoff-v1.20.md) had besides. He wants a few lines at a time, the answer first, and one paste in a block of its own.
