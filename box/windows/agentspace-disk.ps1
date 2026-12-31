# agentspace-disk.ps1: sets up, or lets go of, one disk a project added to its Windows host
# (docs/operator.md, disk; D206 E2 to E6). It is installed in C:\ProgramData\agentspace, and
# agentspace-operator disk runs it there over ssh as agent, under PowerShell 7. RFC 2119 keywords; the
# capitals are load-bearing.
#
#   agentspace-disk.ps1 -SetUp -Volume <volume ID> -Letter <D to G> -GiB <n>
#   agentspace-disk.ps1 -Restore -Volume <volume ID> -Letter <D to G> -GiB <n>
#   agentspace-disk.ps1 -Release -Volume <volume ID>
#
# - The disk is found by its serial number alone, which is the volume's ID without its hyphen, and MUST
#   NOT be found by its number, size or place. So the GPU sizes' own local disks are never touched (E6).
# - A disk Windows started from MUST NOT be touched.
# - SetUp brings the disk online, makes its partition and file system when the disk is new, grows them to
#   the disk's size, and gives the partition its letter last, so no window ever offers to format it. On a
#   disk already set up it changes nothing.
# - Restore MUST NOT initialize, partition or format the volume, even with a marker. Only the restored
#   disk can get a new GUID if Windows kept it offline because of a collision (D261 G9).
# - In SetUp content decides whether a disk is formatted, every time. A disk is new when it has no partition table
#   and its first 32 MiB and last 2 MiB read as an encrypted EBS volume does until it is written: zero in
#   the disk's first and last 4 KiB, and noise in the rest. All zero is not new: a wiped disk reads so.
# - A format needs the marker, C:\ProgramData\agentspace\disks\<volume ID>.new, which this script writes
#   only once it has read the disk as new. It needs the hash in it too, which is of the partition's first
#   and last MiB as they read right after this script made the partition, and those MUST still read to that
#   hash. A marker with no hash MUST refuse a partition that is already there. A run that did not itself
#   read the disk as new MUST also find the rest of those 32 MiB and 2 MiB, as far as the partition has
#   them, to be noise. A read that fails MUST refuse, and a partition that has a file system MUST NOT be
#   formatted, marker or not.
# - Release takes the disk offline, so that the volume can be detached. It MUST NOT delete data.
# - It MUST NOT exit 0 unless the partition is read back with its letter, since that exit is what makes the
#   disk ready for a lease.
# - It prints one line: on stdout when it is done, and on stderr when it is not. The line names a volume by
#   its ID and a disk by its number. Exit 0 is done, 1 is not done and 2 is a usage error.
#
# AGENTSPACE_DISK_TEST_DIR is the only test-only variable; it is for box/windows/tests alone (D63). Set,
# the raw bytes of disk <n> are read from the file <folder>\raw\<n>, and the markers are in
# <folder>\disks. The tests stand functions in for the Storage cmdlets, which are called by their plain
# names for that reason. No task, script or file the install puts on a host sets the variable.

param(
    [switch]$SetUp,
    [switch]$Restore,
    [switch]$Release,
    [string]$Volume,
    [string]$Letter,
    [string]$GiB
)

$ErrorActionPreference = 'Stop'
# The Storage cmdlets run in their own module's scope, which sees the global preferences alone.
$global:ProgressPreference = 'SilentlyContinue'
$global:WarningPreference = 'SilentlyContinue'

# How often, and how many times, a disk or its size is looked for: 60 seconds in all.
$pauseSeconds = 2
$pauses = 30
$oneMiB = 1048576
# An unwritten encrypted volume still reads as zero in this much of its start and of its end.
$edgeBytes = 4096
# How much of a disk's start and of its end is read before anything is written to it. The partition's own
# first and last MiB are meant to be inside them.
$headBytes = 32 * $oneMiB
$tailBytes = 2 * $oneMiB

# Ends the script with one line on stderr.
function Stop-AgentspaceDisk([string]$Text, [int]$Code = 1) {
    [Console]::Error.WriteLine(($Text -replace '\s+', ' ').Trim())
    exit $Code
}

function Format-AgentspaceGiB($Bytes) {
    return [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:0.0}', ([double]$Bytes / 1GB))
}

# The disks whose serial number is the volume's: '<volume ID with no hyphen>_00000001.' in Windows.
function Get-AgentspaceDiskMatches {
    return @(Get-Disk -ErrorAction Stop | Where-Object {
            (([string]$_.SerialNumber) -split '_', 2)[0].Trim() -ieq $serial
        })
}

# The volume's one disk, waited for up to 60 seconds; $null when it never shows.
function Find-AgentspaceDisk {
    for ($try = 0; ; $try++) {
        $matching = @(Get-AgentspaceDiskMatches)
        if ($matching.Count -gt 1) {
            Stop-AgentspaceDisk ('Volume ' + $Volume + ' is not one disk of this host but ' + $matching.Count + ', so nothing was changed.')
        }
        if ($matching.Count -eq 1) {
            if ($matching[0].IsBoot -or $matching[0].IsSystem) {
                Stop-AgentspaceDisk ('Disk ' + $matching[0].Number + ' (' + $Volume + ') is the one Windows started from, so nothing was changed.')
            }
            return $matching[0]
        }
        if ($try -ge $pauses) { return $null }
        Update-HostStorageCache -ErrorAction Stop | Out-Null
        Start-Sleep -Seconds $pauseSeconds
    }
}

# The disk's partitions, but for the reserved one Windows makes on a GPT disk. Every partition of the host
# is listed and the disk's are picked out, since a listing of one disk with none is an error in Windows.
function Get-AgentspacePartitions($Number) {
    return @(Get-Partition -ErrorAction Stop | Where-Object {
            $_.DiskNumber -eq $Number -and [string]$_.Type -ne 'Reserved' -and
            [string]$_.GptType -ne '{e3c9e316-0b5c-4db8-817d-f92df00215ae}'
        })
}

function Test-AgentspaceLetter($Item) {
    return ([string]$Item.DriveLetter -ieq $Letter)
}

# The partition's volume, waited for up to 60 seconds, since one just made or just brought online can take
# a moment to show. Ends the script when it never does, so a volume that cannot be read is never taken for
# one with no file system.
function Get-AgentspaceVolume($Partition) {
    for ($try = 0; ; $try++) {
        $found = @()
        try {
            $found = @(Get-Volume -Partition $Partition -ErrorAction Stop)
        } catch {
            if ($_.CategoryInfo.Category -ne [System.Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
        }
        if ($found.Count -eq 1 -and $null -ne $found[0]) { return $found[0] }
        if ($try -ge $pauses) {
            Stop-AgentspaceDisk ('Disk ' + $Partition.DiskNumber + ' (' + $Volume + ') has a partition whose volume Windows does not show, so nothing on it was changed.')
        }
        Update-HostStorageCache -ErrorAction Stop | Out-Null
        Start-Sleep -Seconds $pauseSeconds
    }
}

# One span of the disk's own bytes. It throws when the span cannot be read whole. The stream has no buffer
# of its own, since a raw disk is read in whole sectors.
function Read-AgentspaceSpan($Number, [long]$Offset, [int]$Length) {
    if ([string]::IsNullOrEmpty($testDir)) {
        $rawPath = '\\.\PhysicalDrive' + $Number
    } else {
        $rawPath = Join-Path (Join-Path $testDir 'raw') ([string]$Number)
    }
    $bytes = [byte[]]::new($Length)
    $stream = [IO.FileStream]::new($rawPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite, 0)
    try {
        [void]$stream.Seek($Offset, [IO.SeekOrigin]::Begin)
        $have = 0
        while ($have -lt $Length) {
            $read = $stream.Read($bytes, $have, $Length - $have)
            if ($read -le 0) { throw ('Disk ' + $Number + ' ended before all of it was read.') }
            $have += $read
        }
    } finally {
        $stream.Dispose()
    }
    return , $bytes
}

# A partition's first and last MiB.
function Read-AgentspaceEnds($Partition) {
    $offset = [long]$Partition.Offset
    $size = [long]$Partition.Size
    if ($size -lt $oneMiB) { throw ('Disk ' + $Partition.DiskNumber + ' shows a partition of ' + $size + ' bytes, too small to read.') }
    return @{
        First = Read-AgentspaceSpan $Partition.DiskNumber $offset $oneMiB
        Last  = Read-AgentspaceSpan $Partition.DiskNumber ($offset + $size - $oneMiB) $oneMiB
    }
}

# The first of the 4 KiB blocks from $From up to $To that is not noise, or -1 when all of them are. A block
# is not noise when one value is there more than 64 times, where chance gives 16, or when 64 bytes in a row
# are all under 0x80, as English text and zeros are. Each block is judged by itself, so that a small write
# is not lost among the rest. Chance alone fails less than one disk in 10^11.
function Find-AgentspaceWritten([byte[]]$Bytes, [int]$From, [int]$To) {
    $counts = [int[]]::new(256)
    $run = 0
    for ($block = $From; $block -lt $To; $block += 4096) {
        [Array]::Clear($counts, 0, 256)
        $end = $block + 4096
        for ($i = $block; $i -lt $end; $i++) {
            $value = $Bytes[$i]
            if (++$counts[$value] -gt 64) { return $block }
            if ($value -lt 128) { if (++$run -ge 64) { return $block } } else { $run = 0 }
        }
    }
    return -1
}

function Test-AgentspaceZero([byte[]]$Bytes, [int]$From, [int]$To) {
    for ($i = $From; $i -lt $To; $i++) { if ($Bytes[$i] -ne 0) { return $false } }
    return $true
}

# What a disk with no partition table shows that a new one does not, in words, or an empty string when it is
# new. It throws when the disk cannot be read.
function Get-AgentspaceNotNew($Number, [long]$Size) {
    $head = Read-AgentspaceSpan $Number 0 $headBytes
    $tail = Read-AgentspaceSpan $Number ($Size - $tailBytes) $tailBytes
    if ((Test-AgentspaceZero $head 0 $headBytes) -and (Test-AgentspaceZero $tail 0 $tailBytes)) {
        return 'its first 32 MiB and last 2 MiB are all zero, where a new volume has noise'
    }
    if (-not (Test-AgentspaceZero $head 0 $edgeBytes)) { return 'its first 4 KiB are not all zero' }
    if (-not (Test-AgentspaceZero $tail ($tailBytes - $edgeBytes) $tailBytes)) { return 'its last 4 KiB are not all zero' }
    $written = Find-AgentspaceWritten $head $edgeBytes $headBytes
    if ($written -ge 0) { return 'the 4 KiB at byte ' + $written + ' are not noise' }
    $written = Find-AgentspaceWritten $tail 0 ($tailBytes - $edgeBytes)
    if ($written -ge 0) { return 'the 4 KiB at byte ' + ($Size - $tailBytes + $written) + ' are not noise' }
    return ''
}

# The first 4 KiB block that is not noise in what a partition with no file system has of the disk's first
# 32 MiB and last 2 MiB, or -1 when there is none. Its own first and last MiB are left out: its hash holds
# them, and Windows may write there itself when it makes a partition.
function Find-AgentspaceWrittenSince($Partition, [long]$DiskSize) {
    $start = [long]$Partition.Offset
    $end = $start + [long]$Partition.Size
    $from = [long][Math]::Ceiling(($start + $oneMiB) / 4096) * 4096
    $to = [long][Math]::Floor(($end - $oneMiB) / 4096) * 4096
    $tailFrom = $DiskSize - $tailBytes
    foreach ($span in @(@($from, [Math]::Min($to, [long]$headBytes)), @([Math]::Max($from, $tailFrom), $to))) {
        $length = $span[1] - $span[0]
        if ($length -le 0) { continue }
        $written = Find-AgentspaceWritten (Read-AgentspaceSpan $Partition.DiskNumber $span[0] $length) 0 $length
        if ($written -ge 0) { return $span[0] + $written }
    }
    return [long]-1
}

# The SHA-256 of a partition's first MiB and then its last, in lowercase hex.
function Get-AgentspaceEndsHash($Ends) {
    $hash = [Security.Cryptography.IncrementalHash]::CreateHash([Security.Cryptography.HashAlgorithmName]::SHA256)
    try {
        $hash.AppendData([byte[]]$Ends.First)
        $hash.AppendData([byte[]]$Ends.Last)
        return [Convert]::ToHexString($hash.GetHashAndReset()).ToLowerInvariant()
    } finally {
        $hash.Dispose()
    }
}

# The marker, whole or not at all: written beside its place, then renamed over it. $Hash is empty until the
# partition is made.
function Write-AgentspaceMarker([string]$Hash) {
    [void][IO.Directory]::CreateDirectory($markerDir)
    [IO.File]::WriteAllText($markerNew, "Read as new; agentspace-disk.ps1 may format it.`nsha256=" + $Hash + "`n")
    [IO.File]::Move($markerNew, $marker, $true)
}

# The hash the marker holds, or an empty string when it holds none.
function Read-AgentspaceMarkerHash {
    if ([IO.File]::ReadAllText($marker) -cmatch '(?m)^sha256=([0-9a-f]{64})\r?$') { return $Matches[1] }
    return ''
}

function Remove-AgentspaceMarker {
    foreach ($path in @($markerNew, $marker)) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
}

$usage = 'Usage: agentspace-disk.ps1 (-SetUp | -Restore) -Volume <volume ID> -Letter <D to G> -GiB <n>, or agentspace-disk.ps1 -Release -Volume <volume ID>'
if ($args.Count -gt 0 -or ([int]$SetUp.IsPresent + [int]$Restore.IsPresent + [int]$Release.IsPresent) -ne 1 -or $Volume -cnotmatch '^vol-[0-9a-f]+\z') { Stop-AgentspaceDisk $usage 2 }
if (($SetUp -or $Restore) -and ($Letter -notmatch '^[D-G]\z' -or $GiB -notmatch '^[1-9][0-9]{0,5}\z')) { Stop-AgentspaceDisk $usage 2 }
if ($Release -and ($PSBoundParameters.ContainsKey('Letter') -or $PSBoundParameters.ContainsKey('GiB'))) { Stop-AgentspaceDisk $usage 2 }

$Letter = $Letter.ToUpperInvariant()
$serial = $Volume.Replace('-', '')
$testDir = [Environment]::GetEnvironmentVariable('AGENTSPACE_DISK_TEST_DIR')
if ([string]::IsNullOrEmpty($testDir)) {
    $markerDir = 'C:\ProgramData\agentspace\disks'
} else {
    $markerDir = Join-Path $testDir 'disks'
}
$marker = Join-Path $markerDir ($Volume + '.new')
$markerNew = $marker + '.tmp'

$doing = 'Finding volume ' + $Volume
try {
    $disk = Find-AgentspaceDisk

    if ($Release) {
        if ($null -eq $disk) {
            [Console]::Out.WriteLine('Volume ' + $Volume + ' is no disk of this host, so there is nothing to let go of.')
            exit 0
        }
        $doing = 'Taking disk ' + $disk.Number + ' offline'
        if (-not $disk.IsOffline) { Set-Disk -Number $disk.Number -IsOffline $true -ErrorAction Stop | Out-Null }
        $doing = 'Removing the marker of ' + $Volume
        Remove-AgentspaceMarker
        [Console]::Out.WriteLine('Disk ' + $disk.Number + ' (' + $Volume + ') is offline.')
        exit 0
    }

    if ($null -eq $disk) {
        Stop-AgentspaceDisk ('Volume ' + $Volume + ' did not show as a disk of this host within 60 seconds.')
    }
    $number = $disk.Number
    $named = 'Disk ' + $number + ' (' + $Volume + ')'
    $wayOn = ' If nothing on it is wanted, agentspace-operator disk -Remove deletes it and all it holds, and disk -Add then makes a new one.'

    # 1. The letter MUST be free, or this disk's own, before anything is changed.
    $doing = 'Reading who holds ' + $Letter + ':'
    $holders = @(Get-Partition -ErrorAction Stop | Where-Object { Test-AgentspaceLetter $_ })
    foreach ($holder in $holders) {
        if ($holder.DiskNumber -ne $number) {
            Stop-AgentspaceDisk ('Disk ' + $holder.DiskNumber + ' holds ' + $Letter + ': on this host, so disk ' + $number + ' (' + $Volume + ') was not set up and nothing was changed.')
        }
    }
    if ($holders.Count -eq 0 -and @(Get-Volume -ErrorAction Stop | Where-Object { Test-AgentspaceLetter $_ }).Count -gt 0) {
        Stop-AgentspaceDisk ('A drive that is on no disk of this host holds ' + $Letter + ':, so disk ' + $number + ' (' + $Volume + ') was not set up and nothing was changed.')
    }

    # With the source on this host, Windows reports Collision and brings the copy online
    # with fresh GPT disk and partition identifiers. The EBS serial stays the same.
    # 2. Online, and not read only.
    $doing = 'Bringing disk ' + $number + ' online'
    if ($disk.IsOffline) { Set-Disk -Number $number -IsOffline $false -ErrorAction Stop | Out-Null }
    if ($disk.IsReadOnly) { Set-Disk -Number $number -IsReadOnly $false -ErrorAction Stop | Out-Null }
    $disk = Find-AgentspaceDisk
    if ($null -eq $disk -or $disk.Number -ne $number) { Stop-AgentspaceDisk ($named + ' went away while it was brought online.') }

    if ($Restore) {
        $duplicate = $disk.Guid -and @(Get-Disk -ErrorAction Stop | Where-Object {
                $_.Number -ne $number -and $_.Guid -eq $disk.Guid
            }).Count -gt 0
        if ($disk.IsOffline -or $duplicate) {
            Stop-AgentspaceDisk 'Windows did not bring the copy online with its own disk identifier.'
        }
    }

    # 3. The size the volume has, once Windows shows it, before anything is read: a new disk's end MUST be
    # its true end.
    $doing = 'Reading the size of disk ' + $number
    $wanted = [long]$GiB * 1GB
    for ($try = 0; $wanted -gt [long]$disk.Size; $try++) {
        if ($try -ge $pauses) {
            if ([string]$disk.PartitionStyle -eq 'RAW') {
                Stop-AgentspaceDisk ($named + ' still shows ' + (Format-AgentspaceGiB $disk.Size) + ' GiB, not ' + $GiB + ' GiB, after 60 seconds, so it was not set up and nothing on it was changed.')
            }
            Stop-AgentspaceDisk ($named + ' still shows ' + (Format-AgentspaceGiB $disk.Size) + ' GiB, not ' + $GiB + ' GiB, after 60 seconds; its file system was not grown.')
        }
        Update-HostStorageCache -ErrorAction Stop | Out-Null
        Start-Sleep -Seconds $pauseSeconds
        $disk = Find-AgentspaceDisk
        if ($null -eq $disk -or $disk.Number -ne $number) { Stop-AgentspaceDisk ($named + ' went away while its size was read.') }
    }

    # 4. A disk with no partition table: its own bytes say whether it is new, marker or not.
    if ($Restore -and [string]$disk.PartitionStyle -ne 'GPT') {
        Stop-AgentspaceDisk 'The copy has no GPT partition table. A disk made from a copy cannot be initialized.'
    }
    $readNow = $false
    if ([string]$disk.PartitionStyle -eq 'RAW') {
        $notNew = ''
        try {
            $notNew = Get-AgentspaceNotNew $number ([long]$disk.Size)
        } catch {
            Stop-AgentspaceDisk ($named + ' was not set up, and nothing on it was changed. It could not be read: ' + $_.Exception.Message)
        }
        if ($notNew -cne '') {
            Stop-AgentspaceDisk ($named + ' was not set up: it holds something or was wiped, since ' + $notNew + '. Nothing on it was changed.' + $wayOn)
        }
        $readNow = $true
        $doing = 'Writing the marker of ' + $Volume
        Write-AgentspaceMarker ''
        $doing = 'Initializing disk ' + $number
        Initialize-Disk -Number $number -PartitionStyle GPT -ErrorAction Stop | Out-Null
    }
    $marked = Test-Path -LiteralPath $marker -PathType Leaf

    # 5. One partition, made here only on a disk this script read as new. Its ends are hashed at once, and
    # only here: a partition found with no hash may have been written to since. When it was an earlier run
    # that read the disk as new, the disk may have been too, so the partition's own ends are looked at first.
    # When it was this run, they MUST lie inside what it read.
    $doing = 'Reading the partitions of disk ' + $number
    $partitions = @(Get-AgentspacePartitions $number)
    if ($partitions.Count -eq 0) {
        if ($Restore) { Stop-AgentspaceDisk 'The copy has no data partition. No partition was made.' }
        if (-not $marked) {
            Stop-AgentspaceDisk ($named + ' was not set up: it has no partition and this host has no marker for it, and nothing on it was changed.' + $wayOn)
        }
        # An earlier partition's hash MUST NOT stand for the one made next.
        $doing = 'Writing the marker of ' + $Volume
        Write-AgentspaceMarker ''
        $doing = 'Making the partition of disk ' + $number
        New-Partition -DiskNumber $number -UseMaximumSize -ErrorAction Stop | Out-Null
        $partitions = @(Get-AgentspacePartitions $number)
        if ($partitions.Count -eq 1) {
            $doing = 'Reading the new partition of disk ' + $number
            $ends = Read-AgentspaceEnds $partitions[0]
            $start = [long]$partitions[0].Offset
            $end = $start + [long]$partitions[0].Size
            if ($readNow -and ($start + $oneMiB -gt $headBytes -or $end - $oneMiB -lt [long]$disk.Size - $tailBytes -or $end -gt [long]$disk.Size)) {
                Stop-AgentspaceDisk ($named + ' was not set up: Windows made its partition from byte ' + $start + ' to ' + $end + ', outside what was read, so it was not formatted.' + $wayOn)
            }
            if (-not $readNow -and ((Find-AgentspaceWritten $ends.First 0 $oneMiB) -ge 0 -or (Find-AgentspaceWritten $ends.Last 0 $oneMiB) -ge 0)) {
                Stop-AgentspaceDisk ($named + ' was not set up: its new partition holds something that was there before, which was not changed.' + $wayOn)
            }
            Write-AgentspaceMarker (Get-AgentspaceEndsHash $ends)
        }
    }
    if ($partitions.Count -ne 1) {
        Stop-AgentspaceDisk ($named + ' was not set up: it has ' + $partitions.Count + ' partitions, not one, and nothing on them was changed.' + $wayOn)
    }
    $partition = $partitions[0]

    # 6. A file system. One that is there is never formatted, marker or not.
    $doing = 'Reading the file system of disk ' + $number
    $fileSystem = [string](Get-AgentspaceVolume $partition).FileSystem
    if ($Restore -and $fileSystem -ne 'NTFS') {
        Stop-AgentspaceDisk 'The copy has no NTFS file system. A disk made from a copy cannot be formatted.'
    }
    if ([string]::IsNullOrWhiteSpace($fileSystem) -or $fileSystem -eq 'RAW') {
        if (-not $marked) {
            Stop-AgentspaceDisk ($named + ' was not set up: its partition has no file system Windows can read and this host has no marker for it, and nothing on it was changed.' + $wayOn)
        }
        $madeHash = Read-AgentspaceMarkerHash
        if ($madeHash -ceq '') {
            Stop-AgentspaceDisk ($named + ' was not set up: its partition has no file system and the marker has no hash for it, since an earlier run was stopped there or refused the partition, and nothing on it was changed.' + $wayOn)
        }
        $nowHash = ''
        try {
            $nowHash = Get-AgentspaceEndsHash (Read-AgentspaceEnds $partition)
        } catch {
            Stop-AgentspaceDisk ($named + ' was not set up, and nothing on it was changed. It could not be read: ' + $_.Exception.Message)
        }
        if ($nowHash -cne $madeHash) {
            Stop-AgentspaceDisk ($named + ' was not set up: its partition has no file system and no longer reads as it did when it was made, as after a write or a format that was stopped, and nothing on it was changed.' + $wayOn)
        }
        # A run that did not read the disk as new looks as far as that one did. The hash holds the
        # partition's first and last MiB, so this is the rest of the first 32 MiB and of the last 2 MiB.
        if (-not $readNow) {
            $written = [long]-1
            try {
                $written = Find-AgentspaceWrittenSince $partition ([long]$disk.Size)
            } catch {
                Stop-AgentspaceDisk ($named + ' was not set up, and nothing on it was changed. It could not be read: ' + $_.Exception.Message)
            }
            if ($written -ge 0) {
                Stop-AgentspaceDisk ($named + ' was not set up: its partition has no file system and holds something, since the 4 KiB at byte ' + $written + ' are not noise. Nothing on it was changed.' + $wayOn)
            }
        }
        $doing = 'Formatting disk ' + $number
        Format-Volume -Partition $partition -FileSystem NTFS -Confirm:$false -ErrorAction Stop | Out-Null
    }

    # 7. The partition to its largest size. One within 1 MiB of it counts as already there, since Windows
    # refuses a resize smaller than its own alignment.
    $doing = 'Growing the partition of disk ' + $number
    $partition = @(Get-AgentspacePartitions $number)[0]
    $largest = (Get-PartitionSupportedSize -DiskNumber $number -PartitionNumber $partition.PartitionNumber -ErrorAction Stop).SizeMax
    if ($largest -gt $partition.Size + 1MB) {
        Resize-Partition -DiskNumber $number -PartitionNumber $partition.PartitionNumber -Size $largest -ErrorAction Stop | Out-Null
    }

    # 8. The letter, last.
    $doing = 'Giving disk ' + $number + ' its letter'
    if (-not (Test-AgentspaceLetter $partition)) {
        Set-Partition -DiskNumber $number -PartitionNumber $partition.PartitionNumber -NewDriveLetter $Letter -ErrorAction Stop | Out-Null
    }

    # 9. The marker has done its work.
    $doing = 'Removing the marker of ' + $Volume
    Remove-AgentspaceMarker
    # Exit 0 is what makes the disk ready for a lease, so the letter is read back and not taken on trust.
    $doing = 'Reading the ' + $Letter + ': volume'
    $partition = @(Get-AgentspacePartitions $number)[0]
    if (-not (Test-AgentspaceLetter $partition)) {
        Stop-AgentspaceDisk ($named + ' was given ' + $Letter + ':, but Windows does not show it there, so it is not set up. What is on it was not changed; running the same command again tries again.')
    }
    $done = Get-AgentspaceVolume $partition
    [Console]::Out.WriteLine($Letter + ': ' + (Format-AgentspaceGiB $done.Size) + ' GiB, ' + (Format-AgentspaceGiB $done.SizeRemaining) + ' GiB free')
    exit 0
} catch {
    Stop-AgentspaceDisk ($doing + ' failed: ' + $_.Exception.Message)
}
