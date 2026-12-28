# The architect's handoff after v1.16's build

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-27, evening, before the host was made smaller. It stands alone. Times are Eastern.

## Start here

1. **v1.16 (#0543) is built, merged and installed, and is NOT done.** All eleven stories are in Ready For Review. The programs of f1279a0b are on the laptop since 5:01pm, and every live check of D218 G8 passed. What is left is the proof that the AWS sign-in lasts, below.
2. **The architect holds the AWS sign-in as a lock** (D216 L7, Terry's words). Nobody signs in to AWS until the architect says, in words, to Terry and to the keeper, that it is released. It is released once the proof has passed.
3. **Terry's rules of the day** are in AGENTS.md and D213 to D227. In short: take your own calls as approved; bring him one thing at a time with a recommendation, in a few lines; never say that something works unless all of it was tested, and say what was not.
4. The running notes of 2026-12-27 are on the host, `/data/d/briefs/v1.16/notes.md`, outside the repository.

## The proof (D216 L6)

The keeper runs it on the laptop: `py -3 scripts\live\aws-age-check.py`, from 8e06bd39 or later, about 14 minutes. The sign-in is of 9:07am, 2026-12-27.

| When | What | State |
|---|---|---|
| 2:25pm and 3:04pm | Two rehearsals, at 5 and 6 hours | 49 of 49 calls worked in both. The second gave exit 0. They say nothing about age |
| 9:09pm, 2026-12-27 | 12 hours 2 minutes | **Exit 0, 50 of 50 calls worked, nothing left. Its control was not refused,** so it shows that each call works at that age and nothing about the role (D215 C3) |
| About 9:30am, 2026-12-28 | Over 24 hours | To run again, for a control that is refused |
| After 1:07pm, 2026-12-28 | Over 28 hours | To run. **This one decides** |
| The same hour | A real lease for a throwaway project with no host, to `ready`, then its retire | To run |

**When all have passed:** #0543 goes to Ready For Review, the `v1.16` milestone ends in `scripts/milestones.json`, the keeper sends `stop`, the lock is released in words, and the run record says what was seen. **A call that is refused at 28 hours is a story, and v1.16 stays open.**

## The seven moves to named data disks (D223)

- **All seven are done,** by 7:55pm Eastern, 2026-12-27, and their cards are in Ready For Review: #0577 ItineraryWatch, #0578 swimcoach, #0579 CitiesSpire, #0580 Xpired, #0582 mileagedollartracker, #0583 mobileflow, #0584 personal-assistant. Each has a new session in its new folder, `/data/<project>-git-repo/<checkout>`, that read its handoff, pushed, read the board and passed the project's tests, where it has any. What they showed is D223 B10 to B13.
- **Five of the hosts were then replaced whole, for a 12 GiB boot disk (D229),** from 8:23pm to 10:20pm the same evening. All five have passed every check on their new hosts, ItineraryWatch's last, at 10:40pm: every file proven by content, and each project's own tests as before the move. Boot disks went from 174 GiB in all, for the seven projects, to 84. The steps, with what a fresh reader found, are `/data/d/briefs/v1.16/replace-steps.md`.
- **What stays until Terry says otherwise:** the snapshots, nine of the moves and ten of the five old hosts. The old folders went with the old hosts and are in those snapshots. No connection name changed. No build disk was made (B11).
- **Their lease lines give `iops=3000,mbps=125`, which v1.17 refuses** (D227 W6): every project's keeper MUST change its line to the size alone before that install.
- A resize of CitiesSpire's host hung after the move, since AWS did not start it: #0621.

## The morning of 2026-12-28

Terry, 10:25pm the evening before: "finish the host rebuidls and then drop all leases we'll be done for the night". So every host is stopped, the architect's too, and its lease is taken again by the keeper: `--resident --size m --memory 16 --label architect --ttl 24h`. Then, in this order:
1. **The proof at about 9:30am,** and the deciding one after 1:07pm (the table above). Nobody signs in to AWS before that. **Neither runs by itself:** Terry had the keeper stop all its background tasks at about 11:17pm on 2026-12-27, its 9:30am timer among them, so the keeper MUST start the 9:30am run when its session is next used, and MUST tell him that it is due.
2. **Terry signs Codex in on every host** (D229 H9, H10), and Claude where it is signed out: `uv run scripts\sign-in-hosts.py` on the laptop, with the hosts up. It has only met stand-ins, so `--check` first.
3. **Each project's new session** is started on his word, typed at the laptop, one project at a time. The old ones do not open.
4. **A GitHub token for each of five projects** (D181): ItineraryWatch, swimcoach, mobileflow, personal-assistant and mileagedollartracker run on his own sign-in, copied from the old host. Not urgent.
5. **He says whether the snapshots MAY go,** once each project has worked a day on its new host.

**He wants one step a message** ("One baby step per turn"), and every keeper has Remote Control on, so the architect reaches each directly.

## The scope ahead

None is laid out, and none MAY be until Terry says so.

| Release | Card | What |
|---|---|---|
| v1.17 | #0620 | Every EBS disk, boot and data, at AWS's lowest speed (D227 W5, W6). Restarts were measured on 2026-12-27 and do not care about it, on either system. **It begins with a gate:** a first Windows set-up without v1.16's raise, no more than 10% slower. Until its install v1.16 raises every host's boot disk at its next full set-up, stopped or not about $50 a month for a Linux host |
| v1.18 | #0614 | Storage as cheap as it can be while a host is stopped, and what a project asks for at each lease (D224 T6). Fast storage is a machine with local NVMe, never faster EBS (D228). #0619 is settled first: proof of life against expiration |
| v1.19 | #0615 | Several hosts a project, each named for why it exists (D225) |
| v1.20, v1.21 | #0337, #0338 | As their cards say |
| Loose | #0612, #0613, #0616 (P5), #0617, #0618 (P5) | Kills by a bare number; a missing schema; scripts to Python; Windows tests that cannot pass on a test host; saving an expired lease's disks. #0563 is still in Backlog and SHOULD be offered for v1.17 |

## For the next release's layout

- **Main host `2xl`, and the Windows test hosts from the first minute,** one to build for each pull request and the rest for conformance files. 64 vCPUs were idle most of the day, and the wait was for Windows (D221 Z7, D211 R9).
- A Linux lease names its memory now: a turn's host as `--size 2xl --memory 256`, and the architect's own as `--resident --size m --memory 16`.
- **A host made anew needs by hand:** PowerShell 7 (until #0616), shellcheck, the Rust target x86_64-pc-windows-msvc, git's identity in the checkout.
- **Messages:** to a busy session on the same host, send to its name as `ListAgents` prints it; a message to a `local_` ID waits for its turn's end. Remote Control on a session keeps it from being archived: turn it off first.

## Not done yet

- Both of v1.16's run records are written: [T01](runs/v1.16-t01.md) and [T02](runs/v1.16-t02.md). The logs are in `/data/d/keep/v1.16-runs-2026-12-27.tar.zst`.
- agentspace's own disk is still `D`, at `/data/d`. It MUST become `agentspace-git-repo` (D219 N7), on Terry's word, at a quiet time. **That ends the architect's own session for good,** since its folder is there (D223 B10): the handoff is written first, and a new architect starts in the new folder.
