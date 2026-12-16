# Handoff: agentspace's architect, after v1.08, for v1.09

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-16, after v1.08-T02's last merge.** It
is the first thing the architect who lays out v1.09 (#0334) reads, and it stands alone.
[handoff-v1.08.md](handoff-v1.08.md) is now history, and this file carries what of it is still in use.
[handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat and still
holds where this file does not replace it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file.** Then, in [decisions.md](decisions.md), D131
   (F1, the fit v1.09's measurements feed), D166 (what a turn is), D175 and D176.
2. **Read the epic, #0334, whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 334`. It
   holds eight folded cards. Never print a token.
3. **Read [architect.md](architect.md)**: "Breaking an epic into stories", "Running a turn", "Reviewing a
   pull request", "Closing a turn" and "Closing a release"; then "What went wrong" in
   [runs/v1.08-t01.md](runs/v1.08-t01.md) and [runs/v1.08-t02.md](runs/v1.08-t02.md).
4. **Check your seat:** `git pull`; `gh auth status` exits 0; and your git identity is the one `main`'s
   agent commits carry. Compare the two, and MUST NOT print the email.
5. **Arm the board watcher** under the Monitor tool, for 30 minutes, and again each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is on this host,
   outside the repository.
6. **v1.09 MUST NOT be laid out until v1.08 is in Completed and Terry says so.** Starting each turn takes
   a word of its own.

## Where things stand

- **v1.08 (#0453) is in Ready For Review**, its nine stories merged (2026-12-16), and T02's programs are
  installed on the laptop (6:00pm Eastern that day, built from 9f16ef1).
- **Releases are worked in version order** (Terry, 2026-12-15), so which comes next is not a question for
  him. v1.09 (#0334) is next, and v1.10 (#0335) follows.
- **Backlog holds no loose card.** #0479 went to v1.09 (D176).

## The scope ahead: v1.09

**Measurement you can size from.** D131's fit F1 sizes every plan from measured turns, so what the
sampler misses biases every lease. Nothing of it is designed: the design comes first, as D171 was for
v1.08.

| Cards | What | Where it runs |
|---|---|---|
| #0298, #0304 | Work that outlives its session is counted; the host line carries swap | `box/system`, Linux |
| #0300 | The join picks each session's own transcript | `box/system`, Linux |
| #0299 | A cgroup for each agent session: a design question first, and the largest | `box/system`, and how sessions start on a host |
| #0381, #0384, #0385 | The sampler's own tests hold under load and on a second run | `box/tests`, Linux |
| #0479 | The operator's no-dialog test tells a slow start from a dialog (D141 A1) | Windows only |

- **All but #0479 can be built and tested on this host**, with no Windows check unless a program the
  laptop runs changes.
- **Check each card's premise at `main` first.** Five of the eight date from 2026-11-30 or 2026-12-06,
  and their line numbers and commits are old.
- **#0299 MAY need a change to how agent sessions are started**, which is not agentspace's code alone. It
  SHOULD be settled with Terry before it is a story.
- **Done when** (the epic's): every card's own "Done when" is met, merged and installed, and one real turn
  is measured with it. v1.09's own last turn could be that turn.

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator` |
| Reviews, merges, branch deletes, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin`, and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting and archiving every EC2 session, dev leads included | Archiving laptop sessions; Terry's sign-ins |

- **The keeper acts only on Terry's own typed words** for a lease release, a laptop session's start or
  archive, the keeper program's restart, or a host stopped by hand. Give Terry the exact line to type,
  one step at a time, the moment you know it is needed.
- **The app refuses `start_session` on a turn that another session's message began.** Start dev leads on
  the turn Terry's own message begins.

## Running it: what v1.08 taught

- **One dev lead a story, all at once, and stack the heads.** T02's four pull requests were open in 1 hour
  15 minutes. Each later one was then tested at a head stacked on those before it, so the laptop never
  waited for a merge.
- **Windows time is the turn.** T02's took about 4 hours 20 minutes on one laptop. Plan it as a list for each
  story, run the whole operator lane once at the last head (1 hour 49 minutes), and put the plants beside
  it on the second gate slot.
- **Run `check-plants-apply.ps1` on the merge of two branches**, not only on each head (`sc3`, T02).
- **A build folder belongs to one tree** (architect.md, "Reviewing a pull request"). It gave false passes
  twice in T02.
- **A second failure of the same test is not noise.** Run its file alone ten times, and `main`'s code the
  same way, before calling it known.
- **The runner's starting prompt says to do nothing before the architect's first list**, and to end its
  turn between runs, since a message to a laptop session waits for its turn to end.
- **The installed programs' bytes MUST NOT be read**, so an install is checked by size and last-write time
  (the keeper's handoff).
- **A dev lead's model is checked before it builds.** Raise each to Opus/high (AGENTS.md, "Models by
  role").
- **Times are read from a clock in the step that writes them.**
- **The brief and the watchdog:** start from `~/briefs/v1.08-t02-common.md` and
  `~/briefs/wd-v1.08-t02.sh` on this host. Point the same watchdog at the runner once the leads are done.

## The review's checks, on every head

Run them on the head merged with `main`, in an extraction under `/home/ubuntu/review/`, never under
`/tmp`, and through `scripts/heavy-gate.sh` where heavy. architect.md, "Reviewing a pull request", is the
rule; this is the list:
- `cargo fmt --all --check`; the touched crates' tests; clippy, natively and for
  `x86_64-pc-windows-msvc`; rustdoc's link check for both; and `box/tests` for a change under `box/`.
- After `git init` and `git add -A` in the extraction: `cargo xtask anchors`,
  `scripts/check-plants-apply.ps1`, `scripts/check-alias-names.ps1` and the box-wording check.
- `scripts/scan-identifiers.ps1 -Head <ref> -Pr <n>`, its output read, since it exits 0 with hits.

## Open rows

- **v1.08's live checks, the keeper's:** the first `start.log` line; the first `host=` line of
  `release.log`, with the host's status 10 minutes after it; and a full run's time, against 4 minutes 52
  seconds before #0474. A miss is a defect card.
- **The keeper program's restart on T02's build** waits on Terry's typed word to the keeper.
- **The no-dialog test** (#0479): until it is fixed, D176 says how a Windows run that fails on it alone is
  treated.
- **`status -All` timed out in the keeper's check on 2026-12-12**, twice. #0470 took the throttling off
  that check, and none has been reported to the architect since its install.
- **Not known done, carried from v1.05:** telling the keepers of ItineraryWatch, swimcoach, MobileFlow and
  Personal Assistant about the hour without proof of life, with
  [using-agentspace.md](using-agentspace.md). v1.08 changed two things they are told, that only a live
  lease starts a host and that `lease touch` reaches it, so one message MAY cover all of it.
- **`/home/ubuntu/runs`** holds finished turns' output, which MAY be deleted on Terry's word, T01's
  `x1170` and `t1170` included.
- **Closed from the last handoff:** what is left of `t04s01-*` on the laptop was kept for #0423, whose
  story #0472 is merged, so it MAY now be deleted.

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read.
- **This repository is public:** no account, instance or lease ID, no alias, token or profile path is
  committed or printed.
- **Other projects' sessions MAY be messaged** and MUST NOT otherwise be acted on.
- **The laptop's C: keeps 200 GB free** before any run there.
- **Every rule in a doc uses RFC 2119 wording, and every line starts with a capital.** Humor stays in
  conversation.
