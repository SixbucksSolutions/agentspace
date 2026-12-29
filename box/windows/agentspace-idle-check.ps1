# agentspace-idle-check.ps1: the idle check of a Windows host (D11, D57, D78, D96; D153 F14, D156 T8),
# run as SYSTEM every 5 minutes by the scheduled task \agentspace\agentspace-idle, under PowerShell 7.
# RFC 2119 keywords; the capitals are load-bearing.
#
# Its rules, its lines and the order of its rules are the Linux check's (docs/operator.md, The idle
# check and the lease horizon); only what it measures differs (docs/operator.md, Windows hosts, The
# idle check on a Windows host). Each run decides once, writes one line to its stdout and to
# C:\ProgramData\agentspace\idle.log with the time in UTC, and either does nothing more or powers
# the host off with shutdown.exe /s /t 0, which stops the instance.
#
# The proof stop (F14, replacing D11's IDLE_MINUTES rule, which an SSH session or CPU work held off):
# the host powers off when its newest proof of life (F11) is 60 minutes old. The window is a fixed 60
# minutes, with no setting (T8). The proof is the newest of:
#   1. The last write time of the proof file, C:\ProgramData\agentspace\alive (F12), when it is a
#      file: the boot task's stamp, the install's at every sync and every agentspace-touch.
#   2. The newest transcript line of any Claude Code session of the login user agent: the latest
#      "timestamp":"<t>" in any *.jsonl under <agent's profile>\.claude\projects, subagents'
#      included, of any origin, in a file written in the last 65 minutes, by the time the file itself
#      gives: the folder's listing keeps an old one while a writer holds the file. A time more than 5 minutes
#      after now is not proof, and one up to 5 minutes after now counts as now. A user or a folder
#      that is not there is no transcript proof. A folder that exists but cannot be read, or a file
#      that cannot be, counts as proof now and, on every check that counts it, writes "Proof unreadable:
#      <what>" to stderr and to idle.log (stderr alone does not reach idle.log, and a folder that
#      stays unreadable would hold the host up unseen until the horizon stop or CloudWatch's 24
#      hours): the host MUST NOT stop on a guess (D122). Under the test seam it writes no log.
#   3. This boot's start: the time of this boot's first check, kept in last-active in the state
#      folder, which counts only when written this boot, so a host just started is never stopped for
#      want of proof (F11), even where the boot task's stamp failed.
# An SSH or Session Manager session and CPU work no longer hold the proof stop off (T8); a patch run
# under way does. The horizon stop is as it was (D57): a session or a patch run holds it off.
#
# A look that fails is no answer (D122): it counts as a session, as a patch run or as proof now, whichever it looked for,
# and writes "Sessions unreadable: <what>", "Patch run unreadable: <what>" or "Proof unreadable: <what>" to stderr and to
# idle.log. Only Windows' own word that there is none counts as none.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams): AGENTSPACE_IDLE_STATE,
# AGENTSPACE_IDLE_CONF and AGENTSPACE_IDLE_FACTS, set together or not at all. Set, they name the
# state folder, the settings file and a JSON file holding every probe, among them the paths of the
# proof file (alive_file) and of the projects folder (projects); the check then starts no program,
# writes no log, and in place of shutdown.exe writes poweroff in the state folder. No
# task, script or file the install puts on a host sets any of them.

$ErrorActionPreference = 'Stop'
$scriptName = 'agentspace-idle-check'
$seamNames = @('AGENTSPACE_IDLE_STATE', 'AGENTSPACE_IDLE_CONF', 'AGENTSPACE_IDLE_FACTS')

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

# The file's last write as Unix seconds, or $null when it is not a file.
function Get-AgentspaceWriteTime([string]$FilePath) {
    if (-not (Test-Path -LiteralPath $FilePath -PathType Leaf)) { return $null }
    $fileItem = Get-Item -LiteralPath $FilePath -Force
    return [DateTimeOffset]::new($fileItem.LastWriteTimeUtc).ToUnixTimeSeconds()
}

# A state file counts only when it was written this boot (N7): one last written before this boot's
# start is read as missing, as /run is cleared at a Linux host's boot.
function Test-AgentspaceThisBoot([string]$FilePath, [long]$BootSeconds) {
    try {
        $written = Get-AgentspaceWriteTime $FilePath
    } catch {
        return $false
    }
    if ($null -eq $written) { return $false }
    return ($written -ge $BootSeconds)
}

# The first line of a state file as text, when the file was written this boot; $null otherwise.
function Read-AgentspaceStateLine([string]$FilePath, [long]$BootSeconds) {
    if (-not (Test-AgentspaceThisBoot $FilePath $BootSeconds)) { return $null }
    try {
        $text = [IO.File]::ReadAllText($FilePath)
    } catch {
        return $null
    }
    $lf = $text.IndexOf("`n")
    if ($lf -ge 0) { $text = $text.Substring(0, $lf) }
    return $text
}

function Test-AgentspaceDigits([string]$Text, [int]$MaxDigits) {
    return ($Text -cmatch ('^[0-9]{1,' + $MaxDigits + '}$'))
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

# Asks a question whose answer may be that there is none, which a cmdlet says by an error of the category ObjectNotFound.
# Any other error is no answer, and is thrown. So is that of a cmdlet that is not there, whose category is the same.
# agentspace-idle-check.ps1, agentspace-patch.ps1 and agentspace-desktop-setup.ps1 hold the same function, and agentspace-dcv.ps1
# does as Get-AgentspaceHostAnswer.
function Get-AgentspaceAnswer([scriptblock]$Question) {
    try {
        & $Question
    } catch {
        if ($_.Exception -is [Management.Automation.CommandNotFoundException] -or $_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
    }
}

# The host's own sessions: the count of established SSH connections, whose local port is 22, in either family; each
# Session Manager worker, whether it owns the client end of an established connection to sshd at [::1]:22 or 127.0.0.1:22,
# and its children's names; and, in Unreadable, each look that failed. The workers are not looked at once SSH cannot be.
function Get-AgentspaceSessions {
    $found = @{ Ssh = 0; Workers = @(); Unreadable = @() }
    try {
        $found.Ssh = @(Get-AgentspaceAnswer { Get-NetTCPConnection -State Established -LocalPort 22 -ErrorAction Stop }).Count
    } catch {
        $found.Unreadable += 'the SSH sessions could not be listed'
        return $found
    }
    try {
        $processes = @(Get-AgentspaceAnswer { Get-Process -Name 'ssm-session-worker' -ErrorAction Stop })
    } catch {
        $found.Unreadable += 'the Session Manager workers could not be listed'
        return $found
    }
    foreach ($process in $processes) {
        $worker = @{ ToSshd = $false; Children = @() }
        try {
            $ends = @(Get-AgentspaceAnswer { Get-NetTCPConnection -State Established -RemotePort 22 -OwningProcess $process.Id -ErrorAction Stop })
            $worker.ToSshd = @($ends | Where-Object { $_.RemoteAddress -eq '::1' -or $_.RemoteAddress -eq '127.0.0.1' }).Count -gt 0
        } catch {
            $found.Unreadable += 'the Session Manager sessions could not be listed'
        }
        try {
            $worker.Children = @(Get-CimInstance -ClassName Win32_Process -Filter ('ParentProcessId=' + $process.Id) -ErrorAction Stop | Where-Object { $null -eq $_.CreationDate -or $_.CreationDate -ge $process.StartTime } | ForEach-Object { [string]$_.Name })
        } catch {
            $found.Unreadable += 'a Session Manager worker''s programs could not be listed'
        }
        $found.Workers += $worker
    }
    return $found
}

# Whether the patch task runs. A task that is not registered does not.
function Test-AgentspacePatching {
    $task = Get-AgentspaceAnswer { Get-ScheduledTask -TaskPath '\agentspace\' -TaskName 'agentspace-patch' -ErrorAction Stop }
    return ($null -ne $task -and [string]$task.State -eq 'Running')
}

# The projects folder of the login user agent, or $null when there is no such user or it has no profile yet. The profile
# folder is read from the profile list, as install.ps1 does, and never assumed to be C:\Users\agent.
function Get-AgentspaceProjectsPath {
    try {
        $agentSid = (New-Object System.Security.Principal.NTAccount('agent')).Translate([System.Security.Principal.SecurityIdentifier]).Value
    } catch {
        if ($_.Exception.GetBaseException() -is [System.Security.Principal.IdentityNotMappedException]) { return $null }
        throw
    }
    $profileKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\' + $agentSid
    # The key as a whole, since a value that it lacks is told as an error of another kind than a key that is not there.
    $entry = Get-AgentspaceAnswer { Get-Item -LiteralPath $profileKey -ErrorAction Stop }
    if ($null -eq $entry -or [string]::IsNullOrEmpty($entry.GetValue('ProfileImagePath'))) { return $null }
    return (Join-Path $entry.GetValue('ProfileImagePath') '.claude\projects')
}

# The seam: every variable set, or none.
$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
if ($seamSet.Count -gt 0 -and $seamSet.Count -lt $seamNames.Count) {
    Write-AgentspaceError ($scriptName + ': ' + ($seamNames -join ', ') + ' are set together or not at all; nothing was done')
    exit 1
}
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The account guard (pin P13): without its seam it acts on the machine it runs on, so it runs only
# as SYSTEM (S-1-5-18), as its task runs it, and a run as anyone else, a test that left its seam
# unset among them, powers nothing off. It MUST stay the first statement after the seam's
# detection, with nothing before it that writes, makes, starts or logs anything.
if (-not $underSeam -and [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne 'S-1-5-18') {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as SYSTEM; nothing was done')
    exit 1
}

if ($underSeam) {
    $stateDir = $env:AGENTSPACE_IDLE_STATE
    $confPath = $env:AGENTSPACE_IDLE_CONF
    $factsPath = $env:AGENTSPACE_IDLE_FACTS
    $logPath = $null
} else {
    $stateDir = 'C:\ProgramData\agentspace'
    $confPath = 'C:\ProgramData\agentspace\idle.conf'
    $factsPath = $null
    $logPath = 'C:\ProgramData\agentspace\idle.log'
}

# The facts: the seam's file, read before anything is written, or the host's own probes.
$facts = $null
if ($underSeam) {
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
        foreach ($need in @('boot', 'ssh_connections', 'workers', 'patch_running', 'alive_file', 'projects')) {
            if ($members -notcontains $need) { $factsBad = $true }
        }
    }
    if (-not $factsBad) {
        $factBoot = ConvertTo-AgentspaceLong $facts.boot
        $factSsh = ConvertTo-AgentspaceLong $facts.ssh_connections
        if ($null -eq $factBoot -or $null -eq $factSsh) { $factsBad = $true }
        if (-not ($facts.patch_running -is [bool])) { $factsBad = $true }
        # The two paths: a non-empty string each. A file or folder that is not there is a fact the
        # test makes by naming a path with nothing at it.
        if (-not ($facts.alive_file -is [string]) -or [string]::IsNullOrEmpty($facts.alive_file)) { $factsBad = $true }
        if (-not ($facts.projects -is [string]) -or [string]::IsNullOrEmpty($facts.projects)) { $factsBad = $true }
        $factWorkers = @()
        if ($null -ne $facts.workers) {
            foreach ($w in @($facts.workers)) {
                if ($null -eq $w -or -not ($w -is [System.Management.Automation.PSCustomObject])) { $factsBad = $true; continue }
                $toSshd = $w.sshd_connection
                if (-not ($toSshd -is [bool])) { $factsBad = $true; continue }
                $childNames = @()
                if ($null -ne $w.children) { $childNames = @($w.children | ForEach-Object { [string]$_ }) }
                $factWorkers += , @{ ToSshd = $toSshd; Children = $childNames }
            }
        }
    }
    if ($factsBad) {
        Write-AgentspaceError ($scriptName + ': ' + $factsPath + ' cannot be read as the test''s facts; nothing was done')
        exit 1
    }
    $bootSeconds = $factBoot
    $aliveFile = [string]$facts.alive_file
    $projectsPath = [string]$facts.projects
    $sshCount = $factSsh
    $workers = $factWorkers
    $patchRunning = [bool]$facts.patch_running
    # The looks that failed, which a test names only when there is one.
    $unreadable = @{ Sessions = @($facts.sessions_unreadable | Where-Object { $_ }); Patch = [string]$facts.patch_unreadable; Proof = [string]$facts.proof_unreadable }
}

# The host's own probes.
if (-not $underSeam) {
    # WMI can be off. Windows' own count of the time since its start then gives the same.
    try {
        $bootTime = (Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop).LastBootUpTime
    } catch {
        $bootTime = [DateTime]::UtcNow.AddMilliseconds(-[Environment]::TickCount64)
    }
    $bootSeconds = [DateTimeOffset]::new($bootTime.ToUniversalTime()).ToUnixTimeSeconds()

    $sessions = Get-AgentspaceSessions
    $sshCount = $sessions.Ssh
    $workers = $sessions.Workers
    $unreadable = @{ Sessions = $sessions.Unreadable; Patch = ''; Proof = '' }

    $aliveFile = 'C:\ProgramData\agentspace\alive'
    $projectsPath = $null
    try { $projectsPath = Get-AgentspaceProjectsPath } catch { $unreadable.Proof = 'the login user''s profile folder could not be read' }

    $patchRunning = $false
    try { $patchRunning = Test-AgentspacePatching } catch { $unreadable.Patch = 'the patch task could not be read' }
}

# The settings: read as text, never run. Only HORIZON_GRACE_MINUTES is read (D156 T8); a missing file or
# setting takes the default, 15. IDLE_MINUTES and BUSY_CPU_SECONDS, which a host synced before T8 may
# still hold, are not read.
$graceText = '15'
$confLines = $null
try {
    if (Test-Path -LiteralPath $confPath -PathType Leaf) {
        $confLines = [IO.File]::ReadAllText($confPath) -split "`n"
    }
} catch {
    $confLines = $null
}
if ($null -ne $confLines) {
    foreach ($confLine in $confLines) {
        $line = $confLine
        if ($line.EndsWith("`r")) { $line = $line.Substring(0, $line.Length - 1) }
        if ($line.StartsWith('#')) { continue }
        $eq = $line.IndexOf('=')
        if ($eq -lt 1) { continue }
        $name = $line.Substring(0, $eq)
        $value = $line.Substring($eq + 1)
        if ($name -ceq 'HORIZON_GRACE_MINUTES') { $graceText = $value }
    }
}

if (-not (Test-Path -LiteralPath $stateDir -PathType Container)) {
    New-Item -ItemType Directory -Path $stateDir -Force | Out-Null
}
$lastActivePath = Join-Path $stateDir 'last-active'
$horizonPath = Join-Path $stateDir 'lease-horizon'
$now = Get-AgentspaceUnixNow

# This boot's start: the first run's time each boot, recorded once. A record that is not 1 to 15 digits,
# or was not written this boot, is made again.
$lastActiveText = Read-AgentspaceStateLine $lastActivePath $bootSeconds
if (-not (Test-AgentspaceDigits $lastActiveText 15)) {
    [IO.File]::WriteAllText($lastActivePath, ([string]$now + "`n"))
    $bootStart = $now
} else {
    $bootStart = [long]::Parse($lastActiveText, [Globalization.CultureInfo]::InvariantCulture)
}
if ($bootStart -gt $now) { $bootStart = $now }

# 1. A session: SSH first, then a Session Manager worker that holds sshd or runs a child other than
# conhost.exe (D78). A session holds the horizon stop off, and no longer the proof stop (T8).
$session = ''
if ($sshCount -gt 0) {
    $session = 'SSH session open'
} else {
    foreach ($worker in $workers) {
        $hasChild = $false
        foreach ($childName in $worker.Children) {
            if (-not [string]::Equals($childName, 'conhost.exe', [StringComparison]::OrdinalIgnoreCase)) { $hasChild = $true }
        }
        if ($worker.ToSshd -or $hasChild) {
            $session = 'Session Manager session open'
            break
        }
    }
}

# Says that a look failed, on stderr and in idle.log, since stderr does not reach idle.log and a look that keeps failing
# would hold the host up unseen. Under the test seam $logPath is empty and the log is not written.
function Write-AgentspaceUnreadable([string]$What, [string]$Of = 'Proof') {
    $line = $Of + ' unreadable: ' + $What
    Write-AgentspaceError $line
    Write-AgentspaceLog $logPath $line
}

if ($session -eq '' -and $unreadable.Sessions.Count -gt 0) {
    foreach ($what in $unreadable.Sessions) { Write-AgentspaceUnreadable $what 'Sessions' }
    $session = 'Sessions unreadable'
}
if (-not $patchRunning -and $unreadable.Patch -ne '') {
    Write-AgentspaceUnreadable $unreadable.Patch 'Patch run'
    $patchRunning = $true
}

function Invoke-AgentspacePowerOff {
    if ($underSeam) {
        [IO.File]::WriteAllText((Join-Path $stateDir 'poweroff'), ([string](Get-AgentspaceUnixNow) + "`n"))
    } else {
        # By its full path, never by name (pin P13): a SYSTEM task's PATH is the machine's.
        # It needs no /f: on a GPU host, with agent signed in and a window open that refused to close, the host powered off
        # 16 seconds later (2026-12-29, #0672).
        & 'C:\Windows\System32\shutdown.exe' /s /t 0
        if ($LASTEXITCODE -ne 0) { Write-AgentspaceLog $logPath ('Windows refused the power-off: shutdown.exe exited ' + $LASTEXITCODE) }
    }
}

function Write-AgentspaceDecision([string]$Text) {
    [Console]::Out.WriteLine($Text)
    Write-AgentspaceLog $logPath $Text
}

# 2. A patch run under way holds both stops off (T8).
if ($patchRunning) {
    Write-AgentspaceDecision 'Active: Patching'
    exit 0
}

# 3. The horizon rule (D57): the first line of the horizon file, 1 to 15 decimal digits and
# nothing else, written this boot. Anything else is no horizon, ignored without a word.
if ($session -eq '') {
    $horizonText = $null
    try {
        if (Test-AgentspaceThisBoot $horizonPath $bootSeconds) {
            $horizonBytes = [IO.File]::ReadAllBytes($horizonPath)
            $firstLength = [Array]::IndexOf($horizonBytes, [byte]10)
            if ($firstLength -lt 0) { $firstLength = $horizonBytes.Length }
            $digitsOnly = ($firstLength -ge 1 -and $firstLength -le 15)
            for ($i = 0; $digitsOnly -and $i -lt $firstLength; $i++) {
                if ($horizonBytes[$i] -lt 48 -or $horizonBytes[$i] -gt 57) { $digitsOnly = $false }
            }
            if ($digitsOnly) { $horizonText = [Text.Encoding]::ASCII.GetString($horizonBytes, 0, $firstLength) }
        }
    } catch {
        $horizonText = $null
    }
    if ($null -ne $horizonText) {
        $grace = $graceText
        if (-not (Test-AgentspaceDigits $grace 6)) {
            Write-AgentspaceError ('Invalid HORIZON_GRACE_MINUTES in ' + $confPath + '; using 15')
            $grace = '15'
        }
        $graceMinutes = [long]::Parse($grace, [Globalization.CultureInfo]::InvariantCulture)
        $horizon = [long]::Parse($horizonText, [Globalization.CultureInfo]::InvariantCulture)
        if ([decimal]$now -ge ([decimal]$horizon + [decimal]$graceMinutes * 60)) {
            try {
                $local = [DateTimeOffset]::FromUnixTimeSeconds($horizon).ToLocalTime()
                $invariant = [Globalization.CultureInfo]::InvariantCulture
                $horizonTime = $local.ToString('h:mm', $invariant) + $local.ToString('tt', $invariant).ToLowerInvariant()
            } catch {
                $horizonTime = '@' + $horizon
            }
            Write-AgentspaceDecision ('Past lease horizon ' + $horizonTime + ' plus ' + $graceMinutes + ' min with no session; powering off')
            Invoke-AgentspacePowerOff
            exit 0
        }
    }
}

# 4. The proof stop (D153 F14; T8): the newest of this boot's start, the proof file and the
# transcripts.
$proof = $bootStart

# The proof file's time. A time more than 5 minutes after now is not proof; one up to 5 minutes after
# counts as now.
$aliveWritten = $null
try { $aliveWritten = Get-AgentspaceWriteTime $aliveFile } catch { $unreadable.Proof = 'the proof file''s time could not be read' }
if ($null -ne $aliveWritten -and $aliveWritten -le ($now + 300)) {
    if ($aliveWritten -gt $now) { $aliveWritten = $now }
    if ($aliveWritten -gt $proof) { $proof = $aliveWritten }
}

# The newest transcript line. A projects folder that is not there is no transcript proof; one that
# is there and cannot be read, or a file in the window that cannot be, is proof now.
$timestampPattern = [regex]::new('"timestamp":"([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,9})?Z"')
function Get-AgentspaceTranscriptProof([string]$ProjectsPath, [long]$NowSeconds) {
    if ([string]::IsNullOrEmpty($ProjectsPath)) { return $null }
    if (-not (Test-Path -LiteralPath $ProjectsPath)) { return $null }
    if (-not (Test-Path -LiteralPath $ProjectsPath -PathType Container)) {
        return @{ Unreadable = 'the Claude projects folder cannot be read as a folder' }
    }
    $newest = $null
    try {
        $files = @(Get-ChildItem -LiteralPath $ProjectsPath -Recurse -File -Force -Filter '*.jsonl' -ErrorAction Stop)
    } catch {
        return @{ Unreadable = 'the transcripts under the Claude projects folder could not be listed' }
    }
    $earliest = $NowSeconds - 3900
    foreach ($file in $files) {
        try {
            # The file's own time: the listing's stays old while a writer holds the file open (#0553).
            $written = [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($file.FullName)).ToUnixTimeSeconds()
            if ($written -lt $earliest) { continue }
            $stream = [IO.FileStream]::new($file.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
            try {
                $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8)
                $text = $reader.ReadToEnd()
            } finally {
                $stream.Dispose()
            }
        } catch {
            return @{ Unreadable = 'a transcript under the Claude projects folder could not be read' }
        }
        foreach ($match in $timestampPattern.Matches($text)) {
            $parsed = [DateTime]::MinValue
            if (-not [DateTime]::TryParseExact($match.Groups[1].Value, "yyyy-MM-dd'T'HH:mm:ss", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal, [ref]$parsed)) { continue }
            $seconds = [DateTimeOffset]::new($parsed).ToUnixTimeSeconds()
            if ($seconds -gt ($NowSeconds + 300)) { continue }
            if ($seconds -gt $NowSeconds) { $seconds = $NowSeconds }
            if ($null -eq $newest -or $seconds -gt $newest) { $newest = $seconds }
        }
    }
    return @{ Newest = $newest }
}
if ($unreadable.Proof -ne '') {
    Write-AgentspaceUnreadable $unreadable.Proof
    $proof = $now
}
$transcriptProof = Get-AgentspaceTranscriptProof $projectsPath $now
if ($null -ne $transcriptProof) {
    if ($transcriptProof.ContainsKey('Unreadable')) {
        Write-AgentspaceUnreadable $transcriptProof.Unreadable
        $proof = $now
    } elseif ($null -ne $transcriptProof.Newest -and $transcriptProof.Newest -gt $proof) {
        $proof = $transcriptProof.Newest
    }
}

$age = $now - $proof
if ($age -lt 0) { $age = 0 }
$minutes = [long][Math]::Floor($age / 60)
if ($age -ge 3600) {
    Write-AgentspaceDecision ('No proof of life for ' + $minutes + ' min (limit 60); powering off')
    Invoke-AgentspacePowerOff
} else {
    Write-AgentspaceDecision ('Proof of life ' + $minutes + ' min ago (limit 60)')
}
exit 0
