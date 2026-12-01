# v1.0-T04's one change to Terry's host registry and project list (docs/state.md, "The host registry"
# and "The project list"; D128). The box ends: swimcoach's host becomes an ordinary project host,
# agentspace-host-swimcoach, which its next lease makes. This script REMOVES the one record whose
# stack is agentbox from hosts.json, and ADDS swimcoach's entry, {"name":"swimcoach","approved":
# "2026-11-30"}, approving linux/arm64 alone, to projects.json, which the box never needed and a new
# host does (D54, D91). Terry runs it himself, after v1.0-T04's install and before the agentbox
# stack's delete (D128's order), since auto mode refuses agentspace's writes to his real state. It
# is modelled on D111's scripts\approve-v10-us-east-2.ps1. It prints counts, fixed words and yes/no
# answers only, never a project name but the fixed word swimcoach, an instance ID, a path or the
# user's name. Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts\retire-v10-box-record.ps1
#
# Exit codes: 0 done; 4 refused, with nothing written and no saved copy left; 5 a failed read-back,
# with both saved copies put back and kept.
#
# It refuses (exit 4, nothing written, no copy left) when, in this order:
#   1. hosts.json is missing or is not a file;
#   2. projects.json is missing or is not a file (it is never created: Terry's exists, D113);
#   3. hosts.json.before-box exists (a second run);
#   4. projects.json.before-box exists;
#   5. hosts.lock cannot be opened, or another process holds it for 30 seconds; both files are read
#      and written under it, and checks 1 to 4 are made again once it is held;
#   6. hosts\swimcoach\provision.lock is held: it is tried once, with no sharing, and held until the
#      end, so no provisioning run or deploy of swimcoach's host starts meanwhile; a missing one is
#      not held, and is not made;
#   7. hosts.json is not valid: not UTF-8, not JSON, a version other than 0, an unknown or doubled
#      member, a null, a member not of its form, a time that names no real instant, two records of
#      one project and platform, a stack its record's project and platform do not give, or a record
#      whose stack is agentbox that is not swimcoach's linux/arm64 record (state.md, rule 3);
#   8. hosts.json holds no record whose stack is agentbox;
#   9. projects.json is not valid: version 0, the schema's form, no repeated name, no repeated
#      platform in one entry, no empty platforms, and every date a real day;
#  10. projects.json has a swimcoach entry that does not approve linux/arm64.
# A swimcoach entry that approves linux/arm64 is not a refusal: projects.json is then left byte for
# byte and no copy of it is made.
#
# What it writes, and nothing else:
#   - hosts.json.before-box, a copy of hosts.json, made with create-new and checked byte for byte;
#     and, only when it adds the entry, projects.json.before-box, the same way.
#   - projects.json first, then hosts.json, each through <name>.<hex>.tmp in the same folder,
#     written through to the disk, then renamed over the file.
#   Each file keeps its bytes: the change is spliced into the text, never a rewrite, so a byte order
#   mark, CRLF line ends, indentation and the trailing line feed are kept. hosts.json loses the
#   record's own text: a record that is not last, from its { up to the next record's {; the last
#   of several, from after the record before it's } through its own }; the only one, its { through
#   its }. projects.json gains ,{"name":"swimcoach","approved":"2026-11-30"} right after its last
#   entry's }, or the entry without the comma right after [ when the list is empty.
# Then it reads both back: each file's bytes MUST equal the planned splice and validate again;
# hosts.json holds one record fewer, no agentbox record, and the other records' compact texts in
# their old order; projects.json holds one entry more, its last exactly the two members above, and
# the others unchanged in order. A check that fails puts both saved copies back and exits 5. The
# saved copies are then kept as the evidence, so a rerun is refused by checks 3 and 4 until a person
# has looked and removed them (ruling R5 of v1.0-T04). The exit-5 line MUST say so in fixed words:
# which copies the files were put back to, that they are kept, and that a rerun is refused until they
# are removed; when the put-back failed, it MUST NOT say the files were put back.
# It touches no other file, folder or alias: not ~/.ssh, not known_hosts, not the SSH config. It
# makes no AWS call and starts no program.
#
# The line `$plantReadBack = $false #READBACK-PLANT` exists for the script's test alone: a copy of this
# script with that line's $false written $true fails its own read-back, which is how the test shows
# the copies are put back. This script never sets it.
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:USERPROFILE '.agentspace'
$hostsFile = Join-Path $dir 'hosts.json'
$projectsFile = Join-Path $dir 'projects.json'
$hostsCopy = Join-Path $dir 'hosts.json.before-box'
$projectsCopy = Join-Path $dir 'projects.json.before-box'
$lockFile = Join-Path $dir 'hosts.lock'
$provisionLock = Join-Path (Join-Path (Join-Path $dir 'hosts') 'swimcoach') 'provision.lock'
$boxStack = 'agentbox'
$boxProject = 'swimcoach'
$entryText = '{"name":"swimcoach","approved":"2026-11-30"}'
$script:exitCode = 4

$rxProject = '^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$(?!\n)'
$rxPlatform = '^[a-z0-9]+/[a-z0-9]+$(?!\n)'
$rxListPlatform = '^[a-z0-9]+/[a-z0-9]+(/[a-z0-9]+)?$(?!\n)'
$rxStack = '^(agentbox|agentspace-host-[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?|agentspace-[a-z0-9]+-[a-z0-9]+-host-[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?)$(?!\n)'
$rxInstance = '^i-([0-9a-f]{8}|[0-9a-f]{17})$(?!\n)'
$rxType = '^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*$(?!\n)'
$rxTime = '^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]Z$(?!\n)'
$rxDate = '^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$(?!\n)'
$utf8Strict = [Text.UTF8Encoding]::new($false, $true)
$utf8 = [Text.UTF8Encoding]::new($false)
$bomBytes = [byte[]](0xEF, 0xBB, 0xBF)

function Read-FileBytes([string]$Path) {
  $s = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
  try { $m = [IO.MemoryStream]::new(); $s.CopyTo($m); return , $m.ToArray() }
  finally { $s.Dispose() }
}

# Writes a new file, written through to the disk and flushed. It never replaces a file.
function Write-NewFile([string]$Path, [byte[]]$Bytes) {
  $s = [IO.FileStream]::new($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None, 4096, [IO.FileOptions]::WriteThrough)
  try { $s.Write($Bytes, 0, $Bytes.Length); $s.Flush($true) }
  finally { $s.Dispose() }
}

# One rename over the file, tried again every 20 milliseconds for up to 10 seconds (state.md, "Replacing a file").
function Move-OverFile([string]$From, [string]$To) {
  $deadline = [DateTime]::UtcNow.AddSeconds(10)
  while ($true) {
    try { [IO.File]::Move($From, $To, $true); return }
    catch [IO.IOException], [UnauthorizedAccessException] {
      if ([DateTime]::UtcNow -ge $deadline) { throw }
      Start-Sleep -Milliseconds 20
    }
  }
}

# The lock: open with no sharing, for reading and writing, creating it if missing. Only a failure because
# the file is held is tried again, every 50 milliseconds for up to 30 seconds; it returns $null then.
# Any other failure to open it throws at once.
function Get-HostsLock([string]$Path) {
  $deadline = [DateTime]::UtcNow.AddSeconds(30)
  while ($true) {
    try { return [IO.File]::Open($Path, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
    catch [IO.IOException] {
      $code = $_.Exception.HResult -band 0xFFFF
      if ($code -ne 32 -and $code -ne 33) { throw }
      if ([DateTime]::UtcNow -ge $deadline) { return $null }
      Start-Sleep -Milliseconds 50
    }
  }
}

function Test-SameBytes([byte[]]$A, [byte[]]$B) {
  if ($null -eq $A -or $null -eq $B) { return $false }
  [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B)
}

function ConvertTo-CompactText($Element) {
  $ms = [IO.MemoryStream]::new()
  $options = [Text.Json.JsonWriterOptions]@{ Encoder = [Text.Encodings.Web.JavaScriptEncoder]::UnsafeRelaxedJsonEscaping }
  $w = [Text.Json.Utf8JsonWriter]::new($ms, $options)
  $Element.WriteTo($w)
  $w.Flush()
  $w.Dispose()
  $utf8.GetString($ms.ToArray())
}

function Get-Members($Element) {
  $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
  $members = @{}
  foreach ($p in $Element.EnumerateObject()) {
    if (-not $names.Add($p.Name)) { return $null }
    $members[$p.Name] = $p.Value
  }
  $members
}

function Test-RealDay([string]$Text) {
  $t = [datetime]::MinValue
  ($Text -cmatch $rxDate) -and [datetime]::TryParseExact($Text, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$t)
}

# The text without a leading byte order mark, and whether it had one; $null when the bytes are not UTF-8.
function Get-Text([byte[]]$Bytes) {
  try { $text = $utf8Strict.GetString($Bytes) } catch { return $null }
  $hadBom = $text.Length -gt 0 -and $text[0] -eq [char]0xFEFF
  if ($hadBom) { $text = $text.Substring(1) }
  [pscustomobject]@{ Text = $text; Bom = $hadBom }
}

# The top-level document's members, checked: an object naming each of $Wanted once and nothing else,
# version 0, and the list an array. Returns the list element, or the reason as fixed text.
function Get-TopList($Doc, [string]$ListName) {
  $top = $Doc.RootElement
  if ($top.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return 'it is not an object' }
  $members = Get-Members $top
  if ($null -eq $members) { return 'an object names a member twice' }
  foreach ($k in $members.Keys) { if (@('version', $ListName) -cnotcontains $k) { return 'it has a member the schema does not allow' } }
  if (-not ($members.ContainsKey('version') -and $members.ContainsKey($ListName))) { return 'it lacks a required member' }
  if ($members['version'].ValueKind -ne [Text.Json.JsonValueKind]::Number -or $members['version'].GetRawText() -cnotmatch '^0(\.0+)?$') { return 'its version is not 0' }
  if ($members[$ListName].ValueKind -ne [Text.Json.JsonValueKind]::Array) { return 'its list is not an array' }
  , $members[$ListName]
}

# Returns the reason a host record is not valid, as fixed text, or '' when it is.
function Test-Record($Members, $Info) {
  $allowed = @('project', 'platform', 'stack', 'state', 'instance_id', 'instance_type', 'last_attempt_at', 'last_success_at')
  foreach ($k in $Members.Keys) { if ($allowed -cnotcontains $k) { return 'a record has a member the schema does not allow' } }
  foreach ($k in @('project', 'stack', 'state')) { if (-not $Members.ContainsKey($k)) { return 'a record lacks a required member' } }
  $strings = @{}
  foreach ($k in $Members.Keys) {
    if ($Members[$k].ValueKind -ne [Text.Json.JsonValueKind]::String) { return 'a record has a member that is not a string' }
    $strings[$k] = $Members[$k].GetString()
  }
  if ($strings['project'] -cnotmatch $rxProject) { return 'a record has a project of the wrong form' }
  if ($strings.ContainsKey('platform') -and ($strings['platform'] -cnotmatch $rxPlatform -or $strings['platform'] -cmatch '^[a-z0-9]+/aarch64$')) { return 'a record has a platform of the wrong form' }
  if ($strings['stack'] -cnotmatch $rxStack) { return 'a record has a stack of the wrong form' }
  if (@('creating', 'ready', 'failed') -cnotcontains $strings['state']) { return 'a record has a state of the wrong form' }
  if ($strings.ContainsKey('instance_id') -and $strings['instance_id'] -cnotmatch $rxInstance) { return 'a record has an instance ID of the wrong form' }
  if ($strings.ContainsKey('instance_type') -and ($strings['instance_type'] -cnotmatch $rxType -or $strings['instance_type'].Length -gt 64)) { return 'a record has an instance type of the wrong form' }
  foreach ($k in @('last_attempt_at', 'last_success_at')) {
    if ($strings.ContainsKey($k)) {
      $t = [datetime]::MinValue
      if ($strings[$k] -cnotmatch $rxTime -or -not [datetime]::TryParseExact($strings[$k], "yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$t)) { return 'a record has a time that is not valid' }
    }
  }
  $platform = if ($strings.ContainsKey('platform')) { $strings['platform'] } else { 'linux/arm64' }
  $project = $strings['project']
  $stack = $strings['stack']
  if ($platform -ceq 'linux/arm64') {
    if ($stack -cne $boxStack -and $stack -cne "agentspace-host-$project") { return 'a record has a stack that its project and platform do not give' }
  }
  elseif ($stack -cne ('agentspace-' + $platform.Replace('/', '-') + '-host-' + $project)) { return 'a record has a stack that its project and platform do not give' }
  # Rule 3 (D128): a record whose stack is agentbox is valid only as swimcoach's linux/arm64 record.
  if ($stack -ceq $boxStack -and ($project -cne $boxProject -or $platform -cne 'linux/arm64')) { return 'a record with the stack agentbox is not the box''s' }
  $Info.Project = $project
  $Info.Platform = $platform
  $Info.Stack = $stack
  ''
}

# Parses hosts.json's bytes. Returns Ok, Why (fixed text), the text and the records, each with its compact text.
function Get-Registry([byte[]]$Bytes) {
  $fail = { param($why) [pscustomobject]@{ Ok = $false; Why = $why; Records = @(); Text = $null } }
  $t = Get-Text $Bytes
  if ($null -eq $t) { return (& $fail 'its bytes are not valid UTF-8') }
  try { $doc = [Text.Json.JsonDocument]::Parse($t.Text) } catch { return (& $fail 'it is not JSON') }
  try {
    $list = Get-TopList $doc 'hosts'
    if ($list -is [string]) { return (& $fail $list) }
    $records = [Collections.Generic.List[object]]::new()
    $keys = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($el in $list.EnumerateArray()) {
      if ($el.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return (& $fail 'a record is not an object') }
      $rm = Get-Members $el
      if ($null -eq $rm) { return (& $fail 'an object names a member twice') }
      $info = [pscustomobject]@{ Project = ''; Platform = ''; Stack = ''; Text = '' }
      $why = Test-Record $rm $info
      if ($why -ne '') { return (& $fail $why) }
      if (-not $keys.Add($info.Project + '|' + $info.Platform)) { return (& $fail 'two records share a project and a platform') }
      $info.Text = ConvertTo-CompactText $el
      $records.Add($info)
    }
    [pscustomobject]@{ Ok = $true; Why = ''; Records = $records.ToArray(); Text = $t }
  }
  finally { $doc.Dispose() }
}

# Parses projects.json's bytes. Returns Ok, Why (fixed text), the text and the entries, each with its name,
# whether it approves linux/arm64, its member count and its compact text.
function Get-ProjectList([byte[]]$Bytes) {
  $fail = { param($why) [pscustomobject]@{ Ok = $false; Why = $why; Entries = @(); Text = $null } }
  $t = Get-Text $Bytes
  if ($null -eq $t) { return (& $fail 'its bytes are not valid UTF-8') }
  try { $doc = [Text.Json.JsonDocument]::Parse($t.Text) } catch { return (& $fail 'it is not JSON') }
  try {
    $list = Get-TopList $doc 'projects'
    if ($list -is [string]) { return (& $fail $list) }
    $entries = [Collections.Generic.List[object]]::new()
    $names = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($el in $list.EnumerateArray()) {
      if ($el.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return (& $fail 'an entry is not an object') }
      $m = Get-Members $el
      if ($null -eq $m) { return (& $fail 'an object names a member twice') }
      foreach ($k in $m.Keys) { if (@('name', 'approved', 'platforms') -cnotcontains $k) { return (& $fail 'an entry has a member the schema does not allow') } }
      if (-not ($m.ContainsKey('name') -and $m.ContainsKey('approved'))) { return (& $fail 'an entry lacks a required member') }
      if ($m['name'].ValueKind -ne [Text.Json.JsonValueKind]::String -or $m['approved'].ValueKind -ne [Text.Json.JsonValueKind]::String) { return (& $fail 'an entry has a member of the wrong form') }
      $name = $m['name'].GetString()
      if ($name -cnotmatch $rxProject) { return (& $fail 'an entry has a name of the wrong form') }
      if (-not (Test-RealDay $m['approved'].GetString())) { return (& $fail 'an entry has a date that is not a real day') }
      if (-not $names.Add($name)) { return (& $fail 'two entries share a name') }
      $arm = $true
      if ($m.ContainsKey('platforms')) {
        $ps = $m['platforms']
        if ($ps.ValueKind -ne [Text.Json.JsonValueKind]::Array -or $ps.GetArrayLength() -lt 1) { return (& $fail 'an entry has platforms that are empty or not a list') }
        $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        $arm = $false
        foreach ($a in $ps.EnumerateArray()) {
          if ($a.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return (& $fail 'an approval is not an object') }
          $am = Get-Members $a
          if ($null -eq $am) { return (& $fail 'an object names a member twice') }
          foreach ($k in $am.Keys) { if (@('platform', 'approved') -cnotcontains $k) { return (& $fail 'an approval has a member the schema does not allow') } }
          if (-not ($am.ContainsKey('platform') -and $am.ContainsKey('approved'))) { return (& $fail 'an approval lacks a required member') }
          if ($am['platform'].ValueKind -ne [Text.Json.JsonValueKind]::String -or $am['approved'].ValueKind -ne [Text.Json.JsonValueKind]::String) { return (& $fail 'an approval has a member of the wrong form') }
          $p = $am['platform'].GetString()
          if ($p -cnotmatch $rxListPlatform -or $p -cmatch '^[a-z0-9]+/(aarch64(/[a-z0-9]+)?|arm64/v8)$') { return (& $fail 'an approval has a platform of the wrong form') }
          if (-not (Test-RealDay $am['approved'].GetString())) { return (& $fail 'an approval has a date that is not a real day') }
          if (-not $seen.Add($p)) { return (& $fail 'an entry names one platform twice') }
          if ($p -ceq 'linux/arm64') { $arm = $true }
        }
      }
      $entries.Add([pscustomobject]@{ Name = $name; Arm = $arm; MemberCount = $m.Count; Text = (ConvertTo-CompactText $el) })
    }
    [pscustomobject]@{ Ok = $true; Why = ''; Entries = $entries.ToArray(); Text = $t }
  }
  finally { $doc.Dispose() }
}

# The positions, in $Text, of the top-level member $Member's array: its [ and ], and each object item's
# { and }. A small scanner over text that is already valid JSON: it skips strings and their escapes, and
# reads each key of the top-level object through JsonDocument, so an escaped key compares as its value.
function Get-ArraySpans([string]$Text, [string]$Member) {
  $stack = [Collections.Generic.List[char]]::new()
  $items = [Collections.Generic.List[object]]::new()
  $open = -1
  $close = -1
  $prev = [char]0
  $lastKey = $null
  $itemStart = -1
  $i = 0
  $n = $Text.Length
  while ($i -lt $n) {
    $c = $Text[$i]
    if ($c -eq '"') {
      $j = $i + 1
      while ($Text[$j] -ne '"') { if ($Text[$j] -eq '\') { $j += 2 } else { $j++ } }
      if ($stack.Count -eq 1 -and $stack[0] -eq '{' -and ($prev -eq '{' -or $prev -eq ',')) {
        $raw = $Text.Substring($i, $j - $i + 1)
        $d = [Text.Json.JsonDocument]::Parse($raw)
        try { $lastKey = $d.RootElement.GetString() } finally { $d.Dispose() }
      }
      $prev = '"'
      $i = $j + 1
      continue
    }
    if ($c -eq '{' -or $c -eq '[') {
      if ($c -eq '[' -and $stack.Count -eq 1 -and $lastKey -ceq $Member -and $open -lt 0) { $open = $i }
      if ($c -eq '{' -and $stack.Count -eq 2 -and $open -ge 0 -and $close -lt 0) { $itemStart = $i }
      $stack.Add($c)
      $prev = $c
    }
    elseif ($c -eq '}' -or $c -eq ']') {
      $stack.RemoveAt($stack.Count - 1)
      if ($c -eq '}' -and $stack.Count -eq 2 -and $open -ge 0 -and $close -lt 0 -and $itemStart -ge 0) {
        $items.Add([pscustomobject]@{ Start = $itemStart; End = $i })
        $itemStart = -1
      }
      if ($c -eq ']' -and $stack.Count -eq 1 -and $open -ge 0 -and $close -lt 0) { $close = $i }
      $prev = $c
    }
    elseif (-not [char]::IsWhiteSpace($c)) { $prev = $c }
    $i++
  }
  [pscustomobject]@{ Open = $open; Close = $close; Items = $items.ToArray() }
}

# The file's bytes from its text and whether it had a byte order mark.
function ConvertTo-FileBytes([string]$Text, [bool]$Bom) {
  $body = $utf8.GetBytes($Text)
  if ($Bom) {
    $all = [byte[]]::new($bomBytes.Length + $body.Length)
    [Array]::Copy($bomBytes, 0, $all, 0, $bomBytes.Length)
    [Array]::Copy($body, 0, $all, $bomBytes.Length, $body.Length)
    return , $all
  }
  , $body
}

function Get-YesNo([bool]$Value) { if ($Value) { 'yes' } else { 'no' } }

# The fixed words of a failed read-back after its put-back (ruling R5 of v1.0-T04): which saved copies
# the files were put back to, that the copies are kept as the evidence, and that a rerun is refused
# (checks 3 and 4) until they are removed. They MUST NOT say the files were put back when the put-back
# failed. projects.json.before-box exists only when the run added the entry.
function Get-PutBackWords([bool]$Adding, [bool]$Back) {
  if ($Adding -and $Back) { return 'Both files were put back to the saved copies, hosts.json.before-box and projects.json.before-box. Those two copies are kept, and a rerun is refused until both are removed.' }
  if ($Adding) { return 'The files were not both put back. The saved copies, hosts.json.before-box and projects.json.before-box, hold both files as they were before the run, and are kept. A rerun is refused until both are removed.' }
  if ($Back) { return 'Both files were put back: hosts.json to the saved copy, hosts.json.before-box, and projects.json, which the run did not change, to its own bytes. That copy is kept, and a rerun is refused until it is removed.' }
  'The files were not both put back. The saved copy, hosts.json.before-box, holds hosts.json as it was before the run, and is kept; the run did not change projects.json, so it has no saved copy. A rerun is refused until that copy is removed.'
}

# Puts saved bytes back over a file, through a temporary file, and says whether it is back.
function Restore-File([string]$Path, [byte[]]$Original) {
  $restoreTemp = Join-Path $dir ((Split-Path -Leaf $Path) + '.' + [guid]::NewGuid().ToString('N') + '.tmp')
  try {
    Write-NewFile $restoreTemp $Original
    Move-OverFile $restoreTemp $Path
    return (Test-SameBytes (Read-FileBytes $Path) $Original)
  }
  catch { return $false }
  finally { if (Test-Path -LiteralPath $restoreTemp) { Remove-Item -LiteralPath $restoreTemp -Force -ErrorAction SilentlyContinue } }
}

# Writes a file through <name>.<hex>.tmp in the same folder, then renames it over the file.
# The run counts as begun to write only from the first rename: a failure before it, writing the
# temporary file included, is a refusal (exit 4) with nothing written.
function Write-OverFile([string]$Path, [byte[]]$Bytes) {
  $temp = Join-Path $dir ((Split-Path -Leaf $Path) + '.' + [guid]::NewGuid().ToString('N') + '.tmp')
  $script:temps.Add($temp)
  Write-NewFile $temp $Bytes
  $script:moved = $true
  Move-OverFile $temp $Path
}

function Write-Refusal([string]$Why) {
  Write-Output "Refused: $Why. Nothing written."
  $script:exitCode = 4
}

# Checks 1 to 4, made before the lock and again once it is held. Returns the reason, or ''.
function Test-Files {
  if (-not (Test-Path -LiteralPath $hostsFile -PathType Leaf)) { return 'hosts.json is missing or is not a file' }
  if (-not (Test-Path -LiteralPath $projectsFile -PathType Leaf)) { return 'projects.json is missing or is not a file' }
  if (Test-Path -LiteralPath $hostsCopy) { return 'hosts.json.before-box already exists' }
  if (Test-Path -LiteralPath $projectsCopy) { return 'projects.json.before-box already exists' }
  ''
}

function Invoke-Retirement {
  $lock = $null
  $provision = $null
  $script:temps = [Collections.Generic.List[string]]::new()
  $madeCopies = [Collections.Generic.List[string]]::new()
  $script:moved = $false
  $hostsOriginal = $null
  $projectsOriginal = $null
  $adding = $false
  try {
    $why = Test-Files
    if ($why -ne '') { Write-Refusal $why; return }

    try { $lock = Get-HostsLock $lockFile }
    catch { Write-Refusal 'hosts.lock could not be opened'; return }
    if ($null -eq $lock) { Write-Refusal 'hosts.lock is held by another process, and 30 seconds passed'; return }

    # Again, under the lock, since another process may have changed one between the checks and the lock.
    $why = Test-Files
    if ($why -ne '') { Write-Refusal $why; return }

    # Check 6: swimcoach's provision.lock, tried once, with no sharing; a missing one is not held, and is not made.
    if (Test-Path -LiteralPath $provisionLock) {
      try { $provision = [IO.File]::Open($provisionLock, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
      catch { Write-Refusal 'swimcoach''s provision.lock is held by another process, or could not be opened'; return }
    }

    try { $hostsOriginal = Read-FileBytes $hostsFile; $projectsOriginal = Read-FileBytes $projectsFile }
    catch { Write-Refusal 'hosts.json or projects.json could not be read'; return }

    $reg = Get-Registry $hostsOriginal
    if (-not $reg.Ok) { Write-Refusal "hosts.json is not a valid registry: $($reg.Why)"; return }
    $records = @($reg.Records)
    $boxIndex = -1
    for ($i = 0; $i -lt $records.Count; $i++) { if ($records[$i].Stack -ceq $boxStack) { $boxIndex = $i } }
    if ($boxIndex -lt 0) { Write-Refusal 'hosts.json holds no record whose stack is agentbox'; return }

    $list = Get-ProjectList $projectsOriginal
    if (-not $list.Ok) { Write-Refusal "projects.json is not a valid project list: $($list.Why)"; return }
    $entries = @($list.Entries)
    $present = @($entries | Where-Object { $_.Name -ceq $boxProject })
    if ($present.Count -eq 1 -and -not $present[0].Arm) { Write-Refusal 'projects.json has a swimcoach entry that does not approve linux/arm64'; return }
    $adding = $present.Count -eq 0

    # The planned hosts.json: the record's own text spliced out, every other byte kept.
    $hostsText = $reg.Text.Text
    $hs = Get-ArraySpans $hostsText 'hosts'
    if ($hs.Open -lt 0 -or $hs.Items.Count -ne $records.Count) { Write-Refusal 'hosts.json could not be read as its records'; return }
    $item = $hs.Items[$boxIndex]
    if ($records.Count -eq 1) { $from = $item.Start; $to = $item.End + 1 }
    elseif ($boxIndex -lt $records.Count - 1) { $from = $item.Start; $to = $hs.Items[$boxIndex + 1].Start }
    else { $from = $hs.Items[$boxIndex - 1].End + 1; $to = $item.End + 1 }
    $plannedHostsText = $hostsText.Substring(0, $from) + $hostsText.Substring($to)
    $plannedHosts = ConvertTo-FileBytes $plannedHostsText $reg.Text.Bom
    $keptTexts = @(for ($i = 0; $i -lt $records.Count; $i++) { if ($i -ne $boxIndex) { $records[$i].Text } })

    # The planned projects.json: the entry spliced in after the last entry's }, or right after [ when empty.
    $plannedProjects = $projectsOriginal
    if ($adding) {
      $projectsText = $list.Text.Text
      $ps = Get-ArraySpans $projectsText 'projects'
      if ($ps.Open -lt 0 -or $ps.Items.Count -ne $entries.Count) { Write-Refusal 'projects.json could not be read as its entries'; return }
      if ($entries.Count -eq 0) { $at = $ps.Open + 1; $insert = $entryText }
      else { $at = $ps.Items[$entries.Count - 1].End + 1; $insert = ',' + $entryText }
      $plannedProjects = ConvertTo-FileBytes ($projectsText.Substring(0, $at) + $insert + $projectsText.Substring($at)) $list.Text.Bom
    }

    # The saved copies, each checked byte for byte.
    Write-NewFile $hostsCopy $hostsOriginal
    $madeCopies.Add($hostsCopy)
    if (-not (Test-SameBytes (Read-FileBytes $hostsCopy) $hostsOriginal)) { Write-Refusal 'the saved copy of hosts.json does not match it'; return }
    if ($adding) {
      Write-NewFile $projectsCopy $projectsOriginal
      $madeCopies.Add($projectsCopy)
      if (-not (Test-SameBytes (Read-FileBytes $projectsCopy) $projectsOriginal)) { Write-Refusal 'the saved copy of projects.json does not match it'; return }
    }

    # The writes: projects.json first, then hosts.json.
    if ($adding) { Write-OverFile $projectsFile $plannedProjects }
    Write-OverFile $hostsFile $plannedHosts

    # The read-back.
    $hostsDisk = Read-FileBytes $hostsFile
    $projectsDisk = Read-FileBytes $projectsFile
    $plantReadBack = $false #READBACK-PLANT
    if ($plantReadBack) { $hostsDisk = [byte[]]@(@($hostsDisk) + @([byte]0x20)) }
    $after = Get-Registry $hostsDisk
    $afterRecords = @($after.Records)
    $hostsBytesOk = Test-SameBytes $hostsDisk $plannedHosts
    $hostsValid = $after.Ok
    $oneFewer = $hostsValid -and $afterRecords.Count -eq $records.Count - 1
    $noBox = $hostsValid -and @($afterRecords | Where-Object { $_.Stack -ceq $boxStack }).Count -eq 0
    $othersSame = $hostsValid -and ((@($afterRecords | ForEach-Object { $_.Text }) -join "`n") -ceq ($keptTexts -join "`n"))
    $afterList = Get-ProjectList $projectsDisk
    $afterEntries = @($afterList.Entries)
    $projectsBytesOk = Test-SameBytes $projectsDisk $plannedProjects
    $projectsValid = $afterList.Ok
    if ($adding) {
      $entryOk = $projectsValid -and $afterEntries.Count -eq $entries.Count + 1 -and $afterEntries[-1].Text -ceq $entryText -and $afterEntries[-1].MemberCount -eq 2
      $entriesSame = $projectsValid -and ((@($afterEntries | Select-Object -First $entries.Count | ForEach-Object { $_.Text }) -join "`n") -ceq (@($entries | ForEach-Object { $_.Text }) -join "`n"))
    }
    else {
      $entryOk = $projectsValid -and $afterEntries.Count -eq $entries.Count
      $entriesSame = Test-SameBytes $projectsDisk $projectsOriginal
    }
    if (-not ($hostsBytesOk -and $hostsValid -and $oneFewer -and $noBox -and $othersSame -and $projectsBytesOk -and $projectsValid -and $entryOk -and $entriesSame)) {
      $backHosts = Restore-File $hostsFile $hostsOriginal
      $backProjects = Restore-File $projectsFile $projectsOriginal
      Write-Output "Check failed (hosts.json as planned: $(Get-YesNo ($hostsBytesOk -and $hostsValid)), one record fewer: $(Get-YesNo $oneFewer), no agentbox record: $(Get-YesNo $noBox), other records unchanged and in order: $(Get-YesNo $othersSame), projects.json as planned: $(Get-YesNo ($projectsBytesOk -and $projectsValid)), swimcoach's entry as meant: $(Get-YesNo $entryOk), other entries unchanged and in order: $(Get-YesNo $entriesSame)). The saved copies were put back: $(Get-YesNo ($backHosts -and $backProjects)). $(Get-PutBackWords $adding ($backHosts -and $backProjects))"
      $script:exitCode = 5
      return
    }
    $hostPart = "Done. Host records before: $($records.Count). Host records after: $($afterRecords.Count). The agentbox record was removed: yes."
    if ($adding) {
      Write-Output "$hostPart Project entries before: $($entries.Count). Project entries after: $($afterEntries.Count). swimcoach approved for linux/arm64 on 2026-11-30: yes. Saved copies: hosts.json.before-box, projects.json.before-box."
    }
    else {
      Write-Output "$hostPart Project entries: $($entries.Count), unchanged; a swimcoach entry was already there. Saved copy: hosts.json.before-box."
    }
    $script:exitCode = 0
  }
  catch {
    if ($script:moved) {
      $backHosts = if ($null -ne $hostsOriginal) { Restore-File $hostsFile $hostsOriginal } else { $false }
      $backProjects = if ($null -ne $projectsOriginal) { Restore-File $projectsFile $projectsOriginal } else { $false }
      Write-Output "Check failed (the run stopped on an error of type $($_.Exception.GetType().Name) after it began to write). The saved copies were put back: $(Get-YesNo ($backHosts -and $backProjects)). $(Get-PutBackWords $adding ($backHosts -and $backProjects))"
      $script:exitCode = 5
    }
    else {
      Write-Refusal "an error of type $($_.Exception.GetType().Name) stopped the run before anything was written"
    }
  }
  finally {
    # A run that wrote nothing leaves no saved copy of its own making.
    if (-not $script:moved) {
      foreach ($c in $madeCopies) { if (Test-Path -LiteralPath $c) { Remove-Item -LiteralPath $c -Force -ErrorAction SilentlyContinue } }
    }
    foreach ($t in $script:temps) { if (Test-Path -LiteralPath $t) { Remove-Item -LiteralPath $t -Force -ErrorAction SilentlyContinue } }
    if ($null -ne $provision) { $provision.Dispose() }
    if ($null -ne $lock) { $lock.Dispose() }
  }
}

Invoke-Retirement
exit $script:exitCode
