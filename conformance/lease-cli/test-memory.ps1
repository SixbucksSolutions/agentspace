#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.16-T01-S06, #0606; D217): a lease asks for its memory, `agentspace lease create
# --memory <GiB>`. It drives the program AGENTSPACE_CMD names, only through the harness, as a separate process, in a
# throwaway home. It reads the files docs/state.md names in that home alone. Every expectation is taken from the story's
# contract and docs/lease-api.md, never from a program's output; --disk's cases are test-disk.ps1's, the help's are
# test-help.ps1's, the schemas are conformance/schemas/test-schemas.ps1's and a `--board` read with these flags is
# test-board-plan.ps1's.
#
# - `--memory` takes 1 to 65536 GiB, digits alone, trimmed, leading zeros dropped. It goes with every other flag but
#   `--class`, in either order.
# - A lease made with it holds `memory_gib`, right after `size`, `sized_for`, `resident`, `gpu` and `class` and before
#   `disks`, `label` and `ttl_seconds`, in the document and the record; a lease made without it has no such member.
# - Until T02 the driver answers it `unsatisfiable` with `unsupported_memory`, and makes nothing.
#
# The results, each MM<n> in the order printed:
#   The usage errors of --memory, and the pair with --class in both orders.
#   Values that are not a memory, the order in which bad values are reported, and that no refused line made a record.
#   Every accepted form on each platform, and every other flag beside it: document, record and list, the one reason, and
#     that nothing was issued and no host made.
#   Every reason it joins, and a plan no size holds.
#   get, list and release of such a lease, and get, list, renew, touch and release of a ready one whose record holds both
#     members, which only a hand edit makes until T02.
#   A lease with neither flag, which holds neither member, and records written before the members existed.
#
# Plants (docs/conformance.md, "v1.16-T01-S06's cases and plants"; conformance/lease-cli/plants/README.md): each result
# names the plants it certainly fails on, and not every one, or says why it has none. md9 is class beside memory, md10 the
# memory reason left out, md12 the document without memory_gib, md15 memory 0 taken and md16 a resident lease's
# memory_gib dropped. md21 is memory past 65536 taken, and md22 the label read before the memory.
#
# SAFETY. memory-disk-common.ps1's header.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-memory.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the ready,
# pending and hand-edited cases).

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

# A case of one create on the held host that asks for memory: `unsatisfiable` with the memory's reason alone, unless -Codes
# says otherwise, and the member as given.
function Test-MmTaken {
  param(
    [Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Extra, [Parameter(Mandatory)][string]$Memory, [Parameter(Mandatory)][string]$Plants,
    [string]$Platform = 'linux/arm64', [string]$Size = 'm', [string[]]$Codes = @(), [string[]]$Messages = @(), [switch]$Label, [switch]$Aws,
    [string[]]$Shown = @(), [string]$Project = 'mdheld'
  )
  if ($Codes.Count -eq 0) { $Codes = @('unsupported_memory'); $Messages = @((Get-MdMemoryReason $Memory)) }
  $show = if ($Shown.Count -gt 0) { $Shown } else { $Extra }
  $id = Get-MdId
  $line = @('lease', 'create', '--project', $Project) + $(if ($Platform -cne 'linux/arm64') { @('--platform', $Platform) } else { @() }) + $show
  $p = Get-MdTakenProblems -Extra $Extra -Memory $Memory -Project $Project -Platform $Platform -Size $Size -Codes $Codes -Messages $Messages -Label:$Label -Aws:$Aws
  Complete-ConformanceCheck -Name "$id ($script:MdCreate; $script:MdFields): $(Format-ConformanceLine $line) $Say ($Plants)" -Problems $p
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
  # mdheld has a held host on each platform, mdpend a host that no lease holds, and mdother is listed and has no host.
  Initialize-MdHeld -Lab $lab -Pending 'mdpend'
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'mdother'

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

  # ===== Every accepted form =====

  $taken = 'plants md10-no-unsupported-memory, md12-doc-no-memory'
  foreach ($c in @(
      @{ V = '1'; M = '1' }
      @{ V = '8'; M = '8' }
      @{ V = '064'; M = '64' }
      @{ V = '0000065536'; M = '65536' }
      @{ V = '65536'; M = '65536' }
      @{ V = ' 64 '; M = '64' }
      @{ V = "`t64`n"; M = '64'; Shown = @('--memory', '\t64\n') }
      @{ V = "$([char]0x3000)0016"; M = '16'; Shown = @('--memory', '<U+3000>0016') })) {
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { @('--memory', $c.V) }
    Test-MmTaken -Say "keeps memory_gib $($c.M), in the document, the record and the list, and is unsatisfiable with that reason alone, making nothing" -Extra @('--memory', $c.V) -Shown $shown -Memory $c.M -Plants $taken -Aws
  }
  Test-MmTaken -Say 'takes the = form' -Extra @('--memory=16') -Memory '16' -Plants $taken
  Test-MmTaken -Say 'takes the = form in any case' -Extra @('--MEMORY=32') -Memory '32' -Plants $taken
  Test-MmTaken -Say 'keeps memory_gib on linux/amd64' -Extra @('--memory', '48') -Memory '48' -Platform 'linux/amd64' -Plants $taken -Aws
  Test-MmTaken -Say 'keeps memory_gib on windows/amd64, at xl' -Extra @('--memory', '128') -Memory '128' -Platform 'windows/amd64' -Size 'xl' -Plants $taken -Aws
  Test-MmTaken -Say 'answers a figure the size already has in the same way, until T02' -Extra @('--memory', '4') -Memory '4' -Plants $taken

  # ===== Beside the other flags =====

  Test-MmTaken -Say 'takes --size, memory_gib right after it' -Extra @('--size', 'l', '--memory', '32') -Memory '32' -Size 'l' -Plants $taken
  Test-MmTaken -Say 'takes --ttl' -Extra @('--memory', '32', '--ttl', '2h') -Memory '32' -Plants $taken
  Test-Cc "$(Get-MdId) ($script:MdFields): The TTL of that lease is 7200 (no plant: no md plant changes a TTL)" {
    if ($script:MdRun.Json -isnot [hashtable] -or $script:MdRun.Json['ttl_seconds'] -ne 7200) { return 'ttl_seconds is not 7200' }
    $true
  }
  Test-MmTaken -Say 'takes --label, memory_gib before label' -Extra @('--label', '#0553', '--memory', '32') -Memory '32' -Label -Plants $taken
  Test-MmTaken -Say 'takes --wait, which returns at once for an unsatisfiable lease' -Extra @('--memory', '32', '--wait') -Memory '32' -Plants $taken
  Test-MmTaken -Say 'takes --plan, memory_gib right after sized_for' -Extra @('--plan', 'ok.json', '--memory', '32') -Memory '32' -Size 's' -Plants $taken
  Test-MmTaken -Say 'takes --resident, memory_gib right after resident' -Extra @('--resident', '--memory', '8') -Memory '8' -Size 'xs' -Plants "$taken, md16-resident-memory-dropped"
  Test-MmTaken -Say 'takes --resident with --size m' -Extra @('--memory', '24', '--resident', '--size', 'm') -Memory '24' -Plants "$taken, md16-resident-memory-dropped"
  Test-MmTaken -Say 'takes --resident on windows/amd64, at xl' -Extra @('--resident', '--memory', '96') -Memory '96' -Platform 'windows/amd64' -Size 'xl' -Plants "$taken, md16-resident-memory-dropped"
  Test-MmTaken -Say 'takes --gpu, memory_gib right after gpu' -Extra @('--gpu', 'l4', '--memory', '64') -Memory '64' -Platform 'windows/amd64' -Size 'xl' -Plants $taken

  # ===== With the other reasons, in the contract's order =====

  $reason = 'lease-api.md#fields'
  # A platform the held project has no host on is asked of mdother, which the project list names and which has no host.
  foreach ($c in @(
      @{ Say = 'a size no profile has'; Extra = @('--size', 'xxl', '--memory', '8'); Size = 'xxl'; Codes = @('unsupported_size', 'unsupported_memory'); Messages = @((Get-LpSizeMessage 'xxl'), (Get-MdMemoryReason '8')) }
      @{ Say = 'a size windows/amd64 has no type for'; Extra = @('--size', 'm', '--memory', '8'); Platform = 'windows/amd64'; Codes = @('unsupported_size', 'unsupported_memory'); Messages = @((Get-LpWindowsSizeMessage 'm'), (Get-MdMemoryReason '8')) }
      @{ Say = 'a platform that is not supported'; Extra = @('--memory', '8'); Platform = 'windows/arm64'; Project = 'mdother'; Codes = @('unsupported_platform', 'unsupported_memory'); Messages = @((Get-LpPlatformMessage 'windows/arm64'), (Get-MdMemoryReason '8')) }
      @{ Say = 'a profile that is not supported'; Extra = @('--profile', 'agent-linux@1', '--memory', '8'); Codes = @('unsupported_profile', 'unsupported_memory'); Messages = @((Get-LpProfileMessage 'agent-linux@1' 'linux/arm64'), (Get-MdMemoryReason '8')) }
      @{ Say = 'a GPU on linux/arm64'; Extra = @('--gpu', 'l4', '--memory', '8'); Size = 'xl'; Codes = @('unsupported_platform', 'unsupported_memory'); Messages = @((Get-MmGpuPlatform 'linux/arm64' 'l4'), (Get-MdMemoryReason '8')) }
      @{ Say = 'a platform, a profile and a size'; Extra = @('--profile', 'agent-linux@1', '--size', 'xxl', '--memory', '8'); Platform = 'darwin/arm64'; Size = 'xxl'; Project = 'mdother'
        Codes = @('unsupported_platform', 'unsupported_profile', 'unsupported_size', 'unsupported_memory'); Messages = @((Get-LpPlatformMessage 'darwin/arm64'), (Get-LpProfileMessage 'agent-linux@1' 'darwin/arm64'), (Get-LpSizeMessage 'xxl'), (Get-MdMemoryReason '8')) })) {
    $sub = @{ Platform = 'linux/arm64'; Size = 'm'; Project = 'mdheld' }
    foreach ($k in $c.Keys) { $sub[$k] = $c[$k] }
    Test-MmTaken -Say "lists the reasons of $($sub.Say) and then the memory's, byte for byte" -Extra $sub.Extra -Memory '8' -Project $sub.Project -Platform $sub.Platform -Size $sub.Size -Codes $sub.Codes -Messages $sub.Messages -Plants 'plants md10-no-unsupported-memory, md12-doc-no-memory'
  }

  $id = Get-MdId
  $r = Invoke-MdLease -Arguments ($W + @('--plan', 'big.json', '--memory', '256'))
  $p = Get-PvUnsatisfiableDocProblems -Run $r -Project 'mdheld' -Codes @('plan_too_large')
  if ($r.Json -is [hashtable] -and @($r.Json['reasons']).Count -ne 1) { $p.Add('There is not exactly one reason') }
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $r -Memory '256')) { $p.Add($x) }
  Complete-ConformanceCheck -Name "$id ($reason): create --plan with a plan no size holds and --memory 256 answers plan_too_large alone, and keeps memory_gib right after sized_for (plants md12-doc-no-memory)" -Problems $p

  # ===== get, list and release of such a lease =====

  $made = Invoke-MdLease -Arguments ($W + @('--memory', '40'))
  $madeId = if ($made.Json -is [hashtable] -and $made.Json.ContainsKey('id')) { [string]$made.Json['id'] } else { '' }
  foreach ($verb in 'get', 'list', 'release') {
    $id = Get-MdId
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not $madeId) { $p.Add('There was no lease') }
    else {
      $line = if ($verb -ceq 'list') { @('list', '--project', 'mdheld') } else { @($verb, $madeId) }
      $r = Invoke-MdLease -Arguments $line
      $schema = if ($verb -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
      foreach ($x in (Get-ConformanceSuccessProblems -Run $r -Schema $schema)) { $p.Add($x) }
      foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $madeId -Memory '40' -What "What $verb printed")) { $p.Add($x) }
      foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $madeId -Memory '40')) { $p.Add($x) }
      if ($verb -cne 'list' -and $r.Json -is [hashtable] -and (ConvertTo-CcCanonical $r.Json) -cne (ConvertTo-CcCanonical $made.Json)) { $p.Add("$verb printed another document than create did") }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-$($verb)): lease $verb of an unsatisfiable lease made with --memory 40 keeps memory_gib, in what it prints and in the record (plants md12-doc-no-memory$(if ($verb -ceq 'release') { ', md10-no-unsupported-memory' }))" -Problems $p
  }

  # ===== A lease with neither flag, and a ready one whose record holds both members =====

  $plainNames = @{
    unsatisfiable = 'id,project,state,platform,profile,size,ttl_seconds,created_at,reasons'
    ready = 'id,project,state,platform,profile,size,ttl_seconds,created_at,expires_at,ssh'
    pending = 'id,project,state,platform,profile,size,ttl_seconds,created_at'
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
  $r = Invoke-MdLease -Arguments ($W + @('--size', 'xxl'))
  Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A create with neither --memory nor --disk that is unsatisfiable has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $r -State unsatisfiable)

  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$script:MdCreate`: A ready and a pending lease with neither flag, and what each command does with a ready lease's memory_gib and disks" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    $ready = Invoke-MdLease -Arguments $W
    Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A ready lease with neither flag has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $ready -State ready)
    $pend = Invoke-MdLease -Arguments @('create', '--project', 'mdpend')
    Complete-ConformanceCheck -Name "$(Get-MdId) ($script:MdFields; $script:MdState): A pending lease with neither flag has today's members alone, in the document and the record $plain" -Problems (Get-MmPlainProblems -Run $pend -State pending)

    # Until T02 no create makes a ready lease that asks for either, so the two members are put into the record of a plain
    # ready lease by hand, where the schema of the state file allows them, and each command MUST keep and print them.
    $seedDisks = ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|64|3000|125', '9876-scratch|32')
    function New-MmSeeded {
      $r = Invoke-MdLease -Arguments @('create', '--project', 'mdheld')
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
      $name = "$(Get-MdId) ($Spec): $Say (plants md12-doc-no-memory, md13-doc-no-disks)"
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
    $r = Invoke-MdLease -Arguments $W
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
    try { Clear-PvCleanup -Lab $lab } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

# ===== Records written before the members existed =====

Use-PvLab -NoCa -Name "$(Get-MdId) ($script:MdState): Beside four stored leases without either member, list prints none of them with one, and a create with --memory adds its own record and leaves the four as they were (plants md10-no-unsupported-memory, md12-doc-no-memory)" -Body {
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
  $l = Invoke-PvLease -Lab $lab -Arguments @('list', '--project', 'mdold') -StandIn $standIn
  $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
  foreach ($r in $old) { foreach ($x in (Get-MdMemberProblems -Text $l.Stdout -Id $r['id'] -What "The listed $($r['state']) lease")) { $p.Add($x) } }
  $run = Invoke-LpCreate -Lab $lab -Project 'mdold' -Extra @('--memory', '8') -StandIn $standIn
  foreach ($x in (Get-MdReasonProblems -Run $run -Project 'mdold' -Codes @('unsupported_memory') -Messages @((Get-MdMemoryReason '8')))) { $p.Add($x) }
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $run -Memory '8')) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1)) { $p.Add($x) }
  return , $p
}

Exit-ConformanceRun
