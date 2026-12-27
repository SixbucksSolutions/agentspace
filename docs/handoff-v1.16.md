# Handoff: agentspace's architect, after v1.15

RFC 2119 keywords; the capitals are load-bearing. Times are Eastern.

**Written by `Agentspace Inception Architect (EC2)` in the night of 2026-12-26, on Terry's word,** so that a new architect can start on a new host with nothing but this repository. It stands alone.
Where it and [decisions.md](decisions.md) differ, decisions.md is right.

## Start here

1. **Read [AGENTS.md](../AGENTS.md), then this file, then D205 and D212.** Before a turn, read [architect.md](architect.md).
2. **You are on a new host** (D212), once the move below is done. Until then this session runs on the old one, whose checkout is `/home/ubuntu/agentspace`, and the move comes first. `/` is 12 GiB and `/data/d` is a data disk. The checkout is `/data/d/agentspace`. Every checkout, `target` folder and run folder MUST be under `/data/d`: check it with `mountpoint /data/d` first.
3. **Set git's identity** in the checkout to the one `main`'s commits carry, before the first commit (AGENTS.md, Git).
4. **The private notes** are in `/data/d/briefs`, copied from the old host. Read the last 60 lines of `v1.15/t02-notes.md`. The rest is history. They name `~/briefs`, `~/runs` and `/home/ubuntu/agentspace`: read those as `/data/d/briefs`, `/data/d/runs` and `/data/d/agentspace`.
5. **Arm the board watch** under Monitor, for 30 minutes, and again at each expiry: `cd /data/d/agentspace && python3 -I /data/d/briefs/board-watch.py 2>&1`.
6. **Tell the keeper you are up**, by `SendMessage` to `Agentspace Inception keeper (laptop)`. Then ask Terry for nothing until "What is open" below says so.

## Where things stand

- **v1.15 is in Completed** (Terry, 10:52pm, 2026-12-26): #0536 and its 30 stories. Its records are [runs/v1.15-t01.md](runs/v1.15-t01.md) and [runs/v1.15-t02.md](runs/v1.15-t02.md).
- **v1.15 and v1.14 are installed** on the laptop since 8:58pm, 2026-12-26, built from fe43b136. Every host but agentspace's takes the new files at its next full run.
- **No turn runs, no pull request is open, and `milestones.json` is empty.** Every dev lead and the Windows runner are archived.
- **The live GPU check after the install (D207 L5 as changed) is done but for its last steps** ([runs/v1.15-t02.md, The live GPU check](runs/v1.15-t02.md#the-live-gpu-check)). It found #0601 and #0602. `2xl`, `4xl` and Unreal itself were not shown. **Left when work stopped for the night of 2026-12-26:** the `--class r` lease's result (step 14), then `D:` removed from `v115-0536` and that host retired, and `v115-win-07` started once, timed, and retired.
- **From the first GPU, class or label lease, no older build MAY be installed** while a record holds one of them, a released one too (D206 G2).

## What is open

One thing to Terry in each message, with a recommendation.

| # | What | Whose |
|---|---|---|
| 1 | Two machines to take out of his Tailscale list, of hosts that are gone: `v115-0562-windows-amd64`, the #0549 test host and `v115-0536-windows-amd64` | Terry's, whenever he likes |
| 2 | The test token and the scratch repository `agentspace-scratch`: he revokes the one and deletes the other | Terry's |
| 3 | **The move to the new host (D212).** The keeper's steps are in `~/runs/v1.15-t02-live/replace-host.md` on the old host, the pack is made by `~/briefs/pack-keep.sh`, and Terry has said yes to it to both sessions. It has not begun | The architect's and the keeper's |
| 3a | Every agentspace host stopped by 12:00pm, 2026-12-27, on his word of 2026-12-26 for v1.15's work | The architect's and the keeper's |
| 4 | `v115-b`, the shared GPU test host, stopped: nothing needs it any more. Its retire takes Terry's typed word | The architect's to ask |
| 5 | #0557 on the real board: agentspace's own holder left alone for 30 quiet minutes, looked at three times | The keeper's |
| 6 | Xpired told that its Windows GPU host can be asked for, that a resident lease SHOULD carry `--label architect`, and that a GPU host's first setup takes the time the check measured | The architect's |
| 7 | Which release takes each loose card, below | Terry's, on a recommendation |

**Loose cards in Backlog, found by v1.14 and v1.15:** #0539, #0563 to #0566, #0569 to #0572, #0587, #0589 to #0592 and #0596 to #0602. **#0563 matters most:** an idle host that stops itself is started again by the laptop's board connection while a lease on it is still ready.
The moves of other projects' Linux hosts to small boot disks are #0577 to #0580 and #0582 to #0584, nice to have, each at its own project's time. #0581 is agentspace's own, done by D212.

## The scope ahead: v1.16

**v1.16 (#0543), actual long-lived AWS logins, is next in order and all P0** (D205): #0540, #0542, then #0541. It MUST NOT be laid out until Terry says so.
- **What is known:** the sign-in lasts 90 days. Commands on hosts go through the role `agentspace-run-command` (D195). A new host's stack was refused on a sign-in about 28 hours old. Setting an instance's tags worked at 12.07 hours, and five disk calls at 13 hours 14 minutes, when a plain Run Command was not refused yet either. **So 12 hours is where refusals can begin, not where they do**, and a check counts only with a control that is refused.
- **Until it is built,** the architect asks Terry for `aws login --remote` before a new host is made, if the last sign-in is over 12 hours old.
- After it: v1.17 (#0337) and v1.18 (#0338).

## What a turn needs on this host

- **A turn with dev leads needs a larger lease and more disk.** `m` has 4 vCPUs. A resize restarts the host and ends the architect's session, so it comes before the turn's start and on Terry's word. The builds of several leads need `D` grown, or a disk `E` for the turn (D212 R4).
- **A new disk has gp3's own speed.** On 2026-12-26 six dev leads' builds waited on 125 MiB/s, and the old root disk was raised to 1,000 MiB/s and 16,000 IOPS by hand on Terry's word. The new disks have not been.
- **Windows checks run on EC2 test hosts** (D211), made on his word, and once at the last head on the laptop.
- **Every program is built from the exact head under test,** since scripts of `box/` are built into them.
