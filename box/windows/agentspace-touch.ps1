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
# - With -h or --help alone it prints help on stdout and stamps nothing.
# - Any other argument shape prints a usage line on stderr and exits 2.
# - Both forms work by name from PowerShell, from the shim and by -File. By name, PowerShell takes an unquoted
#   `--` away before a script sees it, so there the first word is the command, with `--` or without it, and one
#   that starts with `-` outside help is a mistyped option: the usage line and exit 2.
# - Every argument reaches the command whole, but for one that PowerShell itself splits when it is typed there
#   unquoted, such as -name:value, which MUST be quoted there.
# - When stamping, only the command's own output reaches stdout.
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

# The words given. With -File they are read from this process's own command line, since PowerShell splits an
# argument such as -name:value in $args.
$raw = [Environment]::GetCommandLineArgs()
$at = -1
for ($i = 1; $i -lt $raw.Length; $i++) {
    if ($raw[$i] -imatch '^--?f(i(le?)?)?$') { $at = $i + 1; break }
}
$byFile = $false
if ($at -gt 0 -and $at -lt $raw.Length) {
    try { $byFile = [IO.Path]::GetFullPath($raw[$at]) -ieq [IO.Path]::GetFullPath($PSCommandPath) } catch { $byFile = $false }
}
if ($byFile) {
    $words = @($raw | Select-Object -Skip ($at + 1))
    # The words of a call by name, from the process of its own that such a call starts below.
    if ($words.Count -eq 2 -and $words[0] -ceq '--words') {
        try { $words = @([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($words[1])) -split "`0") } catch { }
    }
} else {
    # PowerShell hands a script a,b as one array, and a program the word a,b.
    $words = @($args | ForEach-Object { if ($_ -is [array]) { $_ -join ',' } else { [string]$_ } })
    if ($words.Count -gt 0 -and $words[0] -cne '--' -and -not $words[0].StartsWith('-')) { $words = @('--') + $words }
}

if ($words.Count -eq 0) {
    if (Invoke-AgentspaceStamp $false) { exit 0 }
    exit 1
}

if ($words.Count -eq 1 -and $words[0] -cin '-h', '--help') {
    @'
Record proof of life on this Windows host, once or while a command runs.
RFC 2119 keywords apply.

Usage
  agentspace-touch                         Stamp once, with no output.
  agentspace-touch -- <command> [args...]  Stamp now and every 5 minutes.
  agentspace-touch -h | --help             Print this help without stamping.

A long command during which no session writes MUST run under
agentspace-touch --. A plain SSH connection gives no proof on Windows.
After an hour without proof the host can stop even during a build.
A stamp never extends a lease's expiry.

Examples in PowerShell 7 or Git Bash
  agentspace-touch
  agentspace-touch -- pwsh -NoProfile -File build.ps1 > build.log 2>&1
  agentspace-touch -- dotnet build '-p:Configuration=Release'

The command MUST be an executable. Scripts need their interpreter.
In PowerShell, arguments like '-name:value' MUST be quoted. Git Bash
passes paths unchanged, so paths MUST use Windows form such as C:/work.
See agentspace guide windows for pipelines, lost SSH and desktop work.

Results
  A single stamp exits 0, or 1 with an error on stderr if the proof file
  is missing or unwritable. With a command, a failed stamp warns once on
  stderr and the command runs on. Its input, output, errors and exit code
  pass through. Stamps end when the command exits, even if helpers remain.
  A command that cannot start exits 127. Invalid usage exits 2.
'@
    exit 0
}

if ($words[0] -cne '--' -or $words.Count -lt 2 -or $words[1] -eq '') {
    Write-AgentspaceError 'Usage: agentspace-touch [-- <command> [args...]]'
    exit 2
}

if (-not $byFile) {
    # The command of a call by name runs under a process of its own, so that its output goes down the caller's
    # pipeline or into the caller's file. The words go as one base64 word, which every PowerShell passes whole.
    $packed = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($words -join "`0"))
    $self = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '--words', $packed)
    $shell = Join-Path $PSHOME $(if ($PSVersionTable.PSEdition -ceq 'Core') { 'pwsh.exe' } else { 'powershell.exe' })
    # Under Windows PowerShell 5.1 a line on the command's stderr is an error record when the caller redirects it.
    $ErrorActionPreference = 'Continue'
    # A process that cannot start, as with more words than a command line holds, sets no code of its own.
    $global:LASTEXITCODE = 127
    # What was piped to this script goes on to the command. The variable that holds it MUST NOT be written here by its
    # name after a dollar sign: PowerShell reads this process's own input up for any -File script that does so, and the
    # command would get none.
    $piped = $(if ($MyInvocation.ExpectingInput) { Get-Variable -Name input -ValueOnly })
    if ($MyInvocation.ExpectingInput) { $piped | & $shell @self } else { & $shell @self }
    exit $LASTEXITCODE
}

# The first stamp warns when it fails; later failures stay quiet after that (one warning).
$warned = $false
if (-not (Invoke-AgentspaceStamp $false)) { $warned = $true }

# The command, by its resolved path: a name is looked up on the PATH as a shell would.
$commandName = $words[1]
$resolved = $null
# What cannot be found is said below to be no command, and is not run.
$found = Get-Command -Name $commandName -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -ne $found) { $resolved = $found.Source }
if ($null -eq $resolved -and (Test-Path -LiteralPath $commandName -PathType Leaf)) { $resolved = (Resolve-Path -LiteralPath $commandName).ProviderPath }
if ($null -eq $resolved) {
    Write-AgentspaceError ('agentspace-touch: ' + $commandName + ': command not found')
    exit 127
}

$commandArgs = @()
if ($words.Count -gt 2) { $commandArgs = @($words[2..($words.Count - 1)]) }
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

# Stamps every interval until the command exits; the wait is the loop's own clock. Ctrl+C ends this script at the
# interval's end at the latest, and a command that ignores it runs on, so the wait goes on in the finally block: as
# with any command, the prompt comes back when it has ended.
$stampUntilExit = {
    while (-not $child.WaitForExit($intervalSeconds * 1000)) {
        if (-not (Invoke-AgentspaceStamp $true)) {
            if (-not $warned) {
                $warned = $true
                Write-AgentspaceError 'agentspace-touch: The proof file could not be stamped; the command goes on.'
            }
        }
    }
}
try { . $stampUntilExit } finally { . $stampUntilExit }
# WaitForExit with no argument waits for the redirected-output handlers; none is redirected here.
$child.WaitForExit()
exit $child.ExitCode
