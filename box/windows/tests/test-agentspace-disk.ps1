#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-disk.ps1, the host's part of `disk` (E1.15-T01-S03, #0546; D206 E2 to E5),
# written from the story's contract and docs/operator.md, and not from the script. The script's one seam is
# AGENTSPACE_DISK_TEST_DIR: with it, the raw bytes of disk <n> are read from <dir>\raw\<n>, a file, in
# place of \\.\PhysicalDrive<n>, and the markers live in <dir>\disks. It is for these tests alone (D63).
# Every Storage cmdlet the script uses is stood in for by a function defined before the script is called
# (`pwsh -Command ". stand-ins.ps1; & agentspace-disk.ps1 ..."`); each records its call and answers from
# the case's state.json.
#
# No case can reach a real disk: stand-ins.ps1 turns PowerShell's module auto-loading off before the script
# runs, so a cmdlet it does not define is not found, and it defines the Storage cmdlets and programs that
# destroy data as functions that record a FORBIDDEN line and throw.
#
# A raw disk file is as long as its disk, sparse: a case marks it sparse before it sets its length, and
# fails when it cannot. What the script reads of it holds noise, but for the disk's first and last 4 KiB, as
# an encrypted EBS volume reads until it is written.
#
# What the stand-ins give was held against the real cmdlets on a Windows Server 2025 host on 2026-12-29, over a disk in a
# file (#0672): the types; the places, a reserved partition from byte 17408 to 16 MiB, the one partition from there to
# 64 KiB before the disk's end, and a largest size that leaves 16896 bytes; no letter on a disk that is offline;
# Initialize-Disk, which brings a disk online and makes it writable by itself; a letter in use, which Set-Partition refuses
# even to the partition that has it. The serial of an EBS volume was seen on the boot disk alone.
#
# The cases whose disk is never there wait for the script's own 60 seconds.
#
# The cases run side by side: with neither -Only nor -Shard, this file starts itself once for each part, each
# in a throwaway home of its own, prints their lines and counts them together. A case therefore MUST NOT need
# another. With -Only, all is one process. A case goes to a part by its number, so a new case can move others:
# with 6 parts, the three that wait 60 seconds are each in another part.
#
# -ScriptDir (default: box/windows beside this folder) lets a plant proof point at a copy. -Only takes a
# regular expression on the cases' names.
#
# This file dot-sources windows-test-common.ps1, which runs on Windows alone. Its cases were also run on
# linux/arm64 through a scratch driver that stands in for that file's functions; that run is not a lane of
# this repository, and the Windows run is the one that counts.
param([string]$ScriptDir = '', [string]$Only = '', [ValidateRange(0, 6)][int]$Shard = 0)

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only
$shardCount = 6

if ($Only -eq '' -and $Shard -eq 0) {
  $parts = @(foreach ($n in 1..$shardCount) {
    $psi = [Diagnostics.ProcessStartInfo]::new($script:WtPwsh)
    foreach ($a in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-Shard', [string]$n)) { $psi.ArgumentList.Add($a) }
    if ($ScriptDir -ne '') { $psi.ArgumentList.Add('-ScriptDir'); $psi.ArgumentList.Add((Resolve-WtScriptDir $ScriptDir)) }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # A stdin of its own, at its end: one shared with this process can hold every program the part starts.
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    [pscustomobject]@{ Number = $n; Process = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
  })
  foreach ($part in $parts) {
    $why = ''
    # Longer than any part takes on a loaded laptop. Only a process started above, and its children, is stopped.
    if (-not $part.Process.WaitForExit(1200000)) { $why = 'It did not end in 20 minutes'; $part.Process.Kill($true) }
    [void]$part.Out.Wait(10000)
    $counted = 0
    $summary = ''
    foreach ($line in @(Get-WtLines -Text $(if ($part.Out.IsCompleted) { $part.Out.Result } else { '' }))) {
      if ($line -cmatch '^(PASS|FAIL|SKIPPED) ') { $global:ConformanceCounts[$Matches[1]]++; $counted++; Write-Host $line }
      elseif ($line -cmatch '^(\d+) passed, (\d+) failed, (\d+) skipped$') { $summary = $line; if ([int]$Matches[1] + [int]$Matches[2] + [int]$Matches[3] -ne $counted) { $why = 'Its summary is not its lines: ' + $line } }
      else { Write-Host (ConvertTo-ConformanceMasked $line) }
    }
    if ($why -eq '' -and $summary -eq '') { $why = 'It ended with no summary, exit ' + $part.Process.ExitCode }
    if ($why -ne '') {
      if ($part.Err.IsCompleted) { $why += '. stderr: ' + (ConvertTo-ConformanceMasked ([string]$part.Err.Result)) }
      Write-ConformanceResult -Name ('Part {0} of this file ran to its end' -f $part.Number) -Status FAIL -Reason $why
    }
  }
  Exit-ConformanceRun
}

# A case of this file: Test-WtCase's, run when it is this part's. Every part counts the same cases in the same
# order, so each case is one part's alone.
$script:WtCaseNumber = 0
function Test-WtDiskCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][scriptblock]$Body)
  $script:WtCaseNumber++
  if ($Shard -gt 0 -and ($script:WtCaseNumber % $shardCount) -ne ($Shard - 1)) { return }
  Test-WtCase -Name $Name -Body $Body
}

$scriptName = 'agentspace-disk'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome

$volD = 'vol-0d00000000000000d'
$serialD = 'vol0d00000000000000d_00000001.'
$serialBoot = 'vol0a00000000000000a_00000001.'
$msrType = '{e3c9e316-0b5c-4db8-817d-f92df00215ae}'
$basicType = '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}'

# The stand-ins, dot-sourced before the script in the script's own process.
$standIns = @'
Import-Module Microsoft.PowerShell.Management, Microsoft.PowerShell.Utility
if ($IsWindows) { Import-Module CimCmdlets -ErrorAction SilentlyContinue }
$global:PSModuleAutoLoadingPreference = 'None'
$global:WtDir = $env:AGENTSPACE_DISK_TEST_DIR
$global:WtState = Get-Content -LiteralPath (Join-Path $global:WtDir 'state.json') -Raw | ConvertFrom-Json -AsHashtable

function global:Save-WtState { $global:WtState | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $global:WtDir 'state.json') }
function global:Add-WtCall([string]$Text) { Add-Content -LiteralPath (Join-Path $global:WtDir 'calls.log') -Value $Text }

# A failure a case planned, once: the call is recorded, and nothing changes.
function global:Stop-WtIfPlanned([string]$Name) {
  if (@($global:WtState.failOnce) -contains $Name) {
    $global:WtState.failOnce = @(@($global:WtState.failOnce) | Where-Object { $_ -ne $Name })
    Save-WtState
    throw "Planted $Name failure"
  }
}

function global:ConvertTo-WtDisk($d) {
  [pscustomobject]@{
    Number = [uint32]$d.Number; DiskNumber = [uint32]$d.Number; SerialNumber = [string]$d.SerialNumber
    IsBoot = [bool]$d.IsBoot; IsSystem = [bool]$d.IsSystem; IsOffline = [bool]$d.IsOffline; IsReadOnly = [bool]$d.IsReadOnly
    Guid = $d.Guid; OfflineReason = $d.OfflineReason
    PartitionStyle = [string]$d.PartitionStyle; Size = [uint64]$d.Size; BusType = 'NVMe'
    FriendlyName = 'NVMe Amazon Elastic Block Store'; OperationalStatus = $(if ($d.IsOffline) { 'Offline' } else { 'Online' })
    NumberOfPartitions = @($global:WtState.partitions | Where-Object { $_.DiskNumber -eq $d.Number }).Count
  }
}
function global:ConvertTo-WtPartition($p) {
  # Windows shows no letter on a disk that is offline, and keeps it for when the disk is online again.
  $shown = $p.DriveLetter -and -not (Find-WtDisk $p.DiskNumber).IsOffline
  $letter = if ($shown) { [char]$p.DriveLetter } else { [char]0 }
  [pscustomobject]@{
    DiskNumber = [uint32]$p.DiskNumber; PartitionNumber = [uint32]$p.PartitionNumber; DriveLetter = $letter
    Offset = [uint64]$p.Offset; Size = [uint64]$p.Size; Type = [string]$p.Type; GptType = [string]$p.GptType
    AccessPaths = @($(if ($shown) { "$($p.DriveLetter):\" }))
  }
}
function global:ConvertTo-WtVolume($p) {
  $formatted = $p.FileSystem -eq 'NTFS'
  $letter = if ($p.DriveLetter) { [char]$p.DriveLetter } else { $null }
  [pscustomobject]@{
    DiskNumber = $p.DiskNumber; PartitionNumber = $p.PartitionNumber; DriveLetter = $letter
    FileSystem = [string]$p.FileSystem; FileSystemType = $(if ($formatted) { 'NTFS' } else { 'Unknown' }); FileSystemLabel = ''
    Size = [uint64]$(if ($formatted) { $p.Size } else { 0 }); SizeRemaining = [uint64]$(if ($formatted) { $p.Size - 100MB } else { 0 })
    DriveType = 'Fixed'; HealthStatus = 'Healthy'
  }
}
function global:Find-WtDisk($Number) { $global:WtState.disks | Where-Object { $_.Number -eq $Number } | Select-Object -First 1 }
function global:Find-WtPartition($InputObject, $DiskNumber, $PartitionNumber, $DriveLetter) {
  if ($null -ne $InputObject) { $DiskNumber = $InputObject.DiskNumber; $PartitionNumber = $InputObject.PartitionNumber }
  $found = @($global:WtState.partitions | Where-Object {
      if ($DriveLetter) { [string]$_.DriveLetter -ieq [string]$DriveLetter }
      else { $_.DiskNumber -eq $DiskNumber -and $_.PartitionNumber -eq $PartitionNumber }
    })
  if ($found.Count -ne 1) { throw "No one partition was named (stand-in)" }
  return $found[0]
}

function global:Update-HostStorageCache {
  [CmdletBinding()] param()
  Add-WtCall 'Update-HostStorageCache'
  $global:WtState.refreshes = [int]$global:WtState.refreshes + 1
  foreach ($d in $global:WtState.disks) {
    if ($d.Contains('NumberAfter') -and $global:WtState.refreshes -ge $d.NumberAfter.refreshes) { $d.Number = $d.NumberAfter.number }
    if ($d.Contains('SizeAfter') -and $global:WtState.refreshes -ge $d.SizeAfter.refreshes) { $d.Size = $d.SizeAfter.size }
  }
  Save-WtState
}

function global:Get-Disk {
  [CmdletBinding()]
  param([Parameter(ValueFromPipeline)]$InputObject, $Number, [string]$SerialNumber, [string]$UniqueId, [string]$FriendlyName)
  process {
    Add-WtCall 'Get-Disk'
    $list = @($global:WtState.disks | Where-Object { -not $_.Contains('AppearsAfter') -or [int]$global:WtState.refreshes -ge $_.AppearsAfter })
    if ($null -ne $InputObject) { $list = @($list | Where-Object { $_.Number -eq $InputObject.DiskNumber }) }
    $filtered = $false
    if ($PSBoundParameters.ContainsKey('Number')) { $list = @($list | Where-Object { @($Number) -contains $_.Number }); $filtered = $true }
    if ($PSBoundParameters.ContainsKey('SerialNumber')) { $list = @($list | Where-Object { $_.SerialNumber -ieq $SerialNumber }); $filtered = $true }
    if ($filtered -and $list.Count -eq 0) { Write-Error -Message 'No MSFT_Disk objects found' -Category ObjectNotFound }
    $list | ForEach-Object { ConvertTo-WtDisk $_ }
  }
}

function global:Set-Disk {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)]$InputObject, $Number, [bool]$IsOffline, [bool]$IsReadOnly)
  process {
    if ($PSBoundParameters.ContainsKey('IsOffline') -and $PSBoundParameters.ContainsKey('IsReadOnly')) {
      throw 'Set-Disk takes -IsOffline and -IsReadOnly in parameter sets of their own'
    }
    if ($null -ne $InputObject) { $Number = $InputObject.Number }
    $d = Find-WtDisk $Number
    if ($null -eq $d) { throw 'No such disk (stand-in)' }
    if ($PSBoundParameters.ContainsKey('IsOffline')) {
      Add-WtCall "Set-Disk $Number IsOffline=$IsOffline"; Stop-WtIfPlanned 'Set-Disk'; $d.IsOffline = $IsOffline
      if (-not $IsOffline -and $d.OfflineReason -eq 'Collision') {
        $d.Guid = [guid]::NewGuid().ToString('B')
        $d.OfflineReason = ''
        foreach ($p in $global:WtState.partitions) {
          if ($p.DiskNumber -eq $Number) { $p.Guid = [guid]::NewGuid().ToString('B') }
        }
      }
      if (-not $IsOffline -and $d.Contains('OnlineStyle')) { $d.PartitionStyle = $d.OnlineStyle }
    }
    if ($PSBoundParameters.ContainsKey('IsReadOnly')) { Add-WtCall "Set-Disk $Number IsReadOnly=$IsReadOnly"; Stop-WtIfPlanned 'Set-Disk'; $d.IsReadOnly = $IsReadOnly }
    Save-WtState
  }
}

function global:Initialize-Disk {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)]$InputObject, $Number, [string]$PartitionStyle = 'GPT', [switch]$PassThru)
  process {
    if ($null -ne $InputObject) { $Number = $InputObject.Number }
    Add-WtCall "Initialize-Disk $Number $PartitionStyle"
    Stop-WtIfPlanned 'Initialize-Disk'
    $d = Find-WtDisk $Number
    if ($d.PartitionStyle -ne 'RAW') { throw 'The disk has already been initialized.' }
    $d.IsOffline = $false
    $d.IsReadOnly = $false
    $d.PartitionStyle = $PartitionStyle
    if ($d.Contains('SizeAtInit')) { $d.Size = $d.SizeAtInit }
    if ($PartitionStyle -eq 'GPT') {
      $global:WtState.partitions = @($global:WtState.partitions) + @(@{ DiskNumber = $d.Number; PartitionNumber = 1; DriveLetter = ''; Offset = 17408; Size = 16MB - 17408; Type = 'Reserved'; GptType = '{e3c9e316-0b5c-4db8-817d-f92df00215ae}'; FileSystem = '' })
    }
    Save-WtState
    if ($PassThru) { ConvertTo-WtDisk $d }
  }
}

function global:Get-Partition {
  [CmdletBinding()]
  param([Parameter(ValueFromPipeline)][Alias('InputObject')]$Disk, $DiskNumber, $PartitionNumber, $DriveLetter)
  process {
    Add-WtCall 'Get-Partition'
    $list = @($global:WtState.partitions)
    if ($null -ne $Disk) { $list = @($list | Where-Object { $_.DiskNumber -eq $Disk.DiskNumber }) }
    $filtered = $false
    if ($PSBoundParameters.ContainsKey('DiskNumber')) { $list = @($list | Where-Object { @($DiskNumber) -contains $_.DiskNumber }); $filtered = $true }
    if ($PSBoundParameters.ContainsKey('PartitionNumber')) { $list = @($list | Where-Object { @($PartitionNumber) -contains $_.PartitionNumber }); $filtered = $true }
    if ($PSBoundParameters.ContainsKey('DriveLetter')) { $list = @($list | Where-Object { [string]$_.DriveLetter -ieq [string]$DriveLetter }); $filtered = $true }
    if ($filtered -and $list.Count -eq 0) { Write-Error -Message 'No MSFT_Partition objects found' -Category ObjectNotFound }
    $list | ForEach-Object { ConvertTo-WtPartition $_ }
  }
}

function global:Get-Volume {
  [CmdletBinding()]
  param([Parameter(ValueFromPipeline)][Alias('Partition')]$InputObject, $DriveLetter)
  process {
    Add-WtCall 'Get-Volume'
    # A partition of a disk that is offline has no volume: Windows gives nothing for it, and no error.
    $parts = @($global:WtState.partitions | Where-Object { $_.Type -ne 'Reserved' -and -not (Find-WtDisk $_.DiskNumber).IsOffline })
    $others = @($global:WtState.otherVolumes)
    if ($null -ne $InputObject) {
      $parts = @($parts | Where-Object { $_.DiskNumber -eq $InputObject.DiskNumber -and $_.PartitionNumber -eq $InputObject.PartitionNumber })
      $others = @()
    }
    if ($PSBoundParameters.ContainsKey('DriveLetter')) {
      $parts = @($parts | Where-Object { [string]$_.DriveLetter -ieq [string]$DriveLetter })
      $others = @($others | Where-Object { [string]$_.DriveLetter -ieq [string]$DriveLetter })
      if ($parts.Count + $others.Count -eq 0) { Write-Error -Message 'No MSFT_Volume objects found' -Category ObjectNotFound }
    }
    $parts | ForEach-Object { ConvertTo-WtVolume $_ }
    $others | ForEach-Object {
      [pscustomobject]@{ DriveLetter = [char]$_.DriveLetter; FileSystem = 'UDF'; FileSystemType = 'Unknown'; DriveType = 'CD-ROM'; Size = [uint64]600MB; SizeRemaining = [uint64]0; FileSystemLabel = '' }
    }
  }
}

function global:New-Partition {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)]$InputObject, $DiskNumber, [switch]$UseMaximumSize, $Size, $DriveLetter, [switch]$AssignDriveLetter, [string]$GptType)
  process {
    if ($null -ne $InputObject) { $DiskNumber = $InputObject.Number }
    Add-WtCall "New-Partition $DiskNumber max=$([bool]$UseMaximumSize) letter=$DriveLetter assign=$([bool]$AssignDriveLetter)"
    Stop-WtIfPlanned 'New-Partition'
    $d = Find-WtDisk $DiskNumber
    if ($d.PartitionStyle -eq 'RAW') { throw 'The disk has not been initialized.' }
    $new = @{ DiskNumber = $d.Number; PartitionNumber = 2; DriveLetter = [string]$DriveLetter; Offset = [long]$global:WtState.newOffset; Size = $d.Size - [long]$global:WtState.newOffset - [long]$global:WtState.newTail; Type = 'Basic'; GptType = '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}'; FileSystem = '' }
    $global:WtState.partitions = @($global:WtState.partitions) + @($new)
    Save-WtState
    if ($global:WtState.partitionWrites) {
      $f = [IO.File]::Open((Join-Path $global:WtDir 'raw' ([string]$d.Number)), 'Open', 'Write')
      try { [void]$f.Seek([long]$new.Offset, 'Begin'); $f.Write([byte[]]::new(4096), 0, 4096) } finally { $f.Dispose() }
    }
    Stop-WtIfPlanned 'New-Partition-after'
    ConvertTo-WtPartition $new
  }
}

function global:Format-Volume {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)][Alias('Partition')]$InputObject, $DriveLetter, [string]$FileSystem = 'NTFS', [string]$NewFileSystemLabel, [switch]$Force, [switch]$Full, $AllocationUnitSize)
  process {
    $p = Find-WtPartition $InputObject $null $null $DriveLetter
    Add-WtCall "Format-Volume $($p.DiskNumber) $($p.PartitionNumber) $FileSystem force=$([bool]$Force) full=$([bool]$Full)"
    if (@($global:WtState.failOnce) -contains 'Format-Volume-midway') {
      $global:WtState.failOnce = @(@($global:WtState.failOnce) | Where-Object { $_ -ne 'Format-Volume-midway' })
      $f = [IO.File]::Open((Join-Path $global:WtDir 'raw' ([string]$p.DiskNumber)), 'Open', 'Write')
      try { [void]$f.Seek([long]$p.Offset + 3, 'Begin'); $f.Write([Text.Encoding]::ASCII.GetBytes('NTFS    '), 0, 8) } finally { $f.Dispose() }
      Save-WtState
      throw 'Planted failure in the middle of a format'
    }
    Stop-WtIfPlanned 'Format-Volume'
    $p.FileSystem = $FileSystem
    Save-WtState
    $f = [IO.File]::Open((Join-Path $global:WtDir 'raw' ([string]$p.DiskNumber)), 'Open', 'Write')
    try { [void]$f.Seek([long]$p.Offset + 3, 'Begin'); $f.Write([Text.Encoding]::ASCII.GetBytes('NTFS    '), 0, 8) } finally { $f.Dispose() }
    ConvertTo-WtVolume $p
  }
}

function global:Set-Partition {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)]$InputObject, $DiskNumber, $PartitionNumber, $DriveLetter, $NewDriveLetter)
  process {
    $p = Find-WtPartition $InputObject $DiskNumber $PartitionNumber $DriveLetter
    Add-WtCall "Set-Partition $($p.DiskNumber) $($p.PartitionNumber) letter=$NewDriveLetter"
    Stop-WtIfPlanned 'Set-Partition'
    if ($null -ne $NewDriveLetter -and @($global:WtState.partitions | Where-Object { [string]$_.DriveLetter -ieq [string]$NewDriveLetter }).Count -gt 0) { throw 'The requested access path is already in use.' }
    # Windows can take the call and not show the letter.
    $lost = @($global:WtState.failOnce) -contains 'Set-Partition-letter-lost'
    if ($null -ne $NewDriveLetter -and -not $lost) { $p.DriveLetter = ([string]$NewDriveLetter).ToUpperInvariant() }
    Save-WtState
  }
}

function global:Get-PartitionSupportedSize {
  [CmdletBinding()]
  param([Parameter(ValueFromPipeline)]$InputObject, $DiskNumber, $PartitionNumber, $DriveLetter)
  process {
    Add-WtCall 'Get-PartitionSupportedSize'
    $p = Find-WtPartition $InputObject $DiskNumber $PartitionNumber $DriveLetter
    $d = Find-WtDisk $p.DiskNumber
    [pscustomobject]@{ SizeMin = [uint64]100MB; SizeMax = [uint64]($d.Size - $p.Offset - 16896) }
  }
}

function global:Resize-Partition {
  [CmdletBinding(SupportsShouldProcess)]
  param([Parameter(ValueFromPipeline)]$InputObject, $DiskNumber, $PartitionNumber, $DriveLetter, [uint64]$Size)
  process {
    $p = Find-WtPartition $InputObject $DiskNumber $PartitionNumber $DriveLetter
    $d = Find-WtDisk $p.DiskNumber
    Add-WtCall "Resize-Partition $($p.DiskNumber) $($p.PartitionNumber) size=$Size"
    Stop-WtIfPlanned 'Resize-Partition'
    if ($Size -gt $d.Size - $p.Offset - 16896) { throw 'Not enough available capacity' }
    $p.Size = $Size
    Save-WtState
  }
}

foreach ($name in 'Clear-Disk', 'Remove-Partition', 'Add-PartitionAccessPath', 'Remove-PartitionAccessPath', 'Repair-Volume', 'Optimize-Volume', 'Set-Volume', 'Reset-PhysicalDisk', 'diskpart', 'diskpart.exe', 'format', 'format.com', 'mountvol', 'mountvol.exe') {
  Set-Item -Path "function:global:$name" -Value ([scriptblock]::Create("Add-WtCall 'FORBIDDEN $name'; throw 'FORBIDDEN $name'"))
}
'@

# --- A case: a folder that is the seam's, with state.json, raw\<n> and the stand-ins -------------------------------

function New-WtDisk {
  param([long]$Number = 1, [string]$Serial = $serialD, [string]$Style = 'RAW', [long]$SizeGiB = 32)
  return @{ Number = $Number; SerialNumber = $Serial; IsBoot = $false; IsSystem = $false; IsOffline = $true; IsReadOnly = $true; PartitionStyle = $Style; Size = $SizeGiB * 1GB }
}

function New-WtBootDisk {
  return @{ Number = 0; SerialNumber = $serialBoot; IsBoot = $true; IsSystem = $true; IsOffline = $false; IsReadOnly = $false; PartitionStyle = 'GPT'; Size = 64GB }
}

function New-WtPart {
  param([long]$Disk = 1, [long]$Number = 2, [string]$Letter = '', [string]$FileSystem = '', [long]$SizeGiB = 32, [switch]$Reserved)
  if ($Reserved) { return @{ DiskNumber = $Disk; PartitionNumber = 1; DriveLetter = ''; Offset = 17408; Size = 16MB - 17408; Type = 'Reserved'; GptType = $msrType; FileSystem = '' } }
  return @{ DiskNumber = $Disk; PartitionNumber = $Number; DriveLetter = $Letter; Offset = 16MB; Size = $SizeGiB * 1GB - 16MB - 64KB; Type = 'Basic'; GptType = $basicType; FileSystem = $FileSystem }
}

# Noise, made once: a case's disk takes its unwritten spans from it.
$noise = [byte[]]::new(32MB)
[Security.Cryptography.RandomNumberGenerator]::Fill($noise)

# Makes a sparse file of $Size bytes that reads as an unwritten volume in its first 32 MiB and its last 2 MiB.
function New-WtRaw {
  param([Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][long]$Size)
  $full = Assert-ConformancePath -ConformanceHome $testHome -Path $Path
  [IO.File]::WriteAllBytes($full, [byte[]]@())
  if ($IsWindows) {
    & (Join-Path $env:SystemRoot 'System32\fsutil.exe') sparse setflag $full | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'The raw disk file could not be made sparse' }
  }
  $f = [IO.File]::Open($full, 'Open', 'Write')
  try {
    $f.SetLength($Size)
    [void]$f.Seek(4096, 'Begin'); $f.Write($noise, 0, 32MB - 4096)
    [void]$f.Seek($Size - 2MB, 'Begin'); $f.Write($noise, 4096, 2MB - 4096)
  } finally { $f.Dispose() }
}

function Open-WtRaw {
  param([Parameter(Mandatory)]$Case, [long]$Disk = 1)
  return [IO.File]::Open((Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $Case.Dir 'raw' ([string]$Disk))), 'Open', 'ReadWrite')
}

# Changes one byte of a raw disk file, whatever it was.
function Set-WtRawByte {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][long]$At)
  $f = Open-WtRaw -Case $Case
  try { [void]$f.Seek($At, 'Begin'); $was = $f.ReadByte(); [void]$f.Seek($At, 'Begin'); $f.WriteByte([byte]($was -bxor 0xFF)) } finally { $f.Dispose() }
}

# Writes one span of a raw disk file: a text, over and over, or one value.
function Set-WtRawSpan {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][long]$At, [Parameter(Mandatory)][long]$Length, [int]$Value = 0, [string]$Text = '')
  $bytes = [byte[]]::new($Length)
  if ($Text) {
    $one = [Text.Encoding]::ASCII.GetBytes($Text)
    for ($i = 0; $i -lt $Length; $i += $one.Length) { [Array]::Copy($one, 0, $bytes, $i, [Math]::Min($one.Length, $Length - $i)) }
  } else { [Array]::Fill($bytes, [byte]$Value) }
  $f = Open-WtRaw -Case $Case
  try { [void]$f.Seek($At, 'Begin'); $f.Write($bytes, 0, $bytes.Length) } finally { $f.Dispose() }
}

# The SHA-256 of the 32 GiB disk's partition's first MiB and then its last.
function Get-WtEndsHash {
  param([Parameter(Mandatory)]$Case)
  $bytes = [byte[]]::new(2MB)
  $f = Open-WtRaw -Case $Case
  try {
    [void]$f.Seek(16MB, 'Begin'); $f.ReadExactly($bytes, 0, 1MB)
    [void]$f.Seek(32GB - 64KB - 1MB, 'Begin'); $f.ReadExactly($bytes, 1MB, 1MB)
  } finally { $f.Dispose() }
  return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
}

$ownText = "A line of a person's own text, over and over.`n"

# A case's host: the boot disk with C:, and the disks and partitions given. Every disk but the boot disk gets
# a raw file of its size that reads as unwritten. -Marker leaves
# the script's marker, and -Hashed puts the hash of the partition's two ends in it.
function New-WtHost {
  param([object[]]$Disks = @((New-WtDisk)), [object[]]$Partitions = @(), [object[]]$OtherVolumes = @(), [string[]]$FailOnce = @(), [switch]$Marker, [switch]$Hashed, [long]$NewOffset = 16MB, [long]$NewTail = 64KB)
  $dir = New-WtCase -TestHome $testHome
  [void](New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'raw'))
  $boot = New-WtPart -Disk 0 -Letter 'C' -FileSystem 'NTFS' -SizeGiB 64
  $state = @{
    disks = @(@(New-WtBootDisk) + $Disks); partitions = @(@($boot) + $Partitions); otherVolumes = @($OtherVolumes)
    refreshes = 0; failOnce = @($FailOnce); newOffset = $NewOffset; newTail = $NewTail
  }
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'state.json') -Text ($state | ConvertTo-Json -Depth 6)
  foreach ($d in $Disks) {
    $size = if ($d.ContainsKey('SizeAfter')) { $d.SizeAfter.size } elseif ($d.ContainsKey('SizeAtInit')) { $d.SizeAtInit } else { $d.Size }
    New-WtRaw -Path (Join-Path $dir 'raw' ([string]$d.Number)) -Size $size
  }
  Write-WtText -TestHome $testHome -Path (Join-Path $dir 'stand-ins.ps1') -Text $standIns
  $c = [pscustomobject]@{ Dir = $dir; Marker = Join-Path $dir 'disks' ($volD + '.new') }
  if ($Marker) {
    [void](New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'disks'))
    Write-WtText -TestHome $testHome -Path $c.Marker -Text "Read as new; agentspace-disk.ps1 may format it.`nsha256=$(if ($Hashed) { Get-WtEndsHash -Case $c })`n"
  }
  return $c
}

# Runs the script over the case's stand-ins. Each run's calls replace the run's before.
function Invoke-WtDisk {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][AllowEmptyString()][string]$Arguments)
  Remove-WtFile -TestHome $testHome -Path (Join-Path $Case.Dir 'calls.log')
  $quote = { param($s) "'" + ($s -replace "'", "''") + "'" }
  $command = '. {0}; & {1} {2}; exit $LASTEXITCODE' -f (& $quote (Join-Path $Case.Dir 'stand-ins.ps1')), (& $quote $scriptPath), $Arguments
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ AGENTSPACE_DISK_TEST_DIR = $Case.Dir }
  return Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', $command) -ChildEnvironment $childEnv -TimeoutSeconds 240 -WorkingDirectory $testHome.UserProfile
}

function Invoke-WtSetUp {
  param([Parameter(Mandatory)]$Case, [string]$Letter = 'D', [long]$GiB = 32)
  return Invoke-WtDisk -Case $Case -Arguments "-SetUp -Volume $volD -Letter $Letter -GiB $GiB"
}

function Invoke-WtRelease {
  param([Parameter(Mandatory)]$Case)
  return Invoke-WtDisk -Case $Case -Arguments "-Release -Volume $volD"
}

function Get-WtDiskCalls {
  param([Parameter(Mandatory)]$Case)
  $path = Join-Path $Case.Dir 'calls.log'
  if (-not (Test-Path -LiteralPath $path)) { return @() }
  return @(Get-WtLines -Text (Read-WtText -Path $path))
}

# The calls that change a disk, in order.
function Get-WtChanges {
  param([Parameter(Mandatory)]$Case)
  return @(Get-WtDiskCalls -Case $Case | Where-Object { $_ -cmatch '^(Set-Disk|Initialize-Disk|New-Partition|Set-Partition|Resize-Partition|Format-Volume|FORBIDDEN)\b' })
}

function Get-WtState {
  param([Parameter(Mandatory)]$Case)
  return Read-WtText -Path (Join-Path $Case.Dir 'state.json') | ConvertFrom-Json -AsHashtable
}

function Assert-WtNothingForbidden {
  param([Parameter(Mandatory)]$Case)
  $bad = @(Get-WtDiskCalls -Case $Case | Where-Object { $_ -cmatch '^FORBIDDEN' })
  Assert-Wt ($bad.Count -eq 0) ("Forbidden calls: {0}" -f ($bad -join '; '))
}

# The names a line MUST NOT hold: the serial (a volume is named by its ID) and the seam's folder.
function Assert-WtNamesNothingElse {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result, [switch]$ReadFailed)
  $text = $Result.Stdout + $Result.Stderr
  Assert-Wt (-not ($text -match 'vol0[0-9a-f]{16}')) 'The output MUST name a volume by its ID, not its serial'
  # A failed raw read's line MAY quote what failed it, which names what was being read.
  if (-not $ReadFailed) { Assert-Wt (-not $text.Contains($Case.Dir)) 'The output MUST NOT name a path of the seam' }
}

# Exit 1 with one line on stderr that starts with a capital, and nothing on stdout.
function Assert-WtFailed {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result, [switch]$ReadFailed)
  Assert-WtEqual $Result.ExitCode 1 ("Exit code. {0}" -f (Format-WtRun $Result))
  Assert-WtEqual $Result.Stdout.Trim() '' 'stdout'
  $lines = @(Get-WtLines -Text $Result.Stderr)
  Assert-WtEqual $lines.Count 1 ("stderr lines. {0}" -f (Format-WtRun $Result))
  Assert-Wt ($lines[0] -cmatch '^[A-Z]') ("The line MUST start with a capital: {0}" -f $lines[0])
  Assert-WtNamesNothingElse -Case $Case -Result $Result -ReadFailed:$ReadFailed
}

# Refused with no write: a failure, and no call that writes to a disk or gives a letter.
function Assert-WtRefused {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result, [switch]$ReadFailed)
  Assert-WtFailed -Case $Case -Result $Result -ReadFailed:$ReadFailed
  Assert-WtNothingForbidden -Case $Case
  $writes = @(Get-WtChanges -Case $Case | Where-Object { $_ -cnotmatch '^Set-Disk ' })
  Assert-Wt ($writes.Count -eq 0) ("A refused disk MUST NOT be written to: {0}" -f ($writes -join '; '))
}

function Assert-WtDone {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result, [string]$Line = '')
  Assert-WtEqual $Result.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $Result))
  Assert-WtEqual $Result.Stderr.Trim() '' 'stderr'
  $lines = @(Get-WtLines -Text $Result.Stdout)
  Assert-WtEqual $lines.Count 1 ("stdout lines. {0}" -f (Format-WtRun $Result))
  if ($Line) { Assert-Wt ($lines[0] -cmatch $Line) ("The line MUST match {0}: {1}" -f $Line, $lines[0]) }
  Assert-WtNothingForbidden -Case $Case
  Assert-WtNamesNothingElse -Case $Case -Result $Result
}

# The steps that write, without the two that only bring the disk online.
function Get-WtWrites {
  param([Parameter(Mandatory)]$Case)
  return @(Get-WtChanges -Case $Case | Where-Object { $_ -cnotmatch '^Set-Disk ' } | ForEach-Object { ($_ -split ' ')[0] })
}

function Assert-WtOnLetter {
  param([Parameter(Mandatory)]$Case, [string]$Letter = 'D')
  $state = Get-WtState -Case $Case
  $p = @($state.partitions | Where-Object { $_.DiskNumber -eq 1 -and $_.Type -eq 'Basic' })
  Assert-WtEqual $p.Count 1 'Basic partitions of the disk'
  Assert-WtEqual ([string]$p[0].DriveLetter) $Letter 'The partition''s letter'
  Assert-WtEqual ([string]$p[0].FileSystem) 'NTFS' 'The partition''s file system'
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Marker)) 'The marker MUST be gone once the disk is set up'
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark
  $wholeLine = '^D: 32\.0 GiB, \d+\.\d GiB free$'

  # --- A new disk -------------------------------------------------------------------------------------------------
  Test-WtDiskCase 'New: A RAW disk that reads as an encrypted volume never written is brought online, initialized GPT, partitioned with no letter, formatted NTFS and then given the letter' {
    $c = New-WtHost
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    $changes = @(Get-WtChanges -Case $c)
    Assert-Wt ($changes -ccontains 'Set-Disk 1 IsOffline=False') ("The disk MUST be brought online: {0}" -f ($changes -join '; '))
    Assert-Wt ($changes -ccontains 'Set-Disk 1 IsReadOnly=False') ("Read-only MUST be cleared: {0}" -f ($changes -join '; '))
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Initialize-Disk,New-Partition,Format-Volume,Set-Partition' 'The writes in order'
    Assert-Wt ($changes -ccontains 'Initialize-Disk 1 GPT') 'The disk MUST be initialized GPT'
    Assert-Wt ($changes -ccontains 'New-Partition 1 max=True letter= assign=False') ("The partition MUST take the whole disk with no letter: {0}" -f ($changes -join '; '))
    Assert-Wt (@($changes | Where-Object { $_ -cmatch '^Format-Volume 1 2 NTFS ' }).Count -eq 1) 'The new partition MUST be formatted NTFS'
    Assert-WtOnLetter -Case $c
  }
  Test-WtDiskCase 'New: Each letter is the one asked for, and the line names it' {
    $c = New-WtHost
    $r = Invoke-WtSetUp -Case $c -Letter 'G'
    Assert-WtDone -Case $c -Result $r -Line '^G: 32\.0 GiB, \d+\.\d GiB free$'
    Assert-WtOnLetter -Case $c -Letter 'G'
  }
  Test-WtDiskCase 'New: A finished disk run again is left as it is' {
    $c = New-WtHost
    Assert-WtDone -Case $c -Result (Invoke-WtSetUp -Case $c)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') '' 'The writes of a second run'
    Assert-WtOnLetter -Case $c
  }

  # --- Finding the disk -------------------------------------------------------------------------------------------
  Test-WtDiskCase 'Find: The serial without its suffix, in capitals, is the disk' {
    foreach ($serial in @('vol0d00000000000000d', 'VOL0D00000000000000D_00000001.', 'vol0d00000000000000d_00000001. ')) {
      $c = New-WtHost -Disks @((New-WtDisk -Serial $serial))
      $r = Invoke-WtSetUp -Case $c
      Assert-WtDone -Case $c -Result $r -Line $wholeLine
      Assert-WtOnLetter -Case $c
    }
  }
  Test-WtDiskCase 'Find: Another volume''s disk is never touched' {
    $other = New-WtDisk -Number 2 -Serial 'vol0e00000000000000e_00000001.'
    $c = New-WtHost -Disks @($other, (New-WtDisk))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r
    $onTwo = @(Get-WtChanges -Case $c | Where-Object { $_ -cmatch '^\S+ 2\b' })
    Assert-Wt ($onTwo.Count -eq 0) ("Disk 2 MUST NOT be changed: {0}" -f ($onTwo -join '; '))
  }
  Test-WtDiskCase 'Find: Two disks of one serial are refused with nothing changed' {
    $c = New-WtHost -Disks @((New-WtDisk), (New-WtDisk -Number 2 -Serial 'vol0d00000000000000d'))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
  }
  Test-WtDiskCase 'Find: A disk that appears after two refreshes of the storage cache is found' {
    $d = New-WtDisk
    $d['AppearsAfter'] = 2
    $c = New-WtHost -Disks @($d)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-Wt (@(Get-WtDiskCalls -Case $c | Where-Object { $_ -ceq 'Update-HostStorageCache' }).Count -ge 2) 'The storage cache MUST be refreshed'
  }
  Test-WtDiskCase 'Find: A disk that is never there is a failure after 60 seconds, with nothing changed' {
    $c = New-WtHost -Disks @((New-WtDisk -Serial 'vol0e00000000000000e_00000001.'))
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
    Assert-Wt ($clock.Elapsed.TotalSeconds -ge 50) ("The script MUST wait up to 60 seconds, waited {0:0} s" -f $clock.Elapsed.TotalSeconds)
  }
  Test-WtDiskCase 'Find: The boot disk and the system disk are refused, for SetUp and for Release' {
    foreach ($flag in @('IsBoot', 'IsSystem')) {
      $d = New-WtDisk
      $d[$flag] = $true
      $d.IsOffline = $false
      foreach ($run in @('SetUp', 'Release')) {
        $c = New-WtHost -Disks @($d)
        $r = if ($run -eq 'SetUp') { Invoke-WtSetUp -Case $c } else { Invoke-WtRelease -Case $c }
        Assert-WtRefused -Case $c -Result $r
        Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 "Changes ($flag, $run)"
      }
    }
  }

  # --- The letter -------------------------------------------------------------------------------------------------
  Test-WtDiskCase 'Letter [refused]: A letter held by a partition of another disk is refused before any change, naming that disk' {
    $other = New-WtDisk -Number 2 -Serial 'vol0e00000000000000e_00000001.' -Style 'GPT'
    $other.IsOffline = $false
    $c = New-WtHost -Disks @((New-WtDisk), $other) -Partitions @((New-WtPart -Disk 2 -Letter 'D' -FileSystem 'NTFS'))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
    Assert-Wt ($r.Stderr -match '\b2\b') ("The line MUST name disk 2: {0}" -f $r.Stderr.Trim())
    Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker'
  }
  Test-WtDiskCase 'Letter: A letter held by a volume that is on no disk, a CD drive''s, is refused before any change' {
    $c = New-WtHost -OtherVolumes @(@{ DriveLetter = 'D' })
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
  }

  # --- What the disk holds ----------------------------------------------------------------------------------------
  Test-WtDiskCase 'Content [first-last]: A RAW disk whose first or last 4 KiB is not all zero is refused with no write, marker or not' {
    $size = 32GB
    foreach ($marked in @($false, $true)) {
      foreach ($at in @(0, 4095, ($size - 4096), ($size - 1))) {
        $c = New-WtHost -Marker:$marked
        Set-WtRawByte -Case $c -At $at
        $r = Invoke-WtSetUp -Case $c
        Assert-WtRefused -Case $c -Result $r
        Assert-Wt ($r.Stderr -match 'Nothing on it was changed') ("The line MUST say nothing on it was changed: {0}" -f $r.Stderr.Trim())
        if (-not $marked) { Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker on a disk that holds something' }
      }
    }
  }
  Test-WtDiskCase 'Content [noise]: A small write anywhere in the first 32 MiB or the last 2 MiB of a RAW disk is refused with no write, naming its place (plant dk6-noise-unchecked)' {
    $size = 32GB
    $shapes = @(
      # 64 bytes of text or of zeros, one lying over two blocks, the partition's coming ends among the places.
      @{ At = 4096; Length = 64; Text = $ownText; Block = 4096 }
      @{ At = 65536 - 32; Length = 64; Text = $ownText; Block = 65536 }
      @{ At = 16MB + 5000; Length = 64; Value = 0; Block = 16MB + 4096 }
      @{ At = 32MB - 64; Length = 64; Text = $ownText; Block = 32MB - 4096 }
      @{ At = $size - 2MB; Length = 64; Text = $ownText; Block = $size - 2MB }
      @{ At = $size - 4096 - 64; Length = 64; Value = 0; Block = $size - 8192 }
      # A fill whose value is over 0x7F, which only the count sees.
      @{ At = 8192; Length = 65; Value = 0xA5; Block = 8192 }
      # As a metadata block at 4 KiB: a few hundred bytes, and zeros.
      @{ At = 4096 + 300; Length = 3796; Value = 0; Block = 4096 }
    )
    foreach ($shape in $shapes) {
      $block = $shape.Block; $span = $shape.Clone(); $span.Remove('Block')
      $c = New-WtHost
      Set-WtRawSpan -Case $c @span
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match "the 4 KiB at byte $block are not noise") ("The line MUST name byte {0}: {1}" -f $block, $r.Stderr.Trim())
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker on a disk that holds something'
    }
  }
  Test-WtDiskCase 'Content [wiped]: A RAW disk of zeros, and one whose two ends were wiped, are refused with no write, saying what was seen and what -Remove deletes (plant dk6-noise-unchecked)' {
    foreach ($wiped in @('all', 'ends')) {
      $c = New-WtHost
      Set-WtRawSpan -Case $c -At 0 -Length $(if ($wiped -eq 'all') { 32MB } else { 1MB }) -Value 0
      Set-WtRawSpan -Case $c -At (32GB - $(if ($wiped -eq 'all') { 2MB } else { 1MB })) -Length $(if ($wiped -eq 'all') { 2MB } else { 1MB }) -Value 0
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match $(if ($wiped -eq 'all') { 'are all zero, where a new volume has noise' } else { 'the 4 KiB at byte 4096 are not noise' })) ("The line MUST say what was seen: {0}" -f $r.Stderr.Trim())
      Assert-Wt ($r.Stderr -match '-Remove deletes it and all it holds') ("The line MUST say what -Remove deletes: {0}" -f $r.Stderr.Trim())
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker'
    }
  }
  Test-WtDiskCase 'Content [online]: A disk whose partition table shows only once it is online is taken for what it is then' {
    $d = New-WtDisk
    $d['OnlineStyle'] = 'GPT'
    $c = New-WtHost -Disks @($d) -Partitions @((New-WtPart -Reserved), (New-WtPart -FileSystem 'NTFS'))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Set-Partition' 'The writes'
  }
  Test-WtDiskCase 'Content: A failed read of a RAW disk is refused with no write' {
    foreach ($how in @('gone', 'short')) {
      $c = New-WtHost
      $raw = Join-Path $c.Dir 'raw' '1'
      Remove-WtFile -TestHome $testHome -Path $raw
      # Short: the disk's start reads as unwritten, and its end cannot be read.
      if ($how -eq 'short') { New-WtRaw -Path $raw -Size (64MB) }
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r -ReadFailed
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) "No marker ($how)"
    }
  }
  Test-WtDiskCase 'Content [no-marker]: A disk with a partition table and no marker is never partitioned or formatted, though it reads as unwritten (plant dk2-marker-ignored)' {
    $shapes = @(
      , @((New-WtPart -Reserved))
      , @((New-WtPart -Reserved), (New-WtPart))
      , @((New-WtPart -Reserved), (New-WtPart -FileSystem 'RAW'))
      , @()
    )
    foreach ($parts in $shapes) {
      $c = New-WtHost -Disks @((New-WtDisk -Style 'GPT')) -Partitions $parts
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker'
    }
  }
  Test-WtDiskCase 'Content [marker-data]: A marker on a disk whose partition holds anything formats nothing (plant dk1-format-unchecked)' {
    $offset = 16MB
    $length = 32GB - 16MB - 64KB
    foreach ($fs in @('', 'RAW')) {
      foreach ($at in @($offset, ($offset + 1MB - 1), ($offset + $length - 1MB), ($offset + $length - 1))) {
        $c = New-WtHost -Marker -Hashed -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart -FileSystem $fs))
        Set-WtRawByte -Case $c -At $at
        $r = Invoke-WtSetUp -Case $c
        Assert-WtRefused -Case $c -Result $r
      }
    }
  }
  Test-WtDiskCase 'Content [same-hash]: A partition that still reads as it did when it was made is formatted' {
    $c = New-WtHost -Marker -Hashed -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Format-Volume,Set-Partition' 'The writes'
  }
  Test-WtDiskCase 'Content [no-hash]: A marker with no hash and a partition already there formats nothing, saying what -Remove deletes (plant dk7-hash-late)' {
    $c = New-WtHost -Marker -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-Wt ($r.Stderr -match '-Remove deletes it and all it holds, and disk -Add') ("The line MUST say what -Remove deletes: {0}" -f $r.Stderr.Trim())
  }
  Test-WtDiskCase 'Content [written-since]: A disk written to after a run that was stopped before its partition is never formatted, and stays refused (plants dk6-noise-unchecked, dk7-hash-late)' {
    foreach ($at in @((16MB + 5000), (32GB - 1MB - 64))) {
      $c = New-WtHost -Marker -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved))
      Set-WtRawSpan -Case $c -At $at -Length 64 -Text $ownText
      foreach ($n in 1..2) {
        $r = Invoke-WtSetUp -Case $c
        Assert-WtFailed -Case $c -Result $r
        Assert-WtNothingForbidden -Case $c
        Assert-Wt (@(Get-WtWrites -Case $c) -cnotcontains 'Format-Volume') "Run $n MUST NOT format"
        Assert-Wt ($r.Stderr -match '-Remove deletes it and all it holds') ("Run {0}'s line MUST say what -Remove deletes: {1}" -f $n, $r.Stderr.Trim())
      }
    }
  }
  Test-WtDiskCase 'Content [outside]: A new partition that Windows puts outside what was read, at either end, is never formatted, and stays refused (plant dk7-hash-late)' {
    foreach ($where in @('start', 'end', 'past')) {
      if ($where -eq 'start') { $c = New-WtHost -NewOffset 32MB }
      if ($where -eq 'end') { $c = New-WtHost -NewTail 2MB }
      if ($where -eq 'past') {
        # Windows shows the grown size only once the disk is initialized, and text lies at the new end.
        $d = New-WtDisk
        $d['SizeAtInit'] = 64GB
        $c = New-WtHost -Disks @($d)
        $f = Open-WtRaw -Case $c
        try { [void]$f.Seek(32GB - 2MB, 'Begin'); $f.Write($noise, 0, 2MB - 4096) } finally { $f.Dispose() }
        Set-WtRawSpan -Case $c -At (64GB - 2MB) -Length 64 -Text $ownText
      }
      foreach ($n in 1..2) {
        $r = Invoke-WtSetUp -Case $c
        Assert-WtFailed -Case $c -Result $r
        Assert-WtNothingForbidden -Case $c
        Assert-Wt (@(Get-WtWrites -Case $c) -cnotcontains 'Format-Volume') "Run $n MUST NOT format ($where)"
        if ($n -eq 1) { Assert-Wt ($r.Stderr -match 'outside what was read') ("The line ({0}): {1}" -f $where, $r.Stderr.Trim()) }
      }
    }
  }
  Test-WtDiskCase 'Content: A failed read of the partition formats nothing' {
    $c = New-WtHost -Marker -Hashed -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart))
    $raw = Join-Path $c.Dir 'raw' '1'
    Remove-WtFile -TestHome $testHome -Path $raw
    New-WtRaw -Path $raw -Size (64MB)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r -ReadFailed
  }
  Test-WtDiskCase 'Content [two-parts]: A disk with more than one partition is refused, marker or not' {
    foreach ($marked in @($false, $true)) {
      $c = New-WtHost -Marker:$marked -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart), (New-WtPart -Number 3))
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
    }
  }
  Test-WtDiskCase 'Content [file-system]: A partition with a file system is never formatted, marker or not, and gets its letter' {
    foreach ($marked in @($false, $true)) {
      $c = New-WtHost -Marker:$marked -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart -FileSystem 'NTFS'))
      # A file system's own bytes at the partition's start.
      Set-WtRawByte -Case $c -At (16MB + 3)
      $r = Invoke-WtSetUp -Case $c
      Assert-WtDone -Case $c -Result $r -Line $wholeLine
      Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Set-Partition' 'The writes'
      Assert-WtOnLetter -Case $c
    }
  }
  Test-WtDiskCase 'Content: A disk that has its letter already is left with it' {
    $c = New-WtHost -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart -Letter 'D' -FileSystem 'NTFS'))
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') '' 'The writes'
  }

  Test-WtDiskCase 'Letter [read back]: A disk whose letter Windows takes and does not show fails, with nothing on it changed again, and the next run gives it' {
    foreach ($new in @($true, $false)) {
      if ($new) { $c = New-WtHost -FailOnce @('Set-Partition-letter-lost') } else {
        $c = New-WtHost -FailOnce @('Set-Partition-letter-lost') -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), (New-WtPart -FileSystem 'NTFS'))
      }
      $r = Invoke-WtSetUp -Case $c
      Assert-WtFailed -Case $c -Result $r
      Assert-WtNothingForbidden -Case $c
      Assert-Wt ($r.Stderr -match '^Disk 1 \(vol-0d00000000000000d\) was given D:, but Windows does not show it there') ("The line MUST say what was not seen: {0}" -f $r.Stderr.Trim())
      # Windows shows letters again: the same command finishes it, and formats nothing.
      $state = Get-WtState -Case $c
      $state.failOnce = @()
      Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'state.json') -Text ($state | ConvertTo-Json -Depth 6)
      Assert-WtDone -Case $c -Result (Invoke-WtSetUp -Case $c) -Line $wholeLine
      Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Set-Partition' 'The writes of the second run'
      Assert-WtOnLetter -Case $c
    }
  }

  # --- A step stopped half way ------------------------------------------------------------------------------------
  foreach ($stopped in @(
      @{ At = 'Initialize-Disk'; Then = 'Initialize-Disk,New-Partition,Format-Volume,Set-Partition' }
      @{ At = 'New-Partition'; Then = 'New-Partition,Format-Volume,Set-Partition' }
      @{ At = 'Format-Volume'; Then = 'Format-Volume,Set-Partition' }
      @{ At = 'Set-Partition'; Then = 'Set-Partition' }
    )) {
    Test-WtDiskCase "Stopped: A run stopped at $($stopped.At) is finished by the same command" {
      $c = New-WtHost -FailOnce @($stopped.At)
      $r = Invoke-WtSetUp -Case $c
      Assert-WtFailed -Case $c -Result $r
      Assert-WtNothingForbidden -Case $c
      $r = Invoke-WtSetUp -Case $c
      Assert-WtDone -Case $c -Result $r -Line $wholeLine
      Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') $stopped.Then 'The writes of the second run'
      Assert-WtOnLetter -Case $c
    }
  }
  Test-WtDiskCase 'Stopped [unread]: A run stopped between the partition and its hash is refused the second time, whatever hash an earlier partition left (plant dk7-hash-late)' {
    foreach ($old in @($false, $true)) {
      $c = if ($old) { New-WtHost -FailOnce @('New-Partition-after') -Marker -Hashed -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved)) } else { New-WtHost -FailOnce @('New-Partition-after') }
      Assert-WtFailed -Case $c -Result (Invoke-WtSetUp -Case $c)
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match 'the marker has no hash for it, since an earlier run was stopped there or refused') ("The line: {0}" -f $r.Stderr.Trim())
    }
  }
  Test-WtDiskCase 'Stopped [later-write]: What a first run refuses is refused too after a run was stopped before the partition or at the format (plant dk6-noise-unchecked)' {
    foreach ($stop in @('New-Partition', 'Format-Volume')) {
      foreach ($at in @((18MB + 100), (20MB), (32MB - 64), (32GB - 2MB + 100))) {
        # The partition ends 64 KiB before the disk does, so that a part of the last 2 MiB is not in its hash.
        $c = New-WtHost -FailOnce @($stop)
        Assert-WtFailed -Case $c -Result (Invoke-WtSetUp -Case $c)
        Set-WtRawSpan -Case $c -At $at -Length 64 -Text $ownText
        $r = Invoke-WtSetUp -Case $c
        Assert-WtFailed -Case $c -Result $r
        Assert-Wt (@(Get-WtWrites -Case $c) -cnotcontains 'Format-Volume') "Text at $at after a stop at $stop MUST NOT be formatted"
        Assert-Wt ($r.Stderr -match 'the 4 KiB at byte \d+ are not noise') ("The line: {0}" -f $r.Stderr.Trim())
      }
    }
  }
  Test-WtDiskCase 'Stopped [windows-wrote]: A partition whose first MiB Windows itself wrote to when it made it is finished after a stop at the format' {
    $c = New-WtHost -FailOnce @('Format-Volume')
    $state = Get-WtState -Case $c
    $state['partitionWrites'] = $true
    Write-WtText -TestHome $testHome -Path (Join-Path $c.Dir 'state.json') -Text ($state | ConvertTo-Json -Depth 6)
    Assert-WtFailed -Case $c -Result (Invoke-WtSetUp -Case $c)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r -Line $wholeLine
    Assert-WtOnLetter -Case $c
  }
  Test-WtDiskCase 'Stopped [changed-hash]: One byte changed after a run stopped at the format, at either end of the partition, is refused (plant dk1-format-unchecked)' {
    foreach ($at in @((16MB + 5000), (32GB - 64KB - 1))) {
      $c = New-WtHost -FailOnce @('Format-Volume')
      Assert-WtFailed -Case $c -Result (Invoke-WtSetUp -Case $c)
      Set-WtRawByte -Case $c -At $at
      $r = Invoke-WtSetUp -Case $c
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match 'no longer reads as it did when it was made') ("The line: {0}" -f $r.Stderr.Trim())
    }
  }
  Test-WtDiskCase 'Stopped [midway]: A run stopped in the middle of the format is refused the second time, naming -Remove and -Add (plant dk1-format-unchecked)' {
    $c = New-WtHost -FailOnce @('Format-Volume-midway')
    Assert-WtFailed -Case $c -Result (Invoke-WtSetUp -Case $c)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtRefused -Case $c -Result $r
    Assert-Wt ($r.Stderr.Contains('-Remove')) ("The line MUST name -Remove: {0}" -f $r.Stderr.Trim())
    Assert-Wt ($r.Stderr.Contains('-Add')) ("The line MUST name -Add: {0}" -f $r.Stderr.Trim())
  }

  # --- The grow ---------------------------------------------------------------------------------------------------
  Test-WtDiskCase 'Grow: A larger disk''s partition is grown to its largest size, and nothing is formatted' {
    $c = New-WtHost -Disks @((New-WtDisk -Style 'GPT' -SizeGiB 64)) -Partitions @((New-WtPart -Reserved), (New-WtPart -Letter 'D' -FileSystem 'NTFS' -SizeGiB 32))
    $r = Invoke-WtSetUp -Case $c -GiB 64
    Assert-WtDone -Case $c -Result $r -Line '^D: 64\.0 GiB, \d+\.\d GiB free$'
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Resize-Partition' 'The writes'
    Assert-Wt (@(Get-WtChanges -Case $c) -ccontains ('Resize-Partition 1 2 size={0}' -f (64GB - 16MB - 16896))) 'The partition MUST take its largest size'
  }
  Test-WtDiskCase 'Grow: A disk that shows its new size only after a refresh is waited for' {
    $d = New-WtDisk -Style 'GPT' -SizeGiB 32
    $d['SizeAfter'] = @{ refreshes = 3; size = 64GB }
    $c = New-WtHost -Disks @($d) -Partitions @((New-WtPart -Reserved), (New-WtPart -Letter 'D' -FileSystem 'NTFS' -SizeGiB 32))
    $r = Invoke-WtSetUp -Case $c -GiB 64
    Assert-WtDone -Case $c -Result $r -Line '^D: 64\.0 GiB, \d+\.\d GiB free$'
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Resize-Partition' 'The writes'
  }
  Test-WtDiskCase 'Grow [renumbered]: A disk that comes back under another number while its size is waited for is refused, and the disk that took its number is not touched' {
    foreach ($style in @('RAW', 'GPT')) {
      # Disk 1 shows 32 GiB, then comes back as disk 3 of 64 GiB, while another volume, never written, is disk 1.
      $d = New-WtDisk -Style $style
      $d['SizeAfter'] = @{ refreshes = 2; size = 64GB }
      $d['NumberAfter'] = @{ refreshes = 2; number = 3 }
      $other = New-WtDisk -Serial 'vol0e00000000000000e_00000001.' -SizeGiB 64
      $other['AppearsAfter'] = 2
      $c = New-WtHost -Disks @($d, $other)
      $r = Invoke-WtSetUp -Case $c -GiB 64
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match 'went away while its size was read') ("The line ({0}): {1}" -f $style, $r.Stderr.Trim())
      $state = Get-WtState -Case $c
      Assert-WtEqual ((@($state.disks | Where-Object { $_.Number -ne 0 } | ForEach-Object { "$($_.Number) $($_.PartitionStyle)" }) | Sort-Object) -join ', ') "1 RAW, 3 $style" 'The disks after'
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker'
    }
  }
  Test-WtDiskCase 'Grow [late]: A disk that never shows its new size is a failure after 60 seconds with nothing changed, set up or RAW' {
    foreach ($style in @('GPT', 'RAW')) {
      $parts = if ($style -eq 'GPT') { @((New-WtPart -Reserved), (New-WtPart -Letter 'D' -FileSystem 'NTFS' -SizeGiB 32)) } else { @() }
      $d = New-WtDisk -Style $style
      $d.IsOffline = $false
      $d.IsReadOnly = $false
      $c = New-WtHost -Disks @($d) -Partitions $parts
      $r = Invoke-WtSetUp -Case $c -GiB 64
      Assert-WtRefused -Case $c -Result $r
      Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 "Changes ($style)"
      $want = if ($style -eq 'GPT') { 'still shows 32\.0 GiB, not 64 GiB, after 60 seconds; its file system was not grown\.' } else { 'still shows 32\.0 GiB, not 64 GiB, after 60 seconds, so it was not set up and nothing on it was changed\.' }
      Assert-Wt ($r.Stderr -match $want) ("The line ({0}): {1}" -f $style, $r.Stderr.Trim())
      Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'No marker'
    }
  }
  Test-WtDiskCase 'Grow: A partition within 1 MiB of its largest size is not resized' {
    $part = New-WtPart -Letter 'D' -FileSystem 'NTFS' -SizeGiB 32
    $part.Size = 32GB - 16MB - 16896 - 1MB
    $c = New-WtHost -Disks @((New-WtDisk -Style 'GPT')) -Partitions @((New-WtPart -Reserved), $part)
    $r = Invoke-WtSetUp -Case $c
    Assert-WtDone -Case $c -Result $r
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') '' 'The writes'
  }

  # --- Release ----------------------------------------------------------------------------------------------------
  Test-WtDiskCase 'Release: The disk is taken offline and the marker removed, and nothing is written to it' {
    $d = New-WtDisk -Style 'GPT'
    $d.IsOffline = $false
    $c = New-WtHost -Marker -Disks @($d) -Partitions @((New-WtPart -Reserved), (New-WtPart -Letter 'D' -FileSystem 'NTFS'))
    $r = Invoke-WtRelease -Case $c
    Assert-WtDone -Case $c -Result $r
    Assert-WtEqual ((Get-WtChanges -Case $c) -join '; ') 'Set-Disk 1 IsOffline=True' 'The changes'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Marker)) 'The marker MUST be gone'
  }
  Test-WtDiskCase 'Release: A disk that is not there is exit 0, saying so, with nothing changed' {
    $c = New-WtHost -Disks @((New-WtDisk -Serial 'vol0e00000000000000e_00000001.'))
    $r = Invoke-WtRelease -Case $c
    Assert-WtDone -Case $c -Result $r -Line '^[A-Z]'
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
  }

  # --- Usage ------------------------------------------------------------------------------------------------------
  Test-WtDiskCase 'Usage: A command line that is neither form is exit 2 with nothing changed' {
    foreach ($arguments in @('', "-Volume $volD", "-SetUp -Volume $volD")) {
      $c = New-WtHost
      $r = Invoke-WtDisk -Case $c -Arguments $arguments
      Assert-WtEqual $r.ExitCode 2 ("Exit code for '{0}'. {1}" -f $arguments, (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
      Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes'
    }
  }

  Test-WtDiskCase 'Restore: A RAW copy that reads like a new disk is never initialized or formatted' {
    $c = New-WtHost
    $r = Invoke-WtDisk -Case $c -Arguments "-Restore -Volume $volD -Letter D -GiB 32"
    Assert-WtRefused -Case $c -Result $r
    Assert-Wt ($r.Stderr -match 'copy') 'The refusal names the copy'
  }

  Test-WtDiskCase 'Restore: A marker with a matching hash cannot authorize a format on a copy' {
    foreach ($hasPartition in @($true, $false)) {
      $parts = @((New-WtPart -Reserved))
      if ($hasPartition) { $parts += New-WtPart -FileSystem 'RAW' }
      $c = New-WtHost -Marker -Hashed -Disks @((New-WtDisk -Style 'GPT')) -Partitions $parts
      $r = Invoke-WtDisk -Case $c -Arguments "-Restore -Volume $volD -Letter D -GiB 32"
      Assert-Wt (@(Get-WtWrites -Case $c) -cnotcontains 'Format-Volume') 'A copy MUST NOT be formatted'
      Assert-WtRefused -Case $c -Result $r
      Assert-Wt ($r.Stderr -match 'copy') 'The refusal names the copy'
    }
  }

  Test-WtDiskCase 'Restore: Only the copy gets a new disk identifier, is grown and stays put on retry' {
    $source = New-WtDisk -Number 2 -Serial ('vol' + ('3' * 17)) -Style 'GPT'
    $source.Guid = [guid]::NewGuid().ToString('B')
    $source.IsOffline = $false
    $source.IsReadOnly = $false
    $copy = New-WtDisk -Style 'GPT' -SizeGiB 64
    $copy.Guid = $source.Guid
    $copy.OfflineReason = 'Collision'
    $parts = @((New-WtPart -Disk 2 -Letter 'E' -FileSystem 'NTFS'), (New-WtPart -Reserved), (New-WtPart -FileSystem 'NTFS'))
    $parts[0].Guid = [guid]::NewGuid().ToString('B')
    $parts[2].Guid = $parts[0].Guid
    $c = New-WtHost -Disks @($source, $copy) -Partitions $parts
    $arguments = "-Restore -Volume $volD -Letter D -GiB 64"
    Assert-WtDone -Case $c -Result (Invoke-WtDisk -Case $c -Arguments $arguments) -Line '^D: 64\.0 GiB,'
    Assert-WtEqual ((Get-WtWrites -Case $c) -join ',') 'Resize-Partition,Set-Partition' 'The writes'
    Assert-WtOnLetter -Case $c
    $state = Get-WtState -Case $c
    Assert-WtEqual $state.disks[1].Guid $source.Guid 'The source identifier'
    Assert-Wt ($state.disks[2].Guid -ne $source.Guid) 'The copy has its own disk identifier'
    Assert-WtEqual $state.partitions[1].Guid $parts[0].Guid 'The source partition identifier'
    Assert-Wt ($state.partitions[3].Guid -ne $parts[0].Guid) 'The copy has its own partition identifier'
    Assert-Wt (@(Get-WtChanges -Case $c | Where-Object { $_ -cmatch '^\S+ 2\b' }).Count -eq 0) 'The source disk was left alone'
    Assert-WtDone -Case $c -Result (Invoke-WtDisk -Case $c -Arguments $arguments)
    Assert-WtEqual (@(Get-WtChanges -Case $c).Count) 0 'Changes on retry'
  }

  Test-WtCase ('Seam: Nothing was written outside the throwaway home' + $(if ($Shard -gt 0) { ', by part ' + $Shard })) { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
