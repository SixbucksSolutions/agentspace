#Requires -Version 7
# RFC 2119 keywords in these comments. The capitals are load-bearing.
#
# The cases exercise #0712's -SetUp contract (D257 F7 to F10 and R3, D258 P4).
# Storage commands MUST resolve to stand-ins in the child. The child disables module
# auto-loading, has an empty PATH, and reads raw disk edges only through the test seam.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) 'agentspace-scratch.ps1'
$spaceName = 'agentspace-fast-scratch'
$scratchLabel = 'fast-scratch'

$standIns = @'
param([string]$ScriptPath, [switch]$SetUp)

$ErrorActionPreference = 'Stop'
Import-Module Microsoft.PowerShell.Management, Microsoft.PowerShell.Utility
$global:PSModuleAutoLoadingPreference = 'None'
$global:ScratchFixturePath = Join-Path $env:AGENTSPACE_SCRATCH_TEST_DIR 'state.json'
$global:ScratchFixture = Get-Content -LiteralPath $global:ScratchFixturePath -Raw | ConvertFrom-Json -AsHashtable

function Save-ScratchFixture {
  $global:ScratchFixture | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $global:ScratchFixturePath
}

function Add-ScratchOperation([string]$Operation) {
  $global:ScratchFixture.Changes += @($Operation)
  Save-ScratchFixture
}

function Get-Disk {
  [CmdletBinding()]
  param($VirtualDisk)
  $global:ScratchFixture.Disks | Where-Object {
    -not $_.HiddenByPool -and ($null -eq $VirtualDisk -or $_.IsVirtual)
  } | ForEach-Object { [pscustomobject]$_ }
}

function Get-Partition {
  [CmdletBinding()]
  param()
  $global:ScratchFixture.Partitions | ForEach-Object { [pscustomobject]$_ }
}

function Get-Volume {
  [CmdletBinding()]
  param($Partition, $FilePath)
  if ($FilePath) {
    if ($FilePath -ne 'S:\') { throw 'Unknown path' }
    if ($global:ScratchFixture.NamedDrive -eq 'S') { return [pscustomobject]@{ UniqueId = 'Other' } }
    $Partition = $global:ScratchFixture.Partitions | Where-Object { $_.DriveLetter -eq 'S' }
  }
  $parts = $global:ScratchFixture.Partitions
  if ($null -ne $Partition) {
    $parts = $parts | Where-Object {
      $_.DiskNumber -eq $Partition.DiskNumber -and $_.PartitionNumber -eq $Partition.PartitionNumber
    }
  } else {
    $global:ScratchFixture.OtherVolumes | ForEach-Object { [pscustomobject]$_ }
  }
  foreach ($part in $parts) {
    if ($part.Type -ne 'Reserved') {
      [pscustomobject]@{
        DriveLetter = $part.DriveLetter
        FileSystem = $part.FileSystem
        UniqueId = "Fixture-$($part.DiskNumber)"
        HealthStatus = if ($global:ScratchFixture.Fault -eq 'Unhealthy') { 'Warning' } else { 'Healthy' }
        FileSystemType = $part.FileSystem
        FileSystemLabel = $part.FileSystemLabel
      }
    }
  }
}

function Get-PSDrive {
  [CmdletBinding()]
  param($Name, $PSProvider)
  if ($global:ScratchFixture.NamedDrive -eq $Name -and $Name -eq 'S') {
    [pscustomobject]@{ Name = 'S'; Root = 'S:\' }
    return
  }
  Write-Error -Message 'The drive does not exist.' -Category ObjectNotFound
}

function Get-StoragePool {
  [CmdletBinding()]
  param()
  if ($null -ne $global:ScratchFixture.Pool) { [pscustomobject]$global:ScratchFixture.Pool }
}

function Get-PhysicalDisk {
  [CmdletBinding()]
  param($StoragePool)
  $members = $global:ScratchFixture.Physical
  if ($null -ne $StoragePool) {
    $members = $members | Where-Object { $_.DeviceId -in $global:ScratchFixture.Pool.Members }
  }
  $members | ForEach-Object { [pscustomobject]$_ }
}

function Get-VirtualDisk {
  [CmdletBinding()]
  param($StoragePool)
  if ($null -ne $StoragePool -and $null -ne $global:ScratchFixture.Virtual) {
    [pscustomobject]$global:ScratchFixture.Virtual
  }
}

function Find-ScratchDisk([int]$Number) {
  $disk = @($global:ScratchFixture.Disks | Where-Object { $_.Number -eq $Number })
  if ($disk.Count -ne 1) { throw 'The disk argument MUST select one fixture disk.' }
  return $disk[0]
}

function Find-ScratchPartition([int]$DiskNumber, [int]$PartitionNumber) {
  $part = @($global:ScratchFixture.Partitions | Where-Object {
    $_.DiskNumber -eq $DiskNumber -and $_.PartitionNumber -eq $PartitionNumber
  })
  if ($part.Count -ne 1) { throw 'The partition argument MUST select one fixture partition.' }
  return $part[0]
}

function Set-Disk {
  [CmdletBinding()]
  param([int]$Number, [bool]$IsOffline, [bool]$IsReadOnly)
  Add-ScratchOperation "Set-Disk $Number"
  $disk = Find-ScratchDisk $Number
  if ($PSBoundParameters.ContainsKey('IsOffline')) { $disk.IsOffline = $IsOffline }
  if ($PSBoundParameters.ContainsKey('IsReadOnly')) { $disk.IsReadOnly = $IsReadOnly }
  Save-ScratchFixture
}

function Initialize-Disk {
  [CmdletBinding()]
  param([int]$Number, [string]$PartitionStyle)
  Add-ScratchOperation "Initialize-Disk $Number"
  $disk = Find-ScratchDisk $Number
  if ($disk.PartitionStyle -ne 'RAW') { throw 'The disk already has a partition table.' }
  $disk.PartitionStyle = $PartitionStyle
  Save-ScratchFixture
}

function New-Partition {
  [CmdletBinding()]
  param([int]$DiskNumber, [switch]$UseMaximumSize)
  Add-ScratchOperation "New-Partition $DiskNumber"
  $disk = Find-ScratchDisk $DiskNumber
  if ($disk.PartitionStyle -ne 'GPT' -or -not $UseMaximumSize) { throw 'A GPT disk and maximum size are required.' }
  $part = @{
    DiskNumber = $DiskNumber; PartitionNumber = 2; Guid = 'Partition'; DriveLetter = ''; FileSystem = ''
    FileSystemLabel = ''; Type = 'Basic'; AccessPaths = @(); Payload = ''; Offset = 4096; Size = 8192
  }
  if ($global:ScratchFixture.Fault -eq 'NewForeignVolume') {
    $part.FileSystem = 'ReFS'
    $part.FileSystemLabel = 'Project data'
    $part.Payload = 'Fixture user data'
  }
  $global:ScratchFixture.Partitions += @($part)
  Save-ScratchFixture
  [pscustomobject]$part
}

function Format-Volume {
  [CmdletBinding(SupportsShouldProcess)]
  param($Partition, [string]$FileSystem, [string]$NewFileSystemLabel)
  Add-ScratchOperation "Format-Volume $($Partition.DiskNumber)"
  if ($PSBoundParameters['Confirm'] -ne $false) { throw 'The format MUST be non-interactive.' }
  if ($global:ScratchFixture.Fault -eq 'FormatRefused') { throw 'The storage provider refused to format the volume.' }
  $part = Find-ScratchPartition $Partition.DiskNumber $Partition.PartitionNumber
  $part.FileSystem = $FileSystem
  $part.FileSystemLabel = $NewFileSystemLabel
  $part.Payload = ''
  $reply = [pscustomobject]$part
  if ($global:ScratchFixture.Fault -eq 'LostLabel') { $part.FileSystemLabel = '' }
  Save-ScratchFixture
  $reply
}

function Set-Partition {
  [CmdletBinding()]
  param([int]$DiskNumber, [int]$PartitionNumber, [string]$NewDriveLetter)
  Add-ScratchOperation "Set-Partition $DiskNumber"
  $part = Find-ScratchPartition $DiskNumber $PartitionNumber
  if ($global:ScratchFixture.Fault -ne 'LostLetter') {
    $part.DriveLetter = $NewDriveLetter
    $part.AccessPaths = @('{0}:\' -f $NewDriveLetter)
  }
  Save-ScratchFixture
}

function New-StoragePool {
  [CmdletBinding()]
  param([string]$FriendlyName, [string]$StorageSubSystemFriendlyName, [object[]]$PhysicalDisks)
  Add-ScratchOperation 'New-StoragePool'
  if ($StorageSubSystemFriendlyName -notlike 'Windows Storage*') { throw 'The Windows storage subsystem is required.' }
  $global:ScratchFixture.Pool = @{
    FriendlyName = $FriendlyName
    IsPrimordial = $false
    Members = @($PhysicalDisks | ForEach-Object { $_.DeviceId })
  }
  foreach ($disk in $global:ScratchFixture.Physical) {
    if ($disk.DeviceId -in $global:ScratchFixture.Pool.Members) { $disk.CanPool = $false }
  }
  foreach ($disk in $global:ScratchFixture.Disks) {
    if ([string]$disk.Number -in $global:ScratchFixture.Pool.Members) { $disk.HiddenByPool = $true }
  }
  Save-ScratchFixture
  [pscustomobject]$global:ScratchFixture.Pool
}

function New-VirtualDisk {
  [CmdletBinding()]
  param(
    [string]$StoragePoolFriendlyName, [string]$FriendlyName, [string]$ResiliencySettingName,
    [string]$ProvisioningType, [int]$NumberOfColumns, [switch]$UseMaximumSize
  )
  Add-ScratchOperation 'New-VirtualDisk'
  if ($StoragePoolFriendlyName -ne $global:ScratchFixture.Pool.FriendlyName -or -not $UseMaximumSize) {
    throw 'The virtual disk MUST select the fixture pool and use its maximum size.'
  }
  $global:ScratchFixture.Virtual = @{
    FriendlyName = $FriendlyName; ResiliencySettingName = $ResiliencySettingName
    ProvisioningType = $ProvisioningType; NumberOfColumns = $NumberOfColumns
  }
  $global:ScratchFixture.Disks += @{
    Number = 19; IsVirtual = $true; Size = 34MB; PartitionStyle = 'RAW'
    FriendlyName = $FriendlyName; Model = 'Microsoft Storage Space Device'; BusType = 'Spaces'
    SerialNumber = 'FixtureSpace'; IsBoot = $false; IsSystem = $false; IsOffline = $false; IsReadOnly = $false
  }
  Save-ScratchFixture
  [pscustomobject]$global:ScratchFixture.Virtual
}

foreach ($name in @(
    'Import-Module', 'Get-CimInstance', 'Clear-Disk', 'Remove-Partition', 'Remove-StoragePool',
    'Remove-VirtualDisk', 'Reset-PhysicalDisk', 'Set-Volume', 'Add-PartitionAccessPath',
    'Remove-PartitionAccessPath', 'diskpart', 'diskpart.exe', 'format', 'format.com', 'mountvol', 'mountvol.exe'
  )) {
  Set-Item -Path "function:script:$name" -Value ([scriptblock]::Create("Add-ScratchOperation 'Forbidden $name'; throw 'Forbidden $name.'"))
}

if ($SetUp) { & $ScriptPath -SetUp } else { & $ScriptPath }
exit $LASTEXITCODE
'@

function New-WtScratchDisk {
  param(
    [int]$Number = 7, [string]$Kind = 'Instance', [string]$Serial = '',
    [string]$PartitionStyle = 'RAW', [switch]$Boot, [switch]$System, [switch]$CannotPool
  )
  if ($Kind -eq 'Instance') {
    $model = 'Amazon EC2 NVMe'
    $name = 'NVMe Amazon EC2 NVMe'
    if ($Serial -eq '') { $Serial = '09AF_0123_4567_89AB_CDEF_0123_4567_00{0:X2}.' -f $Number }
  } else {
    $model = 'Amazon Elastic B'
    $name = 'NVMe Amazon Elastic B'
    if ($Serial -eq '') { $Serial = 'vol0000000000000000{0:X}_00000001.' -f $Number }
  }
  return @{
    Number = $Number; Model = $model; FriendlyName = $name; SerialNumber = $Serial
    Size = 34MB; PartitionStyle = $PartitionStyle; BusType = 'NVMe'
    IsBoot = [bool]$Boot; IsSystem = [bool]$System; IsOffline = $false; IsReadOnly = $false
    CanPool = ($Kind -eq 'Instance' -and -not $CannotPool)
  }
}

function New-WtScratchPartition {
  param([int]$Number = 7, [string]$Letter = '', [string]$FileSystem = 'NTFS', [string]$Label = $scratchLabel)
  return @{
    DiskNumber = $Number; PartitionNumber = 2; Guid = 'Partition'; DriveLetter = $Letter; Type = 'Basic'
    FileSystem = $FileSystem; FileSystemLabel = $Label; Payload = 'Fixture user data'; Offset = 4096; Size = 8192
    AccessPaths = @(if ($Letter) { '{0}:\' -f $Letter })
  }
}

function New-WtScratchCase {
  param(
    [hashtable[]]$Disks = @((New-WtScratchDisk)), [hashtable[]]$Partitions = @(),
    [hashtable[]]$OtherVolumes = @(), [string]$NamedDrive = '', [string]$Fault = '',
    [int[]]$NonzeroEdges = @(), [switch]$NoEdgeRead, [switch]$Wiped, [int]$WriteAt = -1,
    [switch]$AsciiRun, [switch]$RepeatedByte
  )
  $parent = New-WtCase -TestHome $testHome
  $dir = New-WtFolder -TestHome $testHome -Path (Join-Path $parent ([IO.Path]::GetRandomFileName()))
  $state = @{
    Disks = $Disks; Partitions = $Partitions; OtherVolumes = $OtherVolumes; NamedDrive = $NamedDrive
    Pool = $null; Virtual = $null; Fault = $Fault; Changes = @()
    Physical = @(foreach ($disk in $Disks) {
      @{
        DeviceId = [string]$disk.Number; Model = $disk.Model; FriendlyName = $disk.FriendlyName
        SerialNumber = $disk.SerialNumber; CanPool = $disk.CanPool; Size = $disk.Size; BusType = $disk.BusType
      }
    })
  }
  $facts = Join-Path $dir 'state.json'
  Write-WtText -TestHome $testHome -Path $facts -Text ($state | ConvertTo-Json -Depth 8)
  if (-not $NoEdgeRead) {
    foreach ($disk in $Disks) {
      $bytes = [byte[]]::new($disk.Size)
      if (-not $Wiped) {
        [Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
        [Array]::Clear($bytes, 0, 16KB)
        [Array]::Clear($bytes, ($bytes.Length - 16KB), 16KB)
      }
      foreach ($offset in $NonzeroEdges) { $bytes[$offset] = 1 }
      # A run with no frequent byte and a frequent byte outside ASCII exercise the rules independently.
      if ($AsciiRun) { for ($i = 0; $i -lt 64; $i++) { $bytes[64KB + $i] = $i } }
      if ($RepeatedByte) { for ($i = 0; $i -lt 65; $i++) { $bytes[33MB + $i] = 255 } }
      if ($WriteAt -ge 0) { [Array]::Clear($bytes, $WriteAt, 128) }
      Write-WtBytes -TestHome $testHome -Path (Join-Path $dir 'raw' ([string]$disk.Number)) -Bytes $bytes
    }
  }
  $runner = Join-Path $dir 'stand-ins.ps1'
  Write-WtText -TestHome $testHome -Path $runner -Text $standIns
  return [pscustomobject]@{ Dir = $dir; Runner = $runner; State = $facts; Marker = Join-Path $dir 'fast-scratch' }
}

function Invoke-WtScratch {
  param($Case, [switch]$WithoutSetUp)
  $child = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{
    AGENTSPACE_SCRATCH_TEST_DIR = $Case.Dir
    PATH = ''
  }
  $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Case.Runner, '-ScriptPath', $scriptPath)
  if (-not $WithoutSetUp) { $arguments += '-SetUp' }
  return Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments $arguments -ChildEnvironment $child -TimeoutSeconds 30 -WorkingDirectory $testHome.UserProfile
}

function Get-WtScratchState($Case) {
  return Read-WtText -Path $Case.State | ConvertFrom-Json -AsHashtable
}

function Assert-WtScratchReady($Case, $Result) {
  Assert-WtEqual $Result.ExitCode 0 'Scratch exit code'
  $lines = @(Get-WtLines -Text $Result.Stdout)
  Assert-WtEqual $lines.Count 1 'Success stdout lines'
  Assert-Wt ($lines[0] -match 'S:') 'The success line MUST identify S:.'
  Assert-WtEqual @(Get-WtLines -Text $Result.Stderr).Count 0 'Success stderr lines'
  Assert-Wt (Test-Path -LiteralPath $Case.Marker -PathType Leaf) 'The ready mark MUST be present.'
  $ready = @((Get-WtScratchState $Case).Partitions | Where-Object { $_.DriveLetter -eq 'S' })
  Assert-WtEqual $ready.Count 1 'Partitions at S:'
  Assert-WtEqual $ready[0].FileSystem 'NTFS' 'File system at S:'
  Assert-WtEqual $ready[0].FileSystemLabel $scratchLabel 'Label at S:'
}

function Assert-WtScratchRefused {
  param($Case, $Result, [string]$Reason = '.', [int]$ExitCode = 1, [switch]$AfterChange)
  Assert-WtEqual $Result.ExitCode $ExitCode 'Scratch exit code'
  Assert-WtEqual @(Get-WtLines -Text $Result.Stdout).Count 0 'Refusal stdout lines'
  $lines = @(Get-WtLines -Text $Result.Stderr)
  Assert-WtEqual $lines.Count 1 'Refusal stderr lines'
  Assert-Wt (-not (Test-Path -LiteralPath $Case.Marker)) 'A refusal MUST leave no ready mark.'
  $changes = @((Get-WtScratchState $Case).Changes)
  Assert-Wt (@($changes | Where-Object { $_ -like 'Forbidden *' }).Count -eq 0) 'No forbidden storage command MAY be called.'
  if (-not $AfterChange) { Assert-WtEqual $changes.Count 0 'Storage changes after refusal' }
  Assert-Wt ($lines[0] -match $Reason) 'The refusal line MUST give the expected reason.'
}

$testHome = New-WtHome
try {
  $realBefore = Get-WtRealMark
  Assert-WtScriptExists -Path $scriptPath

  Test-WtCase 'Scratch (plant ws-lock): A second caller refuses while setup owns the mutex' {
    $case = New-WtScratchCase
    $name = 'Global\agentspace-fast-scratch-test-' + [IO.Path]::GetFileName($case.Dir)
    $held = [Threading.Mutex]::new($true, $name)
    try {
      Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'still running'
    } finally {
      $held.ReleaseMutex()
      $held.Dispose()
    }
  }

  Test-WtCase 'Scratch (plant ws-health): A labelled but unhealthy volume is left alone' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -Letter S)) -Fault Unhealthy
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'healthy'
  }

  Test-WtCase 'Scratch (plant ws-missing): No instance disk is a one-line refusal with no ready mark' {
    $case = New-WtScratchCase -Disks @()
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason '^No instance storage disk is present\.$'
  }

  Test-WtCase 'Scratch (plant ws-usage): A bare command is usage and leaves storage unchanged' {
    $case = New-WtScratchCase
    Assert-WtScratchRefused $case (Invoke-WtScratch $case -WithoutSetUp) -ExitCode 2
  }

  Test-WtCase 'Scratch (plant ws-mark): A fresh raw NVMe disk becomes NTFS at S: while EBS stays untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -Kind Ebs -Number 4), (New-WtScratchDisk))
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    $state = Get-WtScratchState $case
    Assert-WtEqual ($state.Changes -join ', ') 'Initialize-Disk 7, New-Partition 7, Format-Volume 7, Set-Partition 7' 'Raw setup mutations'
    Assert-WtEqual $state.Disks[0].PartitionStyle 'RAW' 'EBS partition style'
  }

  Test-WtCase 'Scratch (plant ws-ebs): An EBS disk with fresh instance bytes is left untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -Kind Ebs))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'instance storage'
  }

  Test-WtCase 'Scratch (plant ws-serial): An instance model with an EBS serial is a refusal' {
    $disk = New-WtScratchDisk -Serial 'vol00000000000000007_00000001.'
    $case = New-WtScratchCase -Disks @($disk)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|identif|serial|model'
  }

  Test-WtCase 'Scratch (plant ws-model): An EBS model with an instance serial is a refusal' {
    $disk = New-WtScratchDisk -Kind Ebs -Serial '09AF_0123_4567_89AB_CDEF_0123_4567_0007.'
    $case = New-WtScratchCase -Disks @($disk)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|identif|serial|model'
  }

  Test-WtCase 'Scratch (plant ws-sibling): A contradictory disk prevents formatting its otherwise clean sibling' {
    $clean = New-WtScratchDisk
    $contradictory = New-WtScratchDisk -Number 9
    $contradictory.Model = 'Amazon Elastic B'
    $case = New-WtScratchCase -Disks @($clean, $contradictory)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|identif|serial|model'
  }

  Test-WtCase 'Scratch (plant ws-name): A name that disagrees with an instance model and serial is a refusal' {
    $disk = New-WtScratchDisk
    $disk.FriendlyName = 'NVMe Amazon Elastic B'
    $case = New-WtScratchCase -Disks @($disk)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|identif|serial|model|name'
  }

  Test-WtCase 'Scratch (plant ws-serial): A known instance model with a malformed serial is a refusal' {
    $disk = New-WtScratchDisk -Serial '09AF_0123_4567_89AB_CDEF_0123_4567_0007'
    $case = New-WtScratchCase -Disks @($disk)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|identif|serial|model'
  }

  Test-WtCase 'Scratch (plant ws-bootdisk): An instance-looking boot disk is left untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -Boot))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'boot|system|disk'
  }

  Test-WtCase 'Scratch (plant ws-system): An instance-looking system disk is left untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -System))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'boot|system|disk'
  }

  Test-WtCase 'Scratch (plant ws-cdrive): A candidate carrying C: is left untouched even without a boot or system flag' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -Letter C))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'C:|boot|system|disk'
  }

  Test-WtCase 'Scratch (plant ws-occupied): A foreign partition occupying S: prevents any writes to a raw candidate' {
    $disks = @((New-WtScratchDisk -Kind Ebs -Number 4 -PartitionStyle GPT), (New-WtScratchDisk))
    $case = New-WtScratchCase -Disks $disks -Partitions @((New-WtScratchPartition -Number 4 -Letter S -Label 'Project data'))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'S:'
  }

  Test-WtCase 'Scratch (plant ws-occupied): An optical volume occupying S: prevents any storage writes' {
    $case = New-WtScratchCase -OtherVolumes @(@{ DriveLetter = 'S'; FileSystem = 'UDF'; FileSystemLabel = 'Optical media' })
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'S:'
  }

  Test-WtCase 'Scratch (plant ws-occupied): A mapped S: without a local volume or partition prevents writes' {
    $case = New-WtScratchCase -NamedDrive S
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'S:'
  }

  Test-WtCase 'Scratch (plant ws-project): A project file system is left as it was' {
    $disk = New-WtScratchDisk -PartitionStyle GPT
    $part = New-WtScratchPartition -Letter F -FileSystem ReFS -Label 'Project data'
    $case = New-WtScratchCase -Disks @($disk) -Partitions @($part)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'file system|filesystem|partition|format|label'
    $saved = (Get-WtScratchState $case).Partitions[0]
    Assert-WtEqual $saved.Payload $part.Payload 'Project data'
    Assert-WtEqual $saved.DriveLetter 'F' 'Project drive letter'
  }

  Test-WtCase 'Scratch (plant ws-label): NTFS with a foreign label is left untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -Label 'Project data'))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'file system|filesystem|partition|format|label'
  }

  Test-WtCase 'Scratch (plant ws-filesystem): The scratch label on a foreign file system is left untouched' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -FileSystem ReFS))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'file system|filesystem|partition|format|label'
  }

  Test-WtCase 'Scratch (plant ws-partition): A raw disk with a partition is left untouched' {
    $case = New-WtScratchCase -Partitions @((New-WtScratchPartition -FileSystem '' -Label ''))
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|raw|partition'
  }

  Test-WtCase 'Scratch (plant ws-edges): A raw disk with a nonzero first edge is left untouched' {
    $case = New-WtScratchCase -NonzeroEdges @(16KB - 1)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|raw|empty|zero'
  }

  Test-WtCase 'Scratch (plant ws-edges): A raw disk with a nonzero last edge is left untouched' {
    $case = New-WtScratchCase -NonzeroEdges @(34MB - 16KB)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|raw|empty|zero'
  }

  Test-WtCase 'Scratch (plant ws-noise): A wiped disk of zeros is left untouched' {
    $case = New-WtScratchCase -Wiped
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'raw disk'
  }

  Test-WtCase 'Scratch (plant ws-noise): A write beyond the zero edge at a file system offset is left untouched' {
    $case = New-WtScratchCase -WriteAt 64KB
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'raw disk'
  }

  Test-WtCase 'Scratch (plant ws-noise): A write in the tail ahead of the zero edge is left untouched' {
    $case = New-WtScratchCase -WriteAt 33MB
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'raw disk'
  }

  Test-WtCase 'Scratch (plant ws-ascii): A run of 64 different ASCII bytes prevents setup' {
    $case = New-WtScratchCase -AsciiRun
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'raw disk'
  }

  Test-WtCase 'Scratch (plant ws-frequency): A frequent high byte without ASCII text prevents setup' {
    $case = New-WtScratchCase -RepeatedByte
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'raw disk'
  }

  Test-WtCase 'Scratch (plant ws-shadow): A mapping that shadows the labelled volume prevents success' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -Letter S)) -NamedDrive S
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'S:'
  }

  Test-WtCase 'Scratch (plant ws-project): An interrupted format leaves a partition that is never reformatted' {
    $part = New-WtScratchPartition -FileSystem RAW -Label ''
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @($part)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'file system'
  }

  Test-WtCase 'Scratch (plant ws-unreadable): An unreadable raw disk is left untouched' {
    $case = New-WtScratchCase -NoEdgeRead
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|read|verify'
  }

  Test-WtCase 'Scratch (plant ws-mount): An owned NTFS volume is assigned S: without rewriting its data' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition))
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    $state = Get-WtScratchState $case
    Assert-WtEqual ($state.Changes -join ', ') 'Set-Partition 7' 'Reattachment mutations'
    Assert-WtEqual $state.Partitions[0].Payload 'Fixture user data' 'Reattached data'
  }

  Test-WtCase 'Scratch (plant ws-reuse): A second call leaves the already-ready volume and its mark unchanged' {
    $case = New-WtScratchCase -Disks @((New-WtScratchDisk -PartitionStyle GPT)) -Partitions @((New-WtScratchPartition -Letter S))
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    Set-WtWritten -TestHome $testHome -Path $case.Marker -WrittenUnix 1234567890
    $timeBefore = [IO.File]::GetLastWriteTimeUtc($case.Marker)
    $markBefore = Read-WtBytes -Path $case.Marker
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    $state = Get-WtScratchState $case
    Assert-WtEqual $state.Changes.Count 0 'Reuse mutations'
    Assert-WtEqual $state.Partitions[0].Payload 'Fixture user data' 'Reused data'
    Assert-Wt ([IO.File]::GetLastWriteTimeUtc($case.Marker) -eq $timeBefore) 'Reuse MUST leave the mark timestamp alone.'
    Assert-Wt (Test-WtBytesEqual -Left (Read-WtBytes -Path $case.Marker) -Right $markBefore) 'Reuse MUST leave the mark content alone.'
  }

  Test-WtCase 'Scratch (plant ws-changed): A foreign volume discovered after partitioning is left untouched' {
    $case = New-WtScratchCase -Fault NewForeignVolume
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'file system|filesystem|label' -AfterChange
    $state = Get-WtScratchState $case
    Assert-WtEqual ($state.Changes -join ', ') 'Initialize-Disk 7, New-Partition 7' 'Changes before finding the foreign volume'
    Assert-WtEqual $state.Partitions[0].Payload 'Fixture user data' 'Foreign volume data'
  }

  Test-WtCase 'Scratch (plant ws-failed): A format refusal leaves no ready mark or drive letter' {
    $case = New-WtScratchCase -Fault FormatRefused
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'format' -AfterChange
    Assert-WtEqual ((Get-WtScratchState $case).Changes -join ', ') 'Initialize-Disk 7, New-Partition 7, Format-Volume 7' 'Changes through the refused format'
  }

  Test-WtCase 'Scratch (plant ws-label): A format reply without a persisted label fails read-back' {
    $case = New-WtScratchCase -Fault LostLabel
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'verify|read|label|ready|S:|volume' -AfterChange
    $changes = (Get-WtScratchState $case).Changes
    Assert-Wt ($changes -contains 'Format-Volume 7') 'The case MUST have reached the format call.'
    Assert-Wt ($changes -notcontains 'Set-Partition 7') 'A volume that lost its label MUST NOT be mounted.'
  }

  Test-WtCase 'Scratch (plant ws-letter): A successful letter assignment missing on read-back is a refusal' {
    $case = New-WtScratchCase -Fault LostLetter
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'verify|read|letter|ready|S:|volume' -AfterChange
    $changes = (Get-WtScratchState $case).Changes
    Assert-Wt ($changes -contains 'Set-Partition 7') 'The case MUST have reached the letter assignment call.'
  }

  Test-WtCase 'Scratch (plant ws-stripe): Two raw instance disks form one fixed two-column simple stripe' {
    $disks = @((New-WtScratchDisk), (New-WtScratchDisk -Number 9), (New-WtScratchDisk -Number 4 -Kind Ebs))
    $case = New-WtScratchCase -Disks $disks
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    $state = Get-WtScratchState $case
    Assert-WtEqual $state.Pool.FriendlyName $spaceName 'Storage pool name'
    Assert-WtEqual (($state.Pool.Members | Sort-Object) -join ', ') '7, 9' 'Storage pool members'
    Assert-WtEqual $state.Virtual.FriendlyName $spaceName 'Virtual disk name'
    Assert-WtEqual $state.Virtual.ResiliencySettingName 'Simple' 'Virtual disk resiliency'
    Assert-WtEqual $state.Virtual.ProvisioningType 'Fixed' 'Virtual disk provisioning'
    Assert-WtEqual $state.Virtual.NumberOfColumns 2 'Virtual disk columns'
    Assert-WtEqual ($state.Changes -join ', ') 'New-StoragePool, New-VirtualDisk, Initialize-Disk 19, New-Partition 19, Format-Volume 19, Set-Partition 19' 'Stripe setup mutations'
    Assert-WtScratchReady $case (Invoke-WtScratch $case)
    Assert-WtEqual ((Get-WtScratchState $case).Changes -join ', ') ($state.Changes -join ', ') 'Stripe reuse mutations'
  }

  Test-WtCase 'Scratch (plant ws-pair): A foreign file system on one candidate prevents creating a pool from either' {
    $disks = @((New-WtScratchDisk), (New-WtScratchDisk -Number 9 -PartitionStyle GPT))
    $part = New-WtScratchPartition -Number 9 -Letter F -Label 'Project data'
    $case = New-WtScratchCase -Disks $disks -Partitions @($part)
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|partition|file system|filesystem|pool|raw'
  }

  Test-WtCase 'Scratch (plant ws-poolable): An unpoolable instance disk prevents creating a pool from either disk' {
    $disks = @((New-WtScratchDisk), (New-WtScratchDisk -Number 9 -CannotPool))
    $case = New-WtScratchCase -Disks $disks
    Assert-WtScratchRefused $case (Invoke-WtScratch $case) -Reason 'disk|pool'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
