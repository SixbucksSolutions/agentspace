# The conformance suite: what it is, how the prototype's checks sort, and what is left

RFC 2119 keywords in this page; the capitals are load-bearing.

**This page sorts every PowerShell check in `scripts/` by D34's rule, says how a conformance
check is run against any build, and lists what no check covers yet.** Story E0.04-T02-S04 (#0079)
wrote it from a read of the suites. **The sorting was done by reading, so every count, duration
and estimate below is an estimate from reading, not a measurement.** A count of checks is
approximate, and a loop counts as each of its iterations. Only the four suites that use throwaway
folders alone were then run, to show the header lines broke nothing, and all passed on 2026-11-18:
`test-schemas.ps1`, `test-lease-cli.ps1` (260 checks), `test-push-localswim.ps1` (187) and
`test-board-holder.ps1` (221, about 7 minutes). The six that write the real
`%USERPROFILE%\.agentspace` were parsed, never run.

**The prototype was removed from the repository by E0.06-T06-S01 (#0135), 2026-11-20** (decisions
[D41](decisions.md#d41-v006-cuts-over-on-the-laptop-with-no-lease-ready-and-terrys-yes-for-each-change-to-his-configuration)
step 8 and [D42](decisions.md#d42-v006-builds-the-operator-and-the-keeper-as-crates-around-two-pinned-boundaries-in-six-turns)).
The rest of this page was written while it existed, and **it is kept as history where it describes
the prototype, never as an instruction to run it**:
- **The checks in `scripts/` that the sorting below describes no longer exist**, and neither do
  `bin\agentspace.cmd`, `conformance/prototype/` (the default shims and their defaults file) and
  `conformance/lease-cli/test-interop.ps1`. What stays in `scripts/` is the architect's process tools
  and `scripts/check-forward-release.ps1` ([The live-box check](#the-live-box-check)).
- **The variables' defaults are now the install folder's programs**, named by `conformance/defaults.ps1`
  ([Naming the program under test](#naming-the-program-under-test)), and there are four variables,
  not five: `AGENTSPACE_PEER_CMD` retired with `test-interop.ps1` ([Interop retired](#interop-retired)).
- **Every `test-unmet-*` file and every "Requirements the prototype does not meet yet" row below is
  now an ordinary check that the Rust programs pass** (they did, in
  [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)). The words "expected to fail against the
  prototype" are what was true when each file was written. A `FAIL` in any of them is now a defect in
  the build or in the check, never an expected result.

## Contents

- [The rule](#the-rule)
- [Naming the program under test](#naming-the-program-under-test)
- [What a conformance run needs](#what-a-conformance-run-needs)
- [What the specs require of the suite](#what-the-specs-require-of-the-suite)
- [Running the suite](#running-the-suite)
- [The sorting](#the-sorting): [the summary](#the-summary), then
  [the lease CLI](#the-lease-cli-suites), [the operator and the token push](#the-operator-and-the-token-push),
  [the keeper](#the-keeper-suite), [the schemas](#the-schemas-check),
  [the idle check's test](#the-idle-checks-test) and
  [the live-box check](#the-live-box-check)
- [The header line in each script](#the-header-line-in-each-script)
- [Which spec section each check would enforce](#which-spec-section-each-check-would-enforce)
- [The files that are expected to fail](#the-files-that-are-expected-to-fail)
- [The gaps](#the-gaps)
- [Coverage of the operator and the keeper](#coverage-of-the-operator-and-the-keeper)
- [The remaining work](#the-remaining-work)
- [Open questions](#open-questions)

## The rule

**D34 ([docs/decisions.md](decisions.md#d34-v004s-spec-package-one-reference-per-interface-and-a-conformance-suite-kept-apart-from-the-prototype))
decides what a conformance check is and what prototype code is, and this page does not restate
it.** In one line each: a check that drives the product only as a separate process, through what
the specs document, with stubs only for programs outside agentspace, is conformance, and the
rewrite MAY read and run it. A check that loads the prototype's code, by dot-sourcing a script,
calling its functions or reading its internal files, is prototype code, and the rewrite MUST NOT
read it (D20).

**Four classes are used below, and the first two are D34's:**

| Class | Means | The rewrite MAY read it |
|---|---|---|
| Conformance | Meets D34's rule as it stands, and lives in `conformance/` | Yes |
| Prototype code | Loads the prototype's code, or reads its internal files, or names the prototype's own layout | No |
| Conformance in method, not yet movable | Drives a separate process through documented interfaces, but cannot be moved as it is (see its reason) | Only once it is rewritten and moved to `conformance/` |
| Neither | Drives no program under test, so there is nothing to name in a variable | Only once it is moved to `conformance/`, if it is moved |

**A row marked "Prototype code (its checks are conformance in method once rewritten)" is prototype
code as it stands, so the rewrite MUST NOT read it; what it checks could be rewritten as a
conformance check, by running the program under test instead.**

**E0.04-T02-S04 moved no check. E0.04-T03-S01 (#0084) moved the first: `conformance/lease-cli/`
holds the harness and the checks of the lease CLI's help, usage errors, values, `create`, `get` and
`list` ([Running the suite](#running-the-suite)). E0.04-T03-S02 (#0085) moved the operator's alias
refusals and the ProxyCommand's argument refusals to `conformance/operator/`, moved the keeper and
schemas checks, and wrote the checks of requirements the prototype does not meet, in
`test-unmet-*` files ([The operator and the token push](#the-operator-and-the-token-push),
[The files that are expected to fail](#the-files-that-are-expected-to-fail)).** Until a check is
moved, it is in `scripts/`, and the rewrite MUST NOT read it, whatever its class: the rewrite's
reviewers work from an export of `docs/`, `schemas/` and `conformance/` only (D34). **The export
MUST leave out every "Findings from ..." block in `docs/decisions.md`, `docs/runs/`, the handoffs
and `docs/how-it-was-built.md`** (the architect, 2026-11-18; D34). A guess is a gap to report, never
filled from findings. A check moves only by being rewritten as the first kind, never by copying
code that loads the prototype.

## Naming the program under test

**A conformance check names the program it tests through one environment variable per program,
so the same check runs against the prototype and against the rewrite (D34).** The variables
below are **pinned** (the architect, 2026-11-18; a fifth, `AGENTSPACE_PEER_CMD`, was added by D38,
2026-11-19, and retired by E0.06-T06-S01, 2026-11-20: [Interop retired](#interop-retired)).
The harness reads `AGENTSPACE_CMD` and `AGENTSPACE_OPERATOR_CMD` (E0.04-T03-S01, #0084); the checks
of E0.04-T03-S02 (#0085) read the operator's and ProxyCommand's by `Get-ConformanceProgram` too.
**A variable that is unset or empty takes its default from `conformance/defaults.ps1`, and from
nowhere else**; a variable that is set always wins. **Every default is the full path of one program
in the install folder, `%USERPROFILE%\.agentspace\bin`** ([operator.md, Programs and install layout](operator.md#programs-and-install-layout);
D37), so a run with no variable set tests the programs that are installed. (Until E0.06-T06-S01,
2026-11-20, the defaults named the prototype's entry points and shims, in `conformance/prototype/`.)

| Variable | Names | Default, as `conformance/defaults.ps1` gives it |
|---|---|---|
| `AGENTSPACE_CMD` | The lease CLI, run as `& $env:AGENTSPACE_CMD lease ...` with its arguments unchanged | `agentspace.exe` in the install folder |
| `AGENTSPACE_OPERATOR_CMD` | The operator (`deploy`, `up`, `sync`, `ca`, `down`, `status`, `grow`) | `agentspace-operator.exe` in the install folder |
| `AGENTSPACE_KEEPER_CMD` | The keeper | `agentspace-keeper.exe` in the install folder |
| `AGENTSPACE_SSH_PROXY_CMD` | The ProxyCommand program | `agentspace-ssh-proxy.exe` in the install folder |

**The install folder is found from the real profile folder, never from `USERPROFILE`.** The harness
points `USERPROFILE` (and `HOME`, `LOCALAPPDATA` and `APPDATA`) at a throwaway home for every program
it starts, and a suite MAY already have done so in its own process before a default is read.
`conformance/defaults.ps1` therefore asks Windows for the account's profile folder
(`[Environment]::GetFolderPath('UserProfile')`), which does not read the variable, so a default is
the same whichever order a check calls things in. **That file MUST NOT read the variable, and MUST
read, list and hash nothing in the install folder:** it builds four paths. The only way a check
touches an installed program is by running it, inside the throwaway home, as AGENTS.md's "Terry's
real files in a review" allows.

**Why four and not one.** The story card asked for `AGENTSPACE_CMD` for the lease CLI and the
operator. They are separate programs, and the keeper and the ProxyCommand are two more, so each
needs a name.

**Each variable names a program that runs its role with the command line its spec gives**
(architect, 2026-11-18): `AGENTSPACE_CMD` with [lease-api.md](lease-api.md#command-lines)'s,
`AGENTSPACE_OPERATOR_CMD` with [operator.md](operator.md#command-line)'s, `AGENTSPACE_KEEPER_CMD`
with [keeper.md](keeper.md#command-line)'s, and `AGENTSPACE_SSH_PROXY_CMD` with
[operator.md](operator.md#the-proxycommand)'s. A check starts the program a variable names with
exactly those arguments, and adds none of its own. The variable holds a program's path and no
arguments.
- **A rewrite that ships one binary sets each variable to a program that selects the role**, such
  as a small wrapper per role that runs the binary with an argument naming the role and then the
  check's arguments unchanged. It MUST NOT set two variables of different roles to one program that
  cannot tell them apart, because the four command lines collide: with no argument the lease CLI
  MUST fail with a usage error, the keeper MUST run one pass, and the ProxyCommand MUST run `up` and
  its tunnel; and one word is an unknown command to the lease CLI and an alias to the ProxyCommand.
- **A rewrite's variables name its installed programs** ([operator.md, Programs and install layout](operator.md#programs-and-install-layout);
  D37): each is the full path of one program in the install folder, such as
  `agentspace-ssh-proxy.exe` for `AGENTSPACE_SSH_PROXY_CMD`. A check never names the file itself (only `conformance/defaults.ps1` does).
- **The names MUST NOT be `AGENTSPACE_PROXY_COMMAND`.** That variable already means something
  else: it is the command string that `create` writes into a lease's alias
  ([docs/lease-api.md](lease-api.md#environment)). `AGENTSPACE_SSH_PROXY_CMD` is a different
  variable, read by a check to find a program, and it MUST NOT be confused with it.
- **The conformance variables are read by checks, never by a program under test.** So
  [docs/lease-api.md](lease-api.md#environment)'s rule, that no other environment variable
  changes the contract's behavior, is unaffected.
- **The only file in `conformance/` that names a program's file is `conformance/defaults.ps1`.** A
  check and the harness never do. (Until E0.06-T06-S01, 2026-11-20, the only files that named the
  prototype were its default shims and their defaults file, in `conformance/prototype/`.)
- **The token push has no program of its own,** because it is a part of the operator's `up` and
  `sync`, so it has no variable. [The gaps](#the-gaps) say what it needs instead.

## What a conformance run needs

**RFC 2119 keywords again: these bind every conformance check.**

- **Stubs MUST stand only for programs outside agentspace** (`ssh`, `aws`), as D34 says. A stub
  of one of agentspace's own programs is prototype code in disguise. The keeper suite's `ssh`
  stub, `conformance/keeper/ssh-stub.cmd`, is the model: it prints one line, runs for about 20
  minutes unless stopped, and connects nowhere. (Until 2026-11-19 this named the prototype's stub,
  `scripts\test-board-holder-stub.cmd`, which is outside a clean-room export; architect, for
  v0.06, gap FB-26.)
  - **A stub MUST NOT receive the real token** ([docs/operator.md](operator.md#secrecy)).
- **A check MUST work in throwaway folders only.** Each folder is made under `%TEMP%` and removed
  when the check ends, in a `finally`.
- **A check MUST NOT read or write Terry's real `~/.ssh`, `%USERPROFILE%\.agentspace`, or keeper
  task.** It MUST NOT hash or list them as a proof either, since that reads them,
  and the proof is moot once they are out of reach. The check keeps the real ones out of reach
  instead:
  - **The state and ssh folders** are named through `AGENTSPACE_STATE_DIR` and
    `AGENTSPACE_SSH_DIR` ([docs/lease-api.md](lease-api.md#environment)).
  - **The lease's key, certificate and the CA** have no folder override
    ([docs/state.md](state.md#what-moves-which-files)), so a check that places a
    ready lease sets `USERPROFILE` to a throwaway folder and makes a throwaway CA there with the
    operator's `ca` command ([docs/operator.md](operator.md#ca)). `USERPROFILE` is a documented,
    read variable ([docs/operator.md](operator.md#environment-variables)). **The harness does this
    for every lease CLI check, and the throwaway CA works** ([Running the suite](#running-the-suite),
    [open question 3](#open-questions)).
  - **`ca` MUST NOT be run elevated** (D17; [docs/operator.md](operator.md#ca)).
- **A check of the keeper MUST wait on what it checks and never on a fixed sleep (#0066).** It
  polls the log line, the file or the process it expects, with a deadline. Reading found three
  fixed sleeps (5 seconds in the log-held case, 3 in the default-grace case, 2 in the
  holder-after-a-stop case). A moved suite SHOULD replace each with a wait on the condition it
  stands for, with a deadline. **Done for the Rust build's run (E0.06-T04-S01):** none of the three
  remains, and the "Watch locked" case waits on its log line and on the process's exit
  ([The keeper suite](#the-keeper-suite)).
- **The keeper suite MUST NOT run under a timeout shorter than its run.** It takes about 7
  minutes (Terry's figure), and longer with `-SelfCheck`. The 95-second default-grace case and the
  240-second `-Watch` waits dominate.
- **A run MUST make a failing program fail.** Pointed at a program that prints nothing and exits
  0, every process check fails check by check, and none passes vacuously. That proves the variable
  is read. The one check with no program, [the schemas check](#the-schemas-check), is exempt.
- **A run MAY skip a check whose setup it cannot make (such as a throwaway CA). It MUST report
  each as SKIPPED, with the reason, and a run with any skip is incomplete, never passed.**
- **The platform is a parameter, not an assumption** (D4). A check MUST NOT assume a Linux host,
  except where it describes today's box.

## What the specs require of the suite

**Three requirements in the specs say what the conformance suite MUST do. Where a conformance
check meets one, its bullet says so.**

- **The lease CLI's times** ([docs/lease-api.md](lease-api.md#times), #0029 point 7). The suite
  MUST check a certificate's validity and `expires_at` against its own clock, and MUST run at
  least once with the caller's time zone set to one other than UTC. A grep of the lease suites
  finds none that sets a zone. The driver suite compares against its own clock within a window
  of 15 seconds, and the renew suite against its own start time.
  - **Met in part by E0.04-T03-S01 (#0084):** `conformance/lease-cli/test-create-get.ps1` checks a
    ready `create`'s `created_at`, its `expires_at` minus the TTL, and the certificate's
    valid-before against the check's own clock and against each other. **It cannot set a zone for
    the program**: Windows has no environment variable for it, so the run uses the laptop's zone,
    and a run on a machine set to UTC does not meet the second half ([Running the suite](#running-the-suite)).
  - **Met for a certificate's validity** by `conformance/lease-cli/test-lease-certificate.ps1`
    (E0.04-T03-S03). It compares valid-before with `expires_at`, and the issue time with its own
    clock (to the second, within the `create` call), after converting `ssh-keygen -L`'s local time
    to UTC. It reports SKIPPED when the machine is set to UTC, because a process's zone cannot be
    set on Windows, so a run on a UTC machine is incomplete. A run on a laptop set to another
    zone passes.
  - **Who makes the run outside UTC, and how (A-28, B-52; E0.04-T05-S05).** No spec defines a
    time-zone setting that a check can give the lease CLI: Windows has no environment variable
    for a process's zone, and [lease-api.md](lease-api.md#times) defines none, so a check cannot
    make a program run in another zone on a machine that is set to UTC. The only way is the
    machine's own zone, so **the run's requirement is a machine whose Windows time zone is not
    UTC**, and a run on a UTC machine is incomplete, never passed (exit 2, with the SKIPPED
    results named under [Running the suite](#running-the-suite)).
    - **The agent or person who runs the suite for a build MUST make that run**, and it is the run
      that a build's claim to conform rests on. The dev lead who finishes a build runs the suite on
      the Windows laptop, whose zone is its user's own, and a run there at a UTC offset of 0 is
      incomplete like any other; a dev lead that works on a lease, which cannot run the suite,
      leaves the run to the architect. The architect
      SHOULD repeat the run on the laptop when it accepts the build. A runner on a UTC machine, such
      as a build server, MAY run the suite, and MUST report that the run is incomplete.
    - **The suite MUST NOT change the machine's zone**, because that is a system setting. A person
      who wants a complete run on a UTC machine sets the zone themselves, runs the suite and sets
      it back.
    - **The token push's zone is another matter.** [operator.md](operator.md#the-test-seam)
      defines `AGENTSPACE_TIMEZONE` for the push, and `test-unmet-push.ps1` uses it. It changes
      nothing in the lease CLI, so it does not meet this requirement.
- **The `usage` error's `field`** ([docs/lease-api.md](lease-api.md#schemas)). The error schema
  cannot say which `usage` errors carry `field`, so a conformance check MUST test that rule. The
  first half of `scripts\test-lease-cli.ps1` compares the code and `field` of each error run, so
  most of it is in place.
  - **Met by E0.04-T03-S01 (#0084):** `conformance/lease-cli/test-usage-errors.ps1` runs each of the
    five cases of contract v0 that the spec names, in every command that has one, and about 30 usage
    errors that MUST carry no `field`.
  - **From contract v1 there are six cases** (lease-api.md, [Changes from
    v0](lease-api.md#changes-from-v0); D81): the sixth is `--plan` with `--size`, whose `field` is `plan`.
    **It is in `conformance/lease-cli/test-plan-errors.ps1`, with its ranking among the other usage
    errors** (E0.10-T04-S01, #0221), and not in `test-usage-errors.ps1`, whose header says "exactly six
    cases MUST" and where the five of v0 stay. The file still runs the other 30 or so usage errors that
    MUST carry none.
- **Concurrent processes** ([docs/lease-api.md](lease-api.md#concurrency-and-atomicity)). The spec
  requires commands to be safe under concurrent processes
  ([docs/state.md](state.md#concurrency)), so a race check through the CLI is a conformance check,
  and the suite MUST contain one. The prototype's one race check is in-process, so it is not.
  - **Met by `conformance/lease-cli/test-lease-concurrency.ps1`** (E0.04-T03-S03), as the two
    sections cited above ask. Rounds A to E start several lease CLI processes at one instant (a
    barrier releases them together) and read the state file after they end, for `create`s, `renew`s
    and both together. Round G holds the lease state lock itself, starts `create`s, `renew`s and a
    `release`, waits until every process is running and none has finished, and lets go. A process seen
    running is not proved to be blocked on the lock, so this makes it likely, not certain, that
    they all reach it at about the same moment. Round F holds the lock and checks that `get` and `list` do not wait
    and that a `create`, a `renew` and a `release` each fail with `internal` and say to try again.
    After every round the check reads the state file and tests what those two sections require of
    it: that it validates, that each lease a `create` printed is in it exactly once and nothing else
    is, and that each renew's record, certificate and printed expiry agree. Rounds B to E and G also
    need a command to wait for the lock for up to 30 seconds, which
    [lease-api.md](lease-api.md#concurrency-and-atomicity) requires (architect ruling, 2026-11-18),
    so a build that gives up sooner fails them.
  - **A pass is evidence, not proof.** A build that checks the lock and lets go of it before it
    writes can pass rounds A to E whenever its processes happen not to collide, and round G narrows
    that gap without closing it: a race that needs one interleaving can pass any number of runs.
    **An earlier version of the check (rounds A to F, without G) was shown to fail** against a scratch
    copy of the prototype with its lock opened shared, which loses updates in round A's first round and
    in rounds B, C and E. Round G was added after review, and has not been shown to fail against such
    a copy. Against a program that prints nothing it fails, because its processes end while the check
    still holds the lock.

### SHOULDs not checked

**A conformance check enforces MUSTs only** (the architect, 2026-11-18). A SHOULD is never a PASS
or a FAIL, because a conforming build MAY choose otherwise for a good reason. These are SHOULDs the
specs make and no check enforces:
- **The certificate's valid-after time, 5 minutes before its issue time** ([state.md, The
  certificate](state.md#the-certificate); D24, #0029 point 1). The certificate check holds only to
  "not later than the issue time, and not an hour or more before it", which a build of either choice
  meets.
- **The wording of a message** ([lease-api.md, Messages](lease-api.md#messages)): a build MAY word
  its messages differently where the spec does not say MUST. A check looks for what a MUST asks a
  message to say (that a failed lock wait says to try again) and for nothing more. **From v0.09 two
  messages are byte for byte by the EC2 driver's own rule**, not the contract's: `unsupported_size`'s
  and D66's `no_capacity` message for a host serving smaller leases ([lease-api.md,
  Fields](lease-api.md#fields); [driver.md, What it supports](driver.md#what-it-supports); pin P8).
  Z2 and Z4 check them byte for byte, as the driver's rule.
- **The alias file's comment** ([state.md, The alias file](state.md#the-alias-file)): it SHOULD say
  that agentspace wrote the file and that it MUST NOT be edited. A check requires one comment after
  a semicolon, and no words.
- **The order of a renew's steps** ([state.md, Renewal](state.md#renewal)): the rewrite SHOULD follow
  it. A check sees only what a renew leaves, and what a failed one leaves.

### Cases that run only when asked for

**`up`'s 15-minute deadline is a MUST, checked by a case that waits the real 15 minutes, which a
run reaches only by asking for it** (architect, 2026-11-19, for E0.06-T04-S02). operator.md fixes
the deadline and the test seam has no variable that shortens it, and none is added: the deadline's
logic is shown by the operator's own tests with a fake clock, so from outside the check needs only
to see the message.
- **`conformance/operator/test-unmet-start-paths.ps1` does not run or report the case by
  default**, so a default run's results and its exit code are those of the other cases alone. It
  prints one line that is not a result, `Not run: the 15-minute deadline case; run it with -Case
  deadline.`, and runs it with `-Case deadline`, under a limit of its own of 17 minutes so it can
  never hang. **A wildcard that would select it, such as `d*`, neither runs nor reports it and prints
  the same line.** The case checks that the deadline falls from 14.5 to 16.5 minutes (990 seconds at
  most) after the start of the wait. (Changed by the architect the same evening: this first said the case is reported
  `SKIPPED` by default, which made every default run exit 2, "incomplete, never passed", above.)
- **`conformance/operator/test-unmet-sync-patch-wait.ps1` holds two more such cases, each waiting
  the real 30 minutes** (E0.08-T04-S01, #0182; D61, pin P13): the patch wait's deadline for
  `sync`, and the same for a provisioning run. No seam variable shortens the 30-minute bound, so
  the file shows its message and time only when asked, as `up`'s 15-minute deadline is.
  - **`-Case deadline` runs `sync`'s**, under a limit of its own of 34 minutes so it can never
    hang. **`-Case deadline-provision` runs the provisioning run's**, under a limit of 35 minutes.
    Each name MUST be given exactly, in any letter case, and each takes about 32 minutes.
  - **With any other `-Case` that would select either, the default `*` and a wildcard such as `d*`
    included, the file neither runs nor reports it**, and prints for each one `Not run: the
    30-minute deadline case; run it with -Case deadline.` or `Not run: the 30-minute provisioning
    deadline case; run it with -Case deadline-provision.` A default run's results and exit code are
    those of the other cases alone.
  - **Both of the file's on-request cases, `deadline` and `deadline-provision`, check that the deadline falls
    from 29 to 32 minutes after the start of the run**: the spec's 30 minutes run from the start of the wait, which begins seconds after the
    run's start, and the stand-ins' own time over several hundred checks adds to it. Each of the two
    cases uses a lean `aws` stand-in of its own, so that the stand-in's own time does not grow
    over 30 minutes into delays the timing would include.
  - **A runner that starts either case MUST go through a wrapper script** that writes the
    command's streams to files and its exit code and end time last (architect, 2026-11-22, for
    v0.08-T04; [architect.md, Live checks on Terry's laptop and the
    box](architect.md#live-checks-on-terrys-laptop-and-the-box)), since a shell tool moves a long
    command into the background and can lose its exit code.
- A release's whole conformance run (E0.06-T04-S01 for v0.06) runs it once with `-Case deadline`
  and records the result beside the rest.

## Running the suite

**RFC 2119 keywords again.** This section is for a person or an agent who runs a conformance check
against a build, the prototype or a rewrite. It was written by E0.04-T03-S01 (#0084), and it holds
for every check in `conformance/lease-cli/`. **It holds as well for the checks in
`conformance/operator/`** (E0.04-T03-S02, #0085), which dot-source the same harness through their
own `helpers.ps1`, and are described under [The operator and the token push](#the-operator-and-the-token-push).

**To run one check:** `pwsh -NoProfile -File conformance/lease-cli/test-<name>.ps1`, from any
folder. It needs PowerShell 7 on a Windows laptop, and MUST NOT run elevated, because the
operator's `ca` refuses to create a CA then ([docs/operator.md](operator.md#ca)). On a host that
is not Windows it prints one `SKIPPED` line and exits 2 (below), but for `test-exit-codes.ps1`,
which is platform-neutral.

| Check | What it enforces | Needs a CA |
|---|---|---|
| `test-help.ps1` | The help block at every level and in odd positions ([lease-api.md](lease-api.md#commands), [Command lines](lease-api.md#command-lines)). From v1.12, one result more: the help of `agentspace lease` gives exit code 1 as an internal error or an expired or missing sign-in. From v1.15 (#0544), one result more: the usage lines and the `--gpu` rows of `agentspace lease create`'s help, byte for byte | No |
| `test-usage-errors.ps1` | Usage errors, their exit code and `field`, and the order they are reported in ([Command lines](lease-api.md#command-lines), [Exit codes and errors](lease-api.md#exit-codes-and-errors)) | No |
| `test-values.ps1` | `invalid_value` and `out_of_range`, their `field`, and the error schema's refusal of a line feed ([Values](lease-api.md#values), [Schemas](lease-api.md#schemas)) | No |
| `test-create-get.ps1` | `create` and `get`: a ready lease, its credential files, TTL, uppercase ID, unsatisfiable, a tolerant command line, a failed write, `not_found`, expiry, the state file ([lease-api.md](lease-api.md#agentspace-lease-create), [state.md](state.md#a-leases-credential)) | For a ready lease |
| `test-list.ps1` | `list`: its order, filters and empty list, with leases made by `create` and given the times and states the state file can hold ([lease-api.md](lease-api.md#agentspace-lease-list)) | For a ready lease |
| `test-lease-cmd-renew-release.ps1` | `renew` and `release`: the new certificate and its window, the record (from v1.05 with `touched_at` as the renew's time), the refusals by state and by value, a failed renew leaving the lease as it was (no key pair, no folder, a record that cannot be written), and what `release` deletes and leaves ([renew](lease-api.md#agentspace-lease-renew), [release](lease-api.md#agentspace-lease-release), [state.md](state.md#renewal)) | Yes. One SKIPPED result, and nothing else is run, when no CA could be made |
| `test-lease-certificate.ps1` | The certificate, the key and the times a ready `create` leaves ([lease-api.md](lease-api.md#the-credential), [Times](lease-api.md#times), [state.md](state.md#the-certificate)), read with `ssh-keygen` | Yes. SKIPPED when no CA could be made, and one result is SKIPPED when the machine's zone is UTC (see below) |
| `test-lease-alias-file.ps1` | The alias file, read with `ssh -G`, and the `Include` line on each shape of config; a ProxyCommand with a CR or LF refused; the default ProxyCommand line as D8 makes it checkable ([state.md](state.md#the-alias-file), [The `Include` line](state.md#the-include-line), [lease-api.md](lease-api.md#environment)) | Yes. SKIPPED when no CA could be made, and one result is SKIPPED when `create` fails under the default transport (see below) |
| `test-lease-driver-outcomes.ps1` | The driver as a caller sees it: unsatisfiable requests, no driver name in any output, a failed alias step ([driver.md](driver.md#unsatisfiable-requests), [lease-api.md](lease-api.md#concurrency-and-atomicity)) | Only for the ready half. The unsatisfiable half runs without one |
| `test-lease-concurrency.ps1` | Concurrent `create`s, `renew`s and `release`s, readers that never wait, the lease state lock and its 30 seconds ([lease-api.md](lease-api.md#concurrency-and-atomicity), [state.md](state.md#the-lease-state-lock)) | Yes. SKIPPED when no CA could be made |
| `test-id-whole-value.ps1` | The lease ID matched as a whole value, for `get`, `renew` and `release`: a trailing dot refused (`<id>.`, `<id>..`, `<id> .`, `<id>.` and a line feed) and changing nothing, a trailing line feed trimmed and the lease found, and `not_found`'s normalized `lease_id` ([Lease ID](lease-api.md#lease-id), [Input tolerance](lease-api.md#input-tolerance)) | For the cases that look at a lease. The refusals and `not_found` need none. SKIPPED for the rest when no CA could be made |
| `test-ca-public-key-words.ps1` | The CA check's two words compared exactly: a first word in another case, a second word with its letters' case swapped and a key type that is not ed25519, a line break (LF, CR, VT, FF or CRLF) between the two words, and a no-break space (U+00A0) before the first word each fail `create` and `renew`, and the same words with another comment, surrounding whitespace, or a tab or two spaces between the two words (each also for `renew`; #0136) are accepted ([state.md, Its checks](state.md#its-checks), check 4, architect, 2026-11-19, as corrected). 37 results | Yes. SKIPPED when no CA could be made |
| `test-relative-folders.ps1` | A relative `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` resolved against the working folder, and the alias file's full paths ([state.md, The home folder](state.md#the-home-folder)). A relative `USERPROFILE` is not given: the harness refuses it | Yes. SKIPPED when no CA could be made |
| `test-home-userprofile.ps1` | The lease CLI's files under `USERPROFILE` when the state and ssh folder variables are unset or empty ([state.md, The home folder](state.md#the-home-folder), [lease-api.md, Environment](lease-api.md#environment)) | Yes. SKIPPED when no CA could be made |
| `test-mask-throws.ps1` | The harness's four isolation refusals (a folder that is not a conformance home, a home that is a junction, a path not under the home, a path through a junction) and the keeper helper's passed-through `PASS`, `FAIL` and `SKIPPED` lines name no user name and no profile path, shown on a planted profile-shaped name run in a child with its own `USERNAME`, `USERPROFILE` and `TEMP`; the leak detector is proven on an unmasked planted line first (#0270, D138 C1; [The shared mask](#the-shared-mask)) | Yes. SKIPPED for the two junction refusals when no junction could be made |
| `test-home-path-refusal.ps1` | The harness refuses a home path that holds a dollar sign or a percent sign, an unexpanded variable in either shell (E1.3-T01-S04, #0369; D141 A13): `Assert-ConformancePath` refuses a path, and a home root, that holds either; `Assert-ConformanceHomeRoot` refuses a root that holds either, and a `TEMP` that holds one; `New-ConformanceHome` refuses a `TEMP` that holds either by its own check, before it makes any folder or starts the operator, shown on planted paths with a marker stand-in; each of the five checks has a case that fails when that check alone is removed; a clean path and a clean root are still accepted; every refusal prints its path through the mask and names no user name, no profile path and no real temp folder (the leak detector is proven on an unmasked planted line first; [The shared mask](#the-shared-mask)) | Yes. No CA is made, so none is SKIPPED |
| `test-home-sweep.ps1` | The owner lock and the sweep (E1.4-T04-S03, #0411, carrying #0403; D147 E3; [The owner lock and the sweep](#the-owner-lock-and-the-sweep)), in a temp folder the check owns, never the process's own, with homes made by the real `New-ConformanceHome` and `Initialize-KeeperRun` in child processes: a home of each form whose owner was stopped from outside is removed by a later sweep; a live run's home is left beside it, counted held; a lock-less folder of the exact form made a second before is left and counted; two folders one character off the form, each with an openable lock, are left and not counted; a home with a junction inside and a name that is a junction are left, counted refused, with what they point at untouched; a removal held partway is counted, never thrown, and finished by a later sweep; and the count line's fixed format; and, in a second temp folder of its own, a home whose owner lock cannot be made, in each of `New-ConformanceHome`, `Initialize-KeeperRun` and `New-WtHome`, prints the fixed `FAIL` line, stops its run, and is removed by that run's own removal, with a sweep after counting nothing; and, in a third temp folder of its own, a home's root whose name already exists as another run's live home, held by its lock, in each of `New-ConformanceHome` and `New-WtHome`, in a child that sets no `$ErrorActionPreference`, leaves that home whole and its lock held, prints the root's own fixed `FAIL` line, throws, and records nothing of the root as made or locked. Its header names each case's one-edit plant, and each plant fails at least the results it names. 30 results | No. The junction cases are SKIPPED when no junction can be made |
| `test-lease-ignores-instance-cache.ps1` | The lease CLI never reads or needs the instance-ID cache: `create`, `get`, `renew` and `release` succeed with a folder, a file that is not JSON and a valid cache at its place ([state.md, The alias file](state.md#the-alias-file)) | Yes. SKIPPED when no CA could be made, and one result is SKIPPED when `create` fails under the default transport with no cache at all with a valid `internal` error (see below); any other failure of that `create` is a FAIL |
| `test-plan-sizes.ps1` | The size `create --plan` picks (E0.10-T04-S01, #0221; D73 to D76): each size's edges at D131's figures, made by E1.0-T03-S02 (#0301) (2 agents at once `s`, 3, 4, 9 and 12 `m`, 13 and 28 `l`, 29 and 32 `xl`, the floor of `m` for 3 or more among them), the same with a platform no backend has, a tie between two busiest turns (the first wins), turns never summed and stories' peaks summed with one dev lead for the turn, the peak counted as the width of the `after` graph and never as a stated number, and a subagent's model and effort changing nothing ([lease-api.md, Plan](lease-api.md#plan), [`create`](lease-api.md#agentspace-lease-create)). Each case that asserts the size a count of agents gets names the plants it fails on ([v1.0-T03-S02's cases and plants](#v10-t03-s02s-cases-and-plants)). 40 results | Yes. SKIPPED when no CA could be made |
| `test-plan-sized-for.ps1` | `sized_for` in every state a lease reaches (`ready`, `pending`, `unsatisfiable` by `no_capacity` and by `unsupported_platform`, `expired`, `released`) and through `create`, `get`, `list`, `renew` and `release`, absent on a lease made without `--plan`, left out and never `null` when the plan has no name or a null one, and no output printing the plan, a story, a subagent, a model or an effort ([lease-api.md, Fields](lease-api.md#fields); D75). 50 results | Yes. SKIPPED when no CA could be made |
| `test-plan-errors.ps1` | `plan_too_large` (32 agents at once fit and 33 do not, by stories, by subagents and by the width of `after`; the busiest turn and not the sum; its only reason, `size` `xl`, `sized_for` through `create`, `get`, `list` and `release`, decided before any driver is asked), `--plan` with `--size` in every order and form, the order the values are checked in (project, platform, profile, plan, size, ttl), and every refusal of a plan with its exact `Plan '<arg>' is not a valid plan: <why>.` and its first fault only: a file too large, missing, a folder, a device, a pipe, locked, `-`, not UTF-8, not JSON, a member named twice, off the schema, a name given twice, an `after` naming no subagent of its story, and a cycle ([lease-api.md, Plan](lease-api.md#plan), [Exit codes and errors](lease-api.md#exit-codes-and-errors); D74, D75, D81). 301 results | No. It removes the throwaway CA first, so that no case can pass because one was there, and has no SKIPPED result |
| `test-v1-compatible.ps1` | D76's promise: every document a command line with no `--plan` prints, in each state (`ready`, `pending`, `expired`, `released`, `unsatisfiable`), each v0 reason (`unsupported_platform`, `unsupported_profile`, `unsupported_size`, `no_capacity`), a list and an error of each code (`usage`, `invalid_value`, `out_of_range`, `not_found`, `invalid_state`, `internal`), validates against `schemas/v0/` as well as against v1's, in at least 80 documents; **from v0.11 v1's schemas are read from `schemas/v1/`**, since the top level of `schemas/` is v2's (E0.11-T04-S01, #0239); with 5 controls: four that pass v1's schema and fail v0's (a lease made with `--plan`, a `plan_too_large` lease, `--plan` with `--size` and a plan file that does not exist, the last two naming the field `plan`), and a fifth, an error that names the field `turn`, which only v2 has, that passes v2's schema (the top level's until v1.2, and `schemas/v2/`'s from contract v3, E1.2-T03-S03, #0352) and fails `schemas/v1/`'s and `schemas/v0/`'s, so that a validator that accepts everything cannot pass and this file's v1 is v1's and never v2's ([lease-api.md, Versioning](lease-api.md#versioning), [Schemas](lease-api.md#schemas); D76, D80, D87). 95 results | For the `ready` cases. SKIPPED for them when no CA could be made |
| `test-board-plan.ps1` | `create --board <id> --epic <ticket>` against the stand-in board and a stand-in credential, never Terry's (E0.11-T04-S01, #0239; D83 to D89), by the seven items of [What the board cases MUST show](#what-the-board-cases-must-show): each refusal of the board read with its error code, its `field` and its message byte for byte (a board or an epic outside its form, an unknown board, an unknown ticket, an archived card, no block, two blocks, a malformed fence, a block never closed, a document `agentspace-plan` refuses, a turn the plan lacks, a board that answers 401, 403, 400, 405, 406, 418, 500 or 503, a bare 404, one that hangs, one that cannot be reached, a body past the 64 MiB bound, and each case of the receipt and of the credential); the requests the stand-in logged, one GET for a good epic; no method but `GET`, with a control that shows the check can see one; the token reaching the stand-in and appearing nowhere else, searched as text and as UTF-16LE on a planted copy first; the three members read and no other; a board lease and the same plan given through `--plan` giving the same size, `sized_for` and TTL; the usage cases of pin P4 refused before any request; and the deep-nesting cases of the architect's pin P5 (a plan nested 64 levels is check 6, one nested 100,000 levels is check 4, from a board and from `--plan`) ([lease-api.md, The board read](lease-api.md#the-board-read), [The plan block](lease-api.md#the-plan-block), [Exit codes and errors](lease-api.md#exit-codes-and-errors)). **245 results** at S01's sent head, `1ef1085`, from [its row in the run record](runs/e0.11-t04-s03.md#the-lease-cli-suite-at-the-final-main) | For its `ready` TTL result only: SKIPPED when no CA could be made. **Every case that needs a token is SKIPPED, and the run is incomplete, never passed, when the DPAPI preflight fails** ([The stand-in credential](#the-stand-in-credential)) |
| `test-plan-turn-ttl.ps1` | `create --turn` and the TTL a plan gives (E0.11-T04-S01, #0239; D83 to D87): the lease sized for the turn `--turn` names and for no other, with `sized_for.turn` and `sized_for.agents`, the busiest turn when none is named, a tie won by the first and the second when named, a turn name matched exactly, a turn no size holds being `plan_too_large` with its own message while another fits, and the whole plan checked; a `--turn` outside its form and a well-formed one that names no turn, each `invalid_value` for `turn`; each TTL rule (`--ttl` wins, else the lease's turn's budget and half again rounded up to the whole minute, else 8 hours), with the TTL of a `ready` lease read as `expires_at` minus `created_at` of its own document; `budget_minutes` that is not an integer from 1 to 960 written as digits alone refused with `invalid_value` for `plan`, and for `epic` from a board; every usage case that carries `field`, thirteen in all; and the same cases again with the plan read from an epic's block on the stand-in, one GET for a good epic ([lease-api.md, Turn](lease-api.md#turn), [TTL](lease-api.md#ttl), [Plan](lease-api.md#plan), [Command lines](lease-api.md#command-lines)). 381 results | For its `ready` TTL results: SKIPPED when no CA could be made. Its board half is SKIPPED when DPAPI does not work under the moved home |
| `test-v2-compatible.ps1` | D87's promise: every document a command line with none of `--board`, `--epic` and `--turn` and no `budget_minutes` prints, a lease in each of 5 states, each of 5 reasons (`plan_too_large` among them), a list and an error of each of 6 codes, validates against v1's schemas in `schemas/v1/` as well as against v2's, and one with no `--plan` against v0's in `schemas/v0/` too; the leases that only v2's inputs make (`--turn`, a plan with `budget_minutes`) validate against v1's schemas as well; controls so that a validator that accepts everything cannot pass (a plan lease and the errors naming the field `plan` pass v2's and v1's and fail v0's, and every error that names `board`, `epic` or `turn` passes v2's error schema and fails v1's and v0's); and a result that every state, reason and code was seen ([lease-api.md, Versioning](lease-api.md#versioning), [Schemas](lease-api.md#schemas); D76, D87). **From contract v3 (E1.2-T03-S03, #0352; D138 R3, as the architect ruled it for #0352) its v2 schemas are read from `schemas/v2/`**, since the top level of `schemas/` is v3's; every document is validated against the top level's (v3's) too, so it shows that v3 keeps v2 for each of its lines, none of which gives `--resident`; and a last control, an error that names the field `resident`, passes the top level's schema and fails `schemas/v2/`'s, `schemas/v1/`'s and `schemas/v0/`'s, so this file's v2 is v2's and never v3's. It starts no board. 153 results | For the `ready` cases. SKIPPED for them when no CA could be made |
| `test-stable-alias-lease-commands.ps1` | A project's stable alias as the lease CLI keeps it (E1.0-T00-S02, #0284; D118): `create` of a `ready` lease writing it, `renew` to a later expiry rewriting it, and `release` of the lease it points at pointing it at another `ready` lease, or removing it when none is left; its name, `agentspace-project.<project>` for `linux/arm64` (the box's is `agentspace-project.swimcoach`) and `agentspace-project.<project>.<os>-<arch>` for another platform, so two platforms of one project have two files; the lease it points at, by the latest `expires_at`, then the newest `created_at`, then the greatest lease ID, a stored `ready` record past its `expires_at` never chosen; its bytes, the lease's alias file with its first line the owner mark and its `Host` line the stable name, and its ProxyCommand still naming the lease's own alias; from #0519 (D194) the new name, `host-<nnn>.<project>.project.agentspace`, before the stable name on that line, `<nnn>` the platform's place in the project list, and the stable name alone for a platform with no place, the number kept from the file when the list cannot be used, and both names read alike by `ssh -G` and each starting the ProxyCommand in one connection by the real ssh client ([E1.13-T01-S09's cases and plants](#e113-t01-s09s-cases-and-plants)); and a failed write (a person's file or a link at its place, a copy refused, a file where the ssh folder or `agentspace.d` has to be) leaving the command's document and exit code as they are, with the one stderr warning ([state.md, A project's stable alias](state.md#a-projects-stable-alias); [lease-api.md, Output](lease-api.md#output)). Each case names the plant it fails on (the plants are kept in `conformance/lease-cli/plants/`), and its checkers are proven on planted values first. It loads the helper `lease-stable-common.ps1`, which `conformance/operator/test-stable-alias-place.ps1` loads too | Yes. One SKIPPED result, and only its checker cases run, when no CA could be made; one result is SKIPPED when no junction could be made in the throwaway home |
| `test-resident.ps1` | A resident lease (E1.2-T03-S03, #0352; D138 R1 to R3, D139 E2; the architect's pins P1 to P7 of 2026-12-05, and D138 R3's ruling for #0352, which replaced P8): the usage errors of `--resident` (a value given, its message saying the switch takes no value, given twice, on another subcommand; with `--plan`, `--board`, `--epic` or a size other than `xs` or `m`, in either order, reported at the later flag, `field` `resident`, the message naming `--resident` first); `create --resident` making a ready lease of size `xs` and TTL 86400, with `--size m`, `--size xs`, `--ttl 90m`, `1m` and `24h`, and `--ttl 25h` refused `out_of_range`; `"resident": true` in the `create`, `get`, `list`, `renew` and `release` documents and in the stored record, and no `resident` member, never `false`, for a plain lease; `renew` and `release` keeping it and adding it to nothing; `xs` on `windows/amd64` `unsatisfiable` with `unsupported_size` and `resident` true; and a record with no member still valid, read, listed and unchanged. Every case names its plant, `rs1` to `rs21`, whose table is the file's header comment | Yes. The ready cases are SKIPPED when no CA could be made |
| `test-gpu.ps1` | A lease that asks for a GPU (E1.15-T01-S01, #0544; D206 G1, G2, G2a, G3): `--gpu l4` and `l40s` in any case, trimmed and lowercased; its usage errors (no value, an empty value, given twice, on another subcommand) and `invalid_value` for another value, never `out_of_range`, each on field `gpu`; `gpu` checked right after `size` and before `ttl`; `--gpu` with `--plan`, `--board` or `--epic` (field `gpu`) and `--resident` with `--gpu` (field `resident`), in either order, each message byte for byte; `unsupported_platform` on any platform but `windows/amd64` and `unsupported_size` at any size but `m`, `l`, `xl` and `2xl`, each with the GPU's own message, both together, the profile's unchanged, and the four GPU sizes refused for neither; and `gpu` right after `size` in the document and the stored record of a `pending`, `ready`, `expired`, `released` and `unsatisfiable` lease, kept by `get`, `list`, `renew`, `touch` and `release`, with no `gpu` member for a line without `--gpu`. From E1.15-T01-S02 (#0545; D206 G5, N3) the ready cases seed a host of the lease's own model, after a full run, and 15 cases give a `create` to a `windows/amd64` host that another live ready lease holds: what waits for a full run, what is `ready` at once and what is refused, each with its state, its reason byte for byte and whether a provisioning run was started. Its plants are `gp1` to `gp6` ([E1.15-T01-S01's cases and plants](#e115-t01-s01s-cases-and-plants), [v1.15-T01-S02's](#v115-t01-s02s-cases-and-plants)). 106 results | For the `pending` and `ready` cases. SKIPPED for them, as 1 result, when no CA could be made, and each held-host case is then SKIPPED on its own |
| `test-lease-touch.ps1` | `agentspace lease touch` and `touched_at` (E1.05-T01-S03, #0432; D153 F7, F11; D156 T10): a ready lease touched, its record's `touched_at` the time of the call and every other member as it was, the other lease of its host unchanged, its document the lease as `get` prints it and holding no `touched_at`; an older `touched_at` replaced; a pending lease touched; `expired`, `released` and `unsatisfiable` each `invalid_state` (exit 4) naming its state and changing nothing; `not_found` (exit 3); renew's usage errors without `--ttl`; `get` and `list` printing no `touched_at`; `release` of a pending lease keeping it and adding none; and with a ready lease made by `create`, `create` writing it as `created_at`, `renew` as its time and `release` keeping it. **From v1.08 its home's `ssh` is the harness's quiet stand-in** ([The harness](#the-harness)), since a touch or renew of a ready Linux lease starts one, and its header names `test-lease-reach.ps1` for what that start is. Each case names its plant, `kt1` to `kt7`, or why it has none ([v1.05-T01-S03's proof-of-life cases and plants](#v105-t01-s03s-proof-of-life-cases-and-plants); [lease-api.md, `touch`](lease-api.md#agentspace-lease-touch)) | For the `create`, `renew` and ready `release` cases. SKIPPED for them when no CA could be made |
| `test-lease-reach.ps1` | What a `touch` and a `renew` of a `ready` lease make of the host (E1.08-T01-S02, #0469; D171 G4, D172 K6, K7; E1.15-T02-S03, #0555; D206 W4a): for a Linux lease, the ssh stand-in started exactly once with exactly `-o BatchMode=yes -o ClearAllForwardings=yes <the lease's host alias> true` by each, `AGENTSPACE_NESTED` and `AGENTSPACE_NO_PROOF` undefined in it though the CLI was given both, and the lease state lock free while it runs (a stand-in that waits for a file, and a touch of another lease that ends in under 20 seconds meanwhile); a stand-in that exits 255, one that cannot be started and one that hangs for the real 90 seconds each giving exactly the one warning line of [Output](lease-api.md#output), exit 0 and the document a quiet run prints, with the hang's own child process, found by process ID and start time together, gone; a `pending` lease starting none; a `windows/amd64` lease's `touch` starting it exactly once, its last argument the one that runs the host's stamp program, and one whose ssh exits 1 giving the warning with `ssh exited 1`, exit 0 and the same document; a renew that could not write the stable alias and could not reach the host writing two lines, the stable alias's first; and refused touches and renews starting none. 33 results with a CA and 20 without, since the renew cases are SKIPPED, with the reason, when no CA could be made. Each result names its plants, `rh1` to `rh15` (`rh10` retired), or why it has none ([v1.08-T01-S02's cases and plants](#v108-t01-s02s-cases-and-plants), [v1.15-T02-S03's](#v115-t02-s03s-cases-and-plants); [lease-api.md, `touch`](lease-api.md#agentspace-lease-touch), [`renew`](lease-api.md#agentspace-lease-renew)) | For the renew cases. SKIPPED for them when no CA could be made |
| `test-sign-in-expired.ps1` | The sign-in check (E1.12-T01-S01, #0502; D187, D188): `create`, `renew`, `touch` and every `--wait` with an expired or missing sign-in failing with `sign_in_expired` and the pinned message and writing nothing; one call, for the current region, when it works; a check that fails for any other reason changing nothing; no check for the other commands; and a sign-in that expires during a wait. 40 results, each naming its plant or why it has none ([v1.12-T01-S01's cases and plants](#v112-t01-s01s-cases-and-plants); [lease-api.md, The sign-in check](lease-api.md#the-sign-in-check)) | Yes. SKIPPED when no CA could be made |
| `test-v3-compatible.ps1` | Contract v3's promise (E1.2-T03-S03, #0352; D138 R2 and R3, as the architect ruled R3 for #0352): every document a command line without `--resident` or `--gpu` prints, a lease that is not resident in each of 5 states (a plan lease and `plan_too_large` among them), lists and an error of each of 5 codes, validates against v2's schemas in `schemas/v2/` as well as against v3's at the top of `schemas/`, and so does what `get`, `renew`, `release` and a filtered `list` print of a plain lease while the state file holds resident leases; every document of a resident lease (in each of 5 states, from `create --resident`, `get`, `renew`, `release` and `list`) validates against v3's schemas and fails v2's; controls, each error that names the field `resident` (a value given, given twice, with `--plan`, `--board` or `--epic`, in either order, and with a size other than `xs` or `m`), passing v3's error schema and failing v2's, v1's and v0's; **from v1.15 (#0544) three controls more**: a usage error and an `invalid_value` that name the field `gpu`, and a lease document that holds `gpu`, each passing v3's schema and failing v2's, v1's and v0's (`c1`, and `c2` too for the document); and a result that every state, a resident lease in every state and every code was seen, in at least 40 documents ([lease-api.md, Versioning](lease-api.md#versioning), [Changes from v2](lease-api.md#changes-from-v2), [Schemas](lease-api.md#schemas)). It starts no board. Every case names its plant, `c1-v2-schemas-are-v3s` or `c2-plain-doc-has-resident`, or says why it has none; the plant table is the file's header comment, and the lease CLI crate's tests in `commands/tests/resident.rs` carry the same two | For the `ready` cases. SKIPPED for them when no CA could be made |
| `test-lease-ready-means-running.ps1` | A lease is `ready` only when its host takes SSH, and `--wait` (E1.05-T01-S01, #0429; D153 F1 and F2, D156 T4 to T7): cases K1 to K8 of [driver.md, Conformance cases for v1.05](driver.md#conformance-cases-for-v105). A first lease at exactly a `ready` host's size with no other live `ready` lease of the project on the platform answered `pending`, its run started once and its record changed as a start changes it, on `linux/arm64` and `linux/amd64`; the same lease answered `ready` at once beside a live `ready` lease; an expired, `released` or `unsatisfiable` lease, one on another platform and one of another project not holding the host; D77's spacing kept on a later `get`; `get --wait` returning once the lease is `ready`, and `get --wait` and `create --wait` returning `pending` once an `AGENTSPACE_WAIT_SECONDS` bound of 6 has passed, never before it (D156 T12), and at once on a `ready` or `unsatisfiable` answer; `--wait` twice or with a value `usage` on `field` `wait`, validating against v3's error schema and not v2's, and an unknown option on `renew`, `release` and `list`; and a wait that never takes the lease state lock ([lease-api.md, `create`](lease-api.md#agentspace-lease-create), [`get`](lease-api.md#agentspace-lease-get), [Command lines](lease-api.md#command-lines), [Concurrency and atomicity](lease-api.md#concurrency-and-atomicity), [Environment](lease-api.md#environment)). Each case names its plant, `rr1` to `rr13`, made by `conformance/lease-cli/plants/make-ready-plants.ps1` ([the plants README](../conformance/lease-cli/plants/README.md), "The v1.05 ready plants") | Yes. Every case but K7's is SKIPPED when no CA could be made |
| `test-exit-codes.ps1` | The harness's exit codes and its cannot-run check (E1.07-T01-S02, #0455; D165 R4 and R4a; the exit-code rule above): eleven committed fixtures in `conformance/lease-cli/exit-fixtures/`, each run in a child `pwsh -NoProfile -NonInteractive -File` of the same pwsh with stdin closed, and each child's own exit code, every stdout line and an empty stderr checked. All PASS exits 0; one FAIL among PASSes, a throw caught by a case's catch that writes a FAIL, no result counted (with the "No check ran" FAIL), and a FAIL beside a SKIPPED each exit 1; a SKIPPED alone exits 2; `Assert-ConformanceCanRun -IsWindowsHost $false` prints exactly one `SKIPPED` line then the summary and exits 2, with or without a `TEMP`; with `-IsWindowsHost $true` and an empty `-Temp` it prints exactly one `FAIL` line then the summary and exits 1, and so it does with no `-Temp`, in a child whose `TEMP` is removed, which checks the parameter's default; and with a `TEMP` it returns, and the run goes on. Platform-neutral: it makes no home and runs no program under test, so it runs, and passes, on `linux/arm64` too. Its last line exits 1 whenever a FAIL was counted, whatever `Exit-ConformanceRun` does. The six cases whose fixture counts a FAIL carry the plant `x1-fail-exits-0`, `conformance/lease-cli/plants/patches/x1.patch`, which makes a FAIL exit 0 ([the plants README](../conformance/lease-cli/plants/README.md), "The exit-code plant") | No |
| `test-project-create.ps1` | `agentspace project create` (E1.13-T01-S06, #0510; D191 P1 to P7): a project added with its document, its entry, its one stderr line and nothing else written; the owner taken from the list; each platform and alias; every refusal of the command line and the values with its message; a repeat that agrees and one that differs; no one owner; a list that cannot be read; the host registry's lock; no console, with a made-up token waiting on a standard input held open; a token already stored or unusable; no AWS call and no provisioning run; `lease create` adding nothing to the list; the help of the three levels ([lease-api.md, `agentspace project create`](lease-api.md#agentspace-project-create)) | No |
| `test-project-create-console.ps1` | `project create` at a real console, with a made-up token and no person (E1.13-T01-S06, #0510; D191 P6): a child pwsh with a console of its own and no window starts the program, waits for the screen to ask for the token and types it, or Enter alone ([lease-api.md, `agentspace project create`](lease-api.md#agentspace-project-create), [operator.md, `github-token`](operator.md#github-token)). SKIPPED when the operator is not beside the program | No |

**The first ten rows are the ten checks that this page and the run records mean when they say "the
ten".** (`test-interop.ps1` was an eleventh until it retired: [Interop retired](#interop-retired).) The five from `test-id-whole-value.ps1` on are
E0.06-T04-S03's (#0133, #0110 point 4), and four `test-unmet-` files beside them
([The files that are expected to fail](#the-files-that-are-expected-to-fail)) are its too.

**The helpers the checks share are three files.** `conformance/lease-cli/lease-cli-common.ps1` serves
S01's five, and `conformance/lease-cli/lease-check-support.ps1` serves the next five, which are
E0.04-T03-S03's (and, until it retired, `test-interop.ps1`, E0.05-T02-S05, #0103). `conformance/lease-cli/lease-check-hardening.ps1` serves E0.06-T04-S03's nine files (#0133): a run's error problems without the program's own text, the lease ID refusal, and the map of every file under the home that shows a failed command changed nothing. **From v0.11, `conformance/lease-cli/board-standin.ps1` is a program a case starts, never a helper a file loads**: it is the stand-in board of [The stand-in board and its credential](#the-stand-in-board-and-its-credential), it holds no case, and `test-board-plan.ps1` and `test-plan-turn-ttl.ps1` start it in a process of their own (E0.11-T04-S01, #0239).

**What v0.07 changes for a run of the lease CLI's checks** (D48, D54, D55; [driver.md, Conformance
cases for v0.07](driver.md#conformance-cases-for-v007)). From v0.07, a `create` or `get` can start a
provisioning run, through the program `AGENTSPACE_PROVISION_CMD` names
([lease-api.md, Environment](lease-api.md#environment)), and in a throwaway home with no
`projects.json` and no host record, a `create` answered `unsatisfiable` with `no_capacity` until v1.13.
**From v1.13 such a `create` fails with `unknown_project`, exit 3** (D191 U1; [lease-api.md, The project
check](lease-api.md#the-project-check)): a project is known only when `projects.json` names it or
`hosts.json` holds a record of it on the lease's platform.
- **No lease CLI case starts the real operator.** The harness gives the lease CLI a tripwire as
  `AGENTSPACE_PROVISION_CMD` ([The harness](#the-harness)), and a case that can reach `pending`
  MUST set its own stand-in through `-Environment`, one that records what it is given and makes no
  host. The real `agentspace-operator.exe` is never the program a lease CLI case's run starts, so a
  case never reaches AWS through a detached run, which the seam does not cover
  ([operator.md, The test seam](operator.md#the-test-seam)).
- **Each case seeds its home with the host registry and the project list it needs** (D54). A check
  that needs a `ready` host for a project calls the harness's `Add-ConformanceReadyHost` before its
  first `create` ([The harness](#the-harness)), and `New-CcReadyLease` does so for the checks that
  use it. The v0.07 files write their own `hosts.json`, `projects.json` and held locks, in the forms
  of [state.md](state.md#the-host-registry), each write through `Assert-ConformancePath`: a listed
  project for a case that expects `pending`; for a case that expects `unsatisfiable` with no host, an
  entry that names the project for another platform alone, `linux/amd64` for a `linux/arm64` lease
  (`Set-ConformanceListedElsewhere` in `lease-cli-common.ps1`, from v1.13); and nothing for a case that
  expects `unknown_project`. A project with a record in `hosts.json` on the lease's platform needs no
  entry. **The list is written whole**, so a home that several projects share names them all in one
  write.
- **A run needs no real `hosts.json` or `projects.json`, and MUST NOT name Terry's**: both are read
  from the throwaway home's `.agentspace` folder, under its `USERPROFILE`.
- **v0.07's lease CLI files are `test-unmet-*` files** in `conformance/lease-cli/`, listed with
  their cases in [The files that are expected to fail](#the-files-that-are-expected-to-fail).
  **`conformance/lease-cli/provision-standin.ps1` is the helper the `pending` and `no_capacity`
  files share**, dot-sourced after the other helpers: it writes each case's stand-in run, a `.cmd`
  under the home that records what it is given and makes no host, and reads back what it recorded.
  It holds no case. `test-unmet-host-alias-bytes.ps1` and `test-unmet-pending-get-list-release.ps1`
  write their own stand-ins, and dot-source only the harness and `lease-check-support.ps1`.

**What v0.08 changes for a run of the lease CLI's checks** (D59, D63; E0.08-T04-S02, #0183). A
`release` now ends the laptop's ssh clients of the lease's alias, so one file,
`conformance/lease-cli/test-unmet-release-ends-connections.ps1`, runs `release` with stand-in
clients of its own running ([driver.md, Conformance cases for
v0.08](driver.md#conformance-cases-for-v008)); [The files that are expected to
fail](#the-files-that-are-expected-to-fail) lists its cases. **It holds every row, R1 to R15, as
a case of its own** (architect, 2026-11-22, for v0.08-T04: every row maps to a result line by
name), and each result name starts with the driver.md anchor the row cites and then the row's
number, as `driver.md#each-with-its-tree: R1 ...`. It makes its stand-ins from one small console
program built with the .NET Framework's `csc.exe` in the throwaway home, since the harness has no
builder. **It looks for `csc.exe` only under `%SystemRoot%\Microsoft.NET\Framework64` and
`\Framework`, never on `PATH` or in the checkout, and reports `SKIPPED` when neither holds one**
(architect, 2026-11-22, for v0.08-T04). A stand-in is never a copy of an installed program or of
Windows' own `ssh.exe`. The file names no gap: every row has its result lines.
- **R7 is the one case that starts the program under test outside `harness.ps1`**, because the
  row requires the release to be a stand-in's child ([The harness](#the-harness)).
- **R15 MUST NOT report `SKIPPED` a second client created at or before its cut-off, which is the
  release's own look** (architect, 2026-11-22, for v0.08-T04; driver.md's R15 row; D172 K11, #0472):
  the `last-look` that ends the release's own `release.log` line, the time its last walk that read
  the process list took the list it finds clients in. A client created strictly after it was in no
  list the release looked in, which driver.md places outside what a release claims. Such a client,
  still running after the release, makes its own end and the count's 2 `SKIPPED`, never `FAIL`, and the
  reason MUST name the cut-off. There is no other cut-off: a line with no `last-look` is a `FAIL`.
  - **The first client's end and the supervisor's life are one result, which MUST be judged in every
    run and MUST NOT be `SKIPPED`** (D175 K15, #0477; plants `sc3-ends-supervisor`, `sc4-spares-ssh`).
  - **A late second client leaves a count of 1 owed**, the first client's: a count under 1 is a `FAIL`
    (plant `sc5-count-short`).
  - **A run that recorded no second client MUST `FAIL` the second client's result and the count's**,
    each saying so, since the count of 2 was never tried (plant `sc2-no-second-client`).
  - **Both results that judge the second client MUST `FAIL` when no walk is shown to have looked after
    the first client was gone**: the `last-look` is at or before the exit time the stand-in recorded
    of that client, or there is no such record. **This rule comes before the cut-off's.** The reason
    for a `last-look` at or before that exit MUST name both causes: no second walk, or a last walk
    that could not read the process list. A release that makes no second walk leaves a second client
    later than its only look, which the cut-off alone would report `SKIPPED` (plant
    `ll2-no-second-walk`).
  - **What it compares is sound only where a process's kernel stamps agree with the precise clock**,
    which two tests of `agentspace-connections`' `end_clients.rs` show, and which MUST pass on a
    Windows machine before R15 is believed there.
  - **A `FAIL` for a second client found still running says in its reason that it MAY be timing under
    load**, and it is run once more alone before it is a finding (#0189's family).
  - **The programs of any release before v1.08 fail this file**, since their line has no `last-look`.
- **A case that starts a stand-in client MUST end it at the case's close**, so a failed case leaves
  none running, and **MUST NOT copy, open or start an installed program, or Windows' own `ssh.exe`,
  as one** (AGENTS.md, "Terry's real files in a review").
- **A case MUST NOT list, print or log any process it did not start**, and **MUST make the leases
  whose aliases a stand-in carries with `create`, or seed an ID drawn at random for that run**, so
  that no process of Terry's can match one.
- **The case that counts a reconnecting client assumes no timing** (driver.md, R15): it asserts a
  count of at least 2, never which of the release's walks ended the second client, nor how many
  walks the release made (D59, as changed for v0.10-T03).

**What v0.09 changes for a run of the lease CLI's checks** (D65 to D68, D71; [driver.md, Conformance
cases for v0.09](driver.md#conformance-cases-for-v009)). A lease's `--size` of `s`, `m`, `l` or `xl`
is now supported, and place reads the `ready` host's `instance_type` from `hosts.json` and the
project's live `ready` and `pending` leases from the lease state file
([driver.md, On a `ready` host](driver.md#on-a-ready-host)). So a supported `create` for a project
whose host is `ready` can now answer `pending` and start a run, or `unsatisfiable` with
`no_capacity`, where before v0.09 it answered `ready`.
- **A size no backend has is `xxl`**, and `XXL` where a case needs upper case (D71). E0.09-T01-S03
  (#0199, PR #133) moved every lease CLI case that used `l` or `xl` as an unsupported size to it, in
  `test-create-get.ps1`, `test-lease-cmd-renew-release.ps1`, `test-lease-concurrency.ps1`,
  `test-lease-driver-outcomes.ps1`, `test-list.ps1`, `test-unmet-argument-line-feed.ps1`,
  `test-unmet-failed-create-cleanup.ps1` and `test-unmet-no-capacity.ps1`, so each passes before
  and after v0.09's build.
- **A `ready` record a case seeds carries `instance_type` `m9g.xlarge`, `m`'s type, unless the case
  asks for none** (pin P3). E0.09-T03-S01 (#0203, PR #140) made `Add-ConformanceReadyHost` write it
  on every record it adds, and on the box's record when it makes the file, with `-NoInstanceType`
  for a case about a record with no type ([The harness](#the-harness)); and gave
  `New-PgHostRecord` in `test-unmet-host-alias-bytes.ps1`, which seeds C3's second case and C4, the
  same default (pin P29). **A seeded record with no type would answer `pending` and start a run**
  ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2), so every earlier case that
  expects `ready` for a default `create` depends on it.
- **C20 changed by the rule, not only by its seeding** (driver.md, "Cases of earlier releases that
  change with v0.09"): row 1 answers a `create` `pending` while the project has a `pending` lease,
  so E0.09-T03-S01 rewrote C20 in `test-unmet-host-alias-bytes.ps1` to Z14's form, `pending`, with
  the run started only when one is due.
- **A case whose `create` or `get` can start a run MUST name v0.07's recording stand-in as
  `AGENTSPACE_PROVISION_CMD`** (pin P12): from v0.09 that is every supported `create` on a `ready`
  record that rows 1, 2 or 6 answer `pending`, the box's included. The harness's tripwire still
  fails any case that does not ([The harness](#the-harness)).
- **Each v0.09 case writes its own `hosts.json`, with the `instance_type` it names or none, its own
  `projects.json`, its own held `provision.lock`, and its own lease records into `leases.json`**,
  each through `Assert-ConformancePath`, as C26 writes its records. A live `ready` lease is made
  with `create` or written as a stored `ready` record whose `expires_at` is after the case's run;
  a `pending` one is written as a stored record (driver.md's bullets above its table).
- **v0.09's lease CLI files are two `test-unmet-*` files**, `test-unmet-sizes-place.ps1` and
  `test-unmet-sizes-pending.ps1`, which dot-source `provision-standin.ps1` for their stand-in run;
  [The files that are expected to fail](#the-files-that-are-expected-to-fail) lists their cases.
- **`test-help.ps1` needed no change for the create help's two v0.09 lines** (lease-api.md, pin
  P28): it compares each help block with the one lease-api.md gives, read at run time.

**What v0.10 changes for a run of the lease CLI's checks** (D73 to D77, D80, D81;
[lease-api.md, Changes from v0](lease-api.md#changes-from-v0); [driver.md, Conformance cases for
v0.10](driver.md#conformance-cases-for-v010); E0.10-T04-S01, #0221). `create` takes `--plan <file>`,
picks the size from it, prints `sized_for`, and answers `plan_too_large` for a plan no size holds
(contract v1), and a run is due at once after a run that succeeded (D77).
- **A case that makes a plan writes the plan file inside the throwaway home**, through
  `Assert-ConformancePath`. **`test-plan-errors.ps1` also runs the program with the plans' folder as its
  working folder**, so that the `--plan` argument is a bare file name and no message holds a path of the
  machine's, and masks a failure reason before it prints it
  ([The program under test is untrusted](#the-program-under-test-is-untrusted)).
- **A plan lease is shown by the document the program prints.** No lease CLI case reads a plan lease's
  record in the lease state file ([The gaps](#the-gaps) says what shows it instead). Every plan case
  reads the printed document, and validates it against v1's schemas with `Test-ConformanceSchema`, which
  cannot tell a missing `sized_for` from a lease that has none, so **each result reads the member
  itself**. **A case that needs a v0 schema names it by its path under `schemas/`**:
  `Test-ConformanceSchema -Schema 'v0/error.output.schema.json'`, and the harness is used as it is
  (`test-v1-compatible.ps1`). **No v0.10 case changed `harness.ps1` or a helper**, and T04's stories MUST
  NOT, since the operator, keeper and schemas files load them.
- **A plan answered `plan_too_large` needs no CA, no host and no run**: it is decided before any driver is
  asked (D81), so `test-plan-errors.ps1` removes the throwaway CA first. **A plan a size holds, made
  for a project with no host that the project list names for another platform alone, is answered
  `unsatisfiable` with `no_capacity` before any host is made** (D54), which is how a case reads
  `sized_for` and `size` with no run. From v1.13 the entry is needed for a `plan_too_large` answer too,
  since the project check comes before the plan's size. **A case that reaches a host, `ready` or `pending`, seeds its own `hosts.json`**, a record ready at
  the size's `instance_type` as v0.09's cases do, and names v0.07's recording stand-in as
  `AGENTSPACE_PROVISION_CMD` (pin P12).
- **The footprint is not in the contract** (D76): today's 32 agents at once for `xl` is a constant of
  `test-plan-errors.ps1` (`$script:PeMost`), and `test-plan-sizes.ps1` takes its edges from lease-api.md's
  size table at today's footprint. A new figure changes those two files and no contract version.
- **D77's file seeds `last_success_at` itself**, in the record it writes, in state.md's timestamp form,
  because the lease CLI's stand-in provision writes nothing to `hosts.json` and so never records a success
  (driver.md, "Conformance cases for v0.10"). `test-unmet-pending-due-after-success.ps1` writes its own
  `hosts.json`, `projects.json`, lease state file and held `provision.lock`, each checked against its
  schema before the case runs and each write through `Assert-ConformancePath`. **A time is computed once
  from the check's own clock**, so that two times meant equal are one string, and a time 5 minutes old is
  shown by a seed 6 minutes before now and never by waiting. "Starts nothing" is shown by no start after a
  wait of 3 seconds, as `provision-standin.ps1` states.
- **A program built before v0.10 refuses a `hosts.json` that holds `last_success_at`** as not valid, by
  its schema (D77's last bullet; [state.md, The host registry](state.md#the-host-registry)). So **the
  installed v0.09 programs fail the D77 file's cases that seed the member and expect a start or an
  answer**, 8 of its 19 results by PR #159's table, never every result: a `get` that seeds one and
  expects no start passes there, and so do the cases that seed none. A v0.10 build passes every result
  ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). A lease state file
  that holds a plan lease's `sized_for` and `plan` is refused by a program built before v0.10 in the same
  way ([state.md, What a plan lease adds](state.md#what-a-plan-lease-adds)).
- **No case shows driver.md's row 6 together with a seeded `last_success_at`**: a known gap, ruled so by
  the architect for v0.10-T04 on E0.10-T04-S01's reviewer's N1. Rows 1, 2 and 6 share step 2's spacing,
  and #0216's crate tests (`agentspace-driver-ec2`, `tests/due_after_success.rs`) cover step 2 directly.
  Every `create` of Y1, Y2, Y4 and Y5 is made on the whole seed, the stored `pending` lease included, so
  it reaches row 1; none reaches row 6 ([driver.md, On a `ready` host](driver.md#on-a-ready-host)).
- **v0.10's lease CLI files are five**: `test-plan-sizes.ps1`, `test-plan-sized-for.ps1`,
  `test-plan-errors.ps1` and `test-v1-compatible.ps1`, in the table above, and
  `test-unmet-pending-due-after-success.ps1`, a `test-unmet-*` file. **All five dot-source
  `provision-standin.ps1`** for their stand-in run; [The files that are expected to
  fail](#the-files-that-are-expected-to-fail) lists their cases. **Comments only changed in
  `test-usage-errors.ps1` and `test-values.ps1`**: the first's header says six `field` cases and where the
  sixth is, and the second's the order of the values with `plan`.
- **`test-help.ps1` shows v0.10's `create` help** by reading lease-api.md at run time, as for v0.09's two
  lines. Its eight `create` cases fail against the installed v0.09 programs and pass against `main`'s
  build ([handoff-v0.10.md](handoff-v0.10.md), "Red on `main` by design"); the v0.10 install turns them
  green.

**What v0.11 changes for a run of the lease CLI's checks** (D83 to D89;
[lease-api.md, Changes from v1](lease-api.md#changes-from-v1); E0.11-T01-S03, #0233). A pin cited
"pin Pn" in this section and in [The stand-in board and its
credential](#the-stand-in-board-and-its-credential) is v0.11-T01's, as the architect ruled it
(architect, 2026-11-25, for v0.11-T01). `create`
takes `--board <id> --epic <ticket>` and `--turn <name>` (contract v2): it reads the epic's plan from
a board, and only reads. **This section says what the suite needs for that, and T04's cases
(#0239 to #0241) build it.**
- **A board case reads a stand-in board with a stand-in credential, never Terry's** (D86, D88). The
  stand-in board is `conformance/lease-cli/board-standin.ps1`, a loopback server the case starts and
  stops, and the credential is a receipt and a `bot.json` the case writes into its throwaway home
  ([The stand-in board and its credential](#the-stand-in-board-and-its-credential)). **No new
  seam variable names either**: the lease CLI finds the receipt under `LOCALAPPDATA`, which the
  harness already points into the home ([The harness](#the-harness)).
- **A board case needs no CA, no host and no run when its lease is `unsatisfiable`** (D54, D88): a
  project that the project list names for another platform alone, and that has no host, is answered
  `no_capacity` before any host is made. From v1.13 one that the list does not name at all is refused
  with `unknown_project`, once the board has been read. **A case
  that reaches a host seeds its own `hosts.json` and names v0.07's recording stand-in as
  `AGENTSPACE_PROVISION_CMD`, as v0.09's and v0.10's cases do**, by the rule above for a case whose
  `create` or `get` can start a run. A case about a refusal of
  the board read makes no lease and needs neither.
- **A board case writes its plan files, receipt, credential and fixture inside the throwaway home**,
  through `Assert-ConformancePath`, as v0.10's plan cases do, and **MUST NOT change `harness.ps1` or a
  helper that the operator, keeper and schemas files load**: T04's stories add a helper file of their
  own, as `provision-standin.ps1` is.
- **A plan the lease CLI read from a board is shown by the printed document**, as a plan from a file
  is: validated against v2's schemas, with each result reading the member itself. No board case reads
  `plan_source` from the lease state file, since D87 never prints it; the schemas check shows its
  form from the samples ([state.md, What a plan lease adds](state.md#what-a-plan-lease-adds)).
- **The ProxyCommand's refusal of a lease alias whose lease is not `ready` (#0229) is one operator
  file, `conformance/operator/test-unmet-proxy-not-ready.ps1`** (D89), written by T02 beside the
  ProxyCommand's own change and run by T04's operator lane. It follows
  [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand) and [A lease that is not
  ready (#0229)](operator.md#a-lease-that-is-not-ready-0229), and its rows are operator.md's
  [Which checks show it](operator.md#which-checks-show-it), v0.11's table. It runs by the same
  harness as v0.07's ProxyCommand cases: a throwaway home, a seeded host registry, a seeded lease
  state file, the recording stand-in `aws` that logs every call, and tripwires for
  `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD` ([The harness](#the-harness)). **It MUST show each
  of these:**
  - **The alias of a lease that is `released`, `expired`, `unsatisfiable` or `pending`, refused**,
    each of a project whose host record is `ready`: exit 1, the one line on stderr that operator.md
    gives, nothing on stdout, **and no tunnel, no call the stand-in `aws` records, no host started,
    no ssh or scp, and no push.** These four states are the only ones refused for a lease the file
    names; **a `ready` lease whose project's host is not `ready`, or has no record, reaches the box
    as before v0.11 and is not refused.**
  - **An argument of lease alias form refused while the lease state file exists and cannot be read,
    and while it is not valid** (architect, 2026-11-25, for v0.11-T01, pin P21), in the same way,
    with operator.md's line saying the lease records could not be read; **and an argument that is
    not of lease alias form reaching the box in both, with the `AGENTSPACE_DIAGNOSTIC` line as
    before v0.11.** **A file the case holds open without sharing is retried on that sharing
    violation alone, at most 3 attempts within 1 second in all** (architect, 2026-11-25, for
    v0.11-T01, pin P23): a hold past that bound refuses the argument of lease alias form as above,
    and a hold that ends inside it lets the read through, so a `ready` lease's alias connects. A
    folder at the path, and a file that is not valid, are refused with no retry. **The cases run
    with `AGENTSPACE_DIAGNOSTIC` set and count the retry lines** that operator.md gives, `agentspace:
    The lease records were held by another program; trying again.` (architect, 2026-11-25, for
    v0.11-T01, pin P27): zero with a refusal for the folder, two with a refusal for a hold past
    the bound, and one or two with a connection to the `ready` lease's host for a hold released
    inside it. **No case swaps, replaces or releases a file on a timer**; the hold is released by
    the case on the first retry line reaching the ProxyCommand's stderr. Every such run is
    bounded in time, by operator.md's [Which checks show it](operator.md#which-checks-show-it)
    rows.
  - **The alias of a `ready` lease whose host is `ready` still connecting**, as the control that
    shows the refusal is the lease's state and not a broken stand-in.
  - **An alias that is no record's alias at all, and a missing lease state file, reaching the box**,
    as before v0.11 ([operator.md, From the ProxyCommand](operator.md#from-the-proxycommand), step 3).
  - **A release followed by a ProxyCommand started for its alias opening no tunnel**: a `ready`
    lease released by the build's `agentspace lease release`, then the ProxyCommand given its alias,
    refused as `released`, in that order and never at once, so no timing is in the case.
  - **Nothing written by a refusal**: the lease state file and the host registry byte for byte as
    seeded, no lock taken, and no file in the home that was not there.
  - **The refusal naming no backend** ([operator.md, What a caller
    sees](operator.md#what-a-caller-sees-d1-card-0087)), and no file path.
- **v0.07's `test-unmet-host-proxy-lookup.ps1` holds cases that v0.11 changes**, which pass against
  a build before v0.11 and fail against one that refuses, and which #0237 changes with the
  ProxyCommand (architect, 2026-11-25, for v0.11-T01, pin P21): the lease alias whose lease has
  expired, which reaches its host there and is refused from v0.11; the lease state file that is not
  JSON, has `version` 1, holds two records with one `id`, or holds a record that does not fit its
  schema, and a folder at its path, each given a lease-form alias that reaches the box there and is
  refused from v0.11; and the `AGENTSPACE_DIAGNOSTIC` case, whose connection reaches the box there
  and is refused from v0.11 after the line naming the file.
- **v0.11's lease CLI files are three new ones, one changed, and one program** (E0.11-T04-S01, #0239):
  `test-board-plan.ps1`, `test-plan-turn-ttl.ps1` and `test-v2-compatible.ps1`, and `test-v1-compatible.ps1`
  changed to read v1's schemas from `schemas/v1/`, all in the table above, and the stand-in board
  `board-standin.ps1`, which is no check. **S01 changed no other file**: `harness.ps1`, every helper and every earlier
  file are as v0.10 left them, which the operator, keeper and schemas files rely on (the run record shows
  the diff). [The files that are expected to
  fail](#the-files-that-are-expected-to-fail) lists the cases.
- **The suite at v0.11 is 94 conformance files**, counted by a command over each folder's `test-*.ps1`: 46
  lease CLI files (43 at v0.10 and S01's three), 39 operator files (38 at v0.10 and #0229's
  `test-unmet-proxy-not-ready.ps1`), 7 keeper files and 2 schemas files. **A whole-suite record MUST count
  the files of the commit it runs by such a command**, and never copy the count from this page.
- **v0.11's operator files** are `test-unmet-proxy-not-ready.ps1` (E0.11-T02-S04, #0237), the cases of
  `test-unmet-host-proxy-lookup.ps1` that #0237 changed, and S02's change to the helper
  `host-provision-common.ps1` and to `test-unmet-host-provision.ps1` (E0.11-T04-S02, #0240), which masks the
  log line a provision case quotes ([The operator and the token push](#the-operator-and-the-token-push)).

- **Each check prints one line per result and one summary line.** A result line is `PASS <name>`,
  `FAIL <name>: <reason>` or `SKIPPED <name>: <reason>`, and a name starts with the spec section it
  enforces, as in `lease-api.md#agentspace-lease-get: ...`. The summary is `<n> passed, <n> failed,
  <n> skipped`.
- **The exit code is 0 when every result was PASS, 1 when any was FAIL, and 2 when none failed but
  any was SKIPPED.** **A run that counted no result at all MUST exit 1**, with a `FAIL` line saying
  that no check ran. **A check whose harness cannot run MUST print one line saying so, then the
  summary, and exit non-zero, before any case's code** (E1.07-T01-S02, #0455; D165 R4a): on a host
  that is not Windows that line is `SKIPPED` and the exit 2 (the first reason below), and for any
  other reason it is `FAIL`, `FAIL conformance.md#the-harness: The harness can run on this host:
  TEMP is unset, empty or only whitespace, so the harness could not make a throwaway home under it`
  today, and the exit 1. A run that exits 2 is incomplete, never passed (see
  [What a conformance run needs](#what-a-conformance-run-needs)). The checks skip only for these
  reasons, and each reason says which:
  - **The host is not Windows** (every lease CLI and operator check but `test-exit-codes.ps1`,
    from E1.07-T01-S02, #0455; D165 R4a). The harness, and the programs and stand-ins it runs, are
    Windows-only, so a run elsewhere is incomplete: the check prints one line,
    `SKIPPED conformance.md#the-harness: The harness can run on this host: The harness runs only on
    Windows, and this host is <system> on <architecture>, so this run is incomplete`, then the
    summary, and exits 2, whatever `TEMP` holds. The keeper lane answers a host that is not Windows
    the same way, with its own one `SKIPPED` line and exit 2, so one platform answer holds across
    the lanes. The schemas lane is platform-neutral and runs anywhere.
  - **The harness could not make a throwaway CA** (any check that places a ready lease).
  - **No `ssh-keygen` is on the `PATH`** (two checks of `test-create-get.ps1`).
  - **The local UTC offset is 0** (one check of `test-create-get.ps1` and one of
    `test-lease-certificate.ps1`).
  - **A `create` under the default transport fails with a valid `internal` error** (one check of
    `test-lease-alias-file.ps1`). That check leaves `AGENTSPACE_PROXY_COMMAND` unset, so the program
    forms its own line, and seeds no instance-ID cache, which a conforming build never needs (D21).
    Its default line can be checked only when that `create` succeeds. The MUST that it succeed
    with no cache is `test-unmet-default-transport-no-cache.ps1`'s
    ([The files that are expected to fail](#the-files-that-are-expected-to-fail)), and the
    prototype misses it in a checkout that holds no `.instance-id` of its own, such as a worktree,
    where this run exits 2. **v0.05's build did not fail that `create` in the run of E0.05-T04-S01, so the
    result was a PASS against it** ([the run record](runs/e0.05-t04-s01.md)). What the failed `create` leaves (no lease
    folder, no alias file, no record) is checked as PASS or FAIL either way, and any other failure of
    that `create` is a FAIL, not a SKIPPED ([The gaps](#the-gaps)).
  - **A `create` under the default transport fails with a valid `internal` error with no instance-ID
    cache at all** (one result of `test-lease-ignores-instance-cache.ps1`, E0.06-T04-S03). It is the
    same failure as the line above it, and `test-unmet-default-transport-no-cache.ps1`'s: without it
    the check cannot tell a cache a build reads from a build that cannot form its default line, so it
    reports that one result SKIPPED and runs every other. **Any other failure of that `create` is a
    FAIL**, not a SKIPPED.
- **A caller MUST read the exit code of `pwsh -File` itself, never through a pipe or after a later
  command** (D165 R4a). `pwsh -File <check> | tail` gives the exit of the pipe's last program, and
  `pwsh -Command "./<check>; <more>"` goes on after the check's exit, so either can read 0 for a
  check that printed a FAIL and exited 1: #0435's exit 0 on `linux/arm64` was such a misread. A
  wrapper that records the code MUST run pwsh as its last command, or record pwsh's own exit code
  at once (`$LASTEXITCODE` after `& pwsh -File <check> *> <log>`, as
  `scripts\run-conformance-files.ps1` does, or `$?` in bash right after it). **`test-exit-codes.ps1`
  checks the harness's codes themselves**, each fixture in a child `pwsh -File` whose own exit is
  read.
- **The program under test is named by `AGENTSPACE_CMD`** ([Naming the program under test](#naming-the-program-under-test)).
  It is run as a separate process with its arguments unchanged, and its stdin is closed. Set it to a
  program that prints nothing and exits 0, and **every check MUST fail**: that proves the variable is
  read and that no check passes vacuously. E0.04-T03-S01 ran that proof for each check.
- **The CA is made by `AGENTSPACE_OPERATOR_CMD`**, the operator, run as `ca -Quiet`.
- **The suite MUST run at least once on a machine whose time zone is not UTC**, as
  [lease-api.md](lease-api.md#times) requires. The harness cannot set a zone for a child process,
  and `test-create-get.ps1` reads the program's times against its own clock in UTC, so on a machine
  set to UTC a zone mix-up in the program stays hidden. **`test-create-get.ps1` reports one SKIPPED
  check, with a reason, when the local UTC offset is 0**, so a run on a UTC machine exits 2: it is
  incomplete, never passed. **Who makes the run, and how, is
  [What the specs require of the suite](#what-the-specs-require-of-the-suite)'s**: a machine whose
  zone is not UTC, run by the agent or person who runs the suite for the build.
- **A check took from about 20 seconds to about 2 minutes against the prototype, and the ten about
  10 minutes** (the Rust build's runs are in [the run records](runs/e0.06-t04-s01.md)), most of it starting programs: about
  0.5 seconds for a run that issues no credential, and a few seconds for a ready `create`. `test-lease-concurrency.ps1` is the longest, because
  round F waits out the lock's 30 seconds. Against a program that prints nothing, all ten take
  about a minute.

### Whether a plant still finds its code

**RFC 2119 keywords again** (E1.14-T01-S02, #0523; D197 F1 and F2). A plant is a committed patch
under `conformance/*/plants/patches`, or a definition in a maker, a script under `conformance/*/plants`
that holds the plant's file, its exact text and its replacement.

- **`pwsh -NoProfile -File scripts/check-plants-apply.ps1 [-Root <tree>]` checks both kinds**: each
  patch with `git apply --check`, and each maker by running it with `-Check`. Its header gives its
  lines and exit codes, and [architect.md](architect.md) says when it MUST pass.
- **Every `.ps1` file directly under `conformance/*/plants` MUST be a maker that takes `-Check`**, but
  those the check names as making no plant (`new-host/plants/tag-results.ps1`). The check reads each
  script with PowerShell's parser before it runs it, and MUST NOT run one that declares no `Check`
  switch.
- **A maker MUST edit and judge through `scripts/plant-maker-check.ps1`**, so that its `-Check` says of
  a plant what making it would.
- **Its test is `scripts/test-check-plants-apply.ps1`**, which also runs each maker's `-Check` on a
  copy of the tree with one plant's text changed. A new maker MUST be added to that test's list.
- **A stale plant MUST be written again against the code, or retired with its reason**; it MUST NOT be
  left.

### Running the suite against a build's output folder

**RFC 2119 keywords again.** This is how v0.05's Rust build is run (E0.05-T04-S01, #0107, D38), and
how any later build that ships in a `target\dist` folder is. [The run record](runs/e0.05-t04-s01.md)
is the first, and shows the results. **v0.06's run, of the whole suite against the Rust operator,
ProxyCommand and keeper as well, is [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md).**
**v0.07's is [docs/runs/e0.07-t04-s04.md](runs/e0.07-t04-s04.md), v0.08's is
[docs/runs/e0.08-t04-s04.md](runs/e0.08-t04-s04.md)** (E0.08-T04-S04, #0185), **v0.09's is
[docs/runs/e0.09-t04-s03.md](runs/e0.09-t04-s03.md)** (E0.09-T04-S03, #0207), **v0.10's is
[docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md)** (E0.10-T04-S03, #0223), **v0.11's is
[docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md)** (E0.11-T04-S03, #0241), **and v0.12's, the
latest whole-suite run, is [docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md)** (E0.12-T04-S05,
#0265). Their counts are in them, and this page quotes none of v0.08's to v0.11's, and of
v0.12's only the box's 259 ([The idle check's test](#the-idle-checks-test)) and its file counts below.
1. **Build the output folder from the workspace's root, with `cargo xtask dist`**
   ([operator.md, The install folder](operator.md#the-install-folder)). It writes `target\dist\`,
   and the lease CLI is `target\dist\agentspace.exe`. **The run MUST be made from a build of a
   commit, and the run record MUST name that commit**, so that a pass belongs to code that can be
   fetched again.
2. **Name the build's programs, or install them.** With no `AGENTSPACE_*` conformance variable set,
   every program is the install folder's ([Naming the program under test](#naming-the-program-under-test)).
   To run a build that is not installed, set each variable that build's program answers for to its
   full path in `target\dist\`, in PowerShell 7, such as `AGENTSPACE_CMD` to
   `target\dist\agentspace.exe`, and leave the others unset. (v0.05's run, before the Rust operator
   existed, set only `AGENTSPACE_CMD`, and the operator that made each throwaway CA was then the
   prototype's.)
3. **Run every file, each as `pwsh -NoProfile -File <file>`:** every
   `conformance\lease-cli\test-*.ps1`, so the ten checks and every `test-unmet-*` file, and
   `conformance\schemas\test-schemas.ps1`, which names no program. **From v0.06 on, a build that
   ships the operator, the ProxyCommand and the keeper runs every `conformance\operator\test-*.ps1`
   and `conformance\keeper\test-*.ps1` too**, with `-Case deadline` run once more
   ([Cases that run only when asked for](#cases-that-run-only-when-asked-for)), and **from v0.07,
   every file in `conformance\schemas\`**, `test-state-schemas.ps1` among them.
   - **v0.07's runs need no `AGENTSPACE_PROVISION_CMD` from the runner, and MUST NOT name the real
     operator in it.** The harness removes the caller's value and sets its tripwire, and each case
     that can reach `pending` names its own stand-in ([The harness](#the-harness)), so no lease CLI
     case starts the real operator, from the build's output folder or the install folder.
   - **No real `hosts.json` or `projects.json` is needed**: each case seeds its own throwaway home
     ([Running the suite](#running-the-suite)).
   - **v0.08's runs name a stand-in guard for every keeper file** (`AGENTSPACE_GUARD_CMD`, with
     tripwires for `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD`;
     [The harness](#the-harness)), and run the idle check's test beside the suite, in a Linux
     environment only ([The idle check's test](#the-idle-checks-test)). The run record is
     [docs/runs/e0.08-t04-s04.md](runs/e0.08-t04-s04.md).
   - **v0.09's runs need nothing more from the runner**: each v0.09 case seeds its own
     `hosts.json`, with the `instance_type` it names, and its own lease state file, and names its
     own stand-in run or `aws` ([Running the suite](#running-the-suite), "What v0.09 changes"), so
     no case reads a real registry or reaches a real stack. The run record is
     [docs/runs/e0.09-t04-s03.md](runs/e0.09-t04-s03.md).
   - **v0.10's runs need nothing more from the runner either**: each plan case writes its plan file in
     its throwaway home, and the D77 and provision cases seed their own `hosts.json` and lease state
     file ([Running the suite](#running-the-suite), "What v0.10 changes"). **Beside the files, a v0.10
     whole run runs the crates** (`cargo test --workspace --locked --no-fail-fast`, `cargo fmt --all
     --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`; from v1.0-T02 the
     fmt step MUST be `scripts\fmt-check.ps1` instead (#0288), since `--all` can fail with os error 206
     and format nothing) **and the box's tests
     in WSL, with the whole discovery command, so that every `test_agentspace_*.py` file runs and not
     one** ([The idle check's test](#the-idle-checks-test)). **A run MAY start early on a diff-checked
     base when no merge after it can change its inputs** (the architect's pin P55, as in v0.09), and the
     record MUST show the diff between the base and the final `main`. The run record is
     [docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md).
   - **v0.11's runs need nothing more from the runner either**: each board case starts its own stand-in
     board on a port it picks and writes its own receipt and `bot.json` into its throwaway home ([The
     stand-in board and its credential](#the-stand-in-board-and-its-credential)), so no run reads Terry's
     board, receipt or token, and none connects to port 8811. **The whole-suite commands are these, and a
     record MUST take them from the last record's counts and never from a passage about one file** (D89;
     E0.11-T04-S03, #0241): every `conformance\lease-cli\test-*.ps1` (46 files at v0.11), every
     `conformance\operator\test-*.ps1` (39), every `conformance\keeper\test-*.ps1` (7) and every
     `conformance\schemas\test-*.ps1` (2), which are **94 files**, with `test-unmet-start-paths.ps1 -Case
     deadline` once more, so **95 file runs**; the crates (`cargo test --workspace --locked --no-fail-fast`,
     `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`; from
     v1.0-T02 the fmt step MUST be `scripts\fmt-check.ps1` instead (#0288), since `--all` can fail with
     os error 206 and format nothing); and
     the box's tests in WSL by the whole discovery command, which prints `Ran 172 tests`. **The
     empty-program run is of the 46 lease CLI files, and each MUST exit 1.** **A run MAY start early on a
     diff-checked base** (the architect's pin P55, as in v0.09 and v0.10), and **the record MUST show the
     diff between the base and the final `main` over every input the early runs read**, with the one
     exception that a document no early run reads, such as lease-api.md, MAY differ and MUST be named. The run
     record is [docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md).
   - **v0.12's runs need nothing more from the runner either**: each case seeds its own `hosts.json`,
     project list and lease state file, names its own stand-ins, and calls no real AWS, host or board
     ([The harness](#the-harness)). **The whole-suite commands are these, taken from the last record's counts**
     (D101; E0.12-T04-S05, #0265): every `conformance\lease-cli\test-*.ps1` (**50 files** at v0.12, v0.11's 46
     and the four `test-unmet-lease-platform-*.ps1`), every `conformance\operator\test-*.ps1` (**49**, v0.11's 39
     and ten new), every `conformance\keeper\test-*.ps1` (**8**, v0.11's 7 and one new) and every
     `conformance\schemas\test-*.ps1` (2), which are **109 files**, with `test-unmet-start-paths.ps1 -Case
     deadline` once more, so **110 file runs**; the crates (the three commands of v0.11's bullet); the box's
     tests in WSL by the whole discovery command, which prints **`Ran 259 tests`** at v0.12; and **the eight
     files of `box\windows\tests\`** ([`box/windows/`'s tests](#boxwindowss-tests)), each run as `pwsh
     -NoProfile -File box\windows\tests\<file>`, **counted apart from the 109** (N7). **The empty-program run
     is of the 50 lease CLI files, and each MUST exit 1.** **One build of `main` at the turn's start serves
     every run** (the architect, 2026-11-26, for v0.12-T04, pin P1), and **the record MUST show `git diff
     --stat` from that commit to the final `main` over `crates`, `xtask`, `Cargo.toml`, `Cargo.lock`, `box` and
     `infra`**, which MAY hold #0268's test lines alone, with the two crates' tests rerun on the final `main`.
     **A conformance run's `^FAIL` count is read over the per-file logs and never over the masked summary**,
     whose output holds one line for each file and no case line (the architect, 2026-11-26, for v0.12-T04,
     pin P14). **The final lanes run on a local merge of the stories' approved heads**, made with `git
     merge-tree --write-tree` and `git commit-tree` and no branch touched (the architect, 2026-11-27, for
     v0.12-T04, pins P19 and P20), and **a lane that ran early on an earlier merge stands only if `git diff
     --name-only` between the two merges shows no change under any input the lane reads**: its conformance
     folder and helpers, `schemas`, the documents a case reads at run time, `crates`, `box` and the manifests.
     **A pathspec with a `*` MUST be written `:(glob)`**, since a plain one's `*` crosses `/` (S05's first
     check listed an operator file under `conformance/*.ps1`), **and the check MUST be shown to find a change
     first**, by the same diff from the base to the early merge. **The documents a case reads at run time are
     found by a grep that was first shown to find a planted reader** (`Get-Content docs\conformance.md`): at
     v0.12 it is `lease-api.md` alone, read by `conformance/lease-cli/lease-cli-common.ps1`. The run record is
     [docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md).
4. **A complete run exits 0 on every file, with no SKIPPED result, on a machine whose zone is not
   UTC.** Each `test-unmet-*` file is a requirement the build MUST meet, so against a build its
   `FAIL` is the build's failure ([The files that are expected to fail](#the-files-that-are-expected-to-fail)).
5. **The empty-program run MUST be made too**: `AGENTSPACE_CMD` naming a `.cmd` of `@exit /b 0`,
   for every lease CLI file. Each MUST exit 1. **It MUST be in the whole-suite runner plan from the start**: at
   v0.12 the first plan had no runner for it, and one was added after part 1 was written
   ([docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md), The lessons).

### Interop retired

**`conformance/lease-cli/test-interop.ps1` and `AGENTSPACE_PEER_CMD` were removed by E0.06-T06-S01
(#0135), 2026-11-20 (architect, D42).** The check drove one lease through two lease CLIs, each way
round, to enforce [state.md, Between the prototype and the rewrite](state.md#between-the-prototype-and-the-rewrite):
that the prototype and the rewrite MUST be able to share one home folder and one state folder. With
the prototype gone from the repository there is no peer to run it against, so the check has nothing
to show, and its variable went with it.
- **Its last run was on v0.06's build, in [runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md): 36 passed,
  0 failed, 0 skipped, each way round.**
- **The requirement it enforced stands in state.md as history**, and a later release that has two
  builds to share state between MAY write a check for it again.

### The harness

**`conformance/lease-cli/harness.ps1` is dot-sourced by every lease CLI check, and it is the only
code that starts the program under test.** A check makes each home it needs with
`New-ConformanceHome`, removes it in a `finally`, and ends with `Exit-ConformanceRun`. The helpers
the checks share, which start no program of their own, are in `conformance/lease-cli/lease-cli-common.ps1`.

**One case is the named exception to that rule: R7 of
`conformance/lease-cli/test-unmet-release-ends-connections.ps1`** (E0.08-T04-S02, #0183;
[driver.md, Conformance cases for v0.08](driver.md#conformance-cases-for-v008); architect,
2026-11-22, for v0.08-T04). R7's row requires the `release` to be the child of a stand-in
`ssh.exe`, so the stand-in starts it, and the harness cannot. **R7 MUST keep the harness's
guarantees by hand:**
- **The stand-in is given the harness's environment for the throwaway home**
  (`Get-ConformanceChildEnvironment`, with the provisioning-run tripwire added and, from v1.12, the
  default AWS stand-in of `Get-ConformanceDefaultAws`), so the release it starts reaches nothing
  outside the home.
- **The check's waits are bounded, and each fails with a reason of its own** (E1.4-T01-S02, #0390;
  D144 C9): the release MUST NOT start until the check has seen the stand-in and the second child
  beside the release running and recorded, for which it waits at most 30 seconds before it lets
  the stand-in's `gate` line go; it then waits at most 60 seconds for the release's exit code to be
  whole in `rel.exit`. The stand-in's child is ended by its recorded PID, checked first against
  the creation time recorded, as every process a stand-in recorded is.
- **No other case starts the program under test outside the harness.** A new one MUST NOT, until
  the architect names it here.

**A throwaway home MUST NOT be inside a git working tree** (D37): `ca` refuses a CA folder with a
`.git` entry in it or in any folder above it ([docs/operator.md, `ca`](operator.md#ca)), so a home
under such a folder cannot get its CA. `%TEMP%` is outside one on the laptop. The harness does not
check this: a home that was inside one would fail at the CA step, with the operator's refusal.

| Function | Does |
|---|---|
| `New-ConformanceHome` | Makes a folder under `%TEMP%` named `agentspace-conformance-<12 hex>`, holding a fresh `USERPROFILE` (`home`, with `.agentspace` and `.ssh`) and a throwaway CA made by the operator's `ca` under it. Returns `Root`, `UserProfile`, `StateDir` (`.agentspace\state` in the home), `SshDir` (`.ssh` in the home), `CaReady` and `CaReason`. When no CA can be made, `CaReady` is false and `CaReason` says why, and the real CA is never used instead. **Every folder it makes is checked at the call**: the `Root` through `Assert-ConformanceHomeRoot`, and each folder under it through `Assert-ConformancePath`, once the `Root` exists. Should the making fail, it deletes the `Root` through `Assert-ConformanceHomeRoot` too (#0110 point 2). It refuses a `%TEMP%` that holds `$` or `%`, an unexpanded variable, before it makes anything (E1.3-T01-S04, #0369; D141 A13). The `Root` and its owner lock are made by `New-ConformanceHomeRoot`, after the run's sweep, before the rest (E1.4-T04-S03, #0411; D147 E3; [The owner lock and the sweep](#the-owner-lock-and-the-sweep)). |
| `New-ConformanceHomeRoot -Root <p>` | Runs the run's sweep, once per process, then makes the `Root` through `Assert-ConformanceHomeRoot` at the call and its owner lock, `agentspace-conformance.lock`, as the first thing in it, through `Assert-ConformancePath` at the call, and keeps the lock open for the run. It records the `Root` as this process's only once the `Root`'s `New-Item`, which MUST carry `-ErrorAction Stop`, has returned without an error, and before the lock (`Test-ConformanceHomeMade -Root <p>` is then true). When the `Root` cannot be made, a folder of its name already existing among the causes, it prints `FAIL New-ConformanceHomeRoot: The home's root could not be made, or a folder of its name already exists, so the run stops and removes nothing`, counts it and throws, whatever the caller's `$ErrorActionPreference`, and the folder is never recorded, so no caller's removal takes it. When the lock cannot be made it prints one fixed `FAIL New-ConformanceHomeRoot` line, counts it and throws, and removes nothing itself: its caller's own removal MUST then take the folder (`New-ConformanceHome` and `New-WtHome` through `Remove-ConformanceHome`, a keeper file through `Remove-KeeperRunHome`; [The owner lock and the sweep](#the-owner-lock-and-the-sweep)). `New-ConformanceHome`, the keeper suite's `Initialize-KeeperRun` and `box/windows/tests`' `New-WtHome` make their roots through it (E1.4-T04-S03, #0411; D147 E3) |
| `Invoke-ConformanceHomeSweep` | Sweeps the conformance homes directly under `%TEMP%` ([The owner lock and the sweep](#the-owner-lock-and-the-sweep)) and returns the counts `Removed`, `NoLock`, `Held`, `Refused` and `Partial`. It prints nothing; `Format-ConformanceSweepLine` gives the count line |
| `Test-ConformanceHomeLockFile -Path <p>` | True when the path is a home's owner lock: the lock's file name directly in a folder whose name is one of the two exact forms. A check that reads or hashes every file of a home MUST skip it, because the run holds it open with no sharing (`test-board-plan.ps1`, `test-unmet-proxy-not-ready.ps1` and `Get-WtSnapshot` do) |
| `Invoke-AgentspaceCli -ConformanceHome <h> -Arguments <string[]> [-InputJson <string>] [-Environment <hashtable>]` | Runs the program `AGENTSPACE_CMD` names as a separate process, inside the home. Returns `ExitCode`, `Stdout`, `Stderr`, `Json` (stdout parsed with every time kept as a string, or null), `ErrorJson` (stderr parsed, or null), `StdoutBytes`, `StderrBytes` and `TimedOut`. `-Environment` adds or removes variables for that one run, and a null value removes one. **It refuses an override of `USERPROFILE`, `HOME`, `LOCALAPPDATA` or `APPDATA`, and an override of `AGENTSPACE_STATE_DIR` or `AGENTSPACE_SSH_DIR` to a path that is not under the home's `Root`.** A refusal throws, and the check reports it as FAIL. `-InputJson` is written to stdin |
| `Invoke-ConformanceProgram -Variable <name> ...` | The same for any program a conformance variable names, such as `AGENTSPACE_OPERATOR_CMD` |
| `Test-ConformanceSchema -Json <string> -Schema <file>` | True when the document validates against a schema under `schemas/` (`state/leases.state.schema.json` is allowed), by PowerShell 7's `Test-Json -SchemaFile`. False when it does not validate or is not JSON |
| `Write-ConformanceResult -Name <check> -Status PASS\|FAIL\|SKIPPED [-Reason <text>]` | Prints one result line and counts it |
| `Assert-ConformancePath -ConformanceHome <h> -Path <p>` | Resolves the path and returns it in full, or throws unless it is the home's `Root` or under it (an empty path, a path with `..` that leads out, another drive). **It also throws when the `Root` itself, or any folder or file that exists between the `Root` and the path, is a reparse point (a junction or a symbolic link)**, because a write or a delete through one could reach outside the home. It checks the attributes of each existing step, from the `Root` down. **Every delete and every write a lease CLI or operator check makes MUST call it at the call**, as the path argument of that very call, with no program run between the check and the write ([The program under test is untrusted](#the-program-under-test-is-untrusted)). The path it returns is in full and long form, so it can differ in spelling from the text a program wrote (a short `8.3` folder name in `%TEMP%` is expanded): a check that compares a path with such text uses the path as it built it, after the call. It also throws when the path or the home's `Root` holds `$` or `%`, an unexpanded variable (E1.3-T01-S04, #0369; D141 A13). |
| `Assert-ConformanceHomeRoot -Root <p>` | Returns the full path of a home's root, or throws unless it is a folder named `agentspace-conformance-<something>` directly under `%TEMP%` and, when it exists, is not a reparse point. **It is the one write check that is not `Assert-ConformancePath`**: that one measures a path against a home's `Root`, and this one is what makes the `Root` safe to measure against. It guards `New-ConformanceHome`'s creation of the `Root`, and the deletes of `Remove-ConformanceHome` and of `New-ConformanceHome`'s own cleanup. A check that writes inside a home MUST call `Assert-ConformancePath`, and MUST NOT call this (E0.06-T04-S01, #0110 point 2). It also throws when the `Root` or `%TEMP%` holds `$` or `%`, an unexpanded variable (E1.3-T01-S04, #0369; D141 A13). |
| `Remove-ConformanceHome -ConformanceHome <h>` | Deletes the home's `Root`, and only it. It refuses a folder that is not an `agentspace-conformance-*` folder directly under `%TEMP%`, and a `Root` that is a junction or a symbolic link, and it checks again at each delete (`Assert-ConformanceHomeRoot`). When the run holds the home's owner lock, it empties the home while it holds it, then releases it before the `Root` goes (D147 E3) |
| `Exit-ConformanceRun` | Prints the summary line and exits with the code above. A run that counted no result exits 1, after a `FAIL` line saying that no check ran |
| `Get-ConformanceCannotRun -IsWindowsHost <bool> -Temp <string>` | Whether the harness can run on a host of that kind with that `TEMP` (E1.07-T01-S02, #0455; D165 R4a): `$null` when it can, and otherwise `Status`, `Name` and `Reason`, the one result line to print. A host that is not Windows is `SKIPPED` whatever `TEMP` holds, its reason naming the system and the architecture .NET reports for this process's host; on Windows, a `TEMP` unset, empty or only whitespace is `FAIL`. Both parameters are mandatory; `-Temp` takes `$null` or an empty string, which stand for an unset `TEMP`. No reason quotes the `TEMP` value. It prints nothing and ends nothing |
| `Assert-ConformanceCanRun [-IsWindowsHost <bool>] [-Temp <string>]` | Returns when `Get-ConformanceCannotRun` answers `$null`; otherwise prints its line through `Write-ConformanceResult` and ends the run through `Exit-ConformanceRun`: exit 2 off Windows, exit 1 for another reason. The two parameters default to `$IsWindows` and `$env:TEMP`; `test-exit-codes.ps1`'s fixtures pass them, so both answers are checked on any host, and one, `cannot-run-default-temp.ps1`, leaves `-Temp` to its default in a child whose `TEMP` is removed. **It is not called when the harness is dot-sourced**, since the keeper lane and the schemas lane load the harness and keep their own answers: `New-ConformanceHome` calls it as its first statement, so does the operator lane's `Invoke-HostFile` (before it reads the process table through CIM) and `Invoke-HpInHome` (before it looks for the localswim folder), and so do the five files whose own code reaches `TEMP`, a Windows path or a result line before either: `test-home-path-refusal.ps1`, `test-mask-throws.ps1`, `test-home-sweep.ps1` and `test-stable-alias-lease-commands.ps1` in the lease CLI lane, and `test-unmet-host-retire.ps1` in the operator lane |
| `Add-ConformanceReadyHost -ConformanceHome <h> -Project <string[]> [-NoInstanceType] [-NoHolder] [-StateDir <p>]` | Seeds the home's host registry, `%USERPROFILE%\.agentspace\hosts.json` ([state.md, The host registry](state.md#the-host-registry)), so that a `create` for each project answers `ready` as it did before D54 (a home with no `projects.json` answers `unsatisfiable` with `no_capacity` for every supported project, `swimcoach` among them from D128). It adds `{"project","stack":"agentspace-host-<project>","state":"ready","instance_type":"m9g.xlarge"}` with no `instance_id`, after the records already there; `-NoInstanceType` leaves the member out, for a case about a record with no type, and a record read back is kept as it is (E0.09-T03-S01, #0203, pin P3: a `ready` record with no type answers `pending` from v0.09, [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2). It writes the file as compact JSON, UTF-8 with no byte order mark and one LF, checked against `schemas/state/hosts.state.schema.json` and written through `Assert-ConformancePath`. It seeds `swimcoach` as any project (D128), keeps a project's existing record as it is, never touches `projects.json`, and throws for a name that is not a normalized project or for an existing file that is not valid. It returns the names it added. `New-CcReadyLease` (`lease-check-support.ps1`) calls it, and its `-NoHost` skips that (E0.07-T04-S01, #0155). **From v1.05 (E1.05-T01-S01, #0429; D153 F1, D156 T4) it also seeds `Add-ConformanceHolderLease` for each project named whose record is `ready`, added or kept, in the lease state file of `-StateDir` (the home's `StateDir` when not given), unless `-NoHolder`**, since a `ready` record alone answers a project's first lease `pending` from v1.05 |
| `Add-ConformanceHolderLease -ConformanceHome <h> -Project <string> [-Platform <os/arch>] [-StateDir <p>]` | The holder lease (E1.05-T01-S01, #0429; [driver.md, Conformance cases for v1.05](driver.md#conformance-cases-for-v105), "Cases of earlier releases that change with v1.05"): appends to the lease state file of `-StateDir` (the home's `StateDir` when not given) one live `ready` record of the project on the platform (`linux/arm64` by default), with a random lowercase ID, the platform's profile and user, size `m`, `ttl_seconds` 21600, `expires_at` 6 hours ahead, an `ssh.host_alias` in the lease form that no file backs, and the driver `conformance-holder`, a name no driver has. It adds none when a live `ready` record of the project on the platform is already there, of any driver. The file is checked against `schemas/state/leases.state.schema.json` and written through `Assert-ConformancePath`. Returns the holder's ID, or `$null` |
| `Get-ConformanceHolderIds -ConformanceHome <h> [-StateDir <p>]` | The IDs of the holder leases in the lease state file, in its order; empty with no file or no holder. A case that counts, lists or sweeps every record leaves these out, and no more |
| `Remove-ConformanceHolderLeases -ConformanceHome <h> [-StateDir <p>]` | Removes every holder lease from the lease state file, written through `Assert-ConformancePath`, and returns the count removed; a file with none is not written |
| `Clear-ConformanceHosts -ConformanceHome <h>` | Deletes the home's `hosts.json` (never `hosts.lock`), so that the registry reads as no records again (D128) |
| `Get-ConformanceTripwireStarts -ConformanceHome <h>` | The number of times the provisioning-run tripwire was started in the home |
| `Get-ConformanceSshTripwirePath -ConformanceHome <h>` | `<Root>\tripwire\ssh-tripwire.cmd`, the ssh tripwire (E1.08-T01-S02, #0469; D172 K7). `New-ConformanceHome` writes it: it appends one line to `ssh-tripwire-started.txt` beside itself and exits 1 |
| `Get-ConformanceSshTripwireStarts -ConformanceHome <h>` | The number of times the ssh tripwire was started in the home |
| `New-ConformanceSshStandIn -ConformanceHome <h> -Name <n> [-Body <string[]>]` | Writes `<Root>\tripwire\ssh-<n>.cmd` and returns its path: a stand-in ssh that records one line per start in `ssh-<n>-calls.txt` beside it, holding the raw `%*`, in which Rust has quoted an argument that holds a character such as `=`, and whether `AGENTSPACE_NESTED` and `AGENTSPACE_NO_PROOF` were defined, never a value, and then runs `-Body` (default `exit /b 0`) |
| `Get-ConformanceSshStandInCalls -ConformanceHome <h> -Name <n>` | The calls of stand-in `<n>`, in order, as objects with `Nested`, `NoProof` and `Arguments`. **A caller MUST NOT wrap the call in `@()`**: it returns its array whole, so that a stand-in never started gives a count of 0 |
| `Enable-ConformanceQuietSsh -ConformanceHome <h>` | Makes the home's quiet stand-in, `ssh-quiet.cmd`, which exits 0, and so the default `AGENTSPACE_SSH_CMD` of every later lease CLI run in the home. A check opts in with this one line after `New-ConformanceHome`; `Get-ConformanceQuietSshCalls` gives its calls |
| `Get-ConformanceDefaultAws -ConformanceHome <h>` | The default AWS stand-in of the home, `<Root>\tripwire\aws-default.cmd`, made at the first call and returned at each later one (E1.12-T01-S01, #0502). `New-ConformanceHome` makes it. A check that starts the lease CLI by another route MUST give it this as `AGENTSPACE_AWS_CMD` |
| `New-ConformanceAwsStandIn -ConformanceHome <h> -Name <n> [-Answer <a>] [-WorksFirst <count>] [-BeforeAnswer <pwsh text>]` | Writes `<Root>\tripwire\aws-<n>.cmd` and returns its path: an AWS CLI that answers `sts get-caller-identity` alone and records each start's arguments, never an environment value, in `aws-<n>-calls.txt` beside it. `-Answer` is `works` (the default: a made-up identity and exit 0); `session-expired`, `token-expired` or `no-credentials`, the AWS CLI's texts for a sign-in that has expired or is missing; `access-denied`, `connection`, `certificate`, `certificate-upper`, `signature` or `signature-upper`, its texts for another failure; or `hang`, which starts a child process, records its process ID and start time, and does not end. With `-WorksFirst`, that many starts answer as `works` before `-Answer` applies. `-BeforeAnswer` is run by `pwsh`, its output discarded, at each start that does not answer as `works`, before its answer |
| `Get-ConformanceAwsStandInCalls -ConformanceHome <h> [-Name <n>]` | The arguments of each start of stand-in `<n>` (the default stand-in when not given), in order, one string each, with the quotes taken off. **A caller MUST NOT wrap the call in `@()`**, as for the ssh stand-in's calls |
| `Get-ConformanceAwsStandInChildPath -ConformanceHome <h> -Name <n>` | The file in which a `hang` stand-in records its child's process ID and start time |
| `Get-ConformanceMissingAws -ConformanceHome <h>` | A path in the home at which no program is, for an AWS CLI that cannot be run |
| `Get-ConformanceAwsMistakes -ConformanceHome <h>` | The number of starts of any AWS stand-in of the home that were not the sign-in check's call |

**The harness has a provisioning-run tripwire from v0.07** (E0.07-T04-S01, #0155; D48, D54, pin
P12): every home holds `<Root>\tripwire\provision-tripwire.cmd`, which the lease CLI is given as
`AGENTSPACE_PROVISION_CMD` unless a check names its own stand-in, and `Remove-ConformanceHome`
reports FAIL when it was started. **A later lease CLI case MUST either name its own stand-in or
reach no provisioning run**: the bullets below give the rules.

- **Every program the harness starts gets the same environment.**
  - **Pointed into the home:** `USERPROFILE`, `HOME`, `AGENTSPACE_STATE_DIR` and
    `AGENTSPACE_SSH_DIR`, and also `LOCALAPPDATA` (`home\AppData\Local`) and `APPDATA`
    (`home\AppData\Roaming`). **The last two matter**: the operator reads the localswim receipt, and
    so the token, under `LOCALAPPDATA` ([docs/state.md](state.md)), so a child that kept the real value
    could reach it.
  - **Kept away from AWS and the real token, so that no check can ever call the real account:**
    - `AWS_CONFIG_FILE` and `AWS_SHARED_CREDENTIALS_FILE` name files that do not exist in the home
      (`home\no-aws\config` and `home\no-aws\credentials`).
    - `AWS_EC2_METADATA_DISABLED` is `true`, so no instance-metadata credentials are looked for.
    - `AWS_PROFILE`, `AWS_DEFAULT_PROFILE`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`,
      `AWS_SESSION_TOKEN`, `AWS_CONTAINER_CREDENTIALS_FULL_URI` and
      `AWS_CONTAINER_CREDENTIALS_RELATIVE_URI` are removed.
    - **A check that runs a program that can call `aws`** (the operator or the ProxyCommand beyond
      a usage error) **MUST first confirm, under the same environment, that
      `aws sts get-caller-identity` fails for every AWS CLI the operator could run** (the fixed
      path of [operator.md](operator.md#programs-it-starts) and the `aws` on `PATH`), and report
      every case SKIPPED without running the program if one succeeds.
    - **No check needs a real AWS CLI (B-50, E0.04-T05-S05).** When no AWS CLI exists on the
      machine there is nothing to call, so the confirmation passes and the checks run, and **a
      machine with no AWS CLI is a valid place to run the whole suite.** The environment above
      carries no AWS credential, and **every operator and ProxyCommand check also names the three
      programs the operator starts as stand-ins** (`AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and
      `AGENTSPACE_SCP_CMD`, [operator.md](operator.md#the-test-seam)): a tripwire that fails at
      once, or, in a check that drives `up` or the tunnel, a stand-in that answers as the real
      program would. So a build that meets the seam never reaches a real AWS CLI, `ssh` or `scp`,
      whether or not one exists.
  - **`AGENTSPACE_PROXY_COMMAND` is set to a command that fails at once** (the command
    interpreter's `/d /c exit 1`, found through `ComSpec`), so that a ready lease
    needs no real box ([lease-api.md](lease-api.md#environment)). A check MAY override it with
    `-Environment`.
  - **The lease CLI, and only it, gets `AGENTSPACE_PROVISION_CMD` set to a tripwire in the home**
    (E0.07-T04-S01, #0155; D48, pin P12): `<Root>\tripwire\provision-tripwire.cmd`, which appends
    one line to `tripwire-started.txt` beside itself and exits 1 at once. A run's default program is
    `agentspace-operator.exe` beside the CLI, the real operator in `target\dist`
    ([driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)), so a lease
    CLI case MUST NOT be able to start it. A check MAY replace the value with `-Environment` (its
    own stand-in; an empty value or `$null` removes it), and a check that reaches a run on purpose
    MUST name its own stand-in ([lease-api.md, Environment](lease-api.md#environment)). The
    operator, the ProxyCommand and the keeper do not get it.
  - **`Remove-ConformanceHome` reports FAIL when the tripwire was started**, because a check then
    reached a provisioning run it had named no stand-in for.
  - **The lease CLI, and only it, also gets `AGENTSPACE_SSH_CMD` set, from v1.08** (E1.08-T01-S02,
    #0469; D172 K7): a `touch` or a `renew` of a `ready` lease on a Linux host, and from v1.15 on a
    `windows/amd64` host too (D206 W4a), starts one ssh
    ([lease-api.md, `touch`](lease-api.md#agentspace-lease-touch)), so the default is the ssh
    tripwire, `<Root>\tripwire\ssh-tripwire.cmd`, and `Remove-ConformanceHome` reports FAIL,
    `No ssh was started without a stand-in`, with the count, when it was started. **A case that
    touches or renews such a lease and means it to succeed opts in with
    `Enable-ConformanceQuietSsh`**, which makes the default a stand-in that exits 0; the 15 files
    that do are `test-ca-public-key-words.ps1`, `test-id-whole-value.ps1`,
    `test-lease-driver-outcomes.ps1`, `test-lease-ignores-instance-cache.ps1`,
    `test-lease-cmd-renew-release.ps1`, `test-lease-concurrency.ps1`, `test-lease-touch.ps1`,
    `test-resident.ps1`, `test-stable-alias-lease-commands.ps1`, `test-unmet-record-no-driver.ps1`,
    `test-v1-compatible.ps1`, `test-v2-compatible.ps1`, `test-v3-compatible.ps1`,
    `test-plan-sized-for.ps1` and `test-plan-turn-ttl.ps1`, and from v1.12
    `test-sign-in-expired.ps1` does too. **A check that names its own
    `AGENTSPACE_SSH_CMD` through `-Environment` replaces the default**, and one that sets it empty
    removes it. Every other lease CLI file keeps the tripwire, among them the cases that refuse a
    touch or renew before its record (`test-help.ps1`, `test-usage-errors.ps1`, `test-values.ps1`)
    or fail `internal`, so a build that reaches an ssh there fails the file. From v1.15
    `test-unmet-lease-platform-create.ps1`'s M15, which renews a `windows/amd64` lease, opts in in
    its own home, and `test-gpu.ps1` does in the home whose Windows leases it renews and touches.
    The operator, the keeper, the schemas and
    the box checks never run the lease CLI through the harness's program runner, so none of them
    changes; the keeper's A14 runs the real lease CLI itself and names its own stand-in
    ([v1.05-T01-S03's proof-of-life cases and plants](#v105-t01-s03s-proof-of-life-cases-and-plants)).
  - **The lease CLI, and only it, also gets `AGENTSPACE_AWS_CMD` set, from v1.12** (E1.12-T01-S01,
    #0502; D187, D188): `create`, `renew`, `touch` and every `--wait` ask the caller's AWS sign-in
    ([lease-api.md, The sign-in check](lease-api.md#the-sign-in-check)), and the harness points the
    AWS config at files that do not exist, so the default is a stand-in that answers a working sign-in
    ([`Get-ConformanceDefaultAws`](#the-harness)). The operator, the ProxyCommand and the keeper do
    not get it.
    - **A lease CLI case MUST NOT reach the real AWS CLI.** So the harness refuses, for
      `AGENTSPACE_CMD`'s program, an override of `AGENTSPACE_AWS_CMD` that is null, empty or only
      whitespace, since unset means the real CLI. A check MAY name another stand-in through
      `-Environment`, and its value wins.
    - **A check that starts the lease CLI by another route** (`Start-ConformanceProcess` with
      `Get-ConformanceChildEnvironment`) **MUST give it the same default**: R7 of
      `test-unmet-release-ends-connections.ps1` does, and the keeper's A14 names a stand-in of its
      own.
    - **A stand-in asked anything but `sts get-caller-identity --region <region> --output json`
      exits 1 and records it**, and `Remove-ConformanceHome` then reports FAIL,
      `The AWS stand-in was asked only for the sign-in check`, with the count.
    - **The stand-in's account ID is made up**, and no file of the harness or of a stand-in holds
      its twelve digits together, so that a search for it finds only what the program kept.
  - **A check that needs a `ready` host for a project calls `Add-ConformanceReadyHost` before its
    first `create`, and before any file map it compares.** A check whose `get` would start a run
    for a seeded project (a `pending` lease of a project with a `ready` host, D48) MUST name a
    stand-in, or clear the registry first with `Clear-ConformanceHosts`.
  - **From v0.08, every check that runs a keeper MUST set `AGENTSPACE_GUARD_CMD` to a stand-in in
    its home, and SHOULD set `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD` to
    tripwires as well** (architect, 2026-11-21, on v0.08-T01's pin P15; D56, D63). A keeper built
    by E0.08-T03-S03 starts a guard at its first watching pass, and with the variable unset that
    guard is the build's own `agentspace-operator.exe`. A throwaway home with no `hosts.json` still
    names the box, and the home's lease file has no live lease, so a guard that reached a real AWS
    CLI could stop Terry's real box. The keeper's crate tests MUST do the same before the start is
    built. This binds `conformance/keeper/`, the architect's runs of it, and any dev lead's run of
    `test-keeper.ps1` against a build.
  - **Every other `AGENTSPACE_*` variable the caller holds is removed**, so that a shell's own
    settings never reach the program.
  - **`PSModulePath` is removed.** A PowerShell 7 session's value carries PowerShell 7's own module
    folders, and Windows PowerShell 5.1, which ran the prototype's operator, then could not load its
    security module, so its `ca` failed. The Rust operator needs none of this, and the harness still
    removes the variable, so that no program inherits the session's.
- **A check MUST NOT read, write, list or hash the real `%USERPROFILE%\.agentspace`, the real
  `~/.ssh` or the real CA**, and the harness never gives one a path to them. Only a person or a
  verifier proving a run touched nothing lists them, before and after.
- **A check MUST NOT load prototype code** (D34). It reaches the program only through the harness.
- **A check MUST NOT run a program with `USERPROFILE` unset or empty** (architect, 2026-11-19, for
  E0.06-T04-S02), and the harness refuses that override. A conforming program stops there, but one
  that does not may fall back to Windows' own profile lookup and read Terry's real CA key, stack
  parameters or cache before any stand-in is reached, and isolation is what keeps his files safe.
  So the rules for an unset or empty `USERPROFILE` (operator.md, Command line; keeper.md, Streams
  and environment) are shown by each program's own tests, never from outside. `SystemRoot`'s are
  checked from outside, with `USERPROFILE` in the throwaway home.

#### The owner lock and the sweep

**RFC 2119 keywords, and the capitals are load-bearing** (E1.4-T04-S03, #0411, carrying #0403; D147
E3). A run killed from outside the repository (a gate's timeout, a stopped session) never reaches its
`finally`, so its home stays under `%TEMP%`. The owner lock tells such a home from one a live run is
using, and the sweep removes only the first.

- **A conformance home has one of two exact names, and only these:** the harness's,
  `agentspace-conformance-<12 hex>`, and the keeper suite's run folder,
  `agentspace-conformance-keeper-<32 hex>`, the hex in lower case. Each is matched by an anchored,
  case-sensitive pattern (`Test-ConformanceHomeForm`). Three home makers make them, each through
  `New-ConformanceHomeRoot`: `New-ConformanceHome`, `Initialize-KeeperRun` (`keeper-common.ps1`) and
  `New-WtHome` (`box/windows/tests/windows-test-common.ps1`). A folder with any other name, such as a
  check's own `agentspace-conformance-refusal-<12 hex>` or `agentspace-conformance-sweep-<12 hex>`, is
  not a home to the sweep.
- **Every home a run makes MUST hold an owner lock**, `agentspace-conformance.lock` in its root, made
  right after the root and before anything else is written in the home. **The run MUST create and open
  it in one call** (`FileMode` `CreateNew` with `FileShare` `None`), so no moment exists when the file
  is there and another process can open it, **and MUST keep it open for the run's whole life**, until
  its own removal of the home. Windows closes a killed process's handles, so a killed run's lock can be
  opened, and a live run's cannot. The handle is not inheritable, so no process the run starts holds it.
  The open locks are kept per process, so every runspace of the run sees them.
- **When the lock cannot be made, the run MUST fail with one fixed line**,
  `FAIL New-ConformanceHomeRoot: The home's owner lock could not be made, so the run stops; its own
  cleanup will remove the folder it made`, **and MUST stop there**: `New-ConformanceHomeRoot` counts the failure, throws and removes
  nothing itself, and no sweep removes anything for it.
- **The run MUST NOT leave behind the folder it made because its lock failed: its own removal MUST take
  it**, on its own path, with the same `Assert-ConformanceHomeRoot` checks at the call and the same
  retries as any end-of-run removal. That is D144 C10's end-of-run cleanup of the run's own folder, not a
  sweep, and "a name or an age MUST NOT remove anything" governs the sweep only. `New-ConformanceHome`
  and `New-WtHome` call `Remove-ConformanceHome` on the home before the throw goes on, and a keeper
  file's closing `Remove-KeeperRunHome` removes the folder `Initialize-KeeperRun` named. **Each MUST take
  only a root its own process made**: `New-ConformanceHomeRoot` records a root as this process's only
  once the root's `New-Item` has returned without an error, before its lock (`Test-ConformanceHomeMade`),
  and a root that is not recorded so is left. A folder that stays prints that removal's own `FAIL` line.
  **So only a run killed between making the folder and making its lock leaves a lock-less folder**, and
  the sweep leaves and counts it (below).
- **A root that already exists MUST NOT be recorded as the run's, nor removed by it, whatever the caller's
  `$ErrorActionPreference`.** A folder of the root's name can exist only as another run's home under a
  name that collided, and that home can be live. The root's `New-Item` MUST carry `-ErrorAction Stop`, and
  the root MUST be recorded only after it returns: without it, a caller that sets no `Stop` gets a
  non-terminating error, records the other run's home as its own, fails on that home's held lock, and its
  removal takes everything of that home but the lock. **The run MUST then fail with one fixed line**,
  `FAIL New-ConformanceHomeRoot: The home's root could not be made, or a folder of its name already
  exists, so the run stops and removes nothing`, **and MUST stop there**, removing nothing: the lock's
  `FAIL` line, which says its cleanup will remove a folder it made, would be untrue here.
- **A run's own removal empties its home while it holds the lock**, then releases the lock and removes
  the lock file and the root (`Remove-ConformanceHome`, `Remove-KeeperRunHome`), so no sweep takes a
  home while its owner removes it. A home whose lock could not be made has no lock to hold, and is
  removed by the same retries.
- **The sweep runs once per process, at the first home the run makes, before that home is made**
  (`Invoke-ConformanceRunSweep`, called by `New-ConformanceHomeRoot`):
  - **It MUST look only directly under the run's own `%TEMP%`, and only at folders whose names match one
    of the two exact forms.** It MUST NOT look at, open or remove anything else.
  - **It MUST remove a folder only when it opens that folder's lock file exclusively** (`FileShare`
    `None`), **and MUST hold the lock while it removes the folder's contents**; it then releases the lock
    and removes the lock file and the empty folder. Every delete goes through `Assert-ConformancePath`
    at the call, and the root's through `Assert-ConformanceHomeRoot`.
  - **A folder with no lock file MUST be left and counted, whatever its age**: it is a home made before
    this story, or one a run has made and not yet locked. **A name or an age MUST NOT remove anything**
    (D144 C10 holds).
  - **A junction or a symbolic link at the folder or anywhere inside it MUST NOT be followed**: the folder
    is refused by `Assert-ConformanceHomeRoot`, or by the sweep's walk, which reads names and attributes
    only and enters no reparse point, and is left and counted. Nothing in it is removed.
  - **A lock that cannot be opened MUST be left alone**, counted as held, and never fails the current
    run.
  - **A removal that fails partway MUST leave the rest**, the lock file included, so a later sweep can
    finish it, and is counted; it MUST NOT fail the current run's results.
- **What it prints:** one line, once per process, and only when a count is not zero:
  `Sweep: removed <n> leaked home(s); left <n> without a lock, <n> held, <n> refused and <n> not fully
  removed.` It holds counts only, never a path. A zero line is not printed because it would add a line
  to every check file's output and say nothing; a line that is printed is the record that something was
  removed or left. A sweep that stops on an error prints `Sweep: The sweep of leaked homes stopped
  early, and removed nothing more.` and fails nothing.
- **A check that reads or hashes every file of a home MUST skip the lock** (`Test-ConformanceHomeLockFile`),
  since its run holds it open with no sharing.
- **Shown by** `conformance/lease-cli/test-home-sweep.ps1` ([the lease CLI checks](#running-the-suite)),
  in a temp folder the check owns, never the process's own: a home of each form whose owner was stopped
  from outside is removed by a later sweep; a live run's home is left beside it; a lock-less folder made
  a second before is left and counted; two near misses with openable locks are left and not counted; two
  junction plants are refused; a removal held partway is counted and finished by a later sweep; and the
  count line's format. In a second temp folder of its own, it makes the lock's creation fail in each of
  the three home makers, each in a child process, by a folder put at the lock's exact path, so that the
  real `CreateNew` fails there: each run prints the fixed `FAIL` line and stops, the folder it made is
  gone when it ends, and a sweep after all three counts nothing, as one before them did. In a third, it
  makes a home of the harness's form with three marker files and holds its lock, and has `New-ConformanceHome`
  and `New-WtHome`, each in a child process that sets no `$ErrorActionPreference`, name their roots after
  it: the home is left whole with its lock held, each run prints the root's fixed `FAIL` line and throws,
  and neither records the root as made or locked. Its header names each result's one-edit plant, each of
  which fails at least the results it names, and the seams, which are in the child scripts alone.

### The shared mask

**`conformance/mask-common.ps1` is the suite's one mask** (E0.11-T05-S02, #0243). It defines
`ConvertTo-ConformanceMasked <text>`, which returns the text with the temp folder and the profile replaced by
`%TEMP%` and `%USERPROFILE%`, in their given, long and 8.3 short forms, in either slash direction, with doubled
backslashes and in Git Bash's `/c/...` form, without regard to case and longest first, and then the computer
name, the user name and the profile's last folder, long and short, replaced by `<literal>`. A null or empty
text gives an empty one. It reads each value from the environment of the case's own process when the harness
loads it, and writes none into a file (architect, 2026-11-26, for v0.11-T05, F1). It follows `scripts\live\mask.ps1`'s rules 1 and 2, reimplemented, since a
conformance file MUST NOT depend on a process tool.

- **It is dot-sourced once, by the harness, and every other folder reaches it through the harness**
  (architect, 2026-11-26, for v0.11-T05, N1): `conformance/lease-cli/harness.ps1` dot-sources it, and every
  lease CLI check dot-sources the harness; the operator's checks load `conformance/operator/helpers.ps1`,
  which dot-sources the harness; the keeper's checks load `conformance/keeper/keeper-common.ps1`, which
  dot-sources the harness. A check or a common file MUST NOT dot-source it a second time. The two
  `conformance/schemas/` checks run no program, and dot-source the harness for the mask alone
  (architect, 2026-11-26, for v0.11-T05, N3): their reasons quote `Test-Json`'s message about the
  repository's own schema and sample files, which can name a schema file's path, and a checkout can sit
  under the profile or the temp folder, so each `FAIL` line passes through the mask.
- **The harness MUST be loaded before a check moves its own process's `USERPROFILE`, `HOME` or `TEMP`**
  (architect, 2026-11-26, for v0.11-T05, F1). The mask builds its rules once, when the harness loads it, from
  the environment of that moment; rules built after such a move would mask the throwaway home and leave the
  real profile, its 8.3 short form included. Every common file loads the harness first, and the one check
  that moves its own process's environment, the keeper's, does so after it: `keeper-common.ps1`'s
  `New-CaseHome` calls `Set-CaseEnvironment`, which puts a case's child environment on the process.
- **Every failure or skip reason that quotes captured text MUST pass that text through
  `ConvertTo-ConformanceMasked` before it is printed**: a program's stdout or stderr, a field of a document a
  program printed, an exception's message, a line of a log, a record or a file a program wrote, and a
  stand-in's record of a program's calls. The mask MAY be applied where the text is quoted or where the
  reason is written, as `Complete-ConformanceCheck`, `Test-Cc`, `Add-CcResult` and the folders' problem
  writers do. A reason that quotes only spec text, a constant or a count needs no mask.
- **A text that is cut to a length MUST be masked before it is cut**, so that a cut never leaves part of a
  name unmasked (`Format-CcRun`, and each formatter below).
- **A file's own formatter MUST call the shared mask**, and MAY hide more around it (a home's root, a
  token, any other drive path as `<path>`): `ConvertTo-HpMasked` (`host-provision-common.ps1`),
  `Format-PeText`, `Format-VcText`, `Format-VkText`, `Format-TtText`, `ConvertTo-BdRedacted`,
  `Format-QuotedSpec` (`host-commands-common.ps1`), `Get-GdMasked` (`host-guard-common.ps1`), the keeper
  guard's `Format-Masked` and `Get-CeMaskedError` keep their names and call it. A new check MUST NOT add
  a mask of its own in its place.
- **Three common files are v0.12's** (E0.12-T04; the architect, 2026-11-26, for v0.12-T04, pins P11 and
  P17 of 2026-11-27). **Each is owned by the one story that wrote it, holds no case, and loads after its
  framework's own common file, never before it; none loads the mask again**, since its framework's file
  has loaded the harness:
  - **`conformance/operator/platform-common.ps1`** (functions prefixed `Pf`), for the shared and Linux
    operator files, `test-unmet-platform-*.ps1` ([the files](#v012s-planned-cases-for-the-shared-and-linux-parts)),
    each of which loads `host-commands-common.ps1`, `host-provision-common.ps1`, `host-guard-common.ps1` or
    `host-proxy-common.ps1` first. It loads `helpers.ps1` when no common file has, and so the harness. **Its reasons call
    `ConvertTo-ConformanceMasked` where they quote**, `Write-PfResult` and `Invoke-PfCase` among them.
  - **`conformance/operator/windows-common.ps1`** (prefix `Wn`), for the four
    `test-unmet-windows-*.ps1` files ([the files](#the-operators-windows-cases)). It loads
    `host-commands-common.ps1` when that has not loaded, and so `helpers.ps1` and the harness. **Its
    formatter is `Get-WnMasked`, one call of `Format-QuotedSpec`**, which calls the mask. It takes the
    place of the planned `host-windows-common.ps1`.
  - **`conformance/lease-cli/lease-platform-common.ps1`** (prefix `Lp`), for the four
    `test-unmet-lease-platform-*.ps1` files ([the files](#v012s-cases-of-the-lease-cli-and-the-keeper)).
    A file loads the harness, `lease-cli-common.ps1`, `lease-check-support.ps1` and `provision-standin.ps1`,
    and then this one, which **loads nothing itself**. **Its reasons call `ConvertTo-ConformanceMasked`
    where they quote.**
  - **No existing common file changed** (`host-commands-common.ps1`, `host-provision-common.ps1`,
    `host-guard-common.ps1` and `host-proxy-common.ps1` hold what they held at v0.11): the planned
    `-Platform` parameter on their seeding functions was not built, and the `Pf` and `Wn` functions seed a
    platform instead (pin P11).

### The program under test is untrusted

**The suite runs against builds other than the prototype, and a build under test can be wrong, so its output is data and never a path to act on.** The architect's rule, 2026-11-18:
- **A check MUST NOT trust the program's output to build a path.** A lease ID or a host alias read
  from a document MUST NOT be used to name a file until the document has passed its schema and
  the UUID and alias patterns (`lease.output.schema.json`), and then only through
  `Assert-ConformancePath`. In `lease-check-support.ps1`, `New-CcReadyLease` returns a document only
  when the run passed the whole success test, and `Get-CcLeaseDir` and `Get-CcAliasPath`, the only
  functions that build a lease's paths, refuse an ID or an alias that does not match and check the
  path.
- **Every delete and every write a lease CLI or operator check makes MUST call
  `Assert-ConformancePath` at the call**: `Remove-Item`, `Set-Content`, `Add-Content`, `Out-File`,
  `Export-Clixml`, `[IO.File]::Write*`, `New-Item`, `Copy-Item`, `Move-Item`, `Rename-Item`, and a
  `[IO.FileStream]` opened to create or hold a file. **At the call means as the path argument of that
  very call**, as in `Set-Content -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $p) ...`,
  so that no statement and no program run lies between the check and the write (E0.06-T04-S01, #0110
  point 1). A path asserted when it is assigned, and used a few lines later, is stale once a program has
  run in between, which can swap a folder for a junction: `test-unmet-release-released.ps1` asserted its
  paths, ran the program, and then copied to them. A call that moves or deletes a file through a path
  MUST check that path too, and a `Move-Item` MUST check both ends. A path that is outside the throwaway home
  makes the check throw, and the check reports FAIL. **No new function was needed**: the call is
  `Assert-ConformancePath` itself, used inline.
- **Two things are written without `Assert-ConformancePath`, and each is named** (#0110 point 2):
  - **The home's own root.** `New-ConformanceHome` creates it, and `Remove-ConformanceHome` and
    `New-ConformanceHome`'s cleanup delete it, through `Assert-ConformanceHomeRoot` at the call (a
    folder named `agentspace-conformance-*` directly under `%TEMP%`, and not a junction or a symbolic
    link). `Assert-ConformancePath` cannot guard its own reference, so this one check does. The
    root's owner lock is written through `Assert-ConformancePath` at the call, as the first thing in
    the root, and the sweep's deletes go through the same two checks
    ([The owner lock and the sweep](#the-owner-lock-and-the-sweep)). **The
    keeper suite's run folder is a root of the same kind** (`agentspace-conformance-keeper-<32 hex>`
    directly under `%TEMP%`): `Initialize-KeeperRun` creates it, through `New-ConformanceHomeRoot`,
    with its owner lock (D147 E3), and `Remove-KeeperRunHome`
    (`keeper-common.ps1`) deletes it, through `Assert-ConformanceHomeRoot` at the call, and every write
    under it goes through `Assert-ConformancePath` against a home object whose `Root` is that folder
    (`$runHome`). **Each keeper file MUST make the folder inside its `try` and MUST call
    `Remove-KeeperRunHome` in a `finally` that runs whatever its other closing steps threw** (D144 C10,
    #0391), so a throw from `Stop-RunProcesses` (R18) still removes the folder and still fails the file.
    The removal retries as `Remove-ConformanceHome` does (5 tries, 300 ms apart), and a folder that
    stays prints one `FAIL Remove-KeeperRunHome` line, its path masked, and counts as a failure of the
    file. It removes only the folder its run made, never one chosen by a name pattern or an age: one
    whose owner lock its run holds, emptied under the lock, or one its run made whose lock could not be
    made, which it MUST remove all the same (D147 E3). A folder its process did not make
    (`Test-ConformanceHomeMade`) is left. The sweep removes a folder another run made only when it can open that folder's lock, and never by a
    name pattern or an age alone (D144 C10 holds; D147 E3).
  - **A stand-in's own writes.** The `.cmd` stand-ins of `New-OperatorStandIn` and the ssh stand-in
    script of `test-unmet-push.ps1` log and record beside themselves, under the home's `standins`
    folder. They are programs outside agentspace that the check places, and a check does not make
    those writes.
- **Shown by an audit of the source, not of a run** (E0.06-T04-S01): every line of every file in
  `conformance/lease-cli/`, `conformance/operator/` and `conformance/keeper/`, as of this branch,
  that names a write verb (the calls above, and `Tee-Object`, `Clear-Content`, `Set-Acl`,
  `[IO.File]::Open`, `[IO.FileStream]`, `Delete`, `Replace`, `CopyTo`, `icacls`, `Start-Process
  -RedirectStandardOutput` and `-RedirectStandardError`, and a redirection to a file) carries
  `Assert-ConformancePath` or `Assert-ConformanceHomeRoot`, except the lines of these classes, each
  of which is not a write the check makes:
  - **The text of a stand-in** (the `.cmd` files and scripts the checks place, and their `>>` and
    `AppendAllText` lines), which writes beside itself when the stand-in runs.
  - **A read.** A stream or file opened for reading only (`FileAccess` `Read`), such as the keeper
    suite's reads of the log and the lock.
  - **A process variable.** `Remove-Item Env:\<name>` removes a variable of the check's own process,
    and no file.
  - **The harness's pipes.** `RedirectStandardInput`, `RedirectStandardOutput`, `RedirectStandardError`
    and `CopyToAsync` in `Invoke-ConformanceProgram` carry the program's output into memory.
  - **A length set on a stream the check just opened through the check** (`SetLength` in the keeper
    suite's rotation case), and **the working folder** (`[Environment]::CurrentDirectory` in
    `test-relative-folders.ps1`), after which the check itself makes no relative write.

  The search was first run against lines known to write, and found them (151 lines that carry an
  assert were found by the same pattern), so that a zero would not be believed blind. **E0.06-T04-S01
  extended it to the files that E0.06-T04-S02 and E0.06-T04-S03 added**, and to the keeper suite,
  which the first pass had not covered. The sites it changed, so that each write is the path argument
  of its own check and nothing runs between them: in `conformance/operator/`, `test-unmet-commands.ps1`
  (the ssh stand-in script's write) and `test-unmet-start-paths.ps1` (the stand-in folder's creation);
  in `conformance/lease-cli/`, `test-ca-public-key-words.ps1`, `test-relative-folders.ps1` and
  `test-lease-ignores-instance-cache.ps1`; in `conformance/keeper/`, every write and delete of
  `keeper-common.ps1` (the run folder's creation and copy, the case folders, `leases.json`, the
  record, the launch redirects of the keeper's output and error files, the fail stub), the lock,
  log and record sites of `test-keeper.ps1` and `test-unmet-holder-dies-mid-pass.ps1`, the run
  folder's removal in all four keeper files, and the checks that stood before the write in
  `test-holder-environment.ps1` and `test-unmet-launch-request-full-paths.ps1`. **#0110 points 1 and
  2 are done.**
- **A time the program printed is untrusted too.** A check MUST NOT wait for one, without a limit.
- **One path from the program's output is read outside the home: the default ProxyCommand's
  program** ([state.md, The alias file](state.md#the-alias-file)), which D8 puts beside the CLI's
  own executable, not in the home, so `Assert-ConformancePath` would refuse it. A check MAY only
  test that it is an existing file, and MUST first refuse it unless it is a full path on a local
  drive (`X:\...`) with no `.` or `..` step, no `\\?\` or other device prefix, no share, and no
  wildcard. It MUST NOT write, delete, run or list anything there, and MUST NOT quote the path in a
  failure reason. `Get-CcDefaultProxyProblems` in `lease-check-support.ps1` does this, and is the
  only code that does.
- **Shown by a run:** a program that prints a ready lease whose `id` and `host_alias` are
  `..\..\..\..\<folder>` and `..\..\..\..\<folder>\id_ed25519`, where the folder is a sibling of
  the home under `%TEMP%`, makes every check FAIL or refuse, and leaves the file in that folder
  untouched.

### The stand-in board and its credential

**RFC 2119 keywords again: these bind every board case** (E0.11-T01-S03, #0233; D86, D88, D89;
architect, 2026-11-25, for v0.11-T01, pins P8 and P9 with P2 and P17 to P19). **A case of `create --board <id> --epic <ticket>` reads
a stand-in board with a stand-in credential, and never Terry's board, receipt or token.** The
stand-in is a program outside agentspace, so it follows [What a conformance run
needs](#what-a-conformance-run-needs)'s rule for stubs: **it stands for localswim, which is the
caller's board and not a backend**, and it stands for nothing of agentspace's. T04 writes it
(`conformance/lease-cli/board-standin.ps1`, D89); **this section is its interface, and T04's writer
works from it and from [lease-api.md, The board read](lease-api.md#the-board-read) alone.**

#### The stand-in board

**One process serves one board's fixture on one loopback port, for one case.**
- **How it is started:** `pwsh -NoProfile -File conformance/lease-cli/board-standin.ps1 -Port <n>
  -Fixture <path> -Log <path> -Ready <path>`. The case starts it, with the harness's environment for
  the throwaway home (`Get-ConformanceChildEnvironment`, [The harness](#the-harness)), and every one
  of the three paths is a file inside the home, passed as the result of `Assert-ConformancePath` at
  the call that starts it. **The script reads the fixture and writes the log and the ready file, and
  nothing else, and it refuses a missing or unreadable fixture with exit 2 before it listens.** The
  case names the ready file with `-Ready`, since the script is not told the home (the dev lead's
  call on pin P8, which stands with the rulings of P17 to P19).
- **It listens on `127.0.0.1` and the port the case picks, and on no other address.** It MUST NOT
  bind `0.0.0.0`, `::` or any other address, so that no other machine can reach it, and it MUST NOT
  need elevation. **The case picks the port by binding port 0 on `127.0.0.1`, reading the port and
  closing the socket, and MUST NOT use a fixed port**, and above all not localswim's own, 8811
  (AGENTS.md, "The board"). **The stand-in MUST refuse to start when `-Port` is 8811**, with exit 2
  before it binds anything and without writing the ready file (pin P8). When the stand-in cannot
  bind the port it exits 2 without writing the ready file, and the case picks another port and
  starts it again, at most 3 times, and then FAILs.
- **The case knows it is listening from the ready file** (pin P8): **the stand-in MUST write the
  file only after its listener is bound** and accepts connections, holding its own PID in decimal
  and one LF, UTF-8 with no byte order mark. **The case waits for the file in a loop with a deadline
  of 30 seconds, never a fixed sleep, and FAILs when the PID is not the one it started**, or when
  the process exits first.
- **It is ended by the case, by its name and its PID, and nothing else is touched** (AGENTS.md; as
  every process a stand-in recorded is, [The harness](#the-harness)): in the case's `finally`, after
  checking that the process's creation time is the one recorded at its start. **It has no stop
  request**, since a request would be logged, and **it ends itself after 10 minutes** when no case
  has, so that a failed case leaves none running.
- **The fixture is one UTF-8 JSON file, and every member is defined:**

  | Member | Holds |
  |---|---|
  | `token` | A string, the stand-in token in the form the real reader checks (43 characters of `A-Z`, `a-z`, `0-9`, `-` and `_`), **drawn at random by the case for each run and never written in a file of the repository**, so that no value in a document or a sample can be mistaken for a real one. It sits in the fixture in the case's home and nowhere else. The stand-in compares it with each request's `Authorization: Bearer <token>`, and **MUST NOT log, print or answer it, and the case MUST NOT print it, a failing case's reason included** (pin P8) |
  | `boards` | An object. Each name is a board's ID, a version 4 UUID in lowercase (`--board` takes a UUIDv4 alone, pin P18), patterned to read as fake, such as `0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f`, and each value is `{"cards": {...}}`. An empty object is a stand-in that knows no board |
  | `boards.<id>.cards` | An object. Each name is a ticket in decimal digits with no leading zero, 1 to 9007199254740991, and each value is `{"revision": <integer 1 to 9007199254740991>, "archived": <boolean>, "description": <string>}`, each required |
  | `answer` | Optional, `null` when absent. `{"status": <integer 400 to 599>}` answers every request of any kind with that status and a localswim Problem document; `{"status": <integer 400 to 599>, "problem": false}` answers every request with that status and an empty body with no `Content-Type`, which is how a case gets a bare 404; `"hang"` reads each request and never answers it; `{"body_bytes": <n>, "chunked": <boolean>}` answers a ticket view of a known card with a body of exactly `n` bytes (the dev lead's call, which stands with the rulings of P17 to P19). **An `answer` of `{"status": ...}` or `"hang"` overrides every other reply**, so it covers the unknown-board and unknown-ticket answers too. **An `answer` of `{"body_bytes": <n>, "chunked": <boolean>}` applies to the ticket view of a known card alone** (the dev lead's call, 2026-11-25, for v0.11-T01): every other request, an unknown board or ticket, a `?view=summary` request and a request the `Authorization` check refuses among them, gets the reply it would get with `answer` `null` |

  **A fixture with another member, a missing required member, a value of another type or a board ID
  that is not a lowercase version 4 UUID is refused with exit 2**, so that a case's typo cannot make
  the stand-in answer something nobody meant.
- **Every path it serves carries localswim's API prefix, `/api/2026-11-10/`** (pin P17), as the
  lease CLI's requests do; a request for a path without it is logged and answered with a bare 404,
  an empty body with no `Content-Type`, so that a client that dropped the prefix reads `internal`
  and never an unknown board or ticket.
- **The ticket view** is `GET /api/2026-11-10/boards/<board>?view=ticket&ticket=<n>&include_prose=true`
  with `Authorization: Bearer <token>`, the request [lease-api.md](lease-api.md#the-board-read) gives. The
  stand-in answers 200 with `application/json` and **a whole `TicketInspection`**
  (localswim's `docs/openapi.yaml`, `readBoard`; its members
  `board_id`, `board_revision`, `card`, `relationships`, `parent`, `children` and `prose`, none
  missing), **with every part the client has no use for filled in**: `prose.comments` holds at least
  two comments, `relationships` at least one link, `parent` a card and `children` at least one card.
  The case shows by those that the client reads `card.revision`, `card.archived` and
  `prose.description` and ignores the rest (pin P1). **Each of those parts holds a marker string
  that the case looks for in the program's output and finds nowhere**, since a client that echoed a
  comment into an error would leak a card's prose. The stand-in:
  - **Takes the ticket as an integer, with leading zeros accepted**, as localswim does, and takes
    the board's ID in any case, **and logs the request's path and query exactly as received**, so a
    case shows what the client sent (the board's ID in lowercase, the ticket with no leading zero);
  - **Answers a board it does not know, and a ticket the board has no card of, 404** with
    `application/problem+json` and a Problem document (`type` `about:blank`, `status` 404, `code`
    `not_found`, a `request_id` and the other members localswim requires), **the same document for
    both**, as localswim's does ([lease-api.md, The board read](lease-api.md#the-board-read)); a
    client that tells the two apart does so by a second request. **A 404 counts as not found only
    with that body** (pin P17): **a case MUST show that a bare 404**, from a `{"status": 404,
    "problem": false}` fixture, **gives `internal`**, and neither `invalid_value` for `board` nor for
    `epic`;
  - **Answers `GET /api/2026-11-10/boards/<board>?view=summary` 200 for a board it knows**, with a
    JSON object holding the board's `id` and nothing the client may read, and 404 with the Problem
    document above for one it does not: pin P2's second request, made only after a 404 for the
    ticket view, so a refused read costs at most two GETs;
  - **Checks a request in this order, and answers the first check it fails** (the dev lead's call,
    2026-11-25, for v0.11-T01, ruled by the architect under pin P27): the method (405 for any but
    `GET`), then the `/api/2026-11-10/` prefix (a bare 404, with no Problem document), then
    `Authorization` (401), then the lookup of the board and the card (404 with the Problem
    document). So a `POST` to a path with no prefix is 405, and a `GET` with no prefix and no
    token is a bare 404;
  - **Answers a request with no `Authorization` header, or any value but `Bearer <token>`, 401** with
    a Problem document, and logs `auth=none` or `auth=wrong`. **It MUST check the header before it
    looks up the board or the card** (the dev lead's call, 2026-11-25, for v0.11-T01), as localswim
    does: a missing or wrong token answers 401 for an unknown board or ticket too, never 404, so a
    client that sent no token is never told whether the board exists;
  - **Answers every method but `GET` 405** with a Problem document (`method_not_allowed`) **and logs
    it**: `HEAD`, `OPTIONS`, `POST`, `PUT`, `PATCH`, `DELETE` and any other. **The case FAILs on any
    log line whose method is not `GET`** (D86: conformance MUST show that the board client sends
    nothing but GETs). Bot's token can write to a real board, and this is the only proof that the
    client's code has no path that does;
  - **Never follows, makes or accepts a redirect**, and answers no `Location` header;
  - **Answers a `{"status": 403}` and a `{"status": 401}` fixture** with the Problem document for
    that status, a `{"status": 500}` with a Problem document of `internal_error`, and any other
    status in the same way, so the case reaches each of pin P2's statuses (401 and 403 as
    "refused the credential", 400, 405, 406 and 5xx as "did not answer").
- **`"hang"` and the body past the bound:** a `"hang"` stand-in accepts the connection, reads the
  request, logs it and holds the connection open without a byte of answer until the case ends the
  process, so a case shows pin P2's 30-second timeout: the program's run MUST end within 60 seconds
  of its start, exit 1 with an `internal` error that names the host and port and nothing else, and
  **the case runs it with `Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD'` and a
  `-TimeoutSeconds` of 90**, since `Invoke-AgentspaceCli` takes no timeout and `harness.ps1` is not
  changed for it (above), so that a client with no
  timeout fails by `TimedOut` and is not mistaken for a slow pass. A `{"body_bytes": <n>, "chunked":
  <boolean>}` stand-in answers the ticket view of a card of its fixture with the card's whole
  document padded, by `prose.comments` entries each under the 4,194,304 characters localswim allows
  a comment, to exactly `n` bytes (a smaller `n` than the unpadded document is refused with exit 2),
  and sends it with a `Content-Length` of `n` when `chunked` is `false`, and in chunks with none when
  it is `true`. The cases of the bound are `n` = 67,108,864 and 67,108,865, each both ways (pin P1:
  the client reads at most 67,108,864 bytes, **counted as received**, so a declared length and a
  chunked body both show it), the first read as a good epic and the second refused as pin P1 says.
- **The log is one line per request, UTF-8, LF, written to the `-Log` path and flushed per line**
  (pin P8): `<METHOD> <path and query as received> auth=<ok|wrong|none>`, such as `GET
  /api/2026-11-10/boards/<board>?view=ticket&ticket=52&include_prose=true auth=ok`. **The token is
  compared and never logged or printed**, and neither is a header, a body or an address, **so that a
  log read by a case or printed in a failure reason holds nothing secret**. **A request the stand-in could not parse is
  logged as `INVALID - auth=none`**, and a connection that sent nothing is not logged. The case reads
  the log only after the program under test has exited, and **counts lines, never times**.
- **It is never a copy or a part of an installed program, of localswim, or of Windows' own HTTP
  server's configuration**: it is a script in `conformance/lease-cli/` that holds no request of the
  real board's and makes none. **It MUST NOT make an outbound connection of any kind.**
- **The stand-in as built, where the interface above is silent** (the dev lead, for v0.11-T04, pin P9;
  E0.11-T04-S01, #0239). **RFC 2119 keywords again.** `conformance/lease-cli/board-standin.ps1` makes each of
  these calls, none of which contradicts the interface, and a case MUST NOT depend on a call this list does
  not give:
  - **Its refusals are exit 2, before it listens and without a ready file**, and `-Port` is read first, so
    that 8811 is refused before the fixture is read, the log opened or anything bound. The others are an
    argument beyond the four, a `-Port` that is not a decimal from 1 to 65535, a missing `-Fixture`, `-Log` or
    `-Ready`, a fixture that is missing, unreadable or breaks the fixture's table, a log it cannot open and a
    port it cannot bind. **An `answer` of `"problem": true` is refused with exit 2 too**, since the fixture's
    table defines only `false`. **A reason goes to stderr and names a member or an argument, never a value or a
    path.** (the dev lead, for v0.11-T04, pin P9)
  - **It binds a plain TCP socket to `127.0.0.1` with exclusive use of the address**, never a `TcpListener`:
    on .NET 10 a `TcpListener` given `ExclusiveAddressUse` before it starts answers a null `Server` after
    it, which `Socket.Select` cannot take, and the stand-in's own self-test found it (23 of its first run's 46
    results failed). (`board-standin.ps1` as built, E0.11-T04-S01, #0239)
  - **It serves its connections from one loop, one request at a time**: each request is logged and flushed,
    then answered or held, before the next is read. Every answer carries `Connection: close`, and a
    connection is closed once the client has closed its side, or 5 seconds after its answer. A connection
    that sent nothing for 30 seconds is closed and not logged, and a request whose bytes stop for 10 seconds
    is read as far as it goes. **It ends itself, exit 0, 10 minutes after it starts**; **its self-test does not
    show that end, which is in the code alone.** (the dev lead, for v0.11-T04, pin P9)
  - **A request it cannot parse is answered 400**, a Problem document of code `invalid_request`, and logged
    `INVALID - auth=none`, **unless an `answer` overrides it**: an `answer` of `{"status": ...}` or `"hang"`
    overrides every reply, an unparsable request included. (the dev lead, for v0.11-T04, pin P9)
  - **A query the ticket view cannot use is answered 400 `invalid_request` too**, and it is read once the
    board is found, since an unknown board is a 404 first: **a missing or unknown `view`, a `ticket` that is
    not decimal digits, is zero or is past 9007199254740991, an `include_prose` that is neither `true` nor
    `false`, and a query name given twice.** **`view` and `include_prose` are read without regard to case**, as
    localswim's `docs/openapi.yaml` reads them. **A path under the prefix that is not `boards/<id>` is a 404
    with the Problem document of code `not_found`.** (the dev lead, for v0.11-T04, pin P9)
  - **A `405` carries `Allow: GET`, and a `HEAD` gets its answer's headers and no body.** **Each Problem
    document it makes, the 404's included, has a fresh `request_id` for each request.** (the dev lead, for v0.11-T04, pin P9)
  - **It opens the log in append mode, so that the file is created empty when it is absent**, and **it
    overwrites the ready file** when one is there. (the dev lead, for v0.11-T04, pin P9)
  - **A method or a request target that holds the token's text, raw or percent-decoded, is logged as
    `[token-withheld]` in its place**, so that a client that put the token in a URL is caught by the line and
    the token is still never logged. The `Authorization` value is compared while the request is parsed and kept
    in no variable past that; only `ok`, `wrong` or `none` is. (`board-standin.ps1` as built, E0.11-T04-S01, #0239)
  - **Every string of the ticket view that a client has no use for begins `STANDIN-MARKER-`**: the card's
    title, the lane, owner and priority labels of every card, each comment's text, and the title of each
    relationship, the parent and each child. **Each marker ends with a tag of the board ID's first 8
    characters and the ticket**, and the numbers of comments (2 to 4), relationships (1 or 2) and children (1
    or 2) follow the ticket, so that two cards of the same revision, archived flag and description on two
    boards, or under two tickets, differ in every member the client ignores. **`prose` is present only for
    `include_prose=true`**, as localswim's is, **except that a `{"body_bytes": <n>, "chunked": <boolean>}`
    answer's padded ticket view always includes it**, and `prose.description` is the fixture's description
    exactly as its JSON text writes it. (the dev lead, for v0.11-T04, pin P9)
  - **A `{"body_bytes": <n>, "chunked": <boolean>}` answer pads the document**, streamed, by lengthening the
    last comment's text when the gap is smaller than one more comment, and otherwise by adding comments of
    `x` text, each under 4,000,000 characters; an `n` smaller than any card's unpadded document is refused
    with exit 2 at the start. (`board-standin.ps1` as built, E0.11-T04-S01, #0239)
- **A stand-in's own host caches under the home are not a change to the home** (the architect, 2026-11-26,
  for v0.11-T04, pin P13). **The stand-in is a `pwsh` process started under the case's moved home, and
  PowerShell writes startup caches under `home\AppData\Local\Microsoft\PowerShell\` of the home's root when it
  first runs, at a time of its own.** A check that a refused run, or any run, left the home as it was MUST NOT
  count a file or folder under that path as a change, and **MUST exclude exactly that path and no other**: a
  check MUST NOT exclude by a file name, a pattern or a wider folder, since the same check MUST still see
  every other file the program under test wrote.

#### The stand-in credential

**The credential is what the lease CLI reads for the one request, as localswim's receipt and
`bot.json` ([operator.md, The receipt](operator.md#the-receipt), [The Bot
credential](operator.md#the-bot-credential); localswim's `docs/windows-operations.md`), and the case
writes both into its throwaway home**, each through `Assert-ConformancePath`, as the shapes
`agentspace-push`'s reader parses (`receipt_path`, `parse_receipt`, `credential_path` and
`read_token`):
- **The receipt is `<home>\AppData\Local\localswim-v2\service.json`**, where the lease CLI looks for
  it, because **the harness gives every program it starts `LOCALAPPDATA` set to `home\AppData\Local`**
  ([The harness](#the-harness), "Every program the harness starts gets the same environment"). It is
  one UTF-8 JSON object, with no byte order mark, with `base` `http://127.0.0.1:<port>` (the stand-in's
  port, with no trailing slash) and `credential_directory` the full path of a folder inside the home,
  `<home>\AppData\Local\localswim-v2\credentials`. **A case MAY add a member the reader ignores**
  (localswim's receipt holds others), to show that it is ignored.
- **`bot.json` is `<credential_directory>\bot.json`**, one UTF-8 JSON object with exactly the four
  members `format` (`localswim-credential`), `format_version` (the integer `1`), `role` (`bot`) and
  `token_dpapi_hex`: **the fixture's token, protected with DPAPI in user scope with no entropy, for the
  Windows user the case runs as**, as lowercase hex. The case makes the blob in its own process, with
  `ConvertTo-SecureString -AsPlainText -Force` on the token and `ConvertFrom-SecureString`, which
  writes the hex of a user-scope blob whose plaintext is the token in UTF-16LE, **the form the real
  reader decrypts and checks**. **The token is read from the fixture's object in the case's memory
  and is never a command argument** (AGENTS.md, "The board"), and a case's failure reason names a
  member or a count, never the token's value or a decrypted byte.
- **A preflight shows that DPAPI works under the moved home, before the first board case runs.**
  Windows may find a user's DPAPI key through the profile, and the harness moves `USERPROFILE` and
  `APPDATA` for every child. The preflight protects a random string in the case's process and
  decrypts it in a `pwsh` child started with the harness's environment, and prints nothing of either.
  **When it fails, every board case that needs a token is reported SKIPPED with the reason, and a run
  with any skip is incomplete, never passed** ([Running the suite](#running-the-suite); the dev
  lead's call, which stands with the rulings of P17 to P19); the cases of a missing or unreadable
  credential do not need one and still run.
- **The cases of the receipt itself, each answered `internal` by the lease CLI, in agentspace's own
  words** (D86, #0041), **with the stand-in listening throughout and its log empty after the run**,
  which shows that **no request was made, and so the token reached nobody**:
  - **No receipt**, and **a folder at the receipt's path**, and an empty file, and one that is not
    JSON, and one holding `credential_directory` twice, or none.
  - **A `base` that is not `http://127.0.0.1:<port>`**, the one form `agentspace-push`'s
    `parse_receipt` accepts (pin P19), each refused before any request as `internal`, its message
    naming no URL: `http://localhost:<port>` (P19 withdrew `localhost` from D89), `https` in place
    of `http`, a host that is a name (`board.invalid`, a name that never resolves, so a client that
    connected would reach nobody), `127.0.0.2`, `[::1]`, a user name before the host
    (`user@127.0.0.1`), a trailing slash or a path, a port of 0, of 65536, with a leading zero or
    with a letter, and a `base` that is not a string. **No case uses a routable address**, and no
    name but `localhost`, which resolves only to the laptop itself, so that a build that wrongly
    connected would still send the token nowhere but the laptop. **The `localhost` case's port is
    the stand-in's own**, so that a build that wrongly accepted it would reach the stand-in, log a
    line, and FAIL on the log that MUST be empty.
  - **A receipt with no `base`**, which `agentspace-push` allows and D86's read cannot use.
  - **`credential_directory` naming a folder with no `bot.json`**, a `bot.json` that is a folder, an
    empty file, not JSON, with a fifth member, with `role` `human`, with `format_version` `1.0` or
    `"1"`, with `token_dpapi_hex` holding odd or non-hex digits, or a blob that DPAPI refuses (a
    DPAPI header followed by zero bytes, as localswim's own examples are), or one that decrypts to a
    string that is not 43 base64url characters.
  - **Each of these is answered with the same `internal` error shape, naming no path, no URL beyond
    a host and port, and no token** ([lease-api.md, The board read](lease-api.md#the-board-read)), and
    leaves no lease and no file changed in the home.
- **The credential is the receipt's alone**: a case sets `LOCALSWIM_URL` to another loopback port,
  where nothing listens, and `LOCALSWIM_TOKEN` to another value, and the read still reaches the
  stand-in with the credential's token (`auth=ok`), since no other variable changes the contract
  ([lease-api.md, Environment](lease-api.md#environment)). **Every other board case removes the
  caller's `LOCALSWIM_*` variables** with `-Environment`, each name set to `$null`, found by listing
  the case's own process's names that start `LOCALSWIM_`, because the harness removes only
  `AGENTSPACE_*` ones, and a build that wrongly read one would reach Terry's real board.

#### What a board case never reads

**A case MUST NOT read, write, list, hash or connect to anything of Terry's board** (D86, D88;
AGENTS.md, "Terry's real files in a review": "isolation is enough"):
- **It MUST NOT read his receipt, his credential or `%LOCALAPPDATA%\localswim-v2`**, by any path, and
  MUST NOT start `localswim.exe` or the board's service, read a `LOCALSWIM_*` variable's value, or
  run his board watcher. **It builds every path it reads or writes from the throwaway home's own
  object** (`New-ConformanceHome`'s `UserProfile` and the folders under it, held in a variable
  that is never named `$home`, which is PowerShell's own `$HOME` in any case), **never from its own process's
  `LOCALAPPDATA`, `APPDATA` or `USERPROFILE`**, which are the real ones: the harness points only the
  programs it starts.
- **It MUST NOT connect to any port it did not open.** The only address a case or a program under
  test connects to is the stand-in's `127.0.0.1:<port>`, and the receipt the case writes names no
  other. A case never probes a port, never reads a port from a file of Terry's and never uses 8811.
- **It MUST NOT print a token**: not the fixture's, not a decrypted one, not a header, and not in a
  failure reason (AGENTS.md, "A test MUST NOT print, log or format the values of an environment it
  captured"). It reports by a name or a count.
- **How a review confirms it is isolation, never a snapshot.** The reviewer checks that **every write
  and delete of a board case goes through `Assert-ConformancePath` at the call**, as the audit
  of [The program under test is untrusted](#the-program-under-test-is-untrusted) does, and the
  stand-in's own writes are the log and the ready file at the paths the case gave. The reviewer
  searches `conformance/` for `localswim-v2`, `LOCALAPPDATA`, `localswim.exe`, `LOCALSWIM_` and `8811`,
  **after running the same search against lines known to hold each, so that a zero is not believed
  blind**, and finds `localswim-v2` only in a path built from the home's object, `LOCALAPPDATA` only as
  the harness's own assignment, and `LOCALSWIM_` only in the case that sets and removes them. The
  reviewer never lists, reads or hashes Terry's real `%LOCALAPPDATA%\localswim-v2` as a proof.

#### What the board cases MUST show

**These are T04's case writers' list** (D86, D88; each result's name starts with the spec section it
enforces, as every result's does):
1. **Each refusal of the board read, with its error code and its `field`**
   ([lease-api.md, The board read](lease-api.md#the-board-read), [Exit codes and
   errors](lease-api.md#exit-codes-and-errors)), each from the stand-in or the credential and each
   with the message the spec gives, byte for byte. The messages below are the architect's rulings
   (pins P11 and P13), quoted for the case writer; lease-api.md owns them, and where the two differ
   lease-api.md wins and this list is the bug:
   - `--board` not a UUIDv4, a UUID of another version included, refused before any request (pin
     P18), and a board the stand-in does not know, `No board of ID '<value>' that agentspace can
     read.` (pin P13), each `invalid_value` for `board`;
   - `--epic` not a ticket number; a ticket the board has no card of, `No card of ticket '<value>' on
     board '<board>'. Give the epic's ticket number, as in '52'.`; and an archived card, `Epic
     '<value>' is archived. Name an epic that is being worked.` (pin P11), each `invalid_value` for
     `epic`;
   - No block, two or more blocks, a malformed fence, a block never closed, and a document
     `agentspace-plan` refuses, from a description in the fixture, each `invalid_value` for `epic`
     with `Epic '<value>' carries no usable plan: <why>.`, its `<why>` as the spec gives it (pin
     P11; [lease-api.md, The plan block](lease-api.md#the-plan-block));
   - `--turn` naming no turn of the epic's plan (`invalid_value` for `turn`);
   - A board that answers 401, 403, 400, 405, 406 or 500, a bare 404 with no Problem document (pin
     P17), one that hangs past the timeout, and a body past pin P1's bound (the last
     `invalid_value` for `epic` with `Epic '<value>' carries no usable plan: <why>.`, the others
     `internal`), each answered in agentspace's own words: **no token, no URL beyond the host and
     port, no path** (#0041);
   - The receipt and credential cases above, each `internal`, the `localhost` base among them (pin
     P19).
2. **The number of requests.** **One GET for a good epic**, whose log line is exactly the request
   [lease-api.md](lease-api.md#the-board-read) gives with `auth=ok`; **a ticket the board has no card
   of, and a board it does not know, each two lines** (the ticket view and then `?view=summary`,
   both under `/api/2026-11-10/`, pins P2 and P17), **and no more**; **a bare 404 one line**, since
   only a Problem document of code `not_found` leads to the second; **a refusal before any request** (a bad `--board`,
   `--epic`, `--turn` form, a usage conflict, a bad receipt or credential) **none**. A refusal of the
   epic reads the card once and never again, so a lease the case makes twice makes two good reads and
   not more.
3. **No other method was sent.** In every board case, the log holds no line whose method is not `GET`,
   whatever the case, and **a control proves the check can see one**: a planted line the case writes
   into a copy of the log, or a request the case itself sends to the stand-in with `POST`, which the
   stand-in answers 405 and logs, makes the same check FAIL. **A checker is proven to fail on a
   planted value before its pass is believed.**
4. **The token reached the stand-in, and appears nowhere else.** The log's line has `auth=ok`, which
   shows the stand-in compared the credential's token with the fixture's. **The token's value then
   appears in no stdout or stderr of any run of the program under test, no error document, no file
   under the throwaway home but `bot.json`'s blob and the fixture** (a search of every file of the home
   for the token's text and for its UTF-16LE bytes, with the fixture and the case's own files
   left out, and the search proven on a planted copy), **no log line and no lease state file**
   ([state.md](state.md#the-lease-state-file)), and **the program's own command line carries it
   nowhere** (the case starts it through the harness with the arguments the spec gives).
5. **The client reads three members and nothing else.** The markers in `prose.comments`,
   `relationships`, `parent` and `children` appear in no output, and **a card whose ignored members
   are changed gives the same result**, since a client that read one would differ.
6. **A board lease and the same plan given through `--plan` give the same size, `sized_for` and
   TTL** (D85, D86): the fixture's description holds the block built from the plan file the case
   also gives `--plan`, and the two printed documents are compared member by member. `size` and
   `sized_for` on an `unsatisfiable` lease for a project listed for another platform alone need no host,
   and the TTL is
   `expires_at` minus `created_at` of a lease that is `ready` on a seeded host, **for `--turn` given
   and for none given** (D84, D85; pin P10).
7. **`--board` and `--epic` with `--plan` or `--size`, and the other usage cases of pin P4**,
   the program refuses them before any request. **A case with no stand-in running could not show
   that none was made, so each of these cases starts one and finds its log empty.**

**What no case shows:** that the real board answers as the stand-in does. D88's live check shows it
once, after the install, with one GET that reads #0052.

### What the first run proved

**It answers [open question 3](#open-questions).** On 2026-11-18, on the laptop, with `USERPROFILE`
set to a new folder under `%TEMP%` (the OpenSSH client still finds the real home through the
account, so the real profile is not unreachable), the operator's
`ca` made a CA there and exited 0, a second `ca` exited 0 and changed nothing, and a ready
`lease create` then issued a lease, wrote its alias file and its credential under that home, and
printed a document that validates.

## The sorting

**History (E0.06-T06-S01, 2026-11-20): this section and the ones under it describe the prototype's
checks as they were before the prototype was removed.** The `scripts/` files they name no longer
exist, except `scripts/check-forward-release.ps1`.

### The summary

**Eleven suites and checks were sorted, and the keeper's stub with its suite.** Only the keeper
suite and the process half of the lease CLI suite are conformance in method and nearly movable
today. Both already drive a separate process through documented flags, and the keeper suite
already keeps each case's state in a throwaway folder.

| File | Class | The reason, in one line | Real folders it touches today |
|---|---|---|---|
| `test-lease-cli.ps1` | Mixed: the process half is conformance in method, the in-process half is prototype code | The second half dot-sources the state script. **Its process half is moved** to `conformance/lease-cli/` (#0084): `test-help.ps1`, `test-usage-errors.ps1` and `test-values.ps1` | None |
| `test-lease-cmd-create-get.ps1` | Conformance in method, **moved** to `conformance/lease-cli/test-create-get.ps1` (#0084) | The credential step had no root override. The moved check runs in a throwaway `USERPROFILE` with a throwaway CA, and the script in `scripts/` stays until the rewrite replaces it | The script in `scripts/` still: the real CA (signs with it), the real `leases` folder (written, removed), `~/.ssh` (hashed). The moved check: none |
| `test-lease-cmd-renew-release-list.ps1` | Prototype code as it stands; its checks are conformance in method | It dot-sources the driver to make each ready lease. **Renew and release are rewritten** in `conformance/lease-cli/test-lease-cmd-renew-release.ps1` (E0.04-T03-S03); `list` is E0.04-T03-S01's | The same as the line above |
| `test-lease-credential.ps1` | Prototype code | It dot-sources the credential script and calls its function. **Its certificate and key checks are rewritten** in `conformance/lease-cli/test-lease-certificate.ps1`; two checks are not movable (a bad ID and a second issue for one ID) | The real CA (signs with it), the real `leases` folder (written, removed) |
| `test-lease-renew-release.ps1` | Prototype code | It dot-sources the credential and alias scripts. **Its renew and release checks are rewritten** in `test-lease-cmd-renew-release.ps1`, and its certificate checks in `test-lease-certificate.ps1`; "no `renew-*` file is left" is now "the lease folder holds the three files" | The same as the line above |
| `test-lease-alias.ps1` | Prototype code | It dot-sources the alias script and calls five functions. **Its config, alias file and `ssh -G` checks are rewritten** in `conformance/lease-cli/test-lease-alias-file.ps1`; the alias-name acceptances, the short-ID collision and the internal calls are not movable | A throwaway subfolder inside the real `%USERPROFILE%\.agentspace` |
| `test-lease-driver.ps1` | Prototype code | It dot-sources the driver, reads its source text and a variable. **Its unsatisfiable, failed-alias and no-driver-name checks are rewritten** in `conformance/lease-cli/test-lease-driver-outcomes.ps1`; the registration checks stay prototype code | The real CA (signs with it), the real `leases` folder (written, removed), `~/.ssh` (hashed) |
| `test-schemas.ps1` | Neither; moved to `conformance/schemas/test-schemas.ps1` (E0.04-T03-S02) | No program is driven and no prototype code is loaded | None |
| `test-push-localswim.ps1` | Prototype code, except its alias and ProxyCommand refusals, **moved** to `conformance/operator/` (E0.04-T03-S02) | It extracts five functions from the operator's syntax tree and sets its variables; its process checks run a copied operator and an edited `ssh-proxy.cmd` beside a stand-in operator. The script in `scripts/` is unchanged and keeps passing, and the push's checks stay in it until a build meets the seam ([The operator and the token push](#the-operator-and-the-token-push)) | None (everything is under `%TEMP%`) |
| `test-board-holder.ps1`, with `test-board-holder-stub.cmd` | Its 41 process cases are rewritten and moved to `conformance/keeper/test-keeper.ps1`, with a stub of its own and shared helpers in `keeper-common.ps1` (E0.04-T03-S02); its three installer cases stay here as prototype code. #0068, which it never checked, has its own file, `conformance/keeper/test-unmet-holder-dies-mid-pass.ps1`, expected to fail against the prototype | It named its keeper by a path parameter, and one installer case reads the real scheduled task | The real keeper task (read only, one installer case, which stays in `scripts/`) |
| `check-forward-release.ps1` | Neither | A live check of the box, not a suite | The real box, through a ready lease's alias |

**Five suites write lease folders under the real `%USERPROFILE%\.agentspace\leases` and sign each
lease's key with the real CA:** `test-lease-cmd-create-get.ps1`,
`test-lease-cmd-renew-release-list.ps1`, `test-lease-credential.ps1`,
`test-lease-renew-release.ps1` and `test-lease-driver.ps1`. Each removes its folders in a
`finally`, but a run that is killed leaves them. `test-lease-alias.ps1` writes a throwaway
subfolder directly under the real `%USERPROFILE%\.agentspace`. A conformance version MUST NOT do
either.

### The lease CLI suites

**What they load, and which interface they drive.** Every suite below reads `docs\lease-api.md`
or `schemas\` at most, which are spec artifacts and allowed.

#### `scripts/test-lease-cli.ps1` (about 450 lines): mixed

- **Moved by E0.04-T03-S01 (#0084): the process half.** The first three groups in the table below
  are `conformance/lease-cli/test-help.ps1` (30 checks), `test-usage-errors.ps1` (71) and
  `test-values.ps1` (59, with the error schema's refusal of a line feed, which now also needs the
  program's own error to validate, so that it fails against a program that prints nothing). They
  keep one entry point, the program under test, and drop the `pwsh -File` one. The script in
  `scripts/` is unchanged and keeps passing ([The remaining work](#the-remaining-work)).
  - **One check was not moved, because the prototype does not meet it:** a project value with a line
    feed in it, passed through `bin\agentspace.cmd`, reaches the CLI cut at the line feed, since `cmd`
    ends an argument there. The check that exists in the old script runs the CLI directly instead
    ([lease-api.md](lease-api.md#the-program), #0083; [The gaps](#the-gaps)).
- **Drives:** In its first half, the lease CLI as a separate process, through `bin\agentspace.cmd`
  and through `pwsh -NoProfile -File scripts\lease-cli.ps1`, capturing stdout, stderr and the
  exit code as bytes.
- **Loads:** In its second half, `scripts\lease-state.ps1`, by dot-source, and child `pwsh`
  processes that dot-source it for a race.
- **Stubs:** None for programs. It sets the three documented variables, `AGENTSPACE_STATE_DIR`,
  `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND`, to throwaway values.
- **Folders:** Throwaway only. No check places a lease.

| Group of checks | Count | Class | What moving it takes |
|---|---|---|---|
| The doc has 7 help blocks; `--help` and `-h` at 7 levels through both entry points; `--help` in odd positions | About 40 | Conformance in method | Already a process run. Keep one entry point, the program under test, and drop the second |
| Usage errors, including usage-before-value ordering | About 25 | Conformance in method | Already a process run |
| `invalid_value` and `out_of_range` through the CLI | About 17 | Conformance in method | Already a process run |
| The error schema refuses a message with a line feed | 1 | Conformance, no program | Moves as it is |
| The normalizers: the accept and refuse tables for lease ID, project, platform, profile, size, TTL and state filter | About 190 | Prototype code (calls its functions) | The tables are spec data and carry over as probes through the CLI: a refusal on `lease get`, `list`, `create` and `renew`, and an acceptance echoed by an unsatisfiable `create` (a size no profile has, so no credential is issued and no CA is needed) or by `not_found` on an unknown ID |
| The time helpers (3) | 3 | Prototype code | Observable as `created_at` in a `create` output: UTC and whole seconds |
| The state file: location, compact JSON with one line feed, no BOM, schema-valid, round-trips, times stay strings, `driver` never printed, the six record states map to `pending`, `ready`, `expired`, `released`, `released`, `unsatisfiable` | About 25 | Prototype code | Seed `leases.json` by hand, then `get` and `list` each record, and read the file after an unsatisfiable `create`. Needs [docs/state.md](state.md#the-lease-state-file) to document the file |
| A failed update changes nothing; no temporary file is left; an invalid file reads as `internal`; a lease error inside an update reaches the caller | 6 | Prototype code | Partly: "invalid file is `internal`" and "a failed write changes nothing" through `get` on a seeded bad file and a `create` with `leases.json` made a folder. The in-process error plumbing cannot |
| A ready lease is `expired` at its `expires_at` second and `ready` one second before | 1 | Prototype code | Not movable: it needs a clock the check controls |
| Three writers of 5 records and one reader, in parallel | 2 | Prototype code (child processes dot-source the state script) | Three parallel loops of unsatisfiable `create` and a loop of `list`. A conformance check: [lease-api.md](lease-api.md#concurrency-and-atomicity) requires commands to be safe under concurrent processes ([state.md](state.md#concurrency)) |

#### `scripts/test-lease-cmd-create-get.ps1` (about 200 lines): conformance in method, moved

- **Moved by E0.04-T03-S01 (#0084)** to `conformance/lease-cli/test-create-get.ps1` (39 checks),
  with `list` made from `create`-made seeds in `test-list.ps1` (32). They run in a throwaway
  `USERPROFILE` with a throwaway CA ([Running the suite](#running-the-suite)), read the program from
  `AGENTSPACE_CMD`, and hash nothing of the real `~/.ssh`. The script in `scripts/` below is
  unchanged. The moved check runs the failed write with a separate state folder and ssh folder for
  that one run, both inside the home.
- **Drives:** `lease create` and `lease get`, each as a separate process through
  `pwsh -NoProfile -File scripts\lease-cli.ps1`. It dot-sources nothing.
- **Reads:** Files the specs name: the state file, the alias file, `id_ed25519`,
  `id_ed25519-cert.pub`, and `ssh-keygen -L` on the certificate.
- **Why it could not move before:** The credential step has no root override. It signs with the real CA and
  writes each lease's folder under the real `%USERPROFILE%\.agentspace\leases`, removed in a
  `finally`. It also hashes Terry's real `~/.ssh` before and after. It names `ssh-keygen` by a
  full path, which is allowed, because that program is outside agentspace.
- **About 30 checks:** A ready lease, TTL, an uppercase ID, unsatisfiable, a tolerant command
  line, a failed write after the credential is placed, `not_found`, expiry reading as `expired`,
  and the state file.
- **What moving it took:** A throwaway `USERPROFILE` with a throwaway CA, the program read from
  `AGENTSPACE_CMD`, and no hashing of the real `~/.ssh`.

#### `scripts/test-lease-cmd-renew-release-list.ps1` (about 330 lines): prototype code as it stands

- **Drives:** `lease renew`, `release` and `list` as separate processes.
- **Loads:** `scripts\lease-driver.ps1`, by dot-source, and calls the driver's place operation
  inside its own process to make each ready lease: the credential and the alias, with no record.
  It then writes the records into `leases.json` by hand.
- **Folders:** A throwaway state folder and ssh folder, plus the real CA (signs with it) and the real
  `leases` folder (written, removed). It hashes the real `~/.ssh`.
- **About 65 checks, all conformance in method but for that one setup helper:** `list` (filters,
  order by `created_at` then `id`, `{"leases":[]}`), `renew` (certificate replaced, key
  byte-identical, `expires_at`, `ttl_seconds`, refusals by state) and `release` (folder and alias
  removed, idempotent, a result per state).
- **What moving it takes:** Seed the ready leases with `lease create` against the throwaway
  `USERPROFILE`, then edit `created_at` and `expires_at` in the state file, as it does for the
  other records already.

#### `scripts/test-lease-credential.ps1`, `test-lease-renew-release.ps1`: prototype code

- **Load:** `scripts\lease-credential.ps1`, and through it `scripts\lease-alias.ps1`, by
  dot-source. They call the credential steps of `scripts\lease-credential.ps1` inside their own
  process, with no CLI and no record: issue a lease's key and certificate for an ID they choose,
  sign a new certificate for it, and delete its folder.
- **Folders:** The real CA (signs with it), and a lease folder under the real `leases` folder (removed
  at the end).

| Group of checks | Class | What moving it takes |
|---|---|---|
| The certificate: type, Key ID equals the lease ID, principal `ubuntu`, validity window equals the TTL, no critical options, extensions exactly `permit-pty` and `permit-port-forwarding`, signing CA is the agentspace CA, the key has no passphrase | Prototype code | Read the certificate that a ready `create` leaves in the lease's folder |
| Renew keeps the key's bytes and fingerprint, writes a new window; a second renew has its own window; release removes the alias file and the lease folder and leaves `config` byte-identical; a second release changes nothing | Prototype code | Through `create`, `renew` and `release` |
| A bad lease ID is refused by the credential step; a second issue for the same ID is refused | Prototype code | Not movable: the CLI never accepts a caller-chosen ID |
| No `renew-*` temporary file is left | Prototype code | Only as "the lease folder holds only what [docs/state.md](state.md#a-leases-credential) lists", if it lists them |
| Renew of a lease with no key throws and creates no folder | Prototype code | Not movable: it needs a `ready` record with no folder, and the CLI contract does not say what happens then (a gap in the spec, not a check to carry) |

#### `scripts/test-lease-alias.ps1` (about 190 lines): prototype code

- **Loads:** `scripts\lease-alias.ps1`, by dot-source, and calls five of its steps inside its own
  process: one that forms an alias from a project and an ID, one that tests an alias's form, one
  that makes sure of the `Include` line, one that writes an alias file, and one that removes it.
  It sets a variable of the prototype's to a fake repo, so that the default ProxyCommand names it.
- **Stubs:** None. `ssh.exe -G -F <alias file> <alias>` is the oracle, a program outside agentspace.
- **Folders:** A throwaway folder directly under the real `%USERPROFILE%\.agentspace`, removed in a
  `finally`. It never reads or writes the real `~/.ssh`.

| Group of checks | Count | What moving it takes |
|---|---|---|
| The alias name is `agentspace-<project>-<first 8 hex>`, lowercase; a non-UUID and a UUIDv1 refused; `..\x` refused; U+0130 and U+212A refused | 6 | Partly: the refusals are the normalizer probes above, and the name is visible in a ready `create` |
| The alias-name test accepts 3 values and refuses 8 | 11 | The refusals through the operator's `up -Alias <bad>` (see [the operator](#the-operator-and-the-token-push)). The three acceptances cannot be shown without reaching AWS |
| The `Include` line on LF, CRLF and BOM configs; a missing config; a second run changes nothing; the backup equals the original; a misplaced `Include` is refused | 9 | Prepare `AGENTSPACE_SSH_DIR` with each config shape, run a ready `create`, compare the config bytes |
| The alias file's bytes (no BOM, LF only, a comment line, no `ClearAllForwardings`, the folder holds only the file) and what `ssh -G` shows (user, identity, certificate, `identitiesonly`, `hostkeyalias agentspace`, strict host key checking, the proxy command, both remote forwards) | About 17 | From the alias file a ready `create` writes. "Set again changes nothing" has no CLI equivalent and is dropped; the comment line's naming of the prototype's script is replaced by "starts with a comment naming the lease ID" |
| The default ProxyCommand ends with the literal alias and has no `%n`; its path is `<repo>\scripts\ssh-proxy.cmd` | 3 | Done in `test-lease-alias-file.ps1`, by leaving `AGENTSPACE_PROXY_COMMAND` unset. The path is the prototype's layout, and is checked instead as D8 makes it checkable: the full path of a program that exists, run through `cmd.exe /d /c` when it is a `.cmd` or `.bat` ([state.md](state.md#the-alias-file)) |
| A short-ID collision is refused; the existing alias file survives; removing the colliding lease is refused | 4 | Not movable: it needs two leases with the same first 8 hex digits, which a caller cannot force |
| Set with a missing certificate is refused; remove leaves the config and the lease folder alone | 2 | Not movable: an internal call, and unlike `release`, which removes the folder |
| Remove deletes the alias file; remove again reports false | 2 | Covered by `release` twice |

#### `scripts/test-lease-driver.ps1` (about 160 lines): prototype code

- **Loads:** `scripts\lease-driver.ps1`, by dot-source. It reads the driver's source text and a
  variable that holds the registered drivers.
- **Folders:** The real CA (signs with it), a random-UUID lease folder under the real `leases` folder
  (removed), a throwaway ssh folder, and a hash of the real `~/.ssh`.

| Group of checks | Count | What moving it takes |
|---|---|---|
| Registration: the source names no backend; a driver registered itself | 2 | Not movable: it reads the prototype's source and a prototype variable. The driver boundary ([docs/driver.md](driver.md)) is an in-process interface that a rewrite need not have |
| A ready lease is placed: state, a driver name returned, the alias, user `ubuntu`, `ExpiresAt` is UTC and whole seconds and equals the certificate's valid-before and now plus the TTL, the alias file and `Include` present, the document validates | 9 | From the output of a ready `create` (`expires_at`, `ssh.host_alias`, `ssh.user`) and the files. "A driver name returned" becomes "the output has no driver name" |
| Renew changes `ExpiresAt`; release removes the alias and folder; a second release succeeds | 8 | Covered by the renew and release suite above |
| Unsatisfiable, in 4 cases: the state, the reasons in order, one sentence that names no backend, issues nothing, validates, the message names the value | About 22 | `lease create` with the unsatisfiable values; check `reasons`, no credential folder and no alias file |
| A failed alias step throws, names no backend, leaves no lease folder, keeps a foreign alias file | 4 | Partly: make `agentspace.d` a file in the ssh folder, run a ready `create`, expect `internal` with exit 1, no lease folder and no record. "Keeps the foreign file" is not movable, since the alias name comes from a random ID |
| The real `~/.ssh` is unchanged | 1 | Moot once `USERPROFILE` is a throwaway folder |

### The operator and the token push

**The push has a conformance check now, written through the seam that
[docs/operator.md](operator.md#the-test-seam) specifies** (E0.04-T03-S02 specified it, and
E0.04-T05-S05 wrote the checks): the environment variables that name the `aws`, `ssh` and `scp`
programs the operator runs, and the zone it pushes, which let a check stand in for them. **The
prototype does not meet the seam, so the push's check and the ProxyCommand's steps fail against the
prototype** ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). **The
v0.06 build meets it** (E0.06-T03), and the run record (E0.06-T04-S01) gives what each file does
against that build: the counts below are what each file holds.
**E0.06-T04-S02 (#0132, gap FB-25) added the checks that the seam lets a check make from outside,
as three more files** (the table below): `down`, `status` and `grow`, the operator's usage errors
and help texts, and the start paths of `up`. Each fails against the prototype, because the
prototype does not meet the seam.
**`scripts/test-push-localswim.ps1` stayed prototype code and kept passing** until E0.06-T06-S01
removed it (2026-11-20), with every group of it below. Four of its groups needed no stand-in and moved earlier, to `conformance/operator/`, in two
kinds: the refusals of `-Alias` (two groups) and the refusals of the ProxyCommand's arguments (two
groups).

#### `conformance/operator/`: conformance

**Ten checks, one helper file and no shim path**, and from v1.0-T00 an eleventh check,
`test-stable-alias-place.ps1`, which reaches `helpers.ps1` through `host-provision-common.ps1`.
Each check dot-sources `helpers.ps1`, which
dot-sources the harness (`conformance/lease-cli/harness.ps1`), so the programs are named by
`AGENTSPACE_OPERATOR_CMD` and `AGENTSPACE_SSH_PROXY_CMD` and run in a throwaway home with the
harness's whole environment ([The harness](#the-harness)). Each ends with `Exit-ConformanceRun`, and
each is run as `pwsh -NoProfile -File conformance/operator/<file>.ps1`.

| File | What it enforces | Against the prototype |
|---|---|---|
| `test-alias-refusals.ps1` | `up -Alias <bad>` and `status -Alias x` are refused before anything runs, with exit 1, the message and an empty stdout: 11 bad values (`a;b`, `a b`, `a&b`, the empty value, `a\|b`, a value with a double quote, `-Fx`, `a/b`, `a%b`, the Kelvin sign U+212A and U+0130) and the `status` case ([docs/operator.md](operator.md#command-line)) | 12 PASS, exit 0 |
| `test-proxy-arguments.ps1` | The ProxyCommand refuses a second argument before `up`, and fails in `up` on a bad alias with no tunnel started: `a/b extra`, `a;b`, `-Fx`, the empty argument, `a b` and `a/b` ([docs/operator.md](operator.md#the-proxycommand)). The refusal is matched as `^agentspace: \S+ takes at most one argument, the SSH host alias\.$`, since it names the program's own file (B-29), and `a;b` accepts either that refusal or the `-Alias` text, both exit 1, because a `.cmd` program splits it at the semicolon and a native one does not (B-28) | 6 PASS, exit 0 |
| `test-ca.ps1` | `ca` ([docs/operator.md](operator.md#ca), [docs/state.md](state.md#the-ca)): the OneDrive refusal; the first run (four lines on stderr, an ed25519 pair with no passphrase, the printed fingerprint); a later run that changes nothing; `-Quiet`; a private key alone, a public key alone and a public key that is not the private key's own, each refused and not repaired; and that `ca` starts no AWS CLI, `ssh` or `scp` | 10 PASS, exit 0 |
| `test-unmet-push.ps1` | The token push through the seam ([docs/operator.md](operator.md#the-token-push)): the ssh arguments, the two content lines on stdin, the stamp, the messages; an unchanged push sending nothing; a changed zone and a deleted stamp each making it due; a nested `up`; a missing receipt; an unreadable credential; an ssh that fails; a box that refuses the zone; a zone that fails the check; an ssh that hangs (the 20 seconds); the token's secrecy, the stand-in recording only the names of the environment variables that hold the token | FAIL, as expected: `seam not met` |
| `test-unmet-proxy-steps.ps1` | The ProxyCommand's steps through the seam ([docs/operator.md](operator.md#the-proxycommand)): the two folders first on `PATH`; `up` before the tunnel; the tunnel's exact arguments for the cached instance; the tunnel's own stdin and stdout; the tunnel's exit code; no alias and an alias alike; exit 1 with no tunnel when `up` fails; an expired or missing AWS sign-in gives exactly the sign-in message ([AWS failures](operator.md#aws-failures)) | FAIL, as expected: `seam not met` |
| `test-unmet-proxy-connect-time.ps1` | D1 at connect time, card #0087, through the seam: on success the caller's line `The host is ready.`, no `Sending ...` line and the tunnel's stderr withheld; on failure the exact "Could not reach the host" line last, and no `Sending ...` line ([The files that are expected to fail](#the-files-that-are-expected-to-fail)) | FAIL, as expected |
| `test-unmet-commands.ps1` | `down`, `status` and `grow` through the seam ([docs/operator.md](operator.md#down), [status](operator.md#status), [grow](operator.md#grow)): each command's calls in order with their arguments, its messages and its failures, and `grow`'s failed online grow (D36). `status` expects each failed call's failure line alone, with no partial report before it, as [operator.md, status](operator.md#status) says (architect, 2026-11-19). Written by E0.06-T04-S02 (#0132, gap FB-25). **96 results** | FAIL, as expected: `seam not met` |
| `test-unmet-usage-help.ps1` | The operator's usage errors with their exact text, their order, what is accepted, every help block byte for byte, and the system-folder refusals ([docs/operator.md](operator.md#command-line)); **no case runs a program with `USERPROFILE` unset or empty** ([The harness](#the-harness)). Written by E0.06-T04-S02 (#0132, gap FB-25). **143 results** | FAIL, as expected: the prototype has no help and reports each usage problem as its shell's own error record |
| `test-unmet-start-paths.ps1` | The start-and-wait step of `up` through the seam, with a stand-in `aws` whose answers change from call to call ([docs/operator.md](operator.md#starting-the-box-and-waiting-for-it), [What up waits for](operator.md#what-up-waits-for)): the stopped, stopping, pending and running boxes, the 20-minute rule, any other state, a launch time that is not of the form, the wait's messages and poll, the patch question's answers, and the 15-minute deadline, which **neither runs nor is reported by default and runs with `-Case deadline`** ([Cases that run only when asked for](#cases-that-run-only-when-asked-for)). Written by E0.06-T04-S02 (#0132, gap FB-25). **Its default run is 31 results, all PASS, exit 0; `-Case deadline` runs 5 (the seam probe, the deadline's 3 and the ssh and scp tripwire), and the two runs hold 34 distinct results between them** | FAIL, as expected: `seam not met`, one result |
| `test-unmet-deploy-passthrough.ps1` | `deploy` up to its step 5 through the seam ([docs/operator.md](operator.md#deploy), [Streams](operator.md#streams)), with a stand-in `aws` whose `cloudformation deploy` writes to stdout, as the real AWS CLI does, and then exits 0 or 255: the CLI's stdout passed through byte for byte, its stderr line passed through, the call returning once the CLI exits, the calls in order, and the failure message last on exit 255. The stand-in stack has no `InstanceId` output, so `deploy` stops at step 5 with its message, and `sync`, `go`, `ssh-keygen`, `ssh` and `scp` never run; the `ssh` and `scp` tripwires are checked. Written by E0.06-T05-S02 (#0140, defect #0139). **4 results** | FAIL, as expected: `seam not met`, one result (run on 2026-11-20, for E0.06-T05-S02) |
| `test-stable-alias-place.ps1` | A provisioning run's `place_pending` writing the project's stable alias (E1.0-T00-S02, #0284; D118), through the seam as `test-unmet-host-provision-place.ps1` runs it, with `host-provision-common.ps1`'s stand-ins: two `pending` leases placed make `agentspace-project.agentspace`, a copy of the alias file of the lease the choice picks with its first two lines replaced, its `Host` line naming `host-001.agentspace.project.agentspace` and then that name (#0519; the case's home lists `agentspace`), and its ProxyCommand still naming that lease's own alias, and `agentspace.d` then holds no file but the lease aliases, the host's operator alias and that one stable alias; a lease left `pending` is never pointed at; and a stable alias that cannot be written, a person's file at its place, leaves both leases placed, exit 0, the person's file as it was, and one `place alias failed reason=<why>` line in the run's log ([state.md, A project's stable alias](state.md#a-projects-stable-alias), writer 2; [driver.md, place_pending](driver.md#place_pending), step 2.6; [operator.md, provision](operator.md#provision), step 9). Its checkers are proven on planted records first. It loads the lease CLI's `lease-check-support.ps1` and `lease-stable-common.ps1` besides | Not run: written in v1.0-T00, after the prototype was removed (E0.06-T06-S01). It needs the harness's throwaway CA: each case is a FAIL, never SKIPPED, when none could be made, and SKIPPED when the AWS gate finds an AWS CLI that answers, as every `host-provision-common.ps1` case is |
| `helpers.ps1` | The AWS gate, the stand-ins (a tripwire for each of `aws`, `ssh` and `scp`, and a stand-in with its own answers), a runner for a value that cmd.exe needs quoted, and the code points a value arrives with. It starts no program under test | Not a check |

- **An alias holding a line feed is not checked, and is a gap** ([The gaps](#the-gaps)). A line
  feed cannot cross the `cmd.exe` command line: it cuts the value `a<LF>` to `a`, a valid alias, so
  a run could get past the refusal and reach AWS. The case is left out rather than SKIPPED, so that
  the file can pass.
- **The AWS gate runs first, and probes every AWS CLI that exists.** Before any program that can
  reach AWS starts, the check runs `aws sts get-caller-identity` under the home's environment, for
  the fixed `C:\Program Files\Amazon\AWSCLIV2\aws.exe` of
  [docs/operator.md](operator.md#programs-it-starts) and for the `aws` that `PATH` finds, whichever
  exist. **Every case is SKIPPED, and nothing runs, when that call succeeds for any of them. When
  no AWS CLI exists, the checks run** (B-50): there is nothing to call, no check needs a real CLI,
  and each check names `aws`, `ssh` and `scp` as stand-ins ([What a conformance run
  needs](#what-a-conformance-run-needs)). Shown by running `test-alias-refusals.ps1` and
  `test-proxy-arguments.ps1` with the lookup of AWS CLIs made to find none: 12 and 6 passed.
- **A value reaches the operator whole.** The harness starts programs with .NET's argument quoting,
  which leaves `&` and `|` bare, and `cmd.exe` reads them as operators. The alias checks therefore
  run the operator through a one-line `.cmd` in the home that quotes the value, as an ssh
  ProxyCommand line does. **A value with a double quote is escaped with a backslash.** The other
  checks pass their arguments to the harness directly.
- **Windows PowerShell 5.1 passes U+212A and U+0130 intact.** Before each of those two cases, the
  check sends the value through the same `cmd.exe`, `.cmd` and `powershell.exe -File` path and
  compares the code points it receives (8490 and 304), and SKIPS the case when they differ
  ([open question 2](#open-questions)).
- **The push and proxy files carry their own stand-ins, and read no real file.** The push file
  writes into the throwaway home a fake localswim receipt and a fake Bot credential, protected for
  the current user as localswim's is, the instance-ID cache, a stand-in `aws` that reports a
  running instance launched long ago, and a stand-in `ssh` that behaves as a host does
  ([docs/operator.md](operator.md#what-the-box-does)) and records its arguments, its stdin and the
  names, never the values, of the environment variables that hold the token (the check hands it the
  fake token in a file beside the stand-ins, AGENTS.md's captured-environment rule). The token is a made-up value, and the alias is a name no ssh configuration holds, so
  an `ssh` that ignores the seam connects nowhere. **The stand-in `ssh` gets the fake token as the
  real one would, on its stdin and nowhere else** ([docs/operator.md](operator.md#secrecy)).
- **A program that prints nothing and exits 0 fails every case.** Set to such a `.cmd`, each
  variable makes `test-alias-refusals.ps1` fail its 12 cases, `test-proxy-arguments.ps1` its 6 and
  `test-ca.ps1` its first-run results (4 results, the last of them the one error that ends the
  file), and each of the seam files that needs the stand-ins its one `seam not met` result
  (`test-unmet-start-paths.ps1` included, which then never runs its deadline case).
- **`test-unmet-start-paths.ps1`'s `deadline` case waits the real 15 minutes, so it neither runs nor
  is reported by default, and runs with `-Case deadline`** (E0.06-T04-S02; [Cases that run only
  when asked for](#cases-that-run-only-when-asked-for)). No seam variable shortens the deadline of
  [operator.md, Starting a host](operator.md#starting-the-box-and-waiting-for-it), so the case runs
  `up` against a box whose patch check never finishes, and waits. **A default run takes about 2 to 3
  minutes**, passes its 31 results (exit 0) and prints the one line that is not a result, `Not run:
  the 15-minute deadline case; run it with -Case deadline.`; **`-Case deadline` takes about 17
  minutes** and runs 5 results (the seam probe, the deadline's 3 and the ssh and scp tripwire), under
  a limit of its own on `up` of 17 minutes, so it can never hang. The two runs hold 34 distinct
  results between them. `-Case <wildcard>` runs only the cases whose name matches (as
  `test-keeper.ps1`'s does): `stopped`, `stopping`, `stopping-start-fails`,
  `running-recent`, `running-old`, `pending-state`, `other-states`, `bad-launch-time`,
  `wait-messages`, `wait-answers`, `wait-invocation-polls`, `wait-20-polls` and `deadline`; a
  wildcard that would select `deadline` neither runs nor reports it and prints the same `Not run`
  line, and only `-Case deadline`, in any letter case, runs it.
  **A run that gives `-Case` is not a complete run**, and a build's run MUST be made without it
  (and once more with `-Case deadline`). Its stand-in `aws` is a Windows
  PowerShell script that a `.cmd` starts: each call takes the next answer of a list written for that
  call's `<service> <operation>` (the last repeats), and logs its arguments and the time. The
  patch question is answered by that stand-in, through Session Manager as the spec says; `ssh` and
  `scp` are tripwires, and the file checks that neither was ever started. **The poll's timing is
  checked loosely:** that a pause exists (checks at least 3 seconds apart) and is not long (at most
  30 seconds), never the exact 5 seconds. **The deadline is checked to fall from 14.5 to 16.5
  minutes after the start of the wait (870 to 990 seconds)**, the same window in the check and in
  [Cases that run only when asked for](#cases-that-run-only-when-asked-for). **The wait's order is
  exactly `ec2 wait --region us-east-2 instance-stopped --instance-ids <id>`, with no `--output
  json`**, as the FB-07 paragraph of [operator.md, AWS failures](operator.md#aws-failures) gives it.
- **Shown to be able to pass.** The two seam files were run against throwaway stand-ins of a
  conforming build, written for the purpose and not kept: a small operator that does `up` and the
  push as [docs/operator.md](operator.md) says, and a small ProxyCommand that does its steps.
  `test-unmet-push.ps1` passed 20 of 20, and passed 19 of 20 when the stand-in operator was changed
  to put the token on the ssh's command line (the secrecy result failed). `test-unmet-proxy-steps.ps1`
  passed 11 of 11. **No build had passed either file when they were written**, because none met the
  seam. The v0.06 build meets it, and the run record (E0.06-T04-S01) gives its runs.
- **v0.07's operator and ProxyCommand files** (E0.07-T04-S02, #0156) are `test-unmet-*` files
  beside these, through `helpers.ps1`, the same AWS gate and the same seam, with helpers of their
  own beside them: `host-proxy-common.ps1`, which serves `test-unmet-host-proxy-lookup.ps1`,
  `test-unmet-host-proxy-instance-id.ps1`, `test-unmet-host-proxy-stamp.ps1`,
  `test-unmet-host-alias-file.ps1`, `test-unmet-host-alias-no-proxy-program.ps1` and
  `test-unmet-host-alias-certificate.ps1`; `host-commands-common.ps1`, which serves
  `test-unmet-host-commands-line.ps1`, `test-unmet-host-commands.ps1`,
  `test-unmet-host-commands-all.ps1`, `test-unmet-host-commands-up.ps1`,
  `test-unmet-host-deploy.ps1`, `test-unmet-host-deploy-registry.ps1` and
  `test-unmet-host-deploy-folders.ps1`; and `host-provision-common.ps1`, which serves
  `test-unmet-host-provision.ps1`, `test-unmet-host-provision-failures.ps1`,
  `test-unmet-host-provision-start.ps1`, `test-unmet-host-provision-place.ps1`,
  `test-unmet-host-provision-zone.ps1`, `test-unmet-host-bootstrap-sync.ps1` and
  `test-unmet-host-bootstrap-sync-all.ps1`. Each case is a row of
  [operator.md, Which checks show it](operator.md#which-checks-show-it), and
  [The files that are expected to fail](#the-files-that-are-expected-to-fail) gives which file holds
  which. **The four files that E0.07-T03 edited** (`test-unmet-commands.ps1`,
  `test-unmet-usage-help.ps1`, `test-unmet-start-paths.ps1` and `test-unmet-push.ps1`) hold their
  T03 cases, among them `test-unmet-commands.ps1`'s cases of the host registry where the
  instance-ID cache was (#0151), and are not edited by T04. **A `provision` case runs
  `provision -Host <project>` itself, with the seam set**, never through a detached start, so its
  exit code and streams are the check's to read ([operator.md, The test seam](operator.md#the-test-seam)).
- **Every case that `host-provision-common.ps1`'s `Invoke-HpInHome` runs first checks the operator's
  folder** (E1.4-T06-S01, #0415; D147 E7), in `Test-HpReady`, before the AWS gate. When
  `AGENTSPACE_OPERATOR_CMD` is set and not empty, and `agentspace-ssh-proxy.exe` is not a file in the
  folder of the program it names, the case MUST be a FAIL with one fixed reason, which names
  [operator.md, How each program finds the others](operator.md#how-each-program-finds-the-others) and
  `cargo xtask dist` and no path, and MUST run none of the case's own work: not the AWS gate, the
  stand-ins or the case's body. The throwaway home's setup, `New-ConformanceHome`, has already run the
  operator's `ca -Quiet` by then. A run that reaches `sync` fails at its alias step without the proxy, as
  it MUST ([operator.md, How the operator reaches a host](operator.md#how-the-operator-reaches-a-host),
  step 4), though many cases end before `sync`. So such a build is not the one under test, and the check
  fails every case alike with the one reason. A build of only `agentspace-operator` and
  `agentspace-cli` failed 15 of 18 in `test-unmet-host-provision.ps1` before this check (runs 391, 392
  and 394). With the variable unset or empty, the program is the install folder's, and the check
  MUST NOT be made, since a check touches an installed program only by running it ([Naming the program under test](#naming-the-program-under-test)).
- **v0.08's operator files** (E0.08-T04-S01, #0182; D56, D57, D60, D61, D63) are `test-unmet-*` files
  beside these, through the same AWS gate and the same seam, each dot-sourcing the helper of its
  kind: `test-unmet-guard.ps1`, with `host-guard-common.ps1` as its own helper (which dot-sources
  `host-commands-common.ps1`); `test-unmet-status-leases.ps1` and `test-unmet-grow-zero.ps1`,
  through `host-commands-common.ps1`; `test-unmet-sync-patch-wait.ps1`, through
  `host-provision-common.ps1`; and `test-unmet-push-nested.ps1`, through `host-proxy-common.ps1`.
  Each case is a row of [operator.md, Which checks show
  it](operator.md#which-checks-show-it), and [The files that are expected to
  fail](#the-files-that-are-expected-to-fail) gives which file holds what.
  - **A `guard` case runs `guard` itself, with the seam set**, never a detached start: a stand-in
    `aws` records every call, and `ssh` and `scp` are tripwires. It seeds the throwaway home's
    `hosts.json`, lease state file and held locks, with times set relative to the real clock,
    because the suite has no fake clock ([operator.md, Which checks show
    it](operator.md#which-checks-show-it)). It never reads Terry's real files, and **it never
    touches a real host**: a host's stop and its real horizon file are the live checks of
    [v0.08's rows](#coverage-of-the-operator-and-the-keeper).
  - **No stand-in in these files models EC2's refusal of a size increase of 0 or less** (#0164;
    D61, pin P7): the operator refuses `-GiB 0` and a negative `<n>` itself, so a case counts no
    `ec2 modify-volume` call, and `test-unmet-grow-zero.ps1` holds that. **`helpers.ps1` and
    `test-unmet-commands.ps1` were not changed by E0.08-T04-S01**: E0.08-T03-S02 (PR #125) had
    already rewritten `test-unmet-commands.ps1`'s `-GiB 0` and `-GiB -1` cases to the refusal, and
    they stay beside `test-unmet-grow-zero.ps1` ([operator.md, Which checks show
    it](operator.md#which-checks-show-it); the overlap kept by the architect, 2026-11-22). The
    refusal with `USERPROFILE` unset is the operator crate's own test, since no check runs a
    program with it unset ([The harness](#the-harness)).
  - **Existing files that v0.08 changes, by [operator.md's table](operator.md#which-checks-show-it)
    and not by a card's scope. E0.08-T04-S01 changed three of them:**
    - `test-unmet-usage-help.ps1` gained `guard`'s help block, byte for byte, and `guard` in its
      command lists, so every per-command case covers it. The top level's, `status`'s, `grow`'s and
      `sync`'s help texts were already v0.08's text on `main` (E0.08-T03-S02, PR #125, had
      changed the file), so no other text of it changed.
    - `test-unmet-host-commands-line.ps1` gained `guard`'s refusals of `-Host`, `-All`, `-Alias`
      and `-InstanceType` in the order of the checks, and shows `-GiB` checked for form and its
      value ignored, against a plain `guard` as the control.
    - `host-commands-common.ps1`'s `Compare-Text` masks the spec line it quotes in a failure
      reason (architect, 2026-11-22), so `test-unmet-host-commands-all.ps1`'s `$leasesMissing`
      prints no Windows user name.
  - **Four files that operator.md's table names were not changed by E0.08-T04-S01**:
    `test-unmet-commands.ps1` (above), `test-unmet-host-commands-all.ps1` (`status -All`'s two new
    lines, E0.08-T03-S02, PR #125) and `test-unmet-host-provision.ps1` (the sign-in line of
    `provision`'s step 10, E0.08-T03-S05, PR #123), each already at v0.08's text on `main`, and
    `test-unmet-start-paths.ps1`, which the table names as the model of an on-request deadline case.
    `test-unmet-push.ps1` and `helpers.ps1` were not changed either, and the table does not name
    them. The cases of #0167's push are the new file `test-unmet-push-nested.ps1`, which runs the
    ProxyCommand program nested under a stand-in `ssh`, as the real `ssh` runs its alias's
    ProxyCommand.
- **v0.09's operator files** (E0.09-T04-S02, #0206; D67, D68, D70, D71) are `test-unmet-*` files
  beside these, through the same AWS gate and the same seam: `test-unmet-host-deploy-size.ps1`,
  through `host-commands-common.ps1`, and `test-unmet-host-provision-size.ps1`, through
  `host-provision-common.ps1`. Each case is a row of v0.09's part of [operator.md, Which checks show
  it](operator.md#which-checks-show-it), and [The files that are expected to
  fail](#the-files-that-are-expected-to-fail) gives which file holds what. **The same story gives
  `test-unmet-host-provision-failures.ps1` a case with a typed seed**, a `ready` record holding an
  `instance_type`, which shows a failed step 4.2 removing the type the record held (#0204's
  review's N1).
  - **A stand-in `aws` shows the arguments the operator passes and the answers it reads, and no
    more**: no stand-in can show a host's type change (D70; [operator.md, Which checks show
    it](operator.md#which-checks-show-it)). CloudFormation changing the instance's type, the host
    coming back at it, and the real AWS CLI's `describe-stacks` answer in the form read are D70's
    live checks ([v0.09's rows](#coverage-of-the-operator-and-the-keeper)).
  - **A `provision` case seeds the lease state file**, with times set relative to the real clock,
    and runs `provision -Host <project>` itself with the seam set, as v0.07's do.
  - **Existing files that v0.09 changed before T04, each checked on `main` at acfd6da:**
    - **E0.09-T02-S03 (#0202, PR #137):** `test-unmet-usage-help.ps1`'s copies of the top level's,
      `deploy`'s and `provision`'s help, at v0.09's text; and `test-unmet-host-commands-line.ps1`,
      whose six host checks became five, with check 6's message and its cases removed, since
      `deploy -InstanceType` is allowed for every host, the box included (D67; pin P5).
    - **E0.09-T03-S02 (#0204, PR #142):** `host-commands-common.ps1`'s `New-HostRecord` and
      `New-BoxRecord`, and `host-provision-common.ps1`'s `Get-HpHostsText` and `New-HpRecord`, seed
      `instance_type` `m9g.xlarge` on a `ready` record, with `-NoInstanceType` for none (pin P3);
      their stand-in stacks, `New-StackDoc` and `New-HpStack`, answer an `InstanceType` parameter,
      `m9g.xlarge` by default, which every deploy reads back; and `Get-NothingSignedProblems`
      allows the host folder and `provision.lock` a person's deploy makes (pin P34). The box's
      deploy passing every member of `stack-parameters.json` but `InstanceType`, in
      `test-unmet-host-deploy.ps1` and `test-unmet-host-provision.ps1`; the record holding the type
      read back, in `test-unmet-host-deploy-registry.ps1`; a box record written with no type, in
      `test-unmet-host-commands.ps1` and `test-unmet-host-commands-all.ps1`; and, in
      `test-unmet-host-provision-failures.ps1`, step 4's line carrying `type=m9g.xlarge`, the type
      recorded after a deploy that succeeded and none after one that failed, and the creation
      parameters ending with `InstanceType=m9g.xlarge`.
  - **One helper changed in T04 itself, by pin P56 (E0.09-T04-S03, #0207, commit 0691ed5):**
    `host-proxy-common.ps1`'s `New-HpHostRecord` seeds `instance_type` `m9g.xlarge` on a `ready`
    record, with `-NoInstanceType` for none, as pin P3 gave the two helpers above. #0204's pass had
    left it untyped, so `test-unmet-host-alias-file.ps1`'s lease `create` on its seeded host
    answered `pending` ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2), and the
    file failed one case in the whole-suite run. The seven files that dot-source the helper,
    `test-unmet-host-proxy-lookup.ps1`, `test-unmet-host-proxy-instance-id.ps1`,
    `test-unmet-host-proxy-stamp.ps1`, `test-unmet-host-alias-file.ps1`,
    `test-unmet-host-alias-no-proxy-program.ps1`, `test-unmet-host-alias-certificate.ps1` and
    `test-unmet-push-nested.ps1`, pass with it
    ([docs/runs/e0.09-t04-s03.md](runs/e0.09-t04-s03.md#pin-p56-the-one-red-file-its-fix-and-its-green-run)).
- **v0.10's operator files** (E0.10-T04-S02, #0222; D77, with the pins P22 to P24 of v0.10-T01, and
  defect #0227) are two new `test-unmet-*` files beside these, through the same AWS gate and the same
  seam, and **change no helper and no existing file**: `test-unmet-host-provision-success.ps1` and
  `test-unmet-seam-cannot-run.ps1`, each through `host-provision-common.ps1`. Each case
  is a row of v0.10's table in [operator.md, Which checks show it](operator.md#which-checks-show-it),
  and [The files that are expected to fail](#the-files-that-are-expected-to-fail) gives which file holds
  which.
  - **A `provision` case runs `provision -Host <project>` itself, with the seam set, as v0.07's do**, and
    seeds the host registry and the lease state file with times set relative to the real clock. **Most
    seeded records hold a `last_success_at`**, so a case that finds none afterwards shows step 3's removal
    too, and not only that nothing was written.
  - **Row 1, "the same write":** that step 3 removes `last_success_at` in the same write that sets
    `last_attempt_at` cannot be seen from outside without a point between two writes. **A case shows it
    by comparing `hosts.json` byte for byte at the stand-in `aws`'s first call**, which every such case
    makes fail at once: the file MUST be the seed with `last_attempt_at` the run's start, `state` as step
    3 sets it, `last_success_at` removed and every other member and record as it was. The seeds hold no
    `instance_type`, so step 4.2's removal writes nothing and the file at the first call is step 3's
    write alone. No read of the file then sees `last_attempt_at` new and `last_success_at` old, which is
    the nearest a check comes (the architect, for v0.10-T04, on S02's N1).
  - **Row 2, "the time the run ended":** a case reads it as **any time from the second of the `place
    done` line to the second of the `run done` line**, since the lock wait of the write sits inside the
    run's end (the architect, for v0.10-T04, on S02's N2). The gated runs hold the lease
    state lock from the bootstrap's hook until the log shows `record done`, so that the run waits to place
    its leases, and the check then takes `hosts.lock` and lets the placing go on: the file MUST lack
    `last_success_at` while the write waits, and hold it only after the check lets the lock go, at or
    after `last_attempt_at`, with `run done` after it in the log and no other member changed.
  - **Row 6, the lock the write takes:** while the run waits for a `hosts.lock` the check holds,
    `provision.lock` MUST be held and the lease state lock free, and neither `success failed` nor `run
    done` is in the log yet; the message names `hosts.lock`'s own path.
  - **`test-unmet-seam-cannot-run.ps1` runs `bootstrap` with one program variable naming something that
    cannot be run**, which the seam says MUST NOT fall back to the default: `agentspace: <variable> names
    <value>, which cannot be run.` and exit 1, as the program is first needed
    ([operator.md, The test seam](operator.md#the-test-seam), "What each one does"; defect #0227, where
    `bootstrap`'s ssh answered such a file with `Could not run <path>.`). **The non-program file is
    written inside the throwaway home, through `Assert-ConformancePath`, and never started by the
    check.** The file runs from the wrapper's error mode (0x8001) and changes none, and **a file named
    `ssh.exe` that is not a program MUST NOT raise a modal "Unsupported 16-Bit Application" dialog**
    (#0225); a run that did would hang until the case's timeout, and **a dialog is a finding**.
  - **Two known limits of `test-unmet-host-provision-success.ps1`** (the reviewer's N7 and N8 on PR #160,
    ruled by the architect for v0.10-T04). **Neither makes a result wrong**; each says how a failure of
    the file is read.
    - **N7, card #0230, met by #0240** (E0.11-T04-S02, PR #172): the shared helper `Get-HpLogShape`
      (`host-provision-common.ps1`) quoted a log line it cannot parse, raw, in a failure's reason, and a
      case's `provision.log` is in its throwaway home, which `New-ConformanceHome` makes under `%TEMP%`, so
      such a line could carry the profile's 8.3 short name. **From v0.11 the helper quotes it through
      `ConvertTo-HpMasked`**, which hides the temp folder, the profile, the throwaway home, the computer name
      and the user name in every spelling it reads from the case's own environment, and
      `test-unmet-host-provision.ps1`'s reason for a log line that is not `<time> <step> <outcome>` quotes the
      line through it too (the architect, 2026-11-26, for v0.11-T04, pin P8). **That is #0230's whole change.**
      **From #0243 (E0.11-T05-S02) `ConvertTo-HpMasked` is a call to [the shared
      mask](#the-shared-mask)**, and every other reason that quotes captured output passes through it too; the
      places #0243 fixed are listed whole, file and line, in [the v0.11 run
      record](runs/e0.11-t04-s03.md#captured-output-quoted-unmasked-0243).
    - **N8:** in a case that reports several results, an error in the check itself reports one `FAIL`
      under the case's name and not one for each result. **A file's count is therefore a count of
      results only when no case failed**: against an empty operator the success file gives 23 results
      and `main`'s build gives its 30, and a `FAIL` against a build is read from the reason it prints,
      not from the count.
  - **What no stand-in shows** is the crates' own tests (`agentspace-sync`'s
    `tests/provision_success.rs` and `agentspace-hosts`' `tests/last_success.rs`), and
    **a lease created after placing's last re-read and before the run exits** (pin P31) is not shown at
    all, since no stand-in can time it; it is the order of the locks
    ([driver.md, Conformance cases for v0.10](driver.md#conformance-cases-for-v010)).

#### `scripts/test-push-localswim.ps1` (about 460 lines): prototype code

- **Runs under** Windows PowerShell 5.1 only.
- **Loads:** It parses `scripts\agentspace.ps1`, extracts five functions from its syntax tree and
  dot-sources them (the push, the hash of the credential file, the alias test, the laptop's zone,
  and the zone-name conversion). It sets the prototype's script variables and calls the push with
  a test-only zone parameter. Its other parts run copies of the operator in a throwaway repo, and
  copies of `ssh-proxy.cmd` whose `aws` line was edited as text, beside a stand-in operator.
- **Stubs:** A C# stand-in for `ssh.exe`, driven by variables of its own
  (`AGENTSPACE_TEST_SSH` and three more, which are the stub's and not agentspace's). The stand-in
  operator and the edited `ssh-proxy.cmd` stub agentspace's own programs, which D34 does not allow.
- **Folders:** Throwaway only, under `%TEMP%`. The child runs get `LOCALAPPDATA` and
  `USERPROFILE` set to it and the AWS variables cleared, so the real token, receipt and hash file
  are never touched.

| Group of checks | Count | Class | What moving it takes |
|---|---|---|---|
| The hash of the credential file ignores CRs, a BOM and blank lines | 1 | Prototype code | Visible only as the stamp written after a confirmed send, which `test-unmet-push.ps1` checks against the SHA-256 of the instance, zone and content. How the box normalizes a CR, a BOM and blank lines is the box's half, and no check runs it ([Coverage](#coverage-of-the-operator-and-the-keeper)) |
| The alias test accepts 3 values and refuses 11 | 14 | The 11 refusals are conformance, **moved** to `conformance/operator/test-alias-refusals.ps1`; the 3 acceptances are prototype code | The refusals, through `up -Alias <bad>`: the operator fails before anything runs, with stdout empty (done: 11 values, the Kelvin sign and U+0130 among them, passed intact by Windows PowerShell 5.1). The acceptances proceed to AWS and cannot be shown |
| The push protocol: a wrong hash, a failed ssh, a hung ssh (the time limit), a confirmed send is recorded, the box gets exactly two lines, the ssh arguments, `-Alias` routes the send, a refused alias starts no ssh, an unchanged token is not re-sent, a forced send | About 25 | Prototype code | Rewritten as `conformance/operator/test-unmet-push.ps1`, through the seam: the ssh arguments, the two lines, a failed ssh, a hung ssh, a confirmed send recorded, an unchanged token not re-sent. Left: a forced send (`sync`) and `-Alias` routing for a lease alias ([Coverage](#coverage-of-the-operator-and-the-keeper)) |
| The time zone: a valid zone is sent in the remote command, the stamp includes it, a changed zone makes the push due, 16 invalid zones push the token and send no zone and warn, an empty zone, `zone-failed`, and the zone never changes whether the token counts | About 55 | Prototype code | Partly rewritten in `test-unmet-push.ps1`, through `AGENTSPACE_TIMEZONE`: a valid zone sent, the stamp including it, a changed zone making the push due, `zone-failed`, the seven legacy names mapped to their current ones, and eight invalid zones not sent. Left: the other invalid zones (an empty `AGENTSPACE_TIMEZONE` means the laptop's own zone, so the seam cannot give an empty one) |
| The zone tables: 7 legacy names, 4 current zones that pass through, 8 Windows IDs to IANA names, an unknown ID, `-TimeZone` is sent as given, no `-TimeZone` reads the laptop's zone | About 22 | Prototype code | Pure functions, whose only observable is the zone in the ssh command. They are a spec table ([docs/operator.md](operator.md#the-time-zone)) of which `AGENTSPACE_TIMEZONE` lets a check reach the legacy names and the zone check (done, in `test-unmet-push.ps1`), and not the Windows IDs, since the seam replaces the laptop's zone before that conversion ([Coverage](#coverage-of-the-operator-and-the-keeper)) |
| `up -Alias <bad>` fails on the alias, before anything, with nothing on stdout (5 values, 3 checks each); `status -Alias x` is refused | 16 | Conformance, **moved** to `conformance/operator/test-alias-refusals.ps1` | Done: it runs the program `AGENTSPACE_OPERATOR_CMD` names, in a throwaway home with the harness's environment, so a mistaken run cannot reach the token or AWS |
| `ssh-proxy.cmd` with a second argument (`<alias> extra`, `a;b`) is refused before the operator runs, exit 1, the message `ssh-proxy.cmd takes at most one argument`, stdout empty | 4 | Conformance, **moved** to `conformance/operator/test-proxy-arguments.ps1` | Done: it runs the program `AGENTSPACE_SSH_PROXY_CMD` names |
| `ssh-proxy.cmd -Fx`, `""`, `"a b"` and `a/b` fail in `up` on the alias, start no tunnel, stdout empty | 8 | Conformance, **moved** to `conformance/operator/test-proxy-arguments.ps1` | Done: the same program |
| A copy of `ssh-proxy.cmd` runs `up` or `up -Alias <alias>`, then the tunnel, and exits with the tunnel's code (7); it stops when `up` fails with exit 1 | 8 | Prototype code | Rewritten as `conformance/operator/test-unmet-proxy-steps.ps1`, through the seam: the steps, the exit codes (7 and 1), no tunnel after a failed `up` |

### The keeper suite

#### `conformance/keeper/test-keeper.ps1`, with `keeper-common.ps1` and its own `conformance/keeper/ssh-stub.cmd`: conformance

**E0.04-T03-S02 rewrote the 41 process cases of `scripts/test-board-holder.ps1` as this check, and
added one.** The original stayed in `scripts/` with its three installer cases, which were prototype
code ([below](#the-three-installer-cases-prototype-code)), until E0.06-T06-S01 removed it
(2026-11-20).

- **Drives:** The keeper as a separate process, only through the program that
  `AGENTSPACE_KEEPER_CMD` names, run with the keeper's own arguments unchanged
  ([docs/keeper.md](keeper.md#command-line)): `<program> -SshExe <stub> [-Now t]`, and in `-Watch`
  mode with `-IntervalSeconds`, `-MaxPasses`, `-BackoffBaseSeconds`, `-BackoffMaxSeconds`,
  `-FastFailureSeconds` and `-ReleaseGraceSeconds`. The program is found by the harness's
  `Get-ConformanceProgram`: when the variable is unset or empty, the default is the install folder's
  `agentspace-keeper.exe`, which `conformance/defaults.ps1` names, and nowhere else; no case names
  the keeper's file or script. (Until E0.06-T06-S01 the default was the shim
  `conformance/prototype/keeper.cmd`.) The variable is read before the first case, because
  a case strips every `AGENTSPACE_*` variable from the environment. A check that names a program
  that is not a file fails.
- **Options:** `-Case <wildcard>` runs only the cases whose name matches. `-SelfCheck` runs each
  case again with a broken fixture, and a case that still passes is reported `CANNOT-FAIL`.
- **Cases:** 45, each named by the section of [docs/keeper.md](keeper.md) or
  [docs/state.md](state.md) that it enforces, which starts every result line
  (`PASS keeper.md#locks: Lock busy: The pass exits 0`):
  23 one-pass cases, 21 `-Watch` cases, and the case that validates the files a run writes
  against `schemas/state/` ([docs/state.md](state.md#open-questions), Q13).
- **Output:** One `PASS`, `FAIL` or `SKIPPED` line per check, a summary line, and exit 0 when every
  check passed, 1 when any failed, and 2 when none failed but any was skipped. A `FAIL` line says
  what did not hold, and ends with the last lines of `board-holder.log` when the check gives no
  reason of its own. A skip is for a case whose setup cannot be made (the one case that sets an
  access control list on a stub), and a run with a skip is incomplete, never passed.
- **Loads:** Nothing from the prototype. No case reads, dot-sources or calls the keeper's code, and
  none calls the hidden `-Launch` ([docs/keeper.md](keeper.md#checking-the-keeper)).
- **Stubs:** `conformance/keeper/ssh-stub.cmd` stands in for `ssh.exe`, a program outside
  agentspace. The suite copies it into the run's folder and injects it through the keeper's
  `-SshExe` argument, not through `PATH`. Two more stubs are written into each case's folder. For
  one case it puts a sentinel in a variable that is the harness's, not a documented one, to prove no
  secret reaches the log.
- **Folders and variables:** Each case has its own throwaway folder under `%TEMP%`, with a state
  folder (`AGENTSPACE_STATE_DIR`) holding a hand-written `leases.json` and `board-holder.json`, and
  a home folder (`USERPROFILE`). **Every process a case starts, the keeper and the
  stand-ins included, gets the harness's environment for that home** (`Get-ConformanceChildEnvironment`,
  [Running the suite](#running-the-suite)): `USERPROFILE`, `HOME`, `LOCALAPPDATA`
  (`<home>\AppData\Local`), `APPDATA` (`<home>\AppData\Roaming`), `AGENTSPACE_STATE_DIR` and
  `AGENTSPACE_SSH_DIR` inside the case's folder; `AWS_CONFIG_FILE` and `AWS_SHARED_CREDENTIALS_FILE`
  naming files that do not exist; `AWS_EC2_METADATA_DISABLED=true`; the AWS profile, key, session
  and both container-credential variables removed; and every `AGENTSPACE_*` variable and
  `PSModulePath` the caller's shell held removed. The suite sets them on its own process, which
  every child inherits, and puts every one back in a `finally`. **The keeper's holders are the
  exception:** the keeper starts them, and the prototype's launcher, through WMI, so they get the
  user's logon environment ([docs/keeper.md](keeper.md#streams-and-environment)). That is safe only
  because the holder is the ssh stub, which touches nothing outside the run's folder; a holder that
  was the real ssh would find the real home through the account. It never uses the real
  `%USERPROFILE%\.agentspace`, `~/.ssh`, `ssh.exe` or keeper task, and the three installer cases,
  with the one read of the real task, are not in it.
- **Processes:** A keeper a case starts is stopped by the PID of the process the case started, and
  that process's own children, never by a search for a command line. A case that kills a keeper
  spares its holder, which MUST outlive it ([docs/keeper.md](keeper.md#what-the-keeper-does)). The
  run's cleanup stops only processes whose command line holds the run's own unique folder, and
  its last check is that none is left. The one case that denies `PROCESS_TERMINATE` on a stub
  keeps that stub's process object, whose handle pins its PID, and its cleanup gives the right back
  to that stub alone, through the handle, after its start time matches the one recorded at the
  lock. It never rewrites the access control list of a PID it did not lock.
- **Shared helpers:** `conformance/keeper/keeper-common.ps1` holds everything the keeper checks
  share (the process tree, the stubs, the fixtures, the `-Watch` helpers and the environment of a
  case), so that `test-keeper.ps1` and `test-unmet-holder-dies-mid-pass.ps1` run their keepers
  the same way. It dot-sources the harness and loads nothing from the prototype.
- **The run's folder and its owner lock:** `Initialize-KeeperRun` makes the run's folder,
  `agentspace-conformance-keeper-<32 hex>`, through the harness's `New-ConformanceHomeRoot`, which runs
  the run's sweep first and then makes the folder's owner lock before anything else is written in it
  (E1.4-T04-S03, #0411; D147 E3). A keeper file that is killed leaves its folder with a lock that a later
  run's sweep can open, and so remove; a live keeper file's folder is never removed by another run's
  sweep. `Remove-KeeperRunHome` empties the folder under the lock, then releases it before the folder
  goes. A folder its run made whose lock could not be made it removes all the same, by the same retries,
  once `Initialize-KeeperRun` has printed the fixed `FAIL` line and thrown; a folder its process did not
  make it leaves ([The owner lock and the sweep](#the-owner-lock-and-the-sweep)).
- **Windows-only harness features:** Reading the process tree through CIM, a process access
  control list set to deny termination, a held `board-holder.lock`, and a watcher that keeps a
  copy of the launch files, which live only while a holder is started.

**What replaced each fixed sleep (#0066).** Every case waits on what it checks for, with a deadline
that a loaded laptop can meet, and a wait on a process ends early when that process has exited. The
three fixed sleeps that reading found are gone:

| The prototype's sleep | The wait that replaces it |
|---|---|
| 5 seconds, so that two tries fall inside the hold of a log (case: a log that cannot be written) | A wait, up to 60 seconds, for the stub's count of starts to reach 2: the second try is the proof the loop went on, and the log is released when it is seen. A host record planted not valid and held open makes every pass of the hold a failed start, and is released once the first pass line the log records has its backoff line after it, up to 180 seconds: that backoff counts the passes whose lines were dropped, so the case counts all 8 passes exactly from the log (#0345, D138 C2) |
| 3 seconds after the first `grace seconds=` line, to show that no second holder starts early (case: the 95-second default) | A wait of up to 20 seconds for a second start, which the case expects not to happen. **This is the one deadline a case expects to reach**: a negative has no other thing to wait on, and a keeper that started a holder early ends the wait at once and fails. The grace is 95 seconds, and 20 of them are long enough for a start that the grace was meant to prevent to show itself; the case still never waits the 95 |
| 2 seconds after the stop, before the second lease becomes ready (case: the holder after a stop) | A wait, up to 60 seconds, for the keeper's `grace seconds=` line, which it writes when it begins the wait after the stop |

**Two more bounds were tightened for the same reason**: the second keeper in the "exits at once"
case now runs 60-second intervals and is waited on for up to 90 seconds, so that a keeper that
took no lock fails by running on, never by a stopwatch under 10 seconds; and the "first holder is
not delayed" case uses a grace of 3600 seconds and a deadline, instead of a 40-second stopwatch.

**The cases follow [docs/keeper.md](keeper.md) and [docs/state.md](state.md) alone.** Against the
prototype they found no disagreement with either. The requirement they do not cover is #0068,
which is checked by its own file, expected to fail against the prototype
([The #0068 file](#the-0068-file-test-unmet-holder-dies-mid-passps1)).

**#0066's done-when is shown (E0.06-T04-S01, 2026-11-19), for the Rust keeper.** The "Watch locked"
case held the lock until the first pass logged `skipped ... reason=locked`, waited for that line for
60 seconds, and waited for the keeper's exit for 240. It now waits up to 5 minutes for the line and
up to 10 for the exit, and a line that never comes is a result of its own (`Watch locked: A pass that
finds the lock held logs the skipped line before the deadline`), so a loaded laptop fails with what
the case was waiting for, never with a later check's reason. A release some seconds after the log
line is still safe: a pass that waits for the lock retries for up to 10 seconds
([docs/keeper.md, Locks](keeper.md#board-holderlock-one-pass-at-a-time)), so the second pass takes it
and logs `idle`. No sleep that stands for a condition remains. What is left is `Wait-Until`'s
100-millisecond poll, and the 6-second hold in the #0068 file, a bounded wait inside a window where
the keeper logs nothing ([keeper.md Q9](keeper.md#open-questions)).
- **The run** ([docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md), "#0066"): `-Case 'Watch: a
  locked pass*'`, 5 times in a row, against `target\dist\agentspace-keeper.exe`, while two copies
  of the whole keeper suite ran against the same build at the same time, as separate `pwsh`
  processes the run started. It ran on the tree of `31e011f`, whose checks and build are `aa3dc24`'s
  (the commits after it change documents only), with the programs not rebuilt. **5 of 5 exited 0**,
  each 5 passed, 0 failed, 0 skipped, in 17 to 18 seconds (alone, about 20). The two copies were
  still running when the fifth ended, and each ended 208 passed, 0 failed, 0 skipped.
- **What it does not show:** the Rust keeper is a light load, and the two copies slowed the case by
  nothing. The load that #0066 saw was the prototype's PowerShell keeper beside a live keeper, and no
  run with the prototype was made.

What had been run before it, on 2026-11-18, after the
cases were given the harness's environment and the 20-second wait: the full suite against the
prototype (206 checks passed, 0 failed, 0 skipped, exit 0, in 7 minutes 15 seconds; 207 passed with the shared-token check that E0.04-T05-S05 added, 0 failed, 0 skipped, exit 0); the full suite
against a keeper that prints nothing and exits 0 (119 of its 196 checks failed, and every case failed
at least one, exit 1, in 7 minutes 13 seconds); and the #0068 file ([below](#the-0068-file-test-unmet-holder-dies-mid-passps1)).
`-SelfCheck` ran in two groups before that change, with every case failing on its broken fixture,
in about 7 minutes 22 seconds each; after it, only the Idle case was run again.

| Cases | Count | Class | Notes |
|---|---|---|---|
| Idle; Start; Keep; Stop on release; Stop on expiry; Stop at the expiry second; Stop when the lease is gone; Stop leaves a foreign process alone; Dead PID; Reused PID (ready, released); Command line differs; Foreign process (released, ready); Last expiry; Unreadable lease state (with and without a holder); A holder that cannot be opened is kept; Lock busy; Bad `-Now`; Rotation of `board-holder-ssh.log`; a holder under the earlier command is kept, and is stopped on release | 23 | Conformance | They read and write `leases.json`, `board-holder.json`, `board-holder.log`, `board-holder-ssh.log` and `board-holder.lock`, each documented in `keeper.md` or `state.md`. Two of them (Reused PID released, Command line differs) gained a check that the untrusted record is removed and one idle line is logged, because they passed against a keeper that does nothing |
| Watch: the backoff doubles and is capped; it resets after a long-lived holder; a holder that dies unproven backs off; a log that cannot be written does not end the loop; `-MaxPasses` ends the loop; passes are spaced; a locked pass is skipped; the log holds no secret; the next holder waits the release grace; a first holder is not delayed; a backoff longer than the grace is still waited; the holder after one the keeper stopped waits the grace; the grace is 95 seconds by default; `-ReleaseGraceSeconds <bad>` is a usage error (4 values); a second keeper exits at once; a new keeper starts once the first is killed and adopts its holder; a one-pass run is unaffected by a running keeper; a keeper adopts a holder under the earlier command | 21 | Conformance | They depend on the flags above and on the `grace seconds=` and `another keeper is running pid=<n>` log lines. The kill case kills the process the suite started, by PID, and spares the holder |
| The files a keeper run writes match `schemas/state/`: the holder record, the launch request and the launch result against their schemas; the files' bytes; that the three files of one start share one token of 32 lowercase hex digits, matched case-sensitively (D35); the claim's content, `launcher <pid>` or `abandoned`; the launch files removed at the pass's end | 1 (new) | Conformance | Answers [docs/state.md](state.md#open-questions)'s Q13. The launch files live only while a holder is started, so a watcher inside the case keeps a copy of each as it appears, and a pass it missed is run again |

#### The #0068 file: `test-unmet-holder-dies-mid-pass.ps1`

**`conformance/keeper/test-unmet-holder-dies-mid-pass.ps1` checks card #0068, and is expected to
FAIL against the prototype** ([The files that are expected to fail](#the-files-that-are-expected-to-fail)).
Its header says so, its `FAIL` lines still say `FAIL`, and a rewrite's keeper MUST pass every line.

- **The requirement** ([docs/keeper.md](keeper.md#release-grace)): when a keeper tracks a holder and
  its pass does not find that holder trusted, the pass MUST NOT start a holder, and the keeper waits
  the release grace after that pass, logged `grace seconds=<n>`. A holder recorded at the start of a
  pass and gone by the pass's decision therefore counts as ended, and the grace applies at once. The
  prototype removes the record and starts a holder at once, which fails on `ExitOnForwardFailure`
  while the dead session holds the ports.
- **Drives:** The same program, the same way, and the same environment as the suite, through
  `keeper-common.ps1`, with the harness's result lines (`PASS`, `FAIL`, `SKIPPED`, and a summary line)
  and exit codes. A keeper tracks one stub holder, with a grace of 15 seconds and a backoff of 1.
- **Case 1, a holder that exits while the pass waits for `board-holder.lock`:** the check holds the
  lock, so that the keeper's pass waits for it, stops the tracked stub while the pass waits, and lets
  the lock go ([docs/keeper.md](keeper.md#open-questions), Q9). **The one wait that is not on an
  event:** the keeper logs nothing when its look finds a holder alive and its pass then waits for the
  lock, so no event marks the window. The check waits on the keeper's own `skipped` line, which a
  pass writes when its 10-second lock wait runs out, and stops the holder 6 seconds after it: the
  keeper's 1-second interval, then its look, then a new 10-second wait, so the stop lands in the
  middle of that window, nominally 5 seconds from each edge. **That margin is smaller in practice:**
  the look takes time, and the check lets the lock go right after the kill, so under load each
  margin is nearer 3 seconds, and a missed window is why an attempt is run again. **The log then says which path the keeper took, and an
  attempt that missed the window is not a result.** A `grace` or `backoff` line before the pass's
  own is the look's, a `skipped` line is a pass that gave up, and a `kept` line is a pass that was not
  waiting; each is run again, up to 3 times, and a check that never reached the window is `SKIPPED`,
  never `PASS`.
- **Case 2, the record is gone when the pass looks for the tracked holder:** the same rule, reached
  with no timing. The look reads the process only and never the record
  ([docs/keeper.md](keeper.md#watching)), so a record removed while the holder still runs is a
  holder that the look finds alive and the pass does not find trusted
  ([docs/keeper.md](keeper.md#release-grace) lists the record missing beside the process gone). The
  check removes the record while it holds the lock, with 5 seconds before the keeper's next pass, and
  the log says whether that pass came after it.
- **What each case checks:** that pass logs no `started` line, and logs `lost lease=<id> alias=<alias>
  pid=<pid>` for the tracked holder, with the PID the record named ([docs/keeper.md](keeper.md#log-lines);
  D35; Q6, closed); the line after it is `grace seconds=<n>`, with n the grace
  less rounding; and the next `started` line comes at least the grace after the check let the pass
  go. Case 2 also checks that the holder was still running. The grace counts from the end of the pass,
  which is never before the check released the lock, so a keeper that meets the rule passes.
- **Against the prototype:** each case fails four checks and passes the rest. The pass logs
  `started` at once (the first check, whose message quotes the line), it logs no `lost` line (the
  second, whose message quotes the same line), the line after it is `kept`
  and not a grace line (the third), and the next `started` line is that same one, stamped with a
  time before the check let the pass go (the fourth). Case 2's check that the holder was still running
  passes. The file exits 1: 2 passed, 8 failed, 0 skipped, in about 42 seconds. Against a keeper that
  prints nothing and exits 0, each case fails its first check, that the keeper starts a holder.
- **Not shown:** The file has not passed, because no build meets #0068. Its assertions were run
  against a made-up log of a keeper that meets the rule, to show that they can pass, and case 1
  reached its window on the first attempt in each of its runs against the prototype; a loaded laptop
  is what could make it miss, and it would then say `SKIPPED`, never `PASS`.

#### The holder-environment file: `test-holder-environment.ps1`

- **`test-holder-environment.ps1` shows the holder never inherits the keeper's environment** (keeper.md, Streams and environment, D35). It runs one pass over a ready lease with a stub holder of its own, which writes the names of its environment variables, never their values, to a file in the throwaway home. The keeper is given a sentinel variable, named `T04_KEEPER_SENTINEL_<random hex>` at run time (no `AGENTSPACE_` prefix), and `AGENTSPACE_STATE_DIR`, set for the keeper only, and a `USERPROFILE` that is the throwaway home, which is not the logon environment's. The stub also writes `yes` or `no` for whether its `%USERPROFILE%` is that home, never the value. The check requires that the file is complete and holds `SystemRoot` (a control that it is real), that neither the sentinel's name nor `AGENTSPACE_STATE_DIR`, nor any `AGENTSPACE_*` name, is in it, and that the marker says the holder's `USERPROFILE` is not the throwaway home. That the sentinel was set at the keeper's start is a precondition, not a result: the file prints a FAIL line when it was not, and no PASS when it was. The stub's `for /f` over `set` writes the text before the first `=` of each line of `set`'s output, so a value that held a line break could leak a fragment of itself into the file as a name; it is never printed, and the check drops every line that is not a variable name (`^[A-Za-z_][A-Za-z0-9_()]*$`). It asserts on names only, and the prototype passes it in about 4 seconds.

#### The launch-request file: `test-unmet-launch-request-full-paths.ps1`

- **`test-unmet-launch-request-full-paths.ps1` shows the holder's launch request carries full paths** when the state folder is given as a relative name (state.md, The home folder: an implementation MUST make a relative `AGENTSPACE_STATE_DIR` a full path before it writes it into a launch request; keeper.md, Checking the keeper: a check MAY watch the state folder for the launch files). It starts the keeper with `AGENTSPACE_STATE_DIR` set to a relative name and a working folder of its own (the folder that holds the case's state folder), keeps a copy of the request as it appears, and requires its `log`, `directory` and `result` to be the full paths the name resolves to. It does not edit `test-keeper.ps1` or `keeper-common.ps1`, which are the keeper suite's.

#### A host per project: the keeper's v0.07 cases

**E0.07-T04-S03 (#0157) adds the cases of
[keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project)**
(D50, D53, D55), through `keeper-common.ps1`, with the same program, environment, stubs and
processes as the suite above. **RFC 2119 keywords again.**
- **H1 is a registry mode of the existing keeper files.** Every keeper file (`test-keeper.ps1`,
  `test-holder-environment.ps1`, `test-unmet-holder-dies-mid-pass.ps1` and
  `test-unmet-launch-request-full-paths.ps1`) takes `-Registry None|Box|Both`, `Both` by default.
  - **`Both` runs the whole file twice, as two child processes**, one in each of the other two
    modes. Each result line ends with ` [H1 registry=None]` or ` [H1 registry=Box]`, after its name
    and, on a `FAIL` or `SKIPPED` line, after its reason, so that a name still starts with the
    spec section it enforces (`PASS keeper.md#log-lines: ... [H1 registry=None]`). The summary
    line is the sum of the two. The file exits 1 if either run exited 1 or crashed, else 2 if
    either exited 2, else 0.
  - **`Box` makes each case write the legacy record of the box alone**,
    a registry of the box's record alone, which only
    a registry written before v1.0-T04 holds (D128), to
    `<USERPROFILE>\.agentspace\hosts.json` of its throwaway home, through `Assert-ConformancePath`.
    **`None` writes no registry**, which from v1.0-T04 reads as no records: no host, so no holder for
    any lease (E1.0-T04-S01).
  - **Each file ends with the result `keeper.md#log-lines: The box's lines that name a holder carry
    host=swimcoach, and no other box line carries a host= field`**, which is H1's "line for line
    but for ` host=swimcoach`" ([keeper.md, Log lines](keeper.md#log-lines)). Against v0.06's
    keeper it fails in both modes, by design.
  - **`keeper-common.ps1` gains the four helpers of the mode**: `Initialize-KeeperRegistryMode`,
    `Write-CaseRegistry`, `Register-LogLines` and `Get-LogLineProblems`.
- **H2 to H18 are in two files, with `conformance/keeper/keeper-hosts-common.ps1` as their helper**,
  dot-sourced after `keeper-common.ps1`, which writes the registry under the throwaway
  `USERPROFILE` and its own stand-in `ssh-hosts-stub.cmd`, whose holder exits at once or stays alive
  by the alias on its command line. Each case's result name starts with its number.
  - **`conformance/keeper/test-unmet-hosts-pass.ps1` holds the one-pass cases:** H2 to H8, H12 to
    H14, H16 and H18, and X1, the card's case that each host's holder writes its own
    `board-holder-ssh.<project>.log`, the launch request's log
    ([keeper.md, The holder's log](keeper.md#the-holders-log);
    [state.md, Another host's holder](state.md#another-hosts-holder)). **The card's two reasons of
    a registry that cannot be read are among H12's variants**: a folder at `hosts.json`'s path
    gives the pass's `reason=Host registry could not be read: Windows error <n>.`, and each file
    that fails state.md's rules for the registry gives `the host registry is not valid`
    ([keeper.md, Hosts](keeper.md#hosts), [Reasons](keeper.md#reasons)).
  - **`conformance/keeper/test-unmet-hosts-watch.ps1` holds the cases of a keeper that watches:**
    H9, H10, both halves of H11 (`H11a` and `H11b`, by the method of the #0068 file), H15 and H17.
- **#0138 is fixed in the same story:** the removal of `board-holder.json` in the "record is
  removed between two passes" case of `test-unmet-holder-dies-mid-pass.ps1` takes
  `-ErrorAction SilentlyContinue`, so every removal in `conformance/keeper/` of a file that may be
  absent tolerates its absence. The other such removals, in `test-keeper.ps1` and in the same
  file, already did on `main`.
- **What no keeper case shows is live** (D53): that the keeper holds the board on agentspace's own
  host ([Coverage of the operator and the keeper](#coverage-of-the-operator-and-the-keeper)).

#### The guard's start: the keeper's v0.08 cases

**E0.08-T04-S03 (#0184) adds the cases of [keeper.md, Conformance cases for the guard's
start](keeper.md#conformance-cases-for-the-guards-start)** (D56, D62, D63; G1 to G16), through
`keeper-common.ps1`, with the same program, environment, stubs and processes as the suite above.
**RFC 2119 keywords again.**
- **`conformance/keeper/test-unmet-keeper-guard.ps1` holds every case, G1 to G16.** The stand-in
  that `AGENTSPACE_GUARD_CMD` names is started at the keeper's first pass (G1). It is not started
  again within the interval, which the file shows two ways: the default of 300 seconds, by five
  passes at `-IntervalSeconds 1` making exactly one start (G2), and a short
  `-GuardIntervalSeconds`, the keeper's time seam ([keeper.md, When the keeper starts
  it](keeper.md#when-the-keeper-starts-it)), after which it is started again (G3), also from inside
  a wait (G4). It is never started while `guard.lock` is held (G5). A stand-in that cannot be
  started is logged as a failed start, and every holder is unaffected by it (G8; [keeper.md, What a
  failed start changes](keeper.md#what-a-failed-start-changes)). The rest are G6 and G7
  (`guard.lock` a folder, and no `.agentspace` folder), G9 (a relative `AGENTSPACE_GUARD_CMD`), G10
  (the guard's environment), G11 (a stand-in that outlives the keeper), G12 (a one-pass run), G13
  (`board-holder.lock` held), G14 (a path with a space), G15 (the two usage errors for
  `-GuardIntervalSeconds`) and G16 (a second keeper). **Each result name is
  `keeper.md#<section> (G<n>): <text>`**, so each row of G1 to G16 maps to a result line by name,
  and `-Case` takes a wildcard on a case's ID (`-Case G8` selects G8a and G8b, and `-Case G1` never
  G10 to G16). `keeper-common.ps1` was not changed by E0.08-T04-S03.
- **The file names its gaps in a "Gaps:" paragraph of its header**, each with its reason, and no
  row part is left out silently. They are parts that no stand-in can show from outside: G11's
  place outside the Job Objects of the processes above the keeper, the handles the guard inherits
  from it, its hidden window, process group and standard input, and the call's 10-second bound
  with the three `<why>` rows that keeper.md gives to the keeper crate's own tests. The rest are
  parts it asserts loosely, so that load cannot break them, or leaves out because the row does not
  name them: G4's start about 12 seconds after the
  first (a lower bound of 12 seconds and an upper of 16), G5's "no later than just before the first
  pass after the close" (shown as an order of lines, never a time), G13's no wait on
  `board-holder.lock`, G10's variables the row does not name, and pin P19's single try per wait.
- **The stand-in guard is the file's own**, a `.cmd` in the throwaway home that appends one line
  to a file of the case's own for each run and exits 0, or stays alive until the case stops it.
  **No case runs a real guard, and none touches `guard.log`**, which only a guard writes. A case
  that reads the guard's environment reports a mismatch by the variable's name, never by its
  value (AGENTS.md, "A test MUST NOT print, log or format the values of an environment it
  captured").
- **Every other keeper file runs with a stand-in guard too** ([The harness](#the-harness), P15),
  and ignores the guard's lines where it reads a keeper's log line for line (keeper.md, P18).
  E0.08-T03-S03 (#0179) brought the existing keeper files to that rule, and `keeper-common.ps1`
  gives a default for each of the stand-in guard and the tripwires for `AGENTSPACE_AWS_CMD`,
  `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD`.
- **What no keeper case shows is live** (D62): that the installed keeper, restarted to load v0.08's
  build, logs `guard started pid=<pid>` at its first iteration and then about every 300 seconds,
  which is E0.08-T05-S01's (#0186) ([Coverage of the operator and the
  keeper](#coverage-of-the-operator-and-the-keeper), v0.08's rows).

#### The three installer cases: prototype code

**These stayed in `scripts/test-board-holder.ps1`, whole and untouched, as prototype code, until
E0.06-T06-S01 removed the file (2026-11-20).** The rewrite MUST NOT read them. They are the three cases that load or test the prototype's packaging:

| Case | Count | Class | Notes |
|---|---|---|---|
| Installer: `-DryRun` prints the logon task and changes nothing (about 28 checks: task name, two triggers, repetition, run level, battery, restart count, the working directory, the action, the arguments) | 1 case | Prototype code (packaging) | The expected values are the prototype's packaging (a launcher program, the repository root as working directory). It also reads Terry's real scheduled task, read only, before and after, which no conformance check does. A rewrite installs its keeper its own way ([docs/keeper.md, The installer](keeper.md#the-installer); D37) |
| Installer: a running keeper is found by its command line | 1 case, 5 checks | Prototype code | It loads a prototype function from the installer's syntax tree |
| Installer: `-DryRun` warns from a worktree | 1 case, 2 checks | Prototype code | It tests the prototype's install location, not the keeper |

**The 41 process cases were also still in `scripts/test-board-holder.ps1`**, because a story MUST
NOT edit that file and the suites left in `scripts/` MUST keep passing until the rewrite replaced
them. E0.06-T06-S01 removed the file, so each case now has one home.

### The schemas check

#### `conformance/schemas/test-schemas.ps1` (moved from `scripts/test-schemas.ps1` by E0.04-T03-S02): neither kind

- **Does:** Runs `Test-Json` in-process on the JSON schemas and their samples: every sample
  validates, every invalid sample is rejected, the list schema's `$defs` equal the lease schema's,
  the TTL grammar is accepted and refused through the two input schemas, and a sample's host alias
  is `agentspace-<project>-<first 8 hex>`. **From contract v1** (E0.10-T01-S02, #0212; D76) the plan
  schema's `$defs` MUST appear word for word in the create request schema's, a check that runs on
  `schemas/` only, since contract v0 has no plan schema, and **every other check runs on `schemas/`
  and again on `schemas/v0/` (whose `$id` carries `v0`), each against its own schemas and samples
  only**, so a v0 sample is never checked against a v1 schema. **From contract v2** (E0.11-T01-S02, PR
  #163; D87) **the top level of `schemas/` is v2's (its `$id` carries `v2`), v1's are kept unchanged under
  `schemas/v1/` (whose `$id` carries `v1`), and every check runs on all three trees**, the `$defs` check
  on `schemas/` and `schemas/v1/`. `schemas/v1/` and `schemas/v0/` MUST each exist and hold a schema, a
  valid sample and an invalid one, so a deleted copy cannot pass silently. **From contract v3**
  (E1.2-T03-S03, #0352; D138 R3, as the architect ruled it for #0352) **the top level is v3's (its `$id`
  carries `v3`), v2's are kept unchanged under `schemas/v2/` (whose `$id` carries `v2`), and every check
  runs on all four trees**, the `$defs` check on all but `schemas/v0/`; `schemas/v2/` MUST exist and hold a
  schema, a valid sample and an invalid one, as the other kept copies do. `-SchemaRoot <folder>` names a planted copy that proves each check fails.
- **Loads:** No product code. It reads `schemas\`, `schemas\v2\`, `schemas\v1\`, `schemas\v0\`, their `samples\` and nothing else.
- **Class:** Neither, and now conformance in the one sense that it has no program to name: it is in
  `conformance/`, so the rewrite MAY read it. It drives no program, so there is no variable. **It
  checks the package itself, so it cannot be pointed at another build, and the "program that prints
  nothing" test does not apply to it.**
- **What moving it changed:** The repository root is two folders up, not one. Its output is the
  suite's result lines and its exit code is the suite's ([The keeper suite](#the-keeper-suite),
  "Output"). Nothing else changed: it checked the same 289 things as before, and it still scanned the
  top level of `schemas/` only, as it did until contract v1 added `schemas/v0/` (above). The samples
  E0.04-T04-S01 added bring it to 293, all passing against the package on 2026-11-18. **No state schema is checked by this check:** every state
  schema is `test-state-schemas.ps1`'s, below, which checks each one that has samples and fails one
  that has none unless it is on a short, commented list of the schemas known to have none. Two of
  the three keeper schemas in `schemas/state/`, the launch and launch-result records, are on that
  list and are checked by the keeper suite's case against the files a run writes
  ([docs/state.md](state.md#open-questions), Q13); the holder record's has samples from v0.12
  (E0.12-T01-S02), so it is checked by its samples as well.
- **The copy in `scripts/test-schemas.ps1` was the same check**, left in place because a story MUST
  NOT edit a `scripts/test-*.ps1`. E0.06-T06-S01 removed it, so the check has one home.

#### `conformance/schemas/test-state-schemas.ps1` (E0.07-T04-S03): neither kind

- **Does:** Runs `Test-Json` in-process on every `schemas/state/*.schema.json` that has samples in
  `schemas/state/samples/` (E0.07-T04-S03, #0157; the architect, 2026-11-20, from v0.07-T01). Each
  valid sample is accepted. Each `invalid/` sample is rejected for a schema reason: an unparsable
  file or a broken schema is a failure, never a rejection. Each such schema declares draft 2020-12,
  has the state form of `$id`
  (`https://github.com/SixbucksSolutions/agentspace/schemas/state/v0/<file name>`) and has a title
  and a description. Every sample names a state schema, and a schema with a valid sample has at
  least one invalid one.
  - **Today four state schemas have samples**: the host registry, the project list, from v0.10 the
    lease state file, and from v0.12 the keeper's holder record, whose samples
    (`board-holder.state.linux-arm64.json`, `board-holder.state.platform.json` and two invalid)
    E0.12-T01-S02 added ([state.md, The host registry](state.md#the-host-registry),
    [The project list](state.md#the-project-list),
    [The lease state file](state.md#the-lease-state-file),
    [The holder record](state.md#the-holder-record)), from E0.07-T01-S01's samples (#0141) and
    v0.10's: the host registry's `last_success_at` (D77) and the lease state file's plan leases and
    `plan_too_large` record (D74, D75; E0.10-T01-S03, #0213), each with invalid samples. **From v0.11 the
    lease state file's samples hold a board lease's `plan_source`** (D86; `leases.state.plan-source.json`, with
    its invalid ones), and the file's count is 139 at v0.10 and 163 at v0.11
    ([docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md#the-schemas)).
  - **A state schema with no sample fails**, from #0213 (E0.10-T01-S03, 2026-11-24), **unless it is on the
    file's list of schemas known to have none**, so that a new schema, or one whose samples were removed,
    is never skipped silently. The list, `$knownWithoutSamples` in the file, holds five, each with where
    its files are checked instead: the keeper's two (`board-holder-launch-result.state` and
    `board-holder-launch.state`, by `conformance/keeper/test-keeper.ps1` against the files a run
    writes; E0.12-T01-S02 removed `board-holder.state`, which has samples from v0.12), `instance-id.state` (the retired instance-ID cache, which nothing
    writes from v0.07), `localswim-pushed.state` (the push stamps, which `agentspace-push`'s tests check)
    and `stack-parameters.state` (written by a person, never by agentspace). **A schema on the list that
    has samples fails too**, so the list never outlives its reason.
  - **The lease state schema holds the plan schema's `$defs` word for word** (state.md, [What a plan
    lease adds](state.md#what-a-plan-lease-adds), since `Test-Json -SchemaFile` resolves no `$ref` to
    another file): every one of `schemas/plan.input.schema.json`'s `$defs` MUST appear, compared parsed,
    in `leases.state.schema.json`'s, and a missing plan schema fails, never skips.
- **Loads:** No product code. It reads `schemas\state\`, its `samples\` and the `plan.input.schema.json`
  beside the state folder, and nothing else.
- **Class:** Neither, with no program to name, as for the check above, so the "program that prints
  nothing" test does not apply to it. `-StateDir <folder>` points it at a scratch copy of
  `schemas/state`, which is how it was shown to catch a planted bad sample, an invalid sample that
  validates, an unparsable invalid sample and a wrong `$id`.
- **The top-level `test-schemas.ps1` scans `schemas/` and `schemas/v0/` and never `schemas/state/`**: the
  state schemas are this file's. `-StateDir` reads the plan schema from the parent of the folder it
  names, so a planted copy of `schemas/state` needs a `plan.input.schema.json` beside it.

### The idle check's test

**`box/tests/test_agentspace_idle.py` tests `box/system/agentspace-idle-check`** (E0.08-T01-S05,
#0172; D11, D57, D63). **It is not a conformance file:** it drives a shell script that runs on a
host, never a program of the laptop that the harness starts, so the harness, the
`AGENTSPACE_*_CMD` variables and the `test-unmet-` rule do not apply to it. It is a Python
`unittest` file that runs the script as a subprocess and MUST NOT import it.
- **From E1.05-T01-S02 (#0431; D153 F10 to F15, D156 T8, T9, T11) D11's rule is retired**, and its
  `D11Rule` class, its CPU cases and its `IDLE_MINUTES` and `BUSY_CPU_SECONDS` cases are gone with
  it; the paragraph after this one is the file as it stood before, kept for the cases that remain
  in `HorizonRule` and its siblings. **The file now holds**, through four seams
  (`AGENTSPACE_IDLE_STATE`, `AGENTSPACE_IDLE_CONF`, `AGENTSPACE_ALIVE_FILE` and
  `AGENTSPACE_IDLE_PROJECTS`) and a fixed clock (a `date +%s` stand-in), the proof stop's classes:
  `ProofStopBoundary` (59 and 60 minutes, exact), `ProofHeldByATranscript` (a line of any origin, a
  subagent's, the newest of several, a file older than 65 minutes, a line more than 5 minutes
  ahead), `ProofHeldByAStamp` (the proof file's time and never its content), `JustStarted` (this
  boot's start), `NoLongerHeldBySessionsOrCpu`, `SettingsNoLongerRead`, `UnreadableProof` and
  `SessionsStillHoldTheHorizon`. **`test_agentspace_touch.py`** holds `agentspace-touch`'s two forms
  (exit codes, stdout holding only the command's, the 1-second loop, no process left, signals
  forwarded), `/etc/ssh/sshrc` (the stamp, `AGENTSPACE_NO_PROOF=1`, a quiet failure, under `sh` and
  `bash`) and the D63 scan of the three new seams. **`test_agentspace_install.py`** holds the
  proof-of-life step through `AGENTSPACE_INSTALL_ONLY=alive` and `AGENTSPACE_ALIVE_ROOT`: a fresh
  install, a second run that writes nothing, a foreign, symlinked or older sshrc, each failure as
  one warning, and the `AcceptEnv` line read by a real `sshd -T`. **`scripts/test-heavy-gate.sh`**
  holds cases 8 and 9, the gate's run under `agentspace-touch --` and its fallback line.
- **From E1.14-T01-S05 (#0526; D197 K4, K6) two more files are in the folder**, run by the same whole
  discovery and not conformance files. **`test_agentspace_ask.py`** holds `agentspace-ask` against
  stand-ins for the metadata service and Amazon SNS on 127.0.0.1, through its three seams
  (`AGENTSPACE_ASK_METADATA_URL`, `AGENTSPACE_ASK_SNS_URL` and `AGENTSPACE_ASK_SECONDS`), with made-up
  credentials, and its signer against AWS's published vectors. **From E1.14-T02-S05 (#0538; D204 F2)
  the topic is FIFO:** the file holds each request's group and deduplication ID against its message, on
  every try, and the id's UUIDv7 form, and its stand-in for Amazon SNS refuses a Publish without either,
  as AWS does. **`test_agentspace_answer.py`** holds
  `agentspace-answer` with a stand-in named `codex` in a throwaway home, through
  `AGENTSPACE_ANSWER_SECONDS`. **They MUST NOT reach AWS, the host's own metadata service or the real
  Codex.** The way to the real Amazon SNS, its name lookup and TLS, is held by loading `agentspace-ask`
  as a module and sending it to a TLS server on 127.0.0.1, with certificates `openssl` makes for the
  run; where there is no `openssl`, the cases that need one say so and are skipped.
- **From E1.14-T02-S01 (#0530; D197 R1 to R3) one more file is in the folder**, run by the same
  whole discovery and not a conformance file. **`test_agentspace_codex_rules.py`** holds
  `agentspace-codex-rules` with `HOME` pointed at a throwaway folder and the preface's path put under
  the test's own root by `AGENTSPACE_CODEX_RULES_ROOT` (D63), so **no case MAY read or write the real
  `~/.codex` or `~/.claude`**. `AGENTSPACE_CODEX_RULES_PROGRAM` names a planted copy of the program,
  and unset, the program is `box/system/agentspace-codex-rules`. Every preface and `CLAUDE.md` in a
  case is made up: **a test MUST NOT hold a copy of a real one.**
- **From E1.14-T01-S03 (#0524; D197 L1 to L4, as the architect changed L2 after its idle watch)
  Codex's work is proof of life too.** `test_agentspace_idle.py` has a fifth seam,
  `AGENTSPACE_IDLE_CODEX` (the host user's `.codex` folder), which every run of the script sets to a
  throwaway folder, **so no case MAY read the real `~/.codex`**, and the D63 scan of
  `test_agentspace_touch.py` holds that name too. Every rollout line in a case is made up: **a test
  MUST NOT hold a line of a real rollout file.**
  Its classes are `CodexRolloutsHoldTheHost` (`sessions` and `archived_sessions`, a subagent's file,
  the 60-minute edge, the 65-minute window, times ahead, symlinks, the folder's default, read from
  the script's text), `AnIdleCodexDoesNotHold` (its log, model list, databases and the history's main
  file and `-shm` are no proof), `UnreadableCodex` (a folder or file that cannot be read counts as
  proof now), `CodexUnknownForms` (a form the check does not know proves nothing and ends no check),
  `NoCodexFolder` (both streams as before), `ThreadHistoryIsProof` (the non-empty
  `thread_history*.sqlite-wal` alone), `BehindTheThreadHistory` (the line on stderr when that
  history is over 10 minutes newer than the newest rollout line) and `CodexAndClaudeReads` (on a
  Claude Code transcript and on rollout files alike: a NUL byte hides no time, 51 times more than 5
  minutes ahead hide no valid one, and a starting folder that is itself a symlink is read, with no
  symlink below it followed). **Each case names the plant it fails on** (the `C-` names of the
  class's docstring) in a comment of its body or its class.
- **What it covers (before E1.05-T01-S02).** D11's rule, in 7 cases of its `D11Rule` class: power-off after 60 or more
  minutes with no session and no CPU work, none under 60, and each of an SSH session, a Session
  Manager session, a patch run and CPU work keeping the host up. D57's horizon rule, in 15 cases
  of its `HorizonRule` class:
  - **Power-off past the horizon plus the grace** with no session and no patch run, whatever the
    CPU is doing, with the exact line; the grace read from the settings file, 15 replacing an
    invalid one with a warning; and the horizon shown as `@<seconds>` when `date` cannot format it.
  - **No power-off** with an SSH session, a Session Manager session or a patch run past the
    horizon, inside the grace, or with the horizon in the future.
  - **D11's rule alone** with no horizon file, or a garbage, empty or unreadable one, for a host
    busy with CPU work, and with a garbage one for an idle host; and a horizon in the future never
    stopping D11's own idle power-off.
  - **The 22 cases are counted from the file's methods**, not from a run; the run record gives the
    run's own count ([docs/runs/e0.08-t04-s04.md](runs/e0.08-t04-s04.md)).
- **From E0.12-T02-S03 (#0252) it holds 49 cases in six classes**, counted from the file's methods at
  `3c90d25`: the 22 above, and `HorizonParsing` 6 (a horizon ending in a CR, with or without its LF;
  15 digits used and 16 ignored; a horizon with no line feed used), `HorizonBoundary` 3 (one second
  before, at and one second after the horizon plus the grace), `DefaultGrace` 4
  (`HORIZON_GRACE_MINUTES` unset, and no settings file, giving 15) and `SessionManagerWorker` 14 (D78:
  a Session Manager worker counts only while it holds an established connection to `sshd` or runs a
  child of its own). Its stubs gained the forms these need: `ss -Htnp` with a `dport` filter,
  `pgrep -P` and `date +%s`.
- **From E1.2-T01-S04 (#0349; D138, B2) three more classes show a malformed setting taken as
  missing**: `MalformedIdleMinutes`, `MalformedBusyCpuSeconds` and `MalformedHorizonGrace`, each
  over eight values that are not all digits (empty, text, `-5`, `-1`, `1.5`, `+60`, `60min` and a
  padded one). An `IDLE_MINUTES` of any of them powers the host off at 480 minutes and not at 479;
  a `BUSY_CPU_SECONDS` of any of them reads 7 CPU-seconds as activity and 5 as not; a
  `HORIZON_GRACE_MINUTES` of any of them gives 15, with the existing warning, so 14 minutes past
  the horizon does not power off and 16 does. The story's run record gives the counts.
- **From E1.2-T03-S05 (#0359; #0355) `LongIdleMinutes` shows an `IDLE_MINUTES` of more than 9 digits taken as
  missing**: one of 10 digits and one of 20 each power the host off at 480 minutes and not at 479, as
  the Windows check's 9-digit cap does, and one of 9 digits is taken as given.
- **From E1.3-T02-S03 (#0372; #0360, D141 A3) `LongBusyCpuSeconds` shows a `BUSY_CPU_SECONDS` of more
  than 9 digits taken as missing**: one of 10 digits and one of 20 each read 7 CPU-seconds as activity
  and 5 as not, as the Windows check's 9-digit cap does, and one of 9 digits is taken as given.
- **`box/tests/test_agentspace_install.py` is `install.sh`'s own test** (E0.12-T02-S03, #0252; #0193),
  in the same folder, run by the same whole discovery and, like this file, not a conformance file.
  **E0.12-T02-S03 wrote it with 60 cases in five classes** (`NoPathLine` 10, `ExistingPathLine` 28,
  `RefusedValue` 14, `NothingElse` 7 and `WithNoSeam` 1), counted from its methods at `3c90d25`, for
  the edges of the `/etc/environment` `PATH` edit (#0166); **from E1.0-T00-S03 (#0287) it holds more,
  and the story's run record gives the counts**. It runs the install's one step through two seam variables for `box/tests`
  alone (D63), `AGENTSPACE_ENVIRONMENT_FILE` and `AGENTSPACE_INSTALL_ONLY` set to `environment`, and
  `WithNoSeam` runs a copy of `install.sh` from a throwaway folder with neither set.
  **From E1.10-T01-S01 (#0487; D181 H2) the class `CaCheck` tests `install.sh`'s CA check** through
  `AGENTSPACE_INSTALL_ONLY=ca`, which runs that check alone in the script's own folder, as the user
  the test runs as, with the real `ssh-keygen` reading only a throwaway file: the derived line and
  one LF accepted; two key lines, a blank line, CR LF, a comment, no line feed, a word that is no
  base64, plain text, a base64 word that is no key, a truncated key, an rsa and an ecdsa key, and
  an rsa key's base64 named `ssh-ed25519`, each refused with exit 1 and the one message; a missing
  and an empty file keeping their own message; and a run of an accepted and of a refused file that
  writes and touches nothing under a throwaway tree but the warnings file's emptying.
- **From E1.0-T00-S03 (#0287) the same file also tests `install.sh`'s CloudWatch agent step**
  (D120, D121; [operator.md, What sync installs](operator.md#what-sync-installs)), in classes of
  its own. **The file's and the folder's counts are not given here: the story's run record gives
  the counts**, from the head's methods and its run.
  - **Its seam is two variables for `box/tests` alone (D63)**: `AGENTSPACE_INSTALL_ONLY` set to
    `cloudwatch`, which runs the agent's step alone, its lines included, and exits 0 whatever the
    step did, touching nothing else (no CA check, no file of the install's other steps); and
    `AGENTSPACE_CLOUDWATCH_RECORD`, the file the step writes in place of
    `/etc/agentspace/cloudwatch-agent.json`. Messages name the real path whatever the seam names.
    **Any other value of `AGENTSPACE_INSTALL_ONLY` is refused** with
    `install.sh: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the ones it takes are environment, cloudwatch, swap, alive, ca, sshd, gh, forwards and codex`
    on stderr and exit 1, and a case MUST assert that text (`swap` added by E1.0-T01-S03, #0302). No unit, script or file that `sync`
    installs or runs sets either, and `install.sh`'s header comment names both.
  - **A case runs a copy of `install.sh` and `cloudwatch-agent.json` from a throwaway folder that
    holds no `agentspace_ca.pub`**, as `WithNoSeam` does, so a script that ignored the seam stops at
    the CA check.
  - **Every program the step starts is a stand-in first on `PATH`**: `dpkg`, `dpkg-query`, `curl`,
    `sha256sum`, `apt-get`, `timeout`, `amazon-cloudwatch-agent-ctl` and `systemctl`, but the file
    tools `mktemp`, `cmp` and `install`, which run as themselves, so a case fails them by the files
    it gives them: `TMPDIR` naming a folder that is not there (`mktemp exited 1`), and the record's
    path under a regular file (`install exited 1`). **Each appends one line
    per call to `calls` in its folder: its name, then each argument, joined by a tab**, so a case
    asserts every call, its order and its arguments exactly, never skipping one. Each answers from
    a file in its folder, on the stream the real program prints to: `dpkg --print-architecture`
    prints `arch` (`arm64` by default) on stdout; `dpkg-query` prints `installed` on stdout and
    exits 0, or prints `dpkg-query: no packages found matching amazon-cloudwatch-agent` on stderr
    and exits 1 when that file is absent; `curl` copies `package` to the path after `-o` and exits
    0, or exits the number in `curl-exit` with `curl: (22) The requested URL returned error: 404` on
    stderr, and **writes only inside the case's temp folder**: any other path is refused with
    `curl: (23) Failure writing output to destination` on stderr and exit 23, so a planted step that
    lost its folder writes nothing outside the case's tree; `sha256sum <file>` prints the `sha256` file's text, two spaces and `<file>` on stdout,
    and records the bytes it was given; `apt-get` records its environment's `DEBIAN_FRONTEND`
    too, prints a line on stdout, writes `installed` with the pinned version on success and exits
    `apt-exit` (0 by default); the ctl prints the real ctl's lines on stdout and exits `ctl-exit`
    (0 by default), and on 0 with `-s` writes `active` and `enabled`; `timeout` records its own
    call, then skips its options (`-k` and `-s` with their values, and the long ones) and the
    duration and starts the rest of its arguments, as the real one does, and exits with that
    program's status, or with the number in `timeout-exit` (124 as the real one answers when the
    limit ran out, 137 when `-k`'s kill was needed), so the ctl's call is asserted with its
    `timeout -k 10 120` before it (D121, as amended: 130 seconds at most); and
    `systemctl is-active` and `is-enabled`, with or without `--quiet`, answer from `active` and
    `enabled` as systemctl does.
    **A stand-in `sha256sum` is what gives a stand-in package the pinned hash**, so no seam
    overrides the product's pin.
  - **What its cases show** is operator.md's [Which checks show it](operator.md#which-checks-show-it)
    rows for E1.0-T00-S03: the constants against operator.md's table, the config file against its
    block, every call in order on a host with none, a hash that differs installing nothing, the
    idempotent and replacing paths, each failure as a warning with exit 0 and its reason exactly
    (operator.md's list, the download's folder (`L-MKTEMP`), the ctl stopped at its limit, the
    record's write (`L-RECORD-RC`) and the two checks after it among them), the bounds (`--max-time 600`,
    `DPkg::Lock::Timeout=300` and `timeout -k 10 120` before the ctl, each in its exact call, a
    plant that drops `-k 10` failing it (`L-NOKILL`), and no
    `timeout` before `apt-get` or `dpkg` anywhere in `install.sh`), and the seam itself.
    **Each case names the plant it fails on**, and a plant's verdict is its target cases failing and
    no case tagged with it passing.
- **From E1.0-T01-S03 (#0302) the same file also tests `install.sh`'s swap step** (D127, part 3;
  [operator.md, What sync installs](operator.md#what-sync-installs)), in classes of its own. **The
  story's run record gives the counts**, from the head's methods and its run.
  - **Its seam is two variables for `box/tests` alone (D63)**: `AGENTSPACE_INSTALL_ONLY` set to
    `swap`, which runs the swap step alone, its line or its warning included, and exits 0 whatever
    the step did, touching nothing else; and `AGENTSPACE_SWAP_ROOT`, a folder the step puts before
    each of `/swapfile`, `/proc/swaps`, `/etc/systemd/system/swapfile.swap`,
    `/etc/sysctl.d/60-agentspace-swap.conf` and, from E1.0-T05-S02 (#0303, D132), the bootstrap's
    marker `/var/lib/agentspace/bootstrapped`, which `SwapBase` puts in every case unless the case
    removes it. `df`'s argument stays `/`, and messages name the real
    paths whatever the seam names. No unit, script or file that `sync` installs or runs sets
    either, and `install.sh`'s header comment names both. A case runs a copy of `install.sh`,
    `swapfile.swap` and `60-agentspace-swap.conf` from a throwaway folder that holds no
    `agentspace_ca.pub`, so a script that ignored the seam stops at the CA check.
  - **Every swap program the step starts is a stand-in first on `PATH`**, the swap classes' own
    set, separate from the CloudWatch classes': `df`, `fallocate`, `mkswap`, `swapon`, `swapoff`,
    `timeout`, `systemctl` and `sysctl`, each appending its call, tab-joined, to `calls`, each
    printing on the stream the real program prints to, and each refusing any path outside the
    case's folder. `stat`, `chmod`, `rm`, `cmp` and `install` run as themselves on the throwaway
    tree, and a case fails them by the files it gives them. **No case runs the real `swapon`,
    `swapoff`, `mkswap`, `fallocate` on a real path, `systemctl enable` or `sysctl -w`**, and the
    swap classes SHOULD skip when run as root, as `WithNoSeam` does.
  - **The owner rule (R3, A2) reads `stat -c '%u'`**: an unlisted file is removed only when that
    prints `0`, so a case run as another user shows the removal through a `stat` stand-in that
    answers `0` for `%u` alone and runs the real `stat` otherwise, and shows the refusal with the
    case's own file.
  - **What its cases show** is operator.md's [Which checks show it](operator.md#which-checks-show-it)
    rows for E1.0-T01-S03, and **each case names the plant it fails on** (the `S-` plants of the
    story's pins, `S-FOREIGN` among them); a plant's verdict is its target cases failing and no case
    tagged with it passing.
  - **From E1.0-T05-S02 (#0303, D132) `SwapBeforeBootstrap` runs the step with no marker, and
    `BootstrapMarker` checks `box/bootstrap.sh`'s text**, each check proven first on a planted text
    it refuses. Their cases carry the `ds` plants of [E1.0-T05-S02's
    plants](#e10-t05-s02s-plants) as `(plant <id>-<name>)` in a comment of the case's body.
- **From E1.0-T00-S03 (#0287) `test_agentspace_idle.py` shows that a host running only the
  CloudWatch agent reads idle** (D78, D120; D121's 3 CPU-seconds): the existing two-run shape, a
  second `/proc/stat` 3 CPU-seconds above the first (`300` jiffies at a `getconf CLK_TCK` of 100,
  computed from `getconf` in the test, never assumed), `amazon-cloudwatch-agent` among the stub
  `pgrep`'s processes, no session, and the last activity 490 minutes ago, powering off with
  `Idle for 490 min (limit 480); powering off` (480 since D137); and the same at 30 minutes printing
  `Idle for 30 min of 480 (CPU 3 s since last check)`. **Its settings file is the repository's
  `box/system/idle.conf`, never a copy of the test's**, so a plant that lowers the shipped threshold
  fails it. `box/windows/tests/test-agentspace-idle-check.ps1` holds the Windows twin, with
  `cpu_busy_ticks` 30,000,000 above the base and `box/windows/idle.conf`.
- **Its seams** are the three variables D63 pins for `box/tests` alone: `AGENTSPACE_IDLE_STATE` (the
  state folder, `/run/agentspace` unset), `AGENTSPACE_IDLE_CONF` (the settings file,
  `/etc/agentspace/idle.conf` unset) and `AGENTSPACE_PROC_STAT` (the CPU reading, `/proc/stat`
  unset). Each case builds a throwaway tree of its own and puts stub `ss`, `pgrep` and `systemctl`
  commands first on `PATH`, and `date` for the one case that needs it, so **the real `/run`,
  `/etc` and `/proc` are never read, and `systemctl poweroff` is only a stub that records its
  arguments.** A test MUST NOT print the values of the environment it builds. The script's path
  comes from the test's own variable `AGENTSPACE_IDLE_CHECK`, `../system/agentspace-idle-check`
  beside the test unset.
- **How it is run:** from the repository's root, in a Linux environment, with
  `python3 -I -m unittest discover -v -s box/tests -p test_agentspace_idle.py` for this file alone, **and
  with `python3 -I -m unittest discover -v -s box/tests -p 'test_agentspace_*.py'` for the whole folder**,
  which is what a whole-suite run's box result MUST be. That is WSL's Ubuntu on the laptop, or a host.
  **The whole discovery runs 172 tests at v0.10-T04 and again at v0.11-T04** (the architect's ruling for E0.10-T04-S03, #0223; [docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md#the-boxs-tests)):
  `test_agentspace_agents.py` 51, `test_agentspace_footprint.py` 82, `test_agentspace_idle.py` 22 and
  `test_agentspace_sample.py` 17, each file alone printing `OK`
  ([docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md#the-boxs-tests)). **At v0.12-T04 it runs 259**
  (the whole pattern, in WSL, at `main`'s build of 3c90d25): `test_agentspace_agents.py` 51,
  `test_agentspace_footprint.py` 82, `test_agentspace_idle.py` 49, `test_agentspace_install.py` 60 and
  `test_agentspace_sample.py` 17, counted by file from the run's own result lines
  ([docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md)). **From E1.0-T00-S03 (#0287) it runs more**,
  in `test_agentspace_install.py` and `test_agentspace_idle.py`, and the story's run record gives
  the counts. **The one-file command is not
  the box's result**: v0.10-T04's crates-and-box runner ran it with that pattern and covered 22 of the 172,
  and the architect caught the gap, so a runner MUST give the whole pattern. **A test and a test run MUST
  NOT start WSL, except a whole-suite run's crates-and-box runner** (E0.08-T04-S04, #0185, and
  E0.10-T04-S03, #0223; T03's ruling,
  [handoff-v0.08.md, Rulings made during v0.08](handoff-v0.08.md#rulings-made-during-v008), on
  #0181's card): **that runner is the only run that starts it for these files**, as its tasking says
  how; the result is in the run record. A test that needs a bash on the laptop uses Git for Windows' bash.
- **Four parts of operator.md's idle-check row had no method in the file's 22, and no live check
  showed them, so they were gaps** (read from the file's methods): a horizon holding a CR; a horizon
  of 16 digits; D11's rule one second before the horizon plus the grace (the nearest case, a horizon
  5 minutes past with a grace of 15, was far from the boundary); and `HORIZON_GRACE_MINUTES` not set
  giving 15 (only an invalid value, and a value of 7, were tested). **The four were carded as #0192**
  (Backlog; the architect, 2026-11-22, for v0.08-T04), **and E0.12-T02-S03 (#0252) covers them**:
  `HorizonParsing`'s CR and 16-digit cases, `HorizonBoundary` and `DefaultGrace`.
- **What it does not show is live** (D62): that the check on a host with no seam set powers the host
  off past its horizon plus the grace with the laptop away, and the horizon file as a real guard
  run writes it, which are E0.08-T05-S01's ([Coverage of the operator and the
  keeper](#coverage-of-the-operator-and-the-keeper), v0.08's rows).

### The live-box check

#### `scripts/check-forward-release.ps1` (about 360 lines): neither kind

- **Does:** Checks that sshd on the box drops a dead client's session within a bound, and that a
  live idle session survives twice the bound (card #0044). It is run by hand,
  `pwsh -NoProfile -File scripts\check-forward-release.ps1 -Alias <alias>`.
- **Needs:** A ready lease's alias and a real box. It starts its own `ssh -N` processes against
  the box, and takes at least 4 minutes against the default 120-second bound. It creates, renews
  and releases nothing, and does not edit `~/.ssh`.
- **Class:** Neither. It is a live acceptance check of the box's sshd, not a laptop conformance
  check, and it is not a `test-*.ps1`. It stays in `scripts/`, and the conformance suite does not
  cover it ([The gaps](#the-gaps)).

## The header line in each script

**History (E0.06-T06-S01, 2026-11-20):** the prototype's suites that carried these headers were
removed, so what is left of this section is the headers of the files in `conformance/`.

**Each suite sorted above, and the keeper's stub, carries one comment line, right after any
`#Requires` line, that says its class and points here** (a `REM` line in the `.cmd`).
`scripts\check-forward-release.ps1` is a live check of the box, not a suite, and carries none: this
page is the only place that sorts it. The wording is one of these:

| Class | The header line |
|---|---|
| Prototype code | `# Prototype code under D34: the rewrite MUST NOT read this suite. See docs/conformance.md.` |
| Mixed | `# Mixed under D34: its process checks are conformance in method and its in-process checks are prototype code; the rewrite MUST NOT read this suite. See docs/conformance.md.` |
| Conformance in method | `# A conformance check in method under D34, not yet moved to conformance/: the rewrite MAY read it only once it is moved. See docs/conformance.md.` |
| The keeper suite | The same line, and says its three installer cases are prototype code |
| Neither (the schemas check) | `# A spec self-check under D34: it drives no program and loads no prototype code; the rewrite MAY read it only once it is moved to conformance/. See docs/conformance.md.` |
| A stub for `ssh` | `REM A stub for ssh (a program outside agentspace) used by a conformance check in method not yet moved to conformance/. See docs/conformance.md.` |

## Which spec section each check would enforce

**By spec section, for every check sorted above as conformance or conformance in method, and for
the prototype-code checks that can be rewritten as one.** A section of `docs/state.md`,
`docs/driver.md` or `docs/keeper.md` is cited by the title of its section, and each of those docs
exists, so every link to one resolves (B-36).

| Check group | Spec sections it would enforce |
|---|---|
| Help at every level, and `--help` in any position | [docs/lease-api.md](lease-api.md): Commands (every layer), Command lines |
| Usage errors | lease-api.md: Command lines, Exit codes and errors, Messages |
| `invalid_value` and `out_of_range` | lease-api.md: Values (each subsection), Exit codes and errors |
| The error schema refuses a line feed | lease-api.md: Schemas |
| The normalizer probes | lease-api.md: Input tolerance, Values, Times |
| The state file group | [docs/state.md](state.md): The lease state file; lease-api.md: States, Fields, Output |
| A failed update changes nothing; an invalid file is `internal` | lease-api.md: Concurrency and atomicity, Exit codes and errors; state.md: The lease state file |
| Concurrent writers and a reader | lease-api.md: Concurrency and atomicity; state.md: Concurrency |
| `create` and `get`: a ready lease, TTL, uppercase ID, unsatisfiable, tolerant command line, a failed write | lease-api.md: `create`, `get`, States, Times, The credential; state.md: A lease's credential |
| `renew`, `release` and `list` | lease-api.md: `renew`, `release`, `list`, States; state.md: A lease's credential |
| The certificate's fields | lease-api.md: The credential; state.md: A lease's credential, The CA |
| The alias file and the `Include` line | lease-api.md: The credential, Environment; state.md: A lease's credential |
| Unsatisfiable `create`; a failed alias step | lease-api.md: `create`, States, Fields (`reasons`), Concurrency and atomicity; [docs/driver.md](driver.md) |
| The schemas check | lease-api.md: Schemas, Values (TTL) |
| `-Alias` refusals, and `ssh-proxy.cmd`'s argument refusals | [docs/operator.md](operator.md): Command line, The ProxyCommand |
| D1 at connect time (expected to fail against the prototype) | operator.md: What a caller sees (D1, card #0087), The test seam, The ProxyCommand |
| `ca` | operator.md: ca; [docs/state.md](state.md): The CA (Its files, Its checks) |
| The token push (expected to fail against the prototype) | operator.md: The token push (When it runs, What the laptop reads, The time zone, The stamp, What the laptop sends, What the laptop checks, Secrecy), The test seam; state.md: The push stamp |
| The ProxyCommand's steps (expected to fail against the prototype) | operator.md: The ProxyCommand, The test seam |
| `down`, `status` and `grow` (expected to fail against the prototype) | operator.md: down, status, grow, AWS failures, Calls by command, The test seam |
| The usage errors and help texts (expected to fail against the prototype) | operator.md: Command line, The top level, the Help block of each command, Streams |
| The start paths of `up` (expected to fail against the prototype) | operator.md: Starting a host and waiting for it, What up waits for, Calls by command, The test seam |
| A failed `create` whose cleanup fails (expected to fail against the prototype) | lease-api.md: Concurrency and atomicity, Exit codes and errors (the `internal` message); state.md: Creation, in order |
| The keeper's cases (one pass) | [docs/keeper.md](keeper.md): Log lines, Locks, Starting a holder; state.md: The keeper's files |
| The keeper's `-Watch` cases | keeper.md: Log lines, Locks, Starting a holder |
| The keeper's files against `schemas/state/` | [docs/state.md](state.md): The keeper's files (the holder record, a holder's launch files), and its Q13; keeper.md: The handshake |

**v0.07's rows** (E0.07-T04-S03, #0157), one per group of T04's new files, by the spec tables that
assign v0.07's cases: [driver.md, Conformance cases for v0.07](driver.md#conformance-cases-for-v007)
(C1 to C32), [operator.md, Which checks show it](operator.md#which-checks-show-it) and
[keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project)
(H1 to H18). [The files that are expected to fail](#the-files-that-are-expected-to-fail) gives each
file's cases.

| Check group | Spec sections it would enforce |
|---|---|
| `unknown_project` for a project with no host and not on the list (`no_capacity` until v1.13), `no_capacity` for one listed for another platform alone, and the list against the registry (C1, C2, C17, C21, C24, C32) | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease), [Unsatisfiable requests](driver.md#unsatisfiable-requests); [state.md, The project list](state.md#the-project-list), [The host registry](state.md#the-host-registry); [lease-api.md, `create`](lease-api.md#agentspace-lease-create) |
| `pending` from `create`, and the provisioning run's start (C5 to C10, C16, C18, C22, C23, C27 to C31) | [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run); [state.md, The host registry](state.md#the-host-registry), [The provisioning run's start](state.md#the-provisioning-runs-start), [The provisioning run's lock](state.md#the-provisioning-runs-lock), [The host registry lock](state.md#the-host-registry-lock); [lease-api.md, Environment](lease-api.md#environment) |
| A lease alias for a `ready` host, swimcoach's as any project's, and `unknown_project` for swimcoach with no `hosts.json` and no list, `no_capacity` until v1.13 (C3, C4, C20) | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease); [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host), [The alias file](state.md#the-alias-file) |
| A `pending` lease's `get`, `list` and `release` (C11 to C15, C19, C25, C26) | [driver.md, check_pending](driver.md#check_pending), [Release a lease](driver.md#release-a-lease), [The boundary](driver.md#the-boundary), [Starting a provisioning run](driver.md#starting-a-provisioning-run); [state.md, Release, and what it leaves](state.md#release-and-what-it-leaves); [lease-api.md, `get`](lease-api.md#agentspace-lease-get), [`list`](lease-api.md#agentspace-lease-list), [`release`](lease-api.md#agentspace-lease-release) |
| The operator's `-Host` and `-All`, the registry, `deploy -Host`, the stack's status, `stack-parameters.json`, `-InstanceType`, the operator's folder and its sweep, and signing | [operator.md, Command line](operator.md#command-line), [Which host a command acts on](operator.md#which-host-a-command-acts-on), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it), [Every host at once: `-All`](operator.md#every-host-at-once--all), [deploy](operator.md#deploy), [The stack](operator.md#the-stack), [The operator's folder, one per command](operator.md#the-operators-folder-one-per-command), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host), [up](operator.md#up), [down](operator.md#down), [status](operator.md#status), [grow](operator.md#grow); [state.md, The host registry](state.md#the-host-registry), [The operator's key and certificate](state.md#the-operators-key-and-certificate) |
| `provision`, `place_pending` and the ready-host rule; `bootstrap`; `sync -Host` and `sync -All` | [operator.md, provision](operator.md#provision), [bootstrap](operator.md#bootstrap), [sync](operator.md#sync), [Every host at once: `-All`](operator.md#every-host-at-once--all), [The test seam](operator.md#the-test-seam); [driver.md, place_pending](driver.md#place_pending); [state.md, The provisioning run's log](state.md#the-provisioning-runs-log), [The provisioning run's lock](state.md#the-provisioning-runs-lock), [The project list](state.md#the-project-list) |
| The ProxyCommand's host, its `instance_id` write and the push stamp per host; the operator's alias file and certificate | [operator.md, The ProxyCommand](operator.md#the-proxycommand), [From the ProxyCommand](operator.md#from-the-proxycommand), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host), [The stamp](operator.md#the-stamp); [state.md, Which host a connection reaches](state.md#which-host-a-connection-reaches), [A host's push stamp](state.md#a-hosts-push-stamp), [A host's operator alias](state.md#a-hosts-operator-alias), [The operator's key and certificate](state.md#the-operators-key-and-certificate), [Agentspace's host keys](state.md#agentspaces-host-keys) |
| The keeper per host (H1 to H18), each host's holder log, and the registry's read failures | [keeper.md, Hosts](keeper.md#hosts), [The order of a pass](keeper.md#the-order-of-a-pass), [Which host a lease is on](keeper.md#which-host-a-lease-is-on), [The hosts of a pass](keeper.md#the-hosts-of-a-pass), [Which lease](keeper.md#which-lease), [Stopping a holder](keeper.md#stopping-a-holder), [Idle](keeper.md#idle), [Watching](keeper.md#watching), [The keeper's wait](keeper.md#the-keepers-wait), [Release grace](keeper.md#release-grace), [Locks](keeper.md#locks), [Log lines](keeper.md#log-lines), [Reasons](keeper.md#reasons), [The holder's log](keeper.md#the-holders-log), [Stopping and starting the keeper](keeper.md#stopping-and-starting-the-keeper); [state.md, Another host's holder](state.md#another-hosts-holder), [The host registry](state.md#the-host-registry) |
| #0138: a missing `board-holder.json` tolerated by the keeper files' cleanup | No section of its own: it changes how a case cleans up, and each case keeps the sections it enforced |
| The state schemas' samples | [state.md, The host registry](state.md#the-host-registry), [The project list](state.md#the-project-list); the schemas in `schemas/state/` and their samples |

**v0.08's rows** (E0.08-T04-S04, #0185), one per group of T04's new files, by the spec tables that
assign v0.08's cases: [operator.md, Which checks show it](operator.md#which-checks-show-it),
[keeper.md, Conformance cases for the guard's start](keeper.md#conformance-cases-for-the-guards-start)
(G1 to G16) and [driver.md, Conformance cases for v0.08](driver.md#conformance-cases-for-v008) (R1 to
R15). [The files that are expected to fail](#the-files-that-are-expected-to-fail) gives each file's
cases.

| Check group | Spec sections it would enforce |
|---|---|
| `guard`: which hosts a live lease explains, the stop, the unexplained line, `provision.lock`, the horizon it sends, `guard.lock`, the failures and every `guard.log` line | [operator.md, guard](operator.md#guard); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon), [The guard's log](state.md#the-guards-log), [The guard's lock](state.md#the-guards-lock); D56, D57 |
| `status -All`'s `Leases` and `Guard` lines | [operator.md, status](operator.md#status), [status -All](operator.md#status--all); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon); D60 |
| `grow`'s refusal of `-GiB 0` and a negative `<n>` | [operator.md, grow](operator.md#grow), [Exit codes](operator.md#exit-codes); D61 (#0164, pin P7) |
| `sync`'s patch wait, and `up` not waiting on a failed patch run | [operator.md, sync](operator.md#sync), [The patch wait](operator.md#the-patch-wait), [Starting a host and waiting for it](operator.md#starting-the-box-and-waiting-for-it); D61 (#0163; pins P13, P21, P24) |
| #0167: no push at a start with a current stamp, one `The host is ready.` from a ProxyCommand connection whose push is due, two under `AGENTSPACE_DIAGNOSTIC`, a push that fails still showing its ssh's error lines | [operator.md, The stamp](operator.md#the-stamp), [What the laptop sends](operator.md#what-the-laptop-sends), [What the laptop checks](operator.md#what-the-laptop-checks), [up](operator.md#up), [What a caller sees](operator.md#what-a-caller-sees-d1-card-0087); D61 (P14) |
| The keeper's start of the guard (G1 to G16) | [keeper.md, Conformance cases for the guard's start](keeper.md#conformance-cases-for-the-guards-start), [Starting the guard](keeper.md#starting-the-guard), [When the keeper starts it](keeper.md#when-the-keeper-starts-it), [How the keeper starts it](keeper.md#how-the-keeper-starts-it), [guard.lock: tried, never held](keeper.md#guardlock-tried-never-held), [What a failed start changes](keeper.md#what-a-failed-start-changes), [The guard's environment](keeper.md#the-guards-environment), [Usage errors](keeper.md#usage-errors), [board-holder-keeper.lock: one keeper at a time](keeper.md#board-holder-keeperlock-one-keeper-at-a-time); [state.md, The guard's lock](state.md#the-guards-lock); D56, D62, D63 |
| The keeper's idle backstop, the proof-of-life check from #0432 (A1 to A23) | [keeper.md, The idle backstop](keeper.md#the-idle-backstop), [A host's proof of life](keeper.md#a-hosts-proof-of-life), [A running host's read](keeper.md#a-running-hosts-read), [When it runs](keeper.md#when-it-runs), [The keeper's end](keeper.md#the-keepers-end), [A check](keeper.md#a-check), [What a check changes](keeper.md#what-a-check-changes), [Its programs](keeper.md#its-programs), [Its log](keeper.md#its-log), [Its arguments](keeper.md#its-arguments), [Usage errors](keeper.md#usage-errors); [state.md, What a recorded touch adds](state.md#what-a-recorded-touch-adds), [The keeper's logs](state.md#the-keepers-logs); D153 F10, F11, F13; D156 T10, T11; D171 G2, G5; D172 K3, K8; D191 I4, I5; D206 W3 |
| A hold-off line's refusal reason (R1 to R6) | [keeper.md, The holder's log](keeper.md#the-holders-log), [Release grace](keeper.md#release-grace), [A keeper's own lines](keeper.md#a-keepers-own-lines); D191 F7 |
| `release` ending the lease's own connections and ssh clients, and writing `release.log` (R1 to R15) | [driver.md, Conformance cases for v0.08](driver.md#conformance-cases-for-v008), [Ending a lease's connections](driver.md#ending-a-leases-connections), [Each with its tree](driver.md#each-with-its-tree), [The order of a release](driver.md#the-order-of-a-release), [An ssh client's destination](driver.md#an-ssh-clients-destination), [Which processes are the alias's clients](driver.md#which-processes-are-the-aliass-clients), [The count](driver.md#the-count), [Where the count is logged](driver.md#where-the-count-is-logged); [state.md, The release log](state.md#the-release-log); [lease-api.md, `release`](lease-api.md#agentspace-lease-release); D59 |
| The idle check, D11's rule and D57's horizon | [operator.md, The idle check and the lease horizon](operator.md#the-idle-check-and-the-lease-horizon); D11, D57 |

**v0.09's rows** (E0.09-T04-S03, #0207), one per group of T04's new files, by the spec tables that
assign v0.09's cases: [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009)
(Z1 to Z16) and v0.09's part of [operator.md, Which checks show it](operator.md#which-checks-show-it).
[The files that are expected to fail](#the-files-that-are-expected-to-fail) gives each file's
cases.

| Check group | Spec sections it would enforce |
|---|---|
| The four sizes met at their types, and `unsupported_size` for any other (Z1, Z2) | [driver.md, What it supports](driver.md#what-it-supports), [Sizes and instance types](driver.md#sizes-and-instance-types), [On a `ready` host](driver.md#on-a-ready-host); [lease-api.md, Size](lease-api.md#size), [Fields](lease-api.md#fields); D65, D71 |
| Place on a `ready` host by its type and the project's leases: met at once, `no_capacity` with D66's message, `pending` and a resizing run, a record with no type or one the map does not hold, a held `provision.lock`, the 5-minute rule, no CA, another state folder, and a `pending` lease holding every new one (Z3 to Z11, Z13, Z14) | [driver.md, On a `ready` host](driver.md#on-a-ready-host), [Starting a provisioning run](driver.md#starting-a-provisioning-run), [A resizing run](driver.md#a-resizing-run); [lease-api.md, Fields](lease-api.md#fields), [A host's life follows its leases](lease-api.md#a-hosts-life-follows-its-leases); [state.md, The instance type](state.md#the-instance-type); D66, D67, D68 |
| The box by its type, and the type a missing `hosts.json` implies and never writes (Z12, Z15, Z16) | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease), [What is true of today's box](driver.md#what-is-true-of-todays-box); [state.md, The host registry](state.md#the-host-registry), [The instance type](state.md#the-instance-type); D66's change (pins P2c, P31) |
| `deploy` by size: `-InstanceType` for every host, the box's arguments, the record of the type, step 4's removal, a failure after a successful deploy, and a person's deploy holding `provision.lock` | [operator.md, Command line](operator.md#command-line), [deploy](operator.md#deploy), [Which checks show it](operator.md#which-checks-show-it); [state.md, The instance type](state.md#the-instance-type), [The host registry lock](state.md#the-host-registry-lock); D67 and its changes (pins P11, P34) |
| `provision`'s type from the lease state file, its locks, its log lines and step 9's `place refused` and `place left` | [operator.md, provision](operator.md#provision); [driver.md, A resizing run](driver.md#a-resizing-run), [place_pending](driver.md#place_pending); [state.md, The lease state lock](state.md#the-lease-state-lock), [The instance type](state.md#the-instance-type), [The provisioning run's log](state.md#the-provisioning-runs-log); D68 and its changes (pins P26, P35, P37) |

**v0.10's rows** (E0.10-T04-S03, #0223), one per group of T04's new files, by the spec tables that
assign v0.10's cases: [driver.md, Conformance cases for v0.10](driver.md#conformance-cases-for-v010)
(Y1 to Y5), v0.10's part of [operator.md, Which checks show it](operator.md#which-checks-show-it) and
[lease-api.md, Changes from v0](lease-api.md#changes-from-v0). [The files that are expected to
fail](#the-files-that-are-expected-to-fail) gives each file's cases.

| Check group | Spec sections it would enforce |
|---|---|
| `create --plan` picking the size, a plan's busiest turn, its agents at once and its peak (`test-plan-sizes.ps1`) | [lease-api.md, Plan](lease-api.md#plan), [`create`](lease-api.md#agentspace-lease-create); D73, D74, D75 |
| `sized_for` in every state and every command that prints a lease, and no output holding the plan (`test-plan-sized-for.ps1`) | [lease-api.md, Fields](lease-api.md#fields), [Output](lease-api.md#output); D75 |
| `plan_too_large`, `--plan` with `--size`, the refusals of a plan with their messages and the order the values are checked in (`test-plan-errors.ps1`) | [lease-api.md, Plan](lease-api.md#plan), [Fields](lease-api.md#fields), [`create`](lease-api.md#agentspace-lease-create), [Command lines](lease-api.md#command-lines), [Exit codes and errors](lease-api.md#exit-codes-and-errors), [Messages](lease-api.md#messages); D74, D75, D81 |
| Contract v1 keeping v0 for a command line with no `--plan`, and v0's schemas kept (`test-v1-compatible.ps1`, and `test-schemas.ps1` over `schemas/v0/`) | [lease-api.md, Versioning](lease-api.md#versioning), [Changes from v0](lease-api.md#changes-from-v0), [Schemas](lease-api.md#schemas); D76, D80 |
| A run due at once after a run that succeeded, and 5 minutes for retries (Y1 to Y5, `test-unmet-pending-due-after-success.ps1`) | [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run), steps 2 and 4, and "After the run"; [state.md, The host registry](state.md#the-host-registry), [The last success](state.md#the-last-success); D77 (pins P22, P24, P31) |
| `provision` removing `last_success_at` at step 3, writing it at step 9's end, and writing none for a run that did not succeed (`test-unmet-host-provision-success.ps1`) | [operator.md, provision](operator.md#provision), [Which checks show it](operator.md#which-checks-show-it); [state.md, The last success](state.md#the-last-success), [The order of the locks](state.md#the-order-of-the-locks); [driver.md, Lock order](driver.md#lock-order); D77 (pins P22 to P24) |
| A program variable that names something that cannot be run, never falling back to the default (`test-unmet-seam-cannot-run.ps1`) | [operator.md, The test seam](operator.md#the-test-seam), "What each one does"; #0227 |
| The state schemas' samples: the lease state file with plan leases and a `plan_too_large` record, the host registry's `last_success_at`, and every state schema holding a sample or named as having none | [state.md, What a plan lease adds](state.md#what-a-plan-lease-adds), [The last success](state.md#the-last-success), [The host registry](state.md#the-host-registry); the schemas in `schemas/state/` and their samples; D74, D77 |

**v0.12's rows for the shared and Linux parts** (E0.12-T01-S04, #0248), one per group of the planned
cases of [v0.12's planned cases for the shared and Linux parts](#v012s-planned-cases-for-the-shared-and-linux-parts)
(W1 to W19), by the spec sections that give them; operator.md's v0.12 text and the driver's and lease
CLI's cases are the other stories'. A pin is cited as the architect ruled it, 2026-11-26, for
v0.12-T01.

| Check group | Spec sections it would enforce |
|---|---|
| `-Platform` on the eight commands, its normalization, its refusal and its help (W1 to W5) | [operator.md, Command line](operator.md#command-line), [Exit codes](operator.md#exit-codes), [The top level](operator.md#the-top-level), [guard](operator.md#guard), [ca](operator.md#ca); D91, D98; pins P1, P2, P9, P21, P38 and P39 |
| The host a command acts on, by project and platform, and the host registry's key (W6 to W8) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [From the command line](operator.md#from-the-command-line), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host), [provision](operator.md#provision); [state.md, The host registry](state.md#the-host-registry), [The project list](state.md#the-project-list); D91; pins P3, P12, P16, P44 and P46 |
| `deploy` passing the platform's image, and `sync` building for the host's platform (W9, W10) | [operator.md, deploy](operator.md#deploy), [The stack](operator.md#the-stack), [sync](operator.md#sync), [Environment variables](operator.md#environment-variables), [The operator's folder, one per command](operator.md#the-operators-folder-one-per-command); D44, D94; pins P41 and P43 |
| `status -All`'s platform, and the order and builds of `-All` (W11, W12) | [operator.md, status -All](operator.md#status--all), [Every host at once: `-All`](operator.md#every-host-at-once--all); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon); D60, D91; pins P12, P40 and P46 |
| The guard explaining a host by a live lease of its platform, its horizon per host, and each host's own lock (W13 to W15) | [operator.md, guard](operator.md#guard), [The idle check and the lease horizon](operator.md#the-idle-check-and-the-lease-horizon); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon), [The guard's log](state.md#the-guards-log); D56, D57, D91 |
| The ProxyCommand's host by project and platform, its host alias and what it writes per host (W16 to W18) | [operator.md, The ProxyCommand](operator.md#the-proxycommand), [From the ProxyCommand](operator.md#from-the-proxycommand), [The stamp](operator.md#the-stamp); [state.md, Which host a connection reaches](state.md#which-host-a-connection-reaches), [A host's operator alias](state.md#a-hosts-operator-alias), [A host's push stamp](state.md#a-hosts-push-stamp); D49, D91; pins P7, P8, P12 and P13 |
| `linux/arm64` unchanged: the whole suite at `main`'s counts or more (W19) | D87, D91, D100; pins P20 and P22 |

## The files that are expected to fail

**History (E0.06-T06-S01, 2026-11-20): the prototype is gone, so these files are now ordinary
checks that the Rust programs pass** (the note at the top of this page). What follows says what each file showed against the prototype, and a `FAIL` in
any of them is now a defect.

**RFC 2119 keywords again.** Every file in `conformance/` named `test-unmet-<what>.ps1` checks a
MUST that the prototype does not meet yet (E0.04-T03-S03, #0086; the pins of v0.04-T03). It says
so in its header, with the requirement and its card.

- **Every other check file passes against the prototype in full, with one exception.**
  `conformance/lease-cli/test-lease-alias-file.ps1` exits 2 in a checkout with no `.instance-id` of
  its own, such as a worktree: the prototype's `create` then fails under the default transport, so
  the default line cannot be read, and that one result is SKIPPED, which is not a failure
  ([The gaps](#the-gaps)). The failure itself is `test-unmet-default-transport-no-cache.ps1`'s. **`test-lease-ignores-instance-cache.ps1` (E0.06-T04-S03) exits 2 for the same reason**, in the same checkouts, with its one default-transport result SKIPPED.
  **v0.05's build meets it** (E0.05-T04-S01, 2026-11-19): the Rust build's `create` needs no
  instance-ID cache, so this file exits 0 against it, 26 passed and none skipped, in a worktree too
  ([the run record](runs/e0.05-t04-s01.md)). A run of any other that does not pass is a regression
  of the prototype, or a defect in the check.
- **Every `test-unmet-*` file FAILs against the prototype, and a rewrite MUST pass it, with one
  exception.** `test-unmet-default-transport-no-cache.ps1` FAILs against the prototype only from a
  checkout with no `.instance-id`; from the main checkout on the laptop, which holds one, the
  prototype passes it, because the prototype reads its own checkout's `.instance-id`, which a check
  cannot hide and MUST NOT touch. Its result lines still say `FAIL`, and nothing turns a `FAIL`
  into a `PASS`. **The exception is gone for v0.05's build** (E0.05-T04-S01, 2026-11-19): its lease CLI has no
  checkout and needs no instance-ID cache, and it passes this file, 2 of 2 results, from a worktree
  that holds no `.instance-id`. It stays for the prototype alone, until v0.06 (#0055) retires it. Some
  of a file's lines PASS against the prototype, since each file also checks what the failing line
  assumes.
- **A runner MUST NOT count the FAIL of a `test-unmet-*` file as a regression of the prototype.**
  It MUST count a `PASS` of one against a rewrite, and a `FAIL` of one against a rewrite, as the
  rewrite's result. A runner finds these files by the `test-unmet-` prefix.
- **Each file checks MUSTs only.** A SHOULD is never a result line, because a conforming build MAY
  choose otherwise for a good reason (the certificate's valid-after back-dating, D24, is one).
- **Each lease CLI file drives the lease CLI only**, through the harness, in a throwaway home. Every delete
  and write it makes goes through `Assert-ConformancePath`, and a path built from the program's
  output is used only after the document has passed its schema and the ID and alias patterns.
  A failure reason never quotes the program's output, which can hold a path or a name.
- **The rows of a spec's "Requirements the prototype does not meet yet" table, such as
  [operator.md's](operator.md#requirements-the-prototype-does-not-meet-yet), are what these files
  assert**. **A row leaves its table when the prototype is retired** (v0.06, #0055), and not when
  a build passes its file: until then the table's column "Met by v0.05's Rust build" records the
  builds that meet it, and "Not shown" there says that no file checks the row (architect,
  2026-11-19, for E0.05-T04-S01).

| File | Requirement and spec section | Card | What it shows against the prototype | Met by v0.05's Rust build |
|---|---|---|---|---|
| `conformance/operator/test-unmet-proxy-connect-time.ps1` | The ProxyCommand names no backend on success, prints agentspace's own message on failure, and prints backend detail only under `AGENTSPACE_DIAGNOSTIC` ([docs/operator.md](operator.md#what-a-caller-sees-d1-card-0087)), asserted through the seam that names the AWS CLI, `AGENTSPACE_AWS_CMD` ([The test seam](operator.md#the-test-seam)) | #0087 (D1), and #0085 for the seam | FAIL on both paths, `seam not met (AGENTSPACE_AWS_CMD was not used)`: the prototype runs the AWS CLI by a fixed path, so the stand-in is never called. Nothing more is asserted until the seam is met | Not a lease CLI row: v0.05's build has no operator or keeper. **The v0.06 build passes all 14** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/keeper/test-unmet-holder-dies-mid-pass.ps1` | A keeper that tracks a holder, and whose pass does not find it trusted (its process gone while the pass waits for `board-holder.lock`, or its record gone), starts no holder in that pass and waits the release grace after it, logged `grace seconds=<n>` ([docs/keeper.md](keeper.md#release-grace)), and the pass logs `lost` for the tracked holder ([docs/keeper.md, Log lines](keeper.md#log-lines); D35) | #0068 | FAIL on 4 checks of each of its 2 cases: the pass logs `started` at once, it logs no `lost` line, the line after it is not a grace line, and the next start is not the grace after the pass was let go. Nothing else fails ([The #0068 file](#the-0068-file-test-unmet-holder-dies-mid-passps1)) | Not a lease CLI row: v0.05's build has no operator or keeper. **The v0.06 build passes all 10** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/keeper/test-unmet-launch-request-full-paths.ps1` | A keeper started with a relative `AGENTSPACE_STATE_DIR` writes a holder's launch request whose `log`, `directory` and `result` are full paths ([docs/state.md, The home folder](state.md#the-home-folder); [A holder's launch files](state.md#a-holders-launch-files)) | #0110, point 4; #0133 | FAIL on 3 of its 6 results: the prototype writes the relative state folder into the request as given, so `log` and `result` are not full paths, and it records no holder in the state folder the relative name resolves to. The first three results pass | The Rust keeper of v0.06-T04 passes all 6 (E0.06-T04-S03) |
| `conformance/lease-cli/test-unmet-no-ca.ps1` | `create` and `renew` MUST fail with `internal`, change nothing and make no CA when there is none ([lease-api.md, The credential](lease-api.md#the-credential); [state.md, Its checks](state.md#its-checks)) | #0029, point 3 | Both succeed, and each makes a CA that no host trusts. `create` leaves a record, a lease folder and an alias file, and `renew` changes the lease's record and certificate | Yes: `test-unmet-no-ca.ps1`, 6 of 6 results pass |
| `conformance/lease-cli/test-unmet-internal-no-path.ps1` | An `internal` message MUST carry no absolute path, no home folder, no user name and no other program's text ([lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors), Messages) | #0041, point 1 | `renew` of a lease with no key pair fails `internal`, as it MUST, and the message holds a drive-letter path and the home folder | Yes: `test-unmet-internal-no-path.ps1`, 6 of 6 results pass |
| `conformance/lease-cli/test-unmet-release-released.ps1` | `release` of a `released` lease MUST delete whatever is left of its alias file and lease folder ([lease-api.md, `release`](lease-api.md#agentspace-lease-release); [state.md, Release, and what it leaves](state.md#release-and-what-it-leaves)) | #0041, point 3 | It exits 0 and prints the first `released_at`, and touches no file: the alias file and the lease folder put back after the first release are still there | Yes: `test-unmet-release-released.ps1`, 4 of 4 results pass |
| `conformance/lease-cli/test-unmet-argument-line-feed.ps1` | A line feed in a flag's value MUST give `invalid_value` for `project`, in the `--project <value>` and `--project=<value>` forms alike ([lease-api.md, The program](lease-api.md#the-program) and [Command lines](lease-api.md#command-lines)) | #0083 | `bin\agentspace.cmd`, a batch file, is cut by cmd.exe at the line feed before the CLI sees the value: the create succeeds with the part before it and records a lease, in both forms | Yes: `test-unmet-argument-line-feed.ps1`, 4 of 4 results pass. The Rust program takes its arguments from the operating system, with no `cmd.exe` between, so a line feed arrives whole |
| `conformance/lease-cli/test-unmet-record-no-driver.ps1` | A stored `ready` record with no `driver` member MUST be read as `ec2`, so `renew` and `release` MUST succeed on it, and neither MUST add the member ([state.md, The lease state file](state.md#the-lease-state-file); [lease-api.md, `renew`](lease-api.md#agentspace-lease-renew) and [`release`](lease-api.md#agentspace-lease-release)) | #0041, point 2 | Both fail with `internal`. The record stays as it was, so the lines that check the member is not added pass | Yes: `test-unmet-record-no-driver.ps1`, 7 of 7 results pass |
| `conformance/lease-cli/test-unmet-include-message.ps1` | When the `Include` line is below a `Host` line, `create` MUST fail, change nothing, and say that a person has to move the line to the top of the file ([state.md, The `Include` line](state.md#the-include-line)). Only the move and the top are checked, never the template's wording ([lease-api.md, Messages](lease-api.md#messages)) | #0086 | `create` fails with `internal` and changes nothing, as it MUST, but the message says nothing of moving the line or of the top of the file | Yes: `test-unmet-include-message.ps1`, 3 of 3 results pass |
| `conformance/lease-cli/test-unmet-renew-keeps-certificate.ps1` | A failed `renew` MUST leave the previous certificate byte for byte, as well as `expires_at` and `ttl_seconds` ([lease-api.md, Concurrency and atomicity](lease-api.md#concurrency-and-atomicity); [state.md, Renewal](state.md#renewal)). The write of the record is made to fail by holding `leases.json` open with `FileShare.Read` | #0041, point 3 | `renew` fails with `internal` after about 13 seconds, and leaves the new certificate in place | Yes: `test-unmet-renew-keeps-certificate.ps1`, 3 of 3 results pass |
| `conformance/lease-cli/test-unmet-default-transport-no-cache.ps1` | With `AGENTSPACE_PROXY_COMMAND` unset and no instance-ID cache in the home, a ready `create` MUST succeed: `create` MUST NOT read, check for or depend on the cache ([state.md, The alias file](state.md#the-alias-file); [driver.md, How it is reached](driver.md#how-it-is-reached)) | D21 (architect ruling, #0080) | From a checkout with no `.instance-id`, such as a worktree, `create` fails with `internal`: the prototype refuses to write the alias without its checkout's copy of the cache. From the main checkout it passes ([the exception above](#the-files-that-are-expected-to-fail)) | Yes: `test-unmet-default-transport-no-cache.ps1`, 2 of 2 results pass, from a worktree with no `.instance-id` |
| `conformance/lease-cli/test-unmet-release-partial.ps1` | A `release` that fails part way MUST NOT leave a `ready` record with its alias, key or certificate gone, and a retried `release` MUST finish it ([lease-api.md, Concurrency and atomicity](lease-api.md#concurrency-and-atomicity); [state.md, Release, and what it leaves](state.md#release-and-what-it-leaves)). The failure is made by holding the lease's `id_ed25519` open with `FileShare.None` | #0041, point 3 | `release` fails with `internal` after deleting the alias file, and leaves a `ready` record with no alias file. The retry then succeeds | Yes: `test-unmet-release-partial.ps1`, 3 of 3 results pass |
| `conformance/lease-cli/test-unmet-failed-create-cleanup.ps1` | A failed `create` MUST remove every file and folder it made, and when a removal itself fails MUST name each leftover in its `internal` message in its home-relative form, MUST leave no lease record, so none that is `ready`, and MUST change nothing else ([lease-api.md, Concurrency and atomicity](lease-api.md#concurrency-and-atomicity); [state.md, Creation, in order](state.md#creation-in-order)). The removal is made to fail by a deny rule, for the current user, on the throwaway home's `leases` folder (Delete and Delete subfolders and files, inherited), and the create by a file where `agentspace.d` has to be | The architect's ruling of v0.04-T05 (E0.04-T05-S05, #0092; found while marking [driver.md's Q8](driver.md#open-questions)) | `create` fails with `internal`, leaves the lease's empty folder, and records nothing. Its message holds the absolute path of that folder and names it in no home-relative form: 2 of 7 results FAIL, and the other 5 PASS | Yes: `test-unmet-failed-create-cleanup.ps1`, 7 of 7 results pass. Its two results that failed against the prototype pass: the build names the leftover in its home-relative form |
| `conformance/operator/test-unmet-push.ps1` | The token push through the test seam: the ssh arguments, the two content lines, the stamp, the messages, the due and not-due cases, the zone checks, the hung ssh's 20 seconds and the token's secrecy ([operator.md, The token push](operator.md#the-token-push); [The test seam](operator.md#the-test-seam)) | #0085 (the seam) | FAIL on the first result, `seam not met (a stand-in was not used)`: the prototype runs the AWS CLI and `ssh` by fixed paths, so no stand-in is called. Nothing more is asserted until the seam is met | Not a lease CLI row: v0.05's build has no operator or keeper. **The v0.06 build passes all 20** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/operator/test-unmet-proxy-steps.ps1` | The ProxyCommand's steps through the test seam: the two folders first on `PATH`, `up` before the tunnel, the tunnel's exact arguments for the cached instance, the tunnel's own stdin and stdout, its exit code, exit 1 with no tunnel when `up` fails, and the sign-in message for an expired sign-in ([operator.md, The ProxyCommand](operator.md#the-proxycommand)) | #0085 (the seam) | FAIL on its first result, `seam not met (AGENTSPACE_AWS_CMD was not used)`: the prototype runs the AWS CLI by a fixed path | Not a lease CLI row: v0.05's build has no operator or keeper. **The v0.06 build passes all 11** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/operator/test-unmet-commands.ps1` | `down`, `status` and `grow` through the test seam: the calls in order with their arguments, the messages exactly, the failures, and `grow`'s failed online grow ([operator.md, down](operator.md#down), [status](operator.md#status), [grow](operator.md#grow); D36) | #0132 (E0.06-T04-S02, gap FB-25) | FAIL on its first result, `seam not met`: the prototype runs the AWS CLI and `ssh` by fixed paths | Not a lease CLI row: v0.05's build has no operator. **The v0.06 build passes all 96** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/operator/test-unmet-deploy-passthrough.ps1` | `deploy`'s pass-through of the AWS CLI's output, and the call returning once the CLI exits, through the test seam, up to step 5 ([operator.md, deploy](operator.md#deploy), [Streams](operator.md#streams)) | #0140 (E0.06-T05-S02, defect #0139) | FAIL on its first result, `seam not met`: the prototype runs the AWS CLI by a fixed path (run on 2026-11-20) | Not a lease CLI row: v0.05's build has no operator. **The v0.06 build with E0.06-T05-S02's fix passes all 4**, and v0.06's build before it hung on 2 of them ([docs/runs/e0.06-t05-s02.md](runs/e0.06-t05-s02.md)) |
| `conformance/operator/test-unmet-usage-help.ps1` | Every usage error with its exact text and order, and every help block byte for byte ([operator.md, Command line](operator.md#command-line); the Help block of each command) | #0132 (E0.06-T04-S02, gap FB-25) | FAIL: the prototype has no help of its own, and reports each usage problem as its shell's own error record, with no message of agentspace's | Not a lease CLI row: v0.05's build has no operator. **The v0.06 build passes all 143** (E0.06-T04-S01, [docs/runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md)) |
| `conformance/operator/test-unmet-start-paths.ps1` | The start-and-wait step of `up` through the test seam: a stopped and a stopping box, the 20-minute rule, the wait's messages and poll, the patch question's answers and the 15-minute deadline, which neither runs nor is reported by default and is waited for in full with `-Case deadline` ([Cases that run only when asked for](#cases-that-run-only-when-asked-for); [operator.md, Starting a host](operator.md#starting-the-box-and-waiting-for-it), [What up waits for](operator.md#what-up-waits-for)) | #0132 (E0.06-T04-S02, gap FB-25) | FAIL on its one result, `seam not met (AGENTSPACE_AWS_CMD was not used)`, and so it never waits out the deadline: the prototype runs the AWS CLI by a fixed path | Not a lease CLI row: v0.05's build has no operator. **The v0.06 build passes it**: the default run is 31 results, all PASS, exit 0, in about 2 to 3 minutes, and `-Case deadline` runs 5 results (34 distinct between the two runs) in about 17 minutes (E0.06-T04-S02) |
| `conformance/lease-cli/test-unmet-id-line-feed.ps1` | A line feed inside a lease ID MUST be refused with `invalid_value` for `id` (`get`, `renew` and `release`), one before the ID MUST be trimmed and the lease found, and the program MUST receive the line feed ([lease-api.md, Input tolerance](lease-api.md#input-tolerance), [The program](lease-api.md#the-program)). Each ID with a line feed inside is well-formed and names no lease, so a program that cuts it still changes nothing | #0110 point 3 (#0029 point 2), E0.06-T04-S03 (#0133) | `bin\agentspace.cmd` is cut by cmd.exe at the first line feed: an ID with one inside is read as the part before it, so `get` of a real lease prints it and the others say `not_found`; one with a line feed first is read as empty. 11 of 14 results FAIL, and 3 PASS | Yes: `test-unmet-id-line-feed.ps1`, 14 of 14 results pass |
| `conformance/lease-cli/test-unmet-runtime-refused-argument.ps1` | Every run that fails, an argument such as `-:x` included, ends with one error document and an exit code from the table: `usage` for an unknown option, `invalid_value` for a flag's value ([lease-api.md, The program](lease-api.md#the-program), [Command lines](lease-api.md#command-lines)) | #0110 point 3 (#0083 point 1), E0.06-T04-S03 (#0133) | The prototype's runtime refuses `-:x` before the CLI starts: exit 1 and no error document. 14 of 16 results FAIL, and the two that PASS are `agentspace -:` and `create --project=-:x` | Yes: `test-unmet-runtime-refused-argument.ps1`, 16 of 16 results pass |
| `conformance/lease-cli/test-unmet-state-duplicate-id.ps1` | A state file with two records of one `id`, or a record with an `id` member twice, is not valid: every lease command fails with `internal`, "could not be read", and changes nothing ([state.md, The lease state file](state.md#the-lease-state-file)) | #0110 point 4, E0.06-T04-S03 (#0133) | `get` and `list` read the file and exit 0. `renew`, `release` and `create` fail with `internal`, but not with "could not be read", and `create` leaves a lease folder and an alias file. 15 of 25 results FAIL, all in the two variants with a repeated record; the `id` member twice PASSES | Yes: `test-unmet-state-duplicate-id.ps1`, 25 of 25 results pass |
| `conformance/lease-cli/test-unmet-unknown-driver.ps1` | A `renew` or `release` of a record whose `driver` names no known driver MUST fail with `internal`, change nothing, and name the stored driver in no output ([state.md, The lease state file](state.md#the-lease-state-file); [driver.md, The driver's name](driver.md#the-drivers-name); D1) | #0110 point 4 (#0041 point 2), E0.06-T04-S03 (#0133) | `renew` and `release` fail with `internal` and change nothing, as they MUST, but the message names the stored driver. 2 of 8 results FAIL | Yes: `test-unmet-unknown-driver.ps1`, 8 of 8 results pass |

- **What is shown of each new file's passing half.** The push and proxy-steps files were run
  against stand-ins of a conforming build and passed ([The operator and the token
  push](#the-operator-and-the-token-push)). **The failed-create file's passing half was first
  run against the Rust build, on 2026-11-19 (E0.05-T04-S01):** the build names a leftover in its
  home-relative form, and its two results that FAIL against the prototype PASS, 7 of 7. The program
  that prints nothing fails its setup result.
- **The D1 file's stand-ins are its own.** It writes two `.cmd` files into its throwaway home, one
  `aws` that reports a made-up running instance and one that fails with error text, both logging
  every call. A build that meets the seam calls them, and the file then asserts what the caller's
  stderr holds (no backend text on success; one `agentspace: ` message on failure; the diagnostic
  setting changes neither the exit code nor stdout). It sets `AGENTSPACE_NESTED`, so that `up`
  pushes no token. It also sets `AGENTSPACE_SSH_CMD` and `AGENTSPACE_SCP_CMD` to a stand-in that
  MUST NOT be called on this path, which logs and exits 1, so that a build that starts `ssh` or `scp`
  is caught and never reaches the real home.
- **The AWS gate still applies**, so even a build that ignores the seam cannot reach the real
  account: with the call log empty, the file reports the failure and nothing else.

**The valid-after back-dating** is a SHOULD ([lease-api.md, The credential](lease-api.md#the-credential)),
and no file checks it.

**v0.07's files (E0.07-T04, #0155, #0156 and #0157).** **RFC 2119 keywords again.** Each is a
`test-unmet-*` file, or a mode of an existing file, for a MUST that v0.07 adds, and **the installed
v0.06 programs, which are the suite's defaults until E0.07-T05-S01 installs v0.07, do not meet
them**: each story MUST show its files failing against them where v0.06 lacks the behavior, in a
throwaway home, and passing against the build of `main`. **A v0.07 build MUST pass every one**, and a `FAIL` against it is the build's
failure, as for every file above. Each case's result name says which spec case it is (`C5`, `H3`,
or the row of [operator.md, Which checks show it](operator.md#which-checks-show-it) in a few words).

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-unmet-no-capacity.ps1` | C1, C2, C17, C21, C24, C32 | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease); [state.md, The project list](state.md#the-project-list) | #0155 (E0.07-T04-S01) |
| `conformance/lease-cli/test-unmet-pending-create.ps1` | C5, C7 to C10, C16, C18, C23, C27, C28, C30, C31 | [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run), [Where it places a lease](driver.md#where-it-places-a-lease); [state.md, The host registry](state.md#the-host-registry), [The provisioning run's lock](state.md#the-provisioning-runs-lock), [The provisioning run's start](state.md#the-provisioning-runs-start) | #0155 |
| `conformance/lease-cli/test-unmet-pending-create-long.ps1` | C6 and C29, which share one stand-in run that keeps running for 60 seconds after it recorded | [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run); [state.md, The host registry lock](state.md#the-host-registry-lock), [The provisioning run's start](state.md#the-provisioning-runs-start) | #0155 |
| `conformance/lease-cli/test-unmet-pending-create-lock.ps1` | C22, with `hosts.lock` held by the check, one hold let go within the 30 seconds and one held past them | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease); [state.md, The host registry lock](state.md#the-host-registry-lock) | #0155 |
| `conformance/lease-cli/test-unmet-host-alias-bytes.ps1` | C3, C4, C20 | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease); [state.md, A lease alias for a host](state.md#a-lease-alias-for-a-host), [The alias file](state.md#the-alias-file) | #0155 |
| `conformance/lease-cli/test-unmet-pending-get-list-release.ps1` | C11 to C15, C19, C25, C26, and the release of a `pending` lease that a killed placement left files for (the card's comment, 2026-11-20): with its own alias file, the lease folder and the alias are removed and the lease is recorded released; with a foreign alias file of the same name, the file is kept byte for byte, and the release fails with `internal` and changes nothing | [driver.md, check_pending](driver.md#check_pending), [Release a lease](driver.md#release-a-lease); [state.md, Release, and what it leaves](state.md#release-and-what-it-leaves) | #0155 |
| `conformance/lease-cli/provision-standin.ps1` | No case: the helper the `pending` and `no_capacity` files dot-source, which writes each case's stand-in run (a `.cmd` under the home that records what it is given and makes no host) and reads back what it recorded | [driver.md, Conformance cases for v0.07](driver.md#conformance-cases-for-v007) | #0155 |
| `conformance/lease-cli/harness.ps1`, changed | No case of its own: the provisioning-run tripwire the lease CLI gets as `AGENTSPACE_PROVISION_CMD`, `Add-ConformanceReadyHost`, `Clear-ConformanceHosts` and `Get-ConformanceTripwireStarts` ([The harness](#the-harness)) | [lease-api.md, Environment](lease-api.md#environment); D54 | #0155 |
| `lease-check-support.ps1` and the existing lease CLI checks that make a `ready` lease, changed | No case of their own: each seeds a `ready` host with `Add-ConformanceReadyHost` before a `create` that expects `ready`, as D54 needs, and `New-CcReadyLease` does so unless given `-NoHost` | As before | #0155 |
| `conformance/operator/test-unmet-host-commands-line.ps1` | The command line for `-Host` and `-All`: their forms, every usage error they add, the six host checks in their order, the home and system folder checks before the host is looked up, a project with no record refused by every command but `provision`, and which help a line with `-Host` asks for (the help texts are `test-unmet-usage-help.ps1`'s) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [Command line](operator.md#command-line) | #0156 (E0.07-T04-S02) |
| `conformance/operator/test-unmet-host-commands.ps1` | `down`, `status` and `grow` with `-Host`, and every command without it acting on the box; `-Host swimcoach` as no `-Host`; a leftover `instance-id.json` ignored; the host registry (missing, not valid, an instance ID read from the stack and written into its record, a write that fails); `hosts.lock` held (Q10); the key, certificate and alias made per command (signing); the `Include` line's failure worded the same by `sync -Host` and `status -Host` (Q9) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host) | #0156 |
| `conformance/operator/test-unmet-host-commands-all.ps1` | `status -All` and `down -All`: the order and the `Host` lines, going on past a failed host and the closing count, `-Quiet`, a missing registry, and the sign-in message ending the command | [operator.md, Every host at once: `-All`](operator.md#every-host-at-once--all), [status](operator.md#status), [down](operator.md#down) | #0156 |
| `conformance/operator/test-unmet-host-commands-up.ps1` | `up -Host <project>` with and without `-Alias`: its host's instance ID, the key, certificate and alias made first, the one push and the stamp, a nested `up`, and the start-and-wait step | [operator.md, up](operator.md#up), [The token push](operator.md#the-token-push) | #0156 |
| `conformance/operator/test-unmet-host-deploy.ps1` | `deploy` given `-Host` and the box's: the existence check and every `StackStatus` (`REVIEW_IN_PROGRESS`, `ROLLBACK_COMPLETE`, `*_IN_PROGRESS`), for a host and, from v1.0-T00, the box, the arguments for a new stack, an existing one and the box creating and updating, the image's read, `stack-parameters.json`'s refusals, `ImageId`'s from v1.0-T00 included, `-InstanceType`, and the failures of `cloudformation deploy` | [operator.md, deploy](operator.md#deploy), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it) | #0156 |
| `conformance/operator/test-unmet-host-deploy-registry.ps1` | `deploy`'s steps 4 to 6 on the registry: the instance ID removed and written, `Instance: <id>`, a registry that cannot be written, `hosts.lock` held, and `sync` run with `deploy`'s `-Host` and `-Quiet` | [operator.md, deploy](operator.md#deploy), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it) | #0156 |
| `conformance/operator/test-unmet-host-deploy-folders.ps1` | The operator's folder, one per command: `deploy` and `sync` each write into a new one, never one another's, and remove it as they end, after a failure too; a folder that cannot be written fails the command; the 24-hour sweep | [operator.md, The operator's folder, one per command](operator.md#the-operators-folder-one-per-command) | #0156 |
| `conformance/operator/test-unmet-host-bootstrap-sync.ps1` | `bootstrap`'s ssh arguments, the script's bytes on its stdin and its failure message; `sync` and `sync -Host`, with `swimcoach` too, making the table's calls in order through the `ssh` and `scp` stand-ins, each naming the host's alias, with the build in the operator's folder | [operator.md, bootstrap](operator.md#bootstrap), [sync](operator.md#sync) | #0156 |
| `conformance/operator/test-unmet-host-bootstrap-sync-all.ps1` | `sync -All`: the order and the `Host` lines, a skipped host, `system\` written and one build, a host that fails and the closing count and exit code, and a build that fails | [operator.md, Every host at once: `-All`](operator.md#every-host-at-once--all), [sync](operator.md#sync) | #0156 |
| `conformance/operator/test-unmet-host-provision.ps1` | `provision` for a run that reaches its end: the calls in order, the record at each of them, the log's lines, the ready-host rule, `provision.lock` held for the whole run, and `provision -Host swimcoach` | [operator.md, provision](operator.md#provision) | #0156 |
| `conformance/operator/test-unmet-host-provision-failures.ps1` | `provision` when each step fails: the calls made and none after, the step's message, the log's `<step> failed` line, the record (`failed`, or a `ready` host left `ready`), the lock released, and the lease left `pending` | [operator.md, provision](operator.md#provision), [AWS failures](operator.md#aws-failures) | #0156 |
| `conformance/operator/test-unmet-host-provision-start.ps1` | `provision`'s first steps: the `-Host` checks, the project list (missing, empty, not valid), a held `provision.lock`, and the registry failing at steps 3 and 8, each writing nothing it should not | [operator.md, provision](operator.md#provision), [The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it) | #0156 |
| `conformance/operator/test-unmet-host-provision-place.ps1` | `provision`'s step 9, `place_pending`, with a seeded lease state file: the leases placed, the key, certificate and alias written, the log's `place done placed=<n>` and `place failed lease=<id> reason=<message>` lines, a lease released meanwhile, a missing ProxyCommand program | [operator.md, provision](operator.md#provision); [driver.md, place_pending](driver.md#place_pending) | #0156 |
| `conformance/operator/host-commands-common.ps1` and `host-provision-common.ps1` | No case: the helpers the `host-commands` and `host-deploy` files, and the `host-provision` and `host-bootstrap-sync` files, dot-source | [operator.md, The test seam](operator.md#the-test-seam) | #0156 |
| `conformance/operator/test-unmet-host-proxy-lookup.ps1` | The ProxyCommand's host by every lookup: no argument, `agentspace`, a host alias in each state and one for a project with no record or a name that is not normalized, a lease alias of a `ready` host and of one that is not, an alias no lease has, no lease state file and one that cannot be read or is not valid, the lease state file never written, and a host registry that is not valid | [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand), [The ProxyCommand](operator.md#the-proxycommand); [state.md, Which host a connection reaches](state.md#which-host-a-connection-reaches) | #0156 (E0.07-T04-S02) |
| `conformance/operator/test-unmet-host-proxy-instance-id.ps1` | A missing `instance_id` read from the host's own stack and written into that record alone; a record's ID never changed; a missing registry created holding the box's record with its ID; no record ever added; a stack with no `InstanceId` output or none at all; a write that fails not failing the connection | [operator.md, The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it) | #0156 |
| `conformance/operator/test-unmet-host-proxy-stamp.ps1` | The push stamp per host, the box's where it was; each host pushed once per change; `up -Host <project> -Alias <alias>` and `up -Host swimcoach -Alias <alias>` | [operator.md, The stamp](operator.md#the-stamp); [state.md, A host's push stamp](state.md#a-hosts-push-stamp) | #0156 |
| `conformance/operator/test-unmet-host-alias-file.ps1` | The operator's alias file: its bytes, written before the first ssh, the `Include` line, a file at its path that is not this host's refused, an own file replaced or left alone, a lease's `create` and `release` leaving it, and the operator never writing agentspace's `known_hosts` or the user's | [operator.md, How the operator reaches a host](operator.md#how-the-operator-reaches-a-host); [state.md, A host's operator alias](state.md#a-hosts-operator-alias), [Agentspace's host keys](state.md#agentspaces-host-keys) | #0156 |
| `conformance/operator/test-unmet-host-alias-no-proxy-program.ps1` | The operator's alias refused when `agentspace-ssh-proxy.exe` is not beside the operator, a `.cmd` forwarder not meeting the need, and the control with the program copied beside it | [operator.md, How the operator reaches a host](operator.md#how-the-operator-reaches-a-host) | #0156 |
| `conformance/operator/test-unmet-host-alias-certificate.ps1` | The operator's certificate read with `ssh-keygen -L` against the throwaway CA: its key, signer, key ID, principal, extensions and validity, the key made once, and no output holding the private key | [operator.md, How the operator reaches a host](operator.md#how-the-operator-reaches-a-host); [state.md, The operator's key and certificate](state.md#the-operators-key-and-certificate) | #0156 |
| `conformance/operator/host-proxy-common.ps1` | No case: the helper the six files above dot-source | [operator.md, The test seam](operator.md#the-test-seam) | #0156 |
| `conformance/keeper/test-unmet-hosts-pass.ps1` | H2 to H8, H12 to H14, H16, H18, and X1: each host's holder writes its own `board-holder-ssh.<project>.log`. H12's variants hold the registry's two read failures (`Windows error <n>.` for a folder at its path, `the host registry is not valid` for a file that fails state.md's rules) | [keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project), [Hosts](keeper.md#hosts), [The hosts of a pass](keeper.md#the-hosts-of-a-pass), [The holder's log](keeper.md#the-holders-log); [state.md, Another host's holder](state.md#another-hosts-holder) | #0157 (E0.07-T04-S03) |
| `conformance/keeper/test-unmet-hosts-watch.ps1` | H9, H10, H11 (both halves, `H11a` and `H11b`), H15, H17 | [keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project), [Watching](keeper.md#watching), [The keeper's wait](keeper.md#the-keepers-wait), [Release grace](keeper.md#release-grace) | #0157 |
| `conformance/keeper/keeper-hosts-common.ps1` | No case: the helper the two files above dot-source after `keeper-common.ps1`, with the registry's writes and the stand-in `ssh-hosts-stub.cmd` | [keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project) | #0157 |
| `test-keeper.ps1`, `test-holder-environment.ps1`, `test-unmet-holder-dies-mid-pass.ps1` and `test-unmet-launch-request-full-paths.ps1`, in their registry mode (`-Registry None\|Box\|Both`, `Both` by default), with `keeper-common.ps1`'s four new helpers | H1, as each file's closing `keeper.md#log-lines` result in both modes ([A host per project: the keeper's v0.07 cases](#a-host-per-project-the-keepers-v007-cases)) | [keeper.md, Conformance cases for a host per project](keeper.md#conformance-cases-for-a-host-per-project), [Log lines](keeper.md#log-lines) | #0157 |
| `conformance/keeper/test-unmet-holder-dies-mid-pass.ps1`, changed | No case of its own: its removal of `board-holder.json` between two passes tolerates the file's absence, so every removal in `conformance/keeper/` of a file that may be absent does | As before ([The keeper suite](#the-keeper-suite)) | #0138, carried by #0157 |
| `conformance/schemas/test-state-schemas.ps1` | Every `schemas/state/*.schema.json` with samples: valid accepted, `invalid/` rejected for a schema reason, draft 2020-12, the state form of `$id`, a title and a description. **From v0.10 (E0.10-T01-S03, #0213) a state schema with no sample fails unless it is on the file's list of the five known to have none (six until E0.12-T01-S02 removed the holder record's, which has samples from v0.12), and the lease state schema's copy of the plan schema's `$defs` is checked word for word** ([The schemas check](#the-schemas-check)) | [state.md, The host registry](state.md#the-host-registry), [The project list](state.md#the-project-list), [The lease state file](state.md#the-lease-state-file), [The holder record](state.md#the-holder-record) | #0157; #0213 |

- **`test-state-schemas.ps1` is not a `test-unmet-*` file**: it checks the package, so no build can
  fail it ([The schemas check](#the-schemas-check)).
- **No lease CLI file reaches `place_pending`**: only a provisioning run calls it, and a stand-in
  never does, so its per-lease results are the operator's `provision` cases and E0.07-T05-S01's
  live check of a first agentspace lease ([Coverage of the operator and the keeper](#coverage-of-the-operator-and-the-keeper)).

**v0.08's files (E0.08-T04, #0182 to #0184).** **RFC 2119 keywords again.** Each is a `test-unmet-*`
file for a MUST that v0.08 adds, and **the installed v0.07 programs, which are the suite's defaults
until E0.08-T05-S01 (#0186) installs v0.08, do not meet them**: each story MUST show its files
failing against them where v0.07 lacks the behavior, in a throwaway home, and passing against the
build of `main`. **A v0.08 build MUST pass every one**, and a `FAIL` against it is the build's
failure, as for every file above. Each case's result name says which spec case it is. **The results of
T04's new files are in their pull requests** (#126 for E0.08-T04-S01's files, #127 for S02's and #128
for S03's). **The run record** ([docs/runs/e0.08-t04-s04.md](runs/e0.08-t04-s04.md)) covers the
conformance files on `main` at `6e2fcbd`, the deadline case, the crates and the box tests, and this
page gives no count of v0.08's.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-guard.ps1` | Each outcome of D56 and D57 through the AWS stand-in: an explained host left untouched; an unexplained host that is not yet due logged; a due host stopped, with the exact calls; a host whose `provision.lock` is held left alone; a horizon sent to each running host with its comment, and the fallback to the launch time; a held `guard.lock` giving exit 0, no call and no log line; a failed describe logged and nothing stopped; every `guard.log` line byte for byte. Also the decision over eight hosts with each lease state and end (the box among them), a host that is not running, a running host with no usable `LaunchTime`, an instance missing from the answer, a record with no instance ID read from its stack, the host registry or the lease state file missing or not valid, a failed stop and a failed send (the next run sending again), #0034's sign-in message at each call in turn, `guard.log`'s bytes and a log that cannot be written, `-Quiet`, and what the guard never does | [operator.md, guard](operator.md#guard); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon), [The guard's log](state.md#the-guards-log), [The guard's lock](state.md#the-guards-lock) | #0182 (E0.08-T04-S01) |
| `conformance/operator/host-guard-common.ps1` | No case: the helper `test-unmet-guard.ps1` dot-sources | [operator.md, The test seam](operator.md#the-test-seam) | #0182 |
| `conformance/operator/test-unmet-status-leases.ps1` | `status -All`'s `Leases` and `Guard` lines: the count of live leases per host's project (pending and unexpired ready live; expired, released and unsatisfiable not), the `Guard` line's text, place and time (from the launch time, a lease's end or the report's own minute, rounded up to the next whole minute, in the laptop's zone), no line for a host a live lease explains or that is not running, a lease state file missing, unreadable or not valid, a `LaunchTime` that is missing or malformed, `AGENTSPACE_STATE_DIR`, a held `leases.lock`, `-Quiet`, and `status` and `status -Host` printing their five lines alone | [operator.md, status -All](operator.md#status--all); D60 | #0182 |
| `conformance/operator/test-unmet-grow-zero.ps1` | `grow -GiB 0`, `-0`, `+0`, `000`, `-1`, `-5`, `-007` and `-2147483648` each exit 1 as a usage error, with no AWS call, no `ec2 modify-volume` among them, nothing written in the home, and with `-Host` no key, certificate or alias; `-GiB 1` asking EC2 for the size plus 1; the refusal's place in the order of checks; `status`, `down` and `sync` not refusing a `-GiB` of 0 or less. It stands beside `test-unmet-commands.ps1`'s `-GiB 0` and `-GiB -1` cases, and shows `-GiB 0` with `USERPROFILE` unset not at all, which is the operator crate's test | [operator.md, grow](operator.md#grow); D61 (#0164) | #0182 |
| `conformance/operator/test-unmet-push-nested.ps1` | #0167: a ProxyCommand connection whose push is due printing one `The host is ready.`, one push, one nested run and ssh's own line once; a current stamp giving no push through the ProxyCommand and through `up`, with a stopped host still started; `AGENTSPACE_DIAGNOSTIC` set giving two `The host is ready.` lines, and set and empty one; a push that fails still showing its ssh's error lines in order and once each; a person's `up` whose push is due printing the nested line; another host reached by its alias, pushed with that host's stamp; and the push's ssh carrying `AGENTSPACE_NESTED` | [operator.md, The stamp](operator.md#the-stamp), [What the laptop sends](operator.md#what-the-laptop-sends), [up](operator.md#up); D61 (P14) | #0182 |
| `conformance/operator/test-unmet-sync-patch-wait.ps1` | `sync`'s calls after the install row, in order, with its messages; a reboot in the middle of the wait; a host already patched; the answers that keep the wait going (`unknown`, an empty and an unexpected one, an invocation that failed, 20 polls); a failed patch run, which warns while `sync` goes on, after `pending` too and for `sync -All`, `provision` and `-Quiet` (P21); a host launched less than 20 minutes ago; `up` not waiting on a failed run (P24.2); `sync` making no wait when its install fails; the wait's calls in `provision` and `deploy -Host`; #0034's sign-in failure; and, **only when asked for**, the 30-minute bound (P13) for `sync` (`-Case deadline`) and for a provisioning run (`-Case deadline-provision`), each about 32 minutes ([Cases that run only when asked for](#cases-that-run-only-when-asked-for)). A queued start (P24.3) is shown only as what the question `sync` sends reads (the marker, the unit's state, a queued start job and whether the unit is enabled): what a real host answers for a `failed` unit with a start queued is E0.08-T05-S01's live check | [operator.md, sync](operator.md#sync), [The patch wait](operator.md#the-patch-wait), [Starting a host and waiting for it](operator.md#starting-the-box-and-waiting-for-it); D61 (#0163) | #0182 |
| `conformance/operator/test-unmet-resync-warnings.ps1` | The resync's read-back of the install's warnings (D138 S1, ruled a third time for #0350), each case a whole `provision -Host agentspace` run: a copy of two `install.sh: warning: ` lines and one other line giving two `resync warning reason=<rest>` lines in file order before `resync done`, with nothing printed, the host recorded `ready`, exit 0 and no `install-warnings` left, for a new host and a ready one; a copy whose scp exits 1 giving exactly one `resync warning` saying the warnings could not be read back, a stale copy not read, for both; a failed resync install making no copy, with `resync failed` and no warning; the one scp's exact arguments, its local copy in the folder that holds `provision.log` and deleted before the call, its place after the install and before the patch wait, and exactly one download in a run; a copy of `\r\n` lines whose last warning has no line feed logging both whole, with no `\r`. `windows/amd64`'s resync making one copy, from v1.15 (#0551), is shown by the crate test `a_windows_runs_resync_copies_its_warnings_back_once` | [operator.md, provision](operator.md#provision), step 7; D138 S1 | #0350 |
| `conformance/lease-cli/test-unmet-release-ends-connections.ps1` | R1 to R15, each a case, through stand-in clients built with `csc.exe` in the throwaway home: `release` ending the alias's `ssh.exe` and `agentspace-ssh-proxy.exe` clients with their trees (R1, R3, R5, R6) and none that is not the alias's (R4); the alias file still there until the clients are ended (R2); a `release` that is itself a stand-in's child sparing that stand-in (R7, the one case that starts the program under test outside the harness: [The harness](#the-harness)); a released lease released again (R8); a `pending` lease that carries a driver (R9); an alias file that belongs to another lease (R10); `release.log` a folder (R11); no client, and an `unsatisfiable` lease (R12); ten clients within 15 seconds (R13); an expired lease (R14); and a client that comes back, counted at least 2 with no timing assumed (R15, which holds only for a second client created at or before the release's own `last-look`, the end of a later one and the count's 2 being `SKIPPED` with the cut-off named, while the first client's end and the supervisor's life are judged in every run, and which fails when no walk looked after the first client was gone or no second client was recorded: plants `ll2` and `sc2` to `sc5`, the plants' README, [The last-look plants](../conformance/lease-cli/plants/README.md#the-last-look-plants) and [The second-client plants](../conformance/lease-cli/plants/README.md#the-second-client-plants); the file names no gap). Each row that reads a `release.log` line that says `Ended` also checks the `last-look` that ends it (D172 K11, #0472). Each result name starts with the driver.md anchor the row cites and the row's number. `SKIPPED` when no `csc.exe` of the .NET Framework is found | [driver.md, Conformance cases for v0.08](driver.md#conformance-cases-for-v008) (R1 to R15), [Ending a lease's connections](driver.md#ending-a-leases-connections); [state.md, The release log](state.md#the-release-log); [lease-api.md, `release`](lease-api.md#agentspace-lease-release) | #0183 (E0.08-T04-S02) |
| `conformance/keeper/test-unmet-keeper-guard.ps1` | G1 to G16, each with a result line named `keeper.md#<section> (G<n>): ...`: `AGENTSPACE_GUARD_CMD`'s stand-in started at the first pass with the one argument `guard` (G1, G9, G14); not started again within 300 seconds, and started again after a short `-GuardIntervalSeconds`, also from inside a wait (G2 to G4); never started while `guard.lock` is held (G5); a folder at `guard.lock`'s path logged as a failed start (G6); no `.agentspace` folder, which the keeper does not create (G7); a stand-in that cannot be started logged, with every holder unaffected (G8); the guard's environment by variable name (G10); a stand-in that outlives the keeper (G11); a one-pass run (G12); `board-holder.lock` held (G13); the two usage errors (G15); and a second keeper (G16). The file's "Gaps:" paragraph names what no stand-in shows ([The guard's start: the keeper's v0.08 cases](#the-guards-start-the-keepers-v008-cases)) | [keeper.md, Conformance cases for the guard's start](keeper.md#conformance-cases-for-the-guards-start) (G1 to G16), [Starting the guard](keeper.md#starting-the-guard) | #0184 (E0.08-T04-S03) |
| `conformance/keeper/test-unmet-keeper-idle.ps1`, with `idle-operator-stub.cmd`, `idle-lease-stub.cmd` and `idle-ssh-stub.cmd` | **A1 to A23**, each with a result line named `keeper.md#the-idle-backstop (A<n>): ... (plant <id>-<name>)`, or `(no plant: <why>)`: a stale host's live leases released in the file's order with its exact `alive acted` line (A1); a host kept by a transcript time (A2), by its proof file (A3), by a recorded touch with no stand-in started (A4) and by a lease created under an hour ago (A11); a resident lease released like a plain one (A5); an unreadable host left while the next is released (A6); a running `windows/amd64` or `linux/amd64` host read, and released, kept or left, one the report gives another platform left, and a `windows/amd64` host whose read exits 3 left with a reason of its own (A7a to A7i); a stopped host judged by its records, a host in another state and one not reported (A8a to A8c); `status -All` exiting 1 with a report that names no host (A9); a failed release and exit 3 (A10a, A10b); the three removed arguments (A12a to A12c); ssh's exact ten arguments, and `AGENTSPACE_NO_START` given to ssh alone (A13, and A1 for the lease CLI); a touch of one lease of a host by the build's real lease CLI, `AGENTSPACE_CMD`'s program, keeping both leases of that host with no stand-in started (A14); passes that go on while a check hangs (A15), and no second check beside it (A16); and the keeper's end, which ends a read under way at once (A17a to A17c) and waits for a release (A17d, A17e); and, from v1.13, a `status -All` that exits 1 judged host by host, the failed host left and the other released (A18), one whose report ends in the sign-in message judging no host (A19), one that exits 2 judging none (A20), a host with no `State` line left (A21), and one that exits 1 and does not name a stale host, which is left while the one it names is released (A22); and, from v1.15, a read with no `read-ok` line, whose host is left (A23). **From v1.08 A14 gives that one process its own quiet ssh stand-in** through `AGENTSPACE_SSH_CMD`, set around the one process start and restored after, since a touch of a ready Linux lease starts one, and it has one more result, `The touch starts the ssh stand-in it was given exactly once (one start)` (plant `rh1-touch-no-ssh`); every other case of the file starts no program as before. **From v1.12 A14 also gives that one process an AWS stand-in of its own** through `AGENTSPACE_AWS_CMD`, set and restored the same way, since a touch checks the sign-in, and it has one result more, `The touch starts the AWS stand-in it was given exactly once, for the sign-in check's call` (plant `pl18-no-check`). The three stand-ins are named through `AGENTSPACE_IDLE_OPERATOR_CMD`, `AGENTSPACE_IDLE_LEASE_CMD` and `AGENTSPACE_IDLE_SSH_CMD`, and no registry is written but in A15, A16, A17d and A17e. **From v1.14 A13's remote command reads Codex's work too** (#0524; D197 L1, L2): its rollout files and its thread history's `-wal`, so A13's arguments check also carries `ka29-codex-unread`. The file's header holds the plant table and its "Gaps:" paragraph ([v1.05-T01-S03's proof-of-life cases and plants](#v105-t01-s03s-proof-of-life-cases-and-plants)) | [keeper.md, The idle backstop](keeper.md#the-idle-backstop), [Its conformance cases](keeper.md#its-conformance-cases) (A1 to A23) | #0432 (E1.05-T01-S03), #0470 (E1.08-T01-S03) for A15 to A17, #0514 (E1.13-T01-S04) for A18 to A22, and #0554 (E1.15-T02-S02) for A7a to A7i and A23; I1 to I39 of #0297 and #0353 retired by #0432 |
| `box/tests/test_agentspace_idle.py` | Not a `test-unmet-*` file and not run by the harness: the idle check's own test, D11's rule and D57's horizon, through the idle check's three seams ([The idle check's test](#the-idle-checks-test)) | [operator.md, The idle check and the lease horizon](operator.md#the-idle-check-and-the-lease-horizon) | #0172 (E0.08-T01-S05) |
| `box/tests/test_agentspace_install.py` | Not a `test-unmet-*` file and not run by the harness: `install.sh`'s own test, the edges of its `/etc/environment` `PATH` edit, through its two seam variables, and from #0487 the CA check, through `AGENTSPACE_INSTALL_ONLY=ca` ([The idle check's test](#the-idle-checks-test)) | [operator.md, What sync installs](operator.md#what-sync-installs) | #0193 (E0.12-T02-S03, #0252) |
| `box/tests/test_agentspace_ask.py` | Not a `test-unmet-*` file and not run by the harness: `agentspace-ask`'s own test, its refusals, its metadata calls, its message and signature, its group and its deduplication ID, its tries and its outcomes, through its three seams ([The idle check's test](#the-idle-checks-test)) | [operator.md, Requests to the keeper](operator.md#requests-to-the-keeper) | #0526 (E1.14-T01-S05), changed by #0538 (E1.14-T02-S05) |
| `box/tests/test_agentspace_answer.py` | Not a `test-unmet-*` file and not run by the harness: `agentspace-answer`'s own test, its refusals, the Codex it runs and how, and its exit codes, through its one seam ([The idle check's test](#the-idle-checks-test)) | [operator.md, Requests to the keeper](operator.md#requests-to-the-keeper) | #0526 (E1.14-T01-S05) |
| `conformance/operator/test-gpu-setup.ps1` | The GPU setup of a provisioning run on a `windows/amd64` host, and the quick start's check of the driver: [E1.15-T01-S07's cases and plants](#e115-t01-s07s-cases-and-plants) | [operator.md, The GPU setup](operator.md#the-gpu-setup); D206 N2, N3 | #0550 (E1.15-T01-S07) |
| `conformance/operator/test-codex-rules.ps1` | `sync`'s row 6a, which brings Codex's rules up to date on a Linux host: its one ssh's exact arguments, its place after the `CLAUDE.md` copy and before the localswim build, and no line about it; the call still made with no `CLAUDE.md`; the call alone exiting 1, 255 or 3, each giving exactly its one warning, exit 0 and every later call, and with `-Quiet` no warning; a provisioning run printing the warning once and logging the resync's as `resync warning reason=<message>`, the host recorded `ready`; and a `windows/amd64` host's `sync` making no such call. Each result names its plant, `cr1` to `cr5`. An ssh that cannot be started on that call alone has no stand-in and is the crate's test | [operator.md, sync](operator.md#sync); D197 R1 to R3 | #0530 (E1.14-T02-S01) |
| `box/tests/test_agentspace_codex_rules.py` | Not a `test-unmet-*` file and not run by the harness: `agentspace-codex-rules`'s own test, what it writes to `~/.codex/AGENTS.md` from the preface and `~/.claude/CLAUDE.md`, the file it leaves alone, its whole-or-nothing write, its lines and exit codes ([The idle check's test](#the-idle-checks-test)) | [operator.md, What sync installs](operator.md#what-sync-installs); D197 R1 to R3 | #0530 (E1.14-T02-S01) |
| `scripts/test-watch-requests.ps1` | Not a `test-unmet-*` file and not run by the harness: the test of the keeper's request watch, `scripts/watch-requests.ps1`, on throwaway homes under `target/test-watch-requests/` with a stand-in `aws` whose queue is FIFO. It holds each line the watch prints, the record and the mark before each delete, a repeat printed once, the order of a project's requests when one cannot be finished, the failed reads and the window. Run it on Windows or on Linux with `pwsh -NoProfile -File scripts/test-watch-requests.ps1`, PowerShell 7.5 or later, which takes about two and a half minutes; `-Script <path>` tries a planted copy | [operator.md, Requests to the keeper](operator.md#requests-to-the-keeper), [handoff-v1.0-keeper.md, When a host sends a request](handoff-v1.0-keeper.md#when-a-host-sends-a-request) | #0527 (E1.14-T01-S06), changed by #0538 (E1.14-T02-S05) |
| `test-unmet-usage-help.ps1`, `test-unmet-host-commands-line.ps1` and `host-commands-common.ps1`, changed | No case of their own to list here: the first gained `guard`'s help block and `guard` in its command lists; the second `guard`'s refusals of `-Host`, `-All`, `-Alias` and `-InstanceType`, and `-GiB` checked for form and ignored; the third `Compare-Text` masking the spec line it quotes (architect, 2026-11-22) | [operator.md, Command line](operator.md#command-line), [guard](operator.md#guard) | #0182 |
| `test-unmet-commands.ps1`, `test-unmet-host-commands-all.ps1`, `test-unmet-host-provision.ps1`, `test-unmet-start-paths.ps1`, `test-unmet-push.ps1` and `helpers.ps1`, not changed by T04 | No new case: operator.md's table names the first four, and the first three were already at v0.08's text on `main` (E0.08-T03-S02, PR #125, for the first two; E0.08-T03-S05, PR #123, for `test-unmet-host-provision.ps1`); `test-unmet-commands.ps1` holds the `-GiB 0` and `-GiB -1` cases, and `test-unmet-start-paths.ps1` is the model of the on-request deadline cases. The table does not name `test-unmet-push.ps1` or `helpers.ps1`, and #0167's push is shown by the new `test-unmet-push-nested.ps1` | [operator.md, Which checks show it](operator.md#which-checks-show-it) | #0182 |

- **Every keeper file names a stand-in guard** (`AGENTSPACE_GUARD_CMD`), and a case reaches no real
  AWS CLI, `ssh` or `scp` ([The harness](#the-harness), the bullet for v0.08).
- **`test-unmet-sync-patch-wait.ps1` and the real 30 minutes.** [operator.md's
  table](operator.md#which-checks-show-it) puts a wait of the real 30 minutes, about 32, in a run
  asked for by name, as `test-unmet-start-paths.ps1`'s `deadline` is ([Cases that run only when
  asked for](#cases-that-run-only-when-asked-for)). **The file holds two such runs**, `-Case
  deadline` for `sync` and `-Case deadline-provision` for a provisioning run, and a default run
  neither runs nor reports them. **Its header names what they leave unshown:** `deploy`'s step 6
  when its wait runs out, since that step is `sync` and a third 30-minute run would show nothing
  more; the deadline's failure under `-Quiet`, which always prints; and the exact 30 minutes, which
  is checked to fall from 29 to 32 minutes after the start of the run.
- **No v0.08 case shows a host stopping**, a real Run Command or a real session, and the suite has
  no fake clock, so the grace's timing is a live check ([Coverage of the operator and the
  keeper](#coverage-of-the-operator-and-the-keeper), v0.08's rows).

**v0.09's files (E0.09-T04, #0205 and #0206, and one helper by #0207's pin P56).** **RFC 2119 keywords again.** Each is a
`test-unmet-*` file for a MUST that v0.09 adds, and **the installed v0.08 programs, which are the
suite's defaults until E0.09-T05-S01 (#0208) installs v0.09, do not meet them** where v0.08 lacks the
behavior: v0.08 answers every size but `m` `unsupported_size`, and its operator refuses
`-InstanceType` for the box. **A v0.09 build MUST pass every one**, and a `FAIL` against it is the
build's failure, as for every file above. Each case's result name says which spec case it is (`Z5`,
or the row of [operator.md, Which checks show it](operator.md#which-checks-show-it) in a few words).
**The results of T04's new files are in their pull requests; the run record**
([docs/runs/e0.09-t04-s03.md](runs/e0.09-t04-s03.md)) **covers the whole suite and the crates on
`main`**, in two parts by pin P55, with one operator file counted at this story's commit by pin P56,
**and cites v0.08's run of the box tests for the unchanged `box/`**; this page gives no count of
v0.09's.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-unmet-sizes-place.ps1` | Z1, Z2, Z3, Z4, Z6, Z7, Z11 and Z13: each size met at its type; `xxl` and `XXL` `unsupported_size`, with D71's message, beside `unsupported_platform` in the contract's order; a larger host meeting a smaller size while a live `ready` lease holds it; `no_capacity` with D66's message byte for byte, changing nothing; an expired, `released` or `unsatisfiable` lease and another project's not holding the host; expiry by the reading's time; no CA; another state folder's lease not holding it. And L1 and L2, two statements of lease-api.md's v0.09 text that no Z row covers, each a case of its own: a lease `unsatisfiable` with `no_capacity` staying so, with a later `create` judged afresh (Fields); and a size normalized, in any case and with surrounding whitespace, before it is judged (Size) | [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009), [On a `ready` host](driver.md#on-a-ready-host), [What it supports](driver.md#what-it-supports); [lease-api.md, Fields](lease-api.md#fields), [Size](lease-api.md#size) | #0205 (E0.09-T04-S01) |
| `conformance/lease-cli/test-unmet-sizes-pending.ps1` | Z5, Z8, Z9, Z10, Z12, Z14, Z15 and Z16: `pending` and a run of exactly `provision -Host <project>` for a host to be made larger or smaller; a record with no `instance_type`, or one the map does not hold, answering `pending` whatever holds the host; place's side of a run's deploy step under a held `provision.lock`; the 5-minute rule and `get`'s start; the box at `m` and at `l`; a `pending` lease holding every new lease of its project `pending`, and one outside `SIZES` or of another driver not; the box's type implied by a missing `hosts.json` and never written | [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009), [On a `ready` host](driver.md#on-a-ready-host), [Starting a provisioning run](driver.md#starting-a-provisioning-run), [Where it places a lease](driver.md#where-it-places-a-lease); [state.md, The host registry](state.md#the-host-registry) | #0205 |
| `conformance/lease-cli/provision-standin.ps1` | No case: v0.07's helper, which the two files above dot-source for their recording stand-in run (pin P12) | [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009) | #0155, used by #0205 |
| `conformance/operator/test-unmet-host-deploy-size.ps1` | Every `deploy` row of v0.09's part of operator.md's table: the command line, with `-InstanceType` for the box, `-Host swimcoach` and `-Host <project>`; the box's arguments, every member of `stack-parameters.json` but `InstanceType`; `deploy -Host` with and without `-InstanceType`, shown by v0.07's cases in `test-unmet-host-deploy.ps1`, kept passing, and not by this file; the record of the type read back; a failure after a successful `cloudformation deploy`; step 4's removal, and step 4 with no `hosts.json`; the deploy refused while `provision.lock` is held, and the lock held for its life; and a plain `deploy` of the box not changing its type | [operator.md, deploy](operator.md#deploy), [Command line](operator.md#command-line), [Which checks show it](operator.md#which-checks-show-it); [state.md, The instance type](state.md#the-instance-type) | #0206 (E0.09-T04-S02) |
| `conformance/operator/test-unmet-host-provision-size.ps1` | Every `provision` row of v0.09's part of operator.md's table: the lease state lock held, and one that cannot be taken; the type against a seeded lease state file, with `leases.lock` and `hosts.lock` both free when the stand-in `aws` is first called; the lease state file not valid; the log lines, `deploy done type=<type>` among them, and a resize on a `ready` host running every step; and step 9's `place done`, `place failed`, `place refused` and `place left` lines | [operator.md, provision](operator.md#provision), [Which checks show it](operator.md#which-checks-show-it); [driver.md, A resizing run](driver.md#a-resizing-run), [place_pending](driver.md#place_pending); [state.md, The lease state lock](state.md#the-lease-state-lock), [The provisioning run's log](state.md#the-provisioning-runs-log) | #0206 |
| `conformance/operator/test-unmet-host-provision-failures.ps1`, changed | A case with a typed seed: a failed step 4.2 removing the `instance_type` the record held | [operator.md, provision](operator.md#provision), step 4 | #0206 (#0204's review's N1) |
| `conformance/operator/host-commands-common.ps1` and `host-provision-common.ps1` | No case of their own: the helpers the two files above dot-source, each with E0.09-T03-S02's typed seeds and stand-in stacks ([The operator and the token push](#the-operator-and-the-token-push)) | [operator.md, The test seam](operator.md#the-test-seam) | #0156; #0204 |
| `conformance/operator/host-proxy-common.ps1`, changed in T04 | No case of its own: `New-HpHostRecord` seeds a `ready` record with `instance_type` `m9g.xlarge`, or none with `-NoInstanceType`, for the seven files that dot-source it, among them `test-unmet-host-alias-file.ps1`, whose lease `create` on its seeded host answered `pending` before the change ([The operator and the token push](#the-operator-and-the-token-push)) | [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2 | #0207 (E0.09-T04-S03, pin P56) |
| `harness.ps1`'s `Add-ConformanceReadyHost` and `test-unmet-host-alias-bytes.ps1`'s `New-PgHostRecord`, changed | No case of their own: each `ready` record seeded with `instance_type` `m9g.xlarge`, or none with `-NoInstanceType` (pins P3, P29); and C20 rewritten to Z14's form | [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009), "Cases of earlier releases that change with v0.09" | #0203 (E0.09-T03-S01, PR #140) |
| The eight lease CLI files of E0.09-T01-S03's sweep, changed | No case of their own: every unsupported size moved from `l` or `xl` to `xxl`, or `XXL` ([Running the suite](#running-the-suite), "What v0.09 changes") | [lease-api.md, Size](lease-api.md#size); D71 | #0199 (E0.09-T01-S03, PR #133) |
| `test-unmet-usage-help.ps1` and `test-unmet-host-commands-line.ps1`, changed | No case of their own to list here: the help copies at v0.09's text, and check 6 removed | [operator.md, Command line](operator.md#command-line) | #0202 (E0.09-T02-S03, PR #137) |
| `test-unmet-host-deploy.ps1`, `test-unmet-host-deploy-registry.ps1`, `test-unmet-host-provision.ps1`, `test-unmet-host-commands.ps1` and `test-unmet-host-commands-all.ps1`, changed | No case of their own: their expected arguments and records at v0.09's ([The operator and the token push](#the-operator-and-the-token-push)) | [operator.md, deploy](operator.md#deploy), [provision](operator.md#provision) | #0204 (E0.09-T03-S02, PR #142) |
| `conformance/schemas/test-state-schemas.ps1`, unchanged | No case of its own: it checks the host registry schema's `instance_type` through the valid and invalid samples E0.09-T01-S02 added (PR #135), as it checks every state schema with samples | [state.md, The host registry](state.md#the-host-registry), [The instance type](state.md#the-instance-type) | #0198 (E0.09-T01-S02, PR #135) |

- **No lease CLI file shows a host's type change**: a stand-in run makes no host, and place reads
  only the records a case writes. **What no stand-in shows**, by driver.md's paragraph below its
  v0.09 table, is shown instead by:
  - **`SIZES`, `instance_type_for`, `meets` and `resize_target` over their whole domain:**
    `agentspace-driver-ec2`'s own tests, E0.09-T02-S02 (#0201).
  - **Place's decision row by row over stand-in files, `place_pending`'s two passes, its step 3.4,
    and place's `internal` answer for a lease state file lost under its caller's hold:** the same
    crate's tests, E0.09-T03-S01 (#0203).
  - **Pin P26's order against a `create` that runs at the same time:** `agentspace-sync`'s own
    tests of provision's deploy step, E0.09-T03-S02 (#0204).
  - **A run's `place_pending` through `provision`, the type a run's deploy step passes, and pin
    P26's order as the stack's deploy sees it:** the operator's cases above, #0206.
  - **A host's type changing, and everything that needs a real host:** D70's live checks,
    E0.09-T05-S01, #0208 ([Coverage of the operator and the keeper](#coverage-of-the-operator-and-the-keeper),
    v0.09's rows).

**v0.10's files (E0.10-T04, #0221 and #0222).** **RFC 2119 keywords again.** Each is a conformance file
for a MUST that v0.10 adds: four lease CLI files for contract v1 (`test-plan-sizes.ps1`,
`test-plan-sized-for.ps1`, `test-plan-errors.ps1` and `test-v1-compatible.ps1`) and three
`test-unmet-*` files (the lease CLI's D77 file and S02's two operator files), and **the installed v0.09 programs, which are the suite's defaults until
E0.10-T05 (#0224) installs v0.10, do not meet them** where v0.09 lacks the behavior: v0.09 has no
`--plan`, no `sized_for`, no `plan_too_large`, no `last_success_at`, and a `bootstrap` that answers an
`ssh` file that is not a program with `Could not run` and not with the seam's line. **A v0.10 build MUST pass every one**, and a `FAIL` against it is the build's failure, as
for every file above. Each case's result name starts with the anchor of the spec section it enforces
(`lease-api.md#plan:`, `lease-api.md#fields:`, `driver.md#starting-a-provisioning-run: Y1 ...`,
`operator.md#provision:`, `operator.md#the-test-seam:`). **The results of T04's new files are in their
pull requests (#159 for E0.10-T04-S01's, #160 for E0.10-T04-S02's, #0222); the run record**
([docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md)) **covers the whole suite and the crates, and the
box's tests with the whole discovery command**. This page gives each new file's number of results and
its results against the installed v0.09 programs and the empty program (below), and of the whole run
only the box's 172 ([The idle check's test](#the-idle-checks-test)).

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-plan-sizes.ps1` | The size a plan picks: each size's edges (2 and 4 agents at once `s`, 5 and 8 `m`, 9 and 16 `l`, 17 and 32 `xl`, the dev lead counted), made ready on a record at the size's type; the same eight counts with a platform no backend has, the sizes picked being four different ones; a tie between two busiest turns (the first wins, its name in `sized_for`), a tie with a lesser turn between, the busiest turn last and in the middle, turns not summed, several stories summed with one dev lead for the turn; the peak counted from `after` as the width of the graph (a chain, a root and its dependants, a dependency through another subagent, a diamond, two chains, an `after` naming a subagent listed later, and the three forms that mean none: absent, `[]` and `null`), each giving another size than the count of subagents or of direct `after` entries would; a subagent's model and effort changing nothing | [lease-api.md, Plan](lease-api.md#plan), [`create`](lease-api.md#agentspace-lease-create); D73 to D76 | #0221 (E0.10-T04-S01) |
| `conformance/lease-cli/test-plan-sized-for.ps1` | `sized_for` on a ready, expired and released plan lease through `create`, `get`, `list`, `renew` and `release` (the expired one reached by moving `expires_at` into the past, as the suite does), on a `pending` one (a host not at the size, no live lease, row 6) and on an `unsatisfiable` one (`no_capacity` by a live `ready` lease on a smaller host, row 5, and `unsupported_platform`), each read back unchanged; a lease with no plan beside each, with none; a plan with no name or a null one giving a `sized_for` with no `plan`; names with spaces, quotes, a backslash, mixed case and the longest form of 64 characters printed as the plan writes them; and no output printing a story, a subagent, a model or an effort | [lease-api.md, Fields](lease-api.md#fields), [Output](lease-api.md#output); D75, D76 | #0221 |
| `conformance/lease-cli/test-plan-errors.ps1` | `--plan` with `--size` as a `usage` error with `field` `plan`, in each order and each form, the later flag standing, and its rank among the other usage errors; the order the values are checked in (project, platform, profile, plan, size, ttl), with help winning over everything; every refusal of a plan as `invalid_value` for `plan`, exit 2, with the frame `Plan '<value>' is not a valid plan: <why>.` and the `<why>` of the first check the plan fails, in the table's order (the size bound of 262144 bytes with a byte order mark counted; a file that cannot be read: missing, a folder, a device, a pipe, locked, `-`, an argument with U+FEFF, a lone surrogate or a control character; UTF-8; JSON; a member named twice; the plan schema; a turn, a story or a subagent named twice; an `after` naming no subagent of its story; a cycle); a refused plan recording no lease and creating nothing, and no message carrying an operating system's error text, a path but the argument, or a value of the document; and `plan_too_large`: 32 agents at once fit and 33 do not, by stories, by subagents and by the width of `after`, the busiest turn and not the sum, the first on a tie, its only reason whatever the platform and the profile, the message byte for byte, `size` `xl` and `sized_for` kept through `get`, `list` and `release`, decided before any driver is asked, so with no CA, no host and no run | [lease-api.md, Plan](lease-api.md#plan), [Fields](lease-api.md#fields), [`create`](lease-api.md#agentspace-lease-create), [Command lines](lease-api.md#command-lines), [Exit codes and errors](lease-api.md#exit-codes-and-errors); D74, D75, D81 | #0221 |
| `conformance/lease-cli/test-v1-compatible.ps1` | D76's check: every document of a command line with no `--plan`, a lease in each of 5 states (`ready`, `pending`, `expired`, `released`, `unsatisfiable`), each of 4 reasons, a list, and an error of each of 6 codes, in at least 80 documents, valid against `schemas/v0/` as well as against v1's, and none holding `sized_for`, the reason `plan_too_large` or the field `plan`; a state file that cannot be read giving `internal`; 4 controls that pass v1's schemas and fail v0's (a lease made with `--plan`, a `plan_too_large` lease, `--plan` with `--size` and a plan file that does not exist, the last two naming the field `plan`), so that a validator accepting everything cannot pass; and a result that every state, reason and code was seen | [lease-api.md, Versioning](lease-api.md#versioning), "What v1 keeps of v0", [Schemas](lease-api.md#schemas); D76, D80 | #0221 |
| `conformance/lease-cli/test-unmet-pending-due-after-success.ps1` | Y1 to Y5, driver.md's cases for D77, **19 results**: **Y1** (2): a success at or after `last_attempt_at` makes the next start at once, by a `get` of a stored `pending` lease and by a `create --size l` in a case of its own, each starting the stand-in once with exactly `provision -Host <project>`, setting `last_attempt_at` to now and leaving no `last_success_at`; **Y2** (8): `last_success_at` older than `last_attempt_at`, or absent, waits 5 minutes, for a `get` and a `create --size l` each, and starts once at 5 minutes or more; **Y3** (1): equal seconds, a `get` starts once and removes `last_success_at` in the write that sets `last_attempt_at`, and a second `get` starts nothing and leaves the registry as that write left it (pin P24); **Y4** (4): a record as a run whose placing failed or left a lease leaves it, with no `last_success_at`, answers as Y2's absent case and the next start comes at 5 minutes (pin P22); **Y5** (4): a held `provision.lock` stops a start that a success would make due, for a `get` and a `create --size l`. **Every `create` of Y1, Y2, Y4 and Y5 is made on the whole seed, the stored `pending` lease included, so it reaches row 1.** Each case seeds `last_success_at` itself, the lease CLI's stand-in provision writing nothing | [driver.md, Conformance cases for v0.10](driver.md#conformance-cases-for-v010), [Starting a provisioning run](driver.md#starting-a-provisioning-run); [state.md, The last success](state.md#the-last-success); D77 | #0221 |
| `conformance/operator/test-unmet-host-provision-success.ps1` | Rows 1 to 6 of operator.md's v0.10 table, **30 results** in the groups its names give: **step 3** (5): a `creating`, a `failed`, a `ready` and the box's `ready` record that held `last_success_at`, and a new record, each with `last_attempt_at` set to the run's start, no `last_success_at` and every other member as it was, in one write; **success** (5): a run that placed every pending lease writes `last_success_at` after `place done` and before `run done`, at or after `last_attempt_at`, with no other member changed, and a lease answered `unsatisfiable` beside a placed one (`place refused`) is not a failure; **not succeeded** (3): placing failed as a whole, a lease failed (a foreign file at its alias) and a lease left (a size the host does not meet), each exit 0 with its own `place` line and no `last_success_at`; **failed step** (6): steps 4, 5, 6 and 7 failing, for a `ready` host and one that was not, exit 1 with none; **step 8** (2): a registry write that fails, and `hosts.lock` held past its 30 seconds, each ending with none; **success write fails** (8): `hosts.lock` held past its 30 seconds, `hosts.json` that cannot be written, one that has become not valid, and the record gone, each giving `success failed reason=<why>` after step 9's lines and before `run done`, exit 0, no warning and no change to the file, in 2 results each; and **success write lock** (1): the write takes `hosts.lock` alone, with `provision.lock` held and the lease state lock free | [operator.md, provision](operator.md#provision), [Which checks show it](operator.md#which-checks-show-it); [state.md, The last success](state.md#the-last-success); [driver.md, Lock order](driver.md#lock-order); D77 | #0222 (E0.10-T04-S02) |
| `conformance/operator/test-unmet-seam-cannot-run.ps1` | **4 results**: `bootstrap` with `AGENTSPACE_SSH_CMD` naming a file that exists and is not a program (defect #0227), one that does not exist, and a folder, and with `AGENTSPACE_AWS_CMD` naming a file that is not a program, each ending `agentspace: <variable> names <value>, which cannot be run.` as the last line of stderr with exit 1, with no `Could not run` line, nothing on stdout and no stand-in `ssh` or `scp` started | [operator.md, The test seam](operator.md#the-test-seam), "What each one does" | #0222 |
| `test-usage-errors.ps1` and `test-values.ps1`, changed | Comments only: the first's header says exactly six `field` cases MUST carry it and that the sixth, `--plan` with `--size`, and its ranking are in `test-plan-errors.ps1`; the second's, the order of the values with `plan` | [lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors) | #0221 |

- **Against the installed v0.09 programs, run with the four variables unset** (PR #159's table for S01's
  files, and S02's author runs for S02's; each file also passes every result against `main`'s build):
  - **The D77 file passes 11 of its 19 and fails 8: the cases that seed `last_success_at`**, which v0.09's
    schema refuses, so each `create` that seeds one fails there and each case whose start D77 makes
    due starts nothing. **It is never "every result" that fails**: a `get` that seeds one and expects no
    start passes there, since `check_pending` drops a registry it cannot read, and so do the cases that
    seed none (Y2's absent case and Y4), whose 5 minutes v0.09 already had.
  - **`test-plan-sizes.ps1` passes none of its 38; `test-plan-sized-for.ps1` passes 17 of 50** (the
    results about a lease with no plan); **`test-plan-errors.ps1` passes 12 of 298; and
    `test-v1-compatible.ps1` passes 90 of 94**, failing only its 4 controls, since a command line with no
    plan prints v0's document by design.
  - **`test-unmet-host-provision-success.ps1` passes 1 of 30** (a new record added with
    `last_attempt_at` and no `last_success_at`, which v0.09 also does) **and `test-unmet-seam-cannot-run.ps1`
    passes 3 of 4**, failing the case of #0227: v0.09's `bootstrap` answers an ssh file that exists and
    is not a program with `Could not run`, and already answers the other three cases with the seam's
    line.
  - **Against the empty program no result of a file passes**: PR #159's table gives 0 passed and 38,
    50, 298, 84 and 19 failed for S01's `test-plan-sizes.ps1`, `test-plan-sized-for.ps1`,
    `test-plan-errors.ps1`, `test-v1-compatible.ps1` and the D77 file, and S02's author's run of the two
    operator files against an empty operator printed 0 passed and 23 failed for the success file, and 0
    passed and 4 failed for the seam file. The whole-suite run's empty-program step
    MUST show each lease CLI file exiting 1 ([Running the suite against a build's output
    folder](#running-the-suite-against-a-builds-output-folder), step 5).
- **A file's results in its pull request are not the build's whole-suite result**: the run record runs
  each against the build, at the commit its sections name, and shows by a diff that the files at the
  final `main` are those it ran ([docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md#the-commits)).

**v0.11's files (E0.11-T04, #0239 to #0241).** **RFC 2119 keywords again.** Each is a conformance file for a
MUST that v0.11 adds, or a helper: three lease CLI files and one changed for contract v2, the stand-in board,
one operator file of T02's and S02's change to a helper. **The installed v0.10 programs, which are the suite's
defaults until E0.11-T05 (#0242) installs v0.11, do not meet them** where v0.10 lacks the behavior: v0.10 has no
`--board`, `--epic` or `--turn`, no `budget_minutes`, no `board`, `epic` or `turn` as an error's `field`, and a
ProxyCommand that reaches the box for a lease that is not `ready`. **A v0.11 build MUST pass every one**, and a
`FAIL` against it is the build's failure, as for every file above. **This page gives no result of these files
against the installed v0.10 programs, and no run of that kind was made for the record**; the empty-program run
MUST show each of the 46 lease CLI files exiting 1 ([Running the suite against a build's output
folder](#running-the-suite-against-a-builds-output-folder), step 5), and the run record
([docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md)) gives the results against the build.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/board-standin.ps1` | **No case: the stand-in board**, a loopback server a case starts on a port it picks, one fixture, one log and one ready file; its interface is [The stand-in board and its credential](#the-stand-in-board-and-its-credential) and its calls where that is silent are in [The stand-in board](#the-stand-in-board) (pin P9). **It has a self-test of its own**, a planted-copy proof that its log holds no token, which is not committed | [lease-api.md, The board read](lease-api.md#the-board-read); D86, D88 | #0239 (E0.11-T04-S01) |
| `conformance/lease-cli/test-board-plan.ps1` | The seven items of [What the board cases MUST show](#what-the-board-cases-must-show) and pin P5's deep-nesting cases; **its reasons pass through one redaction function that hides the run's token, with a control result that shows it**, and a DPAPI preflight under the moved home that SKIPs every case that needs a token when it fails. **245 results** at S01's sent head, `1ef1085`, from [its row in the run record](runs/e0.11-t04-s03.md#the-lease-cli-suite-at-the-final-main) | [lease-api.md, The board read](lease-api.md#the-board-read), [The plan block](lease-api.md#the-plan-block), [Board](lease-api.md#board), [Epic](lease-api.md#epic), [Exit codes and errors](lease-api.md#exit-codes-and-errors); D83, D86 to D88 | #0239 |
| `conformance/lease-cli/test-plan-turn-ttl.ps1` | **381 results**: `--turn`, the TTL rules, `budget_minutes`, the thirteen usage cases that carry `field` and the order the values are checked in, each from a file and again from an epic's block on the stand-in; its reasons pass through `Format-TtText`, with a control result | [lease-api.md, Turn](lease-api.md#turn), [TTL](lease-api.md#ttl), [Plan](lease-api.md#plan), [Command lines](lease-api.md#command-lines); D83 to D87 | #0239 |
| `conformance/lease-cli/test-v2-compatible.ps1` | **151 results**: contract v2 keeping v1 and v0, with its controls ([The lease CLI's table](#running-the-suite)) | [lease-api.md, Versioning](lease-api.md#versioning), [Schemas](lease-api.md#schemas); D76, D87 | #0239 |
| `conformance/lease-cli/test-v1-compatible.ps1`, changed | **95 results**, one more than v0.10's 94: v1's schemas read from `schemas/v1/` for v1 and `schemas/v0/` for v0, and a fifth control (an error naming the field `turn` passes `schemas/` and fails `schemas/v1/` and `schemas/v0/`) | [lease-api.md, Versioning](lease-api.md#versioning); D76, D87 | #0239 |
| `conformance/operator/test-unmet-proxy-not-ready.ps1` | #0229: the alias of a `released`, `expired`, `unsatisfiable` or `pending` lease refused with no tunnel, no call and no push; an argument of lease alias form refused while the lease state file cannot be read or is not valid; a `ready` lease still connecting; an alias that is no record's, and a missing file, reaching the box; the retry on a sharing violation, bounded; nothing written by a refusal | [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand), [A lease that is not ready (#0229)](operator.md#a-lease-that-is-not-ready-0229) | #0237 (E0.11-T02-S04) |
| `conformance/operator/test-unmet-host-proxy-lookup.ps1`, changed | The cases that #0237 changed: the lease alias whose lease has expired, a lease state file that is not JSON, has `version` 1, holds two records with one `id` or does not fit its schema, a folder at its path, and the `AGENTSPACE_DIAGNOSTIC` case, each refused from v0.11 | [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand) | #0237 |
| `conformance/operator/host-provision-common.ps1` and `test-unmet-host-provision.ps1`, changed | No case of their own: `Get-HpLogShape` quotes an unparsed log line through `ConvertTo-HpMasked`, and the reason of `test-unmet-host-provision.ps1` that quotes a line does too | [The operator and the token push](#the-operator-and-the-token-push), N7 | #0240 (E0.11-T04-S02, PR #172) |

### v0.12's cases of the lease CLI and the keeper

**RFC 2119 keywords again.** These cases are written (E0.12-T04), and each is a row of another spec's own
table: **the lease CLI's are driver.md's M1 to M15** ([Conformance cases for
v0.12](driver.md#conformance-cases-for-v012)) **and two of this story's own, LP1 and LP2**, and **the keeper's
are keeper.md's H19 to H29** ([Conformance cases for a host per project and
platform](keeper.md#conformance-cases-for-a-host-per-project-and-platform)). Each file's header names the
cases it holds, and **each expectation is the spec's text, never a program's output**. Read from the
S01 and S03 branches' files with `git show` (E0.12-T04-S05, part 1), which are the files of the turn's S01 (#0261) and S03 (#0263):

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-unmet-lease-platform-create.ps1` | **M1**, for each of `linux/amd64` and `windows/amd64`: a `create` with no `--profile` for a project whose record on that platform is `ready` at the platform's `m` type answers `ready` with the platform's default profile and its user, and starts nothing; **M15**, a `windows/amd64` lease made `ready` as M1 does, whose `renew` keeps `ssh.user` `agent` and, from v1.15, starts its home's quiet ssh stand-in once with the arguments that run the host's stamp program, and whose `release` starts none and removes its alias file and folder with a `hosts.json` that is not valid; **LP1**, each of `s`, `m`, `l` and `xl` answering `ready` on each of the two new platforms for a record at that size's type ([lease-api.md, Size](lease-api.md#size)); **LP2**, a stored unsatisfiable `windows/amd64` lease with `agent-linux`, as v0.11 wrote it, printed by `get` and `list` as it was stored and never re-derived (the architect, 2026-11-26, for v0.12-T01, pin P25; [lease-api.md, Profile](lease-api.md#profile)) | [driver.md, Conformance cases for v0.12](driver.md#conformance-cases-for-v012); [lease-api.md, Platform](lease-api.md#platform), [Profile](lease-api.md#profile), [Size](lease-api.md#size) | #0261 (E0.12-T04-S01) |
| `conformance/lease-cli/test-unmet-lease-platform-reasons.ps1` | **M2**, an unsupported platform (`windows/arm64`, `linux/amd64/v3`) answering one `unsupported_platform` reason, and **M3**, a profile that is not the platform's own answering one `unsupported_profile` reason, each with v0.12's message byte for byte and each run in two homes that give the same answers, one with every host and one with files that do not validate, so that no case passes by a build having read them | [driver.md, Conformance cases for v0.12](driver.md#conformance-cases-for-v012); [lease-api.md, Fields](lease-api.md#fields) | #0261 |
| `conformance/lease-cli/test-unmet-lease-platform-place.ps1` | **M4**, **M5** and **M6**, a platform the project list does not approve (`no_capacity`, v0.12's message; with no entry, `unknown_project` from v1.13, and v0.07's `no_capacity` message until then) and one it approves (`pending`, a `creating` record appended at the file's end, the stand-in started once with five arguments); **M12**, the registry by project and platform; **M13**, a project list that cannot be read; **M14**, no `hosts.json` and no `projects.json` | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease) | #0261 |
| `conformance/lease-cli/test-unmet-lease-platform-hosts.ps1` | **M7** to **M11**: a host's `ready` leases on another platform holding nothing here, the `m8a` column's sizes, a record at another column's type meeting no size, each host's own `provision.lock`, and a `get` of a stored `pending` `windows/amd64` lease starting the run for its own platform | [driver.md, On a ready host](driver.md#on-a-ready-host), [Sizes and instance types](driver.md#sizes-and-instance-types), [Lock order](driver.md#lock-order) | #0261 |
| `conformance/lease-cli/lease-platform-common.ps1` | **No case:** the common file of the four above, prefix `Lp`, owned by S01 alone (the architect, 2026-11-27, for v0.12-T04, pin P17) | [The shared mask](#the-shared-mask) | #0261 |
| `conformance/keeper/test-unmet-platform-holders.ps1` | **H19 to H29**, all in this one file (the architect, 2026-11-26, for v0.12-T04, pin P9): **H19**, one holder for each platform's host of a project and never one through both, with the records and logs of each; **H20**, the pass's turns in the registry's file order and no sorted order; **H21** and **H22**, a lease's host found by its project and platform, and a lease on a platform with no host on none; **H23**, the pass stopping a `windows/amd64` holder that no ready lease explains and keeping the `linux/arm64` one; **H24**, **H25** and **H26**, the file names that are no record, a record whose `platform` member disagrees with its name, and two hosts' records never read as each other's; **H27**, a holder log rotated by its host name; **H28**, failures, backoffs and graces that are one host's alone. **H29 is shown by two cases of this file's own, H29a and H29b**: a registry of the box and two projects with no record naming a platform, and the same with every record holding `linux/arm64`, each started, kept and stopped line for line as v0.11 did. It adds no mode to `keeper-common.ps1` | [keeper.md, Conformance cases for a host per project and platform](keeper.md#conformance-cases-for-a-host-per-project-and-platform) | #0263 (E0.12-T04-S03) |
| `conformance/keeper/test-unmet-invalid-holder-record.ps1` | **V1** to **V9**, all in this one file (D134, v1.1-T01): **V1** to **V7**, a holder record read whole that fails item 1 of keeper.md's Trusting the record, one fault each (unparseable JSON, a field missing, a field of the wrong type, a field of the wrong form, a bad alias, a platform other than its file's, a PID out of range), removed by its host's turn, with the pass going on as with no holder and nothing started, kept or stopped (R1, R2); **V8**, a valid record held open so that it cannot be read, never removed and read again by the next pass (R1, R3); **V9**, a record that is not valid and cannot be removed, left in place with the pass's outcome, log and exit unchanged and removed by the next pass (R4). Its plants are in `conformance/keeper/invalid-record-plants.md`. It adds no mode to `keeper-common.ps1` | [keeper.md, Trusting the record](keeper.md#trusting-the-record) | #0324 (E1.1-T01-S02) |

**A file's counts and its results against v0.11's programs are in the run record**
([docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md)), and this page gives none, as it gives none for the
operator's files below. **Each file is a `test-unmet-*` file** and fails against the installed v0.11 programs
but for the controls and the cases that describe what v0.11 already did (each file's header names them: H29a,
and H24 for the keeper), **so the same red list rule applies**: each failure is by the case's own assertion
and never by a program that did not start, and the empty program passes none.

**Not shown here** (the architect, 2026-11-26, for v0.12-T04, pin P13): each is shown
by a crate test or by E0.12-T05-S02's live check, and none is "None" in the coverage tables
([v0.12's rows for the shared and Linux parts](#coverage-of-the-operator-and-the-keeper)).
- **H29's "every v0.11 case" beyond H29a and H29b.** The existing keeper files run against `main`'s build,
  and the record's final lanes rerun all eight keeper files on the merge (pin P13).
- **A keeper's look order across hosts**, and **a host absent from the registry taken after the registry's
  hosts in host-name order in a pass's turns**: `agentspace-keeper`'s own tests, `hosts.rs`
  (`the_turns_follow_the_registrys_file_order_then_host_names`) and `tests/hosts_by_platform.rs`
  (`a_look_walks_the_tracked_hosts_in_the_registrys_file_order` and
  `the_turns_follow_the_registrys_file_order_and_no_sorted_order`), since no stand-in times a look.

### v0.12's planned cases for the shared and Linux parts

**RFC 2119 keywords again.** These are the cases E0.12-T01-S04 (#0248) planned for what v0.12 adds to
the operator on the shared part (`-Platform`, the host chosen by project and platform, the guard, the
ProxyCommand's lookup) and on the Linux platforms (`linux/arm64` unchanged, `linux/amd64` added: the
image, the build). **They are written**: E0.12-T04-S02 (#0262) wrote the six files of the table after the
cases from this page and from operator.md's v0.12 text. **A rule
cited "architect, 2026-11-26, for v0.12-T01, pin Pn" is one of the dev lead's pins for v0.12's
specs, as the architect ruled it**, and binds a case as a decision does. **The texts this page's
writer chose where D91 to D101 left one open were all ruled by the architect on 2026-11-26, pins
P53 to P60**, and each is cited where it stands.
- **What is not here.** **Every case of a Windows host's behaviour is E0.12-T02-S04's**, written after
  the spike ([v0.12's planned cases for the Windows host](#v012s-planned-cases-for-the-windows-host)),
  and no case below starts one: a `windows/amd64` record or name appears only where a rule of
  D91 is about the record or the name alone (W13 and W17). **The driver's and the lease CLI's cases are
  [driver.md's](driver.md#how-it-is-reached)** (its own IDs; architect, 2026-11-26, for v0.12-T01,
  pins P11 and P31), and this page cites them only through a heading already on `main`.
- **The IDs continue this page's own scheme** (L1 and L2 of v0.09 are the precedent): a letter and
  a number, with no ID shared with driver.md or keeper.md (architect, 2026-11-26, for v0.12-T01,
  pin P11). **The letter is `W`, from W1 onward** (architect, 2026-11-26, for v0.12-T01, pin
  P45): driver.md's v0.12 cases use `M` and keeper.md's continue `H` (pin P31), so this page uses
  neither.
- **Every case runs the operator against the stand-ins**, in a throwaway home, as v0.07's host cases
  do ([The harness](#the-harness), [The operator and the token push](#the-operator-and-the-token-push)):
  an `aws`, an `ssh`, an `scp` and a `go` that record their arguments, a `hosts.json` and a lease
  state file that the case seeds, and a throwaway CA. **A case asserts on the variables and the
  arguments it names, and never prints or compares a captured environment** (AGENTS.md), and a case
  that runs the operator twice MUST NOT compare clock times across the runs.
- **The platform's two forms** (architect, 2026-11-26, for v0.12-T01, pin P1). A record, a document
  or a flag holds the normalized platform, `<os>/<arch>`, as lease-api.md normalizes `--platform`.
  **A name holds the platform with its one `/` replaced by `-`**: `linux-amd64`, `windows-amd64`.
  `linux/arm64` never appears in a name. **v0.12 supports exactly `linux/arm64`, `linux/amd64` and
  `windows/amd64`**, each matched exactly on the normalized platform (D98; architect, 2026-11-26,
  for v0.12-T01, pins P1 and P21). **The unsupported example is `windows/arm64`** (D98; architect,
  2026-11-26, for v0.12-T01, pin P20): no case below uses `linux/amd64` or `windows/amd64` as an
  unsupported platform.
- **The names, from D91's table and the host name** (architect, 2026-11-26, for v0.12-T01, pin
  P12): a host's name is `<project>` on `linux/arm64` and `<project>.<os>-<arch>` otherwise. For
  `linux/arm64`, the stack `agentspace-host-<project>`, the alias and host-key name
  `agentspace-host.<project>`, the folder `hosts\<project>\` and the operator certificate's key ID
  `operator-<project>`; for any other platform, `agentspace-<os>-<arch>-host-<project>`,
  `agentspace-host.<project>.<os>-<arch>`, `hosts\<project>.<os>-<arch>\` and
  `operator-<project>.<os>-<arch>`. From v1.0-T05 swimcoach's host has these names too (D128).
- **The registry's order is the file's order, which is creation order** (architect, 2026-11-26,
  for v0.12-T01, pin P46): a writer appends a new record at the end of `hosts.json` and never
  reorders it, and no sorting rule exists. A case that seeds records of one project on two
  platforms seeds them in an order that is not by project then platform, so that a sorting build
  fails it.
- **Contract v1 and v2's promises under v0.12** (architect, 2026-11-26, for v0.12-T01, pin P22, as
  [lease-api.md, Versioning](lease-api.md#versioning) words the carve-out): a command line naming
  none of `linux/amd64`, `windows/amd64` and `agent-windows` prints what v2 printed, **except P2's
  two messages**, `unsupported_platform`'s and `unsupported_profile`'s, **and P3's new
  `no_capacity` message**, and that message comes only from a project-list entry with
  `platforms`, which v2 could not read. So `test-v2-compatible.ps1` and `test-v1-compatible.ps1`
  keep their promise for every such command line, and W19 runs them; a command line that names one
  of the three MAY print a different document under v0.12 (D93).

**The cases.**

| ID | What it shows | Spec section |
|---|---|---|
| W1 | **`-Platform linux/arm64` changes nothing.** For each of `deploy`, `up`, `sync`, `down`, `status`, `grow -GiB 4`, `bootstrap` and `provision`, with `-Host <project>` for a `linux/arm64` host, and for the box with `-Host swimcoach`, a run with `-Platform linux/arm64` and a run without it print the same stdout and stderr, exit with the same code, make the same stand-in calls with the same arguments in the same order and write the same files with the same bytes. **Absent means `linux/arm64`** (architect, 2026-11-26, for v0.12-T01, pin P9). The box with no `-Host` is run without `-Platform` alone, since `-Platform` without `-Host` is W5's refusal | [operator.md, Command line](operator.md#command-line), [From the command line](operator.md#from-the-command-line); D91 |
| W2 | **The value takes every form the lease CLI's `--platform` takes, and is normalized through the same parser before it is used** (architect, 2026-11-26, for v0.12-T01, pins P1, P9 and P38): `-Platform " Linux/AMD64 "`, with surrounding whitespace and capitals, `linux/x86_64`, `LINUX/X86-64` and `linux/amd64` each act as `linux/amd64`, and `linux/aarch64`, `linux/AARCH64/v8` and `linux/arm64/v8` each act as `linux/arm64`, as W1's run without the flag does; every message and file name carries the normalized form, and the name part is `linux-amd64`. The parameter's name is matched without regard to case, as every other's is | [operator.md, Command line](operator.md#command-line); D91 |
| W3 | **A platform that is not one of the three is refused**, by each of the eight commands with `-Host <project>`, as a usage error before any AWS call or file write (architect, 2026-11-26, for v0.12-T01, pins P9 and P21). The values the parser accepts: `windows/arm64`, `Linux/RiscV64` (reported as `linux/riscv64`), `linux/amd64/v2`, `linux/x86_64/v3` (reported as `linux/amd64/v3`) and `darwin/arm64`; and values it refuses as not an `os/arch` pair: `linux`, `linux-amd64`, `windows`, `" Linux "` with its whitespace, and an empty value, each reported as operator.md's table gives it. Each ends with exit 1, nothing on stdout, the last line of stderr exactly its row of that table: **for a value the parser accepts, `agentspace: Platform '<platform>' is not supported; agentspace supports linux/arm64, linux/amd64 and windows/amd64.`**, P2's message byte for byte, with the normalized value (architect, 2026-11-26, for v0.12-T01, pin P2); **for a value it refuses, `agentspace: Platform '<arg>' is not an os/arch pair. Give one as in 'linux/arm64'.`**, the lease CLI's `invalid_value` message for `platform` byte for byte, with the value as given, so `" Linux "` reports `' Linux '` and an empty value `''` (architect, 2026-11-26, for v0.12-T01, pin P54); no program started, no AWS call, and nothing written in the home: no key, certificate, alias, registry write or `operator\` folder. The refusal is made before the host is looked up, as a bad `-Host`'s is | [operator.md, Command line](operator.md#command-line), [Exit codes](operator.md#exit-codes); D98 |
| W4 | **`guard` and `ca` refuse `-Platform`**, as they refuse `-Host` ([guard](operator.md#guard)), by check 1a (architect, 2026-11-26, for v0.12-T01, pin P39) with `agentspace: -Platform does not apply to <command>.` (architect, 2026-11-26, for v0.12-T01, pin P55), byte for byte, exit 1 and no program started; `guard -Host x -Platform linux/amd64` reports check 1's message, check 1 coming first | [operator.md, Command line](operator.md#command-line), [guard](operator.md#guard), [ca](operator.md#ca) |
| W5 | **The command line's other forms**, each a copy of operator.md's v0.12 text (architect, 2026-11-26, for v0.12-T01, pin P39): `-Platform` given twice; given with no value, worded as `-Host`'s is, `agentspace: -Platform needs a value.`; given a value that looks like a parameter; before and after `-Host`; **with `-All`, refused by check 3a** with `agentspace: -Platform and -All cannot be given together.` (architect, 2026-11-26, for v0.12-T01, pin P55), while `-All` alone acts on every platform's hosts; **with no `-Host`, refused by check 4a** with `agentspace: -Platform needs -Host <project>.` (architect, 2026-11-26, for v0.12-T01, pin P55), for every command, the box's included; and **the rank of the new checks, each right after the `-Host` check it mirrors** (`status -All -Platform linux/amd64 -InstanceType m8a.large` reporting check 3a, `provision -Platform linux/amd64` check 4, `status -Platform linux/amd64 -InstanceType m8a.large` check 4a), with the value's two rows right after `-Host`'s in the left-to-right reading; **every help block that names `-Platform`, byte for byte**, and the top level's, each with a line feed after every line and no carriage return (the help's wording settled by the dev lead's review under a delegation, architect, 2026-11-26, for v0.12-T01, pin P53); and **`guard`'s help block, byte for byte**, whose lease horizon is the end of its project's leases on its platform, and which names no `-Host`, `-Platform` or `-All` it does not take (architect, 2026-11-26, for v0.12-T01, pins P60 and P39). The copies of the help in `test-unmet-usage-help.ps1` and `test-unmet-host-commands-line.ps1` change with it, and so do the two cases that hold a help block's first line: `test-unmet-grow-zero.ps1`'s at its line 115 (`grow`'s) and `test-unmet-host-deploy-size.ps1`'s at its line 790 (`deploy`'s), whose `Usage:` lines gain `[-Platform <os/arch>]` | [operator.md, Command line](operator.md#command-line), [The top level](operator.md#the-top-level) |
| W6 | **A command acts on its platform's host, and on no other.** With `hosts.json` holding the project's records for `linux/arm64` and `linux/amd64`, each with its own stack, instance ID and state, `up`, `down`, `status`, `grow -GiB 4`, `sync`, `bootstrap`, `deploy` and `provision` given `-Host <project> -Platform linux/amd64` make every AWS, ssh and scp call with the amd64 record's values only: its stack `agentspace-linux-amd64-host-<project>`, its instance ID, its alias `agentspace-host.<project>.linux-amd64`, its push stamp `hosts\<project>.linux-amd64\localswim-pushed.json` and its folder. **No call carries the arm64 record's stack, instance ID or alias, and its stamp and files are left as they were.** Given `-Host <project>` alone, the same commands act on the arm64 record, by the names it has today. The key, certificate and alias a command signs are the platform's host's, the certificate's key ID `operator-<project>.linux-amd64` and the arm64 host's `operator-<project>`, byte for byte as before (architect, 2026-11-26, for v0.12-T01, pin P12). **A `linux/amd64` host's records, names and calls are the whole of this case; the same rows for `windows-amd64` are E0.12-T02-S04's** ([W20 to W32](#v012s-planned-cases-for-the-windows-host)) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host); [state.md, The host registry](state.md#the-host-registry); D91 |
| W7 | **A project with no host on the platform** (architect, 2026-11-26, for v0.12-T01, pins P3, P12 and P44). With only the project's arm64 record, every command but `provision` given `-Host <project> -Platform linux/amd64` fails before any program starts or any AWS call, exit 1, writing nothing, with the existing no-record message naming the host by its host name, `agentspace: Project '<project>.linux-amd64' has no host; provision -Host <project> -Platform linux/amd64 makes one.`; with no record at all and no `-Platform`, v0.07's message, byte for byte. **`provision -Host <project> -Platform linux/amd64` appends the amd64 record only for a project whose entry approves that platform**, leaving the arm64 record and every other byte for byte as it was. **It is refused before any AWS call, with no log, no folder and no record**: for an entry that does not approve the platform (an entry with no `platforms`, and one whose `platforms` omits it), with operator.md's message naming the project, never the host name, and the platform (architect, 2026-11-26, for v0.12-T01, pin P58); for a project with no entry, on either platform, with v0.07's project-list message, byte for byte, naming the project as `'<project>'` and never the host name (architect, 2026-11-26, for v0.12-T01, pin P58) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [provision](operator.md#provision); [state.md, The project list](state.md#the-project-list); D91 |
| W8 | **The registry is keyed by project and platform.** A record with no `platform` member is the `linux/arm64` host's, for every command (every record on Terry's laptop), and so is one holding `"linux/arm64"`; a record with `platform` `linux/amd64` is another host of the same project; **two records of one project and one platform, an absent member and `"linux/arm64"` among them, make the file not valid**, and every command that reads it fails with the registry's message, naming the file (architect, 2026-11-26, for v0.12-T01, pin P16). **The operator writes each platform's record by its own key**: a run that updates one leaves the other byte for byte; a new `linux/arm64` record is written with no `platform` member, and a new record of another platform with it (pin P16); **a new record is appended at the end of the file, and no record is moved**, so a file seeded with a project's `linux/amd64` record before its `linux/arm64` one keeps that order after every write (architect, 2026-11-26, for v0.12-T01, pin P46) | [state.md, The host registry](state.md#the-host-registry), [operator.md, The host registry, as the operator uses it](operator.md#the-host-registry-as-the-operator-uses-it); D91 |
| W9 | **`deploy` passes the platform's image, and the box's change set stays empty** (D94, D44; architect, 2026-11-26, for v0.12-T01, pins P41 and P43). `deploy -Host <project> -Platform linux/amd64` for a stack that does not exist first reads the platform's public parameter with `ssm get-parameter`, as operator.md's [deploy](operator.md#deploy), step 3, names it, then passes the arguments a new arm64 host's `deploy` passes, with the stack `agentspace-linux-amd64-host-<project>` and `HostName` that stack, `ImageId=<image>` with the stand-in's value, and `InstanceType=m8a.xlarge` last without `-InstanceType`, or `-InstanceType`'s value last with it; for a stack that exists, **no `ssm get-parameter`, no `ImageId` and every parameter's previous value**, so the image is set at creation and never changed by a later `deploy` (the stack's `ImageId` MUST NOT change on a live stack, [The stack](operator.md#the-stack)); and the `describe-stacks` and `cloudformation deploy` calls name that stack. **No line the operator prints holds the stand-in's image ID.** **`deploy` for the box and for a `linux/arm64` host, updating a stack, makes no `ssm get-parameter` and passes no `ImageId`, and the arguments of both are byte for byte those of v0.11's; creating a stack, from v1.0-T00, each reads linux/arm64's public parameter and passes `ImageId=<image>` (dev lead, 2026-11-28, pins L2 and L3; [v1.0-T00's cases](#v10-t00s-cases-for-the-move-to-us-east-2), U3 to U8)** | [operator.md, deploy](operator.md#deploy), [The stack](operator.md#the-stack); D44, D94 |
| W10 | **`sync` builds the localswim CLI for the host's own platform** (D94). With the `go` stand-in on the check's own `PATH` and `C:\Projects\localswim` present (the case reports SKIPPED, naming the folder, when it is absent, as `test-unmet-host-bootstrap-sync.ps1` does), `sync -Host <project> -Platform linux/amd64` prints `Building the localswim CLI for linux/amd64...`, runs `go build -trimpath -o <out> ./cmd/localswim` with `GOOS=linux`, `GOARCH=amd64` and `CGO_ENABLED=0` seen by the stand-in, `<out>` named `localswim-linux-amd64` in the command's own folder, and the `scp` of row 7 copies that file. **For a `linux/arm64` host and the box the line, the variables and `localswim-linux-arm64` are exactly today's.** No other platform's file is built or copied | [operator.md, sync](operator.md#sync), [Environment variables](operator.md#environment-variables), [The operator's folder, one per command](operator.md#the-operators-folder-one-per-command); D94 |
| W11 | **`status -All` prints the platform of each host off `linux/arm64`** (D91, D60; architect, 2026-11-26, for v0.12-T01, pin P57): such a host's report has its `Platform  <platform>` line right after its `Host` line, and **a `linux/arm64` host's has none**, the box's and every record's with no member included, so every arm64 host's part is byte for byte v0.11's; `status -Host <project> -Platform linux/amd64` prints the same line first, before its five, and `status -Host <project>`, with or without `-Platform linux/arm64`, prints none (pin P57). The `Host` line names a host off `linux/arm64` by its host name, `<project>.linux-amd64`, every arm64 host's `Host` line unchanged byte for byte (architect, 2026-11-26, for v0.12-T01, pin P12); and each `Leases <n> live` count is of the leases of that host's project **on that platform** alone, still as counts. A project with a live arm64 lease and none on amd64 reports its amd64 host `Leases    0 live`, and the box counts swimcoach's `linux/arm64` leases. **No existing case changes for the `Platform` line**: `test-unmet-status-leases.ps1` and `test-unmet-host-commands-all.ps1` seed only `linux/arm64` records, whose reports print none (pin P57) | [operator.md, status -All](operator.md#status--all), [Every host at once: `-All`](operator.md#every-host-at-once--all); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon); D60, D91 |
| W12 | **`-All` goes through the hosts in the file's order**, which is creation order, with no sorting (architect, 2026-11-26, for v0.12-T01, pin P46), for `status -All`, `down -All` and `sync -All`, each host's `Host` line before its part: a file seeded with `swimcoach`'s box, a project's `linux/amd64` record, then the same project's `linux/arm64` record is gone through in that order, where a build that sorts by project then platform fails it, and every platform's hosts are acted on. **`sync -All` over hosts of two Linux platforms builds the localswim CLI once for each platform present**, as `localswim-linux-arm64` and `localswim-linux-amd64`, **each with its own `Building the localswim CLI for <os>/<arch>...` line before the first host of that platform**, and copies each host the build of its own platform (architect, 2026-11-26, for v0.12-T01, pin P40); a failed host, a skipped host and the closing count are as v0.07's | [operator.md, Every host at once: `-All`](operator.md#every-host-at-once--all); D91 |
| W13 | **The guard explains a host by a live lease of its project on its platform** (D91, D56). With a running arm64 host and a running amd64 host of one project, in each combination of a live lease (`ready` and unexpired, or `pending`) on neither, either or both platforms: **a host is explained by the live leases of its own platform alone**, so a project whose only live lease is on amd64 leaves its arm64 host unexplained, logged and stopped after the grace, and the amd64 host untouched. **A running `windows/amd64` host whose project has only Linux leases is unexplained**, and stopped after the grace; the case seeds the record and the running instance and starts nothing Windows. A released, expired or `unsatisfiable` lease of the platform explains nothing, as for every host | [operator.md, guard](operator.md#guard); [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon); D56, D91 |
| W14 | **The guard sends each host its own horizon** (D57, D91; architect, 2026-11-26, for v0.12-T01, pins P29 and P42): one `ssm send-command` per running host the run did not stop, with `AWS-RunShellScript` on both Linux platforms, the expected seconds computed from the leases of that host's project and platform alone (the latest live `expires_at`, else the last lease end, else `LaunchTime`, as [guard](operator.md#guard) gives it), so an arm64 host's horizon is never lifted by an amd64 lease of its project, and the reverse. **The pass visits the hosts, and `ec2 describe-instances`' filter names their IDs, in the file's order** (architect, 2026-11-26, for v0.12-T01, pin P46), and the log's lines name a host off `linux/arm64` as `host=<project>.linux-amd64`, every arm64 host's line unchanged byte for byte (pin P12) | [operator.md, guard](operator.md#guard), [The idle check and the lease horizon](operator.md#the-idle-check-and-the-lease-horizon); D57, D91 |
| W15 | **A host's `provision.lock` is its own**: the lock of `hosts\<project>.linux-amd64\` held by the case leaves the project's arm64 host to be stopped, and the reverse; a folder that does not exist for a platform reads as free and is not created, as for every host. **A guard's decisions for the arm64 hosts and the box with no `platform` member in the registry are the same as v0.11's, case by case** (the cases of `test-unmet-guard.ps1`, unchanged, pass) | [operator.md, guard](operator.md#guard), [A host's part that fails](operator.md#a-hosts-part-that-fails); D56, D91 |
| W16 | **The ProxyCommand finds a lease's host by the lease record's project and platform** (D91; architect, 2026-11-26, for v0.12-T01, pin P8, which gives operator.md's [The ProxyCommand](operator.md#the-proxycommand) the lookup). With a `ready` lease of a project on `linux/amd64`, its alias reaches the amd64 record's instance, whatever the project's arm64 record, instance ID or state is. **With no `ready` record for the lease's platform, it is refused, never sent to the box**: exit 1, nothing on stdout, one line on stderr naming no host, no tunnel, and no call the stand-in `aws` records (architect, 2026-11-26, for v0.12-T01, pin P13, "as #0229's refusal is"); a `ready` `linux/arm64` lease with no `ready` record on `linux/arm64` still reaches the box, as before v0.12. A lease that is not `ready` is refused as v0.11's case refuses it, whatever its platform. **A lease record's platform is read from the record, never from the alias**, which is `agentspace-<project>-<8 hex digits>` on every platform (architect, 2026-11-26, for v0.12-T01, pin P7) | [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand), [The ProxyCommand](operator.md#the-proxycommand), [A lease that is not ready (#0229)](operator.md#a-lease-that-is-not-ready-0229); [state.md, Which host a connection reaches](state.md#which-host-a-connection-reaches); D49, D91 |
| W17 | **A host alias carries the platform, and no two names are equal.** `agentspace-host.<project>` is the arm64 host; `agentspace-host.<project>.linux-amd64` is the amd64 host, whatever its state (so the operator's own connections reach a host still `creating`); the platform part is the text after the alias's last `.`, since a project holds none. **Two records whose names look alike resolve to their own**: with the arm64 record of a project `foo-linux-amd64` and the amd64 record of a project `foo` both seeded, `agentspace-host.foo-linux-amd64` reaches the first and `agentspace-host.foo.linux-amd64` the second, and the stack names `agentspace-host-foo-linux-amd64` and `agentspace-linux-amd64-host-foo` are two (D91). A platform part that is not `linux-amd64` or `windows-amd64`, such as `windows-arm64`, one in capitals, and `linux-arm64` (which never appears in a name; architect, 2026-11-26, for v0.12-T01, pins P1 and P12) fail as a failed lookup does, with the caller's "Could not reach the host" line and no tunnel | [operator.md, From the ProxyCommand](operator.md#from-the-proxycommand); [state.md, A host's operator alias](state.md#a-hosts-operator-alias), [Agentspace's host keys](state.md#agentspaces-host-keys); D91 |
| W18 | **What a connection writes, it writes to its platform's host.** A missing `instance_id` is read from that platform's stack and written into that record alone, the other platform's record never touched; the push a connection makes is due or not by that host's own stamp at `hosts\<project>.<os>-<arch>\localswim-pushed.json`, and writes it; the box's stamp stays where it was. The other cases of v0.07's `test-unmet-host-proxy-instance-id.ps1` and `test-unmet-host-proxy-stamp.ps1` keep passing for the arm64 hosts | [operator.md, The ProxyCommand](operator.md#the-proxycommand), [The stamp](operator.md#the-stamp); [state.md, A host's push stamp](state.md#a-hosts-push-stamp); D50, D91 |
| W19 | **`linux/arm64` is unchanged** (D100): **the whole suite**, every file that exists on `main` at v0.12's start, **including every v2 document check** (`test-v2-compatible.ps1`, `test-v1-compatible.ps1`, `test-schemas.ps1` over `schemas/`, `schemas/v1/` and `schemas/v0/`), passes against v0.12's build **at `main`'s counts or more**, each file's passed count read from the run record of the release before ([runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md)) and a lower count a failure. **There are two carve-outs.** The first is pin P22's (architect, 2026-11-26, for v0.12-T01): a case whose command line names `linux/amd64`, `windows/amd64` or `agent-windows` MAY see a different document, and the lease CLI's v0.12 story moves every case that used one of them as unsupported to `windows/arm64` (pin P20), keeping its count; a case that compares P2's two messages or the `no_capacity` message of an entry with `platforms` (pin P3) compares v0.12's text. **The second is the operator's text that v0.12 changes for `linux/arm64` too**: the help blocks that gain `-Platform`, and `guard`'s (W5). `status -All`'s `Platform` line is not among them, since a `linux/arm64` host prints none (W11; architect, 2026-11-26, for v0.12-T01, pin P57). The cases that compare them, in `test-unmet-usage-help.ps1`, `test-unmet-host-commands-line.ps1`, `test-unmet-grow-zero.ps1` (its line 115) and `test-unmet-host-deploy-size.ps1` (its line 790), compare v0.12's text, changed by the story that writes W5, keeping each file's count. It is a run, not a file: [Running the suite against a build's output folder](#running-the-suite-against-a-builds-output-folder) gives its steps, and the architect's run record gives its counts | D100, D87, D91 |

**The files, as written** (E0.12-T04-S02, #0262; the architect, 2026-11-26, for v0.12-T04, pin P8, which
gives the six names). **Read from S02's branch**, each file's header and result labels name the cases below.
Each is a `test-unmet-*` file for a MUST that v0.12 adds, and the installed v0.11 programs, which are the
suite's defaults until the release's install, do not meet it.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-platform-flag.ps1` | W1 to W5 | [operator.md, Command line](operator.md#command-line) | #0248 (E0.12-T01-S04), written by #0262 (E0.12-T04-S02) |
| `conformance/operator/test-unmet-platform-hosts.ps1` | W6 to W8 | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on); [state.md, The host registry](state.md#the-host-registry) | #0248 |
| `conformance/operator/test-unmet-platform-deploy-sync.ps1` | W9 and W10; from v1.0-T00 W9 also shows U3 to U8 ([v1.0-T00's cases](#v10-t00s-cases-for-the-move-to-us-east-2)) | [operator.md, deploy](operator.md#deploy), [sync](operator.md#sync) | #0248, changed by #0279 |
| `conformance/operator/test-unmet-platform-all.ps1` | W11 and W12 | [operator.md, status -All](operator.md#status--all), [Every host at once: `-All`](operator.md#every-host-at-once--all) | #0248 |
| `conformance/operator/test-unmet-platform-guard.ps1` | W13 to W15 | [operator.md, guard](operator.md#guard) | #0248 |
| `conformance/operator/test-unmet-platform-proxy.ps1` | W16 to W18 | [operator.md, The ProxyCommand](operator.md#the-proxycommand) | #0248 |
| `conformance/operator/platform-common.ps1` | **No case: the common file of the six above, prefix `Pf`**, which holds the platform's seeding (a record with its `platform` member, a lease of a platform), the names a host takes, a snapshot of a home and a capture of a run. **It replaces the planned change to `host-commands-common.ps1`, `host-provision-common.ps1`, `host-guard-common.ps1` and `host-proxy-common.ps1`, which are not changed**: no seeding function takes a `-Platform`, and every existing file seeds what it did (the architect, 2026-11-26, for v0.12-T04, pin P11; [The shared mask](#the-shared-mask)) | [operator.md, The test seam](operator.md#the-test-seam) | #0262 |
| `conformance/operator/test-unmet-usage-help.ps1`, `test-unmet-host-commands-line.ps1`, `test-unmet-grow-zero.ps1` and `test-unmet-host-deploy-size.ps1`, changed | No new case: their copies of the help, whole or its first line (`test-unmet-grow-zero.ps1` at its line 115, `test-unmet-host-deploy-size.ps1` at its line 790), become v0.12's, as W5 says, and W19's second carve-out keeps each file's count. **They were the four red files of the baseline against `main`'s build** (the run record's operator baseline, 60 failures that were all stale help copies), **and were brought to operator.md's 11 `Help` blocks byte for byte** (the architect, 2026-11-27, for v0.12-T04, pin P16) | [operator.md, The top level](operator.md#the-top-level), [Command line](operator.md#command-line) | #0248, changed by #0262 |

- **The red list.** Against the installed v0.11 programs, which have no `-Platform` and refuse a
  registry record holding `platform`, **every case but W19 MUST fail as a whole**, each by its own assertion
  and never by the program not starting. **Its results about behaviour that v0.11 already has pass**:
  W1's runs without the flag, and the arm64 and box halves of W9, W10, W15 and W18. Against the
  empty program none passes. **The PR that makes
  these files carries the list of results that fail against the installed v0.11 programs and the
  list that pass, and the reviewer runs both**, as v0.10's did. This page gives no count: the run
  does.
- **What no case shows**, each named by a row of [v0.12's coverage rows](#coverage-of-the-operator-and-the-keeper): a real
  `linux/amd64` host made by the image, running the localswim CLI built for it, explained or
  stopped by the guard, and reached by its alias, which is D100's live check of `linux/amd64`. The
  localswim CLI's running on an amd64 host is shown only if that check names it; D100 names
  `agent-linux`'s tools, which do not include it, so until the install story's record names it, it
  is a gap ([v0.12's coverage rows](#coverage-of-the-operator-and-the-keeper)).
- **Not shown here, as written** (the architect, 2026-11-27, for v0.12-T04, pin P18, and the S02 pull
  request), each named in the coverage table as shown by a crate test or by E0.12-T05-S02's live check,
  and none "None":
  - **W12's failed-host half of the closing count.** The `ssh` stand-in fails only by call number, so a
    case shows the skipped-host half alone; the failed-host half is `agentspace-operator`'s
    `tests/all_hosts.rs` (`the_closing_count_is_of_the_records_and_counts_every_host_that_failed`) and
    E0.12-T05-S02's live check.
  - **W7's `provision` exit code.** Only the record `provision` appends is asserted, since the run fails
    later, at `sync`, on the stand-ins; the exit code is the operator crates' tests of `provision` and
    E0.12-T05-S02's live check, which makes a host by `provision`.
  - **W19, a run and not a file**: [the whole suite's run record](runs/e0.12-t04-s05.md) gives it, at
    `main`'s counts or more.

### v0.12's planned cases for the Windows host

**RFC 2119 keywords again.** These are the cases E0.12-T02-S04 (#0253) plans for a `windows/amd64`
host, after the spike ([docs/runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md); D100): the host agent's
own tests under `box/windows/` (D96), and the operator's cases on `-Platform windows/amd64` against
the stand-ins (D91, D94 to D97). **They are written**: E0.12-T03-S07 (#0260) wrote the host
agent's tests, **eight files** under `box/windows/tests/` ([below](#boxwindowss-tests)), which seven later
stories made sixteen, and E0.12-T04-S02
(#0262) the operator's four, from this page and from [operator.md's Windows
hosts](operator.md#windows-hosts), and a clean-room builder MUST be able to. **A choice this page's
writer made where D91 to D101 and the spike left one open is numbered N1 to N11**, and the
architect accepted each as written (architect, 2026-11-26, for v0.12-T02, pin P16), with N4, N5,
N8, N10 and N11 brought to operator.md's final text in the fix pass that followed; each cites that
pin where it stands. **Where
operator.md's Windows hosts gives no text for a case's expected outcome, the case is a gap that the
story's author reports, never a guess** (the rule at the top of this page: a guess is a gap to
report).

- **The IDs are two schemes, and neither reuses an ID** (N1; architect, 2026-11-26, for v0.12-T02,
  pin P16). The operator's
  Windows cases continue [the Linux part's](#v012s-planned-cases-for-the-shared-and-linux-parts)
  letter, `W`, as W20 to W32, since each is a case of the same operator on one more platform. The
  host agent's tests are `WB1` onward (`B` for box), since they run no operator and no program of the
  harness. Neither uses driver.md's `M` or keeper.md's `H`.
- **A Windows host's names are the platform's, from D91's table**: stack
  `agentspace-windows-amd64-host-<project>`, alias and host-key name
  `agentspace-host.<project>.windows-amd64`, folder `hosts\<project>.windows-amd64\`, and the
  operator certificate's key ID `operator-<project>.windows-amd64` (architect, 2026-11-26, for
  v0.12-T01, pin P12, as the Linux part cites it). **The unsupported example stays `windows/arm64`**
  (D98): no case below uses `windows/amd64` as an unsupported platform.

#### `box/windows/`'s tests

**D96 puts the host agent's tests on the laptop, under PowerShell 7, in a conformance-harness home,
and never on a host.** What follows binds the files of `box/windows/tests/`: **the five this page
planned, three more that E0.12-T03-S07 (#0260) wrote for rules no seam reaches, and
`test-agentspace-touch.ps1` (E1.05-T01-S02), `test-agentspace-gpu.ps1` (E1.15-T01-S04),
`test-agentspace-github.ps1` (E1.15-T01-S08), the signed-in desktop's two
(#0548), `test-agentspace-dcv.ps1` (E1.15-T01-S06),
`test-agentspace-tailscale.ps1` (E1.15-T01-S10) and `test-agentspace-disk.ps1` (E1.15-T01-S03), so sixteen files**
([the table of the files, as written](#the-files-of-the-windows-cases-as-written)). **They are counted apart
from the 109 conformance files**, and a whole-suite run runs all sixteen.
- **Where they live and how each is run.** The five files are named below. **The file list is
  operator.md's Windows hosts', "The host agent's files"** (architect, 2026-11-26, for v0.12-T02,
  pin P9 as pin P15 changes it): `box/windows/` holds `bootstrap.ps1`, `install.ps1`,
  `agentspace-boot.ps1`, `agentspace-patch.ps1`, `agentspace-patch-check.ps1`,
  `agentspace-idle-check.ps1`, `agentspace-tools.ps1`, `localswim.ps1`, `localswim` (the Git Bash
  shim that runs `localswim.ps1`), `sshd_config.agentspace`, `idle.conf` and, from E1.0-T00-S03
  (#0287), `cloudwatch-agent.json`, and
  `tests\test-agentspace-idle-check.ps1`, `tests\test-agentspace-install.ps1`,
  `tests\test-agentspace-patch.ps1`, `tests\test-agentspace-boot.ps1` and
  `tests\test-agentspace-patch-check.ps1`, the last two built by E0.12-T03-S07 (#0260) as the
  others are (architect, 2026-11-26, for v0.12-T02, pin P17); from E1.15-T01-S04 (#0547),
  `agentspace-gpu.ps1` and `tests\test-agentspace-gpu.ps1`; and, from E1.15-T01-S08 (#0551),
  `tests\test-agentspace-github.ps1`. **It holds no first-boot file**: the first boot is the
  template's Windows branch, which `HostOs=windows` picks (pin P15). Each runs alone,
  from the repository's root, with `pwsh -NoProfile -File box\windows\tests\<file>`, prints one line
  per case and a summary, and exits as [Running the suite](#running-the-suite) says (`PASS`, `FAIL`
  and `SKIPPED` lines; 0, 1 and 2). **A test MUST NOT start WSL**: the Windows host agent's tests need
  none, and the box's Linux tests are the only ones a run starts it for ([The idle check's
  test](#the-idle-checks-test)). **A run of the whole suite MUST run all five files** (N7;
  architect, 2026-11-26, for v0.12-T02, pin P16: E0.12-T04's whole-suite story adds them to [the whole suite's
  run](#running-the-suite-against-a-builds-output-folder), and its run record gives each file's
  counts, as it gives the box's).
- **`agentspace-dcv.ps1`'s seam is `AGENTSPACE_DCV_STATE` and `AGENTSPACE_DCV_FACTS`** (E1.15-T01-S06, #0549). **The
  script MUST NOT be started on the laptop with either unset**: a case that shows a
  refusal without them, here and in `test-agentspace-guard.ps1`, runs a copy cut right after its guard,
  `New-WtGuardOnlyCopy`, which is one more exception to the next rule.
- **A test runs one script as a subprocess, and MUST NOT import or dot-source it**, as the Linux
  twin does. **Each test is written from operator.md's Windows hosts and from this page, by an author
  who has not read the script** (D96; #0192 and #0193 require the same for Linux), so that a test
  cannot copy a defect of the script it tests. **It has these exceptions and no others**, each of
  which takes definitions from a script's parse tree alone and runs them, never the script:
  - **`test-agentspace-guard.ps1`'s case 6** (pin P17, F7): `install.ps1` is never run, as
    anyone, so its account test, the one definition of `Test-AgentspaceHostAgent`, is evaluated
    in a fresh `pwsh` child behind the tripwires, each account name passed in as data. So are
    `agentspace-dcv.ps1`'s (#0549), `Test-AgentspaceAgentAccount` and `Test-AgentspaceMayRun`, with the
    form and the SID.
  - **`test-agentspace-files.ps1`'s PowerShell 7 run cases** (architect, 2026-11-28, for
    v0.12-T05, P13, Q1; E0.12-T05-S03, #0273): `Install-AgentspacePowerShell7` and its two
    helpers, `Invoke-AgentspaceProgram` and `ConvertTo-AgentspaceArgument`, taken from
    `install.ps1`'s and `bootstrap.ps1`'s parse trees and run in a fresh Windows PowerShell 5.1
    with `TMP` and `TEMP` in the case's folder ([operator.md, Which PowerShell 7 a host
    gets](operator.md#which-powershell-7-a-host-gets)). Reason: no seam reaches a step that
    installs software, and a host-script variable that overrides a hash check is a worse risk
    than a test that runs the function alone. **It covers only that function and its helpers,
    and MUST NOT be read as allowing a whole script to be dot-sourced.**
  - **The idle task's triggers** (E1.15-T02-S01, #0553): `New-AgentspaceIdleTriggers`, taken from
    `install.ps1`'s parse tree and run in a fresh `pwsh`. It makes the two triggers in memory and registers
    nothing. No seam reaches the step that registers the task, and only a host shows that Task Scheduler
    fires them.
  - **v1.15-T01's cases of one function alone**: `test-agentspace-github.ps1`'s (#0551), in a fresh `pwsh`;
    and, in the test's own process, `test-agentspace-tailscale.ps1`'s (#0560), `test-agentspace-desktop.ps1`'s
    two (`Get-DesktopCalls`, `Invoke-DesktopQuietly`) and `test-agentspace-desktop-setup.ps1`'s
    `Test-DesktopSetupAccount`.
  - **The CloudWatch agent's run cases** (D121, option A; E1.0-T00-S03, #0287):
    `Install-AgentspaceCloudWatchAgent`, and every helper it calls, `Get-AgentspaceCloudWatchState`
    among them, taken from `install.ps1`'s parse tree and run in a driver under a fresh Windows
    PowerShell 5.1, by which the whole of `install.ps1` is parsed, with `TMP` and `TEMP` in the
    case's folder, against a stand-in release reached by a `file:` URL, a stand-in `msiexec` and a
    stand-in ctl runner, each a `.cmd` that records its arguments ([operator.md, The tests'
    seams](operator.md#the-tests-seams)). **The function reads the state itself, so the run cases
    MUST NOT reach the laptop's services** (architect, 2026-11-30): every generated driver defines
    stand-ins for `Get-Service` and `Set-Service` at its top level, ahead of its one `try`, and a
    case MUST assert that of every driver, shown failing on a planted driver without them
    (`W-STANDINS`); and **every run case passes the service name `AgentspaceTestCloudWatch`, a name
    no machine has**, in place of `AmazonCloudWatchAgent`, whose real name only the script's one
    call holds. **What no run reaches is checked exactly from the parse tree**: the one call and its
    12 arguments, the last two `$cloudWatchCtlLimitSeconds` and `$cloudWatchServiceWaitSeconds`
    (`W-CALLARGS`), and its place between steps 9 and 11 (`W-PLACE`); those constants, `120`
    (`W-CTLSECS`) and `30` (`W-WAITSECS`); the wait's one call, exactly
    `$service.WaitForStatus('Running', [TimeSpan]::FromSeconds($ServiceWaitSeconds))` (`W-NOWAIT`,
    `W-WAITFOREVER`); the function naming no URL, program, path or service of its own
    (`W-OWNPATH`); the download in both
    its branches (D121, as amended): its one call, `Invoke-WebRequest @download`, splatting a
    hashtable assigned once of exactly `-UseBasicParsing`, `-Uri $msiUrl`, `-OutFile $msiPath` and
    `-TimeoutSec 600` (`W-NOTIMEOUT`), the one key added to it, exactly
    `$download['OperationTimeoutSeconds'] = 60` (`W-NOSTALL`), and that key added only as the one
    statement of an `if` beside the hashtable, with no `else`, whose condition is exactly
    `$PSVersionTable.PSVersion.Major -ge 7` (`W-STALLALWAYS`), each part shown refusing planted
    texts by a control case. Windows bounds the connect at 600 seconds and, under PowerShell 7, any
    stall at 60, not the whole body, so a slow but steady download finishes, and that is accepted;
    under 5.1, where the run cases run, `-TimeoutSec` is the request's own timeout and the key is
    never added; the ctl's one call through
    `Invoke-AgentspaceProgramLimited` (`W-CTLWAIT`, `W-CTLSECS`); `msiexec`'s one call through
    `Invoke-AgentspaceProgram`, waited for with no limit and never stopped (`W-MSILIMIT`); and
    `Invoke-AgentspaceProgramLimited`'s
    `$taskkill = Join-Path ([Environment]::GetFolderPath('System')) 'taskkill.exe'` and
    `& $taskkill /T /F /PID $process.Id`, each exactly (`W-TASKKILL-BARE`, `W-TASKKILL-PID`). A
    case's own ctl limit is a few seconds, so the run case of a ctl that outlasts it, stopped with
    its process tree, runs in seconds, and its own service wait is a few seconds too. **The ctl
    stand-in writes a line on stdout either way and one on stderr when it fails**, and the cases
    show the ctl's output drained: stdout holding the `Installed:` line alone after a success, and
    stderr the step's warning alone and stdout none of the ctl's lines after a failure
    (`W-PASSTHROUGH`). **The `Get-Service` stand-in returns an object whose `WaitForStatus` the case
    controls**, recording each call and its timeout: a service the ctl leaves starting reads
    `Running` once waited for (`W-NOWAIT`), and one that never does is waited for once, with the
    case's limit, the run ending within it (`W-WAITFOREVER`), then reported with the "after the
    install" reason (`W-WAITCATCH`, `W-CHECK`) and no record (`W-RECORD-EARLY`). Every rule a
    `[control]` case alone had covered has its plant (D121, as amended at the review): `W-CHECK`,
    `W-RECORD-EARLY`, `W-RECORD-NEVER`, `W-STOPPED`, `W-PLACE`, `W-CALLARGS`, `W-OWNPATH`,
    `W-MSIEXIT` and `W-3010`, and a case that asserted two outcomes is two cases.
    **The run cases run under Windows PowerShell 5.1, not PowerShell 7**, a deviation from
    C-SEAM-WINDOWS that the architect accepted and recorded (D121, as amended at the review):
    PowerShell 7's `Invoke-WebRequest` refuses a `file:` URI. **Step 10 runs under PowerShell 7 on a
    host**, so the 7-only `OperationTimeoutSeconds` branch is shown by its text alone, and what
    PowerShell 7 alone does is shown only by the first Windows host's run (D120). Reason: the same
    as PowerShell 7's, and a new environment seam would change `install.ps1`'s seam detection,
    which `test-agentspace-guard.ps1` asserts as fixed text. **It covers only that function and its
    helpers**, and the same bar on dot-sourcing a script holds. **`windows-test-common.ps1` is
    loaded by many files, so every file that loads it (`git grep -l`) MUST be run again with a
    change to it** (D121). **The files' counts from E1.0-T00-S03 are not given here: the story's
    run record gives the counts.**
- **The home is the harness's rule** (N2; architect, 2026-11-26, for v0.12-T02, pin P16). A test
  makes one throwaway folder
  named `agentspace-conformance-<12 hex>` directly under `%TEMP%`, outside any git working tree,
  checks it with `Assert-ConformanceHomeRoot` and every write in it with `Assert-ConformancePath`, and
  removes it with `Remove-ConformanceHome` in a `finally` ([The harness](#the-harness)). It needs no
  CA, so it does not call `New-ConformanceHome`, which makes one with the operator. **The script runs
  with `USERPROFILE`, `HOME`, `LOCALAPPDATA` and `APPDATA` pointed into that folder, `TMP` and `TEMP`
  still set, and every other `AGENTSPACE_*` variable removed**, as the harness does for any program;
  and **a test MUST NOT run a toolchain program under the moved home** (AGENTS.md, "Terry's real
  files in a review"). A helper file of the tests' own, such as `windows-tests-common.ps1`, MAY hold
  this, and holds no case.
- **The seams are operator.md's Windows hosts', "The tests' seams", for `box/windows` alone**, as
  D63's three variables are `box/system`'s, each script's set together or not at all:
  `agentspace-idle-check.ps1`'s `AGENTSPACE_IDLE_STATE`, `AGENTSPACE_IDLE_CONF` and
  `AGENTSPACE_IDLE_FACTS`; `agentspace-patch.ps1`'s `AGENTSPACE_PATCH_STATE` and
  `AGENTSPACE_PATCH_FACTS`; `install.ps1`'s `AGENTSPACE_INSTALL_ONLY`, set to `sshd-config`,
  `AGENTSPACE_SSHD_CONFIG` and `AGENTSPACE_SSHD_TEST_PROGRAM` (architect, 2026-11-26, for v0.12-T02,
  pin P18); `agentspace-boot.ps1`'s `AGENTSPACE_IDLE_STATE` and `AGENTSPACE_PATCH_STATE`; and
  `agentspace-patch-check.ps1`'s `AGENTSPACE_PATCH_STATE` and `AGENTSPACE_PATCH_FACTS` (pin P17); and
  `agentspace-gpu.ps1`'s `AGENTSPACE_GPU_STATE` and `AGENTSPACE_GPU_FACTS` (E1.15-T01-S04).
  **No `box/windows` seam is named `*_CMD`** (pin P18): the keeper's test of the names the specs
  give reads every `docs/*.md` ([The operator's Windows cases](#the-operators-windows-cases), its
  note on a change that turns a test red). **A facts file**, JSON, holds every probe
  a script would make, and **in place of a power-off, a restart, a restart of sshd, a grow of `C:`
  and a start of the patch task** a script writes `poweroff` or `restart` in its state folder,
  `sshd-restarted` beside the `sshd_config` file, or `partition-grown` and `patch-started` in the
  patch state folder, each one line, the time as Unix seconds, and LF. **The clock is the real one**: a case sets
  its times, the horizon, the last activity and the facts' `boot` among them, relative to the time
  of its run. **No file that `sync` installs sets any of them, and a host MUST run every script with
  all of them unset**, as the Linux seams are. A seam that names a path outside the test's home is
  refused by the test (`Assert-ConformancePath`).
- **A test MUST NOT change the laptop** (N3; architect, 2026-11-26, for v0.12-T02, pin P16). The
  scripts register scheduled tasks, set services and the registry, restart `sshd`, search Windows
  Update and power the host off, and a laptop that ran them for real would be changed or stopped.
  **Every probe and act of a script under test is replaced by its seam, set whole**, and **the
  test's `PATH` holds a tripwire first for each program a script could start to do one of those**
  (`shutdown`, `sshd` and `schtasks` among them), as the harness's provisioning-run tripwire
  is: a program that records its start and exits 1, and the test reports a `FAIL` when one was
  started. **A step with no seam to stand in for it is not tested here and is a live check's**
  ([What no Windows case shows](#what-no-windows-case-shows)): `install.ps1`'s seam runs its
  `sshd_config` step alone, and `agentspace-tools.ps1`, `bootstrap.ps1`, `localswim.ps1` and
  `localswim` have none. `agentspace-boot.ps1` and `agentspace-patch-check.ps1` each have a seam,
  and neither is a live check's alone (pin P17). A test MUST
  NOT need an elevated shell, and MUST NOT run in one.
- **One outcome for a case, and the other shown to fail.** A case asserts one outcome and is shown to
  fail on the other by a planted copy of the script, named `planted-*`, with the rule changed; a
  planted copy is not committed. Against a script that does nothing no case passes. **A case that
  runs a script twice MUST NOT compare clock times across the runs**: each run's times are set
  relative to that run's own start. **A test MUST NOT print, log or format the values of an environment it captured** (AGENTS.md);
  it reports a mismatch by name, never by value.

**`test-agentspace-idle-check.ps1` runs `agentspace-idle-check.ps1`**, with its three seam
variables set, the facts file holding `boot`, `cpu_busy_ticks`, `ssh_connections`, `workers` and
`patch_running` as operator.md's Windows hosts gives them. D96 gives the Windows check the rules of the Linux one: D11's, D57's horizon rule and D78's.
The Linux twin's cases are `box/tests/test_agentspace_idle.py`'s ([The idle check's
test](#the-idle-checks-test)), plus the four parts of #0192 and D78's rule, which are built and
tested in v0.12 on both platforms.

**From E1.05-T01-S02 (#0431) D11's rule is retired on Windows too** (D153 F14; D156 T8): **WB1 and
WB2 are replaced** by the proof stop's cases in `test-agentspace-idle-check.ps1` (60 and 59
minutes, 20 seconds either side of the boundary; the proof file's time; a transcript line of any
origin, in a subagent's folder, and not in a file older than 65 minutes; this boot's start; a
projects path that is not a folder; and a session, an SSH connection and a worker no longer
holding the proof stop), **WB5, WB7 to WB10 and WB13 keep their meaning with the proof stop in
place of D11's rule**, "busy with CPU work" read as "a proof file stamped just now", and the
facts file holds `boot`, `ssh_connections`, `workers`, `patch_running`, `alive_file` and
`projects`, with no `cpu_busy_ticks`. **These cases run on a Windows laptop only**: their
harness uses Windows folders and programs (`where.exe`, `$env:SystemRoot`), and the Linux host's
runs of E1.05-T01-S02 parse and lint them and run the scripts under their seams, while the
Windows runner (D139 E1) runs the files and posts their counts.

| ID | What it shows | Spec section |
|---|---|---|
| WB1 | **D11's rule, with the configured limit.** With no session, no patch run, no horizon and CPU work under the threshold, and a settings file of the case's own that says `IDLE_MINUTES=60`, the check powers the host off when `last-active` is 60 minutes before the run's start, and not when it is 59: two runs of the case, one outcome each, each with its times set relative to its own start. **The power-off is the `poweroff` file in the state folder**, with the `Idle for` line, and no `shutdown` is started. The settings' defaults, with the settings file absent, are `IDLE_MINUTES=480` (D137; 60 until then) and `BUSY_CPU_SECONDS=6`, and the absent-file run MUST show their boundary: the check powers the host off when `last-active` is 480 minutes before the run's start and not when it is 479, and the same for a file with no `IDLE_MINUTES` and for one whose `IDLE_MINUTES` is empty, not digits or negative | [operator.md, Windows hosts](operator.md#windows-hosts); D11, D96, D137 |
| WB2 | **Each kind of activity keeps the host up past the configured limit (60 minutes in the case's own settings file) and records the time as the last activity**: an `sshd` session (`ssh_connections` 1), a Session Manager session counted by WB6's rule, a patch run under way (`patch_running` true; the check holds off while it runs, as D57 does on Linux), and CPU work at or over the threshold (`cpu_busy_ticks` at least 60,000,000, 6 seconds in 100-nanosecond units, past the counter the case puts in `busy`). Each is a case of its own, with its `Active:` line, Linux's byte for byte, and no `poweroff` file written | [operator.md, Windows hosts](operator.md#windows-hosts); D11, D57, D96 |
| WB3 | **The horizon rule.** With no session and no patch run and the run's start at or after the horizon plus the grace, the check powers the host off whatever its CPU is doing, printing the `Past lease horizon` line, Linux's byte for byte, with the horizon as `h:mm` and `am` or `pm` in the zone the case runs in. **The grace is read from the settings file**, and a value that is not 1 to 6 decimal digits is replaced by 15 with the `Invalid HORIZON_GRACE_MINUTES` warning on stderr. No seam makes the time's format fail, so the Linux line's `@<seconds>` form is not a case here | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |
| WB4 | **No power-off, each a case**: an `sshd` session, a Session Manager session counted by WB6's rule, or a patch run, each past the horizon; the clock inside the grace; and a horizon still in the future, whatever the CPU is doing | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |
| WB5 | **D11's rule alone** with no horizon file, and with an empty one, one of garbage, one that cannot be read and a folder at the horizon's path, for a host busy with CPU work and for a host that is idle: a bad horizon is ignored without a word, and a horizon in the future never stops D11's own idle power-off | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |
| WB6 | **D78's rule, in four cases.** A Session Manager worker counts as a session only while it is the peer of an established connection to `sshd` (the facts' `sshd_connection` true; on a host, at `[::1]:22`, as the spike saw it), or while it has a child process whose name is not `conhost.exe` (a person's Session Manager shell). One case for each: a worker with an `sshd` connection is counted and holds the host; a worker with a shell's child is counted; **a worker whose only child is `conhost.exe` is not counted**; and **a worker with neither is not counted, and a host past its horizon and grace is powered off at that check**. The probes are the facts file's | [operator.md, Windows hosts](operator.md#windows-hosts); D78, D59, D96 |
| WB7 | **#0192's first twin, a horizon with a CR.** A horizon file holding the digits then CR LF, and one holding the digits then a CR alone, each count as no horizon, ignored without a word, so D11's rule alone decides; the digits then LF, and the digits alone, are each a horizon. One outcome for each, past the horizon and its grace, and each fails on the other. This is Linux's reader rule, which the Windows check keeps, and the guard's command writes no CR (N8; architect, 2026-11-26, for v0.12-T02, pins P16 and P12) | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96; #0192 |
| WB8 | **#0192's second twin, 15 and 16 digits.** A horizon of 15 digits is used, and a horizon of 16 digits counts as no horizon and is ignored without a word, so D11's rule alone applies: one outcome each | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96; #0192 |
| WB9 | **#0192's third twin, the boundary.** With the horizon plus the grace 60 seconds after the run's start, the horizon's power-off does not happen and D11's rule decides; with it at the run's start second, which the check reads at or after, the host is powered off with the horizon's line, since at or after is the rule. The clock is the real one, so the nearer side is a minute from the boundary and not one second; each run sets its times relative to its own start, and the two compare nothing between them | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96; #0192 |
| WB10 | **#0192's fourth twin, the grace unset.** With no `HORIZON_GRACE_MINUTES` in the settings file (a file that sets the idle limits and not the grace) and with no settings file at all, the grace is 15: the host is powered off 15 minutes past the horizon and not before. The settings file the other cases build sets the grace, so this case builds none | [operator.md, Windows hosts](operator.md#windows-hosts); D56, D57, D96; #0192 |
| WB11 | **The check writes nothing to the horizon file and changes nothing but its own state files and the power-off**: the folder's listing and the horizon's bytes are the same before and after a run of each outcome above | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |
| WB12 | **With its seam set, the check starts no program, and its seam is set whole or not at all.** The tripwires first on `PATH`, `shutdown` among them, see no start in any case above. **A seam set in part**, each of the three variables left out in turn, makes the check write `agentspace-idle-check: <variables> are set together or not at all; nothing was done` on stderr, with the row's names, and exit 1, and **a facts file that is missing or not valid JSON** makes it write `agentspace-idle-check: <file> cannot be read as the test's facts; nothing was done` and exit 1; each changes nothing in the state folder | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB13 | **A state file last written before this boot's start counts as missing.** With the facts' `boot` after the files were written, a horizon file past its horizon and grace counts as no horizon (D11's rule alone), and a `last-active` from before the boot counts as none, so the last activity starts as this run's time. This is the readers' own counterpart of `/run` being cleared at boot, and it stays here beside the boot task's own removal of the state files, which WB28 shows through that task's seam (N4; architect, 2026-11-26, for v0.12-T02, pin P16, with WB13 kept in the idle check's file, and pin P17) | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |

**`test-agentspace-patch.ps1` runs `agentspace-patch.ps1`.** D96's rule is that a patch run MUST NOT
restart the host while a login session is open, and that a run that needs a restart restarts it only
before the host's first session after its start. **The Windows Update Agent's API is stood in through
the seam**: with `AGENTSPACE_PATCH_STATE` and `AGENTSPACE_PATCH_FACTS` set, the facts file holds
`boot`, `result` (`ok` or `failed`), `restart_needed`, `logins_since_boot` and `workers`, the script
calls no Windows Update API and starts no tools, and in place of `shutdown.exe /r` it writes
`restart` in the state folder, so a test never reaches Windows Update.

| ID | What it shows | Spec section |
|---|---|---|
| WB14 | **No restart needed, no restart.** With `result` `ok` and `restart_needed` false, the run writes `patched`, holding the time as Unix seconds, writes no `restart` file and no `patch-failed`, and exits 0 | [operator.md, Windows hosts](operator.md#windows-hosts); D46, D96 |
| WB15 | **A restart needed, and the host has had no login since its start: the run restarts it once.** With `restart_needed` true, `logins_since_boot` 0, `workers` 0 and no `last-patch-reboot`, the run writes `last-patch-reboot` with the time as Unix seconds and the `restart` file, writes no `patched`, and exits 0 | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB16 | **A restart needed with a Session Manager session open: no restart.** With `workers` 1 and no login since the start, the run writes no `restart` file, logs that the restart waits for the next boot, writes `patched` and exits 0 | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB17 | **A restart needed after a login since the start: no restart.** With `logins_since_boot` 1 and `workers` 0, which is the case of an `sshd` session open now as well as of one that has ended, the run writes no `restart` file, writes `patched` and exits 0. D96 restarts "only before the host's first session after its start", and operator.md's Windows hosts reads that as no accepted login in sshd's log since this boot's start (N9; architect, 2026-11-26, for v0.12-T02, pin P16) | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB18 | **No second restart within 15 minutes, which is what stops a restart loop.** With a restart needed, no login and no worker, a `last-patch-reboot` 14 minutes before the run's start gives no `restart` file and `patched`, and one 15 minutes before it gives the `restart` file: one outcome each (pin P16). **Windows' own automatic updates are switched off by the first boot, the bootstrap and the install** (D96's change for v0.12-T01), which no case here shows ([What no Windows case shows](#what-no-windows-case-shows)) | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB19 | **A failed update run, and the seam set whole.** With `result` `failed`, the run writes `patch-failed`, no `patched` and no `restart` file, even with a restart needed, and exits 1. **A seam set in part** makes it write `agentspace-patch: <variables> are set together or not at all; nothing was done` and exit 1, and **a facts file that is missing or not valid JSON** `agentspace-patch: <file> cannot be read as the test's facts; nothing was done` and exit 1, each changing nothing | [operator.md, Windows hosts](operator.md#windows-hosts); D46, D96 |

**`test-agentspace-install.ps1` runs `install.ps1`**, sync's installer, as the Linux twin runs
`install.sh`. **Its main case is the `sshd_config` edit, #0193's twin**: #0193 asks for the
`/etc/environment` edit's edges, and the Windows install has one edit of the same kind, the lines of
`sshd_config.agentspace` put into the host's `sshd_config`, with `sshd -t` checked before a restart.
**It runs with `AGENTSPACE_INSTALL_ONLY` set to `sshd-config`, `AGENTSPACE_SSHD_CONFIG` and
`AGENTSPACE_SSHD_TEST_PROGRAM`** (architect, 2026-11-26, for v0.12-T02, pin P18), so the install
runs its `sshd_config` step alone, with the CA file `agentspace_ca.pub` beside the seeded
`sshd_config`. **`sshd -t` is stood in**: the program `AGENTSPACE_SSHD_TEST_PROGRAM` names is given
the temporary file's full path as its one argument and exits as the case says, and `sshd` itself is
never started. **`sshd -T`'s probe is stood in by the same program** (architect, 2026-11-26, for
v0.12-T02, pin P17): given the one argument `-T`, it prints what the case says, and the install
reads the `PerSourcePenalties` keyword from that output. The program records each start's argument,
and **a case's `sshd -t` is a start given a file's path**, never the probe's `-T`. **In place of
restarting sshd, and of the `sshd -T` check that follows, the install writes `sshd-restarted`
beside the file.**

| ID | What it shows | Spec section |
|---|---|---|
| WB20 | **The first install into Server 2025's stock `sshd_config`.** The case seeds a copy of the stock file's shape, with CRLF line ends, its default `AllowGroups` line allowing only administrators and openssh users, and the `Match Group administrators` block at its end. After the install the agentspace lines are at the top of the file, each ending in CR LF, and every stock line follows, byte for byte and in its order (the `AllowGroups` line among them: `agent` stays in Administrators, which D95 requires), so the file's line ends are CRLF throughout; the stand-in `sshd -t` was run once, on the temporary file the install would put in place; `sshd-restarted` was written once, after it; and the install printed `Installed: sshd_config holds the agentspace lines (added)` | [operator.md, Windows hosts](operator.md#windows-hosts); D95, D96; #0193 |
| WB21 | **The lines take effect.** The written file holds each line of `sshd_config.agentspace` that operator.md's Windows hosts lists: the CA's public key file (`TrustedUserCAKeys`), no password login, `ClientAliveInterval 15` and `ClientAliveCountMax 5`. **For each keyword the first value sshd obtains is agentspace's**: the case reads the written file as sshd does, taking the first uncommented line of a keyword outside any `Match` block, and a keyword set uncommented in the seeded file, before the place the lines went, still gives agentspace's value. A line inside the `Match Group administrators` block does not count. **The case asserts the effect as well as the placement**, the agentspace lines first in the file, as operator.md's Windows hosts places them (N5; architect, 2026-11-26, for v0.12-T02, pin P16) | [operator.md, Windows hosts](operator.md#windows-hosts); D7, D95, D96; #0193 |
| WB22 | **Nothing Linux's, and the exemption line both ways.** The host's OpenSSH, 9.5p2, has no `PerSourcePenalties` ([docs/runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md), Question 8): `sshd_config.agentspace`'s lines, which the written file holds byte for byte, hold neither `PerSourcePenalties` nor `PerSourcePenaltyExemptList`, and no Linux line (`PermitRootLogin`, Linux's drop-in path). **The `PerSourcePenaltyExemptList` line, one outcome each** (architect, 2026-11-26, for v0.12-T02, pin P17): with the stand-in's `-T` output holding a `persourcepenaltyexemptlist` line, the written file holds `PerSourcePenaltyExemptList 127.0.0.1,::1`, ending in CR LF, as the last line before `# agentspace end`, and the install prints `Installed: login grace time 30 seconds; 127.0.0.1 and ::1 exempt from sshd penalties`; with that output holding no such line, as 9.5p2's, the file holds no `PerSourcePenaltyExemptList` line and the install prints `Installed: login grace time 30 seconds; this sshd has no PerSourcePenalties`. Each fails on the other | [operator.md, Windows hosts](operator.md#windows-hosts); D7, D96 |
| WB23 | **A second install changes nothing.** The file has the same bytes as after the first, it is not written again, the stand-in `sshd -t` is not run, no second `sshd-restarted` is written, and the install prints `Installed: sshd_config holds the agentspace lines (already there)` | [operator.md, Windows hosts](operator.md#windows-hosts); D96; #0193 |
| WB24 | **`sshd -t` rejects the new file.** The stand-in exits 1: the temporary file is removed, `sshd_config` is left byte for byte as it was, the old CA file is put back, no `sshd-restarted` is written, and the install exits 1 with `install.ps1: sshd -t rejected the new sshd_config; the old files were kept and sshd was not restarted` on stderr, as `install.sh` does for Linux | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB25 | **The CA's public key is replaced, never appended to**, so a new CA drops the old one (D17): the CA file beside the seeded `sshd_config` holds the new key's bytes alone, whether the lines were added or already there | [operator.md, Windows hosts](operator.md#windows-hosts); D7, D17, D96 |
| WB26 | **Every block of agentspace lines is replaced, and a broken one refused.** A block of agentspace lines in the middle of the file, from a `# agentspace begin:` line to the next `# agentspace end`, is removed and the lines put at the top once; an end line with no begin line before it is an ordinary line, and is kept; and **a begin line with no end line after it fails the install** with `install.ps1: line <n> of <file> starts agentspace's lines with no end line after it; the file is left as it was, so fix it by hand and run agentspace-operator sync again` on stderr, `<n>` the begin line's number from 1, exit 1, the file byte for byte as it was, and no `sshd -t` and no `sshd-restarted` | [operator.md, Windows hosts](operator.md#windows-hosts); D96; #0193 |
| WB27 | **The install's seam is set whole or not at all.** Each of its three variables left out in turn makes it write `install: <variables> are set together or not at all; nothing was done` on stderr, with the row's names, and exit 1, the seeded files unchanged and no `sshd-restarted` written. **The install's other steps, the scripts and the scheduled tasks put in place among them, have no seam**, so they are a live check's ([What no Windows case shows](#what-no-windows-case-shows)) | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |
| WB34 | **The CA's key on one line is accepted** (E1.10-T01-S01, #0487; D181 H2). With the staged `agentspace_ca.pub` one `ssh-ed25519 <base64>` line and one LF, a throwaway key's, the install runs as WB20 shows, prints no `install.ps1:` line, and the CA file beside `sshd_config` holds exactly those bytes. `C:\Windows\System32\OpenSSH\ssh-keygen.exe` reads the staged file, and nothing else, under the seam | [operator.md, Windows hosts](operator.md#windows-hosts); D181 |
| WB35 | **Every other CA file is refused, one case each.** Two key lines, two key lines with a blank line between them, a second line that is no key, a blank line after the key, CR LF line endings, no line feed, a comment after the key, a blank line before the key, a word that is not base64, plain text, a base64 word that is no key (so only `ssh-keygen -l` refuses it), an ecdsa key, an rsa key, and an rsa key's base64 named `ssh-ed25519` (so only `ssh-keygen -l` refuses it): each exits 1 with `install.ps1: agentspace_ca.pub is not one ssh-ed25519 key on one line; run agentspace-operator sync, which sends the CA's key alone` on stderr and nothing on stdout, never shows the file's content, runs no `sshd -t`, writes no `sshd-restarted`, and leaves `sshd_config` and the old CA file byte for byte as they were | [operator.md, Windows hosts](operator.md#windows-hosts); D181 |
| WB36 | **A missing CA file and an empty one keep their own message**: `install.ps1: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it`, exit 1, the same nothing-written result as WB35's | [operator.md, Windows hosts](operator.md#windows-hosts); D181 |

**`test-agentspace-boot.ps1` runs `agentspace-boot.ps1`**, the task that runs at every boot
(architect, 2026-11-26, for v0.12-T02, pin P17). **It runs with `AGENTSPACE_IDLE_STATE` and
`AGENTSPACE_PATCH_STATE` set, two folders of the test's home**, so the script removes the idle
check's state files from the first and the patch run's markers from the second, and in place of
growing `C:` and starting the patch task writes `partition-grown` and `patch-started` in the second,
touching nothing outside the two folders.

| ID | What it shows | Spec section |
|---|---|---|
| WB28 | **The boot task removes this boot's state files and keeps the rest.** With `lease-horizon`, `last-active` and `busy` seeded in the idle state folder, and `patched`, `patch-failed` and `last-patch-reboot` in the patch state folder, the run removes the first five, keeps `last-patch-reboot` byte for byte, writes `partition-grown` then `patch-started`, each one line, the time as Unix seconds, and LF, and exits 0. **With none of the five present**, the run is the same and no error: it exits 0 and writes both markers. Each folder's listing after the run holds nothing the case did not seed but those markers and `boot.log`. **A file the case plants beside the two state folders, in their parent, is left byte for byte and nothing else appears there**, which shows the script touches nothing outside its two state folders under the seam (architect, 2026-11-26, for v0.12-T02, pin P18) | [operator.md, Windows hosts](operator.md#windows-hosts); D57, D96 |
| WB29 | **The boot task's seam is set whole or not at all, and it starts no program.** Each of its two variables left out in turn makes it write `agentspace-boot: <variables> are set together or not at all; nothing was done` on stderr, with the row's names, and exit 1, every seeded file left as it was and no marker written. The tripwires first on `PATH`, `schtasks` among them, see no start in WB28 or here | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |

**`test-agentspace-patch-check.ps1` runs `agentspace-patch-check.ps1`**, the check `up`'s patch check
and `sync`'s patch wait send through Run Command (architect, 2026-11-26, for v0.12-T02, pin P17).
**It runs with `AGENTSPACE_PATCH_STATE` and `AGENTSPACE_PATCH_FACTS` set**, the facts file holding
`boot`, `task_state`, `task_last_run` and `task_last_result` as operator.md's Windows hosts gives
them, so the check reads no real task. **Its answer is its stdout, one word**, and a case compares
the word, trimmed of one line end.

| ID | What it shows | Spec section |
|---|---|---|
| WB30 | **`patched`.** With `patched` written after the facts' `boot`, the answer is `patched`, whatever `task_state` is; with `patched` written before `boot`, and the task `ready`, it is `pending`: one outcome each | [operator.md, Windows hosts](operator.md#windows-hosts); D61, D96 |
| WB31 | **`failed`, two ways.** With the task neither `running` nor `queued`, the answer is `failed` when `patch-failed` was written after `boot`, and when `task_last_run` is after `boot` with `task_last_result` not 0; with `patch-failed` written before `boot` and `task_last_run` before `boot`, it is not `failed`. **A task `running` or `queued` with `patch-failed` written this boot answers `pending`**: each fails on the other | [operator.md, Windows hosts](operator.md#windows-hosts); D61, D96 |
| WB32 | **`pending` and `unknown`.** With no marker this boot, a task `ready` answers `pending`, and a task `disabled` or `missing` answers `unknown`: one outcome each | [operator.md, Windows hosts](operator.md#windows-hosts); D61, D96 |
| WB33 | **The patch check's seam is set whole or not at all, it changes nothing, and it starts no program.** Each of its two variables left out in turn makes it write `agentspace-patch-check: <variables> are set together or not at all; nothing was done` on stderr and exit 1, and **a facts file that is missing or not valid JSON** `agentspace-patch-check: <file> cannot be read as the test's facts; nothing was done` and exit 1. The state folder's listing and each file's bytes are the same after every run of WB30 to WB33, and the tripwires see no start | [operator.md, Windows hosts](operator.md#windows-hosts); D96 |

#### The operator's Windows cases

**Every case runs the operator against the stand-ins, in a throwaway home, as [the Linux part's
do](#v012s-planned-cases-for-the-shared-and-linux-parts)**: an `aws`, an `ssh`, an `scp` and a `go`
that record their arguments, a `hosts.json`, a project list and a lease state file that the case
seeds, and a throwaway CA. **A case asserts on the variables and the arguments it names**, and never
prints or compares a captured environment (AGENTS.md); a case that runs the operator twice MUST NOT
compare clock times across the runs. **The stand-in `aws` answers what the Windows steps ask for**:
the image parameter's value, a `describe-instances` and a `describe-stacks`, and an `ssm
send-command` with the output of a PowerShell document, where a Linux host's is a shell's. **No
stand-in is a Windows host**: a case reads the arguments the operator passes and the files it
writes, and never what a host does with them.

**The 8,191-character rule and the stand-in's room are two things.** The rule is the operator's: a remote
command alone is at most 8,191 characters ([operator.md, The remote command on
Windows](operator.md#the-remote-command-on-windows)). The room is the harness's: the stand-in `ssh` is a `.cmd`
file, so cmd.exe reads one line that holds the remote command, the stand-in's path under `TEMP` and the other
arguments, and it refuses that line over 8,191 characters. On the laptop the stand-in added 242 to 281
characters on 2026-12-26, since a command of 7,950 was refused and one of 7,910 was not (#0556); its line is now 58
shorter. **A real `ssh.exe` has no such line around it.** A remote command
that keeps the rule and passes the room fails its case, which then says that cmd.exe refused the stand-in's
line, and the room has a result of its own in W32. The stand-in is then made shorter, or `TEMP`; the rule
is not changed for it.

**The seam's seven rows, as `windows/amd64` fills them, and what shows each** ([The platform
seam](operator.md#the-platform-seam); [Windows hosts](operator.md#windows-hosts) fills the column):

| Seam row | Shown by a case | Not shown by a case |
|---|---|---|
| The image parameter: Amazon's Windows Server 2025 Full Base parameter, read once at the stack's creation | W23 | The image the parameter names, and an instance made from it: live (E0.12-T05-S02) |
| A new stack's instance type: `m8a.xlarge`, `m`'s type in the platform's map (D94, D101), with the root volume's 64 GiB (D97, D206 E1) asked for as operator.md's Windows hosts says | W23 | The type starting the image, and the volume's size on the instance: live (E0.12-T05-S02) |
| The first-boot user data: the template's Windows branch, which `HostOs=windows` picks (pin P15) | None: the operator passes its parameters (W23) and never the user data's text | The branch running at the first boot, making OpenSSH Server ready and making `agent` (D95): the template's test and change set by its story, E0.12-T03-S03, and live, E0.12-T05-S02 |
| The bootstrap, under Windows PowerShell 5.1, sent by `scp` and run with `-File` | W24 | The bootstrap running: live (E0.12-T05-S02) |
| The sync: `box\windows` sent over the operator's alias, its installer run under Windows PowerShell 5.1 with `-File`, which puts PowerShell 7 in place and goes on under it, the patch wait, `CLAUDE.md`'s copy, the localswim CLI built for `windows/amd64`, the push | W25, W31 | The installer's effects on a host: WB20 to WB27 for what a laptop can show, live for the rest |
| The Session Manager document: the PowerShell one, for `up`'s patch check, `sync`'s patch wait and the guard's horizon | W26, W28 | The document running on a host, and its output as the real AWS CLI gives it: live (E0.12-T05-S02) |
| The login user: `agent`, from the platform and never stored | W29 | A certificate login as `agent` with a full token: the spike showed it ([docs/runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md)), and the live check shows it again |

**The cases.** Each is the Linux part's case of the same kind for `windows/amd64`, and a rule that a
Linux case states is not restated here.

| ID | What it shows | Spec section |
|---|---|---|
| W20 | **A command acts on its platform's host, and on no other, for `windows/amd64`.** With `hosts.json` holding one project's records for `linux/arm64`, `linux/amd64` and `windows/amd64`, seeded in an order that is not by project then platform (pin P46 of the Linux part), `up`, `down`, `status`, `grow -GiB 4`, `sync`, `bootstrap`, `deploy` and `provision` given `-Host <project> -Platform windows/amd64` make every AWS, ssh and scp call with the Windows record's values only: stack `agentspace-windows-amd64-host-<project>`, its instance ID, alias `agentspace-host.<project>.windows-amd64`, push stamp `hosts\<project>.windows-amd64\localswim-pushed.json` and its folder. **No call carries another record's stack, instance ID or alias**, and the other two records' bytes and stamps are left as they were. `-Platform " Windows/AMD64 "`, `windows/x86_64` and `WINDOWS/X86-64` each act as `windows/amd64` (W2's forms, for the Windows platform) | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [How the operator reaches a host](operator.md#how-the-operator-reaches-a-host); D91 |
| W21 | **A Windows host exists only for a project that approves the platform.** With only the project's arm64 record, every command but `provision` given `-Host <project> -Platform windows/amd64` fails before any program or AWS call with the no-record message naming the host `<project>.windows-amd64` (W7's text). `provision -Host <project> -Platform windows/amd64` appends the Windows record, with `platform` `windows/amd64`, **only for an entry that approves it**: a project approved on `linux/amd64` alone is refused with operator.md's message naming the project and the platform, every other record is left byte for byte as it was, and a project with no entry is refused with the project list's message | [operator.md, provision](operator.md#provision), [Which host a command acts on](operator.md#which-host-a-command-acts-on); [state.md, The project list](state.md#the-project-list); D54, D91 |
| W22 | **`status` prints the platform of a Windows host.** `status -Host <project> -Platform windows/amd64` prints its `Platform  windows/amd64` line first, and `status -All` over the three records prints it for the Windows host and the `linux/amd64` one and for no `linux/arm64` host, each `Host` line naming `<project>.windows-amd64`, and each `Leases    <n> live` the count of that project's leases **on that platform** alone. The file's order is kept (W12's rule, with a Windows record among them) | [operator.md, status -All](operator.md#status--all); D60, D91 |
| W23 | **`deploy` passes the Windows image and type at creation alone.** For a stack that does not exist, the platform's public parameter is read once with `ssm get-parameter` (the name operator.md's Windows hosts gives, which is Amazon's public one), then `cloudformation deploy` is passed the stack `agentspace-windows-amd64-host-<project>`, `HostName` that stack, `ImageId=<image>` with the stand-in's value, then `RootVolumeGiB=64` (30 before E1.15-T01-S03, #0546) and `HostOs=windows`, each one argument, and `InstanceType=m8a.xlarge` last without `-InstanceType` (the given type with it), as operator.md's platform seam gives them (N10; architect, 2026-11-26, for v0.12-T02, pin P16: W9's rule and pin P41's, applied to this platform). **For a stack that exists: no `ssm get-parameter`, no `ImageId`, `RootVolumeGiB` or `HostOs`, and every parameter's previous value.** **A `stack-parameters.json` naming `HostOs`** fails `deploy` with step 2's message naming the member, for the legacy record of the box and for a new host. No line the operator prints holds the stand-in's image ID. the box's stack's (from v1.0-T04, as the legacy record's) and every Linux host's `deploy` pass no `HostOs`, and are as W9 says | [operator.md, deploy](operator.md#deploy), [The platform seam](operator.md#the-platform-seam); D44, D94, D97 |
| W24 | **`bootstrap` sends the script and runs it under Windows PowerShell 5.1.** It prints `Running the toolchain bootstrap on the instance...`; the stand-in `scp` copies `bootstrap.ps1` from the command's own folder to `<alias>:.agentspace-bootstrap.ps1` over the alias `agentspace-host.<project>.windows-amd64`; then the stand-in `ssh` gets one remote command in the form `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand <b64>`, **at most 8,191 characters and holding no line of the script** (cmd.exe's limit: a long script goes by `scp` and `-File`, never in the command), whose decoded script runs `.agentspace-bootstrap.ps1` with `-File`. The two settings that every script starts with, which `bootstrap.ps1` sets too, are taken off its first two lines before that look, and nowhere else. No ssh argument names `bash`, and its stdin is empty and closed. The login is `agent` (W29). A failed copy, or a non-zero exit of the ssh, fails with `agentspace: The toolchain bootstrap failed on the instance.`, as on Linux; otherwise it prints `Bootstrapped: <id>` | [operator.md, bootstrap](operator.md#bootstrap), [Windows hosts](operator.md#windows-hosts); D96 |
| W25 | **`sync` builds the localswim CLI for `windows/amd64` and sends `box\windows`.** With the `go` stand-in and `C:\Projects\localswim` present (SKIPPED, naming the folder, when it is absent, as W10), `sync -Host <project> -Platform windows/amd64` prints `Building the localswim CLI for windows/amd64...`, runs `go build -trimpath -o <out> ./cmd/localswim` with `GOOS=windows`, `GOARCH=amd64` and `CGO_ENABLED=0` seen by the stand-in, `<out>` `localswim-windows-amd64.exe`, in the command's own folder. **It sends the files of `box\windows` to `<alias>:.agentspace-system` and the CA's public key to `<alias>:.agentspace-system/agentspace_ca.pub` by `scp`, never `box\windows\tests\`: the staging copy holds exactly the files of `box\windows` without `tests\` and no `tests` entry**, a plant that carries `tests\` failing it (the architect, 2026-11-27, for v0.12-T04, pin P15; [operator.md, sync on a Windows host](operator.md#sync-on-a-windows-host)). **It runs `install.ps1` under Windows PowerShell 5.1 with `-File`, in a remote command of the encoded form, at most 8,191 characters**; it waits for the patch with the PowerShell document (W26); it copies `CLAUDE.md` to `<alias>:.claude/CLAUDE.md` and the CLI to `<alias>:.agentspace-localswim.exe`; then the push, its ssh and scp calls being operator.md's nine rows, in their order. **A `sync -All` over a Linux host and a Windows host builds once for each platform present (W12's rule), sends each host the files of its own platform (`box\windows` to the Windows host, `box\system` to the Linux one, never the other's) and copies each host the build of its own**. **From E1.15-T02-S04 (#0556):** step 3 prints `Copying box/windows to the instance...` once for a Windows host, never `box/system`, and each host of a `sync -All` has its own folder named under its `Host` line; a row 4 whose install fails passes the install's own lines on as they are, and one whose own script meets an error says `Starting the install failed: <reason>` on one line, never CLIXML, each then ending with the install's failure; a progress record in any step leaves no CLIXML, each step's script turning progress off and trapping its errors; and a row 1 that fails passes the step's line on, ends with the removal's failure and copies nothing ([that story's section](#e115-t02-s04s-cases-and-plants)) | [operator.md, sync](operator.md#sync), [Windows hosts](operator.md#windows-hosts); D94, D96, D206 |
| W26 | **`up`'s patch check and `sync`'s patch wait use the PowerShell document.** Every `ssm send-command` for a Windows host names `AWS-RunPowerShellScript` and passes `--parameters` as one argument that parses as JSON, `{"commands":["<command>"]}`, its array holding one string, the command `& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:\ProgramData\agentspace\agentspace-patch-check.ps1`, which names PowerShell 7 by its full path and never `pwsh` by name (architect, 2026-11-26, for v0.12-T02, pins P17 and P18), never the shorthand `commands=` and never `AWS-RunShellScript`, and every one for a Linux host names the shell document and never the PowerShell one (W14's rule across the platforms). The patch question's answers (`patched`, `failed`, `pending`, `unknown`, and an empty answer read as ready), the wait and its 30-minute deadline are the shared ones; the phase message is `Patching Windows (Windows Update, restart if an update needs one)...`, and the deadline's and a failed run's messages name `cat C:/ProgramData/agentspace/patch.log`. `up`'s start-and-wait step is shared | [operator.md, up](operator.md#up), [sync](operator.md#sync), [The platform seam](operator.md#the-platform-seam); D61, D96 |
| W27 | **`grow` on a Windows host.** `grow -GiB <n>` for the Windows host makes the same AWS calls as for a Linux one, with the host's own volume, and its online step is a remote command of the encoded form run through the alias (the `C:` partition and its filesystem grown the Windows way, never `growpart` or `resize2fs`), at most 8,191 characters. The refusals (`-GiB 0`, a negative value) are the shared ones. The root volume starts at 64 GiB (D97, D206 E1; 30 before E1.15-T01-S03, #0546) | [operator.md, grow](operator.md#grow), [Windows hosts](operator.md#windows-hosts); D61, D97 |
| W28 | **The guard explains and sends a Windows host as it does every host, with its own document.** A running `windows/amd64` host is explained by its project's live leases on `windows/amd64` alone (W13), and **the horizon the guard sends it is computed from those leases alone**, by `ssm send-command` with `AWS-RunPowerShellScript`, the comment `agentspace guard: lease horizon` and a command that **builds the path `C:\ProgramData\agentspace\lease-horizon` exactly once its parts are put together, every path it builds to `lease-horizon` being in that folder** ([operator.md, The horizon on a Windows host](operator.md#the-horizon-on-a-windows-host): the file moved in step 3, in the folder of step 1), that names `[IO.File]::WriteAllText` and that holds the horizon's digits as one word; **the case finds the path by parsing the command as PowerShell and folding each value from its parts, and never by running it** (S02's `c134838`, "W28 checks the horizon file's whole path, not two words", #0262), **passed as one `--parameters` argument that parses as JSON, `{"commands":["<command>"]}`, its array holding that one string, never the shorthand `commands=`** (architect, 2026-11-26, for v0.12-T02, pin P17): the case reads the command from the parsed JSON, so its brackets, commas and quotes are seen whole; the horizon is the later of the project's horizon and the launch time as D57 gives it. **The bytes the command writes, the digits then one LF or the digits alone and never a CR, are the crate test's** (`agentspace-windows`, E0.12-T03-S06; pin P12), **and the JSON the guard builds is `agentspace-guard`'s crate test's too** (E0.12-T03; pin P17). In one pass the Linux hosts get the shell document and the same rule, and the pass visits the hosts, and `describe-instances`' filter names their IDs, in the file's order (W14). The Windows host's log lines name `host=<project>.windows-amd64` (W14) | [operator.md, guard](operator.md#guard), [Windows hosts](operator.md#windows-hosts); D56, D57, D91, D96 |
| W29 | **The login is `agent`, and the operator signs as the Windows host.** The alias file holds `agentspace-host.<project>.windows-amd64` with `User agent`, **the operator's certificate**, read with `ssh-keygen -L`, **names the principal `agent` and the key ID `operator-<project>.windows-amd64`**, and the arm64 and `linux/amd64` hosts' principal stays `ubuntu` with their key IDs as W20 gives them. **The user is never stored** in the registry or the alias: with the same record, a changed platform member changes the user (D95; pin P17 of the Linux part) | [operator.md, How the operator reaches a host](operator.md#how-the-operator-reaches-a-host), [The platform seam](operator.md#the-platform-seam); D47, D95 |
| W30 | **The ProxyCommand reaches a Windows host by the lease's project and platform.** A `ready` lease of a project on `windows/amd64` reaches the Windows record's instance, whatever the project's other records are, with the tunnel `AWS-StartSSHSession` on port 22, **the same document as on every platform**. A lease on `windows/amd64` with no `ready` Windows record is refused and never sent to the box, as W16's refusal is. `agentspace-host.<project>.windows-amd64` reaches the record whatever its state, and `windows-arm64` and a name in capitals fail as W17's do. The writes a connection makes are that host's (W18) | [operator.md, The ProxyCommand](operator.md#the-proxycommand), [From the ProxyCommand](operator.md#from-the-proxycommand); D49, D91 |
| W31 | **The token push to a Windows host.** The stand-in `ssh` receives the token on its stdin and nowhere else (no argument, environment variable or file it could read it from), the remote step is a remote command of the encoded form run under the alias as `agent`, at most 8,191 characters, and the push is due or not by the host's own stamp at `hosts\<project>.windows-amd64\localswim-pushed.json`, which it writes. **The zone sent is a Windows zone ID, never converted to an IANA name** (D96: the laptop's own, set with `Set-TimeZone`), where a Linux host is sent an IANA name; it travels inside the encoded script, never on the command line. The case sets it with `AGENTSPACE_TIMEZONE`, whose value takes the laptop's zone's place when set and not empty, as for Linux (N11; architect, 2026-11-26, for v0.12-T02, pin P16): `Mountain Standard Time` and `Pacific Standard Time (Mexico)` are each sent as they are, and the stamp covers the ID as sent; a value that does not match `^[A-Za-z][A-Za-z0-9 .+()-]{0,62}[A-Za-z0-9)]\z`, case-sensitively, `America/Denver` among them, is the empty zone, which is not sent. The profile's file permissions on the host (readable by `agent` and Administrators alone) are a live check's | [operator.md, The token push](operator.md#the-token-push), [The time zone](operator.md#the-time-zone), [Secrecy](operator.md#secrecy); D30, D32, D96 |
| W32 | **No Windows step is too long or too open.** In `bootstrap`, `sync`, `up`, `grow` and the push, **every remote command the stand-in `ssh` sees for a Windows host is of the encoded form, at most 8,191 characters, its `<b64>` holding no `=` and decoding to UTF-16LE to a script that starts by turning progress off, stopping at an error and trapping it (#0556), and none holds the text of a `box/windows` file**; no command line, environment or file a stand-in can read holds the token; and no case's output holds the stand-in's image ID. **The Session Manager tunnel reaches `sshd` from `::1`, not `127.0.0.1`** (the spike's Question 8), which no stand-in can show, so no case seeds or asserts `127.0.0.1` as a Windows host's source: an address that matters in a case is `::1` | [operator.md, Windows hosts](operator.md#windows-hosts), [Secrecy](operator.md#secrecy); D95, D96 |

#### The files of the Windows cases, as written

**The files** (N6; the architect, 2026-11-26, for v0.12-T02, pin P16; **written** by E0.12-T03-S07, #0260,
and E0.12-T04-S02, #0262; **read from the two branches' files**). Each `test-unmet-*` file is for a MUST that
v0.12 adds, and the installed v0.11 programs, which are the suite's defaults until the release's
install, do not meet it. **The operator's files are new, not additions to the Linux part's**, so that
W19's counts, taken from `main`'s files, stay what each file had.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-windows-hosts.ps1` | W20 to W22 and W29 | [operator.md, Which host a command acts on](operator.md#which-host-a-command-acts-on), [The platform seam](operator.md#the-platform-seam) | #0253 (E0.12-T02-S04), written by #0262 (E0.12-T04-S02) |
| `conformance/operator/test-unmet-windows-deploy-sync.ps1` | W23 to W27 | [operator.md, deploy](operator.md#deploy), [bootstrap](operator.md#bootstrap), [sync](operator.md#sync), [up](operator.md#up), [grow](operator.md#grow) | #0253; W25's parts of #0556 |
| `conformance/operator/test-unmet-windows-guard.ps1` | W28 | [operator.md, guard](operator.md#guard) | #0253 |
| `conformance/operator/test-unmet-windows-proxy.ps1` | W30 to W32 | [operator.md, The ProxyCommand](operator.md#the-proxycommand), [The token push](operator.md#the-token-push) | #0253 |
| `conformance/operator/windows-common.ps1` | **No case: the common file of the four above, prefix `Wn`, in place of the planned `host-windows-common.ps1`** (the architect, 2026-11-26, for v0.12-T04, pin P11): the seeding of a `windows/amd64` record, a lease and the project list, the stand-in `aws`'s Windows answers (the image parameter, a PowerShell document's output), stand-in `ssh`, `scp` and `go` that see more, the `ssh`'s answer as a PowerShell writes to a pipe (#0556), and the checks of the encoded remote command, its script's first lines and the `--parameters` JSON. It is loaded after `host-commands-common.ps1`, which is not changed ([The shared mask](#the-shared-mask)) | [operator.md, The test seam](operator.md#the-test-seam) | #0262 |
| `box/windows/tests/test-agentspace-idle-check.ps1` | **WB1 to WB13 are split between this file and the next, by the files' own headers, and neither labels its results with a `WB` ID**: this one holds D11's rule, the sessions (D78's worker rules, `conhost.exe` passed over), the settings file, the state files and the seam's refusals | [operator.md, Windows hosts](operator.md#windows-hosts) | #0253, written by #0260 (E0.12-T03-S07) |
| `box/windows/tests/test-agentspace-touch.ps1` | **`agentspace-touch.ps1`'s two forms** (E1.05-T01-S02): the stamp, the exit codes 0, 3, 17, 255 and 127, stdout holding only the command's, the 1-second loop and its control, an interval that is not 1 to 6 digits or is 0 taken as 300, a proof file that cannot be stamped warning once, and the usage errors | [operator.md, The proof of life](operator.md#the-proof-of-life) | #0431 |
| `box/windows/tests/test-agentspace-dcv.ps1` | **`agentspace-dcv.ps1`'s four forms** (E1.15-T01-S06), each case asserting the exit code and the last line whole: the check's passes and each of its failures, by the listeners, the license, the session and each setting, and that it changes nothing by content and by write time; the install's exact order and arguments, a failed download, another hash, each exit code of msiexec, two installs at once and one that a dead install left running; the start's wait for Tailscale's address, a host that has not joined, one bad answer of `dcv.exe` or `tailscale.exe`, and a server restarted only for changed addresses or, with nobody connected, for a driver newer than it; a server that hangs, ended when it does not stop in time and never when it does; a server on another address, stopped for good; the stop, with a server that Windows starts again; an install that ends half way, whose settings leave the next start on loopback alone; a DCV with no service, removed and installed again; the arguments; the seam; and, from the text, the pin against operator.md's table, the sums of the limits, and that nothing outside the functions the seam replaces touches Windows. **Every program is a stand-in, and every function that touches Windows is the test's own**, so no DCV, Tailscale, service, registry setting, task, firewall rule or msiexec of the laptop's is reached. **Run with no `-Only`, the file runs its cases in six processes side by side**, each in its own throwaway home | [operator.md, The desktop's viewer (DCV)](operator.md#the-desktops-viewer-dcv) | #0549 |
| `box/windows/tests/test-agentspace-desktop.ps1` | **`agentspace-desktop.ps1`, its worker as a real child process** (E1.15-T01-S05): bytes, exit codes 0, 7, 127, 1 and 2, folder, environment, arguments, a lost client, a lost ssh connection against a pipe that its reader closed, the stamps, and no message box from a file that is no program. The task and the desktop are a live check's | [operator.md, The signed-in desktop](operator.md#the-signed-in-desktop) | #0548 |
| `box/windows/tests/test-agentspace-desktop-setup.ps1` | **`agentspace-desktop-setup.ps1` over a stand-in for every function that touches the machine** (E1.15-T01-S05): the password once and printed nowhere, each setting, the restart, Amazon's wallpaper, a device list that cannot be read, the screen's rules, and the account guard read from the parse tree before the script runs without its seam | [operator.md, The signed-in desktop](operator.md#the-signed-in-desktop) | #0548 |
| `box/windows/tests/test-agentspace-tailscale.ps1` | **`agentspace-tailscale.ps1` over a stand-in for every function that touches the machine or runs Tailscale** (E1.15-T01-S10): each exit code of its four forms, the installer's hash, a restart still to come, a host joined without the tag or with another beside it, which `-Join` logs out at its end too, the link once on stdout and in no file, `-Address`'s bytes, the names that are refused, DCV stopped before Tailscale is touched, a first install included, and started after, by the order of the calls, Tailscale's own updates turned off, after every join too, and the account guard read from the parse tree before the script runs without its seam. The laptop has a Tailscale of its own, so **a case MUST NOT call, start, configure or read it**, and a program's path outside the real functions fails one. The real functions are a live check's, which has not been made yet | [operator.md, The desktop's private route](operator.md#the-desktops-private-route) | #0560 |
| `box/windows/tests/test-agentspace-idle-horizon.ps1` | **The horizon's rules and #0192's four cases with their Windows twins** (WB7 to WB10 among the cases of WB1 to WB13): the CR, the 16 digits, the boundary and the grace unset | [operator.md, Windows hosts](operator.md#windows-hosts) | #0253, written by #0260; credits #0192 |
| `box/windows/tests/test-agentspace-patch.ps1` | WB14 to WB19, the restart rule and a failed run's marker | [operator.md, Windows hosts](operator.md#windows-hosts) | #0253, written by #0260 |
| `box/windows/tests/test-agentspace-install.ps1` | WB20 to WB27, the `sshd_config` edit with `sshd -t` before a restart, #0193's Windows twin, and WB34 to WB36, the CA check (#0487) | [operator.md, Windows hosts](operator.md#windows-hosts) | #0253, written by #0260; credits #0193 |
| `box/windows/tests/test-agentspace-boot.ps1` and `test-agentspace-patch-check.ps1` (the architect, 2026-11-26, for v0.12-T02, pin P17) | WB28 and WB29, and WB30 to WB33 | [operator.md, Windows hosts](operator.md#windows-hosts) | #0253, written by #0260 |
| `box/windows/tests/test-agentspace-gpu.ps1` | **`agentspace-gpu.ps1`'s two forms** (E1.15-T01-S04), each case asserting the exit code and the last line whole: the check's passes and each of its failures, and that it changes nothing; the install with nothing to do, short of room, with a failed download, another hash, a bad package and each exit code of the setup; one bad answer of `nvidia-smi` before a working one; the restart still to come, in both forms, and a marker that cannot be written; an install still running, in both forms, by its lock and by a program in `gpu-work`; two installs at once; a `gpu-work` left behind or held; a program the setup leaves running; the arguments; the seam; and, from the text, the pin against operator.md's table. The package is an archive made with `tar.exe`, so the unpack is real. **One case starts an `nvidia-smi.exe` that is not a program: it ORs 0x8001 into the test process's own error mode first and puts the mode back after, a file like that MUST NOT be started any other way, and a dialog is a finding** (#0225). **Run with no `-Only`, the file runs its cases in five processes side by side**, each in its own throwaway home, and prints their lines and one summary. No WB ID | [operator.md, The NVIDIA driver on a GPU host](operator.md#the-nvidia-driver-on-a-gpu-host) | #0547 |
| `box/windows/tests/test-agentspace-disk.ps1` | **`agentspace-disk.ps1` over stand-in Storage functions** (E1.15-T01-S03), its cases in [that story's section](#e115-t01-s03s-cases-and-plants) | [operator.md, disk on a Windows host](operator.md#disk-on-a-windows-host) | #0546 |
| `box/windows/tests/test-agentspace-files.ps1` and `test-agentspace-guard.ps1` | **Not planned here: no WB ID.** The first holds the rules no seam reaches, read from operator.md's "The host agent's files", "The host agent's tasks" and "What a Windows host is": the file set and no first-boot file, `bootstrap.ps1`, `localswim.ps1` and `install.ps1` parsed under Windows PowerShell 5.1 and never run, `idle.conf`'s three settings, `localswim`'s line endings and its launch of PowerShell 7 by full path, text checks of what only a host shows, and PowerShell 7's pinned install (E0.12-T05-S03, #0273): the two scripts' same pin and same function, read from their parse trees, and that function, taken from each parse tree alone, run under Windows PowerShell 5.1 against a stand-in release ([operator.md, Which PowerShell 7 a host gets](operator.md#which-powershell-7-a-host-gets)), and the idle task's two triggers, its registration at every install and the stamp of the proof file before it (E1.15-T02-S01, #0553). The second holds pin P13 of v0.12-T03: each script that runs as SYSTEM or as `agent` refusing to run as another account without its seam, and naming `shutdown` and `sshd` by full path | [operator.md, Windows hosts](operator.md#windows-hosts), [The host agent's files](operator.md#the-host-agents-files) | #0260 |
| `box/windows/tests/test-agentspace-github.ps1` (E1.15-T01-S08) | **Not planned here: no WB ID.** `install.ps1`'s GitHub steps, by functions taken from its parse tree and run in a throwaway profile, with a file in place of the machine variable and another in place of Git's system configuration: gh's folder and its three access rules, written only when they differ, `config.yml` made once, `hosts.yml` never read or made, `GH_CONFIG_DIR` set only when it differs, the credential helper's two values in every earlier state, a helper named for every host not asked for github.com, a second value that cannot be added leaving no empty one, a git that writes nothing, Git or gh missing, and each step's failure as one warning line. Then the install's warnings file: emptied, its warning lines alone, in order, one that cannot be written changing nothing, and every warning line of the script, and no other, written by the function that adds to it | [operator.md, Windows hosts](operator.md#windows-hosts) | #0551 |
| `box/windows/tests/windows-test-common.ps1` | **No case: the sixteen files' helper** (the throwaway home, the script's folder, the plant proofs' `-ScriptDir`) | [`box/windows/`'s tests](#boxwindowss-tests) | #0260 |

- **The red list.** Against the installed v0.11 programs, which have no `-Platform` and refuse a
  registry record holding `platform`, **every case of W20 to W32 MUST fail as a whole**, each by its
  own assertion and never by the program not starting; against the empty program none passes. **The
  PR that makes these files carries the list of results that fail and the list that pass, and the
  reviewer runs both**, as the Linux part's does, and this page gives no count. **The box's tests**
  are shown by a planted copy of each script (the rule above), and against the placeholders that
  D101 has the architect pin before T03, which do nothing, every WB case fails by its own assertion.
- **Not shown here, as written** (the architect, 2026-11-26, for v0.12-T04, pin P12; pin P18 of
  2026-11-27; and the S02 pull request): the cases that no stand-in can show as the spec words them, each named in the coverage table
  as shown by a crate test or by E0.12-T05-S02's live check, never as "None".
  - **W26's two deadline messages**, the 30-minute patch wait's and `up`'s 15-minute deadline's: the
    stand-ins cannot wait that long, and the messages are `agentspace-sync`'s own tests
    (`tests/platform_sync.rs`) and `agentspace-box`'s (`tests/messages.rs` and `tests/waits.rs`).
  - **W32's "no `127.0.0.1`"**: the tunnel's source address is the spike's Question 8, which no stand-in
    can show, and it is E0.12-T05-S02's live check.
  - **W28's written bytes**: the digits then one LF or the digits alone and never a CR are
    `agentspace-windows`' own tests (`tests/horizon.rs`), and the JSON the guard builds is
    `agentspace-guard`'s, and the case asserts none of it (pin P12).
  - **W27's grow step** is checked by operator.md's text alone and names no cmdlet (pin P12); its
    effect on a host is E0.12-T05-S02's live check.
- **A change that turns a test red.** E0.12-T02-S04 changes no help block. **One crate test reads
  this page at run time**, by the story's review's search of `crates\`, `conformance\`, `scripts\`
  and `box\`: `agentspace-keeper`'s
  `guard::tests::the_known_seams_are_every_agentspace_cmd_name_the_specs_give`
  (`crates/agentspace-keeper/src/guard.rs`) reads every `docs/*.md` and requires each
  `AGENTSPACE_*_CMD` name in them to be a seam the keeper knows, so a seam this page or
  operator.md names that the keeper never starts, every `box/windows` seam among them, MUST NOT end
  `_CMD`, and the install's probe seam is `AGENTSPACE_SSHD_TEST_PROGRAM` (architect, 2026-11-26,
  for v0.12-T02, pin P18). The other lines that name this page are comments and the labels of
  results (`conformance.md#the-stand-in-board: ...` and the like), which name headings that stay.

#### What no Windows case shows

**Each of these is shown only by E0.12-T05-S02's live check** (D100: the Windows host made by its
run, Terry's sign-ins as `agent`, an agent in a desktop-app session working a card, and the guard's
stop). No stand-in is a Windows host.
- **The host made from the image.** The template's Windows branch running at the first boot, which
  makes OpenSSH Server ready by one of two paths, the capability installed or added first (the added
  path untested until an image without it appears; architect, 2026-11-26, for v0.12-T02, spike
  ruling 1), the host's one local user `agent` in Administrators with its long random password
  (D95), and Windows Server 2025's own default `sshd_config`, which allows only administrators and
  openssh users. **The first boot's, the OpenSSH enable's and the patch run's times** were measured
  by the spike on one image, and **the patch time on an older image is unmeasured**: T05-S02 measures
  it (D100).
- **The bootstrap running under Windows PowerShell 5.1**: installing PowerShell 7, Git for Windows
  and the profile's tools by `winget` or each one's own installer (D96, D97).
- **Windows Update's own installs and restarts switched off** by the first boot, the bootstrap and
  the install, the patch run at each start being the host's one updater, and **the restart rule in
  practice**: both are decisions the spike did not test (spike ruling 5).
- **The login shell.** `DefaultShell` written as Windows PowerShell 5.1 by the first boot, then as Git
  Bash by the bootstrap once Git is installed and kept by every `sync` (pin P15), and the desktop
  app's session on the Windows remote, which the spike could not show: T05-S02 shows it, and Windows
  PowerShell 5.1 is the fallback if the session fails there.
- **What the boot task's and the patch check's seams stand in for** (architect, 2026-11-26, for
  v0.12-T02, pin P17): `agentspace-boot.ps1` at a real boot, growing `C:` and starting the real
  patch task, whose removals WB28 shows; and `agentspace-patch-check.ps1` run by Run Command as
  SYSTEM, reading the real patch task, whose answers WB30 to WB32 show.
- **The scripts with no seam.** `agentspace-tools.ps1`; `localswim.ps1` and the `localswim` shim;
  and `install.ps1`'s steps but its `sshd_config` edit, among them PowerShell 7's install, the agentspace folder's access rules,
  the files, the machine `PATH`, `DefaultShell`, the scheduled tasks and the patch run's start, and
  its refusal of a missing `agentspace_ca.pub`.
- **The host agent's effects.** The real scheduled tasks run as SYSTEM, `shutdown /s` stopping the
  instance, the real Windows Update Agent finding and installing updates with no module fetched and
  no restart while a session is open, the real `sshd -t` and `sshd -T`, and sshd 9.5p2's behavior
  with `::1` as the tunnel's source and no `PerSourcePenalties`. **No idle check ran on the spike**
  (spike ruling 6): the worker's `[::1]:22` pair is the spike's `netstat`, and a check counting it is
  first seen live.
- **The files on the host.** `agent`'s profile permissions for the token and `CLAUDE.md`'s copy, the
  zone set with `Set-TimeZone`, the localswim CLI built for `windows/amd64` running there, the keeper's
  holder's `RemoteForward` bound on the host's loopback (D95), and the sign-ins kept as files (Q23).

### v0.12-T06's cases for `retire`

**RFC 2119 keywords again.** These are the cases E0.12-T06-S01 (#0276) plans for `retire`, the
operator command that removes a host (D104; [operator.md, retire](operator.md#retire)). **Each case
names the pins of operator.md's section that it rests on**, each as the architect ruled it
(architect, 2026-11-28, for v0.12-T06, pins P1 to P22).
- **The IDs are `X`, from X1 onward**, a letter no other page's cases use, so no ID is shared with
  driver.md, keeper.md or this page's `W`, `L` and others.
- **Every case runs the operator against the stand-ins in a throwaway home** ([The
  harness](#the-harness)), as v0.12's platform cases do: an `aws` that records its arguments and
  answers each `cloudformation describe-stacks` and `delete-stack` as the case scripts it, a
  `hosts.json`, a lease state file, alias files and an agentspace `known_hosts` the case seeds, and
  no CA. **`ssh-keygen` has no seam** ([operator.md, The test seam](operator.md#the-test-seam), "Not
  covered"), so a case runs the real `%SystemRoot%\System32\OpenSSH\ssh-keygen.exe` against the
  throwaway home's `known_hosts` alone, and MUST NOT run it against Terry's (AGENTS.md, "Terry's
  real files in a review"; pin P18). A case MUST NOT name `ssh`, `scp` or `go` stand-ins that do
  anything but fail the case if started, since `retire` starts none.
- **A hashed `known_hosts` line is made by the real `ssh-keygen` too** (pin P18): the case writes
  the host's plain line to a file of its own in the throwaway home, runs `ssh-keygen -H -f` on that
  file, and copies the hashed line it then holds into agentspace's `known_hosts`. A case MUST NOT
  hash a line by any other means.
- **A wait with a stand-in is short**: the stand-in answers "does not exist" at the check after the
  delete, so a case waits one 10-second pause at most. **The 30-minute deadline has no case**, and
  is the operator crate's test (below).
- **A case asserts on the arguments and the files it names**, and never prints or compares a
  captured environment; each file a case compares is compared byte for byte before and after.

**The cases.**

| ID | What it shows | Spec section |
|---|---|---|
| X1 | **The command line** (pins P1, P12 and P21): `retire` without `-Host` reports `agentspace: retire needs -Host <project>.`, and without `-Confirm` `agentspace: retire needs -Confirm <host name>.`; each of the ten other commands given `-Confirm x`, `provision` with `-Host x` too, reports `agentspace: -Confirm applies to retire and disk alone.` (`retire alone` before E1.15-T01-S03, #0546); `-Confirm` with no value reports `agentspace: -Confirm needs a value.`, given twice `agentspace: -Confirm is given more than once.`, and a value that looks like a parameter (`-Confirm -x`) is a value; `retire -All` reports host check 2's message, `-Alias x` `agentspace: -Alias applies to up alone.` and `-InstanceType` host check 5's; `-GiB abc` the form's message, and `-GiB 0` none of its own; the order of checks 4, 4a, 5, 6 and 7 as operator.md's examples give it; and **`retire`'s help and the top level's, byte for byte**, with the two command-list messages naming `retire`, `github-token`, `region`, `network` and, last, `disk`. Each refusal: exit 1, nothing on stdout, no stand-in call, nothing written in the home | [operator.md, Command line](operator.md#command-line), [retire](operator.md#retire), [The top level](operator.md#the-top-level) |
| X2 | **The confirmation, by the command line alone, and no refusal of the box** (pins P2, P3 and P21; changed by D128 and E1.0-T04-S01, plant R6): `retire -Host swimcoach -Confirm swimcoach`, with `-Platform linux/arm64` and without, is no longer refused as the box: it passes the command line, and with no record of swimcoach in the registry reports `Host 'swimcoach' has no record; there is nothing to retire.`, exit 0; `-Host swimcoach -Confirm nope` reports the confirmation's message, with `SystemRoot` unset too; `-Host swimcoach -Platform linux/amd64 -Confirm swimcoach.linux-amd64` is looked up as any host is; a `-Confirm` that is not the host's name, in each of these forms, reports `agentspace: -Confirm '<arg>' is not the host's name, '<host name>'; nothing was retired.`: another case (`Agentspace` for `-Host Agentspace`), a trailing space, another platform's name (`agentspace` for `-Platform linux/amd64`), the stack's name, an empty value, and a value with a control character, written `?`. Both refusals come before the home and the system folder: with `SystemRoot` unset, the same message. No stand-in call and nothing written | [operator.md, retire](operator.md#retire), its command line |
| X3 | **The refusals before any AWS call** (D104; pins P3, P19 and P21): with `provision.lock` held by the case, `agentspace: A provisioning run or deploy for '<host name>' is already running; the retire did not run.`; with a live lease of the project on the platform, `pending`, or `ready` and unexpired, `agentspace: Project '<project>' has a live lease on <platform>, so its host '<host name>' is not retired.`; with a lease state file that is missing, not JSON or of `version` 1, the guard's message, `the file does not exist` for the first. **Not refused**: a live lease of the project on another platform, a live lease of another project, and the project's `released`, expired and `unsatisfiable` leases on the platform. Each refusal: exit 1, no stand-in call, and the home byte for byte as it was, `hosts.json`'s `instance_type` included | [operator.md, retire](operator.md#retire), steps 3 and 4; [state.md, Live leases and the lease horizon](state.md#live-leases-and-the-lease-horizon) |
| X4 | **A whole retire** (pins P4, P5, P6, P16, P18 and P21), for a `linux/arm64` host, a `linux/amd64` host and a `windows/amd64` host, each seeded `ready` with an instance ID and a type: the stand-in's calls are exactly `cloudformation describe-stacks --region us-east-2 --output json --stack-name <stack>`, `cloudformation delete-stack --region us-east-2 --output json --stack-name <stack>`, then `describe-stacks` again, with the host's own stack, and no `ec2`, `ssm` or other call but, for the `windows/amd64` host alone and ahead of them, the one read of its disks (E1.15-T01-S03, #0546); **when the first call is made, the host's record already has no `instance_type`** (pin P16), the stand-in copying `hosts.json` at its first call about the stack; the progress lines in order and the closing `Retired ...` line; exit 0, stdout empty. **Afterwards**: the host's operator alias and its temporary files gone; agentspace's `known_hosts`, seeded with the host's line twice, once plain and once hashed, and with another host's lines, **holding the other host's lines alone, byte for byte but their line endings**, which `ssh-keygen -R` sets (CRLF on Windows; pin P23), so the other host's lines are seeded with CRLF, and no `known_hosts.old`; the host's folder gone; the record gone and every other record byte for byte, in the same order. **A record with no folder** is retired the same way, its folder made for the lock and gone at the end (pin P14). **With `-Quiet`**, the same run prints nothing on stderr (pin P20) | [operator.md, retire](operator.md#retire), steps 5 to 12; [Calls by command](operator.md#calls-by-command) |
| X5 | **The stack's states** (pins P3, P4, P7, P15 and P21): a stack that does not exist at the first call, and one `DELETE_COMPLETE`, get no `delete-stack` and go on to the files; `DELETE_IN_PROGRESS` gets no `delete-stack`, and the wait; `DELETE_FAILED`, `ROLLBACK_COMPLETE` and `REVIEW_IN_PROGRESS` are deleted; `UPDATE_IN_PROGRESS` fails with `deploy`'s message, exit 1, no `delete-stack`, every file and the record kept, the record without its type; a wait that reads `DELETE_FAILED` fails with its message, naming the stack, and keeps the record and the files, the suggested command holding ` -Platform windows/amd64` for the `windows/amd64` host and no `-Platform` for the `linux/arm64` host; one that reads `UPDATE_COMPLETE` fails with its message; an answer with no `StackStatus` fails with its message; and #0034's sign-in text at each of the three calls gives #0034's message and removes nothing more | [operator.md, retire](operator.md#retire), steps 6 to 8 |
| X6 | **What is left, and the reruns** (pins P5, P7, P8, P14, P18, P20 and P21): a person's file in the host's folder keeps the folder and that file, with `Left <path>: it holds files that are not agentspace's.`, exit 0; a file at the alias's path whose first line is another host's owner mark, or a lease's, is left with `Left <path>: it is not agentspace's alias for '<host name>'.`, exit 0; with `-Quiet`, neither `Left` line; a missing `known_hosts` stays missing, exit 0; a `known_hosts` that holds no line of the host is left byte for byte, and a `known_hosts.old` beside it is removed; a file in the folder held open by the case without delete sharing fails with `agentspace: Cannot remove <path>.`, the record kept, and a rerun with the file released finishes, its first call finding no stack; **with no record**, no file left: `Host '<host name>' has no record; there is nothing to retire.`, exit 0, no stand-in call and no write; with no record and an alias, a key and the host's `known_hosts` line left: those removed and `Host '<host name>' had no record; removed the laptop files it left.`, exit 0, no stand-in call; with no record and a folder holding `provision.lock` alone: the lock file and the folder removed, the same line; and with no record and the folder's `provision.lock` held, step 3's refusal | [operator.md, retire](operator.md#retire), steps 9 to 11, its host with no record, its failures |
| X7 | **What it never touches** (pin P9): across X4's run, the project list, the lease state file, every lease folder and lease alias, the `Include` line and the rest of the ssh `config`, the user's own `%USERPROFILE%\.ssh\known_hosts` of the throwaway home, `guard.log`, `stack-parameters.json`, every other host's record, folder, alias and `known_hosts` lines, and the box's, each byte for byte as it was, but for the line endings of the other hosts' `known_hosts` lines, which `ssh-keygen` sets (pin P23), so those lines are seeded with CRLF; no certificate, key or alias written with no CA in the home; no `operator\` folder made | [operator.md, retire](operator.md#retire), what it never touches |
| X8 | **A lease made mid-retire is never placed `ready`** (pin P16), when the stand-in `aws` can hold the delete open: while it answers `DELETE_IN_PROGRESS`, the case runs a lease `create` of the project on the platform at a size the host's former type meets exactly, which answers `pending`, never `ready`, and starts no run, since `retire` holds `provision.lock`. X8's home alone holds a throwaway CA, for the lease CLI's own check, which `retire` never reads. **When the stand-in cannot hold it open, the case is not written**, and the operator crate's test is the evidence, which the PR names | [operator.md, retire](operator.md#retire), step 5; [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 2 |

**The file** (E0.12-T06-S01, #0276):

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-host-retire.ps1` | X1 to X8, X8 only when its stand-in can hold the delete open | [operator.md, retire](operator.md#retire); [state.md, A host's folder](state.md#a-hosts-folder), [Agentspace's host keys](state.md#agentspaces-host-keys), [The host registry](state.md#the-host-registry) | #0276 |
| `conformance/operator/test-unmet-usage-help.ps1`, `test-unmet-platform-flag.ps1` and `test-unmet-host-commands-line.ps1`, changed | No new case: their copies of the top level's help, whole or its `Usage:` line, and of the two command-list messages, become v0.12-T06's, and each file keeps its count | [operator.md, The top level](operator.md#the-top-level), [Command line](operator.md#command-line) | #0276 |

- **The red list.** Against the installed v0.12 programs, which have no `retire`, **every case of
  X1 to X6 and X8 MUST fail as a whole**, each by its own assertion (the unknown-command message
  where a refusal or a run was expected) and never by the program not starting. **X7's results
  pass**, since a program that does nothing touches nothing. **The PR that makes the file carries
  the list of results that fail against the installed programs and the list that pass, and the
  reviewer runs both**, as v0.12's other files' PRs did.
- **Not shown here**, each named by who shows it instead: **the wait's 30-minute deadline and its
  message**, and the pause's timing, by the operator crate's tests with a clock passed in; **a lock
  file left with its `Left` line because a new run took the lock between its release and its
  removal** (pin P17), by the operator crate's tests, since no case can place a run in that gap;
  **a lease `create` placed mid-retire answering `pending`, never `ready`** (pin P16), by the
  operator crate's test, and by X8 as well when its stand-in can hold the delete open; and **a real
  stack's delete**, its instance and volume gone, by E0.12-T07-S01's live run, which retires
  T05-S02's `windows/amd64` test host (D104).
- **A change that turns a test red** (the inventory of E0.12-T06-S01's spec writer, by a search of
  `crates\`, `conformance\`, `scripts\` and `box\`): the operator crate reads this page's sister,
  operator.md, at run time for its help blocks (`tests/common/cli.rs`'s `help_blocks`, and
  `src/cli.rs`'s `each_help_text_is_the_block_in_operator_md_byte_for_byte`, which pairs the blocks
  in the doc's order with `Command::ALL`'s, so `retire` comes last in both); and `agentspace-keeper`'s
  `the_known_seams_are_every_agentspace_cmd_name_the_specs_give` reads every `docs/*.md`, so
  operator.md's `retire` names no new `AGENTSPACE_*_CMD` variable.

### v1.0-T00's cases for the move to us-east-2

**RFC 2119 keywords again.** These are the changes E1.0-T00-S01 (#0279) makes to the suite for the
move of every host to us-east-2 (D107, D111), each as the dev lead of v1.0-T00 ruled it (dev
lead, 2026-11-28, for v1.0-T00, pins L1 to L9) and each resting on [operator.md, deploy](operator.md#deploy),
[The stack](operator.md#the-stack) and [Calls by command](operator.md#calls-by-command).
- **The IDs are `U`, from U1 onward**, a letter no other page's cases use.
- **A case asserts the exact region, the exact `ssm get-parameter` call and the exact `ImageId`
  argument**, so that the runner's planted builds fail it (pin L9): the region put back as
  the old region, and linux/arm64's image parameter put back as none. **A planted copy of a case, if
  one is made, is named `planted-*`, never `test-*`.** The runner runs each file that names the
  region or the image against the head's build and against both plants, and reruns every file that
  loads a changed helper, found by `grep -l`.
- **The stand-in `aws` answers `ssm get-parameter` by default** with the made-up image of the
  all-zero form, in `host-commands-common.ps1`'s and `host-provision-common.ps1`'s stand-ins, and
  in the lean `aws` of `test-unmet-sync-patch-wait.ps1`'s deadline case. **The default never shows
  the parameter's name**: each case asserts the call it expects, so a build that reads another
  parameter fails the case.

| ID | What it shows | Spec section |
|---|---|---|
| U1 | **Every AWS CLI call passes `--region us-east-2`, and no other region**: every call each file lists or matches, the operator's, the lease's driver's stand-in and the ProxyCommand's tunnel, `ec2 wait --region us-east-2 instance-stopped ...` included, and the sign-in gate's `sts get-caller-identity` | [AWS failures](operator.md#aws-failures), where the region is fixed, [Calls by command](operator.md#calls-by-command) |
| U2 | **Every message and help line that names the region names us-east-2 and no other byte changes**: `Deploying stack '<stack>' in us-east-2...`, the `ROLLBACK_COMPLETE` message's `aws cloudformation delete-stack --region us-east-2 --stack-name <stack>`, `retire`'s `Deleting stack '<stack>' in us-east-2, and with it the host's instance and its disk...`, and the `deploy` and `retire` help blocks, byte for byte | [deploy](operator.md#deploy), [retire](operator.md#retire) |
| U3 | **The legacy box's `deploy` (`-Host swimcoach` over a record whose stack is the box's stack) makes the existence check a host's makes**: `cloudformation describe-stacks --stack-name <the box's stack>` first, after `provision.lock` and the lookup and before step 1, with a host's states and four failure messages; the `ROLLBACK_COMPLETE` message names `provision -Host swimcoach` for the box; the refusals of step 2 (`HostName`, `CaPublicKey`, `HostOs`, `ImageId`) and a folder that cannot be written come after it, so each has that one call | [deploy](operator.md#deploy), pin L3 |
| U4 | **Creating the box's stack**: the existence check finding no stack or `REVIEW_IN_PROGRESS`; one `ssm get-parameter --name /aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id`; then `cloudformation deploy` with `SshPublicKey=<key>`, the file's members but `InstanceType` in the file's order, `HostName=<the box's stack>` (the template has no default since D128, so a create passes it), `ImageId=<image>`, and `InstanceType=<type>` last only with `-InstanceType`; no `CaPublicKey` and no CA check, shown by a home with no CA; the image ID in no printed line; `deploy -Host swimcoach` and `deploy -Host SwimCoach` alike | [deploy](operator.md#deploy), steps 3 and 4, pins L2 and L3 |
| U5 | **Updating the box's stack**: a state an update can start from, each of the five; no `ssm get-parameter`; `SshPublicKey` and every member of the file but `InstanceType`, and no `ImageId`, no `HostName` and no `CaPublicKey` (an update passes none, D128); `InstanceType=<type>` last only with `-InstanceType` | [deploy](operator.md#deploy), step 4, pin L3 |
| U6 | **Creating a `linux/arm64` host's stack** (`deploy -Host <project>`, with and without `-Platform linux/arm64`): the same read of linux/arm64's parameter, `ImageId=<image>` right after `CaPublicKey=<CA key>`, and no `InstanceType` without `-InstanceType`, `InstanceType=<type>` last with it; **updating one** makes no read and passes no `ImageId` | [deploy](operator.md#deploy), step 4, pin L2 |
| U7 | **A failed or malformed read of the image** for the box and for a `linux/arm64` host: the AWS CLI's text, #0034's sign-in message, and `agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.` for an answer with no value or one not of an image ID's form, each with exit 1, before `cloudformation deploy` and before step 4's removal, the registry as it was | [deploy](operator.md#deploy), step 3, pin L2 |
| U8 | **A stack parameters file that names `ImageId` is refused** for the box, for the box with no stack, and for a new `linux/arm64` host's stack, with exactly `agentspace: <path> is not a valid stack parameters file: it names the parameter ImageId, which deploy sets itself when it creates a stack.`, after the existence check and with no `ssm get-parameter`; **it is not read for a host's stack that exists**, so it is not refused | [deploy](operator.md#deploy), step 2, pin L4 |
| U9 | **A provisioning run's deploy step**: for a new host the existence check, the image read, the deploy with `ImageId=<image>` and the type last, the instance ID read; for a box whose stack exists, the existence check first and no image read | [provision](operator.md#provision), step 4, pins L2 and L3 |

**The files** (E1.0-T00-S01, #0279):

| File | Cases it holds, and what changed | Result count |
|---|---|---|
| `conformance/operator/test-unmet-host-deploy.ps1` | U3 to U8's cases for the box and for a host created through `host-commands-common.ps1`'s stand-ins, which replace the three cases that showed the box's `deploy` with no existence check and the four that refused `HostName` and `CaPublicKey` with no AWS call | Net 28 more than before, counted from the file by its loops; **settled by a run** |
| `conformance/operator/test-unmet-platform-deploy-sync.ps1` | W9's cases for a `linux/arm64` host and the box, by `host-provision-common.ps1`'s stand-ins, and U7 and U8's | 16 more than before, counted from the file; **settled by a run** |
| `conformance/operator/test-unmet-deploy-passthrough.ps1` | The existence check first: its stand-in's stack has a `StackStatus`, and `cloudformation-describe-stacks` is the first call | **4 results**, unchanged |
| `conformance/operator/test-unmet-host-deploy-size.ps1`, `test-unmet-host-deploy-registry.ps1`, `test-unmet-host-deploy-folders.ps1`, `test-unmet-host-provision.ps1`, `test-unmet-host-provision-failures.ps1`, `test-unmet-host-provision-size.ps1`, `test-unmet-sync-patch-wait.ps1`, `test-unmet-host-commands.ps1` and `test-unmet-windows-deploy-sync.ps1`, changed | No new case: the box's calls begin with its existence check, a stack that is created is given its image, and each expected call list says so (U3, U4, U6, U9) | Unchanged |
| The other files that named the region, `helpers.ps1`, `host-guard-common.ps1`, `windows-common.ps1` and the files that load them, changed | No new case: the region (U1, U2) | Unchanged |

- **The red list.** Against the installed v0.12 programs, which name the old region and read no image for
  a `linux/arm64` stack, **every case of U1 to U9 MUST fail**, each by its own assertion and never by
  the program not starting. **The PR that makes the change carries the list of results that fail
  against the installed programs and the list that pass, and the reviewer runs both.**
- **Not shown here**, each named by who shows it instead: **the template having no default image**
  (pin L5), by the template's own test, and **CloudFormation refusing a creation without `ImageId`**
  and a real stack made from the image the parameter names, by the live check that makes the first
  host in us-east-2; **a stack parameters file naming a us-east-2 VPC and subnet**, which is
  Terry's own file and which no case reads.

### v1.0-T02-S03's cases for `status` on a host that is going away

**RFC 2119 keywords again.** E1.0-T02-S03 (#0295, carrying #0278) adds one file, resting on
[operator.md, status](operator.md#status) and [status -All](operator.md#status--all) and built to
the dev lead's pin T02-S03-P1 of v1.0-T02. No common file changes, so no other file's count
changes.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-status-going-away.ps1` | An instance that is `shutting-down` or `terminated` with no root volume (an empty `BlockDeviceMappings`, none at the root device name, or one with no `Ebs.VolumeId`; an answer with no `BlockDeviceMappings` member at all is the operator crate's test alone) reported by `status -All`, `status -Host` and `status` as the five lines with `Disk      -` and `SSM       -`, exit 0, no line saying a host failed, its `Leases` line after them and no `Guard` line; the stand-in's call list exact, with `ec2 describe-instances` the one call for that instance (under `status -All` the region's one call, which names every host's ID) and no `describe-volumes` or `ssm` call for it. Controls: the same answer for a `pending`, `running`, `stopping` or `stopped` instance still fails with the message it had before #0278, and `status -All` exits 1 with `1 of 3 hosts failed.` | [operator.md, status](operator.md#status), [status -All](operator.md#status--all), [Calls by command](operator.md#calls-by-command) | #0295 |

- **Against `main`'s build at f1f3858, the seven going-away cases MUST fail, each by its exit
  code and its lines, and the six controls MUST pass.** The PR carries both lists.
- **Not shown here:** the certificate and alias `status -Host` writes for such a host after its
  report, which are as for any state (the architect, 2026-11-30, ruling R7 of v1.0-T02).

### v1.0-T02-S04's plant tags and the two process scripts

**RFC 2119 keywords again.** E1.0-T02-S04 (#0296, carrying #0285 and #0288) changes one case file
and adds two process scripts (D28: process tools, not product).

| File | What changed | Card |
|---|---|---|
| `conformance/lease-cli/test-stable-alias-lease-commands.ps1` | **A case's plant tag MUST name only a plant the case fails on**, and `(no plant: <why>)` names the rule a case guards that no plant breaks. The 11 cases that passed on their tagged plant (pl03 one, pl06 five, pl07 one, pl10 one, pl14 two, and pl08 one, which #0285 did not list) were each given a stronger assertion, the tag of a plant they fail on, or `(no plant: ...)`. Against the plants rebuilt from the file's own plant table, every tagged case fails on its plant and none passes; against the base, 118 passed | #0296 |
| `scripts\plant-verdict.ps1` | No case: it reads a plant run's masked output and refuses a verdict with any tagged PASS, or with no tagged FAIL, or with no PASS or FAIL line at all | #0296 |
| `scripts\fmt-check.ps1` | No case: `cargo fmt -p <member> --check` for every workspace member read from `cargo metadata`, failing on a formatting difference and on os error 206 alike | #0296 |

- **A plant's verdict MUST be read with `scripts\plant-verdict.ps1`**, never from a count of
  failures alone ([architect.md](architect.md)).
- **The stable alias plants pl01 to pl15 are kept in `conformance/lease-cli/plants/`**, fifteen
  patches against f1f3858 and the script that rebuilds them against any commit, with a README
  (the architect, 2026-11-30, ruling R11 of v1.0-T02). A plant is a test asset and MUST NOT be
  applied to a build that ships.

### v1.0-T02-S01's keeper helpers: a case's processes by identity

**RFC 2119 keywords again.** E1.0-T02-S01 (#0293, carrying #0190) changes how the keeper's checks
find and stop their own processes, built to the dev lead's pin T02-S01-P1 of v1.0-T02 and the
architect's rulings R12, R13, R14, R17 and R18.
- **A case's processes are found by identity, never by a search of every process.** A root is a
  Process object the case started, or a record or result file that holds a PID with its own
  creation time (a holder record's `pid` and `process_started_at`, a launch result, a guard
  stand-in's `guard-self.log`), and a process is the case's only through such a root and its
  descendants by parent PID and creation time. The keeper starts its holders and its guard through
  WMI, so they are not the keeper process's descendants; the card's "descendants of the keeper
  process" was written before that was known (R12).
- **The process snapshot reads `ProcessId`, `ParentProcessId` and `CreationDate` only.** A command
  line MAY be read only for a process already in a root's tree, one at a time by its PID, and only
  when its creation time matches. No helper reads another process's image path.
- **`Stop-OwnTree -Roots` refuses a PID alone**, an int or a string of digits, alone or among valid
  roots, before it ends anything; a root whose live creation time differs from the one passed by
  1 ms or more is neither ended nor walked. A Local-kind start time is compared as its UTC instant.
- **A root file that is missing, unreadable, or names a process whose creation time does not match
  MUST fail the case's "The run leaves no process behind" check, naming why** (R12). **Every start
  line of a `-Stay` guard stand-in MUST reach a matching line in its `guard-self.log`**; a guard
  that exits on its own before the first read is "not running" and no failure, since nothing is
  left behind (R14, case G17).
- **The per-case watcher of launch results polls no faster than every 100 ms, and is stopped and
  joined when the case ends** (R12, the two G12 checks). **The three one-pass watchers**, in
  `test-keeper.ps1`, `keeper-hosts-common.ps1` and `test-unmet-launch-request-full-paths.ps1`, keep
  their fast poll, since a launch request or claim they catch lives only briefly, **and each is
  stopped and joined when its pass ends** (R14).
- **`Stop-RunProcesses` MUST end the run's roots as roots, each with its creation time, and never
  by its PID alone** (R13). D04 registers a root with `New-OwnRoot -Id <a live decoy's PID>
  -StartTime <its start one hour early>` and `Register-OwnRoot`, holds the fixture only once
  `Get-RunRoots` returns that root, calls `Stop-RunProcesses`, and asserts one outcome: no error,
  and the decoy still runs (R17).
- **Each case of `test-keeper-helpers-scope.ps1` MUST carry, in its name, the plants it is meant to
  fail on, in the form `scripts\plant-verdict.ps1` reads**: `(plant <id>-<name>)` or
  `(plants <id>-<name>, <id>-<name>)`, one id per fault (R17). Every case that carries a plant's id
  MUST fail on that plant, and a case that a plant cannot reach MUST NOT carry its id; a case MAY
  fail on a plant it does not carry, and the verdict counts that as untagged. The controls (B08,
  B09 and C01) are `[control]` and carry no id, and H01 is `[harness]`. **The plant table, each
  plant's id, its one edit to `keeper-common.ps1` and the cases that carry it, is in the file's
  header comment**, under "THE PLANT TABLE", and a plant run's verdict MUST be read with
  `scripts\plant-verdict.ps1 -Plant <id>`.
- **The scope file's fixture MUST find its own processes by the rule it checks the helpers against**
  (R18, item 1). It reads every process only through `Get-ProcessSnapshot`, never a command line or an
  image path; a process is a child of one the case holds only when the snapshot names that holder as
  its parent, the holder's own entry matches its start time within 1 ms, and the child was created no
  earlier than the holder. A child is opened by `GetProcessById` and kept, and so later ended, only
  when its `StartTime` matches the snapshot's `CreationDate` within 1 ms. A command line is read only of
  the fixture's own processes, through `Get-OwnCommandLine`. The fixture's holder-shaped program ends
  on its own within about 5 minutes, so a child that a failed fixture could not keep outlives the run
  by minutes at most. An older orphan whose dead parent's PID a fixture process reused is never taken
  for its child and never ended, which was the likely cause of D03's "The root's child is not
  holder-shaped" flake.
- **A holder record or a launch result in the case's state folder that names a live process's PID
  with its creation time MUST be one of the run's roots** (R12; R18, item 2). R01 and R02 write a
  holder record with `Write-Record`, R03 and R04 a launch result that the case's watcher catches; each
  pair asserts that `Get-RunRoots` holds the root, then that `Stop-RunProcesses` ends its process and
  that process's child. The plant `d02-record-root-noop` makes `Register-RecordRoot` register nothing.
- **A snapshot read that fails MUST fail the case that made it, and is never read as no process**
  (R18, item 4). `Get-ProcessSnapshot` throws the read's error, and throws for a snapshot that holds no
  process. S01 asks `Get-RunProcesses` about a root of no running process and asserts the answer a
  failed snapshot read as no process would also give, nothing and no error, so it fails on the plant
  `e01-snapshot-throws`, which makes the snapshot throw. S02 has the `Get-CimInstance` stand-in throw
  in place of the snapshot and asserts that the helper raises that error; it fails on the plant
  `e02-snapshot-swallowed`, which takes the failed read for no process, as the helper did before.
- **The guard file's plants `c06-self-differs` (a `guard-self.log` line whose creation time is 5
  seconds early) and `c07-self-badshape` (a line of another shape) are in the table too** (R18,
  item 3): its header gives their edits, and the checks that MUST fail on them carry their ids, in
  the form `scripts\plant-verdict.ps1` reads. No other name in that file changed.

| File | What changed | Card |
|---|---|---|
| `conformance/keeper/keeper-common.ps1` | `New-OwnRoot`, the one snapshot read (which throws when it fails, R18) and the one command-line read, the tree walk, `Stop-OwnTree -Roots`, `Get-HolderProcesses -Root` and `Get-RunProcesses -Root`, the run's roots (every Process the run started, every holder record, launch result and registered root file), the root files' checks, and the per-case watcher | #0293 |
| `conformance/keeper/test-keeper-helpers-scope.ps1` (new) | 42 cases, starting no keeper: through a stand-in for `Get-CimInstance` that records each call's `-Filter` and `-Property`, the helpers' reads (K01 to K12); a PID alone, alone or mixed, refused, and a mismatched or Local-kind start time (B01 to B10, M01 to M03); `-SparingHolders` and the stop's scope (C01 to C06); `Stop-Watch`, `Stop-KeeperOnly` and `Wait-Watch` passing roots (D01 to D03), and `Stop-RunProcesses` leaving a mismatched registered root running (D04); a holder record's and a launch result's roots held and ended (R01 to R04); a failed snapshot that fails its case (S01, S02); nothing left (H01). Each case's name carries its plants' ids, and the header holds the plant table (R17). Against `main`'s helper, 24 of the first 35 fail by their assertions; D04, R01 to R04, S01 and S02 were added after that run | #0293 |
| `conformance/keeper/test-unmet-keeper-guard.ps1` | A `-Stay` guard stand-in records its own PID and creation time in `guard-self.log`, which the case reads as a root; two G12 checks of the per-case watcher; G17, a recording stand-in that does not stay and exits before the first read, read as "not running" and no failure; the checks that fail on the plants `c06-self-differs` and `c07-self-badshape` carry their ids (R18) | #0293 |
| `conformance/keeper/test-unmet-launch-request-full-paths.ps1` | Resumes the per-case watcher after its own keeper start; two harness checks per registry mode: each one-pass watcher is stopped and joined when its pass ends, and one case watcher is alive at each pass's keeper start | #0293 |
| `conformance/keeper/keeper-hosts-common.ps1` | No case: its one-pass capture is stopped in a `finally` of its own, so a sampler that throws cannot skip it | #0293 |
| `test-keeper.ps1`, `test-holder-environment.ps1`, `test-unmet-holder-dies-mid-pass.ps1`, `test-unmet-hosts-pass.ps1`, `test-unmet-hosts-watch.ps1` and `test-unmet-platform-holders.ps1`, changed | No new case: each passes a Process object or a record's root where it passed a PID, and keeps its count | #0293 |

- **Not shown here, known gaps** (R12, R13): a WMI-born launcher that hangs, a holder neither
  recorded nor seen by the watcher, and an orphan of a dead record root are found by no root, so
  the left-behind check cannot see them; a read of a command line by `Get-Process`, .NET or
  P/Invoke is outside the `Get-CimInstance` stand-in, and is held off by the reviewer's static check
  of the helpers' text instead. **E1.3-T01-S02 (#0309) closed part of the first three, as far as
  the snapshot's three properties reach**: a launcher that hangs after its claim and a holder below a
  claimed launcher are the case's own and ended when the case's watcher pinned the claim while the
  launcher still ran; an orphan of a dead root registered while it ran is the case's own and ended;
  and an orphan no root ties to the case is reported as possibly left behind, never ended. A holder
  neither recorded nor seen by the watcher, and a launcher whose claim was not pinned, are still
  found by no root. What it leaves open is its section's "Known gaps"
  ([below](#e13-t01-s02-what-a-case-may-have-left-0309)); L09 now makes part of the static check a
  case.
- **Known gaps of R18** (item 5):
  - **Removing `Resume-CaseRootWatch` cannot fail a case unless a pass is missed**: no case shows
    it, since a launch result is lost only when no watcher runs while it exists.
  - **The one-pass watchers in `test-keeper.ps1` and `keeper-hosts-common.ps1` have no
    stopped-and-joined check of their own**; only `test-unmet-launch-request-full-paths.ps1`'s has one.
  - **`Test-Alive` and `test-keeper.ps1`'s `Get-Process -Id` (its line 234) were allowed as a read of
    whether a PID exists and of its start time only**, and MUST NOT be followed by a stop on the PID
    alone. The reviewer's static check reported both lines, as reads with no creation-time match first.
    **E1.3-T01-S01 (#0311) closed this gap**: both now read a root ([below](#e13-t01-s01-test-alive-by-root-0311)).

### E1.3-T01-S01: `Test-Alive` by root (#0311)

**RFC 2119 keywords again.** E1.3-T01-S01 (card #0311; D141 A12, its first part) makes the keeper
checks' `Test-Alive` read a root, never a PID alone, so that a PID another process took is never read
as the process a case was waiting on, and a wait never ends or times out on it falsely under load.
- **`Test-Alive` MUST be given a root**: a Process object the case started, with its handle taken, or
  `New-OwnRoot`'s PID and creation time. **A PID alone, an int or a string of digits, MUST be refused
  with a throw** whose message starts `Test-Alive refuses a PID alone`, the same root check
  (`Get-RootIdentity`) that `Stop-OwnTree` makes; anything else that is not a root throws too.
- **A root is alive only while a process runs with its PID and was created within 1 ms of its
  creation time.** A live process at the PID with another creation time reads not alive, and so does
  a root whose process has ended. `Get-LiveStartTime` makes the read: it opens the PID's process once,
  with the least access that reads them (`PROCESS_QUERY_LIMITED_INFORMATION` and `SYNCHRONIZE`), and
  reads its running state and creation time through that one handle, so both answers are of one
  process. A process it may not open is read from `Win32_Process` by its PID, `ProcessId` and
  `CreationDate` alone: no entry there reads as no process. **A read that fails MUST throw, and so MUST
  an entry with no `CreationDate`**; neither is ever taken for no process (R18, item 4), so a failed
  read fails the case that made it.
- **Every caller passes a root** (43 calls on 36 lines in 8 files): a stub's Process object (`Start-Stub`'s
  `Process`), a stub's children as roots (`Start-Stub`'s `Children`, each `New-OwnRoot` with the
  creation time the snapshot gives it), a record's root through `Test-RecordAlive` (the record's `pid`
  and `process_started_at`, `ConvertTo-RecordRoot`; a record that names no root is not alive), or a
  guard stand-in's root from its own `guard-self.log`. **No case's assertion changed but G11's last
  check** (the next bullet).
  `test-keeper.ps1`'s start-time read ("Start: The record holds exactly that process's start time")
  reads the record's root through `Get-LiveStartTime` in place of `Get-Process -Id`.
- **G11's last check in `test-unmet-keeper-guard.ps1` counts a stand-in as still running unless its
  own `guard-self.log` line matched the running process when first read and its root now reads not
  alive** (`Test-StandInMayRun`): a stand-in the case cannot tie to the creation time it recorded is
  never shown ended by its PID alone.
- **`test-keeper-helpers-scope.ps1` holds the cases, T01 to T06 and T03b**, in its own style, through an
  adapter, `Invoke-ScopedAlive`, that gives `main`'s `Test-Alive` a root's PID, so that against `main` the
  cases fail by their assertions and not by a binding error. **T03 is the decoy case**: a live decoy at
  the root's PID, with a creation time one minute earlier in the root, MUST read not alive; against
  `main`'s helper it reads alive, and T04 and T05, a bare PID, do not throw. **T03b pins the 1 ms
  tolerance**: the same decoy, with a creation time 2 ms earlier in the root, MUST read not alive. The
  root's time is the decoy's Process `StartTime`, the same `GetProcessTimes` value in 100 ns ticks that
  `Get-LiveStartTime` reads, so the two differ by exactly 2 ms and no rounding brings them under 1 ms.
  T01 and T02 (a live Process root and `New-OwnRoot`, alive) and T06 (an ended decoy's two roots, not
  alive) pass against `main` and fail on their plants. The plants `f01-alive-no-start`,
  `f02-alive-barepid`, `f03-alive-any-root`, `f04-alive-never` and `f05-alive-second` (a tolerance of
  1 s in place of 1 ms, which T03b catches) are in the file's plant table, and `a11-refusal-text` now
  names T04 and T05 too. The lane runs the file by name, as before
  (`scripts\run-conformance-files.ps1 -Files`), so no list of the lane's files changed.

| File | What changed | Card |
|---|---|---|
| `conformance/keeper/keeper-common.ps1` | `Test-Alive` takes a root and refuses a PID alone; `Get-LiveStartTime`, `Test-RecordAlive` and the `AgentspaceTest.ProcessIdentity` read are new; `Start-Stub`'s `Children` are roots; `Test-TreeAlive` reads roots | #0311 |
| `conformance/keeper/test-keeper-helpers-scope.ps1` | T01 to T06 and T03b, the adapter `Invoke-ScopedAlive`, and the plants `f01` to `f05` (49 cases in all) | #0311 |
| `test-keeper.ps1`, `test-unmet-holder-dies-mid-pass.ps1`, `test-unmet-hosts-pass.ps1`, `test-unmet-hosts-watch.ps1`, `test-unmet-invalid-holder-record.ps1`, `test-unmet-keeper-guard.ps1` and `test-unmet-platform-holders.ps1` | No new case: each passes a root where it passed a PID, and keeps its count. `test-unmet-platform-holders.ps1`'s check that agentspace's holder is gone also fails when its record names no root, rather than passing at once | #0311 |

### E1.3-T01-S02: What a case may have left (#0309)

**RFC 2119 keywords again.** E1.3-T01-S02 (card #0367, carrying #0309; D141 A12, its second part) makes
the keeper checks read what a case may have left from the snapshot's three properties alone, built to
the implementer's pin note P1 to P13 as the architect ruled it (2026-12-06; the note is in the pull
request's body).
- **The check reads one snapshot, `ProcessId`, `ParentProcessId` and `CreationDate` asked for by name,
  with no filter, and no other property.** `Get-CaseLeftovers` classifies it against the run's roots and
  the case's window, and ends nothing. `Stop-RunProcesses` runs it at its end, every time it is called, so
  every case's cleanup and each mid-case cleanup runs it. The check reads no command line or image path,
  and calls no other process read for its sweep.
- **The case's window opens at `New-CaseHome`'s first statement**, on the system clock in UTC, and a
  mid-case cleanup MUST NOT reopen it. A process is in it when it was created no earlier than 1 ms before
  the window opened.
- **A root registered while its process runs is pinned**: `Register-OwnRoot` opens its PID and keeps the
  handle (`AgentspaceTest.ProcessPin`) for the run when the process runs and was created within 1 ms of
  the root's creation time. Windows reuses no PID while a handle to its process is open, so **a process
  below a pinned root, created no earlier than it, is the case's own even once the root is gone**, and
  is ended as a root's tree is. **A dead root that was never pinned MUST NOT be walked** (Q2): its PID
  may have been reused by a process that also ended, so its children are reported, never ended.
- **A launcher's claim is a root when it is tied by time** (Q1). The case's own watcher records the
  creation time of each launch file it keeps, and pins the PID a claim `launcher <pid>` names at the
  moment it keeps the claim. The pin is kept only when the pinned process was created between the
  request's creation time and the claim's, each within 1 ms; a claim whose request the watcher did not
  keep is no root. A launcher that hangs after its claim, and a holder below a claimed launcher that has
  exited, are then the case's own and ended.
- **A process created in the case's window whose parent is gone, and that no root ties to the case, is
  possibly left behind, and MUST NOT be ended by any helper**: it can be anything of Terry's started in
  that window. A parent is gone when no process has its PID, or the one that has it was created after
  the child. **It is reported once per run, and fails nothing** (Q3): by a warning line when it is tied
  to the case's own launches, and by the count line otherwise (the next bullet; E1.4-T01-S04).
- **From E1.4-T01-S04 (card #0392, carrying #0387; D144 C11, as the architect ruled it), a warning line
  names only what the case can tie to its own launches.**
  - **The record:** `Get-ProcessSnapshot` calls `Update-CaseDescendants` after a read that succeeded,
    and only then; no snapshot is added. It walks the run's roots as they stand with `Get-OwnTree`, with
    no `-SparingHolders`, and records every entry of their trees, roots included, by PID and creation
    time, for the whole run, never cleared. Each snapshot marks a record gone, once, when its PID is
    absent or held by a process created at another time: at that creation time, or else at the read
    time. **The record MUST be read only by `Update-CaseDescendants`, `Get-CaseLeftovers` and
    `Write-CaseLeftovers`, and never by a function that ends a process.**
  - **The tie:** a possibly left behind process is tied when a record at its parent's PID was created no
    later than it, and is not yet gone or went no earlier than 1 ms before it was created, since a child
    is never born after its parent ended. `Get-CaseLeftovers` keeps no state of its own and remembers no
    group's tie; its snapshot updates the record, as every snapshot does. It returns every possibly left
    behind group, with `Tied`.
  - **A tied process gets one warning line**, printed once per run: `Possibly left behind: PID <n>,
    created <s.s> s into case <k> of this run, whose parent was one of the run's own processes and has
    ended. It was not ended.` It carries the PID, the seconds into the case and the case's ordinal, and
    nothing else, through the run's mask. **It MUST NOT be ended** unless A12 ties it to a pinned root.
  - **Every other one gets no line of its own** and is counted, once per run. **Every file of the
    keeper lane prints the count line once, a count of 0 included, just before its summary line**
    (`Write-CaseLeftoverCount`, called by each of the lane's 12 files just before its exit): `<n>
    processes born in the window whose parent is gone could not be tied to the case; none was ended.`,
    with `1 process` when the count is 1. A missing count line means the check did not run.
  - **L14 to L20** show it: L14 an orphan of the case's own recorded descendant, tied, with one warning
    line, not counted and left running; L15 an orphan born in the window whose parent was never one of
    the run's processes, with no line, counted once and left running; L16 and L17 an orphan named, by a
    rewritten snapshot, a child of a recorded descendant created after it, and of one that went before
    it was created, both untied; L18 the count line's text for 0, 1 and 3, and, from the parsed text,
    the record named by the three functions alone, the recorder and the count writer reading no process,
    and each of the lane's files calling the count writer once, just before its exit, each pattern first
    shown to find its probe. L14 to L17's reads pass L08's check. **L10 also shows that a failed read
    changes no record, mark, count or warning line.** L19 shows the tie's 1 ms on the record itself,
    starting no process: the record of L14's killed descendant, set to go 2 ms before an orphan named its
    child was created, leaves the orphan untied, and set to go 0.5 ms before, ties it; the record is then
    restored exactly. L20 shows, on a record alone, that a record whose PID a process created at another
    time holds is marked gone at that creation time, not at the read time. The plants `g13` to `g21` are
    in the file's plant table. `g13` to `g20` each change only the recorder, the classifier or a print, so
    none can end anything; `g21` adds a read of the record's count to `Stop-OwnTree`, which changes nothing
    it ends.
- **A snapshot that cannot be read throws, and nothing is ended or reported from it** (Q5): `Stop-RunProcesses`
  raises the error, the case's `finally` does not catch it, and the file exits 1, so the lane fails.
- **`test-keeper-helpers-scope.ps1` holds the cases, L01 to L20**, in its own style. One case home holds the
  five plants of the pin note: L1, a launcher started through WMI's `Win32_Process.Create` (so its parent
  is a WMI host, never the case) that hangs after its claim; L2, a holder that no record or result names,
  below such a launcher that then exits; L3, the orphan of a stub whose record the run read while it ran;
  L2b, a holder with no claim; and L3b, the orphan of a stub whose record was written after it was killed.
  L01 to L04 show the first three found and ended, L05 and L06 the last two returned, counted once with
  no warning line of their own (from E1.4-T01-S04) and left running, L07 a claim that names a process
  created after the claim file refused as a root, L08 and L09 the check's reads (through the
  `Get-CimInstance` stand-in, and from the parsed text of the check, `Write-CaseLeftovers`,
  `Stop-RunProcesses`, the pins and the dead-root walk, each pattern first shown to find its probe), L10
  a failed snapshot, L11 an orphan created before the window not reported, L12 a reused parent PID and a
  process older than a dead pinned root, and L13, a control, a root that runs ended and a decoy beside it
  not. L14 to L20 are E1.4-T01-S04's, above.
- **Every process a case plants is ended by the case, in its cleanup, through its own Process object,
  whether or not the case passed** (the architect's condition 1). **H02** reads every one, each WMI
  stand-in launcher among them, not alive at the end of the run, by its PID and the creation time the case
  read, through `Test-Alive`.
- **The plants `g01` to `g12` are in the file's plant table**, each one edit to `keeper-common.ps1`, run
  with `-Case 'L*'`. **A plant, and any code path, MUST NOT end a process that the case did not plant or
  that no root ties to it** (the architect's condition 2). A plant MAY change what `Get-CaseLeftovers`,
  which ends nothing, reports; it MUST NOT make `Stop-OwnTree` or `Stop-RunProcesses` end anything more.
  Checked plant by plant, as the file's plant table records:
  - `g01`, `g03`, `g08`, `g11` and `g12` change only `Get-CaseLeftovers`'s own snapshot or its class (b)
    test.
  - `g04-dead-root-from-min` and `g09-unpinned-dead-root-walked` change `Get-OwnTree`'s walk only when its
    caller is `Get-CaseLeftovers`; a stop path walks as the head does.
  - `g05`, `g06` and `g10` only take roots or pins away, so a stop path ends less.
  - `g02-possibly-ended` ends a possibly left behind process only when its PID and creation time are in the
    case's own planted list, `$script:plantedLeftovers`, which only the L cases set, and ends that process
    alone; `g07-claim-no-bound` ignores a claim's bound only for a process the case planted and still holds
    running (`$script:tracked`).
- **A dead pinned root's walk starts from the pin's own creation time**, to the tick, when a held pin
  makes it pinned (`Get-RootIdentity`'s `WalkFrom`), not from a record's time cut to the millisecond.
- **`Read-HostRecord`, in `keeper-hosts-common.ps1`, registers its record's root as `Read-Record` does**,
  so another host's holder is tied to the case, and pinned, while it runs.
- **The file prints one `Possibly left behind:` warning line in every run, by design** (from
  E1.4-T01-S04, in place of three): L14's orphan, whose parent was one of the run's own processes. Its
  count line counts the rest: L2b's holder (L05 asserts it), L3b's ping (L06 asserts it) and the console
  host of L3b's killed stub, L14 to L17's two ambient pings (L15 asserts the second) and their console
  hosts, and any other activity whose parent ended in a case's window.
- **Known gaps** (Q4, Q6, and from E1.4-T01-S04 G1 to G4), each needing more than the three properties:
  - **A launcher born through WMI that hangs before its claim is found by nothing**: its parent, a WMI
    host, runs, so it is a process of no case. Closing it needs the launcher to say who it is before its
    claim, which is the product's contract ([state.md, A holder's launch files](state.md#a-holders-launch-files),
    "The claim"), not a check's.
  - **A grandchild whose parent died unpinned is reported, never ended**: the dead parent is not in the
    snapshot and its PID is not known, so the chain to a root is broken. Closing it needs a sampler of the
    tree during the case, a second process read outside the `Get-CimInstance` stand-in.
  - **A claim is a root only when the case's watcher sees its launcher still running at its next look**,
    which comes every 100 ms and never sooner (R12, item 4). A launcher that exits before that look leaves
    its holder tied to the case only by its launch result or its record. In the keeper lane's run 762,
    `test-keeper.ps1`'s watcher pinned 27 of the 54 claims it kept.
  - **Concurrent activity on the laptop is counted, not warned** (from E1.4-T01-S04): another lane,
    another session or anything of Terry's that starts a process whose parent ends inside a case's window
    goes into the count line, and fails nothing. Before it, each was a warning line: a busy run printed
    149 such lines, against 14 in a quiet one.
  - **G1: a PID reused within one snapshot interval can tie an unrelated orphan.** A recorded process is
    not pinned (C11, Q6), so when it ends, an unrelated process takes its PID, starts a child and ends,
    all before the next snapshot, that child reads as tied. It costs a warning line, never an end.
  - **G2: a descendant born and gone between two snapshots is never recorded**, so its orphan is counted,
    not warned. There is no sampler (A12, Q6).
  - **G3: L2b's shape, a holder whose launcher was neither claimed nor pinned (Q4), is now counted with
    no line of its own**, which loses the signal its warning line gave.
  - **G4: a tied orphan is still never ended**, unless A12 ties it to a pinned root.

| File | What changed | Card |
|---|---|---|
| `conformance/keeper/keeper-common.ps1` | `AgentspaceTest.ProcessPin`; the case's watcher records each kept file's creation time and pins claims; `Register-OwnRoot` pins a root; `Get-RootIdentity` counts a held pin as pinned, so a pinned dead root is walked; `Register-ClaimRoot`; the window in `New-CaseHome`; `Get-CaseLeftovers` and `Write-CaseLeftovers`; `Stop-RunProcesses` runs and reports them | #0309 |
| `conformance/keeper/test-keeper-helpers-scope.ps1` | The WMI stand-in launcher, L01 to L13, H02 and the plants `g01` to `g12` (63 results in all) | #0309 |
| `conformance/keeper/keeper-hosts-common.ps1` | `Read-HostRecord` registers its record's root (`Register-RecordRoot`) | #0309 |
| `conformance/keeper/keeper-common.ps1` | `Update-CaseDescendants`, called by `Get-ProcessSnapshot` after a read that succeeded; `Get-CaseLeftovers` adds `Tied`; `Write-CaseLeftovers` warns a tied group with the new tail and counts the rest; `Format-CaseLeftoverCount` and `Write-CaseLeftoverCount` | #0392 |
| `conformance/keeper/test-keeper-helpers-scope.ps1` | L14 to L20 and the plants `g13` to `g21`; L05 and L06 count L2b's holder and L3b's ping; L10 shows a failed read changes no record, mark or count; L09 reads the recorder and the count writer | #0392 |
| The other 11 `test-*.ps1` files of the keeper lane | Each calls `Write-CaseLeftoverCount` once, just before its exit | #0392 |

### v1.0-T04-S01's cases and plants

**RFC 2119 keywords; the capitals are load-bearing.** This section describes the cases and plants at
`main` today, and what E1.0-T04-S01 shipped can be read in f2744fb (PR #216, #0306, D128). A missing
`-Host` is refused, a missing registry reads as no records, and `-Host swimcoach` is an ordinary host.

- **A case name that ends in `(plant <id>-<name>)` is a case that MUST fail on that plant**, and a
  plant's verdict is `scripts\plant-verdict.ps1`'s: every tagged case fails and no tagged case passes. A
  case with no tag proves no plant. The plants are
  [`conformance/operator/plants`](../conformance/operator/plants/README.md): one fault in one file
  each, made by one exact edit, made by `make-plants.ps1` and applied to a `git archive` of the head,
  never to a worktree. A crate test is read by its name from the masked `cargo test` output.
- **A tag MUST be shorter than 32 characters.** The live mask turns a run of 32 or more token characters
  that holds a digit and both letter cases into `<token>` (`scripts\live\mask.ps1`, rule 17), and
  `plant-verdict.ps1` reads masked output only, so a longer tag is never seen: `R1b`'s first tag was 33.
  **A case that no plant of the table can reach says `(no plant: <why>)`**, never a tag it cannot fail on.
  **A tag MUST open its own parentheses**, `(plant <id>-<name>)`: `plant-verdict.ps1` reads only that form,
  so a tag inside other words, such as `(step 1; plant ...)`, is never counted. Two were found that way.
- **`[control]` proves nothing.** The table below was checked rule by rule against the code: for each
  rule, the line its plant breaks is named, and a case is listed against it only when its run passes
  through that line.
- **The ids R1, R1b, R3, R6, R7, S1 to S9 and S2b are this story's own.** They are not the `R1` to `R15`
  of v0.08's connection cases of the lease CLI nor the `pl01` to `pl15` of the lease CLI's plants.
- **The plants that E1.0-T05-S01 (#0308) retired are not in the table.** Each planted into code that
  #0308 removed, so its patch no longer applies; [the plants' README](../conformance/operator/plants/README.md#retired-by-0308)
  keeps them, plant by plant, and a case that was tagged with one runs with the tag removed.

| File | What it holds | Plants |
|---|---|---|
| `conformance/operator/test-unmet-host-required.ps1` | The seven commands given no `-Host`, each refused with its own message (P4), exit 1, nothing on stdout, no call, nothing written, whatever the registry holds (swimcoach's record and a host, a registry that is not valid, which is never read, or none); the other command-line checks keep their messages and come first (`status -InstanceType x`, `grow -GiB 0`, `-Alias`, `-Platform` with no `-Host`, `provision`); help needs no host; `-All` on no records acts on no host; `-Host swimcoach` with no record is the no-host message; swimcoach's ordinary record is a host (alias `agentspace-host.swimcoach`, its own folder and stamp) | R1, R1b, R3 |
| `conformance/operator/test-unmet-host-commands.ps1`, `test-unmet-host-commands-all.ps1`, `test-unmet-commands.ps1` | A missing registry holds no host for any of the seven commands given `-Host swimcoach`, each refused with the no-host message, no call and no `hosts.json` written; `status -All` and `down -All` over it act on no host; swimcoach's ordinary record is a host like any other: `down -Host swimcoach` stops its instance and signs for `agentspace-host.swimcoach`, and a record with no instance ID has it read from its own stack, `agentspace-host-swimcoach` | R3 |
| `conformance/operator/test-unmet-guard.ps1` | A missing registry reads as no records, so the guard makes no AWS call at all; swimcoach's ordinary record is the first record of every registry the cases write as records, and the guard decides it as it decides any host's; a registry that is not valid (not JSON, or two records for one project) fails the run | R3 |
| `conformance/operator/test-unmet-host-retire.ps1` (X2) | `retire -Host swimcoach` is not refused by its name: the registry decides, and with no record there is nothing to retire; its `-Confirm` is checked as any project's is | R6 |
| `conformance/operator/test-unmet-host-deploy.ps1` (U4), `test-unmet-platform-deploy-sync.ps1` (W9), `test-unmet-host-deploy-registry.ps1`, `test-unmet-host-deploy-size.ps1` | A host's new stack is created with `SshPublicKey`, `SubnetId`, `VpcId`, `HostName=<its stack>`, `CaPublicKey` and `ImageId`, in that order, and `InstanceType` last when `-InstanceType` is given; an existing stack is updated with no override but `InstanceType`; a deploy over no registry is the no-host message and writes nothing | R3 |
| `conformance/operator/test-unmet-host-proxy-lookup.ps1`, `test-unmet-proxy-not-ready.ps1`, `test-unmet-platform-proxy.ps1`, `test-unmet-host-proxy-instance-id.ps1`, `test-unmet-proxy-steps.ps1` | A ProxyCommand given no argument is refused (no host or lease alias was given), over a valid registry and over a missing one, and makes no `hosts.json`; an alias no lease has, a ready lease whose host is not ready and a missing lease state file are refused, never sent to another host; an unreadable lease state file refuses every argument form; a registry with a record whose stack names another project is not valid; swimcoach's ordinary record is reached by `agentspace-host.swimcoach` like any host's | R3 |
| `conformance/operator/test-unmet-usage-help.ps1`, `test-unmet-platform-flag.ps1`, `test-unmet-host-commands-line.ps1` | The usage lines and help texts, byte for byte from the Help blocks of `docs/operator.md`; the accepted lines are given `-Host swimcoach`, and the system-folder cases are given a host | |
| `conformance/lease-cli/test-unmet-host-alias-bytes.ps1` (C3), `test-unmet-lease-platform-place.ps1` (M14), `test-unmet-no-capacity.ps1`, `test-unmet-sizes-pending.ps1` (Z15 to Z17) | No `hosts.json` is `no_capacity` for swimcoach at every size, and from v1.13 `unknown_project` with no entry in the list; a listed project over no registry is `pending` and writes its own record alone; swimcoach's ordinary record gives `HostKeyAlias agentspace-host.swimcoach`; a record whose stack names another project fails the lookup | R3 |
| `conformance/keeper/test-unmet-hosts-pass.ps1` (H2, H2c, H2d, H2e, H2f, H12, H30), `test-unmet-hosts-watch.ps1` (H15), `test-unmet-platform-holders.ps1` | No registry holds nothing for any lease (H2); swimcoach's ordinary record's holder is recorded in `board-holder.swimcoach.json`, its log is `board-holder-ssh.swimcoach.log` and its line ends in `host=swimcoach` (H2c), and no host's holder is recorded in `board-holder.json`, a leftover v0.06 one being ignored and left as it was (H30); a holder recorded in `board-holder.swimcoach.json` with no lease gets swimcoach's turn and is stopped (H2f); a registry that cannot be read, a record on another platform whose stack has no form of D91's among them, fails the pass (H12) | R3 |
| `scripts\test-retire-v10-box-record.ps1` | One case for each outcome of pin P7 and ruling R3: the record first, in the middle, last and alone; bytes kept (BOM, CRLF, indentation); the list with entries, empty, with whitespace and with swimcoach already there (the one-line output); every refusal; the 30 s `hosts.lock` wait; the `provision.lock` held and free; `.ssh` untouched; the read-back plant in a copy, the restore, the saved copies kept, and the exit-5 line that names the copies the files were put back to and says a rerun needs them removed (ruling R5), with swimcoach's entry added and already there; the shipped script's marker inert; the output holding no planted value or path. It runs the script as a child in a throwaway home under `target\writer\homes` and refuses a home equal to the starting profile before any child starts | S1 to S9, S2b |

The crate tests whose cases are labelled R3, the kept rule that a missing `hosts.json` reads as no
records, are in the driver-ec2 crate's `pending_by_size.rs`, `pending_place.rs`,
`pending_place_pending.rs` and `place_by_size.rs`; the hosts crate's `instance_type.rs`,
`instance_type_member.rs`, `last_success.rs`, `platform_registry.rs` and `read_registry.rs`; the
ssh-proxy crate's `proxy.rs`; and the sync crate's `deploy_records_type.rs`. The Held-by cells below
name the crate tests of R1, R1b, R6 and R7. The others E1.0-T04-S01 added or changed (the hosts crate's `placement.rs`, `host_key_names.rs` and
`names_and_paths.rs`; the keeper crate's `hosts_*.rs`; the keeper-files crate's `host_platform.rs`;
the driver-ec2 crate's `place.rs`, `pending_by_platform.rs`, `pending_check.rs` and
`pending_stable_alias.rs`) are cases of D128, and no plant reaches them since #0308. The sync crate's
`platform_deploy.rs` is a case of D128 too, and its only plant, `ds03-update-default`, is E1.0-T05-S02's.

The plants that stay, with the line each breaks and the cases that pass through it. R3, R6 and R7 plant
text that names swimcoach's host.

| Rule | Plant | The line it breaks | Held by |
|---|---|---|---|
| R1 | A missing `-Host` falls back to swimcoach | `cli.rs`, the last command-line check, after `retire`'s | The R1 cases of `test-unmet-host-required.ps1`; the operator crate's `r1_*` (`host_required.rs`) and `every_command_but_ca_and_guard_needs_host_or_all` (`cli.rs`) |
| R1b | The check comes before the other command-line checks | `cli.rs`, before the `-Alias` check | The R1b cases of the same file, every one but `deploy -InstanceType bad`, whose form is refused while the values are read, before every check the plant moves (no plant); the operator crate's `r1b_*` (`status -InstanceType x`, `grow -GiB 0`, `-Alias`, `-Platform` with no `-Host` keep their messages) |
| R3 | A missing file reads as a record of swimcoach's ready host | `registry.rs`, `read` | The R3 cases of the operator, lease CLI, keeper and ProxyCommand files (the keeper's H2 by its no-holder and no-record checks: its exit 0 holds with R3 too, so that check has no plant); the hosts crate's `a_missing_file_reads_as_a_registry_with_no_records`; the guard's `a_missing_registry_reads_no_hosts_and_makes_no_aws_call`; the operator crate's `r3_*` (`host_registry.rs`, `host_required.rs`) |
| R6 | `retire` refuses swimcoach's host | `cli.rs`, retire's check | X2's cases; the operator crate's `swimcoach_is_refused_by_no_name_and_its_line_is_decided_by_the_confirmation_alone` |
| R7 | The template's `HostName` has a default | `infra/agentspace.yaml` | The sync crate's `host_name_has_no_default_and_its_block_is_the_one_the_pins_give` (`template.rs`) and `the_new_parameters_default_and_neither_image_nor_host_name_has_one` (`embedded.rs`) |
| S1 | No check for a second run | The script's check of its copies | The second-run and the two copy-exists cases |
| S2, S2b | The registry or the list is rewritten compact instead of spliced | The script's writes | The bytes-kept cases |
| S3 | The add is skipped | The script's add | The add cases; the read-back case's exit-5 line |
| S4 | The add is made when the entry is there | The script's present check | The already-listed cases; the already-listed read-back case's exit-5 line |
| S5 | The script touches `~/.ssh` | The script's writes | The `.ssh` case |
| S6 | No restore after a failed read-back | The script's restore | The read-back cases, the two exit-5 lines included |
| S7 | A missing `projects.json` is made | The script's check 2 | The missing-list case |
| S8 | The output names a project | The script's output | The output case |
| S9 | The check of `provision.lock` is skipped | The script's check 6 | The held-`provision.lock` cases |

- **Two behavior changes beyond the pins are covered by a test each** (ruling R3 (b)): the driver's
  `place` takes `hosts.lock` for every project, shown by
  `place_takes_hosts_lock_for_every_project_and_leaves_its_file` (the driver-ec2 crate's `place.rs`; the
  lock's file is made by the first hold and never deleted), and the keeper's rotation of
  `board-holder-ssh.swimcoach.log` as a host's log, since the registry is not read when logs are rotated,
  shown by `each_hosts_holder_log_over_one_mib_is_rotated_in_the_order_of_its_name` and
  `a_hosts_log_is_rotated_even_when_the_registry_cannot_be_read` (the keeper crate's `hosts_one_pass.rs`).
- **Identifiers that still say box stay** (D144 C3 and C4: a story that renames identifiers is a story of
  its own). Each now names swimcoach's ordinary record or a host of any project, never a record of another
  kind: `New-BoxRecord` and `$script:IdBox` of `conformance/operator/host-commands-common.ps1`,
  `Get-HpHostsText`'s `-BoxId` of `host-provision-common.ps1`, `box_rec` of the operator crate's
  `tests/common/rig.rs`, and `BOX_RECORD` of the sync crate's `tests/platformcalls/mod.rs` and
  `tests/provision_success.rs`.
- **The sync crate's `tests/fixtures/template-5d88698.yaml`** is the template as it stood when v0.12-T03
  started, read by `template.rs`, and is kept as it was (pin P1): its `HostName` default is the
  baseline's. The operator crate's `platform_sync_commands.rs` checks that `deploy -Host swimcoach -Platform
  linux/amd64` names no call of swimcoach's `linux/arm64` stack, `agentspace-host-swimcoach`.

### v1.05-T01-S03's proof-of-life cases and plants

**RFC 2119 keywords again.** E1.05-T01-S03 (#0432; D153 F10, F11, F13; D156 T10, T11) rewrites
`conformance/keeper/test-unmet-keeper-idle.ps1` for the proof-of-life check, with the same three
stand-ins, `idle-operator-stub.cmd`, `idle-lease-stub.cmd` and `idle-ssh-stub.cmd`. **E1.08-T01-S03
(#0470; D171 G2, G5; D172 K3, K8) moves the check to a thread of its own and adds A15 to A17. Its
cases were then A1 to A17**, those of [keeper.md, Its conformance
cases](keeper.md#its-conformance-cases), with A8, A10, A12 and A17 as lettered parts and `-Case` taking a wildcard on a case's ID. **E1.13-T01-S04 (#0514; D191 I4, I5) adds A18 to A22**
([v1.13-T01-S04's cases and plants](#v113-t01-s04s-cases-and-plants)). **E1.15-T02-S02 (#0554; D206
W3) makes A7 into A7a to A7i and adds A23, so its cases are now A1 to A23**
([v1.15-T02-S02's cases and plants](#v115-t02-s02s-cases-and-plants)). **They replace I1 to
I39 and the plants `ki01` to `ki50`**, which tested the backstop of #0297 and #0353 that D153 F13
retired: the laptop's transcripts, the milestones copies, the warning, the gate, the resident cap
and `down`. Those cases, their sections in this page ("v1.0-T03-S01's idle backstop cases and
plants" and "v1.2-T03-S04's resident cases and plants") and their plant blocks are in git history,
in every commit before #0432's.

- **No registry is written**, so the keeper holds nothing and its passes do nothing; each case's
  keeper runs `-Watch -IntervalSeconds 1 -MaxPasses <n> -IdleIntervalSeconds 2`. A case that waits
  for a line or a call waits on it with a deadline, never a fixed sleep. **A15, A16, A17d and A17e
  alone write one, with swimcoach's host, and name an `-SshExe` that does not exist**, with both
  backoffs at 1 second, so each pass logs one `failed` line and starts nothing, and the case counts
  passes by those lines.
- **A keeper's end cuts its check short (D172 K8), so a case MUST NOT count on a check that starts a
  program to end within a number of passes.** A2, A3, A7b, A7c, A7f to A7i, A8b, A8c, A9, A13, A19 to A21 and A23 wait for a third
  `status -All`, which shows two whole checks, since a check starts only after the one before it
  ended, take what they read, and stop the keeper; their last group of calls MAY be part of a check.
  A4, A11 and A14 let a keeper end by `-MaxPasses`: their checks start no program, so each ends in
  milliseconds.
- **A stand-in hangs only when the case put a `.hang` file beside it for that call**
  (`status-all.hang`, `status-host-<project>.hang`, `release-<id>.hang`, `ssh-<alias>.hang`), until
  the case writes `go.txt` or for at least 150 seconds, past every bound of keeper.md. While it or a
  program it started runs, `held.txt` is held open, so a case sees by that file that a call is under
  way and that nothing of it is left.
- **Each stand-in records to `no-start.txt` whether `AGENTSPACE_NO_START` is `1`, unset or something
  else, never its value** (D171 G2).
- **As the real operator, the operator stand-in refuses a `status -Host` value that holds a period**,
  as the name of a host off `linux/arm64` does, with the real one's line and exit 2 (#0554; D206
  W3). So a keeper that gives it a host's name in place of the project cannot read that host.
- **A17 needs its keeper to end while a call hangs, so it judges only a keeper whose check reached
  that call.** A keeper that ended before it, as one can on a loaded laptop, is right to, and the case
  tries once more in a fresh home, with 35 passes in place of 15. Both counts end a keeper well inside
  the bound of the call that hangs. A keeper that reaches the call in neither try fails the case.
- **A17d and A17e then give a keeper that MUST NOT end yet 5 seconds to end.** No wait can replace
  that window: it can miss a fault under load, and never invents one.
- **The three seams name the stand-ins**, copied into the case's home, each checked to name a file
  that exists. **Each prints to the stream the real program prints to** (the operator's report to
  stderr, the lease CLI's document to stdout, ssh's remote output to stdout), records each call's
  time and raw argument text to a file of its own beside it and to an `order.txt` the three share,
  and exits with the code the case wrote beside it. **The ssh stand-in finds its answer by the
  alias, its ninth argument** since D156 T11's fourth `-o` pair (`%~9`; it was `%~7`). **A check
  asserts a call by its program, its every argument and its place in the order**, the arguments
  read from the raw text by the C runtime's rules. The ssh call is asserted as the ten arguments
  keeper.md names (A13).
- **The host's proof is the ssh stand-in's answer**: at most one time line, then at most one
  `alive <seconds>` line, then `read-ok`. **The recorded proof is the case's `leases.json`**: a
  lease's `created_at` or `touched_at`, relative to the real clock, or `keeper-common.ps1`'s fixed
  `2026-11-17T08:00:00Z`, long stale.
- **Every other keeper case's check starts no program** (#0432): `keeper-common.ps1`'s
  `New-CaseHome` names, for each of the three idle seams, a path in the case's `tripwire` folder
  that does not exist, so a keeper whose check finds the fixtures' stale ready lease writes
  `idle failed step=status` and starts nothing. Until #0432 those cases were inert because their
  home had no `.claude\projects`. The keeper crate's `tests/common` does the same for every run of
  the binary. The idle file names its stand-ins after `New-CaseHome`.
- **A case that shows that nothing happened (A4, A11) is followed by a control**: the same fixture
  changed so that an act is due, run by a second keeper. A control is named `(no plant: control)`
  and proves nothing about a plant.
- **The stand-ins never change `leases.json`**, so a keeper's later checks release the same leases
  again; a case that waits for a line reads `idle.log` and the calls at once when it is seen.
- **A14 alone starts the build's real lease CLI**, `lease touch <id>`, the program `AGENTSPACE_CMD`
  names or its default, resolved before the first case as the lease-cli lane resolves it, and run
  in the case's home with the case's environment, so its records are the case's `leases.json`.
  Its plant is the lease CLI's `kt1-touch-writes-nothing`, below. On Linux the same chain is two
  crate tests, as [keeper.md, Its conformance cases](keeper.md#its-conformance-cases) says.

**The plants.** Each is one edit to `crates/agentspace-keeper/src/idle.rs`, but ka21's, which is two,
the second in `watch.rs`, made in a `git archive`
of the head, never in a worktree, and proved there by `cargo test -p agentspace-keeper --lib`,
which MUST fail on it. A result line of the file carries the ids it MUST fail on.

| Rule | Plant | Edit | Results |
|---|---|---|---|
| A stale host's live leases are released (D153 F10) | `ka1-stale-kept` | `self.release(host, proof);` becomes `let _ = proof;` | A1, A5, A6 (beta), A7a, A7d (q), A7e, A8a, A10, A18 and A22 (beta) |
| A host's transcript time is proof, of any origin (D156 T10, S1) | `ka2-transcript-ignored` | `read.time` in the proof's array becomes `None` | A2, A7c, A13 |
| A host's proof file is proof (D156 T10, S1) | `ka3-alive-ignored` | `read.alive` in the proof's array becomes `None` | A1, A7a and A7e (`last=`), A3, A7b, A7f |
| A lease's `touched_at` is its recorded proof (D153 F11) | `ka4-touch-ignored` | `recorded_proof` reads `created_at` alone | A4 |
| The records come first (D156 T10, S2) | `ka5-records-not-first` | The stale filter keeps every host | A4, A11 (no stand-in started) |
| A resident lease is a lease like any other (D153 F10) | `ka6-resident-skipped` | `live_hosts` drops resident records | A5 |
| An unreadable host is left (D156 T10, S4) | `ka7-unreadable-released` | A failed read reads as no host proof | A6 (alpha), A7d (p), A7g, A7i, A23 |
| ssh sends `SetEnv=AGENTSPACE_NO_PROOF=1` (D156 T11) | `ka8-no-setenv` | The pair is removed from `SSH_OPTIONS`. The stand-in ssh finds the alias by its place, so it then answers no read | A7a, A7e, A13 (the ten arguments). Every case that needs a read fails too, unnamed: A1 to A3, A7a to A7c, A7e, A7f |
| A failed release skips the host's later leases (D156 T10, S7) | `ka9-release-goes-on` | `return;` after the failed release becomes `continue;` | A10a |
| Exit 3 counts as released | `ka10-exit3-fails` | `r.exit == 0 \|\| r.exit == 3` becomes `r.exit == 0` | A10b |
| A stopped host is judged by its records (D156 T10, S3) | `ka11-stopped-left` | `Reported::Stopped` `continue`s | A7d (q), A8a, A18 and A22 (beta) |
| An unreadable host leaves the others checked (D156 T10, S4) | `ka12-unreadable-ends-check` | `continue;` after a failed read becomes `return;` | A6 (beta), A7d (q) |
| A proof an hour old is stale (D153 F10) | `ka13-hour-inclusive` | `<` becomes `<=` in `fresh` | None: the crate's own test of the edge |
| A `status -All` that exits other than 0 or 1 leaves every stale host (D156 T10, S4; D191 I4) | `ka15-act-on-status-fail` | A report is judged whatever the exit code is | A20 |
| The ssh read's remote holds no `%`, so a batch stand-in can be given it (#0432's review) | `ka16-remote-percent` | The proof file's `stat` format is written `'alive %Y'` again | None here: the crate's own tests, `t13_the_remote_command_is_exact` and `the_ssh_reads_arguments_pass_cmd_quoting`, on every target. On Windows every Linux read through the stand-in then cannot start, so A1 to A3, A5, A6, A7e to A7g, A13 and A23 fail too, though no result line names it |
| A host's records are read again just before its first release (D156 T10, from #0432's review) | `ka17-no-reread` | The host's first read stands in for the second | None: the stand-ins cannot write `leases.json` while a check runs; the crate's own test `reread_a_touch_written_while_status_all_runs_keeps_the_host` |
| The ssh read is given `AGENTSPACE_NO_START=1` (D171 G2, D172 K3) | `ka18-no-start-missing` | The read's variables become none | A7a, A13 |
| No other program is given it (D172 K3) | `ka19-no-start-everywhere` | `run` gives it to every program | A1 (the lease CLI), A13 (the operator) |
| A check holds no pass (D171 G5) | `ka20-check-on-the-loop` | `start` waits for the check's thread | A15. A17's keepers then end late or at a bound too, though no result line of A17 names it |
| One check at a time (D171 G5, D172 K8) | `ka21-second-check` | `start` and `idle_due_at` pass over a check under way | A16 |
| The keeper's end ends a read at once (D172 K8) | `ka22-end-leaves-a-read` | `is_ending` is false | A17a, A17b, A17c |
| The keeper's end waits for a release (D172 K8) | `ka23-end-cuts-a-release` | The release is given the keeper's end | A17d, A17e |
| No program is started once the keeper is ending (D172 K8) | `ka24-end-starts-more` | `run`'s own test of the end becomes `if false {` | A17d |
| A `status -All` that exits 1 is judged host by host (D191 I4) | `ka25-exit1-fails-whole` | An exit of 1 fails the check whole | A18, A22 |
| A host with no `State` line is left (D191 I4) | `ka26-no-state-released` | Such a host reads as stopped | A18, A21 |
| An expired AWS sign-in judges no host (D191 I5) | `ka27-sign-in-unread` | The sign-in message is not looked for | A19 |
| An exit of 1 that names no host judges none (D191 I4) | `ka28-no-host-judged` | It is judged host by host | A9 |
| The read covers Codex's work too (D197 L1, L2) | `ka29-codex-unread` | `remote_command` reads Claude Code's transcripts and the proof file alone, as before #0524 | A7e, A13 |
| A running `windows/amd64` host is read (D206 W3) | `ka30-windows-left` | `platform_refused` does not take `windows/amd64` as a platform the keeper reads | A7a, A7b, A7c, A7d (p's line), A7h (the line), A7i |
| A running `linux/amd64` host is read (D206 W3) | `ka31-linux-amd64-left` | The same for `linux/amd64` | A7e, A7f, A7g |
| `status -Host` is given the project, never the host's name (D206 W3) | `ka32-host-name-passed` | It is given the host's name, which the stand-in operator refuses, so the host is left | A7a, A7b, A7c, A7d (p's line), A7e, A7f, A7g, A7i |
| A Windows host has its own read (D206 W3) | `ka33-linux-remote-to-windows` | A `windows/amd64` host is sent the Linux remote | A7a (the ten arguments) |
| A host the report gives another platform is left (D206 W3) | `ka34-platform-line-unread` | The `Platform` line is not compared | A7h |
| An answer with no `read-ok` line leaves the host (D156 T10, S5; D130 pin I9) | `ka35-no-read-ok-taken` | Such an answer reads as whole | A23 |
| A Windows transcript that cannot be read is said so (D122, D206 W3) | `ka36-unreadable-unnamed` | The read's exit 3 is not told apart | A7i (the line) |

**Each of ka18 to ka24 also fails tests of the crate on every target** (`idle_tests.rs`, its `mod
beside` and `mod sh`, and `watch_tests.rs`), each named in a comment above the test.

**ka25 to ka36 are patch files**, judged by the conformance lane
([holder-refused-plants.md](../conformance/keeper/holder-refused-plants.md)); what the crate's tests
show under them is not recorded here.

**The edits of ka1 to ka24, exactly** (ka1 to ka17 pinned against `idle.rs` as E1.05-T01-S03 commits
it, each applied alone to a `git archive` of that head; ka16 and ka17, and ka1's and ka9's old texts
as they are now, are from #0432's review; ka18 to ka24, and ka7's and ka12's texts as they are now,
are E1.08-T01-S03's, which applied all 24 the same way). Each block names its plant and file, then gives its old text, each line after a `-`, and
its new text, each line after a `+`, with the file's own indentation kept after the marker; a
plant with no `+` line deletes its old text, and ka21 has a block for each of its two edits. **Each edit's old text MUST be found once in the file
it names**, and each was, by the script that applied it. **A change of `idle.rs` that moves one of
these texts MUST change this block with it.** **ka14-windows-host-read is retired** (#0554): the
platform test it took out is gone. **ka25 to ka36 have no block here**: each is a patch
file in `conformance/keeper/plants/patches/`
([holder-refused-plants.md](../conformance/keeper/holder-refused-plants.md)).

`ka1-stale-kept`, crates/agentspace-keeper/src/idle.rs: check: a stale host is not released. Results: A1, A5, A6 (beta), A7a, A7d (q), A7e, A8a, A10, A18 and A22 (beta).

```
-            if !self.release(host, proof, now) {
-                return;
-            }
+            let _ = proof;
```

`ka2-transcript-ignored`, crates/agentspace-keeper/src/idle.rs: check: the host's transcript time is not read as proof. Results: A2, A7c, A13.

```
-[Some(recorded), read.time, read.alive]
+[Some(recorded), None, read.alive]
```

`ka3-alive-ignored`, crates/agentspace-keeper/src/idle.rs: check: the host's proof file is not read as proof. Results: A1, A7a and A7e (the line's `last=`), A3, A7b, A7f.

```
-[Some(recorded), read.time, read.alive]
+[Some(recorded), read.time, None]
```

`ka4-touch-ignored`, crates/agentspace-keeper/src/idle.rs: recorded_proof: a lease's touched_at is ignored. Results: A4.

```
-    let at = r.touched_at.as_deref().unwrap_or(&r.created_at);
+    let at = r.created_at.as_str();
```

`ka5-records-not-first`, crates/agentspace-keeper/src/idle.rs: check: no host is kept by its records before status -All. Results: A4 and A11 (no stand-in started).

```
-            .filter(|h| !h.recorded_ms.is_some_and(|r| fresh(now, r)))
+            .filter(|_| true)
```

`ka6-resident-skipped`, crates/agentspace-keeper/src/idle.rs: live_hosts: a resident lease is not live. Results: A5.

```
-    let live = leases.iter().filter(|r| match r.state.as_str() {
+    let live = leases.iter().filter(|r| !r.resident).filter(|r| match r.state.as_str() {
```

`ka7-unreadable-released`, crates/agentspace-keeper/src/idle.rs: check: an unreadable host reads as no host proof. Results: A6 (alpha's lease), A7d (p's lease), A7g, A7i, A23.

```
-                        Err(NoAnswer::Failed(reason)) => {
-                            self.failed(Step::Host, Some(&host.name), &reason);
-                            continue;
-                        }
+                        Err(NoAnswer::Failed(_)) => HostRead::default(),
```

`ka8-no-setenv`, crates/agentspace-keeper/src/idle.rs: SSH_OPTIONS: the SetEnv pair is not sent. Results: A7a, A7e, A13.

```
-    "-o",
-    "SetEnv=AGENTSPACE_NO_PROOF=1",
```

`ka9-release-goes-on`, crates/agentspace-keeper/src/idle.rs: release: a failed release goes on to the host's next lease. Results: A10a.

```
-                self.failed(Step::Release, Some(&host.name), &why);
-                return true;
-            }
-            released += 1;
+                self.failed(Step::Release, Some(&host.name), &why);
+                continue;
+            }
+            released += 1;
```

`ka10-exit3-fails`, crates/agentspace-keeper/src/idle.rs: release: exit 3 is a failed release. Results: A10b.

```
-                Ok(r) if r.exit == 0 || r.exit == 3 => None,
+                Ok(r) if r.exit == 0 => None,
```

`ka11-stopped-left`, crates/agentspace-keeper/src/idle.rs: check: a stopped host is left. Results: A7d (q), A8a, A18 and A22 (beta).

```
-                Reported::Stopped => HostRead::default(),
+                Reported::Stopped => continue,
```

`ka12-unreadable-ends-check`, crates/agentspace-keeper/src/idle.rs: check: an unreadable host ends the check. Results: A6 (beta), A7d (q).

```
-                        Err(NoAnswer::Failed(reason)) => {
-                            self.failed(Step::Host, Some(&host.name), &reason);
-                            continue;
-                        }
+                        Err(NoAnswer::Failed(reason)) => {
+                            self.failed(Step::Host, Some(&host.name), &reason);
+                            return;
+                        }
```

`ka13-hour-inclusive`, crates/agentspace-keeper/src/idle.rs: fresh: a proof exactly an hour old keeps its host. Results: none: the hour's edge is the crate's own test.

```
-    now_ms.saturating_sub(proof_ms) < PROOF_HOUR_MS
+    now_ms.saturating_sub(proof_ms) <= PROOF_HOUR_MS
```

`ka15-act-on-status-fail`, crates/agentspace-keeper/src/idle.rs: judged: a report is judged whatever status -All's exit code is. Results: A20.

```
-        1 if !hosts.is_empty() => Ok(hosts),
+        _ if !hosts.is_empty() => Ok(hosts),
```

`ka16-remote-percent`, crates/agentspace-keeper/src/idle.rs: remote_command: the proof file's stat format holds a percent sign again. Results: none here: the crate's tests t13_the_remote_command_is_exact and the_ssh_reads_arguments_pass_cmd_quoting.

```
-         {{ stat -c \"alive $(printf '\\045')Y\" /var/lib/agentspace/alive; \
+         {{ stat -c 'alive %Y' /var/lib/agentspace/alive; \
```

`ka17-no-reread`, crates/agentspace-keeper/src/idle.rs: release: the host's records are not read again before its first release. Results: none: the crate's test reread_a_touch_written_while_status_all_runs_keeps_the_host.

```
-        let current = match self.host_again(host, now) {
+        let current = match Ok::<_, ()>(Some(host.clone())) {
```

`ka18-no-start-missing`, crates/agentspace-keeper/src/idle.rs: read_host: the ssh read is not given `AGENTSPACE_NO_START`. Results: A7a, A13.

```
-        match self.read(&ssh, &args, SSH_ENV, SSH_BOUND) {
+        match self.read(&ssh, &args, &[], SSH_BOUND) {
```

`ka19-no-start-everywhere`, crates/agentspace-keeper/src/idle.rs: run: every program is given `AGENTSPACE_NO_START=1`. Results: A1 (the lease CLI), A13 (the operator).

```
-            env,
-            cwd: &self.setup.home,
+            env: if env.is_empty() { SSH_ENV } else { env },
+            cwd: &self.setup.home,
```

`ka20-check-on-the-loop`, crates/agentspace-keeper/src/idle.rs: start: the check has ended before it returns. Results: A15.

```
-            Ok(thread) => *locked(&self.thread) = Some(thread),
+            Ok(thread) => drop(thread.join()),
```

`ka21-second-check`, two edits. crates/agentspace-keeper/src/idle.rs: start: a check under way does not stop another. Results: A16.

```
-        if self.is_ending() || self.state() == IdleState::Running {
+        if self.is_ending() {
```

And crates/agentspace-keeper/src/watch.rs: idle_due_at: a check under way leaves the next one due.

```
-        IdleState::Running => return None,
+        IdleState::Running => None,
```

`ka22-end-leaves-a-read`, crates/agentspace-keeper/src/idle.rs: is_ending: a program's waits do not see the keeper's end. Results: A17a, A17b, A17c.

```
-    ending.is_some_and(|e| e.load(Ordering::SeqCst))
+    ending.is_some() && false
```

`ka23-end-cuts-a-release`, crates/agentspace-keeper/src/idle.rs: release: the keeper's end cuts a release short. Results: A17d, A17e.

```
-            let failure = match self.run(&cli, &args, &[], RELEASE_BOUND, None) {
+            let failure = match self.run(&cli, &args, &[], RELEASE_BOUND, Some(self.ending)) {
```

`ka24-end-starts-more`, crates/agentspace-keeper/src/idle.rs: run: a program is started though the keeper is ending. Results: A17d.

```
-        if self.ending.load(Ordering::SeqCst) {
+        if false {
```

**The lease CLI's `touch` and `touched_at`, and their plants** (E1.05-T01-S03, #0432; D153 F7,
F11; D156 T10). RFC 2119 keywords again. `agentspace lease touch` is
[lease-api.md, `agentspace lease touch`](lease-api.md#agentspace-lease-touch), and `touched_at`
is [state.md, What a recorded touch adds](state.md#what-a-recorded-touch-adds). Its cases are the
lease CLI crate's `commands/tests/touch.rs`, on every target, the lease-cli lane's
`conformance/lease-cli/test-lease-touch.ps1`, the record case of `test-lease-cmd-renew-release.ps1`,
which now expects `touched_at` as the renew's time, and the keeper's A14 above. **Each plant is one
edit to a file of `crates/agentspace-cli/src`**, made in a `git archive` of the head, never in a
worktree, each old text found once in its file, and proved there by `cargo test -p
agentspace-cli`, which MUST fail on it in the tests its row names: the crate's tests are the ones
that failed in E1.05-T01-S03's runs 292 to 298 at eb11a54, each with exit 101 and no build error.
Those runs stop at the library's tests, so `tests/lease_create.rs` and `tests/lease_renew.rs`, which
expect `touched_at` too, are not counted. A result line of a lane file,
or a crate test's comment, carries the ids it MUST fail on.

| Rule | Plant | Edit | Results |
|---|---|---|---|
| A touch writes the record's `touched_at` (D153 F11) | `kt1-touch-writes-nothing` | `touch.rs`: the write of `touched_at` is dropped | `touch_of_a_ready_lease_writes_touched_at_alone_and_leaves_the_other_lease_of_its_host`, `touch_replaces_an_older_touched_at`, `touch_of_a_pending_lease_writes_touched_at`, `touch_needs_no_home_when_the_state_folder_is_set`; `test-lease-touch.ps1`'s; keeper A14 |
| Only a live lease is touched; an expired one is not (lease-api.md, `touch`) | `kt2-touch-takes-expired` | `touch.rs`: `expired` passes the state check | `touch_of_an_expired_lease_is_invalid_state_and_changes_nothing`; `test-lease-touch.ps1`'s expired case |
| `create` writes `touched_at` as its `created_at` (D156 T10) | `kt3-create-no-touch` | `create.rs`: `touched_at: None` again | `create_writes_touched_at_as_created_at`, `no_command_prints_touched_at_though_the_record_holds_one`; `test-lease-touch.ps1`'s create case |
| `renew` writes `touched_at` as its time (D156 T10) | `kt4-renew-keeps-touch` | `renew.rs`: the write of `touched_at` is deleted | `renew_writes_touched_at_as_its_time`; `test-lease-touch.ps1`'s renew case, `test-lease-cmd-renew-release.ps1`'s record case |
| No output holds `touched_at` (D153 F7) | `kt5-touch-prints-touch` | `touch.rs`: the printed document gains `touched_at` after its check | `the_touch_document_has_no_touched_at`, `no_command_prints_touched_at_though_the_record_holds_one`, `touch_of_a_ready_lease_writes_touched_at_alone_and_leaves_the_other_lease_of_its_host`, `touch_of_a_pending_lease_writes_touched_at`; `test-lease-touch.ps1`'s document case |
| `release` keeps `touched_at` (docs/state.md) | `kt6-release-drops-touch` | `release.rs`: the release clears `touched_at` | `release_keeps_touched_at_and_adds_none`, `no_command_prints_touched_at_though_the_record_holds_one`; `test-lease-touch.ps1`'s release cases |
| A pending lease is live, and is touched (lease-api.md, `touch`) | `kt7-pending-refused` | `touch.rs`: only `ready` passes the state check | `touch_of_a_pending_lease_writes_touched_at`; `test-lease-touch.ps1`'s pending case |

**The edits of kt1 to kt7, exactly**, in the form of ka1 to ka24's above, pinned against the
files as E1.05-T01-S03 commits them. **A change of these files that moves one of these texts
MUST change this block with it.**

`kt1-touch-writes-nothing`, crates/agentspace-cli/src/commands/touch.rs: touch: the record's touched_at is not written.

```
-    next.leases[index].touched_at = Some(format_time(now));
+    let _ = (&mut next, format_time(now));
```

`kt2-touch-takes-expired`, crates/agentspace-cli/src/commands/touch.rs: touch: an expired lease passes the state check.

```
-    if state != "ready" && state != "pending" {
+    if state != "ready" && state != "pending" && state != "expired" {
```

`kt3-create-no-touch`, crates/agentspace-cli/src/commands/create.rs: record_of: create writes no touched_at.

```
-        touched_at: Some(format_time(now)),
+        touched_at: None,
```

`kt4-renew-keeps-touch`, crates/agentspace-cli/src/commands/renew.rs: renew: touched_at is kept as it was read.

```
-    next.leases[index].touched_at = Some(format_time(now));
```

`kt5-touch-prints-touch`, crates/agentspace-cli/src/commands/touch.rs: touch: the printed document holds touched_at.

```
-    Ok(doc)
+    let mut doc = doc;
+    doc["touched_at"] = next.leases[index].touched_at.clone().into();
+    Ok(doc)
```

`kt6-release-drops-touch`, crates/agentspace-cli/src/commands/release.rs: release: touched_at is cleared.

```
-            r.ssh = None;
+            r.ssh = None;
+            r.touched_at = None;
```

`kt7-pending-refused`, crates/agentspace-cli/src/commands/touch.rs: touch: a pending lease fails the state check.

```
-    if state != "ready" && state != "pending" {
+    if state != "ready" {
```

### v1.0-T03-S02's cases and plants

**RFC 2119 keywords again.** E1.0-T03-S02 (#0301; D131, "F1 for sizing from measured load, a floor of `m`
for 3 or more agents, a cap of 32, and `xs` for a resident lease") is built to the design writer's pins P1
to P8 and to the architect's ruling R3. The specs it follows are lease-api.md's Size table, Plan and the help
block for `lease create`, and driver.md's [What it supports](driver.md#what-it-supports) and
[Sizes and instance types](driver.md#sizes-and-instance-types), all written to D131 before the code.

- **The sizes a plan gets are F1's** (a quarter of a vCPU and 1 GiB for each agent, beside a base of a
  quarter of a vCPU and 4 GiB), with the floor and the cap: **1 or 2 agents at once `s`, 3 to 12 `m`, 13 to 28
  `l`, 29 to 32 `xl`, and more than 32 `plan_too_large`**, whose message still says `holds 32`. **No plan is
  ever sized `xs`**, and the smallest a plan gets is `s`. Every count a case asserts is written out from that
  table, never taken from a build.
- **`xs` is `c9g.large` on `linux/arm64` and `c8a.large` on `linux/amd64`, and `windows/amd64` has none**: a
  `create --size xs` there is `unsatisfiable` with `unsupported_size` whatever its registry holds. **One message
  serves every `unsupported_size`**, `Size '<size>' is not supported; v0 supports sizes s, m, l, xl and 2xl, and xs
  on linux/arm64 and linux/amd64.` (from v1.13, D193; `s, m, l and xl` until then), and the help's `--size` row and closing paragraph say the same of `xs`.
- **A case that a plant is meant to fail on names it, in the form `scripts\plant-verdict.ps1` reads**:
  `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, opening its own parentheses, each tag shorter than
  32 characters (the live mask hides a longer one). **A plant's verdict MUST be read with that script**: every case
  tagged with it fails, and none passes. **A tag MUST name only a plant its case fails on**, and a case that
  asserts a size by a count of agents takes its tag from `conformance/lease-cli/plan-size-plants.ps1`, a table
  written out from the plants below and not computed by a build.
- **`[control]` proves nothing.** The plant table below was checked rule by rule against the code of
  `crates/agentspace-plan/src/size.rs`, `crates/agentspace-driver-ec2/src/sizes.rs` and `reasons.rs` and
  `crates/agentspace-cli/src/help.rs`, at the story's head, 3f3c60b (`p17` at 455e161), as its review re-checked it: for each plant, the line its one
  edit breaks, and a case is listed against it only when the case's outcome changes through that line. **The
  counts a plan of 3 to 33 agents gets under each of `p1` to `p4` and `p15`, and the outcome of each driver case under
  each of `p6` to `p12`, `p16` and `p17`, were found by working the edit through the code's own arithmetic and rows
  (driver.md, "On a `ready` host") for every case below, before any tag was written.**
- **A plant that no case can see says so, below**: `p5` is no conformance case's. The plants are
  made, by their one edit each, from a `git archive` of the head and never in a worktree, as the plants of
  [v1.0-T04-S01](#v10-t04-s01s-cases-and-plants) are.

| File | What it holds | Plants |
|---|---|---|
| `conformance/lease-cli/test-plan-sizes.ps1` | The size a plan gets at D131's figures: the edges of each size (2 for `s`; 3, 4, 9 and 12 for `m`; 13 and 28 for `l`; 29 and 32 for `xl`) with a record ready at the size's type and with a platform no backend has; the busiest turn, the stories' peaks and the `after` graph's width, each rebuilt so that the width and the count of subagents or of direct entries give two sizes (a root and 11 subagents is 12 agents and `m`, 13 and `l` counted wrongly); the floor of `m` at 3 and 4 | `p1`, `p2`, `p3`, `p15` |
| `conformance/lease-cli/test-plan-sized-for.ps1` | `sized_for` in every state, with the plans at D131's sizes: the plan of the pending and `no_capacity` cases is 13 agents and `l`, which a host at `m` does not meet (12 are `m` now), and the plan of the platform and names cases is 3 or 4 agents and `m` | `p1`, `p2`, `p3`, `p15` |
| `conformance/lease-cli/test-plan-turn-ttl.ps1` | `--turn` and the TTL at D131's sizes: the main plan's 3-, 4- and 9-agent turns are `m` (the ready cases move to the project whose host is at `m`), the plan's `xl` turn is 29 agents (it was 17), and every result carries the tag of its count | `p1`, `p2`, `p4`, `p15` |
| `conformance/lease-cli/test-board-plan.ps1` | A board lease and the same plan through `--plan` give the same size: the 12-agent plan is `m`, the 3-agent turn `m`, the 2-agent turn `s`, a plan `plan_too_large` with size `xl`, each size now asserted for both leases | `p1`, `p3`, `p4`, `p15` |
| `conformance/lease-cli/test-plan-errors.ps1` | `plan_too_large` at the cap of 32 (32 fit, 33 do not), each such case tagged; the case of five turns of 21 agents is five turns of 29, since 21 is `l` now and the case asserts `xl` | `p2`, `p4` |
| `conformance/lease-cli/test-help.ps1` | The help blocks of the doc against the program's, the two v0.12 parts still byte for byte, and D131's three parts, the `--size` row and the closing paragraph (`p13`) and the `--plan` row of ruling R7 (no plant: `p13` leaves that row as it is), byte for byte, one check each, with the old size lines and the `--plan` row's old second line asserted gone (the `$old` list is kept as history) | `p13` |
| `conformance/lease-cli/test-unmet-sizes-place.ps1` | Z1 for `xs` on `c9g.large`; Z2's message and `xs --platform windows/arm64`; Z3 with `xs` placed at once on a held host at `s`, `m` and `l`; Z4x, a `c9g.large` host with a live `xs` lease refusing `s` and `m` | `p6`, `p8`, `p10`, `p11`, `p12`, `p14`, `p17` |
| `conformance/lease-cli/test-unmet-sizes-pending.ps1` | Z5 for a `c9g.large` host asked for `s` and an `s` host asked for `xs`; Z8 for `xs` on three types the map does not hold for `linux/arm64`, `c8a.large` among them; Z14 for a stored pending `xs` lease | `p10`, `p11`, `p12` |
| `conformance/lease-cli/test-unmet-lease-platform-create.ps1` | LP1 for `xs` on `linux/amd64` (`c8a.large`), with the tags of the `s` cases of `linux/amd64` and `windows/amd64` | `p7`, `p9`, `p11`, `p12` |
| `conformance/lease-cli/test-unmet-lease-platform-hosts.ps1` | X1 to X4: a `linux/amd64` host at `c9g.large` meets no size; a `c8a.large` host with a live `xs` lease answers `xs` ready and refuses `s`; `xs` placed at once on an `s` host, and pending, the host to be made smaller, when nothing holds it; `xs` on `windows/amd64` is `unsupported_size` with a ready record at `s` or `m` and with no registry | `p7`, `p11`, `p12`, `p14`, `p16` |
| `conformance/lease-cli/test-unmet-lease-platform-reasons.ps1` | M2 and M3 with the size message, `xs --platform windows/arm64` (the platform alone), and `windows/amd64 --profile agent-linux --size xs` (the profile, then the size) | `p11`, `p12`, `p14`, `p16`, `p17` |
| `conformance/lease-cli/lease-platform-common.ps1` | **No case**: the types of `xs` on the two Linux platforms, and the one message of `unsupported_size` | |
| `conformance/lease-cli/plan-size-plants.ps1` (new) | **No case**: the table of plants by count of agents and `Get-PspTag`, which the plan cases dot-source | |

The sizes of 2 to 33 agents at once, and the plants that change each, which `plan-size-plants.ps1` writes out
(a count not listed is changed by none of `p1` to `p4` and `p15`): 3 and 4 `p15`; 9, 10 and 11 `p1`; 12 `p1` and
`p3`; 13, 14 and 15 `p2`; 17 to 27 `p1`; 28 `p1` and `p3`; 29, 30 and 31 `p2`; 33 and more `p4`.

**The plants, with the line each breaks and the cases that pass through it** (file lines are those of
the working copy named above; each plant is one edit to one file, `p1`, `p4` and `p13` by several lines of it):

| Plant | The one edit | The line it breaks | Held by |
|---|---|---|---|
| `p1-old-footprint` | D73's four figures put back: `BASE_MILLIVCPUS` 0, `PER_AGENT_MILLIVCPUS` 500, `BASE_MIB` 0, `PER_AGENT_MIB` 2048 | `size.rs` lines 20, 24, 28 and 31: `holds` is 4, 8, 16 and 32, so 9 to 12 get `l` and 17 to 28 `xl` | Counts 9, 12 and 28 of `test-plan-sizes.ps1`'s edges and sizes, its tie, its root-and-11, its chain-and-ten and its diamond-and-eight; the 9-agent results of `test-plan-turn-ttl.ps1`; the two 12-agent results of `test-board-plan.ps1`. **24 cases** |
| `p2-no-base` | `BASE_MIB` 0 | `size.rs` line 28: memory holds as many agents as it has GiB, so with the vCPU term `holds` is 7, 15, 31 and 63, and 13 to 15 get `m`, 29 to 31 `l` | Counts 13, 14, 15 and 29 of `test-plan-sizes.ps1`; the 29-agent cases of `test-plan-turn-ttl.ps1` and `test-plan-errors.ps1`; the 13-agent pending and `no_capacity` plans of `test-plan-sized-for.ps1`. **14 cases** |
| `p3-edge-lt` | `<=` becomes `<` in the line that finds the first size that holds the agents | `size.rs` line 86: a size holds one agent fewer than it does, so 12 gets `l` and 28 `xl` | Counts 12 and 28, wherever they occur (the cases named for `p1` that carry `p3` as well). **9 cases** |
| `p4-no-agent-cap` | `MOST_AGENTS` removed from both its uses | `size.rs` lines 80 to 82, the early `None` for more than 32, and line 99, `.min(MOST_AGENTS)` (two edits to one file: with the first alone a count past 60 would keep the message `holds 32`, and so pass): 33 to 60 get `xl`, and the limit is `xl`'s 60 | Every `plan_too_large` case, of `test-plan-errors.ps1`, `test-plan-turn-ttl.ps1` and `test-board-plan.ps1`. **31 cases** |
| `p5-plan-below-s` | `xs` first in the plan's ladder | `size.rs` line 59 | **No conformance case** (see below): the crate's unit tests `the_ladder_starts_at_s` and `no_count_is_sized_xs_or_outside_the_ladder` |
| `p6-t-class` | `linux/arm64`'s `xs` type is `t4g.medium` | `sizes.rs` line 44: `c9g.large` is no type of the column, so a record there meets no size and the host is judged pending whatever holds it | The `xs` cases of `linux/arm64`: Z1's, Z4x's three. **4 cases** |
| `p7-arm-on-amd64` | `linux/amd64`'s `xs` type is `c9g.large` | `sizes.rs` line 54: `c8a.large` is unmapped on `linux/amd64`, and `c9g.large` is mapped there | LP1's `xs`; X1; X2's two. **4 cases** |
| `p8-not-latest-gen` | `linux/arm64`'s `xs` type is `c8g.large` | `sizes.rs` line 44, as `p6` with a Graviton 4 type | As `p6`. **4 cases** |
| `p9-intel-on-windows` | `windows/amd64`'s `s` type is `m8i.large` | `sizes.rs` line 65: `m8a.large` is unmapped on `windows/amd64`, so the host is pending | LP1's `s` on `windows/amd64`. **1 case** |
| `p10-xs-not-c9g` | `linux/arm64`'s `xs` type is `m9g.large`, the type of `s` | `sizes.rs` line 44: a `c9g.large` host is unmapped, and an `m9g.large` host is `xs` exactly, so it is ready for `xs` where it is pending (a resize down) | Z1's `xs`; Z4x's three; Z5's `xs` on an `m9g.large` host. **5 cases** |
| `p11-xs-after-s` | `SIZES` is `s`, `xs`, `m`, `l`, `xl`, the columns as they were | `sizes.rs` line 32: a size's place is its index, so `s` takes `xs`'s type and `xs` takes `s`'s, and `windows/amd64`'s `xs` is supported | The `s` and `xs` cases of every platform; Z4x's `s`; Z5's two; X2's two; X3's pending `xs`; X4's three; M3's `xs`. **18 cases** |
| `p12-xs-unsupported` | `size_place` finds no place for `xs` | `sizes.rs` line 75: `.position(|s| *s == size && *s != "xs")`, so `xs` is `unsupported_size` on every platform and no pending `xs` lease holds a host | Every case that expects `xs` met: Z1, Z2's `xs --platform windows/arm64`, Z3's three, Z4x's first, Z5's `xs`, Z8's three, Z14's two, LP1's `xs`, X1, X2's first, X3's two, and M2's `xs`. **20 cases** |
| `p13-help-no-xs` | The help's `--size` row and the closing paragraph put back to the text without `xs` | `help.rs` lines 65 and 66, and 83 and 84 (two edits to one file) | Every check of `lease create`'s help in `test-help.ps1`: the two flag forms, the six odd positions that name `lease create`, and D131's three checks. **11 cases** |
| `p14-msg-no-xs` | `unsupported_size`'s message without its `and xs on linux/arm64 and linux/amd64` | `reasons.rs` line 116 | Z2's three, M2's `xxl`, M3's `xs` and X4's three. **13 cases** |
| `p15-small-build-floor` | The floor of `m` for 3 or more agents removed | `size.rs` line 85, the `.skip_while(...)` line: 3 and 4 get `s` | Counts 3 and 4, wherever they occur. **69 cases** |
| `p16-xs-on-windows` | `windows/amd64` has a type for `xs`, `c8a.large` | `sizes.rs` line 64, the `None,` that opens `windows/amd64`'s column | X4's three; M3's `xs`. **5 cases** |
| `p17-size-all-platforms` | `.any(` becomes `.all(` in R7.1's check, the `None` arm of `size_unmet` in `reasons()` (the `(None, None)` arm from #0544) | `reasons.rs` line 123: a size on a platform that is not supported is `unsupported_size` unless every supported platform takes it, so `xs`, which `windows/amd64` lacks, gains `unsupported_size` beside `unsupported_platform` there; a request on a supported platform takes the `Some` arm and is not changed | Z2's `xs --platform windows/arm64` and M2's `xs --platform windows/arm64`, each in its two homes. **4 cases** |

**`p17` was added by E1.3-T03-S01 (#0375; D141 A9; R7.1 of #0318) and checked against the code at 455e161.** Its one definition is its exact edit in `conformance/lease-cli/plants/make-plants.ps1` (`-Plants p17`), and a patch of it MUST NOT be kept beside the script, since two forms of one plant can drift; the script makes it in a `git archive` extraction, which is built and run like the others. It is seen only through a request on a platform that is not supported with size `xs`, the one size a supported platform lacks (`sizes.rs`'s `windows/amd64` column has no type for `xs`; an unknown size such as `xxl` is unmet either way). A request for `xs` on `linux/arm64` takes the `Some` arm, and no case of that kind is changed by `p17`. Outside conformance, the crate's unit test `xs_on_an_unsupported_platform_lists_the_platform_alone` fails on it, and on Windows so do its `cfg(windows)` tests in `tests/place.rs` (two) and `tests/sizes.rs` (one), so a run of the crate's tests on the planted tree expects those failures.

**What no case sees.** `p5` puts `xs` first in the plan's ladder. At F1 `xs` holds 0 agents (its 4 GiB are the base),
so only `size_for(0)` would change, and no plan has fewer than 2 agents: the rule is the crate's unit tests'
(`the_ladder_starts_at_s`, and `no_count_is_sized_xs_or_outside_the_ladder`, which holds `size_for(n)` to `s`, `m`, `l`, `xl` or `None` for every `n` up to 200 and `size_for(0)` to `s`),
and no conformance case carries its id. The T class and latest-generation rules of `sizes.rs`'s map (nothing starting
with `t`, arm64 types in `c9g`, `m9g` and `r9g`, amd64 types in `c8a`, `m8a` and `r8a`, each type the cheapest that meets
its floors) are checked by that file's own tests over the spec table, and conformance sees them only through the
types it writes in registries: `p6`, `p8` and `p9` show that a type of a wrong class, generation or vendor is not
the one a host of the size is judged against, and no case reads a price.

**The runs.** The programs are `cargo xtask dist` of a `git archive` of the story's head, extracted outside the tracked tree
(`xtask` writes `target\dist` under the workspace's own folder whatever `CARGO_TARGET_DIR` says, so the extraction gives
it a folder of its own), and each file below ran through `scripts\heavy-gate.ps1` with every `AGENTSPACE_*_CMD` set to
a file of that `dist` that exists, the lease CLI, the operator, the keeper and the ProxyCommand. The `^FAIL`
counts are read case-sensitively from the gate's masked files.

| File | Results | Exit |
|---|---|---|
| `test-board-plan.ps1` | 245 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-help.ps1` | 35 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-plan-errors.ps1` | 301 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-plan-sized-for.ps1` | 50 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-plan-sizes.ps1` | 40 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-plan-turn-ttl.ps1` | 381 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-unmet-lease-platform-create.ps1` | 13 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-unmet-lease-platform-hosts.ps1` | 20 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-unmet-lease-platform-reasons.ps1` | 24 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-unmet-sizes-pending.ps1` | 39 PASS, 0 FAIL, 0 SKIPPED | 0 |
| `test-unmet-sizes-place.ps1` | 52 PASS, 0 FAIL, 0 SKIPPED | 0 |

These are the story's runner's counts on a `git archive` of its head, 3f3c60b, built inside the extraction: each file above as shown, and all 51 files of `conformance/lease-cli` and both of `conformance/schemas` at 0 FAIL, 4,180 PASS in all.

### E1.0-T05-S02's plants

**RFC 2119 keywords again.** E1.0-T05-S02 (#0303; D132, "a new host provisions at the default: a 20 GiB
root, and swap only after the bootstrap") is built to the architect's pins P1 to P6 and ruling Q1 for
v1.0-T05. Its cases are crate tests of `agentspace-sync` and `box/tests`, not conformance files: no
conformance case changed but the provisioning runs' step lists (below).

- **A case that a plant MUST fail carries its tag** in the form `scripts\plant-verdict.ps1` reads,
  `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, each tag shorter than 32 characters: in
  the `///` doc comment above a Rust case's `fn`, and in a comment of a Python case's body. **Neither
  `cargo test` nor `unittest` prints a doc comment or a comment**, so
  `conformance/new-host/plants/tag-results.ps1` reads a run's masked output and the planted tree's own
  sources and writes one `PASS`, `FAIL` or `SKIPPED` line per case with its tag, and the verdict is
  `plant-verdict.ps1`'s over that file: at least one tagged case fails, and none passes.
- **The plants are `conformance/new-host/plants/patches`**, made by `make-plants.ps1` there and applied to a
  `git archive` of the head extracted outside every worktree, never to a worktree
  ([its README](../conformance/new-host/plants/README.md)).
- **`[control]` proves nothing.** The table below was checked rule by rule against the code of the
  story's working copy: for each plant, the line its edit breaks, and a case is listed against it only
  when the case's outcome changes through that line. A case MAY fail on a plant it does not carry, and the
  verdict counts that failure as untagged.
- **The provisioning runs' step lists gained `resync done`** after `bootstrap done` in
  `conformance/operator`'s `test-stable-alias-place.ps1`, `test-unmet-host-provision-place.ps1`,
  `test-unmet-host-provision-size.ps1`, `test-unmet-host-provision-start.ps1`,
  `test-unmet-host-provision-success.ps1`, `test-unmet-host-provision.ps1` and
  `test-unmet-sync-patch-wait.ps1`. **The cases that assert a provisioning run's every call** (the
  resize case of `test-unmet-host-provision-size.ps1`, the new host's and the box's runs of
  `test-unmet-host-provision.ps1`, and `Get-ProvisionWant` of `test-unmet-sync-patch-wait.ps1`) expect,
  after the bootstrap's ssh, the resync's start and wait (two `ec2 describe-instances`) and `sync`'s
  calls again, its patch wait included, and `host-provision-common.ps1`'s `Get-HpPatchWaitProblems`
  takes `-Waits 2` for such a run, 1 by default as every other caller has it. They carry no tag.

| Plant | The edit | The line it breaks | Held by |
|---|---|---|---|
| `ds01-default-8` | `RootVolumeGiB`'s `Default: 20` made `Default: 8` | `infra/agentspace.yaml` line 33 | `template.rs`'s `root_volume_defaults_to_20`; `embedded.rs`'s `the_new_parameters_default_and_neither_image_nor_host_name_has_one`, which reads the carried template. **2 cases** |
| `ds02-min-20` | `MinValue: 8` made `MinValue: 20` | `infra/agentspace.yaml` line 34 | `root_volume_keeps_its_minimum_of_8`; the carried template's check, as for `ds01`; `nothing_of_the_template_but_user_data_was_taken_away_or_changed`, whose kept baseline lines hold `    MinValue: 8`. **3 cases** |
| `ds03-update-default` | `Existence::Update` passes `RootVolumeGiB=20`, then `InstanceType` when given | `crates/agentspace-sync/src/deploy.rs` line 273, the update arm of `host_stack_keyed` (the box's `box_stack` is not planted) | `host_deploy.rs`'s five `*_is_updated_with_no_parameter`; `platform_deploy.rs`'s five update cases; `src/tests.rs`'s `instance_type_comes_last_on_a_create_and_alone_on_an_update`, `an_existing_stack_is_updated_with_no_parameter_and_reads_no_file`, `a_run_gives_its_deploy_the_type_of_the_largest_pending_size` and `a_new_stack_on_another_platform_gets_its_image_parameters_and_type`, whose last part is an update; and from v1.15 `an_update_to_a_gpu_type_asks_the_hosts_zone_first_in_the_hosts_region`. **15 cases.** From v1.15 it also fails every result of `test-gpu-host-type.ps1` and `test-gpu-host-zone.ps1` whose run reaches an update's `cloudformation deploy`, 22 results that carry no tag of it ([v1.15-T01-S02's](#v115-t01-s02s-cases-and-plants)) |
| `ds04-wait-removed` | The gate's five lines removed | `box/system/install.sh` lines 440 to 444 | `SwapBeforeBootstrap`'s `test_no_marker_starts_only_the_readings`, `test_no_marker_warns_once_on_stderr`, `test_no_marker_writes_nothing`, `test_no_marker_leaves_an_unlisted_root_file`, `test_no_marker_replaces_no_listed_file_of_another_size`, `test_a_folder_at_the_marker_is_not_the_marker` and `test_the_marker_lets_the_next_run_make_it`. **7 cases** |
| `ds05-wait-always` | The gate moved before the "already there" test, line 425 | `install.sh` line 425: a host as pinned, or one whose settings need putting right, is warned with no marker | `test_no_marker_with_swap_as_pinned_says_already_there`, `test_no_marker_puts_a_listed_files_settings_right`. **2 cases** |
| `ds06-wait-after-rm` | The gate moved after the unlisted file's `rm`, before line 459's `df` | `install.sh` line 452's `rm` runs with no marker | `test_no_marker_leaves_an_unlisted_root_file`. **1 case** |
| `ds07-wait-stdout` | The gate's warning sent to stdout (`2>&1`) | `install.sh` line 442 | `test_no_marker_warns_once_on_stderr`, `test_a_folder_at_the_marker_is_not_the_marker`, `test_the_marker_lets_the_next_run_make_it`, each of which asserts an empty stdout. **3 cases** |
| `ds08-marker-e` | `[ ! -f ... ]` made `[ ! -e ... ]` | `install.sh` line 441: a folder at the marker's path counts | `test_a_folder_at_the_marker_is_not_the_marker`. **1 case** |
| `ds09-marker-early` | The marker's command moved before line 51's Rust step | `box/bootstrap.sh` line 97: the last command is `df -h /` | `BootstrapMarker`'s `test_the_marker_is_the_bootstraps_last_command` and `test_install_sh_reads_the_path_the_bootstrap_writes` (the path is the last command's last word). **2 cases** |
| `ds10-marker-path` | The marker written at `/var/lib/agentspace/bootstrap-done` | `bootstrap.sh` line 97 | All three `BootstrapMarker` cases. **3 cases** |
| `ds11-marker-nosudo` | The marker's command without `sudo` | `bootstrap.sh` line 97 | `test_the_marker_is_the_bootstraps_last_command`, `test_the_marker_is_written_exactly_as_pinned`; the path check reads the same path and passes. **2 cases** |
| `ds12-no-resync` | The `resync` step's statements removed: from E1.2-T03-S01 (#0350) its `Quieted`, its install warnings' hook (the copy's path, the line and unread callbacks and the `InstallWatch` over them) and `log_resync_end`'s call of `sync_key_watching` (D138 S1, ruled a third time), one `match` before it | `crates/agentspace-sync/src/provision.rs` lines 798 to 819 | `provision.rs`'s `a_run_resyncs_after_its_bootstrap_and_before_its_record`, `a_failed_resync_is_logged_and_the_host_is_still_recorded_ready`, and the step-order cases `a_new_hosts_run_records_it_creating_then_ready_and_runs_every_step_in_order` and `a_ready_hosts_run_writes_only_the_attempt_at_its_start_and_keeps_ready_throughout`. **4 cases**; every other test of a run's own lines fails on it untagged |

**What no case sees.** That the marker is written as root, mode 0644, on a real host, and that `resync`
makes the swap file on a real new host, are a live check's: no case reaches a host. A `windows/amd64`
run's `resync` is a second Windows `sync`, which installs no swap file.

### E1.2-T01-S03's cases: `up` and the provisioning lock, and `-InstanceType`'s family

**RFC 2119 keywords again.** E1.2-T01-S03 (#0348, carrying #0342 and #0314) adds three files and
changes two, built to D138's rulings O1 and O2. No common file changes, so no other file's count
changes.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-up-provision-lock.ps1` | O1, once for `agentspace-operator up` and once for the ProxyCommand's `up`: a stopped or stopping host whose `provision.lock` is held is not started, with exit 1, nothing on stdout, the one held-lock message on stderr, one `ec2 describe-instances` and no other AWS call, no ssh or scp, `hosts.json` unchanged and the lock still held; a lock that cannot be tried (a folder at its path) is `agentspace: Cannot take <path>: <error>.` for the operator and the caller's "Could not reach the host" line for the ProxyCommand; a free lock, its file missing or present, starts the host as before, holds nothing and creates neither the file nor the host's folder; a running host with the lock held is unchanged; another project's held lock starts the host. **18 cases** | [operator.md, up](operator.md#up), step 1a; [Starting a host and waiting for it](operator.md#starting-a-host-and-waiting-for-it) | #0342 |
| `conformance/operator/test-provision-start-under-lock.ps1` | O1's other half: `provision -Host agentspace` for a `ready` host whose instance is stopped exits 0, makes `ec2 start-instances` once with its own `provision.lock` held at that call, and logs `start done` and `run done` and no `run failed`, so the shared start step tries no lock. **1 case** | [operator.md, provision](operator.md#provision), step 5; [Starting a host and waiting for it](operator.md#starting-a-host-and-waiting-for-it) | #0342 |
| `conformance/operator/test-instance-type-class.ps1` | O2: `deploy -InstanceType` refuses a type of the form whose family is not one of its platform's latest-generation C, M and R families (`c9g`, `m9g`, `r9g` on `linux/arm64`, given or by default; `c8a`, `m8a`, `r8a` on `linux/amd64` and `windows/amd64`), T class and older generations among them, with exit 1, one line naming the platform and its families, no AWS call and nothing written; `up`, `status` and `grow` given `-InstanceType` report that it applies to `deploy` alone, whatever its value; with the host's lock held the refusal still comes first; an accepted type reaches the AWS stand-in as before. **42 cases** | [operator.md, Command line](operator.md#command-line), the `-InstanceType` bullets and the table of usage errors | #0314 |
| `conformance/operator/test-unmet-host-deploy-size.ps1` | Changed: the type no size maps to, passed through as it is (D67), is now `m9g.metal-24xl`, which O2 accepts on the default platform, in place of `m7i.metal-24xl`, which O2 refuses. The case's purpose is unchanged | [operator.md, deploy](operator.md#deploy) | #0314 |
| `conformance/operator/test-unmet-host-deploy.ps1` | Changed: its accepted type is `m9g.metal-24xl` in place of `m7i.metal-24xl`, for the same reason | [operator.md, deploy](operator.md#deploy) | #0314 |

- **Each of the story's plants MUST fail its file, and the base MUST pass it:** `up`'s try
  removed from the operator, then from the ProxyCommand (each fails its own path's held and
  untriable cases); the refusal turned off (every held stopped and stopping case on both paths);
  the try added to the shared start step (`test-provision-start-under-lock.ps1`); the platform
  ignored (every `linux/amd64` and `windows/amd64` case of `test-instance-type-class.ps1`); and the
  family check moved before the check that `-InstanceType` applies to `deploy` alone (the order
  cases, and `test-unmet-host-commands-line.ps1`'s `status` cases with values of the form). The PR
  carries each plant's counts.
- **Not shown here:** a real host's start refused while a real provisioning run holds its lock,
  which is a live check's, since no case reaches a host.

### E1.2-T03-S01's cases and plants

**RFC 2119 keywords again.** E1.2-T03-S01 (#0350, carrying #0325) is built to D138 S1 and its
rulings for #0350, the third of which (architect, 2026-12-05) replaced the second's line-by-line
reading of the resync's install stderr and ruling 4's drain: **the operator MUST NOT read a
child's stderr through a pipe**. Each warning the resync's `sync` gives reaches `provision.log` as
`resync warning reason=<message>`, as first built. `install.sh` writes each `install.sh: warning: `
line to its stderr as before and also appends it to `/var/lib/agentspace/install-warnings`, which
it empties as its first action and whose write failure never changes its exit status; after the
resync's install exits 0, the operator copies that file back with one plain `scp` and logs each
such line as `resync warning reason=<the rest of the line>` before `resync done`, or, when the copy
or its read fails, the one line `resync warning reason=The install's warnings could not be read
back from the host.` A failed install, a `windows/amd64` host and every `sync` but a provisioning
run's resync make no copy, and every ssh's streams, the install's included, are inherited.
`agentspace-run` and `agentspace-operator-api` gain no watched ssh. Its cases are crate tests and
`box/tests` cases, and conformance cases in `conformance/operator/test-unmet-resync-warnings.ps1`
(`warnings`, `unread`, `install-fails`, `arguments` and `crlf`, each over a whole provisioning
run), with `host-provision-common.ps1`'s stand-in `scp` giving a download the class `download`
and creating its local file, empty or holding a rule's `file` text, or writing nothing when it
exits non-zero. The cases that assert a provisioning run's every call (`Get-ProvisionWant` of
`test-unmet-sync-patch-wait.ps1`, the new host's run of `test-unmet-host-provision.ps1` and the
resize case of `test-unmet-host-provision-size.ps1`) expect the resync's one read-back `scp`
after its install and before its patch wait, and step 6's `sync` none. The conformance cases
carry no plant tag, and the new file is expected to fail against the installed operator until
the story is installed. It changed
the text `ds12-no-resync` plants, so `make-plants.ps1` and `patches/ds12.patch` were remade for it
([E1.0-T05-S02's plants](#e10-t05-s02s-plants)).

- **A case that a plant MUST fail carries its tag** as `(plant <name>)` or `(plants <name>,
  <name>)`, in the `///` doc comment above its `fn` (Rust) or in the comment that opens its body
  (Python), each tag shorter than 32 characters. **These tags lack the `<id>-` prefix** the other
  stories' plants carry (`ds12-no-resync`); a verdict reads them by the names below.
- **`[control]` proves nothing.** The table was checked rule by rule against the code at the story's
  head: for each plant, the line its edit breaks, and a case is tagged with it only when the case's
  outcome changes through that line. A case MAY fail on a plant it does not carry, and the verdict
  counts that failure as untagged. A plant's verdict is its tagged cases failing and none of them
  passing.
- **The cases marked Windows are in `#![cfg(windows)]` files** and run on the laptop alone; on
  `linux/arm64` the plant's other cases, where it has any, hold it. **A plant whose cases are all
  Windows** is run at the pull request's Windows check.
- **The pipe's plants are removed** with the code they broke: `resync-passthru-broken`,
  `passthru-held`, `resync-wait-eof`, `poll-only-when-idle`, `line-sent-split`,
  `resync-watch-unwired` and `resync-watch-in-step6`. `resync-swap-not-logged` is rewritten to the
  read-back's code.

| Plant | The edit | The line it breaks | Cases it MUST fail |
|---|---|---|---|
| `resync-warn-dropped` | `Quieted::warning` writes no log line | `crates/agentspace-sync/src/provision.rs` line 68 | `provision.rs`'s unit tests `a_resyncs_warnings_are_logged_before_resync_done_in_order`, `a_resyncs_warning_is_logged_before_resync_failed` and `a_resync_warning_with_control_characters_is_masked_as_every_reason_is`; `tests/patch_wait_hosts.rs`'s `a_resyncs_warning_reaches_the_log_before_resync_done_and_is_not_printed` (Windows). **4 cases**; `a_resyncs_warnings_are_not_printed` fails on it untagged |
| `resync-warn-printed` | `Quieted::warning` also calls `self.say.warning(person)`, its log line kept | `provision.rs` line 68 | `a_resyncs_warnings_are_not_printed`; `a_resyncs_warning_reaches_the_log_before_resync_done_and_is_not_printed` (Windows). **2 cases** |
| `resync-swap-not-logged` | `log_install_warning` writes no line | `provision.rs` line 862 | `the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not`, `non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read` and `an_install_warning_with_control_characters_is_masked_as_every_reason_is`; `tests/provision.rs`'s `the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done` (Windows). **4 cases** |
| `rb-none` | `install_step` makes no read-back: its `if let` that calls `read_back_warnings` is removed | `crates/agentspace-sync/src/syncing.rs` lines 430 to 432 | `the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not`, `the_read_back_is_one_scp_with_exactly_its_arguments_after_the_install`, `a_failed_copy_logs_the_one_unread_line_and_the_resync_is_done`, `an_scp_that_cannot_start_logs_the_one_unread_line`, `a_copy_that_cannot_be_read_logs_the_one_unread_line`, `a_stale_local_copy_is_removed_before_the_copy_and_never_read`, `non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read` and `an_install_warning_with_control_characters_is_masked_as_every_reason_is`; `tests/provision.rs`'s `the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done`, `only_the_resyncs_install_is_followed_by_one_scp_back_and_its_copy_is_removed` and `a_failed_read_back_logs_the_one_unread_line_and_the_run_goes_on`, `tests/platform_provision.rs`'s `a_linux_amd64_runs_resync_copies_its_warnings_back_once` and `tests/patch_wait_hosts.rs`'s `the_read_backs_warning_comes_before_the_resyncs_patch_wait_warning` (Windows). **13 cases** |
| `rb-unread-silent` | A failed copy or read calls no `unread`: `None => {}` | `syncing.rs` line 458 | `a_failed_copy_logs_the_one_unread_line_and_the_resync_is_done`, `an_scp_that_cannot_start_logs_the_one_unread_line`, `a_copy_that_cannot_be_read_logs_the_one_unread_line` and `a_stale_local_copy_is_removed_before_the_copy_and_never_read`; `a_failed_read_back_logs_the_one_unread_line_and_the_run_goes_on` (Windows). **5 cases** |
| `rb-after-failed-install` | The read-back runs before the install's check, so it copies back whatever the install's exit | `syncing.rs` lines 426 to 432 | `a_failed_install_copies_nothing_back`; `tests/provision.rs`'s `a_failed_resync_is_logged_and_the_host_is_still_recorded_ready` (Windows). **2 cases** |
| `rb-in-step6` | Step 6's `sync` is given the hook too, through `sync_key_watching` | `provision.rs` line 782 | `the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done`, `only_the_resyncs_install_is_followed_by_one_scp_back_and_its_copy_is_removed`, `tests/platform_provision.rs`'s `a_linux_amd64_runs_resync_copies_its_warnings_back_once` (two copies back, not one) and `tests/patch_wait_hosts.rs`'s `the_read_backs_warning_comes_before_the_resyncs_patch_wait_warning` (step 6's read-back adds a `resync warning` line) (Windows). **4 cases, all Windows** |
| `rb-all-lines` | `log_install_warning` logs every line, the rest after the prefix or the whole line | `provision.rs` lines 861 to 863 | `the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not` and `non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read`; `the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done` (Windows). **3 cases** |
| `rb-copy-kept` | The local copy is not removed after it is read: `read_back_warnings`'s last `remove_if_there` is removed | `syncing.rs` line 460 | `the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not`; `only_the_resyncs_install_is_followed_by_one_scp_back_and_its_copy_is_removed` (Windows). **2 cases** |
| `rb-stale-read` | A stale local copy is not removed before the `scp`: `read_back_warnings`'s first `remove_if_there` is removed, so a copy an earlier run left is read as this run's when the `scp` writes none | `syncing.rs` line 449 | `a_stale_local_copy_is_removed_before_the_copy_and_never_read`. **1 case** |
| `rb-cr-kept` | `warning_file_lines` keeps the carriage return before a line feed: `lines.push(line)` in place of `lines.push(line.strip_suffix(b"\r").unwrap_or(line))` | `syncing.rs` line 478 | `the_copied_file_is_split_into_lines_as_pinned` and `non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read`. **2 cases**; no whole-run crate case serves a CRLF copy, since the stand-in's `download=` text drops a `\r` before a line feed, and the conformance `crlf` case, which carries no tag, shows it over a whole run |
| `is-not-emptied` | `install.sh` does not empty the file at its start: its `install -D -m 0644 /dev/null "$install_warnings"` line is removed | `box/system/install.sh` line 41 | `box/tests/test_agentspace_install.py`'s `test_a_pre_filled_file_is_emptied_by_a_run_with_no_warning`, `test_the_file_is_made_mode_0644_with_its_folder`, `test_an_environment_run_empties_it_too`, `test_a_cloudwatch_run_with_no_warning_empties_it` and `test_with_neither_seam_variable_the_install_stops_at_the_ca_check`. **5 cases** |
| `is-not-appended` | `warn()` does not append: its append line is removed | `install.sh` line 47 | `test_a_warning_is_appended_byte_for_byte_as_printed`, `test_two_warnings_are_appended_in_order_byte_for_byte` and `test_a_cloudwatch_warning_is_appended_byte_for_byte_as_printed`. **3 cases** |
| `is-write-fatal` | `warn()`'s append failure is not silenced: `printf '%s\n' "$1" >>"$install_warnings"` alone | `install.sh` line 47 | `test_a_file_that_cannot_be_written_changes_neither_the_exit_nor_stderr`. **1 case** |

- **Not shown here:** that a real host's swap warning reaches a real run's log through a real
  `scp`, and that the file is owned by root on a real host, are a live check's. That only the
  resync's `sync` is given the hook is shown by the Windows cases alone, since every Linux test of
  a whole provisioning run stops before step 6.

### v1.05-T01-S01's cases and plants

**RFC 2119 keywords again.** E1.05-T01-S01 (#0429; D153 F1 and F2, D156 T4 to T7) adds one lease
CLI file, `test-lease-ready-means-running.ps1`, with the cases K1 to K8 of
[driver.md, Conformance cases for v1.05](driver.md#conformance-cases-for-v105), and the plants
`rr1` to `rr14`, `rr14` being X8's in `conformance/operator/test-unmet-host-retire.ps1`. **The installed v1.4 programs fail it**, since they answer a first lease on a
`ready` host `ready` at once and know no `--wait`; **a v1.05 build MUST pass every result line.**
From v1.05 a `ready` record alone answers a project's first lease `pending` (D153 F1), so **every
earlier case that expects `ready` at once from a seeded `ready` record seeds the harness's holder
lease** beside it, and changes nothing else. No earlier assertion is loosened beyond leaving the
holder out of a count.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-lease-ready-means-running.ps1` | K1 to K8, each naming its plant | [driver.md, Conformance cases for v1.05](driver.md#conformance-cases-for-v105) | #0429 |
| `conformance/lease-cli/plants/make-ready-plants.ps1` and the plants README, changed | No case: the plants `rr1` to `rr14`, one edit under `crates/` each, written against 633bb26 and 57df72c, and `rr14` against `retire`'s step 5 in the operator | As above | #0429 |
| `conformance/lease-cli/harness.ps1`, changed | No case of its own: `Add-ConformanceHolderLease`, `Get-ConformanceHolderIds` and `Remove-ConformanceHolderLeases`, and `Add-ConformanceReadyHost` seeding the holder unless `-NoHolder` ([The harness](#the-harness)) | [driver.md, On a `ready` host](driver.md#on-a-ready-host), row 3 | #0429 |
| `conformance/lease-cli/lease-check-support.ps1`, changed | No case of its own: `New-CcReadyLease` seeds the holder in the state folder its lease is made in | As above | #0429 |
| `test-home-userprofile.ps1`, `test-unmet-unknown-driver.ps1`, `test-unmet-include-message.ps1`, `test-unmet-no-ca.ps1`, `test-unmet-failed-create-cleanup.ps1`, `test-create-get.ps1`, `test-resident.ps1`, `test-lease-concurrency.ps1` and `test-board-plan.ps1`, changed | Each count of the lease state file's records leaves the holder out by its ID, and no more | As above | #0429 |
| `test-list.ps1`, changed | The holder removed with the registry before the lists are made, so every list is as before | As above | #0429 |
| `test-plan-sizes.ps1`, `test-plan-turn-ttl.ps1`, `test-stable-alias-lease-commands.ps1`, `test-lease-alias-file.ps1` and `test-unmet-host-alias-bytes.ps1` (C3, C4), changed | A holder beside each `ready` record whose first lease is expected `ready` | As above | #0429 |
| `test-plan-sized-for.ps1`, changed | A holder in the labs whose lease is expected `ready` or `unsatisfiable` by row 5; none in the `pending` lab (row 6) | As above | #0429 |
| `test-unmet-lease-platform-create.ps1` (M1, M15, LP1), `test-unmet-lease-platform-hosts.ps1` (M7's second case) and `test-unmet-lease-platform-place.ps1` (M4's first case, M12's second, M13), changed | A holder on each platform whose first lease is expected `ready`; the cases that expect `pending` are as they were | As above | #0429 |
| `test-unmet-sizes-place.ps1` (Z1, Z3, Z4, Z4x, Z7, Z13, L1, L2), `test-unmet-sizes-pending.ps1` (Z9's `ready` rows, Z12's row 3, Z14's other state folder) and `test-unmet-no-capacity.ps1` (its `ready` rows), changed | A holder where a lease is expected `ready`; Z7 and L1 remove it once their first lease is made, so their later `pending` and `no_capacity` steps are as they were; Z13's is in the second state folder | As above | #0429 |
| `conformance/operator/test-unmet-proxy-not-ready.ps1` and `conformance/operator/test-unmet-host-alias-file.ps1`, changed | A holder beside the `ready` record whose lease the case makes `ready` | As above | #0429 |
| `conformance/operator/test-unmet-host-retire.ps1` (X8), changed | A holder seeded once `retire` waits for the delete, past its step 4, its only read of the lease state file, so a record that kept its `instance_type` would answer `ready` by row 3a; the case's assertions are as they were, and its first case and X4's check of the registry at the first call carry the plant `rr14-retire-keeps-type` | [operator.md, retire](operator.md#retire), step 5; [driver.md, On a `ready` host](driver.md#on-a-ready-host), rows 2 and 3 | #0429 |

- **The holder's driver is `conformance-holder`, a name no driver has.** It changes no other
  answer, by the four premises of [driver.md, Conformance cases for
  v1.05](driver.md#conformance-cases-for-v105): a live `ready` lease of any driver holds the host
  ([driver.md, On a `ready` host](driver.md#on-a-ready-host), row 3); the stable alias chooses the
  EC2 driver's leases only; nothing renews or releases it; and `list` and `get` of it neither fail
  nor warn on its unknown driver, since `get` asks a driver only for a `pending` record and `list`
  asks none.
- **A case that expects `pending` by row 2, row 6 or a held lock, or `unsatisfiable`, is given no
  holder**: the `test-unmet-pending-*` files, `test-unmet-lease-platform-reasons.ps1`,
  `test-unmet-state-duplicate-id.ps1` and the rest of `test-unmet-host-retire.ps1` are unchanged.
  **X8 is given one, though it expects `pending` by row 2**: without it, a `retire` that left the
  record's `instance_type` would answer row 3b, `pending` with no run while `retire` holds
  `provision.lock`, which X8 asserts, so the fault would pass.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the
  EC2 host, and not run there.

### v1.05-T02-S01's cases and plants

**RFC 2119 keywords again.** E1.05-T02-S01 (#0430; D153 F3, D158 U1 to U7) adds two files, the lease
CLI's `test-release-stop.ps1`, cases J1 to J7, and the operator's `test-unmet-host-down-unleased.ps1`,
cases J8 to J13, with the plants `sp1` to `sp17` and `su1` to `su14`
([driver.md, Conformance cases for v1.05's stop](driver.md#conformance-cases-for-v105s-stop)).
**The installed v1.4 programs fail both**, since a release asks no stop and `down` knows no
`-Unleased`; **a v1.05 build MUST pass every result line.** From v1.05 a release of a project's last
live lease on a `ready` record asks the one stop, so **every earlier case that releases it MUST name
a stand-in for the stop or leave a holder lease beside**: the harness's tripwire fails a case that
starts it.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-release-stop.ps1` | J1 to J7, each naming its plant | [driver.md, Conformance cases for v1.05's stop](driver.md#conformance-cases-for-v105s-stop) | #0430 |
| `conformance/operator/test-unmet-host-down-unleased.ps1` | J8 to J13, each naming its plant | [operator.md, down](operator.md#down) | #0430 |
| `conformance/lease-cli/plants/make-stop-plants.ps1` and the plants README, changed | No case: the plants `sp1` to `sp17` (the EC2 driver) and `su1` to `su14` (the operator), one edit under `crates/` each, written against E1.05-T02-S01's own commit | As above | #0430 |
| `conformance/operator/host-commands-common.ps1`, changed | No case of its own: the stand-in `aws` logs, with each call, whether the lease state lock was held (`llHeld`), beside the `provision.lock`'s `plHeld`, so J8 shows that `down -Unleased` holds the first and not the second at its call | [state.md, The order of the locks](state.md#the-order-of-the-locks) | #0430 |
| `conformance/lease-cli/test-unmet-sizes-place.ps1` (L1), changed | L1 removes the holder after its first create, so its two releases give back the project's last live lease on a `ready` record; they now name a stand-in of their own, and a new result shows the one stop. The later create's count of the first stand-in's starts is as it was | [driver.md, The last release's stop](driver.md#the-last-releases-stop) | #0430 |
| `conformance/lease-cli/test-unmet-pending-get-list-release.ps1` (C15), changed | The arm whose host record is `ready` with no `last_attempt_at` asks the one stop, with the first four arguments `down -Host agentspace -Unleased`; its other three arms, a `creating` record, no `hosts.json` and a `hosts.json` that is not valid, start nothing, as before. Its other releases leave a second pending lease or fail with `internal` | As above | #0430 |
| `crates/agentspace-cli/tests/pending_binary.rs` (the release of a pending lease; Windows) | Expects the one stop, `down -Host agentspace -Unleased -Quiet`, in place of nothing started; `hosts.json` and the lease record are as before | As above | #0430 |

- **No other case changes.** The cases that release a lease on a `ready` record seed the holder
  (`Add-ConformanceReadyHost` and `New-CcReadyLease`), so a live lease is left and no stop is asked;
  `test-unmet-pending-create-long.ps1` and the rest of `test-unmet-pending-get-list-release.ps1`
  leave a second pending lease or fail before the stop. The keeper's cases stand in for the lease
  CLI.
- **Some results of both files have no plant of their own** and say why in their tag, since
  `scripts\plant-verdict.ps1` refuses a plant that any case tagged with it passes. Which leases are
  live is decided by the code `status` and the guard share, so one edit of it fails their cases
  too, and the crate tests show it; the others are controls, or results that each plant near them
  leaves passing, such as a refused stop under `su6` or the `get` after J7's held lock under
  `sp16`.
- **J5 has two arms, and only the second carries `sp14`** (the Windows runner's finding at
  2615231). A foreign alias file fails the driver's `check_release`, which the CLI asks before it
  writes the record `released` and before the driver's release step, so `sp14`, an edit of that
  step, never runs there, and that result says `(no plant: ...)`. A file in the lease's folder
  held open with no sharing fails the release step itself after the record is written `released`,
  as `test-unmet-release-partial.ps1` makes a release fail part way, so no live lease is left and
  only D158 U3 keeps the stop from being asked: that result MUST fail under `sp14`.
- **One plant has no case at all and is caught by a Rust test alone**: `sp3`, the stop asked
  when the lease state file cannot be read (the CLI reads the file before it asks the driver).
  `su14`, `-Unleased` of a host with no record succeeding and saying nothing, had none either until
  E1.08-T02-S04, whose J19 and J21 fail under it, beside the operator crate's
  `unleased_for_a_host_with_no_record_fails_as_down_does`.
- **The lane runs only on Windows**, so these files were parse-checked, alias-checked and checked
  for undefined commands on the EC2 host, and not run there. Every plant was caught by a Rust test
  of its crate on `linux/arm64`.

### v1.08-T01-S01's cases and plants

**RFC 2119 keywords again.** E1.08-T01-S01 (#0468; D171 G1, G2 and G9, D172 K1 to K5) adds one operator
file, `test-proxy-start-needs-lease.ps1`, with the plants `sl1` to `sl11` below, changes two files
that start a stopped host through the ProxyCommand, and changes the `down` help text in two more. **The installed v1.07 programs fail the new file**,
since the ProxyCommand starts a stopped host whatever the leases say; **a v1.08 build MUST pass every
result line.** From v1.08 the ProxyCommand starts a stopped or `stopping` host only for a live lease
([operator.md, A host starts only for a live lease](operator.md#a-host-starts-only-for-a-live-lease)), so
**every case that starts a stopped host through the ProxyCommand with `AGENTSPACE_NESTED` unset MUST
hold a live lease of the host's project and platform**, or set `AGENTSPACE_NESTED`.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-proxy-start-needs-lease.ps1` | A stopped host through its host alias with no live lease (no lease state file, and only a released and an expired lease), not started, exactly one line, exit 1, nothing on stdout, no `ec2 start-instances`, no `ec2 wait`, no Session Manager call and no tunnel; the same for a `stopping` host, with no `ec2 wait`; a lease released while the `ec2 wait` runs, through the host alias and through the lease's own alias, the refusal last on stderr; a `pending` lease started; a lease state file that is not valid refused with its own line, and with `AGENTSPACE_DIAGNOSTIC` set still last; `AGENTSPACE_NO_START` set beside `AGENTSPACE_NESTED` and a live lease, alone, set to `yes`, with a `stopping` host, set and empty, and set with a running host, which is reached; `AGENTSPACE_NESTED` set starting with no lease state file; a live lease of another platform alone, and of another project alone; the controls, a running host reached with no lease and with a lease state file that is not valid, and a live `ready` lease starting a stopped host through the host alias and through its own alias; the token push's ssh carrying `AGENTSPACE_NO_START=1` and a person's `up` push not | [operator.md, A host starts only for a live lease](operator.md#a-host-starts-only-for-a-live-lease) | #0468 |
| `conformance/operator/test-unmet-push-nested.ps1`, changed | Case 3, a current stamp, a stopped host and the ProxyCommand, now seeds a live lease of swimcoach's project and removes the lease state file after its check, so the other cases are as they were; what it checks, the one `The host is ready.` and no push, is unchanged | [operator.md, What the laptop sends](operator.md#what-the-laptop-sends) | #0468 |
| `conformance/operator/host-commands-common.ps1`, changed | No case of its own: a step of the stand-in `aws`'s scenario MAY name `moveFrom` and `moveTo`, and the stand-in renames the first over the second before it answers, which is how a case ends a lease while `ec2 wait` runs; the stand-in `ssh` logs, with each call, whether `AGENTSPACE_NO_START` is `1`, as `noStart`, and never its value | [operator.md, The test seam](operator.md#the-test-seam) | #0468 |
| `conformance/operator/test-unmet-usage-help.ps1` and `test-unmet-platform-flag.ps1`, changed | No case of their own: the `down` help block each holds says that a connection starts the host again only while a lease of its project on its platform is live | [operator.md, down](operator.md#down) | #0468 |

**The plants.** Each is one edit of one file under `crates/`, kept as
`conformance/operator/plants/patches/sl1.patch` to `sl11.patch` and made by `make-plants.ps1` there
([the plants' README](../conformance/operator/plants/README.md#the-v108-start-gate-plants)). The new file
is run against each, and `scripts\plant-verdict.ps1` reads the run. **A result is tagged with every plant
that makes it fail, and with no other**, as `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, so
a planted run MUST show an untagged `FAIL` count of 0 beside the tagged count below, and a plant that a
result tagged with it passes is refused. A result no plant reaches says `(no plant: <why>)`.

| Plant | File, under `crates/` | The edit | Results tagged with it, which MUST fail | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| `sl1-no-lease` | `agentspace-ssh-proxy/src/gate.rs` | No live lease still allows the start | 7: the two stopped ones with no live lease, the `stopping` one, the two of a release during the wait, the other platform's and the other project's | `no_live_lease_starts_nothing_and_waits_for_nothing` and 6 more of `gate.rs`; the program's test |
| `sl2-after-wait` | `agentspace-box/src/wait.rs` | The gate is not asked after the wait for `stopped` (#0467) | 2: the release during the wait, through each alias | `a_stopping_instance_refused_after_the_wait_is_not_started` and 1 more of `wait.rs`; `a_lease_released_while_the_host_stops_starts_nothing` and 1 more of `gate.rs`; the program's test |
| `sl3-pending` | `agentspace-ssh-proxy/src/gate.rs` | Only a `ready` lease counts as live | 1: the `pending` lease | `a_live_lease_starts_the_host_pending_included` and 1 more of `gate.rs` |
| `sl4-unreadable` | `agentspace-ssh-proxy/src/gate.rs` | A lease state file that cannot be read allows the start | 2: the file that is not valid, without and with `AGENTSPACE_DIAGNOSTIC` | `lease_records_that_cannot_be_read_start_nothing` and 1 more of `gate.rs` |
| `sl5-no-start-nested` | `agentspace-ssh-proxy/src/gate.rs` | `AGENTSPACE_NESTED` is looked at before `AGENTSPACE_NO_START` | 1: the two variables set together | `no_start_refuses_whatever_the_leases_and_nested_say`; the program's test |
| `sl6-push` | `agentspace-ssh-proxy/src/lib.rs` | The push's ssh does not carry `AGENTSPACE_NO_START` | 1: the token push's ssh | `the_token_pushs_ssh_may_not_start_the_host` |
| `sl7-nested` | `agentspace-ssh-proxy/src/gate.rs` | `AGENTSPACE_NESTED` does not skip the lease read | 1: the nested connection with no lease state file | `a_nested_connection_starts_its_host_and_reads_no_lease`; the program's test |
| `sl8-wait-first` | `agentspace-box/src/wait.rs` | The gate is not asked before the wait, so a refusal waits first | 2: the `stopping` host with no live lease, and with `AGENTSPACE_NO_START` | `a_stopping_instance_refused_before_the_wait_does_not_wait` and 2 more of `wait.rs`; 5 of `gate.rs`; the program's test |
| `sl9-platform` | `agentspace-ssh-proxy/src/gate.rs` | A live lease of the project on another platform counts | 1: the other platform's lease | `a_live_lease_on_another_platform_starts_nothing` |
| `sl10-project` | `agentspace-ssh-proxy/src/gate.rs` | A live lease of another project on the platform counts | 1: the other project's lease | `a_live_lease_of_another_project_starts_nothing` |
| `sl11-no-start` | `agentspace-ssh-proxy/src/gate.rs` | `AGENTSPACE_NO_START` is ignored entirely | 4: it alone, set to `yes`, beside `AGENTSPACE_NESTED`, and with a `stopping` host | `no_start_refuses_whatever_the_leases_and_nested_say`; the program's test |

- **"The program's test"** is `the_program_starts_a_host_only_for_a_live_lease` of
  `agentspace-ssh-proxy/tests/start_gate.rs`, which runs the built program and stops at its first failure.
  A test of `gate.rs` or `wait.rs` is one of that file's own. `agentspace-ssh-proxy/tests/proxy.rs` holds
  the same cases for Windows alone, and its comments name their plants.
- **`sl11` is the plant of the results of `AGENTSPACE_NO_START` alone**: `sl5` reaches the variable only
  beside `AGENTSPACE_NESTED`, so without `sl11` those results would have no plant.
- **7 of the 23 results have no plant**: each is a control, which every plant leaves passing.
- **A case whose condition cannot be set up MUST fail and say so**: a stand-in `aws` that was never
  called, or never read the instance's state, is a `FAIL`, never a pass for lack of a call.
- **No earlier case besides `test-unmet-push-nested.ps1`'s third starts a stopped host through the
  ProxyCommand with `AGENTSPACE_NESTED` unset and no live lease.** The other ProxyCommand files set
  `AGENTSPACE_NESTED`, answer only a `running` instance, or refuse before any start.
- **The lane runs only on Windows**, so the new file was parse-checked, alias-checked and checked for
  undefined commands on the EC2 host, its pure judging function was run there, and its `aws` stand-in's
  rename step was run there; no case was run. Every plant was caught there by the Rust tests above, and
  each planted tree compiles for `x86_64-pc-windows-msvc`. The 21 results that need no token push were
  also judged there by a throwaway script, not committed, on the `linux/arm64` program built with no
  plant and with each plant but `sl6`: each failed under exactly the plants its tag names.

### v1.08-T01-S02's cases and plants

**RFC 2119 keywords again.** E1.08-T01-S02 (#0469; D171 G4, D172 K6, K7) makes a `touch` and a
`renew` of a `ready` lease on a Linux host make one bounded ssh connection to the host, once the
record is written and the lease state lock is free ([lease-api.md, `touch`](lease-api.md#agentspace-lease-touch),
[`renew`](lease-api.md#agentspace-lease-renew), [Concurrency and
atomicity](lease-api.md#concurrency-and-atomicity)). **The installed v1.07 programs fail
`test-lease-reach.ps1`**, since they start no ssh; **a v1.08 build MUST pass every result line.**
Every file that touches or renews a ready Linux lease and expects it to succeed now names a quiet
ssh stand-in ([The harness](#the-harness)), **so a case that starts an ssh it named no stand-in for
fails the file's `Remove-ConformanceHome` result.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-lease-reach.ps1` | 30 results with a CA and 17 without (the renew cases SKIPPED), each naming its plant; from v1.15, 33 and 20 ([v1.15-T02-S03's cases and plants](#v115-t02-s03s-cases-and-plants)) | [lease-api.md, `touch`](lease-api.md#agentspace-lease-touch), [`renew`](lease-api.md#agentspace-lease-renew) | #0469 |
| `conformance/lease-cli/harness.ps1`, changed | No case of its own: the ssh tripwire, the stand-in helpers and `Enable-ConformanceQuietSsh`, and the `Remove-ConformanceHome` result for a started tripwire | [The harness](#the-harness) | #0469 |
| The 15 lease CLI files that opt in (the list in [The harness](#the-harness)), changed | One line each after `New-ConformanceHome`, and no result added or removed | As above | #0469 |
| `conformance/keeper/test-unmet-keeper-idle.ps1` (A14), changed | A14 names its own quiet stand-in, and has one result more | [keeper.md, The idle backstop](keeper.md#the-idle-backstop) | #0469 |
| `conformance/lease-cli/plants/patches/rh1.patch` to `rh12.patch` | No case: the plants below, one edit under `crates/` each, written against E1.08-T01-S02's own commit | As above | #0469 |

**The plants** (one edit each; a result's tag names the plants it MUST fail under). The last column
is the results tagged with the plant, and others MAY fail as its collateral: under `rh1`, every other
result that needs the touch's ssh to start, `rh2` the same for the renew, and under `rh7` the
warning-line results as well.

| Plant | The fault | The results tagged with it |
|---|---|---|
| `rh1-touch-no-ssh` | `touch` never starts the ssh | The touch's start-once and arguments results, and A14's start |
| `rh2-renew-no-ssh` | `renew` never starts the ssh | The renew's start-once and arguments results |
| `rh3-lock-held` | The ssh runs before the lease state lock is freed, in both commands | The two lock results: a touch of another lease waits for the lock for 30 seconds and fails |
| `rh4-nested-left` | `AGENTSPACE_NESTED` is left in the ssh's environment | The two `AGENTSPACE_NESTED` results |
| `rh5-no-proof-left` | `AGENTSPACE_NO_PROOF` is left in the ssh's environment | The two `AGENTSPACE_NO_PROOF` results |
| `rh6-no-warning` | A host that cannot be reached gives no warning line | Every warning-line result: exit 255, cannot be started and hangs, for each command |
| `rh7-failure-fails` | A host that cannot be reached fails the command (it panics in place of warning) | Every document result of a failing ssh: exit 255, cannot be started and hangs, for each command |
| `rh8-no-bound` | The 90 seconds is never checked | The two hang results: the harness's timeout of 240 seconds ends the command in place of the bound |
| `rh9-pending-reached` | A `pending` lease is reached, at an alias made from its project and ID | The pending touch's no-start result |
| `rh10-windows-reached` | Retired by v1.15, which reaches a `windows/amd64` lease: the patch is removed | None |
| `rh11-arguments` | `-o ClearAllForwardings=yes` is left out | The two arguments results |
| `rh12-tree-left` | At the bound only the ssh itself is ended, not its process tree | The two child-process results: the stand-in's own child is still running |

- **The cases that carry no plant of their own** say why in their tag: the quiet successes' empty
  stderr, the refused touches and renews that start none, the two-warning order of a renew whose
  stable alias could not be written, and the state file's check. No edit of `rh1` to `rh12` changes
  what they see, except as the table says.
- **The hang takes the real 90 seconds, and the two hangs run at the same time**, each as a
  background job with a harness timeout of 240 seconds, so the file's run is about 100 seconds
  longer than the rest of it, not 190. **The stand-in's child is found by process ID and start time
  together**, since a process ID alone can be reused, and one still running after the command ended
  is ended by the check and fails its result.
- **A renew of a `windows/amd64` lease is shown by M15 and not here**: from v1.15 its home has a
  quiet stand-in, and M15 counts its starts and reads its arguments.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the EC2
  host, and not run there. Their runs, plants included, are the turn's Windows runner's.

### v1.08-T02-S04's cases and plants

**RFC 2119 keywords again.** E1.08-T02-S04 (#0478; D175 K14) makes every `down -Unleased` past its checks of
the command line add one line to `release.log` as it ends, `<UTC time> host=<host name> <text>`
([state.md, The release log](state.md#the-release-log), [operator.md, down](operator.md#down)), and adds
cases J14 to J22 to the operator's `test-unmet-host-down-unleased.ps1`, with the plants `ul1` to `ul13`.
**A build older than this story's fails J14 to J19**, since it writes no such line; **a v1.08 build
MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-host-down-unleased.ps1`, changed | J14 to J22 below, each naming its plants, read from the log's bytes; no earlier result is weakened, and one of J10 and one of J11 now name `ul7` too | [operator.md, down](operator.md#down) | #0478 |
| `conformance/operator/plants/patches/ul1.patch` to `ul13.patch`, `make-plants.ps1` and the plants README | No case: the plants below, one edit under `crates/` each, written against E1.08-T02-S04's own commit | As above | #0478 |
| `conformance/lease-cli/plants/make-stop-plants.ps1` and its README, changed | No case: `su1`, `su2`, `su6`, `su7` and `su14` written again for the code that moved, with the same faults, and the J14 to J22 results each `su` plant fails | [operator.md, down](operator.md#down) | #0478 |

| Case | What it shows |
|---|---|
| J14 | A stop EC2 accepted adds `stop accepted`, on each of the three platforms by the host's own name, and with `-Quiet` after the `stop asked` line that is there, which stays as it was |
| J15 | A live lease adds `stop not made reason=<why>` with the words of the stderr line: `ready` and `pending` on `linux/arm64`, and `pending` on `windows/amd64` |
| J16 | A held `provision.lock` adds the same with its own words, on `linux/arm64` and `windows/amd64` |
| J17 | An expired sign-in, a refusal by AWS and a refusal of two lines each fail the command as before and add `stop failed reason=<message>`, the second line's break written `?` |
| J18 | A lease state file that is not valid, and one missing from a state folder that is there, fail the command as before and add its own message |
| J19 | A host with no record, and a host registry that is not valid, do the same |
| J20 | With `release.log` a folder, a stop is still made, a stop not made still says so, and nothing is written in the folder |
| J21 | A missing state folder is not made for the line |
| J22 | Plain `down`, `down -All` and three usage errors of `-Unleased` write no line |

**In each, the exit code, stdout, stderr and the AWS calls are judged too**, and are what they were before the
line existed. A failure reason names the difference and MUST NOT quote a line of the log, which can hold a path.

**The plants.** Each is one edit of one file under `crates/`, kept in
`conformance/operator/plants/patches/` and made by `make-plants.ps1` there ([the plants'
README](../conformance/operator/plants/README.md#the-v108-stop-line-plants)). **A result is tagged with every
plant that makes it fail, and with no other**, so a planted run of the file MUST show an untagged `FAIL` count
of 0.

| Plant | File, under `crates/` | The edit | Results tagged with it, which MUST fail | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| `ul1-accepted-unlogged` | `agentspace-operator/src/unleased.rs` | An accepted stop adds no line | 4: J14, all | `an_accepted_stop_is_logged_as_accepted_after_the_lines_there` and 3 more |
| `ul2-live-accepted` | `agentspace-operator/src/unleased.rs` | A live lease is logged as an accepted stop | 3: J15, all | `a_live_lease_is_logged_in_the_words_of_the_stderr_line` |
| `ul3-held-accepted` | `agentspace-operator/src/unleased.rs` | A held `provision.lock` is logged as an accepted stop | 2: J16, both | `a_held_provision_lock_is_logged_in_the_words_of_the_stderr_line` |
| `ul4-aws-unlogged` | `agentspace-operator/src/unleased.rs` | A failure of the call to AWS, the expired sign-in included, adds no line | 3: J17, all | `an_expired_sign_in_is_logged_as_its_own_message`, `a_stop_that_ec2_refuses_is_logged_with_its_text` and 2 more |
| `ul5-leases-unlogged` | `agentspace-operator/src/unleased.rs` | A lease state file that is missing or not valid adds no line | 2: J18, both | `a_lease_state_file_that_is_not_valid_or_is_missing_is_logged` |
| `ul6-log-fails` | `agentspace-operator/src/unleased.rs` | A `release.log` that cannot be written fails the command | 2: J20, both | `a_log_that_cannot_be_written_changes_nothing_of_the_command` |
| `ul7-folder-made` | `agentspace-operator/src/unleased.rs` | A missing state folder is made for the line | 3: J21; the J10 result with no lease state file; the J11 result with the file missing | `a_missing_state_folder_is_not_made_for_the_line` |
| `ul8-prefix-kept` | `agentspace-operator/src/unleased.rs` | A failure keeps its `agentspace: ` prefix in the line | 7: J17, J18 and J19, all | `a_host_with_no_record_is_logged` and 7 more |
| `ul9-plain-down-line` | `agentspace-operator/src/commands.rs` | Plain `down` adds a line too | 1: J22's plain `down` | `a_down_without_unleased_writes_no_line` |
| `ul10-no-record-unlogged` | `agentspace-operator/src/unleased.rs` | A host with no record, or a registry that cannot be read, adds no line | 2: J19, both | `a_host_with_no_record_is_logged`, `a_registry_that_cannot_be_read_is_logged` |
| `ul11-project-name` | `agentspace-driver-ec2/src/walk.rs` | The line names the project, not the host, off `linux/arm64` | 4: J14 on `linux/amd64` and `windows/amd64`; J15 and J16 on `windows/amd64` | `walk.rs`'s `both_subjects_lines_are_appended_by_the_one_writer`; `a_host_off_linux_arm64_is_logged_by_its_host_name` |
| `ul12-breaks-kept` | `agentspace-operator/src/unleased.rs` | A message's line breaks and other control characters reach the line | 1: J17's refusal of two lines | `a_message_of_several_lines_is_logged_on_one_line` |
| `ul13-two-step-write` | `agentspace-driver-ec2/src/walk.rs` | The writer finds the log's end and then writes there, so two writers at once lose lines | None: no case makes two writers meet | `walk.rs`'s `two_writers_at_once_each_add_every_line_whole_and_in_order` |

- **A Rust test named with no file is one of
  `agentspace-operator/src/commands/tests/unleased_log.rs`.**
- **Four results of J22 have no `ul` plant**: `down -All`, since `ul9` plants plain `down` of one host, and
  the three usage errors, which `su11` to `su13` fail.
- **Shown by Rust tests alone, since no stand-in shows them**: a lease state lock that cannot be taken, a
  `provision.lock` that cannot be taken, a state folder named by `AGENTSPACE_STATE_DIR` beside the home's own,
  that the line is written after AWS has answered and not before, and that two writers at once, a
  release's and a stop's, each add every line whole (`ul13`).
- **No case shows a run with no `USERPROFILE` or no `SystemRoot`**, which writes no line ([state.md, The release
  log](state.md#the-release-log)): the harness refuses to run a program without them.
- **The lane runs only on Windows**, so the file was parse-checked, alias-checked and checked for undefined
  commands on the EC2 host, and its judging functions were run there on planted text; no case was run. Every
  plant was caught there by the Rust tests above. The conditions of J14 to J22 were also judged there by a throwaway
  script, not committed, on the `linux/arm64` program built with no plant and with each `ul` and `su` plant:
  each `ul` plant failed exactly the results that name it. A `linux/arm64` operator signs no certificate, so
  what `su1` and `su6` do to a result after they sign was read from the code, not run.

### v1.08-T02-S02's cases and plants

**RFC 2119 keywords again.** E1.08-T02-S02 (#0474; D171 G7, D172 K13) adds one operator file,
`test-ready-instance.ps1`, with the plants `ri1` to `ri18` below, and one field to what the stand-ins of
`host-provision-common.ps1` log. **The programs installed before it fail the new file**, since they give no
program `AGENTSPACE_READY_INSTANCE` and read none; **a v1.08 build MUST pass every result line.** From it a
nested `up` does not wait again for the running instance its command has already found ready
([operator.md, Starting a host and waiting for it](operator.md#starting-a-host-and-waiting-for-it), step
2). **Every case of the file MUST answer a launch time less than 20 minutes old**: a host launched earlier
is never waited for, so such a case would pass whatever the build does.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-ready-instance.ps1` | 17 results. A full provisioning run, judged in five parts by what each program was given: nothing for the stack's calls and every start and wait, the host's instance for `sync`'s and the resync's ssh and scp up to the install, nothing for the read-back of the install's warnings and the patch waits, the instance again for what follows each patch wait, the token push included, and the instance for `bootstrap`'s ssh; the same run started with another instance in the variable, which no program is given; the ProxyCommand with `AGENTSPACE_NESTED` set for the running instance named (one `ec2 describe-instances`, then the tunnel), the same with `provision.lock` held (two), for another instance, for a stopped one and with no variable, and with `AGENTSPACE_NESTED` unset; the operator's `up`, nested for that instance, for another and for a stopped one, and not nested; and a person's `up`, whose token push's ssh is given the instance | [operator.md, Starting a host and waiting for it](operator.md#starting-a-host-and-waiting-for-it), [Every ssh runs the ProxyCommand](operator.md#every-ssh-runs-the-proxycommand), [Environment variables](operator.md#environment-variables) | #0474 |
| `conformance/operator/host-provision-common.ps1`, changed | No case of its own: the stand-ins log, with each call, whether `AGENTSPACE_READY_INSTANCE` was `match` (the instance the scenario's `readyInstance` names), `other` or `none`, as `ready`, and never its value | [operator.md, The test seam](operator.md#the-test-seam) | #0474 |

**The plants.** Each is one edit of one file under `crates/`, kept as
`conformance/operator/plants/patches/ri1.patch` to `ri18.patch` and made by `make-plants.ps1` there
([the plants' README](../conformance/operator/plants/README.md#the-v108-ready-instance-plants)). The new
file is run against each but the five that only the Rust tests catch, and `scripts\plant-verdict.ps1` reads
the run. **A result is tagged with every plant that makes it fail, and with no other**, so a planted run
MUST show an untagged `FAIL` count of 0 beside the tagged count below.

| Plant | File, under `crates/` | The edit | Results tagged with it, which MUST fail | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| `ri1-never-set` | `agentspace-run/src/lib.rs` | No program is given the variable | 4: the full run's ssh and scp up to the install, those after the patch wait, and `bootstrap`'s ssh, and the person's `up` | `a_noted_instance_reaches_the_next_command_and_a_new_note_replaces_it` and 1 more of `lib.rs`; `prepare_child_env_gives_the_noted_instance_and_removes_any_other` of `tests/prepare_env.rs` |
| `ri2-inherited-kept` | `agentspace-run/src/lib.rs` | An inherited value is not removed when no instance is noted | 1: the full run that inherits another instance | `with_none_noted_the_variable_is_removed_inherited_or_set_on_the_command` and 2 more of `lib.rs`; the same test of `tests/prepare_env.rs` |
| `ri3-step-ignores` | `agentspace-box/src/wait.rs` | The start-and-wait step ignores the instance it is told is ready | 3: the nested connection, the same with `provision.lock` held, and the nested `up` | `a_running_instance_known_to_be_ready_is_read_once_and_not_waited_for` of `wait.rs` and 1 of `lib.rs`; 2 of `gate.rs`; `a_nested_up_does_not_wait_again_for_the_instance_found_ready` |
| `ri4-any-instance` | `agentspace-box/src/wait.rs` | The step takes any instance for the one it is told is ready | 2: another instance, to the ProxyCommand and to `up` | `another_instance_known_to_be_ready_changes_nothing`; `any_other_value_and_a_connection_that_is_not_nested_wait_as_before` of `gate.rs`; `a_nested_up_does_not_wait_again_for_the_instance_found_ready` |
| `ri5-any-state` | `agentspace-box/src/wait.rs` | The step does not look at the state of that instance | 2: the stopped host, to the ProxyCommand and to `up` | `an_instance_known_to_be_ready_that_is_not_running_changes_nothing`; `the_instance_found_ready_is_waited_for_again_unless_it_is_running` of `gate.rs`; `a_nested_up_starts_and_waits_for_the_instance_found_ready_when_it_is_stopped` |
| `ri6-not-nested` | `agentspace-ssh-proxy/src/lib.rs` | The ProxyCommand reads the variable when it is not nested | 1: the connection that is not nested | `any_other_value_and_a_connection_that_is_not_nested_wait_as_before` of `gate.rs` |
| `ri7-up-not-nested` | `agentspace-operator/src/commands.rs` | The operator's `up` reads the variable when it is not nested | 1: the `up` that is not nested | `a_nested_up_does_not_wait_again_for_the_instance_found_ready` |
| `ri8-sync-no-note` | `agentspace-sync/src/syncing.rs` | `sync` does not note the instance after its own start and wait | 1: the full run's ssh and scp up to the install | `a_sync_gives_its_instance_to_each_program_after_its_wait_but_the_read_back` and 2 more |
| `ri9-install-keeps` | `agentspace-sync/src/syncing.rs` | The instance is not forgotten after the install | 1: the full run's read-back and patch waits | `a_sync_gives_its_instance_to_each_program_after_its_wait_but_the_read_back`, `a_sync_whose_wait_fails_leaves_no_instance_noted` and `a_failed_install_starts_nothing_more` |
| `ri10-next-host-keeps` | `agentspace-sync/src/syncing.rs` | It is not forgotten as the next host's part of `sync -All` begins | None: Rust tests alone | `sync_all_gives_no_host_the_one_before_its_instance`; on Windows `sync_all_gives_each_host_its_own_instance_and_none_when_its_wait_fails` too |
| `ri11-stop-keeps` | `agentspace-operator/src/commands.rs` | It is not forgotten by a stop | None: Rust tests alone | `a_stop_forgets_the_instance_found_ready` |
| `ri12-no-note-again` | `agentspace-sync/src/syncing.rs` | It is not noted again after the patch wait | 1: the full run's ssh and scp after each patch wait | `a_sync_gives_its_instance_to_each_program_after_its_wait_but_the_read_back` |
| `ri13-step5-no-note` | `agentspace-sync/src/provision.rs` | A full run does not note it after its step 5 | None: Rust tests alone | `a_full_run_gives_nothing_before_its_wait_and_its_instance_after_it` |
| `ri14-quick-no-note` | `agentspace-sync/src/provision.rs` | A quick start does not note it | None: Rust tests alone | `a_quick_start_notes_its_instance_and_a_failed_one_leaves_none` |
| `ri15-bootstrap-none` | `agentspace-sync/src/bootstrap.rs` | `bootstrap` does not note it after its own start and wait | 1: the full run's `bootstrap` ssh | `bootstraps_programs_after_its_wait_are_given_its_instance` |
| `ri16-up-none` | `agentspace-operator/src/commands.rs` | `up` does not note it after its own start and wait | 1: the person's `up` | `up_notes_the_instance_it_found_ready_and_a_failed_up_leaves_none` |
| `ri17-start-keeps` | `agentspace-sync/src/syncing.rs` | `sync` does not forget the earlier instance before its own start and wait | 1: the full run's stack calls, starts and waits | `a_sync_gives_its_instance_to_each_program_after_its_wait_but_the_read_back` and `a_sync_whose_wait_fails_leaves_no_instance_noted` |
| `ri18-failed-keeps` | `agentspace-sync/src/syncing.rs` | The instance is forgotten only after an install that exited 0, so a failed one keeps it | None: Rust tests alone | `a_failed_install_starts_nothing_more` |

- **The five plants that only Rust tests catch** are `ri10`, `ri11`, `ri13`, `ri14` and `ri18`. Between
  the fault of `ri10`, `ri13` or `ri14` and the next start and wait, the operator starts no program at all:
  the CA check, the key and the certificate are made in its own process. A command that stops a host
  (`ri11`) has noted none before, and after a failed install (`ri18`) a run starts no program on the host.
  So no stand-in can see what one would be given, and under each of them every result of the file MUST pass.
- **The ProxyCommand noting an instance has no plant and no case**: the token push's ssh that would be given
  it needs a localswim receipt, which the file's one connection that is not nested does not have.
  `agentspace-ssh-proxy`'s
  `a_connection_never_notes_the_instance_it_waited_for` shows it.
- **1 of the 17 results has no plant**: the nested connection told nothing, a control that shows the cases
  beside it could have waited.
- **A case whose stand-ins were never called MUST fail and say so**, and the five results of the full run and
  the one of the run that inherits a value MUST each fail when the run's calls are not the wanted ones in
  order, so a run that ended early shows nothing as a pass.
- **The note is the calling thread's alone**, so a program another thread starts is given none and waits as
  before. Every ssh, scp, AWS call and push the crates' tests observe runs on the test's own thread.
- **The lane runs only on Windows**, so the new file was parse-checked, alias-checked and checked for
  undefined commands on the EC2 host, and prints its one `SKIPPED` line there. A throwaway script, not
  committed, ran 10 of its 17 results on the `linux/arm64` programs with the file's own functions and
  stand-in: the six of the ProxyCommand and the four of `up`. They passed with no plant, and failed under
  exactly the plants their tags name. The judging of the full run's five parts was run there on made-up
  call lists, one for each plant it names. The two full runs and the person's `up` were not run.

### v1.08-T02-S01's cases and plants

**RFC 2119 keywords again.** E1.08-T02-S01 (#0473; D171 G3, D172 K12) makes every program of
agentspace that asks for an `ec2 start-instances` write one line to `start.log` first
([state.md, The start log](state.md#the-start-log)). It adds one operator file,
`test-start-log.ps1`, with the plants `st1` to `st16` below, and changes no existing file: **no
earlier file lists, hashes or counts the whole `.agentspace` folder of a home in which a host is
started**, so the new file breaks none (the survey is in the last bullets below). **Programs
built before E1.08-T02-S01 fail the new file**, v1.08-T01's (3d63cc4) among them, since they write no
`start.log`; **a build from that story on MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-start-log.ps1` | 28 results, each judging `start.log`'s bytes (no byte order mark, one LF per line, no carriage return) and each field of every line, one line for each `ec2 start-instances` call the stand-in `aws` logged. **The ProxyCommand** starting a stopped host for a live lease through the host alias (`alias=host`), through the lease's own alias (`alias=lease`, with neither alias nor the lease's ID anywhere in the file), with `AGENTSPACE_NESTED` set (`nested=yes`) and set and empty (`nested=no`), a `stopping` host, and a `linux/amd64` host (`host=agentspace.linux-amd64`); **the ProxyCommand starting nothing**, no line and no `start.log`: a running host, no live lease for a stopped and for a `stopping` host, `AGENTSPACE_NO_START`, a lease state file that is not valid, and a lease released during the wait. **`up`** starting a stopped host (`alias=-`), nested, a `stopping` host, a `linux/amd64` host, a `start-instances` that fails (the line is there), and `AGENTSPACE_STATE_DIR` set to another folder (the line in the home's `.agentspace`, none in the state folder); `up` starting nothing, for a running host and for a held `provision.lock`. **A provisioning run** on a stopped host (step 5), a quick start (a second run of the same home, once the first recorded its fingerprint, shown by its `quick begun` line), `sync -Host` and `bootstrap -Host`; and no line for a run on a running host and for a run that makes a new host, whose start is CloudFormation's. **`start.log` a folder**, through the ProxyCommand and through `up`: the start succeeds with the exit code and streams of the same run with no folder, and the folder stays an empty folder. `above=` is judged as not `-`, its first name the image name of this test's own `pwsh`, at most 12 names, none holding a backslash, a slash or a colon | [state.md, The start log](state.md#the-start-log); [operator.md, Laptop files](operator.md#laptop-files) | #0473 |
| `conformance/operator/plants/patches/st1.patch` to `st16.patch` | No case: the plants below, one edit under `crates/` each, written against E1.08-T02-S01's own commit | As above | #0473 |

**The plants.** Each is one edit of one file under `crates/`, kept as
`conformance/operator/plants/patches/st1.patch` to `st16.patch` and made by `make-plants.ps1` there
([the plants' README](../conformance/operator/plants/README.md#the-v108-start-log-plants)). The new file is run against each,
and `scripts\plant-verdict.ps1` reads the run. **A result is tagged with every plant that makes it fail,
and with no other**, as `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, so a planted run
MUST show an untagged `FAIL` count of 0 beside the tagged count below, and a plant that a result
tagged with it passes is refused. A result no plant reaches says `(no plant: <why>)`.

| Plant | File, under `crates/` | The edit | Results tagged with it, which MUST fail | Rust tests that fail under it on `linux/arm64` |
|---|---|---|---|---|
| `st1-proxy` | `agentspace-ssh-proxy/src/lib.rs` | The ProxyCommand's start is not logged | 6: the ProxyCommand's six that start a host (host alias, lease alias, nested, nested and empty, `stopping`, `linux/amd64`) | `each_start_leaves_one_line_saying_what_asked_for_it` and 6 more of `gate.rs`; the program's test |
| `st2-up` | `agentspace-operator/src/commands.rs` | The operator's `up` start is not logged | 6: `up` plain, nested, `stopping`, `linux/amd64`, a failing `start-instances`, and `AGENTSPACE_STATE_DIR` moved | `up_leaves_one_line_for_each_start_it_asks_for` of `commands/tests.rs` |
| `st3-provision` | `agentspace-sync/src/provision.rs` | A provisioning run's step 5 start is not logged | 1: the run on a stopped host | `a_provisioning_runs_step_5_leaves_one_line` and `a_quick_start_leaves_one_line_and_the_full_run_after_it_its_own` of `tests.rs` |
| `st4-quick` | `agentspace-sync/src/provision.rs` | A quick start's start is not logged | 1: the quick start | `a_quick_start_leaves_one_line_and_the_full_run_after_it_its_own` and `a_start_whose_line_cannot_be_written_goes_on` of `tests.rs` |
| `st5-sync` | `agentspace-sync/src/syncing.rs` | `sync`'s start is not logged | 1: `sync -Host` on a stopped host | `syncs_start_leaves_one_line` of `tests.rs` |
| `st6-bootstrap` | `agentspace-sync/src/bootstrap.rs` | `bootstrap`'s start is not logged | 1: `bootstrap -Host` on a stopped host | `bootstraps_start_leaves_one_line` of `tests.rs` |
| `st7-before-gate` | `agentspace-sync/src/logged_start.rs` | The line is written before the start gate is asked, so a refusal writes one | 4: no live lease for a stopped host, `AGENTSPACE_NO_START`, a lease state file that is not valid, and a lease released during the wait | `a_start_the_inner_gate_refuses_gets_its_refusal_and_no_line` and 1 more of `logged_start.rs`; 9 of `gate.rs`; the program's test |
| `st8-fails-start` | `agentspace-hosts/src/startlog.rs` | A line that cannot be written fails the start | 2: `start.log` a folder, through the ProxyCommand and through `up` | `a_line_that_cannot_be_written_is_dropped_after_its_tries` and 1 more of `startlog.rs`; 1 each of `logged_start.rs`, `gate.rs` and `tests.rs` |
| `st9-alias` | `agentspace-ssh-proxy/src/host.rs` | A lease's alias is logged as `host` | 1: the ProxyCommand through the lease's own alias | `each_start_leaves_one_line_saying_what_asked_for_it` and 1 more of `gate.rs`; the program's test |
| `st10-nested` | `agentspace-sync/src/logged_start.rs` | `nested=` is always `no` | 2: the nested ProxyCommand and the nested `up` | `a_start_the_inner_gate_allows_leaves_exactly_one_line` of `logged_start.rs`; 2 of `gate.rs`, 3 of `tests.rs` and 1 of `commands/tests.rs`; the program's test |
| `st11-program` | `agentspace-ssh-proxy/src/lib.rs` | The ProxyCommand's line names `agentspace-operator` | 6: the ProxyCommand's six that start a host | `each_start_leaves_one_line_saying_what_asked_for_it` and 6 more of `gate.rs`; the program's test |
| `st12-state-dir` | `agentspace-hosts/src/startlog.rs` | The log is written into `AGENTSPACE_STATE_DIR` | 16: every result that expects a line | The program's test alone, which sets `AGENTSPACE_STATE_DIR` |
| `st13-age` | `agentspace-hosts/src/ancestors.rs` | A parent process is taken whatever its creation time | 0: **A Rust test alone shows it**, since no case can make Windows give a process ID to a second process | `a_parent_made_after_its_child_is_not_taken_and_ends_the_list` and 2 more of `ancestors.rs` |
| `st14-above` | `agentspace-hosts/src/startlog.rs` | `above=` is always `-` | 16: every result that expects a line | None: off Windows the field is always `-` |
| `st15-wait` | `agentspace-sync/src/logged_start.rs` | The wait for `stopped` is taken for a start, and leaves a line of its own | 4: the `stopping` host with a live lease, with none, and with a lease released during the wait, through the ProxyCommand, and the `stopping` host of `up` | `the_wait_is_the_inner_gates_question_and_leaves_no_line` and 1 more of `logged_start.rs`; 7 of `gate.rs`, 4 of `tests.rs` and 1 of `commands/tests.rs`; the program's test |
| `st16-no-mark` | `agentspace-hosts/src/ancestors.rs` | A running parent whose creation time cannot be read ends the names with no `?` | 0: **A Rust test alone shows it**, since no case can be started by a process whose creation time it may not read | `a_running_parent_whose_time_may_not_be_read_ends_the_list_with_a_question_mark` and 1 more of `ancestors.rs` |

- **The Rust tests are named as in the `sl` table above**: `gate.rs` and "the program's
  test" are `agentspace-ssh-proxy`'s; `tests.rs` and `logged_start.rs` are `agentspace-sync`'s,
  `commands/tests.rs` is `agentspace-operator`'s, and `startlog.rs` and `ancestors.rs` are
  `agentspace-hosts`'s.
- **The number of tagged results is counted by a command**, not by hand: the tags in the file's own
  result names, `(plant <id>-<name>)` and `(plants <id>-<name>, <id>-<name>)`, counted for each id.
  `st12` and `st14` reach every result that expects a line, since the line is then in the wrong
  place or says `-`, so each result that expects a line carries both.
- **5 of the 28 results have no plant**: each is a control or a refusal no planned plant reaches (a
  running host, `up` of a running host, `up` refused by a held `provision.lock`, a provisioning run
  on a running host, and a run that makes a new host, whose start is CloudFormation's), which every
  plant leaves passing.
- **The tags follow the contract's call sites**, and the plants' own runs decide them: a result tagged
  with a plant that it passes is refused by `plant-verdict.ps1`, and one that fails under a plant it
  is not tagged with is that plant's collateral and is read from the run's untagged `FAIL` count.
- **A case whose condition cannot be set up MUST fail and say so**: a stand-in `aws` that was never
  called, a start that was not made where one was expected, a first run that recorded no
  fingerprint, and a second run with no `quick begun` line are each a `FAIL`, never a pass for
  lack of a call.
- **A field check names the field that is wrong and never quotes a line of `start.log`**, a path or
  a program's output, so a failure reason cannot carry the Windows user name or a lease's ID.
- **No existing file changed, and none would break.** `start.log` is a file a start writes into
  the home's `.agentspace` folder, so every earlier file that starts a host in a home it then
  lists, hashes or counts as a whole was read for it. None does. **The keeper, lease CLI,
  new-host and schemas lanes reach no `ec2 start-instances` at all**, and the operator lane's files
  that start a host judge `hosts.json`, a host's folder, the alias files, the ssh configuration, a
  stamp or the stand-in's calls, never the folder as a whole. **The whole-home snapshots**
  (`Get-PfSnapshot` in `test-unmet-platform-flag.ps1` and `test-unmet-platform-hosts.ps1`,
  `Get-HomeTree` in `test-unmet-grow-zero.ps1`, `Get-NrSnapshot` in `test-unmet-proxy-not-ready.ps1`,
  `Get-HomeSnapshot` in `test-unmet-host-deploy-size.ps1`, `Get-RtMap` in
  `test-unmet-host-retire.ps1`) run on cases that start no host: a refusal, a running instance, a
  `grow`, a `retire` or a deploy that calls no `start-instances`. `windows-common.ps1` scans every
  file of the `.agentspace` folder for the token, and `start.log` holds none.
- **The lane runs only on Windows**, and the new file has not run there yet: its runs, plants
  included, are the turn's Windows runner's. On the EC2 host a throwaway copy of the harness, not
  committed, ran the whole file against the `linux/arm64` programs, with `above=-` accepted there:
  its 28 results passed, and `st1` to `st12` and `st15` each failed exactly the results tagged with
  them. That shows nothing of `above=`, of `start.log`'s share modes or of the keys' access rules.

### E1.10-T01-S01's cases and plants

**RFC 2119 keywords again.** E1.10-T01-S01 (#0487; D181 H1 and H2) makes the CA's file one key: `ca` and `sync`
refuse a public key file of more than one line, `sync` copies the derived line from the command's own folder,
and the installs refuse any file that is not one `ssh-ed25519` key on one line. **The plants are not committed**: the turn's run record
holds their verdicts. Each is run against the story's tests, and each MUST fail them for its own reason.

| Plant | The edit | Cases it MUST fail |
|---|---|---|
| `ca-keys-today` | `keys.rs`'s `first_two_words` splits at any whitespace again, and `check_pair` has no line check | `a_file_with_a_second_line_fails_after_check_5`, `a_type_and_a_blob_on_two_lines_fail_check_5_not_the_line_rule` and `step_5_a_public_key_of_two_key_lines_is_refused_and_changes_nothing` |
| `sync-step4-today` | Step 4 copies `places.ca_public_key()`, the laptop's file | `step_4_copies_the_derived_line_from_the_commands_own_folder`; on Windows the byte checks of `check_ca_source` in `sync_calls.rs`, `host_sync.rs`, `host_deploy.rs` and `platform_sync.rs` |
| `install-sh-today` | `install.sh`'s check is `[ ! -s agentspace_ca.pub ]` alone, under the new seam | Every `CaCheck` refusal case, and the case that writes nothing outside the folder |
| `wb-ca-today` | `install.ps1`'s two checks are the missing-or-empty tests alone | WB35's cases, each exiting 0 where 1 is wanted |

### v1.10-T01-S04's cases and plants

**RFC 2119 keywords again.** E1.10-T01-S04 (#0490; D181 G3, G4 and G7; D182 L4) adds the operator's
`github-token -Project <project> [-Remove]`, which keeps a project's GitHub token on the laptop,
encrypted for the Windows user with DPAPI, and refuses a token on any command line. Its cases are
below, with the plants `gt1` to `gt12`, whose patches are
`conformance/operator/plants/patches/gt1.patch` to `gt12.patch`
([their README](../conformance/operator/plants/README.md#the-v110-github-token-plants)). **A build older than this story's fails every result of
`test-github-token.ps1`**, since it has no `github-token` command; **a v1.10 build MUST pass every
result line.**

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-github-token.ps1`, new | G1 to G10 below, each naming its plants; it runs on Windows alone, in the harness's throwaway home, with a project list the file writes | [operator.md, github-token](operator.md#github-token) | #0490 |
| `crates/agentspace-state/tests/github_token.rs`, new | The reader and the writer: the name and token forms, what a missing folder or file reads as, what is never written, the debug text, and, on Windows alone, DPAPI, the entropy, the flags, the access rules and the file's form | [state.md, A project's GitHub token](state.md#a-projects-github-token) | #0490 |
| `crates/agentspace-operator/tests/github_token.rs`, new | The command through the program in a throwaway home: D.1 to D.7, a stdin of the test's own, and, on Windows alone, the stored round trip | [operator.md, github-token](operator.md#github-token) | #0490 |
| `crates/agentspace-hosts/tests/project_repository.rs`, new | The project list's `repository`: absent reads as none, a value in the form is kept, and every other value makes the list not valid | [state.md, The project list](state.md#the-project-list) | #0490 |

| Case | What it shows |
|---|---|
| G1 | A token given as an argument is refused for `github-token`, for another command and for no command, in the forms `-Project <token>`, `-Project=<token>`, a bare word and a classic prefix: exit 1, the one line on stderr, nothing on stdout, nothing echoed, nothing stored |
| G2 | `github-token` with no `-Project`, and `-Project` and `-Remove` given to `ca`, are each refused with their own line |
| G3a, G3b | A project the list does not name, and a project with no repository, are each refused with their own line, though a token is piped, and nothing is stored |
| G4 | With nothing on stdin, the prompt is printed whole and exactly, then the no-token line, exit 1 |
| G5a, G5b | A text without the prefix, a bare prefix, and a near token (a prefix before it, text after it, a hyphen after it, a word) are each refused with the shape line, the prompt on stdout, nothing echoed and nothing stored |
| G6 | `-Remove` with nothing stored says so, exit 0, and makes nothing |
| G7a, G7b, G7c | A token on stdin is stored: the prompt and the success line, exit 0, one file; the file and its decoded blob hold no copy of the token, as UTF-8 or UTF-16LE; the blob is not machine scope |
| G8a, G8b | `-Remove` after a store says it removed the token and the file is gone; a second `-Remove` says none is stored |
| G9 | No output of any run, and no file the home holds, holds the planted token, as UTF-8 or UTF-16LE |
| G10 | The command starts no AWS CLI, ssh or scp |

**Every made-up token holds the marker `11S04TESTMARKER`**, and the search for it is the one of G9 and of
the Rust case `planted_token_reaches_no_output`. **A reason names what differs and counts, and MUST NOT
quote an output, a file or a token.** A made-up token is never a real one: no case reads
`~/.config/gh`, runs `gh auth` or sets `GH_TOKEN`.

**The plants.** Each is one edit of one file under `crates/`, written against the story's final head. **A result is tagged with every plant that makes it fail, and with no other**, so a planted
run of the file MUST show an untagged `FAIL` count of 0. A Rust test that MUST fail under a plant carries
the plant's id at the start of its name, and the table lists the tests that fail besides, which carry none.

| Plant | The edit | Results tagged with it, which MUST fail | Rust tests named for it, which MUST fail | Other Rust tests that fail under it |
|---|---|---|---|---|
| `gt1-arg-token` | The refusal of a token on the command line is removed | G1, G9 | Operator: `gt1_a_token_given_as_an_argument_is_refused_whatever_the_command`, `gt1_a_token_on_the_command_line_is_refused_before_a_usage_error_would_echo_it` | Operator: `planted_token_reaches_no_output` |
| `gt2-no-prefix` | `is_github_token` accepts a text without `github_pat_` | G5a | State: `gt2_a_text_without_the_prefix_is_not_a_token`, `gt2_a_text_without_the_prefix_is_not_stored`, `gt2_a_token_that_is_not_in_the_form_is_not_valid_and_writes_nothing`; operator: `gt2_a_text_without_the_prefix_is_not_taken_for_a_token` | Operator: `gt9_a_text_that_is_not_a_token_is_refused_and_not_echoed`; state, the unit tests `the_shape_is_the_prefix_then_letters_digits_and_underscores` and, off Windows, `off_windows_an_existing_file_is_unsupported_and_nothing_is_stored` |
| `gt3-no-repository` | The check for a repository in the project list is removed | G3b | Operator: `gt3_a_project_with_no_repository_is_refused_before_stdin_is_read`, `gt3_a_project_with_no_repository_is_refused_even_when_a_token_is_piped` | None |
| `gt4-remove-keeps` | `-Remove` says it removed a file that is there, and deletes nothing | G8a, G8b | Operator: `gt4_remove_deletes_the_file_and_says_so_once`, `gt4_remove_reads_neither_the_project_list_nor_stdin`, `gt4_remove_finds_the_file_under_the_home_whatever_the_state_folder_variable_says`, `gt4_remove_takes_the_option_in_any_order` | Operator: `quiet_withholds_every_line_on_stdout_and_never_a_failure`, and the unit test `a_stdout_that_cannot_be_written_says_what_was_done` |
| `gt5-no-entropy` | Empty entropy on both sides | None: no command reads a stored token back | State, Windows: `gt5_a_file_moved_to_another_project_does_not_read`, `gt5_a_blob_sealed_with_no_entropy_does_not_read` | State, Windows: `gt6_a_machine_scope_blob_does_not_read` (its control) and `a_blob_that_holds_something_that_is_not_a_token_is_not_valid`, whose blobs are made with the right entropy; on every system, the unit test `the_entropy_names_the_project` |
| `gt6-machine-scope` | The `dwFlags` check of the reader is removed | None: as `gt5` | State, Windows: `gt6_a_machine_scope_blob_does_not_read` | None |
| `gt7-no-owner-check` | The reader skips the owner-only check of the folder and the file | None: as `gt5` | State, Windows: `gt7_a_file_with_a_second_entry_does_not_read`, `gt7_a_file_whose_one_entry_is_not_the_users_does_not_read`, `gt7_a_file_whose_one_entry_is_less_than_full_control_does_not_read`, `gt7_a_file_that_is_not_protected_from_inheritance_does_not_read`, `gt7_a_folder_with_a_second_entry_does_not_read`, `gt7_a_folder_that_is_not_protected_from_inheritance_does_not_read` | State, Windows: `gt12_a_link_in_place_of_the_github_folder_is_never_followed` |
| `gt8-debug-token` | `Debug` of a `GithubToken` prints the token | None: no output of the command is a `Debug` text | State: `gt8_the_debug_text_of_a_token_hides_the_token_and_shows_the_time` | State: the unit test `debug_never_shows_the_token` |
| `gt9-echo-input` | The refusal of a bad shape echoes the text it was given | G5a, G5b, G9 | Operator: `gt9_a_text_that_is_not_a_token_is_refused_and_not_echoed` | Operator: `gt2_a_text_without_the_prefix_is_not_taken_for_a_token`, `planted_token_reaches_no_output`, `quiet_withholds_every_line_on_stdout_and_never_a_failure` |
| `gt10-plain-file` | The stored hex is of the plaintext | G7b | State, Windows: `gt10_the_file_and_its_blob_hold_no_copy_of_the_token` | State, Windows: every case that reads a stored token back, which decrypts a blob that is none |
| `gt11-loose-project` | The project-name check of the state crate is removed | None: the program checks the name before it reaches the crate | State: `gt11_a_name_not_in_the_contracts_form_has_no_path`, `gt11_a_name_not_in_the_form_is_not_valid_in_every_function`, `gt11_a_name_that_climbs_out_of_the_folder_removes_nothing`, `gt11_a_bad_name_or_shape_is_not_valid_before_it_is_unsupported` (off Windows) | State: the unit test `only_a_contract_project_name_makes_a_path` |
| `gt12-follow-link` | A reparse point in place of the github folder or the file is checked as what it names | None: as `gt5` | State, Windows: `gt12_a_link_in_place_of_the_github_folder_is_never_followed` | None |

- **Shown by the Rust tests alone, since the program has no command that reads a stored token back**: a token
  stored under another Windows user (stood in for by a blob whose `guidMasterKey`, bytes 24 to 39, is
  changed, since a test cannot make a second Windows user and the suite MUST NOT run elevated), a file that
  was changed, the entropy, the machine-scope flag, the access rules of the folder and the file, a folder
  that exists and is not owner-only (a store is refused and the folder is not repaired), and the file's
  form.
- **Shown by the Rust tests alone, since the harness closes stdin at once**: that a refusal of the command
  line, of the project list and `-Remove` never read stdin. The tests hold the pipe open, so a read waits and
  the run fails after a minute.
- **A refusal of the command line, of the project list and of the bad shape writes nothing**, which the Rust
  tests judge by the home's listing before and after, and the conformance file by the github folder's absence.
- **The lane runs only on Windows**, so the conformance file was parse-checked and alias-checked on the EC2
  host, and its judging functions (`Get-GtToken`, `Test-GtHolds`, `Get-GtPrompt`) were run there on planted
  text; no result was run. The Rust tests of the state, operator and hosts files ran on `linux/arm64`: the
  state tests' Windows module and the operator tests' Windows module were built and linted for
  `x86_64-pc-windows-msvc` and never run. **The story's reviewer applied `gt1`, `gt2`, `gt3`, `gt4`, `gt5`,
  `gt8`, `gt9` and `gt11` each to a throwaway extraction of the final head, built it with a target folder of
  its own, and each failed exactly the Linux tests its row names**, `gt5` its unit test alone. `gt5`, `gt6`,
  `gt7`, `gt10` and `gt12` were applied and compiled for `x86_64-pc-windows-msvc`; their Windows tests are
  the Windows runner's.
- **A test of the token MUST NOT show a value on a mismatch**: the two token test files and `github.rs`'s
  unit tests each define their own `assert_eq!`, which compares as the standard one does and reports its
  message alone, so a planted run never prints an output, a path or a made-up token.

### E1.11-T01-S02's cases

**RFC 2119 keywords again.** E1.11-T01-S02 (#0494; D183 R3 to R5; D184 L4) adds the operator's `region`,
`region -Set <region>` and `network -Region <region>`, and the setting `regions.json` they read and write. Its
cases are below. **A build older than this story's fails every result of `test-region-network.ps1`**, since it
has no `region` command; **a v1.11 build MUST pass every result line.**

**The file's stand-in `aws` MUST keep a call log of its own name** (found by the Windows runner at 51e74d7, PR
#309): `New-OperatorStandIn`'s `.cmd` appends a plain line to `aws-calls.log` ahead of its body, and the first
version of the file's stand-in appended JSON arrays to that same name, so the case's reader failed to parse the
first plain line at R5a ("Conversion from JSON failed"). The stand-in now writes `aws-standin-calls.log`, the case
reads that one, and a "no AWS call" check counts a call seen in either log. Shown on EC2 with a stand-in wrapper that
appends the same plain line: the unchanged file failed at R5a as the runner saw, and the fixed file passed all 35.

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-region-network.ps1`, new | R1 to R22 below (R17, the last result, is the check of every run's output), each with a stand-in `aws` that answers each call from files and records the calls it got; it runs on Windows alone, in the harness's throwaway home | [operator.md, region](operator.md#region) and [network](operator.md#network) | #0494 |
| `scripts/test-set-v111-us-east-2-zones.ps1`, new | The process script `set-v111-us-east-2-zones.ps1`, on a throwaway home under `target/test-set-v111/` with a stand-in `aws` of its own; it needs no harness and runs on Windows and on Linux | [state.md, The regions file](state.md#the-regions-file) | #0494 |

| Case | What it shows |
|---|---|
| R1 | `region` with no file prints, on stderr, `Current region: us-east-2` and `No region has a network listed.` and nothing else, with exit 0 and an empty stdout, makes no AWS call and no file |
| R2 | `region` with a file prints, on stderr, `Current region: <region>` and `Network <region>: <zones>` for each listed network, in the order of the regions' names and the zones' names joined by `, `, exactly, with exit 0, an empty stdout and no ID, makes no AWS call and leaves the file as it was |
| R3a, R3b | `region -Set us-east-1` writes `regions.json` exactly, with no file and with one: two-space JSON, UTF-8 with no BOM, one LF, members in order; with a file it changes `current` alone and keeps every network; `region` then lists it on stderr; the two progress lines of operator.md (`The current region is now <region>.`, and `<region> has no network listed; network -Region <region> makes one.` when none is listed) are on stderr, with an empty stdout; no AWS call |
| R4a, R4b | `region -Set` refuses `US-EAST-1`, `us-east`, `useast1`, `us-east-1a` and an empty name, each with a non-zero exit and exactly one stderr line that starts `agentspace: `, which is the last, writes nothing, with no file and with one, and makes no AWS call |
| R5a | `network -Region us-east-1`, with five zones answered in no order (us-east-1a to d and 1f), makes `ec2 describe-availability-zones`, `cloudformation describe-stacks` (the existence check's read), `cloudformation deploy` and `cloudformation describe-stacks` in order, each with `--region us-east-1` right after the operation, and the deploy with all six slots, `Zone1` to `Zone5` in name order and `Zone6=` empty, as six arguments, and no `--output json`; it prints its two progress lines on stderr (`Making agentspace's network in us-east-1, in 5 zones: <zones>.` and `Recorded the network of us-east-1: 5 zones, <zones>.`, the zones in name order) and nothing on stdout |
| R5b | The template file the deploy names ends in `agentspace-network.yaml`, existed when the deploy ran, and is gone after the command ends |
| R5c | `regions.json` is written exactly: `current` us-east-2 (no file before), one network, one subnet a zone in name order |
| R6 | With a file whose `current` is us-west-2 and which lists us-east-2's network, `network -Region us-east-1` keeps `current` and the other network, and sorts the networks by region |
| R7a, R7b | `network` is refused, with one `agentspace: ` line, no AWS call and the file unchanged, for a region the file already lists, and for a name the pattern refuses |
| R8a, R8b | Seven available zones, on a create, are refused after the read of the zones and the existence check's read of the stack, exactly two calls, with operator.md's `agentspace: us-east-1 has 7 available zones, more than the 6 agentspace's network holds, so no network was made.`, no deploy and no file (a); six are taken, one in each of `Zone1` to `Zone6` (b) |
| R9 | No available zone is refused after the one read of the zones, with operator.md's `agentspace: us-east-1 has no available zone, so no network was made.`, no deploy and no file |
| R10a, R10b | A describe-stacks answer missing the output `Subnet3` fails with a non-zero exit and one `agentspace: ` line, the last of stderr (the "Making" progress line comes before it), and writes nothing, with no file and with one |
| R11 | A sign-in failure on `describe-availability-zones` gives [operator.md's](operator.md#aws-failures) exact sign-in line and nothing else on stderr, after the one call |
| R12a, R12b | The existence check: a `describe-stacks` failure whose text holds `does not exist`, in any case, means no stack, and `network` makes the four calls and records the network (a); a failure of any other text fails with one `agentspace: ` line, no deploy and no file (b) |
| R12c | A stack in `REVIEW_IN_PROGRESS`, which holds no resources, is no stack: `network` deploys as on the create path, with the four calls in order, the network recorded and exit 0 |
| R13 | A stack in `ROLLBACK_COMPLETE` fails before the deploy with the one `agentspace: ` line that [operator.md's `network`, step 3](operator.md#network) gives for region us-east-1, naming `aws cloudformation delete-stack --region us-east-1 --stack-name agentspace-network` and `agentspace-operator network -Region us-east-1`, and writes nothing |
| R14a, R14b | A stack in `CREATE_IN_PROGRESS` (a) or `UPDATE_IN_PROGRESS` (b) fails before the deploy with operator.md's one line, `agentspace: Stack 'agentspace-network' is <status>; try again once that operation has finished.`, and writes nothing |
| R15 | A stack in `UPDATE_COMPLETE` is deployed over, as an update, and its network recorded, with the four calls in order |
| R15d | A stack in `UPDATE_ROLLBACK_COMPLETE`, a second complete status, is deployed over, as an update, and its network recorded, with the four calls in order |
| R15b, R15c | A stack in `DELETE_FAILED` (b) or `UPDATE_ROLLBACK_FAILED` (c), a status no path takes, fails before the deploy with one `agentspace: ` line that names the status and not `delete-stack`, and writes nothing |
| R16 | Writers keep each other's members (ruling A): the stand-in, on the deploy call, rewrites `regions.json` with another `current` and another region's network, and after `network` the file holds that `current`, that network, the old one and the new one, sorted |
| R18 | A stable update: the stack holds `us-east-1b`, `1a` and `1d` in slots 1 to 3 (an order no sort of the names gives), as its `Stacks[0].Parameters` say, and the region offers the same three; the deploy passes `Zone1=us-east-1b Zone2=us-east-1a Zone3=us-east-1d Zone4= Zone5= Zone6=`, and the record names each zone's own subnet |
| R19 | A new zone appended: the stack holds `1a`, `1b` and `1d` in slots 1 to 3 and the region now offers `1c` too; `1c` goes in slot 4 and the others keep theirs (`Zone1=us-east-1a Zone2=us-east-1b Zone3=us-east-1d Zone4=us-east-1c Zone5= Zone6=`) |
| R20 | A gap is filled, lowest first: the stack holds `1a` and `1d` in slots 1 and 3, slot 2 empty, and the region offers `1c` too; `1c` takes slot 2 |
| R21 | A zone gone: the stack holds `1a` to `1d` and the region no longer offers `1d`; it keeps slot 4 in the deploy, its subnet stays in the record, and the progress lines count four zones |
| R22 | Six slots taken and a new zone: the stack holds `1a` to `1f` and the region offers `1a` to `1e` and `1g`; `network` fails after two AWS calls, before the deploy, with operator.md's `agentspace: The network stack in us-east-1 has no empty zone slot for us-east-1g, a zone us-east-1 now offers; network changes nothing. Bring it to Terry.`, writes nothing and makes no folder |
| R17 | No line of stdout or stderr of any run holds `vpc-` or `subnet-` followed by 8 or more hex digits |

**The script's cases** are named in its own output, `PASS <case>` or `FAIL <case>: <why>`. The stand-in's
fixtures hold three public subnets (2a, 2b, 2c) and two the script MUST ignore: a subnet in 2a that maps a public
IP but is routed through a NAT gateway, and a subnet in 2b that is routed to the internet gateway through the
main route table but maps no public IP. 2a and 2c are associated to a route table of their own; 2b has no
association, so it takes the main one.

| Case | What it shows |
|---|---|
| `three-zones-*` | Exit 0; `regions.json` is written exactly with us-east-2's three zones and the three public subnets, and no before-copy when there was no file; `stack-parameters.json` is untouched; every call is a read of subnets or route tables with `--region us-east-2` right after the operation; the first call asks for the parameters' `SubnetId`, and the rest are filtered by its VPC; the output is counts and yes or no, with no ID |
| `two-in-a-zone-*` | A zone with two candidates exits 4 and writes nothing |
| `none-found-*` | A VPC with no public routed subnet exits 4 and writes nothing |
| `keeps-the-other-network-*` | A `regions.json` that exists is copied to `regions.json.before-v1.11` first, byte for byte; the result keeps `current` and the us-east-1 network and adds us-east-2 after it; no ID is printed |
| `second-run-*` | A second run exits 4 and changes nothing |
| `already-lists-us-east-2-*` | A file that already lists us-east-2 exits 4, writes nothing and makes no copy |
| `copy-exists-*` | A file with `regions.json.before-v1.11` beside it exits 4 and writes nothing |
| `version-a-string-*`, `upper-case-member-*`, `member-twice-*` | A `regions.json` the Rust reader refuses (`version` the string `"0"`, a member named `Version`, `current` named twice) exits 4 and writes nothing, one pair of results each |
| `no-run-printed-an-id` | No run's output holds an ID's shape |

**Every ID in these cases is made up**, in AWS's shapes with a marker (`vpc-0a0a0a0a0a0a0a0a0`,
`subnet-0b0b0b0b0b0b0b0b1`), and no case reads or writes a real `hosts.json`, `regions.json` or
`stack-parameters.json`. **A reason names what differs and counts, and MUST NOT quote an output, a path or an ID.**

**What was shown, and what was not.** The lane runs only on Windows, so the writer of `test-region-network.ps1`
ran it on `linux/arm64` in a scratch driver that stood in for the harness's functions, in two ways. **First, against
a scratch fake of the operator**, a small pwsh program. The first round's fake was written from the writer's
tasking, which summarized the spec, and not from [operator.md](operator.md#region) itself, and it was wrong where
the summary was silent: it printed `region`'s listing on stdout and printed no progress line, so the file looked for
the listing on stdout and required an empty stderr from a success, and 12 of its 28 results failed against the Rust
operator (the review's finding). The fake and the file were then corrected from operator.md's `region` and `network`
sections at 37d2572: the listing and every progress line are on stderr and stdout holds nothing
([Streams](operator.md#streams)), a success is exit 0, an empty stdout and no `agentspace: ` line, a failure's one
`agentspace: ` line is the last on stderr, `network` passes all six slots, and an update reads the stack's slots from
its `Stacks[0].Parameters`. **Second, against the Rust operator itself**, built from an extraction of 37d2572 with
`cargo build -p agentspace-operator` and run in the fake's place by the same driver: **all 35 results passed.** The
corrected fake passed all 35 results too, and each of 41 loosened fakes failed the results its row names in the
file's header, and no others; the five new cases R18 to R22 are each failed by a loosened fake of its own
(`slots-by-name`, `new-zone-last-slot`, `gone-zone-dropped` and `gone-zone-unrecorded`, `full-slots-deploys`), and
`listing-on-stdout` fails R1, R2 and R3a. **Not shown that way:** the Windows `.cmd` wrapper of the stand-in and the
quoting of `=` and `,` through `cmd.exe`, which the Windows runner's run shows.

The script's test, `test-set-v111-us-east-2-zones.ps1`, holds 30 results: its first 24 ran against a pwsh stand-in
for the script, written from the spec, which passed all of them, and each of seven loosened stand-ins (it counts a
subnet with no public IP, it counts one with no igw- route, it takes two candidates in a zone, it makes no copy, it
takes a second run, it ignores the copy, it prints the VPC's ID) failed the cases its name says. Its last six, the
three refusals `version-a-string-*`, `upper-case-member-*` and `member-twice-*` that the third fixer added at
ee97ab6, ran against the story's own script only. **It ran against the story's own
`set-v111-us-east-2-zones.ps1` at 37d2572 on `linux/arm64` and passed all 30.**

### v1.11-T01-S03's cases and plants

**RFC 2119 keywords again.** E1.11-T01-S03 (#0495; D183 R1, R2, R7 and Z1 to Z4, D184 L3 and L4) makes a
creating `deploy` choose its zone and its region: a new stack goes in the zone with the fewest agentspace hosts
that offers the platform's whole size ladder, in the current region, and its record names that region; and a
provisioning run whose creating `deploy` finds no zone for its type answers the leases that type belongs to
`unsatisfiable`, makes no stack and fails. Its cases are below, with the plants `zn1` to `zn12`, whose patches are
`conformance/operator/plants/patches/zn1.patch` to `zn12.patch`
([their README](../conformance/operator/plants/README.md#the-v111-zone-plants)). **A build older than this story's fails the
cases that make a stack in a zone**, which read nothing of `regions.json`; **a v1.11 build MUST pass every
result line.**

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-unmet-host-deploy-zone.ps1`, new | Cases 1 to 15 below, 41 results, each naming its plants; it runs on Windows alone, in the harness's throwaway home, with a `regions.json` the file writes | [operator.md, deploy](operator.md#deploy) | #0495 |
| `conformance/operator/test-unmet-host-provision-zone.ps1`, new | Scenarios A to C below, 17 results, each naming its plants; `provision -Host` with `pending` leases and a network whose zones lack a lease's type, through `host-provision-common.ps1`'s stand-ins; it runs on Windows alone, in the harness's throwaway home, with a `regions.json` the file writes (the architect's ruling A, 2026-12-18) | [operator.md, provision](operator.md#provision), step 4.4; [deploy](operator.md#deploy), "Where a new host goes"; [driver.md, Unsatisfiable requests](driver.md#unsatisfiable-requests) | #0495 |

| Case | What it shows |
|---|---|
| 1 | With three zones that offer the whole ladder and six hosts in us-east-2a, the new stack takes us-east-2b's subnet and the network's VPC, after the existence check, one offerings read and one hosts read, the image read, `cloudformation deploy` and step 5's read, in that order |
| 2 | A tie goes to the first zone by name, whatever order the network and the answers list the zones in: one host in each of three zones, the tie of two zones with one host each against a third with two, and no host in the region at all |
| 3a, 3b | A zone that lacks one type of the ladder, in 3a from v1.13 the `8xlarge` type of `2xl` alone (D193 X5), is passed over for a zone with a host, however empty it is; a zone with the whole ladder and no subnet in the network is never chosen |
| 4 | With no zone offering the whole ladder, the candidates are the zones that offer the size asked, and the fewest hosts wins among them |
| 5a, 5b | With no zone offering the size asked, nothing is made and the message is the spec's, with the existence check and the offerings read the only calls, and `hosts.json` as it was: once with every zone offering the ladder but not the type, once with an offerings answer of no zones |
| 6a, 6b | With no `regions.json`, or one that names us-east-2 and lists no network, the stack takes `stack-parameters.json`'s `SubnetId` and `VpcId`, and neither the offerings nor the hosts are read |
| 7a, 7b | A current region other than us-east-2 with no network listed is refused with the spec's line after the existence check and no other call, with `hosts.json` as it was |
| 8a to 8d | The record of a creation: us-east-1 current, with a network listed, has `region` us-east-1 before `cloudformation deploy` is called, after a creation that fails at step 5 and after a deploy that fails; us-east-2 current has no `region`, with a network and with no `regions.json` |
| 9a, 9b | A stack that exists is updated with no `--parameter-overrides`, and with `InstanceType=<type>` alone under `-InstanceType`: no `SubnetId`, no `VpcId`, no zone read |
| 10 | Each malformed or failed answer of the two new reads: no member, a member that is not a list, an element with no `InstanceType` or `Location` (or `Instances`, `Placement` or `AvailabilityZone` for the hosts), a failed read and an expired sign-in, each with its own line exactly as `zone.rs` words it, and no call after it |
| 11a, 11b | With us-east-1 current and a network listed, the offerings read, the hosts read, the image read, `cloudformation deploy` and step 5's read each carry `--region us-east-1` once, the existence check carries the record's us-east-2, and the progress line names us-east-1; with us-east-2 current and both networks listed every call carries us-east-2 |
| 12 | A `linux/amd64` host's offerings read names that platform's six types (five until v1.13; D193), and its image and type are passed last |
| 13 | A size asked that is not in the ladder is the seventh type of the offerings read, after the ladder's six (D193) |
| 14 | A stack that exists, whose record names us-east-1, is updated with every call naming us-east-1, though the current region is another and `regions.json` is not valid, and the record keeps its region |
| 15a to 15c | A `regions.json` that is not JSON, one that is JSON of another form with no `networks`, and one that is a folder each fail a creation with exit 1 and the spec's line (`is not valid` or `Cannot read`), after the existence check and no other call |

**Every ID in the file is made up and holds the file's test markers**, and no result quotes an answer, a
path or an ID: **a reason names what differs and counts**. The file starts no ssh and no scp: each case ends
at step 5 or before it.

**The provisioning cases** are in `test-unmet-host-provision-zone.ps1`, which seeds a `creating` host record of the
project `agentspace`, `pending` leases and a `regions.json` whose network lists three zones, each offering the
whole ladder but `m9g.2xlarge`, `l`'s type, and runs `provision -Host agentspace`. The stand-in `aws` answers the
existence check "no such stack" and the one offerings read, and nothing else: no answer is made up for a call the
spec says is not made. Each scenario's results begin with its letter.

| Scenario | What it shows |
|---|---|
| A, 5 results | One `pending` lease sized `l`, us-east-2 current: exit 1 with the no-zone message last; the calls are the existence check and the offerings read alone, with no hosts read, image read, `cloudformation deploy`, `ssm`, `ssh` or `scp`; the lease is `unsatisfiable` with exactly one reason, `no_capacity`, the driver's message for its project and size, and only `state` and `reasons` change; the log holds `run begun`, `place refused lease=<id>` and `deploy failed type=m9g.2xlarge reason=<message>`, in that order, as `provision.rs` writes them; the record is `failed` with no instance, swimcoach's record as it was, `provision.lock` released and the operator's folder removed |
| B, 7 results | The same five for two `pending` leases, sized `l` and `s`, and a `pending` `l` lease of another project; and only the `l` lease is refused, the `s` lease and the other project's staying as they were member for member (the architect's ruling A: a lease whose type some zone offers stays `pending`); and a later run, with an offerings answer that holds nothing, sizes by the `s` lease alone, refuses it with the message for `m9g.large`, and leaves the `l` lease exactly as the first run left it |
| C, 5 results | As A with us-east-1 current and a network listed for it: the existence check names the record's us-east-2, the offerings read names us-east-1, and the no-zone message says so |

**The plants.** Each is one edit of one file under `crates/`, written against the story's head. **A result is
tagged, in one `(plants ...)` tag, with every plant that makes it fail, and with no other**, so a planted run of
the file MUST show an untagged `FAIL` count of 0. A result no plant can reach says `(no plant: <why>)`: case 3b,
case 8's us-east-2 results, cases 9, 10 but for its two offerings results, 14 and 15, which no one edit of
the story reaches. **The provisioning file's results are tagged the same way**; its one result with no plant is
the record at the end of each scenario (every plant ends the run at the same step, so the record is left the same
whether or not a lease is refused). A planted run of either file MUST show an untagged `FAIL` count of 0. **From
v1.15 eight results of `test-gpu-host-zone.ps1` are tagged with these plants too**, since a creation at a GPU type goes
through the same code ([v1.15-T01-S02's](#v115-t01-s02s-cases-and-plants)), and a planted run of that file and of
`test-gpu-host-type.ps1` MUST show the same count of 0; `zn2`, `zn7` to `zn10` and `zn12` fail no result of the two. The
story's Rust tests carry no plant's id, so the fourth column is empty and the fifth lists every Rust test that
fails.

| Plant | The edit | Results tagged with it, which MUST fail | Rust tests named for it, which MUST fail | Other Rust tests that fail under it |
|---|---|---|---|---|
| `zn1-fewest-most` | `zone.rs`'s `pick` takes the most hosts: `n < least` is `n > least` | 13: cases 1, 2 (the tie among the fewest), 3a, 4, 11a, 11b, 12, 13, and from v1.15 5 of `test-gpu-host-zone.ps1`: A to E | None | `a_creation_in_another_region_names_it_in_every_call_and_records_it_first`, `a_creation_in_us_east_2_with_a_network_chooses_a_zone_and_writes_no_region`, `a_tie_goes_to_the_first_zone_in_name_order_whatever_the_networks_order`, `a_zone_lacking_one_ladder_type_is_passed_over_however_empty`, `six_hosts_in_2a_and_none_elsewhere_places_a_new_host_in_2b`, `with_a_network_the_chosen_zones_subnet_and_the_networks_vpc_are_used`, `with_no_full_ladder_zone_the_zones_offering_the_size_asked_are_the_candidates`, `a_new_gpu_host_goes_where_the_plain_ladder_and_its_models_are_both_offered`, `a_new_plain_windows_host_asks_for_what_it_asked_before` |
| `zn2-tie-last` | `zone.rs`'s `pick` takes the last of a tie: `n < least` is `n <= least` | 8: cases 1, 2 (three results), 11a, 11b, 12, 13 | None | `a_creation_in_us_east_2_with_a_network_chooses_a_zone_and_writes_no_region`, `a_tie_goes_to_the_first_zone_in_name_order_whatever_the_networks_order`, `a_zone_with_no_subnet_is_never_chosen`, `six_hosts_in_2a_and_none_elsewhere_places_a_new_host_in_2b`, `with_a_network_the_chosen_zones_subnet_and_the_networks_vpc_are_used`, `a_new_plain_windows_host_asks_for_what_it_asked_before` |
| `zn3-no-ladder` | `zone.rs`'s `candidates` asks only for the size asked, not the whole ladder | 3: case 3a, and from v1.15 2 of `test-gpu-host-zone.ps1`: C, D | None | `a_zone_lacking_one_ladder_type_is_passed_over_however_empty`, `windows_ladder_is_judged_without_xs`, `a_new_gpu_host_goes_where_the_plain_ladder_and_its_models_are_both_offered` |
| `zn4-no-fallback` | `zone.rs`'s `candidates` has no fall-back to the zones that offer the size asked | 2: case 4, and from v1.15 1 of `test-gpu-host-zone.ps1`: E | None | `with_no_full_ladder_zone_the_zones_offering_the_size_asked_are_the_candidates`, `windows_ladder_is_judged_without_xs`, `a_new_gpu_host_goes_where_the_plain_ladder_and_its_models_are_both_offered` |
| `zn5-count-no-zone` | `zone.rs`'s `creation_placement` has no refusal before the hosts read, so a count is read with no candidate | 16: cases 5a, 5b, and 13 of `test-unmet-host-provision-zone.ps1`'s, every result of scenarios A to C but each one's record result, and scenario B's one on the leases left as they were; and from v1.15 1 of `test-gpu-host-zone.ps1`: I | None | `a_run_whose_type_no_zone_offers_refuses_its_leases_and_makes_no_stack`, `with_no_candidate_no_count_is_made_and_the_answer_is_no_zone`, `a_new_gpu_host_no_zone_offers_makes_no_stack_and_changes_nothing`, `a_run_no_zone_can_make_a_gpu_host_for_refuses_the_model_and_not_the_plain_lease` |
| `zn6-no-net-reads` | `zone.rs`'s `creation_placement` reads for a network that is not listed, in place of taking the file's pair | 4: cases 6a, 6b, 8d, and from v1.15 1 of `test-gpu-host-zone.ps1`: F | None | Nine: `a_creation_with_no_network_takes_the_files_pair_and_makes_no_zone_read`, `a_missing_stack_is_created_with_the_creation_parameters_alone`, `a_new_stack_needs_subnet_and_vpc_before_any_change`, `a_new_stack_on_another_platform_gets_its_image_parameters_and_type`, `an_image_that_cannot_be_read_fails_before_any_change`, `instance_type_comes_last_on_a_create_and_alone_on_an_update`, `deploys_file_failures_come_after_the_existence_check_alone`, `with_no_network_the_files_pair_is_used_and_neither_read_is_made`, `a_new_gpu_host_with_no_network_listed_makes_no_zone_read` |
| `zn7-no-refusal` | `deploy.rs`'s `creation_regions` never refuses a current region that has no network | 2: cases 7a, 7b | None | `a_current_region_with_no_network_is_refused_before_anything_changes` |
| `zn8-no-record-region` | `deploy.rs`'s creation writes no `region` to the record | 2: cases 8a, 8b | None | `a_creation_in_another_region_names_it_in_every_call_and_records_it_first`, `a_run_that_creates_its_host_in_another_region_starts_it_there` |
| `zn9-create-default` | `deploy.rs`'s creation names us-east-2, the default, in its calls and record, not the current region | 7: cases 8a, 8b, 11a, and scenario C's exit, calls, lease and log results of `test-unmet-host-provision-zone.ps1` | None | `a_creation_in_another_region_names_it_in_every_call_and_records_it_first`, `a_run_that_creates_its_host_in_another_region_starts_it_there`, `a_run_whose_type_no_zone_offers_refuses_its_leases_and_makes_no_stack`, `a_refused_creation_reads_its_events_in_the_region_it_deployed_in` |
| `zn10-offerings-empty` | `zone.rs`'s `read_offerings` takes an answer with no list as an empty one | 2: cases 10's answer with no member and answer whose member is not a list | None | `a_malformed_offerings_answer_names_its_member_and_nothing_of_the_answer` |
| `zn11-refuse-none` | `pending.rs`'s `refuse_unoffered` refuses no lease: its filter takes a type only when `false` holds besides | 8: 7 of `test-unmet-host-provision-zone.ps1`, scenarios A, B and C's lease and log results, and scenario B's later run; and from v1.15 1 of `test-gpu-host-zone.ps1`: K | None | `a_lease_refused_for_no_zone_is_never_tried_again`, `a_size_with_no_type_in_the_column_is_never_refused`, `an_unoffered_lease_whose_leftovers_cannot_go_stays_pending_and_the_rest_go_on`, `every_unoffered_lease_is_refused_and_its_leftovers_removed`, `only_the_keys_pending_leases_whose_type_is_unoffered_are_refused`, `a_creation_with_no_zone_refuses_the_unoffered_leases_then_fails_the_deploy`, `a_run_whose_type_no_zone_offers_refuses_its_leases_and_makes_no_stack`, `a_refusal_for_a_plain_type_leaves_every_gpu_lease`, `a_gpu_lease_made_after_a_plain_decision_stays_pending` |
| `zn12-refuse-all` | `pending.rs`'s `refuse_unoffered` refuses every pending lease of the host's project and platform, whatever the zones offer: its filter takes a type whether or not it is offered | 3 of `test-unmet-host-provision-zone.ps1`: scenario B's log result, its result on the leases left as they were, and its later run | None | `a_lease_refused_for_no_zone_is_never_tried_again`, `a_size_with_no_type_in_the_column_is_never_refused`, `only_the_keys_pending_leases_whose_type_is_unoffered_are_refused`, `a_creation_with_no_zone_refuses_the_unoffered_leases_then_fails_the_deploy`, `a_run_whose_type_no_zone_offers_refuses_its_leases_and_makes_no_stack`, `a_refusal_for_a_plain_type_leaves_every_gpu_lease` |

**What was run, and what was not.** The Windows lane runs only on Windows, and this file has not run there: its
runs, plants included, are the turn's Windows runner's. On the EC2 host a driver that is not committed ran the
whole file against a Linux build of the story's head with a stand-in `aws` that names its interpreter by full
path and tripwires for ssh and scp, after one call that proved the stand-in is what the operator runs. **One
scratch edit of that build is not the story's**: the CA check, which fails closed on Linux before the image read.
The first runs, before the story was rebased on S01 (#0493) and S02 (#0494), needed a second, the hosts schema's
`region` member, which S01 adds; on `main` with both merged it is no longer needed and was not applied. **At the
story's rebased head, with the CA stand-in all 41 results pass; without it 24 pass and 17 fail, each at the CA
check** (cases 1 to 4, 6, 8, 11, 12 and 13, every one that makes a stack). Each plant failed exactly the results
tagged with it and none besides: `zn1` to `zn7` and `zn10` to `zn12` at the head before the rebase, with both
scratch edits, and `zn8` and `zn9`, remade for the rebased `deploy.rs`, at the rebased head with the CA stand-in
alone (2 and 3 results, `scripts\plant-verdict.ps1` reading each as caught with no untagged `FAIL`). **Each plant
was compiled natively and for `x86_64-pc-windows-msvc`, and its crates' tests were run** (`cargo test -p
agentspace-sync -p agentspace-driver-ec2 --no-fail-fast`, with `-- --include-ignored` on a tree with S01's schema
member before the rebase); the Rust tests that fail under `zn8` and `zn9` were read again at the rebased head,
where no test of the story is ignored.

**The provisioning file was run the same way**, in a second scratch driver for `host-provision-common.ps1`: it
replaces that file's Windows stand-ins (`.cmd` programs and drive-letter paths) with shell wrappers that name
`pwsh` by full path and start a stand-in `aws`, which logs each call and answers from the scenario, and `ssh` and
`scp`, which are tripwires, and it shows each wrapper before any case runs. No call is answered that the spec says
is not made. Against the story's head with the same two scratch edits all 17 results pass, and at the rebased head
all 17 pass with the CA stand-in and without it, since every scenario ends before the CA check; against each plant
the failing results are exactly the ones tagged with it (`zn5-count-no-zone` 13, `zn9-create-default` 4,
`zn11-refuse-none` 7, `zn12-refuse-all` 3), `scripts\plant-verdict.ps1` reads each as caught with no untagged
`FAIL`, and the other eight plants fail none of them. `test-unmet-host-deploy-zone.ps1`'s 41 results pass under
`zn11` and `zn12`, which edit the driver's refusal and not the zone choice.

### v1.12-T01-S01's cases and plants

**RFC 2119 keywords again.** E1.12-T01-S01 (#0502; D187, D188) makes `create`, `renew`, `touch` and every
`--wait` check that the caller's AWS sign-in works, and fail at once with the error code `sign_in_expired`,
writing nothing, when it has expired or is missing ([lease-api.md, The sign-in
check](lease-api.md#the-sign-in-check); [driver.md, check_sign_in](driver.md#check_sign_in)). **The installed
v1.11 programs fail `test-sign-in-expired.ps1`**, since they make no check; **a v1.12 build MUST pass every
result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-sign-in-expired.ps1`, new | The cases below, 40 results with a CA, each in a home of its own; SKIPPED when no CA could be made | [lease-api.md, The sign-in check](lease-api.md#the-sign-in-check), [Messages](lease-api.md#messages); [driver.md, check_sign_in](driver.md#check_sign_in) | #0502 |
| `conformance/lease-cli/harness.ps1`, changed | No case of its own: the AWS stand-ins, the default one the lease CLI is given, and the `Remove-ConformanceHome` result for a stand-in asked anything else | [The harness](#the-harness) | #0502 |
| `conformance/lease-cli/lease-check-support.ps1`, changed | No case of its own: the pinned messages, and the check that no message names a backend leaves out a whole pinned `sign_in_expired` message, which names `aws login`, and nothing else | [lease-api.md, Messages](lease-api.md#messages) | #0502 |
| `conformance/lease-cli/lease-cli-common.ps1`, changed | No case of its own: `sign_in_expired` exits 1 | [lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors) | #0502 |
| `conformance/lease-cli/test-help.ps1`, changed | One result more: the exit code 1 line of `agentspace lease`'s help (no plant: none of v1.12's plants edits the help) | [lease-api.md, `agentspace lease`](lease-api.md#agentspace-lease) | #0502 |
| `conformance/lease-cli/test-unmet-release-ends-connections.ps1`, changed | No result added: R7's release is given the default AWS stand-in | [The harness](#the-harness) | #0502 |
| `conformance/keeper/test-unmet-keeper-idle.ps1` (A14), changed | A14 names an AWS stand-in of its own, and has one result more | [keeper.md, The idle backstop](keeper.md#the-idle-backstop) | #0502 |

| Cases | What they show |
|---|---|
| `SI1` to `SI5` | `create` with an expired session, on a host that would answer `pending` and on one that would answer `ready`, with `--wait`, with no credentials and with an `ExpiredToken` answer: exit 1, empty stdout, one error document that is valid, holds `code` and `message` alone and gives the pinned message; every file under the home's `.agentspace` and `.ssh` byte for byte as it was, no provisioning run started and one call made |
| `SI6`, `SI7` | The same for `renew` and `touch` of a `ready` lease, with no ssh connection |
| `SI8`, `SI9` | The same for `get --wait` of a `pending` and of a `ready` lease, its message saying the lease is unchanged |
| `SI10`, `SI11` | The order: a `renew` of an ID no lease has is `sign_in_expired`, not `not_found`, and a `renew` and a `touch` of a released lease are not `invalid_state` |
| `SG1` to `SG5` | With a sign-in that works, `create`, `renew`, `touch` and `get --wait` print what they did before, `get --wait` byte for byte as `get` does, each after exactly one call, `sts get-caller-identity --region <current region> --output json`; a `regions.json` naming us-east-1 gives that region |
| `OF1` to `OF8` | A check that fails for another reason goes on with an empty stderr and keeps the answer in no file: AccessDenied, a connection that failed, a certificate that has expired and `Signature expired`, each also in capital letters where the spec's exception is by any letter case, a program that cannot be run, and a call that does not end, which goes on after about 20 seconds with its process tree ended |
| `NC1` to `NC6` | No call for a usage error, a value error, every help, `get` without `--wait`, `list` and `release`, with an expired session named. These are controls and carry no plant |
| `W1` to `W3` | A sign-in that expires during a wait: `create --wait` releases its lease and names it; `get --wait` leaves the record byte for byte; and a wait that ends within 20 seconds makes one call |
| `W4` to `W6` | A `create --wait` whose lease has become `ready` by then releases it all the same; one whose lease has become `unsatisfiable` prints it, exit 0; and one that cannot release its lease says so, names the command that does, and leaves the record not released. **The stand-in makes the change before it answers**, so no case races the wait |
| `W7` | A second check that fails for another reason does not end the wait |
| `AI1` | The account ID the check's call answers is in no output and in no file of the home |

**A case in which the sign-in expires during a wait bounds it at 60 seconds** and takes about 25, since a wait
checks again only 20 seconds after its last check ended.

**The plants** (one fault each; a result's tag names the plants it MUST fail under). Their patches are
`conformance/lease-cli/plants/patches/pl18.patch` to `pl21.patch`
([their README](../conformance/lease-cli/plants/README.md#the-v112-sign-in-plants)).

| Plant | The fault | The results tagged with it |
|---|---|---|
| `pl18-no-check` | The CLI never asks the driver to check the sign-in, at the start or during a wait | `SI1` to `SI11`, `SG1` to `SG5`, `OF1` to `OF6`, `OF8`, `W1` to `W7`, `AI1`, and A14's AWS result |
| `pl19-check-late` | `create`, `renew` and `touch` check the sign-in after their records are written, not before the lock, and fail with the same message | `SI1` to `SI7`, `SI10`, `SI11` |
| `pl20-no-wait-check` | A wait never checks again after its start | `W1`, `W2`, `W4` to `W7` |
| `pl21-all-expired` | Every outcome of the check but success is `expired` | `OF1` to `OF8`, `W7` |

- **What no case shows:** that the real AWS CLI's text for an expired sign-in is the text the check reads,
  which is a live check, and a wait whose check runs to its 20-second bound.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the EC2 host, and
  not run there. Their runs, plants included, are the turn's Windows runner's.

### E1.12-T02-S01's cases and plants

**RFC 2119 keywords again.** E1.12-T02-S01 (#0504; D189) gives every holder a pass starts
`-o ConnectTimeout=120`, so that a holder whose connection never comes up ends itself, and keeps a
holder under the earlier command, without the option, trusted
([keeper.md, The holder command](keeper.md#the-holder-command)). **A build of the story MUST pass every
result line.** A build that starts its holder without the option fails the two checks tagged
`hc1-no-connect-timeout`.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/keeper/test-keeper.ps1`, changed | Three cases more: `Keep: a holder under the earlier command`, `Stop on release: a holder under the earlier command` and `Watch: a keeper adopts a holder under the earlier command`. `Start` requires the whole command line, with the option. `Watch: backoff resets after a long-lived holder` has two checks more: the proven holder that ends by itself gets the release grace with no backoff line, and a new start follows | [keeper.md, The holder command](keeper.md#the-holder-command), [Fast failures and backoff](keeper.md#fast-failures-and-backoff), [Release grace](keeper.md#release-grace) | #0504 |
| `conformance/keeper/keeper-common.ps1` and `keeper-hosts-common.ps1`, changed | No case of their own: the stand-in holder runs the started command, or, from `Start-Stub` and `Start-TrustedHolder` with `-EarlierForm`, the earlier one | [keeper.md, The holder command](keeper.md#the-holder-command) | #0504 |
| `conformance/keeper/test-keeper-helpers-scope.ps1`, changed | No result added: its holder-shaped stubs run the started command | [keeper.md, The holder command](keeper.md#the-holder-command) | #0504 |
| `conformance/lease-cli/test-unmet-release-ends-connections.ps1`, changed | R3 ends eleven stand-ins, both forms of the keeper's holder among them, and R6's stand-in runs the started command | [driver.md, Conformance cases for v0.08](driver.md#conformance-cases-for-v008) | #0504 |

- **The stand-in for ssh.exe does not connect**, so no case shows that `ConnectTimeout` ends a holder.
  The case that ends a proven holder shows what the keeper does after such a holder ends: its stand-in
  ends by itself after about 10 seconds, proven under `-FastFailureSeconds 2`. No case runs a proven
  holder under the default threshold of 60 seconds.
- **The plants** are three, and [conformance/keeper/holder-command-plants.md](../conformance/keeper/holder-command-plants.md)
  has each one's run and what it shows: `hc1-no-connect-timeout`, `hc2-old-form-refused` and
  `hc3-any-timeout`. No conformance check tells `hc3-any-timeout` apart, since a matcher that fails its
  own check fails every pass; the crate `agentspace-keeper-files`'s tests name it.

### v1.13-T01-S04's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S04 (#0514; D191 I4, I5, F7) has a keeper's proof-of-life
check judge a `status -All` that exits 1 host by host, and has a `grace` or `backoff` line say that the
host refused the board's ports ([keeper.md, The idle backstop](keeper.md#the-idle-backstop),
[The holder's log](keeper.md#the-holders-log)). **A build of the story MUST pass every result line.**
A keeper from before the story fails A18, A19, A21, A22, R1 and R1b.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/keeper/test-unmet-holder-refused.ps1` | R1 to R6, each with a result line named `keeper.md#the-holders-log (R<n>): ... (plant <id>-<name>)`, or `(no plant: <why>)`. A holder the keeper started that prints the refusal and ends gets the reason on its `grace` line (R1) or its `backoff` line (R1b), with the same seconds as without it, and the next start still waits them. No reason for another error (R2), for an adopted holder (R3), for a log rotated since the start (R4), for an earlier holder's refusal already in the log (R5), or for a holder the keeper stopped (R6). `-Case` takes a wildcard on a case's ID, and `R1` selects R1b too | [keeper.md, The holder's log](keeper.md#the-holders-log), [Release grace](keeper.md#release-grace), [A keeper's own lines](keeper.md#a-keepers-own-lines) | #0514 |
| `conformance/keeper/ssh-refused-stub.cmd`, new | No case of its own: the stand-in holder of R1 to R6. It prints one line, then prints what the case puts beside it, when the case puts it there, for about 10 minutes at the most, and exits 255 after the text of `say.txt` | [keeper.md, The holder command](keeper.md#the-holder-command) | #0514 |
| `conformance/keeper/test-unmet-keeper-idle.ps1`, changed | A18 to A22 ([the proof-of-life section](#v105-t01-s03s-proof-of-life-cases-and-plants)), and A9's report names no host. ka15 is redefined, and A20 carries it in A9's place | [keeper.md, The idle backstop](keeper.md#the-idle-backstop) | #0514 |
| `scripts/live/real-ssh-refusal.ps1`, new | Not a check of the suite: one run with real ssh and a private sshd it starts on a free port, which shows that an ssh refused a port under `ExitOnForwardFailure=yes` exits, not 0, and prints the words the keeper matches. It exits 0 for a pass, 1 for a failure and 2 when it could not run | [keeper.md, The holder's log](keeper.md#the-holders-log) | #0514 |

- **The stand-in does not connect**, so no case shows that real ssh prints the words. The one run of
  `real-ssh-refusal.ps1` shows it, on the machine it ran on.
- **No case shows a start that fails, or a holder log that cannot be read or is shorter than at the
  start**, each of which adds nothing. [keeper.md, The holder's log](keeper.md#the-holders-log) leaves
  these, and the bound on what is read, to the keeper crate's own tests.
- **The new plants** are nine, `kf1` to `kf5` and `ka25` to `ka28`; `ka15`, redefined, has a patch as well, and
  [conformance/keeper/holder-refused-plants.md](../conformance/keeper/holder-refused-plants.md) has
  each one's patch, run and what it fails.

### v1.13-T01-S06's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S06 (#0510; D191) adds `agentspace project create`, which
puts a project on the list, has its GitHub token stored and prints its entry
([lease-api.md, `agentspace project create`](lease-api.md#agentspace-project-create)). **A build of
the story MUST pass every result line.**

| File | Cases it holds | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-project-create.ps1` | 94 results: PC1 to PC20 and PC23, below | [lease-api.md, `agentspace project create`](lease-api.md#agentspace-project-create), [state.md, The project list](state.md#the-project-list) | #0510 |
| `conformance/lease-cli/test-project-create-console.ps1` | 2 results: PC21 and PC22, at a real console | [lease-api.md, `agentspace project create`](lease-api.md#agentspace-project-create), [operator.md, `github-token`](operator.md#github-token) | #0510 |

| Cases | What they show |
|---|---|
| PC1 to PC3 | A first project, a second whose owner comes from the list, and a list a person wrote, each written compact with every other entry as it was |
| PC4 and PC5 | Each platform and alias, and each refusal of `--platform` |
| PC6 and PC7 | The accepted forms of the name and the repository, and each refusal of the command line and the values |
| PC8 and PC9 | A repeat that agrees leaves the list byte for byte, and one that differs is `invalid_value` |
| PC10, PC11 and PC23 | No one owner is `usage`, and a list that cannot be read, or cannot be replaced, is `internal`, each leaving the list as it was |
| PC12 and PC13 | The host registry's lock: `internal` after 30 seconds, and a wait that succeeds when the lock is let go |
| PC14 | With no console, a token waiting on a standard input held open is not read, and the command ends |
| PC15 and PC16 | A token already stored is `stored` with an empty stderr, and a file that cannot be used is `missing` |
| PC17 and PC18 | No AWS call and no provisioning run, and a `lease create` that adds nothing to the list |
| PC19 and PC20 | The help of the three levels, and two creates at once, both listed after |
| PC21 and PC22 | At a console, a typed token is stored and never shown, and Enter alone stores nothing |

| Plant | Fault | Results tagged |
|---|---|---|
| `pc1-ignores-platform` | `--platform` is checked and then ignored, and the project gets `linux/arm64` | Six of PC4 |
| `pc2-repeat-rewrites` | A repeat rewrites the entry, dated today, and says `created` true | PC8 |
| `pc3-differs-accepted` | A repeat that differs from its entry is accepted | PC9 |
| `pc4-first-owner` | With two owners, the first is taken | One of PC10 |
| `pc5-invalid-list-empty` | A list that is not valid is read as empty and written over | Four of PC11 |
| `pc6-no-lock` | The host registry's lock is not taken | PC12 and PC13 |
| `pc7-always-console` | The command takes itself to be at a console always | PC14 |
| `pc8-token-on-stderr` | A stored token is written to stderr | PC15 |
| `pc9-drops-members` | Adding an entry drops the other entries' `platforms` and `repository` | PC2, PC3 and PC20 |
| `pc10-no-owner-added` | A project is added though no owner can be found | Three of PC10 |
| `pc11-writes-in-place` | The old list is emptied before it is replaced, so a write that fails loses it | PC23 |
| `pc12-refused-but-changed` | A repeat that differs is refused, but its entry is dated today all the same | PC9 |
| `pc13-sorts-platforms` | The platforms are written sorted by name, not in the order given | One of PC4 |
| `pc14-operator-stdout` | What the operator prints goes to stdout, beside the document | PC21 and PC22 |

- **What no case shows:** that the console is the test `project create` makes on both standard input
  and standard error, since each case has both or neither; that the lock is let go before the
  token step; that at a console a stored token is left alone, an entry with no repository asks for none,
  and a token that cannot be used is asked for again; the `internal` errors of no home folder, of a lock
  that cannot be opened, and of a stdout that cannot be written once the project is added; and the order
  of an entry's members. **`agentspace-cli`'s own tests hold all of these but the first**, with a
  stand-in for the console.
- **PC14, PC21 and PC22 need the operator beside the program under test**, and are SKIPPED without it.
- **The lane runs only on Windows.** On the EC2 host both files were parsed and alias-checked, and the
  bodies of PC1 to PC20 ran against a Linux build behind a stand-in for the harness, which shows
  nothing of PC15 or PC16, since a token is stored only on Windows, or of PC23, since Linux replaces a
  file that is held open.

### v1.13-T01-S03's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S03 (#0513; D191 I1 to I3) makes `status -All` read each region's hosts in
three calls: one `ec2 describe-instances`, one `ec2 describe-volumes` and one `ssm describe-instance-information`,
each naming the region's IDs in one filter ([operator.md, Every host at once](operator.md#every-host-at-once--all)).
Its report is what it was, but for a host whose instance is in no element of the answer, and for an expired sign-in
partway through a region's calls, which now ends the report at that region's first host. **An older build fails the
cases that list these calls**; a v1.13 build MUST pass every result line.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-status-all-regions.ps1`, new | The cases below, 28 results | [operator.md, Every host at once](operator.md#every-host-at-once--all), [Calls by command](operator.md#calls-by-command), [AWS failures](operator.md#aws-failures) | #0513 |
| `conformance/operator/host-commands-common.ps1`, changed | No case of its own: the `aws` stand-in answers a call by filter from the per-ID answers, the instance document holds `InstanceId`, a record may name its region, and three helpers give the calls | [The harness](#the-harness) | #0513 |
| `test-unmet-host-commands-all.ps1`, `test-unmet-status-leases.ps1`, `test-unmet-status-going-away.ps1`, `test-unmet-platform-all.ps1` and `test-unmet-windows-hosts.ps1`, changed | Call lists, and, where one host's call alone failed, that host's region; no expected report changed. One case of the going-away file is renamed for its three calls | [operator.md, status -All](operator.md#status--all) | #0513 |

| Cases | What they show |
|---|---|
| `1a` to `1d` | One region of 8 hosts takes 3 calls, 2 with none running, 1 with all terminated and no volume, and none when no record has or needs an ID |
| `2` | Two interleaved regions take 3 calls each, and the report keeps the registry's order |
| `3` | Answers in another order, with foreign, unnamed and repeated elements, are matched by ID |
| `4`, `4b`, `4c` | An instance in no element fails alone; an answer with no `Reservations` array, or an empty one, fails each host of the region |
| `5`, `6a` to `6g` | A missing member fails its host alone, and a running host Session Manager does not name reads `not yet` |
| `7a` to `7c` | A failed call of each kind costs the hosts of its region that needed it, and the next region is read |
| `8a` to `8e` | An expired sign-in at any call ends the command where it is read |
| `9a` to `9c` | A `ready` record with no ID has its stack read first, and a failed read costs that host alone |

**The plants** (one fault each; a result's tag names the plants it MUST fail under) are
`conformance/operator/plants/patches/rg1.patch` to `rg16.patch`
([their README](../conformance/operator/plants/README.md#the-v113-region-read-plants)).

| Plant | Results of the new file that fail, each tagged with it | Rust tests that fail |
|---|---|---|
| rg1 | 27: 1a, 1b, 1c, 2, 3, 4, 4b, 4c, 5, 6a, 6b, 6c, 6d, 6e, 6f, 6g, 7a, 7b, 7c, 8a, 8b, 8c, 8d, 8e, 9a, 9b, 9c | 26 tests |
| rg2 | 2: 3, 4 | `a_bad_member_of_an_instance_fails_its_host_alone_the_first_one_named`, `a_volume_that_is_absent_or_has_no_whole_size_fails_its_host_alone`, `an_agent_with_no_ping_status_fails_its_host_alone`, `an_instance_ec2_does_not_know_fails_its_host_alone`, `each_host_gets_the_values_of_its_own_id_whatever_the_answers_order_and_strangers`, `elements_are_kept_by_their_own_id_whatever_the_order_the_first_one_of_an_id_winning` |
| rg3 | 6: 2, 7a, 7b, 7c, 8e, 9c | `a_failed_call_costs_the_hosts_of_its_region_that_needed_it_and_the_next_region_is_read`, `an_answer_with_no_list_costs_the_hosts_that_needed_it`, `an_expired_sign_in_at_any_call_of_any_region_ends_the_command_at_once`, `each_region_is_read_once_when_the_report_reaches_it_and_the_report_keeps_the_registrys_order`, `status_all_goes_on_past_a_failed_host_and_counts_it` |
| rg4 | 4: 7a, 7b, 7c, 9b | `a_failed_call_costs_the_hosts_of_its_region_that_needed_it_and_the_next_region_is_read` |
| rg5 | 1: 8c | `an_expired_sign_in_ends_the_command_at_a_host_that_did_not_need_the_call` |
| rg6 | 1: 8d | `an_expired_sign_in_ends_the_command_at_a_host_that_did_not_need_the_call` |
| rg7 | 4: 4b, 7a, 7b, 7c | `a_failed_call_costs_the_hosts_of_its_region_that_needed_it_and_the_next_region_is_read`, `an_answer_with_no_list_costs_the_hosts_that_needed_it` |
| rg8 | 7: 5, 6a, 6b, 6c, 6d, 6e, 6f | `a_bad_member_of_an_instance_fails_its_host_alone_the_first_one_named`, `a_volume_that_is_absent_or_has_no_whole_size_fails_its_host_alone`, `an_agent_with_no_ping_status_fails_its_host_alone`, `an_answer_with_no_list_costs_the_hosts_that_needed_it` |
| rg9 | 8: 1a, 1b, 1c, 2, 5, 7b, 7c, 8d | 9 tests |
| rg10 | 2: 4, 4c | `an_answer_with_no_list_costs_the_hosts_that_needed_it`, `an_instance_ec2_does_not_know_fails_its_host_alone` |
| rg11 | 1: 9b | `a_failed_stack_read_costs_its_host_alone_at_its_own_place`, `an_expired_sign_in_ends_the_command_at_a_host_that_did_not_need_the_call` |
| rg12 | 1: 6g | `eight_hosts_of_one_region_are_read_in_three_calls` |
| rg13 | 1: 3 | `each_host_gets_the_values_of_its_own_id_whatever_the_answers_order_and_strangers`, `elements_are_kept_by_their_own_id_whatever_the_order_the_first_one_of_an_id_winning` |
| rg14 | 2: 3, 6d | `a_volume_that_is_absent_or_has_no_whole_size_fails_its_host_alone`, `an_agent_with_no_ping_status_fails_its_host_alone`, `each_host_gets_the_values_of_its_own_id_whatever_the_answers_order_and_strangers`, `elements_are_kept_by_their_own_id_whatever_the_order_the_first_one_of_an_id_winning` |
| rg15 | 1: 4b | `an_answer_with_no_list_costs_the_hosts_that_needed_it`, `an_answer_with_no_list_fails_but_for_volumes_where_it_holds_no_element` |
| rg16 | 2: 3, 6g | `an_agent_with_no_ping_status_fails_its_host_alone`, `each_host_gets_the_values_of_its_own_id_whatever_the_answers_order_and_strangers`, `eight_hosts_of_one_region_are_read_in_three_calls`, `elements_are_kept_by_their_own_id_whatever_the_order_the_first_one_of_an_id_winning` |

**What was run.** On Windows at cddd6f0, 2026-12-23, the new file (26 results then, before `4b` and `4c`), the five
changed files and `test-unmet-guard.ps1`, which shares the stand-in, gave 176 passed, 0 failed and 0 skipped. The
plants ran on the EC2 host alone, through a driver that is not committed, against a Linux build and a stand-in `aws`
that names `pwsh` by its full path. There the new file passed all 28 results, and under each plant it failed exactly
the results in the table; each plant's `cargo test -p agentspace-box -p agentspace-operator --no-fail-fast` gave the
Rust column. Of the other six files, the cases that sign, one that needs a Windows file lock and three of the guard
file fail on Linux, at the story's base and head alike, and the two that build the `localswim` CLI are one skip.

### v1.13-T01-S07's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S07 (#0515; D191 U1 to U4) makes a `create` for a project agentspace does
not know fail at once with the error code `unknown_project`, exit 3, leaving nothing behind
([lease-api.md, The project check](lease-api.md#the-project-check); [driver.md,
check_project](driver.md#check_project)). A project is known when the project list names it or the host registry
holds a record of it on the lease's platform. **The installed v1.12 programs fail `test-unknown-project.ps1`'s
`UK` results**, since they answer an `unsatisfiable` lease; **a v1.13 build MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-unknown-project.ps1`, new | The cases below, 18 results with a CA, each in a home of its own; SKIPPED when no CA could be made | [lease-api.md, The project check](lease-api.md#the-project-check), [Messages](lease-api.md#messages); [driver.md, check_project](driver.md#check_project) | #0515 |
| `conformance/lease-cli/lease-cli-common.ps1`, changed | No case of its own: `unknown_project` exits 3; its message, the check of its whole error document, and `Set-ConformanceListedElsewhere` | [lease-api.md, Exit codes and errors](lease-api.md#exit-codes-and-errors) | #0515 |
| `conformance/lease-cli/lease-platform-common.ps1`, changed | No case of its own: the message for a project with no entry is gone | [lease-api.md, Messages](lease-api.md#messages) | #0515 |
| `test-unmet-no-capacity.ps1` (C1, C2), `test-unmet-lease-platform-place.ps1` (M4, M5, M14), `test-unmet-host-alias-bytes.ps1` (C3) and `test-unmet-sizes-pending.ps1` (Z15, Z16), changed | A case whose subject was the answer for an unlisted project with no host expects `unknown_project`, and that nothing is recorded or written; C1 and C2 keep `no_capacity` and the unsupported reasons through a project listed for another platform, and have one result more each | [driver.md, Where it places a lease](driver.md#where-it-places-a-lease) | #0515 |
| `test-v1-compatible.ps1`, `test-v2-compatible.ps1` and `test-v3-compatible.ps1`, changed | Their `no_capacity` and other unlisted projects are listed for `linux/amd64` alone, so each keeps its result; one result more in each: an `unknown_project` error validates against v3's error schema and fails the older ones | [lease-api.md, Changes in v1.13, within v3](lease-api.md#changes-in-v113-within-v3) | #0515 |
| `test-help.ps1`, changed | One result more: the exit code 3 line of `agentspace lease`'s help (no plant: none of v1.13's plants edits the help) | [lease-api.md, `agentspace lease`](lease-api.md#agentspace-lease) | #0515 |
| `test-board-plan.ps1`, `test-create-get.ps1`, `test-lease-cmd-renew-release.ps1`, `test-lease-concurrency.ps1`, `test-lease-driver-outcomes.ps1`, `test-list.ps1`, `test-plan-errors.ps1`, `test-plan-sized-for.ps1`, `test-plan-sizes.ps1`, `test-plan-turn-ttl.ps1`, `test-resident.ps1`, `test-unmet-lease-platform-hosts.ps1` (X4), `test-unmet-release-ends-connections.ps1` (R12) and `test-unmet-sizes-place.ps1` (Z2), changed | No result added or dropped: a project with no host on its lease's platform is now listed for another platform, so that each case reads the answer it did before | [The harness](#the-harness) | #0515 |

| Cases | What they show |
|---|---|
| `UK1`, `UK2` | A `create` for a project with no record, with no project list and with a list that names others, the project given in capitals: exit 3, empty stdout, the one error document byte for byte and valid; every file under the home's `.agentspace` and `.ssh` byte for byte as it was, so no lease state file is made and a seeded one is kept; no provisioning run and no AWS call |
| `UK3` | The same with `--wait`, which does not wait |
| `UK4` | The same with an expired sign-in, which is not asked about |
| `UK5`, `UK6` | The same with a plan that a size holds, and with one of 33 agents, which none holds |
| `UK7a` to `UK7c` | The same with an unsupported platform, profile and size |
| `UK8` | A host on another platform alone does not make the project known |
| `UK9` | While the case holds the lease state lock, the refusal comes at once and not after the 30-second wait |
| `KP1` | A listed project with no host answers `pending` and starts one run, as before |
| `KP2`, `KP3` | An unlisted project with a ready host on the platform is served, with no project list and with one that is not valid |
| `KP4` | A listed project whose platform is not approved is `unsatisfiable` with `no_capacity` and its message byte for byte |
| `KP5` to `KP7` | A list or a registry that is not valid, with no host, is `internal` and records nothing; with an expired sign-in it is `sign_in_expired` |

**The plants** (one fault each; a result's tag names the plants it MUST fail under). Their patches are
`conformance/lease-cli/plants/patches/up1.patch` to `up9.patch`
([their README](../conformance/lease-cli/plants/README.md#the-v113-unknown-project-plants)).

| Plant | The fault | The results tagged with it |
|---|---|---|
| `up1-no-check` | The CLI never asks the driver whether it knows the project; place's own answer is left | `UK1` to `UK9` |
| `up2-old-answer` | `up1`, and place answers `unsatisfiable` with `no_capacity` for a project the list does not name | `UK1` to `UK9`, and the three compatible files' `unknown_project` results |
| `up3-check-after-sign-in` | The check comes after the sign-in check | `UK1` to `UK9` |
| `up4-list-alone` | The host registry is not read | `KP2`, `KP7` |
| `up5-any-platform` | A record on any platform counts as the lease's host | `UK8` |
| `up6-unsure-is-unknown` | A file that cannot be read answers that the project is unknown | `KP5` to `KP7` |
| `up7-approved-not-listed` | The lease's platform must be approved for the project to be known | `KP4` |
| `up8-no-field` | The error carries no `field` | `UK1` to `UK9` |
| `up9-check-under-lock` | The check comes after the sign-in check, the lock and the read of the records | `UK1` to `UK9` |

- **`up1-no-check` leaves place's own `unknown_project`**, so a plain refusal keeps its document under it. Each
  `UK` result fails all the same, since the sign-in is then asked about and the lock is taken.
- **A plant also fails results of other files, which carry no `up` tag**, so `scripts\plant-verdict.ps1` counts
  them as untagged: the changed results that expect `unknown_project` fail under `up2-old-answer` and
  `up8-no-field`, `up4-list-alone` fails every case that rests on a host record with no entry in the list, and
  `up7-approved-not-listed` every case whose project is listed for another platform alone.
- **What no case shows:** a `pending` run's `place_pending` for a project that has since left the list, which
  makes no such check.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the EC2 host, and
  not run there. Their runs, plants included, are the turn's Windows runner's.

### v1.13-T01-S08's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S08 (#0518; D193) adds the size `2xl`, at least 32 vCPUs and 128
GiB, `m9g.8xlarge` on `linux/arm64` and `m8a.8xlarge` on the other two platforms, asked by name and never
picked by a plan; a new host's zone must offer that type too; and a provisioning run whose
`cloudformation deploy` fails logs AWS's reason from the stack's events. **A build older than this story's
fails the cases that expect `2xl`, its messages, its help lines or the read of the events**; a v1.13 build
MUST pass every result line. The schema samples hold the new texts of `plan_too_large` and
`unsupported_size`; no schema changes.

| File | What it holds for this story | Spec section |
|---|---|---|
| `conformance/lease-cli/test-unmet-sizes-place.ps1` | Z1 to Z4 with `2xl`: ready at `m9g.8xlarge`, the message, a host of `2xl` serving every smaller size, `no_capacity` beside a live lease | [driver.md, Conformance cases for v0.09](driver.md#conformance-cases-for-v009) |
| `conformance/lease-cli/test-unmet-sizes-pending.ps1` | Z5 for `create --size 2xl` on a host at `m9g.4xlarge`; the type outside the map is `m9g.16xlarge`, since `m9g.8xlarge` is in it now | The same |
| `conformance/lease-cli/test-unmet-lease-platform-create.ps1`, `lease-platform-common.ps1` | LP1 for `2xl` on `linux/amd64` and `windows/amd64` (`m8a.8xlarge`), and the message | [driver.md, Sizes and instance types](driver.md#sizes-and-instance-types) |
| `conformance/lease-cli/test-help.ps1` | The `--size` row, now three lines, and the closing paragraph, with the old lines asserted gone | [lease-api.md, `create`](lease-api.md#agentspace-lease-create) |
| `conformance/lease-cli/test-plan-errors.ps1`, `test-plan-turn-ttl.ps1` | `plan_too_large`'s two messages, which call `xl` the largest size a plan takes | [lease-api.md, Fields](lease-api.md#fields) |
| `conformance/lease-cli/test-resident.ps1` | `--resident --size 2xl` refused as `--size xl` is | [lease-api.md, Command lines](lease-api.md#command-lines) |
| `conformance/operator/test-unmet-host-provision-size.ps1` | A pending `2xl` lease alone giving `m9g.8xlarge`; the `reason:` results: the vCPU-limit reason on a resize and on a creation, no line when the beginning event was not read or has no `Timestamp`, when a deploy refused before its change set leaves an older failed operation newest, when the read fails or the answer gives none, and the call's arguments | [operator.md, provision](operator.md#provision), step 4.4 |
| `conformance/operator/test-unmet-host-provision-failures.ps1` | The read's place among the calls of a failed deploy; no read for an expired sign-in; a start refused with `VcpuLimitExceeded` logged with AWS's text | The same |
| `conformance/operator/test-unmet-host-deploy-zone.ps1`, `test-unmet-host-provision-zone.ps1` | The ladder with the `8xlarge` type, and a zone lacking only it passed over | [operator.md, deploy](operator.md#deploy) |
| `conformance/operator/test-unmet-host-deploy-registry.ps1`, `test-unmet-host-deploy-size.ps1`, `test-unmet-deploy-passthrough.ps1` | A person's `deploy` with a failed `cloudformation deploy` makes no read of the events | The same |

**The plants** (one fault each; a result's tag names the plants it MUST fail under) are operator plants
for the Windows lane, their patches `conformance/operator/plants/patches/vl1.patch` to `vl3.patch`; [their
README](../conformance/operator/plants/README.md#the-v113-failed-deploy-reason-plants) names the Rust tests
each one fails.

| Plant | The fault | The results tagged with it |
|---|---|---|
| `vl1-old-operation` | The rule of the event that began the operation is ignored, so an older operation's reason can be logged | The log results of the resize refused past the vCPU limit, of the beginning event not read, of the deploy refused before its change set and of the beginning event with no `Timestamp`, in `test-unmet-host-provision-size.ps1` |
| `vl2-person-deploy` | A person's `deploy` makes the read too | The person's failed deploys in the three files of the table's last row |
| `vl3-before-deploy` | The time rule is ignored, so an operation begun before the run's deploy is taken for the run's own | The log results of the deploy refused before its change set and of the beginning event with no `Timestamp`, in `test-unmet-host-provision-size.ps1` |

- **What no case shows:** that a real CloudFormation writes the vCPU refusal in the events this way, and
  that the two timeouts bound a slow call: no stand-in is AWS. The 60 seconds' two sides are
  `agentspace-sync`'s tests', since no case can set the run's clock.
- **The `reason:` results stamp their events as each case runs**, the run's own operation after that time
  and an older one hours before, since the operator under test reads the real clock.
- **The operator and lease CLI lanes run only on Windows**, so these files were parse-checked and
  alias-checked on the EC2 host, and not run there. Their runs, plants included, are the turn's Windows
  runner's.

### E1.13-T01-S09's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S09 (#0519; [D194](decisions.md#d194-the-name-a-session-connects-to-becomes-host-nnnprojectprojectagentspace)) gives a project's stable alias a second name, on
its `Host` line alone: `Host host-<nnn>.<project>.project.agentspace <stable name>`
([state.md, A project's stable alias](state.md#a-projects-stable-alias)). `<nnn>` is the platform's place, from 001, in
the project's entry of the [project list](state.md#the-project-list). A platform with no place has `Host <stable name>`
alone, and a list that cannot be used keeps the number the file carries. The file's name and owner mark do not change.
**A build before #0519 fails the cases that expect a number, and a v1.13 build with it MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/lease-stable-common.ps1`, changed | No case of its own: `Get-SaNewName` and `Get-SaHostLine`; the bytes and copy checks take the platform's number, 0 by default for none, and compare the `Host` line byte for byte | [state.md, A project's stable alias](state.md#a-projects-stable-alias) | #0519 |
| `conformance/lease-cli/test-stable-alias-lease-commands.ps1`, changed | The checker cases of the new name and the `Host` line; the first real lease's `Host` line, the stable name alone in a home with no list; and the cases of a third home, listed below | [state.md, A project's stable alias](state.md#a-projects-stable-alias) | #0519 |
| `conformance/operator/test-stable-alias-place.ps1`, changed | No result added or dropped: its homes list `agentspace`, so each `Host` line expected names `host-001` | [state.md, A project's stable alias](state.md#a-projects-stable-alias), writer 2 | #0519 |
| The wording check's test under `scripts`, changed | Nine clean cases: `ssh`, `scp` and `sftp` to a new name and a `Host` line that holds one are not a use of the bare `agentspace` alias. The check itself is unchanged | [D194](decisions.md#d194-the-name-a-session-connects-to-becomes-host-nnnprojectprojectagentspace) | #0519 |

| Cases of the third home | What they show |
|---|---|
| No project list, and a project the list does not name | The stable name alone, byte for byte, though a host and a lease exist |
| A listed project with no `platforms` | `host-001` from `create`, kept by a `renew` and a `release` that move the alias to another lease |
| `ssh -G` | The new name and the stable name give the same user, identity file, HostKeyAlias, ProxyCommand and two RemoteForward lines |
| A file in the earlier form | The next `renew` writes the new form, and `agentspace.d` holds no other file |
| A person's file at its place | The warning still names `agentspace-project.<project>` |
| Lists of two platforms, of `windows/amd64` alone, and with `linux/arm64` second | 001 and 002 in the list's order; `linux/arm64` left out of a list has no number; `linux/arm64` listed second has 002 |
| A list that is not valid, and one the case holds open with no sharing | `renew` and `release` exit 0 with nothing on stderr and keep the file's number; a file with no number gets none |
| Ten `Host` lines written by hand, the list not valid | A number is read only from the writer's exact form: 012 and 1000 are kept, and eight other forms give none |
| One connection by each name | The real ssh client, given the stable alias alone with `-F`, starts a batch file of the case's own as the ProxyCommand once, with the lease's own alias |

**The plants** (one fault each; a result's tag names the plants it MUST fail under) are
`conformance/lease-cli/plants/patches/nn1.patch` to `nn6.patch`.

| Plant | The fault | The results tagged with it |
|---|---|---|
| `nn1-no-new-name` | The `Host` line is the stable name alone, always | Every case that expects a number, in both files, the `ssh -G` case and the connection by the new name |
| `nn2-number-from-zero` | Every number is one too low, so the first platform of the list is 000 | As `nn1-no-new-name`, without the two hand-written lines in the writer's form, which fail with no tag of it |
| `nn3-unlisted-is-001` | A platform with no place in the list gets 001 | The cases of a project with no list or a platform with no place in it, the first real lease's `Host` line, and four seeded choices of the lease-commands file that no other plant fails |
| `nn4-unreadable-drops` | A list that cannot be used writes the stable name alone, though the file carries a number | The cases that keep a number while the list is not valid or cannot be read |
| `nn5-old-name-dropped` | The `Host` line is the new name alone | Every case that expects a number, in both files, the `ssh -G` case and the connection by the stable name; and the hand-written line of the new name alone, which is what this plant's own writer writes |
| `nn6-loose-number` | A list that cannot be used takes a number from a `Host` line of another form | The eight hand-written lines of another form |

- **`nn3-unlisted-is-001` also fails results that carry no tag of it**: every case of the lease-commands file that
  compares a stable alias's bytes in a home with no project list. `scripts\plant-verdict.ps1` counts them as untagged.
- **`nn6-loose-number`'s patch SHOULD take the digits after the first `host-` on the `Host` line**, whatever else the
  line holds: a reader that is loose in one way alone passes some of the tagged cases.
- **No other conformance file's expectation changes.** `lease-platform-common.ps1`, `test-unmet-sizes-place.ps1` and
  `test-lease-alias-file.ps1` read the stable aliases' names and owner marks alone; `test-lease-concurrency.ps1`
  compares the bytes for projects that no list names; and `test-lease-reach.ps1` and
  `test-unmet-release-ends-connections.ps1` read the warning, which is unchanged.
- **What no case shows:** that the list is read without the host registry lock; a `create` with a list that is not
  valid, which `agentspace-cli`'s test `a_list_that_is_not_json_fails_no_create_and_keeps_the_number` shows; a
  provisioning run with such a list; a provisioning run for a platform other than `linux/arm64`, or for a project the
  list does not name; and a `Host` line with `host-000` read back.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the EC2 host, their helpers
  proven there on planted values, and the cases not run there. Their runs, plants included, are the turn's Windows
  runner's.

### E1.13-T01-S05's cases and plants

**RFC 2119 keywords again.** E1.13-T01-S05 (#0509; [D195](decisions.md#d195-commands-sent-to-a-host-go-through-a-small-aws-role-so-a-sign-in-past-12-hours-still-works)) sends `ssm send-command`, and no other call,
with `--profile agentspace-run-command` when the AWS CLI's settings hold that profile; names a command AWS refused, at
the send or in its result, in a provisioning run, `sync`, `up`, the ProxyCommand and the guard, whose reading of its
lease horizons is new; and has a refused provisioning run leave the note `run-refused` in the host's folder, which the
lease CLI reads for a `pending` lease. A case makes the profile by writing a made-up settings file in its throwaway home,
and no real settings file is read. **A build before #0509 fails every result but those that show behavior it already
has, and a build with it MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-run-command-role.ps1`, new | 27 results: the profile (4), a refusal in a provisioning run (5), `sync -All` (1), the CLI's wordings and what is not a refusal (3), the note's life (3), a quick start (1), a person's `up` (5) and the ProxyCommand (5) | [operator.md, AWS failures](operator.md#aws-failures), [provision](operator.md#provision) and [What a caller sees](operator.md#what-a-caller-sees-d1-card-0087) | #0509 |
| `conformance/operator/test-run-command-guard.ps1`, new | 8 results: a horizon refused in its result, through the profile and at its send; what is no failure; and the reading's rounds and 20 seconds | [operator.md, guard](operator.md#guard) | #0509 |
| `conformance/lease-cli/test-run-refused-note.ps1`, new | 15 results: the line of `get`, `get --wait` and `create --wait` for a pending lease, which note counts, and when the note is read | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get) | #0509 |
| `conformance/operator/test-unmet-host-retire.ps1`, changed | No result added or dropped: the whole retire's host folder holds a `run-refused` note, and the result that it removes the folder names it | [operator.md, retire](operator.md#retire) | #0509 |
| `conformance/operator/host-guard-common.ps1`, changed | No case of its own: `Get-GdCallRead`, the reading of one horizon's result | [operator.md, guard](operator.md#guard) | #0509 |
| `test-unmet-guard.ps1`, `test-unmet-platform-guard.ps1` and `test-unmet-windows-guard.ps1` of `conformance/operator`, changed | No result added or dropped: each expected list of calls holds, after the sends, one `ssm get-command-invocation` for each horizon that was sent | [operator.md, guard](operator.md#guard) | #0509 |

The stand-in `aws` of the operator lane already records every call with all its arguments, so it is unchanged. The lease
CLI makes no `send-command`, so its stand-in is unchanged.

**The plants** (one fault each; a result's tag names the plants it MUST fail under). Their patches are
`rc1` to `rc26`, `rc36` to `rc39`, `rc41` and `rc42` in `conformance/operator/plants/patches`, and `rc27` to `rc35` and `rc40` in
`conformance/lease-cli/plants/patches`; each folder's README gives the file each one edits and the Rust tests it
fails.

| Plant | The fault | The results tagged with it |
|---|---|---|
| `rc1-no-profile` | No call carries `--profile` | The profile found in the settings file, the guard's horizon sent through it, the half-made profile's refusals and the refused quick start |
| `rc2-profile-unasked` | `send-command` carries `--profile` whether or not the profile is there | The settings file that holds no such profile, and the header with a blank after `[` |
| `rc3-env-file-only` | Only the file `AWS_CONFIG_FILE` names is read | The profile in `.aws\config` under `USERPROFILE` |
| `rc4-result-not-refused` | A result `Failed` with `AccessDenied` is not taken as refused | Every case of a refusal found in a result, the quick start's included |
| `rc5-no-note` | A provisioning run that is refused writes no note; the other causes do (re-made by #0529) | The five refused provisioning runs, and the note of the run before, whose refused run writes none |
| `rc6-signin-first` | Without the profile, the cause names the sign-in before the profile | The refusal in a result without the profile, of a provisioning run and of `up` |
| `rc7-send-not-refused` | A send AWS refused is taken as any failed send | The refusals at the send, the half-made profile's included |
| `rc8-profile-words-missed` | The words `source_profile`, `source profile` and the profile's name are no refusal | The CLI's six wordings |
| `rc9-any-failed-refused` | `Failed` with any `StatusDetails` is taken as refused | The command that ends `Failed` with `Failed`, in `sync` and in the guard |
| `rc10-words-without-profile` | Those words are a refusal with no profile too | The send that names them without the profile |
| `rc11-note-kept` | A run that ends well does not remove the note (re-made by #0529) | The note of the run before, and [E1.14-T01-S08's](#e114-t01-s08s-cases-and-plants) results of a run that ends with no failure |
| `rc12-note-any-failure` | Every failed run writes `refused` (re-made by #0529) | The run that fails at its bootstrap, and [E1.14-T01-S08's](#e114-t01-s08s-cases-and-plants) results of a run that fails for another cause |
| `rc13-resync-writes-note` | A refused resync writes the note | The refusal after bootstrap |
| `rc14-up-fails` | A person's `up` fails on a refused check | The four refusals a person's `up` meets, and the refused quick start |
| `rc15-up-ignores-every-failure` | A person's `up` goes on past any failed send | The send that fails for another reason |
| `rc16-proxy-stops` | The ProxyCommand fails on a refused check | The ProxyCommand's refusals, the half-made profile's included |
| `rc17-proxy-leaks` | The ProxyCommand prints the refusal's message without `AGENTSPACE_DIAGNOSTIC` | The ProxyCommand's refusals, the half-made profile's included |
| `rc18-proxy-no-detail` | The message is not printed with `AGENTSPACE_DIAGNOSTIC` | The ProxyCommand with it set |
| `rc19-proxy-always-warns` | The ProxyCommand prints its line whatever the check answers | The answered check |
| `rc20-guard-reads-nothing` | The guard reads no result | The refusals the guard finds in a result at the first round |
| `rc21-guard-reads-per-send` | The guard reads each result as soon as its horizon is sent, before the next is sent | The two horizons sent through the profile |
| `rc22-guard-send-as-before` | A send AWS refused fails as any other send does | The horizon refused at its send |
| `rc23-guard-failed-read-fails` | A result that cannot be read fails its host's part | The result that cannot be read |
| `rc24-guard-no-id-fails` | A send that answers no `CommandId` fails its host's part | The send with none |
| `rc25-guard-one-round` | The guard reads each result once | The refusal found in the second round |
| `rc26-guard-no-bound` | The rounds have no time limit | The result that is never finished |
| `rc27-get-says-nothing` | A plain `get` writes no line | The pending lease with a note that counts |
| `rc28-note-time-ignored` | Any note counts, whatever its time | The older note, for `get`, `get --wait` and `create --wait` |
| `rc29-tie-is-older` | A note of the same second as `last_attempt_at` does not count | The two ties |
| `rc30-missing-time-counts` | A note with no time, or a record with no `last_attempt_at`, counts | The two missing times |
| `rc31-line-for-any-state` | The line is written for a lease in any state | The ready lease |
| `rc32-get-reads-after-check` | A plain `get` reads the note after the driver's check | The plain `get` with a run due |
| `rc33-wait-reads-before-check` | A `--wait` reads the note before the driver's check at its first poll | The `get --wait` with a run due |
| `rc34-wait-goes-on` | A `--wait` does not end on a note | The notes that appear during a wait, the one of a run begun over 5 minutes before among them |
| `rc35-create-warns` | A plain `create` writes the line | The plain `create` |
| `rc36-retire-keeps-note` | `retire` leaves the note, so the host's folder stays | The whole retire's removals |
| `rc37-read-carries-role` | `ssm get-command-invocation` goes through the profile too | The profile found in the settings file, the guard's horizon sent through it, and the refusals in a result through the profile of a provisioning run, a quick start and `up` |
| `rc38-plain-retry` | A send through the profile that fails is sent again with the plain sign-in, in silence | The CLI's six wordings, and the refusals at the send through the profile of a provisioning run, `up` and the ProxyCommand, the half-made profile's included |
| `rc39-reads-before-stop` | The guard sends its horizons and reads their results before it stops any host | The horizon refused in its result beside a due host |
| `rc40-wait-reads-after-check` | A `--wait` reads the note after the driver's check at its later polls too | The `get --wait` for a run begun over 5 minutes before and then refused |
| `rc41-half-made-is-sign-in` | A send through the profile that finds no credentials is taken as the lost sign-in | The half-made profile's refusals, of a provisioning run and of the ProxyCommand |
| `rc42-quick-warning-unlogged` | A quick start's refused patch check is not in the run's log | The refused quick start |

- **A plant MAY fail results that carry no tag of it**, where another case shows the same behavior;
  `scripts\plant-verdict.ps1` counts them as untagged.
- **What no case shows:** a real refusal by AWS, which the keeper's live check at the install shows; the role and its
  policy; a note that cannot be written or removed (shown from #0529 by `unwritable` of
  `test-setup-note.ps1`); a note whose removal and a new run race a `--wait`; and a settings file that cannot be
  read.
- **The lanes run only on Windows**, so these files were parse-checked and alias-checked on the EC2 host and the cases
  not run there. Their runs, plants included, are the turn's Windows runner's.

### E1.14-T01-S08's cases and plants

**RFC 2119 keywords again.** E1.14-T01-S08 (#0529) has a provisioning run leave the note `run-refused` for every cause
it fails for, not for a refused command alone: one line, the time and `This host's setup failed: <word>.`, with the
word `not-listed`, `not-approved`, `unreadable`, `log`, `record`, `deploy`, `start`, `sync`, `bootstrap` or `place`,
and for a refusal the sentence of v1.13 unchanged. A run no longer removes the note as it begins, but for one that is
not older than its own start; a run that ends with no failure removes it, as its last act before `run done`. What a
lease command says does not change. **A build before #0529 fails every result that expects a note of another cause,
and a build with it MUST pass every result line.** A case reads a note as its whole bytes, and no failure reason quotes
them.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-setup-note.ps1`, new | 28 results: step 1's failures with the host's folder, without it and under a held lock (6), the log and the lock (2), each step that ends a run (6), the registry at the start, the end and a quick start (3), a placement that fails (2), a run that ends with no failure (4), and the note's life (5) | [operator.md, provision](operator.md#provision) and [state.md, The provisioning run's refused note](state.md#the-provisioning-runs-refused-note) | #0529 |
| `conformance/operator/test-run-command-role.ps1`, changed | 27 results, as before: `note-early` now shows that a run failing at its bootstrap replaces an older refused note with one of `bootstrap`, new in time, where it showed the note removed; the five refused runs read the note's whole bytes | [operator.md, provision](operator.md#provision) | #0529 |
| `conformance/lease-cli/test-run-refused-note.ps1`, changed | 24 results, 9 of them new: `get`, `get --wait` and `create --wait` for a counting note of another cause, one of an unknown word, and a `refused` one without its line feed | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get) | #0529 |
| `conformance/operator/test-unmet-host-provision-start.ps1`, changed | No result added or dropped: a run that cannot open its log, and an unlisted project whose host's folder is there, now try `provision.lock`, so those two results ask that no lock is left held, where they asked that no lock file was made | [operator.md, provision](operator.md#provision) | #0529 |

**The plants** (one fault each; a result's tag names the plants it MUST fail under). Every patch is in
`conformance/operator/plants/patches`, those of `sn10` to `sn12` too, whose results are the lease CLI's; that folder's
README gives the file each one edits and the Rust tests it fails. The names below are each result's `-Case` key, and a
role result is named as `role:<key>`.

| Plant | The fault | The results tagged with it |
|---|---|---|
| `rc5-no-note` | A refused run writes no note; the other causes do | `role:provision-result`, `-result-role`, `-send`, `-send-role`, `-half-made` and `role:note-removed` |
| `rc11-note-kept` | A run that ends well does not remove the note | `removed`, `removed-quick`, `left`, `refused-lease`, `kept-while-running`, `unwritable` and `role:note-removed` |
| `rc12-note-any-failure` | Every failed run writes `refused` | `not-listed`, `not-approved`, `unreadable-list`, `unreadable-registry`, `log-folder`, `log-lock`, `deploy`, `deploy-signin`, `deploy-leases`, `start`, `sync`, `bootstrap`, `record-start`, `record-end`, `record-quick`, `place-call`, `place-lease`, `replaced` and `role:note-early` |
| `sn1-only-refused` | A failure other than a refusal writes no note | The results `rc12` tags, and `unwritable` |
| `sn2-step-before-refused` | A refusal is noted under its step's name | The five refused provisioning runs of the role file |
| `sn3-removed-as-it-begins` | The run removes any note as it records its start | `kept-while-running` |
| `sn4-early-makes-folder` | A step 1 failure makes the host's folder and notes there | `early-no-folder` |
| `sn5-early-none` | Step 1's failures and an unopened log leave no note | `not-listed`, `not-approved`, `unreadable-list`, `unreadable-registry` and `log-folder` |
| `sn6-held-lock-notes` | A run that finds the lock held leaves a note | `held-run` |
| `sn7-same-second-kept` | A note no older than the run's start is left as the run begins | `future` |
| `sn8-place-none` | A failed placement leaves no note | `place-call` and `place-lease` |
| `sn9-left-is-failure` | A lease left counts as a failed placement | `left` |
| `sn10-any-cause-refused` | The driver answers `Refused` for any cause | The lease CLI's three results for a note of another cause |
| `sn11-unknown-cause-read` | A note of an unknown word is read as `refused` | The lease CLI's three results for a note of an unknown word |
| `sn12-half-note-read` | A note without its line feed is read | The lease CLI's three results for the half-written note |
| `sn13-early-ignores-lock` | An early failure writes its note though another run holds the lock | `early-held` |

- **A plant MAY fail results that carry no tag of it.** `sn4-early-makes-folder` also fails the results of
  `test-unmet-host-provision-start.ps1` that ask for no `hosts\` folder after a step 1 refusal.
- **What the lane cannot show, and the subject of the Rust test that does:**
  - A note of the very second a run starts in: a case cannot choose that second, so `future` seeds a later one. The
    crate test of what a run drops as it begins holds the same second, a later one and an older one.
  - An early failure's note that cannot be written, which nothing says: the crate test of a note that cannot be
    written or removed.
  - A `start` cause from the host's region, which the run reads from the registry between its deploy and its start,
    where no stand-in is called: the crate tests of each cause's note.
  - A failed `success` write, which needs the registry to fail between the placement and the run's end, where no
    stand-in is called; and `quick failed`, after which the run goes on and its own end decides the note: no case shows
    that either leaves none of its own.
  - A run that is killed, which leaves the note of the run before: `kept-while-running` shows only that the note is
    there while a run works.
- **The lanes run only on Windows**, so these files were parse-checked and alias-checked on the EC2 host, their new
  note checks proven there on planted values, and the cases not run there. Their runs, plants included, are the turn's
  Windows runner's.

### E1.14-T02-S03's cases and plants

**RFC 2119 keywords again.** E1.14-T02-S03 (#0532) has `get`, `get --wait` and `create --wait` say why a pending
lease's host is not ready: at most one warning line, as the command ends, for every cause the refused note names, for
what the driver's check of a pending lease finds, and for a try that could not be started. A wait ends early for a
refusal of the current try, and when two polls in a row find the same one of not listed, not approved and unreadable.
Stdout, the exit code and the schemas do not change. **A build before #0532 fails every result that expects a line
other than a refusal's, and a build with it MUST pass every result line.** A case compares stderr with the exact line,
byte for byte but for the line ending, and MUST NOT accept any other. A case that changes the home during a `get --wait`
counts from the end of the command's first poll, which it sees in `hosts.lock`, and one during a `create --wait` from when
the create's lease appears.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-setup-cause-notes.ps1`, new | 55 results (51 until #0550 added the word `gpu`), in about 5 minutes: a note of each of the twelve words, older than the record's `last_attempt_at` and written since, for `get` and `get --wait` (48); the same for `create --wait` with a note of `refused`, `bootstrap` and `not-listed` alone, since it waits through the same code (6); and a plain `create` (1) | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get), [driver.md, check_setup](driver.md#check_setup) | #0532 |
| `conformance/lease-cli/test-setup-cause.ps1`, new | 34 results, in about 7 minutes: not listed, not approved, an unreadable registry and an unreadable project list, for the three commands (12); no operator program, for the three commands, and a `hosts.lock` that cannot be opened (5); two waits on one host (1); one bad read, two, and two that are not in a row or not of one cause (5); a lease that becomes ready, a note that goes and one that changes (3); which line wins (7); and a wait that fails (1) | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get), [driver.md, check_setup](driver.md#check_setup) and [check_pending](driver.md#check_pending) | #0532 |
| `conformance/lease-cli/lease-setup-common.ps1`, new | No results of its own: the exact warning lines, the helpers that `test-run-refused-note.ps1` held, moved here, and the writers of a note of any word, for the three files | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get) | #0532 |
| `conformance/lease-cli/test-run-refused-note.ps1`, changed | 24 results, as before. Seven expect a line where they expected an empty stderr: the four of a refusal's note older than `last_attempt_at`, and the three of a note of `bootstrap` | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get) | #0532 |
| `conformance/lease-cli/test-unmet-pending-get-list-release.ps1`, changed | No result added or dropped. Six expect a line where they expected an empty stderr: C13's `hosts.json` and `projects.json` that cannot be read and its missing program, C19's missing program, and C25's two of a project that is not listed | [lease-api.md, agentspace lease get](lease-api.md#agentspace-lease-get) | #0532 |

**The plants** (one fault each; a result's tag names the plants it MUST fail under). Their patches are `wl1` to `wl10`
in `conformance/lease-cli/plants/patches`; that folder's README gives the file each one edits and the Rust tests it
fails. A result under "Also fails" carries no tag of the plant, and `scripts\plant-verdict.ps1` counts it as untagged.

| Plant | The fault | The results tagged with it | Also fails |
|---|---|---|---|
| `wl1-step-note-ends-wait` | A note of a step ends a wait, as a refusal's does | In the notes file, `get --wait` for each of the eight step words written since, and `create --wait` for `bootstrap`; in the other, the lease that becomes ready, the note that goes, the note that changes, the registry that becomes unreadable, the `get --wait` with a `bootstrap` note and a start that fails, the note that replaces a failed start, and the wait that fails | `test-run-refused-note.ps1`'s `get --wait` and `create --wait` for a note of `bootstrap` |
| `wl2-one-bad-read-ends-wait` | One read that finds what only a person can cure ends a wait | The `get --wait` of the four checks; the registry unreadable at one poll, at two, and at the first and third; the project list unreadable at one; not listed, unreadable, not listed; and the registry that becomes unreadable | The `create --wait` of the four checks, where the create's own start is quick enough |
| `wl3-count-not-restarted` | Another answer between two does not start the count again | The registry unreadable at the first and third polls; and not listed, unreadable, not listed | None |
| `wl4-old-note-silent` | A note older than `last_attempt_at` says nothing | The notes file's 27 results of an older note | `test-run-refused-note.ps1`'s four results of an older refused note |
| `wl5-start-error-dropped` | The check's answer drops a try that could not be started: a program that cannot be found is nothing to say, and a start that answered an error reads as started | The three commands with no operator program; `get` and `get --wait` with a `bootstrap` note and no program; and the failed start that stays the line | `test-unmet-pending-get-list-release.ps1`'s C13 and C19 with no program |
| `wl6-line-written-twice` | The warning line is written twice | The plain `get` of every word, older and newer | Every other result that expects a line |
| `wl7-listed-note-ends-wait` | A note of `not-listed`, `not-approved` or `unreadable` ends a wait | The `get --wait` of those three words written since, and the `create --wait` of `not-listed` | None |
| `wl8-found-in-check-silent` | Not listed, not approved and unreadable answer nothing to say | The twelve results of the four checks; the registry unreadable at two polls; and the registry that becomes unreadable | `test-unmet-pending-get-list-release.ps1`'s C13 with a file that cannot be read, and C25's two of a project that is not listed |
| `wl9-ready-lease-warned` | A lease that ends a wait `ready` gets the line heard before | The lease that becomes ready; and not listed, unreadable, not listed | None |
| `wl10-other-line-first` | A start that failed is told before a refusal | `get` and `get --wait` with a `refused` note and a start that fails | None |

- **Two of these show in a result by its time as well as its bytes:** a wait that a plant ends early returns before the
  least time the result gives.
- **What no case shows:** a start that was begun and answered an error, a registry that cannot be written, a run lock
  that cannot be tried and a host's folder that cannot be made, each of which `check_pending` answers as not started,
  and which the EC2 driver's crate tests show.
- **The lane runs only on Windows**, so these files were parse-checked and alias-checked on the EC2 host and the cases
  not run there. The results each plant fails were traced by hand. Their runs, plants included, are the turn's Windows
  runner's.

### E1.15-T01-S01's cases and plants

**RFC 2119 keywords; the capitals are load-bearing.** The story is #0544, a lease that asks for a GPU (D206 G1 to
G3). Its lease CLI cases are `conformance/lease-cli/test-gpu.ps1`, and the results it adds to `test-help.ps1` and
`test-v3-compatible.ps1`. The schemas' side needs no case of its own: `conformance/schemas/test-schemas.ps1` checks
the story's samples as it checks every other.

The plants are `conformance/lease-cli/plants/patches/gp1.patch` to `gp3.patch`. A plant MUST be applied only to a
`git archive` extraction, never to a worktree, and its verdict is read with `scripts\plant-verdict.ps1 -Plant gp<n>`
over `test-gpu.ps1`'s masked output.

| Plant | The fault | The results it MUST fail |
|---|---|---|
| `gp1-driver-no-gpu` | `create` gives the driver no GPU | The six spellings, and every unsatisfiable line that expects a GPU's reason. From E1.15-T01-S02 also the three held-host cases of a GPU lease with no `full_run_at` and the four refusals for a host's GPU. **24 results** |
| `gp2-renew-drops` | `renew` drops `gpu` from the record it keeps | The renew of a GPU lease. **1 result** |
| `gp3-gpu-after-ttl` | `gpu` is checked after the TTL | A bad GPU reported before a bad TTL. **1 result** |

- **`p17`'s text was rewritten for this story** (`make-plants.ps1`): R7.1's check is now the `(None, None)` arm of
  `size_unmet` in `reasons.rs`, and the fault is the same.

### v1.15-T01-S02's cases and plants

**RFC 2119 keywords again.** E1.15-T01-S02 (#0545; D206 G4 to G7) gives a lease that asks for a GPU a `g6` or
`g6e` Windows host: a run sizes the host by the oldest waiting GPU lease's model, a new host goes only in a zone
that offers the plain ladder and that model's types, a host whose zone lacks the type decided is left unchanged,
and `deploy -InstanceType` takes the eight GPU types on `windows/amd64` alone. Its cases are below, with the
plants `gp1` to `gp31`, whose patches are `conformance/operator/plants/patches/gp1.patch` to `gp31.patch`
([their README](../conformance/operator/plants/README.md#the-v115-gpu-host-plants)). **A build older than this
story's fails the cases that ask a GPU**: it reads the member `gpu` of a lease and sizes no host by it. **A
v1.15 build MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-gpu-host-type.ps1`, new | 17 results, A to K: the type a run passes to `cloudformation deploy` | [driver.md, Sizes and instance types](driver.md#sizes-and-instance-types); [operator.md, provision](operator.md#provision), step 4 | #0545 |
| `conformance/operator/test-gpu-host-zone.ps1`, new | 19 results, A to S: the zone of a new GPU host, the leases when no zone takes it, and the check of the zone of a host that exists | [operator.md, deploy](operator.md#deploy); [provision](operator.md#provision), step 4; [driver.md, Unsatisfiable requests](driver.md#unsatisfiable-requests) | #0545 |
| `conformance/lease-cli/test-gpu.ps1`, changed | 15 results added to its 91, 106 in all: a `create` on a held `windows/amd64` host. The ready cases it had now seed a `g6.xlarge` and a `g6e.xlarge` host, each after a full run | [driver.md, On a `ready` host](driver.md#on-a-ready-host) | #0545 |
| `conformance/operator/gpu-host-common.ps1`, new | No results of its own: the Windows host's records, leases, answers and checks of the two files above | | #0545 |
| `conformance/operator/test-instance-type-class.ps1`, changed | 16 results added to its 42, 58 in all: the eight GPU types accepted on `windows/amd64`, four others refused there with the pinned message, and two of the eight refused on each Linux platform with that platform's message | [operator.md, Command line](operator.md#command-line), `-InstanceType` | #0545 |

| Result | What it shows |
|---|---|
| Type A and B | A lease of each size from `m` to `2xl` makes the host `g6.<size>` for `l4` and `g6e.<size>` for `l40s` |
| Type C and D | A plain lease beside an `l4` one: the larger size wins, `g6.4xlarge`, whichever of the two has it |
| Type E and F | Two models waiting: the oldest GPU lease's by `created_at`, then by the file's order, and the other's size does not count |
| Type G | A plain Windows lease alone on a host recorded at `g6.xlarge` gives `m8a.xlarge`, with no zone read |
| Type H | With a live ready lease, no `InstanceType` is passed and no zone read is made |
| Type I and K | A GPU lease no run could place (at `s`, or on Linux) sets no model and no size |
| Type J | A Linux run of the same project takes today's type, whatever its Windows host waits for |
| Zone A and B | A creation at a GPU type reads the offerings once, of the plain ladder and that model's four types, and passes the zone's subnet |
| Zone C and D | A zone that lacks one plain type, or one other type of the model, is passed over though it is the least used |
| Zone E and F | The fallback to the zones offering the type asked; and no zone read with no network listed |
| Zone G, H and I | No zone offers the type: every waiting `l4` lease of the host is refused with the GPU's no-zone reason at the decided size, only `state` and `reasons` change, plain, `l40s`, Linux and other projects' leases stay byte for byte, and no count, image read or deploy is made |
| Zone J | The ruling on a mix: a plain `xl` beside an `l4` `m` with `g6.4xlarge` offered nowhere refuses the `l4` lease, keeps the plain one, and the next run gives it `m8a.4xlarge` |
| Zone K | A GPU lease made after a plain type was decided stays `pending` when that type is refused |
| Zone L, M, N and O | An existing host: the two reads in its region before the deploy; a zone lacking the type refuses every `l4` lease with the zone's name, exits 1 with the message last and calls nothing more; no instance, no offerings read |
| Zone P, Q, R and S | A person's `deploy -InstanceType`: a zone lacking the type leaves `hosts.json` byte for byte; an offered type deploys; a plain type or none reads nothing |

| Held host, in `test-gpu.ps1` | What it shows |
|---|---|
| With no `full_run_at` | A GPU lease the host meets, on a `g6.xlarge`, a `g6e.xlarge` or a larger `g6.2xlarge`, is `pending` with one run started (D206 N3), and a plain lease is `ready` with none |
| With `full_run_at` | A GPU lease and a plain one that the host meets are `ready` with no run, on a larger host of the model too |
| The other model, and a plain host | Refused at once with the reason that names the GPU (D206 G5), with `full_run_at` and without |
| A host too small | A GPU lease larger than its own model's host, and a plain lease larger than a GPU host, are refused with D66's reason, byte for byte |

**What the cases do not show.** A run that reaches the host: a lease placed on a GPU host by a run, `place_pending`'s
own judgment after it, and a quick start of a GPU host at its decided type are shown by the crates' tests alone
(`agentspace-driver-ec2`'s `pending.rs` and `host.rs`, and `agentspace-sync`'s `quick.rs`), since every operator case
here ends at the `cloudformation deploy` call, and every lease CLI case ends at its answer, its stand-in for a run
making no host. `refuse_gpu_held_keyed` and `place_plain_keyed` are called by the GPU setup of a run, whose case is
[`test-gpu-setup.ps1`](#e115-t01-s07s-cases-and-plants) (#0550). Nothing has run against a GPU host.

**The lease CLI plants** are `conformance/lease-cli/plants/patches/gp4.patch` to `gp6.patch`, each one fault in one
file of `agentspace-driver-ec2`, read with `scripts\plant-verdict.ps1 -Plant gp<n>` over `test-gpu.ps1`'s masked
output. An id is its lane's own: these are not the operator lane's `gp4` to `gp6` below.

| Plant | The fault | Results tagged with it, which MUST fail |
|---|---|---|
| `gp4-no-full-run-wait` | On a ready host, a GPU lease does not wait while the record has no `full_run_at` (`host.rs`) | 3: the three of a GPU lease with no `full_run_at` |
| `gp5-gpu-not-judged` | What a host meets is judged without the GPU the lease asks for (`sizes.rs`) | 4: the other model and the plain host, with `full_run_at` and without |
| `gp6-plain-text-for-t1` | A lease refused for its host's GPU is given D66's reason of a host too small (`host.rs`) | 4: the same four |

**The operator plants.** Each is one fault in one file under `crates/`, so its patch is applied with a plain `git apply`.
`gp1` to `gp7` and `gp9` are in `sizes.rs`, `gp13` to `gp17` in `pending.rs`, `gp10`, `gp11` and `gp20` to `gp23`
in `zone.rs`, `gp18`, `gp19`, `gp24` and `gp26` in `deploy.rs`, `gp8`, `gp12` and `gp25` in `provision.rs` and
`gp27` to `gp30` in `cli.rs`. The story's Rust tests carry no plant's id and were not run against `gp1` to `gp30`. A
result's name ends in one `(plants ...)` tag naming every plant of `gp1` to `gp30`, and of
[v1.11-T01-S03's](#v111-t01-s03s-cases-and-plants) `zn1` to `zn12`, that makes it fail, and a run of the three files
under one of these MUST show an untagged `FAIL` count of 0. **No tag names `ds03-update-default`, which fails some of
them too**: it adds a parameter to every update, so it fails each result whose run reaches an update's
`cloudformation deploy`, 22 in all, which are the 17 of `test-gpu-host-type.ps1` and L, O, Q, R and S of
`test-gpu-host-zone.ps1`. No other older plant was run over the three files. `gp1` faults the table's lookup at one
size; each other cell is held by the crate's own test.

| Plant | The fault | Results tagged with it, which MUST fail |
|---|---|---|
| `gp1-2xl-gets-xl-type` | `gpu_type_on` gives a `2xl` lease the `xl` type (`sizes.rs`) | 2: type A, B |
| `gp2-newest-model-wins` | The model is the newest GPU lease's, not the oldest (`sizes.rs`) | 6: type E, F; zone G, I, M, N |
| `gp3-tie-by-model-name` | Two GPU leases of one time are told apart by the model's name, not the file's order (`sizes.rs`) | 1: type F |
| `gp4-other-model-sizes` | A lease of the other model sets the size too (`sizes.rs`) | 1: type E |
| `gp5-plain-size-not-counted` | A plain lease sets no size once a GPU lease waits (`sizes.rs`) | 2: type C; zone J |
| `gp6-smallest-size-wins` | The smallest size waiting wins (`sizes.rs`) | 7: type C, D; zone G, I, J, M, N |
| `gp7-plain-lease-takes-l4` | With no GPU lease waiting on Windows, the model is `l4` (`sizes.rs`) | 3: type G; zone J, K |
| `gp8-held-host-resized` | A live ready lease no longer keeps a run from passing a type (`provision.rs`) | 1: type H |
| `gp9-unplaceable-lease-counts` | A lease no run could place counts (`sizes.rs`) | 2: type I, K |
| `gp10-creation-drops-plain` | A creation at a GPU type holds a zone to that model's ladder alone, without the plain one (`zone.rs`) | 4: zone A, B, C, I |
| `gp11-creation-drops-gpu-ladder` | A creation at a GPU type holds a zone to the plain ladder alone (`zone.rs`) | 4: zone A, B, D, I |
| `gp12-no-zone-refused-as-plain` | A creation with no zone for a GPU type refuses as for a plain type (`provision.rs`) | 3: zone G, I, J |
| `gp13-mix-plain-lease-refused` | The GPU refusal takes the plain leases too (`pending.rs`) | 5: zone H, I, J, M, N |
| `gp14-other-model-refused` | The GPU refusal takes both models (`pending.rs`) | 4: zone H, I, M, N |
| `gp15-only-asked-size-refused` | The GPU refusal takes only the leases whose own type is the one decided (`pending.rs`) | 5: zone G, I, J, M, N |
| `gp16-reason-names-own-size` | The no-zone reason names the lease's own size in place of the decided type's (`pending.rs`) | 2: zone G, J |
| `gp17-plain-refusal-takes-gpu` | The plain refusal takes GPU leases too (`pending.rs`) | 1: zone K |
| `gp18-no-host-zone-check` | An update at a GPU type makes no zone check (`deploy.rs`) | 6: zone L, M, N, O, P, Q |
| `gp19-zone-reads-for-plain-types` | A Windows update at a plain type makes the zone check too (`deploy.rs`) | 2: type G; zone R |
| `gp20-any-zone-will-do` | The type offered in any zone will do (`zone.rs`) | 3: zone M, N, P |
| `gp21-zone-read-takes-all-hosts` | The host's zone is read from every agentspace host (`zone.rs`) | 5: zone L, N, O, P, Q |
| `gp22-no-instance-refused` | A stack with no instance is refused (`zone.rs`) | 1: zone O |
| `gp23-host-zone-message-changed` | The host zone's message lacks "; nothing was changed" (`zone.rs`) | 2: zone N, P |
| `gp24-zone-read-wrong-region` | The two reads name us-east-2, not the host's region (`deploy.rs`) | 1: zone L |
| `gp25-host-zone-as-no-zone` | A run refuses a host zone's leases with the no-zone reason (`provision.rs`) | 1: zone M |
| `gp26-zone-checked-too-late` | The zone check comes after the record's removal (`deploy.rs`) | 1: zone P |
| `gp27-gpu-types-refused` | `-InstanceType` takes no GPU type (`cli.rs`) | 10: zone P, Q; instance type file, 8: the eight GPU types on windows/amd64 |
| `gp28-gpu-types-on-linux` | `-InstanceType` takes a GPU type on every platform (`cli.rs`) | 4: instance type file, 4: `g6.xlarge` on `linux/amd64`, `g6e.4xlarge` on `linux/amd64`, `g6.xlarge` on `linux/arm64`, `g6e.4xlarge` on `linux/arm64` |
| `gp29-gpu-types-not-named` | The Windows refusal names no GPU type (`cli.rs`) | 4: instance type file, 4: `g6.12xlarge` on `windows/amd64`, `g6.large` on `windows/amd64`, `g6e.large` on `windows/amd64`, `g5.xlarge` on `windows/amd64` |
| `gp30-any-g6-type-taken` | `-InstanceType` takes any `g6.` or `g6e.` type on Windows (`cli.rs`) | 3: instance type file, 3: `g6.12xlarge` on `windows/amd64`, `g6.large` on `windows/amd64`, `g6e.large` on `windows/amd64` |

**`gp31-plain-places-gpu` has no result of a conformance file**: `place_plain_keyed` places the GPU leases too
(`pending.rs`), and the one run that calls that function has refused every waiting GPU lease first (#0550). It MUST fail three
tests of `agentspace-driver-ec2`, and no other: `pending::tests::placing_the_plain_leases_never_tries_a_gpu_lease_the_host_meets`,
`pending::tests::placing_the_plain_leases_never_answers_a_gpu_lease_the_host_does_not_meet` and
`pending::tests::the_public_placing_of_the_plain_leases_is_this_one`.

**Plants this story re-made**, each with the same fault, since its change moved the code: `zn6`, `zn11` and `zn12`
([v1.11-T01-S03's](#v111-t01-s03s-cases-and-plants)) and `ds03-update-default`. Each still fails the results its row
gives. Over this story's three operator files `zn6` and `zn11` each fail the one result tagged with them and no other,
`zn12` fails none, and `ds03` fails the 22 results named above, none tagged with it. The story's own tests that fail
under each are added to its row, as they are to the rows of `zn1` to `zn5`.
`a_run_of_swimcoach_finds_its_own_leases_and_ignores_the_files_type`, which is older than this story and was in
no row, also fails under `ds03-update-default`.

### E1.15-T01-S07's cases and plants

**RFC 2119 keywords again.** E1.15-T01-S07 (#0550) has a full run on a host with a GPU check the driver, the desktop and
the viewer, install what does not work, restart the host once when an install asks, and check all three again, before the
host is recorded and a lease placed; a host that serves another lease checked and nothing more; and a quick start check
the driver. **A build before #0550 fails every result but the
one of a host with no GPU, and a build with it MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/test-gpu-setup.ps1`, new | 11 results: all three parts working; one part missing whose install asks for a restart, the old boot still answering, and a first check after it that fails (about 20 seconds); an install whose send names no command; a check with an exit code outside the contract; a check AWS refused; a host another ready lease holds, whose parts work, and one of whose checks fails, with the leases each leaves; a failed setup on a host no lease holds; a host with no GPU; and a quick start whose driver works, and one whose check fails once | [operator.md, The GPU setup](operator.md#the-gpu-setup) | #0550 |
| `conformance/operator/host-provision-common.ps1`, changed | A `gpu` key in a scenario, which answers each command of the setup by what it asks, and a list of what was asked | The same | #0550 |
| `conformance/lease-cli/test-setup-cause-notes.ps1` and `lease-setup-common.ps1`, changed | The word `gpu`, 4 results more | [lease-api.md, Why a lease stays pending](lease-api.md#why-a-lease-stays-pending) | #0550 |

- **The two quick start results need the GPU types in the EC2 driver's map** (D206 G4, #0545), without which no run on
  such a host is a quick start. The result of a held host whose check fails needs its refusal of the waiting lease.
- **The plants are `gs1` to `gs20`**, in `conformance/operator/plants/patches`; that folder's README gives each one's fault,
  file and Rust test. Each result's tag names the plants it MUST fail under. `gs10`, `gs11` and `gs18` fail no Rust test,
  and `gs13`, `gs16` and `gs17` fail their Rust tests alone.
- **Each failure says what was wanted and what was found**, the log's lines among it, through [the shared
  mask](#the-shared-mask).
- **What the cases leave to the crate's tests** (`crates/agentspace-sync/src/gpu_tests.rs`), since the real clock runs in a
  case: every bound, the host that does not restart and the one that does not come back, a part that never works, and the
  text of each command, which `agentspace-windows` tests.
- **What no check shows:** the three scripts themselves, the mark, the restart and a real new boot. They are the live
  check's (D207 L5).

### E1.15-T01-S03's cases and plants

**RFC 2119 keywords again.** E1.15-T01-S03 (#0546; D206 E1 to E6) adds `agentspace-operator disk`, the disks a
project adds to its Windows host, has `retire` refuse a `windows/amd64` host that still has one, and starts a new
Windows host at 64 GiB. **A build before this story fails every result that runs `disk`**, since it has no such
command; **a build with it MUST pass every result line.** Every ID in these files is made up.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `crates/agentspace-operator/tests/disk.rs`, new | The operator crate's own black-box tests over a stand-in `aws`, in a throwaway home: the command line, each refusal with its text, the list, each form's AWS calls in order, an add and a remove stopped after each step and finished by the same command, a detach never read as finished, two volumes of one letter, and `retire`'s refusal and its failed read. The top-level cases run on every system; those in its `signed` module, which go on to the host's step over ssh, run on Windows alone, since a certificate authority can be made there alone. The case of a detach never finished takes the wait's 5 minutes | [operator.md, disk](operator.md#disk), [retire](operator.md#retire) | #0546 |
| `conformance/operator/test-disk.ps1`, new | DK1 to DK7 below, against the built program on Windows, with a stand-in `aws` that holds the volumes and a stand-in `ssh` | [operator.md, disk](operator.md#disk), [retire](operator.md#retire) | #0546 |
| `box/windows/tests/test-agentspace-disk.ps1`, new | The host's script over stand-in Storage functions, which record each call: the finding of the disk by its serial, the refusals of a letter held and of the boot disk, a new disk set up in order, content deciding every format, with a disk that reads as an unwritten encrypted volume, small writes in each place that is looked at, a wiped disk, and the partition's hash changed or missing, each stopped step finished, the grow, the release, the usage errors and its one seam | [operator.md, disk on a Windows host](operator.md#disk-on-a-windows-host) | #0546 |
| `conformance/operator/test-unmet-windows-deploy-sync.ps1`, changed | W23 and W27 expect `RootVolumeGiB=64` and a root volume of 64 GiB | [operator.md, deploy](operator.md#deploy), [grow](operator.md#grow) | #0546 |
| `conformance/operator/test-unmet-host-retire.ps1`, changed | The top-level and `retire` help, the command list and `-Confirm`'s message take `disk`; X4 and X5 expect a `windows/amd64` host's one read of its disks before the calls about its stack, with the registry unchanged at that read | [operator.md, retire](operator.md#retire) | #0546 |
| `conformance/operator/test-unmet-usage-help.ps1`, `test-unmet-platform-flag.ps1` and `test-unmet-host-commands-line.ps1`, changed | The top-level help and the command list take `disk` | [operator.md, The top level](operator.md#the-top-level) | #0546 |
| `box/windows/tests/test-agentspace-files.ps1` and `test-agentspace-guard.ps1`, changed | Their lists of `box/windows`'s scripts take `agentspace-disk.ps1` | [operator.md, Windows hosts](operator.md#windows-hosts) | #0546 |

`test-disk.ps1`'s cases:

| Case | What it shows |
|---|---|
| DK1 | The list: one line for each disk in the order of the letters, after one read, or `Disks     none` |
| DK2 | `-Add` from nothing: the AWS calls in order, the volume's kind and tags among them, then one ssh that sets the disk up |
| DK3 | An `-Add` whose host step failed is finished by the same command, with no second volume |
| DK4 | `-Grow` changes the volume to the total and has the host grow its file system to it |
| DK5a, DK5b | `-Remove` from a running host releases, detaches and deletes in that order; a release that fails makes neither a detach nor a delete |
| DK6 | Four command-line refusals, each with its line and no AWS call |
| DK7a, DK7b | `retire` of a host with a disk is refused, naming it, after one AWS call, with the registry unchanged; so is a `retire` whose read of the disks fails |

**The plants** (one fault each), `dk1` to `dk7` in `conformance/operator/plants/patches`; that folder's README,
"The v1.15 disk plants", gives each one's fault, tag and what fails under it. Each was
shown on `linux/arm64` to fail for its own reason: `dk1` three results of the script's test, `dk2` one, `dk6` four
and `dk7` four, in a scratch driver; `dk3` two tests of the operator crate, `dk4` one and `dk5` four; and DK7b against the program
built with `dk4`. DK3 failing under `dk5` was shown against a scratch fake alone.

**What no case shows here:** DK2 to DK5 against the Rust operator, and every Windows file of this story run on
Windows. Those runs, plants included, are the turn's Windows runner's. A real disk's raw read, serial number and
Storage cmdlets are D207 L5's live check.

### v1.15-T02-S03's cases and plants

**RFC 2119 keywords again.** E1.15-T02-S03 (#0555; D206 W4, W4a) makes a `touch` and a `renew` of a
`ready` `windows/amd64` lease reach its host, with the host's own stamp program as the remote command
([lease-api.md, `touch`](lease-api.md#agentspace-lease-touch),
[`renew`](lease-api.md#agentspace-lease-renew)). A Linux lease's ssh is as it was. **A build older than
this story's fails the four results of a Windows touch, and M15**, since it starts none; **a v1.15 build MUST pass every result line.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/lease-cli/test-lease-reach.ps1`, changed | The Windows no-start result is replaced by four: the stand-in started exactly once, exit 0 with nothing on stderr; its exact arguments; and, with a stand-in that exits 1, the document a quiet run prints and the one warning with `ssh exited 1`. 33 results with a CA and 20 without | [lease-api.md, `touch`](lease-api.md#agentspace-lease-touch) | #0555 |
| `conformance/lease-cli/test-unmet-lease-platform-create.ps1` (M15), changed | Its home has a quiet stand-in; after the renew it was started once, with the Windows arguments, and the release starts none. No result is added or removed | [lease-api.md, `renew`](lease-api.md#agentspace-lease-renew) | #0555 |
| `conformance/lease-cli/plants/patches/rh13.patch` to `rh15.patch`, new | No case: the plants below, one edit under `crates/` each | As above | #0555 |

**The plants** (one edit each):

| Plant | The fault | The results tagged with it |
|---|---|---|
| `rh13-windows-left` | A `windows/amd64` lease starts no ssh | The four Windows touch results, and M15 |
| `rh14-windows-true` | A `windows/amd64` lease's remote command is `true` | The Windows arguments result, and M15 |
| `rh15-linux-gets-touch` | A Linux lease's remote command is the Windows one | The two Linux arguments results, the touch's and the renew's |

- **M15 is tagged with `rh2-renew-no-ssh` and `rh11-arguments` too.** Of the four Windows touch
  results, the start is tagged with `rh1-touch-no-ssh` too, the arguments with `rh1` and `rh11`, the
  exit 1 document with `rh7-failure-fails` and its warning with `rh6-no-warning`.
- **`rh10` is retired**, since what it planted, a Windows lease that is reached, is now right.
- **`rh6`, `rh9` and `rh11` were made again**, with their context alone: their edits are as they were.
- **What is shown on `linux/arm64`** is each plant failing tests of `agentspace-cli`, for its own
  reason, and building for `x86_64-pc-windows-msvc`. **The conformance files were parse-checked and
  alias-checked there, and not run**: the lane runs only on Windows, so their runs, plants included,
  are the turn's Windows runner's.
- **What no case shows:** a touch of a real Windows host. The stand-in is no host, so that the stamp
  program runs over ssh, under Git Bash, and how long a stopped host takes to answer, are a live
  check's.

### E1.15-T02-S04's cases and plants

**RFC 2119 keywords again.** E1.15-T02-S04 (#0556; D206 W5) turns progress off in every script sent in the encoded
form, has a failed Windows step say why in one line, and has `sync` name the folder it copies. Every script sent to
Windows PowerShell 5.1 MUST start the same way, and the cases read it from the command: progress off, stop at an error,
and a trap that writes `<what> failed: <reason>` on one line; the push writes the three short, its trap silent, after
its `using namespace` lines. **A build before this story fails every result that reads an encoded command's script**,
and the cases below; **a build with it MUST pass every result line.** None of the new cases needs
`C:\Projects\localswim`: each ends before step 7 or accepts that step's skip.

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/operator/windows-common.ps1`, changed | `Get-WnEncodedProblems` checks the script's first lines, and that it writes no record itself, so every result that reads an encoded command checks them; the `ssh` stand-in can answer as a PowerShell writes to a stderr that is a pipe (`Set-WnPowerShellAnswer`) | [operator.md, The remote command on Windows](operator.md#the-remote-command-on-windows) | #0556 |
| `conformance/operator/test-unmet-windows-deploy-sync.ps1`, changed | The six results below, W25's | [operator.md, sync](operator.md#sync), [sync on a Windows host](operator.md#sync-on-a-windows-host) | #0556 |

| Case | What it shows | Plants |
|---|---|---|
| A failed install | Exit 1; the install's two lines on stderr as they are, then `agentspace: Install on the instance failed.` last, nothing added; no `CLIXML` and no `<Objs`; nothing sent or copied after row 4 | `ws2` |
| An error in the step's own script | Exit 1; `Starting the install failed: <reason>` on one line though the reason has two, then the install's failure; no `CLIXML` and no `<Objs` | `ws1`, `ws6` |
| Progress on every step | Exit 0 with no `CLIXML` and no `<Objs`, each remote step, the push included, having a progress record; each step's script starts as above | `ws1`, `ws2`, `ws6` |
| A Windows host's copy line | `Copying box/windows to the instance...` once, and `box/system` nowhere | `ws3` |
| `sync -All` over a Linux and a Windows host | Under each `Host` line, that host's own folder's copy line alone | `ws3` |
| A failed row 1 | The step's line, then `agentspace: Removing the old staging folder on the instance failed.` last; one ssh and no scp; the script sent writes that line by `[Console]::Error.WriteLine` in a line that is not its trap's, with `it is still there` for no reason, its reason made one line | `ws4`, `ws5`, `ws7` |

- **The stand-in's rule**, read from the script it was sent and never from the case. It writes an error nothing in the
  script catches, and a progress record, as XML after `#< CLIXML`, the step's plain lines between the two. A trap at the
  script's start takes the error: what it writes is a plain line, and there is no record. A script that turns progress
  off makes no progress record. For `pwsh` with `-OutputFormat Text` it writes text and no XML.
- **Measured on 2026-12-26, on a laptop and on a Windows host over ssh:** Windows PowerShell 5.1 writes XML with and
  without `-OutputFormat Text`, progress off leaves no progress record, a `[Console]::Error.WriteLine` line stays
  plain, and a trap takes a throw and a program that is not there, leaving its plain line alone. PowerShell 7 writes
  text with the flag. **Not measured on Windows:** `$ErrorActionPreference = 'Stop'` with a cmdlet that fails, and the
  trap's `-replace`. These cases show what the operator sends and passes on, never what a real host writes.
- **A line a case's stand-in writes for a step is made up, or is the step's own line as the spec words it.** That a
  script itself writes its line is shown here for row 1 alone, from the script's text. `agentspace-windows` has
  tests that run the scripts, and they run on Windows alone.
- **No case drives `desktop`**, so none reads the PowerShell 7 line or its script.

**The plants** (one fault each) are in `conformance/operator/plants/patches`; that folder's README, "The v1.15 Windows
step message plants", gives each one's fault, tag and what fails under it.

**What no case shows here:** the six results against the Rust operator, and their plants against it, since these files
run on Windows alone: those runs are the turn's Windows runner's. On `linux/arm64` the cases' own code was run against
a fake operator that sent the commands dumped from the sound and from each planted build.

### v1.15-T02-S02's cases and plants

**RFC 2119 keywords again.** E1.15-T02-S02 (#0554; D206 W3) has the keeper read the proof of life of a
running host of every platform, `windows/amd64` and `linux/amd64` as `linux/arm64`
([keeper.md, A running host's read](keeper.md#a-running-hosts-read)). **A build of the story MUST pass
every result line.** **A7's old meaning was pinned by D130 and is changed by D206 W3**: a running host
off `linux/arm64` was left with `The host is not linux/arm64.`, with no program started for it, and is
now read. **That reason is gone.**

| File | Cases it holds, or what changed | Spec section | Card |
|---|---|---|---|
| `conformance/keeper/test-unmet-keeper-idle.ps1`, changed | A7 is now A7a to A7i, each a case of its own, and A23 is new. `-Case A7` selects all nine. A Windows host's answer from the ssh stand-in ends its lines in CR LF | [keeper.md, The idle backstop](keeper.md#the-idle-backstop), [A running host's read](keeper.md#a-running-hosts-read), [A check](keeper.md#a-check) | #0554 |
| `conformance/keeper/idle-operator-stub.cmd`, changed | It refuses a `status -Host` value that holds a period, with the real operator's line and exit 2. The other two stand-ins are unchanged | [keeper.md, A check](keeper.md#a-check) | #0554 |

| Case | The host and its read | What it shows | Results |
|---|---|---|---|
| A7a | `windows/amd64`, a transcript time 2 hours and a proof file 90 minutes old | `status -All`, `status -Host p -Platform windows/amd64 -Quiet`, ssh and the release; the `alive acted` line with `platform=windows/amd64`; ssh's ten arguments; `AGENTSPACE_NO_START=1` for ssh | 5 |
| A7b | `windows/amd64`, the proof file 10 minutes old, the transcript time 3 hours | Read and kept: no line, no release | 3 |
| A7c | `windows/amd64`, the transcript time 10 minutes old, the proof file 3 hours | Read and kept: no line, no release | 3 |
| A7d | `windows/amd64`, ssh exits 1, beside a stopped `linux/arm64` host `q` | The Windows host is left with `reason=ssh exited 1.`, and `q`'s lease is released | 3 |
| A7e | `linux/amd64`, as A7a's times | As A7a, with the remote command of a `linux/arm64` host | 4 |
| A7f | `linux/amd64`, as A7b's times | Read and kept | 3 |
| A7g | `linux/amd64`, ssh exits 3 | Left with `reason=ssh exited 3.`: only a Windows host's exit 3 has a reason of its own | 3 |
| A7h | A `windows/amd64` lease, and a report whose part has the `Platform` line `linux/amd64` | Left with `reason=The status report gives another platform for the host.`; only `status -All` runs | 3 |
| A7i | `windows/amd64`, ssh exits 3 with nothing on stdout | Left with `reason=A transcript on the host, or its folder, could not be read.`; no release | 3 |
| A23 | `linux/arm64`, ssh exits 0 with a stale time line and no `read-ok` | Left with `reason=The read gave no read-ok line.` (D130 pin I9) | 3 |

Each count includes the case's result for the tripwires.

- **The tenth argument of a Windows read is decoded by the case**, from base64 of UTF-16LE, and
  compared with a copy of the script pinned in the case file, as the Linux remote is pinned. Line ends
  are compared as LF, and the spaces that the encoder adds at the end are not compared. **A change of
  the keeper's script MUST change that copy with it.**
- **The Windows read exits 3, with nothing on stdout, when a transcript in its window, or its folder,
  cannot be read**, and the keeper gives that exit its own reason (A7i). Every other failure of the
  read stays exit 1. The four `-o` pairs are the same for every platform:
  `AGENTSPACE_NO_PROOF` does not arrive on a Windows host, and nothing needs it there.
- **What no case shows:** what the script does on a host, its exit 3 included, since the stand-in runs
  none, which is live;
  a running host of a platform that is none of the three, and a Linux host whose `Platform` line is
  wrong, which are the crate's own tests.
- **The plants** are seven, `ka30` to `ka36`, in [the proof-of-life section's
  table](#v105-t01-s03s-proof-of-life-cases-and-plants), and each one's patch and run is in
  [holder-refused-plants.md](../conformance/keeper/holder-refused-plants.md). `ka14-windows-host-read`
  is retired. `ka30` and `ka31` are made in `platform_refused`: A7h's check of the lines fails under
  `ka30` only there.

## The gaps

**A gap is a spec section that no sorted check covers.** The sorted checks leave these.

| Spec section | Gap |
|---|---|
| operator.md: The token push | **Covered by `conformance/operator/test-unmet-push.ps1`**, through the seam, and it fails against the prototype until a build meets the seam ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). What it leaves is in [Coverage](#coverage-of-the-operator-and-the-keeper) |
| operator.md: The time zone | The seven legacy names and the zone check are covered by `test-unmet-push.ps1`. The conversion of a Windows zone ID is not, and [Coverage](#coverage-of-the-operator-and-the-keeper) says why |
| operator.md: Commands (`deploy`, `up`, `sync`, `down`, `status`, `grow`), Starting a host and waiting for it, A Linux host as the laptop sees it, The AWS side | `up` runs through the seam in `test-unmet-push.ps1` and `test-unmet-proxy-steps.ps1`, as far as the calls they stand in for go. **`down`, `status` and `grow` are covered by `test-unmet-commands.ps1`, and the start-and-wait step of `up` (the stopped and stopping boxes, the wait and its deadline, the patch question's answers) by `test-unmet-start-paths.ps1`** (E0.06-T04-S02, #0132), each failing against the prototype ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). `deploy` and `sync` have no check, and [Coverage](#coverage-of-the-operator-and-the-keeper) says why. **From v0.07, `-Host`, `-All`, `bootstrap` and `provision` have cases through the seam** (E0.07-T04-S02, #0156), and each command's real effect on a host is one of E0.07-T05-S01's live checks ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.07's rows). **From v0.08, `guard`, `status -All`'s `Leases` and `Guard` lines, `grow`'s refusal and `sync`'s patch wait have cases** (E0.08-T04-S01, #0182: `test-unmet-guard.ps1`, `test-unmet-status-leases.ps1`, `test-unmet-grow-zero.ps1` and `test-unmet-sync-patch-wait.ps1`), and what no stand-in shows is one of D62's live checks ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.08's rows). **From v0.09, `deploy` and `provision` by size have cases** (E0.09-T04-S02, #0206: `test-unmet-host-deploy-size.ps1` and `test-unmet-host-provision-size.ps1`), and a host's type change is one of D70's live checks ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.09's rows) |
| operator.md: Command line | **The usage errors and the help texts are covered by `test-unmet-usage-help.ps1`** (E0.06-T04-S02, #0132), which fails against the prototype. **The rules for an unset or empty `USERPROFILE` are shown by the programs' own tests, not from outside**, because no check runs a program with it unset or empty ([The harness](#the-harness)); `SystemRoot`'s are checked from outside, with `USERPROFILE` in the throwaway home. An alias holding a line feed has no check: `cmd.exe` cuts the value at the line feed to a valid alias, so a run could get past the refusal and reach AWS. A check of it needs a way to start the operator that does not pass through `cmd.exe` |
| operator.md: The ProxyCommand | The argument refusals (`test-proxy-arguments.ps1`), the steps (`test-unmet-proxy-steps.ps1`) and what a caller sees (`test-unmet-proxy-connect-time.ps1`) are checked, the last two failing against the prototype ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). What is left is in [Coverage](#coverage-of-the-operator-and-the-keeper) |
| operator.md: `ca` | **Covered by `conformance/operator/test-ca.ps1`**, which passes against the prototype. What it leaves is in [Coverage](#coverage-of-the-operator-and-the-keeper) |
| lease-api.md: Values (Lease ID), Input tolerance | **Covered by `conformance/lease-cli/test-id-whole-value.ps1` and `test-unmet-id-line-feed.ps1`** (E0.06-T04-S03; #0029 point 2; #0110): `get`, `renew` and `release` of `<id>.`, `<id>..`, `<id> .` and `<id>.` with a line feed after it are `invalid_value` for `id` and change nothing, and a line feed inside the ID is refused. **A trailing line feed alone is not refused, and a line feed before the ID is not:** both are surrounding whitespace, which [Input tolerance](lease-api.md#input-tolerance) trims before the check, so the lease is found. The second file fails against the prototype, whose `.cmd` cuts the command line at the first line feed ([The files that are expected to fail](#the-files-that-are-expected-to-fail)). Left: the whole-value rule of the other values is shown only by `test-values.ps1`'s cases |
| state.md: The home folder, Requirements the prototype does not meet yet | **Covered in part** by `test-home-userprofile.ps1` and `test-relative-folders.ps1` (E0.06-T04-S03; #0110 point 4), and by `conformance/keeper/test-unmet-launch-request-full-paths.ps1` (E0.06-T04-S03), which starts a keeper with a relative `AGENTSPACE_STATE_DIR` and requires the `log`, `directory` and `result` of the holder's launch request to be full paths. **Not seen from outside, each for its reason:** a relative `USERPROFILE`, and `USERPROFILE` unset or empty, because the harness refuses to give a program an override of it and a check does not work around the harness; and the operator's `deploy` and `sync` and the keeper task's launcher finding the home through `USERPROFILE`, because showing it needs the real `go`, `ssh-keygen` and Task Scheduler, which no check runs ([operator.md Q30](operator.md#open-questions)) |
| state.md: The CA (Its checks) | **Covered in part** by `test-ca-public-key-words.ps1` (E0.06-T04-S03; #0110 point 4). The prototype passes it, because it also refuses each changed key through the parse check that comes later, so no file here tells its case-insensitive comparison from the exact one. A tab or two spaces between the two words is asserted too, for `create` and `renew`, and so is a refusal of a line break (LF, CR, VT, FF, CRLF) between the words and of a leading U+00A0: the key is read as `ssh-keygen` reads it, trimmed of ASCII whitespace and split at spaces and tabs only, in one reading for checks 4 and 5 (architect, 2026-11-19, #0136, as corrected). The Rust build met it only after `check_ca_keys` was fixed in the same story |
| state.md: The instance-ID cache | **Covered in part**: `test-lease-ignores-instance-cache.ps1` (E0.06-T04-S03) shows the lease CLI never needs it: a cache that cannot be read (a folder where the file is, a file that is not JSON) changes no command's outcome, and neither does a valid one. Whether the CLI opens it is not seen. `conformance/operator/test-unmet-proxy-steps.ps1` and `test-unmet-push.ps1` seed it at `%USERPROFILE%\.agentspace\instance-id.json` and require the cached instance. **Left:** that the operator writes it there when it is missing, which needs a stand-in `aws` that answers `cloudformation describe-stacks` |
| lease-api.md: States | The expiry boundary (`expired` exactly at `expires_at`, `ready` one second before) needs a clock the check controls |
| lease-api.md: The credential | A short-ID collision, and a caller-chosen lease ID refused by the credential step, cannot be reached through the CLI. The requirements the prototype does not meet are in `test-unmet-*` files, not here ([The files that are expected to fail](#the-files-that-are-expected-to-fail)); the certificate's valid-after is a SHOULD and has none ([SHOULDs not checked](#shoulds-not-checked)). The key's access rules are not checked, because they are a Windows security descriptor ([lease-api.md Q12](lease-api.md#open-questions)) |
| lease-api.md: `renew`, States | **Checked:** a `renew` of a lease whose key pair is missing (both `id_ed25519` and `id_ed25519.pub`, so that no certificate can be issued, and the key MUST NOT change: [lease-api.md, `renew`](lease-api.md#agentspace-lease-renew)), of one whose folder is gone, and of one whose record cannot be written (the state file held open without delete sharing, which [state.md, Replacing a file](state.md#replacing-a-file) says makes a rename fail) each fail with `internal` and leave the record, the key, the alias and the config as they were, with no temporary file and no folder made. **Not checked, because the prototype does not meet it:** a failed `renew` MUST leave the previous certificate byte for byte (#0041 point 3). The prototype leaves the new one when the record cannot be written. That is a `test-unmet-*` requirement, held by `conformance/lease-cli/test-unmet-renew-keeps-certificate.ps1` |
| lease-api.md: `release`, States | **Not checked, because the prototype does not meet it:** a `release` that fails part way MUST NOT leave a lease `ready` with its alias, key or certificate gone (#0041 point 3). Holding the lease's key file open without delete sharing makes the prototype's `release` fail with `internal` after it has deleted the alias file, which leaves a `ready` record with no alias. That is a `test-unmet-*` requirement, held by `conformance/lease-cli/test-unmet-release-partial.ps1` |
| state.md: The lease state file, #0041 point 2 | **Not checked, because the prototype does not meet it:** a stored `ready` record with no `driver` MUST be renewed and released by the v0 default driver, and `renew` and `release` MUST NOT add the member. The prototype fails both with `internal`. That is a `test-unmet-*` requirement, held by `conformance/lease-cli/test-unmet-record-no-driver.ps1` |
| state.md: The `Include` line | **Not checked, because the prototype does not meet it:** when the line is below a `Host` line, `create` MUST say that a person has to move it to the top of the file. The prototype fails `create` with `internal` and leaves everything as it was, as it MUST, but its message names neither the line nor the move. That is a `test-unmet-*` requirement, held by `conformance/lease-cli/test-unmet-include-message.ps1`, which checks the move and the top only |
| driver.md: How it is reached; state.md: The alias file | **The default ProxyCommand is checked only as far as D8 makes it visible**, by `test-lease-alias-file.ps1`: one of the two forms, the full path of a program that exists, `cmd.exe /d /c` from the system folder when and only when it is a `.cmd` or `.bat`, and the alias last. That the program is the one beside the CLI's executable is not checked, since the prototype's entry point (`bin\agentspace.cmd`) is not its CLI's code. Neither check seeds an instance-ID cache, because `create` MUST NOT need one (D21); the prototype's need of its checkout's copy is `test-unmet-default-transport-no-cache.ps1`'s ([The files that are expected to fail](#the-files-that-are-expected-to-fail)), and in a checkout without it the alias-file check's one default-line result is SKIPPED |
| lease-api.md: Times | **The run in another zone exists, and who makes it is settled** ([What the specs require of the suite](#what-the-specs-require-of-the-suite)): a machine whose zone is not UTC, run by the agent or person who runs the suite for the build. No check sets the zone, because Windows has no variable for it. The expiry boundary second needs a clock the check controls ([Q6](#open-questions)) |
| lease-api.md: Concurrency and atomicity | **Covered by `conformance/lease-cli/test-lease-concurrency.ps1`**: concurrent creates, renews and a release as separate processes, readers that never wait, and the 30-second limit for each of the three commands. It is evidence and not proof ([What the specs require of the suite](#what-the-specs-require-of-the-suite)). Left: a failed `release` leaving the lease as it was (the `release` row above), and a command killed in the middle |
| lease-api.md: The program | Arguments reach the program unchanged from Git Bash have no check, since it needs Git Bash. **An argument such as `-:x` is checked, and fails against the prototype** (#0083 point 1; #0110): `conformance/lease-cli/test-unmet-runtime-refused-argument.ps1` runs it in each position and as a flag's value, and the prototype's runtime refuses it with exit 1 and no error document. **A line feed inside an argument is checked, and fails against the prototype**: its `bin\agentspace.cmd` cuts the argument at it, so a project value `a<LF>b` is read as `a` and the create succeeds, where the spec requires `invalid_value`. The check is `conformance/lease-cli/test-unmet-argument-line-feed.ps1`, which fails against the prototype ([The files that are expected to fail](#the-files-that-are-expected-to-fail)) |
| lease-api.md: The credential, no CA | `create` and `renew` MUST fail with `internal` and make no CA when none exists (#0029 point 3). **The prototype's `create` makes one**, so the check of the rule fails against it: `conformance/lease-cli/test-unmet-no-ca.ps1` ([The files that are expected to fail](#the-files-that-are-expected-to-fail); [docs/state.md](state.md#its-checks)). Also checked, and passing: an unsatisfiable `create` with no CA answers and makes none |
| driver.md | The driver boundary is in-process, so no conformance check can drive it. The registration checks are not movable. What a caller sees of the driver is covered by `conformance/lease-cli/test-lease-driver-outcomes.ps1`: unsatisfiable requests, no driver name in any output, and a failed alias step. A foreign alias file kept by a failed `create` is not movable, since the alias name comes from a random ID. **From v0.09, what a caller sees of placing by size is covered by Z1 to Z16** (`test-unmet-sizes-place.ps1` and `test-unmet-sizes-pending.ps1`, #0205), and the in-process parts, `SIZES`, the map, `meets`, `resize_target` and place's decision row by row, by `agentspace-driver-ec2`'s own tests (E0.09-T02-S02, #0201; E0.09-T03-S01, #0203) ([The files that are expected to fail](#the-files-that-are-expected-to-fail), v0.09's files) |
| keeper.md: The installed task | No conformance check covers an installed task. The three installer cases were in `scripts/` as prototype code until E0.06-T06-S01 removed them, and [Coverage](#coverage-of-the-operator-and-the-keeper) says why |
| keeper.md: Release grace, card #0068 | **Checked by `conformance/keeper/test-unmet-holder-dies-mid-pass.ps1`, which fails against the prototype** ([The #0068 file](#the-0068-file-test-unmet-holder-dies-mid-passps1)). The gap that remains is the window itself: the keeper logs nothing when its look finds a holder alive and its pass then waits for `board-holder.lock`, so no event marks the moment between the look and the trust check. The file enters it with one bounded wait from the keeper's own `skipped` line, reads the log to see which path the keeper took, and reports SKIPPED if it missed. The second case in the file reaches the same rule with no timing, through a record that is gone |
| keeper.md: Checking the keeper, card #0066 | **Shown for the Rust keeper (E0.06-T04-S01):** the "Watch locked" case passed 5 times in a row beside two other copies of the suite ([The keeper suite](#the-keeper-suite)). **Not shown:** the same under the prototype's keeper, a heavier load, which no run was made with |
| keeper.md: The task's launcher; Stopping and starting the keeper | Nothing runs the launcher, the install, or the End and restart steps: they need the real Task Scheduler |
| keeper.md: Starting a holder | The refusals of "Before the start" (a state folder or a keeper path holding a `"`, an alias outside the form), the create retries, the 10-second bound on one process-create call (D35) and the 35-second, 60-second and 105-second bounds (the last was 95 until the architect's ruling R9 of v1.0-T02, 2026-11-30, which counts the record's 5-second write) have no case. The first needs a path that holds a `"`, which Windows refuses, and an alias outside the form, which the lease state's schema refuses; the rest need a launcher that does not answer, or a create call that does not return |
| keeper.md: Locks | The `board-holder-keeper.lock` error path (any error other than the file being held) and the `board-holder.lock` error that is not "in use" have no case |
| state.md: The keeper's files | The share modes and the access rules of the keeper's files, and the temporary files of a killed pass, have no case; the new case checks the JSON files' schemas, bytes and the launch files' removal only |
| The live-box check | `check-forward-release.ps1` is the only check of the box's sshd, and the conformance suite does not run it |
| driver.md: place_pending, and a run's own records | **No lease CLI case reaches it**: only a provisioning run calls `place_pending`, and the lease CLI's stand-in run never does ([driver.md, Conformance cases for v0.07](driver.md#conformance-cases-for-v007)). Covered from the operator's side by `test-unmet-host-provision-place.ps1`, with a seeded lease state file, and by E0.07-T05-S01's live check of a first agentspace lease ([Coverage](#coverage-of-the-operator-and-the-keeper)). **From v0.09, `place_pending` places only the leases the host meets, and answers or leaves the rest** (D68's change, pin P1): its lines are `test-unmet-host-provision-size.ps1`'s step 9 case (#0206), its answers `agentspace-driver-ec2`'s own tests (E0.09-T03-S01, #0203), and a lease placed by a real resizing run D70's "Bigger" live check, E0.09-T05-S01 (#0208) |
| operator.md: deploy, provision, bootstrap and sync on a real host | **No stand-in can make a host** (D53): a real stack, a real instance, a real key exchange, sshd's trust of the CA and a real Session Manager session have no seam, and `go` and `ssh-keygen` have none either ([operator.md Q30](operator.md#open-questions)). The calls are covered by the operator's v0.07 files, and each real effect is one of E0.07-T05-S01's live checks ([Coverage](#coverage-of-the-operator-and-the-keeper)) |
| driver.md, operator.md: a host's type change (v0.09) | **No stand-in can show a host's type change** (D70): a stand-in `aws` shows the `InstanceType` the operator passes and the answer it reads, and only a real stack changes the instance's type. The calls are `test-unmet-host-deploy-size.ps1`'s and `test-unmet-host-provision-size.ps1`'s (#0206); the change itself, the host coming back at the new type, the first lease after the install recording its type, and the real AWS CLI's `describe-stacks` answer in the form read are D70's live checks, E0.09-T05-S01, #0208 ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.09's rows). The box is not resized live (D70) |
| keeper.md: the keeper on a host that is not the box | The stub holders show every rule of [Hosts](keeper.md#hosts) in a throwaway home; that the keeper holds the board on agentspace's own host is E0.07-T05-S01's live check ([Coverage](#coverage-of-the-operator-and-the-keeper)) |
| keeper.md: Starting the guard | **Covered by `conformance/keeper/test-unmet-keeper-guard.ps1`** (E0.08-T04-S03, #0184), against a stand-in guard ([The guard's start: the keeper's v0.08 cases](#the-guards-start-the-keepers-v008-cases)). What it leaves is E0.08-T05-S01's live check that the installed keeper starts the real guard ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.08's rows). Three of the `<why>` texts of [The keeper's lines for it](keeper.md#the-keepers-lines-for-it) are the keeper crate's own tests, since no case can bring them about from outside |
| operator.md: `guard`'s timing, a host's stop and a real session | **No stand-in can show a host stopping, a real Run Command or a real session, and the suite has no fake clock**, so the grace's timing is D62's live checks, E0.08-T06-S01 (the box) and E0.08-T06-S02 (agentspace's host) ([Coverage](#coverage-of-the-operator-and-the-keeper), v0.08's rows). The time format at a chosen hour is a crate test, E0.08-T03-S02. **From v0.09, the guard meeting a resize** (D68: not stopping a host while its run holds `provision.lock`, and a `pending` lease explaining it outside the lock) **is D70's "The guard" live check, E0.09-T05-S01 (#0208)**; `test-unmet-guard.ps1`'s held-`provision.lock` and `pending`-lease cases already show the rules a resize relies on, and `crates/agentspace-guard` is unchanged on `main` since v0.09 began |
| `box/system`: the idle check on a host | **Covered in part by `box/tests/test_agentspace_idle.py`** ([The idle check's test](#the-idle-checks-test)), **whose 49 cases hold #0192's four parts since E0.12-T02-S03 (#0252)**, so what is left is the host itself. The check with no seam set on a real host, the laptop away, is E0.08-T05-S01's live check, and `/run/agentspace/lease-horizon` as a real guard run writes it |
| driver.md, lease-api.md: `release` ending a desktop-app session | **Covered for stand-in clients** by `test-unmet-release-ends-connections.ps1` (E0.08-T04-S02, #0183) and, for the second walk, the further walks of D59 as changed for v0.10-T03 (E0.10-T03-S02, #0196) and the cases no stand-in shows (another user's process, a refused termination), by `agentspace-connections`' and the EC2 driver's own tests ([driver.md, How it is checked](driver.md#how-it-is-checked)). The desktop app's own connections and the host's end of an ended connection are E0.08-T06-S02's live check |
| driver.md: Starting a provisioning run, step 2 (D77), row 6 with a seeded `last_success_at` | **A known gap** (the architect, for v0.10-T04, on E0.10-T04-S01's reviewer's N1): no lease CLI case shows driver.md's row 6 together with a seeded `last_success_at`, since every `create` of Y1, Y2, Y4 and Y5 is made on the whole seed and reaches row 1. Rows 1, 2 and 6 share step 2's spacing, and step 2 is covered directly by `agentspace-driver-ec2`'s `tests/due_after_success.rs` (#0216) |
| driver.md: Starting a provisioning run, a lease created after `place_pending`'s last re-read and before the run exits (pin P31) | **Not shown by any case**: no stand-in can time it, and it is the order of the locks ([driver.md, Conformance cases for v0.10](driver.md#conformance-cases-for-v010)). D80's live check starts no instance, so it does not show it either |
| state.md: What a plan lease adds (the stored `sized_for` and `plan`, `driver` required with them, the `plan_too_large` record, and the plan never printed) | **Covered in part, and not by a lease CLI case**: no lease CLI case reads a plan lease's record in the lease state file, and every plan case reads the document the program prints. The record's form is `test-state-schemas.ps1`'s samples (the lease state file's plan leases, its `plan_too_large` record and their invalid samples, and the copy of the plan schema's `$defs`), and what `create` writes is the crates' own tests (`agentspace-state`'s `tests/plan_record.rs` and `tests/sized_for_document.rs`, `agentspace-cli`'s `tests/lease_plan.rs`). **The file's growth with every plan lease is accepted** (state.md, pin P29), and no case shows it |
| lease-api.md: Plan, the per-agent footprint (D73, D76) | **Covered at today's figure only**: `test-plan-sizes.ps1`'s edges and `test-plan-errors.ps1`'s 32 are taken from lease-api.md's size table at D131's footprint, a quarter of a vCPU and 1 GiB for each agent beside a base of a quarter of a vCPU and 4 GiB, with its floor of `m` for 3 or more and its cap of 32 (E1.0-T03-S02, #0301), and the footprint is not part of the contract, so a new figure changes those two files and no contract version |
| state.md: What a plan lease adds, a board lease's `plan_source` (D86; the architect, for v0.11-T01, pin P7) | **Covered in part, and not by a lease CLI case**: no case reads a board lease's record in the lease state file, since no output prints `plan_source` (D87) and every board case reads the document the program prints. The record's form is `test-state-schemas.ps1`'s samples (`leases.state.plan-source.json` and its invalid ones), and what `create` writes is the crates' own tests (`agentspace-state`'s `tests/plan_source.rs`, `agentspace-cli`'s `tests/lease_board.rs`) |
| lease-api.md: TTL, the factor of half again (D85) | **Covered at today's figure only**: `test-plan-turn-ttl.ps1` takes the budget and half again from lease-api.md's TTL section, and the factor is not part of the contract, so a new factor changes that file and no contract version |
| lease-api.md: The board read, the rows that no stand-in answer reaches (the architect, 2026-11-26, for v0.11-T04, pins P10 and P11) | **No lease CLI case shows them, and a crate test owns each**: `LOCALAPPDATA` unset, empty or only whitespace (`agentspace-cli`'s `tests/lease_board.rs`, `localappdata_unset_empty_or_only_whitespace_is_an_internal_error_and_reads_no_board`), a 200 that is not the shape (`agentspace-board`'s `tests/read_epic.rs`, `a_200_that_is_not_the_shape_could_not_be_read`), a connection closed with no answer or an answer that stops short (`a_connection_closed_with_no_answer_does_not_answer` and `an_answer_that_stops_short_does_not_answer`, in the same file) and the 30 seconds after which a board that never answers is given up on (`slow_a_board_that_never_answers_is_given_up_on_after_30_seconds`, in the same file) |
| Every file of `conformance/` that quotes captured program output in a failure's reason (#0230, #0243) | **Met by #0243** (E0.11-T05-S02): every reason that quotes captured output passes through [the shared mask](#the-shared-mask). **The helper `Get-HpLogShape` and one provision reason were masked first** (#0240), and the places #0243 fixed are listed whole, file and line, in [the v0.11 run record](runs/e0.11-t04-s03.md#captured-output-quoted-unmasked-0243). The harness's own `Could not start the program: <message>` is a run's stderr, not a reason, and is masked wherever a reason quotes that stderr |
| `box/windows`: the host agent on a real Windows host (D96) | **Covered in part by the sixteen files of `box/windows/tests/`, written** ([v0.12's planned cases for the Windows host](#v012s-planned-cases-for-the-windows-host), WB1 to WB36 and the ten files that hold no `WB` case), which run under PowerShell 7 on the laptop through seams and stand-ins. **What no stand-in shows is E0.12-T05-S02's live check**: the real scheduled tasks, `shutdown /s`, the Windows Update Agent's real API, the real `sshd -t`, the switch-off of Windows Update's own installs and restarts by the first boot, the bootstrap and the install, and the patch run's time on an older image ([What no Windows case shows](#what-no-windows-case-shows)). The bootstrap, `agentspace-tools.ps1`, `localswim.ps1` and the `localswim` shim have no seam, so no case runs them: `test-agentspace-files.ps1` parses `bootstrap.ps1` and `localswim.ps1` under Windows PowerShell 5.1, checks the shim's line endings and `localswim.ps1`'s first refusal, and `test-agentspace-guard.ps1` checks `agentspace-tools.ps1`'s account guard, and the rest is E0.12-T05-S02's live check |
| operator.md: `retire` (D104) | **Covered in part by X1 to X8** (`test-unmet-host-retire.ps1`, [v0.12-T06's cases for `retire`](#v012-t06s-cases-for-retire)), through the stand-in `aws` and the real `ssh-keygen` in a throwaway home. **No stand-in can delete a stack**: the instance and its volume gone, and a real `DELETE_FAILED`, are E0.12-T07-S01's live run; the wait's deadline is the operator crate's test |
| operator.md: a `windows/amd64` host through the operator (D91, D94 to D97) | **Covered in part by W20 to W32, written** (the four `test-unmet-windows-*.ps1` files, [v0.12's planned cases for the Windows host](#v012s-planned-cases-for-the-windows-host)): the arguments, names, files and documents the operator passes, through the stand-in `aws`, `ssh`, `scp` and `go`, **but for W26's two deadline messages, W27's grow step, W28's written bytes and W32's "no `127.0.0.1`"**, which a crate test or the live check shows ([Not shown here](#the-files-of-the-windows-cases-as-written)). **No stand-in can make a Windows host** (D53's reason, for this platform): the image, the first boot, the OpenSSH Server, `agent`'s certificate login, the login shell and the desktop app's session, the token's permissions on the host, and the guard's stop are E0.12-T05-S02's live check |

## Coverage of the operator and the keeper

**RFC 2119 keywords again.** E0.04-T05-S05 (#0092) closes B-51, which found that no check existed
for the push, the operator's commands, `ca`, the ProxyCommand's steps or the installed task. It
wrote the checks that the documented test seam ([operator.md](operator.md#the-test-seam)) lets a
check make from outside, with no AWS, no box and none of Terry's real files, and **this section says
what it did not cover and why.** **Every row's reason starts "Later, not blocking:"**: no build is
held up by the absence of the check, because the behavior is specified in full in the doc named, and
a check for it can be added by a later story without changing a spec.

| Area | Checked by | Not checked |
|---|---|---|
| operator.md: The token push | `conformance/operator/test-unmet-push.ps1` (20 results, through the seam). **From v0.08, #0167's rules** (no push at a start with a current stamp, one `The host is ready.` from a ProxyCommand connection whose push is due, two under `AGENTSPACE_DIAGNOSTIC`) are the cases of the new `conformance/operator/test-unmet-push-nested.ps1` (E0.08-T04-S01, #0182; `test-unmet-push.ps1` itself is unchanged) and unit tests of `agentspace-push` and `agentspace-ssh-proxy` (E0.08-T02-S04, #0176), by [operator.md's table](operator.md#which-checks-show-it) | **Later, not blocking:** what the host does with the content (the host's half, steps 1 to 8 of [What the host does](operator.md#what-the-box-does)) runs only on a host, and the check's stand-in `ssh` is its own reading of that half, so a real box's half is shown only by the live-box check ([Q5](#open-questions)). **Later, not blocking:** `sync`'s forced push needs the build and copy steps, which the seam does not stand in for (operator.md Q30, which is itself later) |
| operator.md: The time zone | The seven legacy names, and eight zones that fail the zone check (`test-unmet-push.ps1`) | **Later, not blocking:** the conversion of a Windows zone ID to an IANA name, because the seam replaces the laptop's zone before it, so a check would need a machine set to each zone; the spec's table is the requirement |
| operator.md: `ca` | `conformance/operator/test-ca.ps1` (10 results) | **Later, not blocking:** the refusal when run elevated (the suite MUST NOT run elevated), a machine with no `ssh-keygen.exe` (the program is found by its fixed path), and the access rules of the CA's folder and key (a check of a loosened key would grant another account access to a private key, which no check does; the one rule a check sets is `test-unmet-failed-create-cleanup.ps1`'s, a deny for the current user on a folder of its throwaway home, lifted in a `finally`) |
| operator.md: `deploy`, `sync` | `deploy` up to its step 5: **`conformance/operator/test-unmet-deploy-passthrough.ps1`** (E0.06-T05-S02, #0140, 4 results): the AWS CLI's output passed through, and the call returning once the CLI exits, with a stand-in that writes to stdout as the real CLI does (architect, 2026-11-20). The suite had no `deploy` case before it, so nothing ran the pass-through through the operator's `main`, and defect #0139, a `deploy` that never returned, reached the laptop. `sync`: none until v0.07. **From v0.07** (E0.07-T04-S02, #0156), `deploy -Host` and `sync -Host` and `-All` have cases through the stand-ins, in `test-unmet-host-deploy.ps1`, `test-unmet-host-deploy-registry.ps1`, `test-unmet-host-bootstrap-sync.ps1` and `test-unmet-host-bootstrap-sync-all.ps1`, and `sync` on a new host is E0.07-T05-S01's live check ([v0.07's rows](#coverage-of-the-operator-and-the-keeper), below). **From v0.08, `sync`'s patch wait** (its calls after the install row in order, a reboot in the middle of the wait, a failed run, a queued start and the 30-minute bound as far as a stand-in shows it) **is `conformance/operator/test-unmet-sync-patch-wait.ps1`** (E0.08-T04-S01, #0182); the install starting the run, #0163 on a real host and #0166's `PATH` are E0.08-T05-S01's live checks ([v0.08's rows](#coverage-of-the-operator-and-the-keeper), below). **Its two 30-minute deadline cases, `sync`'s and a provisioning run's, run only with `-Case deadline` and `-Case deadline-provision`** ([Cases that run only when asked for](#cases-that-run-only-when-asked-for)). **From v0.09, `deploy` by size** (`-InstanceType` for every host, the box's arguments without the file's `InstanceType`, steps 4 and 5's removal and record of the type, and a person's deploy holding `provision.lock`) **is `conformance/operator/test-unmet-host-deploy-size.ps1`** (E0.09-T04-S02, #0206); a real stack changing type is D70's live checks, E0.09-T05-S01, #0208 ([v0.09's rows](#coverage-of-the-operator-and-the-keeper), below) | **Later, not blocking:** `deploy`'s step 6 and `sync` run `go`, `ssh-keygen` and `scp`, and the seam stands in for the AWS CLI, `ssh` and `scp` alone, so a check could not stop `go` and `ssh-keygen` from running. **Covered from v0.07:** `sync`'s calls in order through the `ssh` and `scp` stand-ins, for `sync`, `sync -Host` and `sync -Host swimcoach`, by `test-unmet-host-bootstrap-sync.ps1`. **Later, not blocking:** `sync`'s failure message for each step of that sequence, and `deploy -Quiet` quieting the `sync` it runs (D36). The prototype reads none of the seam variables, so each would be a `test-unmet-` file that fails with `seam not met`, and a check no build could be shown to pass is not written blind |
| operator.md: `down`, `status`, `grow` | **`conformance/operator/test-unmet-commands.ps1`** (E0.06-T04-S02, #0132): each command's calls in order with their arguments, its messages and failures, and `grow`'s failed online grow (D36). **From v0.08, `status -All`'s `Leases` and `Guard` lines are `test-unmet-status-leases.ps1`, and `grow`'s refusal of `-GiB 0` and a negative `<n>` is `test-unmet-grow-zero.ps1`, beside this file's own two cases** (E0.08-T04-S01, #0182; E0.08-T03-S02, PR #125, had rewritten those two to the refusal) | **Later, not blocking:** a real AWS answer's other members and a real `df` table, which a stand-in writes in its own words |
| operator.md: Command line (a missing, unknown or repeated command or parameter, and the help texts) | `-Alias` (`test-alias-refusals.ps1`), and **every usage error, its order and every help block byte for byte** (`conformance/operator/test-unmet-usage-help.ps1`, E0.06-T04-S02, #0132). **From v0.08, `guard`'s help block and `guard` in the command lists are added to the same file** (E0.08-T04-S01, #0182, by [operator.md's table](operator.md#which-checks-show-it)); the top level's, `status`'s, `grow`'s and `sync`'s help texts were already v0.08's text on `main` (E0.08-T03-S02, PR #125). **`guard`'s refusals of `-Host`, `-All`, `-Alias` and `-InstanceType`, and `-GiB` ignored by it, are in `test-unmet-host-commands-line.ps1`**. **From v0.09, the top level's, `deploy`'s and `provision`'s help texts are v0.09's in `test-unmet-usage-help.ps1`, and `test-unmet-host-commands-line.ps1` has five host checks, check 6 removed** (E0.09-T02-S03, #0202, PR #137); `deploy -InstanceType` accepted for the box is `test-unmet-host-deploy-size.ps1`'s (#0206) | **Later, not blocking:** an alias with a line feed in it (the gap above). **Not from outside, by [The harness](#the-harness)'s rule:** the rules for an unset or empty `USERPROFILE`, which the programs' own tests show |
| operator.md: Starting a host and waiting for it | The case of a box that is running and old (`up` does not wait), through the stand-ins in `test-unmet-push.ps1` and `test-unmet-proxy-steps.ps1`; and **the whole step** in `conformance/operator/test-unmet-start-paths.ps1` (E0.06-T04-S02, #0132, 31 results by default and 5 with `-Case deadline`, 34 distinct between the two runs, the deadline's three running only with it: [Cases that run only when asked for](#cases-that-run-only-when-asked-for)): the stopped, stopping, pending and running boxes, the 20-minute rule, any other state, a launch time not of its form, the wait's messages printed once while they do not change, the poll, the patch question's answers (`patched`, `unknown`, an empty and an unexpected answer, a failed or timed-out check), the invocation's own poll and its 20-poll limit, and the 15-minute deadline with its exact message. **From v0.08, `up` on a host launched less than 20 minutes ago ends its wait at a `failed` patch answer** (P24.2), shown by `test-unmet-sync-patch-wait.ps1` (E0.08-T04-S01, #0182) | **Later, not blocking:** the deadline with Session Manager's agent never Online (the file waits its 15 minutes once, with `-Case deadline`, on a box whose patch check never finishes, and a second wait for another phase costs another 15 minutes), the question's own text ([What up waits for](operator.md#what-up-waits-for): no comma, bracket or equals sign, or a form that is not split), which a stand-in cannot tell from another text, and the exact 5-second and 1-second pauses, which the file checks loosely |
| operator.md: The ProxyCommand | The argument refusals, the steps (`test-unmet-proxy-steps.ps1`) and what a caller sees | **Later, not blocking:** the console-mode repair ([Q17](operator.md#open-questions)) needs a Windows console, and the harness gives a program pipes |
| keeper.md: Streams and environment (the holder and its launcher run in the user's logon environment, D35) | `conformance/keeper/test-holder-environment.ps1` | The holder's environment names show neither a sentinel set only for the keeper, nor `AGENTSPACE_STATE_DIR`, nor any `AGENTSPACE_*` name, with `SystemRoot` present as a control, and the holder's `USERPROFILE` is not the keeper's changed one (a yes or no marker, never the value). **Not shown:** the launcher's own environment (only the holder's is seen) and that the keeper itself held the sentinel (set before the start, not observable from outside; the check makes it a precondition) |
| operator.md: The Bot credential (the token push) | `test-unmet-push.ps1` writes its fake credential as `bot.json`, with the hex that PowerShell's `ConvertFrom-SecureString` makes of a dummy token as `token_dpapi_hex` | **Later, not blocking:** making the blob with `CryptProtectData` directly, as [operator.md, The Bot credential](operator.md#the-bot-credential) describes a test's credential, would make the check independent of PowerShell's own DPAPI call. It changes how a fixture is made and shows nothing new |
| keeper.md: The installed task, the launcher, stopping and starting | None. **From v0.08, the installed keeper restarted to load v0.08's build and logging `guard started pid=<pid>` is E0.08-T05-S01's (#0186) live check** ([v0.08's rows](#coverage-of-the-operator-and-the-keeper), below) | **Later, not blocking:** the task is the machine's Task Scheduler entry, which a throwaway home does not isolate, so a check would register a real task in the user's account. The installer's usage errors change nothing on the machine ([docs/keeper.md, The installer](keeper.md#the-installer); D37; B-51), so a check of them would register no task, but none is written yet: no conformance variable names the installer ([Naming the program under test](#naming-the-program-under-test)), and it runs only from the install folder (D37), so such a check needs a fifth variable and an install to point it at. The three installer cases were in `scripts/` as prototype code until E0.06-T06-S01 removed them |

The numbers in "Checked by" are the results of each file, run against the prototype or against a
stand-in of a conforming build, as [The operator and the token push](#the-operator-and-the-token-push)
says.

**Which of these rows v0.06 closes** (architect, 2026-11-19, for v0.06, gap FB-25). Each "Later"
above was later because no build met the seam; v0.06's Rust operator will. **v0.06's stories MUST
write the checks that the seam lets a check make from outside, each in the story that builds what
it checks:** `down`, `status` and `grow` (its failed online grow included); the operator's usage
errors and help texts; the stopped and stopping start paths and the patch question, with a
stand-in `aws` whose answers change from call to call; and the keeper's logon environment (D35).
**These stay later after v0.06, each for the reason its row gives:** `deploy` after its step 5,
and `sync`, until operator.md Q30 stands in for `go` and `ssh-keygen` (`deploy` up to step 5 is
checked by `test-unmet-deploy-passthrough.ps1`, E0.06-T05-S02, architect, 2026-11-20); the box's half of the push; the Windows zone
conversion; `ca`'s elevated refusal and loosened key; the console-mode repair; and the installed
task, its launcher and the installer, which a throwaway home cannot isolate. #0110's points ride
with the same release (roadmap.md).
- **What E0.06-T04-S02 (#0132) closed of those rows**, each with a file under `conformance/operator/`
  that fails against the prototype and that v0.06's Rust operator is checked by:
  - **`down`, `status` and `grow`, `grow`'s failed online grow included:**
    `test-unmet-commands.ps1`.
  - **The operator's usage errors and help texts:** `test-unmet-usage-help.ps1`.
  - **The stopped and stopping start paths, the patch question and the 15-minute deadline, with a
    stand-in `aws` whose answers change from call to call:** `test-unmet-start-paths.ps1`. The
    deadline is waited in full only with `-Case deadline`, because no seam variable shortens it,
    and is neither run nor reported by default, so a default run takes about 2 to 3 minutes and
    exits 0
    ([Cases that run only when asked for](#cases-that-run-only-when-asked-for); [The operator and
    the token push](#the-operator-and-the-token-push)).
  - **Still open of the rows FB-25 names for v0.06:** the keeper's logon environment (D35), which
    is not this story's.
- **The skip reason that FA-20 found is fixed:** `test-interop.ps1` (since retired) said that no `ssh-keygen`
  was found in `System32\OpenSSH` or on `PATH`, the two places it looks.

**v0.07's rows: a host per project** (E0.07-T04-S03, #0157; D53, D55). **RFC 2119 keywords again.**
Every behavior that v0.07 adds to driver.md, operator.md and keeper.md is shown by a conformance
case of T04, against stand-ins, or by a live check; **no v0.07 behavior is left with neither**
(D53, and [architect.md, Breaking an epic into stories](architect.md#breaking-an-epic-into-stories),
step 5). So these rows differ from the ones above: a "Not shown by a case" cell names the live
check that shows it, never "Later".

**D53's live checks, each with the story that makes it:**
- **A first agentspace lease answers `pending`, and becomes `ready` once its host's run ends**,
  with `agentspace-host-agentspace` created, set up and recorded `ready` in `hosts.json`:
  E0.07-T05-S01 (#0159).
- **The lease's alias reaches the new host, and the keeper holds the board there:** E0.07-T05-S01.
- **After Terry's sign-ins (D52), an agent in a desktop-app session on the lease works a card on
  the agentspace board:** E0.07-T06-S01 (#0160), the done-when that waits on the sign-ins, which
  D55 gives a turn of its own.
- **A swimcoach lease created before and after connects to the box as it did**, with its alias file
  byte for byte as v0.06 writes it: E0.07-T05-S01.
- **`lease create`, `get` and `list` print documents that validate against contract v0's schemas
  throughout:** E0.07-T05-S01.
- **The box's stack's change set is empty (D44):** shown live by the template's story, E0.07-T01-S05
  (#0145; [its run record](runs/e0.07-t01-s05.md);
  [operator.md, Which checks show it](operator.md#which-checks-show-it)), and checked again by
  E0.07-T05-S01 (#0159) as its step 5 (the architect, 2026-11-21).

| Area | Shown by a case | Not shown by a case, and the live check that shows it |
|---|---|---|
| driver.md: `no_capacity`, `pending`, the provisioning run's start, a `pending` lease's `get`, `list` and `release`, and a host's lease alias (C1 to C32) | The six lease CLI files of #0155, through `AGENTSPACE_PROVISION_CMD`'s stand-in (C6 and C29 in `test-unmet-pending-create-long.ps1`, C22 in `test-unmet-pending-create-lock.ps1`; [The files that are expected to fail](#the-files-that-are-expected-to-fail)) | A real detached run outliving the lease command that started it, with its own lines written into `provision.log`, each failed step's line holding the program's own error text: E0.07-T05-S01's live check of `provision` making a real host. The lease becoming `ready`: D53's check of a first agentspace lease |
| driver.md: place_pending, and a run's records | `test-unmet-host-provision-place.ps1`, with a seeded lease state file: a failure costing one lease while the others are placed, a killed placement's leftovers removed first, a lease released meanwhile never placed, a missing ProxyCommand program leaving every lease `pending`, and the ready-host rule. That `place_pending` takes the lock once per lease is the driver crate's own test, `tests\pending_place_pending.rs` ([operator.md, Which checks show it](operator.md#which-checks-show-it); architect, 2026-11-21) | A real run placing a real lease: D53's check of a first agentspace lease |
| operator.md: the command line, `-Host` and `-All`, the host registry, signing, the operator's folder and its sweep | `test-unmet-host-commands-line.ps1`, `test-unmet-host-commands.ps1`, `test-unmet-host-commands-all.ps1`, `test-unmet-host-commands-up.ps1`, `test-unmet-host-deploy.ps1` (the registry's write, with `test-unmet-host-deploy-registry.ps1`) and `test-unmet-host-deploy-folders.ps1` (the operator's folder and its sweep) | Every command with `-Host` started from Git Bash (#0027, carried by D55): E0.07-T05-S01's live check. The laptop's AWS sign-in needing no new permission (D44): E0.07-T05-S01's live check, by its run with today's sign-in |
| operator.md: `deploy -Host`, its arguments, the stack's status, `stack-parameters.json` and `-InstanceType` | `test-unmet-host-deploy.ps1` and `test-unmet-host-deploy-registry.ps1`, through the stand-in `aws` | `deploy -Host` creating a stack, and the host coming up from it: E0.07-T05-S01's live check. The box's stack's change set: D53's check, shown by E0.07-T01-S05 (#0145) and checked again by E0.07-T05-S01 (#0159) as its step 5 |
| operator.md: `provision`, its steps, records, log lines and locks | `test-unmet-host-provision.ps1` (the steps, records, log and ready-host rule), `test-unmet-host-provision-failures.ps1` (each step failing), `test-unmet-host-provision-start.ps1` (the first steps, the locks and steps 3 and 8 on the registry), `test-unmet-host-provision-place.ps1` (step 9), `test-unmet-host-provision-zone.ps1` (step 4.4's refusal of the leases when no zone offers their type, from v1.11) and `test-setup-note.ps1` (the note a run leaves of why it failed, from v1.14), run as `provision -Host <project>` with the seam set | `provision` making a real host: E0.07-T05-S01's live check |
| operator.md: `bootstrap` | `test-unmet-host-bootstrap-sync.ps1`: its ssh's arguments, the script's bytes on its stdin, and its failure message | `bootstrap` installing the toolchain, and a second run changing nothing that matters: E0.07-T05-S01's live check |
| operator.md: `sync -Host` and `sync -All` | `test-unmet-host-bootstrap-sync.ps1`: the host's alias in every ssh and scp, and the calls in order for `sync`, `sync -Host` and `sync -Host swimcoach`; `test-unmet-host-bootstrap-sync-all.ps1`: `sync -All`'s `system\` and one build, its `Host` lines, a skipped host, the closing count and its exit code | `sync` on a new host, its copies, the install and the CA it trusts, and `sync -All`'s copies to real hosts: E0.07-T05-S01's live check. `go` and `ssh-keygen` have no seam ([operator.md Q30](operator.md#open-questions)) |
| operator.md: the operator's alias file and certificate | `test-unmet-host-alias-file.ps1`: the alias file's bytes, the `Include` line, a foreign file refused, a lease's `create` and `release` leaving it, and that the operator never writes agentspace's known-hosts file; `test-unmet-host-alias-no-proxy-program.ps1`: the refusal without `agentspace-ssh-proxy.exe` beside the operator; `test-unmet-host-alias-certificate.ps1`: the certificate's fields against a throwaway CA | A new host accepting the operator's certificate, and its key accepted on first use into agentspace's known-hosts file: E0.07-T05-S01's live check |
| operator.md: the ProxyCommand's host, and the push stamp per host | `test-unmet-host-proxy-lookup.ps1`: the three lookups and their failures; `test-unmet-host-proxy-instance-id.ps1`: the `instance_id` write; `test-unmet-host-proxy-stamp.ps1`: the stamp per host with the box's where it was | A lease alias reaching the new host: D53's check of the lease's alias. A swimcoach lease connecting to the box as before: D53's check of a swimcoach lease |
| lease-api.md: the documents of `create`, `get` and `list` | The lease CLI's cases that read a document validate it against contract v0's schemas, C5's `pending` and #0155's `no_capacity` among them. **From v0.10 they validate against contract v1's, which `schemas/` holds, and `test-v1-compatible.ps1` shows v0's still accept what a command line with no `--plan` prints** ([v0.10's rows](#coverage-of-the-operator-and-the-keeper), below) | The same on Terry's real setup, throughout the live run: D53's check of the documents |
| keeper.md: a host per project (H1 to H18), each host's holder log and the registry's read failures | `test-unmet-hosts-pass.ps1` and `test-unmet-hosts-watch.ps1`, and the existing keeper files in their registry mode for H1 ([A host per project: the keeper's v0.07 cases](#a-host-per-project-the-keepers-v007-cases)) | The keeper holding the board on agentspace's own host: D53's check of the lease's alias, which includes it |
| state.md: the host registry's and the project list's schemas | `test-state-schemas.ps1`, and every case that seeds or reads the two files | Nothing: no behavior of the two files needs a real host |
| A desktop-app agent working a card on agentspace's host | No case: it needs Terry's sign-ins (D52) | D53's check of an agent working a card: E0.07-T06-S01 (#0160) |

**v0.08's rows: host lifecycle and the cost guard** (E0.08-T04-S04, #0185; D62, D63). **RFC 2119
keywords again.** Every behavior that v0.08 adds to operator.md, keeper.md, state.md, driver.md and
`box/system`, or changes on them, is shown by a conformance case of T04, by a test of a crate or of
`box/tests`, or by a live check; **no v0.08 behavior is left with neither, but for the gaps named in the rows for the idle check
and for #0166 below** (D62, and
[architect.md, Breaking an epic into stories](architect.md#breaking-an-epic-into-stories), step 5).
A "Not shown by a case" cell therefore names the live check that shows it, never "Later", and a
part that no test and no live check shows is named as a gap, with its reason. **No
stand-in can show a host stopping, a real Run Command or a real session, and the suite has no fake
clock**, so the grace's timing is a live check ([operator.md, Which checks show
it](operator.md#which-checks-show-it)). **The results of T04's new files are in their pull requests** (#126 for E0.08-T04-S01's files, #127
for S02's and #128 for S03's); **the record of this turn's whole-suite run,
[docs/runs/e0.08-t04-s04.md](runs/e0.08-t04-s04.md), covers the conformance files on `main` at
`6e2fcbd`, the deadline case, the crates and the box tests**, and the table below gives no result.

**D62's live checks, each with the story that makes it** (D63's turns; each runs on the box and on
agentspace's host unless it says one):
- **E0.08-T05-S01 (#0186), the install and the host-side checks:**
  - **The alarm** deployed and read back, with the box's stack's change set holding only the alarm's
    modification.
  - **`sync` on both hosts:** the install starting this boot's patch run on agentspace's host with
    this boot's marker removed by hand, and `sync` going on with no 15-minute wait (#0163); a
    `systemctl kill` of a run under way, the patch check answering `failed`, and the next `sync`
    starting the run again (P24); the install starting nothing when the marker exists; and
    `ssh <alias> 'command -v rustc cargo codex claude gh'` finding every tool (#0166).
  - **The laptop away** (agentspace's host only): the keeper stopped, a CPU-busy process left on the
    host, and the host powering itself off past its horizon plus the grace.
  - **The installed keeper** restarted to load the build, logging `guard started pid=<pid>`; the
    horizon file as a real guard run writes it; and the laptop's AWS sign-in needing no new
    permission for the guard.
- **E0.08-T06-S01 (#0187), the box:** a release followed by the host `stopped` within D56's bound,
  measured from `released_at`; an expiry, the same bound from `expires_at`; a quiet held lease
  keeping its host past the grace; and a new lease's first connection starting the stopped host,
  the time to a prompt recorded.
- **E0.08-T06-S02 (#0188), agentspace's host:** the same four checks, and also an unexplained host
  (a host started with `up -Host agentspace` and no lease, reported by `guard.log` and by
  `status -All`, then stopped within the bound) and #0064 (a desktop-app session left open on a
  lease, the lease released, no ssh client of that alias left on the laptop and no session of that
  lease on the host 2 minutes later), with Terry's desktop-app session.

| Area | Shown by a case | Not shown by a case, and the live check that shows it |
|---|---|---|
| operator.md: `guard`, which hosts a live lease explains, the stop, the unexplained line, `provision.lock`, the horizon it sends, `guard.lock`, the failures and every `guard.log` line (D56, D57) | `conformance/operator/test-unmet-guard.ps1`, with `host-guard-common.ps1`, through the AWS stand-in (E0.08-T04-S01, #0182) | A host `stopped` within D56's bound, a quiet held lease keeping its host, a new lease starting the stopped host: E0.08-T06-S01 and E0.08-T06-S02. An unexplained host reported and stopped: E0.08-T06-S02. The horizon file as a real guard run writes it, its comment in Session Manager's history, and the real AWS CLI accepting the `describe-instances` filter and the send's parameters: E0.08-T05-S01. A send to a host whose Session Manager agent is not yet online failing, and the next run's reaching it: recorded where it is seen, not required (D62) |
| state.md: live leases, a lease's end and the horizon, as the guard and `status -All` read them | Every guard and `status` case seeds the lease state file, and `agentspace-state`'s own tests (E0.08-T02-S01, #0173) | Nothing: the functions read a file |
| operator.md: `status -All`'s `Leases` and `Guard` lines (D60) | `conformance/operator/test-unmet-status-leases.ps1`; the 12-hour form at every hour is a crate test (E0.08-T03-S02), since a case cannot choose the hour of its run | `Leases    <n> live` matching the leases held before and after each lifecycle step: E0.08-T06-S01 and E0.08-T06-S02. The `Guard` line for an unexplained host: E0.08-T06-S02 |
| operator.md: `status` of an instance that is going away, `Disk      -` and no failure (#0278) | `conformance/operator/test-unmet-status-going-away.ps1`; the read itself is the operator crate's test, `status_of_an_instance_going_away_with_no_root_volume_prints_disk_as_a_dash` | A real terminate's answer: none planned, since EC2's answer during a terminate is what #0278 recorded |
| operator.md: `status -All`'s three calls a region, matched by ID, and what each failure costs (D191 I1 to I3) | `conformance/operator/test-status-all-regions.ps1`; the reads and each failure are also the box and operator crates' tests | A real region's answers: the keeper's live check |
| operator.md: `grow`'s refusal of `-GiB 0` and a negative `<n>` (D61, #0164) | `conformance/operator/test-unmet-grow-zero.ps1`, beside `test-unmet-commands.ps1`'s two cases; the refusal with `USERPROFILE` unset is the operator crate's test, `grows_gib_refusal_is_a_usage_error_that_needs_neither` | Nothing: the refusal reaches no host |
| operator.md: `sync`'s patch wait, and `up` not waiting on a failed patch run (D61: #0163; P13, P21, P24) | `conformance/operator/test-unmet-sync-patch-wait.ps1`; the patch check's command text by its builder's own test under bash with a stand-in `systemctl` first on `PATH` (E0.08-T03-S05, #0181) | The install starting the run, #0163 with no 15-minute wait, a `failed` unit with a start queued, the install starting nothing when the marker exists, and a patch reboot if the run asks for one: E0.08-T05-S01 |
| operator.md: #0166, the tool folders on every session's `PATH` | **`box/tests/test_agentspace_install.py`** (E0.12-T02-S03, #0252), through `install.sh`'s two seam variables ([The idle check's test](#the-idle-checks-test)): the edit's edges, which operator.md leaves to such a test where there is one. It is `box/system`'s install, so no conformance case. **Until then the edges were a gap**, since E0.08-T01-S05's test covered the idle check alone, **carded as #0193** (Backlog; the architect, 2026-11-22, for v0.08-T04) | The `/etc/environment` `PATH` lines as operator.md gives them with its other lines kept, the `Installed:` line's `(added)` at the first `sync` and `(already there)` at the second, and `command -v` finding every tool on both hosts: E0.08-T05-S01 |
| box/system: the idle check, D11's rule and D57's horizon | `box/tests/test_agentspace_idle.py`, through its three seams ([The idle check's test](#the-idle-checks-test)): a horizon that is missing, empty, a folder or not digits, D11's rule alone; the power-off past the horizon plus the grace with its exact line; a session or a patch run holding the host up; the grace read from the settings file, and an invalid one replaced by 15 with a warning; `date` unable to format giving `@<h>`; D11's lines and limits. **From E0.12-T02-S03 (#0252)**, #0192's four parts (`HorizonParsing`, `HorizonBoundary` and `DefaultGrace`) and D78's rule for a Session Manager worker (`SessionManagerWorker`) | The check with no seam set, the laptop away: E0.08-T05-S01. **Four parts of operator.md's idle-check row were gaps until E0.12-T02-S03**, each because no method of E0.08-T01-S05's test covered it and no live check did: a horizon holding a CR; a horizon of 16 digits; D11's rule one second before the horizon plus the grace; and `HORIZON_GRACE_MINUTES` not set giving 15 (#0192). They are cases now (the second cell) |
| The alarm's 24 hours (D58) | The template's story, E0.08-T01-S04 (#0171), read live before its merge | Deployed and read back: E0.08-T05-S01 |
| keeper.md: the keeper's start of the guard | `conformance/keeper/test-unmet-keeper-guard.ps1`, against a stand-in guard; three of the keeper's `<why>` texts are the keeper crate's own tests | The installed keeper starting the real guard: E0.08-T05-S01 |
| keeper.md: the idle backstop, the proof-of-life check (D153 F10, F11, F13; D156 T10, T11; D171 G2, G5; D172 K8; D191 I4, I5; D206 W3) | `conformance/keeper/test-unmet-keeper-idle.ps1`, against stand-ins for the operator, the lease CLI and ssh; the bounds, the kill of a program's tree, a `.cmd` through `cmd.exe`, the throttling of each program, the hour's exact edge and the panic's catch are the keeper crate's own tests ([Its programs](keeper.md#its-programs)) | The installed keeper's first `alive acted` line for a host left unused for an hour, and a host kept by a session's work on it, which are live; so is the Windows host's read, run on a real host |
| keeper.md: a hold-off line's refusal reason (D191 F7) | `conformance/keeper/test-unmet-holder-refused.ps1`, against a stand-in ssh; one run of `scripts/live/real-ssh-refusal.ps1` shows that real ssh prints the words | A host that really refuses the installed keeper's holder |
| driver.md, lease-api.md, state.md: `release` ending the lease's own connections and `release.log` (D59, #0064) | `conformance/lease-cli/test-unmet-release-ends-connections.ps1` (E0.08-T04-S02, #0183), R1 to R15 with stand-in clients, R15's second client only when it was created at or before the release's own `last-look` (D172 K11, #0472; D175 K15, #0477); the second walk, the further walks of D59 as changed for v0.10-T03, and what no stand-in shows are the crates' own tests (E0.08-T03-S04, #0180; E0.10-T03-S02, #0196; `agentspace-connections`) | The desktop app's own connections, and the host's end of an ended connection: E0.08-T06-S02 |
| operator.md: #0167, the push at a start and the nested `The host is ready.` | `conformance/operator/test-unmet-push-nested.ps1` (E0.08-T04-S01, #0182) and the unit tests of `agentspace-push` and `agentspace-ssh-proxy` (E0.08-T02-S04, #0176) | Nothing: a stand-in `ssh` runs the ProxyCommand nested |
| operator.md: `provision`'s step 10 line | A crate test of `agentspace-sync` (E0.08-T03-S05) and `test-unmet-host-provision.ps1`'s expected line, changed by that story, E0.08-T03-S05 (PR #123), and not by E0.08-T04-S01 | Nothing: the line is text |

**v0.09's rows: size classes** (E0.09-T04-S03, #0207; D70, D71). **RFC 2119 keywords again.** Every
behavior that v0.09 adds to lease-api.md, driver.md, state.md and operator.md, or changes on them,
is shown by a conformance case of T04 against stand-ins, by a test of a crate, or by one of D70's
live checks; **no v0.09 behavior is left with none of the three** (D70's last bullet, and
[architect.md, Breaking an epic into stories](architect.md#breaking-an-epic-into-stories), step 5).
A "Not shown by a case" cell therefore names the live check or the crate test that shows it, never
"Later". **No stand-in can show a host's type change** (D70; [driver.md, Conformance cases for
v0.09](driver.md#conformance-cases-for-v009), and [operator.md, Which checks show
it](operator.md#which-checks-show-it)): a stand-in run makes no host, and a stand-in `aws` shows
only the arguments the operator passes and the answers it reads. **The results of T04's new files
are in their pull requests; the record of this turn's whole-suite run,
[docs/runs/e0.09-t04-s03.md](runs/e0.09-t04-s03.md), covers the suite and the crates on `main`,
and cites v0.08's run of the box tests for the unchanged `box/`**, and the table below gives no
result. **v0.07's `deploy -Host` row above is superseded
in part**, as operator.md's v0.09 rows say of its own: `deploy -InstanceType` is accepted for the
box, and the box's `deploy` no longer passes the file's `InstanceType`.

**D70's live checks, all on agentspace's host but the last, are E0.09-T05-S01's (#0208):**
- **Bigger:** with the host stopped and no live lease, `create --size l` answers `pending`, becomes
  `ready`, and `nproc` over its alias prints 8; the run's `deploy done type=m9g.2xlarge`, the
  stack's `InstanceType` and the record's `instance_type` both `m9g.2xlarge`, and the real AWS
  CLI's `describe-stacks` answer giving `Parameters` in the form read. The lease document names
  only the size (D1).
- **Met at once:** with that lease live, `create --size m` answers `ready`, on the same host.
- **Refused:** with that lease live, `create --size xl` answers `unsatisfiable` with `no_capacity`
  and D66's message; no run starts, and the host's type, record and state are unchanged.
- **Smaller:** once every lease is released, `create` with the default size answers `pending`, and
  the host comes back as `m`, four vCPUs, recorded so.
- **Unsupported:** `create --size xxl` answers `unsatisfiable` with `unsupported_size`, makes no AWS
  call and starts no run, with `provision.log` showing no new line.
- **The first lease after the install:** the host's record gains `instance_type` by its run (D67).
- **The guard:** `guard.log` and `status -All` show no stop of the host during a resize, while the
  run holds `provision.lock`, and the host is `stopped` within D56's bound after the last release.
- **The laptop's AWS sign-in needing no new permission for a resize**, by its run with today's
  sign-in.
- **The box is not resized live** (D70): its first lease after the install records its type at
  `m`, which changes nothing on it, shown by its registry record and `status -Host swimcoach`.

| Area | Shown by a case | Not shown by a case, and the live check or test that shows it |
|---|---|---|
| lease-api.md and driver.md: the four sizes and `unsupported_size` (D65) | `test-unmet-sizes-place.ps1`'s Z1 and Z2 (#0205); the sweep's `xxl` in the earlier files (E0.09-T01-S03, #0199, PR #133) | `SIZES` and `instance_type_for` over their whole domain: `agentspace-driver-ec2`'s tests, E0.09-T02-S02 (#0201). A real host at each size: D70's "Bigger" and "Smaller" at `l` and `m` only, by Q11's 4 instance hours at `l` or smaller; `s` and `xl` are never made live, and their types are the map's crate tests |
| driver.md: place on a `ready` host by its type and the project's leases (D66 and its change; rows 1 to 6) | `test-unmet-sizes-place.ps1` (Z3, Z4, Z6, Z7, Z11, Z13) and `test-unmet-sizes-pending.ps1` (Z5, Z8 to Z10, Z14), through `AGENTSPACE_PROVISION_CMD`'s stand-in (#0205) | `meets` over its domain, place's decision row by row over stand-in files, and its `internal` answer for a lease state file lost under its hold: `agentspace-driver-ec2`'s tests, E0.09-T02-S02 (#0201) and E0.09-T03-S01 (#0203). A real lease met at once, and one refused while another holds the host: D70's "Met at once" and "Refused" |
| driver.md, state.md: the box, and the type a missing `hosts.json` implies and never writes (pins P2c, P31) | `test-unmet-sizes-pending.ps1`'s Z12, Z15 and Z16 (#0205) | The box's first lease recording its type at `m` with no change to it: D70's "The box is not resized live" |
| state.md: the host registry's `instance_type` and its schema | `test-state-schemas.ps1`, over E0.09-T01-S02's samples (#0198, PR #135), and every case that seeds or reads a typed record | `agentspace-hosts`' own tests, E0.09-T02-S01 (#0200). The first lease after the install writing it on a real host: D70's "The first lease after the install" |
| operator.md: `deploy` by size: `-InstanceType` for every host, the box's arguments, steps 4 and 5, a failure after a successful deploy, `provision.lock` held for its life (D67 and its changes) | `test-unmet-host-deploy-size.ps1` (#0206); `test-unmet-usage-help.ps1` and `test-unmet-host-commands-line.ps1`, at v0.09's text since E0.09-T02-S03 (#0202) | The parse in process: the operator crate's tests, E0.09-T02-S03 (#0202). CloudFormation changing the type, and the real `describe-stacks` answer's form: D70's "Bigger". A plain `deploy` of the box not changing its type is shown by the case alone, since no plain `deploy` of the box is run for v0.09 (D70) |
| operator.md: `provision` by size: its type from the lease state file, its locks (pin P26), its failures, its log lines and step 9's lines (D68 and its changes) | `test-unmet-host-provision-size.ps1`, and the typed seed in `test-unmet-host-provision-failures.ps1` (#0206) | `resize_target` over its domain: `agentspace-driver-ec2`'s tests, E0.09-T02-S02 (#0201); the run's use of it, and pin P26's order against a `create` at the same time: `agentspace-sync`'s tests, E0.09-T03-S02 (#0204). A real resize up and down: D70's "Bigger" and "Smaller" |
| driver.md: `place_pending` placing only the leases the host meets, and answering or leaving the rest (pin P1) | `test-unmet-host-provision-size.ps1`'s step 9 lines (#0206), by the log alone | Its answers, step 3.4 and its two passes: `agentspace-driver-ec2`'s tests, E0.09-T03-S01 (#0203). A lease placed by a real resizing run: D70's "Bigger" |
| operator.md, driver.md: the guard and the idle check meeting a resize (D68) | `test-unmet-guard.ps1`'s held-`provision.lock` and `pending`-lease cases, unchanged since v0.08 (E0.08-T04-S01, #0182) | No stop during a real resize, and the stop after the last release: D70's "The guard" |
| state.md: live leases as place and provision's deploy step read them (D66) | Z6, Z7 and Z13 (#0205), and `test-unmet-host-provision-size.ps1`'s expired and `released` records (#0206) | Nothing more: the functions read a file, as v0.08's row for the guard says |

**v0.10's rows: plans, contract v1 and a run's success** (E0.10-T04-S03, #0223; D80). **RFC 2119
keywords again.** Every behavior that v0.10 adds to lease-api.md, driver.md, state.md and operator.md, or
changes on them, is shown by a conformance case of T04 against stand-ins, by a test of a crate, or by
one of D80's live checks; **no v0.10 behavior is left with none of the three**, but for the gaps the
[gaps table](#the-gaps) names (D80's last bullet, and [architect.md, Breaking an epic into
stories](architect.md#breaking-an-epic-into-stories), step 5). A "Not shown by a case" cell therefore
names the live check or the crate test that shows it, never "Later".
- **Every "None" this page's coverage tables hold was read for what v0.10 changes.** The one cell that
  says `None` is the keeper's installed task, launcher and installer row, which no v0.10 story touches. **The
  cells that name contract v0 are v0.07's**, the live-check bullet and the row for "the documents of
  `create`, `get` and `list`" above: v1 supersedes them in part, as this release's rows say, and
  the first cell of the table below is their successor. **Each v0.10 behavior below has a case or one of D80's
  live checks**, and **the gaps table names the four parts that no case shows whole**: row 6 with a
  seeded `last_success_at` and the stored record of a plan lease (each a crate test's), a lease created
  after placing's last re-read (pin P31, shown by nothing), and the per-agent footprint (shown at today's
  figure only).
- **No stand-in can show the real programs answering**, so D80's live check shows the build once it is
  installed. **The results of T04's new files are in their pull requests; the record of this turn's
  whole-suite run, [docs/runs/e0.10-t04-s03.md](runs/e0.10-t04-s03.md), covers the suite, the crates and
  the box's tests on `main`**, and the table below gives no result.

**D80's live check, E0.10-T05 (#0224), on Terry's laptop after the install, starts no instance**
(Q16: Terry declined a plan lease on agentspace's host, "No to both"; no instance hours are asked for).
It uses a project that is not on the project list, which D54 answers `unsatisfiable` with `no_capacity`
before any AWS call, so each lease it makes is `unsatisfiable`, nothing is issued and none needs a release.
**From v1.13 such a check needs a listed project**, since an unlisted one is refused with `unknown_project`.
- **Two plans of different peaks** give different `size`s, each with its own `sized_for`.
- **A plan too large for `xl`** answers `plan_too_large`.
- **A `create --size m` for the same project** prints a document that validates against v0's schema.
- **D77 needs no live check**: the lease CLI's suite shows it with a stand-in provision program, as the
  5-minute rule is shown, and needs no instance.

| Area | Shown by a case | Not shown by a case, and the live check or test that shows it |
|---|---|---|
| lease-api.md: `create --plan` picks the smallest size that holds the plan's busiest turn, with the peak counted from `after` (D73 to D75) | `test-plan-sizes.ps1` (E0.10-T04-S01, #0221): the edges of each size, ties, turns not summed, the peak as the width of the graph, model and effort changing nothing | The parse and the sizing over their whole domain: `agentspace-plan`'s own tests (`tests/sizes.rs`, `widths.rs`, `bounds.rs`, `width_oracle.rs`) and `agentspace-cli`'s (`tests/lease_plan.rs`). The installed programs: D80's "two plans of different peaks give different sizes" |
| lease-api.md: `sized_for` in every state and every command that prints a lease (D75) | `test-plan-sized-for.ps1` (#0221) | The member's form and its record: `agentspace-state`'s `tests/sized_for_document.rs`. The installed programs: D80's "each with its own `sized_for`" |
| lease-api.md: `plan_too_large`, `--plan` with `--size`, the refusals of a plan and the order the values are checked in (D74, D75, D81) | `test-plan-errors.ps1` (#0221); `test-usage-errors.ps1` and `test-values.ps1` still show the five `field` cases of v0 and the order of v0's values, and their comments say six and name `plan` | The plan's bounds and refusals in process: `agentspace-plan`'s `tests/refusals.rs` and `tests/bytes.rs`. The installed programs: D80's "a plan too large for `xl` answers `plan_too_large`" |
| lease-api.md: contract v1 keeping v0 for a command line with no `--plan`, and v0's schemas kept (D76) | `test-v1-compatible.ps1` (#0221), and `test-schemas.ps1` over `schemas/` and `schemas/v0/` (E0.10-T01-S02, #0212) | The installed programs: D80's "a `create --size m` prints a document that validates against v0's schema". **A client outside the repository** that reads a plan lease: none exists (D76), and no check shows it |
| lease-api.md: `create`'s v1 help | `test-help.ps1`, which reads lease-api.md at run time; its eight `create` cases failed against the installed v0.09 programs, and pass against `main`'s build | The installed programs: 30 of 30 after v0.10's install, E0.10-T05 (#0224; [runs/e0.10-t05-s01.md](runs/e0.10-t05-s01.md)) |
| state.md: What a plan lease adds, the stored `sized_for` and `plan`, `driver` required with them and the `plan_too_large` record | `test-state-schemas.ps1`: the lease state file's samples and their invalid ones, and the plan schema's `$defs` held word for word | **No lease CLI case reads the stored record**: `agentspace-state`'s `tests/plan_record.rs` and `agentspace-cli`'s `tests/lease_plan.rs` show what `create` writes ([The gaps](#the-gaps)). A program built before v0.10 refusing such a file: the install's rule that v0.10's programs are installed together (state.md, pin P27), E0.10-T05 |
| driver.md and state.md: a run is due at once after a run that succeeded, and the 5 minutes for retries (D77; Y1 to Y5) | `test-unmet-pending-due-after-success.ps1` (#0221), for a `get` and a `create --size l` | Step 2 over its whole domain, row 6 with a seeded `last_success_at` included: `agentspace-driver-ec2`'s `tests/due_after_success.rs` (#0216). **A lease created after placing's last re-read and before the run exits** (pin P31): not shown ([The gaps](#the-gaps)) |
| state.md: the host registry's `last_success_at` and its schema (D77) | `test-state-schemas.ps1`'s samples of it and its invalid ones, and every case that seeds it | `agentspace-hosts`' `tests/last_success.rs`. A program built before v0.10 refusing a registry that holds it: the install's, E0.10-T05 |
| operator.md: `provision` removing `last_success_at` at step 3, writing it at step 9's end, writing none for a run that did not succeed, a failed write and the lock the write takes (D77; pins P22 to P24) | `test-unmet-host-provision-success.ps1` (E0.10-T04-S02, #0222), rows 1 to 6 of v0.10's table | `agentspace-sync`'s `tests/provision_success.rs` for the run's own logic. **A real run writing it on a real host** needs no live check by D80, which starts no instance: a stand-in `aws` shows the calls and the answers, and the write is the operator's |
| operator.md: a program variable that names something that cannot be run, never falling back to the default (the test seam; #0227) | `test-unmet-seam-cannot-run.ps1` (#0222) | Nothing: the seam is the operator's alone |

**v0.11's rows: board plans, turns, budgets, contract v2 and the ProxyCommand's refusal** (E0.11-T04-S03,
#0241; D88). **RFC 2119 keywords again.** Every behavior that v0.11 adds to lease-api.md, state.md and
operator.md, or changes on them, is shown by a conformance case of T04 against stand-ins, by a test of a
crate, or by D88's live check; **no v0.11 behavior is left with none of the three**, but for what [the gaps
table](#the-gaps) names (D88's last bullet, and [architect.md, Breaking an epic into
stories](architect.md#breaking-an-epic-into-stories), step 5). A "Not shown by a case" cell therefore names the
live check or the crate test that shows it, never "Later".
- **Every "None" this page's coverage tables hold was read for what v0.11 changes** (#0241). **The one
  coverage cell that says `None` is the keeper's installed task, launcher and installer row**, which no v0.11
  story touches. **The `None` cells of [The summary](#the-summary) are the prototype's real folders**, history
  and not coverage. **The cells that say a case reaches nothing, and that v0.11 changes, are named in [the gaps
  table](#the-gaps) and in the rows below**: a board lease's stored record, the TTL's factor, the rows of the
  board read that no stand-in answer reaches, and the captured output a failure's reason quotes.
- **No stand-in can show the real board answering as the stand-in does**, and no case runs the installed
  programs, so D88's live check shows both once the build is installed. **The results of T04's new files are in
  their pull requests; the record of this turn's whole-suite run,
  [docs/runs/e0.11-t04-s03.md](runs/e0.11-t04-s03.md), covers the suite, the crates and the box's tests on
  `main`**, and the table below gives no result.

**D88's live check, E0.11-T05 (#0242), on Terry's laptop after the install, starts no instance** (D88: no
instance hours are asked for, and nothing costs money):
- **It reads #0052, v0.11's own epic, with one GET as Bot and writes nothing to the board** (Terry, 2026-11-25,
  Q18: the architect's recommendation, (a)). The plan block in #0052's description was written at layout (D83).
- **Its lease is for a project that is not on the project list**, which D54 answers `unsatisfiable` with
  `no_capacity` before any AWS call, so nothing is issued and none needs a release (D80). **From v1.13 such a
  check needs a listed project**, since an unlisted one is refused with `unknown_project`.
- **It shows the size, `sized_for` and TTL that the same plan given from a file gives** (D88).
- **It changes nothing on the laptop beyond the install**: Terry's ssh config, keeper task and `PATH` are as
  they were (D88).

| Area | Shown by a case | Not shown by a case, and the live check or test that shows it |
|---|---|---|
| lease-api.md: `create --board <id> --epic <ticket>` reads the epic's plan from the card and makes the lease a `--plan` lease with that plan would be (D83, D86) | `test-board-plan.ps1` (#0239), its item 6: a board lease and the same plan through `--plan` give the same size, `sized_for` and TTL, for the busiest turn and for `--turn`; `test-plan-turn-ttl.ps1`'s second half, the same cases from an epic's block | The block's parse and the read over their whole domain: `agentspace-board`'s `tests/block.rs` and `tests/read_epic.rs`, and `agentspace-cli`'s `tests/lease_board.rs`. **The real board answering as the stand-in does**, and the installed programs: D88's live check, E0.11-T05 (#0242) |
| lease-api.md: The board read only reads (D86), and sends the token to the board alone | `test-board-plan.ps1`'s items 3 and 4: no log line of any case holds a method but `GET`, with a control that shows the check can see one, and the token reached the stand-in (`auth=ok`) and appears in no output, no error, no file of the home but the fixture and `bot.json`'s blob, and no command line | That the real board is read once and written nothing: D88's live check makes one GET as Bot |
| lease-api.md: Each refusal of the board read, with its error code, `field` and message (the outcome table, D86) | `test-board-plan.ps1`'s item 1 and 2: every row a stand-in's answer or a credential can bring about, with the requests it makes (one GET for a good epic, two for an unknown board or ticket, one for a bare 404, none for a refusal made before the read) | **The four rows no stand-in answer reaches, each a crate test** (the architect, 2026-11-26, for v0.11-T04, pins P10 and P11), listed in [the gaps table](#the-gaps): `localappdata_unset_empty_or_only_whitespace_is_an_internal_error_and_reads_no_board` (`agentspace-cli`'s `tests/lease_board.rs`), and in `agentspace-board`'s `tests/read_epic.rs` `a_200_that_is_not_the_shape_could_not_be_read`, `a_connection_closed_with_no_answer_does_not_answer` and `an_answer_that_stops_short_does_not_answer`, and `slow_a_board_that_never_answers_is_given_up_on_after_30_seconds` (the case of a board that hangs shows only that the run ends within 60 seconds with `internal`) |
| lease-api.md: The plan block, and a plan nested too deep (D83; the architect, 2026-11-25, for v0.11-T04, pin P5) | `test-board-plan.ps1`: no block, two, a malformed fence, a block never closed and a document `agentspace-plan` refuses, each as `invalid_value` for `epic`; a plan nested 64 levels is check 6 and one nested 100,000 levels is check 4, from a board and from `--plan`, within a bound of time and recording no lease | The block's fence and parse over their whole domain: `agentspace-board`'s `tests/block.rs`. **Nesting from 65 to 999 levels is the build's own** (lease-api.md), and no case asserts it |
| lease-api.md: `create --turn` sizes the lease for the turn it names, `sized_for.turn`, and the second `plan_too_large` message (D84) | `test-plan-turn-ttl.ps1`; `test-plan-sized-for.ps1` and `test-plan-errors.ps1` still show v1's `sized_for` and `plan_too_large` | The turn cut and the sizing over their whole domain: `agentspace-plan`'s `tests/turn_budget.rs` and `agentspace-cli`'s `tests/lease_plan.rs`; the member's record: `agentspace-state`'s `tests/sized_for_document.rs`. The installed programs: D88's live check |
| lease-api.md: `budget_minutes` and the TTL a plan gives from its turn's budget (D85) | `test-plan-turn-ttl.ps1`: each TTL rule, the budget refusals from a file and from a board, and a lease's TTL as `expires_at` minus `created_at` of its own document | `agentspace-plan`'s `tests/turn_budget.rs`. The factor is not part of the contract ([the gaps table](#the-gaps)). The installed programs: D88's live check ("the same plan gives from a file") |
| lease-api.md: contract v2 keeps v1 and v0 for a command line that gives none of the new inputs, and the new `field` values (D87) | `test-v2-compatible.ps1` and `test-v1-compatible.ps1` (its fifth control), and `test-schemas.ps1` over `schemas/`, `schemas/v1/` and `schemas/v0/` (E0.11-T01-S02, PR #163); the thirteen usage cases that carry `field` are `test-plan-turn-ttl.ps1`'s, with `test-board-plan.ps1`'s item 7 beside them, and `test-usage-errors.ps1` and `test-values.ps1` are unchanged | **A client outside the repository** that reads a v2 error: none exists (D87), and no check shows it. The installed programs: D88's live check |
| lease-api.md: `create`'s v2 help | `test-help.ps1`, which reads lease-api.md at run time | The installed programs: D88's live check, with E0.11-T05's install |
| state.md: What a plan lease adds, a board lease's `plan_source` and the plan as read (D86) | `test-state-schemas.ps1`: the lease state file's `plan_source` sample and its invalid ones | **No lease CLI case reads the stored record** ([the gaps table](#the-gaps)): `agentspace-state`'s `tests/plan_source.rs` and `agentspace-cli`'s `tests/lease_board.rs` show what `create` writes |
| operator.md: the ProxyCommand refuses a lease alias whose lease is not `ready`, and one whose lease records cannot be read (#0229; D49 as changed for v0.11-T01, pins P21 to P23) | `conformance/operator/test-unmet-proxy-not-ready.ps1` (E0.11-T02-S04, #0237) and the cases of `test-unmet-host-proxy-lookup.ps1` that #0237 changed | Nothing more is claimed: D88's live check does not include it, and the refusal is made before any call, so the case's recording stand-in `aws` and its tripwires show that nothing ran |
| operator.md: the ProxyCommand starts a stopped host only for a live lease (#0468; D171 G1, G2 and G9, D172 K1 to K5) | `conformance/operator/test-proxy-start-needs-lease.ps1` and case 3 of `test-unmet-push-nested.ps1` ([v1.08-T01-S01's cases and plants](#v108-t01-s01s-cases-and-plants)) | A release between the gate's read and `ec2 start-instances` (D172 K5): no stand-in can end a lease inside one AWS call, and the guard stops such a host |
| operator.md: a nested `up` does not wait again for the running instance its command has found ready (#0474; D171 G7, D172 K13) | `conformance/operator/test-ready-instance.ps1` ([v1.08-T02-S02's cases and plants](#v108-t02-s02s-cases-and-plants)) | `sync -All`'s next host, a stop, a full run's step 5, a quick start and a failed install: the tests of `agentspace-sync` and `agentspace-operator`, with `ri10`, `ri11`, `ri13`, `ri14` and `ri18`. The seconds saved on a real host, and a patch run that reboots it between the install and the patch wait: no check shows them |
| operator.md: every `ec2 start-instances` a program asks for is logged in `start.log`, with the program, the kind of alias, `nested` and the names above it (#0473; D171 G3, D172 K12) | `conformance/operator/test-start-log.ps1` ([v1.08-T02-S01's cases and plants](#v108-t02-s01s-cases-and-plants)) | **The names above a program as Windows' process table gives them**, and the rule that a parent is taken only when older than its child (`st13`): the crate tests of `ancestors.rs`; **a run started through WMI or Task Scheduler**, whose `above=` ends with `?`, since Windows will not give this user the creation time of a service's process: no case starts one, and the crate tests of `ancestors.rs` show the `?` over a made-up table. The installed programs: the keeper's check after the install |
| The suite's own files: a provision case's failure quoting a log line it cannot parse (#0230) | `test-unmet-host-provision.ps1`'s reason, and `Get-HpLogShape` through `ConvertTo-HpMasked` (E0.11-T04-S02, #0240); the mask's own proof is S02's planted checks under its `target\`, not committed | The rest of the captured output a failure's reason quotes: [the shared mask](#the-shared-mask) (#0243; [the gaps table](#the-gaps)) |

**v0.12's rows for the shared and Linux parts: a host per project and platform** (E0.12-T01-S04, #0248;
D91, D94, D100). **RFC 2119 keywords again.** Every behavior that v0.12 adds to operator.md on the shared
part and on `linux/arm64` and `linux/amd64` is shown by a planned case of
[v0.12's planned cases for the shared and Linux parts](#v012s-planned-cases-for-the-shared-and-linux-parts),
by a test of a crate, or by one of D100's live checks; **no such behavior is left with none of the three**,
but for the localswim CLI's running on an amd64 host, a gap unless D100's live check names it. A pin
below is cited as the architect ruled it, 2026-11-26, for v0.12-T01. **A Windows host's behaviour has no row here**: it is E0.12-T02-S04's, written
after the spike: its rows are the second table after this paragraph, "v0.12's rows for the Windows
host", and its cases are in [v0.12's planned cases for the Windows host](#v012s-planned-cases-for-the-windows-host). A "Not shown by a case" cell names the live check or the crate test that shows it,
never "Later".
- **Every "None" and "Nothing" this page's coverage tables hold was read for what v0.12 changes** (D100;
  [architect.md, Breaking an epic into stories](architect.md#breaking-an-epic-into-stories), step 5).
  - **The keeper's installed task, launcher and installer row says `None`, and stays so**: no story
    of the shared or Linux parts touches the task, the launcher or the installer. The keeper's holder
    per host and platform (D91) is keeper.md's H19 to H29, which `conformance/keeper/test-unmet-platform-holders.ps1`
    holds ([v0.12's cases of the lease CLI and the keeper](#v012s-cases-of-the-lease-cli-and-the-keeper)).
  - **Read again by E0.12-T04-S05 (#0265), with the files written**: **two `None` cells remain in this
    page's v0.12 coverage**, that row and the first-boot user data's in [the platform seam's
    table](#the-operators-windows-cases), where the operator passes parameters and never the user data's
    text, so the template's story (E0.12-T03-S03) and E0.12-T05-S02 show it. **A "None" the Windows rows held is a file now**, and the row that
    held "no test file is planned" is credited in part, by `test-agentspace-files.ps1` and
    `test-agentspace-guard.ps1`; **no "Not shown" cell says "None" or "Later"**, each naming a crate test
    or E0.12-T05-S02's live check.
  - **The rows E0.12-T02-S03 (#0252) listed for this story are credited**: v0.08's idle-check row and
    #0166's `PATH` row above, [the gaps table](#the-gaps)'s idle check on a host,
    [The idle check's test](#the-idle-checks-test) and a row for `box/tests/test_agentspace_install.py`
    in [the files that are expected to fail](#the-files-that-are-expected-to-fail).
  - **v0.07's row for the host registry's and the project list's schemas says `Nothing`, and v0.12
    changes it**: both gain a `platform` or a `platforms` member. It is shown by `test-state-schemas.ps1`
    over the samples that E0.12-T02's schema story adds, and this story adds no case to it.
  - **v0.08's row for live leases, a lease's end and the horizon says `Nothing: the functions read a
    file`, and v0.12 changes what they read**: a lease explains a host only on its own platform. It
    has W13, W14 and W11 below, and the sentence stays true.
  - **v0.09's row for live leases as place and provision's deploy step read them says `Nothing more`**:
    place counts a project's leases on one platform alone (D91), which is driver.md's and the lease
    CLI's cases, not this page's, and the row is not edited here.
  - **The rows that say `Nothing` for the push nested in the ProxyCommand, the seam and a refusal made
    before any call are not changed by v0.12**, and W16 to W18 keep v0.11's cases passing.
- **No stand-in can show a real image, a real instance of a platform or a real binary running on
  it**, so D100's live check of `linux/amd64` shows them once the build is installed.

| Area | Shown by a case | Not shown by a case, and the live check or test that shows it |
|---|---|---|
| operator.md: `-Platform` on `deploy`, `up`, `sync`, `down`, `status`, `grow`, `bootstrap` and `provision`, each with `-Host`: normalized through the lease CLI's parser, its aliases included, absent meaning `linux/arm64`, refused with P2's message when unsupported and with the lease CLI's `invalid_value` message when not an `os/arch` pair (architect, 2026-11-26, for v0.12-T01, pin P54), refused by `guard` and `ca`, with `-All` and without `-Host`, and in every help text, `guard`'s changed for its project's leases on its platform (D91, D98; pins P1, P2, P9, P21, P38, P39, P53 and P60) | W1 to W5 (`test-unmet-platform-flag.ps1`); the help copies of `test-unmet-usage-help.ps1` and `test-unmet-host-commands-line.ps1`, and the help's first line in `test-unmet-grow-zero.ps1` and `test-unmet-host-deploy-size.ps1`, changed | The parse in process: the operator crate's tests. **The flag against a real account**: D100's live check of `linux/amd64`, whose run is made with it |
| operator.md: a command acts on the host of its project and platform; the registry keyed by both, in the file's order; `provision` appending a platform's record, or refusing an unapproved platform before any AWS call (D91; pins P3, P12, P16, P44 and P46) | W6 to W8 (`test-unmet-platform-hosts.ps1`) | The registry's functions over their whole domain: `agentspace-hosts`' tests, written by the story that changes them. **W7's `provision` exit code** (only the record is asserted, since the run fails later, at `sync`, on the stand-ins): the operator crates' tests of `provision`. A real run making the amd64 host: D100's live check of `linux/amd64` |
| operator.md: `deploy` passing the platform's image at a stack's creation alone, and its `m` type; from v1.0-T00 the box's and `linux/arm64`'s stacks too, with the box's existence check first (D44, D94, D111; pins P41 and P43, L2 and L3) | W9 (`test-unmet-platform-deploy-sync.ps1`), and U3 to U8 above | **The box's stack's change set being empty**: shown live, as D44's was, by the template's story and by D100's live check, since a stand-in `aws` shows only the arguments. The image the public parameter resolves to: D100's live check (`uname -m` prints `x86_64`, glibc 2.43 or newer) |
| operator.md: `sync` building the localswim CLI for each host's own `GOOS` and `GOARCH` (D94) | W10, with the `go` stand-in; SKIPPED when `C:\Projects\localswim` is absent | The built binary running on a real amd64 host: **a gap unless D100's live check names it** |
| operator.md: `status -All`'s platform line for a host off `linux/arm64` and none for an arm64 host, its host name and per-platform `Leases`, and `-All`'s file order and builds per platform (D60, D91; pins P12, P40, P46 and P57) | W11 and W12 (`test-unmet-platform-all.ps1`); `test-unmet-status-leases.ps1` and `test-unmet-host-commands-all.ps1` unchanged, since they seed only arm64 records (pin P57) | The 12-hour form is a crate test, as v0.08's row says. **W12's failed-host half of the closing count** (the `ssh` stand-in fails only by call number, so a case shows the skipped-host half alone): `agentspace-operator`'s `tests/all_hosts.rs`. A real `status -All` over hosts of two platforms: D100's live check of `linux/amd64`, which holds the arm64 host not started |
| operator.md: the guard explaining by platform, its horizon per host, its locks and its log (D56, D57, D91; pins P12, P29, P42 and P46) | W13 to W15 (`test-unmet-platform-guard.ps1`), with `test-unmet-guard.ps1` unchanged | An amd64 host `stopped` within D56's bound after the release, and a running `windows/amd64` host with only Linux leases stopped: D100's live checks of `linux/amd64` and `windows/amd64` (the second E0.12-T02-S04's). The horizon file as a real guard run writes it: v0.08's live check, unchanged |
| operator.md: the ProxyCommand finding a lease's host by its project and platform, a host alias carrying the platform, a lease of another platform with no `ready` host refused rather than sent to the box, and a connection's writes per host (D49, D91; pins P7, P8, P12 and P13) | W16 to W18 (`test-unmet-platform-proxy.ps1`), with v0.11's `test-unmet-proxy-not-ready.ps1` unchanged | A lease alias reaching the amd64 host, over a real Session Manager session: D100's live check of `linux/amd64` ("over its alias"). A swimcoach lease connecting to the box as before: no live check of v0.12 repeats v0.07's D53 check, since D100 starts no arm64 host, so the arm64 and box halves of W16 and W18 are what shows it |
| `linux/arm64` unchanged: the box and every arm64 host keep every name, file and message (D91, D100) | W19: the whole suite at `main`'s counts or more, every v2 document check included, and W1, W9, W10, W15 and W18's arm64 halves | The the box's stack stack's names and Terry's files unchanged by the install: D91 says so, W19 shows the programs, and no case reads Terry's real files (AGENTS.md); where the install's own record shows them is the install story's to say |
| Contract v1 and v2's promises under v0.12: a command line naming none of `linux/amd64`, `windows/amd64` and `agent-windows` printing what v2 printed, but for P2's two messages and P3's new `no_capacity` message, which only a project-list entry with `platforms` brings about (D93; pins P2, P3, P20 and P22) | W19, through `test-v2-compatible.ps1` and `test-v1-compatible.ps1`, whose cases that used `linux/amd64` or `windows/amd64` as unsupported the lease CLI's v0.12 story moves to `windows/arm64` | **A client outside the repository**: none exists (D87), and no check shows it. The installed programs: D100's live check of `linux/amd64` |
| state.md: the platform members of the host registry, the project list and the keeper's holder record, the push stamp gaining none (D91; pins P4, P5, P14 and P16) | `test-state-schemas.ps1`'s samples, added by the schema story; every W case that seeds one | Nothing more: no behavior of the files needs a real host, as v0.07's row says |
| driver.md and lease-api.md: a lease's platform, profile and size on `linux/amd64` and `windows/amd64` (an unsupported platform or a profile that is not the platform's own, a platform the project list does not approve, a host's compute per platform and its own lock, the registry by project and platform, `renew` and `release` of a `windows/amd64` lease, and a stored lease printed as stored) (D91, D93, D94; the architect, 2026-11-26, for v0.12-T01, pins P2, P3, P16, P21, P25 and P46) | M1 to M15 and LP1 and LP2 (`conformance/lease-cli/test-unmet-lease-platform-create.ps1`, `-reasons.ps1`, `-place.ps1` and `-hosts.ps1`; E0.12-T04-S01, #0261) | A real run making a `windows/amd64` or `linux/amd64` host from a lease: D100's live checks. The crates' tests of the driver and the CLI, as v0.09's and v0.10's rows say |
| keeper.md: a holder for each host of a project and platform, the pass's turns in the registry's file order, a lease's host found by its project and platform, a stop and a failure that are one host's, and the v0.11 cases unchanged for a registry of `linux/arm64` hosts (D91; the architect, 2026-11-26, for v0.12-T01, pins P12, P13, P16 and P46) | H19 to H29 (`conformance/keeper/test-unmet-platform-holders.ps1`, with H29a and H29b; E0.12-T04-S03, #0263) | **H29's "every v0.11 case"** beyond H29a and H29b (the existing keeper files, rerun against `main`'s build by the run record), **a keeper's look order across hosts** and **a host absent from the registry ordered by host name in a pass's turns**: `agentspace-keeper`'s `hosts.rs` and `tests/hosts_by_platform.rs`. A holder on a real Windows host: E0.12-T05-S02 |

**v0.12's rows for the Windows host** (E0.12-T02-S04, #0253; D91, D94 to D97, D100). **RFC 2119
keywords again.** Every Windows behavior that operator.md's [Windows hosts](operator.md#windows-hosts)
adds has a row below. **A row's first cell said `None` until the story that built its test**, which it
named: E0.12-T03-S07 for the host agent's tests under `box/windows/`, and E0.12-T04-S02 for the
operator's cases. **No row was credited before its test existed**, and **E0.12-T04-S05 credited each row
with its file** once the files were written; **the counts are in the run record**
([docs/runs/e0.12-t04-s05.md](runs/e0.12-t04-s05.md)), and this page gives none. The cases
are those of [v0.12's planned cases for the Windows
host](#v012s-planned-cases-for-the-windows-host); a "Not shown by a case" cell names the live check or
the test that shows the rest, never "Later", and **E0.12-T05-S02 is the live check of a Windows host**
(D100).

| Area | Shown by a case | Not shown by a case, and the live check or test that shows it |
|---|---|---|
| box/windows: the idle check's D11 rule, D57's horizon rule, D78's rule for a Session Manager session, #0192's four parts as Windows twins (a CR line end, 16 digits, the boundary, the grace unset), a state file from before the boot counted as missing, and its seam set whole | `box/windows/tests/test-agentspace-idle-check.ps1` and `test-agentspace-idle-horizon.ps1` (WB1 to WB13; #0192's four twins are the second's), built by E0.12-T03-S07 (#0260) | The check on a real host with no seam set and the laptop away, as a scheduled task run as SYSTEM, and `shutdown /s` stopping the instance: E0.12-T05-S02 |
| box/windows: the boot task, `agentspace-boot.ps1`, removing this boot's state files and keeping `last-patch-reboot`, its grow of `C:` and its start of the patch task as its seam records them, and its seam set whole (architect, 2026-11-26, for v0.12-T02, pin P17) | `box/windows/tests/test-agentspace-boot.ps1` (WB28 and WB29), built by E0.12-T03-S07 | The task running at a real boot as SYSTEM, the real grow of `C:` and the real patch task's start: E0.12-T05-S02 |
| box/windows: the patch check, `agentspace-patch-check.ps1`, answering `patched`, `failed`, `pending` or `unknown` from the task and this boot's markers, a marker from before the boot not counted, and its seam set whole (pin P17) | `box/windows/tests/test-agentspace-patch-check.ps1` (WB30 to WB33), built by E0.12-T03-S07 | The check run by Run Command as SYSTEM, reading the real patch task, and its empty answer before a host's first `sync`: E0.12-T05-S02 |
| box/windows: the patch run's restart rule (no restart after a login since the start or with a worker running; a needed restart only before the host's first session after its start; none within 15 minutes of the last) and a failed run's marker | `box/windows/tests/test-agentspace-patch.ps1` (WB14 to WB19), built by E0.12-T03-S07 | The real Windows Update Agent's API with no module fetched, the patch time on an older image (unmeasured), and the switch-off of Windows Update's own installs and restarts by the first boot, the bootstrap and the install (D96's change for v0.12-T01): E0.12-T05-S02 |
| box/windows: the `sshd_config` edit (#0193's twin) with `sshd -t` before a restart, a block anywhere replaced and a broken one refused, the CA's public key replaced, the `PerSourcePenaltyExemptList` line written when the probe's output holds the keyword and not otherwise (pin P17), the install's seam set whole, and the CA file accepted only as one `ssh-ed25519` key on one line (WB34 to WB36; #0487) | `box/windows/tests/test-agentspace-install.ps1` (WB20 to WB27, WB34 to WB36; #0193's twin), built by E0.12-T03-S07 | The real `sshd -t`, `sshd -T` and restart of Microsoft's OpenSSH Server 9.5p2, and the install's steps with no seam, the scripts and the task registration among them: E0.12-T05-S02 |
| box/windows: NVIDIA's driver on a GPU host, `agentspace-gpu.ps1`, its check, its install, a restart still to come and its seam set whole | `box/windows/tests/test-agentspace-gpu.ps1`, built by E1.15-T01-S04 (#0547) | The real device query, the download from AWS's bucket, the real package and its setup, and `nvidia-smi`'s real answer, run by the script on a GPU host: D207 L5's live check |
| box/windows: a disk a project adds, `agentspace-disk.ps1`: finding it by its serial, what counts as new, the hash before a format, the grow and the letter last | `box/windows/tests/test-agentspace-disk.ps1`, built by E1.15-T01-S03 (#0546) | A real disk's raw read, serial number and Storage cmdlets: D207 L5's live check |
| box/windows: the bootstrap, `agentspace-tools.ps1`, `localswim.ps1` and the `localswim` shim | **In part, from the text and the parse alone**: `box/windows/tests/test-agentspace-files.ps1` (the file set, `bootstrap.ps1` and `localswim.ps1` parsed under Windows PowerShell 5.1, the shim's line endings, `localswim.ps1`'s first refusal) and `test-agentspace-guard.ps1` (`agentspace-tools.ps1`'s account guard). **No test runs them**, since each changes the machine it runs on or reads it, and has no seam | The bootstrap's installs by `winget` and each tool's own installer, the localswim CLI built for `windows/amd64` running from PowerShell and from Git Bash, and the tools' best-effort updates at each start: E0.12-T05-S02 |
| box/windows: Amazon DCV on a GPU host, `agentspace-dcv.ps1`, its check, its install, its start, its stop and its seam set whole | `box/windows/tests/test-agentspace-dcv.ps1`, built by E1.15-T01-S06 (#0549); the role's policy for the license by `agentspace-sync`'s `tests/template.rs` | The functions that touch Windows, which the seam replaces; the real package, server, session, license and listeners; a boot with Tailscale joined; and the desktop as a person sees it, run by the script on a GPU host: D207 L5's live check |
| operator.md: a command acting on its `windows/amd64` host and no other, the host's names, the registry and `provision`'s approval of the platform, and `status`'s platform line (D91, D60) | `conformance/operator/test-unmet-windows-hosts.ps1` (W20 to W22) | A real Windows stack and instance made by `provision`: E0.12-T05-S02 |
| operator.md: `deploy` passing Amazon's Windows image once, at a stack's creation, and the platform's type and root volume (D44, D94, D97) | `conformance/operator/test-unmet-windows-deploy-sync.ps1` (W23) | The image's parameter resolving, the template accepting the Windows parameters, and the box's stack's change set staying empty: the template's story, E0.12-T03-S03, and E0.12-T05-S02 |
| operator.md: `bootstrap`, `sync`, `up` and `grow` on a Windows host: scripts sent by `scp` and run by `-File`, the localswim CLI built for `windows/amd64`, `box\windows` sent, and Session Manager's PowerShell document for the patch check and wait | `conformance/operator/test-unmet-windows-deploy-sync.ps1` (W24 to W27; W25 shows that `box\windows\tests\` is never carried, pin P15, and, from #0556, every script's first lines, the copy line's folder, a step's words passed on as plain lines, and row 1's failure) | **W26's two deadline messages** (`agentspace-sync`'s `tests/platform_sync.rs`, `agentspace-box`'s `tests/messages.rs` and `tests/waits.rs`) and **W27's grow step** (operator.md's text, E0.12-T05-S02's live check). Each step running on a host: E0.12-T05-S02. The 8191-character limit is cmd.exe's and the login shell is Git Bash (D97), so a long command is shown short by W32 and the shell by the desktop app's session. **What a real host's Windows PowerShell 5.1 writes to a stderr that is a pipe when an operator step fails** (#0556): the stand-in's rule follows a measurement of small scripts, and no case shows a step's own |
| operator.md: the guard explaining a Windows host by its platform's leases and sending it its horizon through the PowerShell document | `conformance/operator/test-unmet-windows-guard.ps1` (W28) | **W28's written bytes and the guard's JSON** (`agentspace-windows`' `tests/horizon.rs` and `agentspace-guard`'s tests). A running `windows/amd64` host with only Linux leases stopped, and a Windows host `stopped` within D56's bound after the release: E0.12-T05-S02 |
| operator.md: the Windows login (`agent`, the operator's certificate and its key ID), the ProxyCommand's lookup of a Windows host, and the token push to `agent`'s profile with the Windows zone ID | `conformance/operator/test-unmet-windows-hosts.ps1` (W29) and `test-unmet-windows-proxy.ps1` (W30 to W32) | **W32's "no `127.0.0.1`"**: the tunnel's source address, E0.12-T05-S02's live check. A certificate login as `agent` through the tunnel (the source is `::1`), the token's permissions on the host and the zone set with `Set-TimeZone`: E0.12-T05-S02. The spike showed the login and the `RemoteForward` once ([docs/runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md)) |

**install.sh's steps: the CloudWatch agent (v1.0-T00c) and the swap file (v1.0-T01-S03)** (D120,
D121; E1.0-T00-S03, #0287; D127; E1.0-T01-S03, #0302). **No conformance case
is added for them** (D121, Q5): the role's statement is the template's text, which a crate test
reads, and the agent's step runs on a host, which `box/tests` and `box/windows/tests` reach through
their own seams. A stand-in `aws` that recorded the template's SHA-256 would change
`host-commands-common.ps1`, which 21 conformance files load, to show what `embedded.rs` already
shows.

| Area | Shown by a test | Not shown by a test, and the live check that shows it |
|---|---|---|
| operator.md, The stack: the role's one inline statement, `cloudwatch-agent-metrics`, allowing `cloudwatch:PutMetricData` on `*` with `StringEquals` `cloudwatch:namespace` `CWAgent` (D120; D121, Q5), unchanged byte for byte; from E1.1-T01-S01 (#0283; D134, P1 to P3) no `ManagedPolicyArns`, so `AmazonSSMManagedInstanceCore` is gone, and a second inline policy, `systems-manager-agent`, after it: `ssm:UpdateInstanceInformation`, the four `ssmmessages` channel calls and the six `ec2messages` calls, each named, in three statements on `"*"`; from E1.14-T01-S05 (#0526; D197 K3) a third, `agentspace-requests`, `sns:Publish` on the one topic, which from E1.14-T02-S05 (#0538; D204 F1) is the FIFO topic `agentspace-requests.fifo`; and the instance's `MetadataOptions`, `HttpEndpoint: enabled`, `HttpTokens: required`, `HttpPutResponseHopLimit: 1` | `crates/agentspace-sync/tests/template.rs`'s role case, every block byte for byte and once, with its plants (the condition removed, the action widened, the namespace changed; from E1.1-T01-S01 a managed policy put back, a wildcard action, `ssm:GetParameter` added, an action dropped, a `Resource` narrowed) each failing it, and its instance case for the three `MetadataOptions` members exactly, with their plants; and `crates/agentspace-sync/src/embedded.rs`'s existing test that the operator carries the repository's template byte for byte (`include_bytes!`), so the operator deploys both | The first `deploy` of each stack changing the role's `Policies` alone and every later one empty (D121, Q6), and the agent's `PutMetricData` accepted under the condition: the architect's live check, after the install, on ItineraryWatch's host and the box's stack ([operator.md, Which checks show it](operator.md#which-checks-show-it)). From #0283, the install's live check (D134): each host stack's change set read before its update, exactly a Modify of `Role` and of `Instance` with Replacement `False`; the role read back with no attached managed policy and exactly the two inline policies; the policy simulated; each instance's metadata options read before and after as comparisons; on each running host `PingStatus` `Online`, a `sync`, an ssh and memory in `CWAgent`; on agentspace's own host, Parameter Store refused through the role. Windows under IMDSv2: when a Windows host next starts |
| operator.md, What sync installs, and Windows hosts, What the install does, step 2: the CA file accepted only as one `ssh-ed25519` key on one line, every other file refused with its one message (D181 H2; #0487) | `box/tests/test_agentspace_install.py`, class `CaCheck`, through `AGENTSPACE_INSTALL_ONLY=ca`; `box/windows/tests/test-agentspace-install.ps1`, WB34 to WB36 | The install's order on a real host: the keeper's live check |
| operator.md, ca, step 5, and sync, steps 1 and 4: the check that the public key file holds one line, and `sync` copying the derived line from the command's own folder, never the laptop's file (D181 H1; #0487) | `crates/agentspace-ca` (`keys.rs` and `tests.rs`, any platform); `crates/agentspace-sync` (`src/tests.rs` on any platform; `tests/common/expect.rs`'s `check_ca_source`, `sync_calls.rs` and `platform_sync.rs` on Windows); `conformance/operator/test-unmet-host-bootstrap-sync.ps1` and `test-unmet-windows-deploy-sync.ps1`, the scp's source | A real host's `sshd` reading the file it was sent: the keeper's live check |
| operator.md, What sync installs: `install.sh`'s CloudWatch agent step, its pin, its calls, its idempotence, its failures as a warning with exit 0, each reason exactly, and its seam | `box/tests/test_agentspace_install.py` ([The idle check's test](#the-idle-checks-test)) | The real `apt-get`, ctl and systemd, and memory in the console within 5 minutes: the architect's live check, on ItineraryWatch's Linux host |
| operator.md, What sync installs and sync: `install.sh`'s swap step (D127, part 3; E1.0-T01-S03, #0302), its size, its shipped unit and sysctl file, its readings and calls in order, its idempotence, the small-root-disk rule, its bounds (`timeout -k 10 60` before `fallocate`, `mkswap` and `swapoff`, none before `swapon`), its failures as a warning with exit 0, each reason exactly, the owner rule (R3, A2), its place after the CloudWatch agent's step, and its seam | `box/tests/test_agentspace_install.py` ([The idle check's test](#the-idle-checks-test)), with stand-ins for every swap program | The real `fallocate`, `mkswap`, `swapon`, systemd and `sysctl`, and "on at every boot": the story's live check on agentspace's host, and the host's next start for the boot (R3, Q7) |
| operator.md, sync and What sync installs: the step's bounds on Linux (D121, as amended): the download's `--max-time 600`, the lock wait's `DPkg::Lock::Timeout=300` and the ctl's `timeout -k 10 120`, 130 seconds at most, each in its exact call; a ctl stopped at its limit (exit 124 or 137) reported with its reason and leaving the record unwritten; no `timeout` before `apt-get` or `dpkg`; a download folder `mktemp -d` cannot make (`L-MKTEMP`) and a record `install -D` cannot write (`L-RECORD-RC`), each its own reason | `box/tests/test_agentspace_install.py`, plants that remove the ctl's limit (`L-CTLWAIT`) or drop its `-k 10` (`L-NOKILL`) each failing it | The package's install, which is not bounded and is never stopped: its time on a real host, the architect's live check (D121) |
| operator.md, The idle check and the lease horizon: a host running only the agent, 3 CPU-seconds a check, read idle (D78, D121) | `box/tests/test_agentspace_idle.py` and `box/windows/tests/test-agentspace-idle-check.ps1` | The agent's measured CPU a check, under 4 seconds or the story stops (D121): the architect's live check |
| operator.md, What the install does, step 10: `install.ps1`'s CloudWatch agent step, taken from the parse tree (D121, option A), its reasons exactly, the staged config missing and `Set-Service` failing among them, and the record written only after the check after the install | The `box/windows` test that takes `Install-AgentspaceCloudWatchAgent` from the parse tree ([`box/windows/`'s tests](#boxwindowss-tests)), every driver defining the `Get-Service` and `Set-Service` stand-ins and every run passing the service name `AgentspaceTestCloudWatch` | The real `msiexec`, the ctl under Windows PowerShell 5.1 and the service, and the step under PowerShell 7: the first Windows host made after the install (D120), since its ctl's behavior rests on Amazon's documentation alone (D121, Q3) |
| operator.md, sync and What the install does, step 10: the step's bounds on Windows (D121, as amended): the download's one call, `Invoke-WebRequest @download`, its hashtable exactly `-UseBasicParsing`, `-Uri`, `-OutFile` and `-TimeoutSec 600`, and `OperationTimeoutSeconds = 60` added only under exactly `$PSVersionTable.PSVersion.Major -ge 7`, so the connect is bounded at 600 seconds and, under PowerShell 7, any stall at 60, not the whole body; `$cloudWatchCtlLimitSeconds` `120` and the ctl's call through `Invoke-AgentspaceProgramLimited`; a ctl that outlasts its limit stopped with its process tree by `taskkill /T /F`, named by its full path, reported with its reason and leaving the record as it was; the ctl's stdout and stderr drained to nothing; `$cloudWatchServiceWaitSeconds` `30` and the one `WaitForStatus('Running', ...)` with it; `msiexec` waited for with no limit and never stopped | The `box/windows` test, from the parse tree and by a run with a few seconds' limit, under Windows PowerShell 5.1; plants `W-NOTIMEOUT`, `W-NOSTALL`, `W-STALLALWAYS`, `W-CTLSECS`, `W-CTLWAIT`, `W-MSILIMIT`, `W-TASKKILL-BARE`, `W-TASKKILL-PID`, `W-PASSTHROUGH`, `W-NOWAIT`, `W-WAITFOREVER`, `W-WAITCATCH` and `W-WAITSECS` | What `-TimeoutSec 600` (there `-ConnectionTimeoutSeconds`) and `-OperationTimeoutSeconds 60` bound under PowerShell 7, whose branch the run cases under 5.1 never take, the real ctl's stop and output, the real service's start, and the package's install, which is not bounded: the first Windows host made after the install (D120) |

## The remaining work

**No check was rewritten or moved by E0.04-T02-S04.** The sorting showed about 5.6 hours of
rewriting against a 3-hour story, so the dev lead cut the story at the sorting and this page. **The
rest was three stories in v0.04-T03, carded by the architect** (2026-11-18). **The estimates below
are the sorter's, in agent active minutes, from reading the suites, and not measured.**

| Story | Contents | Estimate |
|---|---|---|
| 1. The lease CLI harness, with `create`, `get` and `list` (done by E0.04-T03-S01, #0084) | The shared helper (a program runner reading `AGENTSPACE_CMD`, a throwaway `USERPROFILE` with a throwaway CA made by the operator's `ca`, throwaway state and ssh folders, cleanup): 25 minutes. The process half of `test-lease-cli.ps1` (help, usage and values): 15 minutes. `create` and `get` retargeted, and `list` with `create`-made seeds: 40 minutes | 80 minutes |
| 2. The remaining lease CLI checks, against a pinned harness interface | The normalizers as probes (35), the state file through seeded `leases.json` (30), `renew` and `release` with `create`-made seeds (25), the certificate and the renew and release checks (25), the alias and the `Include` line (35), and the driver's unsatisfiable and failed-alias checks (25) | 175 minutes |
| 3. The operator, keeper and schemas checks, plus the push seam in `operator.md` (done by E0.04-T03-S02, #0085; the push's checks stay prototype code until a build meets the seam) | The keeper suite parametrized by `AGENTSPACE_KEEPER_CMD` and run twice in full: 60 minutes. The operator's alias refusals and the proxy's argument refusals: 25. The schemas check moved: 10. The push seam is specified in [operator.md](operator.md) by this story: an environment variable naming `ssh` and `aws`, and a way to give the push a time zone (operator.md Q11 and Q12). Until the product has that seam, the push stays prototype code | 95 minutes, without the seam |

**The suites left in `scripts/` had to keep passing until the rewrite replaced them**, and the
conformance suite added to them and retired none. E0.06-T06-S01 (2026-11-20) removed them with the
prototype, and the conformance suite is now the only one.

## Open questions

**What reading the suites and the specs could not settle.** The clean-room review (#0080,
v0.04-T04) closes them, or names the card that will.

1. **Closed (E0.04-T03-S02): `-FastFailureSeconds`, and every other flag the keeper suite uses,
   is specified.** [docs/keeper.md](keeper.md#command-line) lists it in its argument table, with
   its range (1 to 86400), its default (60) and its meaning, as hidden and for checks only, and
   its "Checking the keeper" section names it among the arguments a check uses. Its sentence "A
   conformance check MUST NOT call the hidden `-Launch`" binds the suite as well: no case does.
   Every other flag the suite passes (`-SshExe`, `-Now`, `-Watch`, `-IntervalSeconds`,
   `-MaxPasses`, `-BackoffBaseSeconds`, `-BackoffMaxSeconds`, `-ReleaseGraceSeconds`) is in the
   same table. **A rewrite's keeper MUST therefore accept `-FastFailureSeconds`, though it is not
   in the usage text.** keeper.md's Q3, the name of the rewrite's entry point, is closed
   (D37: `agentspace-keeper.exe`, [docs/keeper.md](keeper.md#command-line)), and the variable
   still hides the name from the suite.
2. **Closed (E0.04-T03-S02): yes, Windows PowerShell 5.1 passes U+212A (the Kelvin sign) and
   U+0130 intact.** On 2026-11-18, on the laptop, a value sent through `cmd.exe`, a `.cmd` and
   `powershell.exe -File` arrived as the code points 8490 and 304, and the operator then refused
   each as an alias, as `conformance/operator/test-alias-refusals.ps1` shows. **A different Windows
   PowerShell build is not assumed to do the same:** the check sends each value through that path
   first and reports its case SKIPPED, with the code points it received, if they differ.
3. **Does a throwaway `USERPROFILE` make `create` work?** **Settled by E0.04-T03-S01 (#0084): yes,
   on the laptop, with two conditions the harness meets** ([Running the suite](#running-the-suite)).
   `ca` made a CA under a new folder in `%TEMP%` and exited 0, and a ready `create` then worked in
   that home. **The conditions:** the operator needs `PSModulePath` removed when it is started from a
   PowerShell 7 session, and the prototype's `create` needs `AGENTSPACE_PROXY_COMMAND` set. Without
   it, the prototype's default ProxyCommand fails `create` with `internal` in a checkout that holds
   no `.instance-id`. **That need is closed by D21's ruling (architect, 2026-11-18, #0080): `create`
   MUST NOT depend on the instance-ID cache**, which the ProxyCommand reads at connect time
   ([state.md](state.md#the-alias-file), [driver.md](driver.md#how-it-is-reached)). So it is not a
   requirement the specs left out, but a difference of the prototype's that the spec drops, and
   `conformance/lease-cli/test-unmet-default-transport-no-cache.ps1` asserts it.
4. **Closed (E0.04-T03-S02): the "second keeper" match is gone, and the spec needs none.** The
   suite no longer finds a keeper by its command line. It keeps the process that
   `AGENTSPACE_KEEPER_CMD` started, and stops that process and its own children by PID, so a
   wrapper program and a rewrite that is one binary are stopped the same way. A holder is found by
   the stub's command line, which [docs/keeper.md](keeper.md#checking-the-keeper) says is how a
   check finds it, and the holder's command is
   [docs/keeper.md](keeper.md#the-holder-command)'s. The "another keeper is running" check accepts
   the PID of the process the suite started, or one of its descendants, or `-`, and reads
   `board-holder-keeper.lock` for the same PID ([docs/state.md](state.md#the-keepers-lock-files)).
   A rewrite that starts its holder as its own child is also stopped correctly: when a case kills
   a keeper, the suite spares every process whose command line is the holder's, so the holder
   outlives the kill as [docs/keeper.md](keeper.md#what-the-keeper-does) requires.
5. **Later, not blocking: MAY the live-box check become a conformance check?** It loads no prototype
   code but needs a real box and a ready lease. Whether it moves, runs by hand, or is dropped is
   not settled. **Reason:** it checks the box's sshd, which the rewrite of the laptop's programs
   does not change, and no build's conformance rests on it, so a decision can wait for the
   rewrite's first release.
6. **Later, not blocking: where does a check that needs the clock (the expiry second) get one?**
   The state file's times can only be seeded far past or far future. A rewrite may offer a test
   clock, which the spec would have to document, or the check stays out of the suite. **Reason:**
   the rule that a lease is `expired` exactly at `expires_at` is written in
   [lease-api.md](lease-api.md#states) and is checked a long way from the boundary (a record seeded
   far in the past, and one far in the future), so a build can be built and shown to conform to
   everything but the one second, and a test clock would be an addition to the contract, which
   v0 does not need. B-52 asked for this; it stays later, with the one second unchecked.
