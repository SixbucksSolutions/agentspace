#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the note a provisioning run leaves of why its host's setup failed (E1.14-T01-S08, #0529),
# run through the test seam (docs/operator.md, "The test seam"; docs/state.md, "The provisioning run's refused
# note"). The note is `run-refused` in the host's folder: one line, a UTC time, a space, one fixed sentence and one
# line feed. The sentence of a refused command is `AWS refused a command that sets this host up.`, and of every
# other cause `This host's setup failed: <word>.`, with the word not-listed, not-approved, unreadable, log, record,
# deploy, start, sync, bootstrap, gpu or place, or, from #0558, no-capacity with its type and zones, whose runs are in
# test-unmet-host-provision-capacity.ps1, or, from #0542, stack-refused, whose runs are in
# test-unmet-host-provision-refused.ps1. The refused cause's runs are in test-run-command-role.ps1; the lease CLI's
# reading of the note is ..\lease-cli\test-run-refused-note.ps1.
#
# A build before #0529 reports a FAIL for every result that expects a note of another cause than refused. A build of
# the story MUST pass every result line. From #0542 a `cloudformation deploy` that AWS denies leaves the note of
# stack-refused, not of deploy, so a build before it fails that one case. The note of deploy is shown by the cases of a
# lost sign-in and of an unreadable lease state file.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and the stand-ins of
# host-provision-common.ps1, makes one thing fail, or nothing, and then reads the note's bytes. A case that needs the
# home changed while a run works holds that run at a stand-in's hook. A note a case seeds is a file the case writes.
#
# The plants each result names, `rc11`, `rc12`, `sn1`, `sn3` to `sn9` and `sn13`, are in docs/conformance.md,
# "E1.14-T01-S08's cases and plants", and `sr1`, `sr2` and `sr18` in "E1.16-T01-S02's cases and plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every program under test reaches only the stand-ins. Every write, lock and attribute change is at a
# path the harness's assert checked. A failure reason never quotes a program's output or a note's text, and the
# instance IDs are made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-setup-note.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$pv = 'operator.md#provision'
$hostId = $script:HpHostId
$leaseId = '11111111-1111-4111-8111-111111111111'
$oldTime = '2026-01-01T00:00:00Z'
$startSteps = $script:HpRunHead
# A linux host's set-up that fails at its install, or at its bootstrap.
$installFails = @(Get-HpSetupLines -FailAt 'install')
$bootstrapFails = @(Get-HpSetupLines -FailAt 'bootstrap' -Why 'it ended with exit code 7')
$installFailed = 'run begun,deploy done,start done,setup begun,setup failed'
$bootstrapFailed = 'run begun,deploy done,start done,setup begun,setup part name=install,setup part name=patch,setup failed'
function New-SnSetupRule([string[]]$Lines) { @{ kind = 'ssh'; class = 'setup'; lines = $Lines } }
$ec2Error = 'An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: You are not authorized to perform this operation.'
$deployDenied = 'An error occurred (AccessDenied) when calling the CreateChangeSet operation: conformance-marker-denied'
$alreadyRunning = "agentspace: A provisioning run for 'agentspace' is already running."
function Get-Selected([string]$Name) { $Name -like $Case }

# ---- The note ------------------------------------------------------------------------------------------------------
function Get-SnNotePath($H) { Join-Path (Get-HpHostFolder $H 'agentspace') 'run-refused' }
function Get-SnSentence([string]$Word) { if ($Word -ceq 'refused') { 'AWS refused a command that sets this host up.' } else { "This host's setup failed: $Word." } }
function Get-SnNoteText([string]$Time, [string]$Word) { "$Time $(Get-SnSentence $Word)`n" }
# A note a case seeds, as an earlier run would have left it.
function Set-SnNote($H, [string]$Word, [string]$Time = $oldTime) { Write-HpFile -H $H -Path (Get-SnNotePath $H) -Text (Get-SnNoteText $Time $Word) }
# The note is there and is, byte for byte, the one line of $Word with a time of the run from $From to $To.
function Add-SnNoteProblems($P, $H, [string]$Word, [DateTime]$From, [DateTime]$To) {
  $f = Get-SnNotePath $H
  if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { $P.Add("No note is in the host's folder, not one of $Word"); return }
  $bytes = [IO.File]::ReadAllBytes($f)
  $text = [Text.Encoding]::UTF8.GetString($bytes)
  $time = if ($text.Length -ge 20) { $text.Substring(0, 20) } else { '' }
  if ($time -cnotmatch $script:HpTimeForm) { $P.Add('The note does not start with a UTC time'); return }
  if (-not (Test-HpSameBytes $bytes ([Text.UTF8Encoding]::new($false).GetBytes((Get-SnNoteText $time $Word))))) { $P.Add("The note is not, byte for byte, the time, a space, the sentence of $Word and one line feed") }
  if (-not (Test-HpTimeBetween $time $From $To)) { $P.Add('The note''s time is not the run''s') }
}
# A seeded note is still there, byte for byte.
function Add-SnKeptProblems($P, $H, [string]$Word, [string]$Time = $oldTime) {
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-SnNotePath $H)) ([Text.UTF8Encoding]::new($false).GetBytes((Get-SnNoteText $Time $Word))))) { $P.Add('The note that was there is not there byte for byte') }
}
function Add-SnNoNoteProblems($P, $H) { if (Test-Path -LiteralPath (Get-SnNotePath $H)) { $P.Add('A note is in the host''s folder') } }

# ---- The homes and the runs ----------------------------------------------------------------------------------------
function New-SnHostFolder($H) { New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $H -Path (Get-HpHostFolder $H 'agentspace')) | Out-Null }
# The scenario of a run for the host `agentspace`, whose stack is there with -Exists, with each answer of $Aws in
# place of the healthy one.
function Set-SnScenario($H, $S, [switch]$Exists, [hashtable]$Aws = @{}, [object[]]$Rules = @()) {
  $answers = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists:$Exists
  foreach ($k in $Aws.Keys) { $answers[$k] = $Aws[$k] }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $answers; rules = $Rules }
}
# A home with the host `agentspace` as a record in $State (none for $State empty), one pending lease and the healthy
# scenario.
function Initialize-SnHome {
  param($H, $S, [string]$State = 'creating', [hashtable]$Aws = @{}, [object[]]$Rules = @())
  $records = @()
  if ($State) { $records = @((New-HpRecord 'agentspace' $State $(if ($State -ceq 'ready') { $hostId } else { '' }) $oldTime)) }
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records $records)
  Set-HpLeases $H @((New-HpLeaseRecord -Id $leaseId))
  Set-SnScenario $H $S -Exists:($State -ceq 'ready') -Aws $Aws -Rules $Rules
}
function Invoke-SnProvision($H, $S) { Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 180 }
# With $Then, the end of a run that succeeded adds that line after it (docs/operator.md, provision, "When a run has ended").
function Add-SnLastLineProblems($P, $Run, [string]$Pattern, [string]$Then) {
  $lines = Get-HpLines $Run.Stderr
  if ($Then) {
    if ($lines.Count -eq 0 -or $lines[-1] -cne $Then) { $P.Add('The last line of stderr is not the one of a host that was not stopped') }
    $lines = @($lines | Select-Object -SkipLast 1)
  }
  if ($lines.Count -eq 0 -or $lines[-1] -cnotmatch $Pattern) { $P.Add('The last line of stderr is not the failure''s own message') }
}
# A run held at the hook `boot`, its set-up's ssh: $AtHook runs while it is held, and the run then goes on. Returns
# the run, or $null with a problem when the hook was never reached or the run had already ended.
function Invoke-SnHeldRun($P, $H, $S, [scriptblock]$AtHook) {
  $job = Start-HpOperatorJob -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 240
  $reached = Wait-HpHook -S $S -Name 'boot' -Job $job
  if ($reached) {
    try { & $AtHook } finally { Release-HpHook -H $H -S $S -Name 'boot' }
  }
  else { $P.Add('The run never reached the set-up') }
  Wait-HpOperatorJob $job
}
function Get-SnHeldRule { @{ kind = 'ssh'; class = 'setup'; hook = 'boot' } }

# ---- Step 1's failures, with the host's folder there ---------------------------------------------------------------
$earlyForms = @(
  @{ Key = 'not-listed'; Word = 'not-listed'; Say = 'a project with no record that the project list does not name'
    Projects = '{"version":0,"projects":[{"name":"other","approved":"2026-11-20"}]}'
    Message = '^agentspace: Project ''agentspace'' has no host and is not in .+, so no host is made for it\.\n$' }
  @{ Key = 'not-approved'; Word = 'not-approved'; Say = 'a project with no record whose entry approves linux/amd64 alone'
    Projects = '{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-26"}]}]}'
    Message = '^agentspace: Project ''agentspace'' has no host on linux/arm64, and .+ does not approve that platform for it, so no host is made for it\.\n$' }
  @{ Key = 'unreadable-list'; Word = 'unreadable'; Say = 'a project list that is not JSON'
    Projects = 'not json {'
    Message = '^agentspace: The project list .+ cannot be read: .+\.\n$' }
  @{ Key = 'unreadable-registry'; Word = 'unreadable'; Say = 'a host registry that is not JSON'
    Projects = '{"version":0,"projects":[{"name":"agentspace","approved":"2026-11-20"}]}'; Hosts = 'not json {'
    Message = '^agentspace: The host registry .+ cannot be read: .+\.\n$' }
)
foreach ($f in $earlyForms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${pv}: $($f.Say) fails provision as before and, the host's folder being there, leaves the note of $($f.Word) and writes nothing else (plants rc12-note-any-failure, sn1-only-refused, sn5-early-none)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-HpHome -H $h -ProjectsText ($f.Projects + "`n")
    if ($f.Hosts) { Set-HpHosts $h $f.Hosts }
    Set-HpLeases $h @((New-HpLeaseRecord -Id $leaseId))
    Set-SnScenario $h $s
    New-SnHostFolder $h
    $hostsBefore = Get-HpFileBytes (Get-HpHostsFile $h)
    $leasesBefore = Get-HpFileBytes (Get-HpLeasesFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($r.Stderr -cnotmatch $f.Message) { $p.Add('Stderr is not the one message of this failure') }
    if ($r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
    Add-SnNoteProblems $p $h $f.Word $t0 $t1
    if (@(Get-HpCalls $s).Count -gt 0) { $p.Add('A stand-in was started') }
    if (Test-Path -LiteralPath (Get-HpLogFile $h 'agentspace')) { $p.Add('A provision.log was made') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpHostsFile $h)) $hostsBefore)) { $p.Add('hosts.json was written') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpLeasesFile $h)) $leasesBefore)) { $p.Add('The lease state file was written') }
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'early-no-folder') {
  $name = "${pv}: step 1's failures, for a host with no folder, make none and write no note (plant sn4-early-makes-folder)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    foreach ($f in $earlyForms) {
      Initialize-HpHome -H $h -ProjectsText ($f.Projects + "`n")
      if ($f.Hosts) { Set-HpHosts $h $f.Hosts }
      Set-SnScenario $h $s
      $r = Invoke-SnProvision $h $s
      if ($r.TimedOut -or $r.ExitCode -ne 1 -or $r.Stderr -cnotmatch $f.Message) { $p.Add("$($f.Key): not exit 1 with the failure's message") }
      if (Test-Path -LiteralPath (Join-Path (Get-HpAgentspaceDir $h) 'hosts')) { $p.Add("$($f.Key): a hosts\ folder was made") }
    }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'early-held') {
  $name = "${pv}: a failure before the log, or at it, while another run holds provision.lock leaves the note that was there byte for byte (plant sn13-early-ignores-lock)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -State ''
    Write-HpFile -H $h -Path (Join-Path (Get-HpAgentspaceDir $h) 'projects.json') -Text "$($earlyForms[0].Projects)`n"
    Set-SnNote $h 'sync'
    $p = New-HpProblems
    $held = Hold-HpLock -H $h -Path (Get-HpLockFile $h 'agentspace')
    try {
      $r = Invoke-SnProvision $h $s
      Add-HpRunProblems $p $r 1
      if ($r.Stderr -cnotmatch $earlyForms[0].Message) { $p.Add('Step 1: stderr is not the one message of the refusal') }
      Add-SnKeptProblems $p $h 'sync'
      Write-HpFile -H $h -Path (Join-Path (Get-HpAgentspaceDir $h) 'projects.json') -Text "$($earlyForms[3].Projects)`n"
      New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Get-HpLogFile $h 'agentspace')) | Out-Null
      $r = Invoke-SnProvision $h $s
      Add-HpRunProblems $p $r 1
      if ($r.Stderr -cnotmatch '^agentspace: Cannot open the provisioning log ') { $p.Add('The log: stderr is not the log''s message') }
      Add-SnKeptProblems $p $h 'sync'
    } finally { $held.Dispose() }
    Write-HpProblems $name $p
  }
}

# ---- The log and the lock ------------------------------------------------------------------------------------------
if (Get-Selected 'log-folder') {
  $name = "${pv}: a run that cannot open its log fails as before and leaves the note of log (plants rc12-note-any-failure, sn1-only-refused, sn5-early-none)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Get-HpLogFile $h 'agentspace')) | Out-Null
    $hostsBefore = Get-HpFileBytes (Get-HpHostsFile $h)
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($r.Stderr -cnotmatch '^agentspace: Cannot open the provisioning log .+: .+\.\n$') { $p.Add('Stderr is not the log''s one message') }
    Add-SnNoteProblems $p $h 'log' $t0 $t1
    if (@(Get-HpCalls $s).Count -gt 0) { $p.Add('A stand-in was started') }
    if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpHostsFile $h)) $hostsBefore)) { $p.Add('hosts.json was written') }
    if (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held') }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'log-lock') {
  $name = "${pv}: a run whose provision.lock cannot be opened, a folder being at its path, fails as before and leaves the note of log (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Get-HpLockFile $h 'agentspace')) | Out-Null
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($r.Stderr -cnotmatch '^agentspace: Cannot take .+: .+\.\n$') { $p.Add('Stderr is not the lock''s one message') }
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne 'run failed') { $p.Add('The log is not the one run failed line') }
    Add-SnNoteProblems $p $h 'log' $t0 $t1
    Write-HpProblems $name $p
  }
}

# ---- Each step that ends a run -------------------------------------------------------------------------------------
$steps = @(
  @{ Key = 'deploy'; Word = 'stack-refused'; Say = 'a cloudformation deploy that AWS denies, which is no refused patch check'
    Aws = @{ 'cloudformation deploy' = @((New-HpStep '' "$deployDenied`n" 255)) }
    Shape = 'run begun,deploy aws,deploy refused,deploy failed'; Plants = 'sr1-cause-stays-deploy, sr2-print-unread, sr18-no-refused-line'
    Message = '^' + [regex]::Escape("agentspace: AWS refused stack 'agentspace-host-agentspace'. Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'.") + '$' }
  @{ Key = 'deploy-signin'; Word = 'deploy'; Say = 'a lost AWS sign-in at the stack''s existence check'
    Aws = @{ 'cloudformation describe-stacks' = @((New-HpStep '' 'Unable to locate credentials. You can configure credentials by running "aws login".' 255)) }
    Shape = 'run begun,deploy failed'; Message = '^' + [regex]::Escape($script:HpSignIn) + '$' }
  @{ Key = 'deploy-leases'; Word = 'deploy'; Say = 'a lease state file that cannot be read, where the deploy finds its type'
    Leases = 'not json {'
    Shape = 'run begun,deploy failed'; Message = '^agentspace: The lease state file .+ cannot be read: .+\.$' }
  @{ Key = 'start'; Word = 'start'; Say = 'a failed start'
    Aws = @{ 'ec2 describe-instances' = @((New-HpStep '' $ec2Error 254)) }
    Shape = 'run begun,deploy done,start failed'; Message = '^' + [regex]::Escape("agentspace: $ec2Error") + '$' }
  @{ Key = 'sync'; Word = 'sync'; Say = 'a set-up that fails at its install'
    Rules = @((New-SnSetupRule $installFails))
    Shape = $installFailed; Message = '^' + [regex]::Escape('agentspace: ' + (Get-HpSetupFailedReason 'install' 'it ended with exit code 100')) + '$' }
  @{ Key = 'bootstrap'; Word = 'bootstrap'; Say = 'a set-up that fails at its bootstrap'
    Rules = @((New-SnSetupRule $bootstrapFails))
    Shape = $bootstrapFailed; Message = '^' + [regex]::Escape('agentspace: ' + (Get-HpSetupFailedReason 'bootstrap' 'it ended with exit code 7')) + '$' }
)
foreach ($f in $steps) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${pv}: $($f.Say) fails provision $(if ($f.Word -ceq 'stack-refused') { 'with the message of a refused stack' } else { 'as before' }) and leaves the note of $($f.Word) (plants rc12-note-any-failure, sn1-only-refused$(if ($f.Plants) { ", $($f.Plants)" }))"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $rules = @(if ($f.Rules) { $f.Rules })
    $aws = if ($f.Aws) { $f.Aws } else { @{} }
    Initialize-SnHome $h $s -Aws $aws -Rules $rules
    if ($f.Leases) { Write-HpFile -H $h -Path (Get-HpLeasesFile $h) -Text $f.Leases }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-SnLastLineProblems $p $r $f.Message
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne $f.Shape) { $p.Add("The log's lines are not: $($f.Shape)") }
    Add-SnNoteProblems $p $h $f.Word $t0 $t1
    Write-HpProblems $name $p
  }
}

# ---- The host registry ---------------------------------------------------------------------------------------------
if (Get-Selected 'record-start') {
  $name = "${pv}: a registry write that fails as the run records its start fails provision as before and leaves the note of record (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s
    $file = Get-HpHostsFile $h
    [IO.File]::SetAttributes((Assert-ConformancePath -ConformanceHome $h -Path $file), [IO.FileAttributes]::ReadOnly)
    $t0 = [DateTime]::UtcNow
    try { $r = Invoke-SnProvision $h $s }
    finally { [IO.File]::SetAttributes((Assert-ConformancePath -ConformanceHome $h -Path $file), [IO.FileAttributes]::Normal) }
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    Add-SnLastLineProblems $p $r '^agentspace: Cannot write .+: the file could not be replaced: Windows error 5\.$'
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne 'run failed') { $p.Add('The log is not the one run failed line') }
    Add-SnNoteProblems $p $h 'record' $t0 $t1
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'record-end') {
  $name = "${pv}: a registry write that fails as the run records the host ready fails provision as before and leaves the note of record (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Rules @((Get-SnHeldRule))
    $file = Get-HpHostsFile $h
    $p = New-HpProblems
    $t0 = [DateTime]::UtcNow
    try { $r = Invoke-SnHeldRun $p $h $s { [IO.File]::SetAttributes((Assert-ConformancePath -ConformanceHome $h -Path $file), [IO.FileAttributes]::ReadOnly) } }
    finally { [IO.File]::SetAttributes((Assert-ConformancePath -ConformanceHome $h -Path $file), [IO.FileAttributes]::Normal) }
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $r 1
    Add-SnLastLineProblems $p $r '^agentspace: Cannot write .+: the file could not be replaced: Windows error 5\.$'
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne ('run begun,deploy done,start done,' + $script:HpSetupShape + ',record failed')) { $p.Add('The run did not end at record failed') }
    Add-SnNoteProblems $p $h 'record' $t0 $t1
    Write-HpProblems $name $p
  }
}
# A first run, a full one, records full_run_at and the fingerprint, so that the next run is a quick start.
function Invoke-SnFullRun($P, $H, $S) {
  Initialize-SnHome $H $S -State 'ready'
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  $r = Invoke-SnProvision $H $S
  $text = if (Test-Path -LiteralPath (Get-HpHostsFile $H)) { [IO.File]::ReadAllText((Get-HpHostsFile $H)) } else { '' }
  if ($r.TimedOut -or $r.ExitCode -ne 0 -or $text -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $P.Add('The first run, a full run, did not leave what a quick start needs') }
}
function Add-SnQuickProblems($P, $H, [int]$Before) {
  $new = @((Read-HpLog $H 'agentspace').Lines | Select-Object -Skip $Before)
  if (@($new | Where-Object { $_.Step -ceq 'quick' -and $_.Outcome -ceq 'begun' }).Count -ne 1) { $P.Add('The second run made no quick start') }
}
if (Get-Selected 'record-quick') {
  $name = "${pv}: a quick start that cannot record the host ready, hosts.lock being held, fails as before and leaves the note of record (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    Invoke-SnFullRun $p $h $s
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    $describe = New-HpDescribe
    $describe['hook'] = 'quick'
    Set-SnScenario $h $s -Exists -Aws @{ 'ec2 describe-instances' = @($describe) }
    $t0 = [DateTime]::UtcNow
    $job = Start-HpOperatorJob -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 180
    $reached = Wait-HpHook -S $s -Name 'quick' -Job $job
    $held = $null
    try {
      if ($reached) {
        $held = Hold-HpLock -H $h -Path (Join-Path (Get-HpAgentspaceDir $h) 'hosts.lock')
        Release-HpHook -H $h -S $s -Name 'quick'
      }
      else { $p.Add('The second run never asked for the instance') }
      $r = Wait-HpOperatorJob $job
    } finally { if ($held) { $held.Dispose() } }
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $r 1
    Add-SnLastLineProblems $p $r '^agentspace: The host registry''s lock .+ is held by another program; try again\.$'
    Add-SnQuickProblems $p $h $before
    Add-SnNoteProblems $p $h 'record' $t0 $t1
    Write-HpProblems $name $p
  }
}

# ---- A placement that fails ----------------------------------------------------------------------------------------
if (Get-Selected 'place-call') {
  $name = "${pv}: a placement that fails as a whole, the lease state lock being held, warns and exits 0 as before and leaves the note of place (plants rc12-note-any-failure, sn1-only-refused, sn8-place-none)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -State 'ready' -Rules @((Get-SnHeldRule))
    $p = New-HpProblems
    $held = $null
    $t0 = [DateTime]::UtcNow
    try {
      $job = Start-HpOperatorJob -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 240
      if (Wait-HpHook -S $s -Name 'boot' -Job $job) {
        $held = Hold-HpLock -H $h -Path (Join-Path $h.StateDir 'leases.lock')
        Release-HpHook -H $h -S $s -Name 'boot'
      }
      else { $p.Add('The run never reached the set-up') }
      $r = Wait-HpOperatorJob $job
    } finally { if ($held) { $held.Dispose() } }
    $t1 = [DateTime]::UtcNow
    Add-HpRunProblems $p $r 0
    Add-SnLastLineProblems $p $r '^agentspace: The pending leases of ''agentspace'' could not be placed: .+; the next run places them\.$' -Then (Get-HpNotStoppedLine $h (Get-HpLeaseLockHeld $h))
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne "$startSteps,place failed,run done") { $p.Add("The log's lines are not: $startSteps, place failed, run done") }
    Add-SnNoteProblems $p $h 'place' $t0 $t1
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'place-lease') {
  $name = "${pv}: a lease that cannot be placed, a person's file being at its alias, exits 0 as before and leaves the note of place (plants rc12-note-any-failure, sn1-only-refused, sn8-place-none)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -State 'ready'
    Write-HpFile -H $h -Path (Get-HpAliasFile $h "agentspace-agentspace-$($leaseId.Substring(0, 8))") -Text "# a person's own file`nHost mine`n"
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    $t1 = [DateTime]::UtcNow
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne "$startSteps,place done placed=0,place failed,run done") { $p.Add("The log's lines are not: $startSteps, place done placed=0, place failed, run done") }
    Add-SnNoteProblems $p $h 'place' $t0 $t1
    Write-HpProblems $name $p
  }
}

# ---- A run that ends with no failure -------------------------------------------------------------------------------
if (Get-Selected 'removed') {
  $name = "${pv}: a full run that ends with no failure removes the note that was there (plant rc11-note-kept)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s
    Set-SnNote $h 'bootstrap'
    $r = Invoke-SnProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne "$startSteps,place done placed=1,run done") { $p.Add("The log's lines are not those of a run that placed its lease, run done last") }
    Add-SnNoNoteProblems $p $h
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'removed-quick') {
  $name = "${pv}: a quick start that ends with no failure removes the note that was there (plant rc11-note-kept)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    Invoke-SnFullRun $p $h $s
    $before = @((Read-HpLog $h 'agentspace').Lines).Count
    Set-SnNote $h 'start'
    Set-SnScenario $h $s -Exists
    $r = Invoke-SnProvision $h $s
    Add-HpRunProblems $p $r 0
    Add-SnQuickProblems $p $h $before
    Add-SnNoNoteProblems $p $h
    Write-HpProblems $name $p
  }
}
# One lease of size xl, which a host of m9g.xlarge does not meet, added while the run is held at its set-up, after
# the deploy chose the host's size.
function New-SnXlLease([string]$Id) { $l = New-HpLeaseRecord -Id $Id; $l['size'] = 'xl'; $l }
$xlId = '22222222-2222-4222-8222-222222222222'
$afterForms = @(
  @{ Key = 'left'; Say = 'a lease that placement leaves pending'; First = @(); Added = @((New-SnXlLease $xlId)); Shape = 'place done placed=0,place left'; Tag = '(plants rc11-note-kept, sn9-left-is-failure)' }
  @{ Key = 'refused-lease'; Say = 'a lease that placement answers unsatisfiable'; First = @((New-HpLeaseRecord -Id $leaseId)); Added = @((New-HpLeaseRecord -Id $leaseId), (New-SnXlLease $xlId)); Shape = 'place done placed=1,place refused'; Tag = '(plant rc11-note-kept)' }
)
foreach ($f in $afterForms) {
  if (-not (Get-Selected $f.Key)) { continue }
  $name = "${pv}: $($f.Say) is no failure of the run: it removes the note that was there and writes none $($f.Tag)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Rules @((Get-SnHeldRule))
    Set-HpLeases $h $f.First
    Set-SnNote $h 'place'
    $p = New-HpProblems
    $r = Invoke-SnHeldRun $p $h $s { Set-HpLeases $h $f.Added }
    Add-HpRunProblems $p $r 0
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne "$startSteps,$($f.Shape),run done") { $p.Add("The log's lines are not: $startSteps, $($f.Shape), run done") }
    Add-SnNoNoteProblems $p $h
    Write-HpProblems $name $p
  }
}

# ---- The note's life ---------------------------------------------------------------------------------------------------
if (Get-Selected 'held-run') {
  $name = "${pv}: a run that finds provision.lock held logs its one run failed line as before and leaves the note that was there byte for byte (plant sn6-held-lock-notes)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s
    Set-SnNote $h 'sync'
    $held = Hold-HpLock -H $h -Path (Get-HpLockFile $h 'agentspace')
    try { $r = Invoke-SnProvision $h $s } finally { $held.Dispose() }
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    if ($r.Stderr -cne "$alreadyRunning`n") { $p.Add('Stderr is not exactly the message of a run already running') }
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne 'run failed') { $p.Add('The log is not the one run failed line') }
    Add-SnKeptProblems $p $h 'sync'
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'replaced') {
  $name = "${pv}: a later run that fails anew replaces the note with its own cause and time (plants rc12-note-any-failure, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Aws @{ 'ec2 describe-instances' = @((New-HpStep '' $ec2Error 254)) }
    $p = New-HpProblems
    $t0 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    Add-HpRunProblems $p $r 1
    Add-SnNoteProblems $p $h 'start' $t0 ([DateTime]::UtcNow)
    Set-SnScenario $h $s -Exists -Rules @((New-SnSetupRule $bootstrapFails))
    $t2 = [DateTime]::UtcNow
    $r = Invoke-SnProvision $h $s
    Add-HpRunProblems $p $r 1
    Add-SnNoteProblems $p $h 'bootstrap' $t2 ([DateTime]::UtcNow)
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'kept-while-running') {
  $name = "${pv}: the note of the run before is there, byte for byte, while the next run works, and is removed as that run ends well (plants rc11-note-kept, sn3-removed-as-it-begins)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Rules @((Get-SnHeldRule))
    Set-SnNote $h 'sync'
    $p = New-HpProblems
    $r = Invoke-SnHeldRun $p $h $s { Add-SnKeptProblems $p $h 'sync' }
    Add-HpRunProblems $p $r 0
    Add-SnNoNoteProblems $p $h
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'future') {
  $name = "${pv}: a note whose time is not before the run's start, which no reader could tell from the run's own, is gone while the run works (plant sn7-same-second-kept)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Rules @((Get-SnHeldRule))
    Set-SnNote $h 'sync' ([DateTime]::UtcNow.AddDays(1).ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture))
    $p = New-HpProblems
    $r = Invoke-SnHeldRun $p $h $s { Add-SnNoNoteProblems $p $h }
    Add-HpRunProblems $p $r 0
    Add-SnNoNoteProblems $p $h
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'unwritable') {
  $name = "${pv}: a note that cannot be written or removed, a folder being at its path, is one note failed line in the log and changes no exit code and no message (plants rc11-note-kept, sn1-only-refused)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-SnHome $h $s -Rules @((New-SnSetupRule $bootstrapFails))
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Get-SnNotePath $h)) | Out-Null
    $p = New-HpProblems
    $r = Invoke-SnProvision $h $s
    Add-HpRunProblems $p $r 1
    Add-SnLastLineProblems $p $r ('^' + [regex]::Escape('agentspace: ' + (Get-HpSetupFailedReason 'bootstrap' 'it ended with exit code 7')) + '$')
    $failed = "$bootstrapFailed,note failed"
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne $failed) { $p.Add("The failed run's log lines are not: $failed") }
    Set-SnScenario $h $s -Exists
    $r = Invoke-SnProvision $h $s
    Add-HpRunProblems $p $r 0
    if ((Get-HpLogShape (Read-HpLog $h 'agentspace')) -cne "$failed,$startSteps,place done placed=1,note failed,run done") { $p.Add('The successful run''s log does not hold one note failed line just before run done') }
    if (-not (Test-Path -LiteralPath (Get-SnNotePath $h) -PathType Container)) { $p.Add('The folder at the note''s path was removed or replaced') }
    Write-HpProblems $name $p
  }
}

# ---- A Windows host's causes (#0652's W8) ---------------------------------------------------------------------------
if (Get-Selected 'windows-cause') {
  $name = "${pv}: a windows/amd64 set-up that fails at a step of the bootstrap's leaves the note of bootstrap, and at a step of the sync's alone the note of sync (plant tw20-bootstrap-cause)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    $stack = 'agentspace-windows-amd64-host-agentspace'
    foreach ($pair in @(@('git', 'bootstrap'), @('tools', 'bootstrap'), @('cloudwatch', 'sync'), @('install', 'sync'), @('patch', 'sync'))) {
      $record = '{"project":"agentspace","platform":"windows/amd64","stack":"' + $stack + '","state":"ready","instance_id":"' + $hostId + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
      Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
      $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId -Exists
      $aws['cloudformation describe-stacks'] = @((New-HpStack $stack 'UPDATE_COMPLETE' $hostId 'm8a.4xlarge'))
      Set-HpScenario -H $h -S $s -LockProject 'agentspace.windows-amd64' -Scenario @{ aws = $aws; zone = $script:HpWindowsZone; setup = @(@{ lines = @(Get-HpSetupLines -Platform 'windows/amd64' -FailAt $pair[0]) }) }
      $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64') -Extra @{ AGENTSPACE_TIMEZONE = $script:HpWindowsZone } -Timeout 180
      Add-HpRunProblems $p $r 1
      $note = Join-Path (Get-HpHostFolder $h 'agentspace.windows-amd64') 'run-refused'
      $text = if (Test-Path -LiteralPath $note -PathType Leaf) { [IO.File]::ReadAllText($note) } else { '' }
      if ($text -cnotmatch ("\A\S+ This host's setup failed: " + $pair[1] + "\.\n\z")) { $p.Add("A failure at the step $($pair[0]) did not leave the note of $($pair[1])") }
    }
    Write-HpProblems $name $p
  }
}

Exit-ConformanceRun
