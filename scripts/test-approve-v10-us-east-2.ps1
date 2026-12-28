# Test of scripts\approve-v10-us-east-2.ps1 (E1.0-T00-S01, #0279). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts\test-approve-v10-us-east-2.ps1 [-Script <path>]
#
# What it does:
#   1. Runs the script under test as a child `pwsh -NoProfile -File`, once per case, with USERPROFILE
#      and HOME pointed at a throwaway home under target\script-writer2\homes\<case>\ in this checkout,
#      and with TMP and TEMP kept set, inside that home.
#   2. Prints one line for each case, `PASS <case>` or `FAIL <case>: <why>`, then a count line, and
#      exits 0 when every case passed and 1 otherwise.
#
# The script's job is the architect's P11 (2026-11-28, v1.0-T00; D111): it resets the box's record,
# the one with the stack agentbox, to the seed document's record, and leaves every other record alone.
#
# Rules this test keeps:
#   - It MUST refuse to run, before any child starts, when a throwaway home is the profile folder the
#     test process started with. It compares by equality and prints only yes or no.
#   - It MUST NOT read, list or hash the real %USERPROFILE%\.agentspace, and MUST NOT write outside
#     target\script-writer2\ of this checkout.
#   - A line it prints MUST NOT hold a value read from a child's output, a path or a planted value.
param([string]$Script = (Join-Path $PSScriptRoot 'approve-v10-us-east-2.ps1'))
$ErrorActionPreference = 'Stop'

$startProfile = [string]$env:USERPROFILE
$startHome = [string]$env:HOME
$root = Split-Path -Parent $PSScriptRoot
$workRoot = Join-Path $root 'target\script-writer2'
$homesRoot = Join-Path $workRoot 'homes'
$scriptPath = [IO.Path]::GetFullPath($Script)
$utf8 = [Text.UTF8Encoding]::new($false)
$copyName = 'hosts.json.before-v1.0'

$script:passed = 0
$script:failed = 0
$script:outputs = [Collections.Generic.List[string]]::new()

# The planted records: the box's, a linux/arm64 host and a host of another platform. Each is valid
# against the registry's schema and rules (docs/state.md, "The host registry").
$box = '{"project":"swimcoach","stack":"agentbox","state":"ready","instance_id":"i-0123456789abcdef0","instance_type":"m9g.xlarge","last_attempt_at":"2026-11-20T10:00:00Z","last_success_at":"2026-11-20T10:05:00Z"}'
$arm = '{"project":"plantedalpha","stack":"agentspace-host-plantedalpha","state":"ready","instance_id":"i-0fedcba987654321a","instance_type":"m9g.large","last_attempt_at":"2026-11-27T09:00:00Z"}'
$amd = '{"project":"plantedbeta","platform":"linux/amd64","stack":"agentspace-linux-amd64-host-plantedbeta","state":"creating","instance_id":"i-0a1b2c3d","last_attempt_at":"2026-11-28T01:02:03Z"}'
# The seed document's record for the box (docs/state.md, "The seed"), the record the script resets it to.
$seed = '{"project":"swimcoach","stack":"agentbox","state":"ready"}'
$plantedValues = @('swimcoach', 'plantedalpha', 'plantedbeta', 'i-0123456789abcdef0', 'i-0fedcba987654321a', 'i-0a1b2c3d',
  'agentspace-host-plantedalpha', 'agentspace-linux-amd64-host-plantedbeta', 'm9g.xlarge', 'm9g.large', '2026-11-20T10:00:00Z')

function Join-Registry([string[]]$Records) {
  '{"version":0,"hosts":[' + ($Records -join ',') + ']}' + "`n"
}

function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# A throwaway home. It refuses, before anything is made, a path that is the profile the test started with.
function New-Home([string]$Case) {
  $p = [IO.Path]::GetFullPath((Join-Path $homesRoot $Case))
  $same = $false
  foreach ($real in @($startProfile, $startHome)) {
    if ($real -ne '' -and [string]::Equals($p.TrimEnd('\', '/'), ([IO.Path]::GetFullPath($real)).TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $same = $true }
  }
  if ($same -or -not $p.StartsWith($homesRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
    Write-Output "Refused: the throwaway home is the real profile folder or lies outside the work folder: $(if ($same) { 'yes' } else { 'no' })."
    exit 1
  }
  if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Recurse -Force }
  foreach ($d in @('.agentspace', 'tmp', 'AppData\Local', 'AppData\Roaming')) { [void](New-Item -ItemType Directory -Force -Path (Join-Path $p $d)) }
  $p
}

function Invoke-Child([string]$HomeDir, [string]$ScriptFile) {
  $psi = [Diagnostics.ProcessStartInfo]::new([Environment]::ProcessPath)
  foreach ($a in @('-NoProfile', '-File', $ScriptFile)) { $psi.ArgumentList.Add($a) }
  $psi.WorkingDirectory = $HomeDir
  $psi.UseShellExecute = $false
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.Environment['USERPROFILE'] = $HomeDir
  $psi.Environment['HOME'] = $HomeDir
  # PowerShell's telemetry off: its first start in a new profile takes a mutex that all of the Windows session shares (#0635).
  $psi.Environment['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
  $psi.Environment['LOCALAPPDATA'] = Join-Path $HomeDir 'AppData\Local'
  $psi.Environment['APPDATA'] = Join-Path $HomeDir 'AppData\Roaming'
  $psi.Environment['TMP'] = Join-Path $HomeDir 'tmp'
  $psi.Environment['TEMP'] = Join-Path $HomeDir 'tmp'
  $proc = [Diagnostics.Process]::Start($psi)
  $errTask = $proc.StandardError.ReadToEndAsync()
  $out = $proc.StandardOutput.ReadToEnd()
  $proc.WaitForExit()
  $text = $out + $errTask.Result
  $script:outputs.Add($text)
  [pscustomobject]@{ Code = $proc.ExitCode; Output = $text }
}

function Get-RegPath([string]$HomeDir, [string]$Name = 'hosts.json') { Join-Path (Join-Path $HomeDir '.agentspace') $Name }
function Set-Plant([string]$HomeDir, [string]$Text, [string]$Name = 'hosts.json') { [IO.File]::WriteAllBytes((Get-RegPath $HomeDir $Name), $utf8.GetBytes($Text)) }
function Get-Bytes([string]$HomeDir, [string]$Name = 'hosts.json') {
  $f = Get-RegPath $HomeDir $Name
  if (Test-Path -LiteralPath $f -PathType Leaf) { return , [IO.File]::ReadAllBytes($f) }
  return , ([byte[]]@())
}
function Get-Names([string]$HomeDir) { (@(Get-ChildItem -Force -Name -LiteralPath (Join-Path $HomeDir '.agentspace') | Sort-Object)) -join ',' }
function Test-SameBytes([byte[]]$A, [byte[]]$B) { [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B) }

# One refused run of a planted file: exit 4, and nothing written.
function Test-Refusal([string]$Case, [string]$Text, [hashtable]$Extra = @{}) {
  $h = New-Home $Case
  Set-Plant $h $Text
  if ($Extra.ContainsKey('Copy')) { Set-Plant $h 'sentinel' $copyName }
  $names = Get-Names $h
  $before = Get-Bytes $h
  $r = Invoke-Child $h $scriptPath
  Write-Report "$Case-exit-4" ($r.Code -eq 4) 'the exit code was not 4'
  $same = Test-SameBytes $before (Get-Bytes $h)
  $copyOk = if ($Extra.ContainsKey('Copy')) { Test-SameBytes ($utf8.GetBytes('sentinel')) (Get-Bytes $h $copyName) } else { $true }
  # A refusal MAY leave hosts.lock, which is empty and meaningless, and MUST leave nothing else.
  $namesOk = ((Get-Names $h) -ceq $names) -or ((Get-Names $h) -ceq (((@($names -split ',') + 'hosts.lock') | Where-Object { $_ } | Sort-Object) -join ','))
  Write-Report "$Case-writes-nothing" ($same -and $copyOk -and $namesOk) 'a file changed or a file was made'
}

# --- The reset, run twice ---------------------------------------------------------------------------
# The box's record is first. It becomes the seed's record, in the same place; the others stay as they were.
$h = New-Home 'reset'
$original = Join-Registry @($box, $arm, $amd)
Set-Plant $h $original
$knownHosts = Join-Path $h '.ssh\known_hosts'
[void](New-Item -ItemType Directory -Force -Path (Split-Path -Parent $knownHosts))
[IO.File]::WriteAllBytes($knownHosts, $utf8.GetBytes("planted-known-hosts-line`n"))
$originalBytes = Get-Bytes $h
$r = Invoke-Child $h $scriptPath
Write-Report 'reset-exit-0' ($r.Code -eq 0) 'the exit code was not 0'
$expected = $utf8.GetBytes((Join-Registry @($seed, $arm, $amd)))
$gotBytes = Get-Bytes $h
Write-Report 'reset-box-record-is-the-seeds-others-kept-in-order' (Test-SameBytes $expected $gotBytes) 'the file is not the original with the box record replaced by the seed record, in its place'
$gotCopy = Get-Bytes $h $copyName
Write-Report 'reset-before-copy-equals-original' ($gotCopy.Length -gt 0 -and (Test-SameBytes $originalBytes $gotCopy)) 'the saved copy is missing or differs'
$endsOk = -not (Test-SameBytes $originalBytes $gotBytes) -and $gotBytes.Length -gt 2 -and $gotBytes[-1] -eq 10 -and $gotBytes[-2] -ne 10 -and $gotBytes[0] -ne 0xEF
Write-Report 'reset-file-ends-in-one-lf-no-bom' $endsOk 'the file was not rewritten, or does not end in one LF, or begins with a byte order mark'
Write-Report 'reset-makes-no-other-file' ((Get-Names $h) -ceq "hosts.json,$copyName,hosts.lock") 'a file other than the saved copy, the registry and the lock exists'
Write-Report 'reset-says-the-counts' ($r.Output -cmatch 'Records before: 3\.' -and $r.Output -cmatch 'Records after: 3\.') 'the output does not give 3 before and 3 after'
Write-Report 'reset-says-the-box-record-was-reset' ($r.Output -cmatch "box's record was reset to the seed's: yes") 'the output does not say the box record was reset'
Write-Report 'reset-leaves-known-hosts-alone' ((Test-SameBytes $utf8.GetBytes("planted-known-hosts-line`n") ([IO.File]::ReadAllBytes($knownHosts))) -and ((@(Get-ChildItem -Force -Name -LiteralPath (Join-Path $h '.ssh')) -join ',') -ceq 'known_hosts')) 'known_hosts changed, or a file was made beside it'

$afterFirst = Get-Bytes $h
$r2 = Invoke-Child $h $scriptPath
Write-Report 'second-run-exit-4' ($r2.Code -eq 4) 'the exit code was not 4'
Write-Report 'second-run-changes-nothing' ((Test-SameBytes $afterFirst (Get-Bytes $h)) -and (Test-SameBytes $originalBytes (Get-Bytes $h $copyName))) 'the registry or the saved copy changed'

# --- The box's record in the middle, with a platform member and a failed state: its place is kept ---------
$boxMid = '{"project":"swimcoach","platform":"linux/arm64","stack":"agentbox","state":"failed","instance_id":"i-0123456789abcdef0"}'
$h = New-Home 'reset-keeps-the-place'
Set-Plant $h (Join-Registry @($arm, $boxMid, $amd))
$r = Invoke-Child $h $scriptPath
Write-Report 'reset-keeps-the-place-exit-0' ($r.Code -eq 0) 'the exit code was not 0'
Write-Report 'reset-keeps-the-place-file-is-as-meant' (Test-SameBytes ($utf8.GetBytes((Join-Registry @($arm, $seed, $amd)))) (Get-Bytes $h)) 'the seed record is not in the place the box record had, or another record changed'

# --- The box's record last: the same ---------------------------------------------------------------------------
$h = New-Home 'reset-box-last'
Set-Plant $h (Join-Registry @($arm, $amd, $box))
$r = Invoke-Child $h $scriptPath
Write-Report 'reset-box-last-file-is-as-meant' (($r.Code -eq 0) -and (Test-SameBytes ($utf8.GetBytes((Join-Registry @($arm, $amd, $seed)))) (Get-Bytes $h))) 'the exit code was not 0 or the seed record is not last'

# --- A tolerant read: a byte order mark and whitespace, written back compact ----------------------------
$h = New-Home 'tolerant-read'
$pretty = ([char]0xFEFF) + "{ `"version`": 0.0,`r`n  `"hosts`": [ " + (($box, $arm, $amd) -join ",`r`n    ") + " ]`r`n}`r`n"
Set-Plant $h $pretty
$r = Invoke-Child $h $scriptPath
$gotBytes = Get-Bytes $h
Write-Report 'tolerant-read-writes-compact-without-bom' (($r.Code -eq 0) -and (Test-SameBytes $expected $gotBytes)) 'the exit code was not 0 or the file is not the compact registry with the seed record'

# --- A box record that already is the seed's: reported, and left as it is --------------------------------------
# The file is written with a byte order mark and whitespace, so a rewrite would show.
$h = New-Home 'seed-equal'
$prettySeed = ([char]0xFEFF) + "{ `"version`": 0,`r`n  `"hosts`": [ " + (($seed, $arm, $amd) -join ",`r`n    ") + " ]`r`n}`r`n"
Set-Plant $h $prettySeed
$before = Get-Bytes $h
$r = Invoke-Child $h $scriptPath
Write-Report 'seed-equal-exit-0' ($r.Code -eq 0) 'the exit code was not 0'
Write-Report 'seed-equal-leaves-the-file-unchanged' (Test-SameBytes $before (Get-Bytes $h)) 'the registry was rewritten'
Write-Report 'seed-equal-makes-no-before-copy' ((Get-Names $h) -cmatch '^(hosts\.json|hosts\.json,hosts\.lock)$') 'a saved copy or another file was made'
Write-Report 'seed-equal-says-so' ($r.Output -cmatch "box's record already is the seed's" -and $r.Output -cmatch 'Nothing written') 'the output does not say the record already is the seed record and that nothing was written'

# --- A box record that equals the seed's with its members in another order is left too ---------------------
$h = New-Home 'seed-equal-other-order'
Set-Plant $h (Join-Registry @($arm, '{"state":"ready","stack":"agentbox","project":"swimcoach"}', $amd))
$before = Get-Bytes $h
$r = Invoke-Child $h $scriptPath
Write-Report 'seed-equal-other-order-leaves-the-file-unchanged' (($r.Code -eq 0) -and (Test-SameBytes $before (Get-Bytes $h)) -and ((Get-Names $h) -cmatch '^(hosts\.json|hosts\.json,hosts\.lock)$')) 'the exit code was not 0, or the registry was rewritten, or a file was made'

# --- Refusals -----------------------------------------------------------------------------------------
$h = New-Home 'missing-registry'
$r = Invoke-Child $h $scriptPath
Write-Report 'missing-registry-exit-4' ($r.Code -eq 4) 'the exit code was not 4'
Write-Report 'missing-registry-writes-nothing' ((Get-Names $h) -ceq '') 'a file was made'

Test-Refusal 'copy-exists' (Join-Registry @($box, $arm, $amd)) @{ Copy = $true }
Test-Refusal 'no-box-record' (Join-Registry @($arm, $amd))
Test-Refusal 'empty-registry' (Join-Registry @())
Test-Refusal 'box-record-of-another-project' (Join-Registry @($box.Replace('"project":"swimcoach"', '"project":"plantedgamma"'), $arm, $amd))
Test-Refusal 'box-record-of-another-platform' (Join-Registry @($box.Replace('"project":"swimcoach"', '"project":"swimcoach","platform":"linux/amd64"'), $arm, $amd))
Test-Refusal 'two-box-records' (Join-Registry @($box, $arm.Replace('"stack":"agentspace-host-plantedalpha"', '"stack":"agentbox"'), $amd))
Test-Refusal 'not-json' "this is not json`n"
Test-Refusal 'wrong-version' ((Join-Registry @($box, $arm, $amd)).Replace('"version":0', '"version":1'))
Test-Refusal 'unknown-record-member' (Join-Registry @($box, $arm.Replace('"state":"ready"', '"state":"ready","extra":"x"'), $amd))
Test-Refusal 'null-optional-member' (Join-Registry @($box, $arm.Replace('"instance_id":"i-0fedcba987654321a"', '"instance_id":null'), $amd))
Test-Refusal 'repeated-member' (Join-Registry @($box, $arm.Replace('"state":"ready"', '"state":"ready","state":"failed"'), $amd))
Test-Refusal 'two-records-share-a-key' (Join-Registry @($box, $arm, $arm.Replace('"state":"ready"', '"state":"failed"')))

# --- A held hosts.lock: waits its 30 seconds, then refuses -----------------------------------------------
$h = New-Home 'lock-held'
Set-Plant $h (Join-Registry @($box, $arm, $amd))
$before = Get-Bytes $h
$held = [IO.File]::Open((Get-RegPath $h 'hosts.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try { $r = Invoke-Child $h $scriptPath }
finally { $held.Dispose() }
Write-Report 'lock-held-exit-4' ($r.Code -eq 4) 'the exit code was not 4'
Write-Report 'lock-held-writes-nothing' ((Test-SameBytes $before (Get-Bytes $h)) -and ((Get-Names $h) -ceq 'hosts.json,hosts.lock')) 'the registry changed or a copy or other file was made'

# --- A read-back that fails, planted in a copy of the script that writes no final LF ----------------------
$planted = Join-Path $workRoot 'planted-no-lf.ps1'
$src = if (Test-Path -LiteralPath $scriptPath) { [IO.File]::ReadAllText($scriptPath) } else { '' }
$needle = '$newText = $body + "`n"'
$changed = $src.Replace($needle, '$newText = $body')
$h = New-Home 'readback-failure'
Set-Plant $h (Join-Registry @($box, $arm, $amd))
$before = Get-Bytes $h
if ($changed -ceq $src) {
  Write-Report 'readback-failure-exit-5' $false 'the script has no line the test can change to plant a failed read-back'
  Write-Report 'readback-failure-puts-the-saved-copy-back' $false 'the script has no line the test can change to plant a failed read-back'
}
else {
  [void](New-Item -ItemType Directory -Force -Path $workRoot)
  [IO.File]::WriteAllText($planted, $changed, $utf8)
  $r = Invoke-Child $h $planted
  Write-Report 'readback-failure-exit-5' ($r.Code -eq 5) 'the exit code was not 5'
  Write-Report 'readback-failure-puts-the-saved-copy-back' (Test-SameBytes $before (Get-Bytes $h)) 'the registry is not the original after the failed read-back'
  Write-Report 'readback-failure-says-the-copy-was-put-back' ($r.Output -cmatch 'The saved copy was put back: yes') 'the output does not say the saved copy was put back'
}

# --- Nothing a run prints holds a planted value, a path or the user's name --------------------------------
$all = $script:outputs -join "`n"
$leaks = 0
foreach ($v in $plantedValues) { if ($all.Contains($v)) { $leaks++ } }
foreach ($p in @($homesRoot, $root, $startProfile, $startHome, (Split-Path -Leaf $startProfile))) { if ($p -ne '' -and $all.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $leaks++ } }
Write-Report 'output-holds-no-planted-value-or-path' ($leaks -eq 0 -and $all.Length -gt 0) 'a run printed a planted value, a path or the user name, or printed nothing'

$total = $script:passed + $script:failed
Write-Output "Cases: $total. Passed: $($script:passed). Failed: $($script:failed)."
if ($script:failed -eq 0) { exit 0 }
exit 1
