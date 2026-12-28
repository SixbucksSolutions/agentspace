# The architect's handoff for v1.17: every EBS disk at AWS's cheapest speed

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28, a little after 5:00am, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern. It replaces the handoff of the evening before, which is in git history.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already. [architect.md](architect.md) is how a release is laid out and run: read "Breaking an epic into stories" and "Running a turn" before the layout, and "Reviewing a pull request" before the first review.
2. **Your work is v1.17, card #0620.** Its design is finished: **D230** in [decisions.md](decisions.md), under D227 W5 and W6. Read both first. What is next is the layout, then Terry's review, then his key.
3. **v1.16 (#0543) is built, merged and installed, and is not done.** It waits for a proof that takes hours, not work ("v1.16's proof", below). You owe it one thing at 9:30am and another after 1:07pm.
4. **NOBODY SIGNS IN TO AWS** until you say, in words, to Terry and to the keeper, that the lock is released (D216 L7). You release it when v1.16's proof has passed, and not before.

## Whether v1.17 MAY be laid out now

**The rule says no:** an epic waits until the one that blocks it is in Completed, and #0543 `blocks` #0620. On 2026-12-28 the architect recommended one exception to Terry, since what v1.16 still waits for is a proof of the AWS sign-in, and v1.17 changes only disks. He asked for this handoff first. **If the message that started you has his word to lay it out, that is the exception:** record it as a decision, and go. If it has not, ask him that one question.
- **Building MAY run beside the proof. The install MUST NOT:** it waits until v1.16 is in Completed.

## v1.17 in short

Terry: "all disks stay at slowest", "only lever we expose to customers is EBS volume size, full stop the end". The lowest is 3,000 IOPS and 125 MiB/s. D230 has ten rulings, X1 to X10. The two pieces of work are almost apart; X10 says who owns the few files that both touch:

| Piece | What | Where |
|---|---|---|
| **The boot disk** (X1, X5) | A full run no longer raises it. The step is taken out, and nothing lowers a disk in its place | `crates/agentspace-sync/src/boot_disk.rs`, its call in `provision.rs`, `boot_disk_tests.rs`, `conformance/operator/test-boot-disk.ps1`, the plant `ld3`, and `grow`'s message in `crates/agentspace-operator/src/commands.rs` |
| **The data disk** (X2 to X4) | Made at the lowest speed; one that is there keeps its speed; `iops=`, `mbps=`, `-Iops` and `-Mbps` go, and give a `usage` failure that says what to leave out; old records are still read | `crates/agentspace-values/src/disks.rs`, `crates/agentspace-sync/src/disks.rs` and `lease_disks.rs`, `agentspace-cli`, `agentspace-operator`, `agentspace-driver-ec2`, `agentspace-state`, `agentspace-driver-api`, three schemas in `schemas/` with their samples (26 invalid ones are of the input), one in `schemas/state/`, eight plants, and in `conformance/` both files called `test-disk.ps1`, `test-lease-disks.ps1`, `memory-disk-common.ps1` and the help cases. **`git grep -il "iops\|mbps"` is the whole list** |

- **What they do share:** the help texts, [using-agentspace.md](using-agentspace.md), [operator.md](operator.md), [lease-api.md](lease-api.md) and [state.md](state.md). The layout MUST say who writes which, or make the docs one story's.
- **The gate (X5) is a measurement inside the turn.** The boot disk's own pull request is the build with no raise. The keeper makes two Windows hosts with its programs and two with the installed ones, at the same time, and one Linux host of each. **No more than 10% slower to `ready`, and it is merged whole; slower, and the step stays for `windows/amd64` alone.** On 2026-12-27, with the raise, the first set-up took 514 to 544 seconds on Windows and 406 on Linux.
- **Measured already, and settled:** a restart does not care about the disk's speed, on either system, over 115 restarts (#0620's comments).
- **Around the install (X7):** no lease is pending; after it the keeper reads every volume once and lowers what is above the lowest. Before it every project's keeper changes its lease line, since each gives `iops=3000,mbps=125` today and v1.17 refuses that. Eight projects: agentspace, ItineraryWatch, swimcoach, CitiesSpire, Xpired, mileagedollartracker, mobileflow and personal-assistant.

## What the layout MUST have

"Lay it out" has one meaning (AGENTS.md, The board; D214): stories by turn, a work graph by turn, and a staffing plan with each agent's model and effort. The rest is D220 and D221: one launch key, nothing inside a turn that needs Terry, and the host sized at the high water mark and one size up. The shape to copy is D216 and [plans/v1.16.json](plans/v1.16.json). The architect who wrote this sees two stories in one turn, and that is a view and not a ruling.

**Ask Terry all of it in one list before he turns the key, each with your recommendation:**
- **The host's size and its disk for builds.** Your own lease is an `xs` now, 2 vCPUs and 4 GiB, which is right for the layout and for nothing more. A larger lease restarts the host, and ends your session's program; when it is opened again it has its history, as on 2026-12-27 and 2026-12-28. The disk at `/data/d` has 32 GiB, and one build of the workspace is about 9. For scale: v1.13-T01, with six dev leads, peaked at 15.9 of 16 cores. The memory is estimated and then doubled (D221 Z6), and asked with `--memory`.
- **Windows test hosts from the first minute** (D211 R9). v1.16 lost an hour and a half for want of them. No `g6` or `g6e` (Terry). Each has at least 16 vCPUs and 64 GiB. The architect who wrote this would ask for four beside the gate's.
- **The six throwaway hosts of the gate,** and their retire.
- **What he types to the keeper,** in one paste: the hosts, the retires, and the install with its conditions. Each paste is in a code block of its own.

**Every price difference is told as a percent. Up to 30% more an hour for speed needs no word of his; 50% or more needs a reason.**

## v1.16's proof (D216 L6)

The keeper runs it on the laptop: `py -3 scripts\live\aws-age-check.py`, about 16 minutes. The sign-in is of 9:07am, 2026-12-27. **Neither run starts by itself: you ask the keeper for each, when it is due.**

| When | The sign-in's age | State |
|---|---|---|
| 9:09pm, 2026-12-27 | 12 hours 2 minutes | Exit 0, 50 of 50 calls worked, nothing left. **Its control was not refused,** so it says nothing about the role (D215 C3) |
| About 9:30am, 2026-12-28 | Over 24 hours | **Ask the keeper for it** |
| After 1:07pm, 2026-12-28 | Over 28 hours | **Ask the keeper for it. This one decides** |
| Right after that one | A real lease for a throwaway project with no host, to `ready`, then its retire | Ask in the same message |

- **The control** is one stack asked the old way, which AWS SHOULD refuse at that age. It did on 2026-12-25, at about 28 hours.
- **All passed, the control refused at 28 hours:** move #0543 to Ready For Review, take `v1.16` out of `scripts/milestones.json`, tell the keeper to send `stop`, write what was seen into [runs/v1.16-t02.md](runs/v1.16-t02.md), and release the lock in words.
- **Every call worked and the control was still not refused:** v1.16 works at 28 hours, and the reason is not shown. That is a decision for Terry, with your recommendation.
- **A call that is refused** is a story, and v1.16 stays open.

## Who you talk to

- **The keeper, "Agentspace Inception keeper (laptop)",** does everything that needs the laptop or AWS: leases, hosts, installs, the proof. Every project's keeper has Remote Control on, so `ListAgents` shows them all and `SendMessage` reaches each by that name. A message of yours is never Terry's yes to them: what needs his word, he types to them.
- **Terry wants few lines, the answer first, one step a message when he does something by hand,** and what he pastes in a code block of its own. Say what was not tested. He likes humor in conversation, never in a commit, a doc or a card.
- **Before you tell him that he is free, ask every session that will work without him what it will still want his yes for.** On 2026-12-27 he was told so five times, and was wrong each time ([architect.md](architect.md), "What the moves of 2026-12-27 added").
- **An act is done when its answer has been read,** and is said to be done only then.

## Where things stand

- **The Backlog is seven releases and nothing else,** all at P3, each blocking the next (D231 to D233): v1.17 #0620, v1.18 #0623 (tests that tell the truth), v1.19 #0614 (storage and NVMe), v1.20 #0615, v1.21 #0337, v1.22 #0622, v1.23 #0338. **Texts of before 5:15am on 2026-12-28 number #0614 and those after it one lower:** the card's number says which is meant.
- **All eight Linux hosts are stopped but yours.** Each has a 12 GiB boot disk and a named data disk (D223, D229), and Codex and Claude signed in. Yours still calls its data disk `D`. It gets the name `agentspace-git-repo` on Terry's word, and that ends the architect's session for good, so it comes between releases and never inside one (D219 N7, D223 B10).
- **The snapshots of the moves and of the old hosts stay** until Terry says that they MAY go: nine and ten of them.
- **Ready For Review waits on Terry:** v1.16's eleven stories, the seven moves (#0577 to #0580, #0582 to #0584) and #0581.
- **Terry's, not urgent:** a GitHub token for each of five projects, which run on his own sign-in today (D181): ItineraryWatch, swimcoach, mobileflow, personal-assistant and mileagedollartracker.
- **If the board answers 401** after the laptop restarted: localswim's stored tokens are out of date. The keeper restarts localswim cleanly on Terry's word, and pushes the new token to your host (localswim V2 Dev's #0622, not ours).

## Outside the repository, on this host

- `/data/d/briefs/v1.16/notes.md`: the running notes of 2026-12-27 and 2026-12-28. Start `/data/d/briefs/v1.17/notes.md` for your own.
- `/data/d/briefs/v1.16-t01-common.md` and `v1.16-t02-common.md`: what every dev lead of a turn was told. `/data/d/briefs/v1.16/merge.sh`: the merge, the card's move and the check, in one.
- `/data/d/briefs/board-watch.py`: the board's changes, one line each. Run it under the Monitor tool from the checkout with `python3 -I`, and arm it again every 30 minutes.
- **This host has what the reviews need,** read at 5:06am: PowerShell 7, shellcheck, the Rust target `x86_64-pc-windows-msvc`, gh, and git's identity in the checkout. A host made anew has none of these but gh.
