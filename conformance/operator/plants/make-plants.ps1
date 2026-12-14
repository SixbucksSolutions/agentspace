#Requires -Version 7
# Rebuilds the plants of E1.0-T04-S01 (#0306; D128) that E1.0-T05-S01 (#0308) kept: R1, R1b, R3, R6 and R7
# for the box that ends, and S1 to S9 for scripts\retire-v10-box-record.ps1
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
  [string[]]$Plants = @('R1', 'R1b', 'R3', 'R6', 'R7', 'S1', 'S2', 'S2b', 'S3', 'S4', 'S5', 'S6', 'S7', 'S8', 'S9')
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
$cli = 'crates/agentspace-operator/src/cli.rs'
$script = 'scripts/retire-v10-box-record.ps1'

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
