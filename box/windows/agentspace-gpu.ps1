# agentspace-gpu.ps1: NVIDIA's driver on a Windows GPU host (D206 N1, N2, N4, N5; docs/operator.md,
# Windows hosts, The NVIDIA driver on a GPU host), run as SYSTEM under PowerShell 7 by a full run of
# a GPU host. RFC 2119 keywords in these comments; the capitals are load-bearing.
#
#   agentspace-gpu.ps1 -Check   [-Gpu l4|l40s]   Exit 0 when the driver works, 10 when it does not. It
#                                                changes nothing, and ends within 60 seconds.
#   agentspace-gpu.ps1 -Install [-Gpu l4|l40s]   Exit 0 when done, 3010 when the host needs a restart
#                                                first, 1 when it failed. It never restarts the host.
#
# Any other arguments are one line on stderr and exit 2, with nothing done. The last line of stdout is
# always the answer in words. "Works" means shown (N4): nvidia-smi lists the asked model by its whole
# name, or any GPU when none was asked, and that GPU's license reads as licensed, as the workstation
# product and no other. A host with no NVIDIA device is skipped in one line (N5), and fails only when a
# model was asked. A driver that works is kept whatever its version, and the answer then names the pin
# beside it.
#
# A check answers for a host with no NVIDIA device first, then 10 while a restart that an install asked
# for in this boot is still to come, whatever nvidia-smi says, then 10 while an install still runs, and only
# then asks nvidia-smi. An install still runs while another process holds the lock below, or while a program
# whose file is in gpu-work runs.
#
# An install holds gpu-install.lock in the state folder open, shared with nobody, from its start to the end
# of its process, so a second one meanwhile fails with nothing done, and one that was killed leaves no
# block. It then removes a gpu-work folder that an earlier install left, before any answer below. It deletes
# nothing of gpu-work while a program whose file is in it runs: an installer can outlive the script that
# started it. When gpu-work cannot be removed it says so on stderr, and only an install that has to
# download fails for it. Then, in this order:
#   1. Answers for a host with no NVIDIA device. On any other it then fails, with nothing started and
#      whatever the driver answers, while a program still runs from gpu-work: a working driver is no pass
#      while a setup changes it, and an answer of 3010 would restart the host under that setup.
#   2. Answers 3010 again, with nothing started, while gpu-restart in the state folder was written this
#      boot: a restart that an earlier install asked for is still to come (N2). One from before this
#      boot is removed and counts for nothing.
#   3. Makes the check. When it passes, nothing is changed and nothing is downloaded. When the license is
#      not ready or is another product's, or nvidia-smi is there and lists no GPU, gives no answer, fails
#      or cannot be read, it asks again first, for about 60 seconds and at least twice, so that one bad
#      answer never installs over a working driver. A driver that is not there is not asked again. It
#      fails here, with nothing downloaded, when the pinned driver is there already and lists a GPU of
#      another model than the asked one, licensed as the workstation, since the same driver again would
#      change nothing.
#   4. Needs gpu-work gone, and 8 GiB free on C:.
#   5. Downloads the pinned package into gpu-work, in at most 3 tries, and checks its SHA-256 before
#      anything opens it. The package's Authenticode signer is not checked: the hash is the pin.
#   6. Unpacks it there with Windows' own tar.exe and deletes the package. Run directly, the package
#      unpacks 2.9 GiB into C:\Windows\Temp whatever TEMP says.
#   7. Runs its setup program with -s -noreboot -noeula and waits for it with no limit, since a driver
#      install MUST NOT be stopped half way.
#   8. Reads the setup's exit code, makes the check again as in step 3, and answers.
# It removes gpu-work at its end too, whatever the answer, with the same rule and the same warning. It
# removes nothing outside the state folder. Every answer of 3010 writes gpu-restart, the time as Unix
# seconds, and warns when it cannot. Its lines go to C:\ProgramData\agentspace\gpu.log, with the time in UTC.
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
# The licensed product that the driver was chosen for, and the only one that counts as licensed (N4). Right
# after an install on an L4 the license read NVIDIA Virtual Applications for some seconds first.
$GpuLicenseProduct = 'NVIDIA RTX Virtual Workstation'
$scriptName = 'agentspace-gpu'
$seamNames = @('AGENTSPACE_GPU_STATE', 'AGENTSPACE_GPU_FACTS')
# What an install needs free on C:, in GiB: the package's 0.8, its 2.9 unpacked and the driver's 3, and
# some to spare.
$gpuNeededGiB = 8
# The limits, in seconds: Windows' answers about its devices and its boot, both together, -Check's search
# for a program that runs from gpu-work, one answer of nvidia-smi, what a program gets to end once it is
# stopped, the wait for the check to pass, and the unpack. The first four together MUST stay well under 60,
# which is what -Check promises. The setup program has no limit and MUST NOT get one.
$cimLimitSeconds = 15
$programLimitSeconds = 3
$smiLimitSeconds = 30
$stopLimitSeconds = 5
$checkWaitSeconds = 60
$unpackLimitSeconds = 900
$askAgainMilliseconds = 3000
# How often a file or a folder that is still held is tried, askAgainMilliseconds apart.
$removeTries = 10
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

# Text a program gave, as part of one line, cut at Limit characters.
function Format-AgentspaceOneLine([string]$Text, [int]$Limit = 200) {
    $line = ($Text -replace '[\s\p{C}]+', ' ').Trim()
    if ($line.Length -gt $Limit) { $line = $line.Substring(0, $Limit) + '...' }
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
    $programLimitSeconds = 20
    $smiLimitSeconds = 20
    $checkWaitSeconds = 1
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
$lockPath = Join-Path $stateDir 'gpu-install.lock'

function Write-AgentspaceWarning([string]$Text) {
    Write-AgentspaceLog $logPath ('Warning: ' + $Text)
    Write-AgentspaceError ($scriptName + ': warning: ' + $Text)
}

# Adds 0x8001 (SEM_FAILCRITICALERRORS and SEM_NOOPENFILEERRORBOX) to this process's error mode, so that a
# damaged program file fails its start at once: with neither, Windows can show a dialog that nobody on a
# host can click, and the start waits for it. It adds the bits and clears none. It MUST run before this
# script starts any program. A program started directly, nvidia-smi or tar, inherits the mode. The setup is
# started through the shell and may not inherit it, so nothing here promises that it does. The two calls are
# declared in memory, which takes no compiler. A failure here is one warning line on stderr, since -Check
# writes no log, and it changes no answer.
function Set-AgentspaceErrorMode {
    try {
        Add-AgentspaceErrorMode
    } catch {
        Write-AgentspaceError ($scriptName + ': warning: the error mode could not be set, so a damaged program file may wait on a dialog: ' + (Format-AgentspaceOneLine $_.Exception.Message))
    }
}

function Add-AgentspaceErrorMode {
    $assembly = [System.Reflection.Emit.AssemblyBuilder]::DefineDynamicAssembly([System.Reflection.AssemblyName]::new('AgentspaceErrorMode'), [System.Reflection.Emit.AssemblyBuilderAccess]::Run)
    $builder = $assembly.DefineDynamicModule('AgentspaceErrorMode').DefineType('AgentspaceErrorMode', [System.Reflection.TypeAttributes]::Public)
    foreach ($call in @(@{ Name = 'GetErrorMode'; Takes = [Type[]]@() }, @{ Name = 'SetErrorMode'; Takes = [Type[]]@([uint32]) })) {
        $method = $builder.DefinePInvokeMethod($call.Name, 'kernel32.dll', [System.Reflection.MethodAttributes]'Public, Static, PinvokeImpl', [System.Reflection.CallingConventions]::Standard, [uint32], $call.Takes, [System.Runtime.InteropServices.CallingConvention]::Winapi, [System.Runtime.InteropServices.CharSet]::Unicode)
        $method.SetImplementationFlags([System.Reflection.MethodImplAttributes]::PreserveSig)
    }
    $kernel = $builder.CreateType()
    [void]$kernel::SetErrorMode($kernel::GetErrorMode() -bor 0x8001)
}

# One query of Windows, in what is left of the queries' own limit. Every query MUST be made here.
function Get-AgentspaceCim([string]$ClassName) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        return @(Get-CimInstance -ClassName $ClassName -OperationTimeoutSec ([Math]::Max(1, $script:cimLimitSeconds)))
    } finally {
        $script:cimLimitSeconds -= [int][Math]::Ceiling($clock.Elapsed.TotalSeconds)
    }
}

# The NVIDIA devices that are there now: a GPU that a plain lease took off is still known to Windows,
# and is not present.
function Get-AgentspaceNvidiaDevices {
    if ($underSeam) {
        $ids = @($facts.devices)
    } else {
        $ids = @(Get-AgentspaceCim 'Win32_PnPEntity' | Where-Object { $_.Present } | ForEach-Object { [string]$_.PNPDeviceID })
    }
    return @($ids | Where-Object { $_.StartsWith('PCI\VEN_10DE', [StringComparison]::OrdinalIgnoreCase) })
}

# Whether a restart that an install asked for in this boot is still to come. It reads only.
function Test-AgentspaceRestartDue {
    if (-not (Test-Path -LiteralPath $restartPath -PathType Leaf)) { return $false }
    if ($underSeam) {
        $bootSeconds = ConvertTo-AgentspaceLong $facts.boot
    } else {
        $bootTime = @(Get-AgentspaceCim 'Win32_OperatingSystem')[0].LastBootUpTime
        $bootSeconds = [DateTimeOffset]::new($bootTime.ToUniversalTime()).ToUnixTimeSeconds()
    }
    return (Test-AgentspaceThisBoot $restartPath $bootSeconds)
}

# Runs a program that is safe to stop, both its streams read as it writes them so a full pipe never
# holds it, for at most LimitSeconds. Past that it and its children are stopped. Every wait after that
# comes out of stopLimitSeconds, so the whole call ends within the two together. ExitCode is $null when it
# gave no whole answer in time.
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
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $endsAt = ($LimitSeconds + $stopLimitSeconds) * 1000
    $process = [System.Diagnostics.Process]::Start($startInfo)
    try {
        $process.StandardInput.Close()
        $outRead = $process.StandardOutput.ReadToEndAsync()
        $errRead = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($LimitSeconds * 1000)) {
            try { $process.Kill($true) } catch { }
            [void]$process.WaitForExit([int][Math]::Max(0, $endsAt - $clock.ElapsedMilliseconds))
            return @{ ExitCode = $null; Output = ''; ErrorOutput = '' }
        }
        foreach ($read in @($outRead, $errRead)) {
            if (-not $read.Wait([int][Math]::Max(0, $endsAt - $clock.ElapsedMilliseconds))) { return @{ ExitCode = $null; Output = ''; ErrorOutput = '' } }
        }
        return @{ ExitCode = $process.ExitCode; Output = $outRead.Result; ErrorOutput = $errRead.Result }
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
        return @{ Kind = 'no-answer'; Text = ('nvidia-smi could not be run: ' + (Format-AgentspaceOneLine $_.Exception.Message 400)) }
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
        if ($found.Count -eq 0) { $found = $gpus }
    }
    # The status with its case, since Unlicensed is not Licensed, and the product whole, both of one GPU.
    $licensed = @($found | Where-Object { $_.License.StartsWith('Licensed', [StringComparison]::Ordinal) -and [string]::Equals($_.Product, $GpuLicenseProduct, [StringComparison]::Ordinal) })
    if ($asked -ne '' -and $found[0].Name -cne $asked) {
        # Settled: the pinned driver is there and working, so installing it again would change nothing.
        return @{
            Kind = 'model'
            Text = ('nvidia-smi lists ' + (@($gpus | ForEach-Object { $_.Name }) -join ', ') + ' and not the asked ' + $asked)
            Settled = ($driver -ceq $GpuDriverVersion -and $licensed.Count -gt 0)
        }
    }
    if ($licensed.Count -eq 0) {
        $reads = $found[0].License
        if ($reads -eq '') { $reads = 'nothing' }
        if ($reads.StartsWith('Licensed', [StringComparison]::Ordinal)) {
            $product = $found[0].Product
            if ($product -eq '') { $product = 'nothing' }
            return @{ Kind = 'license'; Text = ('the ' + $found[0].Name + ' is licensed as ' + $product + ', not ' + $GpuLicenseProduct) }
        }
        return @{ Kind = 'license'; Text = ('the license of the ' + $found[0].Name + ' reads ' + $reads) }
    }
    if ($driver -eq '') { $driver = 'of no version given' }
    $text = $licensed[0].Name + ', driver ' + $driver
    if ($driver -cne $GpuDriverVersion) { $text += ' (the pin is ' + $GpuDriverVersion + ')' }
    $text += ', licensed as ' + $licensed[0].Product
    return @{ Kind = 'works'; Text = $text }
}

# The kinds that one more ask can change. not-installed is not one: nothing puts a driver there meanwhile.
$askAgainKinds = @('license', 'no-gpu', 'no-answer', 'exit', 'unreadable')

# Makes the check, and again while it finds one of the kinds given, until checkWaitSeconds have gone by,
# and always at least twice, so that one slow answer never ends the wait. The last ask can begin just after
# checkWaitSeconds and take its own limit.
function Wait-AgentspaceGpuCheck([string[]]$AskAgainAt) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    for ($ask = 1; $true; $ask++) {
        $check = Get-AgentspaceGpuCheck
        if ($AskAgainAt -cnotcontains $check.Kind) { return $check }
        if ($ask -ge 2 -and $clock.Elapsed.TotalSeconds -ge $checkWaitSeconds) { return $check }
        Start-Sleep -Milliseconds $askAgainMilliseconds
    }
}

# The file name of a running program whose own file is in gpu-work, or '' for none. Only a process with
# the name of a file there is asked for its path, which is slow to ask of every process. Past LimitSeconds
# it throws, since it then knows neither.
function Get-AgentspaceGpuWorkProgram([double]$LimitSeconds = [double]::PositiveInfinity) {
    if (-not (Test-Path -LiteralPath $workDir)) { return '' }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $late = 'what runs from ' + $workDir + ' could not be read in ' + $LimitSeconds + ' seconds'
    $prefix = [IO.Path]::GetFullPath($workDir) + '\'
    $names = @{}
    Get-ChildItem -LiteralPath $workDir -Recurse -Force -File -ErrorAction SilentlyContinue | ForEach-Object {
        if ($clock.Elapsed.TotalSeconds -gt $LimitSeconds) { throw $late }
        $names[$_.Name] = $true
        $names[$_.BaseName] = $true
    }
    foreach ($process in [System.Diagnostics.Process]::GetProcesses()) {
        if ($clock.Elapsed.TotalSeconds -gt $LimitSeconds) { throw $late }
        $programPath = ''
        try {
            if ($names.ContainsKey($process.ProcessName)) { $programPath = [string]$process.MainModule.FileName }
        } catch {
            # It ended meanwhile, or is one that not even SYSTEM may read, which no installer is.
        } finally {
            $process.Dispose()
        }
        if ($programPath.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { return [IO.Path]::GetFileName($programPath) }
    }
    return ''
}

# Whether an install still runs on this host, for -Check: another process holds the lock, or a program runs
# from gpu-work. A lock file that is there is opened to read, sharing it with everyone, and closed at once.
function Test-AgentspaceInstallRunning {
    if (Test-Path -LiteralPath $lockPath -PathType Leaf) {
        try {
            [IO.File]::Open($lockPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete').Dispose()
        } catch {
            # 0x80070020: another process has it open.
            if ($_.Exception.GetBaseException().HResult -ne -2147024864) { throw }
            return $true
        }
    }
    return ((Get-AgentspaceGpuWorkProgram $programLimitSeconds) -ne '')
}

# Removes gpu-work. Why is '' once it is gone, and else why it is not, and Program is then the program that
# still runs in it, or ''. Nothing of it is deleted while one does; that, and a file that is still held, are
# waited for a moment.
function Remove-AgentspaceGpuWork {
    $gone = @{ Why = ''; Program = '' }
    $why = ''
    $program = ''
    for ($try = 1; $try -le $removeTries; $try++) {
        if (-not (Test-Path -LiteralPath $workDir)) { return $gone }
        if ($try -gt 1) { Start-Sleep -Milliseconds $askAgainMilliseconds }
        $program = ''
        $why = 'what runs in it could not be read'
        try {
            $program = Get-AgentspaceGpuWorkProgram
            if ($program -ne '') {
                $why = $program + ' in it is still running'
            } else {
                $why = 'a file in it is in use or cannot be deleted'
                Remove-Item -LiteralPath $workDir -Recurse -Force -ErrorAction Stop
            }
        } catch {
        }
    }
    if (Test-Path -LiteralPath $workDir) { return @{ Why = $why; Program = $program } }
    return $gone
}

# Deletes the package, tried as often as gpu-work is, since a scanner can hold a file it has just seen.
# It says whether the package is gone.
function Remove-AgentspacePackage([string]$PackagePath) {
    for ($try = 1; $try -le $removeTries; $try++) {
        if (-not (Test-Path -LiteralPath $PackagePath)) { return $true }
        if ($try -gt 1) { Start-Sleep -Milliseconds $askAgainMilliseconds }
        try { Remove-Item -LiteralPath $PackagePath -Force -ErrorAction Stop } catch { }
    }
    return (-not (Test-Path -LiteralPath $PackagePath))
}

# Opens the lock for as long as this process lives, or answers $null while another install has it. It is
# tried for about 3 seconds, since a check or a scanner can hold it for a moment.
function Open-AgentspaceInstallLock {
    for ($try = 1; $true; $try++) {
        try {
            return [IO.File]::Open($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        } catch {
            # 0x80070020: another process has it open.
            if ($_.Exception.GetBaseException().HResult -ne -2147024864) { throw }
            if ($try -ge 16) { return $null }
            Start-Sleep -Milliseconds 200
        }
    }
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
            [void](Remove-AgentspacePackage $packagePath)
        }
    }
    if (-not $downloaded) {
        return @{ Code = 1; Text = ('failed; the driver ' + $GpuDriverVersion + ' could not be downloaded in ' + $downloadTries + ' tries: ' + $lastError) }
    }
    $actual = (Get-FileHash -LiteralPath $packagePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -cne $packageSha256.ToLowerInvariant()) {
        $gone = ''
        if (Remove-AgentspacePackage $packagePath) { $gone = 'it was removed and ' }
        return @{ Code = 1; Text = ('failed; the driver''s package has SHA-256 ' + $actual + ', not the pinned ' + $packageSha256 + '; ' + $gone + 'nothing was installed') }
    }
    Write-AgentspaceLog $logPath 'Downloaded; its SHA-256 is the pinned one'

    # 6. The unpack.
    $unpackDir = Join-Path $workDir 'x'
    New-Item -ItemType Directory -Path $unpackDir -Force | Out-Null
    $tar = Invoke-AgentspaceBounded $tarExe @('-xf', $packagePath, '-C', $unpackDir) $unpackLimitSeconds
    if ($null -eq $tar.ExitCode) {
        return @{ Code = 1; Text = ('failed; the driver''s package was not unpacked in ' + $unpackLimitSeconds + ' seconds, and nothing was installed') }
    }
    $tarSaid = Format-AgentspaceOneLine $tar.ErrorOutput 2000
    if ($tarSaid -ne '') { Write-AgentspaceLog $logPath ('Tar said: ' + $tarSaid) }
    if ($tar.ExitCode -ne 0) {
        $tarText = 'tar exited ' + $tar.ExitCode
        if ($tarSaid -ne '') { $tarText += ' (' + (Format-AgentspaceOneLine $tarSaid) + ')' }
        return @{ Code = 1; Text = ('failed; the driver''s package could not be unpacked: ' + $tarText + ', and nothing was installed') }
    }
    if (-not (Remove-AgentspacePackage $packagePath)) { Write-AgentspaceLog $logPath 'Warning: the package could not be deleted once it was unpacked' }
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
    $after = Wait-AgentspaceGpuCheck ($askAgainKinds + 'not-installed')
    if ($after.Kind -ceq 'works') { return @{ Code = 0; Text = ('done; ' + $after.Text) } }
    if ($after.Kind -ceq 'model') { return @{ Code = 1; Text = ('failed; the setup finished, and ' + $after.Text) } }
    return @{ Code = 3010; Text = ('restart needed; the setup finished, and ' + $after.Text) }
}

function Get-AgentspaceInstallAnswer {
    # What an earlier install left goes first, whatever the answer is.
    $removed = Remove-AgentspaceGpuWork
    $left = $removed.Why
    if ($left -ne '') { Write-AgentspaceWarning ($workDir + ' could not be removed: ' + $left + '; the next install tries again') }

    # 1. No device: nothing to install. Then a setup that still runs, which nothing below may pass over.
    if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) {
        if ($asked -ne '') { return @{ Code = 1; Text = ('failed; this host has no NVIDIA device, and an ' + $asked + ' was asked') } }
        return @{ Code = 0; Text = 'done; this host has no NVIDIA device, so nothing was installed' }
    }

    if ($removed.Program -ne '') {
        return @{ Code = 1; Text = ('failed; an earlier install''s setup is still running: ' + $removed.Program + ' in ' + $workDir + '; nothing was started') }
    }

    # 2. A restart asked for in this boot is still to come.
    if (Test-AgentspaceRestartDue) {
        return @{ Code = 3010; Text = 'restart needed; an earlier install in this boot asked for it, so nothing was started' }
    }
    Remove-Item -LiteralPath $restartPath -Force -ErrorAction SilentlyContinue

    # 3. A driver that works already is left alone.
    $before = Wait-AgentspaceGpuCheck $askAgainKinds
    if ($before.Kind -ceq 'works') { return @{ Code = 0; Text = ('done; ' + $before.Text + '; nothing was changed') } }
    Write-AgentspaceLog $logPath ('Before the install, ' + $before.Text)
    if ($before.Settled) {
        return @{ Code = 1; Text = ('failed; ' + $before.Text + ', and the driver is already the pinned ' + $GpuDriverVersion + ', so nothing was downloaded') }
    }

    # 4. The room, once what an earlier install left is gone.
    if ($left -ne '') {
        return @{ Code = 1; Text = ('failed; ' + $workDir + ' could not be removed: ' + $left + '; nothing was installed') }
    }
    if ($underSeam) { $freeBytes = ConvertTo-AgentspaceLong $facts.free_bytes } else { $freeBytes = [IO.DriveInfo]::new('C').AvailableFreeSpace }
    if ($freeBytes -lt $gpuNeededGiB * 1GB) {
        # Rounded down, so a disk just short of the need never reads as enough.
        $freeText = ([Math]::Floor($freeBytes / 1GB * 10) / 10).ToString('0.0', [Globalization.CultureInfo]::InvariantCulture)
        return @{ Code = 1; Text = ('failed; C: has ' + $freeText + ' GiB free, and the driver''s install needs ' + $gpuNeededGiB + ' GiB; nothing was downloaded') }
    }

    New-Item -ItemType Directory -Path $workDir -Force | Out-Null
    try {
        return (Install-AgentspaceGpuDriver)
    } finally {
        $kept = (Remove-AgentspaceGpuWork).Why
        if ($kept -ne '') { Write-AgentspaceWarning ($workDir + ' could not be removed: ' + $kept + '; the next install tries again') }
    }
}

if ($action -ceq 'check') {
    $code = 10
    try {
        Set-AgentspaceErrorMode
        if (@(Get-AgentspaceNvidiaDevices).Count -eq 0) {
            if ($asked -ne '') {
                $line = 'failed; this host has no NVIDIA device, and an ' + $asked + ' was asked'
            } else {
                $line = 'passed; this host has no NVIDIA device'
                $code = 0
            }
        } elseif (Test-AgentspaceRestartDue) {
            $line = 'failed; a restart is still needed, which an install in this boot asked for'
        } elseif (Test-AgentspaceInstallRunning) {
            $line = 'failed; an install is still running on this host'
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
    Set-AgentspaceErrorMode
    # Never closed here: the end of this process, however it comes, is what releases it.
    $installLock = Open-AgentspaceInstallLock
    if ($null -eq $installLock) {
        $result = @{ Code = 1; Text = 'failed; another install is running on this host, so this one did nothing' }
    } else {
        $wanted = $asked
        if ($wanted -eq '') { $wanted = 'any GPU' }
        Write-AgentspaceLog $logPath ('Install started, for ' + $wanted)
        $result = Get-AgentspaceInstallAnswer
    }
} catch {
    $result = @{ Code = 1; Text = ('failed; ' + (Format-AgentspaceOneLine $_.Exception.Message)) }
}
if ($result.Code -eq 3010) {
    try {
        [IO.File]::WriteAllText($restartPath, ([string](Get-AgentspaceUnixNow) + "`n"))
    } catch {
        Write-AgentspaceLog $logPath ('Warning: ' + $restartPath + ' could not be written')
        Write-AgentspaceError ($scriptName + ': warning: ' + $restartPath + ' could not be written, so neither -Check nor the next -Install will know that a restart is still needed')
    }
}
Write-AgentspaceLog $logPath ('GPU install: ' + $result.Text)
[Console]::Out.WriteLine('GPU install: ' + $result.Text)
exit $result.Code
