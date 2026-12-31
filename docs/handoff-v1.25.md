# The architect's handoff: v1.25 (#0614), storage a project pays for is storage it asks for

RFC 2119 keywords; the capitals are load-bearing. Written anew on 2026-12-31, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands

- **v1.24 (#0643), a project helps itself, is built, merged and installed since 5:34am on 2026-12-31,** all ten of its stories, and #0643 is in Completed since 10:06am that day. Its records are [runs/v1.24-t01.md](runs/v1.24-t01.md) and [runs/v1.24-t02.md](runs/v1.24-t02.md), and its rulings S1 to S19 are at the end of D262. **#0614 MUST NOT be laid out before Terry has said the word.**
- **agentspace's own host has no fast scratch disk between releases.** At 10:40am on 2026-12-31 it was an `xl` with 32 GiB. A turn's lease MUST be asked anew, by its plan (D221), and with `--fast-scratch`.
- **v1.25 is not laid out, and nothing of it is written or built.** What is in it and its order are yours (D241). **Terry said on 2026-12-31 "Do not lay out v1.25 yet"**, so ask for his word first.
- **Dev leads, writers and reviewers run on Astra/high in Codex, fast,** by his standing order of 2026-12-31 (AGENTS.md, "Models by role"). Do not ask for it again.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Read all of #0614 first:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 614`, with what is folded in, #0619, #0689 and #0739, its comments (`localswim comment list`) and its one attachment, Terry's own notes.
3. **Read [decisions-index.md](decisions-index.md) whole,** then the decisions that it names. For this release: D217 K2 to K5, D219, D223, D224, D226, D227, D228, D243, D252, D259 H9, D261 G9, D262 with its rulings, and D263.
4. **Lay it out by D214** once he has said so. The models are D261, D262, [plans/v1.24.json](plans/v1.24.json) and card #0731.
5. **Then tell him in a few lines,** with one paste for the key in a block of its own (D220). Start nothing that builds, and no machine, before he has sent it.

## The scope ahead

**This is the first release that deletes a project's data by itself.** Everything else in it is small beside that. Terry's own words on the card are strict on both sides: a data volume that nobody marked to survive MUST go at the last lease's end, and nothing MAY go unless agentspace is certain that the end has come.

| Part | In short | What it stands on |
|---|---|---|
| **First, checks that end sooner** (D263, Terry's word of 2026-12-31) | One test that waits a real 5 minutes holds up both whole runs. That one first, then runs side by side, finer pieces, NVMe tried on two Windows hosts, and a second host for checks | `crates/agentspace-operator/tests/disk.rs` and `desktop.rs`, `scripts/live/windows-fleet-host.py` and `-parts.json`, `check.py` |
| **A, what ends a lease** | #0619, to be settled on paper first: an hour of silence, an expiry and a release are three things, and only two of them delete | `crates/agentspace-state/src/live.rs`, the keeper's idle backstop, the guard |
| **B, the mark and the deletion** | `lease release --retain-data-dir <name>`, in Terry's sketch. What is not marked is deleted, and at an expiry all of it | A disk's tags are the one record of it (D259 H9) |
| **C, what is kept is cut to size** | A smaller volume, or a copy and no volume, measured before one is chosen | `agentspace-copies` makes copies and disks from them since v1.24 |
| **D, a host boots whatever became of its disks** | To be shown on a real host of each system before anything deletes by itself | `agentspace-disks.service`, `agentspace-boot.ps1` |
| **F, `lease list` shows what is live** (#0739) | Found by the first real agents: 34 KB of old leases for one question | `lease list`, the guide, what reads the list today |
| **E, a full boot disk** (#0689) | A set-up goes through, or the lease's line names the disk | `SETUP_RUN` in agentspace-platforms |

## What the code says (read on 2026-12-31 at the end of v1.24)

- **A silent hour ends a lease in the same state as a release:** the keeper's idle backstop writes `released`. So a record cannot tell a project's own release from agentspace's. That has to change before anything deletes (#0619, question 1).
- **The one place that every release goes through** is `release_id` in `crates/agentspace-cli/src/commands/release.rs`. The host's stop is asked by `ask_after_release` (`crates/agentspace-driver-ec2/src/stop.rs`), started detached, and a deletion belongs behind that stop and not before it.
- **A release on a host by its own agent answers first and stops after** (#0738). An agent that gives its own host back reads the answer, so what will be deleted MUST be in it.
- **A disk's life is in `crates/agentspace-sync/src/disks.rs`:** made, grown, attached, removed, each by the volume's own tags. `may_change_disks` (`disk_gate.rs`) is the gate that says no while a stack changes. `disk -Remove` looks for work that is not pushed; the card says that this release's deletion MUST NOT.
- **A copy is an EBS snapshot that a project asks for** (D261 G9): `agentspace copy make`, and `--disk <name>:from=<id>`. Making one MUST write the system's cache out first, which takes a running host: a snapshot of a stopped host's disk is whole by itself.
- **Measured on 2026-12-31:** a snapshot of a nearly empty 32 GiB disk was complete after 37 seconds, a volume from it was there after 3 and attached after 2. A real project's disk was not measured. AWS went on showing a deleted volume as `deleting` for more than ten minutes, so "gone" MUST NOT be waited for by its absence.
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
