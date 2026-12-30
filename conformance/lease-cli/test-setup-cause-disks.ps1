# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what the lease CLI says of a pending lease whose host's refused note says that disks failed
# (E1.16-T02-S02, #0609; D217 K3, K6, D219; docs/lease-api.md, "Why a lease stays pending"; docs/state.md, "The
# provisioning run's refused note"; docs/driver.md, check_setup). `get`, `get --wait` and `create --wait` write at
# most one warning line, as the command ends. The document, the state and the exit code do not change.
#
# What it shows: each word, of the last try and of an earlier one, with its exact line; that a change AWS will not
# take yet (`disk-changing`, `disk-limit`) ends a wait at once and `disk`, and an earlier try, do not; that a
# lease is told of its own disks alone, and of no try from before it was made; which one of two faults is told; a lease on windows/amd64, whose disks are
# letters; and that a note with a name or a word that is none is read as no note.
#
# Each result's tag is in the form scripts\plant-verdict.ps1 reads: `(plant <id>)` for one it MUST fail under
# (conformance/lease-cli/plants), or `(no plant: <why>)`. The plants are in docs/conformance.md,
# "E1.16-T02-S02's cases and plants".
#
# Timing. A wait polls every 5 seconds and ends at its first poll past its bound, so a bound of 3 seconds lets it
# run to its second poll.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a
# real run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what
# it is given and makes no host. Every write calls Assert-ConformancePath. A failure reason never quotes a value a
# stand-in captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-setup-cause-disks.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-setup-common.ps1')

$sec = 'lease-api.md#why-a-lease-stays-pending'
$repo = 'agentspace-git-repo'
$prefix = 'agentspace lease {0}: warning: The lease''s host is not ready: '
$tagLimit = ' (plant ld5-limit-wait-goes-on)'
$tagOthers = ' (plant ld6-told-of-others-disk)'
$none = ' (no plant: none made for this)'

# The one warning line of -Command for a disk, word for word (lease-api.md, Why a lease stays pending).
function Get-SdWarning([string]$Command, [string]$Kind, [string]$Name) {
  $rest = switch -CaseSensitive ($Kind) {
    'disk' { "the last try at setting it up could not make or mount disk '$Name'. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too." }
    'disk-changing' { "AWS is still making its last change of disk '$Name', which can take hours, so it does not have what the lease asks yet. The lease stays pending: ask again later with agentspace lease get <id> --wait." }
    'disk-limit' { "AWS allows four changes of a disk in 24 hours, and disk '$Name' has had them, so it does not have what the lease asks yet. The lease stays pending: ask again later with agentspace lease get <id> --wait." }
    'old' { "an earlier try at setting it up could not give it disk '$Name', and a new try has begun since. The lease stays pending." }
  }
  ($prefix -f $Command) + $rest
}

# The note of disks that failed: `<time> This host's disks failed: <name> <word>[, <name> <word>]...` and a
# period, written -Ago seconds ago.
function Set-SdNote($Lab, [string]$Faults, [int]$Ago) { Write-PvText -Lab $Lab -Path (Get-RrNotePath $Lab) -Text "$(Get-PvAgo $Ago) This host's disks failed: $Faults.`n" }

# The project's host record, ready, with last_attempt_at a minute ago so that no run is due, and one pending lease
# that asks for -Disks, on -Platform, made before every note here. No lease holds the host.
function Initialize-SdHome($Lab, [string[]]$Disks, [string]$Platform = 'linux/arm64') {
  $size = $script:LpPlatform[$Platform].Default
  $record = New-LpHostRecord -Project $script:RrProject -Platform $Platform -InstanceType $script:LpPlatform[$Platform].Type[$size] -LastAttemptAt (Get-PvAgo 60)
  [void](Set-LpHosts -Lab $Lab -Records @($record))
  $id = [guid]::NewGuid().ToString('D').ToLowerInvariant()
  $r = [ordered]@{ id = $id; project = $script:RrProject; state = 'pending'; platform = $Platform; profile = $script:LpPlatform[$Platform].Profile; size = $size }
  if ($Disks.Count) { $r['disks'] = @($Disks | ForEach-Object { [ordered]@{ name = $_; gib = 64 } }) }
  $r['ttl_seconds'] = 3600; $r['created_at'] = (Get-LpTime -900); $r['driver'] = $script:LpDriver
  Set-LpLeases -Lab $Lab -Records @($r)
  return $r
}
# The notes are in the host's own folder, which on windows/amd64 is another.
function Set-SdWindowsNote($Lab, [string]$Faults, [int]$Ago) {
  Write-PvText -Lab $Lab -Path (Join-Path (Get-PvHostFolder $Lab "$($script:RrProject).windows-amd64") 'run-refused') -Text "$(Get-PvAgo $Ago) This host's disks failed: $Faults.`n"
}

# The problems of a run that printed the pending lease $Id with exit 0 and on stderr exactly $Line, or nothing.
function Get-SdProblems($Run, [string]$Id, [AllowEmptyString()][string]$Line) {
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.ExitCode -ne 0) { $p.Add("Exit $($Run.ExitCode), not 0") }
  if ($Run.Json -isnot [hashtable]) { $p.Add('Stdout is not a lease document') }
  else {
    if ($Id -and $Run.Json['id'] -cne $Id) { $p.Add('Another lease was printed') }
    if ($Run.Json['state'] -cne 'pending') { $p.Add("The lease's state is not pending") }
    foreach ($k in 'reasons', 'expires_at', 'ssh') { if ($Run.Json.ContainsKey($k)) { $p.Add("The pending lease's document holds $k") } }
  }
  $want = if ($Line) { "$Line`n" } else { '' }
  $got = $Run.Stderr -replace "`r`n", "`n"
  if ($got -cne $want) {
    $p.Add($(if ($Line) { "Stderr is not exactly the one line: it is '$(ConvertTo-ConformanceMasked $got.Trim())', not '$Line'" } else { "Stderr is not empty: '$(ConvertTo-ConformanceMasked $got.Trim())'" }))
  }
  return , $p
}
# A get and a get --wait of the lease: each prints -Line ('' for none); the wait ends at once when -Ends, and
# else runs to its bound.
function Add-SdRuns($Results, $Lab, $Lease, $StandIn, [string]$Say, [AllowEmptyString()][string]$Line, [bool]$Ends, [string]$Tag, [string]$EndTag = '') {
  if (-not $EndTag) { $EndTag = $Tag }
  foreach ($wait in $false, $true) {
    $before = Get-LpSnapshot $Lab
    $bound = if ($Ends) { $script:RrLong } else { 3 }
    $run = Invoke-RrGet $Lab $Lease['id'] $StandIn -Wait:$wait -Bound $bound
    $p = Get-SdProblems $run $Lease['id'] $Line
    if ($wait) { if ($Ends) { Add-RrSeconds $p $run 0 25 } else { Add-RrSeconds $p $run 4 40 } }
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
    $command = if (-not $wait) { 'get prints' } elseif ($Ends) { "get --wait ends at once, far before its bound of $bound seconds, and prints" } else { "get --wait runs to its bound of $bound seconds and prints" }
    $Results["$Say, $command the lease pending, exit 0, with $(if ($Line) { 'its one line' } else { 'no line' })$(if ($wait) { $EndTag } else { $Tag })"] = $p
  }
}

# ---- Each word, of the last try and of an earlier one ---------------------------------------------------------------
foreach ($word in 'disk', 'disk-changing', 'disk-limit') {
  Use-PvLab -Name "A note that says $repo $word ($sec; #0609): With a pending lease that asks for that disk and no run due," -Body {
    param($lab)
    $lease = Initialize-SdHome $lab @($repo)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    $ends = $word -cne 'disk'
    $endTag = if ($word -ceq 'disk-limit') { $tagLimit } else { $none }
    Set-SdNote $lab "$repo $word" 30
    Add-SdRuns $results $lab $lease $standIn 'written since last_attempt_at' (Get-SdWarning 'get' $word $repo) $ends $none $endTag
    Set-SdNote $lab "$repo $word" 600
    Add-SdRuns $results $lab $lease $standIn 'older than last_attempt_at' (Get-SdWarning 'get' 'old' $repo) $false $none
    # A lease made after the note was written: the try it is of has not seen that lease, which can ask for less.
    Set-SdNote $lab "$repo $word" 30
    $before = Get-LpSnapshot $lab
    $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--disk', "$($repo):64", '--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = '3' }
    $p = Get-SdProblems $run '' ''
    Add-RrSeconds $p $run 4 40
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
    $results["written before the lease was made, create --disk --wait runs to its bound of 3 seconds and prints its new lease pending, exit 0, with no line$none"] = $p
    return $results
  }
}

# ---- A lease is told of its own disks alone ------------------------------------------------------------------------
foreach ($case in @(
    @{ Say = 'a lease that asks for no disk'; Disks = @() },
    @{ Say = 'a lease that asks for another disk'; Disks = @('agentspace-build-cache') })) {
  Use-PvLab -Name "A note that says $repo disk-limit ($sec; #0609): With $($case.Say) and no run due," -Body {
    param($lab)
    $lease = Initialize-SdHome $lab $case.Disks
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    Set-SdNote $lab "$repo disk-limit" 30
    Add-SdRuns $results $lab $lease $standIn 'written since last_attempt_at' '' $false $tagOthers
    Set-SdNote $lab "$repo disk" 600
    Add-SdRuns $results $lab $lease $standIn 'with a disk note older than last_attempt_at' '' $false $tagOthers
    return $results
  }
}

# ---- Two faults in one note ----------------------------------------------------------------------------------------
$a = 'alpha-git-repo'; $b = 'beta-git-repo'
foreach ($case in @(
    @{ Faults = "$a disk, $b disk-changing"; Asks = @($a, $b); Kind = 'disk-changing'; Tell = $b; Say = 'a change under way is told over a failure'; Tag = $none },
    @{ Faults = "$a disk-changing, $b disk-limit"; Asks = @($a, $b); Kind = 'disk-limit'; Tell = $b; Say = 'the limit is told over a change under way'; Tag = $tagLimit },
    @{ Faults = "$b disk, $a disk"; Asks = @($a, $b); Kind = 'disk'; Tell = $b; Say = 'of two failures the first of the note is told'; Tag = $none },
    @{ Faults = "$a disk-limit, $b disk"; Asks = @($b); Kind = 'disk'; Tell = $b; Say = 'a lease of one disk is told of its own fault, not of the other''s limit'; Tag = $tagOthers })) {
  Use-PvLab -Name "A note that says '$($case.Faults)' ($sec; #0609): With a pending lease of $($case.Asks -join ' and '), $($case.Say):" -Body {
    param($lab)
    $lease = Initialize-SdHome $lab $case.Asks
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    Set-SdNote $lab $case.Faults 30
    # A plain get waits for nothing, so the plant of the wait is the wait's result's alone.
    $tag = if ($case.Tag -ceq $tagLimit) { $none } else { $case.Tag }
    Add-SdRuns $results $lab $lease $standIn 'written since last_attempt_at' (Get-SdWarning 'get' $case.Kind $case.Tell) ($case.Kind -cne 'disk') $tag $case.Tag
    return $results
  }
}

# ---- A Windows host's disks, which are letters ---------------------------------------------------------------------
Use-PvLab -Name "A note that says D disk-limit ($sec; #0609): With a pending windows/amd64 lease of D and no run due," -Body {
  param($lab)
  $lease = Initialize-SdHome $lab @('D') 'windows/amd64'
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  Set-SdWindowsNote $lab 'D disk-limit' 30
  Add-SdRuns $results $lab $lease $standIn 'written since last_attempt_at' (Get-SdWarning 'get' 'disk-limit' 'D') $true $none $tagLimit
  Set-SdWindowsNote $lab 'E disk-limit' 30
  Add-SdRuns $results $lab $lease $standIn 'with E in the note' '' $false $tagOthers
  return $results
}

# ---- A note that is none -------------------------------------------------------------------------------------------
foreach ($case in @(
    @{ Text = 'Agentspace-Git-Repo disk-limit'; Say = 'a name in capitals' },
    @{ Text = 'repo disk-limit'; Say = 'a name of one word' },
    @{ Text = 'H disk-limit'; Say = 'a letter past G' },
    @{ Text = "$repo disk-full"; Say = 'a word that is none' },
    @{ Text = "$repo disk-limit, "; Say = 'a comma with nothing after it' },
    @{ Text = "$repo disk-limit, Bad_Name disk"; Say = 'one good fault and one bad name' })) {
  Use-PvLab -Name "A disk note with $($case.Say) ($sec; #0609): With a pending lease of $repo and no run due," -Body {
    param($lab)
    $lease = Initialize-SdHome $lab @($repo)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    Set-SdNote $lab $case.Text 30
    Add-SdRuns $results $lab $lease $standIn 'written since last_attempt_at' '' $false $none
    return $results
  }
}

Exit-ConformanceRun
