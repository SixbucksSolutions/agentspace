# Handoff: agentspace's architect, after v1.06, for v1.07

RFC 2119 keywords; the capitals are load-bearing.

**History since 2026-12-15:** [handoff-v1.08.md](handoff-v1.08.md) replaces it.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-14, at 9:18am Eastern, after Terry
approved v1.06 into Completed** (by 10:31pm Eastern, 2026-12-13). It is the first thing the
architect who lays out v1.07 (#0334) reads, and it stands alone: what you own, where things stand,
how v1.06 ran and what it teaches, and the scope ahead. [handoff-v1.05.md](handoff-v1.05.md) is
now history, and this file carries what of it is still in use;
[handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat and
still holds where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file**, then D159 to D163 in
   [decisions.md](decisions.md), then the two v1.06 run records,
   [v1.06-t01.md](runs/v1.06-t01.md) and [v1.06-t02.md](runs/v1.06-t02.md). Their "Slips and
   findings" are the mistakes a v1.07 brief MUST name so they are not repeated.
2. **Read [architect.md](architect.md)**, the playbook: "Running a turn", "Reviewing a pull
   request", "Closing a turn" and "Closing a release".
3. **Check your seat:** `git pull`; your `git config user.name` and `user.email` MUST match the
   identity `main`'s commits carry (`git log --format='%an %ae %cn %ce' -1`) before your first push.
   `gh auth status` exits 0. `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 334` reads
   v1.07's epic (on this host `localswim` is agentspace's wrapper; never print a token).
4. **Arm the board watcher** under the Monitor tool, re-armed each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is outside
   the repository, on agentspace's host: it reads every card every 30 seconds through the host's
   `localswim` and prints one line for each card moved, made, commented, retitled or archived, and
   one line when three reads in a row fail. Terry's `watch.ps1` is Windows only, and is the
   keeper's.
5. **Then wait for Terry's word.** v1.07 MUST NOT be laid out until he says so (AGENTS.md).

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator`: deploy, sync, grow, status, down, retire |
| Reviews, `gh pr merge <n> --squash --match-head-commit <sha>`, then the branch delete, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin` and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting every EC2 session, dev leads included, and archiving them | Terry's `watch.ps1`, the keeper program's log, Terry's sign-ins |
| The dev lead watchdog (a stamp file and a Monitor; below) | |

- **The keeper refuses, on a peer's word, anything that releases a lease, stops a host or program
  it did not start, deletes files, installs a build before its merge, starts a laptop session or
  archives one.** Quoting Terry's words to it is not enough: it needs his own words typed into its
  session. When you need one, tell Terry the exact words to type there, one step, and never ask the
  keeper to work around its rule. In v1.06 that was every Windows runner's start, the keeper
  program's restart at an install, and the archive of a laptop session.
- **Stay in your lane** (Terry, 2026-12-13): you MAY message another project's sessions and MUST
  NOT otherwise act on them (AGENTS.md, "Naming sessions").

## Where things stand (2026-12-14, 9:18am Eastern)

- **v1.06 (#0441) is in Completed**: #0442 (9bff5b9), #0443 (aadd38d) and #0444 (e7e2ff3).
  aadd38d is installed on the laptop, the keeper program restarted on it; e7e2ff3 changed docs and
  one comment, so nothing more is installed. `milestones.json` holds none.
- **A lease on a stopped, provisioned host is `ready` in about 25 seconds** (v1.06's live check:
  25.2 s), against about 11 minutes before v1.06. A host's first run after an install, a change to
  any of the five fingerprint parts, or a week since its last full run makes a full run of about 4
  minutes (operator.md, "The quick start").
- **agentspace has no `linux/amd64` host**: the one made for v1.06's measurements was retired on
  Terry's word after the live check (D161 P6, as changed). A later need for one makes one again,
  in about 8 minutes.
- **Terry's localswim checkout** (`C:\Projects\localswim`) has `.worktrees/` in its
  `.git/info/exclude`, so its `git status --porcelain` is empty and the quick start can match. Any
  untracked file there makes every run full, logged as `quick skipped reason=The localswim
  checkout has uncommitted changes.`, until #0451 is fixed.
- **The next release is v1.07 (#0334)**, in Ready For Work, blocked by nothing now that v1.06 is
  Completed. It and the releases after it MUST NOT be laid out until Terry says so.
- **Changed the same day by D164 and D165** (Terry, 9:22am Eastern: "Yeah, split into 2+ multi
  turn epics, pushing existing 1.08+ up as needed to make room"): #0334's 28 cards are three
  releases, v1.07 (#0452, checks that hold), v1.08 (#0453, leases and hosts you can trace) and v1.09
  (#0334, the sampler), and v1.10 (#0335) to v1.13 (#0338) follow. v1.07 is laid out as #0454 to
  #0460 in two turns, T01's on two hosts at once (D166; [plans/v1.07.json](plans/v1.07.json)); each turn starts only when Terry says
  so. Below, "v1.07 (#0334)" is the release as it stood before the split.

## How v1.06 ran, and what it teaches

- **It was laid out and run in one evening**: D159 and D160 at 3:41pm, T01 on the laptop 4:08pm to
  5:52pm, T02 on EC2 5:55pm to 10:28pm, its live check passed at 10:28pm.
- **T01 found the stall:** Windows power throttling of every program in a tree started through
  WMI, which is how the detached provisioning run starts. Each program the operator and the
  ProxyCommand start now turns it off right after its spawn (D161 P1), and **any new program start
  in those crates MUST do the same**: their source-shape tests fail a start that does not.
- **T02 added the quick start** (D162). A provisioning run on a `ready` host skips deploy, sync,
  bootstrap and resync when a fingerprint of five parts matches the last full run's, which is
  under a week old.
- **What cost the most time:**
  - **Waiting on Terry's typed word to the keeper**: about 50 minutes in T01 (the proof runs' host)
    and a few minutes in T02 (the Windows runner's start). Bring each such word to him the moment
    you know it is needed, with the exact words.
  - **The Windows check**: about 1 hour 40 minutes for T02's (8:17pm to 9:54pm), against about 35
    minutes for the Linux gate's runs at the same head (743 to 747). Plan a turn's cap for it.
- **What the reviews caught before `main`**: a `deploy` that took a lock it had never taken (D162
  R1); a flaky test that was the story's own, not pre-existing (D162 R2: shown by running the test
  at `main` as well as at the head); four contradictions in the docs story. **A brief MUST say that
  a test failing at the head is run at `main` before it is called pre-existing.**
- **The slips a v1.07 brief MUST name** (both run records' "Slips and findings"):
  - **Times written unread**, by the architect twice and a dev lead once. Read the clock in the
    command that writes the time (`TZ=America/New_York date '+%-I:%M%P'`), every time.
  - **A live check's precondition misread**: the keeper read a one-line `git status --porcelain`
    as empty and ran a lease before asking. A brief that sets a precondition MUST say what its
    output looks like when it fails.
  - **An unrelated reformat** by an implementer, restored before the PR. A tasking MUST say to run
    `cargo fmt` on the story's own files only, never `--all`, while #0448 stands.
  - **A status monitor left to expire**: a dev lead missed a status line when its own monitor ran
    out. Its brief MUST say to re-arm it.

## The dev lead watchdog on this host

`scripts/watchdog.sh` exists; in v1.06 the architect used a stamp file and a Monitor instead:
`touch ~/briefs/wd-<release>-<turn>.stamp` on every status from the dev lead, and a Monitor that
prints one line when the stamp is 10 minutes old. A dev lead that waits only on Terry, or only on a
Windows runner, is not working: stop the watchdog then, tell it to pause its status lines, and
re-arm both when the wait ends. Monitors expire after 30 minutes; re-arm each one.

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be
  read.
- **This repository is public:** no account ID, instance ID, lease ID, alias, token or profile
  path is committed or printed.
- **The laptop's C: keeps 200 GB free** before any build there; each run's build folder is deleted
  once its result is recorded.
- **A story that changes a laptop program gets a Windows check before its merge** (D139 E1, E4);
  one that changes only docs or comment lines does not, and the architect MUST check that its diff
  under `crates/` is comment lines alone.
- **`milestones.json` is multi-line JSON**: an edit MUST match its real text, read first.
- **Every rule in a doc uses RFC 2119 wording; every line starts with a capital; humor stays in
  conversation.**

## Open rows

- **The T02 Windows runner's laptop session** (`Agentspace Inception v1.06 T02 Windows runner
  (laptop)`) is not archived: the app said it is pinned or in use. Terry unpins it, and the keeper
  archives it on his word.
- **On agentspace's host, `/home/ubuntu/gate/v106t02`** holds T02's run output (3.4 MB) and two PR
  bodies, kept for the record; it MAY be deleted.
- **Carried from v1.05, not known closed:**
  - The project keepers of ItineraryWatch, swimcoach, MobileFlow and Personal Assistant MUST each be
    told of the hour without proof of life, with [using-agentspace.md](using-agentspace.md), before
    they next take a lease.
  - T04's `t04s01-*-gate` folders on the laptop MUST stay until #0423 is laid out.
  - `status -All` timed out twice in the keeper's proof-of-life check on 2026-12-12; the keeper
    reports it if it repeats.
  - #0439, a host started with no live lease by a caller no log names, is folded into v1.07.

## The scope ahead: v1.07

**v1.07 (#0334) is Measurement you can size from**, and it MUST NOT be laid out until Terry says so.
Its description holds 28 folded cards:

- **Its own theme, the sampler** (D131's F1 sizes every plan from measured turns): #0298 (orphans
  that outlive their session), #0304 (swap on the host line), #0300 (the agents join), #0299 (a
  cgroup per session, the largest), and the sampler's box tests that fail under load (#0381,
  #0384, #0385).
- **v1.4's ten, moved by D152:** #0417, #0419, #0420, #0422 to #0428.
- **v1.05's five:** #0435 (a conformance file that prints FAIL and exits 0), #0436 (the keeper's
  proof check unbounded on the watch thread), #0437 (a keeper case's pass budget under load),
  #0438 (`lease touch` and the host's own stop), #0439 (a start no log names).
- **v1.06's six, folded by D163:** #0445 (the keeper's starts run throttled), #0446 (a full run's
  connections repeat `up`'s wait), #0448 (`cargo fmt --check` fails on `main`), #0449 (the
  operator plants S1 to S9 no longer apply), #0450 (`test-keeper.ps1`'s "started at least three
  times" case fails on the laptop) and #0451 (an untracked folder Go never builds makes every run
  full).

**The architect's view, for Terry to weigh when he asks for a layout:** 28 cards is too many for one
release. The cards about the test and review machinery itself SHOULD go first, since every later
turn leans on them: #0448 and #0449 (one formatting commit and regenerated plants), #0435, #0437
and #0450 (conformance that fails quietly or flakes on the laptop), and #0451 (a few lines in the
fingerprint). The sampler's own theme (#0298 to #0304, #0381 to #0385) is a release of its own,
measured with one real turn as its epic's done-when says, and #0299's cgroups SHOULD come last.
Splitting v1.07 is Terry's call, made the way D159 made v1.06.
