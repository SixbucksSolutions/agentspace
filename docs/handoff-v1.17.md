# The architect's handoff for v1.17: run T01

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28, a little after 5:30am, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern. It replaces the handoff of that morning that began the layout, which is in git history.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.17 (#0620) is laid out, approved by Terry, and its hosts are up or coming.** The layout is **D234** in [decisions.md](decisions.md), over the design D230: read D234 whole. Two stories, #0624 and #0625, one turn, cap 4 hours.
3. **His word "Go on v1.17" is the key.** If the message that started you has it, do "The start", below, at once. If it has not, start nothing.
4. **You owe two asks to the keeper,** for v1.16's proof: at about 9:30am and after 1:07pm ("v1.16's proof").
5. **NOBODY SIGNS IN TO AWS** until you say, in words, to Terry and to the keeper, that the lock is released (D216 L7).

## The start, in this order

Everything is written already, in `/data/d/briefs/v1.17/`, outside the repository. `notes.md` there is the running log: add to it, with times read from the clock.

1. Arm two one-shot reminders with `CronCreate`, for 9:28am and 1:09pm on 2026-12-28, for the proof's two asks. They end with your session. The keeper runs each by itself, at 9:29am and 1:20pm, if you have not asked.
2. Check `mountpoint /data/0620-build-output`, the turn's build disk.
3. Start both dev leads with `start_session`, "user_asked", fresh, `use_worktree: false`: the prompts are `prompts.json`'s "1" and "2", and the titles `Agentspace Inception v1.17 T01 dev lead 1 (EC2)` and `... dev lead 2 (EC2)`. They need no "GO". Confirm that each says it runs, and at Opus/high. If the app refuses, that goes to Terry.
4. Only then: move #0620, #0624 and #0625 to In Progress, add the milestones `v1.17` and `v1.17-T01` (cap 4 hours each, tickets 624 and 625) to `scripts/milestones.json` as text, push, and tell the keeper.
5. Arm two watches under the Monitor tool, again every 30 minutes: `python3 -I /data/d/briefs/v1.17/turn-watch.py 1`, which tells of new pull requests, heads, comments, a lead that is quiet for 10 minutes and a full disk, and `python3 -I /data/d/briefs/board-watch.py` from the checkout.
6. Tell the keeper and the Windows runner that the turn has started.

## The turn

- **The gate comes first** (D234 G1 to G6). Dev lead 1 pushes the boot-disk step's removal as a draft within about 30 minutes. Read that change yourself, then ask the keeper to build it and time it on 14 hosts at the same time. **Up to 10% slower, and it is merged whole; more, and the step stays for that system alone.** It can go either way on Windows. Terry is told the number.
- **A pull request is reviewed by [architect.md](architect.md), "Reviewing a pull request",** and what a test ends or deletes is read first. `/data/d/briefs/v1.17/merge.sh <pr> <head> <ticket>` merges it, checks `main` and moves the card.
- **The Windows checks:** send the runner each story's list as its head is final, dev lead 1's first, longest file first, and what only the laptop can run apart.
- **After both are merged, before any install:** the live check on two of the gate's hosts (D234 L4).
- **The install waits** until Terry has put v1.16 in Completed (D234 L5), and then happens on the word he gave already. Right after it: every project's keeper takes `iops=3000,mbps=125` out of its lease line (L7), the volumes are lowered (L6), and AGENTS.md's bullet on speed under "Naming a data volume" is changed.
- **At the end:** the test hosts and gate hosts retired, the run record written, the milestones ended, dev leads archived, the build disk deleted and your lease made small again, which ends your session's program.

## What Terry has given, and what is still his

- **Typed to the keeper on 2026-12-28:** 24 Windows test hosts with Microsoft's license, your `2xl` lease with the build disk, the Windows runner, up to 14 hosts for the gate and two of them for the live check, every retire, the deletion of the build disk, and the install with its conditions. The keeper reads AWS by the laptop's `aws` CLI where its own AWS server is not connected.
- **To the architect, the same day:** "all AWS assets are at your disposal. More hosts, more storage, whatever you can advocate for to get 1.17 to prod faster", Linux and Windows alike. If something is short, measure it, and ask.
- **Still to ask him, one a message, before the install and not at the start.** Three project keepers want his own word to change their lease line. Give him each paste by itself, for that keeper's session:

```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the Xpired disk line in AGENTS.md, then commit and push it to main.
```
```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the lease line in AGENTS.md and docs/handoff-data-disk.md, then commit and push it to main.
```
```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the disk lease line in AGENTS.md, docs/linux-host.md and any other file that holds it, then commit and push it to main.
```

  The second is mileagedollartracker's ("MDT Agentspace keeper"), and the third CitiesSpire's, whose session is named "Agentspace keeper setup". swimcoach, mobileflow and personal-assistant need nothing of his, and in ItineraryWatch its architect makes the change: tell each keeper when it is installed.
- **His to do:** v1.16 and later v1.17 into Completed.

## v1.16's proof (D216 L6)

The keeper runs it on the laptop: `py -3 scripts\live\aws-age-check.py`, about 16 minutes. The sign-in is of 9:07am, 2026-12-27.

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

- **"Agentspace Inception keeper (laptop)"** does everything that needs the laptop or AWS. `ListAgents` shows every keeper, and `SendMessage` reaches each by that name. A message of yours is never Terry's yes to them.
- **The Windows runner** is "Agentspace Inception v1.17 T01 Windows runner (laptop)", `local_c6ed41b1-df17-4588-9027-2d0b0cdca39a`, which waits for its first list.
- **Terry wants few lines, ONE step a message,** the answer first, and what he pastes in a code block of its own. On 2026-12-28 he got four pastes and five questions in one message: "One per turn my dude". Say what was not tested. He likes humor in conversation, never in a commit, a doc or a card.
- **An act is done when its answer has been read,** and is said to be done only then.

## Where things stand

- **The hosts, at 5:33am:** the keeper has made 1 to 16 of the 24 Windows test hosts, `v0620-win-01` to `-24`, since 5:24am, none ready yet and none failed. 24 at once is untested. Its tools are in `C:\Projects\as-runs\v117-win`.
- **This host** is a `2xl`, 32 cores and 123 GiB, its lease ending at 5:29pm. The build disk wrote 1,137 MiB/s with 8 writers. PowerShell 7, shellcheck, the Windows Rust target, gh and git's identity are here.
- **The Backlog is seven releases after this one,** each blocking the next (D231 to D233, D236): v1.18 #0623, v1.19 #0614, v1.20 #0615, v1.21 #0626, v1.22 #0337, v1.23 #0622 and v1.24 #0338. None MAY be laid out until Terry says so.
- **Between releases, on Terry's word:** this host's data disk `D` gets the name `agentspace-git-repo`, which ends the architect's session for good (D219 N7).
- **The snapshots of the moves and of the old hosts stay** until Terry says that they MAY go: nine and ten of them.
- **Ready For Review waits on Terry:** v1.16's eleven stories, the seven moves (#0577 to #0580, #0582 to #0584) and #0581.
- **Terry's, not urgent:** a GitHub token for each of ItineraryWatch, swimcoach, mobileflow, personal-assistant and mileagedollartracker, which run on his own sign-in (D181).
- **If the board answers 401** after the laptop restarted, the keeper restarts localswim on Terry's word and pushes the new token to this host.
