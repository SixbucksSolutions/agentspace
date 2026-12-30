# From a new PowerShell release to the laptop

RFC 2119 keywords are binding. D254 and D255 H11 govern each move, including a rollback.

1. **Choose the release.** The keeper MUST follow `uv run scripts/watch-versions.py` on the laptop.
   Its daily check reports a new release once. Until 7.8 is generally available, the architect MUST
   take stable 7.7 patches. At 7.8 the architect MUST verify Microsoft's LTS designation. From then
   on only the latest stable LTS line qualifies. A release MUST be at least three days old unless
   it fixes a security fault.
2. **Get Terry's word once for this version.** The architect MUST put the version, host plan,
   retirement and install on a Needs Terry card with the [approval text](handoff-v1.0-keeper.md#when-a-new-powershell-is-ready) in a code block. This preview
   on agentspace's EC2 host starts nothing. `--gpu` adds one L4 host and MAY be left out.

   ```
   uv run scripts/live/rehearse-powershell.py --dry-run --commit HEAD --card <card> --hosts <numbers> --gpu
   ```

3. **Prepare the pin.** In a clean branch from current `main`, the lead MUST run the command below.
   It compares GitHub's digest with the release's checksum list for the Windows x64 zip. A missing
   zip or a disagreement stops the move. The lead MAY add `--security` only for a security fix,
   or `--back` to return to a known good patch. The lead MUST review the diff, commit, run
   `uv run check.py`, push and open a pull request. The scratch move to 7.7.0 for #0702 MUST NOT merge.

   ```
   uv run scripts/move-powershell.py <version>
   ```

4. **Rehearse that pushed commit.** The keeper MUST start the [new-host relay](new-host-times.md)
   with this command's support for marked hosts and live sync, and set up dedicated test hosts and
   the [Windows fleet relay](windows-tests.md). The architect MUST use the approved four-digit card
   and fleet numbers. Only the fleet takes `--spool`. The other relay uses `~/.new-hosts`.
   The report file MUST be new. The architect MAY add `--gpu` if approved.

   ```
   agentspace-touch -- uv run scripts/live/rehearse-powershell.py --commit <sha> --card <card> --hosts <numbers> --spool <fleet-spool> --out rehearsal.md
   ```

   Two new Windows hosts per commit start together. The candidate's median time to ready MUST be
   within 10% of main's or faster. A fifth host takes a live sync, warns once and keeps running its
   old version until a stop and start. Both profiles, settings and two files on D: MUST keep their
   hashes. The old folder MUST be gone. In parallel the fleet runs the whole check twice, comparing
   every file part and Rust program against main. The command retires its new hosts and puts the
   fleet to sleep. On an interruption or unconfirmed cleanup the keeper MUST check both relays,
   retire any of this run's remaining hosts and confirm sleep.
5. **Read the last line and attach the page to the pull request.** Only `MAY GO IN` (exit 0) passes.
   `MUST NOT GO IN` means a failed check (1) or missing evidence (2). The architect MUST resolve
   every reason and rerun the command before merging. The Windows check MUST include a pass
   of `box/windows/tests/test-agentspace-files.ps1`. A changed pin needs a fresh run.
6. **Move the laptop last.** After review, merge and the approved install, Windows hosts take the
   change at setup or at their next start after sync. The keeper MUST confirm that a new host
   reaches `ready` with the pin and follow the [keeper handoff](handoff-v1.0-keeper.md#when-a-new-powershell-is-ready)
   for `box/windows/powershell-7.ps1 -Next -Laptop` with Terry's admin click. The keeper MUST
   leave the laptop running and verify the version by full path after Terry's next restart.
   A rollback goes through the same steps.
