# The architect's handoff: v1.19 and #0660 are built and installed, and v1.20 is next

RFC 2119 keywords; the capitals are load-bearing. Written on the evening of 2026-12-29, for an architect who remembers nothing of it. It stands alone. Times are Eastern.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **#0660, the preparation before v1.20, is in Ready For Review,** all eleven stories merged and installed ([runs/v1.20-t00.md](runs/v1.20-t00.md)). Once Terry has it in Completed, lay out **v1.20 (#0641), a lease gets its host or says at once why not**, by yourself (D241). The key, an install, a retire,
   and what costs money or a license stay his.
3. **Run `uv run scripts/versions.py` first** (D251 N5): what it names goes into v1.20's first turn. On 2026-12-29 three things waited for their third day: flate2 1.2.0, jsonschema 0.68.0 and rumdl 0.4.5.
4. **Two parts of v1.20 are settled by Terry's own words** and are in #0641: the smallest Windows host set by data, with a measurement first, and a lease that names no size getting the smallest one, said before anything is made (D249).
5. **#0675 is his to place:** what OpsFloor, another project, needs of agentspace. Its design is approved, with "don't build yet".

## What #0660 changed that you will meet

- **`uv run check.py` MUST pass before every push and on every merged tree** (D250): 25 checks in about a minute. Every language has a language server in a session of this repository, and AGENTS.md says when it MUST be used.
- **A linter's exemption needs a reason that is true,** beside it. All were read once by somebody who had not written them.
- **Our Python runs under 3.15 by uv, and is read for 3.14,** a host's own. An `except A, B:` with no brackets is right.
- **A Linux host's three sshd files are changed by one program,** `agentspace-sshd-restore`, as a change that is open or not. Whoever touches it reads "When sshd refuses every login" in [operator.md](operator.md) first.
- **A Windows test host clears its own old builds,** so a check needs no clearing by hand.
- **A Windows number is given again:** a process with the number of ours for a parent is a child only when it is younger (#0672).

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

## Lessons of #0660

- **Prove a cause before you mend it.** Twice that day the architect's guess at a chance failure was wrong, and a dev lead's proof showed another cause. One mend by the guess would have changed nothing.
- **When a second review finds as many faults as the first, stop patching.** The sshd step was designed anew on two pages, and that took less time than a third round would have.
- **Two readers find what one does not.** The architect read past a certificate that would have been signed as a key. The independent reviewer had not.
- **Ask of each rescue what it needs that is gone in the very state that it is for,** and cut it before every statement. That found three ways to lose a Windows host for good.
- **A message to a dev lead goes to the address that its own message came from,** the `uds:` one. By its session's ID it arrived up to an hour and a half late.
- **Ask who uses a test host before you take it.** The architect took two from a dev lead at work.

## Lessons of v1.19

- **A stacked trial finds what no story's own test does.** The two worst faults of the release, a race in `setup.sh` and a clash with Windows' updater, showed only when the parts ran together on real hosts.
- **Ask for the log before you call something slow.** A GPU host's update "hung" for 40 minutes. It had failed every 5, and the reason was a fault in the story.
- **Repeat a failure that looks like chance, loaded, on many hosts.** Two did in that night, 1 in 20 and 1 in 5, and each took under 30 minutes to find and mend.
- **A host that is idle for an hour stops itself,** a test host too. Wake the fleet before each run.
- **Do not edit a shell script while it runs.** Bash reads it as it goes.
