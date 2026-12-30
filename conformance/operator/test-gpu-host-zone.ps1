#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of which zone a GPU host goes in, and of what a host's zone that lacks its GPU does, and from
# #0574 of the class types a new Windows host's zone is held to (D206 G4c), class r's among them from #0594 (D206 G4f)
# (docs/operator.md, deploy, "Where a new host goes"; provision, step 4; docs/driver.md, "Unsatisfiable
# requests"), run through the test seam. D206 G6 (E1.15-T01-S02, card #0545). Its sibling,
# test-gpu-host-type.ps1, shows which type a run asks for.
#
# What it does: each case makes its own throwaway home with the stand-ins of host-provision-common.ps1 and
# gpu-host-common.ps1, seeds the project `agentspace`'s `windows/amd64` host record and a lease state file,
# and runs `provision`, or a person's `deploy`. **Every `cloudformation deploy` is refused**, so a run ends
# at it, with exit 1, and a result reads what that call was given. The stand-in `ssh` and `scp` answer
# nothing, and no case here reaches them.
#
#   Part 1, a creation (no stack): the offerings read, the zone chosen, and the leases when no zone takes
#     the type.
#   Part 2, a host that exists: the two reads before an update at a GPU type, and what happens when the
#     host's zone does not offer it.
#
# Each result's name ends in `(plants gp<k>-<name>, zn<k>-<name>, ...)`, naming each plant of
# conformance/operator/plants/patches that it MUST fail under, or in `(no plant: <why>)`: the `gp` plants are
# this story's, and the `zn` ones E1.11-T01-S03's, whose code a creation at a GPU type goes through too.
# `ds03`, of conformance/new-host/plants, fails each result whose run reaches an update's `cloudformation
# deploy`, and no tag names it (docs/conformance.md, "v1.15-T01-S02's cases and plants").
#
# SAFETY. See host-provision-common.ps1: the harness's isolation, the AWS gate, stand-ins for `aws`, `ssh`,
# `scp` and `go`. Every ID is made up, built from parts so that no source line holds one whole. No real
# hosts.json, regions.json, stack-parameters.json or leases.json is read or written: each is the throwaway
# home's own. A failure reason never quotes the program's output, an ID or a path.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-gpu-host-zone.ps1
. (Join-Path $PSScriptRoot 'gpu-host-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#provision'
$dep = 'operator.md#deploy'

# ---- What the spec writes ----
function Get-GpNoZone([string]$Type, [string]$Region = 'us-east-2') { "No zone of region '$Region' offers instance type '$Type'; no stack was made." }
# T2, T3 and T4 of docs/driver.md and docs/operator.md, byte for byte. -Asked is the size of the type decided.
function Get-GpReasonNoZone([string]$Size, [string]$Gpu, [string]$Asked) {
  "No capacity for project 'agentspace' at size '$Size' with GPU '$Gpu': no zone of agentspace's current region offers that GPU at size '$Asked', the largest the waiting leases ask."
}
function Get-GpReasonHostZone([string]$Size, [string]$Gpu, [string]$Zone, [string]$Asked) {
  "No capacity for project 'agentspace' at size '$Size' with GPU '$Gpu': its host is in zone '$Zone', which does not offer that GPU at size '$Asked', the largest the waiting leases ask."
}
function Get-GpHostZoneMessage([string]$Zone, [string]$Type) { "Zone '$Zone', where the host is, does not offer instance type '$Type'; nothing was changed." }
# The types a creation asks about (D206 G4c, G4f, G6): the plain ladder, then the class types that no size has with no
# class, then, at a GPU type, that model's three (D206 G4d).
$askedPlain = @($script:GpPlain) + @($script:GpClassAlone)
$askedL4 = @($askedPlain) + @($script:GpL4)
$askedL40s = @($askedPlain) + @($script:GpL40s)
$classC = $script:GpClassC['2xl']

# ==== Part 1: a creation ==========================================================================

# A creation with a three-zone network: the answers are -Offerings and a count of -Counts.
function Initialize-GpCreation {
  param($H, $S, $Leases, $Offerings = (New-GpOfferingsBut), [System.Collections.IDictionary]$Counts = @{}, [switch]$NoNetwork)
  Initialize-Gp -H $H -S $S -Record (New-GpRecord -State 'creating') -Leases $Leases -Aws (Get-GpCreating -Offerings $Offerings -Counts $Counts)
  if (-not $NoNetwork) { Set-GpRegions $H }
}

# The exit and the zone reads of a creation that reached its deploy: -Zone's subnet and -Type.
function Add-GpCreatedProblem {
  param($Problems, $Calls, [string]$Zone, [string]$Type)
  Add-GpTypeProblem $Problems $Calls $Type -Creating
  $all = @(Get-GpOverrides $Calls)
  if ($all.Count -eq 1) {
    $subnet = "SubnetId=$($script:GpSubnets[$Zone])"
    if (@($all[0]) -cnotcontains $subnet) {
      $got = @($script:GpZones | Where-Object { @($all[0]) -ccontains "SubnetId=$($script:GpSubnets[$_])" })
      $Problems.Add("The new stack is not put in $Zone but in: $($got -join ' ')")
    }
  }
}

$case = "A: ${dep}: a creation at a GPU type reads the offerings once, of the plain ladder, the class types and that model's types, then counts, and puts the host in the least-used zone with InstanceType=g6.4xlarge (plants ct2-ladder-no-class, gp10-creation-drops-plain, gp11-creation-drops-gpu-ladder, zn1-fewest-most, xt4-win-ladder-no-m8a-4xl, xt5-win-ladder-no-c8a-4xl, xt6-gpu-ladder-no-4xl, xt7-gpu-4xl-gets-8xlarge, rt1-win-2xl-plain-m8a, rt7-zone-ladder-no-r8a)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -Counts @{ 'us-east-2a' = 2; 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallOfferings $askedL4), (Get-GpCallCount))
  if ($got.Count -lt 3 -or ($got[0..2] -join "`n") -cne ($want -join "`n")) { $p.Add("The first three calls are not the existence check, the offerings read of the types asked and the count; the calls: $(Get-GpNames $calls)") }
  Add-GpCreatedProblem $p $calls 'us-east-2b' 'g6.4xlarge'
  Write-HpProblems $case $p
}

$case = "B: ${dep}: a creation for an l40s lease asks the offerings of the g6e types with the plain ladder and the class types, and passes InstanceType=g6e.8xlarge for a lease at 2xl (plants ct2-ladder-no-class, gp1-2xl-gets-xl-type, gp10-creation-drops-plain, gp11-creation-drops-gpu-ladder, zn1-fewest-most, xt4-win-ladder-no-m8a-4xl, xt5-win-ladder-no-c8a-4xl, xt6-gpu-ladder-no-4xl, xt7-gpu-4xl-gets-8xlarge, rt1-win-2xl-plain-m8a, rt7-zone-ladder-no-r8a)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size '2xl' -Gpu 'l40s')) -Counts @{ 'us-east-2a' = 1; 'us-east-2b' = 2; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  if ($got.Count -lt 2 -or $got[1] -cne (Get-GpCallOfferings $askedL40s)) { $p.Add("The offerings read is not of the plain ladder, the class types and the g6e types; the calls: $(Get-GpNames $calls)") }
  Add-GpCreatedProblem $p $calls 'us-east-2a' 'g6e.8xlarge'
  Write-HpProblems $case $p
}

# Zone a has no host and so is the least used; only what it lacks keeps the new host out of it.
function Test-GpPassedOver {
  param([Parameter(Mandatory)][string]$Case, [Parameter(Mandatory)][string]$Lacked)
  Invoke-HpInHome -Name $Case -Body {
    param($h, $s)
    Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @($Lacked) }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
    $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
    $p = New-HpProblems
    Add-HpRunProblems $p $run 1
    Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2b' 'g6.4xlarge'
    Write-HpProblems $Case $p
  }
}
Test-GpPassedOver -Lacked 'c8a.8xlarge' -Case "C: ${dep}: a zone that offers the GPU type but lacks one plain type of the ladder is passed over (plants gp10-creation-drops-plain, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'g6.8xlarge' -Case "D: ${dep}: a zone that offers the type asked but lacks another g6 type of its model is passed over (plants gp11-creation-drops-gpu-ladder, zn1-fewest-most, zn3-no-ladder)"
# D206 G4d and G4f: the 4xl types and each class's are asked about too, so a zone that lacks one alone is passed over.
Test-GpPassedOver -Lacked 'm8a.16xlarge' -Case "AA: ${dep}: a zone that lacks only class m's type at 4xl, m8a.16xlarge, is passed over (plants ct2-ladder-no-class, gp10-creation-drops-plain, xt4-win-ladder-no-m8a-4xl, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'c8a.16xlarge' -Case "AB: ${dep}: a zone that lacks only the plain 4xl type, c8a.16xlarge, is passed over (plants gp10-creation-drops-plain, xt5-win-ladder-no-c8a-4xl, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'g6.16xlarge' -Case "AC: ${dep}: a zone that offers the type asked but lacks its model's 4xl type, g6.16xlarge, is passed over (plants gp11-creation-drops-gpu-ladder, xt6-gpu-ladder-no-4xl, xt7-gpu-4xl-gets-8xlarge, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'm8a.8xlarge' -Case "AD: ${dep}: a zone that lacks only class m's type at 2xl, m8a.8xlarge, is passed over (plants ct2-ladder-no-class, gp10-creation-drops-plain, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'r8a.4xlarge' -Case "AE: ${dep}: a zone that lacks only class r's type at xl, r8a.4xlarge, is passed over (plants ct2-ladder-no-class, gp10-creation-drops-plain, rt7-zone-ladder-no-r8a, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'r8a.8xlarge' -Case "AF: ${dep}: a zone that lacks only class r's type at 2xl, r8a.8xlarge, is passed over (plants ct2-ladder-no-class, gp10-creation-drops-plain, rt7-zone-ladder-no-r8a, zn1-fewest-most, zn3-no-ladder)"
Test-GpPassedOver -Lacked 'r8a.16xlarge' -Case "AG: ${dep}: a zone that lacks only class r's type at 4xl, r8a.16xlarge, is passed over (plants ct2-ladder-no-class, gp10-creation-drops-plain, rt7-zone-ladder-no-r8a, zn1-fewest-most, zn3-no-ladder)"

$case = "E: ${dep}: with no zone offering the whole list, the host goes in the least-used zone that offers the type asked, here not the zone that lacks it (plants zn1-fewest-most, zn4-no-fallback)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $offers = New-GpOfferingsBut @{ 'us-east-2a' = @('g6.4xlarge'); 'us-east-2b' = @('m8a.4xlarge'); 'us-east-2c' = @('m8a.4xlarge') }
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -Offerings $offers -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2b' 'g6.4xlarge'
  Write-HpProblems $case $p
}

$case = "F: ${dep}: with no network listed for the region, a creation at a GPU type makes no zone read and takes stack-parameters.json's subnet (plants zn6-no-net-reads)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -NoNetwork
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  if (@(Get-GpZoneReads $calls).Count -ne 0) { $p.Add("A zone read was made; the calls: $(Get-GpNames $calls)") }
  Add-GpTypeProblem $p $calls 'g6.4xlarge' -Creating
  if (@(Get-GpOverrides $calls).Count -eq 1 -and @(@(Get-GpOverrides $calls)[0]) -cnotcontains 'SubnetId=SUBNET_VALUE') { $p.Add('The subnet is not stack-parameters.json''s') }
  Write-HpProblems $case $p
}

# No zone takes g6.8xlarge: A (l4 xl) and B (l4 2xl) ask the model decided, C is plain, D asks l40s and is
# newer, so l4 is the model. E is the project's Linux lease, F another project's l4 lease.
$leaseA = New-GpLease -N '1' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:01Z'
$leaseB = New-GpLease -N '2' -Size '2xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z'
$leaseC = New-GpLease -N '3' -Size 'xl' -Created '2026-11-21T00:00:03Z'
$leaseD = New-GpLease -N '4' -Size 'xl' -Gpu 'l40s' -Created '2026-11-21T00:00:04Z'
$leaseE = New-GpLease -N '5' -Size 'm' -Platform 'linux/arm64' -Created '2026-11-21T00:00:05Z'
$leaseF = New-GpLease -N '6' -Size 'xl' -Gpu 'l4' -Project 'swimcoach' -Created '2026-11-21T00:00:06Z'
$waiting = @($leaseA, $leaseB, $leaseC, $leaseD, $leaseE, $leaseF)
$others = @(@($leaseC, 'the plain lease'), @($leaseD, 'the l40s lease'), @($leaseE, 'the Linux lease'), @($leaseF, "another project's l4 lease"))

$noZoneRun = {
  param($h, $s)
  $lack = @{}; foreach ($z in $script:GpZones) { $lack[$z] = @('g6.8xlarge') }
  Initialize-GpCreation $h $s $waiting -Offerings (New-GpOfferingsBut $lack)
  Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
}

$case = "G: ${sec}: no zone offers the GPU type decided: each l4 lease of the host is unsatisfiable with the GPU's no-zone reason, the size of the type decided in it, and only state and reasons change (plants gp1-2xl-gets-xl-type, gp2-newest-model-wins, gp6-smallest-size-wins, gp12-no-zone-refused-as-plain, gp15-only-asked-size-refused, gp16-reason-names-own-size)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $null = & $noZoneRun $h $s
  $p = New-HpProblems
  Add-GpRefusedProblem $p $h $leaseA (Get-GpReasonNoZone 'xl' 'l4' '2xl') 'The l4 lease at xl'
  Add-GpRefusedProblem $p $h $leaseB (Get-GpReasonNoZone '2xl' 'l4' '2xl') 'The l4 lease at 2xl'
  Write-HpProblems $case $p
}

$case = "H: ${sec}: no zone offers the GPU type decided: the plain lease, the l40s lease, the Linux lease and another project's l4 lease are left byte for byte (plants gp13-mix-plain-lease-refused, gp14-other-model-refused)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $null = & $noZoneRun $h $s
  $p = New-HpProblems
  foreach ($o in $others) { Add-GpUnchangedProblem $p $h $o[0] $o[1] }
  Write-HpProblems $case $p
}

$case = "I: ${sec}: no zone offers the GPU type decided: the run makes the existence check and the offerings read alone, exits 1 with today's no-zone message, and logs a place refused line for each refused lease, then deploy failed (plants ct2-ladder-no-class, gp1-2xl-gets-xl-type, gp2-newest-model-wins, gp6-smallest-size-wins, gp10-creation-drops-plain, gp11-creation-drops-gpu-ladder, gp12-no-zone-refused-as-plain, gp13-mix-plain-lease-refused, gp14-other-model-refused, gp15-only-asked-size-refused, zn5-count-no-zone, xt4-win-ladder-no-m8a-4xl, xt5-win-ladder-no-c8a-4xl, xt6-gpu-ladder-no-4xl, xt7-gpu-4xl-gets-8xlarge, rt1-win-2xl-plain-m8a, rt7-zone-ladder-no-r8a)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $run = & $noZoneRun $h $s
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h $script:GpHostName
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  $message = Get-GpNoZone 'g6.8xlarge'
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $message") { $p.Add('The last line of stderr is not the no-zone message for g6.8xlarge') }
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallOfferings $askedL4))
  if (($got -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not the existence check and the offerings read alone, with no count, image read or deploy; the calls: $(Get-GpNames $calls)") }
  $refused = @(Get-GpRefusedLines $log)
  if (($refused -join ' ') -cne "$($leaseA['id']) $($leaseB['id'])") { $p.Add("The log's place refused lines are not the two l4 leases in the file's order ($($refused.Count) lines)") }
  if (@($log.Lines | Where-Object { $_.Ok -and $_.Step -ceq 'deploy' -and $_.Outcome -ceq 'failed' -and $_.Rest -ceq " type=g6.8xlarge reason=$message" }).Count -ne 1) { $p.Add('The log has no one line deploy failed type=g6.8xlarge reason=<the message>') }
  Write-HpProblems $case $p
}

# The architect's ruling on the mix (D206 G6): a plain 2xl beside an l4 xl, g6.8xlarge offered nowhere.
$mixPlain = New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z'
$mixGpu = New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z'
$case = "J: ${sec}: a plain lease at 2xl beside an l4 lease at xl, g6.8xlarge offered nowhere: the l4 lease is refused at the size decided, the plain lease stays pending, and the next run gives it c8a.8xlarge (plants gp5-plain-size-not-counted, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, gp12-no-zone-refused-as-plain, gp13-mix-plain-lease-refused, gp15-only-asked-size-refused, gp16-reason-names-own-size, rt1-win-2xl-plain-m8a, rt3-most-memory-wins)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $lack = @{}; foreach ($z in $script:GpZones) { $lack[$z] = @('g6.8xlarge') }
  Initialize-GpCreation $h $s @($mixPlain, $mixGpu) -Offerings (New-GpOfferingsBut $lack)
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpRefusedProblem $p $h $mixGpu (Get-GpReasonNoZone 'xl' 'l4' '2xl') 'The l4 lease'
  Add-GpUnchangedProblem $p $h $mixPlain 'The plain lease'
  Set-HpScenario -H $h -S $s -LockProject $script:GpHostName -Scenario @{ aws = (Get-GpCreating -Offerings (New-GpOfferingsBut $lack)); rules = @() }
  $next = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  Add-HpRunProblems $p $next 1
  Add-GpTypeProblem $p @(Get-HpCalls $s) 'c8a.8xlarge' -Creating
  Write-HpProblems $case $p
}

# A plain type was decided, and a GPU lease is made while the offerings are read (the contract's P3).
$case = "K: ${sec}: a plain type that no zone offers refuses the plain lease, and a GPU lease made after the run decided stays pending (plants gp7-plain-lease-takes-l4, gp17-plain-refusal-takes-gpu, zn11-refuse-none, rt3-most-memory-wins)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $plain = New-GpLease -N '1' -Size 'xl'
  $late = New-GpLease -N '2' -Size 'xl' -Gpu 'l4' -Created '2026-11-21T00:00:02Z'
  $lack = @{}; foreach ($z in $script:GpZones) { $lack[$z] = @('m8a.4xlarge') }
  $offers = New-GpOfferingsBut $lack
  $offers['hook'] = 'offerings'
  Initialize-GpCreation $h $s @($plain) -Offerings $offers
  $job = Start-HpOperatorJob -H $h -S $s -Arguments $script:GpArgs
  $reached = Wait-HpHook -S $s -Name 'offerings' -Job $job
  if ($reached) {
    Write-HpFile -H $h -Path (Get-HpLeasesFile $h) -Text ('{"version":0,"leases":[' + (Get-GpText $plain) + ',' + (Get-GpText $late) + ']}' + "`n")
    Release-HpHook -H $h -S $s -Name 'offerings'
  }
  $run = Wait-HpOperatorJob $job
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  if (-not $reached) { $p.Add("The run never made the offerings read; the calls: $(Get-GpNames @(Get-HpCalls $s))") }
  Add-GpRefusedProblem $p $h $plain "No capacity for project 'agentspace' at size 'xl': no zone of agentspace's current region offers it." 'The plain lease'
  Add-GpUnchangedProblem $p $h $late 'The GPU lease made later'
  Write-HpProblems $case $p
}

# ---- The class types (D206 G4c, G4f) ----

$case = "T: ${dep}: a creation for a plain lease at xl reads the offerings of the plain ladder and the class types, and passes over the least-used zone, which lacks only $classC, the plain type at 2xl (plants ct2-ladder-no-class, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, rt7-zone-ladder-no-r8a, xt4-win-ladder-no-m8a-4xl, xt5-win-ladder-no-c8a-4xl, zn1-fewest-most, zn3-no-ladder)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @($classC) }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  if ($got.Count -lt 2 -or $got[1] -cne (Get-GpCallOfferings $askedPlain)) { $p.Add("The offerings read is not of the plain ladder and the class types; the calls: $(Get-GpNames $calls)") }
  Add-GpCreatedProblem $p $calls 'us-east-2b' 'm8a.4xlarge'
  Write-HpProblems $case $p
}

$case = "U: ${dep}: a creation for a class c lease at 2xl passes InstanceType=$classC, and passes over the least-used zone, which lacks a type of class m (plants ct2-ladder-no-class, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, rt7-zone-ladder-no-r8a, xt4-win-ladder-no-m8a-4xl, xt5-win-ladder-no-c8a-4xl, zn1-fewest-most, zn3-no-ladder)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size '2xl' -Class 'c')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @('m8a.8xlarge') }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  if ($got.Count -lt 2 -or $got[1] -cne (Get-GpCallOfferings $askedPlain)) { $p.Add("The offerings read is not of the plain ladder and the class types; the calls: $(Get-GpNames $calls)") }
  Add-GpCreatedProblem $p $calls 'us-east-2b' $classC
  Write-HpProblems $case $p
}

# The second step (D206 G4f): no zone has every class type, here r8a's, so the plain ladder decides, c8a.8xlarge in it.
$rTypes = @($script:GpClassR.Values)
$case = "Y: ${dep}: with no r8a type offered anywhere, a creation for a plain lease at xl goes in the least-used zone of those that offer the plain ladder, past the least-used zone of all, which lacks c8a.8xlarge (plants ct7-no-step-without-class, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, rt4-class-ladder-holds-plain, zn1-fewest-most, zn3-no-ladder)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @($rTypes + 'c8a.8xlarge'); 'us-east-2b' = $rTypes; 'us-east-2c' = $rTypes }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2b' 'm8a.4xlarge'
  Write-HpProblems $case $p
}

$case = "Z: ${dep}: with no r8a type offered anywhere, a creation for an l4 lease at xl does the same with the g6 types, past the least-used zone, which lacks g6.8xlarge (plants ct7-no-step-without-class, gp11-creation-drops-gpu-ladder, zn1-fewest-most, zn3-no-ladder)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @($rTypes + 'g6.8xlarge'); 'us-east-2b' = $rTypes; 'us-east-2c' = $rTypes }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2b' 'g6.4xlarge'
  Write-HpProblems $case $p
}

# The first step again, with zone c alone whole and the most used: the zones without r8a types are passed over for it.
$case = "AH: ${dep}: with every type offered in one zone alone, the most used, a creation for a plain lease at xl goes there, past the two that lack the r8a types (plants ct2-ladder-no-class, gp7-plain-lease-takes-l4, rt3-most-memory-wins, rt7-zone-ladder-no-r8a, zn3-no-ladder)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = $rTypes; 'us-east-2b' = $rTypes }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2c' 'm8a.4xlarge'
  Write-HpProblems $case $p
}

# The last step: no zone offers the plain ladder, so the least-used zone that offers the type asked takes the host.
$case = "AI: ${dep}: with c8a.8xlarge offered nowhere, a creation for a plain lease at xl goes in the least-used zone that offers m8a.4xlarge, though that zone alone lacks the r8a types too (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, zn1-fewest-most, zn4-no-fallback)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-GpCreation $h $s @((New-GpLease -N '1' -Size 'xl')) -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @('c8a.8xlarge', 'm8a.4xlarge'); 'us-east-2b' = @($rTypes + 'c8a.8xlarge'); 'us-east-2c' = @('c8a.8xlarge') }) -Counts @{ 'us-east-2b' = 1; 'us-east-2c' = 2 }
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  Add-GpCreatedProblem $p @(Get-HpCalls $s) 'us-east-2b' 'm8a.4xlarge'
  Write-HpProblems $case $p
}

# The message of a lease whose own type no zone offers, as for a plain lease.
function Get-GpReasonPlainNoZone([string]$Size) { "No capacity for project 'agentspace' at size '$Size': no zone of agentspace's current region offers it." }
function New-GpLacksEverywhere([string]$Type) { $lack = @{}; foreach ($z in $script:GpZones) { $lack[$z] = @($Type) }; New-GpOfferingsBut $lack }

$case = "V: ${sec}: a class c lease at 2xl beside a plain lease at xl, $classC offered nowhere: the run decides $classC, which the class c lease is refused for, and the plain lease, whose own type is offered, stays pending (plants gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, zn11-refuse-none, zn12-refuse-all)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $asks = New-GpLease -N '1' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:01Z'
  $plain = New-GpLease -N '2' -Size 'xl' -Created '2026-11-21T00:00:02Z'
  Initialize-GpCreation $h $s @($asks, $plain) -Offerings (New-GpLacksEverywhere $classC)
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpNoZone $classC)") { $p.Add("The last line of stderr is not the no-zone message for $classC") }
  Add-GpRefusedProblem $p $h $asks (Get-GpReasonPlainNoZone '2xl') 'The class c lease'
  Add-GpUnchangedProblem $p $h $plain 'The plain lease'
  Write-HpProblems $case $p
}

$case = "W: ${sec}: a plain lease at 2xl beside a class c lease at 2xl, $classC offered nowhere: both ask for it, so both are refused (plants gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, zn11-refuse-none)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $first = New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z'
  $second = New-GpLease -N '2' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:02Z'
  Initialize-GpCreation $h $s @($first, $second) -Offerings (New-GpLacksEverywhere 'c8a.8xlarge')
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpNoZone 'c8a.8xlarge')") { $p.Add('The last line of stderr is not the no-zone message for c8a.8xlarge') }
  Add-GpRefusedProblem $p $h $first (Get-GpReasonPlainNoZone '2xl') 'The plain lease'
  Add-GpRefusedProblem $p $h $second (Get-GpReasonPlainNoZone '2xl') 'The class c lease'
  Write-HpProblems $case $p
}

$case = "AJ: ${sec}: a class m lease at 2xl beside a plain lease at 2xl, m8a.8xlarge offered nowhere: the class m lease is refused, the plain lease, whose own type is offered, stays pending, and the next run gives it $classC (plants ct3-class-type-not-listed, ct4-unoffered-judges-plain-type, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt3-most-memory-wins, zn11-refuse-none, zn12-refuse-all)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $first = New-GpLease -N '1' -Size '2xl' -Class 'm' -Created '2026-11-21T00:00:01Z'
  $second = New-GpLease -N '2' -Size '2xl' -Created '2026-11-21T00:00:02Z'
  Initialize-GpCreation $h $s @($first, $second) -Offerings (New-GpLacksEverywhere 'm8a.8xlarge')
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpNoZone 'm8a.8xlarge')") { $p.Add('The last line of stderr is not the no-zone message for m8a.8xlarge') }
  Add-GpRefusedProblem $p $h $first (Get-GpReasonPlainNoZone '2xl') 'The class m lease'
  Add-GpUnchangedProblem $p $h $second 'The plain lease'
  Set-HpScenario -H $h -S $s -LockProject $script:GpHostName -Scenario @{ aws = (Get-GpCreating -Offerings (New-GpLacksEverywhere 'm8a.8xlarge')); rules = @() }
  $next = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  Add-HpRunProblems $p $next 1
  Add-GpTypeProblem $p @(Get-HpCalls $s) 'c8a.8xlarge' -Creating
  Write-HpProblems $case $p
}

$case = "AK: ${sec}: a class r lease at xl beside a plain lease at xl, r8a.4xlarge offered nowhere: the class r lease is refused, the plain lease stays pending, and the next run gives it m8a.4xlarge (plants ct3-class-type-not-listed, ct4-unoffered-judges-plain-type, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt3-most-memory-wins, zn11-refuse-none, zn12-refuse-all)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $first = New-GpLease -N '1' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:01Z'
  $second = New-GpLease -N '2' -Size 'xl' -Created '2026-11-21T00:00:02Z'
  Initialize-GpCreation $h $s @($first, $second) -Offerings (New-GpLacksEverywhere 'r8a.4xlarge')
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpNoZone 'r8a.4xlarge')") { $p.Add('The last line of stderr is not the no-zone message for r8a.4xlarge') }
  Add-GpRefusedProblem $p $h $first (Get-GpReasonPlainNoZone 'xl') 'The class r lease'
  Add-GpUnchangedProblem $p $h $second 'The plain lease'
  Set-HpScenario -H $h -S $s -LockProject $script:GpHostName -Scenario @{ aws = (Get-GpCreating -Offerings (New-GpLacksEverywhere 'r8a.4xlarge')); rules = @() }
  $next = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  Add-HpRunProblems $p $next 1
  Add-GpTypeProblem $p @(Get-HpCalls $s) 'm8a.4xlarge' -Creating
  Write-HpProblems $case $p
}

# The type decided is one that no waiting lease asks for by itself: nobody is refused (docs/operator.md, provision, step 4).
$case = "AL: ${sec}: a plain lease at 2xl beside a class r lease at xl, m8a.8xlarge offered nowhere: the run decides m8a.8xlarge and exits 1 with its no-zone message, and neither lease is refused, since each one's own type is offered (plants ct1-class-type-beside-plain-2xl, ct2-ladder-no-class, ct3-class-type-not-listed, ct5-class-type-never-chosen, ct6-class-type-not-mapped, gp6-smallest-size-wins, gp7-plain-lease-takes-l4, rt1-win-2xl-plain-m8a, rt2-smaller-leases-not-counted, rt3-most-memory-wins, rt7-zone-ladder-no-r8a, zn12-refuse-all)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $first = New-GpLease -N '1' -Size '2xl' -Created '2026-11-21T00:00:01Z'
  $second = New-GpLease -N '2' -Size 'xl' -Class 'r' -Created '2026-11-21T00:00:02Z'
  Initialize-GpCreation $h $s @($first, $second) -Offerings (New-GpLacksEverywhere 'm8a.8xlarge')
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpNoZone 'm8a.8xlarge')") { $p.Add('The last line of stderr is not the no-zone message for m8a.8xlarge') }
  Add-GpUnchangedProblem $p $h $first 'The plain lease'
  Add-GpUnchangedProblem $p $h $second 'The class r lease'
  Write-HpProblems $case $p
}

# A class lease made while the offerings are read, when the run had decided a plain type (D206 G4c).
$case = "X: ${sec}: a plain type that no zone offers refuses the plain lease, and a class c lease made after the run decided stays pending, its type having been asked about (plants gp7-plain-lease-takes-l4, rt3-most-memory-wins, zn11-refuse-none, zn12-refuse-all)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $plain = New-GpLease -N '1' -Size 'xl'
  $late = New-GpLease -N '2' -Size '2xl' -Class 'c' -Created '2026-11-21T00:00:02Z'
  $offers = New-GpLacksEverywhere 'm8a.4xlarge'
  $offers['hook'] = 'offerings'
  Initialize-GpCreation $h $s @($plain) -Offerings $offers
  $job = Start-HpOperatorJob -H $h -S $s -Arguments $script:GpArgs
  $reached = Wait-HpHook -S $s -Name 'offerings' -Job $job
  if ($reached) {
    Write-HpFile -H $h -Path (Get-HpLeasesFile $h) -Text ('{"version":0,"leases":[' + (Get-GpText $plain) + ',' + (Get-GpText $late) + ']}' + "`n")
    Release-HpHook -H $h -S $s -Name 'offerings'
  }
  $run = Wait-HpOperatorJob $job
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  if (-not $reached) { $p.Add("The run never made the offerings read; the calls: $(Get-GpNames @(Get-HpCalls $s))") }
  Add-GpRefusedProblem $p $h $plain (Get-GpReasonPlainNoZone 'xl') 'The plain lease'
  Add-GpUnchangedProblem $p $h $late 'The class c lease made later'
  Write-HpProblems $case $p
}

# ==== Part 2: a host that exists ==================================================================

$case = "L: ${dep}: an update at a GPU type first reads the zone of the stack's own instance and that type's offerings, in the host's region, and deploys when the zone offers it (plants gp18-no-host-zone-check, gp21-zone-read-takes-all-hosts, gp24-zone-read-wrong-region)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-Gp -H $h -S $s -Record (New-GpRecord -Region 'us-east-1') -Leases @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) `
    -Aws (Get-GpExisting -Offerings (New-GpOfferings @{ 'us-east-1b' = @('g6.4xlarge') }) -Where (New-GpWhere 'us-east-1b'))
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack 'us-east-1'), (Get-GpCallWhere 'us-east-1'), (Get-GpCallOfferings @('g6.4xlarge') 'us-east-1'))
  if ($got.Count -lt 5 -or ($got[0..2] -join "`n") -cne ($want -join "`n")) { $p.Add("The first calls are not the existence check, the instance read by the stack's tag and the offerings of the type asked alone, in the host's region; the calls: $(Get-GpNames $calls)") }
  elseif ($got[3] -cne (Get-GpCallLook 'us-east-1') -or $got[4] -cnotlike 'cloudformation deploy --region us-east-1 *') { $p.Add('The fourth and fifth calls are not the read of the host''s instance by its ID and the deploy') }
  Add-GpTypeProblem $p $calls 'g6.4xlarge'
  Write-HpProblems $case $p
}

# The host's zone, a, lacks g6.8xlarge, which b and c offer. Leases as in case G.
$refusedRun = {
  param($h, $s)
  Initialize-Gp -H $h -S $s -Record (New-GpRecord) -Leases $waiting -Aws (Get-GpExisting -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @('g6.8xlarge') }))
  Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
}

$case = "M: ${sec}: the host's zone does not offer the GPU type decided, though another zone does: each l4 lease of the host is unsatisfiable with the reason that names the zone, and no other lease changes (plants gp1-2xl-gets-xl-type, gp2-newest-model-wins, gp6-smallest-size-wins, gp13-mix-plain-lease-refused, gp14-other-model-refused, gp15-only-asked-size-refused, gp18-no-host-zone-check, gp20-any-zone-will-do, gp25-host-zone-as-no-zone)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $null = & $refusedRun $h $s
  $p = New-HpProblems
  Add-GpRefusedProblem $p $h $leaseA (Get-GpReasonHostZone 'xl' 'l4' 'us-east-2a' '2xl') 'The l4 lease at xl'
  Add-GpRefusedProblem $p $h $leaseB (Get-GpReasonHostZone '2xl' 'l4' 'us-east-2a' '2xl') 'The l4 lease at 2xl'
  foreach ($o in $others) { Add-GpUnchangedProblem $p $h $o[0] $o[1] }
  Write-HpProblems $case $p
}

$case = "N: ${sec}: the host's zone does not offer the GPU type decided: the run exits 1 with the zone's message last, calls nothing after the two reads, and logs the refusals and deploy failed (plants gp1-2xl-gets-xl-type, gp2-newest-model-wins, gp6-smallest-size-wins, gp13-mix-plain-lease-refused, gp14-other-model-refused, gp15-only-asked-size-refused, gp18-no-host-zone-check, gp20-any-zone-will-do, gp21-zone-read-takes-all-hosts, gp23-host-zone-message-changed)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $run = & $refusedRun $h $s
  $calls = @(Get-HpCalls $s)
  $log = Read-HpLog $h $script:GpHostName
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $message = Get-GpHostZoneMessage 'us-east-2a' 'g6.8xlarge'
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $message") { $p.Add('The last line of stderr is not the host zone''s message') }
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallWhere), (Get-GpCallOfferings @('g6.8xlarge')))
  if (($got -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not the existence check and the two reads alone; the calls: $(Get-GpNames $calls)") }
  $refused = @(Get-GpRefusedLines $log)
  if (($refused -join ' ') -cne "$($leaseA['id']) $($leaseB['id'])") { $p.Add("The log's place refused lines are not the two l4 leases in the file's order ($($refused.Count) lines)") }
  if (@($log.Lines | Where-Object { $_.Ok -and $_.Step -ceq 'deploy' -and $_.Outcome -ceq 'failed' -and $_.Rest -ceq " type=g6.8xlarge reason=$message" }).Count -ne 1) { $p.Add('The log has no one line deploy failed type=g6.8xlarge reason=<the message>') }
  Write-HpProblems $case $p
}

$case = "O: ${dep}: a stack with no instance has no zone to judge by: no offerings read is made and the update goes on (plants gp18-no-host-zone-check, gp21-zone-read-takes-all-hosts, gp22-no-instance-refused)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-Gp -H $h -S $s -Record (New-GpRecord) -Leases @((New-GpLease -N '1' -Size 'xl' -Gpu 'l4')) -Aws (Get-GpExisting -Where (New-GpWhere ''))
  $run = Invoke-HpOperator -H $h -S $s -Arguments $script:GpArgs
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallWhere))
  if ($got.Count -lt 4 -or ($got[0..1] -join "`n") -cne ($want -join "`n") -or $got[2] -cne (Get-GpCallLook) -or $got[3] -cnotlike 'cloudformation deploy *') { $p.Add("The calls do not begin with the existence check, the instance read by the stack's tag, the read by the record's ID and the deploy; the calls: $(Get-GpNames $calls)") }
  Add-GpTypeProblem $p $calls 'g6.4xlarge'
  Write-HpProblems $case $p
}

# ---- A person's deploy ----
function Invoke-GpDeploy {
  param($H, $S, [string]$Type, $Offerings = (New-GpOfferingsBut @{ 'us-east-2a' = @('g6.4xlarge') }))
  Initialize-Gp -H $H -S $S -Record (New-GpRecord) -Leases @() -Aws (Get-GpExisting -Offerings $Offerings)
  $args1 = @($script:GpDeployArgs)
  if ($Type) { $args1 += @('-InstanceType', $Type) }
  Invoke-HpOperator -H $H -S $S -Arguments $args1
}

$case = "P: ${dep}: deploy -InstanceType g6.4xlarge on a host whose zone lacks it: exit 1 with the zone's message, hosts.json byte for byte as it was, and nothing called after the two reads (plants gp18-no-host-zone-check, gp20-any-zone-will-do, gp21-zone-read-takes-all-hosts, gp23-host-zone-message-changed, gp26-zone-checked-too-late, gp27-gpu-types-refused, wt2-deploy-windows-families)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  Initialize-Gp -H $h -S $s -Record (New-GpRecord) -Leases @() -Aws (Get-GpExisting -Offerings (New-GpOfferingsBut @{ 'us-east-2a' = @('g6.4xlarge') }))
  $before = Get-HpFileBytes (Get-HpHostsFile $h)
  $run = Invoke-HpOperator -H $h -S $s -Arguments (@($script:GpDeployArgs) + @('-InstanceType', 'g6.4xlarge'))
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $lines = Get-HpLines $run.Stderr
  if ($lines.Count -eq 0 -or $lines[-1] -cne "agentspace: $(Get-GpHostZoneMessage 'us-east-2a' 'g6.4xlarge')") { $p.Add('The last line of stderr is not the host zone''s message') }
  if (-not (Test-HpSameBytes $before (Get-HpFileBytes (Get-HpHostsFile $h)))) { $p.Add('hosts.json changed') }
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallWhere), (Get-GpCallOfferings @('g6.4xlarge')))
  if (($got -join "`n") -cne ($want -join "`n")) { $p.Add("The calls are not the existence check and the two reads alone; the calls: $(Get-GpNames $calls)") }
  Write-HpProblems $case $p
}

$case = "Q: ${dep}: deploy -InstanceType g6.4xlarge on a host whose zone offers it reads the two and deploys (plants gp18-no-host-zone-check, gp21-zone-read-takes-all-hosts, gp27-gpu-types-refused, wt2-deploy-windows-families)"
Invoke-HpInHome -Name $case -Body {
  param($h, $s)
  $run = Invoke-GpDeploy $h $s 'g6.4xlarge' (New-GpOfferingsBut)
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $run 1
  $got = Get-GpCallTexts $calls
  $want = @((Get-GpCallStack), (Get-GpCallWhere), (Get-GpCallOfferings @('g6.4xlarge')))
  if ($got.Count -lt 4 -or ($got[0..2] -join "`n") -cne ($want -join "`n")) { $p.Add("The first calls are not the existence check and the two reads; the calls: $(Get-GpNames $calls)") }
  Add-GpTypeProblem $p $calls 'g6.4xlarge'
  Write-HpProblems $case $p
}

foreach ($row in @(@('R', 'm8a.4xlarge', 'a plain type'), @('S', '', 'no -InstanceType'))) {
  $letter, $type, $what = $row
  $plant = if ($type) { '(plants gp19-zone-reads-for-plain-types)' } else { '(no plant: with no type there is nothing to read a zone for)' }
  $case = "${letter}: ${dep}: deploy with $what on a host whose zone lacks a GPU type makes neither read, and deploys $plant"
  Invoke-HpInHome -Name $case -Body {
    param($h, $s)
    $run = Invoke-GpDeploy $h $s $type
    $calls = @(Get-HpCalls $s)
    $p = New-HpProblems
    Add-HpRunProblems $p $run 1
    if (@(Get-GpZoneReads $calls).Count -ne 0) { $p.Add("A zone read was made; the calls: $(Get-GpNames $calls)") }
    Add-GpTypeProblem $p $calls $type
    Write-HpProblems $case $p
  }
}

Exit-ConformanceRun
