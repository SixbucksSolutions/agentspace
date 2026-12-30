# The architect's handoff: v1.20 (#0641), laid out, and how to run it

RFC 2119 keywords; the capitals are load-bearing. Written on the evening of 2026-12-29, for an architect who remembers nothing. It stands alone. Times are Eastern.

## Where it stands since the evening of 2026-12-29

**v1.20 is laid out:** D252 is the design, D253 the layout, [plans/v1.20.json](plans/v1.20.json) the plan, and #0678 to #0687 the ten stories, all in one turn. **It waits on Terry's key, and nothing of it is built or tried.** When he has turned it:

1. **Terry's paste to the keeper comes first,** the one below. The keeper makes agentspace's lease anew at the turn's size, and the Windows hosts meanwhile.
2. **When he opens your session again and says to start:** `uv run scripts/versions.py`, and the paths of `/data/d/briefs/v1.20/` changed from v0660 to the new build disk. Put #0641 and its ten stories into In Progress once the dev leads are confirmed running, and then the milestones `v1.20` and `v1.20-T01`.
3. **Start five dev leads that say "ready" and end their turn, then the other five, then send all ten their "GO"** (D253 L2). It worked on 2026-12-30 with no click ([architect.md](architect.md#starting-many-dev-leads-with-no-click)).
4. **Answer first what each story asks FIRST:** its card says so. S01's, S04's and S06's first step can end a part of the story.
5. **The brief of every dev lead MUST have** D252, D253's pins, names that start with `v0641-` as the only names of hosts, never a story's own number (D245 R15), and D250's rules for a linter's exemption.

**Work stopped for the night at Terry's word on 2026-12-29** ("Drop your lease for the night, we will pick this up tomorrow over coffee"), and agentspace's lease was asked to be released. **He has not turned the key.** This is the paste he was given for it, with 40 Windows test hosts since 2026-12-30 (D253), and it approves nothing until he himself has sent it to the keeper:

```text
This is my key for v1.20 (#0641), as laid out in D253. It holds for 12 hours from this message. All of it is approved:
1. agentspace's own lease: linux/arm64, size 4xl, memory 256, with a new disk 0641-build-output of 256 GiB. Remove the disk 0660-build-output. When v1.20 is installed, bring the host back to xl with 64 GiB and remove 0641-build-output.
2. 40 Windows test hosts, xl, no GPU, with Microsoft's license of the Build Tools and the plain test user with a password. Make them now, and let them sleep until the architect wakes them.
3. Up to 16 more throwaway hosts at one time, on all three systems, at most 2 with a GPU.
4. Every one of these hosts has a name that starts with v0641-. Retire each when its last use is over, and by 4 hours after it was made, its disks with it. New ones MAY take their place within the 12 hours.
5. One more right for the role agentspace-stacks: cloudformation:ContinueUpdateRollback, on agentspace's own stacks alone. Apply it with aws-roles -Confirm when the architect asks.
6. The install, once the architect says that D253 L5 has passed, every project's keeper has been told, and no lease is pending. Restart the keeper program and sync agentspace's host with it.
7. Both relays, for as long as the architect needs them.
```

The cards' texts are in `/data/d/briefs/v1.20/cards.py`. **What follows is what the layout was made from,** and stays right where D252 and D253 say nothing else.

## What the breakdown started from

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`, branch `main`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **Your job now is the story breakdown of v1.20,** "A lease gets its host, or says at once why not, and Terry is told". The card is #0641: read all of it (`localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 641`). v1.19 and #0660, the preparation, are in Completed, so nothing blocks it.
3. **You lay it out by yourself and do not ask whether to** (D241). Your own calls are approved (D213). What stays Terry's: the key that starts the work, an install, a retire, what costs money or a license, and the one question of "What only Terry can say" below.
4. **Nothing is built before he turns the key.** One key runs the whole release, so all that is his is asked in one paste before it (D220).

## What "laid out" means here

Read D214 (what a layout is), D241 to D243 (whose calls), [architect.md](architect.md), "Breaking an epic into stories" and "AWS resources that cut the time to production", and D244 with D245, v1.19's design and layout, as the model. Then make, in this order:

1. **The design, D252,** and **the layout, D253,** in [decisions.md](decisions.md): the rulings, a table of the stories, the work graph, the pins where two stories meet, the staffing, the hosts and what sets the pace. From D250 on each decision has a "when to reopen".
2. **The plan,** `docs/plans/v1.20.json`, in the form of `v1.19.json`. The lease CLI counts the agents from it.
3. **A card for each story,** a child of #0641, made in Ready For Work (Bot MUST NOT create one in In Progress: HTTP 403), with its `blocks` and `references`. #0646 is a good model of the text: why, what, "Owns", done when, staffing.
4. **#0641's description:** the plan by turn at its top.
5. **AGENTS.md's bullet,** then `uv run check.py`, then the push. Then tell Terry in a few lines, with the one paste for the key.

**Each story is sized to a single Claude turn, has a dev lead of its own, and starts in the earliest turn it can.** Stories of one turn MUST NOT touch the same function. Where two need one file, the layout says whose each function is.

## What #0641 holds, and where its code is

| Item | What | Where, by a search on 2026-12-29 (`crates/agentspace-` left out) |
|---|---|---|
| #0565 | AWS has no room to start a host: say so, and try again | `sync/src/capacity.rs`, `stack_refusal.rs`, `deploy.rs`, `provision.rs` |
| #0621 | A start that fails during a resize leaves the lease pending with no word. No change of a disk while the stack changes | `sync/src/deploy.rs`, `deploy_events.rs`, `provision.rs`, the operator's `disk.rs` |
| #0569 | No room for the old type either: `UPDATE_ROLLBACK_FAILED` | `sync/src/deploy.rs`, `deploy_events.rs`, `shared.rs` |
| #0498 | A region with no network leaves its leases pending | `sync/src/deploy.rs`, `operator/src/regions.rs`, `driver-ec2/src/reasons.rs`, [lease-api.md](lease-api.md) |
| #0603 | A lease released as its run ends leaves the host running for up to 25 minutes | `driver-ec2/src/stop.rs`, `sync/src/provision.rs` (its end), `guard/src/decide.rs` |
| #0563 | The laptop's board connection starts a host again that had stopped itself | `keeper/src/pass.rs`, `idle.rs`, `ssh-proxy/src/host.rs` |
| #0589 | A touch gives a stopped Windows host 90 seconds, and one took 92.6 | `cli/src/commands/reach.rs`, lease-api.md, the guide |
| #0590 | "A later try" does not say what starts one | `cli/src/commands/show.rs`, `sync/src/capacity.rs`, lease-api.md |
| #0677 | A release says when a process below an ended connection may still run | `connections/src/walk.rs`, `driver-ec2/src/walk.rs`, [driver.md](driver.md), "The count" |
| #0628 | Operator runs at the same time collide on `known_hosts`. Seen again on 2026-12-29: 7 of 15 retires right after a release met "a provisioning run or deploy is already running", and went through on the second try | `hosts`, `alias/src/disk.rs`, `operator/src/access.rs`, `retire.rs` |
| Item 5 of the card | An error keeps its number, in several writers | `hosts`' callers, `operator/src/regions.rs`, `state`, `push`, `credential` |
| #0665, D249 | The smallest Windows host by data. No size named gets the smallest, said back before anything is made | `cli/src/parse.rs`, `driver-ec2/src/host.rs`, `reasons.rs`, `plan`, [using-agentspace.md](using-agentspace.md) |
| Item 6, D242 | Terry is told on his phone | Nothing yet. The events are in `keeper`, `sync` and `guard` |
| #0654 | Ubuntu's own `apt-daily` can fail a new Linux host's set-up | `box/bootstrap.sh`, `box/system/agentspace-patch` |
| #0676 | A connection that is to prove nothing can prove life by the token's push | `push`, `ssh-proxy` |
| #0671 | An index of the decisions: "read it before you ..." | `docs/decisions.md`, `xtask`, AGENTS.md |

## What is settled already

- **D249 is Terry's own words, W1 to W9.** Do not design it again. `create` says how it read a request, asks when the size or the platform is left out, `-q` alone leaves the line out and is not a yes, and with no terminal it never waits.
- **W4 comes first:** `l` beside `xl` on real Windows hosts, three times, with the memory's peak read second by second. Above 80% of 32 GiB the minimum becomes 64 GiB. It decides a number and no code's form, so the story MAY build while it runs (D235, rule 6).
- **Few and true** (#0641, item 6): an alert says what is wrong and what he can do. One that needs nothing of him is not sent.
- **A change of what agentspace owes goes into the guide's [contract](using-agentspace.md#the-contract) first,** and every project's keeper is told before the install (D241 to D243, D249 W7).

## What the design has to settle, with a first opinion

These are the last architect's opinions, not rulings.

1. **No room at AWS (#0565):** how often to try and for how long; another zone or a like type by itself? A host's disks hold it to its zone, so only a host with no disk yet can go elsewhere. Opinion: try again every minute for 15 minutes with the reason in the lease's line, then answer the lease; a new host takes the next zone at once.
2. **A new reason in the lease API (#0565, #0498)** changes what a project reads. One reason for "AWS has no room" and one for "the region has no network", each with what comes next.
3. **`UPDATE_ROLLBACK_FAILED` (#0569):** has anybody made one? Try it on a throwaway stack before a run is allowed to go on by itself.
4. **A host that stopped itself (#0563):** release its leases, or have the board connection not start it? Opinion: release them, since a lease means a running host (D153). First find out whether the two race with no new lease.
5. **A release in the run's last second (#0603):** opinion: the run itself looks, as it ends, for a live lease, and stops the host when there is none. A release then never waits.
6. **#0676 and #0563 were read or seen, not reproduced.** Each story MUST begin by showing its fault.
7. **The alerts:** which events, how one is sent once and not every five minutes, and what says that the sender itself is dead. agentspace has an SNS topic and SQS queues (D197 K1, D203), and Terry's phone has swimcoach.

## A first cut, to be changed freely

**T01, seven at once,** each on files of its own but where the pins say:

| Story | Carries | Beside |
|---|---|---|
| A, AWS has no room | #0565, #0569, #0621, #0498 | Large. Split it if it does not fit one Claude turn: #0621 with the disk's change could be a story of its own, on `deploy_events.rs` and `disk.rs` |
| B, nothing is left running | #0603, #0563 | Meets A in `provision.rs`: B owns the end of the run alone |
| C, a lease's words are true | #0589, #0590, #0677 | Meets A in `capacity.rs`: the pin is the one line's words |
| D, runs at the same time, and errors with their number | #0628, item 5 | |
| E, the smallest host, and a request that is said back | #0665 | Meets C in `cli`: E owns `parse.rs` |
| F, two small ones on a host | #0654, #0676 | |
| G, an index of the decisions | #0671 | Docs and `xtask` alone |

**T02, after A and B are merged:** H, Terry is told (item 6), since its events are what A and B make. G could write the index's entry for D252 and D253 last.

**Check of the cut:** a live check for each of A, B, E and H is needed on real hosts, on Linux and Windows. "No room" cannot be ordered from AWS: the layout says how it is shown (a stand-in for the call, and a type that is truly short).

## What sets the pace, measured on 2026-12-29

| What | Time |
|---|---|
| The whole Windows check, 209 pieces, on 4 hosts from an empty build | 13 minutes |
| The same on 8 hosts that have built that commit | 7 minutes |
| Every Rust test on Linux | 12 minutes, 5 of them one test that waits out a real limit. Run it with no time limit of your own |
| A host's programs' tests; `uv run check.py`; `scripts/test-check.py` | 40 seconds; 40 to 75; 52 |
| A new host to `ready` | 1.5 minutes on Linux, 3.5 on Windows, 8 with a GPU |
| A release build on the laptop, with the install after it | 2.5 minutes, then 3 |

- **What the last release waited on:** reviews that found real faults, and chance failures that had to be proved. More machines would not have helped, but for the Windows fleet, which was right at 15 or 16.
- **No Windows test host is there.** The keeper retired all of #0660's by 8:15pm on 2026-12-29, stopped both relays, and read with `status -All` that none is left. The layout asks for a new fleet: 16, made before the key by the keeper, which takes about 20 minutes, with Terry's yes to Microsoft's license of the Build Tools for these hosts and to the plain test user with a password.
- **This host is an `xl`,** 16 vCPUs and 64 GiB, with a 63 GiB build disk at `/data/0660-build-output`. Terry, 2026-12-29: "so keep your dev lease". Four dev leads loaded it to about 95 at the worst. The layout names the size for its own most agents at once, and one size up (D221), and a change of size restarts this host.

## What only Terry can say

- **How an alert reaches him is settled** (D252 A19): a line in the keeper's session, or a card in Needs Terry. Nothing is pushed.
- **The paste for the key:** the fleet with its license and test user, throwaway hosts for the live checks with a number at one time and an end, the installs once their checks have passed, the retires, and until what hour.
- **#0675, what OpsFloor needs of agentspace,** waits in Backlog for his word on when. Do not lay it out.

## The tools that are ready

- **`/data/d/briefs/v1.20/`:** `merge.sh` (merges a head that you read, with `uv run check.py` on the merged tree), `review.sh`, `turn-watch.py` (quiet leads, pull requests, disks, memory) and `common.md`, the dev leads' brief of #0660. They name v0660 in paths: change that first. `/data/d/briefs/board-watch.py` tells of Terry's moves on the board.
- **Windows:** `scripts/live/windows-fleet-run.py` with [windows-tests.md](windows-tests.md). **New hosts:** `scripts/live/new-host-times.py` with [new-host-times.md](new-host-times.md). Each needs its relay, which the keeper starts on the laptop.
- **First of all, `uv run scripts/versions.py`** (D251 N5). What it names goes into T01. On 2026-12-29 flate2 1.2.0, jsonschema 0.68.0 and rumdl 0.4.5 waited for their third day.
- **The keeper** is "Agentspace Inception keeper (laptop)", `local_271e2d3e-c324-4194-8869-10b1cb7e90a5`. Dev leads are started by you, on this host, at Opus/high.
- **The board's lanes:** Backlog `6979a096-70c6-441e-8afe-9abcf93064a6`, Ready For Work `bc3e1f28-4a82-4aac-a10e-9c0b391658a6`, In Progress `29e4255d-16c5-4d43-886a-a698a2b010c5`, Ready For Review `9fbed82c-b62b-4650-a229-847de2b2de08`.
- **On this host `~/.rustup/toolchains`, `~/.rustup/tmp` (since 2026-12-30, else rustup can add no component) and `~/.cargo/registry` are links** to `/data/d/tool-caches` since that evening, since the system disk is 11 GiB.
- **The logs of #0660** are in `/data/d/briefs/v0660`, outside the repository, with `notes.md` as the running log.

## What #0660 changed that you will meet

- **`uv run check.py` MUST pass before every push and on every merged tree** (D250): 25 checks. Every language has a language server in a session of this repository, and AGENTS.md says when it MUST be used.
- **A linter's exemption needs a true reason beside it.** A mend for a linter MUST NOT make a program print a value that it did not print before (D250 K3).
- **Our Python runs under 3.15 by uv, and is read for 3.14,** a host's own. An `except A, B:` with no brackets is right.
- **A Linux host's three sshd files are changed by one program,** `agentspace-sshd-restore`, as a change that is open or not. Whoever touches it reads "When sshd refuses every login" in [operator.md](operator.md) first.
- **Windows gives a process's number again:** a process that names ours as its parent is a child only when it is younger.
- **A Windows test host clears its own old builds.**

## Left over

- **The stack `agentspace-shared-try0639`** still stands in us-east-2. It costs nothing, and no host uses it. Deleting it is Terry's word.
- **The project `v0639-lin-1`** stays in the laptop's list of projects. No command takes one out.

## Lessons of #0660 and v1.19

- **Prove a cause before you mend it.** Twice on 2026-12-29 the architect's guess at a chance failure was wrong, and one mend by the guess would have changed nothing.
- **When a second review finds as many faults as the first, stop patching.** The sshd step was designed anew on two pages, which took less time than a third round would have.
- **Two readers find what one does not.** The architect read past a certificate that would have been signed as a key. The independent reviewer had not.
- **Ask of each rescue what it needs that is gone in the very state that it is for,** and cut it before every statement. v1.20 is full of rescues.
- **A stacked trial finds what no story's own test does.** The layout SHOULD give it a time and hosts.
- **A message to a dev lead goes to the address that its own message came from,** the `uds:` one. By its session's ID it arrived up to an hour and a half late.
- **Ask who uses a test host before you take it,** and wake the fleet before each run: a host that is idle for an hour stops itself.
- **Do not edit a shell script while it runs.** Bash reads it as it goes.
