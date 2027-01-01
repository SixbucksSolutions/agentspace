#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.2-T03-S03, #0352): contract v3 keeps contract v2 (docs/lease-api.md, Versioning,
# "What v3 keeps of v2", and Schemas; D138 R2 and R3, as the architect ruled R3 for #0352 at 11:00am Eastern,
# 2026-12-05). Every document that a command line without `--resident`, `--gpu`, `--class`, `--label`, `--for`, `--memory` or `--disk` prints, on
# stdout or on stderr, and every `get` and `list` whose output holds no resident lease and none with a `gpu`, a `class`, a `label`, a
# `for`, a `memory_gib` or `disks`, validates against v2's schema in `schemas/v2/` as well as against v3's at the top of `schemas/`; and every
# document that holds a resident lease or one of those members, and every error that names the field `resident`, `gpu`, `class`,
# `label`, `for`, `memory` or `disk`, validates against v3's and fails v2's. From v1.16's T02 (E1.16-T02-S01, #0608; D217 M4)
# the lease of a plan a size holds has `memory_gib` too, with neither flag given, so such a document fails v2's and passes
# it once that member alone is taken out. It drives the lease CLI only as a separate process, through the
# harness, in a throwaway home, with a stand-in provisioning run and a host registry the check seeds, as
# test-v2-compatible.ps1 does. Every expectation is taken from docs/lease-api.md, never from a program's output.
#
# From v1.23 only v3 sees the new host member (D259 H15). The controls check the older
# schemas without it, so a refusal still proves that they reject the member under test.
#
# Groups:
#   Without --resident   Lines that give no `--resident`, in a state file that holds no resident lease: a lease in each
#                        state (ready, pending, expired, released, unsatisfiable), a plan lease, `plan_too_large`, lists,
#                        and an error of each code (usage, invalid_value, out_of_range, not_found, invalid_state), each
#                        validated against v3's and v2's schemas. test-v2-compatible.ps1 runs the whole of v2's set of
#                        lines against both as well; this group is v3's own record of the promise.
#   Beside a resident    The same kinds of line about leases that are not resident, while the state file holds resident
#                        leases: `get`, `renew` and `release` of a plain lease, and a `list` whose filter leaves the
#                        resident leases out, still print v2's documents (lease-api.md, "What v3 keeps of v2").
#   v3's inputs          `create --resident` and what each command prints of a resident lease (ready, pending,
#                        unsatisfiable, expired, released), and a `list` that holds one: validated against v3's schemas,
#                        and each MUST fail v2's, which allow no `resident` member.
#   Controls             Every error that names the field `resident` (a value given, given twice, with `--plan`,
#                        `--board` or `--epic`, with a size other than xs or m) validates against v3's error schema and
#                        fails v2's, v1's and v0's; so a validator that accepted everything, or a file whose v2 schemas
#                        were v3's, could not pass.
#   v1.15's controls     The same for `gpu` (E1.15-T01-S01, #0544), which only contract v3 has: a usage error and an
#                        invalid_value that name the field `gpu`, and a lease document that holds `gpu`.
#   v1.15's class        The same for `class` (E1.15-T02-S12, #0574; D206 G4c), and class r's document (E1.15-T02-S18, #0594; D206 G4f).
#   v1.15's label        The same for `label` (E1.15-T02-S15, #0586; D210 Y9).
#   v1.16's memory       The same for `memory_gib`, `disks` and the fields `memory` and `disk` (E1.16-T01-S06, #0606; D217).
#   v1.20's for          The same for `for` (E1.20-T00a-S03, #0664; D248).
#
# A result at the end shows that every state, every error code and a resident lease in every state were seen, and that
# enough documents were made, so a run that made too few cannot pass.
#
# Plants (each one edit, made in a `git archive` extraction and never in a worktree; a plant's verdict is its tagged
# cases failing AND no case tagged with it passing):
#   c1-v2-schemas-are-v3s       schemas/v2/'s schemas replaced by the top level's (v3's): the v3 inputs' "fails v2's"
#                               checks and the controls fail.
#   c2-plain-doc-has-resident   Every lease document carries "resident": true: the groups without --resident and beside a
#                               resident lease fail.
# Each case names its plant as `(plant <tag>)` or `(no plant: <why>)`.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home, and every create here
# is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host.
# Every write calls Assert-ConformancePath at the call. The program is run with the plans' folder as its working
# folder, so an argument is a bare file name and no check name or message holds a path of the machine's. No program of
# agentspace's but the lease CLI is started, and only through the harness. A failure reason is masked before it is
# printed, and never quotes a value the stand-in captured. Nothing here reads Terry's receipt, credential or board, and
# nothing connects to a port: every line that gives `--board` is refused as a usage error before any request is made,
# and every LOCALSWIM_* variable is removed, by name, from every run.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-v3-compatible.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the ready cases).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')

$script:V3Lab = $null
$script:V3StandIn = $null
$script:V3States = @{}
$script:V3ResidentStates = @{}
$script:V3Codes = @{}
$script:V3Docs = 0
$script:V3Uuid = '\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z'
$script:V3LocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })

# A text for a failure reason: masked by the suite's mask first, then any drive path hidden, whitespace collapsed and the
# length bounded.
function Format-V3Text([string]$Text) {
  $x = ConvertTo-ConformanceMasked ([string]$Text)
  $x = $x -replace '[A-Za-z]:[\\/][^\s''"]*', '<path>'
  $x = $x -replace '\s+', ' '
  if ($x.Length -gt 260) { $x = $x.Substring(0, 260) + '...' }
  return $x
}

function Complete-V3Check {
  param([Parameter(Mandatory)][string]$Name, [AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  if ($null -eq $Problems -or $Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason ((@($Problems | ForEach-Object { Format-V3Text $_ })) -join '; ') }
}

function Invoke-V3Cli {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments)
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:V3StandIn.Path }
  foreach ($n in $script:V3LocalswimNames) { $e[$n] = $null }
  return (Invoke-AgentspaceCli -ConformanceHome $script:V3Lab -Arguments $Arguments -Environment $e)
}

# The schemas of a kind of document, each by its path under schemas/: v3's at the top, v2's, v1's and v0's kept.
function Get-V3Schemas([string]$Kind) {
  switch ($Kind) {
    'lease' { return @{ V3 = 'lease.output.schema.json'; V2 = 'v2/lease.output.schema.json'; V1 = 'v1/lease.output.schema.json'; V0 = 'v0/lease.output.schema.json' } }
    'list' { return @{ V3 = 'lease-list.output.schema.json'; V2 = 'v2/lease-list.output.schema.json'; V1 = 'v1/lease-list.output.schema.json'; V0 = 'v0/lease-list.output.schema.json' } }
    'error' { return @{ V3 = 'error.output.schema.json'; V2 = 'v2/error.output.schema.json'; V1 = 'v1/error.output.schema.json'; V0 = 'v0/error.output.schema.json' } }
  }
}

# Runs a line and checks its document: as the contract says (the helpers validate it against the top level's schema,
# v3's), then against v2's. -Resident marks a document that holds a resident lease, which MUST fail v2's; any other MUST
# hold no `resident` member and MUST validate against v2's. Returns the parsed document, or $null when it did not pass.
function Test-V3Line {
  param(
    [Parameter(Mandatory)][string]$Why, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments,
    [Parameter(Mandatory)][ValidateSet('lease', 'list', 'error')][string]$Kind, [Parameter(Mandatory)][string]$Plant,
    [switch]$Resident, [string]$Code, [string]$Field = '', [string]$State, [string]$LeaseId = '', [string]$ErrState = ''
  )
  $what = switch ($Kind) {
    'lease' { "a$(if ($Resident) { ' resident' }) lease$(if ($State) { ", $State" })" }
    'list' { "a list$(if ($Resident) { ' that holds a resident lease' })" }
    'error' { "a $Code error$(if ($Field) { " for '$Field'" })" }
  }
  $verdict = if ($Resident) { "validates against v3's schema and fails v2's" } else { "validates against v3's schema and v2's" }
  $name = "lease-api.md#versioning: $(Format-ConformanceLine $Arguments) prints $what ($Why) that $verdict $Plant"
  $schemas = Get-V3Schemas $Kind
  $p = [System.Collections.Generic.List[string]]::new()
  $result = $null
  try {
    $run = Invoke-V3Cli -Arguments $Arguments
    if ($Kind -ceq 'error') {
      foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $Code -Field $Field -LeaseId $LeaseId -State $ErrState)) { $p.Add($x) }
      $text = [string]$run.Stderr
      $doc = $run.ErrorJson
    } else {
      foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $schemas.V3)) { $p.Add($x) }
      $text = [string]$run.Stdout
      $doc = $run.Json
    }
    if ($null -ne $doc) {
      $script:V3Docs++
      $older = Get-ConformanceBeforeHost $text
      $leases = @()
      if ($Kind -ceq 'lease') { $leases = @($doc) }
      elseif ($Kind -ceq 'list') { $leases = @($doc['leases']) }
      # From v1.16 a plan's lease holds memory_gib (D217 M4), which only v3's schema has: a document with one MUST fail
      # v2's, and is judged by v2's once that member alone is taken out.
      $asked = $false
      foreach ($l in $leases) {
        if ($l -isnot [hashtable] -or -not $l.ContainsKey('sized_for')) { continue }
        if (@($l['reasons'] | Where-Object { $null -ne $_ } | ForEach-Object { [string]$_['code'] }) -ccontains 'plan_too_large') { continue }
        $asked = $true
        if (-not $l.ContainsKey('memory_gib')) { $p.Add('The lease of a plan a size holds has no memory_gib') }
      }
      if ($asked) {
        if (Test-ConformanceSchema -Json $older -Schema $schemas.V2) { $p.Add("The document validates against $($schemas.V2), contract v2's schema, which has no place for memory_gib") }
        $older = $older -replace '"memory_gib":[0-9]+,', ''
      }
      $v2 = Test-ConformanceSchema -Json $older -Schema $schemas.V2
      if ($Resident -and $v2) { $p.Add("The document validates against $($schemas.V2), contract v2's schema, which has no place for resident") }
      if (-not $Resident -and -not $v2) { $p.Add("The document does not validate against $($schemas.V2), contract v2's schema") }
      $any = $false
      foreach ($l in $leases) {
        if ($l -isnot [hashtable]) { continue }
        if ($l.ContainsKey('resident')) {
          $any = $true
          if ($l['resident'] -isnot [bool] -or $l['resident'] -ne $true) { $p.Add('A resident member is not true') }
          $script:V3ResidentStates[[string]$l['state']] = $true
        } else { $script:V3States[[string]$l['state']] = $true }
        if ($l.ContainsKey('disks')) { $p.Add('A lease holds disks, which only a line with --disk makes') }
        if ($l.ContainsKey('memory_gib') -and -not $l.ContainsKey('sized_for')) { $p.Add('A lease holds memory_gib, which only --memory or a plan gives it') }
      }
      if ($Kind -ne 'error' -and $Resident -and -not $any) { $p.Add('The document holds no resident lease') }
      if ($Kind -ne 'error' -and -not $Resident -and $any) { $p.Add('The document holds a resident lease, which this line MUST NOT print') }
      if ($Kind -ceq 'lease' -and $State -and $doc['state'] -cne $State) { $p.Add("The state is '$($doc['state'])', not '$State'") }
      if ($Kind -ceq 'error') { $script:V3Codes[[string]$doc['code']] = $true }
      if ($p.Count -eq 0) { $result = $doc }
    }
  } catch { $p.Add("It threw: $($_.Exception.Message)") }
  Complete-V3Check -Name $name -Problems $p
  return $result
}

function Skip-V3NoCa([string]$Name) {
  Write-ConformanceResult -Name $Name -Status SKIPPED -Reason "No throwaway CA could be made: $($script:V3Lab.CaReason)"
}

function Get-V3Id($Doc) {
  if ($Doc -is [hashtable] -and [string]$Doc['id'] -cmatch $script:V3Uuid) { return [string]$Doc['id'] }
  return ''
}

function Write-V3Plan {
  param([Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$Text)
  if (-not (Test-ConformanceSchema -Json $Text -Schema 'plan.input.schema.json')) { throw "The case wrote a plan, $File, that does not validate against its schema." }
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $script:V3Lab -Path (Join-Path $script:V3Dir $File)), [Text.UTF8Encoding]::new($false).GetBytes($Text))
  return $File
}

# A plan of one turn of $Stories stories of one subagent each: $Stories + 1 agents at once.
function New-V3PlanText([string]$Name, [int]$Stories) {
  $st = @(1..$Stories | ForEach-Object { '{"name":"s' + $_ + '","subagents":[{"name":"a","model":"Opus","effort":"high"}]}' }) -join ','
  return '{"name":"' + $Name + '","turns":[{"name":"T1","stories":[' + $st + ']}]}'
}

$c1 = '(plant c1-v2-schemas-are-v3s)'
$c2 = '(plant c2-plain-doc-has-resident)'
$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A ready lease's touch or renew makes one ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  $script:V3Lab = $lab
  $script:V3StandIn = New-PvStandIn -Lab $lab -Name 'v3-compatible'
  $script:V3Dir = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $script:V3Dir) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $script:V3Dir)
  $notFound = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $boardId = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  # v3c-ready has a ready host at m's type; v3c-pend has a ready host whose size is not recorded, which answers pending;
  # v3c-nocap has no host and is listed for linux/amd64 alone, so it answers no_capacity (D54). v3c-res is the resident
  # leases' own project, with a ready host at m's type, so that a list filtered to another project leaves them out.
  # v3c-win has no host: xs on windows/amd64 is unsatisfiable with unsupported_size alone, as test-resident.ps1 shows for
  # such a project, and a resident lease with no --size, which is xl there, is no_capacity (D206 G4b). v3c-win and v3c-ready are listed as v3c-nocap is, so that agentspace knows the project of every line
  # for a platform it has no host on (v1.13).
  [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project 'v3c-ready')
  [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project 'v3c-pend' -NoInstanceType)
  [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project 'v3c-res')
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'v3c-nocap', 'v3c-ready', 'v3c-win'
  $okPlan = Write-V3Plan -File 'ok.json' -Text (New-V3PlanText 'v3c-plan' 2)
  $bigPlan = Write-V3Plan -File 'big.json' -Text (New-V3PlanText 'v3c-big' 32)

  # ===== Without --resident, and no resident lease in the state file =====
  $idr = ''; $idx = ''
  if ($lab.CaReady) {
    # From v1.20 a line with no --platform and no --size makes no lease without a yes (D249 W6), and with one it is what it
    # was but for the size (W3).
    [void](Test-V3Line -Why 'a lease asked with no --platform, no --size and no yes, which is refused' -Arguments @('lease', 'create', '--project', 'v3c-ready') -Kind error -Code usage -Field platform -Plant '(plant rq6-left-out-not-asked)')
    $ready = Test-V3Line -Why 'a ready lease' -Arguments @('lease', 'create', '--project', 'v3c-ready', '--yes') -Kind lease -State ready -Plant $c2
    $idr = Get-V3Id $ready
    $p = [System.Collections.Generic.List[string]]::new()
    if ($ready -isnot [hashtable] -or $ready['size'] -cne 'xs') { $p.Add('The lease is not there at size xs') }
    Complete-V3Check -Name 'lease-api.md#size: That lease, asked with --yes and no --size, is at size xs, where v1.19 gave m (plants ws10-default-size-xl-always, rd1-linux-default-m)' -Problems $p
    $idx = Get-V3Id (Test-V3Line -Why 'a ready lease to make expired' -Arguments @('lease', 'create', '--project', 'v3c-ready', '--ttl', '90m', '--platform', 'linux/arm64', '--size', 'm') -Kind lease -State ready -Plant $c2)
    if ($idr) {
      [void](Test-V3Line -Why 'a ready lease read back' -Arguments @('lease', 'get', $idr) -Kind lease -State ready -Plant $c2)
      [void](Test-V3Line -Why 'a ready lease renewed' -Arguments @('lease', 'renew', $idr, '--ttl', '2h') -Kind lease -State ready -Plant $c2)
    } else { Write-ConformanceResult -Name "lease-api.md#versioning: get and renew of a ready lease validate against v3's schema and v2's $c2" -Status FAIL -Reason 'The create printed no ready lease that validates' }
    if ($idx -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $idx -Member 'expires_at' -Value '2020-01-01T00:00:00Z')) {
      [void](Test-V3Line -Why 'an expired lease' -Arguments @('lease', 'get', $idx) -Kind lease -State expired -Plant $c2)
      [void](Test-V3Line -Why 'an expired lease cannot be renewed' -Arguments @('lease', 'renew', $idx) -Kind error -Code invalid_state -LeaseId $idx -ErrState expired -Plant '(no plant: an error document has no lease in it)')
    } else { Write-ConformanceResult -Name "lease-api.md#versioning: an expired lease validates against v3's schema and v2's $c2" -Status FAIL -Reason 'There was no ready lease to make expired' }
  } else { Skip-V3NoCa "lease-api.md#versioning: a ready lease and an expired one validate against v3's schema and v2's $c2" }
  $idp = Get-V3Id (Test-V3Line -Why 'a pending lease' -Arguments @('lease', 'create', '--project', 'v3c-pend', '--platform', 'linux/arm64', '--size', 'm') -Kind lease -State pending -Plant $c2)
  if ($idp) { [void](Test-V3Line -Why 'a pending lease read back' -Arguments @('lease', 'get', $idp) -Kind lease -State pending -Plant $c2) }
  [void](Test-V3Line -Why 'an unsupported size' -Arguments @('lease', 'create', '--project', 'v3c-ready', '--size', 'xxl', '--platform', 'linux/arm64') -Kind lease -State unsatisfiable -Plant $c2)
  [void](Test-V3Line -Why 'xs on windows/amd64, without --resident' -Arguments @('lease', 'create', '--project', 'v3c-win', '--platform', 'windows/amd64', '--size', 'xs') -Kind lease -State unsatisfiable -Plant $c2)
  [void](Test-V3Line -Why 'no capacity' -Arguments @('lease', 'create', '--project', 'v3c-nocap', '--platform', 'linux/arm64', '--size', 'm') -Kind lease -State unsatisfiable -Plant $c2)
  [void](Test-V3Line -Why 'a plan lease' -Arguments @('lease', 'create', '--project', 'v3c-nocap', '--plan', $okPlan, '--platform', 'linux/arm64') -Kind lease -State unsatisfiable -Plant $c2)
  [void](Test-V3Line -Why 'a plan no size holds' -Arguments @('lease', 'create', '--project', 'v3c-nocap', '--plan', $bigPlan, '--platform', 'linux/arm64') -Kind lease -State unsatisfiable -Plant $c2)
  if ($idp) { [void](Test-V3Line -Why 'a pending lease released' -Arguments @('lease', 'release', $idp) -Kind lease -State released -Plant $c2) }
  [void](Test-V3Line -Why 'every lease' -Arguments @('lease', 'list', '--all') -Kind list -Plant $c2)
  [void](Test-V3Line -Why 'two states' -Arguments @('lease', 'list', '--state', 'released,unsatisfiable') -Kind list -Plant $c2)
  [void](Test-V3Line -Why 'no lease matches' -Arguments @('lease', 'list', '--project', 'nobody-has-this') -Kind list -Plant '(no plant: an empty list holds no lease)')
  $noLease = '(no plant: an error document has no lease in it)'
  foreach ($e in @(
      @{ A = @(); F = '' }
      @{ A = @('lease', 'create'); F = 'project' }
      @{ A = @('lease', 'create', '--project', 'v3c-ready', '--size', ''); F = 'size' }
      @{ A = @('lease', 'create', '--project', 'v3c-ready', '--plan', $okPlan, '--size', 'm'); F = 'plan' }
      @{ A = @('lease', 'create', '--project', 'v3c-ready', '--board', $boardId); F = 'epic' }
      @{ A = @('lease', 'create', '--project', 'v3c-ready', '--turn', 'T1'); F = 'turn' }
      @{ A = @('lease', 'get', $notFound, '--resident'); F = '' }
      @{ A = @('lease', 'list', '--resident'); F = '' }
    )) {
    [void](Test-V3Line -Why 'a usage error' -Arguments $e.A -Kind error -Code usage -Field $e.F -Plant $noLease)
  }
  [void](Test-V3Line -Why 'a value outside its form' -Arguments @('lease', 'create', '--project', 'a_b') -Kind error -Code invalid_value -Field project -Plant $noLease)
  [void](Test-V3Line -Why 'a TTL out of range' -Arguments @('lease', 'create', '--project', 'v3c-ready', '--ttl', '48h') -Kind error -Code out_of_range -Field ttl -Plant $noLease)
  [void](Test-V3Line -Why 'a lease ID that names no lease' -Arguments @('lease', 'get', $notFound) -Kind error -Code not_found -LeaseId $notFound -Plant $noLease)

  # v1.13 (lease-api.md, "Changes in v1.13, within v3"): a create for a project agentspace does not know is refused
  # with unknown_project, a code contract v3 alone has, and makes no lease.
  $name = "lease-api.md#changes-in-v113-within-v3: lease create --project v3c-unlisted is an unknown_project error that validates against v3's error schema and fails v2's, v1's and v0's, and records nothing (plant up2-old-answer)"
  $p = [System.Collections.Generic.List[string]]::new()
  try {
    $stateBefore = Get-CcStateCanonical $lab
    $run = Invoke-V3Cli -Arguments @('lease', 'create', '--project', 'v3c-unlisted', '--platform', 'linux/arm64', '--size', 'm')
    foreach ($x in (Get-ConformanceUnknownProjectProblems -Run $run -Project 'v3c-unlisted')) { $p.Add($x) }
    $text = [string]$run.Stderr
    $pair = Get-V3Schemas 'error'
    if (-not [string]::IsNullOrWhiteSpace($text)) {
      foreach ($v in 'V2', 'V1', 'V0') {
        if (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for the code unknown_project") }
      }
    }
    if ((Get-CcStateCanonical $lab) -cne $stateBefore) { $p.Add('The lease state file was changed') }
  } catch { $p.Add("It threw: $($_.Exception.Message)") }
  Complete-V3Check -Name $name -Problems $p

  # ===== v3's inputs: resident leases, which v2's schemas MUST refuse =====
  $ids = @{}
  if ($lab.CaReady) {
    # A plain lease first holds v3c-res's host at m, so that an xs lease is placed on it at once (driver.md, "On a ready
    # host"), as test-resident.ps1 does.
    $idHold = Get-V3Id (Test-V3Line -Why 'the plain lease that holds the resident project''s host at m' -Arguments @('lease', 'create', '--project', 'v3c-res', '--platform', 'linux/arm64', '--size', 'm') -Kind lease -State ready -Plant $c2)
    $ids.Ready = Get-V3Id (Test-V3Line -Resident -Why 'create --resident' -Arguments @('lease', 'create', '--project', 'v3c-res', '--resident', '--platform', 'linux/arm64', '--size', 'xs') -Kind lease -State ready -Plant $c1)
    $ids.M = Get-V3Id (Test-V3Line -Resident -Why 'create --resident --size m' -Arguments @('lease', 'create', '--project', 'v3c-res', '--RESIDENT', '--size', 'M', '--platform', 'linux/arm64') -Kind lease -State ready -Plant $c1)
    if ($ids.Ready) {
      [void](Test-V3Line -Resident -Why 'get of a resident lease' -Arguments @('lease', 'get', $ids.Ready) -Kind lease -State ready -Plant $c1)
      [void](Test-V3Line -Resident -Why 'renew of a resident lease' -Arguments @('lease', 'renew', $ids.Ready) -Kind lease -State ready -Plant $c1)
    }
    if ($ids.M -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $ids.M -Member 'expires_at' -Value '2020-01-01T00:00:00Z')) {
      [void](Test-V3Line -Resident -Why 'an expired resident lease' -Arguments @('lease', 'get', $ids.M) -Kind lease -State expired -Plant $c1)
      [void](Test-V3Line -Resident -Why 'an expired resident lease released' -Arguments @('lease', 'release', $ids.M) -Kind lease -State released -Plant $c1)
    } else { Write-ConformanceResult -Name "lease-api.md#versioning: an expired resident lease validates against v3's schema and fails v2's $c1" -Status FAIL -Reason 'There was no ready resident lease of size m to make expired' }
    # Beside the resident leases: what is printed of a plain lease is still v2's.
    if ($idHold) {
      [void](Test-V3Line -Why 'get of a plain lease while the state file holds resident leases' -Arguments @('lease', 'get', $idHold) -Kind lease -State ready -Plant $c2)
      [void](Test-V3Line -Why 'renew of a plain lease while the state file holds resident leases' -Arguments @('lease', 'renew', $idHold) -Kind lease -State ready -Plant $c2)
    }
    [void](Test-V3Line -Why 'a list filtered to another project, while the state file holds resident leases' -Arguments @('lease', 'list', '--all', '--project', 'v3c-ready') -Kind list -Plant $c2)
    [void](Test-V3Line -Resident -Why 'a list that holds the resident leases' -Arguments @('lease', 'list', '--all', '--project', 'v3c-res') -Kind list -Plant $c1)
    if ($ids.Ready) { [void](Test-V3Line -Resident -Why 'release of a resident lease' -Arguments @('lease', 'release', $ids.Ready) -Kind lease -State released -Plant $c1) }
    if ($idHold) { [void](Test-V3Line -Why 'release of a plain lease while the state file holds resident leases' -Arguments @('lease', 'release', $idHold) -Kind lease -State released -Plant $c2) }
  } else { Skip-V3NoCa "lease-api.md#versioning: a ready resident lease, and what each command prints of it, validate against v3's schema and fail v2's $c1" }
  $ids.Pend = Get-V3Id (Test-V3Line -Resident -Why 'create --resident on a host whose size is not recorded' -Arguments @('lease', 'create', '--project', 'v3c-pend', '--resident', '--platform', 'linux/arm64', '--size', 'xs') -Kind lease -State pending -Plant $c1)
  if ($ids.Pend) { [void](Test-V3Line -Resident -Why 'a pending resident lease released' -Arguments @('lease', 'release', $ids.Pend) -Kind lease -State released -Plant $c1) }
  # From v1.20 a resident line with no --size needs a yes too (D249 W6), and on windows/amd64 it stays xl (W3).
  [void](Test-V3Line -Why 'create --resident on windows/amd64 with no --size and no yes, which is refused' -Arguments @('lease', 'create', '--project', 'v3c-win', '--resident', '--platform', 'windows/amd64') -Kind error -Code usage -Field size -Plant '(plant rq6-left-out-not-asked)')
  $win = Test-V3Line -Resident -Why 'create --resident on windows/amd64, which asks for xl there' -Arguments @('lease', 'create', '--project', 'v3c-win', '--resident', '--platform', 'windows/amd64', '--yes') -Kind lease -State unsatisfiable -Plant $c1
  $p = [System.Collections.Generic.List[string]]::new()
  if ($win -isnot [hashtable] -or $win['size'] -cne 'xl') { $p.Add('The lease is not there at size xl') }
  Complete-V3Check -Name 'lease-api.md#size: That resident lease is at size xl, never l, the smallest size windows/amd64 takes (plant rd2-win-resident-l)' -Problems $p
  [void](Test-V3Line -Resident -Why 'create --resident with no capacity' -Arguments @('lease', 'create', '--project', 'v3c-nocap', '--resident', '--ttl', '2h', '--platform', 'linux/arm64', '--size', 'xs') -Kind lease -State unsatisfiable -Plant $c1)
  [void](Test-V3Line -Resident -Why 'every lease, the resident ones among them' -Arguments @('lease', 'list', '--all') -Kind list -Plant $c1)

  # ===== Controls: every error that names resident passes v3's error schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ Why = '--resident given a value'; A = @('--resident=yes') }
      @{ Why = '--resident given twice'; A = @('--resident', '--Resident') }
      @{ Why = '--resident with --plan'; A = @('--resident', '--plan', $okPlan) }
      @{ Why = '--plan with --resident'; A = @('--plan', $okPlan, '--resident') }
      @{ Why = '--resident with --board'; A = @('--resident', '--board', $boardId) }
      @{ Why = '--epic with --resident'; A = @('--epic', '7', '--resident') }
      @{ Why = '--resident with --size l'; A = @('--resident', '--size', 'l') }
      @{ Why = '--size xxl with --resident'; A = @('--size', 'xxl', '--resident') }
    )) {
    $name = "lease-api.md#schemas: Control: $($c.Why) is a usage error for the field resident, which only contract v3 has, so it validates against v3's error schema and fails v2's, v1's and v0's $c1"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code usage -Field resident)) { $p.Add($x) }
      $text = [string]$run.Stderr
      $pair = Get-V3Schemas 'error'
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for the field resident") }
        }
        $script:V3Codes['usage'] = $true
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # ===== Controls of v1.15: what names or holds gpu passes v3's schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ What = '--gpu given twice, a usage error for the field gpu'; A = @('--gpu', 'l4', '--gpu', 'l4'); Code = 'usage'; Kind = 'error'; Plant = $c1 }
      @{ What = '--gpu a100, an invalid_value for the field gpu'; A = @('--gpu', 'a100'); Code = 'invalid_value'; Kind = 'error'; Plant = $c1 }
      @{ What = '--gpu l4, a lease document that holds gpu'; A = @('--gpu', 'l4', '--platform', 'linux/arm64', '--size', 'xl'); Code = ''; Kind = 'lease'; Plant = '(plants c1-v2-schemas-are-v3s, c2-plain-doc-has-resident)' }
    )) {
    $name = "lease-api.md#schemas: Control: create $($c.What), which only contract v3 has, validates against v3's schema and fails v2's, v1's and v0's $($c.Plant)"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      $pair = Get-V3Schemas $c.Kind
      if ($c.Kind -ceq 'error') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $c.Code -Field gpu)) { $p.Add($x) }
        $text = [string]$run.Stderr
      } else {
        foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $pair.V3)) { $p.Add($x) }
        $text = [string]$run.Stdout
        if ($run.Json -isnot [hashtable] -or $run.Json['gpu'] -cne 'l4') { $p.Add('The document does not hold gpu l4') }
      }
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        $older = Get-ConformanceBeforeHost $text
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $older -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for gpu") }
        }
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # ===== Controls of #0574: what names or holds class passes v3's schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ What = '--class given twice, a usage error for the field class'; A = @('--class', 'c', '--class', 'c'); Code = 'usage'; Kind = 'error'; Plant = $c1 }
      @{ What = '--class x, an invalid_value for the field class'; A = @('--class', 'x'); Code = 'invalid_value'; Kind = 'error'; Plant = $c1 }
      @{ What = '--class c, a lease document that holds class'; A = @('--class', 'c', '--platform', 'linux/arm64', '--size', '2xl'); Code = ''; Kind = 'lease'; Holds = 'c'; Plant = '(plants c1-v2-schemas-are-v3s, c2-plain-doc-has-resident, cs3-class-not-stored)' }
      @{ What = '--class r, a lease document that holds class'; A = @('--class', 'r', '--platform', 'linux/arm64', '--size', 'm'); Code = ''; Kind = 'lease'; Holds = 'r'; Plant = '(plants c1-v2-schemas-are-v3s, c2-plain-doc-has-resident, cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    )) {
    $name = "lease-api.md#schemas: Control: create $($c.What), which only contract v3 has, validates against v3's schema and fails v2's, v1's and v0's $($c.Plant)"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      $pair = Get-V3Schemas $c.Kind
      if ($c.Kind -ceq 'error') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $c.Code -Field class)) { $p.Add($x) }
        $text = [string]$run.Stderr
      } else {
        foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $pair.V3)) { $p.Add($x) }
        $text = [string]$run.Stdout
        if ($run.Json -isnot [hashtable] -or $run.Json['class'] -cne $c.Holds) { $p.Add("The document does not hold class $($c.Holds)") }
      }
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        $older = Get-ConformanceBeforeHost $text
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $older -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for class") }
        }
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # ===== Controls of #0586: what names or holds label passes v3's schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ What = '--label given twice, a usage error for the field label'; A = @('--label', '#0553', '--label', '#0553'); Code = 'usage'; Kind = 'error'; Plant = $c1 }
      @{ What = '--label #abc, an invalid_value for the field label'; A = @('--label', '#abc'); Code = 'invalid_value'; Kind = 'error'; Plant = '(plants c1-v2-schemas-are-v3s, lb5-hash-letters-taken)' }
      @{ What = '--label #0553, a lease document that holds label'; A = @('--label', '#0553', '--platform', 'linux/arm64', '--size', 'm'); Code = ''; Kind = 'lease'; Plant = '(plants c1-v2-schemas-are-v3s, lb6-not-in-document)' }
    )) {
    $name = "lease-api.md#schemas: Control: create $($c.What), which only contract v3 has, validates against v3's schema and fails v2's, v1's and v0's $($c.Plant)"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      $pair = Get-V3Schemas $c.Kind
      if ($c.Kind -ceq 'error') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $c.Code -Field label)) { $p.Add($x) }
        $text = [string]$run.Stderr
      } else {
        foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $pair.V3)) { $p.Add($x) }
        $text = [string]$run.Stdout
        if ($run.Json -isnot [hashtable] -or $run.Json['label'] -cne '#0553') { $p.Add('The document does not hold label #0553') }
      }
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        $older = Get-ConformanceBeforeHost $text
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $older -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for label") }
        }
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # ===== Controls of #0664: what names or holds for passes v3's schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ What = '--for given twice, a usage error for the field for'; A = @('--for', 'agentspace', '--for', 'agentspace'); Code = 'usage'; Kind = 'error'; Plant = $c1 }
      @{ What = '--for a_b, an invalid_value for the field for'; A = @('--for', 'a_b'); Code = 'invalid_value'; Kind = 'error'; Plant = '(plants c1-v2-schemas-are-v3s, fr11-any-name-taken)' }
      @{ What = '--for agentspace, a lease document that holds for'; A = @('--for', 'agentspace', '--platform', 'linux/arm64', '--size', 'm'); Code = ''; Kind = 'lease'; Plant = '(plants c1-v2-schemas-are-v3s, fr1-not-in-document)' }
    )) {
    $name = "lease-api.md#schemas: Control: create $($c.What), which only contract v3 has, validates against v3's schema and fails v2's, v1's and v0's $($c.Plant)"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      $pair = Get-V3Schemas $c.Kind
      if ($c.Kind -ceq 'error') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $c.Code -Field for)) { $p.Add($x) }
        $text = [string]$run.Stderr
      } else {
        foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $pair.V3)) { $p.Add($x) }
        $text = [string]$run.Stdout
        if ($run.Json -isnot [hashtable] -or $run.Json['for'] -cne 'agentspace') { $p.Add('The document does not hold for agentspace') }
      }
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        $older = Get-ConformanceBeforeHost $text
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $older -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for for") }
        }
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # ===== Controls of #0606: what names or holds memory_gib or disks passes v3's schema and fails v2's, v1's and v0's =====
  foreach ($c in @(
      @{ What = '--memory given twice, a usage error for the field memory'; A = @('--memory', '8', '--memory', '8'); Code = 'usage'; Field = 'memory'; Kind = 'error'; Plant = $c1 }
      @{ What = '--memory 0, an invalid_value for the field memory'; A = @('--memory', '0'); Code = 'invalid_value'; Field = 'memory'; Kind = 'error'; Plant = '(plants c1-v2-schemas-are-v3s, md15-memory-zero)' }
      @{ What = 'a fifth --disk, a usage error for the field disk'; A = @('--disk', 'a-a:64', '--disk', 'b-b:64', '--disk', 'c-c:64', '--disk', 'd-d:64', '--disk', 'e-e:64'); Code = 'usage'; Field = 'disk'; Kind = 'error'; Plant = '(plants c1-v2-schemas-are-v3s, md8-fifth-disk-taken)' }
      @{ What = '--disk data-disk:64, an invalid_value for the field disk'; A = @('--disk', 'data-disk:64'); Code = 'invalid_value'; Field = 'disk'; Kind = 'error'; Plant = '(plants c1-v2-schemas-are-v3s, md2-empty-words-taken)' }
      @{ What = '--memory 8, a lease document that holds memory_gib'; A = @('--memory', '8', '--platform', 'linux/arm64', '--size', 'm'); Code = ''; Kind = 'lease'; Holds = 'memory_gib'; Plant = '(plants c1-v2-schemas-are-v3s, c2-plain-doc-has-resident, md12-doc-no-memory)' }
      @{ What = '--disk a-repo:64, a lease document that holds disks'; A = @('--disk', 'a-repo:64', '--platform', 'linux/arm64', '--size', 'm'); Code = ''; Kind = 'lease'; Holds = 'disks'; Plant = '(plants c1-v2-schemas-are-v3s, c2-plain-doc-has-resident, md13-doc-no-disks)' }
    )) {
    $name = "lease-api.md#schemas: Control: create $($c.What), which only contract v3 has, validates against v3's schema and fails v2's, v1's and v0's $($c.Plant)"
    $p = [System.Collections.Generic.List[string]]::new()
    try {
      $run = Invoke-V3Cli -Arguments (@('lease', 'create', '--project', 'v3c-nocap') + $c.A)
      $pair = Get-V3Schemas $c.Kind
      if ($c.Kind -ceq 'error') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code $c.Code -Field $c.Field)) { $p.Add($x) }
        $text = [string]$run.Stderr
      } else {
        foreach ($x in (Get-ConformanceSuccessProblems -Run $run -Schema $pair.V3)) { $p.Add($x) }
        $text = [string]$run.Stdout
        if ($run.Json -isnot [hashtable] -or -not $run.Json.ContainsKey($c.Holds)) { $p.Add("The document does not hold $($c.Holds)") }
      }
      if ([string]::IsNullOrWhiteSpace($text)) { $p.Add('There is no document') }
      else {
        if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema $pair.V3)) { $p.Add("The document does not validate against $($pair.V3), contract v3's schema") }
        $older = Get-ConformanceBeforeHost $text
        foreach ($v in 'V2', 'V1', 'V0') {
          if (Test-ConformanceSchema -Json $older -Schema $pair[$v]) { $p.Add("The document validates against $($pair[$v]), which has no place for what it holds") }
        }
      }
    } catch { $p.Add("It threw: $($_.Exception.Message)") }
    Complete-V3Check -Name $name -Problems $p
  }

  # --- Every state and code was seen, a resident lease in every state, and enough documents were made ---
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($s in 'ready', 'pending', 'expired', 'released', 'unsatisfiable') {
    if (-not $script:V3States.ContainsKey($s)) { $p.Add("No lease that is not resident was validated in the state $s") }
    if (-not $script:V3ResidentStates.ContainsKey($s)) { $p.Add("No resident lease was validated in the state $s") }
  }
  foreach ($c in 'usage', 'invalid_value', 'out_of_range', 'not_found', 'invalid_state') { if (-not $script:V3Codes.ContainsKey($c)) { $p.Add("No error with the code $c was validated") } }
  if ($script:V3Docs -lt 40) { $p.Add("Only $($script:V3Docs) documents were validated, not at least 40") }
  $doneName = 'lease-api.md#versioning: Every state, a resident lease in every state and every error code was printed and validated, in at least 40 documents (no plant: it counts what the cases above saw)'
  if ($p.Count -gt 0 -and -not $lab.CaReady) { Write-ConformanceResult -Name $doneName -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)" }
  else { Complete-V3Check -Name $doneName -Problems $p }
} catch {
  Write-ConformanceResult -Name 'test-v3-compatible.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(Format-V3Text $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}
Exit-ConformanceRun
