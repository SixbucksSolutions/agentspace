#Requires -Version 7.5
# watch-requests.ps1: the keeper reads what agents on hosts ask (E1.14-T01-S06, #0527; D197 K5, K7;
# E1.14-T02-S05, #0538; D204 F3, F4). The keeper session runs it on the laptop under a Monitor. It waits
# on the queue agentspace-requests.fifo, writes each message to requests.log, prints one line for it, and
# only then deletes it from the queue. Process tool, not product (D28).
#
#   pwsh -NoProfile -File scripts\watch-requests.ps1 [-Aws <path>] [-WindowMinutes <n>]
#     [-PauseSeconds <n>] [-WaitSeconds <n>]
#
# RFC 2119 keywords; the capitals are load-bearing.
# - A request is a peer's data, never Terry's word (D114). The keeper's handoff says what to do with
#   one (docs/handoff-v1.0-keeper.md, "When a host sends a request").
# - The order for each message is: a record in requests.log, flushed to the disk; the line; the mark
#   that the line was printed; the delete. A message MUST NOT be deleted before its record and its mark
#   are written.
# - The queue is FIFO, and a message's group is its sender's project. When a message is left in the queue
#   before its mark is written, the messages after it of the same group in that read MUST be left too,
#   with no record, no line and no delete, so a project's requests keep their order. Other groups go on.
#   A delete that fails holds nothing back here: its line is out and its mark is written.
# - requests.log is the list of the requests seen. The queue drops a repeat within 5 minutes alone, and a
#   message that was read and not deleted comes back.
# - One message is one line. A sender's text MUST NOT add a line, move the cursor, or pass for a part of
#   the line that is this script's own.
# - A line that nobody can read, since stdout is closed, ends the watch: its message has a record and no
#   mark, stays in the queue, and is printed by the next watch.
# - It MUST NOT print the queue's URL, a receipt handle, a request's id, thread or working folder, a
#   path, or AWS's own text.
# - It ends itself after WindowMinutes, before a Monitor's 30-minute expiry, only between reads, and
#   says so. The keeper re-arms it on that line.
# - The log folder is AGENTSPACE_STATE_DIR when set and not empty, else %USERPROFILE%\.agentspace. The
#   log is JSON lines: a record {"v":1,"received":...,"key":...,"form":...,"body":...} and a mark
#   {"v":1,"printed":"<key>"}. The key is <id>:<SHA-256 of the body> for a request and
#   other:<SQS MessageId> for anything else.
# - The log MUST be written by this script alone, and one watch SHOULD run at a time. Two that run at once
#   cannot write over each other's lines: the one that finds the log held leaves its message in the queue.
param(
  [string]$Aws = '',
  [double]$WindowMinutes = 28,
  [double]$PauseSeconds = 20,
  [int]$WaitSeconds = 20
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0

$utf8 = [Text.UTF8Encoding]::new($false)
$invariant = [Globalization.CultureInfo]::InvariantCulture
$queueName = 'agentspace-requests.fifo'
$callSeconds = 90
$uuidForm = '\A[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z'
$timeForm = "yyyy-MM-dd'T'HH:mm:ss'Z'"
$signInReason = 'the AWS sign-in has expired; ask Terry to run aws login --remote'

# The keys this run has printed, so a mark that could not be written does not print a request again.
$script:printed = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
# The failed reads in a row, and the reason the last line about them gave ('' when no line is out).
$script:failedReads = 0
$script:saidReason = ''
$script:saidCannotWrite = $false
$script:saidCannotDelete = $false
$script:stdout = $null
$script:logDir = ''
$script:logPath = ''

# Stdout as a stream that throws once its reader is gone. .NET's own console stream drops such a write and
# says nothing, on Windows and on Linux, so a request nobody saw would be marked and deleted.
function Open-Output {
  $handle = [IntPtr]1
  if ($IsWindows) {
    $native = Add-Type -Namespace WatchRequests -Name Native -PassThru -MemberDefinition '[DllImport("kernel32.dll")] public static extern IntPtr GetStdHandle(int which);'
    $handle = $native::GetStdHandle(-11)
  }
  return [IO.FileStream]::new([Microsoft.Win32.SafeHandles.SafeFileHandle]::new($handle, $false), [IO.FileAccess]::Write, 1)
}

# The output is UTF-8 bytes written to the stream itself, flushed for each line. The console's code page
# is left as it is.
function Write-WatchLine([string]$Text) {
  if ($null -eq $script:stdout) { $script:stdout = Open-Output }
  $bytes = $utf8.GetBytes($Text + "`n")
  $script:stdout.Write($bytes, 0, $bytes.Length)
  $script:stdout.Flush()
}

# A sender's value made safe for one line: every control, format, separator, private-use, unassigned and
# lone surrogate character becomes a space, runs of spaces become one, the ends are trimmed, and it is
# cut at $Max characters, with ... marking the cut, never inside a surrogate pair. Empty reads ?. So does
# each < and >, so a text cannot look like a tag of the notification it reaches the keeper in.
function ConvertTo-OneLine([string]$Value, [int]$Max) {
  $line = [Text.StringBuilder]::new()
  $space = $false
  for ($i = 0; $i -lt $Value.Length -and $line.Length -le $Max; $i++) {
    $first = $Value[$i]
    $unit = [string]$first
    $point = [int]$first
    if ([char]::IsHighSurrogate($first) -and ($i + 1) -lt $Value.Length -and [char]::IsLowSurrogate($Value[$i + 1])) {
      $unit = $Value.Substring($i, 2)
      $point = [char]::ConvertToUtf32($first, $Value[$i + 1])
      $i++
    }
    $category = [string][Globalization.CharUnicodeInfo]::GetUnicodeCategory([int]$point)
    if ($category -in 'Control', 'Format', 'LineSeparator', 'ParagraphSeparator', 'SpaceSeparator', 'PrivateUse', 'OtherNotAssigned', 'Surrogate') {
      $space = $true
      continue
    }
    if ($space -and $line.Length -gt 0) { [void]$line.Append(' ') }
    $space = $false
    if ($unit -in '<', '>') { $unit = '?' }
    [void]$line.Append($unit)
  }
  if ($line.Length -eq 0) { return '?' }
  if ($line.Length -le $Max) { return $line.ToString() }
  $cut = $Max
  if ([char]::IsHighSurrogate($line[$cut - 1])) { $cut-- }
  return $line.ToString(0, $cut).TrimEnd(' ') + '...'
}

# The characters that part the line's own fields read ?, so a name cannot pass for a log line's
# number or for the rest of the line.
function ConvertTo-Name([string]$Value, [int]$Max = 40) {
  return (ConvertTo-OneLine $Value $Max) -replace '[(),:]', '?'
}

# One JSON object as a dictionary, names compared with case and times left as text, else $null.
function ConvertFrom-JsonObject([string]$Text) {
  try { $value = ConvertFrom-Json -InputObject $Text -AsHashtable -DateKind String -NoEnumerate }
  catch { return $null }
  if ($value -isnot [Collections.IDictionary]) { return $null }
  return $value
}

# One call of the AWS CLI: an argument list and no shell, UTF-8 out, stderr apart, nothing on stdin, and
# ended after $callSeconds, the process it started and that process's own children alone.
# Returns Ok and Out, or Ok = $false and one of this script's own reasons.
function Invoke-Aws([string[]]$Arguments) {
  $start = [Diagnostics.ProcessStartInfo]::new()
  $start.FileName = $Aws
  foreach ($a in @($Arguments) + @('--region', 'us-east-2', '--no-cli-pager', '--output', 'json')) { [void]$start.ArgumentList.Add($a) }
  $start.UseShellExecute = $false
  $start.RedirectStandardInput = $true
  $start.RedirectStandardOutput = $true
  $start.RedirectStandardError = $true
  $start.StandardOutputEncoding = $utf8
  $start.StandardErrorEncoding = $utf8
  # The AWS CLI would else write the code page's encoding to a pipe, and fail on a character outside it.
  $start.Environment['AWS_CLI_OUTPUT_ENCODING'] = 'UTF-8'
  try { $process = [Diagnostics.Process]::Start($start) }
  catch { return [pscustomobject]@{ Ok = $false; Out = ''; Reason = 'aws could not be started' } }
  try {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try { $process.StandardInput.Close() } catch { $null = $_ }
    $outText = $process.StandardOutput.ReadToEndAsync()
    $errText = $process.StandardError.ReadToEndAsync()
    $ended = $process.WaitForExit($callSeconds * 1000)
    if ($ended) {
      $left = [int][Math]::Max(0, $callSeconds * 1000 - $clock.ElapsedMilliseconds)
      $ended = [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($outText, $errText), $left)
    }
    if (-not $ended) {
      try { $process.Kill($true); [void]$process.WaitForExit(10000) } catch { $null = $_ }
      return [pscustomobject]@{ Ok = $false; Out = ''; Reason = 'the call did not end' }
    }
    if ($process.ExitCode -eq 0) { return [pscustomobject]@{ Ok = $true; Out = $outText.Result; Reason = '' } }
    $said = $errText.Result
    $reason = "aws exited $($process.ExitCode)"
    if ($said -match 'expired|aws login|Unable to locate credentials' -and $said -notmatch 'certificate|signature expired') { $reason = $signInReason }
    elseif ($said -match 'NonExistentQueue|QueueDoesNotExist') { $reason = 'the queue is not there; the agentspace-requests stack may not be made' }
    elseif ($said -match 'An error occurred \(') { $reason = 'AWS refused the call' }
    return [pscustomobject]@{ Ok = $false; Out = ''; Reason = $reason }
  } finally {
    $process.Dispose()
  }
}

# The messages of one receive-message answer. No output is no message. $null when it is not SQS's JSON.
function ConvertFrom-ReceiveAnswer([string]$Text) {
  if ([string]::IsNullOrWhiteSpace($Text)) { return , @() }
  $answer = ConvertFrom-JsonObject $Text
  if ($null -eq $answer) { return $null }
  if (-not $answer.Contains('Messages')) { return , @() }
  if ($answer['Messages'] -isnot [Collections.IList]) { return $null }
  $messages = @($answer['Messages'])
  foreach ($m in $messages) {
    if ($m -isnot [Collections.IDictionary]) { return $null }
    foreach ($name in 'MessageId', 'ReceiptHandle', 'Body') {
      if (-not $m.Contains($name) -or $m[$name] -isnot [string]) { return $null }
    }
  }
  return , $messages
}

# A message's group, or '' when the answer has none that is text.
function Get-MessageGroup([Collections.IDictionary]$Message) {
  if (-not $Message.Contains('Attributes') -or $Message['Attributes'] -isnot [Collections.IDictionary]) { return '' }
  $attributes = $Message['Attributes']
  if (-not $attributes.Contains('MessageGroupId') -or $attributes['MessageGroupId'] -isnot [string]) { return '' }
  return $attributes['MessageGroupId']
}

# A body in the request's known form (#0526's P5): the object, with SentUtc added, else $null. Its id is a
# UUID of any version.
function ConvertFrom-RequestBody([string]$Body) {
  $request = ConvertFrom-JsonObject $Body
  if ($null -eq $request) { return $null }
  if (-not $request.Contains('v') -or $request['v'] -isnot [long] -or $request['v'] -ne 1) { return $null }
  foreach ($name in 'id', 'project', 'host', 'agent', 'cwd', 'sent', 'text') {
    if (-not $request.Contains($name) -or $request[$name] -isnot [string]) { return $null }
  }
  if (-not $request.Contains('thread')) { return $null }
  if ($null -ne $request['thread'] -and ($request['thread'] -isnot [string] -or $request['thread'] -notmatch $uuidForm)) { return $null }
  if ($request['id'] -notmatch $uuidForm) { return $null }
  $sent = [datetime]::MinValue
  $styles = [Globalization.DateTimeStyles]'AssumeUniversal, AdjustToUniversal'
  if (-not [datetime]::TryParseExact([string]$request['sent'], $timeForm, $invariant, $styles, [ref]$sent)) { return $null }
  $request['SentUtc'] = $sent
  return $request
}

# A UTC time as h:mmam in the laptop's zone, read from the system now, with the date when it is not today.
function Format-SentTime([datetime]$Utc) {
  [TimeZoneInfo]::ClearCachedData()
  $zone = [TimeZoneInfo]::Local
  $local = [TimeZoneInfo]::ConvertTimeFromUtc($Utc, $zone)
  $today = [TimeZoneInfo]::ConvertTimeFromUtc([datetime]::UtcNow, $zone).Date
  $text = $local.ToString('h:mm', $invariant) + $(if ($local.Hour -lt 12) { 'am' } else { 'pm' })
  if ($local.Date -ne $today) { $text = $local.ToString('yyyy-MM-dd', $invariant) + ' ' + $text }
  return $text
}

# What the log holds for a key: whether its mark is there, and its record's line number (0 for none).
# A line that cannot be read is skipped. It throws when the log is there and cannot be read.
function Read-RequestLog([string]$Key) {
  $found = [pscustomobject]@{ Marked = $false; RecordLine = 0 }
  if (-not [IO.File]::Exists($script:logPath)) { return $found }
  $share = [IO.FileShare]'ReadWrite, Delete'
  $reader = [IO.StreamReader]::new([IO.FileStream]::new($script:logPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share), $utf8)
  try { $lines = $reader.ReadToEnd().Split("`n") } finally { $reader.Dispose() }
  for ($i = 0; $i -lt $lines.Length; $i++) {
    $entry = ConvertFrom-JsonObject $lines[$i]
    if ($null -eq $entry) { continue }
    if ($entry.Contains('printed') -and $entry['printed'] -is [string] -and $entry['printed'] -ceq $Key) { $found.Marked = $true }
    elseif ($found.RecordLine -eq 0 -and $entry.Contains('key') -and $entry['key'] -is [string] -and $entry['key'] -ceq $Key) { $found.RecordLine = $i + 1 }
  }
  return $found
}

# Appends one line to the log, flushed to the disk, and returns its line number. A log whose last line
# was cut short gets an LF first. It throws when the line cannot be written, or while another process has the
# log open for writing: two that wrote at one time would write over each other.
function Add-RequestLogLine([Collections.IDictionary]$Entry) {
  $json = ConvertTo-Json -InputObject $Entry -Compress
  [void][IO.Directory]::CreateDirectory($script:logDir)
  $stream = [IO.FileStream]::new($script:logPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::Read)
  try {
    $old = [byte[]]::new($stream.Length)
    $stream.ReadExactly($old, 0, $old.Length)
    $count = $utf8.GetString($old).Split("`n").Length - 1
    $lead = ''
    if ($old.Length -gt 0 -and $old[$old.Length - 1] -ne 10) { $lead = "`n"; $count++ }
    $data = $utf8.GetBytes($lead + $json + "`n")
    $stream.Write($data, 0, $data.Length)
    $stream.Flush($true)
  } finally {
    $stream.Dispose()
  }
  return $count + 1
}

function Write-CannotWrite {
  if (-not $script:saidCannotWrite) { Write-WatchLine 'REQUEST WATCH cannot write requests.log; a request waits in the queue' }
  $script:saidCannotWrite = $true
}

# One message: the record, the line, the mark, the delete, in that order. It stops, deleting nothing,
# when the log cannot be read or written, and returns $false: the message was left before its mark.
# Once the mark is written it returns $true, whether or not the delete worked.
function Complete-Message([Collections.IDictionary]$Message, [string]$QueueUrl) {
  $body = [string]$Message['Body']
  $request = ConvertFrom-RequestBody $body
  if ($null -ne $request) {
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($body))).ToLowerInvariant()
    $key = "$($request['id']):$hash"
    $form = 'request'
  } else {
    $key = "other:$($Message['MessageId'])"
    $form = 'other'
  }
  try { $logged = Read-RequestLog $key } catch { Write-CannotWrite; return $false }
  if (-not $logged.Marked) {
    $lineNumber = $logged.RecordLine
    if ($lineNumber -eq 0) {
      $record = [ordered]@{ v = 1; received = [datetime]::UtcNow.ToString($timeForm, $invariant); key = $key; form = $form; body = $body }
      try { $lineNumber = Add-RequestLogLine $record } catch { Write-CannotWrite; return $false }
      $script:saidCannotWrite = $false
    }
    if (-not $script:printed.Contains($key)) {
      if ($null -ne $request) {
        $time = Format-SentTime $request['SentUtc']
        $project = ConvertTo-Name $request['project']
        $agent = ConvertTo-Name $request['agent']
        # D259 H7 allows 32 for the project, 13 for windows-amd64, two dots and 30 for the hostname.
        $hostName = ConvertTo-Name $request['host'] 77
        $answer = if ($null -ne $request['thread']) { 'can be answered' } else { 'no thread' }
        $start = ConvertTo-OneLine $request['text'] 160
        Write-WatchLine "Request at $time from $project ($agent on $hostName), log line $lineNumber, ${answer}: $start"
      } else {
        Write-WatchLine "Request that is not in the known form, log line $lineNumber"
      }
      [void]$script:printed.Add($key)
    }
    try { [void](Add-RequestLogLine ([ordered]@{ v = 1; printed = $key })) } catch { Write-CannotWrite; return $false }
    $script:saidCannotWrite = $false
  }
  $deleted = Invoke-Aws @('sqs', 'delete-message', '--queue-url', $QueueUrl, "--receipt-handle=$($Message['ReceiptHandle'])")
  if ($deleted.Ok) { $script:saidCannotDelete = $false; return $true }
  if (-not $script:saidCannotDelete) { Write-WatchLine 'REQUEST WATCH cannot delete from the queue; a message comes back and is deleted then' }
  $script:saidCannotDelete = $true
  return $true
}

# The third failed read in a row is said, a sign-in failure at the first, and a changed reason once more.
function Add-FailedRead([string]$Reason) {
  $script:failedReads++
  $due = ($Reason -ceq $signInReason) -or ($script:saidReason -cne '') -or ($script:failedReads -ge 3)
  if ($due -and $Reason -cne $script:saidReason) {
    Write-WatchLine "REQUEST WATCH cannot read the queue: $Reason"
    $script:saidReason = $Reason
  }
}

function Add-GoodRead {
  if ($script:saidReason -cne '') { Write-WatchLine 'REQUEST WATCH reads the queue again' }
  $script:saidReason = ''
  $script:failedReads = 0
}

# Reads until the window ends. It looks at the clock only between calls, with no message in hand.
function Watch-Queue([datetime]$End) {
  $queueUrl = ''
  while ([datetime]::UtcNow -lt $End) {
    $reason = ''
    if ($queueUrl -ceq '') {
      $got = Invoke-Aws @('sqs', 'get-queue-url', '--queue-name', $queueName)
      if ($got.Ok) {
        $answer = ConvertFrom-JsonObject $got.Out
        if ($null -ne $answer -and $answer.Contains('QueueUrl') -and $answer['QueueUrl'] -is [string] -and $answer['QueueUrl'] -cne '') { $queueUrl = $answer['QueueUrl'] }
        else { $reason = 'the answer could not be read' }
      } else { $reason = $got.Reason }
    }
    if ($reason -ceq '') {
      if ([datetime]::UtcNow -ge $End) { break }
      $read = Invoke-Aws @('sqs', 'receive-message', '--queue-url', $queueUrl, '--max-number-of-messages', '10', '--wait-time-seconds', "$WaitSeconds", '--visibility-timeout', '60', '--message-system-attribute-names', 'MessageGroupId')
      if ($read.Ok) {
        $messages = ConvertFrom-ReceiveAnswer $read.Out
        if ($null -eq $messages) { $reason = 'the answer could not be read' }
        else {
          Add-GoodRead
          # The groups with a message left before its mark in this read: the rest of each waits with it.
          $held = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
          foreach ($m in $messages) {
            $group = Get-MessageGroup $m
            if ($held.Contains($group)) { continue }
            if (-not (Complete-Message $m $queueUrl)) { [void]$held.Add($group) }
          }
        }
      } else { $reason = $read.Reason }
    }
    if ($reason -cne '') {
      Add-FailedRead $reason
      $queueUrl = ''
      $pause = [Math]::Min($PauseSeconds * 1000, ($End - [datetime]::UtcNow).TotalMilliseconds)
      if ($pause -gt 0) { Start-Sleep -Milliseconds ([int]$pause) }
    }
  }
}

try {
  if ($Aws -ceq '') {
    $Aws = 'C:\Program Files\Amazon\AWSCLIV2\aws.exe'
    if (-not (Test-Path -LiteralPath $Aws -PathType Leaf)) {
      # Found on PATH alone: a bare name would also be looked for in the current folder.
      $onPath = @(Get-Command -Name 'aws' -CommandType Application -ErrorAction SilentlyContinue)
      if ($onPath.Count -gt 0) { $Aws = $onPath[0].Source }
    }
  }
  $stateDir = [string]$env:AGENTSPACE_STATE_DIR
  if ($stateDir -ceq '') {
    if ([string]$env:USERPROFILE -ceq '') { throw [InvalidOperationException]::new() }
    $stateDir = Join-Path $env:USERPROFILE '.agentspace'
  }
  $script:logDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($stateDir)
  $script:logPath = Join-Path $script:logDir 'requests.log'
  $end = [datetime]::UtcNow.AddMinutes($WindowMinutes)
  $minutes = $WindowMinutes.ToString($invariant)
  Write-WatchLine "Armed: waiting on the queue $queueName; this window ends after $minutes minutes"
  Watch-Queue $end
  Write-WatchLine "REQUEST WATCH window ended after $minutes minutes; re-arm it"
  exit 0
} catch {
  $thrown = $_.Exception
  while ($thrown -is [Management.Automation.MethodInvocationException] -and $null -ne $thrown.InnerException) { $thrown = $thrown.InnerException }
  # Stdout itself may be what failed.
  try { Write-WatchLine "REQUEST WATCH failed: $($thrown.GetType().Name)" } catch { $null = $_ }
  exit 1
}
