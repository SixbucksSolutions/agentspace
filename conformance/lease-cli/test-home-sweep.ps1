#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.4-T04-S03, #0411, carrying #0403; D147 E3): the owner lock every
# conformance home holds, and the sweep that removes only a home whose lock it can open (docs/conformance.md,
# "The owner lock and the sweep"). It is in the lease CLI's folder because the lock and the sweep are the
# harness's; it makes the keeper suite's form of home too, through keeper-common.ps1's Initialize-KeeperRun.
#
# Everything it plants is under a temp folder it owns: its own folder, agentspace-conformance-sweep-<12 hex>
# under the process's temp folder (not one of the two exact forms, so no sweep ever looks at it), holds `temp`,
# case 8's `temp-lockfail` and case 9's `temp-collide`, which are the TEMP and TMP of the children it starts and the process's own
# $env:TEMP for each sweep it calls, put back in a finally. It never sweeps, opens or locks anything in the process's own temp folder: it calls no
# home maker in its own process, and each child's run sweep is in the case's temp folder.
#
# The homes and folders in the case's temp folder, and the cases:
#   1. A home of the harness's form (New-ConformanceHome in a child pwsh) and one of the keeper suite's form
#      (Initialize-KeeperRun in another), each holding its lock in a live child that is then stopped from
#      outside (Stop-Process): the sweep removes both, and counts them removed.
#   2. A live run's home (New-ConformanceHome in a child that stays running): the sweep leaves it, its lock file
#      in place and the child still running, and counts it held.
#   3. A folder of the exact form with no lock file, made a second before the sweep: left with what it holds,
#      and counted without a lock.
#   4. Two folders one character off the form, each with an openable lock file and a file: one with an
#      upper-case hex digit, one with 13 hex digits. Both are left, and neither is counted: the counts sum to
#      the 7 folders of the exact form.
#   5. A home of the exact form with an openable lock and a junction inside it, and a name of the exact form
#      that is itself a junction to a folder holding an openable lock: both are left, the junctions and the
#      folders they point at untouched, and both are counted refused. SKIPPED when no junction can be made.
#   6. A home of the exact form with an openable lock and a file this check holds open with no sharing: the
#      sweep's removal stops partway, leaves the folder and its lock, counts it not fully removed and returns
#      without a throw; once the file is released, a later sweep removes it.
#   7. The count line is the fixed format, counts only; a sweep with every count zero gives no line.
#   8. A home whose owner lock cannot be made, in each of the three home makers, each in a child pwsh whose TEMP
#      and TMP are a second temp folder of the case's own, `temp-lockfail`: the harness's New-ConformanceHome,
#      the keeper suite's Initialize-KeeperRun inside a try whose finally is Remove-KeeperRunHome, as every keeper
#      file has it, and box\windows\tests' New-WtHome. Each child prints the fixed FAIL line and stops with a
#      non-zero exit, and the folder it made is gone when it ends: its own run removed it, on its own path
#      (D144 C10's end-of-run cleanup, never a sweep). A sweep of `temp-lockfail` after all three counts
#      nothing, as one before them did, the folder is empty, and no child printed a sweep line.
#      The lock's creation is made to fail by pre-placing a folder at the lock's exact path, so the real
#      FileMode CreateNew fails there; nothing in the harness changes for it. The seam is in the three child
#      scripts alone: each defines, after it dot-sources the harness, a function New-Item that the harness's
#      New-ConformanceHomeRoot then calls in place of the cmdlet. It carries [CmdletBinding()], so it takes the
#      -ErrorAction Stop that New-ConformanceHomeRoot passes as the cmdlet does, and the cmdlet it calls runs under
#      that preference. It makes the folder asked for with the cmdlet,
#      and only when that folder is a conformance home's root directly under the child's TEMP, it records the
#      root's name in a file in the case's folder and makes a folder named agentspace-conformance.lock inside it.
#      Every other call is the cmdlet's own.
#   9. A home's root whose name already exists, another run's live home under a name that collided, in the two
#      home makers whose roots share the harness's form: the harness's New-ConformanceHome (9a to 9c) and
#      box\windows\tests' New-WtHome (9d to 9f), each in a child pwsh whose TEMP and TMP are a third temp folder of
#      the case's own, `temp-collide`. The case makes a folder of the harness's exact form there, puts three marker
#      files in it (below), and creates and holds its owner lock itself (FileMode CreateNew, FileShare None), as a
#      live run would. The two child scripts, child-collide-harness.ps1 and child-collide-box.ps1, set no
#      $ErrorActionPreference at all, so each runs under Continue, pwsh's default, as the home-making files that
#      set none do (conformance/operator/test-unmet-proxy-not-ready.ps1, and box\windows\tests'
#      test-agentspace-boot.ps1 and test-agentspace-install.ps1, among them); each prints its preference, and the
#      case requires Continue. Results: the existing root is
#      left whole, holding only its three markers and its lock, the lock still held by the case, and nothing else is
#      made in `temp-collide` (9a, 9d); the call throws, and the child printed the root's own fixed FAIL line,
#      `FAIL New-ConformanceHomeRoot: The home's root could not be made, or a folder of its name already exists,
#      so the run stops and removes nothing`, once and the lock's FAIL line never, since the run made no folder
#      and so has none to remove (9b, 9e); and the child's Test-ConformanceHomeMade and Test-ConformanceHomeLocked
#      are both false for the root (9c, 9f).
#      The collision is forced by a seam in the two child scripts alone: each defines, after it dot-sources its
#      home maker, a function Join-Path that the harness then calls in place of the cmdlet. On its first call whose
#      parent is the child's TEMP and whose child name is of the harness's exact form, which is the home maker's
#      own naming of the root, from [guid]::NewGuid(), it puts the case's folder's name in place of the child name.
#      Every other call, the child's run sweep's included, is the cmdlet's own.
#      The markers are placed so that a removal of the root that stops at the held lock has met at least one of them
#      first (#0424; D165 R9; run 870): a-marker.txt, whose name sorts before agentspace-conformance.lock;
#      marker-dir\marker.txt, in a subfolder; and marker.txt, whose name sorts after the lock. pwsh 7's
#      Remove-Item -Recurse walks a folder's subfolders first and then its files, each in the order the folder lists
#      them (by name, on NTFS), and with -ErrorAction Stop it stops at the first item it cannot remove. Run 870, on
#      the laptop's pwsh 7.6, showed the held lock stop each of Remove-ConformanceHome's five tries
#      (System.IO.IOException, HResult 0x80070020, a sharing violation), with marker.txt left, after marker-dir went
#      in one layout and a-marker.txt in another; runs 873 and 878 showed the three markers together. Every marker MUST be found as written for 9a and 9d to pass, so a removal that walks the
#      folder in either of those orders and stops at the lock fails them.
#
# Each plant below is one edit to the file named. The results listed for a plant are the ones it is made to fail;
# it fails at least those, and it MAY fail others too.
#
# The results of case 8, and the plant that fails each:
#   At least 8a, 8c and 8e FAIL (the FAIL line, and the run stopped): harness.ps1, New-ConformanceHomeRoot's
#      Write-Host of the lock's FAIL line is deleted (the count and the throw stay).
#   At least 8b and 8g FAIL (the harness's folder gone; the sweep after counts nothing): harness.ps1,
#      New-ConformanceHome's `if (Test-ConformanceHomeMade -Root $root) { ... }` line in the catch around
#      New-ConformanceHomeRoot is deleted, so the owner's removal is skipped on lock failure. The folder stays, and
#      the sweep counts it held.
#   At least 8d and 8g FAIL (the keeper suite's folder gone): keeper-common.ps1, Remove-KeeperRunHome's
#      `} elseif (-not (Test-ConformanceHomeMade -Root $root)) {` becomes `} else {`, so a folder whose lock
#      could not be made is left, as at 846becc.
#   At least 8f and 8g FAIL (box\windows\tests' folder gone): windows-test-common.ps1, New-WtHome's
#      `if (Test-ConformanceHomeMade -Root $root) { ... }` line in the catch around New-ConformanceHomeRoot is
#      deleted.
#
# The plant of case 9, p9-root-no-stop, the tag every result of case 9 carries, read with scripts\plant-verdict.ps1:
#   harness.ps1, New-ConformanceHomeRoot's
#   `New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $full) -ErrorAction Stop | Out-Null`
#   loses its `-ErrorAction Stop`. Under the children's Continue the New-Item's error is then not terminating: the
#   root is recorded as made and the lock's CreateNew fails on the case's lock, so the child's own removal
#   (the catch around New-ConformanceHomeRoot, through Remove-ConformanceHome, which holds no lock of that root and
#   so goes straight to Remove-Item -Recurse -Force -ErrorAction Stop) deletes every marker it meets before the
#   held lock (at least 9a to 9f FAIL). Run 500 showed 9a and 9d passing under it, with the one marker case 9 then
#   had, marker.txt, which sorts after the lock and so was never reached; run 870 read why (the markers, above).
#
# Each other case's plant, one edit to the harness (conformance/lease-cli/harness.ps1):
#   1. Remove-ConformanceLeakedHome opens the lock with [IO.FileMode]::CreateNew in place of Open: every lock
#      reads as held, so neither killed home is removed (at least 1a, 1b and 1c FAIL).
#   2. New-ConformanceHomeRoot's `$locks[$full] = $stream` becomes `$stream.Dispose()`: no owner keeps its lock
#      open. As written it fails the whole file at setup, before 2a or 2b (runs 486 and 495: 0 passed, 1 failed
#      with no case ID), since every child's lock goes, the two stopped runs' too: it shows the lock matters,
#      and case 2's own plant is 2s.
#   2s. The same line, `$locks[$full] = $stream`, becomes, as one edit,
#      `if (@([Environment]::GetCommandLineArgs()) -like '*ready-live.txt') { Start-Sleep -Seconds 20; $stream.Dispose() } else { $locks[$full] = $stream }`:
#      only case 2's live child, the one process whose arguments name ready-live.txt, lets its lock go, 20 seconds
#      after it made it, once the other two children's run sweeps have passed, so this check's own sweep is the
#      one that meets the home unheld. The live run's home is removed, and counted removed, not held (at least 2a
#      and 2b FAIL; 1c FAILs too, since it counts 3 removed for 2), and the rest of the file runs.
#   3. Remove-ConformanceLeakedHome opens the lock with [IO.FileMode]::OpenOrCreate in place of Open: a lock-less
#      folder gets a lock and is removed (at least 3a and 3b FAIL).
#   4. Test-ConformanceHomeForm's -cmatch becomes -match: the upper-case near miss matches and is removed (at
#      least 4a and 4c FAIL). Dropping the 12-hex form's \z instead removes the 13-digit one (at least 4b and 4c
#      FAIL).
#   5. Get-ConformanceSweepEntries loses its line that returns Refused at a reparse point: the inner junction is
#      then refused only at the delete, counted not fully removed, not refused (at least 5c FAILs).
#   6. Remove-ConformanceLeakedHome's first `return 'Partial'` becomes `throw`: the sweep throws (at least 6a
#      FAILs).
#   7. Format-ConformanceSweepLine's text starts `sweep:` in place of `Sweep:` (at least 7a FAILs); dropping its
#      all-zero return gives a line for zero counts (at least 7b FAILs).
#   10. Read-ConformanceLines reads with [IO.File]::ReadAllLines: the file that is open to write cannot be read, and the
#      whole check fails at case 10.
#
# Output: one line per result, fixed reasons and counts only, never a path. A setup that fails prints one
# fixed FAIL line, never PowerShell's error text.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-home-sweep.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
# This file reads TEMP and makes its own folders before any home, so the harness's check of whether it can run here
# comes first (#0455; D165 R4a): off Windows, one SKIPPED line and exit 2.
Assert-ConformanceCanRun

$sec = 'test-home-sweep.ps1'
$harnessPath = Join-Path $PSScriptRoot 'harness.ps1'
$keeperCommon = Join-Path (Split-Path -Parent $PSScriptRoot) 'keeper\keeper-common.ps1'
$boxCommon = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'box\windows\tests\windows-test-common.ps1'
$caseRoot = Join-Path ([IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')) ('agentspace-conformance-sweep-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
$case = [pscustomobject]@{ Root = $caseRoot }
$caseTemp = Join-Path $caseRoot 'temp'
$lockTemp = Join-Path $caseRoot 'temp-lockfail'
$collideTemp = Join-Path $caseRoot 'temp-collide'
$lockFailLine = 'FAIL New-ConformanceHomeRoot: The home''s owner lock could not be made, so the run stops; its own cleanup will remove the folder it made'
$rootFailLine = 'FAIL New-ConformanceHomeRoot: The home''s root could not be made, or a folder of its name already exists, so the run stops and removes nothing'
$collideStream = $null
$harnessForm = '\Aagentspace-conformance-[0-9a-f]{12}\z'
$keeperForm = '\Aagentspace-conformance-keeper-[0-9a-f]{32}\z'
$children = [System.Collections.Generic.List[object]]::new()
$heldStream = $null
$savedTemp = $env:TEMP
$savedTmp = $env:TMP

function Write-Case([string]$Name, [bool]$Ok, [string]$Reason) {
  Write-ConformanceResult -Name "$sec`: $Name" -Status $(if ($Ok) { 'PASS' } else { 'FAIL' }) -Reason $Reason
}

function Write-Skipped([string]$Name, [string]$Reason) {
  Write-ConformanceResult -Name "$sec`: $Name" -Status SKIPPED -Reason $Reason
}

# Lower-case hex digits, as a home's name holds them.
function New-HexName([int]$Length) {
  $text = ''
  while ($text.Length -lt $Length) { $text += [guid]::NewGuid().ToString('N') }
  return $text.Substring(0, $Length)
}

# Starts a child pwsh on a script of this check's, with the case's temp folder as its TEMP and TMP, every
# AGENTSPACE_* variable removed but the operator stand-in, and its output read and dropped.
function Start-SweepChild([string]$ScriptPath, [string[]]$ScriptArgs) {
  $psi = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
  foreach ($a in @('-NoProfile', '-NonInteractive', '-File', $ScriptPath) + $ScriptArgs) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($name in @($psi.Environment.Keys)) { if ($name -like 'AGENTSPACE_*') { [void]$psi.Environment.Remove($name) } }
  $psi.Environment['TEMP'] = $caseTemp
  $psi.Environment['TMP'] = $caseTemp
  $psi.Environment['AGENTSPACE_OPERATOR_CMD'] = Join-Path $caseRoot 'operator-standin.cmd'
  $p = [Diagnostics.Process]::Start($psi)
  $p.StandardInput.Close()
  [void]$p.StandardOutput.ReadToEndAsync()
  [void]$p.StandardError.ReadToEndAsync()
  $children.Add($p)
  return $p
}

# Waits up to 120 seconds for a child's ready file to name a home of the form, and returns the name, or $null.
function Wait-SweepReady([string]$Ready, $Process, [string]$Form) {
  $deadline = [DateTime]::UtcNow.AddSeconds(120)
  while ([DateTime]::UtcNow -lt $deadline) {
    if (Test-Path -LiteralPath $Ready -PathType Leaf) {
      $text = ''
      try { $text = [IO.File]::ReadAllText($Ready).Trim() } catch { $text = '' }
      if ($text -cmatch $Form) { return $text }
    }
    if ($Process.HasExited) { return $null }
    Start-Sleep -Milliseconds 200
  }
  return $null
}

# Makes a folder in the case's temp folder, with an openable lock file when asked, and the files named.
function New-PlantedHome([string]$Name, [switch]$WithLock, [string[]]$Files = @()) {
  $dir = Join-Path $caseTemp $Name
  New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $dir) | Out-Null
  if ($WithLock) { [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $dir $script:ConformanceHomeLockName)), [byte[]]@()) }
  foreach ($f in $Files) { [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $dir $f)), 'kept') }
  return $dir
}

# Runs a child pwsh on a script of this check's as Start-SweepChild does, with the temp folder given as its TEMP
# and TMP, and waits up to 120 seconds for it to end. Returns its exit code (-1 when it was stopped for time) and
# its output lines, which are read here and never printed.
function Invoke-LockFailChild([string]$ScriptPath, [string[]]$ScriptArgs, [string]$Temp) {
  $psi = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
  foreach ($a in @('-NoProfile', '-NonInteractive', '-File', $ScriptPath) + $ScriptArgs) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($name in @($psi.Environment.Keys)) { if ($name -like 'AGENTSPACE_*') { [void]$psi.Environment.Remove($name) } }
  $psi.Environment['TEMP'] = $Temp
  $psi.Environment['TMP'] = $Temp
  $psi.Environment['AGENTSPACE_OPERATOR_CMD'] = Join-Path $caseRoot 'operator-standin.cmd'
  $p = [Diagnostics.Process]::Start($psi)
  $children.Add($p)
  $p.StandardInput.Close()
  $out = $p.StandardOutput.ReadToEndAsync()
  [void]$p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit(120000)) {
    try { Stop-Process -InputObject $p -Force } catch { }
    [void]$p.WaitForExit(30000)
    return [pscustomobject]@{ ExitCode = -1; Lines = @() }
  }
  $p.WaitForExit()
  return [pscustomobject]@{ ExitCode = $p.ExitCode; Lines = @(([string]$out.Result) -split "`r?`n") }
}

# Runs the sweep under test with a temp folder of the case's as $env:TEMP and TMP (the case's `temp` unless
# another is given), put back after.
function Invoke-CaseSweep([string]$Temp = $caseTemp) {
  try {
    $env:TEMP = $Temp
    $env:TMP = $Temp
    return Invoke-ConformanceHomeSweep
  } finally {
    $env:TEMP = $savedTemp
    $env:TMP = $savedTmp
  }
}

# True when a file exists and still holds the text a plant wrote.
function Test-Kept([string]$Path) {
  (Test-Path -LiteralPath $Path -PathType Leaf) -and ([IO.File]::ReadAllText($Path) -ceq 'kept')
}

try {
  # The case's own folder, its temp folder, the operator stand-in the harness child's New-ConformanceHome runs
  # (it exits 1 at once, so no CA is made), and the two child scripts.
  try {
    New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $caseRoot) | Out-Null
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $caseTemp) | Out-Null
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $caseRoot 'targets')) | Out-Null
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $caseRoot 'operator-standin.cmd')), "@echo off`r`nexit /b 1`r`n")
    $harnessChild = @'
param([string]$Harness, [string]$CaseRoot, [string]$Ready)
$ErrorActionPreference = 'Stop'
. $Harness
$h = New-ConformanceHome
[IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = $CaseRoot }) -Path $Ready), (Split-Path -Leaf $h.Root))
Start-Sleep -Seconds 900
'@
    $keeperChild = @'
param([string]$Common, [string]$CaseRoot, [string]$Ready)
$ErrorActionPreference = 'Stop'
. $Common
Initialize-KeeperRun
[IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = $CaseRoot }) -Path $Ready), (Split-Path -Leaf $script:temp))
Start-Sleep -Seconds 900
'@
    $harnessScript = Join-Path $caseRoot 'child-harness.ps1'
    $keeperScript = Join-Path $caseRoot 'child-keeper.ps1'
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $harnessScript), $harnessChild)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $keeperScript), $keeperChild)
    # Case 8's temp folder and its three children. Each dot-sources its home maker, then defines the seam (the
    # header, case 8), then makes its home as a run of that kind does.
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $lockTemp) | Out-Null
    $lockSeam = @'
function New-Item {
  [CmdletBinding()]
  param([string]$ItemType, [string]$Path, [switch]$Force)
  $item = Microsoft.PowerShell.Management\New-Item -ItemType $ItemType -Path $Path -Force:$Force
  $full = [IO.Path]::GetFullPath($Path).TrimEnd('\')
  $temp = [IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')
  if ($ItemType -eq 'Directory' -and (Split-Path -Parent $full) -eq $temp -and (Split-Path -Leaf $full) -cmatch '\Aagentspace-conformance-([0-9a-f]{12}|keeper-[0-9a-f]{32})\z') {
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = $CaseRoot }) -Path $Made), (Split-Path -Leaf $full))
    [void][IO.Directory]::CreateDirectory((Assert-ConformancePath -ConformanceHome ([pscustomobject]@{ Root = $full }) -Path (Join-Path $full 'agentspace-conformance.lock')))
  }
  return $item
}
'@
    $lockHarnessChild = @'
param([string]$Harness, [string]$CaseRoot, [string]$Made)
$ErrorActionPreference = 'Stop'
. $Harness
'@ + "`n" + $lockSeam + "`n" + @'
$h = New-ConformanceHome
'@
    $lockKeeperChild = @'
param([string]$Common, [string]$CaseRoot, [string]$Made)
$ErrorActionPreference = 'Stop'
. $Common
'@ + "`n" + $lockSeam + "`n" + @'
try {
  Initialize-KeeperRun
} finally {
  Remove-KeeperRunHome
}
'@
    $lockBoxChild = @'
param([string]$Common, [string]$CaseRoot, [string]$Made)
$ErrorActionPreference = 'Stop'
. $Common
'@ + "`n" + $lockSeam + "`n" + @'
$h = New-WtHome
'@
    $lockHarnessScript = Join-Path $caseRoot 'child-lockfail-harness.ps1'
    $lockKeeperScript = Join-Path $caseRoot 'child-lockfail-keeper.ps1'
    $lockBoxScript = Join-Path $caseRoot 'child-lockfail-box.ps1'
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $lockHarnessScript), $lockHarnessChild)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $lockKeeperScript), $lockKeeperChild)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $lockBoxScript), $lockBoxChild)
    # Case 9's temp folder and its two children. Neither sets $ErrorActionPreference, so each runs under Continue,
    # pwsh's default (the header, case 9). Each dot-sources its home maker, then defines the seam, then makes its
    # home, and prints one state line: whether the call threw, whether the root is recorded as made or locked in
    # its process, and its preference. The line names no path.
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $collideTemp) | Out-Null
    $collideSeam = @'
$script:CollideUsed = $false
function Join-Path {
  [CmdletBinding()]
  param([Parameter(Mandatory, Position = 0)][string]$Path, [Parameter(Mandatory, Position = 1)][AllowEmptyString()][string]$ChildPath)
  if (-not $script:CollideUsed -and $ChildPath -cmatch '\Aagentspace-conformance-[0-9a-f]{12}\z' -and [IO.Path]::GetFullPath($Path).TrimEnd('\') -eq [IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')) {
    $script:CollideUsed = $true
    $ChildPath = $Collide
  }
  return Microsoft.PowerShell.Management\Join-Path -Path $Path -ChildPath $ChildPath
}
'@
    $collideState = @'
$collideRoot = Microsoft.PowerShell.Management\Join-Path -Path $env:TEMP -ChildPath $Collide
Write-Host ('Case9: threw ' + $threw + '; made ' + (Test-ConformanceHomeMade -Root $collideRoot) + '; locked ' + (Test-ConformanceHomeLocked -Root $collideRoot) + '; preference ' + $ErrorActionPreference)
'@
    $collideHarnessChild = @'
param([string]$Harness, [string]$CaseRoot, [string]$Collide)
. $Harness
'@ + "`n" + $collideSeam + "`n" + @'
$threw = $false
try { $h = New-ConformanceHome } catch { $threw = $true }
'@ + "`n" + $collideState
    $collideBoxChild = @'
param([string]$Common, [string]$CaseRoot, [string]$Collide)
. $Common
'@ + "`n" + $collideSeam + "`n" + @'
$threw = $false
try { $h = New-WtHome } catch { $threw = $true }
'@ + "`n" + $collideState
    $collideHarnessScript = Join-Path $caseRoot 'child-collide-harness.ps1'
    $collideBoxScript = Join-Path $caseRoot 'child-collide-box.ps1'
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $collideHarnessScript), $collideHarnessChild)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $collideBoxScript), $collideBoxChild)
  } catch { throw 'SETUP: The case''s own folder, its temp folder or its child scripts could not be made.' }

  # Three runs at once: the live one, and the two that are stopped from outside. Each one's run sweep finds the
  # others' homes held or not yet locked, and leaves them.
  $readyLive = Join-Path $caseRoot 'ready-live.txt'
  $readyKilledH = Join-Path $caseRoot 'ready-killed-harness.txt'
  $readyKilledK = Join-Path $caseRoot 'ready-killed-keeper.txt'
  $live = Start-SweepChild $harnessScript @($harnessPath, $caseRoot, $readyLive)
  $killedH = Start-SweepChild $harnessScript @($harnessPath, $caseRoot, $readyKilledH)
  $killedK = Start-SweepChild $keeperScript @($keeperCommon, $caseRoot, $readyKilledK)
  $liveName = Wait-SweepReady $readyLive $live $harnessForm
  $killedHName = Wait-SweepReady $readyKilledH $killedH $harnessForm
  $killedKName = Wait-SweepReady $readyKilledK $killedK $keeperForm
  if (-not $liveName -or -not $killedHName -or -not $killedKName) { throw 'SETUP: A child run did not make its home and report it within 120 seconds.' }
  foreach ($p in @($killedH, $killedK)) {
    Stop-Process -InputObject $p -Force
    if (-not $p.WaitForExit(30000)) { throw 'SETUP: A child run that was stopped did not exit within 30 seconds.' }
  }
  $liveDir = Join-Path $caseTemp $liveName
  $killedHDir = Join-Path $caseTemp $killedHName
  $killedKDir = Join-Path $caseTemp $killedKName
  if (-not (Test-Path -LiteralPath $killedHDir) -or -not (Test-Path -LiteralPath $killedKDir) -or -not (Test-Path -LiteralPath (Join-Path $killedHDir $script:ConformanceHomeLockName)) -or -not (Test-Path -LiteralPath (Join-Path $killedKDir $script:ConformanceHomeLockName))) {
    throw 'SETUP: A stopped run''s home, or its lock file, was not there before the sweep.'
  }

  # The plants. The near misses and the partial case each hold an openable lock file; the lock-less folder is made
  # last, a moment before the sweep.
  $nearUpper = New-PlantedHome ('agentspace-conformance-' + (New-HexName 11) + 'A') -WithLock -Files @('data.txt')
  $nearLong = New-PlantedHome ('agentspace-conformance-' + (New-HexName 13)) -WithLock -Files @('data.txt')
  $partial = New-PlantedHome ('agentspace-conformance-' + (New-HexName 12)) -WithLock -Files @('held.txt', 'other.txt')
  $heldStream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $partial 'held.txt')), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)

  # Case 5's two junctions, when one can be made (a probe in the case's folder, outside its temp folder, says):
  # a home with one inside, and a name that is one.
  $innerTarget = Join-Path $caseRoot 'targets\inner'
  $wholeTarget = Join-Path $caseRoot 'targets\whole'
  $innerHome = $null
  $wholeLink = Join-Path $caseTemp ('agentspace-conformance-keeper-' + (New-HexName 32))
  $junctions = $true
  try {
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $caseRoot 'targets\probe-target')) | Out-Null
    New-Item -ItemType Junction -Path (Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $caseRoot 'targets\probe')) -Target (Join-Path $caseRoot 'targets\probe-target') | Out-Null
  } catch { $junctions = $false }
  if ($junctions) {
    try {
      New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $innerTarget) | Out-Null
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $innerTarget 'keep.txt')), 'kept')
      New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $wholeTarget) | Out-Null
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $wholeTarget 'keep.txt')), 'kept')
      [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $wholeTarget $script:ConformanceHomeLockName)), [byte[]]@())
      $innerHome = New-PlantedHome ('agentspace-conformance-' + (New-HexName 12)) -WithLock -Files @('data.txt')
      New-Item -ItemType Junction -Path (Assert-ConformancePath -ConformanceHome $case -Path (Join-Path $innerHome 'link')) -Target $innerTarget | Out-Null
      New-Item -ItemType Junction -Path (Assert-ConformancePath -ConformanceHome $case -Path $wholeLink) -Target $wholeTarget | Out-Null
    } catch { throw 'SETUP: A junction could be made, but the junction plants could not.' }
  }
  # The folders of the exact form: the three runs' homes, the lock-less folder and the partial case's, and the two
  # junction plants when they were made.
  $exactForm = if ($junctions) { 7 } else { 5 }

  $lockless = New-PlantedHome ('agentspace-conformance-' + (New-HexName 12)) -Files @('data.txt')

  # The sweep under test, once with everything planted.
  $first = $null
  $threw = $false
  try { $first = Invoke-CaseSweep } catch { $threw = $true }
  if ($threw -or $null -eq $first) {
    Write-Case 'The sweep returns its counts without a throw while a removal fails partway (6a)' $false 'The sweep threw.'
    throw 'SETUP: The sweep under test threw, so no other case can be read.'
  }
  $counts = "removed $($first.Removed), no lock $($first.NoLock), held $($first.Held), refused $($first.Refused), partial $($first.Partial)"

  # 1. The killed runs' homes.
  Write-Case 'A home of the harness''s form whose owner was stopped from outside is removed by a later sweep (1a)' (-not (Test-Path -LiteralPath $killedHDir)) 'The stopped run''s home is still there.'
  Write-Case 'A home of the keeper suite''s form whose owner was stopped from outside is removed by a later sweep (1b)' (-not (Test-Path -LiteralPath $killedKDir)) 'The stopped run''s home is still there.'
  Write-Case 'The sweep counts the two stopped runs'' homes removed (1c)' ($first.Removed -eq 2) "Counts: $counts."

  # 2. The live run's home.
  $liveKept = (Test-Path -LiteralPath $liveDir -PathType Container) -and (Test-Path -LiteralPath (Join-Path $liveDir $script:ConformanceHomeLockName) -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $liveDir 'home') -PathType Container) -and -not $live.HasExited
  Write-Case 'A live run''s home is left, with its lock file and its home folder, while another sweep runs beside it (2a)' $liveKept 'The live run''s home, its lock file or its home folder is gone, or the run stopped.'
  Write-Case 'The sweep counts the live run''s home held (2b)' ($first.Held -eq 1) "Counts: $counts."

  # 3. The lock-less folder.
  Write-Case 'A folder of the exact form with no lock file, made a second before the sweep, is left with what it holds (3a)' (Test-Kept (Join-Path $lockless 'data.txt')) 'The lock-less folder or its file is gone or changed.'
  Write-Case 'The sweep counts the lock-less folder left without a lock (3b)' ($first.NoLock -eq 1) "Counts: $counts."

  # 4. The near misses.
  $upperKept = (Test-Kept (Join-Path $nearUpper 'data.txt')) -and (Test-Path -LiteralPath (Join-Path $nearUpper $script:ConformanceHomeLockName) -PathType Leaf)
  $longKept = (Test-Kept (Join-Path $nearLong 'data.txt')) -and (Test-Path -LiteralPath (Join-Path $nearLong $script:ConformanceHomeLockName) -PathType Leaf)
  Write-Case 'A folder one character off the form, an upper-case hex digit, with an openable lock file, is left (4a)' $upperKept 'The near miss, its lock file or its file is gone or changed.'
  Write-Case 'A folder one character off the form, a thirteenth hex digit, with an openable lock file, is left (4b)' $longKept 'The near miss, its lock file or its file is gone or changed.'
  $sum = $first.Removed + $first.NoLock + $first.Held + $first.Refused + $first.Partial
  Write-Case "Neither near miss is counted as a home: the counts sum to the $exactForm folders of the exact form (4c)" ($sum -eq $exactForm) "Counts: $counts, sum $sum."

  # 5. The junctions.
  $names5 = @(
    'A home with a junction inside is left, the junction and the folder it points at untouched (5a)',
    'A name of the exact form that is a junction is left, the folder it points at untouched (5b)',
    'The sweep counts both junction plants refused (5c)')
  if (-not $junctions) {
    foreach ($n in $names5) { Write-Skipped $n 'No junction could be made in the case''s folder.' }
  } else {
    $innerKept = (Test-Path -LiteralPath (Join-Path $innerHome 'link')) -and (Test-Kept (Join-Path $innerTarget 'keep.txt')) -and (Test-Path -LiteralPath (Join-Path $innerHome $script:ConformanceHomeLockName) -PathType Leaf) -and (Test-Kept (Join-Path $innerHome 'data.txt'))
    $wholeItem = Get-Item -LiteralPath $wholeLink -Force -ErrorAction SilentlyContinue
    $wholeKept = ($null -ne $wholeItem) -and (($wholeItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) -and (Test-Kept (Join-Path $wholeTarget 'keep.txt')) -and (Test-Path -LiteralPath (Join-Path $wholeTarget $script:ConformanceHomeLockName) -PathType Leaf)
    Write-Case $names5[0] $innerKept 'The home, its lock or file, the junction or the folder it points at changed.'
    Write-Case $names5[1] $wholeKept 'The junction, or the lock file or file of the folder it points at, changed.'
    Write-Case $names5[2] ($first.Refused -eq 2) "Counts: $counts."
  }

  # 6. The removal that fails partway.
  $partialKept = (Test-Path -LiteralPath $partial -PathType Container) -and (Test-Path -LiteralPath (Join-Path $partial $script:ConformanceHomeLockName) -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $partial 'held.txt') -PathType Leaf)
  Write-Case 'A removal that fails partway leaves the folder and its lock, is counted, and the sweep returns without a throw (6a)' ($partialKept -and $first.Partial -eq 1) "The folder, its lock or the held file is gone, or the count is wrong. Counts: $counts."
  $heldStream.Dispose()
  $heldStream = $null
  $second = $null
  try { $second = Invoke-CaseSweep } catch { $second = $null }
  $secondOk = ($null -ne $second) -and -not (Test-Path -LiteralPath $partial) -and $second.Removed -eq 1
  $secondCounts = if ($null -ne $second) { "removed $($second.Removed), no lock $($second.NoLock), held $($second.Held), refused $($second.Refused), partial $($second.Partial)" } else { 'none, the sweep threw' }
  Write-Case 'Once the file is released, a later sweep removes the folder the first left partway (6b)' $secondOk "Counts of the later sweep: $secondCounts."

  # 7. The count line.
  $line = Format-ConformanceSweepLine -Counts $first
  $want = "Sweep: removed $($first.Removed) leaked home(s); left $($first.NoLock) without a lock, $($first.Held) held, $($first.Refused) refused and $($first.Partial) not fully removed."
  Write-Case 'The count line is the fixed format, counts only (7a)' ($line -ceq $want -and $line -cmatch '\ASweep: removed \d+ leaked home\(s\); left \d+ without a lock, \d+ held, \d+ refused and \d+ not fully removed\.\z') 'The count line is not the fixed format.'
  $zero = Format-ConformanceSweepLine -Counts ([pscustomobject]@{ Removed = 0; NoLock = 0; Held = 0; Refused = 0; Partial = 0 })
  Write-Case 'A sweep whose counts are all zero gives no line (7b)' ([string]::IsNullOrEmpty($zero)) 'A line was given for zero counts.'

  # 8. A home whose owner lock cannot be made, in each home maker, one child after another in case 8's own temp
  # folder, with a sweep of it before and after.
  $before = $null
  try { $before = Invoke-CaseSweep $lockTemp } catch { $before = $null }
  if ($null -eq $before) { throw 'SETUP: The sweep of case 8''s temp folder before its children threw.' }
  $sweepLines = 0
  $forms8 = @(
    [pscustomobject]@{ Script = $lockHarnessScript; Common = $harnessPath; Made = (Join-Path $caseRoot 'made-harness.txt'); What = 'the harness''s New-ConformanceHome'; Line = '8a'; Gone = '8b' },
    [pscustomobject]@{ Script = $lockKeeperScript; Common = $keeperCommon; Made = (Join-Path $caseRoot 'made-keeper.txt'); What = 'the keeper suite''s Initialize-KeeperRun, with Remove-KeeperRunHome in its finally'; Line = '8c'; Gone = '8d' },
    [pscustomobject]@{ Script = $lockBoxScript; Common = $boxCommon; Made = (Join-Path $caseRoot 'made-box.txt'); What = 'box\windows\tests'' New-WtHome'; Line = '8e'; Gone = '8f' })
  foreach ($f in $forms8) {
    $r = Invoke-LockFailChild $f.Script @($f.Common, $caseRoot, $f.Made) $lockTemp
    $failLines = @($r.Lines | Where-Object { $_ -ceq $lockFailLine }).Count
    $sweepLines += @($r.Lines | Where-Object { $_ -clike 'Sweep: *' }).Count
    Write-Case "A home whose owner lock cannot be made, in $($f.What): the fixed FAIL line is printed once and the run stops ($($f.Line))" ($failLines -eq 1 -and $r.ExitCode -ne 0) "The FAIL line was printed $failLines time(s), and the run exited with code $($r.ExitCode)."
    $madeName = ''
    if (Test-Path -LiteralPath $f.Made -PathType Leaf) { $madeName = [IO.File]::ReadAllText($f.Made).Trim() }
    $named = $madeName -cmatch '\Aagentspace-conformance-([0-9a-f]{12}|keeper-[0-9a-f]{32})\z'
    $gone = $named -and -not (Test-Path -LiteralPath (Join-Path $lockTemp $madeName))
    $why = if (-not $named) { 'The child named no home it made, so its lock''s failure was not planted.' } else { 'The folder the run made is still there after the run ended.' }
    Write-Case "A home whose owner lock cannot be made, in $($f.What): the folder the run made is removed by its own run ($($f.Gone))" $gone $why
  }
  $after = $null
  try { $after = Invoke-CaseSweep $lockTemp } catch { $after = $null }
  $left = @(Get-ChildItem -LiteralPath $lockTemp -Force -Name -ErrorAction SilentlyContinue).Count
  $zeroAfter = ($null -ne $after) -and ($after.Removed + $after.NoLock + $after.Held + $after.Refused + $after.Partial -eq 0)
  $sameAsBefore = ($null -ne $after) -and $after.Removed -eq $before.Removed -and $after.NoLock -eq $before.NoLock -and $after.Held -eq $before.Held -and $after.Refused -eq $before.Refused -and $after.Partial -eq $before.Partial
  $afterCounts = if ($null -ne $after) { "removed $($after.Removed), no lock $($after.NoLock), held $($after.Held), refused $($after.Refused), partial $($after.Partial)" } else { 'none, the sweep threw' }
  Write-Case 'After the three runs whose locks could not be made, a sweep counts nothing, as before them: no removal, no folder without a lock; the folder is empty and no run printed a sweep line (8g)' ($zeroAfter -and $sameAsBefore -and $left -eq 0 -and $sweepLines -eq 0) "Counts after: $afterCounts; $left item(s) left; $sweepLines sweep line(s) printed."

  # 9. A home's root whose name already exists, another run's live home: the case's folder of the harness's form
  # in case 9's own temp folder, with three marker files and an owner lock the case holds, as a live run would. Each
  # child, under Continue, is made to name its root after it (the header, case 9). The markers are made before the
  # lock, and placed so that a removal that stops at the held lock meets one of them first (the header, case 9).
  $collideName = 'agentspace-conformance-' + (New-HexName 12)
  $collideDir = Join-Path $collideTemp $collideName
  $collideLock = Join-Path $collideDir $script:ConformanceHomeLockName
  $markerDir = Join-Path $collideDir 'marker-dir'
  $markers = @((Join-Path $collideDir 'a-marker.txt'), (Join-Path $markerDir 'marker.txt'), (Join-Path $collideDir 'marker.txt'))
  try {
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $collideDir) | Out-Null
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $case -Path $markerDir) | Out-Null
    foreach ($m in $markers) { [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $case -Path $m), 'kept') }
    $collideStream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $case -Path $collideLock), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  } catch { throw 'SETUP: Case 9''s folder, its markers or its held lock could not be made.' }
  $wantState = 'Case9: threw True; made False; locked False; preference Continue'
  $forms9 = @(
    [pscustomobject]@{ Script = $collideHarnessScript; Common = $harnessPath; What = 'the harness''s New-ConformanceHome'; Whole = '9a'; Line = '9b'; Unrecorded = '9c' },
    [pscustomobject]@{ Script = $collideBoxScript; Common = $boxCommon; What = 'box\windows\tests'' New-WtHome'; Whole = '9d'; Line = '9e'; Unrecorded = '9f' })
  foreach ($f in $forms9) {
    $r = Invoke-LockFailChild $f.Script @($f.Common, $caseRoot, $collideName) $collideTemp
    $inside = @(Get-ChildItem -LiteralPath $collideDir -Force -Name -ErrorAction SilentlyContinue)
    $inMarkerDir = @(Get-ChildItem -LiteralPath $markerDir -Force -Name -ErrorAction SilentlyContinue)
    $inTemp = @(Get-ChildItem -LiteralPath $collideTemp -Force -Name -ErrorAction SilentlyContinue)
    $keptMarkers = @($markers | Where-Object { Test-Kept $_ }).Count
    $whole = $keptMarkers -eq $markers.Count -and (Test-Path -LiteralPath $collideLock -PathType Leaf) -and $inside.Count -eq 4 -and $inMarkerDir.Count -eq 1 -and -not $collideStream.SafeFileHandle.IsClosed -and $inTemp.Count -eq 1
    Write-Case "A home's root whose name is another run's live home, in $($f.What) under Continue: that home is left whole, its three markers and its lock only, the lock still held by its owner, and nothing else is made in the temp folder ($($f.Whole)) (plant p9-root-no-stop)" $whole "The home holds $($inside.Count) item(s), its marker folder $($inMarkerDir.Count), the temp folder $($inTemp.Count); $keptMarkers of the $($markers.Count) markers are as written; its lock file is there: $(Test-Path -LiteralPath $collideLock -PathType Leaf); its lock is still held: $(-not $collideStream.SafeFileHandle.IsClosed)."
    $rootLines = @($r.Lines | Where-Object { $_ -ceq $rootFailLine }).Count
    $lockLines = @($r.Lines | Where-Object { $_ -ceq $lockFailLine }).Count
    $state = @($r.Lines | Where-Object { $_ -clike 'Case9: *' })
    $threw = $state.Count -eq 1 -and $state[0] -clike 'Case9: threw True;*'
    Write-Case "A home's root whose name is another run's live home, in $($f.What) under Continue: the call throws, with the root's fixed FAIL line once and the lock's never ($($f.Line)) (plant p9-root-no-stop)" ($rootLines -eq 1 -and $lockLines -eq 0 -and $threw) "The root's FAIL line was printed $rootLines time(s) and the lock's $lockLines time(s), and the call $(if ($threw) { 'threw' } else { 'did not throw, or the child gave no state line' })."
    $stateText = if ($state.Count -eq 1) { $state[0] } else { "$($state.Count) state line(s)" }
    Write-Case "A home's root whose name is another run's live home, in $($f.What) under Continue: the root is neither recorded as made nor locked in the run's process ($($f.Unrecorded)) (plant p9-root-no-stop)" ($state.Count -eq 1 -and $state[0] -ceq $wantState) "The child's state: $stateText."
  }

  # 10. The reader of a file that is still being written. This process writes it, as a stand-in's cmd.exe does.
  $openFile = Join-Path $caseRoot 'still-written.txt'
  $writer = [IO.File]::Open($openFile, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite)
  try {
    $writer.Write([Text.Encoding]::ASCII.GetBytes("one`r`n`r`ntwo`r`nthr"))
    $writer.Flush()
    $plain = try { [void][IO.File]::ReadAllLines($openFile); 'read it' } catch { 'failed' }
    $first = @(Read-ConformanceLines $openFile) -join '|'
    $writer.Write([Text.Encoding]::ASCII.GetBytes("ee`r`n"))
    $writer.Flush()
    $second = @(Read-ConformanceLines $openFile) -join '|'
  } finally { $writer.Dispose() }
  $none = @(Read-ConformanceLines ($openFile + '.none')).Count
  Write-Case 'Read-ConformanceLines reads a file that is open to write, where ReadAllLines fails, passes over a last line with no end, and gives nothing for a file that is not there (10a)' ($plain -ceq 'failed' -and $first -ceq 'one||two' -and $second -ceq 'one||two|three' -and $none -eq 0) "ReadAllLines $plain; first '$first', then '$second'; $none line(s) of no file."
} catch {
  $msg = [string]$_.Exception.Message
  $why = if ($msg.StartsWith('SETUP: ')) { $msg.Substring(7) } else { "An unexpected error ($($_.Exception.GetType().Name)) at line $($_.InvocationInfo.ScriptLineNumber)." }
  Write-ConformanceResult -Name "$sec`: The check ran to its end without an unexpected error" -Status FAIL -Reason $why
} finally {
  $env:TEMP = $savedTemp
  $env:TMP = $savedTmp
  if ($null -ne $heldStream) { try { $heldStream.Dispose() } catch { } }
  if ($null -ne $collideStream) { try { $collideStream.Dispose() } catch { } }
  foreach ($p in $children) {
    try { if (-not $p.HasExited) { Stop-Process -InputObject $p -Force; [void]$p.WaitForExit(30000) } } catch { }
  }
  # The case's own folder: its junctions first, each removed as a link through its checked parent, so that no
  # delete follows one; then the folder, through Assert-ConformanceHomeRoot at the call, with retries.
  if (Test-Path -LiteralPath $caseRoot) {
    try {
      foreach ($j in @(Get-ChildItem -LiteralPath $caseRoot -Recurse -Force -Attributes ReparsePoint -ErrorAction SilentlyContinue)) {
        [IO.Directory]::Delete((Join-Path (Assert-ConformancePath -ConformanceHome $case -Path (Split-Path -Parent $j.FullName)) $j.Name), $false)
      }
    } catch { }
    for ($attempt = 0; $attempt -lt 5 -and (Test-Path -LiteralPath $caseRoot); $attempt++) {
      try { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $caseRoot) -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 300 }
    }
    if (Test-Path -LiteralPath $caseRoot) { Write-ConformanceResult -Name "$sec`: The case's own folder is removed" -Status FAIL -Reason 'The case''s own folder could not be removed.' }
  }
}
Exit-ConformanceRun
