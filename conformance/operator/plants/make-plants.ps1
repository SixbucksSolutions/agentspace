#Requires -Version 7
# Rebuilds the plants of E1.0-T04-S01 (#0306; D128) that E1.0-T05-S01 (#0308) kept: R1, R1b, R3, R6 and R7
# for the box that ends, and S1 to S9 for scripts\retire-v10-box-record.ps1; sl1 to sl11, the plants of
# E1.08-T01-S01 (#0468; D171, D172) for the start of a host without a live lease; ul1 to ul13, the plants
# of E1.08-T02-S04 (#0478; D175 K14) for the line `down -Unleased` adds to release.log; ne1 to ne6, those of
# E1.20-T01-S04 (#0681; D252 A9) for the stop at a provisioning run's end; ri1 to ri18,
# the plants of E1.08-T02-S02 (#0474; D171 G7, D172 K13) for the instance a command has found ready; and st1
# to st16, the plants of E1.08-T02-S01 (#0473; D171 G3, D172 K12) for start.log; and np1, the plant of
# E1.20-T01-S06 (#0683; D252 A13) for the proof that the token push gives
# (conformance/operator/plants/README.md, which names the plants #0308 retired and why). Process tool, not
# product (D28). A plant is a test asset and MUST NOT be applied to a build that ships, nor to a worktree.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\operator\plants\make-plants.ps1 -Out <folder>
#          [-Ref <commit>] [-FromWorktree] [-Plants R1,R3,S2]
#   -Out           A folder outside every worktree and outside %TEMP%. Each plant's file is extracted to
#                  <Out>\planted-<id>\<path>, the plant's edits are made in it, and its patch is
#                  written to <Out>\patches\<id>.patch.
#   -Ref           The commit whose tree is planted; HEAD by default.
#   -FromWorktree  Read each plant's file from the checkout's working tree instead of a commit, for the
#                  writer's own check before the work is committed. Nothing in the checkout is written.
#   -Plants        The plants to make; all of them by default.
#   -Check         Make nothing: say for every definition whether its text is still found, reading the tree
#                  this script stands in (scripts/plant-maker-check.ps1, which gives the lines and the exit
#                  codes). It takes no other parameter, needs no -Out and runs neither git nor tar.
#
# Each plant is one fault in one file, made by one exact edit, or by the few its Edits list when the
# behavior it restores lived in more than one place of that file: each edit's text MUST be found
# exactly once in its file, and each MUST change it, or the script stops (a plant that changes nothing
# would read as a pass). It prints one line per plant, naming it and its file relative to the tree, and
# no other path.
[CmdletBinding(DefaultParameterSetName = 'Make')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Make')][string]$Out,
  [Parameter(ParameterSetName = 'Make')][string]$Ref = 'HEAD',
  [Parameter(ParameterSetName = 'Make')][switch]$FromWorktree,
  [Parameter(ParameterSetName = 'Make')][string[]]$Plants = @('R1', 'R1b', 'R3', 'R6', 'R7', 'S1', 'S2', 'S2b', 'S3', 'S4', 'S5', 'S6', 'S7', 'S8', 'S9',
    'sl1', 'sl2', 'sl3', 'sl4', 'sl5', 'sl6', 'sl7', 'sl8', 'sl9', 'sl10', 'sl11', 'np1',
    'ul1', 'ul2', 'ul3', 'ul4', 'ul5', 'ul6', 'ul7', 'ul8', 'ul9', 'ul10', 'ul11', 'ul12', 'ul13',
    'ne1-before-lock-free', 'ne2-live-stopped', 'ne3-pending-stopped', 'ne4-exit-changed', 'ne5-order-swapped', 'ne6-lock-tried-once',
    'ri1', 'ri2', 'ri3', 'ri4', 'ri5', 'ri6', 'ri7', 'ri8', 'ri10', 'ri11', 'ri13', 'ri14',
    'ri16',
    'st1', 'st2', 'st3', 'st4', 'st5', 'st7', 'st8', 'st9', 'st10', 'st11', 'st12', 'st13', 'st14', 'st15', 'st16'),
  [Parameter(Mandatory, ParameterSetName = 'Check')][switch]$Check
)
$ErrorActionPreference = 'Stop'
# Under -Check, a failure of the script is exit 2, with no path (its text can hold one).
trap { if ($Check) { Write-Output 'FAIL The plants could not be checked.'; exit 2 } else { break } }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
. (Join-Path $repo 'scripts/plant-maker-check.ps1')
$cli = 'crates/agentspace-operator/src/cli.rs'
$script = 'scripts/retire-v10-box-record.ps1'
$gate = 'crates/agentspace-ssh-proxy/src/gate.rs'
$wait = 'crates/agentspace-box/src/wait.rs'
$proxy = 'crates/agentspace-ssh-proxy/src/lib.rs'
$unleased = 'crates/agentspace-operator/src/unleased.rs'
$run = 'crates/agentspace-run/src/lib.rs'
$commands = 'crates/agentspace-operator/src/commands.rs'
$syncing = 'crates/agentspace-sync/src/syncing.rs'
$provision = 'crates/agentspace-sync/src/provision.rs'
$logged = 'crates/agentspace-sync/src/logged_start.rs'
$startlog = 'crates/agentspace-hosts/src/startlog.rs'
$ancestors = 'crates/agentspace-hosts/src/ancestors.rs'

# Each plant: the file, the exact text (line feeds only) and its replacement.
$defs = [ordered]@{
  # R1: a missing -Host falls back to swimcoach again.
  R1  = @{ File = $cli; Old = "    if host.is_none()`n        && !all`n        && let Some(message) = needs_host(command)`n    {`n        return Parsed::Failure(message);`n    }`n"; New = "    let host = if host.is_none() && !all && needs_host(command).is_some() {`n        Some(`"swimcoach`".to_string())`n    } else {`n        host`n    };`n" }
  # R1b: the check for -Host moves before every other check after the command word.
  R1b = @{ File = $cli; Old = "    if alias.is_some() && command != Command::Up {`n        return Parsed::Failure(ALIAS_APPLIES.to_string());`n    }"; New = "    if host.is_none() && !all && let Some(message) = needs_host(command) {`n        return Parsed::Failure(message);`n    }`n    if alias.is_some() && command != Command::Up {`n        return Parsed::Failure(ALIAS_APPLIES.to_string());`n    }" }
  # R3: a missing file reads as a record again, swimcoach's ready host (#0306's form named the box's
  # stack; #0308 names swimcoach's own, D128). The record is `Host::new`'s, so a member added to `Host` leaves the
  # planted tree building: one that named each member stopped compiling once `region` came (#0672).
  R3  = @{ File = 'crates/agentspace-hosts/src/registry.rs'; Old = "    Ok(load(home)?.unwrap_or_default())"; New = "    Ok(load(home)?.unwrap_or_else(|| Hosts {`n        hosts: vec![Host::new(`n            &HostKey::linux_arm64(`"swimcoach`"),`n            crate::model::HostState::Ready,`n        )],`n    }))" }
  # R6: retire refuses swimcoach's host again.
  R6  = @{ File = $cli; Old = "        let name = host_key(argument, &platform).host_name();`n        if given != name {"; New = "        if argument == `"swimcoach`" && platform == LINUX_ARM64 {`n            return Parsed::Failure(`"agentspace: swimcoach's host cannot be retired.`".to_string());`n        }`n        let name = host_key(argument, &platform).host_name();`n        if given != name {" }
  # R7: the template's HostName has a default again.
  R7  = @{ File = 'infra/agentspace.yaml'; Old = "      the stack, and an update keeps the value the stack has.`n  CaPublicKey:"; New = "      the stack, and an update keeps the value the stack has.`n    Default: agentspace-host-swimcoach`n  CaPublicKey:" }
  # R2, R2b, R2c, R4, R5, R8, R9a, R9b, R9c, R10 and R11 were retired by #0308: the code each planted
  # into was removed, so no edit of theirs is found (README.md, "Retired by #0308").
  # sl1 to sl11: the ProxyCommand's start gate (E1.08-T01-S01, #0468; D171 G1 and G2, D172 K1 to K5), each
  # tagged in test-proxy-start-needs-lease.ps1 and caught by the crates' tests. sl7 and sl11 each leave a field of the
  # gate that is never read, which the build warns of and does not refuse.
  # sl1: no live lease still allows the start.
  sl1  = @{ File = $gate; Old = "            Err(refusal(NO_LIVE_LEASE))`n"; New = "            Ok(())`n" }
  # sl2: before_start is not asked after the wait for `stopped` (#0467).
  sl2  = @{ File = $wait; Old = "            // Asked again: a release can have come while the host was stopping (#0467).`n            gate.before_start(id)?;`n"; New = "" }
  # sl3: only a `ready` lease counts as live.
  sl3 = @{ File = $gate; Old = "agentspace_hosts::lease_on_host(lease, &self.key)"; New = "lease.state == `"ready`" && agentspace_hosts::lease_on_host(lease, &self.key)" }
  # sl4: a lease state file that cannot be read allows the start.
  sl4  = @{ File = $gate; Old = "        let file = host::leases_now(self.alias, &self.state_dir, self.say, self.clock)?;`n"; New = "        let Ok(file) = host::leases_now(self.alias, &self.state_dir, self.say, self.clock) else {`n            return Ok(());`n        };`n" }
  # sl5: AGENTSPACE_NESTED is looked at before AGENTSPACE_NO_START.
  sl5  = @{ File = $gate; Old = "        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n        if self.nested {`n            return Ok(());`n        }`n"; New = "        if self.nested {`n            return Ok(());`n        }`n        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n" }
  # sl6: the ssh of the ProxyCommand's token push does not carry AGENTSPACE_NO_START.
  sl6  = @{ File = $proxy; Old = "        .with_no_start()`n"; New = "" }
  # np1: the ssh of the ProxyCommand's token push does not ask the host for no proof of life (E1.20-T01-S06, #0683).
  np1  = @{ File = $proxy; Old = "        .with_no_start()`n        .with_no_proof()`n"; New = "        .with_no_start()`n" }
  # sl7: AGENTSPACE_NESTED does not skip the lease read.
  sl7  = @{ File = $gate; Old = "        if self.nested {`n            return Ok(());`n        }`n"; New = "" }
  # sl8: before_wait is not asked, so a refusal waits first.
  sl8  = @{ File = $wait; Old = "            // Asked first, so that a refusal does not wait for the host to stop.`n            gate.before_wait(id)?;`n"; New = "" }
  # sl9: a live lease of the project on another platform counts.
  sl9 = @{ File = $gate; Old = "agentspace_hosts::lease_on_host(lease, &self.key)"; New = "lease.project == self.key.project" }
  # sl10: a live lease of another project on the platform counts.
  sl10 = @{ File = $gate; Old = "agentspace_hosts::lease_on_host(lease, &self.key)"; New = "lease.platform == self.key.platform" }
  # sl11: AGENTSPACE_NO_START is ignored entirely: the gate's first step is gone.
  sl11 = @{ File = $gate; Old = "        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n"; New = "" }
  # ul1 to ul13: the one line `down -Unleased` adds to release.log as it ends (E1.08-T02-S04, #0478; D175 K14),
  # each but ul13 tagged in test-unmet-host-down-unleased.ps1, and each caught by the crates' tests.
  # ul1: a stop EC2 accepted writes no line.
  ul1  = @{ File = $unleased; Old = "        Ok(End::Accepted) => `"stop accepted`".to_string(),`n"; New = "        Ok(End::Accepted) => return,`n" }
  # ul2: a live lease is logged as an accepted stop.
  ul2  = @{ File = $unleased; Old = "        say_why(&why);`n        return Ok(End::Live(why));`n"; New = "        say_why(&why);`n        return Ok(End::Accepted);`n" }
  # ul3: a held provision.lock is logged as an accepted stop.
  ul3  = @{ File = $unleased; Old = "            say_why(&why);`n            return Ok(End::NotMade(why));`n"; New = "            say_why(&why);`n            return Ok(End::Accepted);`n" }
  # ul4: a failure of the call to AWS, the expired sign-in included, writes no line.
  ul4  = @{ File = $unleased; Old = "        Err(failure) => format!(`"stop failed"; New = "        Err(failure)`n            if failure.message == agentspace_operator_api::SIGN_IN_MESSAGE`n                || (failure.caller == agentspace_operator_api::CallerFailure::CouldNotReach`n                    && !failure.message.contains(`"host registry`")) =>`n        {`n            return;`n        }`n        Err(failure) => format!(`"stop failed" }
  # ul5: a lease state file that is missing or cannot be read writes no line.
  ul5  = @{ File = $unleased; Old = "        Err(failure) => format!(`"stop failed"; New = "        Err(failure) if failure.message.contains(`"The lease state file `") => return,`n        Err(failure) => format!(`"stop failed" }
  # ul6: a release.log that cannot be written fails the command.
  ul6  = @{ File = $unleased; Old = "    log_end(parts, &key, &ended);`n"; New = "    log_end(parts, &key, &ended);`n    if parts.reach.lease_state_dir(parts.ctx).join(`"release.log`").is_dir() {`n        return Err(fail(`"agentspace: Cannot write release.log.`".to_string()));`n    }`n" }
  # ul7: a missing state folder is made for the line.
  ul7  = @{ File = $unleased; Old = "    agentspace_driver_ec2::append_host_line("; New = "    let _ = fs::create_dir_all(&state_dir);`n    agentspace_driver_ec2::append_host_line(" }
  # ul8: a failure's message keeps its `agentspace: ` prefix in the line.
  ul8  = @{ File = $unleased; Old = "        .strip_prefix(`"agentspace: `")`n        .unwrap_or(message)`n"; New = "" }
  # ul9: plain `down` adds a line too.
  ul9  = @{ File = 'crates/agentspace-operator/src/commands.rs'; Old = "    stop(parts, host)?;`n    sign(parts, host)`n"; New = "    stop(parts, host)?;`n    let state_dir = parts.reach.lease_state_dir(parts.ctx);`n    agentspace_driver_ec2::append_host_line(&state_dir, &host.key, `"stop accepted`");`n    sign(parts, host)`n" }
  # ul10: a registry that cannot be read, and a host with no record, fail before anything is logged.
  ul10 = @{ File = $unleased; Old = "    let ended = down_unleased(parts, &key, Asker::Down);`n"; New = "    resolve(&read_registry(&parts.ctx.home)?, &key)?;`n    let ended = down_unleased(parts, &key, Asker::Down);`n" }
  # ul11: the line names the project, not the host, for a host off linux/arm64.
  ul11 = @{ File = 'crates/agentspace-driver-ec2/src/walk.rs'; Old = "&format!(`"host={}`", key.host_name())"; New = "&format!(`"host={}`", key.project)" }
  # ul12: a failure's line breaks and other control characters reach the log.
  ul12 = @{ File = $unleased; Old = "        .map(|c| if c.is_control() { '?' } else { c })`n"; New = "" }
  # ul13: the writer finds the log's end and then writes there, in two steps, so two writers at once lose lines. No
  # case can show it; walk.rs's two-writers test fails it.
  ul13 = @{ File = 'crates/agentspace-driver-ec2/src/walk.rs'; Edits = @(
      @{ Old = "    let _ = options.create(true).append(true);`n"; New = "    let _ = options.create(true).write(true).truncate(false);`n" },
      @{ Old = "        let _ = file.write_all(line.as_bytes());`n"; New = "        let _ = std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0));`n        let _ = file.write_all(line.as_bytes());`n" }
    ) }
  # ne1 to ne6, each named in full as its cases' tags name it: the stop at a provisioning run's end (E1.20-T01-S04, #0681; D252 A9).
  # ne1: the look is made while the run's provision.lock is still held.
  'ne1-before-lock-free' = @{ File = $commands; Old = "            crate::unleased::after_run(parts, &key, &ended);`n"; New = "            let _still_held = agentspace_hosts::try_run_lock_keyed(&parts.ctx.home, &key);`n            crate::unleased::after_run(parts, &key, &ended);`n" }
  # ne2: a live ready lease does not hold the host.
  'ne2-live-stopped' = @{ File = $unleased; Old = "    let live = view.live(key);`n"; New = "    let live = view.records().iter().filter(|l| l.project == key.project && l.platform == key.platform && l.state == `"pending`").count();`n" }
  # ne3: a pending lease does not hold the host.
  'ne3-pending-stopped' = @{ File = $unleased; Old = "    let live = view.live(key);`n"; New = "    let live = view.live(key) - view.records().iter().filter(|l| l.project == key.project && l.platform == key.platform && l.state == `"pending`").count();`n" }
  # ne4: a stop that failed after a run that succeeded fails the command.
  'ne4-exit-changed' = @{ File = $commands; Old = "            crate::unleased::after_run(parts, &key, &ended);`n"; New = "            if ended.is_ok() {`n                return crate::unleased::run_unleased(request, parts);`n            }`n            crate::unleased::after_run(parts, &key, &ended);`n" }
  # ne5: after a live lease was read, the lease state lock is let go before the provision.lock.
  'ne5-order-swapped' = @{ File = $unleased; Old = "        drop(run_lock);`n        drop(lease_lock);`n"; New = "        drop(lease_lock);`n        drop(run_lock);`n" }
  # ne6: the host's provision.lock is tried once.
  'ne6-lock-tried-once' = @{ File = $unleased; Old = "const LOCK_TRIES: u32 = 20;`n"; New = "const LOCK_TRIES: u32 = 0;`n" }
  # ri1 to ri18: the instance a command has found ready (E1.08-T02-S02, #0474; D171 G7, D172 K13). ri3 leaves an
  # argument that is never read, which the build warns of and does not refuse.
  # ri1: no program is given the variable.
  ri1  = @{ File = $run; Old = "        Some(id) => cmd.env(READY_INSTANCE_VAR, id),`n"; New = "        Some(_) => cmd.env_remove(READY_INSTANCE_VAR),`n" }
  # ri2: an inherited value is not removed when no instance is noted.
  ri2  = @{ File = $run; Old = "        None => cmd.env_remove(READY_INSTANCE_VAR),`n"; New = "        None => cmd,`n" }
  # ri3: the start-and-wait step ignores the instance it is told is ready.
  ri3  = @{ File = $wait; Old = "    let known = state == `"running`" && known_ready == Some(id);`n"; New = "    let known = false;`n" }
  # ri4: any instance counts as the one the step is told is ready.
  ri4  = @{ File = $wait; Old = "    let known = state == `"running`" && known_ready == Some(id);`n"; New = "    let known = state == `"running`" && known_ready.is_some();`n" }
  # ri5: any state counts, so the instance is not waited for after its start either.
  ri5  = @{ File = $wait; Old = "    let known = state == `"running`" && known_ready == Some(id);`n"; New = "    let known = known_ready == Some(id);`n" }
  # ri6: the ProxyCommand reads the variable when AGENTSPACE_NESTED is unset too.
  ri6  = @{ File = $proxy; Old = "    if !ctx.nested {`n        return None;`n    }`n    let id = env.get(READY_INSTANCE_VAR)"; New = "    let _ = ctx;`n    let id = env.get(READY_INSTANCE_VAR)" }
  # ri7: the operator's up reads it when AGENTSPACE_NESTED is unset too.
  ri7  = @{ File = $commands; Old = "    let known_ready = if parts.ctx.nested {`n        parts.reach.ready_instance()`n    } else {`n        None`n    };`n"; New = "    let known_ready = parts.reach.ready_instance();`n" }
  # ri8: sync does not note the instance after its own start and wait.
  ri8  = @{ File = $syncing; Old = "    )`n    .inspect(|id| agentspace_run::note_ready_instance(id))`n"; New = "    )`n" }
  # ri10: the next host's part of sync -All begins with the last one's instance.
  ri10 = @{ File = $syncing; Old = "        // The programs of this host's part MUST NOT be given the last one's instance.`n        agentspace_run::forget_ready_instance();`n"; New = "" }
  # ri11: a stop does not forget the instance.
  ri11 = @{ File = $commands; Old = "    let id = instance_id(parts, host)?;`n    agentspace_run::forget_ready_instance();`n    parts.aws.call("; New = "    let id = instance_id(parts, host)?;`n    parts.aws.call(" }
  # ri13: a full run does not note the instance after its step 5.
  ri13 = @{ File = $provision; Old = "    // The programs from here on do not wait for the instance again (D172 K13).`n    agentspace_run::note_ready_instance(&instance_id);`n"; New = "" }
  # ri14: a quick start does not note the instance after its start and wait.
  ri14 = @{ File = $provision; Old = "    };`n    agentspace_run::note_ready_instance(&instance_id);`n"; New = "    };`n" }
  # ri16: up does not note the instance after its own start and wait.
  ri16 = @{ File = $commands; Old = "        known_ready.as_deref(),`n    )`n    .inspect(|id| agentspace_run::note_ready_instance(id))`n"; New = "        known_ready.as_deref(),`n    )`n" }
  # st1 to st16: start.log (E1.08-T02-S01, #0473; D171 G3, D172 K12), each tagged in test-start-log.ps1 but st13
  # and st16, which a Rust test alone shows. Several leave a name that is never used, which the build warns of and
  # does not refuse.
  # st1 to st5: one start each is not logged, the gate being the one that only allows.
  st1  = @{ File = $proxy; Old = "    let gate = LoggedStart::new(`n        ctx,`n        &host.key(),`n        StartProgram::SshProxy,`n        host::alias_kind(alias),`n        &gate,`n    );`n"; New = "" }
  st2  = @{ File = 'crates/agentspace-operator/src/commands.rs'; Old = "&agentspace_sync::LoggedStart::operator(parts.ctx, &host.key)"; New = "&agentspace_box::AlwaysStart" }
  st3  = @{ File = $provision; Old = "        &instance_id,`n        &alias,`n        platform,`n        &crate::LoggedStart::operator(ctx, key),`n"; New = "        &instance_id,`n        &alias,`n        platform,`n        &agentspace_box::AlwaysStart,`n" }
  st4  = @{ File = $provision; Old = "        &record.stack,`n        &key.operator_alias(),`n        platform,`n        &crate::LoggedStart::operator(ctx, key),`n"; New = "        &record.stack,`n        &key.operator_alias(),`n        platform,`n        &agentspace_box::AlwaysStart,`n" }
  st5  = @{ File = 'crates/agentspace-sync/src/syncing.rs'; Old = "&crate::LoggedStart::operator(ctx, &plan.key)"; New = "&agentspace_box::AlwaysStart" }
  # st7: the line is written before the inner gate is asked, so a start it refuses leaves one.
  st7  = @{ File = $logged; Old = "        self.inner.before_start(instance_id)?;`n        log_start(&self.ctx.home, &self.start);`n        Ok(())`n"; New = "        log_start(&self.ctx.home, &self.start);`n        self.inner.before_start(instance_id)`n" }
  # st8: a line that cannot be written ends the program.
  st8  = @{ File = $startlog; Old = "            std::thread::sleep(RETRY_EVERY);`n        }`n    }`n}`n"; New = "            std::thread::sleep(RETRY_EVERY);`n        }`n    }`n    panic!(`"The start's line could not be written`");`n}`n" }
  # st9: a lease's alias is logged as a host's.
  st9  = @{ File = 'crates/agentspace-ssh-proxy/src/host.rs'; Old = "        StartAlias::Lease`n"; New = "        StartAlias::Host`n" }
  # st10: nested= is always no.
  st10 = @{ File = $logged; Old = "nested: ctx.nested,"; New = "nested: false," }
  # st11: the ProxyCommand's line names the operator.
  st11 = @{ File = $proxy; Old = "        StartProgram::SshProxy,`n"; New = "        StartProgram::Operator,`n" }
  # st12: the log is in the folder AGENTSPACE_STATE_DIR names.
  st12 = @{ File = $startlog; Old = "    let path = start_log_path(home);`n"; New = "    let path = std::env::var_os(`"AGENTSPACE_STATE_DIR`").map_or_else(`n        || start_log_path(home),`n        |dir| std::path::Path::new(&dir).join(`"start.log`"),`n    );`n" }
  # st13: a parent is taken whatever its creation time.
  st13 = @{ File = $ancestors; Old = "Created::At(at) if at < child_at => {"; New = "Created::At(at) => {" }
  # st14: above= is always -.
  st14 = @{ File = $startlog; Old = "crate::process_table::names_above_this_process()"; New = "crate::ancestors::NO_NAMES.to_string()" }
  # st15: a wait for `stopped` is taken for a start, and leaves a line of its own.
  st15 = @{ File = $logged; Old = "        self.inner.before_wait(instance_id)`n"; New = "        log_start(&self.ctx.home, &self.start);`n        self.inner.before_wait(instance_id)`n" }
  # st16: a running parent whose creation time cannot be read ends the names with no ?.
  st16 = @{ File = $ancestors; Old = "                    names.push(NOT_READABLE.to_string());`n"; New = "" }
}
# S1 to S9 plant the script of D128's one write to Terry's real files, whose text is the implementer's:
# the edits are in script-plants.psd1 beside this script, written from the committed script.
$sFile = Join-Path $PSScriptRoot 'script-plants.psd1'
if (Test-Path -LiteralPath $sFile) {
  $s = Import-PowerShellDataFile -LiteralPath $sFile
  foreach ($k in $s.Keys) { $defs[$k] = @{ File = $script; Old = $s[$k].Old; New = $s[$k].New } }
}

if ($Check) {
  # $Plants is the default list here: -Plants cannot be given with -Check.
  $result = Invoke-PlantMakerCheck -Root $repo -Defs $defs -Listed $Plants
  $result.Lines
  exit $result.Code
}

New-Item -ItemType Directory -Force (Join-Path $Out 'patches') | Out-Null
foreach ($pl in @($Plants | ForEach-Object { $_ -split ',' })) {
  $d = $defs[$pl]
  if (-not $d) { throw "No plant is named $pl." }
  $tree = Join-Path $Out "planted-$pl"
  if (Test-Path $tree) { Remove-Item $tree -Recurse -Force }
  New-Item -ItemType Directory -Force (Join-Path $tree (Split-Path -Parent $d.File)) | Out-Null
  $path = Join-Path $tree $d.File
  if ($FromWorktree) { Copy-Item -LiteralPath (Join-Path $repo $d.File) -Destination $path }
  else {
    $raw = git -C $repo show "${Ref}:$($d.File)"
    if ($LASTEXITCODE -ne 0) { throw "$pl`: $($d.File) is not in $Ref." }
    [IO.File]::WriteAllText($path, ($raw -join "`n") + "`n", $utf8)
  }
  $before = [IO.File]::ReadAllText($path, $utf8) -replace "`r`n", "`n"
  $edit = Edit-PlantText -Text $before -Def $d
  if ($edit.Why) { throw "$pl`: $($edit.Why)." }
  $after = $edit.Text
  $orig = Join-Path $Out "original-$pl"
  [IO.File]::WriteAllText($orig, $before, $utf8)
  [IO.File]::WriteAllText($path, $after, $utf8)
  $diff = git diff --no-index --no-color $orig $path
  Remove-Item $orig
  $rel = $d.File
  $patch = ($diff | ForEach-Object {
      if ($_ -match '^diff --git ') { "diff --git a/$rel b/$rel" }
      elseif ($_ -match '^--- ') { "--- a/$rel" }
      elseif ($_ -match '^\+\+\+ ') { "+++ b/$rel" }
      else { $_ } }) -join "`n"
  [IO.File]::WriteAllText((Join-Path $Out "patches\$pl.patch"), $patch + "`n", $utf8)
  "$pl`: planted, $rel"
}
exit 0
