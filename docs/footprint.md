# The per-agent footprint

RFC 2119 keywords; the capitals are load-bearing.

What one agent costs a host in CPU and memory, as measured on a real turn, and how to measure it
again for another project. It is D27's footprint, measured under D33
([decisions](decisions.md#d27-a-host-is-sized-by-concurrency-never-by-model-or-effort),
[D33](decisions.md#d33-v003-measures-each-agent-sessions-process-tree-split-into-the-session-and-its-tool-calls)).
Card #0072, story E0.03-T03-S01. A second measured turn, v0.05-T01's, which compiles and is only
partly recorded, was added by card #0102 (E0.05-T02-S04): see
["The second measured turn"](#the-second-measured-turn-v005-t01-which-compiles-and-is-partial).

- **Every footprint figure here MUST come from the measured run alone, never from an estimate**
  (D27). A figure the run cannot give is left out, and the gap is said. The second turn's disk and
  tmpfs sizes, which its record does not hold, are the one exception, and are marked with their
  sources (the section "Sizing facts the record does not hold").
- **Every per-agent figure comes from `agentspace-agents`,** the analysis step below, run over the
  turn's record and its transcripts. A figure that the script cannot give MUST be left out and the
  gap said, and MUST NOT be marked as pending.
- **This table MUST NOT size a host.** The turn was light, as the section "What the numbers do not
  cover" says, and D33 requires a second measurement on a v0.05 turn first. **That second
  measurement was taken and is partial** (the section on the second measured turn), and the tables
  of the first turn, below, still MUST NOT size a host. **The third, v0.06-T01's, covers a whole
  compiling turn** (the section on the third measured turn), and D64 rules that it meets the
  re-measurement for the sizes v0.09 sets, with no per-agent figure.
- Times are 2026-11-18, Pacific Standard Time (-08:00), as in the run record, except the second
  measured turn's, which are 2026-11-19, also -08:00.

## The turn that was measured

- **The project and the turn:** agentspace itself, v0.04-T01 (epic #0030, D34): three stories in
  parallel (#0073, #0074, #0075), 13 subagents planned and 16 that ran. The plans' peaks add up to
  7 subagents at once.
- **How it ran:** one desktop-app session on the lease's box, the v0.04 dev lead (Opus 5.5/high).
  Its subagents ran inside that one process (D33), so the record holds one session row for the
  whole turn, and its `cwd` follows the dev lead from worktree to worktree.
- **What the run was:** `agentspace-v004-t01c`, 6:16:28am to 6:52:40am (2172 seconds), 1087
  samples at a 2-second interval, no gap longer than 2.0 seconds and no notes. The full account,
  with the baselines and the checks, is
  [docs/runs/e0.03-t02-s01.md](runs/e0.03-t02-s01.md); the record is committed beside it as
  `runs/data/e0.03-t02-s01.jsonl.gz`.
- **The unit is the session:** its own process, and its tool calls (D33). A session's tools are
  every process attributed to it while that process lives, plus the CPU each attributed process
  had at its last sample once it ends outside a counted parent. A process is attributed when it is
  seen in the session's process tree or its parent is attributed, or, orphaned before it could be
  seen, when its session ID is an attributed session leader's or its CLAUDE_PID names the session;
  once attributed, a process (its PID and start time) stays the session's until it ends or the
  session does. A subagent adds no process, and nothing on the box tells one subagent's tool call
  from another's.
  - **Changed 2026-12-17 by v1.09-T01-S01 (#0480, D177 M1 to M3):** once attributed, a process stays
    the session's until it ends, also after the session does. The one exception is a `claude`
    process an ended session holds, which becomes a session of its own with its live descendants.
    Records from then on name "agentspace-sample 3" (the section
    ["The record from agentspace-sample 3"](#the-record-from-agentspace-sample-3)). No turn in this
    document was measured under the change.
  - **Changed again on 2026-12-25 by v1.14-T01-S07 (#0528, D197 M1):** Codex has sessions too, a
    `codex exec`'s own and one that the rest of Codex on the host shares, whose own process is
    several ([The record from agentspace-sample 4](#the-record-from-agentspace-sample-4)).

## The footprint

### One session, its own process

Measured from the record's session row. CPU is in cores, from cumulative CPU time. Memory is PSS.
The typical value is the p50.

| What | Peak | p95 | p50 (typical) |
| --- | --- | --- | --- |
| The session's own process, CPU cores | 0.14 | 0.06 | 0.01 |
| The session's own process, PSS MiB | 538.41 | 484.48 | 436.82 |

- **This is paid once per session**, whatever the session is doing (D33). It holds the dev lead
  and every subagent it ran, since they share the process.
- **The session spent 37.81 CPU-seconds in all.**

### One working agent, its tool calls

**The figure is the session's tool calls (its descendants) divided by its working agents: its
subagents running at that moment plus its main agent.** The main agent is the session's dev lead,
counted because D27's peak concurrency counts it too. So with one subagent running the divisor is
2, and with none it is 1. The subagents are read from the session's transcripts, and every interval
and sample of the turn is in the statistics. The division's limits are in the section below.

| What | Peak | p95 | p50 (typical) |
| --- | --- | --- | --- |
| Per working agent, CPU cores | 0.11 | 0.01 | 0.00 |
| Per working agent, PSS MiB | 46.17 | 0.00 | 0.00 |

- **Intervals with a subagent running, and with the main agent alone:** 925 and 161, of the 1086
  intervals between the record's 1087 samples.
- **Subagents joined to the record's session, out of the 16 transcripts:** all 16, under the one
  main transcript, which the script joined to the record's one session.
- **The p95 and p50 are low for the reason given under "All of the session's tool calls":** most
  intervals and samples hold little or no tool-call work. The PSS figures are a floor (below).

### The main agent alone

The session's tool calls while no subagent ran, **undivided**. It shows what one agent costs
without helpers. These intervals and samples are also in the table above, where the divisor is 1.

| What | Peak | p95 | p50 (typical) |
| --- | --- | --- | --- |
| Main agent alone, CPU cores | 0.08 | 0.03 | 0.00 |
| Main agent alone, PSS MiB | 46.17 | 0.00 | 0.00 |

- **The main agent alone covers the 161 intervals with no subagent running.** Its PSS peak equals
  the per-agent table's, 46.17 MiB, so the largest divided PSS sample of the turn was one where no
  subagent ran.

### All of the session's tool calls

The whole turn, subagents running or not. These are already measured.

| What | Peak | p95 | p50 (typical) |
| --- | --- | --- | --- |
| The session's tool calls, CPU cores | 0.42 | 0.02 | 0.00 |
| The session's tool calls, PSS MiB | 62.29 | 0.00 | 0.00 |

- **The tool calls spent 9.36 CPU-seconds in all,** so about four-fifths of the turn's CPU was the
  session's own process (37.81 against 9.36).
- **Tool-call processes peaked at 8 at once,** at 6:47:32am. Tools PSS peaked at 6:34:52am, and the
  session's own PSS at 6:50:46am.
- **The p95 and p50 of tool-call memory are 0.00 because most samples hold no tool call.** A
  tool call is short, and the sampler sees it only if it is alive at a sample. The observer's
  5-minute snapshots saw none alive at any of its 8.
- **CPU is not missed that way and memory is.** CPU comes from cumulative time, reaped children
  included, so a call between two samples is still counted (D33). Its PSS is read at the sample,
  so a call that starts and ends between two samples adds no memory to any figure. The PSS figures
  for tool calls MUST be read as a floor.

### The connection overhead, per desktop-app session

A line of its own, because it is outside the session's row (run record, "What this means for the
footprint").

| What | Figure | Kind |
| --- | --- | --- |
| CPU of a desktop-app session's connection | 5.8 to 7.1 CPU-seconds in 2172 s, which the run record gives as "about 6.4"; about 0.003 cores | Measured per process from `/proc`, then apportioned to the window |
| Memory of the connection, RSS | Up to 161 MiB (160.8) | Upper bound: RSS counts shared pages in full |

- **What it is:** two SSM session workers carrying the app's SSH and `sftp` connections, the app's
  bridge, and four `sshd` processes. Every one started between 6:12:10am and 6:12:15am. None is in
  the session's row.
- **It belongs to the desktop app, not to the work.** A session over plain `ssh` was not measured,
  so its overhead is unknown here, and this line MUST NOT be applied to one.
- **The CPU range comes from `ps` rounding `pcpu` to 0.1%** (the run record's apportioning). The
  0.003 is the record's own figure.

### The host

Measured on the box, over the turn. Every row is box-wide.

| What | Peak | p95 | p50 (typical) |
| --- | --- | --- | --- |
| Host CPU, cores | 0.51 | 0.10 | 0.02 |
| Host memory used, GiB | 1.09 | 1.04 | 0.99 |

| What | Figure |
| --- | --- |
| Sessions working at once, peak | 1 |
| Subagents working at once, peak | 7 |
| Working agents at once, peak: the subagents plus the main agent | 8 |
| When the subagent peak was first reached | 6:16:31.936am by the transcripts; first seen at the 6:16:32am sample by the record |
| The sampler's overhead | 0.0029 cores (0.29% of one core) with a session to scan; 0.0009 cores with none |

- **The subagent peak is 7, and it has two times, by two clocks.** The transcripts show 7
  subagents running from 6:16:31.936am, the instant the last of the three S03 subagents started.
  The record's samples are 2 seconds apart, so the first sample at or after that instant is
  6:16:32.057am, and that is when the record first sees 7. **The script prints the sample's time:**
  its JSON gives `subagents_peak_at` as `2026-11-18T06:16:32.057-08:00`, and its Markdown gives
  `6:16am`. The 6:16:31.936am figure comes from the transcripts' own timestamps, read for this
  document, and is not a script output. The run record's "7 from 6:16:31am", read by hand, agrees.
- **The peak of 8 working agents is derived, not printed by the script.** It is the 7 subagents
  plus the dev lead, the main agent, at the same moment, which is how D27 counts concurrency. The
  dev lead is counted as working while its subagents run.
- **The host figures include more than the agents.** They carry the sampler (6.26 CPU-seconds),
  the desktop app's connection, the measurers' logins, the observer's loop and the kernel. They
  cannot be taken apart per sample, so the host's peak overstates the turn's.
- **Memory is measured as total less available,** so it includes the page cache the kernel counts
  as in use.

## What is kept out of every agent figure

| What | Why it is not in the table | Its size |
| --- | --- | --- |
| The measurement's own load: the observer's poll loop | It is the measurer's cost, not the turn's. Its loop forked twice a second, and no session row holds its processes | About 7.5 CPU-seconds, an **estimate** (timed on the box for 30 iterations, then multiplied by its 2116 s). It is in no figure here, and it MUST NOT be added to one |
| The sampler | It is the tool's own cost, and is outside every session's tree | 6.26 CPU-seconds, measured; the overhead line above |
| The desktop app's connection | Outside the session's row; given its own line above | 5.8 to 7.1 CPU-seconds |
| The measurers' logins and the commands they ran | Outside the session's tree | About 1.7 CPU-seconds, an **estimate** |
| Kernel threads and softirq | Outside every session | 0 to 2.3 CPU-seconds, a bound |
| The idle baseline | It is the box's own daemons | 1.41 CPU-seconds, measured on an idle box |

- **#0082 was not pulled in** (architect, 2026-11-18). The host ran 19.69 CPU-seconds above the
  session, the sampler and the idle baseline. The observer and the connection account for about
  70% of it. **What is left, 1.1 to 4.7 CPU-seconds** (0.0005 to 0.0022 cores), is in no session's
  row and is not attributed to any agent here. No orphaned process was seen. #0082 would count work
  that a tool call orphans to PID 1; this table does not.
- **Every table in this document, the three measured turns', comes from "agentspace-sample 1"
  records, whose tools were every live descendant of the session only.** Work a tool call orphaned
  is in no session's row of them. "agentspace-sample 2" counts it, under the unit above (the
  section ["The record from agentspace-sample 2"](#the-record-from-agentspace-sample-2)); none of
  the tables here was measured with it.
- **The baseline for that check had neither the connection nor the observer in it,** so a later
  measurement SHOULD take its baseline with the connection open and the observer running, idle
  (run record, "A calibration flaw in the tripwire").

## How the division is made, and where it errs

For each interval between two samples of the session, the session's tool-call CPU over that
interval is divided by the number of its working agents in it: its subagents running in the
interval, plus its main agent. For each sample, the tool-call PSS is divided by the number of
working agents at that instant. An interval or sample with no subagent running has a divisor of 1,
and is also given undivided in "The main agent alone" above.

- **A subagent's running span is the minimum to the maximum `timestamp` in its own transcript
  file,** over every line that has one, whatever its type, and never from the first and last line:
  7 of the 16 files hold timestamps out of order, by at most 1 ms, and the main transcript's by up
  to 20 s. On this turn each subagent file's first and last line still held its minimum and
  maximum, so the rule changed no span here. Each span matched the main transcript's launch and
  completion of the subagent to within 9 ms, on all 16. A span is never
  split on a silence, since the longest in any file was 291.6 s of model time. A subagent resumed
  after finishing would keep one span that includes its idle time, and the script says so in its
  notes. None was resumed here.
  - **An interval `(t[i-1], t[i]]` counts a subagent if** its span starts at or before `t[i]` and
    ends after `t[i-1]`. `n_cpu` is that count plus 1 for the main agent, and the interval's tool
    CPU is divided by it.
  - **A sample at `t[i]` counts a subagent if** its span has `start <= t[i] <= end`. `n_pss` is that
    count plus 1 for the main agent, and the sample's tool PSS is divided by it.
- **The figure divides; it does not attribute.** Nothing on the box tells one agent's tool call
  from another's (D33), so each tool call is shared out equally among the agents working while it
  ran. The dev lead's own tool calls made while subagents run are shared with the subagents, and a
  subagent's build is shared with the dev lead and the other subagents.
  - **A later measurement could apportion each tool call to the agent that made it, but not
    measure it.** The transcripts carry each tool call's `tool_use` and `tool_result` with ids and
    timestamps, in the file of the agent that made it, so a re-measure could share each sample's
    tool CPU by how long each agent's calls overlapped it. Nothing of that is built here.
  - **It still could not measure per agent,** because the record holds tool CPU per session, not
    per call. And most Bash calls are shorter than the 2-second interval: median 0.19 s, 11 of 393
    over 2 s. These Bash figures are from the transcripts, not from the script.
- **Every working agent is given an equal share.** An agent that builds while another reads is not
  told apart from it. The per-agent figures are an average over those working, never one agent's
  own. The main agent alone is the one case with a single agent, and it is undivided.
- **The overlap rule divides by more agents at a launch than ran for most of the interval.** At
  6:16:32am the interval holds S03's three subagents for only its last 0.13 s, and its tool CPU is
  divided by 8. This biases the per-agent CPU down at launches and ends. Every published figure
  above is the same to 2 decimals under the other boundary rules tried (taking the count at
  `t[i-1]` or at `t[i]`, or half-open spans); only the interval counts, 925 and 161, move, by 1
  or 2.
- **Rounding is half-up on the exact decimal value.** The per-agent CPU peak is exactly 0.105
  cores (0.84 CPU-seconds over 2.000 s, divided by 4 working agents, in the interval ending at
  6:22:16am), so it is given as 0.11.
- **A subagent's memory inside the session's process is not separated.** It adds no process, so it
  sits in the session's own row above. Whether the session's own PSS grows with the subagents
  running was not measured.
- **The turn's first minutes are not in the record,** below, so the intervals in them are not in
  the division.
- **The script's notes for this run were short.** It passed over 792 transcript lines that carry no
  timestamp, for time only. It found no malformed line, no gap, no clamped difference, no tie in the
  join, no unjoined session or transcript, no unreadable or resumed subagent and no subagent
  outside the session's samples.
- **Work a tool call orphans is not in any tool-call figure** (#0082, above).

## What the record missed at the start of the turn

The first run, t01b, was recording, but its default match did not take a desktop-app session, so
no session row exists before 6:16:28am (the run record, "The opening check failed"). The host lines
cover that window with no gap, so its load is in t01b's host figures and in none of the figures
above.

| Who | Started | Unrecorded as a session |
| --- | --- | --- |
| The dev lead | 6:13:33am (its first transcript line) | 175 seconds from its first line |
| S01's two subagents | 6:15:17am | 70.5 seconds |
| S02's two subagents | 6:15:50am | 37.7 seconds |
| S03's three subagents | 6:16:31am | None: 3.9 seconds after the record started |

- **The footprint above therefore starts after the dev lead and four of its subagents had begun.**
  The first minutes of a dev lead's session, when its process is warming up and its first
  subagents launch, are the part the table does not show.
- **The default match is fixed** (E0.03-T02-S01), and a measurer MUST confirm that the session
  shows as a session row before the turn's agents launch (D33).

## The second measured turn: v0.05-T01, which compiles and is partial

Measured by card #0102 (story E0.05-T02-S04), under D33 and D27, for v0.09 (#0049). The full
account, with the timeline and the checks, is
[docs/runs/e0.05-t02-s04.md](runs/e0.05-t02-s04.md); the record is committed beside it as
`runs/data/e0.05-t02-s04.jsonl.gz`.

- **The project and the turn:** agentspace itself, v0.05-T01 (epic #0054, D38): five Rust stories
  in parallel, one crate each, built on the box (#0094 to #0098). Each story's plan peaks at 2
  subagents, so D27's count for the turn is 11: 2 + 2 + 2 + 2 + 2, plus the dev lead.
- **This turn compiles.** It is the first turn on which `cargo` ran, and v0.04-T01, which wrote
  specs, is not that (the section "What the numbers do not cover").
- **It is partial, and that is the first thing to read.** The record covers 2:26:18am to
  2:33:12am on 2026-11-19, and sees the dev lead's session for 354 seconds, from 2:27:16am to
  2:33:10am. The turn ran from about 2:27am to about 2:58am, so the record is about a fifth of it. It holds the first
  compile burst, and nothing after 2:33:12am. The sampler died there when the box's root disk
  filled (#0109), and the record has no end line.
- **Every figure below MUST be read as the first 7 minutes, never as the turn.** D33's measured
  compiling turn is still owed.
- **There are no per-agent figures and no measured concurrency for this turn.** The dev lead's
  transcript was not fetched and the lease is released, so the working agents at each moment cannot
  be counted. D27's count of 11 is unchecked by this record.

### The two turns beside each other

Peak, p95 and p50. Every figure is `agentspace-footprint`'s over its record, and none is divided
among agents.

| What | v0.04-T01, specs, whole turn (2172 s) | v0.05-T01, compiles, first 7 minutes (354 s of the session) |
| --- | --- | --- |
| The session's tool calls, CPU cores | 0.42, 0.02, 0.00 | 3.67, 1.21, 0.01 |
| The session's tool calls, PSS MiB | 62.29, 0.00, 0.00 | 662.06, 250.28, 0.00 |
| The session's own process, CPU cores | 0.14, 0.06, 0.01 | 0.17, 0.11, 0.04 |
| The session's own process, PSS MiB | 538.41, 484.48, 436.82 | 515.43, 486.00, 370.94 |
| Host CPU, cores | 0.51, 0.10, 0.02 | 3.83, 1.09, 0.05 |
| Host memory used, GiB | 1.09, 1.04, 0.99 | 1.91, 1.36, 0.94 |

- **Tool-call processes peaked at 8 at once** in both turns: at 6:47:32am in v0.04-T01, and at
  2:32:26am and 2:32:34am in this one. Sessions at once: 1 in both.
- **Compiling moved the tool calls, not the session's own process.** The tool calls' peaks are 8.7
  times (CPU) and 10.6 times (PSS) v0.04-T01's, and the session's own process is about the same
  size. The tool calls spent 53.28 CPU-seconds in this window against the session's 15.22, where
  v0.04-T01's spent 9.36 against 37.81.
- **The host's peak, 3.83 cores, is 96% of the box's 4.** It was reached in one 2-second interval,
  3.67 cores of it the tool calls. A box with 4 cores cannot show more, so what a build wants beyond
  it is not seen, and the later builds are not in the record at all.
- **The per-agent figures: none for this turn.** v0.04-T01's are 0.11, 0.01 and 0.00 cores and
  46.17, 0.00 and 0.00 MiB. A v0.05-T01 figure MUST NOT be put beside them, since the division by
  working agents needs the transcripts.

### Which figures v0.09 reads

- **v0.09 SHOULD read these as a floor for a compiling turn,** and MUST NOT size a host from them
  alone (D33):
  - **The tool calls' peaks:** 3.67 cores and 662.06 MiB of PSS, in one session. They are the load
    that grows with the agents working, and the PSS is a floor for the reason in "All of the
    session's tool calls".
  - **The host's peak CPU:** 3.83 cores, against a 4-core box.
  - **The tool calls' p95 CPU,** 1.21 cores, as what a compile burst looks like, not a sustained
    load. It is 1.21 and not more because most of the window held no compile.
- **v0.09 MUST NOT read these from this turn:**
  - **The p50 figures.** 144 of the session's 178 rows have no tool-call process alive. The first
    is at 2:30:16am, 180 seconds after the session was first seen, so the p50s describe a window
    that mostly did not compile.
  - **The host's memory,** 1.91 GiB at its peak. It is the processes' memory only: from 2:33am the
    build output sat in a tmpfs and counted in the host's memory and in no session's PSS, and the
    record ends before it shows.
  - **Per-agent figures and concurrency,** which this turn does not have.
- **The session's own process is paid once per session** (D33), so v0.09 reads it from the longer
  v0.04-T01 record above, where its peak PSS was 538.41 MiB, and MAY compare it with this turn's
  515.43, which is about the same.

### Sizing facts the record does not hold

They come from the architect's notes and the dev lead's account (PR #52), not from the sampler, and
the run record marks each one's source.

- **A 6.8G root disk did not fit the turn.** It filled to 100% between 2:29am and 2:33am with five
  `cargo` `target` folders at about 370 MB, and was grown to 11 GiB (a 9.7G filesystem) at 2:41am.
  This is a sizing fact for a project host that builds Rust (v0.07, #0047): a turn's build output
  is not in these figures.
- **The build output of five Rust stories passed 5 GB.** At 2:33am the targets moved to a tmpfs
  under `/tmp`, which holds them in RAM, and its 7.7G (half the box's memory) was full shortly
  before 2:53am: one story's target held 2.7 GB and the reviewers' scratch builds another 2.7 GB.
  So a RAM-backed `/tmp` on a 15.27 GiB box can take half of its memory. The build output counts
  in the host's memory and in no session's PSS, so the sessions' PSS figures cannot show it.
- **D33's compiling turn was owed after this one,** and v0.06-T01 was measured for it (the next
  section).

## The third measured turn: v0.06-T01, a whole turn that compiles

Measured by card #0125 (story E0.06-T02-S08), under D33 and D27, for v0.09 (#0049). The full
account is [docs/runs/e0.06-t02-s08.md](runs/e0.06-t02-s08.md); the record is committed beside it
as `runs/data/e0.06-t02-s08.jsonl.gz`. Every figure below is that record's, by
`agentspace-footprint`.

- **The project and the turn:** agentspace itself, v0.06-T01 (epic #0055, D42): seven Rust stories
  in parallel, one crate each, built on a 16-CPU, 61.61 GiB box. D27's count from the plans is 15.
- **The whole turn, with no gap:** 3,148 samples at 2 seconds, from before the dev lead's session
  to 30 seconds after the last merge, ending in the sampler's own end line.
- **Its per-agent figures and measured concurrency were added on 2026-11-23**, by joining the record
  to the turn's transcripts, fetched from the box on Terry's yes (D64; the run record's "Added
  2026-11-23"). The subagent peak was 14, so 15 working agents, D27's count from the plans exactly.
  One working agent's tool calls: 4.02, 0.10 and 0.00 cores, and 755.22, 12.50 and 0.00 MiB of PSS
  (peak, p95, p50).
- **The per-agent peak is one build's parallelism, not an agent's share.** It is the dev lead alone,
  running a `cargo clippy -j 4`, with no subagent running; 4.02 cores is its `-j 4`. A per-agent
  peak MUST NOT be multiplied by the agents at once (15 times 4.02 is 60 cores, against a measured
  host peak of 4.10). v0.10's product of concurrency and footprint (D27) MUST say which figure it
  multiplies.
- **v0.10's answer: the host's peak per working agent, doubled**
  ([D73](decisions.md#d73-a-plan-is-sized-at-half-a-vcpu-and-2-gib-for-each-agent-working-at-once)).
  The host peaked at 4.10 cores and 3.81 GiB with 15 agents working, the turn's measured
  concurrency above, so 0.27 cores and 0.25 GiB an agent. Twice the CPU is 0.55 cores, taken as
  half a vCPU. Memory is 2 GiB an agent, M class's 4 GiB a vCPU (D39), which is eight times the
  measured share and so never binds before CPU does on D65's sizes.
  - **Not the per-agent peak**, 4.02 cores, which is the dev lead's one `cargo clippy -j 4`: 15
    times it is 60 cores, against the 4.10 measured.
  - **Not the per-agent p95**, 0.10 cores, which is spread over the turn's quiet half and hides
    builds that coincide: 15 times it is 1.5 cores, under what the host measured.
  - **Doubling the measured peak is the whole margin** (D73). One project's compiling turn was
    measured, agentspace's, whose crates are small, so a project with heavier builds fills a host
    sized this way sooner. A project that measures its own turn
    ([Measure a new project](#measure-a-new-project)) gets its own figure, and a footprint per
    project is designed in v1.0 (D72).
  - **The figure is agentspace's, never the lease contract's** (D76): lease-api.md gives it as
    today's for information, and it MAY change without a new contract version.

| What | Peak | p95 | p50 |
| --- | --- | --- | --- |
| Host CPU, cores | 4.10 | 0.68 | 0.01 |
| Host memory used, GiB | 3.81 | 2.59 | 2.01 |
| The session's own process, CPU cores | 0.34 | 0.09 | 0.00 |
| The session's own process, PSS MiB | 640.13 | 563.84 | 394.55 |
| Its tool calls, CPU cores | 4.02 | 0.63 | 0.00 |
| Its tool calls, PSS MiB | 1,481.96 | 74.14 | 0.00 |

- **The peaks are what a compiling turn asks of a host, uncut:** 4.10 cores is 26% of the box's 16,
  where v0.05-T01's 3.83 was 96% of its 4. Tool-call processes peaked at 27 at once.
- **v0.09 MUST NOT read the p95 and p50 figures as the turn's typical load.** About 54 of the
  session's 102 minutes held no tool-call CPU at all (the run record's "The quiet stretch").
- **What v0.09 reads from it** is D65's: the host's peaks, against each size's vCPUs and memory.
  The tables of the first turn, above, still MUST NOT size a host, and no per-agent figure here
  MAY be derived from D27's count of 15.

## What the numbers do not cover

- **One project, one turn,** for the tables of the first turn above. They are agentspace's own
  v0.04-T01 turn: 3 stories, 1 session, 16 subagents. Another project's builds and test suites can
  load a host differently. The second measured turn, v0.05-T01's, compiles, but covers 7 minutes of
  31 and is the only other turn measured.
- **The turn was spec writing, which is light.** v0.04's stories write documents and run few
  builds, so its tool-call peaks understate a turn that compiles. The tool calls took a fifth of
  the turn's CPU, and the host never passed 0.51 cores.
  **v0.09 MUST measure the footprint again on a v0.05 turn with two or more stories in parallel
  before it sets any size** (D33, #0049). v0.05's `cargo` builds and test suites are the load that
  matters, and the tools are built to be rerun.
  - **The v0.05-T01 measurement does not meet that.** It covers 7 minutes of a 31-minute turn
    (the section on the second measured turn).
  - **v0.06-T01's does, for the host and the session** (D64; the section on the third measured
    turn). The per-agent figures are still owed, before v0.10 sets its mapping.
- **A 4-core, 15.27 GiB box caps what a peak can reach.** The lease's box has 4 CPUs, and the
  sampler's start line reports 16,008,512 KiB of memory (15.27 GiB). The instance is sold as 16
  GiB, and the figure the kernel reports is what it can use. The earlier record's "15 GiB" is the
  same number, rounded down. A host can never show more than 4 cores or 15.27 GiB busy, so a turn
  that would want more is cut off at those, and its true peak is not seen. This turn reached 0.51
  cores (13% of 4) and 1.09 GiB (7% of 15.27), nowhere near the cap, so the cap did not bind here.
- **One session over one kind of connection.** The session was a desktop-app one. A session over
  plain `ssh`, or several sessions at once, was not measured. Concurrency here is 1 session with up
  to 7 subagents, so the figures say nothing about two dev leads on one box.
- **The model and its effort are not in any figure,** which is D27's point: the model runs at
  Anthropic, not on the host.

## The record from agentspace-sample 2

Story E1.0-T01-S01 (#0291) made the sampler end soundly on a full disk (#0109) and count work a
tool call orphans (#0082), under the architect's ruling R2 (D33's change). Its records name
`"agentspace-sample 2"` on their start line. The line kinds are still start, host, session and
end, and every member of the first format keeps its name and its meaning, except that `tools`
now counts the unit given under "The turn that was measured", as it stood before its change of
2026-12-17. What this section says holds for a record from "agentspace-sample 3" too, except where
it says otherwise.

| Line | New member | What it holds |
| --- | --- | --- |
| start | `test_seams` | The sorted names of the test seams the run was started under. Present only when one is set, which only a test does |
| host | `disk_free_bytes` | The bytes free on the record's disk, from the reading the floor was checked against before that sample; `null` when it could not be read |
| session, `tools` | `departed_cpu_s` | The departed sum, in CPU-seconds ("The departed sum", below) |
| session, `tools` | `orphan_procs` | The live attributed processes outside the session's live process tree |
| end | `reason` | Two new reasons beside `deadline`, `stop-file` and `signal`: `disk-floor` and `write-failed` (below) |
| end, `disk-floor` | `free_bytes`, `floor_bytes` | The free bytes that ended the run, and the floor, 134217728 |
| end, `write-failed` | `error` | The failed write's error name, such as `ENOSPC` or `EFBIG` |

- **`procs`, `pss_kib` and `rss_kib` cover the whole attributed set**, orphans included, not the
  session's live tree alone.
- **`agentspace-footprint` reads a record from before this story unchanged**, and the new members
  change none of its figures. Its JSON has the same shape for a record from 1, 2 or 3: one from 2
  holds no swap, so its swap figures are `null`.

### How orphans are attributed

- **A matching process is not a session when it or any ancestor of it is held by a live
  session.** A `claude` started under work a tool call orphaned counts in that session's tools,
  never as a session of its own.
- **A CLAUDE_PID is read from at most 128 KiB of a process's environment, and only its digits are
  kept.** Nothing else of the environment is kept, written to the record, or said in the journal.
  The read is limited to live processes, unowned by any session, that started no earlier than the
  earliest live session (from "agentspace-sample 3", the earliest session, live or ended).
- **In a record from 2, all of this stops when the session ends:** its lines stop, and its
  processes are dropped and counted in no session's row. A record from 3 goes on with them
  ([below](#the-record-from-agentspace-sample-3)).

### The departed sum

- **`departed_cpu_s` is the CPU of attributed processes that ended outside a counted parent, as of
  their last sample.** An attributed process that ends moves the CPU it had at its last sample into
  the sum whole. When a counted parent reaps it, the parent's `cutime` and `cstime` take that CPU
  up, and what they take up comes off the sum, so a child reaped by a counted parent is counted
  once. An orphan reaped by PID 1 keeps its CPU in the sum.
- **`tools.cpu_s` never drops within a run.** It is the departed sum, the session's own `cutime`
  and `cstime`, and each live attributed process's `utime`, `stime`, `cutime` and `cstime`. This
  fixes D33's smaller error, a child reaped mid-scan dipping it for one sample.
- **The error is an undercount, never a subtraction**, but for the cases below. The CPU a process
  spends after its last sample, at most one interval each, can be left out. When a reap lands
  between the parent's read and the child's re-check, `departed_cpu_s` shows that child's CPU for
  one sample before the parent's next sample takes it up, while `tools.cpu_s` still never drops.
  When a counted parent and its child both end in one interval, and the child was reparented to PID
  1 and reaped there (a tool call killed on a timeout, say), the sampler cannot tell that from the
  parent having reaped it: the child's CPU is matched against the session's own unrelated reaped
  CPU, and up to all of it can be left out, at most what the session reaped in those two samples.
- **From "agentspace-sample 3", a process that ends passes on what it still owed the sum.** A reaper
  that ended before a sample read the child's CPU in its `cutime` took that debt with it, so when its
  own parent reaped it, the child was counted twice. Now the nearest live counted ancestor owes it,
  for as long as the process itself would have.
- **Four rare cases still count CPU twice, and all err upward** (found for #0480 by playing random
  process trees through the sampler; with all four kept out of the trees, none was counted
  twice). Each kind can happen in a record from 2 too, less often, since an ended session's work is
  not counted there:
  - A process that goes to a nested `claude`'s new session ("A `claude` process an ended session
    held", below) and is reaped during that same sample's scan. What it had used stays in the ended
    session, and is in its reaper's `cutime`, so in the new session, as well.
  - A session that has ended and holds nothing, whose process stays a zombie under PID 1 past that
    sample. Another session can claim that process by its session ID, and then counts its CPU as its
    own. PID 1 normally reaps it at once.
  - A session whose process stops matching while it runs, as one that changes its command line would.
    Another session can take that process in, as its descendant or by its session ID, with the CPU its
    own lines had counted. When the process matches again, a nested `claude` that had become a
    session goes back into it in the same way.
  - A counted process that is a subreaper, so orphans under it pass to it and not to PID 1. When it
    reaps such an orphan before the orphan's own parent, which has ended too, the sampler takes that
    parent for the reaper, and the orphan's CPU is counted twice.

### When the disk fills, or a write fails

- **The sampler keeps a floor of 128 MiB free on the record's disk.** It reads the free space
  before each sample, and when it is under 128 MiB (exactly 128 MiB keeps sampling) it ends the
  run without taking that sample. The last line is an end line with reason `disk-floor`. Under the
  floor at start, it writes no record and does not start. A free space that cannot be read is never
  taken as under the floor.
- **A failed write to the record ends the run.** The sampler makes one attempt at an end line with
  reason `write-failed`, its `samples` counting the samples wholly written, after a newline when
  the failed write left a partial line. When that attempt fails too, the record has no end line.
  An end line with reason `deadline`, `stop-file` or `signal` that cannot be written takes the same
  path, and the record gets one `write-failed` end line.
- **Each of these is said in the journal**, `journalctl -t agentspace-sample`, never in the
  record alone: the failed write, an end line that could not be written either, the floor,
  and a sampler that could not start. The journal is on the root disk too, and the floor leaves it
  room. On a root disk already full, a journal line may reach only journald's memory.
- **`start` also says it, for a sampler that has ended by the time `start` looks**
  ([D180](decisions.md#d180-v109-t03-is-one-story-what-agentspace-sample-start-says-of-a-sampler-that-ended-at-once)).
  Its words go to stderr, and it exits 1:
  - A sampler that could not write its start line, or found the disk under the floor before it, did
    not start, and `start` says so.
  - A sampler that wrote its start line and then ended early is said to have started and then ended,
    with the end line's reason and samples. When there is no end line, `start` names the `.error`
    file, or the journal when there is none. A second line says that the record is partial.
  - A sampler that was killed after its start line is said to have been killed, with the signal. A
    kill leaves nothing in the journal. When the record has an end line, that line decides instead.
- **A run that ended as asked is no failure.** For the reasons `deadline`, `stop-file` and `signal`,
  `start` prints on stdout what it prints for a running sampler, and exits 0.
- **`start` does not wait for a failure.** A sampler that fails after `start` has seen it running is
  found by watching it (README, ["Measure a turn"](../README.md#measure-a-turn), step 2).
- **The sampler's exit code says on which side of its start line it failed.** Code 7 is any failure
  after the start line: a failed write, the floor or an unexpected error. Codes 5 (a failed write)
  and 6 (the floor) mean only that it did not start. Only `start` reads them, since the sampler is
  detached.
- **`start` waits up to 15 seconds for the sampler's start line** (D141, A2). A sampler slowed by
  load can take several seconds to write it, and `start` MUST NOT refuse a sound start for that. A
  sampler that writes no start line in 15 seconds is sent SIGTERM, and `start` exits 1 with
  `The sampler wrote no start line within 15 seconds; it was sent SIGTERM.` on its stderr.
- **`stop` names the end reason, and says when the record is partial** (README,
  ["Measure a turn"](../README.md#measure-a-turn), step 4).
- **`agentspace-footprint` notes an early end.** For a `disk-floor` or `write-failed` end, its
  Markdown notes gain `The sampler ended early (<reason>): its record stops at <h:mmam>.`
- **A `write-failed` record is read through its last whole sample, the end line's `samples`.**
  Whole lines of the cut sample are dropped, and only the cut line counts as malformed.
- **A fresh `start` under a new run name, once the disk has room, records the rest of the
  turn.**

## The record from agentspace-sample 3

Story E1.09-T01-S01 (#0480) made the sampler count a session's work after the session ends (#0298),
and added the host's swap (#0304) and each session's transcript (#0300) to the record
([D177](decisions.md#d177-v109s-design-what-the-sampler-counts-and-the-tests-it-stands-on), M1 to
M6). Its records name `"agentspace-sample 3"` on their start line. **Every line of a record from 1
or 2 keeps its meaning**, and the line kinds are the same four.

| Line | New member | What it holds |
| --- | --- | --- |
| start | `test_seams` | A fourth name it MAY hold, `AGENTSPACE_SAMPLE_TEST_MEMINFO`, a file read in place of `/proc/meminfo` |
| host | `swap_total_kib`, `swap_used_kib` | `SwapTotal`, and `SwapTotal` less `SwapFree`, from the same reading as `mem_used_kib`. A host with no swap has 0 and 0. Both are left out when either line is missing |
| session | `ended` | `true` on an ended session's line. A live session's line has no such member |
| session | `transcript_id` | The session's transcript, a UUID, which is its file's name without `.jsonl`. Left out when it could not be read |

- **A record from 3 is read with the readers of v1.09-T02** (E1.09-T02-S01 and E1.09-T02-S02), and
  both read an ended line as such: `agentspace-footprint` as
  ["What `agentspace-footprint` does with a record from 3"](#what-agentspace-footprint-does-with-a-record-from-3)
  says, and `agentspace-agents` as
  ["How `agentspace-agents` reads the record"](#how-agentspace-agents-reads-the-record) says.

### An ended session's lines

- **A session has ended at a sample when its process is gone, is a zombie, or no longer matches.**
  It keeps a line at each sample, after the live sessions' lines, while at least one process
  attributed to it is alive and not a zombie. Its own process does not count for that. At the first
  sample with none it gets no line, and the sampler forgets it.
- **An ended line holds** `session`; `cwd` and `transcript_id` as last read; `self.cpu_s` as last
  read while it was live; 0 for `self.pss_kib` and `self.rss_kib`; and `tools`, whose members mean
  what they mean on a live line. With the session's process gone, every process it holds is in
  `orphan_procs`.
- **`tools.cpu_s` does not fall when the session ends, nor on any ended line.** What the session's
  own process had reaped stays in it: it moves into `departed_cpu_s` once that process is gone. The
  session's own CPU never enters it.
- **A session found again under the same PID and start time is the same session**, and its line
  loses `ended`. When it held no live process in between, it was forgotten, and its departed sum
  starts again at 0.
- **A session whose process goes while its line is read has no line at that sample**, as in a record
  from 2. Its ended lines start at the next.
- **A process that never ends is counted until the sampler does.** It is a real load, and a record
  is at most 12 hours long.

### Work found after the end

- **It is attributed as a live session's is:** a descendant of a process the ended session holds,
  and a process whose session ID is a leader's that session held, are its own.
- **A CLAUDE_PID that no live process has names the ended session whose PID it was**, for a process
  that started no earlier than that session did. Of two such sessions, it names the one that started
  last. A CLAUDE_PID whose PID another process now has names no ended session.
- **An orphan first seen at the sample that finds the session ended is counted**, since it is looked
  for before the session can be forgotten.

### A `claude` process an ended session held

- **It becomes a session of its own, with its live descendants.** Under a live session it is part of
  that session's tools, as in a record from 2.
- **What each of those processes had used by its last sample stays in the ended session's
  `departed_cpu_s`.** What they use from then on is the new session's alone. The new session's
  figures start at what its processes have used since they started, so its work is the rise between
  its lines.
- **When a process the ended session holds reaps the new session's process, that CPU is taken off
  the reaper's.** The reaper's `cutime` and `cstime` take it up, so the sampler discounts them by
  what the new session's process had used at its last sample, the CPU it had itself reaped
  included. It is matched over the same two samples as the departed sum, and it is never subtracted
  from `departed_cpu_s`. What that process used after its last sample, at most one interval's, stays
  in the ended session's sum.

### The transcript's ID

- **Claude Code writes `~/.claude/sessions/<PID>.json` for each running session.** This is
  undocumented Claude Code behaviour, as `CLAUDE_PID` is, seen with Claude Code 2.1.347, and a later
  version MAY change it. The member is then left out, and no other figure changes.
- **The sampler reads `pid`, `procStart` and `sessionId` from it, and keeps `sessionId` alone.** It
  takes it only when `pid` and `procStart` are the session's own PID and start time, since the file
  outlives its process, and only when it is a UUID.
- **It opens that one file, at most 64 KiB, at each sample of a live session**, since one process
  can change its transcript. It never lists the folder, opens no other file of it and reads no
  transcript. Nothing else of the file reaches the record, the journal or an error file.

### What `agentspace-footprint` does with a record from 3

From E1.09-T02-S01 (#0483; D177, M7):

- **A session line is ended only when its `ended` member is exactly `true`.** Any other line,
  `false`, `1`, `"true"` and `null` included, is live.
- **The self figures, `samples`, `first_seen`, `last_seen` and `sessions_peak` come from live lines
  alone.** A self CPU interval counts only between two live lines that follow each other among all
  of the session's lines, so no interval into or out of an ended line counts, and a falling self
  counter on one adds nothing to the clamped count. A falling tools counter on such an interval does
  add to it, since the tools figures take every interval.
- **The tools figures, the session's and the concurrency's, come from every line.** Each pair of
  lines that follow each other gives an interval, a live-to-ended one included, and a gap between
  two lines is counted once.
- **Each session gains `ended_samples`**, its ended lines in the window, placed after `samples`. A
  session with ended lines alone in the window keeps its row, with `samples` 0, `null` for its self
  figures and for `first_seen` and `last_seen`, and `-` in the Markdown's Seen column.
- **`host` gains `swap_used_gib`, with a peak, p95 and p50, and `swap_total_gib`**, the largest
  total of the samples. Only a sample whose host line has both swap members as numbers counts; a
  member that is not a number counts as absent and MUST NOT make the line malformed. A host with
  no swap, 0 and 0, gives 0 and no note. When no sample counts, the figures are `null`.
- **The Markdown's Host table gains four columns after the memory ones:** Swap GiB peak, p95 and
  p50, and Swap total GiB, a `null` printing as `-`.
- **Its notes gain, in the Markdown only** and in this order, before the early-end note: one line
  naming each session with ended lines in the window, with their count and the time of the last
  one, as "last seen" then, since the work MAY go on past the window or the record; then, for swap,
  either "No swap figures", when no sample read holds it, or a count of the samples left out of the
  swap figures. A window that keeps no sample gets neither swap note.
- **The JSON has one shape for every record from 1, 2 or 3:** the same keys, `null` where a record
  has nothing to say. A record from 4 adds members to it, and changes none
  (["What both readers do with a record from 4"](#what-both-readers-do-with-a-record-from-4)).

### How `agentspace-agents` reads the record

Story E1.09-T02-S02 (#0484) made it use `transcript_id` and `ended` (D177, M8). It reads a record
from 1, 2 or 3, and its figures for a record from 1 or 2 are what they were. In a record from 4 this
section holds for Claude Code's sessions, and Codex's are read as
["What both readers do with a record from 4"](#what-both-readers-do-with-a-record-from-4) says.

- **A session joins the transcript its live lines name**, by its file name, whatever the
  transcript's working directories and times.
  - **When its lines name more than one, it joins the one most of them name**, and on an equal count
    the one named latest. A line that names none does not count. A note gives the one joined and the
    others. **The subagents of the others are not counted in that session.** A `/clear` moves a
    session on to a second transcript. The tool calls of the stretch whose transcript it did not
    join are then divided without that stretch's subagents, so the per-agent figures there are too
    high.
  - **When that one cannot be used, it joins the next one its lines name that can**, in the same
    order. A transcript cannot be used when it is missing, unreadable or has no time in it. A note
    gives the one joined and each one passed over.
  - **A transcript whose main file is missing, and whose subagents' files are there, can still be
    joined** by its name. The output then says that only its subagents were read.
  - **When two folders hold that file name**, the rules of the next bullet choose between those two
    alone. When they leave neither, the one with the greater overlap is joined.
  - **Sessions that name one transcript each keep it.** When two of them are live at the same time,
    a note names the transcript and those sessions. A subagent of it that ran while both were live
    is then counted in both, and twice in the host's most subagents at once.
- **A session is matched by working directory and time only when its lines name no transcript that
  can be used.** Only a transcript that overlaps the session by at least 1 second can match, and
  only when it shares the session's checkout or gives no working directory at all. One written in
  the session's worktree comes before one that was not. Among those left, the longest overlap is
  joined. **It is a guess, and it can be wrong** (#0300): a note names each such session, with one
  note for a session that names none and another for one whose transcripts cannot be used. Every
  session of a record from 1 or 2 is matched this way.
  - **A guess MUST NOT take a transcript that another session names on any of its live lines, when
    the two are live at the same time**, whether or not that session joined it. Two sessions are
    live at the same time when the spans from their first live sample to their last share an
    instant, one shared sample included. A name is a file name, so when two folders hold it, neither
    file is taken. The guess takes the best of the others. When there is no other, the session is
    joined to none, and a note names the session and what it was kept from.
  - **It MAY take one that only sessions at another time name**, such as the transcript that a
    session's first process wrote, when the session is resumed under a new process.
- **Every session figure comes from its live lines alone**, since no agent of a session works after
  it ends. That covers the span it is matched by, its own process, each working agent, the main
  agent alone, its subagents, and the host's most sessions and most subagents at once.
  - **The host's CPU and memory are of every sample**, as before.
  - **An interval with an ended line inside it is left out**, when the session is found again after
    it. It is not a gap, and nothing in it is clamped.
  - **A session with only ended lines in the window has no row.**
  - **A note counts the ended lines left out.** What that work used is in the host's
    figures, and in no session's here.
- **Its `--json` has these members in `notes` for every record**, an empty list or 0 when there is
  nothing to say:
  - **`sessions_naming_none`:** the sessions whose lines name no transcript.
  - **`sessions_named_missing`:** one object a session whose lines name a transcript that cannot be
    used before the one joined. `session`; `missing`, the file names passed over; and `transcript`,
    the one joined by name, or `null` when no transcript named can be used. One was then looked
    for by working directory and time, and the session's row gives what that found, if anything.
  - **`sessions_named_several`:** one object a session joined by name whose lines name others after
    it in the order above. `session`; `transcript`, the one joined; and `others`, their file names.
  - **`sessions_barred`:** one object a session joined to none because other sessions live at the
    same time name every match. `session`; and `transcripts`, those matches, sorted by name.
  - **`transcripts_shared`:** one object a transcript joined by name to sessions live at the same
    time. `transcript` and `sessions`.
  - **`ended_lines`:** the ended lines left out, in the window.

## The record from agentspace-sample 4

Story E1.14-T01-S07 (#0528) made the sampler count Codex
([D197](decisions.md#d197-v114s-design-codex-as-a-full-peer-on-a-linux-host-and-three-cards-from-v113),
M1, M3 and M4). Its records name `"agentspace-sample 4"` on their start line. **Every line of a
record from 1, 2 or 3 keeps its meaning**, and the line kinds are the same four. A record of a host
with no Codex differs from version 3's in `sampler` and `agent` alone, but where an environment is longer
than the 128 KiB that is read and that bound cuts its `CLAUDE_PID`: version 3 took what was left for it.

| Line | New member | What it holds |
| --- | --- | --- |
| session | `agent` | `"claude"` or `"codex"`, on every session line, live or ended. A line with no `agent` is from an earlier version, and is Claude Code's |
| session | `shared` | `true` on the lines of Codex's shared session. Every other session line has no such member |

- **A record from 4 MUST be read with the readers of E1.14-T02-S02 (#0531) or later**, which take both
  members as ["What both readers do with a record from 4"](#what-both-readers-do-with-a-record-from-4)
  says. Readers from before that story read a Codex session as a Claude Code one, and say nothing of it.
- **Codex MUST NOT enter the sizing fit of D131** before turns of it are measured (D197, M4).

### Which Codex process is which

A process is Codex's when its first argument is `codex`, or a path that ends in `/codex`. What it is
comes from its command word, the first word that is no option and no option's value, and from its
options:

| Command | What it is |
| --- | --- |
| `codex exec`, its short form `codex e`, and `codex review` | A session of its own, as a `claude` process is |
| An interactive `codex` with `-c`, `--config`, `--enable`, `--disable`, `--strict-config`, `-p`, `--profile` or `--no-daemon`, and `codex remote-control --no-daemon` | A session of its own: it runs with no background program, and its commands are under its own process |
| `codex app-server` that listens on stdio, its default, or not at all, and `codex exec-server` | A session of its own: it belongs to the program that started it |
| `codex app-server` with any other `--listen`, and `codex app-server daemon pid-update-loop` | The background program and its updater: always the shared session's own processes |
| Every other interactive `codex`: with a prompt or none, `resume`, `fork` and `agents` | A terminal: the shared session's own process |
| `codex sandbox`, `queue`, `login`, `--version` and the other short commands | No session, and it starts none. Inside a live session it is that session's tool, and otherwise in no row |

- **A `codex` or `claude` process that is itself another live session's work is that session's
  tool**, as in the versions before. So a `codex exec` that Claude Code runs has no line of its own,
  and neither has a `claude` that Codex runs. **The background program and its updater are the one
  exception:** they serve every Codex terminal on the host, so they are the shared session's even
  when a session's work started them. What one had used by the last sample at which it was counted
  as a tool stays in that session's `departed_cpu_s`.
- **Codex is matched beside `--match`, and only when `--match` is the default**, so the start line's
  `match` is what it was. A `--match` of the user's own decides alone, and a process it matches is
  Codex's by the rule above, and Claude Code's otherwise.
- **The commands are Codex 0.180.0's**, and Codex is updated at every boot. A later version MAY
  change them. A command word the sampler does not know is read as a prompt, so as a terminal.
- **The command line is all that tells a terminal that runs alone,** and it does not tell every one.
  Seen with Codex 0.180.0 on 2026-12-25:
  - `-c`, `--strict-config` and `--no-daemon` ran alone. `--profile` was not tried: the program's own
    text names it as a reason to.
  - `--enable` and `--disable` ran alone only when they changed a feature. One that changes none uses
    the background program: its own process has a row, and its commands are in the shared session's.
  - One that runs alone for a reason in its environment, `CODEX_EXEC_SERVER_URL` say, is counted in the
    shared session with its commands. Its work is still Codex's, in another row.

### The shared session

An interactive Codex runs its commands under a background program that every terminal shares, so no
process says whose a command is. The terminals, that program and its updater are therefore one
session for the whole host.

- **`session` is `<PID>-<start ticks>` of the first of them seen**, the one that started first when
  several were. It stays the same until the session is gone, also when that process ends before it,
  so it MUST NOT be read as a live PID.
- **`cwd` is `""`**, since the session serves every working folder, and it never has a
  `transcript_id`.
- **`self` is the sum over those processes.** The CPU of one that ends stays in `self.cpu_s`, so it
  never falls. `tools` is everything else: the commands, the sandbox around them, and Codex's helper
  programs.
- **It is live while one of those processes runs and matches.** The background program lives on after the last
  terminal quits, and the session is then still live, with no `ended`, also while no command runs.
- **It has ended when none is left**, and it then keeps `ended` lines while its work goes on, as any
  session does. A new terminal in that time makes it live again. One that starts after the session
  is gone starts another shared session, with another `session`.
- **A record never holds two shared sessions at one sample.**
- **What its processes left can run a session of its own,** a `codex exec` say, once the shared session
  has ended. That one keeps its own line when a new terminal makes the shared session live again.

### An orphan that Codex left

An orphan that no sample saw before it was orphaned is given to a session by its environment, as
before: by `CLAUDE_PID`, and now by whether it has a `CODEX_THREAD_ID`. That ID names a conversation
and no process.

- **`CLAUDE_PID` alone** decides as before.
- **`CODEX_THREAD_ID` alone**, or with a `CLAUDE_PID` that names no session: the orphan is Codex's
  when exactly one Codex session, live or ended, started no later than it did.
- **Both, and `CLAUDE_PID` names a Claude Code session.** A Codex that was started from that session
  carries the same `CLAUDE_PID`, and hands it on to every command it runs. So the sampler reads the
  `CLAUDE_PID` of each Codex process that runs commands: the own process of a Codex session of its
  own, and the shared session's background program and updater. **A Codex session, live or ended,
  carries it when it has such a process with that `CLAUDE_PID` that started no later than the
  orphan:**
  - When none does, the orphan is the Claude Code session's.
  - When exactly one does, the orphan is that Codex session's, unless another Codex ran as the
    Claude Code session's tool at this sample or the one before. Then it is in nobody's row.
  - When two or more do, it is in nobody's row.
  - **An environment that cannot be read, or that comes back empty, is unknown, and never "no".** When
    a Codex session has such a process whose own is unknown, the orphan is in nobody's row. The sampler
    asks again at each sample until it can read one, and one whose process ends first stays unknown
    for as long as the sampler holds that session.
  - **A terminal's environment is not read**, and a terminal does not count as another Codex, since
    its commands run under the background program.
- **An orphan that could be two sessions' is given to none by these rules, now or later:** the sampler
  MUST NOT guess. Neither is what it starts once a sample has seen it so. The process tree or a session
  ID can still give either to a session, and a `claude` or a `codex exec` that it starts is a session of
  its own. The host line counts their CPU in any case.
- **An orphan whose own environment cannot be read when it is first looked at is given to none by these
  rules either,** as in the versions before.
- **Of any environment the sampler keeps the digits of `CLAUDE_PID` and whether a `CODEX_THREAD_ID`
  is there, and nothing else.** A `CODEX_THREAD_ID` that is not a UUID counts as absent. The reads are
  bounded and their errors are caught as before. What lies past the first 128 KiB is unknown, and so
  is a value that bound cuts.
- **No rollout file is opened**, and nothing under `~/.codex` is read (D197, M3).
- **An orphan can still be given to the wrong session in three cases.** The size of each is all that the
  orphan uses, with what it starts:
  - The session that left it was never seen: it ended before the first sample, or started and ended
    between two. The rules above can then find another one alone, whose row has work that belongs in
    none.
  - Another Codex ran inside the Claude Code session two samples ago or more, and a process that it left
    there leaves the orphan. The rule looks back one sample, so that work can be in the other one's row.
  - A `--match` of the user's own takes one Codex session of several. That one can be given the orphans
    of the others, whose work belongs in no row of that record.
- **This rule was tested with stand-ins alone.** The real Codex's commands were seen to carry a
  `CODEX_THREAD_ID` that is a UUID, at every level of the sandbox around them. No real orphan was seen:
  what a command left running in the background ended with its sandbox.

### CPU that a record from 4 can count twice

The four rare cases of "The departed sum", above, can happen with Codex too, and all err upward. A record
from 3 or 4 has a fifth, with Claude Code alone as well:

- **The shape:** an orphan that no session holds reaps a process that one does hold, and is given to a
  session at a later sample.
- **The size:** all that the reaped process had used, and had itself reaped, once. It happened in 2 of
  40,000 made-up trees with Codex, for 2 and 0.4 CPU seconds.

### What both readers do with a record from 4

Story E1.14-T02-S02 (#0531; D197, M3 and M4). A record is from 4 or later when its start line's
`sampler` is `agentspace-sample` and a number of 4 or more. **A record from 1, 2 or 3 reads to the byte
as it did, in both programs.** A session is Codex's when its first live line in the window has the
`agent` `"codex"`, and Claude Code's otherwise.

**`agentspace-footprint` says whose each session is, and changes no figure:**

- **In the JSON, each session has `agent`,** `"claude"` or `"codex"`, **and `shared`,** `true` or `false`,
  right after `cwd`.
- **In the Markdown, the Sessions table has an Agent column:** `Claude Code`, `Codex` or `Codex, shared`.
- **The shared session's label is `Codex shared <first 8 characters of its ID>`,** in both formats and both
  programs, since it has no folder.

**`agentspace-agents` divides a Codex session's tool calls among its threads.** A Codex conversation is a
thread, and so is each of its subagents. Each thread has a rollout file, which says when it worked:

```
agentspace-agents <record.jsonl> <transcripts folder> [--codex <folder>]... [--from <ISO 8601>] [--to <ISO 8601>] [--json]
```

- **`--codex` names a folder of rollout files, and MAY be given more than once:** Codex keeps them under
  `~/.codex/sessions`, and moves the archived ones to `~/.codex/archived_sessions`. Every `*.jsonl` file at
  any depth is read, each once, and no symlink is followed.
- **Codex may compress old files, to `*.jsonl.zst`, and `agentspace-agents` does not read those.** Each counts in
  `codex_files_unread`, unopened, so the note "Could not read, or found no thread in, ..." is the sign that one
  was passed over. A thread with a compressed file alone is in no figure. Python 3.14 has a reader for them in its
  standard library, so a later version of the program could read them.
- **A folder that is not there, or no `--codex` at all, is a note and never a failure.** When no folder is read,
  Codex's agents are not counted. The note names the Codex sessions, which then have self figures only, and
  says which two figures of the host leave Codex out: its Codex agents peak, which is `null`, and its subagents
  peak, which counts Claude Code's alone.
- **With a record from before 4, no Codex folder is read**, and one line on stderr says so.
- **No text of a rollout file is printed,** in an error either: only a thread's ID, checked to be a UUID, times
  and counts. No path, file name or working folder of one is.

**When a thread is at work.** It is at work while one of its turns runs, and counts once however many do.

- **A turn runs from its `task_started` line to the `task_complete` or `turn_aborted` line** with the same
  `turn_id`, by the lines' own times. Of several such lines it is the first that is not earlier than its start, and an
  earlier one is no end.
- **A turn with no such end runs to the file's latest line.** When the file has a next turn, it runs to the latest
  line at least 1 second before that turn's start, and never ends before its own. Codex writes the next turn's
  settings line in the same instant as its start (seen with 0.180.0 on 2026-12-25), so without that second a turn
  that was killed would run on until the thread was resumed. A note counts the turns with no end in the window.
- **A second `task_started` with the `turn_id` of the file's last turn,** while that turn has no end, is no new
  turn. The first start stands.
- **Turns are cut to the window**, from its first host sample to its last. One that touches none of it is in
  no figure.
- **A repeated turn is counted once.** A fork copies its first thread's turns into its own file, and an archived
  copy holds the same ones again. Of several turns with one `turn_id`, the one that started first is kept, then
  the one that ends last.
- **A turn that started before its file's thread was made is a copy, and is never counted,** since a thread
  cannot have worked before it was made. Its `started_at` is compared with the time in the file's first
  `session_meta` line. That is how a copy is known when its original is gone, as when the first thread's
  file was deleted or is in a folder that was not given.
- **Two counts say what was left out, each with its note,** in every file read and not in the window alone:
  - **Repeated:** the same `turn_id` is counted from another place, so no work is missing.
  - **Dropped:** the turn started before its file's thread was made, and its `turn_id` is counted nowhere. Each
    `turn_id` counts once. The first thread's work is then missing from every figure.
- **If the clock was set back, a thread's own turn can be dropped by mistake.** It then shows in the count of
  dropped turns and its note, and a figure with that note MUST be reported with it.

**Which session a thread belongs to.** The record names no thread, so this is worked out. A thread and its
subagents are one family, named by its main thread, and go by how the main thread was started, its
`source`:

- **`exec`, `cli` or a `source` these programs do not know: it ran alone, in a process of its own.** The
  family's turns go to a Codex session that is not shared.
  - **The two MUST have a working folder's checkout in common, and a turn of the main thread MUST fit the
    session's life,** from its first live line to its last, give or take three intervals.
  - **The best pairs are taken first:** an exact working folder in common before a checkout alone; then the
    least difference in seconds between the main thread's first start and last end and the session's; then
    the session's place in the record.
  - **Each session takes one family before any takes a second.**
  - **A `codex exec` runs one thread, so it is never in a session beside another family.** A terminal that runs
    alone MAY hold several.
  - **Two sessions live at the same time never hold one family.** Two that are not MAY, as when
    `codex exec resume` goes on with a thread.
  - **A turn goes to one session alone.** One that fits two sessions holding its family goes to the one whose
    life it overlaps most, or lies nearest to when it touches neither, and to the earlier in the record on
    a tie. A session whose family's turns all go to another is joined to none.
  - **A turn that fits no such session belongs to none,** and never to the shared session.
  - **An unknown `source` is any but `exec`, `cli` and `vscode`,** a word, an object or none at all, on a main
    thread. It goes by a terminal's rules, its work counts in the host's Codex agents, and a note names the
    thread and never prints the `source`.
- **`vscode`, or a main thread whose file is missing: it is taken to have run under the background
  program.** Each turn goes to the shared session whose life it overlaps most. Only one that overlaps none is
  looked for among the sessions of their own, by the rules above.

Claude Code's sessions are joined to their transcripts among themselves, as before. A Codex session bars no
transcript, ties with none and is never given one.

**The divisor.** A Codex session's tool calls are divided by its threads at work at that moment, main and
subagent. **A moment with none at work gives no per-agent and no main-alone figure,** where a Claude Code
session's main agent always counts. **An interval with none at work stays in every total of the session:** its self
figures and its count of intervals hold it, and Intervals none at work says how many there were. "Main agent
alone" is one thread at work that is a main thread.

**The JSON's new members,** for a record from 4 alone. Every other member keeps its name and its place:

| Where | Member | What it holds |
| --- | --- | --- |
| `host` | `codex_agents_peak`, `codex_agents_peak_at` | The most Codex threads at work at one sample, whether or not they belong to a session, and the first such sample's time. `null` when no Codex folder was read, and the time also when the peak is 0 |
| Session | `agent`, `shared` | As in `agentspace-footprint` |
| Session | `agents_peak` | The largest divisor at one sample. For Claude Code, its subagents and 1; `null` when the session is joined to nothing |
| Session | `threads` | The sorted IDs of the threads with a turn in a Codex session, and `null` for Claude Code |
| Session, `intervals` | `several_mains`, `none_working` | The intervals with two or more main threads at work and no subagent, and with nothing at work. Both 0 for Claude Code. With the two there were, they add up to the session's intervals |
| `notes` | `codex_folders_missing`, `codex_folder_given` | How many `--codex` folders are not there, and whether any was given |
| `notes` | `codex_sessions_unjoined`, `codex_sessions_guessed` | The Codex sessions joined to no thread, and those joined by working folder and time |
| `notes` | `codex_threads_unjoined` | The threads with a turn in the window that belongs to no session |
| `notes` | `codex_files_unread` | How many files could not be read, name no thread or are compressed (`*.jsonl.zst`). A folder inside that could not be listed counts as one |
| `notes` | `codex_parent_missing` | The subagents with a turn in the window whose main thread's file is not there |
| `notes` | `codex_source_unknown` | The main threads with a turn in the window whose `source` is not a known one |
| `notes` | `codex_turns_repeated`, `codex_turns_dropped` | How many turns were left out in every file read: as repeats of one that is counted, and as copies whose original is not there |
| `notes` | `codex_turns_open` | How many turns in the window have no end |
| `notes` | `codex_lines_malformed` | How many lines were skipped: each is no JSON object, or is of a kind that is used and lacks what is needed from it |

- **A Codex session's `transcript` is `null`, and `subagents` counts its threads that are subagents.** One joined to
  no thread has `[]` for `threads`, and `null` for every figure but its own process's.
- **`subagents_peak` of `host` counts Codex's subagents too,** those of the sessions joined.
- **`sessions_unjoined` and `sessions_naming_none` name Claude Code's sessions alone.**

**The Markdown** has a count of the Codex threads read, the two host figures as columns, and in its
Sessions table the columns Agent, Agents peak, Intervals several mains and Intervals none at work. A Codex
session's Transcript column gives how many threads it has. Each member of `notes` with something to say has
one line in the Notes, after the ones there were. When no folder was read and a Codex session is in the
window, one line says so for the folders and the sessions together.

**The known limits:**

- **A thread is joined to a session of its own by a guess, by folder and time,** and it can be wrong. A note names
  each such session.
- **Two terminals that run alone in one folder can be told apart by time alone.**
- **A `codex exec` that Claude Code ran has no row,** since its processes are that Claude Code session's tools.
  Its thread is counted in the host's Codex agents alone, and that session's tool calls are not divided by
  it. That thread can take the row of any session of its own in the same folder, a terminal's too, when it matches the
  row's folder and time better than the thread that ran there.
- **A session started in another folder than its thread's never joins it,** unless both are in one checkout.
- **A stdio `codex app-server` with a row of its own loses its threads to the shared session** while one is live,
  since their `source` is the same word, `vscode`. That is taken from the reader's rule, and was not seen on a
  real one.
- **A thread keeps the `source` it was made with.** One made by `codex exec` and later resumed in a terminal is in
  no session's row, unless a session of its own fits it. The other way round, a shared terminal's thread
  resumed by `codex exec` goes to the shared session while one is live.
- **A terminal started with `--enable` or `--disable` that changes no feature has a row with its own process
  alone.** Its commands and its threads are in the shared session's row.
- **A turn that waits on a person, for an approval say, is at work.** The files do not say when it waited.

### Codex and the sizing fit

**No figure of Codex enters D131's fit yet** (D197, M4). That fit comes from turns of Claude Code alone, so a
plan with Codex agents is sized by it unchanged. A figure of Codex from these readers MUST NOT be used to size
a host before turns of Codex are measured.

## Measure a new project

**A project's agent measures its own turn by README's
["Measure a turn"](../README.md#measure-a-turn)**, which is not restated here. It gives the
sampler's start, the turn, the stop, the fetch and `agentspace-footprint`, steps 1 to 6. Then it
runs this analysis, which needs the turn's transcripts as well as its record. **Only a turn on a
Linux host can be measured**: agentspace puts no sampler on a Windows host.

1. **Before the turn's agents launch, confirm that the session shows as a session row** (README,
   step 1), and note the box's time at the turn's start and end (README, step 3).
2. **Fetch the record to the laptop** (README, step 5), after the sampler has stopped.
3. **Fetch the transcripts too,** the session's and every subagent's, from the box before the
   lease is released: the session's `<session id>.jsonl` and its `subagents/` folder. Fetch them
   from Claude Code's default `~/.claude/projects/` on the box. This run showed a folder under it
   named for the checkout's path with each `/` turned into `-` (`-home-ubuntu-agentspace` here),
   holding `<session id>.jsonl` and `<session id>/subagents/agent-*.jsonl`. That is what this run
   showed, not a documented rule, so a measurer SHOULD look at the folder names. The run's archive
   of them was 17 files for 1 session and 16 subagents.
   - **A session working in a worktree writes its transcript and its subagents under that
     worktree's own folder**, named for the checkout's folder name followed by
     `--claude-worktrees-<name>`, so the measurer MUST fetch every folder whose name starts with the
     checkout's folder name, not the checkout's folder alone. That is what ItineraryWatch
     v0.1-T01's run showed (#0282), not a documented rule.
   - **When Codex worked in the turn, fetch its rollout files too:** `~/.codex/sessions/`, and
     `~/.codex/archived_sessions/` when it is there, each to a folder of its own beside the transcripts.
     Codex keeps them in folders by date, `<yyyy>/<mm>/<dd>`, and a thread that worked in the turn can have
     been started on an earlier day, so the measurer SHOULD fetch the whole of each folder.
   - **None of these files, Claude Code's or Codex's, MAY be copied into the repo,** quoted at length in a
     repo file, or used as test fixtures. They are conversations, and hold prompts and tool output.
4. **Run the analysis,** on the laptop, from the folder holding the record:

   ```
   uv run --no-project --python 3.15 python C:/Projects/agentspace/box/system/agentspace-agents <run>.jsonl <transcripts folder> [--codex <folder>]... [--from <ISO 8601>] [--to <ISO 8601>] [--json]
   ```

   - **`--codex`** names a folder of Codex's rollout files, once for each folder fetched in step 3. Without
     it, Codex's agents are not counted, and its sessions have self figures only.
   - **`--from` and `--to`** keep the samples inside the window, both ends included, and each MUST
     carry a UTC offset, such as `2026-11-18T06:16:28-08:00`.
   - **`--json`** prints one object, with the keys `run`, `host`, `sessions` and `notes`.
   - **Exit 0, or 2 with a message on stderr** for a missing file or folder, a record with no valid
     start line, or bad arguments.
5. **Read each session's output on its own.** It names the transcript the session was joined to,
   or says none was. A session with none still has its own-process figures, and no per-agent or
   main-agent-alone figure. The `notes` list skipped lines, gaps, clamped differences, any
   transcript or subagent that could not be read or joined, and the ended lines left out. They also
   say which sessions were looked for by working directory and time, which is a guess, which were
   left with no transcript because another session named it, and which named and joined the same one
   while both were live, so that a subagent can be counted in both ("How `agentspace-agents` reads
   the record", above). For Codex they say which sessions were joined to a thread by a guess or to
   none, and which threads belong to no session ("What both readers do with a record from 4", above).
   A figure with a note against it MUST be reported with the note.
6. **Report the measurement's own load apart** from the agents', as this document does: the
   sampler, the connection and any observer.
   - **An observer SHOULD sleep to its next snapshot in one call** (D33), never poll each second.
   - **A baseline SHOULD be taken with the measured session's connection open and the observer
     running, idle,** so the host-against-sessions check can tell them from orphaned work.
7. **State what the turn was,** as the section above does: its project, what it did and how
   heavy, so that nobody reads a spec-writing turn's figures as a compiling turn's.

## Where the figures come from

| Figure | From |
| --- | --- |
| The session's own process, its tool calls, the host and the sampler's overhead | `agentspace-footprint` over `agentspace-v004-t01c`, in the run record's "agentspace-footprint's output for the turn" |
| The connection, the observer and the leftover | The run record's "The host against the sessions" |
| The per-agent and main-agent-alone rows, the subagent peak and the joined counts | `agentspace-agents` over the same record and the turn's 17 transcripts, in its Markdown and `--json` outputs; the two exceptions are named in the text: the 6:16:31.936am start of the peak and the Bash call times |
| The second measured turn's host, session and tool-call figures | `agentspace-footprint` over `agentspace-v005-t01`, in the run record's "agentspace-footprint's output for the run" ([docs/runs/e0.05-t02-s04.md](runs/e0.05-t02-s04.md)) |
| The second turn's times of its peaks, its CPU-seconds, its counts of rows with no tool call and its #0082 check | A short Python over the same record, described in the run record's "How the figures the tool does not give were computed" |
| The second turn's disk, tmpfs and build-output sizes | The architect's notes on card #0102 and PR #52's body, not the sampler: the record holds no disk field |
