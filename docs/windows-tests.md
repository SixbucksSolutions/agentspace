# Windows tests: how to run them on the test fleet, and what still needs the laptop

RFC 2119 keywords; the capitals are load-bearing.

## What it is for

A Windows check runs on EC2 Windows test hosts, several files to a host at the same time, as a plain
local user ([D211](decisions.md#d211-windows-checks-run-on-ec2-test-hosts-and-the-laptop-keeps-what-they-cannot-show)
as changed by [D238](decisions.md#d238-v118s-design-and-what-its-trial-showed)). The fleet is made
and ended from the laptop, and dev leads and the architect run checks on it from agentspace's EC2 host.
[What still needs the laptop](#what-still-needs-the-laptop) is the written list of the rest.

| Program | Runs on | Who runs it | For what |
|---|---|---|---|
| `scripts\live\windows-fleet.py` | The laptop, with `uv run` | Agentspace's keeper | Make, set up, wake, sleep, retire, and the relay |
| `scripts/live/windows-fleet-run.py` | Agentspace's EC2 host, with `uv run` | A dev lead, or the architect | Checks, reports, and a script on a host |
| `scripts/live/windows-fleet-host.py` | A test host, and EC2 for `here` | The two programs above | Runs the pieces; nobody starts it by hand |

The relay passes each job from the EC2 host to a test host and gives back its masked output. It uses
one `ssh` connection to the EC2 host and `ssh` to the hosts, and copies no key
([D238](decisions.md#d238-v118s-design-and-what-its-trial-showed) T5). The EC2 side can ask for a
script, a wake or a sleep, and for nothing else.

## A Windows check of a pull request

**The architect's own run is the one that counts** ([D238](decisions.md#d238-v118s-design-and-what-its-trial-showed)
T6): at the head it reviews, with the counts in the pull request's comment. A dev lead's runs do not
count for it. A head pushed after the comment needs a new run
([architect.md, Reviewing a pull request](architect.md#reviewing-a-pull-request)).

1. **Push.** The commit MUST be on a branch of `origin`, or the run is refused as `not pushed`.
2. **Ask the keeper for the relay,** if it is not running. On the laptop:
   ```
   uv run scripts\live\windows-fleet.py relay --fleet <fleet.json> --from agentspace-architect.agentspace.project.agentspace
   ```
   It runs until Ctrl-C. The EC2 program that it starts is the one in `/data/d/agentspace`;
   `--ec2-script <path>` names another.
3. **Wake your hosts,** by number, on the EC2 host:
   ```
   uv run scripts/live/windows-fleet-run.py wake 32-34
   ```
4. **Run the check.** `whole` is every `test-*.ps1` of `conformance/operator`, `lease-cli`, `keeper`
   and `schemas` and of `box/windows/tests`, and every crate's tests. A tag is used once. It is 1 to 40
   of `a-z`, `0-9` and `-`, with no 12 digits in a row, since the relay masks those as an account.
   ```
   uv run scripts/live/windows-fleet-run.py check 32-34 --at <sha> --tag <tag> --list whole
   ```
   It builds the head on each host from GitHub's archive of that commit, spreads the list, waits and
   reports. A host with less than 60 GB free on C: first clears old build folders, `C:\t\target-<tree>`, the oldest
   first, and says each. It MUST NOT clear one that a waiting or running piece names, or that was used in the last hour.
   `--wake` wakes the hosts first. If it ends with exit 3, go on with `wait <tag>`.
5. **Read the last line** ([How to read a result](#how-to-read-a-result)).
6. **Put the report in the pull request:**
   ```
   uv run scripts/live/windows-fleet-run.py report <tag> --out <report.md>
   gh pr comment <n> --body-file <report.md>
   ```
   GitHub takes at most 65,536 characters in a comment. A run with many bad pieces gives more, so name
   those pieces and their causes by hand then.
7. **Put the hosts to sleep** when you have no list ready: `windows-fleet-run.py sleep 32-34`.

A list has one piece a line, and `#` starts a comment. Send one on standard input with `--list -`:
```
printf '%s\n' '<line>' | uv run scripts/live/windows-fleet-run.py check 32-34 --at <sha> --tag <tag> --list -
```

| To run | The `<line>`, or the option |
|---|---|
| A single file | `conformance/lease-cli/test-help.ps1` |
| A part of a file | `conformance/operator/test-gpu-tailscale.ps1 -Case viewer-broken` |
| A folder | `conformance/keeper/*` |
| One crate | `crates -p agentspace-operator` |
| A planted fault | Add `--patch <patch-file>` and a new tag. It gets a tree of its own, and a check that catches it ends NOT CLEAN |
| The same file ten times | Add `--times 10` |

**The `crates` step is no check for warnings:** cargo does not stop for one when it answers in JSON, as it does there, though
`.cargo/config.toml` says that a warning stops a build. `xtask dist` stops, and `scripts/lint-rust.py` is the check.

Other commands on the EC2 host:

| Command | What it does |
|---|---|
| `script <hosts> < x.ps1` | Runs a script on each host as `agent`, and prints its output |
| `ready <hosts>` | Puts the host program there, starts the test user's task, and says each host's state |
| `head <hosts> --at <sha>` | Builds the head on each host and prints each program's SHA-256 |
| `parts [--at <sha>]` | Checks the parts table against the files' text |
| `here --at <sha> --out <dir> --name <nnn-what>` | The crates' tests on the EC2 host itself, through the heavy gate |
| `here --host <name> --at <sha> --out <dir> --name <nnn-what>` | The same run on a second Linux host. Adding `--check` runs the repository checks alone |

## Running Rust tests in parallel

With at least three Windows hosts, a plain `crates` line, including the one in `whole`, uses three hosts.
Each builds the workspace and gives the complete list of program names from Cargo. Each runs only
its share, ten programs at a time. The report compares all three lists and checks every program
ran exactly once in each repetition. A missing or repeated program makes the run NOT CLEAN.
A filtered line (`-p` or `--test`) or a smaller fleet uses one host per line as before.

The runner assigns the longest remaining program to the host with the fewest seconds assigned so
far. A clean split saves the measured seconds in `windows-fleet-rust.json` beside the run folders.
The first split uses the copy beside the runner, from a clean three-host run of 413 programs. A new program starts
with an estimate of one second. A timing record never decides whether a program runs.

On Linux, `here` runs one program per available CPU by default. A caller MAY set `--most N` to
limit concurrency. A name starts with three or four digits and a dash. The numbers belong to the
host where the gate runs, so a new run MUST have a new name there and in the local output folder.

For a second Linux host the project MUST have a ready lease with fast scratch, a clone in
`/data/fast-scratch/agentspace` and the build tools there. The runner puts `/data/fast-scratch/bin`
first on PATH. It uses `agentspace ssh` to fetch the pushed commit on that host and run it from a
fresh checkout. The gate files stay in `/data/fast-scratch/linux-runs` until the machine stops.
The local `<name>.remote` holds the exit and the summary of a successful run. After a lost reply,
the caller SHOULD check the gate files before trying again.

```
uv run scripts/live/windows-fleet-run.py here --host 0614-check-runs --at HEAD --out target/runs --name 1206-tests
uv run scripts/live/windows-fleet-run.py here --host 0614-check-runs --at HEAD --out target/runs --name 1207-lint --check
```

## Running a check on another PowerShell

The [PowerShell rehearsal](new-powershell.md) gives `check` the option `--powershell VERSION SHA256`
for each run. Both arguments MUST come from that commit’s pushed pin. On each test host the test user
fetches the official Windows x64 zip, checks its digest before extraction and runs the new executable
to verify its version. A failure leaves the check without a usable build. The zip is temporary.
The extracted folder belongs to this run and goes away with the host.

Each script runs by the private executable's full path. That folder comes first on the search path
for scripts and Rust tests, and each result records the verified version. The relay and the host's
own installation keep their usual PowerShell. A check without this option uses the installed one.

## The fleet's life

From v1.23 the fleet shares one project, `agentspace-tests`. Each host has its own name,
`<card>-win-<nn>-tests`, and its own `xl` lease on `windows/amd64`. For example, host 11 of #0660
is `0660-win-11-tests`. The numbers in `--hosts` and in the relay's requests stay the same.

- **The keeper MUST use a project with no GitHub token.** The fleet refuses `agentspace` itself.
  `make` registers `agentspace-tests` if needed. Before a lease or connection the program checks that
  the project has no stored token and refuses to proceed if it cannot tell. A test host needs no Codex sign-in.
- **The keeper MUST check that the project's limit covers the fleet**, including stopped hosts and
  other fleets still on the project. The default is eight across all platforms. A larger fleet
  needs a higher `most_hosts` on `agentspace-tests` ([project limits](lease-api.md#agentspace-project-limits)).
- **The program checks the installed CLI's `lease create --help`** when adding a host to the fleet.
  Without `--host`, each gets its own project `v<card>-win-<nn>` as before. Existing entries keep their
  recorded project and host across an upgrade. A program that lacks `--host` cannot address a named test host.

**The keeper MUST have Terry's word each time** for the number of hosts, Microsoft's license and the retires
([D211](decisions.md#d211-windows-checks-run-on-ec2-test-hosts-and-the-laptop-keeps-what-they-cannot-show)
R6, [D235](decisions.md#d235-a-big-test-fleet-made-ahead-asleep-until-there-is-work-is-how-a-release-is-tested)).

For a comparison of local NVMe with ordinary storage the keeper MAY add `--nvme-hosts 11-12`
to `make` or `adopt`. The numbers MUST be among `--hosts`. The fleet file records the choice so
each new lease requests the disk again, using the option the installed CLI advertises. A ready
lease without the requested disk fails the wake. The test user builds under `S:\t` on a machine
with the fast scratch volume. The queue, source and results stay on C:. The build line says
which drive held the Cargo target and how long the step took.

The fleet asks for each new lease with `--for agentspace --label <card>-win-<nn>`
([D248](decisions.md#d248-a-throwaway-hosts-name-in-ec2-says-whom-it-is-for-and-what-it-is)).
For example, the EC2 console shows `agentspace - project: agentspace - Win/amd64 - 0660-win-11-tests - #0660-win-11`.
The lease still belongs to `agentspace-tests`. The fleet reuses a ready or pending lease only for
the same project, host and platform.

All on the laptop, each as `uv run scripts\live\windows-fleet.py <command> --fleet <fleet.json> ...`:

| Step | Command and options | Rule |
|---|---|---|
| Make | `make --card <card> --hosts 11-38 --license-accepted` | MUST NOT be run with `--license-accepted` without Terry's word. SHOULD be done within 30 minutes of when the hosts are needed ([D239](decisions.md#d239-v118s-layout-eight-stories-at-once-in-one-turn) R2). Waves of 16 (`--wave`). Each is set up and put to sleep (`--awake` keeps it on) |
| Name hosts made by hand | `adopt --card <card> --hosts 11-14` | They count as set up |
| Set up again | `setup --hosts 11-14` | On awake hosts |
| Sleep | `sleep --hosts 11-38` | A host with nothing to run MUST be stopped |
| Wake | `wake --hosts 11-38` | About as many as the list needs, just before it |
| Look | `status` | Says `PAST 4 HOURS` when so |
| Retire | `retire --hosts 11-38 --confirm <card>` | One host at a time (#0628). MUST be done as soon as the code is in production, and at the latest 4 hours after the hosts were made |

- `make` run again goes on: a set-up host is left alone, and a failed one is tried again.
- **How long, measured once each on 2026-12-28:** one host made and set up, 11 minutes (before v1.19; on 2026-12-30 the first 16 of a fleet were set up after about 8 minutes, and all 40, in waves of 16, after 21); `wake`, 73 seconds to 2 minutes;
  `retire`, 72 seconds. The whole check on two hosts, 26 minutes. A host whose
  `make` failed MAY be awake, so run `make` again or `sleep` it.
- A host that nobody uses goes to sleep by itself after an hour. Each script that the relay runs
  stamps the host's proof of life, and so does the test user's task while it has work.
- **A retired host's disks are gone.** What is still untested after 4 hours gets a new fleet.
- The plan for how many hosts is [architect.md, AWS resources that cut the time to
  production](architect.md#aws-resources-that-cut-the-time-to-production).

## The test user

Tests run as `quokka`, a local user in the group `Users` alone, through a scheduled task `t-runner`
([D238](decisions.md#d238-v118s-design-and-what-its-trial-showed) T1, T2).

- **Why:** Windows encrypts for a user that has a password, and not for `agent` in a task without one.
  A name that no word of agentspace holds ends false hits in tests that look for the user's name.
  The user is no administrator, so nothing has to drop rights.
- **The password** is random and made on the host. It is given to Windows for the user and for the
  task, and Windows keeps it for the task. The programs print it nowhere and write it to no file. It
  dies with the host. `agent` still has no password, and there is no automatic sign-in.
- **No credential MAY be on a test host**
  ([D211](decisions.md#d211-windows-checks-run-on-ec2-test-hosts-and-the-laptop-keeps-what-they-cannot-show)
  R4). The fleet's programs send none, and the host fetches the public repository. But agentspace's own
  set-up of a host sends the board's Bot token to every host, at each sync
  ([operator.md, The token push](operator.md#the-token-push)), and a test host is made like any other. So
  `ready`, which runs before every `check`, `prove` and `head`, deletes that one file,
  `C:\Users\agent\.config\localswim\bot.env`, on the hosts it was given. It does not open it, says that it
  deleted it, and does not call a host ready when it could not. A later sync, such as a lease's full
  set-up, brings the file back, and the next `ready` deletes it again. The test user cannot read it
  meanwhile: `agent`'s profile gives it no right.

- **`ready`, `script` and the looks at a run work as `agent`,** an administrator, and `ready` and the
  looks start the Python in `C:\t`, which the test user can change. So the code under test is trusted
  as far as the whole host. That is one more reason why no credential MAY be there, and why a test
  host is used for nothing else.

## How to read a result

A piece is clean when it ended by itself with exit 0, gave its summary line (`crates`: every program
a `test result:` line), and has more than 0 passed, 0 failed and 0 skipped.

| In the report | What it means | What to do |
|---|---|---|
| `**Verdict: clean.**` | Every planned piece has a clean result | Use it |
| `**Verdict: NOT CLEAN: <n> of <m> pieces.**` | Some piece failed, skipped, was cut off or has no result | Read the pieces that are named |
| `Not clean:` | The pieces, with up to 15 lines of each | The whole log is `runs/<tag>/logs/<piece>.log` in the spool |
| A piece that `ended at its limit`, or was `cut off when the host stopped` | It never counts as clean. When a host stops under a piece, Windows can end the piece's own program first; it then reads `exit 1, no summary line` | Run it again |
| `No result:` | A planned piece that never gave one | It is not a pass. Find out why |
| `Does not add up:` | A cut file's parts gave a different number of results from its `whole` | Set `whole` right, or find the lost results with `prove` |
| `Not run by default:` | Cases that a file runs only when asked | Name them as not run |

| Exit of a result | Meaning |
|---|---|
| -1 | No end in time; the script may still run on the host |
| -2 | The relay failed |
| -3 | No such host in the fleet file |
| -4 | The relay was started again, and it is not known whether this ran |

The programs' own exit: 0 clean, 1 something is not clean, 2 refused before anything ran, 3 not ended
in time. The default spool is `~/.windows-fleet`; `$WINDOWS_FLEET_SPOOL` or `--spool` names another.

- **A chance failure is a finding, not noise.** A second run MAY help to find the cause, and it MUST
  be named beside the first. It MUST NOT replace the first.
- **`wait <tag>` again keeps every result that an earlier wait saved,** also when its host is asleep or
  retired by now, and looks only for the rest.
- **A host's time zone MUST NOT be UTC,** or `test-create-get.ps1` reports a SKIPPED
  ([conformance.md, What the specs require of the suite](conformance.md#what-the-specs-require-of-the-suite)).

## The parts table

`scripts/live/windows-fleet-parts.json` says how long each file takes and which files are cut by case.
It is read from the commit under test when that commit has it.

- **When to cut:** a file that takes far longer than the others SHOULD be cut, since no number of
  hosts makes a run shorter than its longest piece
  ([D237](decisions.md#d237-a-test-fleet-may-go-into-the-hundreds-so-tests-go-wide-and-short) K3).
- **How:** the file takes `-Case` or `-Part` (its `flag`), and its row under `cut` gives `parts`, one pattern
  each, and `whole`, the number of results of the whole file. Every case MUST be picked by exactly one
  part, and every part MUST pick one, or the run is refused. `on_request` names cases that no part
  picks on purpose. `seconds` MAY say how long each part takes, in the parts' order.
- **The whole count:** `prove <hosts> --at <sha> --tag <tag> <file>` runs the file whole and in its
  parts, compares the result lines, and prints the count for `whole`. The row MUST be in the pushed
  commit first: add it, push, run `prove`, then set `whole` to the printed number.
- **The static check alone:** `parts --at <sha>`.
- **A story that adds a result to a cut file MUST raise `whole` in the same commit.** Else the file is
  NOT CLEAN with `Does not add up`.

## What still needs the laptop

The evidence is [D238](decisions.md#d238-v118s-design-and-what-its-trial-showed)'s trial, on two
`windows/amd64` hosts, and the files' own text. Where there is none, this says `Not tried`.

| What needs the laptop | Why | Source |
|---|---|---|
| A check on Windows 11 | The test hosts are Windows Server 2025 | D211 R2; D238, "Not shown" |
| The last look at a release's last head: the files the release changed, two at a time | The programs live on Windows 11. A file that ran clean on a host with no laptop count at that code MUST be run here too | D211 R1, R2; D239 L5 |
| The install and its live steps | AWS, the operator, the lease CLI, the installed programs and the keeper program are on the laptop alone | AGENTS.md, "Roles and pull requests"; D239 L6 |
| Making, waking, sleeping and retiring test hosts | The same | D238 T5 |
| Live checks with a real AWS sign-in, or an ssh to a real host with Terry's own agent or keys | No credential goes on a test host, and the tests use stand-ins | D211 R4; D238 T5 |

**What no test host of this fleet can show is not a laptop job either.** A host with a GPU was not
shown: DCV, the NVIDIA driver and the desktop on a real GPU need a GPU host
([D238](decisions.md#d238-v118s-design-and-what-its-trial-showed), "Not shown"). The tests of
`box/windows/tests` use stand-ins for them.

**No test file needs the laptop's desktop.** `conformance/lease-cli/test-project-create-console.ps1`
makes a console of its own, and ran clean on a host. `box/windows/tests/test-agentspace-desktop.ps1`
skips some cases when Git Bash is not in its usual folder; in the trial it skipped none.

**Not on the list,** by D238's trial, run as the test user:

| Files | What the trial showed |
|---|---|
| `conformance/operator`, all 82 | Clean, once an empty `C:\Projects\localswim` was there, which the set-up makes |
| `conformance/lease-cli`, all 76 | Clean |
| `conformance/keeper`, 14, and `conformance/schemas`, 2 | Clean |
| `box/windows/tests`, 11 of 17 | Clean |
| Every crate's tests, 362 programs | Clean but for chance failures (D238 T9) |

- **Six files of `box/windows/tests` failed on a host in the trial,** for three causes: the machine's
  own agentspace folder changed (5 files), the localswim CLI is installed there (1), and a case that
  showed nothing (1). They are not laptop files: #0631 and
  #0634 mend them. Until a whole run at `main` is clean, this is not shown.
- Of the 191 files, 162 gave exactly the laptop's last count and 20 more; 3 had no laptop run to
  compare, and 6 are the ones above. None gave fewer.
- A file added or changed since counts for a merge only as
  [D211](decisions.md#d211-windows-checks-run-on-ec2-test-hosts-and-the-laptop-keeps-what-they-cannot-show)
  R1 says.

## What nobody has tried

- A host with a GPU.
- Windows 11 as a test host.
- More than 14 pieces at a time on one host. A host runs eight by default.
- The on-request cases, such as `-Case deadline`, on the fleet. Such a piece has a limit of over 2 hours.
- The empty-program run of [conformance.md](conformance.md#running-the-suite-against-a-builds-output-folder).
- The process tools' own tests, `scripts/test-*`, which `whole` does not hold.
