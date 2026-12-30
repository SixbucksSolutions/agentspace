# agentspace-boot.ps1: the boot task of a Windows host (D57, D96), run as SYSTEM at every boot by
# the scheduled task \agentspace\agentspace-boot, under PowerShell 7 (docs/operator.md, Windows
# hosts, The boot task). It:
#   1. Removes this boot's state files left by the last boot: lease-horizon, last-active, busy,
#      patched and patch-failed, each one missing being no error, and logs the removal.
#      last-patch-reboot is kept across boots.
#   2. Asks whether C: can grow, of Windows' old disk classes, which answer in 0.2 seconds where the
#      storage module takes 15 to 54 at a boot (#0649). When it cannot, the module is not loaded. When it can,
#      or the answer cannot be read, it grows the C: partition, and its filesystem with it, to the largest
#      size it supports, before step 3, so that an update has that room. A partition with nothing to grow is no
#      error, and a failure is logged and does not stop step 3.
#   3. On a host marked fast-scratch, starts scratch setup with a four-minute limit.
#      Starts the patch task without waiting for scratch, even on failure.
#   4. Stamps the proof of life (D153 F11, F12; D156 T9): makes C:\ProgramData\agentspace\alive when it
#      is missing and sets its last write time to now, so a host just started is never stopped for want
#      of proof. A failure is logged and does not stop anything, and the task logs the scratch result if any and exits 0.
# Its lines go to C:\ProgramData\agentspace\boot.log, with the time in UTC.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams; pin P17): AGENTSPACE_IDLE_STATE
# and AGENTSPACE_PATCH_STATE, set together or not at all. Set, lease-horizon, last-active and busy
# are removed from the first, patched and patch-failed from the second, where boot.log is written;
# step 2 asks the file disk-facts.json there, one that is missing being an answer that cannot be read;
# in place of growing C: and starting the patch task, it writes partition-grown and patch-started
# in the second, and it touches nothing outside the two folders. In place of the proof file it stamps
# alive in the second folder too. No task, script or file the install puts on a host sets either.

$ErrorActionPreference = 'Stop'
$scriptName = 'agentspace-boot'
$seamNames = @('AGENTSPACE_IDLE_STATE', 'AGENTSPACE_PATCH_STATE')

function Write-AgentspaceError([string]$Text) {
    [Console]::Error.WriteLine($Text)
}

function Get-AgentspaceUnixNow {
    return [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
}

# Appends one line to a log with the time in UTC; a log past 1 MiB is renamed over <name>.1 first.
function Write-AgentspaceLog([string]$LogPath, [string]$Text) {
    if ([string]::IsNullOrEmpty($LogPath)) { return }
    try {
        if ([IO.File]::Exists($LogPath) -and [IO.FileInfo]::new($LogPath).Length -gt 1048576) { Move-Item -LiteralPath $LogPath -Destination ($LogPath + '.1') -Force }
        $stamp = [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
        [IO.File]::AppendAllText($LogPath, ($stamp + ' ' + $Text + "`n"))
    } catch {
    }
}

$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
if ($seamSet.Count -gt 0 -and $seamSet.Count -lt $seamNames.Count) {
    Write-AgentspaceError ($scriptName + ': ' + ($seamNames -join ', ') + ' are set together or not at all; nothing was done')
    exit 1
}
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The account guard (pin P13): without its seam it acts on the machine it runs on, so it runs only
# as SYSTEM (S-1-5-18), as its task runs it, and a run as anyone else, a test that left its seam
# unset among them, changes nothing. It MUST stay the first statement after the seam's detection,
# with nothing before it that writes, makes, starts or logs anything.
if (-not $underSeam -and [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne 'S-1-5-18') {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as SYSTEM; nothing was done')
    exit 1
}

if ($underSeam) {
    $idleDir = $env:AGENTSPACE_IDLE_STATE
    $patchDir = $env:AGENTSPACE_PATCH_STATE
} else {
    $idleDir = 'C:\ProgramData\agentspace'
    $patchDir = 'C:\ProgramData\agentspace'
}
if (-not (Test-Path -LiteralPath $patchDir -PathType Container)) {
    New-Item -ItemType Directory -Path $patchDir -Force | Out-Null
}
$logPath = Join-Path $patchDir 'boot.log'

function Write-AgentspaceMarker([string]$Name) {
    [IO.File]::WriteAllText((Join-Path $patchDir $Name), ([string](Get-AgentspaceUnixNow) + "`n"))
}

Write-AgentspaceLog $logPath 'Boot task started'

# 1. This boot's state files, left by the last boot.
$stateFiles = @(
    (Join-Path $idleDir 'lease-horizon'),
    (Join-Path $idleDir 'last-active'),
    (Join-Path $idleDir 'busy'),
    (Join-Path $patchDir 'patched'),
    (Join-Path $patchDir 'patch-failed')
)
$removed = @()
foreach ($stateFile in $stateFiles) {
    try {
        if (Test-Path -LiteralPath $stateFile -PathType Leaf) {
            Remove-Item -LiteralPath $stateFile -Force
            $removed += (Split-Path -Leaf $stateFile)
        }
    } catch {
        Write-AgentspaceLog $logPath ('Could not remove ' + $stateFile + ': ' + $_.Exception.Message)
    }
}
if ($removed.Count -gt 0) {
    Write-AgentspaceLog $logPath ('Removed the last boot''s state files: ' + ($removed -join ', '))
} else {
    Write-AgentspaceLog $logPath 'No state files from the last boot to remove'
}

# 2. Grow C: to the largest size its disk supports for it, when there is something to grow.

# What the machine says of C: and its disks, in bytes: the filesystem's size, the partitions that Windows says hold C:
# (its disk's number and its own), every partition and every disk.
function Read-AgentspaceDiskFacts {
    $holds = @(Get-CimInstance -Query "ASSOCIATORS OF {Win32_LogicalDisk.DeviceID='C:'} WHERE AssocClass=Win32_LogicalDiskToPartition" -ErrorAction Stop)
    return @{
        volume = [IO.DriveInfo]::new('C').TotalSize
        holds = @($holds | ForEach-Object { @{ disk = $_.DiskIndex; partition = $_.Index } })
        partitions = @(Get-CimInstance -ClassName Win32_DiskPartition -ErrorAction Stop | ForEach-Object { @{ disk = $_.DiskIndex; partition = $_.Index; start = $_.StartingOffset; size = $_.Size } })
        disks = @(Get-CimInstance -ClassName Win32_DiskDrive -ErrorAction Stop | ForEach-Object { @{ disk = $_.Index; size = $_.Size } })
    }
}

# Whether the facts show that C: has nothing to grow. Anything that is not plain is $false, and the storage module
# decides, as it did at every boot before: C: on no partition or on several, a partition or a disk that is not listed
# once, and a partition whose size is not the filesystem's, which is another one or one not filled yet. A gap under
# 64 MiB is no room to grow: a volume is grown by whole GiB, and a disk's size here is rounded down by a few MiB.
function Test-AgentspaceNothingToGrow($Facts) {
    $slack = [decimal]67108864
    if (@($Facts.holds).Count -ne 1) { return $false }
    $hold = @($Facts.holds)[0]
    $own = @($Facts.partitions | Where-Object { $_.disk -eq $hold.disk -and $_.partition -eq $hold.partition })
    $disk = @($Facts.disks | Where-Object { $_.disk -eq $hold.disk })
    if ($own.Count -ne 1 -or $disk.Count -ne 1) { return $false }
    if (-not ($own[0].size -gt 0 -and $disk[0].size -gt 0 -and $Facts.volume -gt 0)) { return $false }
    $unfilled = [decimal]$own[0].size - [decimal]$Facts.volume
    if ($unfilled -lt 0 -or $unfilled -ge $slack) { return $false }
    $end = [decimal]$own[0].start + [decimal]$own[0].size
    $next = [decimal]$disk[0].size
    foreach ($other in @($Facts.partitions | Where-Object { $_.disk -eq $hold.disk -and [decimal]$_.start -gt [decimal]$own[0].start })) {
        if ([decimal]$other.start -lt $next) { $next = [decimal]$other.start }
    }
    return (($next - $end) -lt $slack)
}

$nothingToGrow = $false
try {
    if ($underSeam) { $diskFacts = [IO.File]::ReadAllText((Join-Path $patchDir 'disk-facts.json')) | ConvertFrom-Json -ErrorAction Stop } else { $diskFacts = Read-AgentspaceDiskFacts }
    $nothingToGrow = [bool](Test-AgentspaceNothingToGrow $diskFacts)
} catch {
    Write-AgentspaceLog $logPath ('Could not ask cheaply whether C: can grow: ' + ($_.Exception.Message -replace '\s+', ' '))
}
if ($nothingToGrow) {
    Write-AgentspaceLog $logPath 'C: already fills its volume'
} elseif ($underSeam) {
    Write-AgentspaceMarker 'partition-grown'
    Write-AgentspaceLog $logPath 'Grew C:, as the seam has it'
} else {
    try {
        try { Update-HostStorageCache -ErrorAction Stop } catch { }
        $partition = Get-Partition -DriveLetter C -ErrorAction Stop
        $supported = Get-PartitionSupportedSize -DriveLetter C -ErrorAction Stop
        if ($supported.SizeMax -gt $partition.Size) {
            Resize-Partition -DriveLetter C -Size $supported.SizeMax -ErrorAction Stop
            Write-AgentspaceLog $logPath ('Grew C: from ' + $partition.Size + ' to ' + $supported.SizeMax + ' bytes')
        } else {
            Write-AgentspaceLog $logPath 'C: already fills its volume'
        }
    } catch {
        Write-AgentspaceLog $logPath ('Could not grow C:: ' + $_.Exception.Message)
    }
}

# The ssh proxy waits for the patch task. Start scratch first and wait only after
# starting the patch task and stamping the proof of life. The seam runs a stand-in.
function Start-AgentspaceScratch {
    $setup = Join-Path $patchDir 'agentspace-scratch.ps1'
    $limitMs = 240000
    if ($underSeam) {
        $setup = Join-Path $patchDir 'scratch-stand-in.ps1'
        $limitMs = 10000
    }
    $start = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
    foreach ($arg in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $setup, '-SetUp')) {
        $start.ArgumentList.Add($arg)
    }
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $child = [Diagnostics.Process]::Start($start)
    return @{
        Process = $child
        Output = $child.StandardOutput.ReadToEndAsync()
        Error = $child.StandardError.ReadToEndAsync()
        Limit = $limitMs
    }
}

function Wait-AgentspaceScratch($Run) {
    $child = $Run.Process
    $out = $Run.Output
    $err = $Run.Error
    try {
        if (-not $child.WaitForExit($Run.Limit)) {
            $child.Kill()
            return 'Scratch setup timed out'
        }
        if (-not $out.Wait(2000) -or -not $err.Wait(2000)) { return 'Scratch setup did not close its output' }
        if ($child.ExitCode -eq 0) { return 'Scratch setup succeeded' }
        if ($child.ExitCode -eq 1 -and $err.Result.Trim() -ceq 'No instance storage disk is present.') { return }
        return 'Scratch setup failed with exit ' + $child.ExitCode
    } finally {
        $child.Dispose()
    }
}

$scratch = $null
if ([IO.File]::Exists((Join-Path $patchDir 'fast-scratch'))) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        $scratch = Start-AgentspaceScratch
        if ($underSeam) { Write-AgentspaceMarker 'scratch-started' }
    } catch {
        Write-AgentspaceLog $logPath 'Could not start scratch setup'
    }
}

# 3. Start the patch task.
if ($underSeam) {
    Write-AgentspaceMarker 'patch-started'
    Write-AgentspaceLog $logPath 'Started the patch task, as the seam has it'
} else {
    try {
        Start-ScheduledTask -TaskPath '\agentspace\' -TaskName 'agentspace-patch' -ErrorAction Stop
        Write-AgentspaceLog $logPath 'Started the patch task'
    } catch {
        Write-AgentspaceLog $logPath ('Could not start the patch task: ' + $_.Exception.Message)
    }
}

# 4. Stamp the proof of life: the file made when it is missing, then its last write time set to now.
# Under the seam the file is alive in the second folder.
try {
    $aliveFile = Join-Path $patchDir 'alive'
    if (-not (Test-Path -LiteralPath $aliveFile -PathType Leaf)) {
        [IO.File]::WriteAllBytes($aliveFile, [byte[]]@())
    }
    [IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)
    Write-AgentspaceLog $logPath 'Stamped the proof of life'
} catch {
    Write-AgentspaceLog $logPath ('Could not stamp the proof of life: ' + $_.Exception.Message)
}
if ($scratch) {
    try {
        $result = Wait-AgentspaceScratch $scratch
        if ($result) { Write-AgentspaceLog $logPath ($result + ' after ' + $clock.ElapsedMilliseconds + ' ms') }
    } catch {
        Write-AgentspaceLog $logPath 'Could not read scratch setup result'
    }
}
Write-AgentspaceLog $logPath 'Boot task finished'
exit 0
