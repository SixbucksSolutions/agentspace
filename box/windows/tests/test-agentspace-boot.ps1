#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-boot.ps1 (E0.12-T03-S07, #0260; D96; architect's pin P17), written from
# docs/operator.md, "The boot task" and "The tests' seams", and not from the script: the boot task
# removes exactly the files operator.md lists (lease-horizon, last-active and busy from the idle
# state folder; patched and patch-failed from the patch state folder), keeps last-patch-reboot, writes
# boot.log, and in place of growing C: and of starting the patch task writes `partition-grown` and
# `patch-started` in the patch state folder and exits 0. It also stamps the proof of life (E1.05-T01-S02,
# #0431; D153 F11, F12; D156 T9): under the seam, `alive` in the patch state folder, made when missing and
# its last write time set to now, with a failure logged and no change to the exit code.
#
# Whether C: has anything to grow (E1.19-T01-S04, #0649): under the seam the script reads what the machine would say of
# its disks from disk-facts.json in the patch state folder, and boot.log's lines give the order. A plain answer that
# there is nothing starts the patch run with no grow; a grow that is due comes before it; and an answer that cannot be
# read, or is not plain, goes the grow's way. What a machine really says is a live check's.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_IDLE_STATE and AGENTSPACE_PATCH_STATE, set
# together. Under the seam the script touches nothing outside those two folders. The script's folder is
# -ScriptDir (default: box/windows beside this folder).
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptName = 'agentspace-boot'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome

$idleFiles = @('lease-horizon', 'last-active', 'busy')
$patchFiles = @('patched', 'patch-failed')

# A case: an idle state folder and a patch state folder, each with the files listed seeded (when
# -Seed) and, beside them, files the boot task MUST leave.
function New-WtBoot {
  param([switch]$Seed)
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{
    Dir = $dir
    Idle = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'idle-state')
    Patch = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'patch-state')
    Outside = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'outside')
  }
  if ($Seed) {
    $t = (Get-WtUnixNow) - 600
    foreach ($n in $idleFiles) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Idle $n) -Text ("{0}`n" -f $t) }
    foreach ($n in $patchFiles) { Write-WtText -TestHome $testHome -Path (Join-Path $c.Patch $n) -Text ("{0}`n" -f $t) }
  }
  return $c
}

function Invoke-WtBoot {
  param([Parameter(Mandatory)]$Case, [hashtable]$Seam = $null)
  if ($null -eq $Seam) { $Seam = @{ AGENTSPACE_IDLE_STATE = $Case.Idle; AGENTSPACE_PATCH_STATE = $Case.Patch } }
  return Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Seam $Seam
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  Test-WtCase 'Removal: The three idle files are removed from the idle state folder' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    foreach ($n in $idleFiles) { Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Idle $n))) ("{0} MUST be removed from the idle state folder. {1}" -f $n, (Format-WtRun $r)) }
  }
  Test-WtCase 'Removal: The two markers are removed from the patch state folder' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    foreach ($n in $patchFiles) { Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Patch $n))) ("{0} MUST be removed from the patch state folder. {1}" -f $n, (Format-WtRun $r)) }
  }
  Test-WtCase 'Removal: last-patch-reboot is kept, byte for byte, with its last write time' {
    $c = New-WtBoot -Seed
    $p = Join-Path $c.Patch 'last-patch-reboot'
    $t = (Get-WtUnixNow) - 86400
    Write-WtText -TestHome $testHome -Path $p -Text ("{0}`n" -f $t) -WrittenUnix $t
    $bytes = Read-WtBytes -Path $p
    $mtime = (Get-Item -LiteralPath $p).LastWriteTimeUtc
    [void](Invoke-WtBoot -Case $c)
    Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) 'last-patch-reboot MUST be kept'
    Assert-WtBytes -Actual (Read-WtBytes -Path $p) -Expected $bytes -What 'last-patch-reboot'
    Assert-Wt ((Get-Item -LiteralPath $p).LastWriteTimeUtc -eq $mtime) 'last-patch-reboot MUST NOT be rewritten'
  }
  Test-WtCase 'Removal: Every other file in the two folders is left byte for byte' {
    $c = New-WtBoot -Seed
    $others = @{
      (Join-Path $c.Idle 'idle.log') = "a line`n"
      (Join-Path $c.Idle 'poweroff') = "1764000000`n"
      (Join-Path $c.Idle 'lease-horizon.old') = "1764000000`n"
      (Join-Path $c.Idle 'notes.txt') = "keep me`n"
      (Join-Path $c.Patch 'patch.log') = "a patch line`n"
      (Join-Path $c.Patch 'patched.keep') = "x`n"
      (Join-Path $c.Patch 'last-patch-reboot') = "1764000000`n"
      (Join-Path $c.Patch 'restart') = "1764000000`n"
    }
    foreach ($p in $others.Keys) { Write-WtText -TestHome $testHome -Path $p -Text $others[$p] }
    [void](Invoke-WtBoot -Case $c)
    foreach ($p in $others.Keys) {
      Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) ("{0} MUST be kept" -f (Split-Path -Leaf $p))
      Assert-WtBytes -Actual (Read-WtBytes -Path $p) -Expected ($script:WtUtf8.GetBytes($others[$p])) -What (Split-Path -Leaf $p)
    }
  }
  Test-WtCase 'Removal: A file whose name is not on the list stays in each folder' {
    $c = New-WtBoot -Seed
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Idle 'keepme') -Text "1`n"
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Patch 'keepme') -Text "1`n"
    [void](Invoke-WtBoot -Case $c)
    Assert-Wt ((Get-WtNames -Path $c.Idle) -contains 'keepme') 'An unlisted file in the idle state folder MUST stay'
    Assert-Wt ((Get-WtNames -Path $c.Patch) -contains 'keepme') 'An unlisted file in the patch state folder MUST stay'
  }
  Test-WtCase 'Removal: A listed name in the other folder is not removed (each folder has its own list)' {
    $c = New-WtBoot -Seed
    # patched belongs to the patch folder's list, lease-horizon to the idle folder's: swap them.
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Idle 'patched') -Text "idle-side`n"
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Patch 'lease-horizon') -Text "patch-side`n"
    [void](Invoke-WtBoot -Case $c)
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Idle 'patched')) 'patched in the idle state folder is not on that folder''s list and MUST stay'
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Patch 'lease-horizon')) 'lease-horizon in the patch state folder is not on that folder''s list and MUST stay'
  }
  Test-WtCase 'Removal: A file that is not there is no error' {
    $c = New-WtBoot
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
  }
  Test-WtCase 'Removal: Only some of the files being there is no error, and those go' {
    $c = New-WtBoot
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Idle 'busy') -Text "5`n"
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Patch 'patch-failed') -Text "5`n"
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Idle 'busy'))) 'busy MUST be removed'
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Patch 'patch-failed'))) 'patch-failed MUST be removed'
  }

  # --- Whether there is anything to grow (#0649) -------------------------------------------------------------------
  # One disk as a host has it: a boot partition of 100 MiB, and C: after it to the disk's end, whose size reads 5 MiB less.
  $mib = 1048576
  $gib = 1073741824
  function New-WtDiskFacts {
    return @{
      volume = 100 * $gib - 101 * $mib - 4096
      holds = @(@{ disk = 0; partition = 1 })
      partitions = @(@{ disk = 0; partition = 0; start = $mib; size = 100 * $mib }, @{ disk = 0; partition = 1; start = 101 * $mib; size = 100 * $gib - 101 * $mib })
      disks = @(@{ disk = 0; size = 100 * $gib - 5 * $mib })
    }
  }
  # One run with these facts, a hashtable or a text. Grew: whether it grew C:. Order: the lines of the grow and the patch.
  function Invoke-WtGrow {
    param([AllowNull()]$Facts)
    $c = New-WtBoot -Seed
    $file = Join-Path $c.Patch 'disk-facts.json'
    if ($Facts -is [string]) { Write-WtText -TestHome $testHome -Path $file -Text $Facts } elseif ($null -ne $Facts) { Write-WtJson -TestHome $testHome -Path $file -Object $Facts }
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    $lines = @(Get-WtLines -Text (Read-WtText -Path (Join-Path $c.Patch 'boot.log')) | ForEach-Object { ($_ -split ' ', 2)[1] })
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Patch 'patch-started') -PathType Leaf) ('The patch task MUST be started. {0}' -f (Format-WtRun $r))
    $order = @($lines | Where-Object { $_ -match '^(Grew C:|C: already fills|Started the patch task)' } | ForEach-Object { ($_ -split ',')[0] }) -join ' | '
    return [pscustomobject]@{ Grew = (Test-Path -LiteralPath (Join-Path $c.Patch 'partition-grown')); Order = $order; Lines = $lines }
  }
  $grewFirst = 'Grew C: | Started the patch task'
  Test-WtCase 'Grow (plant bg1-always): With C: at its disk''s end it grows nothing, says so, and starts the patch task' {
    $g = Invoke-WtGrow (New-WtDiskFacts)
    Assert-Wt (-not $g.Grew) 'partition-grown MUST NOT be written when there is nothing to grow'
    Assert-WtEqual $g.Order 'C: already fills its volume | Started the patch task' 'boot.log'
  }
  Test-WtCase 'Grow (plants bg2-never, bg8-patch-first): On a disk that was made larger it grows C:, and starts the patch task only after that' {
    $f = New-WtDiskFacts
    $f.disks[0].size = 120 * $gib
    $g = Invoke-WtGrow $f
    Assert-Wt $g.Grew 'partition-grown MUST be written when the disk is larger'
    Assert-WtEqual $g.Order $grewFirst 'boot.log'
  }
  Test-WtCase 'Grow (plant bg3-next): With another partition right after C:, room behind that one is nothing C: can take' {
    $f = New-WtDiskFacts
    $f.disks[0].size = 200 * $gib
    $f.partitions += @{ disk = 0; partition = 2; start = 100 * $gib; size = 1 * $gib }
    Assert-WtEqual (Invoke-WtGrow $f).Grew $false 'Whether it grew'
    $f.partitions[2].start = 110 * $gib
    Assert-WtEqual (Invoke-WtGrow $f).Grew $true 'Whether it grew, with 10 GiB between the two'
  }
  Test-WtCase 'Grow (plant bg4-filesystem): A partition whose filesystem is smaller goes the grow''s way, whose storage module decides' {
    $f = New-WtDiskFacts
    $f.volume = 60 * $gib
    Assert-WtEqual (Invoke-WtGrow $f).Order $grewFirst 'boot.log'
  }
  Test-WtCase 'Grow (plant bg5-wrong-disk): With two disks, an answer that names the other one''s partition for C: is not believed' {
    $f = New-WtDiskFacts
    $f.partitions += @{ disk = 1; partition = 0; start = $mib; size = 500 * $gib - 2 * $mib }
    $f.disks += @{ disk = 1; size = 500 * $gib }
    Assert-WtEqual (Invoke-WtGrow $f).Grew $false 'Whether it grew, with C: named rightly'
    $f.holds = @(@{ disk = 1; partition = 0 })
    Assert-WtEqual (Invoke-WtGrow $f).Order $grewFirst 'boot.log, with the larger disk named for C:'
    $f.partitions[2].size = 10 * $gib
    $f.disks[1].size = 10 * $gib + $mib
    Assert-WtEqual (Invoke-WtGrow $f).Order $grewFirst 'boot.log, with a smaller disk named for C:'
  }
  Test-WtCase 'Grow (plant bg7-first-disk): With C: on the second of two disks, that disk''s end decides and not the first one''s' {
    $f = New-WtDiskFacts
    foreach ($q in $f.partitions) { $q.disk = 1 }
    $f.holds[0].disk = 1
    $f.disks[0].disk = 1
    $f.disks = @(@{ disk = 0; size = 900 * $gib }) + $f.disks
    Assert-WtEqual (Invoke-WtGrow $f).Grew $false 'Whether it grew'
    $f.disks[1].size = 120 * $gib
    Assert-WtEqual (Invoke-WtGrow $f).Grew $true 'Whether it grew, once its own disk is larger'
  }
  $doubts = [ordered]@{
    'no file' = $null
    'a text that is no JSON' = 'not json'
    'an empty object' = '{}'
    'C: on no partition' = { $f = New-WtDiskFacts; $f.holds = @(); $f }
    'C: on two partitions' = { $f = New-WtDiskFacts; $f.holds += @{ disk = 0; partition = 0 }; $f }
    'a partition that is not listed' = { $f = New-WtDiskFacts; $f.partitions = @($f.partitions[0]); $f }
    'a disk that is not listed' = { $f = New-WtDiskFacts; $f.disks[0].disk = 3; $f }
    'a disk listed twice' = { $f = New-WtDiskFacts; $f.disks += $f.disks[0]; $f }
    'a disk of size 0' = { $f = New-WtDiskFacts; $f.disks[0].size = 0; $f }
    'a disk with no size' = { $f = New-WtDiskFacts; $f.disks[0].Remove('size'); $f }
  }
  foreach ($doubt in $doubts.Keys) {
    $doubtCopy = $doubt
    $plant = if (@('no file', 'a text that is no JSON') -contains $doubt) { 'bg6-doubt' } else { 'bg9-not-plain' }
    Test-WtCase ('Grow (plant {1}): An answer that cannot be read goes the grow''s way, before the patch task ({0})' -f $doubt, $plant) {
      $facts = $doubts[$doubtCopy]
      if ($facts -is [scriptblock]) { $facts = & $facts }
      $g = Invoke-WtGrow $facts
      Assert-Wt $g.Grew 'partition-grown MUST be written when the answer cannot be read'
      Assert-WtEqual $g.Order $grewFirst 'boot.log'
    }
  }

  Test-WtCase 'Stand-ins: In place of growing C: it writes partition-grown in the patch state folder, one Unix time and LF' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    $t = Read-WtUnixLine -Path (Join-Path $c.Patch 'partition-grown')
    Assert-Wt ($null -ne $t) ("partition-grown MUST be written in the patch state folder. {0}" -f (Format-WtRun $r))
    Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'partition-grown MUST hold the time as Unix seconds'
  }
  Test-WtCase 'Stand-ins: In place of starting the patch task it writes patch-started in the patch state folder, one Unix time and LF' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    $t = Read-WtUnixLine -Path (Join-Path $c.Patch 'patch-started')
    Assert-Wt ($null -ne $t) ("patch-started MUST be written in the patch state folder. {0}" -f (Format-WtRun $r))
    Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'patch-started MUST hold the time as Unix seconds'
  }
  Test-WtCase 'Stand-ins: Neither stand-in mark is written in the idle state folder' {
    $c = New-WtBoot -Seed
    [void](Invoke-WtBoot -Case $c)
    foreach ($n in @('partition-grown', 'patch-started')) { Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Idle $n))) ("{0} MUST be written in the patch state folder alone" -f $n) }
  }
  Test-WtCase 'Stand-ins: The patch task is started after the old markers are removed, so a marker it leaves is its own' {
    # patch-started and the removal both happen: no old marker is left beside the new mark.
    $c = New-WtBoot -Seed
    [void](Invoke-WtBoot -Case $c)
    $names = Get-WtNames -Path $c.Patch
    Assert-Wt ($names -contains 'patch-started') 'patch-started MUST be written'
    Assert-Wt (-not ($names -contains 'patched') -and -not ($names -contains 'patch-failed')) 'The old markers MUST be gone'
  }
  # D257 F7. Only a stand-in under the throwaway state folder can be called under this seam.
  function Invoke-WtScratchBoot([string]$Action, [switch]$Unmarked) {
    $c = New-WtBoot -Seed
    $mark = Join-Path $c.Patch 'fast-scratch'
    if (-not $Unmarked) { Write-WtText -TestHome $testHome -Path $mark -Text 'Keep this mark' }
    $standIn = @'
#Requires -Version 7
param([switch]$SetUp)
$ErrorActionPreference = 'Stop'
if (-not $SetUp -or $args.Count -ne 0) { exit 2 }
[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'scratch-called'), 'Called')
'@
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Patch 'scratch-stand-in.ps1') -Text ($standIn + "`n" + $Action)
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Boot exit code'
    Assert-WtEqual $r.Stdout '' 'Boot stdout'
    Assert-WtEqual $r.Stderr '' 'Boot stderr'
    foreach ($name in 'patch-started', 'alive') {
      Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Patch $name) -PathType Leaf) "$name MUST be written"
    }
    $called = Test-Path -LiteralPath (Join-Path $c.Patch 'scratch-called') -PathType Leaf
    Assert-WtEqual $called (-not $Unmarked) 'Scratch setup ran with -SetUp before patching'
    if (-not $Unmarked) {
      $started = Get-Item -LiteralPath (Join-Path $c.Patch 'scratch-started')
      $patch = Get-Item -LiteralPath (Join-Path $c.Patch 'patch-started')
      Assert-Wt ($started.LastWriteTimeUtc -le $patch.LastWriteTimeUtc) 'Scratch MUST start before patching'
    }
    if ($Unmarked) { Assert-Wt (-not (Test-Path -LiteralPath $mark)) 'No mark MUST be made by the boot task' }
    else { Assert-WtEqual (Read-WtText -Path $mark) 'Keep this mark' 'The mark after boot' }
    $lines = @(Get-WtLines -Text (Read-WtText -Path (Join-Path $c.Patch 'boot.log')) | Where-Object { $_ -match 'scratch' })
    return ($lines -join '|')
  }

  Test-WtCase 'Scratch (plant ws-unmarked): Without a mark even a GPU disk is left to the project' {
    Assert-WtEqual (Invoke-WtScratchBoot 'exit 0' -Unmarked) '' 'Scratch log'
  }
  Test-WtCase 'Scratch (plant ws-boot): A marked host calls the command before patching and logs the elapsed time' {
    $line = Invoke-WtScratchBoot '"Ready"; exit 0'
    Assert-Wt ($line -match '^[^|]+ Scratch setup succeeded after [0-9]+ ms$') 'One timed success MUST be logged'
  }
  Test-WtCase 'Scratch (plant ws-wait): Patching and the proof can run while setup is still running' {
    $line = Invoke-WtScratchBoot @'
foreach ($name in 'patch-started', 'alive') {
  $path = Join-Path $PSScriptRoot $name
  for ($i = 0; $i -lt 50 -and -not [IO.File]::Exists($path); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not [IO.File]::Exists($path)) { exit 3 }
}
exit 0
'@
    Assert-Wt ($line -match 'Scratch setup succeeded') 'SSH MUST NOT wait for scratch'
  }
  Test-WtCase 'Scratch (plant ws-absent): On a machine with no local disk the mark does nothing' {
    Assert-WtEqual (Invoke-WtScratchBoot '[Console]::Error.WriteLine("No instance storage disk is present."); exit 1') '' 'Scratch log'
  }
  Test-WtCase 'Scratch (plant ws-failure): A failure gives one log line and the rest of boot runs' {
    $line = Invoke-WtScratchBoot '[Console]::Error.WriteLine("Occupied"); exit 1'
    Assert-Wt ($line -match '^[^|]+ Scratch setup failed with exit 1 after [0-9]+ ms$') 'One failure MUST be logged'
  }
  Test-WtCase 'Scratch (plant ws-timeout): A stalled child cannot prevent patching or the proof of life' {
    $line = Invoke-WtScratchBoot 'Start-Sleep -Seconds 16; exit 0'
    Assert-Wt ($line -match '^[^|]+ Scratch setup timed out after [0-9]+ ms$') 'One timeout MUST be logged'
  }

  # --- The proof of life (D153 F11, F12; D156 T9) -----------------------------------------------------------------
  Test-WtCase 'T9 [B-STAMP]: With no proof file the boot task makes alive in the patch state folder, empty, with a last write time of now' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    $alive = Join-Path $c.Patch 'alive'
    Assert-Wt (Test-Path -LiteralPath $alive -PathType Leaf) ("alive MUST be made in the patch state folder. {0}" -f (Format-WtRun $r))
    Assert-WtEqual ((Get-Item -LiteralPath $alive).Length) 0 'alive size'
    $written = [DateTimeOffset]::new((Get-Item -LiteralPath $alive).LastWriteTimeUtc).ToUnixTimeSeconds()
    Assert-Wt ([math]::Abs($written - (Get-WtUnixNow)) -lt 300) 'alive MUST have a last write time of now'
  }
  Test-WtCase 'T9 [B-STAMP]: A proof file from before is kept, byte for byte, and its last write time is set to now' {
    $c = New-WtBoot -Seed
    $alive = Join-Path $c.Patch 'alive'
    Write-WtText -TestHome $testHome -Path $alive -Text "from the last boot`n" -WrittenUnix ((Get-WtUnixNow) - 86400)
    [void](Invoke-WtBoot -Case $c)
    Assert-WtBytes -Actual (Read-WtBytes -Path $alive) -Expected ($script:WtUtf8.GetBytes("from the last boot`n")) -What 'alive'
    $written = [DateTimeOffset]::new((Get-Item -LiteralPath $alive).LastWriteTimeUtc).ToUnixTimeSeconds()
    Assert-Wt ([math]::Abs($written - (Get-WtUnixNow)) -lt 300) 'alive MUST be stamped now, not left a day old'
  }
  Test-WtCase 'T9: The stamp is logged, and is not written in the idle state folder' {
    $c = New-WtBoot -Seed
    [void](Invoke-WtBoot -Case $c)
    $log = Read-WtText -Path (Join-Path $c.Patch 'boot.log')
    Assert-Wt ($log -match '(?m) Stamped the proof of life$') ("boot.log MUST say the proof of life was stamped: {0}" -f $log)
    Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $c.Idle 'alive'))) 'alive MUST be written in the patch state folder alone'
  }
  Test-WtCase 'T9: A stamp that fails is logged, stops nothing, and the boot task exits 0' {
    $c = New-WtBoot -Seed
    [void](New-WtFolder -TestHome $testHome -Path (Join-Path $c.Patch 'alive'))
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    $log = Read-WtText -Path (Join-Path $c.Patch 'boot.log')
    Assert-Wt ($log -match '(?m) Could not stamp the proof of life: ') ("boot.log MUST say the stamp failed: {0}" -f $log)
    Assert-Wt ($log -match '(?m) Boot task finished$') 'The boot task MUST go on to finish'
    Assert-Wt (Test-Path -LiteralPath (Join-Path $c.Patch 'patch-started') -PathType Leaf) 'patch-started MUST still be written'
  }
  Test-WtCase 'Run: It exits 0' {
    $c = New-WtBoot -Seed
    $r = Invoke-WtBoot -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
  }
  Test-WtCase 'Log: boot.log is written in the patch state folder, with a line holding the date in UTC' {
    $c = New-WtBoot -Seed
    [void](Invoke-WtBoot -Case $c)
    $log = Join-Path $c.Patch 'boot.log'
    Assert-Wt (Test-Path -LiteralPath $log -PathType Leaf) 'boot.log MUST be written in the patch state folder'
    $first = (Get-WtLines -Text (Read-WtText -Path $log))[0]
    Assert-Wt ($first -match '\d{4}-\d{2}-\d{2}') ("A log line MUST hold the date in UTC: {0}" -f $first)
  }
  Test-WtCase 'Log: A run again appends to boot.log, a line at a time' {
    $c = New-WtBoot -Seed
    [void](Invoke-WtBoot -Case $c)
    $log = Join-Path $c.Patch 'boot.log'
    $first = Read-WtText -Path $log
    [void](Invoke-WtBoot -Case $c)
    $second = Read-WtText -Path $log
    Assert-Wt ($second.StartsWith($first) -and $second.Length -gt $first.Length) 'boot.log MUST be appended to, never rewritten'
  }
  Test-WtCase 'Log: A log that grew past 1 MiB is renamed over boot.log.1 before the next line' {
    $c = New-WtBoot -Seed
    $big = [byte[]]::new(1100000)
    [Array]::Fill($big, [byte]98)
    Write-WtBytes -TestHome $testHome -Path (Join-Path $c.Patch 'boot.log') -Bytes $big
    [void](Invoke-WtBoot -Case $c)
    $rolled = Join-Path $c.Patch 'boot.log.1'
    Assert-Wt (Test-Path -LiteralPath $rolled -PathType Leaf) 'boot.log.1 MUST hold the old log'
    Assert-WtEqual ((Get-Item -LiteralPath $rolled).Length) 1100000 'boot.log.1 size'
  }

  Test-WtCase 'Seam: Under it the script touches nothing outside the two folders' {
    $c = New-WtBoot -Seed
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Outside 'canary.txt') -Text "untouched`n"
    $beforeOutside = Get-WtSnapshot -Path $c.Outside
    $beforeProfile = (Get-WtSnapshot -Path (Split-Path -Parent $testHome.StateDir)) + (Get-WtSnapshot -Path $testHome.SshDir)
    [void](Invoke-WtBoot -Case $c)
    Assert-WtEqual (Get-WtSnapshot -Path $c.Outside) $beforeOutside 'A folder beside the two state folders'
    Assert-WtEqual ((Get-WtSnapshot -Path (Split-Path -Parent $testHome.StateDir)) + (Get-WtSnapshot -Path $testHome.SshDir)) $beforeProfile 'The home''s .agentspace and .ssh'
    Assert-WtEqual (@(Get-WtNames -Path $c.Dir).Count) 3 'Entries in the case folder (idle-state, patch-state, outside)'
  }
  $bootNames = @('AGENTSPACE_IDLE_STATE', 'AGENTSPACE_PATCH_STATE')
  foreach ($only in @(0, 1)) {
    $onlyCopy = $only
    Test-WtCase ("Seam: Only {0} set is refused, nothing done" -f $bootNames[$only]) {
      $c = New-WtBoot -Seed
      $all = @{ AGENTSPACE_IDLE_STATE = $c.Idle; AGENTSPACE_PATCH_STATE = $c.Patch }
      $seam = @{ AGENTSPACE_IDLE_STATE = $null; AGENTSPACE_PATCH_STATE = $null }
      $seam[$bootNames[$onlyCopy]] = $all[$bootNames[$onlyCopy]]
      $before = Get-WtSnapshot -Path $c.Dir
      $r = Invoke-WtBoot -Case $c -Seam $seam
      Assert-WtSeamRefusal -Result $r -ScriptName $scriptName -Variables $bootNames
      Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder (both state folders)'
    }
  }
  Test-WtCase 'Seam: Nothing was written outside the throwaway home (plant lk1-leak-uncaught)' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
