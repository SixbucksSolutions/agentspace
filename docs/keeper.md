# The agentspace keeper, reference v0

RFC 2119 keywords; the capitals are load-bearing.

**The reference for the keeper: the program on the laptop that holds the board's forwards on each of a
project's hosts, including several on the same platform (D259 H10), for as long as a lease on that host is ready (D30, D50).** It is written so that the keeper can be rebuilt
without reading any of its code (D20, D34). It names every argument, decision, timing, lock, log
line and exit code, the handshake that starts a holder, when and how the keeper starts the guard
(v0.08, D56), the idle backstop it runs beside its passes (#0297, D130; the proof-of-life check from #0432, D156 T10; on a thread of its own from #0470, D171 G5), and the logon task that
runs the keeper unattended. The reasoning behind each rule is
in [decisions.md](decisions.md), cited as `D<n>`.

**What it does not own:**
- **Every file the keeper reads or writes is [docs/state.md](state.md#the-keepers-files)'s**: its
  path, its format (every field of each JSON file), its bytes (encoding and line ending), its share
  modes and access rules, how it is replaced atomically, who writes it, who reads it, and when it
  is created and removed. So are the path of the task's launcher and the folder of its error log.
  This page says when and why the keeper reads, writes or removes each file, the form of every log
  line, the rotation rule, what holding each lock means, and the launch handshake. The lease state
  file the keeper reads is [docs/state.md](state.md#the-lease-state-file)'s too, and so are the
  host registry, `hosts.json` ([state.md, The host registry](state.md#the-host-registry)), and
  the files of each host's holder
  ([state.md, Another host's holder](state.md#another-hosts-holder)).
- **Which host a lease's connection reaches** is the ProxyCommand's
  ([operator.md](operator.md#the-proxycommand)). The keeper only works out the same answer from
  the same files, to know which holder a lease belongs to ([Hosts](#hosts)).
- **What a lease is, its states and its fields** are [lease-api.md](lease-api.md#the-lease)'s.
- **The ProxyCommand, which every holder's connection runs**, and the token push it may make, are
  [operator.md](operator.md#the-proxycommand)'s.
- **Why only one connection on a host can hold the board's forwards** is D12. Why they need a
  holder at all is stated here, in [The board's forwards](#the-boards-forwards), and the decision
  to keep one is D30.
- **The guard, `agentspace-operator guard`** (D56, D63): what it does, the variables it reads and
  every line it logs are [operator.md, guard](operator.md#guard)'s. Its log, `guard.log`, and its
  lock, `guard.lock`, are [state.md, The guard's log](state.md#the-guards-log)'s and
  [state.md, The guard's lock](state.md#the-guards-lock)'s, and what a live lease is,
  [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon)'s. This
  page says only when the keeper starts the guard, how, with what environment, and what the keeper
  logs for it ([Starting the guard](#starting-the-guard)).
- **What a release does to the lease's ssh clients**, the keeper's holder among them (D59), is
  [driver.md](driver.md) and [lease-api.md](lease-api.md)'s. This page says what the keeper does
  when it finds a holder a release ended ([Release grace](#release-grace)).

## Contents

- [Conventions](#conventions)
- [What the keeper does](#what-the-keeper-does)
- [Command line](#command-line)
- [A pass](#a-pass)
- [Starting a holder](#starting-a-holder)
- [Starting the guard](#starting-the-guard) (v0.08, D56)
- [Watching](#watching) (card #0068)
- [The idle backstop](#the-idle-backstop) (#0297, D130; from #0432, D153 F10, F11, F13, D156 T10, T11)
- [The sign-in's end](#the-sign-ins-end) (#0605, D215 E1 to E3, D216 P7)
- [Waiting leases](#waiting-leases) (#0680, D252 A1, A2)
- [The attention log](#the-attention-log) (#0680, D252 A19)
- [Locks](#locks)
- [Log lines](#log-lines)
- [The installed task](#the-installed-task)
- [Stopping and starting the keeper](#stopping-and-starting-the-keeper)
- [Checking the keeper](#checking-the-keeper) (card #0066)
- [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
- [Open questions](#open-questions)

## Conventions

### Requirements and observations

- **Behavior stated here in the present tense is required of a conforming keeper (MUST)**, except
  where it is marked as today's, as observed, or as a note.
- **A figure from a run on today's laptop or on v0.06's box is an observation, not a requirement.** Each one
  is marked "observed" or sits in a note, and names the run it came from. The observations are: the
  restart 37 seconds after a kill, the task results `0x800710E0` and `0xFFFFFFFF`, a trigger that
  keeps firing across reboot, the board outages measured with and without the release grace, the
  holder that survived only when WMI created it, the claim trials, the launcher's compile time, and
  the desktop app's ssh clearing every forward.
  None binds a rewrite; a check MUST NOT assert one.
- **The sshd bound measured on v0.06's box (about 90 seconds) is a property of that host's sshd**, not of the contract.
  So are the 90 seconds of a Linux host's `agentspace-forwards` service (D191 F4).
  The requirement built on it is the default of `-ReleaseGraceSeconds`, 95, which a conforming
  keeper MUST use when the argument is not given ([Release grace](#release-grace)).
- **A note on where a requirement came from MAY name a story or a decision, and the reader needs
  none of them**: every rule is stated in full on this page.
- **A rule marked "architect's to confirm" is not ruled yet** (v0.08). It is a choice this page's
  drafter made where D56 to D63 and the architect's rulings left the point open. It is written as a
  requirement so a builder has one answer, and once the architect rules it is cited as "architect,
  2026-11-21, for v0.08-T01". **A rule cited that way is ruled**: the dev lead's pins P3 and P4 and
  the keeper's default guard program, here, and pin P15, in conformance.md. **The architect's pin
  P18 ruled every choice this page's drafter made for v0.08's first draft**, and each is cited that
  way, and its pin P19 ruled the two rules added in its review, the start during a wait and the
  bound on the detached start. **The idle backstop's rules cite D153's F10, F11 and F13 and D156's
  T10 and T11 from #0432**, and D130's pins that still hold as "D130, pin Pn"; each binds as
  written. The rulings of v1.0-T03 still cited are cited as "R4 of v1.0-T03". No rule on this page
  is marked "architect's to confirm" now.
  **v0.12's rules for a host per project and platform cite the architect's rulings on the dev
  lead's pins as "architect, 2026-11-26, for v0.12-T01, pin Pn"**, and each binds as written.

### Where it runs

- **The keeper runs on the laptop, which is Windows today**, and this page specifies a Windows
  keeper: Windows processes, a Windows scheduled task, and Windows paths (`%USERPROFILE%`,
  `%SystemRoot%`). A keeper for another laptop OS is out of scope for v0
  ([Q1](#open-questions)).
- **The keeper never talks to a host or to AWS itself.** It reads the lease state file and the host
  registry, and starts and stops local ssh clients, the holders, at most one per host. Everything a
  holder's connection does on the far side goes through the lease's alias and its ProxyCommand.
  - **From v0.08 it also starts the guard (D56), a program that does talk to AWS and to hosts.**
    The keeper starts it as it starts holders, as a separate process that outlives it, and never
    does any of the guard's work itself: it makes no AWS call, connects to no host, stops no
    instance, and never reads what the guard writes ([Starting the guard](#starting-the-guard)).
  - **The one exception is the idle backstop, from #0297 (D130, which changes D56's wording for
    it alone).** For the backstop's check, and for nothing else, a keeper starts the operator, the
    lease CLI and ssh, waits for each, and reads its answer: `status -All`, `status -Host
    <host name> -Quiet`, the read of a running host's proof and `lease release <id> --silent-hour`, and from
    #0432 no `down` (D156 T10; [The idle backstop](#the-idle-backstop)). **It still makes no AWS call and opens
    no connection of its own**: every AWS call and every connection is one of those programs'.
    They run one at a time, each bounded and killed with its tree at its bound, on the check's own
    thread, which holds no pass and no wait (#0470, D171 G5), and never in a one-pass run
    ([When it runs](#when-it-runs)).
  - **And the read of the sign-in's end, from #0605 (D215 E1).** For it, and for nothing else, a
    keeper starts the AWS CLI itself and reads its answers, at most once a day, on a thread of its
    own and never in a one-pass run ([The sign-in's end](#the-sign-ins-end)). The AWS CLI makes the
    one AWS call of it, and the keeper opens no connection of its own.
  - **And the looks at the waiting leases and the boards, from #0680 (D252 A1, A19).** For them, and
    for nothing else, a keeper starts `lease get <id>` for each `pending` lease once a minute, and
    `status -All` at most once every 5 minutes, on a thread of their own and never in a one-pass run
    ([Waiting leases](#waiting-leases)).
- **A host's platform is a parameter of the contract (D4).** Nothing here depends on the host's OS,
  with one exception, marked "v0.06's box" where it appears: the default release grace is derived
  from the sshd keepalive settings measured there, which every host gets from `sync`
  ([Release grace](#release-grace)). What frees a host's ports differs by its OS from v1.13 (D191 F1),
  and the default grace is the same for both.
  - **Each host has a fixed platform** (D259 H1). The
    keeper tells hosts apart by project, platform and hostname ([A host's key and
    name](#a-hosts-key-and-name)), and does for each what it does for any other. It runs the same
    holder command through the lease's alias on every platform, and its trust check, its stop, its
    grace and its lines are the same whatever the host's platform.
    **The holder binds the board's forwards on the host's own loopback on every platform**: on a
    `windows/amd64` host, Microsoft's OpenSSH Server binds a `RemoteForward` there as sshd does
    on Linux (D95), which the v0.12 spike shows live and this page does not specify.
- **The prototype was `scripts/board-holder.ps1`, run by PowerShell 7, with its installer
  `scripts/install-board-holder.ps1` and its task launcher `scripts/BoardHolderLauncher.cs`.**
  They are named here only where a note says where a requirement came from. The rewrite replaced
  all three in v0.06 (#0055, D28) with `agentspace-keeper.exe`, `agentspace-keeper-install.exe`
  and `agentspace-keeper-task.exe`, installed with agentspace's other programs as
  [operator.md, Programs and install layout](operator.md#programs-and-install-layout) says.
  - **Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** The
    cutover that replaced its task and keeper on the laptop was E0.06-T05-S01
    ([the run record](runs/e0.06-t05-s01.md)). **Every note on this page that names the
    prototype is history:** it says where a requirement came from, or what the rewrite replaced.
    None tells a reader to run the prototype, and none binds a program that is built now. What
    binds is the rule each note stands beside, and the rows of
    [Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)
    stay as the record of what the rewrite was built to do differently.

### Words used here

| Word | Means |
|---|---|
| Holder | The ssh client process the keeper starts to hold the board's forwards and, under `-Watch`, the host's request port ([The holder command](#the-holder-command)). |
| Host | A machine leases connect to, identified by project and hostname, with one platform for life (D259 H1): one record of the host registry ([Hosts](#hosts)). |
| A host's key | The host's project, normalized platform (`os/arch`) and hostname ([A host's key and name](#a-hosts-key-and-name)). |
| A host's name | The name in files and logs, such as `foo.linux-arm64.build`. The original hosts keep their short names ([A host's key and name](#a-hosts-key-and-name)). |
| The box | v0.06's host of swimcoach, whose record's stack was named for it. **From v1.0-T05 there is no box** (D128): swimcoach's `linux/arm64` host is a host like any other, named `swimcoach`, and this page names the box only where it records what v0.06 measured or did. v0.06's box files, `board-holder.json` and `board-holder-ssh.log`, are no host's: a keeper MUST NOT read, write, rotate or remove them, and leaves one left behind as it is. |
| Another host | Any host but the one a rule is about, whatever its project and platform. Every host's holder's files carry its host name in their names ([Hosts](#hosts)). |
| A host's leases | The ready leases that are on that host, by [Which host a lease is on](#which-host-a-lease-is-on). |
| With one host | Of a pass: one with exactly one host ([The hosts of a pass](#the-hosts-of-a-pass)). Of a keeper: one whose every pass so far that took a turn had that one host alone. v0.06's keeper and passes had the box alone; a keeper with one host does for it what v0.06's did for the box, but for the `host=` field of [Log lines](#log-lines). |
| Pass | One look at the leases and the holders, and for each host at most one action to make them agree ([A pass](#a-pass)). |
| Keeper | The keeper's program. "A keeper", where this page says one does something, is a run of that program with `-Watch`: a pass every interval, for the life of the process ([Watching](#watching)). `-Watch` is off unless it is given, and the installed task gives it. |
| One-pass run | The keeper's program run without `-Watch`: one pass, then exit. |
| Record | The keeper's record of the holder it started on a host: `board-holder.<host name>.json` for each host ([state.md, Another host's holder](state.md#another-hosts-holder); [A host's key and name](#a-hosts-key-and-name)). "The record" on this page is the record of the host being looked at. |
| Ready lease | A lease whose stored state is `ready` and whose `expires_at` is after the pass time ([Which leases are ready](#which-leases-are-ready)). |
| Trusted holder | A process that a host's record names and that passes every identity check ([Trusting the record](#trusting-the-record)). |
| Tracked holder | The holder a keeper watches on a host between passes: one it started, or one it adopted when a pass logged `kept` for it. A keeper tracks at most one per host, and holds each one's host, PID, creation time, lease ID and alias in its own process. |
| Hold-off | The time during which a keeper starts no holder on one host: the release grace or the backoff, set when a holder there ends, is stopped or fails to start ([Watching](#watching)). Each host has its own. |
| Waiting host | A host on which a keeper's holder was refused because the host is not running, from that refusal until a holder there is seen alive ([A host that is not running](#a-host-that-is-not-running)). It is no hold-off: the keeper tries it at every pass. |
| Launcher | The process a start has created, outside the pass's job, to create the holder and answer the pass ([Starting a holder](#starting-a-holder)). |
| Proven | A tracked holder seen alive by a look at least `-FastFailureSeconds` (60) after the keeper began to track it, or one the keeper adopted, whose age is unknown. A keeper begins to track a holder it started when the pass that started it ends, not when the holder started. |
| Fast failure | A start that did not give a live holder, or a tracked holder that a look found gone, or that a pass logged `lost` for, before it was proven. |
| State folder | `AGENTSPACE_STATE_DIR` when it is set and not empty, else `%USERPROFILE%\.agentspace` (D21; [docs/state.md](state.md#the-keepers-files)). |
| The guard | `agentspace-operator guard`: one run of the operator's command that stops every host no live lease explains (D56; [operator.md, guard](operator.md#guard)). A keeper starts it, and never runs its logic itself ([Starting the guard](#starting-the-guard)). |
| The guard's start | A keeper's start of the guard: due at its first iteration and then once every `-GuardIntervalSeconds` (300), never while `guard.lock` is held, through the detached start (D63; [Starting the guard](#starting-the-guard)). |
| Attempt | Of the guard's start: one that the keeper made or tried and failed. A time the keeper found `guard.lock` held is not an attempt ([When the keeper starts it](#when-the-keeper-starts-it)). |
| The idle backstop | From #0432 the proof-of-life check (D153 F10, F11, F13; D156 T10): a host none of whose proof is under an hour old has every live lease on it released ([The idle backstop](#the-idle-backstop)). Until #0432 it was D122's rule, carried into the keeper by D130, which D153 F13 retired. |
| A check | Of the idle backstop: one run of its steps, due at a keeper's first iteration and then `-IdleIntervalSeconds` (300) after the end of the last one ([A check](#a-check)). It runs on a thread of its own, at most one at a time (D171 G5). It is not a pass, and a pass is not one. |
| A host's proof | The newest of a running host's latest time a Claude Code or Codex session wrote, the newer of its proof file's time and its Codex thread history's (D197 L1, L2), and its live leases' recorded proof, `touched_at` or `created_at` ([A host's proof of life](#a-hosts-proof-of-life)). Terry's input, a line with the human-origin mark, is no longer read from #0432 ([Terry's input](#terrys-input)). |

### What the keeper does with its files

**Every file below is [docs/state.md](state.md#the-keepers-files)'s**: its path, format, bytes,
share modes and access rules. This table says only what the keeper does with it.

| File | The keeper |
|---|---|
| `leases.json` | Reads it at every pass, without a lock, and never writes it ([docs/state.md](state.md#the-lease-state-file)). |
| `hosts.json`, the host registry | Reads it at every pass, without a lock, and never writes or creates it. It never takes `hosts.lock` ([Hosts](#hosts); [state.md, The host registry](state.md#the-host-registry)). |
| `board-holder.json` | v0.06's record of the box. From v1.0-T05 the keeper never reads, writes or removes it, and a pass with one in the state folder is the pass it would be without it (D128). |
| `board-holder.<host name>.json` | One record per host with optional `platform` and `host` members ([state.md, Another host's holder](state.md#another-hosts-holder)). The keeper finds it by its [host name](#a-hosts-key-and-name) and reads, writes and removes it for that host alone. |
| `board-holder.log` | Appends its log lines, for every host ([Log lines](#log-lines)). |
| `board-holder-ssh.log`, `board-holder-ssh.log.1` | v0.06's box holder's log. From v1.0-T05 the keeper never writes, rotates or removes either (D128). |
| `board-holder-ssh.<host name>.log`, `board-holder-ssh.<host name>.log.1` | A host's holder's log, given to that host's holder and rotated by the keeper. From #0514 a keeper also reads the part a holder it started wrote, once that holder is gone (D191 F7; [The holder's log](#the-holders-log); [state.md, Another host's holder](state.md#another-hosts-holder)). |
| `board-holder.lock` | Holds it for the length of a pass ([Locks](#locks)). |
| `board-holder-keeper.lock` | A keeper holds it for its whole life ([Locks](#locks)). |
| `board-holder-launch.<hex>.json`, `.claim`, `.result.json` | The launch request, its claim and its result. Every start writes them, and they exist only while a holder is being started ([Starting a holder](#starting-a-holder)). `<hex>` is the token [docs/state.md](state.md#a-holders-launch-files) defines, new for each start and shared by its three files. |
| `board-holder-launcher-errors.log` | Written by the task's launcher, never by the keeper ([The task's launcher](#the-tasks-launcher)). |
| `guard.lock`, the guard's lock | Beside `hosts.json`, so in `%USERPROFILE%\.agentspace` and never moved by `AGENTSPACE_STATE_DIR` ([state.md, The guard's lock](state.md#the-guards-lock)). A keeper tries it, and closes it at once if it got it, only to learn whether a guard runs, before each attempt of the guard's start. It never holds it beyond that try, its try never creates it or its folder, and it never writes or removes it ([guard.lock: tried, never held](#guardlock-tried-never-held)). A one-pass run never opens it. |
| `guard.log`, the guard's log | Never opened, read, written or removed by the keeper. The guard writes it ([state.md, The guard's log](state.md#the-guards-log); [operator.md, guard](operator.md#guard)). |
| `idle.log`, the idle backstop's log | In the state folder. A keeper appends the check's lines to it, and from #0605 the lines of the sign-in's read, and never reads, rotates or removes it; a one-pass run never opens it ([Its log](#its-log); [The sign-in's end](#the-sign-ins-end); [state.md, The keeper's logs](state.md#the-keepers-logs)). |
| `attention.log`, the log of what needs a look | In the state folder, from #0680. A keeper appends one line when a thing begins and one when it is over. **A keeper reads it back**, whole, once for its looks at the waiting leases and once for its check, so that a new keeper says nothing twice. It never rotates or removes it; a one-pass run never opens it ([The attention log](#the-attention-log); [state.md, The keeper's logs](state.md#the-keepers-logs)). |
| `sign-in-read.json`, the record of the sign-in's read | In the state folder, from #0605. A keeper reads it while its process holds no time of a last read, and replaces it at the end of each read; a one-pass run never opens it ([The sign-in's end](#the-sign-ins-end); [state.md, The record of the sign-in's read](state.md#the-record-of-the-sign-ins-read)). |
| `milestones\`, the milestones copies | A folder in the state folder. From #0432 a keeper never reads, lists, writes, creates or removes it or a file in it (D156 T10, S6); until then its check read every `.json` file in it ([Terry's input](#terrys-input); [state.md, The milestones copies](state.md#the-milestones-copies)). |
| Claude Code's transcripts, `<home>\.claude\projects\` | From #0432 never read, listed, written, created or removed by a keeper (D156 T10, S6); until then its check read them ([Terry's input](#terrys-input); [state.md, Files agentspace reads and never writes](state.md#files-agentspace-reads-and-never-writes)). `<home>` is the keeper's `USERPROFILE`. A running host's transcripts are read through ssh ([A running host's read](#a-running-hosts-read)). |

**The keeper keeps no file for the idle backstop's state either.** Whether a check is under way, and
the time the last one ended, live in the keeper's process alone ([When it runs](#when-it-runs)); `idle.log` is written for
people and is never read back. **Two things are kept.** One is the record of the sign-in's read,
`sign-in-read.json`, which holds the time of the last read and nothing else. The other is what
`attention.log` says has begun and is not over ([The attention log](#the-attention-log)).

**The keeper keeps no file for the guard's start.** The time of its last attempt lives in the
keeper's process alone ([When the keeper starts it](#when-the-keeper-starts-it)), and the guard
needs no launch files: `guard.lock` is its proof of life, as `provision.lock` is a provisioning
run's.

**Every JSON file the keeper writes is replaced atomically
([docs/state.md](state.md#the-keepers-files)).** A replace whose rename finds the file in use,
held by another process without sharing delete or with its deletion pending, is tried again every
50 milliseconds and stops within 5 seconds; any other failure fails it at once. Each failure names
its Windows error code, except `a folder is where the file belongs`, the one failure that carries
no code ([state.md, Replacing a file](state.md#replacing-a-file)).

**One of each of these files serves every host:** `board-holder.log`, the launch files, the two
locks and the launcher's error log. A launch request names the log of the host it starts a holder
on, so the launch files need no host in their names (D55; architect, 2026-11-20, for v0.07-T01).
Only a record and a holder's log are per host.

### Hosts

**From v0.07 (#0047) every project has a host of its own, and the keeper holds one holder per host
(D30, D50).** Until v0.07 every lease was on the box, v0.06's one host, which D128 ended. A keeper
with one host ([Words used here](#words-used-here)) does for it what v0.06's did for the box, but
for the `host=` field of its lines ([Log lines](#log-lines)) and two new ways its pass fails, each with a `failed`
line and exit 1: a host registry that cannot be read ([The order of a pass](#the-order-of-a-pass),
step 5), and a state folder that cannot be listed ([The hosts of a pass](#the-hosts-of-a-pass)).

- **The host registry, `hosts.json`, says which hosts exist and which are `ready`.** Its path,
  form and validity are [state.md, The host registry](state.md#the-host-registry)'s, under the
  `USERPROFILE` of the keeper's own environment. **`AGENTSPACE_STATE_DIR` does not move it**: it
  stays `%USERPROFILE%\.agentspace\hosts.json`, one registry for every state folder, and a keeper
  given another state folder still reads it there.
- **The keeper reads it read-only**: once per pass, whole, without a lock. It MUST NOT write it,
  create it, or take or create its lock, `hosts.lock`, so a pass never waits on the driver or a
  provisioning run, and they never wait on a pass. The registry is replaced atomically, so a
  read sees it as it was before or after any one write.
- **A missing `hosts.json` reads as a registry with no records** (D128, which ends D45's seed):
  no lease is on any host, a pass takes no turn and logs no line, and the keeper holds no board.
- **A registry that cannot be read fails the pass**, as a lease state that cannot be read does
  ([The order of a pass](#the-order-of-a-pass), step 5). It cannot be read when it is not a file
  (a folder, say) or cannot be opened, and when it is not valid by
  [state.md, The host registry](state.md#the-host-registry)'s rules: its bytes, its schema, and
  the rules beyond it, among them that a record's `stack` names its own host (D259 H7)
  (rule 2; D128). Only a missing file reads as no records; a file
  that is not valid never does. **Its `<error>`
  is `the host registry is not valid` for a file that is not valid by those rules, and
  `Windows error <n>.` for one that is not a file or cannot be opened or read**, the number
  alone, never the system's localized text, as a lock's and the state folder's are, so its line
  reads `Host registry could not be read: Windows error <n>.`; an unreadable registry MUST NOT be
  reported as not valid (architect, 2026-11-21, for v0.07-T03, on #0154's review).
- **From v1.06 a host's record MAY hold two members more, `full_run_at` and `fingerprint`**
  (D162 Q2; [state.md, The host registry](state.md#the-host-registry)), which the keeper reads as
  it reads every member and never writes. **The registry's schema is strict, so a keeper program
  built before #0443 cannot read a registry that holds either**: its pass fails with the line the
  bullet above gives for a file that is not valid, `Host registry could not be read: the host
  registry is not valid`, and leaves every holder as it is. **So at #0443's install the keeper
  program MUST be restarted on the new build** ([Stopping and starting the
  keeper](#stopping-and-starting-the-keeper)), on Terry's word typed to the keeper, as soon as the
  install is done, since the first full run of the new operator writes both.
- **Every record names a host by its `project`, platform and hostname**, swimcoach's included (D128).
  The keeper names a host so
  ([A host's key and name](#a-hosts-key-and-name)). A host is never named by its stack or its
  instance in anything the keeper writes.
- **Another host whose state is not `ready` (`creating` or `failed`) has no lease on it**
  ([Which host a lease is on](#which-host-a-lease-is-on)). The keeper never starts a holder on such
  a host, and stops one that runs there, which only a person's edit of `hosts.json` can bring
  about (D48; [Stopping a holder](#stopping-a-holder)). A ready lease that is on no host of its
  own is on no host at all, on every platform (architect, 2026-11-26, for v0.12-T01, pin P13;
  D128, which ends D55's last row's fall back to the box; [Which host a lease is
  on](#which-host-a-lease-is-on)).

### The quick start, as the keeper reads it

**From v1.06 a provisioning run on a `ready` host MAY be a quick start** (D160 L2, D162): it starts
the host, waits for it, records it `ready` and places that host's pending leases, and sends the
host nothing. **The keeper's behavior is not changed by it, beyond the restart above**: the record stays `ready` throughout, a
run never takes it out of `ready` (D48), and the keeper reads the two new members as above and
never writes them. What a person reads is the host's `provision.log` ([operator.md, provision, Its
log](operator.md#provision)):
- **`quick begun`, then `start done`, `record done`, step 9's lines and `run done`, with no
  `deploy` line,** is a quick start. **From v1.13 a `quick warning reason=<message>` line after `quick begun`
  says that AWS refused its patch check** (D195 R5): the host was still recorded `ready`, without knowing that
  its boot patch run had finished. A lease on a host it serves is meant to be `ready` in under
  2 minutes (D160 L2's done-when), and a full run takes several.
- **`quick resize type=<type>`, then `deploy done` and a quick start's lines, from v1.19,** is a run that only changed the
  host's size (#0648, D244 B4; [operator.md, A changed size](operator.md#a-changed-size)). **`quick failed` right after its
  `deploy done`**, with `The deploy left another instance or another type.` or the registry's message, is one that went on in full.
- **`quick skipped reason=<reason>`, then the full run's lines,** is a full run and says why. The
  ten reasons are [operator.md's](operator.md#provision): a type that is not recorded or not in the map, from v1.19 a GPU that is not the one
  asked for, a last full run 7 days old or
  more, one of the five parts that differs, or a fingerprint that could not be made. **A part that
  differs is expected after a change to what agentspace sends a host**, such as a new operator, and
  the first full run after it records the new fingerprint.
- **`The localswim checkout has uncommitted changes.`, or `The fingerprint could not be made:
  <message>.`, on every run of a `ready` host means every run is a full run** until the cause is
  gone (D162 R3): a localswim checkout, `C:\Projects\localswim`, with an uncommitted change that
  counts makes no fingerprint, and each run is full until no such change is left. An untracked path
  Go never builds, such as `.worktrees/`, does not count
  ([operator.md](operator.md#the-quick-start), D171 G8).
- **A live check of the quick start MUST begin by reading `git status --porcelain` in that
  checkout** (D162 R3): an entry that counts under that rule is the reason the run would be full.
- **`quick failed reason=<message>`, then the full run's lines,** is a quick start whose start
  failed. The run went on in full, under the same lock (D162 Q6). **As the run's last line, after a `start full`
  one,** it is a start AWS had no host free for, which ends the run (from v1.15; [operator.md, No
  capacity](operator.md#no-capacity)).
- **A run with no `quick` line** is one of these, and each goes on in full:
  - a run on a record that was not `ready`;
  - a run on a `ready` record that holds no fingerprint, whose fingerprint was made, so its first
    full run records one;
  - a run on a record that holds a fingerprint, whose choice could not take the lease state lock
    or read the lease state file or the registry ([operator.md, Its log](operator.md#provision)).

  **A full run records the fingerprint only once it succeeded and its set-up logged `setup
  done`**, so a host whose last full run did not do both has none.

### A host's key and name

**The keeper MUST group leases by project, platform and hostname** (D259 H1, H5, H10).
Two hosts of one project can run the same platform. Each has its own holder, proof of life,
release grace and log files for ssh. Neither host's leases count toward the other's lifetime.

- **The platform** is the normalized `os/arch`. The keeper supports `linux/arm64`, `linux/amd64`
  and `windows/amd64`. A missing platform in a registry or holder record means `linux/arm64`.
- **The hostname** is the `host` member. When absent in a lease, registry or holder record it
  means the original host of that platform. An explicit default has the same meaning.

  | Platform | Original hostname | Original name in files and logs for project `foo` |
  |---|---|---|
  | `linux/arm64` | `architect` | `foo` |
  | `linux/amd64` | `architect-amd64` | `foo.linux-amd64` |
  | `windows/amd64` | `gpu-desktop` | `foo.windows-amd64` |

- **The host name in files and logs** is the original name above for each default, and
  `<project>.<os>-<arch>.<hostname>` for every other host (D259 H7). For example, the
  `build` host of `foo` on `linux/arm64` has record `board-holder.foo.linux-arm64.build.json`,
  log `board-holder-ssh.foo.linux-arm64.build.log` and log field `host=foo.linux-arm64.build`.
  The same name identifies the host's folder and operator alias.
- **The keeper MUST write `platform` only off `linux/arm64` and `host` only for a nondefault
  hostname** in [the holder record](state.md#the-holder-record). A record whose platform or
  hostname differs from its file's after applying defaults is invalid. The keeper MUST remove
  the record without acting on the process it names ([Trusting the record](#trusting-the-record)).
- **No rule sorts hosts by their key** (architect, 2026-11-26, for v0.12-T01, pin P46). Wherever the keeper walks the hosts the registry holds, it walks them in
  `hosts.json`'s file order, which is the order they were made in, since a writer appends a new
  record at the end and never reorders the file: every host in the order of its record (D128). That covers the turns of a pass and the looks of a keeper
  ([The hosts of a pass](#the-hosts-of-a-pass), [Watching](#watching)). A host the registry does
  not hold, and the rotation of the holders' logs, which comes before the registry is read, keep
  the ordinal order of the host name, as v0.11 kept that of the project
  ([The holder's log](#the-holders-log)).

### Times

- **Every time in a line of `board-holder.log` is UTC, in the form `YYYY-MM-DDTHH:MM:SSZ`**,
  truncated to the whole second. These are machine-readable and keep that form. The task
  launcher's error log is not the keeper's, and has its own form
  ([The launcher's error log](#the-launchers-error-log)).
- **Durations on this page are in seconds, and MUST NOT be measured on local time**, so a change
  of the laptop's time zone moves nothing.
- **Which clock (D35; B-40; [Q17](#open-questions), closed).**
  - **The launcher's deadline is a UTC time**, written into the launch request and compared with
    the UTC clock by the launcher, since two processes read it
    ([The handshake](#the-handshake)).
  - **Every other duration is measured on one clock that local time and the time zone never
    move.** That covers the 60-second proof of a holder, the waits for a lock and for a launch
    result, the 10-second bound on a create call, the interval, the backoff and the grace. That
    clock MAY be the UTC clock or a monotonic clock. It SHOULD count the time the laptop spends
    asleep or hibernated, because a host ends a dead session on the host's own time, so the
    grace is about time that passed on the host.
  - **Across a laptop sleep, a wait MAY end at once on waking, or run on for its remaining
    seconds.** Neither breaks a rule here: no wait ends before its seconds have passed on the clock
    it uses, and the pass after it starts a holder if a lease is ready. A check MUST NOT depend on
    which.
  - **A step of the UTC clock, set by hand or by a time sync, MAY end a duration measured on it
    early or late, by the size of the step.** A build that measures on a monotonic clock is not
    moved by one, and a build MAY measure on either. No guarantee on this page rests on a clock:
    - **A start still gives at most one holder, recorded or reported**, because the claim file
      decides that, never a time ([The handshake](#the-handshake)).
    - **A launcher that reads its deadline as passed, rightly or not, starts nothing**, and the
      start fails and is tried again by a later pass.
    - **A grace or a backoff cut short costs at most one holder that fails on
      `ExitOnForwardFailure`**, which the backoff then spaces out. One that runs long delays the
      next start by the size of the step, and no longer.
    - **A check MUST NOT step the clock**, and MUST NOT depend on what a step does.
  - **Today:** the proof, the deadline and every bounded retry are on the UTC clock. The interval,
    the backoff and the grace are relative waits, which on Windows may not count sleep (not
    observed).

## What the keeper does

**A desktop-app session on a lease needs the board, and the app's own connection never carries the
board's forwards** (card #0042). The Claude desktop app was observed to start its ssh with
`-o ClearAllForwardings=yes` (D12, E3.03), so a lease alias's forwards never apply to its
connection, and an agent in a desktop-app session reaches the board only while some other
connection on the laptop holds them. The keeper supplies them: while a lease on a host is ready, it
keeps one holder running on that host through a ready lease's alias
([The board's forwards](#the-boards-forwards)).

- **One holder per host (D30, D50; [Q2](#open-questions), closed).** Only one connection on a host
  can bind the forwards (D12), so a host has at most one holder. Each host binds the board's ports
  on its own loopback, so holders on two hosts never contend, and the keeper runs them side by
  side. Each pass groups the ready leases by their host ([Hosts](#hosts)), and does for each host
  what v0.06 did for the one box. **Each group has the full [host key](#a-hosts-key-and-name).**
- **On each host it holds through that host's ready lease that expires last**, ties going to the
  lowest lease ID, so the holder lives as long as any of the host's ready leases does and is moved
  as rarely as possible ([Which lease](#which-lease)). A holder already running through one of the
  host's ready leases is kept, even when another expires later.
- **A failure on one host never stops another host's holder**: each host has its own record, its
  own backoff and its own release grace ([A pass](#a-pass), [Watching](#watching)). A host's
  backoff or grace never delays a start, keep or stop on another host that was in the keeper's last
  pass. The one delay it can cause is to the first start on a host that was not
  ([The keeper's wait](#the-keepers-wait); [Q23](#open-questions)).
- **It stops a holder whose lease is no longer ready on its host**, at the first pass at or after the lease's
  `expires_at` or its release, so a holder outlives its lease by at most about one interval and a
  pass (D30). A holder whose host a person's edit or removal of `hosts.json` has left without a
  `ready` record is stopped the same way, by the first pass that reads the edit; that edit is the
  one way a host leaves `ready` (D48; [The order of a pass](#the-order-of-a-pass)). The next pass, not the same one, starts a
  holder on that host for another of its ready leases. A holder
  whose record was dropped is the exception: no pass stops it
  ([Trusting the record](#trusting-the-record)).
  - **From v0.08 a release ends the holder itself** (D59, as D63 changed it): `agentspace lease
    release` ends every ssh client of the lease's alias on the laptop, the holder included, except
    [when the host itself asks](#requests-from-a-host). The
    keeper then finds the holder gone, as if it had ended by itself, and waits the release grace
    before the next start on that host ([Release grace](#release-grace)). It stops a holder of a
    released lease only when the release did not end it. Expiry is unchanged: the keeper's stop is
    what ends a holder whose lease expired.
- **A keeper starts the guard (D56)**, at its first iteration and then once every 300 seconds,
  never while a guard runs, so that a host no live lease explains is stopped without anyone asking
  ([Starting the guard](#starting-the-guard)). A one-pass run does not.
- **A keeper runs the idle backstop's check (D130; from #0432, D153 F10 and D156 T10)**, at its
  first iteration and then 300 seconds after the end of the last one, on a thread of its own beside
  the passes (D171 G5): a host none of whose proof is under an hour old has every live lease on it
  released ([The idle backstop](#the-idle-backstop)).
  A one-pass run does not.
- **A keeper says a week ahead when the AWS sign-in ends (D215 E1 to E3)**: it reads that end at
  most once a day, beside the passes, and writes its line to `idle.log`
  ([The sign-in's end](#the-sign-ins-end)). A one-pass run does not.
- **A keeper tries each waiting lease again (D252 A1)**: once a minute it asks `lease get` for each
  `pending` lease, beside the passes, and that call starts a try at the lease's host when one is due
  ([Waiting leases](#waiting-leases)). A one-pass run does not.
- **A keeper says what needs a look (D252 A19)**: a lease that has waited for 15 minutes, a host that
  could not be read for as long, and a host that runs with no board connection for as long, each with
  one line in `attention.log` when it begins and one when it is over
  ([The attention log](#the-attention-log)). A one-pass run does not.
- **It MUST NOT stop a process it did not start.** A recorded PID is trusted only when the
  process's start time and command line match the record ([Trusting the record](#trusting-the-record)).
- **The holder MUST outlive whatever started it**: the pass, the keeper, an agent's tool call and
  the scheduled task ([Starting a holder](#starting-a-holder)). So a keeper that dies leaves the
  board held, and the next keeper adopts the holder by its record.
- **It retries with backoff, never in a tight loop (D14)**, and waits out a host's release of a
  dead holder's forwards before it starts the next one there ([Watching](#watching)).
- **It never starts a host (D252 A10, from v1.20)**: a holder's connection may not start one that is stopped, so a
  host that stopped itself, or was stopped by hand, stays stopped until a session connects or a lease
  asks for it. The keeper says once that it waits, tries at every pass, and has the board back within
  about a minute of the host being up, with two exceptions ([A host that is not running](#a-host-that-is-not-running)).
- **One keeper runs at a time per state folder** ([Locks](#locks)), started at logon and again
  within about a minute of a crash by a scheduled task ([The installed task](#the-installed-task)).

**Why a keeper, rather than the ProxyCommand or `lease create`, starts the holder** is D30: a
holder started by either would die with the process tree that started it, or outlive it with
nobody tracking it, and neither can stop it when a lease expires.

### The board's forwards

- **The lease's alias carries the board's forwards** ([lease-api.md](lease-api.md#the-credential)).
  The desktop app connects with all forwards cleared, so they never apply to its connection. The
  holder connects through the same alias without clearing them, so the holder's connection is the
  one that binds them on the host. The keeper's own process accepts requests on loopback under `-Watch`.
- **Another connection through any alias on the host may hold the forwards instead**, such as an
  interactive `ssh <alias>`. The board then works through that connection, and every holder the
  keeper starts meanwhile exits at once under `ExitOnForwardFailure`. Each is a fast failure, so
  the keeper retries with backoff, every `-BackoffMaxSeconds` (300 by default) once the backoff is
  at its longest, for as long as the other connection holds them. When that connection closes, the
  board is down until the keeper's next start succeeds: up to one backoff, plus the host's release
  of that session if it did not close cleanly.
- **A holder whose connection never comes up ends itself after about 120 seconds**
  (`ConnectTimeout`; [The holder command](#the-holder-command)), and the keeper starts another
  after the release grace ([Fast failures and backoff](#fast-failures-and-backoff)). The board is
  down on that host until a holder connects.

### Requests from a host

RFC 2119 keywords apply (D261 G2, G3, G6 and D262 P1 to P4).

- **A watching keeper MUST bind one listener per host on the laptop's IPv4 loopback.**
  The holder adds `-R 127.0.0.1:53148:127.0.0.1:<port>` immediately before its alias.
  The listener knows the caller from [the port's claim](state.md#the-holder-record).
  For both start and adoption, the lease alias MUST match the project and ID and MUST NOT
  resolve to another ready host, even through a second lease with an inconsistent stored alias.
  A single pass starts a board connection alone and leaves a matching watched holder alone.
- **A restart MUST reuse each trusted holder and its recorded port** while its lease and alias
  still match and the port is still claimed for this host and free. The holder keeps its connection.
  A missing port, lost claim or busy port means a replacement, with the usual stop checks and release
  grace. Only one such host moves over at a time. The next waits for the preceding start attempt or
  the end of that host's ready leases. Failure to bind for a start gives
  `The holder could not be started: Its listener could not be opened.`
- **One JSON object and LF MUST fit in 65,536 bytes.** Only `{"v":1,"args":[...]}` with string
  arguments and `{"v":1,"ssh":{"host":"<hostname>","command":"<command>"}}` are accepted.
  A malformed line or HTTP request gets no answer and starts nothing. Each listener admits up to
  16 requests at once and 60 in a rolling minute. A refusal past either limit gives exit 69.
  Each host has its own accept loop and each request its own workers and bounded queues.
- **Each frame MUST have one kind byte and a four-byte big-endian length, then up to 65,536 bytes.**
  The laptop sends an empty `k` and MUST wait for an empty `i` before starting anything.
  Each handshake read has ten seconds. A refusal can send error output and an exit code instead.
  The host sends input in `i` frames and ends it with an empty `e`. The laptop sends output in
  `o`, errors in `r`, an empty `k` every ten seconds and finally `x` with a four-byte big-endian exit code.
  When the child blocks its input pipe for half a second, an extra `k` every half second checks
  for a disconnect behind the queued input. A slow reader has no write deadline after the handshake.
- **The keeper MUST pass the words unchanged to the adjacent `agentspace.exe`** after
  `--asked-by <host name>`, without a shell. For `ssh` it MUST find a live ready lease of the
  caller's project by hostname, checking again after the handshake. A missing host and another
  project's host give the same `not_found`, exit 3. Windows OpenSSH gets
  `-T -o ClearAllForwardings=yes -- <alias> <command>`, with the command as one argument.
  The `--` keeps a leading `-o` in the remote command.
- **A host releasing or resizing a lease on itself MUST get the reply through its holder** (#0738).
  The driver leaves the clients alone. Before the keeper stops a trusted holder it MUST close
  admission on that host's matching listener and give the requests already there up to 15 seconds
  in all to finish. For release and resize the listener writes the exit frame and waits for the
  host to close its end. That wait has the same 15-second bound and cannot extend the stop deadline.
  This lets ssh carry the last frame across the forward. A host resizing itself with `--wait`
  gets the replacement after the first poll and a warning, since a restart ends its connection.
- **A disconnect MUST end ssh and its job at once.** A CLI can lose its own holder as it
  releases or resizes the caller. The keeper MUST keep its slot and drain and discard its output
  for up to 60 seconds, ending the job if still running then. A detached provisioning run or
  stop started through WMI continues. Each valid request appends one line to `asked.log` in the state folder,
  `<time> host=<host name> command=<label> exit=<code> ms=<milliseconds>`. Only a fixed command
  label or `other` goes there. No argument, lease ID or command output MAY appear.

## Command line

```
<keeper> [-SshExe <full path>] [-Now <YYYY-MM-DDTHH:MM:SSZ>]
<keeper> -Watch [-SshExe <full path>] [-IntervalSeconds <n>] [-MaxPasses <n>]
         [-BackoffBaseSeconds <n>] [-BackoffMaxSeconds <n>] [-ReleaseGraceSeconds <n>]
```

**`<keeper>` stands for the keeper's program, `agentspace-keeper.exe`, a console program in the
install folder** ([operator.md, Programs and install layout](operator.md#the-programs)), which a
person runs as `agentspace-keeper`. Its usage lines and messages name it `agentspace-keeper`,
whatever path started it. It keeps the single-dash arguments below
([operator.md, Argument style](operator.md#argument-style)). It has no help: `-h`, `--help` and
`-?` are unknown arguments ([Usage errors](#usage-errors)). Note on where this came from: the
prototype's entry point is `pwsh -NoProfile -File <checkout>\scripts\board-holder.ps1`, and its
messages name it `board-holder.ps1`. A check MUST NOT depend on which of the two names a message
prints.

- **Argument names are matched exactly, without regard to case.** The prototype also ignores one
  `:` at the end of a name (`-Watch:`); the rewrite MAY, and a caller MUST NOT depend on it.
- **Every argument but `-Watch` takes one value, the next argument.** A next argument that is
  missing, empty, all whitespace, or starts with `-` is no value.
- **There are no positional arguments.**

| Argument | Value | Default | Applies to | Meaning |
|---|---|---|---|---|
| `-SshExe` | A full path | `%SystemRoot%\System32\OpenSSH\ssh.exe`, with the value of `SystemRoot` written out (D35, A-24; below) | Both | The ssh client the holder runs. It MAY be a `.cmd` or `.bat`, which a check uses as a stub ([Checking the keeper](#checking-the-keeper)). A pass MUST be run with the same `-SshExe` as the pass that started the holder, or the holder is untrusted ([Trusting the record](#trusting-the-record)). |
| `-Now` | `YYYY-MM-DDTHH:MM:SSZ` | The current second | One pass | The pass time: which leases are ready, and the time on the pass's line. For checks. |
| `-Watch` | None | Off | | Run as a keeper ([Watching](#watching)). |
| `-IntervalSeconds` | 1 to 86400 | `30` | `-Watch` | The wait after each pass, and the floor under every wait. |
| `-MaxPasses` | 1 to 86400 | No limit | `-Watch` | Exit 0 after this many passes, and after the end of the idle backstop's check, when one is under way then ([The keeper's end](#the-keepers-end); D172 K8). For checks. |
| `-BackoffBaseSeconds` | 1 to 86400 | `30` | `-Watch` | The backoff after the first fast failure in a row. |
| `-BackoffMaxSeconds` | 1 to 86400 | `300` | `-Watch` | The longest backoff. MUST NOT be less than `-BackoffBaseSeconds`. |
| `-ReleaseGraceSeconds` | 1 to 86400 | `95` | `-Watch` | The wait after a tracked holder ends ([Release grace](#release-grace)). |
| `-FastFailureSeconds` | 1 to 86400 | `60` | `-Watch` | Hidden, for checks only: how long a tracked holder must have lived to be proven. It is not in the usage text. |
| `-GuardIntervalSeconds` | 1 to 86400 | `300` | `-Watch` | Hidden, for checks only: the least time between two attempts of the guard's start ([When the keeper starts it](#when-the-keeper-starts-it)). It is not in the usage text. D63 pins 300 seconds; the argument exists so a check can see a second attempt without waiting 5 minutes (architect, 2026-11-21, for v0.08-T01, pin P18). |
| `-IdleIntervalSeconds` | 1 to 86400 | `300` | `-Watch` | Hidden, for checks only: the least time from the end of one check of the idle backstop to the start of the next, however long that check ran ([When it runs](#when-it-runs); pin P8; D172 K8). It is not in the usage text. `-IdleSeconds`, `-IdleWarnSeconds` and `-ResidentSeconds` are removed from #0432, and each is an unknown argument ([Its arguments](#its-arguments); D156 T10). |

**A number is a whole number from 1 to 86400**, written in decimal digits only: no sign, no
blanks, no separators. Leading zeros are allowed.

**`-SshExe`'s default is the value of the `SystemRoot` variable in the keeper's own environment,
then `\System32\OpenSSH\ssh.exe`** (D35). That one variable is its only source, the same one the
lease CLI reads for the system folder ([docs/state.md](state.md#the-alias-file)).
- **It is `C:\Windows\System32\OpenSSH\ssh.exe` on every machine seen.**
- **When `-SshExe` is not given, the default is checked like a value that was**
  ([Usage errors](#usage-errors), check 5). So with `SystemRoot` missing or empty, the default is
  not a full path, and the run ends with that usage error.
- **This is not the `<System32>` of [The holder command](#the-holder-command)**, which is the
  system folder as Windows reports it, and is not read from the environment. The two name the same
  folder unless the keeper's environment was changed.
- **Note on where this came from:** the prototype's default is the fixed text
  `C:\Windows\System32\OpenSSH\ssh.exe`, which differs only on a machine whose Windows folder is
  elsewhere
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

**The prototype also accepts a hidden `-Launch <request path>`**, which runs it as the launcher of
[Starting a holder](#starting-a-holder), and exits 0 when it has answered. It is internal: nothing
outside the keeper MUST call it, a conformance check included (D30). The rewrite MUST start every
holder through a launcher and the launch files ([Starting a holder](#starting-a-holder)), and MAY
make its launcher another program, or tell it the request's path another way.
- **`-Launch` is not part of the interface, in the prototype or in a rewrite.** A build whose
  keeper program is also its launcher MAY accept it, or any other hidden argument of its own, and
  what that argument does with a bad value is the build's.
- **A build that does not use it MUST treat it as any unknown argument**
  ([Usage errors](#usage-errors), check 1). A check MUST NOT pass `-Launch` at all, so it sees
  neither case.

### Usage errors

**A usage error writes three lines to stderr, logs nothing, and exits 2:** `agentspace-keeper:
<message>`, then the two usage lines:

```
Usage: agentspace-keeper [-SshExe <full path>] [-Now <YYYY-MM-DDTHH:MM:SSZ>]
       agentspace-keeper -Watch [-SshExe <full path>] [-IntervalSeconds <n>] [-MaxPasses <n>] [-BackoffBaseSeconds <n>] [-BackoffMaxSeconds <n>] [-ReleaseGraceSeconds <n>]
```

The prototype writes `board-holder.ps1` in place of `agentspace-keeper`, in all three lines.

**Checks run in this order, and the first that fails is the one reported.** `<Name>` is the
argument's name as this page spells it (`-SshExe`, not the caller's spelling); `<raw>`, `<value>`
and `<path>` are what the caller gave.

| # | When | Message |
|---|---|---|
| 1 | An argument that is not a known name, taken left to right | `Unknown argument '<raw>'.` |
| 1 | A name given twice, `-Watch` included | `-<Name> is given twice.` |
| 1 | A name with no value | `-<Name> needs a value.` |
| 2 | A `-Watch`-only number given without `-Watch` | `-<Name> is for -Watch.` |
| 2 | A number that is not a whole number from 1 to 86400 | `-<Name> '<value>' is not a whole number from 1 to 86400.` |
| 3 | `-Now` with `-Watch` | `-Now is not allowed with -Watch.` |
| 4 | `-BackoffMaxSeconds` less than `-BackoffBaseSeconds`, defaults included | `-BackoffMaxSeconds is less than -BackoffBaseSeconds.` |
| 5 | `-SshExe` not a fully qualified path | `SshExe '<path>' is not a full path.` |
| 5 | `-SshExe` holding a `"` | `SshExe '<path>' holds a quote.` |
| 5 | `-SshExe` a `.cmd` or `.bat` whose path holds a `%` | `SshExe '<path>' is a batch whose path holds a percent sign.` |
| 6 | `-Now` not exactly `YYYY-MM-DDTHH:MM:SSZ`, or not a real time | `-Now '<value>' is not a time in the form YYYY-MM-DDTHH:MM:SSZ.` |

**Check 1 is one scan of the arguments, left to right, which ends at the first failure.** At each
argument it asks, in this order: is it a known name, was that name given before, and, for every
name but `-Watch`, is the next argument a value. A value is then skipped, and is never read as a
name. So `-Watch -Watch -Bogus` gives `-Watch is given twice.`, and `-IntervalSeconds abc -Bogus`
gives `Unknown argument '-Bogus'.`, since check 1 ends before check 2 begins.

**Check 2 takes the numbers one at a time, in the argument table's order** (`-IntervalSeconds`,
`-MaxPasses`, `-BackoffBaseSeconds`, `-BackoffMaxSeconds`, `-ReleaseGraceSeconds`,
`-FastFailureSeconds`, `-GuardIntervalSeconds`, then, from #0297, `-IdleIntervalSeconds`; D130,
pin P5, as D156 T10 left it), skipping any not given (B-45). For each, without `-Watch` it reports `is
for -Watch`, and with `-Watch` it checks the value. The first failure is reported. So
`-IntervalSeconds abc` without `-Watch` gives `-IntervalSeconds is for -Watch.`, and
`-Watch -MaxPasses abc -IntervalSeconds 0` gives `-IntervalSeconds '0' is not a whole number from 1
to 86400.`

**Whether `-SshExe` exists is not a usage error**; it is the pass's concern, and fails a start
([Starting a holder](#starting-a-holder)). A `"` or a batch's `%` is refused rather than escaped,
because it would end a quoted path early, or be expanded by cmd.

### Exit codes

| Exit | One pass | `-Watch` |
|---|---|---|
| 0 | The pass ran, whatever each host's action, `failed` starts and stops included; or it was skipped because another pass held `board-holder.lock` | `-MaxPasses` passes ran, and a check of the idle backstop under way then has ended ([The keeper's end](#the-keepers-end)); or another keeper holds `board-holder-keeper.lock` |
| 1 | The lease state or the host registry could not be read, the pass or any host's turn met an error it does not handle, or a line of the pass or of any host's turn could not be logged | `board-holder-keeper.lock` could not be taken for a reason other than another keeper holding it; or an error before the first pass |
| 2 | A usage error | A usage error |

**The architect ruled these on 2026-11-17 (D30).** A `failed` start or stop exits 0, because the
pass ran and logged what happened; the next pass tries again.

- **A keeper never exits for an error once its loop has started** ([Watching](#watching)). Only
  `-MaxPasses`, a usage error, the keeper lock, or the process being killed ends it.
- **The guard's start never changes an exit code**: an attempt that fails is logged and the keeper
  goes on, and what the guard itself does or how it exits is never seen by the keeper
  ([What a failed start changes](#what-a-failed-start-changes)).
- **The idle backstop never changes an exit code** (D130, pin P0): a check that fails, releases or
  meets an error writes its line to `idle.log` and the keeper goes on, and no exit code of a
  program the check runs is ever the keeper's ([What a check changes](#what-a-check-changes)). A
  check the keeper's end cuts short changes none either ([The keeper's end](#the-keepers-end)).
- **The read of the sign-in's end never changes an exit code** either, whether it fails, writes a
  line or is cut short ([The sign-in's end](#the-sign-ins-end)). Nor does a look at the waiting
  leases ([Waiting leases](#waiting-leases)).
- **An error before the first pass, such as a state folder that cannot be created, ends any run
  with exit 1 and nothing logged**, since there may be nowhere to log. The prototype then prints its
  runtime's error record on stderr; the rewrite SHOULD print one line starting with its own name
  instead. For a state folder that cannot be created it is
  `agentspace-keeper: The state folder '<path>' could not be created: <error>` (architect,
  2026-11-19, for E0.06-T01-S06).
- **A record the pass cannot remove** (architect, 2026-11-19, for E0.06-T01-S06): one that was
  valid and failed items 2 to 4 of [Trusting the record](#trusting-the-record) ends the pass with
  `failed lease=- alias=- pid=- reason=The pass stopped on an error: The record could not be
  removed: <error>` and exit 1; after a stop, the failed removal is not reported, the line stays
  `stopped`, and the next pass removes the record, which then names no running holder. **From
  v0.07 it ends only that host's turn**: its line carries the host's `host=` field, the pass goes
  on to the next host, and the one-pass run exits 1 at its end
  ([The order of a pass](#the-order-of-a-pass); card #0144, "a failure on one host never stopping
  another's holder"). **A record that is not valid and cannot be removed changes no exit and adds
  no line** (D134, R4; [Trusting the record](#trusting-the-record), item 1): the turn goes on as
  with no holder, and the next pass tries the removal again.

### Streams and environment

- **Every line the keeper logs is also written to stdout**, as it is logged
  ([Log lines](#log-lines)). Usage errors go to stderr only. Nothing else is written to either.
  **The idle backstop's lines, and the sign-in read's, go to `idle.log` alone**, never to stdout or
  to `board-holder.log` ([Its log](#its-log)), so a check that reads a keeper's stdout or
  `board-holder.log` line for line sees no line of either. The lines of `attention.log` go there
  alone too ([The attention log](#the-attention-log)).
  Under the installed task, the keeper's stdout and stderr reach no one, so `board-holder.log` is
  the only record of what it did ([The task's launcher](#the-tasks-launcher)).
- **The keeper reads no stdin.**
- **The keeper's, the task launcher's and the installer's `main` MUST each set the process's error
  mode to `SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX` first, before they start or open
  anything** (#0225, D81): a process at error mode 0 (one started hidden, say) that starts a file
  that is not a program would otherwise wait at a modal "Unsupported 16-Bit Application" dialog
  for a person, and its children inherit the mode.
- **The keeper's `main` MUST turn Windows' execution-speed power throttling off for its own process,
  beside the error mode and before it knows its role**, so in the launcher's role too (D161 P1,
  D171 G6, #0470). Windows runs a program throttled when no foreground app owns its tree, as a
  program that Windows Management Instrumentation (WMI) creates is. Measured on the laptop on
  2026-12-15, fixed work in such a program took 4.2 times as long as by hand, and 1.2 times with the
  throttling turned off. **The state is not inherited**, so each process sets its own or has it set
  by its starter:
  - Each program of the idle backstop's check, by the keeper, while it is still suspended
    ([Its programs](#its-programs)).
  - The holder, by the launcher, while it is still suspended ([The handshake](#the-handshake)).
  - The guard, an operator, by itself ([operator.md](operator.md)).
  - A failure to set it is ignored, with no line: the program runs as it would have.
- **`AGENTSPACE_STATE_DIR`**, when set and not empty, names the state folder; a check MUST set it
  to a throwaway folder ([Checking the keeper](#checking-the-keeper)). The keeper creates the state
  folder if it is missing.
- **`USERPROFILE`**, as the keeper's own environment has it, names the holder's working folder,
  the folder of the host registry as [state.md](state.md#the-host-registry) places it
  ([Hosts](#hosts)), and, with `AGENTSPACE_STATE_DIR` unset, the state folder. **When it is unset or empty, the keeper
  MUST end before its first pass, whether or not `AGENTSPACE_STATE_DIR` is set**, since a holder
  needs its working folder: exit 1, nothing logged, and the one line
  `agentspace-keeper: USERPROFILE is not set, so there is no home folder.` on stderr, after the
  usage checks (architect, 2026-11-19, for v0.06, gaps FA-18 and FB-19). The pass writes that folder's path
  into the launch request, so the holder starts in the keeper's `%USERPROFILE%` even when the
  logon environment's differs, as under a check. The path is all that reaches the holder: the
  `USERPROFILE` variable the holder itself sees is the logon environment's, below.
- **The holder MUST run with the user's logon environment, never with the keeper's** (D35; B-41;
  [Q4](#open-questions), closed). So MUST the launcher that creates it
  ([Starting a holder](#starting-a-holder)). **The holder's has one variable more,
  `AGENTSPACE_NO_START=1`**, below.
  - **The logon environment is the one Windows builds for the user's own logon session**: the
    system's variables and the user's, as a new process the user starts from the desktop gets
    them. A process created by Windows Management Instrumentation's (WMI's) `Win32_Process.Create`
    gets it.
  - **A variable set only in the keeper's environment MUST NOT reach the holder or its
    ProxyCommand.** `AGENTSPACE_STATE_DIR` and a changed `USERPROFILE` are two such variables, and
    so is any test seam ([operator.md](operator.md#the-test-seam)). This rule is about variables:
    the holder's working folder and its log are paths the pass passes on, and are the keeper's.
  - **Why:** the holder outlives whatever started the keeper, an agent's tool call or a check
    included, and MUST behave as the user's own ssh would. A check's or an agent's variables
    MUST NOT reach the real ProxyCommand. The launch request carries full paths for the same reason
    ([docs/state.md](state.md#a-holders-launch-files)).
  - **Every holder MUST be given `AGENTSPACE_NO_START=1`** (D252 A10, #0681), a one-pass run's too, with
    which its ProxyCommand starts no host ([operator.md](operator.md#a-host-starts-only-for-a-live-lease)). It
    takes the place of any value that the logon environment has for that name. **It is the only
    `AGENTSPACE_` variable that agentspace adds.**
    - The launcher gives `CreateProcessW` an environment block of its own, made from the launcher's: sorted by
      name, names compared with no regard to case, and with the hidden entries of the drives' own folders
      (`=C:=C:\folder`) in it. **The launcher's own environment MUST NOT be changed for it.**
    - **A launcher that cannot read its environment MUST NOT start the holder.** The start fails with `The
      holder could not be started: The holder's environment could not be read: <error>`, `<error>` being
      Windows' own text.
  - **A check can see this**: its stub holder can write its environment to its host's
    `board-holder-ssh.<host name>.log` under a keeper given a variable of the check's own.
- **The guard is not the holder, and gets some of the keeper's variables on purpose** (pin P4;
  architect, 2026-11-21, for v0.08-T01). The keeper passes the guard its home folder, its state and ssh folders,
  its ProxyCommand override and every `AGENTSPACE_*_CMD` seam it was given, over the user's logon
  environment, so a check's keeper starts a guard in the check's home and with the check's stand-ins
  ([The guard's environment](#the-guards-environment)). Nothing of this reaches a holder: the rule
  above binds every holder and its launcher, unchanged.
- **The idle backstop's programs inherit the keeper's own environment, whole** (D130, pin P7):
  `status -All`, `status -Host`, the ssh read and `lease release` each run with the
  variables the keeper has, so a check's keeper runs them in the check's home with the check's
  stand-ins ([Its programs](#its-programs)). They are neither the holder nor the guard, and
  outlive nothing: each ends, or is killed, within the check that started it.
  - **The ssh read alone is given one variable more, `AGENTSPACE_NO_START=1`** (D171 G2, D172 K3,
    #0470), with which the alias's ProxyCommand MUST NOT start the host
    ([A running host's read](#a-running-hosts-read)). The other three MUST NOT be given it, and the
    keeper's own environment MUST NOT be changed for it.
- **The AWS CLI of the sign-in's read inherits the keeper's own environment, whole** (D215 E1), so a
  check's keeper runs the check's stand-in that `AGENTSPACE_AWS_CMD` names
  ([The sign-in's end](#the-sign-ins-end)).

## A pass

**A pass looks at the leases and at each host's holder once, then takes at most one action per
host to make them agree**, and logs one line for each host it acts on. A one-pass run is one pass;
a keeper runs one per iteration. With one host, a pass does for it what v0.06's pass did for the box:
at most one action and one line.

### The order of a pass

1. **Take `board-holder.lock`**, waiting up to 10 seconds ([Locks](#locks)). A pass that cannot
   take it logs `skipped` and ends, with nothing else looked at. One lock serves every host.
2. **Check the command matcher against its own cases** ([The holder command](#the-holder-command)).
   A matcher that fails ends the pass with a `failed` line and exit 1, trusting nothing, on any
   host.
3. **Rotate the holders' logs** that are due: each
   host's ([The holder's log](#the-holders-log)).
4. **Read the lease state.** If it cannot be read, log `failed lease=- alias=- pid=- reason=Lease
   state could not be read: <error>`, leave every holder and every record as they are, and end
   with exit 1. A missing state file is no leases, not an error.
5. **Read the host registry** ([Hosts](#hosts)). If it cannot be read, log `failed lease=- alias=-
   pid=- reason=Host registry could not be read: <error>`, leave every holder and every record as
   they are, and end with exit 1 (architect, 2026-11-20, for v0.07-T01). A missing registry is no
   hosts, not an error (D128).
6. **Work out the ready leases, and the host each one is on**
   ([Which leases are ready](#which-leases-are-ready),
   [Which host a lease is on](#which-host-a-lease-is-on)).
7. **Work out the hosts of the pass** ([The hosts of a pass](#the-hosts-of-a-pass)): the registry's
   hosts first, in its file order, then the others in order (D128).
8. **Take each host's turn, one host at a time, in that order.** A host's turn is v0.06's pass for
   that host alone, on that host's record and that host's leases:
   1. **Read the host's record and decide whether it names a trusted holder**
      ([Trusting the record](#trusting-the-record)). A record that does not is removed, and its
      process, if any, is left alone; a record that could not be read is left as it is (item 1;
      D134, R3), and holds the host's turn ([A record that could not be
      read](#a-record-that-could-not-be-read); D138, K2).
   2. **Act**, by the first row of the table below that applies, and log the turn's one line.
9. **Release `board-holder.lock`.**

| The host's holder | The host's leases | Action | Line |
|---|---|---|---|
| Trusted, with a matching ready lease and alias, but due for replacement under [Requests from a host](#requests-from-a-host) | Any | Stop it and wait for release grace | `stopped` or `failed` |
| Trusted, and its lease is one of the host's ready leases under the recorded alias | Any | Keep it | `kept` |
| Trusted, and its lease is not one of the host's ready leases, or its alias changed | Any | Stop it, and start nothing on this host this pass | `stopped`, or `failed` |
| The record could not be read (D138, K2) | Any | Nothing: no start, no stop, no removal | None, or `idle` with no lease ready and no tracked holder; from the third pass in a row, `failed` ([A record that could not be read](#a-record-that-could-not-be-read)) |
| None trusted, in a keeper that tracks a holder on this host (card #0068, [Release grace](#release-grace)) | Any | Nothing | `lost`, naming the tracked holder |
| None trusted | None ready | Nothing | `idle` |
| None trusted, on a host in a keeper's hold-off | One or more ready | Nothing | None ([The keeper's wait](#the-keepers-wait)) |
| None trusted | One or more ready | Start one on this host through the chosen lease | `started`, or `failed`. On a host that a keeper waits for, none, but for a start that failed for another reason than the refusal ([A host that is not running](#a-host-that-is-not-running)) |

**A keeper's start of the guard is not a step of a pass** ([When the keeper starts it](#when-the-keeper-starts-it)).
It comes before step 1, or during a keeper's wait, never between step 1 and step 9, so it never
runs while the pass holds `board-holder.lock`, never delays a host's turn, and never changes the
pass time. A one-pass run never starts the guard.

**Nor is a check of the idle backstop** ([When it runs](#when-it-runs); D130, pin P8). It is started
at the same points as the guard's start, after it when both are due, never between step 1 and step
9, and then runs on a thread of its own beside the loop (#0470, D171 G5). **So a check MAY be under
way while a pass runs and holds `board-holder.lock`**, but it takes no lock of the keeper's, and the
pass never waits for it: it never delays a host's turn, and never changes the pass time or what a
pass logs. A one-pass run never runs one.

**One host's turn never changes another's.** A turn reads and writes only its own host's record,
starts and stops only its own host's holder, and gives a holder only its own host's log.
- **A turn that fails** (a failed start or stop) logs its `failed` line, and the pass goes on to
  the next host. As in v0.06, that is not an error of the pass, and a one-pass run still exits 0.
- **A turn that meets an error the pass does not handle** ends that turn with its `failed` line,
  naming its host ([Log lines](#log-lines)), and the pass goes on to the next host. The one-pass
  run then exits 1 once the pass has ended (card #0144, "a failure on one host never stopping
  another's holder"). That covers a record that cannot be removed ([Exit codes](#exit-codes)): it
  ends its own host's turn, never another's.
- **Steps 1 to 7 are the whole pass's**, so a failure in them stops every host's turn, which leaves
  every holder and record as it is: it stops nothing.
- **A `failed lease=- alias=- pid=- reason=The pass stopped on an error: <error>` line with no
  `host=` is the whole pass's**, and one that ends a host's turn carries that host's `host=`
  field, so a reader never has to tell them apart by the lines after it (D128).

**The rows are taken in order, so a trusted holder in the record wins over the #0068 row** (A-09,
B-38; [Q6](#open-questions), closed). When a keeper tracks one holder on a host and that host's
record now names another that is trusted (one a one-pass run started, say), the pass keeps it
(`kept`) when its lease is one of the host's ready leases under its alias, and the keeper adopts it
with no grace, since the pass starts nothing; or it stops it (`stopped` or `failed`) when it is
not, and the grace follows that stop as after any other ([Release grace](#release-grace)).

**A host that a person's edit takes out of `ready` has its holder stopped**, a safeguard for a hand
edit. Nothing in agentspace moves a record out of `ready`, and nothing removes one but
`agentspace-operator retire`: a provisioning run never takes a `ready` host out of `ready` (D48;
[state.md, Its states](state.md#its-states)). **From v0.12-T06, `retire` removes one host's record,
and only once no live lease on that host exists** (D104, D128;
[operator.md, retire](operator.md#retire)), so no ready lease is on that host then, and a holder
still running there is stopped by the next pass as for a removed record, below. The keeper never
runs `retire`. Otherwise only a person's edit or removal of `hosts.json` can. When such an edit
leaves a host's record `creating` or `failed`, or removes the record or the file (a missing file
reads as no records, D128), while a holder runs on that host, none of the
ready leases is on that host any more
([Which host a lease is on](#which-host-a-lease-is-on)), so the holder's lease is not one of the
host's ready leases, and the next pass stops it under [Stopping a holder](#stopping-a-holder)'s
rules, with the release grace after it. A holder is never kept on a host that the registry does
not say is `ready`.

**The pass time is fixed when the pass begins**, before the lock is taken: `-Now` when given, else
the current UTC second. Every line of the pass carries it, every host's included, so a `started`
line can carry a time up to about 105 seconds before it is written for each start the pass made
before it, its own included, plus the pass's wait for `board-holder.lock` (up to 10 seconds)
([Timings](#timings-of-a-start)). A `skipped` line likewise carries the pass time, and is written
about 10 seconds later, when the lock wait ends.

### Which leases are ready

- **A lease is ready when its stored state is `ready` and its `expires_at` is strictly after the
  pass time.** A lease whose `expires_at` equals the pass time is expired, the same rule the lease
  CLI uses ([lease-api.md](lease-api.md#states)).
- **The lease state is read without a lock**, so a pass never blocks a lease command, and sees the
  file as it was before or after any one write, never part of one
  ([docs/state.md](state.md#concurrency)).
- **A state file that does not pass its schema cannot be read**, and fails the pass as in step 4.
- **Nor can one that passes its schema but holds two records with one `id`**: the keeper reads it
  as the lease commands do, as a file that is not valid ([docs/state.md](state.md#the-lease-state-file)),
  and fails the pass as in step 4, with `<error>` `the state file is not valid` (architect,
  2026-11-19, for v0.06, gaps FA-19 and FB-18). It never picks a lease from such a file.

### Which host a lease is on

**A ready lease is on the host D55's last row gives, exactly** (D55; architect, 2026-11-20, for
v0.07-T01), the same answer the ProxyCommand reaches for the lease's alias
([operator.md](operator.md#the-proxycommand)):
1. The keeper MUST read the lease's `project`, `platform` and `host` with the
   [defaults above](#a-hosts-key-and-name).
2. It MUST match all three against the registry, applying the same defaults.
3. The lease belongs to that host only if the matching record is `ready`.
4. **Otherwise, with no such record or a record that is `creating` or `failed`, the lease is on
   no host, on every platform** (D128, which ends the fall back to the box that `linux/arm64` had).

- **So a swimcoach `linux/arm64` lease is on swimcoach's host while its record is `ready`**, as any
  project's lease is on its own host (D128). **With a missing registry every lease is on no host.**
- **A lease on no host is chosen for no host's holder, and gets no line**, as the ProxyCommand
  refuses it, with exit 1 and no tunnel
  ([operator.md, The ProxyCommand](operator.md#the-proxycommand)). Until v1.0-T04 a ready
  `linux/arm64` lease on no host of its own was on the box; [Q22](#open-questions), whether the
  box SHOULD leave such leases out, was closed as overcome by D48's ruling, and the fall back is
  gone (D128).
- **The lease's `ssh.host_alias` plays no part in the choice of host.** The keeper finds the host
  from the full key, as the ProxyCommand does for a lease alias. **A lease's alias
  stays `agentspace-<project>-<first 8 hex digits of its ID>` on every platform**
  (architect, 2026-11-26, for v0.12-T01, pin P7), so the keeper never reads a host from an
  alias's text.

### The hosts of a pass

**A pass takes a turn for each of these hosts, each once:**
1. **No host by its registry record alone** (D128): a `ready` host with no ready lease, no record in
   the state folder and no tracked holder is not in the pass, so a pass with no host takes no turn
   and logs no line, where v0.06's logged the box's `idle` line.
2. **Each host that a ready lease is on.**
3. **Each host whose record is in the state folder**: a file named
   `board-holder.<host name>.json` whose name in lowercase matches a canonical
   [host name](#a-hosts-key-and-name) on a supported platform. The keeper MUST ignore
   other spellings. For example, it ignores `board-holder.foo.linux-arm64.json` and
   `board-holder.foo.linux-arm64.architect.json` since both would duplicate `board-holder.foo.json`. So a host whose record
   a person's edit has removed from the registry, or taken out of `ready`, still gets a turn while
   its holder's record is there, and that turn stops the holder the record names if it is trusted,
   or removes the record if not.
4. **In a keeper, each host on which it tracks a holder**, so a tracked holder whose record was
   removed gets its `lost` line ([Release grace](#release-grace)).

- **The turns of the hosts the registry holds come first, in the order of their records in
  `hosts.json`, then every host's that the registry does not hold, in the ordinal order of its host
  name** (architect, 2026-11-26, for v0.12-T01, pin P46; [A host's key and
  name](#a-hosts-key-and-name)). File order is creation order, since a writer appends a new record
  at the end of the file and never reorders it; no rule sorts hosts by their key. With a missing
  registry, the hosts follow in the ordinal order of their host names.
- **`board-holder.json`, v0.06's record of the box, names no host** (D128): the keeper never reads,
  writes or removes it, and a pass with one in the state folder is the pass it would be without it.
  `board-holder.swimcoach.json` is swimcoach's `linux/arm64` host's record, as any host's is, and
  each of swimcoach's other platforms' hosts has its own, such as
  `board-holder.swimcoach.windows-amd64.json`.
- **A state folder that cannot be listed ends the pass** with `failed lease=- alias=- pid=-
  reason=The pass stopped on an error: <error>` and exit 1, every holder and record left as they
  are. Its `<error>` is `The state folder could not be listed: Windows error <n>.`, the number
  alone, never the system's localized text, as a lock's is (architect, 2026-11-21, for
  v0.07-T03, on #0154's review).
- **Item 3 is how the keeper does what state.md gives it**: it removes a record left for a host it
  no longer holds through, and nothing else removes one
  ([state.md, Another host's holder](state.md#another-hosts-holder)). Each host's record and log
  are named by its host name there, so a listing finds them without the registry (D55; architect,
  2026-11-20, for v0.07-T01).

### Which lease

**When it starts a holder on a host, the pass chooses, among that host's ready leases, the one with
the latest `expires_at`; among those that share it, the one whose lease ID is lowest in ordinal
order.** The holder goes through that lease's `ssh.host_alias`. The choice is stable: the same
leases and the same registry always give the same choice. A lease on one host is never chosen for
another.

### Trusting the record

**In each host's turn, the pass reads that host's record, and trusts the holder it names only when
all of these hold.** The rule is the same for every host's record:
1. **The record can be read and is valid**: every field present, of its type and form
   ([docs/state.md](state.md#the-holder-record)), and its platform and hostname the ones its file's name
   gives ([A host's key and name](#a-hosts-key-and-name)). **The read MUST tell three answers
   apart** (D134, R1):
   - **Missing**: there is no file. The host has no record.
   - **Not valid**: the file was read whole and fails this item: it is not parseable JSON, a field
     is missing or of the wrong type or form, its alias is not of the reader's form, its platform or
     hostname differs from its file's, or its PID is out of range. **Such a record MUST be removed by the host's
     turn** (R2), as the paragraph below says of any record that fails, and the turn goes on as with
     no holder. It names no process, so no process is opened or stopped.
   - **Not readable**: the file could not be read, by an I/O error other than not found, such as a
     sharing violation. **Such a record MUST NOT be removed** (R3), since it may be a valid record
     held open for a moment, and the next pass reads it again. **It holds its host's turn** (D138,
     K2, #0340): the turn MUST NOT start a holder or log `lost`
     ([A record that could not be read](#a-record-that-could-not-be-read)). Until D138 the turn
     went on as with no holder, so a pass could start a second holder beside the one the record
     named, or log `lost` for a holder that still ran.
   - **A removal of a record that is not valid that fails MUST NOT be tried again in the pass, and
     MUST change neither the turn's line nor the pass's outcome or exit** (R4): the next pass tries
     again. It keeps the removal's "no log line of its own", below.
2. **A process with the recorded PID is running, and can be opened to query it**: opened with
   only the rights to read its limited information and to wait on it. The right to terminate it is
   asked for only by a stop ([Stopping a holder](#stopping-a-holder)).
3. **Its creation time, in UTC, truncated to the millisecond and written
   `YYYY-MM-DDTHH:MM:SS.fffZ`, equals the record's `process_started_at` exactly.** The PID with the
   start time is the holder's identity, and defeats PID reuse.
4. **Its command line is the holder command for the pass's `-SshExe` and the record's alias**, by
   the matcher in [The holder command](#the-holder-command).

**A record that fails any of these is removed, and the process it names, if any, MUST be left
running and untouched**, except a record that could not be read, which is left as it is and holds
its host's turn (item 1, R3; D138, K2). The removal has no log line of its own. In a keeper that tracks a holder
on that host, the turn logs `lost` for the tracked holder and starts nothing (card #0068,
[Release grace](#release-grace)). Otherwise, in a one-pass run or in a keeper that tracks none
there, the turn goes on as with no holder, logs `idle` or starts one if one of the host's leases is
ready, and that line is the only sign that a holder was lost. So a holder started with another `-SshExe` is orphaned,
and a holder started for it then most likely fails on `ExitOnForwardFailure` while the orphan
holds the ports.

- **A process that runs but cannot be opened to query it fails item 2 the same way**: its record is
  removed and it is left running. Whether such a record SHOULD be kept instead, as a stop keeps
  one, is [Q16](#open-questions).
- **A holder whose record was dropped is never stopped by any pass.** It keeps its lease's host up
  past the lease. While it holds the forwards, every start fails on `ExitOnForwardFailure`, and a
  keeper's backoff reaches `-BackoffMaxSeconds`. Nothing on this page finds it again
  ([Q13](#open-questions)).

### A record that could not be read

**D138, K2 (#0340).** A host's turn whose record is not readable (item 1 of [Trusting the record](#trusting-the-record)) holds the turn:
- **It MUST NOT start a holder, stop one, remove the record or log `lost`**, whether or not a lease
  of the host is ready and whether or not a keeper tracks a holder there. The record may name a
  holder that runs, and a start beside it would be a second holder.
- **On the first and second pass in a row that cannot read it, the turn logs no line of its own**:
  none with a lease ready or a holder tracked, and `idle lease=- alias=- pid=- host=<host name>`,
  as today, with neither. A host in a keeper's hold-off logs none, as for any turn.
- **From the third pass in a row, each such pass logs one line in place of that one**, with the
  grammar of an error of one host's turn ([A pass's line](#a-passs-line)):

  ```
  <time> failed lease=- alias=- pid=- host=<host name> reason=The holder record could not be read in <n> passes in a row: Windows error <code>.
  ```

  `<n>` is the passes in a row, 3 and up. `<code>` is the read's Windows error, the number alone,
  never the system's localized text (32 for a sharing violation). It still starts nothing.
- **The turn's exit code is 0**, the third pass's included: the condition is handled. A keeper's
  turn that holds sets no hold-off, counts no fast failure, and keeps any holder it tracks there.
- **The passes in a row are counted in the watching keeper's process alone**, per host, beside its
  tracked holder, its count of fast failures and its hold-off ([Watching](#watching)). Nothing
  persists them, and a new keeper starts every count at 0.
  - **A pass counts for a host** when the host takes a turn in it and the turn cannot read the
    record.
  - **The count MUST go to 0** at a turn that reads the record (missing, not valid or valid), and
    at every pass that works out its hosts (step 7 of [The order of a pass](#the-order-of-a-pass))
    and takes no turn on that host: a pass that takes turns but none on that host, and a pass that
    finds no hosts at all (D138, K2, as the architect amended it on 2026-12-03).
  - **A pass that stops before it has worked out its hosts** (`skipped`, or failed before or in
    step 7 of [The order of a pass](#the-order-of-a-pass)) MUST NOT count or reset.
  - **A one-pass run counts its one pass as the first**, so it never logs the `failed` line.

### The holder command

**The single pass's holder is `<SshExe> -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>`** (D189,
H1). Under `-Watch` the keeper MUST insert [the request forward](#requests-from-a-host) before the alias in each form below (D262 P3).
- **For an exe, the command line the keeper gives Windows is**
  `"<SshExe>" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>`, and the program run is
  `<SshExe>`.
- **For a `.cmd` or `.bat`**, which Windows runs only through cmd, the program run is
  `<System32>\cmd.exe` and the command line is
  `"<System32>\cmd.exe" /d /c ""<SshExe>" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>"`.
  `/d` skips cmd's AutoRun. `<System32>` is the Windows system folder, as Windows reports it.
- **The record names the holder process itself**: `ssh.exe` for an exe, or the `cmd.exe` that runs
  the batch. It never names a launcher or a wrapper (D30).
- **`-N`** opens no shell, and **`ExitOnForwardFailure=yes`** makes the holder exit rather than run
  without the forwards, when another connection already holds them (D12).
- **`ConnectTimeout=120` ends a holder whose connection never comes up** (D189, H1). An ssh whose
  far end never sends its first line waits forever, since `ServerAliveInterval` and
  `ServerAliveCountMax` count only after that line. `ConnectTimeout` bounds that stage, and the
  alias's keepalives bound the later ones. 120 seconds leaves time for a slow Session Manager
  session, or for a host the ProxyCommand has to start.
- **The alias files do not carry `ConnectTimeout`, and MUST NOT** (D189, H4). They serve a person's
  and the desktop app's connections too, and one of those MAY rightly wait longer than 120 seconds
  while the ProxyCommand starts its host.
- **The earlier form is the same command without `-o ConnectTimeout=120`.** No pass starts it. A
  holder that runs it, started by a keeper built before D189, is a holder all the same (rule 3).

**A command line is recognized as the holder command structurally, never byte for byte (D30).**
The trust check and the stop's re-check MUST use this one rule:
1. **Split the line into tokens as Windows' `CommandLineToArgvW` does.** The first token, the
   program, runs to the next `"` when the line starts with one (or to the end if there is none),
   and otherwise to the next space or tab, with no escapes. Every later token follows the argument
   rules: a space or tab outside quotes ends it; 2n backslashes before a `"` give n backslashes and
   the `"` opens or closes quoting; 2n+1 give n backslashes and a literal `"`; and backslashes
   before anything else are literal.
   - **Quotes that follow one another directly are read as one run, by a count.** The count starts
     at 1 when the run begins inside quoting, and at 0 outside it. Each quote of the run adds one.
     A quote that brings the count to 3 is literal, and sets the count back to 0. When the run
     ends, quoting is on if the count is 1, and off otherwise.
   - **So inside quoting**, `""` gives one literal `"` and ends the quoting, and `"""` gives one
     literal `"` and keeps it.
   - **And outside quoting**, `""` is an empty quoted text and leaves quoting off, and `"""` gives
     one literal `"` and leaves quoting off.
2. **The program matches `-SshExe` when both are fully qualified paths that name the same file as
   Windows compares them**: each normalized as a full path (separators, `.` and `..` resolved),
   then compared without regard to case. A path that is not fully qualified matches nothing.
3. **The tokens after the program MUST be exactly those of the started form or of the earlier
   form**, in that order and no more, each compared exactly, case included (D189, H2):
   - **With a recorded port**, the tokens MUST be `-N -o ExitOnForwardFailure=yes -o ConnectTimeout=120`,
     then `-R 127.0.0.1:53148:127.0.0.1:<port>` with that exact port, then the alias.
   - **Without a recorded port**, the tokens MUST be the same without the forward. The earlier
     form without `-o ConnectTimeout=120` too is trusted. A watching keeper MUST replace both
     forms as [Requests from a host](#requests-from-a-host) describes.

4. **For a `.cmd` or `.bat` `-SshExe` only**, the line MAY instead have `<System32>\cmd.exe` as its
   program (by rule 2), then optionally `/d`, then `/c`, each switch compared without regard to
   case on its raw text. The text after `/c`, less its leading blanks, is then read as cmd reads
   it: when it starts with a `"`, that quote and the last `"` in the text are removed, except when
   the text holds exactly two quotes with at least one blank and none of `&<>()@^|` between them,
   when both are kept. The result MUST then meet rules 1 to 3.
5. **A `.cmd` or `.bat` run directly, without cmd, also matches** by rules 1 to 3.

**The matcher MUST check itself at the start of every pass**, against cases that include at least
the following, and a pass whose matcher gives any wrong answer MUST trust nothing and fail
(step 2). `<ssh>` is an exe path, `<stub>` a `.cmd` path, `<cmd>` is `<System32>\cmd.exe`,
`<args>` is `-N -o ExitOnForwardFailure=yes -o ConnectTimeout=120`, the started form's, and
`<earlier>` is `-N -o ExitOnForwardFailure=yes`, the earlier form's.

| Case | Matches |
|---|---|
| The keeper's own form, for an exe, a `.cmd`, and a `.cmd` whose path has spaces | Yes |
| `"<ssh>" <args> <alias>`, an exe, quoted | Yes |
| `<ssh>` unquoted, in another case, with extra blanks and a tab between tokens and a blank at the end | Yes |
| `<ssh>` with forward slashes | Yes |
| `<cmd> /c ""<stub>" <args> <alias>"`, a `.cmd` under cmd with `/c` and no `/d` | Yes |
| `<CMD> /D /C ""<stub>" <args> <alias>"`, in capitals | Yes |
| `<cmd> /c "<stub with spaces>" <args> <alias>`, two quotes kept | Yes |
| `"<ssh with spaces>" <args> <alias>` | Yes |
| `<ssh with spaces>` unquoted | No |
| Another alias, a longer alias, or the alias in another case | No |
| The alias quoted with more text inside the quotes | No |
| An extra argument after the alias, or before `-N` | No |
| `-n` for `-N`, or `-o` with its value missing | No |
| Another program with the same arguments | No |
| An exe `-SshExe` under `<cmd> /c` | No |
| A `.cmd` under a `cmd.exe` that is not `<System32>\cmd.exe` | No |
| A `.cmd` under `<cmd> /k`, or `<cmd> /s /c` | No |
| A `.cmd` under cmd with another alias, an extra argument inside the quotes, or `& calc` after them | No |
| `"<stub>" <args> <alias>`, a batch run directly | Yes |
| `"<ssh>" <earlier> <alias>`, the earlier form for an exe | Yes |
| `<cmd> /d /c ""<stub>" <earlier> <alias>"`, the earlier form for a `.cmd` under cmd | Yes |
| `"<ssh>" <earlier> -o ConnectTimeout=60 <alias>`, another value of `ConnectTimeout` | No |
| `"<ssh>" -N -o ConnectTimeout=120 -o ExitOnForwardFailure=yes <alias>`, the two options swapped | No |
| `"<ssh>" <args> -o ConnectTimeout=120 <alias>`, `ConnectTimeout` given twice | No |
| An empty line | No |
| A relative `-SshExe`, such as `ssh.exe` | No |

**The splitter's own cases:** `p "a b" c\\d e\"f g\\"h i"` gives `p`, `a b`, `c\\d`, `e"f`,
`g\h i`; `p """a"""` gives `p`, `"a"`; and `"C:\x\"y  z ` gives `C:\x\`, `y`, `z`.

### Keeping a holder

**A trusted holder whose record's lease is one of its host's ready leases, by ID compared without
regard to ASCII case, and whose ready lease's `ssh.host_alias` equals the recorded alias exactly,
is kept unless [its request forward needs replacement](#requests-from-a-host).** (The ID
was "compared exactly" until 2026-11-19, when the architect ruled for E0.06-T01-S07 that a reader
keeps a record's `lease_id` as stored, which state.md's MAY lets be in any case.) The pass logs `kept lease=<id>
alias=<alias> pid=<pid> host=<host name>` and changes nothing. A keeper that did not start that
holder adopts it ([Watching](#watching)).

**What `kept` says is that the holder's process is alive, not that the board answers** (D189, H3).
A holder started with `-o ConnectTimeout=120` and older than two minutes has had the far end's
first line. The alias's keepalives then end it within about two minutes when its connection dies,
and `ExitOnForwardFailure` ends it when a forward is refused
([The holder command](#the-holder-command)). **A holder under the earlier form has no such bound:**
One whose far end never sends its first line stays alive until replaced.

### Stopping a holder

**A trusted holder whose lease is not one of its host's ready leases is stopped**: the lease is not
ready (released, expired, unsatisfiable, pending, or gone from the state file), or it is ready but
on another host ([Which host a lease is on](#which-host-a-lease-is-on)), or its alias is no longer
the recorded one. A lease that expires is seen at the first pass whose pass time is at or after its
`expires_at`, so the stop comes up to about one interval after expiry. A person's edit that takes
a host's record out of `ready` is seen the same way, at the first pass that reads it
([The order of a pass](#the-order-of-a-pass)).
- **A released lease's holder is normally gone before any pass sees the release** (D59, as D63
  changed it): the release ends it with the alias's other ssh clients, and the keeper treats it as
  a holder found gone ([Release grace](#release-grace)), with no `stopped` line. This rule applies
  to a released lease's holder in two other cases, and its stop, its line and the grace after it
  are then as for any other:
  - **The release did not end it**: a holder whose program is not `ssh.exe`, as a check's stub is,
    one the release could not open or end, or one [carrying the reply to its own host](#requests-from-a-host).
  - **A pass came between the release's write and its end of the clients**: the release writes
    `released` before it ends the lease's connections
    ([driver.md, Ending a lease's connections](driver.md#ending-a-leases-connections)), so a pass
    can read the record already `released` while the holder still runs. That pass stops the holder
    and logs `stopped`,
    and the grace follows. The release then finds the holder gone.
- **The stop opens the holder by PID, and checks its creation time and command line again on that
  same handle, by the same rule.** While the handle is open Windows cannot reuse the PID, so the
  process checked is the process stopped.
- **It stops the holder's tree, and nothing else (D30).** The descendants are found by parent PID,
  and each is opened and checked on its own handle: its parent PID MUST be its parent's, and it
  MUST have been created no earlier than its parent. A process whose parent died before the walk
  cannot be traced, and is left alone. A descendant that cannot be opened, or fails its checks, is
  left alone and not reported. Nothing is ever matched by command line alone, and nothing is
  stopped by a sweep of the process list or by `taskkill`.
- **The holder's tree includes its ProxyCommand** and what that runs
  ([operator.md](operator.md#the-proxycommand)), since ssh starts it as a child, so a stop ends
  them with the holder, as far as it can open and check them. When a holder
  ends by itself, whether its ProxyCommand ends too is ssh's and the ProxyCommand's, and the keeper
  never looks for it ([Q20](#open-questions)).
  - **A holder that ends at its connect limit can leave its AWS CLI and session plugin running on
    the laptop, one pair a round** (D189, H5; #0505, which would have ended them, is dropped, D191). ssh for Windows ends its
    ProxyCommand alone, and a session plugin still stuck before its handshake runs on, with the AWS
    CLI that started it.
- **Every handle is held until the stop ends**, so no PID in the tree is reused while it is being
  stopped.
- **A stop MUST NOT terminate the keeper's own process**, as the holder or anywhere in its tree
  (architect, 2026-11-19, for E0.06-T02-S03, a guard its implementer added).
- **Rulings for the rewrite's look and stop** (architect, 2026-11-19, for E0.06-T02-S03): a
  process that opens but whose exit state or creation time cannot be read is "cannot be opened";
  the same on the stop's own handle is "the stop met an error", and the record is kept; a holder
  that fails the check on the stop's handle while a new look still trusts it is the "for another
  reason" row, `<why>` being `it did not match the record when checked again on the handle opened
  to stop it`; a process list that cannot be read in the first round is an error and terminates
  nothing, and in a later round ends the stop with what it has; a terminated process is given exit
  code 1. A lock's `<error>` is `<file> could not be opened: Windows error <n>.`, the number alone,
  never the system's localized text; a keeper lock whose PID cannot be written is a lock that
  could not be taken; and a lock never creates a missing state folder.
- **The tree is terminated leaves first, the holder last.** The stop then waits up to 2 seconds for
  each process to exit, and walks the tree again for any child made meanwhile, for up to 5 rounds.
- **A terminated holder does not close its session on its host.** That session keeps the forwards
  until the host ends it ([What frees the ports](#what-frees-the-ports)), which is why a keeper waits the release grace before the next
  start on that host ([Release grace](#release-grace)).

**What the pass logs, and what becomes of the record:**

| What the stop found | Record | Line |
|---|---|---|
| The holder, and every descendant the stop could open and check, stopped | Removed | `stopped` |
| Nothing stopped, and a new look finds the holder gone or no longer the recorded one, or cannot open it | Removed | `stopped` |
| Nothing stopped, because the holder could not be opened with the right to terminate it (one started elevated, met by a pass that is not, say), and it still runs | Kept | `failed`, reason `The holder could not be opened to stop it: Windows error <n>.` |
| Nothing stopped for another reason, and the holder still runs | Kept | `failed`, reason `The holder could not be stopped: <why>, but the holder is still running.` |
| The stop met an error | Kept | `failed`, reason `The holder could not be stopped: <error>` |
| The holder still runs after it was terminated | Kept | `failed`, reason `The holder is still running after it was stopped.` |
| The holder stopped, but some of its tree did not | Removed | `failed`, reason `The holder stopped, but these processes of its tree did not: <pid>,<pid>.` |

**`stopped` MUST be logged only when the pass no longer finds the recorded holder**: the stop ended
it, or a new look finds no trusted process under the record. The record MUST be kept while a look
still finds the recorded holder running, so that the next pass tries again (D30). A pass that
stops a holder on a host, or tries to, MUST NOT start one on that host; the next pass does. It MAY
start one on another host in the same pass, in that host's own turn.

**The new look is the trust check of [Trusting the record](#trusting-the-record), items 2 to
4.** It does not find the recorded holder when the process is gone, is no longer the recorded
one, or cannot be opened to query it.
- **The last of those is the one case where `stopped` is logged for a process that may still
  run.** When the stop could not open the holder to terminate it and the new look cannot open it
  even to query it, the pass logs `stopped` and removes the record. The process is then an orphan,
  as when a pass drops such a record ([Trusting the record](#trusting-the-record);
  [Q16](#open-questions)).
- **So `stopped` says the keeper has let go of the holder**, which in every other case means the
  holder ended. That case needs a holder the pass's user cannot open at all, such as one started
  with other rights.

> **Note.** The prototype's "for another reason" text names an internal outcome of its stop routine
> in place of `<why>` (`StopTree found NotRunning`, `IdentityDiffers` or `Matched`). The rewrite
> SHOULD say in words why nothing was stopped.

### Idle

**With no trusted holder on a host and none of its leases ready, the host's turn logs `idle
lease=- alias=- pid=- host=<host name>`** ([Log lines](#log-lines)), and changes nothing. An idle
line never names a holder. The one
exception is a keeper's pass while the keeper tracks a holder on that host, which logs `lost` for
that holder instead ([The order of a pass](#the-order-of-a-pass)). **A host with nothing to do is in a
pass only by its record or a keeper's tracked holder** ([The hosts of a pass](#the-hosts-of-a-pass)),
so a pass that finds no record, tracks no holder and has no ready lease on any host takes no turn
and logs no line (D128), where v0.06's logged the box's `idle lease=- alias=- pid=-`.

## Starting a holder

**What a start MUST achieve, whatever the mechanism:**
1. **The holder MUST outlive the pass and every process above it.** On Windows that means it MUST
   NOT be in the Job Object of the process that asked for it, or of any process above that: a job
   is closed when an agent's tool call or a scheduled task ends, and kills what is in it.
2. **Its stdin is `NUL`, and its stdout and stderr are one handle that appends to its host's
   holder log**, `board-holder-ssh.<host name>.log` for its
   host ([The holder's log](#the-holders-log)), opened with the sharing that
   [docs/state.md](state.md#the-keepers-files) gives the holder's log handle, so that a later
   holder, a rotation, or a reader is never refused while an earlier holder still has it open. A
   shell's own `>>` redirection does not share writing; it MUST NOT be used.
3. **It inherits no handle but those two.** In particular it MUST NOT inherit
   `board-holder-keeper.lock` or `board-holder.lock` ([Locks](#locks)).
4. **It has no window, starts in a new process group, and its working folder is `%USERPROFILE%`**
   as the pass's own environment has it, so that it never holds a worktree or a checkout open.
   Its environment is the user's logon environment with `AGENTSPACE_NO_START=1` in it, never the
   keeper's, so when the two
   `USERPROFILE` values differ the holder starts in the keeper's folder and sees the logon
   environment's variable ([Streams and environment](#streams-and-environment)).
5. **Beyond item 1, it SHOULD be outside any job.** The process that creates it always asks to
   leave that process's own job, which does nothing when it is in none, so it does not ask Windows
   whether it is in one and cannot take a failed answer for "no" (#0672). Where Windows refuses, the holder MAY be started in
   that job, but only when item 1 still holds: the job MUST NOT be one that the asking pass, the
   keeper, the task or an agent's tool call is in. Today the creating process is the launcher,
   which WMI created outside all of those, so a refusal leaves the holder in a job item 1 allows.
   Whether the launcher is in any job at all is unobserved.
6. **At most one holder is started per start**, even when the mechanism retries.
7. **A holder that starts is recorded by its pass, or the pass logs `failed` with a reason that
   says a holder may be running, or runs, unrecorded** (D30). A pass that is killed mid-start
   cannot meet this ([A pass that is killed](#a-pass-that-is-killed)).

> **Note.** Where item 1 came from: the 0.02.T1.2 spike observed that a holder started by the
> pass's own runtime (PowerShell's `Start-Process`, or .NET's process start) died when the job of
> the tool call that ran the pass was closed, and only one created through WMI's
> `Win32_Process.Create` survived (D30). The prototype's `>>` failure in item 2 was observed the
> same way: a second holder failed at once while any earlier process held the log.

**Every start MUST meet these through the launch handshake below, with its three files in the
state folder** (D35; A-07, B-37; [Q5](#open-questions), closed). The files are part of contract
v0: a check sees them appear, reads them, and sees them removed. Their names, fields, bytes and
access rules are [docs/state.md](state.md#a-holders-launch-files)'s.
- **What a build MUST do:** the pass writes the request; a launcher, a process other than the pass,
  claims it and answers with the result; the pass withdraws an unanswered request by claiming it;
  and the pass removes all three, in the steps and bounds below.
- **What the build chooses:** which program the launcher is, and how it is told the request's
  path. The prototype's is its own script with the hidden `-Launch` ([Command line](#command-line)).
- **Why it is required:**
  - The prototype writes the files.
  - The claim file is what makes a start yield at most one holder (item 6), and never leave a
    holder unrecorded without a `failed` line (item 7), as [The handshake](#the-handshake) shows
    step by step.
  - The only start seen to outlive the asking process's job is a second process created through
    WMI. Whether a compiled keeper can break away from the task's job directly has never been run.
- **A later contract MAY drop the files** for a mechanism a run on the laptop has shown to meet
  items 1 to 7.

### Before the start

**The pass refuses to start, and logs `failed lease=<id> alias=<alias> pid=- reason=The holder
could not be started: <why>`, when:**

| Why | Reason text |
|---|---|
| `-SshExe` is not a file | `SshExe '<path>' does not exist.` |
| The state folder's path holds a `"` | `The state folder '<path>' holds a quote.` |
| The keeper's own program path holds a `"` | `This program's path '<path>' holds a quote.` The prototype says `This script's path`. |
| The alias does not match `\A[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z`, case-sensitively | `Alias '<alias>' is not a host alias.` |

The form checks of [Usage errors](#usage-errors) row 5 come first, then this table's rows in
order; the first that fails is reported.

### The handshake

1. **The pass writes a launch request**, `board-holder-launch.<hex>.json`, naming the program, the
   command line, the holder's log, its working folder, the result file, and a deadline 30 seconds
   from now ([docs/state.md](state.md#a-holders-launch-files) has its fields). The deadline is
   taken just before the request is written, and every later bound of the start counts from it.
   The holder's log is the log of the host the holder is started on, as a full path; the launch
   files themselves are named as for any start, with no host in their names, and one host's start
   ends, its files removed, before the next host's turn begins.
2. **The pass has a launcher process created**, told the request's path, with no window and the
   pass's `%USERPROFILE%` as its working folder. **It MUST be created outside the pass's job and
   every job above it, and with the user's logon environment**
   ([Streams and environment](#streams-and-environment)), which is what lets the holder outlive the
   pass. The prototype has it created by WMI's `Win32_Process.Create`, which gives both, and is
   the only means a run has shown to give them. A build MAY use any means that gives both.
   - **Each create call MUST be bounded at 10 seconds** (D35; A-25, B-39; [Q15](#open-questions),
     closed). A call that has not returned by then is abandoned and counts as a call that threw,
     with the error `The call did not return within 10 seconds.` The pass does not wait for it
     again, and uses nothing it returns later.
   - **A create call that throws, or reaches its bound, is tried up to 3 times, 2 seconds apart,
     and never more (D14).** WMI can be slow just after logon. A create that returns a non-zero
     code is not retried. Three bounded tries and two gaps take at most 34 seconds, so the create
     has succeeded or failed before the 35 seconds of step 5 are up.
   - **A try that returns late leaves its launcher little or no time.** The deadline is 30 seconds
     from the request, so a launcher made by a third try that took most of its 10 seconds claims
     the request after the deadline and starts nothing (step 4), or finds it withdrawn (step 5).
     The start then fails, and a later pass tries again.
   - **A create call that threw, or was abandoned, may still have made a launcher, or still make
     one later.** So a failed create is not the end: the pass withdraws the request (step 5), and
     waits for a launcher that claimed it. A launcher made after the pass withdrew the request, or
     removed it, starts nothing (step 3).
3. **The launcher claims the request before it does anything else**, by creating its claim file,
   `board-holder-launch.<hex>.claim`, in create-new mode, which exactly one process can do. Its
   content, `launcher <pid>` with the launcher's own PID, is
   [docs/state.md](state.md#a-holders-launch-files)'s.
   - **A launcher that cannot claim it starts nothing, writes nothing, and exits.** So a second
     launcher, from a create retry after a call that threw but had made one, starts nothing.
   - **A rename MUST NOT be used to claim**, because the loser's rename of a file already given
     that name can succeed too. Observed in a trial of four launchers racing for one request: a
     rename started two holders in 2 rounds of 9, and the claim file exactly one in 12 rounds of 12
     (D30).
   - **A launcher that claims the request and then cannot read it** (the pass has removed it)
     removes its claim and exits, starting nothing.
4. **The launcher starts the holder and answers**, by writing the result file,
   `board-holder-launch.<hex>.result.json`: the holder's PID, its creation time to the
   millisecond and its command line as read back from the new process, or an error.
   - **A launcher that claims the request after its deadline starts nothing**, and answers with
     the error `The launcher reached its deadline before it started the holder, so it started
     nothing.`
   - **A launcher that fails to start the holder answers with the error**: `NUL could not be
     opened.`, `The holder's log could not be opened.`, `The holder's start time could not be
     read.`, or Windows' own text for the failure.
     **When Windows also refuses to end a holder that was created and never ran**, the error goes on
     with `It could not be ended either, so the process <pid> is left suspended and holds nothing:
     <Windows' text>` (#0672). No record names it, and it keeps no later start from working.
   - **A start MUST NOT wait on a Windows dialog** (architect, 2026-11-24, for v0.10-T02, on
     #0217's finding; #0225; D81's change during T02). A program Windows refuses to start, such as
     a file named `.exe` that is not a program, answers with Windows' error at once, never after
     a person presses a button, whatever error mode the launcher inherited.
   - **The launcher MUST turn Windows' execution-speed power throttling off for the holder while it
     is still suspended**, between its creation and its start (D161 P1, D171 G6, #0470). The
     launcher is created by WMI, so without this the holder runs throttled whatever started the
     keeper ([Streams and environment](#streams-and-environment)). A failure to set it is ignored,
     and changes no answer.
   - **The launcher then exits 0**, whatever its answer said. If it cannot write the result, it
     exits non-zero, and its pass sees no answer (step 5). It logs nothing. The holder runs on with
     no parent.
5. **The pass waits for the result**, looking every 100 ms, until 5 seconds past the deadline (35
   seconds from the request). **When the create failed, it does not wait**: it looks once, at
   once, which is at most about 34 seconds from the request after three tries, and sooner after a
   non-zero code. **With no result by then, the pass withdraws the request by claiming it
   itself**, in the same create-new mode, with the content `abandoned`:
   - **If the pass's claim wins**, no launcher can claim the request, none starts a holder, and the
     start fails with `<why> Its request was withdrawn, so no holder was started.`
   - **If a launcher claimed it first**, that launcher may still start a holder. The pass waits on
     for its answer, up to 60 more seconds, and records the holder if one comes. If none comes, the
     start fails with `<why> A launcher claimed the request, or it could not be withdrawn, and no
     answer came in 60 more seconds, so a holder may be running unrecorded.`
   - **`<why>`** is `The launcher did not answer within 35 seconds.`, or the create's failure:
     `Win32_Process.Create could not be called: <error>` after three tries that threw or reached
     the bound, with the last try's error, or `Win32_Process.Create returned <code>.` A build that
     creates its launcher by another means names that means in place of `Win32_Process.Create`.
6. **The pass reads the result.** An error in it fails the start with that error as the reason.
7. **The pass checks, once and with no wait (but for K1's bounded second read, below), that the
   holder is still running** and is the one the
   result names, by PID, creation time and command line
   ([Trusting the record](#trusting-the-record)). A holder that is not fails the start with `The
   holder exited at once; see board-holder-ssh.<host name>.log.`, naming the host's own log. A holder that exits a moment after this check
   is recorded, and found gone by a later look or pass. **A holder still running, by PID and
   creation time, whose command line cannot be read back has not exited** (architect, 2026-11-19,
   for E0.06-T02-S04): the start fails with `The holder started, but its command line could not be
   read back to check it, so it runs unrecorded.`, and the pass leaves it running, as item 7 of
   [Starting a holder](#starting-a-holder) asks. **Nor has one that cannot be opened**: the start
   fails with `The holder started, but could not be opened to check it, so it may be running
   unrecorded.`, and the pass leaves it alone. "Exited at once" is for a holder gone, or a running
   process that is not the one the result names.
   - **The check is three reads of one open handle, in order**: the exit state, the creation time
     and the command line. They are not one atomic read, so a holder that exits at once can be
     running at the first and gone by a later one (#0269, found in #0268's investigation).
   - **K1 (D138): when the exit state says running and a later read of the creation time or the
     command line fails, the pass MUST read the exit state once more, on the same handle**, never
     by opening the PID again. **That read MUST wait up to 1 second for the exit, and no longer**
     (D138, K1, as the architect ruled on 2026-12-03 for v1.2-T01): an exiting process's command
     line is torn down before its process object is signaled, so a read with no wait, right after
     the failed one, still found an exiting stand-in running in 3 of 8 runs of the real-stub spec.
     **The wait MUST be made only on this path**, when a read after the first exit-state read
     failed: a start whose reads all succeed MUST NOT wait. A wait that reaches its bound reads as
     still running. Exited, the start fails as a holder that exited at once, with the
     same `The holder exited at once; see board-holder-ssh.<host name>.log.` as a holder found
     exited at the first read. Still running, the start fails as above: `... so it runs
     unrecorded.` for the command line, and `... so it may be running unrecorded.` for the
     creation time, which reads as a holder that could not be opened. A wait that fails reads as
     running, at either read. The second read's second counts inside the start's bounds, which it
     does not change ([Timings of a start](#timings-of-a-start)).
   - **A creation time read whole that is not the result's is "exited at once"** with no second
     read, as before: K1 changes only a read that fails.
   - **The rest of E0.06-T02-S04's rulings:** a request that cannot be written in step 1 fails
     with `The holder could not be started: The launch request could not be written: <error>`;
     the launcher exits 0 when it answered or rightly started nothing, 1 when it could not write
     the result, and 2 when its argument names no `board-holder-launch.<hex>.json`; and a holder
     the launcher created suspended whose start time cannot be read is terminated before it runs,
     the launcher answering `The holder's start time could not be read.`, with what step 4 adds when
     Windows refuses to end it.
8. **The pass removes the request, then the claim, then the result**, whatever happened. The
   request goes before its claim, so a launcher that claims the request after the claim is gone
   finds no request, and starts nothing. A pass killed during a start leaves its files behind, and
   nothing removes them later ([Q13](#open-questions)). **When the request cannot be removed, the
   claim MUST stay** (architect, 2026-11-19, for E0.06-T02-S04): the claim is what keeps a late
   launcher from claiming that request and starting a holder no pass records, so the pass removes
   the result alone, and the request and its claim are left for [Q13](#open-questions)'s cleanup.
   - **The launcher resumes the holder, then writes the result**, as step 4 reads (architect, the
     same day, for E0.06-T02-S04): a launcher killed between the two leaves a running holder that
     no pass records, which step 5's timeout reason already names; the other order would leave a
     suspended holder that passes the trust checks yet holds nothing.
   - **A pass that is killed after a launcher claimed its request breaks item 7.** The launcher
     still starts the holder and writes its result, and nothing records or reports that holder: no
     pass trusts it, none stops it, and while it holds the forwards every later start fails on
     `ExitOnForwardFailure`. The same holds for a pass killed after the result and before the
     record ([A pass that is killed](#a-pass-that-is-killed)).
9. **The pass writes the host's record** for the holder, and only then logs `started lease=<id>
   alias=<alias> pid=<pid> host=<host name>`, so a `started` line always follows its record. The
   record is the host's `board-holder.<host name>.json`,
   with `platform` off `linux/arm64` and `host` for a nondefault hostname ([A host's key and
   name](#a-hosts-key-and-name)).

**If the record cannot be written, the pass stops the holder at once**, since an unrecorded holder
could never be stopped later, and logs `failed` with the holder's PID:
- **When it is gone afterwards:** `The record could not be written, so the holder was stopped, or
  had exited: <error>`.
- **When it still runs:** `The record could not be written, and the holder could not be stopped, so
  it runs unrecorded: <error>`.

**`<error>` is the replace's own text** ([state.md, Replacing a file](state.md#replacing-a-file)):
`the file stayed in use: Windows error <n>` when the record stayed in use for the replace's 5
seconds, `the file could not be replaced: Windows error <n>` for any other failure of the rename,
which is not tried again, and `a folder is where the file belongs` when a folder is at the record's
path. A temporary file that failed before the rename is not tried again either, and is `the temporary
file could not be made: Windows error <n>`, `the temporary file could not be written: Windows error
<n>` or `the temporary file could not be flushed to the disk: Windows error <n>`. So a line reads, for example, `The record could not be written, so the holder was stopped, or
had exited: the file could not be replaced: Windows error 5`.

**Every other failure of steps 1 to 8** logs `failed lease=<id> alias=<alias> pid=- reason=The
holder could not be started: <reason>`.

**Any failure from the moment the pass decides to start** (the checks of
[Before the start](#before-the-start) included) counts to a keeper as a fast failure
([Watching](#watching)).

### Timings of a start

| Step | Bound |
|---|---|
| One create call | 10 seconds, then it is abandoned and counts as a call that threw |
| Create retries | 3 tries, 2 seconds apart: at most 34 seconds in all |
| Launcher deadline | 30 seconds after it is taken, just before the request is written |
| The request's write (step 1) | Up to 5 seconds, the replace's own wait for a file in use ([state.md, Replacing a file](state.md#replacing-a-file)), counted inside the 35 seconds below, which run from just before it |
| The pass's wait for the result, when the create succeeded | Until 35 seconds after the request, then the withdrawal |
| The pass's wait for the result, when the create failed | None: the withdrawal comes at once, at most about 34 seconds after the request is written, so about 39 after the deadline is taken when the request's write waited its 5 seconds |
| The wait after a launcher claimed first | 60 more seconds, counted from the first try to withdraw |
| The record's write (step 9) | Up to 5 seconds, the replace's own wait for a file in use, after the result |
| The longest a start can hold its pass, and so `board-holder.lock` | The withdrawal comes at most about 39 seconds after the deadline is taken (35 when the request's write did not wait), whether the create succeeded or failed, then up to 60 more, then up to 5 for the record's write: about 105 seconds |
| A start whose create failed, and whose withdrawal wins | The time of its create calls only: at most about 34 seconds after three tries, and the time of one call when that call returns a non-zero code |
| A pass that starts holders on several hosts | One start after another, never two at once: up to about 105 seconds for each host it starts on, since one pass at a time serves every host (D55; architect, 2026-11-20, for v0.07-T01) |
| Polling of the result file | Every 100 ms |

**Nothing in a start is retried in a loop (D14).** A start that fails is retried by a later pass,
under a keeper's backoff for that host. The bounded wait inside a file's replace, for the request
and for the record, is not a start retried in a loop: it is a property of the write itself
([state.md, Replacing a file](state.md#replacing-a-file)), one write that ends within 5 seconds,
and a start that a write fails is failed and left to a later pass as any other.

**Starts on two hosts never overlap**, so one set of launch files is in the state folder at a time,
and a slow start on one host delays the turns after it in the same pass, by at most its 105
seconds. Two hosts that both need a holder at logon get both in one pass. A one-pass run or a
keeper beside a pass that long finds `board-holder.lock` held and logs `skipped`, as in v0.06.

**The bound on each create call keeps a start inside its 105 seconds.** The prototype sets no bound
on a create call, so one call that hangs holds the pass, and `board-holder.lock`, for as long as it
hangs ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

> **Note.** In the prototype the launcher is the keeper's own script, run as
> `pwsh -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <script> -Launch <request>`
> (`scripts/board-holder.ps1`). It compiles its native helpers on each run, which was observed to
> take about 1 to 3 seconds of the start (D30).

### A pass that is killed

**A pass can be killed at any point, by a kill of its process or of the keeper.** What it leaves:
- **Both locks are released by the OS** when the process ends ([Locks](#locks)).
- **The record is the old one or the new one, never a mix**, because it is replaced atomically
  ([docs/state.md](state.md#the-keepers-files)). A temporary file of the replacement MAY be left
  beside it.
- **A half-finished stop keeps the record**, so the next pass checks the holder again and stops
  what is left of it.
- **Every host's turn before the kill stands, and every host's turn after it never happened.** Each
  host's record is its own file, replaced on its own, so a kill in one host's turn leaves every
  other host's record whole.
- **A half-finished start can leave a holder running unrecorded**, as in step 8 of
  [The handshake](#the-handshake), and its launch files behind ([Q13](#open-questions)).
- **No line is logged for the killed pass.** When the keeper itself was killed and the holder its
  pass was stopping is already dead, the new keeper's first pass finds no trusted holder and
  starts one at once if a lease is ready, with no grace ([Q11](#open-questions)).

## Starting the guard

**A keeper starts the guard, `agentspace-operator guard`, which stops every host that no live
lease explains** (D56, D63). The guard is the operator's: what it reads, what it stops, the
horizon it sends, its exit codes and every line of `guard.log` are
[operator.md, guard](operator.md#guard)'s, and its log and lock are
[state.md, The guard's log](state.md#the-guards-log)'s and
[state.md, The guard's lock](state.md#the-guards-lock)'s. This section says when the keeper starts
it, how, with what environment, and what the keeper logs.

- **The keeper still never talks to AWS or a host itself** (D56;
  [Where it runs](#where-it-runs)). It starts a program, as it starts holders, and that program
  does the talking. **The guard's start never waits for or reads the guard**; a keeper
  waits for a program and reads its answer in two places alone: the idle backstop's check (D130,
  which changes D56's wording for that check; [The idle backstop](#the-idle-backstop)) and, from
  #0605, the read of the sign-in's end ([The sign-in's end](#the-sign-ins-end)).
- **Why the keeper** is D56's: only the laptop knows that a lease ended, the keeper already reads
  the lease state file every 30 seconds, and its task already runs at every logon, so the guard
  needs no scheduled task of its own.
- **Everything in this section is new in v0.08.** A keeper that starts no guard is v0.07's, and
  every other section of this page binds a keeper that does, unchanged but where it says so.

### When the keeper starts it

**Only a keeper starts the guard; a one-pass run never does** (architect, 2026-11-21, for
v0.08-T01, pin P18). A one-pass
run never tries `guard.lock`, starts no guard and logs no line for one, so a person's or a check's
one-pass run beside the keeper never adds a guard run. D63 pins the start to "its first pass, then
at most once every 300 seconds"; this page reads "its" as a keeper's, since only a keeper lives
from one pass to the next and so can keep the spacing.

**The start is due at a keeper's first iteration, and after that once `-GuardIntervalSeconds`, 300
by default, have passed since the keeper's last attempt** (D63). The seconds count from the end of
the attempt, when its line has been written or dropped, and are measured on the clock every other
duration of the keeper is measured on ([Times](#times)).
- **An attempt is a start the keeper made, or tried to make and failed**, for any of the reasons
  in [The keeper's lines for it](#the-keepers-lines-for-it) (architect, 2026-11-21, for
  v0.08-T01, pin P18). So an attempt that fails is not tried again for 300 seconds, and a failure
  that lasts writes one line every 300 seconds, never one per pass (D14).
- **Finding `guard.lock` held is not an attempt** (architect, 2026-11-21, for v0.08-T01, pin
  P18). The start stays due, and the keeper tries again at the next point below at which it may.
  A guard that runs long, or that a person started, delays the keeper's start only while it holds
  the lock, and until that next point.

**Where the time of the last attempt is kept: in the keeper's own process, and nowhere else**
(architect, 2026-11-21, for v0.08-T01, pin P18). A keeper's passes all run in its one process, for
its whole life ([Watching](#watching)), so a time held in memory spans them, as each host's hold-off and count do
([The keeper's wait](#the-keepers-wait), its last paragraph). No file records it, and the keeper
writes nothing for the guard's start but its log line.
- **A new keeper starts with no last attempt, so its first iteration's start is due at once**,
  however recently the keeper before it made one. A keeper restarted by the task's trigger within
  a minute of a crash therefore starts a guard at its first iteration. `guard.lock` keeps the two
  guards from running at once, and the cost is one more guard run: one `describe-instances` call,
  and a horizon sent to each running host (D56, D57).
- **Why not a file:** a file would need its own path, bytes, access rules and a rule for a time
  that is in the future or unreadable, to save at most one guard run per keeper start. A keeper
  starts at logon and after a crash, rarely.

**When in a keeper's loop** ([Watching](#watching), step 2): at the first of these points at which
the start is due (architect, 2026-11-21, for v0.08-T01, pin P18):
1. **Just before each pass**, after the look and any wait after the look, and before the pass time
   is taken. So the first iteration's start comes before the keeper's first pass, and a keeper run
   with `-MaxPasses 1` makes it.
2. **During a wait, once: at the moment the start falls due, or at the wait's beginning when it is
   already due**, whether the wait comes after a look or after a pass. A start that then finds
   `guard.lock` held is next tried just before the next pass, never again in the same wait
   (architect, 2026-11-21, for v0.08-T01, pin P19). The keeper makes the
   attempt, or its try, then the wait runs on to the end it had: it ends neither sooner nor later
   for it, and its `grace` or `backoff` line, already written, is unchanged.

So:
- **The start never comes inside a pass.** It never runs while the keeper holds
  `board-holder.lock`, never delays a host's turn, and never changes what a pass logs. An attempt
  just before a pass delays that pass by the attempt's own time alone, which the pass time, taken
  after it, absorbs.
- **A keeper's next attempt comes no later than `-GuardIntervalSeconds` plus about one pass after
  its last**, whatever its hold-offs, when `guard.lock` is free each time the keeper tries it: a
  wait of up to `-BackoffMaxSeconds` or the grace never holds a due start back, since the start is
  made in the wait. That is the "up to 5 minutes until the next guard run" in D56's stated time,
  plus at most one pass (about 105 seconds for each host the pass starts a holder on,
  [Timings of a start](#timings-of-a-start)). A try in a wait that finds the lock held is the
  exception: the next try comes just before the next pass, which that wait can put off by up to
  its own length.
- **Two attempts by one keeper are never closer than `-GuardIntervalSeconds`.** Two keepers, one
  after the other, MAY start guards closer than that, as above.

### How the keeper starts it

**An attempt, in this order** (D63; pins P3 and P4; architect, 2026-11-21, for v0.08-T01):
1. **Try `guard.lock`, without waiting**, as [guard.lock: tried, never held](#guardlock-tried-never-held)
   says. **Held:** the keeper starts nothing, logs nothing, and the attempt does not count (above).
   **Free:** the keeper has closed its own handle on it before step 2, so the guard it starts can
   take it. **Could not be opened for another reason:** the attempt fails (below), and nothing is
   started.
2. **Find the guard's program** (below). One that cannot be found fails the attempt.
3. **Start it detached, with the argument `guard`**, through the detached start (below).
4. **Log one line**: `guard started pid=<pid>` when the start returned the process ID, or the
   `failed` line of [The keeper's lines for it](#the-keepers-lines-for-it) when any step failed.

**The program** (D63):
- **`AGENTSPACE_GUARD_CMD`, when it is set and not empty in the keeper's environment:** the full
  path of the program the keeper starts in place of the operator, so that a check can stand one in.
  A relative value is made full against the keeper's working folder before the start, since the
  guard's own working folder is the home folder, as the lease CLI makes `AGENTSPACE_PROVISION_CMD`
  full ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)). It is the
  keeper's own variable, read by no other program as a program to start, and never
  `AGENTSPACE_OPERATOR_CMD`, which the conformance harness sets to the operator under test.
- **Otherwise, `agentspace-operator.exe` in the folder the keeper's own executable runs from**, as
  every program finds another ([operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others)).
  For the installed keeper, run by the task, that folder is the install folder, `<install>`, and the
  program is D63's "the install folder's `agentspace-operator.exe`" (architect, 2026-11-21, for v0.08-T01, on
  pin P15: D63 names the install folder, and the keeper's own folder is meant, so that a keeper run
  from a build's output folder starts that build's operator and never the installed one).
- **A path that does not name an existing file is a program that cannot be found**, and the
  attempt fails. The program is looked for at every attempt, so an install that adds or replaces
  the operator is used from the next attempt on, with no keeper restart.
- **Its command line is the program, then exactly the one argument `guard`**: `"<program>" guard`.
  The keeper never passes `-Quiet` or any other argument (D63). **A `.cmd` or `.bat` program**, its
  extension compared without regard to case, is run through Windows' command interpreter as the
  lease CLI runs a provisioning run's: `<system folder>\cmd.exe /d /c "<program>" guard`, with
  `<system folder>` as [state.md, The alias file](state.md#the-alias-file) gives it, and a
  `SystemRoot` that is unset or empty makes the program one that cannot be found.
- **These lines give the arguments, not the command line's bytes**, as
  [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run) says of a run's:
  the detached start quotes by its own rule. **What the program MUST receive is exactly the one
  argument `guard`**, and a `.cmd` or `.bat` whose path holds a space MUST still run and receive
  it. A check asserts that, never the line's quoting.

**The detached start: `agentspace-detach`, as the lease CLI starts a provisioning run** (D56, D63;
[driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run), "The detached
start"; [state.md, The provisioning run's start](state.md#the-provisioning-runs-start)). What it
MUST achieve, from outside:
- **The guard is outside the Job Object of the keeper and of every process above it**: the task's
  launcher, the task, and a check's shell. It outlives the keeper that started it, as a holder does
  ([Starting a holder](#starting-a-holder), item 1).
- **It starts in a new process group, with a hidden console window, and its working folder is the
  home folder**: the keeper's `USERPROFILE`, made full against the keeper's working folder. So it
  never holds a worktree or a checkout open, and the console program it starts, the AWS CLI, opens
  no window of its own.
- **It is given none of the keeper's standard handles and inherits no handle of the keeper's**, in
  particular never `board-holder-keeper.lock`, `board-holder.lock`, or a handle on `guard.lock`,
  which the keeper closed before the start (step 1). Its standard streams are its hidden
  console's, which nothing reads, and it MUST NOT read its standard input.
- **One call, which returns the guard's process ID or fails.** At most one guard is started per
  attempt, and a failed start is not retried within the attempt (D14); the next attempt is
  `-GuardIntervalSeconds` later.
- **The call is bounded at 10 seconds, as a holder's create call is**
  ([Timings of a start](#timings-of-a-start); architect, 2026-11-21, for v0.08-T01, pin P19). A
  call that has not
  returned by then is abandoned, and the attempt fails with the `<why>`
  `The detached start failed: The call did not return within 10 seconds.`
  ([The keeper's lines for it](#the-keepers-lines-for-it)). A guard such a call still makes finds
  or takes `guard.lock` by its own rule ([operator.md, guard](operator.md#guard)), so it never runs
  beside another, and the keeper never learns of it.
- **The keeper never waits for the guard**, never tracks, looks at or stops it, and never reads
  `guard.log` or the guard's exit code. Nothing the guard does changes anything in the keeper: no
  host's state, no hold-off, no record, no line but the attempt's own.
- **There are no launch files** for the guard, no request, claim or result: `guard.lock`, which
  the guard holds for its life, is its proof of life, as `provision.lock` is a provisioning run's.

### The guard's environment

**The keeper passes the guard the environment the lease CLI passes a provisioning run, and with it
every `AGENTSPACE_*_CMD` seam the keeper was given** (pin P4; architect, 2026-11-21, for v0.08-T01; D63). The
guard's environment is the user's logon environment, with these set exactly as this list says:
- **`USERPROFILE`**, the keeper's value, made full against the keeper's working folder
  ([state.md, The home folder](state.md#the-home-folder)). The guard finds `hosts.json`,
  `guard.lock` and `guard.log` through it ([state.md, The guard's files](state.md#the-guards-files)).
- **`AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR`**, each in the guard's environment if and only
  if the keeper has it set and not empty, each made full as state.md makes a relative folder full.
  The guard reads the lease state file in the state folder it is given
  ([state.md, What moves which files](state.md#what-moves-which-files)), so it judges the same
  leases the keeper holds through.
- **`AGENTSPACE_PROXY_COMMAND`**, if and only if the keeper has it set and not empty, exactly as
  the keeper has it. It is a command line, not a folder, and is never made full.
- **Every variable whose name starts `AGENTSPACE_` and ends `_CMD`, with at least one character
  between**, its name compared without regard to case, as Windows compares one, in the guard's
  environment if and only if the keeper has it set and not empty, exactly as the keeper has it
  (architect, 2026-11-21, for v0.08-T01, pin P18: passed as given, not made full, since a seam's
  value is the harness's and the harness gives full paths). Among them
  are the operator's test seam, `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD`, `AGENTSPACE_SCP_CMD`, and
  from v1.15 `AGENTSPACE_DCVVIEWER_CMD`, `AGENTSPACE_TAILSCALE_CMD` and `AGENTSPACE_CURL_CMD`
  ([operator.md, The test seam](operator.md#the-test-seam)), and `AGENTSPACE_GUARD_CMD` itself.
- **A value of any of those that the logon environment holds and the keeper does not have set and
  not empty is removed**, so the guard never takes a folder, a ProxyCommand line or a stand-in that
  the keeper which started it did not use, as a provisioning run never does. **The keeper removes
  the names it knows**: `USERPROFILE`'s companions above, and every `AGENTSPACE_*_CMD` the specs
  name, `AGENTSPACE_GUARD_CMD` among them, since it cannot list the logon environment's own
  variables. A logon environment that sets another `AGENTSPACE_..._CMD` passes it to the guard
  (architect, 2026-11-22, for v0.08-T03; removal by pattern would need a change to the detached
  start).
- **No other variable of the keeper's reaches the guard.** `AGENTSPACE_TIMEZONE` and
  `AGENTSPACE_DIAGNOSTIC` are among those that do not (pin P4; architect, 2026-11-21, for
  v0.08-T01: the guard writes UTC times and prints no backend detail,
  [operator.md, guard](operator.md#guard)).

**Why the guard's environment differs from the holder's:**
- **A check's home has to reach the guard.** A keeper under a check runs in a throwaway home with a
  throwaway lease state file. A guard started with the logon environment would read the user's
  real registry and the real AWS CLI, find none of the check's leases, and could stop a real host.
  So the guard gets the keeper's home, state folder and stand-ins, and a check also replaces the
  guard itself ([Checking the keeper](#checking-the-keeper)).
- **The holder MUST behave as the user's own ssh** ([Streams and environment](#streams-and-environment)),
  so it gets the logon environment alone. The guard is agentspace's own program, started for the
  keeper's home, so it gets that home.
- **Under the installed task nothing changes in practice**: the keeper runs with the logon
  environment, which sets none of these, so the guard gets the logon environment and the real home.

### The keeper's lines for it

**Each attempt writes one line to `board-holder.log`, and to stdout, as every keeper line is
written** ([Log lines](#log-lines)). They are the keeper's own lines
([A keeper's own lines](#a-keepers-own-lines)): `<time>` is the current second when the line is
written, in UTC, and neither line has a `host=` field, since the guard concerns every host. Their
text is pinned here byte for byte (D56: "Its log line for the start is keeper.md's"; the text is
the architect's, 2026-11-21, for v0.08-T01, pin P18):

```
<time> guard started pid=<pid>
<time> failed lease=- alias=- pid=- reason=The guard could not be started: <why>
```

- **`guard started pid=<pid>`** is written once the detached start has returned, with the process
  ID it returned, in decimal: the operator's, or for a `.cmd` or `.bat` program, the `cmd.exe`
  that runs it. It says that a guard process was created, not that the guard ran to the end or
  stopped anything; what the guard did is in `guard.log`. **A start that returned no process ID
  writes `pid=-`**, which only a keeper built for another platform or a check's stand-in for the
  detached start can give: on Windows the start always returns the ID WMI's
  `Win32_Process.Create` gives (architect, 2026-11-22, for v0.08-T03, on #0179).
- **The `failed` line** has the grammar and the reason rules of a keeper's `failed` line, with `-`
  in every field ([A keeper's own lines](#a-keepers-own-lines)). A check tells it from the keeper's
  other `failed` lines by its reason's start, `The guard could not be started:`.
- **No line is written when the keeper finds `guard.lock` held**, as the guard itself logs nothing
  when it finds it held (D63). With a guard running, the keeper's log is silent about the guard.

**`<why>`**, by the first step that failed. Each names no path, so a line never carries the
Windows user name (AGENTS.md, "A live run on Terry's real setup MUST mask what it reads before it
prints it"):

| What failed | `<why>` |
|---|---|
| `guard.lock` could not be opened, for a reason other than its being held | `guard.lock could not be opened: Windows error <n>.`, the number alone, never the system's localized text, as a lock's error is ([Stopping a holder](#stopping-a-holder), the rulings) |
| `AGENTSPACE_GUARD_CMD` names no existing file | `The program that AGENTSPACE_GUARD_CMD names does not exist.` |
| `AGENTSPACE_GUARD_CMD` unset or empty, and no `agentspace-operator.exe` beside the keeper | `The operator program is not installed beside this program.` |
| A `.cmd` or `.bat` program, with `SystemRoot` unset or empty | `Windows' command interpreter cannot be found, because SystemRoot is not set.` |
| The detached start failed | `The detached start failed: <error>`, where `<error>` is the detached start's own error, in agentspace's words, with a Windows error as its number alone and no path; for a call that reached its bound, `The call did not return within 10 seconds.` ([How the keeper starts it](#how-the-keeper-starts-it); architect, 2026-11-21, for v0.08-T01, pin P19) |
| Any other error, a panic included, that escapes the attempt | `The start stopped on an error: <error>` |

**Examples:**

```
2026-11-21T22:00:00Z guard started pid=31244
2026-11-21T22:05:04Z guard started pid=31876
2026-11-21T22:10:09Z failed lease=- alias=- pid=- reason=The guard could not be started: The operator program is not installed beside this program.
```

### What a failed start changes

**Nothing but its own line, and when the next attempt comes** (D63):
- **No host's state changes**: no tracked holder, proof, count of fast failures or hold-off, on any
  host. No record is written or removed, and no holder is started or stopped for it.
- **No pass changes.** The attempt is never inside a pass ([When the keeper starts it](#when-the-keeper-starts-it)),
  so a pass before or after it runs, and logs, exactly as it would have.
- **No wait changes**: a wait in which an attempt failed ends when it would have.
- **The keeper never exits for it**, and `-MaxPasses` counts passes alone, never attempts.
- **The next attempt is `-GuardIntervalSeconds` later**, as after any attempt.
- **A line that cannot be logged is dropped**, as any keeper's own line is
  ([Log lines](#log-lines)), and the attempt stands: a guard that started still runs, and the
  attempt still counts.
- **A guard that started and then failed is the guard's to log**, in `guard.log`
  ([operator.md, guard](operator.md#guard)). The keeper's line for it is `guard started`.

## Watching

**A keeper (`-Watch`) runs passes in one process, for its whole life.** It first takes
`board-holder-keeper.lock` ([Locks](#locks)), then loops.

**It keeps a state for each host, and one host's state never changes another's**: the holder it
tracks there, if any, and whether that holder is proven; the host's count of fast failures; its
count of passes in a row that could not read its record (D138, K2); whether the host waits until it runs
(D252 A10); and the host's hold-off, if one is running. Every rule in this section about "the holder", "the count"
or a grace or backoff is about one host's, and applies to each host on its own (D50; the card's
"backoff and release grace per host"). **With one host, there is one host's state, and the
loop is v0.06's step for step**: every look, pass, line and wait is the same, but for the `host=`
field of [Log lines](#log-lines) and, from v0.08, the guard's start and its lines (step 2;
[Starting the guard](#starting-the-guard)), which add lines and change no look, pass or wait,
and, from #0297, the idle backstop's check (step 2; [The idle backstop](#the-idle-backstop)), which
writes to `idle.log` alone and changes no look, pass or line of `board-holder.log`, and, from
#0605, the read of the sign-in's end (step 2; [The sign-in's end](#the-sign-ins-end)), which writes
to `idle.log` alone too, and, from #0680, the looks at the waiting leases (step 2;
[Waiting leases](#waiting-leases)), which write to `attention.log` and `idle.log` alone.

1. **The look**, before the pass, at each host on which the keeper tracks a holder
   and then the others in the order their turns took in the keeper's last pass, which is
   `hosts.json`'s file order ([The hosts of a pass](#the-hosts-of-a-pass); architect, 2026-11-26,
   for v0.12-T01, pin P46). The look reads no file for that order. It checks that host's holder by
   PID, creation time and command line, against the keeper's `-SshExe` and the alias the holder
   was started or adopted with. The look reads the process only, never the record.
   - **Alive**, and tracked for at least 60 seconds (`-FastFailureSeconds`): the holder is proven,
     and the host's count of fast failures goes to 0.
   - **Alive, and younger:** nothing changes.
   - **Alive, proven or not, on a host that waits until it runs:** the wait is over, and the holder's
     `started` line is logged now ([A host that is not running](#a-host-that-is-not-running)).
   - **Gone, no longer the same process, or the check itself fails:** the holder is no longer
     tracked. If it was never proven, that is a fast failure and the host's count goes up by one;
     if it was proven, the count is unchanged. The keeper sets the host's hold-off, counted from
     this look: the longer of the release grace and, for an unproven holder, the backoff for the
     new count, and at least `-IntervalSeconds`. It logs `grace seconds=<n>` or `backoff
     seconds=<n>` for it ([Release grace](#release-grace)); with the defaults, a proven holder
     gives `grace seconds=95`. The line says so when the holder's own log shows that the host
     refused the board's ports ([A keeper's own lines](#a-keepers-own-lines); D191 F7), which changes
     no count and no hold-off.
   - **Gone, and the holder's own log shows that the host is not running:** no longer tracked, with no fast
     failure and no hold-off, and the host waits until it runs
     ([A host that is not running](#a-host-that-is-not-running)).
   - **When the look set a hold-off, the keeper waits before the pass**, as
     [The keeper's wait](#the-keepers-wait) says. With one host, that waits out its hold-off, as
     v0.06's wait after the look did. Then it goes on to the pass.
2. **The guard's start, when it is due** (v0.08, D56; its place: architect, 2026-11-21, for
   v0.08-T01, pin P18): the
   keeper tries `guard.lock` and, when no guard holds it, starts the guard and logs `guard started
   pid=<pid>` or its `failed` line ([Starting the guard](#starting-the-guard)). It is due at the
   first iteration, so it comes before the keeper's first pass, and then once every
   `-GuardIntervalSeconds`. When it falls due during a wait instead, the keeper makes it there and
   the wait runs on to its end ([When the keeper starts it](#when-the-keeper-starts-it)). It
   changes no host's state, whatever it logs.
   **Then the start of the idle backstop's check, when one is due** (#0297; D130, pins P0 and P8):
   due at the first iteration and then once `-IdleIntervalSeconds` have passed since the end of the
   last check, never while one is under way, at the same points as the guard's start, after the
   guard's start when both are due ([When it runs](#when-it-runs)). The keeper starts it and goes on
   at once: the check runs on a thread of its own (#0470, D171 G5), and its slow steps are bounded
   ([A check](#a-check)). It changes no host's state, no hold-off and no exit code, whatever it
   does or logs.
   **Then the start of the read of the sign-in's end** (#0605; D215 E1): asked for once in every
   iteration, just before the pass, and it starts a read only when one is due, at most once a day.
   The keeper goes on at once. It changes no host's state, no hold-off and no exit code
   ([The sign-in's end](#the-sign-ins-end)).
   **Then the looks at the waiting leases** (#0680; D252 A1, A19): once in every iteration, right after
   step 1's look and before any wait after it, the keeper gives them the holders it tracks now, each with
   the time from which it is tracked. A holder that the look found gone is then none of them for the whole
   of that wait. The first time, it starts them too, on a thread of their own, which then looks once a
   minute whatever the loop does. The keeper goes on at once. They change no host's state, no hold-off
   and no exit code ([Waiting leases](#waiting-leases)).
3. **The pass**, with the pass time taken now ([A pass](#a-pass)). It counts toward `-MaxPasses`
   whether or not it ran to the end. A host whose hold-off is still running gets its turn, but no
   holder is started on it ([The order of a pass](#the-order-of-a-pass)).
4. **What each host's turn did**, for tracking on that host:

| The host's turn | Then, on that host |
|---|---|
| `started` a holder | The keeper tracks it, unproven, from the end of this pass. So it does on a host that waits, where the line comes later |
| `kept` a holder it does not already track there (by PID and creation time) | The keeper adopts it: tracks it from the end of this pass, proven, since its age is unknown, in place of any holder it tracked there before. The host's count and hold-off are unchanged, and no grace follows |
| `kept` the holder it tracks there | Nothing changes |
| `lost` the holder the keeper tracks there (card #0068) | No holder is tracked. If it was never proven, that is a fast failure and the host's count goes up by one ([Release grace](#release-grace)) |
| `lost` that holder, or started one that exited at once, and the holder's own log shows that the host is not running | No holder is tracked, the count is unchanged, and the host waits ([A host that is not running](#a-host-that-is-not-running)) |
| Decided to start, and failed otherwise (any `failed` line from [Starting a holder](#starting-a-holder)) | No holder is tracked; the host's count of fast failures goes up by one |
| Stopped a holder, or tried to (`stopped`, or a `failed` stop) | No holder is tracked; the host's count goes to 0 |
| Could not read the host's record (D138, K2) | The host's count of passes in a row that could not read it goes up by one; nothing else changes ([A record that could not be read](#a-record-that-could-not-be-read)) |
| Anything else (`idle`, no line on a host in hold-off, a turn that failed before deciding) | Nothing changes, but K2's count, as below |

**K2's count, the host's count of passes in a row that could not read its record** (D138, K2,
as the architect amended it on 2026-12-03; [A record that could not be read](#a-record-that-could-not-be-read)):
**a pass counts for a host** when the host takes a turn in it and the turn cannot read the
record. **The count MUST go to 0** at a turn that reads the record (missing, not valid or
valid), whichever row above that turn is, and at every pass that works out its hosts (step 7 of
[The order of a pass](#the-order-of-a-pass)) and takes no turn on that host: a pass that takes
turns but none on that host, and a pass that finds no hosts at all. **A pass that stops before
it has worked out its hosts** (`skipped`, or failed before or in step 7 of
[The order of a pass](#the-order-of-a-pass)) **MUST NOT count or reset.**

A pass that logged `skipped`, or failed before any host's turn, changes no host's state; a pass
that worked out its hosts still resets K2's count, as the paragraph above says.

5. **If `-MaxPasses` passes have run, end the read of the sign-in's end, then the looks at the waiting
   leases, then the check under way, if any, then exit 0** ([The keeper's end](#the-keepers-end)).
6. **The hold-offs the pass set**, each counted from the end of the pass, and the waits it began, one per
   host whose turn calls for one, logged in the order of the turns:

| After the host's turn | The host's hold-off | Line |
|---|---|---|
| A failed start | The backoff for the host's count, at least `-IntervalSeconds` | `backoff seconds=<n>` |
| A stop, or a tried stop | The release grace, at least `-IntervalSeconds` | `grace seconds=<n>` |
| A turn that logged `lost` (card #0068) | The release grace, or the longer backoff if the holder was unproven, at least `-IntervalSeconds` | `grace seconds=<n>` or `backoff seconds=<n>`, with a `reason=` when the holder's own log shows the refused ports (D191 F7) |
| A refusal that begins a wait until the host runs (D252 A10) | None | `waiting` |
| Anything else | None set; a running one runs on | None |

7. **The wait**, as [The keeper's wait](#the-keepers-wait) says. With one host, it is v0.06's:
   that host's hold-off when the pass set one, else `-IntervalSeconds`. A guard's start that falls
   due during it is made then, and the wait ends when it would have (step 2). So does a check of the
   idle backstop: it is started then, and the wait never ends later for it.

**A new hold-off on a host replaces any that is running there.** A hold-off ends once its seconds
have passed on the clock the keeper measures durations on ([Times](#times)); while it runs, no
pass of that keeper starts a holder on that host. It never stops a keep, a stop or a `lost` there,
and never touches another host.

**One iteration can wait twice**: once after the look, when the look found a tracked holder gone,
and again after the pass, when that pass then failed to start a holder there. The two waits are
sequential, each with its own line, so they add: with the defaults and one host, a proven
holder's end gives `grace seconds=95`, then a failed start gives `backoff seconds=30` before the
next pass. The rule "the longer, never the sum" applies within one hold-off only
([Release grace](#release-grace)).

### The keeper's wait

**A keeper waits at two points of an iteration: after the look, only when the look set a hold-off,
and after the pass, always.** Each wait ends when the first of the keeper's hosts is due
(architect, 2026-11-20, for v0.07-T01):
- **The keeper's hosts** are the hosts of its last pass ([The hosts of a pass](#the-hosts-of-a-pass)),
  or none before its first pass (D128; until v1.0-T04, the box alone).
- **A host with a running hold-off is due when its hold-off ends.**
- **A host with none is due, after the pass, `-IntervalSeconds` after the wait began; and after the
  look, at once.** So the wait after a look is no wait at all while any of the keeper's hosts has no
  hold-off, and a host whose holder ended does not delay the pass that the others are due for.
- **The wait after the pass is never shorter than `-IntervalSeconds`**, whatever is due (D14).

**So, with the defaults:**
- **One host:** its hold-off, when one runs, is the whole wait, and the wait is v0.06's.
- **Two hosts, one's holder stopped:** that host has a 95-second grace; the other has none, so
  passes come every 30 seconds. The other host's turn keeps, stops or starts as usual in each, and
  the first host's turn starts nothing until its grace has run, then starts at the first pass after
  it.
- **Every one of the keeper's hosts in a hold-off:** the keeper waits until the first of them ends,
  so a lease that became ready meanwhile on a host that was not in the last pass gets its first
  holder only then: at most the longest hold-off, `-BackoffMaxSeconds` or the grace, after it
  became ready, as a lease did in v0.06 while the box waited out a grace or a backoff
  ([Q23](#open-questions)). It happens only while every host of the keeper's last pass is in a
  hold-off: a host with none is due at `-IntervalSeconds`.

**No error ends the loop.** Each of the look, the guard's start, the pass and the wait runs on its
own: an error that escapes one is logged as a `failed lease=- alias=- pid=- reason=<text>` line, if
the log can be written, and the loop goes on. For the guard's start, `<text>` is
`The guard could not be started: The start stopped on an error: <error>`, and the error counts as
an attempt ([The keeper's lines for it](#the-keepers-lines-for-it)). The idle backstop's check
is the exception to where its error goes: an error that escapes it, a panic included, is written
to `idle.log` as `idle failed step=check reason=The check stopped on an error: <error>`, never to
`board-holder.log`, and counts as a check ([A check](#a-check)). The check's own thread writes it, or
the loop when the error is in the check's start. **Every iteration MUST wait at least `-IntervalSeconds`, on every
path, the error paths included**, so no failure can make a tight loop (D14). A wait whose line
cannot be logged still waits its full time. An error that escapes the read of the sign-in's end is
written to `idle.log` as `idle failed step=sign-in`, and counts as the day's read
([The sign-in's end](#the-sign-ins-end)). One that escapes a look at the waiting leases is written there
as `idle failed step=waiting`, and the next look comes when it would have
([Waiting leases](#waiting-leases)).

**The keeper's state lives only in its process.** Each host's count of fast failures, tracked
holder, proof, wait until it runs and hold-off start empty in a new keeper, and so does the time of its last attempt
of the guard's start, so a new keeper's first iteration starts the guard
([When the keeper starts it](#when-the-keeper-starts-it)). So does what it knows of the idle
backstop's checks, the one under way and the end of the last, so a new keeper's first iteration
starts a check ([When it runs](#when-it-runs)). What a new keeper inherits is the
records, and its first pass adopts the holder each host's record names, if it is trusted and [its port can be reused](#requests-from-a-host). It
inherits the time of the last read of the sign-in's end as well, from `sign-in-read.json`, so it
does not read again within the day ([The sign-in's end](#the-sign-ins-end)). And it inherits what
`attention.log` says has begun and is not over, but none of the counts behind it, so a new keeper
counts its 15 minutes for a host from its own first check or look
([The attention log](#the-attention-log)).

### The keeper's end

**A keeper that has run `-MaxPasses` passes ends the read of the sign-in's end, then its looks at the
waiting leases, and then its idle backstop's check, before it exits** (#0470, D171 G5, D172 K8; #0605;
#0680). **A read under way** is ended at once with its program's tree, starts no further program, and
writes no line and no record. **A look under way ends the same way**: its `lease get` or `status -All`
is ended at once with its tree, no other is started, and nothing is written for it. A thread that waits
for its next look is woken at once. With no check under way the keeper then exits at once. With one
under way:
- **No further program is started**, of any of the check's four kinds
  ([Its programs](#its-programs)).
- **A `status -All`, a `status -Host` or an ssh read under way is ended at once**, with its whole
  tree, as at its bound, whether the keeper waits for its exit or for an output a descendant still
  holds.
- **A `lease release` under way MUST NOT be cut short.** The keeper waits for its end, or for its
  bound of 120 seconds. A release cut off part way could leave its host's stop unasked, with no
  later check to try it again.
- **A check cut short writes no `idle failed` line for it**, since nothing failed. A release that
  ended stands. When it was the last of its host's, the host's `alive acted` line is written; when
  the host still has leases to release, no line is written, and the next keeper's first check finds
  them. A release that failed, or passed its bound, has its `idle failed` line as ever.

**So a keeper run with `-MaxPasses 1` starts one check, and its end can cut that check short.** A
check that starts no program ends within milliseconds, and the keeper waits for that. **A keeper
that is killed ends nothing in order**: Windows closes the job of the program under way with the
keeper's process, so the program and its tree end with it, a `lease release` included
([Its programs](#its-programs)).

### Fast failures and backoff

**A fast failure is a start that did not give a live holder, or a tracked holder found gone before
it was proven**, by a look, or by a pass that logged `lost` for it. A holder found gone that was
never proven is a fast failure however long ago it started, because it may have died at any time
since the look before. **A fast failure counts on its own host only**, and a host's backoff grows
with its own count alone: a host whose starts keep failing never lengthens another host's waits.
**A holder refused because its host is not running is no fast failure**, whichever way it is found
([A host that is not running](#a-host-that-is-not-running)).

- **Only proof of life resets the count**: a look that finds the tracked holder alive at least 60
  seconds after tracking began. A stop, or a tried stop, also resets it. An idle pass does not.
  Each resets only its own host's count.
  **An adopted holder is under the same rule** (architect, 2026-11-19, for E0.06-T02-S05): it is
  proven from adoption, its count unchanged then, and a later look at least 60 seconds after
  tracking began that finds it alive resets the count, as for a holder the keeper started.
- **A panic in a look, a pass or a wait is an error the keeper does not exit for** (architect,
  2026-11-19, for E0.06-T02-S05): the keeper catches it, logs the matching reason of
  [Reasons](#reasons) with the panic's message as `<error>`, and goes on as for any other error
  there. With the pinned traits no look returns an error, so a panic is the only way those reasons
  arise; a keeper that died of one would break "never exits for an error once its loop has
  started". **A wait whose clock itself panics ends there**, its error logged, and the loop goes
  on to its next pass; `-MaxPasses` still bounds a run.
- **The keeper's program prints nothing of a panic but agentspace's own words, and never exits
  101** (architect, 2026-11-19, for E0.06-T02-S05 and E0.06-T03-S04). Its `main` installs a panic
  hook that writes nothing, since the runtime's default writes `thread 'main' panicked at ...` to
  stderr; a library MUST NOT set one. A panic that escapes to `main`, outside the loop's own
  catches (a one-pass run, or before the first pass), ends the program with exit 1 and the one
  stderr line `agentspace-keeper: The keeper stopped on an error: <panic message>`, as for any
  other error before the first pass ([Exit codes](#exit-codes)).
- **After the n-th fast failure in a row on a host, the backoff is `min(BackoffMaxSeconds,
  BackoffBaseSeconds * 2^(n-1))` seconds**, and the host's hold-off is that or `-IntervalSeconds`,
  whichever is longer. `-BackoffBaseSeconds` and `-BackoffMaxSeconds` are one pair for every host.
- **With the defaults, a start that keeps failing on a host waits** 30, 60, 120, 240, then 300
  seconds for every failure after, each logged `backoff seconds=<n>`, and each hold-off comes after
  the pass that failed. With one host, each is the keeper's whole wait, as in v0.06.
- **A holder that never connects is no fast failure** (D189, H1). It ends itself after about 120
  seconds, so it has been seen alive past 60 seconds, is proven, and resets the count. With the
  defaults, each round on its host is about 4 minutes: 120 seconds, up to one interval until it is
  found gone, and the 95-second grace, with no growing backoff. Each such round can leave processes
  running on the laptop ([Stopping a holder](#stopping-a-holder)).

### Release grace

**When a look finds a tracked holder gone, the keeper MUST NOT start a holder on that host until
`-ReleaseGraceSeconds` has passed, counted from that look (D30, E0.02-T04-S03).** A holder that
ends leaves its session on its host, which keeps the forwards until the host ends that session
([What frees the ports](#what-frees-the-ports)). A holder started there meanwhile fails on
`ExitOnForwardFailure`, and leaves another session for the host to end. **The grace is per host**: it is the host's hold-off, and another host's holders
are started, kept and stopped through it as usual ([Watching](#watching)). The forwards are bound
on each host's own loopback, so a session left on one host holds nothing on another.

**Where each grace counts from:**
- **A holder that a look finds gone:** from that look, which comes up to one interval and a pass
  after the holder ended. With one host, the wait comes before that iteration's pass.
- **A holder the keeper stopped, or tried to:** from the end of the pass that stopped it. With one
  host, the wait comes after that pass.
- **A tracked holder that a pass logged `lost` for (card #0068, below):** from the end of that
  pass. With one host, the wait comes after that pass.

**A holder ended by a release is a holder a look finds gone, with its release grace** (D59, as D63
changed it). Except for [a host asking for itself](#requests-from-a-host),
`agentspace lease release` ends every ssh client on the laptop whose
destination is the lease's alias, each with its tree, before it deletes the alias
([driver.md](driver.md), [lease-api.md](lease-api.md)). The keeper's holder, `ssh.exe -N -o
ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>`, or one under the
[earlier form](#the-holder-command), is one of them, so the release ends it, and the keeper does
not.
- **A keeper that tracks it finds it gone at its next look**, and sets the host's hold-off from
  that look exactly as for any holder that ended by itself: the release grace, or the longer
  backoff when the holder was never proven, at least `-IntervalSeconds`, logged `grace seconds=<n>`
  or `backoff seconds=<n>`. With the defaults and a proven holder, `grace seconds=95`. A holder
  released less than `-FastFailureSeconds` after the keeper began to track it is an unproven one,
  and so counts a fast failure on its host, as any unproven holder found gone does.
- **When it ends between a look and its pass's trust check**, the pass logs `lost` for it and the
  grace follows that pass, as card #0068's rule says (below).
- **When a pass comes between the release's write of `released` and its end of the clients**, the
  pass reads the lease already released while the holder still runs, and stops it as any holder
  whose lease is not ready ([Stopping a holder](#stopping-a-holder)): a `stopped` line, then the
  grace after that pass. The release then finds the holder gone. The release writes the record
  before it ends the clients
  ([driver.md, Ending a lease's connections](driver.md#ending-a-leases-connections)), so this
  third outcome is rare and allowed.
- **A one-pass run, or a keeper that does not track it**, finds a record that names a process that
  is gone, removes it, and logs `idle` or starts a holder for another of the host's ready leases at
  once, with no grace, as for any record whose holder is gone
  ([Trusting the record](#trusting-the-record)).
- **No `stopped` line is logged for it**, but in the third outcome above, since the keeper stopped
  nothing. Its lines read as a holder that ended by itself, and say nothing of the release.
- **Why the grace still applies:** the release ends only the laptop's end of the connection. The
  Session Manager tunnel never passes the close on, so the host keeps the holder's session, and the
  forwards it bound, until the host ends that session, about 90 seconds later (D59, D191 F4;
  [What frees the ports](#what-frees-the-ports)), which is what the grace waits out. It costs what the keeper's own stop at its next pass would have cost: one grace on
  that host.
- **This changes nothing for an expired lease**: nothing ends a holder at expiry but the keeper's
  stop ([Stopping a holder](#stopping-a-holder)), and the grace follows that stop.
- **A check's stub holder is not ended by a release**, since its program is `cmd.exe`, not
  `ssh.exe`, so a conformance case of a release still sees the keeper's `stopped` line. The keeper's
  side of a release ending a real holder is shown live (E0.08-T06, below in
  [Checking the keeper](#checking-the-keeper)); what the keeper does with a holder found gone is
  the same whatever ended it, which the existing cases of a killed holder show.

> **Note, observed.** Before the grace, a killed holder left the board down for 2 minutes 49
> seconds, against about 90 seconds of sshd's bound; with it, 1 minute 56 seconds, with no failed
> holder between (E0.02-T04-S03's live run, D30). These are measurements of v0.06's box, not
> requirements.

- **The default, 95 seconds, MUST be used when `-ReleaseGraceSeconds` is not given.** It is derived
  from what was measured on v0.06's box: sshd's `ClientAliveInterval` 15 times `ClientAliveCountMax` 5, plus 20 seconds
  for the probe already in flight (0.02.T1.1, D12). For another host the same rule gives its
  value: its sshd's keepalive interval times its count, plus a margin for one probe in flight.
- **One grace serves every host, the default included** ([Q19](#open-questions), closed). Every host is made from the one template and gets `box/system` from
  `sync` (D44, D46), whose sshd drop-in sets the keepalive settings v0.06's box had, so its 95
  seconds is every host's. `-ReleaseGraceSeconds` sets the grace for all of them at once. A host with other
  keepalive settings would need a grace of its own, which nothing in v0.07 makes.
  **From v0.12 the grace stays one value for every host, a host of any platform included**
  (architect, 2026-11-26, for v0.12-T01, pin P35): `-ReleaseGraceSeconds` serves every platform.
  A `windows/amd64` host's sshd drops a dead session on its own keepalive settings (D96 gives them
  the same values), and the spike (D100) is where a different bound would show.
- **The default is unchanged by the `agentspace-forwards` service** (D191 F1 to F6), and still fits it:
  the service ends a dead session once it has been silent for 90 seconds, and makes a look when that is
  due ([What frees the ports](#what-frees-the-ports)), so within about 95 seconds of the session's last
  packet. The grace counts from a look of the keeper that comes after the holder ended.
- **It applies to every holder the keeper started or adopted, whether it died or the keeper stopped
  it** (the architect's ruling, 2026-11-17). The stop terminates the holder, which leaves its
  host's session holding the forwards, so the next holder there, for the next lease, waits the
  grace from the stop.
- **It does not apply to a host on which the keeper has had no holder**, such as one whose record
  was missing when the keeper started, or one whose grace has passed: the keeper starts its first
  holder there at once. The grace keeps no state after it ends.
- **It does not apply to a holder refused because its host is not running** (D252 A10), since that one never
  had a session there ([A host that is not running](#a-host-that-is-not-running)).
- **It does not apply to a holder stopped because its record could not be written.** That stop
  runs milliseconds after the start, before ssh can have bound the forwards, so nothing is held on
  the host. That failure gets the backoff only.
- **With a fast failure, the hold-off is the longer of the grace and the backoff, never their
  sum**, and one line is logged: `backoff seconds=<n>` when the backoff is at least the grace, else
  `grace seconds=<n>`, with the seconds the hold-off has left. A grace set above
  `-BackoffMaxSeconds` therefore waits the grace.
- **Bounds.** Every hold-off, and every wait after a pass, is at least `-IntervalSeconds`. No
  hold-off or wait is longer than the greatest of the grace, `-BackoffMaxSeconds` and
  `-IntervalSeconds`. One holder's end gives one bounded hold-off on its host, and the pass after
  it starts a holder there if one of the host's leases is ready, so the grace cannot keep the board
  down for good.
- **With the defaults, a started holder that keeps dying unproven waits** 95 (`grace`), 95
  (`grace`), 120 (`backoff`), 240 (`backoff`), then 300 (`backoff`) seconds before each next start.

**Card #0068 (a holder that dies mid-pass skips the grace) is carried in here as a requirement.**
- **When the keeper tracks a holder on a host and its pass finds no trusted holder there** (the
  tracked one's process gone or no longer the same process, the host's record missing, or the
  record naming a process that is not trusted), **the pass MUST NOT start a holder on that host,
  and logs `lost`** for the tracked holder. A record that could not be read is not this row: it
  holds the turn, with no `lost` ([A record that could not be read](#a-record-that-could-not-be-read);
  D138, K2). A record that names another holder that is trusted is
  kept or stopped instead ([The order of a pass](#the-order-of-a-pass)). The keeper then stops
  tracking it, counts a fast failure on that host if it was never proven, and sets the host's
  hold-off after that pass: the release grace, or the longer backoff if the holder was unproven,
  and at least `-IntervalSeconds`, logged `grace seconds=<n>` or `backoff seconds=<n>` as for any
  other, its `reason=` included ([A keeper's own lines](#a-keepers-own-lines)). The first pass after the hold-off starts the next holder there if one of the host's
  leases is ready.
- **The grace counts from the end of that pass**, as after a stop. So the next start comes one
  wait after the pass that found the holder gone, never in that pass.
- **What the pass needs from the keeper is the tracked holder's identity**: its PID, creation time,
  lease ID and alias, which the keeper holds in its own process from the look before. No file
  carries it. A one-pass run tracks nothing, so this rule never applies to one ([Locks](#locks)).
- **The host's turn logs exactly one action line, `lost lease=<id> alias=<alias> pid=<pid>
  host=<host name>`**, naming the tracked holder and its host from the keeper's own identity of it (D35; A-09, B-38;
  [Q6](#open-questions), closed). It is logged whether or not a lease is ready. `lost` says the
  keeper no longer has the holder it tracked, whether that process ended or only its record did;
  the process, if it still runs, is left alone ([Trusting the record](#trusting-the-record)). A
  check MAY depend on the word.
  - **Why a new word:** `idle` says no lease is ready and names no holder, and `started`, `kept`
    and `stopped` each say something that did not happen. A new word lets a person see why the
    grace line after it is there.
- **The window is the time between the look and the pass's trust check**, usually a few seconds,
  but it includes the wait for `board-holder.lock`.
- **This closes #0068 once the rewrite meets it**: its done-when is a check with a stub holder that
  exits mid-pass ([Checking the keeper](#checking-the-keeper)).
- **Source:** the review of E0.02-T04-S03. In the prototype, the pass finds no trusted holder,
  removes the record and starts a holder at once; it fails under `ExitOnForwardFailure` while the
  dead session holds the ports, and only then does the grace apply. The cost is one failed holder,
  one more session for the host to time out, and up to about a minute more with no board
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
  When that pass finds no lease ready, the prototype logs `idle`, the holder stays tracked, and
  the next look applies the grace, so the gap opens only while a lease is ready. It never logs
  `lost`.

### A host that is not running

**The board's connection MUST NOT start a host** (D252 A10, #0563, #0681). Every holder is started with
`AGENTSPACE_NO_START=1` ([Streams and environment](#streams-and-environment)), so its ProxyCommand starts no
host and ends with the line `agentspace: The host is not running, and this connection may not start it; no
connection was opened.` **A stopped host stays stopped until a session connects or a lease asks for it.**
Until v1.20 a host that had stopped itself while a lease on it was still ready was started again by the
next holder.

**A keeper that finds one of its holders ended by that refusal waits until the host runs:**
- **It is found in one of three ways**: a look finds the holder gone, a pass logs `lost` for it, or a start
  fails since its holder `exited at once` ([The handshake](#the-handshake), step 7). What shows the refusal
  is the holder's own part of its host's log ([The holder's log](#the-holders-log)). Any other failed start,
  such as one whose holder may still run unrecorded, is as before, whatever that log says.
- **It is no fast failure:** the host's count MUST NOT change.
- **It sets no grace and no backoff:** the refused holder never had a session on the host, so no port is held
  there. The next pass tries again, so the tries come every `-IntervalSeconds`. With the defaults, a try comes at
  most 30 seconds and a pass's own time after the host is up.
- **There is one line for the whole wait**, `waiting host=<host name> reason=...`, when it begins ([A keeper's own
  lines](#a-keepers-own-lines)).
- **While the host waits, a try logs no line**: no `started`, no `failed` for a refusal, no `grace`, no
  `backoff`. The try that began the wait has the line it always had, `started`, `started` and then `lost`, or
  `failed`, since the refusal was not known before.

**The wait ends in one of three ways:**
- **A look finds the tried holder alive.** The keeper logs `started lease=<id> alias=<alias> pid=<pid> host=<host
  name>` for it then, with the time of that moment, before the pass's `kept`. So that line comes one interval after the
  start. The holder is proven later, as any other.
- **The host has no ready lease any more**, or a turn logs any other line for it, such as `kept` for a holder
  that a one-pass run started. The wait has no line for its end.
- **A try ends or fails for another reason.** Its count, its line and its hold-off are those of any other.

**A new refusal after that begins a new wait**, with a line of its own. A ProxyCommand that takes longer than an
interval to refuse is such a case: a look finds its holder alive first, so there is a `started` and a `kept` line,
and then a `waiting` line.

**What stays as it was:**
- **A proven holder that ends gets its release grace**, also when it ended because its host stopped. The keeper
  cannot know whether the host went down or the connection alone. So the first try after a host's stop comes after the
  grace, and it finds the refusal.
- **So the board is later than a minute after the host is up in two cases:**
  - A host that is stopped and started again within the grace. Its board can come up to about 80 seconds after it is up.
  - A host that needs more than about 120 seconds from its start to answer. The holder that found it starting ends itself
    then ([The holder command](#the-holder-command), `ConnectTimeout`). It has been seen alive for long enough to count
    as proven, so the grace follows, and the next try comes after that.
- **A one-pass run has no such state**, and logs as before.
- **An adopted holder's log is not read**, so its end is any other end.

### What frees the ports

**A dead session is one whose client is gone and never said so.** Two things on its host can end it, and
with it free `127.0.0.1:8811` and `:53147`:
- **sshd's own keepalive, on every host.** sshd asks a client that has sent nothing for 15 seconds
  whether it is there, and drops the session after 5 such asks with no answer, about 90 seconds after
  the client's end. **It counts only while the session is quiet**: any program on the host that asks
  for the board more often than every 15 seconds puts it off without end, since each request goes down
  the dead session (#0506). Until v1.13 it was all that freed the ports, so such a program kept the
  board down.
- **From v1.13, on a Linux host, the root service `agentspace-forwards`** (D191 F1 to F6, #0512). It
  finds the sshd session that listens on the board's ports, and reads how long that session's connection
  has received nothing from its client, which no request on the host changes:
  - **It looks every 5 seconds. Once the silence is 30 seconds or more, the next look comes sooner when
    the end is due sooner** (F2).
  - **From 30 seconds of silence, each look opens and closes one connection to the held port** (F3). A
    live client answers it, and the silence ends. Without it, a live session that only streams output
    would read as silent.
  - **At 90 seconds of silence it ends that one session** (F4), whoever asks for the board meanwhile,
    **but only once a connection of its own to that session has gone unanswered for 55 seconds.** So a
    live session is never ended for having only streamed output, and a session already dead when the
    service starts is ended about 55 seconds after the service's first look.
  - **It never acts on a guess** (F5): what it cannot read, or a port held by anything but an sshd
    session with one connection, it leaves. sshd's keepalive is then all that frees the ports there.
- **A Linux host gets the service at its next full provisioning run or `sync`** after v1.13's install,
  and has sshd's keepalive alone until then. **A `windows/amd64` host has a loop of
  its own from v1.15's install**, `agentspace-forwards.ps1` (D206 W6b; [operator.md, The board's ports on a Windows
  host](operator.md#the-boards-ports-on-a-windows-host)), and sshd's keepalive alone until then.
- **The keeper has no part in either.** It neither asks the host nor learns which of the two freed the
  ports. It waits the grace, starts a holder, and says when the host refused that holder its ports
  ([A keeper's own lines](#a-keepers-own-lines); D191 F7).

### What a keeper does over time

**With the defaults, as seen in `board-holder.log`.** Each row is about one host, and its lines
carry that host's `host=` field where [Log lines](#log-lines) gives one; with several hosts, each
pass also logs a line for every other host it acts on.

| Event | Lines |
|---|---|
| Logon with a lease ready and no record | `started`, then `kept` every 30 seconds or so |
| Logon with ready leases on swimcoach's host and on another host, and no record | `started ... host=swimcoach`, then `started ... host=<host name>` in the same pass, in the registry's order; then a `kept` line for each in every pass |
| A person's hand edit of `hosts.json` takes another host's record out of `ready` while its holder runs (nothing in agentspace does, D48) | `stopped ... host=<host name>`, then `grace seconds=95 host=<host name>`; the other hosts' lines go on as before, a pass every 30 seconds while one of them has no hold-off |
| A holder on another host keeps failing to start | Its `failed ... host=<host name>` lines, with `backoff ... host=<host name>` hold-offs growing to 300 seconds; another host's `kept` line every 30 seconds or so throughout |
| Logon or restart with a running, recorded holder | `kept` on the first pass, with no new holder and no new login on the host |
| The lease expires | `stopped`, then `grace seconds=95`, then no line for that host (or `started` for another ready lease), since a host with no record, no tracked holder and no ready lease is in no pass (D128) |
| The lease is released, from v0.08 (D59) | No `stopped` line: the release ended the holder. Within about 30 seconds `grace seconds=95`, from the look that found it gone, or `lost` and then `grace seconds=95` when it ended between a look and its pass; or, when a pass came between the release's write and its end of the clients, `stopped` and then `grace seconds=95`; then `idle` (or `started` for another ready lease) |
| The holder is killed | Within about 30 seconds, `grace seconds=95`; then `started` |
| The holder ends between a look and its pass, or its record is removed | `lost` for it, then `grace seconds=95`; then `started` if a lease is ready |
| A holder that exits at once (the ports still held) | `failed ... reason=The holder could not be started: The holder exited at once; ...`, then `backoff seconds=30` |
| The host refuses a holder the board's ports, and the holder ends after its start was recorded (D191 F7) | `started`, then within about 30 seconds `grace seconds=95 host=<host name> reason=The host refused the board's ports.`, or `lost` and then that line when it ended between a look and its pass; then `started`. Refused again and again before it is proven, the same reason on each line, whose waits grow to `backoff seconds=300` |
| The host stops, or stops itself, while a lease on it is ready (from v1.20, D252 A10) | Within about 30 seconds `grace seconds=95`; then `started`, and at the next look `waiting host=<host name> reason=The host is not running, and the board's connection does not start it.`; then no line for that host for as long as it is down, with a try about every 30 seconds |
| That host is up again | `started`, one look after the try that found it up, and then `kept`: at most about a minute after it is up |
| Another connection holds the forwards | `failed ... reason=The holder could not be started: The holder exited at once; ...` after each start, with `backoff` waits growing to `backoff seconds=300` |
| A holder never connects: its far end sends no first line | `started`, then `kept` every 30 seconds or so; it ends itself about 120 seconds after its start, and within about 30 seconds `grace seconds=95`, or `lost` and then `grace seconds=95` when it ended between a look and its pass; then `started`, and the same round about every 4 minutes, with no `backoff` line |
| A second keeper starts | One `another keeper is running pid=<pid>` line, from the second keeper, which exits |
| The keeper is killed | No line. The task starts a new keeper within about a minute, and its first pass logs `kept` for a holder that still runs, or `started` or `idle` |
| A keeper starts, from v0.08 | `guard started pid=<pid>` before its first pass's lines, then one about every 300 seconds, with no `host=` ([Starting the guard](#starting-the-guard)) |
| A guard is still running when the start falls due | No line; the start comes at the next point at which no guard holds `guard.lock` |
| The guard's program is missing, or `guard.lock` cannot be opened | `failed lease=- alias=- pid=- reason=The guard could not be started: ...` about every 300 seconds, and every host's lines as before |
| From #0432, a host none of whose proof is under an hour old while a lease on it is live, a resident lease included | No line in `board-holder.log` for it. In `idle.log`, one `alive acted` line for the host at the first check that finds it stale; the release ends its holder, and `board-holder.log` shows the grace after it as for any release ([The idle backstop](#the-idle-backstop)) |
| From #0680, a `pending` lease that nobody has touched for an hour | No line in `board-holder.log` for it. In `idle.log`, one `alive acted` line for its host at the next check, whatever the host is or does ([A check](#a-check), step 2) |
| From #0680, a lease that has waited for 15 minutes, or a host that could not be read, or that runs with no board connection, for as long | No line in `board-holder.log` for it. In `attention.log`, one `begun` line, and one `over` line when it ends ([The attention log](#the-attention-log)) |
| From #0605, the AWS sign-in ends within 8 days, or has ended | No line in `board-holder.log`. In `idle.log`, one `sign-in ends` or `sign-in ended` line a day ([The sign-in's end](#the-sign-ins-end)) |

**Passes are spaced by the wait plus the pass's own time**, so a keeper notices a holder's end up
to `-IntervalSeconds` after it, and the grace counts from that notice. A pass that starts holders
on several hosts takes the time of each start ([Timings of a start](#timings-of-a-start)).

## The idle backstop

**From #0432, a keeper's idle backstop is the proof-of-life check: a lease needs proof of life, and
a host none of whose proof is under an hour old has every live lease on it released** (D153 F10,
F11, F13; D156 T10, T11). It replaces the backstop of #0297 (D122, D129, D130), which released
every lease and stopped every host when Terry had typed nothing for a threshold; D153 F13 retired
that. This section is the check's whole contract: what proves a host alive, how a running host is
read, when a check runs, its steps, the programs it starts, its log, its arguments and its
conformance cases. Its rules cite D153's F10, F11 and F13 and D156's T10 and T11, and the spec
writer's pins of D130 that still hold, as "D130, pin Pn".
- **A host is alive while its newest proof is under an hour old** (D153 F10): `now - proof` less
  than 3600 seconds, a constant, not an argument. A proof exactly an hour old is stale.
- **The proof of a host is the newest of three times** (D156 T10, S1;
  [A host's proof of life](#a-hosts-proof-of-life)): the newest line of any session on the host,
  Claude Code's or Codex's (D197 L1), the host's proof file or Codex's thread history, whichever is
  newer (D197 L2), and the recorded proof of its live leases.
- **A stale host's live leases are released, each with `lease release <id> --silent-hour`, and nothing else is
  done** (D156 T10, S6): no host is stopped by the check. The lease CLI's last release stops the
  host by D153 F3, from E1.05-T02-S01's install (#0430, 2026-12-12), and the guard still stops a
  host no live lease explains, within 25 minutes of its last lease's end (D56). **A resident lease is a
  lease like any other** (D153 F10): it is released when its host is stale, and kept when its host
  is alive.
- **A release for silence ends the lease and preserves its disk hold until expiry** (D265 H14).
  On the new terms a project MAY release it explicitly before then to end its part of the hold
  and name the disks to keep. The keeper itself names none.
- **A `pending` lease is judged by its own hour as well** (D252 A2, #0680): one that nobody has touched
  for an hour is released whatever its host is or does, and whether or not a session is at work there.
  Until #0680 a host's proof kept its `pending` leases too, and one whose host was not in
  `status -All`'s report was never released.
- **It MUST NOT act on a guess** (D122, kept by D156 T10, S4). A host whose proof cannot be read is
  left with one `idle failed` line, and the other hosts are still checked; a lease state file that
  cannot be read, or a `status -All` that gives no report to judge, leaves everything it would have
  judged. **A `status -All` that exits 1 is judged host by host from #0514** (D191 I4): one failed host
  no longer costs the check every other. A host its report gives no state for is one that cannot be
  read, and is left.
- **A running host of every platform is read** (D206 W3, #0554): `linux/arm64`, `linux/amd64` and
  `windows/amd64`. Until #0554 a running host off `linux/arm64` was always left, so its leases lasted
  until something else ended them.
- **It pushes nothing to Terry** (D130, R2 on pin P3). Its lines go to `idle.log`, and the keeper
  session's follower relays them to him (handoff-v1.0-keeper.md, AGENTS.md). A host that it could not
  read for 15 minutes is said in `attention.log` as well ([The attention log](#the-attention-log)).
- **Nothing here changes a pass, a holder, the guard's start, a lock, `board-holder.log` or an exit
  code** ([What a check changes](#what-a-check-changes)). A one-pass run never runs a check.

### Terry's input

**Retired by D153 F13 at #0432's install.** Until then the backstop read Terry's input, a
transcript line with the human-origin mark, from the laptop's transcripts and each running host's,
and waited for a threshold (`-IdleSeconds`) held off by running turns' milestones copies. **From
#0432 a keeper MUST NOT read the laptop's transcripts or the milestones copies**, and a host's
transcript lines count whatever their origin ([A host's proof of life](#a-hosts-proof-of-life)).
The warning, the gate, the resident cap and `down` went with it (D156 T10, S6).

### A host's proof of life

**The proof of a host is the newest of these three times** (D156 T10, S1), each truncated to the
whole second:
1. **Its transcript time**: the latest `"timestamp":"<t>"` in any Claude Code transcript under the
   host user's `~/.claude/projects`, or, from v1.14, in any of Codex's rollout files under
   `~/.codex/sessions` and `~/.codex/archived_sessions` (D197 L1), whatever the line's origin, among
   the files written in the last 120 minutes ([A running host's read](#a-running-hosts-read)). Any
   session's work on the host is proof (D153 F11).
2. **Its proof file's time**: the last modification time of `/var/lib/agentspace/alive`, which
   `agentspace-touch` and the host's own proof write (D153 F11), **or of Codex's thread history when
   that is newer** (D197 L2): each `~/.codex/thread_history*.sqlite-wal` that is not empty. Codex
   keeps its turns there too, so its work is still proof after a release of Codex that moves or
   changes its rollout files. Nothing else under `~/.codex` is proof (D197 L4), the thread history's
   main file among it, and an empty `-wal` is none, for the reasons [operator.md, The proof of
   life](operator.md#the-proof-of-life), gives.

   **On a `windows/amd64` host** (D206 W3) the transcripts are those under the login user's
   `%USERPROFILE%\.claude\projects`, and the proof file is `C:\ProgramData\agentspace\alive`, which
   the boot task and every `agentspace-touch` stamp. Codex is not on a Windows host in v1.15, so
   nothing of Codex's is read there.
3. **Its recorded proof**: the newest, over the host's live leases, of each lease's `touched_at`,
   or its `created_at` where it has none ([state.md, What a recorded touch adds](state.md#what-a-recorded-touch-adds)).
   `agentspace lease touch` and a renew write `touched_at`; a lease's creation is its first proof,
   so a host just started is not released before it has been used (D153 F10).
   **The host never reads it**: the host's own proof stop reads only the proof file, its sessions'
   files and its boot ([operator.md, The proof of life](operator.md#the-proof-of-life)). From v1.08 a
   `lease touch` or a renew of a `ready` lease on a Linux host also makes one ssh connection through
   the lease's alias, and that connection stamps the host's proof file, so it is proof there too
   (D171 G4, D172 K6, which replace D158 U8 for them). **Recorded proof alone still holds off only
   this check's releases** in four cases: a lease's creation, a touch of a `pending` lease, a
   `windows/amd64` host until v1.15 (D206 W4a), and a connection that failed, which the command
   reports as a warning. A host whose only proof for an hour is of that kind stops itself while its leases stay live, and
   the next connection through a `ready` lease's alias starts it again.

**A host here is a host key's host** ([A host's key and name](#a-hosts-key-and-name)): the live
leases whose project, platform and hostname match it, whatever the registry says of it. **The live leases**
are every record stored `ready` whose `expires_at` is strictly after `now`, and every record stored
`pending`, of any project, resident or not. A `pending` lease that nobody has touched for an hour is
released before the hosts are judged, and is not one of its host's live leases there
([A check](#a-check), step 2).

### A running host's read

**A running host is read through the operator's alias, by one `status -Host` and one ssh**
(D156 T10, S4 and S5; D156 T11). **It is so on each of the three platforms, `linux/arm64`,
`linux/amd64` and `windows/amd64`** (D206 W3, #0554); what differs is step 1's `-Platform` and step
2's remote:
1. The keeper MUST run `"<op>" status -Host <target> [-Platform <os/arch>] -Quiet`, bounded
   at 60 seconds. It reads the exit code and discards the output. The operator signs the host's
   certificate and writes its alias ([operator.md](operator.md#how-the-operator-reaches-a-host)).
   For the original hosts the target is `<project>`. For all others it MUST be
   `<project>.<hostname>`. Only the original `linux/arm64` host omits `-Platform` (D260 P2).
   If the command fails to start, times out or exits with a nonzero status, the keeper
   MUST treat the host as unreadable.
2. **`"<ssh>" -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30 -o
   SetEnv=AGENTSPACE_NO_PROOF=1 agentspace-host.<host name> "<remote>"`**, bounded at 90 seconds,
   its stdout read and its stderr discarded, where `<remote>` is one argument. For a `windows/amd64`
   host it is [the Windows read](#the-windows-read)'s line. For a `linux/arm64` and a `linux/amd64`
   host it is exactly this text:

   ```
   { find -H ~/.claude/projects -name '*.jsonl' -mmin -120 -print0 2>/dev/null | xargs -0 -r grep -a -h -o '"timestamp":"[^"]*Z"'; find -H ~/.codex/sessions ~/.codex/archived_sessions -type f -name '*.jsonl' -mmin -120 -print0 2>/dev/null | xargs -0 -r grep -a -h -o -E '"timestamp":"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3])(:[0-5][0-9]){2}(\.[0-9]{1,9})?Z"'; } | sort | tail -1; { stat -c "alive $(printf '\045')Y" /var/lib/agentspace/alive; find -H ~/.codex -maxdepth 1 -type f -name 'thread_history*.sqlite-wal' -size +0c -exec stat -c "alive $(printf '\045')Y" {} +; } 2>/dev/null | sort -n -k 2 | tail -1; echo read-ok
   ```

   **The two agents' patterns differ on purpose** (D197 L1). Codex is updated at every host's boot,
   so a time in one of its files that is not in the form below MUST count as no proof, and its
   pattern takes only that form. A Claude Code transcript's is looser, so that a time in another
   form makes the host unreadable, as it did before. A day that its month does not have, such as 31
   February, passes Codex's pattern too, and makes the host unreadable (step 3). **The answer keeps
   the form it had** (step 3), and a host with no `~/.codex` answers as before.

   **`-a` reads a file with a NUL byte in it as text**: `grep` takes one for a binary file, and
   prints a message in place of its times. **`-H` follows a starting folder that is itself a symlink
   to a folder**: `~/.claude/projects`, `~/.codex` and Codex's two folders MAY each be one, and the
   host's own check reads them the same way ([operator.md, The proof of
   life](operator.md#the-proof-of-life)). No symlinked folder below them is followed, and no rollout
   file or `-wal` that is a symlink is read. A Claude Code transcript that is itself a symlink made
   within the window is read here, where the host's own check reads none.

   **A time ahead of now is taken as it stands, and is proof**, whichever of the two lines gives it.
   The host's own check drops one more than 5 minutes ahead, so such a time holds a host here and not
   there. **A folder or a file that cannot be read is proof now for the host's own check, and no proof
   for this read**, which runs as the host user, so the keeper can release the leases of a host that
   holds itself up. This is true of both agents, and was of Claude Code before v1.14. No code answers
   it: the proof file and every other file still speak for the host here, and the host's own check
   holds the host up by itself.

   These are the program's arguments, not its command line's bytes: **what ssh MUST receive is
   exactly these ten arguments** (four `-o` pairs, the alias and the remote), the last one the
   remote whole, however the start quotes it. **The remote MUST hold no `%`** (#0432's review): a
   `.cmd` or `.bat` ssh, such as the conformance stand-in, is given its arguments through cmd.exe,
   which expands a `%` even in quotes, so the start refuses one and the read cannot start. `stat`'s
   `%Y` is written `$(printf '\045')Y`, which the host's shell turns into `%Y` before `stat` runs;
   the crate's own test checks every argument of the read against that rule on every target.
   **`SetEnv=AGENTSPACE_NO_PROOF=1` MUST be sent** (D156
   T11): the host's own proof MUST NOT count the keeper's read as a session's work, or every read
   would keep its host alive. **That holds on a Linux host**, whose `sshrc` stamps the proof file at
   every connection but one that carries it. A Windows host is sent the variable too and does not take
   it: it has no `sshrc`, and stamps nothing at a connection. Four connections to a real Windows host
   on 2026-12-26, at 8:09am Eastern, did not move its proof file. **ssh MUST also be
   started with `AGENTSPACE_NO_START=1` in its own environment, which reaches the alias's
   ProxyCommand on the laptop** (D171 G2, D172 K3, #0470): a host that stopped after `status -All`
   reported it running MUST NOT be started by the keeper's read of it, live lease or not. The ProxyCommand then opens no connection, ssh exits other than 0,
   and the host is unreadable. The two are told apart by whom they tell: `SetEnv` tells the host,
   and the environment variable tells the ProxyCommand. **The token push that this connection's
   ProxyCommand makes when one is due gives no proof either** (from v1.20; D252 A13; #0676): the push
   asks for none by itself ([operator.md, What the laptop sends](operator.md#what-the-laptop-sends),
   step 2). Until then each due push kept the host alive for one hour more.
3. **Its stdout, split into lines at each line feed**, a carriage return before the line feed
   dropped and an empty piece after the last line feed ignored, MUST be, in this order: at most one
   line `"timestamp":"<t>"`, where `<t>` is a UTC time `YYYY-MM-DDTHH:MM:SS`, optionally a `.` and
   one to nine digits, then `Z`, naming a real time; then at most one line `alive <seconds>`, its
   seconds one to eighteen digits from the Unix epoch; then a last line `read-ok`. The time line,
   if any, is the host's transcript time, the newest of either agent, and the alive line, if any,
   the newer of its proof file's time and its Codex thread history's. A host with no transcript or
   rollout file in the window, no proof file and no thread history reads as neither, not as
   unreadable.

**No program is started for a running host whose platform does not fit** (D206 W3;
[A check](#a-check), step 5): its leases' platform is none of the three, or the report's `Platform`
line is not that platform's.

**A host is unreadable** when step 1 fails; when ssh cannot be found or started, passes its bound, or
exits other than 0 (a `windows/amd64` host's exit of 3 has a reason of its own); when its stdout has
no `read-ok` as its last line; when an `alive` line is not of its form or comes twice; or when any
other line is not one time line of the form above ([Its log](#its-log) gives each reason).

#### The Windows read

**A `windows/amd64` host's remote is one line that runs a script under PowerShell 7** (D206 W3):
`C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -EncodedCommand <base64>`, made as the
operator makes its own ([operator.md, The remote command on
Windows](operator.md#the-remote-command-on-windows)). The script is the constant `WINDOWS_READ` in
`crates/agentspace-keeper/src/idle.rs`. It writes nothing on the host and stamps nothing.
- **It MUST run under `pwsh`, not Windows PowerShell 5.1.** Every host with a ready lease has
  PowerShell 7, the host's own check runs under it, and 5.1 was seen not to read its stdin over ssh
  while the laptop held it open (`remote_command_in_pwsh`, in `agentspace-windows`).
- **Its answer has the form of step 3**: at most one time line, at most one `alive` line, then
  `read-ok`.
- **The time line is the latest `"timestamp":"<t>"`**, compared as ordinal text, on any line of any
  `*.jsonl` under the projects folder, a subagent's included, in a file last written in the last 120
  minutes. **The last write time MUST be asked of the file itself**, never taken from the folder's
  listing: Windows MAY bring a listing's time up to date only once the file is closed, and a session
  can hold its transcript open. The file's own time was shown current on a real Windows host on
  2026-12-26, for one writer that held one file open after it was aged 3 hours, and flushed a line to
  it. Whether Claude Code holds its transcript open between lines is not known. Each file is opened sharing read, write and delete, so a session that
  is writing it is not refused. **It is read line by line, never whole**, since a transcript can be
  large: one of 300 MB took PowerShell 7 1,331 MiB whole and 129 MiB line by line, in the same time
  (measured on Linux, 2026-12-26).
- **The `alive` line is the proof file's last write time**, in whole seconds.
- **Any error ends the script with no `read-ok`, so the host is unreadable and is left** (D122). A
  projects folder or a proof file that is not there is no proof, not an error, and a file that goes
  away between the listing and its open is passed over. A linked folder below the projects folder is
  not followed, so a transcript in one is no proof, as on Linux and in the host's own check. This differs on purpose from the Linux read,
  where a file or a folder that cannot be read is no proof. The host's own check counts one as proof
  now, so the two agree that such a host is not stopped.
- **The exit says which error it was.** A projects path that is not a folder or cannot be reached, a
  folder below it that cannot be listed, and a file in the window that cannot be read end the script
  with exit 3 and nothing on its stdout, and the host's line says `A transcript on the host, or its
  folder, could not be read.` Any other error, such as a session whose `USERPROFILE` is not set
  or names a folder that is not there, or a proof file that cannot be reached, ends it with exit 1. Its text goes to stderr as plain text (D206 W5a),
  which the keeper discards.
- **A time in another form makes the host unreadable**, and a time ahead of now is taken as it
  stands, as a transcript's is on Linux.
- **The line holds no `%`, no `=` and no quote**, so a `.cmd` or `.bat` ssh can be given it, and
  cmd.exe's line stays under its limit of 8,191 characters. The crate's own test checks both on every
  target.

### When it runs

**Only a keeper runs a check; a one-pass run never does** (D130, pin P8), so a person's or a
check's one-pass run beside the keeper never starts a program for it.
- **A check runs on a thread of its own, and the loop only starts it** (#0470, D171 G5). Until then
  it ran in the loop, and held its passes and waits for as long as its programs ran. Nothing but the
  check runs there: the passes, the looks, the waits, the guard's start and `board-holder.log` stay
  the loop's.
- **At most one check runs at a time.** A check that would fall due while one is under way is
  skipped, with no line.
- **A check is due at a keeper's first iteration, and after that once `-IdleIntervalSeconds`, 300
  by default, have passed since the end of the last check**, measured on the clock every other
  duration of the keeper is measured on ([Times](#times)). A check ends when its last line has been
  written or dropped, or, for a check that writes no line, when its last step ends. A check whose
  thread Windows cannot start is one `idle failed step=check` line ([Its log](#its-log)), and counts
  as a check that has ended.
- **It is started at the guard's start's points** ([When the keeper starts
  it](#when-the-keeper-starts-it); pin P8), after the guard's start when both are due at one point:
  1. **Just before each pass**, after the look, any wait after the look and the guard's start, and
     before the pass time is taken. So the first iteration's check starts before the keeper's
     first pass, and a keeper run with `-MaxPasses 1` starts one.
  2. **During a wait, once: at the moment it falls due, or at the wait's beginning when it is
     already due.** The wait then ends when it would have: a wait never ends sooner or later for a
     check. **The moment is planned when the wait begins, and again after a guard's start made in
     it**, so a check under way then is not followed by another in that wait: its end is seen at the
     next of these points, just before the next pass or in the next wait.
- **It is never started inside a pass**, never holds or waits for any lock of the keeper's, and
  never delays a host's turn. **A check that finds a stale host still ends**, in a bounded time (pin
  P0): at most each bound, plus the kill of a tree that reaches it (up to 15 seconds): 120 seconds
  for `status -All`, 150 for each running host read and 120 for each release
  ([Its programs](#its-programs)). Passes go on meanwhile, at their own times. **The records come
  first** (D156 T10, S2), so a check in which every host's recorded proof is fresh, and no `pending`
  lease has gone an hour without a touch, starts no program at all.
- **`-MaxPasses` counts passes alone**, never checks, and the keeper's end ends a check under way
  ([The keeper's end](#the-keepers-end)).
- **Whether a check is under way, and the end of the last one, live in the keeper's process alone**
  (pin P8), as the time of the guard's last attempt does. A new keeper starts with none. **From one check
  to the next a keeper keeps one thing** (#0680): for each host that the last check could not read, when
  the first check of that unbroken run of checks ended
  ([A host that could not be read](#a-host-that-could-not-be-read)).

### A check

**One check, in this order** (D156 T10, S2 to S7), from its first step to its last on its own
thread ([When it runs](#when-it-runs)). A keeper that ends stops it between any two programs, or in
a read ([The keeper's end](#the-keepers-end)). **The check's time, `now`, is the current UTC
second when step 1 begins**, and every host is judged against it, as a pass uses its pass time.

1. **Read the lease state file**, `<state folder>\leases.json`, as a pass reads it, without a lock
   ([Which leases are ready](#which-leases-are-ready)). A missing file is no leases. One that
   cannot be read or is not valid: one `idle failed step=leases` line, and the check ends with
   nothing done.
2. **Release each `pending` lease that nobody has touched for an hour** (D252 A2, #0680): one whose own
   recorded proof, its `touched_at` or its `created_at` where it has none, is an hour old or more at
   `now`, whatever its host is or does. One a second younger is kept.
   - **They go host by host**, in the file's order of each host's first such lease, and within a host in
     the file's order, each by `"<cli>" lease release <id> --silent-hour`. An exit of 0 or 3 counts as released, as
     in step 8.
   - **The lease state file is read again just before each release**, and a lease that is no longer
     `pending`, or was touched, is left. A file that cannot be read or is not valid at that point: one
     `idle failed step=leases` line, and the check ends there.
   - **A release that fails is one `idle failed step=release host=<host name>` line**, and that host's
     later ones are not tried in this check. The rest of the check goes on.
   - **What was released on a host has one `alive acted` line**, `last=` the newest recorded proof of
     those leases, and `released=` and `of=` both their number, whether or not a later one failed.

   **Then work out the live leases by host** ([A host's proof of life](#a-hosts-proof-of-life)) of what
   is left: the hosts in the file's order of their first live lease, each with its live leases in the
   file's order and its recorded proof. A lease that this step was to release is none of them, one whose
   release failed included. A younger `pending` lease is, and is proof for its host as before. **With no
   live lease, the check ends here, with no further program started.**
3. **Keep every host whose recorded proof is under an hour old**, with no program started and no
   line (D156 T10, S2). **With every host kept, the check ends here.** The others are the stale
   hosts.
4. **Run `status -All` once** ([Its programs](#its-programs)). **An exit of 0 gives a report to
   judge, and so does an exit of 1** (D191 I4, #0514): the operator exits 1 when one host's part
   failed, and still reports the others. **Each of these gives none**: one `idle failed step=status`
   line, and the check ends with every stale host left. They are tested in this order:
   - **It cannot be found or started, or passes its bound.**
   - **An exit of 1 whose stderr holds the operator's sign-in message as a line of its own** (D191
     I5), its text exactly as [operator.md, AWS failures](operator.md#aws-failures) gives it, a
     carriage return before the line feed dropped: `reason=status -All exited 1: the AWS sign-in has
     expired.` **No host is judged, whatever was reported before the message.** A line that only
     contains the message is not it.
   - **An exit of 1 whose report names no host**: `reason=status -All exited 1.`
   - **Any other exit, a negative one included, however good its report looks**: `reason=status -All
     exited <n>.`
5. **Judge each stale host, in order, by what `status -All` reports of it** (D156 T10, S3): its
   part of the report is the one whose `Host` line gives its host name, up to the next line that begins
   `Host      `, whatever that line holds. A host that cannot be
   judged is left with one `idle failed step=host host=<host name>` line, **and the next host is
   still judged** (S4):
   - **Reported `State     running`, exactly**: the host is read
     ([A running host's read](#a-running-hosts-read)); one that is unreadable is left. **Two are left
     with no program started for them** (D206 W3), tested in this order:
     - **A host of a platform that is none of the three**: `reason=The keeper cannot read a host of
       this platform.`
     - **A host whose part's `Platform` line is not its leases' platform**: `reason=The status report
       gives another platform for the host.` The operator writes no such line for a `linux/arm64`
       host, so for one any `Platform` line at all is another platform's; for a host of the other two,
       so is none.
   - **Reported `State     stopped`, exactly**: it is judged by its recorded proof alone, with no
     program started for it, so a host stopped by hand or by its idle stop still has its leases
     released (D153 F14's catch-up).
   - **No `State` line** (D191 I4): `reason=The status report gives no state for the host.` The
     operator prints a host's lines only once every call for that host has succeeded, so a host whose
     part failed has its `Host` line and the failure's text alone. A host still being created has no
     state either, at an exit of 0. Until #0514 such a host had the next item's reason.
   - **Any other state** (pending, stopping): `reason=The host is neither running nor stopped.`
   - **Not in the report**: `reason=The host is not in the status report.`
6. **The host's proof is the newest of its recorded proof and what its read found.** Under an hour
   old, the host is kept with no line.
7. **Otherwise, just before the host's first release, read the lease state file again** (D156 T10,
   from #0432's review), as step 1 does, and work out the host's live leases and recorded proof
   again against the same `now`, so a `renew` or `lease touch` made while steps 4 to 6 ran, which
   can take minutes, is not lost. **Its recorded proof now under an hour old, or no live lease of it
   left: the host is kept, with no line.** A file that cannot be read or is not valid at that point:
   one `idle failed step=leases` line, and **nothing more is released in that check** (D153 F13: no
   act on a guess); releases already made stand. `last=` is the newest of step 6's proof and the
   recorded proof read here. **A residual window remains** (D156 T10): a `renew` or `lease touch`
   made between this re-read and that lease's `lease release` is not seen, and the lease is released
   all the same.
8. **Then release each lease of the host still live, in the file's order**, one at a time, with
   `"<cli>" lease release <id> --silent-hour`. An exit of 0, or of 3 (`not_found`: the lease is gone,
   [lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors)), counts as released.
   **Any other exit, a release that cannot be found or started, or one that passes its bound**:
   one `idle failed step=release host=<host name>` line, **that host's later leases are not
   tried, and no `alive acted` line is written for it**; the next host is still judged, and the
   next check finds what is still live and tries again. Releases already made stand. **When every
   release succeeded, one `alive acted` line** for the host ([Its log](#its-log)).

**A lease made after step 1 is not judged by that check**; the next check finds it. A lease that
step 7 no longer finds live is not released, and `of=` does not count it. **An error
that escapes the check, a panic included, is caught** on the check's thread and written there as
`idle failed step=check reason=The check stopped on an error: <error>` (pin P8), the loop goes on,
and the check counts as one for the next due time.

### What a check changes

**Only what its steps say: its lines in `idle.log`, the leases it releases through the lease CLI
(D156 T10, S6), and from #0680 its lines in `attention.log`
([A host that could not be read](#a-host-that-could-not-be-read)).** It stops no host and runs no `down`. The lease CLI's last release of a host
stops it by D153 F3, from E1.05-T02-S01's install (#0430, 2026-12-12), and the guard still stops a
host no live lease explains, within 25 minutes of its last lease's end (D56).
- **No host's state in the keeper changes for it**: no tracked holder, proof, count of fast
  failures, hold-off or record, on any host. A release that ends a holder is a release like any
  other, and the keeper's next look finds the holder gone and waits the grace
  ([Release grace](#release-grace)).
- **No pass or wait changes** ([When it runs](#when-it-runs)), but the keeper's end waits for what
  [The keeper's end](#the-keepers-end) says. No line of `board-holder.log` and nothing on stdout is
  written for it.
- **The keeper never exits for it, and no exit code changes** ([Exit codes](#exit-codes)).
- **A line that cannot be written is dropped**, after the log's tries ([Its log](#its-log)), and
  what the check did stands: a lease it released stays released.

### Its programs

**A check starts at most four kinds of program, one at a time, each waited for on the check's
thread, each bounded, and each killed with its whole tree when it passes its bound** (D130, pins P0,
P2 and P7; D156 T10, T11; D171 G5):

| # | Command | What the keeper reads | Bound |
|---|---|---|---|
| 1 | `"<op>" status -All` | Its exit, and its stderr, where the operator writes its report, each failed host's text and its sign-in message; stdout discarded. The report is judged at exits 0 and 1 ([A check](#a-check), step 4) | 120 seconds |
| 2 | `"<op>" status -Host <target> [-Platform <os/arch>] -Quiet` as in [A running host's read](#a-running-hosts-read) | Its exit only | 60 seconds |
| 3 | `"<ssh>" -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30 -o SetEnv=AGENTSPACE_NO_PROOF=1 agentspace-host.<host name> "<remote>"`, the remote by the host's platform ([A running host's read](#a-running-hosts-read)) | Its stdout and exit; stderr discarded | 90 seconds |
| 4 | `"<cli>" lease release <id> --silent-hour` | Its exit only; stdout, the lease's document, is discarded and never logged | 120 seconds |

**A look at the waiting leases starts two kinds, from #0680** (D252 A1, A19;
[Waiting leases](#waiting-leases)), one at a time on its own thread, so beside a check's. Every rule
below holds for them too:

| Command | What the keeper reads | Bound |
|---|---|---|
| `"<cli>" lease get <id>` | Its exit, and the last warning line of its stderr; stdout, the lease's document, is discarded and never logged | 60 seconds |
| `"<op>" status -All` | As row 1 | 120 seconds |

- **The bounds of rows 1 to 3 are pinned** (pin P2). **Row 4's is R4 of v1.0-T03's.**
- **`<op>` is the program `AGENTSPACE_IDLE_OPERATOR_CMD` names, when it is set and not empty in
  the keeper's environment, else `agentspace-operator.exe` in the folder the keeper's own
  executable runs from.** `<cli>` is the program `AGENTSPACE_IDLE_LEASE_CMD` names, else
  `agentspace.exe` there. `<ssh>` is the program `AGENTSPACE_IDLE_SSH_CMD` names, else the
  keeper's `-SshExe`, given or by default ([Command line](#command-line); pin P7;
  [operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others)).
  - **These three seams are the keeper's own variables**, read by no other program as a program
    to start, and never `AGENTSPACE_OPERATOR_CMD`, which the conformance harness sets to the
    operator under test. A relative value is made full against the keeper's working folder, as
    `AGENTSPACE_GUARD_CMD`'s is. Each is passed to the guard as every `AGENTSPACE_*_CMD` seam is
    ([The guard's environment](#the-guards-environment)).
  - **Each program is looked for at each check**, so an install that replaces one is used from
    the next check on. A path that names no existing file is a program that cannot be found, and
    fails its step.
- **A `.cmd` or `.bat` program**, its extension compared without regard to case, runs through
  Windows' command interpreter, `<system folder>\cmd.exe /d /c "<program>" <arguments>`, as the
  guard's does ([How the keeper starts it](#how-the-keeper-starts-it)); a `SystemRoot` that is
  unset or empty makes it a program that cannot be found. What the program MUST receive is
  exactly its arguments above, a path with a space included.
- **Each program inherits the keeper's own environment** (pin P7;
  [Streams and environment](#streams-and-environment)), and row 3's alone is given
  `AGENTSPACE_NO_START=1` beside it (D171 G2, D172 K3; [A running host's
  read](#a-running-hosts-read)). **Its working folder is the home folder,
  its standard input is empty, and it opens no window**: it is created with no console window of
  its own, since under the installed task the keeper has none to share (R4 of v1.0-T03). Its
  stdout and stderr are read through pipes, both at once, so neither
  fills and stalls it; what a row discards is read and dropped.
- **Each program runs in a Windows job object of its own** (D138, ruling J1; #0316): a job made
  for that one run, which ends every process in it when it is closed
  (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) and allows no breakaway. **The program MUST join it
  before it can start a process of its own**: it is created suspended, put in the job, and only
  then let run. A job that cannot be made, or a program that cannot join it or be let run, is a
  program that cannot be started, with its Windows error, and a program that never ran is ended.
  So every process the program starts, and every process those start, is in the job, whatever its
  parent did.
- **The keeper MUST turn Windows' execution-speed power throttling off for each program while it is
  still suspended** (D161 P1, D171 G6, #0470; [Streams and environment](#streams-and-environment)):
  the state is not inherited, so a program of a keeper that no foreground app owns would otherwise
  start throttled. Measured on the laptop, the three reads took about 5 times as long under such a
  keeper as by hand, and a program that turns it off only for itself still took twice as long.
- **Killed with its tree**: at its bound, or at the keeper's end for rows 1 to 3 and for both of a
  look's ([The keeper's end](#the-keepers-end)), the job is ended, and with it the program and every
  process it started, such as the AWS CLI or the ProxyCommand (pin P2), a process whose parent has
  already ended included; the step fails as one that passed its bound. **A program that ended
  within its bound while a descendant still holds its stdout or stderr open past the bound is past
  its bound too, and its job is ended the same way**, so that descendant ends (#0316). The kill
  waits up to 10 seconds for every process in the job to have ended, then up to 5 for the program
  to be reaped; a process that cannot be ended is left. **The job's handle is closed when the run
  returns, its result whatever it is**, which ends any process still in the job, so no run leaves
  a process behind. A program the keeper starts MUST NOT need a process of its own to outlive it;
  a detached start through WMI (`agentspace-detach`), such as a provisioning run's, is made by
  WMI outside the job and is not one.
- **The crate's own tests show each bound and kill, a `.cmd` run through `cmd.exe`, and the
  panic's catch** (pin P9), through a seam of the keeper's dependencies that runs a program with
  its arguments, the variables given to it and its bound, and returns its exit, stdout and stderr,
  or an error (pin P7), and through a second seam that starts a check, says where it stands and ends
  it, so the loop's own tests need no thread (D171 G5). **The
  kill's tests MUST include a grandchild that holds the program's stdout after the program itself
  has ended, shown ended by the kill** (J1), and a control showing that the fixture's tree
  outlives a kill of its root alone, which waits on a marker the tree writes at its start, never
  on a wall-clock window, and fails when the whole tree is killed (D138, ruling J2; #0339).
- **Stand-ins print to the stream the real program prints to** (pin P7): the operator's `status`
  lines to stderr, the lease CLI's document to stdout, and ssh's remote output to stdout.

### Its log

**`idle.log`, in the state folder, holds the check's lines** (D130; R2 on pin P3), and from #0605
the lines of the sign-in's read, in the same bytes ([The sign-in's end](#the-sign-ins-end)), and from
#0680 the `step=waiting` lines of the looks at the waiting leases ([Waiting leases](#waiting-leases)). Its bytes,
sharing, writer and readers are [state.md, The keeper's logs](state.md#the-keepers-logs)'s:
UTF-8 with no byte order mark, each line ending in one LF, appended whole, as `guard.log`'s are.
The file is opened for each line, an open that fails is tried up to 5 times 50 milliseconds
apart, and a line that still cannot be written is dropped. It is created with its first line.
**Its lines go nowhere else**: not to stdout, `board-holder.log`, `guard.log` or `attention.log`.

**The check's two lines, pinned byte for byte** (D156 T10, S7):

```
<time> alive acted project=<project> platform=<os/arch>[ host=<host name>] last=<time> released=<n> of=<m>
<time> idle failed step=<step>[ host=<host name>] reason=<reason>
```

- **`<time>` at the start is the current UTC second when the line is written**, in the form
  `YYYY-MM-DDTHH:MM:SSZ`, as every time in the line is ([Times](#times)).
- **The keeper MUST add ` host=<host name>` after `platform=` only for a nondefault host**.
  Readers MUST accept both forms. Without that field the line belongs to the original host
  for the project and platform ([A host's key and name](#a-hosts-key-and-name)).
- **`last=`** is the host's proof, the newest of its three times as the check found them
  ([A host's proof of life](#a-hosts-proof-of-life)), an hour old or more. In the line of step 2's
  `pending` leases it is the newest of their own recorded proofs ([A check](#a-check)).
- **`released=<n> of=<m>`**: `<m>` is the number of the host's leases still live at step 7's
  second read ([A check](#a-check)), and `<n>` the number
  released (exit 0 or 3). An `alive acted` line is written only when every one was, so they are
  equal. In step 2's line both are the number released. A host MAY have both lines from one check,
  step 2's first.
- **No warning line is written** (D156 T10, S6); the `idle warning` and `idle acted` lines of the
  backstop before #0432 are not written by a keeper from #0432.
- **`<step>`** is one of `leases`, `status`, `host`, `release` and `check`, in lowercase. The read
  of the sign-in's end has a step of its own, `sign-in` ([The sign-in's end](#the-sign-ins-end)), and so
  have the looks at the waiting leases, `waiting` ([Waiting leases](#waiting-leases)).
  **` host=<host name>`** is written for `step=host` and `step=release`.
- **`<reason>`** runs to the end of the line, under the reason rules of a pass's line
  ([A pass's line](#a-passs-line)): each run of control characters written as one space, trimmed,
  an empty one written `Unknown.`. It names no path, and a Windows error is its number alone,
  never the system's text:

| Step | When | `<reason>` |
|---|---|---|
| `leases` | The lease state file cannot be read or is not valid | `Lease state could not be read: <error>`, `<error>` as a pass's line gives it for the same file ([Reasons](#reasons)) |
| `status`, `host`, `release` | The program's seam names no existing file | `The program that <variable> names does not exist.`, `<variable>` being `AGENTSPACE_IDLE_OPERATOR_CMD`, `AGENTSPACE_IDLE_LEASE_CMD` or `AGENTSPACE_IDLE_SSH_CMD` |
| `status`, `host` | No seam, and no operator beside the keeper | `The operator program is not installed beside this program.` |
| `release` | No seam, and no lease CLI beside the keeper | `The lease program is not installed beside this program.` |
| `host` | No seam, and `-SshExe` names no existing file | `The ssh program does not exist.` |
| `status`, `host`, `release` | A `.cmd` or `.bat` program, with `SystemRoot` unset or empty | `Windows' command interpreter cannot be found, because SystemRoot is not set.` |
| `status`, `host`, `release` | The program could not be started | `<command> could not be started: Windows error <n>.` |
| `status`, `host`, `release` | It passed its bound, and was killed with its tree | `<command> did not end within <s> seconds.` |
| `status` | `status -All` exited 1 and wrote the operator's sign-in message (D191 I5) | `status -All exited 1: the AWS sign-in has expired.` |
| `status`, `host`, `release` | It exited other than 0 (for a release, other than 0 or 3; for `status -All`, other than 0 or 1, or 1 with a report that names no host; D191 I4) | `<command> exited <n>.` |
| `host` | A live lease's recorded time cannot be read | `A lease record's time could not be read.` |
| `host` | The host is not in `status -All`'s report | `The host is not in the status report.` |
| `host` | The report has the host's `Host` line and no `State` line for it: its part failed, or it is being created (D191 I4) | `The status report gives no state for the host.` |
| `host` | The host is reported in a state other than running or stopped | `The host is neither running nor stopped.` |
| `host` | The host is running, and its leases' platform is none of the three the keeper reads (#0554) | `The keeper cannot read a host of this platform.` |
| `host` | The host is running, and its `Platform` line in the report is not its leases' platform: any such line for `linux/arm64`, another value or none for the others (#0554) | `The status report gives another platform for the host.` |
| `host` | The Windows read's script is too long for one command, which the keeper's own never is (#0554) | `The read is too long to send to the host as one command.` |
| `host` | ssh to a `windows/amd64` host exits 3: its read could not read a transcript, or the folder of them ([The Windows read](#the-windows-read)). From a Linux host, 3 is an exit like any other (#0554) | `A transcript on the host, or its folder, could not be read.` |
| `host` | ssh's stdout has no `read-ok` as its last line | `The read gave no read-ok line.` |
| `host` | ssh's stdout holds an `alive` line not of its form, or two | `The read gave an alive line that is not a time.` |
| `host` | ssh's stdout holds another line that is not one time line | `The read gave a line that is not a time.` |
| `check` | An error escaped the check, a panic included | `The check stopped on an error: <error>` (pin P8) |
| `check` | Windows could not start the check's thread (#0470) | `The check could not be started: Windows error <n>.` |
| `waiting` | An error escaped a look at the waiting leases, a panic included (#0680) | `The look at the waiting leases stopped on an error: <error>` |
| `waiting` | Windows could not start the looks' thread (#0680). The next iteration tries again, and the line is written once until one starts | `The look at the waiting leases could not be started: Windows error <n>.` |

`<command>` is `status -All`, `status -Host`, `ssh` or `lease release`, never a full command line,
a host's name, an alias or a lease ID; `<s>` is the bound in seconds. The texts are this page's,
and a check SHOULD match a reason only to its first `:`, or to its end where it has none. **The
sign-in's reason is pinned whole** (D191 I5): to its first `:` it reads as another line's.

**No line carries a lease ID, an alias or a path** (pin P3): times, counts, project and host
names, platforms and the reasons above only. **Examples**:

```
2026-12-11T14:05:02Z alive acted project=itinerarywatch platform=linux/arm64 last=2026-12-11T12:58:40Z released=2 of=2
2026-12-11T14:05:09Z idle failed step=host host=swimcoach reason=ssh exited 255.
2026-12-11T14:10:11Z idle failed step=release host=agentspace reason=lease release exited 1.
2026-12-11T14:15:12Z idle failed step=status reason=status -All exited 1.
2026-12-23T14:20:13Z idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.
2026-12-23T14:25:14Z idle failed step=host host=swimcoach reason=The status report gives no state for the host.
2026-12-26T14:30:15Z alive acted project=foo platform=windows/amd64 last=2026-12-26T13:21:07Z released=1 of=1
2026-12-26T14:30:21Z idle failed step=host host=foo.linux-amd64 reason=ssh exited 255.
```

### Its arguments

**The hour is a constant, not an argument** (D156 T10, S6). **`-IdleSeconds`, `-IdleWarnSeconds`
and `-ResidentSeconds` are removed from #0432**: each is an unknown argument, `Unknown argument
'<name>'.` with the usage lines and exit 2 ([Usage errors](#usage-errors)), so a logon task that
still passes one MUST be changed before the keeper of #0432 is installed under it. **One remains,
hidden and for checks only: `-IdleIntervalSeconds` (300)**, a whole number from 1 to 86400 under
[Command line](#command-line)'s grammar, in the argument table and not in the usage lines, which
stay byte for byte as [Usage errors](#usage-errors) gives them. Its usage check comes after
`-GuardIntervalSeconds` in check 2, with its two messages: `-IdleIntervalSeconds is for -Watch.`
without `-Watch`, and `-IdleIntervalSeconds '<value>' is not a whole number from 1 to 86400.` with
it.

**The three seams, `AGENTSPACE_IDLE_OPERATOR_CMD`, `AGENTSPACE_IDLE_LEASE_CMD` and
`AGENTSPACE_IDLE_SSH_CMD`, are environment variables, not arguments** ([Its programs](#its-programs)).

### Its conformance cases

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the
keeper, in `conformance/keeper/test-unmet-keeper-idle.ps1`** (D156 T10, T11; E1.05-T01-S03,
#0432; A15 to A17 from E1.08-T01-S03, #0470; A18 to A22 from E1.13-T01-S04, #0514; A7a to A7i, in
place of A7, and A23 from E1.15-T02-S02, #0554). Each case's result is named
`keeper.md#the-idle-backstop (A<n>): <text>`, and its plants
are [conformance.md](conformance.md)'s. They replace I1 to I39, which tested the backstop D153 F13
retired. How every case runs:
- **It dot-sources `keeper-common.ps1`, with a throwaway `USERPROFILE` and state folder**, written
  `<home>` and `<state>`, no host registry, no holder and no stub holder, and a stand-in guard as
  every keeper case has ([Checking the keeper](#checking-the-keeper)).
- **The three seams name stand-ins**: each records its arguments to a file of its own in `<home>`,
  prints what the case scripts to the stream the real program prints to, and exits with the
  case's code ([Its programs](#its-programs)). The ssh stand-in prints the case's time line, its
  `alive <seconds>` line, or both, then `read-ok`, for the alias it is given.
- **The recorded proof is the case's own `<state>\leases.json`**, a lease's `created_at` or
  `touched_at` relative to the real clock, or the fixed `2026-11-17T08:00:00Z`, long stale.
- **The keeper runs with `-Watch -IntervalSeconds 1 -IdleIntervalSeconds 2 -MaxPasses <n>`**, and
  the case reads `<state>\idle.log`, sharing read, write and delete.
- **A case that needs a check's work waits for what shows it, then stops its keeper**, since a keeper
  that ends by `-MaxPasses` cuts its check short ([The keeper's end](#the-keepers-end)). The cases
  whose checks start no program (A4, A11, A14) let the keeper end.
- **Every other keeper case's check starts no program, though it runs**: their fixtures hold a
  ready lease with the fixed, long-stale `created_at`, so a check finds a stale host and goes on to
  step 4, and `keeper-common.ps1` names, for each of the three seams, a path that does not exist,
  so that check writes `idle failed step=status` and starts nothing
  ([Checking the keeper](#checking-the-keeper)).

| # | The case | It shows |
|---|---|---|
| A1 | Host `p` running; a ready and a released lease recorded long ago, and a pending one an hour before them; a transcript time 2 hours ago and a proof file 90 minutes old | The pending lease released first, with `alive acted project=p platform=linux/arm64 last=<its own time> released=1 of=1` (#0680); then `status -All`, `status -Host p -Quiet` and ssh, then the ready lease released, with `last=<the proof file's time> released=1 of=1`; no `down`; no line holds a lease ID, an alias or a path |
| A2 | As A1, but a transcript time 10 minutes ago | The pending lease goes, with its line. No other line, and the ready lease is not released |
| A3 | As A1, but the proof file 10 minutes old and the transcript time 3 hours ago | As A2 |
| A4 | A lease touched 10 minutes ago | No line and no stand-in started; the control, a touch 2 hours old, is released |
| A5 | A resident and a plain lease on host `p`, stale | Both released, `released=2 of=2` (D153 F10) |
| A6 | Hosts `alpha` and `beta` running, a stale lease each; ssh to `alpha` exits 255 | `idle failed step=host host=alpha reason=ssh exited 255.`, then `beta`'s lease released with its line; `alpha`'s left |
| A7a | Host `p.windows-amd64` running, its lease stale; a transcript time 2 hours ago and a proof file 90 minutes old | `status -Host p -Platform windows/amd64 -Quiet`, then ssh with its exactly ten arguments, the alias `agentspace-host.p.windows-amd64` and the Windows read's line; its lease released, `platform=windows/amd64`, `last=` the proof file's time (D206 W3) |
| A7b | As A7a, but the proof file 10 minutes old | No line and no release |
| A7c | As A7a, but a transcript time 10 minutes ago | No line and no release |
| A7d | As A7a, but its ssh exits 1, as the Windows script does on an error that is not a transcript's; a stale `linux/arm64` host beside it | `idle failed step=host host=p.windows-amd64 reason=ssh exited 1.` and its lease left; the other host's released with its line |
| A7e | Host `p.linux-amd64` running, its lease stale, with no fresh proof | `status -Host p -Platform linux/amd64 -Quiet`, then ssh with the alias `agentspace-host.p.linux-amd64` and the Linux remote; its lease released, `platform=linux/amd64` |
| A7f | As A7e, but a proof file 10 minutes old | No line and no release |
| A7g | As A7e, but its ssh exits 3, which names no transcript on a Linux host | `idle failed step=host host=p.linux-amd64 reason=ssh exited 3.`; its lease left |
| A7h | A running host whose `Platform` line is another platform than its lease's | `idle failed step=host host=<host name> reason=The status report gives another platform for the host.`; only `status -All` runs |
| A7i | Host `p.windows-amd64` running, its lease stale; its ssh exits 3, as the Windows script does when it cannot read a transcript | `idle failed step=host host=p.windows-amd64 reason=A transcript on the host, or its folder, could not be read.`; its lease left |
| A8 | `p` stopped with stale records (A8a); `p` stopping (A8b); `p` not in the report (A8c) | A8a: its lease released with no `status -Host` and no ssh, `last=` the record's time; A8b and A8c: one `step=host` line each, with its reason, and only `status -All` runs |
| A9 | `status -All` exits 1, and its report names no host | `idle failed step=status reason=status -All exited 1.`; only `status -All` runs |
| A10 | Two stale leases on `alpha`, one on `beta`, both stopped; the first release exits 1 (A10a) or 3 (A10b) | A10a: `idle failed step=release host=alpha reason=lease release exited 1.`, `alpha`'s second lease not tried, no `alive acted` line for `alpha`, `beta` released; A10b: exit 3 counts, `released=2 of=2` |
| A11 | A lease created 50 minutes ago, no touch, host `p` running with no host proof | No line and no stand-in started: a host just started is kept (D153 F10); the control, a lease created 2 hours ago, is released |
| A12 | `-Watch -IdleSeconds 60`, `-Watch -IdleWarnSeconds 60`, `-Watch -ResidentSeconds 60` | `Unknown argument '<name>'.` on stderr with the usage lines, exit 2 and nothing logged |
| A13 | Host `p` running, kept by a transcript time 10 minutes ago | `status -Host p -Quiet` before ssh, and ssh's exactly ten arguments, `SetEnv=AGENTSPACE_NO_PROOF=1` among them (D156 T11). ssh's environment holds `AGENTSPACE_NO_START=1`, and `status -All`'s and `status -Host`'s hold none (D171 G2); A1 shows the same of `lease release` |
| A14 | Two leases of host `p`, both stale by their records, and a stale host read; the build's real lease CLI, the program `AGENTSPACE_CMD` names, runs `lease touch` on the first alone in the case's home | That record gains `touched_at` and the other is unchanged. The real `lease touch` starts its own quiet ssh stand-in exactly once (D171 G4, #0469), and the keeper's own ssh tripwire is started 0 times. Then no line, no release and none of the keeper's stand-ins started: a touch of one lease is proof for every lease of its host (D153 F11); the control, both records stale again, releases both |
| A15 | `status -All` hangs, on a host whose every pass logs one line | At least 3 more passes run while it hangs: a check holds no pass (D171 G5) |
| A16 | As A15, over more than 3 idle intervals; then `status -All` ends | It is the only program started while it hangs; the next check's `status -All` comes no sooner than `-IdleIntervalSeconds` after it ended |
| A17 | The keeper ends by `-MaxPasses` while `status -All` (A17a), `status -Host` (A17b), ssh (A17c) or a `lease release` (A17d, A17e) hangs | A17a to A17c: exit 0 well inside the program's bound, nothing of the program left, no line and no later program. A17d, two stale leases: the keeper waits for the first release, then exits 0; the second is never started, and no line is written. A17e, one stale lease: the keeper waits, then the host's `alive acted` line is written, and exit 0 (D172 K8) |
| A18 | `status -All` exits 1: `alpha`'s part failed, its `Host` line and the failure's text with no `State` line, and `beta` is stopped; a stale lease each | `idle failed step=host host=alpha reason=The status report gives no state for the host.`, then `beta`'s `alive acted` line; `beta`'s lease released, `alpha`'s never (D191 I4) |
| A19 | `status -All` exits 1: a stopped silent host reported whole, then the operator's sign-in message | `idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.`; nothing released; only `status -All` runs (D191 I5) |
| A20 | `status -All` exits 2 with a whole report of a stopped silent host | `idle failed step=status reason=status -All exited 2.`; nothing released |
| A21 | `status -All` exits 0, and a stale host has no `State` line | `idle failed step=host host=<host name> reason=The status report gives no state for the host.`; nothing released (D191 I4) |
| A22 | `status -All` exits 1 and names `beta` alone, stopped; `alpha` and `beta` have a stale lease each | `idle failed step=host host=alpha reason=The host is not in the status report.`, then `beta`'s `alive acted` line; `beta`'s lease released, `alpha`'s never (D191 I4) |
| A23 | Host `p` on `linux/arm64` running, its lease stale; its ssh exits 0 and prints a time line and no `read-ok` | `idle failed step=host host=p reason=The read gave no read-ok line.`; its lease left |

**What the keeper crate's own tests show, and no case does**: the hour's exact edge (a proof exactly
60 minutes old is released, one a second younger kept), a ready lease past its `expires_at`, an
unreadable `leases.json`, each unreadable read but ssh's exit and a missing `read-ok`, the parse of
every read form, a failed host reported after a silent one as well as before it, a silent running
host read beside a failed one, the sign-in message with CRLF, inside a longer line, at another exit
and with no host before it, an exit below 0 (D191 I4, I5), the exact remote command of a Linux host
and that every argument of the read can be given to a batch (no `%`), on each platform the exact
arguments of `status -Host` and of ssh, every form of a platform that does not fit and a platform
that is none of the three, an ssh that exits 3 on each platform, the Windows line's script and
length, the Windows script itself run by a real PowerShell 7 against a throwaway home (its window,
its latest time, its lines, a long path, its errors and the exit of each, and on Windows alone a file
its writer holds open), the second read of step 7 (a touch, a release by hand and an unreadable file
written while `status -All` runs, which no stand-in can do, since none writes `leases.json` while a
check runs), the panic's catch, a release that fails as the keeper ends, a thread that cannot be
started, and the throttling of the keeper and of each program it starts (D171 G6). The crate's tests
T1 to T17 are E1.05-T01-S03's, and the `reread_` tests and the read's cmd quoting test are from its
review. The `untouched_` tests, of step 2's releases, and the `unreadable_` tests, of
[A host that could not be read](#a-host-that-could-not-be-read), are #0680's.

**A14 runs only on Windows, as every case here does; on Linux the same chain is shown by two crate
tests together**: the lease CLI's
`touch_of_a_ready_lease_writes_touched_at_alone_and_leaves_the_other_lease_of_its_host`, which
shows a touch writes `touched_at` on that lease alone and leaves the other record of its host byte
for byte, and the keeper's `t4_a_touch_of_one_lease_keeps_every_lease_on_its_host`, which shows such
a record keeps every lease of the host. A14's plant is the lease CLI's `kt1-touch-writes-nothing`
([conformance.md](conformance.md)).

**What no stand-in can show is live, and is named for the live close**: the installed keeper's
first `alive acted` line for a host left unused for an hour, and a host kept by a session's work on
it. **For a `windows/amd64` host** (#0554), the Windows read's script has run by itself over ssh on one real Windows host, on
2026-12-26. It answered with the right `alive` line and `read-ok`, and with the times of made-up
transcripts, one at a path of 384 characters among them. One held open with no sharing gave exit 3, and
one held open by its writer was read. **Not shown there**: the installed keeper reading a Windows host,
and a release there after an hour without proof. The cases' ssh is a stand-in, and the crate's runs of the script reach no host.

## The sign-in's end

**From #0605's install, a keeper says a week ahead when the AWS sign-in ends** (D215 E1 to E3; D216
P7). Terry signs in to AWS in his browser, about every 90 days. The keeper reads when the newest
sign-in ends, at most once every 24 hours, and writes one line a day to `idle.log` from 8 days
before that end. The keeper session follows that file and relays the lines. This replaces D191 K4,
which made it a duty of the keeper session.

- **Only a keeper reads it; a one-pass run never does.**
- **The read changes nothing** but `idle.log` and the record of the last read. It changes no pass,
  holder, start of the guard, proof-of-life check, lock, `board-holder.log` or exit code.
- **A read that fails is one line, and changes nothing else** (D215 E3).

### When the read is made

- **The keeper asks for a read once in every iteration, just before the pass**, after the start of
  the proof-of-life check ([Watching](#watching), step 2). The start returns at once. It does
  nothing when a read is under way, when the keeper is ending, or when none is due.
- **A read runs on a thread of its own.** It never holds a pass, a look, a wait, the guard's start,
  a holder or the proof-of-life check, and none of them holds it.
- **A read is due when the time of the last one is not known, is 24 hours old or more, or lies after
  now**, as it does once a clock has been set back.
- **The time of the last read is held in the keeper's process, and in
  `<state folder>\sign-in-read.json`**, so that a keeper started again within the day does not read
  again ([state.md, The record of the sign-in's read](state.md#the-record-of-the-sign-ins-read)).
  The file is read only while the process holds no time. A file that is missing, that cannot be
  read or that is not of its form is no known read, with no line. A file that cannot be written
  changes nothing else: the process still holds the day.
- **A failed read counts as the day's read exactly like a good one**, so there is at most one read
  and one line a day. A read that stops on an error, and a read whose thread Windows cannot start,
  count the same way.
- **So a failed read, such as one made at wake before the network is up, costs that day's warning.**
  It leaves its one failed line, and the read is tried again a day later, since a read is made at
  most once in 24 hours.
- **A line that cannot be written to `idle.log` is dropped, and the day still counts**, for the same
  reason.
- **At the end of a read, the order is the line, then the record, then the process's memory.**

### The calls

**Each call is one start of the AWS CLI, one after another, through the runner of the idle
backstop's programs** ([Its programs](#its-programs)): in a job object of its own, unthrottled,
with no window, in the home folder, with the keeper's own environment.

| # | Command | What the keeper reads |
|---|---|---|
| 1 | `aws configure get source_profile --profile agentspace-stacks` | Its exit and stdout |
| 2 | `aws configure get source_profile --profile agentspace-run-command`, only when row 1 exits other than 0 or answers nothing | Its exit and stdout |
| 3 | `aws configure get region`, with `--profile <source profile>` when row 1 or 2 gave one | Its exit and stdout |
| 4 | `aws signin list-sessions --region <region> --output json`, with no `--profile` (D216 P7) | Its exit, stdout and stderr |

- **One limit of 60 seconds holds all the calls of a read together.** Each call is bounded by what
  is left of it, and none is started with nothing left. A call that reaches its bound is killed
  with its whole tree.
- **The profile and the region are the call's stdout, trimmed.** An exit other than 0 of rows 1 and
  2 means only that the profile is not there. A source profile that starts with `-` or holds a
  control character counts as none.
- **The region MUST be ASCII lowercase letters, digits and `-` alone**, not empty, at most 64
  characters, and MUST NOT start with `-`.
- **agentspace's own regions file and host registry MUST NOT be read for the region.** AWS lists a
  sign-in only in the region signed in to, which is that of the profile he signs in to, whatever
  region the hosts are in (D215 E1).
- **The AWS CLI is found at each read**, as every program of agentspace finds it: the program
  `AGENTSPACE_AWS_CMD` names, when it is set and not blank, else the AWS CLI v2 at its fixed path,
  else `aws` on `PATH` ([operator.md, The test seam](operator.md#the-test-seam)). A relative value of
  the variable is made full against the keeper's working folder. A `.cmd` or `.bat` runs through
  `cmd.exe`, as a program of the check's does.
- **A keeper that ends by `-MaxPasses` ends the read first**, before the check
  ([The keeper's end](#the-keepers-end)). No further program is started, one under way is ended at
  once with its tree, and the thread is waited for. **A read cut short writes no line and no
  record.**

### The answer

**The answer of `aws signin list-sessions` MUST be a JSON object whose `items` is an array of
objects**, each with a `status` that is a string.

- **Only an entry whose `status` is exactly `ACTIVE` counts** (D216 P7 as changed, 2026-12-27). In
  each such entry, `issuedAt` and `expiresAt` MUST be JSON integers, whole Unix seconds, both above
  0 and below 253402300800, and `expiresAt` MUST be greater than `issuedAt`.
- **An entry of another status is passed over whole**, whatever its times are, since its shape is
  not known.
- **The newest sign-in is the active entry with the greatest `issuedAt`** (D216 P7); of equal ones,
  the one with the earlier `expiresAt`. Its `expiresAt` is the end, even when an older entry ends
  later.
- **An entry with no `status` that is a string, or an active one whose times are not of that form,
  makes the whole answer not of its form**, since the newest can then not be known.
- **An empty stdout, an empty `items`, and entries of which none is `ACTIVE` are no active sign-in
  listed.** AWS prints nothing for a region with none. **That is a failed read, and MUST NOT be said
  to have ended.**
- **A `nextToken` at the top level that is not `null` makes the answer not of its form**, since it is
  then not whole. The AWS CLI follows the pages itself, and no token was there with six entries
  (the keeper's measure on the laptop, 2026-12-27).
- **Other members are not looked at.**
- **What was measured** on the laptop on 2026-12-27: the key `items`, both times bare numbers; seven
  entries, every one `ACTIVE`; and `configure get source_profile` answers exit 0 for
  `agentspace-run-command` and exit 255 for a profile that is not there. **How AWS lists a sign-in
  that has ended is not known.**

### Its lines

**Its lines go to `idle.log` alone**, in the bytes of [Its log](#its-log), each after the current UTC
second and a space. **They are pinned byte for byte:**

```
sign-in ends at=<YYYY-MM-DD> <h:mmam|pm> do=aws login --remote
sign-in ended at=<YYYY-MM-DD> <h:mmam|pm> do=aws login --remote
idle failed step=sign-in reason=<reason>
```

| The newest active sign-in's end, at the read | Line |
|---|---|
| More than 8 days (691200 seconds) after now | None |
| 8 days or less after now, and after now | `sign-in ends` |
| Now or before | `sign-in ended` |

- **The limit is 8 days, though D215 E2 asks for a week's notice.** A read is made about once a day:
  the next is due 24 hours after the end of the last, at the next pass. So the first line comes about
  7 to 8 days before the end, for a keeper that runs all day; one that did not run that day says it
  at its next read. No line names a number of days.
- **A line is written with the day's read, never from a stored end**, so it stops at the first read
  after a new sign-in.
- **The time is the end in the laptop's zone, with the offset of that instant**, since a daylight
  saving change can lie between now and then. It is cut down to its whole minute, never rounded up.
  With no offset from the system it is written in UTC, with ` UTC` after it:
  `at=2027-03-27 2:07pm UTC`.
- **No line holds AWS's own text, an ARN, an account, a session, a region, a profile or a path.**

**The reasons of a failed read, and no others:**

| When | `<reason>` |
|---|---|
| `AGENTSPACE_AWS_CMD` names no program that can be run | `The program that AGENTSPACE_AWS_CMD names does not exist.` |
| No seam, and no AWS CLI is found | `The AWS CLI is not installed.` |
| A `.cmd` or `.bat`, with `SystemRoot` unset or empty | `Windows' command interpreter cannot be found, because SystemRoot is not set.` |
| A call could not be started | `<command> could not be started: <why>`, `<command>` being `aws configure get` or `aws signin list-sessions` |
| The limit is reached | `The read of the AWS sign-in's end did not end within 60 seconds.` |
| Row 4 exits other than 0, and its stderr says surely that the sign-in has expired or is missing | `aws signin list-sessions exited <n>: the AWS sign-in has expired. Run aws login --remote.` |
| Row 4 exits other than 0 otherwise | `aws signin list-sessions exited <n>.` |
| Row 3 exits other than 0 or answers nothing | `The AWS settings name no region.` |
| Row 3's answer is not of a region's form | `The region in the AWS settings is not of a region's form.` |
| Row 4 lists no active sign-in | `aws signin list-sessions listed no active sign-in.` |
| Row 4's answer is not of its form | `The answer of aws signin list-sessions is not of its form.` |
| An error stopped the read, a panic included | `The read of the AWS sign-in's end stopped on an error: <message>` |
| Windows could not start the read's thread | `The read of the AWS sign-in's end could not be started: Windows error <n>.` |

**Surely** is the operator's own test of an AWS CLI's text, but for a text that holds `certificate`
or `signature expired` in any case, as the EC2 driver's sign-in check has it
([driver.md, check_sign_in](driver.md#check_sign_in)). A certificate that has expired and a wrong
clock are not the sign-in.

### The sign-in's conformance cases

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the
keeper, in `conformance/keeper/test-unmet-keeper-sign-in.ps1`** (#0605). Each result is named
`keeper.md#the-sign-ins-end (S<n>): <text>`, and its plants are
[conformance/keeper/sign-in-plants.md](../conformance/keeper/sign-in-plants.md)'s. Each case removes
the record its home starts with, and names the stand-in `aws-sign-in-stub.cmd` with
`AGENTSPACE_AWS_CMD`.

| # | The case | It shows |
|---|---|---|
| S1 | A sign-in that ends in 9 days | The three calls, the record and no line |
| S2 | One that ends in 6 days and 5 hours | The exact line, the date and time those of the laptop's zone at that instant |
| S3 | One that ended a day ago | `sign-in ended` |
| S4 | Several entries | The newest by `issuedAt` is read, though others end later |
| S5 | Both profiles in turn, with a default region and a regions file that name others | The region asked is the source profile's |
| S6 | No region | The reason, and no `list-sessions` |
| S7 | An empty answer | `listed no active sign-in`, and nothing said to have ended |
| S8 | An expired sign-in | The reason that names `aws login --remote` |
| S9 | A keeper started again within the day | No call and no line |
| S10 | A `list-sessions` that hangs | It is ended after 60 seconds with its tree and one line, while passes and checks go on |
| S11 | The argument vectors | The three calls, in order, no `--profile` at `list-sessions` |
| S12 | An answer and an error full of made-up IDs | No line holds any of them |
| S13 | A newer entry of another status, made up, that ends later, beside an older `ACTIVE` one that ends in 3 days | The exact line of the `ACTIVE` one |
| S14 | Entries of which none is `ACTIVE` | `listed no active sign-in`, and nothing said to have ended |

**What the keeper crate's own tests show, and no case does**: the edges of the limit of 8 days and
of the day, the daylight saving change and the date in another zone, the minute cut down and the
UTC form, every malformed answer, each reason, the shared limit of 60 seconds, a clock set back, a
record that cannot be written, a panic, a thread that cannot be started, a relative seam and no AWS
CLI at all (`crates/agentspace-keeper/src/sign_in_tests.rs`), and, in `watch_tests.rs`, where the
loop asks and ends. **What no stand-in can show is live**: the real AWS CLI's answer and text, and
the installed keeper's first line.

## Waiting leases

**From #0680 a keeper tries each lease that waits again, so that a `pending` lease is placed with
nobody asking for it** (D252 A1). Until then only a `create` or a `get` started a try, and a lease that
nobody polled waited for good.

**A look comes once a minute**, on a thread of its own ([Watching](#watching), step 2), and never in a
one-pass run. It begins 60 seconds after the last one began, or at once when that one took longer,
measured on the clock every other duration of the keeper is measured on ([Times](#times)). The first
begins at the keeper's first iteration. **No look holds a pass, a wait, the guard's start, the
sign-in's read or the idle backstop's check, and none of them holds a look.**

**One look, in this order:**
1. **Read the lease state file** without a lock, as a pass reads it. One that cannot be read or is not
   valid ends the look, with no line of its own: the idle backstop's check says it
   ([Its log](#its-log)).
2. **Run `"<cli>" lease get <id>` for each `pending` lease**, in the file's order, one at a time, with
   those three arguments ([Its programs](#its-programs)). The call starts a try at the lease's host when
   one is due, as any caller's does, whatever the cause of the last failure
   ([lease-api.md, `agentspace lease get`](lease-api.md#agentspace-lease-get)). **The file is read again
   just before each call, and a lease that is no longer `pending` MUST NOT be asked for.** A file that
   cannot be read there ends the look.
3. **Read the file again, and say the leases that have waited for 15 minutes**, and those that no longer
   wait ([A lease that waits](#a-lease-that-waits)).
4. **Look at the boards** ([A host with no board connection](#a-host-with-no-board-connection)).

- **A look proves no life** (D252 A1). A `lease get` writes no `touched_at`, and a look writes no lease
  and connects to no host. So a waiting lease is still released once nobody has touched it for an hour
  ([A check](#a-check), step 2), and agentspace asks AWS for no host that nobody waits for any more.
- **A look changes no host's state, hold-off, lock or exit code, and writes no line of
  `board-holder.log`.**
- **A program of a look is ended with its tree at its bound or at the keeper's end.** A provisioning run
  that a `lease get` started is no part of that tree and runs on ([Its programs](#its-programs)).
- **An error that escapes a look is one `idle failed step=waiting` line in `idle.log`**, and the next
  look comes when it would have.

### The waiting leases' conformance cases

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the keeper, in
`conformance/keeper/test-unmet-keeper-waiting.ps1`** (#0680). Its plants are
[conformance/keeper/waiting-plants.md](../conformance/keeper/waiting-plants.md)'s.

| # | The case | It shows |
|---|---|---|
| W1 | A pending lease made a minute ago | One `lease get <id>`, no other program and no `attention.log` |
| W2 | The `lease get` hangs | At least 3 more passes run while it does |
| W3 | A lease that has waited 20 minutes, its `lease get` with a warning line; then a second keeper over the same state folder, with a second such lease; then a third, with the first lease ready | One exact `waiting begun` line for each lease, never a second one, then one `waiting over` line |
| W4 | Leases that have waited 10, 14 and 20 minutes | A line for the last alone |
| W5 | A released, an unsatisfiable and a ready lease, then a pending one | The pending one alone is asked for |
| W6 | Leases that have waited 55 and 65 minutes, and a `status -All` that fails | The older is released and the younger kept: the `alive acted` line, then `idle failed step=status` |
| W7 | The keeper ends by `-MaxPasses` while the `lease get` hangs | Exit 0 well inside its bound, nothing of it left, and no line |
| W8 | Two looks | Two calls for one lease come 55 seconds or more apart, and the lease is said once |

**What the keeper crate's own tests show, and no case does**: `unreadable` and `no-board` whole, the
edge of the 15 minutes, every reason, a lease that ends between two calls of one look, a line cut by a
power loss, a log that cannot be read or written, a panic and a thread that cannot be started
(`waiting_tests.rs`, `attention_tests.rs` and `idle_tests.rs` in `crates/agentspace-keeper/src`), and,
in `watch_tests.rs`, what the loop tells the looks and that a call that hangs holds nothing of it.

**Nothing of this section has been shown on a real host or with the real lease CLI**: the crate's tests
and the cases run stand-ins.

## The attention log

**`attention.log`, in the state folder, says what needs a look: one line when a thing begins and one when
it is over, never one at each check** (D252 A19, #0680). The keeper sends nobody a message: a person or a
follower reads the file.

**A request over a project limit has a separate line** (D262 P5),
`<time> limit project=<name> request=<sequence> <member> asked=<value> limit=<value>`.
It appears once per distinct excess until the limits change, without `begun` or `over`.

**From v1.26 the guard reports a boot disk separately** (D268 J18). A step held or
waiting for an hour gets a `boot-disk` notice. A host with nothing due gets none.
The guard records [when the condition began](state.md#the-boot-disk-observation) across
passes and writes `over` when it clears, with `The boot disk is no longer waiting.`

```
<time> boot-disk begun project=<project> host=<host name> reason=<reason>
<time> boot-disk over project=<project> host=<host name> reason=<reason>
```

A lease waiting for the disk to come back still gets the usual `waiting` notice after
15 minutes. Its [lease warning](lease-api.md#why-a-lease-stays-pending) can say
`could not bring back its boot disk (boot-disk)`. The keeper SHOULD follow
[the steps for a held host](operator.md#a-boot-disk-that-is-away).

The keeper session MUST include boot snapshot sizes and ages in its weekly list of disks
on stopped hosts. In `status -All`, the `Disk` line gives the snapshot's GiB and the local
start time and date after `since`. The 24-hour wait before saving is separate from its age.

**The guard writes two data disk notices** (D265 H17). Each names the end in UTC to the second.
The guard reads back open notices under `guard.lock` on each pass. A moved end closes the old
notice first. The watcher shows both words and both events.

```
<time> <word> begun end=<end> project=<project> host=<host name> reason=<reason>
<time> <word> over end=<end> project=<project> host=<host name> reason=<reason>
```

- **`ending`** begins within two hours of a known end on a host with data volumes. Its reason
  lists the disks and marks those kept. The guard looks for volumes once per region across the
  hosts that need a warning. That inventory MUST NOT authorize a deletion.
- **`disks`** begins when an end is still unfinished after 15 minutes. Its reason says why.
  It closes when the end is done or no longer due. Each attempt checks the host and its disks
  again under the host's provisioning lock.

**The keeper's two lines for an ongoing condition** each end in one LF.

```
<time> <word> begun lease=<id> project=<project> host=<host name> reason=<reason>
<time> <word> over lease=<id> project=<project> host=<host name> reason=<reason>
```

| `<word>` | It begins when | Known by | Written by |
|---|---|---|---|
| `waiting` | A lease has been `pending` for 15 minutes | Its lease | A look ([Waiting leases](#waiting-leases)) |
| `unreadable` | A host with a live lease could not be read for 15 minutes | Its host | The idle backstop's check ([A check](#a-check)) |
| `no-board` | A host with a `ready` lease has run for 15 minutes with no board connection | Its host | A look |

- **`<time>`** is the current UTC second when the line is written, in the form `YYYY-MM-DDTHH:MM:SSZ`.
- **`<reason>`** runs to the end of the line, under the rules of [Its log](#its-log)'s.
- **An `over` line repeats the lease, project and host of its `begun` line**, whatever has changed since.
- **A thing that has begun and is not over is not said again**, whatever its reason is by then. Once it is
  over it MAY begin again, with a new line.
- **The keeper's lease and host notices hold a lease ID, unlike `idle.log`'s, and no path, alias or ID of AWS's.**

**The log is its own memory.** A new keeper reads it once and goes on from what has begun there and is not
over, so a restart says nothing twice and an `over` still comes. A line that is not of the form is passed
over.
- **While the log is there and cannot be read, nothing is said**, and the read is tried again at the next
  check or look. A missing log is read as an empty one.
- **A line that could not be written is not counted as said**, and is tried again at the next check or
  look for as long as it holds. Each try is [Its log](#its-log)'s, up to 5 opens 50 milliseconds apart.
- **A log whose last line has no LF**, as a power loss can leave it, gets one before the next line, in the
  same write.

**Its bytes, sharing, writer and readers are [state.md, The keeper's
logs](state.md#the-keepers-logs)'s.**

### A lease that waits

**A lease still `pending` 900 seconds or more after its `created_at`, at a look, is `waiting`.** The line
comes with that look, so up to about a minute after the 15, and later when the calls before it are slow.
**Its reason is what its `lease get` of that look said**, the first of these that holds:

| When | `<reason>` |
|---|---|
| Its stderr has a line that holds `: warning: ` | The text after that, of the last such line ([lease-api.md, Output](lease-api.md#output)) |
| It exited 0 | `The lease gives no reason yet.` |
| It exited otherwise | `lease get exited <n>.` |
| It could not be found or started, or passed its bound | As [Its log](#its-log) gives it for a `release`, with `lease get` as the command |

**It is over at the first look that finds the lease no longer `pending`**: `The lease is ready.`, or
`The lease has ended.` for one that was released, is gone, or became `ready` and has expired since.

### A host that could not be read

**A host is `unreadable` when every check has left it unread for 900 seconds**, from the end of the first
such check to the end of this one ([A check](#a-check)). With the default interval that is the fourth
check in a row, or later. A check leaves a host unread when it writes an `idle failed step=host` line for
it, or one of `step=status` while the host is stale by its records. A failed release does not count.
- **The reason is that of the check's own `idle failed` line**, and the lease is the host's first live
  one.
- **A check that ended and did not leave the host unread starts its count again**, a check that kept the
  host by a fresh record included. An `unreadable` that has begun is then over: `The host is no longer
  unreadable.`, or `The host has no live lease any more.`
- **A check that did not come to its end changes nothing here**: one that could not read the lease state
  file, one that an error stopped, and one that the keeper's end cut short.

### A host with no board connection

**A host with a live `ready` lease has a board connection when the keeper tracks a holder on it, and has
done so for more than 240 seconds.** A holder whose ssh never connects ends itself after about 120
([The holder command](#the-holder-command)), and the keeper sees that at its next look, so an older one has
connected. **The board can work all the
same while the keeper sees none**, when another ssh of the laptop holds the host's forwards
([The board's forwards](#the-boards-forwards)); `no-board` is then said, though the board answers.

1. **A look that finds such a host without one starts its count**, and one that finds it connected ends
   it. A `no-board` that has begun is then over: `The board is connected.` A host with no live `ready`
   lease any more has none either: `The host has no ready lease any more.`
2. **Once a host has gone 300 seconds without, a look runs `status -All`**, once for all such hosts, and
   at most once in 300 seconds, one that fails included. It is judged as [A check](#a-check), step 4, judges
   its own.
3. **Reported running, 900 seconds or more after its count began: it is `no-board`**, with the reason `The
   host runs and has had no board connection for 15 minutes.` and the host's first `ready` lease.
4. **Reported in any other state, or not in the report: its count begins again from this answer**, since
   a host that does not run needs no board. A `no-board` that has begun is over: `The host does not run.`
5. **A `status -All` that gives no report changes nothing, and neither does a host in the report with no
   `State` line**, whose part of it failed (D191 I4).

**So the line comes 15 to about 20 minutes after a host was first seen without a board connection.**

**Every count of these three is on the clock the keeper measures durations on, but the age of a waiting
lease**, which is measured in UTC from its record. So time that the laptop slept counts in that age, and
MAY count in the others ([Times](#times)).

## Locks

**The keeper uses two locks, each a file in the state folder held open by the OS with a sharing
mode that refuses a second taker.** The open handle is the lock; the file's contents are not. A
lock is released when its handle is closed, and Windows closes it when its process ends for any
reason, a kill included, so neither lock can outlive its holder. Neither file is ever removed.
Their paths, share modes and contents are [docs/state.md](state.md#the-keepers-files)'s. The CLI's
`leases.lock` is not the keeper's; it is [docs/state.md](state.md#concurrency)'s, and the keeper
never takes it.

**Both locks are per state folder, and serve every host**: there is no lock per host (D55;
architect, 2026-11-20, for v0.07-T01). A keeper with another `AGENTSPACE_STATE_DIR` (a check's,
say) runs beside the real one, and neither lock sees the other.
- **From v0.08, a keeper with another state folder under the user's real `USERPROFILE` MUST be
  given a stand-in `AGENTSPACE_GUARD_CMD`.** Its guard would read the real registry, find
  `guard.lock` beside it, and judge every host by that state folder's leases alone
  ([The guard's environment](#the-guards-environment)), so it could stop a host a real lease
  explains.

**The host registry's lock, `hosts.lock`, is not the keeper's either**
([state.md, The host registry](state.md#the-host-registry)). The keeper never takes, opens or
creates it, and reads `hosts.json` without it ([Hosts](#hosts)), so a provisioning run or a lease
command that holds it never delays a pass, and a pass never delays them.

**The guard's lock, `guard.lock`, is the guard's, and the keeper only tries it** (v0.08, D56, D63;
[guard.lock: tried, never held](#guardlock-tried-never-held)).

### board-holder.lock: one pass at a time

- **What holding it means:** a pass is running, in a one-pass run or in a keeper. So two passes
  never both start a holder on a host (one holder per host, D30, D50), and never act on one record
  at once.
- **Who takes it:** every pass, as its first step, before it looks at anything. It is created if
  missing, and held as [docs/state.md](state.md#the-keepers-files) says.
- **For how long:** the whole pass, every host's turn included: up to about 105 seconds for each
  host it starts a holder on ([Timings of a start](#timings-of-a-start)), and released when the
  pass ends, whatever happened.
- **A second taker** tries again every 100 ms for up to 10 seconds. One that still cannot take it
  logs `skipped lease=- alias=- pid=- reason=locked`, never `idle`, does nothing else, and its run
  exits 0; a keeper goes on to its usual wait.
- **An error other than the file being in use** fails the pass with `failed lease=- alias=- pid=-
  reason=The pass stopped on an error: <error>` and exit 1. The prototype does not meet this
  ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).

### board-holder-keeper.lock: one keeper at a time

- **What holding it means:** a keeper is running. One-pass runs never take or look at it.
- **Who takes it:** every keeper, once, before its first pass (E0.02-T05-S01, card #0067). It is
  created if missing, held as [docs/state.md](state.md#the-keepers-files) says, and its content
  replaced with the keeper's PID.
- **For how long:** the keeper's whole life. It is never released before the process ends.
- **A second taker tries once and never waits.** When the file is held, it reads the first 32 bytes
  it can, and if they are 1 to 10 digits after trimming blanks, logs `another keeper is running
  pid=<those digits>`, else `another keeper is running pid=-`. It then exits 0, with no pass and no
  wait.
- **Any other error taking it** logs `failed lease=- alias=- pid=- reason=The keeper lock could not
  be taken: <error>`, when the log can be written, and exits 1. A keeper MUST NOT loop without the
  lock. The task's repeating trigger tries again within a minute, so this is no tight loop.
- **The PID is for that log line only, and can be stale.** Something other than a keeper holding
  the file, such as a scanner for a moment, also refuses a keeper, and the next firing tries again.
- **The holder never carries it.** The handle is not inheritable, and the holder inherits only its
  two log handles ([Starting a holder](#starting-a-holder)).

**A one-pass run beside a keeper is allowed.** Before stopping a trusted holder with a request
port, it MUST check whether the keeper lock is held, without creating it or writing a PID (#0738).
If held, the pass MUST leave that holder to the watching keeper, which can finish its replies.
Both runs still contend on `board-holder.lock` and act on the same records. A one-pass run with another `-SshExe` drops the keeper's records and
orphans their holders, on every host ([Trusting the record](#trusting-the-record)).

**A one-pass run keeps no state, so it never waits a grace or a backoff, on any host.** One run
while a keeper waits out a grace on a host can start a holder there at once, which fails on
`ExitOnForwardFailure` and leaves another session for that host to end. That is
allowed; anything that runs passes beside a keeper SHOULD expect it. The keeper then finds a record
it did not write: its next pass adopts the holder if it is trusted, or drops the record if not.

### guard.lock: tried, never held

**`guard.lock` is the guard's lock: a guard holds it for its whole run, so a held lock means a
guard is running** (D56, D63). Its path, its share mode and the guard's hold of it are
[state.md, The guard's lock](state.md#the-guards-lock)'s, and what a guard does when it finds it
held (exit 0 at once, logging nothing) is [operator.md, guard](operator.md#guard)'s.

- **Where:** beside `hosts.json`, so in `%USERPROFILE%\.agentspace` under the keeper's own
  `USERPROFILE`. **`AGENTSPACE_STATE_DIR` does not move it**, as it does not move the host
  registry ([Hosts](#hosts)), so a keeper given another state folder tries the same lock as the
  guard it starts, which finds it through the `USERPROFILE` the keeper gives it
  ([The guard's environment](#the-guards-environment)).
- **What the keeper does with it: tries it, and releases it at once if it got it, only to learn
  whether a guard runs** (pin P3; architect, 2026-11-21, for v0.08-T01), as the lease CLI tries `provision.lock`
  ([state.md, The provisioning run's lock](state.md#the-provisioning-runs-lock)). It does this once
  per attempt of the guard's start, just before the start, and never otherwise.
- **The try is one open, without waiting**: for reading and writing, sharing nothing, opening the
  file only if it exists, with a handle that is not inheritable.
  - **Refused because another process has it open** (a sharing or lock violation): it is held. The
    keeper starts no guard, logs nothing, and the start stays due
    ([When the keeper starts it](#when-the-keeper-starts-it)).
  - **The file, or its folder, does not exist:** no guard holds it. The try creates neither; the
    guard creates the file when it takes it.
  - **Opened:** no guard holds it. The keeper closes the handle at once, before it starts the
    guard, so the guard it starts can take it.
  - **Any other failure**, such as access denied, or a folder at its path, is not a free lock: the
    attempt fails with `guard.lock could not be opened: Windows error <n>.`, and no guard is
    started ([The keeper's lines for it](#the-keepers-lines-for-it)). The pass's holders go on
    ([What a failed start changes](#what-a-failed-start-changes)). Pin P3; architect, 2026-11-21,
    for v0.08-T01.
- **The keeper never holds it beyond the try**, never writes, creates or removes it, and never
  waits on it. A one-pass run never opens it.
- **A guard can take it between the keeper's try and the start**, one a person started, say. The
  guard the keeper then starts finds it held and exits at once, logging nothing, which is the
  guard's own rule; the attempt still counts, and its line is `guard started`.
- **It is not one of the keeper's two locks**: a pass never takes it, and holding
  `board-holder.lock` or `board-holder-keeper.lock` never touches it.

## Log lines

**The keeper appends its lines to `board-holder.log`**, one log for every host, and writes each
line to stdout as well.
The file's bytes (encoding and line ending) and its share mode are
[docs/state.md](state.md#the-keepers-files)'s. The file is opened for each line; an open that
fails is tried up to 5 times, 50 ms apart. **Each line MUST land whole at the end of the file even
when two processes write at once.** The writer MUST NOT find the end of the file and then write
there, as two separate steps. The prototype may not meet this
([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)).
Nothing parses the file but checks and people. `board-holder.log` is never rotated
([Q7](#open-questions)).

**A line that still cannot be written after the 5 tries is dropped, and nothing is undone for
it:**
- **What the pass did stands.** A holder it started stays started and recorded, and one it stopped
  stays stopped. A keeper tracks by what its pass did, never by the line.
- **A pass whose own line was dropped ends as a pass that met an error**: it tries once to log
  `failed lease=- alias=- pid=- reason=The pass stopped on an error: <error>` in its place, which
  is dropped too if the log still cannot be written, and a one-pass run exits 1
  ([Exit codes](#exit-codes)). A `skipped` line is a pass's own line. A `rotated` line is not: a
  dropped one changes nothing. **A host's turn whose line was dropped** does the same for that
  host, its `failed` line carrying the host's `host=` field as below, and the pass goes on to the
  next host's turn, as after any error in a turn ([The order of a pass](#the-order-of-a-pass)).
- **A keeper's own line that is dropped ends nothing.** A wait whose line was dropped still waits
  its full time, a dropped `failed` line leaves the loop running, and a second keeper whose
  `another keeper is running` line was dropped still exits 0 ([Watching](#watching),
  [Locks](#locks)).
- **A dropped line is not written to stdout either, today.** A check MUST NOT depend on whether
  one reaches stdout.

### A pass's line

```
<time> <action> lease=<lease> alias=<alias> pid=<pid>[ host=<host name>][ reason=<reason>]
```

- **`<time>`** is the pass time ([The order of a pass](#the-order-of-a-pass)).
- **`host=<host name>` identifies the host** by its [canonical name](#a-hosts-key-and-name).
  It comes after `pid` and before `reason`, so every field v0.06 wrote keeps its place and its
  order, and a reader that matches a line up to `pid=<pid>` reads it as v0.06's. Where it is
  written is the dev lead's reading of P6 (the keeper log's lines name the host's project where
  they concern one host), accepted on condition that every existing keeper conformance check
  passes unchanged (architect, 2026-11-20, for v0.07-T01):
  - **On every line of a host's turn** (D128): `started`, `kept`, `stopped`, `lost`, `idle`,
    `rotated` and `failed`, its `failed` lines with `lease=-` included, and on its `backoff` and
    `grace` lines ([A keeper's own lines](#a-keepers-own-lines)), swimcoach's included.
  - **Never on a line of the whole pass** (`skipped`, and `failed` for the matcher, the lease state,
    the registry or the state folder's listing). Those read exactly as v0.06's.
  - **Why there:** until v1.0-T05 the box's lines that named no holder read exactly as v0.06's, so
    that v0.06's conformance checks, which match them to the end of the line, kept passing. With no
    box (D128), every line of a host's turn names its host, and only the whole pass's lines carry
    none.
  - **Where this page writes a line's form without `host=`**, such as a `failed` line in
    [Starting a holder](#starting-a-holder), the field is added by these rules.
- **`<action>`** is one of `started`, `kept`, `stopped`, `lost`, `idle`, `failed`, `skipped` and
  `rotated`, in lowercase. `lost` is logged only by a keeper's pass (card #0068,
  [Release grace](#release-grace)).
- **`lease`, `alias` and `pid`** name the holder the action concerns: the one started, kept,
  stopped or lost, or for `failed` the one being started or stopped. A field with nothing to name
  is `-`.
  Any whitespace character inside a value is written `_`.
- **`reason`** is written for `failed` and `skipped` only, is the last field, and runs to the end of
  the line. Each run of control characters (U+0000 to U+001F, and U+007F) in it is written as one
  space, and it is trimmed. An empty reason is written `Unknown.`
- **A pass writes one action line for each host whose turn logs one**, in the order of the turns
  ([The hosts of a pass](#the-hosts-of-a-pass)). Before them it MAY write one `rotated` line for
  each host whose log it rotated, in the ordinal order of the host names. With one host, that is
  v0.06's one action line and at most one `rotated` line. A host in a keeper's hold-off whose turn
  would start a holder logs no line ([The order of a pass](#the-order-of-a-pass)).

| Action | `lease` | `alias` | `pid` | `host` | `reason` |
|---|---|---|---|---|---|
| `started` | The chosen lease | Its alias | The holder's | The host's | None |
| `kept` | The record's | The record's | The record's | The host's | None |
| `stopped` | The record's | The record's | The record's | The host's | None |
| `lost` | The tracked holder's, as the keeper holds it | The same | The same | The host's | None |
| `idle` | `-` | `-` | `-` | The host's | None |
| `skipped` | `-` | `-` | `-` | None | Always `locked` |
| `rotated` | `-` | `-` | `-` | The host's | None |
| `failed`, the lease state or the registry unreadable, or another error of the whole pass | `-` | `-` | `-` | None | Below |
| `failed`, an error of one host's turn | `-` | `-` | `-` | The host's | Below |
| `failed`, a start | The chosen lease | Its alias | `-`, or the holder's when it started but could not be recorded | The host's | Below |
| `failed`, a stop | The record's | The record's | The record's | The host's | Below |

**Examples**, the first six of a pass with swimcoach's host in it (`skipped` the whole pass's) and the
last three on agentspace's host:

```
2026-11-18T05:07:00Z started lease=0b6f4c1e-8d1a-4f0e-9c3b-2a5d7e9f1c44 alias=agentspace-swimcoach-0b6f4c1e pid=24112 host=swimcoach
2026-11-18T05:07:30Z kept lease=0b6f4c1e-8d1a-4f0e-9c3b-2a5d7e9f1c44 alias=agentspace-swimcoach-0b6f4c1e pid=24112 host=swimcoach
2026-11-18T06:00:01Z stopped lease=0b6f4c1e-8d1a-4f0e-9c3b-2a5d7e9f1c44 alias=agentspace-swimcoach-0b6f4c1e pid=24112 host=swimcoach
2026-11-18T06:01:36Z idle lease=- alias=- pid=- host=swimcoach
2026-11-18T06:02:06Z skipped lease=- alias=- pid=- reason=locked
2026-11-18T07:12:30Z lost lease=7d2e9a40-3c5b-4e1f-8a6d-1b9c0f2e4a77 alias=agentspace-swimcoach-7d2e9a40 pid=25160 host=swimcoach
2026-11-18T07:13:00Z started lease=3a9c5e21-6b7d-4c8e-9f01-2d3e4f5a6b7c alias=agentspace-agentspace-3a9c5e21 pid=25344 host=agentspace
2026-11-18T07:20:00Z failed lease=3a9c5e21-6b7d-4c8e-9f01-2d3e4f5a6b7c alias=agentspace-agentspace-3a9c5e21 pid=- host=agentspace reason=The holder could not be started: The holder exited at once; see board-holder-ssh.agentspace.log.
2026-11-18T07:30:00Z idle lease=- alias=- pid=- host=agentspace
```

### A keeper's own lines

```
<time> backoff seconds=<n> host=<host name>[ reason=<reason>]
<time> grace seconds=<n> host=<host name>[ reason=<reason>]
<time> waiting host=<host name> reason=<reason>
<time> another keeper is running pid=<pid>
<time> guard started pid=<pid>
<time> failed lease=- alias=- pid=- reason=<reason>
```

- **`guard started pid=<pid>`** (v0.08) is written when the keeper has started the guard. It never
  carries `host=`. It and the `failed` line of a guard's start are
  [Starting the guard](#starting-the-guard)'s
  ([The keeper's lines for it](#the-keepers-lines-for-it)).
- **`<time>` is the current second when the line is written**, not a pass time.
- **`waiting`** (D252 A10, #0681) is written once, when the keeper begins to wait until a host runs, and never
  again in that wait ([A host that is not running](#a-host-that-is-not-running)). Its reason has one value, and
  the line is, byte for byte but for its time and host:

  ```
  2026-12-30T11:14:05Z waiting host=swimcoach reason=The host is not running, and the board's connection does not start it.
  ```
- **The `started` line of the holder that ends the wait** is the keeper's too. It has the form of [a pass's
  line](#a-passs-line), and the time at which the look found the holder alive.
- **`seconds=<n>`** is the whole seconds the host's hold-off has left when the line is written, the
  `-IntervalSeconds` floor included. With one host, it is the whole seconds the keeper waits after
  the line, as in v0.06.
- **`host=<host name>`** is written on every `backoff`, `grace` or `waiting` line, for every host (D128);
  until v1.0-T05 the box's read as v0.06's, with none (architect, 2026-11-20, for v0.07-T01;
  [A pass's line](#a-passs-line)). The keeper's
  `another keeper is running` and `failed` lines concern no host and never carry it.
- **`reason=<reason>`** (D191 F7, #0514) is the last field of a `backoff` or `grace` line, and has one
  value, ` reason=The host refused the board's ports.`, byte for byte. **It MUST be written when, and
  only when, both hold**:
  - **The hold-off is for a holder this keeper started and has found gone**: by a look that finds it
    ended, or by a pass that logs `lost` for it.
  - **What that holder's own part of its host's log says shows it**
    ([The holder's log](#the-holders-log)).

  So a start that failed, a holder the keeper stopped and an adopted holder have no reason. **The reason
  changes nothing else**: no wait, count, hold-off or exit code. For example:

  ```
  2026-12-23T14:30:15Z grace seconds=95 host=swimcoach reason=The host refused the board's ports.
  ```
- **`pid=<pid>`** is, on an `another keeper is running` line, the running keeper's PID as its lock
  file gives it, or `-` ([Locks](#locks)); on a `guard started` line, the process ID the detached
  start returned, in decimal, or `-` only for a start that returned none, which only a keeper
  built for another platform or a check's stand-in can give ([The keeper's lines for
  it](#the-keepers-lines-for-it); architect, 2026-11-22, for v0.08-T03).
- **A keeper's `failed` line** has the pass line's grammar and reason rules, with `-` in every
  field.

### Reasons

**A reason is for a person.** The texts below are today's, and the rewrite SHOULD keep them; a
check SHOULD match only the start of a reason, up to the first `:` where there is one. Two meanings
MUST be kept in any wording: a start that may have left a holder running unrecorded MUST say so,
and so MUST a holder left running because its record could not be written.

| Where | Reason |
|---|---|
| The lease state cannot be read | `Lease state could not be read: <error>` |
| The host registry cannot be read | `Host registry could not be read: <error>`, where `<error>` says why: `the host registry is not valid` for a file [state.md](state.md#the-host-registry) calls not valid, and `Windows error <n>.`, the number alone, for one that is not a file or cannot be opened or read (architect, 2026-11-21, for v0.07-T03, on #0154's review) ([Hosts](#hosts)) |
| An error a pass does not handle, the matcher's self-check included | `The pass stopped on an error: <error>`; for the matcher, `<error>` is `The holder command matcher failed its own checks: <case>; <case>` |
| `board-holder.lock` is held | `locked` |
| A start | `The holder could not be started: <reason>`, where `<reason>` is from [Before the start](#before-the-start) or [The handshake](#the-handshake) |
| A record that cannot be written | The two texts at the end of [The handshake](#the-handshake) |
| A record that could not be read, from the third pass in a row (D138, K2) | `The holder record could not be read in <n> passes in a row: Windows error <code>.` ([A record that could not be read](#a-record-that-could-not-be-read)) |
| A stop | The texts in [Stopping a holder](#stopping-a-holder) |
| A `grace` or `backoff` line for a holder the host refused the board's ports (D191 F7) | `The host refused the board's ports.` Pinned: a keeper MUST write it byte for byte ([A keeper's own lines](#a-keepers-own-lines)) |
| A `waiting` line (D252 A10) | `The host is not running, and the board's connection does not start it.` Pinned: a keeper MUST write it byte for byte ([A keeper's own lines](#a-keepers-own-lines)) |
| A keeper's look | `The look at the holder stopped on an error: <error>` |
| A keeper's pass, escaping the pass's own handling | `The pass stopped on an error: <error>` |
| A keeper's wait | `The wait stopped on an error: <error>` |
| A keeper's start of the guard (v0.08) | `The guard could not be started: <why>`, where `<why>` is from [The keeper's lines for it](#the-keepers-lines-for-it). Unlike the texts above, this one is pinned: a keeper MUST write it byte for byte, and a check MAY match all of it, but for an `<error>` or `<n>` in it |
| The keeper lock | `The keeper lock could not be taken: <error>` |

### The holder's log

**`board-holder-ssh.<host name>.log` holds a host's holder's stdout and stderr, appended**; its
bytes are [docs/state.md](state.md#the-keepers-files)'s
([state.md, Another host's holder](state.md#another-hosts-holder)). Nothing but a holder on that host
writes to it, and nothing parses it but a keeper that finds a holder gone, as below. Every rule below
holds for each host's log on its own.
v0.06's `board-holder-ssh.log`, the box's, is no host's (D128): nothing writes, rotates or removes it.

**What a keeper reads from it** (D191 F7, #0514; until then nothing parsed it):
- **When:** when it finds a holder it started gone, by a look or by a pass that logs `lost`, just
  before it writes the hold-off's line, and when a start fails since its holder exited at once. A one-pass run
  never reads it.
- **What it looks for first** (D252 A10, #0681): the words `The host is not running, and this connection may not start
  it`, which are the ProxyCommand's ([operator.md](operator.md#a-host-starts-only-for-a-live-lease)). The words
  found, the host waits until it runs, and nothing else is looked for ([A host that is not
  running](#a-host-that-is-not-running)). **The two programs' texts MUST stay the same**; a crate test holds them
  together. After a start that failed it looks for these words alone.
- **What it looks for otherwise:** the words `remote port forwarding failed for listen port`, anywhere in the
  holder's own part, matched as bytes, since the log need not be UTF-8. OpenSSH's ssh writes
  `Error: remote port forwarding failed for listen port 8811` and exits, under the holder command's
  `ExitOnForwardFailure=yes`. The words found, the hold-off's line says that the host refused the
  board's ports ([A keeper's own lines](#a-keepers-own-lines)).
- **The holder's own part begins at the log's length just before the holder's start**, 0 when there was
  no log, which the keeper keeps in its process with the holder it tracks. **Text from before the start
  is an earlier holder's and MUST NOT count.** At most 1 MiB (1,048,576 bytes) from there is read.
- **It reads nothing, the line has no reason, and no wait begins, in each of these cases**, since it cannot tell which
  text is the holder's:
  - The holder was adopted, so its start is not known.
  - The log's length could not be read at the start.
  - A pass of this keeper has rotated the log since the start, whether or not that pass went on to any
    host's turn.
  - The log is missing, is no regular file, cannot be read, or is now shorter than it was at the start.
- **A failure to read it MUST NOT be logged, and MUST NOT change the hold-off.**

> **Note.** A keeper knows of its own rotations alone. A one-pass run beside a keeper can rotate a log and
> start a holder in a new one, and the keeper would then read that log if it is long enough. Its
> only effect would be a wrong reason on one line, or a try at the next pass in place of a hold-off.

**Rotation:**
- **At the start of every pass that holds `board-holder.lock`**, before the lease state is read,
  each host's log is rotated: every `board-holder-ssh.<host name>.log`
  in the state folder whose `<host name>` is a host's name, matched as
  [The hosts of a pass](#the-hosts-of-a-pass) matches a record's name, in the ordinal order of
  the host names, as v0.11 rotated them in that of the projects. The registry is not read yet, so
  its file order, which the turns of a pass follow (architect, 2026-11-26, for v0.12-T01, pin
  P46), cannot order them. One larger than 1 MiB (1,048,576 bytes) is renamed to
  `board-holder-ssh.<host name>.log.1`, replacing any older one, and the pass
  logs `<time> rotated lease=- alias=- pid=- host=<host name>`. The pass finds these logs by listing
  the state folder, since the registry is not read yet and each log is named by its host name
  (D55; [state.md, Another host's holder](state.md#another-hosts-holder)); a listing that fails
  rotates no host's log, and is not logged.
- **A failure to rotate, or to log the rotation, MUST NOT stop the pass**, and is not logged.
- **A holder that has the file open keeps writing to it under its new name**, since it opened the
  file shared for deleting. The next holder on that host opens a new log.
- **So only the named file is bounded.** A single long-lived holder that writes more than 1 MiB
  keeps writing to `board-holder-ssh.<host name>.log.1`, or to a file that a later rotation replaced, until it
  exits. A holder run with `-N` writes little.

### The launcher's error log

**`board-holder-launcher-errors.log` is the task's launcher's, not the keeper's**
([The task's launcher](#the-tasks-launcher)). Each line is
`<time> <message>`, where `<time>` is UTC in ISO 8601 with seven fractional digits and a `Z`
(`2026-11-18T05:07:00.1234567Z`). Its bytes and line ending are
[docs/state.md](state.md#the-keepers-files)'s.

## The installed task

**The keeper runs unattended as a Windows scheduled task for the user, `agentspace board holder`
(D30).** Registering it is persistent configuration on Terry's laptop, so it MUST only be done with
his yes (E0.02-T03-S01; vision.md). The installer itself asks for nothing; the yes is the caller's
to get.

**The task runs the installed programs**: the task's launcher, `agentspace-keeper-task.exe`, which
runs the keeper, `agentspace-keeper.exe`. Both are in the install folder, written `<install>` on
this page: `%USERPROFILE%\.agentspace\bin`, with `USERPROFILE`'s value written out (D37;
[operator.md, Programs and install layout](operator.md#programs-and-install-layout)).

### The task's fields

| Field | Value | Why |
|---|---|---|
| Name | `agentspace board holder`, in Task Scheduler's root folder (`\`) | |
| Description | `Keeps the agentspace board holder running while a lease is ready (D30).` | |
| Trigger 1 | At logon of the installing user | Starts the keeper at logon |
| Trigger 2 | Once, starting at the time of registration, written in UTC with a `Z`; repeating every minute (`PT1M`) with no duration, which Task Scheduler takes as indefinite; no end | Starts a crashed keeper again at its next firing, so within about a minute (E0.02-T04-S02). The firings fall on whole minutes after the registration time, whenever the keeper died. UTC, so a change of the laptop's zone does not move it |
| Principal | The installing user, logon type Interactive, run level Limited | Standard rights. The task runs only while the user is logged on ([Q18](#open-questions) covers logoff) |
| Execution time limit | None (`PT0S`) | The keeper runs for the whole session |
| Multiple instances | IgnoreNew | A firing while the keeper runs does nothing |
| Start when available | Yes | A missed start runs when it can |
| Start on batteries | Allowed | |
| Stop on going to batteries | No | |
| Restart count | 3 | Kept, though it was observed not to restart a keeper (below) |
| Restart interval | `PT1M` | |
| Action | The task's launcher by full path, `<install>\agentspace-keeper-task.exe`, with the one argument `-Watch` | The launcher passes `-Watch` to the keeper ([The task's launcher](#the-tasks-launcher)) |
| Action's working folder | `%USERPROFILE%`, with its value written out | So the task holds open neither the install folder nor a checkout, as the holder does not ([Starting a holder](#starting-a-holder), item 4) |

**Every other setting is Task Scheduler's default for a new task**, among them that the task is
enabled and is not hidden in Task Scheduler's library. So a registration over a task that was
disabled by hand enables it again ([Q14](#open-questions)).

**The action MUST name the programs in the install folder, never in a build's output folder or a
checkout**, since a build's folder can be cleaned and a git worktree is deleted after its branch
merges, and the task would then point at nothing. The installer enforces it
([The installer](#the-installer)).

> **Note.** The prototype's task runs `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe` with the
> arguments `"<pwsh>" "<checkout>\scripts\board-holder.ps1" -Watch`, each quoted, where `<pwsh>` is
> PowerShell 7's full path, in the working folder `<checkout>`, the main checkout of the repository
> it was installed from. The rewrite's installer replaces that task
> ([operator.md, Until v0.06 retires the prototype's entry points](operator.md#until-v006-retires-the-prototypes-entry-points)).

**What Task Scheduler does with this task, as observed on today's laptop.** These are observations,
not requirements; a check MUST NOT assert them:
- **RestartCount did not restart a keeper whose action exited non-zero.** A killed keeper was not
  restarted in E0.02-T03-S01. That RestartCount covers only a task that fails to start is the most
  likely reading of one observation, not a finding (D30). **The repeating trigger, not
  RestartCount, is what brings a crashed keeper back**, and that part is required. In
  E0.02-T04-S02 a killed keeper was started again 37 seconds later, and its first pass logged
  `kept`.
- **A firing ignored because the keeper runs set the task's last result to `0x800710E0`**, which
  is IgnoreNew at work, not a failure.
- **A killed keeper's task ended with last result `0xFFFFFFFF`**, the task's launcher passing on the
  killed process's exit code.
- **A trigger with a past start and no duration kept firing across reboot and logon** (D30, from
  22 such tasks on the laptop).

**What logoff does is unobserved.** The task runs only while the user is logged on, and Windows
ends a user's processes at logoff, which would end the keeper and, since the holder runs as the
same user in the same session, the holder too. Whether it does, and what the host's session then
does, is [Q18](#open-questions). The next logon's trigger starts a keeper, which finds the record
untrusted if the holder is gone, and starts a holder at once.

### The task's launcher

**`agentspace-keeper-task.exe` is a Windows program, with no console, that runs the keeper and
waits for it**, so the task shows nothing on screen. It ships in the install folder with the other
programs, built with them, and is never built at install
([operator.md, The programs](operator.md#the-programs)).

**Why a separate launcher (D37, which settles [Q8](#open-questions)).** The keeper MUST be a console program:
a person and the checks run it from a shell and read its stdout, stderr and exit code, and a shell
neither waits for a program with no console nor gives it its own. A console program that the task
ran itself would open a console window at every logon and every firing. So the task runs a launcher
with no console, which runs the keeper with no window.

- **Arguments:** the keeper's arguments (`-Watch`), passed on unchanged.
- **It runs `agentspace-keeper.exe`, found in its own folder**
  ([operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others)),
  with those arguments, with no console window, in its own working folder (the task's), and waits.
- **It exits with the keeper's exit code**, so a keeper that ends with an error is a failed run of
  the task.
- **It refuses with exit 2**, logging why, a keeper argument that holds a `"` or ends in `\`
  (`Refused: argument <n> holds a quote or ends in a backslash; only plain arguments such as -Watch
  are passed on.`), since quoting would split or join it. `<n>` counts the launcher's arguments
  from 1.
- **It exits 1, logging the error's kind and message, when the keeper could not be started or
  waited for**, a missing `agentspace-keeper.exe` included. The message is
  `Could not start <keeper's full path>: <kind>: <message>`, or `Could not wait for ...`, where
  `<kind>` is the error kind's name, such as `NotFound` (architect, 2026-11-19, for
  E0.06-T02-S07). A launcher that cannot learn its own path logs that and exits 1; it creates the
  log's folder when missing before it appends; and with `AGENTSPACE_STATE_DIR` unset and
  `USERPROFILE` unset or empty it has no log folder, logs nowhere, and never falls back to the
  system's profile folder.
- **It passes its own environment to the keeper unchanged**, and redirects none of the keeper's
  streams. The keeper runs with no window, so its stdout and stderr reach no one.
- **Its log** is `board-holder-launcher-errors.log`, in the folder
  [docs/state.md](state.md#the-keepers-files) gives for it. A failure to write it is ignored.
- **End in Task Scheduler ends the launcher.** Whether it also ends the keeper is not required:
  the prototype's End leaves the keeper running (E0.02-T04-S03's live check, D30), and
  [Stopping and starting the keeper](#stopping-and-starting-the-keeper) works either way.

> **Note.** The prototype's launcher is built at install time from
> `<checkout>\scripts\BoardHolderLauncher.cs` by the .NET Framework's C# compiler, as a Windows
> program, to `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe`. Its first two arguments are
> PowerShell 7's full path and the keeper script's, before the keeper's arguments, so `<n>` of its
> quote refusal is 3 for the first keeper argument. It runs
> `<pwsh> -NoProfile -NonInteractive -File "<script>" "<argument>"...`, and refuses fewer than 2
> arguments with exit 2 (`Refused: the launcher needs the path of pwsh.exe and of
> board-holder.ps1, and got <n> argument(s).`).

### The installer

```
<installer> [-DryRun | -Uninstall]
```

**`<installer>` is `agentspace-keeper-install.exe`, in the install folder**, which a person runs as
`agentspace-keeper-install` ([operator.md, The programs](operator.md#the-programs)). A real install
MUST be run from the install folder. Note on where this came from: the prototype's is
`pwsh -NoProfile -File <checkout>\scripts\install-board-holder.ps1`, run from the main checkout.

**Its arguments** are `-DryRun` and `-Uninstall`, each a switch that takes no value, matched
exactly and without regard to case ([operator.md, Argument style](operator.md#argument-style)).
There are no positional arguments, and there is no help: `-h`, `--help` and `-?` are unknown
arguments.

**Usage errors (D37, which settles [Q10](#open-questions)).** A usage error writes two lines to stderr,
`agentspace-keeper-install: <message>` and then `Usage: agentspace-keeper-install [-DryRun |
-Uninstall]`, changes nothing, and exits 2. The checks run in this order, and the first that fails
is the one reported:

| # | When | Message |
|---|---|---|
| 1 | An argument that is neither name, taken left to right | `Unknown argument '<raw>'.` |
| 1 | A name given twice | `-<Name> is given twice.` |
| 2 | `-DryRun` with `-Uninstall` | `-DryRun and -Uninstall cannot be given together.` |

`<Name>` is the argument's name as this page spells it; `<raw>` is what the caller gave. So
`-DryRun -Uninstall` changes nothing, as a dry run never does. **Check 1 is one scan from left to
right that ends at the first failure, asking of each argument, in this order, whether it is a
known name and whether that name was given before** (architect, 2026-11-19, for E0.06-T02-S06,
as [Usage errors](#usage-errors) reads the keeper's check 1). So `-DryRun -DryRun -Bogus` gives
`-DryRun is given twice.`, and `-Bogus -DryRun -DryRun` gives `Unknown argument '-Bogus'.`

**`-DryRun` builds the task's definition and prints the fields the installer sets, and changes
nothing**: no registration, no start, no removal. It does not look for a running keeper, and it
does not check that the programs exist. It exits 0. Its output, one `Label: value` line each, in
this order:

```
Warning: <folder> is not the install folder <install>. A real install from here is refused, because the task would run programs that a cleanup can remove.
Name: agentspace board holder
Description: Keeps the agentspace board holder running while a lease is ready (D30).
Trigger 1: AtLogOn user=<DOMAIN>\<user>
Trigger 2: Once StartBoundary=<registration time> EndBoundary=none[ StopAtDurationEnd=<True|False>]
Repetition 2: Interval=PT1M Duration=indefinite
Principal user: <DOMAIN>\<user>
RunLevel: Limited
LogonType: Interactive
ExecutionTimeLimit: PT0S (none)
MultipleInstances: IgnoreNew
StartWhenAvailable: True
DisallowStartIfOnBatteries: False
StopIfGoingOnBatteries: False
RestartCount: 3
RestartInterval: PT1M
Action Execute: <folder>\agentspace-keeper-task.exe
Arguments: -Watch
WorkingDirectory: <profile>
Runs: <folder>\agentspace-keeper.exe -Watch
Window: hidden
Start: a real install starts the task immediately after registering it.
Mode: dry run; nothing was registered or started.
```

- **`<folder>` is the folder of the installer's own executable**, `<install>` is
  `%USERPROFILE%\.agentspace\bin`, and `<profile>` is `%USERPROFILE%`. Every path is printed
  expanded.
- **The `Warning:` line appears only when `<folder>` is not `<install>`**, compared as full paths
  without regard to case.
- **`StopAtDurationEnd`** appears when the repetition reports that field. **The rewrite's
  definition sets it, to `False`, so its dry run always prints ` StopAtDurationEnd=False`**
  (architect, 2026-11-19, for v0.06, gaps FA-17 and FB-17).
- **`StartBoundary` is the time the dry run built its definition**, so a later real install
  registers a later one.
- **The rest of FA-17 and FB-17, ruled by the architect on 2026-11-19 for v0.06:**
  - **Every line of a dry run goes to stdout**, the `Warning:` line included, and nothing to
    stderr.
  - **`<registration time>` is the boundary exactly as the definition holds it: UTC with a `Z`,
    to the whole second**, `YYYY-MM-DDTHH:MM:SSZ`, as [The task's fields](#the-tasks-fields)'
    Trigger 2 row gives it. (Corrected by the architect the same evening, for E0.06-T02-S06: this
    line first said local time with its offset, against that row. The row wins, since a UTC
    boundary does not move when the laptop's zone does.) A real install's read-back prints the
    boundary as Task Scheduler returns it.
  - **`<DOMAIN>\<user>` is the current user's account as Windows names it**, the form of `ca`'s
    `<owner>` ([operator.md, ca](operator.md#ca)): for a local account, the computer's name, a
    backslash and the user name. Like an instance ID, it MUST be withheld from anything committed
    or reported, since the repository is public.
  - **A real install's read-back lines (step 6) are the dry run's `Trigger 1:`, `Trigger 2:` and
    `Repetition 2:` lines, in the same forms**, read from the task as Task Scheduler registered it,
    on stdout. Its `Removed` line and its final line go to stdout too, and its warnings to stderr.
  - **No check runs the installer** (conformance.md, [FB-25](conformance.md#coverage-of-the-operator-and-the-keeper)),
    so these lines are shown only by v0.06's cutover, when the real task is registered.
- **A trigger of another kind** prints `Trigger <n>: <its kind>`, and a repetition line is printed
  for any trigger that has an interval, with `Duration=indefinite` when it has no duration.
- Note on where this came from: the prototype's `Warning:` line says that `<checkout>` is a git
  worktree, not the main checkout. Its `Action Execute:`, `Arguments:`, `WorkingDirectory:` and
  `Runs:` lines name its own task ([The task's fields](#the-tasks-fields), the note), it prints a
  `LauncherSource:` line before `Start:`, and its last line ends `nothing was built, registered or
  started.`

**A real install, in this order:**
1. **Outside the install folder, it refuses**, with `agentspace-keeper-install: <folder> is not the
   install folder <install>. The task MUST run the installed keeper, because a build's folder can
   be cleaned or deleted. Install the programs, then run this from <install>.` on stderr, and exit
   2.
2. **It checks that `agentspace-keeper.exe` and `agentspace-keeper-task.exe` are in its folder.**
   A missing one fails with `agentspace-keeper-install: <path> is missing; install the programs
   again.` and exit 1.
3. **While a keeper runs, it refuses**, with exit 2 and nothing changed, stopped or killed. **A
   keeper runs when the task's state is Running, or when `board-holder-keeper.lock` in
   `%USERPROFILE%\.agentspace` is held** ([Locks](#locks)). **The installer MUST NOT read
   `AGENTSPACE_STATE_DIR` for this.** That variable is a check's and a worktree's, set in the shell
   the installer may be run from ([docs/state.md](state.md#what-moves-which-files)), so following it
   would look for the task's keeper in a throwaway folder. The task's keeper runs with the user's
   logon environment, which SHOULD NOT set it, and so uses `%USERPROFILE%\.agentspace`. Where the
   logon environment does set it, the check misses that keeper, and the outcome is the one this
   step's Why gives for any missed keeper. The lock is held when the file
   exists and opening it as a keeper does (for reading and writing, sharing read only, never
   creating it) fails because another process has it open; an open that succeeds is closed at once.
   The keeper's PID is then read from the file as a second keeper reads it. The message, on stderr:

   ```
   agentspace-keeper-install: A keeper is running (task state: <state>; keeper PID: <pid>). Stop it first: End the task in Task Scheduler (Stop-ScheduledTask), then stop the keeper's process by the PID above, once the keeper lock still gives that PID and that process runs the keeper. Its holder keeps running, and the keeper this install starts adopts it.
   ```

   `<state>` is `not registered` with no task. `<pid>` is the PID the lock file gives, `-` when the
   lock is held and the file gives none, and `none found` when only the task's state refused.
   **Why:** a registration while a keeper runs would leave that keeper running its old program,
   and the new task's keeper would find the keeper lock held and exit; ending the task may stop only
   the task's launcher, so the keeper MUST be stopped by its PID (D30, card #0067). The lock finds a keeper
   whoever started it, the prototype's included, which a match on a process's command line does not
   ([Q12](#open-questions)).

   **Which process is the keeper, for that stop:** the one whose PID `board-holder-keeper.lock`
   gives while the lock is held, checked just before the stop to still be so, and whose program is
   the keeper: `agentspace-keeper.exe`, or, for the prototype's keeper, `pwsh.exe` with
   `board-holder.ps1` and `-Watch` on its command line. A running process's PID is not reused, so
   no other match on a command line is needed. The PID alone is not enough: something other than
   a keeper can hold the file, and the PID in it can then be stale ([Locks](#locks)).
   **This paragraph binds a person, not the installer** (architect, 2026-11-19, for v0.06, gap
   FB-27): the installer finds a keeper by the lock and the task's state alone, and MUST NOT match
   a process's command line, the prototype's script name included. The prototype's names here are
   for v0.06's change-over, and leave this page with the prototype.
   **Status (E0.06-T06-S01, 2026-11-20): that change-over is done and the prototype was removed
   from the repository**, so the `pwsh.exe` alternative above names a keeper that can no longer be
   started. It is kept here as the record of the change-over. The rule that binds is the lock and
   the PID, and `agentspace-keeper.exe` as the program.
4. **It registers the task, replacing any task of that name with no prompt, and starts it at
   once.** A failure to register or start ends the install with exit 1.
5. **It removes the prototype's launcher, `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe`, if
   that file exists**, which the new task does not use, and prints `Removed <path>.` A failure to
   remove it prints `Warning: <path> could not be removed: <error>` to stderr, and does not change
   the exit code.
6. **It prints the registered task's trigger lines, read back, then** `Registered and started
   'agentspace board holder'. Log: %USERPROFILE%\.agentspace\board-holder.log` (the path expanded),
   and exits 0.

> **Note.** Where steps 1 to 3 came from: the prototype refuses from a git worktree, rather than
> from outside an install folder; it builds the task's launcher where the rewrite checks for it, and that
> build fails while the task runs the launcher; and it finds a running keeper by a `pwsh.exe`
> process whose command line holds its checkout's `scripts\board-holder.ps1` path, compared with
> case, and `-Watch` after a blank or a `"`. Its refusal names `install-board-holder.ps1` and that
> path.

**`-Uninstall`** ends the task if it is registered, unregisters it and prints `Unregistered
'agentspace board holder'.`, or prints `No task 'agentspace board holder' to remove.` It then
removes the prototype's launcher, `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe`, if present,
and prints `Removed <path>.` It exits 0, or 1 when the unregistration or that removal fails.
**It never removes a program from the install folder**, which the lease CLI and the operator share,
and it leaves `%USERPROFILE%\.agentspace` and every other file in it. It is not refused outside the
install folder, and it does not stop the keeper: ending the task may stop only the task's launcher, so the
keeper's process MUST still be stopped by its PID, checked as step 3 of a real install says (D30).
**A task that Task Scheduler refuses to end is unregistered all the same**, and the installer says
so on stderr, with exit 0: `Warning: The task could not be ended, so its program may still run:
<error>`, then `Get-Process agentspace-keeper, agentspace-keeper-task shows whether it does.`
(#0672). `<error>` is Task Scheduler's own, or `Task Scheduler does not say that it has ended` when it gave
none, or why the task's state could not be read: that state decides, read for up to 5 seconds after the
task was asked to end, so a task that was not running is no such failure.

**A removal of the prototype's launcher can fail on a launcher still exiting (unobserved).** The
installer removes it once the task is unregistered, without waiting for the launcher's process to
exit, and a launcher still exiting holds its file. Running `-Uninstall` again then removes it
([Q21](#open-questions)). The prototype's own `-Uninstall` deletes its launcher the same way.

**Any other error ends the installer with exit 1**, with one line on stderr that starts
`agentspace-keeper-install: `. Three of them, ruled by the architect on 2026-11-19 for
E0.06-T02-S06: `USERPROFILE` unset or empty, after the usage checks and in every mode `-DryRun`
included, is `agentspace-keeper-install: USERPROFILE is not set, so there is no home folder.`; a
keeper lock file that exists but cannot be opened for any reason but a sharing or lock violation
is `agentspace-keeper-install: The keeper lock <path> could not be checked: <error>`; and an
`-Uninstall` whose unregistration fails stops there, exit 1, and does not remove the prototype's
launcher, which a task that is still registered may yet run. The prototype prints PowerShell's own error record then, and its
arguments are bound by PowerShell, so an unknown argument there is PowerShell's error, with exit 1.

## Stopping and starting the keeper

**To stop the keeper:**
1. **End the task** (Task Scheduler's End, or `Stop-ScheduledTask`). Today that stops only the
   launcher.
2. **Stop the keeper's process by its PID, the process [The installer](#the-installer), step 3,
   defines as the keeper.** Never by name: another keeper process may be running, such as a check's keeper
   with its own state folder, or a one-pass run.
3. **To keep it stopped, also disable the task, or remove it with `-Uninstall`.** Otherwise the
   repeating trigger starts a keeper again within a minute. A later real install enables a disabled
   task again and starts it.

**Every host's holder keeps running throughout**, unsupervised. Each holds the board on its host
until it dies or a keeper stops it.

**A guard the keeper started runs on to its end**, since it is outside the keeper's job
([How the keeper starts it](#how-the-keeper-starts-it)). **While no keeper runs, no guard is
started**, so no host is stopped for want of a live lease until a keeper runs again, and each host
bounds itself by its lease horizon and its idle check alone (D57). A guard run by hand
(`agentspace-operator guard`) still works then ([operator.md, guard](operator.md#guard)).

**An orphaned keeper**, left by step 1 without step 2, keeps the board held, and the task's next
firing starts a second keeper that logs one `another keeper is running pid=<pid>` line and exits. That
is one line a minute, about 90 KB of `board-holder.log` a day, until the orphan is stopped. That is
accepted (D30): End is a step taken on purpose.

**To start it again:** start the task (`Start-ScheduledTask`), or wait for the repeating trigger,
or log on. The new keeper's first pass adopts each host's recorded holder (`kept`), with no new
holder and no new login on that host, when the holder is still trusted and its request port can be reused.

**To load new keeper code**, the keeper MUST be stopped and started again: a running keeper read
its program once, when it started, and a merge does not reach it. A re-registration (a real
install) is refused while a keeper runs, so it, too, comes after the keeper is stopped.

**#0443's install is followed by that restart** (D162 Q2; [Hosts](#hosts)): from the first full
run that succeeds, the registry's records hold `full_run_at` and `fingerprint`, which a keeper
program built before it reads as not valid. The restart MUST be made on Terry's word, typed to the keeper.

**A keeper started while a holder it did not start runs on a host MUST adopt that holder, with no
restart**, when the host's record names it, it passes the trust rules and [its port can be reused](#requests-from-a-host).
- **Original hosts keep their record format**, with `platform` only off `linux/arm64` ([A host's key and
  name](#a-hosts-key-and-name)), so a holder an earlier keeper recorded passes v0.06's trust rules
  when both keepers run with the same `-SshExe`.
- **So the first pass logs `kept ... host=<host name>`** and adopts it, with no new holder and no new
  login on the host, and writes nothing to the record. Adoption MUST NOT move, rename or rewrite a holder's file.
- **v0.07's rule that a keeper adopts v0.06's box holder, recorded in `board-holder.json`, ended
  with the box** (D128): a keeper never reads that file or `board-holder-ssh.log`, and the box's
  stack is deleted, so no such holder runs.

**Before a re-install, the task SHOULD be disabled as well, or the install run within the minute.**
A keeper started by the repeating trigger between the installer's check and its registration
keeps running the old program, and the new task's keeper finds the keeper lock held and exits. A real install enables the task again
([Q14](#open-questions)).

## Checking the keeper

**A conformance check of the keeper drives it only as a separate process (D34)**, through what this
page documents:
- **It MUST set `AGENTSPACE_STATE_DIR` to a throwaway folder**, writes its own `leases.json` there
  ([docs/state.md](state.md#the-lease-state-file)), and reads `board-holder.log`, the records and
  the processes the keeper starts.
- **It MUST set `USERPROFILE` to a throwaway folder as well**, since the host registry is found
  through it ([Hosts](#hosts)), and either writes its own `hosts.json` where
  [state.md](state.md#the-host-registry) places it under that folder, or writes none to have no
  hosts (D128). A check that left `USERPROFILE` as it is would read the user's real registry. The
  conformance harness already moves it (conformance.md, The harness).
- **A check that expects a holder MUST give the registry a `ready` record matching the
  lease's project, platform and hostname** (D128, D259 H5). A lease without a matching
  `ready` record is on no host.
- **It stubs ssh with `-SshExe`**, naming a `.cmd` that prints a line and stays alive until it is
  stopped, connecting nowhere and touching no file. A stub receives the holder's arguments on its
  own command line, which is how a check finds it, and does not receive the keeper's environment
  ([Streams and environment](#streams-and-environment)).
- **It controls time with `-Now`** for a one-pass run, and with `-IntervalSeconds`,
  `-BackoffBaseSeconds`, `-BackoffMaxSeconds`, `-ReleaseGraceSeconds`, `-MaxPasses` and the hidden
  `-FastFailureSeconds` and `-GuardIntervalSeconds` for a keeper, and from #0297 the hidden
  `-IdleIntervalSeconds`.
- **From #0432, every check that runs a keeper (`-Watch`) MUST set all three idle seams,
  `AGENTSPACE_IDLE_OPERATOR_CMD`, `AGENTSPACE_IDLE_LEASE_CMD` and `AGENTSPACE_IDLE_SSH_CMD`**,
  to stand-ins or to a path that names no file ([Its programs](#its-programs)), or its keeper's
  check could run the real operator, lease CLI and ssh: a live lease whose recorded proof is an
  hour old, as every fixture's fixed `created_at` is, makes the check start `status -All` (D156
  T10). `keeper-common.ps1` and the crate's `tests/common` name a path that does not exist for
  each, so a case's check writes `idle failed step=status` and starts nothing;
  `test-unmet-keeper-idle.ps1` names its stand-ins ([Its conformance cases](#its-conformance-cases)).
  Until #0432 a check with no `<home>\.claude\projects` folder needed none.
- **From #0605, every check that runs a keeper (`-Watch`) MUST write a fresh `sign-in-read.json`
  into its state folder, or name an AWS stand-in with `AGENTSPACE_AWS_CMD`**, or its keeper's read
  of the sign-in's end starts the real AWS CLI ([The sign-in's end](#the-sign-ins-end)). The record
  is `{"version":0,"read_at":"<now>"}` and one LF, `<now>` being the current UTC second as
  `YYYY-MM-DDTHH:MM:SSZ`. `keeper-common.ps1` writes it into every case's home and names a tripwire
  too, the crate's `tests/common` writes it for every `-Watch` run of the built program, and
  `test-unmet-keeper-sign-in.ps1` removes it and names its stand-in.
- **From #0470, a check that needs the idle backstop's work done MUST NOT count on it within a number
  of passes** (D171 G5, D172 K8): it waits, with a deadline, for the calls or the line that show it,
  and then stops its keeper, since a keeper that ends by `-MaxPasses` cuts the check short
  ([The keeper's end](#the-keepers-end)).
- **From v0.08, every check that runs a keeper (`-Watch`) MUST set `AGENTSPACE_GUARD_CMD` to a
  stand-in**, which touches nothing outside the check's home, and SHOULD set the operator's test
  seam (`AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD`, `AGENTSPACE_SCP_CMD`) to stand-ins as well. The
  rule is [conformance.md, The harness](conformance.md#the-harness)'s (pin P15; architect,
  2026-11-21, for v0.08-T01). A keeper with no `AGENTSPACE_GUARD_CMD` starts the operator beside it
  as a real guard ([Starting the guard](#starting-the-guard)), which could stop a real host. A
  check MUST NOT run a real guard. A one-pass run starts no guard; its check SHOULD set the
  stand-in all the same, so a build that got this wrong starts nothing real (G12).
- **It MAY watch the state folder for the launch files** while a holder is started, and hold them
  to [docs/state.md](state.md#a-holders-launch-files) and [The handshake](#the-handshake): that
  each start writes a request, a claim and a result under one `<hex>`, and that the pass removes
  all three. They are part of the contract ([Starting a holder](#starting-a-holder)).
- **It MAY see the holder's environment through its stub**, which can write it to its host's
  `board-holder-ssh.<host name>.log`, to show that a variable set only for the keeper does not reach the
  holder ([Streams and environment](#streams-and-environment)). A stub MUST NOT print the
  environment's values to anything but that log, and a check reads the variables it names only
  (AGENTS.md, "Terry's real files in a review").
- **It MAY tell one host's holder from another's by the alias on the stub's command line**, and
  MAY make one host's stub exit at once and another's stay alive by that alias, so one stub stands
  in for every host.
- **It MUST NOT call the hidden `-Launch`**, and MUST NOT run the installer for real, touch the real
  task, or touch the user's real state folder, real `hosts.json` or `~/.ssh`.
- **It MUST stop every stub holder it started**, by its checked PID.

> **Note.** The prototype's suite uses `scripts/test-board-holder-stub.cmd` as its stub.

**Card #0066 (the keeper's checks flake under load) is carried in here as a requirement on every
check of the keeper.**
- **A check MUST wait on what it checks, never on a fixed sleep**: for a log line to appear, a
  process to exit, or a file to change, polling or watching until it does or a deadline passes.
- **The deadline MUST be long enough for a loaded laptop**, and a check MUST fail with what it was
  waiting for when the deadline passes.
- **The keeper's checks MUST pass 5 times in a row with two other copies of the suite running**,
  which is #0066's done-when, and closes it once the rewrite's checks meet it.
- **Source:** the prototype's "Watch locked" case failed two checks on `main` in one run that
  shared the laptop with two other copies of the suite and a live keeper ("the loop ends on its own
  with exit 0", and "a later pass ran and logged idle"). Run alone, it passed three times out of
  three. Its checks assume a pass finishes within a fixed time.

**Card #0068's check:** a check MUST show that a tracked stub holder which exits between a keeper's
look and its pass's trust check gets the grace before the next start, with no start in that pass
([Release grace](#release-grace)). It is `conformance/keeper/test-unmet-holder-dies-mid-pass.ps1`
([docs/conformance.md](conformance.md#the-files-that-are-expected-to-fail)), which settles
[Q9](#open-questions).

**The refused ports' cases** (D191 F7, #0514) are `conformance/keeper/test-unmet-holder-refused.ps1`'s,
with a stand-in holder that writes ssh's words to its log and ends, each result named
`keeper.md#the-holders-log (R<n>): <text>`:

| # | The case | It shows |
|---|---|---|
| R1 | A holder the keeper started writes the refusal and ends | Its host's next `grace` line (R1), or `backoff` line (R1b), ends in ` reason=The host refused the board's ports.`; its seconds are what they are without it, and the next start still waits them |
| R2 | It writes another error of ssh and ends | The line ends at `host=swimcoach` |
| R3 | A second keeper adopts a holder a first one left running, which then writes the refusal and ends | No reason |
| R4 | The holder's log passes 1 MiB and a pass logs `rotated`; the holder then writes the refusal and ends | No reason |
| R5 | An earlier holder's refusal is in the log before the start, and this holder ends otherwise | No reason |
| R6 | The keeper stops a holder whose log holds the refusal | No reason |

**What the keeper crate's own tests show of it, and no case does**: a start that failed, a log that is
missing, shorter than at the start or no file, a new file at the name of a rotated log, a rotation by a
pass that then failed, the bound on what is read, and one host refused beside one that was not. **That
real ssh writes these words** is shown by a run of `scripts/live/real-ssh-refusal.ps1`, which no
stand-in can show.

**The cases of a host that is not running** (D252 A10, #0681) are `conformance/keeper/test-holder-no-start.ps1`'s, `N1`
to `N8`, with a stand-in holder that writes the ProxyCommand's words and ends, or stays
([conformance.md](conformance.md#e120-t01-s04s-cases-and-plants)). **What the crates' own tests show, and no case
does**: when each try comes to the second, two hosts of which one waits, a `lost`, a slow refusal after a first alive
look, a log rotated during a wait, an adopted holder, a start that may have left a holder running, and the
environment block's order and hidden entries.

### Conformance cases for a host per project

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the
keeper, written by E0.07-T04-S03** (D53, D55). Each runs with a throwaway `USERPROFILE` and state
folder, a stub `-SshExe`, and a registry the case writes, or none. `<p>` is a project the case
names, such as `agentspace`, with a `ready` record of its own. No case needs a real host: a
holder's connection is a stub's.

| # | The case | It shows |
|---|---|---|
| H1 | Every v0.06 case of the keeper, run with a registry that holds swimcoach's record alone, `{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}` (D128); and, with no registry, one pass and one keeper with nothing else | With the registry, swimcoach's host behaves as v0.06's keeper did, line for line, but for ` host=swimcoach` on every line of its turn ([Log lines](#log-lines)), its files' names, `board-holder.swimcoach.json` and `board-holder-ssh.swimcoach.log`, and a pass that takes no turn and logs no line when no lease, record or tracked holder names its host (D128), and, from v0.08, but for the guard's start lines of a keeper, run with a stand-in guard ([Conformance cases for the guard's start](#conformance-cases-for-the-guards-start); architect, 2026-11-21, for v0.08-T01, pin P18). With no registry, a pass takes no turn, logs no line and exits 0, and a keeper holds no board (D128) |
| H2 | No registry; a ready `linux/arm64` lease of any project, swimcoach's included; one-pass run | No holder is started and no holder record of any host is written, the pass exits 0, and no registry is made (D128). With swimcoach's record, its holder's record is `board-holder.swimcoach.json`, its log `board-holder-ssh.swimcoach.log`, and no `board-holder.json` is written ([Hosts](#hosts)) |
| H3 | Registry with swimcoach and `<p>`, both `ready`, in that order; a ready swimcoach lease and a ready `<p>` lease; one-pass run | One pass starts two holders, in the registry's order: two `started` lines, `host=swimcoach` then `host=<p>`; records `board-holder.swimcoach.json` and `board-holder.<p>.json`, and no `board-holder.json`; each launch request's `log` is its host's; and the two starts' launch files never exist at the same time: the second start's request appears only after the first start's three files are gone ([The order of a pass](#the-order-of-a-pass), [Timings of a start](#timings-of-a-start)) |
| H4 | Two ready leases on each of two hosts, with differing and with equal `expires_at` | Each host's holder goes through that host's latest-expiring lease, ties to the lowest ID, and never through the other host's ([Which lease](#which-lease)) |
| H5 | A ready `<p>` lease, `<p>`'s record `creating`, then `failed`, then absent, beside swimcoach's `ready` record | The lease is on no host each time (D128): no holder goes through it, swimcoach's included, no `board-holder.<p>.json` is written, and the pass, with no host, logs no line ([Which host a lease is on](#which-host-a-lease-is-on)). Until v1.0-T04 it was on the box each time |
| H6 | A hand-edit safeguard: `<p>`'s holder running and recorded; its record in the registry rewritten to `creating` by the case, as a person's edit would (nothing in agentspace does, D48) | The next pass stops it: `stopped ... host=<p>`, `board-holder.<p>.json` removed, the stub's PID gone; swimcoach's holder running beside it is kept in the same pass ([Stopping a holder](#stopping-a-holder)) |
| H7 | A running stub recorded in `board-holder.<q>.json` for a project `<q>` with no record in the registry | The pass gives `<q>` a turn and stops that holder ([The hosts of a pass](#the-hosts-of-a-pass)) |
| H8 | **Retired by D128.** It held that `board-holder.swimcoach.json` was no record beside the box's `board-holder.json`; it is swimcoach's host's record now (H2f), and `board-holder.json` is no host's (H30) | None |
| H9 | Keeper; `<p>`'s stub exits at once, swimcoach's stays alive | `<p>`'s fast failures, each either a `failed ... host=<p>` line or a `started ... host=<p>` line whose holder a later look finds gone (step 7 of [The handshake](#the-handshake): a holder that exits a moment after the start's check is recorded; architect, 2026-11-21, for v0.07-T04), with `backoff seconds=<n> host=<p>` growing per `<p>`'s count, while swimcoach's holder is kept in a pass every `-IntervalSeconds`; no swimcoach line waits on `<p>`'s backoff ([Watching](#watching)) |
| H10 | Keeper; `<p>`'s holder stopped (its lease released) while swimcoach's lease stays ready | `grace seconds=<n> host=<p>`; passes go on every `-IntervalSeconds` with swimcoach's `kept`; no start on `<p>` until its grace has run, then a start at the first pass after it if a `<p>` lease is ready ([The keeper's wait](#the-keepers-wait)) |
| H11 | Keeper tracking holders on two hosts; one host's record removed between look and pass, as #0068's check does | `lost ... host=<that host>` and its grace, with the other host's holder kept in the same pass ([Release grace](#release-grace)) |
| H12 | Each in turn: a registry that is not JSON, one that fails its schema, one in which two records share a project and hostname, one whose record's stack does not name its host (D128), and a folder in its place; holders running on two hosts | One `failed lease=- alias=- pid=- reason=Host registry could not be read:` line, exit 1, both holders running and both records unchanged ([Hosts](#hosts)) |
| H13 | A registry the case holds `hosts.lock` on, then releases | Passes run while the lock is held; the registry's bytes and time stamps and `hosts.lock` are never written, and a missing `hosts.lock` is never created ([Locks](#locks)) |
| H14 | `board-holder-ssh.<p>.log` and `board-holder-ssh.swimcoach.log` over 1 MiB, and v0.06's `board-holder-ssh.log` over 1 MiB | Each host's is renamed to `.log.1`, and `rotated lease=- alias=- pid=- host=<host name>` is logged for each in the ordinal order of the host names; `board-holder-ssh.log` is left whole, with no `.log.1` (D128; [The holder's log](#the-holders-log)) |
| H15 | Upgrade: a running stub recorded in v0.06's form in `board-holder.swimcoach.json`, through a ready swimcoach lease, with swimcoach's record `ready` (D128; until v1.0-T05, in the box's `board-holder.json`); a keeper started | Its first pass logs `kept ... host=swimcoach` and adopts the holder: no new start, no launch files, the record unchanged ([Stopping and starting the keeper](#stopping-and-starting-the-keeper)) |
| H16 | A record of `<p>` that cannot be removed (the case holds it open sharing read and write but not delete, so the keeper reads it and cannot remove it; architect, 2026-11-21, for v0.07-T04) after it fails to be trusted, beside a holder on a host `<r>` whose project comes after `<p>`'s | `<p>`'s turn ends with its `failed lease=- alias=- pid=- host=<p> reason=The pass stopped on an error: The record could not be removed:` line, `<r>`'s turn still runs and keeps its holder, and the one-pass run exits 1 ([The order of a pass](#the-order-of-a-pass)) |
| H17 | A registry with swimcoach and `<p>`, both `ready`; no lease, no holder record and no holder log for any host; one-pass run, then a keeper's passes | No host is in any pass, so each pass logs no line (D128), and the one-pass run and the keeper exit 0 ([Idle](#idle), [The hosts of a pass](#the-hosts-of-a-pass)) |
| H18 | `AGENTSPACE_STATE_DIR` set to a folder other than `<USERPROFILE>\.agentspace`; a `hosts.json` in the state folder that is not JSON, and a valid registry with swimcoach and `<p>`, both `ready`, in `<USERPROFILE>\.agentspace`; a ready `<p>` lease; one-pass run | The pass reads the registry from `<USERPROFILE>\.agentspace` and never from the state folder: no `Host registry could not be read` line, and a `started ... host=<p>` line ([Hosts](#hosts)) |

**The rest of v0.07's done-when for the keeper is live** (D53): that the keeper holds the board on
agentspace's own host, which no stand-in can show.

### Conformance cases for a host per project and platform

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the
keeper, written in v0.12's conformance turn** (D91, D101; each ID continues this page's `H` list
above, from H19, and no ID is used by another document's cases, architect, 2026-11-26, for
v0.12-T01, pins P11 and P31). Each runs as the cases above do, with a throwaway `USERPROFILE` and
state folder, a stub `-SshExe`, a stand-in guard, and a registry the case writes. `<p>` is a
project the case names, with a `ready` record on each platform the case uses: `linux/arm64`,
`linux/amd64` or `windows/amd64`, the last two written as `<p>.linux-amd64` and
`<p>.windows-amd64` where a host name is meant ([A host's key and
name](#a-hosts-key-and-name)). No case needs a real host: a holder's connection is a stub's.

| # | The case | It shows |
|---|---|---|
| H19 | Registry with swimcoach's host and `<p>`'s `linux/arm64` and `windows/amd64` hosts, all `ready`; a ready `<p>` lease on each platform; one-pass run | Two `<p>` holders are started, one through each lease, never one through both: `started ... host=<p>` and `started ... host=<p>.windows-amd64`, and no line of swimcoach's, which has nothing to do; records `board-holder.<p>.json`, with no `platform` member, and `board-holder.<p>.windows-amd64.json`, with `platform` `windows/amd64`; each launch request's `log` is `board-holder-ssh.<p>.log` and `board-holder-ssh.<p>.windows-amd64.log` ([A host's key and name](#a-hosts-key-and-name)) |
| H20 | Registry holding, after swimcoach's record and in this file order, `<q>`'s `linux/amd64` host, `<p>`'s `linux/arm64` host, `<q>`'s `linux/arm64` host and `<p>`'s `linux/amd64` host, all `ready`, with `<p>` before `<q>` in ordinal order; a ready lease on each; one-pass run | The turns follow the registry's file order and no sorted order: the `started` lines' `host=` fields read `<q>.linux-amd64`, `<p>`, `<q>`, `<p>.linux-amd64`, in that order ([The hosts of a pass](#the-hosts-of-a-pass); architect, 2026-11-26, for v0.12-T01, pin P46) |
| H21 | Registry with swimcoach's host and `<p>`'s `linux/arm64` host, `ready`, and a record of `<p>`'s `linux/amd64` host that is `creating`; a ready `<p>` lease for `linux/amd64` and one for `linux/arm64` | The `linux/amd64` lease is on no host: the `linux/arm64` host's holder goes through the `linux/arm64` lease alone, even when the `linux/amd64` lease expires later, and no line, record or log of `<p>.linux-amd64` appears ([Which host a lease is on](#which-host-a-lease-is-on); architect, 2026-11-26, for v0.12-T01, pin P13) |
| H22 | No registry; a ready lease of `<p>` on `windows/amd64`; one-pass run | The lease is on no host: no holder is started, the pass, with no host, logs no line (D128), and no `board-holder.<p>.windows-amd64.json` appears ([Which host a lease is on](#which-host-a-lease-is-on); architect, 2026-11-26, for v0.12-T01, pin P13) |
| H23 | A `board-holder.<p>.windows-amd64.json` naming a running stub, in a registry where that host is `ready` and no `<p>` lease on that platform is ready | The pass stops that holder: `stopped ... host=<p>.windows-amd64`, the record removed, the stub's PID gone, then `grace seconds=<n> host=<p>.windows-amd64` in a keeper; a running stub of `<p>`'s `linux/arm64` host through a ready lease is kept in the same pass ([The hosts of a pass](#the-hosts-of-a-pass), [Stopping a holder](#stopping-a-holder)) |
| H24 | Each in turn: a `board-holder.<p>.linux-arm64.json`, a `board-holder.<p>.windows-arm64.json`, a `board-holder.<p>.windows-amd64.extra.json` and a `board-holder.<p>.-amd64.json`, each naming a running stub | None is a record: the keeper never reads, removes or stops any of them, and no line names them ([The hosts of a pass](#the-hosts-of-a-pass)) |
| H25 | A `board-holder.<p>.windows-amd64.json` whose `platform` member is `linux/amd64`, naming a running stub, with `<p>`'s `windows/amd64` host `ready` and a ready lease of it | The record is not valid, so it is removed and the stub is left running, as for any record that fails [Trusting the record](#trusting-the-record), and the pass starts a holder through the lease |
| H26 | `board-holder.swimcoach.windows-amd64.json` naming a running stub, with a `windows/amd64` host of `swimcoach` `ready`, and `board-holder.swimcoach.json` naming another, with swimcoach's `linux/arm64` host `ready` | swimcoach's `linux/arm64` host's turn uses `board-holder.swimcoach.json` alone, and the other host's turn uses `board-holder.swimcoach.windows-amd64.json`; neither is read as the other's, and both holders are kept ([The hosts of a pass](#the-hosts-of-a-pass)) |
| H27 | `board-holder-ssh.<p>.windows-amd64.log` over 1 MiB | It is renamed to `board-holder-ssh.<p>.windows-amd64.log.1`, and `rotated lease=- alias=- pid=- host=<p>.windows-amd64` is logged after the `rotated` line of any host whose host name is before it in ordinal order ([The holder's log](#the-holders-log)) |
| H28 | Keeper tracking holders on `<p>`'s `linux/arm64` and `windows/amd64` hosts; the `windows/amd64` one's stub exits at once, the other's stays alive | The failures, backoffs and graces are the `windows/amd64` host's alone: `backoff seconds=<n> host=<p>.windows-amd64` lines grow with its count, while the `linux/arm64` host's holder is kept every pass ([Fast failures and backoff](#fast-failures-and-backoff)) |
| H29 | Every v0.11 case of the keeper, run against a registry whose records all name `linux/arm64`, or none a platform, written in the ordinal order of their projects after swimcoach's | Each behaves as it did, line for line: no `host=` field reads other than a project, and no holder record holds a `platform` member (architect, 2026-11-26, for v0.12-T01, pins P12 and P16) |
| H30 | A leftover v0.06 `board-holder.json`, planted in the state folder before a one-pass run with a ready swimcoach lease on swimcoach's `ready` host, and the same run without it (D128; architect's ruling (c) on #0308) | The two passes log the same lines, start the same holder and write the same `board-holder.swimcoach.json`, and the planted file's bytes are equal before and after the pass: the keeper never reads, writes or removes it |

### Conformance cases for the guard's start

**Each behavior below is one that a stand-in can show, and MUST be a conformance case of the
keeper, written by E0.08-T04-S03** (D62, D63). Each runs with a throwaway `USERPROFILE` and state
folder, written `<home>` and `<state>`, a stub `-SshExe` where a holder is needed, and
`AGENTSPACE_GUARD_CMD` naming a stand-in guard: a `.cmd` that appends one line to a file of the
case's own in `<home>` for each run, with its arguments, its working folder and the time, and
exits 0, or stays alive until the case stops it where the case says so. Where a case reads the
guard's environment, the stand-in writes the variables the case names to that file, and the case
compares them and reports a mismatch by the variable's name, never by its value (AGENTS.md, "A
test MUST NOT print, log or format the values of an environment it captured"). No case runs a
real guard, and no case touches `<home>`'s `guard.log`, which only a guard writes.

| # | The case | It shows |
|---|---|---|
| G1 | Keeper, `-MaxPasses 1`, no lease, no registry | One `guard started pid=<pid>` line, with no `host=`, before the pass's `idle` line; the stand-in ran once, with exactly the one argument `guard`, in the working folder `<home>`; exit 0 ([When the keeper starts it](#when-the-keeper-starts-it), [How the keeper starts it](#how-the-keeper-starts-it)) |
| G2 | Keeper, `-IntervalSeconds 1`, `-MaxPasses 5`, `-GuardIntervalSeconds` not given | Exactly one `guard started` line and one run of the stand-in: at most one start every 300 seconds |
| G3 | Keeper, `-IntervalSeconds 1`, `-GuardIntervalSeconds 3`, passes over about 10 seconds | Two or more `guard started` lines, each one's `<time>` at least 3 seconds after the one before's, and one run of the stand-in for each ([When the keeper starts it](#when-the-keeper-starts-it): the seconds count from the end of the attempt) |
| G4 | Keeper, no lease, `-IntervalSeconds 20`, `-GuardIntervalSeconds 12`, `-MaxPasses 2` | Exactly two `guard started` lines: the second between the first pass's `idle` line and the second's, about 12 seconds after the first start; the second `idle` line still about 20 seconds after the first: a start that falls due in a wait is made there, and the wait ends when it would have |
| G5 | Keeper, `-IntervalSeconds 1`; the case holds `<home>\.agentspace\guard.lock` open sharing nothing from before the keeper starts, then closes it | No run of the stand-in and no guard line while it is held, and the passes go on; after it is closed, a `guard started` line no later than just before the first pass that starts after the close, without waiting `-GuardIntervalSeconds` ([guard.lock: tried, never held](#guardlock-tried-never-held)) |
| G6 | Keeper; a folder in place of `<home>\.agentspace\guard.lock`; `-GuardIntervalSeconds 5` | `failed lease=- alias=- pid=- reason=The guard could not be started: guard.lock could not be opened: Windows error <n>.`, no run of the stand-in, the next such line no sooner than 5 seconds later, and every pass's lines as without it |
| G7 | Keeper; no `<home>\.agentspace` folder (the state folder elsewhere) | A `guard started` line, and the keeper creates neither `<home>\.agentspace` nor `guard.lock` |
| G8 | Keeper; `AGENTSPACE_GUARD_CMD` naming no file; a holder running through a ready lease | `failed ... reason=The guard could not be started: The program that AGENTSPACE_GUARD_CMD names does not exist.`; the holder kept in every pass, no hold-off set, no record changed, exit 0 at `-MaxPasses` ([What a failed start changes](#what-a-failed-start-changes)) |
| G9 | Keeper run in a working folder that holds the stand-in; `AGENTSPACE_GUARD_CMD` the stand-in's relative path | The stand-in runs: the relative value was made full against the keeper's working folder |
| G10 | Keeper given `AGENTSPACE_STATE_DIR` as a relative path, `AGENTSPACE_SSH_DIR`, `AGENTSPACE_PROXY_COMMAND`, `AGENTSPACE_AWS_CMD`, and a variable of the case's own whose name does not end `_CMD` | The stand-in sees `USERPROFILE` as `<home>`, the state and ssh folders full, `AGENTSPACE_PROXY_COMMAND` and `AGENTSPACE_AWS_CMD` exactly as given, `AGENTSPACE_GUARD_CMD` as given, and not the case's own variable ([The guard's environment](#the-guards-environment)) |
| G11 | Keeper, `-MaxPasses 1`; the stand-in stays alive; then, while it still runs, a new keeper | The keeper exits 0 while the stand-in still runs, outside the keeper's job; the new keeper takes `board-holder-keeper.lock` while the stand-in runs, logging no `another keeper is running` line, so the guard holds no handle of the keeper's lock; the case then stops the stand-in by the PID of the first `guard started` line, checked first ([How the keeper starts it](#how-the-keeper-starts-it)) |
| G12 | One-pass run, with `AGENTSPACE_GUARD_CMD` set | No run of the stand-in and no guard line ([When the keeper starts it](#when-the-keeper-starts-it)) |
| G13 | Keeper, `-MaxPasses 1`; the case holds `board-holder.lock`, so the pass logs `skipped` | A `guard started` line all the same: the start is not inside a pass, and does not wait on `board-holder.lock` |
| G14 | Keeper; the stand-in a `.cmd` whose path holds a space | The stand-in receives exactly the one argument `guard` |
| G15 | `-GuardIntervalSeconds 5` without `-Watch`; `-Watch -GuardIntervalSeconds 0` | `-GuardIntervalSeconds is for -Watch.` and `-GuardIntervalSeconds '0' is not a whole number from 1 to 86400.`, each with exit 2 and nothing logged ([Usage errors](#usage-errors)) |
| G16 | A second keeper, started while the case holds `<state>\board-holder-keeper.lock` as a keeper would | Its one `another keeper is running pid=<pid>` line, exit 0, no run of the stand-in and no guard line: a keeper that cannot take its lock starts no guard ([board-holder-keeper.lock: one keeper at a time](#board-holder-keeperlock-one-keeper-at-a-time)) |

**Every existing keeper case is run with a stand-in guard from v0.08 on**, and ignores the guard's
lines where it reads a keeper's log line for line (H1; architect, 2026-11-21, for v0.08-T01, pin
P18). A case MUST NOT assume a keeper's first line is a pass's.

**Three `<why>` rows of [The keeper's lines for it](#the-keepers-lines-for-it) are the keeper
crate's own tests, not conformance cases**, since no case can bring them about from outside
without touching the program under test: `The operator program is not installed beside this
program.`, which needs a keeper with no `AGENTSPACE_GUARD_CMD` and no operator beside it;
`Windows' command interpreter cannot be found, because SystemRoot is not set.`; and
`The detached start failed: <error>`, the bound's text among them.

**What no stand-in can show is live, and is named here for the live turns** (D62):
- **E0.08-T05-S01, after the install:** the installed keeper, restarted to load the new build
  ([Stopping and starting the keeper](#stopping-and-starting-the-keeper)), logs `guard started
  pid=<pid>` at its first iteration and then about every 300 seconds. `guard.log` gains a line
  only for a run that stops a host, finds one unexplained, or fails
  ([operator.md, guard](operator.md#guard)), so a run that leaves every host as it was adds none.
  The laptop-away check, which stops the keeper, sees no `guard started` line while it is stopped.
- **E0.08-T06-S01 and S02, release:** with the keeper's real holder on the host, the release ends
  it, and `board-holder.log` shows no `stopped` line for it, then `grace seconds=95` (with the
  host's `host=` field), or `lost` and the grace, or, when a pass
  came between the release's write and its end of the clients, `stopped` and the grace; and no
  `ssh.exe` of that alias is left on the laptop ([Release grace](#release-grace)). The host is then `stopped`
  within D56's bound by a guard the keeper started.
- **E0.08-T06-S01 and S02, expiry, a quiet held lease and the next lease:** each host stop or
  keep is made by guards the keeper started, at most about 300 seconds apart.
- **E0.08-T06, an unexplained host on agentspace's host:** a host started with `up -Host` and no
  lease is reported by `guard.log` and `status -All`, and stopped within the bound, by a guard the
  keeper started.

## Requirements the prototype does not meet yet

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository, so this table
is history.** It records what the rewrite was built to do differently, and no conformance check
runs against the prototype any more. The requirement in each row's first column still binds
the keeper that is built now.

**Behavior this page requires that the prototype does not show, so a conformance check run against
the prototype is expected to fail here.** **The rewrite MUST NOT copy the prototype's behavior in
this table.**

| Requirement | The prototype | Card or question |
|---|---|---|
| When a keeper tracks a holder and its pass finds no trusted holder, the pass starts nothing and logs `lost` for it, and the grace (or the longer backoff) follows that pass | Removes the record and starts a holder at once; the grace applies only after that holder fails. With no lease ready it logs `idle`. It never logs `lost` | #0068; D35; [Q6](#open-questions) |
| The keeper's checks wait on what they check, never a fixed sleep, and pass 5 times in a row beside two other copies of the suite | The "Watch locked" case assumes a pass ends within a fixed time | #0066 |
| `-DryRun` changes nothing, whatever else is given | `-DryRun -Uninstall` uninstalls, since `-Uninstall` is checked first | [Q10](#open-questions) |
| A stop's failure reason says in words why nothing was stopped | Names an internal outcome of its stop routine | [Stopping a holder](#stopping-a-holder) |
| An error taking `board-holder.lock` other than the file being in use fails the pass with exit 1 | Retries every I/O error for 10 seconds and logs `skipped ... reason=locked`, exit 0; only access denied fails the pass | [Locks](#locks) |
| Each line of `board-holder.log` lands whole at the end of the file, even with two writers at once | Finds the end of the file when it opens the log, then writes there, so two writers may overwrite each other's line (not verified by a run) | [Log lines](#log-lines) |
| Each create call of a start is bounded at 10 seconds, and one that reaches the bound counts as a call that threw | Sets no bound on a create call, so one that hangs holds the pass and `board-holder.lock` for as long as it hangs | D35; [Q15](#open-questions) |
| `-SshExe`'s default is the value of `SystemRoot`, then `\System32\OpenSSH\ssh.exe` | Uses the fixed text `C:\Windows\System32\OpenSSH\ssh.exe`. The two differ only on a machine whose Windows folder is elsewhere, so no check on a machine seen so far fails on it | D35; [Command line](#command-line) |
| The installer's usage errors are its own: two lines on stderr, nothing changed, exit 2 | PowerShell's binder answers an unknown argument with its own error record and exit 1 | [The installer](#the-installer); [Q10](#open-questions) |
| The installer finds a running keeper by the task's state or `board-holder-keeper.lock` | Matches a `pwsh.exe` process's command line against its own checkout's script path, and finds none when the process list cannot be read | [The installer](#the-installer); [Q12](#open-questions) |

## Open questions

**Status (E0.06-T06-S01, 2026-11-20): the prototype was removed from the repository.** A question
below that asks what the prototype does is moot, since nothing can run it to find out, and its
answer was never a requirement of the rewrite.

**What reading the code and the docs could not settle.** After the clean-room review
(E0.04-T04-S01, #0080), E0.04-T05-S04 (#0091) and E0.04-T05-S02 (#0089), every question here is
either closed or marked "Later, not blocking", with the reason in its last cell, and none of
those blocks building a drop-in of contract v0.

| | Question | Settled by |
|---|---|---|
| **Q1** | **Later, not blocking:** **Is a keeper for a laptop that is not Windows in scope?** Everything here is Windows: Job Objects, WMI, Task Scheduler, `cmd.exe`. D4 makes the host's platform a parameter, but says nothing of the laptop's. | Contract v0's caller runs on Windows (D8; [lease-api.md](lease-api.md#the-program)), and this page specifies a Windows keeper in full, so a drop-in has nothing to guess. Later: the architect, with the lease CLI's Linux and macOS callers |
| **Q2** | **Closed by E0.07-T01-S04 (#0144; D30, D50, D55).** ~~One holder per host, or one in all?~~ One per host. Each pass groups the ready leases by their host ([Which host a lease is on](#which-host-a-lease-is-on)) and, for each host, keeps or starts one holder through that host's latest-expiring ready lease, ties to the lowest ID. The box keeps v0.06's record and log; another host has its own, named by its project ([Hosts](#hosts)). The two locks, the keeper's log and the launch files stay one for every host (architect, 2026-11-20, for v0.07-T01). Backoff and release grace are per host ([Watching](#watching)). | Closed |
| **Q3** | **Closed by D37 (architect, 2026-11-18).** ~~What is the rewrite's keeper entry point called, and does it keep PowerShell-style arguments (`-Watch`, `-SshExe`)?~~ It is `agentspace-keeper.exe`, a console program in the install folder, and its usage lines and messages name it `agentspace-keeper` ([Command line](#command-line); [operator.md, Programs and install layout](operator.md#programs-and-install-layout)). It keeps the single-dash arguments this page gives ([operator.md, Argument style](operator.md#argument-style)). | Closed |
| **Q4** | **Closed (E0.04-T05-S04, 2026-11-18; D35; A-26, B-41): the holder, and the launcher that creates it, MUST run with the user's logon environment, never with the keeper's**, and a variable set only for the keeper MUST NOT reach the holder or its ProxyCommand ([Streams and environment](#streams-and-environment)). The prototype meets it: its launcher is created by WMI. | Closed |
| **Q5** | **Closed (E0.04-T05-S04, 2026-11-18; D35; A-07, B-37, A-26): the launch request, claim and result files are part of contract v0.** Every start MUST go through the handshake with them; which program the launcher is, and how it is told the request's path, are the build's ([Starting a holder](#starting-a-holder)). Whether a compiled keeper could break away from the task's job directly is still unobserved, and a later contract MAY drop the files once a run on the laptop shows another mechanism meets the start's guarantees. | Closed |
| **Q6** | **Closed (E0.04-T05-S04, 2026-11-18; D35; A-09, B-38): the pass logs `lost lease=<id> alias=<alias> pid=<pid>` for the tracked holder**, a new action in the grammar ([Log lines](#log-lines)), whether or not a lease is ready, then the keeper's `grace` or `backoff` line ([Release grace](#release-grace)). When the record names another holder that is trusted, the table's earlier rows win: the pass keeps it and the keeper adopts it with no grace, since nothing is started, or the pass stops it and the grace follows the stop ([The order of a pass](#the-order-of-a-pass)). | Closed |
| **Q7** | **Later, not blocking:** **Should `board-holder.log` be rotated?** It grows without bound: about 90 KB a day with an orphaned keeper, and a line per pass (about 2,900 a day at the default interval) otherwise. | This page states the rule to build, that it is never rotated ([Log lines](#log-lines)), and nothing reads it but people and checks. Later: the architect |
| **Q8** | **Closed by D37 (architect, 2026-11-18).** ~~Does the rewrite need a separate task launcher?~~ Yes: `agentspace-keeper-task.exe`, a program with no console that ships in the install folder. The keeper stays a console program, because a person and the checks run it from a shell, and the task runs the launcher so that no console window opens ([The task's launcher](#the-tasks-launcher)). Whether End also ends the keeper is not required, and [Stopping and starting the keeper](#stopping-and-starting-the-keeper) works either way. | Closed |
| **Q9** | **Closed (E0.04-T03-S02).** ~~How does a check make a stub holder exit inside the window between a keeper's look and its pass, without a fixed sleep?~~ The check holds `board-holder.lock`, waits for the keeper's `skipped ... reason=locked` line, which shows a pass waiting on the lock, stops the stub while that pass waits, and then releases the lock. The keeper logs nothing between its look and its lock wait, so the stop is one bounded wait after that line, 6 seconds, in the middle of a window that is nominally 5 seconds from each edge and nearer 3 under load, which the retry covers. An attempt that the log shows missed the window is not a result, and is run again, up to 3 times ([docs/conformance.md](conformance.md#the-files-that-are-expected-to-fail)) | E0.04-T03-S02 |
| **Q10** | **Closed by D37 (architect, 2026-11-18).** ~~What MUST the installer do when given both `-DryRun` and `-Uninstall`?~~ It refuses them as a usage error, changing nothing. Its usage errors are its own: two lines on stderr and exit 2 ([The installer](#the-installer)). | Closed |
| **Q11** | **Later, not blocking:** **Should a keeper that starts with a record whose holder is already gone wait the grace?** [Release grace](#release-grace) says a keeper that has had no holder, such as one that starts with no holder recorded, starts its first holder at once. With a stale record, the holder may have died just before the keeper started, as when both died together, and its session may still hold the forwards. Today it starts at once. | This page states the rule to build, that it starts at once ([A pass that is killed](#a-pass-that-is-killed)). The cost of being wrong is one holder that fails on `ExitOnForwardFailure`, which the backoff then spaces out. Later: the architect |
| **Q12** | **Later, not blocking:** **Should the installer's refusal be more than a partial guard?** It matches only this checkout's script path, compared with case, and finds no keeper when the process list cannot be read. A keeper it misses holds `board-holder-keeper.lock`, so the new task's keeper exits on it rather than running beside it, and the board stays held; but a missed keeper launched by the old task also holds the launcher exe, and the build then fails. A rewrite could ask the keeper lock instead of the process list. | A keeper the refusal misses still cannot run beside another, because of `board-holder-keeper.lock` ([Locks](#locks)), and the worst case is a failed install that leaves the old task in place. How the rewrite's installer finds a running keeper is stated with the installer ([The installer](#the-installer)): by `board-holder-keeper.lock`, not by the process list, which leaves this question to the prototype's guard alone. Later: the architect |
| **Q13** | **Later, not blocking:** **What MUST be done about a holder, and launch files, left by a pass that was killed mid-start?** Nothing removes the files today, so they collect in the state folder; removing one that a live pass still uses would break its handshake, so an age bound would be needed. A leftover `.result.json` names the holder's PID, creation time and command line: should the next pass check it as it checks a record, and adopt or stop the holder? Today such a holder, like one whose record was dropped ([Trusting the record](#trusting-the-record)), is never found again, keeps its host up and makes every start fail. | This page states the rule to build, that nothing removes or reads the leftovers ([A pass that is killed](#a-pass-that-is-killed)), and only a killed pass leaves them. Recovering such a holder is an addition no other behavior waits on. Later: the architect; [state.md Q4](state.md#open-questions) for the files |
| **Q14** | **Later, not blocking:** **Should a real install keep a task that was disabled by hand disabled?** It registers with Task Scheduler's defaults, so it enables the task again and starts it, though disabling the task is how [Stopping and starting the keeper](#stopping-and-starting-the-keeper) keeps the keeper stopped. This follows from the defaults and has not been observed. | This page states the rule to build, Task Scheduler's defaults, and says a later install enables the task again ([Stopping and starting the keeper](#stopping-and-starting-the-keeper)). An install is a step taken on purpose, with Terry's yes. Later: the architect; a run on the laptop |
| **Q15** | **Closed (E0.04-T05-S04, 2026-11-18; D35; A-25, B-39): each create call is bounded at 10 seconds.** A call that reaches the bound is abandoned and counts as a call that threw, with the error `The call did not return within 10 seconds.`: it is tried again up to 3 tries in all, 2 seconds apart, and then the request is withdrawn as after any failed create, since the call may still make a launcher ([The handshake](#the-handshake)). Three bounded tries take at most 34 seconds, so the withdrawal comes within 35 seconds of the request whether the create succeeded or failed, and a start holds its pass for about 95 seconds at most. The line a pass logs for it is the start's `failed` line, with the reason `The holder could not be started: Win32_Process.Create could not be called: The call did not return within 10 seconds.` and what became of the request after it. The prototype sets no bound ([Requirements the prototype does not meet yet](#requirements-the-prototype-does-not-meet-yet)). | Closed |
| **Q16** | **Later, not blocking:** **Should a record whose process runs but cannot be opened to query it be kept, rather than removed?** Today it is removed and the process left running, which orphans a live holder; a stop in the same case keeps the record. | This page states the rule to build, that it is removed and the process left alone ([Trusting the record](#trusting-the-record)). The holder's own user can always open it, so the case needs a holder started with other rights. Later: the architect; a run on the laptop |
| **Q17** | **Closed (E0.04-T05-S04, 2026-11-18; D35; B-40, A-25).** The launcher's deadline is a UTC time. Every other duration is measured on one clock that local time never moves, the UTC clock or a monotonic one, which SHOULD count the time the laptop sleeps. A wait that spans a sleep MAY end at once on waking or run on, a step of the UTC clock MAY end one measured on it early or late, and a check MUST NOT depend on either ([Times](#times)). | Closed |
| **Q18** | **Later, not blocking:** **What does logoff do to the keeper and to a holder created outside the keeper's job?** Both run as the user in the user's session, so logoff would end them; the host's session then waits out sshd's bound. Unobserved. | Nothing on this page depends on it: the next logon's trigger starts a keeper, which finds the record untrusted if the holder is gone and starts one ([The installed task](#the-installed-task)). Later: a run on the laptop |
| **Q19** | **Closed for v0.07 by E0.07-T01-S04 (#0144; D44, D46).** ~~Where does a keeper get the release grace for a host other than today's box?~~ Every host is made from the one template and gets `box/system`, and with it the box's sshd keepalive settings, from `sync` (D44, D46), so the box's grace is every host's, and `-ReleaseGraceSeconds` sets one grace for all ([Release grace](#release-grace)). A host of another platform (D4) or with other keepalive settings would need a grace of its own, which the lease or its driver would have to give; nothing in v0.07 makes one. | Closed for v0.07. Later, with a host of other settings: the architect |
| **Q20** | **Later, not blocking:** **Does a holder's ProxyCommand end when the holder ends by itself?** A stop ends the holder's tree; a holder that dies or is killed by something else leaves its children untraceable by parent, and the keeper never looks for them. **Shown:** on Linux, and with OpenSSH for Windows 9.5p2, ssh ends its direct child when it ends itself, and a child of that one that never reads its input keeps running (D189, H5; what a holder that ends at its connect limit leaves is left there, D191). | This page states the rule to build, that the keeper never looks for them ([Stopping a holder](#stopping-a-holder)), and what the ProxyCommand does is [operator.md](operator.md#the-proxycommand)'s. Later: a run on the laptop |
| **Q21** | **Later, not blocking:** **Should `-Uninstall` wait for the launcher to exit before it deletes the exe?** It can fail on a launcher still exiting ([The installer](#the-installer)). Unobserved. | The installer's `-Uninstall` is stated as it is, and running it again removes the exe. Whether a compiled keeper keeps a launcher at all goes with the installer ([Q8](#open-questions)); where it keeps none, this concerns only a launcher that a prototype install left behind. Later: the architect; a run on the laptop |
| **Q22** | **OBE, overcome by D48's ready-host ruling (architect, 2026-11-20, for v0.07-T01).** ~~Should the box leave out a ready lease of another project whose host is not `ready`?~~ The case needed a host whose record leaves `ready` while one of its leases is ready, and D48 now says a provisioning run never takes a `ready` host out of `ready`, and nothing in agentspace moves a record out of `ready` or removes one ([state.md, Its states](state.md#its-states)). A lease is made `ready` only on a host that is `ready`, so only a person's edit or removal of `hosts.json` can put such a lease on the box, and the keeper's stop of that host's holder is a safeguard for that edit ([The order of a pass](#the-order-of-a-pass)). [Which host a lease is on](#which-host-a-lease-is-on) follows D55's last row exactly, as the ProxyCommand does. | OBE: D48 |
| **Q23** | **Later, not blocking:** **Should a keeper pass sooner, while every host it knows is in a hold-off, so that a lease newly ready on another host gets its first holder at once?** [The keeper's wait](#the-keepers-wait) waits until the first hold-off ends, at most the grace or `-BackoffMaxSeconds`, as v0.06's keeper did for any lease while the box waited out a grace or a backoff (architect, 2026-11-20, for v0.07-T01). | Passing at `-IntervalSeconds` through a hold-off would add passes, and lines, that v0.06's keeper never made with one host, which the card's done-when keeps as it was. The delay is bounded, and comes only while every host of the keeper's last pass is in a hold-off. **A candidate that keeps that parity, from the review:** during a wait in which every one of the keeper's hosts is in a hold-off, the keeper re-reads `leases.json` and `hosts.json` every `-IntervalSeconds`, without a lock and logging nothing, and ends the wait early only for a ready lease on a host that was not in its last pass. Later: the architect |
