#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.15-T02-S12, #0574; D206 G4c; from E1.15-T02-S18, #0594, D206 G4f): a lease that asks
# for a class, `agentspace lease create --class <c|m|r>`. It drives the program AGENTSPACE_CMD names, only through the harness, as a
# separate process, in a throwaway home with a throwaway CA. It reads the files docs/state.md names in that home alone,
# and loads no prototype code. Every expectation is taken from the story's pins, never from a program's output; the
# help (C12) is test-help.ps1's, the schemas (C16) are conformance/schemas/test-schemas.ps1's, and the type a run or a
# `deploy` gives a host and the zone that takes it (C4 to C7) are the operator lane's.
#
#   C3   A host meets a lease with no GPU only when it has at least the vCPUs and the memory of the type the lease
#        asks for. From D206 G4f (#0594) no class asks for the size's own minimum, so a held c8a.8xlarge (32 vCPUs, 64
#        GiB) meets plain xl and 2xl and class c, and not class m at 2xl, and a held c8a.16xlarge (64 vCPUs, 128 GiB)
#        plain 4xl and class c, and not class m at 4xl. Class r asks for 128, 256 or 512 GiB, so an M host never meets
#        it at the host's own size.
#   C8   --class is c, m or r, trimmed and lowercased; another value is invalid_value, field `class`.
#   C9   --class with --gpu, --plan, --board or --epic (field `class`), and --resident with --class (field
#        `resident`), are usage errors in either order.
#   C10  With no --size, class c asks for 2xl on every platform; classes m and r, and none, for the smallest size: l on
#        windows/amd64 and xs on a Linux platform (D249 W3). Each such line gives --yes.
#   C11  `class` is in the record and the document only when it was asked, m included, right after `size`.
#   C13  A class on any platform but windows/amd64 is unsupported_platform; the size is then judged as C14 judges it
#        for c and r, and by the platform's own rule for m.
#   C14  Class c at a size other than 2xl and 4xl, and class r at one other than l, xl, 2xl and 4xl, is unsupported_size
#        with the class's message; class m at a size with no type has windows/amd64's own message, unchanged.
#   C15  A held host with the vCPUs of a class lease's size and too little memory is no_capacity with a message that
#        names the class; one with fewer vCPUs keeps the message of a host at a smaller size.
#
# Each result's name ends in `(plants cs<n>-<name>, ...)`, plants it MUST fail under, or in `(no plant: <why>)`.
# The `cs` plants are in conformance/lease-cli/plants/README.md, "The v1.15 class plants", the `xs` plants under
# "The v1.15 4xl plants", and the `wr` plants under "The v1.15 Windows minimum and class r plants"; the `gp`, `ws` and `wd`
# plants that fail a result here are in the same file.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is
# given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host. Every
# write calls Assert-ConformancePath at the call. The program is run with a folder of the home as its working folder, so
# `--plan ok.json` names no file of the machine's, and every LOCALSWIM_* variable is removed from every run; each line
# that gives `--board` is refused as a usage error before any request is made.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-class.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the pending,
# ready and held-host cases).

param([string]$Part = '*')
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
$held = 'driver.md#on-a-ready-host'
$state = 'state.md#the-lease-state-file'

$script:ClLocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })
$script:ClLab = $null
$script:ClStandIn = $null

# --- The messages, byte for byte (the story's pins C8, C9, C13, C14 and C15) ---------------------------------------

$help = "Run 'agentspace lease create --help'."
$pairGpu = "Options --class and --gpu cannot be given together; a GPU lease has no class. $help"
$pairPlan = "Options --class and --plan cannot be given together; a plan asks for no class. $help"
$pairBoard = "Options --class and --board cannot be given together; the epic's plan asks for no class. $help"
$pairEpic = "Options --class and --epic cannot be given together; the epic's plan asks for no class. $help"
$pairResident = "Options --resident and --class cannot be given together; a resident lease has no class. $help"
$pairPlanSize = "Options --plan and --size cannot be given together; the plan picks the size. $help"
$pairResidentSize = "Option --resident takes size xs or m, not 'l'. $help"
$needsValue = "Option --class needs a value. $help"
$emptyValue = "Option --class has an empty value. $help"
$givenTwice = 'Option --class is given twice. Give it once.'

function Get-ClNotClassMessage { param([Parameter(Mandatory)][string]$Given) "Class '$Given' is not a class that agentspace offers. Use c, m or r." }
function Get-ClPlatformMessage { param([Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$Class) "Platform '$Platform' has no class '$Class'; a class is for windows/amd64 alone. Ask for one with --platform windows/amd64, or leave --class out." }
function Get-ClSizeMessage { param([Parameter(Mandatory)][string]$Size) "Size '$Size' has no class 'c' on windows/amd64, where every host has at least $script:ConformanceWindowsLeastGib GiB of memory; class c takes sizes 2xl and 4xl. Ask for one with --size 2xl, or for --class m." }
function Get-ClSizeMessageR { param([Parameter(Mandatory)][string]$Size) "Size '$Size' has no class 'r' on windows/amd64, where every host has at least $script:ConformanceWindowsLeastGib GiB of memory; class r takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size." }
# C15's, for a held host with the vCPUs asked and less memory than the class asks (D206 G4f).
function Get-ClMemoryMessage { param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][string]$Class) "No capacity can be found for project '$Project' at size '$Size' with class '$Class': host 'gpu-desktop' is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class." }
# D206 G5's, for a GPU lease and a held host with no GPU.
function Get-ClWithoutGpuMessage { param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][string]$Gpu) "No capacity can be found for project '$Project' at size '$Size' with GPU '$Gpu': host 'gpu-desktop' is serving other leases without that GPU. Release them first." }

# --- Running and comparing --------------------------------------------------------------------------------------

# Runs `agentspace lease <Arguments>`, with the check's stand-in for a provisioning run and no LOCALSWIM_* variable.
function Invoke-ClLease {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments)
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:ClStandIn.Path }
  foreach ($n in $script:ClLocalswimNames) { $e[$n] = $null }
  Invoke-AgentspaceCli -ConformanceHome $script:ClLab -Arguments (@('lease') + $Arguments) -Environment $e
}

# A run that MUST fail with $Code and $Field ('' for none), and, when $Message is given, MUST print exactly the one error
# document: code, message and field, and no other member. -Whole runs a line that does not start with `lease`.
function Test-ClError {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [string]$Code = 'usage', [string]$Field = '', [string]$Message = '', [switch]$Whole)
  if ($Whole) {
    $e = @{}
    foreach ($n in $script:ClLocalswimNames) { $e[$n] = $null }
    $r = Invoke-AgentspaceCli -ConformanceHome $script:ClLab -Arguments $Arguments -Environment $e
  } else { $r = Invoke-ClLease -Arguments $Arguments }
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
function Get-ClNames {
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

# The problem with the `class` member of the lease with $Id in $Text, or $null. With $Class, the member MUST be that
# string and stand right after `size`; with $Class '', there MUST be no such member, not even a null one.
function Get-ClMemberProblem {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Class, [Parameter(Mandatory)][string]$What)
  $names = Get-ClNames -Text $Text -Id $Id
  if ($null -eq $names) { return "$What does not hold the lease" }
  $at = [Array]::IndexOf([string[]]$names, 'class')
  if (-not $Class) {
    if ($at -ge 0) { return "$What carries a class member, which only a lease made with --class has" }
    return $null
  }
  if ($at -lt 0) { return "$What has no class member" }
  if ($at -ne [Array]::IndexOf([string[]]$names, 'size') + 1) { return "$What's class member does not stand right after size" }
  $doc = ConvertFrom-CcJson $Text
  $lease = if ($doc.ContainsKey('leases')) { @($doc['leases'] | Where-Object { $_['id'] -ceq $Id })[0] } else { $doc }
  if ($lease['class'] -isnot [string] -or $lease['class'] -cne $Class) { return "$What's class is not '$Class'" }
  return $null
}

# The problem with the stored record's `class` member, as Get-ClMemberProblem says it, or that the state file is not
# valid.
function Get-ClRecordProblem {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Class)
  $path = Get-CcStatePath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 'There is no lease state file' }
  $m = Get-ClMemberProblem -Text ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))) -Id $Id -Class $Class -What 'The record'
  if ($m) { return $m }
  if (-not (Test-CcStateFile $Lab)) { return 'The lease state file does not validate against its schema' }
  return $null
}

# The problem with a successful run that printed a lease in $State at $Size with `class` as $Class ('' for none) in its
# document and its stored record, or $true. It is a check body's last word.
function Get-ClLeaseProblem {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$Class, [Parameter(Mandatory)][string]$Size)
  if (-not (Test-CcSuccess $Run)) { return "The run was not a valid success: $(Format-CcRun $Run)" }
  $d = ConvertFrom-CcJson $Run.Stdout
  if ($d['state'] -cne $State) { return "The state is '$($d['state'])', not $State" }
  if ($d['size'] -cne $Size) { return "The size is '$($d['size'])', not $Size" }
  $m = Get-ClMemberProblem -Text $Run.Stdout -Id ([string]$d['id']) -Class $Class -What 'The document'
  if ($m) { return $m }
  $m = Get-ClRecordProblem -Lab $script:ClLab -Id ([string]$d['id']) -Class $Class
  if ($m) { return $m }
  return $true
}

# A ready lease made by create: the run, its ID and Ok.
function New-ClCreate {
  param([Parameter(Mandatory)][string]$Project, [string[]]$Extra = @())
  $r = Invoke-ClLease -Arguments (@('create', '--project', $Project, '--platform', 'windows/amd64') + $Extra)
  $doc = ConvertFrom-CcJson $r.Stdout
  $ok = [bool]((Test-CcSuccess $r) -and $doc -and $doc['state'] -ceq 'ready')
  [pscustomobject]@{ Run = $r; Ok = $ok; Id = $(if ($ok) { [string]$doc['id'] } else { '' }) }
}

# A create that MUST answer unsatisfiable with exactly the reasons given (codes and messages, in order), the platform,
# size and class given, and the class in its stored record. A class of '' is a line without --class.
function Test-ClUnsatisfiable {
  param(
    [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string[]]$Extra, [Parameter(Mandatory)][string[]]$Codes,
    [Parameter(Mandatory)][string[]]$Messages, [string]$Platform = 'linux/arm64', [string]$Size = '2xl', [AllowEmptyString()][string]$Class = 'c'
  )
  $r = Invoke-ClLease -Arguments (@('create', '--project', 'clcase') + $Extra)
  $p = Get-LpUnsatProblems -Run $r -Project 'clcase' -Codes $Codes -Messages $Messages -Platform $Platform -Size $Size
  if ($r.Json -is [hashtable]) {
    if (@($r.Json['reasons']).Count -ne $Codes.Count) { $p.Add("There are not exactly $($Codes.Count) reasons") }
    $m = Get-ClMemberProblem -Text $r.Stdout -Id ([string]$r.Json['id']) -Class $Class -What 'The document'
    if ($m) { $p.Add($m) }
    $m = Get-ClRecordProblem -Lab $script:ClLab -Id ([string]$r.Json['id']) -Class $Class
    if ($m) { $p.Add($m) }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# One `create --platform windows/amd64` in a home of its own, on a ready host of $HostType that a live ready lease of
# the project holds (the harness's holder lease, a plain one), or, with -Unheld, that no lease holds. -Class, -Gpu and
# -Size '' are a line without that option; $WantSize is the size the lease MUST have. $Want is the state the document
# and the stored record MUST have: ready and unsatisfiable start no run, and write no hosts.json; pending starts the
# stand-in once. An unsatisfiable one has one reason, no_capacity, with $Message.
function Test-ClHeld {
  param(
    [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$HostType, [AllowEmptyString()][string]$Class = '',
    [AllowEmptyString()][string]$Gpu = '', [AllowEmptyString()][string]$Size = '', [Parameter(Mandatory)][string]$WantSize,
    [Parameter(Mandatory)][ValidateSet('ready', 'pending', 'unsatisfiable')][string]$Want, [string]$Message = '', [switch]$Unheld
  )
  $sub = @{ HostType = $HostType; Class = $Class; Gpu = $Gpu; Size = $Size; WantSize = $WantSize; Want = $Want; Message = $Message; Unheld = [bool]$Unheld }
  Use-PvLab -Name $Name -Body {
    param($lab)
    # A GPU host is one a full run has set up (state.md), so that no case here waits for one.
    $record = New-LpHostRecord -Project 'clheld' -Platform 'windows/amd64' -InstanceType $sub.HostType
    if ($sub.HostType -clike 'g6*') { $record = $record.Substring(0, $record.Length - 1) + ',"full_run_at":"' + (Get-PvAgo 3600) + '"}' }
    Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name 'clheld'
    [void](Set-LpHosts -Lab $lab -Records @($record))
    if (-not $sub.Unheld) { [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'clheld' -Platform 'windows/amd64') }
    $standIn = New-PvStandIn -Lab $lab -Name 'run'
    $hostsBefore = Get-PvHostsHash $lab
    $line = @('create', '--project', 'clheld', '--platform', 'windows/amd64')
    if ($sub.Class) { $line += @('--class', $sub.Class) }
    if ($sub.Gpu) { $line += @('--gpu', $sub.Gpu) }
    if ($sub.Size) { $line += @('--size', $sub.Size) } else { $line += '--yes' }  # D249 W6
    $run = Invoke-PvLease -Lab $lab -Arguments $line -StandIn $standIn
    if ($sub.Want -ceq 'unsatisfiable') {
      $p = Get-LpUnsatProblems -Run $run -Project 'clheld' -Codes @('no_capacity') -Messages @($sub.Message) -Platform 'windows/amd64' -Size $sub.WantSize
      if ($run.Json -is [hashtable] -and @($run.Json['reasons']).Count -ne 1) { $p.Add('There is not exactly one reason') }
    } elseif ($sub.Want -ceq 'pending') {
      $p = Get-PvPendingDocProblems -Run $run -Project 'clheld'
    } else {
      $p = [System.Collections.Generic.List[string]]::new()
      foreach ($x in (Get-ConformanceSuccessProblems -Run $run)) { $p.Add($x) }
    }
    $doc = $run.Json
    if ($doc -isnot [hashtable] -or -not $doc.ContainsKey('id')) { $p.Add('The run printed no lease document') }
    else {
      if ($doc['state'] -cne $sub.Want) { $p.Add("The state is '$(ConvertTo-ConformanceMasked $doc['state'])', not $($sub.Want)") }
      if ($doc['size'] -cne $sub.WantSize) { $p.Add("The size is '$(ConvertTo-ConformanceMasked $doc['size'])', not $($sub.WantSize)") }
      $m = Get-ClMemberProblem -Text $run.Stdout -Id ([string]$doc['id']) -Class $sub.Class -What 'The document'
      if ($m) { $p.Add($m) }
      $rec = Get-CcRecord $lab ([string]$doc['id'])
      if ($null -eq $rec) { $p.Add('The lease is not in the lease state file') }
      elseif ($rec['state'] -cne $sub.Want) { $p.Add("The stored state is '$($rec['state'])', not $($sub.Want)") }
      else {
        $m = Get-ClRecordProblem -Lab $lab -Id ([string]$doc['id']) -Class $sub.Class
        if ($m) { $p.Add($m) }
      }
    }
    if ($sub.Want -ceq 'pending') {
      foreach ($x in (Get-LpStartedOnceProblems -StandIn $standIn -Project 'clheld' -Platform 'windows/amd64')) { $p.Add($x) }
    } else {
      foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
      if ((Get-PvHostsHash $lab) -ne $hostsBefore) { $p.Add('hosts.json was written') }
    }
    return , $p
  }
}

# The requests share a home and a count of errors. Each held-host case has its own home.
if ('requests' -like $Part) {
$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A touch or a renew of a ready lease MAY make an ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  $script:ClLab = $lab
  $script:ClStandIn = New-PvStandIn -Lab $lab -Name 'class'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)

  # clcase has no host and is listed for linux/amd64 alone: agentspace knows it, so each line reaches its reasons, and
  # it is approved for no windows/amd64 host. clc has a ready windows/amd64 host at c8a.8xlarge, clm one at
  # m8a.4xlarge, clr one at r8a.4xlarge, and clpend one whose size is not recorded, which answers pending.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -AllSizes -Name 'clcase','clpend'
  [void](Set-LpHosts -Lab $lab -Records @(
      (New-LpHostRecord -Project 'clc' -Platform 'windows/amd64' -InstanceType 'c8a.8xlarge'),
      (New-LpHostRecord -Project 'clm' -Platform 'windows/amd64' -InstanceType 'm8a.4xlarge'),
      (New-LpHostRecord -Project 'clr' -Platform 'windows/amd64' -InstanceType 'r8a.4xlarge'),
      (New-LpHostRecord -Project 'clpend' -Platform 'windows/amd64')))

  $W = @('create', '--project', 'clcase')
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $board = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  $none = '(no plant: no cs or wr plant changes what this line is refused for)'
  $gpuPair = '(plant cs6-gpu-pair-taken)'

  # ===== Errors, which make no record. They come first, so that the state file shows none of them made one. =====

  # C8: the ordinary usage errors, in --gpu's form.
  Test-ClError "$usage`: create --class, the flag last, has no value: a usage error on field class, exit 2, byte for byte $none" ($W + @('--class')) -Field class -Message $needsValue
  Test-ClError "$usage`: create --class --wait has no value, the next argument starting with --: a usage error on field class, exit 2 $none" ($W + @('--class', '--wait')) -Field class -Message $needsValue
  Test-ClError "$usage`: create --class= has an empty value: a usage error on field class, exit 2, byte for byte $none" ($W + @('--class=')) -Field class -Message $emptyValue
  Test-ClError "$usage`: create --class '' has an empty value: a usage error on field class, exit 2 $none" ($W + @('--class', '')) -Field class -Message $emptyValue
  Test-ClError "$usage`: create --class c --class c is given twice: a usage error on field class, exit 2, byte for byte $none" ($W + @('--class', 'c', '--class', 'c')) -Field class -Message $givenTwice
  Test-ClError "$usage`: create --class c --CLASS=m is given twice in any case: a usage error on field class, exit 2 $none" ($W + @('--class', 'c', '--CLASS=m')) -Field class -Message $givenTwice
  Test-ClError "$usage`: create --class x --class c is given twice, the usage error before any value is read $none" ($W + @('--class', 'x', '--class', 'c')) -Field class -Message $givenTwice
  foreach ($c in @(
      @{ Line = @('get', $id, '--class', 'c'); Sub = 'get' }
      @{ Line = @('renew', $id, '--class', 'c'); Sub = 'renew' }
      @{ Line = @('release', $id, '--class', 'c'); Sub = 'release' }
      @{ Line = @('touch', $id, '--class', 'c'); Sub = 'touch' }
      @{ Line = @('list', '--class', 'c'); Sub = 'list' })) {
    Test-ClError "$usage`: agentspace lease $($c.Sub) --class c is an unknown option, a usage error with no field, exit 2, byte for byte $none" $c.Line `
      -Message "Unknown option '--class' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-ClError "$usage`: agentspace project create --class c is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--class', 'c') -Whole `
    -Message "Unknown option '--class' for agentspace project create. Run 'agentspace project create --help'."

  # C8: another value, quoted as given, and never out_of_range.
  foreach ($c in @(
      @{ V = 'x'; Q = 'x'; Why = 'a class that agentspace does not offer' }
      @{ V = ' X '; Q = ' X '; Why = 'quoted as given, neither trimmed nor lowercased' }
      @{ V = 'c8a'; Q = 'c8a'; Why = 'a family''s name' }
      @{ V = 'cm'; Q = 'cm'; Why = 'both letters' }
      @{ V = 'c,m'; Q = 'c,m'; Why = 'two classes at once' }
      @{ V = "c`tm"; Q = 'c\u0009m'; Why = 'a tab inside, written as an escape' }
      @{ V = '99999999999999999999'; Q = '99999999999999999999'; Why = 'a number, never out_of_range' })) {
    Test-ClError "$values`: $(Format-ConformanceLine (@('lease') + $W + @('--class', $c.V))) is invalid_value on field class, exit 2, byte for byte: $($c.Why) $none" ($W + @('--class', $c.V)) -Code invalid_value -Field class -Message (Get-ClNotClassMessage $c.Q)
  }

  # The order: `class` is read where `gpu` is, after project, platform, profile and size, and before ttl.
  Test-ClError "$values`: create --class x --project a_b reports the project, which is read first $none" @('create', '--class', 'x', '--project', 'a_b') -Code invalid_value -Field project
  Test-ClError "$values`: create --class x --platform linux reports the platform, which is read before class $none" ($W + @('--class', 'x', '--platform', 'linux')) -Code invalid_value -Field platform
  Test-ClError "$values`: create --class x --size toolarge9 reports the size, which is read before class, though it stands later on the line $none" ($W + @('--class', 'x', '--size', 'toolarge9')) -Code invalid_value -Field size
  Test-ClError "$values`: create --class x --ttl 8 reports the class, which is read before the TTL $none" ($W + @('--class', 'x', '--ttl', '8')) -Code invalid_value -Field class
  Test-ClError "$values`: create --ttl 8 --class x reports the class, the other order on the line $none" ($W + @('--ttl', '8', '--class', 'x')) -Code invalid_value -Field class
  Test-ClError "$values`: create --class c --ttl 8 reports the TTL, a good class passing $none" ($W + @('--class', 'c', '--ttl', '8')) -Code invalid_value -Field ttl
  Test-ClError "$usage`: create --class x --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--class', 'x', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $help"

  # C9: the pairs, in either order, each message byte for byte.
  foreach ($c in @(
      @{ Line = @('--class', 'c', '--gpu', 'l4'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--gpu', 'l4', '--class', 'c'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--class', 'm', '--gpu', 'l40s'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--gpu', 'l40s', '--class', 'm'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--class', 'c', '--plan', 'ok.json'); M = $pairPlan; F = 'class'; Plant = $none }
      @{ Line = @('--plan', 'ok.json', '--class', 'c'); M = $pairPlan; F = 'class'; Plant = $none }
      @{ Line = @('--class', 'm', '--board', $board); M = $pairBoard; F = 'class'; Plant = $none }
      @{ Line = @('--board', $board, '--class', 'm'); M = $pairBoard; F = 'class'; Plant = $none }
      @{ Line = @('--class', 'c', '--epic', '12'); M = $pairEpic; F = 'class'; Plant = $none }
      @{ Line = @('--epic', '12', '--class', 'c'); M = $pairEpic; F = 'class'; Plant = $none }
      @{ Line = @('--resident', '--class', 'c'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--class', 'c', '--resident'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--resident', '--class', 'm'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--class', 'm', '--resident'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--class', 'r', '--gpu', 'l4'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--gpu', 'l40s', '--class', 'r'); M = $pairGpu; F = 'class'; Plant = $gpuPair }
      @{ Line = @('--class', 'r', '--plan', 'ok.json'); M = $pairPlan; F = 'class'; Plant = $none }
      @{ Line = @('--board', $board, '--class', 'r'); M = $pairBoard; F = 'class'; Plant = $none }
      @{ Line = @('--class', 'r', '--epic', '12'); M = $pairEpic; F = 'class'; Plant = $none }
      @{ Line = @('--resident', '--class', 'r'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--class', 'r', '--resident'); M = $pairResident; F = 'resident'; Plant = $none })) {
    Test-ClError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is a usage error on field $($c.F), exit 2, byte for byte $($c.Plant)" ($W + $c.Line) -Field $c.F -Message $c.M
  }
  # --class with --board and --epic: the field is class whatever else is on the line, and the message names the pair
  # whose earlier flag stands first.
  foreach ($c in @(
      @{ Line = @('--epic', '12', '--class', 'c', '--board', $board); M = $pairEpic }
      @{ Line = @('--class', 'c', '--board', $board, '--epic', '12'); M = $pairBoard }
      @{ Line = @('--board', $board, '--epic', '12', '--class', 'c'); M = $pairBoard }
      @{ Line = @('--epic', '12', '--board', $board, '--class', 'c'); M = $pairEpic })) {
    Test-ClError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is a usage error on field class, whatever else is on the line, byte for byte $none" ($W + $c.Line) -Field class -Message $c.M
  }
  # A flag that ends two pairs reports the one whose earlier flag stands first.
  foreach ($c in @(
      @{ Line = @('--class', 'c', '--size', 'm', '--plan', 'ok.json'); M = $pairPlan; F = 'class'; Plant = $none }
      @{ Line = @('--size', 'm', '--class', 'c', '--plan', 'ok.json'); M = $pairPlanSize; F = 'plan'; Plant = $none }
      @{ Line = @('--class', 'c', '--size', 'l', '--resident'); M = $pairResident; F = 'resident'; Plant = $none }
      @{ Line = @('--size', 'l', '--class', 'c', '--resident'); M = $pairResidentSize; F = 'resident'; Plant = $none }
      @{ Line = @('--gpu', 'l4', '--class', 'c', '--plan', 'ok.json'); M = $pairGpu; F = 'class'; Plant = $gpuPair })) {
    Test-ClError "$usage`: $(Format-ConformanceLine (@('lease') + $W + $c.Line)) reports the pair whose earlier flag stands first, on field $($c.F), byte for byte $($c.Plant)" ($W + $c.Line) -Field $c.F -Message $c.M
  }
  # Where the pair is reported: at the later flag, before any value is read.
  Test-ClError "$usage`: create --class c --plan ok.json --bogus reports the pair at --plan, never the unknown option after it $none" ($W + @('--class', 'c', '--plan', 'ok.json', '--bogus')) -Field class -Message $pairPlan
  Test-ClError "$usage`: create --class x --plan missing.json --ttl 8 is the pair, before the class, the plan file or the TTL is read $none" ($W + @('--class', 'x', '--plan', 'missing.json', '--ttl', '8')) -Field class -Message $pairPlan
  Test-ClError "$usage`: create --class x --gpu a100 is the pair and never invalid_value, both values being read after usage $gpuPair" ($W + @('--class', 'x', '--gpu', 'a100')) -Field class -Message $pairGpu
  Test-ClError "$usage`: create --plan ok.json --class, the later flag with no value, is reported as that, on field class $none" ($W + @('--plan', 'ok.json', '--class')) -Field class -Message $needsValue

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$state`: None of the usage errors and bad values above made a lease record (no plant: under cs6 the schema of the state file refuses the one record that would be made)" {
    if ($recorded -cne 'absent') { return 'There is a lease state file after lines that were all refused' }
    $true
  }

  # ===== C8's spellings, C13 and C14: unsatisfiable lines, which need no CA and no host =====

  $platformC = '(plants cs2-default-size-ignores-class, cs3-class-not-stored, cs7-platform-rule-left-out)'
  $platformM = '(plants cs3-class-not-stored, cs7-platform-rule-left-out)'
  $platformMDefault = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, ws10-default-size-xl-always)'

  # On the default platform and size. Class c asks for 2xl there, so the platform's reason is the only one.
  foreach ($c in @(
      @{ Flag = @('--class', 'c'); Class = 'c'; Size = '2xl'; Plant = $platformC }
      @{ Flag = @('--CLASS=C'); Class = 'c'; Size = '2xl'; Plant = $platformC }
      @{ Flag = @('--class', ' C '); Class = 'c'; Size = '2xl'; Plant = $platformC }
      @{ Flag = @('--class', 'm'); Class = 'm'; Size = 'xs'; Plant = $platformMDefault }
      @{ Flag = @('--Class=M'); Class = 'm'; Size = 'xs'; Plant = $platformMDefault }
      @{ Flag = @('--class', "`tM`t"); Class = 'm'; Size = 'xs'; Plant = $platformMDefault })) {
    Test-ClUnsatisfiable "$values`: $(Format-ConformanceLine (@('lease') + $W + $c.Flag + '--yes')) is the class $($c.Class), trimmed and lowercased, in the document and the record right after size; on the default platform it is unsatisfiable with the platform's reason alone, at size $($c.Size) $($c.Plant)" `
      -Extra (@($c.Flag) + '--yes') -Codes unsupported_platform -Messages (Get-ClPlatformMessage 'linux/arm64' $c.Class) -Size $c.Size -Class $c.Class
  }

  # A platform other than windows/amd64, one agentspace does not support at all included.
  foreach ($c in @(
      @{ Extra = @('--platform', 'linux/amd64', '--class', 'c'); Platform = 'linux/amd64'; Class = 'c'; Size = '2xl'; Plant = $platformC }
      @{ Extra = @('--platform', 'windows/arm64', '--class', 'c'); Platform = 'windows/arm64'; Class = 'c'; Size = '2xl'; Plant = $platformC }
      @{ Extra = @('--platform', 'linux/arm64', '--size', '2xl', '--class', 'c'); Platform = 'linux/arm64'; Class = 'c'; Size = '2xl'; Plant = $platformM }
      @{ Extra = @('--platform', 'linux/amd64', '--class', 'm'); Platform = 'linux/amd64'; Class = 'm'; Size = 'xs'; Plant = $platformMDefault }
      @{ Extra = @('--class', 'm', '--platform', 'Linux/X86_64', '--size', 'xs'); Platform = 'linux/amd64'; Class = 'm'; Size = 'xs'; Plant = $platformM }
      @{ Extra = @('--platform', 'windows/arm64', '--class', 'm'); Platform = 'windows/arm64'; Class = 'm'; Size = 'xs'; Plant = $platformMDefault })) {
    $line = if ($c.Extra -ccontains '--size') { @($c.Extra) } else { @($c.Extra) + '--yes' }  # A row with no size says yes (D249 W6)
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $line)) is unsatisfiable with unsupported_platform alone, the class's message, at size $($c.Size) $($c.Plant)" `
      -Extra $line -Codes unsupported_platform -Messages (Get-ClPlatformMessage $c.Platform $c.Class) -Platform $c.Platform -Size $c.Size -Class $c.Class
  }

  # Class r on another platform. Its default size there is the platform's, xs, which the class does not take, so both
  # reasons are listed; at a size it takes, the platform's stands alone.
  foreach ($c in @(
      @{ Extra = @('--class', 'r'); Platform = 'linux/arm64'; Size = 'xs'; Both = $true; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, cs8-class-size-plain-text, wr1-class-r-no-2xl, wr5-class-r-not-a-class, wr6-class-r-linux-no-reason, wr7-class-r-default-2xl, ws1-win-column-no-l, ws10-default-size-xl-always, wd3-win-size-4-vcpus)' }
      @{ Extra = @('--CLASS=R', '--platform', 'linux/amd64'); Platform = 'linux/amd64'; Size = 'xs'; Both = $true; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, cs8-class-size-plain-text, wr1-class-r-no-2xl, wr5-class-r-not-a-class, wr6-class-r-linux-no-reason, wr7-class-r-default-2xl, ws1-win-column-no-l, ws10-default-size-xl-always, wd3-win-size-4-vcpus)' }
      @{ Extra = @('--platform', 'windows/arm64', '--size', 'xxl', '--class', 'r'); Platform = 'windows/arm64'; Size = 'xxl'; Both = $true; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, cs8-class-size-plain-text, wr1-class-r-no-2xl, wr5-class-r-not-a-class, ws1-win-column-no-l, wd3-win-size-4-vcpus)' }
      @{ Extra = @('--platform', 'linux/arm64', '--size', 'xl', '--class', ' R '); Platform = 'linux/arm64'; Size = 'xl'; Both = $false; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, wr5-class-r-not-a-class, wr6-class-r-linux-no-reason)' }
      @{ Extra = @('--platform', 'linux/amd64', '--size', '2xl', '--class', 'r'); Platform = 'linux/amd64'; Size = '2xl'; Both = $false; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, wr1-class-r-no-2xl, wr5-class-r-not-a-class, wr6-class-r-linux-no-reason)' }
      @{ Extra = @('--platform', 'windows/arm64', '--size', '4xl', '--class', 'r'); Platform = 'windows/arm64'; Size = '4xl'; Both = $false; Plants = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, wr5-class-r-not-a-class)' })) {
    $codes = @('unsupported_platform'); $messages = @(Get-ClPlatformMessage $c.Platform 'r'); $what = 'unsupported_platform alone'
    if ($c.Both) { $codes += 'unsupported_size'; $messages += (Get-ClSizeMessageR $c.Size); $what = 'unsupported_platform then unsupported_size' }
    $line = if ($c.Extra -ccontains '--size') { @($c.Extra) } else { @($c.Extra) + '--yes' }
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $line)) is unsatisfiable with $what, each the class's message, at size $($c.Size) $($c.Plants)" `
      -Extra $line -Codes $codes -Messages $messages -Platform $c.Platform -Size $c.Size -Class 'r'
  }

  # Both, platform first: for c the size is judged by the class's table, for m by the platform's own rule.
  $bothC = '(plants cs3-class-not-stored, cs7-platform-rule-left-out, cs8-class-size-plain-text, xs6-class-c-no-4xl, xs11-class-message-old)'
  foreach ($c in @(
      @{ P = 'linux/arm64'; S = 'xl' }
      @{ P = 'linux/amd64'; S = 's' }
      @{ P = 'windows/arm64'; S = 'xxl' })) {
    $extra = @('--platform', $c.P, '--size', $c.S, '--class', 'c')
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists unsupported_platform then unsupported_size, each the class's message $bothC" `
      -Extra $extra -Codes unsupported_platform, unsupported_size -Messages (Get-ClPlatformMessage $c.P 'c'), (Get-ClSizeMessage $c.S) -Platform $c.P -Size $c.S
  }
  foreach ($c in @(
      @{ P = 'linux/arm64'; S = 'xxl' }
      @{ P = 'windows/arm64'; S = 'xxl' })) {
    $extra = @('--platform', $c.P, '--size', $c.S, '--class', 'm')
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists the class's unsupported_platform then the plain unsupported_size, class m being judged by the platform's own rule (plants cs3-class-not-stored, cs7-platform-rule-left-out, xs8-size-message-old)" `
      -Extra $extra -Codes unsupported_platform, unsupported_size -Messages (Get-ClPlatformMessage $c.P 'm'), (Get-LpSizeMessage $c.S) -Platform $c.P -Size $c.S -Class 'm'
  }

  # The profile's rule and message are unchanged, and it stands between the two.
  $extra = @('--platform', 'windows/arm64', '--profile', 'agent-linux@1', '--size', 'xxl', '--class', 'c')
  Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) lists the platform, the profile and the size in that order, the profile's message as it was $bothC" `
    -Extra $extra -Codes unsupported_platform, unsupported_profile, unsupported_size `
    -Messages (Get-ClPlatformMessage 'windows/arm64' 'c'), (Get-LpProfileMessage 'agent-linux@1' 'windows/arm64'), (Get-ClSizeMessage 'xxl') -Platform 'windows/arm64' -Size 'xxl'
  $extra = @('--platform', 'windows/amd64', '--profile', 'agent-linux', '--class', 'c', '--yes')
  Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with unsupported_profile alone, at size 2xl (plants cs2-default-size-ignores-class, cs3-class-not-stored)" `
    -Extra $extra -Codes unsupported_profile -Messages (Get-LpProfileMessage 'agent-linux' 'windows/amd64') -Platform 'windows/amd64'

  # C14: class c takes 2xl and 4xl alone on windows/amd64.
  foreach ($s in 'xs', 's', 'm', 'l', 'xl', 'xxl') {
    $extra = @('--platform', 'windows/amd64', '--class', 'c', '--size', $s)
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with one reason, unsupported_size, the class's message byte for byte (plants cs3-class-not-stored, cs8-class-size-plain-text, xs6-class-c-no-4xl, xs11-class-message-old)" `
      -Extra $extra -Codes unsupported_size -Messages (Get-ClSizeMessage $s) -Platform 'windows/amd64' -Size $s
  }
  # Class r takes l, xl, 2xl and 4xl (D206 G4f, D249 W1), and has a message of its own at any other size.
  foreach ($s in 'xs', 's', 'm', 'xxl') {
    $extra = @('--platform', 'windows/amd64', '--class', 'r', '--size', $s)
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with one reason, unsupported_size, the class's message byte for byte (plants cs3-class-not-stored, cs8-class-size-plain-text, wr1-class-r-no-2xl, wr5-class-r-not-a-class, ws1-win-column-no-l, wd3-win-size-4-vcpus)" `
      -Extra $extra -Codes unsupported_size -Messages (Get-ClSizeMessageR $s) -Platform 'windows/amd64' -Size $s -Class 'r'
  }
  # Class m at a size windows/amd64 has no type for: windows/amd64's own message.
  foreach ($s in 'xs', 's', 'm', 'xxl') {
    $extra = @('--platform', 'windows/amd64', '--class', 'm', '--size', $s)
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is unsatisfiable with one reason, unsupported_size, windows/amd64's own message (plants cs3-class-not-stored, ws1-win-column-no-l, ws7-win-message-linux-form, wd3-win-size-4-vcpus, xs5-win-column-no-4xl, xs9-win-message-old)" `
      -Extra $extra -Codes unsupported_size -Messages (Get-LpWindowsSizeMessage $s) -Platform 'windows/amd64' -Size $s -Class 'm'
  }

  # The sizes each class takes are no reason: the project has no windows/amd64 host and is not approved for one, so the
  # only reason is the host's. The default is 2xl for c and l for m and r (D249 W3), and class m takes l where the smallest
  # Windows host has 32 GiB.
  foreach ($c in @(
      @{ Extra = @('--class', 'c'); Class = 'c'; Size = '2xl'; Plant = '(plants cs2-default-size-ignores-class, cs3-class-not-stored)' }
      @{ Extra = @('--class', 'c', '--size', '2xl'); Class = 'c'; Size = '2xl'; Plant = '(plant cs3-class-not-stored)' }
      @{ Extra = @('--class', 'm'); Class = 'm'; Size = 'l'; Plant = '(plants cs3-class-not-stored, ws3-win-default-size-m)' }
      @{ Extra = @('--class', 'm', '--size', 'l'); Class = 'm'; Size = 'l'; Plant = '(plant cs3-class-not-stored)' }
      @{ Extra = @('--class', 'r', '--size', 'l'); Class = 'r'; Size = 'l'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class)' }
      @{ Extra = @('--class', 'm', '--size', 'xl'); Class = 'm'; Size = 'xl'; Plant = '(plant cs3-class-not-stored)' }
      @{ Extra = @('--class', 'm', '--size', '2xl'); Class = 'm'; Size = '2xl'; Plant = '(plant cs3-class-not-stored)' }
      @{ Extra = @('--class', 'c', '--size', '4xl'); Class = 'c'; Size = '4xl'; Plant = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)' }
      @{ Extra = @('--class', 'm', '--size', '4xl'); Class = 'm'; Size = '4xl'; Plant = '(plant cs3-class-not-stored)' }
      @{ Extra = @('--class', 'r'); Class = 'r'; Size = 'l'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class, wr7-class-r-default-2xl, ws3-win-default-size-m)' }
      @{ Extra = @('--Class= R '); Class = 'r'; Size = 'l'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class, wr7-class-r-default-2xl, ws3-win-default-size-m)' }
      @{ Extra = @('--class', 'R', '--size', 'xl'); Class = 'r'; Size = 'xl'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class)' }
      @{ Extra = @('--class', 'r', '--size', '2xl'); Class = 'r'; Size = '2xl'; Plant = '(plants cs3-class-not-stored, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' }
      @{ Extra = @('--class', 'r', '--size', '4xl'); Class = 'r'; Size = '4xl'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class)' })) {
    $extra = @('--platform', 'windows/amd64') + $c.Extra
    if ($extra -cnotcontains '--size') { $extra += '--yes' }
    Test-ClUnsatisfiable "$fields`: $(Format-ConformanceLine (@('lease') + $W + $extra)) is refused for no platform or size: with no host and no approval it is no_capacity alone, at size $($c.Size) $($c.Plant)" `
      -Extra $extra -Codes no_capacity -Messages (Get-LpNotApprovedMessage 'clcase' 'windows/amd64') -Platform 'windows/amd64' -Size $c.Size -Class $c.Class
  }

  # With no class asked, the reasons are as before, and there is no class member.
  Test-ClUnsatisfiable "$fields`: create --platform windows/arm64 --size xxl with no --class has the plain platform and size messages, and no class member, not even null, in the document or the record (plants cs4-class-null, xs8-size-message-old)" `
    -Extra @('--platform', 'windows/arm64', '--size', 'xxl') -Codes unsupported_platform, unsupported_size -Messages (Get-LpPlatformMessage 'windows/arm64'), (Get-LpSizeMessage 'xxl') -Platform 'windows/arm64' -Size 'xxl' -Class ''

  # ===== C11: pending and ready, kept by get, list, renew, touch and release: they need the throwaway CA =====
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create, $get, $list, $renew, $touch and $release of a pending or ready lease of a class" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    $stored = '(plants cs2-default-size-ignores-class, cs3-class-not-stored)'
    # Pending.
    $pend = Invoke-ClLease -Arguments @('create', '--project', 'clpend', '--platform', 'windows/amd64', '--class', 'c', '--yes')
    $pendDoc = ConvertFrom-CcJson $pend.Stdout
    $pendId = if ((Test-CcSuccess $pend) -and $pendDoc['state'] -ceq 'pending') { [string]$pendDoc['id'] } else { '' }
    Test-Cc "$create`: A pending lease of class c is at size 2xl and holds class right after size, in its document and its record $stored" {
      Get-ClLeaseProblem -Run $pend -State pending -Class 'c' -Size '2xl'
    }
    Test-Cc "$get`: get of a pending lease of class c prints class right after size, the document create printed $stored" {
      if (-not $pendId) { return 'There was no pending lease to get' }
      $r = Invoke-ClLease -Arguments @('get', $pendId)
      $v = Get-ClLeaseProblem -Run $r -State pending -Class 'c' -Size '2xl'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertTo-CcCanonical (ConvertFrom-CcJson $r.Stdout)) -cne (ConvertTo-CcCanonical $pendDoc)) { return 'get printed another document than create did' }
      $true
    }
    Test-Cc "$list`: list prints a pending lease of class c with class right after size $stored" {
      if (-not $pendId) { return 'There was no pending lease to list' }
      $r = Invoke-ClLease -Arguments @('list', '--project', 'clpend')
      if (-not (Test-CcSuccess $r -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $r)" }
      $m = Get-ClMemberProblem -Text $r.Stdout -Id $pendId -Class 'c' -What 'The listed document'
      if ($m) { return $m }
      $true
    }
    Test-Cc "$release`: release of a pending lease of class c keeps class right after size, in the released document and record $stored" {
      if (-not $pendId) { return 'There was no pending lease to release' }
      Get-ClLeaseProblem -Run (Invoke-ClLease -Arguments @('release', $pendId)) -State released -Class 'c' -Size '2xl'
    }

    # The holder leases hold the hosts (D153 F1), so that each create answers ready and starts no run.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'clc' -Platform 'windows/amd64')
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'clm' -Platform 'windows/amd64')
    # One lease for each command that keeps the member, so that a command that drops it fails its own case alone.
    $read = New-ClCreate 'clc' @('--class', 'c', '--yes')
    Test-Cc "$create`: create --platform windows/amd64 --class c --yes, with no --size, prints a ready lease at 2xl with class right after size $stored" {
      Get-ClLeaseProblem -Run $read.Run -State ready -Class 'c' -Size '2xl'
    }
    $plain = New-ClCreate 'clm' @('--size', 'xl')
    Test-Cc "$create`: A windows/amd64 create with no --class is at size xl and has no class member, not even null, in its document or its record (plant cs4-class-null)" {
      Get-ClLeaseProblem -Run $plain.Run -State ready -Class '' -Size 'xl'
    }
    $emm = New-ClCreate 'clm' @('--class', 'm', '--yes')
    Test-Cc "$create`: create --platform windows/amd64 --class m --yes, with no --size, prints a ready lease at l, on a host of xl's type, that holds class m, asked and so stored (plants cs3-class-not-stored, ws3-win-default-size-m)" {
      Get-ClLeaseProblem -Run $emm.Run -State ready -Class 'm' -Size 'l'
    }

    # Class r, asked with no --size: l, on a host of class r at xl.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'clr' -Platform 'windows/amd64')
    $arr = New-ClCreate 'clr' @('--class', ' R', '--yes')
    Test-Cc "$create`: create --platform windows/amd64 --class ' R' --yes, with no --size, prints a ready lease at l that holds class r right after size, in its document and its record (plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class, wr7-class-r-default-2xl, ws3-win-default-size-m)" {
      Get-ClLeaseProblem -Run $arr.Run -State ready -Class 'r' -Size 'l'
    }
    Test-Cc "$get, $list, $renew, $touch and $release`: Each keeps class r right after size, in what it prints and in the record (plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class, wr7-class-r-default-2xl, ws3-win-default-size-m)" {
      if (-not $arr.Ok) { return 'There was no ready lease of class r' }
      $ls = Invoke-ClLease -Arguments @('list', '--project', 'clr')
      if (-not (Test-CcSuccess $ls -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $ls)" }
      $m = Get-ClMemberProblem -Text $ls.Stdout -Id $arr.Id -Class 'r' -What 'The listed document'
      if ($m) { return $m }
      foreach ($c in @(@{ Sub = 'get'; State = 'ready' }, @{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $v = Get-ClLeaseProblem -Run (Invoke-ClLease -Arguments @($c.Sub, $arr.Id)) -State $c.State -Class 'r' -Size 'l'
        if ($v -isnot [bool]) { return "$($c.Sub): $v" }
      }
      $true
    }

    $g = Invoke-ClLease -Arguments @('get', $read.Id)
    Test-Cc "$get`: get of a ready lease of class c prints class right after size, the document create printed $stored" {
      if (-not $read.Ok) { return 'There was no ready lease of class c' }
      $v = Get-ClLeaseProblem -Run $g -State ready -Class 'c' -Size '2xl'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertTo-CcCanonical (ConvertFrom-CcJson $g.Stdout)) -cne (ConvertTo-CcCanonical (ConvertFrom-CcJson $read.Run.Stdout))) { return 'get printed another document than create did' }
      $true
    }
    $l = Invoke-ClLease -Arguments @('list')
    Test-Cc "$list`: list prints class right after size for each lease of a class, and none for the plain one (plants cs2-default-size-ignores-class, cs3-class-not-stored, cs4-class-null)" {
      if (-not ($read.Ok -and $emm.Ok -and $plain.Ok)) { return 'A lease the case made is missing' }
      if (-not (Test-CcSuccess $l -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $l)" }
      foreach ($c in @(@{ Id = $read.Id; Class = 'c' }, @{ Id = $emm.Id; Class = 'm' }, @{ Id = $plain.Id; Class = '' })) {
        $m = Get-ClMemberProblem -Text $l.Stdout -Id $c.Id -Class $c.Class -What 'A listed document'
        if ($m) { return $m }
      }
      $true
    }
    $expired = $read.Ok -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $read.Id -Member 'expires_at' -Value '2020-01-01T00:00:00Z')
    Test-Cc "$get`: get of an expired lease of class c prints state expired with class right after size $stored" {
      if (-not $expired) { return 'There was no ready lease to make expired' }
      $r = Invoke-ClLease -Arguments @('get', $read.Id)
      if (-not (Test-CcSuccess $r)) { return "get was not a valid success: $(Format-CcRun $r)" }
      if ((ConvertFrom-CcJson $r.Stdout)['state'] -cne 'expired') { return 'The lease is not expired' }
      $m = Get-ClMemberProblem -Text $r.Stdout -Id $read.Id -Class 'c' -What 'The document'
      if ($m) { return $m }
      $true
    }

    $rn = New-ClCreate 'clc' @('--class', 'c', '--yes')
    Test-Cc "$renew`: renew --ttl 2h of a lease of class c keeps class right after size, in its document and its record $stored" {
      if (-not $rn.Ok) { return 'There was no ready lease to renew' }
      $r = Invoke-ClLease -Arguments @('renew', $rn.Id, '--ttl', '2h')
      $v = Get-ClLeaseProblem -Run $r -State ready -Class 'c' -Size '2xl'
      if ($v -isnot [bool]) { return $v }
      if ((ConvertFrom-CcJson $r.Stdout)['ttl_seconds'] -ne 7200) { return 'renew did not set ttl_seconds 7200' }
      $true
    }
    $tc = New-ClCreate 'clc' @('--class', 'c', '--yes')
    Test-Cc "$touch`: touch of a lease of class c keeps class right after size, in its document and its record $stored" {
      if (-not $tc.Ok) { return 'There was no ready lease to touch' }
      Get-ClLeaseProblem -Run (Invoke-ClLease -Arguments @('touch', $tc.Id)) -State ready -Class 'c' -Size '2xl'
    }
    $rl = New-ClCreate 'clc' @('--class', 'c', '--yes')
    Test-Cc "$release`: release of a ready lease of class c keeps class right after size, in the released document and record $stored" {
      if (-not $rl.Ok) { return 'There was no ready lease to release' }
      Get-ClLeaseProblem -Run (Invoke-ClLease -Arguments @('release', $rl.Id)) -State released -Class 'c' -Size '2xl'
    }
    Test-Cc "$renew`: renew, touch and release of a plain lease add no class member, not even null, to its document or its record (plant cs4-class-null)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease' }
      foreach ($c in @(@{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $v = Get-ClLeaseProblem -Run (Invoke-ClLease -Arguments @($c.Sub, $plain.Id)) -State $c.State -Class '' -Size 'xl'
        if ($v -isnot [bool]) { return "$($c.Sub): $v" }
      }
      $true
    }
  }
} catch {
  Write-ConformanceResult -Name 'test-class.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}
}

if ('held' -like $Part) {
# ===== C3 and C15: a create on a windows/amd64 host that another live ready lease holds =====

$smaller = Get-LpSmallerMessage 'clheld' '2xl' -Platform 'windows/amd64'

# D249 W1: the smallest Windows host, an m8a.2xlarge with 8 vCPUs and 32 GiB, and class r's of the same size, an
# r8a.2xlarge with 64. Where the smallest has 64 GiB, the map holds no m8a.2xlarge.
if ($script:ConformanceWindowsLeastGib -le 32) {
  Test-ClHeld "$held`: A held m8a.2xlarge answers a lease of class m at l ready, and starts no run (plant cs3-class-not-stored)" -HostType m8a.2xlarge -Class m -Size l -WantSize l -Want ready
  Test-ClHeld "$held`: A held m8a.2xlarge refuses a lease of class r at l with the reason of less memory, which names the class, byte for byte, and starts no run (plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr8-memory-reason-no-class)" -HostType m8a.2xlarge -Class r -Size l -WantSize l -Want unsatisfiable -Message (Get-ClMemoryMessage 'clheld' 'l' 'r')
}
Test-ClHeld "$held`: A held r8a.2xlarge answers a lease of class r at l ready, and starts no run (plant cs3-class-not-stored)" -HostType r8a.2xlarge -Class r -Size l -WantSize l -Want ready

# A held c8a.8xlarge, 32 vCPUs and 64 GiB.
Test-ClHeld "$held`: A held c8a.8xlarge answers a lease of class c at 2xl ready, and starts no run (plant cs3-class-not-stored)" -HostType c8a.8xlarge -Class c -Size 2xl -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.8xlarge answers a lease of class c with no --size ready at 2xl, and starts no run (plants cs2-default-size-ignores-class, cs3-class-not-stored)" -HostType c8a.8xlarge -Class c -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.8xlarge, larger than plain xl in vCPUs and as large in memory, answers a plain lease at xl ready, and starts no run (plant cs4-class-null)" -HostType c8a.8xlarge -Size xl -WantSize xl -Want ready
Test-ClHeld "$held`: A held c8a.8xlarge answers a lease of class m at xl ready, and starts no run (plant cs3-class-not-stored)" -HostType c8a.8xlarge -Class m -Size xl -WantSize xl -Want ready
Test-ClHeld "$held`: A held c8a.8xlarge, with the vCPUs and the memory 2xl asks for at the least, answers a plain lease at 2xl ready, and starts no run (plants cs4-class-null, wr3-win-floors-linux)" -HostType c8a.8xlarge -Size 2xl -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.8xlarge refuses a lease of class m at 2xl with the reason of less memory, which names the class, byte for byte, and starts no run (plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr8-memory-reason-no-class)" -HostType c8a.8xlarge -Class m -Size 2xl -WantSize 2xl -Want unsatisfiable -Message (Get-ClMemoryMessage 'clheld' '2xl' 'm')

# Every other type the map holds, against class c, and the plain 2xl that m8a.8xlarge meets.
foreach ($type in 'm8a.8xlarge', 'g6.8xlarge', 'g6e.8xlarge') {
  Test-ClHeld "$held`: A held $type answers a lease of class c at 2xl ready, and starts no run (plant cs3-class-not-stored)" -HostType $type -Class c -Size 2xl -WantSize 2xl -Want ready
}
Test-ClHeld "$held`: A held m8a.8xlarge answers a plain lease at 2xl ready, and starts no run (plant cs4-class-null)" -HostType m8a.8xlarge -Size 2xl -WantSize 2xl -Want ready
foreach ($type in 'm8a.4xlarge', 'g6.4xlarge', 'g6e.4xlarge') {
  Test-ClHeld "$held`: A held $type, with fewer vCPUs than 2xl, refuses a lease of class c at 2xl with the reason of a host at a smaller size, byte for byte, and starts no run (plant cs3-class-not-stored)" -HostType $type -Class c -Size 2xl -WantSize 2xl -Want unsatisfiable -Message $smaller
}
Test-ClHeld "$held`: A held g6e.4xlarge, with 128 GiB and half the vCPUs of 2xl, refuses a plain lease at 2xl with the reason of a host at a smaller size, and starts no run (plant cs4-class-null)" -HostType g6e.4xlarge -Size 2xl -WantSize 2xl -Want unsatisfiable -Message $smaller

# A GPU lease is met by its own model alone, never by a c8a host.
$gpuHeld = '(plants cs4-class-null, gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)'
foreach ($c in @(@{ Gpu = 'l4'; Size = 'xl'; Plant = $gpuHeld }, @{ Gpu = 'l4'; Size = '2xl'; Plant = $gpuHeld }, @{ Gpu = 'l40s'; Size = 'xl'; Plant = $gpuHeld })) {
  Test-ClHeld "$held`: A held c8a.8xlarge refuses an $($c.Gpu) lease at $($c.Size) with the reason that names the GPU, with no class member in either place, and starts no run $($c.Plant)" -HostType c8a.8xlarge -Gpu $c.Gpu -Size $c.Size -WantSize $c.Size -Want unsatisfiable -Message (Get-ClWithoutGpuMessage 'clheld' $c.Size $c.Gpu)
}

# D206 G4d (#0575) and G4f (#0594): the 4xl types. c8a.16xlarge, 64 vCPUs and 128 GiB, meets a plain lease and class c at
# either size, and never class m at 4xl; m8a.16xlarge and g6.16xlarge, 256 GiB, meet every one of them; a smaller host
# meets no 4xl.
$c4 = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)'
Test-ClHeld "$held`: A held c8a.16xlarge answers a lease of class c at 4xl ready, and starts no run $c4" -HostType c8a.16xlarge -Class c -Size 4xl -WantSize 4xl -Want ready
Test-ClHeld "$held`: A held c8a.16xlarge answers a lease of class c at 2xl ready, and starts no run (plants cs3-class-not-stored, cs4-class-null)" -HostType c8a.16xlarge -Class c -Size 2xl -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.16xlarge answers a lease of class c with no --size ready at 2xl, and starts no run (plants cs2-default-size-ignores-class, cs3-class-not-stored, cs4-class-null)" -HostType c8a.16xlarge -Class c -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.16xlarge answers a plain lease at 2xl ready, and starts no run (plant cs4-class-null)" -HostType c8a.16xlarge -Size 2xl -WantSize 2xl -Want ready
Test-ClHeld "$held`: A held c8a.16xlarge, with the vCPUs and the memory 4xl asks for at the least, answers a plain lease at 4xl ready, and starts no run (plants cs4-class-null, wr3-win-floors-linux, xs5-win-column-no-4xl)" -HostType c8a.16xlarge -Size 4xl -WantSize 4xl -Want ready
Test-ClHeld "$held`: A held c8a.16xlarge refuses a lease of class m at 4xl with the reason of less memory, which names the class, byte for byte, and starts no run (plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr8-memory-reason-no-class, xs2-c8a-4xl-meets-class-m)" -HostType c8a.16xlarge -Class m -Size 4xl -WantSize 4xl -Want unsatisfiable -Message (Get-ClMemoryMessage 'clheld' '4xl' 'm')
Test-ClHeld "$held`: A held c8a.16xlarge refuses an l4 lease at 4xl with the reason that names the GPU, with no class member in either place, and starts no run (plants cs4-class-null, gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)" -HostType c8a.16xlarge -Gpu l4 -Size 4xl -WantSize 4xl -Want unsatisfiable -Message (Get-ClWithoutGpuMessage 'clheld' '4xl' 'l4')
foreach ($c in @(
    @{ Class = ''; Size = '4xl'; Plants = '(plants cs4-class-null, xs5-win-column-no-4xl)' }
    @{ Class = ''; Size = '2xl'; Plants = '(plant cs4-class-null)' }
    @{ Class = 'c'; Size = '4xl'; Plants = '(plants cs3-class-not-stored, cs4-class-null, xs6-class-c-no-4xl)' }
    @{ Class = 'c'; Size = '2xl'; Plants = '(plants cs3-class-not-stored, cs4-class-null)' }
    @{ Class = 'm'; Size = '4xl'; Plants = '(plants cs3-class-not-stored, cs4-class-null)' })) {
  $asks = if ($c.Class) { "a lease of class $($c.Class) at $($c.Size)" } else { "a plain lease at $($c.Size)" }
  Test-ClHeld "$held`: A held m8a.16xlarge answers $asks ready, and starts no run $($c.Plants)" -HostType m8a.16xlarge -Class $c.Class -Size $c.Size -WantSize $c.Size -Want ready
}
foreach ($c in @(
    @{ Type = 'g6.16xlarge'; Class = ''; Size = '4xl'; Plants = '(plants cs4-class-null, xs5-win-column-no-4xl, xs7-gpu-4xl-type-is-8xl)' }
    @{ Type = 'g6.16xlarge'; Class = 'c'; Size = '4xl'; Plants = '(plants cs3-class-not-stored, xs6-class-c-no-4xl, xs7-gpu-4xl-type-is-8xl)' }
    @{ Type = 'g6.16xlarge'; Class = 'c'; Size = '2xl'; Plants = '(plants cs3-class-not-stored, xs7-gpu-4xl-type-is-8xl)' }
    @{ Type = 'g6e.16xlarge'; Class = 'c'; Size = '4xl'; Plants = '(plants cs3-class-not-stored, xs6-class-c-no-4xl, xs7-gpu-4xl-type-is-8xl)' })) {
  $asks = if ($c.Class) { "a lease of class $($c.Class) at $($c.Size)" } else { "a plain lease at $($c.Size)" }
  Test-ClHeld "$held`: A held $($c.Type) answers $asks ready, and starts no run $($c.Plants)" -HostType $c.Type -Class $c.Class -Size $c.Size -WantSize $c.Size -Want ready
}
foreach ($c in @(
    @{ Type = 'm8a.8xlarge'; Class = 'c'; Plants = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)' }
    @{ Type = 'c8a.8xlarge'; Class = 'c'; Plants = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)' }
    @{ Type = 'c8a.8xlarge'; Class = ''; Plants = '(plants cs4-class-null, xs5-win-column-no-4xl)' })) {
  $asks = if ($c.Class) { "a lease of class $($c.Class) at 4xl" } else { 'a plain lease at 4xl' }
  Test-ClHeld "$held`: A held $($c.Type), with half the vCPUs of 4xl, refuses $asks with the reason of a host at a smaller size, and starts no run $($c.Plants)" -HostType $c.Type -Class $c.Class -Size 4xl -WantSize 4xl -Want unsatisfiable -Message (Get-LpSmallerMessage 'clheld' '4xl' -Platform 'windows/amd64')
}

# D206 G4f (#0594): what a held host meets, each type with its own memory. Class r asks for 128 GiB at xl, 256 at 2xl and
# 512 at 4xl, so an M host has it for the size below its own alone. $Why is '' for a ready answer, 'memory' for the reason
# of less memory, and 'smaller' for that of a host at a smaller size, which comes first when the vCPUs are too few too.
foreach ($c in @(
    @{ Type = 'm8a.4xlarge'; Class = 'r'; Size = 'xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class)' }
    @{ Type = 'm8a.4xlarge'; Class = 'r'; Size = '2xl'; Why = 'smaller'; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' }
    @{ Type = 'm8a.8xlarge'; Class = 'r'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    @{ Type = 'm8a.8xlarge'; Class = 'r'; Size = '2xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr1-class-r-no-2xl, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class)' }
    @{ Type = 'm8a.8xlarge'; Class = 'm'; Size = '2xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null)' }
    @{ Type = 'm8a.16xlarge'; Class = 'r'; Size = '2xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' }
    @{ Type = 'm8a.16xlarge'; Class = 'r'; Size = '4xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class)' }
    @{ Type = 'c8a.8xlarge'; Class = 'r'; Size = 'xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class)' }
    @{ Type = 'c8a.16xlarge'; Class = 'r'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    @{ Type = 'r8a.4xlarge'; Class = ''; Size = 'xl'; Why = ''; Plants = '(plant cs4-class-null)' }
    @{ Type = 'r8a.4xlarge'; Class = 'm'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null)' }
    @{ Type = 'r8a.4xlarge'; Class = 'r'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    @{ Type = 'r8a.4xlarge'; Class = ''; Size = '2xl'; Why = 'smaller'; Plants = '(plant cs4-class-null)' }
    @{ Type = 'r8a.4xlarge'; Class = 'm'; Size = '2xl'; Why = 'smaller'; Plants = '(plants cs3-class-not-stored, cs4-class-null)' }
    @{ Type = 'r8a.8xlarge'; Class = 'r'; Size = '2xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' }
    @{ Type = 'r8a.8xlarge'; Class = ''; Size = '2xl'; Why = ''; Plants = '(plants cs4-class-null, wr1-class-r-no-2xl)' }
    @{ Type = 'r8a.16xlarge'; Class = 'r'; Size = '4xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    @{ Type = 'g6.4xlarge'; Class = 'r'; Size = 'xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class)' }
    @{ Type = 'g6.8xlarge'; Class = 'm'; Size = '2xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr4-g6-8xl-has-64-gib)' }
    @{ Type = 'g6.8xlarge'; Class = 'r'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr4-g6-8xl-has-64-gib, wr5-class-r-not-a-class)' }
    @{ Type = 'g6.16xlarge'; Class = 'r'; Size = '4xl'; Why = 'memory'; Plants = '(plants cs1-memory-not-judged, cs3-class-not-stored, cs4-class-null, cs5-memory-old-text, wr2-class-judged-by-size, wr5-class-r-not-a-class, wr8-memory-reason-no-class, xs7-gpu-4xl-type-is-8xl)' }
    @{ Type = 'g6e.4xlarge'; Class = 'r'; Size = 'xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr5-class-r-not-a-class)' }
    @{ Type = 'g6e.8xlarge'; Class = 'r'; Size = '2xl'; Why = ''; Plants = '(plants cs3-class-not-stored, cs4-class-null, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' })) {
  $asks = if ($c.Class) { "a lease of class $($c.Class) at $($c.Size)" } else { "a plain lease at $($c.Size)" }
  if (-not $c.Why) {
    Test-ClHeld "$held`: A held $($c.Type) answers $asks ready, by its own vCPUs and memory, and starts no run $($c.Plants)" -HostType $c.Type -Class $c.Class -Size $c.Size -WantSize $c.Size -Want ready
  } elseif ($c.Why -ceq 'memory') {
    Test-ClHeld "$held`: A held $($c.Type) refuses $asks with the reason of less memory, which names the class, byte for byte, and starts no run $($c.Plants)" -HostType $c.Type -Class $c.Class -Size $c.Size -WantSize $c.Size -Want unsatisfiable -Message (Get-ClMemoryMessage 'clheld' $c.Size $c.Class)
  } else {
    Test-ClHeld "$held`: A held $($c.Type), with fewer vCPUs than $($c.Size), refuses $asks with the reason of a host at a smaller size, and starts no run $($c.Plants)" -HostType $c.Type -Class $c.Class -Size $c.Size -WantSize $c.Size -Want unsatisfiable -Message (Get-LpSmallerMessage 'clheld' $c.Size -Platform 'windows/amd64')
  }
}
Test-ClHeld "$held`: A held r8a.16xlarge, as large as any type with that GPU in vCPUs, refuses an l4 lease at xl with the reason that names the GPU, and starts no run (plants cs4-class-null, gp1-driver-no-gpu, gp5-gpu-not-judged, gp6-plain-text-for-t1)" -HostType r8a.16xlarge -Gpu l4 -Size xl -WantSize xl -Want unsatisfiable -Message (Get-ClWithoutGpuMessage 'clheld' 'xl' 'l4')

# The same hosts with no lease: the run that follows may make them the type asked, so nothing is refused.
foreach ($c in @(
    @{ Type = 'c8a.8xlarge'; Class = ''; Size = 'xl'; Plant = '(plant cs4-class-null)' }
    @{ Type = 'c8a.8xlarge'; Class = ''; Size = '2xl'; Plant = '(plant cs4-class-null)' }
    @{ Type = 'c8a.8xlarge'; Class = 'c'; Size = '2xl'; Plant = '(plant cs3-class-not-stored)' }
    @{ Type = 'm8a.8xlarge'; Class = 'c'; Size = '2xl'; Plant = '(plant cs3-class-not-stored)' }
    @{ Type = 'm8a.4xlarge'; Class = 'c'; Size = '2xl'; Plant = '(plant cs3-class-not-stored)' }
    @{ Type = 'c8a.16xlarge'; Class = ''; Size = '4xl'; Plant = '(plants cs4-class-null, xs5-win-column-no-4xl)' }
    @{ Type = 'm8a.16xlarge'; Class = 'c'; Size = '4xl'; Plant = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)' }
    @{ Type = 'g6.16xlarge'; Class = 'c'; Size = '4xl'; Plant = '(plants cs3-class-not-stored, xs6-class-c-no-4xl)' }
    @{ Type = 'm8a.8xlarge'; Class = ''; Size = '2xl'; Plant = '(plant cs4-class-null)' }
    @{ Type = 'm8a.4xlarge'; Class = 'r'; Size = 'xl'; Plant = '(plants cs3-class-not-stored, wr5-class-r-not-a-class)' }
    @{ Type = 'r8a.8xlarge'; Class = ''; Size = 'xl'; Plant = '(plant cs4-class-null)' }
    @{ Type = 'r8a.8xlarge'; Class = 'r'; Size = '2xl'; Plant = '(plants cs3-class-not-stored, wr1-class-r-no-2xl, wr5-class-r-not-a-class)' })) {
  $asks = if ($c.Class) { "a lease of class $($c.Class) at $($c.Size)" } else { "a plain lease at $($c.Size)" }
  Test-ClHeld "$held`: A $($c.Type) that no lease holds answers $asks pending, never no_capacity, and starts one run $($c.Plant)" -HostType $c.Type -Class $c.Class -Size $c.Size -WantSize $c.Size -Want pending -Unheld
}
}

Exit-ConformanceRun
