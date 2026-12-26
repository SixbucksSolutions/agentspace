# agentspace-gpu.ps1: NVIDIA's driver on a Windows GPU host (D206 N1, N2, N4, N5; docs/operator.md,
# Windows hosts, The NVIDIA driver on a GPU host), run as SYSTEM under PowerShell 7 by a full run of
# a GPU host. RFC 2119 keywords in these comments; the capitals are load-bearing.
#
#   agentspace-gpu.ps1 -Check   [-Gpu l4|l40s]   Exit 0 when the driver works, 10 when it does not. It
#                                                changes nothing.
#   agentspace-gpu.ps1 -Install [-Gpu l4|l40s]   Exit 0 when done, 3010 when the host needs a restart
#                                                first, 1 when it failed. It never restarts the host.
#
# Any other arguments are one line on stderr and exit 2, with nothing done. The last line of stdout is
# always the answer in words. "Works" means shown (N4): nvidia-smi lists the asked model by its whole
# name, or any GPU when none was asked, and that GPU's license reads as licensed. A host with no
# NVIDIA device is skipped in one line (N5), and fails only when a model was asked. A driver that works
# is kept whatever its version, and the answer then names the pin beside it.
#
# An install, in this order:
#   1. Answers for a host with no NVIDIA device.
#   2. Answers 3010 again, with nothing started, while gpu-restart in the state folder was written this
#      boot: a restart that an earlier install asked for is still to come (N2). One from before this
#      boot is removed and counts for nothing.
#   3. Makes the check. When it passes, nothing is changed and nothing is downloaded. When the GPU is
#      listed and only its license is not ready, it asks again for up to 60 seconds first.
#   4. Removes a gpu-work folder that an install cut short left, then needs 8 GiB free on C:.
#   5. Downloads the pinned package into gpu-work, in at most 3 tries, and checks its SHA-256 before
#      anything opens it. The package's Authenticode signer is not checked: the hash is the pin.
#   6. Unpacks it there with Windows' own tar.exe and deletes the package. Run directly, the package
#      unpacks itself into C:\Windows\Temp whatever TEMP says, where a run that fails leaves 3 GB.
#   7. Runs its setup program with -s -noreboot -noeula and waits for it with no limit, since a driver
#      install MUST NOT be stopped half way.
#   8. Reads the setup's exit code, makes the check again for up to 60 seconds, and answers.
# gpu-work is removed whatever happens. It removes nothing outside the state folder. Every answer of
# 3010 writes gpu-restart, the time as Unix seconds. Its lines go to C:\ProgramData\agentspace\gpu.log,
# with the time in UTC.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams): AGENTSPACE_GPU_STATE and
# AGENTSPACE_GPU_FACTS, set together or not at all. Set, they name the state folder and a JSON file
# holding boot (this boot's start, Unix seconds), devices (an array of PNP device IDs), free_bytes, smi
# (the path of nvidia-smi's stand-in, or null), package (the path of the file the download gives, or
# null for a download that fails), sha256 (in place of the pin's) and setup (the setup program's file
# name in the package). The waits are then a few seconds. tar.exe runs for real, on the test's archive.
# No task, script or file the install puts on a host sets either.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# The driver, pinned, never the newest (N1): AWS's GRID driver, which carries the workstation license
# that graphics need, its release, the SHA-256 of its package (815,191,976 bytes) and where it is. The
# folder MUST be the release's own, never latest/, whose file changes. A move MUST change these five and
# operator.md's table together.
$GpuDriverVersion = '621.40'
$GpuDriverRelease = 'grid-21.1'
$GpuDriverFile = '621.40_grid_win10_win11_server2022_server2025_dch_64bit_international_aws_swl.exe'
$GpuDriverSha256 = '252713255e3e46fbe2039d8d95c2fff9f724b1186084cd89a94875b24cdbd302'
$GpuDriverBase = 'https://ec2-windows-nvidia-drivers.s3.amazonaws.com'
$scriptName = 'agentspace-gpu'
$seamNames = @('AGENTSPACE_GPU_STATE', 'AGENTSPACE_GPU_FACTS')
# What an install needs free on C:, in GiB: the package's 0.8, its 2.9 unpacked and the driver's 3, and
# some to spare.
$gpuNeededGiB = 8
# The limits, in seconds: one answer of nvidia-smi, the wait for the check to pass, and the unpack. The
# setup program has none and MUST NOT get one.
$smiLimitSeconds = 60
$checkWaitSeconds = 60
$unpackLimitSeconds = 900
$askAgainMilliseconds = 3000
$downloadTries = 3
$downloadPauseSeconds = 5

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
        $logItem = Get-Item -LiteralPath $LogPath -Force -ErrorAction SilentlyContinue
        if ($null -ne $logItem -and -not $logItem.PSIsContainer -and $logItem.Length -gt 1048576) {
            Move-Item -LiteralPath $LogPath -Destination ($LogPath + '.1') -Force
        }
        $stamp = [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
        [IO.File]::AppendAllText($LogPath, ($stamp + ' ' + $Text + "`n"))
    } catch {
    }
}

# A JSON value that is a whole number, as a long; $null otherwise.
function ConvertTo-AgentspaceLong($Value) {
    if ($null -eq $Value) { return $null }
    if ($Value -is [bool] -or $Value -is [string]) { return $null }
    try {
        if ($Value -is [int] -or $Value -is [long] -or $Value -is [int16] -or $Value -is [byte]) { return [long]$Value }
        if ($Value -is [double] -or $Value -is [decimal] -or $Value -is [single]) {
            if ([Math]::Floor([double]$Value) -eq [double]$Value) { return [long]$Value }
            return $null
        }
        if ($Value.GetType().FullName -eq 'System.Numerics.BigInteger') { return [long]$Value }
    } catch {
        return $null
    }
    return $null
}

# Whether the file exists and its last write is at or after this boot's start.
function Test-AgentspaceThisBoot([string]$FilePath, [long]$BootSeconds) {
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) { return $false }
    $fileItem = Get-Item -LiteralPath $FilePath -Force
    return ([DateTimeOffset]::new($fileItem.LastWriteTimeUtc).ToUnixTimeSeconds() -ge $BootSeconds)
}

# Text a program gave, as part of one line.
function Format-AgentspaceOneLine([string]$Text) {
    $line = ($Text -replace '[\s\p{C}]+', ' ').Trim()
    if ($line.Length -gt 200) { $line = $line.Substring(0, 200) + '...' }
    return $line
}

$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
if ($seamSet.Count -gt 0 -and $seamSet.Count -lt $seamNames.Count) {
    Write-AgentspaceError ($scriptName + ': ' + ($seamNames -join ', ') + ' are set together or not at all; nothing was done')
    exit 1
}
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The account guard (pin P13): without its seam it acts on the machine it runs on, so it runs only
# as SYSTEM (S-1-5-18), as a full run runs it, and a run as anyone else, a test that left its seam
# unset among them, installs nothing. It MUST stay the first statement after the seam's detection,
# with nothing before it that writes, makes, starts or logs anything.
if (-not $underSeam -and [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne 'S-1-5-18') {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as SYSTEM; nothing was done')
    exit 1
}

# The arguments, read here and not by a param block, which would come before the guard.
$modelNames = @{ l4 = 'NVIDIA L4'; l40s = 'NVIDIA L40S' }
$action = ''
$asked = ''
$argumentsBad = $false
$given = @($args | ForEach-Object { [string]$_ })
for ($i = 0; $i -lt $given.Count; $i++) {
    if ($given[$i] -ieq '-Check' -or $given[$i] -ieq '-Install') {
        if ($action -ne '') { $argumentsBad = $true }
        $action = $given[$i].Substring(1).ToLowerInvariant()
    } elseif ($given[$i] -ieq '-Gpu' -and $asked -eq '' -and ($i + 1) -lt $given.Count) {
        $i++
        $model = $given[$i].Trim().ToLowerInvariant()
        if ($modelNames.ContainsKey($model)) { $asked = $modelNames[$model] } else { $argumentsBad = $true }
    } else {
        $argumentsBad = $true
    }
}
if ($argumentsBad -or $action -eq '') {
    Write-AgentspaceError ($scriptName + ': give -Check or -Install, exactly one, and at most one -Gpu, l4 or l40s; nothing was done')
    exit 2
}

$facts = $null
$tarExe = 'C:\Windows\System32\tar.exe'
if ($underSeam) {
    $stateDir = $env:AGENTSPACE_GPU_STATE
    $factsPath = $env:AGENTSPACE_GPU_FACTS
    $factsBad = $false
    try {
        $factsText = Get-Content -LiteralPath $factsPath -Raw -ErrorAction Stop
        if ([string]::IsNullOrWhiteSpace($factsText)) { $factsBad = $true } else { $facts = $factsText | ConvertFrom-Json -ErrorAction Stop }
    } catch {
        $factsBad = $true
    }
    if (-not $factsBad) {
        if ($null -eq $facts -or -not ($facts -is [System.Management.Automation.PSCustomObject])) { $factsBad = $true }
    }
    if (-not $factsBad) {
        $members = @($facts.PSObject.Properties.Name)
        foreach ($need in @('boot', 'devices', 'free_bytes', 'smi', 'package', 'sha256', 'setup')) {
            if ($members -notcontains $need) { $factsBad = $true }
        }
    }
    if (-not $factsBad) {
        if ($null -eq (ConvertTo-AgentspaceLong $facts.boot) -or $null -eq (ConvertTo-AgentspaceLong $facts.free_bytes)) { $factsBad = $true }
        if (-not ($facts.devices -is [array]) -or @($facts.devices | Where-Object { -not ($_ -is [string]) }).Count -gt 0) { $factsBad = $true }
        foreach ($name in @('smi', 'package')) {
            if ($null -ne $facts.$name -and (-not ($facts.$name -is [string]) -or $facts.$name -eq '')) { $factsBad = $true }
        }
        if (-not ($facts.sha256 -is [string]) -or $facts.sha256 -notmatch '^[0-9a-f]{64}$') { $factsBad = $true }
        if (-not ($facts.setup -is [string]) -or $facts.setup -notmatch '^[A-Za-z0-9][A-Za-z0-9.-]*$') { $factsBad = $true }
    }
    if ($factsBad) {
        Write-AgentspaceError ($scriptName + ': ' + $factsPath + ' cannot be read as the test''s facts; nothing was done')
        exit 1
    }
    $smiPath = $facts.smi
    $packageSha256 = $facts.sha256
    $setupName = $facts.setup
    $smiLimitSeconds = 8
    $checkWaitSeconds = 2
    $askAgainMilliseconds = 200
    $downloadPauseSeconds = 0
} else {
    $stateDir = 'C:\ProgramData\agentspace'
    $smiPath = 'C:\Windows\System32\nvidia-smi.exe'
    $packageSha256 = $GpuDriverSha256
    $setupName = 'setup.exe'
}
$logPath = Join-Path $stateDir 'gpu.log'
$workDir = Join-Path $stateDir 'gpu-work'
$restartPath = Join-Path $stateDir 'gpu-restart'

# The NVIDIA devices that are there now: a GPU that a plain lease took off is still known to Windows,
# and is not present.
function Get-AgentspaceNvidiaDevices {
    if ($underSeam) {
        $ids = @($facts.devices)
    } else {
        $ids = @(Get-CimInstance -ClassName Win32_PnPEntity | Where-Object { $_.Present } | ForEach-Object { [string]$_.PNPDeviceID })
    }
    return @($ids | Where-Object { $_.StartsWith('PCI\VEN_10DE', [StringComparison]::OrdinalIgnoreCase) })
}

# Runs a program that is safe to stop, both its streams read as it writes them so a full pipe never
# holds it, for at most LimitSeconds. Past that it and its children are stopped, and each wait after
# that is bounded too. ExitCode is $null when it gave no whole answer in time.
function Invoke-AgentspaceBounded([string]$FilePath, [string[]]$ArgumentList, [int]$LimitSeconds) {
    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $FilePath
    foreach ($argument in $ArgumentList) { $startInfo.ArgumentList.Add($argument) }
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardInput = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.StandardOutputEncoding = [Text.UTF8Encoding]::new($false)
    $process = [System.Diagnostics.Process]::Start($startInfo)
    try {
        $process.StandardInput.Close()
        $outRead = $process.StandardOutput.ReadToEndAsync()
        $errRead = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($LimitSeconds * 1000)) {
            try { $process.Kill($true) } catch { }
            [void]$process.WaitForExit(10000)
            return @{ ExitCode = $null; Output = '' }
        }
        if (-not $outRead.Wait(10000) -or -not $errRead.Wait(10000)) { return @{ ExitCode = $null; Output = '' } }
        return @{ ExitCode = $process.ExitCode; Output = $outRead.Result }
    } finally {
        $process.Dispose()
    }
}

# The check, made once. Kind says what was found, and Text says it in words: the driver when it works,
# and the reason when it does not. It writes nothing.
function Get-AgentspaceGpuCheck {
    if ([string]::IsNullOrEmpty($smiPath) -or -not (Test-Path -LiteralPath $smiPath -PathType Leaf)) {
        return @{ Kind = 'not-installed'; Text = 'the NVIDIA driver is not installed' }
    }
    try {
        $answer = Invoke-AgentspaceBounded $smiPath @('-q', '-x') $smiLimitSeconds
    } catch {
        return @{ Kind = 'no-answer'; Text = ('nvidia-smi could not be run: ' + (Format-AgentspaceOneLine $_.Exception.Message)) }
    }
    if ($null -eq $answer.ExitCode) { return @{ Kind = 'no-answer'; Text = ('nvidia-smi gave no answer in ' + $smiLimitSeconds + ' seconds') } }
    if ($answer.ExitCode -ne 0) { return @{ Kind = 'exit'; Text = ('nvidia-smi exited ' + $answer.ExitCode) } }

    # The answer names a DOCTYPE, which MUST NOT be fetched: it is passed over, and nothing resolves a name.
    $driver = ''
    $gpus = @()
    try {
        $settings = [System.Xml.XmlReaderSettings]::new()
        $settings.DtdProcessing = [System.Xml.DtdProcessing]::Ignore
        $settings.XmlResolver = $null
        $document = [System.Xml.XmlDocument]::new()
        $document.XmlResolver = $null
        $document.Load([System.Xml.XmlReader]::Create([IO.StringReader]::new($answer.Output), $settings))
        $root = $document.DocumentElement
        if ($root.Name -cne 'nvidia_smi_log') { throw 'not nvidia-smi''s own form' }
        $driverNode = $root.SelectSingleNode('driver_version')
        if ($null -ne $driverNode) { $driver = Format-AgentspaceOneLine $driverNode.InnerText }
        # Each GPU's own name and license, so one GPU's license is never read as another's.
        $gpus = @(foreach ($gpuNode in $root.SelectNodes('gpu')) {
            $read = @{ Name = ''; License = ''; Product = '' }
            foreach ($part in @(@('Name', 'product_name'), @('License', 'vgpu_software_licensed_product/license_status'), @('Product', 'vgpu_software_licensed_product/licensed_product_name'))) {
                $node = $gpuNode.SelectSingleNode($part[1])
                if ($null -ne $node) { $read[$part[0]] = Format-AgentspaceOneLine $node.InnerText }
            }
            $read
        })
    } catch {
        return @{ Kind = 'unreadable'; Text = 'nvidia-smi''s answer could not be read' }
    }

    if ($gpus.Count -eq 0) {
        if ($asked -ne '') { return @{ Kind = 'no-gpu'; Text = ('nvidia-smi lists no GPU, and an ' + $asked + ' was asked') } }
        return @{ Kind = 'no-gpu'; Text = 'nvidia-smi lists no GPU' }
    }
    $found = $gpus
    if ($asked -ne '') {
        # The whole name: an NVIDIA L40S is not an NVIDIA L4.
        $found = @($gpus | Where-Object { $_.Name -ceq $asked })
        if ($found.Count -eq 0) {
            return @{ Kind = 'model'; Text = ('nvidia-smi lists ' + (@($gpus | ForEach-Object { $_.Name }) -join ', ') + ' and not the asked ' + $asked) }
        }
    }
    # With its case: Unlicensed is not Licensed.
    $licensed = @($found | Where-Object { $_.License.StartsWith('Licensed', [StringComparison]::Ordinal) })
    if ($licensed.Count -eq 0) {
        $reads = $found[0].License
        if ($reads -eq '') { $reads = 'nothing' }
        return @{ Kind = 'license'; Text = ('the license of the ' + $found[0].Name + ' reads ' + $reads) }
    }
    if ($driver -eq '') { $driver = 'of no version given' }
    $text = $licensed[0].Name + ', driver ' + $driver
    if ($driver -cne $GpuDriverVersion) { $text += ' (the pin is ' + $GpuDriverVersion + ')' }
    $text += ', licensed'
    if ($licensed[0].Product -ne '') { $text += ' as ' + $licensed[0].Product }
    return @{ Kind = 'works'; Text = $text }
}

# Makes the check, and again while it finds one of the kinds given, for up to checkWaitSeconds.
function Wait-AgentspaceGpuCheck([string[]]$AskAgainAt) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $check = Get-AgentspaceGpuCheck
        if ($AskAgainAt -cnotcontains $check.Kind -or $clock.Elapsed.TotalSeconds -ge $checkWaitSeconds) { return $check }
        Start-Sleep -Milliseconds $askAgainMilliseconds
    }
}

# Removes gpu-work and says whether it is gone. A file of it that is still held is waited for a moment.
function Remove-AgentspaceGpuWork {
    for ($try = 1; $try -le 10; $try++) {
        if (-not (Test-Path -LiteralPath $workDir)) { return $true }
        try { Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds $askAgainMilliseconds }
    }
    return (-not (Test-Path -LiteralPath $workDir))
}

# Steps 5 to 8, inside gpu-work, which the caller made and removes.
function Install-AgentspaceGpuDriver {
    # 5. The package, its hash checked before anything opens it.
    $packagePath = Join-Path $workDir $GpuDriverFile
    $url = $GpuDriverBase + '/' + $GpuDriverRelease + '/' + $GpuDriverFile
    $downloaded = $false
    $lastError = ''
    for ($try = 1; $try -le $downloadTries -and -not $downloaded; $try++) {
        if ($try -gt 1) { Start-Sleep -Seconds $downloadPauseSeconds }
        Write-AgentspaceLog $logPath ('Download, try ' + $try + ' of ' + $downloadTries + ': ' + $url)
        try {
            if ($underSeam) {
                if ($null -eq $facts.package) { throw 'the facts give a failed download' }
                [IO.File]::Copy($facts.package, $packagePath, $true)
            } else {
                # The limits install.ps1's CloudWatch step uses: the connect, and any stall. A slow but
                # steady download finishes.
                $download = @{ UseBasicParsing = $true; Uri = $url; OutFile = $packagePath; TimeoutSec = 600; OperationTimeoutSeconds = 60 }
                Invoke-WebRequest @download
            }
            $downloaded = $true
        } catch {
            $lastError = Format-AgentspaceOneLine $_.Exception.Message
            Write-AgentspaceLog $logPath ('Download failed: ' + $lastError)
            Remove-Item -LiteralPath $packagePath -Force -ErrorAction SilentlyContinue
        }
    }
    if (-not $downloaded) {
        return @{ Code = 1; Text = ('failed; the driver ' + $GpuDriverVersion + ' could not be downloaded in ' + $downloadTries + ' tries: ' + $lastError) }
    }
    $actual = (Get-FileHash -LiteralPath $packagePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -cne $packageSha256.ToLowerInvariant()) {
        Remove-Item -LiteralPath $packagePath -Force
        return @{ Code = 1; Text = ('failed; the driver''s package has SHA-256 ' + $actual + ', not the pinned ' + $packageSha256 + '; it was removed and nothing was installed') }
    }
    Write-AgentspaceLog $logPath 'Downloaded; its SHA-256 is the pinned one'

    # 6. The unpack.
    $unpackDir = Join-Path $workDir 'x'
    New-Item -ItemType Directory -Path $unpackDir -Force | Out-Null
    $tar = Invoke-AgentspaceBounded $tarExe @('-xf', $packagePath, '-C', $unpackDir) $unpackLimitSeconds
    if ($null -eq $tar.ExitCode) {
        return @{ Code = 1; Text = ('failed; the driver''s package was not unpacked in ' + $unpackLimitSeconds + ' seconds, and nothing was installed') }
    }
    if ($tar.ExitCode -ne 0) {
        return @{ Code = 1; Text = ('failed; the driver''s package could not be unpacked: tar exited ' + $tar.ExitCode + ', and nothing was installed') }
    }
    Remove-Item -LiteralPath $packagePath -Force
    $setupPath = Join-Path $unpackDir $setupName
    if (-not (Test-Path -LiteralPath $setupPath -PathType Leaf)) {
        return @{ Code = 1; Text = ('failed; the driver''s package holds no ' + $setupName + ', and nothing was installed') }
    }
    Write-AgentspaceLog $logPath 'Unpacked'

    # 7. The setup program, waited for with no limit. It is started through the shell, as it was when it
    # was shown live: a program started so inherits none of this one's streams, so nothing the setup
    # leaves running can hold the caller's session open.
    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $setupPath
    foreach ($argument in @('-s', '-noreboot', '-noeula')) { $startInfo.ArgumentList.Add($argument) }
    $startInfo.WorkingDirectory = $unpackDir
    $startInfo.UseShellExecute = $true
    $startInfo.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
    Write-AgentspaceLog $logPath ('Setup started: ' + $setupName + ' -s -noreboot -noeula')
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $process = [System.Diagnostics.Process]::Start($startInfo)
    $process.WaitForExit()
    $code = $process.ExitCode
    $codeText = [string]$code + ' (0x' + $code.ToString('X8') + ')'
    Write-AgentspaceLog $logPath ('Setup exited ' + $codeText + ' after ' + [int]$clock.Elapsed.TotalSeconds + ' seconds')

    # 8. The answer. Exit 1 means installed with a restart needed: that is NVIDIA's convention, and it was
    # NOT seen live, where the setup exited 0 and the driver worked with no restart.
    if ($code -eq 1) { return @{ Code = 3010; Text = 'restart needed; NVIDIA''s setup exited 1, which asks for a restart' } }
    if ($code -ne 0) { return @{ Code = 1; Text = ('failed; NVIDIA''s setup exited ' + $codeText) } }
    $after = Wait-AgentspaceGpuCheck @('license', 'no-gpu', 'not-installed', 'no-answer', 'exit', 'unreadable')
    if ($after.Kind -ceq 'works') { return @{ Code = 0; Text = ('done; ' + $after.Text) } }
    if ($after.Kind -ceq 'model') { return @{ Code = 1; Text = ('failed; the driver is installed, and ' + $after.Text) } }
    return @{ Code = 3010; Text = ('restart needed; the driver is installed, and ' + $after.Text) }
}

function Get-AgentspaceInstallAnswer {
    # 1. No device: nothing to install.
    if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) {
        if ($asked -ne '') { return @{ Code = 1; Text = ('failed; this host has no NVIDIA device, and an ' + $asked + ' was asked') } }
        return @{ Code = 0; Text = 'done; this host has no NVIDIA device, so nothing was installed' }
    }

    # 2. A restart asked for in this boot is still to come.
    if ($underSeam) {
        $bootSeconds = ConvertTo-AgentspaceLong $facts.boot
    } else {
        $bootTime = (Get-CimInstance -ClassName Win32_OperatingSystem).LastBootUpTime
        $bootSeconds = [DateTimeOffset]::new($bootTime.ToUniversalTime()).ToUnixTimeSeconds()
    }
    if (Test-AgentspaceThisBoot $restartPath $bootSeconds) {
        return @{ Code = 3010; Text = 'restart needed; an earlier install in this boot asked for it, so nothing was started' }
    }
    Remove-Item -LiteralPath $restartPath -Force -ErrorAction SilentlyContinue

    # 3. A driver that works already is left alone.
    $before = Wait-AgentspaceGpuCheck @('license')
    if ($before.Kind -ceq 'works') { return @{ Code = 0; Text = ('done; ' + $before.Text + '; nothing was changed') } }
    Write-AgentspaceLog $logPath ('Before the install, ' + $before.Text)

    # 4. The room, once what an install cut short left is gone.
    if (-not (Remove-AgentspaceGpuWork)) {
        return @{ Code = 1; Text = ('failed; ' + $workDir + ' is in use, so another install may be running; nothing was installed') }
    }
    if ($underSeam) { $freeBytes = ConvertTo-AgentspaceLong $facts.free_bytes } else { $freeBytes = [IO.DriveInfo]::new('C').AvailableFreeSpace }
    if ($freeBytes -lt $gpuNeededGiB * 1GB) {
        # Rounded down, so a disk just short of the need never reads as enough.
        $freeText = ([Math]::Floor($freeBytes / 1GB * 10) / 10).ToString('0.0', [Globalization.CultureInfo]::InvariantCulture)
        return @{ Code = 1; Text = ('failed; C: has ' + $freeText + ' GB free, and the driver''s install needs ' + $gpuNeededGiB + ' GB; nothing was downloaded') }
    }

    New-Item -ItemType Directory -Path $workDir -Force | Out-Null
    try {
        return (Install-AgentspaceGpuDriver)
    } finally {
        if (-not (Remove-AgentspaceGpuWork)) {
            Write-AgentspaceLog $logPath ('Warning: ' + $workDir + ' could not be removed')
            Write-AgentspaceError ($scriptName + ': warning: ' + $workDir + ' could not be removed; the next install removes it')
        }
    }
}

if ($action -ceq 'check') {
    $code = 10
    try {
        if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) {
            if ($asked -ne '') {
                $line = 'failed; this host has no NVIDIA device, and an ' + $asked + ' was asked'
            } else {
                $line = 'passed; this host has no NVIDIA device'
                $code = 0
            }
        } else {
            $check = Get-AgentspaceGpuCheck
            if ($check.Kind -ceq 'works') {
                $line = 'passed; ' + $check.Text
                $code = 0
            } else {
                $line = 'failed; ' + $check.Text
            }
        }
    } catch {
        $code = 10
        $line = 'failed; ' + (Format-AgentspaceOneLine $_.Exception.Message)
    }
    [Console]::Out.WriteLine('GPU check: ' + $line)
    exit $code
}

try {
    if (-not (Test-Path -LiteralPath $stateDir -PathType Container)) { New-Item -ItemType Directory -Path $stateDir -Force | Out-Null }
    $wanted = $asked
    if ($wanted -eq '') { $wanted = 'any GPU' }
    Write-AgentspaceLog $logPath ('Install started, for ' + $wanted)
    $result = Get-AgentspaceInstallAnswer
} catch {
    $result = @{ Code = 1; Text = ('failed; ' + (Format-AgentspaceOneLine $_.Exception.Message)) }
}
if ($result.Code -eq 3010) {
    try {
        [IO.File]::WriteAllText($restartPath, ([string](Get-AgentspaceUnixNow) + "`n"))
    } catch {
        Write-AgentspaceLog $logPath ('Warning: ' + $restartPath + ' could not be written')
        Write-AgentspaceError ($scriptName + ': warning: ' + $restartPath + ' could not be written, so the next install will not know that a restart is still needed')
    }
}
Write-AgentspaceLog $logPath ('GPU install: ' + $result.Text)
[Console]::Out.WriteLine('GPU install: ' + $result.Text)
exit $result.Code
