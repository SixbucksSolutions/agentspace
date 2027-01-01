# The architect's handoff: v1.25 (#0614), storage a project pays for is storage it asks for

RFC 2119 keywords; the capitals are load-bearing. Written anew on 2026-12-31, for an architect who remembers nothing. It stands alone. Times are Eastern.

**v1.25 was run that night, and this page is history.** The architect who goes on reads [handoff-v1.27.md](handoff-v1.27.md).

## Where it stands on 2026-12-31

- **v1.24 (#0643), a project helps itself, is installed since 5:34am and in Completed since 10:06am,** with its ten stories. Its records are [runs/v1.24-t01.md](runs/v1.24-t01.md) and [runs/v1.24-t02.md](runs/v1.24-t02.md), and its rulings S1 to S19 are at the end of D262. No dev lead runs, no test host is left, and `milestones.json` holds none.
- **v1.25 is laid out since the same day, by D265 (its design) and D266 (its layout),** on Terry's word: #0740 to #0750 in Ready For Work, #0614 in Backlog. What follows "Start here" was written before the layout. Where it and D265 or D266 differ, they are right.
- **Terry has turned the key:** he said so to the architect, by 10:16pm on 2026-12-31, and gave the keeper the text below. "Run it" says what to do.
- **His goal for the plan:** v1.25's programs on his laptop in the least wall-clock time, with AWS resources "to prudently optimize for wall clock time".
- **Your host at 11:12am was an `xl`,** 16 CPUs and 30 GiB, on a lease that ends at 6:37pm. An hour with no sign of life ends it sooner. It has no `/data/fast-scratch`, and its boot disk is 78% full (2.4 GB free), so a build belongs on `/data/d`. That is enough to plan on: `uv run check.py` takes 40 to 75 seconds.
- **Dev leads, writers and reviewers run on Astra/high in Codex, fast,** by his standing order of that day (AGENTS.md, "Models by role"). Do not ask for it again.

## Run it

**The key, whole, as Terry gave it to the keeper.** It covers both turns, the hosts, the retires and the install. The architect MUST NOT ask him again for anything in it.

```text
KEY for agentspace v1.25 (#0614). My yes to all of this, ahead of time. The details are in docs/decisions.md, D265 and D266.

Do now, in this order:
1. Resize the architect's host to 4xl with --fast-scratch, up to 24h. It ends the architect's session; I know.
2. Make 36 Windows test hosts at xl in agentspace-tests, named 0614-win-NN-tests: 24 at once, 12 right behind. The architect names two of them for --fast-scratch. I accept Microsoft's license for their Build Tools. They sleep when there is nothing to run.
3. Send docs/v1.25-keeper-message.md to every project's keeper.
4. When the architect's host answers, send the architect's session this whole text: it is my start for both turns. If nothing comes back in 5 minutes, ask me to open that session and type Start.

Also yes to:
- One more linux/arm64 host for checks, 2xl with --fast-scratch, made by the architect.
- Up to 24 throwaway hosts at one time, Linux and Windows, projects v0614-..., no GPU, with their disks and snapshots.
- Retire every one of these hosts, with disks and snapshots, when its last use is over and within 6 hours of being made. You need no further word from me for each.
- Install v1.25 and restart the keeper program as soon as D266 L6 is met: the live check says yes, main is the tree it ran on, no lease is pending, and the dry run on my real leases deletes nothing. Then sync the running hosts.
- Afterwards, put the architect's host back to m with 16 GiB.

My decisions:
- agentspace may delete a project's data disks by itself, by D265: at the last release for each disk that no release named, and at a lease's end for all. An hour of silence only stops the host; its disks stay until that lease's end.
- Each project gets this only after the install, once its keeper has confirmed that its release lines name what to keep. You turn it on then, without asking me. New projects have it from the start. agentspace's own project waits until /data/d has a name.
- A kept disk becomes a snapshot while its host is off, and comes back at the size it had, not cut to under 1 GB free.
- --fast-scratch keeps working for one more release.
```

**What is done and what is not:** the cards, the plan and the keeper's message to the projects are there. The leads' common brief, their pins and their prompts are not written. No milestone is set, and no card has moved.

1. **Look at the host first:** `nproc` says 64, and `/data/fast-scratch` is mounted. When it does not, the keeper's resize is still to come, and it will end this session's program: ask `Agentspace Inception keeper (laptop)` where it stands, and start no lead before it.
2. **Read** D265 and D266 whole, the eleven cards, and [architect.md](architect.md): "Running a turn", "Dev leads in Codex", "AWS resources that cut the time to production". D261, D262 and [runs/v1.24-t01.md](runs/v1.24-t01.md) are the model of a run like this one.
3. **Take the second host at once,** since it needs nobody: `agentspace lease create --host 0614-check-runs --platform linux/arm64 --size 2xl --fast-scratch --ttl 12h --wait`, after `agentspace guide`. Renew both leases before they end.
4. **Write the brief, the pins and the seven prompts** from `/data/d/briefs/v1.24/` (`common.md`, `codex.md`, `pins.md`, `make_prompts.py`, `run-lead.sh`, `turn-watch.py`, and the check and merge scripts) into `/data/d/briefs/v1.25/`. They name the folder `/data/d/briefs/v0643` and hosts `v0643-`: it is `v0614` now. Try `uv run check.py` in Codex's sandbox, and the mail's watch with a line of your own.
5. **Start T01's seven leads,** each Astra/high, in Codex, fast. Once they run: #0614 and T01's seven cards to In Progress, `v1.25` (cap 5.5 hours) and `v1.25-T01` (cap 3) into `scripts/milestones.json`, and a message to the keeper.
6. **Ask the keeper, in one message,** for the relay to the Windows hosts, which two of them get an NVMe disk (T01-S02's trial), and the 8 hosts for T01-S07's numbers.
7. **Keep this order:** #0740 is merged first, as soon as it is green. #0746's first answer can stop #0743 and T02. The whole Windows list runs on the first stack that compiles. Each lead sends its "FIRST" list before it builds on it.
8. **T02's four start by themselves** when T01 is merged. Its last stack gets the live check and both whole runs before its merge (D266, "What sets the pace").
9. **The install is the keeper's** when D266 L6 is met. Then L7, the run records, the retires read back from AWS, and the epic to Ready For Review.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read all of #0614 first:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 614`, with what is folded in, #0619, #0689 and #0739, its comments (`localswim comment list`) and its one attachment, Terry's own notes.
3. **Read [decisions-index.md](decisions-index.md) whole,** then the decisions that it names. For this release: D217 K2 to K6, D219, D223, D224, D226 to D230, D235, D237, D243, D252, D257, D259 H9, D261 G9, D262 with its rulings, D263 and D264. Then [architect.md](architect.md): "Breaking an epic into stories", "Dev leads in Codex" and "AWS resources that cut the time to production".
4. **Settle #0619 on paper,** then the design as D265 and the layout as D266 in [decisions.md](decisions.md), each with its entry in the index and a mark on every decision that they change.
5. **Lay it out by D214:** `docs/plans/v1.25.json`; a card for each story, a child of #0614, made in Ready For Work, with `blocks` where one waits; the plan, its turns and its staffing at the top of #0614; AGENTS.md's bullet; the roadmap's row; `uv run check.py`; the push. The models are D261, D262, [plans/v1.24.json](plans/v1.24.json) and card #0731. `/data/d/briefs/v1.24/` has `make_cards.py`, `cards.py` and `epic.py`, which made v1.24's.
6. **Then tell Terry in a few lines,** with one paste for the key in a block of its own (D220): the hosts, the license, the retires, the install and all that only he can say, together. Start nothing that builds, and no machine, before he has sent it.

## Where v1.24's time went, from the key to the laptop

| From | To | Minutes | What |
|---|---|---|---|
| 2:36am | 2:45am | 9 | The key, the host's growth, the leads' start |
| 2:45am | 3:58am | 73 | T01. The code was there after 15, and what followed was old Windows tests, found in three runs one after another |
| 3:59am | 4:40am | 41 | T02 |
| 4:40am | 5:30am | 50 | The live check on real hosts (39), every test at `main`, and a second round of those for one test that failed by chance |
| 5:30am | 5:34am | 4 | The projects told, and the install |

**What that says about this layout** (yours to weigh, none of it is decided):
- **The 50 minutes after the last merge are the longest stretch with no code in it.** A whole live check on the last stack's tree, before it is merged, counts as well when `main` ends as that same tree, byte for byte. That has been done for tests (v1.23, v1.24) and not yet for a live check.
- **The faster checks (D263) pay only for what comes after them,** so they are in the first turn, and in the first minutes of it. They touch `crates/agentspace-operator/tests/disk.rs`, which any story on disks touches too, so those two MUST NOT be in one turn, or have one owner.
- **What needs a real host to be known belongs into the first turn beside them:** way A against way B with a disk that holds real amounts of files, on each system, and a host that boots with its disks deleted. The deletion's code waits on both.
- **The keepers' confirmations could hold the install for hours,** since eight projects MUST have confirmed (the card, "Before its install"). Ask them at the key, not after the live check, or have the programs go in with deletion off for a project that has not answered.

## What to ask AWS for

**The bound is Terry's: prudent, not frugal** (AGENTS.md, "Sizing a host before it runs agents"). Ask for all that shortens the time and nothing that stands idle, and give a price as a percent. The figures to begin from:

| What | v1.24 had | For v1.25 |
|---|---|---|
| agentspace's own host | `4xl`, 128 GiB, `--fast-scratch` | The same, unless your staffing's peak says less. Ten leads used 22 GiB at the most. Its load reached 60 on 64 cores with six leads, and 160 in v1.23 |
| A second host for checks | None | D263 G4: `linux/arm64`, `--fast-scratch`, of the project `agentspace`, from six leads on. You make and release it yourself with `agentspace lease create`, once the key is there |
| Windows test hosts, `agentspace-tests`, named `0614-win-NN-tests` | 32, `xl`, 16 at the key and 16 later | By D235's rule 2: the minutes of all pieces, 263, against the longest piece AFTER the first turn's cuts. 20 made a run no shorter than 10 did. Two to four of them with `--fast-scratch` for D263 G3 |
| Hosts to measure and to try on, projects named `v0614-` | Up to 12 at one time | Way A against B needs pairs on Linux and on Windows, at the same time. The live check took three waves of 12: 24 at one time would have made it shorter, if the laptop's relay carries it (`--most` was 12) |
| The account's room | About 700 of 1,920 vCPUs | Not in the way |

**In the key, in Terry's words before:** Microsoft's Build Tools license on the Windows hosts; the retire of every test host, with its disks and copies, when its last use is over and by a time that he names (he gave 12 hours for v1.24, and D235's rule says 4); no GPU host unless the plan says why; the install and the restart of the keeper program; and your own host's size at the end. **The sign-in to AWS is of 2026-12-27 and lasts 90 days,** so nobody signs in anew.

## The scope ahead

**This is the first release that deletes a project's data by itself.** Everything else in it is small beside that, but for the checks, which come first. Terry's own words on the card are strict on both sides: a data volume that nobody marked to survive MUST go at the last lease's end, and nothing MAY go unless agentspace is certain that the end has come.

| Part | In short | What it stands on |
|---|---|---|
| **First, checks that end sooner** (D263, Terry's word of 2026-12-31) | One test that waits a real 5 minutes holds up both whole runs. That one first, then runs side by side, finer pieces, NVMe tried on two Windows hosts, and a second host for checks | `crates/agentspace-operator/tests/disk.rs` and `desktop.rs`, `scripts/live/windows-fleet-host.py` and `-parts.json`, `check.py` |
| **A, what ends a lease** | #0619, to be settled on paper first: an hour of silence, an expiry and a release are three things, and only two of them delete | `crates/agentspace-state/src/live.rs`, the keeper's idle backstop, the guard |
| **B, the mark and the deletion** | `lease release --retain-data-dir <name>`, in Terry's sketch. What is not marked is deleted, and at an expiry all of it | A disk's tags are the one record of it (D259 H9) |
| **C, what is kept is cut to size** | A smaller volume, or a copy and no volume, measured before one is chosen | `agentspace-copies` makes copies and disks from them since v1.24 |
| **D, a host boots whatever became of its disks** | To be shown on a real host of each system before anything deletes by itself | `agentspace-disks.service`, `agentspace-boot.ps1` |
| **E, a full boot disk** (#0689) | A set-up goes through, or the lease's line names the disk | `SETUP_RUN` in agentspace-platforms |
| **F, `lease list` shows what is live** (#0739) | Found by the first real agents: 34 KB of old leases for one question | `lease list`, the guide, what reads the list today |
| **G, `--fast-scratch` becomes `--ephemeral-local-nvme`** (D264, Terry's word of 2026-12-31) | The word that people and agents type. The guide for other agents MUST have it from the install on, held by a check. The record's member and the folder stay. In 150 files, so one owner, and not beside another story that writes the lease CLI | `crates/agentspace-cli`, `crates/agentspace-driver-ec2`, `conformance/`, the guide |

## What the code says (read on 2026-12-31 at the end of v1.24)

- **A silent hour ends a lease in the same state as a release:** the keeper's idle backstop writes `released`. So a record cannot tell a project's own release from agentspace's. That has to change before anything deletes (#0619, question 1).
- **The one place that every release goes through** is `release_id` in `crates/agentspace-cli/src/commands/release.rs`. The host's stop is asked by `ask_after_release` (`crates/agentspace-driver-ec2/src/stop.rs`), started detached, and a deletion belongs behind that stop and not before it.
- **A release on a host by its own agent answers first and stops after** (#0738). An agent that gives its own host back reads the answer, so what will be deleted MUST be in it.
- **A disk's life is in `crates/agentspace-sync/src/disks.rs`:** made, grown, attached, removed, each by the volume's own tags. `may_change_disks` (`disk_gate.rs`) is the gate that says no while a stack changes. `disk -Remove` looks for work that is not pushed; the card says that this release's deletion MUST NOT.
- **A copy is an EBS snapshot that a project asks for** (D261 G9): `agentspace copy make`, and `--disk <name>:from=<id>`. Making one MUST write the system's cache out first, which takes a running host: a snapshot of a stopped host's disk is whole by itself.
- **Measured on 2026-12-31:** a snapshot of a nearly empty 32 GiB disk was complete after 37 seconds, a volume from it was there after 3 and attached after 2. A real project's disk was not measured. AWS went on showing a deleted volume as `deleting` for more than an hour and a half, so "gone" MUST NOT be waited for by its absence.
- **The limits of a project** count its data disks and its copies (`limits.rs` in `-driver-ec2`). A disk put away as a snapshot would count as neither today.
- **A project sees all it has by `agentspace project show`,** and is told what it needs by `agentspace guide`: the contract there changes first (D243 S6), since D217 K4 and K5 end.

## What the design has to settle

1. #0619's five questions, before all else.
2. **Who deletes when the laptop sleeps.** A lease's end can come hours after its host stopped. Today nothing of agentspace's runs without the laptop: v1.26 (#0338) changes that, and Terry's order puts it after this one. If a deletion waits for the laptop, the contract MUST say so.
3. **How a project is warned,** how long before, and by which way. A host that is stopped reads nothing.
4. **A or B or both** for what is kept, by numbers from a throwaway host: the time of a release, the time to a usable volume, the cost of a month stopped.
5. **What a project's copies are to this:** a project that wants its data safe makes one before its last release. The answer of `release` can say which disks have none.
6. **agentspace's own `/data/d`** has a letter and no name (D219 N5, N7). It MUST be renamed at a quiet time and on Terry's word before this release deletes by names, and each release of our own lease MUST mark it from then on (AGENTS.md, "What must outlive a release").

## What v1.24 taught, for this layout

- **Six stories were written in 15 minutes, and merged after 73.** What came between were old tests on Windows that held the former behaviour in their stand-ins, about 90 checks in 21 files, which only Windows runs. **So run the whole Windows list on the first stack that compiles,** and not on finished stories: it names them all in one go.
- **One check of a stack stood for four merges.** `merge-chain.sh` and `merge-stack.sh` in `/data/d/briefs/v1.24/` do it, each merge refused when main is not the tested tree.
- **Real hosts found what no test had:** a flush that had 8 seconds where a connection takes 5.5 to 9, and an answer that its own release cut off. Both were in the architect's design as much as in the code. So a try on a real host belongs into the first half hour of a story that touches one.
- **A check's script fails too.** Of eight red points on real hosts, three were the product's. A script that goes on after a red point tells all in one run, and one that says what it got spares the next.
- **Codex holds its first brief above later messages.** A condition in it that is to be lifted later MUST say when.
- **A lead's Codex on this host needs `node`'s folder on the PATH,** and `codex` for a trial too.

## The scripts and the evidence

`/data/d/briefs/v1.24/` has the briefs (`common.md`, `codex.md`, `pins.md`), the prompts' maker, the mail and its two watches, `review.sh`, `win.sh`, `top-check.sh`, the merges and `final-main.sh`. They name the folder `/data/d/briefs/v0643` and hosts `v0643-`: copy them and change both. The evidence of v1.24 is in `/data/d/briefs/v0643/evidence/`.

## What v1.24 left behind

- **No build before v1.24 MAY be installed** once a record holds a limit, a copy's `from` or a holder's port (D261 G18).
- **A host that has not had a full run since the install has no `agentspace` yet,** and its agent still asks the project's keeper. Each gets it at its next start that sets it up in full.
- **The board connection that agentspace's keeper holds is what carries every request.** While the laptop sleeps nothing answers (exit 69). How often that hurts is the reason for #0338, and nobody counts it yet: `asked.log` has the requests that did arrive.

## What only Terry can say

The word to lay it out, the key, an install, a retire, and what costs money or a license. For this release also: that a project's data may be deleted by agentspace itself, from which day, and that each project's keeper has confirmed it. He wants a few lines at a time, the answer first, and one paste in a block of its own.
