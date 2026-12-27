# agentspace decisions

RFC 2119 keywords; the capitals are load-bearing.

**Every design decision about the lease API, numbered so cards and docs can cite it.** A decision
is never deleted: when one changes, its status says what replaced it and why. The roadmap that
these decisions serve is in [roadmap.md](roadmap.md).

**Statuses:**
- **Decided** holds for the MVP and after it.
- **MVP only** holds for the MVP and names what replaces it later.
- **Replaced** is a decision that a later decision has replaced. It names the decision that
  replaced it, and it no longer binds; its text stays as history.
- **Direction** is where things are headed, binding on design now, and built later.
- **A Direction becomes Decided once it is built**, and its status says where (D30).
- **Open** questions are listed at the end, each with the card that settles it.

**MVP only and Replaced differ in what has taken its place.**
- **A decision is MVP only while its replacement is still to be built:** a card or a release,
  such as #0011 or v0.08. It still describes today's prototype until that lands.
- **A decision is Replaced once a later decision has taken its place.** D18 began as MVP only,
  and became Replaced when D28 replaced it, so its opening still reads "MVP only. Replaced by
  D28" and its status is Replaced. A Replaced decision MAY still describe the prototype until its
  replacement is built (D18).
- **A decision replaced only in part keeps the status of the part that stands**, and its status
  says in a few words what the later decision replaced, naming it (D14, for one).
- **A decision that is MVP only in part is Decided for the rest**, and its status says which part
  and what replaces or revisits it (D24).

**Every decision MUST have exactly one status**, in the first bold text of its header block,
directly under its heading. Where its opening does not state one plainly, a line
`**Status: ...**` at the top of the block does, and that line governs. The index below MUST match
the headers exactly: the status word for a decision with no such line, and for one with it, the
line's text after `Status:`, without its full stop.

## Index

**One line per decision, in numeric order:** number, title and status. D17 sits under
"Keys" at the end of the file, and is listed here in its numeric place.

- [D1. Clients never know the backend](#d1-clients-never-know-the-backend): Decided
- [D2. The unit is a lease](#d2-the-unit-is-a-lease): Decided
- [D3. SSH credential per agent, isolation per project](#d3-ssh-credential-per-agent-isolation-per-project): Decided; its isolation half was replaced by D25
- [D4. Platform as `os/arch`; software as a named profile; no distro field](#d4-platform-as-osarch-software-as-a-named-profile-no-distro-field): Direction
- [D5. An unmet request is unsatisfiable, never quietly downgraded](#d5-an-unmet-request-is-unsatisfiable-never-quietly-downgraded): Decided
- [D6. Drivers place leases, not hosts](#d6-drivers-place-leases-not-hosts): Direction; narrowed by D25 to one project per host
- [D7. SSH access through short-lived certificates from an agentspace CA](#d7-ssh-access-through-short-lived-certificates-from-an-agentspace-ca): Decided
- [D8. The MVP control plane is a CLI on the laptop](#d8-the-mvp-control-plane-is-a-cli-on-the-laptop): MVP only; replaced by card #0011
- [D9. Reachability belongs to the driver](#d9-reachability-belongs-to-the-driver): Decided
- [D10. Releasing a lease does not revoke its certificate](#d10-releasing-a-lease-does-not-revoke-its-certificate): MVP only; replaced by card #0010, which D181 moved to v1.13, now v1.18 (#0338)
- [D11. Today's idle stop stays](#d11-todays-idle-stop-stays): MVP only; replaced by v0.08 (#0048), as D56 and D57 design
- [D12. Board access is unchanged](#d12-board-access-is-unchanged): MVP only; replaced by card #0008, and its hand-run holder by D30
- [D13. arm64 is the default platform](#d13-arm64-is-the-default-platform): Decided
- [D14. Roadmap horizons, epics before stories](#d14-roadmap-horizons-epics-before-stories): Decided; its horizons were replaced by D26, and its story names for releases by D29
- [D15. Staffing: one implementer and one reviewer per story, models by blast radius](#d15-staffing-one-implementer-and-one-reviewer-per-story-models-by-blast-radius): Decided; for release stories its one implementer and one reviewer were replaced by D31
- [D16. Roles: architect, dev lead per turn, subagents per story](#d16-roles-architect-dev-lead-per-turn-subagents-per-story): Decided
- [D17. The CA key lives on the laptop, owner-only and without a passphrase](#d17-the-ca-key-lives-on-the-laptop-owner-only-and-without-a-passphrase): MVP only; replaced by card #0011, and its location by D21
- [D18. The lease CLI is PowerShell 7](#d18-the-lease-cli-is-powershell-7): Replaced by D28
- [D19. The MVP's bar is the happy path](#d19-the-mvps-bar-is-the-happy-path): Decided; its happy-path bar for stories and reviews is MVP only, and D34 carries the hardening it deferred into v0.04's specs
- [D20. The clean-room team gets specs and vision, never the prototype's code](#d20-the-clean-room-team-gets-specs-and-vision-never-the-prototypes-code): Decided
- [D21. Laptop state lives in %USERPROFILE%\.agentspace, never in AppData](#d21-laptop-state-lives-in-userprofileagentspace-never-in-appdata): Decided
- [D22. The architect keeps a 10-minute watchdog on each dev lead](#d22-the-architect-keeps-a-10-minute-watchdog-on-each-dev-lead): Decided
- [D23. The architect is Terry's proxy](#d23-the-architect-is-terrys-proxy): Decided
- [D24. A lease's TTL is 8 hours by default, at least 1 minute and at most 24 hours](#d24-a-leases-ttl-is-8-hours-by-default-at-least-1-minute-and-at-most-24-hours): Decided; its maximum is MVP only, and card #0010 revisits it
- [D25. One host per project](#d25-one-host-per-project): Direction
- [D26. Releases from v0.01 to v1.0, one epic each](#d26-releases-from-v001-to-v10-one-epic-each): Decided
- [D27. A host is sized by concurrency, never by model or effort](#d27-a-host-is-sized-by-concurrency-never-by-model-or-effort): Direction
- [D28. agentspace is Rust by v0.06; PowerShell was the prototype's](#d28-agentspace-is-rust-by-v006-powershell-was-the-prototypes): Decided
- [D29. A release's stories are `EX.YY-Tnn-Smm`, named for their turn](#d29-a-releases-stories-are-exyy-tnn-smm-named-for-their-turn): Decided
- [D30. A keeper on the laptop holds the board's forwards](#d30-a-keeper-on-the-laptop-holds-the-boards-forwards): Decided; built in v0.02
- [D31. Each story's card names every subagent, run in parallel where reasonable](#d31-each-storys-card-names-every-subagent-run-in-parallel-where-reasonable): Decided
- [D32. A lease's box runs in the laptop's time zone](#d32-a-leases-box-runs-in-the-laptops-time-zone): Decided
- [D33. v0.03 measures each agent session's process tree, split into the session and its tool calls](#d33-v003-measures-each-agent-sessions-process-tree-split-into-the-session-and-its-tool-calls): Decided
- [D34. v0.04's spec package: one reference per interface, and a conformance suite kept apart from the prototype](#d34-v004s-spec-package-one-reference-per-interface-and-a-conformance-suite-kept-apart-from-the-prototype): Decided
- [D35. The keeper's contract, settled in the clean-room review](#d35-the-keepers-contract-settled-in-the-clean-room-review): Decided
- [D36. The operator never reports a false success](#d36-the-operator-never-reports-a-false-success): Decided
- [D37. The rewrite is seven files in one install folder, and carries what the checkout held](#d37-the-rewrite-is-seven-files-in-one-install-folder-and-carries-what-the-checkout-held): Decided
- [D38. v0.05 builds the lease CLI as a Cargo workspace of one crate per area, and cuts over by install](#d38-v005-builds-the-lease-cli-as-a-cargo-workspace-of-one-crate-per-area-and-cuts-over-by-install): Decided
- [D39. Until v0.09, the box is sized by hand for each use: M class, a vCPU per agent](#d39-until-v009-the-box-is-sized-by-hand-for-each-use-m-class-a-vcpu-per-agent): Replaced by D65 to D69, on v0.09's install, 2026-11-24
- [D40. By v1.0, agentspace's own files are JSON where feasible](#d40-by-v10-agentspaces-own-files-are-json-where-feasible): Direction, Terry, 2026-11-19, to be met by v1.0 (#0053)
- [D41. v0.06 cuts over on the laptop with no lease ready, and Terry's yes for each change to his configuration](#d41-v006-cuts-over-on-the-laptop-with-no-lease-ready-and-terrys-yes-for-each-change-to-his-configuration): Decided; step 8 changed by D42
- [D42. v0.06 builds the operator and the keeper as crates around two pinned boundaries, in six turns](#d42-v006-builds-the-operator-and-the-keeper-as-crates-around-two-pinned-boundaries-in-six-turns): Decided
- [D43. Today's box becomes swimcoach's host, and agentspace is the second project](#d43-todays-box-becomes-swimcoachs-host-and-agentspace-is-the-second-project): Decided
- [D44. A host is a CloudFormation stack of its own, from the one template](#d44-a-host-is-a-cloudformation-stack-of-its-own-from-the-one-template): Decided
- [D45. The laptop keeps which host serves which project, in `hosts.json`](#d45-the-laptop-keeps-which-host-serves-which-project-in-hostsjson): Decided
- [D46. A new host gets its software from `box/system` and a bootstrap, never an image, in v0.07](#d46-a-new-host-gets-its-software-from-boxsystem-and-a-bootstrap-never-an-image-in-v007): Decided
- [D47. The operator reaches every host with its own certificate, and keeps each host's key under its own name](#d47-the-operator-reaches-every-host-with-its-own-certificate-and-keeps-each-hosts-key-under-its-own-name): Decided
- [D48. A lease for a project with no host answers `pending`, and a run that outlives the call makes the host](#d48-a-lease-for-a-project-with-no-host-answers-pending-and-a-run-that-outlives-the-call-makes-the-host): Decided
- [D49. The operator's commands name a host, and without one act on today's box](#d49-the-operators-commands-name-a-host-and-without-one-act-on-todays-box): Decided
- [D50. One holder per host, one push stamp per host, one CA for every host](#d50-one-holder-per-host-one-push-stamp-per-host-one-ca-for-every-host): Decided
- [D51. Until v0.08, every host a turn starts is stopped at its close](#d51-until-v008-every-host-a-turn-starts-is-stopped-at-its-close): Decided
- [D52. Sign-ins and the checkout on a new host are by hand, once, by a written procedure](#d52-sign-ins-and-the-checkout-on-a-new-host-are-by-hand-once-by-a-written-procedure): Decided
- [D53. v0.07's done-when is shown by live checks, with Terry's yes for their instance hours](#d53-v007s-done-when-is-shown-by-live-checks-with-terrys-yes-for-their-instance-hours): Decided
- [D54. A host is made only for a project Terry has named](#d54-a-host-is-made-only-for-a-project-terry-has-named): Decided
- [D55. v0.07 is twenty stories in six turns: specs, foundations, programs, conformance, live](#d55-v007-is-twenty-stories-in-six-turns-specs-foundations-programs-conformance-live): Decided
- [D56. A host runs only while its project holds a live lease; the laptop's guard stops it otherwise](#d56-a-host-runs-only-while-its-project-holds-a-live-lease-the-laptops-guard-stops-it-otherwise): Decided
- [D57. A host bounds itself by its lease horizon while the laptop is away](#d57-a-host-bounds-itself-by-its-lease-horizon-while-the-laptop-is-away): Decided
- [D58. The CloudWatch backstop stays, lengthened from 3 hours to 24](#d58-the-cloudwatch-backstop-stays-lengthened-from-3-hours-to-24): Decided
- [D59. A release ends the lease's own connections on the laptop](#d59-a-release-ends-the-leases-own-connections-on-the-laptop): Decided
- [D60. `status -All` is the one command that lists every host with its live leases](#d60-status--all-is-the-one-command-that-lists-every-host-with-its-live-leases): Decided
- [D61. v0.08 carries #0163, #0164, #0166 and #0167](#d61-v008-carries-0163-0164-0166-and-0167): Decided
- [D62. v0.08's done-when is shown by live checks on both hosts, with Terry's yes for their instance hours](#d62-v008s-done-when-is-shown-by-live-checks-on-both-hosts-with-terrys-yes-for-their-instance-hours): Decided
- [D63. v0.08 is twenty-one stories in six turns: specs, foundations, programs, conformance, live](#d63-v008-is-twenty-one-stories-in-six-turns-specs-foundations-programs-conformance-live): Decided
- [D64. v0.06-T01's whole-turn record meets #0049's re-measurement for the host; the per-agent split is owed to v0.10](#d64-v006-t01s-whole-turn-record-meets-0049s-re-measurement-for-the-host-the-per-agent-split-is-owed-to-v010): Decided
- [D65. Four sizes, `s` to `xl`, on the `m9g` ladder; `m` stays the default and today's host](#d65-four-sizes-s-to-xl-on-the-m9g-ladder-m-stays-the-default-and-todays-host): Decided
- [D66. A host is resized only while no ready lease holds it; a lease its host already meets is placed at once](#d66-a-host-is-resized-only-while-no-ready-lease-holds-it-a-lease-its-host-already-meets-is-placed-at-once): Decided
- [D67. The stack holds a host's instance type, the host registry records it, and the size-to-type map is the EC2 driver's](#d67-the-stack-holds-a-hosts-instance-type-the-host-registry-records-it-and-the-size-to-type-map-is-the-ec2-drivers): Decided
- [D68. A resize is the provisioning run, given the instance type; the guard and the idle check meet it as they meet a provisioning run](#d68-a-resize-is-the-provisioning-run-given-the-instance-type-the-guard-and-the-idle-check-meet-it-as-they-meet-a-provisioning-run): Decided
- [D69. D39 ends with v0.09: the architect picks a turn's size by Terry's per-agent rule, and asks for it through the lease](#d69-d39-ends-with-v009-the-architect-picks-a-turns-size-by-terrys-per-agent-rule-and-asks-for-it-through-the-lease): Decided
- [D70. v0.09's done-when is shown by live checks on agentspace's host, with Terry's yes for their instance hours](#d70-v009s-done-when-is-shown-by-live-checks-on-agentspaces-host-with-terrys-yes-for-their-instance-hours): Decided
- [D71. v0.09 is twelve stories in five turns: specs, foundations, programs, conformance, live](#d71-v009-is-twelve-stories-in-five-turns-specs-foundations-programs-conformance-live): Decided
- [D72. The open defect and hardening cards land before v1.0, folded into the epics that carry them](#d72-the-open-defect-and-hardening-cards-land-before-v10-folded-into-the-epics-that-carry-them): Decided
- [D73. A plan is sized at half a vCPU and 2 GiB for each agent working at once](#d73-a-plan-is-sized-at-half-a-vcpu-and-2-gib-for-each-agent-working-at-once): Decided
- [D74. The plan document: turns, stories and subagents, with each story's peak counted from its starts](#d74-the-plan-document-turns-stories-and-subagents-with-each-storys-peak-counted-from-its-starts): Decided
- [D75. `create --plan <file>` picks the size, prints `sized_for`, and answers `plan_too_large` for a plan no size holds](#d75-create---plan-file-picks-the-size-prints-sized_for-and-answers-plan_too_large-for-a-plan-no-size-holds): Decided
- [D76. Contract v1 adds to v0, and a lease made without a plan prints as it did in v0](#d76-contract-v1-adds-to-v0-and-a-lease-made-without-a-plan-prints-as-it-did-in-v0): Decided
- [D77. A run is due at once after a run that succeeded; D48's 5-minute spacing is for retries](#d77-a-run-is-due-at-once-after-a-run-that-succeeded-d48s-5-minute-spacing-is-for-retries): Decided
- [D78. #0195: the idle check counts a Session Manager session only while it carries a live sshd connection or a shell; built in v0.12](#d78-0195-the-idle-check-counts-a-session-manager-session-only-while-it-carries-a-live-sshd-connection-or-a-shell-built-in-v012): Decided
- [D79. v0.10 carries its folded-in work in a hardening story first and with the driver work](#d79-v010-carries-its-folded-in-work-in-a-hardening-story-first-and-with-the-driver-work): Decided
- [D80. v0.10's done-when is shown by conformance and by a live check that starts no instance](#d80-v010s-done-when-is-shown-by-conformance-and-by-a-live-check-that-starts-no-instance): Decided
- [D81. v0.10 is fourteen stories in five turns: specs, foundations and hardening, programs, conformance, install](#d81-v010-is-fourteen-stories-in-five-turns-specs-foundations-and-hardening-programs-conformance-install): Decided
- [D82. v0.10's three follow-up cards are folded into v0.11 and v0.12](#d82-v010s-three-follow-up-cards-are-folded-into-v011-and-v012): Decided
- [D83. An epic carries its plan as one fenced `agentspace-plan` block in its description, holding exactly a plan document](#d83-an-epic-carries-its-plan-as-one-fenced-agentspace-plan-block-in-its-description-holding-exactly-a-plan-document): Decided
- [D84. `--turn` names the turn a lease is for; without it, the plan's busiest turn](#d84---turn-names-the-turn-a-lease-is-for-without-it-the-plans-busiest-turn): Decided
- [D85. A turn MAY carry `budget_minutes`, and a plan lease's TTL is its turn's budget and half again](#d85-a-turn-may-carry-budget_minutes-and-a-plan-leases-ttl-is-its-turns-budget-and-half-again): Decided
- [D86. `create --board <id> --epic <ticket>` reads the epic's plan from the board, and only reads](#d86-create---board-id---epic-ticket-reads-the-epics-plan-from-the-board-and-only-reads): Decided
- [D87. Contract v2: the new flags and their error fields; every command line without them prints what v1 printed](#d87-contract-v2-the-new-flags-and-their-error-fields-every-command-line-without-them-prints-what-v1-printed): Decided
- [D88. v0.11's done-when is shown by conformance against a stand-in board and a live check that starts no instance](#d88-v011s-done-when-is-shown-by-conformance-against-a-stand-in-board-and-a-live-check-that-starts-no-instance): Decided
- [D89. v0.11 is twelve stories in five turns: specs, foundations and #0229, the CLI, conformance, install](#d89-v011-is-twelve-stories-in-five-turns-specs-foundations-and-0229-the-cli-conformance-install): Decided
- [D90. #0244 is folded into v0.12](#d90-0244-is-folded-into-v012): Decided
- [D91. A host per project and platform](#d91-a-host-per-project-and-platform): Decided
- [D92. A plan names no platform in v0.12; `--platform` applies to a plan lease as to any](#d92-a-plan-names-no-platform-in-v012---platform-applies-to-a-plan-lease-as-to-any): Decided
- [D93. Contract v2 holds for v0.12: supporting two platforms and a profile, with each platform's default profile, is not a new version](#d93-contract-v2-holds-for-v012-supporting-two-platforms-and-a-profile-with-each-platforms-default-profile-is-not-a-new-version): Decided
- [D94. `linux/amd64` on the EC2 driver: the `m8a` ladder, the same template, an image per platform](#d94-linuxamd64-on-the-ec2-driver-the-m8a-ladder-the-same-template-an-image-per-platform): Decided
- [D95. A Windows lease logs in as the host's one local user, `agent`, by an agentspace certificate through Microsoft's OpenSSH Server](#d95-a-windows-lease-logs-in-as-the-hosts-one-local-user-agent-by-an-agentspace-certificate-through-microsofts-openssh-server): Decided
- [D96. The Windows host agent is PowerShell under `box/windows/`, doing what `box/system` does on Linux](#d96-the-windows-host-agent-is-powershell-under-boxwindows-doing-what-boxsystem-does-on-linux): Decided
- [D97. `agent-windows`: Windows Server 2025, with the Universal C Runtime in place of a libc](#d97-agent-windows-windows-server-2025-with-the-universal-c-runtime-in-place-of-a-libc): Decided
- [D98. `windows/arm64` stays unsupported in v0.12](#d98-windowsarm64-stays-unsupported-in-v012): Decided
- [D99. #0228: one walk ends a chain of any depth, and D59's further walks stay as a backstop](#d99-0228-one-walk-ends-a-chain-of-any-depth-and-d59s-further-walks-stay-as-a-backstop): Decided
- [D100. v0.12's done-when is shown by a Windows spike first and a live check per platform, with Terry's yes for their instance hours](#d100-v012s-done-when-is-shown-by-a-windows-spike-first-and-a-live-check-per-platform-with-terrys-yes-for-their-instance-hours): Decided
- [D101. v0.12 is twenty-three stories in five turns: specs and the spike, foundations, programs, conformance, install and live](#d101-v012-is-twenty-three-stories-in-five-turns-specs-and-the-spike-foundations-programs-conformance-install-and-live): Decided
- [D102. #0268 is folded into v0.12's T04](#d102-0268-is-folded-into-v012s-t04): Decided
- [D103. #0271 is folded into v0.12's T05 as E0.12-T05-S03](#d103-0271-is-folded-into-v012s-t05-as-e012-t05-s03): Decided
- [D104. A host is retired by the operator, and v0.12 gains T06 and T07 for the clean Windows rerun](#d104-a-host-is-retired-by-the-operator-and-v012-gains-t06-and-t07-for-the-clean-windows-rerun): Decided
- [D105. v1.0's real project is ItineraryWatch, a new project](#d105-v10s-real-project-is-itinerarywatch-a-new-project): Decided
- [D106. ItineraryWatch's host is `linux/arm64`](#d106-itinerarywatchs-host-is-linuxarm64): Decided
- [D107. agentspace's hosts move from us-west-2 to us-east-2, and the old four are torn down](#d107-agentspaces-hosts-move-from-us-west-2-to-us-east-2-and-the-old-four-are-torn-down): Decided
- [D108. The move to us-east-2 is in v1.0's first turn](#d108-the-move-to-us-east-2-is-in-v10s-first-turn): Decided
- [D109. ItineraryWatch's repository and board, made clean](#d109-itinerarywatchs-repository-and-board-made-clean): Done
- [D110. ItineraryWatch has its own architect, and agentspace's architect leases for it](#d110-itinerarywatch-has-its-own-architect-and-agentspaces-architect-leases-for-it): Decided
- [D111. The move to us-east-2 runs now, as v1.0's T00, one story ahead of v1.0's layout](#d111-the-move-to-us-east-2-runs-now-as-v10s-t00-one-story-ahead-of-v10s-layout): Decided
- [D112. In us-east-2, every host goes in the region's one VPC, in its public subnet 10.10.10.0/24](#d112-in-us-east-2-every-host-goes-in-the-regions-one-vpc-in-its-public-subnet-101010024): Decided
- [D113. ItineraryWatch's entry in Terry's project list: `itinerarywatch`, approved 2026-11-28, `linux/arm64` alone](#d113-itinerarywatchs-entry-in-terrys-project-list-itinerarywatch-approved-2026-11-28-linuxarm64-alone): Decided
- [D114. agentspace's and ItineraryWatch's architects talk through two mailboxes on the laptop's message queue](#d114-agentspaces-and-itinerarywatchs-architects-talk-through-two-mailboxes-on-the-laptops-message-queue): Replaced by cross-session messaging, 2026-11-30
- [D115. ItineraryWatch's v0.1-T01 is v1.0's first measured turn, measured before the sampler's hardening](#d115-itinerarywatchs-v01-t01-is-v10s-first-measured-turn-measured-before-the-samplers-hardening): Decided
- [D116. A project's architect resident on its host is covered by its own lease for now; v1.0's footprint design counts it](#d116-a-projects-architect-resident-on-its-host-is-covered-by-its-own-lease-for-now-v10s-footprint-design-counts-it): Decided
- [D117. ItineraryWatch's v0.2-T04 runs at `l`, through the architect's own lease, made between turns](#d117-itinerarywatchs-v02-t04-runs-at-l-through-the-architects-own-lease-made-between-turns): Decided
- [D118. A stable SSH alias per project and platform, pointing at one live lease, as v1.0's T00-S02 (#0281)](#d118-a-stable-ssh-alias-per-project-and-platform-pointing-at-one-live-lease-as-v10s-t00-s02-0281): Decided
- [D119. #0283, a host's instance role, is deferred to after 1.0](#d119-0283-a-hosts-instance-role-is-deferred-to-after-10): Decided
- [D120. Memory in the EC2 console: the CloudWatch agent on every host, as v1.0's T00-S03 (#0286)](#d120-memory-in-the-ec2-console-the-cloudwatch-agent-on-every-host-as-v10s-t00-s03-0286): Decided

## The interface

### D1. Clients never know the backend

**Decided, Terry, 2026-11-16.** A client MUST NOT be able to tell, and MUST NOT need to know,
whether its lease landed on bare metal, Azure, EC2, a Fargate container or anything else. Nothing
in a request or a response MAY name a backend, an instance type, a region or a host.

**Why:** hosting changes as Terry's needs and cost tolerance change, and that MUST NOT ripple into
every project that uses agentspace.

**D1 holds at connect time too** (architect, 2026-11-18, for E0.04-T02-S02, #0077). What the
ProxyCommand prints while a lease connects reaches the caller's ssh client, and so the caller.
- **On success it MUST NOT name the backend:** no instance or host ID, region, machine type, cloud
  state name, or cloud tool's text. A progress line MAY say that the lease's host is starting or
  ready, in agentspace's own words.
- **On failure it prints agentspace's own message**, which MAY name the lease and what the caller
  can do, never the backend.
- **The backend's own detail MAY be printed only when the caller asks for it**, through a setting
  docs/operator.md names, for diagnosis.
- **The prototype does not meet this:** `up` prints the instance ID (`Ready: <id>`,
  `Starting <id>...`), EC2 states, Session Manager and patch messages, and the AWS CLI's text.
  It is carried into docs/operator.md and docs/driver.md as a requirement, and met by v0.06
  (#0055). The card is #0087.

### D2. The unit is a lease

**Decided.** A project asks for a lease: compute for one agent, for a bounded time. A lease
answers with a way to SSH in and an expiry. Placement, meaning which host or container serves it,
is agentspace's business alone.

**Why:** a lease is the one thing every backend can provide, from a user on a shared VM to a
container of its own.

### D3. SSH credential per agent, isolation per project

**Status: Decided; its isolation half was replaced by D25.**

**Direction; MVP only for the isolation half.** Each lease gets its own SSH key and certificate,
so each agent's access can be told apart, expired and audited on its own. The isolation boundary
is the project: one Unix user per project, with its own home and secrets, shared by that
project's agents.

**In the MVP every project lands as `ubuntu`**, as agents do today. All projects are Terry's and
already share the box this way, so isolation is safe to punt. Card #0004 was to add it.

**The isolation half was replaced by D25 (2026-11-17):** each project gets a host of its own, so
the project boundary is the host, not a Unix user on a shared one. #0004 is OBE and archived. The
credential half (a key and certificate per lease) stands.

**Why per project and not per agent:** agents in one project share a repo, toolchain caches and
sign-ins. A user per agent would mean signing every tool in once per agent.

**Findings from story E3.03 (2026-11-17).** D3 stands. Nothing puts a project's repo on the box
for a lease.
- **swimcoach was not on the box.** The dev lead cloned it with `git clone
  https://github.com/SixbucksSolutions/swimcoach.git ~/swimcoach` (gh is git's credential helper
  for github.com, and the repo is public anyway): `origin/main` at 6eb57ad, 212 MB, which took the
  root disk from 67% to 70% of 6.8 GB.
- **A project's checkout MUST be on the box before its agents open a session in it.** Every lease
  is `ubuntu` in the MVP, so the checkout lives in the shared home, every lease sees it, and it
  outlives the lease. Under D25 the checkout lives on the project's own host, and v0.07 (#0047)
  puts it there.

### D4. Platform as `os/arch`; software as a named profile; no distro field

**Direction.** A request MAY name a `platform` in the OCI form (`linux/arm64`, `linux/amd64`,
`darwin/arm64`) and a `profile`, a named and versioned software contract such as `agent-linux@3`
(distro, libc, Node LTS, uv, Claude Code, Codex, gh). The distro MUST NOT be a field of its own;
it lives inside a profile.

**Why:** a bare distro name promises almost nothing a caller depends on. What callers depend on is
libc and the toolchain: Alpine was ruled out for this box because workerd and Playwright do not run
on musl, not because it was Alpine. A distro field would also invite arch × distro × version
combinations that nobody tests.

**A profile MUST state its libc, family and minimum version** (Terry, 2026-11-18: "I don't think
linux is specific enough, agent may care about libc available to it"). The platform says `linux`
and never which libc, so an agent's binaries (a Rust `-gnu` target, Node's `linux-x64`, a
`manylinux` wheel) learn it from the profile. A musl host, such as Alpine, would be a profile of
its own, unsatisfiable until a driver supports it (D5). E0.04-T01-S02 (#0074) states
`agent-linux`'s.
- **The family MAY be `none`** (Terry, 2026-11-18): a host or image with no libc at all, such as a
  `scratch` container that runs a CGO-disabled Go binary. A `none` profile has no libc version,
  and promises nothing that needs one. So the family is one of `glibc`, `musl` or `none`, and only
  the first two carry a minimum version.
- **A profile states what a host has; what an agent needs is a separate value, for later**
  (Terry, 2026-11-18, taking the architect's recommendation). A need would be `glibc`, `musl` or
  `any`, where `any` matches every profile, `none` included: the CGO-disabled Go binary runs
  whether a libc is there or not. `any` is never a profile's value, since a host cannot have
  "any" libc. Today a request names a profile, never a libc, so no request carries a need. It is
  deferred until after 1.0, in the roadmap's "Someday, maybe".
- **A need that no profile meets fails early, and that is fine** (Terry, 2026-11-18): "That isn't
  a problem, it's just staying focused on common cases for 1.0." The request is `unsatisfiable`
  (D5), never placed on a near match. 1.0 supports and tests the common cases, and the rest wait
  for a real need.

**Windows hosts are in scope (Terry, 2026-11-18):** "if we need a windows EC2 instance as part of
the agentspace fleet, that's in scope. Whole point is to be a multi-platform agent
compute-on-demand service."
- **A spec or design MUST NOT assume a host is Linux,** except where it describes today's EC2 box
  as it is. The platform stays a parameter of the contract, and `windows/amd64` (and later
  `windows/arm64`) are platforms like any other: unsatisfiable until a driver supports them (D5).
- **Windows hosts come before 1.0, in v0.12 (#0051)** (Terry, 2026-11-18, as v0.13, #0081; folded
  into v0.12 beside `linux/amd64` on 2026-11-19, D26). The work is a lease
  model that today assumes a Linux user and an SSH certificate, and a host agent of its own.
- **Changed for v0.12 (architect, 2026-11-26, D97 and D98):** a Windows profile states its C runtime
  as `ucrt` with a minimum Windows build, since Windows has no libc; `glibc`, `musl` and `none` stay
  the families of every Linux profile. `windows/arm64` stays unsupported while Amazon offers no
  Windows image for `arm64`.

### D5. An unmet request is unsatisfiable, never quietly downgraded

**Decided.** A request no backend can meet MUST end in `unsatisfiable` with a reason. Placement
MUST NOT hand back a different platform, profile or size than was asked for.

**In the MVP only the defaults are supported:** `linux/arm64`, `agent-linux` and size `m`. The
fields are in the contract from day one, so adding values later changes no client.

### D6. Drivers place leases, not hosts

**Status: Direction; narrowed by D25 to one project per host.**

**Direction.** A backend is a driver with one contract: place this lease, return its SSH
endpoint, tear it down. Drivers come in two kinds:
- **Pooled:** EC2, Azure VMs, bare metal. Leases are packed onto shared hosts, where a host agent
  sets up the user, worktree and limits.
- **Per-lease:** Fargate, Azure Container Instances. One lease is one container.

**Why:** a contract written around hosts ("power on, run the host agent") does not fit
container backends, where there is no host to own.

**In the MVP there is one pooled driver: the existing EC2 box.** The CLI's code MUST keep it
behind a driver boundary anyway, so a second driver means adding code, not reworking it.

**Narrowed by D25 (2026-11-17):** a pooled driver's host serves one project, so leases of
different projects are never packed onto one host. #0012 (placement across a shared pool) is OBE
and archived.

**Findings from story E1.03 (2026-11-17).** D6 stands. The boundary is two files in `scripts/`:
- **`lease-driver.ps1` is the interface and names no backend** (D1; a check greps it for
  `ec2` and `aws`). Its header comment is the full contract, kept in the repo so the CLI's
  authors (E1.04, E1.05) can read it: `Register-LeaseDriver`, `Invoke-LeaseDriverPlace`,
  `Invoke-LeaseDriverRenew` and `Invoke-LeaseDriverRelease`, with their parameters and return
  members, the failure rule and the D1 rule on messages.
- **Registration:** dot-sourcing `lease-driver.ps1` dot-sources every `lease-driver-*.ps1` beside
  it, and each registers itself under an opaque name. `Place` asks the first registered driver
  (there is one) and adds that driver's name to the result; renew and release look the driver up
  by the name the CLI stored.
- **`lease-driver-ec2.ps1` is the pooled driver** and the only file that names EC2. It calls
  `New-LeaseCredential` and `Set-LeaseAlias` to place, `Update-LeaseCredential` to renew, and
  `Remove-LeaseCredential` to release. Its `ExpiresAt` is the credential's `ExpiresUtc`, so it
  equals the certificate's valid-before.
- **Unsatisfiable is decided before anything is issued:** the platform MUST be `linux/arm64`, the
  profile `agent-linux` with no version, and the size `m` (D5). Each unmet value adds one reason,
  in the order `unsupported_platform`, `unsupported_profile`, `unsupported_size`, whose one-sentence
  message quotes the value and names no backend. It is a returned state, not an exception.
- **A failed alias step removes the credential before the error is rethrown.** If
  `Remove-LeaseCredential` refuses (a foreign file sits at the alias), the lease folder is deleted
  directly, and the foreign file is kept. The rethrown message is generic, with the original error
  as its inner exception, because `Set-LeaseAlias`'s own messages talk about the machine. The CLI
  MUST therefore show only the outer message.
- **A credential step that fails partway has its lease folder deleted, but only if that call
  created it**, so a key with no certificate is never left behind, and an existing lease's key is
  never touched.
- **Checked** by `scripts/test-lease-driver.ps1`, which uses a throwaway lease ID under the real
  leases root (the credential step has no root override and needs the real CA) and a throwaway
  ssh folder, and hashes the real `~/.ssh` config and `agentspace.d` before and after.

### D7. SSH access through short-lived certificates from an agentspace CA

**Decided.** agentspace signs each lease's key with its own SSH CA. The certificate's principal is
the host user, its key ID is the lease ID, and it expires with the lease. Hosts trust the CA
through `TrustedUserCAKeys`.

**Why:**
- A certificate can be issued while the host is stopped; an `authorized_keys` entry would need the
  host running.
- Expiry needs no cleanup on the host.
- sshd logs the key ID, so every connection names its lease.

**The CA key MUST NOT be committed**, since this repo is public. D17 says where it lives on the
laptop and how it is locked down; open question Q1 covers where it lives once the API is hosted.

**Findings from story E2.01 (2026-11-16).** D7 stands. A certificate from a throwaway CA, with
principal `ubuntu` and a 10-minute validity, logged in through `ssh-proxy.cmd` from a stopped box,
and the `authorized_keys` login kept working beside it. Expired certificates and certificates for
another principal were refused.
- **Ubuntu 26.04 includes `/etc/ssh/sshd_config.d/*.conf` before any other setting, and the first
  value wins.** The CA trust MUST be a drop-in installed from `box/system` by `sync`, and MUST NOT
  set a keyword that another drop-in already sets; today the only other one,
  `60-cloudimg-settings.conf`, sets `PasswordAuthentication no` alone. A name such as
  `50-agentspace-ca.conf` SHOULD be used. `sudo sshd -t` MUST pass before `systemctl reload
  ssh.service`, and the reload applies the change to new connections without a restart.
- **sshd logs each certificate login's key ID and CA:** `Accepted publickey for ubuntu ...
  ED25519-CERT SHA256:... ID <key id> (serial 0) CA ED25519 SHA256:...`. A refusal logs `Refusing
  certificate ID "<key id>" ... Certificate invalid: expired`, or `name is not a listed principal`.
- **Expiry is checked only at login.** A session that was open when its certificate expired kept
  running. See the finding under D10.
- **By default a certificate permits a PTY, port, agent and X11 forwarding, and user rc.** Issuing
  (story E2.05) SHOULD sign with `-O clear -O permit-pty -O permit-port-forwarding`. Port forwarding
  MUST stay permitted, because the board reaches the box through `RemoteForward` (D12).
- **An empty passphrase is passed differently by the two PowerShells.** Windows PowerShell 5.1
  drops `-N ''` and needs `-N '""'`; PowerShell 7.3 and later read `-N '""'` as a two-character
  passphrase. Code that makes a key MUST handle both, or check afterwards with `ssh-keygen -y`.
- **Windows OpenSSH accepted lease keys with the access rules ssh-keygen gives them** (the owner,
  SYSTEM and Administrators) under `%LOCALAPPDATA%`. No `icacls` step was needed for a lease key.
  The same held under `%USERPROFILE%\.agentspace\leases` (E2.09).
- **EC2 Instance Connect's `eic_run_authorized_keys` runs for every refused key and fails today**
  (`failed, status 22`), although `sshd -T` reports `authorizedkeyscommand none`. Where it is
  configured, and whether it is a second way to log in, is a question for story E2.04.

**Findings from story E2.05 (2026-11-16).** D7 stands. `New-LeaseCredential` in
`scripts/lease-credential.ps1` (PowerShell 7, D18) issues a lease's key and certificate, and
`scripts/test-lease-credential.ps1` checks it.
- **A lease's key pair lives in `%USERPROFILE%\.agentspace\leases\<lease id>\`** (D21; until E2.09
  it was under `%LOCALAPPDATA%`, which the Claude app redirected into its package cache) as
  `id_ed25519`, `id_ed25519.pub` and `id_ed25519-cert.pub`, the name ssh finds beside an
  `IdentityFile`. The issuer refuses a lease ID that is not a simple token, and refuses a lease
  that already has a key; `Update-LeaseCredential` renews it (E2.07, below).
- **The validity MUST be passed to `ssh-keygen -V` as an absolute UTC window,
  `YYYYMMDDHHMMSSZ:YYYYMMDDHHMMSSZ`, from the issue time to the issue time plus the TTL.** A relative
  `+8h` leaves the start to ssh-keygen, so the issuer could not return the exact expiry. Windows
  OpenSSH 9.5p2 reads the `Z` as UTC.
- **`ssh-keygen -L` prints the validity in the machine's local time, with no zone.** Anything that
  compares it with UTC values MUST convert them first.
- **The window starts at the laptop's clock, not before it.** If the laptop runs ahead of a host,
  a new certificate is refused there as not yet valid until the clocks meet. The start SHOULD be
  moved a few minutes back if that is ever seen.
- **PowerShell 7.6 passed `-N ''` through as an empty passphrase**, as the E2.01 finding expects for
  7.3 and later. The issuer checks every new key with `ssh-keygen -y -P ''`.

**Findings from story E2.07 (2026-11-17).** D7 stands. `Update-LeaseCredential` in
`scripts/lease-credential.ps1` renews a lease, and shares its CA check and signing step with
`New-LeaseCredential`, so both sign with the same principal, options and absolute UTC window.
- **Renewal MUST replace only the certificate.** It signs a copy of the lease's `.pub` named
  `renew-<guid>.pub` inside the lease folder, then moves the new `renew-<guid>-cert.pub` over
  `id_ed25519-cert.pub`, so the old certificate stays until the new one exists. The key is never
  created or replaced, and a lease with no key is refused.
- **Renewal is idempotent.** Each call signs again with a window from the call's time, and the
  key stays byte-identical.
- **Renewal lowercases the lease ID (D20) and issue does not.** The lease CLI (#0001) MUST pass
  issue the normalized ID, as D20 already says, so the two agree on the key ID. Release accepts
  only a UUIDv4, through `ConvertTo-LeaseId`, so a lease issued under another token cannot be
  released; the CLI's lease IDs are all UUIDv4s.

**Findings from story E2.04 (2026-11-16).** D7 stands. After one `sync`, a certificate signed by
the agentspace CA for `ubuntu` logged in (`ED25519-CERT ... ID <key id> ... CA ED25519
SHA256:G05h...`), a certificate naming `root` was refused (`ROOT LOGIN REFUSED`), and Terry's
`authorized_keys` login kept working.
- **`sync` checks the CA with `Assert-Ca` before it starts the box**, then sends the public key
  beside `box/system`. `install.sh` MUST replace `/etc/ssh/agentspace_ca.pub`, never append to it,
  so a new CA drops the old one.
- **`50-agentspace-ca.conf` sets `TrustedUserCAKeys` and `PermitRootLogin no`, and nothing else.**
  Root login MUST stay closed while the CA is trusted: under Ubuntu's default `prohibit-password`,
  a certificate naming `root` would otherwise log in as root.
- **`install.sh` MUST run `sshd -t` before `systemctl reload ssh.service`, and on failure MUST put
  back the files that were there and exit non-zero without reloading.** A reload with a bad config
  already fails, because the unit's `ExecReload` runs `sshd -t`; a restart or reboot has no such
  guard, which is why the old files are put back. `install.sh` then checks with `sshd -T` that
  both values took effect, and MUST NOT remove or overwrite any other drop-in.
- **The CA is trusted for every account, not only `ubuntu`.** A certificate naming `daemon` logged
  in as `daemon` and could forward TCP, although that account has no shell. This grants nothing a
  CA key holder lacks already, since the same holder can sign for `ubuntu`, and only `root` and
  `ubuntu` have real shells. It SHOULD be narrowed (`AllowUsers` or `AuthorizedPrincipalsFile`) to
  the users a lease logs in as. Per-project users (#0004) are OBE under D25, so card #0032 now
  carries this.
- **EC2 Instance Connect is configured outside `sshd_config`.** The `ec2-instance-connect` package
  ships `/usr/lib/systemd/system/ssh.service.d/ec2-instance-connect.conf`, which starts sshd with
  `-o AuthorizedKeysCommand .../eic_run_authorized_keys %u %f -o AuthorizedKeysCommandUser
  ec2-instance-connect`. A hand-run `sshd -T` reads only the config files, so it reports
  `authorizedkeyscommand none`, and command-line options win over every drop-in. `failed, status
  22` is most likely curl's HTTP-error exit when no key has been pushed to the instance metadata,
  which sshd treats as no keys.
- **Instance Connect is a second way to log in, but not a new way into the box.** It needs IAM
  `ec2-instance-connect:SendSSHPublicKey` on the instance, which publishes a key for 60 seconds,
  and a path to port 22. The security group has no ingress rules and the region has no Instance
  Connect endpoints, so that path is Session Manager, whose rights already give a shell with sudo.
  `PermitRootLogin no` closes root through it too. Its logins carry no lease key ID. It SHOULD be
  removed after the MVP, by purging the package from `box/system` or by an IAM deny.
- **Refused logins can shut everyone out of SSH for a while.** Every connection through Session
  Manager arrives from 127.0.0.1, and OpenSSH 10.2's `PerSourcePenalties` (defaults, no exempt
  list) penalised that address for 16 seconds after three refused logins; repeated refusals can
  reach its 600-second maximum, Terry's own login included. Session Manager's shell is unaffected,
  so it is recoverable. `PerSourcePenaltyExemptList 127.0.0.1` SHOULD be considered before agents
  retry expired certificates unattended.

**Findings from story E3.01 (2026-11-17).** D7 stands. `box/system/51-agentspace-logins.conf` sets
`PerSourcePenaltyExemptList 127.0.0.1` and `LoginGraceTime 30`, and nothing else. It sorts after
`50-agentspace-ca.conf` and before `60-cloudimg-settings.conf`, and no other file sets either
keyword (the default `sshd_config` has `LoginGraceTime` commented out, and no `PerSource*` line). `50-agentspace-ca.conf` still sets
only `TrustedUserCAKeys` and `PermitRootLogin`.
- **`install.sh` installs the CA key and both drop-ins as one transaction.** It backs up what was
  there, installs the files, runs `sshd -t`, and on failure puts back every file this run changed
  and exits non-zero without reloading. After `systemctl reload ssh.service` it checks with
  `sshd -T` that `logingracetime 30` and `persourcepenaltyexemptlist 127.0.0.1` took effect,
  beside the E2.04 check, and fails loudly otherwise. `sync` installed it; `sshd -T` on the box
  then reported `logingracetime 30`, `persourcepenaltyexemptlist 127.0.0.1`, `maxstartups
  10:30:100` and the default `persourcepenalties`.
- **Why 30 seconds.** `LoginGraceTime` starts when sshd accepts the TCP connection, which is after
  the box is up, so boot time does not count. A whole `ssh agentspace true` through Session
  Manager took 4.0 to 4.3 seconds from the laptop, including starting the proxy and the session,
  and sshd took 0.23 seconds from accepting the connection to `Accepted publickey` (the E3.01
  reviewer's measurement on two logins). Terry's default key `~/.ssh/id_ed25519` has no
  passphrase (`ssh-keygen -y -P ""` exited 0), so no typing happens inside the grace time. 30
  seconds leaves several times the observed time. A shorter value SHOULD NOT be used without
  measuring a slow link; a client that needs longer, such as one that prompts for a passphrase
  or a second factor, would be dropped at 30 seconds.
- **`MaxStartups` stays at its default `10:30:100`.** With a 30-second grace time, filling the 10
  free pre-authentication slots takes about ten lingering refusals within 30 seconds rather than
  within 120, and the exemption removes the penalty route to a lockout. Changing it MUST wait for
  evidence that it is still reached.
- **Burst test.** A throwaway CA the box does not trust signed a throwaway key's certificate
  (principal `ubuntu`, one hour; deleted afterwards, no change to the box's `authorized_keys`).
  Six certificate logins through Session Manager and the real `ssh-proxy.cmd` started 4 to 5
  seconds apart from 19:35:54 UTC, each refused with `Permission denied (publickey)`. The good
  login `ssh agentspace true` started at 19:36:21 UTC, while all six refused connections were
  still open on the box, and exited 0; sshd logged `Accepted publickey for ubuntu from 127.0.0.1`
  at 19:36:24. A second good login at 19:36:33 and a third at 19:36:58, after the last refused
  connection had timed out, also exited 0.
- **The refused connections lingered for the new grace time, not 120 seconds.** sshd logged six
  `Timeout before authentication for connection from 127.0.0.1` lines, at 19:36:28, :34, :36, :40,
  :47 and :51, each 30 to 33 seconds after that connection's first journal line (the first
  refusal's `AuthorizedKeysCommand` line is at 19:35:57). The journal held no line mentioning a penalty, a
  dropped connection or `MaxStartups` for the whole window. This is the E2.08 mechanism (the
  Session Manager tunnel does not pass the close on to sshd), now with a 30-second hold.
- **The burst did not show the lockout it prevents.** D10's E2.08 finding predicts that two
  lingering refusals reach the 15-second minimum penalty. This test ran after the exemption was
  live, so it shows that six did not block a good login with the exemption in place, not that
  the exemption was the cause; the pre-change case was not re-run, to avoid locking Terry out.
  The journal does hold one before-case from the same day, under the defaults: at 06:12:16 UTC,
  `srclimit_penalise: 127.0.0.1/32: activating ipv4 penalty of 16 seconds for penalty: exceeded
  LoginGraceTime`. It is the only penalty line in the journal, and six grace timeouts within 23
  seconds after the change produced none.
- **Only 127.0.0.1 is exempt, not `::1`.** Every source address sshd has logged on the box is
  127.0.0.1: the Session Manager worker dials `localhost`, which `/etc/hosts` maps to 127.0.0.1
  only. An image that maps `localhost` to `::1` would bring the lockout back, so a new image
  SHOULD be checked for it.
- **A certificate from an untrusted CA logs no `Refusing certificate` line.** The only per-attempt
  journal lines are the two `AuthorizedKeysCommand ... eic_run_authorized_keys` lines from EC2
  Instance Connect (D7, E2.04 finding), so a refusal of that kind is visible in the journal only
  as that pair and later the timeout. The `Refusing certificate ID ...` line of the README's Logs
  section appears for a trusted CA's expired or invalid certificate.

### D8. The MVP control plane is a CLI on the laptop

**Status: MVP only; replaced by card #0011.**

**MVP only.** `agentspace lease ...` runs on the laptop, prints JSON, and keeps lease state in a
local file. There is no server to run.

**Why:** today's callers are all projects on the laptop, which already call `localswim` the same
way.

**Contract v0's caller runs on Windows** (architect, 2026-11-18, from the clean-room review,
#0080). The CLI, its state and its defaults are specified for the Windows laptop. A caller on
Linux or macOS is later and not blocking, and comes with the hosted control plane (#0011). Hosts
are a separate matter: they MAY be any platform (D4).
- **The default ProxyCommand is the full path of agentspace's ProxyCommand program, then the
  alias.** The CLI finds that program in the folder its own executable runs from, so a compiled
  CLI needs no checkout. A `.cmd` or `.bat` program is run through
  `%SystemRoot%\System32\cmd.exe /d /c`. `AGENTSPACE_PROXY_COMMAND` still overrides it whole. The
  prototype's `<checkout>\scripts\ssh-proxy.cmd` is where this came from, not the contract.
**Replaced by card #0011**, a hosted API, once a caller that is not on the laptop needs a lease. The
CLI then becomes a client of it, and its JSON stays the same.

**Findings from story E1.02 (2026-11-17).** D8 stands. E1.02 built the CLI's skeleton: the entry
point, `--help`, the errors and exit codes, the value normalizers and the state file, with each
command a stub. `scripts/test-lease-cli.ps1` checks all of it in a throwaway folder.
- **The entry point is `bin/agentspace.cmd` (cmd and PowerShell) and `bin/agentspace` (a POSIX sh
  shim for Git Bash).** Each runs `pwsh -NoProfile -File scripts\lease-cli.ps1` with the
  arguments unchanged. They MUST live outside `scripts/`: PowerShell prefers a `.ps1` to a `.cmd`
  of the same name in one folder, so `agentspace` there would run `scripts\agentspace.ps1`. The
  top level knows only `lease` and `--help`; the operator keeps running `agentspace.ps1` directly.
  - The sh shim turns off MSYS path conversion (`MSYS_NO_PATHCONV=1`), so an argument that looks
    like a path reaches the CLI as it was given, and converts the script's own path with `cygpath`.
- **`lease-cli.ps1` MUST read its arguments from `[Environment]::GetCommandLineArgs()`, not
  `$args`.** With `-File`, PowerShell binds a script's arguments as parameters first: it splits
  `--ttl=1:30` into `--ttl=1` and `30`, and drops `--ttl:` and `-h:` without a trace, so `create
  --project x --ttl:` would have created a lease. One case stays out of reach: an argument such as
  `-:x` makes PowerShell fail before the script starts, with exit 1 and a message that is not an
  error document.
- **How the command line is read, where the contract leaves a choice:**
  - A flag is `--name` or `--name=value`. A single dash is only for `-h`, so `-ttl` is unknown.
  - A token that starts with `--` is never taken as a flag's value, so `--project --size m` is a
    usage error for `project`. A token with one dash is a value (`--ttl -1h` is `invalid_value`).
  - An unknown flag takes no value. Usage errors are held until the whole line is read, so a later
    `-h` or `--help` still prints its level's help.
  - Missing `--project` on `create`, and a missing `<id>`, are usage errors with `field` set.
- **Output is written as UTF-8 bytes straight to the process's standard streams**, with LF line
  ends and no byte order mark. PowerShell's own output would end lines with CRLF on Windows.
  `--help` text is kept in `lease-cli.ps1`, and the test compares it byte for byte with the block
  after each "**Help:**" in `docs/lease-api.md`, read at test time, so the two cannot drift.
- **A stub answers `internal` (exit 1), `agentspace lease <command> is not implemented yet.`**
  The contract has no "not implemented" error and allows no other exit code.
- **E1.02 owns the value normalizers, in `scripts/lease-values.ps1`:** `ConvertTo-LeaseIdValue`,
  `ConvertTo-LeaseProjectValue`, `ConvertTo-LeasePlatformValue`, `ConvertTo-LeaseProfileValue`,
  `ConvertTo-LeaseSizeValue`, `ConvertTo-LeaseTtlValue` (whole seconds) and
  `ConvertTo-LeaseStateFilterValue`. `lease-cli.ps1` runs them on every value, in the order of
  each command's table, before any command runs, so the contract's error order holds.
  - **The command files MUST call these normalizers and MUST NOT write their own**, so that T7's
    parallel stories E1.04 and E1.05 never duplicate them. A missing helper MUST be added to
    `lease-values.ps1`.
  - Values are matched with `-cmatch` and `[0-9]`. `-match` ignores case, which lets the Kelvin
    sign through as a `k`, and `\d` matches digits of every script.
  - "Surrounding whitespace" includes a line feed, so `--project "x\n"` is `x`.
  - The TTL is computed in `BigInteger`, so `99999999999999999999h` is `out_of_range`, never
    `internal`.
- **A lease error is a thrown `System.Exception` whose `Data` carries `agentspace.lease.code`**,
  and `.field`, `.lease_id` and `.state` where they apply. `New-LeaseError` in `lease-values.ps1`
  makes one. The CLI prints it as its error document; any other exception becomes `internal`, with
  the exception's message, so that message MUST NOT name a backend, a location or a machine (D1).
  Control characters in any message are written as `\u` and four hex digits.
- **Each command is one file, `scripts/lease-cmd-<command>.ps1`, defining one function that T7
  fills in without touching `lease-cli.ps1`.** Each file's header documents its function in full.
  The CLI calls it with normalized values and defaults applied, prints what it returns as compact
  JSON, and turns what it throws into the error document:

  | Command | Function |
  |---|---|
  | `create` | `Invoke-LeaseCreate -Project <string> -Platform <string> -Profile <string> -Size <string> -TtlSeconds <int>` |
  | `get` | `Invoke-LeaseGet -LeaseId <string>` |
  | `renew` | `Invoke-LeaseRenew -LeaseId <string> -TtlSeconds <int>`, where 0 means `--ttl` was not given |
  | `release` | `Invoke-LeaseRelease -LeaseId <string>` |
  | `list` | `Invoke-LeaseList -Project <string> -State <string[]>`, where empty means no filter |

  - `create`, `get`, `renew` and `release` return the lease document from
    `ConvertTo-LeaseOutput`. `list` returns `[ordered]@{ leases = @(...) }`.
  - `not_found` and `invalid_state` are the command's to throw. Every `usage`, `invalid_value`
    and `out_of_range` error has been reported before the function runs.
- **The state file is `%USERPROFILE%\.agentspace\leases.json` (D21).** The environment variable
  `AGENTSPACE_STATE_DIR`, when set, names another folder, and tests and worktrees MUST set it.
  - The document is `{"version":0,"leases":[...]}`, checked against
    `schemas/state/leases.state.schema.json` on every read and before every write. That schema is
    internal, not part of the contract, and lives in a subfolder that `test-schemas.ps1` does not
    scan.
  - A record holds the lease document's fields, with its state stored as `pending`, `ready`,
    `released` or `unsatisfiable`, plus an optional `driver`, the opaque name the driver returned.
    `expired` MUST NOT be stored: `ConvertTo-LeaseOutput` derives it when now is at or after
    `expires_at`, and drops `driver` and every field the state does not have.
  - Times are kept as the exact strings written. `ConvertFrom-Json` turns such strings into
    `DateTime` values unless it is given `-DateKind String` (PowerShell 7.5 and later).
- **Writes are locked and atomic.** `Update-LeaseState` holds `leases.lock`, opened with
  `FileShare.None`, for the whole read, change and write, waiting up to 30 seconds. It writes a
  temporary file in the same folder and moves it over `leases.json`. A script block that throws,
  or a result that fails the schema or repeats an ID, leaves the file byte for byte as it was.
  `Read-LeaseState` takes no lock and opens the file with `FileShare` ReadWrite and Delete, so it
  never blocks the move. The test runs three writers and a reader at once: every record arrived
  and no read failed.
- **A script block passed to `Update-LeaseState` sees that function's local variables.** PowerShell
  looks a variable up through the scopes the block was called from, so the function's own
  `$records` hid the caller's, and the first test run wrote nothing. Its locals are now prefixed
  `__lease`, and a function that runs a caller's script block SHOULD do the same.

**Findings from story E1.04 (2026-11-17).** D8 stands. E1.04 filled in `create` and `get`;
`scripts/test-lease-cmd-create-get.ps1` runs them through `scripts\lease-cli.ps1` as a child
process.
- **Three environment variables are internal test and worktree hooks, outside the contract in
  `docs/lease-api.md`.** A test MUST set `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` to
  throwaway folders, and one that runs `create` MUST also set `AGENTSPACE_PROXY_COMMAND`. Unset,
  each leaves the real default in force.
  - **`AGENTSPACE_STATE_DIR`** names the folder of `leases.json`. `lease-state.ps1` reads it.
  - **`AGENTSPACE_SSH_DIR`**, when set and not empty, is passed as `-SshDir` to
    `Invoke-LeaseDriverPlace` and `Invoke-LeaseDriverRelease`, so the alias file and the config
    `Include` go to that folder instead of the real `~/.ssh`. `lease-cmd-create.ps1` reads it,
    and `lease-cmd-release.ps1` (story E1.05) reads it too. Each reads it itself, inline.
  - **`AGENTSPACE_PROXY_COMMAND`**, when set and not empty, is passed as `-ProxyCommand` to
    `Invoke-LeaseDriverPlace`. A worktree has no `.instance-id`, so without it `Set-LeaseAlias`
    refuses to write the default ProxyCommand (D9). Only `lease-cmd-create.ps1` reads it.
- **The credential step has no root override.** A test that creates a lease writes its key under
  the real `%USERPROFILE%\.agentspace\leases\<id>`, so it MUST delete each such folder in a
  `finally`, and MUST delete only the IDs its own run made, since another process may use that
  folder at the same time. It MUST hash the real `~/.ssh/config` and list `~/.ssh/agentspace.d`
  before and after, and fail if either changed.
- **`create` picks the ID, places and writes the record inside one `Update-LeaseState` block.** A
  place that throws leaves `leases.json` untouched, and the driver has already removed its own
  credential and alias. A failure after a ready place, in the schema check or the write, happens
  outside the block, so `create` catches it, releases the lease through the driver, and rethrows
  the original error; the test makes `leases.json` a directory to prove it. The block's locals are
  prefixed `__create`, for the scoping reason above. An unsatisfiable lease is a recorded lease
  with an ID and a `driver`, and it issues nothing.
- **`scripts/test-lease-cli.ps1` no longer checks `create` and `get` as stubs**, since a `create`
  that succeeds there writes a record into its shared state file and breaks the state-file checks
  after it. It also sets `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` to throwaway values,
  so a check that places a lease by mistake never reaches the real `~/.ssh`.

**Findings from story E1.05 (2026-11-17).** D8 stands. E1.05 built `renew`, `release` and `list`.
- **`renew` and `release` each do their lookup, driver call and record change inside one
  `Update-LeaseState` block.** A driver failure throws out of the block and leaves the record as it
  was. The block changes the record object in place and MUST NOT assign to a variable outside it,
  because the block runs in a child scope and such an assignment would be lost. The command's
  parameters are copied to differently named locals first, so that no local of
  `Update-LeaseState` can shadow them (the E1.02 finding above).
- **`renew` decides the state as `get` does** (`ConvertTo-LeaseOutput`), so a ready lease past its
  `expires_at` is `invalid_state` naming `expired`. It sets `expires_at` from the driver's returned
  valid-before time, and `ttl_seconds` to the TTL used.
- **`release` leaves `released` and `unsatisfiable` records untouched**, so the first `released_at`
  stays. A `pending` record is released with no driver call. A `ready` or `expired` one goes through
  the driver, then loses `ssh` and keeps `expires_at`.
- **`release` reads `AGENTSPACE_SSH_DIR` and passes it as `-SshDir` to the driver's release.** It is
  an internal test and worktree hook, outside the contract in `docs/lease-api.md`. Unset, the driver
  works in the real `~/.ssh`, so tests MUST set it to a throwaway folder.
- **`list` sorts with ordinal comparison** of `created_at`, then `id`, so the order does not depend
  on the culture. It reads without the lock.
- **`scripts/test-lease-cli.ps1` no longer asserts that `renew`, `release` and `list` are stubs**;
  `scripts/test-lease-cmd-renew-release-list.ps1` checks them. A command that succeeds inside the
  CLI test's shared state folder would break its later state-file checks.
- **A test output function that returns a value MUST NOT also write with `Write-Output`**, which
  would join its text to the returned value. The E1.05 test writes its PASS and FAIL lines with
  `Write-Host`.

### D9. Reachability belongs to the driver

**Decided.** How to reach a lease (the ProxyCommand inside its host alias) MUST come from the
driver that placed it. EC2 uses Session Manager; another backend brings its own path.

**In the MVP that path is today's `scripts/ssh-proxy.cmd`**, which starts the box on connect.

**Findings from story E2.01 (2026-11-16).** D9 stands. `ssh-proxy.cmd`, unchanged, served an alias
of another name under `ssh -F`: it ignores the alias name and reads `.instance-id` from its own
checkout. From stopped to a certificate login took 29 seconds.

The alias that worked, which story E2.06 builds on (paths shortened):

```
Host <lease alias>
  User ubuntu
  IdentityFile <lease key>
  CertificateFile <lease key>-cert.pub
  IdentitiesOnly yes
  HostKeyAlias agentspace
  StrictHostKeyChecking yes
  ProxyCommand C:\Windows\System32\cmd.exe /d /c "C:\Projects\agentspace\scripts\ssh-proxy.cmd"
  ServerAliveInterval 30
  ServerAliveCountMax 4
```

The spike's alias also set `ClearAllForwardings yes`, for its scripted runs only. A lease alias
MUST NOT set it, because the board reaches the box through `RemoteForward` (D12).

- **A lease alias MUST set `IdentityFile` to the lease key and `IdentitiesOnly yes`, and SHOULD set
  `CertificateFile`.** With `CertificateFile` alone, ssh had no private key for the certificate,
  fell back to the default `~/.ssh/id_*` keys and logged in through `authorized_keys`, which looks
  like a pass but proves nothing. With `IdentityFile` alone, ssh finds `<key>-cert.pub` by name but
  offers the bare key first.
- **A lease alias MUST set `HostKeyAlias` to the host's existing `known_hosts` name (today
  `agentspace`) and `StrictHostKeyChecking yes`.** The host key is then checked without an entry
  per alias and without `accept-new`.
- **`up` runs on every connection, and its localswim token push opens its own `ssh agentspace`.**
  That nested connection uses Terry's `~/.ssh/config` entry and his `authorized_keys` key, whatever
  `-F` the caller used, so a lease connection depends on that entry today. The push SHOULD be taken
  out of the driver's reachability path (card #0028).
- **`agentspace.ps1` calls `ssh` and `scp` by bare name.** Started from Git Bash, PATH finds MSYS
  ssh, which mangles the ProxyCommand (`exec: C:WindowsSystem32cmd.exe: not found`). The script
  MUST call `C:\Windows\System32\OpenSSH\ssh.exe` and `scp.exe` by full path; this is not yet done
  (card #0027).
- **The nested token push can hang.** When an agent's non-interactive PowerShell started the
  connection, with the lease alias or with `agentspace`, the remote side never saw the end of its
  input. The login stalled until the push was killed, its remote processes stayed open (and count
  as activity for the idle check), and `~/.config/localswim/bot.env` was left empty. The push MUST
  NOT wait for the end of its input, and SHOULD write a temporary file and rename it into place;
  this is not yet done (card #0026). Done in story E3.02, whose findings below give the real cause.

**Findings from story E2.02 (2026-11-17).** D9 stands. The E2.01 alias, in a file of its own
under `~/.ssh/agentspace.d` and pulled in by an `Include` in `~/.ssh/config`, logged in by
certificate with no host key prompt. The Claude desktop app connected through it on 2026-11-17 at
18:12 UTC, and the box's sshd logged two logins as `ED25519-CERT ... ID spike-2.02 (serial 0) CA
ED25519 SHA256:...`, signed by the spike's throwaway CA. Test connection passed, and Terry then
ran a full Claude session on the box over that login: asked for `uname -m`, it answered
`aarch64`. On the box, the app's remote server (`server --bridge`) ran under the certificate
login's `sshd-session`, and its daemon ran the session's Claude Code.
- **The desktop app does not request a PTY.** Both of its logins showed on the box as
  `sshd-session: ubuntu@notty`, and the full session ran over one of them. The spike's signing
  commands all passed `-O permit-pty`, so this shows that the app does not use a PTY, not that a
  certificate without `permit-pty` was tested. D7's `-O permit-pty` stays, for interactive `ssh`
  sessions.
- **A plugin that sets hooks does not reach an SSH environment.** The app warned that `aws-core`
  "wasn't copied" to the alias because its `.claude-plugin/plugin.json` sets hooks, which are
  not sent over SSH; the plugins it does copy land in `~/.claude/remote/plugins`. A plugin that
  sets hooks MUST be installed on the box itself if a lease needs it.
- **The app installs its remote runtime on first connect, under `~/.claude/remote`:** `ccd-cli`
  (348 MB), `srv` (8.2 MB), `plugins` (4.5 MB), `run` and `session-folders`, 361 MB in all. A lease
  that starts from a clean box pays that download and disk at its first connection; on today's
  8 GiB disk it is about 5% of the space.
- **The `Include` MUST come before the first `Host` line of `~/.ssh/config`.** An `Include` after a
  `Host` line belongs to that host's block. `Include agentspace.d/*` resolves against `~/.ssh` in
  Windows OpenSSH, and `ssh -G <alias>` shows the alias's settings.
- **A lease alias's key paths MUST name files that a process outside the Claude app can see.** The
  desktop app's SSH connection runs outside the app's MSIX package, so a key written by an agent
  under AppData resolves to nothing there (D21). Every login before E2.09 moved the keys was made
  from inside the app, and proved nothing about the app's own connection.
- **The Claude desktop app reads `~/.ssh/config` with its `Include` and runs the alias's
  `ProxyCommand`:** its Test connection output showed `ssh-proxy.cmd`'s `Ready: i-...` lines.
- **Card #0026 blocks the desktop app whenever a token push is due.** The push's nested ssh hung,
  the tunnel never started, and the app gave up with `Connection timed out during banner exchange`.
  The hung push also left `bot.env` empty on the box while the laptop's hash recorded the token
  as sent, so no later connection pushed it again until the hash was cleared by hand (card
  #0026). Fixed in story E3.02 (below). Story E3.03 retried the desktop app with a push due, and
  the push confirmed with no banner timeout (E3.03 finding below).
- **A spike that trusts a throwaway CA SHOULD do it with a `cert-authority,principals="ubuntu"`
  line in `~/.ssh/authorized_keys`, not with an sshd drop-in.** sshd keeps the first value of
  `TrustedUserCAKeys` it reads, so a second drop-in would be ignored if it sorted after
  `50-agentspace-ca.conf` (E2.04), and would shadow it if it sorted before. The `cert-authority`
  line also trusts the CA for `ubuntu` alone, and leaves sshd's configuration untouched. sshd logs
  such a login with the same `ID <key id> ... CA ...` fields.
- **An expired AWS sign-in reaches the desktop app as a raw PowerShell error (card #0034).** The
  retest's first attempt failed before SSH started: the app showed `Proxy command failed` with a
  `NativeCommandError` from `Invoke-Aws` in `scripts/agentspace.ps1`. Under
  `$ErrorActionPreference = 'Stop'`, Windows PowerShell 5.1 turns the first line of the merged
  `2>&1` stderr into a terminating error, so the "AWS sign-in has expired" message after the
  `$LASTEXITCODE` check never ran. `Invoke-Aws` SHOULD read the AWS CLI's stderr under
  `Continue`, as the script's `Invoke-Native` (used by the `ca` checks) already does; this is not
  yet done.
- **VS Code Remote-SSH was not tried:** it is not installed on the laptop and is not a client
  Terry uses.

**Findings from story E2.06 (2026-11-17).** D9 stands. `scripts/lease-alias.ps1` writes and removes
the alias.
- **A lease's alias MUST be `agentspace-<project>-<shortid>`**, where the project is lowercase
  (`^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`) and the short ID is the first 8 hex characters of the
  lowercase UUIDv4 lease ID (D20). A lease ID that is not a UUIDv4 MUST be refused.
- **Each alias MUST be one file in `~/.ssh/agentspace.d`, named exactly for the alias.** Its first
  line names the lease ID. An existing file that names another lease (a short-ID collision) MUST
  be refused, not replaced or removed, and writing identical bytes MUST leave the file untouched.
- **A path or ProxyCommand with a line break MUST be refused, and a literal `%` MUST be written as
  `%%`**, since ssh expands `%` tokens in `IdentityFile`, `CertificateFile` and `ProxyCommand`.
- **The `Include agentspace.d/*` line MUST go on line 1 of `~/.ssh/config`, inserted as bytes** with
  the file's own line ending (and after its BOM, if it has one). The rest of the file MUST stay
  byte-identical, and the file is swapped in with `File.Replace` so its ACL stays. A backup beside
  it, with a verified SHA-256, MUST be made first. A config that does not exist MAY be created with
  only that line.
- **An `Include` found below a `Host` or `Match` line MUST be refused, not moved.** Moving it
  would mean parsing and rewriting Terry's file; a person moves it.
- **Removing an alias SHOULD leave the `Include` line in place.** It costs nothing while
  `agentspace.d` is empty, and it keeps removal from ever editing the config.
- **Temporary files MUST be written outside `agentspace.d`**, since the `Include` glob would read
  them there.
- **The default ProxyCommand MUST come from the checkout that has `.instance-id`**, because
  `ssh-proxy.cmd` reads it from its own checkout; a worktree has none, so there the caller passes
  `-ProxyCommand`.
- **`ssh -G` prints each forward's host in brackets** (`remoteforward [127.0.0.1]:8811 ...`), which
  matters to any check of a lease alias's `RemoteForward` lines.
- **Checked once against Terry's real `~/.ssh/config` (2026-11-17), backed up and restored byte
  for byte.** The config became the `Include` line plus the original bytes, with its ACL unchanged.
  `ssh -G` resolved the alias through the real `Include` with no permission complaint, `ssh -G
  agentspace` printed the same settings before and after, and an empty `agentspace.d` parsed
  cleanly. Nothing connected; a login through a written alias is story E2.08's.

**Findings from story E3.02 (2026-11-17).** D9 stands. Card #0026's hang is fixed in
`scripts/agentspace.ps1`, and `scripts/test-push-localswim.ps1` checks the push without the box.
- **The cause was an inherited environment variable, not the end of the input.** Windows OpenSSH
  hands each process it starts, the ProxyCommand included, the state of its file descriptors in a
  variable named `<GUID>_POSIX_FD_STATE` (seen as
  `c28fc6f98a2c44abbbd89d6a3037d0d9_POSIX_FD_STATE`; most likely a constant of Windows OpenSSH,
  not checked, so the code matches any GUID). `cmd.exe` and PowerShell pass it on, so the
  push's own `ssh.exe` inherited it, and that ssh never read its stdin at all. Its `-vvv` log
  reached `exec request accepted on channel 0` and then showed no read of stdin, while the same
  push outside a ProxyCommand logged the end of its input straight after that line.
- **The evidence (UTC).** A stand-in for the push, with the same Windows PowerShell 5.1 pipe into
  `ssh agentspace` and a harmless remote `cat > /dev/null; echo got-eof`, finished in 5 seconds
  from a non-interactive shell at 20:01:07. Run in place of `up` inside the ProxyCommand of a
  non-interactive ssh, it hung until it was killed at 75 seconds, and the box still held its
  `cat` at 20:03:18. Inside the ProxyCommand it also hung when the remote side read only
  `head -n 2` (the box held the `head`), when ssh's stdin was a file instead of a pipe, and when
  PowerShell's own stdin was `NUL`. A local `sort.exe` fed the same way finished at once. Removing
  the variable before starting ssh made the `head -n 2` stand-in finish at 20:10:17. Why a
  connection started from Terry's terminal never hung was not established.
- **So `head -n 2` alone would not have fixed it**, though the card proposed it: an ssh that never
  reads its stdin sends the box no lines at all.
- **The fix:**
  - **`agentspace.ps1` MUST remove every `*_POSIX_FD_STATE` variable from its environment as it
    starts**, so no ssh or scp it starts inherits one.
  - **The push's ssh MUST be Windows OpenSSH by full path, and MUST be stopped after 20 seconds.**
    A push takes 5 to 8 seconds, and a client such as the desktop app gives up on a slow banner,
    so a longer limit would still lose the connection. At the limit the process tree that ssh
    started (`taskkill /T`) is stopped, and nothing is recorded.
  - **The box MUST NOT wait for the end of the push's input.** It reads two lines (`timeout 30
    head -n 2`) into a `mktemp` file in `~/.config/localswim` under `umask 077`, checks that the
    file has two lines with a URL and a token, renames it over `bot.env` with `mv`, and prints the
    SHA-256 of the installed file. On any failure, or if its shell exits early, a `trap` removes
    the temporary file, and it exits 1, so the old `bot.env` stays as it was.
  - **The laptop MUST record the hash in `localswim-pushed.sha256` only when ssh exited 0 and the
    box's SHA-256 equals its own SHA-256 of what it meant to write**, after the same CR, BOM and
    blank-line normalization. Otherwise it warns and records nothing, and the next connection
    tries again.
- **The live run (UTC).** With the hash file set aside, `ssh -F <throwaway config> <host> 'stat
  ...'` from a non-interactive shell, through this story's `ssh-proxy.cmd`, ran from 20:13:55 to
  20:14:05 and exited 0. `up` printed `Sending the localswim Bot token to the instance...`, the
  nested `up` printed `Ready` and did not push again, and the hash file came back with the value
  it had before. A second run, with the outer ssh's stdin held open as the desktop app holds it,
  ran from 20:14:25 to 20:14:35 and exited 0: sshd logged the push's login and logout at
  20:14:31, `bot.env`'s modification time was 20:14:31.375, and the outer login followed at
  20:14:33. Afterwards `bot.env` had 96 bytes, mode 600 and two lines, its SHA-256 matched what
  the laptop would send, no temporary file was left, and no `head`, `tr`, `sed` or `cat` process
  remained on the box. `ssh agentspace true` through Terry's own entry exited 0 at 20:14:51.
- **`scripts/test-push-localswim.ps1` checks the confirm-before-record rule in Windows PowerShell
  5.1.** It loads `Push-Localswim` from the script's syntax tree and runs it with a dummy token
  and a stand-in for ssh. A wrong hash, a failed ssh and a hung ssh each warn and record nothing,
  a confirmed send is recorded, and a failed forced send leaves the earlier record as it was.
- **Not tried with a push due in this story:** an interactive connection from Terry's terminal,
  and the desktop app's own connection. Story E3.03 (#0040) set
  `%USERPROFILE%\.agentspace\localswim-pushed.sha256` aside and then connected the desktop app
  through a lease: the push confirmed and E2.02's `Connection timed out during banner exchange`
  was gone (E3.03 finding below). An interactive connection from Terry's terminal with a push due
  was not tried in E3.03 either.
- **Review changes after the live run:** the time limit went from 60 to 20 seconds, the timeout
  stops ssh's whole process tree, and the box's command gained the `trap`. The live run was then
  repeated the same way, with the hash file set aside: it pushed and exited 0 in 7 seconds,
  ending at 20:24:55 UTC, the hash file came back with the same value, `bot.env` had 96 bytes,
  mode 600, two lines and a matching SHA-256, no temporary file or push process was left on the
  box, and `ssh agentspace true` exited 0 at 20:25:14.

**Findings from story E3.03 (2026-11-17).** D9 stands. swimcoach took a real lease through the CLI,
and the Claude desktop app reached the box through its alias, with a token push due, from a
stopped box. The README's "Use a lease from a project" is the how-to that came out of it.
- **The lease.** `bin\agentspace.cmd lease create --project swimcoach`, run from the main checkout
  `C:\Projects\agentspace` (which has `.instance-id`), exited 0 at 20:42:59 with state `ready`, a
  TTL of 28800 seconds, `expires_at` 2026-11-18T04:42:59Z and the alias
  `agentspace-swimcoach-a62cb513`. `~/.ssh/config` had no `Include` and `~/.ssh/agentspace.d` did
  not exist (E2.08 had restored the config), so `create` inserted `Include agentspace.d/*` as line
  1, backed the config up as `config.agentspace-backup-20261117T204259Z`, and wrote a 697-byte alias
  file. `ssh -G` on the alias showed user `ubuntu`, `identitiesonly yes`, `stricthostkeychecking
  true`, `hostkeyalias agentspace`, both `remoteforward [127.0.0.1]:...` lines, the key and
  certificate under `%USERPROFILE%\.agentspace\leases\<id>\`, and the main checkout's
  `ssh-proxy.cmd` as ProxyCommand. A scripted login through the alias at 20:43:07 logged
  `Accepted publickey ... ED25519-CERT ... ID a62cb513-... (serial 0) CA ED25519 SHA256:G05h...`.
- **The push stamp is not `bot.env`'s hash.** `localswim-pushed.sha256` holds the SHA-256 of the
  instance ID, a line feed and the content (`agentspace.ps1`), so it never equals `sha256sum
  bot.env` on the box. A push is shown to be confirmed when the stamp comes back equal to the stamp
  set aside (the same instance and the same token), and `bot.env`'s modification time moves. A
  check MUST compare the stamp with the set-aside stamp, never with `bot.env`'s `sha256sum`.
- **Setting the stamp aside MUST be the last step before the connection under test, with no other
  connection in between.** Any connection to the box pushes while the stamp is missing, scripted
  ones included. In this run the stamp was set aside at 20:43:21, and the dev lead's own `ssh
  agentspace` box check at 20:43:41 then printed `Sending the localswim Bot token to the
  instance...`; the box confirmed, and the stamp came back equal, so the desktop app's push was no
  longer due. The stamp was set aside again at 20:44:49, and nothing connected until Terry's run.
- **The desktop app connected through the lease alias with a push due, from a stopped box.** Terry
  added the SSH environment `agentspace-swimcoach-a62cb513` in the Claude desktop app and clicked
  Test connection; he did not open a session. The box had been stopped at 21:06:45 by the
  CloudWatch backstop (D11's E3.03 finding), and booted at 22:12:11 (`uptime -s`), so
  start-on-connect worked through the lease alias from the app.
- **The app's connection pushed the token, with no hang.** sshd logged the push's nested login at
  22:12:37; its session opened at 22:12:37 and closed at 22:12:38. Afterwards `bot.env` had 96
  bytes, mode 600, two lines and a modification time of 22:12:38.002, in a folder of mode 700. The
  laptop's stamp came back at 22:12:40 by the laptop's clock, equal to the stamp set aside.
- **The push's nested login still uses Terry's own key (#0028 stands).** sshd logged it as
  `Accepted publickey ... ED25519 SHA256:...` with no `ID`: it goes through Terry's `agentspace`
  entry and `authorized_keys` key, not the lease's certificate.
- **The app's certificate logins followed with no banner timeout.** sshd logged `ED25519-CERT ...
  ID a62cb513-...` at 22:12:42, whose `sshd-session ... @notty` runs
  `~/.claude/remote/srv/<hash>/server --bridge`, and at 22:12:49, which runs `server --serve`.
  E2.02's `Connection timed out during banner exchange` with a push due is gone from the desktop
  app, which closes E3.02's untried item for it and E2.02's card #0026 note.
- **The app's remote log is `~/.claude/remote/run/<id>/remote-server.log`.** It was listening at
  22:12:50, and at 22:14:30 its GitHandler looked at `/home/ubuntu/swimcoach`.
- **Test connection ran no Claude Code on the box:** there was no `ccd-cli` process and no
  transcript. The app keeps a session's transcript on the laptop, so the box's `~/.claude/projects`
  is not evidence either way.

**Findings from 0.02.T2.1's live runs (2026-11-17).** D9 stands. With Terry's `agentspace` entry
removed from `~/.ssh/config`, a new lease's alias connected and pushed the Bot token over itself
(card #0057). This ends, for a lease alias, the dependency on Terry's entry that E2.01 and E3.03
found (#0028). Times are Pacific, the laptop's zone. The first run, below, was made against
5fabf9c. Review then simplified `ssh-proxy.cmd` (no read-back through `%TEMP%`, and the tunnel's
exit code kept), gave the push's ssh `-o BatchMode=yes`, and made the alias checks
case-sensitive, so the run was repeated against 660a084; that second run follows the first, and
the first run's facts it supersedes are marked.
- **The lease.** `.instance-id` was copied into the story's worktree, so the default ProxyCommand
  named the worktree's new `ssh-proxy.cmd`. `bin\agentspace.cmd lease create --project t2verify
  --ttl 1h`, run from the worktree, exited 0 with state `ready` and the alias
  `agentspace-t2verify-1940a085`. The config already had `Include agentspace.d/*` on line 1, so
  `create` left it unchanged (same SHA-256). `ssh -G` on the alias showed `proxycommand
  C:\Windows\System32\cmd.exe /d /c "<worktree>\scripts\ssh-proxy.cmd" agentspace-t2verify-1940a085`.
- **Terry's entry was removed for the test, and nothing else.** The config was copied aside and
  hashed first. Then the `Host agentspace` line and its 11 indented lines were removed, leaving
  the `Include` and the two comment lines above the block. `ssh -G agentspace` then resolved to a
  bare host named `agentspace` with ssh's default keys and no ProxyCommand.
- **The push rode the lease's certificate.** The push stamp was set aside as the last step, and
  `ssh <alias>` ran a check command from a non-interactive PowerShell 7. The box was already
  running. The connection started at 5:08:33pm and exited 0 at 5:08:42pm.
  - `up`'s stderr printed `Sending the localswim Bot token to the instance...`, and the nested
    `up` printed `Ready` and did not push again.
  - sshd logged the push's nested login at 5:08:40pm as `ED25519-CERT ... ID 1940a085-... (serial
    0) CA ED25519 ...`, the lease's certificate, not Terry's key. Its session opened and closed in
    that second, and the outer login followed at 5:08:41pm with the same certificate.
- **How the push was proven, without the token.**
  - `bot.env` had 96 bytes, mode 600 and two lines, and its modification time was 5:08:40.413pm,
    7 seconds after the connection started, so it was this connection's write.
  - Its `sha256sum` equalled the hash the laptop would push. That hash was computed by
    `agentspace.ps1`'s own `Get-BotEnvHash`, loaded from the script's syntax tree, over content
    built as `Push-Localswim` builds it; only the hash was printed.
  - The stamp came back equal to the one set aside.
- **The board answered on the box.** The connection's `RemoteForward` lines bound 127.0.0.1:8811
  and :53147, and `localswim board list` returned the `agentspace` board.
- **The config was restored byte for byte** by a `Copy-Item` of the copy, in a `finally` step. Its
  SHA-256 matched the one taken before any change (752 bytes) right after the restore, and again
  after the lease was released.
- **The no-argument path still pushes over `agentspace`.** With the config restored and the stamp
  set aside again, `ssh -o ProxyCommand=<worktree's ssh-proxy.cmd, no argument> agentspace` exited 0
  at 5:09:06pm. sshd logged the push's login at 5:09:04pm as `ED25519 SHA256:...` with no `ID`
  (Terry's key), `bot.env` had the same size, mode and SHA-256 with a modification time of
  5:09:04.382pm, and the stamp came back equal. Plain `ssh agentspace`, through the main
  checkout's unchanged proxy, also connected and exited 0, with no push due. Superseded by the
  second run's no-argument check, against the simplified proxy, below.
- **`ssh-proxy.cmd`'s argument check refused a bad alias through ssh.** With `-bad` after the
  script in the ProxyCommand, it printed its `takes at most one argument` message and started
  nothing, and ssh exited 255 with `Connection closed by UNKNOWN port 65535`. It was run once, not
  retried (D14). That check, and the read-back through `%TEMP%` behind it, were dropped after
  review: the outer `cmd.exe` parses the whole ProxyCommand line before `ssh-proxy.cmd` runs, so
  the gate is `lease-alias.ps1`'s exact check, and `up` now refuses `-bad` with its own `-Alias`
  message before any ssh (`scripts\test-push-localswim.ps1`). Superseded by the second run's
  check of a second argument, below.
- **The lease was released** (`lease release` exited 0). Its alias file and key folder were gone,
  `agentspace.d` was empty, the `Include` stayed, and the copied `.instance-id` was deleted.
- **`up` prints `Ready: <instance ID>` to the caller's stderr.** A check that captures a
  ProxyCommand's stderr therefore captures the instance ID, and it MUST withhold those lines from
  anything committed or reported.
- **Not tried in the first run:** a connection from a stopped box through the new path, and the
  desktop app through it. The second run's first connection started from a stopped box
  (superseded for that item, below).

**The second run, against 660a084 (2026-11-17).** Done the same way as the first, from a
non-interactive PowerShell 7, with Windows OpenSSH alone. The config was copied aside and hashed
first, `.instance-id` was copied into the worktree, `lease create --project t2verify --ttl 1h`
ran from the worktree, Terry's `Host agentspace` line and its 11 indented lines were removed, the
expected hash was computed by `Get-BotEnvHash`, and the stamp was set aside as the last step.
- **Two leases were created, one connection each.** The first,
  `agentspace-t2verify-1ab69770`, connected and pushed, but the check script did not print that
  connection's own output, so its board answer and `bot.env`'s modification time from that
  connection were not recorded. A second lease was then created and connected once, on a running
  box; its record follows. Nothing failed, so this was not a retry under D14.
- **The first connection started a stopped box through the new path.** The connection started
  at 5:27:26pm, EC2 launched the box at 5:27:29pm, and sshd logged the push's login at 5:28:08pm
  as `ED25519-CERT ... ID 1ab69770-... (serial 0) CA ED25519 ...`, with its session opened and
  closed in that second. The outer login followed at 5:28:10pm with the same certificate. The
  stamp came back equal to the one set aside, and `bot.env`'s SHA-256 equalled the laptop's.
- **The lease of record.** `lease create` exited 0 at 5:29:42pm with state `ready` and the alias
  `agentspace-t2verify-e2305470`, and left the config's SHA-256 unchanged. `ssh -G` on the alias
  showed `proxycommand C:\Windows\System32\cmd.exe /d /c "<worktree>\scripts\ssh-proxy.cmd"
  agentspace-t2verify-e2305470`, with the alias still `batchmode no`: BatchMode is on the push's
  ssh alone. With Terry's block removed, `ssh -G agentspace` again resolved to a bare host with
  ssh's default keys and no ProxyCommand.
- **The push rode the lease's certificate, with BatchMode on.** The connection started at
  5:29:42pm and exited 0 at 5:29:57pm. `up`'s stderr printed `Sending the localswim Bot token to
  the instance...` once. sshd logged the push's nested login at 5:29:55pm as `ED25519-CERT ... ID
  e2305470-... (serial 0) CA ED25519 ...`, its session opened and closed in that second, and the
  outer login followed at 5:29:56pm with the same certificate. So `-o BatchMode=yes` does not
  break a lease's push.
- **How the push was proven, without the token.** `bot.env` had 96 bytes, mode 600 and two lines,
  in a folder of mode 700 that held nothing else, and no `head`, `tr` or `sed` process was left.
  Its modification time was 5:29:55.375pm, 12 seconds after the connection started. Its
  `sha256sum` equalled the laptop's `Get-BotEnvHash`, and the stamp came back equal to the one set
  aside.
- **The board answered on the box.** Over the lease's connection, `localswim board list` returned
  the `agentspace` board (`c74ddc68-...`) and the `swimcoach` board.
- **The config was restored byte for byte** by a `Copy-Item` of the copy, in a `finally` step. Its
  SHA-256 matched the one taken before any change (752 bytes) right after the restore, after the
  lease was released, and at the end of the run, for both leases.
- **Both leases were released** (`lease release` exited 0, state `released`). Each alias file and
  key folder was gone, `agentspace.d` was empty, the `Include` stayed on line 1, and the copied
  `.instance-id` was deleted at the end.
- **The no-argument path still pushes over `agentspace`, with BatchMode on.** After the first
  lease was released, with the config restored and the stamp set aside again, `ssh -o "ProxyCommand=C:\Windows\System32\cmd.exe /d /c
  \"<worktree>\scripts\ssh-proxy.cmd\"" agentspace` exited 0. sshd logged the push's login at
  5:28:25pm as `ED25519 SHA256:...` with no `ID` (Terry's key), `bot.env` had the same size, mode
  and SHA-256 with a modification time of 5:28:25.792pm, and the stamp came back equal. Plain `ssh
  agentspace true`, through the main checkout's proxy, exited 0 at 5:28:35pm with no push due.
- **A second argument is refused before anything starts.** Before the second lease, with
  `agentspace extra` after the
  script in the ProxyCommand, `ssh-proxy.cmd` printed `takes at most one argument, the SSH host
  alias.`, no `up` output followed, and ssh exited 255 in 55 milliseconds with `Connection closed
  by UNKNOWN port 65535`. It was run once (D14).
- **The tunnel's exit code was not observed live.** ssh ends its ProxyCommand when the connection
  closes, so the code never reaches the caller, and observing it would mean forcing a failure on
  the box. `scripts\test-push-localswim.ps1` checks it with a stand-in tunnel that exits 7.
- **The `Ready: <instance ID>` rule held:** the check filtered every `Ready:` line and every
  instance ID from what it printed.
- **Still not tried:** the desktop app through the new path. E0.02-T03-S01 tried it (below).

**Findings from story E0.02-T03-S01 (2026-11-18).** D9 stands, and #0028 is closed for a lease
alias, the desktop app included. The evidence is in
[docs/runs/e0.02-t03-s01.md](runs/e0.02-t03-s01.md). Times are UTC.
- **With Terry's `agentspace` Host block removed, the lease alias pushed over the lease's
  certificate.** The push's nested login, at 02:19:09Z, was `ED25519-CERT ... ID 534bdf04-...`,
  and `bot.env` was rewritten inside it. The config was restored byte for byte, hash for hash.
- **The desktop app's own proxy pushed over the lease's certificate.** The app wrote
  `proxy-command.txt` with the alias's ProxyCommand, trailing alias included, at 04:24:30Z. Its
  `ssh.exe` ran it through `claude-ssh-proxy.exe`, and the push's nested login, at 04:24:42Z, was
  `ED25519-CERT ... ID 5034f839-...`. `bot.env` was rewritten 0.25 seconds later, inside that
  session, and the laptop's stamp came back equal to the one set aside.
- **Test connection did not show the push.** Terry saw only its closing `connection successful`
  line, not `Sending the localswim Bot token to the instance...`. A push from the desktop app
  MUST be confirmed on the box or by the laptop's stamp, never from the app's output.
- **Two `up`s on a stopped box both push.** With the stamp deleted and the box stopped, the
  recorder's connection over Terry's entry and the keeper's holder over the lease alias both
  started `up` within seconds, and sshd logged two nested logins at 04:17:18Z, one per
  credential. Each push wrote the same token, so nothing broke, but each push is a login.

## What the MVP leaves alone

### D10. Releasing a lease does not revoke its certificate

**Status: MVP only; replaced by card #0010, which D181 moved to v1.13, v1.18 since D205 (#0338); until it lands, D181 R3 keeps this as it is.**

**MVP only.** Release deletes the lease's key on the laptop, and the certificate stays valid until
it expires. TTLs are short, so the exposure is bounded. **Replaced by card #0010**, which pushes a
revocation list (KRL) to hosts.

**Finding from story E2.01 (2026-11-16):** sshd checks a certificate's validity only at login, so
neither release nor expiry ends a session that is already open. They stop new connections only.

**Findings from story E2.07 (2026-11-17).** D10 stands. `Remove-LeaseCredential` in
`scripts/lease-credential.ps1` releases a lease.
- **Release MUST delete the lease's alias file through `Remove-LeaseAlias` first**, which refuses an
  alias file that names another lease; nothing else is deleted then. It then deletes the lease
  folder under `%USERPROFILE%\.agentspace\leases` (D21) with its key, public key and certificate.
- **Release MUST NOT edit `~/.ssh/config`.** The `Include agentspace.d/*` line stays.
- **Release needs no CA and runs no CA check.** It does not revoke the certificate, which stays
  valid until it expires.
- **Release is idempotent.** A second call, or a call for a lease that never existed, succeeds and
  reports both removals as false.

**Findings from story E2.08 (2026-11-17).** D7 and D10 stand. One throwaway lease (project
`e208test`, a 7-minute certificate valid from 18:55:59 to 19:02:59 UTC) went through issue, alias,
login, expiry and release on the real box, through an `Include` in Terry's real `~/.ssh/config`,
which was backed up first and restored byte for byte afterwards (same SHA-256).
- **The alias logged in by certificate**, through `ssh-proxy.cmd` in the main checkout, at
  18:56:05 UTC. sshd logged `Accepted publickey for ubuntu from 127.0.0.1 port ... ssh2:
  ED25519-CERT SHA256:... ID <lease id> (serial 0) CA ED25519 SHA256:G05h...`, so the journal
  names the lease. Terry's own logins in the same window logged `ED25519 SHA256:...` with no `ID`.
  The README's Logs section shows how to search for it.
- **A session open at expiry kept running.** A loop started through the alias at 18:56:16 UTC
  printed every 30 seconds through the expiry at 19:02:59 and on to its planned end (last line at
  19:07:46 UTC), and ssh exited 0 at 19:08:18 UTC. sshd never ended it, as D10's E2.01 finding
  says.
- **After expiry a new login was refused.** One attempt at 19:03:30 UTC got `Permission denied
  (publickey)`, and sshd logged `Refusing certificate ID "<lease id>" serial=0 signed by ED25519
  CA SHA256:G05h...: Certificate invalid: expired`.
- **One expired attempt cost one certificate refusal, and ssh then offered the bare key.** With
  `IdentitiesOnly yes`, ssh offered the certificate and then the lease's plain key. Each offer most
  likely produced one `AuthorizedKeysCommand .../eic_run_authorized_keys ... failed, status 22`
  line from EC2 Instance Connect (D7, E2.04 finding), two in all, with the same fingerprint, since
  a certificate and its key share one. No `PerSourcePenalties` line was logged.
- **The refused connection stayed open on the box for two minutes after ssh gave up.** The client
  exited at 19:03:34 UTC, but its `sshd-session` lived on until sshd logged `Timeout before
  authentication for connection from 127.0.0.1` at 19:05:33 UTC, `LoginGraceTime`'s 120 seconds
  later. Most likely the Session Manager tunnel did not pass the close on to sshd: a refused
  client exits without sending a disconnect, while the open session's clean exit reached sshd as
  `Received disconnect ... disconnected by user` two seconds before ssh returned. A refused
  attempt through Session Manager therefore most likely holds a pre-authentication slot for two
  minutes.
- **That lingering refusal is penalised as `grace-exceeded`, not `authfail`.** `sshd -T` on the
  box reports `persourcepenalties ... authfail:5 noauth:1 grace-exceeded:10 ... min:15`,
  `persourcepenaltyexemptlist none`, `maxstartups 10:30:100` and `logingracetime 120`. sshd scores
  a connection once, so this attempt scored 10 seconds, below the 15-second minimum, which is why
  no penalty was logged. Two such refusals ending close together most likely reach the minimum
  and shut 127.0.0.1 out, which is every login, Terry's included. Separately, about ten lingering
  refusals within two minutes would fill `MaxStartups` and drop new connections whatever the
  penalties do. Exempting 127.0.0.1 from penalties does not free those slots, so card E3.01
  SHOULD also consider a shorter `LoginGraceTime`.
- **A second session through any alias gets `Warning: remote port forwarding failed` for 8811 and
  53147** while another session holds those forwards on the box. The login still succeeds; only
  the second session's forwards are lost. The lease alias and Terry's `agentspace` entry forward
  the same ports, so two concurrent sessions of either kind collide. This is D12's shared forward
  seen from the client side, and card #0008 replaces it.
- **Release removed the alias file and the lease folder**, and left `~/.ssh/config` alone, as the
  E2.07 findings say.
- **No token push was due**, so card #0026's hang was not met.

**Findings from story E3.03 (2026-11-17).** D10 stands. The swimcoach lease was released from the
main checkout with `bin\agentspace.cmd lease release a62cb513-...`, which exited 0 at 22:24:45
with state `released` and `released_at` 2026-11-17T22:24:45Z.
- **Release removed the lease's alias file and key folder, and left `~/.ssh/config` alone.**
  Afterwards `~/.ssh/agentspace.d` was empty, `%USERPROFILE%\.agentspace\leases\<id>` was gone,
  the config's SHA-256 was the same as before the release, and its line 1 was still `Include
  agentspace.d/*`. The `Include` stays on purpose (E2.06): it is how the next lease's alias is
  found.
- **`ssh agentspace` worked afterwards** (exit 0 at 22:24:58), through Terry's own entry.
- **Release ended nothing that was open.** At 22:25:56 the box still had the desktop app's
  22:12:49 connection (`server --serve`) and the holder's `sshd-session`, both opened under the
  lease's certificate; the app's 22:12:42 connection had closed by then, for a reason not
  established. The holder still held the forwards at 22:24:58. No `ccd-cli` was running on the
  box at release, so no agent turn was cut off. An open session is ended by closing it, never by
  release.

**Findings from story 0.02.T1.1 (2026-11-17).** D10 stands. Release still ends no open session,
but a session whose client has gone no longer lingers: since 0.02.T1.1, sshd drops it about 90
seconds after the box's side of it goes quiet (D12's 0.02.T1.1 findings, which give the
exception). The E2.08 mechanism is confirmed: the Session Manager tunnel never passed a killed
client's close on to sshd, and every dead session that had ended did so by `Timeout, client not
responding`, never by a disconnect. A live session open at release keeps running, as before.

### D11. Today's idle stop stays

**Status: MVP only; replaced by v0.08 (#0048), as D56 and D57 design.**

**MVP only.** The box still powers off after 60 minutes with no SSH or Session Manager session and
no CPU work. An agent holding a lease but doing nothing can still have the box stopped under it;
its next connection starts it again. **Replaced by v0.08 (#0048)**, which stops a project's host
when the project has no live leases (D25). It folded in card #0006.

**Findings from story E3.03 (2026-11-17).** D11 stands, but the box has a second stopper that does
not count sessions.
- **The CloudWatch backstop stopped the box under two open SSH sessions** (card #0043). Terry's
  E2.02 desktop-app connections had been open and quiet since 18:12. The on-box idle check logged
  `Active: SSH session open` at 21:04:36, and at 21:06:45 the box logged `Power key pressed short`,
  an EC2 stop from outside. The alarm `agentbox-idle-backstop` (3 hours averaging under 1% CPU)
  went to ALARM and logged `Stop EC2 Instance ... action completed successfully` at the same
  second. Both sessions died with the box.
- **So a lease whose agent stays connected but quiet for 3 hours loses its box**, sessions
  included, whatever the on-box check says; its next connection starts the box again. A working
  agent keeps the CPU above 1%, so this is not an MVP blocker (D19).

### D12. Board access is unchanged

**Status: MVP only; replaced by card #0008, and its hand-run holder by D30.**

**MVP only.** The first `ssh` connection still binds the localswim board's reverse forward for the
whole box, and every lease uses it, because every lease is `ubuntu`. **Replaced by card #0008.**
Per-project users (#0004), which it once had to land with, are OBE under D25: each project's host
has its own forward, so #0008 matters once two leases of one project share a host. v0.02 (#0045)
makes the one-lease case work unattended (#0042, #0044).

**Findings from story E3.03 (2026-11-17).** D12 stands, with a gap it did not foresee: the Claude
desktop app's own connection never holds the forward, so a desktop-app session reaches the board
only while some other connection holds it.
- **Before the run nothing held the forward.** At 20:42 nothing on the box listened on 8811 or
  53147 (`ss -ltnp`). Terry's two E2.02 desktop-app connections to the spike alias
  `agentspace-spike`, open since 18:12, were still up and held no forwards.
- **The desktop app clears every forward (card #0042).** The app's `ssh.exe` command lines, read
  from the laptop's process list, carry `-o ClearAllForwardings=yes`, beside `-o
  StrictHostKeyChecking=yes`, `-o ConnectTimeout=30`, `-o ServerAliveInterval=15 -o
  ServerAliveCountMax=3`, `-o ForwardAgent=no` and `-T`. Their `-o ProxyCommand=` names the app's
  own `claude-ssh-proxy.exe` with a file `%TEMP%\ccd-ssh-<random>\proxy-command.txt`, which held
  the alias's own ProxyCommand line unchanged. One connection runs a remote shell loop, the other
  the `sftp` subsystem.
- **So a lease alias's `RemoteForward` lines never apply to the app's own connection**, and the
  same holds for Terry's `agentspace` entry.
- **A desktop-app session that needs the board MUST have a holder open on the laptop for as long
  as it needs the board:** `C:\Windows\System32\OpenSSH\ssh.exe -N -o ExitOnForwardFailure=yes
  <alias>`. In this run the holder was started only after the app's push had landed, so it never
  pushed. It logged in by certificate under the lease ID at 22:12:47, and `sudo ss -ltnp` showed
  its `sshd-session` (shown as `sshd-session: ubuntu`, with no tty) holding 127.0.0.1:8811 and
  :53147. `curl` to 127.0.0.1:8811 from the box returned 200.
- **The holder is a workaround, not the fix.** Card #0042 (Backlog, not an MVP blocker),
  "Desktop-app sessions get no board: the app clears a lease alias's RemoteForward", tracks it.
- **A swimcoach agent worked a card on the board from a desktop-app session on the lease.** Terry
  opened a session on `agentspace-swimcoach-a62cb513` in `/home/ubuntu/swimcoach` and gave it a
  throwaway prompt. Through `scripts/localswim.sh` the agent listed the swimcoach board's 7 lanes,
  created swimcoach card #0057, "agentspace E3.03 lease check (throwaway)", in Backlog at 22:22:05,
  commented on it at 22:22:09 with the box's hostname and the time, and archived it at 22:22:13.
  The swimcoach board's activity log shows the three changes as `bot`, and the card reads back
  archived with one comment. The board reached the box through the holder's forwards: no other
  connection held them.
- **Opening a session made no new login.** sshd logged no certificate login after the app's two at
  22:12:42 and 22:12:49, and the app's `server --bridge` and `server --serve` stayed the same
  processes, so the session ran over the connections Test connection had opened. Which of the two
  carried the session was not determined. Every other login in that window was a check by the dev
  lead or the architect, with Terry's key.
- **Killing the holder on the laptop did not free the forwards on the box.** The holder's
  `ssh.exe` was stopped at 22:24:59, after release, and no proxy process was left on the laptop,
  but its `sshd-session` on the box still held 127.0.0.1:8811 and :53147 at 22:25:19. This is
  the E2.08 mechanism (D10): the Session Manager tunnel does not pass the close on to sshd.
  It still held them at 22:35:23, over 10 minutes later, checked once a minute. At 22:35:25 the
  dev lead killed that one `sshd-session` by its PID, after checking that it was the holder's (no
  tty, started 22:12:47), and both ports were free.
- **While a dead client's session holds the forwards, no other connection on the box can bind the
  board**, Terry's own sessions included. sshd's `ClientAliveInterval` defaults to 0, so it never
  probes a client that has gone. Card #0044 (Backlog) weighs setting it in
  `51-agentspace-logins.conf` against E3.01's grace-time reasoning. Until then a stale forward
  MUST be cleared by hand: find the `sshd-session` that holds the port with `sudo ss -ltnp`, check
  it is the one whose client has gone, and kill only that one.

**Findings from story 0.02.T1.1 (2026-11-17).** D12 stands, and the gap above is closed for a
dead client: sshd now drops its session, and the forwards with it, about 90 seconds after the
box's side of the session goes quiet. That is not a bound that holds whatever the box does: sshd
probes a client only after a whole interval with nothing to do on the session's sockets, so
steady activity on the box's side, such as calls to the board through a dead forward every few
seconds, puts the probe off (the watcher's finding below). The E3.03 rule to clear a stale forward
by hand is replaced by this, except in two cases:
- **A session that still holds the forwards 2 minutes after its client went MUST be cleared by
  hand as E3.03 says**, killing only the session whose client has gone.
- **A holder whose client is alive MUST be closed on the laptop, never killed on the box.**

The box runs OpenSSH 10.2p1 (`OpenSSH_10.2p1 Ubuntu-2ubuntu3.8`).
- **The values: `ClientAliveInterval 15` and `ClientAliveCountMax 5`**, in
  `box/system/51-agentspace-logins.conf`, with the reasoning in its comments. sshd drops a client
  that stays silent for (5 + 1) x 15 = 90 seconds while the box's side is quiet too, under the
  card's 2 minutes. `install.sh`'s `sshd -T` gate now checks all four keywords of that file.
  `agentspace.ps1 sync` installed it, and the drops below show both values in effect. The sync's
  own output was not kept with the run's evidence.
- **The check is `scripts/check-forward-release.ps1`**, run against a throwaway lease (project
  `agentspace-check`, created 23:32:40Z, released 23:51:42Z, both from the lease's entry in the
  laptop's `%USERPROFILE%\.agentspace\leases.json`) from its alias, twice.
- **A killed holder's session was gone, and both ports free, 86 to 90 seconds after the kill.**
  - Run 1 (`-BoundSeconds 90`, 23:32:46Z): the holder logged in at 23:32:53Z and held
    127.0.0.1:8811 and :53147, and was killed on the laptop at 23:32:57Z. sshd logged `Timeout,
    client not responding from user ubuntu 127.0.0.1 port ...` at 23:34:23.6Z. The box's 5-second
    sample at 23:34:24Z showed both ports free, and the check printed `Phase 1 passed: both ports
    free and the holder's sshd-session gone 89.9 s after the kill (bound 90 s)`.
  - Run 2 (`-BoundSeconds 120`, 23:43:24Z): the holder logged in at 23:43:30Z, was killed at
    23:43:34Z, and timed out at 23:45:00.4Z. Both ports were free, and its `sshd-session` pids
    gone, in the sample at 23:45:01Z. The check printed the same 89.9 s, against a bound of 120 s.
  - **sshd timed each drop from the last packet it had from the client**, not from the kill: the
    holders timed out 90.1 s after login, since each was killed 4 s after it, before its first
    probe. The check's 89.9 s also counts the kill itself and the 5-second sample, which is why
    run 2 used the card's 2 minutes as its bound rather than the 90 seconds itself.
- **An idle live session survived twice the bound.** Run 2's phase 2 opened `ssh -N -o
  ClearAllForwardings=yes <alias>` at 23:45:05Z and printed `Phase 2 passed: after 240.5 s the
  idle session is still connected and its sshd-session (pid ...) is still on the box`, then
  `Result: Pass.`, exit 0. It answered every 15-second probe. Once the check killed it, at
  23:49:16Z, sshd dropped it at 23:50:36.8Z, most likely 90 seconds after its last answer, which
  is 75 to 90 seconds after a kill. Run 1's idle session did the same: killed at 23:35:57Z,
  dropped at 23:37:14.0Z.
- **No desktop-app connection was open during either run.** Run 2's baseline line listed only
  the check's two watchers' `sshd-session` pids, and a `ps` at 23:36:25Z showed only the check's
  sessions and the session of the login that captured it. So the desktop app's
  ServerAliveInterval of 15 was weighed in the drop-in's comments, not tested live.
- **The watcher's own session outlived its client for 9 minutes.** The check's watcher runs a
  loop on the box that writes a sample every 5 seconds until a deadline. Run 1's watcher was
  killed at 23:35:57Z, but its `sshd-session` lived on until `Timeout, client not responding` at
  23:44:51.3Z, about 90 seconds after the loop's deadline. Run 2's watcher, killed at 23:49:16Z,
  was still on the box at 23:51:18Z, with its loop's deadline about 23:55:26Z. This shows the
  mechanism the drop-in's comments state: sshd probes only after a whole interval with nothing to
  do on the session's sockets, so steady output on the box's side puts the drop off. The tunnel
  takes those writes without error, so the loop does not notice its client has gone. The
  watcher clears every forward, so it never held the board's ports.
- **The journal line needs `_COMM=sshd-session`, not `-u ssh`.** `journalctl -u ssh` showed the
  `Accepted publickey` lines but none of the timeouts or `session closed` lines, most likely
  because pam_systemd moves a session into its own scope once it opens. `sudo journalctl
  _COMM=sshd-session --since ... | grep 'Timeout, client not responding'` finds them.
- **Run 1's phase 2 failed on a parser bug in the check, not on the box.** `ps -eo
  pid=,ppid=,args=` pads its columns, and the pattern `'^S (\d+) (\d+) (.*)'` allowed one space,
  so the check never saw an `sshd-session` pid, and phase 2 timed out waiting for the idle
  session's. Run 1's phase 1 result rests on the ports alone, and stands. The pattern is now
  `'^S\s*(\d+)\s+(\d+)\s+(.*)'`, and run 2 checked the holder's pids as well.

**Findings from story E0.02-T03-S01 (2026-11-18).** D12 stands for one lease at a time, and the
gap E3.03 found is closed by the keeper (D30): a desktop-app session reached the board with no
holder started by hand. The evidence is in [docs/runs/e0.02-t03-s01.md](runs/e0.02-t03-s01.md).
Times are UTC.
- **The keeper's holder held the forwards for the app's session.** On the box, `sudo ss -ltnp`
  showed one `sshd-session` holding 127.0.0.1:8811 and :53147, and the login behind it was the
  keeper's holder, by the lease's certificate. The app's own connections held nothing.
- **An agent in the app session worked a card on swimcoach's board.** Through
  `scripts/localswim.sh` it listed the board's seven lanes, created swimcoach card #0058,
  "agentspace T03 lease check (throwaway)", in Backlog, commented on it with the box's host name
  and the time (04:26Z), and archived it. The dev lead read the card back from the board: created
  04:26:00Z, one comment at 04:26:05Z, `archived: true`. The agent's own read-back showed
  `archived_at` null; that is localswim's response as observed, not chased here.
- **0.02.T1.1's bound held for both kinds of stop.** A killed holder's session timed out 79.5
  seconds after the kill, and a holder the keeper stopped at release timed out 86 seconds after the
  stop. Both ports were free in the next 15-second sample each time.
- **Archiving a desktop-app SSH session does not close its connections.** After Terry archived
  the session, the app's two `ssh.exe` processes (parent `claude.exe`, both started 04:24Z) and
  their sessions on the box were still up 3 minutes later, and release ended neither (D10). They
  carry no forwards, so they did not hold the board, but they keep the box's idle check from
  stopping it, and they keep a released lease's login open. The architect killed both by PID at
  04:45Z with Terry's approval. Card #0064 tracks the fix, outside this story.

## Defaults

### D13. arm64 is the default platform

**Decided.** When a request names no platform, it gets `linux/arm64`, because Graviton costs less
for the same agent work. `linux/amd64` is the planned second platform (v0.12, #0051, which folded
in card #0013), not a fallback.

## How the work is run

### D14. Roadmap horizons, epics before stories

**Status: Decided; its horizons were replaced by D26, and its story names for releases by D29.**

**Decided, Terry, 2026-11-16.** The roadmap runs from the MVP through Next and Later to Someday.
**Its horizons were replaced by D26 (2026-11-17):** releases v0.02 to v1.0, one epic each, then
After 1.0 and Someday. The rules on epics and stories below stand, except that a release's
stories are named `EX.YY-Tnn-Smm` (D29).
MVP epics go in Ready For Work, and post-MVP work goes in Backlog. An epic MUST NOT be broken into
stories until Terry says it is time for that epic. Someday ideas stay uncarded in
[roadmap.md](roadmap.md) until a real need shows up.

**Stories, Terry, 2026-11-16:**
- **A story's title is `EN.nn: title`**, where `N` is its epic's card number and `nn` is a
  zero-padded, 1-based number unique within the epic, for example `E2.01`. The `E` is there so a
  story reads as indexed by its epic (Terry, 2026-11-16), and docs, PRs and conversation MUST cite
  stories the same way. Branches use the lowercase form, `mvp/e2.06`; E2.02, E2.04 and E2.05 were
  already under way on `mvp/2.0x` branches when the rule came in, and keep them.
- **A story MUST be under 3 hours of estimated active work to reach Ready For Review.** One that
  cannot be broken down that far MUST go to Terry for discussion, not onto the board as is.
- **Stories go in Ready For Work, as children of their epic**, with their estimate and
  dependencies in the description.
- **An epic moves to In Progress when its stories are laid into Ready For Work, and stays there
  until its last story reaches Ready For Review.** **Restated by Terry, 2026-11-17:** an epic goes
  to In Progress as soon as work starts on any of its stories, and follows its last story to
  Ready For Review as soon as that story arrives there. The architect moves the epic both times.
  A release epic still in Backlog leaves it by Terry's hand (D29). Its description carries the execution plan by
  turn: each story starts in the first turn its entry gates are met, and the stories in one turn
  MUST be workable in parallel, in isolation from each other.

**Epic 2 went first, on purpose, to take the risk out of the MVP.** Every unknown that could
change the lease contract was in #0002 (certificates through the start-on-connect path, the
clients' handling of a certificate alias, sshd's trust rules), while #0001 is a CLI that writes
JSON. #0002 was broken down first, into E2.01 to E2.08 (#0018 to #0025), with its two risk-first
spikes at the front, and #0001 waits until #0002 has settled what the contract has to carry.

**Every MVP epic is broken down (Terry, 2026-11-17),** so that the swimcoach `MVP` milestone counts
real stories rather than epic placeholders. The architect laid them out the same day:
- **#0001 into E1.01 to E1.05 (#0035 to #0039):** the contract and schemas first, then the CLI
  skeleton beside the EC2 driver, then the commands.
- **#0003 into E3.01 to E3.03.** E3.01 (#0031) and E3.02 (#0026) were defects that MUST be fixed
  before a real project uses a lease: a lockout from refused logins, and a token push that hangs
  inside a ProxyCommand. Each became a story of #0003 under its own card number, rather than a
  duplicate. E3.03 (#0040) is the real project's run.
- **Defects #0027, #0028 and #0034 went to Backlog as post-MVP.** None blocks the happy path (D19).
  #0034's cause, an expired `aws login`, has a documented fix in the README.

**The execution plan by turn, across all three epics.** Stories in one turn run in parallel and in
isolation (D14); turns run in series (D16).

| Turn | Stories |
|---|---|
| T1 | E2.01, E2.03 |
| T2 | E2.02, E2.04, E2.05, E2.09 |
| T3 | E2.06 |
| T4 | E2.07 |
| T5 | E2.08, E1.01 |
| T6 | E1.02, E1.03, E3.01 |
| T7 | E1.04, E1.05, E3.02 |
| T8 | E3.03 |

E2.08, E3.01 and E3.02 each test logins on the one box, so no two of them share a turn. Until
E3.01 landed, no story was allowed more than one refused login within two minutes, since E2.08
found that two could shut every login out. **E3.01 landed on 2026-11-17 (PR #12), and that limit
is lifted:** 127.0.0.1 is exempt from sshd's penalties and a refused login is dropped after 30
seconds (D7's E3.01 finding). Refused logins still MUST NOT be retried in a tight loop: about ten
within 30 seconds would fill `MaxStartups`.

### D15. Staffing: one implementer and one reviewer per story, models by blast radius

**Status: Decided; for release stories its one implementer and one reviewer were replaced by D31.**

**Decided, Terry, 2026-11-16.** Models are named `Model/effort`, with no version, meaning the
latest.

- **Each story gets one implementer subagent, then one independent reviewer subagent.** A story
  of under 3 hours MUST NOT be split across implementers: the merge cost outweighs the time saved.
  **For release stories this was replaced by D31 (2026-11-17)**, which plans parallel subagents
  inside each story. The model-by-blast-radius rule below stands.
- **The model follows what a mistake would break, not how hard the story looks:**
  - **Fable/high** reviews only, and only where a miss is an auth bypass or a lockout.
  - **Opus/high** implements anything ambiguous or risky, and reviews anything touching keys,
    sshd or Terry's `~/.ssh/config`.
  - **Sonnet/medium** does well-specified, mechanical work.
- **The MVP's staffing** (#0002 on 2026-11-16, #0001 and #0003 on 2026-11-17):

| Turn | Story | Implementer | Reviewer |
|---|---|---|---|
| T1 | E2.01 Spike: cert login | Opus/high | Sonnet/medium |
| T1 | E2.03 CA key | Opus/high | Fable/high |
| T2 | E2.02 Spike: clients | Sonnet/medium | Sonnet/medium |
| T2 | E2.04 Box trusts the CA | Opus/high | Fable/high |
| T2 | E2.05 Issue key and certificate | Sonnet/medium | Opus/high |
| T3 | E2.06 Host aliases | Sonnet/medium | Opus/high |
| T4 | E2.07 Renew and release | Sonnet/medium | Sonnet/medium |
| T2 | E2.09 Laptop state out of AppData | Opus/high | Opus/high |
| T5 | E2.08 Prove on the box | Opus/medium | Opus/high |
| T5 | E1.01 Contract and schemas | Opus/high | Opus/high |
| T6 | E1.02 CLI skeleton and state file | Opus/high | Sonnet/medium |
| T6 | E1.03 EC2 driver boundary | Sonnet/medium | Opus/high |
| T6 | E3.01 Refused logins never lock out | Sonnet/medium | Fable/high |
| T7 | E1.04 create and get | Sonnet/medium | Opus/high |
| T7 | E1.05 renew, release and list | Sonnet/medium | Opus/high |
| T7 | E3.02 Token push in a ProxyCommand | Opus/high | Opus/high |
| T8 | E3.03 Swimcoach on a lease | Opus/high | Sonnet/medium |

The reasoning per row: E1.01 is the contract a clean-room rewrite builds from, so a mistake there
is the costliest to undo, and both roles are Opus/high. E1.03 to E1.05 write or delete keys and
aliases, so their reviewers are Opus/high. E3.01 changes sshd, where a miss is a lockout, so
Fable/high reviews it. E3.02 handles the Bot token. E3.03 is a live run whose output is findings.

### D16. Roles: architect, dev lead per turn, subagents per story

**Decided, Terry, 2026-11-16.**

- **The architect** is the agent session that owns this repo's design: the roadmap, these
  decisions and the board's epics. It independently reviews each story's pull request, then
  squash merges it into `main` and deletes its branch once it is approved.
- **A dev lead** is a separate Opus/high session per turn, named for it (for example
  "agentspace MVP T1"). It spins up the subagents that D15 names for every story in the turn and
  reviews each story's work itself. It then opens **one pull request per story** (Terry,
  2026-11-16), from a branch of its own named for the story (`mvp/e2.06`). A dev lead MUST NOT
  merge its own pull request.
- **Subagents** implement or review one story. They MUST NOT move cards or open pull requests.
- **Cards:**
  - The dev lead moves its turn's stories to In Progress when it starts them.
  - The architect moves each story to Ready For Review when its pull request is merged.
  - Only Terry moves a card to Completed.
- **GitHub does not let one account approve its own pull request**, and every session pushes as
  Terry. The architect's approval is therefore a review comment that says so, followed by the
  squash merge.
- **Turns run in series** (Terry, 2026-11-16). A turn's dev lead is archived once every one of its
  stories' pull requests is merged, and only then does the next turn's dev lead start. T2 to T8
  run this way, one after another, across all three MVP epics (D14).

### D18. The lease CLI is PowerShell 7

**Status: Replaced by D28.**

**MVP only. Replaced by D28 (Terry, 2026-11-17):** agentspace is Rust by v0.06, and PowerShell was
the lean prototype's alone. Originally **decided, architect, 2026-11-16; settles Q5's language
half.** The lease code (`agentspace lease`,
and the issuing, renewing and releasing that #0002 builds for it) MUST be written for PowerShell 7
(`#Requires -Version 7`), in files of its own under `scripts/`. `agentspace.ps1` stays a Windows
PowerShell 5.1 script, because `ssh-proxy.cmd` runs it as a ProxyCommand.

**Why:**
- The MVP's callers are all on the laptop (D8), and the laptop's tooling here is PowerShell.
- Go would bring a build step, and its cross-platform advantage matters only once leases are
  requested from somewhere other than the laptop, which is #0011's hosted API, not the MVP.
- PowerShell 7 drops the 5.1 quirks that cost stories E2.01 and E2.03 effort: the empty-argument
  problem and stderr turning into terminating errors.

**How the two scripts meet:** lease code that needs the CA checked MUST run `agentspace.ps1 ca`
and stop if it fails. It MUST NOT copy `Assert-Ca`. `ca` checks an existing CA and changes nothing
(D17), but on a laptop with no CA it creates one, which no host trusts until `sync` runs. That is
acceptable for the MVP, where the CA already exists.

**Terry left the language to the architect (2026-11-16):** pick what is easiest and fits the
problem. He reaches for Python when prototyping because it is friendly to junior developers. That
is worth weighing again for V1, but it does not move the MVP: the CA code (E2.03) and the issuing
code (E2.05) are already PowerShell, and switching mid-epic costs more than it saves.

**Q5's other half, the default and maximum TTL, stays with #0001.** Until then, issuing takes the
TTL as a parameter. D24 settled it in story E1.01.

### D19. The MVP's bar is the happy path

**Status: Decided; its happy-path bar for stories and reviews is MVP only, and D34 carries the hardening it deferred into v0.04's specs.**

**Decided, Terry, 2026-11-16:** "as it's a lean MVP, nothing gets us pot committed, we are largely
prototyping happy paths."

- **A story SHOULD prove its happy path end to end and stop there.** Edge-case handling,
  hardening and polish beyond the card's done-when SHOULD be carded as post-MVP work, not built.
- **Reviews SHOULD block only on:** a broken happy path, a security hole (an auth bypass, a key or
  token leak, a lockout), or anything that would be expensive to undo. Everything else is a note
  in the PR or a card.
- **The architect makes the MVP's design calls itself** and records them here, rather than
  stopping for Terry, unless a call would commit agentspace to something costly to reverse.
- **The MVP's code is expected to be thrown away.** Terry expects a clean-room restart for V1 or
  V2, so what the MVP MUST leave behind is what it learned (these decisions, the findings, the
  contract), not code worth keeping.
- **This is Terry's way of working, "plan to throw one away"** (Brooks, *The Mythical Man-Month*),
  in his words of 2026-11-16:
  - **Early drops find the requirements.** The MVP, and sometimes V1, are built as the work goes:
    move fast, see what sticks, and accept pivots, scope creep and the tech debt that comes with
    them.
  - **Once it stabilizes, the prototype becomes the requirements oracle.** The next drop is told,
    in effect, "that thing over there is 100% of what I want; build something that works exactly
    like it but is not a prototype".
  - **The next drop starts from zero, with no code reuse,** and MUST be a maintainable drop-in
    replacement for the prototype.
  - So the prototype's behavior SHOULD be easy to observe from outside (its contract, its JSON,
    its logs), because that is what the next drop will be held to.

### D20. The clean-room team gets specs and vision, never the prototype's code

**Decided, Terry, 2026-11-16.**

- **The team that rebuilds agentspace MUST NOT read the prototype's code to learn its intent.**
  The old code is a black box, so it cannot shape or taint the new design. The team MAY run the
  prototype and observe it, since that is what it is told to match (D19).
- **Intent and vision MUST live in documents**: [roadmap.md](roadmap.md), these decisions, and
  vision docs, written so they need no code to be understood.
- **Every interface MUST have a spec pedantic enough to leave nothing to guess:**
  - An HTTP API gets an OpenAPI spec.
  - A CLI gets an awscli-style reference: every command layer, every flag, every output field and
    every exit code, with help at each level that says the same thing as the reference.
- **Every JSON input and output MUST have a JSON Schema** (draft 2020-12), kept in the repo under
  `schemas/`, one file per document. The schema MUST be strict: `required` for every field that is
  always present, `additionalProperties: false`, and formats or patterns for IDs and times.
  Terry: strong formal interface specs matter, which JSON had long lacked next to XML's XSD.
- **Be very strict in what agentspace emits, and tolerant in what it accepts** (Terry,
  2026-11-16, the robustness principle). Inputs and outputs therefore get separate schemas:
  - **An output schema is as tight as the data allows.** One canonical form for every value: for
    example, a UUID is always a lowercase UUIDv4.
  - **An input schema accepts every reasonable spelling of the same value, and agentspace
    normalizes it on the way in.** A UUID MAY arrive in any case and is lowercased before use.
  - **The same holds for the formats themselves:**
    - **JSON** is accepted with any amount of whitespace, and emitted with none beyond what JSON
      requires. In PowerShell that is `ConvertTo-Json -Compress`, with `-Depth` set explicitly:
      its default depth of 2 silently flattens anything nested deeper.
    - **CSV**, if agentspace ever reads or writes it: any valid CSV is accepted, quoted or not,
      and it is emitted under one strict, written rule for quoting and line endings.
  - **Tolerance covers form, never meaning.** An input that could mean two different things, or
    that would be unsafe as given (a lease ID with a path separator, say), MUST still be refused
    with a clear error rather than guessed at.
  - **Lease IDs are UUIDv4s**, emitted lowercase and accepted in any case. Epic #0001 adopts this.
    E2.05's issuer takes whatever ID it is given, so the CLI MUST pass it the normalized form.
- **A schema is checked against the real output, not just written.** A CLI's scripted checks MUST
  validate what it prints against its schema. On the laptop that is PowerShell 7's `Test-Json
  -SchemaFile`, which handles draft 2020-12 (checked on 7.6, 2026-11-16).
- **The handoff is built before the rewrite starts**, as its own work (card #0030, now release
  v0.04, ahead of the Rust rewrite in v0.05 and v0.06; D28). In the MVP,
  `agentspace lease` gets its JSON schemas with epic #0001, since they cost little while the
  contract is being written. It SHOULD also have `--help` at every level.

### D21. Laptop state lives in %USERPROFILE%\.agentspace, never in AppData

**Decided, architect, 2026-11-17 (found during E2.02).** Everything agentspace keeps on the laptop
(the CA, lease keys and certificates, the localswim token hash) MUST live under
`%USERPROFILE%\.agentspace`. It MUST NOT live under `%LOCALAPPDATA%` or `%APPDATA%`. Story E2.09
moves it.
- **The instance-ID cache is laptop state too, so the rewrite MUST keep it under
  `%USERPROFILE%\.agentspace`** (architect, 2026-11-18, settling docs/operator.md's Q7 and
  docs/state.md's Q1). The prototype keeps it as `.instance-id` in the checkout, which this rule
  lists as a requirement the prototype does not meet. It is only a cache, rebuilt from the stack's
  output when missing, so a rewrite needs no migration from the checkout's copy. Build output
  (`.build\`) is not state, and MAY stay in the checkout.
- **`lease create` MUST NOT depend on the cache** (architect, 2026-11-18, from the clean-room
  review, #0080). The cache is the ProxyCommand's to read at connect time (D9), so a missing or
  stale cache fails the connection, never the create. The prototype's check at create is a
  difference the spec drops.

**Why:**
- **The Claude desktop app is MSIX-packaged, and Windows redirects every write that a packaged
  app's processes make under AppData into the package's own cache**
  (`%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Local\...`).
  - Every Claude Code session runs inside the app: the architect, the dev leads and their
    subagents. So when E2.03 "created the CA in `%LOCALAPPDATA%\agentspace\ca`", Windows put it
    in that cache, and E2.05 put its lease keys there too.
  - Inside the app, reads see the cache at the normal path, so every check passed.
  - Outside the app (Terry's own terminal, and the app's SSH-connection process), the real
    `%LOCALAPPDATA%\agentspace` did not exist. Terry confirmed it with `dir` on 2026-11-17.
- **What that broke:**
  - A lease alias's key paths resolve to nothing for any ssh started outside the app.
  - The token hash is invisible outside the app, so every connection from outside pushed the
    token again and hit #0026.
  - The CA private key lived in a cache that resetting or uninstalling the Claude app would
    delete.
- **The profile root is not redirected:** `~/.ssh` edits made from inside the app landed for
  real.

**How it applies:**
- Any file that a process outside the app must see, or that must outlive the app, MUST NOT be
  written under AppData by code that agents run.
- Evidence gathered inside the app about paths under AppData proves nothing about the world
  outside it. A check that matters MUST also run from outside, for example from Terry's own
  terminal.
- Moving the CA MUST keep its fingerprint, so hosts keep trusting it, and MUST re-apply D17's
  owner-only lockdown. Once the new copy is verified, the old copy in the package cache MUST be
  deleted, so only one copy of the key exists.

### D22. The architect keeps a 10-minute watchdog on each dev lead

**Decided, Terry, 2026-11-17.** The working rules are in [AGENTS.md](../AGENTS.md), "The
architect's watchdog on a dev lead", and `scripts/watchdog.ps1` keeps the timer.
- **The timer:** every status update from a dev lead resets it, and it fires after 10 minutes
  without one.
- **When it fires:**
  - If the dev lead is busy, mid-turn or waiting on its own subagents, nothing happens.
  - If it is idle, the architect nudges it to finish in one turn or answer `BLOCKED`.
- **Escalation:** two `BLOCKED` answers within 30 minutes end the watchdog and go to Terry.

**Why:** a dev lead that ends a turn without finishing, and without saying why, otherwise sits
idle until someone happens to look.

### D23. The architect is Terry's proxy

**Decided, Terry, 2026-11-17:** "you're my proxy".
- **Dev leads and subagents MUST bring questions meant for Terry to the architect.** The
  architect answers what it can.
- **The architect asks Terry only for what only he can do:** a check outside the Claude app, a
  click in its UI, or a call costly to reverse (D19).
- **A card waiting on Terry still goes to Needs Terry**, so it reaches his phone and pauses the
  swimcoach clock.

**Why:** questions from several sessions at once are noise on Terry's side. Most of them are
answerable from what the architect already knows.

### D24. A lease's TTL is 8 hours by default, at least 1 minute and at most 24 hours

**Status: Decided; its maximum is MVP only, and card #0010 revisits it.**

**Decided for the default and the minimum; MVP only for the maximum. Story E1.01, 2026-11-17;
settles Q5's TTL half.** The contract is [lease-api.md](lease-api.md), "TTL".
- **`create` with no TTL MUST get 8 hours.** `renew` with no TTL MUST reuse the lease's current
  TTL.
- **A TTL MUST be at least 1 minute and at most 24 hours, both inclusive.** A TTL outside that
  range MUST be refused with `out_of_range` (exit 2), and MUST NOT be clamped to the nearest limit.
- **Each certificate is valid from its issue time for the TTL.** `renew` issues a new one from the
  time of the call, so it MAY shorten a lease as well as extend it. Neither `renew` nor `release`
  revokes the previous certificate (D10), which stays valid until its own expiry, so after a
  shortening `renew` it outlives the lease's `expires_at`.
- **A certificate's valid-after SHOULD be back-dated by 5 minutes, for clock skew** (#0029;
  architect, 2026-11-18, for E0.04-T01-S02). A host whose clock runs behind the laptop's then
  accepts a new certificate at once. Its valid-before, and so the lease's `expires_at`, MUST stay
  its issue time plus the TTL, so the back-dating never lets a certificate log in after the TTL.
  The prototype does not back-date, so #0029's point is met in v0.05 (#0054).
- **A lease MAY be renewed any number of times.** There is no cap on a lease's total life; the
  maximum bounds each certificate, not the lease.

**Why:**
- **8 hours by default** is an agent's working session, a day of turns, and is the `--ttl 8h` of
  the roadmap's sketch. A lease that is forgotten loses its credential the same day.
- **24 hours at most, because neither release nor renew revokes (D10).** The maximum, and not a
  lease's `expires_at`, is the longest that any one leaked, released but copied, or renewed-over
  certificate can open a new connection. A day covers an overnight unattended run with no renew
  loop; anything longer renews, which E2.07 made cheap: it signs a certificate on the laptop and
  touches no host.
- **No cap on renewals,** because the exposure argument is about one certificate: a leaked
  certificate expires within the maximum however often its lease was renewed, and whoever holds
  the leaked copy cannot renew it, since renewing needs the CA key (D17).
- **1 minute at least,** so that a check of expiry (E1.04, E1.05) does not wait long. Below that,
  a login through start-on-connect (29 seconds from a stopped box in E2.01) and a few seconds of
  clock skew between laptop and box (E2.05) could use up the whole window.
- **Refused, not clamped (D5's spirit):** a caller that asked for 48 hours and quietly got 24 would
  lose new connections in the middle of its run, with nothing to tell it why.
- **The TTL is independent of D11's idle stop.** A lease stays `ready` while the box is stopped,
  and its next connection starts the box again.

**The maximum is MVP only. Card #0010 revisits it:** once a released certificate can be revoked,
the 24-hour bound protects only against a certificate that leaked from a lease still held, and a
longer maximum MAY then be chosen.

## After the MVP

### D25. One host per project

**Direction, Terry, 2026-11-17.** agentspace scales horizontally: each project gets a host of its
own, and every lease for that project lands on it. Terry's vision: a project asks for agent
capacity with its platform, profile, execution plan and staffing plan, and gets dedicated compute
big enough to run that plan.
- **A project's host is created by its first lease, and kept.** It is stopped when the project
  holds no live lease and started by its next one (v0.08, #0048). Its disk keeps the project's
  checkout, sign-ins and caches.
- **Its size comes from the lease:** a stopped host is resized to the size asked for (v0.09,
  #0049), and a size can be chosen from a plan (v0.10, #0050; D27).
- **Leases of different projects MUST NOT share a host.**
- **D1 stands:** nothing in a lease says which host serves it, or that the host is dedicated.

**Why a persistent host per project rather than a fresh host per lease:**
- **A fresh host starts empty:** no Claude Code, Codex or gh sign-ins, no checkout (D3's E3.03
  finding) and cold caches. Automating sign-ins (#0009, Q2) is the hardest problem left open, and
  this choice keeps it off the path to 1.0: Terry signs in once per project host instead (v0.07,
  #0047).
- **A stopped host costs only its disk**, and EC2 can change a stopped instance's type, which makes
  sizing a lease cheap.
- **Dedicated compute is the point.** A shared box cannot promise a project the CPU and memory its
  plan needs.

**What it changes:**
- **D3's isolation half:** the boundary is the project's host. #0004 (a Unix user per project) and
  #0007 (cgroup size classes) are OBE and archived.
- **D6:** a pooled driver's host serves one project. #0012 (packing leases across a shared pool) is
  OBE and archived.
- **Fresh hosts per lease, if ever wanted, come after 1.0** with #0009 and #0014.

**Changed for v0.12 (architect, 2026-11-26, D91):** a host is a project's on one platform. A
project MAY hold one host per platform, each made by its first lease there and kept; every
`linux/arm64` host keeps its names, and a host of any other platform carries the platform in them.
Leases of different projects still MUST NOT share a host.

### D26. Releases from v0.01 to v1.0, one epic each

**Decided, Terry, 2026-11-17:** "I would rather do a large number of smaller scope steps between
where we are and 1.0." The MVP is v0.01. Each later release is one epic, titled `vX.YY: title`, and
the releases are taken in order.
- **The minor number has two digits** (Terry, 2026-11-17, by retitling the epics): `v0.02`, not
  `v0.2`. So the releases sort in order, and v0.10 follows v0.09 everywhere.
- **1.0 keeps one digit: `v1.0`, not `v1.00`** (Terry, 2026-11-18). Two digits were needed only
  below 1.0, because the releases run to v0.12 before it (to v0.13 from 2026-11-18 until v0.13 was
  folded into v0.12 on 2026-11-19, below). Epic #0053 keeps its title.
- **The plan was first written with one digit** (v0.2 to v0.12). Docs and cards were rewritten to
  two digits the same day, except the swimcoach milestones `v0.2` and `v0.2-T1`, which keep the
  names they were first reported under (D29).
- **Plan from the board comes before `linux/amd64`** (Terry, 2026-11-19: "I'd like to be feature
  'complete' before switching focus to other lease platforms"). The two swapped numbers and kept
  their epics: #0052 is v0.11, and #0051 is v0.12. Neither depends on the other: reading a plan
  from an epic names no platform, and sizes it as v0.10 does. The platforms now run back to back,
  v0.12 then v0.13, so Windows builds directly on the driver that first serves two platforms.
- **v0.13 is folded into v0.12, and both platforms are built in parallel** (Terry, 2026-11-19:
  "let's double the platforms worked in v0.12"). Windows needs the multi-platform driver that
  `linux/amd64` was to bring, not the amd64 host itself. So v0.12's first turn is shared: the
  driver, the lease state and placement serve more than one platform, a project MAY hold one host
  per platform, and each platform gets its own seam (its image, its instance family and its
  bootstrap) so the two tracks touch different files. After it, the `linux/amd64` track and the
  `windows/amd64` track run as parallel stories in the same turns, and the release ends when the
  longer, Windows, does. #0081 is folded into #0051 and archived, as #0013 was, and v0.13 is not
  used: v1.0 follows v0.12.

| Release | Epic | What |
|---|---|---|
| v0.02 | #0045 | Unattended leases: #0042, #0044, #0028 |
| v0.03 | #0046 | Measure what an agent uses |
| v0.04 | #0030 | Clean-room spec package for the Rust rewrite (D20, D28) |
| v0.05 | #0054 | The lease CLI in Rust |
| v0.06 | #0055 | The operator in Rust; PowerShell retired |
| v0.07 | #0047 | A host per project (D25) |
| v0.08 | #0048 | Host lifecycle and cost guard |
| v0.09 | #0049 | Size classes |
| v0.10 | #0050 | Plan-sized leases; contract v1 (D27) |
| v0.11 | #0052 | Plan from the board |
| v0.12 | #0051 | `linux/amd64` and `windows/amd64` platforms, in parallel (D4; Windows added by Terry, 2026-11-18, as v0.13, #0081, and folded in 2026-11-19) |
| v1.0 | #0053 | A real project runs an epic on a plan-sized host |

- **A release number is not the contract version.** The lease contract stays v0 until a release
  changes an output (lease-api.md, "Versioning"); v0.10 is the first that does.
- **D14's rules on epics and stories stand.** A release epic MUST NOT be broken into stories
  until Terry says so, and its "Done when" is checked by a real run, not only by tests.
- **Like the MVP, 1.0 is done when a real project works through it** (#0053), not when the code
  works.

### D27. A host is sized by concurrency, never by model or effort

**Direction, architect, 2026-11-17; measured in v0.03 (#0046), applied in v0.09 (#0049) and v0.10
(#0050).**
- **A host's size MUST be chosen from the plan's peak concurrency**, meaning the most agents
  working at once in any one turn, times a measured per-agent footprint for the project.
- **A plan MAY carry each subagent's model and effort, and agentspace records them, but they MUST
  NOT change the size.** They MAY feed the TTL, since they predict how long a turn takes.
- **The footprint MUST come from measurement** (v0.03), never from an estimate.

**Why:** the model runs at Anthropic, not on the host. What loads the host is the agents' tool
calls: builds, test suites and browsers, run by subagents working at the same time. **A turn's
peak concurrency is the sum of its stories' staffing-plan peaks (D31), plus 1 for its dev lead.**
v0.10 sizes a host from those plan peaks (D27, D31).
- **Replaced, architect, 2026-11-18, in v0.03-T03:** this said that under D15 a story's
  implementer and reviewer run one after the other, so a turn's peak is about its number of
  stories plus its dev lead. D31 runs a story's subagents in parallel, and the measured turn
  peaked at 8 working agents against that estimate's 4.

**Measured in v0.03 (E0.03-T03-S01, 2026-11-18).** D27 stands. One turn, agentspace's own
v0.04-T01: 1 session, up to 7 subagents at once, on a 4-CPU box. Figures are peak, p95 and p50, and
the whole table is [docs/footprint.md](footprint.md).
- **The session's own process, paid once per session:** 0.14, 0.06 and 0.01 CPU cores, and 538.41,
  484.48 and 436.82 MiB PSS.
- **One working agent's tool calls,** the session's tool calls divided by its working agents (its
  subagents running plus its main agent): 0.11, 0.01 and 0.00 CPU cores, and 46.17, 0.00 and 0.00
  MiB PSS. The PSS figures are a floor, since a call that lives between two samples adds none.
- **The main agent alone,** its tool calls with no subagent running, undivided: 0.08, 0.03 and 0.00
  CPU cores, and 46.17, 0.00 and 0.00 MiB PSS.
- **The peak was 8 agents working at once,** 7 subagents plus the dev lead, which is D27's count.
  It is the sum of the three stories' plan peaks (2, 2 and 3) plus the dev lead, as the "Why"
  above now says. The estimate it replaced gave 4.
- **The turn was spec writing, which is light.** Its host peaked at 0.51 cores and 1.09 GiB.
  **v0.09 MUST measure a v0.05 turn again before it sets a size** (D33, #0049).

**Applied to v0.10 by D73 and D74 (architect, 2026-11-24).** The footprint multiplied is v0.06-T01's
host peak per agent working, doubled: half a vCPU and 2 GiB, one figure for every project until
v1.0 designs one per project (D73). A plan's peak concurrency is counted from each story's starts,
not from the peak its card states (D74).

### D28. agentspace is Rust by v0.06; PowerShell was the prototype's

**Decided, Terry, 2026-11-17:** cut over to Rust (first choice) or Go ("pretty far back second
place but would accept if much simpler than Rust") by 1.0. PowerShell was permitted only because
the MVP was a very lean prototype. **Replaces D18.**
- **The rewrite is the clean-room drop of D19 and D20.** v0.04 (#0030) writes the specs, and the
  Rust code MUST be built from them, never from the PowerShell code.
- **The lease CLI MUST be Rust from v0.05 (#0054), and the operator (`agentspace.ps1`,
  `ssh-proxy.cmd`) from v0.06 (#0055).** From v0.07 on, new product code MUST be Rust.
- **Not product, so not ported:**
  - The architect's process tools (`scripts/watchdog.ps1`, `scripts/report-milestones.ps1`) MAY
    stay PowerShell.
  - The shell that runs on a host (`box/`) stays shell. It configures Ubuntu, and Rust would add a
    build per platform without making it clearer.
- **Open defects against the PowerShell code** (#0027, #0029, #0034, #0041) MUST be carried into
  v0.04's specs as requirements, and each is OBE once the Rust version meets it.

**Why Rust and not Go:** Go is not much simpler for this work, which is what Terry's second place
required.
- Both have mature libraries for everything agentspace does: SSH keys and certificates, JSON Schema
  validation, the AWS SDK and file locking.
- Both shell out to the Session Manager plugin, as the prototype does.
- Both build single native binaries for Windows and Linux.
- Both toolchains are already on the laptop (cargo 1.99; Go 1.27, which builds localswim).

**Why at v0.04, and not just before 1.0:**
- **Every release from v0.07 on rewrites the driver** (hosts per project, lifecycle, sizes, plans).
  Built in PowerShell first, each would be written twice.
- **The PowerShell to port is the smallest it will ever be**, about 110 KB of product code.
- **v0.02 and v0.03 go first** because they are small, mostly on the box, and fix what blocks real
  use today.

### D29. A release's stories are `EX.YY-Tnn-Smm`, named for their turn

**Decided, Terry, 2026-11-17:** a release epic's stories are titled `EX.YY-Tnn-Smm: title`. "Sooner
or later we will hit double digit turns or stories, so let's plan for it now."
- **`X.YY`** is the release, as in its epic's title (D26).
- **`nn`** is the earliest turn in which the story's entry requirements are met, two digits.
- **`mm`** numbers the stories within turn `nn`, two digits. It is namespaced per turn, so it MUST
  restart at 01 in every turn: `E0.02-T03-S01`, then `E0.03-T01-S01`, `E0.03-T01-S02`,
  `E0.03-T02-S01`.

**This replaces D14's `EN.nn` for release epics.** MVP stories keep their `EN.nn` names.
- **The name is the execution plan.** A story's turn is read from its name, so laying out the turns
  and naming the stories are one step. A story whose entry requirements change MUST be renamed
  with them.
  - **Every turn is still laid out up front, and replanning is expected** (Terry, 2026-11-18).
    Laying out one turn at a time was adopted and walked back the same day. Terry: "it's okay to
    have to replan and adjust when unknowns are hit within a turn. I like having execution and
    staffing plans at the turn level and we can adjust as needed." When a turn's findings change
    a later turn, as v0.04-T02's sorting turned T03 into three new stories and pushed #0080 to
    T04, the architect re-plans those cards and renames them by this rule.
- **Docs, pull requests and conversation MUST cite a release story the same way:** `E0.02-T03-S01`.
- **Its branch is the name in lowercase, under `vX.YY/`**, as in `v0.02/e0.02-t03-s01`.
- **A release's turns are `vX.YY-Tnn`**, as in `v0.02-T03`, so they never collide with the MVP's T1
  to T8. Each turn is a swimcoach milestone of that name, and the release itself is one more,
  `vX.YY`, which counts all of its stories and never the epic.

**How the names got here, all on 2026-11-17, and what keeps an older form.** Terry asked for
`X.Y.nn`, then `X.Y.Tm.n` once the stories had dependencies, then padded the release to `X.YY`,
then settled on `EX.YY-Tnn-Smm` from v0.02's T3 on, with "no need to do any renaming for T2".
- **v0.02's T1 and T2 stories keep `0.02.Tm.n`:** 0.02.T1.1 (#0056), 0.02.T1.2 (#0058),
  0.02.T2.1 (#0057) and 0.02.T2.2 (#0059), on branches `v0.02/0.02.t1.1` and so on. Their turns
  are `v0.02-T1` and `v0.02-T2`.
- **v0.02's T3 story is the first under this rule:** E0.02-T03-S01 (#0060), in turn `v0.02-T03`.
- **The swimcoach milestones `v0.2` and `v0.2-T1` keep the names they were first reported under.**
  Renaming one would leave a stale card on Terry's phone, which only his word can stop.
- **Every other rule in D14 stands:** each story is under 3 hours of active work, it starts in
  Ready For Work as a child of its epic, and it carries its estimate and dependencies.

**The Terry-preset board does not let Bot move a card from Backlog to In Progress** (localswim's
README: that takes a `policy grant`). A release epic leaves Backlog by Terry's hand, so starting
a release is always his click. The architect MUST NOT grant Bot that move on its own.

### D30. A keeper on the laptop holds the board's forwards

**Status: Decided; built in v0.02.**

**Direction, architect, 2026-11-17; built in v0.02 by 0.02.T1.2 and 0.02.T2.2, shown in E0.02-T03-S01.**
Replaces D12's hand-run holder (card #0042).
- **A keeper on the laptop holds the board's forwards for as long as a lease is ready.** Each pass
  reads lease state read-only. With no holder running and a lease ready, it starts one, `ssh.exe
  -N -o ExitOnForwardFailure=yes <alias>`, through the ready lease that expires last.
- **It stops a holder whose lease is no longer ready**, so a holder never keeps a host up past its
  lease. Until v0.08 the on-box idle check counts the holder's session as activity, so the box runs
  while any lease is ready, which is v0.08's rule anyway.
- **It MUST NOT stop a process it did not start.** A PID is trusted only when its start time and
  command line match the keeper's own record.
- **One holder per host.** Only one connection on a host can bind the forwards (D12). Every lease
  is on one box until v0.07, which makes it one per project host.
- **It retries a holder that fails with backoff, never in a tight loop** (D14). A dead session
  keeps the ports until 0.02.T1.1's `ClientAliveInterval` bound drops it.
- **It runs as a logon scheduled task for Terry's user.** That is persistent configuration on his
  laptop, so it is registered only with his yes, in E0.02-T03-S01.

**Why not the ProxyCommand or `lease create`:**
- **A holder started by the ProxyCommand** belongs to the process tree of whichever connection ran
  it, the desktop app's included. It would die with that connection, or outlive it with nobody
  tracking it.
- **`lease create` is often an agent's tool call**, whose process tree is torn down when the call
  ends. It also cannot stop the holder when the lease expires, which no command marks.
- **A keeper that reconciles leases against one holder** handles every one of those cases, and is
  the shape a hosted control plane (#0011) would take anyway.

**Findings from story 0.02.T1.2 (2026-11-17).** D30 stands. `scripts/board-holder.ps1` runs one
pass of the keeper to the card's pinned interface, and `scripts/test-board-holder.ps1` checks it
against a throwaway state folder and a stub for `ssh.exe`
(`scripts/test-board-holder-stub.cmd`), never the box.
- **Only a holder started through CIM, `Win32_Process.Create`, outlives the pass.** The spike found
  that a holder started with `Start-Process` or `[Diagnostics.Process]::Start` dies when the
  starting pwsh's Job Object is torn down, as when an agent's tool call or a task ends. Only one
  started through `Win32_Process.Create` survived.
- **cmd's `>>` opens the log without write sharing.** With a wrapper `cmd /c "... >> log"`, a new
  holder failed at once while any earlier process still held the log. That is why the keeper does
  not use one.
- **The hidden `-Launch` parameter is a self-relaunch shim.** `Win32_Process.Create` cannot set a
  process's standard handles, so it starts the script again with `-Launch <request>`, and that
  launcher calls `CreateProcess` for the holder with:
  - Stdin from `NUL`.
  - Stdout and stderr on one append-only handle to `board-holder-ssh.log`, shared for read, write
    and delete.
  - No window, and breakaway from a job where that is allowed.

  Code outside `scripts/board-holder.ps1` MUST NOT call `-Launch`; it is not part of the pinned
  interface.
- **A launch request is claimed by creating a claim file with `CREATE_NEW`, never by a rename.**
  A trial of four launchers renaming one request to one name had two of them succeed, and start
  two holders, in 2 rounds of 9: the loser's rename of a file already given that name succeeds
  too. With the claim file, the same trial started exactly one holder in 12 rounds of 12.
  - A launcher claims the request before it starts anything, and one that cannot claim it starts
    nothing. So a second launcher, from a `Win32_Process.Create` retry after a call that threw but
    had made one, starts nothing.
  - A pass that gives up waiting, or whose create failed, withdraws the request by claiming it
    itself. If a launcher claimed it first, the pass waits up to 60 more seconds for its answer,
    and records the holder if one comes.
  - The request also carries a deadline, past which a launcher that claims it starts nothing.

  What this guarantees, and no more: a holder the launcher starts is recorded by its pass, unless
  the launcher claimed the request and then gave no answer within those 60 seconds, or the record
  could not be written and the holder could not be stopped. In both cases the pass logs `failed`
  with a reason that says a holder may be running, or runs, unrecorded.
- **A stop that fails keeps the record.** When the stop could not open the holder with the right
  to terminate it (one started elevated, met by a pass that is not, say), or stopped nothing for
  another reason while the recorded holder still runs, the pass logs `failed` and keeps the
  record, so the next pass tries again. `stopped` is logged only when the recorded holder is gone.
- **Exit codes, by the architect's ruling (2026-11-17):** 0 when the pass ran, `failed` included,
  and when it was skipped because another pass held `board-holder.lock` (logged `skipped
  lease=- alias=- pid=- reason=locked`, never `idle`); 1 when lease state could not be read or the
  pass met an error it does not handle, with a `failed` line; 2 for a usage error, such as an
  unknown argument or a `-Now` that is not a time, as for the lease CLI, with nothing logged.
- **The record names the holder process itself:** `ssh.exe` for an exe, or the `cmd.exe` running
  the batch for a `.cmd` stand-in. It never names a wrapper or the launcher.
- **Identity is the PID plus the process start time to the millisecond** (`GetProcessTimes`, UTC),
  which is what defeats PID reuse. The record keeps only the pinned fields: `pid`,
  `process_started_at`, `lease_id` and `alias`.
- **The command line is matched structurally, never byte for byte.** The first build compared it
  exactly with the keeper's own quoting, so it never trusted a holder started any other way, the
  tests' `Start-Process` stand-ins included. The matcher (`HolderCommand.Matches`) now:
  - Splits the line by `CommandLineToArgvW`'s rules, so quoting and spacing do not matter.
  - Compares the program with `-SshExe` as Windows paths, case ignored. For a `.cmd` or `.bat`, it
    also accepts `<System32>\cmd.exe /c`, with or without `/d`, after cmd's own outer quote
    stripping.
  - Requires the arguments after the program to be exactly `-N -o ExitOnForwardFailure=yes
    <alias>`, the alias compared exactly.

  The pass's trust check and the stop's re-check on its open handle MUST use this one matcher. It
  checks itself against the keeper's own form, `Start-Process` of an exe and of a `.cmd`, paths
  with spaces, and near misses at the start of every pass, and a pass whose matcher fails trusts
  nothing.
- **A process that fails either check is never touched.** Its record is dropped, it is left
  running, and a holder is started afresh if a lease is ready.
- **The stop takes down the recorded tree only.** It goes leaves first, and each child is checked
  on its own handle against its parent's PID and creation time. There is no `taskkill` and no
  sweep by command line. So a ProxyCommand child already orphaned by a dead parent is left alone,
  and the dead session is then freed on the box by 0.02.T1.1's `ClientAliveInterval` bound.
- **A pass that stops a holder does not start one in the same pass.** The next pass does.
- **Known follow-ups, not done:**
  - `board-holder-ssh.log` grows without bound.
  - Each pass compiles its C# type, which takes about 1 to 3 seconds.

**Findings from story E0.02-T03-S01 (2026-11-18).** D30 stands, with two gaps. The architect
carded their fixes as v0.02-T04 stories, and this story changes neither the keeper nor its task.
The evidence is in [docs/runs/e0.02-t03-s01.md](runs/e0.02-t03-s01.md). Times are UTC.
- **The logon task was registered with Terry's yes**, from the main checkout, at 02:22:25Z. Every
  setting read back equals `install-board-holder.ps1 -DryRun`. It stays registered.
- **Unattended, the keeper started a holder for each ready lease, kept it, and stopped it at
  release.** Each holder logged in by its lease's certificate and held both ports. Each record
  matched its process to the millisecond. After each release, the next pass logged `stopped`,
  removed the record, and then logged `idle`.
- **A killed holder was replaced, but the keeper's early retries stretched the outage.** The
  recorded holder was checked against its record and killed by PID at 04:29:21Z. The keeper
  started new holders at 04:29:30Z and 04:30:31Z, while the dead session still held the ports, so
  each exited under `ExitOnForwardFailure`.
  - **Each failed holder left a session on the box that also waited out the 90-second bound**,
    timing out at 04:31:08Z and 04:32:09Z.
  - The second attempt's login, at 04:30:39Z, came one second before the dead session timed out at
    04:30:40Z. The backoff
    then put the third attempt at 04:32:02Z, and it took the ports at 04:32:10Z. **The board was
    gone for 2 minutes 49 seconds, against a bound of about 90 seconds.**
  - **The fix to weigh:** after it loses a holder, the keeper SHOULD wait out the bound, or watch
    for the ports to come free, before it starts the next one.
- **Task Scheduler did not restart a crashed keeper.** The keeper's pwsh was checked and killed by
  PID at 04:32:59Z. The launcher exited within 3 seconds with `LastTaskResult` 0xFFFFFFFF, and
  the task went to Ready. Three minutes later it was still Ready, though RestartCount 3 and
  RestartInterval PT1M read back as registered.
  - **In this run Task Scheduler did not restart an action that exited non-zero.** Its
    restart-on-failure most likely covers only a task that fails to start, so a crashed keeper
    SHOULD be taken to stay down until the next logon. This was seen once, and the laptop's
    TaskScheduler/Operational log is disabled, so it holds no events to say more.
  - **The holder outlived its keeper**, since it was started through `Win32_Process.Create`. It
    kept the ports, unsupervised.
  - **The task was started by hand** (`Start-ScheduledTask`, definition unchanged) at 04:36:13Z,
    with the architect's approval. The new keeper's first pass, at 04:36:14Z, logged `kept ...
    pid=<the recorded holder>`. It adopted the holder, with no new holder and no new login.
  - **The fix to weigh:** a restart that does not rely on the action failing to start, such as a
    launcher that restarts the keeper, or a repeating trigger with `MultipleInstances IgnoreNew`.

**Change from story E0.02-T04-S02: the task gets a second trigger that repeats every minute.**
D30 stands. `scripts/install-board-holder.ps1` builds the task with two triggers, and every other
setting is as before.
- **The AtLogOn trigger is kept**, and the principal stays Interactive, current user, Limited. A
  crashed keeper is therefore started again only while Terry is logged on.
- **The second trigger is a `Once` trigger from registration with a repetition interval of PT1M and
  no duration.** A repetition with no duration is indefinite in Task Scheduler. Built on the
  laptop's PowerShell 7 ScheduledTasks module, `New-ScheduledTaskTrigger -Once -RepetitionInterval`
  gives `Interval` PT1M and an empty `Duration`.
- **`MultipleInstances IgnoreNew` makes a firing while the keeper runs a no-op.** One that finds the
  keeper gone starts it within a minute, and its first pass adopts the recorded holder.
- **RestartCount 3 and RestartInterval PT1M stay.** RestartCount did not restart a keeper whose
  action exited non-zero in E0.02-T03-S01, so the repeating trigger, not RestartCount, is what
  brings a crashed keeper back. That RestartCount covers only a task that fails to start is the
  most likely reading of one observation, since the Operational log was disabled, and not a
  finding.
- **The time trigger's start is in UTC.** `New-ScheduledTaskTrigger -Once -At (Get-Date)` writes
  `StartBoundary` in UTC with a `Z`, so a change of the laptop's time zone does not move the
  repetition. A reviewer confirmed that a `TimeTrigger` with a past `StartBoundary` and no
  `Duration` keeps firing across reboot and logon: 22 tasks of that shape are on this laptop,
  Windows' own among them.
- **A re-registration MUST NOT run while a keeper does, and the installer refuses one.** The
  install compiles the launcher to `%USERPROFILE%\.agentspace\BoardHolderLauncher.exe`, which
  fails while the task runs that exe, and stopping the task ends only the launcher (below), so a
  registration then would start a second keeper beside the old one. A real install therefore exits
  2 while the task is Running or a pwsh runs `<repo>\scripts\board-holder.ps1 -Watch`, and names
  the keeper's PID. It stops and kills nothing itself. Before a re-registration the task MUST be
  ended and the keeper's pwsh stopped by its checked PID; the holder keeps running, and the keeper
  the install starts adopts it.
- **End in Task Scheduler stops only the launcher.** Found in E0.02-T04-S03's live check
  (2026-11-17, about 9:29pm Pacific): `End-ScheduledTask` on the task killed
  `BoardHolderLauncher.exe` but left the keeper's pwsh running, and the holder survived too. The
  next firing of the repeating trigger therefore starts a second keeper beside the first. Card
  #0067 (E0.02-T05-S01, "One keeper at a time") covers that two-keeper risk, and this story does not fix it.
  To stop the keeper, the task MUST be ended and then the keeper's pwsh stopped by its checked
  PID; to keep it stopped, the task MUST also be disabled or removed with `-Uninstall`.
  `-Uninstall` ends the task with `Stop-ScheduledTask` before unregistering it, so it most likely
  leaves the keeper's pwsh running the same way (not yet observed), and that pwsh MUST still be
  stopped by its checked PID.
- **The read-back shows both triggers and the repetition**, in `-DryRun` and after a real
  registration: `Trigger 1`, `Trigger 2` (with its `StartBoundary` and `EndBoundary`), and
  `Repetition 2: Interval=PT1M Duration=indefinite`.
- **Live run (E0.02-T04-S02, 2026-11-17, Pacific time): passed**, with a holder running for a
  throwaway lease. The installer ran from an untracked copy in the main checkout, so the task
  points there as it will after the merge, and the copy was deleted at once.
  - **Refusal:** at 9:44pm an install while the keeper ran exited 2 and left the task's exported
    XML unchanged. It named no keeper PID, because the launcher quotes each argument
    (`board-holder.ps1" "-Watch"`) and the match then required whitespace before `-Watch`; it
    refused only because the task was Running. With the task ended and an orphaned keeper alive,
    it would not have refused. `Test-KeeperCommandLine` now matches after a quote too, and a test
    checks the quoted form.
  - **Re-registration:** the task was ended, which killed only the launcher, and the keeper's pwsh
    was stopped by its checked PID; the holder survived. The install at 9:44:48pm exited 0 and read
    back `Trigger 1: AtLogOn`, `Trigger 2: Once ... EndBoundary=none` and
    `Repetition 2: Interval=PT1M Duration=indefinite`. The new keeper's first pass logged
    `kept ... pid=<holder>`.
  - **Crash:** the keeper's pwsh was killed by its checked PID at 9:45:13pm. Task Scheduler ran the
    task again at 9:45:50pm, 37 seconds later, and the new keeper's first pass logged
    `kept ... pid=<holder>`: no new holder, and no new login on the box.
  - **One keeper:** 22 samples 10 seconds apart over 224 seconds, about 4 firings, each showed
    exactly one launcher and one keeper pwsh, with the same PIDs throughout. An ignored firing
    sets LastTaskResult to 0x800710E0, which is IgnoreNew at work and not a failure.

**Findings from story E0.02-T04-S03 (2026-11-17).** D30 stands, with the first gap closed: the
keeper waits out a dead holder's release. `scripts/board-holder.ps1 -Watch` takes
`-ReleaseGraceSeconds <n>`, a whole number from 1 to 86400, 95 by default: 0.02.T1.1's
`ClientAliveInterval` 15 times `ClientAliveCountMax` 5, plus 20 seconds for the probe already in
flight.
- **The evidence was E0.02-T03-S01's.** The holder was killed at 8:29:21pm Pacific. The keeper
  started new holders at 8:29:30pm and 8:30:31pm while sshd still held the old forwards, and sshd
  released them at 8:30:40pm, 79.5 seconds after the kill. The third holder took the ports at
  8:32:10pm, 2 minutes 49 seconds with no board, where about 90 seconds would do. Each failed
  holder had also left a session of its own for sshd to time out.
- **The rule.** A tracked holder is one the keeper started, or adopted when a pass logged `kept`
  for a holder it had not started. When a look finds it dead, the keeper MUST NOT start a holder
  until `-ReleaseGraceSeconds` has passed, counted from that look. Each wait logs `<time> grace
  seconds=<n>`, with the seconds actually waited.
- **When the grace does not apply.** A keeper that has had no holder, such as one that starts with
  no holder recorded, starts its first holder at once. **The card was ambiguous about a
  holder the keeper stopped because its lease ended, and the architect ruled it on 2026-11-17:**
  every holder that follows a holder the keeper started or adopted waits the release grace from
  that holder's end, whether it died or the keeper stopped it. The stop is `TerminateProcess`,
  which leaves the box's session holding the shared forwards (D12), so a holder started at once
  for the next lease would fail on ExitOnForwardFailure. "Starts at once" covers only a keeper
  that has had no holder. After a stop the next wait is the grace, logged `grace seconds=<n>`,
  with the `-IntervalSeconds` floor; if nothing else is ready, the only cost is a later idle pass.
  **A holder the keeper stops because its record could not be written gets no grace:** the stop
  runs milliseconds after launch, before ssh can have connected and bound the forwards, so
  nothing is held on the box. The grace keeps no state after its wait.
- **With the backoff.** The backoff for fast failures is unchanged. When both apply, the keeper
  waits the longer of the two, never their sum, and logs one line: `backoff seconds=<n>` when the
  backoff is at least the grace, else `grace seconds=<n>`. An adopted holder counts as proven,
  because its age is unknown, so its exit gets the grace and is not a fast failure.
- **Bounds.** Every wait is at least `-IntervalSeconds`, as before (D14). One exit gives one
  bounded sleep, and the pass after it starts a holder, so the grace cannot keep the board down
  for good. No wait is longer than the greatest of the grace, `-BackoffMaxSeconds` and
  `-IntervalSeconds`: the grace is a floor under the backoff, not an addition to it. A grace set
  above `-BackoffMaxSeconds` therefore waits the grace.
- **Live run (E0.02-T04-S03), passed.** A keeper adopted the running holder, and the holder was
  killed by its PID after the PID was checked against its record, at 9:29:59pm Pacific. The keeper
  logged `grace seconds=95` at 9:30:14pm. The box's old session timed out at 9:31:22pm, 83 seconds
  after the kill. The new holder started at 9:31:49pm, 110 seconds after the kill, and took both
  ports on its first attempt (`sudo ss -ltnp` at 9:32:21pm), with no failed holder between. The
  board was down 1 minute 56 seconds, against 2 minutes 49 seconds before the grace.
  - **End in Task Scheduler left the keeper's pwsh running** (it stopped only the launcher), so
    that keeper was stopped by its checked PID. Card #0067 (E0.02-T05-S01) fixes it.

**Findings from story E0.02-T05-S01 (2026-11-17).** D30 stands, with the two-keeper gap closed.
`scripts/board-holder.ps1 -Watch` holds `board-holder-keeper.lock` in the state folder for its
whole life, so one keeper runs at a time.
- **The rule.** A second `-Watch` that finds the lock held tries once, logs `<time> another keeper
  is running pid=<n>` (`pid=-` when the file cannot be read), and exits 0 without a pass or a
  wait. An error other than a sharing violation when taking the lock logs a `failed` line and exits
  1, so a keeper never loops without the lock and the task's repeating trigger tries again in a
  minute. A one-pass run does not use this lock and keeps `board-holder.lock` as before.
- **The lock is the OS's.** It is a `FileStream` opened with `FileShare.Read` and kept open until
  the process ends, so a keeper that is killed releases it. The PID written in the file is for the
  log line only; the share mode is the lock, so the PID can be stale when something other than a
  keeper holds the file (a scanner, for a moment), and the next firing tries again. The holder
  does not inherit it: the handle is not inheritable, and the `-Launch` launcher is created
  through `Win32_Process.Create`, outside the keeper's handle table and job, and passes the holder
  only its two log handles.
- **An orphaned keeper logs once a minute.** After End, until the orphan is stopped by its PID,
  each firing's keeper logs one `another keeper is running` line, about 90 KB of
  `board-holder.log` a day. That is accepted: End is a step Terry or an agent takes on purpose, and
  the README says to stop the keeper's pwsh after it.
- **Left out: the card's optional item.** `BoardHolderLauncher.exe` does not put pwsh in a
  kill-on-close job, so End in Task Scheduler still leaves the keeper running. Rebuilding the
  launcher exe needs a re-install of the task, and the lifetime lock already closes the gap that
  mattered: two loops, each with its own backoff, halved D14's spacing between tries. An orphaned
  keeper after End now keeps the board held, which is the safe side.

### D31. Each story's card names every subagent, run in parallel where reasonable

**Decided, Terry, 2026-11-17:** "Identify as much parallel subagent work as reasonable per story.
Each story should have each subagent model, effort level, and its tasking called out in the
staffing plan for the dev lead to fire up its subagents." The stories in one turn are already
independent and run in parallel (D14); this is parallel work inside one story. **Replaces D15's
one implementer and one reviewer per story, for release stories.** D15's rule that a model follows
the blast radius stands.
- **A story's card MUST carry its staffing plan.** It names every subagent with its `Model/effort`,
  its tasking, the files it owns, and when it starts: at launch, or after which other subagents.
  The dev lead launches subagents from it as written, from the story's worktree (AGENTS.md).
- **Subagents that run at the same time MUST own disjoint files.** Where their work meets, the
  card pins the interface before launch, so that neither waits on the other. The architect pins it
  when laying out the stories.
- **The shapes used, and why each is safe to run in parallel:**
  - **A researcher or spike** writes no repo files: it reads documentation, or experiments in a
    scratch folder. It feeds the implementer through the dev lead.
  - **A test author** writes the tests from the card and the pinned interface alone, at the same
    time as the implementer, and MUST NOT read the implementer's code until both are done. The
    tests then check the spec, not the code (D20's spirit).
  - **Two implementers** on disjoint files that meet only at a pinned interface.
  - **A verifier** runs the live done-when at the same time as the reviewer reads the diff.
  - **An observer** records evidence during a live run, over one connection, and writes no repo
    files.
- **Every story still ends with at least one independent reviewer**, who starts only when what it
  reviews is done.
- **Each plan states its peak:** the most subagents running at once. v0.03 (#0046) measures what
  concurrent agents cost a host, and D27 sizes hosts from it.
- **Parallelism that costs more than it saves is not planned.** A docs edit is folded into an
  implementer's tasking rather than given a subagent of its own.
- **Extended, Terry, 2026-11-21 (D63):** each story uses as many subagents as can be used
  effectively, with section drafters and one integrator where several hands write one file.

**v0.02's plans** (#0056 to #0060) peak at 3, 2, 3, 2 and 2 subagents. With two stories per turn,
T1 and T2 peak at 6 and 5 subagents at once, plus the dev lead.

### D32. A lease's box runs in the laptop's time zone

**Decided, Terry, 2026-11-17:** agents on the box are to report times as he reads them, and "as
long as they know I like H:MM[am/pm] like 1:34am or 12:56pm and the current time is 3:52pm -0700,
they can compute deltas from there." **Found in E0.02-T03-S01:** an agent in a desktop-app session
on the box wrote a board comment's time in UTC. Terry's global rule reads the zone from the system,
and on the box the system is UTC, so the rule was followed and still gave him the wrong zone.
- **The token push MUST also set the box's time zone to the laptop's.** The laptop converts its
  Windows zone to an IANA name (`TimeZoneInfo.TryConvertWindowsIdToIanaId`, for example Pacific
  Standard Time to `America/Los_Angeles`), and the box sets it with `timedatectl set-timezone`.
  `date` on the box then gives Terry's local time and UTC offset, and his global rule holds there
  unchanged. The box's copy of his `CLAUDE.md` MUST NOT be edited for it (README, "Rules").
- **The zone MUST be part of the push stamp**, so a laptop that has changed zone pushes again on
  its next connection. Terry travels, and the laptop's zone travels with him.
- **The zone MUST NOT put the token at risk.** A zone the laptop cannot convert, or that the box
  refuses, leaves the box's zone as it was and says so, and the token's push and its confirmation
  go ahead as before.
- **The system zone, not an exported `TZ`.** Ubuntu's `.bashrc` returns early in a non-interactive
  shell, so a session the desktop app starts might never read a `TZ` set there.
- **What it does not change.** Machine-readable timestamps keep their own form. journald stores UTC
  and only shows it in the system zone. The idle timer counts from its last run
  (`OnUnitActiveSec`), so a zone change never moves it. Evidence recorded in this file before D32
  stays in the UTC it was recorded in.
- **Carded as E0.02-T04-S01, v0.02's fourth turn**, which starts after T3 merges, because it changes
  the push that T3 is exercising live.

**How it is built (E0.02-T04-S01, 2026-11-17).** `Push-Localswim` in `scripts/agentspace.ps1`
carries the zone with the token:
- **Windows PowerShell 5.1 has no `TryConvertWindowsIdToIanaId`.** The method is .NET 6's, and 5.1
  runs on .NET Framework 4.8, which lacks it, while `up` runs in 5.1 under the ProxyCommand. So
  the push MUST use the method when the runtime has it, as PowerShell 7 does, and otherwise MUST
  ask the ICU that Windows ships (`icu.dll`) through `ucal_getTimeZoneIDForWindowsID`, with no
  region. That is the call .NET itself makes on Windows for the conversion, and both gave the same
  IANA name for every zone tried on the laptop. Any failure in either path sends no zone.
- **Windows PowerShell 5.1 compiles the ICU call with `Add-Type` on each `up`**, about 0.2 seconds,
  even when nothing is pushed, because the zone is worked out before the stamp is compared. This
  was accepted: it is small beside the connection, and a cached assembly would be one more file
  to keep in step with the script.
- **Seven legacy names MUST be mapped to their current IANA names on the laptop**, after the
  conversion and before the zone is checked. Both paths give CLDR's names, and for some Windows
  zones CLDR's name is a legacy one. The box runs Ubuntu with `tzdata` and without
  `tzdata-legacy`, so `timedatectl` refuses those names. Of the 139 names this laptop's Windows
  zones convert to, exactly these 7 were missing on the box when checked on 2026-11-17:

  | Legacy name | Current name |
  |---|---|
  | `Asia/Calcutta` | `Asia/Kolkata` |
  | `Asia/Katmandu` | `Asia/Kathmandu` |
  | `Asia/Rangoon` | `Asia/Yangon` |
  | `Europe/Kiev` | `Europe/Kyiv` |
  | `America/Buenos_Aires` | `America/Argentina/Buenos_Aires` |
  | `America/Godthab` | `America/Nuuk` |
  | `America/Indianapolis` | `America/Indiana/Indianapolis` |

  `ConvertTo-CurrentZone` holds the map, and `Get-LaptopZone` applies it to the converted zone
  only; `-TimeZone` is sent as given. A name that is still missing on the box, such as one a
  later `tzdata` drops, answers `zone-failed`, warns, and is pushed again on each connection.
  That repeated push is the cost of a future gap, and the fix is to add the name to the map.
- **A zone MUST match `^[A-Za-z0-9_+][A-Za-z0-9_+-]*(/[A-Za-z0-9_+-]+)*\z`, case-sensitively
  (`-cmatch`).** It is checked before the remote command is built, and only a zone that passes is
  ever put in it. **This departs from the card's pinned regex**, `^[A-Za-z0-9_+-]+(/[A-Za-z0-9_+-]+)*$`,
  in two ways, each a refusal the pinned one lacks:
  - **The first character MUST NOT be `-`**, because `timedatectl` would read the zone as an
    option, such as `-H <host>`, just as `Test-AliasName` refuses one for ssh. No IANA name starts
    with `-`. The first build refused it with a separate check; the review folded it into the
    regex, so one test decides.
  - **`\z` replaces `$`**, which also matches before a trailing newline.

  It MUST be applied with `-cmatch`: PowerShell's `-match` ignores case, and then `[A-Za-z]` also
  matches the Kelvin sign (U+212A).

  `-TimeZone` overrides the laptop's zone, for tests only.
- **The zone travels on the box's command line, and the token MUST stay on stdin.** A checked zone
  holds no character that the shell treats as syntax, and no quote, so it cannot break the remote
  command's quoting on Windows either.
- **The box sets the zone only after `bot.env` is in place and its SHA-256 printed**, as
  `timeout -k 1 5 sudo -n timedatectl set-timezone <zone>`, with stdin, stdout and stderr on
  `/dev/null`. It then prints `zone <zone>` or `zone-failed` and exits 0, so the zone never changes
  the exit code or the hash line that confirm the token. `timeout` keeps a slow `timedatectl` well
  inside the push's 20-second limit, `-k 1` kills it a second later if it ignores SIGTERM, and
  `sudo -n` never prompts.
- **The stamp is the SHA-256 of the instance ID, the zone and `bot.env`'s content, joined by LFs**,
  with an empty zone when none is sent. It is written only when the token is confirmed and, if a
  zone was sent, the box's `zone <zone>` line matches it exactly. `zone-failed`, or no zone line at
  all, warns and writes no stamp, so the next connection asks again.

**Findings from story E0.02-T04-S01 (2026-11-17).** D32 stands. One throwaway lease, with the
laptop on Pacific time. Times are the laptop's, Pacific Standard Time, with UTC beside them.
- **The push set the box's zone, over the lease's certificate, and left the token as it was.** At
  9:07pm (05:07:47Z on 2026-11-18) the push's nested login was `ED25519-CERT ... ID <lease>`, and
  `timedatectl show -p Timezone` went from `Etc/UTC` to `America/Los_Angeles`. `date` then printed
  `Tue Nov 17 21:07:49 PST 2026`. `bot.env` was rewritten with its size, mode and SHA-256
  unchanged, and the laptop's stamp equalled the SHA-256 of the instance ID, the zone and the
  content, in the new form. A second connection, at 9:08pm (05:08:15Z), did not push: there was
  no nested login, and neither `bot.env` nor the stamp changed.
- **The keeper's holder pushed first, before the verifier's step.** The lease alias's
  ProxyCommand ran the branch's code, so the holder's connection at 9:07pm (05:07:00Z) already
  pushed the zone. The verifier set the box back to `Etc/UTC` on the box alone, and set the stamp
  aside, before its own connection, so that the timed push had to make the change it saw.
- **The agent on the box answered "It's 9:08pm Pacific."** That is the form Terry asked for: the
  laptop's zone, in `h:mm` plus `am` or `pm`. The box's `date` carries the numeric UTC offset for
  any agent that needs to compute deltas.
- **Until this story merges, two code versions re-push on alternate connections.** A connection
  running `main`'s code writes the old stamp form, without the zone, and one running this branch
  writes the new form, so each sees the other's stamp as stale and pushes. It is harmless, since
  each push writes the same token, and it ends at the merge.
- **`claude` on the box is `~/.local/bin/claude`, which is not on a non-interactive shell's
  `PATH`.** A script that runs `claude -p` over a lease MUST call it by that path, or set `PATH`
  first.

### D33. v0.03 measures each agent session's process tree, split into the session and its tool calls

**Decided, architect, 2026-11-18, when Terry had v0.03 (#0046) broken into stories.** It says how
D27's per-agent footprint is measured.
- **The unit sampled is a Claude Code session on the box: its `claude` process and every process
  under it.** A session's subagents run inside that one process, so their tool calls are all its
  descendants, and nothing on the box tells one subagent's tool call from another's. **Changed by
  v1.0-T01-S01 (#0291), architect's ruling R2, 2026-11-30:** "every process under it", which
  counted only live descendants and so missed work a tool call orphans (#0082), is replaced by: a
  session's tools are every process attributed to it while that process lives, plus the CPU each
  attributed process had at its last sample once it ends outside a counted parent. A process is
  attributed when it is seen in the session's process tree or its parent is attributed, or,
  orphaned before it could be seen, when its session ID is an attributed session leader's or its
  CLAUDE_PID names the session; once attributed, a process (its PID and start time) stays the
  session's until it ends or the session does. Records from before it name
  "agentspace-sample 1" ([docs/footprint.md](footprint.md)). **Changed again by v1.09's
  E1.09-T01-S01 (#0480), 2026-12-17, D177 M1 to M3:** an attributed process stays the session's
  until it ends, also after the session does, so a session's work is counted until that work ends. A
  `claude` process an ended session holds becomes a session of its own. Records from then on name
  "agentspace-sample 3".
- **Each sample MUST record the session's own process apart from its descendants.** The session's
  own process is paid once per session, whatever it is doing. Its descendants, the tool calls, are
  what grows with the number of subagents working at once (D27). The footprint table (v0.03-T03)
  gives a figure per working agent by dividing the descendants' load by the number of the
  session's working agents at that moment: its subagents running, read from the session's
  transcripts, plus its main agent. **Changed by the architect, 2026-11-18, in v0.03-T03:** the
  divisor was the subagents running alone, and gained the main agent because D27's peak
  concurrency counts the dev lead too ([docs/footprint.md](footprint.md)).
- **CPU MUST be counted from cumulative CPU time, reaped children included,** never from an
  instantaneous percentage. A build that starts and ends between two samples is then still
  counted, at the next sample.
- **Memory MUST be recorded as PSS, with RSS beside it.** PSS splits shared pages among the
  processes that share them, so Node's shared libraries are not counted once per process. RSS
  shows the worst case if nothing were shared.
- **Each sample MUST also record the host's totals and the sampler's own CPU**, so the sessions'
  sums can be checked against the host, and the sampler's cost is known.
- **The sampler MUST end by itself**, at a deadline or when a stop file appears, and MUST outlive
  the SSH connection that started it. Its own CPU counts as activity to the idle check, so a
  forgotten sampler would keep the box running.
- **The sampler and its summarizer are Python 3, standard library only, run on the box.** They are
  measurement tools, not product code, like the architect's process tools under D28, so D28's
  Rust rule does not reach them. The box ships `python3`, and `/proc` is what they read. If a
  later release makes sampling part of the product, it is specified then and built in Rust.
- **Their record format is pinned on E0.03-T01-S01's card**, so the sampler and the summarizer
  are built at the same time (D31).
- **The turn measured is agentspace's own: v0.04's first turn with two or more stories in
  parallel** (Terry, 2026-11-18). No other project had stories ready. That turn's dev lead runs as
  a desktop-app session on E0.03-T02-S01's lease, and v0.03-T02 runs beside it.
- **v0.09 MUST measure the footprint again on a v0.05 turn with two or more stories in parallel
  before it sets any size** (Terry, 2026-11-18). v0.04 writes specs and runs few builds, so its
  tool-call peaks understate a turn that compiles. v0.05's `cargo` builds and test suites are that
  load, and v0.03's tools are built to be rerun. The requirement is on #0049.
  - **v0.05-T01's record covers only 7 minutes of a 31-minute turn** (runs/e0.05-t02-s04.md;
    #0109), so the measurement is still owed. **Terry, 2026-11-19, after v0.05 closed: v0.06's
    first turn on the box is measured.** It is sized for its peak (D39), its root disk is grown
    ahead of its builds, and its sampler and disk are watched from start to stop (AGENTS.md,
    "Watching a measurement").
  - **Met for the host and the session by v0.06-T01's whole-turn record** (architect, 2026-11-23,
    D64; runs/e0.06-t02-s08.md). The per-agent division it lacks is owed before v0.10 sets its
    mapping, from that turn's transcripts, which Terry approved (Q12) and which were joined to the record the
    same day (D64).

**Why:** v0.09 and v0.10 size hosts from these numbers (D27), so a number that hides a short build,
or counts a shared library four times, sizes every host wrong.

**Findings from story E0.03-T01-S01 (2026-11-18).** D33 stands. One throwaway lease, 4 CPUs and
about 210 processes. Times are Pacific Standard Time, the box's and the laptop's, with UTC beside.
- **A Claude Code session is one native `claude` process** (2.1.326, a binary under
  `~/.local/share/claude/versions/`), whose argv[0] is the path it was called by. Each tool call is
  a child `bash -c` that sources `~/.claude/shell-snapshots/`, and a subagent adds no process. No
  helper ran under a `-p` session with no MCP servers (1:45am, 09:45Z); an interactive or MCP
  session is unverified.
- **The default `--match` is `^(?:\S*/)?claude(?:\s|$)`, anchored on argv[0]** (widened by
  E0.03-T02-S01's findings below, to take a desktop-app session's `ccd-cli`). A bare `claude`
  matched the tool calls' `bash -c`, the SSH wrapper's shell, `grep claude` and the sampler's own
  `--match`; the anchor keeps all four out. **Known gap:** a launch whose argv[0] is not
  `.../claude`, such as an npm install's `node .../cli.js`, is not matched, and MUST be given its
  own `--match`.
- **Live, from 1:55am to 2:01am (09:55Z to 10:01Z),** the sampler outlived the connection that
  started it, and took 160 samples with no gap. A `claude -p` session's 20-second burn was exactly
  one session, with no wrapper: tools.cpu_s rose 20.02 s and self.cpu_s 0.74 s.
- **Overhead is 0.113% of one core** at the default 2 seconds (sampler_cpu_s rose 0.36 s in 318 s),
  under the card's 1%.
- **The host line checks the sessions.** In the burn the host and the session sum agreed each
  sample (1.01 against 1.00 to 1.01 cores; cpu_total_s grew 3.98 to 4.01 s a second). From 1:59am
  to 2:01am (09:59Z to 10:01Z) the host ran 3.00 to 3.13 cores with no session alive: the
  reviewer's 3-thread experiment, under another match. A session sum below the host's is work
  outside every session, which is what the host line is for.
- **"Every live descendant" (#0069) misses work a session orphans; #0082 is to count it.** A tool
  call's `cmd &`, `nohup` or `setsid` is reparented to PID 1, since `claude` is no subreaper, and
  Docker's work runs under containerd and `systemd-run`'s under systemd. A stub session's `sh -c
  "<8 s burn> & exit 0"` raised the host about 1 core for 8 s while tools.cpu_s stayed 0.0, procs 0.
  The host totals still show it. **v0.03-T02 (#0071) compares host CPU with the session sums plus
  the idle baseline, as a tripwire that can pull #0082 into v0.03 before T03.** **Changed by
  v1.0-T01-S01 (#0291):** orphaned work is now counted, by the attribution in this decision's
  first bullet's note.
- **Smaller errors, recorded and not fixed.** A child reaped mid-scan can dip tools.cpu_s for one
  sample (not seen in 300 samples at 0.5 s); a matching process whose matching parent dies
  mid-scan can be its own session for one sample; another user's process reads 0 PSS and RSS;
  cpu_busy_s can fall slightly, since iowait is not monotonic. **Changed by v1.0-T01-S01
  (#0291):** a child reaped mid-scan no longer dips tools.cpu_s, which never drops within a run
  ([footprint.md](footprint.md), "The departed sum").
- **A session whose working directory cannot be read is recorded with cwd "", and
  agentspace-footprint labels it `?`.** The card implies a string, so it is never null.
- **Choices beyond the card.** `sampler.lock` (held while running) and `sampler.json` (the marker)
  are in `~/agentspace-samples/`. A crash writes `<run>.error` and no end line. `start` runs the
  hidden `_sample` command with its settings in the environment, so `--match` is never on the
  sampler's command line, and only the script's own invocations are excluded from sessions.
  cpu_total_s sums /proc/stat's first 8 fields, since guest is already in user. A sample stuck 60 s
  past the deadline is ended by SIGALRM, or by a watchdog thread 15 s later when a /proc read is
  blocked in the kernel.

**Findings from story E0.03-T02-S01 (2026-11-18),** the real turn, v0.04-T01, measured on a
lease; the run record is [docs/runs/e0.03-t02-s01.md](runs/e0.03-t02-s01.md). D33 stands.
- **A desktop-app session is not a `claude` process.** Its argv[0] is
  `~/.claude/remote/ccd-cli/<version>`, under the app's bridge `~/.claude/remote/srv/<hash>/server`.
  The default `--match` missed it, which is the known gap above in a new form. **The default is now
  `^(?:\S*/)?(?:claude|ccd-cli/[^/\s]+)(?:\s|$)`,** which still keeps the bridge out. Before a
  turn's agents launch, a measurer MUST confirm that the session shows as a session row.
- **A turn is one session, and its `cwd` moves:** a dev lead entering each story's worktree moves
  its row's `cwd` with it. A row is identified by its session id, never by its folder.
- **The host-versus-sessions check tripped #0082's 10% line by its letter, and was then broken
  down.** The host ran 19.69 CPU-seconds above the session, the sampler and the idle baseline,
  210% of the session's tools CPU; the 0.25-core line was not crossed. The observer's own
  1-second poll loop took about 7.5 (estimated), and the desktop app's connection (two SSM session
  workers, its bridge and four `sshd` processes) 5.8 to 7.1 (measured from `/proc`). After the
  measurers' logins and the kernel, 1.1 to 4.7 is left. No orphan was seen. The baseline had
  neither the connection nor the observer in it, which is why the check could not tell them from
  orphaned work. **#0082 was not pulled in** (architect, 2026-11-18, in a comment on #0082).
- **A measurer's own polling is load.** A later observer SHOULD sleep to its next snapshot in one
  call.
- **A desktop-app session carries a connection overhead outside its row,** about 0.003 cores and
  up to 161 MiB RSS on this turn. v0.03-T03's table SHOULD give it a line of its own.
- **CloudWatch's idle backstop (#0043) stopped the box at 5:26am** while it waited 3 hours for the
  turn to start, and the sampler with it. Until #0043 is fixed, a measurer SHOULD start the
  sampler close to the turn's start, and MUST run `agentspace-sample status` when the turn starts.

### D34. v0.04's spec package: one reference per interface, and a conformance suite kept apart from the prototype

**Decided, architect, 2026-11-18, when Terry had v0.04 (#0030) broken into stories.** It settles
#0030's design call and says how the package is built and checked.
- **Each interface gets one reference doc, which owns it:**
  - The lease CLI: `docs/lease-api.md` and `schemas/`.
  - The operator (`deploy`, `up`, `sync`, `ca`, `down`, `status`, `grow`, the ProxyCommand and the
    token push, with the box as the laptop sees it): `docs/operator.md`.
  - The laptop's state (every file and folder agentspace writes, the lease's key, certificate and
    alias from creation to removal, and the `Include` line): `docs/state.md`.
  - The driver boundary between the CLI and a backend: `docs/driver.md`.
  - The keeper: `docs/keeper.md`.
  - The vision: `docs/vision.md`. The decisions keep their place here, each MVP-only one marked.
  - Another doc that needs a fact owned elsewhere MUST cite that doc's section rather than restate
    it, so a fact has one home.
- **A spec MUST be understood without the code (D20).** It defines behavior by what can be seen
  from outside: commands, flags, output, files, exit codes, environment variables. It MUST NOT
  define behavior by a function name or a line of the prototype. It MAY name a prototype file in
  a note on where a requirement came from.
- **Code the prototype sends to another machine is prototype code too** (architect, 2026-11-18,
  for E0.04-T01-S03). A remote shell command, a script piped to a host, or a template's embedded
  script is specified by what it MUST do on the far side, step by step, and its text MUST NOT be
  carried into a spec, even though it can be seen in a process list. The rewrite writes its own.
  - **A "template's embedded script" here means a script the prototype builds at run time, never
    the repository's `infra\agentspace.yaml` or `box\system`** (architect, 2026-11-18, for
    E0.04-T06-S01, FA-11). Those are maintained repository files, which the operator carries as
    they are: see D37's addendum.
- **A defect or hardening card against the prototype is carried in as a requirement on the
  behavior,** and the doc names the card it closes (D28). The prototype's defect is never
  specified as behavior to copy.
- **A check the rewrite MAY read and run is a conformance check.** It MUST drive the product only
  as a separate process, through what the specs document, with stubs only for programs outside
  agentspace (`ssh`, `aws`). It names the program under test through one environment variable,
  so the same check runs against the prototype and the rewrite.
- **A check that loads the prototype's code** (dot-sourcing a script, calling its functions, or
  reading its internal files) **is prototype code, and the rewrite MUST NOT read it.** E0.04-T02-S04
  sorts the suites. A check moves across only by being rewritten as the first kind.
- **The package is checked by reviewers who cannot see the code.** They work from an export
  holding only `docs/`, `schemas/` and the conformance checks, never from a checkout. Each writes
  how it would build a drop-in, and lists every point where it had to guess. A guess is a gap in
  the package.
  - **The export MUST leave out what describes the prototype rather than specifies it**
    (architect, 2026-11-18, from E0.04-T02-S02's clean-room reader): every "Findings from ..."
    block in `decisions.md`, `docs/runs/`, the handoffs and `how-it-was-built.md`. A reader who
    falls back on the prototype's history is not reading the spec alone, and the question it
    needed answered is a gap in the spec.
- **v0.04's first turn runs on the box, where v0.03 measures it (D33).** The prototype runs only
  on Windows, so a writer there reads the code and the docs and never runs the prototype. A
  question only a run on the laptop could settle goes in its doc's open questions, for the
  clean-room review to close.

**Why:** the rewrite is a drop-in built from documents alone (D19, D20). A fact stated in two
docs drifts into two answers, and a test that loads the prototype's functions teaches the
rewrite the prototype's structure, which D20 exists to keep out.

### D35. The keeper's contract, settled in the clean-room review

**Decided, architect, 2026-11-18, accepting the rulings E0.04-T05-S04 (#0091) wrote into
keeper.md.** Each settles a gap the review found (docs/runs/e0.04-t04-s01.md); keeper.md and
state.md state them as behavior.
- **The launch request, claim and result files are part of the keeper's contract v0** (A-07,
  B-37, Q5). Every holder start MUST go through them. A check can see them, the claim is what
  gives at most one holder per start, and starting a holder any other way was never run. A later
  decision MAY replace them. Their token is 32 lowercase hex digits (A-08, B-46).
- **A tracked holder that turns out untrusted logs `lost lease=<id> alias=<alias> pid=<pid>`**,
  whether or not a lease is ready, and its release grace applies (#0068, Q6). Another trusted
  holder in the record is adopted with no grace.
- **One process-create call is bounded at 10 seconds**, then counts as a call that threw: three
  tries, 2 seconds apart, 34 seconds at most, inside the 35-second wait (Q15, B-39).
- **Durations are measured on the UTC clock or a monotonic one, never local time.** A wait that
  spans a sleep MAY end on waking or run on, and a check MUST NOT depend on which (Q17, B-40).
- **The holder and its launcher MUST run in the user's logon environment**, never the keeper's
  own (Q4, B-41).
- **The default ssh is `%SystemRoot%\System32\OpenSSH\ssh.exe`**, written with the variable, not
  the prototype's fixed `C:\Windows` path (A-24).

### D36. The operator never reports a false success

**Decided, architect, 2026-11-18, accepting E0.04-T05-S03's (#0090) rulings in operator.md.**
Where the prototype's operator reports success over a step that failed, or does something the
caller asked it not to, the spec requires the honest behavior, and operator.md lists the
prototype under "Requirements the prototype does not meet yet".
- **`deploy -Quiet` passes `-Quiet` to the `sync` it runs** (Q4). `-Quiet` applies to every step
  of a command, and the prototype's quiet `deploy` ran a loud `sync`.
- **`grow` exits 1 when the box's online filesystem grow fails**, saying that the volume is
  already larger and the filesystem grows at the next boot (Q23). The prototype exited 0 with no
  line of its own.
- **`sync` fails before it copies when it cannot remove the box's old staging folder** (Q25). The
  prototype never checked, so a surviving folder could install stale files and still report
  success.

**Why:** a drop-in copies what the prototype does on purpose, never a silent false success. A
caller, or an agent reading the exit code, has to be able to trust that 0 means done.

### D37. The rewrite is seven files in one install folder, and carries what the checkout held

**Decided, architect, 2026-11-18, accepting E0.04-T05-S02's (#0089) proposal.** Settles
operator.md's Q10 and keeper.md's Q3, Q8 and Q10, and the gaps A-02, A-10, B-04, B-21, B-29, B-30,
B-42 and B-43. The facts live in operator.md, "Programs and install layout"; keeper.md, "The
installed task"; and state.md, "Files in the checkout".

- **Seven files, fixed names:** `agentspace.exe` (the lease CLI), an `agentspace` `sh` wrapper for
  Git Bash, `agentspace-operator.exe`, `agentspace-ssh-proxy.exe` (the ProxyCommand),
  `agentspace-keeper.exe`, `agentspace-keeper-task.exe` (the task's launcher, a Windows program
  with no console) and `agentspace-keeper-install.exe`. A build MAY make several one binary that
  selects its role by its own file name. The command callers type stays `agentspace`.
- **One install folder, `%USERPROFILE%\.agentspace\bin`.** It MUST NOT be under AppData (D21) and
  MUST NOT need administrator rights. It SHOULD be on the user's `PATH`, which is persistent
  configuration on Terry's laptop and so takes his yes. An install MUST NOT stop a running program
  to replace it, and SHOULD rename a running program's file aside.
- **Every program finds the others in the folder of its own executable**, never through `PATH`, a
  variable or a checkout. This is D8's note, applied to every program. The lease CLI looks for
  `agentspace-ssh-proxy.exe`, then `agentspace-ssh-proxy.cmd`.
- **Nothing reads a checkout at run time.** The CloudFormation template and `box\system` are carried
  inside the operator program and written out at use under `%USERPROFILE%\.agentspace\operator`.
  The state schemas are carried inside the programs that check against them. `local.parameters`
  moves to `%USERPROFILE%\.agentspace\local.parameters`, and the localswim build to the operator's
  folder.
- **`ca` refuses a CA folder inside any git working tree**, found by a `.git` entry in the folder or
  any folder above it, in place of "inside the checkout". It is wider than the prototype's refusal,
  and keeps the CA's key out of every repository.
- **Every command line keeps its style (B-04):** `--name` for the lease CLI; single-dash names,
  matched without regard to case, for the operator, the keeper, the installer and the launcher.
- **Help, usage lines and messages print the command name** (`agentspace-operator`,
  `agentspace-keeper`, `agentspace-keeper-install`); the ProxyCommand's refusal prints its file
  name, `agentspace-ssh-proxy.exe`. A check MUST NOT depend on the name printed.
- **The keeper's task runs `<install>\agentspace-keeper-task.exe -Watch` in `%USERPROFILE%`**, and
  the launcher runs the keeper beside it. Whether End also ends the keeper is not required.
- **The installer runs only from the install folder**, refuses `-DryRun -Uninstall` and every other
  usage error with exit 2, finds a running keeper by the task's state or `board-holder-keeper.lock`,
  never deletes a program of the install, and removes the prototype's `BoardHolderLauncher.exe`.
- **Until v0.06 (#0055) retires them, the checkout's entry points keep running the prototype**, and
  the `bin\` shims MUST NOT be pointed at an install. v0.05's install carries a forwarder,
  `agentspace-ssh-proxy.cmd`, to the checkout's `scripts\ssh-proxy.cmd`; v0.06 points it at the
  `.exe`. A ProxyCommand line's program MUST keep working while the user's `agentspace` entry or a
  `ready` lease's alias file names it, so `scripts\ssh-proxy.cmd` SHOULD become a forwarder to the
  installed program at v0.06 rather than be deleted.

**Why:**
- **Separate files per role keep every spec's command line, and the conformance suite, unchanged.**
  The four command lines collide in one program, and a file per role needs no wrapper. The lease
  contract's top level stays `lease` and `--help`.
- **`%USERPROFILE%\.agentspace\bin` is the one place that is neither redirected for the Claude app
  (D21) nor protected (Program Files)**, so an install made by an agent is the one Terry's terminal,
  ssh and Task Scheduler see.
- **Carried, not installed beside:** the template and the box's files are the far half of the
  operator's contract with the box. Carried in the operator, they always match it, and an install
  of whole programs cannot be half-copied.
- **The keeper stays a console program**, because a person and the checks run it from a shell. So
  the task still needs a launcher with no console.
- **The keeper lock finds a running keeper whoever started it**, the prototype's included.
- **ProxyCommand lines outlive the program that wrote them:** alias files are never rewritten, and
  the user's entry is the user's. Forwarders keep them working across v0.05 and v0.06 with no edit
  to any file agentspace does not own.

**Addendum: what the operator carries is the repository's own (architect, 2026-11-18, for
E0.04-T06-S01, FA-11).** The final clean-room pass asked whether the rewrite writes its own
template and box files (D34) or carries the repository's (this decision). D34 decides who writes
what the prototype builds and sends; this decision decides where the carried files live at run
time. They do not conflict:
- **The template and box files a v0.05 or v0.06 operator carries MUST be the repository's
  maintained `infra\agentspace.yaml` and `box\system`, embedded in the program at build time.**
  They are not the PowerShell prototype: they stay YAML and shell (D28, "Not product, so not
  ported"), and they change only through the repository.
- **What the prototype builds and sends at run time MUST be the rewrite's own,** written from
  operator.md's steps on the box (D34): every ssh remote command line, the patch question and the
  token push's remote script. Their text MUST NOT be copied from the prototype.
- **A first ruling the same day, that the rewrite writes its own template and box files, was
  withdrawn** before it was written down: it contradicted D28, and the package specifies the box
  only as the laptop sees it, so it would have left the box unbuildable from the specs.

### D38. v0.05 builds the lease CLI as a Cargo workspace of one crate per area, and cuts over by install

**Decided, architect, 2026-11-19, when Terry had v0.05 (#0054) broken into stories.** It sets how
the Rust lease CLI is laid out and built, and what "replaces the PowerShell one" means while the
prototype's operator and keeper still run (D37).

- **One Cargo workspace at the repository's root**, `Cargo.toml` with `members = ["crates/*"]`,
  edition 2024, `rust-toolchain.toml` pinning the toolchain the laptop has (1.99), and
  `Cargo.lock` committed. The architect commits that root before v0.05-T01 starts, and nothing
  else of the code.
- **One crate per area, so the stories of a turn own disjoint folders:**

  | Crate | What | Built in |
  |---|---|---|
  | `agentspace-cli` | The program, `agentspace.exe`: the command line, help, errors and output; then the five commands | T01, T03 |
  | `agentspace-values` | Every value's accepted forms, normalization and messages ([lease-api.md, Values](lease-api.md#values)) | T01 |
  | `agentspace-state` | The lease state file: its model, schema checks and bytes; then the home folder, the lock and the atomic replace | T01, T02 |
  | `agentspace-credential` | The lease's key and certificate, and the CA's checks; then their files and access rules | T01, T02 |
  | `agentspace-alias` | The alias file's bytes, the `Include` line and the ProxyCommand line; then their files | T01, T02 |
  | `xtask` | `cargo xtask dist`: the build output folder ([operator.md, The install folder](operator.md#the-install-folder)) | T02 |
  | `agentspace-driver-api` | The driver boundary as a Rust trait ([driver.md](driver.md)), committed by the architect before T03 from the pin on its cards | Before T03 |
  | `agentspace-driver-ec2` | The one v0 driver ([driver.md, The EC2 driver](driver.md#the-ec2-driver)) | T03 |

  The crates of v0.06 join the same workspace.
- **A crate's T01 half is portable, and its T02 half is Windows.** T01's code builds and is tested
  on Linux as on Windows; the Windows file layer (the lock's share mode, `ReplaceFile`, access
  rules) comes in T02, behind `cfg(windows)`. So T01 can run on the box.
- **The lease's key and certificate are made in the program's own code** (the `ssh-key` crate),
  never by running `ssh-keygen`; state.md allows any tool that writes OpenSSH's formats. The program
  then sets the private key's access rules itself, exactly as
  [state.md, The lease folder](state.md#the-lease-folder) says, and checks them before it signs.
  - **Why:** no other program's output can reach an error document (#0041, point 1;
    [driver.md Q17](driver.md#open-questions)); no program start is held under the lease state
    lock ([lease-api.md Q11](lease-api.md#open-questions)); and the certificate's exact fields can
    be tested on Linux in T01.
- **Schemas are embedded at build time** from `schemas/` (D37: carried inside the programs that
  check against them), and checked with a draft 2020-12 validator that fetches no remote
  reference. The program checks what it prints against the output schemas, as
  [lease-api.md, Output](lease-api.md#output) requires.
- **Help texts are tested against the blocks in lease-api.md, read from the doc at test time**, as
  the conformance suite's `test-help.ps1` reads them, so the two never drift.
- **v0.05-T01 runs on the box and is measured** (D33, #0049): it is the first turn that compiles,
  and v0.09 MUST measure one before it sets a size. The architect runs `agentspace-sample` around
  the turn, from before its dev lead starts to after its last subagent ends, and E0.05-T02-S04
  writes the run record.
  - **The box had no C toolchain and no Rust.** On 2026-11-19, before T01, the architect installed
    Ubuntu's `build-essential` (gcc 15.2, for linking) and rustup with Rust 1.99.0, rustfmt and
    clippy in `ubuntu`'s home, with links in `~/.local/bin`. Neither is in `box/` or the
    `agent-linux` profile's promise (lease-api.md, Profiles), so a host made fresh lacks them; a
    project host that builds Rust (v0.07, #0047) has to get them some way that release decides.
- **The cutover is D37's, by install, and deletes no prototype file.** v0.05's install puts
  `agentspace.exe`, the `agentspace` wrapper and the forwarder `agentspace-ssh-proxy.cmd` in
  `%USERPROFILE%\.agentspace\bin`, and that folder goes on the user's `PATH` with Terry's yes
  ([operator.md, Until v0.06 retires the prototype's entry points](operator.md#until-v006-retires-the-prototypes-entry-points)).
  - **The prototype's lease CLI files stay until v0.06 (#0055) removes every PowerShell file.**
    The `bin\` shims MUST keep running the prototype (D37), the conformance suite runs it through
    them by default, and the prototype's keeper loads `scripts\lease-state.ps1`.
  - **This amends #0054's done-when**, which said the PowerShell lease CLI files are deleted in
    v0.05. It now says that `agentspace` on the user's `PATH` runs the Rust program, installed.
- **Interop with the prototype is a conformance check with a second program**,
  `AGENTSPACE_PEER_CMD`, whose default is the prototype's lease CLI in
  `conformance/prototype/defaults.ps1`. It drives one lease through both programs, each way
  ([conformance.md, Naming the program under test](conformance.md#naming-the-program-under-test)).
- **The lease CLI's minor gaps from the final clean-room pass** (docs/runs/e0.04-t06-s01.md) were
  answered by the architect in the owning docs before any builder started, each marked with its
  gap's ID: driver.md (FA-01, FA-02, FA-03, FA-22), lease-api.md (FA-04, FA-08, FA-09, FB-03,
  FB-04, FB-22) and state.md (FA-05, FA-06, FA-07, FA-10, FB-20, FB-21). A builder who meets
  another gap MUST ask the architect, never read the prototype (D20).

### D39. Until v0.09, the box is sized by hand for each use: M class, a vCPU per agent

**Status: Replaced by D65 to D69 (v0.09, #0049), on v0.09's install, 2026-11-24 (E0.09-T05-S01): a host is sized by its lease, and Terry's rule picks the size (D69).**

**Decided, Terry, 2026-11-19:** "before launching the EC2, make sure it's an M class instance with
vCPU count >= max number of parallel agents. I want each agent to have its own vCPU and at least 4
GB of RAM." The working rule is in [AGENTS.md](../AGENTS.md), "Sizing the box before it runs
agents".
- **Before the box is started for agent work, it MUST be an M-class instance with at least one
  vCPU per agent working at once**, counted as D27 counts them (the stories' plan peaks plus 1 for
  the dev lead), and so at least 4 GiB of memory per agent. The smallest such size is used.
- **It is changed through the stack's `InstanceType` parameter and `deploy`**, never by hand, so
  the stack and the instance agree.

**Why:** v0.05-T01 ran 11 agents on 4 vCPUs, and its first compile burst took the box to 3.83 of 4
cores (E0.05-T02-S04's run record; #0102). D27 sizes by concurrency, and this applies it by hand
until v0.09 measures a compiling turn and makes sizes a lease's to ask for. It does not set D27's
per-agent footprint, which still MUST come from measurement.

### D40. By v1.0, agentspace's own files are JSON where feasible

**Status: Direction, Terry, 2026-11-19, to be met by v1.0 (#0053).**

**Terry: "by v1.0, I'd like all file formats moved to JSON *where feasible*. It's not a mandate,
just a very strong preference. If there's a strong case for non-JSON, I delegate that call to
you."**
- **Every file whose format agentspace owns SHOULD be JSON by v1.0**, with a draft 2020-12 schema
  (D20). A line-per-record file, such as a log or the sampler's record, MAY be JSON Lines.
- **The architect decides each exception, and records it here with its case.** A strong case is
  one where another program owns the format, or where JSON would cost a person or a program
  something real. These are exceptions now:

  | Format | Why it stays |
  |---|---|
  | OpenSSH's files: keys, certificates, `config`, alias files, `known_hosts` | OpenSSH reads them, in its own formats |
  | `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | Cargo's own formats |
  | `box/`: shell scripts and systemd units | The host runs them (D28: not product, so not ported) |
  | Markdown docs | Written for people |
  | localswim's receipt and Bot credential | localswim's files, which agentspace only reads ([operator.md](operator.md#the-bot-credential)); a change there is localswim's. Both are JSON since localswim's PR #13 (8d9d583, 2026-11-20) moved the credential from `bot.xml` to `bot.json`, which E0.07-T02-S05 (#0162) reads; they stay on this list only because their format is localswim's to set |
  | The keeper's logs ([keeper.md](keeper.md#log-lines)) | Lines of text that people read, and that the keeper's checks match line by line (Terry, 2026-11-19, agreeing) |
  | The CloudFormation template, `infra\agentspace.yaml` | Maintained by hand (D37's addendum), and YAML keeps its comments (Terry, 2026-11-19, agreeing) |

- **Where it bites, all the operator's, and so for v0.06 (#0055) to move as it rebuilds the
  operator**, each a change to its spec before that release's stories start:
  - `local.parameters`, `KEY=VALUE` lines today ([state.md](state.md#files-in-the-checkout)).
  - The instance-ID cache and the push stamp, one line of text each.

**The three moves, specified by the architect on 2026-11-19, before v0.06's stories** (state.md
owns each format; operator.md owns what the commands do with them). Each is
`{"version":0, ...}` with a schema under `schemas/state/`, carried inside the operator:

| The prototype's file | The rewrite's | Schema |
|---|---|---|
| `<checkout>\infra\local.parameters`, `KEY=VALUE` lines | `%USERPROFILE%\.agentspace\stack-parameters.json`, `{"version":0,"parameters":{...}}`, written by a person | `stack-parameters.state.schema.json` |
| `<checkout>\.instance-id`, the ID alone | `%USERPROFILE%\.agentspace\instance-id.json`, `{"version":0,"instance_id":"..."}` | `instance-id.state.schema.json` |
| `%USERPROFILE%\.agentspace\localswim-pushed.sha256`, the hex alone | `%USERPROFILE%\.agentspace\localswim-pushed.json`, `{"version":0,"stamp":"..."}` | `localswim-pushed.state.schema.json` |

- **Each JSON file has a new name, and the rewrite MUST NOT read the prototype's file.** The two
  caches need no migration: a missing cache is rebuilt from the stack, and a missing stamp makes
  one push, which changes nothing on the box. The parameters are moved by hand, once, in v0.06's
  cutover.
- **The parameters file is renamed `stack-parameters.json`**, because "local" says nothing once
  every file it sits beside is local too.
- **A parameters file that is not valid fails `deploy` before it calls AWS.** The prototype skips
  any line it does not understand, so a typo silently drops a parameter; a JSON reader has no
  reason to skip.
- **The conformance files that write the rewrite's cache or stamp change with it:**
  `conformance/operator/test-unmet-proxy-connect-time.ps1`, `test-unmet-proxy-steps.ps1` and
  `test-unmet-push.ps1` write `instance-id` and `localswim-pushed.sha256` in the old forms today.
  **Changed in T03, not T04** (architect, 2026-11-19, asked by the T03 dev lead): T03's done-whens
  run those files in full, so E0.06-T03-S03 changes the two ProxyCommand files and E0.06-T03-S01
  changes `test-unmet-push.ps1`, each in its own pull request; E0.06-T04-S01 keeps the harness.
- **Contract v0's files are already JSON** (the lease state file, the keeper's records, every
  document the CLI prints) and change nothing.

### D41. v0.06 cuts over on the laptop with no lease ready, and Terry's yes for each change to his configuration

**Status: Decided, architect, 2026-11-19, before v0.06 (#0055) is broken into stories.** It plans
the cutover that the v0.05 handoff asks to be planned before the stories, and that D30 and D37 say
takes Terry's yes.

**What changes on the laptop, and whose it is:**

| Change | Whose | Reversible by |
|---|---|---|
| v0.06's seven files copied into `%USERPROFILE%\.agentspace\bin`, the forwarder replaced ([operator.md](operator.md#until-v006-retires-the-prototypes-entry-points)) | agentspace's install folder | Copying v0.05's files back |
| `%USERPROFILE%\.agentspace\stack-parameters.json` written from `<checkout>\infra\local.parameters` (D40) | agentspace's file, holding the account's values | Deleting it |
| The user's `agentspace` entry in `~\.ssh\config` pointed at `<install>\agentspace-ssh-proxy.exe` ([operator.md](operator.md#proxycommand-lines-already-on-the-laptop)) | **Terry's file** | Restoring the old `ProxyCommand` line |
| The keeper task registered again by `agentspace-keeper-install`, which removes the prototype's launcher ([keeper.md](keeper.md#the-installer)) | **Terry's Task Scheduler** (D30) | Running the prototype's installer from a checkout of v0.05 |

**In order, as the release's last story, once every other v0.06 pull request is merged:**
1. **No lease is ready.** The architect checks `agentspace lease list` and releases what is ready,
   with Terry's yes for any lease it did not create. So no alias file names a forwarder the
   cutover replaces, and no holder runs, so stopping the prototype's keeper strands nothing.
2. **The architect asks Terry once, for the two changes that are his**, naming each with its
   reversal as the table gives it. Nothing below that is his happens before his yes.
3. **Stop the prototype's keeper** as [keeper.md, Stopping and starting the keeper](keeper.md#stopping-and-starting-the-keeper)
   says, and disable its task, so the repeating trigger cannot start it before step 6.
4. **Install v0.06's files** from one build of `main`, and write `stack-parameters.json`. Its
   values are the account's: they MUST NOT be printed into a transcript, a commit or a card.
5. **Point Terry's `agentspace` entry at the Rust ProxyCommand**, or have Terry do it.
6. **Run `agentspace-keeper-install` from the install folder.** Its read-back lines (keeper.md, FA-17)
   are the check that the task is registered.
7. **Live checks, with the box stopped at the start:** `ssh agentspace` through the Rust
   ProxyCommand starts the box and connects (#0055's first done-when); `localswim-pushed.json`
   appears and the box's `bot.env` changes, which shows the push (#0055's second); a lease
   created by the installed CLI connects through its alias, and the new keeper starts a holder for
   it and logs `started`; `agentspace-operator status` and `down` work. A `deploy` is run only if
   Terry wants the stack touched.
8. **Remove the prototype from the repository** (changed by D42, the same day: in the next turn's
   own story, E0.06-T06-S01, not in the cutover's pull request, so each fits under 3 hours and
   the live checks merge first): every
   PowerShell and `cmd` file in the product, `bin\` shims included (#0055's third done-when, D28);
   `infra\local.parameters.example`, replaced by `infra\stack-parameters.example.json`; and
   `box\system\install.sh`'s message changed to name `agentspace-operator sync` (FA-12). The
   architect's process tools stay (D28). The conformance suite's default programs, which name the
   prototype today ([conformance.md](conformance.md#naming-the-program-under-test)), move to the
   install folder's in the same pull request.
9. **README and AGENTS.md follow**, in the same pull request as step 8: every command they give
   runs the Rust programs, and AGENTS.md's box-sizing rule names `stack-parameters.json`.

**Why this order:**
- **No lease ready makes every forwarder and alias question moot.** The rules for keeping
  `scripts\ssh-proxy.cmd` while something names it
  ([operator.md](operator.md#proxycommand-lines-already-on-the-laptop)) exist for a cutover under
  load; this one has none, and leases last at most 24 hours (D24), so waiting is cheap.
- **The keeper is stopped before the install**, as operator.md's install rules ask, so no keeper
  runs a program the install renamed aside.
- **The repository changes last**, after the live checks, so a failed check leaves the prototype
  in `main` to fall back on.

**v0.06's first turn on the box is measured (D33, Terry, 2026-11-19).** Before it starts, the
architect sizes the box for its peak (D39), with the vCPU count from the turn's staffing plans;
grows the root disk ahead of its builds, under AGENTS.md's 60% floor, since five crates' builds
filled the 8 GiB disk in v0.05-T01; and arms one Monitor, before the dev lead starts, that
prints a line when the sampler's samples stop rising, when it is not running, or when the root
filesystem passes 80% used (AGENTS.md, "Watching a measurement"). The Monitor's script is written
and proven against a stopped sampler before it is trusted.

### D42. v0.06 builds the operator and the keeper as crates around two pinned boundaries, in six turns

**Decided, architect, 2026-11-19, when Terry had v0.06 (#0055) broken into stories.** It lays out
v0.06 the way D38 laid out v0.05, and the stories' cards carry the detail.

- **The same workspace, with one crate per area, so a turn's stories own disjoint folders** (D38).
  The new crates:

  | Crate | What | Built in |
  |---|---|---|
  | `agentspace-operator-api` | The pinned boundary: `Context`, `Mode`, `Say`, `Failure`, the AWS CLI's `Aws` trait and the `Remote` trait for ssh and scp | The architect, before T01 |
  | `agentspace-keeper-api` | The pinned boundary: the holder record, `Processes`, `Matcher`, `Starter`, `Locks`, `Clock` | The architect, before T01 |
  | `agentspace-operator` | `agentspace-operator.exe`: command line, help, messages; then `up`, `down`, `status`, `grow` and `ca` | T01, T03 |
  | `agentspace-run` | The programs the operator starts: the AWS CLI, ssh and scp, by full path or through the test seam | T01 |
  | `agentspace-box` | Starting the box and waiting for it, the patch question, the instance-ID cache, the AWS answers' members | T01 |
  | `agentspace-push` | The token push: its portable half, then its Windows half | T01, T02 |
  | `agentspace-zone` | The laptop's time zone as an IANA name, and the zone check | T01 |
  | `agentspace-keeper` | `agentspace-keeper.exe`: command line, the pass, log lines; then `-Watch`; then the real program | T01, T02, T03 |
  | `agentspace-keeper-files` | The holder record, the launch files, the holder command's matcher; and `agentspace-state`'s public atomic write | T01 |
  | `agentspace-ca` | The `ca` command and `sync`'s CA check | T02 |
  | `agentspace-keeper-win` | `Processes` and `Locks` on Windows | T02 |
  | `agentspace-launch` | `Starter`: the launch handshake, WMI and the launcher | T02 |
  | `agentspace-keeper-install` | `agentspace-keeper-install.exe` | T02 |
  | `agentspace-keeper-task` | `agentspace-keeper-task.exe`, a Windows program with no console | T02 |
  | `agentspace-sync` | `sync` and `deploy`, with the template and `box\system` embedded as they are (D37's addendum) | Stub by the architect before T03; built in T03 |
  | `agentspace-ssh-proxy` | `agentspace-ssh-proxy.exe` | Stub by the architect before T03; built in T03 |

- **Two boundaries are pinned as code before T01**, exactly as their cards give them and nothing
  else, because T01's stories meet at them in parallel: the operator's (how a command speaks, fails
  and calls the AWS CLI, ssh and scp) and the keeper's (what the pass asks of Windows). **Before
  T03, two stub crates** with pinned signatures, so `cargo xtask dist` can name every program
  while they are built.
- **T01 is portable and runs on the box, measured** (D33; D41). Every T01 crate builds and is
  tested on Linux, with the Windows calls behind the pinned traits; the architect runs each
  story's Windows check at review. **T02 is the Windows halves, T03 wires the programs, T04 runs
  and extends the conformance suite, T05 cuts over on the laptop, and T06 removes the prototype**
  (D41, as changed).
- **T05 gains a second story, E0.06-T05-S02 (#0140)** (Terry, 2026-11-20: "Add it to T05 as
  S02"). The cutover's live check found that the Rust `deploy` hangs after the AWS CLI's
  `cloudformation deploy` and never reaches `sync` (#0139; [runs/e0.06-t05-s01.md](runs/e0.06-t05-s01.md),
  step D). S02 fixes it, with a live no-op deploy as its check, and it MUST merge before T06
  starts: T06 removes the prototype, whose `deploy` is the only one that works until then, and D41
  keeps the repository's change last so that a failed live check leaves a fallback in `main`.
- **What E0.06-T06-S01 (#0135) keeps, and what retires** (architect, 2026-11-20, before T06
  starts, from `git ls-files` at `3c2618e`):
  - **The architect's process tools stay** (D28): `scripts/watchdog.ps1`,
    `scripts/report-milestones.ps1`, `scripts/milestones.json` and `scripts/watch-sampler.ps1`, the
    last of which the card's list missed.
  - **A crate's own test stand-in is not product code**, so
    `crates/agentspace-push/tests/win_support/ssh-standin.ps1` stays. #0055's third done-when reads
    "nothing but the conformance suite, the architect's process tools and the crates' test
    stand-ins".
  - **Interop retires with the prototype.** `conformance/lease-cli/test-interop.ps1` exists to show
    the rewrite and the prototype share their state, and with no prototype it has no peer. It and
    `AGENTSPACE_PEER_CMD` are removed. conformance.md keeps a note that cites the last run,
    36 passed each way in [runs/e0.06-t04-s01.md](runs/e0.06-t04-s01.md).
  - **`box/system/install.sh`'s one message is the exception to "MUST NOT edit box/system"** (D37's
    addendum), as D41 step 8 names it (gap FA-12). Nothing else in `box/system` changes.
- **The ProxyCommand runs `up` in its own process**, calling `agentspace-box` and
  `agentspace-push` itself, in caller mode. operator.md allows it, and no private argument exists
  to leak into help.
- **The keeper's launcher is `agentspace-keeper.exe` itself**, started by WMI with a private
  argument naming the request (keeper.md lets a build choose). It MUST NOT appear in a usage line.
- **The holder's process tree is stopped through the Windows API, never `taskkill`**, and `ca`
  sets access rules through the Windows API, never `icacls` (FB-15).
- **T02-S08 writes v0.06-T01's run record**, as E0.05-T02-S04 wrote v0.05-T01's, for v0.09 (#0049).
- **The pinned `Output` gains a fourth kind, `Checked`** (architect, 2026-11-19, from
  E0.06-T04-S02's conformance run): `--output json` passed, the exit code checked as for any call,
  and the answer never parsed. `ec2 start-instances`, `ec2 stop-instances` and `ec2 modify-volume`
  use it, since operator.md reads their answers no further than the exit code, and the build
  failed `down` and `grow` with "not JSON" when a stand-in answered with something else. E0.06-T04-S02
  makes the change to `agentspace-operator-api` in the same pull request that implements it in
  `agentspace-run` and uses it in `agentspace-box` and `agentspace-operator`, since a new variant
  breaks every exhaustive match until both land.
- **The holder record's file is a trait of the keeper's own** (architect, 2026-11-19, for
  E0.06-T01-S06, asked by its dev lead before GO). The keeper pin has no seam for reading, writing
  and removing `board-holder.json`, and its parser is E0.06-T01-S07's, built in parallel. So
  `agentspace-keeper` defines a small trait of its own (read the record as
  `Option<HolderRecord>`, with "a record that fails is no record" already applied; write it;
  remove it), tests the pass against a fake, and does not depend on `agentspace-keeper-files` in
  T01. E0.06-T03-S04 (#0129), which builds the real program, implements that trait over
  `agentspace-keeper-files` and `agentspace-state`'s `write_atomically`. **Its read changed by
  D134 (v1.1, #0324):** it gives `RecordRead`, which tells a missing record, a valid one, one read
  whole and not valid, and one that could not be read apart, so that a pass removes a record that
  is not valid and never one it could not read.
- **The cards carried in** are linked with `references`: #0027 and #0034 (the operator's), #0087
  (the caller), #0066 and #0068 (the keeper's), and #0110 (conformance hardening).

## v0.07: a host per project

**D43 to D54 settle v0.07's (#0047) design calls before its stories are laid out, and D55 lays them out**, as
[handoff-v0.06.md](handoff-v0.06.md#the-scope-ahead-v007) asks. Each is the architect's,
2026-11-20, unless it says otherwise. They bind the stories, which carry each one into the spec that
owns the fact ([driver.md](driver.md), [operator.md](operator.md), [state.md](state.md),
[keeper.md](keeper.md)) in the same pull request that builds it (D34). Terry made the two cost calls
the same day, taking the architect's recommendations: D54, and the disk order per host (D46).

**What none of them changes:** the lease contract (D1). Every output, schema and reason code of
contract v0 stays as it is; `pending` was already in it, and v0.07 is the first release whose
driver answers it.

### D43. Today's box becomes swimcoach's host, and agentspace is the second project

**Decided, architect, 2026-11-20.**
- **The `agentbox` stack and its instance become swimcoach's host**, with nothing about them
  renamed or replaced: its disk, its sign-ins, its checkout of swimcoach and its host key all stay.
  Terry's `agentspace` SSH entry keeps reaching it.
- **Every other project gets a host of its own at its first lease** (D25, D48). The first is
  `agentspace` itself, so v0.07's done-when is shown by an agentspace lease that creates
  agentspace's host and works a card on the agentspace board.
- **No lease is moved.** Every lease on the laptop is released today (handoff-v0.06.md, Where
  things stand), so no `ready` lease of another project points at the box when v0.07 lands.

**Why this way round:**
- **The done-when says swimcoach's leases are unaffected.** Keeping swimcoach on the box it already
  uses is the only reading in which nothing about them changes.
- **agentspace's own work is what needs the bootstrap proven.** Its turns compile Rust, and the box
  got Rust and gcc by hand (D38). A fresh agentspace host shows that the bootstrap gives them
  (D46), where moving agentspace onto the box would hide the gap.
- **The box's agentspace checkout and its hand-installed Rust stay harmless on swimcoach's host**,
  and a later cleaning pass MAY remove them.

### D44. A host is a CloudFormation stack of its own, from the one template

**Decided, architect, 2026-11-20.**
- **Each host is one stack, named `agentspace-host-<project>`**, deployed from the same template
  as `agentbox`, `infra\agentspace.yaml`. The project is the lease's normalized project
  ([lease-api.md](lease-api.md#project)), so the name is at most 48 characters and always starts
  with a letter, as CloudFormation requires.
- **The template gains a `HostName` parameter whose default, `agentbox`, reproduces every name the
  `agentbox` stack has today**: the alarm's name, the `Name` and `project` tags. A deploy of
  `agentbox` from the changed template MUST be an empty change set, and the story that changes the
  template MUST show that live, by creating the change set, reading it, and deleting it unexecuted,
  before its pull request is merged.
- **Each host's stack holds its own role, instance profile, security group, instance and alarm.**
  Nothing is shared between stacks, so deleting one host's stack touches no other.
- **The CA's public key becomes a stack parameter, `CaPublicKey`**, installed with its sshd drop-in
  by the first-boot user data, so a new host trusts the CA before the operator first connects
  (D47). It is a public key, and MAY be seen in the stack's parameters. `sync` still installs it as
  today, and replaces the first boot's copy with the same bytes. Changed for v0.07-T01 (architect,
  2026-11-20, on the dev lead's pin P8): `CaPublicKey` is the key's type and base64 only, without
  its comment, which names the computer that made it; the first boot writes that and a line feed,
  and `sync` later replaces it with the public key file's own bytes.
- **The laptop's AWS sign-in needs no new permission.** Today it is an administrator (operator.md,
  The AWS side). The calls a host adds are the ones `deploy` already makes, per stack, and
  operator.md's list of what the identity needs gains no new service.

**Why not the alternatives:**
- **More instances in the one stack:** every host's change would be an update of a shared stack,
  a failed update would roll every host back, and a host could not be removed on its own.
- **Instances made by the driver with `RunInstances`, outside any stack:** it would rebuild what
  the stack already does (role, security group, alarm, the parameters D39 sizes through) in Rust,
  and leave resources with nothing that deletes them together.
- **A second template:** two templates drift. A parameter with a default that changes nothing for
  `agentbox` keeps one.

### D45. The laptop keeps which host serves which project, in `hosts.json`

**Decided, architect, 2026-11-20** (D21, D40).
- **`%USERPROFILE%\.agentspace\hosts.json` is the host registry**: one record per host, with its
  project, its stack's name, its state (`creating`, `ready` or `failed`), its cached instance ID,
  and the time of its last attempt. It is JSON with a draft 2020-12 schema in `schemas/state/`,
  replaced atomically under a lock of its own, as state.md's other files are. Its exact form is
  state.md's, written by the story that builds it.
- **It replaces the instance-ID cache, `instance-id.json`.** That file was only a cache of one
  stack's output, and becomes a member of a record. Nothing migrates: a missing record's instance
  ID is read from its stack again, as the cache is today.
- **A missing `hosts.json` is seeded with one record: project `swimcoach`, stack `agentbox`,
  state `ready`** (D43). So the laptop as it is today reads as v0.07's starting point.
- **It is laptop state, never output** (D1). No lease command prints anything from it.

### D46. A new host gets its software from `box/system` and a bootstrap, never an image, in v0.07

**Decided, architect, 2026-11-20.** Card #0014 (versioned images) stays after 1.0.
- **A new host is made in four steps, by the operator:** its stack is deployed (D44), it is
  started and waited for as `up` does, `sync` installs `box/system`, the CA, the localswim CLI and
  `CLAUDE.md` as it does for the box, and the bootstrap installs the toolchain.
- **The bootstrap becomes the operator's to run**, as a command (D49), with `box/bootstrap.sh`
  embedded in the operator as `box/system` is (D37's addendum). Today a person runs it once per
  instance by hand (operator.md, The box's files).
- **The bootstrap MUST install what the box got by hand**: Ubuntu's `build-essential` (gcc, for
  linking) and rustup with the stable toolchain, `rustfmt` and `clippy` (D38's note). It stays
  safe to run again, so running it on the box makes the box's Rust the bootstrap's.
- **The `agent-linux` profile's promise does not change** ([lease-api.md](lease-api.md#profiles)).
  Rust is installed and not promised, as on the box today, since promising it would change the
  contract.
- **A new host's root volume starts at the template's 8 GiB, and grows under the same rule as the
  box's**, through `grow` with the host named. Terry's standing order on the box's disk covers
  every host, each on its own (Terry, 2026-11-20, closing Q7; AGENTS.md, "Growing the box's disk").
  **Changed by D132:** a new host's root starts at the template's 20 GiB, `RootVolumeGiB`'s
  minimum stays 8, and an update passes no `RootVolumeGiB`, so a host made before keeps its own
  size; the grow rule is unchanged.

**Why not an image:**
- **A host is kept, and patched at every boot** (D25, how-it-was-built.md). An image would be
  stale the day after it was made, and the boot-time patch would do the same work anyway.
- **An image needs a build pipeline, a store and a version per profile** (#0014's design), which
  is a release of its own. The bootstrap costs about ten minutes, once per project.
- **The bootstrap already exists and has run on the box.** Extending it is a small change, and
  keeps one path for the box and every new host.

### D47. The operator reaches every host with its own certificate, and keeps each host's key under its own name

**Decided, architect, 2026-11-20.** The alias and the key's name were `agentspace-host-<project>`
until D55 the same day made them `agentspace-host.<project>`: no lease alias holds a dot, so none
can equal one, where a lease of project `host` could have. The stack keeps its hyphen (D44).
- **The operator connects to a host through an alias of its own, `agentspace-host.<project>`**,
  written by agentspace into `agentspace.d` with the same owner mark and rules as a lease's alias
  file ([state.md, The alias file](state.md#the-alias-file)), and a certificate the operator signs
  for itself with the CA: principal `ubuntu`, key ID `operator-<project>`, valid for one hour, made
  fresh for each command. So setting up a host needs no change to Terry's SSH configuration and
  never uses his own key.
- **Terry's `agentspace` entry keeps working for swimcoach's host**, and the operator MAY still use
  it there. Nothing makes him write an entry per host.
- **Each new host's key is checked under its own name, `agentspace-host.<project>`, in agentspace's
  own known-hosts file, `%USERPROFILE%\.agentspace\known_hosts`.** The operator's alias accepts a
  new key on first use (`StrictHostKeyChecking accept-new`), and every lease alias for that host
  checks it strictly (`StrictHostKeyChecking yes`, with `UserKnownHostsFile` and `HostKeyAlias`
  naming it). Terry's `known_hosts` is never written for a new host.
- **Swimcoach's lease aliases keep today's bytes**, `HostKeyAlias agentspace` and Terry's
  `known_hosts`, so its leases are unaffected (D43).
- **Accepting the first key is sound here** because the transport is a Session Manager session to
  a known instance ID, opened with Terry's AWS sign-in: nothing but that instance can answer it.
  Host certificates (#0032) stay after 1.0.

### D48. A lease for a project with no host answers `pending`, and a run that outlives the call makes the host

**Decided, architect, 2026-11-20.** It settles [driver.md Q3](driver.md#open-questions) for the EC2
driver: how a `pending` lease becomes `ready`.
- **When the project's host is `ready`, place is as today**: no AWS call, the credential and the
  alias, and `ready`. The alias names that host's key (D47).
- **When the project has no host, or its host is `creating` or `failed`, place answers `pending`
  and issues nothing.** Under the host registry's lock it records the host as `creating`, if it is
  not already, and starts the host's provisioning run unless one is running. Place still makes no
  AWS call and never waits for a host (driver.md, Reachability).
- **The provisioning run is `agentspace-operator`, started detached through `agentspace-launch`'s
  Starter**, the same handshake that lets the keeper's holder outlive a tool call (D42). It runs
  D46's four steps, logs to `<state folder>\hosts\<project>.log`, and sets the host's record to
  `ready` or `failed`. Changed by D55 the same day: the run is started through the new
  `agentspace-detach` crate, which shares agentspace-launch's WMI call, and its log is
  `%USERPROFILE%\.agentspace\hosts\<project>\provision.log`.
- **When the run finishes, it places every `pending` lease of that project**: under the lease state
  lock, it issues each one's credential and alias, as place does, and writes it `ready`. That is
  lease-api.md's transition "`pending` to `ready`, by agentspace, when placement finishes", and
  `get` and `list` stay read-only.
- **A failed run leaves the leases `pending`, never `unsatisfiable`**, because `unsatisfiable`
  means the request can never be met as asked (D5), and a failed deploy or an expired AWS sign-in
  is neither. A later `create` or `get` for the project starts the run again, at most once every 5
  minutes. A caller that gives up releases the lease, and its host is kept (D25).
- **A lease left `pending` on a host that is already `ready`**, because the run's placing of it
  failed, is placed by the next run too (architect, 2026-11-20, for v0.07-T01, ruling on the dev
  lead's pin P3). `get` starts a run for it under the same 5-minute rule, the run on a `ready` host
  does every step again, each safe to repeat, and ends by placing the project's pending leases. So
  no such lease is stranded, and `get` still never writes the lease state file.
- **A run never takes a `ready` host out of `ready`** (architect, 2026-11-20, for v0.07-T01, on the
  dev lead's finding). A host that is not `ready` sends its project's ready leases to the box (D55),
  where ssh's strict key check refuses them, so a run that marked a `ready` host `creating` would
  cut every lease of that project for its length, and for good if a step failed. A run on a `ready`
  host, and the driver that starts it, write only `last_attempt_at`; success keeps `ready`, and a
  failed step is logged and leaves `ready`. `creating` and `failed` apply only to a host that was
  never `ready`.
- **A lease's TTL starts when it becomes `ready`**: `expires_at` is the certificate's valid-before,
  as today, so time spent `pending` costs the caller none of it.
- **Changed by D77 (architect, 2026-11-24), for v0.10:** the 5-minute rule spaces retries only. A
  run is due at once, with no run holding the lock, when the run that started at `last_attempt_at`
  succeeded, which the registry records as `last_success_at`.

**Why not the alternatives:**
- **`create` waiting for the host:** making a host takes about ten minutes, longer than an agent's
  tool call runs by default, and a call killed while it waited would leave the host half made.
- **The first connection making the host**, as it starts a stopped box: the same ten minutes inside
  ssh's connection, which every client would have to wait out (the desktop app passes
  `ConnectTimeout=30`, D12's E3.03 finding), with the same half-made host when one gives up.
- **The keeper making hosts:** it would have to talk to AWS, which keeper.md rules out, for a job
  that happens once per project.

### D49. The operator's commands name a host, and without one act on today's box

**Decided, architect, 2026-11-20.**
- **`deploy`, `up`, `sync`, `down`, `status` and `grow` take `-Host <project>`.** Without it, each
  acts on swimcoach's host, the `agentbox` stack, exactly as today, so every command line in the
  repository and every conformance case keeps its meaning.
- **`deploy -Host <project>` creates the host's stack when it has none**, and updates it otherwise
  (D39's resize path, per host).
- **A new command, `bootstrap`, runs the toolchain bootstrap** (D46) on the host it names, or on the
  box without `-Host`.
- **`status -All` reports every host in `hosts.json`, and `down -All` stops every one that is
  running.** They are the cost guard's tools until v0.08 (D51).
- **The ProxyCommand finds a lease's host from the lease itself**: it reads the lease state file
  read-only, as the keeper does, for the record whose `ssh.host_alias` is its argument, then that
  lease's project in `hosts.json`. An `agentspace-host.<project>` alias names its host directly, and
  no argument means the box. So the alias line's format, `"<program>" <alias>`, does not change, and
  every alias file already on the laptop keeps working.
- **Changed for v0.11 (architect, 2026-11-25, for v0.11-T01, pins P21 and P22; #0229):** the
  ProxyCommand finds a lease's record by the alias its stored `project` and `id` build
  (`agentspace-<project>-<first 8 hex digits of id>`), and also, as before, by a `ready` record's
  `ssh.host_alias`. A record that is not `ready`, or is stored `ready` at or after its `expires_at`,
  is refused with exit 1 and no tunnel, before the host registry is read. **An argument of lease
  alias form, when the lease state file exists and cannot be read or is not valid, is refused the
  same way**, where until v0.11 it went to the box (architect, 2026-11-20, for v0.07-T01): with the
  file broken no lease command works (P15), so refusing costs a ready lease nothing it still had,
  and keeps a released lease's alias from reaching the box. Any other argument keeps v0.07's rule.
  operator.md and driver.md own the detail, and D55's table row below is history.
- **The token push and its stamp are per host** (D50).

### D50. One holder per host, one push stamp per host, one CA for every host

**Decided, architect, 2026-11-20.**
- **The keeper holds one holder per host** (D30's "one per project host"). Each pass groups the
  ready leases by their host, and for each host holds through the one that expires last, as it does
  for the one box today. The holder record holds one entry per host; its form is state.md's.
  The laptop's ends of the forwards are shared: each host binds the board's ports on its own
  loopback, so two holders never contend.
- **The push stamp is kept per host.** One stamp for all would differ at every connection to
  another host, since it covers the instance ID, and so push at every connection. A stamp per host
  pushes once per host per change, as today.
- **Every host trusts the one CA** (D7, D17). `sync -Host` sends it; a replaced CA MUST be synced to
  every host, which `sync -All` does, and D17's replacement steps now say "every host".
- **The time zone push and `CLAUDE.md`'s copy go to each host** as they go to the box (D32).

### D51. Until v0.08, every host a turn starts is stopped at its close

**Decided, architect, 2026-11-20**, extending AGENTS.md's rule for the box ("Sizing the box before
it runs agents", last bullet) to every host. v0.08 (#0048) replaces it with lease-based stop.
- **A turn's close MUST name every host it used**, stop each with `down -Host` or `down -All`, and
  confirm with `status -All` that each is `stopped`.
- **D11's idle stop and the CloudWatch backstop apply to every host**: each host's stack carries
  its own alarm (D44), and `sync` installs the idle check on each.
- **Each host is sized by hand for its use, as the box is** (D39), through its own stack's
  `InstanceType` and `deploy -Host`.
- **A host is made only for a project Terry has named** (D54, which closes Q6).

### D52. Sign-ins and the checkout on a new host are by hand, once, by a written procedure

**Decided, architect, 2026-11-20.** Card #0009 automates the sign-ins after 1.0.
- **Terry signs in on each new host once**: Claude Code, Codex and gh, as how-it-was-built.md's
  step 5 does for the box, over `ssh agentspace-host.<project>` (D47), with `-L 1455:localhost:1455`
  for Codex.
- **The project's checkout is cloned in the same sitting, after gh's sign-in**, with
  `gh repo clone <owner>/<repo> ~/<project>`, since agentspace knows no project's repository and a
  private one needs gh's credential. Cloning before the sign-in would fail for a private repository.
- **The procedure is written in the README by the story that makes the first new host**, and the
  operator's provisioning run ends by printing where it is. A host is `ready` for leases before the
  sign-ins: `ready` means a connection is expected to succeed (lease-api.md, States), not that an
  agent can work there yet.

### D53. v0.07's done-when is shown by live checks, with Terry's yes for their instance hours

**Decided, architect, 2026-11-20** (D19).
- **No stand-in can show a host being made**, so the stories' done-whens name these live checks:
  - **A first agentspace lease answers `pending`, and becomes `ready`** once its host's run ends,
    with `agentspace-host-agentspace` created, set up and recorded `ready` in `hosts.json`.
  - **The lease's alias reaches the new host**, and the keeper holds the board there.
  - **After Terry's sign-ins (D52), an agent in a desktop-app session on the lease works a card on
    the agentspace board.**
  - **A swimcoach lease created before and after connects to the box as it did**, with its alias
    file byte for byte as v0.06 writes it.
  - **`lease create`, `get` and `list` print documents that validate against contract v0's
    schemas** throughout.
  - **The `agentbox` change set is empty** (D44).
- **Terry's yes is asked once, before the first live check, for the instance hours it starts**, and
  every host it started is stopped at its close (D51).
- **conformance.md's coverage table is read for every "None" these change** (architect.md,
  Breaking an epic into stories, step 5), and each gets a case or one of these checks.

### D54. A host is made only for a project Terry has named

**Decided, Terry, 2026-11-20**, taking the architect's recommendation (Q6, closed). A host costs
its disk while stopped, about $0.64 a month at 8 GiB and $1.60 at 20 GiB, and about $0.20 an hour
while running at `m9g.xlarge`, so a mistyped `--project` MUST NOT make one.
- **`%USERPROFILE%\.agentspace\projects.json` lists the projects that may have a host made.** It
  is JSON with a draft 2020-12 schema in `schemas/state/` (D40), and its exact form is state.md's.
  Every entry takes Terry's yes, recorded with its date where the architect writes it; the
  architect MAY write the file, and nothing in agentspace adds to it on its own.
- **For v0.07 it holds `agentspace` alone.** swimcoach needs no entry: its host already exists in
  `hosts.json` (D43, D45), and the list governs only making a host.
- **A project that has a host in `hosts.json` is placed as D48 says, listed or not.**
- **A lease for a project with no host and no entry is `unsatisfiable` with `no_capacity`**,
  whose meaning contract v0 already gives: "The request is supported, but no capacity can be found
  for it." Its message names the project and no backend (D1), and nothing is issued or started.
  lease-api.md's note that v0 never reports `no_capacity` changes to say the EC2 driver reports it
  for such a project; no schema or code changes, so the contract does not.
- **A missing `projects.json` lists nothing.** So a laptop without one makes no host at all.
- **Changed for v0.12 (architect, 2026-11-26, D91):** an entry approves platforms, each with
  Terry's yes and its date; an entry that names none approves `linux/arm64` alone. A lease for a
  platform its project is not approved for, with no host there, is `unsatisfiable` with
  `no_capacity`.

### D55. v0.07 is twenty stories in six turns: specs, foundations, programs, conformance, live

**Decided, architect, 2026-11-20, when Terry had v0.07 (#0047) broken into stories** ("Break v0.07
into stories"). It lays v0.07 out as D42 laid out v0.06, on the designs of D43 to D54, and the
stories' cards carry the detail. Terry, the same day: every story's card names each subagent with
its `Model/effort`, and a story is split into parallel workstreams wherever the work divides
cleanly and that is a net win (D31).

**The pinned names.** Every story uses these, and the specs written in T01 own their exact forms
(state.md for files, operator.md for command lines, driver.md for the driver):

| Name | Pinned as |
|---|---|
| The box | The host whose record has stack `agentbox`; its project is `swimcoach` (D43) |
| A host's stack | `agentbox` for the box; `agentspace-host-<project>` for every other (D44) |
| A host's operator alias, and its key's name | `agentspace-host.<project>` (D47), one file in `<ssh folder>\agentspace.d\`, owner mark `# agentspace host <project>; <comment>`, so that no lease's release or overwrite ever matches it |
| The host registry | `%USERPROFILE%\.agentspace\hosts.json`, `{"version":0,"hosts":[{"project","stack","state","instance_id"?,"last_attempt_at"?}]}`, `state` one of `creating`, `ready`, `failed`; its lock `hosts.lock` beside it. Missing reads as the box's record alone, written by the first change (D45) |
| The project list | `%USERPROFILE%\.agentspace\projects.json`, `{"version":0,"projects":[{"name","approved"}]}`, `approved` a date `YYYY-MM-DD`; missing lists nothing (D54) |
| A host's folder | `%USERPROFILE%\.agentspace\hosts\<project>\`: the operator's key `id_ed25519`, its certificate `id_ed25519-cert.pub` (key ID `operator-<project>`, principal `ubuntu`, valid one hour, signed by each command), the run's log `provision.log`, the run's lock `provision.lock` (held for the run's life, so a held lock means a run is running), and the host's push stamp `localswim-pushed.json` |
| The box's own files | Unchanged: its push stamp stays `%USERPROFILE%\.agentspace\localswim-pushed.json`, its holder record `<state folder>\board-holder.json`, so swimcoach's side reads as v0.06 left it |
| Agentspace's host keys | `%USERPROFILE%\.agentspace\known_hosts`, written only by ssh (D47) |
| Another host's holder | `<state folder>\board-holder.<project>.json` and `board-holder-ssh.<project>.log`, in the box's files' forms |
| A lease alias for a host that is not the box | Today's block with `HostKeyAlias agentspace-host.<project>` and one more line after it, `UserKnownHostsFile "<known_hosts path>"`, the path written as the key's is. The box's lease aliases keep v0.06's bytes |
| The operator's new command lines | `-Host <project>` on `deploy`, `up`, `sync`, `down`, `status`, `grow`; `-All` on `status`, `down`, `sync`; `bootstrap [-Host <project>]`; `provision -Host <project>`, the run D48 starts, which a person MAY run too |
| Which host a connection reaches | An `agentspace-host.<project>` alias: that project's host. A lease alias: the record in the lease state file with that `ssh.host_alias`, then its project's `ready` host. No alias, or a project with no `ready` host: the box |

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when every
pull request of the turn before is merged (D16). All six run on the laptop; only T05 and T06 start
instances.

| Turn | Stories | What | Peak |
|---|---|---|---|
| T01 | S01 to S05 | **The specs and the template.** state.md and the two new schemas; operator.md; driver.md and lease-api.md; keeper.md; the template's `HostName` and `CaPublicKey` with the empty `agentbox` change set shown live, and the bootstrap's Rust and gcc | 9 subagents |
| T02 | S01 to S04 | **The foundations, as libraries.** `agentspace-hosts` (new); `agentspace-detach` (new), the detached start out of `agentspace-launch`; `agentspace-alias` and `agentspace-credential` for host aliases and the operator's certificate; `agentspace-box` and `agentspace-push` per host | 10 |
| T03 | S01 to S05 | **The programs.** The driver and the lease CLI; the operator's commands; `deploy`, `sync`, `bootstrap` and `provision`; the ProxyCommand; the keeper | 13 |
| T04 | S01 to S04 | **Conformance.** The lease CLI's cases; the operator's and the ProxyCommand's; the keeper's, with conformance.md's coverage; the whole suite against T03's build | 11 |
| T05 | S01 | **The install and the live checks** of D53, but the sign-ins | 2 |
| T06 | S01 | **The done-when:** Terry's sign-ins on agentspace's host, its checkout, and an agent working an agentspace card there | 1 |

**Pins as code, committed by the architect before T03**, as D42's stubs were: the driver boundary
gains `Driver::check_pending` (a default that does nothing) and the driver's `Context` gains the
operator program a run starts; `agentspace-driver-ec2` gains a stub `place_pending`; and
`agentspace-sync` gains stubs of `bootstrap` and `provision` and a `Target` parameter on `sync` and
`deploy`. Each returns `not built yet` until its T03 story builds it. The T02 crates' public APIs
are pinned on their cards, so T03 builds on merged code.

**Changed during T01 (architect, 2026-11-20, on the dev lead's questions from E0.07-T01-S03):**
- **The driver's `Context` also gains `state_dir`**, since `place_pending` writes the lease state
  file, and the run builds that Context from the variables its detached start is given.
- **The lease CLI names the run's program with a variable of its own, `AGENTSPACE_PROVISION_CMD`**,
  never `AGENTSPACE_OPERATOR_CMD`, which the conformance harness sets to the operator under test.
- **`agentspace-detach` passes an environment** (`AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR`,
  `AGENTSPACE_PROXY_COMMAND` when set, and `USERPROFILE`), and uses no launch files.
- **E0.07-T04-S01 re-seeds the lease CLI suite's throwaway homes**, because under D54 a home with no
  `projects.json` answers `no_capacity` for every project but swimcoach; E0.07-T03-S01's
  conformance done-when keeps only the cases that never reach place. T04-S01 grows to 2.5 hours.
- **A host is never sized by the box's parameters** (on E0.07-T01-S01's finding: one
  `stack-parameters.json` would size whichever host is deployed next). A new host's stack takes
  only `SubnetId` and `VpcId` from that file, with every other size at the template's default; an
  existing host's stack is deployed with every parameter's previous value; and a host other than
  the box changes size only through `deploy -Host <project> -InstanceType <type>` (D39, D51).
  Plain `deploy` of the box keeps today's path.

**Added during T02 (architect, 2026-11-20, on Terry's word: "Apply card #161 ... Follow
agentspace's own process for the work"):**
- **E0.07-T02-S05 (#0162) moves the token push from localswim's `bot.xml` to `bot.json`**, carrying
  #0161. localswim's PR #13 (8d9d583) changed the launch credentials from CLIXML to JSON, so after
  localswim's next cold start the push could read no token. Its spec is localswim's
  `docs/windows-operations.md`, "The service receipt and credential files", and operator.md cites
  it rather than restating the formats.
- **It is a story of T02 that runs after E0.07-T02-S04 (#0149)**, as architect.md's step 11 puts a
  defect that blocks the next turn: #0149 changes the same push crate, and the fake `bot.xml` it
  replaces is written by tests in the operator, sync and ssh-proxy crates that T03's #0151, #0152
  and #0153 own. T02's wall-clock budget becomes 5 hours, and v0.07's 17.
- **The run records in `docs/runs/` are not rewritten**: they record what was true when they ran.

**Carried in, with `references`:** #0137 (tests that change their own environment), its
`agentspace-launch` half by E0.07-T02-S02 and its `agentspace-push` half by E0.07-T02-S04; #0138
(a conformance file that does not tolerate a missing `board-holder.json`) by E0.07-T04-S03; and
#0027 (the operator from Git Bash) by E0.07-T05-S01, as the handoff asks at the next live use.

**Why this shape:**
- **Specs first, as v0.04 did for v0.05 and v0.06 (D34).** Twelve decisions change four specs, and
  a builder reads the spec, never the decision alone. Writing them in parallel is safe because the
  names above are pinned here, and the architect reviews the four together.
- **Libraries before programs.** Every T03 program needs the registry, the detached start, the
  host alias and per-host box access; built first, they are merged code in T03, and only the
  calls between T03's own stories need stubs.
- **The live checks come last, and only after the whole suite passes**, as v0.06's cutover did
  (D41), so no instance is started for a build that fails a check a stand-in could have shown.
- **T06 is a story of its own** because it waits on Terry's sign-ins, which pause its clock in
  Needs Terry, and T05's evidence MUST be merged before he is asked.

## v0.08: host lifecycle and cost guard

**D56 to D62 settle v0.08's (#0048) design calls before its stories are laid out**, as
[handoff-v0.07.md](handoff-v0.07.md#the-scope-ahead-v008) asks. Each is the architect's,
2026-11-21, unless it says otherwise. They bind the stories, which carry each one into the spec
that owns the fact in the same pull request that builds it (D34). One number and two choices were
Terry's, Q8 to Q10, and he made them the same day, taking the architect's recommendations: a
15-minute grace, the box guarded like every host, and unexplained hosts reported by the log and
`status -All` alone. He also said yes to D62's instance hours ahead of the live turn.

**What none of them changes:** the lease contract (D1). Every output, schema and reason code of
contract v0 stays as it is, and nothing in a lease says when or why its host stops.

**Words used here:**
- **A live lease** is one whose state, read as lease-api.md's States read it, is `pending`, or
  `ready` with its `expires_at` after now. An `expired` lease is not live, though its record still
  says `ready`.
- **A host's last lease end** is the latest of its project's leases' ends: `released_at` for a
  released lease, `expires_at` for one that expired. A host that never had a lease has none.
- **A host's lease horizon** is the latest `expires_at` among its project's live ready leases, or
  its last lease end when it has none.
- **Changed for v0.08-T01 (architect, 2026-11-21, on the dev lead's pins P10 and P11; state.md,
  "Live leases and the lease horizon", owns the exact rule):** a released lease's end is the
  earlier of its `released_at` and its `expires_at`, so a lease released after it expired ended at
  its expiry; a released lease that was never ready ends at its `released_at`. A project whose only
  live leases are `pending` has the reading's time as its horizon, so a host waiting on a
  placement is not powered off by its own check while the laptop's guard runs, and stops a grace
  after the last guard run when the laptop goes away.

### D56. A host runs only while its project holds a live lease; the laptop's guard stops it otherwise

**Decided, architect, 2026-11-21.** It replaces D11 on the laptop's side, and D51 once v0.08 is
installed. **The grace is 15 minutes** (Terry, 2026-11-21, closing Q8), so a host is stopped
within 25 minutes of its last live lease's end.
- **A live lease explains its host, whatever the host is doing.** A quiet lease, with no session
  and no CPU work, keeps its host from the guard until the lease ends. A host whose project holds
  no live lease is unexplained.
- **A new operator command, `agentspace-operator guard`, stops every unexplained host.** In one
  run it reads `hosts.json`, the lease state file read-only, and every host's EC2 state in one
  `ec2 describe-instances` call. Each `running` host with no live lease is stopped, as
  `down -Host` stops it, once the grace has passed since the later of its launch time and its last
  lease end. Before then the run logs it as unexplained with the time it will stop.
- **The guard MUST NOT stop a host while its provisioning run holds `provision.lock`** (D55's pin),
  since a host being made has only `pending` leases, and its run starts and syncs it.
- **The keeper starts the guard**, detached through `agentspace-detach` as the lease CLI starts a
  provisioning run (D48), at its first pass and then at most once every 5 minutes, and never while
  one runs (a `guard.lock` beside `hosts.json`, held for the run's life). **The keeper still never
  talks to AWS or a host itself** (keeper.md, Where it runs): it starts a program, as it starts
  holders. Its log line for the start is keeper.md's, written by the story that builds it.
- **The guard logs to `%USERPROFILE%\.agentspace\guard.log`**: one line per host per run that
  stops a host, finds one unexplained, or fails, and nothing for a host that is explained or
  stopped. A run whose AWS call fails, an expired sign-in included, logs that and stops nothing.
- **The stated time:** a host is `stopped` within the grace plus 10 minutes of its last live
  lease's end, whether by release or by expiry: up to 5 minutes until the next guard run, and the
  rest for the stop itself. The same bound holds for a host started with no lease at all,
  counted from its launch.
- **Nothing renews a lease on its own.** A lease ends at its `expires_at` unless its holder renews
  it (D24), and its host is stopped a grace later. Sessions open past expiry stay open, since a
  certificate is checked only at login, and end when the host stops. The architect's turns SHOULD
  give a dev lead's lease a TTL that covers the turn, and renew it when a turn runs long.
- **Work on a host by hand is done under a lease.** D52's sign-in procedure, a `sync`, `grow` or
  `bootstrap` run by a person, and any direct session: each is stopped a grace after launch or
  after the project's last lease end, unless a live lease explains the host. README's procedure
  gains a first step, `agentspace lease create --project <project>`, and its release at the end.
- **Every host is guarded, the box included** (Terry, 2026-11-21, closing Q9). Direct work on the
  box through his own `agentspace` entry is done under a swimcoach lease, as on any host.
- **Hosts stay `ready` in `hosts.json` when stopped**: the registry records whether a host is made,
  never whether it runs (D45). Start-on-connect is unchanged, so a stopped host's next lease starts
  it with its first connection, as the box's leases do today.

**Why the laptop and the keeper:**
- **Only the laptop knows a lease ended.** Expiry is decided when a lease is read (lease-api.md,
  States), and release writes only the laptop's state file. The keeper already reads that file
  every 30 seconds and applies expiry by the pass's time (keeper.md, Which leases are ready).
- **Starting the guard from the keeper adds nothing to Terry's laptop.** A scheduled task of its
  own would be a second task to install, watch and reverse (D41); the keeper's task already runs at
  every logon.
- **Lease-based, not activity-based, is the release's point** (D25). D11 stopped a host under a
  held lease that went quiet, and kept one up for any leftover session after release (#0064); the
  guard does neither.
- **One `describe-instances` call every 5 minutes** costs nothing measurable, and a host's stop
  never waits on a person.

### D57. A host bounds itself by its lease horizon while the laptop is away

**Decided, architect, 2026-11-21.** It keeps D11's on-host idle stop and adds a lease-based bound
under it.
- **The on-host idle check keeps D11's rule unchanged**: power off after 60 minutes with no SSH or
  Session Manager session, no patch run and no CPU work. Sixty minutes is Terry's number, with his
  reason in README ("a lunch break shouldn't cost a reboot"), and a host left alone over lunch
  with its lease live is explained.
- **Each run of the guard sends every running host its lease horizon** when it differs from the
  one last sent, with one `ssm send-command`, as `up`'s patch check sends one. The host keeps it in
  `/run/agentspace/lease-horizon`, which a boot clears, so a host that has just started holds no
  horizon until the next guard run.
- **Once the horizon plus the grace (D56's 15 minutes) has passed, the idle check powers the host off at the
  first check with no SSH or Session Manager session, whatever its CPU is doing.** A host with no
  horizon file keeps D11's rule alone.
- **So a host bounds its own cost with the laptop off or asleep**, which is when the guard cannot
  run: an idle host stops after 60 minutes, as today, and a busy one no later than its horizon,
  the grace, and one 5-minute check after its last session ends.
- **Changed when v0.08 was laid out (architect, 2026-11-21, D63):** the guard sends the horizon to
  every running host at every run, not only when it changed, so no file on the laptop has to
  remember what was sent, and a host that rebooted gets it back within 5 minutes. A host whose
  project has never had a lease is sent its launch time. A send that fails is logged and tried
  again at the next run.
- **Changed for v0.08-T01 (architect, 2026-11-21, on the dev lead's pin P12): the guard sends the
  later of the horizon and the host's launch time.** A host started with no live lease would
  otherwise be sent a last lease end from before its launch, and power itself off at its first
  check with no session, before the guard's grace, which D56 counts from the later of the two. With
  the later of the two, the host's bound and the guard's agree. state.md's horizon is unchanged;
  operator.md's guard section states the send.
- **Changed for v0.08-T01 (architect, 2026-11-21, on the dev lead's pin P9): a running patch run
  holds off the horizon power-off, as a session does**, and as it holds off D11's rule. A power-off
  in the middle of an upgrade can leave dpkg half configured, and the patch unit is bounded by its
  own 20-minute limit (`TimeoutStartSec`), so the bound moves by at most that.

**Why on the host, and why a horizon:**
- **The keeper's holder is a session on every host with a live lease while the laptop is on**
  (D50), so the laptop away is the case the guard cannot cover. With the laptop off, every
  desktop-app connection is gone too (D8), and only work running on the host itself keeps it busy:
  an agent run there in a terminal multiplexer, a sampler (D33), or a runaway process.
- **CPU work still counts before the horizon**, because an agent working on the host on its own
  with a live lease is the remote compute agentspace exists for. After the horizon no lease
  explains the work.
- **A horizon from a guard run, not from the push.** A renew changes no connection (D24), so a
  horizon sent by the ProxyCommand's push would go stale at every renew and could stop a host
  under a renewed lease. The guard sends it within 5 minutes of a renew while the laptop is on. A
  renew made less than 5 minutes before the laptop goes away is the one gap, and it costs a host
  stop, never a running cost.
- **Not by instance tags read from the metadata service**, which would need a change to every
  host's instance options for the same one value.

### D58. The CloudWatch backstop stays, lengthened from 3 hours to 24

**Decided, architect, 2026-11-21.** It closes #0043, which becomes OBE when it is built.
- **Each host's alarm stops it after 24 hours averaging under 1% CPU**: `Period` 3600 and
  `EvaluationPeriods` 24, the longest an alarm with a one-hour period can evaluate. The template's
  alarm changes in place, so `agentbox`'s change set holds that one modification, read live before
  the merge as D44's empty one was.
- **Changed for v0.08-T01 (architect, 2026-11-21, on #0171's review): 24 hours is a choice, not
  AWS's limit.** The clause above is wrong: an alarm whose period is an hour or more MAY evaluate up
  to 7 days (`Period` times `EvaluationPeriods` at most 604,800 seconds); the one-day limit holds
  only for periods under an hour. A day is kept because it outlasts any quiet stretch a held lease
  is expected to have, while bounding a host whose idle check has died to about $5 of running time.
- **Its job is a host whose on-host idle check has died**, idle, with the laptop away. Its cost
  does not change: it is the alarm each host already has.

**Why not the alternatives:**
- **Three hours stops a host under a quiet held lease**, sessions included (#0043), and under v0.08
  every live lease holds a session through the keeper's holder, so it would do so routinely.
- **A heartbeat metric from the host**, alarmed when it stops, would catch a dead check sooner, but
  needs `cloudwatch:PutMetricData` on every host's role, a custom metric per host, and an alarm
  that treats missing data as breaching while a stopped host reports none. That is more design and
  more cost than the case is worth.
- **The case left uncovered is a host whose idle check has died while it is busy, with the laptop
  away for longer than a day.** The guard reports and stops it when the laptop returns, if no live
  lease explains it.

### D59. A release ends the lease's own connections on the laptop

**Decided, architect, 2026-11-21.** It meets #0064.
- **`agentspace lease release` ends every ssh client on the laptop whose destination is the
  lease's alias, with its ProxyCommand**, before it deletes the alias. The keeper's holder is left
  to the keeper, which stops it at its next pass (keeper.md, Stopping a holder).
- **The far end of each ended connection is dropped by the host's sshd within about 90 seconds**,
  by the `ClientAlive` bound every host already has (`51-agentspace-logins.conf`), since the
  Session Manager tunnel never passes a client's close on.
- **The release's document is unchanged** (contract v0). How many connections it ended is logged
  where lease-api.md says, written by the story that builds it.
- **No call to a host is made.** A release stays laptop-local and works on a stopped host.
- **Changed when v0.08 was laid out (architect, 2026-11-21, D63):** the keeper's holder is ended
  with the rest, rather than left to the keeper. A release then needs nothing from the keeper's
  files, and the keeper treats the holder as one its look finds gone, with its release grace
  (keeper.md, Release grace), which is what its own stop at the next pass would have cost.
- **Changed for v0.08-T01 (architect, 2026-11-21, on the dev lead's pin P23.3): a release walks
  twice**, once before it deletes the alias and once after, and counts both in its one line. A
  client that reconnects by itself, as the desktop app's does, can come back through the alias in
  the seconds the first walk takes, while the alias and its credential still exist; the second
  walk ends it, and once the alias is gone no client can connect through it again.
- **Changed for v0.10-T03 (architect, 2026-11-24, on the dev lead's pins P8 to P11; #0196, #0220):
  a release walks again after its second walk while the last walk ended a client**, at most six
  walks in all, none starting more than 10 seconds after the first, and counts them in its one
  line. A client below a program that has exited, whose handle its parent client still holds, is
  in no walk's tree until its parent is gone, so a chain two deep outlived two walks: that was
  #0196. A release MUST leave no process holding the alias that its endings can end
  (driver.md, Release a lease).
  - **"Once the alias is gone no client can connect through it again" is withdrawn.** The desktop
    app's ProxyCommand keeps the alias's line in its own file, so it can start the ssh proxy for
    the alias after the alias file is gone; the proxy then sends a released lease's alias to its
    host, where the certificate is still valid until it expires (D10). It is carded for a later
    release, and the release's rule names it as its limit.
  - **The cleaner fix, a found client that no built tree holds taken as a top in the same walk**,
    is in `agentspace-connections`, which no v0.10-T03 story owns; it is carded for later, and the
    bounded further walks stand until then.
- **Changed for v0.12 (architect, 2026-11-26, D99; #0228):** one walk ends a chain of any depth,
  taking a found client that no built tree holds as a top in the same walk. The bounded further
  walks stay as a backstop for a client that reconnects during the release, and are no longer what
  meets #0196.

**Why the laptop's end:**
- **Every client is on the laptop today** (D8): the desktop app's connections and the holder.
- **The host's end needs a connection to the host at every release**, which would make release slow,
  and fail on a stopped host. The guard stops a host whatever sessions it holds (D56), so a
  connection the release missed costs at most a grace of running time.

### D60. `status -All` is the one command that lists every host with its live leases

**Decided, architect, 2026-11-21.**
- **`agentspace-operator status -All` gains, for each host**: its project, its registry state, its
  EC2 state, its live leases' count, and for a running host that no live lease explains, the word
  `unexplained` and the time the guard stops it. Its exact lines are operator.md's.
- **It prints counts, never lease IDs**, so its output is safe to show in a live run's record
  (AGENTS.md, "A live run on Terry's real setup MUST mask what it reads before it prints it").
- **An unexplained host is reported by the guard's log line and by `status -All`, and nowhere
  else** (Terry, 2026-11-21, closing Q10): the guard stops it on its own, so nothing needs his
  phone.

### D61. v0.08 carries #0163, #0164, #0166 and #0167

**Decided, architect, 2026-11-21.** v0.08 starts and stops hosts more than any release before it,
and each of these is about a host's start, size or tools.
- **#0163, a new host's first provisioning run failing at sync.** The outcome is required: a first
  run succeeds without the 15-minute patch wait, and the host has had its patch run before its
  first lease is placed. The architect's preferred mechanism is that the run starts this boot's
  `agentspace-patch.service` itself once `sync` has installed it, and waits for its marker, a
  patch reboot included. The spec turn rules on it after a probe on a host, since the unit is a
  `oneshot` that MAY reboot (handoff-v0.07.md, Lessons: ask for a probe before ruling on how an
  OS call behaves).
- **#0164, `grow -GiB 0`.** `grow` refuses an `<n>` of 0 or less as a usage error, with exit 2 and
  no AWS call. The AWS stand-in stops modelling EC2's refusal, and a conformance case counts no
  `ec2 modify-volume` call. **Changed for v0.08-T01 (architect, 2026-11-21, on the dev lead's pin
  P7): exit 1, not 2.** operator.md's Exit codes give every operator usage error exit 1, and grow
  is not made the one exception. A negative `<n>` is refused the same way, so conformance's
  existing `-GiB -1` case in `test-unmet-commands.ps1` changes with it, in E0.08-T04-S01.
- **#0166, tools on an interactive shell's `PATH` only.** Every tool the `agent-linux` profile's
  agents use (`rustc`, `cargo`, `codex`, `claude`, `gh`) MUST be found by a non-login,
  non-interactive shell over ssh. The bootstrap links each into `/usr/local/bin`, through rustup's
  proxies and fnm's default alias, so each follows its tool's updates. A live check on both hosts
  runs `ssh <alias> 'command -v rustc cargo codex claude gh'`.
- **#0167, "The host is ready." printed twice, and a push at every start.** The spec turn checks
  operator.md's stamp rule against the build's push decision through the conformance seam, and
  rules whether a start makes the push due or the build pushes when it is not. Then the nested
  line is withheld from the outer connection's stderr.

**Changed when v0.08 was laid out (architect, 2026-11-21, D63):**
- **#0163's mechanism is pinned, and its probe is T05's live check.** `box/system/install.sh`,
  when it finds no `/run/agentspace/patched`, starts `agentspace-patch.service` with `--no-block`
  as well as enabling it; `sync`, right after its install row, waits for the patch check to answer
  `patched` before its next row, through Session Manager as `up`'s wait does, which outlasts a
  patch reboot. Every nested connection after that row finds the host patched. T05 shows it on a
  host with this boot's marker removed by hand, since both hosts already exist and no new host is
  made in v0.08.
- **A failed patch run never fails a sync** (architect, 2026-11-21, for v0.08-T01, pin P21). The
  wait ends at `patched`, or at once when `agentspace-patch.service` has failed, with a warning
  that points at the host's journal, and sync goes on. Before v0.08 no sync depended on patching,
  and a broken package mirror MUST NOT block every sync. The install starts a failed run again at
  each sync, so each sync is its retry. **The same holds for a connection** (pin P24.2): `up`
  treats a failed run as it treats an unknown answer and does not wait, so a lease's connection in
  a host's first 20 minutes after a failed run gets through at once, where v0.07 made it wait 15
  minutes and then fail. The host runs unpatched until a later run succeeds, as any host whose
  patch run fails does.
- **#0166's PATH is set by `box/system`'s install, not by links from the bootstrap:** the install
  writes the `PATH` of `/etc/environment`, which every ssh session reads through PAM, with
  `~/.cargo/bin`, `~/.local/bin` and fnm's default alias folder after the system's own folders.
  Links made by the bootstrap would dangle for tools installed later by D52's sign-ins, and the
  install runs at every `sync`, so the box gets it too.

**Not carried:** #0137 and #0138 are fixed and merged, and wait only on Terry's card moves;
#0109 and #0082 stay before v0.09's measurement. **Changed by D64 (architect, 2026-11-23):**
v0.09 runs no measured turn, so both wait for the next one.

### D62. v0.08's done-when is shown by live checks on both hosts, with Terry's yes for their instance hours

**Decided, architect, 2026-11-21** (D19, as D53 for v0.07).
- **No stand-in can show a host stop, so the stories' done-whens name these live checks**, each on
  the box and on agentspace's host unless it says one:
  - **Release:** the project's last live lease released, the host `stopped` within D56's bound,
    measured from `released_at`.
  - **Expiry:** a lease with a short TTL left to expire, the same bound from its `expires_at`.
  - **A quiet held lease:** a live lease with no session but the holder's and no CPU work keeps its
    host past the grace.
  - **Next lease:** a new lease's first connection starts the stopped host, and the time to a
    prompt is recorded.
  - **Unexplained:** a host started with `up -Host` and no lease is reported by `guard.log` and
    `status -All`, and stopped within the bound (agentspace's host only).
  - **The laptop away:** with the keeper stopped and a CPU-busy process left on the host, the host
    powers itself off past its horizon plus the grace (D57; agentspace's host only).
  - **A release ends its connections** (#0064): a desktop-app session left open on a lease, the
    lease released, no ssh client of that alias left on the laptop, and no session of that lease
    on the host 2 minutes later.
  - **#0163, #0166:** a host's provisioning run's patch step on agentspace's host, with no
    15-minute wait, and `command -v` finding every tool on both hosts.
  - **The alarm:** `agentbox`'s change set holds only the alarm's modification.
- **Terry said yes on 2026-11-21, ahead of the live turn, to up to 6 instance hours** at
  `m9g.xlarge`, about $1.20, most of them graces waited out. A live turn that would pass 6 MUST
  ask him again before it does. Every host is confirmed `stopped` at the close.
- **conformance.md's coverage table is read for every "None" these change** (architect.md,
  Breaking an epic into stories, step 5), and each gets a case or one of these checks.

### D63. v0.08 is twenty-one stories in six turns: specs, foundations, programs, conformance, live

**Decided, architect, 2026-11-21, when Terry had v0.08 (#0048) broken into stories:** "break out
v0.08 stories and create a staffing plan that uses as many subagents per story as can be used
effectively". It lays v0.08 out as D55 laid out v0.07, on the designs of D56 to D62, and the
stories' cards carry the detail.

**Terry's staffing order, the same day, extends D31:** each story uses as many subagents as can be
used effectively. Where one file has to be written by several hands, drafters each write their own
sections into draft files they own, under the worktree's `target\drafts\`, and one integrator owns
the file. Disjoint ownership (D31) still holds, and parallelism that costs more than it saves is
still not planned.

**The pinned names.** Every story uses these, and the specs written in T01 own their exact forms
(operator.md for command lines, the guard and the host's files; keeper.md for the keeper; state.md
for laptop files; driver.md and lease-api.md for release):

| Name | Pinned as |
|---|---|
| The grace | 15 minutes, a constant, not a parameter (D56); on a host, `HORIZON_GRACE_MINUTES=15` in `/etc/agentspace/idle.conf` |
| The guard | `agentspace-operator guard [-Quiet]`, with no `-Host` or `-All`: every host in `hosts.json`, every run. Its logic is the new crate `agentspace-guard`; the operator crate dispatches to it |
| The guard's files | `%USERPROFILE%\.agentspace\guard.log`, one line per host per event (stopped, unexplained, or failed, a failed horizon send included; a horizon sent is not logged), each with its time and `host=<project>`; `guard.lock` beside `hosts.json`, held for the run's life. A run that finds it held exits 0 at once and logs nothing |
| Live lease, last lease end, horizon | Functions of `agentspace-state` over the lease state file's records, one home for both the guard and `status -All`, by the words D56 to D57 define. Their signatures are pinned on E0.08-T02-S01's card |
| The keeper's start of the guard | At its first pass, then at most once every 300 seconds, through `agentspace-detach`, never while `guard.lock` is held. The program is `AGENTSPACE_GUARD_CMD` when set, else the install folder's `agentspace-operator.exe`, with the argument `guard` |
| The horizon on a host | `/run/agentspace/lease-horizon`, one line holding the horizon as Unix seconds and a line feed, root-owned, mode 0644, written by one `ssm send-command` per running host per guard run, with the comment `agentspace guard: lease horizon` |
| The idle check's seams | `AGENTSPACE_IDLE_STATE` (default `/run/agentspace`), `AGENTSPACE_IDLE_CONF` (default `/etc/agentspace/idle.conf`) and `AGENTSPACE_PROC_STAT` (default `/proc/stat`), for `box/tests` alone |
| `status -All`'s new lines | `Leases    <n> live` for every host, and `Guard     unexplained; stops at <h:mm><am\|pm>` for a running host no live lease explains, in the laptop's zone, both after the host's existing lines |
| Release's connections | The new crate `agentspace-connections`: `end_alias_clients(alias) -> Result<usize>` ends every `ssh.exe` on the laptop whose destination argument is the alias and every `agentspace-ssh-proxy.exe` whose argument is, each with its tree, and returns how many it ended. The EC2 driver's release calls it before it deletes the alias |
| The alarm | `Period` 3600, `EvaluationPeriods` 24, description `Stops ${HostName} after 24 hours averaging under 1% CPU.` (D58) |
| #0163 and #0166 | As D61's change above |
| Branches | `v0.08/e0.08-tnn-smm` (D29) |

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when every
pull request of the turn before is merged (D16). T01 to T04 run on the laptop and start no
instance; T05 and T06 start both hosts. The peak is the turn's subagents at once, its dev lead
not counted.

| Turn | Stories | What | Peak |
|---|---|---|---|
| T01 | S01 to S05 | **The specs, the template and the host's files.** operator.md; keeper.md and state.md; driver.md and lease-api.md; the template's alarm with its change sets read live, and README; `box/system`'s idle check, `idle.conf` and install, with a test of the idle check | 16 |
| T02 | S01 to S04 | **The foundations, as libraries.** `agentspace-state` and `agentspace-hosts`; `agentspace-connections` (new); `agentspace-box`'s calls for the guard; `agentspace-push` and `agentspace-ssh-proxy` for #0167 | 10 |
| T03 | S01 to S05 | **The programs.** `agentspace-guard` (new); the operator's `guard`, `status -All` and `grow`; the keeper's start of the guard; the EC2 driver's release; `sync`'s patch wait | 13 |
| T04 | S01 to S04 | **Conformance.** The operator's cases; the lease CLI's; the keeper's; the whole suite, the crates and the idle check's test against T03's build, with conformance.md | 10 |
| T05 | S01 | **The install and the host-side live checks:** the alarm deployed, `sync` on both hosts, #0163, #0166, and the laptop away | 3 |
| T06 | S01, S02 | **The lifecycle, live, one story per host:** release, expiry, a quiet held lease, the next lease; on agentspace's host also an unexplained host and #0064 with Terry's desktop-app session | 4 |

**Pins as code, committed by the architect before T03**, as D55's were: the crate
`agentspace-guard`, with its public types and a `run` that returns `not built yet`, pinned on
E0.08-T03-S01's card, so the operator story can call it while it is built.

**Carried in, with `references`:** #0163, #0164, #0166 and #0167 (D61); #0064 (D59); #0043 (D58),
OBE once T06 is merged.

**Why this shape:**
- **The same order as v0.07's, for the same reasons** (D55): specs before code, libraries before
  programs, the whole suite before any instance starts.
- **`box/system` and the template are built in T01**, as v0.07's template and bootstrap were: they
  are shell and CloudFormation, specified by D57, D58 and D61's pins, and the operator embeds
  `box/system`, so T03's builds carry them.
- **The live checks are two turns, not one.** T05's laptop-away check stops the keeper, which
  would stop the guard for any check running beside it, so it runs before T06's checks, whose
  two stories run at once on different hosts.
- **Instance hours:** about 1.75 in T05 and 3.75 in T06, about 5.5 of the 6 Terry approved (D62).
  A turn that would pass the 6 asks him first.

## v0.09: size classes

**D64 to D70 settle v0.09's (#0049) design calls before its stories are laid out**, as
[handoff-v0.08.md](handoff-v0.08.md#the-scope-ahead-v009) asks. Each is the architect's,
2026-11-23, unless it says otherwise. They bind the stories, which carry each one into the spec
that owns the fact in the same pull request that builds it (D34). v0.09 MUST NOT be broken into
stories until Terry says so (AGENTS.md, "The board"). Three calls are his, and are put to him the
same day: Q11 to Q13. **Terry said yes to all three the same day** ("Yes, all three"): the four
sizes at their prices, D70's 4 instance hours, the transcript fetch, and his per-agent rule kept
through v0.09.

**What none of them changes:** contract v0. Supporting a size that v0 answered `unsatisfiable` is
not a new version (lease-api.md, Versioning), and `no_capacity` is already one of its reasons. No
schema, field or code is added, and nothing in a lease names an instance type (D1).

**Not carried:** #0195, a killed client's Session Manager session holding the idle check off. It is
about the horizon power-off, not about a host's size, and one of its fixes is Terry's account
setting; it waits for a release of its own. #0109 and #0082 wait for the next measured turn, which
v0.09 does not run (D64).

### D64. v0.06-T01's whole-turn record meets #0049's re-measurement for the host; the per-agent split is owed to v0.10

**Decided, architect, 2026-11-23.** It settles whether v0.09 measures a turn again before it sets
a size (D33; #0049's entry requirement, Terry, 2026-11-18).
- **The requirement is met for what v0.09 sets, and v0.09 runs no measured turn.**
  [runs/e0.06-t02-s08.md](runs/e0.06-t02-s08.md) is the record of v0.06-T01, which is the turn
  Terry named on 2026-11-19 in place of a v0.05 turn (D33). It meets every part of the
  requirement but one:
  - **A turn that compiles:** seven Rust stories, each building and testing its own crate on the
    box.
  - **Two or more stories in parallel:** seven, with the dev lead in all seven worktrees by its
    seventh minute.
  - **v0.03's tools, rerun:** `agentspace-sample` at 2 seconds and `agentspace-footprint` over its
    record.
  - **The whole turn, with no gap:** 3,148 consecutive samples from 3 minutes before the dev lead's
    session to 30 seconds after the last merge, ending in the sampler's own end line. v0.05-T01's
    covered 7 of 31 minutes (#0109).
  - **Not cut off by the box:** the host peaked at 4.10 of 16 cores and 3.81 of 61.61 GiB, where
    v0.05-T01's 3.83 cores was 96% of its box.
  - **Missing: the per-agent division** (D33), which needs the turn's transcripts, and with it the
    measured count of agents at once.
- **v0.09 sets size classes, and they need the host's load, not a per-agent figure.** A class is a
  CPU and memory pair (D65), and the record says what a whole compiling turn of 15 planned agents
  asked of a host. Multiplying a plan's peak concurrency by a per-agent footprint is how v0.10
  (#0050) picks a size (D27), and v0.09 picks one by Terry's rule instead (D69). **So the
  per-agent split is owed before v0.10 sets its mapping, not before v0.09.**
- **The split can be had without a new turn.** The dev lead was a desktop-app session on the box
  (`v0.06-T01 dev lead (on the box, measured)`, remote, created at 2:44:31pm Pacific on
  2026-11-19, the second before the record first sees its session). Its transcript and its
  subagents' are therefore on the box's disk, under `~/.claude/projects/-home-ubuntu-agentspace/`,
  unless Claude Code's transcript clean-up has removed them, which by its default keeps 30 days,
  so to about 2026-12-19. Fetching them and running `agentspace-agents` over the committed record
  (footprint.md, "Measure a new project", steps 3 to 5) gives D33's figures. **That fetch starts the
  box, so it needs Terry's yes for its instance hours (Q12).** If he says no, or they are gone,
  v0.10 measures a turn of its own, and #0109 is met first.
- **The split was had the same day** (Terry's yes, Q12): the transcripts were fetched with the
  box running about two minutes, and `agentspace-agents` joined them to the record (the run
  record's "Added 2026-11-23"). The measured subagent peak is 14, so 15 working agents, D27's count
  from the plans exactly. **The turn's CPU peak, 4.02 cores, was the dev lead alone running a
  `cargo clippy -j 4`**, so a per-agent peak is a build's parallelism and MUST NOT be multiplied by
  the agents at once; the per-agent p95 is 0.10 cores and 12.50 MiB. v0.10 starts from these, and
  needs no measured turn of its own for agentspace.
- **What the record cannot stand for:** one project, agentspace, whose crates are small; another
  project's builds MAY load a host differently. v0.10's plan sizing is per project (D27), and
  footprint.md's "Measure a new project" is how a project measures its own.
- **#0082's tripwire did not trip** on the record (9.6% against its 10% line, on v0.04-T01's
  baseline), so #0082 is not pulled forward. **#0109 is not needed by v0.09**, since no sampler runs
  in it; it goes before the next measured turn. This changes D61's "Not carried" line.

### D65. Four sizes, `s` to `xl`, on the `m9g` ladder; `m` stays the default and today's host

**Decided, architect, 2026-11-23**, on the footprint (D64) and Terry's M class (D39). The price of
each is Terry's to accept (Q11).
- **A size is a floor of vCPUs and memory**, stated in lease-api.md in those words alone, never
  as an instance type (D1). **The EC2 driver supports these four for `linux/arm64`**, the one
  platform v0 supports (D13), and maps each to one instance type, which driver.md's EC2 driver
  section owns:

  | Size | vCPUs | Memory | EC2 driver's type | On-demand, per hour |
  |---|---|---|---|---|
  | `s` | 2 | 8 GiB | `m9g.large` | $0.0978 |
  | `m` | 4 | 16 GiB | `m9g.xlarge` | $0.1957 |
  | `l` | 8 | 32 GiB | `m9g.2xlarge` | $0.3914 |
  | `xl` | 16 | 64 GiB | `m9g.4xlarge` | $0.7827 |

  The vCPUs, memory and offering in the stacks' region were read with `ec2 describe-instance-types`
  and `describe-instance-type-offerings`, and the prices from AWS's price list (Linux, shared
  tenancy, on demand), on 2026-11-23. The root volume is unchanged by size, and so is its cost.
- **`m` stays the default, and stays `m9g.xlarge`**, the type both hosts have today, so every lease
  made as before v0.09 asks for the host it already has.
- **Any other well-formed size stays `unsatisfiable` with `unsupported_size`**, its message naming
  the four (`v0 supports sizes s, m, l and xl`). The reasons' rules are unchanged (D5).
- **Why these four:** v0.04-T01, a spec-writing turn of 8 agents, peaked at 0.51 cores and 1.09 GiB,
  inside `s`. v0.06-T01, a compiling turn of 15 planned agents, peaked at 4.10 cores and 3.81 GiB:
  over `m`'s 4 cores in 3 of its 3,147 intervals, inside `l` with about twice its CPU to spare, and
  inside `xl` by Terry's per-agent rule (D69). Each step doubles both, as the `m9g` family does, at
  M class's 4 GiB per vCPU (D39). A size above `xl` is not supported until a measured turn needs
  one, and a GPU size stays on the roadmap's later list.

### D66. A host is resized only while no ready lease holds it; a lease its host already meets is placed at once

**Decided, architect, 2026-11-23.** It decides what #0049's done-when leaves open: a lease asking
for a different size while the host runs.
- **A host meets a lease when its size is at least the size asked for**, in both vCPUs and memory.
  A lease placed on a larger host is met, not swapped (D5): D5 forbids handing back less than was
  asked, and the lease's `size` stays the size asked for, so nothing in it shows the difference
  (D1).
- **Place decides by the project's live `ready` leases** (D56's words), read from the lease state
  file as the guard reads them, with no AWS call (D48), and by the host's size as the host registry
  records it (D67):

  | The project's host | Place answers |
  |---|---|
  | `ready`, at exactly the size asked for | `ready`, as today |
  | `ready`, larger than the size asked for, and another live `ready` lease of the project exists | `ready`, on the larger host |
  | `ready`, at any other size, and no other live `ready` lease of the project exists | `pending`, and a resizing run is started (D68) |
  | `ready`, smaller than the size asked for, and another live `ready` lease of the project exists | `unsatisfiable`, with one reason, `no_capacity` |
  | `creating` or `failed`, or no record | As D48 and D54 say; the provisioning run makes the host at the size of the largest `pending` lease (D68) |

- **A larger host is resized down when nothing holds it** (the third row). A host left at `xl` by
  one turn would otherwise cost four times `m`'s rate for every lease after it, and the cost is a
  few minutes `pending` for the lease that finds it.
- **The `no_capacity` message names the project, the size asked for and what the caller can do**,
  never the backend, and SHOULD read:
  `No capacity can be found for project '<project>' at size '<size>': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.`
  It answers at once and changes nothing. A later `create` is judged afresh, as lease-api.md
  already says for `no_capacity`.
- **Why refuse rather than wait or resize now:**
  - **Resizing a running host stops it** (D39, D40), which ends every session on it: another
    lease's agents would lose their work in the middle of a turn, with nothing in their lease to
    say why.
  - **Waiting** would leave a lease `pending` until every other lease of the project ends, which
    can be the 24-hour maximum TTL (D24), with nothing to tell the caller it waits on others.
  - **The other leases are the same project's**, so the caller, or the architect that runs the
    project's turns, can release them and ask again. The refusal says so at once.
- **A lease that is only `pending` does not hold a host's size**, since it has no session there; an
  expired or released lease holds nothing. A host in its grace after its last lease (D56) is
  resized like a stopped one.
- **Changed for v0.09-T01 (architect, 2026-11-23, on the dev lead's pins P2 and P3):**
  - **While the project has any `pending` lease, place answers every new lease of it `pending`**,
    whatever the table above says, and the run places it. Otherwise a lease placed `ready` on the
    old size while a resize run is due or running would be cut when that run stops the host. Only
    a `pending` lease a run would place counts: the EC2 driver's, with a size in D65's four (pin
    P20), so a hand-edited record cannot hold the project's leases `pending` for good. The same
    selection is all `resize_target` reads (pin P18).
  - **A `ready` record with no `instance_type` answers `pending` and starts a run, whatever other
    leases hold the host**, never `no_capacity`. The run records the type without resizing when a
    live `ready` lease holds the host (D68's change below), and then places or refuses the lease by
    the type it found. So no lease is refused across the install only because its host's type was
    not yet recorded.
  - **The record a missing `hosts.json` implies, the box's (D45), has `instance_type`
    `m9g.xlarge`**, D65's `m`, which is the template's default and the box's type today. A laptop
    with no registry places a default lease as before v0.09; the box's first deploy or run records
    its real type. **The type is implied only on a read of a missing file, never written from one**
    (pin P31): the seed record a write puts on disk has no `instance_type`, like any record a
    program before v0.09 wrote, so once another project's first lease has written the registry,
    the box's next lease answers `pending` once and costs one run. Writing the type into the seed
    would change seed bytes asserted in crates that other stories own.

### D67. The stack holds a host's instance type, the host registry records it, and the size-to-type map is the EC2 driver's

**Decided, architect, 2026-11-23.** It settles where a host's size lives.
- **The stack's `InstanceType` parameter is the instance's type, and it changes only through the
  stack** (D39, D40), by `deploy -Host <project> -InstanceType <type>`, as every host but the box
  changes today (operator.md, deploy).
- **The host registry records each host's type, as `instance_type`**, written by every run or
  `deploy` that sets it, from the stack's parameter as `describe-stacks` reads it back after the
  deploy succeeds. Place reads it there, with no AWS call (D48). The registry still never records
  whether a host runs (D45). state.md owns the member and its schema.
- **A record with no `instance_type` meets no size.** Both hosts' records predate v0.09, so each
  project's first lease after the install with no other live `ready` lease answers `pending`, and its
  run sets the type and records it. It costs each host one run, once, and no file of Terry's is
  edited for it.
- **The map from size to type is the EC2 driver's alone** (D65's table), in driver.md. lease-api.md
  names sizes by vCPUs and memory, and the operator takes an instance type and knows no size.
- **The box is sized like every other host.** `deploy -Host swimcoach -InstanceType <type>` is
  allowed, and a plain `deploy` of the box passes `InstanceType` at its previous value.
  **`stack-parameters.json`'s `InstanceType` is no longer read**, so the box's next plain `deploy`
  cannot put back a size a lease set; the member is left in Terry's file, untouched, and README and
  operator.md say it is ignored. This replaces operator.md's P13 rule (Q31 there) that the box is
  sized through that file.
- **A person resizing a host by hand MAY still use `deploy -Host <project> -InstanceType <type>`**,
  under a lease as D56 requires, and the deploy records the type, so the registry and the stack
  agree after either path.
- **Changed for v0.09-T01 (architect, 2026-11-23, on the dev lead's pin P11):** a deploy that passes
  `InstanceType` removes the record's `instance_type` under `hosts.lock` before `cloudformation
  deploy` runs, and writes the type it reads back after success. A deploy whose client is killed
  goes on running on AWS's side, so keeping the old type could leave one larger than the host, and
  a lease placed `ready` on a host too small for it. A failed or killed deploy, or a failed read,
  leaves no type, which costs one run. A program before v0.09 refuses a `hosts.json` holding the
  member (pin P15), so a return to v0.08's programs needs it removed by hand.
- **Changed for v0.09-T01 (architect, 2026-11-23, on the dev lead's pin P34):** every `deploy` that
  is not a run's own deploy step, the box's included, takes its host's `provision.lock` without
  waiting and holds it for its life, and refuses before any AWS call while a run holds it. A
  person's deploy whose read-back landed during a run's AWS call would write back a type that the
  run's deploy step had removed (D68's change on pin P26), and a `create` could then be placed
  `ready` on the old size just before the resize stopped the host.

### D68. A resize is the provisioning run, given the instance type; the guard and the idle check meet it as they meet a provisioning run

**Decided, architect, 2026-11-23.** It settles how a resize runs, and how the guard (D56) and the
idle check (D57) meet a stop and start that no lease's end explains.
- **The resizing run is D48's provisioning run**, `agentspace-operator provision -Host <project>`,
  started detached by place and by `get` under D48's 5-minute rule, **given `-InstanceType <type>`
  for its deploy step**, where today provision never passes one. Its type is the size of the
  project's largest `pending` lease, read when the run reaches its deploy step, through D65's map.
  It then places every `pending` lease the host now meets (D48's `place_pending`).
- **A `pending` lease the resized host does not meet**, because a larger one arrived after the run
  read the sizes, is placed by the next run when no live `ready` lease holds the host, and is
  answered `unsatisfiable` with D66's `no_capacity` when one does. lease-api.md's transition from
  `pending` to `unsatisfiable` already exists.
- **A run never takes a `ready` host out of `ready`** (D48): a resize keeps the record `ready`, and a
  failed deploy leaves the type it had, logged in `provision.log`, with the leases `pending` for the
  next run.
- **The guard MUST NOT stop a host while its run holds `provision.lock`** (D56), which covers a
  resize. Outside the lock, the `pending` lease explains the host: D56's horizon for a project with
  only `pending` leases is the reading's time, so neither the guard nor the horizon power-off stops
  a host waiting on its resize.
- **The stop and start a resize makes is the stack's, not the guard's.** A boot clears
  `/run/agentspace/lease-horizon` (D57), and the next guard run sends it again; the idle check keeps
  D11's 60-minute rule until then. A host that the run leaves running and that no lease ends up
  holding is stopped by the guard a grace later, as any unexplained host is.
- **Whether a resize on a `ready` host runs provision's later steps** (start, `sync`, `bootstrap`),
  each safe to repeat (D48), or only its deploy and start, is the spec turn's to rule after a probe
  of their times on a `ready` host.
- **Changed for v0.09-T01 (architect, 2026-11-23, on the dev lead's pins P1 and P2):**
  - **The run's deploy step resizes only when no live `ready` lease holds the host at that
    moment**, read from the lease state file then. When one does, it passes no `InstanceType`, so
    the stack's change set holds no resize and the host is not stopped, and it records the type
    it reads back.
  - **`place_pending` answers the refusal**: at the run's end, under the lease state file's lock, a
    `pending` lease the host does not meet becomes `unsatisfiable` with D66's `no_capacity` when a
    live `ready` lease holds the host, and stays `pending` for the next run when none does.
    driver.md's rule that `place_pending` never answers `unsatisfiable` gains this one exception.
  - **Changed again for v0.09-T01 (architect, 2026-11-23, on the dev lead's pin P26):** every run's
    deploy step, holding its `provision.lock`, takes the lease state lock and then `hosts.lock`
    (driver.md's lock order), removes the record's `instance_type`, releases `hosts.lock`, reads
    the lease state file under the lease state lock still held, decides its type, and releases
    that lock before any AWS call. A `create` is then wholly before the step, and its `ready`
    lease stops the resize, or wholly after it, and finds no type and answers `pending` (D66's
    change). A lease released and another placed `ready` at the old type between a lockless read
    and the type's removal would otherwise be cut by the resize. A failed run leaves no type.
- **Changed when v0.09 was laid out (architect, 2026-11-23, D71):** `provision`'s command line is
  unchanged, and the run finds its type itself at its deploy step, from the lease state file
  through `resize_target`; and a resize runs provision's steps entire, with no probe first.

### D69. D39 ends with v0.09: the architect picks a turn's size by Terry's per-agent rule, and asks for it through the lease

**Decided, architect, 2026-11-23**, from D39's own status. Q13 asks Terry whether his rule stays.
- **From v0.09's install on, no host is sized by hand for a turn.** The architect gives the turn's
  lease `--size`, and the lease resizes the host (D66, D68). D39 becomes Replaced by D65 to D68
  then, and AGENTS.md's "Sizing the box before it runs agents" is rewritten in the same piece of
  work as that install.
- **The size is picked by Terry's rule from D39, unchanged:** the smallest size whose vCPUs are at
  least the turn's agents at once, counted as D27 counts them, which gives each agent a vCPU and
  4 GiB. So up to 2 agents is `s`, 4 `m`, 8 `l` and 16 `xl`.
- **A turn of more than 16 agents at once on a host has no size**, and its plan is split or brought
  to Terry before it starts. Every turn run on a host so far has fit: v0.06-T01's 15 was the most.
- **The measured load is well under the rule.** v0.06-T01's 15 planned agents peaked at 4.10
  cores, a quarter of the 16 vCPUs the rule gave them, and fit `l`. **Loosening the rule is Terry's
  call (Q13)**, since it is his order and it trades cost against headroom; until he says otherwise
  it stands. v0.10 replaces the hand pick with D27's product of peak concurrency and footprint.

### D70. v0.09's done-when is shown by live checks on agentspace's host, with Terry's yes for their instance hours

**Decided, architect, 2026-11-23** (D19, as D53 and D62). Terry's yes for the hours is Q11.
- **No stand-in can show a host's type change, so the stories' done-whens name these live checks,
  on agentspace's host:**
  - **Bigger:** with the host stopped and no live lease, `create --size l` answers `pending`, becomes
    `ready`, and `nproc` over its alias prints 8. The lease document names only the size (D1).
  - **Met at once:** with that lease live, `create --size m` answers `ready`, on the same host.
  - **Refused:** with that lease live, `create --size xl` answers `unsatisfiable` with `no_capacity`
    and D66's message, and the host's type and state are unchanged.
  - **Smaller:** once every lease is released, `create` with the default size answers `pending`,
    and the host comes back as `m`, four vCPUs.
  - **Unsupported:** `create --size xxl` answers `unsatisfiable` with `unsupported_size`, makes no
    AWS call and starts no run.
  - **The first lease after the install:** the host's record gains `instance_type` by its run
    (D67).
  - **The guard:** `guard.log` and `status -All` show no stop of the host during a resize, and the
    host is `stopped` within D56's bound after the last release.
- **The box is not resized live.** Its leases go through the same code; its first lease after the
  install records its type (D67) at `m`, which changes nothing on it, and that is shown by its
  registry record and `status -Host swimcoach`.
- **The hours asked for:** up to 4 instance hours at `l` or smaller, at most about $1.57 at `l`'s
  rate, most of them graces waited out. A live turn that would pass them asks Terry again first.
  Every host is confirmed `stopped` at the close.
- **conformance.md's coverage table is read for every "None" these change** (architect.md,
  Breaking an epic into stories, step 5), and each gets a case or one of these checks.

### D71. v0.09 is twelve stories in five turns: specs, foundations, programs, conformance, live

**Decided, architect, 2026-11-23, when Terry had v0.09 (#0049) broken into stories:** "Lay out
v0.09", with "Make sure to do a staffing plan and report max subagents per turn to me". It lays
v0.09 out as D63 laid out v0.08, on the designs of D64 to D70, and the stories' cards carry the
detail, each with its staffing plan (D31, D63: as many subagents as can be used effectively).

**Two changes to D68, made here:**
- **`provision`'s command line is unchanged; the run finds its own instance type.** At its deploy
  step it reads the lease state file and passes `-InstanceType`'s value to the stack as
  `resize_target` gives it (the pins below), or none when it gives none. The driver starts the run
  as it does today, with no new argument, so a run started by `get` and one started by `create`
  agree.
- **A resize runs provision's steps entire**, as D48's run on a `ready` host already does, each
  safe to repeat. The faster path D68 left to a probe is not designed until a live check shows that
  the time matters; D70's checks record it.

**The pinned names.** Every story uses these, and the specs written in T01 own their exact forms
(lease-api.md for sizes and messages, driver.md for the EC2 driver's map and placing, state.md for
the registry, operator.md for `deploy`, `provision` and the help texts):

| Name | Pinned as |
|---|---|
| The sizes | `s`, `m`, `l`, `xl`, smallest first; the EC2 driver's `pub const SIZES: [&str; 4]` in `agentspace-driver-ec2` |
| The map | `pub fn instance_type_for(size: &str) -> Option<&'static str>`, by D65's table; `None` for any other size |
| Meeting a size | `pub fn meets(instance_type: &str, size: &str) -> bool`: true when the type is in the map at or after the size's place in `SIZES`. A type the map does not hold meets no size |
| The resize target | `pub fn resize_target(leases: &[agentspace_state::Record], project: &str) -> Option<&'static str>`: the type of the largest size among the project's `pending` records whose size is in `SIZES`, or `None` |
| The registry's type | `hosts.json`'s record member `instance_type`, a string, optional; `agentspace_hosts::Host.instance_type: Option<String>` |
| Who writes it | Every `deploy` that names or implies a host, `provision`'s deploy step included, after `cloudformation deploy` succeeds, from `describe-stacks`' `InstanceType` parameter, under `hosts.lock` |
| The box's sizing | `deploy -InstanceType <type>` is allowed for every host, the box (`-Host swimcoach`, or no `-Host`) included; `stack-parameters.json`'s `InstanceType` is not passed and not read |
| Messages | `Size '<size>' is not supported; v0 supports sizes s, m, l and xl.`, and D66's `no_capacity` message, both byte for byte in lease-api.md and driver.md |
| The unsupported size in conformance | `xxl`, and `XXL` where a case needs upper case, in place of every `l` and `xl` that a case used as a size no backend has |
| Branches | `v0.09/e0.09-tnn-smm` (D29) |

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when every
pull request of the turn before is merged (D16). T01 to T04 run on the laptop and start no
instance; T05 starts agentspace's host. Every subagent runs on the laptop, so no host is sized for
a turn (D69 applies to none of them). The peak is the turn's subagents at once, its dev lead not
counted.

| Turn | Stories | What | Peak | Budget |
|---|---|---|---|---|
| T01 | S01 to S03 | **The specs, and the conformance sweep.** lease-api.md and driver.md; state.md, operator.md, README and the registry's schema; every conformance case's unsupported size moved to `xxl`, passing against the installed programs | 8 | 3 h |
| T02 | S01 to S03 | **The foundations.** `agentspace-hosts`' `instance_type`; `agentspace-driver-ec2`'s sizes, map, `meets`, `resize_target` and reasons; the operator's `-InstanceType` and both programs' help texts, with the conformance help copies | 7 | 2.5 h |
| T03 | S01, S02 | **The programs.** The EC2 driver's place and `place_pending` by D66 and D68; `agentspace-sync`'s deploy and provision: the target, recording the type, and the box's sizing | 6 | 3 h |
| T04 | S01 to S03 | **Conformance.** The lease CLI's cases; the operator's cases; the whole suite, the crates and the box tests against `main`'s build, with conformance.md | 7 | 3 h |
| T05 | S01 | **The install and the live checks** on agentspace's host, D70's list | 2 | 3 h |

**The release's budget is 14.5 hours**, the sum of its turns'. **Its instance hours are T05's
alone, up to the 4 Terry said yes to (Q11).**

**Changed at T02's close (architect, 2026-11-23, on Terry's "Whatever you recommend is fine"):**
T03 gains a third story, #0210, `E0.09-T03-S03`, which carries defect #0209: the lease CLI's
isolation guard saw its moved home created once under load on `main` at 7f534f8, hidden since T01
behind the guard's by-design failure. The guard is what proves no lease CLI test reaches the real
home, and #0203 changes the placing code those tests drive, so it MUST be sound before T04's whole
suite. The story makes the guard report what it finds, finds the cause and fixes it; a fix in
#0203's or #0204's files is routed to that story. T03's peak becomes 8 and its budget 3.5 hours,
and the release's budget 15 hours (architect.md, Running a turn, step 11).

**Pinned as code before T03 (architect, 2026-11-23, PR #139):** `place_pending`'s result,
`PendingPlaced`, carries `unplaced: Vec<Unplaced>`, one list in the order the call tried the leases,
`Unplaced` being `Failed`, `Refused` or `Left`, and the provisioning run's `log_placed` logs pin
P37's three lines from it. So #0203, which produces `Refused` and `Left`, and #0204, whose run logs
them, share no file and wait on neither.

**T03's cap extended from 3.5 to 4.5 hours on Terry's word, 2026-11-23 ("Extend it")**, and the
release's from 15 to 16, since #0204's branch runs the whole operator conformance suite twice
(architect.md, Milestones on Terry's phone).

**Why this shape:**
- **The same order as v0.07's and v0.08's** (D55, D63): specs before code, libraries before
  programs, the whole suite before any instance starts.
- **The conformance sweep goes first, in T01.** About a dozen lease CLI cases use `l` or `xl` as a
  size no backend has, to get an `unsatisfiable` lease with no CA and no host. v0.09 makes both
  supported, so every one of them would fail on T03's build. Moved to `xxl` against today's
  programs, they pass before and after, and no T03 story inherits a red suite.
- **T02's libraries are pinned by the table above**, so its three stories need nothing from each
  other, and T03's two need only T02's merged code.
- **One live turn, on one host.** D70's checks are sequential on agentspace's host, and the box is
  not resized live.

## Before v1.0: the open defects and hardening

### D72. The open defect and hardening cards land before v1.0, folded into the epics that carry them

**Decided, Terry, 2026-11-23**, on the architect's draft: "Apply it", then "archive cards that are
captured in epic cards". Until then, nine Backlog cards had only conditional homes ("a hardening
pass", "the next release that touches `box/`", "before the next measured turn"), no release held
them, and the roadmap named only #0109 of them, against AGENTS.md's rule that the Backlog matches
the roadmap.
- **Each is folded whole into its epic's description and archived**, as v0.08's epic folded #0006.
  The epic's text is the card's home from then; an archived card stays readable in the board's
  archive, and the story that meets it cites its number.

  | Card | Epic | Where in it |
  |---|---|---|
  | #0189, #0191: workspace tests that fail or hang under load | v0.10 (#0050) | One hardening story in its first turn, since every build turn pays for them |
  | #0196: a proxy that outlived its lease's release | v0.10 (#0050) | With v0.10's driver work |
  | #0195: a killed client's Session Manager session holds the idle check off | v0.10 (#0050) | Decided in v0.10's design prep; one option, a shorter Session Manager idle timeout, is Terry's account setting. A fix in the idle check's code is built in v0.12 (#0051) |
  | #0192, #0193: the idle check's and `install.sh`'s missing box tests | v0.12 (#0051) | Its shared first turn, which extends `box/system` for a second platform |
  | #0190: the keeper conformance helpers read every process | v1.0 (#0053) | A first turn of hardening before the real project starts |
  | #0082, #0109: the sampler misses orphaned work and dies when its disk fills | v1.0 (#0053) | The same turn: the real project measures its own turn to size its plan (D27), so the sampler is made sound first |
- **Not folded:** #0027 is OBE, met by v0.06's Rust operator, as its own text says; #0194 is met by
  the architect's two-line fix to state.md the same day. Both wait in Backlog for Terry to move,
  since Bot cannot move a card out of it.
- **The ten cards after 1.0 stay in Backlog**, as roadmap.md's "After 1.0" lists them.
- **Changed the same day (Terry: "Yes, both"):** #0137 is folded into v0.10 (#0050) too, and
  archived. Its one unmet part is `agentspace-push`'s source-scan test against `set_var` and
  `remove_var` in its tests; the rest is met on `main`. It rides with the hardening story that holds
  #0189 and #0191. #0138, met by E0.07-T04-S03 (PR #105), went to Ready For Review on his word.

## v0.10: plan-sized leases and contract v1

**D73 to D80 settle v0.10's (#0050) design calls before its stories are laid out**, as
[handoff-v0.09.md](handoff-v0.09.md#the-scope-ahead-v010) asks. Each is the architect's,
2026-11-24, unless it says otherwise. They bind the stories, which carry each one into the spec
that owns the fact in the same pull request that builds it (D34). v0.10 MUST NOT be broken into
stories until Terry says so (AGENTS.md, "The board"). Three calls are his, and are put to him the
same day: Q14 to Q16.

**The order of a plan lease, end to end:** `create --plan <file>` reads the plan (D74), counts its
busiest turn's agents at once, multiplies by the per-agent footprint (D73), and picks the smallest
size that holds the product, or answers `plan_too_large` (D75). From there the lease goes to the
driver exactly as a `--size` lease does, and prints what it was sized for (D75), under contract v1
(D76).

### D73. A plan is sized at half a vCPU and 2 GiB for each agent working at once

**Decided, architect, 2026-11-24; adopted in place of Terry's per-agent rule by Terry the same
day (Q14: "Yes, half a vCPU").** It takes effect with v0.10's install, which builds the product
that applies it; until then, D69's rule still picks a turn's size by hand, as AGENTS.md says.
- **The figure multiplied is the host's measured peak divided by the agents working at that peak,
  doubled.** v0.06-T01's host peaked at 4.10 cores and 3.81 GiB with 15 agents working (D64;
  [footprint.md](footprint.md#the-third-measured-turn-v006-t01-a-whole-turn-that-compiles)), so
  0.27 cores and 0.25 GiB an agent. Twice that is 0.55 cores, taken as half a vCPU. Memory is
  2 GiB an agent, M class's 4 GiB a vCPU (D39), so on D65's ladder it never binds before CPU does;
  it is eight times the measured share.
- **It is not the per-agent peak**, 4.02 cores, which is the dev lead alone running one `cargo
  clippy -j 4` (D64): 15 times it is 60 cores, against 4.10 measured. **It is not the per-agent
  p95**, 0.10 cores, which is spread over the turn's quiet half and hides builds that coincide:
  15 times it is 1.5 cores, under what the host measured. footprint.md requires v0.10 to say which
  figure it multiplies, and this is the answer.
- **What it gives, against Terry's rule:** half the vCPUs for the same agents, so one size smaller
  at every count, and twice the agents before no size holds a plan:

  | Agents at once | Terry's rule (D69) | D73 |
  |---|---|---|
  | 1 to 2 | `s` | `s` |
  | 3 to 4 | `m` | `s` |
  | 5 to 8 | `l` | `m` |
  | 9 to 16 | `xl` | `l` |
  | 17 to 32 | No size | `xl` |
  | More than 32 | No size | No size |

  v0.06-T01's 15 agents get `l`, 8 vCPUs, which is 1.95 times its measured CPU peak; Terry's rule
  gives `xl`, 3.9 times. At D65's prices that is $0.39 an hour against $0.78.
- **The headroom is the risk taken.** One project's compiling turn was measured, agentspace's, whose
  crates are small (D64). A project with heavier builds fills a host sized this way sooner, and
  twice the measured peak is the whole margin. A project that measures its own turn
  ([footprint.md, Measure a new project](footprint.md#measure-a-new-project)) gets its own figure.
- **One figure for every project in v0.10.** D27 asks for the project's own footprint, and
  agentspace is the only project measured. v1.0's first turn has the real project measure its own
  (D72), and a footprint per project is designed then. v0.10 MUST keep the figure in one named
  place, outside the contract (D76), so that making it per project changes no output.
- **Model and effort change nothing** (D27): they are recorded with the lease (D74) and read by no
  sizing.
- **On Terry's yes, AGENTS.md's "Sizing a host before it runs agents" is rewritten with v0.10's
  install**, as D69 rewrote it with v0.09's: a turn's lease asks with `--plan` (D74), and the
  architect's count by hand ends.
- **Revisited at v1.0 (Terry, 2026-11-26, Q19, taking the architect's recommendation):** the 2 GiB
  an agent was set to M class's ratio, not from need, and C class at 1 GiB an agent would cost
  about 11% less on Linux. It is not taken in v0.12, since it halves every size's memory floor and
  so makes a contract version. v1.0's first turn, where the real project measures its own footprint
  (D72), decides it with the footprint per project, in one contract change.

### D74. The plan document: turns, stories and subagents, with each story's peak counted from its starts

**Decided, architect, 2026-11-24**, from D14's execution plan, D31's staffing plan and the story
cards v0.09 was laid out on.
- **Its shape:** a JSON object whose `turns` is an array of turns in order. A turn has a `name` and
  `stories`; a story a `name` and `subagents`; a subagent a `name`, a `model`, an `effort`, and
  MAY have `after`, the names of the same story's subagents it starts after. The plan MAY have a
  top-level `name`, such as its epic's. #0203's staffing plan, as one:

  ```json
  {"name":"v0.09","turns":[{"name":"T03","stories":[{"name":"E0.09-T03-S01","subagents":[
    {"name":"implementer","model":"Opus","effort":"high"},
    {"name":"test author","model":"Sonnet","effort":"high"},
    {"name":"runner","model":"Sonnet","effort":"medium"},
    {"name":"reviewer","model":"Opus","effort":"high","after":["implementer","test author","runner"]}]}]}]}
  ```

- **A story's peak is counted, never stated:** the largest set of its subagents in which none starts
  after another, directly or through others. That is the most that can run at once whatever each
  takes, the width of the `after` graph (by Dilworth's theorem, a matching on its transitive
  closure). The peak a card states (D31) is not read, since it can disagree with the starts, and the
  starts are what the dev lead launches from. The plan above counts 3, which is #0203's stated peak.
- **A turn's agents at once are the sum of its stories' peaks, plus 1 for its dev lead** (D27).
  **The plan's are its busiest turn's**, the first such turn on a tie.
- **A lease is sized for the whole plan it is given.** A caller that wants one turn's size, as the
  architect does for a turn's lease, passes a plan holding that turn alone. No flag picks a turn:
  v0.11 reads the plan from an epic (#0052), and its caller can cut one turn out as easily.
- **Model and effort are recorded, not judged.** Each is a non-empty string the schema bounds in
  length and characters, never a list of names, so a new model or effort needs no release. They
  are kept with the lease's record, which state.md places, for D27's later use in the TTL, and are
  never printed.
- **A plan that is not well formed is refused** with `invalid_value` for `plan`, and its message
  says what is wrong: a file that cannot be read or is not JSON, a document its schema refuses, a
  cycle in `after`, an `after` naming no subagent of the story, two turns of one name, two stories
  of one turn of one name, two subagents of one story of one name, or an empty list of turns,
  stories or subagents.
- **The spec turn sets the bounds:** the most turns, stories and subagents, and the file's largest
  size. They MUST hold every plan agentspace has laid out; v0.06's, twenty-six stories in six
  turns, is the largest.
- **Changed for v0.11 (architect, 2026-11-25, D84 and D85):** "No flag picks a turn" is replaced.
  `--turn <name>` sizes a lease for that turn alone, with `--epic` and with `--plan <file>`, and
  without it a lease is for the busiest turn, as here. A turn MAY carry `budget_minutes`, from which
  a plan lease's TTL follows (D85).

### D75. `create --plan <file>` picks the size, prints `sized_for`, and answers `plan_too_large` for a plan no size holds

**Decided, architect, 2026-11-24**, for #0050's "In it".
- **`--plan <file>` reads a plan document from a file**, UTF-8 JSON (D74). Standard input is still
  never read (lease-api.md, The program). **`--plan` with `--size` is a `usage` error**, since the
  plan picks the size; `--platform`, `--profile` and `--ttl` apply as they do without it.
- **The size is the smallest of lease-api.md's sizes whose vCPUs and memory are both at least the
  plan's agents at once times D73's footprint.** The size table is the contract's, a floor of vCPUs
  and memory, the same for every platform (D65). The driver then judges that size exactly as it
  judges a `--size` one: `unsupported_size` for a platform that lacks it, and D66's placing. **So
  the driver boundary does not change:** driver.md gains nothing, and no driver sees a plan.
- **`sized_for`, a new member, is printed on every lease created with `--plan`, in every state:**
  `{"plan":"<name>","turn":"<name>","agents":<n>}`, the plan's `name` when it has one, its busiest
  turn's, and that turn's agents at once. A lease made without `--plan` has none, since a field
  that does not apply is left out (lease-api.md, Output). The lease's `size` is the size picked.
  `plan` is there now so that v0.11, whose plan is an epic, changes no output (D76).
- **A plan that no size holds is `unsatisfiable` with a new reason, `plan_too_large`**, listed after
  `unsupported_size` and before `no_capacity`. Its message names the turn, its agents and the most
  the largest size holds, and SHOULD read
  `Plan's busiest turn '<turn>' has <n> agents at once; the largest size, xl, holds <m>.`
  - **Such a lease has no `size`**, since no size applies, and keeps `sized_for`, which says why.
  - **It is never beside `no_capacity`**, which is for supported requests, **or `unsupported_size`**,
    which needs a size. `unsupported_platform` and `unsupported_profile` are listed beside it when
    they apply, as every reason that applies is (lease-api.md, Fields).
- **Why refuse rather than give `xl`:** a request that cannot be met is never quietly given less
  (D5). A plan whose busiest turn is split into turns that fit is met, which is what D69 already
  asks of a turn over 16 agents.
- **Changed when v0.10 was laid out (architect, 2026-11-24, D81):** a `plan_too_large` lease's `size`
  is `xl`, not absent, and `plan_too_large` is always the lease's only reason, since it is decided
  before any driver is asked.

### D76. Contract v1 adds to v0, and a lease made without a plan prints as it did in v0

**Decided, architect, 2026-11-24.** It settles the first change to any output (roadmap.md, "Two
version numbers, kept apart").
- **What makes it a new version** (lease-api.md, Versioning): `sized_for` is a new output member,
  `plan_too_large` a new reason code, `size` is absent from one kind of lease, and `plan` is a new
  `field` in error documents. Each could fail a v0 schema.
- **A v0 client sees nothing new while it makes no plan lease and reads none.** A command line with
  no `--plan` prints the same document as v0 did, and fails with the same errors. **v1's conformance
  MUST show it:** every document such a command prints validates against v0's schemas as well as
  v1's.
- **A v0 client that `get`s or `list`s a lease made with `--plan` can fail its v0 schema.** Today
  every caller is agentspace's own: the conformance suite, the architect's live kit, and Terry by
  hand. No other project's repository runs `agentspace lease` (swimcoach's checked, 2026-11-24), and
  the keeper and the guard read the lease state file, not this output. So no caller outside this
  repository has to move with v1.
- **How it is versioned:** lease-api.md becomes "contract v1", with a section listing v1's changes
  from v0; every schema's `$id` carries `v1`; and **v0's schemas and samples are kept unchanged under
  `schemas/v0/`**, for the check above. A new schema, `plan.input.schema.json`, is the plan
  document, and `lease-create.input.schema.json` gains `plan`, holding the same document, copied
  into its own `$defs` as every schema's shared parts are.
- **Output schemas stay strict.** A rule that clients ignore unknown members would let later
  additions keep the version, but no release before 1.0 plans another output: `sized_for.plan`
  already holds v0.11's epic, and new platforms are not a new version. It is not taken now.
- **The footprint is not in the contract.** lease-api.md says a plan is sized by agentspace's
  per-agent footprint, which MAY change without a new version, and gives D73's figure as today's,
  for information. A new figure changes which size a plan gets, never what a field means.
- **Changed when v0.10 was laid out (architect, 2026-11-24, D81):** no lease lacks `size`, so "`size`
  is absent from one kind of lease" is no longer among what makes v1.
- **Changed for v0.11 (architect, 2026-11-25, D87):** "no release before 1.0 plans another output"
  did not hold. v0.11's `--board`, `--epic` and `--turn` add three values to the error document's
  `field`, which makes contract v2; v1's schemas are kept under `schemas/v1/` as v0's are here, and
  no lease output changes.

### D77. A run is due at once after a run that succeeded; D48's 5-minute spacing is for retries

**Decided, architect, 2026-11-24.** It changes D48 and driver.md's "Starting a provisioning run",
step 2.
- **A run is due when no program holds the project's `provision.lock`, and the record's
  `last_attempt_at` is absent or at least 5 minutes old, or the run that started at
  `last_attempt_at` succeeded.**
- **The host registry records a run's success as `last_success_at`**, the time the run ended,
  written by the run under `hosts.lock` once it has placed the project's leases. A run is known to
  have succeeded when `last_success_at` is at or after `last_attempt_at`. state.md owns the member
  and its schema.
- **The 5 minutes still cover what they were for:** a failed run, a run that died, and the moment
  between a start and the run taking its lock (driver.md). In each, `last_success_at` is older than
  `last_attempt_at` or absent, so the next start waits as before.
- **Why:** in v0.09-T05 a lease that needed a resize down was created within 5 minutes of the last
  run's start, and no run began until a `get` after the 5 minutes, about 36 seconds later
  ([runs/e0.09-t05-s01.md](runs/e0.09-t05-s01.md)). With no caller polling, such a lease waits on
  nothing for up to 5 minutes. The spacing exists to keep a failing run from being retried in a
  loop (D48), and a run that succeeded is not a retry.
- **A program before v0.10 refuses a `hosts.json` holding the member**, by its schema, as one
  before v0.09 refuses `instance_type` (state.md, The instance type; pin P15). So v0.10's programs
  MUST be installed together, and a return to v0.09's needs the member removed by hand. The same
  holds for whatever D74's record of a plan adds to the lease state file.
- **Changed for v0.10-T01 (architect, 2026-11-24, on the dev lead's pins P22 and P24):**
  - **A run has succeeded only when its placing step returned without error and placed or refused
    every `pending` lease it found**, none failed and none left for a later run. A run whose
    placing failed for one lease still exits 0, and counting it as a success would make every
    `get` of that stranded lease start a run at once, the loop D48's spacing exists to prevent.
    Otherwise the run writes nothing and the 5 minutes hold.
  - **Every write that sets `last_attempt_at` removes `last_success_at` in the same write**, and a
    run has succeeded when `last_success_at` is present and at or after `last_attempt_at`. A `get`
    in a run's last second would otherwise start a second run that reads as succeeded before it
    takes its lock, since both times can fall in one second.

### D78. #0195: the idle check counts a Session Manager session only while it carries a live sshd connection or a shell; built in v0.12

**Decided, architect, 2026-11-24**, choosing among #0195's three fixes (its card text is in
#0050's description, D72). The one that is an account setting is Terry's, and he declined it the
same day (Q15: "No to both").
- **The idle check on a host counts a Session Manager session only while its worker holds an
  established connection to the host's sshd, or runs a shell of its own**, which is a person's
  Session Manager shell. A worker whose sshd end is gone, as sshd drops a dead client within about
  90 seconds (D59), is not counted. So D57's horizon power-off comes at most one check after the
  last sshd login ends, whatever ended its client.
- **Not the release or the keeper ending the sessions:** release would then call AWS for each
  Session Manager session its clients opened, which it does not do today, and would fail or lag on
  an expired sign-in; the keeper's killed holder would need the same; and a client killed any other
  way would still leave its session.
- **Not a shorter Session Manager idle timeout:** it is set for the whole account and region, so it
  would cut Terry's own sessions that are not agentspace's too, and it shortens the overrun rather
  than ending it. The architect does not recommend it (Q15).
- **It is built in v0.12 (#0051)**, as D72 placed a fix in the idle check's code: v0.12's shared
  first turn reworks `box/system` for a second platform, and #0192's missing idle-check tests are in
  that turn too. v0.10 builds none of it, and #0051's description carries this decision.
- **The cost until then is small:** the overrun happens only with the laptop away, since the
  guard's stop does not count sessions (#0195), and was about 0.35 instance hours the one time it
  was measured.

### D79. v0.10 carries its folded-in work in a hardening story first and with the driver work

**Decided, architect, 2026-11-24**, placing what D72 folded into #0050.
- **One hardening story in v0.10's first build turn**, or two if the 3-hour rule needs it (D14):
  #0189, #0191, #0137's last part, P51 to P53, and `Invoke-HostFile`'s holders. It goes first
  because every build turn after it pays for tests that fail or hang under load. #0191's waits are
  found before they are fixed, since a wait can be in the product (the detached start); a cause in
  a crate another story of the turn owns is routed to that story. The layout counts its 20-run
  loops against the laptop's three heavy runs (architect.md).
- **#0196 rides with D77's driver story**, which changes `agentspace-driver-ec2`, the crate whose
  `release` walks a lease's clients (its `walk.rs`).
- **#0195 is decided by D78** and built in v0.12.
- **The live kit's three mask gaps and its lost observer script** (handoff-v0.09.md, What is open)
  are the architect's, before D80's live check, and are not stories.
- **Changed when v0.10 was laid out (architect, 2026-11-24, D81):** the hardening is two stories in
  T02, #0189's timing tests in crates another T02 story owns go to that story, and #0196 is a story
  of its own in T03.

### D80. v0.10's done-when is shown by conformance and by a live check that starts no instance

**Decided, architect, 2026-11-24** (D19, as D53, D62 and D70). Whether to add a check on a real
host was Terry's, and he declined it the same day (Q16: "No to both").
- **Every part of #0050's done-when is the lease CLI's**, decided before any driver places: the size
  picked, `sized_for`, and `plan_too_large` (D75). The conformance suite shows each against the
  build with a stand-in driver, as it shows every other answer, along with D76's check that a lease
  made without a plan validates against v0's schemas.
- **After the install, a live check on Terry's laptop starts no instance**, using a project that is
  not on the project list, which D54 answers `unsatisfiable` with `no_capacity` before any AWS call:
  two plans of different peaks give different `size`s and their own `sized_for`, a plan too large
  for `xl` answers `plan_too_large`, and a `create --size m` for the same project prints a document
  that validates against v0's schema. Each lease is `unsatisfiable`, so nothing is issued and none
  needs a release.
- **D77 is shown by the lease CLI's suite with a stand-in provision program**, as the 5-minute rule
  is today, and needs no instance either.
- **No instance hours are asked for.** v0.09-T05 showed a lease's size resizing a real host, and a
  plan lease reaches the driver exactly as a `--size` lease does (D75). A plan lease on
  agentspace's host, resized to the plan's size and back, would take about 0.5 instance hours at
  `l`, about $0.20 at D65's prices; the architect does not recommend it.
- **conformance.md's coverage table is read for every "None" these change** (architect.md, Breaking
  an epic into stories, step 5), and each gets a case or one of these checks.

### D81. v0.10 is fourteen stories in five turns: specs, foundations and hardening, programs, conformance, install

**Decided, architect, 2026-11-24, when Terry had v0.10 (#0050) broken into stories:** "Lay out v0.10
with its staffing plan. Tell me peak subagents per turn and which turns are run on EC2". It lays
v0.10 out as D71 laid out v0.09, on the designs of D73 to D80, and the stories' cards (#0211 to
#0224) carry the detail, each with its staffing plan (D31, D63).

**Three changes to D75 and D76, made here, from reading the crates:**
- **A `plan_too_large` lease's `size` is `xl`, the largest size**, not absent. `agentspace-state`'s
  `Record.size` is a `String` read on 57 lines of `agentspace-driver-ec2` alone (by grep), and every
  lease document has carried a size since v0; an absent size would change both for one rare
  answer. The reason says the plan needs more than `xl` holds, and the lease is `unsatisfiable`, so
  nothing is issued at the smaller size (D5 is kept). So D76's list of what makes v1 loses "`size`
  is absent from one kind of lease".
- **`plan_too_large` is always the lease's only reason.** It is decided by the CLI before any driver
  is asked (D75), and the driver's `place` is what judges platform and profile; asking it with a
  size the plan does not fit would place the lease. lease-api.md's "every reason that applies is
  listed" gains this one exception.
- **D79's hardening is two stories**, as it allowed: the load failures and hangs (#0189, #0191) in
  one, and #0137, P51 to P53 and `Invoke-HostFile` in the other. #0189's timing tests in
  `agentspace-state`, `agentspace-hosts` and `agentspace-driver-ec2` go to the T02 stories that own
  those crates. **#0196 is a story of its own in T03**, since D77's story in T02 already spans three
  crates and #0196's cause is unknown; it still changes the driver's release walk.

**The pinned names.** Every story uses these, and the specs written in T01 own their exact forms:

| Name | Pinned as |
|---|---|
| The plan crate | `crates/agentspace-plan`, new in T02, portable, no Windows code |
| Parsing | `pub fn parse(bytes: &[u8]) -> Result<Plan, PlanError>`, with `pub struct PlanError { pub message: String }`, the `invalid_value` message lease-api.md gives for `plan`; the crate reads no file |
| The plan | `Plan::name(&self) -> Option<&str>`; `Plan::busiest(&self) -> (&str, u32)`, the busiest turn's name and its agents at once with its dev lead, the first on a tie; `Plan::document(&self) -> &serde_json::Value`, the document as parsed, for the record |
| The footprint | `pub const PER_AGENT_MILLIVCPUS: u32 = 500` and `pub const PER_AGENT_MIB: u32 = 2048`, in `agentspace-plan` alone: D73's one named place |
| Picking a size | `pub fn size_for(agents: u32) -> Option<&'static str>`, the smallest of `s`, `m`, `l` and `xl` by lease-api.md's floors, or `None`; `pub fn most_agents() -> u32`, 32 at D73's figure |
| The lease record | `agentspace_state::Record` gains `sized_for: Option<SizedFor>` and `plan: Option<serde_json::Value>`, with `pub struct SizedFor { pub plan: Option<String>, pub turn: String, pub agents: u32 }`; `size` stays a `String` |
| The host record | `agentspace_hosts::Host` gains `last_success_at: Option<String>`, and `pub fn set_last_success_at(home: &Path, project: &str, at: &str) -> Result<(), HostsError>`, under `hosts.lock` as `set_instance_type` is |
| The reason | `plan_too_large`, the lease's only reason, after `unsupported_size` and before `no_capacity` in the table |
| The error field | `plan`, for `invalid_value` and for `usage` (`--plan` with `--size`) |
| The schemas | `schemas/plan.input.schema.json`; v0's under `schemas/v0/`, samples in `schemas/v0/samples/` |
| Branches | `v0.10/e0.10-tnn-smm` (D29) |

**Changed for v0.10-T01 (architect, 2026-11-24, on the dev lead's pins P3 and P7):**
- **A subagent's `model` takes the names' pattern, 1 to 64 printable ASCII characters with no space
  at either end**, not the narrower pattern proposed for `effort`: a model named with its version
  has a space (`Opus 5.5`), and a time-bound pin carries `+` and an expiry (Terry's naming rule).
  `effort` keeps `^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$`.
- **`PlanError.message` is the reason alone, the `<why>`**, and the CLI frames it as
  `Plan '<value>' is not a valid plan: <why>.`, `<value>` being the `--plan` argument as given. The
  CLI writes the `<why>` of a file it cannot read or that is too large, since the crate reads no
  file. No `<why>` carries an operating system's error text or a path other than the argument.

**Changed during v0.10-T02 (architect, 2026-11-24, on Terry's "Let's pull risk in as much as
possible"):** defect #0225, found by #0217 the same day, is carried into T03 rather than left for a
later epic. CreateProcess on a file named `.exe` that is not a program raises a modal "Unsupported
16-Bit Application" dialog and waits for a person when the calling process's error mode is 0, and
no agentspace program set one: that was #0191's hang, since the T02 dev lead's run wrapper, started
by `Start-Process -WindowStyle Hidden`, gave every run error mode 0.
- **#0217 fixes the two central start points** (`SetThreadErrorMode` around CreateProcess in
  `agentspace-launch` and `agentspace-run`) and adds the shared helper
  `agentspace_launch::quiet_hard_errors()`, which sets the process error mode to
  `SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX` on Windows and does nothing elsewhere.
- **T03 gains a third story, #0226 (`E0.10-T03-S03`)**: the operator's, the ssh proxy's and the
  three keeper programs' mains call it first. **#0219 calls it from the CLI's main**, since it owns
  that crate. T03's peak becomes 7 and its budget stays 3 hours, the story being 1.5 hours beside
  the others; the release's budget stays 15.5 hours.

**Pinned as code before T02, by the architect:** one pull request adds `Record`'s two members and
`Host`'s `last_success_at`, read and written by nothing, and gives every struct literal of them in
the workspace `None`. Crates that no T02 story owns build those literals, among them the keeper,
the operator and the ssh proxy (by grep). So T02's stories share no file, as #139 did for
v0.09-T03.

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when
every pull request of the turn before is merged (D16). **Every turn runs on Terry's laptop, and
none starts an EC2 instance.** The build and conformance turns test Windows programs on Windows, as
v0.09's T01 to T04 did, and T05's live check makes only `unsatisfiable` leases (D80; Q16). The peak
is the turn's subagents at once, its dev lead not counted, as D74 counts it: the sum of its stories'
peaks.

| Turn | Stories | What | Peak | Budget |
|---|---|---|---|---|
| T01 | #0211 to #0213 | **The specs.** lease-api.md as contract v1; schemas/ with v0's kept; state.md, driver.md, operator.md and README | 8 | 3 h |
| T02 | #0214 to #0218 | **The foundations and the hardening.** `agentspace-plan`; `agentspace-state`'s record and document; D77 across `agentspace-hosts`, the EC2 driver and provision; the load failures and hangs; #0137, P51 to P53 and `Invoke-HostFile` | 13 | 3.5 h |
| T03 | #0219, #0220 | **The programs.** The lease CLI's `--plan`; #0196's release walk | 5 | 3 h |
| T04 | #0221 to #0223 | **Conformance.** The lease CLI's cases; the operator's; the whole suite, the crates and the box tests against `main`'s build, with conformance.md | 8 | 4 h |
| T05 | #0224 | **The install and D80's live check**, which starts no instance | 2 | 2 h |

**The release's budget is 15.5 hours**, the sum of its turns'. **It asks for no instance hours**
(Q16).

**Why this shape:**
- **The same order as v0.07's to v0.09's** (D55, D63, D71): specs before code, libraries before
  programs, the whole suite before the install.
- **The hardening is in T02, the first build turn** (D79), so T03 and T04, which run the most
  suites, no longer rerun timing failures and hangs by hand. Its load window takes two of the
  laptop's three heavy runs, and T02's other stories' 20-run loops MAY run inside it as its load.
- **T02 is the widest turn, 13 subagents, and the laptop's limit is its heavy runs, not its
  agents.** Most of T02's subagents write code; its dev lead counts every tasking's heavy runs
  against three before each launch (architect.md).
- **T04 gets 4 hours** because v0.09's conformance turn took 3:40 of 3, and the operator suite runs
  twice in it (S02's lanes and S03's).
- **If any turn ran on a host, D73 would size it:** T02's 14 agents with its dev lead would get `l`.

**The architect's own work before T05, not stories:** the live kit's three mask gaps (AWS access
key IDs, account IDs with hyphens, and a `--token value` with no `=` or `:`), each with a proof case,
and the lost observer script, rebuilt from runs/e0.09-t05-s01.md (handoff-v0.09.md, What is open;
D79). With v0.10's install, AGENTS.md's "Sizing a host before it runs agents" is rewritten for
plan-sized leases (D73).

### D82. v0.10's three follow-up cards are folded into v0.11 and v0.12

**Decided, Terry, 2026-11-25**, on the architect's placement in
[handoff-v0.10.md](handoff-v0.10.md#cards-only-terry-can-move): "Yes, go ahead". v0.10 carded three
follow-ups that no release held, against AGENTS.md's rule that the Backlog matches the roadmap. Each
is folded whole into its epic's description and archived, as D72 folded nine; the epic `references`
the card, and the story that meets it cites its number.

| Card | Epic | Where in it |
|---|---|---|
| #0229: the ProxyCommand connects a lease alias whose record is not ready, so a desktop app can reconnect after a release | v0.11 (#0052) | A story of its first build turn: it is the one open defect a user can meet |
| #0230: `Get-HpLogShape` quotes raw provision log lines, which can carry the profile's 8.3 short name, in a failing case's reason | v0.11 (#0052) | Its conformance turn, which runs the operator's suite |
| #0228: a release takes a found client that no built tree holds as a top in the same walk (`agentspace-connections`) | v0.12 (#0051) | Its driver work; whether D59's further walks stay is ruled in its design prep |

- **#0225 and #0227, met by #0226 and #0219 in v0.10-T03, are Completed**, approved by Terry the same
  day. Bot cannot move a card into Completed (HTTP 403). A move of each straight from Ready For
  Work to Ready For Review exited 1, its error not read; the same move through In Progress passed.

## v0.11: plan from the board

**D83 to D88 settle v0.11's (#0052) design calls before its stories are laid out**, as
[handoff-v0.10.md](handoff-v0.10.md#the-scope-ahead-v011) asks. Each is the architect's,
2026-11-25, unless it says otherwise. They bind the stories, which carry each one into the spec
that owns the fact in the same pull request that builds it (D34). v0.11 MUST NOT be broken into
stories until Terry says so (AGENTS.md, "The board"). Two calls were his, put to him the same
day as Q17 and Q18, and he took the architect's recommendation on both (D86, D88).

**What was read first, so that none of this is assumed:** localswim's API
(`C:\Projects\localswim\docs\openapi.yaml`, its README and `docs/schemas/`) and card #0052 as Bot.
- **A card has no field of its own for data.** Its schema allows no member beyond its fixed ones
  (`additionalProperties: false`): a title, a description of up to 4,194,304 characters, a lane, an
  owner, a priority, a parent, and attachment metadata.
- **A card MAY carry attachments**: immutable bytes, up to about 10 MiB a request, whose size, media
  type and SHA-256 the server computes.
- **localswim has exactly two tokens, Human and Bot**, each set in the server's environment and kept
  on the laptop as a DPAPI file (`human.json`, `bot.json`) in the folder its service receipt names.
  Its credential schema's `role` is `human` or `bot`, and nothing else. **No token is read-only**:
  Bot creates, moves and edits cards, which is how the architect works the board.

**The order of a board lease, end to end:** `create --board <id> --epic <ticket>` reads the epic's
card once (D86), takes the one plan block from its description (D83), and hands the document to
v0.10's parser and bounds (D74). From there it is a `--plan` lease: the turn it is for is the one
`--turn` names or the busiest (D84), its size is that turn's at D73's footprint (D75), and its TTL
is that turn's budget and half again (D85). Contract v2 carries the new flags (D87).

### D83. An epic carries its plan as one fenced `agentspace-plan` block in its description, holding exactly a plan document

**Decided, architect, 2026-11-25**, for #0052's design call.
- **The block is a fenced code block in the epic card's description:** a line that is exactly
  ```` ```agentspace-plan ````, then the plan document, then a line that is exactly ```` ``` ````.
  Lines end in LF or CRLF. Everything between the two fence lines is the document's bytes, read as
  a v0.10 plan file is read: UTF-8 JSON, at most 262,144 bytes (lease-api.md, Plan). It renders on
  the board as code, so Terry reads it on his phone as written.
- **It holds exactly a plan document (D74)**, as D85 extends it, and nothing else. The board adds a
  source, not a format: `agentspace-plan`'s parser, its bounds and its errors stay the one check, and
  a plan read from an epic and the same plan read from a file give the same lease.
- **Exactly one block, or the epic is refused, never guessed at (D5):**
  - **No block** is refused: the epic carries no plan.
  - **Two or more** are refused, since agentspace cannot tell which is meant.
  - **A line that starts with ```` ```agentspace-plan ```` and is not exactly that line**, such as
    one with trailing text or a fourth backtick, is refused rather than skipped: a near miss read as
    no block would hide a plan its writer meant.
  - **An opening line with no closing line after it** is refused.
  - **A block whose document `agentspace-plan` refuses** is refused with that crate's `<why>`.
- **The block is the plan; the epic's prose is for people.** An epic's description still carries
  its execution plan by turn in prose (D14), and where the two disagree, the block wins and the
  prose is the bug. **The architect MUST write the block when it lays an epic out, in the same
  description edit as the prose**, from the same staffing plans its story cards carry (D31).
- **Not an attachment.** An attachment's bytes are immutable, so changing a plan takes an upload and
  a detach, two writes that are not atomic; between them, or after a forgotten detach, an epic holds
  two plans. It is not shown in the description Terry reads, and reading one takes a list and a
  download where a description is one read. A description edit is one revision-checked write
  (`card description --revision`).
- **Not one block per story card.** A plan read from many cards is many reads at different
  revisions, and a story card does not exist until the epic is laid out, which is also when the
  epic's own block is written.

### D84. `--turn` names the turn a lease is for; without it, the plan's busiest turn

**Decided, architect, 2026-11-25.** It changes D74's "No flag picks a turn", which foresaw this:
v0.11 reads a whole epic, and a turn's lease is cut from it.
- **`create --turn <name>` sizes the lease for that turn alone**, as if the plan held that turn and
  no other: its agents at once are its stories' peaks plus 1 for its dev lead (D74), and
  `sized_for.turn` is that turn's name. It applies with `--epic` and with `--plan <file>` alike, so
  the two sources stay interchangeable (D83).
- **Without `--turn`, a lease is for the plan's busiest turn**, as in v0.10. **So every plan lease
  is for one turn**, named in its `sized_for`, and D85 takes its TTL from the same turn.
- **A `--turn` that names no turn of the plan is refused** with `invalid_value` for `turn`, and its
  message names the plan's turns. It is compared exactly, as D74's names are.
- **`--turn` without `--plan` or `--epic` is a `usage` error**, since there is no plan to cut.
- **The architect's turn lease asks with `--epic` and `--turn`** from v0.11's install, and stops
  writing a one-turn plan file. AGENTS.md's "Sizing a host before it runs agents" is rewritten with
  that install, as D73's was with v0.10's.

### D85. A turn MAY carry `budget_minutes`, and a plan lease's TTL is its turn's budget and half again

**Decided, architect, 2026-11-25**, for #0052's "sets its TTL from it".
- **A turn of the plan document MAY have `budget_minutes`**: an integer from 1 to 960, the turn's
  wall-clock budget, as D81's table and a turn's milestone `cap_hours` give it. It is optional, so
  every v0.10 plan stays valid.
- **A plan lease's TTL is its turn's budget times 1.5, rounded up to the whole minute.** The turn is
  D84's. A turn with no budget gives the default TTL, 8 hours, as a lease without a plan does
  (D24). **`--ttl` given with a plan wins over both.**
- **The 960-minute bound keeps every TTL a plan gives inside D24's 24 hours**, so a plan never
  needs a clamp or a new `out_of_range` case. A turn of more than 16 hours is not one D14's
  3-hour stories make.
- **Why half again:** a TTL is when new connections stop, and a turn that overruns its budget would
  lose its host mid-turn. v0.10's largest overrun was T02, 4:13 of 3.5 hours (1.2 times); the
  largest extension Terry has given was v0.08-T03's, 3 hours to 4.5 (1.5 times). Half again covers
  both. A turn longer still renews, which signs on the laptop and touches no host (D24).
- **Not from model and effort.** D27 lets them feed the TTL, since they predict a turn's length, but
  D27 also requires a footprint to come from measurement, and no turn's length has been measured
  against them. A budget is a figure the plan's writer states and the milestone already holds.
  Model and effort stay recorded and read by nothing (D74).
- **The factor is not in the contract**, as D73's footprint is not (D76): it sits beside the
  footprint in `agentspace-plan`, one named place, and a new factor changes which TTL a plan gets,
  never what a field means. lease-api.md gives today's figure for information.
- **What a longer TTL costs is bounded elsewhere.** A host runs only while its project holds a live
  lease (D56), and the architect releases a turn's lease at the turn's close (AGENTS.md); a lease
  forgotten past its turn holds its host up to half the budget longer than it would at the budget
  alone, and D57's horizon still powers the host off while the laptop is away.

### D86. `create --board <id> --epic <ticket>` reads the epic's plan from the board, and only reads

**Decided, architect, 2026-11-25**, except where the credential comes from, which was Terry's (Q17).
- **The credential is Bot's, read for each call** (Terry, 2026-11-25, Q17: "I'll take whatever recommendation you prefer"; the
  architect's was (a)). The CLI finds localswim's service receipt where localswim documents it, and
  decrypts `bot.json` with DPAPI for the one request, as Terry's board watcher does. It adds no file
  and no secret. Bot's token can write, so the GET-only client below is what keeps agentspace to
  reads, and its conformance case is required. Tests name a stand-in receipt through
  `LOCALAPPDATA`, which the harness already moves (changed for v0.11-T01, below).
- **`--board <id>` and `--epic <ticket>` are given together, or neither.** `--board` is the board's
  UUID; `--epic` is the card's ticket number, decimal digits, as `card get` takes it. A board's
  name is not accepted, since two boards may share one and a lookup would be a guess. One without
  the other is a `usage` error, and so is either with `--plan` or with `--size`.
- **The CLI reads the epic's card once**, takes D83's block from its description, and refuses an
  archived card, since an archived epic is not one being worked.
- **The board client only reads.** Every request it can make is a GET, fixed in one function that
  takes no method, so no code path in agentspace writes to a board. Conformance MUST show it: the
  stand-in board answers any other method with a failure the case reports (D88).
- **What it refuses, and how:**

  | Case | Error |
  |---|---|
  | `--board` not a UUID, or no board of that ID | `invalid_value` for `board` |
  | `--epic` not a ticket number, no card of that ticket on the board, or an archived card | `invalid_value` for `epic` |
  | No block, two or more, a malformed fence, or a document `agentspace-plan` refuses (D83) | `invalid_value` for `epic`, its message giving the reason |
  | `--turn` naming no turn of the epic's plan (D84) | `invalid_value` for `turn` |
  | The board does not answer, refuses the credential, or the credential cannot be read | `internal`, in agentspace's own words (#0041): no token, no URL beyond the host and port, no path |

- **The lease's record keeps where its plan came from**: the board, the ticket, the card's revision
  read, and the plan as read, which state.md places. No output prints them (D87).
- **The credential is never agentspace's to keep.** The token MUST NOT be
  printed, logged, written to agentspace's state or any file, or passed as a command argument
  (AGENTS.md, "The board"). It is read for the one request and dropped.
- **Conformance MUST read a stand-in board with a stand-in credential, never Terry's** (conformance.md,
  The harness). A review or check MUST NOT read `%LOCALAPPDATA%\localswim-v2` (AGENTS.md, "Terry's
  real files in a review").
- **Changed for v0.11-T01 (architect, 2026-11-25, on the dev lead's pins P1, P2 and P9):**
  - **No seam variable names the receipt.** `agentspace-push`'s `receipt_path` finds it under
    `LOCALAPPDATA`, which the conformance harness already points into the throwaway home, so the
    stand-in receipt and `bot.json` are written there. "Named by a seam variable" is withdrawn.
  - **A 404 is told apart by one more GET.** localswim answers 404 alike for an unknown board, a
    board Bot is not a member of, and an unknown ticket. After a 404 for the ticket view, the client
    makes one GET of the board's summary view: 200 means the ticket is unknown (`invalid_value` for
    `epic`), and 404 means the board is (`invalid_value` for `board`). So "reads the epic's card
    once" stands, and a refused read costs at most two GETs.
  - **A response over 64 MiB is refused** as `invalid_value` for `epic`, since only the epic's own
    description and comments make it that large; one that lacks the card's revision, its archived
    flag or the description is `internal`.

### D87. Contract v2: the new flags and their error fields; every command line without them prints what v1 printed

**Decided, architect, 2026-11-25**, against lease-api.md's Versioning section.
- **What makes it a new version:** `board`, `epic` and `turn` are new values of the error document's
  `field`, whose v1 schema is an enum of eight. A v1 client reading such an error fails its schema.
  The new `usage` cases that carry a `field` are new too, and the conformance suite checks those,
  since the schema does not (lease-api.md, Exit codes and errors).
- **What does not:** `--board`, `--epic`, `--turn` and `budget_minutes` are inputs v1 refused. **No
  lease output changes**: `sized_for` keeps its three members, and a board lease prints the plan's
  own `name` as `sized_for.plan`, as D75 foresaw, never the board or the ticket. The `create`
  request document gains `board`, `epic` and `turn` as inputs.
- **What v2 keeps:** a command line with none of the new flags prints the document v1 printed and
  fails with the errors v1 failed with, so every document it prints validates against v1's schemas;
  one with no `--plan` either still validates against v0's. **v1's schemas and samples are kept
  unchanged under `schemas/v1/`**, as v0's are under `schemas/v0/` (D76), and conformance MUST show
  both checks.
- **Not reporting every new error under `plan` to stay v1.** A caller acts on `field`, and a `field`
  that names a flag the caller did not give, `plan` for a bad `--board`, would send it to fix the
  wrong thing. Every caller is still agentspace's own (D76: its conformance suite, the architect's
  live kit, and a person), so a new version costs no other project a change.
- **Output schemas stay strict** (D76). v2 is the second version in two releases, and no release
  after it to 1.0 plans another: v0.12's platforms are not a new version (lease-api.md, Versioning).

### D88. v0.11's done-when is shown by conformance against a stand-in board and a live check that starts no instance

**Decided, architect, 2026-11-25** (D19, as D80), except the live check's board, which is Terry's
(Q18).
- **The live check reads #0052, v0.11's own epic** (Terry, 2026-11-25, Q18: "I'll take whatever recommendation you prefer"; the
  architect's was (a)), once the architect has written its plan block at layout (D83). The check
  makes one GET as Bot and writes nothing to the board.
- **Every part of #0052's done-when is the lease CLI's**, decided before any driver is asked: the
  read, the block, the size, the TTL and every refusal (D83 to D86). Conformance shows each against
  the build with a stand-in board, a stand-in credential and a stand-in driver, as v0.10's did, and
  shows that the board client sent nothing but GETs.
- **After the install, one live check reads a real epic on Terry's board** for a project that is not
  on the project list, which D54 answers `unsatisfiable` with `no_capacity` before any AWS call
  (D80). It shows the size, `sized_for` and TTL the same plan
  gives from a file.
- **No instance hours are asked for, and nothing costs money.** A board lease reaches the driver
  exactly as a `--plan` lease does (D75), which v0.09-T05 showed resizing a real host.
- **No change to Terry's laptop beyond the install**: his ssh config, keeper task and `PATH` are
  unchanged, as in v0.10. Q17's answer adds no file to his laptop.
- **#0229 and #0230 ride as D82 placed them:** #0229 a story of the first build turn, #0230 with the
  conformance turn.

### D89. v0.11 is twelve stories in five turns: specs, foundations and #0229, the CLI, conformance, install

**Decided, architect, 2026-11-25, when Terry had v0.11 (#0052) broken into stories:** "Break v0.11
into stories. Make sure to make a staffing plan and show me peak subagents per turn and where the
agents run (laptop or EC2)". It lays v0.11 out as D81 laid out v0.10, on the designs of D83 to D88,
and the stories' cards (#0231 to #0242) carry the detail, each with its staffing plan (D31, D63).

**The plan is also #0052's plan block (D83)**, the first epic to carry one, written by the architect
in the same description edit as the prose. **The same bytes are committed as
[plans/v0.11.json](plans/v0.11.json)**, so T05's live check compares a board lease with the same
plan given through `--plan` without reading the board any other way (D88). Where the two disagree,
the block wins, and the file is fixed.

**The pinned names.** Every story uses these, and the specs written in T01 own their exact forms;
T01's dev lead proposes any signature this table leaves open as a pin in its first minutes.

| Name | Pinned as |
|---|---|
| The board crate | `crates/agentspace-board`, new in T02. It reads the receipt and Bot's token through `agentspace-push`'s `receipt_path`, `parse_receipt`, `credential_path` and `read_token`, with `DpapiUnprotect` on Windows, and copies none of their code |
| The HTTP client | `ureq`, with TLS off: the board client refuses any base but `http://127.0.0.1:<port>` and `http://localhost:<port>`, which is localswim's own rule for `LOCALSWIM_URL`, so the token never leaves the laptop and no TLS stack is built |
| The block | `agentspace_board::plan_block(description: &str) -> Result<&str, BlockError>`, portable, with `pub struct BlockError { pub message: String }`, lease-api.md's `<why>` |
| The read | `agentspace_board::read_epic`, returning the description, the archived flag and the card's revision, or a `BoardError` whose kinds are an unknown board, an unknown ticket, and an `internal` failure with its message; its arguments are T01's pin |
| The request | localswim's focused ticket view, `GET <base>/boards/<board>?view=ticket&ticket=<n>&include_prose=true`, with `Authorization: Bearer <token>`. T01-S01 confirms it from localswim's `docs/openapi.yaml` and pins any difference |
| The plan crate | `Plan::turn_agents(&self, name: &str) -> Option<u32>` and `Plan::budget_minutes(&self, turn: &str) -> Option<u32>`; `pub const TTL_FACTOR_PERCENT: u32 = 150` and `pub fn ttl_seconds_for(budget_minutes: u32) -> u32`, beside the footprint |
| The lease record | `agentspace_state::Record` gains `plan_source: Option<PlanSource>`, with `pub struct PlanSource { pub board: String, pub ticket: u64, pub revision: u64 }` |
| The flags and fields | `--board`, `--epic` and `--turn`; the request document's `board`, `epic` and `turn`; the error `field` values `board`, `epic` and `turn` |
| The schemas | v2 in `schemas/`; v1's under `schemas/v1/`, samples in `schemas/v1/samples/`; v0's unchanged |
| The stand-in board | `conformance/lease-cli/board-standin.ps1`, new in T04; conformance.md (T01-S03) gives its interface |
| #0229's case | `conformance/operator/test-unmet-proxy-not-ready.ps1`, new in T02 |
| Branches | `v0.11/e0.11-tnn-smm` (D29) |

**Changed for v0.11-T01 (architect, 2026-11-25, on the dev lead's pins P17 to P19, each checked
against localswim's `docs/openapi.yaml`, its `docs/windows-operations.md` and `agentspace-push`'s
`receipt.rs`):**
- **The request carries localswim's API prefix**, which its `servers` entry gives as
  `/api/2026-11-10`: `GET <base>/api/2026-11-10/boards/<board>?view=ticket&ticket=<n>&include_prose=true`,
  and P2's second read `GET <base>/api/2026-11-10/boards/<board>?view=summary`. The prefix is one
  constant in `agentspace-board`. **A 404 counts as not found only when its body is localswim's
  `application/problem+json` document with `code` `not_found`**; any other 404 is `internal`, so a
  prefix localswim later retires reads as a failure of agentspace's, never as an unknown board.
- **`--board` takes a UUIDv4 alone**, in any case, as a lease ID does, since localswim's `UuidInput`
  is v4 only; anything else is `invalid_value` for `board`. It replaces "any UUID version" in P5.
- **The base is localswim's receipt form alone, `http://127.0.0.1:<port>`**, as `agentspace-push`'s
  `parse_receipt` already enforces: port 1 to 65535, no leading zero, no slash or path. `localhost`
  is withdrawn from the HTTP client row above. Any other base is `internal`, naming no URL, and the
  connection goes to 127.0.0.1 directly, never through a proxy.

**Changed during v0.11-T05 (architect, 2026-11-26, on Terry's "uhhh no v0.11 please" and "Let's
pull risk early"):** #0243, carded in T04 from #0240's review (about 40 places in `conformance\`
that quote captured output in a failing reason without a full mask), becomes **E0.11-T05-S02**, a
second story of T05 under its own card number, run beside S01's install and live check. Terry's
first word, "go ahead and fold it into v0.12", was folded onto #0051 and undone within minutes on
his second.
- **It shares no file with S01**, and S01's live check uses the installed programs, which S02 does
  not change. Its staffing plan is on #0243: peak 3, 2.5 hours, the whole conformance suite
  through the gate.
- **T05's budget goes from 2 hours to 4.5, and the release's from 15.5 to 18**, on Terry's word.
- **#0052's plan block and [plans/v0.11.json](plans/v0.11.json) gain S02 together once S01's
  live check is done**, not before: the check expects the answers the block gave at T05's start
  (busiest `T02`, 11 agents, `l`, 18900 s; `--turn T05`, 3 agents, `s`, 10800 s), and S02 in T05
  would change `T05`'s agents under it. Until then the block is a turn behind, and this note is
  why. **Done at 7:49am on 2026-11-26**, after S01's check ended and the architect's two reads of
  #0052 (revision 1902 at 7:44am and 7:46am) showed the board creates wrote nothing: `T05` now
  holds S02 with `budget_minutes` 270, its agents at once 5 by D74's count, and the busiest turn is
  still `T02`. #0243's card states S02's peak as 3; the plan counts 2 from its starts, and the
  block's count is the one D74 reads.

**Pinned as code before T02, by the architect:** one pull request adds `Record`'s `plan_source`,
read and written by nothing, and gives every struct literal of it in the workspace `None`, as #150
did for v0.10. So T02's four stories share no file.

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when
every pull request of the turn before is merged (D16). The peak is the turn's subagents at once,
counted from the plan's starts as D74 counts them, its dev lead not counted; agents at once adds
the dev lead. The TTL is what D85 gives a lease for that turn.

| Turn | Stories | What | Peak | Agents at once | Budget | TTL | Runs on |
|---|---|---|---|---|---|---|---|
| T01 | #0231 to #0233 | **The specs.** lease-api.md as contract v2; schemas/ with v1's kept; state.md, operator.md (#0229), README and conformance.md | 8 | 9 | 3 h | 4.5 h | The laptop |
| T02 | #0234 to #0237 | **The foundations and #0229.** `agentspace-plan`'s turn and budget; `agentspace-board`, new; `agentspace-state`'s `plan_source`; the ProxyCommand's refusal | 10 | 11 | 3.5 h | 5.25 h | The laptop |
| T03 | #0238 | **The CLI.** `--board`, `--epic` and `--turn`, the TTL from a plan, contract v2 | 3 | 4 | 3 h | 4.5 h | The laptop |
| T04 | #0239 to #0241 | **Conformance.** The lease CLI's board, turn, TTL and v2 cases; #0230; the whole suite with conformance.md | 8 | 9 | 4 h | 6 h | The laptop |
| T05 | #0242 | **The install and D88's live check**, reading #0052 and starting no instance | 2 | 3 | 2 h | 3 h | The laptop |

**The release's budget is 15.5 hours**, the sum of its turns'. **It asks for no instance hours.**

**Where the agents run: every dev lead and subagent runs on Terry's laptop, and no turn starts an
EC2 instance.**
- **The build and conformance turns test Windows programs on Windows**, as v0.09's and v0.10's did:
  the lease CLI, the ProxyCommand and the board's DPAPI credential are Windows-only.
- **The board is on the laptop.** localswim's base is a loopback URL (its README, for
  `LOCALSWIM_URL`), and D89's client refuses any other base, so a host could not read it without the forwards a lease carries (D12), which
  conformance MUST NOT use (D86).
- **T05's live check makes only `unsatisfiable` leases** (D88), as v0.10-T05's did.
- **If a turn did run on a host, D73 would size it:** T01, T02 and T04, with 9 to 11 agents, would
  get `l`, and T03 and T05, with 4 and 3, `s`.

**Why this shape:**
- **The same order as v0.07's to v0.10's** (D55, D63, D71, D81): specs before code, libraries before
  the program, the whole suite before the install.
- **#0229 is in T02, the first build turn** (D82): it is the one open defect a user can meet, and
  it shares no crate with the rest of T02.
- **T03 is one story**, since the lease CLI is one crate and one owner writes its `src/` (architect.md,
  "A turn that builds"); its 2.5-hour estimate is under D14's 3 hours.
- **T02 is the widest turn, 10 subagents, and the laptop's limit is its heavy runs, not its
  agents**: at most three at once, gated mechanically (architect.md). T04's six runners share the
  same three.
- **T04 gets 4 hours**, as v0.10's did, since the operator suite runs twice in it (S02's lanes and
  S03's).
- **Budgets are not raised to cover v0.10-T02's overrun**: D85's TTL already allows half again, and
  a cap is extended only on Terry's word (architect.md).

## After v0.11

### D90. #0244 is folded into v0.12

**Decided, Terry, 2026-11-26**: "fold 0244 into v0.12", on the architect's placement in
[handoff-v0.11.md](handoff-v0.11.md#cards-only-terry-can-move). #0243's review carded two places
where conformance prints captured output unmasked outside a failing case's reason (N2, O1), which
no release held, against AGENTS.md's rule that the Backlog matches the roadmap. As D72 and D82 did,
the card is folded whole into its epic's description and archived; the epic `references` the card,
and the story that meets it cites its number.

| Card | Epic | Where in it |
|---|---|---|
| #0244: `conformance/lease-cli/harness.ps1`'s start failure puts an exception's message into a run's stderr unmasked, and `conformance/keeper/keeper-common.ps1` re-prints a child run's non-result lines unmasked | v0.12 (#0051) | Its conformance turn, which runs the whole suite and so the 63 files that assert on a run's stderr |

## v0.12: `linux/amd64` and `windows/amd64`

**D91 to D100 settle v0.12's (#0051) design calls before its stories are laid out**, as
[handoff-v0.11.md](handoff-v0.11.md#the-scope-ahead-v012) asks. Each is the architect's,
2026-11-26, unless it says otherwise. They bind the stories, which carry each one into the spec
that owns the fact in the same pull request that builds it (D34). v0.12 MUST NOT be broken into
stories until Terry says so (AGENTS.md, "The board"). Five calls were his, put to him the same day
as Q19 to Q23, and he took the architect's recommendation on all five ("Take all five").

**What was read first, so that none of this is assumed** (all read-only, 2026-11-26, in the stacks'
region, which this file does not name):
- **The instance types offered**, by `ec2 describe-instance-type-offerings`: the `m9g`, `c9g`,
  `m8i`, `m8a`, `c8i` and `c8a` families, `large` to `4xlarge`, among others.
- **Their on-demand prices**, by AWS's price list (shared tenancy, no software, no license
  bought separately), per hour:

  | Size's type | Linux arm64 | Linux `m8i` | Linux `m8a` | Windows `m8i` | Windows `m8a` |
  |---|---|---|---|---|---|
  | `large` (2 vCPUs, 8 GiB) | $0.0978 | $0.1058 | $0.1217 | $0.1978 | $0.2137 |
  | `xlarge` (4, 16 GiB) | $0.1957 | $0.2117 | $0.2434 | $0.3957 | $0.4274 |
  | `2xlarge` (8, 32 GiB) | $0.3914 | $0.4234 | $0.4869 | $0.7914 | $0.8549 |
  | `4xlarge` (16, 64 GiB) | $0.7827 | $0.8467 | $0.9738 | $1.5827 | $1.7098 |

  The arm64 column equals D65's table to the cent, which shows the query reads what D65 read.
  Windows adds $0.046 per vCPU-hour to the same type, whatever its family. The C-class prices, for
  Q19, are in that question.
- **Windows images:** Amazon's `Windows_Server-2025-English-Full-Base` and `-2022-` images are
  offered for `x86_64`, dated 2026-11-19, and the public parameter
  `/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base` resolves. **Amazon offers
  no Windows image for `arm64`**: `ec2 describe-images --owners amazon` with `platform=windows`
  and `architecture=arm64` counts 0.
- **Ubuntu 26.04's public parameters resolve for both `amd64` and `arm64`**
  (`/aws/service/canonical/ubuntu/server/26.04/stable/current/<arch>/hvm/ebs-gp3/ami-id`).
- **The account's standard on-demand vCPU quota is 1,920**, so two more hosts at `xl` need no
  quota change.
- **The Claude desktop app's SSH sessions support a Windows remote**, by its documentation
  (code.claude.com/docs/en/desktop): Microsoft's OpenSSH Server, x64 or arm64, with less testing
  than Linux, and a default shell from a short list. That reading came through a fetch tool's
  summary of the page's later part, not its text, so D100's spike checks it on a real host before
  any story leans on it.
- **Where the code assumes arm64:** the CLI's default platform and help, the EC2 driver's one
  supported platform (`reasons.rs`), the template's pinned arm64 image, and the localswim CLI that
  `agentspace-sync` builds with `GOARCH=arm64` for every host. `box/system` and the bootstrap name
  no architecture.

### D91. A host per project and platform

**Decided, architect, 2026-11-26.** It changes D25, which gave a project one host, and settles the
first of the handoff's calls, on which the shared turn leans. #0051 and D26 already said a project
MAY hold one host per platform; this says how.
- **A host is keyed by its project and its platform.** Every lease of a project on one platform
  lands on that platform's host, and leases of different projects still MUST NOT share a host (D25).
  So a project MAY hold up to three hosts in v0.12, one each for `linux/arm64`, `linux/amd64` and
  `windows/amd64`, each made by its first lease on that platform and kept, as D25 keeps one.
- **Why not one host per project:** an instance's architecture cannot change with its type, so a
  host could serve a second platform only by being destroyed and made again, losing the checkout,
  sign-ins and caches that D25 keeps a host for. A Windows host also keeps different sign-ins and a
  different checkout from a Linux one. Every reason D25 gives for a kept host holds per platform.
- **Every `linux/arm64` host keeps every name it has today**, so no file of Terry's, no stack and
  no alias changes at the install: the box stays `agentbox` and swimcoach's (D43), and
  `agentspace-host-agentspace` stays agentspace's.
- **A host of any other platform carries the platform in each of its names**, written
  `<os>-<arch>` (`linux-amd64`, `windows-amd64`):

  | Name | `linux/arm64` (unchanged) | Any other platform |
  |---|---|---|
  | Stack (D44) | `agentspace-host-<project>` | `agentspace-<os>-<arch>-host-<project>` |
  | Operator alias and host-key name (D47) | `agentspace-host.<project>` | `agentspace-host.<project>.<os>-<arch>` |
  | Host folder (D48, D55) | `hosts\<project>\` | `hosts\<project>.<os>-<arch>\` |

  - **No two hosts' names can be equal.** A stack name allows only letters, digits and `-`, and a
    project MAY hold `-`, so the platform goes before `-host-`, where no `linux/arm64` stack name
    has anything: `agentspace-linux-amd64-host-foo` can be no project's arm64 stack, since that
    would need a project named `linux-amd64-host-foo` behind `agentspace-host-`. A project holds
    no `.`, so the alias's and folder's last `.` always starts the platform.
  - **Every name stays inside its limit:** a project is at most 32 characters, so the longest
    stack name, `agentspace-windows-amd64-host-` and 32, is 62 of CloudFormation's 128.
- **The host registry's key becomes the project and the platform**, so `hosts.json`'s records gain
  `platform`, and a record without it is `linux/arm64`'s, which is what every record on Terry's
  laptop is. state.md owns the member and its schema. A program before v0.12 refuses a record
  holding it, so v0.12's programs MUST be installed together, as v0.09's and v0.10's were (D67,
  D77).
- **What reads a host by its project now reads it by its project and platform:**
  - **Place and the provisioning run** (D48, D66, D68): a lease's host is its own platform's, and a
    resize counts the project's leases on that platform alone. A `ready` `linux/arm64` host does not
    meet a `linux/amd64` lease.
  - **The ProxyCommand** (D49) finds a lease's host from the record's project and platform, and an
    operator alias names both.
  - **The keeper holds one holder per host** (D50), grouping ready leases by project and platform.
  - **The guard explains a host by a live lease of its project on its platform** (D56), and sends
    each host its own horizon (D57). A running Windows host with only Linux leases is unexplained.
  - **`status -All` prints each host's platform** (D60), still as counts.
- **The operator's commands take `-Platform <os/arch>` beside `-Host <project>`** (D49), and
  without it act on the `linux/arm64` host, so every command line in the repository keeps its
  meaning.
- **The project list says which platforms each project MAY have a host made on** (D54). An entry
  gains `platforms`, a list of platforms with their approval dates; an entry without it approves
  `linux/arm64` alone, which is what Terry's file holds today. **Each new platform for a project
  takes Terry's yes**, since each is a host that costs its disk while it exists (Q21). A lease for
  a platform the project is not approved for, with no host on it, is `unsatisfiable` with
  `no_capacity`, as D54 answers a project with no entry, and its message names the platform. state.md
  owns the form.

### D92. A plan names no platform in v0.12; `--platform` applies to a plan lease as to any

**Decided, architect, 2026-11-26**, for the handoff's question whether a plan or an epic's block
MAY name one (D74, D83).
- **The plan document is unchanged.** A `--plan` or `--epic` lease takes its platform from
  `--platform`, or the default, exactly as D75 already says.
- **Why not now:** nothing in #0051's done-when needs it, and v0.12's live checks make their leases
  by hand with `--platform`. A plan names who works and for how long; which platform a turn runs on
  is a separate choice, and an epic MAY need two (a Windows story and a Linux one) where a plan-wide
  member would name one.
- **Adding it later is an input the contract refused**, which is not a new version (lease-api.md,
  Versioning), so deferring it costs no later release a version.

### D93. Contract v2 holds for v0.12: supporting two platforms and a profile, with each platform's default profile, is not a new version

**Decided, architect, 2026-11-26**, against lease-api.md's Versioning section (D76, D87). Terry
declined Q19's C class for v0.12 the same day, so the size floors stay and v0.12 is contract v2.
- **What v0.12 changes in the contract's answers:**
  - **`linux/amd64` and `windows/amd64` become supported platforms**, and `agent-windows` a supported
    profile (D97). "Supporting a platform, profile or size that the contract answered
    `unsatisfiable` is not a new version", and no schema forbids any of their documents: the
    platform and profile patterns are open, and `ssh.user`'s already allows a Windows user name, by
    a rule v0's schema wrote for that purpose.
  - **A lease that names no profile gets its platform's default profile:** `agent-linux` for both
    Linux platforms, and `agent-windows` for `windows/amd64`. Every command line v2 answered with a
    lease it could serve prints what it printed, since each was `linux/arm64`. A command line naming
    `windows/amd64` with no profile was answered `unsatisfiable`, with `profile` `agent-linux`, and
    is now answered `pending` or `ready` with `agent-windows`. Its `state`, `reasons` and `ssh`
    change as supporting a platform allows, and **the profile it prints is part of that support**:
    a platform's default profile is set when the platform becomes supported. lease-api.md's
    Versioning section MUST say so, in v0.12's spec turn.
  - **A platform and profile that do not go together are `unsatisfiable` with
    `unsupported_profile`**: `agent-linux` on `windows/amd64`, and `agent-windows` on either Linux
    platform, since no host can serve either.
  - **The reasons' messages change their wording**: `unsupported_platform`'s and
    `unsupported_profile`'s list what is supported, and say `agentspace supports` where they said
    `v0 supports`. A message is not a new version, and no caller parses one; v2's promise that a
    command line without the new flags prints v1's messages is about v1's release, and v0.12's spec
    turn writes which messages change.
- **The lease document's shape is unchanged for Windows.** A Windows lease is reached the same way,
  `ssh <host_alias>`, as `ssh.user`, through Microsoft's OpenSSH Server (D95). The contract never
  promised a POSIX shell; the profile says what a host's shell is (D97).
- **No input is added**: `--platform` and `--profile` already take every value.
- **So D87's "v0.12's platforms are not a new version" stands**, and `schemas/` stays v2's, with no
  copy under `schemas/v2/`.

### D94. `linux/amd64` on the EC2 driver: the `m8a` ladder, the same template, an image per platform

**Decided, architect, 2026-11-26.** Its prices are Terry's to accept (Q20).
- **The EC2 driver's size map gains a column per platform** (D65, D67): `linux/amd64` maps `s` to
  `xl` to `m8a.large`, `m8a.xlarge`, `m8a.2xlarge` and `m8a.4xlarge`. The sizes and their floors are
  the contract's and do not change (D65).
- **`m8a`, not `m8i`, though `m8i` costs about 13% less:** an `m8a` vCPU is a whole core, as a
  Graviton vCPU is, and an `m8i` vCPU is one thread of a core whose other thread is another vCPU.
  D73's half a vCPU per agent was measured on whole cores (D64), so a host of hyperthreads sized
  by it would give each agent less than was measured, with the busiest turns short first. A
  measured amd64 turn MAY move the map later; it is the driver's alone (D67), and changes no output.
- **One template, as D44 requires, with the image a parameter set per platform.** The deploy passes
  the image the platform's public parameter names (D91's reading), and the template's `ImageId`
  default stays the pinned arm64 image, so `agentbox`'s change set stays empty, shown live as D44's
  was. Instance family, image and the bootstrap's few per-platform steps are each a seam keyed by
  the platform, so the Linux and Windows tracks touch different files.
- **The `agent-linux` promise is unchanged on amd64** (D4): Ubuntu 26.04 LTS, glibc 2.43, the same
  tools. `box/system` and `bootstrap.sh` name no architecture today; **the localswim CLI is built per
  host for its own `GOOS` and `GOARCH`** (`agentspace-sync`), where today every host gets
  `linux/arm64`'s.
- **The live check shows the promise on the host**: `uname -m`, `ldd --version` and each tool's
  version over the lease's alias (D100).

### D95. A Windows lease logs in as the host's one local user, `agent`, by an agentspace certificate through Microsoft's OpenSSH Server

**Decided, architect, 2026-11-26**, for #0051's first Windows call: the lease's identity. D7 carries
over whole.
- **The host runs Microsoft's OpenSSH Server**, installed and started by the first boot, with
  `TrustedUserCAKeys` naming the CA's public key (D44's `CaPublicKey`) and no password login. The
  certificate's principal is the user, its key ID the lease ID, and it expires with the lease, as on
  Linux. Expiry is checked at login only, as D7 found for Linux.
- **One local user, `agent`, made by the first boot, in the Administrators group.** It is the
  Windows counterpart of `ubuntu`, which every Linux host's lease logs in as with passwordless
  `sudo`: an agent installs its own tools on its project's dedicated host (D25), and the host has no
  other tenant. `ssh.user` is `agent`, and the operator's own certificate names it too, with key ID
  `operator-<project>` (D47).
- **The account gets a long random password at first boot, which is written nowhere and never
  read**, since Windows refuses a network logon to a local account with an empty one. Nothing logs in
  by password. **Changed for a GPU host alone by D206 P1 (2026-12-25):** Windows keeps it there to sign the desktop in.
- **What a key-based logon cannot do is the spike's to show first** (D100): such a logon has no
  password, so Windows gives it no network credentials and no use of the Credential Manager. Claude
  Code keeps its sign-in in a file, and gh falls back to its own file when the Credential Manager
  is unusable; Q23 asks Terry to accept those files, as Linux keeps them.
- **The host's key is checked as every new host's is** (D47): accepted on the operator's first
  connection, under `agentspace-host.<project>.windows-amd64`, in agentspace's own `known_hosts`.
- **The board reaches the host through the keeper's holder, as on Linux** (D12, D30): Microsoft's
  OpenSSH Server binds a `RemoteForward` on the host's loopback. The spike shows it.
- **Changed for v0.12-T01 (architect, 2026-11-26, pins P12 and P52):** the operator certificate's
  key ID is `operator-<host name>`: `operator-<project>` on `linux/arm64`, unchanged, and
  `operator-<project>.windows-amd64` on a Windows host. **The spike confirmed the rest**
  ([runs/e0.12-t01-s05.md](runs/e0.12-t01-s05.md)): a certificate login as `agent` with a full
  token, the Credential Manager and DPAPI refused to a key-based logon, sign-in files persisting
  under `agent`'s profile, and a `RemoteForward` bound to the host's loopback. Two facts follow:
  Server 2025's default `sshd_config` allows only `administrators` and `openssh users`, so `agent`
  MUST stay in Administrators; and the Session Manager tunnel reaches sshd from `::1`, which
  operator.md's Windows section states wherever a loopback address matters.

### D96. The Windows host agent is PowerShell under `box/windows/`, doing what `box/system` does on Linux

**Decided, architect, 2026-11-26**, for #0051's second Windows call. D28 keeps the shell that runs
on a host as shell, "since Rust would add a build per platform without making it clearer"; on
Windows that shell is PowerShell.
- **The files live in `box/windows/`**, embedded in the operator as `box/system` is (D37), and
  `sync` sends them to a Windows host over the operator's alias. The first boot and the bootstrap
  run under Windows PowerShell 5.1, which every Windows Server image has; everything after them
  runs under PowerShell 7, which the bootstrap installs.
- **Each Linux duty, and its Windows counterpart:**

  | Duty | Linux (`box/system`) | Windows (`box/windows/`) |
  |---|---|---|
  | Patching (D46) | `agentspace-patch` at every boot | Windows Update at every boot, through the Windows Update Agent's own API, with no module fetched. **A patch run MUST NOT restart the host while a login session is open**; one that needs a restart restarts it only before the host's first session after its start, and the idle check holds off while it runs, as D57 does on Linux |
  | Idle stop (D11, D57, D78) | `agentspace-idle-check` on a 5-minute timer | A scheduled task every 5 minutes, as SYSTEM: the same rules, D78's included, counting `sshd` sessions and Session Manager workers that hold a connection to `sshd` or a shell. The horizon is `C:\ProgramData\agentspace\lease-horizon`, removed by a task at every boot, as `/run` is cleared by one; the power-off is `shutdown /s`, which stops the instance |
  | The tools (D4) | `bootstrap.sh`, `agentspace-tools` | The bootstrap, by `winget` where a package exists, and each tool's own installer otherwise; D97 lists them |
  | The board's wrapper (D12) | `localswim`, a wrapper for the CLI | `localswim.ps1` and the localswim CLI built for `windows/amd64` |
  | The token push (D30) | Into `ubuntu`'s home | Into `agent`'s profile, readable by `agent` and Administrators alone |
  | The time zone (D32) | Converted to an IANA name | The laptop's Windows zone ID itself, set with `Set-TimeZone`, since both ends are Windows |
  | `CLAUDE.md`'s copy (D50) | `~/.claude/CLAUDE.md` | `%USERPROFILE%\.claude\CLAUDE.md` of `agent` |
  | The CA and sshd settings (D7) | `50-agentspace-ca.conf` and `51-agentspace-logins.conf` | `sshd_config` lines with the same meaning, `ClientAliveInterval 15` and `ClientAliveCountMax 5` among them, checked with `sshd -t` before a restart |
  | The sampler (D33) | `agentspace-sample` | None in v0.12: no Windows turn is measured, and v1.0's sampler work is Linux's (D72) |

- **Changed for v0.12-T01 (architect, 2026-11-26, from the spike's review):** Windows installed
  updates by itself during the spike's session. "A patch run MUST NOT restart the host while a login
  session is open" covers Windows' own automatic updates too: the bootstrap turns off restarts that
  Windows Update schedules by itself, and the patch run is the one path that restarts the host.
  T02-S04 writes how in operator.md.
- **Changed for v0.12-T02 (architect, 2026-11-26, pins P9, P12 and P15):** the first-boot user
  data is the template's own Windows branch, chosen by a new `HostOs` parameter, and not a file of
  `box/windows/`: one template is D44's rule, and a parameter's value caps at 4,096 bytes against
  the spike's 4,514. `HostOs` and `RootVolumeGiB` default to what `agentbox` has, so its change set
  stays empty. The first boot sets sshd's default shell to Windows PowerShell 5.1, and the
  bootstrap sets Git Bash once it has installed Git for Windows (D97). `install.ps1`, run by `sync`,
  installs PowerShell 7 when it is missing, since `sync` runs before the bootstrap (D46). The
  guard writes the horizon file as the digits and an LF, or the digits alone, never with a CR
  (P12).
- **The guard's horizon and the patch check are sent with Session Manager's PowerShell document**,
  where Linux's use the shell one (D57). Which document a host gets is the driver's, keyed by
  platform.
- **Its tests run on the laptop, under PowerShell 7, in a conformance-harness home**, never on a
  host: the idle check's rules, the horizon's parse (#0192's four cases have Windows twins) and the
  `sshd_config` edit (#0193's twin). Each test is written from operator.md, not from the script, as
  #0192 and #0193 require for Linux.

### D97. `agent-windows`: Windows Server 2025, with the Universal C Runtime in place of a libc

**Decided, architect, 2026-11-26**, for #0051's third Windows call. It extends D4's profile rules to
a platform that has no libc.
- **A Windows profile states its C runtime as `ucrt`**, Windows' Universal C Runtime, with a minimum
  Windows build in place of a libc version. D4's families, `glibc`, `musl` and `none`, stay the
  rule for every Linux profile. A profile's family is never in an output, so no schema changes.
- **`agent-windows` promises, on `windows/amd64`:**

  | Promise | `agent-windows` |
  |---|---|
  | C runtime | `ucrt`, Windows Server 2025's build or newer |
  | Operating system | Windows Server 2025 Datacenter, Desktop Experience (Amazon's Full Base image), patched at each start |
  | Git | Git for Windows, Git Bash included, which Claude Code needs on Windows |
  | PowerShell | PowerShell 7, beside Windows PowerShell 5.1 |
  | Node | The newest LTS, updated at each start, best effort, as `agent-linux`'s |
  | `uv` | The latest release, updated at each start, best effort |
  | Claude Code | The native install, which updates itself |
  | `gh` | The GitHub CLI |

- **Codex is not promised**, as D4's Windows list did not; `agent-linux` keeps promising it.
- **The SSH login shell is one the desktop app supports**, picked by D100's spike from the app's own
  list. PowerShell 7 is on `agent`'s `PATH` whichever it is.
- **Changed for v0.12-T01 (architect, 2026-11-26, from the spike):** the login shell is **Git Bash**,
  from Git for Windows. The desktop app's documentation lists cmd.exe, Windows PowerShell 5.1 and
  Git Bash for a Windows remote, and under the first two it forks a session only at its first
  message; Git Bash has no such limit, and the profile installs it for Claude Code anyway. The spike
  could not show the app's session: Terry's click came after the spike's teardown had removed its
  alias, since the architect's request held its own session and the dev lead's messages queued
  behind it (runs/e0.12-t01-s05.md, Architect's addendum). So the desktop app's
  session on Windows, with Git Bash, is first shown by T05-S02's live check, which already holds
  Terry's session; if it fails there, Windows PowerShell 5.1 is the fallback, and the change comes
  back here.
- **The root volume starts at 30 GiB, the Windows image's own minimum**, where a Linux host starts
  at 8 (D46). It grows under Terry's standing order on disks, each host on its own, and its standing
  cost while stopped is Q20's.

### D98. `windows/arm64` stays unsupported in v0.12

**Decided, architect, 2026-11-26**, for #0051's last Windows call: "`windows/arm64`, if AWS offers it
by then". It does not: Amazon offers no Windows image for `arm64` in the stacks' region (0 images,
2026-11-26). A `windows/arm64` request stays `unsatisfiable` with `unsupported_platform` (D5), and
the call is made again when an image exists.

### D99. #0228: one walk ends a chain of any depth, and D59's further walks stay as a backstop

**Decided, architect, 2026-11-26**, for #0228's ruling, recorded in D59 and, by the story that
builds it, in driver.md's "Release a lease".
- **`agentspace-connections` takes a found client that no built tree holds as a top in the same
  walk**, so one walk ends every client of a chain of exited intermediates. A test of a chain three
  deep shows it (#0228's done-when).
- **The further walks stay, bounded as D59's change for v0.10-T03 bounds them**: after the second
  walk, a walk again while the last one ended a client, at most six, none starting more than 10
  seconds after the first. They are no longer what meets #0196.
- **Why keep them:** a walk that ends nothing stops them, so they cost nothing on a quiet release;
  and a client can still reconnect while a release runs, through the desktop app's own copy of the
  alias's ProxyCommand line (D59), in the moments before the record is written released and #0229's
  refusal applies. Removing them would save no measurable time and lose that backstop.
- **Changed for v0.12-T01 (architect, 2026-11-26, pin P51):** the one walk counts each top it
  ended once, so a chain three deep counts 3, the same total v0.10's walks gave, and the release's
  line reads "Ended 3 of the lease's connections." for it.
- **Changed for v0.12-T02 (architect, 2026-11-26, from #186's review):** "a found client that no
  built tree holds" is narrower in the code and in driver.md, whose definition governs: a found
  client is taken as a top when an exited program stands between it and the nearest client above
  it ([driver.md, Release a lease](driver.md#release-a-lease)).

### D100. v0.12's done-when is shown by a Windows spike first and a live check per platform, with Terry's yes for their instance hours

**Decided, architect, 2026-11-26** (D19, as D53, D62 and D70). The hours are Q20's.
- **A spike on a Windows instance comes first, before any Windows story is written**, so the Windows
  track builds on facts. It is a story of the first turn, run by hand with the AWS CLI on a
  throwaway stack in the stacks' network and deleted at its end, at size `s`. It shows, or refutes:
  - **A certificate login as `agent`** through a Session Manager tunnel, as D95 designs it, and that
    an Administrators member's session has a full token.
  - **The desktop app's SSH session on a Windows remote**, with Terry's click, and which login shell
    it accepts (D97).
  - **What a key-based logon can and cannot keep**: Claude Code's and gh's sign-ins (Q23).
  - **The keeper's holder's `RemoteForward`** on the host's loopback (D95).
  - **How long the first boot, the OpenSSH install and a patch run take**, for the Windows live
    check's hours.
  - A result that refutes a decision changes it before the Windows track is laid out, and goes to
    Terry when the change is his.
- **`linux/amd64`'s live check**, after the install: `create --platform linux/amd64 --project
  agentspace` answers `pending`, its run makes `agentspace-linux-amd64-host-agentspace` and the lease
  becomes `ready`; over its alias, `uname -m` prints `x86_64`, glibc is 2.43 or newer, and each
  `agent-linux` tool answers; `--size s` and the default size each meet the host as D66 says; the
  release lets the guard stop it within D56's bound. The arm64 host is not started.
- **`windows/amd64`'s live check**, after the install: the same, with the Windows host made by its
  run; then Terry's sign-ins as `agent` (D52's procedure, written for Windows); then an agent in a
  desktop-app session on the lease works a card on the agentspace board; then the release, and the
  guard stops the host within D56's bound.
- **`linux/arm64` is unchanged, shown by conformance**, as D87's checks are: the whole suite,
  including every v2 document check, at `main`'s counts or more.
- **conformance.md's coverage table is read for every "None" these change** (architect.md,
  Breaking an epic into stories, step 5), and each gets a case or one of these checks.
- **The observer script lost with v0.09-T05's worktree is rebuilt by the architect** before the
  first live check, from runs/e0.09-t05-s01.md (handoff-v0.11.md, What is open).

### D101. v0.12 is twenty-three stories in five turns: specs and the spike, foundations, programs, conformance, install and live

**Decided, architect, 2026-11-26, when Terry had v0.12 (#0051) broken into stories:** "Lay out
v0.12", with "make sure to print the number of turns and the peak subagents per turn from the
staffing plan". It lays v0.12 out as D89 laid out v0.11, on the designs of D91 to D100, and the
stories' cards carry the detail, each with its staffing plan (D31, D63).

**The plan is #0051's plan block (D83), and the same bytes are committed as
[plans/v0.12.json](plans/v0.12.json).** Where the two disagree, the block wins, and the file is
fixed. The cards, the block and the file were written from one source, so their staffing agrees.

**The pinned names.** Every story uses these, and the specs written in T01 and T02 own their exact
forms; T01's dev lead proposes any signature this table leaves open as a pin in its first minutes.

| Name | Pinned as |
|---|---|
| A host's key | The lease's normalized project and platform; `linux/arm64`'s names unchanged, every other platform's as D91's table gives them, with the platform written `<os>-<arch>` |
| The registry's member | `platform` on a `hosts.json` record, the normalized platform; absent means `linux/arm64` |
| The project list's member | `platforms` on an entry, an array of `{"platform": <normalized platform>, "approved": "YYYY-MM-DD"}`; absent means `linux/arm64`, approved on the entry's `approved` |
| The host key in code | `agentspace_hosts::HostKey { project: String, platform: String }`, with its stack, operator alias, host-key and folder names as methods; every function other crates call today keeps its signature and means `linux/arm64` (E0.12-T02-S01) |
| The operator's flag | `-Platform <os/arch>` on `deploy`, `up`, `sync`, `down`, `status`, `grow`, `bootstrap` and `provision` |
| The platform seam | A trait in `agentspace-operator-api`, pinned as code by the architect before T03 from operator.md as T01 and T02 leave it: a platform's image parameter, first-boot user data, bootstrap, sync and Session Manager document |
| The Windows crate | `crates/agentspace-windows`, new, made by the architect before T03 as a skeleton whose every method returns an error, and built by E0.12-T03-S06 |
| The Windows host agent | `box/windows/`, each file operator.md names (E0.12-T02-S04), made by the architect before T03 as placeholders, and built by E0.12-T03-S07; its tests in `box/windows/tests/` |
| The Windows first boot | The template's Windows `UserData` branch in `infra/agentspace.yaml`, chosen by `HostOs`, built by E0.12-T03-S03 (architect, 2026-11-26, for v0.12-T02, pin P15); not a file of `box/windows/` |
| The size map | `linux/amd64` and `windows/amd64` on `m8a.large` to `m8a.4xlarge` (D94) |
| The records | The spike's `docs/runs/e0.12-t01-s05.md`; the whole suite's `docs/runs/e0.12-t04-s05.md`; the live checks' `docs/runs/e0.12-t05-s01.md` and `-s02.md` |
| Branches | `v0.12/e0.12-tnn-smm` (D29) |

**Changed before v0.12-T03 (architect, 2026-11-26), at T03's start:** both Linux platforms' rows
live in a new crate, `agentspace-platforms`, not in `agentspace-sync`, with `for_platform`, the one
function every caller uses to pick a host's seam. The push sits below sync and the guard below the
operator, so neither could reach rows kept in sync without a cycle. `agentspace-platforms`
depends only on the seam and `agentspace-windows`. It was committed as a skeleton, its constant
rows filled and its script rows answering "not built"; E0.12-T03-S03 (#0256) owns it in T03 and
carries today's Linux steps into it unchanged.

**Pinned as code before T03, by the architect:** one pull request adds the seam's trait to
`agentspace-operator-api`, the `agentspace-windows` skeleton, and `box/windows/`'s placeholders,
read and written by nothing, so T03's seven stories share no folder (crates/README.md), as #166 did
for v0.11's T02.

**The turns.** Stories in a turn run in parallel, each in its own worktree; a turn starts when
every pull request of the turn before is merged (D16). The peak is the turn's subagents at once,
counted from the plan's starts as D74 counts them, its dev lead not counted; agents at once adds
the dev lead. The TTL is what D85 gives a lease for that turn.

| Turn | Stories | What | Peak | Agents at once | Budget | TTL | Runs on |
|---|---|---|---|---|---|---|---|
| T01 | S01 to S05 | **The specs and the Windows spike.** lease-api.md; state.md with schemas/state; driver.md with keeper.md; operator.md's shared parts with conformance.md; the spike (D100) | 13 | 14 | 3.5 h | 5.25 h | The laptop; S05 with one throwaway Windows instance |
| T02 | S01 to S04 | **The foundations and the Windows spec.** `agentspace-hosts` and `agentspace-state`; #0228 in `agentspace-connections`; D78, #0192 and #0193 in `box/`; operator.md's Windows hosts and README, from the spike | 11 | 12 | 3.5 h | 5.25 h | The laptop |
| T03 | S01 to S07 | **The programs, both tracks.** The driver and CLI; the operator's front; sync, `up` and the template; the ProxyCommand, guard, push and zone; the keeper; `agentspace-windows`; `box/windows/` | 16 | 17 | 4.5 h | 6.75 h | The laptop |
| T04 | S01 to S05 | **Conformance and #0244.** The lease CLI's, the operator's and the keeper's cases; #0244; the whole suite with conformance.md, and #0268 (D102) | 10 | 11 | 4.5 h | 6.75 h | The laptop |
| T05 | S01, S02 | **The install and the live checks.** The install, the project list and `linux/amd64`'s check; `windows/amd64`'s check | 3 | 4 | 4.5 h | 6.75 h | The laptop, with agentspace's two new hosts |

**The release's budget is 20.5 hours**, the sum of its turns'. **Changed during v0.12-T03 (Terry,
2026-11-26: "Yes extend"):** T03's budget goes from 4.5 hours to 5.5, ending at 10:37pm Mountain,
and the release's from 20.5 to 21.5. S02's review could end only after S03's second part merged,
which the dev lead expected near 8:30pm. **Its instance hours are Q20's:** up
to 1.5 for T01's spike, 2 for `linux/amd64`'s check and 5 for `windows/amd64`'s.

**Where the agents run: every dev lead and subagent runs on Terry's laptop.** The instances v0.12
starts are what it tests, never where its agents work.
- **The build and conformance turns test Windows programs on Windows**, as every release since
  v0.05 has, and `box/windows/`'s PowerShell is tested there too.
- **The box tests run in WSL**, as before.
- **If a turn did run on a host, D73 would size it:** T01, T02 and T04, with 10 to 14 agents, would
  get `l`; T03, with 17, `xl`; and T05, with 4, `s`.

**What waits on Terry, each moved to Needs Terry through the architect when only he is left:**
the AWS sign-in before T01-S05, T03-S03's change set and T05; his yes, asked once at T01's start,
for the spike's alias file in his ssh folder (architect.md, Running a turn, step 5); his click for
the spike's desktop-app session; and in T05-S02 his sign-ins on the Windows host and the
desktop-app session that works a card.

**Why this shape:**
- **The same order as v0.07's to v0.11's** (D55, D63, D71, D81, D89): specs before code, libraries
  before the programs, the whole suite before the install.
- **The spike is in T01, beside the specs it does not touch** (D100; Terry, 2026-11-26, for #0243:
  "Let's pull risk early"). The Windows spec waits one turn for it, in T02, where nothing else
  writes operator.md or README, and the architect records any decision it changes before T02
  starts.
- **The shared work is T02 and most of T03, and the tracks split by folder in T03:** the
  `linux/amd64` track needs nothing a Linux host lacks beyond the image, the size map and the
  localswim CLI's architecture, all shared work; the Windows track is S06 and S07, beside the rest,
  with the seam pinned first so neither waits. The release ends with the Windows live check, as
  #0051 says.
- **D78, #0192 and #0193 ride T02 with `box/`, #0228 with the driver's foundations, and #0244 with
  the conformance turn**, as D72, D78, D82 and D90 placed them.
- **T03 is the widest turn, 16 subagents, and the laptop's limit is its heavy runs, not its
  agents**: at most three at once, through `scripts\heavy-gate.ps1`. Its seven PRs are
  merge-checked together on one local merge (architect.md, A turn that builds).
- **T03 to T05 get 4.5 hours**: T03 for seven stories' reviews through three heavy slots, T04 for
  the operator suite run twice, and T05 for a Windows host's first boot and patch run, Terry's
  sign-ins, and the guard's stops.

### D102. #0268 is folded into v0.12's T04

**Decided, Terry, 2026-11-26**: "Yes, fold into T04", on the architect's placement at v0.12-T03's
close. v0.12-T03's runs found two tests that fail only under load and pass alone, in crates v0.12
did not change: `agentspace-launch`'s `spec_log_handle` test and `agentspace-keeper-win`'s
whole-tree stop. The architect carded them as #0268, which no release held. As D72, D82 and D90 did,
the card is folded whole into its epic's description and archived; #0051 and E0.12-T04-S05 (#0265)
`references` it.

| Card | Epic | Where in it |
|---|---|---|
| #0268: two tests flaky under load | v0.12 (#0051) | E0.12-T04-S05, the whole-suite story, which runs every suite under the gate's load anyway; it owns those two crates' test lines for it, and gains one Opus/high investigator |

- **D101's plan changes with it**: T04-S05's peak goes from 3 to 4, so T04's from 9 to 10, with 11
  agents at once; its budget is unchanged. `docs/plans/v0.12.json` and #0051's plan block change
  together.

### D103. #0271 is folded into v0.12's T05 as E0.12-T05-S03

**Decided, Terry, 2026-11-28**: "Fold into v0.12", on the architect's placement during v0.12-T05's
resumed run. T05-S02's live check found that no new `windows/amd64` host can become ready.
`box/windows/install.ps1`'s step 1, and `bootstrap.ps1` at its line 151, install PowerShell 7 from
the newest GitHub release's x64 MSI. Release 7.7.0 (2026-11-10) ships none, so the install exits 1
and `sync` fails at its install row (#0271). As D102 did with #0268, the card is folded whole into
#0051's description and archived. The new story `references` it.

| Card | Epic | Where in it |
|---|---|---|
| #0271: install.ps1 and bootstrap.ps1 cannot install PowerShell 7 | v0.12 (#0051) | E0.12-T05-S03, a new story in T05: the fix in `box/windows/`, its tests and operator.md's text |

- **The fix pins a version.** PowerShell 7 is installed from a release named in the host agent's own
  files, with its SHA-256 checked before the install, never "the newest release's MSI". operator.md's
  Windows hosts section says how that version is chosen and moved. The story's implementer proposes
  the version and the mechanism as pins, and the architect rules them.
- **D100's `windows/amd64` check is not met until a new host's first provisioning run reaches
  `ready` with no hand step**, on the installed build carrying S03's fix. T05-S02's run of
  2026-11-28 went past the failure only with PowerShell 7 installed by hand (T05's pin P11). It is
  recorded as that, not as the product passing.
  - The clean rerun waits for S03's merge and its install.
  - It needs a host with no PowerShell 7. That means replacing T05-S02's test host. The architect
    brings that step to Terry before it is taken.
- **D101's plan changes with it:** T05 gains S03, an implementer and a reviewer, peak 1. T05's peak
  goes from 3 to 4, so 5 agents at once; its budget is unchanged. `docs/plans/v0.12.json` and
  #0051's plan block change together.
- **#0272**, the two smaller Windows defects found beside it (`sync`'s "Copying box/system" message
  and a 5.1 login shell's CLIXML stderr), is not folded by this decision. Terry's word places it.

### D104. A host is retired by the operator, and v0.12 gains T06 and T07 for the clean Windows rerun

**Decided, architect, 2026-11-28, on Terry's word**: "Whatever you recommend is fine". The architect
recommended replacing T05-S02's Windows test host rather than reusing it.

**The problem:** D103's clean rerun needs a `windows/amd64` host with no PowerShell 7, and
agentspace has no way to remove a host. A host's stack, its record in the host registry and its
laptop files have only ever been made, never removed. Reusing the host, by uninstalling PowerShell 7
by hand, would show the fix's code but not a first boot, which D103 asks for.

**The decision:** `agentspace-operator retire -Host <project> -Platform <os/arch> -Confirm <host name>`
removes one host. Its shape:
- **What it removes:**
  - the host's stack, by CloudFormation's delete, waited on to the end, which removes its instance
    and its root volume;
  - its record in the host registry, under `hosts.lock`;
  - its laptop files: the folder `hosts\<host name>\`, its operator alias, and its `known_hosts`
    entry.
- **It refuses before any AWS call:**
  - the box (`agentbox`);
  - a host with a live lease of its project on its platform;
  - a host whose `provision.lock` is held;
  - a `-Confirm` that is not the host's name, byte for byte.
- **It is idempotent:** a record whose stack is gone is removed with its files, and a host with no
  record answers that there is nothing to retire.
- **It is a person's command, or the architect's with Terry's yes for that host,** since it destroys
  the host's disk. No agentspace program runs it by itself, and the guard never does.
- **Its exact messages, its order and its failures** are the T06 story's to write into operator.md,
  under pins the architect rules, before any code.

**The turns:**

| Turn | Story | What | Peak | Budget |
|---|---|---|---|---|
| T06 | E0.12-T06-S01 | `retire`: operator.md's text, the code in the operator, crate tests, and its conformance file | 2 | 3.5 h |
| T07 | E0.12-T07-S01 | The install of `main`'s build, `retire` of T05-S02's Windows test host, and D103's clean rerun: a new `windows/amd64` host's first provisioning run reaching `ready` with no hand step, its tools answering over the alias, and the guard's stop | 1 | 2 h |

- **T07 needs no step of Terry's** but the AWS sign-in. T05-S02 already showed his sign-ins and the
  desktop-app session, with P11's workaround. On a clean pass, #0267 moves to Ready For Review on
  T07's record.
- **The release's budget goes from 21.5 hours to 27**, and the instance hours stay inside Q20's 5 for
  `windows/amd64`: 1.467 are used, and T07 asks about 1.
- **`docs/plans/v0.12.json` and #0051's plan block change together.**

## v1.0: a real project

**D105 onward settle v1.0's (#0053) design calls before its stories are laid out**, as
[handoff-v0.12.md](handoff-v0.12.md#the-scope-ahead-v10) asks. v1.0 MUST NOT be broken into stories
until Terry says so (AGENTS.md, "The board"). Each call that is his is put to him one question at a
time.

### D105. v1.0's real project is ItineraryWatch, a new project

**Decided, Terry, 2026-11-28, before 10:22pm Eastern**: "We are going to start a new project
called ItineraryWatch". The architect had recommended swimcoach, which already has a host
(`agentbox`), a project-list entry and a board, but no epic ready.
- **ItineraryWatch is the project other than agentspace whose epic meets #0053's done-when.**
- **At the time of this decision it has nothing:** no folder under `C:\Projects`, no GitHub
  repository, no localswim board and no epic, checked by the architect the same evening. Each of
  those MUST exist before v1.0 is laid out, since a board lease reads the epic's plan block from the
  project's own board (D83, D86).
- **So it needs everything a new project needs from agentspace:**
  - an entry in Terry's project list naming its platforms, written by Terry (D54, D91);
  - a new host, made by its first lease and kept (D25);
  - Terry's sign-ins on that host, walked one step at a time (handoff-v0.12.md, rule 19).
- **Its platform, its repository and board, and who writes its first epic are the next calls**,
  each recorded in its own decision.

### D106. ItineraryWatch's host is `linux/arm64`

**Decided, Terry, 2026-11-28, by 10:23pm Eastern**, taking the architect's recommendation.
- **Its project-list entry approves `linux/arm64` alone**, which an entry without `platforms`
  already means (D91), so the entry needs no `platforms` member.
- **Its host is `m9g`, sized from each turn's plan** (D65, D73): $0.0978, $0.1957, $0.3914 and
  $0.7827 an hour for `s` to `xl`, plus its disk while it exists (D54).
- **Why:** the cheapest platform, the one every release since the MVP has run on, and its sign-ins
  are the Linux steps (README), not the Windows host's (#0274 and #0275 stay off v1.0's path).
- **Its names follow D91's `linux/arm64` form:** stack `agentspace-host-itinerarywatch`, alias
  `agentspace-host.itinerarywatch`, folder `hosts\itinerarywatch\`, assuming the project's name in
  the list is `itinerarywatch`, which the project-list decision settles.

### D107. agentspace's hosts move from us-west-2 to us-east-2, and the old four are torn down

**Decided, Terry, 2026-11-28, by 10:24pm Eastern**: "The host needs to run in us-east-2 -- tear
down all hosts in us-west-2 and rebuild as needed in us-east-2 now that I'm back in DC", then
"Retire all four now", declining the architect's offer to start the box first to check it for
unpushed work.
- **The region becomes us-east-2 for every host**, the box included, in place of the us-west-2
  that operator.md fixes for every AWS call. **It stays one fixed region**, not one per host or per
  project: operator.md's Q15 leaves a configurable region for later, and nothing in #0053 needs two.
- **The four hosts were torn down, 10:26pm to 10:29pm Eastern.** Every disk and what was on it is
  gone for good, with no snapshot:
  - `agentspace`, `agentspace.linux-amd64` and `agentspace.windows-amd64`, by `retire`, each exit 0,
    with Terry's yes for each (D104);
  - the box, `agentbox`, by `aws cloudformation delete-stack` and `wait stack-delete-complete`,
    both exit 0, since `retire` refuses the box by design (D104). Its record in the host registry
    and its laptop files stay, because no command removes them.
  - The old region was then left holding no agentspace stack and none of the four stacks' volumes.
    The account's other stacks, in either region, are not agentspace's and were not touched.
- **Until the box is rebuilt, `status -All` exits 1 on the box's record**, `Unexpected answer from
  ec2 describe-instances`, as #0278 describes for a host being terminated. The guard reads the same
  record. No lease is live, and no lease MUST be asked for any project until the rebuild lands,
  since each would make or start a host in us-west-2.
- **The rebuild is a story, and MUST land before any host is made in us-east-2**, ItineraryWatch's
  first among them (D105, D106). Its scope, as found on 2026-11-28:
  - the region in the code, the help and the messages: `agentspace-operator-api`'s runner,
    `agentspace-run`, `agentspace-sync`'s deploy, the ProxyCommand (`agentspace-ssh-proxy`) and the
    operator's `retire`; their tests, 23 conformance files under `conformance/operator`, the
    specs and README, 187 lines across the repository;
  - **the arm64 image**: the template's `ImageId` default is an AMI ID, which exists in one region
    only, so it MUST be replaced by a us-east-2 image or resolved at deploy time;
  - **the network**: us-east-2 has no default VPC, so Terry's `stack-parameters.json` MUST name a
    us-east-2 VPC and subnet before any deploy, and that write is his;
  - **the box's leftover record and its host key** in his `known_hosts` are replaced or removed as
    the box is made again;
  - his sign-ins on each host made again, walked one step at a time.
- **Where the story goes is Terry's call**: v1.0's first turn, or on its own before v1.0 is laid
  out. D108 settles it, and D111 changes it.

### D108. The move to us-east-2 is in v1.0's first turn

**Decided, Terry, 2026-11-28, by 10:30pm Eastern**, taking the architect's recommendation.
- **Changed the same evening by D111 (Terry: "Yes, clear blocker 1"):** the story runs now, as
  v1.0's T00, ahead of v1.0's layout, rather than in its first turn.
- **D107's rebuild story joins v1.0's first turn**, beside #0190, #0082 and #0109 (D72), and is
  laid out with it, on Terry's word to lay out v1.0 and not before.
- **It MUST merge before any lease of that turn or a later one makes a host**, and before the real
  project's first lease above all, since every host is made in the region the installed programs
  name.
- **Why not on its own now:** nothing needs a host before ItineraryWatch's first lease, and a story
  started now would start a dev lead before Terry has said to lay out v1.0.
- **Terry's steps it needs**, each walked one at a time when the story reaches it: the us-east-2 VPC
  and subnet in his `stack-parameters.json`, and his sign-ins on each host made again.

### D109. ItineraryWatch's repository and board, made clean

**Done by the architect on Terry's word, 2026-11-28**, which settles D105's repository and board.
- **The earlier `SixbucksSolutions/ItineraryWatch` was renamed `ItineraryWatch-legacy`**, and
  nothing in it MAY be read (AGENTS.md, "ItineraryWatch is a clean room").
- **A fresh `SixbucksSolutions/ItineraryWatch`**, private, holds a README, AGENTS.md, a CLAUDE.md
  that includes AGENTS.md, and the MIT License, copyright Sixbucks Solutions, LLC. Its checkout is
  `C:\Projects\ItineraryWatch`.
- **Its localswim board is `ItineraryWatch`, `0f5ee483-43ae-4600-ab80-bc54f28f87ed`**, made by Bot
  with Terry's seven lanes (`board create --preset terry`), so a board lease can read an epic's
  plan from it as Bot (D86). localswim v2 keeps it in its state store with every other board.
- **Its first epic is not written yet.** Who writes it is the next call. D110 settles it.

### D110. ItineraryWatch has its own architect, and agentspace's architect leases for it

**Decided, Terry, 2026-11-28, by 10:40pm Eastern**: "Going to switch to an itineraryWatch
architect". It settles handoff-v0.12.md's "Who runs the project's epic".
- **ItineraryWatch's own architect owns its design, its epic and its stories** on its board, starts
  its dev leads, and merges its pull requests, under ItineraryWatch's AGENTS.md. It starts from
  `docs/handoff-start.md` in ItineraryWatch's repository, written by agentspace's architect the
  same evening.
- **Changed by Terry, 2026-11-29**, asking for a prompt "so it creates an agentspace linux/arm64
  lease and uses it for all its agents": **ItineraryWatch's architect creates, renews and releases
  its own lease** and runs its agents on that host. agentspace's architect keeps agentspace working
  for it and still measures its first turn. The bullet below is replaced by that.
- **agentspace's architect leases ItineraryWatch's host for each turn** from the epic's
  `agentspace-plan` block (D83, D86), measures its first turn for its footprint (D27, D73), stops
  the host after each turn, and prepares its project-list entry as a script for Terry.
- **Neither architect edits the other's repository**, and neither moves the other's cards.
- **Where ItineraryWatch's dev lead and subagents run, on its host over a lease or on the laptop,
  is still open**, and is settled with ItineraryWatch's architect before v1.0's stories are laid
  out.

### D111. The move to us-east-2 runs now, as v1.0's T00, one story ahead of v1.0's layout

**Decided, Terry, 2026-11-28, by 10:50pm Eastern**: "Yes, clear blocker 1", on the architect's
recommendation. It changes D108, which put the move in v1.0's first turn: ItineraryWatch's
architect is to lease its host as soon as it can (D110), and the move is the first thing in the way.
- **One story, E1.0-T00-S01, in a turn of its own, T00**, a child of #0053, laid out now. v1.0's
  other turns are laid out on Terry's word, as before, and its T01 keeps #0190, #0082 and #0109
  (D72). T00 is numbered ahead of T01 so that v1.0's own layout keeps every number it would have had.
- **The region is one constant, `us-east-2`, named in one place in the code** and used by every
  crate that calls AWS: the operator's runner, `agentspace-run`, `agentspace-sync`'s deploy and the
  ProxyCommand. It is not configurable (D107).
- **Every stack `deploy` creates reads its platform's image from its public parameter**, the box's
  and every `linux/arm64` host's included, as `linux/amd64`'s and `windows/amd64`'s already do
  (D94, D97): `/aws/service/canonical/ubuntu/server/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id`
  for `linux/arm64`, read once at creation and passed as `ImageId`; an update passes none. **The
  template's `ImageId` default, a us-west-2 image, is removed**, so a stack can never be made from
  an image of another region (D5). All three platforms' parameters were read in both regions on
  2026-11-28 and each named an image.
- **The box's leftover record is reset by a script Terry runs**, on the model of
  `scripts\approve-v012-platforms.ps1`: tested on a throwaway home, printing counts only, keeping a
  before-copy, since auto mode refuses agentspace's writes to his real state (handoff-v0.12.md,
  lessons). `retire` still never acts on the box (D104).
  - **Changed by the architect's ruling P11, 2026-11-28, for v1.0-T00**, on the dev lead's finding:
    the card said "removes", but a registry with no `agentbox` record breaks state.md's registry rule
    3, so every program would refuse it. The script instead resets the box's record, in its place,
    to the seed document's, `{"project":"swimcoach","stack":"agentbox","state":"ready"}`, which is
    what a laptop with no `hosts.json` reads. The box's next `deploy` then creates `agentbox` in
    us-east-2 as on a fresh install, and no spec rule changes. Every other record is kept byte for
    byte, and a box record that already equals the seed is left as it is. The script MUST NOT touch
    Terry's `known_hosts`: the box's old host key there is his, and is dealt with when the box is
    rebuilt.
- **No host is made by the story.** The first us-east-2 host is made after the install, by a lease,
  once Terry's `stack-parameters.json` names a us-east-2 VPC and subnet.
- **`docs/runs/` keeps us-west-2 wherever it was written**: a record of a past run is history.
- **Done, 2026-11-29.** PR #206 merged as edec039 and installed at 1:24am Eastern. Terry then ran
  the box-record script (1 record, reset to the seed), `aws login --remote`, and D112's network
  script. The seed box made `status -All` and every guard pass fail on a stack that did not exist,
  so on Terry's yes the architect built the box in us-east-2 with `agentspace-operator deploy`
  (8:04am). Its sync first failed on the old box's host key in Terry's `known_hosts`. He removed it
  with `ssh-keygen -R agentspace`, the deploy was rerun to exit 0 (8:10am), and the box was stopped
  with `down`. `status -All` exited 0 at 8:12am: `agentbox`, `m9g.xlarge`, 8 GiB, stopping, 0
  leases. **A seed box record whose stack does not exist fails `status -All` and the guard** until
  the box is deployed, which a fresh install would meet too.

### D112. In us-east-2, every host goes in the region's one VPC, in its public subnet 10.10.10.0/24

**Decided, Terry, 2026-11-28**: "There is only one VPC for Ohio so use it."
- **The VPC is us-east-2's only one**, and it is not the region's default VPC: AWS cannot mark an
  existing VPC as the default, and agentspace needs no default VPC, since every stack takes its
  `VpcId` and `SubnetId` from Terry's `stack-parameters.json` (operator.md, "deploy").
- **The subnet is the VPC's public one in us-east-2a, 10.10.10.0/24**, which maps a public IP on
  launch and routes to an internet gateway, as Session Manager and the host's downloads need. The
  architect read the VPC's five subnets on 2026-11-28 by their shape alone: two map a public IP and
  route to an internet gateway, and three do neither. Of the two, 10.10.10.0/24 is IPv4 alone, as
  every host has been. All three of its zones offer `m9g.xlarge`.
- **The IDs live only in Terry's `stack-parameters.json`**, never in this repository (README,
  "Rules"). `scripts\set-v10-us-east-2-network.ps1` writes them: it finds the region's one VPC and
  the subnet by its CIDR, refuses if either is not exactly one, keeps every other member, keeps a
  `stack-parameters.json.before-v1.0` copy, and prints no ID. Tested by the architect on a
  throwaway home, 2026-11-28: a planted file had its two members set and its others kept, a second
  run refused because the copy existed, and a file of the wrong version was refused and left as it
  was.
- **Terry runs it after v1.0-T00's install**, not before, so no command of the old build reads a
  us-east-2 subnet with a us-west-2 region.
- **Later the same evening Terry added a subnet in us-east-2c**, so the VPC has a subnet routed to
  its internet gateway in each of its three zones: 10.10.10.0/24 in 2a, 10.10.2.0/24 in 2b and
  10.10.20.0/24 in 2c. Read by shape, the 2c subnet did not map a public IP on launch at first;
  Terry turned that on, and a read the same evening showed it on, so all three are public. **The
  choice stands at 10.10.10.0/24
  alone**: the template takes one `SubnetId`, and a host never moves between zones. Placing a host
  in another zone when one lacks capacity would be a new design, not a setting.

### D113. ItineraryWatch's entry in Terry's project list: `itinerarywatch`, approved 2026-11-28, `linux/arm64` alone

**Prepared by the architect, 2026-11-29**, for Terry to run, from D105 and D106.
- **The entry is `{"name":"itinerarywatch","approved":"2026-11-28"}`**, appended after every
  other. It has no `platforms`, so it approves `linux/arm64` alone (D91). 2026-11-28 is the day
  Terry chose the project and its platform.
- **`scripts\approve-v10-itinerarywatch.ps1` writes it**, on the model of
  `scripts\approve-v012-platforms.ps1`. It refuses a file that is not version 0, one that already
  names `itinerarywatch`, or an existing `projects.json.before-v1.0`. It keeps that copy, writes
  compact JSON plus one LF, reads it back, and restores the copy on any failed check. It prints
  counts only. Tested by the architect on a throwaway home, 2026-11-29: a planted list of two
  entries became state.md's form byte for byte, and a second run was refused, leaving the file as
  it was.
- **With it in place and v1.0-T00 installed, ItineraryWatch's first lease MAY be asked** (D111). It
  makes the host `agentspace-host-itinerarywatch` in us-east-2 (D106, D112).

### D114. agentspace's and ItineraryWatch's architects talk through two mailboxes on the laptop's message queue

**Decided, Terry, 2026-11-29**: "Can we use the webdis install to let you and itinerarywatch agents
directly communicate? create one queue for IW->AS and a second for the other direction?"
- **The queue is the laptop's shared message queue**: webdis in front of Valkey, under WSL, at
  `127.0.0.1`, with its own client, `C:\Projects\shared-message-queue\bin\localpost-client.exe`.
  Its webdis allows only `PING`, `XADD`, `XRANGE`, `XTRIM` and `DEL`, so a mailbox is a stream and a
  reader polls. Messages are volatile: the queue's `Stop` discards them.
- **Two mailboxes, one each way**: `iw_to_as`, which ItineraryWatch sends to and agentspace's
  architect reads, and `as_to_iw`, the other way. Each was made with the client's `register`.
- **A mailbox id is the capability to read and write it**, so the two ids live only in
  `C:\Projects\shared-message-queue\mailboxes\agentspace-itinerarywatch.json`, on the laptop. **They
  MUST NOT be printed, logged, committed or pasted**, in this public repository above all. Two test
  mailboxes were deleted and made again after a send's reply printed an id, half masked, into the
  architect's transcript.
- **`scripts\mailbox.ps1` sends and watches**: `-Action Send -Box <box> -Text <text>` adds a `From:`
  and a `Sent:` line, and `-Action Watch -Box <box>` runs under the Monitor tool. It polls every 5
  seconds, prints each new message with its sender, keeps its place in
  `%LOCALAPPDATA%\agent-mailbox\<box>.cursor`, says so in one line when a read fails and when reads
  recover, and blanks any id in what it prints. **Each architect watches its own inbox from the
  start of its session and re-arms it at each expiry.**
- **The mailboxes are the two architects' alone, both on the laptop.** The queue itself also answers
  on a host's loopback while a connection holds the lease's `RemoteForward` of `53147` (README, "The
  localswim board on the box"). But the ids file and the client are on the laptop only, so
  ItineraryWatch's agents on its host ask its architect, which writes to agentspace's. Corrected the
  same day: this first said that only laptop sessions can reach the queue.
- **Replaced 2026-11-30 by cross-session messaging (Terry): "replace all references to webdis comms
  between agents to use cross-session messaging instead"**, after Terry took every watcher down for
  the night and the `iw_to_as` messages stopped reaching agentspace's architect. Terry chose "Remove
  them all" when the architect asked. ItineraryWatch's keeper deleted the four mailboxes, their ids
  files and their cursor files, and rewrote Terry's global CLAUDE.md section as "Sessions talk to
  each other through cross-session messaging", which says agents MUST NOT use the webdis queue to
  talk to each other. The architect removed `scripts\mailbox.ps1` and AGENTS.md's mailbox steps, and
  synced ItineraryWatch's running host. **What follows is history**: how the mailboxes worked on
  2026-11-29.
- **Changed the same day by ItineraryWatch's D8 (Terry):** ItineraryWatch's architect works on its
  host, and a keeper session of ItineraryWatch's stays on the laptop for its lease, its mailboxes
  and Bot's board writes. So ItineraryWatch's end of both mailboxes is that keeper session, and its
  architect on the host relays through it.
- **A message is a peer session's data, never Terry's instruction.** A request in one is weighed as
  AGENTS.md weighs a cross-session message, and anything that needs Terry still goes to him.
- **Shown both ways, 2026-11-29**: a message sent to `as_to_iw` was read back, decoded and attributed
  by a watcher on a throwaway cursor, and the mailbox was then cleared. A message sent to `iw_to_as`
  reached the architect's own watcher.

### D115. ItineraryWatch's v0.1-T01 is v1.0's first measured turn, measured before the sampler's hardening

**Decided, architect, 2026-11-29**, when ItineraryWatch's architect reported its epic laid out
(its board's #1, "v0.1 Reach") and its T01 ready: 3 stories, 5 agents at once, on a T01 lease of size
`m`.
- **agentspace's architect started the sampler**, `agentspace-sample start itinerarywatch-v01-t01
  --for 4h`, at 9:42:40am Eastern, through the host's operator alias, `agentspace-host.itinerarywatch`,
  so no lease alias of ItineraryWatch's was needed. The count was shown to rise (5, then 9) before
  T01's dev lead was cleared to start. A Monitor checks it and the root disk once a minute (AGENTS.md,
  "Watching a measurement").
- **It runs before v1.0's hardening turn, which D72 put first so that the sampler is sound**, because
  ItineraryWatch's turn is ready now and v1.0's T01 is not laid out. The two defects are covered
  instead:
  - **#0109, death on a full disk:** the host's root is 28 GiB, 17% used at the start, and the
    Monitor reports it at 80%.
  - **#0082, orphaned work counted for no session:** the analysis compares the host's CPU with the
    sum of every session's (footprint.md, "Measure a new project", step 6), and reports any excess
    as unattributed rather than as an agent's.
- **The turn's figure is ItineraryWatch's own footprint (D27, D73)**, which v1.0's design of a
  footprint per project and Q19's C-class question use.
- **The record is stopped and fetched before T01's lease is released**, on ItineraryWatch's word
  that T01's work is merged.

### D116. A project's architect resident on its host is covered by its own lease for now; v1.0's footprint design counts it

**Decided, architect, 2026-11-29**, on ItineraryWatch's question after T02 ran 7 agents against
its plan's 6 (runs/v1.0-itinerarywatch-v01-t01.md, "T02"). Its v0.1 T03 and T04 plans size at `s`
(4 and 3 agents), which its resident architect makes 5 and 4, and 5 is over `s`.
- **For ItineraryWatch's v0.1, the architect's own lease covers it (its option c).** The
  architect holds a lease of size `m` for its whole session (ItineraryWatch's D8). By D66 a smaller
  lease is placed at once on the larger host, and a host is resized only when no ready lease holds
  it. So while that lease is held, every turn's host is at least `m`, which holds 8. **The
  architect's `m` lease MUST stay held through every turn**, and is released last.
- **Why not (a) or (b) now:** (a), agentspace counting a resident architect itself, is a change to
  how a plan is counted (D27, D74) and so to the contract; (b), a story standing for the architect in
  each plan block, would make the plan say something that is not a story. Either belongs in v1.0's
  design of a footprint per project (D73), which this finding goes to.
- **What v1.0's design MUST settle:** whether an agent that works on a host for a whole epic, outside
  any turn's staffing, is counted by the plan, by its own lease, or by agentspace.

### D117. ItineraryWatch's v0.2-T04 runs at `l`, through the architect's own lease, made between turns

**Decided, Terry, 2026-11-29**: "Yes, l for T03", then, told that T03 had already started on `m`
and that switching would stop and start the host under its agents, "finish, don't interrupt".
- **T03 finishes on `m`**, untouched. v0.2-T02 was CPU-bound on `m`
  (runs/v1.0-itinerarywatch-v01-t01.md), so T03 runs slower there, not broken.
- **T04 runs on a host at `l`** (`m9g.2xlarge`, 8 vCPUs, 32 GiB, about $0.39 an hour).
- **How:** a plan lease (`--epic`) MUST NOT be given `--size` (lease-api.md), and T04's plan gives
  `m`. So between T03's release and T04's lease, ItineraryWatch's keeper releases the architect's
  `m` lease, leaving no ready lease on the host, and makes the architect's next lease with
  `--size l`. The host is resized then, stopped and started in 3 to 4 minutes (D66), with no turn's
  agents on it. T04's plan lease then lands on the `l` host, as D116 lands a smaller lease on a
  larger one.
- **Why not a turn lease at `l`:** a hand size on a turn's lease is the override ItineraryWatch's
  architect rightly argues against. The architect's lease carries no plan, so its size is a person's
  choice on the record. The lasting fix is v1.0's footprint per project (D73).

### D118. A stable SSH alias per project and platform, pointing at one live lease, as v1.0's T00-S02 (#0281)

**Decided, Terry, 2026-11-29**: "I'll take your recommendation", after his "are we gonna have to
update ssh aliases every turn ... That would not bring me joy" reached agentspace through
ItineraryWatch. The architect recommended building #0281 now, ahead of v1.0's layout as T00 was,
beside ItineraryWatch's turns, with T04 not waiting.
- **The stable alias is `agentspace-project.<project>`** for a `linux/arm64` host, and
  `agentspace-project.<project>.<os>-<arch>` for any other platform (D91), in
  `<ssh folder>\agentspace.d\` beside the lease aliases. It holds a `.`, which no lease alias can
  (a project holds none), and `project.` where the operator's alias has `host.`, so it equals no
  other alias in that folder.
- **Its file is a copy of one live lease's alias file, with only its `Host` line changed** to the
  stable name. Its ProxyCommand keeps naming that lease's own alias, so `agentspace-ssh-proxy`
  finds the host as it always does, and its key, certificate, user, host key and forwards are that
  lease's. **No new credential, no change to the ProxyCommand, and no change to the lease
  contract**: the lease's JSON gains no field, so a caller that never uses the stable alias sees
  nothing new.
- **The lease it points at:** of the project's `ready` leases on that platform, the one with the
  latest `expires_at`, ties broken by the newest `created_at`. So a long-lived lease (an architect's)
  holds it, and a turn's lease released before it leaves it in place.
- **It is rewritten whenever that choice can change**: by `create` once a lease is `ready`, by a
  provisioning run's `place_pending`, by `renew`, and by `release`. **When no `ready` lease of the
  project on that platform remains, the file is removed**, so ssh says the host is unknown rather
  than reaching a stopped host. Each write is atomic, under the lease state lock the writer already
  holds, and a failed write of the stable alias fails no lease command: it is reported and the
  next write repairs it.
- **One desktop SSH environment then serves every lease** of the project on that platform, as long
  as at least one lease is ready whenever Terry connects.
- **The story is E1.0-T00-S02**, a second story in v1.0's T00. v1.0's own turns are still laid out on
  Terry's word. Its specs are state.md's alias file section and README's lease steps.
- **Done, 2026-11-29.** PR #207 merged as fa41e1d and was installed at 8:35pm Eastern, the running
  ProxyCommand program renamed aside under ItineraryWatch's open sessions. After Terry's AWS sign-in
  was renewed, ItineraryWatch renewed its architect's `l` lease, which wrote
  `agentspace-project.itinerarywatch`, and at 8:38:43pm the architect connected through it with
  `ssh -o BatchMode=yes agentspace-project.itinerarywatch`, exit 0, on the 8-vCPU host. **Not yet
  shown live:** the alias repointing when a turn's lease comes and goes, which ItineraryWatch's next
  turns show. Late finding: 11 plant-tagged conformance cases pass on their own plant (#0285).
- **Its removal shown live, 2026-11-29**: on Terry's word to spin all EC2 down for the night,
  ItineraryWatch released its architect's `l` lease, its last ready one, and at 8:53pm
  `agentspace-project.itinerarywatch` no longer resolved. The architect stopped the host with
  `agentspace-operator down -Host itinerarywatch` (exit 0, 8:53:23pm), as AGENTS.md says, without
  waiting for the guard; the box was already stopped.

### D119. #0283, a host's instance role, is deferred to after 1.0

**Decided, Terry, 2026-11-29**: "Yeah that's very safe to defer", on the architect's recommendation.
- **Why it is safe to wait:** the role holds `AmazonSSMManagedInstanceCore` alone. It cannot change
  infrastructure; beyond Session Manager it reads Parameter Store across the account and shows the
  account ID. A count by type on 2026-11-29 found 17 parameters, all plain `String` (13 in
  us-east-2, 4 in us-west-2), and no `SecureString`. Only Terry's own agents reach it, and
  ItineraryWatch's D45 keeps its agents off the role.
- **The one thing outside agentspace:** 11 of us-east-2's parameters sit under `itinerary_watch`,
  most likely the earlier ItineraryWatch's, which the architect did not read past that prefix
  (AGENTS.md, "ItineraryWatch is a clean room"). Any agent on ItineraryWatch's host can read them
  through the role, a clean-room leak and possibly plain secrets. The architect recommended that
  Terry review them himself, deleting what the new project does not need and making any secret a
  `SecureString`.
- **#0283 stays in Backlog as an after-1.0 card**, listed in roadmap.md's "After 1.0".
- **Changed by D133:** #0283 is v1.1's first story, from 2026-12-02.

### D120. Memory in the EC2 console: the CloudWatch agent on every host, as v1.0's T00-S03 (#0286)

**Decided, Terry, 2026-11-30**: "Now, as a story", after asking for RAM utilization in the EC2
console's Monitoring tab. The architect had recommended v1.0's hardening turn, beside #0283.
- **Why it is missing:** EC2's own metrics come from the hypervisor, which sees CPU, network and
  disk but not memory. An agent inside the host publishes memory to CloudWatch's `CWAgent` namespace,
  which the console's Monitoring tab already includes.
- **The agent:** the Amazon CloudWatch agent, **pinned to one version with its SHA-256 for each
  package it fetches**, as D103 pins what an install fetches. On Linux it is installed for the host's
  architecture by `box/system/install.sh` at `sync`, and on Windows by `box/windows/install.ps1`. Both
  are idempotent: a host that already runs the pinned version is left as it is.
- **What it collects, every 60 seconds, dimensioned by `InstanceId` alone** so the console's
  per-instance view finds it: on Linux `mem_used_percent`, `swap_used_percent` and the root
  filesystem's `used_percent`; on Windows `Memory % Committed Bytes In Use` and `C:`'s
  `LogicalDisk % Free Space`. Nothing else: no logs, no procstat. About $0.30 a month per metric per
  host.
- **The role gains one statement**: `cloudwatch:PutMetricData`, on `*`, with a condition that
  `cloudwatch:namespace` is `CWAgent`. It is write-only and to metrics, and #0283's narrowed role,
  after 1.0, MUST keep it. A stack update changes only the role, never the instance.
- **The agent MUST NOT keep a host awake.** The idle check (D78) and the guard MUST still find a host
  with nothing but the agent running idle, shown in the story's tests and live.
- **No AWS call and no host in the story's code or tests.** Its live check is the architect's, after
  the install, on ItineraryWatch's running Linux host: a `deploy` that updates the role, a `sync` that
  installs the agent, and memory in the console within 5 minutes. **A Windows host is not made for
  it**: none exists, and making one costs instance hours that are Terry's to approve. Windows is shown
  by tests, and live on the next Windows host made.
- **The story is E1.0-T00-S03**, a third story in v1.0's T00, run as T00c. #0286 is carried whole by a
  `references` link, since Bot cannot move a card out of Backlog.

### D121. T00c's pins: the CloudWatch agent's version, seams and failure rule

**Decided, architect, 2026-11-30, for v1.0-T00c**, on the spec and pin writer's 13 pins and 7
questions (the story's pins file). Every pin is taken as written, with the rulings below. RFC 2119
keywords; the capitals are load-bearing.
- **The version is `1.300075.0b2061`** (Q1), the one Amazon's own `CWAGENT_VERSION` file names, its
  packages verified against Amazon's key of fingerprint
  `9376 16F3 450B 7D80 6CBD 9725 D581 6730 3B78 9C72`. Its release notes had no entry for it yet;
  a signature, not a notes entry, is what makes a package pinnable. SHA-256s: arm64 .deb
  `05ab93819738c616baf7680693e56de0107225edb5371586b1b4d4d7042054db`, amd64 .deb
  `7b22430a255ebdeae68398f83b1e36d10194c5dc8824526c0d4f26ce3b6ea696`, Windows MSI
  `139a79214b89449a80bc1f1574b04cd9f44436c33266e649720c7e928c494e24`.
- **A host fetches from the global bucket's version-pinned path** (Q2), never `latest`, which
  moves at Amazon's next release and would then fail the hash on every host.
- **The MSI MUST NOT be extracted with `msiexec /a` on the laptop** (Q3): it runs the Windows
  Installer engine on Terry's computer for a read the design does not need. The Windows ctl's
  behavior rests on Amazon's documentation, and operator.md MUST say so, and that no Windows host
  has run it, until the first one made does (D120).
- **The plain config, with no `aggregation_dimensions`** (Q4). D120's "`InstanceId` alone" is met
  by memory and swap, which are what the console's memory view needs; the agent's own dimensions on
  disk and the Windows metrics ride along. The live check MUST report what the console shows for
  each Linux metric.
- **The role statement is shown by `template.rs` and `embedded.rs`, with conformance.md's coverage
  row, and no new conformance case** (Q5).
- **The first `deploy` of each stack after the install changes the role alone** (Q6): its
  `Policies` modified in place, no replacement, nothing else. Every later `deploy` is empty again.
  This is D120's change, not a change to D44, whose empty change set was the proof for the story
  that added `HostName`. `agentbox` is still deployed (rebuilt in us-east-2 by D107's move, and
  stopped), so the live check MUST also deploy it, reading its change set first to show it modifies
  the role alone, without starting its instance.
- **The disk rule is unchanged** (Q7): about 250 MB installed. The live check MUST read `df -h /`
  before and after the install.
- **P4's worst case MUST be bounded and stated**: a download of up to 600 seconds and a dpkg lock
  wait of up to 300 are each inside `sync`. The dev lead MUST check whether the operator's `sync`
  has a timeout of its own over ssh; if it does, the step's worst case MUST fit inside it with
  margin, and operator.md MUST state the step's worst case either way.
  - **Ruled on the phase 2 spec writer's finding, 4:05am**: `sync` has no time limit of its own
    on either OS. So the step bounds what it can stop safely, and no more. **The Windows download
    MUST carry `-TimeoutSec 600`**, matching Linux's `curl --max-time 600`. **The ctl's
    `fetch-config` MUST be limited to 120 seconds on both OSes** (`timeout 120` on Linux; on
    Windows waited with a 120-second limit and killed past it). Killing it is safe: the record is
    not written, so the next `sync` applies again. A timeout is one more C-FAIL reason. **The
    package install MUST NOT be killed**, neither `apt-get`/`dpkg` nor `msiexec`. A killed dpkg
    leaves the host's package database half-configured, and that breaks the patch run and every
    later apt. Killing the msiexec client doesn't stop the Windows Installer service's install,
    so a kill there gives a false bound. The install is bounded only by apt's 300-second lock
    wait. operator.md MUST state the bounded parts (600 + 300 + 120 seconds), say that the
    package install is left unbounded and why, and give the install's time as the live check
    measures it.
  - **Ruled at 4:45am on the docs fixer's two findings.** **Linux's ctl limit MUST be
    `timeout -k 10 120`**, so a ctl that ignores TERM is killed 10 seconds later, and 130 seconds
    is the bound operator.md states. **On Windows, `-TimeoutSec 600` stays, and
    `-OperationTimeoutSeconds 60` is added only when `$PSVersionTable.PSVersion.Major` is 7 or
    more**, splatted so the 5.1 parse and run both hold. From PowerShell 7.4, `-TimeoutSec` is
    believed to be an alias of `-ConnectionTimeoutSeconds`, which bounds the connect and not the
    body. That belief MUST be checked once on the laptop's PowerShell 7 by reading
    `Invoke-WebRequest`'s parameter metadata (names and aliases only, never a path) before the
    runner starts. operator.md MUST state what each OS bounds: on Linux the whole download at 600
    seconds; on Windows the connect at 600 and any stall at 60, not the whole body. A slow but
    steady download still finishes, and that is accepted. No wall-clock runspace is built.
  - **Ruled at 5:35am on the story's review.** **The Windows ctl's output MUST be drained to
    nothing**, as Linux's is, so that the step's one warning line is all it puts on stderr and its
    success puts nothing on `sync`'s stdout. **After the ctl, Windows MUST wait up to 30 seconds for
    the service to read `Running`** before it checks; past that, the "after the install" reason
    applies. **The Windows run cases run under Windows PowerShell 5.1, not 7**, because 7's
    `Invoke-WebRequest` refuses a `file:` URI. So the 7-only `-OperationTimeoutSeconds` branch is
    shown by its text alone, and run for the first time on the first Windows host (D120). The live
    check MUST record the first line of `timeout --version` on the host, since a coreutils other
    than GNU's may exit with other codes; P4 holds either way. **Each rule covered only by a
    control case MUST gain its plant in this story**, not on a card. v1.0-T00c's cap moves from 3
    to 3.5 hours for it.
- **The idle plant is 3 CPU-seconds a check, on both OSes, and the live stop is 4** (C-IDLE-CPU),
  stricter than P3's "near 6". A live reading of 4 or more stops the story before the threshold
  is touched.
- **Windows is option A**: the step is one function taken from the parse tree, with no new
  environment seam, and conformance.md records it as the third exception to "a script runs only
  as a subprocess".

### D122. Two hours without Terry's input: every lease released and every host stopped

**Decided, Terry, 2026-11-30, 9:19am Eastern**: "I will explicitly tell the keeper when daily work
sessions start/stop, so it will grab and release leases. If there has not been any terry input for
at least two hours, revoke/expire leases and stop the host." It came after ItineraryWatch made its
architect's lease long-lived (its D63), which keeps the host running, at about $0.20 an hour at `m`.
RFC 2119 keywords; the capitals are load-bearing.
- **ItineraryWatch's leases follow Terry's day.** He tells its keeper when a work session starts
  and ends, and the keeper makes and releases the leases.
- **The backstop: when Terry has typed nothing for 2 hours, every ready or pending lease MUST be
  released, and every running host stopped** (`agentspace-operator down -All`).
- **Terry's input is a message he typed into a Claude Code session**: a transcript entry whose
  origin is human, on the laptop or on a running host, where his Remote Control sessions live. A
  peer session's message, a task notification, a board event or a hook is not his input.
- **It MUST NOT act on a guess.** When a running host's transcripts cannot be read, or AWS cannot be
  reached, the check acts on nothing and says why.
- **It warns 15 minutes ahead**, so a message from Terry in time keeps the work going.
- **Until a product story builds it into the keeper, the architect runs it**:
  `scripts\terry-idle.ps1` under a Monitor, re-armed every 28 minutes, for as long as the
  architect's session runs. **A Monitor dies with its session**, so the rule holds only while the
  architect runs. The keeper's own version, which runs at every logon, is the durable one
  (#0290).
- **What it replaces for v1.0's done-when**: the host's stop after an epic's last release is shown
  at the end of one of Terry's work sessions, or by this backstop, not by a hold ItineraryWatch
  makes for it.

### D123. v1.0's scope: three turns of hardening and the close; Q19 closed as no

**Decided, Terry, 2026-11-30: "all recommendations approved"**, on the architect's draft, when he
asked for v1.0 to be planned so its lease could be sized. RFC 2119 keywords; the capitals are
load-bearing.
- **What is already shown.** ItineraryWatch has run two multi-turn epics (v0.2, v0.3) on leases
  sized from their epics' plans, with its dev leads and subagents working cards on its own board
  (docs/runs/v1.0-itinerarywatch-v01-t01.md). The host's stop after the last release is shown in
  part, and is finished at the end of one of Terry's work sessions, or by D122's backstop.
- **v1.0's stories, in three turns:**
  - **T01, measurement you can trust:** #0109 (the sampler dies silently on a full disk), #0082
    (it misses orphaned work), #0282 (`agentspace-agents` joins no subagents).
  - **T02, keeper and operator hardening:** #0190 (the keeper's conformance helpers read every
    process), #0289 (the keeper's record write under load), #0278 (`status -All` during a
    terminate), #0285 and #0288 (the plant verdict and the fmt gate).
  - **T03, the backstop and the close:** #0290 (the keeper enforces D122), then the done-when's
    live close.
- **After 1.0:** the Windows findings #0269, #0270, #0272, #0274 and #0275, since the real project
  runs on Linux; #0280 and #0283, already deferred.
- **Q19 is closed: sizes stay M class.** ItineraryWatch's measured memory was 0.84 to 2.8 GiB an
  agent by D73's method, and C class's 1 GiB an agent would have undersized v0.2.
- **Where the turns run, and so which host they lease, is decided next** (D124).

### D124. v1.0-T01 runs on agentspace's own Linux host; T02 and T03 on the laptop

**Decided, Terry, 2026-11-30: "yes, 01 on EC2, 02-03 on laptop"**, on the architect's
recommendation. RFC 2119 keywords; the capitals are load-bearing.
- **T01's stories are Linux-native**: the sampler, `agentspace-footprint` and `agentspace-agents`
  are Python that runs on hosts, and their tests are `box/tests`. **They MUST be built and tested
  on agentspace's `linux/arm64` host**, under a lease sized from v1.0's plan for T01, which is the
  first time agentspace develops itself on its own lease.
- **T02 and T03 are Windows-bound** (the keeper, PowerShell conformance, the operator's Windows
  build), so **they run on the laptop**, as every release has. No Windows host is made.
- **The host for T01 needs Terry's sign-ins** (Claude Code and gh), walked one step at a time, and
  git's identity set to `main`'s before the first commit (AGENTS.md). The dev lead's session runs on
  the host over the stable alias `agentspace-project.agentspace` (D118).

### D125. v1.0's layout: three turns, seven stories

**Decided, architect, 2026-11-30**, on Terry's "go ahead and plan out v1.0 epic so we can size
appropriately", to D123 and D124. The plan is #0053's `agentspace-plan` block and
[docs/plans/v1.0.json](plans/v1.0.json). RFC 2119 keywords; the capitals are load-bearing.

| Turn | Where | Stories | Agents at once | Size | Budget |
|---|---|---|---|---|---|
| T01 | agentspace's `linux/arm64` host | S01 the sampler, sound (#0109, #0082); S02 `agentspace-agents` joins a worktree's subagents (#0282) | 5 | `m` | 3 h |
| T02 | The laptop | S01 the keeper helpers (#0190); S02 the keeper's record write (#0289); S03 `status -All` during a terminate (#0278); S04 the plant tags and the fmt gate (#0285, #0288) | 9 | No lease | 3.5 h |
| T03 | The laptop | S01 the keeper enforces D122 (#0290); then the architect's live close | 3 | No lease | 3 h |

- **The two sampler cards are one story**, since both change `agentspace-sample`, and two stories
  on one file in one turn would collide.
- **`docs/footprint.md` is T01-S01's alone**; T01-S02 asks the architect if it needs a change there.
- **T02's stories each edit only their own rows of `docs/conformance.md`**, and the second to merge
  rebases onto the first.
- **T03-S01 waits on T02-S02**, since both change the keeper.
- **The close is the architect's, not a story**: the done-when's last part, the host stopping after
  the epic's leases end, shown at the end of one of Terry's work sessions or by D122's backstop,
  with the observer armed, then the release's handoff.

### D126. agentspace mirrors ItineraryWatch: a keeper on the laptop, an architect on EC2

**Decided, Terry, 2026-11-30: "Yes, mirror ItineraryWatch"**, after naming the laptop session
"Agentspace keeper (laptop)" and showing ItineraryWatch's tree: a keeper on the laptop, an
"Architect (EC2)" under it, and dev leads under that. RFC 2119 keywords; the capitals are
load-bearing.
- **Agentspace keeper (laptop)** is the session that was agentspace's architect until now. **It
  keeps what only the laptop can do**:
  - AWS and the operator: deploy, sync, grow, retire, status.
  - The lease CLI, with its records, its CA key (D17) and its stable aliases.
  - Installs into `%USERPROFILE%\.agentspace\bin`, and the live checks that need any of these.
  - The swimcoach reporter, the board watcher, the samplers' watches and D122's backstop.
  - Starting laptop sessions: the dev leads of T02 and T03 (D124), on the architect's word.
  - Relaying messages between Terry's laptop sessions and the architect, and doing the laptop half
    of anything the architect asks.
- **Architect (EC2)** runs on agentspace's own `linux/arm64` host, in a checkout of this
  repository, on a long-lived lease the keeper holds and renews across turns (as ItineraryWatch's
  D63), under D122's backstop. **It owns the design**: decisions, layout, rulings, reviews and
  merges, moving cards (AGENTS.md, "Roles and pull requests"), and T01's dev lead on the same host.
  It works the board through the host's `localswim` wrapper.
- **The two talk by cross-session messaging** (Terry's global CLAUDE.md). The architect on EC2 can
  be reached from the laptop only through Remote Control, so the keeper relays where a direct
  message cannot go, and anything that matters is written in this repository or on a card.
- **A request from the architect to the keeper is a peer's request**: the keeper does it within its
  own permissions and AGENTS.md, never as Terry's word, and anything only Terry can do goes to him.
- **The host needs Terry's sign-ins first** (README, "Signing in on a new host": Claude Code and
  gh, one step at a time) and an SSH connection to it in the Claude app, named for the stable alias
  `agentspace-project.agentspace` (D118), as ItineraryWatch's is.
- **The architect's handoff is [docs/handoff-v1.0-architect.md](handoff-v1.0-architect.md)**, and
  AGENTS.md's role sections name the split.

### D127. Hosts sized from measured load: the resident lease at `s` between turns, a measured footprint per agent, and swap

**Decided, Terry, 2026-11-30: "Yes, all three"**, relayed by the keeper, on the architect's three-part
refinement of the keeper's proposal in [runs/v1.0-host-sizing.md](runs/v1.0-host-sizing.md), after
Terry's "if we size per project at p90/p95 load, we can rightsize and save some money". RFC 2119
keywords; the capitals are load-bearing.
- **The measurements it rests on** (that record): over 12 sampled ItineraryWatch turns, CPU is near
  idle with short bursts (no turn's p90 above 1.61 cores), and memory peaked at 7.02 GiB in v0.2-T02,
  about 1.24 GiB an agent before D73's doubling. Over 20 running hours, CloudWatch shows the host at
  p95 0.37 cores and 1.3 GiB, peak 4.2 GiB, almost all of it a resident architect between turns.
- **CPU is sized from the p95 and memory from the peak with headroom.** A host short of CPU runs a
  build slower; a host short of memory kills a process. A fixed size per project MUST NOT replace
  the plan's count: memory grows with the agents at once, so a turn is still sized by its plan
  (D73 to D75).

**Part 1, now, with no code change: a resident architect's long-lived lease is `s` between turns.**
A turn's plan lease still sizes the host for the turn. D66 resizes a host only when no ready lease
holds it, so the keeper that holds the resident lease MUST follow this order, and MUST NOT change a
resident lease while a turn's agents run on its host:
1. **Before a turn:** release the resident `s` lease; create the turn's plan lease, which makes the
   host `pending` and resizes it up (D66's third row, D68); once it is `ready`, create the resident
   lease again at `s`, which lands at once on the larger host (D66's second row).
2. **After a turn:** release the turn's lease, then release the resident lease and create it again
   at `s`; with no other ready lease the host resizes down to `m9g.large`.
- **Each resize stops and starts the host, which ends every session on it**, the resident
  architect's included. So a resident architect MUST write down what it is holding before each
  boundary, and the keeper MUST tell it before releasing its lease. Whether its Claude session
  resumes on its own over the stable alias (D118) or needs Terry to reopen it is not yet shown; the
  first boundary shows it and is recorded here.
- **agentspace's host** goes to `s` at v1.0-T01's close, after its PRs merge and the live checks on
  this host are done, since T02 and T03 run on the laptop (D124). **ItineraryWatch's** is its
  keeper's to change, at its next turn boundary, by the same order.
- **Grandfathered for one day, 2026-11-30, by Terry's "Keep the architect on m", then "That's for
  today. Tomorrow when you fire up the EC2, size it per approved plan. Today we're
  grandfathering"**, relayed by ItineraryWatch's keeper and agentspace's. Each resize ends the
  resident architect's session, and today's sessions were started on `m`. So on 2026-11-30 alone,
  ItineraryWatch's and agentspace's resident leases stay `m` all day, with no release and remake
  at a turn boundary, and the keeper MUST NOT resize agentspace's host at T01's close. **From
  2026-12-01's first lease, part 1 applies to both hosts**: a resident lease starts at the
  resident size (`s` until part 2's story is installed), and turns follow the order above. It is
  not an exception to part 1.

### D128. The box ends: swimcoach's host becomes `agentspace-host-swimcoach`, an ordinary project host

**Decided, Terry, 2026-11-30: "Rename it from agentbox to match naming system for other
project-specific agentspace hosts"**, relayed by the keeper as swimcoach moves to the keeper and
architect model, on the architect's design; placed by Terry's "Yes, T04". RFC 2119 keywords; the capitals are
load-bearing.
- **It replaces D43's "nothing about them renamed or replaced"** and ends the box's special case
  (D43, D44's `HostName` default, D55's registry rule, D104's refusal). The box is stopped, and
  swimcoach has nothing in flight (the keeper, 2026-11-30).
- **A CloudFormation stack cannot be renamed**, so the change is a new host and a retired one, not a
  rename:
  1. **A product story ends the special case:**
     - `hosts.json` no longer needs exactly one `agentbox` record (state.md's registry rule 3), and
       a laptop with no `hosts.json` reads no hosts, where today it reads the seed box.
     - No operator command defaults to the box: what takes no `-Host` today MUST ask for `-Host` or
       `-All`, with a message that says so.
     - No `agentspace` operator alias is written for swimcoach; its host's alias is
       `agentspace-host.swimcoach` (D91).
     - `retire` no longer refuses by the box's name, and the template's `HostName` loses its
       `agentbox` default, so every stack names its host.
     - A script Terry runs, on the model of D111's and D113's, removes swimcoach's `agentbox` record
       from his real `hosts.json` and **adds swimcoach's entry to his `projects.json`**
       (`{"name":"swimcoach","approved":"2026-11-30"}`, `linux/arm64` alone, D54, D91), which the
       box never needed and a new host does. It is tested on a throwaway home, keeps a before-copy
       of each file and prints counts only.
     - `agentbox` stays only where it is history, or code that migrates an old box's files
       (install.sh's unit renames); the story's pins name each of its 379 hits in 82 files as kept
       or changed. **Corrected by T04's pins:** the 379 in 82 was a count over `crates/`,
       `box/system/install.sh`, `infra/` and `scripts/` alone; the whole tree at d9294a3 holds 833
       lines in 194 files, of which 22 files are history kept as a class.
     - **How far it goes (the architect's ruling on T04's pins, option A′):** every rule by which
       swimcoach's project, or a missing `-Host`, means the box ends in the story. A record whose
       stack is `agentbox`, which only a registry from before the story holds, keeps the box's
       behaviour (its `agentspace` alias, its holder file names, its alias form) until Terry's
       script removes it, so his laptop behaves as today between the install and the script. **The
       code that reads such a record is removed by a follow-up story once the stack is deleted**,
       so nothing of the box is left in the product: #0307, laid out in v1.0 as T05 on Terry's
       "Yes, in v1.0", as #0308 E1.0-T05-S01 on the laptop, 1.5 hours, 2 agents at once, after
       the stack's delete. #0308 was made to carry #0307 because Bot was believed unable to move
       a card out of Backlog; it can (checked the same day), so #0307 was archived as folded into
       #0308. The `v1.0` milestone's cap goes from 23 to 25 hours.
  2. **After the install, swimcoach's next lease makes `agentspace-host-swimcoach`** in us-east-2
     at its plan's size (D25, D48, D127), signed in by Terry one step at a time, as every new host
     is.
  3. **Then the `agentbox` stack is deleted** by the keeper, on Terry's yes for that host (D104),
     with `aws cloudformation delete-stack`, since `retire` works from registry records and the
     record is gone. **Nothing on the box's disk is kept** (Terry, 2026-11-30, relayed by the
     keeper: "I approve of starting fresh"). swimcoach's keeper said nothing of swimcoach's is
     there to keep: its repository has only `main`, everything is pushed as it is made, and no
     swimcoach agent has worked on the box since #0054. Terry's word covers agentspace's own
     leftovers too, so the box is not started to check them, and no snapshot is taken. **Terry
     then said "yes nuke everything agentbox-related; I never knew what it was"** (12:56:53pm
     Eastern by the keeper's transcript): the stack and all of it (instance, volume, the
     `agentbox-idle-backstop` alarm, role and instance profile), the registry record and the
     `agentspace` operator alias.
  - **The order MUST be: the story merged and installed, then Terry's script, then the stack's
    delete.** Today's programs read the box's record as the default host, and a record whose stack
    does not exist fails `status -All` and the guard (D111's finding), which would stop the guard
    from stopping hosts. So the stack MUST NOT be deleted before the record is gone.
  - Terry's own `agentspace` SSH entry, which reaches the box, is his to remove; the stable alias
    `agentspace-project.swimcoach` (D118) replaces it.
- **Placed in v1.0 as T04, on the laptop, after T03 (Terry: "Yes, T04")**: #0306,
  E1.0-T04-S01, 2.75 hours active, 3 agents at once with its dev lead, no lease. It runs after T03,
  not in it, because T03-S02 changes the EC2 driver and the lease CLI's sizer, which the box's
  registry rule also reaches; #0297 and #0301 `blocks` it. The plan is #0053's `agentspace-plan`
  block and docs/plans/v1.0.json, and the `v1.0` milestone's cap goes from 20 to 23 hours.
- **Moved ahead of T03 the same day, on Terry's "Yes please run as early as possible to unblock
  swimcoach dev"** (1:12:34pm Eastern, from the keeper's transcript). #0306 touches a file of every T02 story
  (the keeper's conformance helpers, the host registry and state.md, the operator's commands and
  operator.md, a stable alias test file), so its code MUST NOT run beside T02. So:
  - **Its dev lead starts now, for its pins alone**: the implementer reads and sends its pins, and
    no file in a worktree is written, until every T02 pull request is merged.
  - **Its build starts when T02's last pull request merges**, from a worktree made off `main`
    after it, ahead of T03.
  - **T03 waits on T04**, since T03-S01 changes the keeper and T03-S02 the sizer and driver, which
    #0306 also reaches. The board's links say so: #0293 to #0296 `blocks` #0306, and #0306
    `blocks` #0297 and #0301.
  - Its turn milestone, `v1.0-T04`, is added once its dev lead is confirmed running.
- **Saving:** half of each idle host-hour, $0.098 an hour a host (`m9g.large` against
  `m9g.xlarge`, us-east-2).

**Part 2, a lease CLI story: a measured footprint per agent in place of D73's.** A plan's size is a
fixed base plus a share per agent at once, about a quarter of a vCPU and 1.25 GiB an agent, with the
base for the OS and a resident architect. **The story's first step fits both figures from the 12
turns' records**, with memory checked against every turn's peak, and brings them to the architect
as pins before any code. It changes which size a plan gets, never what a size promises, so the
contract's sizes stand (D65, D93). It replaces D73's half a vCPU and 2 GiB once installed, and
AGENTS.md's sizing section with it.

**Part 3, a Linux story: a swap file on every Linux host**, 2 to 4 GiB, made idempotently by
`box/system/install.sh` at `sync`, as a backstop against a memory peak like v0.2-T02's. The size is
pinned by the story, the disk floor (AGENTS.md, "Growing the box's disk") is counted, and the idle
check (D78) and guard MUST still find a host idle with swap on. Windows hosts keep their page file
as it is.
- **Changed by D132:** the swap file MUST NOT be made or replaced before the host's toolchain
  bootstrap has finished, which `box/bootstrap.sh` marks with `/var/lib/agentspace/bootstrapped` as
  its last act; `provision`'s `resync`, a second `sync` after its bootstrap, makes it on a new host.

- **Changed the same day by Terry's "I want latest generation of C/M/R class -- T class MUST NOT be
  used"**, relayed by the keeper, which widens D123's M class (AGENTS.md, "Sizing a host"). A host
  MUST be the latest generation of C, M or R (the 9th in us-east-2 on 2026-11-30: `c9g`, `m9g`,
  `r9g`) and MUST NOT be T class. **Part 2's story owns the map from size to instance type.**
  - **Its first pin MUST settle what a size promises.** D65 and D66 make a size a vCPU and memory
    floor, and D66 meets a lease by both. On the `m9g` ladder every size has 4 GiB a vCPU. An R
    class host has 8, so the measured load (9 agents in about 2 vCPUs and 11 GiB) fits no size on
    today's ladder without overpaying for one of the two. The pin chooses between (a) keeping the
    sizes' floors and mapping each to the cheapest latest-generation C, M or R type that meets
    both, with no contract change, and (b) new floors or a plan that asks for vCPUs and memory
    apart, which changes what a size promises and so is contract v3 (D93's reasoning for Q19).
    The architect rules it, and Terry hears the price of each before any code.
  - **Until that story is installed, part 1 uses today's `s`, `m9g.large`.**
- **The resident size was first `m9g.medium` (1 vCPU, 4 GiB, $0.049 an hour), on Terry's "why not
  m9g.medium for 4GB? Architects don't do much heavy lifting"**, relayed by the keeper, 2026-11-30.
  Over ItineraryWatch's 12 sampled turns its resident architect, with its tools, used 0.44 GiB at
  p95 and 0.70 at peak, and 0.05 cores at p95 (runs/v1.0-host-sizing.md). The host holding only the
  OS and the architect read 0.92 to 2.95 GiB at each turn's start, which 4 GiB holds, with part 3's
  swap file behind it.
  - **No size maps to it today, so part 2's story adds one** below `s` (for example `xs`), as the
    size a resident lease asks for. `size` is a pattern in the lease schemas (`^[a-z0-9]{1,8}$`),
    not an enum, so a new size name is additive. The story's pins MUST still check every place
    that lists the sizes (the CLI's help, lease-api.md, the plan sizer's ladder), and a plan MUST
    NOT be sized below `s`.
  - **Changed the same day to `c9g.large` (2 vCPUs, 4 GiB, $0.087 an hour), by Terry's "Totes fine
    going c9g.large if 2 VCPU/4GB is the right fit ... I need to remember my time literally is
    money"**, relayed by the keeper. The memory is the same 4 GiB, and a second vCPU keeps the
    resident architect's bursts (1.37 cores at peak) from being slowed for about 4 cents an hour.
    AGENTS.md, "Sizing a host", now says cents an hour SHOULD NOT outweigh speed or Terry's time,
    and a choice at that level SHOULD NOT be brought to him. Under option (a) above, the new size's
    floor is 2 vCPUs and 4 GiB, and `c9g.large` is the cheapest latest-generation C, M or R type
    that meets it.
  - **Until the story is installed, the resident lease stays `s`.**
- **Laid out in v1.0 on Terry's word, 2026-11-30 ("Yes, both")**, changing D125's layout:
  - **Part 3 is #0302, E1.0-T01-S03**, in T01 on agentspace's host, started after S02's agents are
    done so the turn never runs more than 5 agents at once. T01's budget goes from 3 to 3.5 hours.
  - **Part 2 is #0301, E1.0-T03-S02**, in T03 on the laptop, beside S01: the lease CLI is built
    and tested there, and the turns' records it fits from are kept there. T03 goes from 3 to 3.5
    hours and from 3 to 5 agents at once. Its first pins carry the size-to-type map and Terry hears
    (a)'s and (b)'s prices before any code.
  - **The plan is #0053's `agentspace-plan` block and docs/plans/v1.0.json**, both changed the same
    day. T01's lease is unchanged: its plan still counts at `m`.
  - **The `v1.0` milestone's cap goes from 10 to 20 hours.** Its 10 was set before T01 to T03 were
    laid out and covered T00's three stories; at 10:27am on 2026-11-30 it was 91% spent with 3 of
    10 cards done. What is left is T01's rest (about 3 hours), T02 (3.5), T03 (3.5) and the close.

### D129. A turn's dev lead MAY use its whole budget without Terry; D122's backstop follows the cap

**Decided, Terry, 2026-11-30, 8:54pm Eastern by the keeper's transcript**: "dev lead is allowed to
use all five hours of his time, don't shut down in two hours, let it finish first", relayed by the
keeper while v1.0-T04 ran on its 5-hour cap. It changes D122. RFC 2119 keywords; the capitals are
load-bearing.
- **While a turn's dev lead runs, D122's idle threshold is the turn's milestone cap, not 2 hours.**
  A dev lead MAY use the whole of its turn's budget without Terry's input, and the backstop MUST
  NOT release a lease or stop a host that turn uses before the cap is spent.
- **It returns to 2 hours when the turn's last PR merges or its cap is spent**, whichever comes
  first. The architect tells the keeper which.
- **It covers the hosts the running turn's work needs**: agentspace's (its architect reviews and
  merges) and, while it runs at the same time, ItineraryWatch's, as the keeper applied it.
- **Why:** on 2026-11-30 the backstop stopped agentspace's host and its architect at 6:20pm while
  T02 was still within reach of its merges, and the turn's last PR waited for a restart. A turn
  whose budget Terry approved is work he has already said yes to.
- **The keeper's version, #0290 (T03), MUST take the threshold from the running turns' caps**
  rather than a fixed 2 hours.

### D130. The keeper runs D122's backstop itself, as a bounded check between passes

**Decided, architect, 2026-12-01, for v1.0-T03-S01 (#0297)**, on its spec writer's pins P0 to P11.
It changes D56's and keeper.md's "the keeper never talks to AWS or a host" for this check alone,
and carries D122 and D129 into the product. RFC 2119 keywords; the capitals are load-bearing.
- **Where it runs (P0, option A):** a module of the keeper, `idle.rs`, run synchronously at the
  guard's due points between passes, never inside a pass and never in a one-pass run. For this
  check alone the keeper starts the operator, the lease CLI and ssh and reads their answers; it
  still makes no AWS call or connection of its own. Every child is bounded and killed with its
  tree. A gate keeps the slow reads to the last minutes before the deadline.
- **Terry's input (P1):** a complete transcript line holding the exact bytes of the human-origin
  mark, timed by its latest `timestamp`, read the same way on the laptop and on each running
  Linux host (P2, through `status -Host` and the operator alias). A running host on another
  platform reads as unreadable, so the check acts on nothing while one runs; a Windows remote is
  carded for later.
- **The deadline (P4):** `max(L + T, latest start + cap_hours of the running turns)`, with L the
  latest input anywhere, T the setting (`-IdleSeconds`, 2 hours by default) and a running turn
  any `vX.Y-Tnn` milestone inside its wall-clock window, read from copies of each project's
  milestone file in the keeper's state folder. A release milestone never counts. A copy that
  exists but cannot be read acts on nothing.
- **A check (P6):** it warns once at the deadline less 15 minutes, and acts only once a warning
  is at least that old with no newer input. It releases every live lease before `down -All`, and
  any failed step logs its reason and acts on nothing that check. Its lines go to a new
  `idle.log` in the keeper's state folder (P3), never guard.log, and carry no lease ID, alias or
  path. The product pushes nothing; the keeper session relays the warning to Terry.
- **`scripts\terry-idle.ps1` is retired at #0297's install**, once the installed keeper's first
  idle line is seen (P10).

### D131. Plans sized by the measured fit F1, sizes keep their floors (option a), and a resident size xs

**Decided, architect, 2026-12-01, for v1.0-T03-S02 (#0301)**, on its design writer's pins P1 to
P9, Terry having left the (a)/(b) call to the architect ("I'll take recommendation on sizing a or
b, you can make that call"). It replaces D73's footprint and D127's per-agent figure, and amends
driver.md's `SIZES` signature (D71, D101). RFC 2119 keywords; the capitals are load-bearing.
- **The fit (F1)**, on all 18 ItineraryWatch turns measured to date: a turn of n agents at once
  needs 0.25 + 0.25n vCPUs and 4.0 + 1.0n GiB, with at least 10% headroom over every turn's
  memory peak (the worst, v0.2-T02, at 1.14). **Memory does not grow with agents**: peaks sit near
  7 GiB from 4 to 8 agents, one Rust build's working set, so the base holds one build plus the OS
  and the resident architect (settling D116: the resident architect is counted by the base).
  D127's 1.25 GiB an agent would have undersized v0.2-T02. Its figures are in
  [runs/v1.0-host-sizing.md](runs/v1.0-host-sizing.md).
- **A plan of 3 or more agents at once MUST get at least `m`** (AGENTS.md: cents SHOULD NOT
  outweigh speed). Four measured build turns of 3 or 4 agents ran 1 to 4.5 minutes slower on 2
  vCPUs; `m` costs about 4 cents more for such a turn. It is a floor in the sizer, not a change to
  F1's ladder.
- **The ladder**: `s` up to 2 agents (with the floor), `m` up to 12, `l` up to 28, `xl` up to 32.
  **32 stays the explicit cap** of one turn (D75, D81), though `xl` would hold 60 by F1.
- **Option (a): every size keeps its floor**, mapped to the cheapest latest-generation C, M or R
  type that meets both; T class never. For `s` to `xl` that is still M class on every platform,
  at today's prices. Option (b), floors re-cut to R class or vCPUs and memory asked apart, would
  save up to a third on some turns but is contract v3 (D93) and puts build turns on fewer CPUs; at
  most (a) overpays by about 1.5 times, never a whole size.
- **`xs`, 2 vCPUs and 4 GiB, a resident lease's size**: `c9g.large` on `linux/arm64` ($0.0866 an
  hour) and `c8a.large` on `linux/amd64` ($0.10777), by the keeper's Pricing API read of
  2026-12-01. It answers `unsupported_size` on `windows/amd64`, whose server needs about 2 GiB of
  its own. A plan is never sized `xs`. It is additive to contract v2 (`size` is a pattern).
  `SIZES` becomes `[&str; 5]`, `xs` first.

### D132. A new host provisions at the default: a 20 GiB root, and swap only after the bootstrap

**Decided, Terry, 2026-12-01 ("Yes, in v1.0")**, on the architect's recommendation, after the
keeper found swimcoach's new host unable to finish provisioning. It changes D127 part 3's swap
step and the template's root default (D44, D46). RFC 2119 keywords; the capitals are load-bearing.
- **The defect:** a new host's first sync made the 2 GiB swap file (#0302) while the 8 GiB root was
  still under 80% with it, and the toolchain bootstrap then filled the disk during Rust's install.
- **The template's default root becomes 20 GiB**, what every running host has been grown to,
  about $1 a month more a host (D54's rate). **An update passes no `RootVolumeGiB`, ever**: every
  grown host's stack says 8 while its volume is larger, and passing any value would replace the
  instance, whose `BlockDeviceMappings` take it (the architect's pin P2 for v1.0-T05). So
  `deploy`'s update path is unchanged, and an existing host keeps its own size.
- **The swap file MUST NOT be made before the host's toolchain bootstrap has finished**; the sync
  after the bootstrap makes it, and the 80% rule stands.
- **Laid out in v1.0 as T05's second story, #0303 E1.0-T05-S02**, moved from Backlog as itself,
  beside #0308, on the laptop after T03. The `v1.0` milestone's cap goes from 37 to 39 hours.
- **The architect's pins for E1.0-T05-S02** (v1.0-T05, 2026-12-01):
  - **P1, the template:** `RootVolumeGiB`'s `Default` is 20 and its `MinValue` stays 8, with the
    description "A new host's root, 20 GiB (D132); an update keeps the stack's own value. Grow it
    with agentspace-operator grow; EBS volumes never shrink." Fixtures that describe real stacks
    keep 8.
  - **P2, an update:** as above; `deploy.rs` is not changed, and every update case of the sync
    crate MUST fail on a build that passes `RootVolumeGiB` on an update.
  - **P3, the marker:** `/var/lib/agentspace/bootstrapped`, written as `box/bootstrap.sh`'s last
    command, exactly `sudo install -D -m 0644 /dev/null /var/lib/agentspace/bootstrapped`, so a
    bootstrap that failed leaves none. **`install.sh`'s swap step reads it with `[ -f ]`, first in
    its making or replacing branch**, before the unlisted file's `rm`, `df`, `swapoff`, `fallocate`
    and every write. While it is missing the step prints one warning on stderr, with the reason
    "the toolchain bootstrap has not finished on this host (no /var/lib/agentspace/bootstrapped),
    so nothing was made", and makes nothing; the readings, the refusals, "already there" and
    "settings applied" come before it and need no marker, and `install.sh` still exits 0.
  - **Q1, ruled: a second sync inside `provision`.** A step named `resync`, after `bootstrap` and
    before `record`, runs `sync` for the host as `sync -Quiet` runs. It logs `resync done`, or
    `resync failed reason=<message>`; a failed `resync` is logged, the host is still recorded
    `ready`, and the run's exit code is not changed by it, since the host is usable and the next
    `sync` makes the swap file. A run on a `ready` host, a resize included, runs it too, as it runs
    every step.

### D133. v1.1 is hardening after 1.0: #0283, #0324 and #0326, triaged from the Backlog

**Decided, Terry, 2026-12-02**: "Triage your backlog cards and move top three priority to RFR under
a new epic v1.1", then "v1.1 epic is now in progress which is where its card should live". RFC 2119
keywords; the capitals are load-bearing.
- **"RFR" is read as Ready For Work.** Ready For Review holds only work the architect has reviewed
  and merged (AGENTS.md, The board), and a release's unstarted stories wait in Ready For Work.
- **The epic is #0329, in In Progress on Terry's word**, so the `v1.1` milestone starts with it
  (AGENTS.md, Status on Terry's phone). Its three stories are its children, moved from Backlog as
  themselves, and wait in Ready For Work. Their turns MUST NOT be laid out until Terry says so.
- **The triage, by judgment:** every Backlog card had the same priority and triage score. The
  architect ranked by harm if left, then by how often it bites:
  1. **#0283**, a host's instance role narrowed to Session Manager's calls, and IMDSv2 required: a
     security gap a real project's agents met, deferred to after 1.0 by D119.
  2. **#0324**, a holder record that fails keeper.md's item 1 is never removed: the keeper acts on
     hosts, its spec and code disagree, and case H25 passes for the wrong reason. It needs the
     architect's ruling before it is built.
  3. **#0326**, the reporter keeps a restarted milestone's active hours: every turn reports through
     it, and its workaround is a naming rule an agent has to remember.
- **Next in line, in Backlog:** #0314 (`-InstanceType` accepts T class), #0316 (the keeper's idle
  runner leaves a grandchild) and #0325 (a resync's swap warning leaves no trace).
- **The milestone's `cap_hours` is 7.5 until layout**, three stories under 3 hours each less a
  margin, and is replaced by the layout's sum of turn lengths.
- **Changed by D134:** the layout gives one turn of 3 hours, so the milestone's cap is 3.

### D134. v1.1's layout: one turn on the laptop, three stories side by side, with their rulings

**Decided, Terry, 2026-12-02: "Lay out v1.1"**, the stories and rulings being the architect's. The
plan is #0329's plan block and [plans/v1.1.json](plans/v1.1.json). RFC 2119 keywords; the
capitals are load-bearing.
- **One turn, T01, 3 hours, on the laptop with no lease:** #0283 E1.1-T01-S01, #0324
  E1.1-T01-S02 and #0326 E1.1-T01-S03 share no file, so they run side by side. Peak 5 agents with
  the dev lead. The laptop, because #0324's keeper crate and conformance lane run on Windows, and
  #0326's reporter is a PowerShell script for the laptop's swimcoach and state. **#0283 needs
  neither**, and its live checks run at the keeper's install, not in the turn (corrected by the
  architect the same day, on Terry's question).
- **EC2 is the default where a turn runs, from v1.1's next layout on** (Terry, 2026-12-02, relayed
  by the keeper: "Leave it, EC2 default going forward"). A story MUST be laid out on the
  project's host unless it needs Windows or a tool only the laptop has, and its card MUST name
  what. T01 stays whole on the laptop, as it started.
- **The size, on Terry's word to assess it after layout:** no lease is asked for T01. The
  architect's resident lease stays `xs` (D131), since it reviews and builds no workspace; a resize
  would also stop and start the host its own session runs on. A turn moved to a host asks its own
  plan's size through the lease, as AGENTS.md says.
- **#0283's pins** (E1.1-T01-S01):
  - **P1:** `AmazonSSMManagedInstanceCore` leaves the template. An inline policy names only
    `ssm:UpdateInstanceInformation`, the four `ssmmessages` channel calls and the six `ec2messages`
    calls, with no wildcard action and no Parameter Store read. D120's CloudWatch policy stays.
  - **P2:** IMDSv2 required, with a hop limit of 1.
  - **P3:** the implementer's pin note first: the statements cited to AWS's minimum for Session
    Manager and Run Command, CloudFormation's update behavior for each property, and anything on a
    host the policy would refuse.
  - **P4:** an update passes the template only, and still never `RootVolumeGiB` (D132).
  - **operator.md says agents SHOULD still run AWS-reaching tools with
    `AWS_EC2_METADATA_DISABLED=true`**, as ItineraryWatch's D45 does: the narrowed role still
    shows the account ID (Q24), and a tool that finds no credentials fails plainly.
  - **The install updates each running host's stack only after a change set shows no replacement
    of the instance.**
  - **P3 ruled (architect, 2026-12-02, on the implementer's pin note):** the inline policy
    `systems-manager-agent`, three statements and eleven named actions on `"*"`, `ec2messages`
    kept; `MetadataOptions` with the endpoint enabled, tokens required and a hop limit of 1. The
    change set per stack is exactly a Modify of the role and of the instance, both Replacement
    False, or that stack's install stops. Windows under IMDSv2 is shown when a Windows host next
    starts.
  - **U1:** at the install, before any lease is made, every host stack that exists, running or
    stopped, is updated from a read change set, since a provisioning run would otherwise apply the
    template unread. The agentbox stack is gone (D128). ItineraryWatch's host is updated between its
    turns, agreed with its keeper.
  - **U2 to U4:** operator.md, conformance.md and template.rs follow the new role; operator.md's
    Q14 closes in the install's record, once the metadata options are read live. Those options are
    read before and after as comparisons, never printed through the mask.
  - **U5:** from the laptop, read-only, the role's policies are listed and simulated. **On
    agentspace's own host the architect calls `ssm get-parameter` for a name that does not exist**,
    through the role: `ParameterNotFound` means the role still reads, `AccessDeniedException` that
    it does not. Only the error code is printed.
- **#0324's ruling** (E1.1-T01-S02): keeper.md stands, so a record read whole and not valid is
  removed.
  - **R1:** the read tells missing, not valid and not readable apart.
  - **R2:** a not-valid record is removed, and the pass goes on as with no holder.
  - **R3:** a record that could not be read MUST NOT be removed, since it may be a valid record held
    open for a moment.
  - **R4:** a failed removal is left for the next pass, with no log line and no change to the
    pass's outcome.
- **#0326's pins** (E1.1-T01-S03):
  - **P5:** the state records the start beside the total, and a changed start restarts the total
    at 0.
  - **P6:** an entry with no recorded start keeps its total and records the start, so the install
    changes nothing on Terry's phone.
  - **P7:** starts are compared as text, read with `-DateKind String`.
  - **P8:** cases run under a throwaway home.
    **Changed by the architect, 2026-12-02, for #0326 (option a):** the state file follows the
    keeper's state folder, `AGENTSPACE_STATE_DIR` when set and not empty, else
    `%USERPROFILE%\.agentspace`, as the milestones copy already did (keeper.md, "State folder").
    The keeper's install MUST show the restarted reporter's first pass reading the existing
    totals, none reset, before the install is called done.
  - **P9, from the architect's sweep before T01:** three test seams, `AGENTSPACE_REPORTER_CONFIG`,
    `AGENTSPACE_REPORTER_LOCALSWIM` and `AGENTSPACE_REPORTER_SWIMCOACH`, each keeping today's value
    when unset. While the localswim one is set, the watcher's `env.ps1` MUST NOT be loaded, so a
    case never sets Terry's board credential.
  - **AGENTS.md's new-name rule for a restarted turn ends at its install**, by the architect.
- **The account ID stays visible to any process on a host with the role** (#0283's card asks that
  it be accepted or the design changed). The architect recommends accepting it: it grants nothing
  alone, and AGENTS.md's rule keeps it out of the repository, not off the account's own hosts.
  **Accepted by Terry the same day** (Q24: "all recommendations accepted").

### D135. A resident lease is released by the idle backstop until an exemption is built (#0330)

**Ended at #0353's install (1:01am Eastern, 2026-12-06), by D138 R8:** the backstop now leaves a
resident lease under D138 R4 and R5, and AGENTS.md's rule says so. What follows is the decision as
it stood.

**Decided, Terry, 2026-12-02: "all recommendations accepted"**, on the architect's recommendation,
after his "Keep your agentspace lease" met D122's backstop. RFC 2119 keywords; the capitals are
load-bearing.
- **The conflict:** the keeper's backstop (D122, D129, D130) releases every lease after 2 hours with
  no input from Terry, unless a turn is running, and has no way to exempt one lease. A resident
  lease, such as the architect's `xs` (D116, D131), is meant to outlive those gaps.
- **Until #0330 is built, a resident lease is released by the backstop like any other**, and the
  keeper makes a new one when Terry's next work session starts. A milestone MUST NOT be made only to
  hold the backstop off, since D129 counts real turns alone.
- **#0330, in Backlog, carries the exemption in direction:** a lease made resident at creation, left
  by the backstop, named by count in every idle line, and ended by a cap of its own. Its design is a
  numbered decision that changes D122's rule, for Terry's approval when the card is pulled in.

### D136. The Backlog becomes release epics v1.2 to v1.9, most pressing first

**Decided, Terry, 2026-12-02**: "replace the backlog cards with version epic cards. Triage all
cards and slot them into v1.02 on up. I don't like 47 grab bag cards, let's make a plan for most
pressing first"; then "set dependencies on previous release so they sort for me properly"; and,
after a turn on two digits, "nevermind then 1.2-1.9". RFC 2119 keywords; the capitals are
load-bearing.
- **48 Backlog cards, triaged by the architect, ranked by harm if left, then by how often it
  bites:**
  - **Already met by v1.0's stories, 8 cards:**
    - #0278 by #0295
    - #0281 by #0284
    - #0282 by #0292
    - #0285 and #0288 by #0296
    - #0286 by #0287
    - #0289 by #0294
    - #0290 by #0297

    Each carries a comment naming its story. **The board refused Bot's move from Backlog straight to
    Ready For Review** (HTTP 403), so on Terry's word ("You can move through In Progress to get to
    RFR") each went through In Progress to Ready For Review, for his approval. None is in a
    milestone, so no clock ran.
  - **The other 40 are folded whole into eight release epics and archived**, as D72 did:

    | Release | Epic | Cards | Theme |
    |---|---|---|---|
    | v1.2 | #0331 | #0330, #0316, #0319, #0269, #0314, #0325, #0270 | The keeper and hosts act safely, and nothing unmasked |
    | v1.3 | #0332 | #0309, #0311, #0312, #0318, #0321, #0323, #0305, #0310 | Conformance and state hygiene |
    | v1.4 | #0333 | #0320, #0322, #0327, #0328 | The box's last traces |
    | v1.5 | #0334 | #0298, #0304, #0300, #0299 | Measurement to size from |
    | v1.6 | #0335 | #0009, #0010, #0032 | Credentials and trust |
    | v1.7 | #0336 | #0280, #0315, #0317, #0014 | Hosts anywhere |
    | v1.8 | #0337 | #0274, #0313, #0275, #0272 | Windows hosts, finished |
    | v1.9 | #0338 | #0005, #0008, #0011, #0015, #0016, #0017 | Beyond one host a project |
- **Each epic `blocks` the next**, from #0329 (v1.1) to #0338 (v1.9), so they run in serial
  (AGENTS.md, "The board"). None is broken into stories until Terry says so.
- **v1.2 to v1.8 are ordered by how pressing they are.**
  - **v1.2 first**, since it is the code that releases leases and stops hosts.
  - **v1.6 to v1.8 are designed in direction only, or wait on a need:** v1.8 waits on a Windows
    project.
  - **v1.9 is the vision's far end**, and MAY be split into releases of its own when it is pulled in.
- **A card found during a turn is folded into its release epic when the turn closes** (AGENTS.md).
- **Changed 2026-12-03: the eight epics moved from Backlog to Ready For Work** at 9:13am Eastern,
  on Terry's word ("Yes, move them") once v1.1 was at a clean stop. Their order, their `blocks`
  and the rule that none is broken into stories until he says so are unchanged; a card found
  during a turn still starts in Backlog and is folded at the turn's close.

### D137. No idle shutoff shorter than 8 hours

**Decided, Terry, 2026-12-02, typed to the keeper: "extend all idle shutoffs to minimum of 8 hours
-- these EC2 shutdowns are way too aggressive"**, after the keeper's backstop stopped agentspace's
host twice that afternoon (3:21pm and 5:28pm Eastern). It changes D122's 2 hours and D11's
60-minute idle stop. RFC 2119 keywords; the capitals are load-bearing.
- **The keeper's backstop threshold is at least 8 hours.** The keeper set the laptop task's
  arguments to `-Watch -IdleSeconds 28800` and restarted the keeper.
- **A host's own idle stop is at least 480 minutes.** The keeper set `IDLE_MINUTES=480` by hand
  on agentspace's and ItineraryWatch's hosts; swimcoach's, stopped, still has 60.
- **Not changed, since none is an idle timer under 8 hours:** the 24-hour CloudWatch idle alarm
  (D58), the 8-hour default lease TTL, and `HORIZON_GRACE_MINUTES`, which counts past a lease's
  expiry, not idleness.
- **The repository still holds the old values** until a story changes them:
  - The keeper's `-IdleSeconds` default, 7200 in `agentspace-keeper`'s `args.rs`.
  - `IDLE_MINUTES=60` in `box/system/idle.conf` and `box/windows/idle.conf`.
  - The specs, docs and tests that cite them.

  Every `sync` writes the repository's `idle.conf` (`box/system/install.sh`), so until then a
  sync or provisioning MUST be followed by 480 set again and read back, and a keeper install MUST
  keep the task's argument (AGENTS.md).

  **Ended by #0341's install** (merged as b6482f2; installed 2026-12-03): the keeper's default is
  28800 and its task runs plain `-Watch` from 9:00am Eastern, and the repository's `idle.conf`
  and the idle checks' fallbacks are 480, which each host takes at its next `sync` by an operator
  built from b6482f2 or later. The operator embeds `box/system` when built, so the install MUST
  include it and every other installed program that embeds `box/` files: the operator went in
  before 9:09am and `agentspace-ssh-proxy` at 9:10am, once the old ones had written 60 to
  ItineraryWatch's host. The two
  interim steps above end with it; a host's first `sync` after the install is read back for 480.
- **Laid out in v1.1 as T02's one story, #0341 E1.1-T02-S01** (Terry, the same day: "Yes, add
  it"): the keeper's default to 28800, both `idle.conf` files to 480, and the specs and tests that
  state them, on the laptop since the keeper crate and the Windows tests need Windows. T02 is 1.5
  hours, so v1.1's milestone grows by 1.5 to 4.5 hours.
- **What a running turn's cap still adds (D129, D135):** a turn may run longer than 8 hours with
  no input from Terry, as v1.0-T04 did (11.5 hours), and its cap still holds the backstop off
  until it is spent.

### D138. v1.2's layout: two turns on the laptop, eight stories, and the resident lease's design

**Decided, Terry, 2026-12-03: "Yes, lay it out"**, the stories, rulings and the resident lease's
design being the architect's. **The design of #0330 (R1 to R9 below) is approved** (Terry, 4:48pm
Eastern the same day, "Yes to both", closing Q25 and Q26). The plan is #0331's plan
block and [plans/v1.2.json](plans/v1.2.json). RFC 2119 keywords; the capitals are load-bearing.
- **Two turns, each 3 hours, on the laptop with no lease.** Every story but S04 of T01 needs
  Windows: the keeper crate and its conformance lane, the operator's and the lease CLI's
  conformance, and `scripts\heavy-gate.ps1`. **T01-S04 (#0343, #0344) needs no Windows**; it is
  laid out on the laptop only because an EC2 turn would ask an `s` plan lease, which resizes
  agentspace's `xs` host and so releases the architect's resident lease and stops its session,
  for a 1-hour story, and would add a serial turn (Q26).
- **T01, four stories side by side, peak 7 agents with the dev lead:**
  - S01: the idle backstop's runner and reads (#0316, #0339, #0319).
  - S02: two holder races (#0269, #0340).
  - S03: the operator's `up` and `-InstanceType` (#0342, #0314).
  - S04: the files a build embeds and the Linux idle check's fallback (#0343, #0344).
- **T02, four stories side by side, peak 7, once every T01 PR is merged and Q25 is answered:**
  - S01: a resync's warnings in the provision log (#0325).
  - S02: the conformance harness's last unmasked prints and a pass-count flake (#0270, #0345).
  - S03: the lease CLI's resident lease (#0330, R1 to R3).
  - S04: the keeper's backstop leaves a resident lease (#0330, R4 to R8). It edits the idle code
    T01-S01 changes, so T01-S01 `blocks` it.
- **The rulings, each the architect's for its story:**
  - **J1 (#0316):** each child of the idle runner runs in a Windows job object that kills on close,
    joined before the child can start a process of its own; the bound's kill ends the job, so
    every descendant ends whatever its parent did.
  - **J2 (#0339):** the tree-kill test waits on a marker the tree writes at its start, not a
    wall-clock window, and still fails on a plant that kills the whole tree.
  - **L1 (#0319):** a link at `<profile>\.claude` itself, as at `.claude\projects` or below, fails
    the check as R8 of v1.0-T03 does (`reason=A link was found.`). The profile folder itself is not
    in scope.
  - **K1 (#0269):** when step 7's exit-state read says running and a later read of the creation
    time or command line fails, the exit state is read once more: exited, the start is reported as
    a start whose process exited at once, the line a process found exited at the first read gets;
    still running, `runs unrecorded` as today.
  - **K2 (#0340):** a holder record that could not be read holds its host's turn: no start, no
    `lost` line, and the next pass reads it again. From the third pass in a row that cannot read
    it, each pass writes one `failed step=record host=<p>` line, and still starts nothing.
    **Ruled on the implementer's pin note (architect, 2026-12-03, for #0347):** K1 adds no line
    text: the start's `failed` line keeps today's three reasons (exited at once, command line
    unread, could not be opened), the exit state read once more on the same handle and never by
    PID. **That read waits up to 1 second** (architect, the same day, on the implementer's
    measurement): on real Windows an exiting process's command line is gone before its process
    object is signaled, so a read that did not wait still said running, in 2 of 5 and 3 of 8 gated
    runs; waiting, 20 of 20 passed. The wait is only on the path where a read after the first
    failed, and a timeout reads as still running. K2's line is the pass's own `failed` form, not `step=record`, which is `idle.log`'s and the
    guard's vocabulary: `<time> failed lease=- alias=- pid=- host=<host> reason=The holder record
    could not be read in <n> passes in a row: Windows error <code>.`, from the third pass in a row,
    the code a number alone. Passes 1 and 2 write no line of their own. The count is in the watching
    keeper's memory, per host: a turn that reads the record resets it, as does a pass whose turns
    leave out that host; a one-pass run never reaches 3.
    **Amended on the review of #0347 (architect, 2026-12-03, 8:29pm Eastern):** the count resets on
    every pass that reaches step 7 and does not fail to read that host's record, a pass with no
    hosts at all included; a pass that stops before step 7 neither counts nor resets. As first
    built, a pass reaching step 7 with no turns did neither.
  - **O1 (#0342):** `up` tries its host's `provision.lock` without waiting before it starts a
    stopped host. Held, it starts nothing, prints
    `agentspace: A provisioning run or resize for '<project>' is under way; the host was not started.`
    on stderr and exits 1. Free, it goes on as today and holds nothing. A running host is unchanged.
    **From the architect's sweep before T01 (2026-12-03):** a connection's start is
    `agentspace-ssh-proxy`'s own `up` (lib.rs), not `operator up`'s; both call the shared
    start-and-wait step. The lock is tried in both `up`s, never in the shared step, since a
    provisioning run's own start runs there under the lock it holds. #0348's cases run both.
    **Recorded at #0348's merge (architect, 2026-12-03, 9:23pm Eastern), on its reviewer's
    caveat:** the try comes before the host's state is read, so a lock that cannot be tried (a
    folder at its path) fails `up` on a running host too, where `up` succeeded before. That is
    accepted as built: a lock that cannot be tried MUST NOT be read as free, and operator.md,
    `up`, step 1a, says so. "A running host is unchanged" above holds for a lock that is held or
    free.
  - **O2 (#0314):** `-InstanceType` refuses a type whose family (the part before the dot) is not
    one of the latest-generation C, M or R families the lease's size map uses (`c9g`, `m9g`,
    `r9g` on `linux/arm64`; `c8a`, `m8a`, `r8a` on `amd64`), T class among them, with a usage
    error that names the rule, before any AWS call. Its tests' `t3.micro` becomes a refused value.
    **Ruled for #0348 (architect, 2026-12-03):** the families are per platform, `-Platform`
    deciding (`linux/arm64`: `c9g`, `m9g`, `r9g`; `linux/amd64` and `windows/amd64`: `c8a`, `m8a`,
    `r8a`), and the message names that platform's. The check comes after the "applies to deploy
    alone" refusal, so a flag on the wrong command is reported as that whatever its value.
  - **S1 (#0325):** each warning the resync's `sync` gives reaches `provision.log` as a line of its
    own, `resync warning <message>`, masked as the log's other lines are, before `resync done`.
    **Ruled for #0350 (architect, 2026-12-05):** the line keeps provision.log's grammar,
    `<time> resync warning reason=<message>`, the message masked as every `reason=` is; operator.md's
    grammar gains only `warning` as an outcome of the `resync` step.
    **Ruled again for #0350 (architect, 2026-12-05, on T04's dev lead's finding):** the swap step's
    warning is not one of `sync`'s own warnings but `install.sh`'s stderr line, which `sync` passes
    through, so S1 covers it this way: during the resync's install alone, the install's stderr is
    read line by line, each line passed through to the run's stderr unchanged as it arrives, and
    each line that starts `install.sh: warning: ` also gives `resync warning reason=<the rest of
    the line>`, masked as every `reason=` is. No other line is logged, the exit code and the
    passing through are unchanged, and `sync`'s own warnings stay logged as first built.
    **Ruled a third time for #0350 (architect, 2026-12-05, replacing the line-by-line reading
    above and ruling 4's drain):** the Windows check of PR #232 found that the operator built with
    a watched ssh (a piped stderr read on a thread of its own) took about 4.5 s longer at every
    child start, aws and ssh alike, on Terry's laptop, while the watched ssh itself was never
    called on those paths; the cost followed the code's presence in the binary, not its running
    (PR #232's comments, steps (a) to (h)). So the operator MUST NOT read a child's stderr through
    a pipe for S1. Instead: `install.sh` writes each `install.sh: warning: ` line to its stderr as
    before and also appends it to a warnings file on the host, which it empties as its first
    action, and whose write failure never changes its exit status; after the resync's install
    exits 0, the operator copies that file back with one plain `scp` and logs each such line as
    `<time> resync warning reason=<the rest of the line>`, masked as every `reason=` is, before
    `resync done`. A failed copy or read logs one `resync warning` saying the warnings could not be
    read back, and the resync still ends `done`. A failed install makes no copy. A platform with no
    warnings file (`windows/amd64`) makes no copy. The install's stderr passes through unchanged,
    inherited as for every other ssh. `agentspace-run` and `agentspace-operator-api` gain no
    watched ssh. An install of this change MUST rebuild and install every program that embeds
    `box/` (AGENTS.md, the #0341 rule).
  - **B1 (#0343):** each of `agentspace-platforms` and `agentspace-windows` embeds exactly the
    files a list in its crate names. Any other file under its folder is not embedded and gives one
    `cargo:warning` naming it; a listed file that is missing fails the build.
    **Ruled for #0349 (architect, 2026-12-03):** `agentspace-windows` leaves out its tracked
    `box/windows/tests` folder with no warning only because its list names that exclusion, and the
    sync crate's tests compare against the embedded set, the list, not a walk of every file, so the
    build and the tests agree on what ships.
  - **B2 (#0344):** the Linux idle check takes a value that is not all digits, for any of its three
    settings, as missing, so it falls back to the script's own default (480, 6 and 15), as the
    Windows check does.
  - **C1 (#0270):** as the card says; an edit auto mode refuses goes to the architect, which brings
    it to Terry, and MUST NOT be retried otherwise (architect.md, Running a turn, step 12).
  - **C2 (#0345):** the case counts the passes the keeper's own log records, not a time window.
- **#0330, the resident lease, approved (Q25):**
  - **R1 (amended by D139, E2: a resident lease takes `xs` or `m`):** `agentspace lease create --resident` makes a resident lease. It takes size `xs` (D131);
    `--resident` with another `--size`, or with `--plan`, is a usage error, exit 2. Its TTL defaults
    to 24 hours, the maximum (D24), and `--ttl` applies within the range.
  - **R2:** the lease's record and its document carry `"resident": true` for a resident lease and
    no `resident` member otherwise, so every record written before stays valid. `renew` keeps it,
    and nothing adds or removes it after `create`. The lease state schema gains the member.
  - **R3:** `get` and `list` show it, as a member of the document.
    **Ruled for #0352 (architect, 2026-12-05), correcting the architect's acceptance of v1.2-T04's
    pin P8 the same morning:** R2 and R3 add an output member, `resident`, and `resident`, a new
    value of the error document's `field`, so by lease-api.md's Versioning they make **contract
    v3**, as D87 made v2: every schema's `$id` and title carry `v3`, v2's schemas and samples are
    kept unchanged under `schemas/v2/`, and lease-api.md gains "Changes from v2" in the form of
    "Changes from v1", in place of P8's "Changes in v1.2, within v2". Every document v1.2 prints for
    a command line without `--resident`, and every `get` and `list` with no resident lease in the
    state file, MUST validate against v2's schemas as v1.1 left them, and a test shows it.
    **The state file:** the state schema forbids unknown members, so a program built before v1.2
    refuses a state file that holds a `resident` member. The design stands, as R2 approved it. At
    the install, every program that links `agentspace-state` (`cargo tree -i agentspace-state`)
    MUST be installed in one step, and docs/state.md MUST say that a rollback to a build before v1.2
    first removes every `resident` member from the state file by hand.
  - **R4:** the backstop's act releases every ready or pending lease whose document has no
    `resident` member. Then, with no live resident lease left, it runs `down -All -Quiet` as today;
    with one or more, it runs `down -Host <project> -Platform <os/arch> -Quiet` for each running
    host that holds no live resident lease, in the registry's order, and leaves the others running.
    Its rulings for #0353 (every chosen host downed, a failed down left to the guard, the plain
    act's warning forgotten once its releases succeed) are under R5, below.
  - **R5:** **the resident cap.** Once Terry's last input is older than `-ResidentSeconds`
    (hidden, 86400 by default, at least `-IdleSeconds`), the act treats every lease as plain: a
    resident lease is released and `down -All -Quiet` runs, after a warning `W` ahead as today.
    **Ruled for #0353 (architect, 2026-12-05, on T04's second dev lead's pin note):** a warning
    records the act it announces (the plain act at the idle deadline, or the whole act at the
    cap), and lapses when the act due changes; an act runs only after a warning for that same act
    at least `W` ahead. While a resident lease is live, the transcripts are read over
    `-ResidentSeconds` plus 1 hour. R4's per-host down runs for every host it chose even when one
    fails, and the check then fails at `step=down` naming the first failure's exit, so one failed
    down never leaves the others running. The backstop does not retry a failed down: once the plain leases are released, that host holds no live lease, and the guard (D56) stops it after its grace; and once every plain release has succeeded, the plain act's warning is forgotten even when a down fails, so a lease made later gets a warning of its own, `W` ahead. A lease's host is matched by its project and platform
    against `status -All`'s host names, and the order is the registry's, pinned in the PR.
  - **R6:** every `idle warning` and `idle acted` line gains `resident=<n>`, the live resident
    leases the act leaves (0 past the cap), and names no lease ID or alias.
  - **R7:** the guard (D56) is unchanged, since a resident lease is a live lease and explains its
    host. A host's own idle stop (D11, 480 minutes from D137) is unchanged too, and still stops a
    resident lease's host with no session and no CPU work.
  - **R8:** D122's rule in AGENTS.md ("A resident lease, the architect's own included, is released
    like any other") changes at the install to R4 and R5, and D135 ends then.
  - **R9:** **the live check, at the install,** on agentspace's host: a resident and a plain lease
    through one act of the backstop, the plain one released and the resident one kept. It MUST
    NOT wait out 8 hours of Terry's silence: S04's pin note proposes how it is run with a shorter
    threshold, and the architect rules on it before the install. Anything that changes his logon
    task needs his yes first. It replaces #0330's "2-hour gap", which predates D137.
    **Ruled for #0353 (architect, 2026-12-05):** the check creates no lease. A second keeper runs
    by hand beside Terry's, whose logon task is untouched, with the real `USERPROFILE` and a
    throwaway `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR`. The state folder holds a hand-written
    `leases.json` of two driverless `pending` records for agentspace, one with `"resident": true`.
    `AGENTSPACE_GUARD_CMD` is a stand-in, and `AGENTSPACE_IDLE_OPERATOR_CMD` is a wrapper that passes
    `status` to the real operator and refuses every `down` with exit 1, recording each refused down
    as a count and project names only. The keeper runs `-Watch` with `-IdleSeconds 120` and a short
    warning lead. Passing means `idle warning ... resident=1`, then `idle acted ... released=1 of=1
    down=0 resident=1`, no down asked, and the plain record released while the resident one stays.
    `AGENTSPACE_STATE_DIR` does not move `hosts.json` or `projects.json` (state.md), so the
    programs read the real registry in place, and a `lease create` under the throwaway state could
    resize or provision against a lease file that lacks the real leases, which is why none is made.
- **T01's close (Terry, 2:15am Eastern, 2026-12-04: "Close, carry S01"):** T01 reached its 10:00pm
  cap with S02, S03 and S04 merged (#228, #227, #226). S01 (#0346, PR #225 at 49cf569) failed its
  J2 loaded run 4 of 5; a 20-iteration reproduction showed two tests' wall-clock preconditions
  failing under load (`ready.txt` and `root-done.txt` not reached inside the runner's 10 s bound),
  never the kill (docs/runs/v1.2-t01.md). **S01 is carried into T02** as its first story, its PR
  left open: the fix is in the tests, whose preconditions MUST be met under the two-heavy-lane
  load with a margin, waiting on the markers as J2 says, and its 5 of 5 loaded run is redone at
  the new head. T02-S04 (#0353), which #0346 blocks, waits on it within T02. T02's layout is
  re-planned at its start (D29), and starts only on Terry's word.

### D139. EC2-first development: the host sized for the session, a Linux-clean workspace, a Linux gate and a laptop runner

**Decided, Terry, 2026-12-04:** "Set up first" (8:47pm Eastern), then his choices of the
architect's two recommendations (8:52pm): "m all session" and "Laptop runner". He asked for as much
development as possible on `linux/arm64` EC2, with the Windows laptop used only for
Windows-specific work. RFC 2119 keywords; the capitals are load-bearing.

**What was measured first, on agentspace's host from an archive of `main` at ab57aa7:**
- **4,469 of the 4,527 crate tests that build on Linux pass** (corrected the same day by #0357's
  dev lead and checked by the architect: the log printed `lease_plan`'s run a second time inside
  the cli's isolation guard's failure, and the first count, 4,510 of 4,569 with 59 failing, took
  it twice). The 58 that fail all assume
  Windows: 42 make a key or CA kept from other users, which is built for Windows alone; 8 start
  Windows PowerShell; 7 test the keeper's scheduled task; the rest expect Windows path or time
  forms. None is a product defect on the laptop.
- **Two pieces do not build on Linux:** the keeper's 20 integration test programs, whose shared
  helper (`tests/common/guard.rs`) links `kernel32` unconditionally, and the operator's
  `src/retire/tests.rs`, which uses `std::os::windows`.
- **The conformance suite tests the Windows programs**, and `scripts\heavy-gate.ps1` uses
  Windows mutexes, so both stay the laptop's.
- **One debug build of the workspace's tests took 9.3 GB** and filled the then 20 GiB root
  filesystem; with debug information off it took 3.3 GB. The host was grown to 50 GiB on Terry's
  word (AGENTS.md, Growing the box's disk). `/tmp` on the host is a 1.9 GB tmpfs.

**The rules:**
- **E1, where work runs:** a turn runs on agentspace's EC2 host (D134). A story that changes a
  program the laptop runs (the operator, the lease CLI, the keeper, `agentspace-ssh-proxy`) or the
  conformance suite is built and tested on the host, and gets **a Windows check on the laptop at
  its pull request's head before the merge** (E4). Only a story whose work cannot be done or
  tested on Linux at all (a change to Windows-only code with no Linux-testable part, or the
  conformance suite itself) MAY be laid out on the laptop, and its card MUST name why.
- **E2, the host's size for a work session:** the keeper makes the architect's lease at `m`, not
  `xs`, when Terry's work session starts, so a turn's plan lease of `m` or smaller is placed on
  the same host with no resize (lease-api.md: a host is refused only when it is smaller than the
  size asked). **D138's R1 is amended: a resident lease takes `xs` or `m`**, and `--resident`
  with any other size, or with `--plan`, is a usage error, exit 2; #0352 builds it so. A plan
  sized `l` or `xl` resizes the host, which restarts it and ends the architect's session, so such a
  turn MUST be brought to Terry before its lease is asked. Between sessions the backstop releases
  the lease as today (D122, D137).
- **E3, a Linux-clean workspace:** `cargo test --workspace` MUST build and pass on
  `linux/arm64`. Every test that needs Windows is gated `#[cfg(windows)]` (or its module is), and
  none is deleted; the Windows counts MUST be unchanged on the laptop. The keeper's integration
  tests, which drive a Windows program, are gated whole.
- **E4, the laptop runner:** for a story under E1's Windows check, the keeper starts a laptop
  session, `Agentspace Inception <release> <turn> Windows runner (laptop)`, once the story's PR is
  open. From a `git archive` of the PR's head it runs, through `scripts\heavy-gate.ps1`, the
  touched crates' tests (the Windows-only ones included), the conformance lanes the story names,
  and any loaded run the story's rules ask, then posts the counts as a PR comment. It writes no
  code and pushes nothing; a failure goes back to the dev lead. The architect merges only after
  the comment.
- **E5, the Linux gate:** `scripts/heavy-gate.sh` is the host's heavy-run gate, three slots as on
  the laptop, held with `flock`, writing `<Out>/<Name>.exit` with the exit code and times as the
  PowerShell one does. Each run builds in a folder of its own on the root filesystem, never under
  `/tmp`, from its own `git archive` extraction (D138's finding on shared targets), with
  `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0` unless the story needs debug
  information.
- **E6, the layout:** the setup is v1.2's T02, ahead of the laid-out turn, which becomes T03 with
  #0346's carry first in it (D138, T01's close). T02 runs on agentspace's EC2 host under an `m`
  plan lease, after the architect's lease is moved to `m` (E2), which restarts the host once:
  - **E1.2-T02-S01: the workspace's tests clean on Linux (E3).** Built on the host; its Windows
    check (E4) shows every crate's Windows counts unchanged.
  - **E1.2-T02-S02: the Linux heavy gate (E5)**, with tests of its own (three slots, a fourth run
    waits, a dead holder's slot is free, the `.exit` file's form). Linux alone.
  - The architect updates architect.md, the dev lead's brief and the keeper's handoff for E1, E2
    and E4 beside the turn.
  - **T03 is the turn laid out as T02 in D138**, its stories renamed `E1.2-T03-S01` to `-S04`,
    with #0346's carry first; it is re-planned under E1 at its start, and starts only on Terry's
    word.

### D140. v1.2's last stories as two turns at once: T03 on the laptop, T04 on EC2

**Decided, Terry, 2026-12-05:** "Let's restart all work" (10:02am Eastern), then his choice of the
architect's recommendation, "Parallel" (10:03am), between running the laptop-only and EC2 halves
side by side or one after the other. RFC 2119 keywords; the capitals are load-bearing.

**Why:** D139's T03 was re-planned under E1 at its start, as D139 said. Two of its stories have no
part Linux can build or test, and the rest are Linux-testable, so the turn splits by where it runs.

**The rules:**
- **P1, T03 on the laptop:** 3 hours, no lease, its dev lead `Agentspace Inception v1.2 T03 dev
  lead (laptop)`, started by the keeper. Its stories:
  - #0346 (E1.2-T01-S01, carried; PR #225 at 49cf569): the Windows job objects (J1), the tree test
    (J2) and the linked `.claude` (L1). Its fix is known: the two tests whose wall-clock
    preconditions failed under load (v1.2-T01's run record, S01) wait on markers the tree writes,
    with a bound that holds under load; then the 5-of-5 loaded run is redone.
  - #0351 (E1.2-T03-S02): the conformance harness's unmasked prints (C1) and the watch log's pass
    count (C2). The conformance suite is the laptop's (D139 E1).
- **P2, T04 on EC2:** 3 hours on agentspace's host under an `m` plan lease, its dev lead
  `Agentspace Inception v1.2 T04 dev lead (EC2)`, started by the keeper. Its stories keep their
  names, since a name carries the earliest turn whose entry requirements the story meets (D29):
  - #0350 (E1.2-T03-S01): a resync's warnings in the provision log. Windows check: the sync and
    operator crates, and the operator lane's provision files.
  - #0352 (E1.2-T03-S03): the lease CLI's resident lease (R1 as D139 E2 amended it, R2, R3).
    Windows check: the cli crate and the lease-cli lane.
  - #0353 (E1.2-T03-S04): the keeper leaves a resident lease (R4 to R9). It also carries #0356,
    keeper.md's Watching step 4 table, since it edits keeper.md's idle sections. It starts only
    once #0346 is merged, as #0346 `blocks` it. Windows check: the keeper crate and the keeper lane.
  - **E1.2-T03-S05, new: #0355**, the Linux idle check's cap on `IDLE_MINUTES` at 9 digits.
    Linux alone: it changes no laptop program's code, and `box/tests` run on the host.
- **P3, the Windows check on EC2 stories:** each story's laid-out runner subagent becomes the
  laptop runner's run (D139 E4), over the crates and lanes P2 names. A conformance case is written
  on the host and parse-checked there with PowerShell 7.7 (installed on agentspace's host by the
  architect, 2026-12-05); it runs only on the laptop. A failure the runner finds goes back to T04's
  dev lead.
- **P4, two turns at once:** AGENTS.md's gate, a turn starts only when every PR of the turn before
  is merged, is set aside for T03 and T04 on Terry's word. Each turn has its own dev lead, milestone
  (`v1.2-T03`, `v1.2-T04`, 3 hours each) and watchdog. Their stories touch no file in common except
  the keeper's idle code and keeper.md, which #0346's `blocks` on #0353 orders. `v1.2`'s cap is
  unchanged at 16.98 hours, since the two turns share one 3-hour window in place of D139's T03.

## v1.3: conformance and state hygiene

### D141. v1.3's design calls: the rulings its stories cite

**Decided by the architect, 2026-12-06, on Terry's word to lay out v1.3 (#0332)** ("lay out v1.3
(#0332) on my word, given here: settle the handoff's design calls as numbered decisions from
D141"). Each ruling was read from the code at af3b2de before it was written (handoff-v1.2.md: a
ruling that rests on an account of the code is checked against the code first). RFC 2119 keywords;
the capitals are load-bearing.

- **A1, #0354's operator half is measured first, not rebuilt.** Both operator cases the card names
  now time a warmed copy: `seam_and_hygiene.rs`'s
  `an_aws_variable_naming_a_file_that_is_no_program_fails_at_once_with_no_dialog` runs through
  `Rig::signed`, whose copies `rig.rs` passes to `warm` (cbcefea), and `error_mode.rs`'s
  `bootstrap_with_an_ssh_that_is_not_a_program_fails_at_once` through `Home::signed`, which warms
  its copy the same way. Both failures predate cbcefea, and the 4.5 s first start it removed MAY
  explain them, the 6.36 s case wholly and the 10 s case with the load's share. So the story first has the laptop runner run each case 20 of 20 alone and
  5 of 5 beside two heavy lanes through `scripts\heavy-gate.ps1`, with the loads' CPU sampled for
  the whole loop (v1.2-T03's finding), and the card's plant (the error mode left default) shown to
  fail each.
  - **If every run passes,** the operator half is met by cbcefea, and the run record says so with
    the counts. No code changes for it.
  - **If any run fails,** the case is made to tell slow process creation from a dialog, as the card
    says, and the runs are redone at the new head. The estimate holds one such round.
- **A2, #0354's box half is the sampler's own wait, not a test's bound.** "The sampler wrote no
  start line within 5 seconds" is `box/system/agentspace-sample`'s `START_WAIT_S`, which `start`
  waits before it sends the sampler SIGTERM. A sampler slowed by load meets it, and the product
  then refuses a sound start.
  - **`START_WAIT_S` becomes 15 seconds**, and footprint.md states the wait, which it does not
    today.
  - **A sampler that writes no start line is still sent SIGTERM**, and `start` still exits 1 with
    its message, shown by a case with a stand-in sampler that never writes one. A plant that sets
    the wait to 0.5 s fails the loaded run.
  - **Done when** the case passes 20 of 20 alone and 5 of 5 beside two compile loads through
    `scripts/heavy-gate.sh`, with the loads' CPU sampled for the whole loop.
- **A3, #0360:** as #0359 did for `IDLE_MINUTES`. A `BUSY_CPU_SECONDS` of more than 9 digits is
  taken as missing, so 6. Cases at 7 and 5 CPU-seconds for a 10-digit and a 20-digit value, and a
  plant that removes the cap fails them.
- **A4, #0361 and #0364:** the bounded retry v1.2-T02 gave `driver-ec2`, under `#[cfg(unix)]`, in
  test code alone, as one helper in `go.rs`'s test module that both tests use. Each test passes
  20 of 20 beside a load through `scripts/heavy-gate.sh`. **No Windows check:** every change is
  under `#[cfg(unix)]` in test code, so the host's `cargo check --tests` and clippy of
  `agentspace-sync` for `x86_64-pc-windows-msvc` stand in (architect.md, Reviewing a pull request).
- **A5, #0305: state.md stands, and the code changes.** The host registry is shared by every
  program as the lease state file is, its writer retries under its own lock as the lease state
  file's does, and state.md's 10 seconds is older than the registry writer's use of the keeper's
  5-second `write_atomically` (#0294).
  - **`agentspace-state` gains a public writer that takes its wait**, and `write_atomically` keeps
    5 seconds for the keeper's JSON files. `agentspace-hosts`' `registry.rs` calls the new writer
    with 10 seconds.
  - **A test shows the registry's bound:** the registry's wait is one named constant of 10 seconds
    that the writer passes, and `agentspace-state`'s stand-in replace shows a passed wait is the
    one honored, on Linux and Windows alike.
  - **Windows check:** the `agentspace-state` and `agentspace-hosts` crates' tests.
- **A6, #0310: a verbatim or long target is read, not refused.**
  - **A path that starts `\\?\`** is passed to `FindFirstFileW` as given, and the wildcard check
    applies to the part after the prefix.
  - **An absolute path of 260 UTF-16 units or more** without the prefix gets `\\?\` before the
    call, or `\\?\UNC\` in place of a leading `\\` for a share.
  - **A `*` or `?` after any prefix is still refused**, as today, and any other form is unchanged.
  - **Cases:** a delete-pending target at a verbatim path and one at a long path are each waited
    out and then replaced. A plant that restores today's refusal fails both.
  - **The POSIX rename's absolute name takes the same prefix** (architect, 2026-12-06, for
    E1.3-T01-S03): with only `FindFirstFileW` changed, the long-path case still failed, because
    `SetFileInformationByHandle` with `FileRenameInfoEx` refused the long unprefixed name with
    Windows error 206 (`ERROR_FILENAME_EXCED_RANGE`), read as Other, before the target was reached.
    One rule, `long_form`, MUST give both calls their name. The `MoveFileExW` fallback, used only on
    a file system that refuses POSIX semantics, keeps the classic limit; #0380 holds it. `long_form`
    does not normalize `/` or `..`. **D144 C8 ended the fallback's classic limit** (E1.4-T01-S01):
    its names are made absolute and then take `long_form`.
  - **On the laptop:** the change and its cases are Windows-only code with no Linux-testable part
    (D139 E1).
- **A7, #0323: one anchors checker, `cargo xtask anchors`.**
  - **It is a Rust subcommand of the existing `xtask` crate**, so it runs wherever cargo does, the
    host and the laptop alike, with no PowerShell. D28 binds product code; this is a process tool,
    put in the one place that already builds on both.
  - **What it checks:** every tracked `*.md` file (`git ls-files`), and in it every link to a
    `.md` file or to the same file that carries a `#` fragment. The fragment is checked against the
    target's headings, by GitHub's rule: lowercase; every character that is not a letter, digit,
    space, hyphen or underscore dropped; spaces made hyphens; a repeated heading gaining `-1`, `-2`.
    An explicit `id` (`<a id="...">`) is checked too. A link inside a code span or a fenced block is
    not a link.
  - **Its exits:** 0 with no broken link; 1 with one `<file>:<line>: <link>` line per broken link;
    2 when a file cannot be read. D144 C6 widens exit 2 to "the check could not run or report".
  - **Unit tests on planted documents:** a broken fragment found, a good one not, a repeated
    heading's `-1`, an explicit id, and a link in a fence ignored.
  - **The three history links** (decisions.md, runs/e0.05-t04-s01.md, runs/e0.10-t05-s01.md) are
    pointed at the anchor they meant, and their prose is otherwise unchanged. The checker reports 0
    broken on the head. Its count is the only count: the two uncommitted checkers' disagreement ends
    with it.
  - **It gates by review, not by CI**, since the repository has no CI. A dev lead MUST run it before
    pushing a PR that changes a `.md` file, and the architect MUST run it in that PR's review.
    architect.md, Reviewing a pull request, gains the step with the merge.
  - **No Windows check:** it is a process tool, and the laptop runs it as it runs every cargo
    command.
- **A8, #0365: the names come from .NET when the variables are empty.**
  - **Sources:** `scan-identifiers.ps1` takes the computer name from `$env:COMPUTERNAME`, else
    `[Environment]::MachineName`, and the user name from `$env:USERNAME`, else
    `[Environment]::UserName`, which hold on Linux and Windows alike.
  - **A name still empty after both fails the scan, exit 2**, never a pattern that matches every
    line.
  - **`scripts/test-scan-identifiers.ps1`** plants a line holding the host name and one holding the
    user name, each found, and a clean diff, which gives no hit. It runs on the host with
    PowerShell 7.7.
  - **Windows check:** that test script alone, on the laptop.
- **A9, #0318:** as the card says. Plant p17 changes `.any(` to `.all(` at R7.1's check
  (`crates/agentspace-driver-ec2/src/reasons.rs`, line 101 at af3b2de).
  - **Tags:** the runner's p17 run finds which lease-cli cases fail, and those carry its tag. If
    none fails, a case is added that p17 fails (`xs` asked on `linux/arm64`, a size `windows/amd64`
    does not hold).
  - **Done:** `plant-verdict.ps1` gives exit 0 for p17, and conformance.md's plant table gains its
    row.
  - **Where:** the tags and the row are written on the host and parse-checked there; the lease-cli
    lane and the plant run go to the laptop runner (D140 P3).
  - **Changed 2026-12-06 (architect, at #0375's review, PR #245):** the fallback example above was
    wrong. `xs` on `linux/arm64` takes `size_unmet`'s `Some` arm, so only `xs` asked on a platform
    that is not supported reaches line 101; the tagged cases are Z2 and M2, each `xs` on
    `windows/arm64`, and no case was added. p17's one definition is its `$defs` entry in
    `conformance/lease-cli/plants/make-plants.ps1`, and a patch of it MUST NOT be kept, since two forms
    of one plant can drift. The runner's p17 lane failed exactly those 4 results (plant-verdict
    exit 0).
- **A10, #0321: the signed rig skips as `host_signing` does.**
  - **The skip:** when `ca` refuses because the test process is elevated, `Rig::signing` prints
    `skipped: the test process is elevated, so ca refuses to create a CA`, and every case that uses
    the rig returns at once. Any other failure of `ca` still fails the case.
  - **What SKIP means:** Rust's test harness has no skip state, so "reported as SKIP" is that line.
    The runner's PR comment counts the `skipped:` lines beside the passes.
  - **The case:** the rig's judgment of `ca`'s output is one function, tested on a planted elevated
    refusal (a skip) and a planted other failure (a failure).
  - **No elevated run is asked of Terry:** it would need his click on Windows' elevation prompt,
    and the judgment is shown without one. This replaces the card's "an elevated run of the
    operator's tests shows".
- **A11, #0363:** as the card says. The fake lease CLI marks every lease it releases as released,
  so a later check reads them so. The test's name and words say what the real CLI does: the
  warning is forgotten and the host left to the guard (D138 R4, 1f79af7). There is no behaviour
  change.
  - **Where:** it is written on the host and compile-checked there for `x86_64-pc-windows-msvc`,
    since the keeper's integration tests build only on Windows (D139 E3).
  - **Windows check:** the keeper crate's tests.
  - **Changed 2026-12-06 (architect, at #0377's review, PR #244):** the marking is opt-in. The
    fake marks a lease released only in a test that asks for it (`World::releases_mark`), and only
    on a release answered exit 0 or 3, as `idle.rs` counts one; every other test's releases change
    nothing, as before. The test, a unit test in `idle_tests.rs`, runs on Linux, so its plant (a
    fake that marks nothing) was run on the host, and "Where" above applies only to the Windows
    compile check. `after_an_act_the_warning_is_forgotten` still leans on a fake that never
    releases; it is #0388.
- **A12, #0311 then #0309: processes by identity alone, and nothing ended that cannot be tied to
  a root.**
  - **#0311 first:** `keeper-common.ps1`'s `Test-Alive` takes a root, a `Process` with its handle
    taken or `New-OwnRoot`'s PID and creation time, and compares the start time. Given a PID alone,
    it throws, so every caller (about 30, in 7 files) and `test-keeper.ps1`'s start-time read are
    converted. A case with a live decoy at a root's PID and another start time reads not alive,
    shown failing on today's helper.
  - **#0309 then reads the snapshot's three properties alone:** `ProcessId`, `ParentProcessId` and
    `CreationDate`, asked for by name (`-Property`), and no other.
  - **A process whose parent PID is a case root's, created after that root, is the case's own,**
    even once the root is gone, and is ended by its PID and creation time through `New-OwnRoot`.
  - **A process created inside the case's window whose parent is gone and was never a root is
    reported as possibly left behind, and MUST NOT be ended:** it can be anything of Terry's
    started in that window.
  - **Every failure mode is designed before the code** (architect.md, Breaking an epic, step 8).
    The implementer's pin note says how each of the card's three plants is made and found (a
    launcher started through WMI that hangs, a holder neither recorded nor in a result file, an
    orphan of a dead root), what a snapshot that cannot be read does (the check fails, never reads
    as clean), and how a case shows no other property is read. The architect rules on the note
    before the code.
  - **#0311 `blocks` #0309**, since #0309 uses #0311's root.
  - **The architect's ruling on #0309's pin note** (2026-12-06, for E1.3-T01-S02, #0367; the note is
    in its PR body):
    - **A claim is a root when it is tied by time** (Q1): `launcher <pid>` is pinned at capture, and
      kept only when the PID's creation time falls between its request's and its claim's, within
      1 ms. A hung launcher and a holder with neither record nor result are then the case's own.
    - **Only a pinned dead root is walked** (Q2), which narrows the bullet above: a root registered
      while its process ran is pinned by a handle, so its PID cannot be reused and its children are
      its own. The children of a dead root that was never pinned are reported as possibly left
      behind and MUST NOT be ended, since its PID may have been reused by a process that also ended.
    - **Possibly left behind is a warning line that fails nothing** (Q3), carrying a PID and seconds
      into the case alone. The plant cases are where the finding is asserted.
    - **An unreadable snapshot throws, and the file exits 1** (Q5), so the lane fails; nothing is
      ended or reported from a failed read.
    - **Two gaps are recorded in conformance.md, not closed** (Q4, Q6): a WMI-born launcher that
      hangs before its claim, and a grandchild whose parent died unpinned. Each needs more than the
      three properties.
- **A13, #0312: the cause first, then a guard either way.**
  - **The search:** T01's dev lead searches the laptop's session transcripts for `$H` around
    10:58pm Eastern, 2026-11-28, during v1.0-T00-S01, and reports the command's shape alone,
    masked.
  - **The guard:** `conformance/lease-cli/harness.ps1`'s `New-ConformanceHome` and
    `Assert-ConformancePath` refuse a home path that holds `$` or `%`, an unexpanded variable in
    either shell, with a case for each.
  - **The tasking rule:** a home path is built in one shell, never by mixing bash and PowerShell
    quoting. It goes into every v1.3 brief.
  - **Not found:** the guard and the rule still land, and the card's record says the run was not
    found.
- **A14, estimates and caps from v1.2's measured times, not 3 hours by default.**
  - **A Windows check counts in its story's estimate:** a narrow one (one crate's tests, or one
    script's) takes 30 to 70 minutes on the laptop, and a whole workspace about 1.5 hours.
  - **A story with no Linux-testable part counts at least one Windows round of the same length.**
  - **v1.3 has no workspace-wide Windows run.**

### D142. v1.3's layout: T01 on the laptop beside T02 on EC2, then T03 on EC2

**Decided, Terry, 2026-12-06:** "lay out v1.3 (#0332) on my word", then, by 12:42pm Eastern, his
choice of the architect's recommendation, "T01 and T02 together, then T03" (Q27), over all three at
once or one after another. The stories, staffing and caps are the architect's. The plan is #0332's
plan block and [plans/v1.3.json](plans/v1.3.json). RFC 2119 keywords; the capitals are
load-bearing.

**The rules:**
- **L1, three turns by where they run** (D139 E1, D140):
  - **T01, on the laptop:** the stories with no Linux-testable part: the keeper conformance cards,
    the conformance harness's home guard with its transcript search, and #0310's Windows path code.
  - **T02, on agentspace's EC2 host:** the stories that need no Windows check or a narrow one.
  - **T03, on EC2:** the three stories whose Windows checks are heavy (the lease-cli lane with a
    plant, the operator crate with 25 timed runs, the keeper crate), so their laptop runs do not
    queue behind T02's.
- **L2, T01 and T02 run at once, and T03 starts once every T02 PR is merged** (Q27). AGENTS.md's
  gate, that a turn starts only when every PR of the turn before is merged, is set aside for T01
  and T02 on Terry's word, as D140 P4 did. T03 does not wait on T01. A turn's number names the
  turn, not an order: T02's stories meet their entry requirements at the release's start.
- **L3, the stories:**

  | Story | Card | What | Where | Windows check | Estimate |
  |---|---|---|---|---|---|
  | E1.3-T01-S01 | #0311 | `Test-Alive` by root (A12) | Laptop | Its own: the keeper lane | 2.5 h |
  | E1.3-T01-S02 | #0309 | Leftovers from the snapshot's three properties (A12); after S01 | Laptop | Its own: the keeper lane | 2.5 h |
  | E1.3-T01-S03 | #0310 | A verbatim or long target read (A6) | Laptop | Its own: `agentspace-state` | 2 h |
  | E1.3-T01-S04 | #0312 | The run found, and a home path with `$` or `%` refused (A13) | Laptop | Its own: the lease-cli lane's harness cases | 1.5 h |
  | E1.3-T02-S01 | #0305 | The registry's replace waits 10 s (A5) | EC2 | `agentspace-state`, `agentspace-hosts` | 1.5 h |
  | E1.3-T02-S02 | #0361, #0364 | `go.rs`'s ETXTBSY (A4) | EC2 | None (A4) | 1 h |
  | E1.3-T02-S03 | #0360, #0354 (box) | The idle check's CPU cap (A3) and the sampler's start wait (A2) | EC2 | `agentspace-platforms`' tests, for the embedded files | 1.5 h |
  | E1.3-T02-S04 | #0323 | `cargo xtask anchors` and the three links (A7) | EC2 | None (A7) | 2 h |
  | E1.3-T02-S05 | #0365 | The scan's names on Linux (A8) | EC2 | `scripts/test-scan-identifiers.ps1` | 1.5 h |
  | E1.3-T03-S01 | #0318 | Plant p17 (A9) | EC2 | The lease-cli lane and the p17 run | 2 h |
  | E1.3-T03-S02 | #0321, #0354 (operator) | The signed rig's skip (A10) and the operator's bounds measured (A1) | EC2 | The operator crate, the two cases' 20 and 5 runs, the plant | 2.75 h |
  | E1.3-T03-S03 | #0363 | The keeper test's fake releases (A11) | EC2 | The keeper crate | 1.5 h |

- **L4, the caps (A14):**
  - **T01: 6 hours.** S01 then S02 is 5 hours in series, and S03 and S04 run beside them.
  - **T02: 4 hours.** Its five stories run side by side, and the longest, S04, is 2 hours with no
    Windows check. The margin is for the laptop's queue, which T01 shares.
    - **Raised to 6 hours on Terry's word** (3:03pm Eastern, 2026-12-06: "Extend by twice what
      you estimate it needs"), so T02 ends by 6:51pm Eastern. Under L10 its second dev lead runs
      S03 and S04 one after the other, as the worktree guard requires, so S04 (#0373) could not
      start before about 3:30pm. Its 2 hours put a reviewed PR near 5:30pm, about an hour past
      4:51pm, and Terry took twice that. v1.3's 11 hours stand, since T02 now ends with T01's
      window and T03 follows it.
  - **T03: 5 hours.** Its three Windows checks queue on the laptop's three gate slots, and S02's
    25 timed runs are loaded runs that hold two slots while they run.
  - **v1.3's cap is 11 hours:** T01 and T02 share one window, and T03 follows T02.
- **L5, the sizes:** T02's plan peaks at 6 agents with its dev lead, and T03's at 5, so each asks
  an `m` plan lease. Each lands on agentspace's host beside the architect's `m` resident lease with
  no resize (D139 E2). T01 asks no lease.
- **L6, the dev leads:** `Agentspace Inception v1.3 T01 dev lead (laptop)`, started by the keeper
  (D126), and `Agentspace Inception v1.3 T02 dev lead (EC2)` and `... T03 dev lead (EC2)`, each
  Opus/high. Each brief names its cards, branches (`v1.3/e1.3-tnn-smm`), staffing, rulings and
  Windows checks, the heavy-gate rules, the mask, the identity check, A13's one-shell rule and every
  slip of v1.2's four run records. **Each turn starts only when Terry says so.**
- **L7, the laptop's load:** T01's runs and T02's Windows checks share `scripts\heavy-gate.ps1`'s
  three slots, and C: keeps 200 GB free before each (AGENTS.md, The laptop's disk).
- **L8, the milestones:** `v1.3`, cap 11, is added when Terry's approval puts #0332 In Progress.
  Each turn's milestone (`v1.3-T01` 6, `v1.3-T02` 4, `v1.3-T03` 5) is added only once its dev lead
  is confirmed running.
- **L9, the board:**
  - **Every story is a child of #0332**, in Ready For Work.
  - **E1.3-T01-S01 `blocks` E1.3-T01-S02.**
  - **T03's wait on T02 is the turn gate**, not a card's dependency, so no `blocks` carries it.
  - **Each story cites its folded cards**, which stay archived in #0332's description (D136).
- **L10, two dev leads a turn** (architect, 2026-12-06, at T01's and T02's start, on Terry's "Start
  T01 and T02"; it amends L6). The worktree guard runs one dev lead's subagents one at a time
  across its stories (AGENTS.md, Roles and pull requests), so one dev lead would run T02's five
  stories in about 5 hours against its 4, and T01's four in about 8.5 against its 6. v1.2-T04 met
  the same thing and added a second dev lead mid-turn. Each turn has two, each with stories that
  share no files with the other's:
  - **T01:** `Agentspace Inception v1.3 T01 dev lead (laptop)` takes S01 then S02 (#0366, #0367),
    and `Agentspace Inception v1.3 T01 dev lead 2 (laptop)` takes S03 and S04 (#0368, #0369).
  - **T02:** `Agentspace Inception v1.3 T02 dev lead (EC2)` takes S01, S02 and S05 (#0370, #0371,
    #0374), and `Agentspace Inception v1.3 T02 dev lead 2 (EC2)` takes S03 and S04 (#0372, #0373).
  - **Each has its own watcher reader** (`agentspace-v1.3-t01`, `-t01b`, `-t02`, `-t02b`) **and
    its own watchdog.** A turn's milestone and cap are unchanged. Each plan lease is still asked
    from the turn's plan; two dev leads add one agent to T02's peak, which stays `m`.
- **L11, three dev leads for T03, one a story** (architect, 2026-12-06, at T03's start on Terry's
  "Yes start"; it amends L10 for T03). T03's stories are 2, 2.75 and 1.5 hours, 6.25 in all, against
  its 5-hour cap, and the worktree guard runs a dev lead's subagents one at a time. Each story
  touches its own crate and lane (the lease-cli lane and `agentspace-driver-ec2`, the operator crate,
  the keeper crate), so no two share a file. `Agentspace Inception v1.3 T03 dev lead (EC2)` takes S02
  (#0376), the longest; `... T03 dev lead 2 (EC2)` takes S01 (#0375); `... T03 dev lead 3 (EC2)`
  takes S03 (#0377). Readers `agentspace-v1.3-t03`, `-t03b`, `-t03c`, each with its own watchdog. The
  plan lease stays one `m` lease for the turn: three dev leads and a peak of four subagents fit `m`.

### D143. v1.3's found cards: three into v1.5, eight into v1.4

**Decided, Terry, 2026-12-06, by 6:42pm Eastern: "approved"**, his yes to the architect's
recommendation over a new hardening epic. RFC 2119 keywords; the capitals are load-bearing.

- **The cards:** the eleven v1.3's turns found and left in Backlog (AGENTS.md, The board: a card
  found during a turn is folded into the release epic it fits when that turn closes). Only three
  fit an existing epic.
- **Into v1.5 (#0334):** #0381, #0384 and #0385, the sampler's own box tests that fail under load or
  on a second run in one extraction. v1.5 is the sampler's release, and its measurements MUST stand
  on tests that hold.
- **Into v1.4 (#0333):** #0378, #0379, #0380, #0382, #0383, #0386, #0387 and #0388, v1.3's test and
  conformance hygiene: flakes, a fallback's long form, leftover homes, a panic on a closed pipe,
  warning noise and a leaning test. They are low risk like v1.4's four, and v1.4 is next, so the
  flakes that slow every turn are fixed soonest. v1.4's title gains "and v1.3's test hygiene".
- **Why not a new epic:** the releases are named v1.2 to v1.9, each blocking the next (D136); a new
  epic would renumber them or add a v1.10 and redo the chain.
- **Done:** each card's text is folded into its epic's description, each card carries a comment
  saying where, and each is archived, as D136 did.

## v1.4: the box's last traces and v1.3's test hygiene

### D144. v1.4's design calls: the rulings its stories cite

**Decided by the architect, 2026-12-06, on Terry's word to lay out v1.4 (#0333)** ("Yes, lay it
out", after the architect named the design calls it would settle first). Each ruling was read from
the code at 0ec1f85 before it was written (handoff-v1.3.md: before a ruling names a test or a code
path, read it). RFC 2119 keywords; the capitals are load-bearing.

- **C1, #0327: the deadline hint takes the alias, and the bare alias is checked in Rust source.**
  - **What was read:** `agentspace-box`'s deadline message is worded `check: ssh agentspace
    <log command>` (`wait.rs`, line 247), and each caller replaces the placeholder after the fact:
    the operator's `up` (`commands.rs`, `for_host`), and sync's sync, bootstrap and provision
    (`syncing.rs`, `hint` and `hint_for`). **The ssh-proxy's `up` (`agentspace-ssh-proxy`'s
    `lib.rs`, its `start_and_wait_on` call) replaces nothing**, and its `report` prints the message
    as it stands under `AGENTSPACE_DIAGNOSTIC` (`say.rs`, `detail`). So a caller's diagnostic line
    can carry the bare `ssh agentspace`, against operator.md, Starting a host and waiting for it,
    "At the deadline", which says the hint names the host's operator alias. It is the case the card
    guards against, found by reading; no run printed it.
  - **The hint:** `start_and_wait`, `start_and_wait_on`, `start_and_wait_for` and
    `start_and_wait_for_on` MUST take the host's operator alias as an argument, and the deadline's
    message MUST name it: `check: ssh <alias> <log command>`. The placeholder, `for_host`,
    `hint` and `hint_for` go. Every caller passes the host's own operator alias, as operator.md
    defines it (`agentspace-host.<project>`, or `agentspace-host.<project>.<os>-<arch>` off
    `linux/arm64`), the ssh-proxy's included, never the lease alias a connection was made through.
    operator.md already states this and does not change.
  - **Cases:** each caller's deadline message names its host's alias, the ssh-proxy's
    `AGENTSPACE_DIAGNOSTIC` detail line included, and none holds `ssh agentspace ` followed by a
    command.
  - **The guard:** `scripts/check-no-agentbox.ps1`'s check 2 MUST also read every `.rs` file it
    checks, with the same pattern. A test that asserts the bare form is absent MUST build it in
    pieces (`format!("ssh {} ", "agentspace")`), so that no `.rs` file outside the history class
    holds it whole. The PR shows a planted `"ssh agentspace journalctl"` in a crate's source failing
    the check with exit 1, in a copy of the tree, and the head passing with exit 0. The pattern was
    proven on Rust before this ruling: at 0ec1f85 it matches 16 lines under `crates/`, `wait.rs`'s
    line 247 among them, so the widened check fails until the story's changes land.
  - **Windows check:** the tests of `agentspace-box`, `agentspace-operator`, `agentspace-sync` and
    `agentspace-ssh-proxy`, and `check-no-agentbox.ps1` on the head.
- **C2, #0320: `Target` goes, and the project it wrapped takes its place.**
  - **What was read:** `agentspace_hosts::Target` (`model.rs`, line 120) has one variant,
    `Host(&str)`, a project whose `linux/arm64` host it names. It is used in five crates:
    `agentspace-hosts`, `agentspace-keeper`, `agentspace-operator`, `agentspace-ssh-proxy` and
    `agentspace-sync`. The `Target` in `agentspace-run`'s `lib.rs` is an unrelated associated type,
    and the one in `xtask`'s `anchors.rs` is its own enum; neither changes.
  - **The replacement:** a parameter typed `Target<'_>` becomes `project: &str`, naming the same
    project's `linux/arm64` host, as `Target::Host(project)` did. `target_for` and
    `target_for_keyed` return `Option<&'a Host>`, the `ready` record they found, in place of a
    `Target` holding its project. A function's name MAY stay. No behavior changes: every case's
    expectations stay as they are, and a changed test changes only how it builds its argument.
  - **One story, one PR:** the type is public in `agentspace-hosts`, so its dependents change in
    the same commit. A split by crate would need a transitional alias, which is the noise the card
    removes.
  - **After #0327,** which changes the same files in `agentspace-operator`, `agentspace-sync` and
    `agentspace-ssh-proxy`.
  - **Windows check:** the five crates' tests and the operator, sync and keeper conformance lanes,
    as the card says.
- **C3, #0322: operator.md's term becomes "a host", and every old anchor stays.**
  - **The term:** "the box" and "a box" as operator.md's term for a host MUST become "a host" or
    "the host", or "a Linux host" where only Linux is meant; "today's box" becomes "today's Linux
    hosts" or what the sentence means. operator.md holds 141 lines with "the box" or "today's box"
    at 0ec1f85.
  - **The headings:** "What the box does", "The box as the laptop sees it" and "The box's files"
    are renamed, and each keeps its old slug as an explicit `<a id="...">` before it, so every link
    and conformance label that cites it still resolves (D141 A7 reads explicit ids).
  - **What stays:** paths and names (`box/system`, `box/windows`, `agentspace-box`), a quoted line
    that a program prints (it changes only with the program), and **every help block**, since the
    operator's `help.rs` compares them with its help byte for byte.
  - **Done when** operator.md names no box as a term, `cargo xtask anchors` exits 0, the operator
    crate's tests pass on the host (its help test reads operator.md at test time), and
    `check-no-agentbox.ps1` exits 0. **No Windows check:** the PR changes a doc alone, and the help
    test reads it the same way on both.
- **C4, #0328: every box wording in the named files, not only the named lines.**
  - **What was read:** the named files hold more box wording than the card's lines:
    `crates/agentspace-guard/tests/run.rs` at lines 38, 94, 284, 801, 853 and 1445 at 0ec1f85, and
    `test-unmet-host-provision.ps1` and `test-unmet-host-retire.ps1` in comments and result names.
    driver.md's "What is true of today's box" is a heading that Z12 and line 3301 link to.
  - **The scope:** every line in those files whose box wording describes removed behavior, in
    comments, result names and a test's printed messages. A heading renamed keeps its old slug as
    an explicit id, as C3. **Identifiers stay** (`New-BoxRecord`, `$script:HpBoxId`, `$idBox`):
    renaming them is not this card.
  - **No assertion is loosened:** every changed line in a test file is a comment, a result's name
    or a message the test prints, and the PR body lists any other with its reason. The needle at
    `test-unmet-host-deploy-size.ps1`, lines 188 and 189, MUST stay.
  - **Windows check:** the two changed conformance files and the guard crate's tests.
- **C5, #0378: a stand-in is made by a child process, since a rename does not help.**
  - **The card's example does not hold:** ETXTBSY comes from a write descriptor to the file's
    inode, and a rename or a hard link keeps the inode, so a descriptor a fork took while the file
    was written still refuses the exec. A copy made in the test process opens a new write
    descriptor, with the same window.
  - **The fix:** on Unix, `raw_stand_in` (`agentspace-sync`'s `src/tests.rs`) writes the body to a
    sibling source file, which nothing ever runs, then has a child process (`cp`) make the stand-in
    from it, then sets its mode. The test process never holds a write descriptor to the stand-in's
    inode, so no fork in it can carry one. #0371's retry in `go.rs` stays.
  - **The sweep:** every test in the crate, `src/` and `tests/`, that runs a freshly written
    stand-in through product code is listed in the PR body by name, and each is made through the
    helper or shown unexposed. A helper of the integration tests that writes stand-ins takes the
    same fix.
  - **Done when** each fixed test passes 20 of 20 beside a load through `scripts/heavy-gate.sh`.
    **No plant is asked:** the race cannot be forced on demand, and the PR says so.
  - **No Windows check:** every change is under `#[cfg(unix)]` in test code, so the host's
    `cargo check --tests` and clippy of `agentspace-sync` for `x86_64-pc-windows-msvc` stand in
    (as D141 A4).
- **C6, #0386: a closed stdout ends the report, and the exit stays the verdict.**
  - **Each line is written with `writeln!`** to a locked stdout. A write that fails with
    `BrokenPipe` ends the writing, and the exit is still the verdict: 1 when links were broken, 0
    when none were. The count line still goes to stderr.
  - **Any other write error exits 2**, since the report was lost and no verdict reached anyone;
    D141 A7's exit 2 widens from "a file cannot be read" to "the check could not run or report".
  - **The test** runs the built `xtask` on a planted repository with two broken links, its stdout
    a pipe the test closes before reading, and asserts exit 1 and no `panicked` on stderr. A plant
    that restores `println!` fails it with 101.
  - **No Windows check** (D141 A7).
- **C7, #0388: the test opts in to releases, and a later lease shows the warning forgotten.**
  - **The change:** `after_an_act_the_warning_is_forgotten` calls `World::releases_mark`, so the
    act's two releases mark their leases released, as the real CLI does. A lease made after the
    act, still live at the next check, then gets a warning of its own before any release, which is
    what "forgotten" means once the act's leases are gone (as R6's test does with `LEASE_LATER`).
    The test's comment says what the real CLI leaves.
  - **A plant** that keeps the warning after an act fails the test, run on the host.
  - **No laptop runner:** it is a unit test with no platform code that runs on Linux (D141 A11 as
    changed). The host's `cargo check --tests` and clippy of `agentspace-keeper` for
    `x86_64-pc-windows-msvc` stand in, and T03's Windows check of the keeper crate for #0320 runs
    it on Windows after the merge.
- **C8, #0380 and #0382: one story, the Windows replace's fallback and its vanished entry.**
  - **#0380:** `move_file_ex`'s two names (`windows.rs`, line 255) go through `long_form`, by
    D141 A6's rule. **A case calls `move_file_ex` directly** with a target at an absolute path of
    260 UTF-16 units or more, which fails today; calling the fallback is
    what forces it, and no file system that refuses POSIX semantics is needed. A plant that drops
    `long_form` there fails it. state.md's "Its names are given as they stand" changes to match.
    **Each name is made absolute first, as `posix_rename` makes its own** (architect, 2026-12-06,
    for E1.4-T01-S01): `std::path::absolute`, then `long_form`, a failure of the first being
    `Other(ERROR_BAD_PATHNAME)` as in `posix_rename` (`windows.rs`, line 208 at 0ec1f85), since
    `long_form` prefixes an absolute path alone and a relative long name would otherwise keep the
    classic limit in the fallback while the POSIX rename is given the prefix.
    **Corrected at the story's run** (architect, 2026-12-06, for E1.4-T01-S01): `MoveFileExW`
    without the prefix fails such a target with Windows error 3, not 206, on the laptop's build
    (run 602); the case and state.md record what was measured.
    **The retry never reaches the fallback** (architect, the same day, taking the implementer's
    choice): the first rename's access denied shows the file system took POSIX semantics, so a
    second rename answered `ERROR_INVALID_PARAMETER` or `ERROR_NOT_SUPPORTED` is `Other(code)` at
    once, and `classify_move_file_ex` never turns a second access denied into `Held`.
  - **#0382, the rule:** when the POSIX rename is refused with access denied and the target's
    entry is not found, **the rename is tried once more at once**, with no wait. Its result is
    classified as any POSIX rename's is, except that **a second access denied that again finds no
    entry is `Other(5)`, a real fault, at once.** A pending delete that finished between the two
    calls explains a refusal followed by an absent entry, and the second rename succeeds; a folder
    that refuses writes refuses the second rename too, so it stays a fault, found one call later.
    state.md's "a missing file is a real fault" changes to say so.
  - **The case that forces the race:** the decision is a function given the rename's and the
    entry read's results, and is tested with stand-ins for both: denied with no entry, then
    success, is success; denied with no entry twice is `Other(5)`; denied with a writable entry is
    `Held`, unchanged. A plant that removes the retry fails the first. Then
    `disk_write_delete_pending`'s test passes 20 of 20 alone and 5 of 5 beside two heavy lanes
    through `scripts\heavy-gate.ps1`.
  - **On the laptop:** Windows-only code with no Linux-testable part (D139 E1), as #0368 was.
- **C9, #0379: R7 is measured before anything changes, as D141 A1 did.**
  - **The reading first:** an investigator reads R7 (`test-unmet-release-ends-connections.ps1`,
    lines 940 to 980 at 0ec1f85) and the CLI paths it drives, and names every wait it relies on by
    wall clock: the 60 seconds for `rel.exit`, the release's own waits on the connections it walks,
    and any sleep. Its report reaches the architect before any run. Run 409's output was deleted
    with T01's run folders, so which of R7's five results failed is not known.
  - **Then the runs:** the file 30 times alone and 10 beside two heavy lanes, through
    `scripts\heavy-gate.ps1`, with the loads' CPU sampled, each R7 failure recorded by its result's
    name and reason.
  - **If R7 fails,** that wait is made to wait on an event or a marker, with a bound that holds
    under the laptop's load, and the card's done-when is shown at the new head: 20 of 20 alone,
    5 of 5 loaded, and a plant that breaks what R7 checks failing it. The estimate holds one round.
  - **If none fails in 40 runs,** no wait changes on a guess. R7's failure reasons gain what each
    waited and its bound, so the next failure says why, and the counts and the plant run close the
    card.
  - **The architect's ruling on #0390's reading** (2026-12-06, for E1.4-T01-S02): the reading found
    a wait R7 lacks, not a guess. R7 asserts that `beside` is alive from its own start record
    (result at line 969) without ever waiting for that record, which every other case with
    stand-ins does through `Wait-CeStarted` before its release; and `rel.exit` is written with a
    plain write the poll can read half made. **So, whatever the 40 runs show, these are fixed:**
    R7 waits for `beside`'s start record (bounded by `CeReadyMs`) before the release; the poll for
    `rel.exit` takes it only once it reads as a whole exit code, within the 60 seconds; each reason
    tells "no record" from "not running"; and 975's reason carries the logged line it read. The 40
    runs go first, at 38d1176, as the dev lead planned, and their counts name which result failed,
    if any. The loaded 10 MAY hold two slots for the load, as one window; the dev lead tells the
    architect when the window starts and ends. **Done when** the card's counts hold at the new head,
    and a plant that has the release end `beside` fails R7 at 969.
- **C10, #0383: the cause is found before any cleanup, and no cleanup removes a home in use.**
  - **The finding first:** an investigator reads `conformance/lease-cli/harness.ps1`'s
    `New-ConformanceHome` and `Remove-ConformanceHome`, every runner script that makes a home, and
    `scripts\heavy-gate.ps1`'s timeout path, and lists each way a home is made that can end before
    its removal (a kill, a timeout, a throw outside a `finally`). One lane run is checked for
    leftovers after: the TEMP folders matching the pattern are counted before and after, never
    opened or listed by owner.
  - **Then the architect rules on the fix** before code, as D141 A12 did for a pin note.
  - **A cleanup MUST NOT remove a home another run may still be using**: removal by name pattern or
    age alone is refused, since the laptop's three gate slots run lanes at once.
  - **The leftovers already there are the keeper's to remove**, by name pattern under TEMP alone,
    on Terry's word. His word on 2026-12-06 covered the 42 counted then, and 41 were removed; any
    found at the story's close go to him with their count.
  - **The architect's ruling on #0391's finding** (2026-12-06, 10:01pm Eastern, for
    E1.4-T01-S03): the finding names causes the repository's own code has, and the fix is its
    option (1). Every leftover in TEMP that day was a keeper home
    (`agentspace-conformance-keeper-<32 hex>`). Each keeper file's closing `finally` calls
    `Stop-RunProcesses` before its home's removal (`test-keeper.ps1` lines 1068 and 1070 at
    6765c0f, the same order in the other keeper files). `Stop-RunProcesses` can throw by R18's
    design (`Get-ProcessSnapshot`, `keeper-common.ps1` lines 622 to 625), and a throw there skips
    the removal. The removal is a single `Remove-Item -ErrorAction SilentlyContinue`, with no
    retry and no report. `Initialize-KeeperRun`, and `Initialize-HostsRun` where a file calls it,
    run before the `try`. Lane run 751 (lease-cli) left none, and the harness's
    `Remove-ConformanceHome` already retries and reports. **So the fix is:**
    - **In every keeper file that makes a home, the home's removal MUST run whatever throws before
      it**: in its own `finally` around the rest of the closing steps, or before them. The
      `Initialize-*` calls move inside the `try`.
    - **The removal retries as `Remove-ConformanceHome` does** (5 tries, 300 ms apart). A home that
      stays prints one masked `FAIL` line and counts as a failure of the file, as the harness's does.
      The removal is one function, never a copy in each file.
    - **A throw from `Stop-RunProcesses` still fails the file** after the removal (R18, item 4): it
      is never swallowed.
    - **Done when** three plants, each run on the laptop, each fail as named: a
      `Get-ProcessSnapshot` that throws in the `finally` leaves no home and fails the file; a home
      kept from removal (a file in it held open) prints the `FAIL` line; and an `Initialize-KeeperRun`
      that throws leaves no home. The keeper lane's counts at the head match the base's.
    - **No sweep in this story**: an owner lock, an owner record or a per-run TEMP is the only
      catch for a kill from outside the repository, and it is new machinery under the three gate
      slots (card #0403). Folders named with `$` or `%` came from ad hoc shell use (D141 A13), since
      the harness refuses such names. The leftovers at the story's close go to Terry with their
      count, as this ruling's parent says.
- **C11, #0387: a class (b) warning names only what the case can tie to its own launches.**
  - **Within D141 A12's three properties:** the leftover check records, at each snapshot it takes
    during a case, every process descended from a case root, by PID and creation time. A process
    found later whose parent is gone, and whose parent PID matches a recorded descendant created
    before it, is the case's own leftover and gets the warning line. It is still never ended unless
    A12 ties it to a pinned root.
  - **Every other process born in the case's window whose parent is gone gets no line of its own:**
    one count line per file, `<n> processes born in the window whose parent is gone could not be
    tied to the case; none was ended.`
  - **A pin note first**, as A12's: how many snapshots are taken and when; how a case shows that an
    orphan started outside the case's tree in its window gives no warning line but is counted, and
    that a planted orphan of the case's own descendant gives one; and that an unreadable snapshot
    still throws (A12, Q5). The architect rules on the note before the code.
  - **Done when** the keeper lane passes at the head on the laptop, once almost alone and once
    beside other lanes, with its warning lines and count lines reported for each, and the plant
    cases above failing their plants.
  - **The architect's ruling on #0392's pin note** (2026-12-06, for E1.4-T01-S04; the note is in its
    PR body): the implementer's recommendation on each of its nine questions, with two amendments.
    - **The record** lives for the whole run and is never cleared (Q1), roots included (Q2), and is
      kept by a recorder that Get-ProcessSnapshot calls after a successful read alone, with no new
      snapshot (Q8). It is read by the recorder, Get-CaseLeftovers and Write-CaseLeftovers alone,
      never by a function that ends a process.
    - **The tie also needs the parent not yet gone** (Q3, amending "created before it" above): a
      recorded descendant ties an orphan only when it was created no later than the orphan and the
      orphan was born no later than 1 ms after the snapshot that first missed it. A child is never
      born after its parent ended, so the cut removes only false ties.
    - **The warning line** keeps its prefix, `Possibly left behind: PID <n>, created <s.s> s into
      case <k> of this run,`, and its tail says what is now true (Q4).
    - **The count line is printed in every file, a count of 0 included** (Q5), before the summary
      line, by one call in each of the lane's 12 files with a static case that checks it (Q7). **Its
      noun agrees with its count (amending the text above):** `1 process born in the window whose
      parent is gone could not be tied to the case; none was ended.`, and `<n> processes ...`
      otherwise.
    - **Recorded descendants are not pinned** (Q6). A PID reused within one snapshot interval can
      tie an unrelated orphan, which costs a warning line and never an end; it is a recorded gap.
    - **L10 also asserts that a failed read changes no record, mark or count** (Q9), with its plant.
    - **What the existing cases lose:** L2b's holder (A12's Q4 gap) and L3b's ping become counted,
      with no line of their own, and L05, L06 and conformance.md change to say so. The count line
      carries them, and conformance.md's gaps gain the four the note names (G1 to G4).
    - **The lane's wall time is reported beside run 771's**, since the recorder walks the run's
      roots at every snapshot. A head that takes more than 25% longer on a like load goes to the
      architect before the PR opens.
- **C12, estimates and caps from v1.3's measured times** (T01 5 hours 4 minutes of 6, T02 2 hours
  42 minutes of 6, T03 1 hour 37 minutes of 5). D141 A14's rules for a Windows check's share of an
  estimate stand: 30 to 70 minutes for a narrow one, about 1.5 hours for several crates with their
  lanes.

### D145. v1.4's layout: T01 on the laptop beside T02 on EC2, then T03 on EC2

**Decided by the architect, 2026-12-06, on Terry's word to lay out v1.4 (#0333)** ("Yes, lay it
out"), then, by 8:10pm Eastern, his choice of the architect's recommendation, "Yes, together then
T03" (Q28), over one turn after another. The stories, staffing and caps are the architect's. The plan is
#0333's plan block and [plans/v1.4.json](plans/v1.4.json). RFC 2119 keywords; the capitals are
load-bearing.

- **L1, three turns by where they run** (D139 E1, D142 L1):
  - **T01, on the laptop:** the stories with no Linux-testable part: `agentspace-state`'s Windows
    replace (#0380, #0382), the lease-cli R7 flake (#0379), the leftover homes (#0383) and the class
    (b) warnings (#0387).
  - **T02, on agentspace's EC2 host:** the deadline hint (#0327) and the stories that need no
    Windows check or a narrow one (#0378, #0386, #0388, #0328).
  - **T03, on EC2, once every T02 PR is merged:** `Target`'s removal (#0320), which changes files
    #0327, #0378 and #0388 change, and operator.md's term (#0322).
- **L2, T01 and T02 run at once, and T03 starts once every T02 PR is merged** (Q28, the architect's
  recommendation, taken by Terry: "Yes, together then T03"). AGENTS.md's gate, that a turn starts
  only when every PR of the turn before is merged, is set aside for T01 and T02 on that word. T03
  does not wait on T01: no T01 story shares a file with T03's.
- **L3, the stories:**

  | Story | Card | What | Where | Windows check | Estimate |
  |---|---|---|---|---|---|
  | E1.4-T01-S01 | #0380, #0382 | The fallback's long form and the vanished entry's one retry (C8) | Laptop | Its own: `agentspace-state`, the loaded runs | 2.5 h |
  | E1.4-T01-S02 | #0379 | R7 measured, then fixed or made to say why (C9) | Laptop | Its own: the lease-cli lane, 40 runs | 2.5 h |
  | E1.4-T01-S03 | #0383 | Which runs leave homes, and the ruled fix (C10) | Laptop | Its own: the lease-cli lane, checked for leftovers | 1.5 h |
  | E1.4-T01-S04 | #0387 | Class (b) narrowed to the case's own (C11) | Laptop | Its own: the keeper lane, twice | 2.75 h |
  | E1.4-T02-S01 | #0327 | The hint takes the alias; the bare alias checked in Rust source (C1) | EC2 | `agentspace-box`, `-operator`, `-sync`, `-ssh-proxy`; the check | 2.5 h |
  | E1.4-T02-S02 | #0378 | Stand-ins made by a child process (C5) | EC2 | None (C5) | 1 h |
  | E1.4-T02-S03 | #0386 | A closed stdout ends the anchors report (C6) | EC2 | None (C6) | 1 h |
  | E1.4-T02-S04 | #0388 | The keeper test opts in to releases (C7) | EC2 | None (C7) | 0.75 h |
  | E1.4-T02-S05 | #0328 | The last box wording in the named files (C4) | EC2 | The two conformance files; `agentspace-guard` | 1.5 h |
  | E1.4-T03-S01 | #0320 | `Target` removed (C2) | EC2 | The five crates; the operator, sync and keeper lanes | 2.75 h |
  | E1.4-T03-S02 | #0322 | operator.md's term "a host" (C3) | EC2 | None (C3) | 2 h |

- **L4, the caps (C12):**
  - **T01: 5 hours.** Its longest dev lead runs S02 then S03, 4 hours, and its loaded runs share the
    laptop's three gate slots with T02's Windows checks.
  - **T02: 4 hours.** Its longest dev lead runs S01, 2.5 hours, with a four-crate Windows check; the
    margin is for the laptop's queue.
  - **T03: 4.5 hours.** S01's Windows check is five crates and three lanes.
  - **v1.4's cap is 9.5 hours:** T01 and T02 share one window, the longer being 5 hours, and T03
    follows T02.
- **L5, the sizes:** T02's plan peaks at 6 agents with its three dev leads, and T03's at 4, so each
  asks an `m` plan lease, placed on agentspace's host beside the architect's `m` resident lease
  with no resize (D139 E2). T01 asks no lease.
- **L6, the dev leads, one a story or two in series** (D142 L10, L11), each Opus/high, each with
  its own watcher reader and watchdog:
  - **T01, started by the keeper (D126):** `Agentspace Inception v1.4 T01 dev lead (laptop)` takes
    S01; `... T01 dev lead 2 (laptop)` takes S02 then S03, both the lease-cli lane's; `... T01 dev
    lead 3 (laptop)` takes S04. Readers `agentspace-v1.4-t01`, `-t01b`, `-t01c`.
    **Changed during the turn** (the architect, 10:20pm Eastern, 2026-12-06): S03 goes to `...
    T01 dev lead (laptop)` once S01's head is with the architect. C10's ruling put S03's fix in the
    keeper's conformance files, which neither S01 nor S02 touches. S02's runs measured about 3.5
    minutes each, so S03 would otherwise wait for S02's subagents until near the turn's cap, under
    the rule that a dev lead does not enter another story's worktree while one story's subagents
    run. S03's finding and its ruling travel with it: the finding note, and C10's ruling.
    **And S03 and S04 share files after all** (found by T01 dev lead 1, 10:21pm): C10's ruling
    changes the 12 keeper test files' closing `finally`, and C11's adds a count line in the same
    files. So S04 (#0392) merges first. S03's implementer works from S04's head as it stands
    then, named by its SHA. Once S04 merges, S03 rebases onto `main` and reruns its gates and
    plants at the rebased head, which is the head sent to the architect.
  - **T02, started by the architect:** `Agentspace Inception v1.4 T02 dev lead (EC2)` takes S01;
    `... T02 dev lead 2 (EC2)` takes S02 then S03; `... T02 dev lead 3 (EC2)` takes S04 then S05.
    Readers `agentspace-v1.4-t02`, `-t02b`, `-t02c`.
  - **T03, started by the architect:** `Agentspace Inception v1.4 T03 dev lead (EC2)` takes S01;
    `... T03 dev lead 2 (EC2)` takes S02. Readers `agentspace-v1.4-t03`, `-t03b`.
  - **Each brief** names its cards, branches (`v1.4/e1.4-tnn-smm`), staffing, rulings and Windows
    checks, the heavy-gate rules, the mask, the identity check, the identifier scan, `cargo xtask
    anchors` for any `.md` change, the one-shell rule, the 10-minute status rule, and every slip of
    v1.3's three run records. **Each turn starts only when Terry says so.**
- **L7, the laptop's load:** T01's runs and T02's Windows checks share `scripts\heavy-gate.ps1`'s
  three slots, and C: keeps 200 GB free before each (AGENTS.md, The laptop's disk). The architect
  asks for each runner's start as soon as its PR is open.
- **L8, the milestones:** `v1.4`, cap 9.5, is added when Terry's approval puts #0333 In Progress.
  Each turn's milestone (`v1.4-T01` 5, `v1.4-T02` 4, `v1.4-T03` 4.5) is added only once its dev
  leads are confirmed running.
- **L9, the board:** every story is a child of #0333, in Ready For Work, as #0389 (E1.4-T01-S01)
  to #0399 (E1.4-T03-S02) in the order of L3's table, and cites its folded cards, which stay archived in #0333's description (D136). No story `blocks` another: T03's wait
  on T02 is the turn gate (D142 L9), and the stories that share a dev lead have no dependency
  between them.

### D146. v1.4's found cards: all nine into v1.4

**Decided by the architect on Terry's word, 2026-12-07, by 9:44am Eastern: "Fold into whatever
versions they fit best in".** RFC 2119 keywords; the capitals are load-bearing.

- **The cards:** the nine v1.4's T01 and T02 found and left in Backlog, #0400 to #0408 (AGENTS.md,
  The board: a card found during a turn is folded into the release epic it fits when that turn
  closes). T01 and T02 ran at once and closed within an hour of each other, so their cards were
  folded in one pass.
- **All nine fit v1.4 (#0333) best**, by its title, the box's last traces and test hygiene:
  - **The box's last traces:** #0400, box wording left outside #0397's files, and #0401,
    check-no-agentbox.ps1's ssh pattern missing a bare alias before a Rust escape or brace.
  - **Test hygiene:** #0402, a forked child holding a sync test's flock; #0403, a safe sweep for a
    conformance home an outside kill left; #0404, agentspace-state reading a long relative target's
    entry without the prefix; #0405, R15 failing under load; #0406, the gate's `.start` and `.exit`
    files deleted by an unknown cause; #0407, test-unmet-host-provision.ps1 failing 15 of 18 on
    Windows at main; and #0408, three misleading messages around the keeper run folder's removal.
  - **None fits a later release better.** v1.5's orphans are a host's processes, not conformance
    homes (#0403). v1.8's Windows work is Windows hosts, not the laptop's operator (#0407).
- **#0407 is the most pressing:** a core operator conformance file fails on Windows at main, and
  nothing caught it until #0397's Windows check (PR #249, runs 392 and 394).
- **Their stories are not laid out here.** They come after T03 (#0398, #0399), as one or more
  further turns of v1.4, laid out only when Terry says so.
- **Done:** each card's text is folded into #0333's description, each card carries a comment saying
  where, and each is archived, as D136 and D143 did.

### D147. v1.4's further turns: the rulings for D146's nine cards

**Decided by the architect, 2026-12-07, on Terry's word, typed to the keeper and relayed by it:
"Extend the lease to eight hours and add the new stories as new turns in 1.4"** (as D137 took his
words typed to the keeper). Each ruling was read from the code at main 64376e1 before it was
written, or says what its story's investigator MUST read first. RFC 2119 keywords; the capitals are
load-bearing.

- **E1, #0405: R15's cut-off is the release's own exit, not the check's return.**
  - **What was read:** test-unmet-release-ends-connections.ps1's header (lines 81 to 89) says R15's
    cut-off is the moment the check's own call returns, which comes after the release process
    exited, "so a second client started in the milliseconds between the release's exit and that
    return is reported FAIL; the error can only go toward a false FAIL". Under load that gap
    grows, which fits the FAILs #0390's runs counted (5 of 10 loaded and none of 30 alone at base;
    3 of 5 loaded and 1 of 20 alone at head). Corrected 2026-12-07 at #0409's start, which found
    "1 of 30 and 20 alone" here against #0405's own "none of 30 alone".
  - **The ruling:** an Opus/high investigator reads R15, its stand-in and the release's path, and
    reports to the architect before any change: where the release's own exit time can be read
    (the release's process, or a record its stand-in writes), and whether the FAILs are that gap.
    If they are, R15's cut-off MUST be the release's exit time read that way, and the error MUST
    stay one-sided (toward FAIL). If they are not, the report names what they are, and the
    architect rules again before any change.
  - **Runs:** 10 alone and 10 beside a two-slot compile-only load at base and at head, CPU sampled,
    each R15 result counted by an anchored pattern proven on a real line. Done when R15 skips or
    passes in 10 of 10 loaded at head, and a plant whose release does not end the second client
    fails R15 (corrected at #0409's start: it read "a plant that ends the second client").
  - **The ruling on the investigator's report** (the architect, 2026-12-07, at #0409's start, the
    code read at main c97681d):
    - **R1, the source:** the release's own `Process.ExitTime`. `Start-ConformanceProcess` in
      conformance/lease-cli/harness.ps1 MUST return `ExitTimeUtc` and `StartTimeUtc`, as file times,
      each read in its own `try` and `$null` on a timeout or a failed read. Its other properties and
      its other callers MUST NOT change. The release.log line's whole-second time, a file's
      modification time and a record from a stand-in were rejected.
    - **R2, the cut-off:** a second client is late when its recorded `Start` is greater than
      `ExitTimeUtc + 156250`, one 15.625-millisecond timer interval in file-time units, so a client
      created before the exit is never called late. When `ExitTimeUtc` is `$null`, the cut-off stays
      the check's own return, and the reason MUST say which cut-off was used. The header's lines 81
      to 89 are rewritten to match.
    - **R3, measure before R2:** a build with R1 and the cut-off unchanged prints, in R15's FAIL and
      SKIPPED reasons only, the second client's creation in milliseconds from the release's start,
      from its exit and from the check's return, as numbers alone. It runs 10 times beside the
      load. If every loaded FAIL was created after the exit, R2 follows. If any was created before
      it, the split goes to the architect, which rules again before R2. The numbers MAY stay in the
      committed reasons.
    - **R4, the plants, in an extraction only and never committed:** a build whose release's second
      walk is replaced by a 1-second sleep and `Ok(0)` MUST make R15 FAIL alone and loaded; a
      2-second sleep before the stand-in's respawn MUST make R15 SKIPPED.
  - **The ruling on R3's split, 2026-12-07 (10:58am Eastern, the clock read), R5 to R8.** R3's
    first loaded run, 404-01, was a FAIL whose second client was created 347.1 ms after the
    release's start and 32.3 ms before its exit, so R2 alone would still FAIL it.
    - **R5, the reading:** driver.md, "The order of a release", places a client started after the
      last walk read the process list outside what a release claims. R15's row asks for more with
      "within the release's run". R15 MUST NOT FAIL a client shown to have been created after the
      last walk read, and that MUST be shown, never assumed: the error stays one-sided, toward
      FAIL.
    - **R6, the tighter cut-off:** the driver appends the release.log line after every walk has
      returned and before it deletes the lease folder (`ops::after_first_walk`,
      `walk::append_release_line`). So the file's last write time is at or after the last walk's
      read and at or before the release's exit. The cut-off MUST be that write time, read as a file
      time once `release` returns, in its own `try`. A second client created after it is SKIPPED,
      and one created at or before it is a FAIL. The fallbacks run in order: release.log's write
      time, then R2's `ExitTimeUtc + 156250`, then the check's return. The reason MUST name which
      one was used. This narrows R1's rejection of a file's modification time: R1 weighed it as the
      exit's stand-in, and here it is a bound between the last walk and the exit. The line's own
      whole-second time stays rejected.
      **Clocks (the same day, on 405-01's print):** the release's `ExitTimeUtc` read 3.3 ms after the
      check's own return there, and 2.9 ms in 404-02, so the kernel's process times and
      `[DateTime]::UtcNow` do not order as one clock would (corrected at R15: not shown to be two
      clocks). R6 MUST compare only the second client's creation time
      with release.log's write time, both stamped by the kernel. An equal reading is a FAIL, so
      flooring both to one timer tick keeps the error toward FAIL. The return's time stays the last
      fallback, and its SKIP reason MUST say it mixes clocks. The PR body names each printed time's
      source.
    - **R7, measure first:** R3's print gains the write time, in ms from the release's start, from
      its exit and from the second client's creation. It MUST show the write time at or before
      `ExitTimeUtc` in every run. Any run where it is later stops the story and goes to the
      architect. The implementer starts on R2 and R6 only once the architect has that print.
    - **R8, nothing loosened:** if loaded runs at head still FAIL with the second client created
      between the last walk's read and the log's write, the done criterion is reported unmet. A
      product-side record of the last walk's read time in ms would be a new card for the architect
      to raise, not part of #0409. R4's plants stand.
  - **The ruling on R3's table, 2026-12-07 (11:33am Eastern, the clock read), R9 to R12.** R3 ran
    404-01 to 404-03 at base and 405-01 to 405-07 with R7's print. The log was written 3.1 to 3.9 ms
    before the exit in all 7 of 405's runs. 405-06 FAILed at base with its second client created
    3.8 ms after the log write and 0.5 ms after the exit. 404-01 and 404-03 FAILed 32.3 and 110.1 ms
    before the exit, under a load whose CPU median was 100%.
    - **R9:** R6 lands, with R2 as its first fallback. 405-06 is the run that separates them: R6
      SKIPs it, and R2 would FAIL it by one timer tick. R15's FAIL reason MUST name the release.log
      count it read.
      The write time MUST be the cut-off only when R15's own release appended its line: the
      lease's lines and the whole file's each rose by exactly 1 (T04 dev lead 1's safeguard, the
      architect's tightening, 11:35am). Otherwise the fallbacks follow.
    - **R10, loaded:** a run counts as loaded when a compile-only load holds its slots across the
      run's whole window, by the gate files, and the run's CPU median is 90% or more. The minimum is
      reported and never used to discard a run. It is applied to every run alike, so 404-01 to
      404-03 count as loaded, their two FAILs included. The runner's own "every sample 80% or more"
      is dropped, since no compile-only load met it.
    - **R11, the head loop:** 10 runs with R6 built beside a two-slot compile-only load, started once
      the gate's other runs have left it. Every run prints the log's write time. R4's plants run at
      head: (d) alone and loaded MUST FAIL, and (e) MUST SKIP.
    - **R12:** a loaded head FAIL whose second client was created before the log write is R8's case.
      The story is reported unmet with its table, its PR with R6 still opens, and the architect
      raises a card for a product-side record of the last walk's read.
  - **The ruling on #0409's review, 2026-12-07 (sent by 11:46am Eastern, the clock read after it), R13 to R15.**
    - **R13, the order of the line:** R6 relies on the build writing its release.log line after its
      walks. That is the product's MUST (ops.rs's module doc; driver.md, "The order of a release"),
      shown by the crate test `the_alias_file_is_deleted_after_the_first_walk_and_before_the_second`,
      whose walk observer sees no release.log at the start of either walk. The test covers a
      release of two walks, which is R15's case: a second client that survives means the second
      walk ended none, so no further walk ran (`walk::further_walk_due`). It is not `cfg(windows)`,
      and the order is the shared code of `ops::after_first_walk`; it passed on `linux/arm64` at
      b4b6ed3, by 11:54am Eastern by the clock read after it. R15's header MUST name the
      precondition and cite the test. The write time MUST also be at or before `ExitTimeUtc`, or the
      next fallback applies.
    - **R14, no slack on the write time:** the reviewer asked for `+ 156250`. Not added. 405's
      write-to-exit gaps (3.1 to 3.9 ms) and creation-to-write gaps (3.8 to 133.2 ms, none a tick
      multiple), and the reviewer's own sampling, show the stamps are finer than a timer tick on
      the laptop, so the floor argument needs none. The header MUST state that precondition and its
      evidence, and it MUST be shown again before R15 is trusted on another Windows machine.
    - **R15:** the stale comment goes, and the header says "MUST NOT be reported SKIPPED". The
      return fallback's reason names it "the last fallback, after the release's exit", with no
      claim about clocks.
- **E2, #0408: the three messages say what happened.** Finding 2: `Stop-Tracked` MUST be defined
  before the `try` in test-keeper-helpers-scope.ps1, so the first error is the one printed.
  Finding 3: `Remove-KeeperRunHome` MUST print nothing and count nothing when `$script:temp` names
  no folder that exists; its refused line stays for a folder that exists. Finding 4: in
  `-SelfCheck` mode a removal failure MUST be reported as a removal failure, not as a case that
  cannot fail. A plant for each, at head, shows the new text; the keeper lane's counts match base.
- **E3, #0403: an owner lock, and a sweep that removes only what it can lock.**
  - **The choice, of the three #0391's investigation named:** an owner lock. Each conformance home
    a run makes holds a lock file, opened exclusively (no sharing) by the run for its whole life,
    and made before anything else is written in the home. Windows closes a killed process's
    handles, so a killed run's lock can be opened; a live run's cannot.
  - **The sweep:** at a run's start, a sweep looks only under the run's TEMP, and only at folders
    whose names match a conformance home's form exactly. It MUST remove a folder only when it opens
    that folder's lock file exclusively, and holds it while it removes the folder. A folder with
    no lock file MUST be left and counted, whatever its age: it is a home made before this story,
    or one a run has made and not yet locked. Name or age MUST NOT remove anything (D144 C10 holds).
  - **Why not the others:** an owner record of PID and creation time needs the process's identity
    read back, which the gate already gets wrong when PIDs are reused; a per-run TEMP owned by the
    gate changes every lane's environment and the gate's contract at once.
  - **Plants:** a run killed from outside leaves its home, and a later run's sweep removes it; a
    live run's home is left alone while another run sweeps beside it; a lock-less young folder is
    left. The 5 old keeper homes in the laptop's TEMP have no lock, so the sweep leaves them; they
    stay Terry's, and the PR body counts them.
  - **Rulings during the story, 2026-12-07 (sent by 12:15pm Eastern, the clock read in the same
    command).** The real TEMP held 6 exact-form folders, all without a lock: Terry's 5 and one of the
    harness form. The sweep leaves all 6, and they are counted by name only, never opened.
    box/windows/tests/windows-test-common.ps1 is a `!` line in box_windows.files, so it is not
    embedded and its change installs nothing. When an owner cannot make its lock, it prints a fixed
    FAIL line and stops, and its own end-of-run removal (D144 C10) takes its folder, which is not a
    sweep. Only a run killed between the folder and the lock leaves a lock-less folder.
  - **The review's finding, ruled 2026-12-07 (sent by 2:11pm Eastern, the clock read in the same
    command).** The root's `New-Item` in New-ConformanceHomeRoot has no `-ErrorAction Stop`, and 16
    home-making files do not set `$ErrorActionPreference = 'Stop'`. In those, a root that already
    exists gives a non-terminating error, the root is recorded as the process's own, and the
    catch's Remove-ConformanceHome then removes a live sibling's home, all but its held lock. It
    needs a 48-bit name collision, and it is fixed in this story all the same: the `New-Item`
    MUST stop on error, and a root that already exists MUST NOT be recorded as made or removed by
    the process that found it. A case shows a root that already exists left whole, in a file that
    does not set Stop, and a plant that drops the flag fails it. Every reader of a home's files
    skips the lock, test-board-plan.ps1's manifest included. The a54127d lanes stand; the new head
    runs test-home-sweep.ps1, test-board-plan.ps1 and R15's file, each at the rebased head.
- **E4, #0406: the cause, read or set down as unknown, and the readers that need .start and .exit.**
  An Opus/high investigator reads what #0406 left unread: T01 dev lead 3's transcript, its
  command text included (masked, under the keeper's session's rules); the laptop's own records of
  file deletion where any exist without new tooling; and asks Terry, through the architect, one
  question about his own activity in the window. It writes the cause, or "unknown" with every
  source read. Every script that reads a gate's `.start` or `.exit` (scripts\live\observe-once.ps1
  among them) MUST say what it does when the file is missing, and MUST NOT treat a missing `.exit`
  as a run still going for ever: it reports the file missing. #0406's run folders under
  C:\Projects\as-runs\t01b-* MAY be deleted once the story merges.
  - **The cause, read by E1.4-T04-S04 (#0412), 2026-12-07, written by 11:19am Eastern.** It corrects
    #0406 and the text above in three places.
    - **The deleter:** T01 dev lead 2's head runner wrote
      `C:\Projects\as-runs\t01b-760-scripts\beside.ps1`, which defines a reading helper named
      `Rd`.
      - `rd` is a built-in alias of Remove-Item: `Get-Alias rd` reads Remove-Item on the laptop's
        PowerShell 7.6.10. An alias wins over a function.
      - So each `Rd` of a `.start`, and of the `.exit` beside it when one existed, deleted the
        file. The script built no rows and printed "count 0".
      - AGENTS.md, The board, already says a helper's name MUST NOT match an alias.
      - #0406's reading cleared this runner because its text never names Remove-Item, which was
        the wrong test.
      - The check for alias-named helpers is #0418, not this story's.
    - **The window:** #0406 gives 12:07:37am to 12:07:41am Eastern. That was the script's second
      run, at 12:07:40am to 12:07:41am, which deleted `780-load2.start`, written at 12:07:37am.
      - The bulk ran in its first run, 12:07:05am to 12:07:06am.
      - Each gate folder's last-write time falls in that run, in the order the script lists them:
        t01b-700-gate at 12:07:05.169am, t01b-792-gate at 12:07:06.508am.
      - `780-load.exit` survived because its run was still going at the first run, and its
        `.start` was already gone at the second.
    - **The count:** 11 gate folders existed then, not 12. t01b-789-gate and t01b-794-gate were
      made after the window.
    - **Every source read:**
      - Every Claude session's transcript on the laptop from 11:00pm to 12:20am Eastern. T01 dev
        lead 3's and its five subagents' are among them; its last line is 12:04:19am, before
        both runs.
      - The transcripts were read for deleting commands, by a pattern proven on two real deletes
        first. The only hit on the gate files is beside.ps1's two runs.
      - T01 dev lead 2's own Write and Edit contents.
      - Every t01b-*-scripts file. The only helper named like an alias is beside.ps1's `Rd`.
      - The gate folders' times.
      - Scheduled tasks: none ran from 12:00am to 12:15am.
      - The Recycle Bin.
      - The Defender, Security, System, Task Scheduler and Application event logs, read
        unelevated: nothing touched as-runs.
      - Terry, asked through the architect, answered "No" at 10:13am Eastern: he deleted,
        cleaned and opened nothing under as-runs between 12:07am and 12:08am. So there was no
        second actor.
    - **Not read:** the USN journal, which needs elevation or new tooling, and OneDrive and
      Search. None was needed once the reading named the cause.
    - **The readers:** scripts\live\observe-once.ps1 reports a missing or unreadable `.start` or
      `.exit`, or one deleted while it reads, as a FAIL read naming the file, which writes no
      state. observe-proof.ps1 plants each missing file, and an empty or malformed `.start` and
      `.exit`. The headers of wrap.ps1 and both heavy-gate scripts, and architect.md's waiter
      rule, say what a missing file means there.
    - **It happened again, 2026-12-07, at 10:23:30am Eastern.** A T04 runner's analyze.ps1,
      whose reading helper was named `Rd`, ran with `-Neighbours` over every `*-gate` folder. It
      deleted the `.start` and `.exit` files of t04s01-400-gate and t04s02-450-gate.
      - The keeper found it from the runner's transcript, since the file had been rewritten by then.
      - #0409's runs lost nothing: alone.csv and loaded.csv had been written beforehand.
      - #0410's runs 460 and 461, base unmet-hosts-pass and unmet-hosts-watch, lost their `.exit`
        codes before any read. Their results are read from their `.out` files.
      - Runs 450 to 459, 462 and 463 are recorded.
      - From then on, by the architect's word, every tasking MUST say that no PowerShell function
        is named like an alias, and each function name a script defines MUST be checked with
        `Get-Alias` before it runs. The check as a tool is #0418.
- **E5, #0400 and #0401: the last box wording and the alias check's lookahead.** The three places
  #0400 names are reworded to today's behavior under D144 C4's rules (identifiers stay).
  check-no-agentbox.ps1's ssh pattern's lookahead after a bare `agentspace` MUST also take `\` and
  `{`, each shown on a planted line, and the check MUST run clean on main; a new hit it finds there
  is a finding for the architect before the PR.
- **E6, #0402: measure first, then serialize only if it still fails.** A runner loops agentspace-sync's
  lib tests 20 times beside a two-slot load at main through heavy-gate.sh. If none fails, the
  story adds a comment at open_lock naming the fork-to-exec exposure and the measurement, and
  changes nothing else. If any fails, the tests that take a registry or lease lock and the tests
  that start a child MUST hold one test-only mutex, and the loop is run again, 20 of 20 beside the
  load. A lock taken in a process of its own is not chosen: it changes the locks' contract.
- **E7, #0407: the cause from a bisect on Windows, then the fix where the fault is.**
  - **What was read:** the file cannot run on linux/arm64 (run 908 on the host, at main 64376e1:
    it needs C:\Projects\localswim, and a null `-Path` stops it), so the story is the laptop's.
  - **The ruling:** an Opus/high investigator finds the file's last clean Windows run in the v1.2
    and v1.3 run records, then bisects Windows runs of the file between that commit and main, and
    names the commit and the cause from its code before any fix. If the operator is wrong, the fix
    is in the operator, with its crate's tests passing on the laptop and on the host; if the test
    is wrong, the fix is in the test, and the operator's behavior is checked against operator.md.
    Either way the architect reads the report before the fix. Done when every result of the file
    passes on Windows at head, the localswim build step included, and a plant that drops the
    describe-instances call fails it.
  - **The cause, read by E1.4-T06-S01's investigator, ruled 2026-12-07 (sent by 3:41pm Eastern, the
    clock read in the same command).** No commit broke the file. Runs 391, 392 and 394 built only
    `agentspace-operator` and `agentspace-cli`, so no `agentspace-ssh-proxy.exe` stood beside the
    operator. Sync's alias step (`crates/agentspace-sync/src/host.rs`, write_alias) then failed as
    operator.md's host access, step 4, says it MUST, before sync's describe-instances calls 7 and
    8, and the record ended failed: 15 of 18. Built with the proxy, the file passed 18 of 18 at
    bae1a6d (run 962), and a plant that skips describe-instances failed only "steps run in order"
    (run 963). The rulings:
    - **R1:** the fix is in the test, and nothing in the operator: Test-HpReady, in
      `host-provision-common.ps1`, fails each case with one fixed reason naming operator.md and
      `cargo xtask dist` when `agentspace-ssh-proxy.exe` is not beside the program that
      `AGENTSPACE_OPERATOR_CMD` names, and runs none of the case's own steps, the AWS gate
      included. A plant built as runs 960 and 961 were MUST give that one reason. (Amended at
      #0415's merge, 0853eb2: R1 first read "and runs nothing", which #0415's review found false,
      since the throwaway home's set-up has run the operator's `ca -Quiet` before the check.)
    - **R2:** with `AGENTSPACE_OPERATOR_CMD` unset, the check is not made: conformance.md lets a
      check touch an installed program only by running it, and `cargo xtask dist` installs the
      proxy beside the operator.
    - **R3:** the build rule is architect.md's: a Windows runner's conformance lane MUST be built
      with `cargo xtask dist`, never from a list of packages (the architect's commit beside this
      ruling). The PR MUST NOT change the runner's brief.
    - **R4:** the describe-instances plant is repeated at the PR's head, beside the new
      sibling plant and the file's 18 of 18, since the PR changes the file's shared helper.
- **E8, #0404: one rule for all three calls.** `find_first_name` MUST make its name absolute before
  `long_form`, as the rename and the fallback do (D144 C8); state.md, Replacing a file, says so. A
  Windows case with a long relative target whose deletion is pending reads Held, and a plant that
  skips the absolute step fails it.
- **E9, the slips every brief quotes:** v1.3's three run records' "Slips and findings", and v1.4's
  run records once written. Tonight's found the time written before the clock was read, by the
  architect and two dev leads; a user name printed into a tool's output five times; a run folder
  deleted at a subagent's close with another's logs in it; and a bare `pwsh` started outside the
  gate.


### D148. v1.4's further turns: T04 on the laptop beside T03, then T05 on EC2 beside T06 on the laptop

**Decided by the architect, 2026-12-07, on Terry's word: "Yes create story cards for turns in
v1.4"**, after his word relayed by the keeper (D147). Each turn starts only when Terry says so.
RFC 2119 keywords; the capitals are load-bearing.

- **M1, where each runs:** a story goes on the laptop only when its part can't be tested on
  linux/arm64 (D134, D139). #0405, #0408, #0403 and #0406 are Windows conformance and the
  laptop's gate; #0407's file cannot run on the host (D147 E7, run 908); #0404 is Windows-only code
  in agentspace-state. #0400 with #0401, and #0402, are testable on the host.
- **M2, the order:** T03 (#0398, #0399, EC2) changes five crates and runs the operator, sync and
  keeper lanes as its Windows check. T04's stories touch no file of T03's and MAY run beside it.
  T05 and T06 wait until every T03 PR is merged: #0407 may change the operator, and #0402 the sync
  and hosts crates, which T03 changes. T05 and T06 MAY run beside each other. So: T03 and T04
  together, then T05 and T06 together, each when Terry says so.
- **M3, the stories:**

  | Story | Card | Carries | Ruling | Estimate | Dev lead |
  |---|---|---|---|---|---|
  | E1.4-T04-S01 | #0409 | #0405 | E1 | 2.5 h | T04 dev lead 1 |
  | E1.4-T04-S02 | #0410 | #0408 | E2 | 1.25 h | T04 dev lead 2, then S03 |
  | E1.4-T04-S03 | #0411 | #0403 | E3 | 2.5 h | T04 dev lead 2 |
  | E1.4-T04-S04 | #0412 | #0406 | E4 | 1 h | T04 dev lead 3 |
  | E1.4-T05-S01 | #0413 | #0400, #0401 | E5 | 1.5 h | T05 dev lead 1 |
  | E1.4-T05-S02 | #0414 | #0402 | E6 | 2 h | T05 dev lead 2 |
  | E1.4-T06-S01 | #0415 | #0407 | E7 | 2.75 h | T06 dev lead 1 |
  | E1.4-T06-S02 | #0416 | #0404 | E8 | 1.5 h | T06 dev lead 2 |

- **M4, shared files:** S02 and S03 of T04 both change keeper-common.ps1, so they share a dev
  lead and S02 merges first; S03 starts from main once S02 is merged. #0413 and T04's stories
  both MAY touch docs/conformance.md in different sections: the later PR rebases on main.
- **M5, caps:** T04 4.5 h on the laptop, no lease; T05 3 h on agentspace's EC2 host under an `m`
  plan lease; T06 3.5 h on the laptop, no lease. The v1.4 milestone's cap becomes 16: T01 and T02's
  5, T01's 3-hour restart, T03 and T04's 4.5, and T05 and T06's 3.5.
- **M6, Windows checks:** a laptop story's own runs are its Windows check (D145 L3). T05's stories
  change no program the laptop runs, so they get none; #0413's check-no-agentbox.ps1 runs the same
  under pwsh on the host.
- **M7, the sessions:** T04's dev leads `Agentspace Inception v1.4 T04 dev lead (laptop)`, `... 2`
  and `... 3`, started by the keeper (AGENTS.md: the keeper starts all Windows sessions), gate runs
  400 to 449, 450 to 499 and 500 to 549; T05's `Agentspace Inception v1.4 T05 dev lead (EC2)` and
  `... 2`, started by the architect, runs 550 to 574 and 575 to 599; T06's `Agentspace Inception
  v1.4 T06 dev lead (laptop)` and `... 2`, started by the keeper, runs 960 to 979 and 980 to 999.
  T03's briefs, not yet written, MUST take numbers outside these.
  Each brief names its cards, branches (`v1.4/e1.4-tnn-smm`),
  staffing, rulings, the heavy-gate rules, the mask, the identity check, the identifier scan,
  `cargo xtask anchors` for any `.md` change, and D147 E9's slips.
- **M8, the board:** each story is a child of #0333 in Ready For Work, citing its folded cards,
  which stay archived in #0333's description (D136). T04-S02 `blocks` T04-S03. T05's and T06's wait
  on T03 is the turn gate, not a relationship.

### D149. The alias check laid out as E1.4-T06-S03 (#0421), on the laptop

**Decided by the architect, 2026-12-07, on Terry's word: asked whether #0418 should be laid out
ahead of T05 and T06, "i'll take you recommendation" (10:52am Eastern).** It amends D148's M3 and
M7. RFC 2119 keywords; the capitals are load-bearing.

- **Why now:** a helper named `Rd`, which PowerShell runs as `Remove-Item`, deleted the laptop's
  gate files twice in 12 hours: #0406's at 12:07am, and #0409's runner's `analyze.ps1` at
  10:23:30am, run with `-Neighbours` over every `C:\Projects\as-runs\*-gate` folder. The second
  cost #0410's runs 460 and 461 their `.exit` codes. It was found by the keeper from the runner's
  transcript, since the file had been rewritten by the time it was first checked.
- **N1, where:** the laptop, in T06, taken by T06's dev lead 2 after #0416. Linux pwsh lacks many
  of Windows pwsh's aliases (`rm`, `rmdir`, `ls`, `cp`, `mv`, `cat`, `sort`, `kill`, `ps` and
  `sleep` among them, read on agentspace's host), so the check MUST carry a committed list of
  Windows pwsh 7's built-in aliases, captured on the laptop, besides the running pwsh's own.
- **N2, what was read first:** the repository's tracked `.ps1` files define about 1,800 functions,
  and none matches an alias of the host's pwsh or the Windows-only names above. A planted `Rd` was
  caught by the same comparison. A first count reported functions `H` and `R`. That was the
  pattern's fault, since `\w` inside brackets is not a word class to grep, and it was redone and
  proven before it was believed.
- **N3, the story:** #0421's card holds its scope and its done-when. Runs 940 to 959, on the
  laptop. T06's cap stays 3.5 hours, and the `v1.4` milestone's cap stays 16.
- **N4, until it merges:** every dev lead's tasking says no function is named like an alias, and
  each name a script defines is checked with `Get-Alias` before the script runs (the architect's
  ruling to T04's dev leads, 2026-12-07, acknowledged by all three).

### D150. v1.4-T03's and T04's found cards: all six into v1.4

**Decided by the architect, 2026-12-07, at T04's close (written by 3:15pm Eastern, the clock read in
the same command), under AGENTS.md, The board: a card found during a turn is folded into the
release epic it fits when that turn closes.** RFC 2119 keywords; the capitals are load-bearing.

- **Which:** #0417 (rustdoc's intra-doc links), #0419 (comments citing operator.md's old box
  headings), #0420 (ssh-proxy's second registry read), #0422 (a keeper file's finally calling a
  function defined in its try), #0423 (R15 under load: a product-side record of the last walk's
  read) and #0424 (case 9's 9a and 9d under p9).
- **Where:** v1.4 (#0333), as D146 put T01's and T02's: each is the test hygiene, wording, flakes
  or noise that v1.4's epic names, and none fits v1.5 to v1.9's themes. Each card's text is carried
  whole into #0333's description, and the card is archived.
- **Not laid out:** their stories MUST wait for Terry's word. v1.4's epic is done only when every
  folded card's own done-when is met, so these six keep v1.4 open until they are laid out and
  merged, or Terry moves any of them to a later release.
- **#0423 needs a ruling before its story:** it changes release.log's documented format
  (driver.md, "Where the count is logged"), or chooses a test-only record, or leaves R15 as it is
  with the gap documented.

### D151. v1.4-T05's and T06's found cards: all four into v1.4

**Decided by the architect, 2026-12-07, at T06's close (written by 5:09pm Eastern, the clock read in
the same command), under AGENTS.md, The board: a card found during a turn is folded into the
release epic it fits when that turn closes.** RFC 2119 keywords; the capitals are load-bearing.

- **Which:** #0425 (conformance.md's v1.0-T04-S01 section, history or today's cases, with the
  findings (e) to (n) its comments carry), #0426 (check-no-agentbox.ps1 still misses six forms of a
  bare agentspace ssh host), #0427 (three agentspace-hosts lock comments still say no started
  program holds the lock, untrue on Unix between fork and exec) and #0428 (check-alias-names.ps1
  does not see a function defined through the `function:` drive).
- **Where:** v1.4 (#0333), as D146 and D150 put the earlier turns': each is the wording, check or
  test hygiene that v1.4's epic names, and none fits v1.5 to v1.9's themes. Each card's text, and
  #0425's comments, is carried whole into #0333's description, and the card is archived.
- **Not laid out:** their stories MUST wait for Terry's word. v1.4's epic is done only when every
  folded card's own done-when is met, so these four keep v1.4 open with D150's six until they are
  laid out and merged, or Terry moves any of them to a later release.
- **#0428 MAY end with a ruling instead of a story:** its done-when lets Terry rule that the gap
  stays named and not checked.

### D152. v1.4's ten folded cards move to v1.5, and v1.4's epic goes to Ready For Review

**Terry, 6:40am Eastern, 2026-12-11, asked whether the ten cards D150 and D151 folded into v1.4
should be laid out as one more v1.4 turn or moved to v1.5: "whatever you prefer, one more 1.4 or
add to 1.5, it'll be done regardless". The architect's choice, made the same morning.** RFC 2119
keywords; the capitals are load-bearing.

- **Which:** D150's six (#0417, #0419, #0420, #0422, #0423, #0424) and D151's four (#0425 to
  #0428).
- **Where:** v1.5 (#0334). Each card's text, as it stood in #0333's description, is carried whole
  into #0334's description, and #0333's description says where they went. This changes D150's and
  D151's "Where": none fits v1.5's measurement theme, but none is pressing, and moving them lets
  v1.4 close, which v1.5 waits on (#0333 `blocks` #0334).
- **v1.4's epic:** every one of its 20 stories was then merged and in Ready For Review, and no
  folded card was left in it, so the architect moved #0333 to Ready For Review (swimcoach rule 1)
  and its `v1.4` milestone ended. Only Terry moves it and its stories to Completed.
- **Not laid out:** the ten wait for v1.5's layout on Terry's word, as every folded card does.
  D150's ruling on #0423 and D151's on #0428 still stand.

## v1.5-T00: a lease means a running host

### D153. A lease is `ready` only when its host takes SSH, and the last release stops the host

**Terry, 2026-12-11, after a mileagedollartracker session said "Grabbing lease and starting EC2
host" (7:14am Eastern): "the big thing for me is by the time the first lease is handed out, the
host associated with it is ready for SSH, and when the last lease is released, the host is
automatically stopped" (7:21am). On the architect's two questions, at 7:23am: "Stop at once, and
drop the idle stop".** The design below is the architect's. RFC 2119 keywords; the capitals are
load-bearing.

**What was found.** That session, mileagedollartracker's keeper, ran `agentspace lease create
--resident`, then `agentspace-operator up -Host mileagedollartracker`, then `ssh`, and no AWS call
that starts or stops an instance (the keeper's read of its transcript). The lease came back `ready`
while the host was stopped, since `ready` meant only that a connection was expected to succeed
([lease-api.md, A host's life follows its leases](lease-api.md#a-hosts-life-follows-its-leases)),
and the session started the host with agentspace's own operator, which it had learned from
agentspace: a keeper message of 2026-12-08 named `agentspace-operator status`, and it read
[operator.md, up](operator.md#up) on 2026-12-09. agentspace's own keeper did the same for
agentspace's host at 6:35am that morning. The ProxyCommand would have started the host at the first
`ssh`, so the `up` was not needed, but a `ready` lease on a stopped host invites it.

- **F1, `ready` means the host takes SSH now:** the host is running and its boot-time patch run
  has finished, as [operator.md, up](operator.md#up) waits for. **When no other live `ready` lease
  of the project on the request's platform exists, place MUST answer `pending` and start a start
  run, detached**: `agentspace-operator up -Host <project> [-Platform <os/arch>] -Quiet`, started
  and recorded as [driver.md, Starting a provisioning run](driver.md#starting-a-provisioning-run)
  starts one, and never waited for. Its success places the project's `pending` leases by today's
  rules, through `check_pending` and `place_pending`; its failure leaves them `pending`, retried as
  a provisioning run is. **When one exists, the host is running by F3 and F4, and place answers as
  before.** A project with no host, or a resize, keeps its provisioning run, which already ends
  with the host up. Place still reads no instance ID and makes no AWS call (D21): the start run
  does.
- **F2, `--wait`:** `lease create` and `lease get` MAY take `--wait`, which polls as `get` does,
  outside the lease state lock, until the lease is no longer `pending` or 30 minutes pass, then
  prints the lease as it stands, with the exit code that answer has. A lease still `pending` at
  the bound is not an error. So a project takes a lease with one command and then connects.
- **F3, the last release stops the host at once:** after release's release step, under the lease
  state lock, **when no live lease (`pending` or `ready`) of the project on the lease's platform
  remains, the driver MUST start, detached, a stop**: `agentspace-operator down -Host <project>
  [-Platform <os/arch>] -Unleased -Quiet`, and not wait for it. Release's output does not change;
  its log line says the stop was asked. **`-Unleased` is new and MUST stop nothing when, read under
  the lease state lock, a live lease of the project on the platform exists, or when the host's
  `provision.lock` is held**, so a lease made between the release and the stop wins. Plain `down`
  stays a person's way to stop a host whatever its leases. Release still tells the host nothing
  and still works on a stopped host (D59).
- **F4, no idle stop under a live lease** (as first written, 7:23am; **replaced by F10 to F15 the
  same morning**): the host's idle check was not to stop a host for having no session and no CPU
  work while its lease horizon was in the future.
- **F5, an expiry is unchanged:** a lease that ends by expiry, not release, is stopped by the guard
  within 25 minutes of the project's last lease end (D56), and the keeper's idle backstop (D137,
  D138) releases leases as before, whose release now stops the host by F3.
- **F6, the ProxyCommand's `up` stays**, for a host stopped under a live lease by CloudWatch, a
  crash or a person's `down`.
- **F7, the contract stays v3**, with a section "Changes in v1.5, within v3": `ready`'s meaning,
  `pending` for a project's first lease on an existing host, `--wait`, and release's stop. A caller
  that handles `pending`, as v3 already requires, needs no change. No state or error is added;
  F11's `lease touch` and the time it records are additions within v3, under lease-api.md's
  [Versioning](lease-api.md#versioning).
- **F8, holding a lease costs a running host.** A lease that is no longer needed SHOULD be released
  at once, and the guide (F9) says so.
- **F9, a guide for a project that uses agentspace:** `docs/using-agentspace.md`, RFC 2119: take a
  lease with `agentspace lease create --project <project> [--size <size> | --plan <file>] --wait`,
  connect with `ssh agentspace-project.<project>` or the lease's alias, renew before `expires_at`,
  release when done. **A project's session MUST NOT run `agentspace-operator` or `aws`, and MUST
  NOT read agentspace's state files**; what it may ask of agentspace's keeper is Q29's.
  [handoff-v1.0-keeper.md](handoff-v1.0-keeper.md)'s messages to a project MUST cite the guide and
  name no operator command.
**Amended the same morning: a lease needs proof of life.** Terry, 7:27am: "ah, can we update that
to 'any session has done work on that lease', so if _claude_ hasn't done anything on an EC2 that
requires a lease in an hour, the lease is revoked?"; then "require like an hour watchdog kind of
thing. Lease needs proof of life"; and at 7:29am, "Yes, amend D153 and lay it out. I've never seen
claude go quiet for more than a minute or two when work is being done, so an hour means all
directed work landed but I wasn't around to surrender the lease". During the layout, between 7:29am
and 7:30am: "maybe a CLI cmd for 'lease touch' or equivalent, thinking UNXIU touch".

- **F10, the hour:** every live lease has a proof-of-life deadline, 60 minutes after the last proof
  for its project's host on its platform. **A lease whose deadline has passed MUST be released**,
  and by F3 its host is stopped once no live lease is left. Resident leases are no exception
  (D138's 24-hour hold ends). There is no warning: an hour without proof means the directed work
  has landed.
- **F11, what counts as proof**, per host, any of:
  - **Work by any Claude Code session on the host:** the newest line of any transcript under the
    host user's Claude projects folder, timed by its `timestamp`, as the keeper already reads
    transcripts for Terry's input ([keeper.md, Terry's input](keeper.md#terrys-input)), but of any
    origin, a subagent's included. A working session proves life without doing anything.
  - **`agentspace-touch` on the host:** a new program under `box/`, for Linux and Windows hosts,
    which stamps the host's proof file. **`agentspace-touch -- <command>` runs the command and
    stamps every 5 minutes until it exits, returning its exit code**, so a long build or test run
    keeps its lease while its session waits quietly. `scripts/heavy-gate.sh` MUST run every gate
    run under it.
  - **`agentspace lease touch <id>` on the laptop:** a new CLI command, contract v3, which records
    proof for the lease's host without renewing its certificate, as a time in the lease's record.
    `create` and `renew` record it too, so a new lease has an hour to be used.
  - **The host's boot, and each `operator up`**, which stamp the proof file, so a host just
    started is never stopped for want of proof.
- **F12, the proof file:** `/var/lib/agentspace/alive` on Linux hosts and
  `C:\ProgramData\agentspace\alive` on Windows hosts; its modification time is the proof, and its
  content is never read. Any user on the host MAY touch it.
- **F13, the keeper enforces it:** the keeper program's idle backstop becomes the proof-of-life
  check. At each due point it reads, for each running host with a live lease, the newest proof by
  F11, over the same programs it runs now, and releases with `lease release <id>` every live lease
  of a host whose proof is older than 60 minutes. Its lines go to `idle.log` as before, an `alive
  acted` line naming the project and platform and the count released, no lease ID. **It MUST NOT
  act on a guess** (D122): a host whose proof cannot be read gets one `idle failed` line and is
  left. **The keeper's no-input rule (D122, D137) and its resident 24-hour rule (D138 R4, R5) end**,
  and with them the running turn's hold-off (D129): a dev lead that is working proves life, and one
  that is not has landed or is stuck. The keeper session still relays each act to Terry.
- **F14, the host enforces it when the laptop is off:** the host's idle check replaces its
  `IDLE_MINUTES` stop with a proof stop: **no proof by F11 for 60 minutes, and no patch run, stops
  the host**, whatever its lease horizon. The lease records catch up at the keeper's next pass,
  which finds the proof stale and releases them. The horizon stop stays. On `linux/arm64`,
  `linux/amd64` and `windows/amd64` alike. A host whose transcripts the keeper cannot read, which
  is every host off `linux/arm64` today (D130), is bounded by this alone.
- **F15, CloudWatch's 24-hour backstop (D58) stays**, for a host whose idle check has died.

**The layout, on Terry's word, 7:29am: v1.5-T00, ahead of v1.5's own layout; replaced by D154 the
same morning, which makes this work a release of its own, v1.05, in two turns** (as v1.0-T00 ran ahead
of v1.0's, D111), children of #0334 in Ready For Work, #0429 to #0433, its plan in
`plans/v1.5.json` (renamed [plans/v1.05.json](plans/v1.05.json) by D154) and #0334's plan block. S05 waits on each of the others by a
`blocks` relationship, and S02 on S01. It starts only when Terry says so.

- **L1, one turn on agentspace's `linux/arm64` host** (D134, D139 E1), cap 6 hours, an `m` plan
  lease beside the architect's resident `m` lease, no resize. Peak: 3 dev leads and their
  subagents, one at a time each, so 6 agents.
- **L2, the stories:**

  | Story | What | Rulings | Dev lead | Windows check | Estimate |
  |---|---|---|---|---|---|
  | E1.5-T00-S01 (#0429) | A lease is `ready` only when its host takes SSH; `--wait` | F1, F2, F7 | 1 | `agentspace-cli` and the EC2 driver's tests; the lease-cli lane | 2.75 h |
  | E1.5-T00-S02 (#0430) | The last release stops the host; `down -Unleased` | F3 | 1, after S01 | The operator's tests; the operator and lease-cli lanes | 2.5 h |
  | E1.5-T00-S03 (#0431) | Proof of life on the host: `agentspace-touch`, the proof stop, the boot and `up` stamps, heavy-gate.sh | F11, F12, F14 | 2 | `agentspace-platforms`' tests, for `box/windows` | 2.75 h |
  | E1.5-T00-S04 (#0432) | The keeper revokes a lease with no proof of life; `lease touch` | F10, F11, F13 | 3 | The keeper's tests and lane; the lease-cli lane | 2.75 h |
  | E1.5-T00-S05 (#0433) | The project guide, README's "A host's life", lease-api's "Changes in v1.5, within v3", the keeper handoff | F8, F9, and every ruling's docs | 2, after S03 | None, docs only | 1.5 h |

- **L3, shared files:** S01 and S02 both change the EC2 driver, so they share a dev lead in that
  order. S04's `lease touch` changes `agentspace-cli`, which S01 changes, so S04 rebases on `main`
  once S01 merges, its CLI part last. S05 describes the others and merges last.
- **L4, installs:** S03 changes `box/`, so every program that embeds it is rebuilt and installed
  (AGENTS.md, "Eight hours without Terry"). AGENTS.md's "Eight hours without Terry" is rewritten
  to F10 to F15 at S04's install, not before.
- **L5, Q29 stays open:** S05's guide names what a project MAY ask agentspace's keeper for once
  Terry answers it, and until then says only that a project runs no operator command.

### D154. The D153 work becomes v1.05, a release of its own, and the releases after it move down one, named with two digits

**Terry, 2026-12-11, 7:36am Eastern: "Let's move all epics down. current v1.5 becomes v1.6. The
newly scoped work becomes multiple turns of a brand new 1.5"; and at 7:37am, asked what the tenth
release would be called: "Go double digit, so 1.05 through 1.10".** RFC 2119 keywords; the
capitals are load-bearing.

- **N1, the names:** a release from v1.05 on is named with two digits after the point, `v1.05` to
  `v1.10`, as v0.02 to v0.12 were. v1.0 to v1.4 keep their names. Its stories are `E1.05-Tnn-Smm`,
  its branches `v1.05/e1.05-tnn-smm`, its milestones `v1.05` and `v1.05-Tnn`, and its plan
  `docs/plans/v1.05.json`. This changes D136's one-digit rule ("1.2-1.9").
- **N2, the epics:** a new epic, #0434, is v1.05, holding D153's work. The five epics after it are
  renamed one release down, each keeping its card and folded cards: #0334 v1.5 to v1.06, #0335 v1.6
  to v1.07, #0336 v1.7 to v1.08, #0337 v1.8 to v1.09, #0338 v1.9 to v1.10. #0333 `blocks` #0434,
  which `blocks` #0334; #0333's `blocks` of #0334 is removed. Earlier text that names "v1.5
  (#0334)", D152 among them, means v1.06.
- **N3, the turns, replacing D153's layout (L1 to L3):** both on agentspace's `linux/arm64` host,
  each under an `m` plan lease beside the architect's resident `m` lease, each started only when
  Terry says so.

  | Story | Card | Was | Dev lead | Estimate |
  |---|---|---|---|---|
  | E1.05-T01-S01 | #0429 | E1.5-T00-S01 | T01 dev lead 1 | 2.75 h |
  | E1.05-T01-S02 | #0431 | E1.5-T00-S03 | T01 dev lead 2 | 2.75 h |
  | E1.05-T01-S03 | #0432 | E1.5-T00-S04 | T01 dev lead 3 | 2.75 h |
  | E1.05-T02-S01 | #0430 | E1.5-T00-S02 | T02 dev lead | 2.5 h |
  | E1.05-T02-S02 | #0433 | E1.5-T00-S05 | T02 dev lead, after S01 | 1.5 h |

  - **T01, cap 3.5 hours:** three dev leads side by side, sharing no file but `agentspace-cli`,
    which T01-S01 and T01-S03 both change; T01-S03 rebases on `main` once T01-S01 merges, its CLI
    part last.
  - **T02, cap 4.5 hours, once every T01 PR is merged:** one dev lead, T02-S01 then T02-S02,
    since T02-S01 changes the EC2 driver T01-S01 changed, and T02-S02 describes what all four
    merged. #0430 and #0433 keep their `blocks` relationships.
  - **The rulings each story cites are D153's**, F1 to F15, and D153 L4 (installs) and L5 (Q29)
    stand.

### D155. Everything below the lease is agentspace's keeper's; a project's sessions run no operator command

**Terry, 2026-12-11, 7:44am Eastern, typed to the architect: "Q29: I accept you rrecommendation",
closing Q29.** RFC 2119 keywords; the capitals are load-bearing.

- **A project's sessions MUST NOT run any `agentspace-operator` command**, `status` and `grow`
  included, nor `aws`, and MUST NOT read agentspace's state files (D153 F9). What they need below
  the lease (a host's status, a disk grow, a host check) they MUST ask of agentspace's keeper,
  which runs it for them under its own rules, a grow under AGENTS.md's "Growing the box's disk".
- **This settles D153 L5:** E1.05-T02-S02's guide (`docs/using-agentspace.md`) says so, and names
  the keeper as the one to ask.

### D156. v1.05-T01's rulings at its start

**Terry, 2026-12-11, 7:43am Eastern: "Start T01".** The architect's rulings for T01's briefs. RFC
2119 keywords; the capitals are load-bearing.

- **T1, the contract section's name:** D153 F7's "Changes in v1.5, within v3" was written before
  D154 renamed the release, so lease-api.md's section MUST be headed "Changes in v1.05, within v3".
  E1.05-T01-S01 makes it; E1.05-T01-S03 adds `lease touch` and the recorded proof time to it once
  it rebases on S01.
- **T2, `heavy-gate.sh` before `agentspace-touch` is installed:** D153 F11 has the gate run each run
  under `agentspace-touch`, which no host has until E1.05-T01-S02's install. So `heavy-gate.sh`
  MUST run a run under `agentspace-touch --` when that program is on `PATH`, and otherwise MUST run
  it as today, writing one line to the run's output that it ran without proof stamps. A gate run
  MUST NOT fail for want of `agentspace-touch`.
- **T4, F1's start run is a provisioning run, not `up`** (asked by T01 dev lead 1, 7:47am; ruled at
  7:47am). `up` places nothing, takes no `provision.lock` and writes no `last_success_at`
  ([operator.md, up](operator.md#up)), and `check_pending` on a `ready` record starts only
  `provision`, after D77's 5-minute spacing; so an `up` start leaves the first lease `pending` until
  a later run places it. **When place answers `pending` by F1, it MUST start the provisioning run
  it starts today, `provision -Host <project> [-Platform <os/arch>]`, when one is due**: a run on
  a `ready` host already starts a stopped host, waits for it, syncs and places the pending leases
  (D48, D68), never taking the host out of `ready`. No operator change: an `up` that places would
  touch the operator `up` that E1.05-T01-S02 changes for its stamp. A run that is too slow for a
  first lease is measured, and carded, not fixed in T01.
  - **Which answers F1 changes:** on a `ready` record, when no other live `ready` lease of the
    project on the platform exists, an answer that would be `ready` becomes `pending` and starts a
    run as above. A `pending` answer and an `unsatisfiable` one are unchanged.
- **T5, `--wait`'s usage errors are any flag's** (T01 dev lead 1's Q2, 7:47am; ruled at 7:48am): `--wait`
  given twice, or given a value, is `usage` with `field` `wait`, a value added to the error schema's
  `field` enum in v3 in place and listed in "Changes in v1.05, within v3". Only a caller that sends
  `--wait`, which is a caller written for v1.05, can receive it, so no v3 caller of before breaks.
- **T6, `--wait`'s bound in a check** (dev lead 1's Q4; ruled at 7:48am): `AGENTSPACE_WAIT_SECONDS`,
  whole seconds from 1 to 1800, unset or empty being 1800, documented in lease-api.md's Environment
  beside `AGENTSPACE_PROVISION_CMD` as a check's variable that a caller in normal use MUST NOT set.
  The poll interval is the CLI's own, not a contract value. **A value out of that range, or not a
  whole number, reads as unset (1800)** (asked by dev lead 1, 7:52am; ruled in reply, its time not read; recorded at 8:50am).
- **T7, plants** (dev lead 1's Q3; ruled at 7:48am): each behavior gets a Rust test with a plant proven
  on `linux/arm64`, and each new conformance case a plant in the lane's `plants` form, which the
  story's Windows runner runs with `plant-verdict.ps1` as part of its check. Both are required.
- **T8, F14 read as written** (T01 dev lead 2's Q1, 7:47am; ruled at 7:48am): only proof by F11 and a
  patch run hold a host off the proof stop; an SSH or Session Manager session and CPU work no longer
  do, and still hold off the horizon stop as before. **The window is a fixed 60 minutes**, F10's
  hour, which the keeper (F13) also uses, so the two cannot disagree: no setting. The idle checks
  stop reading `IDLE_MINUTES` and `BUSY_CPU_SECONDS`; `sync`'s writes of them stay until
  E1.05-T02-S01, which changes the operator and removes them.
- **T9, `up`'s stamp is made on the host, at the connection** (dev lead 2's Q2; ruled at 7:48am):
  `up` connects to the host for its token push, and the ProxyCommand runs `up` before each
  connection, so on Linux hosts the box installs `/etc/ssh/sshrc`, which runs `agentspace-touch` on
  every SSH connection and ignores its failure. No operator change and no AWS call per connection:
  an `ssm send-command` from `up` would add one to every connection and bring the operator into the
  story. On Windows hosts the boot stamp alone stands in T01; F14 bounds them, and a per-connection
  stamp there is carded if it is needed. The boot stamp: a oneshot unit on Linux, a step in the
  Windows boot task.
- **T10, the keeper's proof-of-life check** (T01 dev lead 3's S1 to S8, 7:48am; ruled at 7:49am; its
  proposals taken, but S8's order):
  - **Proof per host** is the newest of: the latest `timestamp` of any transcript line under the
    host user's Claude projects folder, any origin; the proof file's modification time; and the
    newest recorded touch of the host's live leases. A touch of one lease proves life for every
    lease on its host (F11).
  - **Records first:** a host whose newest recorded touch is under 60 minutes old is kept without a
    read. Only hosts stale by their records get one `status -All` and an ssh read each. A host
    reported `stopped` has no proof beyond its records and its leases are released when those are
    stale (F14's catch-up); a host in any other state, or not reported, gets one `idle failed` line
    and is left.
  - **Per host:** an unreadable host gets its one `idle failed step=host` line and is left, and the
    other hosts are still checked. A failed `status -All` leaves every host that needed a read; an
    unreadable lease state file does nothing at all.
  - **What ends:** the laptop's transcripts, the milestones copies, the warning, and the keeper's
    own `down`; the keeper only releases, and a release stops the host by F3 once E1.05-T02-S01 is
    installed (until then the guard does, D56). `-IdleSeconds`, `-IdleWarnSeconds` and
    `-ResidentSeconds` are removed; the hour is a fixed 3600 seconds.
  - **Lines:** `alive acted project=<project> platform=<os/arch> last=<time> released=<n> of=<m>`,
    one per host acted on; a failed release is `idle failed step=release`, and that host's later
    releases are skipped.
  - **Records re-read before a host's releases** (found by E1.05-T01-S03's review; ruled at 8:37am):
    a renew or touch made during the pass's `status -All` and ssh read keeps its leases, since the
    pass re-reads the lease state file just before each host's releases; a lease fresh by then is
    kept, and an unreadable file stops the releases with `idle failed step=leases`. A renew in the
    short gap between that re-read and `lease release` remains possible, as keeper.md says.
  - **The recorded touch is a record member, `touched_at`, in the lease state file only**, never in
    the lease document, since a new output field would be v4. `create` writes it as `created_at`,
    `renew` and `touch` write the time, and a record without one reads as its `created_at`. **It
    lands now, in its own commit on E1.05-T01-S03's branch**, and the keeper reads it from the
    start, so its cases and plants test the real member once; the struct literals it touches in the
    EC2 driver and the CLI are fixed at the rebase on E1.05-T01-S01.
- **T11, the keeper's read MUST NOT prove life** (found by T01 dev lead 2, 7:49am; ruled at 7:50am;
  amends T9). sshd runs `/etc/ssh/sshrc` before the keeper's own ssh read of a host's proof (T10), so
  every pass would stamp the proof file and read its own stamp, and no host's proof would go stale.
  **`sshrc` MUST skip the stamp when the session carries `AGENTSPACE_NO_PROOF=1`**, which the box's
  sshd accepts (`AcceptEnv AGENTSPACE_NO_PROOF`), and **the keeper's proof read MUST send it**
  (`-o SetEnv=AGENTSPACE_NO_PROOF=1`), each shown by a case: E1.05-T01-S02's that a connection with
  it leaves the proof file's time unchanged, and E1.05-T01-S03's that its read sends it. Setting it
  only withholds proof, so misuse can do no harm.
- **T12, `--wait` MUST NOT end before its bound has passed** (found by T01's Windows runner 1 on
  PR #268, relayed by the keeper; ruled at 10:45am; amends T6). The CLI's clock is whole Unix
  seconds, and the loop ended when `now - begun >= bound`; a command that starts late in a second
  can read that difference as `bound` after `bound - 1` seconds and a fraction, so a wait could end
  up to a second early, and K6 and K8, which require at least the bound, could fail at random on a
  sound build. **The loop MUST end on a strictly greater difference, `now - begun > bound`**, which
  on whole seconds means more than `bound` seconds have passed: a wait ends up to a second late,
  never early, beside the 5-second poll it already rounds up to. A Rust case with the world's clock
  MUST show a read at exactly `begun + bound` still polls, and a plant of `>=` MUST fail it.
- **T3, AGENTS.md stays as it is in T01's PRs:** "Eight hours without Terry" is rewritten to F10 to
  F15 at E1.05-T01-S03's install (D153 L4), by the architect, not in a story's PR.

### D157. v1.05's caps raised before they are needed

**Terry, 2026-12-11, 7:51am Eastern, typed to the architect during v1.05-T01: "Go ahead and raise
any caps now, I'd rather land within bounds than extend".** RFC 2119 keywords; the capitals are
load-bearing.

- **T01's cap is 5 hours (was 3.5), T02's 5.5 (was 4.5), and the `v1.05` milestone's 10.5 (was
  8).** T01's rulings at its start (D156) grew its stories: E1.05-T01-S01's harness seeds (D156 T4,
  29 uses of `Add-ConformanceReadyHost`), the operator lane in its Windows check and Windows plant
  runs (T7); and each story's Windows check waits on the laptop. T02 carries D155's guide and T8's
  removal of `sync`'s idle settings.
- **The turns keep their `start`**, so the reporter keeps their totals (D134); only `cap_hours`
  changes, in `scripts/milestones.json` and `docs/plans/v1.05.json`'s `budget_minutes`.
- **A turn that will still run past its raised cap is brought to Terry before the cap**, not at it.
- **T01 raised again, to 7 hours, and the release by the same 2 hours, to 12.5** (Terry, 10:51am
  Eastern, typed to the architect: "Raise T01 to 7 hours and add the same delta to 1.05"). At
  10:50am, 3.1 of T01's 5 hours were spent with one story of three merged: E1.05-T01-S01's Windows
  check found four Windows-only driver tests and a lease-cli case not fitted to F1, then a `--wait`
  bound that could end a second early (D156 T12), and E1.05-T01-S03 rebases on it and needs its own
  Windows check. T01's cap ends at 2:46pm Eastern; T02 keeps 5.5 hours.
- **T02 raised to 8 hours, and the release by the same 2.5 hours, to 15** (Terry, 8:59pm Eastern,
  typed to the architect: "go ahead and adjust all caps, work was waiting on me"). T02's PR #271
  opened at 6:47pm and its Windows runner started at 8:59pm, on his word to the keeper: 2 hours 12
  minutes in which both of T02's stories waited on him, E1.05-T02-S02 being done but for #271's
  merge. The raise is that wait, rounded up to the half hour. T02's cap ends at 1:37am Eastern,
  2026-12-12.
- **Two more hours on every cap and lease** (Terry, 9:00pm Eastern, typed to the architect: "Add two
  more hours to all caps and leases"): T02 to 10 hours, ending at 3:37am Eastern, 2026-12-12; the
  release to 17; T02's plan lease renewed to 4:30am and the architect's resident lease by two hours.

### D158. v1.05-T02's rulings: the last release's stop and `down -Unleased`

**Asked by v1.05-T02's dev lead for E1.05-T02-S01 (#0430), read at main eec173c; ruled by the
architect at 5:40pm Eastern, 2026-12-11.** RFC 2119 keywords; the capitals are load-bearing. They
apply D153 F3; U1 narrows it.
- **U1, which releases ask the stop:** a release step that succeeded, and leaves no live lease of
  the project on the platform, MUST ask F3's stop **when the host registry holds that host's record
  in state `ready`**, read without the registry lock, as the alias's ProxyCommand reads it. The
  read is a hint; `-Unleased` is the guard. A project with no host record asks nothing, having
  nothing to stop, and nor does a `creating` record: its provisioning run holds `provision.lock`,
  under which `-Unleased` would stop nothing, and a host left running by a failed run is the
  guard's (D56). This keeps the lease-cli harness's provisioning tripwire to the cases that seed a
  `ready` host and release its last live lease, and each such case names its own stand-in in the
  same PR.
- **U2, the program:** the provisioning run's operator (`AGENTSPACE_PROVISION_CMD`, else
  `agentspace-operator` beside the CLI), started detached with the provisioning run's variables and
  bounded start (host.rs's `start_run`), with `down -Host <project> [-Platform <os/arch>] -Unleased
  -Quiet`, never waited for.
- **U3, a failed release step asks nothing:** the stop is asked only after a release step that
  succeeded. A retry of a lease already `released` succeeds, and asks again when no live lease
  remains, which `-Unleased` makes harmless.
- **U4, `-Unleased`'s protocol,** as `retire` takes its locks, in the order of the locks (state.md):
  it needs `-Host`, and with `-All` is a usage error; it tries the host's `provision.lock` without
  waiting and holds it for its life, and finding it held stops nothing; it then waits for the lease
  state lock, reads the lease state file, and with a live lease of the project on the platform
  stops nothing; it releases the lease state lock before any call to AWS, then stops as plain
  `down`. Stopping nothing exits 0 with one line on stderr saying why, printed whatever `-Quiet`
  says, since it is the only record. It writes no alias and signs no certificate. A lease state
  file that cannot be read stops nothing and exits 1.
  **From v1.08 two of its reasons no longer hold** (D175 K14, #0478): it holds `provision.lock` until
  AWS has answered, not for its life, since its line in `release.log` is written after; and the line
  on stderr is not the only record of a stop not made, and is still printed whatever `-Quiet` says.
- **U5, the race cases:** both are required, each with a plant. A lease made before `-Unleased`'s
  read wins: nothing is stopped. A lease made after the read, while `-Unleased` holds
  `provision.lock`, MUST NOT be answered `ready` on the host being stopped: it stays `pending`, and
  a later `get` or `create` that finds the lock free starts the run that starts the host (D156 T4).
- **U6, the log line:** a second `release.log` line after the release step, in walk.rs's form,
  `<time> lease=<id> stop asked project=<project> platform=<os/arch>`, written only when the start
  was begun; none when no stop is asked.
- **U7, `IDLE_MINUTES`:** D156 T8's "sync's write of `IDLE_MINUTES=480` stays until T02-S01
  removes it" is already true at main (`box/system/idle.conf` holds `HORIZON_GRACE_MINUTES` alone),
  so S01 only corrects operator.md's sentence; the install brings it.
- **U8, what `lease touch` reaches** (asked by T02's dev lead for E1.05-T02-S02; ruled at 6:56pm):
  `agentspace lease touch` records proof in the lease's record on the laptop, which holds off the
  keeper's release (F13), and the host never reads it: the host's own proof stop (F14) reads only
  on-host proof, the proof file, transcripts and the boot. So a host whose only proof for an hour
  is a laptop's `lease touch` stops itself while its lease stays `ready`, and the next connection
  through the lease's alias starts it again, since the ProxyCommand runs `up` before each
  connection (D156 T9). That is what T01 merged; F11 and F14 read together promise more, and the
  gap is carded for v1.06. **The guide and lease-api.md's `touch` MUST say so**, and point a long
  quiet job at `agentspace-touch --` on the host.
  **Replaced from v1.08 for `touch` and `renew` of a `ready` lease on a Linux host by D171 G4**
  (E1.08-T01-S02, #0469): each now makes one ssh connection that the host reads. The gap stays for a
  `pending` lease and a host that cannot be reached, and for a `windows/amd64` lease until v1.12.
- **U9, the guide's strengths** (same question): taking a lease with `--wait`, using the installed
  CLI, and wrapping a quiet job in `agentspace-touch --` are SHOULD, since lease-api.md requires
  only that a caller handle `pending`. A project's session MUST NOT start or stop a host by any
  means but the lease commands, run `agentspace-operator` or `aws`, or read agentspace's state
  files (F9, D155). lease-api.md's "A host's life follows its leases" is brought up to D153 in
  E1.05-T02-S02, as the card's "docs for D153".
  **Replaced from v1.14 for a quiet job by D197's rulings during T02** (#0533): a long command during which no session
  writes MUST run under `agentspace-touch --`.

## v1.06: a lease ready in a minute

### D159. #0440 becomes v1.06, a release of its own, and the releases after it move down one

**Terry, 2026-12-13, 3:41pm Eastern: "Let's bump v1.06+ up to 1.07+ and create a 1.06 multi-turn
epic for this"**, on #0440, which the keeper found and carded that day on his word. RFC 2119
keywords; the capitals are load-bearing.

- **What was found (#0440, the keeper's measurements, 2026-12-12 and 2026-12-13):** a new lease on
  a stopped, already-provisioned host takes about 11 minutes to be `ready`. The EC2 start is under
  a minute; the rest is a full provisioning run, deploy, start, `sync`, `bootstrap`, `resync` and
  place (D46, D132). Since v1.05 the last release stops the host (D153 F3) and a first lease waits
  for the run (F1), so every work session pays it. Inside the detached run each ssh or scp step
  takes 19 to 26 seconds whatever it does, against 5.5 to 6.5 seconds for the same `ssh ... true`
  by hand; `aws ec2 describe-instances` and `aws ssm` processes lived 92 to 382 seconds with about
  1 CPU second and no TCP connection; `sync` took 250 to 294 seconds against 64 to 130 before
  2026-12-12; and the board token's 20-second push timed out in every run on 2026-12-12 and
  2026-12-13 but one. The cause is not established.
- **N1, the epics:** a new epic, #0441, is v1.06, holding #0440, folded into it and archived. The
  five epics after it are renamed one release down, each keeping its card and folded cards: #0334
  v1.06 to v1.07, #0335 v1.07 to v1.08, #0336 v1.08 to v1.09, #0337 v1.09 to v1.10, #0338 v1.10 to
  v1.11. #0434 `blocks` #0441, which `blocks` #0334; #0434's `blocks` of #0334 is removed. Earlier
  text that names "v1.06 (#0334)" means v1.07, and the same holds down to v1.10 (#0338), now v1.11.
- **N2, the names** are D154 N1's: stories `E1.06-Tnn-Smm`, branches `v1.06/e1.06-tnn-smm`,
  milestones `v1.06` and `v1.06-Tnn`, plan `docs/plans/v1.06.json`.

### D160. v1.06's layout: find the stall first, then a quick start for a provisioned host

**Laid out on Terry's word in D159 ("a 1.06 multi-turn epic").** RFC 2119 keywords; the capitals
are load-bearing. Each turn starts only when Terry says so, and the `v1.06` milestone waits on his
approval putting #0441 In Progress.

| Story | Turn | Where | Dev lead | Estimate |
|---|---|---|---|---|
| E1.06-T01-S01 | T01 | Laptop | T01 dev lead | 2.75 h |
| E1.06-T02-S01 | T02 | EC2, with a Windows check | T02 dev lead | 2.75 h |
| E1.06-T02-S02 | T02 | EC2, with a Windows check | T02 dev lead, after S01 | 1.5 h |

- **L1, T01, cap 3.5 hours, on the laptop** (D134: the stall is seen only in a provisioning run the
  Windows lease CLI starts detached, so it needs Windows): **E1.06-T01-S01, why commands stall in
  a detached provisioning run, and the fix.** Done when the cause is shown, not guessed, from a
  measurement that tells a detached run's connection from the same connection started by hand; the
  fix is merged with a test that fails without it; and three detached runs on a stopped,
  provisioned host each take every ssh and scp step in under 10 seconds and log no token warning.
  The board token's 20-second limit (operator.md, the push) is raised only if the cause, once fixed,
  leaves a measured reason to. Any run against the real state or a real host is the keeper's, at
  the dev lead's request through the architect (D126, D155); the dev lead's own runs use a
  throwaway home.
- **L2, T02, cap 4.5 hours, on agentspace's EC2 host under an `m` plan lease, once every T01 PR is
  merged** (D139 E1: the operator's provisioning steps are Linux-testable with stand-ins; each PR
  gets the Windows runner's check before its merge):
  - **E1.06-T02-S01, a quick start for a provisioned host.** A provisioning run on a `ready` host
    record whose host is at the size asked for, and whose last full run's fingerprint matches what
    a full run would send now, starts the host, waits for SSH (D153 F1), records and places, and
    skips deploy, `sync`, `bootstrap` and `resync`. Any other run is the full run, as today. Its
    rule waits on Q30.
  - **E1.06-T02-S02, the docs and the live check, after S01.** operator.md, driver.md, the project
    guide and keeper.md describe the quick start; the done-when is a lease on agentspace's stopped,
    provisioned host `ready` in under 2 minutes, which the keeper checks at the install.
- **L3, why in series:** T01's fix and T02's quick start both change the operator's provisioning
  run, and T02's timings are measured only once T01's stall is gone.
- **Q30, for Terry before T02:** the quick start skips the steps that keep a host in step with the
  laptop: the system files, the CA's key, `CLAUDE.md`, the localswim CLI and the token. The
  architect recommends the fingerprint cover each of those (the hash of `box/system`, the CA's
  fingerprint, the hash of `CLAUDE.md`, the localswim CLI's version and the operator's own
  version), recorded on the host's record at the end of each full run, and that a full run be made
  whenever any of them differs, when the record has none, or when the last full run is 7 days old
  or more. `sync -Host` by hand stays the way to bring a host in step at once. **Closed by Terry,
  2026-12-13, 5:52pm Eastern ("Accept Q30"): the recommendation stands as the rule for
  E1.06-T02-S01.**

### D161. v1.06-T01's rulings: programs the operator starts run unthrottled

**The architect, 2026-12-13, 4:15pm Eastern, for E1.06-T01-S01 (#0442), on its dev lead's
measurement at 4:14pm.** RFC 2119 keywords; the capitals are load-bearing.

- **What was shown:** a program started in a tree rooted at WMI's `Win32_Process.Create`, the
  detached start (driver.md, "The detached start"), runs under Windows' execution-speed power
  throttling, since no foreground app owns it. `aws --version` took 1.71 to 2.02 s there, against
  0.38 to 0.43 s by hand; with throttling turned off on the child right after its start it took
  0.36 to 0.51 s. The environment made no difference either way. Turning it off in the parent
  alone does not reach its children: the state is not inherited.
- **What the keeper measured by hand** (installed programs, agentspace's host, at 3:19pm and
  4:11pm): a connection took 5.5 and 6.5 s at a launch age of about 10.5 minutes, and 3.1 to 3.2 s
  at 62.5 minutes. So `up`'s wait on a host launched under 20 minutes ago (wait.rs) costs about 2.5
  to 3.5 s a connection by hand. That is a second, smaller cost.
- **P1, the fix, approved as the dev lead proposed:** on Windows, the operator's and the
  ProxyCommand's `main` turn execution-speed throttling off for their own process
  (`SetProcessInformation`, `ProcessPowerThrottling`, `ControlMask` `EXECUTION_SPEED`, `StateMask`
  0). agentspace-run's starts turn it off for each child right after the spawn, before the caller
  waits: `start`, `start_guarded`, and every start reached through `prepare_child_env`'s callers.
  It applies always, not only in a detached run. A failure to set it MUST be ignored silently:
  the program runs as today, and no output changes.
- **P2, the test:** a Windows test in agentspace-run starts a stand-in that waits, and reads the
  child's `ProcessPowerThrottling` through its handle, asserting `EXECUTION_SPEED` set in
  `ControlMask` and clear in `StateMask`. Each `main` gets one for its own process. Each test has a
  plant that removes the call, and the plant MUST fail it.
- **P3, the scope:** the keeper's holder and the programs the keeper starts (its guard, its
  idle-check reads) are also WMI-started, and may be throttled the same way. They are not this
  story's, and are carded as found. That card cites the backstop's `status -All did not end within
  120 seconds` lines of 2026-12-12.
- **P4, the launch-age cost (the dev lead's question B):** in this story, if the measurement after
  P1 shows a connection in a run still over the done-when's 10 s. The operator tells its nested
  `up`, through an environment variable beside `AGENTSPACE_NESTED`, the instance its own `up` or
  start-and-wait has already found ready in this command. The nested `up` then skips the
  launch-time read and the wait for that instance alone. The skip MUST NOT apply before the
  operator's own wait for the instance has succeeded in this command, nor to any other instance.
  operator.md's environment table gains the variable's row. If the connection is under 10 s
  without it, P4 goes to T02 with #0443.
- **P5, the done-when runs (the architect, 4:26pm, on the dev lead's question):** every host and
  lease alias names the installed ProxyCommand, so a run through a built operator alone still goes
  through the installed, throttled proxy. So the three runs MUST be made with the whole build
  installed. The keeper installs the PR's head once the architect has reviewed it, before the
  merge, and records each ssh and scp step's seconds from `provision.log` and any `resync
  warning`. The runs are made on a stopped, provisioned host of agentspace's own that no session
  uses, never another project's: agentspace's `linux/amd64` host if it is kept (D91), each run a
  lease `create --wait` and its release. If any step is 10 s or more, P4 is added on the branch
  and the runs are made again. If the head is not merged, the keeper installs `main` again.
- **P6, the host for those runs (Terry, 5:23pm Eastern, choosing among four the architect put to
  him):** agentspace has no `linux/amd64` host (the keeper, 4:28pm: no record, stack or instance),
  and its `linux/arm64` host runs the architect's session. Terry chose a new `linux/amd64` host
  over borrowing another project's stopped host, which the architect had recommended against P5's
  word. So the keeper's first lease on `linux/amd64` makes the host, a full make that is not one of
  the three runs, and its release stops it. The three runs follow on that stopped host. ~~The host is
  kept afterwards as D25 keeps a host, its disk billed while it exists.~~ **Changed by Terry,
  typed to the keeper and relayed to the architect at 6:46pm: "Terminate when not needed, 8 mins is a
  small price to pay vs a recurring cost that isn't used".** The host is kept only for #0444's live
  check (a lease on a stopped, provisioned host `ready` in under 2 minutes). Once that passes, the
  keeper retires it (`retire -Host agentspace -Platform linux/amd64`), which deletes its stack and
  disk. A later need for a `linux/amd64` host makes one again.
- **P7, reading the done-when (the architect, 5:40pm, on the dev lead's question; applied at
  5:51pm):** D160 L1's "every ssh and scp step in under 10 seconds" means a connection's fixed
  cost. A step that also moves data or does work passes when its time beyond that cost matches the
  same work by hand. The keeper's three runs from e2d78d4 (5:37pm to 5:50pm) met it:
  - A lease took 236 to 241 s, against about 11 minutes.
  - 16 of each run's 20 connections took 6.5 to 9.6 s, against 19 to 26 s.
  - No run logged a `resync warning`.
  - The four longer steps fall at the same places in every run: two localswim copies of about
    33 s, the bootstrap's `bash -s` of 10.4 to 11.6 s, and a system-folder copy of 9.7 to 10.5 s.
    The whole `sync` step, which holds most of them, took 94 to 96 s detached, within the 82 to
    100 s it takes by hand. So no throttling is left on the data path, and a step-by-step sync by
    hand was not needed. P4 goes to T02, as P4 says.

### D162. v1.06-T02's rulings: the quick start's record, fingerprint and log

**The architect, 2026-12-13, 6:01pm Eastern, for E1.06-T02-S01 (#0443), on its dev lead's design at
5:59pm.** RFC 2119 keywords; the capitals are load-bearing. Q30 and D160 L2 stand; these pin how.

- **Q1, the driver:** unchanged. driver.md's "On a `ready` host" still starts a run, and the run
  alone chooses a quick start or a full run. No CLI or contract change.
- **Q2, the record:** two optional members on a host's record in `hosts.json`. `full_run_at` is a
  UTC time in `last_attempt_at`'s form, the same instant the full run's `last_success_at` gets.
  `fingerprint` is an object of exactly five strings, `system`, `ca`, `claude_md`, `localswim`
  and `operator`. The writers are as the dev lead proposed:
  - A full run removes both in step 4.2's write.
  - A full run writes both at its end, in the write that records `last_success_at`, only when it
    succeeded by D77 and its resync logged `resync done`. The values are the ones computed at the
    run's start.
  - Every `deploy` removes both in its first record write.
  - `retire` removes the record.
  - Nothing else writes them: not the driver, the quick start, `sync` or the ProxyCommand.
  state.md's member table, its writers table and the schema gain them.
- **Q2's install:** the schema is strict, so a program built before this story cannot read a
  registry that holds them. **At its install the keeper program MUST be restarted on the new
  build**, on Terry's word typed to the keeper. The PR body says so.
- **Q3, the five parts:** `system`, `ca` and `claude_md` are as proposed.
  - **`localswim` is NOT the built binary's hash.** Go's compiler and linker are grandchildren the
    operator does not unthrottle (D161), so a build in every quick start would cost an unmeasured
    and likely large part of the minute the quick start exists to save. It is the localswim
    checkout's `git rev-parse HEAD` and the output of `go version`, as one string. When either
    program or the checkout is missing (when sync skips its step 7), it is `absent`. A checkout
    with any uncommitted change (`git status --porcelain` not empty), or a read that fails, gives
    no fingerprint, so the run is full and its log says why. **Git missing while Go and the
    checkout are present is a read that fails** (architect, 6:02pm, on the dev lead's question),
    since sync still installs the CLI. The git read is bounded to the checkout, with
    `GIT_CEILING_DIRECTORIES` set to its parent.
  - **`operator` is the SHA-256 of the running operator's own executable**, read through
    `current_exe` at run time. That is product behavior, not a check reading an installed program,
    so AGENTS.md's rule on cases does not reach it. Every test gives the value through a seam, and
    no test hashes an installed program. A read that fails gives no fingerprint, so the run is
    full.
  - **The patterns are as proposed**, `localswim` aside: `localswim` is `absent` or
    `^[0-9a-f]{40} go[^\r\n]+$`, the exact form being the implementer's.
- **Q4, the choice:** as proposed. The record was `ready` at the run's start. Under the lease state
  lock, the record's `instance_type` is in the map, and `decide_type_for` is none or equal to it. A
  fingerprint and a `full_run_at` are recorded, all five parts are equal, and now minus
  `full_run_at` is under 604800 whole seconds (strict, D156 T12). A `full_run_at` after now reads
  as none recorded.
  - **Ready is D153 F1's:** running, with its boot patch run finished, as `up` waits for. So the
    quick start makes no ssh connection.
  - It keeps both members as it read them.
- **Q5, `provision.log`:** a new step, `quick`, with the lines and the eight `skipped` reasons
  proposed, and a ninth: `The localswim checkout has uncommitted changes.`.
  - `reason` is written for the `quick` step's `skipped` and `failed` too.
  - There is no `quick` line on a record that was not `ready` or holds no fingerprint, so every
    existing case's log sequence stays as it is.
  - Every case that compares a record exactly is listed in the PR body.
- **Q6, a quick start that fails:** as proposed. `quick failed reason=<message>`, then the same
  run goes on as a full run from step 4, under the same lock, and only that full run places.
- **Q7, the token:** confirmed at main as the dev lead read it. The first lease connection's outer
  `up` pushes when the stamp is due, so a quick start loses nothing.
- **Q8, `sync` by hand:** it neither records nor removes the fingerprint. operator.md's `sync`
  says so in one sentence.
- **Q9, D161 P4:** not built in T02. A quick start makes no connection, and P4 saves only in a full
  run, about 50 to 70 s of one. It is carded in Backlog for full runs.
- **R1, deploy's write (the review's blocking finding, ruled at 7:20pm):** Q2's "every `deploy`
  removes both" MUST NOT make a deploy take `hosts.lock` before `cloudformation deploy` when it
  took none before (pin P30). A deploy removes the two members only when a type is passed, or when
  the record it has already read holds either member. That read holds, since deploy and a run both
  hold `provision.lock`, and only a run's end adds them.
- **R2, the flake (#0447):** it is #0443's own. The new fingerprint test forks children in the
  lib test binary, which makes #0402's inherited-lock race likely there. The test moves to its own
  integration binary in #0443, and #0447 is closed as #0443's.
- **R3, a fingerprint that cannot be made (the review's finding 6):** on a `ready` record, a run
  whose fingerprint cannot be made MUST log `quick skipped reason=The fingerprint could not be
  made: <msg>.` whether or not a fingerprint is recorded. Without it, a localswim checkout with an
  untracked file would make every run full for good, and no log would say why. A record with none
  recorded, whose fingerprint is made, still writes no `quick` line. The cases whose sequences
  this changes are fixed in #0443 and named in the PR body for the Windows runner. #0444's
  live-check steps have the keeper read the localswim checkout's `git status --porcelain` first.

### D163. v1.06's found cards go to v1.07, and v1.06 closes after T02

**Terry, 2026-12-13, 8:16pm Eastern: "Recommendation approved"**, on the architect's recommendation.
RFC 2119 keywords; the capitals are load-bearing.

- **The cards v1.06's turns found MUST be folded into v1.07 (#0334), not laid out in v1.06.**
  They are #0445 (the keeper's starts run throttled), #0446 (a full run's connections each
  repeat `up`'s wait), #0448 (`cargo fmt --check` fails on main) and #0449 (the operator plants
  S1 to S9 no longer apply). None is needed for v1.06's done-when, a lease ready in about a
  minute. Once #0443's quick start lands, a full run happens only when a part changed or once a
  week, and T01 fixed the path a lease's run takes.
- **They are folded when T02 closes**, as AGENTS.md's board rules say for a found card. A card
  T02 still finds goes the same way, unless it fails v1.06's done-when.
- **v1.06 gets no T03.** Its epic, #0441, follows its last story to Ready For Review once #0444
  merges and its live check passes.

## v1.07: checks that hold

### D164. v1.07's 28 cards become three releases, and the releases after them move down two

**Terry, 2026-12-14, 9:22am Eastern: "Yeah, split into 2+ multi turn epics, pushing existing 1.08+
up as needed to make room"**, on handoff-v1.06.md's view that 28 folded cards were too many for one
release. RFC 2119 keywords; the capitals are load-bearing. The split's shape is the architect's.

- **S1, three releases by theme:**

  | Release | Epic | What | Cards |
  |---|---|---|---|
  | v1.07 | #0452, new | **Checks that hold**: the test and review machinery every later turn leans on | #0448, #0417, #0427, #0435, #0426, #0428, #0437, #0450, #0422, #0424, #0449, #0419, #0425 |
  | v1.08 | #0453, new | **Leases and hosts you can trace**: what Terry meets when he uses a lease | #0451, #0446, #0445, #0436, #0438, #0439, #0420, #0423 |
  | v1.09 | #0334, retitled | **Measurement you can size from**: the sampler, its theme since D136 | #0298, #0304, #0300, #0299, #0381, #0384, #0385 |

  Each card moved whole, its text and the fold note it stood under, into its new epic's
  description, and #0334 keeps only its seven.
- **S2, the order:** the checks first, since a check that passes quietly or flakes costs every
  later turn a review round (handoff-v1.06.md, "The scope ahead"); the leases second, as
  the costs Terry meets in a work session; the sampler last, a release of its own measured with one
  real turn as its done-when says, #0299's cgroups last within it.
- **S3, the renames:** #0335 v1.08 to v1.10, #0336 v1.09 to v1.11, #0337 v1.10 to v1.12, and #0338
  v1.11 to v1.13, each keeping its card and folded cards, with a line saying so in its description.
  Earlier text that names "v1.07 (#0334)" means v1.09, and "v1.08 (#0335)" to "v1.11 (#0338)"
  mean v1.10 to v1.13.
- **S4, the board:** #0441 `blocks` #0452, which `blocks` #0453, which `blocks` #0334, which still
  `blocks` #0335; #0441's `blocks` of #0334 is removed. Both new epics are in Ready For Work.
- **S5, the layout:** Terry's "multi turn epics" is read as D159's "a 1.06 multi-turn epic" was
  read in D160, as the word to lay out. Only v1.07 is laid out (D165): v1.08 waits on v1.07 and
  v1.09 on v1.08 (AGENTS.md, "The board": an epic another `blocks` is not broken into stories
  until the blocking one is in Completed). Each is laid out only when Terry says so then.
- **S6, the names** are D154 N1's: stories `E1.07-Tnn-Smm`, branches `v1.07/e1.07-tnn-smm`,
  milestones `v1.07` and `v1.07-Tnn`, plan `docs/plans/v1.07.json`.

### D165. v1.07's layout: three turns, T01 on EC2 beside T02 on the laptop, then T03 on EC2

**Laid out on Terry's word in D164; its turns changed by D166 the same morning**, before any
started: T01 and T02 below are one turn, T01, and T03 is T02, with the story names D166 gives. RFC
2119 keywords; the capitals are load-bearing. Each turn starts only when Terry says so, and the
`v1.07` milestone waits on his approval putting #0452 In Progress.

| Story | Card | Carries | Turn | Where | Estimate |
|---|---|---|---|---|---|
| E1.07-T01-S01 | #0454 | #0448, #0417, #0427 | T01 | EC2, no Windows runner (R1) | 2.5 h |
| E1.07-T01-S02 | #0455 | #0435 | T01 | EC2, with a Windows check | 2.5 h |
| E1.07-T01-S03 | #0456 | #0426, #0428 | T01 | EC2, with a Windows check | 2.25 h |
| E1.07-T02-S01 | #0457 | #0437, #0450 | T02 | Laptop | 2.75 h |
| E1.07-T02-S02 | #0458 | #0422, #0424 | T02 | Laptop | 2.25 h |
| E1.07-T03-S01 | #0459 | #0449 | T03 | EC2, with a Windows check | 2.75 h |
| E1.07-T03-S02 | #0460 | #0419, #0425 | T03 | EC2, with a Windows check | 2.5 h |

- **L1, T01, cap 4 hours, on agentspace's EC2 host under an `m` plan lease** (D134, D139 E1): its
  three stories side by side, one dev lead, peak 4 agents. Its cap carries a Windows check of about
  1 hour 40 minutes (handoff-v1.06.md).
- **L2, T02, cap 3.5 hours, on the laptop beside T01** (D134: the keeper and lease-cli lanes are
  Windows-only, and both stories are found and shown only by runs there), one dev lead, started by
  the keeper. No T02 story touches a file a T01 story owns, but for the one shared file R4 and R9
  name, with who owns which part of it.
- **L3, T03, cap 4 hours, on agentspace's EC2 host once every T01 and T02 PR is merged:** #0449's
  plants are regenerated at a `main` that holds T01-S01's formatting, which moves the code under
  them; #0425's rows quote test names at `main`; and #0419's comments sit in files T01 and T02
  change. One dev lead, peak 3 agents.
- **L4, the release's cap is 11.5 hours**, the sum of its turns.

**The rulings each story carries:**

- **R1, #0448 (T01-S01):** one formatting-only commit, `cargo fmt --all` run on this host, where a
  deep folder's os error 206 does not arise. It MUST change only whitespace and line breaks, shown
  by every changed file being equal before and after once all whitespace is removed, and by the
  workspace's tests passing in the same counts at `main` and at the head. The story is the one
  exception to the rule that an implementer runs `cargo fmt` on its own story's files only. From
  its merge, the architect's review runs `cargo fmt --all --check` on this host at every PR's head,
  and adds that step to architect.md; the story MUST NOT edit architect.md. No Windows runner:
  the architect checks that the diff under `crates/` is whitespace, doc links and comment lines
  alone, and runs `cargo check --tests` with `--target x86_64-pc-windows-msvc` on the touched
  crates, as architect.md's review step 3 says.
  - **R1a (architect, 2026-12-14, 9:40am Eastern, for #0454, on its dev lead's finding):** rustfmt's
    own output at 47a2b60 is not whitespace alone: it adds or drops a comma before a closing
    bracket, wraps one closure body in a block (`stop.rs`, about line 280) and moves one `mod` line
    (agentspace-operator's `lib.rs`, about line 54, with no `#[macro_use]` near it). So R1's proof
    is: every changed file is equal before and after once all whitespace and each comma before a
    `)`, `]` or `}` are removed, but for those two changes, each named in the commit's body; and
    the workspace's tests pass in the same counts at `main` and at the head. Any other difference
    MUST go to the architect before the push.
- **R2, #0417 (T01-S01):** each of the seven links gets a path or a disambiguator (`fn@`, `mod@`).
  A rustdoc check joins the review, gating by review as `cargo xtask anchors` does (D141 A7):
  `cargo doc --workspace --no-deps --document-private-items` with `RUSTDOCFLAGS` set to
  `-D rustdoc::broken_intra_doc_links`, natively and, for a crate built only on Windows, with
  `--target x86_64-pc-windows-msvc`. The story shows it exits 0 at its head and non-zero with one
  planted broken link, and names the exact commands in its PR body; the architect adds them to
  architect.md.
- **R3, #0427 (T01-S01):** comments only, as the card says.
- **R4, #0435 (T01-S02):** confirm at file and line first. Every case file in every lane that
  prints a FAIL line MUST exit non-zero, and a harness that cannot run MUST print one line saying
  what it could not do and exit non-zero, on every platform. A lane keeps the exit codes it already
  documents; where it documents none, a FAIL exits 1. Shown by the `linux/arm64` run that found it
  now exiting non-zero, and by a plant that restores exit 0 failing a case. The sweep reads every
  lane; it fixes `conformance/lease-cli`, `conformance/operator` and `conformance/new-host`, and
  reports a finding in `conformance/keeper` to the architect, which cards it, since T02 owns that
  lane during T01. It MUST NOT change `harness.ps1`'s `Remove-ConformanceHome` beyond an exit path:
  that function is T02-S02's (R9). The second of the two to merge rebases. The Windows check runs
  every lane it touched, whole, so no sound case newly exits non-zero.
  - **R4a (architect, 2026-12-14, 9:42am Eastern, for #0455, on its dev lead's runs 820 to 826):**
    #0435's exit 0 does not reproduce. Every lease-cli case file exits 1 with its FAIL on
    `linux/arm64`, at `main` and at the commit #0435 was found on; a 0 comes only from how a run is
    read, through a pipe or after a later command. So the story is: the lease-cli harness, and
    through it the operator lane, checks at load whether it can run here, before any case's code.
    On a host that is not Windows it prints one `SKIPPED` line saying so and exits 2, as the keeper
    lane already does, so one platform answer holds across lanes. Any other reason it cannot run,
    such as no `TEMP`, prints one `FAIL` line and exits 1. The check takes the platform as a
    parameter, so a case tests both on Windows. A new case file, `test-exit-codes.ps1`, runs
    fixture files in a child `pwsh -File` and checks each exit code, with a plant that makes a
    FAIL exit 0. conformance.md says a caller MUST read the exit code of `pwsh -File` itself, never
    through a pipe or after a later command. The done-when's Linux run is the same run exiting 2
    with its one line. **Placed, not at load** (the dev lead, the same morning, agreed): the keeper
    lane and `box/windows/tests` also load this harness, so the check runs first in
    `New-ConformanceHome` and first in `host-commands-common.ps1`'s `Invoke-HostFile`, before
    any code that needs the platform, and the keeper lane's own SKIPPED line is unchanged.
- **R5, #0426 (T01-S03):** the pattern names what MUST NOT follow `agentspace` for it to be a bare
  host: a host-name character (`[A-Za-z0-9_-]`), or a `.` followed by one, which makes a domain.
  So every form the card lists is a hit, and `format!("ssh agentspace{}", ...)` stays a hit,
  written in pieces under D144 C1. Each form is planted in a new test file beside
  `scripts/test-check-alias-names.ps1`, and every form `main`'s check misses fails there against
  `main`'s script. The check is clean on `main`; a hit it finds there goes to the architect first.
- **R6, #0428 (T01-S03):** the check reports a `function:` drive definition whose name matches an
  alias (`Set-Item` and `New-Item` with `function:`, by name or `-Path`, and `${function:name} =`),
  each with a planted case in `scripts/test-check-alias-names.ps1`. The script's header says so;
  AGENTS.md's sentence on the gap is the architect's to change at the merge. The Windows check runs
  both scripts' tests and both checks over the repository on Windows pwsh 7.
- **R7, #0437 and #0450 (T02-S01):** each cause is confirmed first, by a run that keeps its home on
  a loaded laptop. #0437: the case's keeper runs until the case stops it, or with a pass budget
  sized to the case's steps with margin, and the case fails by name when the keeper exited before
  the case's last wait, never as a missing start. #0450: the case's deadline is set from the
  backoff keeper.md gives, with margin; if the holder restarts slower than keeper.md says, that is
  a product finding brought to the architect, not a case change. Each case MUST pass 20 runs alone,
  narrowed to the case where the file allows it, and 5 beside a load, with a plant that breaks what
  it checks still failing it. C: MUST have 200 GB free before any build.
- **R8, #0422 (T02-S02):** every function a closing `finally` calls is defined before the `try`, as
  D147 E2 did for `Stop-Tracked`, in `test-unmet-keeper-guard.ps1` and every other keeper
  conformance file with the same fault. A plant that throws before the function's old definition
  shows the first error printed and no not-recognized error.
- **R9, #0424 (T02-S02):** the architect's hypothesis on #0424 (the removal meets the held lock
  before the marker) is tested first, under p9 on Windows. Then 9a and 9d fail under p9, by a
  marker the removal is sure to reach first or one checked in several places, or the record says
  why the removal stops. The error MUST stay one-sided: no case passes a run that removed a live
  sibling's files. The story owns `conformance/lease-cli/test-home-sweep.ps1` and `harness.ps1`'s
  `Remove-ConformanceHome`.
- **R10, #0449 (T03-S01):** S1 to S9 are regenerated through `make-plants.ps1` at `main` after
  T01 and T02. Each applies, builds and fails its named case, read with `scripts/plant-verdict.ps1`
  from the Windows runner's output. A new script checks that every committed plant under
  `conformance/*/plants/patches` applies at a given checkout (`git apply --check`), exiting 0 when
  all apply, 1 naming each that does not, and 2 when it cannot run; any other plant it finds
  stale is regenerated in this story if that fits its estimate, and carded otherwise. The architect
  adds the script to architect.md's review step.
- **R10a, #0449 (T02-S01; ruled 3:19pm Eastern, 2026-12-14):** no plant is regenerated. The dev
  lead showed that all 43 committed plants pass `git apply --check` in a checkout at aca26e7, and
  that in a `git archive` extraction exactly the 11 on `.ps1` files fail it and pass with
  `--ignore-whitespace`: a committed plant is stored with LF, and the extraction writes `.ps1`
  files with CRLF. So #0449's "no longer apply" was the extraction's line endings, never moved
  code. The new check compares each patch with LF copies of its target files, so it answers the
  same in a checkout and an extraction without loosening whitespace; it finds every lane's
  patches folder by listing, says how many plants it checked, and exits 2 on none. The plants'
  READMEs say to apply with `--ignore-whitespace` in an extraction. The Windows runner still
  reads S1 to S9 each caught by its named case.
- **R11, #0425 (T03-S02):** conformance.md's section "v1.0-T04-S01's cases and plants" describes
  today's cases. Its history note becomes one sentence naming the commit that merged v1.0-T04-S01,
  where what it shipped can be read. Every row is made to agree: each test name matches the code at
  `main`, and each retired plant it cites (R2b, R2c, R4, R9a to R9c, R10, R11) is removed or
  replaced by the case's current tag. The box wording in conformance files the card's comments list
  ((e), (g), (k), (n)) goes with it. Result names change only as D144 C4 allows, and no assertion
  is loosened.
- **R12, #0419 (T03-S02):** each comment that cites one of operator.md's three old headings by text
  names the new heading, counted at `main` before and after, item (f) of #0425 among them, with
  `scripts/check-no-agentbox.ps1` still passing.
- **R12a, #0419 (T02-S02; ruled 3:18pm Eastern, 2026-12-14):** operator.md renamed a fourth
  heading the same way, "Starting the box and waiting for it", cited by text about 20 times at
  aca26e7. It is R12's fault too: every citation of it names the new heading, the two result
  messages of `test-unmet-sync-patch-wait.ps1` included, each result name changed only as D144 C4
  allows and listed in the PR body. The six `(plant R10-keeper-names)` tags of
  `test-unmet-hosts-pass.ps1` lose the retired plant's tag, as plants/README.md says.

### D166. A turn is the cards that run at the same time

**Terry, 2026-12-14, 9:31am Eastern, on D165's layout: "all cards in a turn should be able to run at
the same time. If we have cards in T01 and T02 that can run simultaneously, that needs to be like
T01 Windows and T01 Linux or something".** RFC 2119 keywords; the capitals are load-bearing.

- **W1, the rule:** only one turn of a release MAY run at once (Terry, 9:32am: "in other words only
  one turn can run at once"). So stories that can run side by side MUST be one turn, whichever host
  each runs on, and a new turn MUST start only where its stories wait on the turn before. AGENTS.md, "The
  board", carries it. v1.3 and v1.4 laid out a laptop turn beside an EC2 turn as two turns (D142,
  D145), which this ends.
- **W2, a turn on two hosts** has one dev lead on each side, named by where it runs:
  `Agentspace Inception v1.07 T01 dev lead (EC2)` and `Agentspace Inception v1.07 T01 dev lead
  (laptop)`, the architect starting the first and the keeper the second (AGENTS.md, "Roles and pull
  requests"). Each side's stories go to its own dev lead. The laptop's dev lead reads the board
  watcher as `agentspace-v1.07-t01-laptop`. **A side MAY have several dev leads** (Terry, 9:35am:
  "Can run multiple devs if needed per platform"), each with its own stories, numbered in its name
  (`Agentspace Inception v1.07 T01 dev lead 1 (EC2)`); v1.07's T01 has three on EC2, one per story,
  and one on the laptop, whose S04 loops need a laptop that runs nothing else beside them.
- **W3, its milestone:** one turn milestone, `v1.07-T01`, holding every story of both sides, added
  once the first side's dev leads are confirmed running, with that side's stories moved to In
  Progress; the other side's stories move when its dev lead is confirmed running, so its wait on a
  start is not on the clock. It is removed once every dev lead of the turn is archived. Its cap is the
  longer side's. A turn's lease is asked with a plan of the whole turn; its laptop stories add
  agents the host does not run, which can only size it up, and v1.07's T01 is `m` either way.
- **W4, v1.07's turns, renaming D165's:**

  | D165's name | D166's name | Card | Side |
  |---|---|---|---|
  | E1.07-T01-S01 | E1.07-T01-S01 | #0454 | EC2 |
  | E1.07-T01-S02 | E1.07-T01-S02 | #0455 | EC2 |
  | E1.07-T01-S03 | E1.07-T01-S03 | #0456 | EC2 |
  | E1.07-T02-S01 | E1.07-T01-S04 | #0457 | Laptop |
  | E1.07-T02-S02 | E1.07-T01-S05 | #0458 | Laptop |
  | E1.07-T03-S01 | E1.07-T02-S01 | #0459 | EC2 |
  | E1.07-T03-S02 | E1.07-T02-S02 | #0460 | EC2 |

  T01's cap is 4 hours (its EC2 side's; the laptop side's work is D165's 3.5 hours), and T02's is
  4 hours, once every T01 PR is merged. The release's cap is 8 hours, replacing D165 L4's 11.5.
  D165's rulings stand, each read with the new names; its branches follow them
  (`v1.07/e1.07-t01-s04`, and so on).

### D167. The two cards v1.07-T01 found are folded into v1.07

**Decided 2026-12-14 by the architect, at v1.07-T01's close, under AGENTS.md, "The board" (a card
found during a turn is folded into the release epic it fits when that turn closes).** RFC 2119
keywords; the capitals are load-bearing.

- **#0461** (four doc comments name items that no longer exist, after #0454) **and #0462** (the
  box-wording check misses a quoted host, other tools and `Command::new`, after #0456) **are folded
  into v1.07's epic, #0452, whole, and archived.** Both are checks or the comments a check reads,
  which is v1.07's subject (D164).
- **Neither is laid out.** Each keeps #0452 open until a story carries it or Terry moves it to
  another release; a story for either MUST wait on his word, as every layout does.

### D168. The card v1.07-T02 found is folded into v1.07

**Decided 2026-12-14 by the architect, at v1.07-T02's close, under AGENTS.md, "The board" (a card
found during a turn is folded into the release epic it fits when that turn closes).** RFC 2119
keywords; the capitals are load-bearing.

- **#0463** (the operator plants S3, S4 and S5 fail 25, 5 and 50 cases that carry no tag, after
  #0459) **is folded into v1.07's epic, #0452, whole, and archived**, with the note that the
  plants README does not say `scripts\test-retire-v10-box-record.ps1` runs only on Windows. It
  is about what a plant's verdict proves, which is v1.07's subject (D164).
- **It is not laid out.** With #0461 and #0462 (D167) it keeps #0452 open until a story carries
  it or Terry moves it to another release; a story for it MUST wait on his word, as every layout
  does.

### D169. v1.07 gets a third turn for its three found cards

**Decided 2026-12-14 on Terry's word** (6:58pm Eastern, typed to the architect: "whatever you
recommend is fine", in answer to whether #0461, #0462 and #0463 become a T03 in v1.07 or move to
v1.08; the architect's recommendation was a T03). RFC 2119 keywords; the capitals are
load-bearing. It adds to D165's layout, under D166.

- **X1. T03 is three stories at once, on two sides, 3 hours:** on agentspace's EC2 host,
  E1.07-T03-S01 (#0464, carrying #0461) and E1.07-T03-S02 (#0465, carrying #0462), a dev lead
  each; on the laptop, E1.07-T03-S03 (#0466, carrying #0463), since
  `scripts\test-retire-v10-box-record.ps1` runs only on Windows and the story has no
  Linux-testable part (D139 E1). Its plan is [docs/plans/v1.07.json](plans/v1.07.json): 4 agents
  at once, an `m` plan lease. The `v1.07` milestone's cap goes from 8 hours to 11. The turn starts
  only when Terry says so.
- **X2. S01 has no Windows runner.** Its diff under `crates/` is comment lines alone, as D165 R1
  ruled for #0454, and rustdoc's link check for the Windows target is its gate.
  - **X2a** (the architect, 2026-12-15, on #0464's dev lead's premise check): the push crate's
    wiring is in `push_using_with_host`, not in `push_to_host` as the card says, and the comment
    names the real one. The story also takes sync's `take_run_lock` comment, which #0461 names and
    the card dropped, and the lock comment on `HostsLock`, which makes the same claim.
- **X3. The forms the box-wording check MUST catch** (the ruling #0462 asked for), where the host
  is the bare alias `agentspace`, with or without `user@` and a trailing `:path`: a host in single
  or double quotes; an option value in quotes before the host; the host in any letter case; and
  the same forms after `scp`, `sftp`, `rsync`, `ssh-copy-id` and `autossh`. Rust's
  `Command::new("ssh")` with the host as a later `.arg(...)` is out of the check's reach: its
  header MUST say so, and its test MUST show that line not caught, so the header claims no more
  than the test shows. A new form that hits an allowed line of `main` goes to the architect.
  - **X3a, how X3 is read** (the architect, 2026-12-15, on #0465's dev lead's premise check, which
    found every X3 form missed at `main`): right after the tool and its options, the bare alias is
    a hit for all six tools. After another operand, for `scp` and `rsync` only, it is a hit only
    with its `:`, since without one it names a local file. A quoted host needs its closing quote,
    and an escaped quote in a Rust string counts as a quote. A config block's `Host` line takes the
    alias in any case, and a quoted host there stays unseen. The header MUST state each limit, and
    the test MUST hold a line that is not a hit for each.
- **X4. S03 tags or lists, and loosens nothing.** Each case an operator plant fails is tagged with
  the plant, where the plant's edit is what the case checks, or listed in the plants README as
  that plant's collateral with why. No patch is regenerated (R10a).
- **It replaces D167's and D168's "not laid out"**: the three cards now have stories, and v1.07's
  epic follows its last story to Ready For Review.

### D170. The card found after v1.07-T02 is folded into v1.08

**Decided 2026-12-15 by the architect, at v1.07-T03's close, under AGENTS.md, "The board" (a card
found during a turn is folded into the release epic it fits when that turn closes).** RFC 2119
keywords; the capitals are load-bearing.

- **#0467** (a connection started agentspace's host again 28 seconds after the last release
  stopped it, found by the keeper on 2026-12-14) **is folded into v1.08's epic, #0453, whole, and
  archived.** It asks what #0439, already there, asks: who started a host that no live lease
  explains. One story SHOULD carry both.
- **It is not laid out.** v1.08 MUST NOT be laid out until Terry says so.

### D171. v1.08's design: what starts a host, and the seven other cards

**Designed 2026-12-15 by the architect, on Terry's word that v1.08 is next** (3:31pm Eastern:
"Yes, v1.08"), **with no story made** (3:30pm: "do not create stories yet"). RFC 2119 keywords; the
capitals are load-bearing. The cards are folded in #0453. Each claim was read against the code at
3e762c6; what is likely and not shown says so. A dev lead's premise check MAY still change a ruling,
through the architect.

**What the reading found**
- **A lease or project alias cannot start a host without a live lease.** The ProxyCommand already
  refuses one whose lease is not `ready` before it reads the registry (#0229). Two ways remain:
  - **A host alias, `agentspace-host.<host name>`, starts its host whatever the leases say**
    (`choose`, agentspace-ssh-proxy's host.rs).
  - **A connection already past its lease check** when the last release stops the host finds it
    `stopping`, waits until it is `stopped`, and starts it (agentspace-box's wait.rs).
- **#0467's restart was the keeper's own, as far as its logs can show.** Its proof check reads a
  running host over ssh through that host's alias (idle.rs, `read_host`), on the watch loop's
  thread. On 2026-12-14 (Eastern) every host's passes stopped together from 7:00:55pm to 7:02:27pm,
  against the usual 30 seconds, so a check was under way when the host was stopped at 7:01:30pm and
  started at 7:01:58pm. It ended with `step=host ... ssh exited 255` at 7:02:11pm. The 28 seconds
  fit the wait for `stopped`. The releases of 2026-12-15, with no check logged then, restarted
  nothing. No log names the program that made the start, which G3 is for.
- **#0439's starter is still not known.** A host alias is the one way the code leaves open. No line
  of the keeper's logs of that morning names personal-assistant.

**The rulings**
- **G1, the ProxyCommand starts a host only for a live lease** (#0439, #0467; D153's "a lease means
  a running host"). For any alias, when `AGENTSPACE_NESTED` is not set, it MUST read that the host
  has a live lease right before `start-instances`, and after a wait for `stopped` as well. With none
  it starts nothing, says so and exits 1. A running host is reached through its host alias as now.
  Lease records that cannot be read start nothing. `agentspace-operator up -Host` stays the way a
  person starts a host with no lease.
- **G2, the keeper's read never starts a host:** it sets `AGENTSPACE_NO_START=1` for its ssh, and a
  ProxyCommand that reads it MUST NOT start the host, live lease or not.
- **G3, every start is logged,** by each program that calls `start-instances`, one line to a
  `start.log` beside `guard.log`: the time, the host name, the program, the kind of alias, whether
  it is nested, and the image names, never the command lines, of the processes above it. A line that
  cannot be written MUST NOT fail the start.
- **G4, `lease touch` and `renew` reach the host** (#0438; it replaces D158 U8's gap): after the
  record is written, each makes one bounded ssh through the lease's alias, whose connection stamps
  the proof file. A failure is one warning line and changes no exit code. On `windows/amd64`,
  which has no stamp for each connection, the gap stays, documented, for v1.12.
- **G5, the proof check leaves the watch loop's thread** (#0436): it runs on a thread of its own, one
  at a time, and a check due while one runs is skipped. A keeper that ends MUST end the check's
  programs. A case MUST show a pass that is not held while a check's stand-in hangs.
- **G6, the keeper and its reads run unthrottled** (#0445): measured first on the laptop, as #0442
  was. Then D161 P1's fix goes into the keeper's `main` and each program it starts. If the
  measurement shows no throttling, the story records that and changes nothing.
- **G7, a full run's connections do not repeat `up`'s wait** (#0446): the operator names the instance
  its own wait found ready in a variable for its children, and a nested `up` skips the launch-time
  read and the wait for that instance alone.
- **G8, an untracked path Go never builds does not make a run full** (#0451): a `??` entry with a
  component that starts with `.` or `_`, or is `testdata`, is not an uncommitted change. Every other
  entry counts as now.
- **G9, `choose` reads the registry once** (#0420): the `ready` record the first read found is the
  answer, and the message that cannot be reached goes.
- **G10, `release.log` says when the last walk looked** (#0423): the release's line gains one last
  field, the time its last walk took the process list, as a Windows file time. R15 uses it as its
  cut-off and SKIPs a client made after it. Every reader of that line is found first.

**The shape proposed, which is not a layout:** six stories in two turns, all on EC2 (D139 E1). T01,
five at once: G1 to G3 with G9; G4; G5 with G6, whose measurement is its Windows runner's; G8; and
G10. T02, G7, since it changes the same wait as G1. The stories, their turns and their caps are
made only on Terry's word.

### D172. v1.08's layout: seven stories in two turns, and the points D171 left open

**Laid out on Terry's word** (4:11pm Eastern, 2026-12-15, in the architect's starting prompt: "This
is my word to lay out v1.08 (#0453) from D171: you may now create its stories"). RFC 2119 keywords;
the capitals are load-bearing. Every claim of D171 and of the nine folded cards was read against the
code at 9b041e3. Each turn starts only when Terry says so, and the `v1.08` milestone waits on his
approval putting #0453 In Progress.

| Story | Card | Rulings | Carries | Turn | Estimate |
|---|---|---|---|---|---|
| E1.08-T01-S01 | #0468 | G1, G2's ProxyCommand side, G9; K1 to K5 | #0439, #0467, #0420 | T01 | 2.75 h |
| E1.08-T01-S02 | #0469 | G4; K6, K7 | #0438 | T01 | 2.5 h |
| E1.08-T01-S03 | #0470 | G2's keeper side, G5, G6; K8, K9 | #0436, #0445 | T01 | 2.75 h |
| E1.08-T01-S04 | #0471 | G8; K10 | #0451 | T01 | 1 h |
| E1.08-T01-S05 | #0472 | G10; K11 | #0423 | T01 | 2.25 h |
| E1.08-T02-S01 | #0473 | G3; K12 | #0439 | T02 | 2.5 h |
| E1.08-T02-S02 | #0474 | G7; K13 | #0446 | T02 | 2 h |

- **L1, T01, cap 5 hours, on agentspace's `linux/arm64` host under an `m` plan lease** (D134, D139
  E1): its five stories at once, four dev leads: the first with S01, the second with S02, the third
  with S04 and then S03, the fourth with S05. It was laid out with three, S02 and S05 under one;
  the architect changed it as the turn started (2026-12-15), since one dev lead's stories run one
  after the other, and those two would have filled the cap. The plan counts 8 agents at once, with
  one dev lead; 11 with four, which `m` still holds. v1.07's T01, also five stories, took 4 hours
  21 minutes.
- **L2, T02, cap 4 hours, on the same host once every T01 PR is merged:** its two stories at once, a
  dev lead each. Its plan counts 4 agents at once. Both wait on S01, whose start seam they fill.
- **L3, the release's cap is 9 hours**, the sum of its turns. Its plan is
  [docs/plans/v1.08.json](plans/v1.08.json).
  - **Raised 2026-12-15 on Terry's word** ("Yes, 8 hours", 8:04pm Eastern): T01's cap to 8 hours, so
    it ends at 12:28am, and the release's to 12. T02 keeps its 4. What was left then was Windows
    test time; every story's code was written, and #286 and #287 were merged.
- **L4, every story gets a Windows check at its final head** (D139 E4), each turn's by one runner.
  **T01's runner starts with the turn, not at the first pull request**: S03 cannot be built before
  its measurement (K9), and v1.07-T02 lost 1 hour 46 minutes to a late start. The whole operator
  lane is run once a turn, at the head of the story that changes the ProxyCommand or the operator
  most, S01 in T01 and the later to merge in T02; every other story names its own files.

**What changed from D171, and why**
- **G3 is a story of T02, not part of the first story.** With G3 the first story passed 3 hours
  (AGENTS.md, "The board"), and G3 fills the seam that story makes. So T02 has two stories and a cap
  of 4 hours, not 3.
- **G2 also covers the ProxyCommand's own token push** (K3), a second way to the same restart.
- **G4 makes no ssh for a `pending` lease**, which has no alias yet.
- **G5's "end the check's programs" spares a `lease release` under way** (K8).
- **G10's time is the walk's first look, not its last** (K11): a walk looks for clients once, and
  its later looks find only their descendants.
- **G1 to G3 reach `agentspace-sync` too.** Its provisioning run, `sync` and `bootstrap` use the same
  step; the handoff's table left them out.

**The pins**
- **K1, the seam (S01):** `agentspace-box`'s start-and-wait step takes one more argument, a trait
  object its caller gives, asked with the instance ID before each `start-instances`, and once more
  before the wait for `stopped`, so a refusal does not wait first. An error ends the step with
  nothing started. The operator's `up`, `sync`, `bootstrap` and `provision` give one that always
  allows. The step itself MUST NOT read a lease. **Corrected 2026-12-15, in T01 (#288):** four public
  functions stand over the step and take the gate, not three.
- **K2, what is live (S01):** a record of the host's project and platform for which
  `agentspace_state::is_live` is true, the function the last release's stop and the guard already
  use (the guard through `live_count`), so a start and a stop never disagree. It and the keeper's
  `live_hosts` differ only for a `ready` record with no readable `expires_at`, which a valid file
  never holds. The read is the ProxyCommand's own, with its retries; a file that cannot be read
  starts nothing.
- **K3, `AGENTSPACE_NO_START` (S01, S03):** set and not empty, nothing that ProxyCommand does starts
  a host, whatever `AGENTSPACE_NESTED` and the leases say. The keeper sets it to `1` for its proof
  read's ssh, and the ProxyCommand sets it to `1` for its token push's ssh: that push is nested, so
  G1 does not cover it, and a release during it could start the host again.
- **K4, the lines (S01),** each the same for a caller and a person, with exit 1:
  - No live lease: `agentspace: No lease is live for this host; it was not started, and no
    connection was opened. Create a new lease.`
  - `AGENTSPACE_NO_START`: `agentspace: The host is not running, and this connection may not start
    it; no connection was opened.`
  - Records that cannot be read: the line `unreadable_refusal` gives today.
- **K5, what is left (S01):** a release that ends between the read and `start-instances` can still
  leave a started host, for the length of one AWS call. The guard stops it. The docs say so.
- **K6, the touch's ssh (S02):** for a `ready` lease on a Linux platform, after the record is written
  and the lock freed, one `ssh <alias> true` in batch mode with no forwarding, bounded at 90
  seconds as the keeper's read is, its whole tree ended at the bound. It MUST NOT set
  `AGENTSPACE_NESTED`, so G1 decides for it as for any connection, nor `AGENTSPACE_NO_PROOF`. A
  failure is one line on standard error, `agentspace lease <touch|renew>: warning: The lease's host
  could not be reached: <why>. Its proof of life is recorded on this machine only.`, with no path
  and no backend text; the document and the exit code do not change. `windows/amd64` gets no ssh.
- **K7, isolation first (S02):** today neither command starts a program, and the lease-cli lane names
  no stand-in for ssh. Before any test runs, every in-process test and every lane that runs `touch`
  or `renew` MUST be given one through `AGENTSPACE_SSH_CMD`, the lane's harness by default, so that
  no check reaches Terry's real ssh configuration (AGENTS.md, "Terry's real files in a review").
  The keeper lane's case A14 runs the real `lease touch`, and is S02's line in S03's file.
- **K8, the check's thread (S03):** one check at a time, the next due `-IdleIntervalSeconds` after
  the last one's end, as now. A keeper that ends by `-MaxPasses` starts no further program, ends a
  status or ssh read at once, and waits for a `lease release` under way to end or reach its bound: a
  release cut off part way could leave its stop unasked, with no later check to retry it. Each
  conformance case that relies on a check inside a pass (A4 and A11 count three) is read again.
- **K9, the measurement (S03):** the Windows runner measures before the story changes anything, one
  program's time and CPU time from a WMI-started keeper and by hand, for the proof check's children
  and for the holder. The holder is started by `agentspace-launch`, so its start is in the story
  too. With no throttling shown, the story records that and changes nothing for G6.
  - **Corrected 2026-12-15:** the installed keeper program is started by Task Scheduler, its logon
    task, and not by WMI. No Task Scheduler arm was measured; the arms were by hand and WMI, and a
    below-normal priority one, since the running keeper is at that priority.
  - **Measured 2026-12-15, in T01 (S03, #290):** under WMI a program took 4.2 times its by-hand wall
    time, and 1.2 times with its throttling off; below-normal priority with the throttling off took
    0.76. So the throttling is the cause, priority is none, and G6 was built.
  - **The check of the fix was changed on the day, before it ran.** The story's rule wanted the plain
    WMI program at 3 times the by-hand one or more; three runs gave 2.84, 2.81 and 2.70, since the
    by-hand program was slower that evening (about 500 ms against 345), for a reason not known. Those
    runs were not counted and the 3 was not lowered. In their place the unfixed keeper and the fixed one
    ran back to back, each throttled row to be at least 2 times slower unfixed: they were 3.5 to 4.4
    times. **A later measurement SHOULD compare the two builds back to back**, not with a program
    started by hand.
- **K10, the reading of changes (S04):** `git status --porcelain -z`, so a name with a space or a
  quote is read whole. Only a `??` entry can be passed over, and by its path's components alone.
  Go's builder also takes in a file a `//go:embed` pattern names, whatever its folder. The keeper
  read the laptop's localswim checkout at 4:14pm Eastern, 2026-12-15: its one such line, in
  `web/assets.go`, names seven files under `generated/`, with no folder and no wildcard, so no path
  this rule passes over can reach the CLI. operator.md names that limit, for a later embed line. The
  same read found `git status --porcelain` empty there, so the `.worktrees/` that #0451 met no longer
  shows; the rule stands, and its live check is made only if an untracked path of that kind is there.
  - **Added 2026-12-15, in T01 (S04, #287):** an untracked `.gitignore`, `.gitattributes` or
    `.gitmodules`, in any folder, counts as a change, though its name starts with a dot. Git reads
    these three, and an untracked `.gitignore` can hide a new file that Go builds. This narrows G8.
- **K11, `release.log`'s field (S05):** the release's line ends ` last-look=<n>` after its final
  period, `<n>` the Windows file time, in decimal, read by the precise clock right after the process
  list of the last walk that read one was taken, its first look. A release whose walks read none has
  no field. The `stop asked` line is unchanged. R15 SKIPs only a client made strictly after it, so
  the error stays toward FAIL. The line's readers at 9b041e3, to be read first: R1 to R15 through
  `Get-CeLineProblems`, M15, `test-release-stop.ps1`, and the tests of `agentspace-driver-ec2`
  (`release.rs`, `release_clients.rs`, `release_desktop_proxy.rs`, `release_tests.rs`, `stop.rs`,
  `walk.rs`) and `agentspace-connections` (`release_text.rs`). v1.4-T04's `t04s01-*-gate` run folders,
  #0423's evidence, are no longer on the laptop (the keeper's read, the same time); why is not known.
  Other `t04s01-*` folders are, and #0423's text holds the times the story needs.
  - **Added 2026-12-15, in T01 (S05, #286):** a SKIP alone would hide a release that never walked a
    second time, since its last look is then before the late client too. So R15 FAILs, and never
    SKIPs, when `last-look` is at or before the first client's exit. Plant `ll2`, which takes the
    second walk out, MUST FAIL R15 in every run; it did in 10 of 10 on the laptop.
- **K12, `start.log` (T02-S01):** `%USERPROFILE%\.agentspace\start.log`, with `guard.log`'s form,
  sharing, retries and place: it moves with `USERPROFILE` and not with `AGENTSPACE_STATE_DIR`. One
  line right before each `start-instances`, so a program killed during the call still leaves it:
  `<time> host=<host name> start asked program=<agentspace-operator or agentspace-ssh-proxy>
  alias=<host, lease or -> nested=<yes or no> above=<image names>`. The names run from the parent up,
  split by `<`, which no file name holds, at most 12, or `-` for none read; each parent is taken only
  when it was made before its child. No command line, path, lease ID or alias is written. A stable
  alias's ProxyCommand is given its lease's alias, so it reads `lease`. **A start CloudFormation
  makes**, a new stack's or a resize's, is no `start-instances` and gets no line; `provision.log`
  holds it, and the docs say so.
  - **Ruled as it was built** (2026-12-16; PR #294), changing the words above:
    - **A parent that is running, and whose creation time this user may not read, ends the names with
      a `?`.** A start by WMI or Task Scheduler, whose parent is a service's process, most often reads
      so. `-` stays for no parent read at all.
    - **The line is written once the start gate has allowed the start**, in one wrapper that every
      program's gate goes through, so a refused start leaves none and a `stopping` host leaves one,
      after its wait.
    - **A line that cannot be written is dropped in silence** after `guard.log`'s retries, and the start
      goes on.
    - **Its writers are** the ProxyCommand, and the operator's `up`, `sync`, `deploy` in its `sync` step,
      `bootstrap` and `provision`, a quick start included.
- **K13, `AGENTSPACE_READY_INSTANCE` (T02-S02):** the instance the operator's own start and wait found
  ready in this command, given to every program it starts from then on and never before. A nested
  `up` reads it only when `AGENTSPACE_NESTED` is set, and for that instance alone, in state
  `running`, makes no launch-time read and no wait. `AGENTSPACE_NO_START` and the state read stand.
  - **Ruled as it was built** (2026-12-16; PR #293), changing the words above:
    - **What a connection then costs:** one `ec2 describe-instances` with the host's `provision.lock`
      free, two inside a full run, which holds it (step 1a, D138 O1), and no `ssm` call in either.
    - **It is not given from then on without a break.** `sync` forgets the instance as soon as the
      install's ssh has returned, whatever its exit code, since an install can start this boot's patch
      run, which may reboot the host. It notes it again once its patch wait has ended, `patched` or
      `failed`. So the read-back of the install's warnings waits as before.
    - **It is forgotten too** before each start and wait, as each host's part of `sync -All` begins, and
      before a stop.
    - **An inherited value is removed from every program started while none is noted.**
    - **The note is the calling thread's alone.** A program another thread starts is given none, and
      waits as before.
    - **The ProxyCommand reads it and MUST NOT note one.**

**Who owns which document**, the later merge rebasing: S01, operator.md's ProxyCommand and "Starting a
host and waiting for it", and README.md's and using-agentspace.md's words on what a connection starts;
S02, lease-api.md, state.md's "What a recorded touch adds" and the same two files' words on
`lease touch`; S03, keeper.md; S04, operator.md's quick start; S05, driver.md and state.md's release
log; T02-S01, state.md's new log; T02-S02, operator.md's environment table. Each story adds its own
rows to conformance.md.

**The installs and live checks are the keeper's**, one install after each turn, the keeper program
restarted after T01's on Terry's typed word:
- After T01: a last release, after which the host still reads `stopped` 10 minutes later; and a
  `lease touch` that moves the host's proof file.
- After T02: the next start's line in `start.log`.
- **G7's two timings cost no extra run:** an install changes the operator's hash, so the first lease
  on a stopped host after it makes a full run (D162 Q3). The first after T01's install is the
  timing before G7, and the first after T02's is the one after.

### D173. The card found in v1.08-T01 is folded into v1.08

**Decided 2026-12-15 by the architect, at v1.08-T01's close, under AGENTS.md, "The board" (a card
found during a turn is folded into the release epic it fits when that turn closes).** RFC 2119
keywords; the capitals are load-bearing.

- **#0475** (a late second client hides R15's other two checks behind SKIPPED) **is folded into
  v1.08's epic, #0453, whole, and archived.** It is about the same case R15 that #0472 changed, so it
  fits no later release better.
- **It is not laid out.** It is a small story of one conformance case and its plants, with a Windows
  check, and shares no product file with T02's two. The architect SHOULD ask Terry, when T02 is next,
  whether it joins T02. Until it is laid out and merged, or moved, it keeps #0453 open.

### D174. The card found after v1.08-T01's close is folded into v1.08

**Decided 2026-12-16 by the architect, under AGENTS.md, "The board".** RFC 2119 keywords; the
capitals are load-bearing.

- **#0476** (a last release whose stop fails tells no one) **is folded into v1.08's epic, #0453,
  whole, and archived.** `release.log`'s `stop asked` is written once the stop has begun (D158 U6), so
  a failed stop and a good one read the same. v1.08 is the release that makes a host's starts and
  stops traceable.
- **It changes none of D153 F3 or D158 U2:** a release MUST still succeed whatever its stop does, and
  MUST NOT wait for it. What the stop records, and what the release says, are its story's to rule on.
- **It is not laid out.** The architect SHOULD ask Terry, when T02 is next, whether it joins T02 with
  #0475. Until it is laid out and merged, or moved, it keeps #0453 open.

### D175. #0475 and #0476 join v1.08-T02 as two stories, and T02's cap is 6 hours

**Decided 2026-12-16 on Terry's word** ("Add wherever you recommend", typed to the architect in answer
to whether the two join T02; the architect's recommendation was yes). RFC 2119 keywords; the capitals
are load-bearing. T02 still starts only when he says so.

| Story | Card | Ruling | Carries | Turn | Estimate |
|---|---|---|---|---|---|
| E1.08-T02-S03 | #0477 | K15 | #0475 | T02 | 1.5 h |
| E1.08-T02-S04 | #0478 | K14 | #0476 | T02 | 2 h |

- **T02 is now four stories at once, a dev lead each** (D166; D172 L1's reason), on agentspace's
  `linux/arm64` host. Its plan counts 6 agents at once, and 9 with four dev leads, which `m` holds.
  **This replaces D172 L2's two stories.**
- **T02's cap is 6 hours, not 4, and the release's 14, not 12.** Four stories' code fits 4 hours; their
  Windows time does not. T01's five stories had a cap of 5 hours and took 5 hours 44 minutes, its
  operator lane alone 1 hour 45 minutes.
- **The turn's Windows runner starts with the turn** (D172 L4). The whole operator lane is run once, at
  the head of the last of S01, S02 and S04 to merge; every other check names its own files. S03 touches
  no product code, so it SHOULD be the runner's first.
- **K14, what the last release's stop records (S04).** Every run of `down -Unleased` past its usage
  checks adds one line to `release.log` as it ends, `<time> host=<host name> <text>`, in `guard.log`'s
  form, since the command knows its host and no lease: `stop accepted`, `stop not made reason=<why>` or
  `stop failed reason=<message>`, the message on one line without its `agentspace: ` prefix.
  - **It says `accepted` and not `stopped`**, because the command returns once EC2 takes the request.
  - **A `stop asked` with no `host=` line after it** means the stop did not finish.
  - **A release says nothing more on standard error.** It cannot know how its stop ends without waiting,
    which D153 F3 forbids, and cannot know that the AWS sign-in has expired without a call to AWS under
    the lease state lock. No exit code and no output of either command changes.
  - **A line that cannot be written is ignored**, and a missing state folder is not made for one.
  - **It uses the EC2 driver's own writer of that log**, not the one S01 makes for `start.log`, so
    neither story waits for the other.
  - **Ruled as it was built** (2026-12-16; PR #292), changing the words above:
    - **The `host=` line can land just before its `stop asked`**: a held `provision.lock`, a missing
      lease state file, a host with no record and an unreadable host registry end the command before
      it waits for the lease state lock, which the release still holds. So a `stop asked` with no
      `host=` line for that host **near it** is the one that did not finish.
    - **A host with no record and a host registry that cannot be read write a line too**: the command
      finds its own record, after the point where its end is logged.
    - **A run with no `USERPROFILE` or no `SystemRoot` writes none**, since it fails before it knows its
      state folder.
    - **`stop not made reason=` takes the words of the line on standard error**, and `stop failed
      reason=` is the message as `provision.log`'s `quick failed` writes one.
    - **The log now has two writers at one moment**, a release under the lease state lock and a stop
      under none. Each line is one append write, and a test of two writers holds it.
- **K15, what R15 judges (S03).** The first client's end and the supervisor's life are one result,
  judged in every run. A late second client SKIPs only its own end and the count's 2. A run that
  recorded no second client FAILs the count. D172 K11 stands whole.
  - **What was hidden was the supervisor alone** (2026-12-16; PR #291, merged as 6155a54). Before the
    change, a first client left running already FAILed R15, however late the second client was. A
    supervisor that had died did not. On Windows, with the second client forced late on a build that
    ends the supervisor too (sc3), 51e9ec0's R15 ran with no FAIL and the new one FAILs.
- **Until S04 is installed, after a project's last release the keeper MUST read the host's status**, and
  bring an expired sign-in to Terry, since `release.log` does not say how the stop ended.

### D176. The card found in v1.08-T02 is folded into v1.09, and v1.08's nine stories are merged

**Decided 2026-12-16 by the architect, at v1.08-T02's close, under AGENTS.md, "The board" (a card
found during a turn is folded into the release epic it fits when that turn closes).** RFC 2119
keywords; the capitals are load-bearing.

- **#0479** (the operator's no-dialog test is slower than its 10-second bound) **is folded into v1.09's
  epic, #0334, whole with its comments, and archived.** That epic already carries the tests that fail
  under load (#0381, #0384, #0385). It is not laid out.
- **It changes no program of agentspace's**, and `main` had it before v1.08 changed anything: 3 of 10
  runs of 51e9ec0's code took more than 10 seconds (docs/runs/v1.08-t02.md). So it does not keep
  v1.08's epic open.
- **D141 A1 rules its fix:** a run that failed means the case is made to tell slow process creation from
  a dialog. A bound far above the slowest start measured, 16.66 seconds, with the dialog plant shown to
  fail the case, meets it.
- **Until it is fixed, a Windows run whose only failure is that test, at its bound, is reported and
  MUST NOT hold a merge.** Any other failure does.

### D177. v1.09's design: what the sampler counts, and the tests it stands on

**Designed 2026-12-17 by the architect, on Terry's word to lay out v1.09 (#0334)** ("lay out 1.09",
8:18am Eastern, and the starting prompt that followed it: "you may now design it and create its
stories"). RFC 2119 keywords; the capitals are load-bearing. The eight cards are folded in #0334. Each
claim was read against the code at b54d66c; what was run says so. A dev lead's premise check MAY still
change a ruling, through the architect.

**What the reading found**
- **Every card's claim holds**, with two corrections:
  - **What the sampler credits to no session has never biased a lease.** D131's F1 is fitted on the host
    line alone, the whole host's CPU and used memory
    ([runs/v1.0-host-sizing.md](runs/v1.0-host-sizing.md), "The fit F1"), and the host line counts every
    process whoever started it. So #0298, #0300 and #0299 change what a session or an agent is said to
    cost, and only #0304's swap is missing from what sizes a lease.
  - **A longer bound alone does not fix #0479's second file.** In the operator's `error_mode.rs`, three
    cases share a 5-second bound. In one, `up`'s push, a build with no guard ends by itself after 10.63
    seconds with the same lines and exit code, which is less than the slowest sound start measured, 16.66
    seconds. No bound on the whole run tells those two apart.
- **Claude Code names each session's transcript itself.** It writes
  `~/.claude/sessions/<PID>.json` with the process's PID, its start time in ticks (`procStart`) and its
  `sessionId`, which is the transcript's file name. Read on agentspace's host on 2026-12-17 with Claude
  Code 2.1.347: the live session's three values matched `/proc` and its transcript. It is undocumented,
  as `CLAUDE_PID` is. A file there outlives its process, so the PID alone proves nothing.
- **A cgroup for each session needs no change to the app.** Every session on this host runs in one login
  session's scope, and root can move a running process into a scope of its own (shown the same day on a
  throwaway process). So #0299 can be built; whether it is worth building is Q31.
- **The three sampler-test cards were run, at b54d66c on agentspace's host, 2026-12-17.** A second run of
  `box/tests` in one extraction failed on `box/system/__pycache__` after the first passed all 656 (#0385).
  Beside eight busy loops on 4 vCPUs, `test_agentspace_sample.py` failed the two cases #0381 and #0384 name
  and no other of its 63, in each of two runs: at most 2.61 CPU seconds where 3.5 were wanted, and 4.85
  where 5.0 were.
- **`scripts/watch-sampler.ps1` reads `agentspace-sample status` alone**, never a session line, so no
  ruling here changes it.

**The rulings**
- **M1, an ended session's work is counted until its processes end** (#0298).
  - A session has ended when it is not among a sample's sessions: its process is gone, is a zombie, or no
    longer matches. While at least one live process is still attributed to it, it keeps its line, with one
    added member, `"ended": true`. A live session's line has no such member.
  - On an ended line, `session` and `cwd` are as last read, `self.cpu_s` is its last value, and
    `self.pss_kib` and `self.rss_kib` are 0. `tools` means what it means today. The session's own CPU MUST
    NOT enter `tools.cpu_s`, and `tools.cpu_s` MUST NOT fall at the session's end or after it.
  - It gets no line once none of its processes is alive, and what is kept for it is then dropped.
  - A session found again under the same PID and start time is the same session: its line loses `ended`.
- **M2, work found only after the end is claimed by today's tiers** (#0298). Descendants of a held
  process, and tier C's lineage, work as they do for a live session. For tier D, a `CLAUDE_PID` that no
  live process has names the ended session whose PID it was, for a process that started no earlier than
  that session did. At the first sample that finds a session ended, the tiers MUST run before it is
  dropped for holding nothing, so an orphan first seen at that sample is counted.
- **M3, two edges of M1.**
  - **A process that never ends is counted until the sampler does.** It is a real load, and a record is at
    most 12 hours long.
  - **A `claude` process held by an ended session becomes a session of its own**, with its live
    descendants, as today. What they had used by their last sample stays in the ended session's sum.
  - **Added on dev lead 1's premise check (architect, 2026-12-17, for E1.09-T01-S01):**
    - A session whose process is alive and still matches, but is now found under another live session's
      work, has not ended. Its state is dropped as today, the other session claims it, and it gets no ended
      line.
    - When a process the ended session holds reaps such a `claude`, what that `claude` used as a session of
      its own MUST NOT enter the ended session's `tools.cpu_s`. Where the split cannot be known, the sum is
      left short, and it never falls.
    - The session's own `cutime` and `cstime` stay in `tools.cpu_s` after its end, as before it; only its
      `utime` and `stime` stay out. A held process that is a zombie does not keep the line.
  - **Changed on E1.09-T01-S01's build and review (architect, 2026-12-17):**
    - What such a `claude` used after its last sample, at most one interval's, MAY stay in the ended
      session's sum when a process that session holds reaps it. No line of the nested session holds it, so
      nothing is counted twice. The review asked for it to be kept out; that would also leave out other work
      of the reaper's that no sample saw.
    - **A process that ends passes what it still owed the sum to its nearest live counted ancestor.** On
      `main` that debt was lost with the process, and its child was counted twice. A debt too old for the
      process itself to have matched MUST NOT be passed on, since the sum would then lose work.
    - **CPU can still be counted twice in four rare cases, all upward, and this is accepted.** Played over
      20,000 random process trees, `main`'s sampler with the debt's fix alone does so in 8 and the story's in
      24, since an ended session's work is now counted. [footprint.md](footprint.md) names the four.
    - A session that stopped matching, held nothing alive and matches again was forgotten in between, so its
      departed sum starts again at 0.
- **M4, the host line carries swap** (#0304): `swap_total_kib` and `swap_used_kib`, `SwapTotal` and
  `SwapTotal` less `SwapFree` from the same read of `/proc/meminfo` as the memory. A host with no swap
  writes 0 and 0. Both members are left out when either line is missing. A fourth test seam,
  `AGENTSPACE_SAMPLE_TEST_MEMINFO`, names a file read in place of `/proc/meminfo`, and the start line names
  it as it does the other three.
- **M5, the record carries each session's transcript** (#0300): a session line gains `transcript_id`, the
  `sessionId` of `~/.claude/sessions/<PID>.json`, only when that file's `pid` and `procStart` are the
  session's own PID and start time and the value is a UUID. The sampler reads that one file, at most 64 KiB,
  keeps nothing else of it, and never opens another file of that folder. Any failure leaves the member out.
  An ended line carries the last one read.
- **M6, the sampler names itself `agentspace-sample 3`.** Every line of a record from 1 or 2 keeps its
  meaning, and every reader MUST read all three.
- **M7, `agentspace-footprint`** (#0298, #0304):
  - Self figures, `samples`, the times seen and `sessions_peak` come from live lines alone. Tools figures,
    the session's and the concurrency table's, come from every line.
  - `host` gains `swap_used_gib`, with a peak, p95 and p50, and `swap_total_gib`. Each session gains
    `ended_samples`. A record with no swap in it gives `null`, `-` in the Markdown, and one note that says
    so. The JSON has one shape for every record.
  - One note names each session whose work went on after it ended, and until when.
  - **What the build settled (architect, 2026-12-17, for E1.09-T02-S01, on dev lead 1's premise check):**
    - A line is ended only when `ended` is exactly `true`. A self interval needs two live lines in a row; a
      tools interval takes any two lines in a row.
    - A session with ended lines alone in the window keeps its row: its tools figures, `samples` 0, and
      `null` for its self figures and the times seen.
    - `swap_total_gib` is the largest total seen. **A host with no swap file, whose total is 0, reads 0 and gets no
      note; `null` and the note are for a record whose lines carry no swap.** When some lines lack it, the
      figures come from the rest and a note counts those left out.
    - "Until when" is the time of the session's last ended line, worded as last seen then, since the work
      MAY go on past the record.
- **M8, `agentspace-agents`** (#0300, #0298):
  - **A session joins the transcript its lines name**, by file name, before anything is guessed; when its
    lines name more than one, the one most of them name, and a note says so. A session whose lines name
    none, or one that is not in the folder, is joined as today, and a note names it.
  - The join's window, the per-agent figures, the main-agent-alone figures and the host's `sessions_peak`
    come from live lines alone: after a session ends, no agent of it is working. A note counts the ended
    lines left out.
  - **What the build settled (architect, 2026-12-17, for E1.09-T02-S02, on dev lead 2's premise check):**
    - Self figures, the times seen and the votes for a transcript come from live lines too. On an equal count,
      the one named latest wins. A session with no live line in the window has no row.
    - **When the transcript most lines name is not in the folder and another one they name is, the session joins
      that one**, the most named of those in the folder, and a note names the missing one. A name is better
      evidence than a guess.
    - **A guess MUST NOT take a transcript that another session joined by name, when the two sessions' live
      lines overlap in time**, since its subagents would be counted twice at one moment. With nothing else
      to take, the session is left with none, and a note says so. Where the two do not overlap, the guess MAY
      take it: a session resumed under a new process names the transcript its first process wrote. Records
      of sampler 1 and 2 name none, so nothing of theirs changes.
    - **"Joined by name" in that rule is replaced by "names on any live line"** (architect, 2026-12-17, on
      the story's review). After a `/clear` a session names two transcripts and joins one, and the rule as
      first written let a guess take the other, with all of its subagents. The reviewer showed it, where
      6131d4a had chosen better. The overlap test and "joined to none, with a note" stay as they are.
    - Two sessions that name one transcript at the same moment both keep it, and a note names them. It
      happened in v1.09-T01, where a second process continued a dev lead's conversation.
    - **A session still joins one transcript.** After a `/clear`, the subagents of the other one are not
      counted, as in 6131d4a, and the note that names them says so.
- **M9, a sampler test asks how much CPU a process says it used, never how much time has passed** (#0381,
  #0384). Both cases expect a number of CPU seconds by a wall-clock moment, which a loaded host does not
  give. The burning process MUST write its own `process_time` as it goes and burn until it is told to stop,
  and the case MUST wait for a sample taken after a stated amount, with a time limit that only catches a
  hang. Every case of `test_agentspace_sample.py` MUST hold under load, not these two alone.
- **M10, the in-process load writes no bytecode** (#0385), and a case fails when loading the sampler adds
  anything beside it.
- **M11, the operator's no-dialog cases tell a slow start from a dialog** (#0479).
  - Where the unguarded build waits for a person and so never ends, in `seam_and_hygiene.rs`'s case and
    `error_mode.rs`'s bootstrap case, the bound is 120 seconds, 7 times the slowest start measured. So is
    the bound of the case that reads the operator's own error mode, which judges no dialog by time.
  - `up`'s push case times from the push's first line on standard error to the exit, and keeps its 5
    seconds: that leaves out every program's start before it, and an unguarded build still takes 10.
  - **M11's `up` rule is replaced (architect, 2026-12-17, for E1.09-T01-S03, on dev lead 3's premise
    check).** The finding above took its cause from a comment in `error_mode.rs`, and the code does not bear
    it out: the case needs the push's "Could not send" line, which the push writes there only when the
    ssh's start itself fails, and its 10-second wait on the ssh's output is reached only after a start that
    worked. So nothing in the code ends that dialog, and why the 10.63-second run ended is not known. `up`'s
    case gets the same 120 seconds as the others, on one condition: with the guard taken out and nobody
    touching the dialog, it MUST still be waiting at 120 seconds. If it ends by itself, the rule above comes
    back.
  - **Two plants, not one:** taking the error mode's call out of `main` fails `up`'s case and the error-mode
    case alone, since the other two starts are also guarded by `agentspace-run`'s `NoErrorBoxes`. The second
    plant takes both out, and MUST fail all four.
- **M12, F1 is not fitted again in v1.09.** One measured turn cannot refit a line drawn on 18, and the
  figures it was fitted on were never wrong. The run record of a measured turn gives F1's headroom, with
  the swap peak added to the memory peak. A turn under D131's 1.10, or any swap used at all, is carded for
  a refit.

### D178. v1.09's layout: five stories in two turns, and #0299 left to Q31

**Laid out on Terry's word** (2026-12-17, D177's). RFC 2119 keywords; the capitals are load-bearing.
Each turn starts only when Terry says so, and the `v1.09` milestone waits on his approval putting #0334 In
Progress.

| Story | Card | Rulings | Carries | Turn | Estimate |
|---|---|---|---|---|---|
| E1.09-T01-S01 | #0480 | M1 to M6 | #0298, #0304's and #0300's sampler side | T01 | 2.75 h |
| E1.09-T01-S02 | #0481 | M9, M10 | #0381, #0384, #0385 | T01 | 2.5 h |
| E1.09-T01-S03 | #0482 | M11 | #0479 | T01 | 2 h |
| E1.09-T02-S01 | #0483 | M7 | #0304 and #0298, `agentspace-footprint` | T02 | 1.75 h |
| E1.09-T02-S02 | #0484 | M8 | #0300 and #0298, `agentspace-agents` | T02 | 2 h |

- **L1, T01, cap 5 hours, on agentspace's `linux/arm64` host under an `m` plan lease** (D134, D139 E1):
  its three stories at once, a dev lead each. The plan counts 5 agents at once with one dev lead, and 7
  with three, which `m` holds.
- **L2, T02, cap 4 hours, on the same host**, its two stories at once, a dev lead each, **once every T01
  pull request is merged, installed on the laptop and on the host.** It waits for two things T01 makes:
  each story's done-when reads a real record of the new sampler, and the turn is the one the epic's
  done-when wants measured (L4). Its plan counts 3 agents at once, and 4 with two dev leads.
- **L3, the release's cap is 9 hours**, the sum of its turns. Its plan is
  [plans/v1.09.json](plans/v1.09.json).
- **L4, T02 is the measured turn.** The architect starts `agentspace-sample` before T02's dev leads and
  stops it once T02's last pull request is merged, with the liveness watch AGENTS.md asks for. It then runs
  both merged readers over the record, and the turn's run record holds the figures, F1's headroom, the swap
  peak, and the share of the host's CPU that no session accounts for. It is a light turn, of Python and
  small Rust builds, so it shows that the instrument reads a real turn right and says nothing new about a
  heavy build.
- **L5, one file, two stories:** S01 and S02 both change `box/tests/test_agentspace_sample.py`. S02
  merges first, and S01 rebases onto it and follows M9 in its own new cases.
- **L6, the Windows checks** (D139 E4), one runner a turn, started with the turn. S03 needs most of T01's:
  its cases alone, five whole runs of the operator crate's tests, and the plant in each case. S01 and T02's
  two change files the operator embeds, so each gets the tests of `agentspace-platforms` and
  `agentspace-sync` at its head. S02 changes only `box/tests`, which no crate embeds, and needs none.
- **L7, the installs are the keeper's:** one after T01 and one after T02, each then sent to agentspace's
  host with `sync`. **Before T02 starts the host MUST answer `agentspace-sample 3`.**
- **#0299 is in neither turn.** ~~It is Q31, and D177's findings are what it is asked on.~~ **Terry dropped
  it** (8:48am Eastern, 2026-12-17: "drop it"), on D177's findings, which closes Q31. So #0334's done-when
  no longer counts it. L4's measured turn still gives the share of CPU that no session accounts for; a
  share worth finding is a new card.

### D179. The card found in v1.09-T01 is folded into v1.09

**Decided 2026-12-17 by the architect, at v1.09-T01's close, under AGENTS.md, "The board" (a card found
during a turn is folded into the release epic it fits when that turn closes).** RFC 2119 keywords; the
capitals are load-bearing.

- **#0485** (`agentspace-sample start` says the sampler did not start when it started and then failed at
  once) **is folded into v1.09's epic, #0334, whole, and archived.** It is the sampler's, as the epic is.
- ~~**It is not laid out, so it keeps #0334 open** until Terry lays it out or moves it.~~ **Laid out as T03
  by D180, the same day.** The architect
  recommends it as a third story of T02: it is small, and it changes `box/system/agentspace-sample` and
  its tests, which neither of T02's two stories does.
- **It does not hold T02's measurement** (D178 L4). It needs a sampler that fails within moments of its
  start line, and the architect watches the sampler from its start.

### D180. v1.09-T03 is one story: what `agentspace-sample start` says of a sampler that ended at once

**Decided 2026-12-17 by the architect.** Asked whether to lay #0485 out as a third turn of v1.09 or move it
to v1.10, Terry typed to the keeper: "Release T02's plan lease and archive its Windows runner. Keep
architect lease as we're going to work T03 next". RFC 2119 keywords; the capitals are load-bearing.

**What the check at 282fff8 found**, with `start` held in process until its sampler had exited:

| The sampler, after its start line | `start` today | Right |
|---|---|---|
| Fails its next write (exit 5) | "could not write the record ..., so it did not start", exit 1 | It started and ended |
| Finds the disk under the floor (exit 0) | "Started sampler PID ...", "Runs until ...", **exit 0** | It started and ended, exit 1 |
| Is killed (SIGKILL) | "Started sampler PID ...", "Runs until ...", **exit 0** | It started and ended, exit 1 |

- **#0485 is right on the failed write and wrong on the disk floor.** It says that the floor is also reported as
  a sampler that did not start. It is reported as a sampler that runs, which is the worse fault: a person
  believes a turn is being measured when it is not.
- **An unexpected error after the start line is the fourth,** by reading: exit 1 gives "before it wrote its start
  line".

**The rulings:**
- **N1:** `start` MUST NOT say that the sampler did not start once the record holds its own sampler's start line.
  It MUST NOT say "Started", nor exit 0, when its own sampler has already ended early by the time it looks. It
  says on stderr that the sampler started and ended, why, and which record it left, and exits 1.
- **N2, the sampler says which side of its start line it failed on.** It MUST exit with a code of its own, 7, for
  a failed write, the floor or an unexpected error after its start line. Codes 5 and 6 then mean only that it
  did not start. `start` MUST NOT infer this from the record, which can be another start's (R3). Only `start`
  reads these codes, since the sampler is detached.
- **N3, a killed sampler has no code of its own.** `start` takes it as started and ended when the marker names
  its child, and as today otherwise.
- **N4, why:** from the record's end line when there is one, else from the journal or the `.error` file, named as
  `stop` names them.
- **N5, a run that ended as asked is no failure:** the end reasons `deadline`, `stop-file` and `signal` keep
  today's lines and exit 0.
- **N6, no wait is added.** `start` returns as soon as it sees its start line and a live sampler. A sampler that
  fails later is the watch's to find (AGENTS.md, "Watching a measurement").
- **N7, the tests hold `start` with no new seam in the product:** they run it in process with a `Popen` that
  returns once the sampler has exited, or an equal way. The plants are today's code for each of the four.
- **N8, the record does not change,** so the sampler stays `agentspace-sample 3`.
- **What the dev lead's premise check at b2f6dbe settled** (2026-12-17). Every premise above held, the
  unexpected error now run and not only read.
  - **One more fault, fixed here too:** `start` reads the record and then polls the sampler. A sampler that
    writes its start line and exits between the two is judged on the stale read: a sound 1-second run was
    told it had exited "before it wrote its start line", with its whole record on disk. A pass that has an exit
    code MUST judge the record and the marker as read after that code.
  - **N3, when the killed sampler's record has an end line, that line decides:** an early reason is
    reported as in N1, and the three of N5 keep today's lines.
  - **N4, changed for a kill:** it leaves nothing in the journal and no `.error` file, so `start` names the
    signal from the exit status and points nowhere. It MUST NOT guess who sent it.
- **N1 has one exception, accepted on the review's finding** (2026-12-17). A sampler killed after it has
  removed its marker and before it has exited is still reported as one that exited "before it wrote its
  start line", with exit 1. Without the marker `start` cannot tell that record from another start's (R3,
  N3). The review hit it in 27 of 216 kills aimed at the 30 ms after the end line, and nowhere else in 3,024
  judged starts.

**The layout:**
- **E1.09-T03-S01 (#0486) carries #0485,** 1.5 hours, on agentspace's EC2 host with one dev lead. It owns
  `box/system/agentspace-sample`, `box/tests/test_agentspace_sample.py`, and the words on `start` in README.md
  and docs/footprint.md.
- **T03's cap is 3 hours, and the release's goes from 9 to 12.** It starts only when Terry says so. Its plan is
  in [plans/v1.09.json](plans/v1.09.json) and counts 2 agents at once, which the host holds as it stands.
- **One Windows runner** (D139 E4), with the tests of `agentspace-platforms` and `agentspace-sync` at the final
  head, since the operator embeds the sampler.
- **Its install is the keeper's**, as D178 L7 says: the laptop, then `sync` to agentspace's host.
- **With it merged nothing folded in #0334 is left**, so the epic can go to Ready For Review.

### D181. v1.10's design: the CA's trust on a host, revocation moved to v1.13, and a GitHub token per project

**Designed 2026-12-17 by the architect, on Terry's word to lay out v1.10 (#0335)** ("This is my word to
lay out v1.10 (#0335): you may now design it and create its stories"), each card's design brought to him
one question at a time: **#0032** approved at 4:57pm Eastern ("whatever you recommend", the throwaway host
included), **#0010** moved to v1.13 at 5:26pm ("Move to v1.13"), and **#0009** approved at 5:28pm
("Approve #0009"). RFC 2119 keywords; the capitals are load-bearing. Each claim was read against the code
at 10d804e, and what was run says so; nothing of a host's own was changed. A dev lead's premise check MAY
still change a ruling, through the architect.

**What the reading and the runs found**
- **#0032's sshd claims were run, not only read**, against a throwaway sshd on this host's loopback, with
  throwaway keys and its own config, at OpenSSH 10.2p1:
  - **A second key line in the CA file is a second trusted CA**: a certificate of the second CA logged in.
  - **A CA file with CRLF line endings is accepted**, and **a CA file that is no key at all passes `sshd -t`**
    and simply trusts nothing, so `install.sh`'s `[ ! -s ... ]` is the only check today.
  - **`AllowUsers ubuntu` keeps both a certificate and a plain key working**, and `AllowUsers` naming another
    user refuses both: a wrong value locks out every login, Terry's own key included.
  - **A `RevokedKeys` file that is missing, or that is not a KRL, refuses every public key**, certificates and
    plain keys alike; an empty KRL refuses nothing; a KRL of `id: <key id>`, made with the CA's *public* key
    (`ssh-keygen -k -s <ca.pub>`), refuses that key ID's certificates and no other.
- **`ubuntu`'s one `authorized_keys` key is Terry's laptop's own** (`SshPublicKey`, from
  `%USERPROFILE%\.ssh\id_ed25519.pub`, installed by the first boot; operator.md, The stack). It is D17's way
  back in after a CA replacement.
- **EC2 Instance Connect** is the package `ec2-instance-connect`, which nothing installed on this host depends
  on. Its drop-in is `/lib/systemd/system/ssh.service.d/ec2-instance-connect.conf`, and its `postrm` restarts
  `ssh.service` on purge. `ssh.service` has `KillMode=process`, so open sessions survive the restart.
- **A Session Manager shell and Run Command reach a host without sshd**, as root: the guard sends every
  running host its horizon that way every 5 minutes (operator.md, guard, step 7). That is the way back in when
  sshd refuses everyone.
- **#0009's premise is mostly gone.** Claude Code's docs say the desktop app signs each SSH session in
  itself, and a host needs its own sign-in only for a script or hook that runs `claude` there
  (code.claude.com, "SSH sessions in Claude Desktop"); on this host the hand sign-in's credentials file was
  last refreshed at 9:31am, by the stray `claude -c` of v1.09-T01, while every desktop session worked all day.
  **Codex has never been signed in on this host**, and nothing of agentspace's uses it. **gh is the one sign-in
  that matters**: its token here has the scopes `repo`, `workflow`, `gist` and `read:org`, and so reaches
  every repository Terry can, 55 of them, 25 private.

**#0032: the CA's trust on a host (rulings H1 to H9)**
- **H1, the CA file is one key line.** `sync` MUST send the public key derived from the CA's private key,
  `<type> <base64>` and one LF, with no comment, never the laptop's `agentspace_ca.pub` as it is. So a
  second line, a comment that names the laptop and a CRLF never reach a host. The CA check of `ca` and `sync`
  (`check_pair`) MUST refuse a public key file that holds more than one key line, with a message of its own.
- **H2, the install checks it.** `install.sh` and `install.ps1` MUST refuse an `agentspace_ca.pub` that is not
  exactly one line holding one `ssh-ed25519` key that `ssh-keygen -l` reads, before anything is installed, as
  the empty file is refused today.
- **H3, only `ubuntu` logs in on Linux:** `AllowUsers ubuntu`, in `51-agentspace-logins.conf`, never in
  `50-agentspace-ca.conf`, which the template's first boot carries byte for byte and whose change would change
  every stack's user data. A Windows host already has `AllowUsers agent`. No principals file is added: `AllowUsers`
  covers a plain key as well.
- **H4, EC2 Instance Connect is removed from every Linux host**: `install.sh` purges `ec2-instance-connect`
  when it is installed, after the sshd step has passed, and says so in an `Installed:` line. A purge that fails
  is a warning, as the CloudWatch agent's is, and the next `sync` tries again.
- **H5, the install checks the sshd that runs, not only its files.** After its reload it MUST fail when
  `ssh.service`'s `ExecStart` carries anything beside `-D $SSHD_OPTS`, and it MUST read the effective settings
  for a login as `ubuntu` from `127.0.0.1` with `sshd -T -C user=ubuntu,host=localhost,addr=127.0.0.1`, so a
  `Match` block is seen too.
- **H6, `ubuntu`'s own key stays**: it is Terry's, and D17's way back in after a CA replacement.
- **H7, a way back in when sshd refuses everyone.** `install.sh` keeps the agentspace sshd files it replaces in
  `/var/lib/agentspace/sshd-previous/`, and installs `/usr/local/sbin/agentspace-sshd-restore`, which puts them
  back, checks with `sshd -t`, and reloads `ssh.service`. operator.md gives the exact `aws ssm send-command`
  line that runs it as root through Run Command, which needs no sshd. A person runs it; the keeper on the
  laptop.
- **H8, `sync` stages in the login user's home**: `~/.agentspace-system` and `~/.agentspace-localswim` on a
  Linux host, in place of the fixed `/tmp/agentspace-system` and `/tmp/localswim`, so no other user on a host
  can put files where root will run them. A Windows host already stages in `agent`'s profile.
- **H9, shown on a host that can be spared before any real host gets it** (Terry, 4:57pm). Every Linux host
  takes `box/system` at its next full run once the laptop's programs are installed, so the live check comes
  first, from a build of `main` that is not installed: the keeper makes a throwaway `linux/amd64` host of
  `agentspace` (approved for it, D91; about $0.24 an hour at `m`), checks H1 to H5 and H8 on it, breaks its sshd
  on purpose, gets back in with H7, and retires it. Only then are the programs installed on the laptop.

**#0010: revocation moves to v1.13 (rulings R1 to R3)**
- **R1, #0010 is folded into v1.13 (#0338)**, whole, beside the hosted control plane (#0011) and the other
  backends, where a lease can be held by someone without Terry's AWS sign-in and revoking it would matter.
- **R2, why:** release ends a lease's connections and deletes its key (D59); the last release stops the host
  (D153 F3); a host starts only for a live lease (D171 G1); and a released lease's alias is refused (#0229).
  What is left needs a copy of the key and Terry's AWS sign-in, which already gives root on every host through
  Run Command. A revocation list would also be a new way to lock every login out (the runs above).
- **R3, D10 and D24 stand as they are**: no certificate is revoked, and the 24-hour maximum bounds a copy.

**#0009: a GitHub token per project (rulings G1 to G9)**
- **G1, Claude Code and Codex need nothing built.** The sign-in procedures (README, "Signing in on a new host"
  and its Windows twin) drop both, and say that Claude Code needs its own sign-in on a host only for a script
  that runs `claude` there. The bootstrap still installs both, as the profile promises.
- **G2, the token:** one GitHub fine-grained personal access token per project, made by Terry in GitHub's web
  page, for the project's one repository, with Contents, Pull requests, Issues and Workflows read and write,
  Commit statuses read, and Metadata read, expiring after 366 days. Such a token cannot call the Checks API;
  no agentspace project runs GitHub Actions today. It can also read every public repository on GitHub.
- **G3, the project's repository** is a new optional member of `projects.json`'s entry, `repository`,
  `<owner>/<name>`, written by the keeper on Terry's word like any other entry change.
- **G4, kept on the laptop, encrypted:** `%USERPROFILE%\.agentspace\github\<project>.json`, holding the token
  encrypted with DPAPI for Terry's Windows user alone, and the date it was stored, under D17's owner-only
  rules. `agentspace-operator github-token -Project <project>` prints the link that fills in G2's form, reads
  the token from its stdin, never from an argument, refuses one that does not start `github_pat_`, and stores
  it; `-Remove` deletes it. Nothing prints, logs or passes the token as an argument.
- **G5, the token push carries it.** When the project has a token, the push's content gains a third line,
  `GITHUB_TOKEN=<token>`, and the stamp covers it, so a new token is pushed at the next connection. The host
  writes it to `~/.config/agentspace/github.env`, readable by the login user alone; content with no such line
  removes that file, so a removed token leaves the host at the next push. The token push's secrecy rules
  (operator.md, Secrecy) apply to it whole.
- **G6, gh and git on the host use it.** `install.sh` installs a root-owned wrapper, `/usr/local/bin/gh`, which
  sets `GH_TOKEN` from that file when the file exists and neither `GH_TOKEN` nor `GITHUB_TOKEN` is set, then runs
  `/usr/bin/gh`. Git over HTTPS to `github.com` MUST use the same token on a host that has the file, whatever
  the login user's own git configuration holds; how is the story's premise check's.
- **G7, its age is told.** `up` and `sync` warn once a stored token is 351 days old, naming the project and the
  day it runs out, and the warning stops when a new one is stored.
- **G8, each host's hand sign-in ends after its check.** Once a host has its project's token and gh and git
  work there with it, its own gh sign-in is logged out with `gh auth logout`, which revokes that token, by the
  keeper, one host at a time, on Terry's word.
- **G9, Linux hosts first.** A Windows host keeps its hand sign-in; its wrapper is v1.12's (#0337). An
  organization's repository needs the organization to allow fine-grained tokens, which the live check shows on
  `SixbucksSolutions/agentspace` first.

**Rulings during T01** (2026-12-17, by the architect, each recorded at its story's merge; RFC 2119 keywords
as above). Where one differs from H1 to H9 or G1 to G9, it is right.
- **#0489 (H8), merged as 937c9fe:** `scp`'s remote path is home-relative with no `~`, and a remote command
  names `~/`; the old `/tmp` folders on a host are left alone. A test that plants a stand-in for a system
  program MUST plant only paths that do not exist, and MUST keep its guard on (found in the turn: a run with
  the guard loosened started the host's real `sudo` once, as root, to run `true`; nothing changed).
- **#0487 (H1, H2), merged as 8bd7b46:** the key's first two words are read from its first line only, the
  first line ending at any of U+000A to U+000D. `ca` and `sync` refuse a public key file that, trimmed of ASCII
  whitespace at both ends, holds a line break, after check 5 and with a message of their own; state.md's five
  checks stay as they are. `sync` copies `<type> <base64>` and one line feed, written to the command's own
  folder from the file check 4 proved, never the laptop's file. Both install scripts accept exactly
  `ssh-ed25519`, one space, the base64 and one line feed, which `ssh-keygen -l` reads as one key, with
  `AGENTSPACE_INSTALL_ONLY=ca` as the check's seam.
- **#0488 (H3 to H5, H7), merged as 2da0e1b:** the step's order is: install the restore program, write the
  three files, `sshd -t`, keep the files replaced (only when this run changed one, and only after `sshd -t`
  passed), reload, the `sshd -T -C` checks for a login as `ubuntu` from 127.0.0.1, the Instance Connect purge
  (its failure a warning), then `ssh.service`'s ExecStart and the running listener's command line, each `-D`
  alone (Instance Connect's own form only while a warned purge left the package in place). A failed
  `sshd -T -C` check, or an `sshd -T -C` that exits non-zero, runs `agentspace-sshd-restore` before its exit 1
  **only when this run wrote the kept set**; a run that changed no sshd file puts nothing back, so a check
  broken by something else never undoes a CA rotation. A failed ExecStart or listener check restores nothing.
  The restore uses `systemctl reload-or-restart ssh.service`, and its seam is
  `AGENTSPACE_INSTALL_ONLY=sshd` with `AGENTSPACE_SSHD_ROOT`.
- **#0490 (G3, G4), merged as 2d98859:** the reader's failures are a new `StateFailure`, and its Windows DPAPI
  lives in agentspace-state; agentspace-credential exports its owner-only check and the user's SID. The link
  cannot pick the repository, so the command says how. `github-token` takes `-Quiet` like every command, which
  silences its prompt and its confirmations, never a failure. Every operator command refuses, before anything
  else, an argument holding `github_pat_` anywhere, or `ghp_`, `gho_`, `ghu_`, `ghs_` or `ghr_` after a
  character that is not a letter, digit or underscore, so no usage error can echo one. The token folder is never
  followed when it is a link, and stdin is read up to 4096 bytes, its echo off at a console and restored on
  every exit.
- **#0491 (G5 to G7), merged as 210a51b:** the token goes only to a `linux/*` host; a Windows host's push
  reads two lines. The host reads at most three lines, accepts two or three, and refuses a last line with no
  line feed; one blank line ahead of two is dropped, and one ahead of three pushes the token line out of the
  read, which fails safe (no `github.env`, the hash differs, nothing recorded). `github.env` is written
  before `bot.env`, each by a temporary file and a rename, and a failure in either fails the whole push, so
  both stay as they were. A token the laptop cannot read is a warning on every push, naming the project and
  why, and the push then carries none, which removes the host's file. A failed push that carried a token
  adds one line after its warning: "agentspace: <project>'s GitHub token may not have reached the host
  either; gh and git there use whatever copy it had before, if any."; `-Quiet` withholds both, as it does
  every warning. **G6's git half is a root-owned wrapper, `/usr/local/bin/git`**: when
  `~/.config/agentspace/github.env` exists, it empties the login user's credential helpers for
  `https://github.com` and names `gh auth git-credential`, whose wrapper supplies the token, since a hand
  sign-in's helper is absolute and resets the list, so no system helper is ever reached. Neither wrapper is
  checked for its owner: `/usr/local/bin` is root's. **G7's warning is #0491's** (not the table D182 gave),
  shown only in a person's `up` and `sync`, never in caller mode, from 351 days, with "runs out on" the day
  366 days after the token was stored, and "ran out on" from that day. The provisioning run's sign-in line
  names `github-token` and asks for no Claude Code or Codex sign-in (G1).

### D182. v1.10's layout: five stories in one turn on agentspace's EC2 host, then a live check on a throwaway host

**Laid out on Terry's word** (2026-12-17, D181's). RFC 2119 keywords; the capitals are load-bearing. The
turn starts only when Terry says so, and the `v1.10` milestone waits on his approval putting #0335 In
Progress.

| Story | Card | Rulings | Carries | Estimate | Windows check at its final head (D139 E4) |
|---|---|---|---|---|---|
| E1.10-T01-S01 | #0487 | H1, H2 | #0032's CA file | 2 h | `agentspace-ca`, `agentspace-sync` and `agentspace-platforms` tests; `install.ps1`'s tests |
| E1.10-T01-S02 | #0488 | H3, H4, H5, H7 | #0032's sshd points | 2.75 h | `agentspace-platforms` and `agentspace-sync` tests |
| E1.10-T01-S03 | #0489 | H8 | #0032's staging folder | 2 h | `agentspace-platforms` and `agentspace-sync` tests |
| E1.10-T01-S04 | #0490 | G3, G4, G7 | #0009's laptop side | 2.75 h | The operator's and `agentspace-state`'s tests, DPAPI's round trip on Windows |
| E1.10-T01-S05 | #0491 | G1, G5, G6 | #0009's push and host side | 2.75 h | `agentspace-push`, `agentspace-platforms` and `agentspace-sync` tests |

- **L1, one turn, T01, cap 6 hours, on agentspace's `linux/arm64` host under an `m` plan lease** (D134,
  D139 E1): its five stories at once, a dev lead each (`Agentspace Inception v1.10 T01 dev lead <n> (EC2)`,
  one to five by story), and one Windows runner on the laptop. The plan counts 9 agents at once, which `m`
  holds. The release's cap is 6 hours. Its plan is [plans/v1.10.json](plans/v1.10.json).
- **L2, the operator lane runs once**, at the last story's head with every other story's merged or stacked
  under it (handoff-v1.10.md, "Running it"): S01, S03, S04 and S05 each change what the operator lane runs.
  Each story's own Windows tests run at its own final head.
- **L3, shared files, merged in story order where two meet:** `box/system/install.sh` is S01's CA check, S02's
  sshd step and S05's wrapper step; `crates/agentspace-platforms/src/lib.rs` is S03's staging paths and S05's
  push script; docs/operator.md is everyone's, each in its own sections. A story that merges after another
  that shares a file rebases on `main` before its final head.
- **L4, S04 and S05 meet at a pinned reader.** S04 owns `%USERPROFILE%\.agentspace\github\<project>.json`
  and its one reader, in `agentspace-state`:
  `pub fn github_token(home: &Path, project: &str) -> Result<Option<GithubToken>, StateFailure>`, where
  `GithubToken` holds the decrypted token, which never appears in `Debug` or `Display`, and its stored date.
  S05 builds against that signature with a stand-in until S04 merges, then rebases, so **S04 merges before
  S05**.
- **L5, the live check comes before the install, on a throwaway host** (D181 H9), the keeper's, on Terry's
  word to make and retire the host, from a build of `main` with all five merged, never the installed programs:
  1. Make an `agentspace` lease on `linux/amd64` with that build, which provisions a new host.
  2. On it: the CA file one line and LF; `ubuntu` alone logs in (a certificate naming `daemon` refused);
     Instance Connect gone and `ssh.service` started with `-D` alone; `sync`'s staging in the home.
  3. The way back in: set `AllowUsers nobody` through Run Command, see every ssh refused, run
     `agentspace-sshd-restore` through Run Command, and log in again.
  4. GitHub: with a token Terry made for `SixbucksSolutions/agentspace` stored, `gh repo view` of it and a
     `git ls-remote` work, and one of another private repository is refused.
  5. Release the lease and `retire` the host.
- **L6, then the install and each host's cutover:** the keeper installs the programs on the laptop and syncs
  agentspace's own host first, checks it as in L5's steps 2 and 4, and runs G8's logout there on Terry's word.
  Each other project's Linux host takes `box/system` at its next full run, and its token and logout come when
  Terry has made its project's token.
- **L7, carried:** a Windows host's gh wrapper and token (G9) are added to v1.12's epic, #0337, as a note; and
  #0010 moves whole to v1.13's epic, #0338 (R1).
- **L5 and L6 changed, Terry, 2026-12-18** ("Install v1.10 on the host first", then, asked whether to test on a
  throwaway host first or install at once, "Throwaway check, then install"): v1.10 is installed on agentspace's
  host before v1.11's work, after L5's steps 1 to 3 and 5. **L5's step 4, GitHub, moves to after the install**,
  once Terry has made and stored the project's token, and L6's check of step 4 on agentspace's host and G8's
  logout wait with it. With no token stored, a push carries none and each host keeps its hand `gh` sign-in.

**How T01 ran** (2026-12-17; its run record is [docs/runs/v1.10-t01.md](runs/v1.10-t01.md)). Terry said
"Start T01" at 5:40pm Eastern, and the last of its five pull requests merged at 9:42pm, inside the cap.
- **L2 held with one gap:** the operator lane ran once, at #0491's head, holding all five stories, and failed
  21 cases on #0490's change to the operator's help, which four lane files copy. They were fixed on #0491's
  pull request and ran again before its merge. docs/architect.md, rule 21, now has a story that changes the
  operator's help run those four files at its own head.
- **L4 held:** #0490 merged before #0491, which then took `main`'s reader in place of its stand-in.
- **G7's warning is #0491's**, not the table's as L1 gave it (D181, Rulings during T01).
- **One found card,** #0492, a Windows test of the atomic write that fails now and then, folded into v1.11
  (#0336), the next release in order, as #0479 was into v1.09 (D176), and not laid out.
- **Work stopped on Terry's word** that evening, relayed by the keeper: the turn's work in flight was
  finished and nothing new was started. L5 and L6 wait on his word.

## v1.11: hosts anywhere

### D183. v1.11's design: a region a host keeps for life, a zone chosen at creation, a minimal image behind a live gate, and #0014 moved to v1.13

**Designed 2026-12-18 by the architect, on Terry's word to lay out v1.11 (#0336)** ("This is my word to lay
out v1.11 (#0336): design it and create its stories"), each card's design brought to him one question at a
time, each approved as the architect recommended: **#0280** at 10:15am Eastern ("Approve #0280"), **#0315**
at 10:15am ("Approve #0315"), **#0317** at 10:17am ("Approve #0317"), **#0014** moved to v1.13 at 10:17am
("Move to v1.13"), and **#0492** at 10:18am ("Approve #0492"). RFC 2119 keywords; the capitals are
load-bearing. Each claim was read against the code at 249ab77; what AWS holds was read by the keeper,
read-only, at 10:10am, with no ID printed. A dev lead's premise check MAY still change a ruling, through the
architect.

**What the reading found**
- **The region is one compile-time literal**, `agentspace_operator_api::region!()`, `"us-east-2"`, from which
  `REGION` is made; product code reads it in six places in five crates (the operator's help and `retire`,
  `agentspace-run`'s runner, which adds `--region` to every AWS call, the ProxyCommand's tunnel and
  `agentspace-sync`'s deploy). Tests and conformance files hold about 60 more literals.
- **A stack update passes no parameter at all** (`agentspace-sync`'s deploy, pin P6), so every value keeps
  its previous one: a changed subnet in the laptop's files can never move or rebuild a live host. Only a
  stack `deploy` creates takes `SubnetId` and `VpcId`. **`cloudformation deploy` sends the template on every
  update**, so a change to the template's first boot (`UserData`) reaches every live stack at its next deploy.
- **Every host is in us-east-2a:** six stacks, four running and two stopped. us-east-2's VPC has a public
  subnet in each of 2a, 2b and 2c (D112), and all three zones offer all ten types of the size ladders
  (`c9g.large`, `m9g.large` to `m9g.4xlarge`, `c8a.large`, `m8a.large` to `m8a.4xlarge`).
- **us-east-1 has one VPC, its default**; zones 1a to 1d offer all ten types, 1f offers the `c8a` and
  `m8a` types only, and there is no 1e. Canonical's full and `server-minimal` 26.04 parameters exist there and
  in us-east-2 for both arches.
- **Nothing of agentspace's installs the SSM agent:** every Linux host gets it from Canonical's full image,
  as a snap, and the ProxyCommand's tunnel and Run Command, the way back in (D181 H7), both need it.
- **#0492's test writes in a folder of its own**, under `%TEMP%` with a random name, and its write had
  retried every 50 milliseconds for its whole 5 seconds when it failed.

**#0280: a region a host keeps for life (rulings R1 to R8)**
- **R1, a host keeps the region it was made in.** The host registry's record gains `region`, written after
  `platform`; absent means us-east-2, and a writer omits it for us-east-2, so every record today reads as it
  is and the file stays byte for byte. A reader takes an explicit `us-east-2` as equal to absent. The
  programs that read it are installed together, as D91's were.
- **R2, every AWS call about a host names that host's region**: the tunnel, `status`, the guard, the idle
  backstop's reads, start, stop, resize, `grow`, `retire` and a stack update. The literal goes:
  `agentspace_operator_api::DEFAULT_REGION`, `"us-east-2"`, is the region of a record with none and the only
  region literal in product code, and a help line or message names the region it acts in.
- **R3, the current region is a laptop setting**, `%USERPROFILE%\.agentspace\regions.json`, which also holds
  each region's network: its VPC and one public subnet per zone. No ID is ever committed or printed. A
  missing file reads as current `us-east-2` with no network listed, and then a stack `deploy` creates in
  us-east-2 takes `SubnetId` and `VpcId` from `stack-parameters.json`, as today.
- **R4, the commands:** `agentspace-operator region` prints the current region and the regions with a
  network, by zone names alone; `region -Set <region>` sets the current one; `network -Region <region>`
  makes a network in a region with none.
- **R5, a network agentspace makes:** `network` deploys a stack, `agentspace-network`, from a template of its
  own: one VPC, an internet gateway, and one public subnet a zone in every available zone of the region, each
  mapping a public IPv4 at launch. It records the stack's outputs in `regions.json`. us-east-2 keeps Terry's
  own VPC: a script Terry runs once after the install records its three public subnets by their shape, as
  D112's did, printing counts only.
- **R6, no host is ever moved by agentspace.** After a switch, a project's next lease still goes to its host
  in the old region. A project's host is brought to the new region by its `retire`, on Terry's word, since it
  deletes the disk, and the project's next lease makes the host there.
- **R7, one host a project and platform** (D25, D91), in one region at a time; a stack `deploy` creates is
  made in the current region and its record says so.
- **R8, the 15 to 30 minutes** count from Terry's word to every chosen project's lease `ready` in the new
  region: one `region -Set`, a `retire` a project, and a new host's provisioning, about 4 to 6 minutes, the
  projects side by side. A region's first use adds its `network`.

**#0315: a zone chosen at creation (rulings Z1 to Z5)**
- **Z1, the fewest hosts:** a stack `deploy` creates goes in the zone of the current region that holds the
  fewest agentspace hosts, counted from one `ec2 describe-instances` of the region's agentspace instances
  that are not terminated, by `Placement.AvailabilityZone`; a tie goes to the first zone in name order.
- **Z2, only a zone that offers the whole ladder:** a zone is a candidate only when it offers every type of
  the host's platform's size ladder (`agentspace-driver-ec2`'s `instance_type_on` over `SIZES`), read with one
  `ec2 describe-instance-type-offerings --location-type availability-zone` a creation, so a later resize
  never meets a type its zone lacks. With no such zone, the candidates are the zones that offer the size
  asked; with none of those, the lease is `unsatisfiable`, and no stack is made.
- **Z3, the subnet is the zone's**, from the region's network (R3); with no network listed for us-east-2, the
  one subnet of `stack-parameters.json`, and the count and the offer check are skipped.
- **Z4, a host is never moved** (#0315): its stack is never given another subnet (an update passes none).
- **Z5, a capacity failure at creation fails as today**, with no second try in another zone: a failed
  creation leaves a stack in `ROLLBACK_COMPLETE` to delete first. A card of its own if it is ever met.

**#0317: Ubuntu's minimal image behind a live gate (rulings M1 to M5)**
- **M1, new Linux hosts take Ubuntu 26.04 `server-minimal`**,
  `/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/<arch>/hvm/ebs-gp3/ami-id`, on
  `linux/arm64` and `linux/amd64`, once the live gate (M4) has passed. A live host keeps its image, since an
  image never changes on a live stack.
- **M2, the image is one setting a platform** in `agentspace-platforms`, so a return to the full image is one
  line.
- **M3, what minimal lacks is installed by the bootstrap or `box/system`**, never by a change to the
  template's first boot, which every live stack would take at its next deploy. **If the minimal image lacks
  the SSM agent or snapd, the story stops and comes to the architect** before anything else: without the
  agent a new host is reachable by no route agentspace has.
- **M4, the gate,** the keeper's, on Terry's word, before the install: a throwaway `linux/arm64` host on the
  minimal image MUST pass the tunnel, a Run Command, the whole `box/system` install, the idle check and the
  patch service, and MUST NOT be slower to `ready` than a throwaway host on the full image made just before it;
  disk used and package count are recorded beside it. A host that fails it leaves M2's setting on the full
  image, and #0317 is done as checked, with why.
- **M5, no Debian:** `box/system` assumes Ubuntu's apt, snap and package names, and another distribution is a
  profile of its own (D4).

**#0014 moves whole to v1.13 (#0338)** (R9). A host replaced rather than patched still loses its checkout and
its sessions' transcripts, which then need a home that outlives the host; and under R1 a baked image would
be built or copied into every region used, for both arches. A region's move is already a retire and a new
host (R6), a smaller image makes that host sooner (M1), and a provisioned host starts in about 25 seconds
(D162). It fits v1.13's disposable hosts beside #0015 and #0017. D25 stands until then.

**#0492: the Windows flake (rulings W1 to W3)**
- **W1, a laptop story**, with no Linux-testable part (D139 E1), under a laptop dev lead at Opus/high started
  by the keeper, since its fix MAY be code.
- **W2, the cause from runs:** at least 20 runs of the one test alone in a row, then 20 of the crate's whole
  suite, each failure's time recorded, with C: at 200 GB free or more. No setting of Terry's laptop is
  changed, Defender's included.
- **W3, the outcome:** a test at fault is fixed to pass reliably; an outside holder that cannot be avoided is
  written beside the test as its bound and reason; a write at fault, such as a 5-second wait too short for a
  real holder, is a defect card of its own, folded into v1.11, not fixed under the story.

**Rulings during T01** (2026-12-18, by the architect, each recorded at its story's merge; RFC 2119 keywords
as above). Where one differs from R1 to R9, Z1 to Z5, M1 to M5, W1 to W3 or D184 L4, it is right. The run
record is [runs/v1.11-t01.md](runs/v1.11-t01.md).
- **#0497 (W1 to W3), merged as 4000d51:** W2's 80 runs all passed (alone, the crate's suite, a fresh
  relink before each run, and beside a Windows runner's build), so W3 takes its second branch: the bound and
  the reason are written beside the test, with no code change and no defect card. A recurrence is the
  evidence for the third branch.
- **#0496 (M1 to M3, M5), merged as ac15aff:** the image parameter for both Linux platforms is the minimal
  one, the full one kept beside it as a constant. `box/bootstrap.sh`'s `apt-get` calls MUST wait for dpkg's
  lock (`-o DPkg::Lock::Timeout=300`), since cloud-init installs packages at a minimal host's first boot. No
  published manifest settled whether the minimal image carries the SSM agent: the change is built anyway, and
  D184 L5's step 2 is its gate; a throwaway host that does not answer is retired through CloudFormation, and
  the setting returns to the full image before any install.
- **#0493 (R1, R2), merged as 06adb9c:** `DEFAULT_REGION` is at `agentspace_operator_api`'s root, and
  `Call.region` is `Call`'s first field. An explicit us-east-2 in a record reads as no `region`, and a record
  is written without it. The guard groups its `describe-instances` by region, one call per region. Deploy's
  shared functions take the region before the stack; the update arm names the record's region, the creation
  arm the region a creation goes to. `retire`'s and `deploy`'s help name the host's region, and a story that
  changes the help runs the four files that copy it (architect.md, rule 21).
- **#0494 (R3 to R5), merged as 3053192:** the regions file's reader and writer fail with
  `RegionsFailure { Unreadable, NotValid, Unwritable }`, not `StateFailure`, which is the GitHub token's (this
  changes L4's pin). The file is `<USERPROFILE>\.agentspace\regions.json`, which `AGENTSPACE_STATE_DIR` does
  not move; it takes no lock, and each writer re-reads it just before writing and changes only its own part.
  `region -Set` MAY name a region with no network. `network -Region` reads its stack first and follows
  deploy's existence paths; `ROLLBACK_COMPLETE` names `delete-stack` and the rerun, and every other status it
  cannot update MUST fail naming the status and `Bring it to Terry.`, and MUST NOT name a delete, since hosts
  MAY use the stack's subnets. Every deploy of it passes all six zone slots; a zone keeps its slot for the
  stack's life (a creation fills them in sorted order, a new zone takes the lowest empty slot, a gone zone
  keeps its own), and a seventh zone fails. A conformance file MUST be judged against the real build before
  the Windows runner reads it, and a Linux stand-in MUST write what the harness's Windows `.cmd` wrapper
  writes (found in the turn: two faults a fake hid, one only on Windows).
- **#0495 (R7, Z1 to Z5), merged as f728887:** a creation's size is the type the deploy would pass (a run's
  resize type, `-InstanceType`, the platform's new-stack type, else the template's default), and a candidate
  zone MUST have a subnet in the region's network. A creation with no zone answers, in a provisioning run,
  each `pending` lease of the host whose type no zone offers `unsatisfiable` with `no_capacity`, through a
  driver function beside `refuse`, and the run ends `deploy failed` with no stack made; `deploy` fails with
  its message. The record's region is written under `hosts.lock` before `cloudformation deploy`, and the
  existence check reads it. R7's refusal reads `agentspace: Region '<r>' has no network; run
  'agentspace-operator network -Region <r>' first.`, and leaves a run's leases pending, each run making one
  `describe-stacks` first; #0498 asks to answer them instead. A `REVIEW_IN_PROGRESS` stack left in a record's
  old region by a creation elsewhere is left behind, as operator.md says.

### D184. v1.11's layout: five stories in one turn, four on agentspace's EC2 host and one on the laptop, then live checks before the install

**Laid out on Terry's word** (2026-12-18, D183's). RFC 2119 keywords; the capitals are load-bearing. Terry's
same message is the word to start T01 once the layout is pushed.

| Story | Card | Rulings | Carries | Side | Estimate | Windows check at its final head (D139 E4) |
|---|---|---|---|---|---|---|
| E1.11-T01-S01 | #0493 | R1, R2 | #0280's host region | EC2 | 2.75 h | The operator's, `agentspace-run`'s, `agentspace-hosts`', `agentspace-ssh-proxy`'s, `agentspace-sync`'s and `agentspace-driver-ec2`'s tests |
| E1.11-T01-S02 | #0494 | R3 to R5 | #0280's setting and networks | EC2 | 2.75 h | The operator's and `agentspace-state`'s tests |
| E1.11-T01-S03 | #0495 | R7, Z1 to Z5 | #0315 | EC2 | 2.5 h | `agentspace-sync`'s and `agentspace-driver-ec2`'s tests; the operator lane, once, at this head (L2) |
| E1.11-T01-S04 | #0496 | M1 to M3, M5 | #0317 | EC2 | 2 h | `agentspace-platforms`' and `agentspace-sync`'s tests |
| E1.11-T01-S05 | #0497 | W1 to W3 | #0492 | Laptop | 2 h | Its own: it runs on Windows |

- **L1, one turn, T01, cap 6 hours** (D166): S01 to S04 on agentspace's `linux/arm64` host under an `m` plan
  lease, a dev lead each (`Agentspace Inception v1.11 T01 dev lead <n> (EC2)`, one to four by story), with one
  Windows runner on the laptop; S05 under `Agentspace Inception v1.11 T01 dev lead (laptop)`. The plan counts
  9 agents at once, which `m` holds. The release's cap is 6 hours. Its plan is
  [plans/v1.11.json](plans/v1.11.json).
- **L2, the operator lane runs once**, at S03's final head with S01 and S02 merged under it, and S04 too if it
  has merged; a story that changes the operator's help runs the four files that copy it at its own head
  (architect.md, rule 21).
- **L3, merged in story order where they meet:** S01, then S02, then S03. `agentspace-sync`'s deploy is S01's
  calls, S02's nothing and S03's creation; `agentspace-operator` is S01's callers and S02's commands;
  docs/operator.md and docs/state.md are everyone's, each in its own sections. A story that merges after
  another that shares a file rebases on `main` before its final head. S04 and S05 MAY merge at any time.
- **L4, pinned where stories meet:**
  - S01 owns `agentspace_operator_api::DEFAULT_REGION: &str` and the record's region:
    `agentspace_hosts::Host` gains `region: Option<String>` and `pub fn region(&self) -> &str`, which gives
    `DEFAULT_REGION` for `None`; and `agentspace_operator_api::Call` gains `pub region: &'a str`, which the
    runner passes as `--region`.
  - S02 owns `regions.json`, its schema `schemas/state/regions.state.schema.json`, and its one reader and
    writer in `agentspace-state`: `pub fn read_regions(home: &Path) -> Result<Regions, StateFailure>` and
    `pub fn write_regions(home: &Path, regions: &Regions) -> Result<(), StateFailure>`, where `Regions` holds
    `current: String` and `networks: Vec<Network>`, `Network` holds `region`, `vpc` and
    `subnets: Vec<Subnet>`, `Subnet` holds `zone` and `subnet`, and `Regions::network(&self, region: &str) ->
    Option<&Network>` finds one.
  - S03 builds against both with stand-ins until they merge, then rebases.
- **L5, the live checks come before the install** (D183 R8, M4, Z1), the keeper's, on Terry's word to add a
  throwaway project to `projects.json`, make its hosts and retire them, from a build of `main` with S01 to S04
  merged, one host at a time, each released and retired before the next:
  1. **The baseline:** a `linux/arm64` lease for the throwaway project with the installed programs, on the
     full image in us-east-2a; time to `ready`, disk used and package count.
  2. **Minimal and zone:** Terry runs R5's us-east-2 script first, which the installed programs never read;
     then the same lease with the new build in us-east-2: it lands in 2b (Z1); the tunnel, a Run
     Command, `sync` exit 0, the idle timer and the patch service; time to `ready`, disk used and package
     count against step 1 (M4).
  3. **The region switch, timed:** `region -Set us-east-1`, `network -Region us-east-1`, then the same lease:
     `ready` in us-east-1a (Z2 leaves out 1f), and ssh in; then `region -Set us-east-2`. The time from the
     `-Set` to `ready` is the switch shown live (#0336's "Done when").
  Then the throwaway project is removed from `projects.json`. The us-east-1 network stack MAY stay; it costs
  nothing.
- **L6, then the install:** the keeper installs the laptop's programs, and `region` shows us-east-2 with three
  zones; no live host changes. The way back is the build before it, kept
  by the keeper.
  - **Changed at the live checks** (2026-12-18; [runs/v1.11-t01.md](runs/v1.11-t01.md)): the v1.10 operator
    refuses a `hosts.json` holding a record's `region` as not matching its schema, which step 3 showed. So the
    operator and the keeper program MUST be installed together and the keeper restarted at once, and **the
    way back reads the registry only while every host is in us-east-2: a host in another region MUST be
    retired before an older build is installed.** No copy of the build before was kept; the way back is a
    rebuild of v1.10's installed source, 9194fdd. After the install, `region` showed us-east-2 current with
    networks in us-east-2 (3 zones) and us-east-1 (6), the second made by step 3.
- **L7, carried:** #0014 moves whole to v1.13's epic, #0338 (R9), with its text.

## v1.12: Codex support

### D185. Codex support becomes v1.12, the releases after it move down one, and the project guide is written for both agents

**Terry, 2026-12-19, 11:56am Eastern: "So I am starting to work with chatgpt codex on another project but
I want it to work in agentspace"; then at 11:58am: "let's create a new 1.12 and call it codex support.
existing 1.12+ shift up to 1.13+. Write a handoff for the new 1.12 and give me a post clear prompt to work
it with fresh context"**; and on the guide, at 12:00pm: "let's write the doc agent agnostic with breakouts
for codex-vs-claude where needed" and "try to keep as much out of agent specific as possible", and at
12:01pm: "make sur eit's full lifecycle includign create a new agentspace host as that's where i'll start
with codex". RFC 2119 keywords; the capitals are load-bearing.

- **What was found, checked against `main` at 5ac4596:** every part of agentspace that sees an agent's
  work sees only Claude Code's. The host's idle check and the keeper's read of a running host find proof
  of life only in transcripts under `~/.claude/projects`; Codex 0.179.0 keeps its sessions under
  `~/.codex`. Codex is installed on every Linux host and signed in on none (D181). `sync` copies Terry's
  `CLAUDE.md`, and Codex reads `AGENTS.md` files. Codex has no cross-session messaging. The sampler
  counts `claude` processes alone. Codex's own sandbox can refuse the proof file, a push and gh. #0499's
  description gives each with its file.
- **N1, the epics:** a new epic, #0499, is v1.12, Codex support, in Ready For Work. The epics after it
  are renamed one release down, each keeping its card and folded cards: #0337 v1.12 to v1.13 (#0498
  included) and #0338 v1.13 to v1.14. #0336 `blocks` #0499, which `blocks` #0337; #0336's `blocks` of
  #0337 is removed. Earlier text that names "v1.12 (#0337)" means v1.13, and "v1.13 (#0338)" means
  v1.14, D181's revocation and G9 and D183's #0014 among them.
- **N2, the names** are D154 N1's: stories `E1.12-Tnn-Smm`, branches `v1.12/e1.12-tnn-smm`, milestones
  `v1.12` and `v1.12-Tnn`, plan `docs/plans/v1.12.json`.
- **N3, the guide:** [using-agentspace.md](using-agentspace.md) is written for every agent agentspace
  supports. Its rules hold for both, and what differs by agent is in one section, "Claude Code and
  Codex", which the rules that depend on it cite; as little as can be is agent-specific. It covers a
  project's whole life, from its setup and first host to the host's retirement. Until v1.12 lands, a
  Codex session MUST run under `agentspace-touch --` and Terry signs Codex in by hand on each host,
  and the section says so; each of v1.12's stories changes its row.
- **N4, not laid out:** v1.12 MUST NOT be broken into stories until Terry says so. **The architect who
  lays it out reads [handoff-v1.14.md](handoff-v1.14.md) first.**

### D186. Fail fast on an expired AWS sign-in becomes v1.12, a release of its own, and the releases after it move down one

**Terry, 2026-12-22, typed to the keeper: "grab a medium lease for yourself as we're gonna update the app to
fast fail on that"; and to the architect at 3:52am Eastern: "Yeah make this its own tiny release".** RFC 2119
keywords; the capitals are load-bearing.

- **What was found, as the keeper reported it:** CitiesSpire's lease request at 3:27am ran while the AWS
  sign-in had expired. Its provisioning run failed within seconds, but the lease stayed pending and the waiting
  command kept waiting, until a retry at 3:32am succeeded after Terry signed in.
- **N1, the epics:** a new epic, #0501, is v1.12, Fail fast, in Ready For Work. #0499, Codex support, is
  renamed v1.12 to v1.13, #0337 v1.13 to v1.14 and #0338 v1.14 to v1.15, each keeping its card and folded
  cards. #0336 `blocks` #0501, which `blocks` #0499; #0336's `blocks` of #0499 is removed. **Text written
  before this decision that names v1.12, v1.13 or v1.14 means the release each card held then.**
- **N2, the names** are D154 N1's: stories `E1.12-Tnn-Smm`, branches `v1.12/e1.12-tnn-smm`, milestones
  `v1.12` and `v1.12-Tnn`, plan `docs/plans/v1.12.json`. Codex support's names are v1.13's.
- **N3, its design** is D187, and v1.12 MUST NOT be broken into stories until Terry says so.

### D187. v1.12's design: a lease command that needs AWS checks the sign-in first, fails loud and leaves no lease

**Terry, 2026-12-22, 3:56am Eastern: "Yes, leave nothing", on the architect's question whether the command MUST
fail and leave no lease when the sign-in has expired, and then "fail fast and loud".** The mechanism below is the
architect's. RFC 2119 keywords; the capitals are load-bearing.

- **F1, the check** (widened by D188 L2 to every command that needs the host): a `create` that would answer `pending`, and so depends on a provisioning run, MUST first
  make one short AWS call that shows whether the sign-in works. **This changes D48's "place makes no AWS call"**
  for that path alone. A `create` that answers `ready` at once makes no call, as today.
- **F2, fail and leave nothing:** when the call reports the sign-in expired or missing, `create` MUST exit
  non-zero within seconds, with or without `--wait`, and MUST write no lease, credential, alias or host record,
  and start no run.
- **F3, only the sign-in fails it:** any other failure of the call MUST NOT fail the `create`, which goes on as
  today, so a fault that may pass is still retried (D48, D77).
- **F4, during a wait:** a `--wait` whose sign-in expires while it waits MUST end at once with the same failure.
  A lease that this `create` made MUST be released; a `get --wait` on an existing lease MUST leave it as it is.
- **F5, loud:** the message MUST say that the sign-in has expired, that no lease was made when none was, and
  that the person runs `aws login --remote` and then the command again. **It names the backend, an exception to
  D1**, since only a person can fix it and needs the command.
- **Not laid out:** v1.12 MUST NOT be broken into stories until Terry says so.

### D188. v1.12's layout: one story, and every command that needs the host checks the sign-in

**Terry, 2026-12-22: "Yes, lay it out" (3:57am Eastern), and "nothing in agentspace works without AWS access, so
I want a very explicit error." (3:57am).** RFC 2119 keywords; the capitals are load-bearing.

- **L1, the layout:** one story, E1.12-T01-S01 (#0502), in one turn on agentspace's EC2 host with a Windows
  check, cap 4 hours; its plan is [docs/plans/v1.12.json](plans/v1.12.json). The turn starts only when Terry
  says so, and the `v1.12` milestone waits on his approval putting #0501 In Progress.
- **L2, changing D187 F1:** connecting to a `ready` host asks AWS too, so an exempt `ready` answer would be a
  lease nobody can reach. Every `create`, `renew`, `touch` and `--wait` checks the sign-in; `get` without
  `--wait`, `list` and `release` make no call. The architect's reading of Terry's second message.
- **L3, D187 F4** (changed at T01's close, 2026-12-22; it read "a wait checks at least every 30 seconds"): a wait
  MUST check again at the first poll once 20 seconds have passed since its last check ended. A poll's own check of
  a pending lease can take its whole 20-second bound first, so two checks MAY be up to about 45 seconds apart.
- **L4, the error:** a new code, `sign_in_expired`, exit 1, within contract v3, and a pinned message that says
  the sign-in has expired and that nothing in agentspace works without it (the story's W3 and W6).

### D189. v1.12-T02: a board connection that never comes up ends itself

**Terry, 2026-12-22, 8:53am Eastern: "let's do it now is the answer"**, on whether #0503 goes into v1.13 or waits. It
is one more turn of v1.12, since it is the same kind of fault, something broken that said nothing, and no release is
renumbered. The mechanism is the architect's. RFC 2119 keywords; the capitals are load-bearing.

- **What was found (#0503):** CitiesSpire's holder ran from 6:01am to 6:24am that day with no session on its host,
  and the keeper logged `kept` for it throughout, since a holder is kept while its process is alive.
- **The cause, shown on agentspace's host with OpenSSH 10.2 and stand-in ProxyCommands:** an ssh whose far end never
  sends its first line waits forever. `ServerAliveInterval` and `ServerAliveCountMax`, which every alias sets, do not
  end it: they count only once that line has come, and end a far end that goes silent after it. `ConnectTimeout`
  ends the first case and not the second. So the two together leave no stage without a bound. CitiesSpire's holder
  ran for 23 minutes, against a keepalive bound of two, so it can only have been in the first case.
- **H1, the fix:** the holder command MUST be `<SshExe> -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 <alias>`.
  The holder then ends itself, and the keeper finds it gone, waits the grace and starts another, as it does for any
  holder that ended: about 4 minutes after a start that hangs. Two minutes is long enough for a slow Session Manager
  session, or for a host the ProxyCommand has to start.
- **H2, holders already running:** the matcher MUST accept the command with and without
  `-o ConnectTimeout=120`, each exactly, and nothing else. A keeper that refused the old form at an install would
  leave the old holder running, untracked, with the forwards, and every new holder would fail.
- **H3, what `kept` says:** that the holder's process is alive. With H1 a holder older than two minutes has
  connected, its forwards were accepted (`ExitOnForwardFailure`), and it ends within about two minutes of its
  connection dying. keeper.md MUST say this. No new log word is added.
- **H4, the alias files MUST NOT change.** They serve a person's and the desktop app's connections too, and one of
  those MAY rightly wait longer than two minutes while the ProxyCommand starts its host.
- **H5, what an ended holder leaves behind** (changed twice during T02): when ssh for Windows ends, it terminates its
  ProxyCommand alone, and an AWS CLI and session plugin stuck before their handshake run on. The laptop had six such
  pairs that morning, all from connections to CitiesSpire's host that hung. The architect first ruled that
  `agentspace-ssh-proxy` take its tunnel down with it. **That is withdrawn:** at a normal end, ssh writes its
  disconnect and at once terminates the proxy, and the tunnel's outliving it is what can deliver that message. A
  lost one would leave the host holding the board's forwards for about 90 seconds. **So T02 leaves the proxy as it
  is, and #0505 carries the leftovers**, with a design that waits for the message. Until then, a holder that ends at
  its connect limit can leave one pair a round, which keeper.md MUST say. **#0505 was dropped on 2026-12-23** (D191).
- **H6, no check through the forward.** A request made on the host through the forward would need a Session Manager
  connection of its own every time, and would restart a sound connection when only localswim on the laptop is down.
  H1 needs neither. This replaces the end-to-end check the architect had first described to Terry.
- **The layout:** one story, E1.12-T02-S01, on agentspace's EC2 host with a Windows check, cap 3 hours, the
  release's 7; its plan is [docs/plans/v1.12.json](plans/v1.12.json).

### D190. The four faults found in v1.12's use become v1.13, a release of its own, and the releases after it move down one

**Terry, 2026-12-23, 6:55am Eastern: "yeah let's turn those into 1.13 and renumber the rest please"**, on the
architect's recommendation of a small release before Codex support. RFC 2119 keywords; the capitals are
load-bearing.

- **Why first:** a new Linux host still comes with no real gh (#0500), so agentspace's keeper installs it by hand for
  every new project, CitiesSpire and xpired so far; and an agent that retries the board every few seconds keeps it
  down (#0506). #0507, the idle check that gives up on a slow `status -All`, and #0505, the processes a hung
  connection leaves on the laptop, go with them.
- **N1, the epics:** a new epic, #0508, is v1.13, Fixes from real use, in Ready For Work, with #0500, #0505, #0506
  and #0507 folded in whole and archived. #0499, Codex support, is renamed v1.13 to v1.14, #0337 v1.14 to v1.15 and
  #0338 v1.15 to v1.16, each keeping its card and folded cards. #0501 `blocks` #0508, which `blocks` #0499; #0501's
  `blocks` of #0499 is removed. **Text written before this decision that names v1.13, v1.14 or v1.15 means the
  release each card held then.**
- **N2, the names** are D154 N1's: stories `E1.13-Tnn-Smm`, branches `v1.13/e1.13-tnn-smm`, milestones `v1.13` and
  `v1.13-Tnn`, plan `docs/plans/v1.13.json`. Codex support's names are v1.14's, and its handoff is
  [handoff-v1.14.md](handoff-v1.14.md).
- **N3, v1.13 is not designed** (it is since D191 and D192, the same day), and MUST NOT be broken into stories until Terry says so. Terry's word to lay out Codex
  support (2026-12-19) stands, and its layout picks up after v1.13, when he says so.

### D191. v1.13's design: a real gh, a board that comes back, one read a region, a 90-day sign-in and `project create`

**Terry, 2026-12-23, Eastern: "Drop it" on #0505 (7:10am), "Approve #0500" (7:17am), "Approve #0507" (7:18am), and
"let's assume your plans are good. When you have them, take them as approved and card them in RFW. I will then review
your proposed decompose of the work" (7:19am), which covers what follows. At 7:21am he added his own #0509 and #0510:
"include 0509 and 0510 in v1.13 plz".** The mechanisms are the architect's. RFC 2119 keywords; the capitals are
load-bearing. Each fault was read against the code at bb4159d, and each held.

- **#0505 is dropped, not built.** The six leftover pairs of 2026-12-22 were gone by 7:01am the next day, with no
  restart and no stop by the keeper session; how they ended is not known. #0504 bounds how a new one is made. A fix
  would sit in every connection from the laptop, Terry's own included. A pair seen again is reported, not carded.

**#0500, the real gh:**
- **B1:** `box/bootstrap.sh` MUST install gh unless `/usr/bin/gh` is executable and GitHub's apt source file is there.
  It looked for any `gh` on `PATH`, and `sync` puts the token wrapper there first.
- **B2:** each of the ten tools whose version it prints MUST run, or the bootstrap fails there, naming the tool, before
  it writes its marker. A version is read whole, then cut to its first line, since `| head -1` under `pipefail` can
  fail a sound tool.
- **B3:** nothing is changed on a host by hand. Each takes the new script at its next full run (D162).

**#0506, the dead board connection:**
- **F1:** a root program on each Linux host, `/usr/local/sbin/agentspace-forwards`, run by a systemd service of its
  name, ends a dead session that holds the board's ports.
- **F2:** every 5 seconds it finds the sshd session that listens on `127.0.0.1:8811` or `:53147`, and reads how long
  its connection has received nothing (`lastrcv` in `ss -ti`). `ss` leaves that out when it is 0, so its absence
  MUST read as just received.
- **F3:** from 70 seconds of silence it opens and closes one connection to the held port at each look. A live client
  answers, and the silence ends. Without it, a live session that only streams output reads as silent.
- **F4:** at 90 seconds it sends that one process SIGTERM, through a pidfd, after checking it again.
- **F5:** it MUST NOT act on a guess: anything it cannot read, or a port held by anything but an sshd session with one
  connection, is left, with one journal line.
- **F6:** it makes no ssh connection, stamps no proof of life and changes no sshd setting.
- **F7:** the keeper program's `grace` or `backoff` line says `The host refused the board's ports.` when a holder's
  own log shows it.
- **Tried first on a private sshd on agentspace's host**, never the real one, at the real settings (15 seconds, 5
  times), with the board asked for every second:

  | Case | Result |
  |---|---|
  | Dead client, with the check | Ports free 89.6 s after its last packet; the next connection up |
  | Dead client, without the check | Still held at 201 s |
  | Live client that only streams output, 5 minutes | Never ended; its longest silence was 70.2 s |
  | Live, quiet client, 5 minutes | Never ended; its longest silence was 15.0 s |

- **One case it gets wrong, accepted:** a live client whose own end neither accepts nor refuses the port's connection
  is ended. The board's forwards go to the laptop's own `127.0.0.1`, which always does one or the other.

**#0507, the idle check:**
- **I1:** `status -All` MUST make at most three AWS calls a region, however many hosts it holds. It started the AWS CLI
  17 times for 8 hosts, one of them running: 14.5 seconds on a quiet laptop.
- **I2:** its report MUST stay the same to the byte, exit codes included.
- **I3:** a host missing from an answer fails its own part alone. A region's failed call fails that region's parts
  that need it, and the next region is still read. An expired sign-in ends the command at once.
- **I4:** the keeper program judges a report that exits 1 like one that exits 0, for each host it gives a state for. A
  host with none is left, with a line of its own (D122 holds).
- **I5:** an expired sign-in gets a line that says so. Of 206 `status -All exited 1.` lines since 2026-12-11, only the
  54 of 2026-12-22 could be tied to one.

**#0509, the AWS sign-in:** AWS lets one IAM user's `aws login` last up to 90 days, where it lasted 12 hours
([AWS's page](https://docs.aws.amazon.com/IAM/latest/UserGuide/id_users_signin-duration.html)).
- **K0:** the laptop's AWS CLI, 2.40.2, is upgraded to the latest on Terry's word, since the list of sessions came with
  2.41.1. The board and every ssh connection run through `aws.exe`, so an upgrade can drop them for a few minutes.
  Terry chose to do it at once ("rip the bandaid off", 2026-12-23), with the work here pushed first. The way back is
  AWS's own installer for 2.40.2.
- **K1:** Terry's IAM user's sign-in duration is set to 90 days, in the console or with `aws iam update-login-profile
  --max-signin-session-duration 7776000`. **It is an IAM change, so it is Terry's own or on his typed word.**
- **K2:** he signs in once more, since a session already open keeps its old end.
- **K3:** the keeper MUST read the new session's end back before this is called done. AWS's own pages disagree: the
  CLI's guide still says 12 hours at most. **Shown on 2026-12-23:** Terry upgraded the CLI to 2.44.7, set the duration
  and signed in again at 8:02am Eastern, and the keeper read the session's end as 9:02am, 2027-03-23, 90 days on. The one
  before it, of 6:49am, ends 12 hours after its start. Sessions are listed only in the region signed in to, us-east-2
  here; a call in another region prints nothing, with no error.
- **What the upgrade cost:** the board's connection to agentspace's host dropped, and came back by itself at 7:59am.
- **K4:** the keeper reads that end when its session starts, and tells Terry from 7 days before it.
- **K5:** no AWS key is stored, and README's rule stands: `aws login`, never long-lived access keys.
- **Found on 2026-12-24: Run Command stops 12 hours after the sign-in**, so #0509 is not done, and Terry kept the fix in
  it ("maybe it's part of 0509?"). AWS accepts `ssm send-command` and then ends the command `Failed`, `AccessDenied`,
  while every other call works. The last success was at 8:02pm, 12 hours after the 8:02am sign-in, and every command was
  refused from 8:07pm, until a new sign-in at about 2:49am. `status -All` passes throughout, so it is not the check. Two
  public reports match ([aws/agent-toolkit-for-aws#1014](https://github.com/aws/agent-toolkit-for-aws/issues/1014) and
  [#946](https://github.com/aws/agent-toolkit-for-aws/issues/946)); AWS's pages say nothing of it. #0509's card says what it breaks.
- **Shown the same day: a role taken on top of the sign-in is not refused.** The sign-in in use was made at 2:49:42am
  Eastern. A plain command ran at 2:45:14pm, and one at 2:50:18pm, the first try past 12 hours, was refused, as were those
  at 2:50:28pm and 3:00:33pm. The same command through a test IAM role, taken with that same sign-in, ran at 2:50:23pm and
  at 3:00:37pm, while `sts get-caller-identity` still answered the plain sign-in. So it is the sign-in's age that is
  refused, and a role's session, an hour long at most and renewed by the AWS CLI, starts a new one. No key is stored, as
  K5 asks. **Not shown:** the role past 12 hours 11 minutes. **Stacks are not affected:** a host's resize through
  CloudFormation at 2:36am that day, on a sign-in over 18 hours old, was `deploy done`, and no agentspace stack had a failed
  event in either time past 12 hours. So of the calls agentspace makes, only Run Command is known to be refused. The fix is
  designed next, and nothing on the laptop uses the test role.
  - **Corrected 2026-12-25: "Stacks are not affected" was wrong.** It rested on a resize of a host that was there already. On a sign-in about 28
    hours old, CloudFormation was refused both new stacks asked of it: the `agentspace-requests` stack at 7:08pm Eastern, whose topic and queue
    failed with "The security token included in the request is invalid", and a new host's at 7:12pm, with `AccessDenied` on
    `ec2:DescribeSubnets`. Topics and queues were listed directly at 7:11pm with no error. So #0509 fixed Run Command alone. #0540 carries the rest.
- **What it costs:** whoever can use Terry's Windows account has his AWS rights for up to 90 days, not 12 hours.
  `aws signin batch-revoke-sessions` ends a session early, in up to an hour.
- **Not taken:** GitHub secrets, whose values GitHub's API does not give back; an access key that never ends, which works
  from anywhere if stolen and is the next choice if K3 fails; and IAM Roles Anywhere, which needs a certificate
  authority of our own.

**#0510, projects made without the keeper:** Terry: "Assume anything that can run agentspace on the laptop is fully
trusted."
- **P1:** `agentspace project create <name> [--platform <platform>]... [--repository <owner>/<name>]` adds a project. It
  makes no host and no AWS call, and any session on the laptop MAY run it.
- **P2, replacing D54's and D91's yes from Terry for each entry and platform, once built:** it writes `projects.json`
  itself, dated that day, under the host registry's lock and in one atomic write. `lease create` still never adds a
  project, so a mistyped one still makes no host.
- **P3:** with no `--platform`, `linux/arm64`.
- **P4:** with no `--repository`, the project's name under the one owner that every listed repository shares. With none,
  or more than one, it says `--repository` is needed.
- **P5:** a repeat changes nothing and succeeds. One that differs from the entry is refused: changing an entry stays the
  keeper's.
- **P6, the GitHub token keeps one step by hand:** GitHub documents no way for a program to make a fine-grained token. At
  a console the command prints the link and reads the token, through `agentspace-operator github-token` (D181 G4). With
  no console it reads nothing, succeeds, and says the token is missing and which command stores it. A lease works
  without one.
- **P7:** the token MUST NOT be an argument, printed or logged.
- **U1:** `lease create` for a project that is not listed and has no host on the platform MUST fail with a new code,
  `unknown_project`, exit 3, naming `agentspace project create <project>`. It answered an `unsatisfiable` lease and
  exit 0 (D54).
- **U2:** it is checked before the AWS sign-in and before any lease is recorded.
- **U3:** a project with a host is served, listed or not; a listed project without the platform still answers
  `no_capacity`; a list that cannot be read is still `internal`.
- **U4:** the contract stays v3, as for `sign_in_expired` (D188 L4).
- **Not taken:** one GitHub token for every project, which ends D181 G2's one repository a token; and a GitHub App,
  which needs no step by hand but whose tokens last an hour, so a host would lose GitHub an hour after the laptop
  sleeps.
- **It replaces part P8 of Codex support's layout** (`agentspace project <name> init`), which is not designed again.

**Rulings during T01** (the architect, 2026-12-23, each on its dev lead's check of the premise at d091bcf)
- **F4 as changed (S02's A1):** a session MUST NOT be ended unless the program's own first probe of that same connection
  is at least 15 seconds old and nothing has been received since. As first written, F4 would have ended a live session
  that had only streamed output for 90 seconds when the program started, before F3's probe was ever made.
- **F2 as changed (S02's A2):** once the silence is 70 seconds or more, the next look comes at the earlier of 5 seconds
  and the moment the end is due, so a dead session's ports are free within 95 seconds. A socket whose line holds no
  `bytes_received` was not read, and F5 leaves it.
- **F3, and F2 and F4 above, changed again (S02's A3):** it probes from 30 seconds of silence, not 70, and a session MUST
  NOT be ended unless its first probe is at least 55 seconds old, not 15. The end still MUST NOT come before 90 seconds of
  silence, and a dead session's ports are still free within 95. S02's review showed why, on a private sshd: a live
  session that only streams output, whose client stopped for 22 seconds from its 69th second of silence, was ended at 90.
  With A3 it takes a stop of about 55 seconds to end one. The cost: a session that streams output through the held ports
  gets one empty connection to the board about every 30 seconds, and a session already dead when the program starts is
  ended about 55 seconds after its first look.
- **Accepted for S02:** the next `sync` learns from the files alone what is left to do. It reloads systemd only when it
  writes the unit, and restarts the service only when it writes a file. So after a run whose `daemon-reload`, `enable` or
  restart failed, or that was killed before its restart, a service still running can keep its old program or unit until
  the host boots or that file changes again. A service that is not running is started. The first run's warning says that
  it failed, unless it was killed.
- **The 95 seconds' margin (S02):** a dead session's ports are free within 95 seconds while one `ss` takes up to about
  1.25 seconds. A slower `ss`, or one failed look at the worst moment, takes it to 95.1 to 95.8 seconds. That is
  accepted: no program waits on the figure.
- **I2's first exception (S03):** a host whose instance is missing from the region's answer reads `agentspace: Instance
  <id> was not found.` A call that names one instance fails with AWS's own text instead, which a filter never gives.
- **I2's second exception (S03):** a sign-in that expires in the middle of a region's calls ends the report after that
  region's first host's `Host` and `Platform` lines. The message, its stream and the exit code are unchanged.
- **I1, when a region is read (S03):** once, when the report reaches its first host that needs AWS, after that host's
  `Host` and `Platform` lines. Each later call names only the hosts whose part has not already failed.
- **I4 and I5 (S04):** an exit 1 that names no host keeps today's one line. A host with no state gets I4's line at exit 0
  too. An expired sign-in is known by the operator's own whole message, at exit 1, and writes its one line alone.
- **F7 (S04):** it is for a holder this keeper started and then found gone. A start that fails at once adds nothing, since
  ssh has not connected by then.
- **P2 to P6 (S06):** the entry's date is in UTC. A repeat MAY give the platforms in any order. A difference is
  `invalid_value`, and a needed `--repository` is `usage`, both exit 2. A token already stored is left alone. A console
  means that stdin and stderr are both one.
- **U1 and U2 (S07):** `unknown_project` comes before the platform's support and the plan's size, too, since any later
  answer would leave a dead lease behind for a mistyped name. Place answers the same, for a list that changes between.
- **D192 L3, applied:** the whole lease-cli lane runs once, at S07's head on top of S06.

### D192. v1.13's layout: seven stories in one turn

**Terry, 7:00am Eastern, 2026-12-23: "This is my word to lay out v1.13 (#0508), Fixes from real use"**, with D191's
words. RFC 2119 keywords; the capitals are load-bearing. **He reviewed this breakdown the same day ("Breakdown looks good").
T01 MUST NOT start until he says so.**

| Story | Card | Rulings | Carries | Estimate | Windows check |
|---|---|---|---|---|---|
| E1.13-T01-S01 | #0511 | B1 to B3 | #0500 | 1.5 h | `agentspace-platforms` and `agentspace-sync` tests |
| E1.13-T01-S02 | #0512 | F1 to F6 | #0506, the host's half | 2.75 h | The same two |
| E1.13-T01-S03 | #0513 | I1 to I3 | #0507, the operator's half | 2.75 h | The operator lane, whole |
| E1.13-T01-S04 | #0514 | I4, I5, F7 | #0507 and #0506, the keeper program's halves | 2.5 h | The keeper lane, whole |
| E1.13-T01-S05 | #0509 | K0 to K5 | Itself | 0.5 h | None: no program changes |
| E1.13-T01-S06 | #0510 | P1 to P7 | Itself | 2.75 h | The lease CLI's lane, whole, and one run at a console |
| E1.13-T01-S07 | #0515 | U1 to U4 | #0510's first half | 2 h | The lease CLI's and operator's named cases |

- **L1, one turn, T01, cap 7 hours**, on agentspace's EC2 host, with a dev lead for each story but S05,
  `Agentspace Inception v1.13 T01 dev lead <n> (EC2)`, and one Windows runner on the laptop. Its plan is
  [docs/plans/v1.13.json](plans/v1.13.json): 12 agents at once with one dev lead, and 17 with the six it has, more
  than an `m` lease takes. **So T01 runs under an `xl` lease** (`m9g.4xlarge`, 16 vCPUs, 64 GiB; Terry, 2026-12-23: "xl is
  16, would you use them -- it isn't a big deal", then his word to the keeper to make it), asked with `--size xl`,
  not with the plan, which alone would give `m`. The gate still runs at most three heavy runs at once.
- **L2, S05 has no dev lead and is not in the plan.** The keeper and Terry do it, and the architect its docs. It MAY be
  done before T01.
- **L3, what stories share:** S03 and S04 meet only at the report's text and exit codes, which S03 MUST NOT change. S07
  merges after S06, since its message names S06's command. Any other shared file is merged in story order, with a
  rebase. The Windows lanes run once each, at the last head that touches them.
- **L4, no install before a live check on Terry's word**, on a throwaway `linux/amd64` host of agentspace's, from a build
  of `main`: `gh repo view` and `git ls-remote` over https with agentspace's token; then its own holder ended without a
  goodbye while the host asks for the board every second, the ports free within 95 seconds and the next holder up. The
  way back in is tested first, and the host is then retired. So agentspace's real board connection is never touched.
  - **L4 changed, Terry, 2026-12-23** ("Yes, run the check", then "I prefer arm as it's cheaper"): the host is
    `linux/arm64`, of a throwaway project, `v113-check`, which `agentspace project create` makes from the build of `main`.
    It has no GitHub token, so `gh repo view` is not run there: the real `gh`, its apt source and `git ls-remote` are the
    check, and the token's path is shown on agentspace's own host after the install. The faults of #0500 were on
    `linux/arm64` hosts, so this is also the closer check. Both hosts being `linux/arm64`, every step MUST name
    `v113-check`.
- **L5, after the install**, the keeper program restarted on Terry's typed word: `status -All` timed on a quiet and a busy
  laptop, under 30 seconds with 8 hosts; an idle check with no `failed` line; a made-up project's lease refused; and a
  throwaway project created, created again and taken out of the list. Then agentspace's host is synced.
- **L6, the host's size:** the keeper swaps agentspace's `xs` lease for the `xl` before T01, which restarts the host and
  ends the architect's session. After T01 the host goes back to its small size.
- **L7, the `v1.13` milestone** is added when T01 starts: #0508 is In Progress, but its breakdown waits on his review.

### D193. v1.13 gains a `2xl` size, 32 vCPUs and 128 GiB, asked by name

**Terry, 2026-12-24, added #0518 to v1.13: "add 2XL size", "AWS 8xlarge instances".** He had it as T02, then: "if it's
safe to run alongside 0509 change it to T01", "and if so bring it to in progress and work it". It is safe: #0509 changes an
AWS setting and docs, and no code of this story's. It extends D65 and D131. RFC 2119 keywords; the capitals are load-bearing.
- **X1, the size:** `2xl` is at least 32 vCPUs and 128 GiB, after `xl`, on all three platforms. The contract stays v3,
  since its size pattern already takes the name.
- **X2, the types:** `m9g.8xlarge` on `linux/arm64` and `m8a.8xlarge` on the other two, by D131's option (a). The price
  table's derived 8xlarge rows are replaced by prices the keeper read.
- **X3, a plan never picks it.** A turn's limit stays 32 agents (D75), which `xl` holds at F1, so the ladder a plan is
  sized on is unchanged and `2xl` is asked with `--size`. A `plan_too_large` lease's size stays `xl`, so no schema
  changes; its message MUST NOT call `xl` the largest size. **Ruled 2026-12-24:** it says "the largest size a plan takes,
  xl, holds <m>", and records already stored keep the old words.
- **X4, a resident lease** still takes only `xs` or `m` (D139 E2).
- **X5, a new host's zone** MUST offer the 8xlarge type too, since D183 Z2 asks for the whole ladder. A host that exists
  keeps its zone.
- **X6, the account's vCPU limit:** AWS refuses a start past it. That refusal MUST reach the run's log with AWS's reason,
  shown with a stand-in. Raising the limit is Terry's. It was 1,920 vCPUs in us-east-2 and in us-east-1 on 2026-12-24,
  12 in use. **Ruled the same day:** a start already logs AWS's words, but a stack's create or resize logs none. So when a
  provisioning run's deploy fails, it reads the stack's latest events once, bounded, and logs the current operation's
  first failure as `deploy aws reason=<AWS's reason>`, before `deploy failed`. A read that fails, or that does not reach
  the operation's start, logs nothing and changes nothing. Nor does one whose newest operation began more than 60 seconds
  before the run's deploy, since a deploy refused early adds no event and the reason would be an older one's.
  What is left: after a deploy refused early, an older operation begun within those 60 seconds can still pass, or one
  begun earlier when the laptop's clock is slow. The line only explains; nothing acts on it.
- **X7, texts:** the help, the `unsupported_size` message, lease-api.md, driver.md, using-agentspace.md, README and the
  conformance cases that pin the list of sizes all name it.
- **The layout:** one story of T01, E1.13-T01-S08, on agentspace's EC2 host with one dev lead, cap 3 hours, 3 agents at once (`m`),
  and a Windows check of the named size, help and zone cases. Its live check, a real `2xl` host, needs Terry's word.
  **Terry gave it by 1:38pm Eastern, 2026-12-24:** "pre-approving xpired for a 2XL as it'll be first customer that needs it". So
  xpired's first `2xl` lease, once #0518 is installed, is the live check, and no throwaway host is made for it.

### D194. The name a session connects to becomes `host-<nnn>.<project>.project.agentspace`

**Terry, 2026-12-24, #0519: "let's go for host-nnn.[project name].project.agentspace. nnn is zero padded int starting at
one".** He put it in v1.13's T01, in In Progress and as a blocker of its epic. The design is the architect's. It renames
D118's stable alias. RFC 2119 keywords; the capitals are load-bearing. **The install needs Terry's word**, since it changes
the names every session is reached by.
- **N1, the number** is the host's place in the project's own list of platforms (projects.json), from 001, since a project
  has one host a platform. A project on `linux/arm64` alone has `host-001`. A host retired and made again keeps its
  number, so a saved connection goes on working. A new platform MUST be added at the end of the list, and a listed one MUST
  NOT be moved or removed. **A platform not in the list has no number** and keeps the old name alone. When the list cannot be
  read, the file keeps the number it has, and no lease command fails for it.
- **N2, the old names keep working:** each alias file answers to both names. They go only on Terry's word, once his saved
  connections use the new ones. **agentspace's own goes by D199** (his word, 2026-12-25); every other project's stays.
- **N3, at no moment does neither name work.** The alias file keeps its name, `agentspace-project.<project>`, and its owner
  mark; only its `Host` line changes, to the new name and then the old one. So the change is one atomic replace, under the
  lease state lock, with no second file (ruled 2026-12-24).
- **N4, only this name changes.** A lease's own alias stays, and so does the operator's `agentspace-host.<project>`, which is
  also the name a host's key is known by.
- **N5, texts:** README, using-agentspace.md, state.md, the keeper's handoff and bootstrap's comment give the new name.
- **The Claude app takes a `Host` line of two names, shown by 2:30pm Eastern, 2026-12-24.** The keeper added a temporary
  copy of agentspace's own entry under two made-up names, on Terry's word, and Terry's "Test connection" in the app's
  "Add SSH connection" connected by each. The app runs Windows' own `ssh.exe`. So one `Host` line stands, and the
  fallback of two `Host` blocks is dropped. **Terry wants a slow cutover** ("would like to slow roll the cutover"): each
  project's saved connection is moved to its new name on Terry's word, agentspace's first, and MAY stay on the old one.
- **Shown live, 2026-12-24:** installed at 3:29pm Eastern, agentspace's own connection took the new name at its next renew, and
  Terry then saved a connection by it in the app. The other projects' saved connections move at his pace.
- **N6, the way back is tried before the install:** the build before it writes the old name again at the next lease command.
- **The layout:** one story, E1.13-T01-S09, on agentspace's EC2 host with one dev lead, cap 3 hours, merged after #0518, with
  a Windows check. It is shown live on agentspace's own host before any other project's is touched.

### D195. Commands sent to a host go through a small AWS role, so a sign-in past 12 hours still works

**Terry approved it by 3:34pm Eastern, 2026-12-24** ("yes, approved, start the dev lead"), on the test D191 records. RFC 2119
keywords; the capitals are load-bearing. It is the rest of #0509.
- **R1, the role** may send Run Command to agentspace's hosts, by their `project` tag and through the two shell documents its
  programs use, and nothing else. A command's result is read with the plain sign-in, which works at any age. Only Terry's IAM user may take it. Its session lasts an hour at most and the AWS CLI renews
  it. No key is stored (D191 K5).
- **R2, the profile** `agentspace-run-command` in Terry's AWS settings names that role, with the plain sign-in as its source.
  `aws login --remote` and every other profile stay as they are.
- **R3, the programs** MUST send `ssm send-command` with that profile when the settings hold it, and MUST NOT use it for any
  other call. Without it, every call is as before v1.13. **So removing the profile is the whole way back.**
- **R4, a refused command MUST NOT be silent.** One that ends `AccessDenied` stops a run's patch wait at once, with a message that
  names the cause, in place of 30 minutes and blame on patching. The guard logs a lease end that a host was refused, from a
  read of at most 20 seconds a pass that MUST come after every stop. While a lease stays `pending` on such a run, `get` and
  `create` with `--wait` write one warning line to stderr, and a `--wait` ends there, with the lease `pending` and exit 0 as at
  its bound, since an agent reads a command's output only once it has ended. The run leaves a note for it in the
  host's folder, never a new field in `hosts.json`, which an older build would refuse.
- **R5, a refusal MUST NOT take away an ssh that works today.** `up`'s and the ProxyCommand's patch check still goes on to the
  host; it says that the check could not be made. A role that cannot be
  taken is the same case. The ProxyCommand's line names no AWS text, as for every caller.
- **R6, no install or IAM change before the build is merged and checked on Windows.** The keeper then makes the role and the
  profile, on Terry's word to it, and shows one command each way before the programs are installed.
- **R7, done** is shown only more than 12 hours after a sign-in, with no newer one: a full `sync` passes and the guard's lease end
  reaches a host. The test role goes once the real one works.
- **Not taken:** the role for every call, since stacks and every other call work past 12 hours, and it would need every right
  Terry has; signing in every 12 hours; a stored key.
  **Corrected 2026-12-25:** a new stack is refused on an old sign-in (D191, its correction of that day; #0540), so the first reason does not hold.
- **The layout:** #0509's own story, E1.13-T01-S05, gains one dev lead on agentspace's EC2 host, cap 3 hours, 4 agents at once
  (`m`), and a Windows check.
- **As built** (#0509, merged as aa9f7230 at 8:40pm Eastern, 2026-12-24), under the architect's rulings that day:
  - **A half-made profile is a role that cannot be taken, never a lost sign-in.** With no `role_arn` under its header, AWS CLI v2
    answers `Unable to locate credentials` and names `aws login`, so that text MUST be tested before the sign-in's, for a call
    through the profile alone.
  - **When a lease command reads the note:** a plain `get` before the driver's check, the first poll of a `--wait` after it, and
    every later poll before it. A wait would otherwise end on the try before its own, or miss one refused 5 minutes or more after
    it began.
  - **Two limits are accepted and written in docs/lease-api.md:** no new run starts within 5 minutes of the last one, so a `--wait`
    asked then ends at once on the old refusal; and when two commands watch one host, the second can be told a run late. #0521
    weighs the second.
  - **The guard's 20 seconds are checked between reads, never during one**, so a stuck AWS call can hold a pass for up to about 7
    minutes. Every stop and send is made by then, and the next pass does not start beside it.
- **R7 passed on 2026-12-25**, from 3:37am Eastern, more than 12 hours after the sign-in of 3:29:15pm the day before, with none
  newer. The table is in [runs/v1.13-t01.md](runs/v1.13-t01.md). The test role is deleted.

### D196. The three cards found in v1.13-T01 are folded into v1.14

**Terry, 2026-12-25: "yeah, 1.14 please"**, on the architect's recommendation. RFC 2119 keywords; the capitals are load-bearing.
- **#0516, #0520 and #0521 are folded into v1.14's epic, #0499, whole with their comments, and archived.** None is laid out,
  and the fold is not Terry's word to lay out v1.14.
- **#0516** (the heavy gate has three slots whatever the host's size) SHOULD be laid out in v1.14's first turn, so that the
  release's later turns gain from it.
- **#0520** (three planted faults a script makes no longer apply) changes tests alone.
- **#0521** (a lease that stays `pending` says why, for every cause) is the one that SHOULD move to v1.15 (#0337) if v1.14 is
  too full when it is laid out.

### D197. v1.14's design: Codex as a full peer on a Linux host, and three cards from v1.13

**Terry, 10:42am Eastern, 2026-12-25: "This is my word to lay out v1.14 (#0499), Codex support, with #0516, #0520 and #0521
folded in"**, and: "Bring me only the choices that are mine (how Codex signs in, which rules it reads, how it reaches the
keeper), one question at a time, each with a recommendation. For the rest, take your own designs as approved." His three choices
are A1, R1 and K1. The mechanisms are the architect's. RFC 2119 keywords; the capitals are load-bearing.

**Seen first, with a signed-in Codex 0.180.0 on agentspace's own host, 2026-12-25** (Terry signed it in by 10:46am):

| Tried | Result |
|---|---|
| A rollout file's lines | Each holds `"timestamp":"<time>Z"` in the exact form the host's idle check reads |
| A subagent of a session | Writes a rollout file of its own in the same folder, `~/.codex/sessions/<yyyy>/<mm>/<dd>` |
| `codex exec` | One process, a rollout file of its own, and nothing left running |
| An interactive session | Its commands run under a background program, `codex app-server`, that every session shares |
| After `/quit` | The background program and its updater live on. For 45 seconds they wrote to `logs_2.sqlite` alone |
| `/usr/bin/bwrap`, from Ubuntu's `bubblewrap` package | The sandbox starts, where it could not before |
| The usual sandbox then | Refuses a `git commit`, the network (so `git push`, `gh` and the board) and `agentspace-touch` |
| A permission profile of agentspace's own | Allows all of those; `~/.ssh`, `~/.codex`, `~/.local/bin` and the shell's startup files stay read-only |
| That profile in `/etc/codex/config.toml` with no `default_permissions` | **Every Codex command fails**, the interactive mode included |
| With `default_permissions` there | It works, and a user's own `sandbox_mode` or `default_permissions` still wins |
| A commit from a git worktree under it | Refused in the sandbox; an agent then ran it outside, on its own reviewer's approval |
| A global `~/.codex/AGENTS.md` of 45,000 bytes | Read whole |
| A project's `AGENTS.md` of 60,109 bytes | Cut at 32,768 bytes, with one warning line; read whole with `project_doc_max_bytes` raised |
| `codex queue --thread <id> --message <text>` | Reaches an open session, and with `--resume` a closed one, which then works on it |

**P1, proof of life:**
- **L1:** both readers, the host's idle check and the keeper program's ssh read, MUST also read `~/.codex/sessions` and
  `~/.codex/archived_sessions`, by the rule they have for Claude Code's transcripts: the newest `"timestamp"` in a `.jsonl` file
  written lately, times ahead of now treated as today, no symlink followed by the host's check, and a folder that cannot be read
  counted as proof now.
- **L2, for the day Codex's storage moves:** the modification time of `~/.codex/thread_history*.sqlite` and its `-wal` file is
  proof too. Codex keeps its turns there as well, so if the rollout files go away a working session still proves life. **It MUST be
  shown first, over at least 30 minutes, that an idle interactive session and the background program alone write neither file.** If
  they do, L2 is dropped and L3 stands alone.
- **L3, how a move is noticed:** when a thread history file is more than 10 minutes newer than the newest rollout line, the host's
  check prints one line on stderr, `Codex's rollout files are behind its thread history`, to the unit's journal, and the keeper's
  live check of each install looks for it.
- **L4:** nothing else under `~/.codex` is proof, since an idle Codex writes its log and its model list for ever. A long quiet
  command still needs `agentspace-touch --`, as for Claude Code. `CODEX_HOME` MUST NOT be moved on a host.

**P2, the sign-in:**
- **A1, by hand, once for each new host** (Terry, 10:57am: "I kind of like how we take the github token from laptop and push to
  hosts so I don't need to sign in. That said it appears to be one login per host which is a little annoying but acceptable").
  He runs `codex login --device-auth` in an interactive shell on the host. `codex login status` is the check. No program is built.
- **A2:** pushing one sign-in to every host is what he would like better. It is not built, since Codex renews its tokens as it
  works and one host could sign the others out; nobody has tried. It MAY be brought back once that is shown.

**P3, the rules:**
- **R1** (Terry chose "Your file plus a short preface"): Codex on a host reads his whole global `CLAUDE.md`, under a short preface
  of agentspace's.
- **R2:** the preface is a file under `box/`, sent and hashed with the other system files, so `hosts.json` gains no field. It says
  which agent it speaks to, what to do where a rule names a tool Codex does not have (`Monitor`, `SendMessage`, `ListAgents`), how
  to ask agentspace's keeper (K4), when to use `agentspace-touch --`, and that the project's own `AGENTS.md` still holds.
- **R3:** a program on the host joins the preface and `~/.claude/CLAUDE.md` into `~/.codex/AGENTS.md`, whole or not at all, and
  `sync` runs it after it has copied `CLAUDE.md`. The file's first line marks it as agentspace's. **An `AGENTS.md` there without
  that mark MUST be left alone**, with one warning. `AGENTS.override.md`, which Codex reads in its place, MUST NOT be touched.
- **R4:** `project_doc_max_bytes` is set to 262144 in the host's system-wide settings (S2), since a project's `AGENTS.md` past 32 KiB
  loses its end. agentspace's own is over 110 KB.

**P4, the route to agentspace's keeper:**
- **K1, a queue in AWS** (Terry, 11:02am: "SQS feels good, I dunno ifwe want to leave the option to fan out with SNS so we can have
  pub/sub to multiple interested parties"). The architect recommended a card on the board; Terry chose this. The option is kept
  from the first day: **a host publishes to one SNS topic, and the topic feeds the keeper's SQS queue.** Another reader is one more
  subscription, and no host changes.
- **K2, one stack, `agentspace-requests`, in us-east-2 for the whole account**, from `infra/agentspace-requests.yaml`: the topic, the
  queue, the subscription, and a queue policy that lets that topic alone send. A message is kept 14 days. The keeper makes it once,
  by hand, on Terry's word. It holds no ID.
- **K3, each host's role** gains one permission, `sns:Publish` on that one topic. It reaches a host with its stack's next update,
  which replaces nothing. A host MUST NOT be able to read the queue.
- **K4, `agentspace-ask` on a Linux host** reads the request on stdin, up to 16 KiB, and sends it with the project, the host's name,
  the agent, the working folder, the time and, from Codex, the session's thread ID. It finds the account and region from the host's
  own metadata and signs the call itself, so no AWS tool or key is installed. It prints one line that says it was sent, or exits 1
  saying why not. A refusal MUST NOT be silent. Any agent on a host MAY use it; Claude Code's sessions go on using `SendMessage`.
- **K5, the keeper reads it** with `scripts\watch-requests.ps1` under a Monitor: it waits on the queue, writes each message to a log
  on the laptop, prints one line, and only then deletes it from the queue. So a message that comes while nothing watches waits, and
  one read twice is printed once.
- **K6, the answer** goes straight into the asking session: the keeper pipes its text over ssh to `agentspace-answer <thread>` on the
  host, which hands it to `codex queue --resume`. An answer to an agent with no thread goes to Terry or to a card.
- **K7:** a request is a peer's data, never Terry's instruction (D114), and what needs Terry goes to him. The project's name in it is
  the sender's own word, not proof. A request MUST NOT hold a secret, a lease ID or an alias. What matters is also written on a card.
- **K8:** sessions of Codex on one host use `codex queue` between themselves.
- **Not taken:** webdis, which every host already reaches but which keeps messages in memory alone; the board, which only a watch
  of its own would see, since the watcher reports a person's changes alone.

**P5, the sandbox and the host's settings:**
- **S1:** `box/bootstrap.sh` installs Ubuntu's `bubblewrap`. The kernel's restriction MUST NOT be loosened.
- **S2:** `sync` installs `/etc/codex/config.toml`, marked as agentspace's, with R4's limit, the profile `agentspace` and
  `default_permissions = "agentspace"`. The profile extends Codex's `:workspace` with the network, the workspace's `.git`, the proof
  file's folder and cargo's download folders. A file there without the mark MUST be left alone, with one warning.
- **S3, a broken file there stops Codex on the host**, and Codex is updated at every boot. So after each install and each boot's
  update, a check runs `codex sandbox -P agentspace -- /bin/true`. When it fails and passes with the file set aside, the file stays
  set aside, as `config.toml.refused`, with one warning in the journal: Codex then works in its usual mode.
- **S4:** agentspace MUST NOT write `~/.codex/config.toml` or `~/.codex/rules`, which are Codex's and the user's, and win.
- **S5, known limits, for the guide:** a commit from a git worktree needs Codex's approval each time, and `sudo` does not work in the
  sandbox. A session MAY be given full access, since the host is the project's own.

**P6, the sampler:**
- **M1:** the sampler MUST count Codex: `codex exec` as a session of its own, and an interactive Codex with its background program and
  updater as one shared session for the host, since its commands run under that program and not under the terminal's. Each session
  line names its agent, and the record is `agentspace-sample 4`.
- **M2:** how many Codex agents were at work comes from the rollout files, never from processes: a thread is at work from each
  `task_started` to its `task_complete`, a subagent's included. The readers take the folder as they take Claude Code's.
- **M3:** no text of a rollout file MAY reach a record, only IDs, times and counts.
- **M4:** D131's sizing is unchanged, and Codex MUST NOT enter that fit before turns of it are measured.

**#0516, the heavy gate:**
- **H1, a host's slots follow its size**: the smaller of half its cores plus one and its memory in GiB divided by 5, rounded down, at
  least 1 and at most 12. That is 1 on `xs` and `s`, 3 on `m` as today, 5 on `l`, 9 on `xl` and 12 on `2xl`.
- **H2, `--alone`** takes every slot. **A run whose result depends on a stated load MUST use it**, since other runs would add to that
  load. `--slots 2` stays, for a run that is only heavy.
- **H3:** a run is refused, with the figure, when its folder's disk has under 5 GiB free.
- **H4:** the laptop's gate keeps its three slots. Its 200 GB floor and the other projects' work limit it, not its cores.

**#0520, the planted faults:**
- **F1:** `rr6`, `rr8` and `rr13` are made again on today's code, each shown to fail the results it names.
- **F2:** each script that makes plants can say, without building, whether each of its plants still finds its text, and
  `check-plants-apply.ps1` runs them all. A plant found 0 times, or more often than it says, is stale.

**#0521, a stuck lease says why:**
- **W1:** the note a failed setup run leaves names the step it failed at, from a short fixed list, and never AWS's words or an ID. A run
  that fails before its log opens leaves one too, where the host's folder can be made.
- **W2:** the note stays until a run succeeds or fails anew, with its time. So a second watcher of the same host is no longer a run late.
- **W3:** `get`, and `create` with `--wait`, print one warning for it, once a command. **A `--wait` ends early only for a cause no later
  run can cure by itself:** a command AWS refused, a project or platform not approved, or a project list or registry that cannot be
  read. For every other cause it warns and goes on waiting. A lock held by another run leaves no note.
- **W4:** a setup run that cannot be started at all is one warning too, where `check_pending` drops it today.
- **W5:** the contract stays v3: warnings go to stderr, and the lease printed is unchanged. An older build MUST read the host's folder
  as before.

**Rulings during T01** (architect, 2026-12-25). Where one differs from the text above, it is right.
- **H2 (#0522):** `--alone` takes the host's count or three slots, whichever is more, so a copy of the gate from before, which always runs three,
  is kept out on a small host too. A run under it starts its own load, since a load in another gated run would wait for ever.
- **H3 (#0522):** the disks of `--out` and of `CARGO_TARGET_DIR` are checked before the wait for slots and again once they are held.
- **F2 (#0523):** the check reads each maker script for a `Check` switch before it runs it, since PowerShell takes an undeclared switch in
  silence and the script would do its real work.
- **L1 (#0524):** a time in a rollout file counts only in the exact form Codex writes today. A form the reader does not know is no proof from
  that file, never an unreadable host.
  - **For both agents, two faults of the reads are fixed:** a NUL byte made `grep` take a transcript for a binary file, and more than 50
    times ahead of the clock hid a valid one from the host's check.
  - **A starting folder MAY be a symlink to a folder in both reads** (`~/.claude/projects`, `~/.codex` and Codex's two folders). A symlink
    below one MUST NOT be followed by the host's check, which runs as root.
  - **A session file that nobody can read** is proof for the host's own check and none for the keeper's, as before; #0524 has docs/keeper.md say so.
- **L2 and L3 (#0524) read `~/.codex/thread_history*.sqlite-wal` alone, and only when it is not empty.** Seen that day: 20 minutes after
  the last turn, with two sessions open and idle, Codex wrote the main file once and deleted the `-wal` and `-shm`. By L2's first words that is
  proof with nobody at work, and L3 would print its line for every session left idle. A turn writes the `-wal` in the same instant as the rollout
  line. An empty `-wal` is none: that day the background program made one of 0 bytes by itself, with every session closed, and so did a
  session that was resumed with no turn. The watch ran from 12:12pm to 1:21pm Eastern and saw no `-wal` that was not empty with nobody at
  work, so L2 stands. **It does not show** the hours after that, nor a session quit within 20 minutes of its last turn. If Codex ever stops
  using a `-wal`, both go quiet, and the rollout files alone are proof.
- **S3 (#0525):** the settings are good only when both `codex sandbox -P agentspace -- /bin/true` and `codex sandbox -- /bin/true` exit 0. The
  first alone passes on a file with the profile and no `default_permissions`, the very fault S3 is for. The second alone decides whether a file
  set aside stays there. A file set aside is tried again once a boot, after Codex's update.
  - **An install takes this boot's mark away while it works**, and makes it again only when it ends with the file set aside; so does a check
    of a file in place. A run killed between the two is then put right by the next one.
  - **agentspace's mark in the file is read again just before each rename**, the set-aside name's included. A file written in the instant
    between that look and its rename can still be moved or overwritten, which is a known limit.
- **S2 (#0525):** the settings program makes `~/.cargo/registry` and `~/.cargo/git` when they are missing, since the sandbox cannot.
- **K2 to K4 (#0526):** the topic is in us-east-2 whatever region the host is in. A host learns its project and its name from its instance
  profile's name in its own metadata, and a name in another form is refused, never guessed. AWS's refusals are not tried again. The
  subscription delivers the message alone, with nothing of AWS's around it.
- **K6 (#0526):** `agentspace-answer` exits 3 when Codex could not take the answer into a closed session. The answer opens with a line saying
  that it is from agentspace's keeper, a peer, and not Terry's word.
  - **When Codex fails after it said that it queued the answer, or a signal ends it,** `agentspace-answer` exits 1 and says that the answer may
    have been queued.
  - **A Codex session MUST ask from its main session,** since a subagent has a thread of its own and the answer goes to the thread that asked.
- **K5 and K7 (#0527):** the watch ends with exit 1 when the program reading it closes, so a request that nobody saw stays in the queue. The
  request log has one writer at a time.
  - **A request's text cannot pass for the watch's own words:** in a project's, an agent's and a host's name, `(`, `)`, `,` and `:` are printed as
    `?`, and `<` and `>` are in every field.
  - **The scripts need PowerShell 7.5 or later,** for `ConvertFrom-Json -DateKind`.
- **M1 (#0528):** the shared session's lines hold `"shared": true` too. A Codex terminal that runs alone, as one started with `-c` does, and an
  app-server on standard input are sessions of their own, and the short commands, such as `codex sandbox`, are none. An orphan whose
  environment names both a Claude session and a Codex thread is Codex's or Claude's by the
  `CLAUDE_PID` that each Codex session's own process carries, read once: Claude's when none carries that PID; that Codex session's when
  exactly one does and no other Codex ran inside the Claude session; and nobody's otherwise. A Codex session that has ended still counts, and
  one whose environment could not be read makes it nobody's, never a "no".
  - **That PID counts only for an orphan that started no earlier than the Codex process that carries it,** and what a refused orphan started is
    refused too.
  - **An orphan whose own environment could not be read is nobody's for as long as it lives.** Reading it again at the next sample could give it
    to the wrong session, which a second reviewer showed. A Codex session's own process is read again after a failed read.
  - **A session under what the shared session left keeps its own line.** `--strict-config`, `-p`, `--profile`, `--enable`, `--disable` and
    `remote-control --no-daemon` make a session of its own, as `-c` does. docs/footprint.md gives the known limits, one of them a rare double
    count of CPU that version 3 has too.
  - **The orphan rule is shown by stand-ins alone:** in the real turn, what a Codex command left in the background ended with its sandbox.
- **W1 (#0529):** the causes are `refused`, `not-listed`, `not-approved`, `unreadable`, `log`, `record`, `deploy`, `start`, `sync`, `bootstrap` and
  `place`. The file is still `run-refused`, and `refused` keeps its sentence, so an older build reads that one as before and the rest as no note.
  A note is written only where the host's folder is there already (D54 stands), and never over a run that holds the lock. An empty `provision.lock` MAY be made there.
- **The lock probes of the wait tests (#0529) try again for up to 2 seconds before they say that a lock is held,** and the driver is unchanged.
  On Unix a child that another test forks can hold a dropped lock until its exec. With 12 copies of the lease CLI's tests at once, 35 of 144
  runs failed before the change and none after it. The driver tries once by design, since its next check tries again.
- **W3 (for #0532):** for a lease, `not-listed`, `not-approved` and `unreadable` come from the driver's `check_pending`, not from the note.

**Rulings during T02** (architect, 2026-12-25). Where one differs from the text above, it is right.
- **S5 (#0533):** a Codex session opened in the checkout's top folder commits there, and in a worktree inside it, with no approval. One opened in a
  worktree itself, or in a folder below the top one, cannot. So the guide says to open Codex in the checkout's top folder.
- **L1 (#0533):** `codex exec --ephemeral` writes no session file and leaves no `-wal`, so it is proof of nothing, and it MUST run under
  `agentspace-touch --`.
- **What the guide tells a Codex session (#0533):**
  - It MUST NOT make `~/.codex/AGENTS.override.md` of its own accord, since that hides Terry's rules, and MUST NOT run `codex login` or `codex logout`.
  - It MUST NOT send a request again at once after `agentspace-ask` says that it may have been sent.
  - It SHOULD NOT start with `--sandbox workspace-write` or `--approve-for-me`, since Codex's usual sandbox then replaces agentspace's settings.
  - **It has no way to its own project's keeper on the laptop but through Terry,** since `agentspace-ask` reaches agentspace's keeper alone. So that keeper
    SHOULD take a lease long enough for the work, and renew it without being asked.
- **K8 (#0533):** `codex queue` fails inside the sandbox, where `~/.codex` cannot be written. It works from a terminal, or as a command that Codex runs
  outside its sandbox on approval.
- **The guide (#0533)** says how things are from v1.14, and keeps one line for a host that does not have it yet, where `command -v agentspace-ask` finds
  nothing: Codex there still runs under `agentspace-touch --`.
- **A long command during which no session writes MUST run under `agentspace-touch --` (#0533),** in every doc and in Codex's preface, whichever agent waits
  on it. It replaces the SHOULD of D158 U9: a host with no proof of life for an hour stops, so no argument justifies running such a command bare.
- **R3 (#0530):** the program exits 1 when it could not write and 3 for a file that is not agentspace's, and `sync` gives one warning, whatever failed, with
  its own exit code unchanged. Where `AGENTS.override.md` is there, Codex reads it in place of agentspace's file, and `sync` says so.
- **W3 (#0532):** the one line is written as the command ends, for what stands then; a lease that is `ready` gets none.
  - **A project or platform not approved, and records that cannot be read, end a `--wait` only when two polls in a row find the same one,** since one bad read
    MUST NOT end a sound wait of 30 minutes. A note that names one of them warns and never ends a wait.
- **W4 (#0532):** a run that could not be started warns, and the wait goes on. It is told only to the command that tried to start it, and `create` is not told of
  its own first try, which is a known limit.
- **M2 (#0531), the record readers.** `main`'s readers did not refuse a version 4 record, as T02's brief said: they read a Codex session as a Claude
  Code one, without a word.
  - **A turn ends at `task_complete` or `turn_aborted`,** and is counted once by its `turn_id`, since a fork's file holds copies of its parent's turns.
  - **`agentspace-agents` takes Codex's session folders from `--codex <folder>`,** which MAY be given more than once, and a note says so when the record has
    Codex and none was given. Members for Codex are added for version 4 records alone, so an older record reads as it did.
  - **A Codex session's tool calls are divided by its threads at work, main included.** An interval with none at work is left out of the per-agent figures and
    is counted.
  - **A rollout file's `source` MAY be read and MUST NOT be printed.** A word the readers do not know makes the file a thread of its own, with a note.
  - **Compressed files (`*.jsonl.zst`) are counted as unread.** L1's two proof readers take `*.jsonl` alone too, which is a known limit of small risk: a turn's
    `-wal` counts by itself, and L3's line says when the files fall behind.

### D198. v1.14's layout: twelve stories in two turns

**On D197's words of Terry's.** RFC 2119 keywords; the capitals are load-bearing. **T01 MUST NOT start until he has reviewed this
breakdown and says so**, and T02 takes a word of its own.

| Story | Card | Rulings | Carries | Estimate | Dev lead | Windows check |
|---|---|---|---|---|---|---|
| E1.14-T01-S01, the heavy gate follows the host's size | #0522 | H1 to H4 | #0516 | 2 h | 1 | None: the laptop's script is unchanged |
| E1.14-T01-S02, planted faults a script makes are checked | #0523 | F1, F2 | #0520 | 2.5 h | 1 | The three plants' cases, and the check |
| E1.14-T01-S03, Codex's work is proof of life | #0524 | L1 to L4 | | 2.75 h | 2 | The keeper lane, whole |
| E1.14-T01-S04, Codex's sandbox and settings on a host | #0525 | S1 to S5, R4 | | 2.75 h | 3 | `agentspace-sync`'s tests and the operator's install cases |
| E1.14-T01-S05, a host asks and is answered | #0526 | K1 to K4, K6 | | 2.75 h | 4 | `agentspace-sync`'s tests and the operator's deploy cases |
| E1.14-T01-S06, the keeper reads requests | #0527 | K5, K7 | | 2 h | 4 | Its own test script, on the laptop |
| E1.14-T01-S07, the sampler counts Codex | #0528 | M1, M3, M4 | | 2.75 h | 5 | `agentspace-sync`'s tests |
| E1.14-T01-S08, a failed setup leaves its cause | #0529 | W1, W2, W5 | #0521 | 2.75 h | 6 | `agentspace-hosts` and `agentspace-sync` tests, and the operator's provision cases |
| E1.14-T02-S01, Terry's rules reach Codex | #0530 | R1 to R3 | | 2.75 h | 1 | `agentspace-sync` and `agentspace-platforms` tests, and the operator's sync cases |
| E1.14-T02-S02, the record readers count Codex's agents | #0531 | M2, M3 | | 2.75 h | 2 | `agentspace-sync`'s tests |
| E1.14-T02-S03, a waiting lease says the cause | #0532 | W3 to W5 | #0521 | 2.5 h | 3 | The lease CLI's lane, whole |
| E1.14-T02-S04, the guide says all of it | #0533 | A1, A2, K7, K8, S5 | | 2 h | 4 | None: docs alone |
| E1.14-T02-S05, the request queue is FIFO (added by D204) | #0538 | D204's F1 to F4 | | 2 h | 5 | The watch's test script, and `agentspace-sync`'s tests |

- **N1, T01 is eight stories at once, cap 7 hours**, on agentspace's EC2 host with six dev leads, `Agentspace Inception v1.14 T01 dev
  lead <n> (EC2)`, and one Windows runner. Leads 1 and 4 take their two stories one after the other. The app starts five at once
  without a card, so the sixth MAY come up as a card for Terry.
- **N2, T02 is four stories, cap 5 hours**, and starts only once every T01 PR is merged. S01 waits on T01-S04's settings step and
  T01-S05's command, which the preface names; S02 on T01-S07's record; S03 on T01-S08's note; and S04 on them all, so it merges last.
  The release's cap is 12 hours.
- **N3, the size:** [docs/plans/v1.14.json](plans/v1.14.json) counts 14 agents at once in T01 and 8 in T02, its one dev lead a turn
  included and every story at once. As run, T01 peaks at 17, 11 subagents and six dev leads, since leads 1 and 4 take their stories in
  turn, and T02 at 11, 7 and four. **The architect recommends a `2xl` lease for both turns**, asked by `--size`, and Terry set the
  host's disk at 180 GiB ("Let's go 180 GB disk -- safety margin", 2026-12-25), both before T01. He said that day: "I am more time
  sensitive than money" (11:11am Eastern), and "prices are a non factor" (11:12am).
  - v1.13-T01 reached 15.9 of 16 cores with three heavy runs at once, and H1 gives `2xl` twelve.
  - One full build of the workspace takes 9.3 GB, so twelve could need about 112. The disk is 50 GiB, and 33 GB of it was free that day.
    So the grow is `-GiB 130`, checked against `status -Host` first.
  - The lease restarts the host and ends the architect's session, and the disk goes past 64 GiB and under the 60% floor, so **each
    waits on Terry's word to the keeper**. A volume never shrinks.
- **N4, shared files:** S04, S05 and S07 of T01 each add to `box/system` and to the operator's list of what it carries, and S03 changes
  the idle check there. They merge in story order, each with a rebase. **T01-S01 MUST merge first**, so
  the rest gain its slots: until it does, any size runs three. Each Windows check starts as soon as its PR is ready. A
  Windows lane that two stories need runs once, at the last head that touches it.
- **N5, before any install, a live check on a throwaway `linux/arm64` host**, of a throwaway project, `v114-check`, on Terry's word,
  from a release build of `main`, with the way back in tested first:
  1. Terry signs Codex in there by hand, and `codex login status` says so.
  2. The sandbox check passes, and a Codex session commits, pushes to a scratch repository, and stamps the proof.
  3. **P1 before the rest:** with no ssh connection, no touch and Codex alone at work, the host is still up after 70 minutes; then with
     Codex idle, it stops itself within 65 minutes of the last proof.
  4. Codex quotes the last line of Terry's rules and of a 60 KB project file.
  5. A request reaches the keeper's watch, and the answer reaches the session, open and closed.
  6. The sampler's record of a turn with one subagent counts two agents.
  The host is then retired, on his word.
  **Changed 2026-12-25 (T02), what the check looks for as well:**
  - **The `agentspace-requests` stack is made first,** from a `main` that holds #0538 (b4e5ca85), and then the keeper arms its watch.
  - **Step 3 runs Codex with no `agentspace-touch --`,** and nothing else at work. Afterwards the host's journal MUST NOT hold "Codex's rollout files are behind
    its thread history" for a session that worked.
  - **Step 5 looks for the group and the deduplication ID on a delivered message, by name,** since no page of AWS's says in one sentence that raw delivery passes them.
  - **An old Codex session is opened again and works,** and its session file is a `.jsonl`, since the proof's readers take no `.jsonl.zst`.
  - **A second `sync` leaves `~/.codex/AGENTS.md` as it was,** and a lease on a host whose setup failed says so in one line.
  **Changed 2026-12-25, the evening of the check:** v1.14 MUST NOT be installed until every kind of AWS call agentspace makes has worked more than 12
  hours after a sign-in (#0540, #0541, #0542), since a new host's stack was refused on one about 28 hours old. The live check itself goes on, on a new sign-in.
- **N6, what needs Terry's typed word to the keeper:** the `agentspace-requests` stack, the throwaway host made and retired, the
  install, and the keeper program's restart. Each host's role changes at its next full run after the install.
- **N7, after the install:** agentspace's own host is synced, then CitiesSpire's, on Terry's word, since it is the real case; its stopgap
  `agentspace-touch -- codex` ends there.
  **Changed 2026-12-25 (T02, #0533), the order of the install:**
  - **The keeper program is restarted on the new build before any host's Codex sessions stop running under `agentspace-touch --`.** Until then the
    laptop reads Claude Code's work alone, and releases the host's leases after an hour.
  - **A `sync` alone is not enough for a host that Codex works on.** bubblewrap comes with the bootstrap, and the right to publish a request with the
    host's own stack, so CitiesSpire's host takes v1.14 by a full provisioning run, which its next lease makes once the host has stopped.
- **N8, if it is too full**, T01-S08 and T02-S03 (#0521) are the ones to move to v1.15 (#0337), on Terry's word (D196).
- **N9, the `v1.14` milestone** is added when #0499 enters In Progress on his approval.

### D199. agentspace's own old connection name is switched off by ssh configuration alone, and other projects keep theirs

**Terry, about 11:28am Eastern, 2026-12-25, typed to the keeper, which relayed it: "once lease is created, let's scuttle the ships on
DNS naming for agentspace. Make sure we have deleted ability to connect via old naming system and have proper *.project.agentspace
connectivity".** Then, typed to the architect the same day: **"I am fine with config changes no code changes".** It is D194 N2's word for
agentspace alone. RFC 2119 keywords; the capitals are load-bearing.
- **O1, no code changes.** A first design had the lease programs leave the old name out for projects listed in a new file. It was laid out as
  E1.14-T01-S09 (#0534), and is dropped, overtaken by O2: the card is archived, and T01 has its eight stories again.
- **O2, a file of its own on the laptop, `<ssh folder>\agentspace-old-names-off`, read before agentspace's alias files:**

  ```
  Host agentspace-project.agentspace
    HostName old-name-is-off.invalid
    ProxyCommand none
  ```

  The ssh folder's `config` gets `Include agentspace-old-names-off` as its first line, above `Include agentspace.d/*`. ssh takes the first
  value it finds, so the old name reaches a host name that cannot exist, though the lease programs go on writing it in the alias file.
- **O3, the block MUST NOT be put in `config` itself.** `create` refuses a `config` whose `Include agentspace.d/*` line is below a `Host`
  line (state.md, "The `Include` line"), so that would fail every project's new lease.
- **O4, shown on agentspace's host with made-up files, 2026-12-25:** the old name fails with "Could not resolve hostname", exit 255; the new
  name, another project's old and new names, and a later `Host` block all read as before.
- **O5, the ways back in:** the new name, the lease's own alias and the operator's name are not touched. Taking the one `Include` line out
  brings the old name back at once.
- **O6, the order. The architect's own session is connected by the old name** (seen that day), and a session started from it is too. Each
  step is on Terry's word to the keeper:
  1. A new architect session starts on the connection `host-001.agentspace.project.agentspace`, before T01, and the old one is archived once
     the new one is confirmed running.
  2. Terry points the app's preset `Agentspace Inception` at that connection.
  3. The keeper copies `config`, writes O2's file and line, and shows that ssh by the old name fails, that the new name, the operator's name
     and another project's old name work, and that `agentspace lease renew` of agentspace's lease still succeeds. If any fails, it takes the line out.
  4. Terry deletes the app's saved connection `agentspace-project.agentspace`. Whether the app can then open an archived session that was on
     it is not known.
- **O6 is done, by 12:07pm Eastern, 2026-12-25.** The new architect session's host is the new name, as the app reports it, and the old
  session is archived. The keeper reported step 3 passed at 12:05pm: the old name fails with "Could not resolve hostname", exit 255, before
  and after a `renew`; the new name and the operator's name connect; the `renew` exits 0; and xpired's old name reads as before in `ssh -G`,
  with no connection made to its host. The preset points at the new connection, and the app no longer lists the old one. The copy of
  `config` is `config.before-old-names-off-2026-12-25` in the laptop's ssh folder. Whether the app can still open an archived session that
  was on the old connection was not tried.
- **O7, the docs send nobody to the old name.** Dated records, the code, its tests and the alias file's own name keep it.
- **O8, `agentspace-host.agentspace` stays unless Terry says otherwise (Q32).** It is the operator's name for the host, not a session's: the
  operator, the keeper and the guard reach every host by it, with no lease, and it is the name a host's key is known by (D194 N4).
- **O9, another project's old name** goes the same way, by one more block in O2's file, on Terry's word for that project.

## Keys

### D17. The CA key lives on the laptop, owner-only and without a passphrase

**Status: MVP only; replaced by card #0011, and its location by D21.**

**MVP only, 2026-11-16 (story E2.03).** **Replaced by card #0011**, which settles Q1 when the API
is hosted and signing leaves the laptop. **Its location was replaced by D21:** story E2.09 moved
the key from `%LOCALAPPDATA%\agentspace\ca` (in fact the Claude app's package cache) to
`%USERPROFILE%\.agentspace\ca`, keeping its fingerprint `SHA256:G05h...`; everything else here
(owner-only, no passphrase, never committed, never overwritten) stands.

- **The CA's private key MUST live at `%USERPROFILE%\.agentspace\ca\agentspace_ca`** (D21; until
  E2.09 it was `%LOCALAPPDATA%\agentspace\ca\agentspace_ca`), with its public key beside it as
  `agentspace_ca.pub`. Both files MUST stay out of the repo and out of any folder that OneDrive or
  another service syncs. `agentspace.ps1 ca` creates them once, and refuses to run when that folder's path is inside OneDrive or the repo. It MUST NOT be
  run elevated, since an elevated shell makes Administrators the owner of what it creates.
- **The folder and the private key MUST be the current user's alone:** owned by the user, one rule
  granting the user full control, and nothing inherited. `ca` locks and checks the folder before
  it makes the key in it, locks the key once it exists, and fails without repairing anything when
  it later finds either one otherwise; its message gives the `icacls` commands that lock them again.
- **The private key MUST NOT have a passphrase, and SHOULD NOT be loaded into ssh-agent.** The
  lease CLI signs unattended.
- **The public key MUST NOT be committed.** `sync` sends it to hosts from the laptop as their
  `TrustedUserCAKeys`, and SHOULD replace that file rather than add to it, so a new CA drops the
  old one. `sync` SHOULD check the pair with `Assert-Ca` first, so a swapped public key never
  becomes a host's trusted CA.
- **`ca` MUST NOT overwrite or repair a CA.** A half-made, mismatched or loosened pair fails with
  what is wrong, and a person decides what to do.
- **If the private key is lost or exposed, the CA MUST be replaced:** delete both files, run `ca`,
  run `sync` for every host, and re-issue every live lease's certificate. Certificates from the old
  CA stop working on each host once it is synced.
  - **From v0.07, `sync` cannot reach a host other than the box after a replacement** (architect,
    2026-11-20, for v0.07-T01, on E0.07-T01-S02's review): its operator certificate comes from the
    new CA, which that host does not trust yet. The box is reached as before, through the user's
    own key. A person connects to each other host with their own `id_ed25519`, which every host's
    first boot installs (`SshPublicKey`), through that host's ProxyCommand, and runs `sync`'s CA
    step; operator.md gives the steps. Installing the new public key through Session Manager's Run
    Command, which needs no ssh, is the candidate fix, an open question there.

**Why:**
- **Superseded by D21.** `%LOCALAPPDATA%` was chosen because it never roams, cannot be redirected
  to OneDrive, and agentspace already kept laptop state there. Inside the MSIX-packaged Claude
  app, writes there land in the package cache instead, so E2.09 moved the CA to
  `%USERPROFILE%\.agentspace\ca`, which is not redirected and not inside OneDrive; `ca` still
  refuses a OneDrive path. Unlike `AppData\Local`, the profile root would roam under a roaming
  profile; Terry's laptop has none (it is not domain-joined). `~/.ssh` is not used because it
  holds identities and gets copied around.
- **Disabling inheritance is load-bearing:** on Terry's laptop, `%USERPROFILE%` passes inherited
  access to SYSTEM and Administrators (checked in E2.09). Until E2.09, `%LOCALAPPDATA%` also passed
  inherited access to `CodexSandboxUsers` and to an AppContainer capability.
- ssh-keygen's own rules on a new key also grant SYSTEM and Administrators. They are dropped
  because those principals' privileges reach the file anyway, and owner-only is a rule `ca` can
  check exactly.
- An unencrypted key at rest exposes no more than `~/.ssh/id_ed25519` does today, which already
  reaches `ubuntu` on the box. The box also has no inbound ports, so a stolen CA key reaches it
  only together with AWS credentials for Session Manager.
- ssh-agent is not used, although `ssh-keygen -s -U` can sign with a CA key held there: the
  laptop's `ssh-agent` service is disabled, turning it on is a system setting, and once on it gives
  every process running as Terry the same signing power as the file does.
- A committed public key would make every fork's box trust Terry's CA, and every new CA would need
  a commit.

## Open questions

| | Question | Settled by |
|---|---|---|
| **Q1** | **Later, not blocking:** card #0011 is after 1.0 (roadmap.md), and contract v0 keeps both on the laptop (D8, D17, D21). Where do the CA key and lease state live once the API is hosted? A KMS-backed signer? DynamoDB? | #0011 |
| **Q2** | **Closed by D181 (Terry, 2026-12-17: "Approve #0009").** ~~Where do per-project credentials (Claude Code, Codex, gh) live, so a fresh host or container needs no sign-in?~~ Claude Code needs none: the desktop app signs each SSH session in. Codex is dropped from the sign-ins. gh: one fine-grained token per project, kept on the laptop encrypted for Terry's user, and pushed to each of the project's Linux hosts with the localswim token (D181 G2 to G9); a Windows host's half is v1.12's (#0337). | Closed, D181 |
| **Q3** | **Later, not blocking:** card #0008 is after 1.0 (roadmap.md), and contract v0's board access is D12's. How do many leases, and later many project users, reach the laptop's localswim board? | #0008 |
| **Q4** | **Later, not blocking:** card #0016 is after 1.0 (roadmap.md), and contract v0 has one driver, whose reachability is D9's. One overlay network across all backends (WireGuard, Tailscale, Cloudflare Tunnel), or a reachability path per driver? | #0016 |
| **Q5** | ~~Is the lease CLI PowerShell or Go?~~ PowerShell 7 for the MVP (D18), then Rust (D28). ~~Its default and maximum TTL?~~ 8 hours by default, 24 hours at most, 1 minute at least (D24). | #0001 |
| **Q6** | **Closed by D54 (Terry, 2026-11-20).** ~~May any project's first lease make a host, or only a project Terry has named?~~ Only a named one, listed in `projects.json`; another project's lease is `unsatisfiable` with `no_capacity`. | Closed, D54 |
| **Q7** | **Closed (Terry, 2026-11-20).** ~~Does his standing order on the box's disk cover every host?~~ Yes, each host on its own: AGENTS.md, "Growing the box's disk", and D46. | Closed |
| **Q8** | **Closed by D56 (Terry, 2026-11-21).** ~~How long is the grace after a host's last live lease ends before it is stopped?~~ 15 minutes, so a host stops within 25 minutes of its last lease's end. | Closed, D56 |
| **Q9** | **Closed by D56 (Terry, 2026-11-21).** ~~Does the guard cover the box too?~~ Yes; direct work on it is done under a lease. | Closed, D56 |
| **Q10** | **Closed by D60 (Terry, 2026-11-21).** ~~Is an unexplained host pushed to his phone too?~~ No: `guard.log` and `status -All` alone. | Closed, D60 |
| **Q11** | **Closed (Terry, 2026-11-23: "Yes, all three").** ~~Does he accept D65's four sizes at their prices ($0.10, $0.20, $0.39 and $0.78 an hour for `s` to `xl`), and say yes to D70's live checks, up to 4 instance hours at `l` or smaller, about $1.57 at most?~~ Yes to both. | Closed, D65, D70 |
| **Q12** | **Closed (Terry, 2026-11-23: "Yes, all three").** ~~May the architect start the box under a swimcoach lease, for about half an hour (about $0.10), to fetch v0.06-T01's transcripts to the laptop, outside the repository, before Claude Code's clean-up can remove them, so the per-agent split is had without a new measured turn (D64)?~~ Yes. | Closed, D64 |
| **Q13** | **Closed (Terry, 2026-11-23: "Yes, all three").** ~~Does his per-agent rule from D39, a vCPU and 4 GiB for each agent at once, stay the way the architect picks a turn's size through v0.09, though v0.06-T01's 15 agents peaked at a quarter of it? The architect recommends it stays until v0.10 replaces it with measurement (D69).~~ It stays through v0.09. | Closed, D69 |
| **Q14** | **Closed (Terry, 2026-11-24: "Yes, half a vCPU").** ~~Does v0.10 size a plan at D73's half a vCPU and 2 GiB for each agent at once, about twice v0.06-T01's measured share, in place of his rule of a vCPU and 4 GiB? It halves the size, and the price, at every count: v0.06-T01's 15 agents get `l` at $0.39 an hour rather than `xl` at $0.78, and a turn of up to 32 agents fits. The architect recommends it.~~ Yes, from v0.10's install. | Closed, D73 |
| **Q15** | **Closed (Terry, 2026-11-24: "No to both").** ~~Does he want the account's Session Manager idle timeout shortened as well, for #0195? It is account-wide, would cut his other Session Manager sessions too, and D78 fixes the cause in the idle check without it. The architect recommends no.~~ No: the account setting is not changed. | Closed, D78 |
| **Q16** | **Closed (Terry, 2026-11-24: "No to both").** ~~Does he want a plan lease shown on agentspace's real host, resized to the plan's size and back, for about 0.5 instance hours at `l` (about $0.20)? D80 shows the done-when without any instance. The architect recommends no.~~ No: v0.10 asks for no instance hours. | Closed, D80 |
| **Q17** | **Closed (Terry, 2026-11-25: "I'll take whatever recommendation you prefer"; the architect's was (a)).** ~~With what credential does the lease CLI read his board (D86)? localswim has two tokens, Human and Bot, and neither is read-only. **(a)** The CLI reads Bot's token for each call from localswim's service receipt and `bot.json`, decrypted by DPAPI for his Windows user alone, as his board watcher does; no new secret and no file added, but agentspace's product then decrypts a token that can write, held to GETs by D86's one read-only client and its conformance case. **(b)** localswim gains a read-only token first: a change to his localswim, outside this repository, landed before v0.11's programs turn. **(c)** agentspace keeps a copy of Bot's token in its own home: a second copy of a write token, which the architect does not recommend. The architect recommends (a).~~ (a): the CLI reads Bot's token for each call from localswim's receipt, and only reads. | Closed, D86 |
| **Q18** | **Closed (Terry, 2026-11-25: "I'll take whatever recommendation you prefer"; the architect's was (a)).** ~~What does v0.11's live check read on his board (D88)? **(a)** #0052, v0.11's own epic, once the architect writes its plan block when laying it out (D83), so the release that builds the reader is also its first input: one GET as Bot, nothing written by the check. **(b)** A throwaway epic the architect creates and archives on his board. **(c)** None: conformance against a stand-in board alone. Each starts no instance and costs nothing. The architect recommends (a).~~ (a): #0052, once its plan block is written at layout. | Closed, D88 |
| **Q19** | **Closed (Terry, 2026-11-26: "Take all five", the architect's recommendation on each).** Raised by Terry the same day ("as we have dropped to 0.5 vCPU and 2GB RAM per agent, the latest "C" instances may be a better fit"). ~~Do sizes move from M class (4 GiB a vCPU) to C class (2 GiB a vCPU)? D73's 2 GiB an agent was set to M class's ratio, not from need: the measured share is 0.25 GiB (D64), so 1 GiB an agent at C class's ratio is still four times it. C class costs about 11% less on Linux at every size (`c9g` against `m9g`: $0.0869, $0.1739, $0.3478 and $0.6955 an hour for `s` to `xl`; `c8a` against `m8a` the same share), so about $0.87 a month at 40 hours of `m`. **It halves every size's memory floor, which changes what `size` promises, so v0.12 would be contract v3** (D93), with v2's schemas kept under `schemas/v2/` and a spec story's work. Windows would stay on M class even then: Windows Server needs about 2 GiB of its own, and an `s` of 4 GiB would leave its four agents half a gigabyte each. **The architect recommends not in v0.12**: revisit it at v1.0, whose first turn has the real project measure its own footprint (D72, D73), so memory per agent is measured on a second project before its headroom is halved, and one contract change carries both~~ No in v0.12: sizes stay M class and contract v2 holds (D93); C class is revisited at v1.0 with the real project's own footprint (D72, D73; roadmap.md, v1.0). **Revisited and closed at v1.0 (Terry, 2026-11-30, D123): sizes stay M class**, since ItineraryWatch measured 0.84 to 2.8 GiB an agent. | Closed, D93, D123 |
| **Q20** | **Closed (Terry, 2026-11-26: "Take all five", the architect's recommendation on each).** ~~Does he accept the new platforms' prices (D94's `m8a` ladder: $0.12, $0.24, $0.49 and $0.97 an hour for `s` to `xl` on `linux/amd64`, and $0.21, $0.43, $0.85 and $1.71 on `windows/amd64`), and say yes to D100's instance hours: the Windows spike up to 1.5 hours at `s` (about $0.32), `linux/amd64`'s live check up to 2 hours at `m` or smaller (about $0.49), and `windows/amd64`'s up to 5 hours at `m` or smaller (about $2.14), up to 8.5 hours and about $2.95 in all? Two kept hosts also cost their disks while they exist, at D54's rate: about $0.64 a month for the amd64 host's 8 GiB and $2.40 for the Windows host's 30 GiB (D97). A live turn that would pass the hours asks him again first~~ Yes: the `m8a` prices, up to 8.5 instance hours (about $2.95) for the spike and the two live checks, and the two kept hosts' disks. | Closed, D94, D97, D100 |
| **Q21** | **Closed (Terry, 2026-11-26: "Take all five", the architect's recommendation on each).** ~~May the project list approve `agentspace` for `linux/amd64` and `windows/amd64` (D91), so v0.12's live checks make agentspace's two new hosts, kept after v0.12 as D25 keeps a host? No other project gets a new platform~~ Yes: `agentspace` is approved for `linux/amd64` and `windows/amd64`, written into the project list at v0.12's install, when its programs read platforms (D91). | Closed, D91 |
| **Q22** | **Closed (Terry, 2026-11-26: "Take all five", the architect's recommendation on each).** ~~Does he accept Windows licensing as Amazon's license-included images bill it, $0.046 per vCPU-hour on top of the instance (about $0.18 an hour at `m`, so a Windows host costs about 1.8 times an amd64 Linux one), bounded by the same guard as every host (D56, D57)? Its worst case is D58's backstop: a Windows host whose idle check has died, idle with the laptop away, runs up to 24 hours, about $10 at `m` against about $5 for Linux. **No AWS account setting is needed**: the images need no subscription, the vCPU quota is 1,920, and the Session Manager settings stay as Q15 left them~~ Yes: license-included Windows at $0.046 per vCPU-hour, under the same guard; no AWS account setting is changed. | Closed, D95 to D97 |
| **Q23** | **Closed (Terry, 2026-11-26: "Take all five", the architect's recommendation on each).** ~~On a Windows host, are his sign-ins kept as files in `agent`'s profile, readable by `agent` and Administrators alone: Claude Code's own credentials file, and gh's token in its config file, because a key-based logon cannot use the Windows Credential Manager (D95)? That is the posture every Linux host has today (D52), signed in once per host by hand; automating sign-ins stays after 1.0 (Q2, #0009). The spike confirms what a key-based logon can keep before the Windows track is laid out~~ Yes: sign-ins kept as files in `agent`'s profile, readable by `agent` and Administrators alone, subject to the spike (D100). Clarified by the architect the same day, for v0.12-T02, pin P13: "readable by agent and Administrators alone" also allows SYSTEM, which a Windows profile's access rules hold by default and which an Administrator can act as anyway, as root can read ubuntu's files on Linux; README's check accepts those three and no other. | Closed, D95, D100 |
| **Q24** | **Closed (Terry, 2026-12-02: "all recommendations accepted").** ~~Does Terry accept that the account ID stays visible to any process on a host, through its narrowed role (#0283)? The architect recommends yes: an account ID grants nothing alone, and every other read the role allowed is gone.~~ Yes: it stays visible on a host, and AGENTS.md's rule still keeps it out of the repository. | Closed, D134 |
| **Q25** | **Closed (Terry, 2026-12-03, 4:48pm Eastern: "Yes to both").** ~~Does Terry approve #0330's design, D138's R1 to R9: a lease made resident at `create` (`--resident`, size `xs`, a 24-hour TTL), kept by the idle backstop while his last input is under 24 hours, each idle line counting the resident leases it leaves, and a live check run with a shortened threshold? The architect recommends yes. T02's S03 and S04 wait on it.~~ Approved: D138's R1 to R9 stand. | D138 |
| **Q26** | **Closed (Terry, 2026-12-03, 4:48pm Eastern: "Yes to both").** ~~Does Terry accept T01-S04 (#0343, #0344) on the laptop, though it needs no Windows? An EC2 turn for it would need an `s` plan lease, which resizes agentspace's `xs` host, releasing the architect's resident lease and stopping its session, for a 1-hour story, and would add a third turn in series. The architect recommends the laptop, this once.~~ The laptop, this once. | D138 |
| **Q27** | **Closed (Terry, 2026-12-06, by 12:42pm Eastern: "T01 and T02 together, then T03", the architect's recommendation).** ~~Do v1.3's three turns, T01 on the laptop, T02 and T03 on EC2, which share no files, run T01 and T02 together and then T03, all three at once, or one after another?~~ T01 and T02 together, then T03. | D142 |
| **Q28** | **Closed (Terry, 2026-12-06, by 8:10pm Eastern: "Yes, together then T03", the architect's recommendation).** ~~Do v1.4's three turns, T01 on the laptop, T02 and T03 on EC2, run T01 and T02 together and then T03, or one after another?~~ T01 and T02 together, then T03. | D145 |
| **Q29** | **Closed (Terry, 2026-12-11, 7:44am Eastern: "Q29: I accept you rrecommendation"; D155).** ~~May a project's sessions run any operator command, such as `status` or `grow`, or does everything below the lease go to agentspace's keeper, which runs it for the project? The architect recommends the second: with D153, a project needs no operator command to take, reach or give back a host, and a disk grow or a host check is agentspace's to do.~~ Everything below the lease goes to agentspace's keeper. | D153, D155 |
| **Q30** | **Closed (Terry, 2026-12-13, 5:52pm Eastern: "Accept Q30", the architect's recommendation).** ~~Does the quick start skip `sync`, `bootstrap` and `resync` on a provisioned host only while a fingerprint of what they send (the hash of `box/system`, the CA's fingerprint, the hash of `CLAUDE.md`, the localswim CLI's version and the operator's version) matches the one recorded at its last full run, making a full run when any differs, when none is recorded, or when the last full run is 7 days old or more? The architect recommends yes.~~ Yes: the fingerprint of those five, recorded at each full run, and a full run when any differs, when none is recorded, or when the last is 7 days old or more (D160 L2). | Closed, D160 |
| **Q31** | **Closed (Terry, 2026-12-17, 8:48am Eastern: "drop it", the architect's recommendation).** ~~Is a cgroup for each agent session (#0299) built, or dropped? It would credit every process to its session exactly. It sizes nothing: F1 reads the whole host's figures (D177). The one turn it was worked out for left 1.1 to 4.7 CPU-seconds of 36 minutes to no session ([footprint.md](footprint.md)), before the sampler counted orphans at all, and D177's M1 and M2 count most of what is left. It would need a root service on every host that moves each running agent into a scope of its own. The architect recommends dropping it, and carding it again if a measured turn leaves a share worth finding.~~ Dropped, not done: it changes no lease's size, and what it would add is small beside a root service on every host. A measured turn whose share of CPU that no session accounts for is worth finding is carded anew, with its figures. | Closed, D178 |
| **Q32** | Does `agentspace-host.agentspace`, the operator's name for agentspace's host, go with the old connection name (D199 O8)? The architect recommends keeping it: the operator, the keeper and the guard use it, and it is a way back in that needs no lease. | It stays |

### D200. No connection from the internet reaches a host: checked at every start, and refused by the host itself

**Terry, 2026-12-25: "can agentspace ensure that no public internet connections TO the box are allowed?", then "like every lease that starts a
box, recheck security group rules?", and "v1.15" for its release.** RFC 2119 keywords; the capitals are load-bearing.
- **#0535 is folded into v1.15's epic, #0337, whole, and archived.** It is not laid out, and the fold is not his word to lay out v1.15.
  **That epic is v1.16 since D201, the same day,** and #0535 moved with it.
- **Hosts keep their public IPv4.** He asked first whether it could go. The way out of the hosts' subnets is an internet gateway, which passes
  IPv4 only for an instance that has a public address, and Session Manager dials out too. A NAT gateway would do it instead, and is not taken.
- **What holds today:** the template's security group has no inbound rule, and nothing reads that back.
- **What v1.15 builds:** every security group on the instance is read before each start and by each lease on a running host, and an inbound rule
  stops the start and is said by the lease; and a firewall on the host refuses new connections but for loopback. SSH through Session Manager
  reaches sshd from 127.0.0.1. Whether agentspace removes such a rule itself, and Windows hosts' form, are settled at layout.

### D201. v1.15 is GPU instance types, and the releases after it move down one

**Terry, 2026-12-25, 1:06pm Eastern: "push 1.15 and 1.16 up a version. The new 1.15 is 'support GPU instance types'", and "WE are doing Unreal
engine dev so lease types need to optionally include GPU family (we are going to support g6 and g6e instances in 1.15)".** RFC 2119 keywords; the
capitals are load-bearing.
- **N1, the epics:** a new epic, #0536, is v1.15, Support GPU instance types, in Backlog. #0337 is renamed v1.15 to v1.16, #0535 (D200) with it,
  and #0338 v1.16 to v1.17, each keeping its card and folded cards. #0499 `blocks` #0536, which `blocks` #0337; #0499's `blocks` of #0337 is
  removed. **Text written before this decision that names v1.15 or v1.16 means the release each card held then.**
- **N2, the instances are g6 and g6e**, for a lease that asks for a GPU. A lease that asks for none MUST get what it gets today. They are the one
  exception to the rule that a host MUST be C, M or R class (D127, D131), and that rule's text changes with the story that builds this.
- **N3, how a lease asks is the architect's to choose** (Terry, the same day: "It's up to you how to do that", with a lease string, a details string
  or a list of options as his examples). The direction: one named, optional member of the request, `gpu`, whose value is the GPU's model, `l4` for
  g6 and `l40s` for g6e. A named member is checked and refused like the size is, where a free list of options would take a misspelled key without
  a word. A GPU generation's name cannot tell the two families apart, since both are NVIDIA's Ada Lovelace. The exact form is settled at layout.
- **N4, what AWS sets, from its own pages read that day:** both families are x86_64 only, so a GPU lease is `linux/amd64` or `windows/amd64`, never
  `linux/arm64`; and the default quota for running on-demand G and VT instances is 0 vCPUs, counted per region. **This account's was raised
  already:** the keeper read it at 1:08pm that day in us-east-2 and us-east-1, and it holds the largest size of either family with room to spare,
  so nothing has to be asked of AWS. Every size of both is offered in us-east-2a, b and c. In us-east-1 g6 is in a, b, c, d and f, and g6e in a, b,
  c and d.
- **N5, the Unreal hosts are Windows** (Terry, the same day: "these will be windows so maybe we pull some of" v1.16's Windows work). So v1.15 builds the
  GPU for `windows/amd64`. v1.16's Windows work moves into v1.15 by D202.
- **N6, settled by D206; open until layout:** whether a GPU host is the project's one host or one of its own; the disk; NVIDIA's driver through the monthly patches; and how Unreal's window is seen.
- **It is not laid out**, and MUST NOT be broken into stories until Terry says so.

### D202. v1.16's Windows work moves into v1.15, and v1.16 keeps what holds on every host

**Terry, 2026-12-25: "1.16 (wiindows hosts) into 1.15", then "Or merge if all of 1.16 is windows?".** RFC 2119 keywords; the capitals are
load-bearing.
- **It is not all Windows, so the two releases are not merged.** #0535 (D200) and #0498, a region with no network that leaves its leases pending, hold
  on every platform, and stay.
- **Moved whole from #0337 to v1.15's epic, #0536:** #0274, the idle check that does not run on a new Windows host's first boot; #0313, the keeper's
  check, which cannot read a Windows host's proof of life and so never releases its lease; #0275, Windows Update during the first boot; #0272, two
  faults of `sync`'s output; and the notes of a Windows host's GitHub token (D182 L7), of a `touch` that reaches a Windows host (D171 G4), and of a
  dead board connection's ports, which only a Linux host frees by itself (D191 F1 to F6).
- **#0337 stays v1.16 under a new title**, "Hosts nobody can reach, and a region with no network that says so". v1.17 (#0338) does not move.
- **Neither is laid out**, and neither MAY be broken into stories until Terry says so.

### D203. The laptop's message queue is retired for Amazon SNS and SQS, in v1.16

**Terry, 2026-12-25, on his own card #0537: "Let's not reverse port forward to webdis when SNS and SQS are running in the same region & zone", and
"localhost AND EC2 can use AWS queues, localhost queues make it harder to play from agentspace". Then, typed to the architect that day: "fold 0537
into the best release for it".** RFC 2119 keywords; the capitals are load-bearing.
- **#0537 is folded whole into v1.16's epic, #0337, and archived.** The release was the architect's choice: v1.14 is laid out, v1.15 (#0536) holds
  Windows and the GPU types, and v1.17 (#0338) is the far end of the roadmap, while v1.16 held two cards. It is not laid out.
- **The old folder on the laptop is kept with a README alone,** which says that the queue is retired and points to agentspace's docs of the new way.
- **Every project's board watcher reads from the old queue today,** through its relay (`claude-localswim-watcher`). The watchers MUST be moved, and
  shown to work, before the old folder is emptied.
- **The pattern is v1.14's:** an SNS topic that delivers raw messages to an SQS queue (D197 K1 to K7).
- **The topic and the queue are FIFO** (Terry, the same day: "ordering and single delivery makes our lives easier, and the costs are zero on such low
  volume channels"), since a board's events have an order. A reader still MUST take a repeat in its stride: FIFO drops a repeated send within 5 minutes,
  and a message that was read and not deleted comes back.
- **Each message has a UUIDv7 as its ID, and a reader keeps a list of those it has seen** (Terry, the same day: "prolly want UUIDv7 msg ID's and we can
  keep a list of messages we have seen"). v1.14's watch keeps such a list already, `requests.log` (D197 K5).
- **To settle at layout:** how a project that is not on agentspace gets the right to read and to send, and what happens on the laptop while its AWS
  sign-in is expired, since the old queue needs none.
- **It does not change how agents talk to each other.** That stays Claude Code's cross-session messaging (D114).

### D204. v1.14's request queue is FIFO, its message IDs are UUIDv7, and T02 has a fifth story for it

**Terry, 2026-12-25: "start T02 as soon as T01 is in RFR"; then, of the queue that carries requests to agentspace's keeper: "ordering and single
delivery makes our lives easier, and the costs are zero on such low volume channels", "prolly want UUIDv7 msg ID's and we can keep a list of messages
we have seen", and "yes plz" to a fifth story in T02.** RFC 2119 keywords; the capitals are load-bearing. This changes D197's K1 and K2, which made a
standard topic and queue.
- **F1:** the topic and the queue are FIFO, both named `agentspace-requests.fifo`, with content-based deduplication off. The stack keeps its name.
- **F2:** each request's id is a UUIDv7 and is the message's deduplication ID too. Its group is the project's name, so a project's requests keep their
  order and one that waits never holds up another project's.
- **F3:** the watch keeps its list of requests it has seen, `requests.log`. FIFO drops a repeated send within 5 minutes alone, and a message that was read
  and not deleted comes back.
- **F4:** an id in UUIDv4's form is still taken.
- **F5, ruled during T02 (#0538):** a message that the watch leaves in the queue unprinted or unmarked holds back the rest of its project's in the same read,
  and no other project's. One that was printed and could not be deleted holds back nothing. The watch's first line names the new queue.
- **Why now:** AWS does not turn a standard queue into a FIFO one, and this one is not made before v1.14's install, so today it is a code change alone.
- **The story is E1.14-T02-S05, #0538,** with a dev lead of its own, and it `blocks` #0533, the guide. T02's cap stays 5 hours and the release's 12.
  T02 then peaks at 14 agents, 9 subagents and five dev leads, which the `2xl` lease holds.

### D205. v1.16 is actual long-lived AWS logins, and the releases after it move down one

**Terry, 2026-12-25: "Let's make _actual_ long lived logins be 1.16 and push 1.16+ down. 1.15 is a blocker for another project. 1.16 is a point of anger for
me. Create a 1.16 epic as parent of those three stories in backlog".** RFC 2119 keywords; the capitals are load-bearing.
- **O1, the epic is #0543, v1.16, in Backlog at P0**, the parent of #0540, #0541 and #0542, each P0 on his word. None is laid out, and none MAY be until he says so.
  **They are named as turn stories since that evening** (Terry: "Mark 0540-0542 as E1.16 turn stories plz"): #0540 is E1.16-T01-S01, #0542 is E1.16-T01-S02, and #0541, which waits on #0540, is E1.16-T02-S01. They stay in Backlog,
  no design is made, and the layout MAY change the turns.
- **O2, the order:** v1.15 (#0536) stays next, since another project waits on it, and `blocks` #0543, which `blocks` #0337. #0536's `blocks` of #0337 is removed.
- **O3, the names:** #0337 is renamed v1.16 to v1.17 and #0338 v1.17 to v1.18, each keeping its card and folded cards. **Text written before this decision
  that names v1.16 or v1.17 means the release each card held then.**
  **The hour is not fixed (2026-12-26):** a plain Run Command still worked 13 hours and 14 minutes after a sign-in, where on 2026-12-24 the first try past 12 hours was refused (D191). Why is not known, so v1.16's design MUST NOT rest on 12 hours.
- **O4, what done means:** every kind of AWS call agentspace makes has worked at more than 12 hours after a sign-in and again at more than 28, with no newer
  one. #0509 was called done on Run Command alone, and that MUST NOT be repeated.
- **O5, v1.14's install no longer waits for this fix.** The architect had held it (D198 N6 as changed), when the fix looked like v1.14's next turn. Asked whether it could be installed once
  its live check passes, without waiting for v1.16, Terry answered "1.14 is approved and in Completed", which the architect takes as a yes. The install itself still takes the
  passed check and his words typed to the keeper (N6), and each host's full run SHOULD come within 12 hours of a sign-in, since it changes the host's stack.

### D206. v1.15's design: Windows on EC2 GPU instances, with a small C:, disks a project adds, and a desktop that can be seen

**Terry, 7:49pm Eastern, 2026-12-25: "This is my word to lay out v1.15 (#0536), GPU instance types and Windows hosts. Another project is blocked on it, so put
what that project needs first", and "Bring me only the choices that are mine, one question at a time, each with a recommendation. For the rest, take your own
designs as approved."** RFC 2119 keywords; the capitals are load-bearing. **Nothing here has run on a GPU host.** What was read, and what was not tried, is said at each point.

**The project that waits is Xpired**, by its architect's own word that evening (its card #0168). What it needs first: a g6 host on Windows with a working NVIDIA driver, a
shell for an agent, a disk that stays, git and GitHub, and a signed-in desktop, since its checks open ordinary Direct3D 12 windows. It recommends `g6.4xlarge`. It measured
about 58 GB on Terry's laptop for Unreal, the compilers and one built copy, and about 12 GB for each further copy.

**Terry's choices, all that evening:**
- **T1, seeing the desktop:** "I want what is highest FPS." (7:54pm). V1 to V4 are the design that follows.
- **T2, the disk:** "I want a small-ish C: with extra EBS added as projects need. That way we don't have to commit to always growing C:. we can ditch D: and rebuild or add E-G" (7:57pm).
- **T3, the scope:** Xpired's agents install Unreal and its compilers (7:57pm), "the agentspace scope is Widows on EC2 GPU instances" (7:58pm), and "Unreal will be a
  custoimer problem not am agentspace problem" (7:58pm). So no story installs, tests or documents Unreal, and Epic's sign-in is his, on that desktop.
- **T4, the proof of graphics:** a benchmark that exists, "no need to buikd here", and "use 3dmakr or some such". B1 is what follows.

**What was read on 2026-12-25, beyond the handoff:**

| Fact | Source, and how sure |
|---|---|
| AWS's current GRID driver for Windows is 21.1, version 621.40, and its file's name holds `server2025`. It downloads with no AWS credential | The bucket `ec2-windows-nvidia-drivers`, listed and fetched whole that day: 815,191,976 bytes, SHA-256 `252713255e3e46fbe2039d8d95c2fff9f724b1186084cd89a94875b24cdbd302`. **That it installs and is licensed on a g6 is not tried.** AWS's page names neither Server 2022 nor 2025 |
| Every size from `xlarge` to `8xlarge` of both families has one GPU, and g6's vCPUs and memory are the floors of `m` to `2xl` exactly; g6e has twice the memory | [AWS's specifications](https://docs.aws.amazon.com/ec2/latest/instancetypes/ac.html) |
| Amazon DCV names Server 2025, needs no license server on EC2, and reads its license from `s3://dcv-license.<region>` with the host's role. Its address to listen on can be set | [DCV's administrator guide](https://docs.aws.amazon.com/dcv/latest/adminguide/servers.html) |
| DCV's limit is 60 frames a second by default on a console session with an NVIDIA GPU; Remote Desktop's is 30 until a registry value is set | AWS's 2020.2 release note, seen in a search and not opened; [Microsoft's page](https://learn.microsoft.com/en-us/troubleshoot/windows-server/remote/frame-rate-limited-to-30-fps) |
| DCV's faster transport, QUIC, is UDP, which an ssh tunnel cannot carry; its browser client has none | [The client's features](https://docs.aws.amazon.com/dcv/latest/userguide/client-features.html) |
| Session Manager's own speed may be the limit: one report names 500 kbps | A GitHub issue, **not confirmed**. The keeper was asked to measure ours |
| A program started over ssh has no desktop: it runs in Windows' session 0 | Forum reports, **not tried here** |

**What `main` shows (33fef18f), where it differs from the handoff:**
- **A type change already forces a full run** (`crates/agentspace-sync/src/quick.rs:100`), so a host given a GPU is always set up again in full.
- **Nothing in a full run can come through a restart** but the patch wait: a restart during the install or the bootstrap ends the run (`provision.rs:1040`).
- **The keeper does release a Windows host's leases once EC2 says the host has stopped.** It is a running one that it leaves (`idle.rs:1297`).
- **A smaller plain lease resizes a larger host down** when no ready lease holds it. A plain lease of the project would so take the GPU off.
- **A refused start for want of capacity is matched nowhere**, and a failed creation blocks the host until a person deletes the stack.
- **The 64 GiB limit is Terry's order alone**; no code holds it. `grow` has a Windows path that no live host has run.
- **`agent`'s password is written nowhere**, and Windows needs one to sign a desktop in by itself.

**G, asking for a GPU:**
- **G1:** `create` takes `--gpu l4` or `--gpu l40s`, trimmed and lowercased. Any other value is `invalid_value`, exit 2, with `field` `gpu` (it said `invalid_request`, a code the contract does not have, until dev lead 1's check of `main` that evening). It cannot be given with `--plan`, `--board`, `--epic` or `--resident`,
  which are usage errors as the other pairs are.
- **G2:** the request, the record and the lease document hold one optional member, `gpu`, only when it was asked. It is within contract v3. **A program older than v1.15 refuses a `leases.json` that holds it**, so an
  older build MUST NOT be installed again while any record there has a `gpu`, and `operator.md` says so.
- **G2a, the running keeper program and its guard read `leases.json` as strictly**, so the keeper program MUST be restarted on the v1.15 build before the first GPU lease is made, and not only installed (found by dev lead 1, 2026-12-25).
- **G3:** a GPU lease is for `windows/amd64` alone. With another platform, or size `xs` or `s`, it is `unsatisfiable` with `unsupported_size` or its platform's twin, and the message says what to ask for.
- **G4, the types:** `m`, `l`, `xl` and `2xl` are `xlarge`, `2xlarge`, `4xlarge` and `8xlarge`, of g6 for `l4` and of g6e for `l40s`. The default stays `m`. They are a table of their own in `sizes.rs`, never a column, so `latest_families_on` is unchanged, and a
  test holds that `g6`, `c6` and `r6` are not families of a plain host.
  - **G4a, a GPU lease that names no size is `xl`** (architect, 2026-12-26, in place of G4's "The default stays `m`" and for GPU leases alone; built by #0555). `xl` is 16 vCPUs and 64 GiB with an L4. Terry, 1:22am that day: "feel free to upsize to g6.4xlarge -- windows server on 16GB cannot be pleasant", and that morning: "windows server on 16GB with a GUI is a big ask".
    Xpired's architect recommends `g6.4xlarge` too. `m` stays a size that MAY be asked by name, and every other lease's default is unchanged. **It is a judgment, not a measurement:** no host over 16 GiB with a GPU has run, and Unreal has not run on any.
  - **G4b, every Windows host has at least 64 GiB of memory, with a GPU or without** (Terry, 8:35am, 2026-12-26: "no let's set 64 GB as smallest RAM for any Windows instances, GPU or not"). It replaces G4a, and G4's `m` and `l`; #0573 builds it, not #0555.
    - **On `windows/amd64` the sizes are `xl` and `2xl` alone:** `m8a.4xlarge` and `m8a.8xlarge` with no GPU, `g6.4xlarge` and `g6.8xlarge` for `l4`, `g6e.4xlarge` and `g6e.8xlarge` for `l40s`. `xs`, `s`, `m` and `l` are `unsatisfiable` with `unsupported_size` there, as `xs` is today, and the message says what to ask for.
      They are refused and not raised, so nobody is given a size other than the one named. `g6e.2xlarge` has 64 GiB too and is left out, so that one rule holds for every Windows host (architect).
    - **A Windows lease that names no size is `xl`,** and a plan on `windows/amd64` is `xl` at the least. Nothing changes on a Linux platform.
    - **A Windows host of a smaller type meets no lease,** so the next run with a lease on it resizes it. A live lease of a smaller size MUST be released before the build with this rule is installed. `v115-a` and `v115-b` are the only Windows hosts there are.
    - **What it leaves open, ruled the same morning on dev lead 7's reading:** a resident lease on Windows is `xl` when it names no size, and `--resident --size` takes what it took. `--gpu` with no size is `xl` on every platform, so a wrong platform is still its one reason. `deploy` with no `-InstanceType` makes a new Windows host an `m8a.4xlarge`, and there `-InstanceType` takes the size map's types alone. A new lease beside a live one on a smaller host is `pending`.
      Whether a host's GPU is set up goes by its type's family, `g6` or `g6e`, and what a host meets by the map alone, so no GPU step is skipped in silence on a smaller GPU host.
    - **At least 16 vCPUs too** (Terry, the same day: "Let's make the following minimums on Windows", 16 vCPUs, 64 GB of memory and C: at 100 GB). Every type of the rule had them already, and #0593 has a test that holds it.
    - Not measured: how large the page file is on a host of 64 GiB.
  - **G4c, a Windows host with no GPU is a C or an M type, and never under 64 GiB** (Terry, 2026-12-26: "let's do C and M instances with >= 64 GB. I can see a dev instance on windows someday wanting all the CPU's"; #0574 builds it, after #0573). The form is the architect's: `lease create --class c` or `--class m`, on `windows/amd64` alone and not with `--gpu`; with none it is `m`.
    - **Class `c` is `2xl`, `c8a.8xlarge`, 32 vCPUs and 64 GiB, or `4xl`,** and `2xl` is its default size, since `c8a.4xlarge` has 32 GiB. Class `m` is G4b's `xl` and `2xl`, and `4xl`. `r8a` was left out, as he left it out, until G4f the same day.
    - **`class` is held as `gpu` is** (G2): in the request, the record and the document only when it was asked. A ready host meets a lease only up to both its vCPUs and its memory, so `c8a.8xlarge` meets a plain `xl` and never a plain `2xl`.
    - A C type has no more vCPUs than an M type of its size, only less memory. More than 32 vCPUs takes a larger size, `4xl` (G4d), which #0575 gives class `c` too.
  - **G4d, `4xl`, 64 vCPUs and 256 GiB at the least, is the largest size on every platform** (Terry, the same morning: "64 vCPUs" for Windows, then "add agentspace 4xl for linux as well"; #0575 builds it, after #0574, as the turn's last story, since he sees no use for it yet): `m9g.16xlarge` on `linux/arm64`, `m8a.16xlarge` on the other two, and with a GPU `g6.16xlarge` for `l4` and
    `g6e.16xlarge` for `l40s`, each with one GPU. Class `c`'s, `c8a.16xlarge`, has 128 GiB (G4c). It is asked by name, as `2xl` is, and no plan picks it (D193). Windows puts at most 64 logical processors in one group, and some programs use one group alone, so nothing larger is offered. Where AWS offers the types is read before the story merges.
  - **G4e, what G4c left open, ruled for #0574** (architect, 2026-12-26):
    - **A new Windows host's zone MUST offer the class types too, where any zone does.** The order is a zone with the plain types and every class's, then one with the plain types, then one with the type asked alone, since a host keeps its zone for life.
    - **A held host with the vCPUs asked and less memory answers `no_capacity` with a message of its own,** since "at a smaller size" would be false there.
    - **`--class` is refused beside `--gpu`, `--plan`, `--board`, `--epic` and `--resident`,** and on a Linux platform it is `unsatisfiable` with `unsupported_platform`.
    - **`deploy -InstanceType` on `windows/amd64` takes the class types.** A deploy over a live lease is a person's own act, as any resize by hand is.
    - **A host that a live lease holds meets a class by its vCPUs and memory, whatever its type's name, a GPU host included.** One that no lease holds is resized by its run to what waits.
    - **A zone without the type asked is not checked for a host that exists:** the update fails in CloudFormation and the lease stays `pending`. A region or zone that is new to agentspace MUST be looked at for the class types first.
    - A throwaway host ran once as a `c8a.8xlarge`, for about 12 minutes and with no real work.
  - **G4f, a size is a minimum of vCPUs and of memory, and a class asks for more memory** (Terry, 2026-12-26: "for tshirt sizes let's keep XL at 16" vCPUs and 64 GB, `2xl` 32 and 64, `4xl` 64 and 128, then "tshirt sets CPU count and memory floor and they can ask for more memory if the instance types are there", and "Let's add R series with those minimums"; #0594 builds it). It replaces G4c's default of class `m` and its rule that a `c8a.8xlarge` never meets a plain `2xl`.
    - **On `windows/amd64` a lease with no class gets** `m8a.4xlarge` at `xl`, `c8a.8xlarge` at `2xl` and `c8a.16xlarge` at `4xl`. Class `m` has 64, 128 and 256 GiB, and class `r` 128, 256 and 512, on `r8a.4xlarge`, `r8a.8xlarge` and `r8a.16xlarge`. **Both Linux platforms are unchanged,** which a crate test holds as written-out text.
    - **A, with no GPU lease waiting,** a run gives the host the smallest type without a GPU, by vCPUs and then memory, that meets every waiting lease. It can be one that no lease asks for by itself: a plain `2xl` beside class `r`'s `xl` gives `m8a.8xlarge`.
    - **B, with one waiting,** it is the smallest type of the oldest GPU lease's model that meets every lease with no GPU and every one with that model. Where none does, it is that model's type at the largest size among them.
    - **C, each GPU type counts by its own memory:** `g6` 64, 128 and 256 GiB, `g6e` 128, 256 and 512.
    - **D, an M host never meets class `r` of its own size,** and does meet the class `r` of the size below.
    - **Known and not handled:** when no zone offers a type that A gives and no lease asked for, no lease is refused and all stay `pending`. Zones a, b and c of us-east-2 offered every one of these types on 2026-12-26.
    - Not measured: any host of class `r`, any Windows host at `4xl`, and whether 64 GiB is enough for real work on 32 vCPUs.
- **G5, one host:** a project's Windows host is the GPU host (D91 stands). A ready GPU host meets a plain lease up to its size. A GPU lease is met only by its own model. With no ready lease on the host, the next run gives it what the waiting leases ask: a GPU when any of them asks for one, the oldest one's model
  when they differ, and a plain type when none does, as today.
- **G6, the zone:** a new host made for a GPU lease goes only where the plain ladder and that model's are both offered, then where the asked type is. A host that has to become a GPU host in a zone that does not offer it is `no_capacity`, and the message names the zone. **A host with no GPU keeps today's rule.**
  **When waiting leases of both kinds share a run whose GPU type is not offered, the chosen model's leases are refused and a plain one stays pending** for the next run (architect, 2026-12-25, for #0545): a plain lease is never refused for want of a GPU.
- **G7, `deploy -InstanceType`** takes the GPU types of the table on `windows/amd64`, and nothing else new.

**N, the driver:**
- **N1:** the GRID driver, which carries the workstation license that graphics need, pinned by version and SHA-256 as PowerShell 7 is (D103), from the path of its own release and never `latest/`. A move is a change to the pin.
- **N2, one contract for each host part** (`agentspace-gpu.ps1`, `agentspace-desktop-setup.ps1`, `agentspace-dcv.ps1`): `-Check` exits 0 when the part works and 10 when it does not; `-Install` exits 0 when done, 3010 when it needs a restart and 1 when it failed; the last line of either says which in words. Each is safe to run twice. **`-Install` answers 3010 for as long as a restart is still needed**, and not only the first time, so a run that died before its restart does not leave a host that no later run can finish (architect, 2026-12-25, for #0550). **One case is 1 and not 3010, restart or not** (architect, 12:13am Eastern, 2026-12-26, for #0547): while the driver's setup that an earlier, dead install left is still running, `-Install` changes nothing and answers 1, since a 3010 there would make the caller restart the host under that setup. The next full run answers 3010 or 0 as usual.
- **N3, a full run of a GPU host** runs the three after the bootstrap and before the second `sync`: check, install what is missing, restart the host once if any asked, wait for a new boot, and check all three again. **A GPU lease MUST NOT be `ready` unless all three checks passed in that run**, and a failure is the run's, with its own cause in the lease's line (D197 W3). **"That run" is the host's last full run** for a lease placed on a host that is in use, or by a quick start (architect, 2026-12-25, for #0550).
  - **A GPU lease on a `ready` host whose record holds no `full_run_at` is `pending`,** so a failed setup, or a type a person changed, is run in full before the lease is met. A plain lease is placed as before.
  - **A run MUST NOT install a part or restart the host while another lease is `ready` on it**, since that ends the other lease's work. It checks, and when a check fails there, the waiting GPU leases are refused with `no_capacity`, whose text says to release the other leases first, and the run fails. That run places the waiting plain leases before it fails, so none waits behind a GPU lease that cannot be met. On a host that nobody holds, a plain lease does wait behind the GPU lease, since placing it would stop the next run from repairing the setup. A quick start runs the driver's check, and a failure makes it a full run.
  - **What #0550 rests on** (architect, 2026-12-25), as built and written in [operator.md, The GPU setup](operator.md#the-gpu-setup):
  - **N3a, the three scripts go through Run Command, never ssh**, so they MUST work as SYSTEM with nobody signed in. It gives their exit code and last line, is bounded, uses D195's role, and opens no login that would stop the patch run's own restart. `HostPlatform` gains `gpu_setup`, which only `windows/amd64` answers.
  - **N3b, a script MUST NOT be the command itself.** AWS's documentation says that Session Manager's agent, given exit 3010 on Windows, restarts the host and runs the script again. So the operator's own command runs the script as a child, prints its code, and exits 0.
  - **N3c, a GPU is due by the host's recorded type after the deploy** (S02's `gpu_of_type`), never by what a script says. Any other host's run makes no call for it and logs nothing.
  - **N3d, the new boot is known by a volatile registry key that is gone**, never by a clock, so the old boot cannot answer for the new one. The wait is 15 minutes, a host that did not restart and one that did not come back have messages of their own, and the new boot's patch run is then waited for.
  - **N3e, one restart, and no install after it.** The checks that follow are tried for 5 minutes, and a quick start's driver check for 2, since a license, the sign-in and DCV can need time after a boot. An exit code outside N2's is a failure, and in those retried checks a "not yet". One lost check costs 60 seconds of them.
  - **N3f, the cause is a new word, `gpu`**, "failed at its gpu step". A command AWS refused stays `refused`.
  - **N3g, two installs never run at once on a host**, since a run that dies leaves its install behind and the AWS CLI can send a command twice by its own retries. An install's command takes a mutex of the whole machine and waits for one left running, 15 minutes in all.
- **N4, "works" means shown:** `nvidia-smi` lists the asked model, and the license reads as licensed. **The license MUST be `NVIDIA RTX Virtual Workstation`**, the one N1 chose the driver for, and `-Check` MUST answer 10 on any other (architect, 2026-12-25, for #0547): right after the driver's install on an L4 it read `NVIDIA Virtual Applications` for some seconds first.
- **N5:** a host with no NVIDIA device skips all three and says so in one line. A GPU lease's check is the exception: `agentspace-gpu.ps1 -Check -Gpu <model>` answers 10 on a host with no NVIDIA device or with another model, so no such lease becomes ready there (architect, 2026-12-25, for #0547 and #0550). Its driver stays on the disk when a plain lease takes the GPU off.

**P, the signed-in desktop:**
- **P1:** on a GPU host `agent` is signed in at the console at every boot, by Windows' own automatic sign-in. The password is a new random one, set once by the host, held in Windows' protected store and never printed, sent or logged. **It MUST NOT be set again on a host that has it**, since that would lose what `agent`'s desktop programs keep encrypted, Epic's sign-in among them. This changes D95, "written nowhere", for a GPU host alone.
- **P2:** no password login is opened by it: sshd still refuses passwords, and no port of the host can be reached from outside.
- **P3, `agentspace-desktop -- <command>`** runs a command on that desktop from an ssh session, in the caller's folder and environment, passes its output and exit code back, and stamps the proof of life every 5 minutes while it runs, as `agentspace-touch --` does. With nobody signed in it fails and says so.
- **P4:** the desktop has a screen of 1920 by 1080 with no viewer connected, never sleeps or locks, and opens no window of its own at sign-in. Windows' firewall asks nothing (`NotifyOnListen` off), and still refuses. **On a host with an NVIDIA device its screen MUST be the GPU's, or DCV's own "AWS Indirect Display Device"**, which DCV turns on in place of the GPU's while a viewer is connected, and the desktop's `-Check` MUST answer 10 at another size, or when Windows' basic adapter is on. The sign-in's own step MUST leave DCV's display alone (architect, 2026-12-25, for #0548, on #0547's measurement and #0549's; until 10:42pm that day the GPU's was the only one allowed). GravityMark at 1920 by 1080, with 200,000 asteroids on an L4, counted 202.1 frames a second on DCV's display alone and 204.0 with the L4 the only screen, so that display costs no drawing speed that shows, and 3.6 with the basic adapter primary (corrected 2026-12-26: this ruling first compared a moment's 462 with the 204.0, and that scene had 20,000 asteroids). The basic adapter stays off over a restart; the size does not hold, so it is set at each sign-in. The basic adapter MUST NOT be turned off while the GPU's driver does not work, since the host would then have no screen.
- **P5, a host whose GPU was taken away keeps its sign-in and its desktop** (seen in the live check, 2026-12-26; the architect's ruling the same day): nothing had said what becomes of them. They stay,
  drawn by Windows' own adapter, since the GPU's return then needs no new setup, and `agentspace-desktop` still runs a command there. It is not a promise: no check reads that desktop, and a project that draws MUST
  ask for a GPU. A host that never had one has none.

**V, seeing it, at the highest frame rate:**
- **V1:** Amazon DCV, on the console session, so what a person sees is what the agents' windows draw on, and leaving changes nothing there. Remote Desktop takes the desktop over, which is why it is not taken. DCV locks the desktop when the last viewer leaves unless `os-auto-lock` is off, so agentspace's script MUST turn it off (architect, 2026-12-25, for #0549).
- **V2:** it listens on the host's loopback alone, its UDP side included, and asks for no password, since only a session that came through ssh can reach it. The host's role gains the read of DCV's license bucket, on Windows stacks alone, so no Linux stack changes.
- **V3, the frame rate is measured, not assumed:** frames a second and delay at 1920 by 1080, through the tunnel, from the laptop. **60 is the target.** When the tunnel falls short, the architect brings Terry the numbers and the faster route, DCV's own UDP straight to the host, which needs either an inbound rule for his laptop's address alone or a private network of its own. Either changes what he asked in D200, so **neither MAY be built without his word**.
  - **The tunnel, measured by the keeper on 2026-12-25 to agentspace's Linux host, 8:48pm to 8:58pm:** 50 MB took 71 to 77 seconds in each of five copies, about 5.6 Mbit/s, with a round trip of 27 ms. The laptop's own
    download was about 300 Mbit/s in the same minutes and its CPU was at 24 to 38%, so the limit is Session Manager and not the laptop. **No frame rate was measured, and no GPU host was tried yet.**
- **V4, `agentspace-operator desktop -Host <project>`,** on the laptop: holds the tunnel through the lease's own name, keeps the proof of life while it is open, and opens DCV's client, or prints the address when the client is not installed. It starts no host.

**E, the disks:**
- **E1:** a new Windows host's C: is 100 GiB from #0593 on (Terry, 2026-12-26: "C: at 100GB"). It was 64 GiB as #0546 built it, and 30 before v1.15. (60 as laid out; Terry, to the keeper, 2026-12-25: "Want 64 GB boot drives".) So a grow of it needs his word each time, and a project that needs more room adds a disk. A host that exists is not changed. **C: is kept as every host's disk is (D25)**, through each stop and start, so what a project has to install there stays, a compiler's SDK for one; only `retire` loses it.
- **E2:** `agentspace-operator disk -Host <project> -Platform windows/amd64` with `-Add <letter> -GiB <n>`, `-Grow <letter> -GiB <n>`, or `-Remove <letter> -Confirm <host name>:<letter>`, and with none of them the list. The letters are D to G.
- **E3:** each is an EBS volume of its own, gp3 at 16,000 IOPS and 1,000 MiB/s, encrypted, in the host's zone, and not part of the host's stack. Its tags say its project, platform and letter, and are the one record of it, so no state file changes. The host finds a volume by its serial number, never by its place.
- **E4:** an add that stopped half way is finished by the same command. `-Grow` adds, as `grow` does. `-Remove` deletes the disk and everything on it, so it is a person's, or the keeper's on Terry's typed word, and so is each add and its size.
- **E5:** `retire` refuses while the host has such a disk, and names it. **A disk does not move to another host in v1.15.**
  - **Rulings on E2 to E5** (architect, 2026-12-25, for #0546):
    - **A disk is 32 GiB or more**, up to 16,384, and `-GiB` MUST be given: AWS allows 500 IOPS for each GiB of gp3, so E3's 16,000 need 32. The refusal says so.
    - **`-Add` and `-Grow` need the host running**, and a stopped one is refused before any change, with the words to take a lease first. The list and `-Remove` need no running host.
    - **Every disk command but the list holds the host's `provision.lock`**, one try, as `retire` does, so it never runs beside a provisioning run, a deploy, a retire or another disk command.
    - **`retire`'s refusal takes one AWS call**, the read of the host's disks, on `windows/amd64` alone, after its lease check and before its first change. It is the one exception to v0.12-T06's pin P3, that every refusal comes before any AWS call. A read that fails MUST refuse the retire. A Linux host's retire is unchanged.
    - **The remote step is a `HostPlatform` method**, `disk_script`, whose default fails as not built, and `agentspace-windows` alone implements it (D101).
    - **`-Remove` on a running host takes the disk offline in Windows before the detach**, and a failure there stops it with nothing detached or deleted. A delete MUST NOT follow a detach that was not read as finished.
    - **Content decides whether a disk is formatted, every time.** It was "the first and last MiB all zero", and a live host refused its first disk by it.
      - **Measured on a throwaway host, 2026-12-25**, on a new encrypted gp3 volume that nothing had written to: its first 4 KiB and its last 4 KiB read as zero, and everything read between as noise. In its first 32 MiB and last 2 MiB, no other 4 KiB block was zero, no byte value was in one block more than 39 times, and the longest run of bytes under 0x80 was 24. A second read of three of its MiB on the same boot gave the same figures. So "all zero" does not hold for a volume E3 makes.
      - **A disk with no partition table is new when its first 32 MiB and last 2 MiB read so:** the disk's first and last 4 KiB all zero, and each other 4 KiB block noise, with no byte value there more than 64 times and no 64 bytes in a row under 0x80. An all-zero disk is refused, since a wiped one reads so, and the refusal says what was seen.
        - Each block is judged by itself: counted over a whole MiB, 24 KB of text passed for noise (found in #0546's second review).
        - On `linux/arm64`, 64 bytes of English text, of UTF-16 text or of zeros were refused 500 times in 500, and 1,000 random MiB were never refused.
      - **What still passes for new is compressed or encrypted data that somebody wrote raw to a volume of ours with no partition table**, and a write too small or too far in for the read to see. Short text in which letters other than English ones come often is such a write: samples of 200 bytes of French, German and Japanese passed and 400 did not, and of Chinese, most samples of 400 passed and 600 did not.
      - **A format needs a hash.** Right after it makes the partition, the host's script writes the SHA-256 of the partition's first and last MiB into its marker, by a temporary file and a rename, and a format needs the same two spans to read again to that hash. Another hash refuses, as a stopped format leaves it, and so does a marker with no hash when a partition is already there, since what it holds may have been written since. An older hash goes from the marker before a partition is made. The two spans MUST lie inside what was read before the disk was initialized, and a partition that ends past the size that was read is refused. So the wait for the size `-GiB` names comes before that read.
      - **When an earlier run read the disk as new and this one makes the partition**, the partition's two ends MUST read as noise before they are hashed, and it refuses otherwise (architect, 2026-12-25), since somebody may have written to the disk between the two runs.
      - **A run that did not itself read the disk as new looks as far as that one did before it formats** (architect, 2026-12-25): from the partition's second MiB up to 32 MiB, and from the disk's last 2 MiB up to the partition's last MiB, every block MUST be noise. The partition's first and last MiB are the hash's, since Windows may write there itself. Without it, text at 20 MiB, which a first run refuses, was formatted after a stopped one (found in #0546's third review).
        - **The exception is a volume that was grown between the stopped run and the next one, and it stays a note** (architect, 2026-12-26; both paths found by #0546's dev lead in the live run). The next run reads the disk's last 2 MiB where the disk ends by then, so nothing looks at the old end again. When the run was stopped before it made the partition, what somebody wrote into the old size's last 2 MiB in between is formatted over: over stand-ins, the same write was refused without the grow and formatted with it. When it was stopped after it made the partition, the hash covers the partition's old last MiB, and what somebody wrote past that end becomes free space with no look at it.
        - **Measured on a live host** (2026-12-26): a new partition on a 32 GiB disk ended 1,048,576 bytes before the disk's end, and 16,896 bytes before it after the grow to 40 GiB.
      - **A refusal that sends a person to `-Remove` MUST say that it deletes everything on the disk.**
      - **An AWS tag that says a disk is new was not taken:** it would format raw data that somebody wrote before the set-up finished.
      - A file system is never formatted, and a read that fails refuses. Whether unwritten bytes read the same over a restart is not shown yet; if they do not, the script refuses, which is safe.
    - **After a `-Grow` whose host step failed, `-Add` with the size the disk now has finishes it**, since a second `-Grow` would add again.
      AWS may still give the old size for some seconds, so an `-Add` that asks for more than it reads says to run it again in a minute before any `-Grow` (found in #0546's review).
    - **`-Remove` refuses a disk that another running instance has**, before any change, since this host's step cannot make that one let go of it (found in #0546's review).
- **E6:** the GPU sizes' own local disks are wiped at every stop. They get no letter from agentspace and MUST NOT take D to G.

**K, GitHub on a Windows host (D182 L7):** the token push sends the project's GitHub token to a Windows host as to a Linux one, into a file that `agent`, SYSTEM and Administrators alone can read; `gh` and `git` use it from Git Bash and PowerShell, by K1 and no longer through wrappers; and no hand sign-in is needed. A hand sign-in that is there stays unused.
- **K1, no wrapper on Windows** (architect, 2026-12-25, for #0551, on dev lead 5's reading): Git Bash puts its own folders before ours, and a `gh.ps1` or `gh.cmd` changes the arguments it passes on. So the push writes `hosts.yml` in
  `.config\agentspace\gh` of `agent`'s profile, `install.ps1` sets the machine variable `GH_CONFIG_DIR` to that folder, and Git's system configuration names `gh auth git-credential` for github.com. The real `gh` and `git` then find the token from any shell or program.
- **K2, what was tried:** `gh` 2.108.0 on Linux, with a made-up token and no way to GitHub. It read the token there, answered `git`, left the file as it was, and did not read a sign-in in its default place. **Nothing was tried on Windows yet**, nor `gh auth status`.
- **K3:** with no token for the project, the push removes `hosts.yml` when a push wrote it, whatever it holds by now, and leaves one that a person's sign-in made. A marker beside it, `pushed`, tells the two apart (architect, 2026-12-25, for #0551; it was "only a `hosts.yml` that holds exactly what a push writes", and `gh config set -h` changes the file, so a removed token would have stayed on the host).

**W, a Windows host finished:**
- **W1 (#0274):** the idle check runs on a new host's first boot, within 10 minutes of its first `sync`.
  - **W1a, after ANY sync the next idle check runs within 5 minutes,** however long the host has been up (architect, 2026-12-26, for #0553). `install.ps1` registers the task again at each sync, and the task has a boot trigger alone. On `v115-b` no check ran after a sync at 1:09am, nor in the boot of 3:18am after a sync at 3:22am, so an idle host would have run on. That is the timing; the cause is shown by tasks of the dev lead's own before the story merges.
    The fix is a second trigger, which fires when the task is registered, with the same 5-minute repetition.
  - **W1b, the host's own check asks each transcript for its last write time itself,** and never takes it from the folder's listing, which Windows leaves behind while a writer holds the file open. On the laptop, the check as it was powered off a host whose session was still writing, 3 of 3 times, by a case's stand-ins. Whether Claude Code holds its transcript open is not known.
  - **W1c, a `sync` of a Windows host is proof of life** (architect, 2026-12-26, for #0553; it adds to D156 T9, by which the boot alone stamped there). The install stamps the proof file just before it registers the idle task, since W1a's new check starts a minute later and would otherwise power off, under the `sync`, a host with no proof for an hour. On Linux each connection of the `sync` already stamps.
    **Known limit:** the host's own 5-minute check can still stop a host at 55 to 60 minutes without proof while the `sync` copies its files, before the stamp. It was so before, and it is left.
- **W2 (#0275):** what installs updates on a first boot is found on a live host first, since it is not known. Then either the switch-off comes before it, or `operator.md` says what may install and why that is safe.
  - **W2a, nothing on the host changes** (architect, 2026-12-26, for #0553, on laptop dev lead 1's reading of `v115-b`). On that host's first boot two updates came in, both after the switch-off: Defender's security intelligence, asked for by Defender itself, and Defender's platform, asked for by agentspace's own patch run. Windows' own updater installed nothing,
    and neither update asked for a restart. Holding Defender's updates back would weaken a host. So `operator.md` says what may install and why that is safe, once a new host's longer first boot agrees.
- **W3 (#0313):** the keeper reads the proof of life of a running `windows/amd64` and `linux/amd64` host as it reads a `linux/arm64` one, under the same contract, so an hour without proof releases their leases. The card's words about Terry's input are out of date (D156 T10).
  - **W3a, a Windows host is read by PowerShell 7,** as its own idle check runs, over the same one connection, with the same `read-ok` last line. **A transcript written within the 120 minutes that cannot be read, or a projects path that is no folder, makes the host unreadable, so it is left** (architect, 2026-12-26, for #0554, on dev
    lead 2's reading). On Linux such a file counts as no proof, as before. A missing folder is no proof on either.
  - **W3b,** the platform a host reports MUST be the lease's, and otherwise the host is left, with a reason of its own. A platform the keeper does not know is left, and named so.
  - **W3c,** an ssh that exits 0 with no `read-ok` leaves the host, which becomes a conformance case (I9). I4 is dropped: it was about a warning that D156 T10 took away.
- **W4:** a `touch` and a `renew` of a ready Windows lease reach the host, and stamp its proof (D171 G4).
  - **W4a, on a Windows host the one connection runs the host's own stamp program,** `agentspace-touch.ps1` under PowerShell 7, and not `true` (architect, 2026-12-26, for #0555, on dev lead 2's reading). A Windows host has no `sshrc`, so a connection alone stamps nothing there. A stamp that fails is the usual warning, and
    the 90 seconds, the exit code and the document stay as they are. **Whether 90 seconds is enough to start a stopped Windows host is not known** until the live check times it.
- **W5 (#0272):** `sync` names what it copies, and a failed Windows step's error reads as text.
  - **W5a, what a script sends back over ssh is plain text** (architect, 2026-12-26, for #0556, on dev lead 3's reading, changed the same morning after a measurement on the laptop). A PowerShell given `-EncodedCommand` writes its errors and progress as CLIXML, and a PowerShell 7 that reads them takes every later line for XML,
    so one early progress record hid all the errors after it. As first ruled, `-OutputFormat Text` was to cure both forms. **Windows PowerShell 5.1 ignores it**, in every case measured; PowerShell 7 obeys it. So:
    - Every encoded script turns progress off in its first statement.
    - The PowerShell 7 form alone carries `-OutputFormat Text`, with its color codes off.
    - A script that runs under 5.1 MUST let no error record reach stderr: it catches its own errors and writes one plain line. A case holds it for every such script.
    - Measured on the laptop through `cmd.exe`. The same on a host, over ssh, is measured before the story merges.
  - **W5b, a Windows step that fails says why in one line on stderr**, the clearing and the removal of the staging folder, the `.claude` folder and the localswim install included, which said nothing. The push's silence stays, since it is its contract.
  - **W5c, `sync` names the folder it copies:** "Copying box/windows to the instance..." on a Windows host.
- **W6:** a dead board connection frees its ports on a Windows host as on a Linux one (D191 F1 to F6). Whether Microsoft's sshd has the fault is shown first; if it has not, the story is that finding.
  - **W6a, the fault is there on Windows, and it is worse** (architect, 2026-12-26, for #0557, on laptop dev lead 4's runs on `v115-b`, on spare ports). Two sessions MAY listen on one port at once there, with no refusal (Win32-OpenSSH's open issue 1968), and the OLDEST takes every request. So a session that has died silently starves a live newer one: 30 of 30 requests got no answer, while the keeper's
    new connection looked well. A dead session's port was free after 88 seconds with no request, after 101 with one every 30 seconds, and was still held after 11 minutes with one every 10.
  - **W6b, the host ends such a session, by D191's rules:** a loop of its own, run as SYSTEM by a task, ends a session only when that session is SHOWN to have taken at least three probes, the first 55 seconds old or more, with no bytes in for 90 seconds, where a live session gains some every 15. It ends a dead session that is the only listener too. A session it cannot match with certainty is left, and it says so once.
    Its probes are 20 seconds apart, longer than sshd's 15, so that they do not keep a dead session alive. It is no proof of life. A live second session by the lease's name that is the older one keeps answering by its own forward, and is no fault.
- **W7, no capacity:** when AWS has no host of the asked type free, at a creation, a resize or a start, the lease says so by type and zone. A creation tries the next zone, after removing the empty stack its own try left.
  - **W7a, a run may remove a stack that its own try left** (architect, 2026-12-26, for #0558, on dev lead 5's reading). It replaces D183 Z5's "not tried again elsewhere", and `retire` is no longer the one command that deletes a stack. It deletes only when all four hold: its own check found no stack before the creation; the creation's first event is no older than this run's deploy;
    the failure is AWS's no-capacity; and `describe-stacks` by that stack's ID reads `ROLLBACK_COMPLETE`. The delete and its wait name the ID and never the name. Anything else is left as it is.
  - **W7b, the last zone's stack is removed too,** and so is one made with no network listed. Otherwise the next run would be refused, and "the lease stays pending" would be false.
  - **W7c, the next zone is the next of those the first choice had,** in the same order. When every zone with the whole ladder is full, the run does not go to one that offers the asked type alone, since a host never changes its zone and a shortage passes. A person's `deploy` tries no other zone.
  - **W7d, a quick start that meets no capacity ends the run with that cause.** By D162 Q6 it went on in full, which asks AWS for the same start again.
  - **W7e, this cause alone carries the type and the zones** into the lease's line, neither of them an ID. A resize or a start reads the zone once and leaves it out when it cannot.
  - **How AWS words the shortage in a CloudFormation event is an inference** from EC2's and Auto Scaling's pages. Words that do not match behave as before.

**B1, the benchmarks:** GravityMark, started by a command on the desktop, with Intel's PresentMon counting the frames; AMD's prebuilt FidelityFX samples when it will not do. FurMark for ten minutes is the load test, since Terry named the stress tests overclockers use (8:02pm): the driver MUST still pass its check after it, with no reset in Windows' event log. **None was run yet, and that FurMark starts from a command is from memory.** None is part of a host: each is fetched for a check and removed. 3DMark runs from a command only with a paid license, so Terry MAY run it by hand on the desktop, and no check waits for it.

**Not in v1.15:** a GPU on Linux, more than one GPU, Codex on a Windows host, a disk that moves between hosts, extra disks on a Linux host, and anything of Unreal's.

**For Terry to know:** installing the driver accepts [NVIDIA's license for AWS's customers](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/nvidia-GRID-driver.html) on his account.

### D207. v1.15's layout: Xpired's GPU host in T01, and the rest of a Windows host in T02

**On D206's word of Terry's.** RFC 2119 keywords; the capitals are load-bearing. **T01 MUST NOT start until he has reviewed this breakdown and says so**, and T02 takes a word of its own.

| Story | Card | Rulings | Estimate | Dev lead | Windows check, or what is live |
|---|---|---|---|---|---|
| E1.15-T01-S01, a lease asks for a GPU | #0544 | G1, G2, G3 | 2.5 h | 1, EC2 | The lease CLI's lane, whole |
| E1.15-T01-S02, a GPU lease gets a g6 or g6e host | #0545 | G4 to G7 | 2.75 h | 2, EC2 | The EC2 driver's and `agentspace-sync`'s tests, the operator's deploy and provision cases |
| E1.15-T01-S03, disks a project adds | #0546 | E1 to E6 | 2.75 h | 3, EC2 | The operator's lane; live on a throwaway host |
| E1.15-T01-S04, the NVIDIA driver | #0547 | N1, N2, N4, N5 | 2.5 h | 1, laptop | Live, on throwaway host A |
| E1.15-T01-S05, a signed-in desktop | #0548 | P1 to P4 | 2.75 h | 2, laptop | Live, on throwaway host B |
| E1.15-T01-S06, the desktop seen, and its frame rate | #0549 | V1, V2, V3, B1 | 2.75 h | 1, laptop, after S04 | Live, on host A, with a look by Terry |
| E1.15-T01-S07, a run sets the GPU up through its restart | #0550 | N3 | 2.75 h | 4, EC2 | `agentspace-sync`'s tests and the operator's provision cases |
| E1.15-T01-S08, GitHub on a Windows host | #0551 | K | 2.5 h | 5, EC2 | `agentspace-push`'s tests, `box/windows/tests`; live on host B |
| E1.15-T01-S09, one command opens the desktop | #0552 | V4 | 2 h | 5, EC2, after S08 | The operator's lane; live on host A |
| E1.15-T02-S01, a Windows host's first boot | #0553 | W1, W2; #0274, #0275 | 2.75 h | 1, laptop | Live, on a new host |
| E1.15-T02-S02, the keeper reads every host's proof | #0554 | W3; #0313 | 2.75 h | 2, EC2 | The keeper lane, whole; live |
| E1.15-T02-S03, a touch reaches a Windows host | #0555 | W4 | 1.5 h | 2, EC2, after S02 | The lease CLI's touch and renew cases; live |
| E1.15-T02-S04, Windows steps say what went wrong | #0556 | W5; #0272 | 2 h | 3, EC2 | `agentspace-sync`'s tests, the operator's sync cases; live |
| E1.15-T02-S05, a dead board connection on Windows | #0557 | W6 | 2.75 h | 4, laptop | Live |
| E1.15-T02-S06, no capacity says so | #0558 | W7 | 2.75 h | 5, EC2 | The operator's provision cases, the lease CLI's show cases |
| E1.15-T02-S07, the guide for Windows and GPU hosts | #0559 | all of D206 | 2 h | 3, EC2, after S04 | None: docs alone |
| E1.15-T02-S08, a GPU host joins Tailscale with nobody clicking (added 2026-12-25) | #0562 | D208 S8 | 2.75 h | 5, EC2, after S06 | `agentspace-sync`'s tests, the operator's provision and retire cases; live on a new host |
| E1.15-T02-S09, data disks a project adds to a Linux host (added 2026-12-26) | #0567 | D209 X3, X4, X7 to X15 | 2.75 h | 6, EC2 | The operator's disk, retire and command-line cases; live on a host of each Linux platform |
| E1.15-T02-S10, a small boot disk for a new Linux host (added 2026-12-26) | #0568 | D209 X2, X16 | 2 h | 7, EC2 | The operator's deploy and provision cases; live on a new host of each Linux platform |
| E1.15-T02-S11, every Windows host has at least 64 GiB of memory (added 2026-12-26) | #0573 | D206 G4b | 2.5 h | 7, EC2 | The lease CLI and operator lanes; live at the install |
| E1.15-T02-S12, a Windows host with no GPU is a C or an M type (added 2026-12-26) | #0574 | D206 G4c | 2.75 h | 7, EC2, after S11 | The lease CLI and operator lanes; live at the install |
| E1.15-T02-S13, a `4xl` size on every platform (added 2026-12-26) | #0575 | D206 G4d | 2.5 h | 7, EC2, after S12 | The lease CLI and operator lanes; live at the install |

- **L1, T01 is what Xpired needs, and all of it: nine stories, cap 8 hours,** five dev leads on agentspace's EC2 host, two on the laptop, and one Windows runner. The app starts five at once without a card. **The turn's end was moved to 10:00pm Eastern, 2026-12-26, on Terry's word** ("yeah go ahead and extend to 10pm tomorrow rather than 0453", a little before 12:54am that day), so its cap is 25 hours.
- **L2, T02 is eight stories, cap 7 hours** (seven until D208 S8 added #0562), once every T01 PR is merged and installed. **Some of them could run beside T01, and D166 would put them there. They wait because Terry put Xpired first:** the laptop's one runner sets a turn's length, and they change files that T01 rewrites, `install.ps1`, `provision.rs` and the operator's text among them. **Changed on Terry's word** (2026-12-25: "You are cleared hot to work T02 to RFR in a single turn once all of T01 is in RFR"): T02 starts once every T01 story is in Ready For Review. It does not wait for the install, so its live checks run on builds of `main` until then.
  - **T02 has thirteen stories and a cap of 14 hours, to 10:00pm Eastern, 2026-12-26** (Terry that morning: "raise cap from 1500/3pm to give plenty of breathing room"; the hour is the architect's, his latest time for the hosts to stop). #0567 and #0568 are D209's, and #0573 to #0575 are D206 G4b to G4d.
- **L3, shared files in T01:** S01's first commit, within its first half hour, is the record's `gpu` member, and S02 starts from it. The three scripts' contract is N2's, so S07 builds against stand-ins from the start. `box_windows.files`, `install.ps1` and the operator's help and command list are touched by several, which merge in the order S01, S02, S04, S05, S06, S07, S03, S08, S09, each with a rebase.
- **L4, two throwaway GPU hosts for T01**, `v115-a` and `v115-b`, each `g6.xlarge` or larger. The installed programs know no GPU type, so the keeper makes each as a plain Windows host by a lease and then changes the type in its stack by hand. **They are the first Windows hosts since v0.12**, so what they show of W1, W2 and the CloudWatch agent is written down for T02. Each is made within 12 hours of an AWS sign-in (D205), has its way back in tested first, and is retired at the turn's end.
- **L5, before the install, a live check of the whole path** from a release build of `main`, on Terry's word: `create --gpu l4 --size m` for a throwaway project with no host, to `ready` with no hand step; the driver's check; GravityMark on the desktop, its frames counted, and its exit code back over ssh; a disk added, written, kept over a stop and a start, grown and removed; `gh` and `git push` to a scratch repository; the desktop seen from the laptop; a stop and a quick start with the GPU still working; a plain lease and then a GPU lease again; and one `l40s` lease. **A lease on Linux MUST be shown unchanged.** What was not tried is said with the results.
  **Changed 2026-12-26 (Terry, read at 6:07pm: "Recommendation of order approved"): the GPU part comes after the install.** A lease that asks for a GPU,
  a class or a label puts a member into `leases.json` that every program installed before v1.15 refuses (D206 G2, G2a), so no such lease can be made first.
  - **Before the install:** the last Windows run clean, the name set on an old sign-in shown (#0585), and a new Windows host made by v1.15's build
    with a plain lease of the installed CLI, on Terry's word for that host.
  - **Then the install and the keeper program's restart, and plain leases checked.** The older build can still go back in at this point.
  - **Then the first GPU lease, on a throwaway host, and the rest of the list above.** That lease is the step that is hard to undo: an older build
    MUST NOT go back in while any record holds one of those members.
- **L6, then the install,** and Xpired's host on Terry's word: its project MUST be approved for `windows/amd64` first. Its first disk's size is his and Xpired's.
- **L7, what needs Terry's typed word to the keeper:** the throwaway hosts, made and retired; the install and the keeper program's restart; Xpired's platform, host and disk.
- **L8, the size:** [docs/plans/v1.15.json](plans/v1.15.json). **Both turns run on a `2xl` lease** (Terry, 2026-12-25: "2XL for both it is! better to stay productive than take a few minutes to save a quarter"), so the host is not resized between them. As run, T01 peaks at 12 subagents and seven dev leads, and T02 at 8 and five, since two leads in each turn take two stories one after the other.
- **L9, the driver's file is fetched to each host from AWS**, and no copy is kept in the repository.
- **L10, the `v1.15` milestone**, cap 15 hours (32 since T01's end was moved, L1), is added when #0536 enters In Progress on his approval.

### D208. The desktop is seen over Tailscale, not through the ssh tunnel

**Terry, 2026-12-25: "I approve recommendation for tailscale",** asked with the tunnel's numbers (D206 V3), a port opened to his laptop's address as the other route, and measuring frames first as the third. RFC 2119 keywords; the capitals
are load-bearing. **Nothing of it has been tried on a host.**
- **S1, why:** the tunnel carries about 5.6 Mbit/s and the laptop's own line about 300. Tailscale is dialled from both ends, so **no inbound rule is added and D200 stands**. Its pages say that a host with a public address
  and no inbound UDP acts as one behind an easy NAT, which connects directly to a laptop behind an easy NAT; with a hard one it falls back to a relay, which is slower. A hotel's network may be such a one.
- **S2, the proof comes first:** on a throwaway host, direct or relayed, the speed and the round trip, before anything is built on it. A relayed connection, or less than 20 Mbit/s, comes back to the architect. **It passed** (2026-12-25, 9:49pm to 9:53pm Eastern, from one network, a `g6.xlarge` in us-east-2, Tailscale 1.106.6 at both ends): the connection was direct, 24 to 40 ms, and 50 MB copies on TCP 8443 ran at 104 to 167 Mbit/s over three each way, against the tunnel's 5.6. The host could not open the laptop's ports, two of which the laptop answers on itself, and the laptop reached 8443 on the host while 22, 135, 445, 3389 and 5985, all listening there, were refused. **Not shown:** UDP 8443, any other device of Terry's, since none is in the tailnet, and which of the policy and the laptop's own switch refused the host.
- **S3, what may use it:** Terry's laptop to the desktop's port on the host, TCP and UDP, and nothing else. **A host MUST NOT be able to open a connection to his laptop or to another device of his**, since agents run on it.
  It is held by the network's own access rules and not by a setting on the host, which an agent there could undo (dev lead 2 on the laptop, 2026-12-25): a GPU host joins with the tag `tag:agentspace-gpu`, his devices may reach that tag on
  port 8443, TCP and UDP, and the tag may reach nothing. A tagged host's key does not expire. The laptop's own switch, "Allow incoming connections" off, is the second lock.
- **S4, joining is his approval, once for each host,** from a link the host prints, as Codex's sign-in is (D197). No key is stored. It is no part of `ready`: a host that has not joined is `ready`, and the desktop's command says what to do.
  **Nor is Tailscale's address** (architect, 2:18am Eastern, 2026-12-26, for #0549): on a host that has joined and has no address now, DCV's `-Check` passes and says so while DCV listens on loopback, and nowhere else but the Tailscale address in its settings, and its `-Install` answers 0; `-Start` still answers 1.
- **S5, V2 changes with it:** DCV listens on the host's loopback and on its Tailscale address, and no other. **V4 changes too:** the command uses Tailscale, and the ssh tunnel when the host has not joined, and says which. It keeps one ssh connection for the proof of life.
  - **DCV MUST be stopped before Tailscale joins, and started after** (architect, 2:11am Eastern, 2026-12-26, for #0560). When Tailscale came up under a running DCV server on a test host, that server could hang, take up to 8.6 GB of memory and crash, seen three times that night; Windows then started it again. A failed join still ends with DCV started. While a host waits for Terry's approval DCV stays stopped, and the next `-Join` starts it, so that host's desktop cannot be seen until then. Tailscale can also restart by itself, as for its own update; how often that hangs DCV is being measured, and nothing covers it yet.
  - **A server found listening on another address is stopped**, and not only reported, since where it listens is its one guard (#0549's review, the same night).
  - **V4 and S4 change with it: `desktop` never joins a host, and `desktop -Join` does** (architect, 2:40am Eastern, 2026-12-26, for #0552). The plain form uses Tailscale when the host has an address, and otherwise the ssh tunnel, saying which command joins the host. `-Join` prints the link, waits at most 10 minutes for the approval, has DCV started, and opens the desktop. So nobody's look at a desktop through the tunnel is cut off by a join that they did not ask for.
  - **The join link MUST NOT pass through Run Command**, which keeps a command's output in AWS for 30 days, nor MAY it be logged or stored anywhere (architect, the same night, for #0560). `-Join` runs over ssh as the host's own `agent`, and DCV's `-Stop` and `-Start` take that account as well as SYSTEM. The same holds for #0562's key.
- **S6, agents' ssh stays on Session Manager.** Tailscale carries the desktop alone.
  - **Tailscale's own firewall rules on a Windows host stay as it makes them** (architect, 2026-12-25, for #0560, as measured on a throwaway host). Its installer's rule, inbound UDP for `tailscaled.exe`, is not needed for a direct connection, but Tailscale puts it back at each start. Once joined it also allows every port from any address to the host's Tailscale address, so **the tailnet's policy, and not Windows' firewall, is what shuts every port but 8443 there**. agentspace adds no second rule. The security group still has no inbound rule.
  - **A connection starts relayed for some seconds** and is direct after, so the desktop's command MUST try for a direct one, for at most 15 seconds, before it opens the viewer. It opens the viewer all the same if none came, and says that the connection is relayed.
  - **A joined host joined again by itself after a restart**, still tagged.
- **S7, the story is #0560, E1.15-T01-S10,** on the laptop under dev lead 2, its proof first and the rest after S05. It merges after S06 and before S09, which it blocks. T01's cap stayed 8 hours then (L1 has it now). **#0561, E1.15-T01-S11, is Terry's own:** Tailscale on his laptop, which #0560 waits on.
- **S8, from T02 a host joins with nobody clicking** (Terry, 2026-12-25: "Does tailscale have a CLI or MCP you could drive and remoe me from the loop?", then "yes absolutely"; E1.15-T02-S08, #0562). It replaces S4's link and its "No key is stored", from that story's install.
  He makes one Tailscale OAuth client, once, that may only create join keys for `tag:agentspace-gpu`, and it stays on the laptop. A run asks for a one-use key for each host, good for minutes, and the key reaches the host on stdin and is not kept there.
  **The client's secret MUST NOT reach a host**, since whoever holds it may add machines under the tag. Joining stays no part of `ready`. **Not known yet:** whether his free plan has such clients, and whether a credential can be held to deleting that tag's devices alone; without that, `retire` only names the device.
- **S9, in T01 `desktop -Join` installs Tailscale on a host that has none, and no full run does** (architect, 3:10am Eastern, 2026-12-26, for #0552 and #0560). The layout named no caller for `agentspace-tailscale.ps1 -Install`: #0550's
  GPU setup has three parts, the driver, the desktop and the viewer. When the host's `-Address` answers 11, or 10, `desktop -Join` runs `-Install` over ssh as `agent`, and then `-Join`; 10 was added the same day, since an install that was cut off can leave the program with no service, which only `-Install` mends. An `-Install` that answers 3010 or 1 ends it in words, with no join asked. The plain form installs
  nothing and uses the tunnel. **#0562 (T02) makes `-Install` a part of a full run**, since from it a run joins the host itself. Until then a moved pin reaches a host only by an `-Install` there.
- **S10, `desktop` opens DCV's native viewer and never a browser** (architect, 3:21am Eastern, 2026-12-26, for #0552). DCV's server asks for no password, so a browser that has accepted its certificate would let a web page open a connection to it (operator.md, "The desktop's viewer (DCV)").
  With no viewer on the laptop, the form that opens the desktop MUST end with exit 1 before any ssh, and say where Amazon's viewer is found. It MUST NOT print an address or a fingerprint for a browser.
- **S11, what S8 did not know** (architect, 2026-12-26, for #0562, from Tailscale's documentation alone, nothing tried). A client with the scope `auth_keys` is held to the tags it is given. No page says whether a free plan has such clients; Terry's console, on a free plan, offers one (his screenshot, by 11:31am Eastern that day). **Its Scopes page, seen by 11:55am, asks for the tag:** with Write ticked for Auth Keys, a field Tags is "required for write scope", and the page says that keys made by the client "must assign these exact tags (or tags managed by them)". No client was made then. **No credential is documented that may delete
  one tag's devices alone, so `retire` names the device for him to remove and deletes nothing**, and no wider scope is asked. A host's key is for one use, not ephemeral, already approved, for that tag alone, and lives 10 minutes at most. It reaches the host on stdin and `tailscale up` through a file that
  only SYSTEM, Administrators and `agent` can read, never on a command line, and the file is deleted whether the join worked or not.
- **S12, how a run joins a host** (architect, 2026-12-26, for #0562, on dev lead 5's reading; nothing tried).
  - **Installing and joining are a step of their own,** `tailscale`, after the GPU setup and before the second `sync`, on a host with a GPU, and not a fourth part of that setup. Every failure of it is a warning and a line in the run's log, since joining is no part of `ready` (S4). It is skipped on a host that a live lease holds, since it stops DCV.
  - **When the step stopped DCV, DCV's `-Check` runs again after it, and a failure there is the run's `gpu` failure** (D206 N3), so that no GPU lease is `ready` with no viewer.
  - Only a full run joins. A host whose join failed waits for its next full run, or for `desktop -Join`, which keeps its link.
  - **The laptop speaks to Tailscale through Windows' own `curl.exe`,** and the client's secret, the token and the key go through its stdin and stdout alone, never an argument.
  - **`agentspace-operator tailscale-client` stores the client's secret,** read as one line of stdin and kept as a project's GitHub token is (D181), once for the laptop; `-Remove` deletes it.
  - `retire` of a `windows/amd64` host names its device and says to remove it in Tailscale's console if it is there, since it cannot know whether the host joined.
- **For the host's own firewall that D200 plans (#0535, v1.17):** it needs to let the desktop's port through on Tailscale's interface.

### D209. Linux hosts get a small boot disk, and data disks a project adds

**Terry, 2026-12-26: "note as a new T02 scope card that linux instances now get aggressively lean boot EBS and can request to add/remove additonal EBS for data drives up to 512GB".** RFC 2119 keywords; the capitals are load-bearing. **Nothing of it is designed further or built yet.**
- **X1, the card is #0567, E1.15-T02-S09,** so T02 is nine stories. He held T02's start in the next message ("actually hold the start"), so **no T02 session starts until he says so**, which replaces the standing word of L2 (D207).
- **X2, what it replaces, once built:** D132's 20 GiB root for a new Linux host, by a smaller size that MUST be measured on a throwaway host first. A host that exists keeps its boot disk, since an EBS volume never shrinks.
- **X3, a data disk on Linux is at most 512 GiB**, and otherwise follows D206 E2 to E6 for Windows, but for its place in the file system, which is not ruled on yet.
- **X4, a removal MUST refuse while a git checkout on the disk has work that is not committed or not pushed,** agreed with Xpired's architect the same day, whose project asked for the disks. A disk made from a snapshot is not in it.
- **X5 is ruled on by X6 to X15** (architect, 2026-12-26, on Terry's "make your design rulings first; splitting it into two stories is fine"). **None of it has run on a host.**
- **X6, two stories, side by side:** #0567, E1.15-T02-S09, is the data disks, which Xpired waits for, under dev lead 6. #0568, E1.15-T02-S10, is the small boot disk, under dev lead 7. So T02 is ten stories.
- **X7, the command is D206 E2's,** `agentspace-operator disk`, with `-Platform linux/arm64` or `linux/amd64`, the letters D to G, and the same tags, speed, waits, lock and lines. A disk is 32 to 512 GiB on Linux, an add and a grow alike, and
  a grow that would pass 512 is refused before any change. **Windows keeps its limit of 16,384.** Each add and its size is a person's, or the keeper's on Terry's typed word (E4).
- **X8, its place is `/data/<letter>`,** in lower case: disk D is mounted at `/data/d`. Not `/mnt`, which cloud-init may use for an instance's own local disk. The top folder of a new disk belongs to `ubuntu`.
- **X9, one ext4 file system on the whole volume, with no partition,** so a grow is `resize2fs` alone, with the disk in use, and there is no second place where a run can stop between a partition and a format.
- **X10, only a volume that reads as new is formatted, every time,** by D206's rule for a disk with no partition table: its first and last 4 KiB zero, and every other 4 KiB block of its first 32 MiB and last 2 MiB noise. A volume with an ext4 file system is mounted
  as it is. Anything else is refused and left alone, and the refusal says what was seen, and that `-Remove` deletes everything on the disk. A read that fails refuses. **The rule was measured on Windows alone, so a new volume MUST be read on a Linux host before the format is trusted there.**
  - **It holds on Linux too** (2026-12-26, one new 32 GiB volume on a `linux/arm64` and one on a `linux/amd64` host, in us-east-2). Each was read as attached, after a restart, and after a stop and a start, and read as new all six times, with the same bytes each time and nothing written to it by the host. No other size was read.
  - A format that was cut off leaves a disk that is refused or that reads as new. Neither loses anything, since no disk is mounted before its format is done.
- **X11, the volume ID says which disk it is,** through the serial number that the host reads, never a device name such as `nvme1n1`, which changes between boots. It is mounted at every boot by that ID, checked first, and **a disk that is missing or broken MUST NOT stop the boot**, ssh among it.
- **X12, nothing may be written to the boot disk in the disk's place.** While the disk is not mounted, `/data/<letter>` MUST refuse a write, from `ubuntu` and from root alike (`chattr +i` on the empty folder is one way), so no session fills the boot disk and believes that its work is on the data disk.
- **X13, a removal looks for work first** (X4). On a running host, before the disk is let go of and before any change, the host's step finds every git repository and worktree on the disk, a bare one included, and refuses when one has a change not committed, an untracked file,
  a stash, or a commit on a branch or a detached head that no remote-tracking branch holds. It names each, and why. A repository that git cannot read refuses too. `git` runs as `ubuntu` and never as root, since a repository's own settings can start programs.
  - **`-DiscardWork` is the way past it**, beside `-Confirm`. It is `disk -Remove`'s alone, and on `windows/amd64` it is refused as not for that platform.
  - **A Linux host that is not running, or a disk that is not attached, is refused without `-DiscardWork`,** since nobody can look. The words say to take a lease and add the disk again to look, or to give `-DiscardWork`.
  - **What it does not see, and says so:** a file git ignores, and anything outside a repository.
  - A disk in use is not taken away: when it does not unmount, the removal ends there with nothing detached, and names the programs that hold it where it can. It never kills one, and never unmounts lazily.
- **X14, `retire` refuses a Linux host that has a disk,** as D206 E5 does a Windows one, with the same one read, and a read that fails refuses. This changes the ruling there that a Linux host's retire is unchanged.
- **X15, checkouts are not moved, and nothing of agentspace's depends on a data disk.** The guide says that a project with one SHOULD keep its checkouts and build output there, as `/data/d/<project>`. The sign-ins, the toolchains and the sessions' own records stay in the home folder.
  **The 60% floor and the 64 GiB ceiling of AGENTS.md's disk rule are the boot disk's alone.** A data disk has X7's limit and Terry's word.
- **X16, the boot disk's size is a measurement put into a formula (#0568).** On a throwaway host of each Linux platform, the used space of the root file system is sampled every few seconds, from the first moment the host can be reached to the end of a full provisioning run, with its patches and the swap file.
  The template's default is then the smallest whole GiB, one size for both platforms, at which each of three is at most 80% of the file system, counted as `install.sh`'s swap step counts it: the highest reading; the use at the end with the swap file; and that use with one more kernel beside the old one, which a later patch run puts there (the third added the same day, on dev lead 7's reading). All three go into the record, with what the sampling could not see. **No room is added for a project**, whose checkouts and builds need a data disk or a grow. It MUST then be shown by a host of each platform that is provisioned to `ready` on it.
  - `RootVolumeGiB`'s `MinValue` stays 8, an update still never passes it (D132 P2), and `windows/amd64` keeps 64.
  - **What grows on a lean disk is held down on a new host:** the systemd journal, which had 1.1 GiB on agentspace's own host on 2026-12-26, takes 200 MiB at most. `install.sh` sets it on every Linux host, so a host that exists loses its older journal entries at its next full run, and the release's notes say so.
  - A project with no data disk grows its boot disk under AGENTS.md's rule, as now. The guide says when to ask for a data disk in its place.
- **X17, what each story shows live:** #0567, on one host of each Linux platform: a new volume read, then a disk added, written, kept over a restart and over a stop and a start, grown while in use, its removal refused for unpushed work and done after it, and a boot with the volume detached. #0568, X16's hosts. **The hosts are Terry's word**, asked for once.
- **X18, 10 GiB is the smallest boot disk that X16's formula allows a new Linux host; X19 sets it at 12** (architect, 2026-12-26, by X16's formula, on two new hosts provisioned by the installed v1.13 programs that morning, read by dev lead 7).
  - **The readings:** the highest use was 5.5 GiB on `linux/arm64` and 5.7 GiB on `linux/amd64`, each with the 2 GiB swap file in it, sampled about every second from 14 and 12 seconds after the kernel started, with no gap. With one more kernel, `linux/amd64` is at 72.1% of 10 GiB and would be at 81.3% of 9, so it sets the size for both.
  - **Not seen:** a patch run that asked for a restart, and a journal at its 200 MiB limit (16 MiB there), which would put `linux/amd64` at about 74%. **Not shown yet:** a host of either platform provisioned to `ready` on the new size, which X16 asks for.
- **X19, a new Linux host's boot disk is 12 GiB** (Terry, 2026-12-26: "let's do 12GB boot disks for Linux then. A little breathing room for logs."). It replaces D132's 20 GiB from #0568's install, one default for both Linux platforms. X16's formula stays the check that a size MUST pass, and 12 GiB passes it.
- **X20, `/var` and `/tmp` on a second disk is a card of its own, #0576, in Backlog** (Terry, the same message: "add a backlog ticket for linux hosts that we start with two disks and install with /var and /tmp on the second", since he does not like "logs or temp files filling" the boot drive). It is not part of v1.15, and MUST NOT be laid out until he says which release takes it.
  - **Changed minutes later, one disk of 12 GiB is enough** (Terry, the same day: "maybe we can get by with a single 12 GB. If they fill up /tmp and don't move it to a data disk, that is a customer config fail not" an agentspace "feature fail"). So a project that writes much to `/tmp` or `/var` moves it to a data disk itself, and the guide MUST say so and how (#0559). **#0576 is dropped** (Terry, "Drop it", the same day), and archived.

## D210: the EC2 console names each host by number, architecture, system and project

RFC 2119 keywords; the capitals are load-bearing. Terry, 2026-12-26, on the console's list of running instances: "this list doesn't give me much useful data", and "This view is for me to know what is running and for whom", and "Add it to T02". It is E1.15-T02-S14 (#0585) and E1.15-T02-S15 (#0586). The form is his (Y1, Y8); the rest is the architect's.

- **Y1, an instance's `Name` tag is `agentspace - project: <project> - <OS>/<arch> - <what it is for>`,** on every platform, `<OS>/<arch>` being `Win/amd64`, `Linux/amd64` or `Linux/arm64`: `agentspace - project: agentspace - Win/amd64 - #0553`, `agentspace - project: agentspace - Linux/arm64 - architect`. **What it is for is a ticket's number when the host serves one ticket, and an identifying keyword when it does not** (Terry: "ticket number is vastly preferred but failing that clients can say 'This is `security_test`'"). **Each instance also has the tag `agentspace`, of value `true`.** All of it is Terry's choice (Y8). The name is not one a session connects to. **It need not be unique** (Terry: "if we have four hosts with the same OS, arch, and ticket, we get four identical entries"), so a number MUST NOT be added to tell two hosts apart, and a program MUST NOT find a host by it. A tag's value MAY have 256 characters.
- **Y2, a host that nobody has said the purpose of has `host-<nnn>` there,** `<nnn>` being the number of the project's stable alias for that platform (D194 N1), read from the project list as that alias reads it. With no such number, and no purpose, the `Name` MUST be left as it is. A platform that is in the list and has no host still takes its number, so a project's second host MAY be `host-003`: the number MUST agree with the name a session connects to (architect).
  - **Terry, minutes later, on the hosts there are: "index host numbers by datetime created ascending".** That is a project's own hosts, the oldest 001. The project list is in the order its platforms were added, which is the order its hosts were made unless a platform was added long before its host. The two numbers MUST be compared for every host there is, and a difference goes to him.
- **Y3, the two tags are set by one `ec2 create-tags` call, never by the template,** since what a host is for changes with its leases, and most leases are placed with no `deploy`. This replaces a template parameter `InstanceName`, decided earlier that day. The template, the stack and `HostName` MUST NOT change for it, so no change set and no replacement can come of it. No program finds a host by its `Name`.
- **Y4, they are set after a `deploy` that succeeded, and each time a lease is made `ready`,** by a run or by `create`. A call that fails MUST be one warning line and MUST NOT fail the deploy, the run or the lease. A stopped host keeps the name it had.
- **Y5, a host that exists takes the name at its next `deploy` or lease,** with no restart.
  - **The hosts of that day are renamed by hand first, on his word** ("if you can manually go in and rename those instances that exist right now"): the keeper sets the `Name` tag of each, running or stopped, in every project, and nothing else of it.
- **Y7, a throwaway host of agentspace's own is agentspace's in this view** (Terry, the same hour: "the project for v115 is `agentspace` -- its the name of the project agentspace is hosting compute for"). To the programs `v115-a` to `v115-e` are projects of their own, so the keeper sets their `Name` by hand, with `project: agentspace` and the ticket, after each lease that is made `ready` there (architect). A program MUST NOT guess it from a project's name.
- **Y8, how the form was chosen,** all on 2026-12-26 and all Terry's: first `host-<nnn>.<arch>.<os>.<project>.project.agentspace`; by 9:44am Eastern `agentspace - <project> - <arch> - <Win|Linux> - host-<nnn>` with the tag, which the 13 hosts got by hand; and after some minutes of use Y1's, with the ticket or keyword in the number's place, and the system before the architecture, "more standard to my brain". The program MUST write the form in one place.
- **Y6, #0585 merges after #0558 and #0568,** which change the same deploy.
- **Y9, a client says what a host is for with `agentspace lease create --label <text>`** (E1.15-T02-S15, #0586; the form is the architect's). `<text>` is a ticket, 1 to 6 digits with or without `#`, kept as `#` and at least four digits, or a keyword of 1 to 40 letters, digits, `.`, `_` and `-` that starts with a letter. The digits alone MUST be taken, since a shell reads an unquoted `#0553` as a comment. The lease's record and documents hold it as `label`, and a lease without one has no such member. **The host is named by the newest live `ready` lease on it that has a label**, and with none by Y2. An agent that asks for a host for a ticket SHOULD give the ticket.
- **Y10, #0585 and #0586 MUST be installed together** (found by #0585's dev lead). #0585 alone knows no label, so a host's next deploy or lease would put `host-<nnn>` over a purpose that was set by hand. They MAY merge apart. At that install the architect's resident lease is made with `--label architect`.

## D211: Windows checks run on EC2 test hosts, and the laptop keeps what they cannot show

RFC 2119 keywords; the capitals are load-bearing. Terry, 2026-12-26, on how long v1.15-T02 took: "WE can literally get arbitrary many Windows boxes now", then "you can run up to 16 at one time, preferably without GPU". Until then every Windows check ran on his laptop, one file at a time.

- **R1, a file runs on a kind of test host only once it is proved there** (architect). Its run with no planted fault, at a head the laptop has run, MUST give the laptop's count with 0 failed and 0 skipped. Every other file stays on the laptop, with one exception: **a file that ran clean on a host and has no laptop count at that code MAY count for a merge, named in the pull request's comment as such, and the laptop MUST run it at the turn's last head before the epic goes to Ready For Review** (architect, during v1.15-T02). A file whose counts then differ is run on the laptop for every pull request that counted it.
- **R2, the laptop still runs the last head of a turn once,** since it is Windows 11 and the programs live there, and the test hosts are Windows Server 2025.
- **R3, a test host runs its checks without administrator rights,** through a scheduled task, since an ssh session as `agent` has them and the laptop's sessions do not. The log MUST say so.
- **R4, no credential goes on a test host:** no GitHub token, AWS sign-in, board token or agent's sign-in, and no source of another project. It gets a `git archive` of the head and programs whose hashes are read on both sides. **Those programs MUST be built from that exact head:** scripts of `box/windows` are built into them, so an unchanged `crates/` does not mean the same programs (found by dev lead 4, 2026-12-26).
- **R5, no password and no automatic sign-in are set on one.** So `agent` there cannot encrypt for itself (`CryptProtectData`), and the files that need it run on the laptop or on a host that has had such a sign-in.
- **R6, Microsoft's C++ Build Tools and the Windows SDK MAY be installed on the hosts that Terry named, and on no other,** since he accepted their license for those (2026-12-26). A new set of hosts takes his word again.
- **R7, a test host's C: is made faster for the time of the runs** (Terry: "don't be held up by NVMe at HDD speed"): 1,000 MiB/s and 16,000 IOPS, set by hand. **What agentspace makes for a project keeps gp3's own speed** until a measured first boot shows that C: is what it waits for.
  **Measured once, 2026-12-26: it is not.** A new host with no GPU was ready in 9 minutes 35 seconds. Its busiest minute averaged 33 of 125 MiB/s, and another 589 of 3,000 IOPS,
  up to `ready`. It moved 8.5 GiB in 147,000 operations in all, about 70 seconds' work at the volume's own rate, so a faster volume would save about a minute at most.
  AWS gave no data for its two checks of a volume's limit, and a minute's average can hide a short burst. **A GPU host, measured once that evening with the installed programs, is not held up by it either:** ready in 16 minutes 33 seconds, its busiest minutes
  80 of 125 MiB/s and 880 of 3,000 IOPS. It moved 23 GiB in 321,000 operations, a little over 3 minutes' work at the volume's own rate, so a faster volume would save 3 minutes at the very most.
- **R8, each host is a throwaway:** made on his word, listed by the card or work it is for, and retired when the turn's checks end.

## D212: agentspace's own Linux host is replaced by one with a small boot disk and a data disk

RFC 2119 keywords; the capitals are load-bearing. Terry, 2026-12-26, late: "We have way too much storage on this instance, so moving you to a 1.15 style linux host", then "Yes, replace it". It is #0581, ahead of the other projects' moves (#0577 to #0580, #0582 to #0584).

- **R1, the host is replaced under its own name, not joined by a second one** (architect). A project has one host on a platform, so a second lease on `linux/arm64` lands on the host there is. A second project name was the other way: it needs a GitHub token of its own, and puts the architect on another host than the dev leads.
- **R2, the old host is retired only after** everything in git is pushed, the architect's handoff is on `main`, and what git does not hold is on the laptop and read back there by hash. The retire deletes its 180 GiB disk for good.
- **R3, the new host** has a 12 GiB boot disk (D209 X19), a data disk `D` of 32 GiB at `/data/d` (Terry chose 32, not the 64 first written here, as the keeper reported on 2026-12-27), and a lease with `--label architect`, of size `xl` on 2026-12-27, a day of many dev leads (Terry: "Yes, xl"), and `m` by the standing rule (D139 E2). Checkouts, build output and run folders MUST be on `D`; the home folder keeps the sign-ins, the toolchains and the sessions' own records.
- **R4, before a turn with dev leads `D` is grown for their builds,** on Terry's word. The old host had 180 GiB for v1.14's and v1.15's turns; how much of it a turn used at its peak was not measured. A disk never shrinks, so a turn's builds MAY have a disk of their own, `E`, removed at the turn's end.
- **R5, a new host has no sign-in of Codex.** Terry signs it in once by hand. The project's GitHub token and Claude Code's sign-in are agentspace's to bring.

## D213: the architect's own calls are approved, and it brings Terry only what is his

RFC 2119 keywords; the capitals are load-bearing. Terry, 2026-12-27, in the starting prompt he gave the architect on the new host: "Take your own calls as approved. Bring me only what is mine, one thing per message, each with a recommendation. Never tell me something works or is done unless all of it was tested. Say what wasn't."

- **R1, the architect MUST settle design and process details itself** and record them here. It MUST NOT ask him to confirm one.
- **R2, what stays his is unchanged** (architect's reading): laying out a release, starting a turn, an install, a disk grown past the standing rule, a retire, and anything costly to reverse (D19).
- **R3, a message to him MUST hold one thing that is his,** with a recommendation.
- **R4, "works" and "done" MUST NOT be said of anything not tested whole,** and what was not tested MUST be named.
