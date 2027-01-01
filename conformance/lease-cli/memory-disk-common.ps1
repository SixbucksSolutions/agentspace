#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Helpers shared by test-memory.ps1 and test-disk.ps1 (E1.16-T01-S06, #0606; D217, D219). A check dot-sources
# harness.ps1, lease-cli-common.ps1, lease-check-support.ps1, provision-standin.ps1 and lease-platform-common.ps1 first, and
# this file last. Every function here is prefixed Md, and none is named like a PowerShell alias (`md` is one, so none is
# named Md alone). It starts no program but through the harness.
#
# Every expectation is taken from the story's contract and docs/lease-api.md, never from a program's output:
# - `memory_gib` and `disks` stand right after the last of `size`, `sized_for`, `resident`, `gpu` and `class`, and before
#   `label` and `ttl_seconds`, `memory_gib` first; a lease made without one has no such member, not even null or [].
# - A disk a lease is made with has `name` and `gib` alone. A record of before v1.17 may hold `iops` and `mbps` after
#   them, in that order, and is printed with what it holds.
# - From v1.16's T02 (E1.16-T02-S01, #0608; D217 M1 to M4) the driver serves memory: a lease gets its size's vCPUs and
#   at least that memory, and `unsupported_memory` answers one past the most its size has, in three forms.
# - From #0609 (E1.16-T02-S02) a lease that asks for a disk has no reason of the disk's from place: it is `pending`, on a
#   host that is held or not, until a run has set each disk up.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. Every create here is given
# AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is given and makes no host, and every
# LOCALSWIM_* variable is removed from every run. Every write calls Assert-ConformancePath at the call, through the
# helpers of provision-standin.ps1.

$script:MdCreate = 'lease-api.md#agentspace-lease-create'
$script:MdUsage = 'lease-api.md#command-lines'
$script:MdFields = 'lease-api.md#fields'
$script:MdState = 'state.md#the-lease-state-file'
$script:MdHelp = "Run 'agentspace lease create --help'."
$script:MdLocalswimNames = @([Environment]::GetEnvironmentVariables().Keys | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'LOCALSWIM_*' })
$script:MdLab = $null
$script:MdStandIn = $null
$script:MdPrefix = 'MD'
$script:MdNext = 0
$script:MdSignIn = 'sts get-caller-identity --region us-east-2 --output json'

# The next result's ID, the file's prefix and 1 and up, in the order the results are printed.
function Get-MdId { $script:MdNext++; "$($script:MdPrefix)$($script:MdNext)" }

# --- The messages, byte for byte ----------------------------------------------------------------------------------------

# unsupported_memory's three forms (the story's pin P6), with the GPU's words when one is asked. Every figure is written out
# by the caller, never worked out here: $Most is the most GiB the size has, $Max the most any size has, at 4xl.
function Get-MdMemoryLarger {
  param([Parameter(Mandatory)][string]$Gib, [Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][int]$Most, [Parameter(Mandatory)][string]$Enough, [string]$Gpu = '')
  $has = if ($Gpu) { "size '$Size' has with GPU '$Gpu'" } else { "size '$Size' has" }
  $smallest = if ($Gpu) { 'The smallest size with that GPU that has it' } else { 'The smallest size that has it' }
  "Memory of $Gib GiB is more than $has, which is $Most GiB at most. $smallest is ${Enough}: ask for that size, or for less memory."
}
function Get-MdMemoryNone {
  param([Parameter(Mandatory)][string]$Gib, [Parameter(Mandatory)][string]$Size, [Parameter(Mandatory)][int]$Most, [Parameter(Mandatory)][int]$Max, [string]$Gpu = '')
  $has = if ($Gpu) { "size '$Size' has with GPU '$Gpu'" } else { "size '$Size' has" }
  $none = if ($Gpu) { 'No size with that GPU has it' } else { 'No size has it' }
  "Memory of $Gib GiB is more than $has, which is $Most GiB at most. ${none}: the most is $Max GiB, at size 4xl."
}
# For a size the platform, or the GPU, does not take, and memory that no size there has.
function Get-MdMemoryAny {
  param([Parameter(Mandatory)][string]$Gib, [Parameter(Mandatory)][int]$Max, [string]$Gpu = '')
  $any = if ($Gpu) { "any size has with GPU '$Gpu'" } else { 'any size has' }
  "Memory of $Gib GiB is more than ${any}: the most is $Max GiB, at size 4xl."
}
# The no_capacity message of a held host with the vCPUs of the size and less memory than the lease asks (pin P6).
function Get-MdMemoryHeld {
  param([Parameter(Mandatory)][string]$Gib, [Parameter(Mandatory)][string]$Size, [string]$Project = 'mdheld', [string]$Platform = 'linux/arm64')
  "No capacity can be found for project '$Project' at size '$Size' with $Gib GiB of memory: host '$(Get-ConformanceHostName $Platform)' is serving other leases with less memory. Release them, or ask for less memory."
}

# The `disks` array's JSON text, byte for byte, from one `name|gib` for each disk, in order. `name|gib|iops|mbps` is a
# record of before v1.17: an empty iops or mbps field, or a missing one, is a member that is absent.
function ConvertTo-MdDisksJson {
  param([Parameter(Mandatory)][string[]]$Disk)
  $items = foreach ($d in $Disk) {
    $f = @($d -split '\|')
    $s = '{"name":' + (ConvertTo-Json -InputObject $f[0] -Compress) + ',"gib":' + $f[1]
    if ($f.Count -gt 2 -and $f[2]) { $s += ',"iops":' + $f[2] }
    if ($f.Count -gt 3 -and $f[3]) { $s += ',"mbps":' + $f[3] }
    $s + '}'
  }
  return '[' + (@($items) -join ',') + ']'
}

# --- Reading a lease out of a document, a list or the state file ---------------------------------------------------------

# The lease with $Id in the JSON text: its member names in order, and each member's raw JSON text. $null when the text
# holds no such lease.
function Get-MdLease {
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
      if ($l.TryGetProperty('id', [ref]$v) -and $v.GetString() -ceq $Id) {
        $names = [System.Collections.Generic.List[string]]::new()
        $raw = @{}
        foreach ($m in $l.EnumerateObject()) { $names.Add($m.Name); $raw[$m.Name] = $m.Value.GetRawText() }
        return [pscustomobject]@{ Names = [string[]]$names; Raw = $raw }
      }
    }
    return $null
  } finally { $doc.Dispose() }
}

# The problems with memory_gib and disks on the lease with $Id in $Text. $Memory is the number expected, '' for no member.
# $Disks is the array's JSON text, '' for no member. Right after the last of size, sized_for, resident, gpu and class MUST
# stand memory_gib and disks, then label (when -Label), then ttl_seconds, and no other member.
function Get-MdMemberProblems {
  param(
    [Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Memory = '',
    [AllowEmptyString()][string]$Disks = '', [switch]$Label, [Parameter(Mandatory)][string]$What
  )
  $p = [System.Collections.Generic.List[string]]::new()
  $l = Get-MdLease -Text $Text -Id $Id
  if ($null -eq $l) { $p.Add("$What does not hold the lease"); return , $p }
  if (-not $Memory -and $l.Names -ccontains 'memory_gib') { $p.Add("$What carries memory_gib, which only a lease made with --memory has") }
  if (-not $Disks -and $l.Names -ccontains 'disks') { $p.Add("$What carries disks, which only a lease made with --disk has") }
  if ($Memory) {
    if (-not ($l.Names -ccontains 'memory_gib')) { $p.Add("$What has no memory_gib member") }
    elseif ($l.Raw['memory_gib'] -cne $Memory) { $p.Add("$What's memory_gib is $($l.Raw['memory_gib']), not $Memory") }
  }
  if ($Disks) {
    if (-not ($l.Names -ccontains 'disks')) { $p.Add("$What has no disks member") }
    elseif ($l.Raw['disks'] -cne $Disks) { $p.Add("$What's disks is $($l.Raw['disks']), not $Disks") }
  }
  $ttl = [Array]::IndexOf($l.Names, 'ttl_seconds')
  $last = -1
  foreach ($m in 'size', 'sized_for', 'resident', 'gpu', 'class') { $at = [Array]::IndexOf($l.Names, $m); if ($at -gt $last) { $last = $at } }
  if ($last -lt 0 -or $ttl -le $last) { $p.Add("$What has no size before ttl_seconds"); return , $p }
  $between = @(for ($i = $last + 1; $i -lt $ttl; $i++) { $l.Names[$i] })
  $want = @()
  if ($Memory) { $want += 'memory_gib' }
  if ($Disks) { $want += 'disks' }
  if ($Label) { $want += 'label' }
  if (($between -join ',') -cne ($want -join ',')) { $p.Add("$What has [$($between -join ', ')] before ttl_seconds, not [$($want -join ', ')]") }
  return , $p
}

# The same for the stored record, and that the state file is valid.
function Get-MdRecordProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id, [AllowEmptyString()][string]$Memory = '', [AllowEmptyString()][string]$Disks = '', [switch]$Label)
  $path = Get-CcStatePath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return , [System.Collections.Generic.List[string]]@('There is no lease state file') }
  $p = Get-MdMemberProblems -Text ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))) -Id $Id -Memory $Memory -Disks $Disks -Label:$Label -What 'The record'
  if (-not (Test-CcStateFile $Lab)) { $p.Add('The lease state file does not validate against its schema') }
  return , $p
}

# The document and the record of a run that printed a lease.
function Get-MdBothProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [AllowEmptyString()][string]$Memory = '', [AllowEmptyString()][string]$Disks = '', [switch]$Label)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.Json -isnot [hashtable] -or -not $Run.Json.ContainsKey('id')) { $p.Add('The run printed no lease document'); return , $p }
  $id = [string]$Run.Json['id']
  foreach ($x in (Get-MdMemberProblems -Text $Run.Stdout -Id $id -Memory $Memory -Disks $Disks -Label:$Label -What 'The document')) { $p.Add($x) }
  foreach ($x in (Get-MdRecordProblems -Lab $Lab -Id $id -Memory $Memory -Disks $Disks -Label:$Label)) { $p.Add($x) }
  return , $p
}

# --- Running the program -----------------------------------------------------------------------------------------------

# Runs `agentspace lease <Arguments>` with the check's stand-in for a provisioning run and no LOCALSWIM_* variable.
# -Whole runs a line that does not start with `lease`.
function Invoke-MdLease {
  param([Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments, [switch]$Whole, [hashtable]$Set = @{})
  $e = @{ AGENTSPACE_PROXY_COMMAND = $script:CcProxy; AGENTSPACE_PROVISION_CMD = $script:MdStandIn.Path }
  foreach ($n in $script:MdLocalswimNames) { $e[$n] = $null }
  foreach ($k in $Set.Keys) { $e[$k] = $Set[$k] }
  $line = if ($Whole) { $Arguments } else { @('lease') + $Arguments }
  Invoke-AgentspaceCli -ConformanceHome $script:MdLab -Arguments $line -Environment $e
}

# A line that MUST fail with $Code and $Field ('' for none) and, when $Message is given, MUST print exactly the one error
# document. A message that is not ASCII is compared as the document's reader gets it, since how a JSON writer spells such a
# character is not the contract's.
function Test-MdError {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Arguments, [string]$Code = 'usage', [string]$Field = '', [string]$Message = '', [switch]$Whole)
  $r = Invoke-MdLease -Arguments $Arguments -Whole:$Whole
  $p = Get-ConformanceErrorProblems -Run $r -Code $Code -Field $Field
  if ($Message -cmatch '[^\u0000-\u007F]') {
    $got = if ($r.ErrorJson -is [hashtable]) { [string]$r.ErrorJson['message'] } else { '' }
    if (-not [string]::Equals($got, $Message, [StringComparison]::Ordinal)) { $p.Add("The message is not '$Message'") }
  } elseif ($Message) {
    # The messages hold single quotes and no character a JSON writer must escape but `\`, so a writer's own escaping of
    # the quote, if it has one, is allowed: the document's reader decides.
    $got = if ($r.ErrorJson -is [hashtable]) { [string]$r.ErrorJson['message'] } else { '' }
    if (-not [string]::Equals($got, $Message, [StringComparison]::Ordinal)) { $p.Add("The message is not '$Message': '$(ConvertTo-ConformanceMasked $got)'") }
    else {
      $want = '{"code":' + (ConvertTo-Json -InputObject $Code -Compress) + ',"message":' + (ConvertTo-Json -InputObject $Message -Compress)
      if ($Field) { $want += ',"field":' + (ConvertTo-Json -InputObject $Field -Compress) }
      $want += "}`n"
      if (-not [string]::Equals([string]$r.Stderr, $want, [StringComparison]::Ordinal)) { $p.Add("Stderr is not the one error document, byte for byte: $(ConvertTo-ConformanceMasked $r.Stderr.Trim())") }
    }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# The problems with a run that answered unsatisfiable with exactly these reasons, in this order.
function Get-MdReasonProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string[]]$Codes, [Parameter(Mandatory)][string[]]$Messages, [string]$Platform = 'linux/arm64', [string]$Size = 'm')
  $p = Get-LpUnsatProblems -Run $Run -Project $Project -Codes $Codes -Messages $Messages -Platform $Platform -Size $Size
  if ($Run.Json -is [hashtable] -and @($Run.Json['reasons']).Count -ne $Codes.Count) { $p.Add("There are $(@($Run.Json['reasons']).Count) reasons, not $($Codes.Count)") }
  return , $p
}

# The problems with a run that printed a `pending` lease for $Project: a success, its project, platform and size, and
# none of reasons, expires_at, released_at and ssh.
function Get-MdPendingProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Project, [string]$Platform = 'linux/arm64', [string]$Size = 'm')
  $p = Get-ConformanceSuccessProblems -Run $Run
  $doc = $Run.Json
  if ($doc -is [hashtable]) {
    if ($doc['state'] -cne 'pending') { $p.Add("The lease's state is '$($doc['state'])', not pending") }
    if ($doc['project'] -cne $Project -or $doc['platform'] -cne $Platform) { $p.Add('The lease is for another project or platform') }
    if ($doc['size'] -cne $Size) { $p.Add("The lease's size is '$($doc['size'])', not $Size") }
    foreach ($m in 'reasons', 'expires_at', 'released_at', 'ssh') { if ($doc.ContainsKey($m)) { $p.Add("A pending lease carries $m") } }
  } else { $p.Add('The run printed no lease document') }
  return , $p
}

# One create on $Project that MUST be `unsatisfiable` with exactly the reasons given, or, with no -Codes, `pending`:
# the document, the record and the list hold memory_gib and disks as given, nothing else changes (projects.json, every
# older record, no lease folder, no alias file) and, with -Aws, the one AWS call is the sign-in check's. An
# unsatisfiable lease also leaves hosts.json as it was and starts no provisioning run; whether a pending one starts a
# run is test-disk.ps1's own results'. $script:MdRun is the run.
function Get-MdTakenProblems {
  param(
    [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Extra, [AllowEmptyString()][string]$Memory = '', [AllowEmptyString()][string]$Disks = '', [hashtable]$Env = @{},
    [string]$Project = 'mdheld', [string]$Platform = 'linux/arm64', [string]$Size = 'm', [AllowEmptyCollection()][string[]]$Codes = @(),
    [AllowEmptyCollection()][string[]]$Messages = @(), [switch]$Label, [switch]$Aws, [switch]$NoList
  )
  $before = Get-LpSnapshot $script:MdLab
  $started = @(Get-PvStartedLines $script:MdStandIn).Count
  $set = @{}
  foreach ($k in $Env.Keys) { $set[$k] = $Env[$k] }
  $name = 'md' + [guid]::NewGuid().ToString('N').Substring(0, 8)
  if ($Aws) { $set['AGENTSPACE_AWS_CMD'] = New-ConformanceAwsStandIn -ConformanceHome $script:MdLab -Name $name }
  $line = @('create', '--project', $Project)
  if ($Platform -cne 'linux/arm64') { $line += @('--platform', $Platform) }
  $r = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line ($line + $Extra) -Platform $Platform -Size $Size) -Set $set
  $script:MdRun = $r
  $pending = $Codes.Count -eq 0
  $p = if ($pending) { Get-MdPendingProblems -Run $r -Project $Project -Platform $Platform -Size $Size }
       else { Get-MdReasonProblems -Run $r -Project $Project -Codes $Codes -Messages $Messages -Platform $Platform -Size $Size }
  foreach ($x in (Get-MdBothProblems -Lab $script:MdLab -Run $r -Memory $Memory -Disks $Disks -Label:$Label)) { $p.Add($x) }
  foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $script:MdLab) -NewRecords 1 -RegistryChanges:$pending)) { $p.Add($x) }
  if (-not $pending -and @(Get-PvStartedLines $script:MdStandIn).Count -ne $started) { $p.Add('A provisioning run was started') }
  if ($Aws) {
    $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $script:MdLab -Name $name
    if ($calls.Count -ne 1 -or $calls[0] -cne $script:MdSignIn) { $p.Add("The AWS stand-in's calls are not the sign-in check's alone: $($calls.Count) call(s)") }
  }
  if (-not $NoList -and $r.Json -is [hashtable] -and $r.Json.ContainsKey('id')) {
    $id = [string]$r.Json['id']
    $l = Invoke-MdLease -Arguments @('list', '--all', '--project', $Project)
    foreach ($x in (Get-ConformanceSuccessProblems -Run $l -Schema 'lease-list.output.schema.json')) { $p.Add("list: $x") }
    foreach ($x in (Get-MdMemberProblems -Text $l.Stdout -Id $id -Memory $Memory -Disks $Disks -Label:$Label -What 'The listed document')) { $p.Add($x) }
  }
  return , $p
}

# The first home of a file: 'mdheld' has a ready host on each of the three platforms, at the type of m or of xl there
# (c9g.xlarge and c8a.xlarge with 8 GiB, m8a.4xlarge with 64), held by a holder lease, so that a lease the host meets is
# `ready` there with no run (D153 F1). It is in no project list, and a host record makes it known.
function Initialize-MdHeld {
  # -Pending names a project whose linux/arm64 host no lease holds, so that a lease with neither flag is `pending` there.
  # -More is host records written beside them, which get no holder lease here.
  param([Parameter(Mandatory)]$Lab, [string]$Project = 'mdheld', [string]$Pending = '', [string[]]$More = @())
  $records = @(
    (New-LpHostRecord -Project $Project -InstanceType $script:LpPlatform['linux/arm64'].Type['m']),
    (New-LpHostRecord -Project $Project -Platform 'linux/amd64' -InstanceType $script:LpPlatform['linux/amd64'].Type['m']),
    (New-LpHostRecord -Project $Project -Platform 'windows/amd64' -InstanceType $script:LpPlatform['windows/amd64'].Type['xl']))
  if ($Pending) { $records += New-LpHostRecord -Project $Pending -InstanceType $script:LpPlatform['linux/arm64'].Type['m'] }
  $records += $More
  [void](Set-LpHosts -Lab $Lab -Records $records)
  foreach ($platform in 'linux/arm64', 'linux/amd64', 'windows/amd64') { [void](Add-ConformanceHolderLease -ConformanceHome $Lab -Project $Project -Platform $platform) }
}
