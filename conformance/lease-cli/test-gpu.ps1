#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.15-T01-S01, #0544; D206 G1, G2, G2a, G3): a lease that asks for a GPU,
# `agentspace lease create --gpu <model>`. It drives the program AGENTSPACE_CMD names, only through the harness, as a
# separate process, in a throwaway home with a throwaway CA. It reads the files docs/state.md names in that home alone,
# and loads no prototype code. Every expectation is taken from the story's pins, C1 to C7, never from a program's output;
# the help (C8) is test-help.ps1's, and the schemas (C9) are conformance/schemas/test-schemas.ps1's.
#
#   C1  --gpu is a flag with a value, l4 or l40s, trimmed and lowercased, given once. No value, an empty value and twice
#       are the ordinary usage errors, field `gpu`; on any other subcommand it is an unknown option.
#   C2  Another value is invalid_value, exit 2, field `gpu`, quoting the value as given; never out_of_range.
#   C3  `gpu` is checked right after `size` and before `ttl`.
#   C4  --gpu with --plan, --board or --epic (field `gpu`), and --resident with --gpu (field `resident`), are usage
#       errors in either order, reported where the later flag stands, as create's other pairs are.
#   C5  The record and the lease document hold `gpu` right after `size`, only when it was asked, in every state, and
#       renew, touch and release keep it.
#   C7  With a GPU, a platform other than windows/amd64 and a size other than xl, 2xl and 4xl are unsatisfiable, exit 0, each
#       with its own message in place of the plain one, both listed when both apply; the profile's rule is unchanged.
#   C7a (D206 G4b) A --gpu create with no --size asks for xl, whatever the platform.
#
# WHICH HOST MEETS A GPU LEASE is story S02's (E1.15-T01-S02, #0545; D206 G5, N3). The ready cases of C5 seed a ready
# host of the model each asks for, at or above its size, whose record holds a `full_run_at`, and assert what the lease
# holds and keeps. The cases after them, one home each, give a `create` to a `windows/amd64` host that another live ready
# lease holds, and assert the exit code, the state, each reason byte for byte, and whether a provisioning run was
# started: a GPU lease the host meets while its record has no `full_run_at` (pending, one run), the same with one (ready,
# none), a plain lease either way (ready, none), a larger host of the model (ready), and each refusal (the other model, a
# plain host, the model's own type too small, a plain lease larger than the GPU host), and, from D206 G4b, a held host
# of a type smaller than xl's (pending, one run), and, from D206 G4d (#0575), the 4xl hosts of each model. WHAT NO CASE HERE SHOWS: a run
# itself, `place_pending` after it, a host the run resizes, and a host that no lease holds. The stand-in for a run makes
# no host, and no case reaches a GPU host.
#
# THE PLANTS (gp1 to gp6 here, and ws1, ws2, ws4, ws9, xs5, xs7, xs8 and xs10, which conformance/lease-cli/plants/README.md gives; each is one edit to one file under crates/, made in a `git archive` extraction and never in a
# worktree; a plant's verdict is its tagged cases failing AND no case tagged with it passing). Their patches are
# conformance/lease-cli/plants/patches/gp<n>.patch:
#   gp1-driver-no-gpu      create gives the driver no GPU (PlaceRequest.gpu is None), so the driver judges a GPU lease as
#                          a plain one: no reason of a GPU's is given, no GPU lease waits for a full run, and no GPU
#                          lease is refused for its host's GPU. The record still holds `gpu`.
#   gp2-renew-drops        renew drops `gpu` from the record it keeps, and so from its document.
#   gp3-gpu-after-ttl      `gpu` is checked after the TTL, so a bad TTL is reported in place of a bad GPU.
#   gp4-no-full-run-wait   on a ready host, a GPU lease does not wait while the record has no `full_run_at`.
#   gp5-gpu-not-judged     what a host meets is judged without the GPU the lease asks for, so a host of the other model,
#                          or with no GPU, meets a GPU lease.
#   gp6-plain-text-for-t1  a lease refused for its host's GPU is given the reason of a host too small.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is
# given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host. Every
# write calls Assert-ConformancePath at the call. The program is run with a folder of the home as its working folder, so
# `--plan ok.json` names no file of the machine's, and every LOCALSWIM_* variable is removed from every run; each line
# that gives `--board` is refused as a usage error before any request is made.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-gpu.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the pending,
# ready and held-host cases).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')

$create = 'lease-api.md#agentspace-lease-create'
$get = 'lease-api.md#agentspace-lease-get'
$list = 'lease-api.md#agentspace-lease-list'
$renew = 'lease-api.md#agentspace-lease-renew'
$touch = 'lease-api.md#agentspace-lease-touch'
$release = 'lease-api.md#agentspace-lease-release'
$usage = 'lease-api.md#command-lines'
$values = 'lease-api.md#values'
$fields = 'lease-api.md#fields'
$state = 'state.md#the-lease-state-file'

# The types of the throwaway windows/amd64 hosts of the ready cases, one for each model: xl's (D206 G4, G4b).
$script:GpHostTypeL4 = 'g6.4xlarge'
$script:GpHostTypeL40s = 'g6e.4xlarge'
$script:GpLocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })
$script:GpLab = $null
$script:GpStandIn = $null

# --- The messages, byte for byte (the story's pins C2, C4 and C7) --------------------------------------------------

$help = "Run 'agentspace lease create --help'."
$pairPlan = "Options --gpu and --plan cannot be given together; a plan asks for no GPU. $help"
$pairBoard = "Options --gpu and --board cannot be given together; the epic's plan asks for no GPU. $help"
$pairEpic = "Options --gpu and --epic cannot be given together; the epic's plan asks for no GPU. $help"
$pairResident = "Options --resident and --gpu cannot be given together; a resident lease has no GPU. $help"
$pairPlanSize = "Options --plan and --size cannot be given together; the plan picks the size. $help"
$pairResidentSize = "Option --resident takes size xs or m, not 'l'. $help"
$needsValue = "Option --gpu needs a value. $help"
$emptyValue = "Option --gpu has an empty value. $help"
$givenTwice = 'Option --gpu is given twice. Give it once.'

function Get-GpNotGpuMessage { param([Parameter(Mandatory)][string]$Given) "GPU '$Given' is not a GPU that agentspace offers. Use l4 or l40s." }
function Get-GpPlatformMessage { param([Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$Gpu) "Platform '$Platform' has no GPU '$Gpu'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64." }
function Get-GpSizeMessage { param([Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][string]$Gpu) "Size '$Size' has no GPU '$Gpu'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for one with --size xl, or a larger size." }
# D206 G5's, for a host that other leases hold and that has no GPU, or the other model.
function Get-GpWithoutMessage { param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][string]$Gpu) "No capacity can be found for project '$Project' at size '$Size' with GPU '$Gpu': host 'gpu-desktop' is serving other leases without that GPU. Release them first." }

# A ready windows/amd64 host record of $InstanceType, with a `full_run_at` of an hour ago (state.md's last but one
# member, so it stands after every member New-LpHostRecord writes) unless -NoFullRun.
function New-GpHostRecord {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$InstanceType, [switch]$NoFullRun)
  $record = New-LpHostRecord -Project $Project -Platform 'windows/amd64' -InstanceType $InstanceType
  if ($NoFullRun) { return $record }
  return $record.Substring(0, $record.Length - 1) + ',"full_run_at":"' + (Get-PvAgo 3600) + '"}'
}

# One `create --platform windows/amd64` in a home of its own, on a ready host of $HostType that a live ready lease of the
# project holds (the harness's holder lease, a plain one). -Gpu '' is a line without --gpu. $Want is the state the
# document and the stored record MUST have: ready and unsatisfiable start no run, and write no hosts.json; pending starts
# the stand-in once, with the run's five arguments. An unsatisfiable one has one reason, no_capacity, with $Message.
function Test-GpHeld {
  param(
    [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$HostType, [switch]$NoFullRun, [string]$Size = 'xl',
    [AllowEmptyString()][string]$Gpu = '', [Parameter(Mandatory)][ValidateSet('ready', 'pending', 'unsatisfiable')][string]$Want,
    [string]$Message = ''
  )
  $sub = @{ HostType = $HostType; NoFullRun = [bool]$NoFullRun; Size = $Size; Gpu = $Gpu; Want = $Want; Message = $Message }
  Use-PvLab -Name $Name -Body {
    param($lab)
    Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name 'gpheld'
    [void](Set-LpHosts -Lab $lab -Records @((New-GpHostRecord -Project 'gpheld' -InstanceType $sub.HostType -NoFullRun:$sub.NoFullRun)))
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'gpheld' -Platform 'windows/amd64')
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $hostsBefore = Get-PvHostsHash $lab
    $line = @('create', '--project', 'gpheld', '--platform', 'windows/amd64', '--size', $sub.Size)
    if ($sub.Gpu) { $line += @('--gpu', $sub.Gpu) }
    $run = Invoke-PvLease -Lab $lab -Arguments $line -StandIn $standIn
    if ($sub.Want -ceq 'unsatisfiable') {
      $p = Get-LpUnsatProblems -Run $run -Project 'gpheld' -Codes @('no_capacity') -Messages @($sub.Message) -Platform 'windows/amd64' -Size $sub.Size
      if ($run.Json -is [hashtable] -and @($run.Json['reasons']).Count -ne 1) { $p.Add('There is not exactly one reason') }
    } elseif ($sub.Want -ceq 'pending') {
      $p = Get-PvPendingDocProblems -Run $run -Project 'gpheld'
    } else {
      $p = [System.Collections.Generic.List[string]]::new()
      foreach ($x in (Get-ConformanceSuccessProblems -Run $run)) { $p.Add($x) }
    }
    $doc = $run.Json
    if ($doc -isnot [hashtable] -or -not $doc.ContainsKey('id')) { $p.Add('The run printed no lease document') }
    else {
      if ($doc['state'] -cne $sub.Want) { $p.Add("The state is '$(ConvertTo-ConformanceMasked $doc['state'])', not $($sub.Want)") }
      if ($doc['size'] -cne $sub.Size) { $p.Add("The size is '$(ConvertTo-ConformanceMasked $doc['size'])', not $($sub.Size)") }
      $m = Get-GpMemberProblem -Text $run.Stdout -Id ([string]$doc['id']) -Gpu $sub.Gpu -What 'The document'
      if ($m) { $p.Add($m) }
      $rec = Get-CcRecord $lab ([string]$doc['id'])
      if ($null -eq $rec) { $p.Add('The lease is not in the lease state file') }
      elseif ($rec['state'] -cne $sub.Want) { $p.Add("The stored state is '$($rec['state'])', not $($sub.Want)") }
      elseif ($rec['size'] -cne $sub.Size) { $p.Add("The stored size is not $($sub.Size)") }
    }
    if ($sub.Want -ceq 'pending') {
      foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project 'gpheld' -Platform 'windows/amd64')) { $p.Add($x) }
    } else {
      foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
      if ((Get-PvHostsHash $lab) -ne $hostsBefore) { $p.Add('hosts.json was written') }
    }
    return , $p
  }
}

# --- Running and comparing --------------------------------------------------------------------------------------

# Runs `agentspace lease <Arguments>`, with the check's stand-in for a provisioning run and no LOCALSWIM_* variable.
function Invoke-GpLease {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments)
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:GpStandIn.Path }
  foreach ($n in $script:GpLocalswimNames) { $e[$n] = $null }
  Invoke-AgentspaceCli -ConformanceHome $script:GpLab -Arguments (@('lease') + $Arguments) -Environment $e
}

# A run that MUST fail with $Code and $Field ('' for none), and, when $Message is given, MUST print exactly the one error
# document: code, message and field, and no other member. -Whole runs a line that does not start with `lease`.
function Test-GpError {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [string]$Code = 'usage', [string]$Field = '', [string]$Message = '', [switch]$Whole)
  if ($Whole) {
    $e = @{}
    foreach ($n in $script:GpLocalswimNames) { $e[$n] = $null }
    $r = Invoke-AgentspaceCli -ConformanceHome $script:GpLab -Arguments $Arguments -Environment $e
  } else { $r = Invoke-GpLease -Arguments $Arguments }
  $p = Get-ConformanceErrorProblems -Run $r -Code $Code -Field $Field
  if ($Message) {
    $want = '{"code":' + (ConvertTo-Json -InputObject $Code -Compress) + ',"message":' + (ConvertTo-Json -InputObject $Message -Compress)
    if ($Field) { $want += ',"field":' + (ConvertTo-Json -InputObject $Field -Compress) }
    $want += "}`n"
    if ($r.Stderr -cne $want) { $p.Add("Stderr is not the one error document with the message '$Message', byte for byte: $(ConvertTo-ConformanceMasked $r.Stderr.Trim())") }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# The member names, in their order, of the lease with $Id in the JSON text: a lease document, a list, or the lease
# state file. $null when the text holds no such lease.
function Get-GpNames {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id)
  try { $doc = [Text.Json.JsonDocument]::Parse($Text) } catch { return $null }
  try {
    $root = $doc.RootElement
    $leases = [System.Collections.Generic.List[object]]::new()
    $inner = [Text.Json.JsonElement]::new()
    if ($root.TryGetProperty('leases', [ref]$inner)) { foreach ($l in $inner.EnumerateArray()) { $leases.Add($l) } }
    else { $leases.Add($root) }
    foreach ($l in $leases) {
      $v = [Text.Json.JsonElement]::new()
      if ($l.TryGetProperty('id', [ref]$v) -and $v.GetString() -ceq $Id) { return , @($l.EnumerateObject() | ForEach-Object Name) }
    }
    return $null
  } finally { $doc.Dispose() }
}

# The problem with the `gpu` member of the lease with $Id in $Text, or $null. With $Gpu, the member MUST be that string
# and stand right after `size`; with $Gpu '', there MUST be no such member.
function Get-GpMemberProblem {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Gpu, [Parameter(Mandatory)][string]$What)
  $names = Get-GpNames -Text $Text -Id $Id
  if ($null -eq $names) { return "$What does not hold the lease" }
  $at = [Array]::IndexOf([string[]]$names, 'gpu')
  if (-not $Gpu) {
    if ($at -ge 0) { return "$What carries a gpu member, which only a lease made with --gpu has" }
    return $null
  }
  if ($at -lt 0) { return "$What has no gpu member" }
  if ($at -ne [Array]::IndexOf([string[]]$names, 'size') + 1) { return "$What's gpu member does not stand right after size" }
  $doc = ConvertFrom-CcJson $Text
  $lease = if ($doc.ContainsKey('leases')) { @($doc['leases'] | Where-Object { $_['id'] -ceq $Id })[0] } else { $doc }
  if ($lease['gpu'] -isnot [string] -or $lease['gpu'] -cne $Gpu) { return "$What's gpu is not '$Gpu'" }
  return $null
}

# The problem with the stored record's `gpu` member, as Get-GpMemberProblem says it, or that the state file is not valid.
function Get-GpRecordProblem {
  param([Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Gpu)
  $path = Get-CcStatePath $script:GpLab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 'There is no lease state file' }
  $m = Get-GpMemberProblem -Text ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))) -Id $Id -Gpu $Gpu -What 'The record'
  if ($m) { return $m }
  if (-not (Test-CcStateFile $script:GpLab)) { return 'The lease state file does not validate against its schema' }
  return $null
}

# The problem with a successful run that printed a lease in $State with `gpu` as $Gpu ('' for none) in its document and
# its stored record, or $true. It is a check body's last word.
function Get-GpLeaseProblem {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$Gpu)
  if (-not (Test-CcSuccess $Run)) { return "The run was not a valid success: $(Format-CcRun $Run)" }
  $d = ConvertFrom-CcJson $Run.Stdout
  if ($d['state'] -cne $State) { return "The state is '$($d['state'])', not $State" }
  $m = Get-GpMemberProblem -Text $Run.Stdout -Id ([string]$d['id']) -Gpu $Gpu -What 'The document'
  if ($m) { return $m }
  $m = Get-GpRecordProblem -Id ([string]$d['id']) -Gpu $Gpu
  if ($m) { return $m }
  return $true
}

# A ready lease made by create: the run, its ID and Ok.
function New-GpCreate {
  param([Parameter(Mandatory)][string[]]$Extra, [string]$Project = 'gpwin')
  $r = Invoke-GpLease -Arguments (@('create', '--project', $Project) + $Extra)
  $doc = ConvertFrom-CcJson $r.Stdout
  $ok = [bool]((Test-CcSuccess $r) -and $doc -and $doc['state'] -ceq 'ready')
  [pscustomobject]@{ Run = $r; Ok = $ok; Id = $(if ($ok) { [string]$doc['id'] } else { '' }) }
}

# A create that MUST answer unsatisfiable with exactly the reasons given (codes and messages, in order), the platform,
# size and GPU given, and the GPU in its stored record. A GPU of '' is a line without --gpu.
function Test-GpUnsatisfiable {
  param(
    [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string[]]$Extra, [Parameter(Mandatory)][string[]]$Codes,
    [Parameter(Mandatory)][string[]]$Messages, [string]$Platform = 'linux/arm64', [string]$Size = 'xl', [AllowEmptyString()][string]$Gpu = 'l4'
  )
  $r = Invoke-GpLease -Arguments (@('create', '--project', 'gpucase') + $Extra)
  $p = Get-LpUnsatProblems -Run $r -Project 'gpucase' -Codes $Codes -Messages $Messages -Platform $Platform -Size $Size
  if ($r.Json -is [hashtable]) {
    $m = Get-GpMemberProblem -Text $r.Stdout -Id ([string]$r.Json['id']) -Gpu $Gpu -What 'The document'
    if ($m) { $p.Add($m) }
    $m = Get-GpRecordProblem -Id ([string]$r.Json['id']) -Gpu $Gpu
    if ($m) { $p.Add($m) }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A touch or a renew of a ready lease MAY make an ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  $script:GpLab = $lab
  $script:GpStandIn = New-PvStandIn -Lab $lab -Name 'gpu'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)

  # gpucase has no host and is listed for linux/amd64 alone: agentspace knows it, so each line reaches its reasons, and
  # it is approved for no windows/amd64 host. gpwin has a ready windows/amd64 host with an L4, gpwin40 one with an L40S,
  # each after a full run, and gppend one whose size is not recorded, which answers pending.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name 'gpucase','gpwin40','gppend'
  [void](Set-LpHosts -Lab $lab -Records @(
      (New-GpHostRecord -Project 'gpwin' -InstanceType $script:GpHostTypeL4),
      (New-GpHostRecord -Project 'gpwin40' -InstanceType $script:GpHostTypeL40s),
      (New-LpHostRecord -Project 'gppend' -Platform 'windows/amd64')))

  $W = @('create', '--project', 'gpucase')
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $board = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  $none = '(no plant: no plant of this file changes the parser)'

  # ===== Errors, which make no record. They come first, so that the state file shows none of them made one. =====

  # C1: the ordinary usage errors.
  Test-GpError "$usage`: create --gpu, the flag last, has no value: a usage error on field gpu, exit 2, byte for byte $none" ($W + @('--gpu')) -Field gpu -Message $needsValue
  Test-GpError "$usage`: create --gpu --wait has no value, the next argument starting with --: a usage error on field gpu, exit 2 $none" ($W + @('--gpu', '--wait')) -Field gpu -Message $needsValue
  Test-GpError "$usage`: create --gpu= has an empty value: a usage error on field gpu, exit 2, byte for byte $none" ($W + @('--gpu=')) -Field gpu -Message $emptyValue
  Test-GpError "$usage`: create --gpu '' has an empty value: a usage error on field gpu, exit 2 $none" ($W + @('--gpu', '')) -Field gpu -Message $emptyValue
  Test-GpError "$usage`: create --gpu l4 --gpu l4 is given twice: a usage error on field gpu, exit 2, byte for byte $none" ($W + @('--gpu', 'l4', '--gpu', 'l4')) -Field gpu -Message $givenTwice
  Test-GpError "$usage`: create --gpu l4 --GPU=l40s is given twice in any case: a usage error on field gpu, exit 2 $none" ($W + @('--gpu', 'l4', '--GPU=l40s')) -Field gpu -Message $givenTwice
  Test-GpError "$usage`: create --gpu a100 --gpu l4 is given twice, the usage error before any value is read $none" ($W + @('--gpu', 'a100', '--gpu', 'l4')) -Field gpu -Message $givenTwice
  foreach ($c in @(
      @{ Line = @('get', $id, '--gpu', 'l4'); Sub = 'get' }
      @{ Line = @('renew', $id, '--gpu', 'l4'); Sub = 'renew' }
      @{ Line = @('release', $id, '--gpu', 'l4'); Sub = 'release' }
      @{ Line = @('touch', $id, '--gpu', 'l4'); Sub = 'touch' }
      @{ Line = @('list', '--gpu', 'l4'); Sub = 'list' })) {
    Test-GpError "$usage`: agentspace lease $($c.Sub) --gpu l4 is an unknown option, a usage error with no field, exit 2, byte for byte $none" $c.Line `
      -Message "Unknown option '--gpu' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-GpError "$usage`: agentspace project create --gpu l4 is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--gpu', 'l4') -Whole `
    -Message "Unknown option '--gpu' for agentspace project create. Run 'agentspace project create --help'."

  # C2: another value, quoted as given, and never out_of_range.
  foreach ($c in @(
      @{ V = 'a100'; Q = 'a100'; Why = 'a GPU that agentspace does not offer' }
      @{ V = ' A100 '; Q = ' A100 '; Why = 'quoted as given, neither trimmed nor lowercased' }
      @{ V = 'l40'; Q = 'l40'; Why = 'a part of a model''s name' }
      @{ V = 'L4X'; Q = 'L4X'; Why = 'a model''s name with a letter more, its case kept' }
      @{ V = 'l 4'; Q = 'l 4'; Why = 'a space inside, which trimming leaves' }
      @{ V = "l`t4"; Q = 'l\u00094'; Why = 'a tab inside, written as an escape' }
      @{ V = 'l4,l40s'; Q = 'l4,l40s'; Why = 'two models at once' }
      @{ V = '99999999999999999999'; Q = '99999999999999999999'; Why = 'a number, never out_of_range' })) {
    Test-GpError "$values`: $(Format-ConformanceLine (@('lease') + $W + @('--gpu', $c.V))) is invalid_value on field gpu, exit 2, byte for byte: $($c.Why) $none" ($W + @('--gpu', $c.V)) -Code invalid_value -Field gpu -Message (Get-GpNotGpuMessage $c.Q)
  }

  # C3: the order. `gpu` is read after project, platform, profile and size, and before ttl.
  Test-GpError "$values`: create --gpu a100 --project a_b reports the project, which is read first $none" @('create', '--gpu', 'a100', '--project', 'a_b') -Code invalid_value -Field project
  Test-GpError "$values`: create --gpu a100 --platform linux reports the platform, which is read before gpu $none" ($W + @('--gpu', 'a100', '--platform', 'linux')) -Code invalid_value -Field platform
  Test-GpError "$values`: create --gpu a100 --profile agent-linux@0 reports the profile, which is read before gpu $none" ($W + @('--gpu', 'a100', '--profile', 'agent-linux@0')) -Code invalid_value -Field profile
  Test-GpError "$values`: create --gpu a100 --size toolarge9 reports the size, which is read right before gpu, though it stands later on the line $none" ($W + @('--gpu', 'a100', '--size', 'toolarge9')) -Code invalid_value -Field size
  Test-GpError "$values`: create --size toolarge9 --gpu a100 reports the size, the other order on the line $none" ($W + @('--size', 'toolarge9', '--gpu', 'a100')) -Code invalid_value -Field size
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($line in @(
      , @('--gpu', 'a100', '--ttl', '8')
      , @('--ttl', '8', '--gpu', 'a100')
      , @('--gpu', 'a100', '--ttl', '48h'))) {
    $r = Invoke-GpLease -Arguments ($W + $line)
    foreach ($x in (Get-ConformanceErrorProblems -Run $r -Code invalid_value -Field gpu)) { $p.Add("$($line -join ' '): $x") }
  }
  Complete-ConformanceCheck -Name "$values`: A bad GPU is reported before a bad TTL: --gpu a100 with --ttl 8 in either order, and with --ttl 48h, which is out of range (plant gp3-gpu-after-ttl)" -Problems $p
  Test-GpError "$values`: create --gpu l4 --ttl 8 reports the TTL, a good GPU passing $none" ($W + @('--gpu', 'l4', '--ttl', '8')) -Code invalid_value -Field ttl
  Test-GpError "$usage`: create --gpu a100 --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--gpu', 'a100', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $help"

  # C4: the pairs, in either order, each message byte for byte.
  foreach ($c in @(
      @{ Line = @('--gpu', 'l4', '--plan', 'ok.json'); M = $pairPlan; F = 'gpu' }
      @{ Line = @('--plan', 'ok.json', '--gpu', 'l4'); M = $pairPlan; F = 'gpu' }
      @{ Line = @('--gpu', 'l4', '--board', $board); M = $pairBoard; F = 'gpu' }
      @{ Line = @('--board', $board, '--gpu', 'l4'); M = $pairBoard; F = 'gpu' }
      @{ Line = @('--gpu', 'l4', '--epic', '12'); M = $pairEpic; F = 'gpu' }
      @{ Line = @('--epic', '12', '--gpu', 'l4'); M = $pairEpic; F = 'gpu' }
      @{ Line = @('--resident', '--gpu', 'l4'); M = $pairResident; F = 'resident' }
      @{ Line = @('--gpu', 'l4', '--resident'); M = $pairResident; F = 'resident' })) {
    Test-GpError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is a usage error on field $($c.F), exit 2, byte for byte $none" ($W + $c.Line) -Field $c.F -Message $c.M
  }
  # --gpu with --board and --epic: the field is gpu whatever else is on the line, where --epic's other pairs name board
  # once --board stands anywhere; and the message names the pair whose earlier flag stands first.
  foreach ($c in @(
      @{ Line = @('--epic', '12', '--gpu', 'l4', '--board', $board); M = $pairEpic }
      @{ Line = @('--gpu', 'l4', '--epic', '12', '--board', $board); M = $pairEpic }
      @{ Line = @('--gpu', 'l4', '--board', $board, '--epic', '12'); M = $pairBoard }
      @{ Line = @('--board', $board, '--epic', '12', '--gpu', 'l4'); M = $pairBoard }
      @{ Line = @('--epic', '12', '--board', $board, '--gpu', 'l4'); M = $pairEpic })) {
    Test-GpError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is a usage error on field gpu, whatever else is on the line, byte for byte $none" ($W + $c.Line) -Field gpu -Message $c.M
  }
  # A flag that ends two pairs reports the one whose earlier flag stands first.
  foreach ($c in @(
      @{ Line = @('--gpu', 'l4', '--size', 'm', '--plan', 'ok.json'); M = $pairPlan; F = 'gpu' }
      @{ Line = @('--size', 'm', '--gpu', 'l4', '--plan', 'ok.json'); M = $pairPlanSize; F = 'plan' }
      @{ Line = @('--gpu', 'l4', '--size', 'l', '--resident'); M = $pairResident; F = 'resident' }
      @{ Line = @('--size', 'l', '--gpu', 'l4', '--resident'); M = $pairResidentSize; F = 'resident' })) {
    Test-GpError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) reports the pair whose earlier flag stands first, on field $($c.F), byte for byte $none" ($W + $c.Line) -Field $c.F -Message $c.M
  }
  # Where the pair is reported: at the later flag, before any value is read.
  Test-GpError "$usage`: create --gpu l4 --plan ok.json --bogus reports the pair at --plan, never the unknown option after it $none" ($W + @('--gpu', 'l4', '--plan', 'ok.json', '--bogus')) -Field gpu -Message $pairPlan
  Test-GpError "$usage`: create --gpu l4 --bogus --plan ok.json reports the unknown option, which stands before the pair's later flag $none" ($W + @('--gpu', 'l4', '--bogus', '--plan', 'ok.json')) -Message "Unknown option '--bogus' for agentspace lease create. $help"
  Test-GpError "$usage`: create --resident --gpu l4 extra reports the pair at --gpu, never the positional after it $none" ($W + @('--resident', '--gpu', 'l4', 'extra')) -Field resident -Message $pairResident
  Test-GpError "$usage`: create --gpu a100 --plan missing.json --ttl 8 is the pair, before the GPU, the plan file or the TTL is read $none" ($W + @('--gpu', 'a100', '--plan', 'missing.json', '--ttl', '8')) -Field gpu -Message $pairPlan
  Test-GpError "$usage`: create --gpu a100 --resident is the pair and never invalid_value, the GPU being read after usage $none" ($W + @('--gpu', 'a100', '--resident')) -Field resident -Message $pairResident
  Test-GpError "$usage`: create --plan ok.json --gpu, the later flag with no value, is reported as that, on field gpu $none" ($W + @('--plan', 'ok.json', '--gpu')) -Field gpu -Message $needsValue
  Test-GpError "$usage`: create --resident --gpu=, the later flag with an empty value, is reported as that, on field gpu $none" ($W + @('--resident', '--gpu=')) -Field gpu -Message $emptyValue

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$state`: None of the usage errors and bad values above made a lease record (no plant: no plant of this file records a refused line)" {
    if ($recorded -cne 'absent') { return 'There is a lease state file after lines that were all refused' }
    $true
  }

  # ===== C1's spellings, and C7: unsatisfiable lines, which need no CA and no host =====

  # On the default platform and size, so that the platform's reason is the only one, and the document shows the GPU as
  # normalized.
  foreach ($c in @(
      @{ Flag = @('--gpu', 'l4'); Gpu = 'l4' }
      @{ Flag = @('--gpu', 'l40s'); Gpu = 'l40s' }
      @{ Flag = @('--GPU=L40S'); Gpu = 'l40s' }
      @{ Flag = @('--Gpu=l4'); Gpu = 'l4' }
      @{ Flag = @('--gpu', ' L4 '); Gpu = 'l4' }
      @{ Flag = @('--gpu', "`tL40S`t"); Gpu = 'l40s' })) {
    Test-GpUnsatisfiable "$values`: $(Format-ConformanceLine (@('lease') + $W + $c.Flag + '--yes')) is the GPU $($c.Gpu), trimmed and lowercased, in the document and the record right after size; on the default platform it is unsatisfiable with the platform's reason alone, at size xl, a GPU lease's default (plants gp1-driver-no-gpu, ws4-gpu-no-xl-default)" `
      -Extra (@($c.Flag) + '--yes') -Codes unsupported_platform -Messages (Get-GpPlatformMessage 'linux/arm64' $c.Gpu) -Gpu $c.Gpu
  }

  # A platform other than windows/amd64, one agentspace does not support at all included.
  foreach ($c in @(
      @{ Extra = @('--platform', 'linux/amd64', '--gpu', 'l40s'); Platform = 'linux/amd64'; Gpu = 'l40s' }
      @{ Extra = @('--gpu', 'L4', '--platform', 'Linux/X86_64'); Platform = 'linux/amd64'; Gpu = 'l4' }
      @{ Extra = @('--platform', 'windows/arm64', '--gpu', 'l4'); Platform = 'windows/arm64'; Gpu = 'l4' }
      @{ Extra = @('--platform', 'linux/arm64', '--size', 'xl', '--gpu', 'l4'); Platform = 'linux/arm64'; Gpu = 'l4'; Size = 'xl' })) {
    $size = if ($c.Size) { $c.Size } else { 'xl' }
    $line = if ($c.Size) { @($c.Extra) } else { @($c.Extra) + '--yes' }  # A row with no size says yes (D249 W6)
    Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $line)) is unsatisfiable with unsupported_platform alone, the GPU's message in place of the plain one$(if ($c.Size) { ' (plant gp1-driver-no-gpu)' } else { ', at size xl (plants gp1-driver-no-gpu, ws4-gpu-no-xl-default)' })" `
      -Extra $line -Codes unsupported_platform -Messages (Get-GpPlatformMessage $c.Platform $c.Gpu) -Platform $c.Platform -Size $size -Gpu $c.Gpu
  }

  # A size other than xl, 2xl and 4xl, on windows/amd64: every smaller size for each model, and a word that is no size.
  $under = @(foreach ($s in 'xs', 's', 'm', 'l') { foreach ($g in 'l4', 'l40s') { @{ S = $s; Gpu = $g } } }) + @(@{ S = 'xxl'; Gpu = 'l4' })
  foreach ($c in $under) {
    $plant = if ($c.Gpu -ceq 'l4') { '(plants gp1-driver-no-gpu, ws2-gpu-table-keeps-l, xs10-gpu-message-old)' } else { '(plants gp1-driver-no-gpu, xs10-gpu-message-old)' }
    $extra = @('--platform', 'windows/amd64', '--size', $c.S, '--gpu', $c.Gpu)
    Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with unsupported_size alone, the GPU's message in place of the plain one $plant" `
      -Extra $extra -Codes unsupported_size -Messages (Get-GpSizeMessage $c.S $c.Gpu) -Platform 'windows/amd64' -Size $c.S -Gpu $c.Gpu
  }

  # Both, platform first. xs and s are sizes a plain linux/arm64 lease takes, and a GPU lease does not.
  foreach ($c in @(
      @{ P = 'linux/arm64'; S = 's'; Gpu = 'l4' }
      @{ P = 'linux/amd64'; S = 'xs'; Gpu = 'l40s' })) {
    $extra = @('--platform', $c.P, '--size', $c.S, '--gpu', $c.Gpu)
    Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists unsupported_platform then unsupported_size, each the GPU's message $(if ($c.Gpu -ceq 'l4') { '(plants gp1-driver-no-gpu, ws2-gpu-table-keeps-l, xs10-gpu-message-old)' } else { '(plants gp1-driver-no-gpu, xs10-gpu-message-old)' })" `
      -Extra $extra -Codes unsupported_platform, unsupported_size -Messages (Get-GpPlatformMessage $c.P $c.Gpu), (Get-GpSizeMessage $c.S $c.Gpu) -Platform $c.P -Size $c.S -Gpu $c.Gpu
  }

  # The profile's rule and message are unchanged, and it stands between the two.
  $extra = @('--platform', 'windows/arm64', '--profile', 'agent-linux@1', '--size', 'xxl', '--gpu', 'l4')
  Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists the platform, the profile and the size in that order, the profile's message as it was (plants gp1-driver-no-gpu, ws2-gpu-table-keeps-l, xs10-gpu-message-old)" `
    -Extra $extra -Codes unsupported_platform, unsupported_profile, unsupported_size `
    -Messages (Get-GpPlatformMessage 'windows/arm64' 'l4'), (Get-LpProfileMessage 'agent-linux@1' 'windows/arm64'), (Get-GpSizeMessage 'xxl' 'l4') -Platform 'windows/arm64' -Size 'xxl'
  $extra = @('--platform', 'windows/amd64', '--profile', 'agent-linux', '--gpu', 'l4')
  Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with unsupported_profile alone, its message as it was, a GPU lease on windows/amd64 at xl being no reason of its own (no plant: the profile's rule does not read the GPU)" `
    -Extra ($extra + @('--size', 'xl')) -Codes unsupported_profile -Messages (Get-LpProfileMessage 'agent-linux' 'windows/amd64') -Platform 'windows/amd64'
  $extra = @('--platform', 'windows/amd64', '--profile', 'agent-linux', '--size', 's', '--gpu', 'l40s')
  Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists unsupported_profile then the GPU's unsupported_size (plants gp1-driver-no-gpu, xs10-gpu-message-old)" `
    -Extra $extra -Codes unsupported_profile, unsupported_size -Messages (Get-LpProfileMessage 'agent-linux' 'windows/amd64'), (Get-GpSizeMessage 's' 'l40s') -Platform 'windows/amd64' -Size 's' -Gpu 'l40s'

  # With no --size, a GPU lease on windows/amd64 asks for xl (D206 G4b): no size reason, and the host's alone.
  $extra = @('--platform', 'windows/amd64', '--gpu', 'l4', '--yes')
  Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) with no --size asks for xl, and is no_capacity alone (plant ws4-gpu-no-xl-default)" `
    -Extra $extra -Codes no_capacity -Messages (Get-LpNotApprovedMessage 'gpucase' 'windows/amd64') -Platform 'windows/amd64'

  # The sizes a GPU lease takes are no reason: the project has no windows/amd64 host and is not approved for one, so
  # the only reason is the host's, as for a plain lease.
  foreach ($c in @(foreach ($s in 'xl', '4xl', '2xl') { foreach ($g in 'l4', 'l40s') { @{ S = $s; Gpu = $g } } })) {
    $extra = @('--platform', 'windows/amd64', '--size', $c.S, '--gpu', $c.Gpu)
    Test-GpUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is refused for no platform or size: with no host and no approval it is no_capacity alone (no plant: no plant of this file changes a size a GPU lease takes)" `
      -Extra $extra -Codes no_capacity -Messages (Get-LpNotApprovedMessage 'gpucase' 'windows/amd64') -Platform 'windows/amd64' -Size $c.S -Gpu $c.Gpu
  }

  # With no GPU asked, the reasons are as before, and there is no gpu member.
  Test-GpUnsatisfiable "$fields`: create --platform windows/arm64 --size xxl with no --gpu has the plain platform and size messages, and no gpu member in the document or the record (plant xs8-size-message-old)" `
    -Extra @('--platform', 'windows/arm64', '--size', 'xxl') -Codes unsupported_platform, unsupported_size -Messages (Get-LpPlatformMessage 'windows/arm64'), (Get-LpSizeMessage 'xxl') -Platform 'windows/arm64' -Size 'xxl' -Gpu ''

  # ===== C5: pending and ready, kept by get, list, renew, touch and release: they need the throwaway CA =====
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create, $get, $list, $renew, $touch and $release of a pending or ready GPU lease" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    # Pending.
    $pend = Invoke-GpLease -Arguments @('create', '--project', 'gppend', '--platform', 'windows/amd64', '--gpu', 'l4', '--size', 'xl')
    $pendDoc = ConvertFrom-CcJson $pend.Stdout
    $pendId = if ((Test-CcSuccess $pend) -and $pendDoc['state'] -ceq 'pending') { [string]$pendDoc['id'] } else { '' }
    Test-Cc "$create`: A pending GPU lease holds gpu right after size, in its document and its record (no plant: no plant of this file leaves gpu out of what create prints)" {
      Get-GpLeaseProblem -Run $pend -State pending -Gpu 'l4'
    }
    Test-Cc "$get`: get of a pending GPU lease prints state pending with gpu right after size, the document create printed (no plant: get prints what is stored)" {
      if (-not $pendId) { return 'There was no pending GPU lease to get' }
      $r = Invoke-GpLease -Arguments @('get', $pendId)
      $v = Get-GpLeaseProblem -Run $r -State pending -Gpu 'l4'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertTo-CcCanonical (ConvertFrom-CcJson $r.Stdout)) -cne (ConvertTo-CcCanonical $pendDoc)) { return 'get printed another document than create did' }
      $true
    }
    Test-Cc "$list`: list prints a pending GPU lease in state pending with gpu right after size (no plant: list prints what is stored)" {
      if (-not $pendId) { return 'There was no pending GPU lease to list' }
      $r = Invoke-GpLease -Arguments @('list', '--project', 'gppend')
      if (-not (Test-CcSuccess $r -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $r)" }
      $listed = @((ConvertFrom-CcJson $r.Stdout)['leases'] | Where-Object { $_['id'] -ceq $pendId })
      if ($listed.Count -ne 1 -or $listed[0]['state'] -cne 'pending') { return 'list does not hold the lease once, in state pending' }
      $m = Get-GpMemberProblem -Text $r.Stdout -Id $pendId -Gpu 'l4' -What 'The listed document'
      if ($m) { return $m }
      $true
    }
    Test-Cc "$release`: release of a pending GPU lease keeps gpu right after size, in the released document and record (no plant: no plant of this file changes release)" {
      if (-not $pendId) { return 'There was no pending GPU lease to release' }
      Get-GpLeaseProblem -Run (Invoke-GpLease -Arguments @('release', $pendId)) -State released -Gpu 'l4'
    }

    # The holder leases hold the hosts (D153 F1), so that each create answers ready and starts no run.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'gpwin' -Platform 'windows/amd64')
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'gpwin40' -Platform 'windows/amd64')
    $w = @('--platform', 'windows/amd64', '--size', 'xl')
    # One lease for each command that keeps the member, so that a command that drops it fails its own case alone.
    $read = New-GpCreate ($w + @('--gpu', 'l4'))
    Test-Cc "$create`: create --platform windows/amd64 --gpu l4 prints a ready lease with gpu right after size (no plant: no plant of this file leaves gpu out of what create prints)" {
      Get-GpLeaseProblem -Run $read.Run -State ready -Gpu 'l4'
    }
    $big = New-GpCreate ($w + @('--GPU= L40S ')) -Project 'gpwin40'
    Test-Cc "$create`: create --platform windows/amd64 --GPU=' L40S ' is a ready lease whose document and record hold gpu l40s (no plant: no plant of this file changes how a value is normalized)" {
      Get-GpLeaseProblem -Run $big.Run -State ready -Gpu 'l40s'
    }
    $plain = New-GpCreate $w
    Test-Cc "$create`: A windows/amd64 create with no --gpu has no gpu member in its document or its record (no plant: no plant of this file changes a line without --gpu)" {
      Get-GpLeaseProblem -Run $plain.Run -State ready -Gpu ''
    }

    $g = Invoke-GpLease -Arguments @('get', $read.Id)
    Test-Cc "$get`: get of a GPU lease prints gpu right after size, the document create printed (no plant: get writes nothing and prints what is stored)" {
      if (-not $read.Ok) { return 'There was no ready GPU lease' }
      $v = Get-GpLeaseProblem -Run $g -State ready -Gpu 'l4'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertTo-CcCanonical (ConvertFrom-CcJson $g.Stdout)) -cne (ConvertTo-CcCanonical (ConvertFrom-CcJson $read.Run.Stdout))) { return 'get printed another document than create did' }
      $true
    }
    $l = Invoke-GpLease -Arguments @('list')
    Test-Cc "$list`: list prints gpu right after size for each GPU lease, and no gpu member for the plain one (no plant: list writes nothing and prints what is stored)" {
      if (-not ($read.Ok -and $big.Ok -and $plain.Ok)) { return 'A lease the case made is missing' }
      if (-not (Test-CcSuccess $l -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $l)" }
      foreach ($c in @(@{ Id = $read.Id; Gpu = 'l4' }, @{ Id = $big.Id; Gpu = 'l40s' }, @{ Id = $plain.Id; Gpu = '' })) {
        $m = Get-GpMemberProblem -Text $l.Stdout -Id $c.Id -Gpu $c.Gpu -What 'A listed document'
        if ($m) { return $m }
      }
      $true
    }
    $expired = $read.Ok -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $read.Id -Member 'expires_at' -Value '2020-01-01T00:00:00Z')
    Test-Cc "$get`: get of an expired GPU lease prints state expired with gpu right after size (no plant: get writes nothing and prints what is stored)" {
      if (-not $expired) { return 'There was no ready GPU lease to make expired' }
      $r = Invoke-GpLease -Arguments @('get', $read.Id)
      if (-not (Test-CcSuccess $r)) { return "get was not a valid success: $(Format-CcRun $r)" }
      if ((ConvertFrom-CcJson $r.Stdout)['state'] -cne 'expired') { return 'The lease is not expired' }
      $m = Get-GpMemberProblem -Text $r.Stdout -Id $read.Id -Gpu 'l4' -What 'The document'
      if ($m) { return $m }
      $true
    }

    $rn = New-GpCreate ($w + @('--gpu', 'l4'))
    Test-Cc "$renew`: renew --ttl 2h of a GPU lease keeps gpu right after size, in its document and its record (plant gp2-renew-drops)" {
      if (-not $rn.Ok) { return 'There was no ready GPU lease to renew' }
      $r = Invoke-GpLease -Arguments @('renew', $rn.Id, '--ttl', '2h')
      $v = Get-GpLeaseProblem -Run $r -State ready -Gpu 'l4'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertFrom-CcJson $r.Stdout)['ttl_seconds'] -ne 7200) { return 'renew did not set ttl_seconds 7200' }
      $true
    }
    $tc = New-GpCreate ($w + @('--gpu', 'l40s')) -Project 'gpwin40'
    Test-Cc "$touch`: touch of a GPU lease keeps gpu right after size, in its document and its record (no plant: no plant of this file changes touch)" {
      if (-not $tc.Ok) { return 'There was no ready GPU lease to touch' }
      Get-GpLeaseProblem -Run (Invoke-GpLease -Arguments @('touch', $tc.Id)) -State ready -Gpu 'l40s'
    }
    $rl = New-GpCreate ($w + @('--gpu', 'l4'))
    Test-Cc "$release`: release of a ready GPU lease keeps gpu right after size, in the released document and record (no plant: no plant of this file changes release)" {
      if (-not $rl.Ok) { return 'There was no ready GPU lease to release' }
      Get-GpLeaseProblem -Run (Invoke-GpLease -Arguments @('release', $rl.Id)) -State released -Gpu 'l4'
    }
    Test-Cc "$renew`: renew, touch and release of a plain lease add no gpu member to its document or its record (no plant: no plant of this file adds gpu to a record)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease' }
      foreach ($c in @(@{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $v = Get-GpLeaseProblem -Run (Invoke-GpLease -Arguments @($c.Sub, $plain.Id)) -State $c.State -Gpu ''
        if ($v -isnot [bool]) { return "$($c.Sub): $v" }
      }
      $true
    }
  }
} catch {
  Write-ConformanceResult -Name 'test-gpu.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

# ===== D206 G5 and N3: a create on a windows/amd64 host that another live ready lease holds =====

$held = 'driver.md#on-a-ready-host'
$wait = '(plants gp1-driver-no-gpu, gp4-no-full-run-wait)'
$without = '(plants gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)'

# N3: no full_run_at. The helper's lease is xl when a case names no size (D206 G4b).
Test-GpHeld "$held`: With no full_run_at, a held g6.4xlarge answers an l4 lease at xl pending and starts one run $wait" -HostType g6.4xlarge -NoFullRun -Gpu l4 -Want pending
Test-GpHeld "$held`: With no full_run_at, a held g6e.4xlarge answers an l40s lease at xl pending and starts one run $wait" -HostType g6e.4xlarge -NoFullRun -Gpu l40s -Want pending
Test-GpHeld "$held`: With no full_run_at, a held g6.8xlarge, larger than the lease asks, answers an l4 lease at xl pending and starts one run $wait" -HostType g6.8xlarge -NoFullRun -Gpu l4 -Want pending
Test-GpHeld "$held`: With no full_run_at, a held g6.4xlarge answers a plain lease at xl ready and starts no run (no plant: no plant of this file makes a plain lease wait)" -HostType g6.4xlarge -NoFullRun -Want ready

# With full_run_at: both are ready, and so is a lease the larger host of its model meets.
Test-GpHeld "$held`: With full_run_at, a held g6.4xlarge answers an l4 lease at xl ready and starts no run (no plant: no plant of this file changes a GPU lease that its host meets after a full run)" -HostType g6.4xlarge -Gpu l4 -Want ready
Test-GpHeld "$held`: With full_run_at, a held g6.4xlarge answers a plain lease at xl ready and starts no run (no plant: no plant of this file changes a plain lease a GPU host meets)" -HostType g6.4xlarge -Want ready
Test-GpHeld "$held`: A held g6.8xlarge, larger than the lease asks, answers an l4 lease at xl ready and starts no run (no plant: no plant of this file changes a GPU lease that its host meets after a full run)" -HostType g6.8xlarge -Gpu l4 -Want ready
Test-GpHeld "$held`: A held g6e.8xlarge, larger than the lease asks, answers an l40s lease at xl ready and starts no run (no plant: no plant of this file changes a GPU lease that its host meets after a full run)" -HostType g6e.8xlarge -Gpu l40s -Want ready

# The other model, and a plain host: D206 G5's reason, at once, with or without full_run_at.
Test-GpHeld "$held`: A held g6e.4xlarge refuses an l4 lease at xl with the reason that names the GPU, and starts no run $without" -HostType g6e.4xlarge -Gpu l4 -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' 'xl' 'l4')
Test-GpHeld "$held`: With no full_run_at, a held g6.8xlarge refuses an l40s lease at xl at once with the reason that names the GPU, and starts no run $without" -HostType g6.8xlarge -NoFullRun -Gpu l40s -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' 'xl' 'l40s')
Test-GpHeld "$held`: A held m8a.8xlarge, a larger host with no GPU, refuses an l4 lease at xl with the reason that names the GPU, and starts no run $without" -HostType m8a.8xlarge -Gpu l4 -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' 'xl' 'l4')
Test-GpHeld "$held`: With no full_run_at, a held m8a.4xlarge refuses an l40s lease at xl at once with the reason that names the GPU, and starts no run $without" -HostType m8a.4xlarge -NoFullRun -Gpu l40s -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' 'xl' 'l40s')

# The model's own type too small, and a plain lease larger than the GPU host: D66's reason, as it was.
$tooSmall = '(no plant: every plant of this file leaves a host too small refused, with this reason)'
Test-GpHeld "$held`: A held g6.4xlarge refuses an l4 lease at 2xl with the reason of a host too small, and starts no run $tooSmall" -HostType g6.4xlarge -Size 2xl -Gpu l4 -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' '2xl' -Platform 'windows/amd64')
Test-GpHeld "$held`: With no full_run_at, a held g6e.4xlarge refuses an l40s lease at 2xl at once with the reason of a host too small, and starts no run $tooSmall" -HostType g6e.4xlarge -NoFullRun -Size 2xl -Gpu l40s -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' '2xl' -Platform 'windows/amd64')
Test-GpHeld "$held`: A held g6.4xlarge refuses a plain lease at 2xl with the reason of a host too small, byte for byte, and starts no run (no plant: no plant of this file changes a plain lease a GPU host is too small for)" -HostType g6.4xlarge -Size 2xl -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' '2xl' -Platform 'windows/amd64')

# D206 G4d (#0575): the 4xl types, g6.16xlarge and g6e.16xlarge. Each meets its model's lease up to 4xl and a lease
# with no GPU; a lease at 4xl is met by no smaller host of its model.
$gpu4 = '(plant xs7-gpu-4xl-type-is-8xl)'
Test-GpHeld "$held`: With full_run_at, a held g6.16xlarge answers an l4 lease at 4xl ready and starts no run $gpu4" -HostType g6.16xlarge -Size 4xl -Gpu l4 -Want ready
Test-GpHeld "$held`: With full_run_at, a held g6e.16xlarge answers an l40s lease at 4xl ready and starts no run $gpu4" -HostType g6e.16xlarge -Size 4xl -Gpu l40s -Want ready
Test-GpHeld "$held`: A held g6.16xlarge answers a plain lease at 4xl ready and starts no run (plants xs5-win-column-no-4xl, xs7-gpu-4xl-type-is-8xl)" -HostType g6.16xlarge -Size 4xl -Want ready
Test-GpHeld "$held`: A held g6.16xlarge answers a plain lease at 2xl ready and starts no run $gpu4" -HostType g6.16xlarge -Size 2xl -Want ready
Test-GpHeld "$held`: A held g6.16xlarge answers an l4 lease at xl ready and starts no run $gpu4" -HostType g6.16xlarge -Gpu l4 -Want ready
Test-GpHeld "$held`: With no full_run_at, a held g6.16xlarge answers an l4 lease at 4xl pending and starts one run $wait" -HostType g6.16xlarge -NoFullRun -Size 4xl -Gpu l4 -Want pending
Test-GpHeld "$held`: A held g6.16xlarge refuses an l40s lease at 4xl with the reason that names the GPU, and starts no run (plants gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1, xs7-gpu-4xl-type-is-8xl)" -HostType g6.16xlarge -Size 4xl -Gpu l40s -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' '4xl' 'l40s')
Test-GpHeld "$held`: A held m8a.16xlarge, as large and with no GPU, refuses an l4 lease at 4xl with the reason that names the GPU, and starts no run (plants gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)" -HostType m8a.16xlarge -Size 4xl -Gpu l4 -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' '4xl' 'l4')
# D206 G4f (#0594): a plain lease asks for the size's own minimum, 64 GiB at 2xl and 128 at 4xl, which each model's host has.
Test-GpHeld "$held`: A held g6.8xlarge answers a plain lease at 2xl ready and starts no run (plant cs4-class-null)" -HostType g6.8xlarge -Size 2xl -Want ready
Test-GpHeld "$held`: A held g6e.16xlarge answers a plain lease at 4xl ready and starts no run (plants cs4-class-null, xs5-win-column-no-4xl, xs7-gpu-4xl-type-is-8xl)" -HostType g6e.16xlarge -Size 4xl -Want ready
Test-GpHeld "$held`: A held c8a.16xlarge, as large and with no GPU, refuses an l40s lease at 4xl with the reason that names the GPU, and starts no run (plants cs4-class-null, gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)" -HostType c8a.16xlarge -Size 4xl -Gpu l40s -Want unsatisfiable -Message (Get-GpWithoutMessage 'gpheld' '4xl' 'l40s')
Test-GpHeld "$held`: A held g6.8xlarge refuses an l4 lease at 4xl with the reason of a host too small, and starts no run (plant xs7-gpu-4xl-type-is-8xl)" -HostType g6.8xlarge -Size 4xl -Gpu l4 -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' '4xl' -Platform 'windows/amd64')
Test-GpHeld "$held`: A held g6e.8xlarge refuses a plain lease at 4xl with the reason of a host too small, and starts no run (plant xs5-win-column-no-4xl)" -HostType g6e.8xlarge -Size 4xl -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' '4xl' -Platform 'windows/amd64')

# D249 W1: an m8a.2xlarge, 8 vCPUs and 32 GiB, is the smallest Windows host, of size l, and meets no xl; a GPU host meets
# a plain lease up to its own size, l too. Where the smallest has 64 GiB, the map holds no m8a.2xlarge.
if ($script:ConformanceWindowsLeastGib -le 32) {
  Test-GpHeld "$held`: A held m8a.2xlarge answers a plain lease at l ready and starts no run (plant ws1-win-column-no-l)" -HostType m8a.2xlarge -Size l -Want ready
  Test-GpHeld "$held`: A held m8a.2xlarge refuses a plain lease at xl with the reason of a host too small, byte for byte, and starts no run (no plant: no plant of this file has a smaller host meet a larger lease)" -HostType m8a.2xlarge -Size xl -Want unsatisfiable -Message (Get-LpSmallerMessage 'gpheld' 'xl' -Platform 'windows/amd64')
}
Test-GpHeld "$held`: A held g6.4xlarge answers a plain lease at l ready and starts no run (plants ws1-win-column-no-l, rd7-gpu-host-meets-no-l)" -HostType g6.4xlarge -Size l -Want ready

# D206 G4b: a host of a type that the map does not hold meets no lease; while a live ready lease holds it, a new lease
# waits and is never no_capacity, and a run is started (it resizes nothing while the lease holds).
foreach ($c in @(
    @{ Type = 'm8a.large'; Gpu = ''; Plant = '(plant ws9-held-unmapped-refused)' }
    @{ Type = 'm8a.xlarge'; Gpu = ''; Plant = '(plant ws9-held-unmapped-refused)' }
    @{ Type = 'g6.xlarge'; Gpu = 'l4'; Plant = '(plant ws9-held-unmapped-refused)' }
    @{ Type = 'g6.2xlarge'; Gpu = ''; Plant = '(plants ws2-gpu-table-keeps-l, ws9-held-unmapped-refused)' }
    @{ Type = 'g6e.xlarge'; Gpu = 'l40s'; Plant = '(plant ws9-held-unmapped-refused)' }
    @{ Type = 'g6e.2xlarge'; Gpu = ''; Plant = '(plant ws9-held-unmapped-refused)' }
    @{ Type = 'm8a.xlarge'; Gpu = 'l4'; Plant = '(plant ws9-held-unmapped-refused)' })) {
  $asks = if ($c.Gpu) { "an $($c.Gpu) lease at xl" } else { 'a plain lease at xl' }
  Test-GpHeld "$held`: A held $($c.Type), smaller than xl, answers $asks pending, never no_capacity, and starts one run $($c.Plant)" -HostType $c.Type -Gpu $c.Gpu -Want pending
}

Exit-ConformanceRun
