# Handoff: agentspace's architect, to run v1.15's second turn

RFC 2119 keywords; the capitals are load-bearing. Times are Eastern, 2026-12-26 unless a date is given.

**Written by `Agentspace Inception Architect (EC2)` on Terry's word**, so that T02 can be run with a cleared context. It stands alone, and replaces [handoff-v1.15.md](handoff-v1.15.md), which was T01's.
The design is D206, D208 and D209 and the layout D207, in [decisions.md](decisions.md); where they differ from this file, they are right.

## Start here

1. **Read [AGENTS.md](../AGENTS.md), then this file, then D206 to D209 whole.** Read [architect.md](architect.md), "Running a turn" and "Reviewing a pull request", before the first PR. Of T01's record, [runs/v1.15-t01.md](runs/v1.15-t01.md), read "What the design had wrong", "What went wrong" and "What was not shown".
2. **Read the private notes:** `~/briefs/v1.15/t02-private.md` (sessions' ids, the exact lines) and the last 20 lines of `~/briefs/v1.15/t01-notes.md`. The whole of the notes is history; do not read it.
3. **Arm the board watch** under Monitor for 30 minutes, and again at each expiry: `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`.
4. **T02 MUST NOT start until Terry says so in words.** He first said to start its EC2 sessions, then "actually hold the start" (7:49am). If the message that sent you here says "Start T02", that is the word, and "Starting T02" below comes first, since sessions start only on his own message.
5. **Then go on with "What T01 leaves open".** Some of it has a time.

## Where things stand

- **T01 is merged:** its ten stories, #0544 to #0552 and #0560, are in Ready For Review with #0561, Terry's own, the last merged at 7:07am as 2163cf00. #0536 is in In Progress. **Nothing of v1.15 is installed, nor of v1.14.**
- **Two GPU hosts are on,** `v115-a` (host A: driver, DCV, Tailscale) and `v115-b` (host B: Tailscale, an empty D:, no DCV), each a `g6.xlarge`. Their leases and agentspace's own `2xl` lease run to 10:55pm. The keeper and the laptop's two leads keep both hosts awake.
- **Terry's latest time for the stop is 10:00pm today,** for every agentspace host. It comes on one message to the keeper: "ready to stop for the night, everything pushed". `v115-a`'s and `v115-b`'s leases are released first and agentspace's own last, then every host is read as stopped, and again 2 minutes later (#0563).
- **T01's lead 5 (EC2), its two laptop leads, the Windows runner and the keeper are open.** Leads 1 to 4 (EC2) are archived.

## What T01 leaves open

In this order. Terry gets one step in each message, and one question at a time with a recommendation.

| # | What | How |
|---|---|---|
| 1 | **Terry opens host A's desktop with #0552's command.** He has the line and had not run it at 7:50am | He says what he sees. Right: a fingerprint of 20 pairs from `28` to `47`, then DCV's viewer with the moving scene and no name or password. Tell laptop lead 1, which reads DCV's log and sends the next step. The other steps are in `~/briefs/v1.15/morning-viewer.md`, about 15 minutes. A fault goes to EC2 lead 5, who waits for it |
| 2 | **The sign-in check on host B,** run again by the keeper at 8:20am | It counts only when its control, a plain Run Command, is **refused**. At 7:40am it was not. If it still is not, name the next time. The result goes to D205 and the run record |
| 3 | **Terry's new `aws login --remote`**, in a fresh Incognito window with the others closed | Only after 2 has counted, or when you give it up. He holds off until you say so. New stacks need a sign-in under 12 hours old (D205), so T02's new hosts wait on it |
| 4 | **Host A to `g6.4xlarge`,** which Terry offered for its 64 GB | The keeper: a lease from the installed CLI first, which makes it an `m8a.xlarge`, then `deploy -InstanceType g6.4xlarge` with the runner's build. Drop it if the look in 1 went well at 16 GB and nothing else needs it |
| 5 | **`retire`'s refusal and a removal from a stopped host (#0546)** | `~/runs/v1.15-t01-s03/live/PHASE9.md` has the lines. The list MUST show D: first, since with no disk `retire` destroys the host. It needs Terry's word for B's empty disk and for the loss of B if the program is wrong |
| 6 | **v1.14's install** | Its live check passed in every step that ran. Not run: the lease line for a failed setup, and the push to GitHub. Terry's line for the keeper is in the private notes. It was not given to him yet. It restarts the keeper program and syncs hosts, so ask him when no live check runs |
| 7 | **The test token and the scratch repository `agentspace-scratch`** | Terry revokes the one and deletes the other, after #0562's and #0556's live checks if they need it |
| 8 | **T01's close** | Fill the record's OPEN lines; take `v1.15-T01` out of `milestones.json` as text, push, and tell the keeper to pull and send `stop`; archive lead 5 and the laptop leads on Terry's yes; delete the scratch branches `v1.15/e1.15-t01-s08-plants` and `-s09-plants` |

**Questions for Terry that wait, one at a time:** the default size of a Windows GPU lease (recommend `xl`, `g6.4xlarge`, 64 GB, not `m`), and which release takes #0539 and #0563 to #0566. **#0563 matters most:** an idle GPU host that has stopped itself is started again by the laptop's board connection until its lease ends. Folding it into #0554 is worth asking, since both are the keeper's.

## Starting T02

Nine stories, cap 7 hours. **#0567 is new and not ready to build:** rule on it first, or start its lead last. With the ruling, add it to D207's table and to [plans/v1.15.json](plans/v1.15.json).

1. **Start dev leads 2, 3, 5 and 6 (EC2) on Terry's own message:** `start_session`, "user_asked", "fresh", with the prompts in `~/briefs/v1.15/start-prompts-t02.md`. All four read `~/briefs/v1.15-t02-common.md`. Skim both first. The app starts at most five working sessions without a card.
2. **The laptop's leads, 1 (#0553) and 4 (#0557), are the keeper's to start,** at Opus/high, and SHOULD wait until Terry is done with step 1 above. Their brief is `~/briefs/v1.15-t02-laptop.md`, which the keeper copies to `C:\Projects\as-runs\v115t02-lead\brief.md`. **The Windows runner is the one from T01.**
3. **When a lead is confirmed running, and not before:** move T02's nine cards, #0553 to #0559, #0562 and #0567, to In Progress; run `python3 -I ~/briefs/v1.15/start-milestone-t02.py` once; commit and push `scripts/milestones.json`; tell the keeper; tell every lead the cap's end.
4. **Arm** `bash ~/briefs/wd-v1.15-t02.sh` and `bash ~/briefs/pr-watch-v115-t02.sh` under Monitor. Touch `~/briefs/wd-v1.15-t02-<2|3|5|6|laptop1|laptop4>.stamp` at each status line.
5. **Keep notes** in `~/briefs/v1.15/t02-notes.md`, each with a time read from the clock.

| Lead | Stories | Live part |
|---|---|---|
| 1, laptop | #0553, a first boot's idle check and updates | **A new Windows host**, since a first boot happens once |
| 2, EC2 | #0554, the keeper reads every host's proof; then #0555, a touch reaches a Windows host | Host B will do; an hour without proof on a throwaway host |
| 3, EC2 | #0556, Windows steps say what went wrong; then #0559, the guide | Host B will do. The guide's commands are run by somebody else |
| 4, laptop | #0557, a dead board connection on Windows | Host B will do |
| 5, EC2 | #0558, no capacity says so; then #0562, Tailscale with nobody clicking | #0562 needs **a new GPU host** and Terry's OAuth client |
| 6, EC2 | #0567, Linux's small boot disk and data disks | **A new host of each Linux platform** |

- **Every new host takes Terry's typed word to the keeper,** and is retired on it. Ask once for all of them. His yes for tests covers `v115-a` and `v115-b` alone: disks up to 512 GiB, stops, starts, restarts and full runs. A `g6` size up to `g6.8xlarge` is approved on any Windows host the architect makes.
- **#0562 needs him early:** one Tailscale OAuth client with the scope `auth_keys`, for `tag:agentspace-gpu` alone, given to a command on the laptop's stdin. Ask when lead 5 has read whether his plan has them.
- **Merge order to aim for:** S04, S02, S06, S01, S03, S09, S08, S05, S07, each with a rebase, its Windows runner's comment and your own gates on the joined tree.

### #0567, to rule on before its lead builds

These are recommendations of the T01 architect. None was tried.
- **Two stories:** the data disks first, which Xpired waits for, then the small boot disk as a story of its own. Together they pass 3 hours.
- **Reuse #0546's half on the laptop:** `crates/agentspace-operator/src/disk.rs` holds one `PLATFORM`, and the AWS calls, tags, waits and `retire`'s check are the same. The host's half is new for Linux: find the disk by its volume ID, make the partition or file system, mount it at every boot, grow it.
- **Keep #0546's rule for a format, and measure first on Linux.** A new encrypted volume reads as zero in its first and last 4 KiB and as noise between.
- **The boot disk's size is measured, not chosen.** 8 GiB filled at the bootstrap with the swap file on it (D132). New hosts read about 6 GB used after setup. The peak during the bootstrap is what counts, and builds then have no room without a data disk, so where checkouts go is part of the ruling.
- **A Linux data disk is at most 512 GiB** (Terry). Whether Windows takes the same limit is a question for him.
- **Snapshots are not in it.** Xpired's architect agreed, and would plan 64 to 100 GiB for Unreal, one host at first.

## What T01 showed that T02 needs

- **For #0553:** on neither host had `agentspace-idle` run before the first restart or by 9:13pm, 5 minutes after the lease was `ready`. Windows Update put in two Defender entries at 9:01pm and 9:02pm and nothing else. Three hotfixes on both hosts are dated 2026-12-11, before the hosts were made: KB5137282, KB5143580 and KB5134634. The CloudWatch agent runs.
- **For #0554 and #0563:** the installed keeper program reads neither a Windows nor a `linux/amd64` host, so it never releases their leases for want of proof.
- **For #0556:** a `sync` that succeeds prints CLIXML too.
- **For #0558:** AWS's own words were met live: `up` failed with `InsufficientInstanceCapacity` on a stopped `g6.xlarge`, which started about a minute later. #0565 is the card of it.
- **For #0559:** using-agentspace.md says that a later lease on a host in use is `ready` at once; a GPU one can be `pending`. A stopped GPU host may not start again at once.
- **For #0562:** DCV MUST be stopped before Tailscale joins and started after (D208 S5). Tailscale's uninstaller leaves its login, so **a new host's first join has never been shown**. A joined host's ports are held by the tailnet's policy alone, not by Windows' firewall. `-Install` becomes a part of a full run (D208 S9).
- **No provisioning run has ever set a GPU host up, and no GPU lease has met a real host.** The first will be D207 L5's live check, or T02's new hosts.
- **A lease from the installed CLI turns a `g6` host back into an `m8a.xlarge`.** No GPU lease MAY be made with a new build before the install, since the installed keeper program shares the lease state (D206 G2a).

## What main shows, by file

Read at daa18afd. **It is reading, not running.**

| Story | Where | What is there |
|---|---|---|
| #0553 | `box/windows/install.ps1:334`, 911 | The switch-off of updates, and the idle task's trigger. The first boot's own switch-off is `infra/agentspace.yaml:213` |
| #0554 | `crates/agentspace-keeper/src/idle.rs:123`, 1298 | `READABLE_PLATFORM` is `linux/arm64` alone |
| #0555 | `crates/agentspace-cli/src/commands/reach.rs:13` | A Windows host has no stamp for a `touch` to reach |
| #0556 | `crates/agentspace-sync/src/syncing.rs:371` | "Copying box/system" for every platform; four test files hold the text |
| #0558 | `crates/agentspace-sync/src/deploy.rs`, `zone.rs` | AWS's refusal for want of capacity is a cause nowhere |
| #0562 | `crates/agentspace-operator/src/desktop.rs`; `agentspace-sync` has no word of Tailscale | `desktop -Join` is the one caller of `-Install` and `-Join` |
| #0567 | `crates/agentspace-operator/src/disk.rs:36`; `infra/agentspace.yaml:31`; `retire.rs:127` | `disk` for `windows/amd64` alone; the root of 20 GiB; `retire`'s check for disks |

## Rules you will meet first

- **"Never tell me something works or is done unless all of it was tested. Say what wasn't."** (Terry). It holds for every PR, record and message.
- **Take your own calls as approved, and bring him only what is his.** Price MUST NOT be weighed. Commands for his laptop are PowerShell, one line, tagged as such.
- **A cause is not named until it is shown.** T01's architect told him that a busy laptop had made five tests time out, and the CPU had been at 12.5% (#0566).
- **The laptop is Terry's too.** He keeps it quiet when asked, so tell him when a long run starts and ends. C: MUST keep 200 GB free, and no process of Unreal's is touched.
- **No session is archived without his yes,** though AGENTS.md lets the architect do it, since auto mode refuses it.
- **Your gates on a joined tree** are in the private notes; about 10 minutes. They run neither `box\windows\tests` nor the Windows conformance.
- **At T02's end:** its run record, every card in Ready For Review, then #0536 with them. Then D207 L5's live check of the whole path from a release build and the install, each on Terry's typed word, and Xpired told that its host can be made.
- **Next free numbers:** decision D210, D209's next ruling X6, D208's S11, question Q33, card #0568.
