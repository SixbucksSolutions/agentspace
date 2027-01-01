#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The shared helpers of box/windows/tests/ (E0.12-T03-S07, #0260; D96; docs/operator.md, "Windows
# hosts", "The tests' seams"). Every test file dot-sources this one, and it dot-sources the
# conformance harness (conformance/lease-cli/harness.ps1) for its home rules, its process starter,
# its result lines and the shared mask.
#
# - A test MUST run each script as a separate pwsh 7 process, in a throwaway home made here under
#   the temp folder in the harness's own form (agentspace-conformance-<12 hex>), holding the harness's
#   owner lock and made after the run's sweep (New-ConformanceHomeRoot; D147 E3), with USERPROFILE,
#   HOME, LOCALAPPDATA and APPDATA moved into it by the harness's child environment, and with the
#   script's seam variables the only agentspace ones set. The seams are operator.md's, and none is
#   named *_CMD.
# - A test MUST NOT touch the real registry, scheduled tasks, services, firewall, users, time zone,
#   shutdown, Windows Update or sshd. Each is reached only through a stand-in the seams name. As a
#   last net under a script that does not honour its seam, a shutdown.exe that does nothing is put
#   first on the child's PATH.
# - Every write and delete a test makes goes through Assert-ConformancePath at the call.
# - A test MUST NOT print the values of an environment. A reason that quotes captured text passes
#   through ConvertTo-ConformanceMasked before it is printed (Test-WtCase does it for every reason).
# - Every scratch file is inside the throwaway home, and a test removes the home in a finally.
# - A test MUST NOT judge by a folder, a list or a time that something else writes to (#0631). Whether a script
#   went to the machine's own agentspace folder is told by the refusal watch (below), never by that folder's state.

$script:WtTestsDir = $PSScriptRoot
$script:WtPart = '*'
$script:WtRepoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..'))
. (Join-Path $script:WtRepoRoot 'conformance\lease-cli\harness.ps1')

$script:WtPwsh = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
$script:WtUtf8 = [Text.UTF8Encoding]::new($false)
# A watch of a run that is over MUST NOT be left to a process this one starts: PowerShell 7 ends at once when the
# library it is told to load is gone. So it is taken off here, and again when a home is removed.
$env:DOTNET_STARTUP_HOOKS = $null
$script:WtRemoveHome = ${function:Remove-ConformanceHome}
function Remove-ConformanceHome {
  param([Parameter(Mandatory)]$ConformanceHome)
  $env:DOTNET_STARTUP_HOOKS = $null
  & $script:WtRemoveHome -ConformanceHome $ConformanceHome
}

# Resolves the folder of the scripts under test: the -ScriptDir a test was given, or box/windows beside
# the tests. A plant proof gives a copy under target\s07test\planted-*.
function Resolve-WtScriptDir {
  param([string]$Given)
  if ([string]::IsNullOrWhiteSpace($Given)) { $Given = Join-Path $script:WtTestsDir '..' }
  return [IO.Path]::GetFullPath($Given)
}

# --- The refusal watch (#0631; docs/conformance.md, "The last look") ------------------------------------------------
#
# A library that every PowerShell 7 started in a home loads before its first line, by .NET's own
# DOTNET_STARTUP_HOOKS. It hears of each exception as it is thrown, so one that a script catches, or that
# -ErrorAction Ignore drops, is heard too. It adds lines to a file of its own process in its folder, and does
# nothing else: <UTC ticks>|<word>|<script>|<message>, the word being
#   loaded    The process has the watch.
#   named     A refusal, or a path that is not there, whose message names the machine's agentspace folder.
#   denied    An access refusal that names no path, as Windows gives for a move or a replace of a file, or a change
#             of its access rules.
#   nowhere   The same for a move to a folder that is not there.
# The last two are noted only under a script's own line or cmdlet: PowerShell moves files of its own cache from a
# background thread. With WT_LEAK_WATCH_CONTROL set, for the control alone, each word starts with `control-`.
#
# It MUST NOT be loaded into the test's own process, which could then not remove its home.
$script:WtWatchName = 'leak-watch'
$script:WtWatchHome = $null
$script:WtWatchFolder = $null
$script:WtWatchSource = @'
using System;
using System.Diagnostics;
using System.IO;
using System.Security;
using System.Text;

internal class StartupHook {
  static readonly object gate = new object();
  static string file, prefix, script = "a command";
  [ThreadStatic] static bool busy;
  [ThreadStatic] static Exception last;

  public static void Initialize() {
    try {
      file = Path.Combine(Path.GetDirectoryName(typeof(StartupHook).Assembly.Location), "notes-" + Environment.ProcessId + ".txt");
      prefix = string.IsNullOrEmpty(Environment.GetEnvironmentVariable("WT_LEAK_WATCH_CONTROL")) ? "" : "control-";
      string[] args = Environment.GetCommandLineArgs();
      for (int i = 1; i + 1 < args.Length; i++) {
        if (args[i].Equals("-File", StringComparison.OrdinalIgnoreCase)) { script = Path.GetFileName(args[i + 1]); break; }
      }
      AppDomain.CurrentDomain.FirstChanceException += (sender, e) => Look(e.Exception);
      Note("loaded", "");
    } catch { }
  }

  static void Look(Exception x) {
    // What this handler throws itself, and the same exception thrown again, are not looked at.
    if (busy || ReferenceEquals(x, last)) return;
    busy = true;
    try {
      if (!(x is IOException || x is UnauthorizedAccessException || x is SecurityException)) return;
      last = x;
      if (NamesFolder(x.Message)) Note("named", x.Message);
      else if ((x.Message == "Access to the path is denied." || x.Message == "Attempted to perform an unauthorized operation.") && UnderScript()) Note("denied", x.Message);
      else if (x.Message == "Could not find a part of the path." && UnderScript()) Note("nowhere", x.Message);
    } catch { } finally { busy = false; }
  }

  static bool NamesFolder(string message) {
    const string folder = @"\ProgramData\agentspace";
    string text = message.Replace('/', '\\');
    for (int at = 0; (at = text.IndexOf(folder, at, StringComparison.OrdinalIgnoreCase)) >= 0; ) {
      at += folder.Length;
      if (at == text.Length || "\\'\" ".IndexOf(text[at]) >= 0) return true;
    }
    return false;
  }

  static bool UnderScript() {
    return new StackTrace(false).ToString().Contains("System.Management.Automation.Runspaces.LocalPipeline.InvokeHelper");
  }

  static void Note(string word, string message) {
    string line = DateTime.UtcNow.Ticks + "|" + prefix + word + "|" + script + "|" + message.Replace('\r', ' ').Replace('\n', ' ') + "\n";
    byte[] bytes = Encoding.UTF8.GetBytes(line);
    lock (gate) {
      // A test MAY be reading the home's files at this moment, so a write that is refused is tried again.
      for (int left = 20; ; left--) {
        try {
          using (var stream = new FileStream(file, FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) stream.Write(bytes, 0, bytes.Length);
          return;
        } catch (IOException) { if (left == 0) throw; }
        System.Threading.Thread.Sleep(25);
      }
    }
  }
}
'@

# Builds the watch in the home and names it for every process this test starts from now on, until the home goes.
function Start-WtWatch {
  param([Parameter(Mandatory)]$TestHome)
  $folder = New-WtFolder -TestHome $TestHome -Path (Join-Path $TestHome.Root $script:WtWatchName)
  $library = Assert-ConformancePath -ConformanceHome $TestHome -Path (Join-Path $folder 'WtLeakWatch.dll')
  Add-Type -TypeDefinition $script:WtWatchSource -OutputAssembly $library -OutputType Library -ErrorAction Stop
  $script:WtWatchHome = $TestHome
  $script:WtWatchFolder = $folder
  $env:DOTNET_STARTUP_HOOKS = $library
}

# True for a home's watch folder and for what is directly in it. A snapshot leaves them out, since every
# PowerShell a test starts writes there.
function Test-WtWatchPath {
  param([Parameter(Mandatory)][string]$Path)
  foreach ($p in @($Path, (Split-Path -Parent $Path))) {
    if ((Split-Path -Leaf $p) -ceq $script:WtWatchName -and (Test-ConformanceHomeForm (Split-Path -Leaf (Split-Path -Parent $p)))) { return $true }
  }
  return $false
}

# The watch's notes, the oldest first. A process that still runs MAY be writing its file, so nothing is locked.
function Get-WtWatchNotes {
  if ([string]::IsNullOrEmpty($script:WtWatchFolder)) { throw 'The refusal watch was not started: New-WtHome starts it' }
  $notes = @(foreach ($file in [IO.Directory]::GetFiles($script:WtWatchFolder, 'notes-*.txt')) {
    $stream = [IO.FileStream]::new($file, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    $reader = [IO.StreamReader]::new($stream, $script:WtUtf8)
    try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
    foreach ($line in @(Get-WtLines -Text $text)) {
      $part = $line -split '\|', 4
      if ($part.Count -eq 4) { [pscustomobject]@{ Ticks = [long]$part[0]; Word = $part[1]; Script = $part[2]; Message = $part[3] } }
    }
  })
  return @($notes | Sort-Object -Property Ticks -Stable)
}

# How many processes this test started loaded the watch, the control left out.
function Get-WtWatchedCount { return @(Get-WtWatchNotes | Where-Object { $_.Word -ceq 'loaded' }).Count }

# What the scripts under test did in the machine's agentspace folder, one line each, the oldest first; none is a
# sound run. $Before is Get-WtRealMark's answer. A refusal that names no path counts as well, though it MAY be of
# another folder, and its line says so: a move into the machine's folder shows itself in no other way. An access
# refusal of that kind counts only where the folder is there to refuse.
function Get-WtLeaks {
  param([Parameter(Mandatory)][string]$Before)
  $words = @('named', 'nowhere')
  if ($Before -cne 'absent') { $words += 'denied' }
  foreach ($note in @(Get-WtWatchNotes | Where-Object { $words -ccontains $_.Word })) {
    '{0}: {1}{2}' -f $note.Script, $note.Message, $(if ($note.Word -cne 'named') { ' (A move, a replace or a change of access rules, which names no path, so it could be of another folder)' })
  }
  if ($Before -ceq 'absent' -and (Test-Path -LiteralPath (Get-WtMachineFolder))) { 'The folder was not there when this file began, and is now' }
}

# Makes a throwaway home as the harness does, with no CA: these tests start no operator. The refusal watch starts
# with it, last, so every PowerShell 7 the test starts afterwards is watched.
function New-WtHome {
  $root = Join-Path $env:TEMP ('agentspace-conformance-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
  $userProfile = Join-Path $root 'home'
  $h = [pscustomobject]@{
    Root = $root
    UserProfile = $userProfile
    StateDir = Join-Path $userProfile '.agentspace\state'
    SshDir = Join-Path $userProfile '.ssh'
    CaReady = $false
    CaReason = 'These tests need no CA'
    Counter = 0
    GuardBin = Join-Path $root 'guard-bin'
  }
  # The root and its owner lock, after the run's sweep, as the harness makes them (New-ConformanceHomeRoot;
  # E1.4-T04-S03, #0411; D147 E3). It is made before the try below, whose cleanup never takes a folder this run
  # did not make; Remove-ConformanceHome releases the lock when it removes the home. When the root was made and its
  # lock could not be, New-ConformanceHomeRoot has printed its FAIL line and thrown: the run stops, and the folder
  # this run made goes by its own removal (Remove-ConformanceHome, its checks and its retries), D144 C10's
  # end-of-run cleanup and never a sweep, before the throw goes on.
  try {
    [void](New-ConformanceHomeRoot -Root $root)
  } catch {
    if (Test-ConformanceHomeMade -Root $root) { try { Remove-ConformanceHome -ConformanceHome $h } catch { } }
    throw
  }
  try {
    foreach ($d in @($userProfile, $h.StateDir, $h.SshDir, (Join-Path $userProfile 'AppData\Local'), (Join-Path $userProfile 'AppData\Roaming'), $h.GuardBin, (Join-Path $root 'cases'))) {
      New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $d) | Out-Null
    }
    # An inert program under the name shutdown.exe (where.exe, which rejects these arguments and
    # changes nothing), first on the child's PATH: a script that ignored its seam would meet it.
    Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\where.exe') -Destination (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $h.GuardBin 'shutdown.exe'))
    Start-WtWatch -TestHome $h
  } catch {
    try { [void](Unlock-ConformanceHome -Root $root); if (Test-Path -LiteralPath (Assert-ConformanceHomeRoot -Root $root)) { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $root) -Recurse -Force -ErrorAction SilentlyContinue } } catch { }
    throw
  }
  return $h
}

# A fresh folder for one case, inside the home.
function New-WtCase {
  param([Parameter(Mandatory)]$TestHome)
  $TestHome.Counter = $TestHome.Counter + 1
  $dir = Assert-ConformancePath -ConformanceHome $TestHome -Path (Join-Path $TestHome.Root ('cases\c{0:D3}' -f $TestHome.Counter))
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  return $dir
}

function New-WtFolder {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path)
  $full = Assert-ConformancePath -ConformanceHome $TestHome -Path $Path
  New-Item -ItemType Directory -Force -Path $full | Out-Null
  return $full
}

function Get-WtUnixNow { return [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }

# Writes a file, with its last write time set to a Unix time when one is given.
function Write-WtBytes {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][AllowEmptyCollection()][byte[]]$Bytes, [Nullable[long]]$WrittenUnix = $null)
  $full = Assert-ConformancePath -ConformanceHome $TestHome -Path $Path
  $dir = Split-Path -Parent $full
  if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $TestHome -Path $dir) | Out-Null }
  [IO.File]::WriteAllBytes($full, $Bytes)
  if ($null -ne $WrittenUnix) { [IO.File]::SetLastWriteTimeUtc($full, [DateTimeOffset]::FromUnixTimeSeconds([long]$WrittenUnix).UtcDateTime) }
}

# Writes text as ASCII/UTF-8 bytes exactly (a test spells its own line endings).
function Write-WtText {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Nullable[long]]$WrittenUnix = $null)
  Write-WtBytes -TestHome $TestHome -Path $Path -Bytes $script:WtUtf8.GetBytes($Text) -WrittenUnix $WrittenUnix
}

function Set-WtWritten {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][long]$WrittenUnix)
  $full = Assert-ConformancePath -ConformanceHome $TestHome -Path $Path
  [IO.File]::SetLastWriteTimeUtc($full, [DateTimeOffset]::FromUnixTimeSeconds($WrittenUnix).UtcDateTime)
}

function Remove-WtFile {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path)
  $full = Assert-ConformancePath -ConformanceHome $TestHome -Path $Path
  if (Test-Path -LiteralPath $full) { Remove-Item -LiteralPath $full -Force -Recurse }
}

function Read-WtBytes { param([Parameter(Mandatory)][string]$Path) return , [IO.File]::ReadAllBytes($Path) }

function Read-WtText { param([Parameter(Mandatory)][string]$Path) return $script:WtUtf8.GetString([IO.File]::ReadAllBytes($Path)) }

function Test-WtBytesEqual {
  param([byte[]]$Left, [byte[]]$Right)
  if ($null -eq $Left) { $Left = [byte[]]@() }
  if ($null -eq $Right) { $Right = [byte[]]@() }
  return [System.Linq.Enumerable]::SequenceEqual($Left, $Right)
}

# Bytes as printable text for a reason: control and non-ASCII bytes as \xNN, cut at 300 characters.
function Format-WtBytes {
  param([byte[]]$Bytes)
  if ($null -eq $Bytes) { return '(none)' }
  $sb = [Text.StringBuilder]::new()
  foreach ($b in $Bytes) {
    if ($b -eq 10) { [void]$sb.Append('\n') } elseif ($b -eq 13) { [void]$sb.Append('\r') }
    elseif ($b -ge 32 -and $b -lt 127) { [void]$sb.Append([char]$b) } else { [void]$sb.Append(('\x{0:X2}' -f $b)) }
  }
  $t = $sb.ToString()
  if ($t.Length -gt 300) { $t = $t.Substring(0, 300) + '...' }
  return $t
}

# The names in a folder, sorted, bare.
function Get-WtNames {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) { return @() }
  return @(Get-ChildItem -LiteralPath $Path -Force -Name | Sort-Object)
}

# A snapshot of a folder tree for before-and-after: relative path, size and a hash of each file. A home's
# owner lock, which the run holds open, is left out (Test-ConformanceHomeLockFile; D147 E3), and so is its
# watch folder (Test-WtWatchPath).
function Get-WtSnapshot {
  param([Parameter(Mandatory)][string]$Path)
  $root = [IO.Path]::GetFullPath($Path).TrimEnd('\')
  $rows = [Collections.Generic.List[string]]::new()
  if (Test-Path -LiteralPath $root) {
    foreach ($f in (Get-ChildItem -LiteralPath $root -Recurse -Force -File | Sort-Object FullName)) {
      if ((Test-ConformanceHomeLockFile -Path $f.FullName) -or (Test-WtWatchPath -Path $f.FullName)) { continue }
      $rel = $f.FullName.Substring($root.Length)
      $rows.Add($rel + '|' + (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash)
    }
    foreach ($d in (Get-ChildItem -LiteralPath $root -Recurse -Force -Directory | Sort-Object FullName)) {
      if (Test-WtWatchPath -Path $d.FullName) { continue }
      $rows.Add($d.FullName.Substring($root.Length) + '|dir')
    }
  }
  return ($rows -join "`n")
}

# Runs one script as a pwsh 7 process in the home. $Seam maps variable names to values, a null value
# leaving the variable unset. The harness's child environment removes every other AGENTSPACE_* name.
function Invoke-WtScript {
  param(
    [Parameter(Mandatory)]$TestHome,
    [Parameter(Mandatory)][string]$ScriptPath,
    [hashtable]$Seam = @{},
    [string[]]$Arguments = @(),
    [int]$TimeoutSeconds = 120
  )
  $override = @{}
  foreach ($k in $Seam.Keys) { $override[$k] = $Seam[$k] }
  $override['PATH'] = $TestHome.GuardBin + ';' + $env:PATH
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $TestHome -Override $override
  $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $ScriptPath) + $Arguments
  return Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments $argList -ChildEnvironment $childEnv -TimeoutSeconds $TimeoutSeconds -WorkingDirectory $TestHome.UserProfile
}

# Non-empty lines of a text, a trailing CR of each removed.
function Get-WtLines {
  param([AllowEmptyString()][string]$Text)
  if ([string]::IsNullOrEmpty($Text)) { return @() }
  return @($Text -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_ -ne '' })
}

# A marker or a poweroff-form file: one line, a Unix time as decimal digits, and one LF. Returns the
# time, or $null when the file is missing, and throws when it is not in that form.
function Read-WtUnixLine {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
  $t = Read-WtText -Path $Path
  if ($t -notmatch '^\d{9,12}\n$') { throw ("The file {0} is not one Unix time and one LF: {1}" -f (Split-Path -Leaf $Path), (Format-WtBytes ([IO.File]::ReadAllBytes($Path)))) }
  return [long]($t.Trim())
}

# The laptop's h:mm and am or pm for a Unix time, in the zone read at the moment.
function Format-WtClock {
  param([Parameter(Mandatory)][long]$Unix)
  $t = [DateTimeOffset]::FromUnixTimeSeconds($Unix).ToLocalTime()
  return $t.ToString('h:mmtt', [Globalization.CultureInfo]::InvariantCulture).ToLowerInvariant()
}

function Write-WtJson {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)]$Object)
  $json = $Object | ConvertTo-Json -Depth 8 -Compress
  Write-WtText -TestHome $TestHome -Path $Path -Text $json
}

function Assert-Wt {
  param([Parameter(Mandatory)][bool]$Condition, [Parameter(Mandatory)][string]$Message)
  if (-not $Condition) { throw $Message }
}

function Assert-WtEqual {
  param($Actual, $Expected, [Parameter(Mandatory)][string]$What)
  if ($Actual -cne $Expected) { throw ("{0}: expected '{1}', got '{2}'" -f $What, $Expected, $Actual) }
}

function Assert-WtBytes {
  param([byte[]]$Actual, [byte[]]$Expected, [Parameter(Mandatory)][string]$What)
  if (-not (Test-WtBytesEqual -Left $Actual -Right $Expected)) {
    throw ("{0}: expected {1}, got {2}" -f $What, (Format-WtBytes $Expected), (Format-WtBytes $Actual))
  }
}

function Assert-WtScriptExists {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw ("The script under test is missing: {0}" -f (Split-Path -Leaf $Path)) }
}

# Runs one case: a PASS when the body returns without throwing, else a FAIL with the thrown message,
# masked and then cut.
function Test-WtCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][scriptblock]$Body, [switch]$CheckEachPart)
  # A test file's -Only (a regular expression on the case's name) runs the matching cases alone, so
  # that a plant proof runs the cases that show its plant, not the whole file.
  if (-not [string]::IsNullOrEmpty($global:WtOnly) -and $Name -notmatch $global:WtOnly) { return }
  # Every part checks that its scripts stayed inside their seam. Only one counts the pass.
  $selected = $Name -like $script:WtPart
  if (-not $selected -and -not $CheckEachPart) { return }
  try {
    & $Body | Out-Null
    if ($selected) { Write-ConformanceResult -Name $Name -Status PASS }
  } catch {
    $reason = ConvertTo-ConformanceMasked ([string]$_.Exception.Message)
    if ($reason.Length -gt 700) { $reason = $reason.Substring(0, 700) + '...' }
    Write-ConformanceResult -Name $Name -Status FAIL -Reason $reason
  }
}

# What every seam-in-part case asserts: exit 1, the message on stderr, nothing written. $Variables MUST
# be the row's names in the order operator.md's table gives them: the message is one stderr line, the
# row's names joined with ', ' in that order (pin P13 of v0.12-T03).
# A copy of a guarded script cut right after its account guard, in the throwaway home, for a script that
# MUST NOT be started on the laptop without its seam (agentspace-dcv.ps1, #0549: DCV and Tailscale may
# really be installed there). It holds the script's own text up to the end of the guard and then exit 99,
# so a run shows what the script answers before it does anything, and nothing after the guard is in it.
function New-WtGuardOnlyCopy {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Path)
  $parseErrors = $null
  $ast = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$null, [ref]$parseErrors)
  if (@($parseErrors).Count -gt 0) { throw 'Not cut: the script does not parse' }
  $guard = @($ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.IfStatementAst] -and $_.Clauses[0].Item1.Extent.Text.StartsWith('-not $underSeam -and ', [StringComparison]::Ordinal) })
  if ($guard.Count -ne 1) { throw ('Not cut: the script MUST hold one account guard, and holds {0}' -f $guard.Count) }
  $copy = Join-Path $TestHome.Root ('guard-only-' + [IO.Path]::GetFileName($Path))
  Write-WtText -TestHome $TestHome -Path $copy -Text ($ast.Extent.Text.Substring(0, $guard[0].Extent.EndOffset) + "`r`nexit 99`r`n")
  return $copy
}

function Assert-WtSeamRefusal {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][string]$ScriptName, [Parameter(Mandatory)][string[]]$Variables)
  Assert-Wt ($Result.ExitCode -eq 1) ("A seam set in part MUST exit 1, got {0}. stderr: {1}" -f $Result.ExitCode, $Result.Stderr)
  $tail = ' are set together or not at all; nothing was done'
  Assert-Wt ($Result.Stderr.Contains($ScriptName + ': ')) ("stderr MUST start the message with '{0}: ': {1}" -f $ScriptName, $Result.Stderr)
  Assert-Wt ($Result.Stderr.Contains($tail)) ("stderr MUST end the message with '{0}': {1}" -f $tail.Trim(), $Result.Stderr)
  foreach ($v in $Variables) { Assert-Wt ($Result.Stderr.Contains($v)) ("The message MUST name {0}: {1}" -f $v, $Result.Stderr) }
  $want = $ScriptName + ': ' + ($Variables -join ', ') + $tail
  Assert-Wt (@(Get-WtLines -Text $Result.Stderr) -ccontains $want) ("stderr MUST hold the line '{0}', the row's names joined with ', ' in the table's order: {1}" -f $want, $Result.Stderr)
  Assert-Wt (-not $Result.Stdout.Contains('are set together')) 'The message MUST be on stderr, not stdout'
}

# --- The idle check's case builder (shared by the two idle test files) ------------------------------

# The cases' own settings file: HORIZON_GRACE_MINUTES alone (D156 T8: the proof stop's 60 minutes is fixed
# and no setting moves it, so IDLE_MINUTES and BUSY_CPU_SECONDS are gone from idle.conf).
$script:WtIdleConf = "HORIZON_GRACE_MINUTES=15`n"

# A case folder with a state folder, a settings file, and a facts file for a host with no session, no patch
# run and no proof but its boot, booted 3 hours ago, whose proof file (alive) and projects folder do not
# exist yet: each case that needs them makes them (Set-WtAlive, Add-WtTranscript). $Facts members replace
# the defaults.
function New-WtIdle {
  param([Parameter(Mandatory)]$TestHome, [AllowEmptyString()][string]$Conf = $script:WtIdleConf, [switch]$NoConf)
  $dir = New-WtCase -TestHome $TestHome
  $now = Get-WtUnixNow
  $c = [pscustomobject]@{
    Dir = $dir
    State = New-WtFolder -TestHome $TestHome -Path (Join-Path $dir 'state')
    ConfPath = Join-Path $dir 'idle.conf'
    FactsPath = Join-Path $dir 'facts.json'
    Alive = Join-Path $dir 'alive'
    Projects = Join-Path $dir 'projects'
    Now = $now
    Boot = $now - 10800
    Facts = [ordered]@{ boot = $now - 10800; ssh_connections = 0; workers = @(); patch_running = $false; alive_file = (Join-Path $dir 'alive'); projects = (Join-Path $dir 'projects') }
  }
  if (-not $NoConf) { Write-WtText -TestHome $TestHome -Path $c.ConfPath -Text $Conf }
  Write-WtJson -TestHome $TestHome -Path $c.FactsPath -Object $c.Facts
  return $c
}

# --- A look that fails is no answer (D122; #0667) ---
# What a cmdlet says when there is none, and when its question failed, for a stand-in. Like a cmdlet it does what its
# caller's -ErrorAction asks, so a caller that asks for silence gets it.
$script:WtLookNone = 'Write-Error -Message ''None'' -Category ObjectNotFound -ErrorAction $ErrorAction'
$script:WtLookFails = 'Write-Error -Message ''The question failed'' -Category ConnectionError -ErrorAction $ErrorAction'

# Runs Call over the named functions of a script, taken from its parse tree alone, with a function in place of each
# cmdlet that StandIn names, whose value is its body.
function Invoke-WtHostLook {
  param([Parameter(Mandatory)][string]$ScriptPath, [Parameter(Mandatory)][string[]]$Names, [Parameter(Mandatory)][string]$Call, [hashtable]$StandIn = @{})
  $tree = [Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$null, [ref]$null)
  $text = foreach ($name in $Names) {
    $found = @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ieq $name }, $true))
    if ($found.Count -ne 1) { throw "The script MUST define $name once" }
    $found[0].Extent.Text
  }
  $takes = 'param($State, $LocalPort, $RemotePort, $OwningProcess, $Name, $ClassName, $Filter, $TaskPath, $TaskName, $DisplayName, [switch]$IncludeUserName, $ErrorAction)'
  $stands = foreach ($name in $StandIn.Keys) { "function $name { $takes $($StandIn[$name]) }" }
  return & ([scriptblock]::Create("`$ErrorActionPreference = 'Stop'`n$($text -join "`n`n")`n$($stands -join "`n")`n$Call"))
}

# A host that booted $Seconds ago, whose first check was then: nothing is proof but this boot's start.
function Set-WtBootedAgo {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][long]$Seconds)
  Set-WtIdleFacts -TestHome $TestHome -Case $Case -Change @{ boot = $Case.Now - $Seconds - 600 }
  Set-WtLastActive -TestHome $TestHome -Case $Case -SecondsAgo $Seconds
}

# Writes the proof file with some content and a last write time $SecondsAgo seconds before the case's now
# (D153 F12: only its time is proof).
function Set-WtAlive {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][long]$SecondsAgo)
  Write-WtText -TestHome $TestHome -Path $Case.Alive -Text "proof`n" -WrittenUnix ($Case.Now - $SecondsAgo)
}

# A time as a transcript writes it: UTC, to the millisecond, a Z at the end.
function Format-WtIso {
  param([Parameter(Mandatory)][long]$Unix, [string]$Fraction = '.123')
  return [DateTimeOffset]::FromUnixTimeSeconds($Unix).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss", [Globalization.CultureInfo]::InvariantCulture) + $Fraction + 'Z'
}

# Writes one transcript line, {"type":...,"timestamp":"<t>"}, to <projects>/<Folder>/<Name>.jsonl, the file
# last written $FileAgoSeconds before now (default: now). A second call to the same file appends nothing:
# it replaces the file, so a case that needs two lines passes -Lines.
function Add-WtTranscript {
  param(
    [Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case,
    [string]$Relative = 'proj\s1.jsonl',
    [long[]]$LineUnix = @(),
    [string[]]$RawLines = @(),
    [long]$FileAgoSeconds = 0
  )
  $text = ''
  foreach ($u in $LineUnix) { $text += ('{{"type":"assistant","timestamp":"{0}","message":"x"}}' -f (Format-WtIso -Unix $u)) + "`n" }
  foreach ($l in $RawLines) { $text += $l + "`n" }
  Write-WtText -TestHome $TestHome -Path (Join-Path $Case.Projects $Relative) -Text $text -WrittenUnix ($Case.Now - $FileAgoSeconds)
}

function Set-WtIdleFacts {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][hashtable]$Change)
  foreach ($k in $Change.Keys) { $Case.Facts[$k] = $Change[$k] }
  Write-WtJson -TestHome $TestHome -Path $Case.FactsPath -Object $Case.Facts
}

# Ages `last-active` by its content and its last write time, so either reading holds.
function Set-WtLastActive {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][long]$SecondsAgo)
  $t = $Case.Now - $SecondsAgo
  Write-WtText -TestHome $TestHome -Path (Join-Path $Case.State 'last-active') -Text ("{0}`n" -f $t) -WrittenUnix $t
}

# Writes `lease-horizon` as raw bytes (or text), last written at $WrittenUnix (default: now, which is
# after this boot's start).
function Set-WtHorizon {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Nullable[long]]$WrittenUnix = $null)
  if ($null -eq $WrittenUnix) { $WrittenUnix = $Case.Now }
  Write-WtText -TestHome $TestHome -Path (Join-Path $Case.State 'lease-horizon') -Text $Text -WrittenUnix $WrittenUnix
}

function Invoke-WtIdle {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$ScriptPath, [hashtable]$Seam = $null)
  if ($null -eq $Seam) { $Seam = @{ AGENTSPACE_IDLE_STATE = $Case.State; AGENTSPACE_IDLE_CONF = $Case.ConfPath; AGENTSPACE_IDLE_FACTS = $Case.FactsPath } }
  return Invoke-WtScript -TestHome $TestHome -ScriptPath $ScriptPath -Seam $Seam
}

# The poweroff stand-in's mark in the case's state folder: the time, or $null when none.
function Get-WtPoweroff {
  param([Parameter(Mandatory)]$Case)
  return Read-WtUnixLine -Path (Join-Path $Case.State 'poweroff')
}

function Assert-WtPoweredOff {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result)
  $t = Get-WtPoweroff -Case $Case
  Assert-Wt ($null -ne $t) ("The host MUST be powered off (poweroff written). stdout: {0} stderr: {1}" -f $Result.Stdout, $Result.Stderr)
  Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'poweroff MUST hold the time of the power-off as Unix seconds'
}

function Assert-WtNotPoweredOff {
  param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Result)
  Assert-Wt (-not (Test-Path -LiteralPath (Join-Path $Case.State 'poweroff'))) ("The host MUST NOT be powered off. stdout: {0} stderr: {1}" -f $Result.Stdout, $Result.Stderr)
}

# One stdout line the check printed, matched whole.
function Assert-WtStdoutLine {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][string]$Pattern)
  $lines = Get-WtLines -Text $Result.Stdout
  foreach ($l in $lines) { if ($l -match $Pattern) { return } }
  throw ("No stdout line matches {0}. stdout: {1} stderr: {2}" -f $Pattern, $Result.Stdout, $Result.Stderr)
}

function Assert-WtNoStdoutLine {
  param([Parameter(Mandatory)]$Result, [Parameter(Mandatory)][string]$Pattern)
  foreach ($l in (Get-WtLines -Text $Result.Stdout)) { if ($l -match $Pattern) { throw ("A stdout line matches {0} and MUST NOT: {1}" -f $Pattern, $l) } }
}

# A machine-readable form of what the idle check decided, for a reason only.
function Format-WtRun {
  param([Parameter(Mandatory)]$Result)
  return ("exit {0}; stdout: {1}; stderr: {2}" -f $Result.ExitCode, $Result.Stdout.Trim(), $Result.Stderr.Trim())
}

# The stand-in the install test names as the sshd program.
# Records each call's first and second argument in calls.txt beside itself; with -T prints
# probe-output.txt; with a file copies it to test-copy.txt and exits with exit-code.txt's number.
function New-WtSshdStandIn {
  param([Parameter(Mandatory)]$TestHome, [Parameter(Mandatory)][string]$Folder, [int]$TestExit = 0, [string]$ProbeOutput = '')
  $dir = New-WtFolder -TestHome $TestHome -Path $Folder
  $cmd = "@echo off`r`n" +
    "setlocal`r`n" +
    ">>`"%~dp0calls.txt`" echo [%~1] [%~2]`r`n" +
    "if /i `"%~1`"==`"-T`" goto probe`r`n" +
    "copy /y `"%~1`" `"%~dp0test-copy.txt`" >nul`r`n" +
    "set /p CODE=<`"%~dp0exit-code.txt`"`r`n" +
    "exit /b %CODE%`r`n" +
    ":probe`r`n" +
    "type `"%~dp0probe-output.txt`"`r`n" +
    "exit /b 0`r`n"
  Write-WtText -TestHome $TestHome -Path (Join-Path $dir 'sshd-standin.cmd') -Text $cmd
  Write-WtText -TestHome $TestHome -Path (Join-Path $dir 'exit-code.txt') -Text ("{0}`r`n" -f $TestExit)
  Write-WtText -TestHome $TestHome -Path (Join-Path $dir 'probe-output.txt') -Text $ProbeOutput
  return (Join-Path $dir 'sshd-standin.cmd')
}

# Ends one process, and only the one that is meant: a system gives a process ID again once its program has ended,
# so a test MUST NOT end a process by its ID alone. $Started is the process's own start time, a [DateTime] or an
# [Int64] UTC file time. The process is opened first, which keeps its ID from being given again, and its start time
# is then read, and the process ended, through that same handle. True when this call ended it; false when it is
# gone, or when the ID is another process's now.
function Stop-WtProcess {
  param([Parameter(Mandatory)][int]$Id, [Parameter(Mandatory)][object]$Started)
  if ($Started -is [DateTime]) { $want = $Started.ToUniversalTime() }
  elseif ($Started -is [long]) { $want = [DateTime]::FromFileTimeUtc($Started) }
  else { throw 'Stop-WtProcess: -Started MUST be a DateTime or an Int64 UTC file time' }
  $p = $null
  try {
    try {
      $p = [Diagnostics.Process]::GetProcessById($Id)
      [void]$p.Handle
      $same = [Math]::Abs(($p.StartTime.ToUniversalTime() - $want).TotalMilliseconds) -le 1 -and -not $p.HasExited
    } catch { $same = $false }
    if (-not $same) { return $false }
    $p.Kill()
    [void]$p.WaitForExit(10000)
    return $true
  } finally { if ($null -ne $p) { $p.Dispose() } }
}

# --- The last look: no script went to the machine's own agentspace folder (#0631) -----------------------------------

# The folder a host installs into.
function Get-WtMachineFolder { return (Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'agentspace') }

# Asks Windows for one right on one entry that is there, and gives it back at once: 0 when the right was given,
# else the error. It changes nothing.
$script:WtAccessSource = @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class WtAccess {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true, ExactSpelling = true)]
  static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);

  public static int Ask(string path, uint access) {
    // Every share, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS (a folder needs it) and FILE_FLAG_OPEN_REPARSE_POINT.
    using (SafeFileHandle handle = CreateFileW(path, access, 7, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero)) {
      return handle.IsInvalid ? Marshal.GetLastWin32Error() : 0;
    }
  }
}
'@

# How many entries of a folder, itself among them, this run may change: make a file or a folder in it, take one
# from it, or write, add to or delete a file. The host writes there meanwhile, so an entry that goes away is
# skipped, and one that cannot be listed is no fault. The proof file, alive, in the top folder is not asked: every
# user may write it by design (install.ps1, Set-AgentspaceProofFileRules).
function Get-WtOpenEntryCount {
  param([Parameter(Mandatory)][string]$Path)
  if (-not ('WtAccess' -as [type])) { Add-Type -TypeDefinition $script:WtAccessSource -ErrorAction Stop }
  $folderRights = @(0x2, 0x4, 0x40)     # FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_DELETE_CHILD
  $fileRights = @(0x2, 0x4, 0x10000)    # FILE_WRITE_DATA, FILE_APPEND_DATA, DELETE
  $closed = @(5, 2, 3)                  # Access denied, or the entry is gone. Any other answer comes after the right was given.
  $isOpen = {
    param($Entry, $Rights)
    foreach ($right in $Rights) { if ($closed -notcontains [WtAccess]::Ask($Entry, $right)) { return $true } }
    return $false
  }
  $open = 0
  $folders = [Collections.Generic.Queue[string]]::new()
  $folders.Enqueue($Path)
  while ($folders.Count -gt 0) {
    $folder = $folders.Dequeue()
    if (& $isOpen $folder $folderRights) { $open++ }
    try { $entries = [IO.DirectoryInfo]::new($folder).GetFileSystemInfos() } catch { continue }
    foreach ($entry in $entries) {
      if ($entry -is [IO.DirectoryInfo]) {
        if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) { $folders.Enqueue($entry.FullName) }
      } elseif (-not ($folder -ceq $Path -and $entry.Name -ieq 'alive')) {
        if (& $isOpen $entry.FullName $fileRights) { $open++ }
      }
    }
  }
  return $open
}

# At a file's start, once its home is made: says how a script that ignores its seam would be found out here.
# 'absent': the machine has no agentspace folder, so such a script makes it, or meets an error the watch hears,
# when it writes there. 'refused': the folder is there and this run may change nothing in it but the proof file, so
# such a script is refused, and the watch hears that. Otherwise nothing would refuse it, and it would change a live host, so the run
# MUST stop here, before any script under test is started. The caller's finally still removes the home.
function Get-WtRealMark {
  $folder = Get-WtMachineFolder
  if (-not (Test-Path -LiteralPath $folder)) {
    Write-Host 'The machine has no agentspace folder of its own, and none may be there at the end.'
    return 'absent'
  }
  $open = Get-WtOpenEntryCount -Path $folder
  # Asked again once: the host can have just made an entry, and not yet set its access rules.
  if ($open -gt 0) { Start-Sleep -Seconds 2; $open = Get-WtOpenEntryCount -Path $folder }
  if ($open -gt 0) {
    Write-ConformanceResult -Name 'Seam: This run may write nothing in the machine''s own agentspace folder' -Status FAIL -Reason ("This run may write to the machine's own agentspace folder ({0} of its entries), so nothing would refuse a script that ignores its seam, and no script was started. These tests MUST be run as a plain user with no administrator rights" -f $open)
    Exit-ConformanceRun
  }
  Write-Host 'This run may write nothing in the machine''s own agentspace folder but its proof file, alive. A script that writes that one file is not refused, and shows only by what its own case misses.'
  return 'refused'
}

# Shows that the watch works in this run: one PowerShell, started as the tests start theirs, makes the three errors
# the watch notes and swallows them, all in the home's watch folder and nowhere near the real one. Returns the
# words it did not note.
function Get-WtWatchMisses {
  $control = Join-Path $script:WtWatchFolder 'control.ps1'
  [void](New-WtFolder -TestHome $script:WtWatchHome -Path (Join-Path $script:WtWatchFolder 'taken'))
  # The last line moves a file over a folder, which Windows refuses with no path in its message.
  Write-WtText -TestHome $script:WtWatchHome -Path $control -Text (@(
    'try { [IO.File]::WriteAllText((Join-Path $PSScriptRoot ''none\ProgramData\agentspace\control.txt''), ''x'') } catch { }'
    'try { [IO.File]::Move($PSCommandPath, (Join-Path $PSScriptRoot ''none\control.txt'')) } catch { }'
    'try { [IO.File]::Move($PSCommandPath, (Join-Path $PSScriptRoot ''taken''), $true) } catch { }'
    'exit 0') -join "`r`n")
  $r = Invoke-WtScript -TestHome $script:WtWatchHome -ScriptPath $control -Seam @{ WT_LEAK_WATCH_CONTROL = '1' }
  Assert-WtEqual $r.ExitCode 0 'Exit code of the watch''s control'
  $noted = @(Get-WtWatchNotes | ForEach-Object { $_.Word })
  return @('control-loaded', 'control-named', 'control-nowhere', 'control-denied' | Where-Object { $noted -cnotcontains $_ })
}

# At a file's end: no script under test wrote, or tried to write, in the machine's agentspace folder. It judges by
# what the scripts did and never by that folder's times or names, since a live host writes there all the time. It
# cannot see a program that is not PowerShell 7, a write of the proof file, a script that only reads what is there or
# that deletes what is not, or code that a test runs in its own process.
function Assert-WtRealMarkUnchanged {
  param([Parameter(Mandatory)][string]$Before)
  $misses = @(Get-WtWatchMisses)
  Assert-Wt ($misses.Count -eq 0) ('The refusal watch saw nothing of its control ({0}), so this file cannot say that no script went to the machine''s agentspace folder' -f ($misses -join ', '))
  Assert-Wt ((Get-WtWatchedCount) -gt 0) 'No process this run started loaded the refusal watch, so it cannot say that no script went to the machine''s agentspace folder. With -Only, a case that starts the script MUST be run too'
  $leaks = @(Get-WtLeaks -Before $Before)
  Assert-Wt ($leaks.Count -eq 0) ('A script ignored its seam and went to the machine''s agentspace folder, {0} time(s): {1}' -f $leaks.Count, (@($leaks | Select-Object -Unique | Select-Object -First 3) -join ' / '))
}
