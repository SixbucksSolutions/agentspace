# v1.0-T00's one write to Terry's host registry (docs/state.md, "The host registry"; D107, D111): the
# old box, stack `agentbox`, was deleted by hand when the hosts moved to us-east-2, and its record
# still names the instance that is gone. This script RESETS the box's record to the seed document's
# record, `{"project":"swimcoach","stack":"agentbox","state":"ready"}` (state.md, "The seed"), in its
# place in the file, so it drops instance_id, instance_type and every other member the record had
# (architect's P11, 2026-11-28, for v1.0-T00; D111). It does not remove the record: a valid registry
# holds exactly one record whose stack is agentbox (rule 3), and `retire` refuses the box by design
# (D104). Terry runs this himself, since auto mode refuses agentspace's writes to his real state. It
# prints counts and yes/no answers only, never a project name, a stack name other than the fixed word
# agentbox, an instance ID, a path or the user's name. Process tool, not product (D28).
#
# Run: pwsh -NoProfile -File scripts\approve-v10-us-east-2.ps1
#
# Exit codes: 0 done, or the box's record already is the seed's and nothing was written; 4 refused
# with nothing written; 5 a failed read-back, with the saved copy put back.
#
# What it does, and nothing else:
#   1. Refuses (exit 4, nothing written) when hosts.json is missing or hosts.json.before-v1.0 exists.
#   2. Takes hosts.lock as state.md's "The host registry lock" says: opened with no sharing, for
#      reading and writing, waiting up to 30 seconds. It holds the lock until after step 7. A lock it
#      cannot take is a refusal (exit 4, nothing written).
#   3. Reads hosts.json and refuses (exit 4, nothing written) unless it is valid by state.md's schema
#      and its three rules: version 0, records of the schema's shape, no two records of one project
#      and platform, each stack the name its record's project and platform give, and exactly one
#      record whose stack is agentbox, whose project is swimcoach and whose platform is linux/arm64.
#      No such record, or two or more, is a refusal.
#   4. When the box's record already equals the seed's (project, stack and state, and no other
#      member), it says so and exits 0, writing nothing and making no saved copy.
#   5. Otherwise copies hosts.json to hosts.json.before-v1.0 beside it, once.
#   6. Writes the registry with the box's record replaced by the seed's, every other record kept as it
#      is and in its place: compact JSON plus one LF, UTF-8 without a BOM, to hosts.json.<hex>.tmp in
#      the same folder, flushed to the disk, then moved over hosts.json.
#   7. Reads it back and checks the record count is unchanged, the box's record equals the seed's,
#      every other record is unchanged and in the same order, and the file ends in one LF. If a check
#      fails it puts the saved copy back and exits 5. Then it releases the lock and prints the counts.
# It touches no file but hosts.json, hosts.json.before-v1.0, its own temporary file and hosts.lock:
# no folder, no alias and no known_hosts line.
#
# Three things a reader could expect otherwise:
# - It is run once. A second run, after a reset or after an exit 5, is refused (exit 4) because
#   hosts.json.before-v1.0 exists; Terry removes that copy first if a rerun is ever wanted.
# - A missing hosts.json is refused, though state.md reads a missing file as the seed: with no file
#   there is nothing to reset, and Terry's real registry exists.
# - "Every other record kept as it is" is byte for byte for a file agentspace wrote, which is compact
#   (state.md, "Its bytes"). A file a person reformatted is written back compact, each record's
#   members and values unchanged.
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:USERPROFILE '.agentspace'
$file = Join-Path $dir 'hosts.json'
$copy = Join-Path $dir 'hosts.json.before-v1.0'
$lockFile = Join-Path $dir 'hosts.lock'
$boxStack = 'agentbox'
$boxProject = 'swimcoach'
$seedText = '{"project":"swimcoach","stack":"agentbox","state":"ready"}'
$script:exitCode = 4

$rxProject = '^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$(?!\n)'
$rxPlatform = '^[a-z0-9]+/[a-z0-9]+$(?!\n)'
$rxStack = '^(agentbox|agentspace-host-[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?|agentspace-[a-z0-9]+-[a-z0-9]+-host-[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?)$(?!\n)'
$rxInstance = '^i-([0-9a-f]{8}|[0-9a-f]{17})$(?!\n)'
$rxType = '^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*$(?!\n)'
$rxTime = '^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]Z$(?!\n)'
$utf8Strict = [Text.UTF8Encoding]::new($false, $true)
$utf8 = [Text.UTF8Encoding]::new($false)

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

# Returns the reason a record is not valid, as fixed text, or '' when it is.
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
  # Rule 3: the box's record is swimcoach's, and linux/arm64 (a record of another platform with this stack failed above).
  if ($stack -ceq $boxStack -and $project -cne $boxProject) { return 'a record with the stack agentbox has a project other than the box''s' }
  $Info.Project = $project
  $Info.Platform = $platform
  $Info.Stack = $stack
  $Info.State = $strings['state']
  $Info.MemberCount = $Members.Count
  ''
}

# Parses the file's bytes. Returns Ok, Why (fixed text) and the records, each with its compact text.
function Get-Registry([byte[]]$Bytes) {
  $fail = { param($why) [pscustomobject]@{ Ok = $false; Why = $why; Records = @() } }
  try { $text = $utf8Strict.GetString($Bytes) } catch { return (& $fail 'its bytes are not valid UTF-8') }
  if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) { $text = $text.Substring(1) }
  try { $doc = [Text.Json.JsonDocument]::Parse($text) } catch { return (& $fail 'it is not JSON') }
  try {
    $top = $doc.RootElement
    if ($top.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return (& $fail 'it is not a registry') }
    $members = Get-Members $top
    if ($null -eq $members) { return (& $fail 'an object names a member twice') }
    foreach ($k in $members.Keys) { if (@('version', 'hosts') -cnotcontains $k) { return (& $fail 'it has a member the schema does not allow') } }
    if (-not ($members.ContainsKey('version') -and $members.ContainsKey('hosts'))) { return (& $fail 'it lacks a required member') }
    if ($members['version'].ValueKind -ne [Text.Json.JsonValueKind]::Number -or $members['version'].GetRawText() -cnotmatch '^0(\.0+)?$') { return (& $fail 'its version is not 0') }
    if ($members['hosts'].ValueKind -ne [Text.Json.JsonValueKind]::Array) { return (& $fail 'its hosts is not an array') }
    $records = [Collections.Generic.List[object]]::new()
    $keys = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($el in $members['hosts'].EnumerateArray()) {
      if ($el.ValueKind -ne [Text.Json.JsonValueKind]::Object) { return (& $fail 'a record is not an object') }
      $rm = Get-Members $el
      if ($null -eq $rm) { return (& $fail 'an object names a member twice') }
      $info = [pscustomobject]@{ Project = ''; Platform = ''; Stack = ''; State = ''; MemberCount = 0; Text = '' }
      $why = Test-Record $rm $info
      if ($why -ne '') { return (& $fail $why) }
      if (-not $keys.Add($info.Project + '|' + $info.Platform)) { return (& $fail 'two records share a project and a platform') }
      $info.Text = ConvertTo-CompactText $el
      $records.Add($info)
    }
    [pscustomobject]@{ Ok = $true; Why = ''; Records = $records.ToArray() }
  }
  finally { $doc.Dispose() }
}

function Get-YesNo([bool]$Value) { if ($Value) { 'yes' } else { 'no' } }

# Puts the saved copy back over hosts.json, through a temporary file, and says whether it is back.
function Restore-SavedCopy([byte[]]$Original) {
  $restoreTemp = Join-Path $dir ('hosts.json.' + [guid]::NewGuid().ToString('N') + '.tmp')
  try {
    Write-NewFile $restoreTemp $Original
    Move-OverFile $restoreTemp $file
    $back = Read-FileBytes $file
    return [Convert]::ToBase64String($back) -ceq [Convert]::ToBase64String($Original)
  }
  catch { return $false }
  finally { if (Test-Path -LiteralPath $restoreTemp) { Remove-Item -LiteralPath $restoreTemp -Force -ErrorAction SilentlyContinue } }
}

function Invoke-Approval {
  $lock = $null
  $temp = $null
  $madeCopy = $false
  $moved = $false
  $original = $null
  try {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Write-Output 'Refused: hosts.json is missing or is not a file. Nothing written.'; $script:exitCode = 4; return }
    if (Test-Path -LiteralPath $copy) { Write-Output 'Refused: hosts.json.before-v1.0 already exists. Nothing written.'; $script:exitCode = 4; return }

    try { $lock = Get-HostsLock $lockFile }
    catch { Write-Output 'Refused: hosts.lock could not be opened. Nothing written.'; $script:exitCode = 4; return }
    if ($null -eq $lock) { Write-Output 'Refused: hosts.lock is held by another process, and 30 seconds passed. Nothing written.'; $script:exitCode = 4; return }

    # Again, under the lock, since another process may have changed either between the checks and the lock.
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Write-Output 'Refused: hosts.json is missing or is not a file. Nothing written.'; $script:exitCode = 4; return }
    if (Test-Path -LiteralPath $copy) { Write-Output 'Refused: hosts.json.before-v1.0 already exists. Nothing written.'; $script:exitCode = 4; return }

    try { $original = Read-FileBytes $file }
    catch { Write-Output 'Refused: hosts.json could not be read. Nothing written.'; $script:exitCode = 4; return }
    $reg = Get-Registry $original
    if (-not $reg.Ok) { Write-Output "Refused: hosts.json is not a valid registry: $($reg.Why). Nothing written."; $script:exitCode = 4; return }

    $records = @($reg.Records)
    $boxRecords = @($records | Where-Object { $_.Stack -ceq $boxStack })
    # Rule 3: exactly one record has the stack agentbox. Another count is a file that is not valid.
    if ($boxRecords.Count -ne 1) { Write-Output "Refused: hosts.json is not a valid registry: $($boxRecords.Count) records have the stack agentbox, and rule 3 wants one. Nothing written."; $script:exitCode = 4; return }
    $box = $boxRecords[0]
    # Project swimcoach, stack agentbox (both checked above), state ready and no member but those three: the seed's record, in whatever member order.
    if ($box.State -ceq 'ready' -and $box.MemberCount -eq 3) {
      Write-Output "The box's record already is the seed's. Records: $($records.Count). Nothing written."
      $script:exitCode = 0
      return
    }

    Write-NewFile $copy $original
    $madeCopy = $true
    if ([Convert]::ToBase64String((Read-FileBytes $copy)) -cne [Convert]::ToBase64String($original)) {
      Write-Output 'Refused: the saved copy does not match hosts.json. Nothing written.'; $script:exitCode = 4; return
    }

    # The new registry: every record's text as it is, and the box's replaced by the seed's, in its place.
    $boxIndex = [array]::IndexOf($records, $box)
    $newTexts = @($records | ForEach-Object { if ($_.Stack -ceq $boxStack) { $seedText } else { $_.Text } })
    $keptTexts = @(for ($i = 0; $i -lt $records.Count; $i++) { if ($i -ne $boxIndex) { $records[$i].Text } })
    $body = '{"version":0,"hosts":[' + ($newTexts -join ',') + ']}'
    $newText = $body + "`n"
    $newBytes = $utf8.GetBytes($newText)
    $temp = Join-Path $dir ('hosts.json.' + [guid]::NewGuid().ToString('N') + '.tmp')
    Write-NewFile $temp $newBytes
    try { Move-OverFile $temp $file }
    catch { Write-Output 'Refused: hosts.json could not be replaced. Nothing written.'; $script:exitCode = 4; return }
    $moved = $true

    # The read-back.
    $check = Get-Registry (Read-FileBytes $file)
    $after = @($check.Records)
    $disk = Read-FileBytes $file
    $countOk = $check.Ok -and $after.Count -eq $records.Count
    $boxIsSeed = $countOk -and @($after | Where-Object { $_.Stack -ceq $boxStack }).Count -eq 1 -and $after[$boxIndex].Text -ceq $seedText -and $after[$boxIndex].Stack -ceq $boxStack
    $afterOthers = if ($countOk) { @(for ($i = 0; $i -lt $after.Count; $i++) { if ($i -ne $boxIndex) { $after[$i].Text } }) } else { @() }
    $othersSame = $countOk -and ($afterOthers -join "`n") -ceq ($keptTexts -join "`n")
    $endsOk = $disk.Length -ge 2 -and $disk[-1] -eq 10 -and $disk[-2] -ne 10 -and -not ($disk.Length -ge 3 -and $disk[0] -eq 0xEF -and $disk[1] -eq 0xBB -and $disk[2] -eq 0xBF) -and [Convert]::ToBase64String($disk) -ceq [Convert]::ToBase64String($newBytes)
    if (-not ($countOk -and $boxIsSeed -and $othersSame -and $endsOk)) {
      $back = Restore-SavedCopy $original
      Write-Output "Check failed (same record count: $(Get-YesNo $countOk), the box's record is the seed's: $(Get-YesNo $boxIsSeed), other records unchanged and in order: $(Get-YesNo $othersSame), file ends as meant: $(Get-YesNo $endsOk)). The saved copy was put back: $(Get-YesNo $back)."
      $script:exitCode = 5
      return
    }
    Write-Output "Done. Records before: $($records.Count). Records after: $($after.Count). The box's record was reset to the seed's: yes. Other records unchanged: $(Get-YesNo $othersSame). Saved copy: hosts.json.before-v1.0."
    $script:exitCode = 0
  }
  catch {
    if ($moved) {
      $back = Restore-SavedCopy $original
      Write-Output "Check failed (the read-back stopped on an error of type $($_.Exception.GetType().Name)). The saved copy was put back: $(Get-YesNo $back)."
      $script:exitCode = 5
    }
    else {
      Write-Output "Refused: an error of type $($_.Exception.GetType().Name) stopped the run before anything was written. Nothing written."
      $script:exitCode = 4
    }
  }
  finally {
    # A run that wrote nothing leaves no saved copy of its own making.
    if ($madeCopy -and -not $moved -and (Test-Path -LiteralPath $copy)) { Remove-Item -LiteralPath $copy -Force -ErrorAction SilentlyContinue }
    if ($null -ne $temp -and (Test-Path -LiteralPath $temp)) { Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue }
    if ($null -ne $lock) { $lock.Dispose() }
  }
}

Invoke-Approval
exit $script:exitCode
