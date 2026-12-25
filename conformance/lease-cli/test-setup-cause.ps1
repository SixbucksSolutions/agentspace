# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what the lease CLI says of a pending lease whose host is not ready (E1.14-T02-S03, #0532;
# D197 W1 to W5 and its rulings; docs/lease-api.md, Output; docs/driver.md, check_setup and check_pending; docs/state.md,
# A host's folder). `get`, `get --wait` and `create --wait` write at most one warning line, as the command ends, for how
# things stand then. The document, the state and the exit code do not change.
#
# What it shows:
#   - A note of every word, older than the host record's last_attempt_at and written since it: its exact line from
#     `get`, `get --wait` and `create --wait`, and that only a refusal of the current try ends a wait. A note of
#     `not-listed`, `not-approved` or `unreadable` warns and ends none.
#   - A project with no host record that is not listed or not approved, a registry that cannot be read and a project
#     list that cannot be read: the line from all three, and a wait ended by the second poll in a row that finds it.
#   - A try that could not be started (no operator program, or a hosts.lock that cannot be opened).
#   - Two `get --wait` commands on one host, one bad read in a wait that goes on to `ready`, which line a wait prints
#     when more than one applies, and that a command which fails writes its error document alone.
#
# The exact lines are Get-ScWarning's (lease-setup-common.ps1). test-run-refused-note.ps1 holds a refusal's cases. A
# build before #0532 fails every result that expects a line other than a refusal's. A build of the story MUST pass
# every result line. The plants are in docs/conformance.md, "E1.14-T02-S03's cases and plants".
#
# Timing. A wait polls every 5 seconds and ends at its first poll past its bound, so a bound of 1 second lets it run to
# its second poll, and one of 6 seconds to its third. A case that changes the home during a wait does so a fixed time
# after the sign-in check answers, which is just before the first poll, or after the create's lease appears. Each change
# falls halfway between two polls, so a laptop may be about 2 seconds late on either side.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a real
# run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is
# given and makes no host, or a path there that names no file. Every write calls Assert-ConformancePath, a background
# step's when it is set up. A failure reason never quotes a value a stand-in captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-setup-cause.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 15 minutes.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-setup-common.ps1')

$script:ScHarness = Join-Path $PSScriptRoot 'harness.ps1'
$script:ScBadHosts = '{"version":0,"hosts":['
$script:ScBadList = '{"version":0,"projects":['
$getSec = 'lease-api.md#agentspace-lease-get'
$createSec = 'lease-api.md#agentspace-lease-create'

# ---- What the cases write ------------------------------------------------------------------------------------------

# The note as the provisioning run writes it (docs/state.md, A host's folder): a refusal keeps its sentence.
function Get-ScNoteText([string]$Word, [string]$Time) {
  if ($Word -ceq 'refused') { return (Get-RrNoteText $Time) }
  "$Time This host's setup failed: $Word.`n"
}
function Set-ScNote($Lab, [string]$Word, [int]$Ago) { Write-PvText -Lab $Lab -Path (Get-RrNotePath $Lab) -Text (Get-ScNoteText $Word (Get-PvAgo $Ago)) }

# The registry's text: the project's record, ready at the m type, last tried $AttemptAgo seconds ago, or no record of it.
function Get-ScHostsText([int]$AttemptAgo = 60, [switch]$NoRecord) {
  $records = @()
  if (-not $NoRecord) { $records = @(New-LpHostRecord -Project $script:RrProject -InstanceType $script:LpPlatform[$script:RrArm].Type['m'] -LastAttemptAt (Get-PvAgo $AttemptAgo)) }
  New-LpHostsText -Records $records
}
# A project list of one entry, approved for -Platform alone when it is given, else for linux/arm64.
function Get-ScListText([string]$Name, [string]$Platform = '') {
  $entry = if ($Platform) { New-LpProjectEntry -Name $Name -Platforms @(@{ platform = $Platform; approved = '2026-11-20' }) } else { New-LpProjectEntry -Name $Name }
  '{"version":0,"projects":[' + $entry + ']}' + "`n"
}
function Set-ScHosts($Lab, [string]$Text) { Write-PvText -Lab $Lab -Path (Get-PvHostsPath $Lab) -Text $Text }
function Set-ScList($Lab, [string]$Text) { Write-PvText -Lab $Lab -Path (Get-PvProjectsPath $Lab) -Text $Text }
function Get-ScMissingProgram($Lab) { Join-Path $Lab.Root 'standins\no-such-file\provision.cmd' }

# ---- What changes during a wait --------------------------------------------------------------------------------------

function Get-ScMarkerPath($Lab) { Join-Path $Lab.Root 'signin-answered.txt' }
# An AWS stand-in that writes the marker each time, just before it answers the sign-in check.
function New-ScSignIn {
  param([Parameter(Mandatory)]$Lab, [string]$Answer = 'works', [int]$WorksFirst = 0)
  $marker = (Assert-ConformancePath -ConformanceHome $Lab -Path (Get-ScMarkerPath $Lab)).Replace("'", "''")
  New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'si' -Answer $Answer -WorksFirst $WorksFirst -BeforeAnswer "[IO.File]::WriteAllText('$marker', 'answered')"
}

# Waits for its trigger, then makes each step At seconds after it, in order. The trigger is the marker of the sign-in
# stand-in ('signin'), or a lease state file that holds more than -Leases records ('newlease'). A step is Do = 'write'
# (Path, Text), 'delete' (Path, a file or an empty folder) or 'ready' (Id: that lease rewritten ready, under the lease
# state lock).
function Start-ScSteps {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][ValidateSet('signin', 'newlease')][string]$Trigger, [Parameter(Mandatory)][hashtable[]]$Steps, [int]$Leases = 0)
  foreach ($s in $Steps) { if ($s.ContainsKey('Path')) { [void](Assert-ConformancePath -ConformanceHome $Lab -Path $s.Path) } }
  $marker = Assert-ConformancePath -ConformanceHome $Lab -Path (Get-ScMarkerPath $Lab)
  $statePath = Assert-ConformancePath -ConformanceHome $Lab -Path (Get-CcStatePath $Lab)
  $lockPath = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.StateDir 'leases.lock')
  Start-ThreadJob -ArgumentList $marker, $statePath, $lockPath, $Trigger, $Leases, $Steps -ScriptBlock {
    param($marker, $statePath, $lockPath, $trigger, $leases, $steps)
    $utf8 = [Text.UTF8Encoding]::new($false)
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    while ($true) {
      if ($trigger -ceq 'signin') { if (Test-Path -LiteralPath $marker) { break } }
      else {
        # Shares everything, so that this read never stops the command's own write of the file.
        try {
          $fs = [IO.FileStream]::new($statePath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
          try { $text = [IO.StreamReader]::new($fs, $utf8).ReadToEnd() } finally { $fs.Dispose() }
          if (@(($text | ConvertFrom-Json -AsHashtable -DateKind String)['leases']).Count -gt $leases) { break }
        } catch { }
      }
      if ([DateTime]::UtcNow -gt $deadline) { return 'the trigger never came' }
      Start-Sleep -Milliseconds 100
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($s in $steps) {
      $wait = [int]([double]$s.At * 1000 - $clock.ElapsedMilliseconds)
      if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
      # A file the command has open at that instant is tried again for 3 seconds.
      $until = [DateTime]::UtcNow.AddSeconds(3)
      while ($true) {
        try {
          if ($s.Do -ceq 'write') {
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $s.Path) | Out-Null
            [IO.File]::WriteAllBytes($s.Path, $utf8.GetBytes($s.Text))
          }
          elseif ($s.Do -ceq 'delete') { Remove-Item -LiteralPath $s.Path -Force }
          else {
            $held = [IO.FileStream]::new($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            try {
              $doc = [IO.File]::ReadAllText($statePath, $utf8) | ConvertFrom-Json -AsHashtable -DateKind String
              $out = [System.Collections.Generic.List[object]]::new()
              $found = $false
              foreach ($r in @($doc['leases'])) {
                if ($r['id'] -cne $s.Id) { $out.Add($r); continue }
                $found = $true
                $n = [ordered]@{}
                foreach ($k in @($r.Keys)) { if ($k -ceq 'state') { $n['state'] = 'ready' } elseif ($k -cne 'driver') { $n[$k] = $r[$k] } }
                $n['expires_at'] = [DateTime]::UtcNow.AddSeconds(3600).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
                $n['ssh'] = [ordered]@{ host_alias = "agentspace-$($r['project'])-$($s.Id.Substring(0, 8))"; user = 'ubuntu' }
                if ($r.ContainsKey('driver')) { $n['driver'] = $r['driver'] }
                $out.Add($n)
              }
              if (-not $found) { return 'the lease was not in the lease state file' }
              $doc['leases'] = @($out)
              [IO.File]::WriteAllBytes($statePath, $utf8.GetBytes((ConvertTo-Json -InputObject $doc -Compress -Depth 20) + "`n"))
            } finally { $held.Dispose() }
          }
          break
        } catch [IO.IOException] {
          if ([DateTime]::UtcNow -gt $until) { return 'a step could not open its file' }
          Start-Sleep -Milliseconds 20
        }
      }
    }
    'done'
  }
}
function Get-ScStepProblems($Job) {
  $done = $null
  try { if (Wait-Job -Job $Job -Timeout 90) { $done = @(Receive-Job -Job $Job) | Select-Object -Last 1 } } catch { $done = 'a step threw' }
  Remove-Job -Job $Job -Force -ErrorAction SilentlyContinue
  if ($done -cne 'done') { "Setup: the case's changes did not all happen: $done" }
}
function New-ScWrite([double]$At, [string]$Path, [string]$Text) { @{ At = $At; Do = 'write'; Path = $Path; Text = $Text } }
function New-ScReady([double]$At, [string]$Id) { @{ At = $At; Do = 'ready'; Id = $Id } }

# A `get --wait` in another runspace, for two that wait at once. The home's default stand-ins MUST already be made.
function Start-ScGet {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Program, [Parameter(Mandatory)][int]$Bound)
  $harness = $script:ScHarness
  $proxy = $script:CcProxy
  @(1) | ForEach-Object -ThrottleLimit 1 -AsJob -Parallel {
    $path = $using:harness
    . $path
    $e = @{ AGENTSPACE_PROXY_COMMAND = $using:proxy; AGENTSPACE_PROVISION_CMD = $using:Program; AGENTSPACE_WAIT_SECONDS = [string]$using:Bound }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $using:Lab -Arguments @('lease', 'get', $using:Id, '--wait') -Environment $e -TimeoutSeconds 180
    [pscustomobject]@{ ExitCode = $r.ExitCode; Stdout = $r.Stdout; Stderr = $r.Stderr; Seconds = $sw.Elapsed.TotalSeconds }
  }
}
function Receive-ScGet($Job) {
  $r = $null
  try { $r = @(Receive-Job -Job $Job -Wait -AutoRemoveJob) | Select-Object -Last 1 } catch { }
  if ($null -eq $r) { return [pscustomobject]@{ ExitCode = -1; Stdout = ''; Stderr = ''; Seconds = 0; Json = $null } }
  $r | Add-Member -NotePropertyName Json -NotePropertyValue (ConvertFrom-CcJson $r.Stdout)
  $r
}

# `get` with --wait, the sign-in answered by the stand-in whose marker times the case's changes.
function Invoke-ScWait {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)]$StandIn, [Parameter(Mandatory)][string]$SignIn, [Parameter(Mandatory)][int]$Bound)
  Invoke-PvLease -Lab $Lab -Arguments @('get', $Id, '--wait') -StandIn $StandIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$Bound; AGENTSPACE_AWS_CMD = $SignIn }
}

# ---- A note of each word -------------------------------------------------------------------------------------------
# One home a word. No run is due for the 4 minutes a home's cases take, so nothing starts and the note stands as it was
# written. A wait that MUST NOT end is let run to a second poll, and one whose note names what a check also finds to a
# third, since two polls in a row of the check's own answer end a wait.
foreach ($word in 'refused', 'not-listed', 'not-approved', 'unreadable', 'log', 'record', 'deploy', 'start', 'sync', 'bootstrap', 'place') {
  Use-PvLab -Name "A note of '$word' ($getSec; D197 W1 to W5): With a pending lease on a ready host and no run due," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    $base = Invoke-RrGet $lab $lease['id'] $standIn
    $noNote = Get-RrProblems -Run $base -Id $lease['id']
    foreach ($age in @(@{ Say = 'older than last_attempt_at'; Ago = 600; Kind = 'old' }, @{ Say = 'written since last_attempt_at'; Ago = 30; Kind = 'note' })) {
      Set-ScNote $lab $word $age.Ago
      $key = "$($age.Kind):$word"
      $ends = $key -ceq 'note:refused'
      $bound = if ($ends) { $script:RrLong } elseif ($age.Kind -ceq 'note' -and $word -cin 'not-listed', 'not-approved', 'unreadable') { $script:RrShort } else { 1 }
      $atLeast = if ($ends) { 0 } elseif ($bound -eq 1) { 4 } else { $bound }
      $under = if ($ends) { 25 } else { 40 }
      $how = if ($ends) { "ends at once, far before its bound of $bound seconds," } else { "runs to its bound of $bound second(s)" }

      foreach ($wait in $false, $true) {
        $before = Get-LpSnapshot $lab
        $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait:$wait -Bound $bound
        $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key $key
        if ($run.Stdout -cne $base.Stdout) { $p.Add('Stdout is not that of the get with no note') }
        if ($wait) { Add-RrSeconds $p $run $atLeast $under }
        foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
        if (-not $wait -and $age.Kind -ceq 'old') { foreach ($x in $noNote) { $p.Add("The get with no note: $x") } }
        $command = if ($wait) { "get --wait $how and prints" } else { 'get prints' }
        $results["with the note $($age.Say), $command the lease pending, exit 0, with the one line of '$key'"] = $p
      }

      $before = Get-LpSnapshot $lab
      $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$bound }
      $p = Get-RrProblems -Run $run -Line 'create' -Key $key
      Add-RrSeconds $p $run $atLeast $under
      foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
      $results["with the note $($age.Say), create --wait $how and prints its new lease pending, exit 0, with create's one line of '$key'"] = $p
    }
    if ($word -ceq 'bootstrap') {
      $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -StandIn $standIn
      $results['with the note written since last_attempt_at, a plain create says nothing'] = Get-RrProblems -Run $run
    }
    return $results
  }
}

# ---- What check_pending finds ---------------------------------------------------------------------------------------
$checks = @(
  @{ Key = 'check:not-listed'; Say = 'no host record of a project that the project list does not hold'; NoRecord = $true; List = (Get-ScListText 'someone-else') }
  @{ Key = 'check:not-approved'; Say = 'no host record of a project approved for linux/amd64 alone'; NoRecord = $true; List = (Get-ScListText $script:RrProject 'linux/amd64') }
  @{ Key = 'check:unreadable'; Say = 'a host registry that cannot be read'; NoRecord = $false; Hosts = $script:ScBadHosts; List = (Get-ScListText $script:RrProject) }
  @{ Key = 'check:unreadable'; Say = 'no host record and a project list that cannot be read'; NoRecord = $true; List = $script:ScBadList }
)
foreach ($c in $checks) {
  Use-PvLab -Name "With $($c.Say) ($getSec; D197 W1 to W5):" -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    $hosts = if ($c.ContainsKey('Hosts')) { $c.Hosts } else { Get-ScHostsText -NoRecord:$c.NoRecord }
    Set-ScHosts $lab $hosts
    Set-ScList $lab $c.List
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}

    $before = Get-LpSnapshot $lab
    $get = Invoke-RrGet $lab $lease['id'] $standIn
    $p = Get-RrProblems -Run $get -Id $lease['id'] -Line 'get' -Key $c.Key
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
    $results["get prints the lease pending, exit 0, with the one line of '$($c.Key)', and writes nothing"] = $p

    $before = Get-LpSnapshot $lab
    $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait -Bound $script:RrLong
    $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key $c.Key
    if ($run.Stdout -cne $get.Stdout) { $p.Add('Stdout is not that of the plain get') }
    Add-RrSeconds $p $run 4 30
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
    $results["get --wait ends at the second poll that finds it, far before its bound of $($script:RrLong) seconds, with the lease pending, exit 0, and the one line"] = $p

    # A create meets it only after it has answered: its lease is made with good files, which change during the wait.
    [void](Initialize-RrHome -Lab $lab -State 'none')
    Set-ScList $lab (Get-ScListText $script:RrProject)
    $steps = @(
      (New-ScWrite 2 (Get-PvProjectsPath $lab) $c.List)
      (New-ScWrite 2 (Get-PvHostsPath $lab) $hosts))
    $job = Start-ScSteps -Lab $lab -Trigger 'newlease' -Leases 1 -Steps $steps
    $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$script:RrLong }
    $p = Get-RrProblems -Run $run -Line 'create' -Key $c.Key
    foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
    Add-RrSeconds $p $run 6 35
    foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
    $results["create --wait, where it comes about during the wait, ends at the second poll that finds it, with its lease pending, exit 0, and create's one line"] = $p
    return $results
  }
}

# ---- A try that could not be started --------------------------------------------------------------------------------
Use-PvLab -Name "With a run due and AGENTSPACE_PROVISION_CMD naming no file ($getSec; D197 W1 to W5):" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  $missing = @{ Path = (Get-ScMissingProgram $lab) }
  $results = [ordered]@{}
  $before = Get-LpSnapshot $lab
  $run = Invoke-RrGet $lab $lease['id'] $missing
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'not-started'
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
  $results["get prints the lease pending, exit 0, with the one line of a try that could not be started"] = $p

  $before = Get-LpSnapshot $lab
  $run = Invoke-RrGet $lab $lease['id'] $missing -Wait
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'not-started'
  Add-RrSeconds $p $run $script:RrShort 40
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
  $results["get --wait runs to its bound and prints that line once, though every poll finds it"] = $p

  # A create whose own run is due fails (driver.md, Starting a provisioning run), so the run comes due during the wait.
  [void](Initialize-RrHome -Lab $lab -State 'none')
  $job = Start-ScSteps -Lab $lab -Trigger 'newlease' -Leases 1 -Steps @((New-ScWrite 2 (Get-PvHostsPath $lab) (Get-ScHostsText -AttemptAgo 600)))
  $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait') -StandIn $missing -EnvVars @{ AGENTSPACE_WAIT_SECONDS = '12' }
  $p = Get-RrProblems -Run $run -Line 'create' -Key 'not-started'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 12 45
  $results["create --wait, where the run comes due during the wait, runs to its bound and prints create's one line"] = $p
  return $results
}
Use-PvLab -Name "get ($getSec; D197 W1 to W5): With a run due and a folder where hosts.lock belongs, so that it cannot be opened, get prints the lease pending, exit 0, with the line of a try that could not be started, and starts nothing" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path (Get-PvHostsLockPath $lab)) | Out-Null
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $run = Invoke-RrGet $lab $lease['id'] $standIn
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'not-started'
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A start that failed at the first poll and then works is forgotten: with that folder gone before the second poll, the wait starts the run, runs to its bound and prints no line" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  $lockPath = Get-PvHostsLockPath $lab
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $lockPath) | Out-Null
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(@{ At = 2.5; Do = 'delete'; Path = $lockPath })
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn $standIn -SignIn $signIn -Bound 12
  $p = Get-RrProblems -Run $run -Id $lease['id']
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 12 45
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:RrProject -Platform $script:RrArm)) { $p.Add($x) }
  return , $p
}

# ---- Two watchers of one host -------------------------------------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): Two get --wait commands on two leases of one host, waiting at once, both end at one refusal and both print the line" -Body {
  param($lab)
  $first = Initialize-RrHome -Lab $lab
  $second = [ordered]@{}
  foreach ($k in $first.Keys) { $second[$k] = $first[$k] }
  $second['id'] = [guid]::NewGuid().ToString('D').ToLowerInvariant()
  Set-LpLeases -Lab $lab -Records @($first, $second)
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  # A plain get first, which makes the home's default stand-ins before two commands use them at once.
  $p = Get-RrProblems -Run (Invoke-RrGet $lab $first['id'] $standIn) -Id $first['id']
  $note = Start-RrNoteWrite -Lab $lab -DelaySeconds 6
  $a = Start-ScGet -Lab $lab -Id $first['id'] -Program $standIn.Path -Bound $script:RrLong
  $b = Start-ScGet -Lab $lab -Id $second['id'] -Program $standIn.Path -Bound $script:RrLong
  $runs = @{ Id = $first['id']; Run = (Receive-ScGet $a) }, @{ Id = $second['id']; Run = (Receive-ScGet $b) }
  foreach ($x in (Get-RrJobProblems $note)) { $p.Add($x) }
  $n = 0
  foreach ($r in $runs) {
    $n++
    $q = Get-RrProblems -Run $r.Run -Id $r.Id -Line 'get'
    if ($r.Run.Seconds -ge 35) { $q.Add("It returned after $([int]$r.Run.Seconds) seconds, not under 35") }
    foreach ($x in $q) { $p.Add("Command $($n): $x") }
  }
  return , $p
}

# ---- A read that is bad once, or twice ------------------------------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A host registry that cannot be read at one poll, in a wait that goes on to ready, gives exit 0, the ready lease and an empty stderr" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScHosts $lab $script:ScBadHosts
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 2.5 (Get-PvHostsPath $lab) (Get-ScHostsText)), (New-ScReady 8 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -State 'ready'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 35
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): The same registry, unreadable at two polls in a row, ends the wait at the second, with the lease pending, exit 0, and the one line" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScHosts $lab $script:ScBadHosts
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 8 (Get-PvHostsPath $lab) (Get-ScHostsText)), (New-ScReady 13 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'check:unreadable'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 4 25
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A project list that cannot be read at one poll, in a wait that goes on to ready, gives exit 0, the ready lease and an empty stderr" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScHosts $lab (Get-ScHostsText -NoRecord)
  Set-ScList $lab $script:ScBadList
  # With no record the list is read at every check, and with the run lock held none starts, which would add a record.
  [void](Open-PvLock -Lab $lab -Path (Get-LpProvisionLock -Lab $lab -Project $script:RrProject -Platform $script:RrArm))
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 2.5 (Get-PvProjectsPath $lab) (Get-ScListText $script:RrProject)), (New-ScReady 8 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -State 'ready'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 35
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A good read between two bad ones starts the count again: a registry unreadable at the first and third polls ends no wait, which goes on to ready with an empty stderr" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScHosts $lab $script:ScBadHosts
  $path = Get-PvHostsPath $lab
  $good = Get-ScHostsText
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 2.5 $path $good), (New-ScWrite 7.5 $path $script:ScBadHosts), (New-ScWrite 12.5 $path $good), (New-ScReady 17.5 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound 60
  $p = Get-RrProblems -Run $run -Id $lease['id'] -State 'ready'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 17 50
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): Two polls in a row MUST find the same cause: not listed, then unreadable, then not listed ends no wait, which goes on to ready with an empty stderr" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScHosts $lab (Get-ScHostsText -NoRecord)
  $path = Get-PvProjectsPath $lab
  $other = Get-ScListText 'someone-else'
  Set-ScList $lab $other
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 2.5 $path $script:ScBadList), (New-ScWrite 7.5 $path $other), (New-ScReady 12.5 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound 60
  $p = Get-RrProblems -Run $run -Id $lease['id'] -State 'ready'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 12 45
  return , $p
}

# ---- One line, for how things stand as the command ends -----------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A lease that becomes ready gets no line, though a note that counts stood at the first poll" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScNote $lab 'bootstrap' 30
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @((New-ScReady 2.5 $lease['id']))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -State 'ready'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 3 30
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A note that is gone by the second poll is forgotten: the wait runs to its bound and prints no line" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScNote $lab 'bootstrap' 30
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(@{ At = 2.5; Do = 'delete'; Path = (Get-RrNotePath $lab) })
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound 8
  $p = Get-RrProblems -Run $run -Id $lease['id']
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 40
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A note of bootstrap that becomes one of sync during the wait gives one line, of sync" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScNote $lab 'bootstrap' 30
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @((New-ScWrite 2.5 (Get-RrNotePath $lab) (Get-ScNoteText 'sync' (Get-PvAgo 20))))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound 8
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'note:sync'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 40
  return , $p
}

# ---- Which line, when more than one applies -----------------------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A registry that becomes unreadable ends the wait with the check's line, not the line of the note read before it" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScNote $lab 'bootstrap' 30
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @((New-ScWrite 2.5 (Get-PvHostsPath $lab) $script:ScBadHosts))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'check:unreadable'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 9 30
  return , $p
}
# The note is of the last try and counts, and the run that is due cannot be started.
foreach ($w in @(
    @{ Word = 'bootstrap'; Key = 'not-started'; What = 'the line of the start that failed, over the note''s'; Ends = $false }
    @{ Word = 'refused'; Key = 'note:refused'; What = 'the line of the refusal, over the start that failed, and the wait ends at once'; Ends = $true })) {
  Use-PvLab -Name "get and get --wait ($getSec; D197 W1 to W5): With a note of $($w.Word) that counts and a run due that cannot be started," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
    Set-ScNote $lab $w.Word 300
    $missing = @{ Path = (Get-ScMissingProgram $lab) }
    $results = [ordered]@{}
    $run = Invoke-RrGet $lab $lease['id'] $missing
    $results["get prints $($w.What -replace ', and the wait ends at once', '')"] = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key $w.Key
    $bound = if ($w.Ends) { $script:RrLong } else { $script:RrShort }
    $run = Invoke-RrGet $lab $lease['id'] $missing -Wait -Bound $bound
    $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key $w.Key
    if ($w.Ends) { Add-RrSeconds $p $run 0 25 } else { Add-RrSeconds $p $run $bound 40 }
    $results["get --wait prints $($w.What)"] = $p
    return $results
  }
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A start that failed is still the line when later polls find no run due and no note" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  $signIn = New-ScSignIn -Lab $lab
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @((New-ScWrite 2.5 (Get-PvHostsPath $lab) (Get-ScHostsText)))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn @{ Path = (Get-ScMissingProgram $lab) } -SignIn $signIn -Bound 8
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'not-started'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 40
  return , $p
}
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A note that counts, read at a later poll that finds no run due, replaces a start that failed" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab -LastAttemptAt (Get-PvAgo 600)
  $signIn = New-ScSignIn -Lab $lab
  # The note first: its time is after the last_attempt_at of both records.
  $job = Start-ScSteps -Lab $lab -Trigger 'signin' -Steps @(
    (New-ScWrite 2.5 (Get-RrNotePath $lab) (Get-ScNoteText 'bootstrap' (Get-PvAgo 30))), (New-ScWrite 2.5 (Get-PvHostsPath $lab) (Get-ScHostsText)))
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn @{ Path = (Get-ScMissingProgram $lab) } -SignIn $signIn -Bound 8
  $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key 'note:bootstrap'
  foreach ($x in (Get-ScStepProblems $job)) { $p.Add($x) }
  Add-RrSeconds $p $run 8 40
  return , $p
}

# ---- A command that fails -----------------------------------------------------------------------------------------
Use-PvLab -Name "get --wait ($getSec; D197 W1 to W5): A wait that fails, its sign-in expired at a later check, writes its error document alone, with no warning line for the note that counts" -Body {
  param($lab)
  $lease = Initialize-RrHome -Lab $lab
  Set-ScNote $lab 'bootstrap' 30
  $signIn = New-ScSignIn -Lab $lab -Answer 'session-expired' -WorksFirst 1
  $run = Invoke-ScWait -Lab $lab -Id $lease['id'] -StandIn (New-PvStandIn -Lab $lab -Name 'tripwire') -SignIn $signIn -Bound $script:RrLong
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not (Test-CcFailure $run 1 'sign_in_expired')) { $p.Add("It did not fail with sign_in_expired and that document alone: exit $($run.ExitCode), stderr $($run.Stderr.Length) characters") }
  Add-RrSeconds $p $run 18 45
  return , $p
}

Exit-ConformanceRun
