# The plants of the board's connection that never starts a host

RFC 2119 keywords; the capitals are load-bearing.

These are the plants of E1.20-T01-S04's keeper cases (#0681; D252 A10, #0563): six faults of a keeper, or of its
launcher, that lets the board's connection start a host, or that treats a host that is not running as a failure
([keeper.md, A host that is not running](../../docs/keeper.md#a-host-that-is-not-running)). They are of
`conformance/keeper/test-holder-no-start.ps1`. Each check that a plant MUST fail names it, in the form `(plant <tag>)` or
`(plants <tag>, <tag>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the case against that build.
- **Each plant is one patch in `conformance/keeper/plants/patches/`**, applied with `git apply` at the root of
  the extraction. The runner MUST stop with an error when it does not apply or changes no file.
- **A conformance plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's
  masked output: every check tagged with it fails, and none passes. A case that ends at a failed check prints none of
  its later checks.

| Tag | Patch | The edit | Run | Fails |
|---|---|---|---|---|
| `nb1-env-missing` | `nb1-env-missing.patch` | The launcher's block has no `AGENTSPACE_NO_START`: a value of the logon environment is taken out, and none is put in | `test-holder-no-start.ps1 -Case 'N[12]'` | The two checks of N1, and the variable's check of each arm of N2 |
| `nb2-refusal-is-failure` | `nb2-refusal-is-failure.patch` | The ProxyCommand's words are never found in a holder's log, so a refused holder is a fast failure as any other | `test-holder-no-start.ps1 -Case 'N[2-6]'` | The first `waiting` check of N2 (each arm) to N6. A case ends there |
| `nb3-refusal-gets-grace` | `nb3-refusal-gets-grace.patch` | Every refused holder's end sets the release grace, with its line, beside the one `waiting` line | `test-holder-no-start.ps1 -Case 'N2'` | The checks of the tries, of the waits between them and of the hold-off lines, in each arm |
| `nb4-line-each-try` | `nb4-line-each-try.patch` | Every refusal writes the `waiting` line | `test-holder-no-start.ps1 -Case 'N[2346]'` | The two line checks of each arm of N2, the last two checks of the wait's end in N3 and N4, the last check of N4, and N6's check of the lines after the release |
| `nb5-started-unsaid` | `nb5-started-unsaid.patch` | The look that finds the holder alive ends the wait and logs no `started` line | `test-holder-no-start.ps1 -Case 'N[34]'` | The `started` check of N3 and N4. A case ends there |
| `nb6-wait-never-ends` | `nb6-wait-never-ends.patch` | Nothing ends a wait: not a holder seen alive, not one that ended or a start that failed for another reason, and not the end of the last ready lease | `test-holder-no-start.ps1 -Case 'N[3-6]'` | The `started` check of N3 and N4, N5's check of the backoff, and N6's check of the later lease |

**`nb1-env-missing` also fails `test-holder-environment.ps1`'s check of the `AGENTSPACE_` names**, which has no tag.

## The crate tests that fail on each

Tried on the EC2 host on 2026-12-30, each plant in a copy of its own, with `cargo test --lib` of `agentspace-keeper` and
`agentspace-launch`. Each also passes `cargo check --target x86_64-pc-windows-msvc`.

| Tag | Tests that failed | One of them |
|---|---|---|
| `nb1-env-missing` | 7, of `environment` | `the_variable_is_added_in_its_place_and_every_other_entry_stays` |
| `nb2-refusal-is-failure` | 11, of `log` and `watch_tests` | `a_wait_leaves_the_count_of_fast_failures_as_it_was` |
| `nb3-refusal-gets-grace` | 10, of `watch_tests` | `a_host_that_is_not_running_is_tried_at_every_pass_until_it_is_up` |
| `nb4-line-each-try` | 7, of `watch_tests` | `a_holder_refused_at_once_is_the_same_wait` |
| `nb5-started-unsaid` | 3, of `watch_tests` | `a_host_that_is_not_running_is_tried_at_every_pass_until_it_is_up` |
| `nb6-wait-never-ends` | 7, of `watch` and `watch_tests` | `a_try_that_fails_otherwise_ends_the_wait` |

## What is not shown

- **No plant has been run against the conformance cases**, which run only on Windows.
- **No case runs the real ssh or the real ProxyCommand.** The stand-in prints the ProxyCommand's line, and a test of the
  keeper crate holds the keeper's words and the ProxyCommand's line together.
