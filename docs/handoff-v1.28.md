# The architect's handoff: v1.28 (#0338), agentspace without the laptop

RFC 2119 keywords; the capitals are load-bearing. Written on 2027-01-01, for an architect who remembers nothing. It stands alone. Times are Eastern.

**Since 2027-01-01 this is v1.28's. Two releases come first, both made by Terry that morning: v1.26, #0754, boot disks on a diet (D267), and v1.27, #0762, consistent and coherent secrets (D270),** whose scope he has yet to say. Of it, a control plane in AWS SHOULD wait for what it says of secrets. Where this page says v1.26, it means #0338. What it says of v1.25, of the turn and of what is left open holds for #0754 too, whose card has its scope.

## Where it stands on the night of 2027-01-01

- **v1.25 (#0614) is merged, shown on real hosts and installed on the laptop since 1:01am Eastern, 2027-01-01.** Its eleven stories and the epic are in Ready For Review, for Terry. Its records are [runs/v1.25-t01.md](runs/v1.25-t01.md), [runs/v1.25-t02.md](runs/v1.25-t02.md) and [runs/v1.25-kept-disks.md](runs/v1.25-kept-disks.md), its rulings U1 to U22 at the end of D266. `milestones.json` holds none, and no dev lead runs.
- **Every host and lease of ours was given up that night, on Terry's word** ("as soon as all cards are RFR, drop all leases and I'll check in tomorrow"). `/data/d` is there as it was: agentspace's own project is on the old terms, so nothing of ours ends with a lease.
- **v1.26 is not laid out, and nothing of it is written.** Once #0614 is in Completed, laying it out is your first work, and needs no further word of Terry's (D241). The key that starts a turn is his.

## What v1.25 left open, in this order

1. **The new terms, project by project (D265 H19).** They are off for every project that was there before. The keeper sends each project's keeper its second line, and turns them on with `agentspace project disks <project> --end-with-lease on --confirm <project>` once that one has answered "confirmed". No word of Terry's is needed for it. A project made since the install has them already.
2. **agentspace's own disk has a letter and no name.** At a quiet time and on Terry's word: `disk -Rename D -Name agentspace-git-repo` (D219 N7). It ends every session on the host, and the checkout is at `/data/agentspace-git-repo` from then on, so Terry opens the architect's session on the new folder. Only after it MAY agentspace's own project get the new terms, and then each release of this host MUST name that disk.
3. **A true hour of silence on a throwaway host** (D266 L7): `idle.log` releases it with `--silent-hour`, its disks stay, and go at the lease's own end. It was not done that night, and nothing waited for it.
4. **A turn on the faster checks is a day old.** A whole run is under 2 minutes on Linux and about 6 on Windows with 12 hosts. What holds Windows up is one case of test-gpu-tailscale.ps1, `viewer-broken`, 316 seconds.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Look at the disk before all else.** v1.25 is the first release that deletes a project's disks. Ask the keeper for the lines `disks` and `stop` in `release.log` and the words `ending` and `disks` in `attention.log` since the install. A disk that went and that its project had a right to is the first thing to tell Terry.
3. **Read all of #0338:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 338`, with what is folded in: #0011, a control plane in AWS; #0010, a released lease's certificate revoked; #0537, the laptop's message queue retired; #0694, stops that can still meet a change.
4. **Read [decisions-index.md](decisions-index.md) whole,** then what it names. For this release: D8, D10, D24, D114, D153, D197, D203, D204, D215, D229, D252, D261 and D265 H14.
5. **Lay it out by D214.** The models are D265, D266, [plans/v1.25.json](plans/v1.25.json) and card #0743; `/data/d/briefs/v1.25/` has `make_cards.py`, `cards.py` and `epic.py`. Then tell Terry in a few lines, with one paste for the key in a block of its own.

## The scope ahead

Terry's sentence on the card: "agentspace works while the laptop is off: leases, their state and what watches over hosts live in AWS, and a lease can be taken back for good." **The card says that it MAY be split, and I would:** it is the largest change since the first release, since the lease file, its lock, the guard and the keeper all stand on one machine today.

| Part | Why it is worth it, from what was seen |
|---|---|
| **#0011, state and the watch in AWS** | In v1.25 an end of a disk takes 30 minutes for 30 GiB, in passes that only the laptop makes: it sleeps, and the project pays for both forms (D265 H14). Every request of a host, every ssh and every test host went through it in that release, at 100% of its processors for an hour |
| **#0537, its message queue on SNS and SQS** | The smallest piece, and v1.14 built the pattern |
| **#0010, a lease taken back for good** | Matters once a lease can be held without Terry's sign-in, so with #0011 and not before |

## How a turn runs now

- **The dev leads are Astra/high in Codex, fast,** by standing order. `/data/d/briefs/v1.25/` has all of it: `common.md`, `codex.md`, `pins.md`, `make_prompts.py`, `run-lead.sh`, the mail and its two watches, `stack.sh`, `win.sh`, `rcheck.sh`, `merge-stack.sh`. They name the folder `/data/d/briefs/v0614` and hosts `v0614-`: copy them and change both.
- **Stack early, and read the whole Windows list on the stack.** In v1.25 the first stack ran within 20 minutes and named one old test. It took 40 minutes in v1.24.
- **One place for the whole `check.py` on your host,** and `check-away.sh` for the second host. Seven leads at once had put 114 PowerShell processes on 64 cores.
- **The laptop is what everything waits for.** Each ssh, each build for a new host and each test host's relay goes through it. Put a host without a list to sleep, and ask for a build of a commit ahead.
- **A live check has faults too.** v1.25's first run on 24 hosts passed 18 of 24 parts, and the 6 red ones were a race of its own. **Plan two runs.** A check that prints the program's own words saves the third.
- **A "no" on a real host gets a control first.** "Mismatch" on Windows stopped the release for a few minutes. The same comparison on a folder that nobody had moved said the same.
- **Say what you have read, and no more.** A message that files were read whole, when part of one had been cut off in the output, was stopped before it went out.

## What was not tested in v1.25

- **A real project's disk.** The largest disk put away and brought back was 30 GiB. A larger one takes longer, by its used blocks.
- **A laptop that sleeps in the middle of an end.** The stand-ins stop an end at every step and go on; no real laptop was put to sleep.
- **A true hour of silence** on a real host.
- **The line about a full boot disk** on a real host: stand-ins alone.
- **The time of a disk made from a snapshot with a size of its own** (the record of kept disks, question 5).
- **A GPU host's new line about its own NVMe.**
- **Two ends of disks on one host right after each other.**
- **Whether each project names what it wants to keep:** nobody can know before its terms change.
