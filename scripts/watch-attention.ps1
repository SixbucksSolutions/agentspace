#Requires -Version 7.5
# watch-attention.ps1: the keeper session hears what needs a look (E1.20-T01-S03, #0680; D252 A19). The
# keeper session runs it on the laptop under a Monitor. It follows attention.log, which the keeper program
# writes, and looks each minute whether the keeper program runs, which that program cannot say of itself.
# Process tool, not product (D28). PowerShell, since the keeper program runs on Windows alone.
#
#   pwsh -NoProfile -File scripts\watch-attention.ps1 [-WindowMinutes <n>] [-KeeperExe <path>]
#     [-LookSeconds <n>] [-KeeperSeconds <n>]
#
# RFC 2119 keywords; the capitals are load-bearing.
# - It only reads. It MUST NOT write, start or stop anything.
# - When it is armed it prints each thing that has begun and is not over, so none that still needs a look is
#   missed. After that it prints each new line once, as it stands. An `over` that is written between two
#   windows is not printed: its thing is no longer among those that are still open.
# - The keeper program is known by its full path, never by its name alone. Its logon task starts it again
#   each minute by itself, so it is said not to run only when three more looks after the first that missed
#   it, three minutes, have not found it either, and once more when it runs again.
# - It ends itself after WindowMinutes, before a Monitor's 30-minute expiry, and says so. The keeper
#   re-arms it on that line.
# - The log is in AGENTSPACE_STATE_DIR when set and not empty, else in %USERPROFILE%\.agentspace. One that
#   is missing has no lines yet, and is no failure.
param(
  [double]$WindowMinutes = 28,
  [string]$KeeperExe = '',
  [double]$LookSeconds = 5,
  [double]$KeeperSeconds = 60
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0

$utf8 = [Text.UTF8Encoding]::new($false)
$lineForm = '\A\S+ (?<word>waiting|unreadable|no-board) (?<end>begun|over) lease=(?<lease>\S+) project=\S+ host=(?<host>\S+) reason='
# The guard's two words name the end of a whole hold, which can cover several leases.
$diskForm = '\A\S+ (?<word>ending|disks) (?<end>begun|over) end=(?<due>\S+) project=\S+ host=(?<host>\S+) reason='
# A question has no closing line. Repeat the last hour on startup so a gap between windows loses none.
$limitForm = '\A(?<at>[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z) limit project=[a-z0-9-]{1,32} request=[0-9]+ (?:most_hosts|largest_size|gpus|most_disk_gib|most_copies) asked=[0-9a-z]+ limit=[0-9a-z,]+\z'
# How much of the log has been read, in bytes, and always to the end of a line.
$script:readTo = [long]0
$script:saidUnreadable = $false
$script:keeperMissed = 0
$script:keeperSaid = $false

# Flushed for each line, or a Monitor would get them all at the window's end.
function Write-WatchLine([string]$Text) {
  [Console]::Out.WriteLine($Text)
  [Console]::Out.Flush()
}

# The whole lines written since the last read. A log that is now shorter was replaced, and is read from its
# start. A last line that has no line feed yet is left for the next read.
function Read-NewLine([string]$Path) {
  if (-not [IO.File]::Exists($Path)) { $script:readTo = 0; return }
  $share = [IO.FileShare]'ReadWrite, Delete'
  $stream = [IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
  try {
    if ($stream.Length -lt $script:readTo) { $script:readTo = 0 }
    $bytes = [byte[]]::new($stream.Length - $script:readTo)
    [void]$stream.Seek($script:readTo, [IO.SeekOrigin]::Begin)
    $stream.ReadExactly($bytes, 0, $bytes.Length)
  } finally { $stream.Dispose() }
  $end = [Array]::LastIndexOf($bytes, [byte]10)
  if ($end -lt 0) { return }
  $script:readTo += $end + 1
  $utf8.GetString($bytes, 0, $end).Split("`n") | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_ -match $lineForm -or $_ -cmatch $diskForm -or $_ -cmatch $limitForm }
}

# A read that fails is said once, until one works again. It gives no line then, and the next read finds them.
function Read-Attention([string]$Path) {
  try {
    $lines = @(Read-NewLine $Path)
    $script:saidUnreadable = $false
    return $lines
  } catch {
    if (-not $script:saidUnreadable) { Write-WatchLine 'ATTENTION WATCH cannot read attention.log; it goes on trying' }
    $script:saidUnreadable = $true
    return @()
  }
}

# The begun lines that no later line ends, in the log's order. A lease is the key of `waiting`, a host of the
# other keeper words. The guard names the host and the end.
function Select-OpenLine([string[]]$Lines) {
  $open = [ordered]@{}
  foreach ($line in $Lines) {
    if ($line -cmatch $diskForm) {
      $of = "$($Matches['host']) $($Matches['due'])"
    } elseif ($line -match $lineForm) {
      $of = if ($Matches['word'] -ceq 'waiting') { $Matches['lease'] } else { $Matches['host'] }
    } else { continue }
    $key = "$($Matches['word']) $of"
    if ($Matches['end'] -ceq 'begun') { $open[$key] = $line } else { $open.Remove($key) }
  }
  $open.Values
}

# Whether a program runs whose file is $Path. One whose path cannot be read is not taken for it.
function Test-KeeperRunning([string]$Path) {
  $name = [IO.Path]::GetFileNameWithoutExtension($Path)
  $same = if ($IsWindows) { [StringComparison]::OrdinalIgnoreCase } else { [StringComparison]::Ordinal }
  foreach ($process in @(Get-Process -Name $name -ErrorAction SilentlyContinue)) {
    $file = try { [string]$process.Path } catch { '' }
    if ([string]::Equals($file, $Path, $same)) { return $true }
  }
  return $false
}

function Show-Keeper {
  if (Test-KeeperRunning $KeeperExe) {
    if ($script:keeperSaid) { Write-WatchLine 'The keeper program runs again' }
    $script:keeperMissed = 0
    $script:keeperSaid = $false
    return
  }
  $script:keeperMissed++
  if ($script:keeperMissed -ge 4 -and -not $script:keeperSaid) {
    Write-WatchLine 'KEEPER NOT RUNNING: agentspace-keeper.exe has not been found for 3 minutes, so nobody tries a waiting lease again, no board is held and nothing is written to attention.log'
    $script:keeperSaid = $true
  }
}

try {
  $stateDir = [string]$env:AGENTSPACE_STATE_DIR
  $agentspace = if ([string]$env:USERPROFILE -cne '') { Join-Path $env:USERPROFILE '.agentspace' } else { '' }
  if ($stateDir -ceq '') { $stateDir = $agentspace }
  if ($KeeperExe -ceq '' -and $agentspace -cne '') { $KeeperExe = Join-Path (Join-Path $agentspace 'bin') 'agentspace-keeper.exe' }
  if ($stateDir -ceq '' -or $KeeperExe -ceq '') { throw [InvalidOperationException]::new() }
  $log = Join-Path $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($stateDir) 'attention.log'

  $clock = [Diagnostics.Stopwatch]::StartNew()
  $minutes = $WindowMinutes.ToString([Globalization.CultureInfo]::InvariantCulture)
  Write-WatchLine "Armed: following attention.log and the keeper program; this window ends after $minutes minutes"
  # What is open is known only once a read has worked, which may not be the first.
  $first = $true
  $keeperDue = [double]0
  while ($clock.Elapsed.TotalMinutes -lt $WindowMinutes) {
    $lines = @(Read-Attention $log)
    if ($first -and -not $script:saidUnreadable) {
      foreach ($line in @(Select-OpenLine $lines)) { Write-WatchLine "Still open: $line" }
      $since = [DateTime]::UtcNow.AddHours(-1).ToString('yyyy-MM-ddTHH:mm:ssZ', [Globalization.CultureInfo]::InvariantCulture)
      foreach ($line in $lines) {
        if ($line -cmatch $limitForm -and $Matches['at'] -cge $since) { Write-WatchLine $line }
      }
      $first = $false
    } else {
      foreach ($line in $lines) { Write-WatchLine $line }
    }
    if ($clock.Elapsed.TotalSeconds -ge $keeperDue) {
      Show-Keeper
      $keeperDue = $clock.Elapsed.TotalSeconds + $KeeperSeconds
    }
    Start-Sleep -Milliseconds ([int]($LookSeconds * 1000))
  }
  Write-WatchLine "ATTENTION WATCH window ended after $minutes minutes; re-arm it"
  exit 0
} catch {
  Write-WatchLine "ATTENTION WATCH failed: $($_.Exception.GetType().Name)"
  exit 1
}
