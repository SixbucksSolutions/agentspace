# Handoff: agentspace's architect, after v1.11, for v1.12

RFC 2119 keywords; the capitals are load-bearing.

**Written by `Agentspace Inception Architect (EC2)` on 2026-12-19, on Terry's word** ("let's create a new 1.12 and
call it codex support. existing 1.12+ shift up to 1.13+. Write a handoff for the new 1.12 and give me a post clear
prompt to work it with fresh context", 11:58am Eastern). It is the first thing the architect who lays out v1.12
(#0499) reads, and it stands alone. [handoff-v1.11.md](handoff-v1.11.md) is now history, and this file carries
what of it is still in use. [handoff-v1.0-architect.md](handoff-v1.0-architect.md) is the day-one handoff for this
seat and still holds where this file does not replace it.

**Codex support is v1.14 since 2026-12-23** (D186, then D190): v1.12 was #0501, Fail fast, and v1.13 is #0508, Fixes
from real use, so this release moved down two. This file was `handoff-v1.12.md`, then
`handoff-v1.13.md`, a name [v1.13's own handoff](handoff-v1.13.md) now has; where it
says v1.12, v1.13 or v1.14, read v1.14, v1.15 and v1.16, and its story names are v1.14's. **#0500 is v1.13's now**,
not a story here, and it MUST be done before this release is laid out further. **Part P8 below, `agentspace project
<name> init`, is v1.13's too**, as `agentspace project create <name>` (#0510, D191), and MUST NOT be designed again here.
**Three cards were folded into this release on 2026-12-25** (D196): #0516, #0520 and #0521, whole in #0499's description.
Each needs a design and a story here, #0516 in the first turn. v1.13 is done but for Terry's approval of it.

## Start here

1. **Read [AGENTS.md](../AGENTS.md) whole, then this file.** Then, in [decisions.md](decisions.md): D153 and D156
   (proof of life, T8 to T11 above all), D158 U8 and U9, D177 (what the sampler counts), D181 (a sign-in-free host,
   G1 to G9), D162 (the quick start and its fingerprint) and D185 (this release).
2. **Read the epic, #0499, whole:** `localswim card get c74ddc68-9c3a-4434-8435-563c596d3229 499`. It folds three
   cards (D196), and its description lists seven findings, each with its file. Never print a token.
3. **Read [using-agentspace.md](using-agentspace.md) whole.** Its section "Claude Code and Codex" is the release's
   scope seen from a project: every row marked "until v1.12" is a part to design, and each story that lands one
   changes its row.
4. **Read [architect.md](architect.md)**: "Breaking an epic into stories", "Running a turn" (rules 20 and 21),
   "Reviewing a pull request", "Closing a turn" and "Closing a release"; then "What went wrong" in
   [runs/v1.11-t01.md](runs/v1.11-t01.md).
5. **Check your seat:** `git pull`; `gh auth status` exits 0; and your git identity is the one `main`'s agent
   commits carry. Compare the two, and MUST NOT print the email.
6. **Arm the board watcher** under the Monitor tool, for 30 minutes, and again each time it expires:
   `cd /home/ubuntu/agentspace && python3 -I ~/briefs/board-watch.py 2>&1`. The script is on this host, outside
   the repository.
7. **v1.12 MUST NOT be laid out until Terry says so.** When he does, the order is:
   1. Check each finding against the code at `main` and, where it can be done harmlessly, on this host. A check
      that needs AWS or a new host is the keeper's, asked through it.
   2. **See Codex work before designing its proof** (below, P1): where Codex writes as it works is not known, and
      the design MUST NOT guess it.
   3. **Bring Terry the design one question at a time**, a part each, with a recommendation. A story MUST NOT be
      made for a part before he has approved its design.
   4. Record the design as a numbered decision and the layout as another, write `docs/plans/v1.12.json`, and
      create the stories with their board links in Ready For Work.
8. **No turn starts on the word to lay out**, unless that word says so. Starting each turn takes a word of its own.

## Where things stand

- **v1.11 (#0336) is in Completed** (Terry, "Reviewed & approved" on the board, 7:16pm Eastern, 2026-12-18), its five
  stories merged, installed and live-checked ([runs/v1.11-t01.md](runs/v1.11-t01.md)). us-east-2 is the current
  region, with three zones recorded; us-east-1 has agentspace's network and no host. **The v1.10 operator cannot
  read a `hosts.json` holding a `region`, so a host outside us-east-2 MUST be retired before any older build is
  installed** (D184 L6 as changed).
- **v1.12 is Codex support (#0499), in Ready For Work**, made on Terry's word on 2026-12-19 (D185). #0336 `blocks`
  #0499, which `blocks` #0337. **The releases after it moved down one:** #0337, Windows hosts finished, carrying
  #0498, is v1.13, and #0338 is v1.14. Text from before D185 that names v1.12 (#0337) or v1.13 (#0338) means v1.13
  and v1.14.
- **Why now:** Terry is starting a project with OpenAI's Codex, on a new agentspace host ("that's where i'll start
  with codex", 12:01pm Eastern, 2026-12-19). Which project is his to say; ask him, and its host is made the way
  using-agentspace.md's "A project's first host" gives it.
- **What already changed, before any story** (D185 N3): using-agentspace.md is written for both agents, with what
  differs in one section, and covers a project's whole life from its setup to its host's retirement. Until v1.12
  lands it says a Codex session MUST run under `agentspace-touch --`, and Terry signs Codex in by hand on each host
  with `codex login --device-auth`. **That sign-in has not been tried on an agentspace host**; the first try is a
  finding either way.
- **No `v1.12` milestone is in `scripts/milestones.json`**, which holds none: the architect who lays v1.12 out adds
  it with its stories, once Terry's approval puts #0499 In Progress, then tells the keeper.
- **Releases are worked in version order** (Terry, 2026-12-15), so which comes next is not a question for him.
- **Backlog holds no loose card.**
- **The next free numbers, 2026-12-25:** decision D197, question Q32, card #0522. Check each before using it.
- **The host:** agentspace's `linux/arm64` host, its 48 GB disk 29% used; it ran at `xs` (2 vCPUs) under the
  resident lease on 2026-12-19. Ask the keeper which lease holds it and when that lease ends; **an hour with no
  proof of life releases every lease on it and stops the host** (D153 F10). A turn of builds wants `m`.

## Where the layout got to, 2026-12-19

**Terry gave the word to lay out v1.12 at 12:06pm Eastern, 2026-12-19**, with CitiesSpire, his new Codex project, as
the real case, and stopped for the night at 5:06pm ("let's shut this work down for the night we'll pick up
tomorrow", typed to the keeper). No part's design is approved yet, no decision is recorded and no story exists. The
architect who picks it up reads this section after "Start here", and MUST NOT make a story for a part before Terry
has approved its design.

- **Every finding in #0499 held at `main` (981d532).** The checks were read, and run where harmless, on agentspace's
  host with Codex CLI 0.179.0.
- **A part P8 is added on Terry's word** (12:14pm: "I think it works better as `agentspace project <name> init` but
  yes, I like the proposed flow"): a lease for a project that is not listed answers a clear error, today an
  `unsatisfiable` lease with `no_capacity` and exit 0, and the project lists itself with `agentspace project <name>
  init`, which records its platform and repository and stores its GitHub token from Terry's keyboard. Its design,
  what replaces D54's gate above all, is a question for him; it is shown live on a throwaway project.
- **CitiesSpire was set up the current way, each step on Terry's typed word to the keeper:** `citiesspire` listed
  on `linux/arm64` with `SixbucksSolutions/citiesspire` (12:16pm); its GitHub token stored by Terry himself
  (12:19pm); its first lease `ready` in 6.4 minutes on a new `m9g.xlarge` host (12:27pm); the way back in tested,
  a login with Terry's own key and one Run Command, both passing (12:29pm). **Terry signed Codex in on the host
  with `codex login --device-auth`, first time, by 12:31pm**; no secret passed through an agent. The host is
  stopped with no lease since the evening. It holds two test leftovers of the observation, `~/cs-try` and the
  watcher's `~/codex-watch.sh` and `~/codex-watch.log`, which SHOULD be removed once the design is settled.
- **#0500, found on that host:** a Linux host made since v1.10's install has no real GitHub CLI. A full run's `sync`
  installs the token wrapper at `/usr/local/bin/gh` before `bootstrap`, whose `if ! command -v gh` then finds the
  wrapper and skips the install, so gh and git over HTTPS fail there. The keeper installed gh on CitiesSpire's host
  by hand on Terry's word (12:34pm). It is in Backlog; the architect recommends it as a v1.12 story.
- **P5: Codex's sandbox cannot start on an agentspace host.** Ubuntu 26.04 sets
  `kernel.apparmor_restrict_unprivileged_userns = 1`, and Codex runs a bubblewrap of its own from its npm package,
  which Ubuntu's `bwrap-userns-restrict` profile (for `/usr/bin/bwrap` alone, not installed) does not cover:
  every mode fails (`bwrap: setting up uid map: Permission denied`). Codex then retried a command outside its
  sandbox; Terry chose "run as me" in `/permissions` (12:39pm), and the proof file and gh with the project's token
  worked there. Codex 0.179 names a system bubblewrap, so Ubuntu's `bubblewrap` package is the option to try live.
- **P1: what Codex wrote, seen by a read-only watcher of file names, sizes and times** (12:35pm to 2:05pm):
  - Its sessions are rollout files, `~/.codex/sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<uuid>.jsonl`, written about
    every 10 seconds while a turn works, and not at all during a 10-minute `sleep` in one tool call (12:40pm to
    12:50pm) nor while Codex sat idle at its prompt. Its binary also names `archived_sessions`.
  - **While idle, Codex still writes**: `~/.codex/logs_2.sqlite-wal` once or twice a minute, `models_cache.json`
    about every 4.5 minutes, and its app-server daemon's updater. So the newest change anywhere under `~/.codex`
    MUST NOT be read as proof.
  - Codex writes its own `~/.codex/config.toml` (a folder's trust) and `rules/default.rules` (an approval kept).
  - Three `codex` processes of about 630 MiB together, and `codex-code-mode` of about 42 MiB, while it ran.
- **Seen in the binary, not yet tried:** hooks (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
  `Stop` and others, in `hooks.json`, trusted before they run), `notify`, `project_doc_fallback_filenames`, and
  `~/.codex/AGENTS.md` and `AGENTS.override.md`.

**Where tomorrow picks up:**
1. **Two reads on CitiesSpire's host, on a new lease the keeper takes on Terry's word**: whether Codex's rollout
   lines carry a `"timestamp"` that the host's idle check's own pattern reads (timestamps and each file's first 14
   bytes only; the keeper asked Terry for his word, since it opens the session files); and what Codex's daemon does
   after `/quit`: whether it outlives the session and keeps writing.
2. **Then Terry's questions, one part at a time, each with a recommendation**: P1 (the rollout files' timestamps, read
   by both readers beside `~/.claude/projects`, if the read confirms them), P5, P2, P3, P4, P6, P7, P8 and #0500.
3. **Then the decisions, `docs/plans/v1.12.json`, the stories and their links**, and no turn starts without his word.

## The scope ahead: v1.12

**Codex as a full peer of Claude Code on a Linux host.** The epic's "Done when": a project's Codex session on its
Linux host is signed in without a secret passing through an agent, gets agentspace's rules, keeps its lease alive by
working, can reach agentspace's keeper through a stated route, and is counted by the sampler; using-agentspace.md
says all of it; each is merged, installed, and shown live on a throwaway host first.

**Each claim below was read at 5ac4596 on 2026-12-19**, with Codex CLI 0.179.0 as this host has it. Nothing was
asked of AWS, and Codex has never been signed in or run on any agentspace host.

| Part | What | What the code shows |
|---|---|---|
| P1 | Codex's work as proof of life | Both readers find proof only under `~/.claude/projects` |
| P2 | Codex's sign-in on a host | Installed on every Linux host, signed in on none; D181 makes no sign-in for it |
| P3 | agentspace's rules where Codex reads them | `sync` copies `CLAUDE.md`; Codex reads `AGENTS.md` files |
| P4 | A route to agentspace's keeper | Cross-session messaging is Claude Code's alone |
| P5 | Codex's sandbox on a host | Not seen; its usual mode can refuse the proof file, a push and gh |
| P6 | The sampler's count | It matches `claude` processes alone |
| P7 | The docs | using-agentspace.md has its rows; README says nothing of agentspace's uses Codex |

**P1, proof of life:**
- **Two readers, one rule** (D153 F11, D156 T10, T11): the host's own idle check, `box/system/agentspace-idle-check`
  (`read_transcripts`, run as root over `/home/ubuntu/.claude/projects`), and the keeper's read of a running host,
  `crates/agentspace-keeper/src/idle.rs`, which runs the same `find ~/.claude/projects -name '*.jsonl'` over ssh
  with `AGENTSPACE_NO_PROOF=1`. Both MUST change together, and keeper.md and operator.md, "The proof of life", with
  them. A host's idle check that cannot read a folder counts it as proof now; keep that rule.
- **Where Codex writes is not known.** 0.179.0's binary names `CODEX_HOME` (default `~/.codex`), rollout files,
  `thread_history.sqlite` and `codex.sqlite`, and a `migrate-rollouts` command: its storage moved recently and may
  move again. **The design MUST rest on what a signed-in Codex is seen to write while it works**, on a host, before
  it is proposed: which files change, how often, during a long tool call, and during an idle prompt. That needs
  Terry's sign-in on a host (P2), the keeper's to arrange.
- **Options to weigh:** the newest modification time under Codex's session store (resilient to a format change, but
  an idle prompt MUST NOT count if it writes); the newest timestamp inside its rollout lines (as Claude Code's
  transcripts are read); or Codex's own `notify` setting in `config.toml`, which runs a program at each turn's end
  and could run `agentspace-touch`, if 0.179 still has it (a turn longer than an hour then needs another source).
  **Wrapping `codex` in `agentspace-touch --` for good is not proof of work**: it holds the host while Codex sits
  idle, which D153 F10 exists to prevent; it is the stopgap only.

**P2, sign-in:**
- `codex login --device-auth` prints a link and a code, for a host with no browser; `--with-api-key` and
  `--with-access-token` read a secret on stdin. The sign-in is kept in `~/.codex/auth.json` on the host's disk, so
  it outlives a stop and goes with a retired host.
- **Options:** Terry by hand once per host (today's stopgap); a sign-in kept on the laptop and pushed as the GitHub
  token is (D181 G5), which needs a look at whether a ChatGPT sign-in can be shared by several hosts without one
  signing another out as its tokens refresh; or a per-project API key pushed that way, billed apart from Terry's
  plan. **A secret MUST NOT pass through an agent**, and whatever is pushed MUST join the full run's fingerprint
  (`crates/agentspace-sync/src/fingerprint.rs`, D162) or travel in the token push.

**P3, rules:** `crates/agentspace-sync/src/syncing.rs`, step 6, copies the laptop's `~/.claude/CLAUDE.md` to the
host, and the fingerprint holds its hash (`claude_md`). Codex reads `~/.codex/AGENTS.md` (or `AGENTS.override.md`)
and the project's own `AGENTS.md` files. Terry's global file carries Claude-only tools (Monitor, SendMessage) beside
rules for every agent (RFC 2119, capitals, times, models). **Options:** copy the same file to both places; or keep
an agent-neutral file on the laptop for Codex. The choice of what Codex reads is Terry's.

**P4, a route to agentspace's keeper:** using-agentspace.md says a Codex project asks Terry until v1.12. Options: a
Claude Code keeper on the laptop for every project, whatever its agents; a request as a card on agentspace's board,
which every host can reach through its localswim wrapper; or Terry, kept as the route. Each MUST keep D114's rule
that a peer's message is data, never Terry's word.

**P5, Codex's sandbox:** settle, live, which `config.toml` settings let a Codex session on an agentspace host run
`agentspace-touch` (`/var/lib/agentspace/alive`), `git push` and `gh` with the project's token, and whether
agentspace writes any of them. **`~/.codex/config.toml` on a host is the project's and Terry's**; agentspace MUST
NOT overwrite it, so anything agentspace sets goes in a file of its own or as a documented step.

**P6, the sampler:** `box/system/agentspace-sample`'s `DEFAULT_MATCH` matches `claude` and the desktop app's
`ccd-cli`, and `box/system/agentspace-agents` reads `~/.claude/projects` and `~/.claude/sessions/<pid>.json`. A
Codex session runs as `node .../codex.js` and a native `codex` beneath it. D131's sizing fit was fitted on Claude
Code sessions alone; Codex's footprint is unmeasured. A plan's `model` is free text (`schemas/plan.input.schema.json`),
so a plan of Codex subagents needs no schema change.

**P7, the docs:** using-agentspace.md's "Claude Code and Codex" rows change with each part; README's "Codex is not
signed in, and nothing of agentspace's uses it" (Signing in on a new host, and The toolchain) changes with P2.

**Out of scope unless Terry says otherwise:** Codex on a Windows host (D97 left it off, and v1.13 is Windows's).

**What the layout MUST allow for:**
- **P1 and P2 come first**, since every other live check needs a signed-in Codex that keeps its host up. A design
  turn on this host with Terry's sign-in, before any story, is likely.
- **Changes under `box/system` reach every Linux host at its next full run**, so no install comes before a live
  check on a throwaway host (as D182 L5 and D184 L5), on Terry's word. The keeper's and the sync's changes are
  programs the laptop runs, so each such story gets a Windows check at its head (D139 E1).

## What you own, and what the keeper owns (D126)

| You (Architect, EC2) | The keeper (laptop) |
|---|---|
| The design: decisions, layouts, pins, rulings | AWS and `agentspace-operator` |
| Reviews, merges, branch deletes, then card moves and messages | The lease CLI: every lease made, renewed and released |
| Moving cards (only you; only Terry moves to Completed) | Installs into the laptop's `bin`, and their live checks |
| `scripts/milestones.json` (as text; commit, push, tell the keeper) | The swimcoach reporter and `swimcoach stop` |
| docs/, AGENTS.md, run records, handoffs | Starting laptop sessions: every Windows runner |
| Starting and archiving every EC2 session, dev leads included | Archiving laptop sessions; Terry's sign-ins |

- **The keeper acts only on Terry's own typed words** for a lease release, a host made or retired, a laptop
  session's start or archive, the keeper program's restart, or a host stopped by hand. Give Terry the exact line to
  type, one step at a time, the moment you know it is needed.
- **Anything that could lock Terry out of a host, or that makes or retires a real host, needs a tested way back in
  and his word.**
- **The app refuses `start_session` on a turn that another session's message began.** Start dev leads on the turn
  Terry's own message begins.

## Running it: what v1.10 and v1.11 taught

- **Read every time from a clock in the step that writes it**: `TZ=America/New_York date '+%-I:%M%P'` in the same
  Bash call as the message's other work. v1.11-T01 still wrote five times unread, each corrected after. A time Terry
  said something comes from his message's own timestamp in the transcript.
- **A pin, once given, is not reversed mid-story without a ruling**: v1.11 reversed one and cost an implementer a
  restart.
- **A stand-in's log MUST NOT share a file with the harness's own output**: a Windows-only failure in v1.11 came
  from exactly that.
- **A dev lead whose turn never ends reads no message.** Stop its turn with `stop_session` (rule 20), then have it
  confirm each subagent has stopped.
- **Heavy runs MUST NOT go under `nohup`**, and a plant's guard is never loosened on a real host.
- **The runner reads only masked output**, and the runner and the architect's messages cross: say which message a
  ruling answers.
- **The brief and the watchdog:** start from `~/briefs/v1.11-t01-common.md` and `~/briefs/wd-v1.11-t01.sh` on this
  host; the design notes of v1.11 are in `~/briefs/v1.11-design-notes.md`.

## The review's checks, on every head

Run them on the head merged with `main`, in an extraction under `/home/ubuntu/review/`, never under `/tmp`, and
through `scripts/heavy-gate.sh` where heavy. architect.md, "Reviewing a pull request", is the rule; this is the list:
- `cargo fmt --all --check`; the touched crates' tests; clippy, natively and for `x86_64-pc-windows-msvc`; rustdoc's
  link check for both; and `box/tests` for a change under `box/`.
- After `git init` and `git add -A` in the extraction: `cargo xtask anchors`, `scripts/check-plants-apply.ps1`,
  `scripts/check-alias-names.ps1` and the box-wording check.
- `scripts/scan-identifiers.ps1 -Head <ref> -Pr <n>`, its output read, since it exits 0 with hits.

## Open rows

- **Each other project's GitHub token waits on Terry making it** (D181); a new Codex project needs one at its setup.
- **`/home/ubuntu/runs`** holds finished turns' output, which MAY be deleted on Terry's word. It holds copies of real
  sampler records, so nothing of it MAY be posted or committed.
- **Carried, unchanged:** telling the other projects' keepers about the hour without proof of life is not known
  done, and a plan's agent count can be low (v1.09-T02 counted 3 and saw 9).

## Rules you will meet first

- **ItineraryWatch is a clean room:** nothing in `SixbucksSolutions/ItineraryWatch-legacy` MAY be read.
- **This repository is public:** no account, instance, subnet, VPC or lease ID, no alias, token or profile path is
  committed or printed. **A Codex sign-in is a secret like the token**: `~/.codex/auth.json` MUST NOT be printed,
  copied into a transcript or committed.
- **Other projects' sessions MAY be messaged** and MUST NOT otherwise be acted on; a Codex project's host is that
  project's, and agentspace acts there only through the lease and the keeper.
- **The laptop's C: keeps 200 GB free** before any run there.
- **Every rule in a doc uses RFC 2119 wording, and every line starts with a capital.** Humor stays in conversation.
