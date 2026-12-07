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
# which is the TEMP and TMP of every child it starts and the process's own $env:TEMP for each sweep it calls,
# put back in a finally. It never sweeps, opens or locks anything in the process's own temp folder: it calls no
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
#
# Each case's plant, one edit to the harness (conformance/lease-cli/harness.ps1), that makes it FAIL:
#   1. Remove-ConformanceLeakedHome opens the lock with [IO.FileMode]::CreateNew in place of Open: every lock
#      reads as held, so neither killed home is removed (1a, 1b and 1c FAIL).
#   2. New-ConformanceHomeRoot's `$locks[$full] = $stream` becomes `$stream.Dispose()`: no owner keeps its lock
#      open, so the live run's home is removed (2a and 2b FAIL).
#   3. Remove-ConformanceLeakedHome opens the lock with [IO.FileMode]::OpenOrCreate in place of Open: a lock-less
#      folder gets a lock and is removed (3a and 3b FAIL).
#   4. Test-ConformanceHomeForm's -cmatch becomes -match: the upper-case near miss matches and is removed (4a
#      and 4c FAIL). Dropping the 12-hex form's \z instead removes the 13-digit one (4b and 4c FAIL).
#   5. Get-ConformanceSweepEntries loses its line that returns Refused at a reparse point: the inner junction is
#      then refused only at the delete, counted not fully removed, not refused (5c FAILs).
#   6. Remove-ConformanceLeakedHome's first `return 'Partial'` becomes `throw`: the sweep throws (6a FAILs).
#   7. Format-ConformanceSweepLine's text starts `sweep:` in place of `Sweep:` (7a FAILs); dropping its
#      all-zero return gives a line for zero counts (7b FAILs).
#
# Output: one line per result, fixed reasons and counts only, never a path. A setup that fails prints one
# fixed FAIL line, never PowerShell's error text.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-home-sweep.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')

$sec = 'test-home-sweep.ps1'
$harnessPath = Join-Path $PSScriptRoot 'harness.ps1'
$keeperCommon = Join-Path (Split-Path -Parent $PSScriptRoot) 'keeper\keeper-common.ps1'
$caseRoot = Join-Path ([IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')) ('agentspace-conformance-sweep-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
$case = [pscustomobject]@{ Root = $caseRoot }
$caseTemp = Join-Path $caseRoot 'temp'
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

# Runs the sweep under test with the case's temp folder as $env:TEMP and TMP, put back after.
function Invoke-CaseSweep {
  try {
    $env:TEMP = $caseTemp
    $env:TMP = $caseTemp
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
} catch {
  $msg = [string]$_.Exception.Message
  $why = if ($msg.StartsWith('SETUP: ')) { $msg.Substring(7) } else { "An unexpected error ($($_.Exception.GetType().Name)) at line $($_.InvocationInfo.ScriptLineNumber)." }
  Write-ConformanceResult -Name "$sec`: The check ran to its end without an unexpected error" -Status FAIL -Reason $why
} finally {
  $env:TEMP = $savedTemp
  $env:TMP = $savedTmp
  if ($null -ne $heldStream) { try { $heldStream.Dispose() } catch { } }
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
