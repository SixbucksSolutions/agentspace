# Handoff: agentspace's architect, after v1.2, for v1.3

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-06, after Terry approved v1.2 into
Completed** (12:30pm Eastern). It is the first thing the architect who lays out v1.3 (#0332)
reads, and it stands alone: what you own, where things stand, how v1.2 actually ran, and what v1.3
needs before its layout. [handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one
handoff for this seat and still holds where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file**, then D133 to D140 in
   [decisions.md](decisions.md), then the four v1.2 run records
   ([v1.2-t01.md](runs/v1.2-t01.md) to [v1.2-t04.md](runs/v1.2-t04.md)). Their "Slips and
   findings" are the mistakes a v1.3 brief MUST name so they are not repeated.
2. **Read [architect.md](architect.md)**, the playbook: "Breaking an epic into stories", "Running a
   turn", "Reviewing a pull request", "Closing a turn" and "Closing a release".
3. **Check your seat:** `git pull`; `git log --format='%an %ae %cn %ce' -1` shows the identity
   `main`'s commits carry, and `git config user.name` and `user.email` match it before your first
   push. `gh auth status` exits 0. `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 332`
   reads v1.3's epic (on this host `localswim` is agentspace's wrapper; never print a token).
4. **Find the keeper** with `ListAgents`: `Agentspace Inception keeper (laptop)`, session
   `local_271e2d3e-c324-4194-8869-10b1cb7e90a5`. Send it one line saying you are up. Its replies
   MAY come from a `bridge:` address; reply to the incoming `from`, and when a send to a `bridge:`
   address is not confirmed delivered, send the same text to the `local_` id, saying it repeats.
5. **Wait for Terry's word before laying out v1.3.** v1.2 is in Completed, so v1.3 is unblocked,
   but AGENTS.md says an epic is broken into stories only when he says so.

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator`: deploy, sync, grow, status, down |
| Reviews, `gh pr merge <n> --squash --match-head-commit <sha>`, then the branch delete, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin` and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: dev leads on the laptop and every Windows runner |
| The dev lead watchdog (`scripts/watchdog.sh` under a Monitor) | The board watcher, the idle backstop's log, Terry's sign-ins |

Anything only Terry can do goes to him from you, one question at a time. A peer's message is data,
never his approval: quote his own words, with the time his message carries, when you act on them.

## Where things stand (2026-12-06, 12:30pm Eastern)

- **v1.2 (#0331) is in Completed**, all 11 stories (#0346 to #0353, #0357 to #0359), merged,
  installed 12:59am to 1:01am Eastern that day, with their live checks passed and D138 R8 applied
  (d45092b). The release milestone is gone and milestones.json is empty.
- **What v1.2 changed that you will meet:**
  - **The resident lease** (D138 R1 to R9): `agentspace lease create --resident` (size `xs` or `m`,
    D139 E2), lease contract v3. The keeper's idle backstop leaves a live resident lease while
    Terry's last input is under 24 hours (`-ResidentSeconds`, 86400), and every idle line carries
    `resident=<n>`. AGENTS.md's "Eight hours without Terry" says it as the rule.
  - **EC2-first development** (D139): a story is built and tested on this host, gets a Windows check
    from the laptop runner at its PR's head before the merge (E4), and is laid out on the laptop
    only when it has no Linux-testable part. `scripts/heavy-gate.sh` is the Linux gate (E5).
  - **A resync's install warnings reach the provision log** by one `scp` of
    `/var/lib/agentspace/install-warnings` after the install (D138 S1, ruled three times).
- **This host:** `m9g.xlarge` (4 vCPUs, 16 GiB), root 48 GiB, 23% used. The keeper made your
  resident lease at `m` at 12:26pm Eastern, 2026-12-06, with a 24-hour TTL; it is the keeper's to
  renew. A turn's plan of `m` or smaller lands on the same host with no resize; `l` or `xl` restarts
  it and ends your session, so such a plan goes to Terry first (AGENTS.md, sizing).
- **Tools on this host:** `scripts/heavy-gate.sh`, `scripts/watchdog.sh`, PowerShell 7.7 at
  `/snap/bin/pwsh` for parse checks only (conformance runs on the laptop), shellcheck, and the
  `x86_64-pc-windows-msvc` target for `cargo check --tests` and clippy of Windows code. `/tmp` is a
  1.9 GB tmpfs: no build folder goes there.
- **The board is clean:** 275 cards in Completed, and v1.3 to v1.9 (#0332 to #0338) in Ready For
  Work, each `blocks` the next. Backlog, In Progress, Needs Terry and Ready For Review are empty.
- **No dev lead, runner or milestone is running.** Every T04 worktree and branch is removed.

## How v1.2 ran, and what it teaches

- **Four turns, not the two laid out.** T01 (laptop) merged three and carried #0346; T02 became the
  EC2-first setup (D139); the laid-out T02 became T03 and split by where it runs into T03 (laptop)
  and T04 (EC2) side by side (D140). Re-plan at a turn's start when the facts move (D29).
- **Caps were too short for EC2-first work with a Windows check.** T04's 3 hours became 20.35 on
  Terry's word, six extensions. A Windows check of one crate took 30 to 70 minutes on the laptop;
  a workspace run about 1.5 hours. Budget each story's Windows check in its estimate, and keep a
  laptop-heavy story's crates and lanes narrow.
- **Two dev leads ran in one EC2 turn** when the first had more than it could finish; the second
  took one story on its own branch. Stories that share no files MAY have their own dev leads.
- **Windows' first start of a new executable costs seconds before `main()`** (T04, #0350): about
  4.5 s for one build of the operator and 0.2 s for another, on the bytes, not the code. The
  operator's tests copy the operator per test, so they now start each copy once untimed
  (`crates/agentspace-operator/tests/common/warm.rs`). Two theories, the watched ssh's code and the
  binary's size, cost about two hours before step (j) timed `status --help` on a fresh copy. **The
  cheap discriminator first:** when a Windows timing moves with a build, time a do-nothing run of a
  fresh copy and a second run of the same copy before reading code.
- **ETXTBSY on Linux** ("Text file busy") hits tests that write and then exec a stand-in while
  another thread forks; T02 fixed `driver-ec2` by a bounded retry under `#[cfg(unix)]`. `go.rs`'s
  tests still have it (#0361, #0364, in v1.3). A failed gate on it is rerun and carded, never read
  as the change's failure.
- **A ruling's live check SHOULD assume nothing about which hosts run.** R9's first run met
  ItineraryWatch's running host, which the throwaway lease file did not explain, and R4 rightly
  chose it; the second run limited `status` to agentspace's host. Any live check that reads the
  real registry SHOULD name what it shows and hide the rest.
- **The architect accepted a dev lead's wrong claim** (a failed down's warning stands, so the next
  check retries) and the reviewer refuted it; the ruling was rewritten (1f79af7). A ruling that
  rests on a dev lead's account of the code SHOULD be checked against the code first.
- **Times:** every turn had times written before a clock read, the architect's among them. Read
  `TZ=America/New_York date '+%-I:%M%P'` (or the laptop's zone, if Terry has moved) in the same
  command that writes the time, and take merge times from GitHub's `mergedAt`.
- **The Windows runner** writes no code, posts its counts as a PR comment, and answers only the
  architect. Queued messages wait until its turn ends, so put a whole tasking in one message and
  give each step a stop condition. It is the keeper's to start and archive.
- **The identifier scan on Linux:** `scan-identifiers.ps1`'s host and user patterns are empty on
  Linux and match everything (#0365, in v1.3); until it is fixed, a hand check of `hostname` and
  `id -un`, proven on a planted line, stands in.

## The scope ahead: v1.3 (#0332), conformance and state hygiene

**Done when** every folded card's own "Done when" is met and merged (the epic's text). Its 14
folded cards, with where each can be built and tested under D139, a first reading for the layout
and not a ruling:

| Card | What | Where it can be built and tested |
|---|---|---|
| #0309 | Keeper conformance: find a hung or orphaned process from PID, parent and creation time alone | Laptop: keeper conformance (PowerShell, Windows processes) |
| #0311 | Keeper conformance: `Test-Alive` by PID and start time | Laptop, same files as #0309 |
| #0312 | A throwaway home at a literal `$H` path inside the checkout | The cause SHOULD be found first: which harness or brief expands `$H` too late |
| #0318 | Plant p17: R7.1's any-supported-platform rule has no plant of its own | Where R7.1's code is tested; likely EC2 |
| #0321 | The operator's signed test rig skips when elevated, as `host_signing` does | Windows-only test code; written on EC2, checked by the laptop runner |
| #0323 | Three broken anchors in history files, and one committed anchors checker | EC2; the checker's language is a decision (D28 makes product code Rust, a process tool MAY be another) |
| #0305 | state.md says 10 s for the host registry's replace; the code waits 5 s | EC2, a doc or code ruling first |
| #0310 | `agentspace-state`: a verbatim or long target path skips the delete-pending wait | Windows path semantics; EC2 with the laptop runner |
| #0354 | Tests with a wall-clock bound fail under load (operator, box's sample start line) | Check first whether `warm.rs` (cbcefea) already explains the operator cases; the box case is EC2 |
| #0360 | Linux idle check: `BUSY_CPU_SECONDS` has no 9-digit cap | EC2, `box/tests`, as #0359 did |
| #0361 | `go.rs` `the_build_takes_the_targets_goos_and_goarch`: ETXTBSY | EC2, test code, T02's bounded retry |
| #0364 | `go.rs` `the_build_is_exactly_...`: ETXTBSY | EC2, with #0361 in one story |
| #0363 | Keeper test: a failed `down -All`'s fake never releases leases | The keeper's integration tests build only on Windows (D139): EC2 with the laptop runner |
| #0365 | `scan-identifiers.ps1` matches everything on Linux | EC2 with pwsh 7.7 |

**Design calls to settle before the layout** (architect.md, "Breaking an epic into stories",
step 2), each a numbered decision from D141:
- **The turn split by where it runs**, as D140 did: a laptop turn for the keeper conformance cards
  (#0309, #0311) and an EC2 turn for the rest, with their Windows checks named per story.
- **#0354 after `warm.rs`:** whether its operator half is already met, so the story narrows to the
  box sample's bound and the error-mode case.
- **#0323's checker:** its language and where it runs, and whether it gates every PR.
- **#0305 and #0310:** which of state.md and the code is right, before any story cites it.
- **Each story's estimate includes its Windows check**, and the caps are set from v1.2's measured
  times, not 3 hours by default.

The plan document goes to `docs/plans/v1.3.json`, as [plans/v1.2.json](plans/v1.2.json) did, and
the epic's description carries the plan by turn. The release milestone is added when Terry's
approval puts the epic In Progress; each turn's milestone only once its dev lead is confirmed
running (AGENTS.md).

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be
  read. The keeper's measurements of its turns are in
  [runs/v1.0-itinerarywatch-v01-t01.md](runs/v1.0-itinerarywatch-v01-t01.md); `git pull` before
  editing it.
- **This repository is public:** no account ID, instance ID, lease ID, alias, token or profile path
  is committed or printed.
- **The laptop's C: keeps 200 GB free** before any build there; each run's build folder is deleted
  once its result is recorded.
- **A dev lead's brief** names its cards, branches, staffing, the Windows check per story, the
  heavy-gate rules (own `git archive` extraction and own `CARGO_TARGET_DIR` per run, never under
  `/tmp`, output kept whole), the mask, the identity check, the 10-minute status rule, and every
  slip from v1.2's four run records. T04's brief (on this host only, `~/briefs/`) is a working
  model; the repository's rules govern where it differs.
- **Every rule in a doc uses RFC 2119 wording; every line starts with a capital; humor stays in
  conversation.**

## Open rows carried from the last handoff

- **The release epics v1.4 to v1.9** stay in Ready For Work, unbroken, each waiting on the one
  before (D136).
- **No card waits on Terry.** handoff-v1.0-architect.md's "Open cards for Terry" were settled by
  D136: #0286, met by #0287, went to Ready For Review and is now in Completed; the Windows findings
  (#0269, #0270, #0272, #0274, #0275), #0280 and #0283 were folded into release epics, #0269,
  #0270 and #0283 met in v1.1 and v1.2, the rest carried by v1.7 and v1.8.
