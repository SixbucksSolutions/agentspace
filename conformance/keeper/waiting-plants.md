# The plants of the waiting leases' cases

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of E1.20-T01-S03 (#0680; D252 A1, A2, A19): each is one fault of a keeper that
looks at the leases that wait, says in `attention.log` what needs a look, or releases a pending lease
that nobody touched ([keeper.md, Waiting leases](../../docs/keeper.md#waiting-leases),
[The attention log](../../docs/keeper.md#the-attention-log)). The conformance cases are in
`conformance/keeper/test-unmet-keeper-waiting.ps1`. Each check that a plant MUST fail names it, in
the form `(plant <tag>)` or `(plants <tag>, <tag>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own and `CARGO_BUILD_WARNINGS=allow`, and runs the
  case against that build.
- **Each plant is one patch in `conformance/keeper/plants/patches/`**, applied with `git apply` at
  the root of the extraction. The runner MUST stop with an error when it does not apply or changes
  no file.
- **A conformance plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's
  masked output: every check tagged with it fails, and none passes.

| Tag | Patch | The edit | Run, `test-unmet-keeper-waiting.ps1` | Fails there |
|---|---|---|---|---|
| `kw1-look-on-the-loop` | `kw1-look-on-the-loop.patch` | The first look is made on the loop's own thread, so a slow call holds up the passes | `-Case 'W[27]'` | W2's check of the passes, and W7's of the keeper's end |
| `kw2-said-again` | `kw2-said-again.patch` | A thing that is open is begun again at each look, and by each keeper | `-Case 'W[38]'` | The checks of W3's second and third keepers' lines, and W8's of the lines |
| `kw3-restart-forgets` | `kw3-restart-forgets.patch` | A keeper takes nothing from the lines that `attention.log` already holds | `-Case 'W3'` | The checks of W3's second and third keepers' lines |
| `kw4-waiting-at-14-minutes` | `kw4-waiting-at-14-minutes.patch` | A lease is said at 14 minutes | `-Case 'W[48]'` | W4's check that only the lease of 20 minutes has a line, and W8's of the lines |
| `kw5-ended-lease-asked` | `kw5-ended-lease-asked.patch` | A lease is asked for whatever its state | `-Case 'W[35]'` | The check of what W3's third keeper asks, and W5's of the gets |
| `kw6-young-pending-released` | `kw6-young-pending-released.patch` | A pending lease is released at 50 minutes | `-Case 'W6'` | Both checks of W6 |
| `kw7-pending-waits-for-status` | `kw7-pending-waits-for-status.patch` | A pending lease is released only when `status -All` gives a report | `-Case 'W6'` | Both checks of W6 |
| `kw8-no-over` | `kw8-no-over.patch` | No `over` line is ever written | `-Case 'W3'` | The check of W3's third keeper's lines |
| `kw9-stopped-host-said` | `kw9-stopped-host-said.patch` | A stopped host counts as running without a board | None | No case: `no-board` needs 15 minutes |
| `kw10-lease-not-read-again` | `kw10-lease-not-read-again.patch` | The lease state file is not read again before each `lease get`, so a lease that ended meanwhile is asked for | None | No case: a stand-in cannot write `leases.json` while a look runs |

## What the crate's tests show under each

Each was applied alone to a copy of the tree and run with `cargo test -p agentspace-keeper --lib`
on `linux/arm64`, and MUST fail at least the tests named.

| Tag | Tests that fail |
|---|---|
| `kw1-look-on-the-loop` | `waiting_tests::thread::a_hanging_call_holds_no_start_and_the_end_ends_it` and three more of `mod thread`. `watch_tests::a_hanging_lease_get_holds_nothing_of_the_loop` does not end under it, so the run MUST have a time limit |
| `kw2-said-again` | `attention_tests::a_thing_that_is_open_is_not_begun_again_whatever_its_reason`, `waiting_tests::a_waiting_lease_is_said_once_however_many_looks_follow`, `idle_tests::unreadable_is_said_once_at_15_minutes_and_over_once`, and 8 more |
| `kw3-restart-forgets` | `attention_tests::a_memory_read_back_says_nothing_twice_and_still_says_over`, `waiting_tests::a_keeper_started_again_says_nothing_twice_and_still_says_over`, `idle_tests::unreadable_is_not_said_again_by_a_second_keeper`, and 6 more |
| `kw4-waiting-at-14-minutes` | `waiting_tests::a_lease_that_has_waited_900_seconds_is_said` |
| `kw5-ended-lease-asked` | `waiting_tests::only_pending_leases_are_asked_for_in_the_files_order`, `waiting_tests::a_lease_that_ended_between_two_looks_is_not_asked_for_again`, and 4 more |
| `kw6-young-pending-released` | `idle_tests::untouched_a_pending_lease_is_kept_under_the_hour_and_released_at_it`, and 2 more |
| `kw7-pending-waits-for-status` | `idle_tests::untouched_a_pending_lease_goes_whatever_its_host_is`, `idle_tests::untouched_a_pending_lease_goes_beside_a_touched_ready_one`, and 4 more |
| `kw8-no-over` | `attention_tests::the_two_lines_are_exact`, `waiting_tests::a_waiting_lease_that_is_ready_or_has_ended_is_over`, and 11 more |
| `kw9-stopped-host-said` | `waiting_tests::a_stopped_host_is_never_said_to_have_no_board`, and 2 more |
| `kw10-lease-not-read-again` | `waiting_tests::a_lease_that_ended_between_two_gets_is_never_asked_for` |

## What the cases do not show

- **No case runs the real lease CLI.** The stand-in records the call and prints what the case
  scripted.
- **No case shows `no-board` or `unreadable`**, each of which needs 15 minutes. The crate's tests
  hold them over a clock that they move.
- **No case shows a lease that ends between two calls of one look**, a log that cannot be read or
  written, a torn line, a panic or a thread that cannot be started. The crate's tests hold them.
