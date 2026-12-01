#Requires -Version 7
# Rebuilds the plants of E1.0-T04-S01 (#0306; D128): R1 to R11 for the box that ends, and S1 to S9 for
# scripts\retire-v10-box-record.ps1 (conformance/operator/plants/README.md). Process tool, not product
# (D28). A plant is a test asset and MUST NOT be applied to a build that ships, nor to a worktree.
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
# behavior it restores lived in more than one place of that file (R9b): each edit's text MUST be found
# exactly once in its file, and each MUST change it, or the script stops (a plant that changes nothing
# would read as a pass). It prints one line per plant, naming it and its file relative to the tree, and
# no other path.
param(
  [Parameter(Mandatory)][string]$Out,
  [string]$Ref = 'HEAD',
  [switch]$FromWorktree,
  [string[]]$Plants = @('R1', 'R1b', 'R2', 'R2b', 'R2c', 'R3', 'R4', 'R5', 'R6', 'R7', 'R8', 'R9a', 'R9b', 'R9c', 'R10', 'R11', 'S1', 'S2', 'S2b', 'S3', 'S4', 'S5', 'S6', 'S7', 'S8', 'S9')
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$cli = 'crates/agentspace-operator/src/cli.rs'
$model = 'crates/agentspace-hosts/src/model.rs'
$proxy = 'crates/agentspace-ssh-proxy/src/host.rs'
$script = 'scripts/retire-v10-box-record.ps1'

# Each plant: the file, the exact text (line feeds only) and its replacement.
$defs = [ordered]@{
  # R1: a missing -Host falls back to swimcoach again.
  R1  = @{ File = $cli; Old = "    if host.is_none()`n        && !all`n        && let Some(message) = needs_host(command)`n    {`n        return Parsed::Failure(message);`n    }`n"; New = "    let host = if host.is_none() && !all && needs_host(command).is_some() {`n        Some(`"swimcoach`".to_string())`n    } else {`n        host`n    };`n" }
  # R1b: the check for -Host moves before every other check after the command word.
  R1b = @{ File = $cli; Old = "    if alias.is_some() && command != Command::Up {`n        return Parsed::Failure(ALIAS_APPLIES.to_string());`n    }"; New = "    if host.is_none() && !all && let Some(message) = needs_host(command) {`n        return Parsed::Failure(message);`n    }`n    if alias.is_some() && command != Command::Up {`n        return Parsed::Failure(ALIAS_APPLIES.to_string());`n    }" }
  # R2: rule 3 is the old one again: exactly one record whose stack is agentbox.
  R2  = @{ File = $model; Old = "    if hosts`n        .iter()`n        .any(|h| h.stack == BOX_STACK && (h.project != BOX_PROJECT || h.platform() != LINUX_ARM64))`n    {`n        return Err(Invalid::BoxRecord);`n    }"; New = "    let mut boxes = hosts.iter().filter(|h| h.stack == BOX_STACK);`n    match (boxes.next(), boxes.next()) {`n        (Some(b), None) if b.project == BOX_PROJECT && b.platform() == LINUX_ARM64 => {}`n        _ => return Err(Invalid::BoxRecord),`n    }" }
  # R2b: a record whose stack is agentbox is no longer read.
  R2b = @{ File = $model; Old = "                .is_none_or(|p| p == h.project)"; New = "                .is_some_and(|p| p == h.project)" }
  # R2c: the legacy record is valid for any project and platform.
  R2c = @{ File = $model; Old = ".any(|h| h.stack == BOX_STACK && (h.project != BOX_PROJECT || h.platform() != LINUX_ARM64))"; New = ".any(|h| h.stack == BOX_STACK && false && (h.project != BOX_PROJECT || h.platform() != LINUX_ARM64))" }
  # R3: a missing file reads as the legacy record of the box again.
  R3  = @{ File = 'crates/agentspace-hosts/src/registry.rs'; Old = "    Ok(load(home)?.unwrap_or_default())"; New = "    Ok(load(home)?.unwrap_or_else(|| Hosts {`n        hosts: vec![Host {`n            project: `"swimcoach`".to_string(),`n            platform: None,`n            stack: `"agentbox`".to_string(),`n            state: crate::model::HostState::Ready,`n            instance_id: None,`n            instance_type: None,`n            last_attempt_at: None,`n            last_success_at: None,`n        }],`n    }))" }
  # R4: swimcoach's linux/arm64 host has the stack agentbox again when a writer adds its record.
  R4  = @{ File = 'crates/agentspace-hosts/src/key.rs'; Old = "    pub fn stack_name(&self) -> String {`n        if self.is_linux_arm64() {"; New = "    pub fn stack_name(&self) -> String {`n        if self.is_linux_arm64() && self.project == `"swimcoach`" {`n            `"agentbox`".to_string()`n        } else if self.is_linux_arm64() {" }
  # R5: swimcoach's ordinary host is reached by the alias agentspace.
  R5  = @{ File = 'crates/agentspace-operator/src/commands.rs'; Old = "            alias: if box_host {`n                BOX_ALIAS.to_string()"; New = "            alias: if box_host || key.project == `"swimcoach`" {`n                BOX_ALIAS.to_string()" }
  # R6: retire refuses the box again.
  R6  = @{ File = $cli; Old = "        let name = HostKey::new(project, platform.as_str()).host_name();`n        if given != name {"; New = "        if project == `"swimcoach`" && platform == LINUX_ARM64 {`n            return Parsed::Failure(`"agentspace: The box (agentbox) cannot be retired.`".to_string());`n        }`n        let name = HostKey::new(project, platform.as_str()).host_name();`n        if given != name {" }
  # R7: the template's HostName has the default agentbox again.
  R7  = @{ File = 'infra/agentspace.yaml'; Old = "      the stack, and an update keeps the value the stack has.`n  CaPublicKey:"; New = "      the stack, and an update keeps the value the stack has.`n    Default: agentbox`n  CaPublicKey:" }
  # R8: a stack the box's deploy creates is passed no HostName.
  R8  = @{ File = 'crates/agentspace-sync/src/deploy.rs'; Old = "    if creating {`n        overrides.push(format!(`"HostName={stack}`"));`n    }"; New = "    if false && creating {`n        overrides.push(format!(`"HostName={stack}`"));`n    }" }
  # R9a: no argument and no legacy record reaches a host again, the first record.
  R9a = @{ File = $proxy; Old = "        return the_box(hosts).ok_or_else(|| refusal(NO_ALIAS_REFUSAL.to_string()));`n    };`n    if let Some(rest)"; New = "        return the_box(hosts)`n            .or_else(|| hosts.hosts.first())`n            .ok_or_else(|| refusal(NO_ALIAS_REFUSAL.to_string()));`n    };`n    if let Some(rest)" }
  # R9b: an alias no lease has reaches the box again. The old behavior lived in two places of the one
  # file, so the plant makes two edits there: lease_key passes the alias on as no lease instead of
  # refusing it, and choose sends no lease to the box instead of refusing it.
  R9b = @{ File = $proxy; Edits = @(
      @{ Old = "            None => Err(no_lease_refusal(alias)),`n        },`n        Err(why) => {"; New = "            None => Ok(None),`n        },`n        Err(why) => {" },
      @{ Old = "        return Err(no_lease_refusal(alias));`n    };`n    match target_for_keyed"; New = "        return the_box(hosts).ok_or_else(|| no_lease_refusal(alias));`n    };`n    match target_for_keyed" }) }
  # R9c: a lease whose host is not ready reaches the box again.
  R9c = @{ File = $proxy; Old = "        None => Err(no_ready_host_refusal(alias)),"; New = "        None => the_box(hosts).ok_or_else(|| no_ready_host_refusal(alias))," }
  # R10: swimcoach's key is the box in a pass whose registry holds no legacy record.
  R10 = @{ File = 'crates/agentspace-keeper/src/hosts.rs'; Old = "    has_box && *key == box_key()"; New = "    *key == box_key()" }
  # R11: a lease alias for swimcoach's ordinary record has the box's lines.
  R11 = @{ File = 'crates/agentspace-driver-ec2/src/host.rs'; Old = "    if hosts::is_box(host) {`n        HostLines::Box"; New = "    if hosts::is_box(host) || host.project == `"swimcoach`" {`n        HostLines::Box" }
}
# S1 to S9 plant the script of D128's one write to Terry's real files, whose text is the implementer's:
# the edits are in S-PLANTS.psd1 beside this script, written from the committed script.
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
