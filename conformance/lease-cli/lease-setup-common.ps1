# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# What the checks of a pending lease's warning line share. Get-ScWarning gives the exact lines, and needs nothing
# else; test-unmet-pending-get-list-release.ps1 takes its expected lines from it. The seeding, note writing and
# comparing below it are of test-run-refused-note.ps1, test-setup-cause.ps1 and test-setup-cause-notes.ps1, which MUST
# first dot-source harness.ps1, lease-cli-common.ps1, lease-check-support.ps1, provision-standin.ps1 and
# lease-platform-common.ps1.

$script:RrProject = 'rrcase'
$script:RrArm = 'linux/arm64'
$script:RrShort = 6
$script:RrLong = 40
# The one warning line of -Command for -Key, word for word (docs/lease-api.md, Output; D197 W1 to W5). The keys:
# `note:<word>`, the note's word, where the last try failed and no later one has begun; `old:<word>`, where a later one
# has begun since; `check:not-listed`, `check:not-approved` and `check:unreadable`, what the driver's check of a pending
# lease found; and `not-started`, a try that could not be started. From #0558 (D206 W7) a note's word MAY also be
# `no-capacity <type>[ <zone>[,<zone>]...]`, the cause and its values as the note holds them. From #0542 (D215 R2) it
# MAY also be `stack-refused`, whose two lines are its own. From #0679 (D252 A1 to A5) it
# MAY also be `stack-stuck` or `no-network <region>`, each with two lines of its own, or `start-failed <code>`,
# and the line of the last try that failed says when agentspace tries again.
function Get-ScWarning {
  param([Parameter(Mandatory)][ValidateSet('get', 'create')][string]$Command, [Parameter(Mandatory)][string]$Key)
  $kind, $word = $Key -split ':', 2
  $found = @{
    'not-listed'   = "found that its project is not on agentspace's project list"
    'not-approved' = "found that its project is not approved for the lease's platform"
    'unreadable'   = "could not read agentspace's host records or project list"
  }
  $steps = 'log', 'record', 'deploy', 'start', 'sync', 'bootstrap', 'gpu', 'place'
  $alone = 'The lease stays pending, and agentspace tries again by itself.'
  $soon = "agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too."
  $keeper = "agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right."
  $what = if ($word -cin $steps) { "failed at its $word step" } elseif ($word) { $found[$word] }
  if ($word -clike 'no-capacity *') {
    $parts = $word.Split(' ')
    $zones = @(if ($parts.Count -gt 2) { $parts[2].Split(',') })
    $in = if ($zones.Count -eq 0) { "the host's zone" } elseif ($zones.Count -eq 1) { $zones[0] } else { ($zones[0..($zones.Count - 2)] -join ', ') + ' and ' + $zones[-1] }
    $what = "found that AWS has no $($parts[1]) host free in $in"
  }
  $region = if ($word -clike 'no-network *') { $word.Split(' ')[1] }
  if ($region) { $what = 'found that the region for new hosts has no network' }
  elseif ($word -ceq 'stack-stuck') { $what = 'found its stack stuck in AWS' }
  elseif ($word -clike 'start-failed *') { $what = "found that AWS could not start its machine, with the reason $($word.Split(' ')[1])" }
  $rest = switch -CaseSensitive ($kind) {
    'note' {
      if ($word -ceq 'refused') { "AWS refused a command that sets it up. agentspace's keeper can say why. The lease stays pending, and agentspace tries again by itself once that is put right." }
      elseif ($word -ceq 'stack-refused') { "AWS refused its stack, or the role agentspace makes stacks with could not be taken. agentspace's keeper can put that right: agentspace-operator aws-roles -Check first, then aws login --remote. The lease stays pending, and agentspace tries again by itself once that is put right." }
      elseif ($word -ceq 'stack-stuck') { "its stack is stuck in AWS, and agentspace could not free it. agentspace's keeper can say why. $alone" }
      elseif ($region) { "the region for new hosts has no network. agentspace's keeper can put that right: agentspace-operator network -Region $region. $alone" }
      elseif ($word -cin $steps -or $word -clike 'start-failed *') { "the last try at setting it up $what. agentspace's keeper can say why. The lease stays pending. $soon" }
      elseif ($word -clike 'no-capacity *') { "the last try at setting it up $what. agentspace tries again every minute by itself, for as long as the lease lives, and agentspace lease get <id> --wait tries too. Another size or GPU may have room." }
      elseif ($found.ContainsKey($word)) { "the last try at setting it up $what. The lease stays pending." }
    }
    'old' {
      if ($word -ceq 'refused') { 'AWS refused a command in an earlier try at setting it up, and a new try has begun since. The lease stays pending.' }
      elseif ($word -ceq 'stack-refused') { 'AWS refused its stack in an earlier try at setting it up, or the role agentspace makes stacks with could not be taken, and a new try has begun since. The lease stays pending.' }
      elseif ($what) { "an earlier try at setting it up $what, and a new try has begun since. The lease stays pending." }
    }
    'check' {
      if ($word -ceq 'not-listed') { "its project is not on agentspace's project list. $keeper" }
      elseif ($word -ceq 'not-approved') { "its project is not approved for the lease's platform. $keeper" }
      elseif ($word -ceq 'unreadable') { "agentspace's host records or project list could not be read. $keeper" }
    }
    'not-started' { "a try at setting it up could not be started. agentspace's keeper can say why. The lease stays pending. $soon" }
  }
  if (-not $rest) { throw "There is no warning for the key '$Key'." }
  "agentspace lease ${Command}: warning: The lease's host is not ready: $rest"
}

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
# The note as the provisioning run writes it (docs/state.md, A host's folder): a refusal keeps its sentence.
function Get-ScNoteText([string]$Word, [string]$Time) {
  if ($Word -ceq 'refused') { return (Get-RrNoteText $Time) }
  "$Time This host's setup failed: $Word.`n"
}
function Set-ScNote($Lab, [string]$Word, [int]$Ago) { Write-PvText -Lab $Lab -Path (Get-RrNotePath $Lab) -Text (Get-ScNoteText $Word (Get-PvAgo $Ago)) }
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

# A run that printed the lease $Id in $State with exit 0, and on stderr exactly the warning of -Line's command and
# -Key (Get-ScWarning; a refusal's by default), or nothing when -Line is empty.
function Get-RrProblems {
  param([Parameter(Mandatory)]$Run, [string]$Id = '', [string]$State = 'pending', [AllowEmptyString()][string]$Line = '', [string]$Key = 'note:refused')
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.ExitCode -ne 0) { $p.Add("Exit $($Run.ExitCode), not 0") }
  if ($Run.Json -isnot [hashtable]) { $p.Add('Stdout is not a lease document') }
  else {
    if ($Id -and $Run.Json['id'] -cne $Id) { $p.Add('Another lease was printed') }
    if ($Run.Json['state'] -cne $State) { $p.Add("The lease's state is not $State") }
    if ($State -ceq 'pending') { foreach ($k in 'reasons', 'expires_at', 'ssh') { if ($Run.Json.ContainsKey($k)) { $p.Add("The pending lease's document holds $k") } } }
  }
  $want = if ($Line) { (Get-ScWarning -Command $Line -Key $Key) + "`n" } else { '' }
  if (($Run.Stderr -replace "`r`n", "`n") -cne $want) { $p.Add($(if ($Line) { "Stderr is not exactly the one warning line of lease ${Line}: $($Run.Stderr.Length) characters, not $($want.Length)" } else { "Stderr is not empty: $($Run.Stderr.Length) characters" })) }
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
