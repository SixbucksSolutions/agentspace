# The architect's handoff for v1.19: plan it

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 at 3:15pm, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.18 is in Completed.** First close what is left of it, "Still open from v1.18" below. It is small, and most of it is the keeper's.
3. **Then plan v1.19 (#0639), from a new host to work running on it, much faster.** What is in a release and when it comes is yours since 2026-12-28 (D241 to D243 in [decisions.md](decisions.md)): lay it
   out without asking. **The key that starts it is Terry's.** So the plan ends in one message to him: what he gets, what it needs, and one paste.
4. **Read, in this order:** #0639 with its comments, D240 to D243, D214, D220, D221, D235, D237 and D239's rulings, then [architect.md](architect.md)'s "Breaking an epic into stories", "A turn that builds" and "AWS resources", and
   [runs/v1.18-t01.md](runs/v1.18-t01.md) for what a turn of ten stories was like.

## v1.19: what is known

**The goal is Terry's, whole:** "Faster from EC2 create to running workloads"; "you own how to realize that". An image (AMI) was a question of his and not guidance.

**Where the time goes,** measured on 2026-12-28 on three new `xl` hosts made at the same moment, from their `provision.log`:

| Step | Linux, arm64 and amd64 | Windows, no GPU |
|---|---|---|
| The stack is deployed: AWS makes the machine | 3:20 | 3:20 |
| It starts and answers | 0:07 | 0:41 |
| First sync | 1:47 | 3:08 |
| Bootstrap | 0:35 | 1:30 |
| **Second sync** | **2:55** | **2:19** |
| From `create` to `ready`, all of it | 526 and 538 s | 668 s |

A single host made alone took 409 to 420 s on Linux at size `m` and 548 to 552 s on Windows that morning. A host with a GPU took 16 minutes 33 seconds (2026-12-26): the host 4:09, tools 4:02, the GPU's
set-up with its restart 5:45, Tailscale 0:56, the last sync 1:38. A stopped Linux host that was set up before is `ready` in 25 to 43 seconds.

**The first candidate, found by reading and not tried:** the second sync (`resync`, step 7 in crates/agentspace-sync/src/provision.rs, D132) is there because `box/system/install.sh` makes the swap file only
once the bootstrap's marker is there. It runs a whole sync again for that, on Windows too, where that script does not run. Running that one step alone at the bootstrap's end could save a third of a new Linux
host's time. **Check first what else leans on it:** the full run's fingerprint (`finish_full_run`) and the read-back of the install's warnings (D138 S1).

**Not known, and to be measured first in the release:**
- What is inside the first sync, the bootstrap and AWS's 3:20, second by second. Three hosts at once were slower than one alone.
- What comes after `ready`: the clone, the toolchain and the first build of a project. The vision ends there, and nobody has timed it.
- Whether a disk made from an image is slow at first.

**The other candidates** are in the card's table: steps side by side, steps put off, fewer AWS steps in a row, an image, hosts made ahead, a project's own tools from the start.

**Weigh beside it:** #0587, the size of a GPU host's desktop. It is in v1.29 with the rest of #0642, and Xpired needs it for daily work from now on (its architect, 2026-12-28). It is small, and one GPU host
shows it, which v1.19 needs anyway.

## How to lay it out

- **Every story fits one Claude turn, all of a turn's stories start together, and nothing in a turn waits on Terry** (D214, D220).
- **The answer that can change the design comes first:** a measurement in the first minutes of the turn, as v1.17's gate was.
- **What Terry has to give, asked ahead and in one paste:** throwaway hosts by number and system, Microsoft's license if Windows hosts get the build tools, a GPU host, the size of your own lease, and the install.
  Cost is no reason to go slower. A price is given as a percent, and at 50% more or above it needs a reason.
- **Test hosts are made within 30 minutes of when they are needed** and live 4 hours at the most. Hosts are the thing under test here, so this release makes and retires many: say how many at a time.
- **The app starts five sessions without a click of his.** More go up as cards.
- **Rehearse the final check** while the last story is still open (architect.md, "AWS resources").

## The tools

- **The Windows test fleet:** `scripts/live/windows-fleet.py` on the laptop and `scripts/live/windows-fleet-run.py` here, with [windows-tests.md](windows-tests.md) as the guide. The whole Windows list takes 8 minutes
  on 12 hosts.
- **The architect's own, in `/data/d/briefs/v1.18/`, outside the repository:** `review.sh` (Linux checks of a pull request's head), `wincheck.sh` (its Windows check), `merge.sh` (checks the merged tree, merges, moves the
  card), `turn-watch.py`, and `../board-watch.py`. Each says its use at the top. Copy them to `/data/d/briefs/v1.19/` and change the paths in them. `notes.md` there is v1.18's log.
- **"Agentspace Inception keeper (laptop)"** does all that needs the laptop or AWS. `SendMessage` reaches it at `bridge:session_012pYSNqus7q5r24gWP5689M`, or by the name that `ListAgents` prints.
- **Another project's laptop session cannot be reached from here:** send through the keeper.

## Still open from v1.18

Each is done when it is struck here or in [runs/v1.18-t01.md](runs/v1.18-t01.md).

1. **The install of v1.17 and v1.18 together.** The keeper has the word since 3:12pm. It reports the time, 8 hashes, the restart of the keeper program, agentspace's host synced, and every disk lowered to 3,000 IOPS and 125 MiB/s.
   Then: put it in AGENTS.md and the run record, take the sentence that begins "Until v1.17's install" out of AGENTS.md's "Naming a data volume", and tell Terry in a line, with what was not tested.
2. **Lease lines that still give `iops=` and `mbps=`:** the keeper names the projects. Each change takes Terry's word to that project, one message each, with a paste.
3. **#393,** one line in a test: `/data/d/briefs/v1.18/dl-full.txt` has its 30-minute run, due about 3:45pm. When it is clean: comment the counts on the pull request, beginning `**Windows check` and naming the full head, and
   `bash /data/d/briefs/v1.18/merge.sh 393 <head> 0`. Then `git worktree remove /data/0623-build-output/runs/dl-w`.
4. **The Linux host that a full boot disk locked** (v0623-lin-1). The keeper reports whether a larger disk brought it back. Put what it finds on #0641, whose subject it is: a project that builds in its home folder could lock itself out.
5. **Every `v0623` host retired,** the last by its fourth hour, and AWS read for what is left. Host 40 goes when 3 is done.
6. **Dev lead 1's session** (`local_b5859912-1b95-444b-8726-bd68e38353b1`) is archived once the keeper has ended both relays, since one runs from its worktree, `.claude/worktrees/v118-s01`. Then the worktree goes.
7. **Branches to delete on GitHub:** `v1.18/architect-try386`, `v1.18/architect-try391`, `v1.18/e1.18-t01-s02`, `-s04-plants` and `-s06-plants`, and every local `v1.18/` branch.
8. **At the very end, the keeper removes the disk `0623-build-output` and puts agentspace's lease back to `xl`** (Terry's word, given). That restarts this host and ends this session's program. So nothing MAY run here then, and Terry has to
   be told just before it.

## Who you talk to

- **Terry** wants few lines, the answer first, one question a message, and what he pastes in a code block of its own. Say what was not tested. A question of his is a question and no order. Humor in conversation alone.
- **He gives the goal and you own the way** (D240 N3). Tell him when the order of the releases changes.
- **The Claude plan:** the week was 97% used at 3:15pm, with its reset at 10:00am on 2026-12-29, and the month's credits 64%. He knows and said to go on. Tell him when the credits pass 85%.
