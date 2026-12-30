# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what the lease CLI says of a pending lease whose host's setup AWS refused (E1.13-T01-S05,
# #0509; D195; docs/lease-api.md, Output; docs/driver.md). A provisioning run that ends on a refused command leaves
# the note `run-refused` in the host's folder (test-run-command-role.ps1 shows the writing). `get`, `get --wait` and
# `create --wait` then write one warning line for a lease that is still `pending`, and a `--wait` ends, when the note
# is not older than the host record's `last_attempt_at`. A tie counts. The note is ignored when either time is
# missing or cannot be read. A plain `get` reads the note before the driver checks the lease. A `--wait` reads it
# after that check at its first poll, and before it at every later one. The document, the state and the exit code do
# not change.
#
# A build before #0509 fails every result that expects the line. A build of the story MUST pass every result line.
#
# From #0529 the run leaves a note of every cause it fails for, each with its own sentence, and from #0532 the CLI
# says each one (docs/lease-api.md, Output; test-setup-cause-notes.ps1 holds the cases of every cause). A refusal's note
# older than `last_attempt_at` then has its own line and ends no wait, and so has a note of another cause, which ends
# none either, but for one of `stack-refused` (#0542), which ends a wait as a refusal's does
# (test-setup-cause-notes.ps1). A note of an unknown word and a `refused` one without its line feed say nothing, though their time
# counts.
#
# The plants each result names are in docs/conformance.md, "E1.13-T01-S05's cases and plants", and `sn10` to `sn12`
# in "E1.14-T01-S08's cases and plants". The `sn` patches are in conformance/operator/plants/patches.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a real
# run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is
# given and makes no host. Every write calls Assert-ConformancePath at the call, the background write of the note
# included. A failure reason never quotes a value the stand-in captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-run-refused-note.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 3 minutes (each wait that runs to its bound of 6 seconds returns at its first poll past it).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-setup-common.ps1')

$getSec = 'lease-api.md#agentspace-lease-get'
$createSec = 'lease-api.md#agentspace-lease-create'

# ---- A plain get ---------------------------------------------------------------------------------------------------
Use-PvLab -Name "get ($getSec; D195): With a pending lease on a ready host, no run due and a run-refused note written since last_attempt_at, get prints the lease pending, exit 0, with the one warning line, and changes no lease record (plant rc27-get-says-nothing)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab (Get-PvAgo 30)
  $before = Get-LpSnapshot $lab
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get'
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
  return , $p
}
Use-PvLab -Name "get ($getSec; D195): A note older than the record's last_attempt_at, left by a run before the one now under way, gives the line of an earlier try, not a refusal's of this one (plant rc28-note-time-ignored)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab (Get-PvAgo 600)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'old:refused')
}
Use-PvLab -Name "get ($getSec; D195): A note whose time equals last_attempt_at counts (plant rc29-tie-is-older)" -Body {
  param($lab)
  $time = Get-PvAgo 60
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt $time
  Set-RrNote $lab $time
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run -Id $lease['id'] -Line 'get')
}
Use-PvLab -Name "get ($getSec; D195): A note that holds no time gives no line (plant rc30-missing-time-counts)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab ''
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run -Id $lease['id'])
}
Use-PvLab -Name "get ($getSec; D195): With a host record that has no last_attempt_at, a note gives no line (plant rc30-missing-time-counts)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt ''
  Set-RrNote $lab (Get-PvAgo 30)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'run')
  return , (Get-RrProblems -Run $run -Id $lease['id'])
}
Use-PvLab -Name "get ($getSec; D195): A ready lease gets no line, whatever note the host's folder holds (plant rc31-line-for-any-state)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -State 'ready'
  Set-RrNote $lab (Get-PvAgo 30)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run -Id $lease['id'] -State 'ready')
}
Use-PvLab -Name "get ($getSec; D195): With a run due, a plain get reads the note before the driver starts that run: it prints the line for the note of the last run and starts the next (plant rc32-get-reads-after-check)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  Set-RrNote $lab (Get-PvAgo 300)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-RrGet $lab $lease['id'] $standIn
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get'
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:RrProject -Platform $script:RrArm)) { $p.Add($x) }
  return , $p
}

# ---- get --wait ----------------------------------------------------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D195): With no run due and only a note older than last_attempt_at, the wait runs to its bound and prints the line of an earlier try (plant rc28-note-time-ignored)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab (Get-PvAgo 600)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire') -Wait
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'old:refused'
  Add-RrSeconds $p $run $script:RrShort 40
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D195): With a run due and the note of the last run beside it, the wait reads the note after the driver has started the new run, so the old note ends nothing: it runs to its bound and prints the line of an earlier try (plants rc28-note-time-ignored, rc33-wait-reads-before-check)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  Set-RrNote $lab (Get-PvAgo 300)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'old:refused'
  Add-RrSeconds $p $run $script:RrShort 40
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:RrProject -Platform $script:RrArm)) { $p.Add($x) }
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D195): A note that appears 3 seconds into the wait ends it within a poll or two, far before its bound of $($script:RrLong) seconds: the lease printed pending, exit 0, with the one line, and not released (plant rc34-wait-goes-on)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $before = Get-LpSnapshot $lab
  $job = Start-RrNoteWrite -Lab $lab -DelaySeconds 3
  $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get'
  foreach ($x in (Get-RrJobProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 3 25
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
  return , $p
}
# The run holds provision.lock at the first poll, so that poll starts none. The note is written and the lock let go
# during the wait: a run is then due, and the next check starts one, which makes the note old. The note is timed a
# few seconds before it is written, so that it is never of the same second as that new run.
Use-PvLab -Name "get --wait ($getSec; D195): A run begun 6 minutes ago, still going at the wait's first poll and then refused, ends the wait when its note appears, though that same poll's check starts a new run (plants rc34-wait-goes-on, rc40-wait-reads-after-check)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 360)
  $held = Open-PvLock -Lab $lab -Path (Get-LpProvisionLock -Lab $lab -Project $script:RrProject -Platform $script:RrArm)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $job = Start-RrNoteWrite -Lab $lab -DelaySeconds 8 -AgoSeconds 3 -Release $held
  $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get'
  foreach ($x in (Get-RrJobProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 30
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:RrProject -Platform $script:RrArm)) { $p.Add($x) }
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D195): A note whose time equals last_attempt_at ends the wait at once (plant rc29-tie-is-older)" -Body {
  param($lab)
  $time = Get-PvAgo 60
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt $time
  Set-RrNote $lab $time
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire') -Wait -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get'
  Add-RrSeconds $p $run 0 25
  return , $p
}

# ---- create --------------------------------------------------------------------------------------------------------
Use-PvLab -Name "create --wait ($createSec; D195): With the note of an earlier run in the folder, the create starts a new run and reads the note after it: the wait runs to its bound and prints the line of an earlier try (plant rc28-note-time-ignored)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600) -State 'none')
  Set-RrNote $lab (Get-PvAgo 300)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrShort }
  $p = Get-RrProblems -Run $run -Line 'create' -Key 'old:refused'
  Add-RrSeconds $p $run $script:RrShort 40
  return , $p
}
Use-PvLab -Name "create --wait ($createSec; D195): A note that appears while create waits ends the wait, with the create command's own line, and the lease pending (plant rc34-wait-goes-on)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -State 'none')
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $job = Start-RrNoteWrite -Lab $lab -DelaySeconds 3
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrLong }
  $p = Get-RrProblems -Run $run -Line 'create'
  foreach ($x in (Get-RrJobProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 3 30
  return , $p
}
Use-PvLab -Name "create ($createSec; D195): A plain create never writes the line, though the host's folder holds a note that counts (plant rc35-create-warns)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -State 'none')
  Set-RrNote $lab (Get-PvAgo 30)
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run)
}

# ---- A note that says no refusal (#0529, #0532) ------------------------------------------------------------------
# Each note is timed after the record's last_attempt_at, so that a refusal's would count, as the cases above show.
# A note of another cause gets its own line and ends no wait; the others say nothing (Key is empty). From #0558 (D206
# W7) a `no-capacity` note whose type or zones are not of the written form says nothing either: its plant is in
# docs/conformance.md, "E1.15-T02-S06's cases and plants".
$others = @(
  @{ Say = 'a note of another cause, bootstrap'; Plant = 'sn10-any-cause-refused'; Key = 'note:bootstrap'; Line = 'the line of its own cause'; Text = "{0} This host's setup failed: bootstrap.`n" }
  @{ Say = 'a note of a word that is no cause''s'; Plant = 'sn11-unknown-cause-read'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: gremlins.`n" }
  @{ Say = 'a refusal''s note without its line feed'; Plant = 'sn12-half-note-read'; Key = ''; Line = 'no line'; Text = '{0} AWS refused a command that sets this host up.' }
  @{ Say = 'a no-capacity note with no type'; Plant = ''; Why = 'a reader of the written form has no type to print'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: no-capacity.`n" }
  @{ Say = 'a no-capacity note whose type has a capital'; Plant = 'nc28-note-characters-unchecked'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: no-capacity M9g.xlarge us-east-2a.`n" }
  @{ Say = 'a no-capacity note whose type has two full stops'; Plant = 'nc28-note-characters-unchecked'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: no-capacity m9g.x.large us-east-2a.`n" }
  @{ Say = 'a no-capacity note with a word after its zone'; Plant = 'nc29-note-rest-unread'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: no-capacity m9g.xlarge us-east-2a now.`n" }
  @{ Say = 'a no-capacity note whose zone has a character no zone has'; Plant = 'nc28-note-characters-unchecked'; Key = ''; Line = 'no line'; Text = "{0} This host's setup failed: no-capacity m9g.xlarge us_east_2a.`n" }
)
foreach ($o in $others) {
  $tag = if ($o.Plant) { "plant $($o.Plant)" } else { "no plant: $($o.Why)" }
  Use-PvLab -Name "get ($getSec; #0529): With a pending lease, no run due and $($o.Say), written since last_attempt_at, get prints the lease pending, exit 0, with $($o.Line) ($tag)" -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
    $want = if ($o.Key) { @{ Line = 'get'; Key = $o.Key } } else { @{} }
    return , (Get-RrProblems -Run $run -Id $lease['id'] @want)
  }
  Use-PvLab -Name "get --wait ($getSec; #0529): With $($o.Say), written since last_attempt_at, the wait runs to its bound and prints $($o.Line) ($tag)" -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire') -Wait
    $want = if ($o.Key) { @{ Line = 'get'; Key = $o.Key } } else { @{} }
    $p = Get-RrProblems -Run $run -Id $lease['id'] @want
    Add-RrSeconds $p $run $script:RrShort 40
    return , $p
  }
  Use-PvLab -Name "create --wait ($createSec; #0529): With $($o.Say), written since last_attempt_at, the wait runs to its bound and prints $($o.Line) ($tag)" -Body {
    param($lab)
    [void](Initialize-RrHome -Lab $lab -State 'none')
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrShort }
    $want = if ($o.Key) { @{ Line = 'create'; Key = $o.Key } } else { @{} }
    $p = Get-RrProblems -Run $run @want
    Add-RrSeconds $p $run $script:RrShort 40
    return , $p
  }
}

Exit-ConformanceRun
