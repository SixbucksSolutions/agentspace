#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.16-T01-S06, #0606, and E1.16-T02-S01, #0608; D217): a lease asks for its memory,
# `agentspace lease create --memory <GiB>`, and gets it. It drives the program AGENTSPACE_CMD names, only through the
# harness, as a separate process, in a throwaway home. It reads the files docs/state.md names in that home alone. Every
# expectation is taken from the stories' contract, docs/lease-api.md and #0608's pins, never from a program's output;
# --disk's cases are test-disk.ps1's, the help's are test-help.ps1's, the schemas are conformance/schemas/test-schemas.ps1's,
# a `--board` read with these flags is test-board-plan.ps1's, the figure a plan asks for by its agents is the plan files',
# and the type a run gives a host and the zone that takes it are the operator lane's.
#
# - `--memory` takes 1 to 65536 GiB, digits alone, trimmed, leading zeros dropped. It goes with every other flag but
#   `--class`, in either order.
# - A lease made with it holds `memory_gib`, right after `size`, `sized_for`, `resident`, `gpu` and `class` and before
#   `disks`, `label` and `ttl_seconds`, in the document and the record; a lease made without it and without a plan has no
#   such member. A plan's lease holds its own figure, or --memory's when that is larger.
# - A host meets a lease only when it has at least its size's vCPUs and at least the larger of the memory asked and that of
#   the size's own type. On Linux a size's own type is its C type (D217 M1), so `c9g.xlarge`, 4 vCPUs and 8 GiB, meets
#   `m` and not `m` with 9 GiB, and an `m9g.xlarge` meets both.
# - A lease the held host does not meet for memory alone is `no_capacity`; one that no lease holds is `pending`, and its
#   run is started; and one that no type of the size's vCPUs has is `unsupported_memory`, in one of three forms.
#
# The results, each MM<n> in the order printed:
#   The usage errors of --memory, and the pair with --class in both orders.
#   Values that are not a memory, the order in which bad values are reported, and that no refused line made a record.
#   Every accepted form on a held host that meets it, `ready`, and forms past the size, refused.
#   Held hosts that have the memory or not, on each platform, and every other flag beside it.
#   Hosts that no lease holds, `pending`, with the run started once.
#   The most memory of each size and of each GPU at each size, and one GiB past it, on each platform.
#   Every reason it joins, and plans.
#   get, list and release of such a lease, and get, list, renew, touch and release of a ready one whose record holds both
#     members, which only a hand edit makes until #0609.
#   A lease with neither flag, which holds neither member, and records written before the members existed.
#
# Plants (docs/conformance.md, "v1.16-T01-S06's cases and plants" and "v1.16-T02-S01's cases and plants";
# conformance/lease-cli/plants/README.md): each result names the plants it certainly fails on, and not every one, or says
# why it has none. md9 is class beside memory, md10 the memory reason left out, md12 the document without memory_gib, md15
# memory 0 taken and md16 a resident lease's memory_gib dropped. md21 is memory past 65536 taken, and md22 the label read
# before the memory. mm1 is memory left out of what a host meets, mm2 the refusal that names the wrong size and mm3 a
# plan's memory left off the lease.
#
# SAFETY. memory-disk-common.ps1's header.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-memory.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the ready,
# pending, held and hand-edited cases).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'memory-disk-common.ps1')
Assert-ConformanceCanRun

$script:MdPrefix = 'MM'
$values = 'lease-api.md#values'
$needsValue = "Option --memory needs a value. $script:MdHelp"
$emptyValue = "Option --memory has an empty value. $script:MdHelp"
$givenTwice = 'Option --memory is given twice. Give it once.'
$classPair = "Options --class and --memory cannot be given together; each asks for the lease's memory. $script:MdHelp"
$classGpu = "Options --class and --gpu cannot be given together; a GPU lease has no class. $script:MdHelp"
$residentClass = "Options --resident and --class cannot be given together; a resident lease has no class. $script:MdHelp"
$boardNeedsEpic = "Option --board needs --epic, the epic's ticket number. $script:MdHelp"

function Get-MmNotMemory { param([Parameter(Mandatory)][AllowEmptyString()][string]$Given) "Memory '$Given' is not a whole number of GiB that agentspace takes. Give 1 to 65536, as in '64'." }
function Get-MmGpuPlatform { param([Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$Gpu) "Platform '$Platform' has no GPU '$Gpu'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64." }

$script:MmSteps = 0

# A result that needs a CA is SKIPPED with none, its number still taken, so that no number moves.
function Test-MmCa {
  param([Parameter(Mandatory)][string]$Name)
  if ($script:MdLab.CaReady) { return $true }
  Write-ConformanceResult -Name $Name -Status SKIPPED -Reason "No throwaway CA could be made: $($script:MdLab.CaReason)"
  return $false
}

function Get-MmLine {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform)
  @('create', '--project', $Project) + $(if ($Platform -cne 'linux/arm64') { @('--platform', $Platform) } else { @() })
}

# A case of one create that MUST answer `ready` on a held host: the document, the record and the list hold memory_gib as
# given ('' for none), one alias file is made, and no provisioning run is started.
function Test-MmReady {
  param(
    [Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Extra, [AllowEmptyString()][string]$Memory = '', [Parameter(Mandatory)][string]$Plants,
    [string]$Platform = 'linux/arm64', [string]$Size = 'm', [string]$Project = 'mdheld', [switch]$Label, [string[]]$Shown = @()
  )
  $show = if ($Shown.Count -gt 0) { $Shown } else { $Extra }
  $name = "$(Get-MdId) ($script:MdCreate; driver.md#on-a-ready-host): $(Format-ConformanceLine (@('lease') + (Get-MmLine $Project $Platform) + $show)) $Say ($Plants)"
  if (-not (Test-MmCa $name)) { return }
  $before = Get-LpSnapshot $script:MdLab
  $started = @(Get-PvStartedLines $script:MdStandIn).Count
  $r = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line ((Get-MmLine $Project $Platform) + $Extra) -Platform $Platform -Size $Size)
  $script:MdRun = $r
  $p = Get-LpReadyProblems -Lab $script:MdLab -Run $r -Project $Project -Platform $Platform -Size $Size
  foreach ($x in (Get-MdBothProblems -Lab $script:MdLab -Run $r -Memory $Memory -Label:$Label)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $script:MdLab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
  if (@(Get-PvStartedLines $script:MdStandIn).Count -ne $started) { $p.Add('A provisioning run was started') }
  if ($r.Json -is [hashtable] -and $r.Json.ContainsKey('id')) {
    $l = Invoke-MdLease -Arguments @('list', '--project', $Project)
    foreach ($x in (Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json')) { $p.Add("list: $x") }
    foreach ($x in (Get-MdMemberProblems -Text $l.Stdout -Id ([string]$r.Json['id']) -Memory $Memory -Label:$Label -What 'The listed document')) { $p.Add($x) }
  }
  Complete-ConformanceCheck -Name $name -Problems $p
}

# A case of one create that MUST be `unsatisfiable` with exactly the reasons given: the document, the record and the list
# hold memory_gib as given, nothing else changes and no run is started.
function Test-MmRefused {
  param(
    [Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Extra, [AllowEmptyString()][string]$Memory = '', [Parameter(Mandatory)][string]$Plants,
    [Parameter(Mandatory)][string[]]$Codes, [Parameter(Mandatory)][string[]]$Messages,
    [string]$Platform = 'linux/arm64', [string]$Size = 'm', [string]$Project = 'mdheld', [switch]$Label, [switch]$Aws, [string[]]$Shown = @()
  )
  $show = if ($Shown.Count -gt 0) { $Shown } else { $Extra }
  $name = "$(Get-MdId) ($script:MdCreate; $script:MdFields): $(Format-ConformanceLine (@('lease') + (Get-MmLine $Project $Platform) + $show)) $Say ($Plants)"
  $p = Get-MdTakenProblems -Extra $Extra -Memory $Memory -Project $Project -Platform $Platform -Size $Size -Codes $Codes -Messages $Messages -Label:$Label -Aws:$Aws
  Complete-ConformanceCheck -Name $name -Problems $p
}

# A case of one create for a host that no lease holds: `pending`, with memory_gib, its run started exactly once with the
# platform's arguments, and the host record changed only by the start.
function Test-MmPending {
  param(
    [Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Extra, [Parameter(Mandatory)][string]$Memory,
    [Parameter(Mandatory)][string]$Plants, [string]$Platform = 'linux/arm64', [string]$Size = 'm'
  )
  $name = "$(Get-MdId) ($script:MdCreate; driver.md#on-a-ready-host): $(Format-ConformanceLine (@('lease') + (Get-MmLine $Project $Platform) + $Extra)) $Say ($Plants)"
  if (-not (Test-MmCa $name)) { return }
  $script:MmSteps++
  $one = New-PvStandIn -Lab $script:MdLab -Name "pend$($script:MmSteps)"
  $saved = $script:MdStandIn
  $before = Get-LpSnapshot $script:MdLab
  try { $script:MdStandIn = $one; $r = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line ((Get-MmLine $Project $Platform) + $Extra) -Platform $Platform -Size $Size) } finally { $script:MdStandIn = $saved }
  $p = Get-LpPendingProblems -Lab $script:MdLab -Run $r -Project $Project -Platform $Platform -Size $Size
  foreach ($x in (Get-MdBothProblems -Lab $script:MdLab -Run $r -Memory $Memory)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $script:MdLab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
  foreach ($x in (Get-LpStartedOnceProblems -StandIn $one -Project $Project -Platform $Platform)) { $p.Add($x) }
  Complete-ConformanceCheck -Name $name -Problems $p
}

# ===== The first home: errors, then accepted forms, then what each command does with them =====

$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A renew and a touch of a ready lease make one ssh connection (D171 G4)
  $script:MdLab = $lab
  $script:MdStandIn = New-PvStandIn -Lab $lab -Name 'memory'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)
  # A plan of one turn of one story with one subagent, 2 agents and so size s; and one of 33 agents, which no size holds.
  $planText = '{"name":"md-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  $bigStories = @(1..32 | ForEach-Object { '{"name":"s' + $_ + '","subagents":[{"name":"a","model":"Opus","effort":"high"}]}' }) -join ','
  $bigText = '{"name":"md-big","turns":[{"name":"T1","stories":[' + $bigStories + ']}]}'
  foreach ($pl in @(@{ F = 'ok.json'; T = $planText }, @{ F = 'big.json'; T = $bigText })) {
    if (-not (Test-ConformanceSchema -Json $pl.T -Schema 'plan.input.schema.json')) { throw 'The case wrote a plan that does not validate against its schema.' }
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $work $pl.F)), $pl.T, [Text.UTF8Encoding]::new($false))
  }
  # mdheld has a held host on each platform, at the size's own type; mdbig a held linux/arm64 and linux/amd64 host of the
  # M type, and mdr a held linux/arm64 host of the R type; mdpend, mdpamd, mdpwin and mdpgpu each a host that no lease
  # holds; and mdother is listed for linux/amd64 alone and has no host.
  Initialize-MdHeld -Lab $lab -Pending 'mdpend' -More @(
    (New-LpHostRecord -Project 'mdbig' -InstanceType 'm9g.xlarge'),
    (New-LpHostRecord -Project 'mdbig' -Platform 'linux/amd64' -InstanceType 'm8a.xlarge'),
    (New-LpHostRecord -Project 'mdr' -InstanceType 'r9g.xlarge'),
    (New-LpHostRecord -Project 'mdpamd' -Platform 'linux/amd64' -InstanceType $script:LpPlatform['linux/amd64'].Type['m']),
    (New-LpHostRecord -Project 'mdpwin' -Platform 'windows/amd64' -InstanceType $script:LpPlatform['windows/amd64'].Type['xl']),
    (New-LpHostRecord -Project 'mdpgpu' -Platform 'windows/amd64' -InstanceType 'g6.4xlarge'))
  foreach ($held in @(@('mdbig', 'linux/arm64'), @('mdbig', 'linux/amd64'), @('mdr', 'linux/arm64'))) { [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $held[0] -Platform $held[1]) }
  Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name 'mdother','mdheld','mdpend','mdpamd','mdpwin','mdpgpu'

  $W = @('create', '--project', 'mdheld')
  $leaseId = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $board = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  $none = '(no plant: no md plant changes what this line is refused for)'
  $stateAtStart = Get-CcStateCanonical $lab

  # ===== Usage errors =====

  foreach ($c in @(
      @{ Line = @('--memory'); M = $needsValue; Say = 'the flag stands last, with no value' }
      @{ Line = @('--memory', '--wait'); M = $needsValue; Say = 'the next argument starts with --, so the flag has no value' }
      @{ Line = @('--memory='); M = $emptyValue; Say = 'the value is empty' }
      @{ Line = @('--memory', ''); M = $emptyValue; Say = 'the value is empty, given as an argument of its own' }
      @{ Line = @('--memory', '8', '--memory', '8'); M = $givenTwice; Say = 'the flag is given twice, though both say the same' }
      @{ Line = @('--memory', '8', '--MEMORY=16'); M = $givenTwice; Say = 'the flag is given twice, whatever its case' }
      @{ Line = @('--memory', 'x', '--memory', '8'); M = $givenTwice; Say = 'the flag is given twice, which is reported before any value is read' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)): $($c.Say): a usage error on field memory, exit 2, byte for byte $none" ($W + $c.Line) -Field memory -Message $c.M
  }
  foreach ($c in @(
      @{ Line = @('get', $leaseId); Sub = 'get' }
      @{ Line = @('renew', $leaseId); Sub = 'renew' }
      @{ Line = @('release', $leaseId); Sub = 'release' }
      @{ Line = @('touch', $leaseId); Sub = 'touch' }
      @{ Line = @('list'); Sub = 'list' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): agentspace lease $($c.Sub) --memory 8 is an unknown option, a usage error with no field, exit 2, byte for byte $none" ($c.Line + @('--memory', '8')) `
      -Message "Unknown option '--memory' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-MdError "$(Get-MdId) ($script:MdUsage): agentspace project create --memory 8 is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--memory', '8') -Whole `
    -Message "Unknown option '--memory' for agentspace project create. Run 'agentspace project create --help'."
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --memory x --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--memory', 'x', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $script:MdHelp"
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --memory 8 --board without --epic is refused for the partner that is missing, --memory ending no pair with --board $none" ($W + @('--memory', '8', '--board', $board)) -Field epic -Message $boardNeedsEpic

  # --class with --memory, in either order, on field class. A bad value of either is never read.
  foreach ($c in @(
      @{ Line = @('--memory', '8', '--class', 'm'); Say = 'in that order' }
      @{ Line = @('--class', 'm', '--memory', '8'); Say = 'the other way round' }
      @{ Line = @('--MEMORY=8', '--CLASS=C'); Say = 'in capitals, in the = form' }
      @{ Line = @('--memory', 'abc', '--class', 'x'); Say = 'with values that are neither, which a usage error comes before' }
      @{ Line = @('--platform', 'windows/amd64', '--class', 'm', '--memory', '64'); Say = 'on windows/amd64, where a class may be given' }
      @{ Line = @('--class', 'm', '--memory', '8', '--memory', '9'); Say = 'before --memory is given twice, the pair ending first on the line' }
      @{ Line = @('--memory', '8', '--class', 'm', '--gpu', 'l4'); Say = 'the pair that ends first being this one, though --gpu makes one with --class too' }
      @{ Line = @('--memory', '8', '--gpu', 'l4', '--class', 'm'); Say = 'two pairs ending at --class, this one having the flag that stands first' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is a usage error on field class, exit 2, byte for byte: $($c.Say) (plant md9-class-with-memory)" ($W + $c.Line) -Field class -Message $classPair
  }
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --gpu l4 --memory 8 --class m reports --class with --gpu, two pairs ending at --class and --gpu standing first (no plant: md9 leaves --gpu's pair)" ($W + @('--gpu', 'l4', '--memory', '8', '--class', 'm')) -Field class -Message $classGpu
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --resident --memory 8 --class m reports --resident with --class, two pairs ending at --class and --resident standing first (no plant: md9 leaves --resident's pair)" ($W + @('--resident', '--memory', '8', '--class', 'm')) -Field resident -Message $residentClass
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --memory 8 --memory 9 --class m reports --memory given twice, which stands before the pair (no plant: md9 takes no pair's place)" ($W + @('--memory', '8', '--memory', '9', '--class', 'm')) -Field memory -Message $givenTwice
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --class m --memory, with no value, reports the missing value and not the pair $none" ($W + @('--class', 'm', '--memory')) -Field memory -Message $needsValue

  # ===== Values that are not a memory, each quoted as given =====

  $zero = '(plant md15-memory-zero)'
  foreach ($c in @(
      @{ V = '0'; Why = 'zero'; Plant = $zero }
      @{ V = '000'; Why = 'zero with leading zeros'; Plant = $zero }
      @{ V = '65537'; Why = 'one past the largest'; Plant = '(plant md21-memory-no-most)' }
      @{ V = '99999999999999999999'; Why = 'a number that no integer holds'; Plant = '(plant md21-memory-no-most)' }
      @{ V = '-1'; Why = 'a sign, taken as the flag''s value and refused' }
      @{ V = '+1'; Why = 'a sign' }
      @{ V = '1.5'; Why = 'a fraction' }
      @{ V = '8.0'; Why = 'a point' }
      @{ V = '64GiB'; Why = 'a unit' }
      @{ V = '64G'; Why = 'a unit of one letter' }
      @{ V = '6 4'; Why = 'a space inside' }
      @{ V = '1,024'; Why = 'a comma' }
      @{ V = '0x40'; Why = 'another base' }
      @{ V = 'sixty'; Why = 'letters' }
      @{ V = ' '; Why = 'a space alone, which is not empty' }
      @{ V = "`t"; Q = '\u0009'; Why = 'a tab alone, quoted as an escape' }
      @{ V = "6`n4"; Q = '6\u000a4'; Why = 'a line feed inside, quoted as an escape' }
      @{ V = [string][char]0xFF16 + [char]0xFF14; Shown = '<U+FF16><U+FF14>'; Why = 'full-width digits, which are not ASCII' }
      @{ V = [string][char]0x0668; Shown = '<U+0668>'; Why = 'an Arabic digit' }
      @{ V = "$([char]0xFEFF)64"; Shown = '<U+FEFF>64'; Why = 'a byte order mark, which is no whitespace and is not trimmed' })) {
    $quoted = if ($c.ContainsKey('Q')) { $c.Q } else { $c.V }
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.V }
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-MdError "$(Get-MdId) ($values): $(Format-ConformanceLine (@('lease') + $W + @('--memory', $shown))) is invalid_value on field memory, exit 2, with the one message: $($c.Why) $plant" ($W + @('--memory', $c.V)) -Code invalid_value -Field memory -Message (Get-MmNotMemory $quoted)
  }

  # The order: after the size, the GPU and the class, and before the disks, the label and the TTL, whatever the line's order.
  foreach ($c in @(
      @{ Line = @('create', '--memory', '0', '--project', 'a_b'); F = 'project'; Say = 'reports the project' }
      @{ Line = ($W + @('--memory', '0', '--platform', 'linux')); F = 'platform'; Say = 'reports the platform' }
      @{ Line = ($W + @('--memory', '0', '--profile', 'agent-linux@0')); F = 'profile'; Say = 'reports the profile' }
      @{ Line = ($W + @('--memory', '0', '--size', 'toolarge9')); F = 'size'; Say = 'reports the size' }
      @{ Line = ($W + @('--memory', '0', '--gpu', 'a100')); F = 'gpu'; Say = 'reports the GPU' }
      @{ Line = ($W + @('--disk', 'x', '--memory', '0')); F = 'memory'; Say = 'reports the memory, which is read before any disk'; Plant = $zero }
      @{ Line = ($W + @('--label', '#', '--memory', '0')); F = 'memory'; Say = 'reports the memory, which is read before the label'; Plant = '(plants md15-memory-zero, md22-label-before-memory)' }
      @{ Line = ($W + @('--ttl', '8', '--memory', '0')); F = 'memory'; Say = 'reports the memory, which is read before the TTL'; Plant = $zero }
      @{ Line = ($W + @('--memory', '8', '--label', '#')); F = 'label'; Say = 'reports the label, a good memory passing' }
      @{ Line = ($W + @('--memory', '8', '--ttl', '8')); F = 'ttl'; Say = 'reports the TTL, a good memory passing' })) {
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-MdError "$(Get-MdId) (lease-api.md#exit-codes-and-errors): $(Format-ConformanceLine (@('lease') + $c.Line)) $($c.Say) $plant" $c.Line -Code invalid_value -Field $c.F
  }

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$(Get-MdId) ($script:MdState): None of the usage errors and bad values above made a lease record (no plant: a state file refuses what a plant lets through, so no record is made under one)" {
    if ($recorded -cne $stateAtStart) { return 'The lease state file changed after lines that were all refused' }
    $true
  }

  # ===== Every accepted form, on a held host that meets it =====

  $ready = 'plant md12-doc-no-memory'
  foreach ($c in @(
      @{ V = '1'; M = '1' }
      @{ V = '8'; M = '8' }
      @{ V = '008'; M = '8' }
      @{ V = ' 4 '; M = '4' }
      @{ V = "`t6`n"; M = '6'; Shown = @('--memory', '\t6\n') }
      @{ V = "$([char]0x3000)0007"; M = '7'; Shown = @('--memory', '<U+3000>0007') })) {
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { @('--memory', $c.V) }
    Test-MmReady -Say "is ready with memory_gib $($c.M), in the document, the record and the list, the size's own type having it, and starts nothing" -Extra @('--memory', $c.V) -Shown $shown -Memory $c.M -Plants $ready
  }
  Test-MmReady -Say 'takes the = form' -Extra @('--memory=5') -Memory '5' -Plants $ready
  Test-MmReady -Say 'takes the = form in any case' -Extra @('--MEMORY=3') -Memory '3' -Plants $ready

  # A form past what the size has at most is refused, and quoted normalized.
  $past = 'plants md10-no-unsupported-memory, md12-doc-no-memory'
  foreach ($c in @(
      @{ V = '064'; M = '64'; R = (Get-MdMemoryLarger -Gib '64' -Size 'm' -Most 32 -Enough 'l'); Plant = "$past, mm2-wrong-size-named" }
      @{ V = ' 64 '; M = '64'; R = (Get-MdMemoryLarger -Gib '64' -Size 'm' -Most 32 -Enough 'l'); Plant = "$past, mm2-wrong-size-named" }
      @{ V = '0000065536'; M = '65536'; R = (Get-MdMemoryNone -Gib '65536' -Size 'm' -Most 32 -Max 512); Plant = $past }
      @{ V = '65536'; M = '65536'; R = (Get-MdMemoryNone -Gib '65536' -Size 'm' -Most 32 -Max 512); Plant = $past })) {
    Test-MmRefused -Say "keeps memory_gib $($c.M) and is unsatisfiable with that reason alone, making nothing" -Extra @('--memory', $c.V) -Memory $c.M -Codes @('unsupported_memory') -Messages @($c.R) -Aws -Plants $c.Plant
  }

  # ===== Held hosts: the memory they have, and what one without it answers =====

  $lack = 'plants md12-doc-no-memory, mm1-memory-not-met'
  Test-MmRefused -Say 'is no_capacity: the held c9g.xlarge has the vCPUs of m and 8 GiB, and the lease asks for 9' -Extra @('--memory', '9') -Memory '9' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '9' 'm')) -Aws -Plants $lack
  Test-MmRefused -Say 'is no_capacity at the most a size has, 32 GiB at m, which the held host lacks' -Extra @('--memory', '32') -Memory '32' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '32' 'm')) -Plants $lack
  Test-MmRefused -Say 'keeps D66''s message, a host with fewer vCPUs than l asks being a host at a smaller size' -Extra @('--size', 'l') -Codes @('no_capacity') -Messages @((Get-LpSmallerMessage 'mdheld' 'l')) -Size 'l' `
    -Plants 'no plant: no plant lets 4 vCPUs meet 8'
  Test-MmRefused -Say 'keeps D66''s message with memory asked, since the host has fewer vCPUs than l' -Extra @('--size', 'l', '--memory', '32') -Memory '32' -Codes @('no_capacity') -Messages @((Get-LpSmallerMessage 'mdheld' 'l')) -Size 'l' -Plants 'plant md12-doc-no-memory'
  Test-MmRefused -Say 'keeps D66''s message for a memory the host has, since it has fewer vCPUs than l' -Extra @('--size', 'l', '--memory', '8') -Memory '8' -Codes @('no_capacity') -Messages @((Get-LpSmallerMessage 'mdheld' 'l')) -Size 'l' -Plants 'plant md12-doc-no-memory'
  Test-MmRefused -Say 'is no_capacity on linux/amd64, where the held c8a.xlarge has 8 GiB' -Extra @('--memory', '9') -Memory '9' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '9' 'm' -Platform 'linux/amd64')) -Platform 'linux/amd64' -Plants $lack
  Test-MmReady -Say 'is ready on linux/amd64 at the held c8a.xlarge''s own 8 GiB' -Extra @('--memory', '8') -Memory '8' -Platform 'linux/amd64' -Plants $ready
  Test-MmReady -Say 'is ready on windows/amd64 at xl, whose own type has 64 GiB' -Extra @('--memory', '64') -Memory '64' -Platform 'windows/amd64' -Size 'xl' -Plants $ready
  Test-MmRefused -Say 'is no_capacity on windows/amd64, one GiB past the held m8a.4xlarge''s 64' -Extra @('--memory', '65') -Memory '65' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '65' 'xl' -Platform 'windows/amd64')) -Platform 'windows/amd64' -Size 'xl' -Plants $lack

  Test-MmReady -Say 'is ready on a held m9g.xlarge, whose 16 GiB has one GiB past m''s own 8' -Extra @('--memory', '9') -Memory '9' -Project 'mdbig' -Plants $ready
  Test-MmReady -Say 'is ready on a held m9g.xlarge at all its 16 GiB' -Extra @('--memory', '16') -Memory '16' -Project 'mdbig' -Plants $ready
  Test-MmRefused -Say 'is no_capacity on a held m9g.xlarge, one GiB past its 16' -Extra @('--memory', '17') -Memory '17' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '17' 'm' 'mdbig')) -Project 'mdbig' -Plants $lack
  Test-MmReady -Say 'with neither flag is ready on a held m9g.xlarge, as before v1.16: it meets its size''s vCPUs and memory (D217 M1)' -Extra @() -Project 'mdbig' -Plants 'no plant: no mm plant takes a host of an M type out of the map'
  Test-MmReady -Say 'is ready on a held m8a.xlarge on linux/amd64 at its 16 GiB' -Extra @('--memory', '16') -Memory '16' -Project 'mdbig' -Platform 'linux/amd64' -Plants $ready
  Test-MmReady -Say 'is ready on a held r9g.xlarge at its 32 GiB' -Extra @('--memory', '32') -Memory '32' -Project 'mdr' -Plants $ready
  Test-MmReady -Say 'with neither flag is ready on a held r9g.xlarge' -Extra @() -Project 'mdr' -Plants 'no plant: no mm plant takes a host of an R type out of the map'

  # ===== Beside the other flags, on the held host =====

  Test-MmReady -Say 'takes --size, memory_gib right after it' -Extra @('--size', 's', '--memory', '8') -Memory '8' -Size 's' -Plants $ready
  Test-MmReady -Say 'takes --ttl' -Extra @('--memory', '8', '--ttl', '2h') -Memory '8' -Plants $ready
  $ttlName = "$(Get-MdId) ($script:MdFields): The TTL of that lease is 7200 (no plant: no md plant changes a TTL)"
  if (Test-MmCa $ttlName) {
    Test-Cc $ttlName {
      if ($script:MdRun.Json -isnot [hashtable] -or $script:MdRun.Json['ttl_seconds'] -ne 7200) { return 'ttl_seconds is not 7200' }
      $true
    }
  }
  Test-MmReady -Say 'takes --label, memory_gib before label' -Extra @('--label', '#0553', '--memory', '8') -Memory '8' -Label -Plants $ready
  Test-MmReady -Say 'takes --wait, which returns at once for a ready lease' -Extra @('--memory', '8', '--wait') -Memory '8' -Plants $ready
  Test-MmReady -Say 'takes --resident, memory_gib right after resident' -Extra @('--resident', '--memory', '8') -Memory '8' -Size 'xs' -Plants "$ready, md16-resident-memory-dropped"
  Test-MmReady -Say 'takes --resident with --size m' -Extra @('--memory', '6', '--resident', '--size', 'm') -Memory '6' -Plants "$ready, md16-resident-memory-dropped"
  Test-MmReady -Say 'takes --resident on windows/amd64, at xl' -Extra @('--resident', '--memory', '64') -Memory '64' -Platform 'windows/amd64' -Size 'xl' -Plants "$ready, md16-resident-memory-dropped"
  Test-MmRefused -Say 'takes --resident and more memory than the held xl host has, which answers no_capacity' -Extra @('--resident', '--memory', '96') -Memory '96' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '96' 'xl' -Platform 'windows/amd64')) `
    -Platform 'windows/amd64' -Size 'xl' -Plants "$lack, md16-resident-memory-dropped"

  # ===== Plans (the story's pin P7) =====

  # ok.json has 2 agents, so it is sized s and asks for 6 GiB of its own; big.json has 33, which no size holds.
  $plan = 'plants md12-doc-no-memory, mm3-plan-memory-off'
  Test-MmReady -Say 'takes --plan, whose own 6 GiB for 2 agents the lease holds, right after sized_for' -Extra @('--plan', 'ok.json') -Memory '6' -Size 's' -Plants $plan
  Test-MmReady -Say 'holds the plan''s 6 GiB, the larger, when --memory asks for less' -Extra @('--plan', 'ok.json', '--memory', '4') -Memory '6' -Size 's' -Plants $plan
  Test-MmReady -Say 'holds --memory''s 8 GiB when it is larger than the plan''s 6' -Extra @('--plan', 'ok.json', '--memory', '8') -Memory '8' -Size 's' -Plants $ready
  Test-MmRefused -Say 'is judged by --memory beside a plan when it is larger than the plan''s figure' -Extra @('--plan', 'ok.json', '--memory', '64') -Memory '64' -Codes @('unsupported_memory') `
    -Messages @((Get-MdMemoryLarger -Gib '64' -Size 's' -Most 16 -Enough 'l')) -Size 's' -Plants "$past, mm2-wrong-size-named"

  $id = Get-MdId
  $r = Invoke-MdLease -Arguments ($W + @('--plan', 'big.json', '--memory', '256', '--platform', 'linux/arm64'))
  $p = Get-PvUnsatisfiableDocProblems -Run $r -Project 'mdheld' -Codes @('plan_too_large')
  if ($r.Json -is [hashtable] -and @($r.Json['reasons']).Count -ne 1) { $p.Add('There is not exactly one reason') }
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $r -Memory '256')) { $p.Add($x) }
  Complete-ConformanceCheck -Name "$id (lease-api.md#fields): create --plan with a plan no size holds and --memory 256 answers plan_too_large alone, and keeps memory_gib right after sized_for (plant md12-doc-no-memory)" -Problems $p
  $id = Get-MdId
  $r = Invoke-MdLease -Arguments ($W + @('--plan', 'big.json', '--platform', 'linux/arm64'))
  $p = Get-PvUnsatisfiableDocProblems -Run $r -Project 'mdheld' -Codes @('plan_too_large')
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $r)) { $p.Add($x) }
  Complete-ConformanceCheck -Name "$id (lease-api.md#fields): create --plan with a plan no size holds and no --memory holds no memory_gib (no plant: no mm plant gives such a lease a figure)" -Problems $p

  # ===== Hosts that no lease holds: pending, and the run started once =====

  $pend = 'plant md12-doc-no-memory'
  Test-MmPending -Say 'is pending for an m host no lease holds, whose 8 GiB the lease''s 16 passes, and starts the run once' -Project 'mdpend' -Extra @('--memory', '16') -Memory '16' -Plants $pend
  Test-MmPending -Say 'is pending on linux/amd64, with the run started once' -Project 'mdpamd' -Extra @('--memory', '32') -Memory '32' -Platform 'linux/amd64' -Plants $pend
  Test-MmPending -Say 'is pending on windows/amd64, with the run started once' -Project 'mdpwin' -Extra @('--memory', '128') -Memory '128' -Platform 'windows/amd64' -Size 'xl' -Plants $pend
  Test-MmPending -Say 'with a GPU is pending, memory_gib right after gpu, with the run started once' -Project 'mdpgpu' -Extra @('--gpu', 'l4', '--memory', '64') -Memory '64' -Platform 'windows/amd64' -Size 'xl' -Plants $pend

  # ===== The most of each size, and one GiB past it =====

  # At the most, a lease is never unsupported_memory: on mdother, which has no host and is not approved for the platform,
  # it is no_capacity for that alone, and on mdheld for the memory or the vCPUs its host lacks. One GiB past the most is
  # unsupported_memory, naming the smallest size that has it, or that none has it.
  $most = 'plant md12-doc-no-memory'
  foreach ($c in @(
      @{ S = 'xs'; G = '16' }, @{ S = 's'; G = '16' }, @{ S = 'm'; G = '32' }, @{ S = 'l'; G = '64' }, @{ S = 'xl'; G = '128' }, @{ S = '2xl'; G = '256' }, @{ S = '4xl'; G = '512' })) {
    Test-MmRefused -Say "takes the most that size $($c.S) has, so it is no_capacity for the host alone" -Extra @('--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Project 'mdother' -Codes @('no_capacity') `
      -Messages @((Get-LpNotApprovedMessage 'mdother' 'linux/arm64')) -Plants $most
  }
  foreach ($c in @(
      @{ S = 'xs'; G = '16'; M = (Get-MdMemoryHeld '16' 'xs' -Platform 'linux/amd64'); Plants = $lack }, @{ S = 's'; G = '16'; M = (Get-MdMemoryHeld '16' 's' -Platform 'linux/amd64'); Plants = $lack },
      @{ S = 'm'; G = '32'; M = (Get-MdMemoryHeld '32' 'm' -Platform 'linux/amd64'); Plants = $lack }, @{ S = 'l'; G = '64'; M = (Get-LpSmallerMessage 'mdheld' 'l' -Platform 'linux/amd64'); Plants = $most },
      @{ S = 'xl'; G = '128'; M = (Get-LpSmallerMessage 'mdheld' 'xl' -Platform 'linux/amd64'); Plants = $most }, @{ S = '2xl'; G = '256'; M = (Get-LpSmallerMessage 'mdheld' '2xl' -Platform 'linux/amd64'); Plants = $most },
      @{ S = '4xl'; G = '512'; M = (Get-LpSmallerMessage 'mdheld' '4xl' -Platform 'linux/amd64'); Plants = $most })) {
    Test-MmRefused -Say "takes the most that size $($c.S) has on linux/amd64, so it is no_capacity for the held host alone" -Extra @('--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform 'linux/amd64' -Codes @('no_capacity') -Messages @($c.M) -Plants $c.Plants
  }
  foreach ($c in @(@{ S = 'xl'; G = '128' }, @{ S = '2xl'; G = '256' }, @{ S = '4xl'; G = '512' })) {
    Test-MmRefused -Say "takes the most that size $($c.S) has on windows/amd64" -Extra @('--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform 'windows/amd64' -Project 'mdother' -Codes @('no_capacity') `
      -Messages @((Get-LpNotApprovedMessage 'mdother' 'windows/amd64')) -Plants $most
  }
  foreach ($c in @(
      @{ U = 'l4'; S = 'xl'; G = '64' }, @{ U = 'l4'; S = '2xl'; G = '128' }, @{ U = 'l4'; S = '4xl'; G = '256' },
      @{ U = 'l40s'; S = 'xl'; G = '128' }, @{ U = 'l40s'; S = '2xl'; G = '256' }, @{ U = 'l40s'; S = '4xl'; G = '512' })) {
    Test-MmRefused -Say "takes the most that size $($c.S) has with an $($c.U)" -Extra @('--gpu', $c.U, '--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform 'windows/amd64' -Project 'mdother' -Codes @('no_capacity') `
      -Messages @((Get-LpNotApprovedMessage 'mdother' 'windows/amd64')) -Plants $most
  }

  # Where the smallest size that has it is 4xl, the plant that names the largest names it too.
  $named = "$past, mm2-wrong-size-named"
  foreach ($platform in 'linux/arm64', 'linux/amd64') {
    foreach ($c in @(
        @{ S = 'xs'; G = '17'; Most = 16; E = 'm' }, @{ S = 's'; G = '17'; Most = 16; E = 'm' }, @{ S = 'xs'; G = '33'; Most = 16; E = 'l' }, @{ S = 'm'; G = '33'; Most = 32; E = 'l' },
        @{ S = 'l'; G = '65'; Most = 64; E = 'xl' }, @{ S = 'xl'; G = '129'; Most = 128; E = '2xl' }, @{ S = '2xl'; G = '257'; Most = 256; E = '4xl' }, @{ S = 's'; G = '512'; Most = 16; E = '4xl' })) {
      $plants = if ($c.E -ceq '4xl') { $past } else { $named }
      Test-MmRefused -Say "is one past or more than size $($c.S) has, and names $($c.E), the smallest that has it" -Extra @('--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform $platform -Codes @('unsupported_memory') `
        -Messages @((Get-MdMemoryLarger -Gib $c.G -Size $c.S -Most $c.Most -Enough $c.E)) -Plants $plants
    }
    Test-MmRefused -Say 'is past what 4xl has, so no size has it' -Extra @('--size', '4xl', '--memory', '513') -Memory '513' -Size '4xl' -Platform $platform -Codes @('unsupported_memory') `
      -Messages @((Get-MdMemoryNone -Gib '513' -Size '4xl' -Most 512 -Max 512)) -Plants $past
    Test-MmRefused -Say 'is past what any size has' -Extra @('--size', 'xs', '--memory', '513') -Memory '513' -Size 'xs' -Platform $platform -Codes @('unsupported_memory') `
      -Messages @((Get-MdMemoryNone -Gib '513' -Size 'xs' -Most 16 -Max 512)) -Plants $past
  }
  foreach ($c in @(@{ S = 'xl'; G = '129'; Most = 128; E = '2xl' }, @{ S = '2xl'; G = '257'; Most = 256; E = '4xl' })) {
    $plants = if ($c.E -ceq '4xl') { $past } else { $named }
    Test-MmRefused -Say "is past what size $($c.S) has on windows/amd64" -Extra @('--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform 'windows/amd64' -Codes @('unsupported_memory') `
      -Messages @((Get-MdMemoryLarger -Gib $c.G -Size $c.S -Most $c.Most -Enough $c.E)) -Plants $plants
  }
  Test-MmRefused -Say 'is past what any size has on windows/amd64' -Extra @('--size', '4xl', '--memory', '513') -Memory '513' -Size '4xl' -Platform 'windows/amd64' -Codes @('unsupported_memory') `
    -Messages @((Get-MdMemoryNone -Gib '513' -Size '4xl' -Most 512 -Max 512)) -Plants $past
  foreach ($c in @(
      @{ U = 'l4'; S = 'xl'; G = '65'; Most = 64; E = '2xl' }, @{ U = 'l4'; S = 'xl'; G = '129'; Most = 64; E = '4xl' }, @{ U = 'l4'; S = '2xl'; G = '129'; Most = 128; E = '4xl' },
      @{ U = 'l40s'; S = 'xl'; G = '129'; Most = 128; E = '2xl' }, @{ U = 'l40s'; S = '2xl'; G = '257'; Most = 256; E = '4xl' })) {
    $plants = if ($c.E -ceq '4xl') { $past } else { $named }
    Test-MmRefused -Say "is past what size $($c.S) has with an $($c.U), and names $($c.E)" -Extra @('--gpu', $c.U, '--size', $c.S, '--memory', $c.G) -Memory $c.G -Size $c.S -Platform 'windows/amd64' -Codes @('unsupported_memory') `
      -Messages @((Get-MdMemoryLarger -Gib $c.G -Size $c.S -Most $c.Most -Enough $c.E -Gpu $c.U)) -Plants $plants
  }
  foreach ($c in @(@{ U = 'l4'; G = '257'; Max = 256 }, @{ U = 'l40s'; G = '513'; Max = 512 })) {
    Test-MmRefused -Say "is past what any size has with an $($c.U)" -Extra @('--gpu', $c.U, '--memory', $c.G) -Memory $c.G -Size 'xl' -Platform 'windows/amd64' -Codes @('unsupported_memory') `
      -Messages @((Get-MdMemoryNone -Gib $c.G -Size 'xl' -Most $(if ($c.U -ceq 'l4') { 64 } else { 128 }) -Max $c.Max -Gpu $c.U)) -Plants $past
  }

  # ===== With the other reasons, in the contract's order =====

  # A platform the held project has no host on is asked of mdother, which the project list names and which has no host.
  # A memory that a size of a supported platform has gives no memory reason, whatever else is refused.
  $sizeGpu = "Size 'm' has no GPU 'l4'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size."
  foreach ($c in @(
      @{ Say = 'a size no profile has, the memory fitting a size'; Extra = @('--size', 'xxl', '--memory', '8'); Memory = '8'; Size = 'xxl'; Codes = @('unsupported_size'); Messages = @((Get-LpSizeMessage 'xxl')) }
      @{ Say = 'a size no profile has and then memory past any size'; Extra = @('--size', 'xxl', '--memory', '513'); Memory = '513'; Size = 'xxl'; Codes = @('unsupported_size', 'unsupported_memory'); Messages = @((Get-LpSizeMessage 'xxl'), (Get-MdMemoryAny -Gib '513' -Max 512)) }
      @{ Say = 'a size windows/amd64 has no type for, the memory fitting a size there'; Extra = @('--size', 'm', '--memory', '512'); Memory = '512'; Platform = 'windows/amd64'; Codes = @('unsupported_size'); Messages = @((Get-LpWindowsSizeMessage 'm')) }
      @{ Say = 'a size windows/amd64 has no type for and then memory past any size there'; Extra = @('--size', 'm', '--memory', '513'); Memory = '513'; Platform = 'windows/amd64'; Codes = @('unsupported_size', 'unsupported_memory'); Messages = @((Get-LpWindowsSizeMessage 'm'), (Get-MdMemoryAny -Gib '513' -Max 512)) }
      @{ Say = 'a platform that is not supported, the memory fitting m'; Extra = @('--memory', '32'); Memory = '32'; Platform = 'windows/arm64'; Project = 'mdother'; Codes = @('unsupported_platform'); Messages = @((Get-LpPlatformMessage 'windows/arm64')) }
      @{ Say = 'a platform that is not supported and then memory past m'; Extra = @('--memory', '33'); Memory = '33'; Platform = 'windows/arm64'; Project = 'mdother'; Codes = @('unsupported_platform', 'unsupported_memory'); Messages = @((Get-LpPlatformMessage 'windows/arm64'), (Get-MdMemoryLarger -Gib '33' -Size 'm' -Most 32 -Enough 'l')) }
      @{ Say = 'a profile that is not supported and then memory past m'; Extra = @('--profile', 'agent-linux@1', '--memory', '33'); Memory = '33'; Codes = @('unsupported_profile', 'unsupported_memory'); Messages = @((Get-LpProfileMessage 'agent-linux@1' 'linux/arm64'), (Get-MdMemoryLarger -Gib '33' -Size 'm' -Most 32 -Enough 'l')) }
      @{ Say = 'a GPU on linux/arm64, the memory fitting the GPU''s xl'; Extra = @('--gpu', 'l4', '--memory', '64'); Memory = '64'; Size = 'xl'; Codes = @('unsupported_platform'); Messages = @((Get-MmGpuPlatform 'linux/arm64' 'l4')) }
      @{ Say = 'a GPU on linux/arm64, the memory judged by the GPU''s table'; Extra = @('--gpu', 'l4', '--memory', '65'); Memory = '65'; Size = 'xl'; Codes = @('unsupported_platform', 'unsupported_memory'); Messages = @((Get-MmGpuPlatform 'linux/arm64' 'l4'), (Get-MdMemoryLarger -Gib '65' -Size 'xl' -Most 64 -Enough '2xl' -Gpu 'l4')) }
      @{ Say = 'a GPU size that is not one, the memory fitting a GPU size'; Extra = @('--gpu', 'l4', '--size', 'm', '--memory', '256'); Memory = '256'; Platform = 'windows/amd64'; Codes = @('unsupported_size'); Messages = @($sizeGpu) }
      @{ Say = 'a GPU size that is not one and then memory past any with that GPU'; Extra = @('--gpu', 'l4', '--size', 'm', '--memory', '257'); Memory = '257'; Platform = 'windows/amd64'; Codes = @('unsupported_size', 'unsupported_memory'); Messages = @($sizeGpu, (Get-MdMemoryAny -Gib '257' -Max 256 -Gpu 'l4')) }
      @{ Say = 'a platform, a profile and a size'; Extra = @('--profile', 'agent-linux@1', '--size', 'xxl', '--memory', '600'); Memory = '600'; Platform = 'darwin/arm64'; Size = 'xxl'; Project = 'mdother'
        Codes = @('unsupported_platform', 'unsupported_profile', 'unsupported_size', 'unsupported_memory'); Messages = @((Get-LpPlatformMessage 'darwin/arm64'), (Get-LpProfileMessage 'agent-linux@1' 'darwin/arm64'), (Get-LpSizeMessage 'xxl'), (Get-MdMemoryAny -Gib '600' -Max 512)) })) {
    $sub = @{ Platform = 'linux/arm64'; Size = 'm'; Project = 'mdheld' }
    foreach ($k in $c.Keys) { $sub[$k] = $c[$k] }
    $plants = if ($sub.Codes -contains 'unsupported_memory') { "$past$(if (($sub.Messages -join ' ') -cmatch 'The smallest size') { ', mm2-wrong-size-named' })" } else { 'plant md12-doc-no-memory' }
    Test-MmRefused -Say "lists the reasons of $($sub.Say), byte for byte" -Extra $sub.Extra -Memory $sub.Memory -Project $sub.Project -Platform $sub.Platform -Size $sub.Size -Codes $sub.Codes -Messages $sub.Messages -Plants $plants
  }

  # ===== get, list and release of such a lease =====

  $made = Invoke-MdLease -Arguments ($W + @('--memory', '40', '--platform', 'linux/arm64', '--size', 'm'))
  if ($made.Json -isnot [hashtable] -or $made.Json['state'] -cne 'unsatisfiable') { $made.Json = $null }
  $madeId = if ($made.Json -is [hashtable] -and $made.Json.ContainsKey('id')) { [string]$made.Json['id'] } else { '' }
  foreach ($verb in 'get', 'list', 'release') {
    $id = Get-MdId
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not $madeId) { $p.Add('There was no lease') }
    else {
      $line = if ($verb -ceq 'list') { @('list', '--all', '--project', 'mdheld') } else { @($verb, $madeId) }
      $r = Invoke-MdLease -Arguments $line
      $schema = if ($verb -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
      foreach ($x in (Get-ConformanceSuccessProblems -Run $r -Schema $schema)) { $p.Add($x) }
      foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $madeId -Memory '40' -What "What $verb printed")) { $p.Add($x) }
      foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $madeId -Memory '40')) { $p.Add($x) }
      if ($verb -cne 'list' -and $r.Json -is [hashtable] -and (ConvertTo-CcCanonical $r.Json) -cne (ConvertTo-CcCanonical $made.Json)) { $p.Add("$verb printed another document than create did") }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-$($verb)): lease $verb of an unsatisfiable lease made with --memory 40 keeps memory_gib, in what it prints and in the record (plant md12-doc-no-memory)" -Problems $p
  }

  # ===== A lease with neither flag, and a ready one whose record holds both members =====

  $start = if (Test-ConformanceHostFlag -ConformanceHome $lab) { 'id,project,host' } else { 'id,project' }
  $plainNames = @{
    unsatisfiable = "$start,state,platform,profile,size,ttl_seconds,created_at,reasons"
    ready = "$start,state,platform,profile,size,ttl_seconds,created_at,expires_at,ssh"
    pending = "$start,state,platform,profile,size,ttl_seconds,created_at"
  }
  # The problems with a lease with neither flag: its document and its record have today's members, in today's order, and
  # neither word appears anywhere in either. A record also holds `driver` and `touched_at`, which no document prints.
  function Get-MmPlainProblems {
    param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State)
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($x in (Get-ConformanceSuccessProblems -Run $Run)) { $p.Add($x) }
    if ($Run.Json -isnot [hashtable]) { return , $p }
    if ($Run.Json['state'] -cne $State) { $p.Add("The state is '$($Run.Json['state'])', not $State"); return , $p }
    $id = [string]$Run.Json['id']
    $doc = Get-MdLease -Text $Run.Stdout -Id $id
    if (($doc.Names -join ',') -cne $plainNames[$State]) { $p.Add("The document's members are $($doc.Names -join ','), not $($plainNames[$State])") }
    $file = [IO.File]::ReadAllText((Get-CcStatePath $script:MdLab), [Text.UTF8Encoding]::new($false))
    $rec = Get-MdLease -Text $file -Id $id
    if ($null -eq $rec) { $p.Add('The lease is not in the lease state file'); return , $p }
    $names = @($rec.Names | Where-Object { $_ -cne 'driver' -and $_ -cne 'touched_at' }) -join ','
    if ($names -cne $plainNames[$State]) { $p.Add("The record's members but driver and touched_at are $names, not $($plainNames[$State])") }
    foreach ($word in '"memory_gib"', '"disks"') { if ($Run.Stdout.Contains($word)) { $p.Add("The document holds $word") } }
    foreach ($x in (Get-MdMemberProblems -Text $file -Id $id -What 'The record')) { $p.Add($x) }
    if (-not (Test-CcStateFile $script:MdLab)) { $p.Add('The lease state file does not validate against its schema') }
    return , $p
  }
  $plain = '(no plant: no md plant writes a member that was not asked for)'
  $r = Invoke-MdLease -Arguments ($W + @('--size', 'xxl', '--platform', 'linux/arm64'))
  Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A create with neither --memory nor --disk that is unsatisfiable has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $r -State unsatisfiable)

  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$script:MdCreate`: A ready and a pending lease with neither flag, and what each command does with a ready lease's memory_gib and disks" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    $ready = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line $W)
    Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A ready lease with neither flag has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $ready -State ready)
    $pend = Invoke-MdLease -Arguments @('create', '--project', 'mdpend', '--platform', 'linux/arm64', '--size', 'm')
    Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A pending lease with neither flag has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $pend -State pending)

    # No create makes a ready lease that asks for a disk at once, and none writes iops or mbps, so the two members are put
    # into the record of a plain ready lease by hand, as a record of before v1.17 may hold them, where the schema of the
    # state file allows them, and each command MUST keep and print them.
    $seedDisks = ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|64|3000|125', '9876-scratch|32')
    function New-MmSeeded {
      $r = Invoke-MdLease -Arguments @('create', '--project', 'mdheld', '--platform', 'linux/arm64', '--size', 'm')
      if (-not (Test-CcSuccess $r) -or $r.Json -isnot [hashtable] -or $r.Json['state'] -cne 'ready') { return '' }
      $id = [string]$r.Json['id']
      $path = Get-CcStatePath $script:MdLab
      $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))
      $at = $text.IndexOf('"id":"' + $id + '"', [StringComparison]::Ordinal)
      $ttl = $text.IndexOf('"ttl_seconds":', $at, [StringComparison]::Ordinal)
      if ($at -lt 0 -or $ttl -lt 0) { return '' }
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:MdLab -Path $path), $text.Insert($ttl, '"memory_gib":24,"disks":' + $seedDisks + ','), [Text.UTF8Encoding]::new($false))
      if (-not (Test-CcStateFile $script:MdLab)) { throw 'The case wrote a lease state file that does not validate against its schema.' }
      return $id
    }
    function Test-MmKept {
      param([Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][AllowEmptyString()][string]$Id, [Parameter(Mandatory)][string]$Verb, [string]$State = 'ready', [string[]]$Extra = @(), [string]$Spec)
      $name = "$(Get-MdId) ($Spec): $Say (plants md12-doc-no-memory, md13-doc-no-disks, md27-old-record-loses-figures)"
      $p = [System.Collections.Generic.List[string]]::new()
      if (-not $Id) { $p.Add('There was no ready lease to add the members to') }
      else {
        $line = if ($Verb -ceq 'list') { @('list', '--project', 'mdheld') } else { @($Verb, $Id) + $Extra }
        $r = Invoke-MdLease -Arguments $line
        $schema = if ($Verb -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
        foreach ($x in (Get-ConformanceSuccessProblems -Run $r -Schema $schema)) { $p.Add($x) }
        if ($Verb -cne 'list' -and $r.Json -is [hashtable] -and $r.Json['state'] -cne $State) { $p.Add("The state is '$($r.Json['state'])', not $State") }
        foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $Id -Memory '24' -Disks $seedDisks -What "What $Verb printed")) { $p.Add($x) }
        foreach ($x in (Get-MdRecordProblems -Lab $script:MdLab -Id $Id -Memory '24' -Disks $seedDisks)) { $p.Add($x) }
      }
      Complete-ConformanceCheck -Name $name -Problems $p
    }
    $read = New-MmSeeded
    Test-MmKept -Say 'get of a ready lease prints its memory_gib and disks' -Id $read -Verb get -Spec 'lease-api.md#agentspace-lease-get'
    Test-MmKept -Say 'list prints them' -Id $read -Verb list -Spec 'lease-api.md#agentspace-lease-list'
    Test-MmKept -Say 'renew --ttl 2h keeps them' -Id (New-MmSeeded) -Verb renew -Extra @('--ttl', '2h') -Spec 'lease-api.md#agentspace-lease-renew'
    Test-MmKept -Say 'touch keeps them' -Id (New-MmSeeded) -Verb touch -Spec 'lease-api.md#agentspace-lease-touch'
    Test-MmKept -Say 'release keeps them' -Id (New-MmSeeded) -Verb release -State released -Spec 'lease-api.md#agentspace-lease-release'
    $old = New-MmSeeded
    if ($old) { [void](Set-ConformanceRecordMember -ConformanceHome $lab -Id $old -Member 'expires_at' -Value '2020-01-01T00:00:00Z') }
    Test-MmKept -Say 'get of one that has expired keeps them' -Id $old -Verb get -State expired -Spec 'lease-api.md#agentspace-lease-get'

    $id = Get-MdId
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line $W)
    if ($r.Json -isnot [hashtable] -or $r.Json['state'] -cne 'ready') { $p.Add('There was no ready lease with neither flag') }
    else {
      $plainId = [string]$r.Json['id']
      foreach ($c in @(@{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $r = Invoke-MdLease -Arguments @($c.Sub, $plainId)
        foreach ($x in (Get-ConformanceSuccessProblems -Run $r)) { $p.Add("$($c.Sub): $x") }
        foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $plainId -What "What $($c.Sub) printed")) { $p.Add($x) }
        foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $plainId)) { $p.Add("$($c.Sub): $x") }
      }
    }
    Complete-ConformanceCheck -Name "$id ($script:MdFields; $script:MdState): renew, touch and release of a lease with neither flag add neither member $plain" -Problems $p
  }
} catch {
  Write-ConformanceResult -Name 'test-memory.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

# ===== Records written before the members existed =====

Use-PvLab -Name "$(Get-MdId) ($script:MdState): Beside four stored leases without either member, list prints none of them with one, and a create with --memory adds its own record, pending since one of them is, and leaves the four as they were (plant md12-doc-no-memory)" -Body {
  param($lab)
  [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project 'mdold' -InstanceType $script:LpPlatform['linux/arm64'].Type['m'])))
  $refused = New-LpLeaseRecord -State unsatisfiable -Project 'mdold' -CreatedAgo 300
  $refused['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' })
  $old = @(
    $refused
    (New-LpLeaseRecord -State released -Project 'mdold' -CreatedAgo 240 -ExpiresAt (Get-LpTime 3360) -ReleasedAt (Get-LpTime -120))
    (New-LpLeaseRecord -State ready -Project 'mdold' -CreatedAgo 180 -ExpiresAt (Get-LpTime 3420))
    (New-LpLeaseRecord -State pending -Project 'mdold' -CreatedAgo 120)
  )
  Set-LpLeases -Lab $lab -Records $old
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $before = Get-LpSnapshot $lab
  $l = Invoke-PvLease -Lab $lab -Arguments @('list', '--all', '--project', 'mdold') -StandIn $standIn
  $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
  foreach ($r in $old) { foreach ($x in (Get-MdMemberProblems -Text $l.Stdout -Id $r['id'] -What "The listed $($r['state']) lease")) { $p.Add($x) } }
  $run = Invoke-LpCreate -Lab $lab -Project 'mdold' -Extra @('--memory', '8', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  foreach ($x in (Get-LpPendingProblems -Lab $lab -Run $run -Project 'mdold' -Platform 'linux/arm64')) { $p.Add($x) }
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $run -Memory '8')) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -RegistryChanges)) { $p.Add($x) }
  return , $p
}

Exit-ConformanceRun
