# agentspace-touch.ps1: stamps the host's proof of life on a Windows host (D153 F11, F12; D156 T9),
# installed in C:\ProgramData\agentspace\bin, which is on the machine PATH, with a Git Bash shim,
# agentspace-touch, beside it. RFC 2119 keywords; the capitals are load-bearing. It runs alike under
# Windows PowerShell 5.1 and PowerShell 7, since it runs in whichever PowerShell an agent calls it from, so
# it is written in Windows PowerShell 5.1's syntax. It is the Linux program's twin (box/system/
# agentspace-touch), with the same contract:
#
#   agentspace-touch
#   agentspace-touch -- <command> [args...]
#
# - The proof is the last write time of C:\ProgramData\agentspace\alive (F12). Its content is never
#   read or written. install.ps1 makes it, with an access rule that lets BUILTIN\Users write it, and
#   the boot task stamps it at every boot (T9).
# - With no argument it sets the file's last write time to now and exits 0. A file that is missing or
#   cannot be written gets one line on stderr and exit 1.
# - With `--` and a command it stamps once, runs the command with this program's stdin, stdout and
#   stderr, stamps again every 5 minutes until the command exits, and exits with the command's exit
#   code (127 for a command that cannot be started). A failed stamp warns once on stderr and never
#   changes the exit code or stops the command. Nothing is left running when it exits.
# - Any other argument shape prints a usage line on stderr and exits 2.
# - It prints nothing on stdout of its own, in either form: only the command's own output reaches stdout.
#
# AGENTSPACE_ALIVE_FILE and AGENTSPACE_TOUCH_SECONDS are the only test-only variables; they are for
# box/windows/tests alone (D63), and unset or empty they mean the real values: the proof file above,
# and 300 seconds between stamps. A value of AGENTSPACE_TOUCH_SECONDS that is not 1 to 6 digits, or is
# 0, is 300. No task, script or file the install puts on a host sets either.

$ErrorActionPreference = 'Stop'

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

$aliveFile = [Environment]::GetEnvironmentVariable('AGENTSPACE_ALIVE_FILE')
if ([string]::IsNullOrEmpty($aliveFile)) { $aliveFile = 'C:\ProgramData\agentspace\alive' }
$intervalText = [Environment]::GetEnvironmentVariable('AGENTSPACE_TOUCH_SECONDS')
$intervalSeconds = 300
if ($null -ne $intervalText -and $intervalText -cmatch '^[0-9]{1,6}$') {
    $parsedInterval = [int]::Parse($intervalText, [Globalization.CultureInfo]::InvariantCulture)
    if ($parsedInterval -gt 0) { $intervalSeconds = $parsedInterval }
}

# Stamps the proof file: $true on success; on failure writes one line to stderr and returns $false.
function Invoke-AgentspaceStamp([bool]$Quiet) {
    try {
        if (-not (Test-Path -LiteralPath $aliveFile -PathType Leaf)) {
            if (-not $Quiet) { Write-AgentspaceError 'agentspace-touch: The proof file is missing; the install and the boot task make it.' }
            return $false
        }
        [IO.File]::SetLastWriteTimeUtc($aliveFile, [DateTime]::UtcNow)
        return $true
    } catch {
        if (-not $Quiet) { Write-AgentspaceError 'agentspace-touch: The proof file could not be stamped; no write access.' }
        return $false
    }
}

if ($args.Count -eq 0) {
    if (Invoke-AgentspaceStamp $false) { exit 0 }
    exit 1
}

if ([string]$args[0] -cne '--' -or $args.Count -lt 2) {
    Write-AgentspaceError 'Usage: agentspace-touch [-- <command> [args...]]'
    exit 2
}

# The first stamp warns when it fails; later failures stay quiet after that (one warning).
$warned = $false
if (-not (Invoke-AgentspaceStamp $false)) { $warned = $true }

# The command, by its resolved path: a name is looked up on the PATH as a shell would.
$commandName = [string]$args[1]
$resolved = $null
$found = Get-Command -Name $commandName -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -ne $found) { $resolved = $found.Source }
if ($null -eq $resolved -and (Test-Path -LiteralPath $commandName -PathType Leaf)) { $resolved = (Resolve-Path -LiteralPath $commandName).ProviderPath }
if ($null -eq $resolved) {
    Write-AgentspaceError ('agentspace-touch: ' + $commandName + ': command not found')
    exit 127
}

$commandArgs = @()
if ($args.Count -gt 2) { $commandArgs = @($args[2..($args.Count - 1)]) }
$startInfo = New-Object System.Diagnostics.ProcessStartInfo
$startInfo.FileName = $resolved
$startInfo.Arguments = (@($commandArgs | ForEach-Object { ConvertTo-AgentspaceArgument ([string]$_) }) -join ' ')
$startInfo.UseShellExecute = $false
try {
    $child = [System.Diagnostics.Process]::Start($startInfo)
} catch {
    Write-AgentspaceError ('agentspace-touch: ' + $commandName + ': the command could not be started')
    exit 127
}

# Stamps every interval until the command exits; the wait is the loop's own clock.
while (-not $child.WaitForExit($intervalSeconds * 1000)) {
    if (-not (Invoke-AgentspaceStamp $true)) {
        if (-not $warned) {
            $warned = $true
            Write-AgentspaceError 'agentspace-touch: The proof file could not be stamped; the command goes on.'
        }
    }
}
# WaitForExit with no argument waits for the redirected-output handlers; none is redirected here.
$child.WaitForExit()
exit $child.ExitCode
