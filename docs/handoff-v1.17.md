# v1.17 after its turn: what is left, for the keeper and for the architect

RFC 2119 keywords; the capitals are load-bearing. Written 2026-12-28 at 7:16am, by the architect who ran the turn. It stands alone. Times are Eastern. It replaces the handoff that began the turn, which is in git history.

## Where it stands

- **v1.17 is merged and not installed.** #0624 is db7d8f44 and #0625 is 1c087267. Both are in Ready For Review, and so is the epic, #0620. The record is [runs/v1.17-t01.md](runs/v1.17-t01.md), and the decisions are D234 to D236.
- **The architect's lease is dropped** on Terry's word ("Drop your lease once 1.17 lands via squash merge"), so agentspace's host is stopped. **Everything below up to the install is the keeper's,** on the laptop. Terry typed to it on 2026-12-28 that all guidance of the architect's is approved ahead of time.
- **v1.16 is not finished:** its proof (D216 L6) has two runs left today, and **NOBODY SIGNS IN TO AWS** until the second one has passed (D216 L7).

## The keeper's list, in this order

**1, 2 and 3 are done and passed by 7:42am, 2026-12-28** ([runs/v1.17-t01.md](runs/v1.17-t01.md), "After the merge"). What is left is 4 and 5. The architect is back since 7:48am that day, and holds the lock.

### 1. The live check, part 2 (D234 L4), as soon as `main` is built

Part 1 is done (6:53am): the installed programs made two fast disks, 64 GiB at 16,000 IOPS and 1,000 MiB/s by AWS's word, with a file of 100 MiB on each whose hash you have. The hosts are v117-0624-a1-raise (`linux/arm64`) and v117-0624-w1-raise (`windows/amd64`).

Build `main` at 1c087267 (`cargo xtask dist --release`) in a folder of its own. NEW is that folder's `agentspace.exe` and `agentspace-operator.exe`, OLD the installed ones.

1. **An old lease is still read.** OLD: a lease on each host with the lines of part 1. NEW: `lease get <id>` and `lease list --project <project>` MUST exit 0 and show `iops` 16000 and `mbps` 1000. Then release both.
2. **A raise keeps the speed, and a new disk is slow.** NEW, both at once, noting the seconds to `ready` (each is a full run, since the operator is another one):
   - `lease create --project v117-0624-a1-raise --platform linux/arm64 --size m --ttl 2h --disk 0625-old-speed:96 --disk 0625-new-speed:64 --wait`
   - `lease create --project v117-0624-w1-raise --platform windows/amd64 --size xl --ttl 2h --disk D:96 --disk E:64 --wait`
   - AWS MUST give the first disk of each 96 GiB, **16,000 and 1,000**, and the second 64 GiB, **3,000 and 125**. The host MUST show 96 GiB, and each file's SHA-256 MUST be the one of part 1.
   - Each `provision.log` MUST have no new `boot-disk` line.
3. **The refusals,** NEW, on `linux/arm64` and with `D:` on Windows. Each MUST make nothing:
   - `lease create ... --disk 0625-other-disk:64,iops=3000`: exit 2, `Disk '0625-other-disk:64,iops=3000' asks for a speed, and a disk has a size alone. Leave out what comes after the GiB, as in 'agentspace-git-repo:128'.`
   - `agentspace-operator disk -Host v117-0624-a1-raise -Platform linux/arm64 -Add 0625-other-disk -GiB 64 -Iops 3000`: exit 1, `agentspace: A disk has a size alone, so leave -Iops out.`
4. **A miss stops the install,** and goes to Terry with what was seen. **All passed:** write one comment on #0620 with the figures, release both leases, remove the four disks (`disk -Remove`, with `-DiscardWork` on Linux) and retire both hosts.

### 2. The laptop's last look (D211 R1, R2), by the Windows runner

At `main`, 1c087267, on the laptop, two at a time: `agentspace-cli`'s `isolation_guard`, and the operator files that counted as proof runs: test-unmet-host-provision-size, test-unmet-host-provision-failures, test-unmet-commands, test-lease-disks, test-disk, test-unmet-host-retire, test-unmet-platform-flag, test-unmet-host-commands-line and test-unmet-usage-help. A FAIL holds the install and goes to Terry. **Then turn the runner's Remote Control OFF and archive it:** it cannot be archived while it is on (Terry).

### 3. The test hosts end (D235)

`v0620-win-01` to `-24` are retired as soon as no list needs them, by 9:24am if nothing is running. Then read AWS once: no volume of any `v0620-win-*` or `v117-0624-*` host MAY be left.

### 4. v1.16's proof (D216 L6)

`py -3 scripts\live\aws-age-check.py` at 9:29am, and at 1:20pm, more than 28 hours after the sign-in of 9:07am, 2026-12-27. Right after the second, a real lease for a throwaway project with no host, to `ready`, then its retire.

| What the 1:20pm run says | What to do |
|---|---|
| Every call worked, the control was refused, and the lease was `ready` | **v1.16 is proved.** Tell Terry that, that the lock is released (this line is the architect's word for it, given ahead), and that #0543 is ready for him to move to Completed. Take `v1.16` out of `scripts/milestones.json`, push, and send `stop` for it |
| Every call worked, and the control was not refused | v1.16 works at 28 hours, but nothing shows that it is the new role that does it. The lock holds. Terry decides. The architect's advice: accept it, since what he needs is that the calls work, and card the unexplained control |
| A call was refused | It is a defect of v1.16, which stays open. The lock holds. Tell Terry which call |

### 5. The install (D234 L5 to L7), on the word Terry gave already

It waits until **#0543 is in Completed,** and 1 and 2 have passed, and no lease is `pending`.

1. Install `main`'s programs, compare the 8 hashes, restart the keeper program, and see it keep its holders. agentspace's own host is synced at its next start.
2. Read every volume once and lower each that is above 3,000 IOPS and 125 MiB/s, boot disks too. One that AWS refuses for its four changes in 24 hours is lowered the next day.
3. Tell each project's keeper that it is installed, and that `,iops=3000,mbps=125` leaves its lease line now. Xpired's, MDT's and CitiesSpire's want Terry's own word: ask him for one a message, with the paste from "The pastes", below.
4. In AGENTS.md, "Naming a data volume", take out the sentence that begins "Until v1.17's install", keep "Fast storage is local NVMe, from #0614 (D228)", and add v1.17's install to its bullets at the top.
5. Tell Terry that #0620 is installed, with what was not tested (below).

## The pastes, one a message

Xpired's keeper:

```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the Xpired disk line in AGENTS.md, then commit and push it to main.
```

mileagedollartracker's ("MDT Agentspace keeper"):

```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the lease line in AGENTS.md and docs/handoff-data-disk.md, then commit and push it to main.
```

CitiesSpire's ("Agentspace keeper setup"):

```text
When agentspace's architect says v1.17 is installed, take ,iops=3000,mbps=125 out of the disk lease line in AGENTS.md, docs/linux-host.md and any other file that holds it, then commit and push it to main.
```

swimcoach, mobileflow and personal-assistant need nothing of his, and in ItineraryWatch its architect makes the change.

## Not tested, said to Terry with the install

- A first set-up of a host with a GPU on a slow boot disk.
- A restart of a `linux/amd64` host with a slow boot disk. With a fast one it is 33 seconds.
- What a project's own build takes on a disk at the lower speed. One that finds it too slow says so with the time of one build (D230 X6).

## When the architect is back

- **Its lease** is `--resident --size m --memory 16`, with its data disk, which still has the name `D`. Between releases, on Terry's word, it gets the name `agentspace-git-repo`, and that ends the architect's session for good (D219 N7). A new session then starts from this file.
- **What is next:** v1.18 (#0623), tests that tell the truth. After it v1.19 #0639, v1.20 #0641, v1.21 #0644, v1.22 #0640, v1.23 #0615, v1.24 #0643, v1.25 #0614, v1.26 #0338, v1.27 #0626, v1.28 #0645, v1.29 #0337, v1.30 #0642 and v1.31 #0622, each blocking the next. The architect lays out each once the one before is in Completed (D241). It gets one more card from this turn, #0627, folded in: a desktop test that failed once and is not explained.
- **How a release is tested from now on:** [architect.md, "AWS resources that cut the time to production"](architect.md#aws-resources-that-cut-the-time-to-production) (D235).
- **The snapshots of the moves and of the old hosts stay** until Terry says that they MAY go: nine and ten of them.
- **Ready For Review waits on Terry:** v1.16's eleven stories, v1.17's two, the seven moves (#0577 to #0580, #0582 to #0584) and #0581.
- **Terry's, not urgent:** a GitHub token for each of ItineraryWatch, swimcoach, mobileflow, personal-assistant and mileagedollartracker, which run on his own sign-in (D181).
- **If the board answers 401** after the laptop restarted, the keeper restarts localswim on Terry's word and pushes the new token to the host.
