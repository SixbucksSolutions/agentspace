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
# From #0529 the run leaves a note of every cause it fails for, each with its own sentence. The CLI's line is of a
# refusal alone: `get`, `get --wait` and `create --wait` say nothing and go on as before for a note of another cause,
# one of an unknown word and a `refused` one without its line feed, though its time counts.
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

$script:RrProject = 'rrcase'
$script:RrArm = 'linux/arm64'
$script:RrShort = 6
$script:RrLong = 40
$getSec = 'lease-api.md#agentspace-lease-get'
$createSec = 'lease-api.md#agentspace-lease-create'

function Get-RrLine([string]$Command) { "agentspace lease ${Command}: warning: The lease's host is not ready: AWS refused a command that sets it up. agentspace's keeper can say why. The lease stays pending; ask again once that is put right." }

# ---- What the cases write ------------------------------------------------------------------------------------------

# The project's linux/arm64 record, ready at the m type, with last_attempt_at as given (none when empty), and no
# lease but those -Leases gives: by default one stored pending lease, which is returned. With last_attempt_at a
# minute ago no run is due for 4 minutes (D77), and one ten minutes ago makes a get start one.
function Initialize-RrHome {
  param([Parameter(Mandatory)]$Lab, [AllowEmptyString()][string]$LastAttemptAt = (Get-PvAgo 60), [ValidateSet('pending', 'ready', 'none')][string]$State = 'pending')
  $record = '{"project":"' + $script:RrProject + '","stack":"' + (Get-LpStack -Project $script:RrProject -Platform $script:RrArm) + '","state":"ready","instance_type":"' + $script:LpPlatform[$script:RrArm].Type['m'] + '"'
  if ($LastAttemptAt) { $record += ',"last_attempt_at":"' + $LastAttemptAt + '"' }
  $record += '}'
  [void](Set-LpHosts -Lab $Lab -Records @($record))
  if ($State -ceq 'none') { return $null }
  $id = [guid]::NewGuid().ToString('D').ToLowerInvariant()
  $r = [ordered]@{ id = $id; project = $script:RrProject; state = $State; platform = $script:RrArm; profile = $script:LpPlatform[$script:RrArm].Profile; size = 'm'; ttl_seconds = 3600; created_at = (Get-LpTime -60) }
  if ($State -ceq 'ready') { $r['expires_at'] = (Get-LpTime 3540); $r['ssh'] = [ordered]@{ host_alias = "agentspace-$($script:RrProject)-$($id.Substring(0, 8))"; user = $script:LpPlatform[$script:RrArm].User } }
  $r['driver'] = $script:LpDriver
  Set-LpLeases -Lab $Lab -Records @($r)
  return $r
}
function Get-RrNotePath($Lab) { Join-Path (Get-PvHostFolder $Lab $script:RrProject) 'run-refused' }
# The note as the provisioning run writes it (docs/state.md, A host's folder): one line, the UTC time it was written
# and a fixed sentence.
function Get-RrNoteText([string]$Time) { "$Time AWS refused a command that sets this host up.`n" }
function Set-RrNote($Lab, [AllowEmptyString()][string]$Time) { Write-PvText -Lab $Lab -Path (Get-RrNotePath $Lab) -Text (Get-RrNoteText $Time) }
# Writes the note after $DelaySeconds, timed $AgoSeconds before it is written, and then lets go of -Release, a held
# lock. Its path is checked at this call.
function Start-RrNoteWrite {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][int]$DelaySeconds, [int]$AgoSeconds = 0, [IO.FileStream]$Release = $null)
  $folder = Assert-ConformancePath -ConformanceHome $Lab -Path (Get-PvHostFolder $Lab $script:RrProject)
  $path = Assert-ConformancePath -ConformanceHome $Lab -Path (Get-RrNotePath $Lab)
  $template = Get-RrNoteText '{0}'
  Start-ThreadJob -ArgumentList $folder, $path, $template, $DelaySeconds, $AgoSeconds, $Release -ScriptBlock {
    param($folder, $path, $template, $delay, $ago, $held)
    Start-Sleep -Seconds $delay
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    $now = [DateTime]::UtcNow.AddSeconds(-$ago).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
    [IO.File]::WriteAllBytes($path, [Text.UTF8Encoding]::new($false).GetBytes(($template -f $now)))
    if ($held) { $held.Dispose() }
    'written'
  }
}
function Get-RrJobProblems($Job) {
  $done = $null
  if (Wait-Job -Job $Job -Timeout 60) { $done = @(Receive-Job -Job $Job) | Select-Object -Last 1 }
  Remove-Job -Job $Job -Force -ErrorAction SilentlyContinue
  if ($done -cne 'written') { "Setup: the case's write of the note did not happen" }
}

# ---- What a case compares ------------------------------------------------------------------------------------------

# A run that printed the lease $Id in $State with exit 0, and on stderr exactly the warning of -Line's command, or
# nothing when -Line is empty.
function Get-RrProblems {
  param([Parameter(Mandatory)]$Run, [string]$Id = '', [string]$State = 'pending', [AllowEmptyString()][string]$Line = '')
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.ExitCode -ne 0) { $p.Add("Exit $($Run.ExitCode), not 0") }
  if ($Run.Json -isnot [hashtable]) { $p.Add('Stdout is not a lease document') }
  else {
    if ($Id -and $Run.Json['id'] -cne $Id) { $p.Add('Another lease was printed') }
    if ($Run.Json['state'] -cne $State) { $p.Add("The lease's state is not $State") }
    if ($State -ceq 'pending') { foreach ($k in 'reasons', 'expires_at', 'ssh') { if ($Run.Json.ContainsKey($k)) { $p.Add("The pending lease's document holds $k") } } }
  }
  $want = if ($Line) { (Get-RrLine $Line) + "`n" } else { '' }
  if (($Run.Stderr -replace "`r`n", "`n") -cne $want) { $p.Add($(if ($Line) { "Stderr is not exactly the one warning line of lease $Line" } else { 'Stderr is not empty' })) }
  return , $p
}
function Add-RrSeconds($P, $Run, [double]$AtLeast, [double]$Under) {
  if ($Run.Seconds -lt $AtLeast) { $P.Add("The command returned after $([Math]::Round($Run.Seconds, 1)) seconds, before $AtLeast") }
  if ($Run.Seconds -ge $Under) { $P.Add("The command returned after $([Math]::Round($Run.Seconds, 1)) seconds, not under $Under") }
}
function Invoke-RrGet($Lab, [string]$Id, $StandIn, [switch]$Wait, [int]$Bound = $script:RrShort) {
  $a = @('get', $Id)
  $e = @{}
  if ($Wait) { $a += '--wait'; $e['AGENTSPACE_WAIT_SECONDS'] = [string]$Bound }
  Invoke-PvLease -Lab $Lab -Arguments $a -StandIn $StandIn -EnvVars $e
}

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
Use-PvLab -Name "get ($getSec; D195): A note older than the record's last_attempt_at, left by a run before the one now under way, gives no line (plant rc28-note-time-ignored)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab (Get-PvAgo 600)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run -Id $lease['id'])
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
Use-PvLab -Name "get --wait ($getSec; D195): With no run due and only a note older than last_attempt_at, the wait runs to its bound and prints no line (plant rc28-note-time-ignored)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-RrNote $lab (Get-PvAgo 600)
  $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire') -Wait
  $p = Get-RrProblems -Run $run -Id $lease['id']
  Add-RrSeconds $p $run $script:RrShort 40
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D195): With a run due and the note of the last run beside it, the wait reads the note after the driver has started the new run, so the old note ends nothing: it runs to its bound with no line (plants rc28-note-time-ignored, rc33-wait-reads-before-check)" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  Set-RrNote $lab (Get-PvAgo 300)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait
  $p = Get-RrProblems -Run $run -Id $lease['id']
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
Use-PvLab -Name "create --wait ($createSec; D195): With the note of an earlier run in the folder, the create starts a new run and reads the note after it: the wait runs to its bound with no line (plant rc28-note-time-ignored)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600) -State 'none')
  Set-RrNote $lab (Get-PvAgo 300)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrShort }
  $p = Get-RrProblems -Run $run
  Add-RrSeconds $p $run $script:RrShort 40
  return , $p
}
Use-PvLab -Name "create --wait ($createSec; D195): A note that appears while create waits ends the wait, with the create command's own line, and the lease pending (plant rc34-wait-goes-on)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -State 'none')
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $job = Start-RrNoteWrite -Lab $lab -DelaySeconds 3
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrLong }
  $p = Get-RrProblems -Run $run -Line 'create'
  foreach ($x in (Get-RrJobProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 3 30
  return , $p
}
Use-PvLab -Name "create ($createSec; D195): A plain create never writes the line, though the host's folder holds a note that counts (plant rc35-create-warns)" -Body {
  param($lab)
  [void](Initialize-RrHome -Lab $lab -State 'none')
  Set-RrNote $lab (Get-PvAgo 30)
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire')
  return , (Get-RrProblems -Run $run)
}

# ---- A note that says no refusal (#0529) ---------------------------------------------------------------------------
# Each note is timed after the record's last_attempt_at, so that a refusal's would count, as the cases above show.
$others = @(
  @{ Say = 'a note of another cause, bootstrap'; Plant = 'sn10-any-cause-refused'; Text = "{0} This host's setup failed: bootstrap.`n" }
  @{ Say = 'a note of a word that is no cause''s'; Plant = 'sn11-unknown-cause-read'; Text = "{0} This host's setup failed: gremlins.`n" }
  @{ Say = 'a refusal''s note without its line feed'; Plant = 'sn12-half-note-read'; Text = '{0} AWS refused a command that sets this host up.' }
)
foreach ($o in $others) {
  Use-PvLab -Name "get ($getSec; #0529): With a pending lease, no run due and $($o.Say), written since last_attempt_at, get prints the lease pending, exit 0, with no line (plant $($o.Plant))" -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire')
    return , (Get-RrProblems -Run $run -Id $lease['id'])
  }
  Use-PvLab -Name "get --wait ($getSec; #0529): With $($o.Say), written since last_attempt_at, the wait runs to its bound and prints no line (plant $($o.Plant))" -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $run = Invoke-RrGet $lab $lease['id'] (New-PvStandIn -Lab $lab -Name 'tripwire') -Wait
    $p = Get-RrProblems -Run $run -Id $lease['id']
    Add-RrSeconds $p $run $script:RrShort 40
    return , $p
  }
  Use-PvLab -Name "create --wait ($createSec; #0529): With $($o.Say), written since last_attempt_at, the wait runs to its bound and prints no line (plant $($o.Plant))" -Body {
    param($lab)
    [void](Initialize-RrHome -Lab $lab -State 'none')
    Write-PvText -Lab $lab -Path (Get-RrNotePath $lab) -Text ($o.Text -f (Get-PvAgo 30))
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrShort }
    $p = Get-RrProblems -Run $run
    Add-RrSeconds $p $run $script:RrShort 40
    return , $p
  }
}

Exit-ConformanceRun
