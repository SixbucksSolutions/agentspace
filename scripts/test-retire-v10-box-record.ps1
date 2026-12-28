# Test of scripts\retire-v10-box-record.ps1 (E1.0-T04-S01, #0306; D128). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts\test-retire-v10-box-record.ps1 [-Script <path>]
#
# What it does:
#   1. Runs the script under test as a child `pwsh -NoProfile -File`, once per case, with USERPROFILE
#      and HOME pointed at a throwaway home under target\writer\homes\<case>\ in this checkout, and
#      with TMP and TEMP kept set, inside that home. It never runs the script against a real home.
#   2. Prints one line for each case, `PASS <case>` or `FAIL <case>: <why>`, then a count line, and
#      exits 0 when every case passed and 1 otherwise.
#
# The script's job (D128; pins P7 of #0306): it removes the one registry record whose stack is
# agentbox, the old box's, by splicing its bytes out of hosts.json, and adds swimcoach's entry,
# approving linux/arm64 on 2026-11-30, to projects.json by inserting its bytes, so that swimcoach is
# an ordinary project. It saves hosts.json.before-box and, when it adds, projects.json.before-box.
# Exit codes: 0 done, 4 refused with nothing written, 5 a failed read-back with the copies put back and kept,
# and a line that says a rerun needs them removed (ruling R5 of v1.0-T04).
#
# A case name that ends in `(plant <id>-<name>)` or `(plants <id>-<name>, ...)` is a case that MUST
# fail on that plant of the plant table (docs/conformance.md, "v1.0-T04-S01's cases and plants";
# scripts\plant-verdict.ps1 reads the tag). A case with no tag proves no plant.
#
# Rules this test keeps:
#   - It MUST refuse to run, before any child starts, when a throwaway home is the profile folder the
#     test process started with. It compares by equality and prints only yes or no.
#   - It MUST NOT read, list or hash the real %USERPROFILE%\.agentspace, and MUST NOT write outside
#     target\writer\ of this checkout. It MUST NOT use %TEMP% for a home or a scratch file.
#   - A line it prints MUST NOT hold a value read from a child's output, a path or a planted value.
param([string]$Script = (Join-Path $PSScriptRoot 'retire-v10-box-record.ps1'))
$ErrorActionPreference = 'Stop'

$startProfile = [string]$env:USERPROFILE
$startHome = [string]$env:HOME
$root = Split-Path -Parent $PSScriptRoot
$workRoot = Join-Path $root 'target\writer'
$homesRoot = Join-Path $workRoot 'homes'
$scriptPath = [IO.Path]::GetFullPath($Script)
$utf8 = [Text.UTF8Encoding]::new($false)
$hostsCopy = 'hosts.json.before-box'
$projectsCopy = 'projects.json.before-box'
$addedEntry = ',{"name":"swimcoach","approved":"2026-11-30"}'

$script:passed = 0
$script:lastHome = ''
$script:failed = 0
$script:outputs = [Collections.Generic.List[string]]::new()

# The planted records, each valid by the registry's schema and rules (docs/state.md, "The host registry").
# The box's record is the legacy one, with the stack agentbox, swimcoach's linux/arm64 record.
$box = '{"project":"swimcoach","stack":"agentbox","state":"ready","instance_id":"i-0123456789abcdef0","instance_type":"m9g.xlarge","last_attempt_at":"2026-11-20T10:00:00Z","last_success_at":"2026-11-20T10:05:00Z"}'
$arm = '{"project":"plantedalpha","stack":"agentspace-host-plantedalpha","state":"ready","instance_id":"i-0fedcba987654321a","instance_type":"m9g.large","last_attempt_at":"2026-11-27T09:00:00Z"}'
$amd = '{"project":"plantedbeta","platform":"linux/amd64","stack":"agentspace-linux-amd64-host-plantedbeta","state":"creating","instance_id":"i-0a1b2c3d","last_attempt_at":"2026-11-28T01:02:03Z"}'
# The planted project entries.
$pa = '{"name":"plantedalpha","approved":"2026-11-20"}'
$pb = '{"name":"plantedbeta","approved":"2026-11-21","platforms":[{"platform":"linux/arm64","approved":"2026-11-21"},{"platform":"linux/amd64","approved":"2026-11-27"}]}'
$swimArm = '{"name":"swimcoach","approved":"2026-11-17"}'
$swimArmListed = '{"name":"swimcoach","approved":"2026-11-17","platforms":[{"platform":"windows/amd64","approved":"2026-11-27"},{"platform":"linux/arm64","approved":"2026-11-17"}]}'
$swimWindowsOnly = '{"name":"swimcoach","approved":"2026-11-17","platforms":[{"platform":"windows/amd64","approved":"2026-11-27"}]}'
# Values no run's output MAY hold. 'swimcoach' is a fixed word of the script's output, so it is not one.
$plantedValues = @('plantedalpha', 'plantedbeta', 'plantedgamma', 'i-0123456789abcdef0', 'i-0fedcba987654321a', 'i-0a1b2c3d',
  'agentspace-host-plantedalpha', 'agentspace-linux-amd64-host-plantedbeta', 'm9g.xlarge', 'm9g.large', '2026-11-20T10:00:00Z', '2026-11-21')

function Join-Registry([string[]]$Records) { '{"version":0,"hosts":[' + ($Records -join ',') + ']}' + "`n" }
function Join-Projects([string[]]$Entries) { '{"version":0,"projects":[' + ($Entries -join ',') + ']}' + "`n" }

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

function Get-StatePath([string]$HomeDir, [string]$Name) { Join-Path (Join-Path $HomeDir '.agentspace') $Name }
function Set-Plant([string]$HomeDir, [string]$Name, [string]$Text) { [IO.File]::WriteAllBytes((Get-StatePath $HomeDir $Name), $utf8.GetBytes($Text)) }
function Set-PlantBytes([string]$HomeDir, [string]$Name, [byte[]]$Bytes) { [IO.File]::WriteAllBytes((Get-StatePath $HomeDir $Name), $Bytes) }
function Get-Bytes([string]$HomeDir, [string]$Name) {
  $f = Get-StatePath $HomeDir $Name
  if (Test-Path -LiteralPath $f -PathType Leaf) { return , [IO.File]::ReadAllBytes($f) }
  return , ([byte[]]@())
}
function Get-Names([string]$HomeDir) { (@(Get-ChildItem -Force -Name -LiteralPath (Join-Path $HomeDir '.agentspace') | Sort-Object)) -join ',' }
function Test-SameBytes([byte[]]$A, [byte[]]$B) { [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B) }
function Test-Names([string]$HomeDir, [string[]]$Expected, [bool]$MayHoldLock = $true) {
  $got = Get-Names $HomeDir
  $want = (@($Expected) | Sort-Object) -join ','
  if ($got -ceq $want) { return $true }
  if ($MayHoldLock) { return $got -ceq ((@($Expected) + 'hosts.lock' | Sort-Object) -join ',') }
  return $false
}

# A home with the registry and the project list planted. It holds no `.ssh` folder.
function New-PlantedHome([string]$Case, $Hosts, $Projects) {
  $h = New-Home $Case
  if ($null -ne $Hosts) { Set-Plant $h 'hosts.json' $Hosts }
  if ($null -ne $Projects) { Set-Plant $h 'projects.json' $Projects }
  $h
}

# The tag a case name ends in for the plants a value names: `(plant <id>-<name>)`, or `(plants a, b)`.
function Get-PlantTag([string]$Plants) {
  if (-not $Plants) { return '' }
  if ($Plants.Contains(',')) { return " (plants $Plants)" }
  " (plant $Plants)"
}

# One run, then the checks that every run of the script MUST keep. $Tags names, for an outcome (hosts, projects,
# copy, names), the plants it MUST fail on.
function Test-Done([string]$Case, $Hosts, $Projects, [string]$WantHosts, [string]$WantProjects, [hashtable]$Tags = @{}) {
  $h = New-PlantedHome $Case $Hosts $Projects
  $beforeHosts = Get-Bytes $h 'hosts.json'
  $beforeProjects = Get-Bytes $h 'projects.json'
  $r = Invoke-Child $h $scriptPath
  $t = { param($k) Get-PlantTag ([string]$Tags[$k]) }
  Write-Report "$Case exit-0$(& $t 'exit')" ($r.Code -eq 0) 'the exit code was not 0'
  Write-Report "$Case hosts-bytes-are-the-splice$(& $t 'hosts')" (Test-SameBytes $utf8.GetBytes($WantHosts) (Get-Bytes $h 'hosts.json')) 'hosts.json is not the original with the box record cut out, byte for byte'
  Write-Report "$Case projects-bytes-are-the-insert$(& $t 'projects')" (Test-SameBytes $utf8.GetBytes($WantProjects) (Get-Bytes $h 'projects.json')) 'projects.json is not the original with swimcoach inserted, byte for byte'
  Write-Report "$Case hosts-copy-equals-original" ((Test-SameBytes $beforeHosts (Get-Bytes $h $hostsCopy)) -and $beforeHosts.Length -gt 0) 'hosts.json.before-box is missing or differs'
  $names = @('hosts.json', 'projects.json', $hostsCopy, $projectsCopy)
  Write-Report "$Case projects-copy-equals-original$(& $t 'copy')" ((Test-SameBytes $beforeProjects (Get-Bytes $h $projectsCopy)) -and $beforeProjects.Length -gt 0) 'projects.json.before-box is missing or differs'
  Write-Report "$Case makes-only-the-expected-files$(& $t 'names')" (Test-Names $h $names) 'a file other than the registry, the list, their copies and the lock exists'
  $script:lastHome = $h
}

# One refused run: exit 4, the fixed words, and nothing written.
function Test-Refusal([string]$Case, $Hosts, $Projects, [hashtable]$Extra = @{}, [string]$Tag = '', [string]$Reason = '') {
  $h = New-PlantedHome $Case $Hosts $Projects
  foreach ($k in $Extra.Keys) {
    if ($k -eq 'HostsCopy') { Set-Plant $h $hostsCopy 'sentinel-hosts' }
    if ($k -eq 'ProjectsCopy') { Set-Plant $h $projectsCopy 'sentinel-projects' }
    if ($k -eq 'HostsFolder') { [void](New-Item -ItemType Directory -Force -Path (Get-StatePath $h 'hosts.json')) }
    if ($k -eq 'ProjectsFolder') { [void](New-Item -ItemType Directory -Force -Path (Get-StatePath $h 'projects.json')) }
    if ($k -eq 'LockFolder') { [void](New-Item -ItemType Directory -Force -Path (Get-StatePath $h 'hosts.lock')) }
  }
  $names = Get-Names $h
  $beforeHosts = Get-Bytes $h 'hosts.json'
  $beforeProjects = Get-Bytes $h 'projects.json'
  $r = Invoke-Child $h $scriptPath
  # With a -Reason the tag is the reason line's alone, since a plant of a check changes the reason and not the refusal.
  $suffix = if ($Tag -and -not $Reason) { Get-PlantTag $Tag } else { '' }
  Write-Report "$Case exit-4$suffix" ($r.Code -eq 4) 'the exit code was not 4'
  if ($Reason) {
    Write-Report "$Case names-its-reason$(Get-PlantTag $Tag)" ($r.Output -clike "*Refused: $Reason. Nothing written.*") 'the Refused line does not give the reason this case is about'
  }
  Write-Report "$Case says-refused-and-nothing-written$suffix" ($r.Output -cmatch '(?m)^Refused: [^\r\n]+\. Nothing written\.\s*$') 'the output has no Refused line that ends Nothing written'
  $copiesOk = $true
  if ($Extra.ContainsKey('HostsCopy')) { $copiesOk = $copiesOk -and (Test-SameBytes $utf8.GetBytes('sentinel-hosts') (Get-Bytes $h $hostsCopy)) }
  if ($Extra.ContainsKey('ProjectsCopy')) { $copiesOk = $copiesOk -and (Test-SameBytes $utf8.GetBytes('sentinel-projects') (Get-Bytes $h $projectsCopy)) }
  $same = (Test-SameBytes $beforeHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json'))
  # A refusal MAY leave hosts.lock, which is empty and meaningless, and MUST leave nothing else.
  $namesOk = ((Get-Names $h) -ceq $names) -or ((Get-Names $h) -ceq (((@($names -split ',') + 'hosts.lock') | Where-Object { $_ } | Sort-Object) -join ','))
  Write-Report "$Case writes-nothing$suffix" ($same -and $copiesOk -and $namesOk) 'a file changed or a file was made'
  $script:lastHome = $h
}

# --- The registry: the record first, in the middle, last and alone, compact ------------------------------
$projectsBefore = Join-Projects @($pa)
$projectsAfter = $projectsBefore.Replace('}]}', '}' + $addedEntry + ']}')
# A case that sees the list's insert or its copy missing fails on S3 (the add is skipped).
$addTags = @{ projects = 'S3-skip-the-add'; copy = 'S3-skip-the-add'; names = 'S3-skip-the-add' }
Test-Done 'record-first' (Join-Registry @($box, $arm, $amd)) $projectsBefore (Join-Registry @($arm, $amd)) $projectsAfter $addTags
Test-Done 'record-in-the-middle' (Join-Registry @($arm, $box, $amd)) $projectsBefore (Join-Registry @($arm, $amd)) $projectsAfter $addTags
Test-Done 'record-last' (Join-Registry @($arm, $amd, $box)) $projectsBefore (Join-Registry @($arm, $amd)) $projectsAfter $addTags
Test-Done 'record-alone' (Join-Registry @($box)) $projectsBefore (Join-Registry @()) $projectsAfter $addTags

# --- The output of a done run: counts and fixed words only ---------------------------------------------------
$h = New-PlantedHome 'done-output' (Join-Registry @($arm, $box, $amd)) (Join-Projects @($pa, $pb))
$r = Invoke-Child $h $scriptPath
$want = 'Done. Host records before: 3. Host records after: 2. The agentbox record was removed: yes. Project entries before: 2. Project entries after: 3. swimcoach approved for linux/arm64 on 2026-11-30: yes. Saved copies: hosts.json.before-box, projects.json.before-box.'
Write-Report 'done-output-is-the-fixed-line (plants S3-skip-the-add, S8-print-a-project-name)' (($r.Code -eq 0) -and ($r.Output -split "`r?`n" | Where-Object { $_ -ceq $want }).Count -eq 1) 'the output has no line that is exactly the Done line with the counts'

# --- Bytes kept: a byte order mark, CRLF, indentation and the trailing newline -----------------------------------
$bom = [string][char]0xFEFF
$prettyHost = { param([string[]]$Rs) $bom + "{`r`n  `"version`": 0,`r`n  `"hosts`": [`r`n    " + ($Rs -join ",`r`n    ") + "`r`n  ]`r`n}`r`n" }
$prettyProj = { param([string[]]$Es) $bom + "{`r`n  `"version`": 0,`r`n  `"projects`": [`r`n    " + ($Es -join ",`r`n    ") + "`r`n  ]`r`n}`r`n" }
# The box's record first: its `{` up to the next record's `{` is cut. In the middle: the same. Last: from after the
# previous record's `}` through its own.
$origFirst = & $prettyHost @($box, $arm, $amd)
$origMid = & $prettyHost @($arm, $box, $amd)
$origLast = & $prettyHost @($arm, $amd, $box)
$wantFirst = & $prettyHost @($arm, $amd)
$projOrig = & $prettyProj @($pa, $pb)
$projWant = $projOrig.Replace($pb + "`r`n", $pb + $addedEntry + "`r`n")
$bytesTags = @{ hosts = 'S2-rewrite-compact'; projects = 'S2b-rewrite-the-list, S3-skip-the-add'; copy = 'S3-skip-the-add'; names = 'S3-skip-the-add' }
Test-Done 'bytes-kept-record-first' $origFirst $projOrig $wantFirst $projWant $bytesTags
Test-Done 'bytes-kept-record-in-the-middle' $origMid $projOrig $wantFirst $projWant $bytesTags
Test-Done 'bytes-kept-record-last' $origLast $projOrig $wantFirst $projWant $bytesTags
# Alone: its `{` through `}`, the brackets and whitespace around it stay.
$aloneOrig = $bom + "{ `"version`": 0, `"hosts`": [ " + $box + " ] }`r`n"
$aloneWant = $bom + "{ `"version`": 0, `"hosts`": [  ] }`r`n"
Test-Done 'bytes-kept-record-alone' $aloneOrig $projOrig $aloneWant $projWant $bytesTags

# --- The project list: an entry added to a list with entries, to an empty list, and to a plain one ----------------
$emptyProj = '{"version":0,"projects":[]}' + "`n"
Test-Done 'add-to-an-empty-list' (Join-Registry @($box, $arm)) $emptyProj (Join-Registry @($arm)) ('{"version":0,"projects":[{"name":"swimcoach","approved":"2026-11-30"}]}' + "`n") $addTags
$emptyPretty = $bom + "{`r`n  `"version`": 0,`r`n  `"projects`": [ ]`r`n}`r`n"
$emptyPrettyWant = $bom + "{`r`n  `"version`": 0,`r`n  `"projects`": [{`"name`":`"swimcoach`",`"approved`":`"2026-11-30`"} ]`r`n}`r`n"
Test-Done 'add-to-an-empty-list-with-whitespace' (Join-Registry @($box, $arm)) $emptyPretty (Join-Registry @($arm)) $emptyPrettyWant @{ projects = 'S2b-rewrite-the-list, S3-skip-the-add'; copy = 'S3-skip-the-add'; names = 'S3-skip-the-add' }
Test-Done 'add-to-a-list-with-entries' (Join-Registry @($box, $arm)) (Join-Projects @($pa, $pb)) (Join-Registry @($arm)) ((Join-Projects @($pa, $pb)).Replace($pb + ']', $pb + $addedEntry + ']')) $addTags

# --- swimcoach already in the list: the list is left byte for byte, and no copy of it is made --------------------
foreach ($pair in @(@('a-plain-entry', $swimArm), @('an-entry-that-lists-linux-arm64-among-others', $swimArmListed))) {
  $label = "swimcoach-already-listed-$($pair[0])"
  $projPlain = Join-Projects @($pa, $pair[1], $pb)
  $projPretty = & $prettyProj @($pa, $pair[1], $pb)
  foreach ($variant in @(@('compact', $projPlain), @('with-whitespace', $projPretty))) {
    $case = "$label-$($variant[0])"
    $h = New-PlantedHome $case (Join-Registry @($arm, $box)) $variant[1]
    $beforeProjects = Get-Bytes $h 'projects.json'
    $r = Invoke-Child $h $scriptPath
    Write-Report "$case exit-0 (plant S4-add-when-present)" ($r.Code -eq 0) 'the exit code was not 0'
    Write-Report "$case leaves-the-list-byte-for-byte" (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json')) 'projects.json changed though a swimcoach entry approving linux/arm64 was there'
    Write-Report "$case makes-no-list-copy (plant S4-add-when-present)" (-not (Test-Path -LiteralPath (Get-StatePath $h $projectsCopy))) 'projects.json.before-box was made'
    Write-Report "$case removes-the-record" (Test-SameBytes $utf8.GetBytes((Join-Registry @($arm))) (Get-Bytes $h 'hosts.json')) 'hosts.json is not the registry without the box record'
    # Ruling R3 of v1.0-T04: with an entry already there the output is ONE line, the Done line with the project part replaced.
    $oneLine = @($r.Output -split "`r?`n" | Where-Object { $_ -ne '' })
    Write-Report "$case says-the-fixed-words (plant S4-add-when-present)" (($oneLine.Count -eq 1) -and ($oneLine[0] -ceq 'Done. Host records before: 2. Host records after: 1. The agentbox record was removed: yes. Project entries: 3, unchanged; a swimcoach entry was already there. Saved copy: hosts.json.before-box.')) 'the output has no line that says the list was unchanged because a swimcoach entry was there'
  }
}

# --- A swimcoach entry that does not approve linux/arm64 is refused ------------------------------------------------------
Test-Refusal 'swimcoach-entry-without-linux-arm64' (Join-Registry @($box, $arm)) (Join-Projects @($pa, $swimWindowsOnly))

# --- A second run is refused, and changes nothing --------------------------------------------------------------------------
$h = New-PlantedHome 'second-run' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$r1 = Invoke-Child $h $scriptPath
$afterHosts = Get-Bytes $h 'hosts.json'
$afterProjects = Get-Bytes $h 'projects.json'
$copyHosts = Get-Bytes $h $hostsCopy
$copyProjects = Get-Bytes $h $projectsCopy
$r2 = Invoke-Child $h $scriptPath
Write-Report 'second-run-exit-4' (($r1.Code -eq 0) -and ($r2.Code -eq 4)) 'the second run did not exit 4'
Write-Report 'second-run-names-the-copy (plant S1-no-second-run-check)' ($r2.Output -clike '*Refused: hosts.json.before-box already exists. Nothing written.*') 'the second run did not refuse because the saved copy of hosts.json exists'
Write-Report 'second-run-changes-nothing' ((Test-SameBytes $afterHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $afterProjects (Get-Bytes $h 'projects.json')) -and (Test-SameBytes $copyHosts (Get-Bytes $h $hostsCopy)) -and (Test-SameBytes $copyProjects (Get-Bytes $h $projectsCopy))) 'a file changed in the second run'

# Each copy alone makes a second run refused, whatever the other holds.
Test-Refusal 'hosts-copy-exists' (Join-Registry @($box, $arm)) (Join-Projects @($pa)) @{ HostsCopy = $true } 'S1-no-second-run-check' 'hosts.json.before-box already exists'
Test-Refusal 'projects-copy-exists' (Join-Registry @($box, $arm)) (Join-Projects @($pa)) @{ ProjectsCopy = $true } 'S1-no-second-run-check' 'projects.json.before-box already exists'

# --- The files the run needs: each is a refusal that makes nothing --------------------------------------------------
Test-Refusal 'hosts-missing' $null (Join-Projects @($pa))
$h = $script:lastHome
Write-Report 'hosts-missing-makes-no-registry' (-not (Test-Path -LiteralPath (Get-StatePath $h 'hosts.json'))) 'hosts.json was made'
Test-Refusal 'projects-missing' (Join-Registry @($box, $arm)) $null @{} 'S7-create-a-missing-list'
$h = $script:lastHome
Write-Report 'projects-missing-makes-no-list (plant S7-create-a-missing-list)' (-not (Test-Path -LiteralPath (Get-StatePath $h 'projects.json'))) 'projects.json was made'
Test-Refusal 'hosts-is-a-folder' $null (Join-Projects @($pa)) @{ HostsFolder = $true }
Test-Refusal 'projects-is-a-folder' (Join-Registry @($box, $arm)) $null @{ ProjectsFolder = $true }
Test-Refusal 'lock-cannot-be-opened' (Join-Registry @($box, $arm)) (Join-Projects @($pa)) @{ LockFolder = $true }

# --- A hosts.json that is not valid -------------------------------------------------------------------------------------------
$projOk = Join-Projects @($pa)
$bad = [ordered]@{
  'hosts-not-json'                = "this is not json`n"
  'hosts-wrong-version'           = (Join-Registry @($box, $arm)).Replace('"version":0', '"version":1')
  'hosts-unknown-member'          = Join-Registry @($box, $arm.Replace('"state":"ready"', '"state":"ready","extra":"x"'))
  'hosts-null-member'             = Join-Registry @($box, $arm.Replace('"instance_id":"i-0fedcba987654321a"', '"instance_id":null'))
  'hosts-repeated-member'         = Join-Registry @($box, $arm.Replace('"state":"ready"', '"state":"ready","state":"failed"'))
  'hosts-two-records-one-key'     = Join-Registry @($box, $arm, $arm.Replace('"state":"ready"', '"state":"failed"'))
  'hosts-bad-time'                = Join-Registry @($box, $arm.Replace('2026-11-27T09:00:00Z', '2026-02-30T09:00:00Z'))
  'hosts-stack-of-another-project' = Join-Registry @($box, $arm.Replace('agentspace-host-plantedalpha', 'agentspace-host-plantedgamma'))
  'hosts-agentbox-of-another-project' = Join-Registry @($box.Replace('"project":"swimcoach"', '"project":"plantedgamma"'), $arm)
  'hosts-agentbox-of-another-platform' = Join-Registry @($box.Replace('"project":"swimcoach"', '"project":"swimcoach","platform":"linux/amd64"'), $arm)
  'hosts-two-agentbox-records'    = Join-Registry @($box, $arm.Replace('"stack":"agentspace-host-plantedalpha"', '"stack":"agentbox"'))
}
foreach ($k in $bad.Keys) { Test-Refusal $k $bad[$k] $projOk }
# Bytes that are not UTF-8.
$h = New-PlantedHome 'hosts-not-utf8' $null $projOk
Set-PlantBytes $h 'hosts.json' ([byte[]](0x7B, 0xFF, 0xFE, 0x7D, 0x0A))
$before = Get-Bytes $h 'hosts.json'
$r = Invoke-Child $h $scriptPath
Write-Report 'hosts-not-utf8-exit-4' ($r.Code -eq 4) 'the exit code was not 4'
Write-Report 'hosts-not-utf8-writes-nothing' ((Test-SameBytes $before (Get-Bytes $h 'hosts.json')) -and (Test-Names $h @('hosts.json', 'projects.json'))) 'a file changed or a file was made'
# No agentbox record at all: a valid registry that holds none is refused (check 8).
Test-Refusal 'hosts-has-no-agentbox-record' (Join-Registry @($arm, $amd)) $projOk

# --- A projects.json that is not valid ------------------------------------------------------------------------------------------
$hostsOk = Join-Registry @($box, $arm)
$badProjects = [ordered]@{
  'projects-not-json'           = "this is not json`n"
  'projects-wrong-version'      = (Join-Projects @($pa)).Replace('"version":0', '"version":1')
  'projects-repeated-name'      = Join-Projects @($pa, $pa)
  'projects-date-not-a-real-day' = Join-Projects @($pa.Replace('2026-11-20', '2026-02-30'))
  'projects-empty-platforms'    = Join-Projects @($pa.Replace('"approved":"2026-11-20"', '"approved":"2026-11-20","platforms":[]'))
  'projects-repeated-platform'  = Join-Projects @($pb.Replace('{"platform":"linux/amd64","approved":"2026-11-27"}', '{"platform":"linux/arm64","approved":"2026-11-27"}'))
  'projects-extra-member'       = Join-Projects @($pa.Replace('}', ',"extra":1}'))
  'projects-uppercase-name'     = Join-Projects @($pa.Replace('plantedalpha', 'Plantedalpha'))
}
foreach ($k in $badProjects.Keys) { Test-Refusal $k $hostsOk $badProjects[$k] }

# --- A held hosts.lock: waits its 30 seconds, then refuses --------------------------------------------------------------------
$h = New-PlantedHome 'hosts-lock-held' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$beforeHosts = Get-Bytes $h 'hosts.json'
$beforeProjects = Get-Bytes $h 'projects.json'
$held = [IO.File]::Open((Get-StatePath $h 'hosts.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
$clock = [Diagnostics.Stopwatch]::StartNew()
try { $r = Invoke-Child $h $scriptPath }
finally { $held.Dispose() }
$waited = $clock.Elapsed.TotalSeconds
Write-Report 'hosts-lock-held-exit-4' ($r.Code -eq 4) 'the exit code was not 4'
Write-Report 'hosts-lock-held-waits-about-30-seconds' ($waited -ge 25) 'the run did not wait for the lock'
Write-Report 'hosts-lock-held-writes-nothing' ((Test-SameBytes $beforeHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json')) -and (Test-Names $h @('hosts.json', 'projects.json', 'hosts.lock') $false)) 'a file changed or a file was made'

# --- A held provision.lock of swimcoach's host: refused at once, with no sharing and no wait ---------------------------
$h = New-PlantedHome 'provision-lock-held' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$provDir = Join-Path (Get-StatePath $h 'hosts') 'swimcoach'
[void](New-Item -ItemType Directory -Force -Path $provDir)
$beforeHosts = Get-Bytes $h 'hosts.json'
$beforeProjects = Get-Bytes $h 'projects.json'
$heldProv = [IO.File]::Open((Join-Path $provDir 'provision.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
$clock = [Diagnostics.Stopwatch]::StartNew()
try { $r = Invoke-Child $h $scriptPath }
finally { $heldProv.Dispose() }
$prov = $clock.Elapsed.TotalSeconds
Write-Report 'provision-lock-held-exit-4 (plant S9-skip-provision-lock)' ($r.Code -eq 4) 'the exit code was not 4'
Write-Report 'provision-lock-held-writes-nothing (plant S9-skip-provision-lock)' ((Test-SameBytes $beforeHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json')) -and (-not (Test-Path -LiteralPath (Get-StatePath $h $hostsCopy))) -and (-not (Test-Path -LiteralPath (Get-StatePath $h $projectsCopy)))) 'a file changed or a copy was made'
Write-Report 'provision-lock-held-does-not-wait' ($prov -lt 25) 'the run waited for the provision lock'
# A provision.lock that exists and is free is no refusal: the run is done, and the lock file is left as it was.
$h = New-PlantedHome 'provision-lock-free' (Join-Registry @($box, $arm)) (Join-Projects @($pa))
$provDir = Join-Path (Get-StatePath $h 'hosts') 'swimcoach'
[void](New-Item -ItemType Directory -Force -Path $provDir)
[IO.File]::WriteAllBytes((Join-Path $provDir 'provision.lock'), [byte[]]@())
$r = Invoke-Child $h $scriptPath
Write-Report 'provision-lock-free-exit-0' (($r.Code -eq 0) -and (Test-Path -LiteralPath (Join-Path $provDir 'provision.lock'))) 'the exit code was not 0, or the lock file is gone'

# --- ~/.ssh: known_hosts and config are byte for byte the same, and nothing is made beside them ------------------------
$h = New-PlantedHome 'ssh-untouched' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$sshDir = Join-Path $h '.ssh'
[void](New-Item -ItemType Directory -Force -Path $sshDir)
$kh = $utf8.GetBytes("planted-known-hosts-line`n")
$cfg = $utf8.GetBytes("Include agentspace.d/*`n")
[IO.File]::WriteAllBytes((Join-Path $sshDir 'known_hosts'), $kh)
[IO.File]::WriteAllBytes((Join-Path $sshDir 'config'), $cfg)
$r = Invoke-Child $h $scriptPath
Write-Report 'ssh-folder-is-untouched (plant S5-touch-ssh)' (($r.Code -eq 0) -and (Test-SameBytes $kh ([IO.File]::ReadAllBytes((Join-Path $sshDir 'known_hosts')))) -and (Test-SameBytes $cfg ([IO.File]::ReadAllBytes((Join-Path $sshDir 'config')))) -and ((@(Get-ChildItem -Force -Name -LiteralPath $sshDir | Sort-Object) -join ',') -ceq 'config,known_hosts')) 'known_hosts or config changed, or a file was made in the ssh folder'
Write-Report 'no-other-folder-is-made' ((@(Get-ChildItem -Force -Name -LiteralPath $h | Sort-Object) -join ',') -ceq ((@('.agentspace', '.ssh', 'AppData', 'tmp') | Sort-Object) -join ',')) 'a folder or file was made in the home beside the planted ones'

# --- A read-back that fails, planted in a copy of the script: both files are put back byte for byte ---------------------
# The plant makes the script write one byte more than it planned to hosts.json; the read-back MUST see it.
$src = if (Test-Path -LiteralPath $scriptPath) { [IO.File]::ReadAllText($scriptPath) } else { '' }
$needle = '$plantReadBack = $false #READBACK-PLANT'
$hasNeedle = $src.Contains($needle)
# Ruling R3 (a) of v1.0-T04: the shipped script holds the marker as an inert literal, once, byte for byte, and never
# set to true. The plant below flips a copy in the case's throwaway home and never the file Terry runs.
Write-Report 'shipped-script-holds-the-readback-marker-inert' (([regex]::Matches($src, '(?m)^\s*' + [regex]::Escape($needle) + '\s*$').Count -eq 1) -and ([regex]::Matches($src, '(?m)^\s*\$plantReadBack = \$true').Count -eq 0)) 'the script does not hold the assignment on one line of its own, set to false, or holds a line that sets it to true'
$h = New-PlantedHome 'readback-failure' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$plantedScript = Join-Path $h 'planted-readback.ps1'
$beforeHosts = Get-Bytes $h 'hosts.json'
$beforeProjects = Get-Bytes $h 'projects.json'
# Ruling R5 of v1.0-T04: the saved copies are kept as the evidence after a failed read-back, and the exit-5 output is
# ONE line that says, in fixed words, which copies the files were put back to and that a rerun needs them removed.
$checksLine = 'Check failed (hosts.json as planned: no, one record fewer: yes, no agentbox record: yes, other records unchanged and in order: yes, projects.json as planned: yes, swimcoach''s entry as meant: yes, other entries unchanged and in order: yes). The saved copies were put back: yes.'
$wantAdded = "$checksLine Both files were put back to the saved copies, hosts.json.before-box and projects.json.before-box. Those two copies are kept, and a rerun is refused until both are removed."
$wantPresent = "$checksLine Both files were put back: hosts.json to the saved copy, hosts.json.before-box, and projects.json, which the run did not change, to its own bytes. That copy is kept, and a rerun is refused until it is removed."
function Test-OneLine([string]$Output, [string]$Want) {
  $lines = @($Output -split "`r?`n" | Where-Object { $_ -ne '' })
  ($lines.Count -eq 1) -and ($lines[0] -ceq $Want)
}
if (-not $hasNeedle) {
  foreach ($n in @('exit-5', 'puts-both-files-back (plant S6-no-restore)', 'says-the-copies-were-put-back (plant S6-no-restore)', 'keeps-both-saved-copies (plant S3-skip-the-add)', 'output-is-the-fixed-line (plants S3-skip-the-add, S6-no-restore)', 'swimcoach-listed-exit-5', 'swimcoach-listed-keeps-the-hosts-copy-alone (plant S4-add-when-present)', 'swimcoach-listed-output-is-the-fixed-line (plants S4-add-when-present, S6-no-restore)')) { Write-Report "readback-failure-$n" $false 'the script has no marker line the test can use to plant a failed read-back' }
}
else {
  [IO.File]::WriteAllText($plantedScript, $src.Replace($needle, '$plantReadBack = $true #READBACK-PLANT'), $utf8)
  $r = Invoke-Child $h $plantedScript
  Write-Report 'readback-failure-exit-5' ($r.Code -eq 5) 'the exit code was not 5'
  Write-Report 'readback-failure-puts-both-files-back (plant S6-no-restore)' ((Test-SameBytes $beforeHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json'))) 'hosts.json or projects.json is not the original after the failed read-back'
  Write-Report 'readback-failure-says-the-copies-were-put-back (plant S6-no-restore)' ($r.Output -cmatch 'The saved copies were put back: yes') 'the output does not say the saved copies were put back'
  Write-Report 'readback-failure-keeps-both-saved-copies (plant S3-skip-the-add)' ((Test-SameBytes $beforeHosts (Get-Bytes $h $hostsCopy)) -and (Test-SameBytes $beforeProjects (Get-Bytes $h $projectsCopy))) 'a saved copy is missing or is not the original after the failed read-back'
  Write-Report 'readback-failure-output-is-the-fixed-line (plants S3-skip-the-add, S6-no-restore)' (Test-OneLine $r.Output $wantAdded) 'the output is not the one Check failed line that names both saved copies and says a rerun needs them removed'

  # The same with swimcoach already listed: projects.json had no change and no copy, and the words say so.
  $h = New-PlantedHome 'readback-failure-swimcoach-listed' (Join-Registry @($arm, $box)) (Join-Projects @($pa, $swimArm))
  $plantedListed = Join-Path $h 'planted-readback.ps1'
  [IO.File]::WriteAllText($plantedListed, $src.Replace($needle, '$plantReadBack = $true #READBACK-PLANT'), $utf8)
  $beforeHosts = Get-Bytes $h 'hosts.json'
  $r = Invoke-Child $h $plantedListed
  Write-Report 'readback-failure-swimcoach-listed-exit-5' ($r.Code -eq 5) 'the exit code was not 5'
  Write-Report 'readback-failure-swimcoach-listed-keeps-the-hosts-copy-alone (plant S4-add-when-present)' ((Test-SameBytes $beforeHosts (Get-Bytes $h $hostsCopy)) -and -not (Test-Path -LiteralPath (Get-StatePath $h $projectsCopy))) 'hosts.json.before-box is missing or differs, or projects.json.before-box was made'
  Write-Report 'readback-failure-swimcoach-listed-output-is-the-fixed-line (plants S4-add-when-present, S6-no-restore)' (Test-OneLine $r.Output $wantPresent) 'the output is not the one Check failed line that names the hosts copy alone and says a rerun needs it removed'
}

# --- A temporary file that cannot be written, before any rename: a refusal, exit 4, nothing written ----------------------
# Planted in a copy of the script in the case's throwaway home: the first write of a <name>.<hex>.tmp fails, which is
# before the run has renamed anything over a file, so it MUST be refused as nothing written (exit 4, not 5), with no
# saved copy and no temporary file left.
$tempNeedle = "  Write-NewFile `$temp `$Bytes`n"
$srcLf = $src.Replace("`r`n", "`n")
$h = New-PlantedHome 'temp-write-fails' (Join-Registry @($box, $arm, $amd)) (Join-Projects @($pa))
$beforeHosts = Get-Bytes $h 'hosts.json'
$beforeProjects = Get-Bytes $h 'projects.json'
if (([regex]::Matches($srcLf, [regex]::Escape($tempNeedle))).Count -ne 1) {
  foreach ($n in @('exit-4', 'says-refused-and-nothing-written', 'writes-nothing')) { Write-Report "temp-write-fails-$n" $false 'the script has no one line that writes the temporary file, for the test to plant a failure in' }
}
else {
  $tempPlanted = Join-Path $h 'planted-temp-write.ps1'
  [IO.File]::WriteAllText($tempPlanted, $srcLf.Replace($tempNeedle, "  throw [IO.IOException]::new('planted')`n"), $utf8)
  $r = Invoke-Child $h $tempPlanted
  Write-Report 'temp-write-fails-exit-4' ($r.Code -eq 4) 'the exit code was not 4'
  Write-Report 'temp-write-fails-says-refused-and-nothing-written' ($r.Output -cmatch '(?m)^Refused: [^\r\n]+\. Nothing written\.\s*$') 'the output has no Refused line that ends Nothing written'
  Write-Report 'temp-write-fails-writes-nothing' ((Test-SameBytes $beforeHosts (Get-Bytes $h 'hosts.json')) -and (Test-SameBytes $beforeProjects (Get-Bytes $h 'projects.json')) -and (Test-Names $h @('hosts.json', 'projects.json'))) 'a file changed, or a saved copy or a temporary file was left'
}

# --- Nothing a run prints holds a planted value, a path or the user's name -----------------------------------------------
$all = $script:outputs -join "`n"
$leaks = 0
foreach ($v in $plantedValues) { if ($all.Contains($v)) { $leaks++ } }
foreach ($p in @($homesRoot, $root, $startProfile, $startHome, (Split-Path -Leaf $startProfile))) { if ($p -ne '' -and $all.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $leaks++ } }
Write-Report 'output-holds-no-planted-value-or-path (plant S8-print-a-project-name)' ($leaks -eq 0 -and $all.Length -gt 0) 'a run printed a planted value, a path or the user name, or printed nothing'

$total = $script:passed + $script:failed
Write-Output "Cases: $total. Passed: $($script:passed). Failed: $($script:failed)."
if ($script:failed -eq 0) { exit 0 }
exit 1
