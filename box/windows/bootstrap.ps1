# bootstrap.ps1: the toolchain bootstrap of a Windows host (D46, D96, D97; N20), the counterpart of
# box/bootstrap.sh. agentspace-operator bootstrap copies it to <home>\.agentspace-bootstrap.ps1,
# runs it as agent under Windows PowerShell 5.1 with -File, and removes it (docs/operator.md,
# Windows hosts, bootstrap on a Windows host; The tools). It is written in Windows PowerShell 5.1's
# syntax, never asks for input, and is safe to run again: each tool is installed only when it is
# missing.
#
#   bootstrap.ps1                Every tool, one after another, then DefaultShell's rule and the policy.
#   bootstrap.ps1 -Tool <name>   One tool and nothing else, as setup.ps1 runs it, so that several run at
#                                the same time: powershell-7, git, node, uv, claude-code or gh.
#
# Any other argument is one line on stderr and exit 1, before anything is done.
#
# agent-windows' tools (D97), each by winget where a package exists and winget answers in this
# session, and by the tool's own installer otherwise: PowerShell 7, Git for Windows with Git Bash,
# Node's newest LTS, uv, Claude Code and gh. PowerShell 7 is the one exception: it is always the
# release $PowerShell7Version names, its x64 MSI checked against $PowerShell7MsiSha256, never by
# winget, which installs the newest (D103). Not installed: Codex and Rust. After the tools, it
# applies DefaultShell's rule, Git Bash now that Git is in place, and Windows Update's policy, as
# the install does. It exits 1 when any tool could not be installed, after trying every one.
#
# RFC 2119 keywords; the capitals are load-bearing.
# - A tool half installed MUST NOT read as there. Before an installer starts, a mark is written through
#   to the disk, C:\ProgramData\agentspace\setup\installing-<name>, and it is removed only once the tool
#   is shown to be there. It holds the installer's process ID and start time once that runs. A tool whose
#   mark is there is not there: its installer is waited for when it still runs, and the tool is installed
#   again.
# - Nothing here MAY end a process.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# The PowerShell 7 release the bootstrap installs, pinned, never the newest (D103; docs/operator.md,
# Windows hosts, Which PowerShell 7 a host gets): its version, the SHA-256 that release publishes for
# PowerShell-<version>-win-x64.msi, and where its assets are. install.ps1 holds the same three, and a
# move MUST change both files together.
$PowerShell7Version = '7.6.10'
$PowerShell7MsiSha256 = '7d8daea48b450d4d62fcd1ac4d6faa7ac2db5e11aba5061ee81b7496adca8c07'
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
# and install.ps1 never sets it.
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

# Installs PowerShell 7 from one release: downloads PowerShell-<Version>-win-x64.msi from
# <ReleaseBase>/v<Version>/, checks its SHA-256 against Sha256 before msiexec sees it, and installs it
# for every user onto the system PATH. A failed download, a hash that differs, a failed msiexec or a
# missing pwsh.exe afterwards throws, naming the release, and a failed download also the URL it
# tried; the download is removed whatever happens.
# install.ps1 holds the same function, text for text.
function Install-AgentspacePowerShell7([string]$Version, [string]$Sha256, [string]$ReleaseBase, [string]$MsiexecPath, [string]$Pwsh7Path) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $release = 'v' + $Version
    $msiName = 'PowerShell-' + $Version + '-win-x64.msi'
    $msiUrl = $ReleaseBase + '/' + $release + '/' + $msiName
    $msiPath = Join-Path ([IO.Path]::GetTempPath()) $msiName
    try {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $msiUrl -OutFile $msiPath -TimeoutSec 600
        } catch {
            throw ($msiName + ' could not be downloaded from release ' + $release + ', ' + $msiUrl + ': ' + $_.Exception.Message)
        }
        $actual = (Get-FileHash -LiteralPath $msiPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -cne $Sha256.ToLowerInvariant()) {
            throw ($msiName + ' from release ' + $release + ' has SHA-256 ' + $actual + ', not the pinned ' + $Sha256 + '; it was removed and nothing was installed')
        }
        $code = Invoke-AgentspaceMsiexec $MsiexecPath @('/i', $msiPath, '/quiet', '/norestart', 'ALLUSERS=1', 'ADD_PATH=1', 'USE_MU=0', 'ENABLE_MU=0')
    } finally {
        Remove-Item -LiteralPath $msiPath -Force -ErrorAction SilentlyContinue
    }
    if ($code -ne 0 -and $code -ne 3010) { throw ('msiexec exited ' + $code + ' installing ' + $msiName + ' from release ' + $release) }
    if (-not (Test-Path -LiteralPath $Pwsh7Path -PathType Leaf)) { throw ($Pwsh7Path + ' is still missing after the install of release ' + $release) }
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

# Installs one tool when it is missing, by winget or by its own installer. With -Tool, every other tool is
# passed over. A tool whose mark is there is missing, whatever IsPresent finds, and is installed by its own
# installer: winget installs nothing over a package that it finds there. When the installer that is waited for
# took the mark away itself, as the patch run's does once it is done, the tool is looked at again.
function Install-AgentspaceTool([string]$Title, [scriptblock]$IsPresent, [string]$WingetId, [scriptblock]$OwnInstaller) {
    $name = $script:toolNames[$Title]
    if (-not [string]::IsNullOrEmpty($script:onlyTool) -and $script:onlyTool -ne $name) { return }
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

# The arguments: none, or -Tool and one tool's name.
$onlyTool = ''
if ($args.Count -gt 0) {
    if ($args.Count -eq 2 -and [string]$args[0] -eq '-Tool' -and $toolNames.Values -contains [string]$args[1]) {
        $onlyTool = ([string]$args[1]).ToLowerInvariant()
    } else {
        Write-AgentspaceError 'bootstrap.ps1: It takes no argument, or -Tool and one of powershell-7, git, node, uv, claude-code and gh; nothing was done'
        exit 1
    }
}

# winget, when it answers in this session; otherwise every tool takes its own installer. It is not asked for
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
# the pinned one (D103).
Install-AgentspaceTool 'PowerShell 7' { Test-Path -LiteralPath $pwsh7Path -PathType Leaf } '' {
    Install-AgentspacePowerShell7 $PowerShell7Version $PowerShell7MsiSha256 $PowerShell7ReleaseBase 'C:\Windows\System32\msiexec.exe' $pwsh7Path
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

# With -Tool, neither of these two: install.ps1 does both, and setup.ps1 runs that too.
if ($onlyTool -eq '') {
    # DefaultShell's rule: Git Bash once Git is in place, its installer ended, and Windows PowerShell 5.1
    # otherwise (pin P15).
    Write-AgentspaceOut '== The login shell and Windows Update''s policy'
    if ((Test-Path -LiteralPath $gitBashPath -PathType Leaf) -and -not (Test-Path -LiteralPath (Join-Path $markFolder 'installing-git'))) { $shellPath = $gitBashPath } else { $shellPath = $powershell51Path }
    $openSshKey = 'HKLM:\SOFTWARE\OpenSSH'
    if (-not (Test-Path -LiteralPath $openSshKey)) { New-Item -Path $openSshKey -Force | Out-Null }
    New-ItemProperty -LiteralPath $openSshKey -Name 'DefaultShell' -PropertyType String -Value $shellPath -Force | Out-Null
    Write-AgentspaceOut ('Installed: the login shell is ' + $shellPath)

    # Windows Update installs nothing and schedules no restart by itself (N10).
    $policyKey = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
    if (-not (Test-Path -LiteralPath $policyKey)) { New-Item -Path $policyKey -Force | Out-Null }
    New-ItemProperty -LiteralPath $policyKey -Name 'NoAutoUpdate' -PropertyType DWord -Value 1 -Force | Out-Null
    New-ItemProperty -LiteralPath $policyKey -Name 'NoAutoRebootWithLoggedOnUsers' -PropertyType DWord -Value 1 -Force | Out-Null
    Write-AgentspaceOut 'Installed: Windows Update installs nothing and schedules no restart by itself'
}

if ($failures.Count -gt 0) {
    Write-AgentspaceError ('bootstrap.ps1: not installed: ' + ($failures -join ', '))
    exit 1
}
exit 0
