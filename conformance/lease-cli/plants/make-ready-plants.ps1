#Requires -Version 7
# Makes the v1.05 ready plants rr1 to rr14 (conformance/lease-cli/plants/README.md, "The v1.05 ready plants"), the
# plants of conformance/lease-cli/test-lease-ready-means-running.ps1's cases K1 to K8, and rr14 of
# conformance/operator/test-unmet-host-retire.ps1's X8 (E1.05-T01-S01, #0429; D153 F1 and F2, D156 T4 to T7). Process tool, not product (D28). A plant is a test asset and MUST NOT be applied to a build
# that ships.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\lease-cli\plants\make-ready-plants.ps1 -Out <folder>
#          [-Ref <commit>] [-Plants rr1,rr6,...]
#   -Out     A folder outside every worktree and outside %TEMP% and /tmp. Each plant's tree is extracted to
#            <Out>\planted-<rrN>, the plant's one edit is made in it, and its patch is written to
#            <Out>\patches\<rrN>.patch.
#   -Ref     The commit whose tree is planted; HEAD by default.
#   -Plants  The plants to make; rr1 to rr14 by default.
#   -Check   Make nothing: say for every definition whether its text is still found, reading the tree this
#            script stands in (scripts/plant-maker-check.ps1, which gives the lines and the exit codes). It
#            takes no other parameter, needs no -Out and runs neither git nor tar.
#
# Each plant is one exact edit under crates\: its text MUST be found exactly once in its file, and the file's hash
# MUST change, or the script stops (a plant that changes nothing would read as a pass). A plant whose exact text is
# empty stops the script before any tree is extracted, naming the plant. It prints one line per plant, naming the
# plant and its file relative to the tree, and no other path. It runs under pwsh 7 on Windows or Linux, with git and
# tar on PATH.
[CmdletBinding(DefaultParameterSetName = 'Make')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Make')][string]$Out,
  [Parameter(ParameterSetName = 'Make')][string]$Ref = 'HEAD',
  [Parameter(ParameterSetName = 'Make')][string[]]$Plants = @('rr1', 'rr2', 'rr3', 'rr4', 'rr5', 'rr6', 'rr7', 'rr8', 'rr9', 'rr10', 'rr11', 'rr12', 'rr13', 'rr14'),
  [Parameter(Mandatory, ParameterSetName = 'Check')][switch]$Check
)
$ErrorActionPreference = 'Stop'
# Under -Check, a failure of the script is exit 2, with no path (its text can hold one).
trap { if ($Check) { Write-Output 'FAIL The plants could not be checked.'; exit 2 } else { break } }
$repo = (Resolve-Path (Join-Path (Join-Path (Join-Path $PSScriptRoot '..') '..') '..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
. (Join-Path $repo 'scripts/plant-maker-check.ps1')

# Each plant: the file, its exact text and its replacement (line feeds only; a checkout's carriage returns are
# dropped from both before the edit), and the fault it makes, as the README's table gives it. Written against
# E1.05-T01-S01's commits 633bb26 (the EC2 driver) and 57df72c (the lease CLI); rr13's Rust test came in f7f5532;
# rr6's, rr8's and rr13's were written again against 304187f's code (E1.14-T01-S02, #0523; D197 F1), after later
# changes left their texts found no times, and make the same faults; rr5's and rr6's were written again against
# 56c7b754's (E1.14-T02-S03, #0532), for the same reason, and rr5's once more against
# E1.20-T01-S02's (#0679); rr8's once more against #0606's (E1.16-T01-S06); rr14's is the
# operator's retire as f173fed left it.
$defs = [ordered]@{
  rr1 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
        return if held {
            OnReady::Ready
        } else {
            OnReady::Pending
        };
'@
    New = @'
        return OnReady::Ready;
'@
    Fault = 'Row 3 answers ready with no other live ready lease: F1 is not applied'
  }
  rr2 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
        return if held {
            OnReady::Ready
        } else {
            OnReady::Pending
        };
'@
    New = @'
        return OnReady::Pending;
'@
    Fault = 'Row 3 answers pending even with another live ready lease: F1 is applied always'
  }
  rr3 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
hosts::lease_on_host(l, key) && is_live(l, now)
'@
    New = @'
hosts::lease_on_host(l, key) && (is_live(l, now) || now != 0)
'@
    Fault = 'An expired ready lease counts as holding the host for F1'
  }
  rr4 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
hosts::lease_on_host(l, key) && is_live(l, now)
'@
    New = @'
l.project == key.project && is_live(l, now)
'@
    Fault = 'A live ready lease of the project on another platform counts as holding the host for F1'
  }
  rr5 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
    if !spacing_allows(attempt, success, note.as_ref(), now) {
        return Due::No;
    }
'@
    New = @'
    if !spacing_allows(attempt, success, note.as_ref(), now) && success == Some("") {
        return Due::No;
    }
'@
    Fault = 'F1''s pending starts a run on every read, D77''s 5 minutes ignored'
  }
  rr6 = @{
    File = 'crates/agentspace-cli/src/commands/show.rs'
    Old = @'
        let Some(wait) = wait.filter(|w| !ends && now.saturating_sub(w.begun) <= w.bound) else {
'@
    New = @'
        let Some(wait) = wait.filter(|w| !ends && now.saturating_sub(w.begun) <= w.bound && w.bound < 0) else {
'@
    Fault = '--wait is read and ignored: the command answers at once'
  }
  rr7 = @{
    File = 'crates/agentspace-cli/src/commands/show.rs'
    Old = @'
        Ok(n) if (1..=WAIT_SECONDS as u64).contains(&n) => n as i64,
'@
    New = @'
        Ok(n) if (1..=WAIT_SECONDS as u64).contains(&n) => WAIT_SECONDS.max(n as i64),
'@
    Fault = 'AGENTSPACE_WAIT_SECONDS is ignored: the bound is always 1800 seconds'
  }
  rr8 = @{
    File = 'crates/agentspace-cli/src/parse.rs'
    Old = @'
            if given >= most_times(sub, flag.name) {
'@
    New = @'
            if given >= most_times(sub, flag.name) && flag.name != WAIT {
'@
    Fault = 'A second --wait is accepted'
  }
  rr9 = @{
    File = 'crates/agentspace-cli/src/parse.rs'
    Old = @'
                if flag.equals_value.is_some() {
'@
    New = @'
                if flag.equals_value.is_some() && flag.name != WAIT {
'@
    Fault = '--wait=<x> is accepted'
  }
  rr10 = @{
    File = 'crates/agentspace-cli/src/parse.rs'
    Old = @'
        Sub::Release => &[YES, RETAIN, SILENT_HOUR],
        Sub::Resize => &["size", MEMORY, GPU, NVME, OLD_NVME, WAIT, YES],
        Sub::Renew => &["ttl"],
        Sub::List => &["project", "state", "all"],
'@
    New = @'
        Sub::Release => &[YES, RETAIN, SILENT_HOUR, WAIT],
        Sub::Resize => &["size", MEMORY, GPU, NVME, OLD_NVME, WAIT, YES],
        Sub::Renew => &["ttl", WAIT],
        Sub::List => &["project", "state", "all", WAIT],
'@
    Fault = '--wait is accepted, and ignored, by renew, release and list'
  }
  rr11 = @{
    File = 'crates/agentspace-cli/src/commands/show.rs'
    Old = @'
        (world.sleep)(POLL);
        now = (world.now)();
'@
    New = @'
        (world.sleep)(POLL);
        let _held = agentspace_state::lock(dir).map_err(store_error)?;
        now = (world.now)();
'@
    Fault = 'Each poll of a wait takes the lease state lock'
  }
  rr12 = @{
    File = 'crates/agentspace-cli/src/commands/create.rs'
    Old = @'
    if let (Some(begun), Some(checked)) = (begun, checked)
'@
    New = @'
    if begun.is_some() && doc["state"] != "pending" {
        (world.sleep)(std::time::Duration::from_secs(wait_bound(world) as u64));
    }
    if let (Some(begun), Some(checked)) = (begun, checked)
'@
    Fault = 'A create --wait answered ready or unsatisfiable waits the bound before it prints'
  }
  rr13 = @{
    File = 'crates/agentspace-cli/src/commands/create.rs'
    Old = @'
    let begun = flag(cmd, WAIT).map(|_| (world.now)());
    let (mut doc, checked, disks_end) = create_once(cmd, world, reader)?;
'@
    New = @'
    let (mut doc, checked, disks_end) = create_once(cmd, world, reader)?;
    let begun = flag(cmd, WAIT).map(|_| (world.now)());
'@
    Fault = 'create --wait counts its bound from the end of its create, not from the command''s start'
  }
  rr14 = @{
    File = 'crates/agentspace-operator/src/retire.rs'
    Old = @'
        && record.instance_type.is_some()
'@
    New = @'
        && record.instance_type.is_some()
        && key.project.is_empty()
'@
    Fault = 'retire''s step 5 leaves the record''s instance_type in place'
  }
}

if ($Check) {
  # $Plants is the default list here: -Plants cannot be given with -Check.
  $result = Invoke-PlantMakerCheck -Root $repo -Defs $defs -Listed $Plants -Under 'crates/'
  $result.Lines
  exit $result.Code
}

$asked = @($Plants | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($pl in $asked) {
  if (-not $defs.Contains($pl)) { throw "No plant is named $pl." }
  $d = $defs[$pl]
  if ((-not $d.Edits -and [string]::IsNullOrEmpty($d.Old)) -or [string]::IsNullOrEmpty($d.File)) { throw "$pl`: its exact text is empty ($($d.Fault))." }
  if (-not $d.File.StartsWith('crates/', [StringComparison]::Ordinal)) { throw "$pl`: its file is not under crates/." }
}

New-Item -ItemType Directory -Force (Join-Path $Out 'patches') | Out-Null
foreach ($pl in $asked) {
  $d = $defs[$pl]
  $tree = Join-Path $Out "planted-$pl"
  if (Test-Path $tree) { Remove-Item $tree -Recurse -Force }
  New-Item -ItemType Directory -Force $tree | Out-Null
  $tarFile = Join-Path $Out "tree-$pl.tar"
  git -C $repo archive --format=tar --output=$tarFile $Ref
  if ($LASTEXITCODE -ne 0) { throw "$pl`: the tree of $Ref could not be archived." }
  tar -x -f $tarFile -C $tree
  if ($LASTEXITCODE -ne 0) { throw "$pl`: the tree of $Ref could not be extracted." }
  Remove-Item -LiteralPath $tarFile
  $path = Join-Path $tree $d.File
  $before = [IO.File]::ReadAllText($path, $utf8) -replace "`r`n", "`n"
  $hashBefore = (Get-FileHash $path).Hash
  $edit = Edit-PlantText -Text $before -Def $d
  if ($edit.Why) { throw "$pl`: $($edit.Why)." }
  $after = $edit.Text
  [IO.File]::WriteAllText($path, $after, $utf8)
  if ((Get-FileHash $path).Hash -eq $hashBefore) { throw "$pl`: the file did not change." }
  # The patch, relative to the tree root, from the unplanted text and the planted file.
  $orig = Join-Path $Out "original-$pl"
  [IO.File]::WriteAllText($orig, $before, $utf8)
  $raw = git diff --no-index --no-color $orig $path
  Remove-Item $orig
  $rel = $d.File
  $patch = ($raw | ForEach-Object {
      if ($_ -match '^diff --git ') { "diff --git a/$rel b/$rel" }
      elseif ($_ -match '^--- ') { "--- a/$rel" }
      elseif ($_ -match '^\+\+\+ ') { "+++ b/$rel" }
      else { $_ } }) -join "`n"
  [IO.File]::WriteAllText((Join-Path (Join-Path $Out 'patches') "$pl.patch"), $patch + "`n", $utf8)
  "$pl`: planted, $rel"
}
exit 0
