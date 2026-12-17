# Handoff: agentspace's architect, after v1.08, for v1.09

RFC 2119 keywords; the capitals are load-bearing.

**History since v1.09's last merge, 2026-12-17:** the architect who lays out v1.10 reads
[handoff-v1.10.md](handoff-v1.10.md) instead.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-16, after v1.08-T02's last merge, and
brought up to date on 2026-12-17 on Terry's word** ("write a handoff and post clear prompt to start
1.09", 8:19am Eastern). It is the first thing the architect who lays out v1.09 (#0334) reads, and it
stands alone. [handoff-v1.08.md](handoff-v1.08.md) is now history, and this file carries what of it is
still in use. [handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this seat
and still holds where this file does not replace it.

**v1.09 was laid out on 2026-12-17, after this was written: D177 is its design and D178 its layout**, in
[decisions.md](decisions.md), and its stories are #0480 to #0484. Where this file and those differ, they
are right. "The scope ahead", below, is what they started from. **Terry dropped #0299 the same day** (Q31),
so what is said of it below is history.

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
6. **Terry has given the word to lay out v1.09** ("lay out 1.09", 8:18am Eastern, 2026-12-17). Nothing of
   it was designed, numbered or created before this handoff. The order is: check each card's premise,
   settle the design as a numbered decision, then the layout as another, the plan file, and the stories
   with their board links in Ready For Work.
7. **No turn starts on that word.** Starting each turn takes a word of its own. The epic's move to In
   Progress and the `v1.09` milestone wait for his word to start T01.

## Where things stand

- **v1.08 (#0453) is in Completed** (Terry, 8:18am Eastern, 2026-12-17) with its nine stories. T02's
  programs are installed on the laptop, built from 9f16ef1.
- **Releases are worked in version order** (Terry, 2026-12-15), so which comes next is not a question for
  him. v1.09 (#0334) is next, and v1.10 (#0335) follows.
- **Backlog holds no loose card.** #0479 went to v1.09 (D176).
- **Nothing is running:** no dev lead, no open pull request, and `milestones.json` holds none. v1.08's
  live checks have all passed ([runs/v1.08-t02.md](runs/v1.08-t02.md), "What it left").
- **The next free numbers after the layout, 2026-12-17:** decision D179, question Q32, card #0485. Check
  each before using it.
- **The host:** agentspace's `linux/arm64` host, `m` (4 vCPUs, 15 GiB), its 48 GB disk 27% used, under a
  resident lease that ends at 7:48am Eastern, 2026-12-18.

## The scope ahead: v1.09

**Measurement you can size from.** D131's fit F1 sizes every plan from measured turns. **Corrected by
D177:** F1 is fitted on the whole host's figures, so of these cards only #0304's swap bears on a lease's
size; the others bear on what a session or an agent is said to cost. [footprint.md](footprint.md) is the sampler's, the join's and the
report's document. The design comes first, as D171 was for v1.08.

**Each claim below was read in the code at 8060e5e on 2026-12-17.** None was run.

| Card | What | What the code shows |
|---|---|---|
| #0298 | Work that outlives its session is still counted | It holds: `attribute` in `box/system/agentspace-sample` drops every key and state of a session that is no longer one |
| #0304 | The host line carries swap | It holds: `sample` writes `mem_used_kib` and nothing of swap |
| #0300 | The join picks each session's own transcript | It holds: `agentspace-agents` keeps the transcripts that share the most worktrees, then takes the greatest overlap |
| #0299 | A cgroup for each agent session | Nothing is built: a design question first, and the largest |
| #0381, #0384 | Two sampler tests fail under load | They stand: each asks for a rise in CPU seconds by a wall-clock point in `box/tests/test_agentspace_sample.py` |
| #0385 | A second run of `box/tests` in one tree fails | It holds: the module is loaded with `SourceFileLoader`, and nothing turns bytecode off |
| #0479 | The operator's no-dialog test is slower than its bound | It holds: `from_secs(10)` in `crates/agentspace-operator/tests/seam_and_hygiene.rs`, against 16.66 seconds measured (D176) |

**What the design MUST settle:**
- **#0298, when an ended session's work stops being counted.** The card says until its processes end. The
  points under it: what the line of an ended session says, and that it is additive; whether work found
  only after the session ended, by its lineage or `CLAUDE_PID`, is claimed; a process that never ends; and
  what each reader does with such a line (`agentspace-footprint`, `agentspace-agents`,
  `scripts/watch-sampler.ps1`).
- **#0304, the members' names,** what a host with no swap writes, and what `agentspace-footprint` says of
  an older record that has no swap in it.
- **#0300, the rule that tells a session's own transcript** from a checkout's that once visited the same
  worktree, when both share it.
- **#0299, whether to build it at all.** Agent sessions on a host are started by the Claude app, not by
  agentspace, so a scope around each one MAY not be agentspace's to add. Bring Terry one question with a
  recommendation before it is a story. If it is not built now, it stays open in its epic, which then
  cannot close, or moves to another on Terry's word.
- **Whether D131's fit is made again** from turns measured with the new sampler, or whether that is later
  work.

**What the layout MUST allow for:**
- **`box/system` is built into the operator.** `crates/agentspace-platforms/box_system.files` lists the
  files it embeds, the sampler, the join and the report among them. So every story that changes one
  changes a program the laptop runs: it needs a Windows check at its final head (D139 E1). #0372's, the
  last change to the sampler, was `cargo test -p agentspace-platforms` alone.
- **An install comes before the measured turn.** The epic's "Done when" asks for one real turn measured
  with the new sampler. The keeper installs the operator, and a host gets the new files at its next full
  provisioning run or a `sync`. So the measured turn is one that starts after that install.
- **One file, several stories.** #0298 and #0304 both change `agentspace-sample`, and they, #0381, #0384
  and #0385 all change `test_agentspace_sample.py`. Give each file one story, or say which merges first.
  #0298's own new cases need tests that hold under load.
- **#0479 is a Windows-only test.** It can be written and cross-checked on EC2 (clippy for
  `x86_64-pc-windows-msvc`), and shown only by the Windows runner: the case passing repeatedly, and the
  dialog plant failing it.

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

- **v1.08's live checks have all passed** (2026-12-17), and the keeper program runs T02's build; the
  results are in [runs/v1.08-t02.md](runs/v1.08-t02.md), "What it left".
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
