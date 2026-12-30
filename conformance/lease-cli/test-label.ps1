#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.15-T02-S15, #0586; D210 Y1, Y2, Y9): a client says what a lease's host is for,
# `agentspace lease create --label <text>`. It drives the program AGENTSPACE_CMD names, only through the harness, as a
# separate process, in a throwaway home with a throwaway CA. It reads the files docs/state.md names in that home alone.
# Every expectation is taken from the story's contract (L1 to L4) and docs/lease-api.md, never from a program's output;
# the schemas are conformance/schemas/test-schemas.ps1's, what an operator's deploy and run call the host is
# conformance/operator/test-host-name-tags.ps1's, and the call itself, its failures and its place are
# test-host-name-tags.ps1's here.
#
# - A label is a ticket, 1 to 6 digits with or without one `#`, kept as `#` and at least four digits, or a keyword of 1
#   to 40 letters, digits, `.`, `_` and `-` that starts with a letter, kept as typed. From v1.20 (#0664; D248) a ticket MAY
#   have a word behind it, `-` and then a word by the rule of a keyword: the ticket is kept in its normal form and the word
#   as typed. Anything else is invalid_value.
# - It goes with every other flag of `create`, and is in no pair.
# - The member `label` stands in the record and in every document of a lease made with it, right before `ttl_seconds`,
#   and on no other lease.
# - The newest live `ready` lease of the host that has a label names the host, and with none the host's number does.
# - What the host's name and the call MUST be comes from ..\console-name-common.ps1 alone. No name is written here.
#
# The results:
#   LB1 to LB17     The usage errors of --label, and flags that wait for a partner beside it.
#   LB18 to LB47    Values that are no label.
#   LB48 to LB54    The order in which bad values are reported, and that no refused line made a record.
#   LB55 to LB76    Every accepted form, in the document `create` prints, the record and the list.
#   LB77 to LB83    A label beside every other flag of the lease's own, and a lease with none.
#   LB84            The help.
#   LB85 to LB96    A pending and a ready lease's label through get, list, renew, touch and release, once the lease has expired,
#                   and that none of them gives a plain lease one.
#   LB97            Records written before the member existed.
#   LB98 to LB112   What a ready create calls its host.
#   LB113 to LB134  Values with a word behind a ticket, or near to it, that are no label, and that none made a record.
#   LB135 to LB147  Every accepted form of a ticket with a word behind it, in the document, the record and the list.
#   LB148 to LB153  Such a label on a ready lease: get, renew, touch and release, and what it calls the host.
# LB113 on stand last, so that the numbers before them are as v1.15 had them.
#
# Plants (docs/conformance.md, "v1.15-T02-S15's cases and plants" and "E1.20-T00a-S03's cases and plants"): each result
# names, as `(plant <tag>)`, the plants it certainly fails on, and not every one, or says why it has none. lb1 to lb9 and
# lb19 to lb22 are this lane's patches, and lb10 to lb18 the operator lane's.
#
# HOW A `#` REACHES THE PROGRAM. No shell is between this check and the lease CLI: the harness starts the program with
# .NET's ProcessStartInfo.ArgumentList, which puts an argument in double quotes only when it is empty or holds whitespace
# or a double quote, and the program's own start-up code splits the line. So `#0553` goes as the bare word #0553, and a `#` means
# nothing to either side. Two places here do go through cmd.exe, the AWS stand-in and the stand-in for a provisioning
# run, and cmd.exe gives `#` no meaning either: Rust's std::process::Command counts `#` among the characters that need no
# quotes, and the naming call's tag is in quotes for its spaces, so a label in it arrives as
# "Key=Name,Value=agentspace - ... - #0553", one argument, and %* logs it whole. A `#` starts a comment only in a shell a
# person types in (PowerShell, and bash on a host), which no case here can show.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is
# given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host, and
# the AWS CLI is always the harness's stand-in. Every write calls Assert-ConformancePath at the call. The program is run
# with a folder of the home as its working folder, so a plan is a bare file name, and every LOCALSWIM_* variable is
# removed from every run of the first home; each line that gives `--board` or `--epic` is refused as a usage error
# before any request is made.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-label.ps1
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
$label = 'lease-api.md#label'
$fields = 'lease-api.md#fields'
$state = 'state.md#the-lease-state-file'
$named = 'operator.md#the-hosts-name-in-the-ec2-console; D210 Y9'

$script:LbProject = 'lbname'
$script:LbCheck = 'sts get-caller-identity --region us-east-2 --output json'
$script:LbLocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })
$script:LbLab = $null
$script:LbStandIn = $null

# --- The messages, byte for byte -----------------------------------------------------------------------------------

$help = "Run 'agentspace lease create --help'."
$needsValue = "Option --label needs a value. $help"
$emptyValue = "Option --label has an empty value. $help"
$givenTwice = 'Option --label is given twice. Give it once.'
$boardNeedsEpic = "Option --board needs --epic, the epic's ticket number. $help"
$epicNeedsBoard = "Option --epic needs --board, the board's ID. $help"
$turnNeedsPlan = "Option --turn needs a plan, from --plan or --epic. $help"

# The value error; $Given is the value as a message quotes it, a control character as an escape.
function Get-LbNotLabelMessage {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Given)
  "Label '$Given' is not a label. Give a ticket, 1 to 6 digits with or without '#', alone or with a word behind it, as in '0553-tests', or a keyword of 1 to 40 letters, digits, '.', '_' and '-' that starts with a letter."
}

# --- What a check compares -----------------------------------------------------------------------------------------

function New-LbProblems { return , [System.Collections.Generic.List[string]]::new() }

# The member names, in their order, of the lease with $Id in the JSON text: a lease document, a list, or the lease
# state file. $null when the text holds no such lease.
function Get-LbNames {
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

# The problem with the `label` member of the lease with $Id in $Text, or $null. With $Label, the member MUST be that
# string, stand right after $After and right before `ttl_seconds`; with $Label '', there MUST be no such member, not even a
# null one.
function Get-LbMemberProblem {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Label, [string]$After = 'size', [Parameter(Mandatory)][string]$What)
  $names = Get-LbNames -Text $Text -Id $Id
  if ($null -eq $names) { return "$What does not hold the lease" }
  $at = [Array]::IndexOf([string[]]$names, 'label')
  if (-not $Label) {
    if ($at -ge 0) { return "$What carries a label member, which only a lease made with --label has" }
    return $null
  }
  if ($at -lt 0) { return "$What has no label member" }
  if ($at -ne [Array]::IndexOf([string[]]$names, $After) + 1) { return "$What's label member does not stand right after $After" }
  if ($at -ne [Array]::IndexOf([string[]]$names, 'ttl_seconds') - 1) { return "$What's label member does not stand right before ttl_seconds" }
  $doc = ConvertFrom-CcJson $Text
  $lease = if ($doc.ContainsKey('leases')) { @($doc['leases'] | Where-Object { $_['id'] -ceq $Id })[0] } else { $doc }
  if ($lease['label'] -isnot [string] -or -not [string]::Equals($lease['label'], $Label, [StringComparison]::Ordinal)) { return "$What's label is '$($lease['label'])', not '$Label'" }
  return $null
}

# The problem with the stored record's `label` member, as Get-LbMemberProblem says it, or that the state file is not valid.
function Get-LbRecordProblem {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Label, [string]$After = 'size')
  $path = Get-CcStatePath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 'There is no lease state file' }
  $m = Get-LbMemberProblem -Text ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))) -Id $Id -Label $Label -After $After -What 'The record'
  if ($m) { return $m }
  if (-not (Test-CcStateFile $Lab)) { return 'The lease state file does not validate against its schema' }
  return $null
}

# The problems with the label in the two places a run that printed a lease document has it: the document and the record.
function Get-LbBothProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [AllowEmptyString()][string]$Label, [string]$After = 'size')
  $p = New-LbProblems
  if ($Run.Json -isnot [hashtable] -or -not $Run.Json.ContainsKey('id')) { $p.Add('The run printed no lease document'); return , $p }
  $id = [string]$Run.Json['id']
  $m = Get-LbMemberProblem -Text $Run.Stdout -Id $id -Label $Label -After $After -What 'The document'
  if ($m) { $p.Add($m) }
  $m = Get-LbRecordProblem -Lab $Lab -Id $id -Label $Label -After $After
  if ($m) { $p.Add($m) }
  return , $p
}

# --- The first home ------------------------------------------------------------------------------------------------

# Runs `agentspace lease <Arguments>` in the first home, with the check's stand-in for a provisioning run and no LOCALSWIM_*
# variable. -Whole runs a line that does not start with `lease`.
function Invoke-LbLease {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments, [switch]$Whole)
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:LbStandIn.Path }
  foreach ($n in $script:LbLocalswimNames) { $e[$n] = $null }
  $line = if ($Whole) { $Arguments } else { @('lease') + $Arguments }
  Invoke-AgentspaceCli -ConformanceHome $script:LbLab -Arguments $line -Environment $e
}

# A line that MUST fail with $Code and $Field ('' for none), and MUST print exactly the one error document, with $Message.
# The document is compared byte for byte, but for a message that is not ASCII, which is compared as the document's reader
# gets it, since how a JSON writer spells such a character is not the contract's.
function Test-LbError {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [string]$Code = 'usage', [string]$Field = '', [string]$Message = '', [switch]$Whole)
  $r = Invoke-LbLease -Arguments $Arguments -Whole:$Whole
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
# prints it, each with the label $Label ('' for none) right after $After. $script:LbRun is the run.
function Get-LbTakenProblems {
  param([Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Extra, [AllowEmptyString()][string]$Label, [string]$After = 'size', [string]$Platform = 'linux/arm64', [string]$Size = 'm')
  $r = Invoke-LbLease -Arguments (Add-ConformanceNamed -Line (@('create', '--project', 'lbcase') + $Extra) -Platform $Platform -Size $Size)
  $script:LbRun = $r
  $p = Get-LpUnsatProblems -Run $r -Project 'lbcase' -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage 'lbcase' $Platform)) -Platform $Platform -Size $Size
  foreach ($x in (Get-LbBothProblems -Lab $script:LbLab -Run $r -Label $Label -After $After)) { $p.Add($x) }
  if ($r.Json -isnot [hashtable] -or -not $r.Json.ContainsKey('id')) { return , $p }
  $id = [string]$r.Json['id']
  $l = Invoke-LbLease -Arguments @('list', '--project', 'lbcase')
  foreach ($x in (Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json')) { $p.Add("list: $x") }
  $m = Get-LbMemberProblem -Text $l.Stdout -Id $id -Label $Label -After $After -What 'The listed document'
  if ($m) { $p.Add($m) }
  elseif ((ConvertTo-CcCanonical (@($l.Json['leases'] | Where-Object { $_['id'] -ceq $id })[0])) -cne (ConvertTo-CcCanonical $r.Json)) { $p.Add('list prints another document than create did') }
  return , $p
}

# The problems with a run that MUST have printed the lease $Id in $State, with the label in its document and its record.
function Get-LbLeaseProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$Label, [string]$Id = '')
  $p = New-LbProblems
  foreach ($x in (Get-ConformanceSuccessProblems -Run $Run)) { $p.Add($x) }
  if ($Run.Json -is [hashtable]) {
    if ($Run.Json['state'] -cne $State) { $p.Add("The state is '$($Run.Json['state'])', not $State") }
    if ($Id -and $Run.Json['id'] -cne $Id) { $p.Add('The document is another lease''s') }
  }
  foreach ($x in (Get-LbBothProblems -Lab $script:LbLab -Run $Run -Label $Label)) { $p.Add($x) }
  return , $p
}

# A lease made by `create --project <Project>` in the first home: the run, and its ID, '' when it is not in $State.
function New-LbLease {
  param([Parameter(Mandatory)][string]$Project, [string[]]$Extra = @(), [string]$State = 'ready')
  $r = Invoke-LbLease -Arguments (Add-ConformanceNamed -Line (@('create', '--project', $Project) + $Extra))
  $ok = [bool]((Test-CcSuccess $r) -and $r.Json -is [hashtable] -and $r.Json['state'] -ceq $State)
  [pscustomobject]@{ Run = $r; Id = $(if ($ok) { [string]$r.Json['id'] } else { '' }) }
}

# Runs one command on a lease New-LbLease made and reports it: the lease in $State, its label kept. With -Same the document
# MUST also be the one `create` printed.
function Test-LbKept {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)]$Lease, [Parameter(Mandatory)][string]$Verb, [string[]]$Extra = @(), [Parameter(Mandatory)][string]$State, [AllowEmptyString()][string]$Label, [switch]$Same)
  $p = New-LbProblems
  if (-not $Lease.Id) { $p.Add("There was no lease to $($Verb): $(Format-CcRun $Lease.Run)") }
  else {
    $r = Invoke-LbLease -Arguments (@($Verb, $Lease.Id) + $Extra)
    foreach ($x in (Get-LbLeaseProblems -Run $r -State $State -Label $Label -Id $Lease.Id)) { $p.Add($x) }
    if ($Same -and $r.Json -is [hashtable] -and (ConvertTo-CcCanonical $r.Json) -cne (ConvertTo-CcCanonical $Lease.Run.Json)) { $p.Add("$Verb printed another document than create did") }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# --- A host and its name -------------------------------------------------------------------------------------------

# The project's host on $Platform, `ready` at the type of $Size, the leases given, and the harness's holder lease when none of them
# is a live `ready` one of that host, so that a create there is `ready` (D153 F1). The holder lease has no label.
function Set-LbHost {
  param([Parameter(Mandatory)]$Lab, [string]$Platform = 'linux/arm64', [string]$Size = 'm', [object[]]$Leases = @())
  [void](Set-LpHosts -Lab $Lab -Records @((New-LpHostRecord -Project $script:LbProject -Platform $Platform -InstanceType $script:LpPlatform[$Platform].Type[$Size])))
  if ($Leases.Count -gt 0) { Set-LpLeases -Lab $Lab -Records $Leases }
  [void](Add-ConformanceHolderLease -ConformanceHome $Lab -Project $script:LbProject -Platform $Platform)
}

# The project list with the project's one entry, whose platforms are those given, in their order, or none, which is linux/arm64
# alone.
function Set-LbList {
  param([Parameter(Mandatory)]$Lab, [string[]]$Platforms = @())
  # A caller's empty list can arrive as one $null, which is no platform.
  $items = @($Platforms | Where-Object { $_ } | ForEach-Object { @{ platform = $_; approved = '2026-11-20' } })
  if ($items.Count -gt 0) { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $script:LbProject -Platforms $items)) }
  else { Set-LpProjects -Lab $Lab -Entries @((New-LpProjectEntry -Name $script:LbProject)) }
}

# A stored lease with a label, in state.md's order: New-LpLeaseRecord's, with `label` right before `ttl_seconds`. A `ready` one is
# live for an hour unless -ExpiresIn says otherwise, and an `unsatisfiable` one has its reason.
function New-LbRecord {
  param([Parameter(Mandatory)][string]$State, [Parameter(Mandatory)][string]$Label, [string]$Project = $script:LbProject, [string]$Platform = 'linux/arm64', [int]$CreatedAgo = 60, [int]$ExpiresIn = 3600, [string]$CreatedAt = '', [string]$Size = '')
  $splat = @{ State = $State; Project = $Project; Platform = $Platform; CreatedAgo = $CreatedAgo; Size = $Size }
  if ($State -cin 'ready', 'released') { $splat['ExpiresAt'] = Get-LpTime $ExpiresIn }
  if ($State -ceq 'released') { $splat['ReleasedAt'] = Get-LpTime -30 }
  $r = New-LpLeaseRecord @splat
  if ($CreatedAt) { $r['created_at'] = $CreatedAt }
  if ($State -ceq 'unsatisfiable') { $r['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' }) }
  $out = [ordered]@{}
  foreach ($k in @($r.Keys)) {
    if ($k -ceq 'ttl_seconds') { $out['label'] = $Label }
    $out[$k] = $r[$k]
  }
  return $out
}

# Runs a create that MUST be `ready` with an AWS stand-in of its own, and returns its problems: the lease and its record as every
# ready create has them, with the label $Stored ('' for none); one record more, with every other one as it was; and exactly two AWS
# calls, the sign-in check's and the one that names the host by $Name (a label) or, with none, by $Number (0 for no `Name`).
function Get-LbNamedProblems {
  param(
    [Parameter(Mandatory)]$Lab, [string[]]$Extra = @(), [AllowEmptyString()][string]$Stored = '', [AllowEmptyString()][string]$Name = '',
    [int]$Number = 1, [string]$Platform = 'linux/arm64', [string]$Size = 'm'
  )
  $standIn = New-PvStandIn -Lab $Lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $Lab -Name 'lb'
  $before = Get-LpSnapshot $Lab
  $run = Invoke-LpCreate -Lab $Lab -Project $script:LbProject -Extra (@('--platform', $Platform, '--size', $Size) + $Extra) -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
  $p = Get-LpReadyProblems -Lab $Lab -Run $run -Project $script:LbProject -Platform $Platform -Size $Size
  foreach ($x in (Get-LbBothProblems -Lab $Lab -Run $run -Label $Stored)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $Lab) -NewRecords 1 -NewFiles 1)) { $p.Add($x) }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  $want = @($script:LbCheck, (Get-CnCallLine -InstanceId $script:ConformanceInstanceId -Project $script:LbProject -Platform $Platform -Number $Number -Label $Name))
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $Lab -Name 'lb'
  if ($calls.Count -ne $want.Count) { $p.Add("The AWS stand-in was started $($calls.Count) time(s), not $($want.Count)") }
  for ($i = 0; $i -lt [Math]::Min($calls.Count, $want.Count); $i++) {
    if ($calls[$i] -cne $want[$i]) { $p.Add("Call $($i + 1) is not '$($want[$i])': it is '$($calls[$i])'") }
  }
  return , $p
}

# The next result's ID, LB1 and up, in the order the results are printed.
$script:LbNext = 0
function Get-LbId { $script:LbNext++; "LB$($script:LbNext)" }

# ===== The first home: the lines that need no host, then the leases of two projects that have one =====

$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A renew and a touch of a ready lease make one ssh connection (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  $script:LbLab = $lab
  $script:LbStandIn = New-PvStandIn -Lab $lab -Name 'label'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)
  # A plan of one turn of one story with one subagent, which is 2 agents at once and so size s.
  $planText = '{"name":"lb-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  if (-not (Test-ConformanceSchema -Json $planText -Schema 'plan.input.schema.json')) { throw 'The case wrote a plan that does not validate against its schema.' }
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $work 'ok.json')), $planText, [Text.UTF8Encoding]::new($false))

  # lbcase has no host and is listed for linux/amd64 alone: agentspace knows it, and it is approved for no other platform.
  # lbready has a ready host, held below once its leases are made ready, and lbpend one that no lease holds, which answers pending.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'lbcase'
  [void](Set-LpHosts -Lab $lab -Records @(
      (New-LpHostRecord -Project 'lbready' -InstanceType $script:LpPlatform['linux/arm64'].Type['m']),
      (New-LpHostRecord -Project 'lbpend' -InstanceType $script:LpPlatform['linux/arm64'].Type['m'])))

  $W = @('create', '--project', 'lbcase')
  $leaseId = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $board = '0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f'
  $none = '(no plant: no lb plant changes what this line is refused for)'

  # ===== Errors, which make no record. They come first, so that the state file shows none of them made one. =====

  foreach ($c in @(
      @{ Line = @('--label'); M = $needsValue; Say = 'the flag stands last, with no value' }
      @{ Line = @('--label', '--wait'); M = $needsValue; Say = 'the next argument starts with --, so the flag has no value' }
      @{ Line = @('--label='); M = $emptyValue; Say = 'the value is empty' }
      @{ Line = @('--label', ''); M = $emptyValue; Say = 'the value is empty, given as an argument of its own' }
      @{ Line = @('--label', '0553', '--label', '0553'); M = $givenTwice; Say = 'the flag is given twice, though both say the same' }
      @{ Line = @('--label', 'architect', '--LABEL=0553'); M = $givenTwice; Say = 'the flag is given twice, whatever its case' }
      @{ Line = @('--label', '#', '--label', 'architect'); M = $givenTwice; Say = 'the flag is given twice, which is reported before any value is read' })) {
    Test-LbError "$(Get-LbId) ($usage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)): $($c.Say): a usage error on field label, exit 2, byte for byte $none" ($W + $c.Line) -Field label -Message $c.M
  }
  foreach ($c in @(
      @{ Line = @('get', $leaseId); Sub = 'get' }
      @{ Line = @('renew', $leaseId); Sub = 'renew' }
      @{ Line = @('release', $leaseId); Sub = 'release' }
      @{ Line = @('touch', $leaseId); Sub = 'touch' }
      @{ Line = @('list'); Sub = 'list' })) {
    Test-LbError "$(Get-LbId) ($usage): agentspace lease $($c.Sub) --label 0553 is an unknown option, a usage error with no field, exit 2, byte for byte $none" ($c.Line + @('--label', '0553')) `
      -Message "Unknown option '--label' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-LbError "$(Get-LbId) ($usage): agentspace project create --label 0553 is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--label', '0553') -Whole `
    -Message "Unknown option '--label' for agentspace project create. Run 'agentspace project create --help'."
  Test-LbError "$(Get-LbId) ($usage): create --label # --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--label', '#', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $help"
  # --label ends no pair and is no partner: a flag that waits for one still waits.
  foreach ($c in @(
      @{ Line = @('--label', 'architect', '--board', $board); M = $boardNeedsEpic; F = 'epic' }
      @{ Line = @('--label', 'architect', '--epic', '12'); M = $epicNeedsBoard; F = 'board' }
      @{ Line = @('--label', 'architect', '--turn', 'T1'); M = $turnNeedsPlan; F = 'turn' })) {
    Test-LbError "$(Get-LbId) ($usage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)) is refused for the partner that is missing, on field $($c.F), and never for the label $none" ($W + $c.Line) -Field $c.F -Message $c.M
  }

  # Values that are no label, each quoted as given. A name says a character that is not ASCII by its number.
  $letters = '(plant lb5-hash-letters-taken)'
  foreach ($c in @(
      @{ V = '#'; Why = 'a # with no number' }
      @{ V = '# 5'; Why = 'a space after the #' }
      @{ V = '##5'; Why = 'two of them' }
      @{ V = '5#'; Why = 'a # after the number' }
      @{ V = '1234567'; Why = 'seven digits' }
      @{ V = '#1234567'; Why = 'seven digits after the #' }
      @{ V = '0000005'; Why = 'seven digits, though the number is small' }
      @{ V = '#abc'; Why = 'letters after the #'; Plant = $letters }
      @{ V = ' #abc '; Why = 'the same with spaces, quoted as given and not trimmed'; Plant = $letters }
      @{ V = '5a'; Why = 'a letter after a digit' }
      @{ V = '0x5'; Why = 'a number in another base' }
      @{ V = '+5'; Why = 'a sign' }
      @{ V = '5.0'; Why = 'a point in a number' }
      @{ V = '-x'; Why = 'a - first, taken as the flag''s value and refused' }
      @{ V = '_x'; Why = 'an _ first' }
      @{ V = '.x'; Why = 'a . first' }
      @{ V = 'a b'; Why = 'a space inside' }
      @{ V = 'a,b'; Why = 'a comma' }
      @{ V = 'a=b'; Why = 'an equals sign' }
      @{ V = "a'b"; Why = 'a single quote' }
      @{ V = 'a"b'; Why = 'a double quote' }
      @{ V = 'a/b'; Why = 'a slash' }
      @{ V = 'a#5'; Why = 'a # inside a keyword' }
      @{ V = 'a' + ('b' * 40); Why = '41 characters, one more than a keyword may have' }
      @{ V = "a`tb"; Q = 'a\u0009b'; Why = 'a tab inside, written as an escape' }
      @{ V = "a`nb"; Q = 'a\u000ab'; Why = 'a line feed inside, written as an escape' }
      @{ V = "caf$([char]0xE9)"; Shown = 'caf<U+00E9>'; Why = 'a last letter that is not ASCII' }
      @{ V = "$([char]0xE9)tude"; Shown = '<U+00E9>tude'; Why = 'a first letter that is not ASCII' }
      @{ V = [string][char]0x0665; Shown = '<U+0665>'; Why = 'a digit that is not ASCII' }
      @{ V = "$([char]0xFEFF)0553"; Shown = '<U+FEFF>0553'; Why = 'a byte order mark, which is no whitespace and is not trimmed' })) {
    $quoted = if ($c.ContainsKey('Q')) { $c.Q } else { $c.V }
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.V }
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-LbError "$(Get-LbId) ($label): $(Format-ConformanceLine (@('lease') + $W + @('--label', $shown))) is invalid_value on field label, exit 2, with the one message: $($c.Why) $plant" ($W + @('--label', $c.V)) -Code invalid_value -Field label -Message (Get-LbNotLabelMessage $quoted)
  }

  # The order: the label is read after the GPU and the class, and before the TTL.
  foreach ($c in @(
      @{ Line = @('create', '--label', '#', '--project', 'a_b'); F = 'project'; Say = 'reports the project, which is read first' }
      @{ Line = ($W + @('--label', '#', '--size', 'toolarge9')); F = 'size'; Say = 'reports the size, which is read before the label' }
      @{ Line = ($W + @('--label', '#', '--gpu', 'a100')); F = 'gpu'; Say = 'reports the GPU, which is read before the label' }
      @{ Line = ($W + @('--label', '#', '--class', 'x')); F = 'class'; Say = 'reports the class, which is read before the label' }
      @{ Line = ($W + @('--ttl', '8', '--label', '#')); F = 'label'; Say = 'reports the label, which is read before the TTL' }
      @{ Line = ($W + @('--label', '0553', '--ttl', '8')); F = 'ttl'; Say = 'reports the TTL, a good label passing'; Plant = '(plant lb4-digits-refused)' })) {
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-LbError "$(Get-LbId) (lease-api.md#exit-codes-and-errors): $(Format-ConformanceLine (@('lease') + $c.Line)) $($c.Say), whatever the order on the line $plant" $c.Line -Code invalid_value -Field $c.F
  }

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$(Get-LbId) ($state): None of the usage errors and bad values above made a lease record (plant lb5-hash-letters-taken)" {
    if ($recorded -cne 'absent') { return 'There is a lease state file after lines that were all refused' }
    $true
  }

  # ===== Every accepted form =====

  $inBoth = 'lb6-not-in-document, lb7-not-in-record'
  foreach ($c in @(
      @{ V = '5'; L = '#0005'; Plant = "lb1-ticket-not-padded, lb4-digits-refused, $inBoth" }
      @{ V = '#5'; L = '#0005'; Plant = "lb1-ticket-not-padded, $inBoth" }
      @{ V = '0005'; L = '#0005'; Plant = "lb4-digits-refused, $inBoth" }
      @{ V = '#0005'; L = '#0005'; Plant = $inBoth }
      @{ V = '000005'; L = '#0005'; Plant = "lb2-zeros-kept, lb4-digits-refused, $inBoth" }
      @{ V = '#000005'; L = '#0005'; Plant = "lb2-zeros-kept, $inBoth" }
      @{ V = '0553'; L = '#0553'; Plant = "lb4-digits-refused, $inBoth" }
      @{ V = '#0553'; L = '#0553'; Plant = $inBoth }
      @{ V = "`t#0553 "; L = '#0553'; Plant = $inBoth }
      @{ V = '12345'; L = '#12345'; Plant = "lb4-digits-refused, $inBoth" }
      @{ V = '012345'; L = '#12345'; Plant = "lb2-zeros-kept, lb4-digits-refused, $inBoth" }
      @{ V = '#999999'; L = '#999999'; Plant = $inBoth }
      @{ V = '0'; L = '#0000'; Plant = "lb1-ticket-not-padded, lb4-digits-refused, $inBoth" })) {
    $id = Get-LbId
    $p = Get-LbTakenProblems -Extra @('--label', $c.V) -Label $c.L
    Complete-ConformanceCheck -Name "$id ($label; $fields): $(Format-ConformanceLine (@('lease') + $W + @('--label', $c.V))) is the ticket $($c.L), in the document create prints, the record and the list, right after size and right before ttl_seconds (plants $($c.Plant))" -Problems $p
  }
  # 40 characters, the most a keyword may have.
  $longest = 'A' + ('9' * 39)
  foreach ($c in @(
      @{ Flag = @('--label', 'security_test'); L = 'security_test'; Plant = $inBoth }
      @{ Flag = @('--label', 'Security_Test'); L = 'Security_Test'; Plant = "lb3-keyword-lowercased, $inBoth" }
      @{ Flag = @('--label', 'a'); L = 'a'; Plant = $inBoth }
      @{ Flag = @('--label', 'Z'); L = 'Z'; Plant = "lb3-keyword-lowercased, $inBoth" }
      @{ Flag = @('--label', 'v1.15-T02'); L = 'v1.15-T02'; Plant = "lb3-keyword-lowercased, $inBoth" }
      @{ Flag = @('--label', 'a.-_'); L = 'a.-_'; Plant = $inBoth }
      @{ Flag = @('--label', $longest); L = $longest; Plant = "lb3-keyword-lowercased, $inBoth" }
      @{ Flag = @('--label', "$([char]0x3000)architect`t"); L = 'architect'; Shown = @('--label', '<U+3000>architect\t'); Plant = $inBoth }
      @{ Flag = @('--LABEL=architect'); L = 'architect'; Plant = $inBoth })) {
    $id = Get-LbId
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.Flag }
    $p = Get-LbTakenProblems -Extra $c.Flag -Label $c.L
    Complete-ConformanceCheck -Name "$id ($label; $fields): $(Format-ConformanceLine (@('lease') + $W + $shown)) is the keyword $($c.L), its case kept, in the document create prints, the record and the list, right after size and right before ttl_seconds (plants $($c.Plant))" -Problems $p
  }

  # ===== Beside the other flags =====

  foreach ($c in @(
      @{ Flag = @('--resident', '--label', 'architect'); L = 'architect'; Splat = @{ After = 'resident'; Size = 'xs' } }
      # A plan's lease holds memory_gib after sized_for (#0608; D217 M4), so the label stands after that.
      @{ Flag = @('--label', '#0553', '--plan', 'ok.json'); L = '#0553'; Splat = @{ After = 'memory_gib'; Size = 's' } }
      @{ Flag = @('--platform', 'windows/amd64', '--gpu', 'l4', '--label', '#0553'); L = '#0553'; Splat = @{ After = 'gpu'; Size = 'xl'; Platform = 'windows/amd64' } }
      @{ Flag = @('--platform', 'windows/amd64', '--label', '#0553', '--class', 'm'); L = '#0553'; Splat = @{ After = 'class'; Size = 'xl'; Platform = 'windows/amd64' } }
      @{ Flag = @('--size', 'l', '--label', '#0553'); L = '#0553'; Splat = @{ After = 'size'; Size = 'l' } }
      @{ Flag = @('--label', '#0553', '--profile', 'agent-linux', '--ttl', '2h'); L = '#0553'; Splat = @{ After = 'size' } })) {
    $id = Get-LbId
    $splat = $c.Splat
    $p = Get-LbTakenProblems -Extra $c.Flag -Label $c.L @splat
    Complete-ConformanceCheck -Name "$id ($create; $fields): $(Format-ConformanceLine (@('lease') + $W + $c.Flag)) takes both, with label right after $($splat.After) and right before ttl_seconds, in the document, the record and the list (plants $inBoth)" -Problems $p
  }
  $id = Get-LbId
  $p = Get-LbTakenProblems -Extra @() -Label ''
  Complete-ConformanceCheck -Name "$id ($fields; $state): A create with no --label has no label member, not even null, in the document, the record or the list (no plant: no lb plant writes a member that was not asked for)" -Problems $p

  # ===== The help =====

  $id = Get-LbId
  $r = Invoke-LbLease -Arguments @('create', '--help')
  $rows = @(
    "  --label <text>        What the lease is for, which its host's name in the console shows:"
    '                        a ticket, as in 0553, kept as #0553, alone or with a word behind'
    '                        it, as in 0553-tests, or a keyword of up to 40 letters, digits,'
    "                        '.', '_' and '-' that starts with a letter, as in security_test."
    '                        Unquoted, a shell reads #0553 as a comment.'
  )
  $p = New-LbProblems
  if ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  $said = [string]$r.Stdout
  if ([regex]::Matches($said, '(?m)^  --label ').Count -ne 1) { $p.Add('The help does not have one row for --label') }
  if (-not $said.Contains("`n" + ($rows -join "`n") + "`n  --ttl <duration> ")) { $p.Add('The rows of --label are not the five of the spec, right before --ttl''s') }
  Complete-ConformanceCheck -Name "$id ($create, Help): create --help says what a label is, in five rows right before --ttl's (plant lb9-help-no-label)" -Problems $p

  # ===== Pending and ready leases, through every command: they need the throwaway CA =====

  $keep = "(plants $inBoth)"
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create`: What get, list, renew, touch and release do with the label of a pending or ready lease" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    $pend = New-LbLease -Project 'lbpend' -Extra @('--label', 'security_test') -State 'pending'
    Complete-ConformanceCheck -Name "$(Get-LbId) ($create): A pending lease made with --label security_test holds label in its document and its record $keep" -Problems (Get-LbLeaseProblems -Run $pend.Run -State pending -Label 'security_test')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-get): get of that pending lease prints the document create printed, label included $keep" $pend get -State pending -Label 'security_test' -Same
    $id = Get-LbId
    $l = Invoke-LbLease -Arguments @('list', '--project', 'lbpend')
    $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
    if (-not $pend.Id) { $p.Add('There was no pending lease to list') }
    else { $m = Get-LbMemberProblem -Text $l.Stdout -Id $pend.Id -Label 'security_test' -What 'The listed document'; if ($m) { $p.Add($m) } }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-list): list prints that pending lease with label right after size and right before ttl_seconds $keep" -Problems $p
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-release): release of that pending lease keeps label, in the released document and the record $keep" $pend release -State released -Label 'security_test'

    # The holder lease holds lbready's host, so that each create there is ready and starts no run (D153 F1). One lease for each command
    # that keeps the member, so that a command that drops it fails its own case alone.
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'lbready')
    $read = New-LbLease -Project 'lbready' -Extra @('--label', '#0553')
    Complete-ConformanceCheck -Name "$(Get-LbId) ($create): A ready lease made with --label #0553 holds label in its document and its record $keep" -Problems (Get-LbLeaseProblems -Run $read.Run -State ready -Label '#0553')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-get): get of that ready lease prints the document create printed, label included $keep" $read get -State ready -Label '#0553' -Same
    $plain = New-LbLease -Project 'lbready'
    $id = Get-LbId
    $l = Invoke-LbLease -Arguments @('list', '--project', 'lbready')
    $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
    if (-not ($read.Id -and $plain.Id)) { $p.Add('A lease the case made is missing') }
    else {
      foreach ($c in @(@{ Id = $read.Id; Label = '#0553' }, @{ Id = $plain.Id; Label = '' })) {
        $m = Get-LbMemberProblem -Text $l.Stdout -Id $c.Id -Label $c.Label -What 'A listed document'
        if ($m) { $p.Add($m) }
      }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-list): list prints label for the ready lease that has one, and none for one made beside it with no --label $keep" -Problems $p
    $id = Get-LbId
    $p = New-LbProblems
    if (-not ($read.Id -and (Set-ConformanceRecordMember -ConformanceHome $lab -Id $read.Id -Member 'expires_at' -Value '2020-01-01T00:00:00Z'))) { $p.Add('There was no ready lease to make expired') }
    else {
      $r = Invoke-LbLease -Arguments @('get', $read.Id)
      foreach ($x in (Get-LbLeaseProblems -Run $r -State expired -Label '#0553' -Id $read.Id)) { $p.Add($x) }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-get): get of that lease once it has expired prints state expired with its label $keep" -Problems $p

    $lease = New-LbLease -Project 'lbready' -Extra @('--label', '#0553')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-renew): renew --ttl 2h keeps label, in its document and the record (plants $inBoth, lb8-renew-drops)" $lease renew -Extra @('--ttl', '2h') -State ready -Label '#0553'
    $lease = New-LbLease -Project 'lbready' -Extra @('--label', '#0553')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-touch): touch keeps label, in its document and the record $keep" $lease touch -State ready -Label '#0553'
    $lease = New-LbLease -Project 'lbready' -Extra @('--label', '#0553')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-release): release of a ready lease keeps label, in the released document and the record $keep" $lease release -State released -Label '#0553'
    $id = Get-LbId
    $p = New-LbProblems
    if (-not $plain.Id) { $p.Add('There was no ready lease with no label') }
    else {
      foreach ($c in @(@{ Sub = 'renew'; State = 'ready' }, @{ Sub = 'touch'; State = 'ready' }, @{ Sub = 'release'; State = 'released' })) {
        $r = Invoke-LbLease -Arguments @($c.Sub, $plain.Id)
        foreach ($x in (Get-LbLeaseProblems -Run $r -State $c.State -Label '' -Id $plain.Id)) { $p.Add("$($c.Sub): $x") }
      }
    }
    Complete-ConformanceCheck -Name "$id ($fields; $state): renew, touch and release of a lease with no label add no label member, not even null (no plant: no lb plant writes a member that was not asked for)" -Problems $p
  }
} catch {
  Write-ConformanceResult -Name 'test-label.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

# ===== Records written before the member existed =====

$script:LbNext = 97
Use-PvLab -NoCa -Name "LB97 ($state): Beside four stored leases with no label, one of each stored state, list prints each with no label member, and a create with --label adds its own record, with its label, and leaves the four as they were (plants lb6-not-in-document, lb7-not-in-record)" -Body {
  param($lab)
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'lbcase'
  $refused = New-LpLeaseRecord -State unsatisfiable -Project $script:LbProject -CreatedAgo 300
  $refused['reasons'] = @([ordered]@{ code = 'no_capacity'; message = 'No capacity.' })
  $old = @(
    $refused
    (New-LpLeaseRecord -State released -Project $script:LbProject -CreatedAgo 240 -ExpiresAt (Get-LpTime 3360) -ReleasedAt (Get-LpTime -120))
    (New-LpLeaseRecord -State ready -Project $script:LbProject -CreatedAgo 180 -ExpiresAt (Get-LpTime 3420))
    (New-LpLeaseRecord -State pending -Project $script:LbProject -CreatedAgo 120)
  )
  Set-LpLeases -Lab $lab -Records $old
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $before = Get-LpSnapshot $lab
  $l = Invoke-PvLease -Lab $lab -Arguments @('list', '--project', $script:LbProject) -StandIn $standIn
  $p = Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json'
  foreach ($r in $old) {
    $m = Get-LbMemberProblem -Text $l.Stdout -Id $r['id'] -Label '' -What "The listed $($r['state']) lease"
    if ($m) { $p.Add($m) }
  }
  $run = Invoke-LpCreate -Lab $lab -Project 'lbcase' -Extra @('--label', '#0553', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
  foreach ($x in (Get-LpUnsatProblems -Run $run -Project 'lbcase' -Codes @('no_capacity') -Messages @((Get-LpNotApprovedMessage 'lbcase' 'linux/arm64')) -Platform 'linux/arm64' -Size 'm')) { $p.Add($x) }
  foreach ($x in (Get-LbBothProblems -Lab $lab -Run $run -Label '#0553')) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1)) { $p.Add($x) }
  return , $p
}

# ===== What a ready create calls its host =====

# Each case has a home of its own, with a host the create finds held. `Name` is the label that MUST name it, '' for the number 001.
# While a project has a pending lease that a run would place, every new one is pending too and names nothing (driver.md, "On a `ready`
# host", row 1). So the pending lease here is at a size that no run places, which only a hand edit makes; one of a size that has a
# type is the operator lane's.
foreach ($arm in @(
    @{ Say = 'A ready create with --label #0553 names its host by that ticket, and not by the number the project list gives'
      Extra = @('--label', '#0553'); Stored = '#0553'; Name = '#0553'; Plant = "plants $inBoth, lb16-number-over-label" }
    @{ Say = 'A ready create with --label Security_Test names its host by that keyword, as typed'
      Extra = @('--label', 'Security_Test'); Stored = 'Security_Test'; Name = 'Security_Test'; Plant = "plants lb3-keyword-lowercased, $inBoth, lb16-number-over-label" }
    @{ Say = 'A ready create with no --label, on a host none of whose leases has one, names it by its number'
      Plant = 'no plant: a control, since every lb plant that changes a name needs a label' }
    @{ Say = 'A ready create with no --label, on a host that an older ready lease with one holds, names it by that lease''s label'
      Leases = { @((New-LbRecord -State ready -Label 'architect')) }; Name = 'architect'; Plant = 'plant lb16-number-over-label' }
    @{ Say = 'A ready create with --label #0553, on a host that an older ready lease with a label holds, names it by its own'
      Leases = { @((New-LbRecord -State ready -Label 'architect')) }; Extra = @('--label', '#0553'); Stored = '#0553'; Name = '#0553'; Plant = "plants $inBoth, lb10-oldest-label, lb16-number-over-label" }
    @{ Say = 'Of two older ready leases with labels, the one made last names the host, though it stands first in the lease state file'
      Leases = { @((New-LbRecord -State ready -Label 'newer' -CreatedAgo 60), (New-LbRecord -State ready -Label 'older' -CreatedAgo 600)) }; Name = 'newer'; Plant = 'plants lb10-oldest-label, lb16-number-over-label' }
    @{ Say = 'Of two older ready leases with labels made in one second, the later in the lease state file names the host'
      Leases = { $at = Get-LpTime -60; @((New-LbRecord -State ready -Label 'first' -CreatedAt $at), (New-LbRecord -State ready -Label 'second' -CreatedAt $at)) }; Name = 'second'; Plant = 'plants lb10-oldest-label, lb16-number-over-label' }
    @{ Say = 'The label of a pending lease, one at a size that no run places, is not used: the host has its number'
      Leases = { @((New-LbRecord -State pending -Label 'architect' -Size 'xxl')) }; Plant = 'plant lb11-pending-label' }
    @{ Say = 'An expired lease''s label is not used: the host has its number'
      Leases = { @((New-LbRecord -State ready -Label 'architect' -CreatedAgo 7200 -ExpiresIn -3600)) }; Plant = 'plant lb12-expired-label' }
    @{ Say = 'A released lease''s label is not used, though its expires_at is still to come: the host has its number'
      Leases = { @((New-LbRecord -State released -Label 'architect')) }; Plant = 'plant lb13-released-label' }
    @{ Say = 'An unsatisfiable lease''s label is not used: the host has its number'
      Leases = { @((New-LbRecord -State unsatisfiable -Label 'architect')) }; Plant = 'no plant: no lb plant takes the label of an unsatisfiable lease' }
    @{ Say = 'The label of the project''s ready lease on another platform is not used: the host has its number'
      Leases = { @((New-LbRecord -State ready -Label 'architect' -Platform 'linux/amd64')) }; Plant = 'plant lb14-other-platform-label' }
    @{ Say = 'The label of another project''s ready lease on the same platform is not used: the host has its number'
      Leases = { @((New-LbRecord -State ready -Label 'architect' -Project 'lbother')) }; Plant = 'plant lb15-other-project-label' }
    @{ Say = 'With no project list, a ready create with --label #0553 names its host by the ticket, a host with no number'
      NoList = $true; Number = 0; Extra = @('--label', '#0553'); Stored = '#0553'; Name = '#0553'; Plant = "plants $inBoth" }
    @{ Say = 'A ready create on windows/amd64 with --label architect names that host by the keyword'
      Platform = 'windows/amd64'; Size = 'xl'; Extra = @('--label', 'architect'); Stored = 'architect'; Name = 'architect'; Plant = "plants $inBoth, lb16-number-over-label" })) {
  $sub = @{ Platform = 'linux/arm64'; Size = 'm'; Extra = @(); Stored = ''; Name = ''; Number = 1; NoList = $false; Leases = { @() } }
  foreach ($k in @($arm.Keys)) { $sub[$k] = $arm[$k] }
  Use-PvLab -Name "$(Get-LbId) ($named): $($sub.Say) ($($sub.Plant))" -Body {
    param($lab)
    if (-not $sub.NoList) { Set-LbList -Lab $lab -Platforms @(if ($sub.Platform -cne 'linux/arm64') { $sub.Platform }) }
    Set-LbHost -Lab $lab -Platform $sub.Platform -Size $sub.Size -Leases @(& $sub.Leases)
    return , (Get-LbNamedProblems -Lab $lab -Extra $sub.Extra -Stored $sub.Stored -Name $sub.Name -Number $sub.Number -Platform $sub.Platform -Size $sub.Size)
  }
}

# ===== A ticket with a word behind it (from v1.20, #0664; D248) =====

$script:LbNext = 112
$lab = $null
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # As in the first home (D171 G4; D172 K7).
  $script:LbLab = $lab
  $script:LbStandIn = New-PvStandIn -Lab $lab -Name 'label'
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'lbcase'
  $W = @('create', '--project', 'lbcase')
  $none = '(no plant: no lb plant changes what this line is refused for)'
  $word = '(plant lb22-word-first-anything)'

  foreach ($c in @(
      @{ V = '5-'; Why = 'a - with no word behind it' }
      @{ V = '#5-'; Why = 'the same after a #' }
      @{ V = '5-1'; Why = 'a word that starts with a digit'; Plant = $word }
      @{ V = '5--a'; Why = 'a word that starts with a -'; Plant = $word }
      @{ V = '5-_a'; Why = 'a word that starts with an _'; Plant = $word }
      @{ V = '5-.a'; Why = 'a word that starts with a .'; Plant = $word }
      @{ V = '5 -a'; Why = 'a space before the -' }
      @{ V = '5- a'; Why = 'a space behind the -' }
      @{ V = '5-a b'; Why = 'a space inside the word' }
      @{ V = '5-a#'; Why = 'a # inside the word' }
      @{ V = '5-a/b'; Why = 'a slash inside the word' }
      @{ V = '5_a'; Why = 'an _ where the - stands' }
      @{ V = '5#-a'; Why = 'a # after the number' }
      @{ V = '#-a'; Why = 'a # with no number' }
      @{ V = '##5-a'; Why = 'two # before the number' }
      @{ V = '1234567-a'; Why = 'a ticket of seven digits' }
      @{ V = '#1234567-a'; Why = 'the same after a #' }
      @{ V = '5-' + ('b' * 41); Why = 'a word of 41 characters, one more than it may have' }
      @{ V = '-a'; Why = 'a - first, with no number before it' }
      @{ V = "5-caf$([char]0xE9)"; Shown = '5-caf<U+00E9>'; Why = 'a word with a letter that is not ASCII' }
      @{ V = "5-$([char]0xE9)"; Shown = '5-<U+00E9>'; Why = 'a word whose first letter is not ASCII' })) {
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.V }
    $plant = if ($c.ContainsKey('Plant')) { $c.Plant } else { $none }
    Test-LbError "$(Get-LbId) ($label): $(Format-ConformanceLine (@('lease') + $W + @('--label', $shown))) is invalid_value on field label, exit 2, with the one message: $($c.Why) $plant" ($W + @('--label', $c.V)) -Code invalid_value -Field label -Message (Get-LbNotLabelMessage $c.V)
  }
  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$(Get-LbId) ($state): None of the values with a word behind a ticket that were refused made a lease record (no plant: a label that lb22 lets through is refused by the state file's schema, so no record is made under it either)" {
    if ($recorded -cne 'absent') { return 'There is a lease state file after lines that were all refused' }
    $true
  }

  $inBoth = 'lb6-not-in-document, lb7-not-in-record'
  $drop = 'lb19-word-dropped'
  $longWord = 'a' + ('9' * 39)
  foreach ($c in @(
      @{ V = '0660-win-11'; L = '#0660-win-11'; Plant = "$drop, $inBoth" }
      @{ V = '#0660-win-11'; L = '#0660-win-11'; Plant = "$drop, $inBoth" }
      @{ V = '660-win-11'; L = '#0660-win-11'; Plant = "$drop, lb20-word-ticket-not-padded, $inBoth" }
      @{ V = '5-A'; L = '#0005-A'; Plant = "$drop, lb20-word-ticket-not-padded, lb21-word-lowercased, $inBoth" }
      @{ V = '12345-x'; L = '#12345-x'; Plant = "$drop, $inBoth" }
      @{ V = '000005-a'; L = '#0005-a'; Plant = "$drop, $inBoth" }
      @{ V = '012345-x'; L = '#12345-x'; Plant = "$drop, $inBoth" }
      @{ V = '0-a'; L = '#0000-a'; Plant = "$drop, lb20-word-ticket-not-padded, $inBoth" }
      @{ V = '#0660-Win_11.b-'; L = '#0660-Win_11.b-'; Plant = "$drop, lb21-word-lowercased, $inBoth" }
      @{ V = "#999999-$longWord"; L = "#999999-$longWord"; Plant = "$drop, $inBoth" }
      @{ V = "`t660-win-11 "; L = '#0660-win-11'; Plant = "$drop, lb20-word-ticket-not-padded, $inBoth"; Shown = '\t660-win-11 ' })) {
    $id = Get-LbId
    $shown = if ($c.ContainsKey('Shown')) { $c.Shown } else { $c.V }
    $p = Get-LbTakenProblems -Extra @('--label', $c.V) -Label $c.L
    Complete-ConformanceCheck -Name "$id ($label; $fields): $(Format-ConformanceLine (@('lease') + $W + @('--label', $shown))) is the ticket and word $($c.L), in the document create prints, the record and the list, right after size and right before ttl_seconds (plants $($c.Plant))" -Problems $p
  }
  $id = Get-LbId
  $p = Get-LbTakenProblems -Extra @('--LABEL=0660-arm-01a') -Label '#0660-arm-01a'
  Complete-ConformanceCheck -Name "$id ($label; $fields): $(Format-ConformanceLine (@('lease') + $W + @('--LABEL=0660-arm-01a'))) is the ticket and word #0660-arm-01a, the flag in any case and with = (plants $drop, $inBoth)" -Problems $p
  $id = Get-LbId
  $p = Get-LbTakenProblems -Extra @('--label', 'x-5') -Label 'x-5'
  Complete-ConformanceCheck -Name "$id ($label; $fields): $(Format-ConformanceLine (@('lease') + $W + @('--label', 'x-5'))) is the keyword x-5, which starts with a letter and so is no ticket (plants $inBoth)" -Problems $p

  $kept = "(plants $drop, $inBoth)"
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create`: What get, renew, touch and release do with a label of a ticket and a word" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    [void](Set-LpHosts -Lab $lab -Records @((New-LpHostRecord -Project 'lbready' -InstanceType $script:LpPlatform['linux/arm64'].Type['m'])))
    [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'lbready')
    $read = New-LbLease -Project 'lbready' -Extra @('--label', '0660-win-11')
    Complete-ConformanceCheck -Name "$(Get-LbId) ($create): A ready lease made with --label 0660-win-11 holds #0660-win-11 in its document and its record $kept" -Problems (Get-LbLeaseProblems -Run $read.Run -State ready -Label '#0660-win-11')
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-get): get of that lease reads the stored label back and prints the document create printed $kept" $read get -State ready -Label '#0660-win-11' -Same
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-renew): renew --ttl 2h keeps a label of a ticket and a word (plants $drop, $inBoth, lb8-renew-drops)" $read renew -Extra @('--ttl', '2h') -State ready -Label '#0660-win-11'
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-touch): touch keeps a label of a ticket and a word $kept" $read touch -State ready -Label '#0660-win-11'
    Test-LbKept "$(Get-LbId) (lease-api.md#agentspace-lease-release): release keeps a label of a ticket and a word $kept" $read release -State released -Label '#0660-win-11'
  }
} catch {
  Write-ConformanceResult -Name 'test-label.ps1: The check of a ticket and a word ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

$script:LbNext = 152
Use-PvLab -Name "LB153 ($named; D248): A ready create with --label 0660-arm-01a names its host by #0660-arm-01a, the ticket and its word, and not by the number (plants lb16-number-over-label, lb19-word-dropped, lb6-not-in-document, lb7-not-in-record)" -Body {
  param($lab)
  Set-LbList -Lab $lab
  Set-LbHost -Lab $lab
  return , (Get-LbNamedProblems -Lab $lab -Extra @('--label', '0660-arm-01a') -Stored '#0660-arm-01a' -Name '#0660-arm-01a')
}

Exit-ConformanceRun
