#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `provision` for a host that has run to its end (docs/operator.md,
# "provision", "The host registry, as the operator uses it", "The operator's folder, one per command",
# "The test seam", "Which checks show it"), run through the test seam. Card #0156 (E0.07-T04-S02), the
# bootstrap-and-provision writer's file for the successful runs. Its failed runs, its first steps and
# its place_pending are in test-unmet-host-provision-failures.ps1, test-unmet-host-provision-start.ps1
# and test-unmet-host-provision-place.ps1.
#
# EXPECTED TO FAIL AGAINST v0.06's OPERATOR, which has no `provision`, no `-Host` and no `bootstrap`:
# every case reports a FAIL there. A v0.07 build MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) and writes
# into it the host registry, the project list, the stack parameters file, the public key, and a fake
# localswim receipt and Bot credential. A stand-in `aws`, `ssh`, `scp` and `go` (conformance/operator/
# host-provision-common.ps1) log each call with its arguments, snapshot hosts.json at the moment of the
# call, record the ssh's standard input, and answer from a scenario. `go` is found through a PATH of
# the check's own, so no case starts the real `go`. sync's step 7 builds only when C:\Projects\localswim
# exists (operator.md, sync, step 7), and the `go` stand-in runs with that folder as its working folder, so a
# case that shows the build MUST report SKIPPED, naming the folder, when the folder is absent. That is one
# Test-Path -PathType Container on it; no case lists, reads or writes anything in it. The cases check the
# calls in order, the record at each of them, the log, the streams, the exit code, provision.lock held
# for the whole run, and the operator's folder.
#
#   1. A new host's first run (a listed project with no record): the calls in order across the steps;
#      the record `creating` at the run's start, its instance ID removed and written again by the
#      deploy step, then `ready` with the ID and the run's start time, and from v0.10 the run's
#      `last_success_at` (D77), since it placed every pending lease; the log's lines; the sign-in
#      line last; every ssh and scp naming agentspace-host.<project>; one operator\<hex>\ folder for
#      the deploy and the sync, named to the stand-ins and removed at the end; provision.lock held at
#      every call and released at the end; -Quiet.
#   2. The special `provision -Host swimcoach` cases ended with D128 (E1.0-T05-S01): swimcoach's host
#      is a host like any other, and sections 3 and 4 cover a run for any host with a record.
#   3. A run for a project with a record, whatever the project list holds: a `failed` record goes to
#      `creating` and on to `ready`; a project list that is not valid does not stop it.
#   4. The ready-host rule: a `ready` record only has `last_attempt_at` written at the run's start, is
#      never `creating`, keeps `ready`, and has a learned `instance_id` written; a deploy that reads
#      neither the public key nor the stack parameters file for a stack that exists; no sign-in line.
#   5. A full run of a linux/arm64 and of a windows/amd64 host leaves the boot disk as AWS made it
#      (D230 X1): no AWS call about a volume, no `boot-disk` line in the log and no warning of one.
#   6. The log's seconds (D244 B10; E1.19-T01-S03, #0648): every `done` line says how long its step took, ` seconds=<n>`,
#      and no other line does; a case that holds `cloudformation deploy` for over 3 seconds reads them. Its plant is
#      rz5-no-seconds (conformance/operator/plants, "The v1.19 resize plants").
#   7. A linux host's set-up over two connections (#0647; D244 B3, D245 P3), on linux/arm64 and linux/amd64: the
#      whole log of a good run, the calls, the connection's command, the archive on its input (its form, order and
#      hashes, and no private key or token in it), the host's lines printed nowhere, and a patch run that failed.
#      With `go` and C:\Projects\localswim: that the two connections are open at once, and the CLI that the second
#      one is given. A windows/amd64 host is set up in the same way (section 5 and test-unmet-resync-warnings.ps1).
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. A failure reason never quotes the program's
# output. Every instance ID is made up. `ssh-keygen` and `go` have no seam (operator.md, Q30): the real
# `ssh-keygen.exe` makes the operator's key and certificate against the throwaway CA, and the `go` that
# runs is the stand-in on the check's PATH. What the seam cannot reach, a real key exchange, sshd's trust
# of the CA, a real instance, a real `go build`, is for E0.07-T05-S01's live check.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-provision.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$stack = 'agentspace-host-agentspace'
$alias = 'agentspace-host.agentspace'
$signInLine = 'If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see "Signing in on a new host" in the agentspace README.'
# A host of either system is set up over two connections.
$startSteps = $script:HpRunHead + ',place done placed=0,run done'
$windowsSteps = $script:HpWindowsRunHead + ',place done placed=0,run done'

# The record of the project at the registry snapshot of call $N.
function Get-Rec($S, [int]$N) { Get-HpRecordFromText (Get-HpSnapshotText $S $N) 'agentspace' }
function Get-SwRec($S, [int]$N) { Get-HpRecordFromText (Get-HpSnapshotText $S $N) 'swimcoach' }
# The first call of a name, as the stand-in saw it.
function Find-Call($Calls, [string]$Name) { @($Calls | Where-Object { (Get-HpCallName $_) -eq $Name }) | Select-Object -First 1 }
# What a record holds, as one comparable text: the members in the table's order.
function Format-Rec($R) {
  if ($null -eq $R) { return '(none)' }
  (@('project', 'stack', 'state', 'instance_id', 'last_attempt_at', 'last_success_at') | ForEach-Object { if ($R.ContainsKey($_)) { "$_=$(ConvertTo-ConformanceMasked $R[$_])" } }) -join ' '
}
# The lines of one run the stand-ins saw, for the ssh and scp alias checks.
function Add-AliasProblems($Problems, $Calls, [string]$Want) {
  if (@($Calls | Where-Object { $_['kind'] -in 'ssh', 'scp' }).Count -eq 0) { $Problems.Add('No ssh or scp was started') }
  foreach ($c in @($Calls | Where-Object { $_['kind'] -in 'ssh', 'scp' })) {
    if ($c['alias'] -cne $Want) { $Problems.Add("Call $($c['n']) ($($c['kind'])) names '$($c['alias'])', not '$Want'"); break }
  }
}

# ---- The log's seconds (D244 B10; #0648) ----------------------------------------------------------
# The stand-in aws holds `cloudformation deploy` at a hook for over 3 seconds, so that `deploy done`, which is
# measured from `run begun`, has at least 3. No localswim checkout is needed, so this case runs everywhere.
Invoke-HpInHome -Name "${sec}: the log's seconds" -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId
  $aws['cloudformation deploy'] = @((New-HpStep "deploy-out`n" -Hook 'deploy'))
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; rules = @() }
  $job = Start-HpOperatorJob -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $reached = Wait-HpHook -S $s -Name 'deploy' -Job $job
  if ($reached) {
    Start-Sleep -Milliseconds 3500
    Release-HpHook -H $h -S $s -Name 'deploy'
  }
  $r = Wait-HpOperatorJob $job
  $log = Read-HpLog $h 'agentspace'
  $p = New-HpProblems
  if (-not $reached) { $p.Add('The run never called cloudformation deploy') }
  Add-HpRunProblems $p $r 0
  Add-HpSecondsProblems $p $log.Lines
  $deployed = @($log.Lines | Where-Object { $_.Step -ceq 'deploy' -and $_.Outcome -ceq 'done' })
  $ran = @($log.Lines | Where-Object { $_.Step -ceq 'run' -and $_.Outcome -ceq 'done' })
  if ($deployed.Count -ne 1 -or $null -eq $deployed[0].Seconds -or $deployed[0].Seconds -lt 3) { $p.Add('deploy done does not have seconds=<n> of 3 or more, though its cloudformation deploy took over 3 seconds') }
  elseif ($ran.Count -ne 1 -or $null -eq $ran[0].Seconds -or $ran[0].Seconds -lt $deployed[0].Seconds) { $p.Add('run done''s seconds are not at least deploy done''s') }
  Write-HpProblems "${sec}: a done line says how long its step took in whole seconds: with cloudformation deploy held for over 3 seconds, deploy done has seconds=3 or more and run done at least that (D244 B10; plant rz5-no-seconds)" $p
}

# ---- 1. A new host's first run --------------------------------------------------------------------
Invoke-HpInHome -Name "${sec}: a new host's first run" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  $token = New-HpFakeLocalswim -H $h
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws }
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -WithGo
  $t1 = [DateTime]::UtcNow
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h 'agentspace'
  $lines = Get-HpLines $r.Stderr

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stdout -cne "deploy-out`n") { $p.Add('Stdout is not the deploy''s own stdout alone') }
  Write-HpProblems "${sec}: a listed project with no record is made: exit 0, and the steps' stdout passes through (provision, Stdout)" $p

  # The steps in order, as one list of calls. The set-up's connection and the CLI's build and connection run beside
  # each other, and the token push beside the host's bootstrap, so those four come in no fixed order, but for the build
  # before the connection that sends it and the push after the set-up's connection.
  $want = @('aws cloudformation describe-stacks', 'aws ssm get-parameter', 'aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks', 'aws ec2 create-tags') + @(1..2 | ForEach-Object { 'aws ec2 describe-instances' })
  $got = @(Get-HpSequence $calls)
  $p = New-HpProblems
  if ($got.Count -ne $want.Count + 4) { $p.Add("There were $($got.Count) calls, not $($want.Count + 4)") }
  else {
    if (($got[0..($want.Count - 1)] -join ',') -cne ($want -join ',')) { $p.Add('The stack''s calls and the start and wait are not the calls before the set-up, in order') }
    $middle = @($got[$want.Count..($want.Count + 3)])
    if ((@($middle | Sort-Object) -join ',') -cne 'go,ssh:localswim,ssh:push,ssh:setup') { $p.Add("The four calls after the start and wait are not the set-up's connection, the build, the CLI's connection and the token push (they are: $($middle -join ','))") }
    elseif ([Array]::IndexOf($middle, 'go') -gt [Array]::IndexOf($middle, 'ssh:localswim')) { $p.Add('The CLI''s connection came before the build') }
    elseif ([Array]::IndexOf($middle, 'ssh:push') -lt [Array]::IndexOf($middle, 'ssh:setup')) { $p.Add('The token push came before the set-up''s connection') }
  }
  foreach ($m in (Get-HpPatchWaitProblems $calls $script:HpHostId -Deploy Create -Waits 0)) { $p.Add($m) }
  Write-HpProblems "${sec}: the steps run in order: the existence check, the read of the linux/arm64 image's public parameter (pin L2), the deploy, the instance ID read, the host's name set in the EC2 console, the start and wait, then the set-up's connection beside the CLI's build and connection, and the token push after it, with no patch wait of the laptop's own (steps 4 to 7; #0647; plant nt3-deploy-unnamed)" $p

  $p = New-HpProblems
  Add-AliasProblems $p $calls $alias
  Write-HpProblems "${sec}: every ssh of the run, the set-up's, the CLI's and the push, names the host's own alias agentspace-host.<project> (steps 6 and 7)" $p

  if ($calls.Count -eq 0) { Write-ConformanceResult -Name "${sec}: the registry's records and the log of a first run" -Status FAIL -Reason 'No stand-in was started, so the run never reached a step'; return }
  $first = @($calls)[0]
  $rec1 = Get-Rec $s $first['n']
  $p = New-HpProblems
  if ($null -eq $rec1) { $p.Add('No record in the registry at the run''s first call') }
  else {
    if ($rec1['state'] -cne 'creating') { $p.Add("The record is '$($rec1['state'])' at the first call, not creating") }
    if ($rec1['stack'] -cne $stack) { $p.Add('The record names another stack') }
    if ($rec1.ContainsKey('instance_id')) { $p.Add('The record holds an instance ID before the deploy step') }
    if (-not $rec1.ContainsKey('last_attempt_at') -or -not (Test-HpTimeBetween $rec1['last_attempt_at'] $t0 $t1)) { $p.Add('last_attempt_at is missing, not in the UTC form, or not the time of the run''s start') }
    if (($rec1.Keys | Sort-Object) -join ',' -cne 'last_attempt_at,project,stack,state') { $p.Add('The record holds members other than project, stack, state and last_attempt_at') }
  }
  if ((Get-HpSnapshotText $s $first['n']) -and (Get-SwRec $s $first['n'])['instance_id'] -cne $script:HpBoxId) { $p.Add('swimcoach''s record changed') }
  Write-HpProblems "${sec}: step 3 adds the record {project, stack agentspace-host-<project>, state creating} with last_attempt_at set to the run's start, before any call (step 3; D44, D55)" $p
  $la = if ($rec1) { $rec1['last_attempt_at'] } else { '' }

  $stackCalls = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws cloudformation describe-stacks' })
  $dsc = @($calls | Where-Object { (Get-HpCallName $_) -eq 'aws ec2 describe-instances' })
  $p = New-HpProblems
  if ($stackCalls.Count -lt 2 -or $dsc.Count -lt 1) { $p.Add('The calls the record is read at were not made') }
  else {
    $r3 = Get-Rec $s $stackCalls[1]['n']
    if ($null -eq $r3 -or $r3.ContainsKey('instance_id')) { $p.Add('The instance ID was not removed from the record before the deploy step read it from the stack (deploy, step 5)') }
    $r4 = Get-Rec $s $dsc[0]['n']
    if ($null -eq $r4 -or $r4['instance_id'] -cne $script:HpHostId) { $p.Add('The record does not hold the instance ID the deploy step read, by the start step') }
    if ($null -eq $r4 -or $r4['state'] -cne 'creating') { $p.Add('The state is not creating while the run works') }
    if ($null -ne $r4 -and $r4['last_attempt_at'] -cne $la) { $p.Add('last_attempt_at changed during the run') }
  }
  $setupCall = @(Get-HpSetupCalls $calls) | Select-Object -First 1
  if ($setupCall) {
    $rb = Get-Rec $s $setupCall['n']
    if ($null -eq $rb -or $rb['state'] -cne 'creating' -or $rb['instance_id'] -cne $script:HpHostId) { $p.Add('The record is not creating with its instance ID while the host is set up') }
  } else { $p.Add('No connection of the set-up was made') }
  Write-HpProblems "${sec}: the deploy step removes the instance ID and writes the stack's again (so it is missing at the read and present after), and the state stays creating until step 8, with last_attempt_at left as step 3 wrote it (steps 4 and 8; deploy, step 5)" $p

  # From v0.10 the run, having placed every pending lease (here none), ends by writing the record's
  # last_success_at, the time it ended, after last_attempt_at (step 9's end; state.md, The last
  # success; D77, pins P22 to P24). Its value is the run's clock, so it is read from the file and
  # checked to lie within the run and at or after last_attempt_at.
  $final = Get-HpRecordFromText ([IO.File]::ReadAllText((Get-HpHostsFile $h))) 'agentspace'
  $ls = if ($final -and $final.ContainsKey('last_success_at')) { [string]$final['last_success_at'] } else { '' }
  $host8 = New-HpRecord 'agentspace' 'ready' $script:HpHostId $la
  $host9 = $host8.Substring(0, $host8.Length - 1) + ',"last_success_at":"' + $ls + '"}'
  $wantBytes = [Text.UTF8Encoding]::new($false).GetBytes((Get-HpHostsText -BoxId $script:HpBoxId -Records @($host9)))
  $p = New-HpProblems
  if ($ls -eq '') { $p.Add('The record holds no last_success_at, though the run placed every pending lease (there were none)') }
  else {
    $lsAt = ConvertFrom-HpTime $ls
    $laAt = ConvertFrom-HpTime $la
    if ($null -eq $lsAt -or -not (Test-HpTimeBetween $ls $t0 $t1)) { $p.Add('last_success_at is not in the UTC form, or not a time within the run') }
    elseif ($null -eq $laAt -or $lsAt -lt $laAt) { $p.Add('last_success_at is before last_attempt_at') }
  }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpHostsFile $h)) $wantBytes)) { $p.Add("hosts.json is not swimcoach's record unchanged and the host's: ready, instance_id the stack's, last_attempt_at the run's start, last_success_at last ($(Format-Rec $final)); written compact, UTF-8, one LF") }
  Write-HpProblems "${sec}: step 8 records the host ready with the instance ID the deploy read and last_attempt_at left as step 3 wrote it, step 9's end adds last_success_at at or after it, and no other record changes (steps 8 and 9; D77)" $p

  $p = New-HpProblems
  if ($null -eq $log.Bytes) { $p.Add('There is no provision.log') }
  else {
    if ($log.Bytes.Length -ge 3 -and $log.Bytes[0] -eq 0xEF -and $log.Bytes[1] -eq 0xBB -and $log.Bytes[2] -eq 0xBF) { $p.Add('The log starts with a byte order mark') }
    if ($log.Bytes[$log.Bytes.Length - 1] -ne 10) { $p.Add('The log does not end in a line feed') }
    if ($log.Bytes -contains 13) { $p.Add('The log holds a carriage return') }
    $shape = Get-HpLogShape $log
    if ($shape -cne $startSteps) { $p.Add("The log's lines are not: $startSteps") }
    # A raw line is masked before it is quoted (#0240), and then its non-printable characters are replaced.
    foreach ($l in $log.Lines) {
      if (-not $l.Ok) { $p.Add("A log line is not <time> <step> <outcome>: '$((ConvertTo-HpMasked $l.Raw) -replace '[^\x20-\x7E]', '?')'"); break }
      if (-not (Test-HpTimeBetween $l.Time $t0 $t1)) { $p.Add("The time of a '$($l.Step) $($l.Outcome)' line is not the time it was written, in UTC"); break }
    }
    $begun = @($log.Lines | Where-Object { $_.Step -eq 'run' -and $_.Outcome -eq 'begun' })
    if ($begun.Count -eq 1 -and $begun[0].Rest -ne '') { $p.Add('The run begun line holds more than <time> run begun') }
    if (@($log.Lines | Where-Object { $_.Outcome -eq 'done' -and $_.Step -ne 'place' -and $_.Rest -ne '' }).Count -gt 0) { $p.Add('A done line holds text after its outcome, which only place done placed=<n> and the seconds do') }
    Add-HpSecondsProblems $p $log.Lines
    $cli = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'part' -and $_.Rest -cmatch '^ name=localswim seconds=\d+$' })
    if ($cli.Count -ne 1) { $p.Add("There are $($cli.Count) setup part name=localswim lines, not 1") }
    else {
      $names = @($log.Lines | ForEach-Object { "$($_.Step) $($_.Outcome)" + $(if ($_.Rest -cmatch '^ name=([a-z0-9-]+) ') { " $($Matches[1])" } else { '' }) })
      $at = [Array]::IndexOf($names, 'setup part localswim')
      if ($at -le [Array]::IndexOf($names, 'setup begun') -or $at -ge [Array]::IndexOf($names, 'setup done')) { $p.Add('The CLI''s part is not between setup begun and setup done') }
    }
  }
  Write-HpProblems "${sec}: the log holds one line per step in order, run begun, deploy, start, the set-up's lines, record, place done placed=0, run done, each <time> <step> <outcome> in UTC, every done line with its seconds=<n>, a setup part line with the host's own and no other line, run done's no smaller than any step's, UTF-8 with no byte order mark and one LF each (its log; D244 B10; plant rz5-no-seconds)" $p

  $p = New-HpProblems
  if ($lines.Count -eq 0 -or $lines[0] -cne 'Provisioning the host of ''agentspace''...') { $p.Add('The first line of stderr is not Provisioning the host of ''agentspace''...') }
  $iDeploy = [Array]::IndexOf($lines, "Deploying stack '$stack' in us-east-2...")
  $iInst = [Array]::IndexOf($lines, "Instance: $($script:HpHostId)")
  $iBegin = [Array]::IndexOf($lines, 'Setting the host up...')
  $iSetUp = [Array]::IndexOf($lines, "Set up: $($script:HpHostId)")
  $iRec = [Array]::IndexOf($lines, 'Recorded the host of ''agentspace'' as ready.')
  if (-not (0 -lt $iDeploy -and $iDeploy -lt $iInst -and $iInst -lt $iBegin -and $iBegin -lt $iSetUp -and $iSetUp -lt $iRec)) { $p.Add('stderr does not hold Provisioning, Deploying stack, Instance: <id>, Setting the host up..., Set up: <id> and Recorded the host ... as ready., in that order') }
  Write-HpProblems "${sec}: stderr carries the run's own messages in order, ending with Recorded the host of '<project>' as ready. (steps 3, 4, 7 and 8)" $p

  $p = New-HpProblems
  if ($lines.Count -lt 2 -or $lines[-2] -cne $signInLine) { $p.Add('The last line of the run''s own on stderr is not the sign-in line') }
  if ($lines.Count -lt 1 -or $lines[-1] -cne (Get-HpNotStoppedLine $h)) { $p.Add('The line after the run''s own is not that the host was not stopped, for want of a lease state file') }
  if ($iRec -ge 0 -and ($lines.Count - 2) -le $iRec) { $p.Add('The sign-in line does not come after Recorded') }
  Write-HpProblems "${sec}: a host that was not ready ends with the sign-in line as the run's last line (step 10; D52)" $p

  $p = New-HpProblems
  $notHeld = @($calls | Where-Object { $_['lockHeld'] -ne $true })
  if ($notHeld.Count -gt 0) { $p.Add("provision.lock was not held at call $($notHeld[0]['n']) of $($calls.Count)") }
  if (-not (Test-Path -LiteralPath (Get-HpLockFile $h 'agentspace') -PathType Leaf)) { $p.Add('provision.lock is not there after the run: the file is never deleted') }
  elseif (-not (Test-HpFreeLock (Get-HpLockFile $h 'agentspace'))) { $p.Add('provision.lock is still held after the run ended') }
  Write-HpProblems "${sec}: provision.lock is held at every call of the run and free once it ends, the file kept (step 2; state.md, The provisioning run's lock)" $p

  # The operator's folder: one for the whole run, named to the stand-ins.
  $p = New-HpProblems
  $deploy = Find-Call $calls 'aws cloudformation deploy'
  $tpl = if ($deploy) { $deploy['a'][([Array]::IndexOf($deploy['a'], '--template-file') + 1)] } else { '' }
  $hexes = [System.Collections.Generic.List[string]]::new()
  $goCall = Find-Call $calls 'go'
  if ($tpl) { $hexes.Add([string](Get-HpOperatorHex $h $tpl)) }
  if ($goCall) { $hexes.Add([string](Get-HpOperatorHex $h $goCall['a'][([Array]::IndexOf($goCall['a'], '-o') + 1)])) }
  if ($hexes.Count -ne 2 -or ($hexes | Where-Object { -not $_ }).Count -gt 0) { $p.Add('The template and the build are not each under %USERPROFILE%\.agentspace\operator\<32 lowercase hex>\') }
  elseif (@($hexes | Select-Object -Unique).Count -ne 1) { $p.Add('The deploy and the set-up write into different folders: a run has one') }
  if ($goCall -and ((@($goCall['a'])[0..2] -join ' ') -cne 'build -trimpath -ldflags=-s -w')) { $p.Add('The build is not go build -trimpath -ldflags=-s -w') }
  if (@($calls | Where-Object { $_['kind'] -eq 'scp' }).Count -gt 0) { $p.Add('An scp was made: a linux host is sent its files in the set-up''s archive') }
  if ($deploy -and $deploy['paths'].Count -gt 0 -and ($deploy['paths'] | Where-Object { $_['arg'] -ceq $tpl -and $_['type'] -eq 'file' }).Count -eq 0) { $p.Add('The template was not a file at the time of the deploy call') }
  if ($tpl -and -not ($tpl -cmatch '\\agentspace\.yaml$')) { $p.Add('The template is not named agentspace.yaml') }
  if ($setupCall) {
    foreach ($m in (Get-HpArchiveProblems -H $h -Bytes (Get-HpStdin $s $setupCall['n']) -ClaudeMd $null -Secrets @($token))) { $p.Add($m) }
  }
  if (@(Get-HpOperatorFolders $h).Count -ne 0) { $p.Add('A folder under operator\ was left after the run ended') }
  Write-HpProblems "${sec}: the deploy and the set-up write into one operator\<hex>\ folder named to the stand-ins (the template, the build), box\system whole travels in the archive, and the folder is removed as the run ends (The operator's folder, one per command)" $p

  $p = New-HpProblems
  if ($deploy) {
    $key = ($script:HpKeyLine)
    $caPub = [IO.File]::ReadAllText((Join-Path $h.UserProfile '.agentspace\ca\agentspace_ca.pub')).Trim()
    $caKey = ($caPub -split '\s+')[0..1] -join ' '
    $wantA = @('cloudformation', 'deploy', '--region', 'us-east-2', '--stack-name', $stack, '--template-file', $tpl, '--capabilities', 'CAPABILITY_IAM', '--no-fail-on-empty-changeset', '--tags', "project=$stack", '--parameter-overrides', "SshPublicKey=$key", 'SubnetId=SUBNET_VALUE', 'VpcId=VPC_VALUE', "HostName=$stack", "CaPublicKey=$caKey", "ImageId=$($script:HpImage)")
    $gotA = @($deploy['a'])
    if ($gotA.Count -ne $wantA.Count) { $p.Add("cloudformation deploy got $($gotA.Count) arguments, not $($wantA.Count)") }
    else { for ($i = 0; $i -lt $wantA.Count; $i++) { if ($gotA[$i] -cne $wantA[$i]) { $p.Add("cloudformation deploy argument $($i + 1) is not as the spec gives it"); break } } }
  } else { $p.Add('No cloudformation deploy was made') }
  Write-HpProblems "${sec}: a new host's stack is created with SshPublicKey, only SubnetId and VpcId of the stack parameters file, HostName and the CA's key with no comment, then ImageId=<image> of the platform's parameter, never the stack parameters file's InstanceType or RootVolumeGiB (step 4; deploy, step 4; pin L2)" $p

  $p = New-HpProblems
  $leases = Get-HpFileBytes (Get-HpLeasesFile $h)
  if ($null -ne $leases) { $p.Add('A lease state file was written with no lease to place') }
  $placeLines = @($log.Lines | Where-Object { $_.Step -eq 'place' })
  if ($placeLines.Count -ne 1 -or $placeLines[0].Rest -cne ' placed=0') { $p.Add('place is not logged once, as place done placed=0') }
  Write-HpProblems "${sec}: place_pending is called after the record is written and, with no pending lease, logs place done placed=0 and writes nothing (step 9)" $p

  $p = New-HpProblems
  foreach ($f in 'id_ed25519', 'id_ed25519-cert.pub') { if (-not (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') $f) -PathType Leaf)) { $p.Add("hosts\agentspace\$f was not made") } }
  if (-not (Test-Path -LiteralPath (Get-HpAliasFile $h $alias) -PathType Leaf)) { $p.Add("The host's operator alias was not written") }
  Write-HpProblems "${sec}: the set-up makes the host's operator key, certificate and alias before its first ssh (How the operator reaches a host)" $p
}

# ---- 1b. -Quiet --------------------------------------------------------------------------------------
Invoke-HpInHome -Name "${sec}: -Quiet" -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace', '-Quiet')
  $log = Read-HpLog $h 'agentspace'
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stderr -match 'Provisioning the host|Recorded the host|gh in on this host once|Deploying stack|Setting the host up|Set up:|Skipping the localswim|Ready:') { $p.Add('-Quiet left a progress message on stderr') }
  if ($r.Stdout -cne "deploy-out`n") { $p.Add('-Quiet changed what the steps pass through to stdout') }
  if ($r.Stderr -cnotmatch '(?m)^setup-err$') { $p.Add('-Quiet withheld what the set-up''s connection says on stderr') }
  if ((Get-HpLogShape $log) -cne $startSteps) { $p.Add('-Quiet changed the log''s lines') }
  Write-HpProblems "${sec}: -Quiet quiets every step, the sign-in line included, and changes neither the log nor what the programs pass through (Stdout, Stderr, Its log)" $p
}

# ---- 3. A run for a project with a record, a project list that is not valid -----------------------------
Invoke-HpInHome -Name "${sec}: a failed record" -Body {
  param($h, $s)
  $old = 'i-abcdef1234567890a'
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'failed' $old '2026-01-01T00:00:00Z'))) -ProjectsText "{`"version`":0}`n"
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId) }
  $t0 = [DateTime]::UtcNow
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $t1 = [DateTime]::UtcNow
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $r1 = if ($calls.Count -gt 0) { Get-Rec $s $calls[0]['n'] } else { $null }
  if ($null -eq $r1 -or $r1['state'] -cne 'creating') { $p.Add('A failed record is not set to creating at the run''s start') }
  elseif (-not (Test-HpTimeBetween $r1['last_attempt_at'] $t0 $t1)) { $p.Add('last_attempt_at is not the run''s start') }
  elseif ($r1['instance_id'] -cne $old) { $p.Add('step 3 changed the instance ID, which only the deploy step does') }
  $fin = Get-HpRecord $h 'agentspace'
  if ($null -eq $fin -or $fin['state'] -cne 'ready' -or $fin['instance_id'] -cne $script:HpHostId) { $p.Add('The record does not end ready with the stack''s instance ID') }
  if ($lines.Count -lt 2 -or $lines[-2] -cne $signInLine -or $lines[-1] -cne (Get-HpNotStoppedLine $h)) { $p.Add('A host that was not ready does not end with the sign-in line, and then the line that it was not stopped') }
  Write-HpProblems "${sec}: a failed record goes to creating with last_attempt_at set to now, then ready, and a project list that is not valid does not stop a run for a project with a record; the sign-in line, since the host was not ready (steps 1, 3, 8 and 10; P14)" $p
}

# ---- 4. The ready-host rule ---------------------------------------------------------------------------
foreach ($case in @(
    @{ N = 'a learned instance ID that differs'; Stack = $script:HpNewId; Want = $script:HpNewId },
    @{ N = 'the same instance ID'; Stack = $script:HpHostId; Want = $script:HpHostId })) {
  $c = $case
  Invoke-HpInHome -Name "${sec}: a ready record, $($c.N)" -Body {
    param($h, $s)
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $script:HpHostId '2026-01-01T00:00:00Z')))
    # The stack exists, so its deploy takes no parameter and reads neither the public key nor the parameters file.
    Remove-HpPath -H $h -Path (Join-Path $h.UserProfile '.ssh\id_ed25519.pub')
    Remove-HpPath -H $h -Path (Join-Path $h.UserProfile '.agentspace\stack-parameters.json')
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $c.Stack -Exists) }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $t1 = [DateTime]::UtcNow
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $log = Read-HpLog $h 'agentspace'
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $first = if ($calls.Count -gt 0) { Get-Rec $s $calls[0]['n'] } else { $null }
    if ($null -eq $first) { $p.Add('No record at the first call') }
    else {
      if ($first['state'] -cne 'ready') { $p.Add('The record is not ready at the run''s start') }
      if ($first['instance_id'] -cne $script:HpHostId) { $p.Add('The start wrote more than last_attempt_at: the instance ID changed') }
      if (-not (Test-HpTimeBetween $first['last_attempt_at'] $t0 $t1)) { $p.Add('last_attempt_at is not the run''s start') }
    }
    foreach ($call in $calls) {
      $sn = Get-HpSnapshotText $s $call['n']
      $rc = if ($sn) { Get-HpRecordFromText $sn 'agentspace' } else { $null }
      if ($sn -and ($null -eq $rc -or $rc['state'] -cne 'ready')) { $p.Add("The record is not ready at call $($call['n']): a run never changes a ready record's state"); break }
    }
    $fin = Get-HpRecord $h 'agentspace'
    if ($null -eq $fin -or $fin['state'] -cne 'ready' -or $fin['instance_id'] -cne $c.Want -or $null -eq $first -or $fin['last_attempt_at'] -cne $first['last_attempt_at']) { $p.Add('The final record is not ready, with the stack''s instance ID and the run''s last_attempt_at') }
    $deploy = Find-Call $calls 'aws cloudformation deploy'
    if ($deploy -and ($deploy['a'] -contains '--parameter-overrides')) { $p.Add('The deploy of a stack that exists passes parameter overrides: every parameter keeps its previous value') }
    if ((Get-HpLogShape $log) -cne $startSteps) { $p.Add("The log's lines are not: $startSteps") }
    if ($lines | Where-Object { $_ -like '*gh in on this host once*' }) { $p.Add('The sign-in line was printed for a host that was already ready') }
    Write-HpProblems "${sec}: a ready record only has last_attempt_at written at the start, is ready at every call, keeps ready and has the instance ID written ($($c.N)); the deploy of an existing stack takes no parameter and reads no key or file; no sign-in line (steps 3, 4, 8 and 10; P3, P13)" $p
  }
}

# ---- 5. A full run asks nothing about a volume ------------------------------------------------------
# The `aws` stand-in answers a call that the scenario does not name with nothing, and keeps the call, so a
# read of a volume that comes back is seen among the calls, and its line and warning in the log and on stderr.
foreach ($case in @(
    @{ Platform = 'linux/arm64'; Extra = @(); HostName = 'agentspace'; Stack = $stack; Type = 'c9g.xlarge' },
    @{ Platform = 'windows/amd64'; Extra = @('-Platform', 'windows/amd64'); HostName = 'agentspace.windows-amd64'; Stack = 'agentspace-windows-amd64-host-agentspace'; Type = 'm8a.4xlarge' })) {
  $c = $case
  $name = "${sec}: a full run of a $($c.Platform) host makes no AWS call about a volume, logs no boot-disk line and warns of no boot disk (D230 X1) (plant br1-boot-disk-read-back)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    # A ready record with no fingerprint, so that the run is a full one.
    $member = if ($c.Platform -cne 'linux/arm64') { '"platform":"' + $c.Platform + '",' } else { '' }
    $record = '{"project":"agentspace",' + $member + '"stack":"' + $c.Stack + '","state":"ready","instance_id":"' + $script:HpHostId + '","instance_type":"' + $c.Type + '","last_attempt_at":"2026-01-01T00:00:00Z"}'
    Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
    New-HpClaudeMd $h
    $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ InstanceId = $script:HpHostId; InstanceType = $c.Type; State = @{ Name = 'running' }; LaunchTime = '2020-01-01T00:00:00+00:00'; Placement = @{ AvailabilityZone = 'us-east-2a' } }) }) })
    $aws = @{
      'cloudformation describe-stacks' = @((New-HpStack $c.Stack 'UPDATE_COMPLETE' $script:HpHostId $c.Type))
      'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
      'ec2 describe-instances'         = @($describe)
    }
    Set-HpScenario -H $h -S $s -LockProject $c.HostName -Scenario @{ aws = $aws }
    $r = Invoke-HpOperator -H $h -S $s -Arguments (@('provision', '-Host', 'agentspace') + $c.Extra) -Timeout 300
    $log = Read-HpLog $h $c.HostName
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $volume = @(Get-HpCalls $s | Where-Object { $_['kind'] -ceq 'aws' -and @($_['a'])[1] -cmatch 'volume' })
    if ($volume.Count) { $p.Add("The run made $($volume.Count) AWS calls about a volume, the first ec2 $(@($volume[0]['a'])[1])") }
    $lines = @($log.Lines | Where-Object { $_.Raw -cmatch ' boot-disk ' })
    if ($lines.Count) { $p.Add("The log has $($lines.Count) boot-disk lines") }
    if ($r.Stderr -cmatch 'boot disk') { $p.Add('Stderr speaks of the boot disk') }
    # The shape also shows that the run was a full one, so that what is not there was not merely skipped.
    $wantShape = if ($c.Platform -ceq 'windows/amd64') { $windowsSteps } else { $startSteps }
    if ((Get-HpLogShape $log) -cne $wantShape) { $p.Add("The log's lines are not: $wantShape") }
    Write-HpProblems $name $p
  }
}

# ---- 6. A linux host's set-up over two connections ------------------------------------------------------------
# The whole of a good run's log, a line by line without its time, with the seconds the stand-in's host gives.
$wholeLog = @('run begun', 'deploy done', 'start done', 'setup begun', 'setup part name=install seconds=4', 'setup part name=patch seconds=1', 'setup part name=bootstrap seconds=22', 'setup part name=swap seconds=1', 'setup part name=rules seconds=0', 'setup done', 'record done', 'place done placed=0', 'run done')
function Get-LogWords($Log) { @($Log.Lines | ForEach-Object { if ($_.Ok) { "$($_.Step) $($_.Outcome)$($_.Rest)" } else { '?' } }) }
# A ready linux host of $Platform with no fingerprint, so that the run is a full one.
function Initialize-SetupHost($H, [string]$Platform, [string]$Stack, [string]$Type) {
  $member = if ($Platform -cne 'linux/arm64') { '"platform":"' + $Platform + '",' } else { '' }
  $record = '{"project":"agentspace",' + $member + '"stack":"' + $Stack + '","state":"ready","instance_id":"' + $script:HpHostId + '","instance_type":"' + $Type + '","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
}
function Get-SetupAws([string]$Stack, [string]$Type) {
  @{
    'cloudformation describe-stacks' = @((New-HpStack $Stack 'UPDATE_COMPLETE' $script:HpHostId $Type))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @((New-HpDescribe -Type $Type))
  }
}
foreach ($case in @(
    @{ Platform = 'linux/arm64'; Extra = @(); HostName = 'agentspace'; Stack = $stack; Type = 'c9g.xlarge'; ClaudeMd = "A made-up instruction file.`n" },
    @{ Platform = 'linux/amd64'; Extra = @('-Platform', 'linux/amd64'); HostName = 'agentspace.linux-amd64'; Stack = 'agentspace-linux-amd64-host-agentspace'; Type = 'c8a.xlarge'; ClaudeMd = $null })) {
  $c = $case
  Invoke-HpInHome -Name "${sec}: a $($c.Platform) host's set-up" -Body {
    param($h, $s)
    Initialize-SetupHost $h $c.Platform $c.Stack $c.Type
    if ($null -ne $c.ClaudeMd) { New-HpClaudeMd $h }
    $token = New-HpFakeLocalswim -H $h
    Set-HpScenario -H $h -S $s -LockProject $c.HostName -Scenario @{ aws = (Get-SetupAws $c.Stack $c.Type) }
    $r = Invoke-HpOperator -H $h -S $s -Arguments (@('provision', '-Host', 'agentspace') + $c.Extra) -Timeout 300
    $calls = @(Get-HpCalls $s)
    $log = Read-HpLog $h $c.HostName
    $lines = Get-HpLines $r.Stderr
    $setups = @(Get-HpSetupCalls $calls)

    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $got = @(Get-LogWords $log)
    if (($got -join '|') -cne ($wholeLog -join '|')) { $p.Add("The log's lines are not the good run's: $($got -join ' | ')") }
    $rec = @(Read-HpHosts $h | Where-Object { $_['stack'] -ceq $c.Stack })
    if ($rec.Count -ne 1 -or $rec[0]['state'] -cne 'ready' -or -not ($rec[0].ContainsKey('full_run_at') -and $rec[0].ContainsKey('fingerprint'))) { $p.Add('The record is not ready with full_run_at and a fingerprint') }
    Write-HpProblems "${sec}: a good run of a $($c.Platform) host: the whole log, each part with the host's own seconds, and the record ready with full_run_at and a fingerprint (step 7; #0647; plant tw13-seconds-zero)" $p

    $p = New-HpProblems
    $seq = @(Get-HpSequence $calls) -join ','
    $want = @('aws cloudformation describe-stacks', $script:HpLookCall, 'aws cloudformation deploy', 'aws cloudformation describe-stacks', 'aws ec2 create-tags', 'aws ec2 describe-instances', 'aws ec2 describe-instances', 'ssh:setup', 'ssh:push') -join ','
    if ($seq -cne $want) { $p.Add("The calls are not the stack's, with the read of the instance before its deploy, the start and wait's two, the set-up's one connection and the push (they are: $seq)") }
    if ($setups.Count -ne 1) { $p.Add("There were $($setups.Count) set-up connections, not 1") }
    else {
      $a = @($setups[0]['a'])
      if ($a.Count -ne 6 -or ($a[0..3] -join ' ') -cne '-o ClearAllForwardings=yes -o ConnectTimeout=120' -or $a[4] -cne @($calls | Where-Object { $_['class'] -ceq 'push' })[0]['alias']) { $p.Add('The connection is not ssh -o ClearAllForwardings=yes -o ConnectTimeout=120 <the host''s alias> <command>') }
      $cmd = [string]$a[$a.Count - 1]
      if ($cmd -cnotmatch 'exec sudo -n bash -c .*mktemp -d /run/\.agentspace-setup\.X{10}' -or $cmd -cnotmatch 'setup\.sh start') { $p.Add('The command does not make a new folder as root under /run and run setup.sh start from it') }
      if ($cmd -match '[%"\x00-\x1f]' -or $cmd.EndsWith('\')) { $p.Add('The command holds a %, a double quote or a control character, or ends in a backslash (FA-15)') }
    }
    Write-HpProblems "${sec}: a linux host's set-up is one ssh with forwards cleared, its command the pinned form, after step 5's start and wait, then the token push, with no scp and no patch wait from the laptop ($($c.Platform); step 7; #0647)" $p

    $p = New-HpProblems
    if ($setups.Count -eq 1) {
      foreach ($m in (Get-HpArchiveProblems -H $h -Bytes (Get-HpStdin $s $setups[0]['n']) -ClaudeMd $c.ClaudeMd -Secrets @($token))) { $p.Add($m) }
    } else { $p.Add('No single connection whose input to read') }
    Write-HpProblems "${sec}: the connection's input is the archive: ustar, mode 0600, the manifest first with each file's SHA-256, setup.sh, bootstrap.sh, box\system, the CA's line$(if ($null -ne $c.ClaudeMd) { ' and CLAUDE.md' } else { ', and no CLAUDE.md when the laptop has none' }), and no private key or token ($($c.Platform); $(if ($null -ne $c.ClaudeMd) { 'plants tw15-manifest-hash, tw21-no-claude-md' } else { 'plant tw15-manifest-hash' }))" $p

    $p = New-HpProblems
    if ($r.Stdout -cne "deploy-out`n") { $p.Add('Stdout is not the deploy''s own stdout alone') }
    if ($r.Stderr -cmatch 'agentspace-setup: |(?m)^(begun|done|finished) ') { $p.Add('A line of the host''s was printed') }
    if (-not ($lines -ccontains 'setup-err')) { $p.Add('The connection''s own stderr did not pass through') }
    Write-HpProblems "${sec}: the host's lines are read and not printed, and the connection's stderr passes through ($($c.Platform); plant tw16-lines-printed)" $p
  }
}

Invoke-HpInHome -Name "${sec}: a patch run that failed in the set-up" -Body {
  param($h, $s)
  Initialize-SetupHost $h 'linux/arm64' $stack 'c9g.xlarge'
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SetupAws $stack 'c9g.xlarge'); setup = @(@{ lines = @(Get-HpSetupLines -PatchFailed) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -Timeout 300
  $log = Read-HpLog $h 'agentspace'
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  $want = @($wholeLog | ForEach-Object { if ($_ -ceq 'setup done') { 'setup done; the patch run failed, see the host''s journal' } else { $_ } })
  $got = @(Get-LogWords $log)
  if (($got -join '|') -cne ($want -join '|')) { $p.Add("The log's lines are not the good run's with setup done; the patch run failed, see the host's journal (they are: $($got -join ' | '))") }
  $warning = "agentspace: The patch run on $($script:HpHostId) failed; the set-up goes on without it. Check: ssh $alias journalctl -u agentspace-patch"
  if (@($lines | Where-Object { $_ -ceq $warning }).Count -ne 1) { $p.Add('Stderr does not hold the warning of the failed patch run once') }
  $fin = Get-HpRecord $h 'agentspace'
  if ($null -eq $fin -or $fin['state'] -cne 'ready' -or -not $fin.ContainsKey('full_run_at')) { $p.Add('The record is not ready with full_run_at') }
  Write-HpProblems "${sec}: a failed patch run fails nothing: setup done; the patch run failed, see the host's journal, one warning, and the host ready with full_run_at (step 7; #0647; plant tw17-patch-failed-silent)" $p
}

# The two connections, with the CLI. SKIPPED on a machine without C:\Projects\localswim.
Invoke-HpInHome -Name "${sec}: the two connections" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-SetupHost $h 'linux/arm64' $stack 'c9g.xlarge'
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-SetupAws $stack 'c9g.xlarge'); setup = @(@{ await = 'localswim' }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace') -WithGo -Timeout 300
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (-not (Test-Path -LiteralPath (Join-Path $s.Dir 'await.seen'))) { $p.Add('The CLI''s connection was not made while the set-up''s was still open') }
  $cli = @(Get-HpSetupCalls $calls 'localswim')
  if ($cli.Count -ne 1) { $p.Add("There were $($cli.Count) connections for the CLI, not 1") }
  else {
    $a = @($cli[0]['a'])
    if ($a.Count -ne 6 -or ($a[0..3] -join ' ') -cne '-o ClearAllForwardings=yes -o ConnectTimeout=120' -or $a[4] -cne $alias) { $p.Add('The CLI''s connection is not ssh -o ClearAllForwardings=yes -o ConnectTimeout=120 <alias> <command>') }
    $plain = [IO.MemoryStream]::new()
    $gz = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new((Get-HpStdin $s $cli[0]['n'])), [IO.Compression.CompressionMode]::Decompress)
    try { $gz.CopyTo($plain) } finally { $gz.Dispose() }
    if ([Text.Encoding]::UTF8.GetString($plain.ToArray()) -cne 'fake localswim build') { $p.Add('The connection was not given the built CLI, gzip''d') }
  }
  Write-HpProblems "${sec}: the set-up's connection and the CLI's are open at the same time, and the second is given the built CLI gzip'd (step 7; #0647; plant tw18-cli-late)" $p
}

Exit-ConformanceRun
