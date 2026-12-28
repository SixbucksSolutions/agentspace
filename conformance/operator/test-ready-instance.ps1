#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of E1.08-T02-S02 (#0474; D171 G7, D172 K13): the connections of a command that has itself
# started its host and waited for it do not wait for it again (docs/operator.md, "Starting a host and waiting for it",
# step 2, "Every ssh runs the ProxyCommand" and "Environment variables"; docs/conformance.md, "v1.08-T02-S02's cases
# and plants"). It is run through the test seam, in throwaway homes, with the stand-ins of host-provision-common.ps1
# for `aws`, `ssh` and `scp`.
#
# EXPECTED TO FAIL AGAINST THE PROGRAMS INSTALLED BEFORE E1.08-T02-S02: they give no program
# AGENTSPACE_READY_INSTANCE and read none. A build that holds the story MUST pass every result line.
#
# What it does: the stand-ins log, for each call, only whether AGENTSPACE_READY_INSTANCE was `match` (the made-up
# instance of the case), `other` or `none`, and never its value. The first two cases run `provision -Host agentspace
# -Platform windows/amd64` whole, the run that still takes sync, bootstrap and the resync, and read that log in order.
# Three more run a linux/arm64 host's set-up (#0647), whose connections are given the instance, and two of them again
# after a lost connection. The others run the ProxyCommand, and the operator's `up`, once each and compare
# the calls the stand-in `aws` logged with the wanted ones, name by name and in order.
#
# Every instance here was launched 5 minutes before its case. That is load-bearing: a running host launched 20 minutes
# ago or more is never waited for, so with an old launch time every case below would pass whatever the build does.
# A case whose stand-ins were never called FAILS and says so: it MUST NOT pass for lack of a call.
#
# Cases, with every plant each one fails under, `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, or
# `(no plant: <why>)`:
#   1. A full provisioning run. One run gives five results, each of one part of it:
#      a. The stack's calls and the calls of every start and wait, step 5's, `sync`'s, `bootstrap`'s and the resync's,
#         are given none (ri17).
#      b. `sync`'s and the resync's ssh and scp up to the install, the install included, are given the host's
#         instance (ri1, ri8).
#      c. The read-back of the install's warnings and the patch waits' calls are given none, since the install can have
#         started a patch run, which may reboot the host (ri9).
#      d. The ssh and scp after each patch wait, the token push's included, are given the instance again (ri1, ri12).
#      e. `bootstrap`'s scp and ssh are given the instance (ri1, ri15).
#   1f. A linux host's run: the set-up's connection and the push are given the instance, and no stack call and no call of
#       step 5's start and wait (ri1, ri13).
#   1g. A connection of a set-up that gave a line and was lost: the new one is made at once, with no call of AWS's
#       between, and is given the instance (plant tw23-always-waits; ri1, ri13).
#   1h. A connection that gave no line and was lost: the instance is forgotten for the start and wait again, and given
#       to the new connection once it is noted (plants tw12-ready-kept, tw24-silent-at-once; ri1, ri13).
#   2. The same run started with AGENTSPACE_READY_INSTANCE already set to another made-up instance: no program is given
#      that one (ri2).
#   3. The ProxyCommand with AGENTSPACE_NESTED set. Told the host's own instance, running: one `ec2 describe-instances`,
#      then the tunnel (ri3), and with provision.lock held, as during a run, two (ri3). Told another instance: it waits
#      (ri4). Told the host's own instance, stopped: it is started and waited for (ri5). Told nothing: it waits, which
#      shows that the cases above could have waited (no plant).
#   4. The ProxyCommand with AGENTSPACE_NESTED unset, told the host's own instance: it waits (ri6).
#   5. The operator's `up`: nested and told the host's own instance, one `ec2 describe-instances` (ri3); nested and told
#      another, it waits (ri4); nested and told its own, stopped, it is started and waited for (ri5); not nested and
#      told its own, it waits (ri7).
#   6. A person's `up` gives its token push's ssh the instance it has found ready, and its own wait's calls none (ri1,
#      ri16).
#
# NOT COVERED, with its reason: `sync -All`'s next host, a stop, step 5's own note and a quick start's. The operator
# starts no program between each of those but the stop and its next start and wait (the CA check, the key and the
# certificate are made in its own process), and a command that stops a host has noted none, so no stand-in can see what
# one would be given. Nor is a failed install, after which the run starts no program on the host at all. The crates'
# tests show them, with ri10, ri11, ri14 and ri18, and, on Windows, ri13.
#
# The plants are one edit under crates\ each, conformance\operator\plants\patches\ri1.patch to ri18.patch, made by
# make-plants.ps1 there; their table is in docs/conformance.md, "v1.08-T02-S02's cases and plants". A result is tagged
# with every plant that makes it fail and with no other, and `scripts\plant-verdict.ps1` refuses a plant that a result
# tagged with it passes.
#   ri1-never-set         No program is given the variable.
#   ri2-inherited-kept    An inherited value is not removed when no instance is noted.
#   ri3-step-ignores      The start-and-wait step ignores the instance it is told is ready.
#   ri4-any-instance      The step takes any instance for the one it is told is ready.
#   ri5-any-state         The step does not look at the state of the instance it is told is ready.
#   ri6-not-nested        The ProxyCommand reads the variable when AGENTSPACE_NESTED is unset too.
#   ri7-up-not-nested     The operator's `up` does the same.
#   ri8-sync-no-note      `sync` does not note the instance after its own start and wait.
#   ri9-install-keeps     The instance is not forgotten after the install.
#   ri12-no-note-again    The instance is not noted again after the patch wait.
#   ri15-bootstrap-none   `bootstrap` does not note the instance after its own start and wait.
#   ri16-up-none          `up` does not note the instance after its own start and wait.
#   ri17-start-keeps      `sync` does not forget the earlier instance before its own start and wait.
#   ri13-step5-no-note    A full run does not note the instance after its step 5: a linux host's set-up shows it.
#   tw12-ready-kept       A set-up does not forget the instance when its connection is lost.
#   tw23-always-waits     A set-up starts and waits for the host after every lost connection.
#   tw24-silent-at-once   A set-up connects again at once after a connection that gave no line.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing, if it
# does not. Every program the operator and the ProxyCommand can start is a stand-in through AGENTSPACE_AWS_CMD,
# AGENTSPACE_SSH_CMD and AGENTSPACE_SCP_CMD, and no `go` is on PATH. Every instance ID is made up, and a failure reason
# never quotes a program's output or a value of the variable.
#
# The programs under test are the ones AGENTSPACE_OPERATOR_CMD and AGENTSPACE_SSH_PROXY_CMD name; unset, each takes its
# default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-ready-instance.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (Exit-ConformanceRun,
# the file's last line, so that a failure reaches the lane).
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$ev = 'operator.md#environment-variables'
$sw = 'operator.md#starting-a-host-and-waiting-for-it'
$px = 'operator.md#every-ssh-runs-the-proxycommand'
$script:RiyHost = $script:HpHostId
$script:RiyOther = $script:HpNewId
$script:RiyAlias = 'agentspace-host.agentspace'

# ---- What is wanted ----

# The calls of a whole start and wait for a young running host: its state, its launch time, and the patch check; and
# those of a stopped one, which is started and then checked.
$script:RiyDescribe = 'aws ec2 describe-instances'
$script:RiyWaited = @($script:RiyDescribe, $script:RiyDescribe) + $script:HpPatchWaitSequence
$script:RiyStarted = @($script:RiyDescribe, 'aws ec2 start-instances') + $script:HpPatchWaitSequence
$script:RiyTunnel = 'aws ssm start-session'

# The whole of a provisioning run of a `ready` host with a CLAUDE.md and a localswim receipt and no `go`, in order: each
# call's name and the part of the run it belongs to.
function Get-RiyRunPlan {
  $plan = [System.Collections.Generic.List[object]]::new()
  $add = { param([string]$Part, [string[]]$Names) foreach ($x in $Names) { $plan.Add([pscustomobject]@{ Part = $Part; Name = $x }) } }
  # The deploy's calls, and the one that names the host in the EC2 console once it has succeeded.
  & $add 'wait' @('aws cloudformation describe-stacks', 'aws cloudformation deploy', 'aws cloudformation describe-stacks', 'aws ec2 create-tags')
  # Step 5's start and wait, then `sync`'s own wait.
  & $add 'wait' $script:RiyWaited
  & $add 'wait' $script:RiyWaited
  # A Windows host's sync clears the staging folder before its two copies and runs no command for Codex's rules.
  & $add 'install' @('ssh:sync', 'scp', 'scp', 'ssh:sync')
  & $add 'unsure' $script:HpPatchWaitSequence
  & $add 'after' @('ssh:sync', 'scp', 'ssh:push')
  & $add 'wait' $script:RiyWaited
  # Its bootstrap copies the script and then runs it, with an empty input.
  & $add 'bootstrap' @('scp', 'ssh:sync')
  # The resync, whose install's warnings are read back.
  & $add 'wait' $script:RiyWaited
  & $add 'install' @('ssh:sync', 'scp', 'scp', 'ssh:sync')
  & $add 'unsure' (@('scp:download') + $script:HpPatchWaitSequence)
  & $add 'after' @('ssh:sync', 'scp', 'ssh:push')
  $plan.ToArray()
}

# ---- Judging a run ----

# The name of each call in order: `aws <service> <operation>`, `ssh:<class>`, `scp` and `scp:download`.
function Get-RiyNames($Calls) {
  @($Calls | ForEach-Object {
      if ($_['kind'] -eq 'ssh') { 'ssh:' + $_['class'] }
      elseif ($_['kind'] -eq 'scp' -and $_['class'] -eq 'download') { 'scp:download' }
      else { Get-HpCallName $_ }
    })
}
# The problem of a run whose calls are not the wanted ones, in order, or nothing.
function Get-RiyOrderProblem([string[]]$Got, [string[]]$Want) {
  if ($Got.Count -eq 0) { return 'No stand-in was called, so the case shows nothing' }
  $i = 0
  while ($i -lt $Got.Count -and $i -lt $Want.Count -and $Got[$i] -ceq $Want[$i]) { $i++ }
  if ($i -eq $Got.Count -and $i -eq $Want.Count) { return }
  "The calls differ at call $($i + 1) of $($Want.Count) (expected $(if ($i -lt $Want.Count) { $Want[$i] } else { 'no more' }), got $(if ($i -lt $Got.Count) { $Got[$i] } else { 'none' }); $($Got.Count) calls were made)"
}
# The problems of one part of a provisioning run: the run's calls are the plan's, and each call of the part was given
# $Ready, `none` or `match`. Each call that was not is named by its place in the run and by what it was given.
function Get-RiyPartProblems($Calls, $Plan, [string]$Part, [string]$Ready) {
  $order = Get-RiyOrderProblem @(Get-RiyNames $Calls) @($Plan | ForEach-Object { $_.Name })
  if ($order) { return $order }
  $seen = 0
  for ($i = 0; $i -lt $Plan.Count; $i++) {
    if ($Plan[$i].Part -cne $Part) { continue }
    $seen = $seen + 1
    if ([string]$Calls[$i]['ready'] -cne $Ready) { "Call $($i + 1), $($Plan[$i].Name), was given '$($Calls[$i]['ready'])', not '$Ready'" }
  }
  if ($seen -eq 0) { "The plan has no call of the part '$Part', so the case shows nothing" }
}
# The problems every run shares: it ended with exit 0, and stderr shows no runtime error.
function Get-RiyRunProblems($Run) {
  $p = New-HpProblems
  Add-HpRunProblems $p $Run 0
  $p.ToArray()
}
function Write-RiyResult([string]$Name, $Problems) {
  $p = New-HpProblems
  foreach ($m in @($Problems)) { if ($m) { $p.Add([string]$m) } }
  Write-HpProblems $Name $p
}

# ---- Running ----

# An `ec2 describe-instances` answer of an instance launched 5 minutes ago.
function New-RiyYoung([string]$State = 'running') {
  New-HpDescribe -State $State -Launch ([DateTime]::UtcNow.AddMinutes(-5).ToString("yyyy-MM-dd'T'HH:mm:ss'+00:00'", [Globalization.CultureInfo]::InvariantCulture))
}
# The registry with the host `ready` and its instance in it.
function Get-RiyHostsText { Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $script:RiyHost '2026-01-01T00:00:00Z')) }

# Runs `provision -Host agentspace -Platform windows/amd64` whole on a ready host and returns the run and its calls.
function Invoke-RiyProvision {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [hashtable]$Environment = @{})
  $stack = 'agentspace-windows-amd64-host-agentspace'
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"' + $stack + '","state":"ready","instance_id":"' + $script:RiyHost + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $H
  New-HpFakeLocalswim -H $H | Out-Null
  $describe = New-HpStep (ConvertTo-Json -Compress -Depth 8 -InputObject @{ Reservations = @(@{ Instances = @(@{ State = @{ Name = 'running' }; LaunchTime = [DateTime]::UtcNow.AddMinutes(-5).ToString("yyyy-MM-dd'T'HH:mm:ss'+00:00'", [Globalization.CultureInfo]::InvariantCulture); Placement = @{ AvailabilityZone = 'us-east-2a' } }) }) })
  $aws = @{
    'cloudformation describe-stacks' = @((New-HpStack $stack 'UPDATE_COMPLETE' $script:RiyHost 'm8a.4xlarge'))
    'cloudformation deploy'          = @((New-HpStep "deploy-out`n"))
    'ec2 describe-instances'         = @($describe)
  }
  Set-HpScenario -H $H -S $S -LockProject 'agentspace.windows-amd64' -Scenario @{ aws = $aws; readyInstance = $script:RiyHost }
  $r = Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace', '-Platform', 'windows/amd64') -Extra $Environment
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S) }
}
# Runs `provision -Host agentspace` on a ready linux host, its set-up answered by $Setup, one answer a connection.
function Invoke-RiySetup {
  param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S, [object[]]$Setup)
  Initialize-HpHome -H $H -HostsText (Get-RiyHostsText)
  New-HpFakeLocalswim -H $H | Out-Null
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:RiyHost -Exists
  $aws['ec2 describe-instances'] = @((New-RiyYoung))
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $aws; setup = @($Setup); readyInstance = $script:RiyHost }
  $r = Invoke-HpOperator -H $H -S $S -Arguments @('provision', '-Host', 'agentspace') -Timeout 300
  [pscustomobject]@{ Run = $r; Calls = @(Get-HpCalls $S) }
}
# The problems of a linux run: its calls are the plan's, and each was given what the plan says.
function Get-RiySetupProblems($Run, $Calls, [object[]]$Plan) {
  $p = @(Get-RiyRunProblems $Run)
  $order = Get-RiyOrderProblem @(Get-RiyNames $Calls) @($Plan | ForEach-Object { $_[0] })
  if ($order) { return $p + @($order) }
  for ($i = 0; $i -lt $Plan.Count; $i++) {
    if ([string]$Calls[$i]['ready'] -cne $Plan[$i][1]) { $p += "Call $($i + 1), $($Plan[$i][0]), was given '$($Calls[$i]['ready'])', not '$($Plan[$i][1])'" }
  }
  $p
}

# Runs the ProxyCommand, or the operator's `up`, once on the host in $State and judges the calls by name and order. The
# host's home is as the case before left it. -HoldLock holds the host's provision.lock during the run, as a
# provisioning run does. $Ready, when given, is what each call MUST have been given, in order.
function Test-RiyConnection {
  param(
    [Parameter(Mandatory)]$H, [Parameter(Mandatory)]$S,
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][ValidateSet('proxy', 'up')][string]$Program,
    [Parameter(Mandatory)][string[]]$Want,
    [string]$State = 'running',
    [hashtable]$Environment = @{},
    [switch]$HoldLock,
    [string[]]$Ready = @()
  )
  $held = $null
  try {
    Set-HpScenario -H $H -S $S -Scenario @{ aws = @{ 'ec2 describe-instances' = @((New-RiyYoung $State)) }; readyInstance = $script:RiyHost }
    if ($HoldLock) { $held = Hold-HpLock -H $H -Path (Get-HpLockFile $H 'agentspace') }
    if ($Program -ceq 'proxy') {
      $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $H -Arguments @($script:RiyAlias) -Environment (Get-HpEnvironment -S $S -Extra $Environment) -TimeoutSeconds 120
    } else {
      $r = Invoke-HpOperator -H $H -S $S -Arguments @('up', '-Host', 'agentspace') -Extra $Environment -Timeout 120
    }
    $calls = @(Get-HpCalls $S)
    $p = New-HpProblems
    foreach ($m in @(Get-RiyRunProblems $r)) { if ($m) { $p.Add($m) } }
    if ($Program -ceq 'proxy' -and $r.Stdout.Length -gt 0) { $p.Add('Stdout is not empty') }
    $order = Get-RiyOrderProblem @(Get-RiyNames $calls) $Want
    if ($order) { $p.Add($order) }
    elseif ($Ready.Count -gt 0) {
      for ($i = 0; $i -lt $Want.Count; $i++) {
        if ([string]$calls[$i]['ready'] -cne $Ready[$i]) { $p.Add("Call $($i + 1), $($Want[$i]), was given '$($calls[$i]['ready'])', not '$($Ready[$i])'") }
      }
    }
    Write-HpProblems $Name $p
  } catch {
    $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
    Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($_.InvocationInfo.ScriptLineNumber)"
  } finally {
    if ($null -ne $held) { $held.Dispose() }
  }
}

# ---- 1. A full run ----
Invoke-HpInHome -Name "${sw}: what a full provisioning run gives its programs" -Body {
  param($h, $s)
  $res = Invoke-RiyProvision -H $h -S $s
  $plan = @(Get-RiyRunPlan)
  $ended = @(Get-RiyRunProblems $res.Run)
  Write-RiyResult "${sw}: A full provisioning run gives AGENTSPACE_READY_INSTANCE to no stack call and to no call of a start and wait, its own, sync's, bootstrap's or the resync's (plant ri17-start-keeps)" ($ended + @(Get-RiyPartProblems $res.Calls $plan 'wait' 'none'))
  Write-RiyResult "${sw}: A full provisioning run gives the host's instance to every ssh and scp of sync and of the resync from their own wait to the install, the install included (plants ri1-never-set, ri8-sync-no-note)" ($ended + @(Get-RiyPartProblems $res.Calls $plan 'install' 'match'))
  Write-RiyResult "${sw}: A full provisioning run gives no instance to the read-back of the install's warnings nor to a patch wait's calls, since the install can have started a patch run (plant ri9-install-keeps)" ($ended + @(Get-RiyPartProblems $res.Calls $plan 'unsure' 'none'))
  Write-RiyResult "${sw}: A full provisioning run gives the host's instance again to every ssh and scp after each patch wait, the token push's included (plants ri1-never-set, ri12-no-note-again)" ($ended + @(Get-RiyPartProblems $res.Calls $plan 'after' 'match'))
  Write-RiyResult "${sw}: A full provisioning run gives the host's instance to bootstrap's scp and ssh (plants ri1-never-set, ri15-bootstrap-none)" ($ended + @(Get-RiyPartProblems $res.Calls $plan 'bootstrap' 'match'))
}

# ---- 1f and 1g. A linux host's set-up ----
$stackCalls = @(@('aws cloudformation describe-stacks', 'none'), @('aws cloudformation deploy', 'none'), @('aws cloudformation describe-stacks', 'none'), @('aws ec2 create-tags', 'none'))
$waitCalls = @($script:RiyWaited | ForEach-Object { , @($_, 'none') })
Invoke-HpInHome -Name "${sw}: what a linux host's set-up gives its connections" -Body {
  param($h, $s)
  $res = Invoke-RiySetup -H $h -S $s -Setup @(@{})
  $plan = @($stackCalls) + @($waitCalls) + @(, @('ssh:setup', 'match')) + @(, @('ssh:push', 'match'))
  Write-RiyResult "${sw}: A linux host's run gives the host's instance to the set-up's connection and the token push, and to no stack call and no call of step 5's start and wait (plants ri1-never-set, ri13-step5-no-note)" (@(Get-RiySetupProblems $res.Run $res.Calls $plan))
}
Invoke-HpInHome -Name "${sw}: what a set-up gives after a lost connection that said something" -Body {
  param($h, $s)
  $res = Invoke-RiySetup -H $h -S $s -Setup @(@{ lines = @(Get-HpSetupLines -Upto 'patch'); code = 255 }, @{})
  $plan = @($stackCalls) + @($waitCalls) + @(, @('ssh:setup', 'match')) + @(, @('ssh:setup', 'match')) + @(, @('ssh:push', 'match'))
  Write-RiyResult "${sw}: A set-up whose connection gave a line and was lost makes the new one at once, with no call of AWS's between, and gives it the instance (plants tw23-always-waits, ri1-never-set, ri13-step5-no-note)" (@(Get-RiySetupProblems $res.Run $res.Calls $plan))
}
Invoke-HpInHome -Name "${sw}: what a set-up gives after a lost connection that said nothing" -Body {
  param($h, $s)
  $res = Invoke-RiySetup -H $h -S $s -Setup @(@{ lines = @(); code = 255 }, @{})
  $plan = @($stackCalls) + @($waitCalls) + @(, @('ssh:setup', 'match')) + @($waitCalls) + @(, @('ssh:setup', 'match')) + @(, @('ssh:push', 'match'))
  Write-RiyResult "${sw}: A set-up whose connection gave no line and was lost forgets the instance, starts and waits for the host again with none given, and gives it to the new connection (plants tw12-ready-kept, tw24-silent-at-once, ri1-never-set, ri13-step5-no-note)" (@(Get-RiySetupProblems $res.Run $res.Calls $plan))
}

# ---- 2. The same run, started with another instance in the variable ----
Invoke-HpInHome -Name "${ev}: a full provisioning run that inherits the variable" -Body {
  param($h, $s)
  $res = Invoke-RiyProvision -H $h -S $s -Environment @{ AGENTSPACE_READY_INSTANCE = $script:RiyOther }
  $p = @(Get-RiyRunProblems $res.Run)
  $p += @(Get-RiyOrderProblem @(Get-RiyNames $res.Calls) @(Get-RiyRunPlan | ForEach-Object { $_.Name }))
  $strays = @($res.Calls | Where-Object { $_['ready'] -ceq 'other' }).Count
  if ($strays -gt 0) { $p += "$strays of the run's $(@($res.Calls).Count) calls were given the inherited instance, not 0" }
  Write-RiyResult "${ev}: A full provisioning run started with AGENTSPACE_READY_INSTANCE set to another instance gives that one to no program (plant ri2-inherited-kept)" $p
}

# ---- 3 to 6. One connection, and one up, at a time ----
Invoke-HpInHome -Name "${px}: the ProxyCommand and up, told of a ready instance" -Body {
  param($h, $s)
  Initialize-HpHome -H $h -HostsText (Get-RiyHostsText)
  $nested = @{ AGENTSPACE_NESTED = '1' }
  $own = @{ AGENTSPACE_READY_INSTANCE = $script:RiyHost }
  $another = @{ AGENTSPACE_READY_INSTANCE = $script:RiyOther }
  $one = @($script:RiyDescribe)
  $tunnel = @($script:RiyTunnel)

  # ---- 3. The ProxyCommand, nested ----
  Test-RiyConnection -H $h -S $s -Program proxy -Environment ($nested + $own) -Want ($one + $tunnel) -Name "${px}: A nested connection to the running instance its command found ready makes one ec2 describe-instances and no Session Manager call but the tunnel (plant ri3-step-ignores)"
  Test-RiyConnection -H $h -S $s -Program proxy -Environment ($nested + $own) -HoldLock -Want ($one + $one + $tunnel) -Name "${px}: The same connection while a run holds the host's provision.lock makes two ec2 describe-instances and no Session Manager call but the tunnel (plant ri3-step-ignores)"
  Test-RiyConnection -H $h -S $s -Program proxy -Environment ($nested + $another) -Want ($script:RiyWaited + $tunnel) -Name "${px}: A nested connection told that another instance is ready reads the launch time and waits (plant ri4-any-instance)"
  Test-RiyConnection -H $h -S $s -Program proxy -Environment ($nested + $own) -State 'stopped' -Want ($script:RiyStarted + $tunnel) -Name "${px}: A nested connection to the instance its command found ready, stopped since, starts it and waits (plant ri5-any-state)"
  Test-RiyConnection -H $h -S $s -Program proxy -Environment $nested -Want ($script:RiyWaited + $tunnel) -Name "${px}: A nested connection told of no instance reads the launch time and waits (no plant: a control, which every plant leaves passing)"

  # ---- 4. The ProxyCommand, not nested ----
  Test-RiyConnection -H $h -S $s -Program proxy -Environment $own -Want ($script:RiyWaited + $tunnel) -Name "${ev}: A connection with AGENTSPACE_NESTED unset does not read AGENTSPACE_READY_INSTANCE: it reads the launch time and waits (plant ri6-not-nested)"

  # ---- 5. The operator's up ----
  Test-RiyConnection -H $h -S $s -Program up -Environment ($nested + $own) -Want $one -Name "${sw}: A nested up of the running instance its command found ready makes one ec2 describe-instances and nothing more (plant ri3-step-ignores)"
  Test-RiyConnection -H $h -S $s -Program up -Environment ($nested + $another) -Want $script:RiyWaited -Name "${sw}: A nested up told that another instance is ready reads the launch time and waits (plant ri4-any-instance)"
  Test-RiyConnection -H $h -S $s -Program up -Environment ($nested + $own) -State 'stopped' -Want $script:RiyStarted -Name "${sw}: A nested up of the instance its command found ready, stopped since, starts it and waits (plant ri5-any-state)"
  Test-RiyConnection -H $h -S $s -Program up -Environment $own -Want $script:RiyWaited -Name "${ev}: An up with AGENTSPACE_NESTED unset does not read AGENTSPACE_READY_INSTANCE: it reads the launch time and waits (plant ri7-up-not-nested)"

  # ---- 6. A person's up with a token to push. It is last, since from here on the home holds a receipt ----
  New-HpFakeLocalswim -H $h | Out-Null
  Test-RiyConnection -H $h -S $s -Program up -Want ($script:RiyWaited + @('ssh:push')) -Ready @('none', 'none', 'none', 'none', 'none', 'match') -Name "${sw}: A person's up gives the instance it has found ready to its token push's ssh, and to none of its own wait's calls (plants ri1-never-set, ri16-up-none)"
}

Exit-ConformanceRun
