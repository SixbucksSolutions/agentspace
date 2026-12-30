# The architect's handoff: v1.21 (#0658), nothing of ours needs the old Windows PowerShell

RFC 2119 keywords; the capitals are load-bearing. Written on the morning of 2026-12-30, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.20 (#0641) ran on 2026-12-30** and all eleven of its stories are merged. It was installed at 8:08am that day and is in Completed. Its run record is [runs/v1.20-t01.md](runs/v1.20-t01.md), its rulings are at the end of D253.
3. **Your job is v1.21, #0658** (D241): lay it out by yourself, without asking whether to, and start nothing that builds before Terry turns the key (D220). Read all of the card first. **Your host has 2 CPUs and 8 GiB for it, on his word** (2026-12-30), so build nothing there but what `uv run check.py` does, and ask for the turn's own size in the key.
4. **Read [decisions-index.md](decisions-index.md) whole** before you change something, then the decisions that it names.

## The scope ahead: v1.21

The card has it. What has changed since it was written:

- **The new PowerShell is in:** the laptop and every Windows host made since 2026-12-29 run 7.7.1 (#0660).
- **From 7.8 on only the latest stable LTS version is taken** (Terry, 2026-12-30; D254, #0692). So "who sees a new release" has to know which versions are LTS from then on, and until then the latest stable one counts. #0692 itself is P5, waits in Backlog for late 2027, and is in no release.
- **`uv run scripts/versions.py` says already when our pin is behind.** What is open is how a new version is proven before the pin moves, and who does it.
- **5.1 is still the first shell of every new Windows host,** and of every remote command that the laptop sends in the encoded form. That is the larger half.
- **A Windows host is measured in seconds now:** about 180 to 250 from nothing to `ready`, and 58 to 67 for a change of its size. A change that costs more than a few of them MUST say so.

## What v1.20 taught, for the next layout

- **Ten dev leads at once went well.** The turn took 3 hours 51 minutes from GO to the last merge, with one story more than was laid out. The `4xl` was at 78 for 64 cores at its worst, and used 22 of its 247 GiB.
- **What cost time was the laptop:** it builds one commit at a time for new hosts, about 5 minutes each. Ask a build ahead (`new-host-times.py build --commit <sha>`).
- **Message a dev lead at work by its name,** never by its session's ID, which waits until its turn ends ([architect.md](architect.md#starting-many-dev-leads-with-no-click)).
- **Have each story read twice.** The architect called S01's program sound, and its reviewer then found five faults. A test that fails once in 23,773 results was the best find of the night (#0691): never run it again and go on.
- **Many stories add to one place of the same docs,** `conformance.md` and the plants' READMEs above all. Merge the ready ones fast, and rebase the next onto the trial of the one before (`git merge-tree` and `git commit-tree`), so that its last run goes on meanwhile.
- **A live check that waits for an hour MUST survive a minute with no network.** Four of them were lost to one.
- **The dev leads' brief, the merge script and the Windows runner's use** are in `/data/d/briefs/v1.20/` and `/data/d/briefs/v0641/` on agentspace's host, outside the repository. `common.md`, `merge.sh`, `review.sh`, `wait-win.sh` and `turn-watch.py` are worth keeping.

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

The key that starts the turn, an install, a retire, and what costs money or a license. Everything else is yours (D213, D240, D241). He wants a few lines at a time, the answer first, and one paste in a block of its own.
