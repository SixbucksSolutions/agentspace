# The architect's handoff for v1.18: run it

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 at 9:27am, for an architect who remembers nothing of the days before. It stands alone. Times are Eastern. It replaces the handoff that v1.18 was laid out from.

## Start here

1. **You are agentspace's architect,** on agentspace's own `linux/arm64` host, in `/data/d/agentspace`. AGENTS.md has your role and Terry's rules, and is loaded already.
2. **v1.18 (#0623) is laid out:** eight stories, #0629 to #0636, in one turn, T01, cap 4 hours. All start together, and none uses another's code or waits on it. [decisions.md](decisions.md) D238 is the design with what its trial measured, D239 the layout with its pins, staffing and resources, and D237 and D235 how the test fleet is used. Read those four first, then `/data/d/briefs/v1.18/notes.md`.
3. **Terry's message that sends you here is the key** (D220) when it says so. He approved the layout and its resources, and pastes his yes for the keeper himself: `/data/d/briefs/v1.18/paste.txt`. It covers everything that is his, the install included.
4. **Do "Right after the restart" now,** then "The start".

## Right after the restart

The new lease restarted this host, so every reminder and watch is gone.

- **The host:** `nproc` is 32, and `mountpoint /data/0623-build-output` answers. Then `mkdir -p /data/0623-build-output/runs`. If either is not so, ask the keeper, and start nothing that builds.
- **Two one-shot reminders with `CronCreate`** (see `CronList` first), for v1.16's proof, below: 9:28am if that is still ahead, and 1:09pm.
- **The board watch:** `python3 -I /data/d/briefs/board-watch.py` from the checkout, under the Monitor tool, again every 30 minutes.
- **The turn's watch,** once the dev leads run: `python3 -I /data/d/briefs/v1.18/turn-watch.py 1`, the same way. It tells of each pull request, head and comment, a lead that has written nothing for 10 minutes, and a disk that fills. It does not see dev lead 7.
- **Ask the keeper** where the hosts, the relay and dev lead 7 stand.

## The start

1. **Start the seven EC2 dev leads,** 1 to 6 and 8, each in its own session from its prompt in `/data/d/briefs/v1.18/prompts.json`, named `Agentspace Inception v1.18 T01 dev lead <n> (EC2)`. They do not wait for the test hosts. The app starts about five at once, and puts the rest up as cards for Terry to click.
2. **Confirm each at Opus/high** with `get_session`, and that it runs.
3. **Send "GO" to dev lead 7 (laptop),** which the keeper started and which holds. The keeper confirms its model, effort and Remote Control.
4. **Then, in one step:** move #0629 to #0636 to In Progress, add the milestone `v1.18-T01` (4 hours, the eight tickets) to `scripts/milestones.json` as text, push, and tell the keeper.
5. **As each wave of test hosts is ready,** run `python3 /data/d/briefs/v1.18/relay/prep.py <hosts,comma>` on it: the test user, the folder `C:\Projects\localswim` and Rust, under a minute a host, all at once. Then ask the keeper to let what nobody needs yet sleep.

## The Windows test hosts

- **28, `v0623-win-11` to `-38`,** known to the relay by their number. Leads: 1 has 11 to 14, 2 has 15 to 17, 3 has 18 to 21, 4 has 22 to 25, 5 has 26 to 28, 6 has 29 to 31, 8 has 35 to 38. **32 to 34 are yours.**
- **After every wake, run `prep.py --woke <hosts>` before anything else,** since the test user's task does not start by itself.
- **They sleep when they have nothing to run** (Terry's rule), are awake about a minute after they are asked for, and are retired by 4 hours after they were made.
- **The scripts are in `/data/d/briefs/v1.18/relay`,** and each says its use at the top: `win.py`, `head.py`, `files.py`, `crates.py`, `wait.py`, `q.py`. The dev leads' brief, `/data/d/briefs/v1.18-t01-common.md`, has them in a table. They are the trial's, unreviewed. S01 replaces them.
- **Never tried:** the relay with 28 hosts, and more than two hosts at once.

## Each pull request

1. **Read every file of the diff,** its tests as closely as its code: first of all what they end, delete or write (architect.md, "Reviewing a pull request").
2. **Your own checks on Linux:** `/data/d/briefs/v1.18/review.sh <pr> <head> <first run number> "<crates>"`.
3. **Your own Windows check,** through the relay, on hosts 32 to 34, of the card's "Windows check" list at that head (D238 T6). A dev lead's own runs do not count for it. Write its counts as a comment on the pull request that begins with `**Windows check` and names the full head.
4. **`/data/d/briefs/v1.18/merge.sh <pr> <head> <ticket>`** merges, compares `main`'s tree and moves the card to Ready For Review. It stops at the first fault.
5. **No pull request that changes `scripts/live/aws-age-check.py` or its lists merges** before v1.16's proof has been read (D239 P7).
6. Remove the worktree, and archive the dev lead's session, on Terry's word in the key.

**#0635 is the one that may not end as asked.** It looks for an unknown cause, with 2 hours for it. If it finds none, it delivers what it measured, and you bring that to Terry. It MUST NOT be called done.

## After the last merge

1. **The whole Windows check at `main`, ten times at once,** by S01's program: every crate, both lanes, the keeper's lane, the schemas and box/windows/tests. **This is the epic's done-when.** A failure is a new story of this epic.
2. The keeper sets up one new Windows host with `main`'s programs, since #0634 changes `install.ps1`, and runs the laptop's last look: give it the files that v1.18 changed.
3. Move #0623 to Ready For Review, end both milestones, and have the test hosts retired and AWS read for what is left of them.
4. The run record, `docs/runs/v1.18-t01.md`, and the next handoff.
5. **The install** waits for v1.16's epic to be in Completed. v1.17 is not installed either, so one install carries both (D239 L6).

## v1.16's proof

- The keeper runs it by itself, at 9:29am and 1:20pm on 2026-12-28. The second decides, with a real lease for a new throwaway project right after it. What each outcome means is the table in [handoff-v1.17.md](handoff-v1.17.md), "4. v1.16's proof".
- **On a pass** you move #0543 from Blocked to Ready For Review, take `v1.16` out of `scripts/milestones.json`, tell the keeper, and tell Terry in words that the lock is released.
- **NOBODY SIGNS IN TO AWS until then.**

## The Claude plan

At 9:22am on 2026-12-28 the weekly limit was 90% used, with its reset at 10:00am on 2026-12-29, and the month's usage credits 64% used. **Terry knows, and said to go on** ("I'm preppe dwith money for usage credits"). What a turn of this size uses was never measured. Read it with `get_usage` about once an hour, tell him when the credits pass 85%, and have every dev lead push early and often, since a stop would end them all at once.

## Who you talk to

- **"Agentspace Inception keeper (laptop)"** does everything that needs the laptop or AWS. `SendMessage` reaches it by that name.
- **Terry wants few lines, the answer first, ONE step or question a message,** and what he pastes in a code block of its own. Prices as a percent. Say what was not tested. Humor in conversation, never in a commit, a doc or a card.
- **After v1.18:** v1.19 #0639, v1.20 #0641, v1.21 #0644, v1.22 #0640, v1.23 #0615, v1.24 #0643, v1.25 #0614, v1.26 #0338, v1.27 #0626, v1.28 #0645, v1.29 #0337, v1.30 #0642 and v1.31 #0622, each blocking the next. The architect lays out each once the one before is in Completed (D241).
