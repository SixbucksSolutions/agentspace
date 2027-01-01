# The architect's handoff: v1.26 (#0754), boot disks on a diet

RFC 2119 keywords; the capitals are load-bearing. Written on 2027-01-01 to plan v1.26, and brought up to date the same day, once it was laid out, for an architect who remembers nothing. It stands alone. Times are Eastern.

**Done: v1.26 is merged and installed since 2027-01-01. This page is history; read [handoff-v1.27.md](handoff-v1.27.md).**

## Your work: run v1.26, both turns, to the laptop

**Terry turned the key on 2027-01-01, before 9:45am,** in the keeper's session. Its whole text is `/data/d/briefs/v1.26/key.txt`: what he allowed, and what he decided. It starts both turns, and you bring him nothing but a blocker, and the end.

**Where it stands at 9:50am:** nothing is built. This host is the release's `4xl` with its NVMe disk, its lease until 9:44am on 2027-01-02. The fast disk is prepared, and the whole `check.py` passed in the leads' sandbox. `milestones.json` holds none. #0754 is in In Progress, and its seven stories #0755 to #0761 are in Ready For Work.

**Read first:** D268 and D269 whole, [runs/v1.26-boot-away.md](runs/v1.26-boot-away.md), [architect.md](architect.md)'s "Dev leads in Codex", and `/data/d/briefs/v1.26/common.md` and `codex.md`. Then, in this order:

1. **Ask the keeper** how far its part of the key is: the 24 Windows test hosts `0754-win-NN-tests`, the message to the projects' keepers, and the end of the trial's GPU host. Write the hosts that each lead gets to `/data/d/briefs/v0754/hosts.md`.
2. **Start the leads' mail watch under a Monitor first,** `python3 -u /data/d/briefs/v1.26/follow-mail.py`, and try it with a line of your own by `tell.sh`. Beside it `turn-watch.py 1 4`. Re-arm both every 30 minutes, with the board's watcher through the keeper.
3. **Start T01's four leads,** each by `setsid -f bash /data/d/briefs/v1.26/run-lead.sh <n>`. Their prompts are written, by `make_prompts.py`. When each has said that it has started, move the four stories to In Progress, add the milestones `v1.26`, cap 5 hours, and `v1.26-T01`, cap 2.5, push, and tell the keeper.
4. **T01-S01's table of states is the release's first find:** read it against J7 to J10 before you rule on it.
5. **Stack early,** by `stack.sh`, and run the whole Windows list on the stack by `win.sh`, as soon as two heads compile. Merge what is ready in any order, by `merge-stack.sh` or `merge.sh`, each read by you first.
6. **T02 starts by itself** when T01's four are merged: `make_prompts.py T02`, leads 5 to 7, and the same moves for it.
7. **Then D269 L4 to L8:** the live check on the last stack, the install by the keeper once L6 holds, one real host by hand on that day, MDT's, and the host back to an `m`.
8. **The run records** are `docs/runs/v1.26-t01.md` and `-t02.md`. What the release teaches goes into [architect.md](architect.md) and a handoff.

**Of the tools in `/data/d/briefs/v1.26/`:** they were carried over from v1.25 by a text replacement and read for their form, and only `prepare.sh`, `make_prompts.py` and `move-target.sh` have run. `wait-end.sh`, `final-main.sh`, `finish-stack.sh`, `merge-chain.sh` and `chain-check.sh` may hold commits or names of v1.25: read each before its first use. Leads are numbered 1 to 4 in T01 and 5 to 7 in T02.

**Watch the boot disk of this host:** it was at 81% at 9:45am, and the leads' sessions are written there. The keeper MAY grow it by 2 GiB under the standing order.

**Left from the trial:** one cell of its record says "Not read yet", the GPU host's last plain start. The keeper sends it, with the word that the host is retired and cleaned up after.

**"Start here", "What the design has to settle" and "The trial" below are done.** They stay for why it was so.

## What Terry wants

- **"I don't mind projects having a bunch of free space when running. I _really_ don't want to pay for unused space when machines are off"** (2027-01-01; D267 B2). He said it over a screenshot of v1.25's first snapshots, 160 GiB of data disks kept as 26 GiB: "This screenshot basically pays for the 1.25 release in my mind".
- His projects' hosts are off for longer than they run, or much longer. So a stopped host is most of what he pays for.
- **He weighs time above money.** He calls v1.25's return "almost free in terms of time" at 60 seconds for a whole lease. A start that gets minutes slower would spend what the release saves.
- He does not want a project talked into a smaller disk for its free space.

## Where it stands

- **v1.25 is in Completed and installed** since 1:01am, 2027-01-01. `milestones.json` holds none, and no dev lead runs.
- **All eight projects are on v1.25's new disk terms** since that morning, and each has done its first release on them. Their ten data disks become snapshots while the host is off. At 7:51am seven were put away, and OpsFloor's, Xpired's D and ItineraryWatch's were under way. **The keeper sends you a line for each: tell Terry, and tell OpsFloor's and Xpired's keepers that their hosts are theirs again** (Xpired's only once D is done too).
- **The first real disk made the whole round trip:** ItineraryWatch's lease was `ready` in 60 seconds, with its checkout clean, `git fsck` silent and its 939 files there.
- **19 old safety snapshots of 2026-12-27 are deleted,** on Terry's typed word to the keeper.
- **What is still billed whole for a stopped host: its boot disk.** 196 GiB at nine hosts (the keeper, 7:29am): eight Linux hosts at 12 GiB, and Xpired's `gpu-desktop` with a C: of 100 GiB. **Half of it is that one disk.** Windows test hosts have the same C:, and a fleet sleeps between its lists.
- **agentspace's own host** is on the old terms, so its 32 GiB data disk is billed whole until `/data/d` has a name. That ends the architect's session, and needs Terry's word (D265 H20; [handoff-v1.28.md](handoff-v1.28.md), "What v1.25 left open", 2).

## Start here

1. **You are agentspace's architect,** on its own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and is loaded already. The host is an `m` with 16 GiB. That is enough to plan, and not to run the release.
2. **Read #0754 whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 754`. It has the goal, what MUST hold, three candidates and two folded cards, #0752 and #0753.
3. **Read [decisions-index.md](decisions-index.md) whole.** Then, for this release: D46, D132, D206 E1, D209, D224, D230, D245, D249, D252, **D265 and D266 with U1 to U22**, and D267.
4. **Read [runs/v1.25-kept-disks.md](runs/v1.25-kept-disks.md),** the numbers of a disk that is put away and comes back.
5. **Design it, and attack the design with fresh reviewers** before it is laid out. D265 had that, and they found ways to lose a disk.
6. **Lay it out.** The models are D265, D266, [plans/v1.25.json](plans/v1.25.json) and card #0743; `/data/d/briefs/v1.25/` has `make_cards.py`, `cards.py` and `epic.py`. Then tell Terry in a few lines, with one paste for the key in a block of its own.

## What the design has to settle

1. **Which way, by numbers and not by taste.** The three candidates are on the card. They differ most in what CloudFormation makes of it.
2. **What a start costs.** A boot disk fresh from a snapshot is read slowly until AWS has copied it in, and here that is the system itself: sshd, and all of Windows. v1.25 measured data disks alone.
3. **What is on a boot disk that nothing can make again:** Terry's sign-ins by hand, Codex's among them, the home folder, a project's own tools, the host's ssh identity. Losing one is a failure of the release, as a lost data disk was in v1.25.
4. **The stack.** The machine and its boot disk are in the host's own CloudFormation stack, and the data disks are not. What a later update of that stack does to a boot disk changed under it MUST be tried on a real one (D132 P2 says why an update never passes the size).
5. **Which hosts get it, and from when.** A data disk has terms of its own per project, since it can be deleted. Here nothing may be lost, so it may need no consent. Say which, and why.
6. **Short stops.** The full disk is paid until its snapshot is complete. A host that is back within minutes gains nothing, and MUST lose nothing.
7. **Whether Windows alone is the first step.** One C: of 100 GiB is half of what there is, and eight Linux disks of 12 GiB are the other half.
8. **A host that is never taken again** keeps a snapshot for good. Say who sees that, and where.

## The trial, before the code stands on it

**Ask Terry for it as one key of its own, before the layout or as its first step:** throwaway hosts, two Linux and two Windows, for about an hour. It answers 1, 2 and 4. In v1.25 such a trial in the first half hour settled the design (D265 H12). By hand, with AWS's own calls:
- What a used C: really holds, and the size of its snapshot.
- From a stopped host: snapshot, the boot disk off and deleted, a new one from the snapshot, start. Seconds to ssh and to `ready`, with AWS's faster copying and without, against the same host's plain start.
- The files, rights and identities before and after.
- Then an update of that host's stack, a change of its type, and a retire.

## What AWS's pages say (read on 2027-01-01)

- **The boot disk of a stopped machine can be detached:** "If an EBS volume is the root device of an instance, you must stop the instance before you can detach the volume." Whether another is then taken as root, and under which device name, that page does not say. The template names `/dev/sda1`.
- **AWS's own "replace root volume" needs a running machine** ("The instance must be in the `running` state"), and takes only snapshots made directly of that machine's own root volumes. So it does not fit a host that is off.
- **Faster copying-in** is 100 to 300 MiB/s, billed by the snapshot's data at each use. v1.25 asks 300 for each return.
- **CloudFormation:** a change of a `BlockDeviceMappings` entry other than `DeleteOnTermination` replaces the machine. Nothing was found on a boot disk changed outside the stack, nor on the start of a machine that has none.

## What the code says

- **The engine that ends and keeps data disks is `crates/agentspace-sync/src/disks_end.rs` and its folder,** 1,674 lines. `volumes.rs` leaves the boot disk out on purpose, by `machine.rs`'s `root`. It works in passes, each safe to cut: one whole copy exists at every moment, and a doubt leaves everything (D265 H5, H8).
- **A snapshot stands for its volume only when the machine was not started since** (D266 U6). EC2 gives no time for a machine that stopped itself.
- **The stack:** `infra/agentspace.yaml`, resource `Instance`: `/dev/sda1`, gp3, `RootVolumeGiB`, encrypted, `DeleteOnTermination: true`. So whatever deletes the machine deletes its boot disk.
- **Starts are made in more than one place:** by a run, and by an ssh through `agentspace-ssh-proxy`, the quick one. **Each way to start a host MUST know that its boot disk may be away,** or a host will not come up. Find them all first.
- **The times of a start today:** `scripts/live/boot-timing.py` and `scripts/live/new-host-times.py` measure them. `scripts/live/disks-end.py` is the model of a live check.

## What the reading for the design found (the architect, 2027-01-01)

**Read, and not tried. The design waits for the trial's numbers.**
- **Candidate 1 is the one to try.** Candidate 2 makes a new machine, and a new machine has a new ID: the first boot runs again, and the host's record, its alarm and its ssh identity hang on the old one. Candidate 3 alone still bills unused space.
- **AWS's pages do not say how a volume becomes the boot disk of a stopped machine,** nor what the start of a machine without one answers. Its attach page names only the usual device, `/dev/sda1` or `/dev/xvda` on Linux and `/dev/sda1` on Windows. So this MUST be tried.
- **The faster copying-in is billed at each return,** by the whole snapshot's size. A summary of AWS's price page gave $0.0036 a GB, against $0.08 a GB and month for a disk and $0.05 for a snapshot. **None of the three was checked for us-east-2.** If they hold, a return costs about what a boot disk saves in one day off, whatever its size. So the candidate rule is: a boot disk is put away only once its host has been off for about a day, and a start before that is as fast as today.
- **Two places in the product start a machine:** `start_instance` in `crates/agentspace-box/src/wait.rs`, which runs, `up` and the ProxyCommand share, and the second try in `crates/agentspace-sync/src/machine_look.rs`.
- **These readers fail or hold on a stopped machine with no boot disk:** `Described::of` in `crates/agentspace-operator/src/commands.rs` (`status` and `grow`), and `read_machine` in `crates/agentspace-sync/src/disks_end/machine.rs`, without which the host's data disks are not ended or kept either.
- **A boot disk that is attached later may not go with its machine.** The template's `DeleteOnTermination` is for the disk it made. AWS's pages did not give the default for another, so a retire could leave one behind.
- **agentspace's own boot disk was at 82% at 8:00am that day,** 8.5 of 11 GB, 4.0 of it the home folder and 2.1 the swap file.

## What this morning taught

- **Snapshots of real disks went faster than the trial's:** 4 and 5 minutes for 64 GiB disks with 6 to 8 GiB in them, and 12 for 12 GiB. Two took more than 20. AWS gives no promise.
- **A Windows GPU host took 7 minutes to read `stopped`** (7:18am to 7:25am). Nothing can be put away before that.
- **The dry run prints nothing of a host that is still stopping** (#0752). It cost a round of worry.
- **A keeper that gets an order with no undo from another session asks Terry itself.** So give him one paste for the session that does it, and do not ask him the same thing in two places.
- **Terry's words on length:** "that was a fuxcking wall of text". One to three points.

## For the run, once it has its key

AGENTS.md's rules for staffing and for AWS hold: dev leads on Astra/high in Codex, fast, a host one size above its plan, and a fleet made ahead. [handoff-v1.28.md](handoff-v1.28.md), "How a turn runs now", has what v1.25 taught, and `/data/d/briefs/v1.25/` its tools. The laptop is what everything waits for.

## What only Terry can say

The key, the trial's hosts, an install and a retire. For this release also: how much slower a start may get, when the trial shows that it does.
