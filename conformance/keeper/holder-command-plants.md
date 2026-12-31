# The plants of the holder command cases

RFC 2119 keywords; the capitals are load-bearing.

These are the three plants of the holder command's cases (E1.12-T02-S01, #0504; D189 H1 and H2): a
keeper that starts a holder without `-o ConnectTimeout=120`, one whose matcher refuses the earlier
form, and one whose matcher takes any value of `ConnectTimeout`
([keeper.md, The holder command](../../docs/keeper.md#the-holder-command)). The cases are in
`conformance/keeper/test-keeper.ps1`. Each check that a plant MUST fail names it, in the form
`(plant <tag>)`.

- **A plant is a test asset. It MUST NOT be applied to a build that ships**, nor to a worktree: the
  runner applies it to a copy of the tree (a `git archive` extract outside every worktree), builds
  the keeper with a `CARGO_TARGET_DIR` of its own, and runs the case against that build.
- **Each plant is one patch in `conformance/keeper/plants/patches/`**, applied with `git apply` at the root of
  the extraction. The runner MUST stop with an error when it does not apply or changes no file.
- **A conformance plant's verdict MUST be read with `scripts\plant-verdict.ps1`** from the run's
  masked output: every check tagged with it fails, and none passes.

| Tag | Patch | The edit | Run | Fails |
|---|---|---|---|---|
| `hc1-no-connect-timeout` | `hc1-no-connect-timeout.patch` | The command a pass starts leaves out `-o ConnectTimeout=120` | `-Case 'Start'`, then `-Case 'Watch: a keeper replaces*'` | The check of the started holder's whole command line in `Start`, and the check of the holder started after the earlier one ends |
| `hc2-old-form-refused` | `hc2-old-form-refused.patch` | The matcher refuses the earlier form | `-Case '*earlier command'` | The kept line of `Keep`, the holder gone and the stopped line of `Stop on release`, and the first pass's stop of the watching keeper, each of the case under the earlier command |
| `hc3-any-timeout` | `hc3-any-timeout.patch` | The matcher takes any value of `ConnectTimeout` | `cargo test --no-fail-fast -p agentspace-keeper-files -p agentspace-keeper` | `another_value_of_the_connect_timeout_does_not_match` and `the_self_check_passes`, among others of agentspace-keeper-files, and agentspace-keeper's `a_process_with_another_connect_timeout_is_not_the_holder`. No conformance check |

## What hc2 and hc3 show

**The matcher checks itself at the start of every pass**
([keeper.md, The holder command](../../docs/keeper.md#the-holder-command)), and its cases include the
earlier form and another value of `ConnectTimeout`. So under hc2 and under hc3 the matcher fails its
own check, and every pass of the built keeper logs `failed`, exits 1, and starts, keeps and stops
nothing.

- **hc2's tagged checks fail for that reason.** They show that the planted build neither keeps nor
  stops a holder under the earlier form. They do not show what a keeper that refused the form, and
  passed its own check, would do: leave the holder running, untracked, and start another.
- **hc3 has no conformance check.** A keeper's process shows the same `failed` pass for it as for any
  matcher that fails its own check, so no check of a conformance run tells it apart, and none is
  tagged with it. The crate's tests name it.
- **The crates' tests catch hc2 as well.** In agentspace-keeper-files,
  `a_holder_started_without_the_connect_timeout_matches` and `the_self_check_passes`, among others,
  MUST fail under it.
- **agentspace-keeper's own tests show what each keeper would do**, since their matcher's self-check
  always passes. Under hc2, `a_watch_replaces_an_earlier_holder_after_grace` and
  `a_single_pass_keeps_an_earlier_holder_until_expiry` MUST fail. Under hc3,
  `a_process_with_another_connect_timeout_is_not_the_holder` MUST fail.

## Host identity on the request forward

The separate Rust plant `hl1-same-host.patch` makes both listeners pass the same caller
to the CLI (#0731). Its isolated build MUST fail
`cargo test -p agentspace-line --test requests each_port_prepends_its_own_name_and_passes_all_words_unchanged`
on the caller's name. It has no PowerShell case.
