# The architect's handoff: running v1.23 (#0615), more than one host a project

RFC 2119 keywords; the capitals are load-bearing. Written anew on 2026-12-30 after the story breakdown, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands at 6:09pm on 2026-12-30

- **v1.23 is laid out and nothing of it is built.** The design is D259, the layout D260, and there are nine stories in Ready For Work: T01 is #0720 to #0722, T02 is #0723 to #0728. #0615 is still in Backlog, and `milestones.json` holds none.
- **Terry turned the first half of the key a little before 5:49pm,** by his paste to the keeper, word for word D260's: this host's size, 32 Windows test hosts, up to 16 others at one time with 2 GPUs, the retire of every `v0615-` host, the install once D260 L4 has passed, and a small lease at the end. **The second half is his "Start" in the architect's session.** When the prompt that sent you here says "Start", you have it, and nothing waits on him after that (D220).
- **This host is a `4xl`** since 5:51pm, 64 CPUs and 128 GiB, with 3.5 TB of its own NVMe at `/data/fast-scratch`. **A stop of the host erases that disk whole.** Its lease lives 24 hours at most, and an hour with no sign of life ends it.
- **The relay for new hosts to try runs** since 5:54pm on its default spool, at most 16 hosts and 2 with a GPU.
- **The 16 Windows test hosts were not made at 5:55pm.** Terry's paste did not name Microsoft's Build Tools license, which was the architect's omission, and the keeper asked him for it. Ask the keeper how that stands. **T01 starts without them:** they are needed at its first pull request.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read D259 and D260 whole,** in [decisions.md](decisions.md), then the nine cards, whose texts are together in `/data/d/briefs/v1.23/cards.py`. Then [architect.md, "Dev leads in Codex"](architect.md#dev-leads-in-codex) and ["Reviewing a pull request"](architect.md#reviewing-a-pull-request).
3. **Read `/data/d/briefs/v1.23/common.md` and `codex.md`,** the leads' briefs, which are finished.
4. **On "Start":**
   1. Arm two Monitors, `python3 /data/d/briefs/v1.23/follow-mail.py` and `python3 /data/d/briefs/v1.23/turn-watch.py 1 3`, and **try the first with a line of your own** before you rely on it: `bash /data/d/briefs/v1.23/tell.sh 1 "A test by the architect"`. Each ends after 30 minutes and MUST be armed again.
   2. Start each lead: `setsid -f bash /data/d/briefs/v1.23/run-lead.sh <1|2|3>`. Each says within a minute that it has started, and on which model.
   3. **Only once all three run,** move #0615 and #0720 to #0722 to In Progress, add the milestones `v1.23` (cap 7) and `v1.23-T01` (cap 2.5) to `scripts/milestones.json` as text, push, and tell the keeper.
5. **T02 starts by itself once T01 is merged:** `python3 /data/d/briefs/v1.23/make_prompts.py T02` writes the prompts 4 to 9, then `run-lead.sh 4` to `9`, and `turn-watch.py 2 6`. Ask the keeper for the second 16 Windows hosts when T01's first pull request is there.

## What is on the disk

| Where | What |
|---|---|
| `/data/d/briefs/v1.23/` | The briefs and the scripts of the turn. `tell-lead.sh <n> architect "<text>"` writes to a lead, `run-lead.sh <n> resume "<text>"` wakes one whose turn has ended |
| The same: `review.sh`, `post-win.sh`, `when-clean.sh`, `merge.sh` | Your own Linux checks of a head, the Windows result on the pull request, and the merge, which takes turns by a lock, checks the merged tree and moves the card |
| `/data/d/briefs/v0615/` | The leads' prompts, their mail, `hosts.md` with who has which test host, the spool, `evidence/` for what a record rests on |
| `/data/fast-scratch/` | Extractions, builds and runs. `bin/pwsh`, the gate's folder and the caches are made. Nothing that has to last |

- **The leads' numbers for messages** are 1 to 3 in T01 and 4 to 9 in T02. Their worktrees are `v0615-s11` to `-s13`, then `-s21` to `-s26`.
- **`uv run check.py` passed in Codex's sandbox** at 5:54pm, 27 of 27 in 46 seconds. Two pins are behind, flate2 and jsonschema: they are in #0721's prompt.

## What to look at first

- **#0720 sets the pace.** All of T02 waits for its merge. Its lead pushes the key, the records and the one reader of a host name early: read those while the rest is still under way.
- **The worst fault of this release is one host taken for another:** a disk formatted or removed, or a host stopped, that somebody else works on. Read each line that compares, deletes, stops, resizes or mounts first.
- **The rule everything rests on is D259 H5:** a record without a hostname is `architect` on `linux/arm64`, `gpu-desktop` on Windows and `architect-amd64` on `linux/amd64`. So a host's names come from its key alone, and the eleven hosts there are keep every byte.
- **Two things nobody has tried:** a stack's name with two hyphens together (#0724's first step), and a session that stays open while its alias file changes.
- **What the code said** (read on 2026-12-30 at 54ccd7a0): about 15 lines outside tests make a key and about 10 compare a lease with a host, all listed on #0720. `find_keyed` in `sync/registry.rs` looks up by project alone, and `sync/disks.rs` finds volumes by project and platform alone.

## What v1.21 and v1.22 taught

- **Every dev and every review of v1.23 is Astra/high in Codex, fast,** on Terry's word, and agentspace is his trial project for it. You are Opus/high and read each pull request whole. **Write down what Astra's reviewers find in Astra's code and what you find after them:** he wants to know, and OpsFloor's architect asked for it too.
- **A lead's question can lie unseen,** since a turn that asked something looks like one that ended. Look for open questions, not only for silence.
- **Real hosts found what no test had.** Ask for them in a turn's first minutes. One with a GPU takes 9 minutes to make and 6 to 8 to shut down (#0717).
- **The laptop builds one commit at a time, 3 to 5 minutes each.** That, real hosts and the architect's own slips set v1.22's pace, not the code.
- **A Windows check is whole or it is not one,** 13 minutes on 4 hosts, at the head that is merged.

## What only Terry can say

The license for the test hosts, if the keeper has no answer yet. Else nothing until the release is over: the install and the retires are in his paste. He wants a few lines at a time, the answer first, and one paste in a block of its own.
