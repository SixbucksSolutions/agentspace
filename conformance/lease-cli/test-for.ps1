#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.20-T00a-S03, #0664; D248): a lease says for whom its host is,
# `agentspace lease create --for <project>`. It drives the program AGENTSPACE_CMD names, only through the harness, as a
# separate process, in a throwaway home with a throwaway CA. It reads the files docs/state.md names in that home alone.
# Every expectation is taken from the story's pins (P1, P2, P4) and docs/lease-api.md, never from a program's output;
# the schemas are conformance/schemas/test-schemas.ps1's, the help's rows are test-help.ps1's, and what an operator's
# deploy and run call the host is conformance/operator/test-host-name-tags.ps1's.
#
# - `--for` takes a project name by the rule of `--project`, kept trimmed and in lowercase. Anything else is
#   invalid_value on field `for`, with `--project`'s own message. It is never looked up in the project list.
# - It goes with every other flag of `create`, and is in no pair.
# - It is checked after the disks and right before the label.
# - The member `for` stands in the record and in every document of a lease made with it, right before `label`, or where
#   there is no label right before `ttl_seconds`, and on no other lease.
# - The newest live `ready` lease of the host that has a `for` says whom the host is for, and with none the host's own
#   project. `for` and `label` are each picked on their own.
#   With no live `ready` lease on the host at all the newest `pending` one's are used, which the operator lane shows.
# - What the host's name and the call MUST be comes from ..\console-name-common.ps1 alone, but for the one name that D248
#   gives in Terry's own words, which one result compares too.
#
# The results:
#   FR1 to FR17     The usage errors of --for, and flags that wait for a partner beside it.
#   FR18 to FR36    Values that are no project name.
#   FR37 to FR47    The order in which bad values are reported, and that no refused line made a record.
#   FR48 to FR57    Accepted forms, in the document `create` prints, the record and the list.
#   FR58 to FR69    `--for` beside every other flag of the lease's own, and a lease with none.
#   FR70 to FR82    A pending and a ready lease's `for` through get, list, renew, touch and release, once the lease has
#                   expired, and that none of them gives a plain lease one.
#   FR83            Records written before the member existed.
#   FR84 to FR117   What a ready create calls its host, FR84 to FR100 on linux/arm64 and FR101 to FR117 on
#                   windows/amd64.
#
# Plants (docs/conformance.md, "E1.20-T00a-S03's cases and plants"): each result names, as `(plant <tag>)`, the plants it
# certainly fails on, and not every one, or says why it has none. fr1 to fr12 are this lane's patches.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is
# given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host, and
# the AWS CLI is always the harness's stand-in. Every write calls Assert-ConformancePath at the call. The program is run
# with a folder of the home as its working folder, so a plan is a bare file name, and every LOCALSWIM_* variable is
# removed from every run of the first home; each line that gives `--board` or `--epic` is refused as a usage error
# before any request is made.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-for.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the ready,
# pending and naming cases).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot '..\console-name-common.ps1')
Assert-ConformanceCanRun

$create = 'lease-api.md#agentspace-lease-create'
$usage = 'lease-api.md#command-lines'
$forDoc = 'lease-api.md#for'
$fields = 'lease-api.md#fields'
$state = 'state.md#the-lease-state-file'
$named = 'operator.md#the-hosts-name-in-the-ec2-console; D248'

# A throwaway host's own project is a name made up for it, as D248's example has it.
$script:FrProject = 'v0660-win-11'
$script:FrCheck = 'sts get-caller-identity --region us-east-2 --output json'
$script:FrLocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })
$script:FrLab = $null
$script:FrStandIn = $null

# --- The messages, byte for byte -----------------------------------------------------------------------------------

$help = "Run 'agentspace lease create --help'."
$needsValue = "Option --for needs a value. $help"
$emptyValue = "Option --for has an empty value. $help"
$givenTwice = 'Option --for is given twice. Give it once.'
$boardNeedsEpic = "Option --board needs --epic, the epic's ticket number. $help"
$epicNeedsBoard = "Option --epic needs --board, the board's ID. $help"
$turnNeedsPlan = "Option --turn needs a plan, from --plan or --epic. $help"

# The value error, which is --project's own; $Given is the value as a message quotes it, a control character as an escape.
function Get-FrNotProjectMessage {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Given)
  "Project '$Given' is not a project name. Use 1 to 32 letters, digits and '-', starting and ending with a letter or digit."
}

# --- What a check compares -----------------------------------------------------------------------------------------

function New-FrProblems { return , [System.Collections.Generic.List[string]]::new() }

# The member names, in their order, of the lease with $Id in the JSON text: a lease document, a list, or the lease
# state file. $null when the text holds no such lease.
function Get-FrNames {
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

# The problem with the `for` member of the lease with $Id in $Text, or $null. With $For, the member MUST be that string and
# stand right after $After, and right before `label` when $Label is given and before `ttl_seconds` when not; `label`, when
# given, MUST stand right before `ttl_seconds`. With $For '', there MUST be no such member, not even a null one.
function Get-FrMemberProblem {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$For, [string]$After = 'size', [AllowEmptyString()][string]$Label = '', [Parameter(Mandatory)][string]$What)
  $names = Get-FrNames -Text $Text -Id $Id
  if ($null -eq $names) { return "$What does not hold the lease" }
  $list = [string[]]$names
  $at = [Array]::IndexOf($list, 'for')
  $doc = ConvertFrom-CcJson $Text
  $lease = if ($doc.ContainsKey('leases')) { @($doc['leases'] | Where-Object { $_['id'] -ceq $Id })[0] } else { $doc }
  if ($Label) {
    $atLabel = [Array]::IndexOf($list, 'label')
    if ($atLabel -lt 0) { return "$What has no label member" }
    if ($atLabel -ne [Array]::IndexOf($list, 'ttl_seconds') - 1) { return "$What's label member does not stand right before ttl_seconds" }
    if (-not [string]::Equals([string]$lease['label'], $Label, [StringComparison]::Ordinal)) { return "$What's label is '$($lease['label'])', not '$Label'" }
  }
  if (-not $For) {
    if ($at -ge 0) { return "$What carries a for member, which only a lease made with --for has" }
    return $null
  }
  if ($at -lt 0) { return "$What has no for member" }
  if ($at -ne [Array]::IndexOf($list, $After) + 1) { return "$What's for member does not stand right after $After" }
  $next = if ($Label) { 'label' } else { 'ttl_seconds' }
  if ($at -ne [Array]::IndexOf($list, $next) - 1) { return "$What's for member does not stand right before $next" }
  if ($lease['for'] -isnot [string] -or -not [string]::Equals($lease['for'], $For, [StringComparison]::Ordinal)) { return "$What's for is '$($lease['for'])', not '$For'" }
  return $null
}

# The problem with the stored record's `for` member, as Get-FrMemberProblem says it, or that the state file is not valid.
function Get-FrRecordProblem {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$For, [string]$After = 'size', [AllowEmptyString()][string]$Label = '')
  $path = Get-CcStatePath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 'There is no lease state file' }
  $m = Get-FrMemberProblem -Text ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))) -Id $Id -For $For -After $After -Label $Label -What 'The record'
  if ($m) { return $m }
  if (-not (Test-CcStateFile $Lab)) { return 'The lease state file does not validate against its schema' }
  return $null
}

# The problems with `for` in the two places a run that printed a lease document has it: the document and the record.
function Get-FrBothProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [AllowEmptyString()][string]$For, [string]$After = 'size', [AllowEmptyString()][string]$Label = '')
  $p = New-FrProblems
  if ($Run.Json -isnot [hashtable] -or -not $Run.Json.ContainsKey('id')) { $p.Add('The run printed no lease document'); return , $p }
  $id = [string]$Run.Json['id']
  $m = Get-FrMemberProblem -Text $Run.Stdout -Id $id -For $For -After $After -Label $Label -What 'The document'
  if ($m) { $p.Add($m) }
  $m = Get-FrRecordProblem -Lab $Lab -Id $id -For $For -After $After -Label $Label
  if ($m) { $p.Add($m) }
  return , $p
}

# --- The first home ------------------------------------------------------------------------------------------------

# Runs `agentspace lease <Arguments>` in the first home, with the check's stand-in for a provisioning run and no LOCALSWIM_*
# variable. -Whole runs a line that does not start with `lease`.
function Invoke-FrLease {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments, [switch]$Whole)
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:FrStandIn.Path }
  foreach ($n in $script:FrLocalswimNames) { $e[$n] = $null }
  $line = if ($Whole) { $Arguments } else { @('lease') + $Arguments }
  Invoke-AgentspaceCli -ConformanceHome $script:FrLab -Arguments $line -Environment $e
}

# A line that MUST fail with $Code and $Field ('' for none), and MUST print exactly the one error document, with $Message.
# The document is compared byte for byte, but for a message that is not ASCII, which is compared as the document's reader
# gets it, since how a JSON writer spells such a character is not the contract's.
function Test-FrError {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [string]$Code = 'usage', [string]$Field = '', [string]$Message = '', [switch]$Whole)
  $r = Invoke-FrLease -Arguments $Arguments -Whole:$Whole
  $p = Get-ConformanceErrorProblems -Run $r -Code $Code -Field $Field
  if ($Message -cmatch '[^\u0000-\u007F]') {
    $got = if ($r.ErrorJson -is [hashtable]) { [string]$r.ErrorJson['message'] } else { '' }
    # Ordinal, since a comparison by culture passes over a U+FEFF.
    if (-not [string]::Equals($got, $Message, [StringComparison]::Ordinal)) { $p.Add("The message is not '$Message'") }
  } elseif ($Message) {
    $want = '{"code":' + (ConvertTo-Json -InputObject $Code -Compress) + ',"message":' + (ConvertTo-Json -InputObject $Message -Compress)
    if ($Field) { $want += ',"field":' + (ConvertTo-Json -InputObject $Field -Compress) }
    $want += "}`n"
    if (-not [string]::Equals([string]$r.Stderr, $want, [StringComparison]::Ordinal)) { $p.Add("Stderr is not the one error document with the message '$Message', byte for byte: $(ConvertTo-ConformanceMasked $r.Stderr.Trim())") }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# One `create --project lbcase <Extra>`, whose project has no host and is not approved for the platform, so that the lease is
# `unsatisfiable` with no_capacity alone, needs no CA and starts nothing: the document, the record, and the lease as `list`
# prints it, each with `for` $For ('' for none) right after $After, and with the label $Label ('' for none) behind it.
function Get-FrTakenProblems {
  param([Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Extra, [AllowEmptyString()][string]$For, [string]$After = 'size', [AllowEmptyString()][string]$Label = '', [string]$Platform = 'linux/arm64', [string]$Size = 'm')
  $r = Invoke-FrLease -Arguments (Add-ConformanceNamed -Line (@('create', '--project', 'lbcase') + $Extra) -Platform $Platform -Size $Size)
  $p = Get-LpUnsatProblems -Run $r -Project 'lbcase' -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage 'lbcase' $Platform)) -Platform $Platform -Size $Size
  foreach ($x in (Get-FrBothProblems -Lab $script:FrLab -Run $r -For $For -After $After -Label $Label)) { $p.Add($x) }
  if ($r.Json -isnot [hashtable] -or -not $r.Json.ContainsKey('id')) { return , $p }
  $id = [string]$r.Json['id']
  $l = Invoke-FrLease -Arguments @('list', '--project', 'lbcase')
  foreach ($x in (Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json')) { $p.Add("list: $x") }
  $m = Get-FrMemberProblem -Text $l.Stdout -Id $id -For $For -After $After -Label $Label -What 'The listed document'
  if ($m) { $p.Add($m) }
  elseif ((ConvertTo-CcCanonical (@($l.Json['leases'] | Where-Object { $_['id'] -ceq $id })[0])) -cne (ConvertTo-CcCanonical $r.Json)) { $p.Add('list prints another document than create did') }
  return , $p
}

# The problems with a run that MUST have printed the lease $Id in $State, with `for` in its document and its record.
function Get-FrLeaseProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$For, [string]$Id = '')
  $p = New-FrProblems
  foreach ($x in (Get-ConformanceSuccessProblems -Run $Run)) { $p.Add($x) }
  if ($Run.Json -is [hashtable]) {
    if ($Run.Json['state'] -cne $State) { $p.Add("The state is '$($Run.Json['state'])', not $State") }
    if ($Id -and $Run.Json['id'] -cne $Id) { $p.Add('The document is another lease''s') }
  }
  foreach ($x in (Get-FrBothProblems -Lab $script:FrLab -Run $Run -For $For)) { $p.Add($x) }
  return , $p
}

# A lease made by `create --project <Project>` in the first home: the run, and its ID, '' when it is not in $State.
function New-FrLease {
  param([Parameter(Mandatory)][string]$Project, [string[]]$Extra = @(), [string]$State = 'ready')
  $r = Invoke-FrLease -Arguments (Add-ConformanceNamed -Line (@('create', '--project', $Project) + $Extra))
  $ok = [bool]((Test-CcSuccess $r) -and $r.Json -is [hashtable] -and $r.Json['state'] -ceq $State)
  [pscustomobject]@{ Run = $r; Id = $(if ($ok) { [string]$r.Json['id'] } else { '' }) }
}

# Runs one command on a lease New-FrLease made and reports it: the lease in $State, its `for` kept. With -Same the document
# MUST also be the one `create` printed.
function Test-FrKept {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)]$Lease, [Parameter(Mandatory)][string]$Verb, [string[]]$Extra = @(), [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$For, [switch]$Same)
  $p = New-FrProblems
  if (-not $Lease.Id) { $p.Add("There was no lease to $($Verb): $(Format-CcRun $Lease.Run)") }
  else {
    $r = Invoke-FrLease -Arguments (@($Verb, $Lease.Id) + $Extra)
    foreach ($x in (Get-FrLeaseProblems -Run $r -State $State -For $For -Id $Lease.Id)) { $p.Add($x) }
    if ($Same -and $r.Json -is [hashtable] -and (ConvertTo-CcCanonical $r.Json) -cne (ConvertTo-CcCanonical $Lease.Run.Json)) { $p.Add("$Verb printed another document than create did") }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# --- A host and its name -------------------------------------------------------------------------------------------

# The project's host on $Platform, `ready` at the type of $Size, the leases given, and the harness's holder lease, so that a
# create there is `ready` (D153 F1). The holder lease has no `for` and no label.
function Set-FrHost {
  param([Parameter(Mandatory)]$Lab, [string]$Platform = 'linux/arm64', [string]$Size = 'm', [object[]]$Leases = @())
  [void](Set-LpHosts -Lab $Lab -Records @((New-LpHostRecord -Project $script:FrProject -Platform $Platform -InstanceType $script:LpPlatform[$Platform].Type[$Size])))
  if ($Leases.Count -gt 0) { Set-LpLeases -Lab $Lab -Records $Leases }
  [void](Add-ConformanceHolderLease -ConformanceHome $Lab -Project $script:FrProject -Platform $Platform)
}

# The project list with the project's one entry, whose platforms are those given, in their order, or none, which is linux/arm64
# alone.
function Set-FrList {
  param([Parameter(Mandatory)]$Lab, [string[]]$Platforms = @())
  # A caller's empty list can arrive as one $null, which is no platform.
  $items = @($Platforms | Where-Object { $_ } | ForEach-Object { @{ platform = $_; approved = '2026-11-20' } })
  if ($items.Count -gt 0) { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $script:FrProject -Platforms $items)) }
  else { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $script:FrProject)) }
}

# A stored lease with `for` and a label ('' for none of either), in state.md's order: New-LpLeaseRecord's, with them right
# before `ttl_seconds`, `for` first. A `ready` one is live for an hour unless -ExpiresIn says otherwise, and an
# `unsatisfiable` one has its reason.
function New-FrRecord {
  param([Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$For = '', [AllowEmptyString()][string]$Label = '', [string]$Project = $script:FrProject, [string]$Platform = 'linux/arm64', [int]$CreatedAgo = 60, [int]$ExpiresIn = 3600, [string]$CreatedAt = '', [string]$Size = '')
  $splat = @{ State = $State; Project = $Project; Platform = $Platform; CreatedAgo = $CreatedAgo; Size = $Size }
  if ($State -cin 'ready', 'released') { $splat['ExpiresAt'] = Get-LpTime $ExpiresIn }
  if ($State -ceq 'released') { $splat['ReleasedAt'] = Get-LpTime -30 }
  $r = New-LpLeaseRecord @splat
  if ($CreatedAt) { $r['created_at'] = $CreatedAt }
  if ($State -ceq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' }) }
  $out = [ordered]@{}
  foreach ($k in @($r.Keys)) {
    if ($k -ceq 'ttl_seconds') {
      if ($For) { $out['for'] = $For }
      if ($Label) { $out['label'] = $Label }
    }
    $out[$k] = $r[$k]
  }
  return $out
}

# Runs a create that MUST be `ready` with an AWS stand-in of its own, and returns its problems: the lease and its record as every
# ready create has them, with `for` $StoredFor and the label $Stored ('' for none); one record more, with every other one as it
# was; and exactly two AWS calls, the sign-in check's and the one that names the host for $For ('' for the host's own project)
# by $Name (a label) or, with none, by $Number (0 for no `Name`).
function Get-FrNamedProblems {
  param(
    [Parameter(Mandatory)]$Lab, [string[]]$Extra = @(), [AllowEmptyString()][string]$StoredFor = '', [AllowEmptyString()][string]$Stored = '',
    [AllowEmptyString()][string]$For = '', [AllowEmptyString()][string]$Name = '', [int]$Number = 1, [string]$Platform = 'linux/arm64', [string]$Size = 'm'
  )
  $standIn = New-PvStandIn -Lab $Lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'fr'
  $before = Get-LpSnapshot $Lab
  $run = Invoke-LpCreate -Lab $Lab -Project $script:FrProject -Extra (@('--platform', $Platform, '--size', $Size) + $Extra) -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-LpReadyProblems -Lab $Lab -Run $run -Project $script:FrProject -Platform $Platform -Size $Size
  foreach ($x in (Get-FrBothProblems -Lab $Lab -Run $run -For $StoredFor -Label $Stored)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $want = @($script:FrCheck, (Get-CnCallLine -InstanceId $script:ConformanceInstanceId -Project $script:FrProject -Platform $Platform -Number $Number -Label $Name -For $For))
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $Lab -Name 'fr'
  if ($calls.Count -ne $want.Count) { $p.Add("The AWS stand-in was started $($calls.Count) time(s), not $($want.Count)") }
  for ($i = 0; $i -lt [Math]::Min($calls.Count, $want.Count); $i++) {
    if ($calls[$i] -cne $want[$i]) { $p.Add("Call $($i + 1) is not '$($want[$i])': it is '$($calls[$i])'") }
  }
  return , $p
}

# The next result's ID, FR1 and up, in the order the results are printed.
$script:FrNext = 0
function Get-FrId { $script:FrNext++; "FR$($script:FrNext)" }

# ===== The first home: the lines that need no host, then the leases of two projects that have one =====

$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A renew and a touch of a ready lease make one ssh connection (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  $script:FrLab = $lab
  $script:FrStandIn = New-PvStandIn -Lab $lab -Name 'for'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)
  # A plan of one turn of one story with one subagent, which is 2 agents at once and so size s.
  $planText = '{"name":"fr-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  if (-not (Test-ConformanceSchema -Json $planText -Schema 'plan.input.schema.json')) { throw 'The case wrote a plan that does not validate against its schema.' }
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $work 'ok.json')), $planText, [Text.UTF8Encoding]::new($false))

  # lbcase has no host and is listed for linux/amd64 alone: agentspace knows it, and it is approved for no other platform.
  # lbready has a ready host, held below once its leases are made ready, and lbpend one that no lease holds, which answers pending.
  # No other name that --for is given below is in the project list or has a host.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'lbcase'
  [void](Set-LpHosts -Lab $lab -Records @(
      (New-LpHostRecord -Project 'lbready' -InstanceType $script:LpPlatform['linux/arm64'].Type['m']),
      (New-LpHostRecord -Project 'lbpend' -InstanceType $script:LpPlatform['linux/arm64'].Type['m'])))

  $W = @('create', '--project', 'lbcase')
  $leaseId = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $board = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  $none = '(no plant: no fr plant changes what this line is refused for)'

  # ===== Errors, which make no record. They come first, so that the state file shows none of them made one. =====

  foreach ($c in @(
      @{ Line = @('--for'); M = $needsValue; Say = 'the flag stands last, with no value' }
      @{ Line = @('--for', '--wait'); M = $needsValue; Say = 'the next argument starts with --, so the flag has no value' }
      @{ Line = @('--for='); M = $emptyValue; Say = 'the value is empty' }
      @{ Line = @('--for', ''); M = $emptyValue; Say = 'the value is empty, given as an argument of its own' }
      @{ Line = @('--for', 'agentspace', '--for', 'agentspace'); M = $givenTwice; Say = 'the flag is given twice, though both say the same' }
      @{ Line = @('--for', 'agentspace', '--FOR=other'); M = $givenTwice; Say = 'the flag is given twice, whatever its case' }
      @{ Line = @('--for', 'a_b', '--for', 'agentspace'); M = $givenTwice; Say = 'the flag is given twice, which is reported before any value is read' })) {
    Test-FrError "$(Get-FrId) ($usage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)): $($c.Say): a usage error on field for, exit 2, byte for byte $none" ($W + $c.Line) -Field for -Message $c.M
  }
  foreach ($c in @(
      @{ Line = @('get', $leaseId); Sub = 'get' }
      @{ Line = @('renew', $leaseId); Sub = 'renew' }
      @{ Line = @('release', $leaseId); Sub = 'release' }
      @{ Line = @('touch', $leaseId); Sub = 'touch' }
      @{ Line = @('list'); Sub = 'list' })) {
    Test-FrError "$(Get-FrId) ($usage): agentspace lease $($c.Sub) --for agentspace is an unknown option, a usage error with no field, exit 2, byte for byte $none" ($c.Line + @('--for', 'agentspace')) `
      -Message "Unknown option '--for' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-FrError "$(Get-FrId) ($usage): agentspace project create --for agentspace is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--for', 'agentspace') -Whole `
    -Message "Unknown option '--for' for agentspace project create. Run 'agentspace project create --help'."
  Test-FrError "$(Get-FrId) ($usage): create --for a_b --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--for', 'a_b', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $help"
  # --for ends no pair and is no partner: a flag that waits for one still waits.
  foreach ($c in @(
      @{ Line = @('--for', 'agentspace', '--board', $board); M = $boardNeedsEpic; F = 'epic' }
      @{ Line = @('--for', 'agentspace', '--epic', '12'); M = $epicNeedsBoard; F = 'board' }
      @{ Line = @('--for', 'agentspace', '--turn', 'T1'); M = $turnNeedsPlan; F = 'turn' })) {
    Test-FrError "$(Get-FrId) ($usage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is refused for the partner that is missing, on field $($c.F), and never for --for $none" ($W + $c.Line) -Field $c.F -Message $c.M
  }

  # Values that are no project name, each quoted as given. A name says a character that is not ASCII by its number.
  $name = '(plant fr11-any-name-taken)'
  foreach ($c in @(
      @{ V = 'a_b'; Why = 'an _' }
      @{ V = '-x'; Why = 'a - first, taken as the flag''s value and refused' }
      @{ V = 'x-'; Why = 'a - last' }
      @{ V = '-'; Why = 'a - alone' }
      @{ V = 'a b'; Why = 'a space inside' }
      @{ V = 'a.b'; Why = 'a point' }
      @{ V = 'a/b'; Why = 'a slash' }
      @{ V = '#agentspace'; Why = 'a # first' }
      @{ V = '#0660'; Why = 'a ticket, which is a label and no project name' }
      @{ V = 'a' * 33; Why = '33 characters, one more than a project name may have' }
      @{ V = ' '; Why = 'a space alone, which is a value and not an empty one' }
      @{ V = ' -x '; Why = 'spaces around a bad name, quoted as given and not trimmed' }
      @{ V = "`t"; Q = '\u0009'; Why = 'a tab alone, written as an escape' }
      @{ V = "a`tb"; Q = 'a\u0009b'; Why = 'a tab inside, written as an escape' }
      @{ V = "a`nb"; Q = 'a\u000ab'; Why = 'a line feed inside, written as an escape' }
      @{ V = "caf$([char]0xE9)"; Shown = 'caf<U+00E9>'; Why = 'a last letter that is not ASCII' }
      @{ V = [string][char]0x0665; Shown = '<U+0665>'; Why = 'a digit that is not ASCII' }
      @{ V = [string][char]0xFF41; Shown = '<U+FF41>'; Why = 'a full-width letter' }
      @{ V = "$([char]0xFEFF)agentspace"; Shown = '<U+FEFF>agentspace'; Why = 'a byte order mark, which is no whitespace and is not trimmed' })) {
    $quoted = if ($c.ContainsKey('Q')) { $c.Q } else { $c.V }
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.V }
    Test-FrError "$(Get-FrId) ($forDoc): $(Format-ConformanceLine (@('lease') + $W + @('--for', $shown))) is invalid_value on field for, exit 2, with --project's message: $($c.Why) $name" ($W + @('--for', $c.V)) -Code invalid_value -Field for -Message (Get-FrNotProjectMessage $quoted)
  }

  # The order: the project, the size, the GPU, the class, the memory and the disks are read before --for, and the label and
  # the TTL after it.
  foreach ($c in @(
      @{ Line = @('create', '--for', 'a_b', '--project', 'a_b'); F = 'project'; Say = 'reports the project, which is read first' }
      @{ Line = ($W + @('--for', 'a_b', '--size', 'toolarge9')); F = 'size'; Say = 'reports the size, which is read before --for' }
      @{ Line = ($W + @('--for', 'a_b', '--gpu', 'a100')); F = 'gpu'; Say = 'reports the GPU, which is read before --for' }
      @{ Line = ($W + @('--for', 'a_b', '--class', 'x')); F = 'class'; Say = 'reports the class, which is read before --for' }
      @{ Line = ($W + @('--for', 'a_b', '--memory', '0')); F = 'memory'; Say = 'reports the memory, which is read before --for' }
      @{ Line = ($W + @('--for', 'a_b', '--disk', 'x')); F = 'disk'; Say = 'reports the disk, which is read before --for' }
      @{ Line = ($W + @('--label', '#', '--for', 'a_b')); F = 'for'; Say = 'reports --for, which is read before the label'; Plant = '(plant fr12-label-read-first)' }
      @{ Line = ($W + @('--ttl', '8', '--for', 'a_b')); F = 'for'; Say = 'reports --for, which is read before the TTL'; Plant = '(plant fr11-any-name-taken)' }
      @{ Line = ($W + @('--for', 'agentspace', '--label', '#')); F = 'label'; Say = 'reports the label, a good --for passing' }
      @{ Line = ($W + @('--for', 'agentspace', '--ttl', '8')); F = 'ttl'; Say = 'reports the TTL, a good --for passing' })) {
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-FrError "$(Get-FrId) (lease-api.md#exit-codes-and-errors): $(Format-ConformanceLine (@('lease') + $c.Line)) $($c.Say), whatever the order on the line $plant" $c.Line -Code invalid_value -Field $c.F
  }

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$(Get-FrId) ($state): None of the usage errors and bad values above made a lease record (no plant: a name that fr11 lets through is refused by the state file's schema, so no record is made under it either)" {
    if ($recorded -cne 'absent') { return 'There is a lease state file after lines that were all refused' }
    $true
  }

  # ===== Every accepted form =====

  $inBoth = 'fr1-not-in-document, fr2-not-in-record'
  $listed = 'fr10-for-looked-up'
  # 32 characters, the most a project name may have.
  $longest = 'a' + ('9' * 31)
  foreach ($c in @(
      @{ Flag = @('--for', 'agentspace'); F = 'agentspace'; Say = 'a name that is on no list and has no host, taken as it is' }
      @{ Flag = @('--for', 'AgentSpace'); F = 'agentspace'; Say = 'kept in lowercase' }
      @{ Flag = @('--for', " `tagentspace "); F = 'agentspace'; Say = 'kept trimmed'; Shown = @('--for', ' \tagentspace ') }
      @{ Flag = @('--for', "$([char]0x3000)AGENTSPACE`t"); F = 'agentspace'; Say = 'trimmed of any whitespace and in lowercase'; Shown = @('--for', '<U+3000>AGENTSPACE\t') }
      @{ Flag = @('--for', 'a'); F = 'a'; Say = 'one letter' }
      @{ Flag = @('--for', '7'); F = '7'; Say = 'one digit' }
      @{ Flag = @('--for', 'v1-15--t02'); F = 'v1-15--t02'; Say = 'with - inside' }
      @{ Flag = @('--for', $longest); F = $longest; Say = '32 characters' }
      @{ Flag = @('--FOR=nobody-knows-me'); F = 'nobody-knows-me'; Say = 'never looked up, so never unknown_project, and the flag in any case and with =' }
      @{ Flag = @('--for', 'lbcase'); F = 'lbcase'; Say = 'the lease''s own project, kept all the same'; Listed = $true })) {
    $id = Get-FrId
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.Flag }
    $plants = if ($c.ContainsKey('Listed')) { $inBoth } else { "$inBoth, $listed" }
    $p = Get-FrTakenProblems -Extra $c.Flag -For $c.F
    Complete-ConformanceCheck -Name "$id ($forDoc; $fields): $(Format-ConformanceLine (@('lease') + $W + $shown)) is for $($c.F) ($($c.Say)), in the document create prints, the record and the list, right after size and right before ttl_seconds (plants $plants)" -Problems $p
  }

  # ===== Beside the other flags =====

  foreach ($c in @(
      @{ Flag = @('--resident', '--for', 'agentspace'); Splat = @{ After = 'resident'; Size = 'xs' } }
      @{ Flag = @('--for', 'agentspace', '--plan', 'ok.json'); Splat = @{ After = 'memory_gib'; Size = 's' } }
      @{ Flag = @('--platform', 'windows/amd64', '--gpu', 'l4', '--for', 'agentspace'); Splat = @{ After = 'gpu'; Size = 'xl'; Platform = 'windows/amd64' } }
      @{ Flag = @('--platform', 'windows/amd64', '--for', 'agentspace', '--class', 'm'); Splat = @{ After = 'class'; Size = 'xl'; Platform = 'windows/amd64' } }
      @{ Flag = @('--size', 'l', '--for', 'agentspace'); Splat = @{ After = 'size'; Size = 'l' } }
      @{ Flag = @('--for', 'agentspace', '--profile', 'agent-linux', '--ttl', '2h'); Splat = @{ After = 'size' } }
      @{ Flag = @('--for', 'agentspace', '--memory', '8'); Splat = @{ After = 'memory_gib' } }
      @{ Flag = @('--disk', 'a-repo:64', '--for', 'agentspace'); Splat = @{ After = 'disks' } }
      @{ Flag = @('--label', '0553', '--for', 'agentspace'); Splat = @{ After = 'size'; Label = '#0553' } }
      @{ Flag = @('--for', 'agentspace', '--memory', '8', '--label', 'architect', '--disk', 'a-repo:64'); Splat = @{ After = 'disks'; Label = 'architect' } })) {
    $id = Get-FrId
    $splat = $c.Splat
    $p = Get-FrTakenProblems -Extra $c.Flag -For 'agentspace' @splat
    $before = if ($splat.ContainsKey('Label')) { 'label' } else { 'ttl_seconds' }
    Complete-ConformanceCheck -Name "$id ($create; $fields): $(Format-ConformanceLine (@('lease') + $W + $c.Flag)) takes both, with for right after $($splat.After) and right before $before, in the document, the record and the list (plants $inBoth, $listed)" -Problems $p
  }
  $id = Get-FrId
  $p = Get-FrTakenProblems -Extra @() -For ''
  Complete-ConformanceCheck -Name "$id ($fields; $state): A create with no --for has no for member, not even null, in the document, the record or the list (no plant: no fr plant writes a member that was not asked for)" -Problems $p
  $id = Get-FrId
  $p = Get-FrTakenProblems -Extra @('--label', '0553') -For '' -Label '#0553'
  Complete-ConformanceCheck -Name "$id ($fields; $state): A create with --label and no --for has label and no for member (no plant: no fr plant writes a member that was not asked for)" -Problems $p

  # ===== Pending and ready leases, through every command: they need the throwaway CA =====

  $keep = "(plants $inBoth, $listed)"
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create`: What get, list, renew, touch and release do with the for of a pending or ready lease" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    $pend = New-FrLease -Project 'lbpend' -Extra @('--for', 'agentspace') -State 'pending'
    Complete-ConformanceCheck -Name "$(Get-FrId) ($create): A pending lease made with --for agentspace holds for in its document and its record $keep" -Problems (Get-FrLeaseProblems -Run $pend.Run -State pending -For 'agentspace')
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-get): get of that pending lease prints the document create printed, for included $keep" $pend get -State pending -For 'agentspace' -Same
    $id = Get-FrId
    $l = Invoke-FrLease -Arguments @('list', '--project', 'lbpend')
    $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
    if (-not $pend.Id) { $p.Add('There was no pending lease to list') }
    else { $m = Get-FrMemberProblem -Text $l.Stdout -Id $pend.Id -For 'agentspace' -What 'The listed document'; if ($m) { $p.Add($m) } }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-list): list prints that pending lease with for right after size and right before ttl_seconds $keep" -Problems $p
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-release): release of that pending lease keeps for, in the released document and the record $keep" $pend release -State released -For 'agentspace'

    # The holder lease holds lbready's host, so that each create there is ready and starts no run (D153 F1). One lease for each
    # command that keeps the member, so that a command that drops it fails its own case alone.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'lbready')
    $read = New-FrLease -Project 'lbready' -Extra @('--for', 'agentspace')
    Complete-ConformanceCheck -Name "$(Get-FrId) ($create): A ready lease made with --for agentspace holds for in its document and its record $keep" -Problems (Get-FrLeaseProblems -Run $read.Run -State ready -For 'agentspace')
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-get): get of that ready lease prints the document create printed, for included $keep" $read get -State ready -For 'agentspace' -Same
    $plain = New-FrLease -Project 'lbready'
    $id = Get-FrId
    $l = Invoke-FrLease -Arguments @('list', '--project', 'lbready')
    $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
    if (-not ($read.Id -and $plain.Id)) { $p.Add('A lease the case made is missing') }
    else {
      foreach ($c in @(@{ Id = $read.Id; For = 'agentspace' }, @{ Id = $plain.Id; For = '' })) {
        $m = Get-FrMemberProblem -Text $l.Stdout -Id $c.Id -For $c.For -What 'A listed document'
        if ($m) { $p.Add($m) }
      }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-list): list prints for for the ready lease that has one, and none for one made beside it with no --for $keep" -Problems $p
    $id = Get-FrId
    $p = New-FrProblems
    if (-not ($read.Id -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $read.Id -Member 'expires_at' -Value '2020-01-01T00:00:00Z'))) { $p.Add('There was no ready lease to make expired') }
    else {
      $r = Invoke-FrLease -Arguments @('get', $read.Id)
      foreach ($x in (Get-FrLeaseProblems -Run $r -State expired -For 'agentspace' -Id $read.Id)) { $p.Add($x) }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-get): get of that lease once it has expired prints state expired with its for $keep" -Problems $p

    $lease = New-FrLease -Project 'lbready' -Extra @('--for', 'agentspace')
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-renew): renew --ttl 2h keeps for, in its document and the record (plants $inBoth, $listed, fr3-renew-drops)" $lease renew -Extra @('--ttl', '2h') -State ready -For 'agentspace'
    $lease = New-FrLease -Project 'lbready' -Extra @('--for', 'agentspace')
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-touch): touch keeps for, in its document and the record $keep" $lease touch -State ready -For 'agentspace'
    $lease = New-FrLease -Project 'lbready' -Extra @('--for', 'agentspace')
    Test-FrKept "$(Get-FrId) (lease-api.md#agentspace-lease-release): release of a ready lease keeps for, in the released document and the record $keep" $lease release -State released -For 'agentspace'
    $id = Get-FrId
    $p = New-FrProblems
    if (-not $plain.Id) { $p.Add('There was no ready lease with no for') }
    else {
      foreach ($c in @(@{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $r = Invoke-FrLease -Arguments @($c.Sub, $plain.Id)
        foreach ($x in (Get-FrLeaseProblems -Run $r -State $c.State -For '' -Id $plain.Id)) { $p.Add("$($c.Sub): $x") }
      }
    }
    Complete-ConformanceCheck -Name "$id ($fields; $state): renew, touch and release of a lease with no for add no for member, not even null (no plant: no fr plant writes a member that was not asked for)" -Problems $p
    $waited = New-FrLease -Project 'lbready' -Extra @('--for', 'agentspace', '--wait')
    Complete-ConformanceCheck -Name "$(Get-FrId) ($create): create --for agentspace --wait on a held host is ready and holds for in its document and its record $keep" -Problems (Get-FrLeaseProblems -Run $waited.Run -State ready -For 'agentspace')
  }
} catch {
  Write-ConformanceResult -Name 'test-for.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

# ===== Records written before the member existed =====

$script:FrNext = 82
Use-PvLab -NoCa -Name "$(Get-FrId) ($state): Beside four stored leases with no for, one of each stored state, list prints each with no for member, and a create with --for adds its own record, with its for, and leaves the four as they were (plants fr1-not-in-document, fr2-not-in-record, fr10-for-looked-up)" -Body {
  param($lab)
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'lbcase'
  $refused = New-LpLeaseRecord -State unsatisfiable -Project $script:FrProject -CreatedAgo 300
  $refused['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' })
  $old = @(
    $refused
    (New-LpLeaseRecord -State released -Project $script:FrProject -CreatedAgo 240 -ExpiresAt (Get-LpTime 3360) -ReleasedAt (Get-LpTime -120))
    (New-LpLeaseRecord -State ready -Project $script:FrProject -CreatedAgo 180 -ExpiresAt (Get-LpTime 3420))
    (New-LpLeaseRecord -State pending -Project $script:FrProject -CreatedAgo 120)
  )
  Set-LpLeases -Lab $lab -Records $old
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $before = Get-LpSnapshot $lab
  $l = Invoke-PvLease -Lab $lab -Arguments @('list', '--project', $script:FrProject) -StandIn $standIn
  $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
  foreach ($r in $old) {
    $m = Get-FrMemberProblem -Text $l.Stdout -Id $r['id'] -For '' -What "The listed $($r['state']) lease"
    if ($m) { $p.Add($m) }
  }
  $run = Invoke-LpCreate -Lab $lab -Project 'lbcase' -Extra @('--for', 'agentspace', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  foreach ($x in (Get-LpUnsatProblems -Run $run -Project 'lbcase' -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage 'lbcase' 'linux/arm64')) -Platform 'linux/arm64' -Size 'm')) { $p.Add($x) }
  foreach ($x in (Get-FrBothProblems -Lab $lab -Run $run -For 'agentspace')) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1)) { $p.Add($x) }
  return , $p
}

# ===== What a ready create calls its host =====

# Each case has a home of its own, with a host the create finds held. `For` is whom the name MUST say the host is for, '' for
# the host's own project, and `Name` the label that MUST name it, '' for the number 001. While a project has a pending lease that
# a run would place, every new one is pending too and names nothing (driver.md, "On a `ready` host", row 1). So the pending lease
# here is at a size that no run places, which only a hand edit makes; one of a size that has a type is the operator lane's.
$whole = 'fr1-not-in-document, fr2-not-in-record, fr10-for-looked-up'
foreach ($pf in @(
    @{ Platform = 'linux/arm64'; Size = 'm'; Other = 'linux/amd64'; Label = '0660-arm-01a' }
    @{ Platform = 'windows/amd64'; Size = 'xl'; Other = 'linux/arm64'; Label = '0660-win-11' })) {
  $mine = $pf.Platform
  $other = $pf.Other
  $ticket = "#$($pf.Label)"
  foreach ($arm in @(
      @{ Say = 'A ready create with --for agentspace names its host for agentspace, by the number the project list gives'
        Extra = @('--for', 'agentspace'); StoredFor = 'agentspace'; For = 'agentspace'; Plant = "plants $whole, fr4-name-ignores-for" }
      @{ Say = "A ready create with --for agentspace --label $($pf.Label) names its host for agentspace, by the ticket and its word"
        Extra = @('--for', 'agentspace', '--label', $pf.Label); StoredFor = 'agentspace'; Stored = $ticket; For = 'agentspace'; Name = $ticket
        Plant = "plants $whole, fr4-name-ignores-for, lb19-word-dropped"; Said = ($mine -ceq 'windows/amd64') }
      @{ Say = 'A ready create with no --for, on a host none of whose leases has one, names it for its own project'
        Plant = 'no plant: a control, since every fr plant that changes a name needs a lease with a for' }
      @{ Say = 'A ready create with no --for, on a host that an older ready lease with one holds, names it for that lease''s'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -Platform $mine)) }; For = 'alpha'; Plant = 'plant fr4-name-ignores-for' }
      @{ Say = 'A ready create with --for agentspace, on a host that an older ready lease with another holds, names it for its own'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -Platform $mine)) }; Extra = @('--for', 'agentspace'); StoredFor = 'agentspace'; For = 'agentspace'
        Plant = "plants $whole, fr4-name-ignores-for, fr5-oldest-for" }
      @{ Say = 'Of two older ready leases with a for, the one made last says whom the host is for, though it stands first in the lease state file'
        Leases = { @((New-FrRecord -State ready -For 'newer' -CreatedAgo 60 -Platform $mine), (New-FrRecord -State ready -For 'older' -CreatedAgo 600 -Platform $mine)) }; For = 'newer'
        Plant = 'plants fr4-name-ignores-for, fr5-oldest-for' }
      @{ Say = 'Of two older ready leases with a for made in one second, the later in the lease state file says whom the host is for'
        Leases = { $at = Get-LpTime -60; @((New-FrRecord -State ready -For 'first' -CreatedAt $at -Platform $mine), (New-FrRecord -State ready -For 'second' -CreatedAt $at -Platform $mine)) }; For = 'second'
        Plant = 'plants fr4-name-ignores-for, fr5-oldest-for' }
      @{ Say = 'A newer lease with a label alone takes nothing from an older one''s for: the host is named for the older one''s, by the newer one''s label'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -Platform $mine)) }; Extra = @('--label', 'architect'); Stored = 'architect'; For = 'alpha'; Name = 'architect'
        Plant = 'plants fr4-name-ignores-for, fr6-for-with-the-label' }
      @{ Say = 'A newer lease with a for alone takes nothing from an older one''s label: the host is named for the newer one''s, by the older one''s label'
        Leases = { @((New-FrRecord -State ready -Label 'architect' -Platform $mine)) }; Extra = @('--for', 'agentspace'); StoredFor = 'agentspace'; For = 'agentspace'; Name = 'architect'
        Plant = "plants $whole, fr4-name-ignores-for, fr6-for-with-the-label" }
      @{ Say = 'The for of a pending lease, one at a size that no run places, is not used while ready leases hold the host: it is named for its own project'
        Leases = { @((New-FrRecord -State pending -For 'alpha' -Size 'xxl' -Platform $mine)) }; Plant = 'plant fr7-pending-for' }
      @{ Say = 'An expired lease''s for is not used: the host is named for its own project'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -CreatedAgo 7200 -ExpiresIn -3600 -Platform $mine)) }; Plant = 'plant fr8-expired-for' }
      @{ Say = 'A released lease''s for is not used, though its expires_at is still to come: the host is named for its own project'
        Leases = { @((New-FrRecord -State released -For 'alpha' -Platform $mine)) }; Plant = 'plant fr9-released-for' }
      @{ Say = 'An unsatisfiable lease''s for is not used: the host is named for its own project'
        Leases = { @((New-FrRecord -State unsatisfiable -For 'alpha' -Platform $mine)) }; Plant = 'no plant: no fr plant takes the for of an unsatisfiable lease' }
      @{ Say = 'The for of the project''s ready lease on another platform is not used: the host is named for its own project'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -Platform $other)) }; Plant = 'plant fr13-other-platform-for' }
      @{ Say = 'The for of another project''s ready lease on the same platform is not used: the host is named for its own project'
        Leases = { @((New-FrRecord -State ready -For 'alpha' -Project 'lbother' -Platform $mine)) }; Plant = 'plant fr14-other-project-for' }
      @{ Say = "With no project list, a ready create with --for agentspace --label $($pf.Label) names its host for agentspace by the ticket and its word, a host with no number"
        NoList = $true; Number = 0; Extra = @('--for', 'agentspace', '--label', $pf.Label); StoredFor = 'agentspace'; Stored = $ticket; For = 'agentspace'; Name = $ticket
        Plant = "plants $whole, fr4-name-ignores-for, lb19-word-dropped" }
      @{ Say = 'With no project list and no label, a ready create with --for agentspace sets the tag agentspace alone, and the host keeps its Name'
        NoList = $true; Number = 0; Extra = @('--for', 'agentspace'); StoredFor = 'agentspace'; For = 'agentspace'; Plant = "plants $whole" })) {
    $sub = @{ Extra = @(); StoredFor = ''; Stored = ''; For = ''; Name = ''; Number = 1; NoList = $false; Said = $false; Leases = { @() } }
    foreach ($k in @($arm.Keys)) { $sub[$k] = $arm[$k] }
    Use-PvLab -Name "$(Get-FrId) ($named): On $mine, $($sub.Say.Substring(0, 1).ToLowerInvariant() + $sub.Say.Substring(1)) ($($sub.Plant))" -Body {
      param($lab)
      if (-not $sub.NoList) { Set-FrList -Lab $lab -Platforms @(if ($mine -cne 'linux/arm64') { $mine }) }
      Set-FrHost -Lab $lab -Platform $mine -Size $pf.Size -Leases @(& $sub.Leases)
      $p = Get-FrNamedProblems -Lab $lab -Extra $sub.Extra -StoredFor $sub.StoredFor -Stored $sub.Stored -For $sub.For -Name $sub.Name -Number $sub.Number -Platform $mine -Size $pf.Size
      # D248's own words, once: what Terry said the name of a Windows 11 test host for #0660 should be. Every other name here
      # comes from console-name-common.ps1.
      if ($sub.Said) {
        $said = 'agentspace - project: agentspace - Win/amd64 - #0660-win-11'
        $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $lab -Name 'fr'
        if (@($calls | Where-Object { $_.Contains("`"Key=Name,Value=$said`"") }).Count -ne 1) { $p.Add("No call names the host '$said'") }
      }
      return , $p
    }
  }
}

Exit-ConformanceRun
