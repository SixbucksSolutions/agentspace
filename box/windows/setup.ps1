# setup.ps1: sets a Windows host up in one go, brings it up to date or gives it its tools, its steps side by side
# (D244 B5, D245 P2 and P3; #0649, #0652), the counterpart of box/setup.sh. Run as agent, elevated, from the unpacked
# archive, which holds install.ps1, bootstrap.ps1, every other file they take, and `steps`, the names of the steps to
# run (docs/operator.md, Windows hosts, What setup.ps1 does):
#   powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <folder>\setup.ps1
# It is written in Windows PowerShell 5.1's syntax and runs under 5.1 to its end, since it starts before
# PowerShell 7 is there. RFC 2119 keywords; the capitals are load-bearing.
#
# It prints lines that begin `agentspace-setup: ` on stdout and no other; docs/operator.md, What
# setup.ps1 does, gives their form. Everything else goes to stderr. The exit code is
# 0 after `finished`, 1 after `failed` or for an argument it does not know, and 4 after `lost`.
#
# - The work does not hang on the connection. This command is a follower: it starts the worker, `setup.ps1 -Run`,
#   through WMI, so that it is no child of the ssh session, and then only follows what that writes. A connection that
#   ends takes the follower alone with it.
# - The worker holds run.lock, shared with nobody, from its start to its end, and Windows gives it back however the
#   worker ends. So two never work at the same time, and a file left by an earlier boot is not read as a run.
# - A follower that finds a worker with the same files follows it from its first line. With other files it says
#   `waiting` once, waits until that one has ended, then starts its own. `steps` is one of the files, so a run of other
#   steps is never joined.
# - `steps` is one line, with one space between two names. The steps it names run, in the order of the table below,
#   and a need or an order on one that it does not name counts for nothing.
# - The folder of an archive is `<home>\.agentspace-setup-<10 characters>`. The worker removes its own before its last
#   line, and a follower that followed another folder's run removes its own at the end. A worker also removes what
#   earlier connections left in the home, once it is more than 2 hours old: a younger folder may be a waiting
#   follower's. A removal that fails is no failure. A folder of any other name is left.
# - A worker works for 90 minutes at most. Then the first step still at work is said to have failed, and `limit` tells
#   the next worker which steps it has to wait for, and whose folder it removes after that.
# - The state is in C:\ProgramData\agentspace\setup: `run.lock`; `archive`, the SHA-256 over every file's name and
#   bytes; `folder`, the folder of the last run; `events`, the lines without their prefix; `output`, what the steps
#   print, each step's in one piece once it has ended; `limit`, which only a run that ended at its limit leaves. Each
#   worker sets `events` and `output` aside and makes new ones, so a follower that has them open reads its own
#   run's to the end. `events` is open for writing for as long as its worker runs, which tells it from one that an
#   earlier run left.
# - A warning of this script's own is in `output` as well, since the laptop prints that and no `warning` line.
# - Seconds are whole ones of a stopwatch, never of the clock. The clock's times are in `output` alone.
# - Nothing here MAY end a process. Every step can be run again.
#
# The test seam (docs/operator.md, Windows hosts, The tests' seams): AGENTSPACE_SETUP_STATE, a folder that takes the
# place of C:\ProgramData\agentspace\setup. Set, the account guard is passed over and the home is USERPROFILE's, and
# nothing else changes: the scripts that run are those beside this one. No task, script or file the install puts on a
# host sets it.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$scriptName = 'setup'
$seamNames = @('AGENTSPACE_SETUP_STATE')
$powershell51Path = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
$pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
$cmdPath = 'C:\Windows\System32\cmd.exe'
$linePrefix = 'agentspace-setup: '
# How long the patch step waits, and how long a follower waits for the worker it started to begin, in seconds.
$patchLimitSeconds = 1800
$workerStartSeconds = 60
# How long a worker works, and how long it waits for the lock, in seconds. Past the first the run has failed and the
# worker ends, so the next start finds a free lock and goes on: a step that hangs MUST NOT hold a host until somebody
# restarts it. The second is longer than a worker waits for the steps that an earlier one left.
$workLimitSeconds = 5400
$lockLimitSeconds = 600

function Write-AgentspaceError([string]$Text) {
    [Console]::Error.WriteLine($Text)
}

# Whether an account name is the host's own user agent (pin P17): the local machine's account,
# <computer name>\agent, the computer name read from the process, compared whole and
# case-insensitively, as Windows compares account names. A domain's agent, or any other \agent, is
# not it. It MUST stay pure, since the account guard calls it.
function Test-AgentspaceHostAgent([string]$AccountName) {
    [string]::Equals($AccountName, ([Environment]::MachineName + '\agent'), [StringComparison]::OrdinalIgnoreCase)
}

$seamSet = @($seamNames | Where-Object { -not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($_)) })
$underSeam = ($seamSet.Count -eq $seamNames.Count)

# The account guard (pin P13): without its seam it changes the machine it runs on, so it runs only as the host's user
# agent, and a run as anyone else changes nothing. It MUST stay the first statement after the seam's detection, with
# nothing before it that writes, makes, starts or logs anything.
if (-not $underSeam -and -not (Test-AgentspaceHostAgent ([System.Security.Principal.WindowsIdentity]::GetCurrent().Name))) {
    Write-AgentspaceError ($scriptName + ': without its test seam it runs only as agent; nothing was done')
    exit 1
}

# The arguments: none for the follower, which a person or the laptop starts. `-Run` is the worker's, which the follower
# gives the last run it knows of, or 0, and the SHA-256 of the files.
$known = ''
$archive = ''
if ($args.Count -gt 0) {
    if ([string]$args[0] -ne '-Run' -or @(1, 3) -notcontains $args.Count -or ($args.Count -eq 3 -and ([string]$args[1] -notmatch '^[0-9]{1,20}$' -or [string]$args[2] -cnotmatch '^[0-9a-f]{64}$'))) {
        Write-AgentspaceError 'setup.ps1: It takes no argument, and -Run is for its own use; nothing was done'
        exit 1
    }
    if ($args.Count -eq 3) {
        $known = [string]$args[1]
        $archive = [string]$args[2]
    }
}

$stateFolder = 'C:\ProgramData\agentspace\setup'
if ($underSeam) { $stateFolder = [IO.Path]::GetFullPath($env:AGENTSPACE_SETUP_STATE) }
$lockPath = Join-Path $stateFolder 'run.lock'
$archivePath = Join-Path $stateFolder 'archive'
$folderPath = Join-Path $stateFolder 'folder'
$eventsPath = Join-Path $stateFolder 'events'
$outputPath = Join-Path $stateFolder 'output'
# Why a worker ended before it said `begun`: it has no stderr that anyone reads.
$errorPath = Join-Path $stateFolder 'error'
# What a run that ended at its limit left at work: its folder, then the print file of each step.
$limitPath = Join-Path $stateFolder 'limit'
# install.ps1's warnings file, in the folder that holds this one.
$installWarnings = Join-Path (Split-Path -Parent $stateFolder) 'install-warnings'
# The home of the user this runs as. Under the test seam it is the variable's, so no test reaches a real home.
$homeFolder = [Environment]::GetFolderPath('UserProfile')
if ($underSeam) { $homeFolder = [string]$env:USERPROFILE }

# --- What the follower and the worker both read ------------------------------------------------------------------------

# Opens a file to read it and lets every other program do what it likes with it meanwhile, a rename or a removal too.
function Open-AgentspaceShared([string]$Path) {
    return (New-Object System.IO.FileStream($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete'))
}

# Whether a program has the file open in a way that Share does not allow. A file that is not there is open to nobody.
function Test-AgentspaceHeld([string]$Path, [IO.FileShare]$Share) {
    try {
        (New-Object System.IO.FileStream($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, $Share)).Dispose()
        return $false
    } catch {
        $cause = $_.Exception.GetBaseException()
        if ($cause -is [System.IO.FileNotFoundException] -or $cause -is [System.IO.DirectoryNotFoundException]) { return $false }
        if ($cause -is [System.IO.IOException]) { return $true }
        throw
    }
}

# Whether a worker holds the lock. A look MUST share the file, so that two looks at the same moment do not find each
# other; the worker shares it with nobody.
function Test-AgentspaceLocked { return (Test-AgentspaceHeld $lockPath ([IO.FileShare]'ReadWrite, Delete')) }

# The number of the run whose lines a file holds, from its first line, and '' when it holds none or is not there. A file
# that cannot be opened at this moment is tried again for 10 seconds and then an error: read as holding none, the last
# run's lines would be taken for a new run's at the next look.
function Get-AgentspaceRunNumber([string]$Path) {
    for ($i = 0; $true; $i++) {
        $stream = $null
        try {
            $stream = Open-AgentspaceShared $Path
            $bytes = New-Object byte[] 64
            $count = $stream.Read($bytes, 0, $bytes.Length)
            if ([Text.Encoding]::ASCII.GetString($bytes, 0, $count) -cmatch '\Abegun ([0-9]{1,20})\n') { return $Matches[1] }
            return ''
        } catch {
            $cause = $_.Exception.GetBaseException()
            if ($cause -is [System.IO.FileNotFoundException] -or $cause -is [System.IO.DirectoryNotFoundException]) { return '' }
            if ($i -ge 100) { throw }
        } finally {
            if ($null -ne $stream) { $stream.Dispose() }
        }
        Start-Sleep -Milliseconds 100
    }
}

# Whether the run of that number is still at work.
function Test-AgentspaceUnderWay([string]$Number) {
    return ((Test-AgentspaceLocked) -and (Get-AgentspaceRunNumber $eventsPath) -ceq $Number)
}

function ConvertTo-AgentspaceHex([byte[]]$Bytes) {
    return [BitConverter]::ToString($Bytes).Replace('-', '').ToLowerInvariant()
}

# The SHA-256 that says which files these are: over one line for each file of the folder, its own SHA-256 and its name,
# in the order of their names.
function Get-AgentspaceArchive([string]$Folder) {
    $root = $Folder.TrimEnd('\', '/')
    [string[]]$names = @([IO.Directory]::GetFiles($root, '*', [IO.SearchOption]::AllDirectories) | ForEach-Object { $_.Substring($root.Length + 1) })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $lines = New-Object System.Text.StringBuilder
    foreach ($name in $names) {
        $sum = ConvertTo-AgentspaceHex ($sha.ComputeHash([IO.File]::ReadAllBytes((Join-Path $root $name))))
        [void]$lines.Append($sum + ' ' + $name + "`n")
    }
    return (ConvertTo-AgentspaceHex ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($lines.ToString()))))
}

# The names in the archive's `steps`. A file that is not in its form ends on an error that says why, in the words of
# box/setup.sh.
function Get-AgentspaceNamedSteps {
    $path = Join-Path $PSScriptRoot 'steps'
    if (-not [IO.File]::Exists($path)) { throw 'the archive has no steps' }
    $line = [IO.File]::ReadAllText($path)
    if ($line -cnotmatch '\A[a-z0-9-]+( [a-z0-9-]+)*\n\z') { throw 'the archive''s steps are not one line of names' }
    $seen = @()
    foreach ($name in $line.TrimEnd([char]10).Split([char]32)) {
        if (@($steps | ForEach-Object { $_.Name }) -cnotcontains $name) { throw ('the step ''' + $name + ''' is not one this host knows') }
        if ($seen -ccontains $name) { throw ('the step ''' + $name + ''' is named twice') }
        $seen += $name
    }
    return $seen
}

# One text as one line: no control character, and no longer than 2,000 characters.
function Format-AgentspaceLine([string]$Text) {
    $line = ($Text -replace '[\x00-\x1f\x7f]+', ' ').Trim()
    if ($line.Length -gt 2000) { $line = $line.Substring(0, 2000) }
    return $line
}

# Removes the folder of an unpacked archive, told by its name and its place, and no other. What cannot be removed
# within 2 seconds, as a file that some program still has open, is left for a later worker.
function Remove-AgentspaceFolder([string]$Folder) {
    if ([IO.Path]::GetFileName($Folder) -cnotmatch '\A\.agentspace-setup-[a-z0-9]{10}\z' -or [IO.Path]::GetDirectoryName($Folder) -ne $homeFolder.TrimEnd('\')) { return }
    for ($i = 0; $i -lt 20 -and [IO.Directory]::Exists($Folder); $i++) {
        if ($i -gt 0) { Start-Sleep -Milliseconds 100 }
        try { [IO.Directory]::Delete($Folder, $true) } catch { }
    }
}

# --- The follower ------------------------------------------------------------------------------------------------------

# Starts the worker through WMI's Win32_Process.Create, so that sshd, which ends what a session started, does not reach
# it. It runs as agent, elevated, with agent's own environment. Returns its process, held, so that its ID is not given
# again, or $null when it has ended already. Under the test seam WMI is given this process's whole environment, since
# one that is given takes the place of agent's.
function Start-AgentspaceWorker([string]$LastRun, [string]$Files) {
    if ($LastRun -eq '') { $LastRun = '0' }
    $create = @{
        CommandLine = '"' + $powershell51Path + '" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + $PSCommandPath + '" -Run ' + $LastRun + ' ' + $Files
        CurrentDirectory = [Environment]::GetFolderPath('UserProfile')
    }
    if ($create.CurrentDirectory -eq '') { $create.CurrentDirectory = $PSScriptRoot }
    if ($underSeam) {
        $env:AGENTSPACE_SETUP_STATE = $stateFolder
        $variables = @([Environment]::GetEnvironmentVariables().GetEnumerator() | ForEach-Object { [string]$_.Key + '=' + [string]$_.Value })
        $startupClass = Get-CimClass -Namespace 'root/cimv2' -ClassName 'Win32_ProcessStartup'
        $create['ProcessStartupInformation'] = New-CimInstance -CimClass $startupClass -ClientOnly -Property @{ EnvironmentVariables = [string[]]$variables }
    }
    $made = Invoke-CimMethod -Namespace 'root/cimv2' -ClassName 'Win32_Process' -MethodName 'Create' -Arguments $create
    if ($made.ReturnValue -ne 0) { throw ('WMI answered ' + $made.ReturnValue) }
    try {
        $process = [System.Diagnostics.Process]::GetProcessById([int]$made.ProcessId)
        [void]$process.Handle
        return $process
    } catch {
        return $null
    }
}

# Writes one of this script's lines to stdout, whole.
function Write-AgentspaceLine([string]$Text) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($linePrefix + $Text + "`n")
    $stdout.Write($bytes, 0, $bytes.Length)
    $stdout.Flush()
}

# Reads on from where a file was read to, and returns the bytes.
function Read-AgentspaceRest([System.IO.FileStream]$Stream) {
    $rest = New-Object System.IO.MemoryStream
    $Stream.CopyTo($rest)
    return , $rest.ToArray()
}

# Copies a run's lines to stdout and its output to stderr, from the first, until its last line. Returns the exit code,
# 0 or 1 by the last line and 4 when the run ended with none, or $null when the files are no longer that run's.
function Copy-AgentspaceRun([string]$Number) {
    $events = $null
    $output = $null
    try {
        try {
            $events = Open-AgentspaceShared $eventsPath
            $output = Open-AgentspaceShared $outputPath
        } catch {
            return $null
        }
        # Both are that run's when its number is still under the name now that both are open.
        if ((Get-AgentspaceRunNumber $eventsPath) -cne $Number) { return $null }
        $part = ''
        while ($true) {
            # Asked before the read, so a run that has ended is read once more, to its end. The lines are read before
            # the output, which the worker writes first, so what a step printed is not behind its last line.
            $going = Test-AgentspaceUnderWay $Number
            $part += [Text.Encoding]::UTF8.GetString((Read-AgentspaceRest $events))
            $said = Read-AgentspaceRest $output
            if ($said.Length -gt 0) {
                $stderr.Write($said, 0, $said.Length)
                $stderr.Flush()
            }
            # A line with no line feed yet is kept until the rest of it is there.
            $lines = $part.Split([char]10)
            $part = $lines[$lines.Length - 1]
            for ($i = 0; $i -lt $lines.Length - 1; $i++) {
                Write-AgentspaceLine $lines[$i]
                if ($lines[$i].StartsWith('finished ', [StringComparison]::Ordinal)) { return 0 }
                if ($lines[$i].StartsWith('failed ', [StringComparison]::Ordinal)) { return 1 }
            }
            if (-not $going) { return 4 }
            Start-Sleep -Milliseconds 200
        }
    } finally {
        if ($null -ne $events) { $events.Dispose() }
        if ($null -ne $output) { $output.Dispose() }
    }
}

# Finds the run to follow, or starts it, and follows it. Returns the exit code, 4 with its reason on stderr.
function Invoke-AgentspaceFollower {
    try {
        [void](Get-AgentspaceNamedSteps)
    } catch {
        Write-AgentspaceLine ('failed unpack 0 ' + (Format-AgentspaceLine $_.Exception.GetBaseException().Message))
        Remove-AgentspaceFolder $PSScriptRoot
        return 1
    }
    $files = Get-AgentspaceArchive $PSScriptRoot
    # The last run that is not to be followed: what `events` holds now, unless its worker is at work.
    $last = Get-AgentspaceRunNumber $eventsPath
    $worker = $null
    $since = $null
    $told = $false
    while ($true) {
        # In this order, each before the next: when the worker had ended, and then nothing holds the lock, a run that is
        # not in `events` after that never began.
        $ended = ($null -ne $since -and ($null -eq $worker -or $worker.HasExited))
        $locked = Test-AgentspaceLocked
        $open = Test-AgentspaceHeld $eventsPath ([IO.FileShare]'Read, Delete')
        $number = Get-AgentspaceRunNumber $eventsPath
        # It is that run's when Copy-AgentspaceRun, which looks after this, finds the number still there.
        $folder = ''
        try { $folder = [IO.File]::ReadAllText($folderPath).Trim() } catch { }
        if ($number -ne '' -and ($open -or $number -cne $last)) {
            $theirs = ''
            try { $theirs = [IO.File]::ReadAllText($archivePath).Trim() } catch { }
            if ($theirs -ceq $files) {
                $code = Copy-AgentspaceRun $number
                if ($null -ne $code) {
                    if ($code -eq 4) {
                        $why = ''
                        try { $why = [IO.File]::ReadAllText($errorPath).Trim() } catch { }
                        if ($why -eq '') { $why = 'as one that a restart or a kill ends does, or for the reason above' }
                        Write-AgentspaceError ('setup.ps1: The set-up ended before it was done: ' + $why)
                    }
                    # The folder of the run's own worker is the worker's: a step may still run from it.
                    if ($folder -ne '' -and $folder -ne $PSScriptRoot) { Remove-AgentspaceFolder $PSScriptRoot }
                    return $code
                }
            } elseif ($theirs -ne '' -and (Get-AgentspaceRunNumber $eventsPath) -ceq $number) {
                if (Test-AgentspaceUnderWay $number) {
                    if (-not $told) { Write-AgentspaceLine 'waiting' }
                    $told = $true
                    Write-AgentspaceError 'setup.ps1: Waiting for another set-up of this host to end'
                }
                while (Test-AgentspaceUnderWay $number) { Start-Sleep -Milliseconds 500 }
                $last = $number
                $worker = $null
                $since = $null
            }
        } elseif ($locked) {
            # A worker that has not said `begun` yet, or has just said its last line. What `events` holds is an earlier run's.
        } elseif ($null -eq $since) {
            # Also when a worker held the lock at an earlier look: it has just ended well, or it ended before it began.
            $since = [System.Diagnostics.Stopwatch]::StartNew()
            try {
                $worker = Start-AgentspaceWorker $last $files
            } catch {
                Write-AgentspaceError ('setup.ps1: The set-up could not be started: ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' '))
                Remove-AgentspaceFolder $PSScriptRoot
                return 4
            }
            continue
        } elseif ($ended) {
            $why = ''
            try { $why = [IO.File]::ReadAllText($errorPath).Trim() } catch { }
            if ($why -eq '') { $why = 'it left no reason' }
            Write-AgentspaceError ('setup.ps1: The set-up ended before it began its first step: ' + $why)
            Remove-AgentspaceFolder $PSScriptRoot
            return 4
        } elseif ($since.Elapsed.TotalSeconds -ge $workerStartSeconds) {
            Write-AgentspaceError ('setup.ps1: The set-up was started and did not begin within ' + $workerStartSeconds + ' seconds')
            return 4
        }
        Start-Sleep -Milliseconds 200
    }
}

# --- The worker --------------------------------------------------------------------------------------------------------

# The steps, in the order they are started when several can be. `Needs`: each MUST be done, and when one failed, or
# could not start, this one cannot start. `After`: each MUST have ended, done or not. node and gh
# wait for powershell-7 though they need nothing of it: started beside it, they only waited for Windows Installer behind
# cloudwatch, and a new host was no sooner ready (#0661). patch has no arguments: it asks
# its script again and again. rules has no script: the worker does it by itself. The worker keeps those that the
# archive's `steps` names.
$steps = @(
    @{ Name = 'rules'; Script = ''; Arguments = ''; Needs = @(); After = @() },
    @{ Name = 'powershell-7'; Script = 'bootstrap.ps1'; Arguments = '-Tool powershell-7'; Needs = @(); After = @() },
    @{ Name = 'git'; Script = 'bootstrap.ps1'; Arguments = '-Tool git'; Needs = @(); After = @() },
    @{ Name = 'uv'; Script = 'bootstrap.ps1'; Arguments = '-Tool uv'; Needs = @(); After = @() },
    @{ Name = 'claude-code'; Script = 'bootstrap.ps1'; Arguments = '-Tool claude-code'; Needs = @(); After = @() },
    @{ Name = 'install'; Script = 'install.ps1'; Arguments = '-Only host'; Needs = @('powershell-7'); After = @() },
    @{ Name = 'node'; Script = 'bootstrap.ps1'; Arguments = '-Tool node'; Needs = @('powershell-7'); After = @() },
    @{ Name = 'gh'; Script = 'bootstrap.ps1'; Arguments = '-Tool gh'; Needs = @('powershell-7'); After = @() },
    @{ Name = 'cloudwatch'; Script = 'install.ps1'; Arguments = '-Only cloudwatch'; Needs = @('powershell-7'); After = @() },
    @{ Name = 'tools'; Script = 'install.ps1'; Arguments = '-Only tools'; Needs = @('powershell-7'); After = @('git', 'gh', 'node', 'install') },
    @{ Name = 'patch'; Script = 'agentspace-patch-check.ps1'; Arguments = ''; Needs = @('install'); After = @() }
)

# Runs a block that works on a file until it does not fail, every 100 ms for 10 seconds at most: a worker that has
# just ended, or a program that looks at every new file, can still have it open.
function Invoke-AgentspaceTries([scriptblock]$Block) {
    for ($i = 0; $true; $i++) {
        try {
            & $Block | Out-Null
            return
        } catch {
            if ($i -ge 100) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Makes a file that this worker alone writes and any program reads.
function New-AgentspaceStateFile([string]$Path) {
    return (New-Object System.IO.FileStream($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read))
}

# Writes text to one of the worker's two files, in one piece.
function Add-AgentspaceText([System.IO.FileStream]$Stream, [string]$Text) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($Text)
    $Stream.Write($bytes, 0, $bytes.Length)
    $Stream.Flush()
}

function Write-AgentspaceEvent([string]$Text) { Add-AgentspaceText $script:events ((Format-AgentspaceLine $Text) + "`n") }

# Says a warning of this script's own: in `output`, for a person who watches, and then as a line of the run. One of
# install.ps1's is in `output` already, with what its step printed.
function Write-AgentspaceWarning([string]$Text) {
    Add-AgentspaceText $script:output ('setup.ps1: warning: ' + (Format-AgentspaceLine $Text) + "`n")
    Write-AgentspaceEvent ('warning ' + $Text)
}

function Get-AgentspaceUtc { return [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture) }

function Get-AgentspaceSeconds([System.Diagnostics.Stopwatch]$Watch) { return [string][long][Math]::Floor($Watch.Elapsed.TotalSeconds) }

# Starts a script of this folder in a PowerShell of its own, with nothing to read and both its streams in one file. The
# file is cmd.exe's to open, so no pipe is there that a program left behind in the background could hold open.
function Start-AgentspaceScript([string]$Shell, [string]$Script, [string]$Arguments, [string]$PrintPath) {
    $line = '"' + $Shell + '" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + (Join-Path $PSScriptRoot $Script) + '"'
    if ($Arguments -ne '') { $line += ' ' + $Arguments }
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $cmdPath
    $startInfo.Arguments = '/d /s /c "' + $line + ' <NUL >"' + $PrintPath + '" 2>&1"'
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    return [System.Diagnostics.Process]::Start($startInfo)
}

# What a script printed, whole, and then its file is taken away, but for one that still runs. A file that a program left
# behind still has open is read all the same, and stays until a later worker removes it.
function Read-AgentspacePrint([string]$PrintPath, [switch]$Keep) {
    $text = ''
    $stream = $null
    try {
        for ($i = 0; $null -eq $stream; $i++) { try { $stream = Open-AgentspaceShared $PrintPath } catch { if ($i -ge 50) { throw } else { Start-Sleep -Milliseconds 100 } } }
        $text = [Text.Encoding]::UTF8.GetString((Read-AgentspaceRest $stream))
    } catch {
        Write-AgentspaceWarning ('what a step printed could not be read: ' + $_.Exception.GetBaseException().Message)
    } finally {
        if ($null -ne $stream) { $stream.Dispose() }
    }
    if (-not $Keep) { try { [IO.File]::Delete($PrintPath) } catch { } }
    return $text
}

# A failed script's own words: its last line that starts with its name and is neither a warning nor the bootstrap's
# list of what is missing. The exit code when it has none.
function Get-AgentspaceWhy([string]$Text, [int]$ExitCode) {
    $why = 'it ended with exit code ' + $ExitCode
    foreach ($line in $Text.Split([char]10)) {
        if ($line -cmatch '^(?:install|bootstrap)\.ps1: (?!warning: |not installed: )(\S.*)$') { $why = $Matches[1].Trim() }
    }
    return $why
}

function Join-AgentspaceNames([string[]]$Names) {
    if ($Names.Count -eq 1) { return $Names[0] }
    return (($Names[0..($Names.Count - 2)] -join ', ') + ' and ' + $Names[$Names.Count - 1])
}

# Adds a step's print to `output` in one piece, under a line that names the step and when it ran.
function Write-AgentspaceStepOutput([hashtable]$Step, [string]$How, [string]$Text) {
    if ($Text -ne '' -and -not $Text.EndsWith("`n")) { $Text += "`n" }
    Add-AgentspaceText $script:output ('== Step ' + $Step.Name + ', ' + $Step.Started + ' to ' + (Get-AgentspaceUtc) + ', ' + $How + "`n" + $Text)
}

# Ends a step as done.
function Complete-AgentspaceStep([hashtable]$Step) {
    $Step.State = 'done'
    Write-AgentspaceEvent ('done ' + $Step.Name + ' ' + (Get-AgentspaceSeconds $Step.Watch))
}

# Ends a step as failed. The first that failed is the run's last line; each other is a warning at once. What cannot
# start without it is said too.
function Stop-AgentspaceStep([hashtable]$Step, [string]$Why) {
    $Step.State = 'failed'
    $seconds = Get-AgentspaceSeconds $Step.Watch
    if ($null -eq $script:failure) { $script:failure = 'failed ' + $Step.Name + ' ' + $seconds + ' ' + $Why } else { Write-AgentspaceWarning ($Step.Name + ' failed after ' + $seconds + ' seconds: ' + $Why) }
    $without = @($Step.Name)
    $left = @()
    # A step comes after each that it needs, so one pass finds them all.
    foreach ($other in $steps) {
        if ($other.State -ne 'waiting' -or @($other.Needs | Where-Object { $without -contains $_ }).Count -eq 0) { continue }
        $other.State = 'not started'
        $without += $other.Name
        $left += $other.Name
    }
    if ($left.Count -eq 1) { Write-AgentspaceWarning ($left[0] + ' was not started, since ' + $Step.Name + ' failed') }
    if ($left.Count -gt 1) { Write-AgentspaceWarning ((Join-AgentspaceNames $left) + ' were not started, since ' + $Step.Name + ' failed') }
}

# The step rules, from its start to its end: the archive's CLAUDE.md, when it has one, goes to where Claude Code reads it.
function Invoke-AgentspaceRules([hashtable]$Step) {
    $from = Join-Path $PSScriptRoot 'CLAUDE.md'
    try {
        if ([IO.File]::Exists($from)) {
            $claudeFolder = Join-Path $homeFolder '.claude'
            [void][IO.Directory]::CreateDirectory($claudeFolder)
            Invoke-AgentspaceTries { [IO.File]::Copy($from, (Join-Path $claudeFolder 'CLAUDE.md'), $true) }
        }
    } catch {
        Stop-AgentspaceStep $Step ('CLAUDE.md could not be copied: ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' '))
        return
    }
    Complete-AgentspaceStep $Step
}

# Starts a step's script. For patch it is one look, and the next one is a second after it.
function Start-AgentspaceStep([hashtable]$Step) {
    if ($Step.Name -eq 'rules') {
        Invoke-AgentspaceRules $Step
        return
    }
    $script:prints++
    $Step.Print = Join-Path $stateFolder ('print-' + $script:run + '-' + $script:prints)
    $shell = $powershell51Path
    if ($Step.Name -eq 'patch') { $shell = $pwsh7Path }
    try {
        $Step.Process = Start-AgentspaceScript $shell $Step.Script $Step.Arguments $Step.Print
    } catch {
        $why = 'it could not be started: ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' ')
        Write-AgentspaceStepOutput $Step 'not started' ''
        Stop-AgentspaceStep $Step $why
    }
}

# Looks at a step that runs, once, and ends it when it is over.
function Update-AgentspaceStep([hashtable]$Step) {
    if ($Step.Name -eq 'patch') {
        if ($null -ne $Step.Process -and $Step.Process.HasExited) {
            $text = Read-AgentspacePrint $Step.Print
            $code = $Step.Process.ExitCode
            $Step.Process = $null
            $Step.Looks++
            if ($code -eq 0 -and @('patched', 'failed') -ccontains $text.Trim()) {
                Write-AgentspaceStepOutput $Step ('looks at the patch run: ' + $Step.Looks) $text
                if ($text.Trim() -ceq 'failed') { Write-AgentspaceEvent 'patch-failed' }
                Complete-AgentspaceStep $Step
                return
            }
            $Step.Said = $text
        }
        if ($Step.Watch.Elapsed.TotalSeconds -ge $patchLimitSeconds) {
            Write-AgentspaceStepOutput $Step ('looks at the patch run: ' + $Step.Looks) $Step.Said
            Stop-AgentspaceStep $Step ('this boot''s patch run did not end within ' + ($patchLimitSeconds / 60) + ' minutes; see C:\ProgramData\agentspace\patch.log')
            return
        }
        if ($null -eq $Step.Process -and $Step.LookWatch.Elapsed.TotalSeconds -ge 1) {
            $Step.LookWatch.Restart()
            Start-AgentspaceStep $Step
        }
        return
    }
    if (-not $Step.Process.HasExited) { return }
    $code = $Step.Process.ExitCode
    $text = Read-AgentspacePrint $Step.Print
    Write-AgentspaceStepOutput $Step ('exit code ' + $code) $text
    foreach ($line in $text.Split([char]10)) {
        if ($line -cmatch '^install\.ps1: warning: (.*\S)') { Write-AgentspaceEvent ('warning ' + $Matches[1]) }
    }
    if ($code -eq 0) {
        Complete-AgentspaceStep $Step
    } elseif ($Step.Name -eq 'cloudwatch') {
        # A host with no memory in the console is a set-up host, so this step never fails the run (D120, D121).
        Write-AgentspaceWarning ('the CloudWatch agent was not set up: ' + (Get-AgentspaceWhy $text $code) + '; memory is not reported, the host is usable, and the next sync tries again')
        Complete-AgentspaceStep $Step
    } else {
        Stop-AgentspaceStep $Step (Get-AgentspaceWhy $text $code)
    }
}

# Ends a run at its limit, with the first step still at work as the one that failed: a run with no last line would be
# taken for a lost one and started again. The steps go on, from this folder, which stays. `limit` is written first, so
# that whoever has read the last line finds it.
function Stop-AgentspaceAtLimit {
    $limit = 'the set-up''s limit of ' + ($workLimitSeconds / 60) + ' minutes'
    $running = @($steps | Where-Object { $_.State -eq 'running' })
    [string[]]$left = @($PSScriptRoot) + @($running | Where-Object { $null -ne $_.Process -and -not $_.Process.HasExited } | ForEach-Object { $_.Print })
    try { [IO.File]::WriteAllLines($limitPath, $left) } catch { Write-AgentspaceWarning ('the next set-up cannot know which steps are still at work: ' + $_.Exception.GetBaseException().Message) }
    if ($script:failure -cmatch '\Afailed (\S+) (\d+) (.*)\z') { Write-AgentspaceWarning ($Matches[1] + ' failed after ' + $Matches[2] + ' seconds: ' + $Matches[3]) }
    foreach ($step in $running) {
        $text = $step.Said
        if ($null -ne $step.Process) { $text = Read-AgentspacePrint $step.Print -Keep }
        Write-AgentspaceStepOutput $step 'still at work' $text
        if ($step.Name -ne $running[0].Name) { Write-AgentspaceWarning ($step.Name + ' did not end before ' + $limit + ' either, after ' + (Get-AgentspaceSeconds $step.Watch) + ' seconds') }
    }
    foreach ($step in $steps) { if ($step.State -eq 'waiting') { Write-AgentspaceWarning ($step.Name + ' was not started before ' + $limit) } }
    Write-AgentspaceEvent ('failed ' + $running[0].Name + ' ' + (Get-AgentspaceSeconds $running[0].Watch) + ' it did not end before ' + $limit)
}

# Runs every step to its end, each as soon as it can start, removes this folder, and says the run's last line.
function Invoke-AgentspaceSteps([System.Diagnostics.Stopwatch]$Watch) {
    foreach ($step in $steps) { $step.State = 'waiting' }
    while ($true) {
        foreach ($step in $steps) { if ($step.State -eq 'running') { Update-AgentspaceStep $step } }
        foreach ($step in $steps) {
            if ($step.State -ne 'waiting') { continue }
            $notYet = @($steps | Where-Object {
                    ($step.Needs -contains $_.Name -and $_.State -ne 'done') -or ($step.After -contains $_.Name -and @('waiting', 'running') -contains $_.State) })
            if ($notYet.Count -gt 0) { continue }
            $step.State = 'running'
            $step.Watch = [System.Diagnostics.Stopwatch]::StartNew()
            $step.LookWatch = [System.Diagnostics.Stopwatch]::StartNew()
            $step.Looks = 0
            $step.Said = ''
            $step.Started = Get-AgentspaceUtc
            Write-AgentspaceEvent ('step ' + $step.Name)
            Start-AgentspaceStep $step
        }
        if (@($steps | Where-Object { @('waiting', 'running') -contains $_.State }).Count -eq 0) { break }
        if ($Watch.Elapsed.TotalSeconds -ge $workLimitSeconds) {
            Stop-AgentspaceAtLimit
            return
        }
        Start-Sleep -Milliseconds 100
    }
    Remove-AgentspaceFolder $PSScriptRoot
    if ($null -ne $script:failure) { Write-AgentspaceEvent $script:failure } else { Write-AgentspaceEvent ('finished ' + (Get-AgentspaceSeconds $Watch)) }
}

# Whether a run began after the last one that this worker's follower knew of. That follower follows it, or starts another
# worker after it, so this one has nothing to do.
function Test-AgentspaceOvertaken([string]$LastRun) {
    $number = Get-AgentspaceRunNumber $eventsPath
    return ($number -ne '' -and $number -cne $LastRun)
}

# Waits, 5 minutes at most, for the steps that an earlier worker left at work: a step's script goes on without it, and
# beside this run's own it could take a mark away or replace a file under it. A step that still runs has its print
# file open. Only a run with no last line left any, or one that ended at its limit, which names them in `limit`. So a
# program that a step left in the background, which has such a file open too, holds up no later run.
function Wait-AgentspaceOldSteps {
    # A list that is there and cannot be read ends the run: the steps that it names may still be at work.
    $script:atWork = @()
    Invoke-AgentspaceTries { if ([IO.File]::Exists($limitPath)) { $script:atWork = @([IO.File]::ReadAllLines($limitPath)) } }
    $left = $script:atWork
    $prints = @($left | Select-Object -Skip 1)
    # With no events no run came before. Events that cannot be read are not known to be whole.
    $whole = -not [IO.File]::Exists($eventsPath)
    try { $whole = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($eventsPath)) -cmatch '(?m)^(finished|failed) [^\n]*\n\z' } catch { }
    if (-not $whole) { $prints += [IO.Directory]::GetFiles($stateFolder, 'print-*') }
    $waited = [System.Diagnostics.Stopwatch]::StartNew()
    foreach ($path in $prints) {
        while ($waited.Elapsed.TotalSeconds -lt 300 -and (Test-AgentspaceHeld $path ([IO.FileShare]::None))) { Start-Sleep -Milliseconds 200 }
    }
    if ($left.Count -eq 0 -or @($prints | Where-Object { Test-AgentspaceHeld $_ ([IO.FileShare]::None) }).Count -gt 0) { return }
    Remove-AgentspaceFolder $left[0]
    try { [IO.File]::Delete($limitPath) } catch { }
}

# Removes the copies and the folders that earlier connections left in the home, each more than 2 hours old. This run's
# own is kept, and so is the one that steps left at work at a limit still run from.
function Remove-AgentspaceLeftovers {
    $kept = @($PSScriptRoot)
    if ([IO.File]::Exists($limitPath)) {
        # Without the name in it, a folder that steps still run from would be removed.
        try { $kept += [IO.File]::ReadAllLines($limitPath)[0] } catch { return }
    }
    try {
        foreach ($pattern in @('.agentspace-setup-*', '.agentspace-localswim-*')) {
            foreach ($item in (New-Object System.IO.DirectoryInfo($homeFolder)).GetFileSystemInfos($pattern)) {
                if ($kept -contains $item.FullName -or $item.CreationTimeUtc -gt [DateTime]::UtcNow.AddHours(-2)) { continue }
                try { if ($item -is [System.IO.DirectoryInfo]) { $item.Delete($true) } else { $item.Delete() } } catch { }
            }
        }
    } catch { }
}

# The whole of a worker: the lock, new state files, the steps.
function Invoke-AgentspaceWorker([string]$LastRun, [string]$Files) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    [void][IO.Directory]::CreateDirectory($stateFolder)
    $named = @(Get-AgentspaceNamedSteps)
    $script:steps = @($steps | Where-Object { $named -ccontains $_.Name })
    if ($Files -eq '') {
        $Files = Get-AgentspaceArchive $PSScriptRoot
        $LastRun = Get-AgentspaceRunNumber $eventsPath
    }
    [IO.File]::Delete($errorPath)
    $lock = $null
    $script:events = $null
    $script:output = $null
    try {
        while ($null -eq $lock) {
            if (Test-AgentspaceOvertaken $LastRun) { return }
            try {
                $lock = New-Object System.IO.FileStream($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            } catch {
                # Another worker's, or a follower's look at it, which is over at once.
                if ($_.Exception.GetBaseException() -isnot [System.IO.IOException] -or $watch.Elapsed.TotalSeconds -ge $lockLimitSeconds) { throw }
                Start-Sleep -Milliseconds 100
            }
        }
        if (Test-AgentspaceOvertaken $LastRun) { return }

        # The number is the clock's, in 100 ns, and past the last run's when the clock was set back.
        $script:run = [string][DateTime]::UtcNow.Ticks
        $before = Get-AgentspaceRunNumber $eventsPath
        if ($before -ne '' -and [decimal]$before -ge [decimal]$script:run) { $script:run = ([decimal]$before + 1).ToString('0', [Globalization.CultureInfo]::InvariantCulture) }
        Wait-AgentspaceOldSteps
        # The old lines go first, so that no one reads them as this run's, and `begun` comes last, when the rest is there.
        # Each old file is renamed, since a follower may still read it.
        foreach ($path in @($eventsPath, $outputPath)) {
            Invoke-AgentspaceTries { if ([IO.File]::Exists($path)) { [IO.File]::Move($path, ($path + '-' + $script:run)) } }
        }
        foreach ($pattern in @('events-*', 'output-*', 'print-*')) {
            foreach ($path in [IO.Directory]::GetFiles($stateFolder, $pattern)) { try { [IO.File]::Delete($path) } catch { } }
        }
        Invoke-AgentspaceTries { [IO.File]::WriteAllText($archivePath, ($Files + "`n")) }
        Invoke-AgentspaceTries { [IO.File]::WriteAllText($folderPath, ($PSScriptRoot + "`n")) }
        Remove-AgentspaceLeftovers
        try { [IO.File]::WriteAllText($installWarnings, '') } catch { }
        Invoke-AgentspaceTries { $script:output = New-AgentspaceStateFile $outputPath }
        Invoke-AgentspaceTries { $script:events = New-AgentspaceStateFile $eventsPath }
        Write-AgentspaceEvent ('begun ' + $script:run)

        $script:prints = 0
        $script:failure = $null
        try {
            Invoke-AgentspaceSteps $watch
        } catch {
            # With no last line the follower says `lost`, and this says why.
            Add-AgentspaceText $script:output ('setup.ps1: The set-up ended on an error of its own: ' + (Format-AgentspaceLine $_.Exception.GetBaseException().Message) + "`n")
        }
    } finally {
        # The lock first: while it is held and `events` is not, a follower takes a worker for one that has yet to begin.
        if ($null -ne $lock) { $lock.Dispose() }
        if ($null -ne $script:events) { $script:events.Dispose() }
        if ($null -ne $script:output) { $script:output.Dispose() }
    }
}

if ($args.Count -gt 0) {
    try {
        Invoke-AgentspaceWorker $known $archive
    } catch {
        try { [IO.File]::WriteAllText($errorPath, ((Format-AgentspaceLine $_.Exception.GetBaseException().Message) + "`n")) } catch { }
        exit 1
    }
    exit 0
}

$stdout = [Console]::OpenStandardOutput()
$stderr = [Console]::OpenStandardError()
try {
    $exitCode = Invoke-AgentspaceFollower
} catch {
    Write-AgentspaceError ('setup.ps1: The set-up could not be followed: ' + ($_.Exception.GetBaseException().Message -replace '\s+', ' '))
    $exitCode = 4
}
if ($exitCode -eq 4) { Write-AgentspaceLine 'lost' }
exit $exitCode
