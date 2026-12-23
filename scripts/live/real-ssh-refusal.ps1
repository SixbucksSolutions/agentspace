#Requires -Version 7
# ONE RUN WITH REAL SSH OF A REFUSED PORT (E1.13-T01-S04, card #0514; D191 F7). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# The keeper says a host refused the board's ports when the holder's log holds "remote port forwarding failed for listen port"
# (docs/keeper.md, "The holder's log"). Every case of the conformance suite uses a stand-in for ssh. This run shows that a real ssh, refused a
# port under ExitOnForwardFailure=yes, ends by itself with a code other than 0 and prints those words.
#
# It starts an sshd of its own on 127.0.0.1 and a free port above 1023 (never 22, 8811 or 53147), with keys and a configuration it makes under
# -Out. A first ssh asks it for one remote forward and holds it. A second ssh asks for the same forward with the keeper's options
# (-N -o ExitOnForwardFailure=yes -o ConnectTimeout=120). No configuration file of the user is read (-F none), no agent is asked, and nothing
# outside 127.0.0.1 is connected to. No system sshd is read, started, stopped or signalled. It ends only the processes it started, by their own
# handles, and removes the folder -Out with everything in it, keys and logs, whether it passed, failed or was skipped. What it prints holds no
# path, user name or key, and MAY be posted. A run that is itself killed can clean nothing: its folder, and any sshd or ssh it started, MUST then
# be removed by hand.
#
# Usage, each program by its full path, since no program is found on PATH:
#   pwsh -NoProfile -File scripts/live/real-ssh-refusal.ps1 -Ssh <ssh> -Sshd <sshd> -Out <folder that does not exist> [-Keygen <ssh-keygen>]
#     -Ssh      The client under test. For the keeper's sake it SHOULD be the ssh the installed keeper runs.
#     -Sshd     Any OpenSSH sshd. On Windows the system's sshd can refuse to run for a user who is not elevated; the sshd of Git for Windows
#               (<Git>\usr\bin\sshd.exe) MAY be given in its place.
#     -Keygen   ssh-keygen. Default: the one in the folder of -Ssh.
#     -ControlOtherPort
#               The second ssh asks for another free port, so it is not refused and the run MUST fail: a check that this script can fail.
#
# Output: PASS or FAIL lines, or one SKIPPED line when the run could not be made, then one summary line. Exit 0 when every line is PASS,
# 1 when any is FAIL, 2 when it could not run.
param(
  [Parameter(Mandatory)][string]$Ssh,
  [Parameter(Mandatory)][string]$Sshd,
  [Parameter(Mandatory)][string]$Out,
  [string]$Keygen = '',
  [switch]$ControlOtherPort
)

$ErrorActionPreference = 'Stop'
$words = 'remote port forwarding failed for listen port'
$script:passed = 0
$script:failed = 0
$script:owned = [System.Collections.Generic.List[object]]::new()
$script:ports = @()

# Text with no path, user name, address of a key or key in it.
function ConvertTo-Unnamed([string]$Text) {
  $t = $Text
  $user = [Environment]::UserName
  $t = [regex]::Replace($t, '(?i)[A-Za-z]:[\\/][^"'':\r\n]*', '<path>')
  $t = [regex]::Replace($t, '(?<![\w<])/[\w.~+-]+(/[\w.~+ -]*[\w.~+-])*/?', '<path>')
  if ($user) { $t = [regex]::Replace($t, "(?i)(?<![A-Za-z0-9])$([regex]::Escape($user))(?![A-Za-z0-9])", '<user>') }
  $t = [regex]::Replace($t, '(SHA256|MD5):\S+', '<key>')
  [regex]::Replace($t, 'AAAA[0-9A-Za-z+/=]{16,}', '<key>')
}

# The last few lines of a text, on one line, unnamed.
function Get-Tail([string]$Text) {
  $lines = @($Text -split '\r?\n' | Where-Object { $_.Trim() })
  if ($lines.Count -eq 0) { return 'It said nothing.' }
  ConvertTo-Unnamed (($lines | Select-Object -Last 4) -join ' | ')
}

function Add-Line([bool]$Ok, [string]$Text, [string]$Why = '') {
  if ($Ok) { $script:passed++; Write-Output "PASS real-ssh: $Text" }
  else { $script:failed++; Write-Output "FAIL real-ssh: $Text`: $Why" }
}

# Starts a program in $Out with its two streams read as they come, and notes it as one of this run's.
function Start-Owned([string]$File, [string[]]$Arguments) {
  $info = [System.Diagnostics.ProcessStartInfo]::new()
  $info.FileName = $File
  foreach ($a in $Arguments) { $info.ArgumentList.Add($a) }
  $info.WorkingDirectory = $script:outFull
  $info.UseShellExecute = $false
  $info.RedirectStandardInput = $true
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  $process = [System.Diagnostics.Process]::Start($info)
  $process.StandardInput.Close()
  $owned = [pscustomobject]@{ Process = $process; Out = $process.StandardOutput.ReadToEndAsync(); Err = $process.StandardError.ReadToEndAsync() }
  $script:owned.Add($owned)
  $owned
}

# Ends a program this run started, with what it started, and waits a bounded time.
function Stop-Owned($Owned) {
  try {
    if (-not $Owned.Process.HasExited) { $Owned.Process.Kill($true) }
    [void]$Owned.Process.WaitForExit(10000)
  } catch { Write-Verbose 'The process had already ended.' }
}

# What an ended program printed, both streams; a stream that does not close within 5 seconds is left out.
function Get-Printed($Owned) {
  $text = ''
  foreach ($task in $Owned.Out, $Owned.Err) { if ($task.Wait(5000)) { $text += $task.Result } }
  $text
}

# A port of 127.0.0.1 that nothing holds now.
function Get-FreePort([int[]]$Taken = @()) {
  do {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = $listener.LocalEndpoint.Port
    $listener.Stop()
  } while ($port -lt 1024 -or $port -in 8811, 53147 -or $port -in $Taken)
  $port
}

# Whether something answers at a port of 127.0.0.1.
function Test-Listening([int]$Port) {
  $client = [System.Net.Sockets.TcpClient]::new()
  try { $client.ConnectAsync('127.0.0.1', $Port).Wait(1000) -and $client.Connected } catch { $false } finally { $client.Dispose() }
}

# Waits until a port answers, the program that is to hold it ends, or the deadline passes.
function Wait-Listening([int]$Port, $Owned, [int]$Seconds) {
  $until = [DateTime]::UtcNow.AddSeconds($Seconds)
  while ([DateTime]::UtcNow -lt $until) {
    if ($Owned.Process.HasExited) { return $false }
    if (Test-Listening $Port) { return $true }
    Start-Sleep -Milliseconds 200
  }
  $false
}

# A path as this sshd reads it in its configuration: the sshd of Git for Windows takes /c/..., the system's C:/....
function ConvertTo-SshdPath([string]$Path) {
  if (-not $IsWindows) { return $Path }
  $slashed = $Path.Replace('\', '/')
  if ((Test-Path -LiteralPath (Join-Path (Split-Path -Parent $Sshd) 'msys-2.0.dll')) -and $slashed -match '^([A-Za-z]):/(.*)$') {
    return "/$($Matches[1].ToLowerInvariant())/$($Matches[2])"
  }
  $slashed
}

function New-KeyPair([string]$Name) {
  $made = Start-Owned $Keygen @('-q', '-t', 'ed25519', '-N', '', '-C', 'real-ssh-refusal', '-f', $Name)
  if (-not $made.Process.WaitForExit(30000)) { throw 'ssh-keygen did not end within 30 seconds.' }
  if ($made.Process.ExitCode -ne 0) { throw "ssh-keygen exited $($made.Process.ExitCode). $(Get-Tail (Get-Printed $made))" }
  # ssh and sshd on Windows refuse a private key that others can read.
  if ($IsWindows) {
    $sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $acl = Start-Owned (Join-Path $env:SystemRoot 'System32\icacls.exe') @($Name, '/inheritance:r', '/grant:r', "*$($sid):F")
    if (-not $acl.Process.WaitForExit(30000) -or $acl.Process.ExitCode -ne 0) { throw 'The access list of a key could not be set.' }
  }
}

function Assert-Program([string]$Name, [string]$Path) {
  if (-not [System.IO.Path]::IsPathFullyQualified($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "$Name is not the full path of a file." }
}

# A log that a program can still have open for writing, read as one text; what stopped the read when it cannot be read.
function Read-Shared([string]$Path) {
  try {
    $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete)
    try { [System.IO.StreamReader]::new($stream).ReadToEnd() } finally { $stream.Dispose() }
  } catch { "Its log could not be read: $($_.Exception.GetBaseException().GetType().Name)." }
}

# The whole run. It throws when it cannot be made.
function Invoke-Run {
  Assert-Program '-Ssh' $Ssh
  Assert-Program '-Sshd' $Sshd
  if (-not $Keygen) { $Keygen = Join-Path (Split-Path -Parent $Ssh) $(if ($IsWindows) { 'ssh-keygen.exe' } else { 'ssh-keygen' }) }
  Assert-Program '-Keygen' $Keygen
  $version = Start-Owned $Ssh @('-V')
  if ($version.Process.WaitForExit(30000)) { Write-Output "Client: $(Get-Tail (Get-Printed $version))" }

  New-KeyPair 'host_key'
  New-KeyPair 'client_key'
  Copy-Item -LiteralPath (Join-Path $script:outFull 'client_key.pub') -Destination (Join-Path $script:outFull 'authorized_keys')

  $sshdPort = Get-FreePort
  $forwardPort = Get-FreePort @($sshdPort)
  $otherPort = Get-FreePort @($sshdPort, $forwardPort)
  $script:ports = @($sshdPort, $forwardPort, $otherPort)
  $config = @(
    "Port $sshdPort"
    'ListenAddress 127.0.0.1'
    "HostKey ""$(ConvertTo-SshdPath (Join-Path $script:outFull 'host_key'))"""
    "AuthorizedKeysFile ""$(ConvertTo-SshdPath (Join-Path $script:outFull 'authorized_keys'))"""
    'PidFile none'
    'StrictModes no'
    'PubkeyAuthentication yes'
    'PasswordAuthentication no'
    'KbdInteractiveAuthentication no'
    'AllowTcpForwarding yes'
    'GatewayPorts no'
  )
  if (-not $IsWindows) { $config += 'UsePAM no' }
  [System.IO.File]::WriteAllText((Join-Path $script:outFull 'sshd_config'), ($config -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))

  $log = Join-Path $script:outFull 'sshd.log'
  $server = Start-Owned $Sshd @('-D', '-f', (ConvertTo-SshdPath (Join-Path $script:outFull 'sshd_config')), '-E', (ConvertTo-SshdPath $log))
  # What sshd said: its log, and what it printed if it has ended.
  $said = {
    Stop-Owned $server
    $text = Get-Printed $server
    if (Test-Path -LiteralPath $log) { $text += Read-Shared $log }
    Get-Tail $text
  }
  if (-not (Wait-Listening $sshdPort $server 20)) {
    $ended = if ($server.Process.HasExited) { "It exited $($server.Process.ExitCode)." } else { 'It was still running after 20 seconds.' }
    throw "sshd did not start listening. $ended $(& $said)"
  }

  $connect = @('-F', 'none', '-p', "$sshdPort", '-l', [Environment]::UserName, '-i', 'client_key', '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
    '-o', 'IdentityAgent=none', '-o', 'StrictHostKeyChecking=accept-new', '-o', 'UserKnownHostsFile=known_hosts', '-o', 'GlobalKnownHostsFile=known_hosts_global')
  $first = Start-Owned $Ssh (@('-N', '-o', 'ExitOnForwardFailure=yes', '-o', 'ConnectTimeout=30') + $connect + @('-R', "$($forwardPort):127.0.0.1:9", '127.0.0.1'))
  if (-not (Wait-Listening $forwardPort $first 40)) {
    Stop-Owned $first
    throw "The first ssh did not get its forward. ssh: $(Get-Tail (Get-Printed $first)) sshd: $(& $said)"
  }

  $asked = if ($ControlOtherPort) { $otherPort } else { $forwardPort }
  $second = Start-Owned $Ssh (@('-N', '-o', 'ExitOnForwardFailure=yes', '-o', 'ConnectTimeout=120') + $connect + @('-R', "$($asked):127.0.0.1:9", '127.0.0.1'))
  $ended = $second.Process.WaitForExit(60000)
  $held = -not $first.Process.HasExited
  if (-not $ended) { Stop-Owned $second }
  $secondText = Get-Printed $second
  Stop-Owned $first
  $firstText = Get-Printed $first

  Add-Line $ended 'The second ssh, refused the port the first holds, ends by itself' 'It was still running after 60 seconds.'
  $code = if ($ended) { $second.Process.ExitCode } else { $null }
  Add-Line ($ended -and $code -ne 0) "Its exit code is not 0$(if ($ended) { " (it is $code)" })" $(if ($ended) { 'It is 0.' } else { 'It had not ended.' })
  $line = @($secondText -split '\r?\n' | Where-Object { $_.Contains($words) }) | Select-Object -First 1
  Add-Line ([bool]$line) "It prints ""$words""$(if ($line) { ": $(ConvertTo-Unnamed $line)" })" "It printed: $(Get-Tail $secondText)"
  Add-Line ($held -and -not $firstText.Contains($words)) 'The first ssh still held its forward then, and never printed those words' "Still running: $held. It printed: $(Get-Tail $firstText)"
}

$script:outFull = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
if (Test-Path -LiteralPath $script:outFull) {
  Write-Output 'SKIPPED real-ssh: -Out exists already; it MUST name a folder that does not.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

$skipped = 0
try {
  [void](New-Item -ItemType Directory -Path $script:outFull)
  Invoke-Run
} catch {
  $skipped = 1
  Write-Output "SKIPPED real-ssh: The run could not be made: $(ConvertTo-Unnamed $_.Exception.Message)"
} finally {
  foreach ($one in $script:owned) { Stop-Owned $one }
  # The sshd of a session is not always this run's own child, and ends by itself once its client is gone.
  for ($try = 1; $try -le 40 -and @($script:ports | Where-Object { Test-Listening $_ }).Count -gt 0; $try++) { Start-Sleep -Milliseconds 250 }
  # A program just ended can hold its log for a moment on Windows.
  for ($try = 1; $try -le 20 -and (Test-Path -LiteralPath $script:outFull); $try++) {
    try { Remove-Item -LiteralPath $script:outFull -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 250 }
  }
}

$left = @($script:owned | Where-Object { -not $_.Process.HasExited }).Count
if ($left -gt 0) { Add-Line $false 'No process this run started is left' "$left still run(s)." }
if (@($script:ports | Where-Object { Test-Listening $_ }).Count -gt 0) { Add-Line $false 'Nothing answers at a port of this run' 'One still answers, so a program of this run is left.' }
if (Test-Path -LiteralPath $script:outFull) { Add-Line $false 'The folder this run made is removed' 'It is still there: it holds keys and logs, so it MUST be deleted by hand.' }
Write-Output "$($script:passed) passed, $($script:failed) failed, $skipped skipped"
if ($script:failed -gt 0) { exit 1 }
if ($skipped -gt 0) { exit 2 }
exit 0
