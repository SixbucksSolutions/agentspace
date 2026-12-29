# The architect's handoff: v1.19 is built, checked and installed, and v1.20 is next

RFC 2119 keywords; the capitals are load-bearing. Written in the night of 2026-12-28 to 2026-12-29, for an architect who remembers nothing of it. It stands alone. Times are Eastern.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.19 (#0639) is in Completed,** all eight stories merged and installed. Its records are [runs/v1.19-t01.md](runs/v1.19-t01.md) and [runs/v1.19-t02.md](runs/v1.19-t02.md), its rulings are at the end of D245 in [decisions.md](decisions.md).
3. **#0660 comes first and blocks v1.20** (Terry, 2026-12-29; D246 T2): the laptop and every Windows host on the latest stable PowerShell. It is laid out by D247, as #0661 to #0663, and waits for Terry's key. Then **v1.20 (#0641) is next: a lease gets its host, or says at once why not, and Terry is told.** Its card says what it holds. By D241 the architect lays it out by itself once v1.19 is in Completed, and tells him. The key that starts it, an install, a retire,
   and what costs money or a license stay his.
4. **On Terry's word of that night every test host was deleted and every lease of agentspace's released,** so this host was stopped. The keeper makes your next lease: `--resident --size m --memory 16` (D139 E2, D217 M6).

## What v1.19 changed that you will meet

- **A new host takes about 1.5 minutes on Linux and 3 to 4 on Windows,** against 7 to 8 and 10. A changed size takes about a minute after the stop. A `sync` takes 20 to 30 seconds.
- **One script sets a host up on each system,** `box/setup.sh` and `box/windows/setup.ps1`, over two connections at once. A set-up, `sync` and `bootstrap` differ only in the steps that they name. The old way is gone.
- **Every new host of us-east-2 shares one stack, `agentspace-shared`.** Once a host is on it no build before v1.19 MAY be installed (D245 R4). A region without it still works, slower, and its log says `deploy unshared`.
- **New programs of the architect's:** `scripts/live/new-host-times.py` makes, times and retires hosts over a relay, `compare-hosts.py` compares two, `secret-places.py` looks for secrets ([new-host-times.md](new-host-times.md)).

## Left over

- **Four cards of the run are folded** (D136): #0654, a Linux set-up can meet Ubuntu's own `apt-daily`, into v1.20 (#0641); #0655, the plant `vl2` does not compile, #0656, a Windows start waits for `agentspace-tools.ps1`, and #0657, the comparer's lists do not know a GPU host, into v1.31 (#0622).
- **The run's logs** are in `/data/d/briefs/v1.19/evidence` on agentspace's host, outside the repository, 469 MB. The build disk `0639-build-output`, where they were, was to be removed that night, as approved.
- **The stack `agentspace-shared-try0639`,** the first try of the shared one, still stands in us-east-2. It costs nothing and no host uses it. Deleting it is Terry's word, since his approval did not name it.
- **The project `v0639-lin-1`** stays in the laptop's list of projects from the install's proof. No command takes one out.

## Lessons of the run

- **A stacked trial finds what no story's own test does.** The two worst faults of the release, a race in `setup.sh` and a clash with Windows' updater, showed only when the parts ran together on real hosts.
- **Ask for the log before you call something slow.** A GPU host's update "hung" for 40 minutes. It had failed every 5, and the reason was a fault in the story.
- **Repeat a failure that looks like chance, loaded, on many hosts.** Two did in that night, 1 in 20 and 1 in 5, and each took under 30 minutes to find and mend.
- **A host that is idle for an hour stops itself,** a test host too. Wake the fleet before each run.
- **Do not edit a shell script while it runs.** Bash reads it as it goes.
