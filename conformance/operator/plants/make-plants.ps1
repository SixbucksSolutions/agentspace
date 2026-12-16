#Requires -Version 7
# Rebuilds the plants of E1.0-T04-S01 (#0306; D128) that E1.0-T05-S01 (#0308) kept: R1, R1b, R3, R6 and R7
# for the box that ends, and S1 to S9 for scripts\retire-v10-box-record.ps1; and sl1 to sl11, the plants of
# E1.08-T01-S01 (#0468; D171, D172) for the start of a host without a live lease; and st1 to st16, the
# plants of E1.08-T02-S01 (#0473; D171 G3, D172 K12) for start.log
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
#
# Each plant is one fault in one file, made by one exact edit, or by the few its Edits list when the
# behavior it restores lived in more than one place of that file: each edit's text MUST be found
# exactly once in its file, and each MUST change it, or the script stops (a plant that changes nothing
# would read as a pass). It prints one line per plant, naming it and its file relative to the tree, and
# no other path.
param(
  [Parameter(Mandatory)][string]$Out,
  [string]$Ref = 'HEAD',
  [switch]$FromWorktree,
  [string[]]$Plants = @('R1', 'R1b', 'R3', 'R6', 'R7', 'S1', 'S2', 'S2b', 'S3', 'S4', 'S5', 'S6', 'S7', 'S8', 'S9',
    'sl1', 'sl2', 'sl3', 'sl4', 'sl5', 'sl6', 'sl7', 'sl8', 'sl9', 'sl10', 'sl11',
    'st1', 'st2', 'st3', 'st4', 'st5', 'st6', 'st7', 'st8', 'st9', 'st10', 'st11', 'st12', 'st13', 'st14', 'st15', 'st16')
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$cli = 'crates/agentspace-operator/src/cli.rs'
$script = 'scripts/retire-v10-box-record.ps1'
$gate = 'crates/agentspace-ssh-proxy/src/gate.rs'
$wait = 'crates/agentspace-box/src/wait.rs'
$proxy = 'crates/agentspace-ssh-proxy/src/lib.rs'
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
  # stack; #0308 names swimcoach's own, D128). From v1.06 the record names full_run_at and fingerprint
  # too (D162 Q2), so the planted tree builds.
  R3  = @{ File = 'crates/agentspace-hosts/src/registry.rs'; Old = "    Ok(load(home)?.unwrap_or_default())"; New = "    Ok(load(home)?.unwrap_or_else(|| Hosts {`n        hosts: vec![Host {`n            project: `"swimcoach`".to_string(),`n            platform: None,`n            stack: `"agentspace-host-swimcoach`".to_string(),`n            state: crate::model::HostState::Ready,`n            instance_id: None,`n            instance_type: None,`n            last_attempt_at: None,`n            last_success_at: None,`n            full_run_at: None,`n            fingerprint: None,`n        }],`n    }))" }
  # R6: retire refuses swimcoach's host again.
  R6  = @{ File = $cli; Old = "        let name = HostKey::new(project, platform.as_str()).host_name();`n        if given != name {"; New = "        if project == `"swimcoach`" && platform == LINUX_ARM64 {`n            return Parsed::Failure(`"agentspace: swimcoach's host cannot be retired.`".to_string());`n        }`n        let name = HostKey::new(project, platform.as_str()).host_name();`n        if given != name {" }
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
  sl3  = @{ File = $gate; Old = "                && is_live(lease, now)`n"; New = "                && lease.state == `"ready`"`n                && is_live(lease, now)`n" }
  # sl4: a lease state file that cannot be read allows the start.
  sl4  = @{ File = $gate; Old = "        let file = host::leases_now(self.alias, &self.state_dir, self.say, self.clock)?;`n"; New = "        let Ok(file) = host::leases_now(self.alias, &self.state_dir, self.say, self.clock) else {`n            return Ok(());`n        };`n" }
  # sl5: AGENTSPACE_NESTED is looked at before AGENTSPACE_NO_START.
  sl5  = @{ File = $gate; Old = "        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n        if self.nested {`n            return Ok(());`n        }`n"; New = "        if self.nested {`n            return Ok(());`n        }`n        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n" }
  # sl6: the ssh of the ProxyCommand's token push does not carry AGENTSPACE_NO_START.
  sl6  = @{ File = $proxy; Old = "ssh.with_stderr(stderr.clone()).with_no_start()"; New = "ssh.with_stderr(stderr.clone())" }
  # sl7: AGENTSPACE_NESTED does not skip the lease read.
  sl7  = @{ File = $gate; Old = "        if self.nested {`n            return Ok(());`n        }`n"; New = "" }
  # sl8: before_wait is not asked, so a refusal waits first.
  sl8  = @{ File = $wait; Old = "            // Asked first, so that a refusal does not wait for the host to stop.`n            gate.before_wait(id)?;`n"; New = "" }
  # sl9: a live lease of the project on another platform counts.
  sl9  = @{ File = $gate; Old = "                && lease.platform == self.key.platform`n"; New = "" }
  # sl10: a live lease of another project on the platform counts.
  sl10 = @{ File = $gate; Old = "lease.project == self.key.project`n                && lease.platform"; New = "lease.platform" }
  # sl11: AGENTSPACE_NO_START is ignored entirely: the gate's first step is gone.
  sl11 = @{ File = $gate; Old = "        if self.no_start {`n            return Err(refusal(START_NOT_ALLOWED));`n        }`n"; New = "" }
  # st1 to st16: start.log (E1.08-T02-S01, #0473; D171 G3, D172 K12), each tagged in test-start-log.ps1 but st13
  # and st16, which a Rust test alone shows. Several leave a name that is never used, which the build warns of and
  # does not refuse.
  # st1 to st6: one start each is not logged, the gate being the one that only allows.
  st1  = @{ File = $proxy; Old = "    let gate = LoggedStart::new(`n        ctx,`n        &host.key(),`n        StartProgram::SshProxy,`n        host::alias_kind(alias),`n        &gate,`n    );`n"; New = "" }
  st2  = @{ File = 'crates/agentspace-operator/src/commands.rs'; Old = "&agentspace_sync::LoggedStart::operator(parts.ctx, &host.key)"; New = "&agentspace_box::AlwaysStart" }
  st3  = @{ File = $provision; Old = "        &instance_id,`n        &alias,`n        platform,`n        &crate::LoggedStart::operator(ctx, key),`n"; New = "        &instance_id,`n        &alias,`n        platform,`n        &agentspace_box::AlwaysStart,`n" }
  st4  = @{ File = $provision; Old = "        &record.stack,`n        &alias,`n        platform,`n        &crate::LoggedStart::operator(ctx, key),`n"; New = "        &record.stack,`n        &alias,`n        platform,`n        &agentspace_box::AlwaysStart,`n" }
  st5  = @{ File = 'crates/agentspace-sync/src/syncing.rs'; Old = "&crate::LoggedStart::operator(ctx, &plan.key)"; New = "&agentspace_box::AlwaysStart" }
  st6  = @{ File = 'crates/agentspace-sync/src/bootstrap.rs'; Old = "&crate::LoggedStart::operator(ctx, &plan.key)"; New = "&agentspace_box::AlwaysStart" }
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
  $edits = if ($d.Edits) { @($d.Edits) } else { @(@{ Old = $d.Old; New = $d.New }) }
  $after = $before
  foreach ($e in $edits) {
    $count = ([regex]::Matches($after, [regex]::Escape($e.Old))).Count
    if ($count -ne 1) { throw "$pl`: the text to plant was found $count times, not once." }
    $changed = $after.Replace($e.Old, $e.New)
    if ($changed -ceq $after) { throw "$pl`: the file did not change." }
    $after = $changed
  }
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
