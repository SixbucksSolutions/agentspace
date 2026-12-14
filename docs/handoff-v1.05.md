# Handoff: agentspace's architect, after v1.4, for v1.05

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-11, at 7:40am Eastern, after Terry
approved v1.4 into Completed and v1.05 was laid out** (D153, D154). It is the first thing the
architect who runs v1.05 (#0434) reads, and it stands alone: what you own, where things stand, how
v1.4 actually ran, and how to start and run v1.05's two turns.
[handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat and
still holds where this file does not replace it; [handoff-v1.3.md](handoff-v1.3.md) is now history,
and this file carries what of it is still in use.

**History since 2026-12-14: [handoff-v1.06.md](handoff-v1.06.md) replaces it** for the architect
who lays out v1.07, and carries what of it is still in use. **Final since 2026-12-12: Terry
approved v1.05 into Completed at 7:59am Eastern.** The architect who
lays out v1.06 (#0334, v1.07 since D159) reads this file first, from [At v1.05's close](#at-v105s-close) at its end,
which says how v1.05 ran, what became of each open row below, and the scope ahead. The sections
between are kept as the plan v1.05 ran under.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file**, then D153 and D154 in
   [decisions.md](decisions.md), then the six v1.4 run records
   ([v1.4-t01.md](runs/v1.4-t01.md) to [v1.4-t06.md](runs/v1.4-t06.md)). Their "Slips and
   findings" are the mistakes a v1.05 brief MUST name so they are not repeated.
2. **Read [architect.md](architect.md)**, the playbook: "Running a turn", "Reviewing a pull
   request", "Closing a turn" and "Closing a release".
3. **Check your seat:** `git pull`; `git log --format='%an|%ae|%cn|%ce' -1 | md5sum` reads
   `6846affc...` on `main`'s commits, and your `git config user.name` and `user.email` give the
   same before your first push. `gh auth status` exits 0. `localswim card get
   c74ddc68-9c3a-4434-8435-563c596d3229 434` reads v1.05's epic (on this host `localswim` is
   agentspace's wrapper; never print a token).
4. **Find the keeper** with `ListAgents`: `Agentspace Inception keeper (laptop)`, session
   `local_271e2d3e-c324-4194-8869-10b1cb7e90a5`; its messages come from
   `bridge:session_012pYSNr3WEd8KuAigb6n7ah`, and a send to that address works though the tool
   says delivery is not confirmed. Send it one line saying you are up.
5. **Wait for Terry's word before starting T01.** v1.05 is laid out, and nothing of it has
   started. His "Start T01" (or the like) is both the turn's start and his approval that puts
   #0434 In Progress (AGENTS.md, "Status on Terry's phone").

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator`: deploy, sync, grow, status, down |
| Reviews, `gh pr merge <n> --squash --match-head-commit <sha>`, then the branch delete, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin` and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting every EC2 session, dev leads included | The board watcher, the keeper program's log, Terry's sign-ins |
| The dev lead watchdog (`scripts/watchdog.sh` under a Monitor) | |

**The keeper refuses, on a peer's word, anything that releases a lease, stops a host or program
it did not start, or deletes files.** Quoting Terry's words to it is not enough: it needs his own
words typed into its session. When you need one of those, tell Terry what to type there, one step,
and never ask the keeper to work around its rule.

## Where things stand (2026-12-11, 7:40am Eastern)

- **v1.4 (#0333) is in Completed**, all 20 stories, in six turns. Its run records are written.
  Its ten folded cards moved to the release now named v1.06 (#0334) by D152.
- **v1.4's programs were installed on the laptop only on 2026-12-11** (7:07am, from 2ea5a53, 8
  files, 0 mismatched), after the keeper found none had been: no turn's close had asked for the
  install. The keeper program was restarted on the new build at 7:09am. **At every turn's close,
  ask the keeper for the install of each merged story that changes a program, by name, and read
  its check back.**
- **v1.05 (#0434) is laid out** (D153, D154): a lease means a running host. Five stories in two
  turns on this host, in Ready For Work, plan [plans/v1.05.json](plans/v1.05.json):

  | Turn | Story | Card | What | Dev lead |
  |---|---|---|---|---|
  | T01, cap 3.5 h | E1.05-T01-S01 | #0429 | A lease is `ready` only when its host takes SSH; `--wait` (F1, F2, F7) | 1 |
  | | E1.05-T01-S02 | #0431 | Proof of life on the host: `agentspace-touch`, the proof stop, boot and `up` stamps (F11, F12, F14) | 2 |
  | | E1.05-T01-S03 | #0432 | The keeper releases a lease with no proof of life for an hour; `lease touch` (F10, F11, F13) | 3 |
  | T02, cap 4.5 h | E1.05-T02-S01 | #0430 | The last release stops the host at once; `down -Unleased` (F3) | 1 |
  | | E1.05-T02-S02 | #0433 | The project guide and D153's docs (F8, F9, L5); merges last | the same, after S01 |

  T02 starts only once every T01 PR is merged, and only on Terry's word. T01-S03 rebases on `main`
  once T01-S01 merges, since both change `agentspace-cli`.
- **The releases after it moved down one and are named with two digits** (D154): v1.06 (#0334)
  to v1.10 (#0338), in Ready For Work, each blocked by the one before. None MAY be laid out until
  Terry says so.
- **`scripts/milestones.json` holds no milestone.** The keeper's reporter is running.
- **Your own lease:** a resident `m` lease, made by the keeper at 6:35am, running to 6:35am on
  2026-12-12. This host is `m`, so T01's `m` plan lease is placed with no resize.
- **Q29 is open:** may a project's sessions run any operator command, or does everything below
  the lease go to agentspace's keeper? You recommended the second. It changes only T02-S02's guide.

## How v1.05 came about, and what its design must keep

On 2026-12-11 a mileagedollartracker session took its lease and then ran `agentspace-operator up`,
since the lease was `ready` while its host was stopped; agentspace's own keeper did the same that
morning. Terry's requirement, in his words: "by the time the first lease is handed out, the host
associated with it is ready for SSH, and when the last lease is released, the host is
automatically stopped", then "Lease needs proof of life", with an hour as the bound: "I've never
seen claude go quiet for more than a minute or two when work is being done, so an hour means all
directed work landed but I wasn't around to surrender the lease". D153's F1 to F15 are the
rulings; read them before any brief.

**What reviewers MUST watch for in this release:**
- **Place still makes no AWS call** (F1, D21): the start run does. A PR that reads EC2 state in
  place is wrong.
- **`-Unleased` is the stop's guard** (F3): it MUST stop nothing while a live lease exists or the
  host's `provision.lock` is held, read under the lease state lock. A race case with a lease made
  between the release and the stop is required.
- **A host just started MUST NOT be stopped for want of proof** (F11): the boot and `up` stamp the
  proof file. A case for a host started by F1's start run and left unused for under an hour is
  required.
- **The keeper MUST NOT act on a guess** (F13, D122): an unreadable proof is one `idle failed`
  line and no release.
- **This changes your own seat.** Once T01-S02 and T01-S03 are installed, this host stops an hour
  after your last tool call or message with no other work on it, and your resident lease is released
  with it. Expect that between Terry's sessions. Ask the keeper for a fresh resident lease when
  Terry next starts work.
- **AGENTS.md's "Eight hours without Terry" is rewritten to F10 to F15 at T01-S03's install, not
  before** (D153 L4, which names it S04), and T01-S02's change under `box/` means every program that
  embeds `box/` is rebuilt and installed.

## How to run T01

1. **On Terry's word**, write three briefs in `~/briefs/` on this host (`v1.05-t01-dev-lead.md`,
   `-2`, `-3`). v1.4-T05's (`~/briefs/v1.4-t05-dev-lead*.md`) are the working model; the
   repository's rules govern where they differ. Each names its card, branch, staffing, rulings, its
   Windows check, the heavy-gate rules, its gate run range, the mask, the identity check, the
   identifier scan, `cargo xtask anchors` for any `.md` change, the one-shell rule, the 10-minute
   status rule, and every slip of the v1.4 run records.
   - **Gate run ranges on this host:** dev lead 1 100 to 149, dev lead 2 150 to 199, dev lead 3
     200 to 249, yours 250 to 299. **Windows runners on the laptop:** 300 to 349, 350 to 399 and
     400 to 449. T02: its dev lead 500 to 549, its runner 550 to 599.
2. **Ask the keeper for T01's plan lease:** `agentspace lease create --plan docs/plans/v1.05.json
   --turn T01`, size `m`, beside your resident lease, with a TTL that covers the 3.5-hour cap
   plus the Windows checks' wait. A turn that waits on Terry outlives its lease's TTL (v1.4-T02).
3. **Start the three dev leads yourself** (`start_session`, each a fresh session at Opus/high in
   `/home/ubuntu/agentspace`), named `Agentspace
   Inception v1.05 T01 dev lead (EC2)`, `... T01 dev lead 2 (EC2)`, `... T01 dev lead 3 (EC2)`,
   readers `agentspace-v1.05-t01`, `-t01b`, `-t01c`. Check each runs at Opus 5.5/high with
   `get_session`. A start the app refuses goes to Terry, never around the refusal.
4. **Only once all three are confirmed running:** add `v1.05` (cap 8, tickets 429 to 433) and
   `v1.05-T01` (cap 3.5, tickets 429, 431, 432) to `scripts/milestones.json` as text, with the
   `start` read from the clock in ISO 8601 UTC; push; tell the keeper. Move #0434 and #0429,
   #0431 and #0432 to In Progress in the same step. Arm a watchdog per dev lead.
5. **As each PR opens, ask the keeper at once for its Windows runner**, named `Agentspace
   Inception v1.05 T01 Windows runner (laptop)` and `... 2`, `... 3`, with the checks the card
   names. The keeper's start needs Terry's typed word in its session each time (v1.3, v1.4): ask
   early, while reviews run, and move a card waiting on a runner to Needs Terry until it starts.
6. **Review each PR** by architect.md's steps, on the merge result: `git merge-tree --write-tree
   origin/main <head>`, `git archive` of that tree into its own folder, `git init -q && git add -A`
   there (else anchors checks 0 files), `cargo xtask anchors`, `check-no-agentbox.ps1`, the
   PowerShell parse of every changed script, `scan-identifiers.ps1 -Head <ref> -Base origin/main`
   with stdin closed, and the identity check. **Read the scan's output before anything else: it
   exits 0 even with hits.** Merge only after the Windows check's comment names the head you
   reviewed.
7. **Close T01** when every PR is merged: archive the dev leads, remove their worktrees, remove
   `v1.05-T01` from the milestones and tell the keeper, ask the keeper for each program's install
   and live check, fold any card found during the turn into the epic it fits, and write
   `docs/runs/v1.05-t01.md` from your notes. Keep your notes as you go in
   `~/briefs/v1.05-architect-slips.md`, one line per event with its clock time.

## How v1.4 ran, and what it teaches

- **Six turns, three to two at a time, up to four sessions sharing the laptop's three gate
  slots.** A two-slot load on that laptop starved the turn (v1.4-T04). v1.05 runs on this host; its
  Windows checks still share the laptop's slots, so ask for runners one at a time as PRs open.
- **Waiting on Terry stretched every laptop and Windows step:** a dev lead sat six hours on a
  permission prompt (T01), and runner starts waited for his typed word (T02, T03). Cards waiting
  that way go to Needs Terry at once.
- **A helper named like an alias deleted the gate files twice** (`Rd`, the `rd` alias of
  `Remove-Item`). `scripts/check-alias-names.ps1` now catches it; every run's scripts pass it
  before they run.
- **A layout premise was wrong again** (#0407's 15 of 18 was the runner's build recipe, not a
  defect; D147 E7). Before a ruling names a test or a code path, read it: the file and line.
- **Times not read from a clock** were the commonest slip, yours included, about a dozen times.
  Read `TZ=America/New_York date '+%-I:%M%P'` in the same command that writes a time; take merge
  times from GitHub's `mergedAt`; Terry's times from his message's transcript timestamp.
- **Installs were missed for a whole release** (above). Ask for them at each turn's close.
- **The keeper says no to releases, stops and deletions on your word** (above). That is right;
  route them to Terry.

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be
  read.
- **This repository is public:** no account ID, instance ID, lease ID, alias, token or profile
  path is committed or printed.
- **The laptop's C: keeps 200 GB free** before any build there; each run's build folder is deleted
  once its result is recorded.
- **Every rule in a doc uses RFC 2119 wording; every line starts with a capital; humor stays in
  conversation.**

## Open rows

- **Q29** (above), Terry's to answer.
- **Waiting on Terry's typed word to the keeper:** deleting the laptop's v1.4 run logs
  (`C:\Projects\as-runs\t06s01\out`, `t06s03-900` to `-959`, `t06b-notes`) and the worktrees
  `t06-s03` and `t04-s03`. T04's `t04s01-*-gate` folders MUST stay until #0423, folded into v1.06,
  is laid out.
- **Project keepers not yet told of the hour without proof of life:** from #0432's install
  (6:03pm Eastern, 2026-12-11) the laptop's keeper releases any project's leases after an hour
  with no proof on its host. agentspace's keeper told mileagedollartracker's at 6:09pm; those of
  ItineraryWatch, swimcoach, MobileFlow and Personal Assistant were not reachable, their hosts all
  stopped. Each MUST be told, by agentspace's keeper when it appears or by Terry, before it next
  takes a lease; T02-S02's guide (#0433), once merged, goes to every one.
- **mileagedollartracker's keeper uses `agentspace-operator up` and `status`** today, as agentspace
  taught it. Once T02-S02's guide is merged, ask the keeper to send that project's keeper the
  guide.

## At v1.05's close

RFC 2119 keywords; the capitals are load-bearing.

- **How it ran:** T01 merged #0429, #0431 and #0432 on 2026-12-11; T02 merged #0430 at 12:28am and
  #0433 at 12:50am on 2026-12-12. The run records are [v1.05-t01.md](runs/v1.05-t01.md) and
  [v1.05-t02.md](runs/v1.05-t02.md), and their "Slips and findings" are what a v1.06 brief MUST
  name. The one that cost most: new `.ps1` conformance files reached the Windows runner never
  having run, in both turns, since the operator lane's harness cannot run on `linux/arm64`; a
  brief MUST say that a new conformance file's first run is the runner's, and that a file MUST end
  with `Exit-ConformanceRun`.
- **Installed:** T01's programs at 6:03pm Eastern, 2026-12-11, with the keeper restarted; #0430's
  at 7:48am, 2026-12-12 (the operator, the lease CLI and `agentspace-ssh-proxy`; the keeper
  program did not change). `down -Host agentspace -Unleased` stopped nothing beside a live lease.
- **#0430's stop, seen live:** the first real last release on agentspace's host, on Terry's word
  at 8:11:16am Eastern, 2026-12-12, logged `stop asked project=agentspace platform=linux/arm64`,
  and the host read stopped at 8:11:48am; ItineraryWatch's host stopped the same way at 9:43pm.

### What became of the open rows

- **Q29:** closed by D155 on Terry's word (7:44am, 2026-12-11): a project's sessions run no
  operator command, and ask agentspace's keeper for anything below the lease.
- **The laptop's v1.4 run logs and the worktrees `t06-s03` and `t04-s03`:** gone, read by the
  keeper at 8:02am Eastern, 2026-12-12, but for an empty `t06s01` folder. T04's `t04s01-*-gate`
  folders, with 12 `t03s01-*` entries, remain, and the `t04s01` ones MUST stay until #0423, in
  v1.06, is laid out.
- **Project keepers not yet told of the hour without proof of life:** carried. mileagedollartracker's
  was told on 2026-12-11; ItineraryWatch's, swimcoach's, MobileFlow's and Personal Assistant's
  MUST each be told, with [using-agentspace.md](using-agentspace.md), before they next take a lease.
- **mileagedollartracker's keeper and the guide:** done; the guide merged as 16d49fc, and the
  keeper sent it to that project's keeper at 8:02am Eastern, 2026-12-12. The other four keepers
  were offline then.

### New open rows

- **`status -All` timed out twice in the keeper's proof-of-life check** (`idle failed
  step=status`, "did not end within 120 seconds", 7:39am and 7:46am Eastern, 2026-12-12), and
  took 15 seconds by hand; the guard's reads did not fail. The keeper reports it if it repeats; it
  sits beside #0436.
- **A host started with no live lease** (#0439, personal-assistant's at 7:45am, 2026-12-12), by an
  AWS CLI call no log names. The guard did not stop it: it powered itself off between 7:57am and
  8:02am (`Client.InstanceInitiatedShutdown`), by a program on the host not yet known, about 17
  minutes after it started; its journal needs the host started, on Terry's word.

### The scope ahead: v1.06

**Since D159 (2026-12-13) this release is v1.07**: #0440 became a new v1.06 (#0441), and every
release from #0334 on moved down one. v1.06 (#0334) is **Measurement to size from**, and it MUST NOT be laid out until Terry says so. Its
description holds 22 folded cards ([roadmap.md](roadmap.md) lists them): the sampler's work
(#0298, #0304, #0300, #0299) and its box tests that fail under load (#0381, #0384, #0385); v1.4's
ten moved by D152 (#0417, #0419, #0420, #0422 to #0428); and the five v1.05 found (#0435 to
#0439). Five of them are about v1.05's own work, and SHOULD be weighed first when it is laid out:
#0435 (a conformance file that prints FAIL and exits 0), #0436 (the proof check unbounded on the
watch thread), #0437 (a keeper case's pass budget under load), #0438 (`lease touch` and the
host's own stop) and #0439 (a start no log names).

