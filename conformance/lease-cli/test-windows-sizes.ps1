#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.15-T02-S11, #0573; D206 G4b; from E1.20-T01-S08, #0685, D249 W1 to W3): the smallest
# Windows host has 8 vCPUs and 32 GiB of memory, so a `windows/amd64` lease is of size `l`, `xl`, `2xl` or `4xl` (D206 G4d)
# alone, and one with a GPU of `xl`, `2xl` or `4xl`. A lease that names no size gets the smallest there is. It drives the program AGENTSPACE_CMD
# names, only through the harness, as a separate process, in a throwaway home. Every expectation is taken from the
# story's pins, never from a program's output:
#
#   W6     With no GPU, a size windows/amd64 has no type for (xs, s, m, and a word that is no size) is unsatisfiable,
#          exit 0, with one reason, unsupported_size, and windows/amd64's own message. `l` is met there.
#   W7     With a GPU, any size but xl, 2xl and 4xl is unsatisfiable the same way, with the GPU's message.
#   W9     A create with --yes, no --size and no plan is xs on a Linux platform, l on windows/amd64, and xl with --gpu (D249 W3).
#   W11    A plan on windows/amd64 is l at the least, and its own size when that is larger; the same plan on linux/arm64
#          keeps its size; one too large for any size is plan_too_large, at size xl. No plan picks 4xl (D206 G4d): the
#          largest plan that fits is xl.
#   W12    A Linux lease's document and record are as before.
#   W4     A new lease for a host of a type smaller than xl's that no lease holds is pending, and a run is started.
#
# The held-host half of W4 is test-gpu.ps1's, the resident default (W10) test-resident.ps1's, and the types a run and a
# `deploy` give a host are the operator lane's. Each case carries its plant tag in the form scripts\plant-verdict.ps1
# reads, `(plant <id>-<name>)`, `(plants <id>-<name>, <id>-<name>)` or `(no plant: <why>)`; the `ws` plants are in
# conformance/lease-cli/plants/README.md, "The v1.15 Windows size plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is
# given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host. Every
# write calls Assert-ConformancePath at the call, through the helpers. A failure reason never quotes a value the
# stand-in captured.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-windows-sizes.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')

$script:WsProject = 'wscase'
$fields = 'lease-api.md#fields'
$size = 'lease-api.md#size'
$win = 'windows/amd64'

function Get-WsGpuSizeMessage { param([Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][string]$Gpu) "Size '$Size' has no GPU '$Gpu'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size." }
function Get-WsPlanText([int]$Stories) {
  $st = @(1..$Stories | ForEach-Object { '{"name":"s' + $_ + '","subagents":[{"name":"a","model":"Opus","effort":"high"}]}' }) -join ','
  '{"name":"ws-plan","turns":[{"name":"T1","stories":[' + $st + ']}]}'
}
# The problems with the stored record of an unsatisfiable lease: its size, its GPU ('' for none) and its reasons, each a
# code and a message byte for byte, in order.
function Get-WsRecordProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Size, [AllowEmptyString()][string]$Gpu, [Parameter(Mandatory)][string[]]$Codes, [Parameter(Mandatory)][string[]]$Messages)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.Json -isnot [hashtable] -or -not $Run.Json.ContainsKey('id')) { $p.Add('There was no document, so there is no record to read'); return , $p }
  $rec = Get-CcRecord $Lab ([string]$Run.Json['id'])
  if ($null -eq $rec) { $p.Add('The lease is not in the lease state file'); return , $p }
  if ($rec['state'] -cne 'unsatisfiable') { $p.Add("The stored state is not unsatisfiable") }
  if ($rec['size'] -cne $Size) { $p.Add("The stored size is not $Size") }
  if ([string]$rec['gpu'] -cne $Gpu) { $p.Add('The stored gpu is not the one asked for') }
  $got = @($rec['reasons'] | Where-Object { $null -ne $_ } | ForEach-Object { "$($_['code'])|$($_['message'])" })
  $want = @(for ($i = 0; $i -lt $Codes.Count; $i++) { "$($Codes[$i])|$($Messages[$i])" })
  if (($got -join "`n") -cne ($want -join "`n")) { $p.Add('The stored reasons are not the codes and messages, byte for byte') }
  if (-not (Test-CcStateFile $Lab)) { $p.Add('The lease state file does not validate against its schema') }
  return , $p
}

# One create that MUST answer unsatisfiable, in the home given.
function Test-WsRefused {
  param(
    [Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$StandIn, [Parameter(Mandatory)][string[]]$Extra, [Parameter(Mandatory)][string[]]$Codes,
    [Parameter(Mandatory)][string[]]$Messages, [Parameter(Mandatory)][string]$Size, [AllowEmptyString()][string]$Gpu = '', [string]$Platform = 'windows/amd64'
  )
  $before = Get-LpSnapshot $Lab
  $run = Invoke-LpCreate -Lab $Lab -Project $script:WsProject -Extra $Extra -StandIn $StandIn
  $profileName = $script:LpPlatform[$Platform].Profile
  $p = Get-LpUnsatProblems -Run $run -Project $script:WsProject -Codes $Codes -Messages $Messages -Platform $Platform -ProfileName $profileName -Size $Size
  if ($run.Json -is [hashtable] -and @($run.Json['reasons']).Count -ne $Codes.Count) { $p.Add("There are not exactly $($Codes.Count) reasons") }
  foreach ($x in (Get-WsRecordProblems -Lab $Lab -Run $run -Size $Size -Gpu $Gpu -Codes $Codes -Messages $Messages)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 1 -NewFiles 0)) { $p.Add($x) }
  return , $p
}

# A home whose project has a ready windows/amd64 host at xl's type, so that a build that judged a request by its host
# would answer something else.
function Set-WsHost { param($Lab) [void](Set-LpHosts -Lab $Lab -Records @((New-LpHostRecord -Project $script:WsProject -Platform $win -InstanceType $script:LpPlatform[$win].Type['xl']))) }

# ---- W6, W7: every refused size, with no GPU, with l4 and with l40s ---------------------------------------------
Use-PvLab -NoCa -Name "W6, W7 ($fields; D206 G4b; D249 W1, W2): With a ready windows/amd64 host of the project," -Body {
  param($lab)
  Set-WsHost $lab
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  $last = $null
  foreach ($gpu in '', 'l4', 'l40s') {
    foreach ($s in 'xs', 's', 'm', 'l', '3xl', 'xxl') {
      # With no GPU `l` is met there, as the last case of the block below shows (D249 W1); with one it is refused (W2).
      if (-not $gpu -and $s -ceq 'l') { continue }
      $extra = @('--platform', $win, '--size', $s)
      if ($gpu) { $extra += @('--gpu', $gpu) }
      $message = if ($gpu) { Get-WsGpuSizeMessage $s $gpu } else { Get-LpWindowsSizeMessage $s }
      $tag = switch ($gpu) {
        '' { '(plants p16-xs-on-windows, ws1-win-column-no-l, wd3-win-size-4-vcpus, ws7-win-message-linux-form, xs5-win-column-no-4xl, xs9-win-message-old)' }
        'l4' { '(plants gp1-driver-no-gpu, ws2-gpu-table-keeps-l, xs10-gpu-message-old)' }
        default { '(plants gp1-driver-no-gpu, xs10-gpu-message-old)' }
      }
      # The last result also holds what the stand-in saw, and these plants give a lease at l a run.
      if ($gpu -ceq 'l40s' -and $s -ceq 'xxl') { $tag = '(plants gp1-driver-no-gpu, ws2-gpu-table-keeps-l, xs10-gpu-message-old)' }
      $with = if ($gpu) { " --gpu $gpu" } else { '' }
      $last = Test-WsRefused -Lab $lab -StandIn $standIn -Extra $extra -Codes @('unsupported_size') -Messages @($message) -Size $s -Gpu $gpu
      $results["create --platform windows/amd64 --size $s$with is unsatisfiable, exit 0, with one reason, unsupported_size, its message byte for byte, in the document and the stored record, at the size asked $tag"] = $last
    }
  }
  # The stand-in that MUST NOT start is watched once, after the last create, and its problems join the last check's.
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $last.Add($x) }
  return $results
}

# ---- W9: the default size ---------------------------------------------------------------------------------------
Use-PvLab -Name "W9 ($size; D249 W3): With ready hosts of the project on windows/amd64 at l's type and on each Linux platform at xs's, each held by the harness's holder lease," -Body {
  param($lab)
  $records = @(foreach ($plat in 'linux/arm64', 'linux/amd64', 'windows/amd64') {
      New-LpHostRecord -Project $script:WsProject -Platform $plat -InstanceType $script:LpPlatform[$plat].Type[$script:LpPlatform[$plat].Default]
    })
  [void](Set-LpHosts -Lab $lab -Records $records)
  foreach ($plat in 'linux/arm64', 'linux/amd64', 'windows/amd64') { [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $script:WsProject -Platform $plat) }
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  $last = $null
  foreach ($c in @(
      @{ Plat = 'windows/amd64'; Extra = @('--yes'); What = 'answers ready at size l'; Tag = '(plant ws3-win-default-size-m)' }
      @{ Plat = 'linux/arm64'; Extra = @('--yes'); What = 'answers ready at size xs, its document''s members as before'; Tag = '(plants ws10-default-size-xl-always, rd1-linux-default-m)' }
      @{ Plat = 'linux/amd64'; Extra = @('--yes'); What = 'answers ready at size xs, its document''s members as before'; Tag = '(plants ws10-default-size-xl-always, rd1-linux-default-m)' })) {
    $before = Get-LpSnapshot $lab
    $run = Invoke-LpCreate -Lab $lab -Project $script:WsProject -Extra (@('--platform', $c.Plat) + $c.Extra) -StandIn $standIn
    $p = Get-LpReadyProblems -Lab $lab -Run $run -Project $script:WsProject -Platform $c.Plat -Size $script:LpPlatform[$c.Plat].Default
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
    if ($run.Json -is [hashtable]) {
      $members = @($run.Json.Keys | Sort-Object) -join ','
      $keys = @('id', 'project', 'state', 'platform', 'profile', 'size', 'ttl_seconds', 'created_at', 'expires_at', 'ssh')
      if (Test-ConformanceHostFlag -ConformanceHome $lab) {
        $keys += 'host'
        if ($run.Json['host'] -cne (Get-ConformanceHostName $c.Plat)) { $p.Add('The document names another host') }
      }
      $want = @($keys | Sort-Object) -join ','
      if ($members -cne $want) { $p.Add("The document's members are not those of a lease with no gpu and no resident: $members") }
    }
    $results["create --platform $($c.Plat) --yes with no --size $($c.What) $($c.Tag)"] = $p
    $last = $p
  }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $last.Add($x) }
  return $results
}
Use-PvLab -NoCa -Name "W9 ($size; D206 G4a): With the project listed for linux/amd64 alone and no host, a create with --gpu and no --size" -Body {
  param($lab)
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name $script:WsProject
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  $results["create --platform windows/amd64 --gpu l4 --yes is at size xl, no_capacity alone (plant ws4-gpu-no-xl-default)"] = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--platform', $win, '--gpu', 'l4', '--yes') -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject $win)) -Size 'xl' -Gpu 'l4'
  # D206 G4d: 4xl is asked by name, and is no size refusal; nor is l on windows/amd64 with no GPU (D249 W1). linux/amd64,
  # the one platform the list approves, is test-unmet-lease-platform-create.ps1's.
  foreach ($c in @(
      @{ Plat = 'windows/amd64'; Size = 'l'; Plant = '(plant ws1-win-column-no-l)' }
      @{ Plat = 'windows/amd64'; Size = '4xl'; Plant = '(plant xs5-win-column-no-4xl)' }
      @{ Plat = 'linux/arm64'; Size = '4xl'; Plant = '(plant xs3-arm64-column-no-4xl)' })) {
    $results["create --platform $($c.Plat) --size $($c.Size), with no host, is refused for no size: no_capacity alone, at size $($c.Size) $($c.Plant)"] = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--platform', $c.Plat, '--size', $c.Size) -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject $c.Plat)) -Size $c.Size -Platform $c.Plat
  }
  $last = $null
  foreach ($plat in 'linux/arm64', 'linux/amd64') {
    $message = "Platform '$plat' has no GPU 'l4'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64."
    $last = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--platform', $plat, '--gpu', 'l4', '--yes') -Codes @('unsupported_platform') -Messages @($message) -Size 'xl' -Gpu 'l4' -Platform $plat
    $results["create --platform $plat --gpu l4 --yes is at size xl, unsatisfiable with one reason, unsupported_platform, and no size reason (plants gp1-driver-no-gpu, ws4-gpu-no-xl-default)"] = $last
  }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $last.Add($x) }
  return $results
}

# ---- W11: a plan ------------------------------------------------------------------------------------------------
Use-PvLab -NoCa -Name "W11 ($size; D206 G4d; D249 W3): With the project listed for linux/amd64 alone and no host, a plan lease" -Body {
  param($lab)
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name $script:WsProject
  $small = Join-Path $lab.Root 'ws-small.json'
  $huge = Join-Path $lab.Root 'ws-huge.json'
  Write-PvText -Lab $lab -Path $small -Text (Get-WsPlanText 1)
  Write-PvText -Lab $lab -Path $huge -Text (Get-WsPlanText 32)
  $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
  $results = [ordered]@{}
  $results['of 2 agents at once on windows/amd64 is size l, no_capacity alone (plant ws5-plan-keeps-size)'] = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--platform', $win, '--plan', $small) -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject $win)) -Size 'l'
  $results['of the same 2 agents on linux/arm64 is size s, as before, no_capacity alone (plant ws6-plan-xl-everywhere)'] = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--plan', $small, '--platform', 'linux/arm64') -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject 'linux/arm64')) -Size 's' -Platform 'linux/arm64'
  $before = Get-LpSnapshot $lab
  $run = Invoke-LpCreate -Lab $lab -Project $script:WsProject -Extra @('--platform', $win, '--plan', $huge) -StandIn $standIn
  $p = Get-PvUnsatisfiableDocProblems -Run $run -Project $script:WsProject -Codes @('plan_too_large')
  if ($run.Json -is [hashtable] -and ($run.Json['size'] -cne 'xl' -or $run.Json['platform'] -cne $win)) { $p.Add('The document is not at size xl on windows/amd64') }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $results['of 33 agents at once on windows/amd64 is plan_too_large alone, at size xl (plant p4-no-agent-cap)'] = $p
  # F3 of #0575: the largest plan that fits, 32 agents, is not 4xl on any platform.
  $largest = Join-Path $lab.Root 'ws-largest.json'
  Write-PvText -Lab $lab -Path $largest -Text (Get-WsPlanText 31)
  $results['of 32 agents at once, the largest a size holds, on windows/amd64 is size xl, its own size, larger than l, and not 4xl, no_capacity alone (plants xs1-plan-picks-4xl, rd6-win-plan-always-l)'] = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--platform', $win, '--plan', $largest) -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject $win)) -Size 'xl'
  $last = Test-WsRefused -Lab $lab -StandIn $standIn -Extra @('--plan', $largest, '--platform', 'linux/arm64') -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage $script:WsProject 'linux/arm64')) -Size 'xl' -Platform 'linux/arm64'
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $last.Add($x) }
  $results['of the same 32 agents on linux/arm64 is size xl and not 4xl, no_capacity alone (plant xs1-plan-picks-4xl)'] = $last
  return $results
}

# ---- W4: a host of a smaller type that no lease holds -----------------------------------------------------------
foreach ($c in @(@{ Type = 'm8a.xlarge'; Gpu = '' }, @{ Type = 'g6.xlarge'; Gpu = 'l4' })) {
  $sub = $c
  Use-PvLab -Name "W4 (driver.md#on-a-ready-host; D206 G4b): With the windows/amd64 record ready at $($sub.Type), which the map holds no more, and no lease of the project," -Body {
    param($lab)
    [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project $script:WsProject -Platform $win -InstanceType $sub.Type)))
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $extra = @('--platform', $win, '--size', 'xl')
    if ($sub.Gpu) { $extra += @('--gpu', $sub.Gpu) }
    $before = Get-LpSnapshot $lab
    $run = Invoke-LpCreate -Lab $lab -Project $script:WsProject -Extra $extra -StandIn $standIn
    $p = Get-LpPendingProblems -Lab $lab -Run $run -Project $script:WsProject -Platform $win
    foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
    foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project $script:WsProject -Platform $win)) { $p.Add($x) }
    $with = if ($sub.Gpu) { " --gpu $($sub.Gpu)" } else { '' }
    return , @{ "create --platform windows/amd64$with answers pending, never no_capacity, and starts one run (no plant: a ready host that no lease holds answers pending whatever the map says of its type)" = $p }
  }
}

Exit-ConformanceRun
