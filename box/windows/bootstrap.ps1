# bootstrap.ps1: the toolchain bootstrap of a Windows host (D46, D96, D97; N20), the counterpart of
# box/bootstrap.sh. setup.ps1 runs it as agent under Windows PowerShell 5.1 with -File, once for each
# tool, from the unpacked archive (docs/operator.md, Windows hosts, What setup.ps1 does; The tools). It is written in Windows PowerShell 5.1's
# syntax, never asks for input, and is safe to run again: each tool is installed only when it is
# missing.
#
#   bootstrap.ps1 -Tool <name>   One tool and nothing else, as setup.ps1 runs it, so that several run at
#                                the same time: powershell-7, git, node, uv, claude-code or gh.
#
# No argument, or any other, is one line on stderr and exit 1, before anything is done.
#
# agent-windows' tools (D97), each by winget where a package exists and winget answers in this
# session, and by the tool's own installer otherwise: PowerShell 7, Git for Windows with Git Bash,
# Node's newest LTS, uv, Claude Code and gh. PowerShell 7 is the one exception: it is always the
# release $PowerShell7Version names, its x64 zip checked against $PowerShell7ZipSha256, never by
# winget, which installs the newest (D103). Not installed: Codex and Rust. DefaultShell's rule and Windows
# Update's policy are install.ps1's. It exits 1 when the tool could not be installed.
#
# RFC 2119 keywords; the capitals are load-bearing.
# - A tool half installed MUST NOT read as there. Before an installer starts, a mark is written through
#   to the disk, C:\ProgramData\agentspace\setup\installing-<name>, and it is removed only once the tool
#   is shown to be there. It holds the installer's process ID and start time once that runs; PowerShell 7 has no
#   installer, and its mark names a program that has ended or none. A tool whose
#   mark is there is not there: its installer is waited for when it still runs, and the tool is installed
#   again.
# - Nothing here MAY end a process, but for the `pwsh -Version` that it started itself.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# The PowerShell 7 release the bootstrap installs, pinned, never the newest (D103; docs/operator.md,
# Windows hosts, Which PowerShell 7 a host gets): its version, the SHA-256 that release publishes for
# PowerShell-<version>-win-x64.zip, and where its assets are. install.ps1 holds the same three, and a
# move MUST change both files together.
$PowerShell7Version = '7.7.1'
$PowerShell7ZipSha256 = '8f4c3878c8da9a5a599c23294fd585ab3c4269a4ec140cf18b7904cdca132a48'
$PowerShell7ReleaseBase = 'https://github.com/PowerShell/PowerShell/releases/download'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$pwsh7Path = 'C:\Program Files\PowerShell\7\pwsh.exe'
$powershell51Path = 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'
$gitBashPath = 'C:\Program Files\Git\bin\bash.exe'
$nodePath = 'C:\Program Files\nodejs\node.exe'
$ghPath = 'C:\Program Files\GitHub CLI\gh.exe'
# Where the marks are, one for each tool that is being installed (setup.ps1's state folder).
$markFolder = 'C:\ProgramData\agentspace\setup'
# Each tool's title, as every message has it, and its name for -Tool and for its mark.
$toolNames = @{
    'PowerShell 7' = 'powershell-7'
    'Git for Windows, Git Bash included' = 'git'
    'Node, the newest LTS' = 'node'
    'uv' = 'uv'
    'Claude Code' = 'claude-code'
    'gh' = 'gh'
}
$profileDir = [Environment]::GetFolderPath('UserProfile')
$userAgent = @{ 'User-Agent' = 'agentspace-bootstrap' }
$failures = @()
# How long a web server MAY take to answer, in seconds. Windows PowerShell 5.1 has no limit of its own; once the
# answer has begun, it gives up after 5 minutes without a byte.
$answerSeconds = 120

function Write-AgentspaceOut([string]$Text) {
    [Console]::Out.WriteLine($Text)
}

function Write-AgentspaceError([string]$Text) {
    [Console]::Error.WriteLine($Text)
}

# Quotes one argument for a Windows command line, as the C runtime reads it back.
function ConvertTo-AgentspaceArgument([string]$Text) {
    if ($Text.Length -gt 0 -and $Text -notmatch '[\s"]') { return $Text }
    $built = New-Object System.Text.StringBuilder
    [void]$built.Append('"')
    $slashes = 0
    foreach ($ch in $Text.ToCharArray()) {
        if ($ch -eq [char]92) {
            $slashes++
            continue
        }
        if ($ch -eq [char]34) {
            [void]$built.Append([char]92, (2 * $slashes + 1))
        } elseif ($slashes -gt 0) {
            [void]$built.Append([char]92, $slashes)
        }
        [void]$built.Append($ch)
        $slashes = 0
    }
    if ($slashes -gt 0) { [void]$built.Append([char]92, (2 * $slashes)) }
    [void]$built.Append('"')
    return $built.ToString()
}

# Runs a program to its end with its output passed through, and returns its exit code. When the script has
# set $onProgramStart, that block is given the process once it runs: bootstrap.ps1 marks an installer so,
# and install.ps1 has none.
function Invoke-AgentspaceProgram([string]$FilePath, [string[]]$ArgumentList) {
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = (@($ArgumentList | ForEach-Object { ConvertTo-AgentspaceArgument $_ }) -join ' ')
    $startInfo.UseShellExecute = $false
    $process = [System.Diagnostics.Process]::Start($startInfo)
    if ($null -ne $script:onProgramStart) { & $script:onProgramStart $process | Out-Null }
    $process.WaitForExit()
    return $process.ExitCode
}

# Runs msiexec to its end and returns its exit code. Windows Installer takes one package at a time: an
# msiexec that exits 1618 found another at work and has installed nothing, so it is started again every
# PauseSeconds, until LimitSeconds after its first 1618. No other code is tried again. There is no lock
# between programs, since others than agentspace's use Windows Installer too.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Invoke-AgentspaceMsiexec([string]$MsiexecPath, [string[]]$ArgumentList, [double]$PauseSeconds = 3, [double]$LimitSeconds = 300) {
    $busy = $null
    while ($true) {
        $code = Invoke-AgentspaceProgram $MsiexecPath $ArgumentList
        if ($code -ne 1618) { return $code }
        if ($null -eq $busy) { $busy = [System.Diagnostics.Stopwatch]::StartNew() }
        $left = $LimitSeconds - $busy.Elapsed.TotalSeconds
        if ($left -le 0) { throw ('another install kept Windows Installer busy for ' + $LimitSeconds + ' seconds') }
        Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * [Math]::Min($PauseSeconds, $left)))
    }
}

# This session's PATH, read again from the machine's and the user's, so a tool just installed is found.
function Update-AgentspaceSessionPath {
    $machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $extra = @((Join-Path $profileDir '.local\bin'), (Join-Path $profileDir 'AppData\Roaming\npm'))
    $env:Path = (@($machinePath, $userPath) + $extra | Where-Object { -not [string]::IsNullOrEmpty($_) }) -join ';'
}

function Test-AgentspaceCommand([string]$Name) {
    Update-AgentspaceSessionPath
    # A name that could not be looked up is not there: its tool is then installed once more, and one that is still not
    # found after that is said to be so.
    return ($null -ne (Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue))
}

# The newest release's asset whose name matches, from a GitHub repository's releases.
function Get-AgentspaceReleaseAsset([string]$Repository, [string]$Pattern) {
    $release = Invoke-RestMethod -UseBasicParsing -Uri ('https://api.github.com/repos/' + $Repository + '/releases/latest') -Headers $userAgent -TimeoutSec $answerSeconds
    $asset = @($release.assets | Where-Object { $_.name -match $Pattern }) | Select-Object -First 1
    if ($null -eq $asset) { throw ('the newest release of ' + $Repository + ' has no asset matching ' + $Pattern) }
    return $asset
}

function Save-AgentspaceDownload([string]$Url, [string]$Name) {
    $target = Join-Path ([IO.Path]::GetTempPath()) $Name
    Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $target -Headers $userAgent -TimeoutSec $answerSeconds
    return $target
}

function Install-AgentspaceMsi([string]$MsiPath, [string[]]$Properties) {
    try {
        $code = Invoke-AgentspaceMsiexec 'C:\Windows\System32\msiexec.exe' (@('/i', $MsiPath, '/quiet', '/norestart') + $Properties)
    } finally {
        Remove-Item -LiteralPath $MsiPath -Force -ErrorAction SilentlyContinue
    }
    if ($code -ne 0 -and $code -ne 3010) { throw ('msiexec exited ' + $code) }
}

# Runs a PowerShell installer script from its URL in a Windows PowerShell of its own.
function Invoke-AgentspaceScriptInstaller([string]$Url, [string]$Name) {
    $scriptPath = Save-AgentspaceDownload $Url $Name
    try {
        $code = Invoke-AgentspaceProgram $powershell51Path @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath)
    } finally {
        Remove-Item -LiteralPath $scriptPath -Force -ErrorAction SilentlyContinue
    }
    if ($code -ne 0) { throw ('its installer exited ' + $code) }
}

function Install-AgentspaceWinget([string]$PackageId) {
    $code = Invoke-AgentspaceProgram 'winget' @('install', '--id', $PackageId, '--exact', '--silent', '--disable-interactivity', '--accept-package-agreements', '--accept-source-agreements')
    if ($code -ne 0) { throw ('winget install ' + $PackageId + ' exited ' + $code) }
}

# The version of the PowerShell 7 in a folder, as its pwsh.exe says it, and '' when it cannot be read.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Get-AgentspacePowerShell7Version([string]$Folder) {
    try {
        return ([string][System.Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $Folder 'pwsh.exe')).ProductVersion -split ' ')[0]
    } catch {
        return ''
    }
}

# Whether the PowerShell 7 in a folder starts, which it shows by saying its version. One whose pwsh.exe is there and a file
# beside it is not does not start, and one that says nothing for 2 minutes counts as such.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Test-AgentspacePowerShell7([string]$Folder) {
    $program = Join-Path $Folder 'pwsh.exe'
    if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { return $false }
    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $program
    $startInfo.Arguments = '-Version'
    $startInfo.UseShellExecute = $false
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    try { $process = [System.Diagnostics.Process]::Start($startInfo) } catch { return $false }
    try {
        $said = $process.StandardOutput.ReadToEndAsync()
        $process.BeginErrorReadLine()
        if (-not $process.WaitForExit(120000)) {
            $process.Kill()
            return $false
        }
        return ($process.ExitCode -eq 0 -and $said.Wait(5000) -and $said.Result -match '^PowerShell [0-9]')
    } catch {
        return $false
    } finally {
        $process.Dispose()
    }
}

# Removes a folder when it is there, tried for two seconds, since a scanner can hold a file for a moment.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Remove-AgentspaceTree([string]$Path) {
    for ($i = 0; [IO.Directory]::Exists($Path); $i++) {
        $why = 'it is still there'
        try { [IO.Directory]::Delete($Path, $true) } catch { $why = $_.Exception.GetBaseException().Message }
        if (-not [IO.Directory]::Exists($Path)) { return }
        if ($i -ge 20) { throw ($Path + ' could not be removed: ' + $why) }
        Start-Sleep -Milliseconds 100
    }
}

# Gives a folder another name on its own volume, tried for 30 seconds, since a scanner can hold a new file for a moment.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Move-AgentspaceFolder([string]$From, [string]$To) {
    $tried = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        try {
            [IO.Directory]::Move($From, $To)
            return
        } catch {
            if ($tried.Elapsed.TotalSeconds -ge 30) { throw $_.Exception.GetBaseException() }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Removes a ready folder. Windows may have it queued to become `7` at the next start, so it MUST lose its name in one
# step, before anything of it is removed: a cut leaves it whole, or gone from the name that is queued.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Remove-AgentspaceReadyFolder([string]$Path) {
    if (-not [IO.Directory]::Exists($Path)) { return }
    $unpacking = Join-Path (Split-Path -Parent $Path) 'agentspace-unpacking'
    Remove-AgentspaceTree $unpacking
    Move-AgentspaceFolder $Path $unpacking
    Remove-AgentspaceTree $unpacking
}

# Makes one release of PowerShell 7 ready beside Folder, in agentspace-<Version>, and returns that folder. It MUST get
# its name only once it is whole: every file written through to the disk, and the owner and the rights as the MSI's
# files had them. Until then it is agentspace-unpacking, which nothing uses.
# - The zip's SHA-256 is taken from the same open file that is unpacked, before anything of it is used.
# - The zip stays open until the rename, so a second run at the same time fails at its download and touches nothing.
# - It throws one error for a failed download, a hash that differs or a failed unpacking, and removes the zip whatever
#   happens.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Save-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$OwnerSid = 'S-1-5-18') {
    $parent = Split-Path -Parent $Folder
    $ready = Join-Path $parent ('agentspace-' + $Version)
    if ([IO.File]::Exists((Join-Path $ready 'pwsh.exe'))) { return $ready }
    Remove-AgentspaceReadyFolder $ready
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $release = 'v' + $Version
    $zipName = 'PowerShell-' + $Version + '-win-x64.zip'
    $zipUrl = $ReleaseBase + '/' + $release + '/' + $zipName
    $zipPath = Join-Path ([IO.Path]::GetTempPath()) $zipName
    $unpacking = Join-Path $parent 'agentspace-unpacking'
    # Only PowerShell 7 has a limit for a download that stalls.
    $stalled = @{}
    if ($PSVersionTable.PSVersion.Major -ge 7) { $stalled['OperationTimeoutSeconds'] = 60 }
    $stream = $null
    $refused = ''
    try {
        try {
            Invoke-WebRequest @stalled -UseBasicParsing -Uri $zipUrl -OutFile $zipPath -TimeoutSec 600
        } catch {
            throw ($zipName + ' could not be downloaded from release ' + $release + ', ' + $zipUrl + ': ' + $_.Exception.Message)
        }
        try {
            $stream = New-Object System.IO.FileStream($zipPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
            $actual = [BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
            if ($actual -cne $Sha256.ToLowerInvariant()) {
                $refused = $zipName + ' from release ' + $release + ' has SHA-256 ' + $actual + ', not the pinned ' + $Sha256 + '; it was removed and nothing was installed'
            } else {
                [void]$stream.Seek(0, [IO.SeekOrigin]::Begin)
                Remove-AgentspaceTree $unpacking
                [void][IO.Directory]::CreateDirectory($unpacking)
                $root = [IO.Path]::GetFullPath($unpacking) + [IO.Path]::DirectorySeparatorChar
                # Add-Type is not used: both PowerShells load the zip's classes by this name.
                [void][Reflection.Assembly]::Load('System.IO.Compression, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089')
                $archive = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Read)
                foreach ($entry in $archive.Entries) {
                    $target = [IO.Path]::GetFullPath($root + $entry.FullName)
                    if (-not $target.StartsWith($root, [StringComparison]::Ordinal)) { throw ('its entry ' + $entry.FullName + ' is outside the folder') }
                    if ($entry.FullName.EndsWith('/')) {
                        [void][IO.Directory]::CreateDirectory($target)
                        continue
                    }
                    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
                    $file = New-Object System.IO.FileStream($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None, 1048576)
                    try {
                        $content = $entry.Open()
                        try { $content.CopyTo($file) } finally { $content.Dispose() }
                        $file.Flush($true)
                    } finally {
                        $file.Dispose()
                    }
                }
                # The settings as this version came with them, by which a later run knows whether somebody changed them.
                $settings = Join-Path $unpacking 'powershell.config.json'
                if ([IO.File]::Exists($settings)) {
                    $asItCame = Join-Path $unpacking 'agentspace-powershell.config.json'
                    [IO.File]::Copy($settings, $asItCame)
                    $file = New-Object System.IO.FileStream($asItCame, [IO.FileMode]::Open, [IO.FileAccess]::Write)
                    try { $file.Flush($true) } finally { $file.Dispose() }
                }
                # What agent makes is agent's own. While there is no Folder, the folder that holds it is one that this
                # function made, in this run or in one that was cut off.
                $owner = '*' + $OwnerSid
                $rights = @()
                if (-not [IO.Directory]::Exists($Folder)) { $rights += @(@($parent, '/setowner', $owner, '/Q'), @($parent, '/reset', '/Q')) }
                $rights += @(@($unpacking, '/setowner', $owner, '/T', '/Q'), @($unpacking, '/reset', '/T', '/Q'))
                foreach ($words in $rights) {
                    $code = Invoke-AgentspaceProgram 'C:\Windows\System32\icacls.exe' $words
                    if ($code -ne 0) { throw ('icacls ' + $words[1] + ' exited ' + $code + ' on ' + $words[0]) }
                }
                Move-AgentspaceFolder $unpacking $ready
            }
        } catch {
            throw ($zipName + ' from release ' + $release + ' could not be unpacked: ' + $_.Exception.GetBaseException().Message)
        }
    } finally {
        if ($null -ne $stream) { $stream.Dispose() }
        Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
    }
    if ($refused -ne '') { throw $refused }
    return $ready
}

# Puts one release of PowerShell 7 in Folder, on a host that has none there, whose last install was cut off or whose
# PowerShell 7 does not start. What is there goes to agentspace-old. A Folder of this version that starts stays: it gets
# its name by a rename alone, so only the mark of the run that made it was left.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Install-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$Folder, [string]$OwnerSid = 'S-1-5-18') {
    if ((Get-AgentspacePowerShell7Version $Folder) -ceq $Version -and (Test-AgentspacePowerShell7 $Folder)) { return }
    $ready = Save-AgentspacePowerShell7 $Version $Sha256 $ReleaseBase $Folder $OwnerSid
    if ([IO.Directory]::Exists($Folder)) {
        $old = Join-Path (Split-Path -Parent $Folder) 'agentspace-old'
        Remove-AgentspaceTree $old
        try {
            Move-AgentspaceFolder $Folder $old
        } catch {
            throw ($Folder + ' could not be moved away, as when a program still runs from it, which the host''s next start ends: ' + $_.Exception.GetBaseException().Message)
        }
    }
    Move-AgentspaceFolder $ready $Folder
    $program = Join-Path $Folder 'pwsh.exe'
    if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { throw ($program + ' is still missing after the install of release v' + $Version) }
}

# Writes a mark whole and through to the disk, so that a power cut cannot leave a tool half installed with
# no mark. A program that looks at it at that moment can have it open, so it is tried for two seconds.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Write-AgentspaceMark([string]$MarkPath, [string]$Text) {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $MarkPath))
    $bytes = [Text.Encoding]::ASCII.GetBytes($Text + "`n")
    for ($i = 0; $true; $i++) {
        try {
            $stream = New-Object System.IO.FileStream($MarkPath, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::Read, 4096, [IO.FileOptions]::WriteThrough)
            try {
                $stream.Write($bytes, 0, $bytes.Length)
                $stream.Flush($true)
            } finally {
                $stream.Dispose()
            }
            return
        } catch {
            if ($i -ge 20) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Takes a mark away, tried for two seconds as its writing is.
# install.ps1 and bootstrap.ps1 hold the same function, text for text.
function Remove-AgentspaceMark([string]$MarkPath) {
    for ($i = 0; $true; $i++) {
        try {
            [IO.File]::Delete($MarkPath)
            return
        } catch {
            if ($i -ge 20) { throw }
            Start-Sleep -Milliseconds 100
        }
    }
}

# The process ID and the start time of a process, as a mark holds them: two numbers, the time in UTC ticks.
function Get-AgentspaceMarkText([System.Diagnostics.Process]$Process) {
    return ([string]$Process.Id + ' ' + [string]$Process.StartTime.ToUniversalTime().Ticks)
}

# A mark's text, and '' when there is none. Its file is shared with every use, and one that is being written at this
# moment is looked at again for two seconds.
function Read-AgentspaceMarkText([string]$MarkPath) {
    for ($i = 0; $true; $i++) {
        try {
            $stream = New-Object System.IO.FileStream($MarkPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
            try { return (New-Object System.IO.StreamReader($stream)).ReadToEnd().Trim() } finally { $stream.Dispose() }
        } catch {
            if (-not [IO.File]::Exists($MarkPath) -or $i -ge 20) { return '' }
            Start-Sleep -Milliseconds 100
        }
    }
}

# Waits for the installer a mark names, when it still runs. Windows gives a process ID again, so the start
# time MUST match too, and it is compared with the process held, which keeps its ID from being given again.
# A mark that names no process leaves nothing to wait for, and so does one that goes or changes: the patch run,
# whose process goes on with the next tool, has taken its own away. One that still runs after LimitSeconds is a
# failure. It MUST NOT end the process.
function Wait-AgentspaceMarkedInstaller([string]$MarkPath, [string]$Title, [int]$LimitSeconds = 900) {
    $process = $null
    $text = Read-AgentspaceMarkText $MarkPath
    if ($text -notmatch '^([0-9]+) [0-9]+$') { return }
    try {
        $process = [System.Diagnostics.Process]::GetProcessById([int]$Matches[1])
        [void]$process.Handle
        if ((Get-AgentspaceMarkText $process) -cne $text) { return }
    } catch {
        return
    }
    Write-AgentspaceOut ('Waiting for the installer of an earlier run: ' + $Title)
    $waited = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $process.WaitForExit(500)) {
        if ((Read-AgentspaceMarkText $MarkPath) -cne $text) { return }
        if ($waited.Elapsed.TotalSeconds -ge $LimitSeconds) { throw ('the installer of an earlier run still runs after ' + $LimitSeconds + ' seconds') }
    }
}

# Installs one tool when it is missing, by winget or by its own installer. Every tool but the one that -Tool names
# is passed over. A tool whose mark is there is missing, whatever IsPresent finds, and is installed by its own
# installer: winget installs nothing over a package that it finds there. When the installer that is waited for
# took the mark away itself, as the patch run's does once it is done, the tool is looked at again.
function Install-AgentspaceTool([string]$Title, [scriptblock]$IsPresent, [string]$WingetId, [scriptblock]$OwnInstaller) {
    $name = $script:toolNames[$Title]
    if ($script:onlyTool -ne $name) { return }
    $markPath = Join-Path $script:markFolder ('installing-' + $name)
    Write-AgentspaceOut ('== ' + $Title)
    $cutOff = Test-Path -LiteralPath $markPath
    if (-not $cutOff -and (& $IsPresent)) {
        Write-AgentspaceOut ('Already installed: ' + $Title)
        return
    }
    try {
        if ($cutOff) {
            Write-AgentspaceOut ('An earlier install did not end well, so it is installed again: ' + $Title)
            Wait-AgentspaceMarkedInstaller $markPath $Title
            if (-not (Test-Path -LiteralPath $markPath) -and (& $IsPresent)) {
                Write-AgentspaceOut ('Already installed: ' + $Title)
                return
            }
        }
        Write-AgentspaceMark $markPath 'starting'
        # The last program started is the one that installs, so a later one takes an earlier one's place. A mark
        # that cannot be written again stays a mark, one that names no process.
        $script:onProgramStart = { param($Process) try { Write-AgentspaceMark $markPath (Get-AgentspaceMarkText $Process) } catch { } }
        try {
            if ($script:wingetWorks -and -not $cutOff -and -not [string]::IsNullOrEmpty($WingetId)) {
                Install-AgentspaceWinget $WingetId
                $how = 'winget ' + $WingetId
            } else {
                & $OwnInstaller
                $how = 'its own installer'
            }
        } finally {
            $script:onProgramStart = $null
        }
        if (-not (& $IsPresent)) { throw 'it is still not found after its install' }
        Remove-AgentspaceMark $markPath
        Write-AgentspaceOut ('Installed: ' + $Title + ', by ' + $how)
    } catch {
        Write-AgentspaceError ('bootstrap.ps1: ' + $Title + ' could not be installed: ' + $_.Exception.Message)
        $script:failures += $Title
    }
}

# The arguments: -Tool and one tool's name.
if ($args.Count -ne 2 -or [string]$args[0] -ne '-Tool' -or $toolNames.Values -notcontains [string]$args[1]) {
    Write-AgentspaceError 'bootstrap.ps1: It takes -Tool and one of powershell-7, git, node, uv, claude-code and gh; nothing was done'
    exit 1
}
$onlyTool = ([string]$args[1]).ToLowerInvariant()

# winget, when it answers in this session; otherwise the tool takes its own installer. It is not asked for
# the two tools that winget never installs here.
$script:wingetWorks = $false
if (@('powershell-7', 'claude-code') -notcontains $onlyTool) {
    try {
        $wingetCode = Invoke-AgentspaceProgram 'winget' @('--version')
        $script:wingetWorks = ($wingetCode -eq 0)
    } catch {
        $script:wingetWorks = $false
    }
    if ($script:wingetWorks) { Write-AgentspaceOut 'winget answers; tools with a winget package are installed by it' } else { Write-AgentspaceOut 'winget does not answer; every tool is installed by its own installer' }
}

# PowerShell 7 has no winget id here: winget installs the newest release, and the bootstrap installs
# the pinned one (D103). One that is there and does not start is installed anew: install.ps1, which is next, needs it (#0672).
Install-AgentspaceTool 'PowerShell 7' { Test-AgentspacePowerShell7 (Split-Path -Parent $pwsh7Path) } '' {
    Install-AgentspacePowerShell7 $PowerShell7Version $PowerShell7ZipSha256 $PowerShell7ReleaseBase (Split-Path -Parent $pwsh7Path)
}

Install-AgentspaceTool 'Git for Windows, Git Bash included' { Test-Path -LiteralPath $gitBashPath -PathType Leaf } 'Git.Git' {
    $asset = Get-AgentspaceReleaseAsset 'git-for-windows/git' '^Git-[0-9.]+-64-bit\.exe$'
    $installerPath = Save-AgentspaceDownload $asset.browser_download_url $asset.name
    try {
        $code = Invoke-AgentspaceProgram $installerPath @('/VERYSILENT', '/NORESTART', '/NOCANCEL', '/SP-', '/SUPPRESSMSGBOXES', '/ALLUSERS')
    } finally {
        Remove-Item -LiteralPath $installerPath -Force -ErrorAction SilentlyContinue
    }
    if ($code -ne 0) { throw ('its installer exited ' + $code) }
}

# Node and gh are looked for by their full path first: installers that run at the same time each read, change
# and write the machine PATH, so an entry can be lost, which install.ps1 -Only tools puts back.
Install-AgentspaceTool 'Node, the newest LTS' { (Test-Path -LiteralPath $nodePath -PathType Leaf) -or (Test-AgentspaceCommand 'node') } 'OpenJS.NodeJS.LTS' {
    $index = Invoke-RestMethod -UseBasicParsing -Uri 'https://nodejs.org/dist/index.json' -Headers $userAgent -TimeoutSec $answerSeconds
    $lts = @($index | Where-Object { $_.lts -and $_.lts -ne $false }) | Select-Object -First 1
    if ($null -eq $lts) { throw 'Node''s release index names no LTS' }
    $msiName = 'node-' + $lts.version + '-x64.msi'
    Install-AgentspaceMsi (Save-AgentspaceDownload ('https://nodejs.org/dist/' + $lts.version + '/' + $msiName) $msiName) @('ALLUSERS=1')
}

Install-AgentspaceTool 'uv' { Test-AgentspaceCommand 'uv' } 'astral-sh.uv' {
    Invoke-AgentspaceScriptInstaller 'https://astral.sh/uv/install.ps1' 'agentspace-uv-install.ps1'
}

# Claude Code has no winget package here: Anthropic's native installer, which installs into agent's
# profile and updates itself.
Install-AgentspaceTool 'Claude Code' { Test-AgentspaceCommand 'claude' } '' {
    Invoke-AgentspaceScriptInstaller 'https://claude.ai/install.ps1' 'agentspace-claude-install.ps1'
}

Install-AgentspaceTool 'gh' { (Test-Path -LiteralPath $ghPath -PathType Leaf) -or (Test-AgentspaceCommand 'gh') } 'GitHub.cli' {
    $asset = Get-AgentspaceReleaseAsset 'cli/cli' '^gh_[0-9.]+_windows_amd64\.msi$'
    Install-AgentspaceMsi (Save-AgentspaceDownload $asset.browser_download_url $asset.name) @('ALLUSERS=1')
}

if ($failures.Count -gt 0) {
    Write-AgentspaceError ('bootstrap.ps1: not installed: ' + ($failures -join ', '))
    exit 1
}
exit 0
