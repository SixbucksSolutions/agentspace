#Requires -Version 7
# RFC 2119 keywords in these comments. The capitals are load-bearing.
#
# agentspace-scratch.ps1 -SetUp (D257 F6 to F10, R3 and D258 P4).
# Only a lease that asked for scratch, or the boot task after the first success, calls this.
# The mark requests future set-ups. It MUST NOT be taken for evidence that a disk is ours.
# No partition found at entry is ever formatted, even after an interrupted set-up.
# AGENTSPACE_SCRATCH_TEST_DIR is for box/windows/tests alone. It holds the mark and raw\<number>
# in place of the physical drives. The tests stand functions in for the Storage commands.

param()

$ErrorActionPreference = 'Stop'
# The Storage commands run in a module of their own.
$global:ProgressPreference = 'SilentlyContinue'
$global:WarningPreference = 'SilentlyContinue'

if ($args.Count -ne 1 -or $args[0] -ine '-SetUp') {
    [Console]::Error.WriteLine('Usage: agentspace-scratch.ps1 -SetUp')
    exit 2
}

$spaceName = 'agentspace-fast-scratch'
$label = 'fast-scratch'
$testDir = $env:AGENTSPACE_SCRATCH_TEST_DIR
$stateDir = if ($testDir) { $testDir } else { 'C:\ProgramData\agentspace' }

function Stop-Scratch([string]$Reason) {
    [Console]::Error.WriteLine($Reason)
    exit 1
}

# A disagreement on either disk is a refusal of the whole request. Otherwise a pair with
# one bad serial would look like a single disk, which would be formatted on its own.
function Test-InstanceStorage($Disk) {
    $model = ([string]$Disk.Model).Trim() -ceq 'Amazon EC2 NVMe'
    $name = ([string]$Disk.FriendlyName).Trim() -ceq 'NVMe Amazon EC2 NVMe'
    $serial = [string]$Disk.SerialNumber -cmatch '\A(?:[0-9A-F]{4}_){7}[0-9A-F]{4}\.\z'
    if ($model -and $name -and $serial) { return $true }
    if ($model -or $name -or $serial) {
        Stop-Scratch 'The disk model, name and serial number disagree about instance storage.'
    }
    return $false
}

function Assert-ScratchDisk($Disk) {
    if ($null -eq $Disk.Number -or $Disk.IsBoot -ne $false -or $Disk.IsSystem -ne $false) {
        Stop-Scratch 'The disk cannot be distinguished from a boot or system disk.'
    }
    $system = @(Get-Partition -ErrorAction Stop | Where-Object {
        $_.DiskNumber -eq $Disk.Number -and ($_.IsBoot -or $_.IsSystem -or [string]$_.DriveLetter -eq 'C')
    })
    if ($system.Count) { Stop-Scratch 'The disk holds C: or a boot or system partition.' }
}

function Get-ScratchPool {
    $pools = @(Get-StoragePool -ErrorAction Stop | Where-Object { $_.FriendlyName -eq $spaceName })
    if ($pools.Count -gt 1 -or ($pools.Count -eq 1 -and $pools[0].IsPrimordial -ne $false)) {
        Stop-Scratch 'The fast scratch storage pool name is in use.'
    }
    return $pools
}

# Storage Spaces can hide its members from Get-Disk. The two actual physical disks of
# this pool MUST match the machine's two instance disks, even when reusing an old S:.
function Assert-ScratchPool($Pool, $Serials) {
    if ($null -eq $Pool -or $Serials.Count -ne 2) { Stop-Scratch 'The fast scratch pool or its disks are missing.' }
    $members = @(Get-PhysicalDisk -StoragePool $Pool -ErrorAction Stop)
    if ($members.Count -ne 2 -or $members[0].DeviceId -eq $members[1].DeviceId -or
        $members[0].SerialNumber -ceq $members[1].SerialNumber) {
        Stop-Scratch 'The fast scratch pool does not have two different disks.'
    }
    foreach ($member in $members) {
        if (-not (Test-InstanceStorage $member) -or $member.IsBoot -or $member.IsSystem -or
            $member.SerialNumber -cnotin $Serials) {
            Stop-Scratch 'The fast scratch pool does not hold the two instance storage disks.'
        }
    }
}

function Get-ScratchStripe($Pool, $Serials) {
    Assert-ScratchPool $Pool $Serials
    $spaces = @(Get-VirtualDisk -StoragePool $Pool -ErrorAction Stop)
    if ($spaces.Count -ne 1 -or $spaces[0].FriendlyName -cne $spaceName -or
        $spaces[0].ResiliencySettingName -ne 'Simple' -or $spaces[0].NumberOfColumns -ne 2 -or
        $spaces[0].ProvisioningType -ne 'Fixed') {
        Stop-Scratch 'The storage pool does not hold a single two-column fast scratch stripe.'
    }
    $stripe = @(Get-Disk -VirtualDisk $spaces[0] -ErrorAction Stop)
    if ($stripe.Count -ne 1 -or $stripe[0].SerialNumber -like 'vol*' -or
        $stripe[0].Model -like 'Amazon*' -or ($stripe[0].BusType -and $stripe[0].BusType -ne 'Spaces')) {
        Stop-Scratch 'Windows does not show the fast scratch stripe as one virtual disk.'
    }
    Assert-ScratchDisk $stripe[0]
    return $stripe[0]
}

# A disk number is only an address. Read the identity again before every write.
function Get-ScratchDisk($Target) {
    if ($Target.Stripe) {
        $disk = Get-ScratchStripe (Get-ScratchPool) $Target.Serials
    } else {
        $found = @(Get-Disk -ErrorAction Stop | Where-Object { $_.Number -eq $Target.Number })
        if ($found.Count -ne 1 -or -not (Test-InstanceStorage $found[0])) {
            Stop-Scratch 'Windows no longer shows the same instance storage disk.'
        }
        $disk = $found[0]
        Assert-ScratchDisk $disk
    }
    if ($disk.Number -ne $Target.Number -or $disk.Size -ne $Target.Size -or
        $disk.SerialNumber -cne $Target.SerialNumber -or $disk.UniqueId -cne $Target.UniqueId) {
        Stop-Scratch 'The identity or size of the fast scratch disk changed.'
    }
    return $disk
}

function New-ScratchTarget($Disk, $Serials, [bool]$Stripe) {
    return @{
        Number = $Disk.Number
        Size = $Disk.Size
        SerialNumber = $Disk.SerialNumber
        UniqueId = $Disk.UniqueId
        Serials = $Serials
        Stripe = $Stripe
    }
}

function Assert-ScratchLetterFree {
    if (@(Get-Partition -ErrorAction Stop | Where-Object { [string]$_.DriveLetter -eq 'S' }).Count -or
        @(Get-Volume -ErrorAction Stop | Where-Object { [string]$_.DriveLetter -eq 'S' }).Count) {
        Stop-Scratch 'Another partition or volume holds S:.'
    }
    # A mapped drive can have no local partition or volume.
    try {
        if (Get-PSDrive -Name S -ErrorAction Stop) { Stop-Scratch 'Another drive holds S:.' }
    } catch {
        if ($_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
    }
}

# RAW alone cannot distinguish an unused disk from a project file system Windows
# cannot read. D209 X10's noise test in memory, with the 16 KiB edges measured on
# m8id and g6 at xl and 2xl. The same loop in PowerShell would visit 34 million bytes per disk.
function Assert-ScratchRaw($Disk, [bool]$NewStripe = $false) {
    if ($Disk.PartitionStyle -ne 'RAW' -or $Disk.Size -lt 34MB -or
        @(Get-Partition -ErrorAction Stop | Where-Object { $_.DiskNumber -eq $Disk.Number }).Count) {
        Stop-Scratch 'An instance storage disk has a partition or is not raw. Its contents were left alone.'
    }
    # Only the stripe just made from two verified physical disks takes this path.
    # A new virtual disk has no AWS byte pattern. A pool found at entry never gets here.
    if ($NewStripe) { return }
    if (-not ('Agentspace.ScratchBytes' -as [type])) {
        Add-Type -TypeDefinition @'
namespace Agentspace {
    public static class ScratchBytes {
        // Outside the zero edges, 64 ASCII bytes in a row or any byte more
        // than 64 times in a 4 KiB block is evidence of a write (D209 X10).
        public static bool Fresh(byte[] bytes, int first, int end) {
            for (int i = 0; i < first; i++) if (bytes[i] != 0) return false;
            for (int i = end; i < bytes.Length; i++) if (bytes[i] != 0) return false;
            int[] counts = new int[256];
            int run = 0;
            for (int block = first; block < end; block += 4096) {
                System.Array.Clear(counts, 0, counts.Length);
                for (int i = block; i < block + 4096; i++) {
                    byte value = bytes[i];
                    if (++counts[value] > 64) return false;
                    run = value < 128 ? run + 1 : 0;
                    if (run >= 64) return false;
                }
            }
            return true;
        }
    }
}
'@
    }
    $path = if ($testDir) { Join-Path $testDir 'raw' ([string]$Disk.Number) } else { '\\.\PhysicalDrive' + $Disk.Number }
    $stream = [IO.FileStream]::new($path, 'Open', 'Read', 'ReadWrite', 0)
    try {
        $head = [byte[]]::new(32MB)
        $tail = [byte[]]::new(2MB)
        $stream.ReadExactly($head, 0, $head.Length)
        [void]$stream.Seek(([long]$Disk.Size - $tail.Length), 'Begin')
        $stream.ReadExactly($tail, 0, $tail.Length)
        if (-not [Agentspace.ScratchBytes]::Fresh($head, 16KB, $head.Length) -or
            -not [Agentspace.ScratchBytes]::Fresh($tail, 0, ($tail.Length - 16KB))) {
            Stop-Scratch 'The raw disk does not read as new. It was left alone.'
        }
    } finally {
        $stream.Dispose()
    }
}

function New-ScratchStripe($Disks, $Serials) {
    Assert-ScratchLetterFree
    $physical = @(Get-PhysicalDisk -ErrorAction Stop | Where-Object { Test-InstanceStorage $_ })
    if ($physical.Count -ne 2) { Stop-Scratch 'Windows does not show two physical instance storage disks.' }
    foreach ($disk in $Disks) {
        $same = @($physical | Where-Object {
            $_.SerialNumber -ceq $disk.SerialNumber -and [string]$_.DeviceId -ceq [string]$disk.Number
        })
        if ($same.Count -ne 1 -or $same[0].CanPool -ne $true -or $same[0].IsBoot -or $same[0].IsSystem) {
            Stop-Scratch 'The instance storage disks are not both available for the fast scratch pool.'
        }
        Assert-ScratchRaw (Get-ScratchDisk (New-ScratchTarget $disk $Serials $false))
    }
    $script:doing = 'Making the fast scratch pool'
    New-StoragePool -FriendlyName $spaceName -StorageSubSystemFriendlyName 'Windows Storage*' -PhysicalDisks $physical -ErrorAction Stop | Out-Null

    $script:doing = 'Making the fast scratch stripe'
    $pool = Get-ScratchPool
    Assert-ScratchPool $pool $Serials
    if (@(Get-VirtualDisk -StoragePool $pool -ErrorAction Stop).Count) {
        Stop-Scratch 'The new fast scratch pool already holds a virtual disk.'
    }
    Assert-ScratchLetterFree
    New-VirtualDisk -StoragePoolFriendlyName $spaceName -FriendlyName $spaceName -ResiliencySettingName Simple -ProvisioningType Fixed -NumberOfColumns 2 -UseMaximumSize -ErrorAction Stop | Out-Null
    return Get-ScratchStripe (Get-ScratchPool) $Serials
}

# Get-Partition by number raises an error when there is none. GPT reserves a
# partition of its own, which never counts as a data partition.
function Get-ScratchData($Number) {
    Get-Partition -ErrorAction Stop | Where-Object { $_.DiskNumber -eq $Number -and $_.Type -ne 'Reserved' }
}

function Get-ScratchVolume($Partition) {
    # Windows can take a moment to show the volume after New-Partition.
    for ($attempt = 0; $attempt -lt 10; $attempt++) {
        try {
            $volumes = @(Get-Volume -Partition $Partition -ErrorAction Stop)
            if ($volumes.Count -eq 1) { return $volumes[0] }
            if ($volumes.Count -gt 1) { break }
        } catch {
            if ($_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
        }
        Start-Sleep -Milliseconds 500
    }
    Stop-Scratch 'Windows does not show one volume for the scratch partition.'
}

function New-ScratchFileSystem($Target) {
    $script:doing = 'Checking the raw fast scratch disk'
    Assert-ScratchLetterFree
    $disk = Get-ScratchDisk $Target
    Assert-ScratchRaw $disk $Target.Stripe
    if ($disk.IsOffline) {
        Set-Disk -Number $disk.Number -IsOffline $false -ErrorAction Stop | Out-Null
        $disk = Get-ScratchDisk $Target
        Assert-ScratchRaw $disk $Target.Stripe
    }
    if ($disk.IsReadOnly) {
        Set-Disk -Number $disk.Number -IsReadOnly $false -ErrorAction Stop | Out-Null
        $disk = Get-ScratchDisk $Target
        Assert-ScratchRaw $disk $Target.Stripe
    }
    if ($disk.IsOffline -or $disk.IsReadOnly) { Stop-Scratch 'The fast scratch disk is offline or read only.' }
    $script:doing = 'Initializing the fast scratch disk'
    Initialize-Disk -Number $disk.Number -PartitionStyle GPT -ErrorAction Stop | Out-Null

    $script:doing = 'Making the fast scratch partition'
    Assert-ScratchLetterFree
    $disk = Get-ScratchDisk $Target
    if ($disk.PartitionStyle -ne 'GPT' -or @(Get-ScratchData $disk.Number).Count) {
        Stop-Scratch 'Windows did not show an empty GPT disk after initialization.'
    }
    $made = @(New-Partition -DiskNumber $disk.Number -UseMaximumSize -ErrorAction Stop)
    $script:doing = 'Checking the new fast scratch partition'
    Assert-ScratchLetterFree
    $disk = Get-ScratchDisk $Target
    $parts = @(Get-ScratchData $disk.Number)
    if ($made.Count -ne 1 -or $parts.Count -ne 1 -or $made[0].DiskNumber -ne $disk.Number -or
        $disk.PartitionStyle -ne 'GPT' -or $parts[0].PartitionNumber -ne $made[0].PartitionNumber -or
        $parts[0].Offset -ne $made[0].Offset -or $parts[0].Size -ne $made[0].Size -or
        $parts[0].Guid -ne $made[0].Guid -or -not $made[0].Guid -or $parts[0].Type -ne 'Basic' -or
        [string]$parts[0].DriveLetter -match '[A-Za-z]') {
        Stop-Scratch 'Windows did not show just the new fast scratch partition. Nothing was formatted.'
    }
    $volume = Get-ScratchVolume $parts[0]
    if ([string]$volume.FileSystem -notin @('', 'RAW') -or $volume.FileSystemLabel) {
        Stop-Scratch 'The new partition already has a file system or label. It was left alone.'
    }
    $script:doing = 'Formatting the new fast scratch partition'
    Format-Volume -Partition $parts[0] -FileSystem NTFS -NewFileSystemLabel $label -Confirm:$false -ErrorAction Stop | Out-Null
}

function Get-ScratchPartition($Target) {
    $disk = Get-ScratchDisk $Target
    $parts = @(Get-ScratchData $disk.Number)
    if ($disk.IsOffline -or $disk.IsReadOnly -or $disk.PartitionStyle -ne 'GPT' -or
        $parts.Count -ne 1 -or $parts[0].Type -ne 'Basic') {
        Stop-Scratch 'The instance storage disk does not have one accessible data partition. Its contents were left alone.'
    }
    $volume = Get-ScratchVolume $parts[0]
    if ($volume.FileSystem -ne 'NTFS' -or $volume.FileSystemLabel -cne $label) {
        Stop-Scratch 'The partition does not have the fast-scratch NTFS file system and label. It was left alone.'
    }
    if ($volume.HealthStatus -ne 'Healthy') {
        Stop-Scratch 'Windows does not report a healthy fast scratch volume. It was left alone.'
    }
    if ([string]$volume.DriveLetter -ne [string]$parts[0].DriveLetter) {
        Stop-Scratch 'Windows disagrees about the drive letter of the fast scratch volume.'
    }
    return $parts[0]
}

function Mount-Scratch($Target) {
    $script:doing = 'Reading the fast scratch volume'
    $part = Get-ScratchPartition $Target
    if ([string]$part.DriveLetter -ne 'S') {
        if ([string]$part.DriveLetter -match '[A-Za-z]') {
            Stop-Scratch 'The fast scratch partition already has a different drive letter. It was left alone.'
        }
        $script:doing = 'Assigning S: to the fast scratch volume'
        Assert-ScratchLetterFree
        Set-Partition -DiskNumber $part.DiskNumber -PartitionNumber $part.PartitionNumber -NewDriveLetter S -ErrorAction Stop | Out-Null
    }

    # The lease takes exit 0 for proof of readiness. Read the letter back by
    # partition and by volume, including drives without a partition of their own.
    $script:doing = 'Checking the fast scratch volume at S:'
    $part = Get-ScratchPartition $Target
    $holders = @(Get-Partition -ErrorAction Stop | Where-Object { [string]$_.DriveLetter -eq 'S' })
    $volumes = @(Get-Volume -ErrorAction Stop | Where-Object { [string]$_.DriveLetter -eq 'S' })
    $mounted = @(Get-Volume -FilePath 'S:\' -ErrorAction Stop)
    if ($mounted.Count -ne 1 -or -not $mounted[0].UniqueId -or $mounted[0].UniqueId -cne $volumes[0].UniqueId -or
        [string]$part.DriveLetter -ne 'S' -or $holders.Count -ne 1 -or $volumes.Count -ne 1 -or
        $holders[0].DiskNumber -ne $part.DiskNumber -or $holders[0].PartitionNumber -ne $part.PartitionNumber -or
        $volumes[0].FileSystem -ne 'NTFS' -or $volumes[0].FileSystemLabel -cne $label) {
        Stop-Scratch 'Windows does not show the fast scratch volume alone at S:.'
    }
}

function SetUp-Scratch {
    $script:doing = 'Finding the instance storage disks'
    $pool = Get-ScratchPool
    $physical = @(Get-PhysicalDisk -ErrorAction Stop | Where-Object { Test-InstanceStorage $_ })
    $serials = @($physical | ForEach-Object { $_.SerialNumber })
    if ($serials.Count -gt 2 -or ($serials.Count -eq 2 -and $serials[0] -ceq $serials[1])) {
        Stop-Scratch 'Expected one or two instance storage disks with distinct serial numbers.'
    }
    $stripe = $null -ne $pool
    $new = $false
    if ($stripe) {
        # A pre-existing pool, even one with our name, is never initialized or formatted.
        $disk = Get-ScratchStripe $pool $serials
    } else {
        $disks = @(Get-Disk -ErrorAction Stop | Where-Object { Test-InstanceStorage $_ })
        if ($disks.Count -eq 0 -and $physical.Count -eq 0) { Stop-Scratch 'No instance storage disk is present.' }
        if ($disks.Count -ne $physical.Count -or ($disks.Count -eq 2 -and
            ($disks[0].Number -eq $disks[1].Number -or $disks[0].SerialNumber -ceq $disks[1].SerialNumber))) {
            Stop-Scratch 'Windows does not show all the instance storage disks separately.'
        }
        foreach ($item in $disks) {
            Assert-ScratchDisk $item
            if ($item.SerialNumber -cnotin $serials) { Stop-Scratch 'The disk and physical disk serial numbers disagree.' }
        }
        if ($disks.Count -eq 2) {
            $disk = New-ScratchStripe $disks $serials
            $stripe = $true
        } else {
            $disk = $disks[0]
        }
        $new = $disk.PartitionStyle -eq 'RAW'
    }
    $target = New-ScratchTarget $disk $serials $stripe
    if ($new) { New-ScratchFileSystem $target }
    Mount-Scratch $target

    $script:doing = 'Writing the fast scratch boot mark'
    $mark = Join-Path $stateDir $label
    if (-not [IO.File]::Exists($mark)) {
        [IO.File]::Open($mark, 'CreateNew', 'Write').Dispose()
    }
}

$doing = 'Waiting for another fast scratch set-up'
try {
    # Fake edge bytes MUST NOT authorize a real write, even with the test variable set by mistake.
    if ($testDir) {
        $doing = 'Checking the storage test stand-ins'
        foreach ($operation in 'Get-Disk', 'Get-Partition', 'Get-Volume', 'Get-StoragePool', 'Get-PhysicalDisk',
            'Get-VirtualDisk', 'Get-PSDrive', 'Set-Disk', 'Initialize-Disk', 'New-Partition', 'Format-Volume', 'Set-Partition',
            'New-StoragePool', 'New-VirtualDisk') {
            $command = Get-Command -Name $operation -ErrorAction Stop
            if ($command.CommandType -ne 'Function' -or $command.ModuleName) {
                Stop-Scratch 'Every storage command needs a stand-in during a test.'
            }
        }
        $doing = 'Waiting for another fast scratch set-up'
    }
    # The boot task and a request over ssh can arrive on the same start.
    $name = 'Global\agentspace-fast-scratch'
    $waitMs = 120000
    if ($testDir) {
        $name += '-test-' + [IO.Path]::GetFileName($testDir)
        $waitMs = 1000
    }
    $turn = [Threading.Mutex]::new($false, $name)
    $held = $false
    try {
        try { $held = $turn.WaitOne($waitMs) } catch [Threading.AbandonedMutexException] { $held = $true }
        if (-not $held) { Stop-Scratch 'Another fast scratch set-up is still running.' }
        SetUp-Scratch
    } finally {
        if ($held) { $turn.ReleaseMutex() }
        $turn.Dispose()
    }
} catch {
    # Storage errors can include identifiers, and file errors can include paths.
    Stop-Scratch ("$doing failed (error {0})." -f $_.Exception.GetBaseException().HResult)
}
[Console]::Out.WriteLine('S: fast-scratch is ready.')
exit 0
