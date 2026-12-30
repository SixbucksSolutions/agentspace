# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check that a pending lease says what stands in the way, and who tries again, and when a try is due
# (E1.20-T01-S02, #0679; D252 A1 to A5; docs/lease-api.md, "Why a lease stays pending"; docs/driver.md, "Starting a
# provisioning run"). `get`, `get --wait` and `create --wait` write at most one warning line, as the command ends.
# The document, the state and the exit code do not change. Every `create` here names both a size and a platform.
#
# What it shows:
#   - A note of `stack-stuck` or of `no-network <region>`, of the last try and of an earlier one, with its exact line.
#     The last try's ends a wait at once, and an earlier try's does not. The region in the line is the note's.
#   - A `no-network` note with no region, or with one that is not of its form, gives no line.
#   - The lines of no room, of a step, of a machine that AWS could not start, of a refusal, of a disk and of a try
#     that could not be started, with what they say of who tries again.
#   - A try is due 1 minute after one whose own note says no-capacity, and 5 minutes after one otherwise. The check
#     shows it by whether a `get`, or a `create` for the project, starts the stand-in. The exact 59, 60, 299 and 300
#     seconds are the crate tests'.
#
# The exact lines are Get-ScWarning's (lease-setup-common.ps1). Each result's tag is in the form
# scripts\plant-verdict.ps1 reads: `(plant <id>)` for one it MUST fail under (conformance/lease-cli/plants), or
# `(no plant: <why>)`. The plants are in docs/conformance.md, "E1.20-T01-S02's cases and plants". A build before
# #0679 fails every result that expects a line of this story, and every result that expects a start 70 seconds after
# a try that found no room.
#
# Timing. A wait polls every 5 seconds and ends at its first poll past its bound, so a bound of 3 seconds lets it
# run to its second poll. A time 20 or 70 seconds ago is seeded just before the command that reads it.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a
# real run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what
# it is given and makes no host, or naming no file. Every write calls Assert-ConformancePath. A failure reason never
# quotes a value a stand-in captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-who-tries-again.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 3 minutes.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-setup-common.ps1')

$sec = 'lease-api.md#why-a-lease-stays-pending'
$due = 'driver.md#starting-a-provisioning-run'
$script:WtCreate = '--size', 'm', '--platform', $script:RrArm
$script:WtFull = 'no-capacity m9g.4xlarge us-east-2b'
$script:WtDisk = 'agentspace-git-repo'

# The host's run lock, held by the check, so that no run is started however long the case takes, and none by a build
# that makes a try due too soon. The cases of a line use it, so that only the cases of when a try is due show that.
function Open-WtRunLock($Lab) { [void](Open-PvLock -Lab $Lab -Path (Get-LpProvisionLock -Lab $Lab -Project $script:RrProject -Platform $script:RrArm)) }

# Adds to -Results what `get`, `get --wait` and, with -Create, `create --wait` print for the note that stands: the
# line of -Key, or none when -Key is empty. A wait ends at once when -Ends, and else runs to its bound. -Tag ends
# the name of the plain get's result, and -WaitTag those of the two waits.
function Add-WtRuns {
  param($Results, $Lab, $Lease, $StandIn, [string]$Say, [AllowEmptyString()][string]$Key, [switch]$Ends, [switch]$Create, [string]$Tag, [string]$WaitTag = '')
  if (-not $WaitTag) { $WaitTag = $Tag }
  $bound = if ($Ends) { $script:RrLong } else { 3 }
  $least = if ($Ends) { 0 } else { 4 }
  $under = if ($Ends) { 25 } else { 40 }
  $how = if ($Ends) { "ends at once, far before its bound of $bound seconds," } else { "runs to its bound of $bound seconds" }
  $line = if ($Key) { "the one line of '$Key'" } else { 'no line' }
  foreach ($command in @('get', 'get --wait') + @(if ($Create) { 'create --wait' })) {
    $want = if ($Key) { @{ Line = $(if ($command -ceq 'create --wait') { 'create' } else { 'get' }); Key = $Key } } else { @{} }
    $before = Get-LpSnapshot $Lab
    if ($command -ceq 'create --wait') {
      $run = Invoke-LpCreate -Lab $Lab -Project $script:RrProject -Extra ($script:WtCreate + '--wait') -StandIn $StandIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$bound }
      $p = Get-RrProblems -Run $run @want
      foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
    }
    else {
      $run = Invoke-RrGet $Lab $Lease['id'] $StandIn -Wait:($command -ceq 'get --wait') -Bound $bound
      $p = Get-RrProblems -Run $run -Id $Lease['id'] @want
      foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
    }
    if ($command -cne 'get') { Add-RrSeconds $p $run $least $under }
    $what = if ($command -ceq 'get') { 'get prints' } else { "$command $how and prints" }
    $Results["$Say, $what the lease pending, exit 0, with $line $(if ($command -ceq 'get') { $Tag } else { $WaitTag })"] = $p
  }
}

# ---- A stack that is stuck, and a region with no network ------------------------------------------------------------
foreach ($c in @(
    @{ Word = 'stack-stuck'; Get = '(plant ta1-stuck-as-found)'; Wait = '(plants ta1-stuck-as-found, ta2-stuck-wait-goes-on)' },
    @{ Word = 'no-network us-east-1'; Get = '(plants ta3-no-network-as-found, ta11-line-names-us-east-2)'; Wait = '(plants ta3-no-network-as-found, ta4-no-network-wait-goes-on, ta11-line-names-us-east-2)' },
    @{ Word = 'no-network eu-west-1'; Get = '(plants ta3-no-network-as-found, ta11-line-names-us-east-2)'; Wait = '(plants ta3-no-network-as-found, ta4-no-network-wait-goes-on, ta11-line-names-us-east-2)' })) {
  Use-PvLab -Name "A note of '$($c.Word)' ($sec; D252 A4, A7): With a pending lease on a ready host and no run due," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Open-WtRunLock $lab
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    Set-ScNote $lab $c.Word 30
    Add-WtRuns -Results $results -Lab $lab -Lease $lease -StandIn $standIn -Say 'written since last_attempt_at' -Key "note:$($c.Word)" -Ends -Create -Tag $c.Get -WaitTag $c.Wait
    Set-ScNote $lab $c.Word 600
    Add-WtRuns -Results $results -Lab $lab -Lease $lease -StandIn $standIn -Say 'older than last_attempt_at' -Key "old:$($c.Word)" -Create -Tag "(no plant: none made for an earlier try's line)"
    return $results
  }
}

foreach ($c in @(
    @{ Word = 'no-network'; Say = 'no region' },
    @{ Word = 'no-network US-EAST-1'; Say = 'a region in capitals' },
    @{ Word = 'no-network us_east_1'; Say = 'a region with a character no region has' },
    @{ Word = 'no-network us-east-1 now'; Say = 'a word after its region' })) {
  Use-PvLab -Name "A no-network note with $($c.Say) ($sec; D252 A4): With a pending lease on a ready host and no run due," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Open-WtRunLock $lab
    $results = [ordered]@{}
    Set-ScNote $lab $c.Word 30
    Add-WtRuns -Results $results -Lab $lab -Lease $lease -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -Say 'written since last_attempt_at' -Key '' -Tag '(no plant: none reads a note that is not of its form)'
    return $results
  }
}

# ---- The lines that say who tries again -----------------------------------------------------------------------------
foreach ($c in @(
    @{ Word = $script:WtFull; Say = 'no room'; Tag = '(plant ta5-no-room-every-5-minutes)' },
    @{ Word = 'deploy'; Say = 'a step'; Tag = '(plant ta6-later-names-nobody)' },
    @{ Word = 'start-failed Client.InternalError'; Say = 'a machine that AWS could not start'; Tag = '(plants ta6-later-names-nobody, ta12-start-failed-code-lost)' },
    @{ Word = 'refused'; Say = 'a refusal'; Ends = $true; Tag = '(plant ta13-ask-again-once-right)' })) {
  Use-PvLab -Name "A note of '$($c.Word)', of $($c.Say) ($sec; D252 A5): With a pending lease on a ready host and the host's run lock held," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Open-WtRunLock $lab
    $results = [ordered]@{}
    Set-ScNote $lab $c.Word 30
    Add-WtRuns -Results $results -Lab $lab -Lease $lease -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -Say 'written since last_attempt_at' -Key "note:$($c.Word)" -Ends:([bool]$c.Ends) -Create -Tag $c.Tag
    return $results
  }
}

foreach ($c in @(
    @{ Word = 'disk'; Say = 'a disk failed'; Tag = '(plant ta6-later-names-nobody)'; Why = "the last try at setting it up could not make or mount disk '$($script:WtDisk)'. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too." },
    @{ Word = 'disk-changing'; Say = 'AWS will not change a disk yet'; Ends = $true; Tag = '(plant ta14-ask-again-later)'; Why = "AWS is still making its last change of disk '$($script:WtDisk)', which can take hours, so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself." })) {
  Use-PvLab -Name "A note that $($c.Say) ($sec; D252 A5): With a pending lease that asks for $($script:WtDisk) and no run due," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Open-WtRunLock $lab
    $lease['disks'] = @([ordered]@{ name = $script:WtDisk; gib = 64 })
    # Made before the note: a lease is told of no try from before it was made.
    $lease['created_at'] = (Get-LpTime -900)
    Set-LpLeases -Lab $lab -Records @($lease)
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text "$(Get-PvAgo 30) This host's disks failed: $($script:WtDisk) $($c.Word).`n"
    $line = "agentspace lease get: warning: The lease's host is not ready: $($c.Why)"
    $bound = if ($c.Ends) { $script:RrLong } else { 3 }
    $results = [ordered]@{}
    foreach ($wait in $false, $true) {
      $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait:$wait -Bound $bound
      $p = Get-RrProblems -Run $run -Id $lease['id'] -Line ''
      # Get-RrProblems expects an empty stderr for no line, and the disk's line is not Get-ScWarning's.
      [void]$p.RemoveAll([Predicate[string]] { param($x) $x.StartsWith('Stderr is not empty') })
      if (($run.Stderr -replace "`r`n", "`n") -cne "$line`n") { $p.Add("Stderr is not exactly the disk's one line: $($run.Stderr.Length) characters, not $($line.Length + 1)") }
      if ($wait) { if ($c.Ends) { Add-RrSeconds $p $run 0 25 } else { Add-RrSeconds $p $run 4 40 } }
      $how = if ($c.Ends) { "ends at once, far before its bound of $bound seconds," } else { "runs to its bound of $bound seconds" }
      $what = if ($wait) { "get --wait $how and prints" } else { 'get prints' }
      $results["$what the lease pending, exit 0, with the disk's one line $($c.Tag)"] = $p
    }
    return $results
  }
}

Use-PvLab -Name "A try that could not be started ($sec; D252 A5): With a run due and AGENTSPACE_PROVISION_CMD naming no file," -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  $missing = @{ Path = (Join-Path $lab.Root 'standins\no-such-file\provision.cmd') }
  $results = [ordered]@{}
  foreach ($wait in $false, $true) {
    $run = Invoke-RrGet $lab $lease['id'] $missing -Wait:$wait -Bound 3
    $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'not-started'
    if ($wait) { Add-RrSeconds $p $run 4 40 }
    $what = if ($wait) { 'get --wait runs to its bound of 3 seconds and prints' } else { 'get prints' }
    $results["$what the lease pending, exit 0, with its one line (plant ta6-later-names-nobody)"] = $p
  }
  return $results
}

# ---- When a try is due ----------------------------------------------------------------------------------------------
# One home a case: the record ready, with last_attempt_at -Attempt seconds ago and no success, and the note, when
# -Word names one, -NoteAgo seconds ago. The one command either starts the stand-in once or does not start it.
function Invoke-WtDue {
  param([ValidateSet('get', 'create')][string]$Command = 'get', [int]$Attempt, [AllowEmptyString()][string]$Word = '', [int]$NoteAgo = 30, [switch]$Starts, [string]$Say, [string]$Tag)
  $outcome = if ($Starts) { 'starts the run once' } else { 'starts no run' }
  Use-PvLab -Name "When a try is due ($due; D252 A1): With $Say, last_attempt_at $Attempt seconds ago, a $Command $outcome $Tag" -Body {
    param($lab)
    $state = if ($Command -ceq 'get') { 'pending' } else { 'none' }
    $lease = Initialize-RrHome -Lab $lab -State $state -LastAttemptAt (Get-PvAgo $Attempt)
    if ($Word) { Set-ScNote $lab $Word $NoteAgo }
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $run = if ($Command -ceq 'get') { Invoke-RrGet $lab $lease['id'] $standIn }
    else { Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra $script:WtCreate -StandIn $standIn }
    $p = [System.Collections.Generic.List[string]]::new()
    if ($run.ExitCode -ne 0) { $p.Add("Exit $($run.ExitCode), not 0") }
    if ($run.Json -isnot [hashtable] -or $run.Json['state'] -cne 'pending') { $p.Add('Stdout is not a pending lease') }
    $seen = if ($Starts) { Get-LpStartedOnceProblems -StandIn $standIn -Project $script:RrProject -Platform $script:RrArm }
    else { Get-PvNoStartProblems -StandIn $standIn }
    foreach ($x in $seen) { $p.Add($x) }
    return , $p
  }
}

$notDue = '(no plant: none makes a run due this early)'
Invoke-WtDue -Attempt 20 -NoteAgo 10 -Word $script:WtFull -Say 'a no-capacity note of that try' -Tag $notDue
Invoke-WtDue -Attempt 70 -Word $script:WtFull -Starts -Say 'a no-capacity note of that try' -Tag '(plant ta7-no-room-waits-5-minutes)'
Invoke-WtDue -Attempt 70 -Word 'deploy' -Say 'a deploy note of that try' -Tag '(plant ta8-every-failure-one-minute)'
Invoke-WtDue -Attempt 270 -Word 'deploy' -Say 'a deploy note of that try' -Tag '(plant ta8-every-failure-one-minute)'
Invoke-WtDue -Attempt 310 -Word 'deploy' -Starts -Say 'a deploy note of that try' -Tag '(no plant: 5 minutes are up under every plant)'
Invoke-WtDue -Attempt 70 -Word $script:WtFull -NoteAgo 100 -Say 'a no-capacity note older than that try' -Tag '(plant ta9-older-note-counts)'
Invoke-WtDue -Attempt 70 -Say 'no note' -Tag '(no plant: none made for a missing note)'
Invoke-WtDue -Command 'create' -Attempt 20 -NoteAgo 10 -Word $script:WtFull -Say 'a no-capacity note of that try' -Tag $notDue
Invoke-WtDue -Command 'create' -Attempt 70 -Word $script:WtFull -Starts -Say 'a no-capacity note of that try' -Tag '(plant ta7-no-room-waits-5-minutes)'

Exit-ConformanceRun
