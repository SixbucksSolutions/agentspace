# The architect's handoff: after v1.26, before v1.27 (#0762)

RFC 2119 keywords; the capitals are load-bearing. Written on 2027-01-01, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands

- **v1.26 (#0754), boot disks on a diet, is merged, shown on 16 real hosts and installed on the laptop since 11:58am, 2027-01-01.** Its seven stories and the epic are in Ready For Review, for Terry. Its records are [runs/v1.26-t01.md](runs/v1.26-t01.md) and [runs/v1.26-t02.md](runs/v1.26-t02.md), its design D268, its rulings V1 to V15 at the end of D269. `milestones.json` holds none, and no dev lead runs.
- **Nothing after it MAY be laid out until Terry says so.** v1.27 (#0762), Consistent & Coherent Secrets, is a name alone: its scope is his to say, and you MUST NOT guess at it (D270). What comes after it is v1.28 (#0338), with [handoff-v1.28.md](handoff-v1.28.md).

## The day after, which is yours (D269 L8)

**The guard puts the first boot disks away from 11:58am on 2027-01-02,** one step a host and pass, every 5 minutes, for each host that was off since the install.

1. **Ask the keeper, in the early afternoon of 2027-01-02:** the `boot-disk` lines of `release.log`, any `boot-disk` in `attention.log`, and `status -All`. Nine real hosts were off at the install: eight of Linux at 12 GiB and Xpired's Windows one at 100.
2. **Read AWS once through the keeper:** each disk that is away has exactly one snapshot, completed, and no volume is left.
3. **Tell Terry in one to three points** what the nine boot disks cost then, in percent of before. MDT's came to 11.0 of 12 GiB, 43% less; a fresh one to 8.5 to 9.2, and a Windows C: of 100 GiB to about 30, 81% less.
4. **The first real return after that is worth a look:** its seconds to `ready`, and one line from its project's keeper that its files and sign-ins are there. **A host that does not come back is the first thing to work on,** before all else, and Terry is told at once. [operator.md, "A boot disk that is away"](operator.md#a-boot-disk-that-is-away) has the steps.

## What was not tested

- **The guard by itself on real hosts.** The day's wait was shown in made-up time. On real hosts every put-away was by the command, which takes the same steps.
- **A Windows C: with a project's work on it,** such as Xpired's with Unreal. Its first snapshot can take half an hour or more, and the keeper sees it in `release.log`.
- **Several hosts that come back at the same moment,** and a return while AWS's 5,000 MiB/s for a region are in use. AWS's words for that refusal were never seen. The engine falls back to the slow rate on any definite refusal (V5), and then a Windows start takes about five minutes.
- **A laptop that sleeps in the middle of a step,** a zone with no room for a volume, and a disk that was away for weeks.
- **The live check compared a chosen set of files.** The trial of that morning had compared every one.

## What it teaches

- **The first real host refused every return, after every test had passed** ([architect.md, "What v1.26 added to a review"](architect.md#what-v126-added-to-a-review-2027-01-01)). The two rehearsals inside the turns cost nothing, since the leads wrote on meanwhile.
- **T01 took 30 minutes and T02's code 35.** Real hosts took the hour after that, and half of it was the first snapshot of a Windows disk. Ask for that snapshot in the minute in which the host is made.
- **A return could be 9 seconds shorter on Linux.** Each call of the laptop's AWS CLI takes 1.3 to 1.5 seconds, and a return makes some 15 of them. It is written down in #0338, which moves that work off the laptop.
- **The tools of this release are in `/data/d/briefs/v1.26/`:** `merge-tested.sh` is new and replaces `merge-stack.sh` where one whole check stands for several merges; `rcheck.sh <commit> all` is every Linux check in 70 seconds. They name the folder `/data/d/briefs/v0754` and hosts `0754-`: copy them and change both.
