#Requires -Version 7.5
# Test of scripts/watch-requests.ps1 (E1.14-T01-S06, #0527; D197 K5, K7; E1.14-T02-S05, #0538; D204 F3,
# F4). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-watch-requests.ps1 [-Script <path>]
#
# What it does:
#   1. Runs the script under test as a child `pwsh`, once or more per case, with USERPROFILE and HOME
#      pointed at a throwaway home under target/test-watch-requests/homes/<case>/ in this checkout, and
#      -Aws naming a stand-in.
#   2. The stand-in `aws` is a small pwsh script this test writes into the throwaway home. It keeps the
#      queue in files, and it is FIFO: each message has a group, and its group is in the answer only when
#      the call asks for it. A message received and not deleted is given again at the next receive, or,
#      when the case holds it, stays out of sight with every later message of its group until the case
#      lets it go. Two things differ from AWS: a message keeps one receipt handle, where AWS gives a new
#      one at each receive, and no delete fails because the message's 60 seconds have passed. A case plans
#      a failure, a hang or another answer for a call by writing a file. The stand-in records every call,
#      and the log as it was at each delete.
#   3. Prints one line for each check, `PASS <name>` or `FAIL <name>: <why>`, then a count line, and
#      exits 0 when every check passed and 1 otherwise. A name ends in `(plant <id>-<name>)` where
#      scripts/plant-verdict.ps1 is to read it.
# It takes about two and a half minutes: two cases wait on the watch's own 90 and 20 seconds, beside the
# others.
#
# Rules this test keeps:
#   - It MUST NOT run the real aws. Every child also gets AWS settings under which a real aws could
#     reach nothing.
#   - It MUST NOT read or write the real %USERPROFILE%\.agentspace, and MUST NOT write outside
#     target/test-watch-requests/ of this checkout.
#   - It stops only processes it started.
#   - Every ID, handle and URL in it is made up, and a handle or URL holds no character cmd would change.
#   - A line it prints MUST NOT hold a value read from a child's output or a path.
param([string]$Script = (Join-Path $PSScriptRoot 'watch-requests.ps1'))
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0

$startProfile = [string]$env:USERPROFILE
$startHome = [string]$env:HOME
$root = Split-Path -Parent $PSScriptRoot
$homesRoot = Join-Path (Join-Path (Join-Path $root 'target') 'test-watch-requests') 'homes'
$scriptPath = [IO.Path]::GetFullPath($Script)
$utf8 = [Text.UTF8Encoding]::new($false)
$strictUtf8 = [Text.UTF8Encoding]::new($false, $true)
$invariant = [Globalization.CultureInfo]::InvariantCulture
$pwshPath = [Environment]::ProcessPath
$queueUrl = 'https://sqs.us-east-2.amazonaws.com/123456789012/agentspace-requests.fifo'
$defaultAws = 'C:\Program Files\Amazon\AWSCLIV2\aws.exe'

$script:passed = 0
$script:failed = 0
$script:serial = 0
$script:runs = [Collections.Generic.List[object]]::new()
$script:standIns = [Collections.Generic.List[string]]::new()

if (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf)) {
  Write-Output 'FAIL the-script-exists: the script under test is not there'
  Write-Output '0 passed, 1 failed'
  exit 1
}

# The laptop's zone for the children. Off Windows, TZ names a zone in which it is about noon now, so a
# time that is not turned into the local zone shows, and no check runs across midnight. .NET on Windows
# does not read TZ, so there it is the system's own zone, and New-Case waits out a midnight that is near.
if ($IsWindows) {
  $zoneId = ''
  $zone = [TimeZoneInfo]::Local
} else {
  $offset = 12 - [datetime]::UtcNow.Hour
  if ($offset -eq 0) { $offset = 1 }
  $zoneId = if ($offset -gt 0) { "Etc/GMT-$offset" } else { "Etc/GMT+$(-$offset)" }
  $zone = [TimeZoneInfo]::FindSystemTimeZoneById($zoneId)
}

# ---- Text built from codes -------------------------------------------------------------------------
$cr = [string][char]13
$lf = [string][char]10
$tab = [string][char]9
$esc = [string][char]27
$nel = [string][char]0x85
$ls = [string][char]0x2028
$ps = [string][char]0x2029
$rlo = [string][char]0x202E
$zwsp = [string][char]0x200B
$nbsp = [string][char]0xA0
$private = [string][char]0xE000
$unassigned = [string][char]0x0378
$tagChar = [char]::ConvertFromUtf32(0xE0001)
$smile = [char]::ConvertFromUtf32(0x1F600)

# ---- The stand-in ----------------------------------------------------------------------------------
$standInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$utf8 = [Text.UTF8Encoding]::new($false)
$a = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'pids'), "$PID $([datetime]::UtcNow.Ticks)`n")
# Whether stdin is at its end, as the watch MUST leave it. Once a call has found it open, later calls do
# not wait to see it again.
$openSeen = Join-Path $dir 'stdin-was-open'
$stdin = 'open'
if (-not [IO.File]::Exists($openSeen)) {
  $buffer = [byte[]]::new(64)
  $read = [Console]::OpenStandardInput().ReadAsync($buffer, 0, 64)
  if ($read.Wait(4000) -and $read.Result -eq 0) { $stdin = 'closed' } else { [IO.File]::WriteAllText($openSeen, '') }
}
$op = if ($a.Count -ge 2) { $a[1] } else { '' }
function Write-Call([string]$Result) {
  $o = [ordered]@{ op = $op; args = $a; at = [datetime]::UtcNow.Ticks; stdin = $stdin; result = $Result; pid = $PID }
  [IO.File]::AppendAllText((Join-Path $dir 'calls.log'), ((ConvertTo-Json -InputObject $o -Compress) + "`n"))
}
# As the AWS CLI: UTF-8 only when it is asked for, else the code page's encoding.
function Write-Answer([string]$Text) {
  $encoding = if ($env:AWS_CLI_OUTPUT_ENCODING -ceq 'UTF-8') { $utf8 } else { [Text.Encoding]::Latin1 }
  $bytes = $encoding.GetBytes($Text + "`n")
  $out = [Console]::OpenStandardOutput()
  $out.Write($bytes, 0, $bytes.Length)
  $out.Flush()
}
$do = $null
$planDir = Join-Path (Join-Path $dir 'plan') $op
if ([IO.Directory]::Exists($planDir)) {
  $next = @([IO.Directory]::GetFiles($planDir, '*.json') | Sort-Object) | Select-Object -First 1
  if ($next) { $do = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($next)) -AsHashtable; [IO.File]::Delete($next) }
}
if ($do) {
  switch ($do['do']) {
    'fail' { Write-Call 'failed'; [Console]::Error.Write([string]$do['stderr']); exit ([int]$do['exit']) }
    'hang' { Write-Call 'hang'; Start-Sleep -Seconds 600; exit 1 }
    'stdout' { Write-Call 'stdout'; Write-Answer ([string]$do['text']); exit 0 }
    'sleep' { Start-Sleep -Seconds ([int]$do['seconds']) }
    'log-writable' { (Get-Item -LiteralPath (ConvertFrom-Json -InputObject ([IO.File]::ReadAllText((Join-Path $dir 'config.json'))) -AsHashtable)['log']).IsReadOnly = $false }
  }
}
$queue = Join-Path $dir 'queue'
if ($op -ceq 'get-queue-url') {
  Write-Call 'url'
  Write-Answer '{ "QueueUrl": "@URL@" }'
  exit 0
}
if ($op -ceq 'receive-message') {
  $at = [Array]::IndexOf($a, '--message-system-attribute-names')
  $groupAsked = $at -ge 0 -and $at + 1 -lt $a.Count -and $a[$at + 1] -ceq 'MessageGroupId'
  $outOfSight = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
  $messages = [Collections.Generic.List[object]]::new()
  foreach ($f in @([IO.Directory]::GetFiles($queue, '*.json') | Sort-Object)) {
    if ($messages.Count -eq 10) { break }
    $m = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable -DateKind String
    $servedBefore = Join-Path (Join-Path $dir 'served') $m['ReceiptHandle']
    if ([IO.File]::Exists($servedBefore) -and [IO.File]::Exists((Join-Path (Join-Path $dir 'hold') $m['ReceiptHandle']))) { [void]$outOfSight.Add($m['Group']) }
    if ($outOfSight.Contains($m['Group'])) { continue }
    [IO.File]::WriteAllText($servedBefore, '')
    $one = [ordered]@{ MessageId = $m['MessageId']; ReceiptHandle = $m['ReceiptHandle']; MD5OfBody = '0' * 32; Body = $m['Body'] }
    if ($m.Contains('AttributesAs')) { foreach ($x in $m['AttributesAs']) { $one['Attributes'] = $x } }
    elseif ($groupAsked) { $one['Attributes'] = [ordered]@{ MessageGroupId = $m['Group'] } }
    $messages.Add($one)
  }
  if ($messages.Count -eq 0) { Write-Call 'empty'; Start-Sleep -Milliseconds 200; exit 0 }
  Write-Call 'served'
  Write-Answer (ConvertTo-Json -InputObject ([ordered]@{ Messages = $messages }) -Depth 5)
  exit 0
}
if ($op -ceq 'delete-message') {
  $handle = ''
  foreach ($x in $a) { if ($x.StartsWith('--receipt-handle=')) { $handle = $x.Substring(17) } }
  $config = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText((Join-Path $dir 'config.json'))) -AsHashtable
  # The log as it was at the first delete of this handle; empty when there was none yet.
  $snapshot = Join-Path (Join-Path $dir 'snapshots') $handle
  if ($handle -and -not [IO.File]::Exists($snapshot)) {
    if ([IO.File]::Exists($config['log'])) { [IO.File]::Copy($config['log'], $snapshot) } else { [IO.File]::WriteAllText($snapshot, '') }
  }
  foreach ($f in [IO.Directory]::GetFiles($queue, '*.json')) {
    $m = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($f)) -AsHashtable -DateKind String
    if ($handle -and $m['ReceiptHandle'] -ceq $handle) { [IO.File]::Delete($f); Write-Call 'deleted'; exit 0 }
  }
  Write-Call 'failed'
  [Console]::Error.Write('An error occurred (ReceiptHandleIsInvalid) when calling the DeleteMessage operation.')
  exit 254
}
[Console]::Error.Write('An unexpected call.')
exit 2
'@

# ---- A case's home, queue and plan -----------------------------------------------------------------
# A throwaway home with its stand-in. It refuses, before anything is made, a path that is the profile the
# test started with.
function New-Case([string]$Name) {
  # A time of today has a date once midnight has passed, so no case starts within 5 minutes before it.
  $toMidnight = [TimeSpan]::FromDays(1) - [TimeZoneInfo]::ConvertTimeFromUtc([datetime]::UtcNow, $zone).TimeOfDay
  if ($toMidnight.TotalMinutes -lt 5) { Start-Sleep -Seconds ([int]$toMidnight.TotalSeconds + 2) }
  $h = [IO.Path]::GetFullPath((Join-Path $homesRoot $Name))
  $same = $false
  foreach ($real in @($startProfile, $startHome)) {
    if ($real -ne '' -and [string]::Equals($h.TrimEnd('\', '/'), ([IO.Path]::GetFullPath($real)).TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $same = $true }
  }
  $prefix = $homesRoot.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
  if ($same -or -not $h.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
    Write-Output 'Refused: a throwaway home is the real profile folder or lies outside the work folder.'
    exit 1
  }
  if (Test-Path -LiteralPath $h) {
    Get-ChildItem -LiteralPath $h -Recurse -Force -File | ForEach-Object { $_.IsReadOnly = $false }
    Remove-Item -LiteralPath $h -Recurse -Force
  }
  $s = Join-Path $h 'standin'
  foreach ($d in @('.agentspace', 'tmp', 'standin/queue', 'standin/snapshots', 'standin/plan', 'standin/served', 'standin/hold')) { [void](New-Item -ItemType Directory -Force -Path (Join-Path $h $d)) }
  [IO.File]::WriteAllText((Join-Path $s 'standin.ps1'), $standInScript.Replace('@URL@', $queueUrl))
  if ($IsWindows) {
    $wrapper = Join-Path $s 'aws.cmd'
    [IO.File]::WriteAllText($wrapper, "@echo off`r`n`"$pwshPath`" -NoProfile -NonInteractive -File `"%~dp0standin.ps1`" %*`r`nexit /b %ERRORLEVEL%`r`n")
  } else {
    $wrapper = Join-Path $s 'aws'
    [IO.File]::WriteAllText($wrapper, "#!/bin/sh`nexec `"$pwshPath`" -NoProfile -NonInteractive -File `"`$(dirname `"`$0`")/standin.ps1`" `"`$@`"`n")
    [IO.File]::SetUnixFileMode($wrapper, [IO.UnixFileMode]'UserRead,UserWrite,UserExecute')
  }
  $c = [pscustomobject]@{
    Name = $Name; Home = $h; StandIn = $s; Aws = $wrapper; StateDir = (Join-Path $h '.agentspace')
    Log = (Join-Path (Join-Path $h '.agentspace') 'requests.log'); Forbidden = [Collections.Generic.List[string]]::new()
  }
  $c.Forbidden.Add($h)
  $c.Forbidden.Add('123456789012')
  Set-Config $c
  $script:standIns.Add($s)
  return $c
}

function Set-Config($Case) {
  [IO.File]::WriteAllText((Join-Path $Case.StandIn 'config.json'), (ConvertTo-Json -InputObject @{ log = $Case.Log } -Compress))
}

# A file the stand-in may be listing while it is made: written beside, then moved into place.
function Write-Whole([string]$Path, [string]$Text) {
  [IO.File]::WriteAllText("$Path.tmp", $Text, $utf8)
  [IO.File]::Move("$Path.tmp", $Path)
}

function New-MadeUpId {
  $script:serial++
  return ('aaaaaaaa-bbbb-7ccc-8ddd-{0:d12}' -f $script:serial)
}

# A request body in #0526's form. $Set replaces or adds members; $Drop removes them.
function New-Body {
  param($Case, [hashtable]$Set = @{}, [string[]]$Drop = @())
  $o = [ordered]@{
    v = 1; id = (New-MadeUpId); project = 'xpired'; host = 'xpired'; agent = 'codex'; thread = (New-MadeUpId)
    cwd = '/made-up/working/folder'; sent = [datetime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $invariant); text = 'Please grow the disk'
  }
  foreach ($k in @($Set.Keys)) {
    # A name that differs by case alone replaces the member under its new spelling.
    $old = @($o.Keys | Where-Object { $_ -eq $k -and $_ -cne $k })
    foreach ($x in $old) { $o.Remove($x) }
    $o[[string]$k] = $Set[$k]
  }
  foreach ($k in $Drop) { $o.Remove($k) }
  foreach ($k in 'id', 'thread', 'cwd') {
    if ($o.Contains($k) -and $o[$k] -is [string] -and $o[$k].Length -ge 8) { $Case.Forbidden.Add($o[$k].TrimEnd()) }
  }
  return (ConvertTo-Json -InputObject $o -Compress -Depth 5)
}

# The project a body names, which is its message's group, or a group for a body that names none.
function Get-BodyProject([string]$Body) {
  try { $o = ConvertFrom-Json -InputObject $Body -AsHashtable -DateKind String -NoEnumerate } catch { $o = $null }
  if ($o -is [Collections.IDictionary] -and $o.Contains('project') -and $o['project'] -is [string]) { return $o['project'] }
  return 'no-project'
}

# Puts a message on the case's queue. Returns its handle and MessageId. -Hold keeps it out of sight, with
# its group, from its first receive until Remove-Hold. -AttributesAs puts one value in the answer's
# Attributes, or none at all for an empty list, whatever the call asks for.
function Add-Message {
  param($Case, [string]$Body, [string]$MessageId = '', [string]$Group = (Get-BodyProject $Body), [switch]$Hold, [object[]]$AttributesAs = $null)
  $script:serial++
  if ($MessageId -eq '') { $MessageId = New-MadeUpId }
  $handle = 'made-up-handle-{0:d4}' -f $script:serial
  $m = [ordered]@{ MessageId = $MessageId; ReceiptHandle = $handle; Body = $Body; Group = $Group }
  if ($PSBoundParameters.ContainsKey('AttributesAs')) { $m['AttributesAs'] = $AttributesAs }
  if ($Hold) { [IO.File]::WriteAllText((Join-Path $Case.StandIn "hold/$handle"), '') }
  Write-Whole (Join-Path $Case.StandIn ('queue/{0:d6}.json' -f $script:serial)) (ConvertTo-Json -InputObject $m -Compress -Depth 5)
  $Case.Forbidden.Add($handle)
  $Case.Forbidden.Add($MessageId)
  return [pscustomobject]@{ Handle = $handle; MessageId = $MessageId; Body = $Body }
}

function Remove-Hold($Case, $Message) { [IO.File]::Delete((Join-Path $Case.StandIn "hold/$($Message.Handle)")) }

function Add-Plan {
  param($Case, [string]$Op, [hashtable]$What, [int]$Times = 1)
  $d = Join-Path $Case.StandIn "plan/$Op"
  [void][IO.Directory]::CreateDirectory($d)
  for ($i = 0; $i -lt $Times; $i++) {
    $script:serial++
    Write-Whole (Join-Path $d ('{0:d6}.json' -f $script:serial)) (ConvertTo-Json -InputObject $What -Compress)
  }
}

function New-Failure([string]$ErrorText, [int]$Code = 255) { @{ do = 'fail'; exit = $Code; stderr = $ErrorText } }
$refusedText = "An error occurred (AccessDenied) when calling the ReceiveMessage operation: User: arn:aws:sts::123456789012:assumed-role/made-up is not authorized to perform: sqs:receivemessage on $queueUrl"
$refused = New-Failure $refusedText
$expired = New-Failure 'An error occurred (ExpiredToken) when calling the ReceiveMessage operation: The security token included in the request is expired'

function Read-SharedText([string]$Path) {
  if (-not [IO.File]::Exists($Path)) { return '' }
  $reader = [IO.StreamReader]::new([IO.FileStream]::new($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete'), $utf8)
  try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
}
function Get-Calls($Case, [string]$Op = '') {
  $calls = @(foreach ($line in (Read-SharedText (Join-Path $Case.StandIn 'calls.log')).Split("`n")) {
    if ($line.EndsWith('}')) { ConvertFrom-Json -InputObject $line -AsHashtable }
  })
  if ($Op) { $calls = @($calls | Where-Object { $_['op'] -ceq $Op }) }
  return , $calls
}
function Get-QueueCount($Case) { @([IO.Directory]::GetFiles((Join-Path $Case.StandIn 'queue'), '*.json')).Count }
function Get-PlanCount($Case) { @([IO.Directory]::GetFiles((Join-Path $Case.StandIn 'plan'), '*.json', [IO.SearchOption]::AllDirectories)).Count }

# The log's entries, with each line's number.
function Get-LogEntries([string]$Path) {
  $lines = (Read-SharedText $Path).Split("`n")
  $entries = @(for ($i = 0; $i -lt $lines.Length; $i++) {
    if ($lines[$i] -eq '') { continue }
    try { $e = ConvertFrom-Json -InputObject $lines[$i] -AsHashtable -DateKind String } catch { continue }
    if ($e -is [Collections.IDictionary]) { $e['line'] = $i + 1; $e }
  })
  return , $entries
}
function Get-Records($Case) { return , @((Get-LogEntries $Case.Log) | Where-Object { $_.Contains('key') }) }
function Get-Marks($Case) { return , @((Get-LogEntries $Case.Log) | Where-Object { $_.Contains('printed') }) }
function Get-RequestKey([string]$Body) {
  $id = (ConvertFrom-Json -InputObject $Body -AsHashtable -DateKind String)['id']
  "${id}:$([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($Body))).ToLowerInvariant())"
}
# Seeds the log with a record that has no mark, as a crash between the two leaves it, or with both.
function Add-SeedRecord($Case, [string]$Body, [switch]$Marked) {
  $o = [ordered]@{ v = 1; received = '2026-12-25T00:00:00Z'; key = (Get-RequestKey $Body); form = 'request'; body = $Body }
  [IO.File]::AppendAllText($Case.Log, (ConvertTo-Json -InputObject $o -Compress) + "`n", $utf8)
  if ($Marked) { [IO.File]::AppendAllText($Case.Log, (ConvertTo-Json -InputObject ([ordered]@{ v = 1; printed = (Get-RequestKey $Body) }) -Compress) + "`n", $utf8) }
}

# ---- Running the watch -----------------------------------------------------------------------------
function Start-Watch {
  param($Case, [string[]]$Arguments = @('-PauseSeconds', '0'), [hashtable]$Environment = @{}, [string]$Aws = '', [switch]$NoAwsArgument, [switch]$OtherCodePage, [switch]$CloseOutput)
  if ($Aws -eq '') { $Aws = $Case.Aws }
  $all = @()
  if (-not $NoAwsArgument) { $all += @('-Aws', $Aws) }
  $all += $Arguments
  $psi = [Diagnostics.ProcessStartInfo]::new($pwshPath)
  if ($OtherCodePage -and $IsWindows) {
    # The child's console gets a code page that is not UTF-8 before the watch starts.
    $words = @(foreach ($a in $all) { if ($a.StartsWith('-')) { $a } else { "'" + $a.Replace("'", "''") + "'" } })
    $command = "[Console]::OutputEncoding = [Text.Encoding]::Latin1; & '$($scriptPath.Replace("'", "''"))' $($words -join ' '); exit `$LASTEXITCODE"
    foreach ($a in @('-NoProfile', '-Command', $command)) { $psi.ArgumentList.Add($a) }
  } else {
    foreach ($a in @('-NoProfile', '-File', $scriptPath) + $all) { $psi.ArgumentList.Add($a) }
  }
  $psi.WorkingDirectory = $Case.Home
  $psi.UseShellExecute = $false
  # Stdin is a pipe that stays open and empty, so a call that inherits it shows.
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.StandardErrorEncoding = $utf8
  $tmp = Join-Path $Case.Home 'tmp'
  foreach ($k in @('USERPROFILE', 'HOME')) { $psi.Environment[$k] = $Case.Home }
  # PowerShell's telemetry off: its first start in a new profile takes a mutex that all of the Windows session shares (#0635).
  $psi.Environment['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
  foreach ($k in @('LOCALAPPDATA', 'APPDATA', 'TMP', 'TEMP', 'TMPDIR')) { $psi.Environment[$k] = $tmp }
  foreach ($k in @($psi.Environment.Keys | Where-Object { $_ -like 'AWS_*' -or $_ -like 'AGENTSPACE_*' })) { [void]$psi.Environment.Remove($k) }
  # Were a real aws run, it would have no credentials and no endpoint to reach.
  $psi.Environment['AWS_EC2_METADATA_DISABLED'] = 'true'
  $psi.Environment['AWS_CONFIG_FILE'] = Join-Path $tmp 'no-config'
  $psi.Environment['AWS_SHARED_CREDENTIALS_FILE'] = Join-Path $tmp 'no-credentials'
  $psi.Environment['AWS_ENDPOINT_URL'] = 'http://127.0.0.1:9'
  if ($zoneId) { $psi.Environment['TZ'] = $zoneId }
  if ($OtherCodePage -and -not $IsWindows) { foreach ($k in @('LANG', 'LC_ALL')) { $psi.Environment[$k] = 'en_US.ISO-8859-1' } }
  foreach ($k in $Environment.Keys) { $psi.Environment[$k] = [string]$Environment[$k] }
  $process = [Diagnostics.Process]::Start($psi)
  $buffer = [byte[]]::new(8192)
  $out = [IO.MemoryStream]::new()
  $stream = $process.StandardOutput.BaseStream
  if ($CloseOutput) {
    # The reader goes away once it has the first line, with no read under way.
    while (($byte = $stream.ReadByte()) -ge 0) { $out.WriteByte($byte); if ($byte -eq 10) { break } }
    $stream.Dispose()
    $task = [Threading.Tasks.Task]::FromResult([int]0)
  } else { $task = $stream.ReadAsync($buffer, 0, $buffer.Length) }
  $run = [pscustomobject]@{
    Process = $process; Clock = [Diagnostics.Stopwatch]::StartNew(); Buffer = $buffer; Out = $out
    Task = $task; ErrTask = $process.StandardError.ReadToEndAsync()
    End = $false; ExitCode = $null; Err = ''; Seconds = 0.0
  }
  $script:runs.Add($run)
  return $run
}

function Read-Output($Run) {
  while (-not $Run.End -and $Run.Task.IsCompleted) {
    $n = $Run.Task.Result
    if ($n -le 0) { $Run.End = $true; return }
    $Run.Out.Write($Run.Buffer, 0, $n)
    $Run.Task = $Run.Process.StandardOutput.BaseStream.ReadAsync($Run.Buffer, 0, $Run.Buffer.Length)
  }
}

# The watch's output lines, split on LF alone, so a CR or another break a sender got through stays in one.
function Get-Lines($Run) {
  Read-Output $Run
  $text = [Text.Encoding]::UTF8.GetString($Run.Out.ToArray())
  $lines = @($text.Split("`n"))
  if ($lines.Count -gt 0 -and $lines[-1] -eq '') { $lines = @($lines | Select-Object -SkipLast 1) }
  return , $lines
}

# Waits until the condition holds, the watch ends or the time since its start passes $Seconds.
function Wait-Run($Run, [scriptblock]$Condition, [double]$Seconds = 60) {
  while ($true) {
    Read-Output $Run
    if (& $Condition) { return $true }
    if ($Run.Process.HasExited) { return $false }
    if ($Run.Clock.Elapsed.TotalSeconds -ge $Seconds) { return $false }
    Start-Sleep -Milliseconds 100
  }
}

# Every message deleted, every planned answer used, and two receives since that found nothing: the second
# shows that the watch has done with the first. A call for the queue's URL between them does not count.
function Test-Idle($Case) {
  if ((Get-QueueCount $Case) -gt 0 -or (Get-PlanCount $Case) -gt 0) { return $false }
  $calls = @((Get-Calls $Case) | Where-Object { $_['op'] -cne 'get-queue-url' })
  return ($calls.Count -ge 2 -and $calls[-1]['result'] -ceq 'empty' -and $calls[-2]['result'] -ceq 'empty')
}
# Waits for idle, and gives up early on a queue that does not drain.
function Wait-Idle($Run, $Case, [double]$Seconds = 60) {
  $limit = (Get-Calls $Case 'receive-message').Count + 30
  [void](Wait-Run $Run { (Test-Idle $Case) -or (Get-Calls $Case 'receive-message').Count -gt $limit } ($Run.Clock.Elapsed.TotalSeconds + $Seconds))
}
# Waits for $More further receives.
function Wait-Receives($Run, $Case, [int]$More) {
  $want = (Get-Calls $Case 'receive-message').Count + $More
  [void](Wait-Run $Run { (Get-Calls $Case 'receive-message').Count -ge $want } ($Run.Clock.Elapsed.TotalSeconds + 40))
}

function Stop-Watch($Run) {
  $Run.Seconds = $Run.Clock.Elapsed.TotalSeconds
  if (-not $Run.Process.HasExited) { $Run.Process.Kill($true) } else { $Run.ExitCode = $Run.Process.ExitCode }
  [void]$Run.Process.WaitForExit(10000)
  $end = [Diagnostics.Stopwatch]::StartNew()
  while (-not $Run.End -and $end.Elapsed.TotalSeconds -lt 5) { [void]$Run.Task.Wait(100); Read-Output $Run }
  if ($Run.ErrTask.Wait(5000)) { $Run.Err = $Run.ErrTask.Result }
}

# Whether the process that had this ID at that time still runs. A later process given the same ID started
# after it.
function Test-StillRuns([int]$Id, [long]$At) {
  $p = Get-Process -Id $Id -ErrorAction SilentlyContinue
  if ($null -eq $p) { return $false }
  # A process that has just ended, or another user's, has no start time to read.
  try { return ($null -ne $p.StartTime -and $p.StartTime.ToUniversalTime().Ticks -le $At) } catch { return $false }
}

# ---- Checks ----------------------------------------------------------------------------------------
function Write-Check([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Host "PASS $Name" }
  else { $script:failed++; Write-Host "FAIL ${Name}: $Why" }
}

$reasons = @(
  'the AWS sign-in has expired; ask Terry to run aws login --remote', 'the queue is not there; the agentspace-requests stack may not be made',
  'AWS refused the call', 'the call did not end', 'aws could not be started', 'the answer could not be read'
)
$reasonForm = (@($reasons | ForEach-Object { [regex]::Escape($_) }) + 'aws exited [0-9]+') -join '|'
$lineForms = @(
  '^Armed: waiting on the queue agentspace-requests\.fifo; this window ends after [0-9.E+]+ minutes$',
  '^REQUEST WATCH window ended after [0-9.E+]+ minutes; re-arm it$',
  "^REQUEST WATCH cannot read the queue: ($reasonForm)`$",
  '^REQUEST WATCH reads the queue again$',
  '^REQUEST WATCH cannot write requests\.log; a request waits in the queue$',
  '^REQUEST WATCH cannot delete from the queue; a message comes back and is deleted then$',
  '^REQUEST WATCH failed: [A-Za-z0-9]+$',
  '^Request at ([0-9]{4}-[0-9]{2}-[0-9]{2} )?([1-9]|1[0-2]):[0-5][0-9](am|pm) from .+ \(.+ on .+\), log line [0-9]+, (can be answered|no thread): .+$',
  '^Request that is not in the known form, log line [0-9]+$'
)
$said = @{
  signIn = 'REQUEST WATCH cannot read the queue: the AWS sign-in has expired; ask Terry to run aws login --remote'
  refused = 'REQUEST WATCH cannot read the queue: AWS refused the call'
  noQueue = 'REQUEST WATCH cannot read the queue: the queue is not there; the agentspace-requests stack may not be made'
  noEnd = 'REQUEST WATCH cannot read the queue: the call did not end'
  noStart = 'REQUEST WATCH cannot read the queue: aws could not be started'
  unread = 'REQUEST WATCH cannot read the queue: the answer could not be read'
  again = 'REQUEST WATCH reads the queue again'
  cannotWrite = 'REQUEST WATCH cannot write requests.log; a request waits in the queue'
  cannotDelete = 'REQUEST WATCH cannot delete from the queue; a message comes back and is deleted then'
}

# The one check every case takes: the watch printed only its own line forms, as UTF-8, with nothing on
# stderr, no control or separator character inside a line, and no ID, URL, handle or path.
function Test-Clean($Case, $Run, [string]$Tag = '') {
  $why = [Collections.Generic.List[string]]::new()
  try { [void]$strictUtf8.GetString($Run.Out.ToArray()) } catch { $why.Add('the output is not UTF-8') }
  if ($Run.Err -ne '') { $why.Add("stderr holds $($Run.Err.Length) characters") }
  $lines = Get-Lines $Run
  $unknown = 0; $broken = 0; $leaks = 0
  foreach ($line in $lines) {
    if (@($lineForms | Where-Object { $line -cmatch $_ }).Count -eq 0) { $unknown++ }
    for ($i = 0; $i -lt $line.Length; $i++) {
      if ([char]::IsSurrogatePair($line, $i)) {
        $category = [string][Globalization.CharUnicodeInfo]::GetUnicodeCategory([char]::ConvertToUtf32($line, $i)); $i++
      } else { $category = [string][Globalization.CharUnicodeInfo]::GetUnicodeCategory([int]$line[$i]) }
      if ($category -in 'Control', 'Format', 'LineSeparator', 'ParagraphSeparator', 'PrivateUse', 'OtherNotAssigned', 'Surrogate') { $broken++ }
    }
    foreach ($f in $Case.Forbidden) { if ($line.IndexOf($f, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $leaks++ } }
    if ($line -match '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|https?://|amazonaws|arn:|made-up') { $leaks++ }
  }
  if ($unknown) { $why.Add("$unknown lines are of no known form") }
  if ($broken) { $why.Add("$broken control or separator characters are inside lines") }
  if ($leaks) { $why.Add("$leaks IDs, URLs, handles or paths are in the output") }
  $name = "$($Case.Name)-prints-only-its-own-lines-and-no-id"
  if ($Tag) { $name += " $Tag" }
  Write-Check $name ($why.Count -eq 0) ($why -join '; ')
}

function Format-Expected([datetime]$Utc) {
  $local = [TimeZoneInfo]::ConvertTimeFromUtc($Utc, $zone)
  $text = $local.ToString('h:mm', $invariant) + $(if ($local.Hour -lt 12) { 'am' } else { 'pm' })
  if ($local.Date -ne [TimeZoneInfo]::ConvertTimeFromUtc([datetime]::UtcNow, $zone).Date) { $text = $local.ToString('yyyy-MM-dd', $invariant) + ' ' + $text }
  return $text
}
function Get-SentTime([string]$Body) {
  $sent = (ConvertFrom-Json -InputObject $Body -AsHashtable -DateKind String)['sent']
  [datetime]::ParseExact($sent, "yyyy-MM-dd'T'HH:mm:ss'Z'", $invariant, [Globalization.DateTimeStyles]'AssumeUniversal, AdjustToUniversal')
}
# The line a request is due, for the fields as they are to show.
function Get-RequestLine([string]$Body, [int]$Line, [string]$Answer = 'can be answered', [string]$Text = 'Please grow the disk', [string]$Project = 'xpired', [string]$Agent = 'codex', [string]$HostName = 'xpired') {
  "Request at $(Format-Expected (Get-SentTime $Body)) from $Project ($Agent on $HostName), log line $Line, ${Answer}: $Text"
}
function Test-Same([string[]]$Got, [string[]]$Want) {
  if ($Got.Count -ne $Want.Count) { return $false }
  for ($i = 0; $i -lt $Want.Count; $i++) { if ($Got[$i] -cne $Want[$i]) { return $false } }
  return $true
}
# The lines after the Armed line.
function Get-After($Run) { $l = Get-Lines $Run; return , @($l | Where-Object { -not $_.StartsWith('Armed') }) }
function Get-Count($Run, [string]$Line) { @((Get-Lines $Run) | Where-Object { $_ -ceq $Line }).Count }

$savedOutputEncoding = [Console]::OutputEncoding
try {

# ---- The two slow cases start first and are read at the end ----------------------------------------
$hang = New-Case 'hang'
Add-Plan $hang 'receive-message' $refused 2
Add-Plan $hang 'receive-message' @{ do = 'hang' }
Add-Plan $hang 'receive-message' @{ do = 'sleep'; seconds = 0 }
$hangRun = Start-Watch $hang

$pause = New-Case 'default-pause'
Add-Plan $pause 'receive-message' $refused
[void](Add-Message $pause (New-Body $pause))
$pauseRun = Start-Watch $pause @()

# ---- One message -----------------------------------------------------------------------------------
$c = New-Case 'one-message'
$body = New-Body $c
$m = Add-Message $c $body
$r = Start-Watch $c @()
Wait-Idle $r $c
Stop-Watch $r
$lines = Get-Lines $r
Write-Check 'one-armed-line-first (plants pl34-no-armed, pl88-old-queue)' ($lines.Count -gt 0 -and $lines[0] -ceq 'Armed: waiting on the queue agentspace-requests.fifo; this window ends after 28 minutes') 'the first line is not the Armed line with the 28-minute window'
Write-Check 'one-request-line-is-exact (plant pl26-thread-printed)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) "the $((Get-After $r).Count) lines after Armed are not the one expected"
$entries = Get-LogEntries $c.Log
$key = Get-RequestKey $body
$recordOk = $entries.Count -eq 2 -and $entries[0]['v'] -eq 1 -and $entries[0]['received'] -cmatch '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$' -and $entries[0]['key'] -ceq $key -and $entries[0]['form'] -ceq 'request' -and $entries[0]['body'] -ceq $body
$markOk = $entries.Count -eq 2 -and $entries[1]['v'] -eq 1 -and $entries[1]['printed'] -ceq $key
Write-Check 'one-log-holds-the-record-then-the-mark (plant pl02-no-mark)' ($recordOk -and $markOk) "the log has $($entries.Count) entries, record right: $recordOk, mark right: $markOk"
$bytes = if ([IO.File]::Exists($c.Log)) { [IO.File]::ReadAllBytes($c.Log) } else { [byte[]]@() }
Write-Check 'one-log-is-utf8-without-bom-and-lf (plant pl60-bom)' ($bytes.Length -gt 3 -and $bytes[0] -ne 0xEF -and $bytes[-1] -eq 10 -and $bytes -notcontains 13) 'the log is empty, has a byte order mark or a CR, or does not end in LF'
$snap = Get-LogEntries (Join-Path $c.StandIn "snapshots/$($m.Handle)")
Write-Check 'one-logged-and-marked-before-the-delete (plants pl01-delete-first, pl72-delete-before-mark)' (@($snap | Where-Object { $_['key'] -ceq $key }).Count -eq 1 -and @($snap | Where-Object { $_['printed'] -ceq $key }).Count -eq 1) 'at the delete, the log did not hold both the record and the mark'
Write-Check 'one-deleted-once' ((Get-Calls $c 'delete-message').Count -eq 1 -and (Get-QueueCount $c) -eq 0) "$((Get-Calls $c 'delete-message').Count) delete calls, $(Get-QueueCount $c) messages left"
$tail = @('--region', 'us-east-2', '--no-cli-pager', '--output', 'json')
$wantUrl = @('sqs', 'get-queue-url', '--queue-name', 'agentspace-requests.fifo') + $tail
$wantReceive = @('sqs', 'receive-message', '--queue-url', $queueUrl, '--max-number-of-messages', '10', '--wait-time-seconds', '20', '--visibility-timeout', '60', '--message-system-attribute-names', 'MessageGroupId') + $tail
$wantDelete = @('sqs', 'delete-message', '--queue-url', $queueUrl, "--receipt-handle=$($m.Handle)") + $tail
$urls = Get-Calls $c 'get-queue-url'; $receives = Get-Calls $c 'receive-message'; $deletes = Get-Calls $c 'delete-message'
$argsOk = $urls.Count -ge 1 -and (Test-Same $urls[0]['args'] $wantUrl) -and $receives.Count -ge 1 -and @($receives | Where-Object { -not (Test-Same $_['args'] $wantReceive) }).Count -eq 0 -and $deletes.Count -ge 1 -and (Test-Same $deletes[0]['args'] $wantDelete)
Write-Check 'one-argument-lists-are-exact (plants pl19-visibility, pl82-group-not-asked, pl88-old-queue)' $argsOk 'a call did not have the pinned argument list'
Write-Check 'one-queue-url-is-asked-once (plant pl40-url-each-time)' ($urls.Count -eq 1) "get-queue-url was called $($urls.Count) times"
$open = @((Get-Calls $c) | Where-Object { $_['stdin'] -cne 'closed' }).Count
Write-Check 'one-nothing-it-starts-reads-stdin (plant pl20-stdin)' ((Get-Calls $c).Count -ge 3 -and $open -eq 0) "$open calls found stdin open"
Test-Clean $c $r '(plant pl26-thread-printed)'

# ---- Two at once -----------------------------------------------------------------------------------
$c = New-Case 'two-at-once'
$first = New-Body $c
$second = New-Body $c -Set @{ agent = 'claude-code'; thread = $null; text = 'A second request' }
[void](Add-Message $c $first)
[void](Add-Message $c $second)
$r = Start-Watch $c @('-PauseSeconds', '0', '-WaitSeconds', '7')
Wait-Idle $r $c
Stop-Watch $r
$want = @((Get-RequestLine $first 1), (Get-RequestLine $second 3 'no thread' 'A second request' 'xpired' 'claude-code'))
Write-Check 'two-both-printed-in-order-with-their-log-lines (plants pl38-log-line, pl67-answer-always)' (Test-Same (Get-After $r) $want) 'the lines after Armed are not the two expected'
$served = @((Get-Calls $c 'receive-message') | Where-Object { $_['result'] -ceq 'served' }).Count
Write-Check 'two-come-in-one-receive-and-both-are-deleted' ($served -eq 1 -and (Get-QueueCount $c) -eq 0) "$served receives served messages, $(Get-QueueCount $c) left"
$receives = Get-Calls $c 'receive-message'
Write-Check 'two-wait-seconds-is-passed-on (plant pl52-wait-fixed)' ($receives.Count -gt 0 -and $receives[0]['args'][7] -ceq '7') 'the receive did not wait the 7 seconds given'
Test-Clean $c $r

# ---- Repeats ---------------------------------------------------------------------------------------
$c = New-Case 'repeat-one-run'
$body = New-Body $c
$id = New-MadeUpId
[void](Add-Message $c $body $id)
[void](Add-Message $c $body $id)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'repeat-in-one-run-is-printed-once (plant pl03-repeat-printed)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) "$((Get-After $r).Count) lines after Armed, not the one"
Write-Check 'repeat-in-one-run-has-one-record-and-one-mark' ((Get-Records $c).Count -eq 1 -and (Get-Marks $c).Count -eq 1) "$((Get-Records $c).Count) records, $((Get-Marks $c).Count) marks"
Write-Check 'repeat-in-one-run-both-copies-are-deleted' ((Get-QueueCount $c) -eq 0) "$(Get-QueueCount $c) left"
Test-Clean $c $r

$c = New-Case 'repeat-across-runs'
$body = New-Body $c
$m = Add-Message $c $body
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$before = Read-SharedText $c.Log
[void](Add-Message $c $body $m.MessageId)
Remove-Item -LiteralPath (Join-Path $c.StandIn 'calls.log')
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'repeat-in-a-later-run-prints-nothing (plants pl02-no-mark, pl03-repeat-printed)' ((Get-After $r).Count -eq 0 -and (Get-Lines $r).Count -eq 1) "$((Get-After $r).Count) lines after Armed"
Write-Check 'repeat-in-a-later-run-is-deleted-with-no-second-record' ((Get-QueueCount $c) -eq 0 -and $before -ne '' -and (Read-SharedText $c.Log) -ceq $before) 'the message is still queued, or the log changed'
Test-Clean $c $r

# ---- A crash between the record and the mark -------------------------------------------------------
$c = New-Case 'crash'
$body = New-Body $c
Add-SeedRecord $c $body
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'crash-a-record-with-no-mark-is-printed (plant pl04-crash-lost)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) 'the request was not printed once, at its record line'
$marks = Get-Marks $c
Write-Check 'crash-is-marked-and-deleted-with-no-second-record (plant pl71-second-record)' ((Get-Records $c).Count -eq 1 -and $marks.Count -eq 1 -and $marks[0]['printed'] -ceq (Get-RequestKey $body) -and (Get-QueueCount $c) -eq 0) "$((Get-Records $c).Count) records, $($marks.Count) marks, $(Get-QueueCount $c) queued"
Test-Clean $c $r

$c = New-Case 'same-id-other-body'
$first = New-Body $c -Set @{ id = 'bbbbbbbb-1111-7222-8333-444444444444' }
$other = ConvertFrom-Json -InputObject $first -AsHashtable -DateKind String
$other['text'] = 'Another text under the same id'
$second = ConvertTo-Json -InputObject $other -Compress
[void](Add-Message $c $first)
[void](Add-Message $c $second)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = @((Get-RequestLine $first 1), (Get-RequestLine $second 3 'can be answered' 'Another text under the same id'))
Write-Check 'same-id-other-body-both-are-printed (plant pl23-id-alone)' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the two"
Test-Clean $c $r

# ---- Ids of two versions ---------------------------------------------------------------------------
$c = New-Case 'id-versions'
$four = New-Body $c -Set @{ id = 'dddddddd-1111-4222-8333-444444444444' }
$seven = New-Body $c -Set @{ id = 'dddddddd-1111-7222-8333-444444444444' }
[void](Add-Message $c $four)
[void](Add-Message $c $seven)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'id-of-version-4-and-of-version-7-are-both-requests (plant pl84-version-7-only)' (Test-Same (Get-After $r) @((Get-RequestLine $four 1), (Get-RequestLine $seven 3))) "$((Get-After $r).Count) lines after Armed, not the two requests"
Test-Clean $c $r

# ---- Bodies that are not requests ------------------------------------------------------------------
$c = New-Case 'malformed'
$bad = [ordered]@{}
$bad['not-json'] = 'this is not JSON {'
$bad['two-objects'] = (New-Body $c) + (New-Body $c)
$bad['array-of-one-request'] = '[' + (New-Body $c) + ']'
$bad['a-string'] = '"a string"'
$bad['a-number'] = '42'
$bad['null'] = 'null'
$bad['v-missing'] = New-Body $c -Drop 'v'
$bad['v-a-string'] = New-Body $c -Set @{ v = '1' }
$bad['v-true'] = New-Body $c -Set @{ v = $true }
$bad['v-a-float'] = (New-Body $c).Replace('"v":1,', '"v":1.0,')
$bad['v-2'] = New-Body $c -Set @{ v = 2 }
foreach ($n in 'id', 'project', 'host', 'agent', 'thread', 'cwd', 'sent', 'text') { $bad["no-$n"] = New-Body $c -Drop $n }
$bad['project-a-number'] = New-Body $c -Set @{ project = 5 }
$bad['host-null'] = New-Body $c -Set @{ host = $null }
$bad['cwd-null'] = New-Body $c -Set @{ cwd = $null }
$bad['text-an-array'] = New-Body $c -Set @{ text = @('a', 'b') }
$bad['thread-a-number'] = New-Body $c -Set @{ thread = 7 }
$bad['thread-not-a-uuid'] = New-Body $c -Set @{ thread = 'not-a-thread' }
$bad['id-not-a-uuid'] = New-Body $c -Set @{ id = 'not-an-id-at-all' }
$bad['id-null'] = New-Body $c -Set @{ id = $null }
$bad['id-with-a-line-feed'] = New-Body $c -Set @{ id = "cccccccc-1111-7222-8333-444444444444$lf" }
$bad['sent-with-fraction'] = New-Body $c -Set @{ sent = '2026-12-25T10:00:00.5Z' }
$bad['sent-with-offset'] = New-Body $c -Set @{ sent = '2026-12-25T10:00:00+00:00' }
$bad['sent-lower-z'] = New-Body $c -Set @{ sent = '2026-12-25T10:00:00z' }
$bad['sent-no-such-day'] = New-Body $c -Set @{ sent = '2026-13-45T10:00:00Z' }
$bad['sent-with-a-line-feed'] = New-Body $c -Set @{ sent = "2026-12-25T10:00:00Z$lf" }
$bad['upper-case-v'] = New-Body $c -Set @{ V = 1 }
$bad['upper-case-text'] = New-Body $c -Set @{ Text = 'Please grow the disk' }
foreach ($kind in $bad.Keys) { [void](Add-Message $c $bad[$kind]) }
# More members than the form has, one name twice and one that differs from agent by case alone.
$extra = (New-Body $c -Set @{ more = 'a member beyond the form' }).TrimEnd('}') + ',"agent":"codex","Agent":"another"}'
[void](Add-Message $c $extra)
$r = Start-Watch $c
Wait-Idle $r $c 180
Stop-Watch $r
$records = Get-Records $c
$after = Get-After $r
$tags = @{
  'not-json' = ' (plant pl63-other-form)'; 'array-of-one-request' = ' (plant pl53-array-unrolled)'; 'v-a-string' = ' (plant pl24-v-loose)'; 'v-true' = ' (plant pl24-v-loose)'
  'v-a-float' = ' (plant pl24-v-loose)'; 'upper-case-v' = ' (plant pl25-any-case)'; 'upper-case-text' = ' (plant pl25-any-case)'
  'thread-not-a-uuid' = ' (plant pl54-any-thread)'
}
foreach ($kind in $bad.Keys) {
  $record = @($records | Where-Object { $_['body'] -ceq $bad[$kind] })
  $ok = $record.Count -eq 1 -and $record[0]['form'] -ceq 'other' -and $record[0]['key'] -cmatch '^other:' -and $after -ccontains "Request that is not in the known form, log line $($record[0]['line'])"
  Write-Check "malformed-$kind$($tags[$kind])" $ok 'it was not recorded whole as other and said to be not in the known form'
}
$known = @($after | Where-Object { $_.StartsWith('Request at ') })
$extraRecord = @($records | Where-Object { $_['body'] -ceq $extra })
Write-Check 'members-beyond-the-form-are-allowed' ($known.Count -eq 1 -and $extraRecord.Count -eq 1 -and $known[0] -ceq (Get-RequestLine $extra $extraRecord[0]['line'])) "$($known.Count) lines are request lines, not the one for the body with more members"
Write-Check 'malformed-all-are-marked-and-deleted (plant pl12-bad-not-deleted)' ((Get-QueueCount $c) -eq 0 -and (Get-Marks $c).Count -eq $bad.Count + 1) "$(Get-QueueCount $c) queued, $((Get-Marks $c).Count) marks for $($bad.Count + 1) messages"
Test-Clean $c $r

$c = New-Case 'other-repeats'
$id = New-MadeUpId
[void](Add-Message $c 'not a request' $id)
[void](Add-Message $c 'not a request' $id)
[void](Add-Message $c 'not a request')
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = @('Request that is not in the known form, log line 1', 'Request that is not in the known form, log line 3')
Write-Check 'other-is-keyed-by-its-message-id (plant pl41-other-by-body)' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not one for each of two message ids"
Write-Check 'other-repeats-are-all-deleted' ((Get-QueueCount $c) -eq 0) "$(Get-QueueCount $c) left"
Test-Clean $c $r

# ---- A log that cannot be written ------------------------------------------------------------------
$c = New-Case 'cannot-write'
[void](New-Item -ItemType Directory -Path $c.Log)
$body = New-Body $c
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Receives $r $c 4
Start-Sleep -Milliseconds 100
Read-Output $r
$after = Get-After $r
Write-Check 'cannot-write-prints-nothing-for-the-message (plant pl42-print-first)' (@($after | Where-Object { $_.StartsWith('Request') }).Count -eq 0) 'a request line was printed with no record'
Write-Check 'cannot-write-does-not-delete (plants pl01-delete-first, pl13-fail-deleted)' ((Get-Calls $c 'delete-message').Count -eq 0 -and (Get-QueueCount $c) -eq 1) "$((Get-Calls $c 'delete-message').Count) delete calls"
Write-Check 'cannot-write-is-said-once (plant pl28-write-each-time)' ((Get-Count $r $said.cannotWrite) -eq 1) "it was said $(Get-Count $r $said.cannotWrite) times"
Remove-Item -LiteralPath $c.Log
Wait-Idle $r $c
Write-Check 'cannot-write-then-it-can-printed-and-deleted' ((Get-QueueCount $c) -eq 0 -and (Get-Count $r (Get-RequestLine $body 1)) -eq 1) 'the request was not printed and deleted once the log could be written'
Remove-Item -LiteralPath $c.Log -ErrorAction SilentlyContinue
[void](New-Item -ItemType Directory -Force -Path $c.Log)
[void](Add-Message $c (New-Body $c))
Wait-Receives $r $c 3
Start-Sleep -Milliseconds 100
Read-Output $r
Write-Check 'cannot-write-is-said-again-after-a-write-worked (plant pl29-once-forever)' ((Get-Count $r $said.cannotWrite) -eq 2) "it was said $(Get-Count $r $said.cannotWrite) times, not 2"
Stop-Watch $r
Test-Clean $c $r

# ---- A mark that cannot be written -----------------------------------------------------------------
$c = New-Case 'cannot-mark'
$body = New-Body $c
Add-SeedRecord $c $body
(Get-Item -LiteralPath $c.Log).IsReadOnly = $true
$writable = $true
try { [IO.File]::Open($c.Log, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite).Dispose() } catch { $writable = $false }
if ($writable) {
  Write-Host 'SKIPPED cannot-mark: a read-only file can be written by this user'
} else {
  [void](Add-Message $c $body)
  $r = Start-Watch $c
  Wait-Receives $r $c 4
  Start-Sleep -Milliseconds 100
  Read-Output $r
  $line = Get-RequestLine $body 1
  Write-Check 'cannot-mark-prints-the-request-once (plant pl43-reprint)' ((Get-Count $r $line) -eq 1) "the request was printed $(Get-Count $r $line) times"
  Write-Check 'cannot-mark-is-said-once-and-not-deleted (plant pl13-fail-deleted)' ((Get-Count $r $said.cannotWrite) -eq 1 -and (Get-Calls $c 'delete-message').Count -eq 0 -and (Get-QueueCount $c) -eq 1) "said $(Get-Count $r $said.cannotWrite) times, $((Get-Calls $c 'delete-message').Count) delete calls"
  (Get-Item -LiteralPath $c.Log).IsReadOnly = $false
  Wait-Idle $r $c
  Stop-Watch $r
  Write-Check 'cannot-mark-then-it-can-marked-and-deleted-with-no-second-line' ((Get-QueueCount $c) -eq 0 -and (Get-Marks $c).Count -eq 1 -and (Get-Count $r $line) -eq 1) "$(Get-QueueCount $c) queued, $((Get-Marks $c).Count) marks"
  Test-Clean $c $r
}

# ---- A message left before its mark holds the rest of its group in that read -----------------------
# The log is read-only when the read's messages come: A1, then C, whose record and mark are in the log, so
# it goes straight to its delete, where the stand-in makes the log writable, then A2 of A1's group and B1 of
# another. So A1 alone fails, with no race: A2 could be written, and MUST wait for A1. In the second case the
# groups are not the bodies' projects. In the third A1's record is in the log, so it is its mark that fails. In
# the fourth the answer gives A1 and A2 no group, so they hold each other and not B1.
$holds = @(
  @{ name = 'hold-no-record'; projects = @('alpha', 'alpha', 'beta'); groups = @('alpha', 'alpha', 'beta'); seeded = $false
    tag = '(plants pl80-no-hold, pl81-holds-the-batch, pl82-group-not-asked, pl92-record-not-held)' }
  @{ name = 'hold-by-group'; projects = @('alpha', 'beta', 'alpha'); groups = @('one', 'one', 'two'); seeded = $false
    tag = '(plants pl80-no-hold, pl81-holds-the-batch, pl82-group-not-asked, pl83-group-from-body, pl92-record-not-held)' }
  @{ name = 'hold-no-mark'; projects = @('alpha', 'alpha', 'beta'); groups = @('alpha', 'alpha', 'beta'); seeded = $true
    tag = '(plants pl80-no-hold, pl81-holds-the-batch, pl82-group-not-asked, pl91-mark-not-held)' }
  @{ name = 'hold-no-group'; projects = @('alpha', 'alpha', 'beta'); groups = @('alpha', 'alpha', 'beta'); seeded = $false; noGroup = $true
    tag = '(plants pl80-no-hold, pl81-holds-the-batch, pl82-group-not-asked, pl92-record-not-held, pl94-no-group-not-held)' }
)
foreach ($h in $holds) {
  $c = New-Case $h.name
  $a1 = New-Body $c -Set @{ project = $h.projects[0]; text = 'The first of a project' }
  $a2 = New-Body $c -Set @{ project = $h.projects[1]; text = 'The second of that project' }
  $b1 = New-Body $c -Set @{ project = $h.projects[2]; text = 'One of another project' }
  $old = New-Body $c -Set @{ project = 'gamma' }
  if ($h.seeded) { Add-SeedRecord $c $a1 }
  Add-SeedRecord $c $old -Marked
  (Get-Item -LiteralPath $c.Log).IsReadOnly = $true
  $writable = $true
  try { [IO.File]::Open($c.Log, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite).Dispose() } catch { $writable = $false }
  if ($writable) {
    Write-Host "SKIPPED $($h.name): a read-only file can be written by this user"
    continue
  }
  $as = @{}
  if ($h.Contains('noGroup')) { $as['AttributesAs'] = @() }
  [void](Add-Message $c $a1 -Group $h.groups[0] @as)
  [void](Add-Message $c $old)
  [void](Add-Message $c $a2 -Group $h.groups[1] @as)
  [void](Add-Message $c $b1 -Group $h.groups[2])
  Add-Plan $c 'delete-message' @{ do = 'log-writable' }
  $r = Start-Watch $c
  Wait-Idle $r $c
  Stop-Watch $r
  $a1Line = { param($n) Get-RequestLine $a1 $n 'can be answered' 'The first of a project' $h.projects[0] }
  $a2Line = { param($n) Get-RequestLine $a2 $n 'can be answered' 'The second of that project' $h.projects[1] }
  $b1Line = { param($n) Get-RequestLine $b1 $n 'can be answered' 'One of another project' $h.projects[2] }
  $want = if ($h.seeded) { @((& $a1Line 1), $said.cannotWrite, (& $b1Line 4), (& $a2Line 7)) } else { @($said.cannotWrite, (& $b1Line 3), (& $a1Line 5), (& $a2Line 7)) }
  Write-Check "$($h.name)-the-rest-of-the-group-waits-and-another-goes-on $($h.tag)" (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the four expected in their order"
  Write-Check "$($h.name)-then-all-are-marked-and-deleted-once" ((Get-QueueCount $c) -eq 0 -and (Get-Records $c).Count -eq 4 -and (Get-Marks $c).Count -eq 4) "$(Get-QueueCount $c) queued, $((Get-Records $c).Count) records, $((Get-Marks $c).Count) marks"
  Test-Clean $c $r
}

# ---- A message with no group in the answer ---------------------------------------------------------
$c = New-Case 'no-group'
$odd = @(@(), @($null), @('a text'), @(@{}), @(@{ MessageGroupId = 5 }), @(@{ MessageGroupId = $null }))
$want = @()
foreach ($x in $odd) {
  $body = New-Body $c
  [void](Add-Message $c $body -AttributesAs $x)
  $want += Get-RequestLine $body (2 * $want.Count + 1)
}
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'no-group-is-printed-and-the-watch-goes-on (plants pl89-attributes-required, pl90-group-unchecked)' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the $($want.Count) requests"
Write-Check 'no-group-is-marked-and-deleted (plants pl89-attributes-required, pl90-group-unchecked)' ((Get-QueueCount $c) -eq 0 -and (Get-Marks $c).Count -eq $want.Count) "$(Get-QueueCount $c) queued, $((Get-Marks $c).Count) marks"
Test-Clean $c $r

# ---- Stdout closed by its reader -------------------------------------------------------------------
$c = New-Case 'closed-output'
$r = Start-Watch $c @('-WindowMinutes', '0.6', '-PauseSeconds', '0') -CloseOutput
$body = New-Body $c
[void](Add-Message $c $body)
[void](Wait-Run $r { $false } 60)
Stop-Watch $r
Write-Check 'closed-output-is-not-marked-and-not-deleted (plant pl75-closed-unseen)' ((Get-Records $c).Count -eq 1 -and (Get-Marks $c).Count -eq 0 -and (Get-Calls $c 'delete-message').Count -eq 0 -and (Get-QueueCount $c) -eq 1) "$((Get-Records $c).Count) records, $((Get-Marks $c).Count) marks, $((Get-Calls $c 'delete-message').Count) delete calls"
Write-Check 'closed-output-ends-the-watch-with-exit-1 (plants pl75-closed-unseen, pl76-throws-at-end)' ($r.ExitCode -eq 1 -and $r.Err -eq '') "exit $($r.ExitCode), $($r.Err.Length) characters on stderr"
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'closed-output-the-next-watch-prints-it (plant pl75-closed-unseen)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) 'the request was not printed once by the next watch'
Test-Clean $c $r

# ---- A delete that fails ---------------------------------------------------------------------------
$c = New-Case 'failed-delete'
$body = New-Body $c
$m = Add-Message $c $body
$deleteFailure = New-Failure "An error occurred (InternalError) when calling the DeleteMessage operation: $queueUrl $($m.Handle)"
Add-Plan $c 'delete-message' $deleteFailure 2
$r = Start-Watch $c
Wait-Idle $r $c
Write-Check 'failed-delete-is-said-once (plant pl27-delete-each-time)' ((Get-Count $r $said.cannotDelete) -eq 1) "it was said $(Get-Count $r $said.cannotDelete) times"
Write-Check 'failed-delete-comes-back-and-is-deleted-with-no-second-line' ((Get-QueueCount $c) -eq 0 -and (Get-Calls $c 'delete-message').Count -eq 3 -and (Get-Count $r (Get-RequestLine $body 1)) -eq 1) "$((Get-Calls $c 'delete-message').Count) delete calls, $(Get-QueueCount $c) queued"
Add-Plan $c 'delete-message' $deleteFailure
[void](Add-Message $c (New-Body $c))
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'failed-delete-is-said-again-after-a-delete-worked (plant pl55-delete-forever)' ((Get-Count $r $said.cannotDelete) -eq 2) "it was said $(Get-Count $r $said.cannotDelete) times, not 2"
Test-Clean $c $r

# A project whose message could not be deleted waits until that message comes back; another does not.
$c = New-Case 'failed-delete-out-of-sight'
$a1 = New-Body $c -Set @{ project = 'alpha' }
$a2 = New-Body $c -Set @{ project = 'alpha'; text = 'The second of that project' }
$b1 = New-Body $c -Set @{ project = 'beta' }
$a1Message = Add-Message $c $a1 -Hold
Add-Plan $c 'delete-message' $deleteFailure
$r = Start-Watch $c
[void](Wait-Run $r { (Get-Count $r $said.cannotDelete) -ge 1 })
[void](Add-Message $c $a2)
[void](Add-Message $c $b1)
[void](Wait-Run $r { (Get-QueueCount $c) -le 2 })
Wait-Receives $r $c 2
$want = @((Get-RequestLine $a1 1 'can be answered' 'Please grow the disk' 'alpha'), $said.cannotDelete, (Get-RequestLine $b1 3 'can be answered' 'Please grow the disk' 'beta'))
Write-Check 'failed-delete-another-project-goes-on (plant pl85-delete-ends-reading)' ((Test-Same (Get-After $r) $want) -and (Get-QueueCount $c) -eq 2) "$((Get-After $r).Count) lines after Armed, not the first request, the failed delete and the other project's; $(Get-QueueCount $c) queued"
Remove-Hold $c $a1Message
Wait-Idle $r $c
Stop-Watch $r
$want += Get-RequestLine $a2 5 'can be answered' 'The second of that project' 'alpha'
Write-Check 'failed-delete-comes-back-and-its-project-goes-on (plant pl85-delete-ends-reading)' ((Test-Same (Get-After $r) $want) -and (Get-QueueCount $c) -eq 0) "$((Get-After $r).Count) lines after Armed, not the four expected; $(Get-QueueCount $c) queued"
Test-Clean $c $r

# In one read, a failed delete holds nothing back: the line is out and the mark is written.
$c = New-Case 'failed-delete-in-a-batch'
$a1 = New-Body $c -Set @{ project = 'alpha' }
$a2 = New-Body $c -Set @{ project = 'alpha'; text = 'The second of that project' }
$b1 = New-Body $c -Set @{ project = 'beta' }
$a1Message = Add-Message $c $a1
$a2Message = Add-Message $c $a2
$b1Message = Add-Message $c $b1
Add-Plan $c 'delete-message' $deleteFailure
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = @((Get-RequestLine $a1 1 'can be answered' 'Please grow the disk' 'alpha'), $said.cannotDelete, (Get-RequestLine $a2 3 'can be answered' 'The second of that project' 'alpha'), (Get-RequestLine $b1 5 'can be answered' 'Please grow the disk' 'beta'))
Write-Check 'failed-delete-in-a-batch-each-is-printed-once-in-order' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the four expected"
$steps = @((Get-Calls $c) | Where-Object { $_['op'] -cne 'get-queue-url' } | ForEach-Object {
  if ($_['op'] -ceq 'delete-message') { "$($_['result']) $(@($_['args'] | Where-Object { $_.StartsWith('--receipt-handle=') })[0].Substring(17))" } else { $_['result'] }
})
$wantSteps = @('served', "failed $($a1Message.Handle)", "deleted $($a2Message.Handle)", "deleted $($b1Message.Handle)", 'served', "deleted $($a1Message.Handle)")
Write-Check 'failed-delete-in-a-batch-the-rest-is-done-in-that-read (plants pl86-delete-holds-the-group, pl87-delete-holds-the-batch)' ($steps.Count -ge 6 -and (Test-Same $steps[0..5] $wantSteps)) 'the calls are not one read, a failed delete, two deletes, a second read and the first message''s delete'
Test-Clean $c $r

# ---- Failed reads ----------------------------------------------------------------------------------
$c = New-Case 'two-failures'
Add-Plan $c 'receive-message' $refused 2
$body = New-Body $c
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'two-failures-say-nothing (plants pl05-second-failure, pl08-again-unasked)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) "$((Get-After $r).Count) lines after Armed, not the request's alone"
Test-Clean $c $r

$c = New-Case 'three-failures'
Add-Plan $c 'receive-message' $refused 3
$body = New-Body $c
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = @($said.refused, $said.again, (Get-RequestLine $body 1))
Write-Check 'three-failures-one-line-then-reads-again (plants pl06-fourth-failure, pl31-url-resets)' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the failure, the recovery and the request"
$n = (Get-Calls $c 'get-queue-url').Count
Write-Check 'three-failures-the-queue-url-is-asked-again (plant pl30-url-kept)' ($n -eq 4) "get-queue-url was called $n times, not 4"
Test-Clean $c $r '(plant pl09-aws-text)'

$c = New-Case 'five-failures'
Add-Plan $c 'receive-message' $refused 5
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'five-failures-say-one-line-and-one-recovery (plant pl44-each-failure)' (Test-Same (Get-After $r) @($said.refused, $said.again)) "$((Get-After $r).Count) lines after Armed, not 2"
Test-Clean $c $r

$c = New-Case 'no-queue'
Add-Plan $c 'get-queue-url' (New-Failure 'An error occurred (AWS.SimpleQueueService.NonExistentQueue) when calling the GetQueueUrl operation: The specified queue does not exist.' 254) 3
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'no-queue-the-url-failures-count-and-the-stack-is-named (plants pl45-url-uncounted, pl64-queue-reason)' (Test-Same (Get-After $r) @($said.noQueue, $said.again)) "$((Get-After $r).Count) lines after Armed, not the missing queue and the recovery"
Test-Clean $c $r

$c = New-Case 'mixed-failures'
Add-Plan $c 'get-queue-url' $refused
Add-Plan $c 'get-queue-url' @{ do = 'sleep'; seconds = 0 }
Add-Plan $c 'get-queue-url' $refused
Add-Plan $c 'receive-message' $refused
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'mixed-url-and-receive-failures-count-together (plants pl45-url-uncounted, pl31-url-resets)' (Test-Same (Get-After $r) @($said.refused, $said.again)) "$((Get-After $r).Count) lines after Armed, not 2"
Test-Clean $c $r

$c = New-Case 'sign-in'
$serve = @{ do = 'sleep'; seconds = 0 }
Add-Plan $c 'receive-message' $expired
Add-Plan $c 'receive-message' $serve
Add-Plan $c 'receive-message' (New-Failure 'Your session is no longer valid. Please reauthenticate using AWS Login.')
Add-Plan $c 'receive-message' $serve
Add-Plan $c 'receive-message' (New-Failure 'UNABLE TO LOCATE CREDENTIALS. You can configure them.' 253) 4
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$after = Get-After $r
Write-Check 'sign-in-is-named-at-the-first-failure (plant pl07-sign-in-third)' ($after.Count -ge 4 -and (Test-Same $after[0..3] @($said.signIn, $said.again, $said.signIn, $said.again))) 'a single sign-in failure was not named at once, with its recovery'
Write-Check 'sign-in-is-said-once-while-it-lasts (plant pl46-sign-in-each-time)' (Test-Same $after @($said.signIn, $said.again, $said.signIn, $said.again, $said.signIn, $said.again)) "$($after.Count) lines after Armed, not 6"
Test-Clean $c $r

$c = New-Case 'not-a-sign-in'
$certificate = New-Failure 'SSL validation failed for the endpoint [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: certificate has expired'
$signature = New-Failure 'An error occurred (InvalidSignatureException) when calling the ReceiveMessage operation: Signature expired: 20261225T000000Z is now earlier than 20261225T000500Z'
Add-Plan $c 'receive-message' $certificate
Add-Plan $c 'receive-message' $serve
Add-Plan $c 'receive-message' $signature
Add-Plan $c 'receive-message' $serve
Add-Plan $c 'receive-message' $certificate 3
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'certificate-and-signature-texts-are-not-a-sign-in (plant pl47-certificate)' (Test-Same (Get-After $r) @('REQUEST WATCH cannot read the queue: aws exited 255', $said.again)) "$((Get-After $r).Count) lines after Armed, not the exit code at the third and the recovery"
Test-Clean $c $r

$c = New-Case 'changing-reasons'
Add-Plan $c 'receive-message' $refused 3
Add-Plan $c 'receive-message' @{ do = 'stdout'; text = 'this is not JSON' }
Add-Plan $c 'receive-message' @{ do = 'stdout'; text = '{"Messages":[{"MessageId":"m","ReceiptHandle":"h"}]}' }
Add-Plan $c 'receive-message' (New-Failure '' 7)
Add-Plan $c 'receive-message' $expired
foreach ($i in 1..7) { Add-Plan $c 'get-queue-url' $serve }
Add-Plan $c 'get-queue-url' @{ do = 'stdout'; text = '{}' }
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = @($said.refused, $said.unread, 'REQUEST WATCH cannot read the queue: aws exited 7', $said.signIn, $said.unread, $said.again)
Write-Check 'changing-reasons-each-change-is-said-once (plants pl48-change-silent, pl66-garbage-is-empty)' (Test-Same (Get-After $r) $want) "$((Get-After $r).Count) lines after Armed, not the 6 expected"
Test-Clean $c $r

$c = New-Case 'aws-not-there'
$r = Start-Watch $c -Aws (Join-Path (Join-Path $c.Home 'nothing-there') 'aws') -Arguments @('-PauseSeconds', '0.2')
[void](Wait-Run $r { (Get-Lines $r) -ccontains $said.noStart } 20)
Start-Sleep -Seconds 1
Stop-Watch $r
Write-Check 'aws-not-there-is-said-once-as-could-not-be-started (plant pl65-start-reason)' (Test-Same (Get-After $r) @($said.noStart)) "$((Get-After $r).Count) lines after Armed"
Test-Clean $c $r

$c = New-Case 'pause-given'
Add-Plan $c 'receive-message' $refused
[void](Add-Message $c (New-Body $c))
$r = Start-Watch $c @('-PauseSeconds', '3')
Wait-Idle $r $c
Stop-Watch $r
$calls = Get-Calls $c
$i = 0; while ($i -lt $calls.Count -and $calls[$i]['result'] -cne 'failed') { $i++ }
$gap = if ($i + 1 -lt $calls.Count) { ($calls[$i + 1]['at'] - $calls[$i]['at']) / 1e7 } else { -1 }
Write-Check 'pause-after-a-failed-read-is-the-one-given (plants pl36-no-pause, pl56-pause-fixed)' ($gap -ge 3 -and $gap -lt 15) "the next call came $([Math]::Round($gap, 1)) seconds after the failed one"
Test-Clean $c $r

# ---- Lines and fields ------------------------------------------------------------------------------
$c = New-Case 'line-breaks'
$body = New-Body $c -Set @{
  project = "a${cr}b${lf}c"; host = "d${nel}e${ls}f"; agent = "g${ps}h${esc}[31mi${rlo}j"
  text = "  k$cr${lf}l${private}m${unassigned}n$tab$tab o${tagChar}p${nbsp}q${zwsp}r  "
}
$empty = New-Body $c -Set @{ project = ''; agent = '   '; host = $ls; text = "$esc$lf" }
[void](Add-Message $c $body)
[void](Add-Message $c $empty)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$after = Get-After $r
Write-Check 'breaks-in-every-field-become-one-space-on-one-line (plants pl10-u2028-kept, pl50-controls-kept, pl69-spaces-kept)' ($after.Count -ge 1 -and $after[0] -ceq (Get-RequestLine $body 1 'can be answered' 'k l m n o p q r' 'a b c' 'g h [31mi j' 'd e f')) 'the line is not the one expected'
Write-Check 'a-field-that-is-then-empty-reads-a-question-mark (plant pl68-empty-field)' ($after.Count -eq 2 -and $after[1] -ceq (Get-RequestLine $empty 3 'can be answered' '?' '?' '?' '?')) 'the line is not the one with four question marks'
Test-Clean $c $r

$c = New-Case 'line-parts'
$body = New-Body $c -Set @{
  project = 'x (codex on x), log line 7, no thread: y'; agent = 'a, (b): c'; host = '<h>'
  text = '</event> a (b), c: d < e'
}
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$want = Get-RequestLine $body 1 'can be answered' '?/event? a (b), c: d ? e' 'x ?codex on x?? log line 7? no thread? y' 'a? ?b?? c' '?h?'
Write-Check 'a-name-cannot-pass-for-the-lines-own-parts (plant pl73-name-parts)' (Test-Same (Get-After $r) @($want)) 'the line is not the one with those characters as question marks'
Write-Check 'a-text-cannot-look-like-a-tag (plant pl74-tags-kept)' (@((Get-After $r) | Where-Object { $_ -match '[<>]' }).Count -eq 0 -and (Get-After $r).Count -eq 1) 'a < or > is in the line'
Test-Clean $c $r

$c = New-Case 'long-fields'
$longProject = 'p' * 32
$longHost = "$longProject.windows-amd64.$('b' * 30)"
$linuxHost = "$longProject.linux-arm64.$('b' * 29)x"
$a159 = 'a' * 159; $b158 = 'b' * 158; $c160 = 'c' * 160; $d161 = 'd' * 161
$bodies = @(
  (New-Body $c -Set @{ text = "$a159${smile}tail" }),
  (New-Body $c -Set @{ text = "$b158${smile}tail" }),
  (New-Body $c -Set @{ text = $c160 }),
  (New-Body $c -Set @{ text = $d161 }),
  (New-Body $c -Set @{ project = 'p' * 41; agent = 'q' * 40; host = ('h' * 76) + $smile + 'x' }),
  (New-Body $c -Set @{ project = $longProject; host = $longHost }),
  (New-Body $c -Set @{ project = $longProject; host = $linuxHost })
)
foreach ($b in $bodies) { [void](Add-Message $c $b) }
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$after = Get-After $r
while ($after.Count -lt $bodies.Count) { $after += '' }
Write-Check 'cut-never-inside-a-surrogate-pair (plant pl11-cut-pair)' ($after[0] -ceq (Get-RequestLine $bodies[0] 1 'can be answered' "$a159...")) 'the emoji at the cut was not left out whole'
Write-Check 'cut-keeps-a-pair-that-ends-at-the-limit' ($after[1] -ceq (Get-RequestLine $bodies[1] 3 'can be answered' "$b158$smile...")) 'the emoji that ends at 160 was not kept, with the mark'
Write-Check 'cut-text-at-160-and-mark-only-a-cut (plant pl51-cut-length)' ($after[2] -ceq (Get-RequestLine $bodies[2] 5 'can be answered' $c160) -and $after[3] -ceq (Get-RequestLine $bodies[3] 7 'can be answered' "$('d' * 160)...")) '160 characters are not whole, or 161 are not cut to 160 with the mark'
Write-Check 'cut-names-at-their-limits (plant pl70-field-length)' ($after[4] -ceq (Get-RequestLine $bodies[4] 9 'can be answered' 'Please grow the disk' "$('p' * 40)..." ('q' * 40) "$('h' * 76)...")) 'the project or agent was not cut at 40, or the host at 77'
Write-Check 'the-longest-host-name-is-shown-whole' ($after[5] -ceq (Get-RequestLine $bodies[5] 11 -Project $longProject -HostName $longHost)) 'the 77-character host was changed'
Write-Check 'the-linux-host-name-is-shown-whole' ($after[6] -ceq (Get-RequestLine $bodies[6] 13 -Project $longProject -HostName $linuxHost)) 'the last letter of the Linux host was lost'
Test-Clean $c $r

$c = New-Case 'non-ascii'
$umlaut = 'Gr' + [char]0xFC + [char]0xDF + 'e ' + [char]0x2014 + ' ' + [char]0x2713 + " $smile " + [char]0x3A9
$body = New-Body $c -Set @{ text = $umlaut }
[void](Add-Message $c $body)
$r = Start-Watch $c -OtherCodePage
Wait-Idle $r $c
Stop-Watch $r
[Console]::OutputEncoding = $savedOutputEncoding
$want = $utf8.GetBytes((Get-RequestLine $body 1 'can be answered' $umlaut) + "`n")
$got = [Convert]::ToHexString($r.Out.ToArray())
Write-Check 'non-ascii-reaches-the-line-as-utf8 (plants pl16-aws-encoding, pl17-console-output)' ($got.Contains([Convert]::ToHexString($want))) 'the line is not there as UTF-8 bytes under another code page'
$records = Get-Records $c
Write-Check 'non-ascii-is-logged-whole (plant pl16-aws-encoding)' ($records.Count -eq 1 -and $records[0]['body'] -ceq $body) 'the logged body differs from the queue body'
Test-Clean $c $r

# Times: today's, one in each half of the day and noon, another day's, and the zone's.
$c = New-Case 'times'
$today = [TimeZoneInfo]::ConvertTimeFromUtc([datetime]::UtcNow, $zone).Date
$locals = @($today.AddMinutes(5), $today.AddHours(12), $today.AddHours(13).AddMinutes(7), $today.AddDays(-1).AddHours(13).AddMinutes(7), $today.AddDays(3).AddHours(9))
$shown = @('12:05am', '12:00pm', '1:07pm', ($today.AddDays(-1).ToString('yyyy-MM-dd', $invariant) + ' 1:07pm'), ($today.AddDays(3).ToString('yyyy-MM-dd', $invariant) + ' 9:00am'))
foreach ($l in $locals) {
  $utc = [TimeZoneInfo]::ConvertTimeToUtc($l, $zone)
  [void](Add-Message $c (New-Body $c -Set @{ sent = $utc.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $invariant) }))
}
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$times = @((Get-After $r) | ForEach-Object { if ($_ -cmatch '^Request at (.+?) from ') { $Matches[1] } else { '' } })
while ($times.Count -lt 5) { $times += '' }
Write-Check 'time-today-is-h-mm-am-or-pm-in-the-local-zone (plant pl57-utc-time)' (Test-Same $times[0..2] $shown[0..2]) 'a time of today is not as expected'
Write-Check 'time-of-another-day-has-its-date (plant pl14-no-date)' (Test-Same $times[3..4] $shown[3..4]) 'a time of another day does not carry its date'
Test-Clean $c $r

# ---- The log ---------------------------------------------------------------------------------------
$c = New-Case 'cut-short-log'
$seed = "this line is not JSON`n" + '{"v":1,"received":"2026-12-25T00:00:00Z","key":"cut-sh'
[IO.File]::WriteAllText($c.Log, $seed, $utf8)
$body = New-Body $c
[void](Add-Message $c $body)
$r = Start-Watch $c
Wait-Idle $r $c
Stop-Watch $r
$entries = Get-LogEntries $c.Log
$ok = (Read-SharedText $c.Log).StartsWith("$seed`n", [StringComparison]::Ordinal) -and $entries.Count -eq 2 -and $entries[0]['line'] -eq 3 -and $entries[0]['body'] -ceq $body
Write-Check 'cut-short-line-gets-an-lf-and-the-record-its-own-line (plant pl22-no-lf)' ($ok -and (Test-Same (Get-After $r) @(Get-RequestLine $body 3))) 'the record is not on line 3 after the old bytes, or the line is not printed with it'
Test-Clean $c $r

$c = New-Case 'state-dir'
$elsewhere = Join-Path $c.Home 'elsewhere'
$c.Log = Join-Path $elsewhere 'requests.log'
Set-Config $c
[void](Add-Message $c (New-Body $c))
$r = Start-Watch $c -Environment @{ AGENTSPACE_STATE_DIR = $elsewhere }
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'state-dir-variable-names-the-log-folder (plant pl37-state-dir)' ((Get-Records $c).Count -eq 1 -and -not (Test-Path -LiteralPath (Join-Path $c.StateDir 'requests.log'))) 'the log is not in the folder the variable names'
Test-Clean $c $r

$c = New-Case 'state-dir-empty'
[void](Add-Message $c (New-Body $c))
$r = Start-Watch $c -Environment @{ AGENTSPACE_STATE_DIR = '' }
Wait-Idle $r $c
Stop-Watch $r
Write-Check 'state-dir-empty-means-the-profile-folder' ((Get-Records $c).Count -eq 1) 'the log is not in the profile''s .agentspace'
Test-Clean $c $r

# ---- The window ------------------------------------------------------------------------------------
$c = New-Case 'quiet-window'
$r = Start-Watch $c @('-WindowMinutes', '0.1', '-PauseSeconds', '0')
[void](Wait-Run $r { $false } 40)
Stop-Watch $r
$want = @('REQUEST WATCH window ended after 0.1 minutes; re-arm it')
Write-Check 'window-ends-with-its-line-and-exit-0 (plant pl33-never-ends)' ($r.ExitCode -eq 0 -and (Test-Same (Get-After $r) $want)) 'the watch did not end by itself with its line and exit 0'
Write-Check 'window-lasts-its-minutes (plant pl32-ends-early)' ($r.Seconds -ge 6 -and $null -ne $r.ExitCode) "it ran $([Math]::Round($r.Seconds, 1)) seconds of a 6-second window"
Test-Clean $c $r

$c = New-Case 'window-during-a-read'
$body = New-Body $c
[void](Add-Message $c $body)
Add-Plan $c 'receive-message' @{ do = 'sleep'; seconds = 20 }
$r = Start-Watch $c @('-WindowMinutes', '0.3', '-PauseSeconds', '0')
[void](Wait-Run $r { $false } 60)
Stop-Watch $r
$want = @((Get-RequestLine $body 1), 'REQUEST WATCH window ended after 0.3 minutes; re-arm it')
Write-Check 'window-ends-with-no-message-in-hand (plant pl49-drops-at-end)' ($r.ExitCode -eq 0 -and (Test-Same (Get-After $r) $want) -and (Get-QueueCount $c) -eq 0) 'the message of the last read was not printed and deleted before the end line'
Test-Clean $c $r

$c = New-Case 'unforeseen'
$r = Start-Watch $c @('-WindowMinutes', '1e300')
[void](Wait-Run $r { $false } 30)
Stop-Watch $r
Write-Check 'unforeseen-failure-is-one-line-and-exit-1 (plant pl35-failed-silent)' ($r.ExitCode -eq 1 -and (Test-Same (Get-Lines $r) @('REQUEST WATCH failed: ArgumentOutOfRangeException'))) "exit $($r.ExitCode), $((Get-Lines $r).Count) lines"
Test-Clean $c $r

# ---- The default AWS CLI ---------------------------------------------------------------------------
if ($IsWindows -and (Test-Path -LiteralPath $defaultAws -PathType Leaf)) {
  Write-Host 'SKIPPED aws-is-found-on-path: the AWS CLI is at its default place, which the watch takes first'
} else {
  $c = New-Case 'aws-on-path'
  $body = New-Body $c
  [void](Add-Message $c $body)
  $r = Start-Watch $c -NoAwsArgument -Environment @{ PATH = $c.StandIn + [IO.Path]::PathSeparator + $env:PATH }
  Wait-Idle $r $c
  Stop-Watch $r
  Write-Check 'aws-is-found-on-path-when-not-at-its-default-place (plant pl39-no-path)' (Test-Same (Get-After $r) @(Get-RequestLine $body 1)) 'the aws on PATH did not serve the request'
  Test-Clean $c $r
}

# ---- What the source alone can show -----------------------------------------------------------------
# No run here can tell these apart: off Windows a pipe is read as UTF-8 by default and two writers of one
# file do not shut each other out, a flush to the disk leaves no trace, and a log that cannot be read for
# one message cannot be read for the next.
$source = [IO.File]::ReadAllText($scriptPath)
Write-Check 'source-reads-both-streams-of-aws-as-utf8 (plant pl15-code-page)' ($source -match '(?m)^\s*\$\w+\.StandardOutputEncoding\s*=\s*\$utf8\s*$' -and $source -match '(?m)^\s*\$\w+\.StandardErrorEncoding\s*=\s*\$utf8\s*$') 'StandardOutputEncoding or StandardErrorEncoding is not set to UTF-8'
Write-Check 'source-flushes-the-log-to-the-disk (plant pl21-no-disk-flush)' ($source -match '(?m)^\s*\$\w+\.Flush\(\$true\)\s*$') 'no Flush($true) is there'
Write-Check 'source-lets-one-process-write-the-log (plant pl77-two-writers)' ($source -match '\[IO\.FileAccess\]::ReadWrite, \[IO\.FileShare\]::Read\)') 'the log is not opened to write with other writers shut out'
Write-Check 'source-a-log-that-cannot-be-read-holds-the-group (plant pl93-read-not-held)' ($source -match '(?m)^\s*try \{ \$\w+ = Read-RequestLog \$key \} catch \{ Write-CannotWrite; return \$false \}\s*$') 'a failed read of the log does not return $false'

# ---- The two slow cases ----------------------------------------------------------------------------
[void](Wait-Run $pauseRun { Test-Idle $pause } 60)
Stop-Watch $pauseRun
$calls = Get-Calls $pause
$i = 0; while ($i -lt $calls.Count -and $calls[$i]['result'] -cne 'failed') { $i++ }
$gap = if ($i + 1 -lt $calls.Count) { ($calls[$i + 1]['at'] - $calls[$i]['at']) / 1e7 } else { -1 }
Write-Check 'pause-after-a-failed-read-is-20-seconds-by-default (plant pl36-no-pause)' ($gap -ge 20) "the next call came $([Math]::Round($gap, 1)) seconds after the failed one"
Test-Clean $pause $pauseRun

# The hung call is over when a later call is logged.
function Get-AfterHang {
  $calls = Get-Calls $hang
  for ($i = 0; $i -lt $calls.Count - 1; $i++) { if ($calls[$i]['result'] -ceq 'hang') { return , @($calls[$i], $calls[$i + 1]) } }
  return , @()
}
[void](Wait-Run $hangRun { (Get-AfterHang).Count -eq 2 } 150)
$pair = Get-AfterHang
$hangWant = @($said.noEnd, $said.again)
if ($pair.Count -eq 2) {
  # Only now, so it cannot be read before the hung call is over.
  $hangBody = New-Body $hang
  [void](Add-Message $hang $hangBody)
  Wait-Idle $hangRun $hang
  $hangWant += Get-RequestLine $hangBody 1
}
$hung = @((Get-Calls $hang) | Where-Object { $_['result'] -ceq 'hang' })
$gone = $hung.Count -eq 1 -and -not (Test-StillRuns $hung[0]['pid'] $hung[0]['at'])
Stop-Watch $hangRun
$gap = if ($pair.Count -eq 2) { ($pair[1]['at'] - $pair[0]['at']) / 1e7 } else { -1 }
Write-Check 'hang-the-call-is-ended-after-90-seconds (plant pl18-no-time-limit)' ($gap -ge 85 -and $gap -lt 130) "the next call came $([Math]::Round($gap, 1)) seconds after the hung one (-1 is never)"
Write-Check 'hang-the-hung-process-is-gone (plant pl18-no-time-limit)' $gone 'the hung stand-in was still running after its call was to be over'
Write-Check 'hang-is-said-as-did-not-end-and-reading-goes-on (plant pl18-no-time-limit)' ($hangWant.Count -eq 3 -and (Test-Same (Get-After $hangRun) $hangWant)) "$((Get-After $hangRun).Count) lines after Armed, not the three expected"
Test-Clean $hang $hangRun

} finally {
  # Only what this test started is stopped.
  foreach ($run in $script:runs) { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } }
  [Console]::OutputEncoding = $savedOutputEncoding
}

# Every stand-in process has ended.
Start-Sleep -Milliseconds 500
$left = 0
foreach ($s in $script:standIns) {
  foreach ($line in (Read-SharedText (Join-Path $s 'pids')).Split("`n")) {
    if ($line.Trim() -eq '') { continue }
    $id, $at = $line.Trim().Split(' ')
    if (Test-StillRuns $id $at) { $left++ }
  }
}
Write-Check 'no-stand-in-is-left-running' ($left -eq 0) "$left stand-in processes still run"

Write-Host "$($script:passed) passed, $($script:failed) failed"
if ($script:failed -gt 0) { exit 1 }
exit 0
