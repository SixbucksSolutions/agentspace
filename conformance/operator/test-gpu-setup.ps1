#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the GPU setup a provisioning run makes on a `windows/amd64` host whose type has a GPU
# (E1.15-T01-S07, #0550; D206 N2, N3; docs/operator.md, "The GPU setup", "provision"), run through the test seam
# (docs/operator.md, "The test seam"): which Run Commands it sends, what they carry, the run's log, the record and
# the note it leaves, and the quick start's check of the driver.
#
# A build before #0550 reports a FAIL for every result but those of a host with no GPU. A build of the story MUST pass
# every result line. **The two quick start results need a map of types that holds the GPU types** (D206 G4), without
# which no run on such a host is a quick start. The two results of a host another lease holds need a build whose leases
# can ask for a GPU (D206 G2 to G5).
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) holding a host registry
# with swimcoach's host and the Windows host of `agentspace`, and the stand-ins of host-provision-common.ps1, whose
# `gpu` scenario key answers each Run Command of the GPU setup by what it asks; what this file shares with
# test-gpu-tailscale.ps1 is in gpu-setup-common.ps1. From E1.15-T02-S08 (#0562) a full run whose setup passed goes on to
# the `tailscale` step, which here finds no stored client: it installs Tailscale, joins nothing and checks the viewer
# once more, so each such run logs its three lines and asks that one check more. A host another lease holds is left as
# it is, with no check more. The real clock runs, so no case here
# waits for a bound: the waits and their limits are the crate tests' (crates/agentspace-sync/src/gpu_tests.rs).
#
# The plants each result names are in conformance/operator/plants/README.md, "The v1.15 GPU setup plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every program under test reaches only the stand-ins. **A failure's reason says what was found**, the
# log's lines and the run's own messages among it, always through the suite's mask (docs/conformance.md, "The shared
# mask"). Every instance and lease ID is made up.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-gpu-setup.ps1 [-Case <wildcard>]
param(
  [string]$Case = '*'
)
. (Join-Path $PSScriptRoot 'gpu-setup-common.ps1')

$ErrorActionPreference = 'Stop'
$gs = 'operator.md#the-gpu-setup'
$comment = 'agentspace provision: gpu'
function Get-Selected([string]$Name) { $Name -like $Case }

# ---- What the stand-in saw ------------------------------------------------------------------------------------------
function Get-GsArgument($Call, [string]$Flag) {
  $a = @($Call['a'])
  $i = [Array]::IndexOf($a, $Flag)
  if ($i -lt 0 -or $i + 1 -ge $a.Count) { return $null }
  $a[$i + 1]
}
function Get-GsSends($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'][0] -ceq 'ssm' -and $_['a'][1] -ceq 'send-command' -and (Get-GsArgument $_ '--comment') -ceq $comment }) }
# The one command string of a send, or an empty text.
function Get-GsCommand($Send) {
  try { [string]@((ConvertFrom-Json -InputObject (Get-GsArgument $Send '--parameters')).commands)[0] } catch { '' }
}
# Problems of what each GPU send carries: the host, the PowerShell document, the delivery limit, the JSON parameters
# with the execution limit of what it asks, and, for a check or an install, a command that wraps the script.
function Add-GsSendProblems($P, $Calls, $Asked) {
  $sends = @(Get-GsSends $Calls)
  if ($sends.Count -ne @($Asked).Count) { $P.Add("There were $($sends.Count) GPU send-command calls and $(@($Asked).Count) noted: $(Format-GsText (@($Asked) -join ','))"); return }
  for ($i = 0; $i -lt $sends.Count; $i++) {
    $c = $sends[$i]; $what = @($Asked)[$i]
    if ($what -ceq 'unknown') { $P.Add("GPU send $($i + 1) is none of a check, an install, the mark, the restart and the boot question. Found: $(Format-GsText (Get-GsCommand $c))"); continue }
    if ((Get-GsArgument $c '--instance-ids') -cne $hostId) { $P.Add("The $what send is not to the host's instance. Found: $(Format-GsText (Get-GsArgument $c '--instance-ids'))") }
    if ((Get-GsArgument $c '--document-name') -cne 'AWS-RunPowerShellScript') { $P.Add("The $what send does not name AWS-RunPowerShellScript. Found: $(Format-GsText (Get-GsArgument $c '--document-name'))") }
    if ((Get-GsArgument $c '--timeout-seconds') -cne '300') { $P.Add("The $what send has no --timeout-seconds 300. Found: $(Format-GsText (Get-GsArgument $c '--timeout-seconds'))") }
    if ((Get-GsArgument $c '--region') -cne 'us-east-2') { $P.Add("The $what send is not in the host's region. Found: $(Format-GsText (Get-GsArgument $c '--region'))") }
    $json = $null
    try { $json = ConvertFrom-Json -InputObject (Get-GsArgument $c '--parameters') -AsHashtable } catch { }
    if ($null -eq $json) { $P.Add("The $what send's --parameters is not JSON. Found: $(Format-GsText (Get-GsArgument $c '--parameters'))"); continue }
    $limit = if ($what -like '* check') { '120' } elseif ($what -like '* install') { '1800' } else { '60' }
    if ((@($json.Keys | Sort-Object) -join ',') -cne 'commands,executionTimeout') { $P.Add("The $what send's parameters are not commands and executionTimeout. Found: $(Format-GsText (@($json.Keys | Sort-Object) -join ' '))") }
    elseif ((@($json['executionTimeout']) -join ',') -cne $limit) { $P.Add("The $what send's executionTimeout is not $limit. Found: $(Format-GsText (@($json['executionTimeout']) -join ','))") }
    $command = Get-GsCommand $c
    if ($what -like '* check' -or $what -like '* install') {
      if (-not $command.Contains('agentspace-result')) { $P.Add("The $what command does not print the agentspace-result line. Found: $(Format-GsText $command)") }
      if (-not $command.Contains('C:\Program Files\PowerShell\7\pwsh.exe')) { $P.Add("The $what command does not name PowerShell 7 by its full path. Found: $(Format-GsText $command)") }
    }
    if ($what -like '* install') { if (-not $command.Contains('alive')) { $P.Add("The $what command does not stamp the proof of life. Found: $(Format-GsText $command)") } }
    elseif ($command -cmatch '\balive\b') { $P.Add("The $what command stamps the proof of life. Found: $(Format-GsText $command)") }
    if ($what -like 'driver *' -and $command -cnotmatch '-Gpu\b\W+l4\b') { $P.Add("The $what command does not give -Gpu l4. Found: $(Format-GsText $command)") }
  }
}
# The calls from the first GPU send on.
function Get-GsFrom($Calls) {
  $all = @($Calls)
  $first = @(Get-GsSends $all)
  if ($first.Count -eq 0) { return @() }
  $n = $first[0]['n']
  @($all | Where-Object { $_['n'] -ge $n })
}

# ---- All three parts there --------------------------------------------------------------------------------------------
if (Get-Selected 'all-there') {
  $name = "${gs}: a full run of a g6.4xlarge Windows host whose three parts work checks each once, and the viewer once more after the Tailscale step, installs and restarts nothing of the setup, logs gpu begun gpu=l4 and gpu done between bootstrap done and the Tailscale step's lines, which come before the resync, and records the host ready (plant gs11-no-gpu-step)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s
    Set-GsScenario $h $s
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $asked = @(Get-HpGpuAsked $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-GsAskedProblem $p $s $fullAsked
    Add-GsSendProblems $p $calls $asked
    $log = Get-GsLog $h
    Add-GsShapeProblem $p $log.Lines $fullShape
    Add-GsRestProblem $p $log.Lines 'gpu' 'begun' ' gpu=l4'
    if (@(@(Get-GsFrom $calls) | Where-Object { $_['kind'] -ne 'aws' -and $_['class'] -cne 'tailscale' }).Count -eq 0) { $p.Add("No ssh or scp but the Tailscale step's followed the GPU setup, so the resync did not come after it. Found: $(Format-GsCalls (Get-GsFrom $calls))") }
    $rec = Get-GsRecord $h
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_type'] -cne 'g6.4xlarge') { $p.Add("The host is not recorded ready at g6.4xlarge. Found: $(Format-GsRecord $rec)") }
    Add-GsNoNoteProblem $p $h
    Write-HpProblems $name $p
  }
}

# ---- One part missing, with a restart ----------------------------------------------------------------------------------
if (Get-Selected 'one-restart') {
  $name = "${gs}: a part that is missing and asks for a restart is installed alone, the boot marked, the host restarted once, the new boot waited for past no answer and the old boot, its patch run waited for and all three checked again until they work, with the gpu lines of the log in that order, and the viewer once more after the Tailscale step (plants gs1-wait-takes-any-answer, gs2-wait-takes-no-answer, gs3-no-restart, gs4-two-restarts, gs5-no-check-after, gs8-bound-removed, gs11-no-gpu-step, gs20-no-patch-wait)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s
    # The boot question is first not answered, then answered by the old boot, and the desktop's first check after the
    # setup still fails, so the case takes some 20 seconds of the real clock.
    $missing = "agentspace-result 10 No one is signed in.`r`n"
    Set-GsScenario $h $s -Gpu @{
      'desktop check'   = @($missing, $missing, "agentspace-result 0 The desktop works.`r`n")
      'desktop install' = @("agentspace-result 3010 The desktop is set up.`r`n")
      'boot'            = @(@{ status = 'Failed'; details = 'Failed'; out = '' }, "same-boot`r`n", "restarted`r`n")
    }
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $asked = @(Get-HpGpuAsked $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    $pass = 'driver check,desktop check,viewer check'
    $want = "$pass,desktop install,mark,restart,boot,boot,boot,$pass,$pass,viewer check"
    Add-GsAskedProblem $p $s $want
    Add-GsSendProblems $p $calls $asked
    $sends = @(Get-GsSends $calls)
    if ($sends.Count -eq 16) {
      $mark = Get-GsCommand $sends[4]; $restart = Get-GsCommand $sends[5]; $boot = Get-GsCommand $sends[6]
      if (-not ($mark.Contains('Volatile') -and $mark.Contains('agentspace-restart'))) { $p.Add("The mark is not the volatile key agentspace-restart. Found: $(Format-GsText $mark)") }
      if ($restart -cnotmatch 'shutdown\.exe[''")]*\s+/r\s+/t\s+5\b') { $p.Add("The restart is not shutdown.exe /r /t 5. Found: $(Format-GsText $restart)") }
      if (-not $boot.Contains('agentspace-restart')) { $p.Add("The boot question does not ask of the key agentspace-restart. Found: $(Format-GsText $boot)") }
      $between = @($calls | Where-Object { $_['n'] -gt $sends[8]['n'] -and $_['n'] -lt $sends[9]['n'] -and $_['kind'] -eq 'aws' -and (Get-GsArgument $_ '--comment') -ceq 'agentspace sync: patch check' })
      if ($between.Count -lt 1) { $p.Add("No patch check was asked between the new boot and the checks after it. Found: $(Format-GsCalls @($calls | Where-Object { $_['n'] -gt $sends[8]['n'] -and $_['n'] -lt $sends[9]['n'] }))") }
    }
    $log = Get-GsLog $h
    $shape = $fullShape.Replace('gpu begun,gpu done', 'gpu begun,gpu installing,gpu installed,gpu restarting,gpu restarted,gpu done')
    Add-GsShapeProblem $p $log.Lines $shape
    Add-GsRestProblem $p $log.Lines 'gpu' 'installing' ' reason=desktop: No one is signed in.'
    Add-GsRestProblem $p $log.Lines 'gpu' 'installed' ' reason=desktop: The desktop is set up.'
    $rec = Get-GsRecord $h
    if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add("The host is not recorded ready. Found: $(Format-GsRecord $rec)") }
    Write-HpProblems $name $p
  }
}

# ---- An install whose send names no command -----------------------------------------------------------------------------
if (Get-Selected 'install-once') {
  $name = "${gs}: an install whose send names no command is not sent again, and the run fails at that part with no answer (plant gs7-install-sent-twice)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s -State 'failed'
    Set-GsScenario $h $s -Gpu @{
      'desktop check'   = @("agentspace-result 10 No one is signed in.`r`n", "agentspace-result 0 The desktop works.`r`n")
      'desktop install' = @(@{ noid = $true }, "agentspace-result 0 The desktop is set up.`r`n")
    }
    $r = Invoke-GsProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $start = "agentspace: The GPU setup of $hostId failed at its desktop: its command got no answer ("
    if (@(Get-HpLines $r.Stderr | Where-Object { $_.StartsWith($start, [StringComparison]::Ordinal) }).Count -ne 1) { $p.Add("Stderr does not say once that the desktop's command got no answer. Found: $(Format-GsText $r.Stderr)") }
    Add-GsAskedProblem $p $s 'driver check,desktop check,viewer check,desktop install'
    Write-HpProblems $name $p
  }
}

# ---- A run the setup ends --------------------------------------------------------------------------------------------
# What every run the setup ends leaves: exit 1, the message once, gpu failed with it as the last line of the log,
# nothing placed or recorded after it, no ssh or scp after the first GPU send, the record failed, and the note.
function Add-GsFailedProblems($P, $H, $Run, $Calls, [string]$Message, [string]$Sentence) {
  Add-HpRunProblems $P $Run 1
  $log = Get-GsLog $H
  $shape = 'run begun,deploy done,start done,sync done,bootstrap done,gpu begun,gpu failed'
  Add-GsShapeProblem $P $log.Lines $shape
  if ($Message) {
    Add-GsStderrProblem $P $Run $Message
    Add-GsRestProblem $P $log.Lines 'gpu' 'failed' " reason=$($Message.Substring('agentspace: '.Length))"
  }
  if (@(@(Get-GsFrom $Calls) | Where-Object { $_['kind'] -ne 'aws' }).Count -ne 0) { $P.Add("An ssh or scp followed the failed setup. Found: $(Format-GsCalls (Get-GsFrom $Calls))") }
  $rec = Get-GsRecord $H
  if ($null -eq $rec -or $rec['state'] -cne 'failed' -or $rec.ContainsKey('last_success_at') -or $rec.ContainsKey('fingerprint')) { $P.Add("The record is not that of a failed run. Found: $(Format-GsRecord $rec)") }
  $note = Get-GsNotePath $H
  $text = if (Test-Path -LiteralPath $note -PathType Leaf) { [IO.File]::ReadAllText($note) } else { '' }
  if ($text -cnotmatch ('^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ' + [regex]::Escape($Sentence) + "`n\z")) { $P.Add("The run's note is not the time, a space and '$Sentence'. Found: $(Format-GsText $text)") }
}
if (Get-Selected 'bad-exit') {
  $name = "${gs}: a check that ends with an exit outside the contract fails the run at once, with its part, code and line, gpu failed, the note's cause gpu, exit 1, and nothing placed or recorded after it (plants gs6-failed-check-passes, gs10-cause-bootstrap, gs11-no-gpu-step)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s -State 'failed'
    Set-GsScenario $h $s -Gpu @{ 'desktop check' = @("agentspace-result 1 The desktop script broke.`r`n") }
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-GsFailedProblems $p $h $r $calls "agentspace: The GPU setup of $hostId failed at its desktop: its check ended with 1: The desktop script broke." "This host's setup failed: gpu."
    Add-GsAskedProblem $p $s 'driver check,desktop check'
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'refused') {
  $name = "${gs}: a check AWS refused in its result fails the run at that command, and the note's cause is refused, not gpu (plant gs11-no-gpu-step)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s -State 'failed'
    Set-GsScenario $h $s -Gpu @{ 'driver check' = @(@{ status = 'Failed'; details = 'AccessDenied'; out = '' }) }
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-GsFailedProblems $p $h $r $calls '' 'AWS refused a command that sets this host up.'
    Add-GsAskedProblem $p $s 'driver check'
    Write-HpProblems $name $p
  }
}

# ---- A host that serves another lease ----------------------------------------------------------------------------------
if (Get-Selected 'held-works') {
  $name = "${gs}: a host another ready lease holds, whose three parts work, is checked with nothing installed, its Tailscale is left as it is, and the lease that waits for its GPU becomes ready"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s
    Set-GsScenario $h $s
    Set-HpLeases $h @((New-GsLease $idHolds 'ready' ''), (New-GsLease $idWaits 'pending' 'l4'))
    $r = Invoke-GsProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-GsAskedProblem $p $s 'driver check,desktop check,viewer check'
    Add-GsShapeProblem $p (Get-GsLog $h).Lines ($fullShape.Replace('tailscale installed,', '').Replace('placed=0', 'placed=1'))
    Add-GsLeaseProblem $p $h $idHolds 'The lease that holds the host' 'ready'
    Add-GsLeaseProblem $p $h $idWaits 'The lease that waits for the GPU' 'ready'
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'held-fails') {
  $name = "${gs}: a host another ready lease holds, one of whose checks fails, is neither installed on nor restarted; the lease that waits for its GPU is refused with no_capacity, a plain one is placed, and the host is named after the deploy and again after that placing, and the run fails, records no success and says to release the other leases first (plants gs14-held-host-not-asked, gs15-held-lease-left-waiting, gs18-gpu-lease-placed-on-a-failed-setup, gs19-held-plain-lease-left, nt2-run-unnamed, nt3-deploy-unnamed)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s
    Set-GsScenario $h $s -Gpu @{
      'desktop check'   = @("agentspace-result 10 No one is signed in.`r`n", "agentspace-result 0 The desktop works.`r`n")
      'desktop install' = @("agentspace-result 3010 The desktop is set up.`r`n")
      'boot'            = @("restarted`r`n")
    }
    Set-HpLeases $h @((New-GsLease $idHolds 'ready' ''), (New-GsLease $idWaits 'pending' 'l4'), (New-GsLease $idPlain 'pending' ''))
    $r = Invoke-GsProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $message = "agentspace: The GPU setup of $hostId failed at its desktop: the host is serving other leases, so nothing is installed on it and it is not restarted. Release them first. No one is signed in."
    Add-GsStderrProblem $p $r $message
    Add-GsAskedProblem $p $s 'driver check,desktop check,viewer check'
    $shape = 'run begun,deploy done,start done,sync done,bootstrap done,gpu begun,place refused,place done placed=1,gpu failed'
    Add-GsShapeProblem $p (Get-GsLog $h).Lines $shape
    Add-GsLeaseProblem $p $h $idHolds 'The lease that holds the host' 'ready'
    Add-GsLeaseProblem $p $h $idWaits 'The lease that waits for the GPU' 'unsatisfiable' 'no_capacity'
    Add-GsLeaseProblem $p $h $idPlain 'The plain lease' 'ready'
    $named = @(Get-HpCalls $s | Where-Object { $_['kind'] -eq 'aws' -and (Get-HpCallName $_) -ceq 'aws ec2 create-tags' }).Count
    if ($named -ne 2) { $p.Add("The host was named $named time(s), not 2: after the deploy, and after the plain lease was placed") }
    $rec = Get-GsRecord $h
    if ($null -eq $rec -or $rec.ContainsKey('last_success_at') -or $rec.ContainsKey('full_run_at')) { $p.Add("The run recorded a success. Found: $(Format-GsRecord $rec)") }
    Write-HpProblems $name $p
  }
}

if (Get-Selected 'unheld-fails') {
  $name = "${gs}: a failed setup on a host no lease holds places nothing and refuses nothing: the lease that waits for its GPU and a plain one both stay pending for the next run"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s
    # The waiting GPU lease, an `xl`, makes the run ask for a g6.4xlarge.
    Set-GsScenario $h $s -Type 'g6.4xlarge' -Gpu @{ 'desktop check' = @("agentspace-result 1 The desktop script broke.`r`n") }
    Set-HpLeases $h @((New-GsLease $idWaits 'pending' 'l4'), (New-GsLease $idPlain 'pending' ''))
    $r = Invoke-GsProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $shape = 'run begun,deploy done,start done,sync done,bootstrap done,gpu begun,gpu failed'
    Add-GsShapeProblem $p (Get-GsLog $h).Lines $shape
    Add-GsStderrProblem $p $r "agentspace: The GPU setup of $hostId failed at its desktop: its check ended with 1: The desktop script broke."
    Add-GsLeaseProblem $p $h $idWaits 'The lease that waits for the GPU' 'pending'
    Add-GsLeaseProblem $p $h $idPlain 'The plain lease' 'pending'
    Write-HpProblems $name $p
  }
}

# ---- A host with no GPU ----------------------------------------------------------------------------------------------
if (Get-Selected 'no-gpu') {
  $name = "${gs}: a full run of a Windows host with no GPU makes no call of the GPU setup and logs no gpu line (plant gs12-gpu-on-every-host)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s -Type 'm8a.4xlarge'
    Set-GsScenario $h $s -Type 'm8a.4xlarge'
    $r = Invoke-GsProvision $h $s
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    if (@(Get-GsSends $calls).Count -ne 0 -or @(Get-HpGpuAsked $s).Count -ne 0) { $p.Add("A command of the GPU setup was sent. Found: $(Format-GsText (@(Get-HpGpuAsked $s) -join ','))") }
    $shape = $fullShape.Replace(',gpu begun,gpu done,tailscale begun,tailscale installed,tailscale skipped', '')
    Add-GsShapeProblem $p (Get-GsLog $h).Lines $shape
    Write-HpProblems $name $p
  }
}

# ---- A GPU type the size map holds no more ----------------------------------------------------------------------------
# D206 G4b, and the story's W16: the GPU setup goes by the type's family, `g6` or `g6e`, and never by the size map,
# which says only what a host may meet. So a host of a smaller GPU type is still set up and still checked.
if (Get-Selected 'unmapped-type') {
  $name = "${gs}: a full run of a g6.xlarge Windows host, a type the size map holds no more, still checks the three parts of its GPU setup, logs gpu begun gpu=l4 and gpu done, and records the host ready (plant wt5-gpu-setup-by-map)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    Initialize-GsHome $h $s -Type 'g6.xlarge'
    Set-GsScenario $h $s -Type 'g6.xlarge'
    $r = Invoke-GsProvision $h $s
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-GsAskedProblem $p $s 'driver check,desktop check,viewer check,viewer check'
    $log = Get-GsLog $h
    Add-GsShapeProblem $p $log.Lines $fullShape
    Add-GsRestProblem $p $log.Lines 'gpu' 'begun' ' gpu=l4'
    $rec = Get-GsRecord $h
    if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_type'] -cne 'g6.xlarge') { $p.Add("The host is not recorded ready at g6.xlarge. Found: $(Format-GsRecord $rec)") }
    Write-HpProblems $name $p
  }
}

# ---- The quick start -------------------------------------------------------------------------------------------------
if (Get-Selected 'quick-passes') {
  $name = "${gs}: a quick start of a GPU host asks the driver's check and nothing else of the setup, and records the host ready (plant gs9-quick-check-left-out)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    if (Invoke-GsFullRun $p $h $s) {
      $before = @((Get-GsLog $h).Lines).Count
      Set-GsScenario $h $s
      $r = Invoke-GsProvision $h $s
      $calls = @(Get-HpCalls $s)
      Add-HpRunProblems $p $r 0
      $new = @((Get-GsLog $h).Lines | Select-Object -Skip $before)
      $shape = 'run begun,quick begun,start done,record done,place done placed=0,run done'
      Add-GsShapeProblem $p $new $shape
      Add-GsAskedProblem $p $s 'driver check'
      Add-GsSendProblems $p $calls @(Get-HpGpuAsked $s)
    }
    Write-HpProblems $name $p
  }
}
if (Get-Selected 'quick-fails') {
  $name = "${gs}: a quick start whose driver check fails once, AWS refusing it, logs quick failed and goes on in full, its setup made, and leaves no note (plant gs9-quick-check-left-out)"
  Invoke-HpInHome -Name $name -Body {
    param($h, $s)
    $p = New-HpProblems
    if (Invoke-GsFullRun $p $h $s) {
      $before = @((Get-GsLog $h).Lines).Count
      # A refusal ends the check at once, so the case waits for no bound.
      Set-GsScenario $h $s -Gpu @{ 'driver check' = @(@{ status = 'Failed'; details = 'AccessDenied'; out = '' }, "agentspace-result 0 The driver works.`r`n") }
      $r = Invoke-GsProvision $h $s
      Add-HpRunProblems $p $r 0
      $new = @((Get-GsLog $h).Lines | Select-Object -Skip $before)
      $steps = @($new | ForEach-Object { "$($_.Step) $($_.Outcome)" })
      $failed = [Array]::IndexOf($steps, 'quick failed')
      if ($failed -lt 0) { $p.Add("The second run logs no quick failed line. Found: $(Format-GsLog $new)") }
      else {
        if ([Array]::IndexOf($steps, 'record done') -lt $failed) { $p.Add("The host was recorded before the quick start failed. Found: $(Format-GsLog $new)") }
        $rest = 'deploy done,start done,sync done,bootstrap done,gpu begun,gpu done,tailscale begun,tailscale installed,tailscale skipped,resync done,record done,place done,run done'
        if ((@($steps | Select-Object -Skip ($failed + 1)) -join ',') -cne $rest) { $p.Add("The lines after quick failed are not: $rest. Found: $(Format-GsLog $new)") }
      }
      # The quick start's driver check, and then the full run's own.
      Add-GsAskedProblem $p $s "driver check,$fullAsked"
      $rec = Get-GsRecord $h
      if ($null -eq $rec -or $rec['state'] -cne 'ready') { $p.Add("The host is not recorded ready. Found: $(Format-GsRecord $rec)") }
      Add-GsNoNoteProblem $p $h
    }
    Write-HpProblems $name $p
  }
}

Exit-ConformanceRun
