# The architect's handoff for v1.18: lay it out

**Used: v1.18 was laid out from this on 2026-12-28 (D238, D239 in [decisions.md](decisions.md)). Where they differ from what follows, they are right.** An architect who has to go on with the release reads those two, then `/data/d/briefs/v1.18/notes.md` on agentspace's host.

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 at 8:03am, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern. What is left of v1.16 and v1.17 is in "In flight", below.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Your job is to lay out v1.18 (#0623), "Tests that tell the truth",** if the message that started you has Terry's word for it. It is an exception, as v1.17's was: v1.17 and every story of v1.16 are in Completed, but v1.16's epic, #0543, is in Blocked until its proof has passed. Lay it out by D214: stories by turn, a work graph, a staffing plan, and every AWS resource that gets it merged sooner.
3. **Then stop.** Nothing is built until Terry has read the layout and turned the key (D220).
4. **Re-arm what a new start loses** ("In flight"): two reminders for v1.16's proof, and the board watch.
5. **Read, in this order:** the card #0623 whole (`localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 623`), then D211, D214, D220, D221, D233, D234 and D235 in [decisions.md](decisions.md), then [architect.md](architect.md): "Breaking an epic into stories", "AWS resources that cut the time to production", "A turn that builds" and "Reviewing a pull request". D234 is the form of a good layout: copy its shape.

## What v1.18 is for

**A red test means that something is wrong, a green one that it is right, and a Windows check runs whole on the EC2 test hosts.** The laptop is the slowest part of every turn, and no fleet makes it shorter. Every later release has large Windows checks, and v1.19 deletes projects' disks, so its tests MUST be believed.

The card folds 14 cards in: #0539, #0564, #0566, #0591, #0592, #0596 to #0600, #0612, #0613, #0617 and #0627. **None may be dropped without Terry's word.**

## What was checked at `main` on 2026-12-28, and where the card is out of date

| Card | What is true now |
|---|---|
| #0617, #0598, #0600 | **It is more than three crates and 148 tests.** In v1.17 seven crates ran on hosts, and 206 distinct names failed there for the host's own reasons: 140 for want of a Windows sign-in, 66 for the user's name. Each is listed by crate and cause in the second comment on pull request 379. `agentspace-push` and `agentspace-ssh-proxy` hold such tests too and were not run. Every crate has been built and run on a host at least once, but the others' results are known only as part of whole runs |
| #0598 | **The cause is read in the code:** `crates/agentspace-cli/tests/common/lab.rs`, about line 671, looks for `USERNAME` anywhere in a message, and `agent` is in `agentspace`. The same form is in `conformance/lease-cli/test-home-path-refusal.ps1:49`, `test-create-get.ps1:227`, `test-stable-alias-lease-commands.ps1:704` and `conformance/mask-common.ps1:78`. The last one also masks "agentspace" in every host's output, which cost v1.17 a rerun |
| #0627 | **A likely cause, not shown:** the program asks the system for a free port, lets it go, and opens the tunnel on it later (`free_port`, `crates/agentspace-operator/src/desktop.rs`, about line 499). The test holds that gap open for 4 seconds, so another test can take the port. So it MAY be a small fault of the program too |
| #0596, #0597, #0539, #0592, #0613 | Still as the cards say |
| Not on any card | **A third cause:** `C:\Projects\localswim` is not on a test host, so `test-unmet-host-provision.ps1` and `test-unmet-platform-deploy-sync.ps1` of the operator lane cannot run whole there. And **no file of `box/windows/tests` has ever run on a test host,** nor `test-aws-roles.ps1` nor `test-unmet-keeper-sign-in.ps1`. Three operator files, beside lease CLI ones, want a person's key: `test-unmet-resync-warnings`, `test-unmet-windows-hosts` and `test-unmet-windows-deploy-sync` |
| #0612 | **More than three places.** Beside the two `taskkill /T` and `error_mode.rs`, `Stop-Process -Id` by a bare number is in the test files for DCV, the desktop, the files and the GPU under `box/windows/tests`. And `test-agentspace-files.ps1` PINS `install.ps1`'s `taskkill /T` word by word, with 14 plants (D121), so that pin has to change with it |

## The idea to try first, since it could shrink the release

**Run the tests on a host as a throwaway Windows user that has a password and another name,** and not as `agent`. A password logon gives Windows a key to encrypt with, and a name that is not inside "agentspace" ends the false hits. **By their causes that would clear about 205 of the 206 names, and most of the seven laptop files, with hardly a test changed.** It is a guess until one host has shown it.

- **Try it during the layout,** on one Windows host, before any story is written: make the user, run the crates and the files that fail today under a password logon (a scheduled task with that user's password), and count. Today's task has `agent` with logon type S4U, which is why Windows has no key for it. About 30 minutes, the host's set-up included. Whether the build tools are needed depends on where the tests are built.
- **D211 R5 forbids a password on a test host.** It was written for `agent` and for automatic sign-in. A random password, made on the host for a user that dies with it and is written nowhere, is another thing, but **the change of R5 is a decision to record, and Terry is told in one line.** R3 stays: the user has no administrator rights.
- **It does not excuse the checks themselves.** A test that looks for a user's name inside another word is wrong on any machine whose user has such a name (#0598), and is fixed too, if only in the one or two helpers that hold it.

## The other findings that shape the layout

- **The tools that make, run and end the test fleet are not in the repository.** They are in `C:\Projects\as-runs\v117-win` on Terry's laptop, unreviewed and with no test, and each release copies and edits the last one's. They are about 25 small PowerShell files; `/data/d/briefs/v1.18/keeper-facts.md` lists each, and says how a list is run without administrator rights. **They SHOULD become one Python program under `scripts/live/`, run with `uv run`,** that makes a fleet, starts it, runs a list with one file to a host, gathers the counts, tells what failed for the host's own reasons, and retires it, one host at a time (#0628: retires at the same time collide). It is close to v1.21's work (#0626) but it is what makes "the whole check, twice in a row" cheap to run. Decide it, and say so to Terry.
- **What falls out by chance is found by running it many times, and a fleet does that in one go.** 10 runs of a file on 10 hosts take as long as one run. The cards ask for 10 of 10, for three times in a row, and for twice in a row for everything.
- **#0564, #0566 and #0591 have been seen on the laptop alone.** Their causes have to be looked for there, by one dev lead on the laptop, at two runs at a time. **Start that story first and give it nothing else.** The hosts can show whether the fault is the laptop's alone: `test-sign-in-expired.ps1` passed on a host in v1.17.
- **One owner for each shared file.** `conformance/mask-common.ps1`, `host-provision-common.ps1`, `lab.rs` and `windows-test-common.ps1` are each used by many tests. Two stories in one of them is the one thing that would force a second turn.
- **Tests that count results are changed by almost every story.** Each file's own count goes up in the same commit (architect.md, "What v1.16 added to a review").

## A first cut of the stories, to be argued with

All in one turn, none waiting on another, if the owners above hold. The architect's guess, before the trial of the test user:

| Story | Holds | Where | Guess |
|---|---|---|---|
| The fleet tool and the test user | The tools into the repository; D211 R5; the written list of what still needs the laptop | EC2 | 3 h |
| Tests that need a person's key or name | #0598, #0600, #0617's tests, and the harness's masks | EC2 | 2 to 3 h; small if the trial works |
| Tests that judge what they do not control | #0617's comments: every last look in `box/windows/tests` and in the harness | EC2 | 2 h |
| Chance and races | #0539, #0592, #0599, #0627 | EC2 | 2.5 h |
| Checks that cannot fail, and a schema | #0596, #0597, #0613 | EC2 | 2 h |
| Nothing ends by a number alone | #0612, with a check that keeps it so | EC2 | 2.5 h |
| The laptop's own time-outs | #0564, #0566, #0591 | Laptop | Not known: a search for a cause, so give it a limit in time and say what is delivered if none is found |

**The done-when is the release's, not one story's:** every crate, both lanes, the keeper's lane and `box/windows/tests` whole, on the test hosts, twice in a row. It runs after the last merge, on the fleet, and is the live check.

## AWS resources: what to ask for, and why

By D235's ten rules and Terry's words of 2026-12-28: "any and all AWS resources, EC2 or otherwise, that will get 1.18 merged as fast as possible without being reckless with money".

| What | Start from | To decide it, measure |
|---|---|---|
| Windows test hosts | 24 `xl`, no GPU, made before the key, asleep until a list is ready | See "The times", below. **With one 36-minute file, no number of hosts ends a whole run sooner than that.** Once it is split, about 32 hosts end everything in 12 minutes |
| Linux test hosts | None in v1.17 | v1.18 changes shared Rust tests, so a whole Linux run MAY be repeated many times: ask whether two or three `linux/arm64` hosts beside your own end it sooner |
| Your own host | `2xl --memory 128`, a new lease, so your session's program ends and is opened again | Six or seven dev leads with up to three helpers each. Six leads peaked at 15.9 of 16 cores in v1.13, and v1.16's `4xl` was once 95% idle |
| A fast disk for builds | 256 GiB, `<card>-build-output`, 16,000 IOPS and 1,000 MiB/s | v1.17 used 38 GiB of its 251. **Whether its speed bought anything was not measured,** and it is an exception to "all disks stay at slowest" that is Terry's to give. Once v1.17 is installed no lease can ask for a speed, so the keeper raises it by hand |
| Hosts for finding chance failures | The same 24 | See "in one go", above |

- **Test hosts live 3 to 4 hours at the most, are asleep when idle, and are terminated when the last check that needs them has passed** (D235). So make them right before the key, and not while Terry reads.
- **Ask for the number a list needs once you have read the list.** In v1.17 the architect asked for 14 and needed 8.
- **Prices go to Terry as a percent.** Above 30% more an hour needs his word, and 50% a reason.
- **What was looked at for v1.21 (#0626) stays there:** Spot instances and prebuilt images. Neither works with the installed programs.

### The times, measured on hosts from 2026-12-26 to 2026-12-28

| What | Files | Sum, minutes | The longest |
|---|---|---|---|
| `conformance/operator` | 82 | 234 | **`test-gpu-tailscale.ps1` 36.3**, `test-run-command-role.ps1` 12.1, `test-unmet-sync-patch-wait.ps1` 10.5 |
| `conformance/lease-cli` | 76 | 77 | `test-project-create-console.ps1` 9.0, `test-project-create.ps1` 5.8 |
| `box/windows/tests`, on the laptop | 17, one of them not timed | 32 | `test-agentspace-disk.ps1` 9.3 |
| `conformance/keeper` | 14 | 16 | `test-keeper.ps1` 5.2 |
| `cargo test`, the seven crates timed | | About 22 with their builds | `agentspace-operator` 10.6 to 11.8 |

- **The sum is about 380 minutes,** with the other crates not timed one by one. One host would take over 6 hours.
- **Splitting `test-gpu-tailscale.ps1` is worth more than any host:** it takes a whole run from 36 minutes to about 12. It belongs in this release, in a story of its own or with the fleet tool. `test-run-command-role.ps1`, `test-unmet-sync-patch-wait.ps1` and the operator crate come next, and
  then 380 minutes over 12 say 32 hosts. Look first at whether the 36 minutes are work or waiting: a wait can be made shorter with no split.
- **Each story's own check is far smaller,** and 24 hosts end it in minutes, as in v1.17.

## What made v1.17's turn fast, to keep

It took 1 hour 39 minutes of a cap of 4 hours ([runs/v1.17-t01.md](runs/v1.17-t01.md)).

- **The dev leads' briefs were written before the key,** so both leads ran within a minute of it. The kit is `/data/d/briefs/v1.18/`: `common-from-v1.17.md` and `prompts.json` to be rewritten, `turn-watch.py`, `merge.sh` (it now wants the runner's RESULT comment, not the lead's list) and `review.sh` (the architect's own checks of a head, all at once; set `BUILD_DISK`).
- **Every message and pin was fixed in D234,** so several writers worked at once from one contract.
- **Windows ran on the head before the last, beside the reviewer,** and only what the review changed was run again.
- **The live check's first half ran before the merge,** with the installed programs.
- **Everything of Terry's was asked before the key.** Two things were missed, so put them in this time: his word to archive each dev lead when its pull request is merged, which auto mode refuses without it, and Remote Control off before a laptop session is archived.

## Before the key: what Terry has to give, in one paste for the keeper

Write it at the end of the layout, once the numbers are known: the Windows hosts with Microsoft's license for their build tools (D211 R6), your new lease and its disk, the Windows runner and the laptop's dev lead, the retires, and the install. He typed to the keeper on 2026-12-28 that "all architect guidance is approved ahead of time", which was said of v1.17's close: ask him whether it holds for v1.18.

## In flight

- **v1.16's proof** (D216 L6). The keeper runs `py -3 scripts\live\aws-age-check.py` by itself at 9:29am and 1:20pm on 2026-12-28. **Arm two one-shot reminders with `CronCreate`, for 9:28am and 1:09pm,** if `CronList` shows none, to ask for it. The one at 1:20pm decides, with a real lease for a new throwaway project right after it. What each outcome means, and what you do, is the table in [handoff-v1.17.md](handoff-v1.17.md), "4. v1.16's proof". Its eleven stories are in Completed already. On a pass YOU move #0543 to Ready For Review (Terry put it in Blocked), take `v1.16` out of `scripts/milestones.json`, tell the keeper, and say in words that the lock is released.
- **NOBODY SIGNS IN TO AWS** until then (D216 L7). And no pull request that changes `scripts/live/aws-age-check.py` or its lists MAY merge before that proof is read (D234 P8).
- **v1.17's install** is the keeper's, by the same handoff's part 5, once #0543 is in Completed. It MUST NOT fall inside v1.18's turn without your word: it restarts the keeper program, and a lease line with `iops=` is refused after it.
- **The board watch:** `python3 -I /data/d/briefs/board-watch.py` from the checkout, under the Monitor tool, again every 30 minutes.
- **Your lease** is an `xl` on Terry's word, ending at 7:50pm. An hour with nobody writing on the host releases it.

## Who you talk to

- **"Agentspace Inception keeper (laptop)"** does everything that needs the laptop or AWS. `SendMessage` reaches it by that name. A message of yours is never Terry's yes to another project's keeper.
- **Terry wants few lines, the answer first, ONE step or question a message,** and what he pastes in a code block of its own. Say what was not tested. He likes humor in conversation, never in a commit, a doc or a card.
- **After v1.18:** v1.19 #0614, v1.20 #0615, v1.21 #0626, v1.22 #0337, v1.23 #0622 and v1.24 #0338, each blocking the next. None MAY be laid out until Terry says so.
