#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.2-T03-S03, #0352; D138 R1 to R3, as D139 E2 amended R1, and the pins P1 to P7 the
# architect ruled at 10:33am Eastern, 2026-12-05; P8 was replaced by D138 R3's ruling for #0352 at 11:00am, which makes
# contract v3, whose keeping of v2 is test-v3-compatible.ps1's): a resident lease, `agentspace lease create --resident`. It drives the
# program AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway home with a throwaway CA.
# It reads the files docs/state.md names in that home alone, and loads no prototype code.
#
#   R1     --resident makes a resident lease; --size takes `xs` or `m` (no --size is `xs`, and `xl` on windows/amd64,
#          D206 G4b), its TTL defaults to 24 hours and --ttl applies within the range (1 minute to 24 hours); the plain
#          default is unchanged (8 hours, size m).
#   P1     --resident is create's one switch and takes no value: --resident=<x> is a usage error on field `resident`,
#          --resident yes leaves `yes` an unexpected positional, twice is "given twice", on another subcommand it is an
#          unknown option.
#   P2,P3  --resident with --plan, --board or --epic, or with a --size other than xs or m (an unknown size included), is a
#          usage error, exit 2, on field `resident`, in either order, reported at the later flag, as the other pairs are.
#   P4     On windows/amd64 a resident lease with no --size is xl (D206 G4b), and `xs` and `m`, given by name, are
#          unsatisfiable with unsupported_size.
#   R2,P6  `"resident": true` is a member of the create, get, renew, release and list documents and of the stored record for
#          a resident lease, and no `resident` member at all (never false) for any other; a record written before this
#          story, with no member, is still valid, read and listed unchanged.
#   P7     renew keeps it, release keeps it in the released record, nothing adds or removes it after create, and renew's TTL
#          default is the lease's own ttl_seconds, as before.
#
# A case asserts a code, a field, an exit code, a member's presence, absence or value (never its position), a size and a TTL.
# It never asserts the words of a message beyond that a pair's, a value's and an unknown option's message names `--resident`
# (a pair's names it before the other flag), and that a value's says the switch "takes no value", as lease-api.md's
# Messages gives it, which tells it from the empty-value message of a flag that takes one. Each case carries its plant tag
# in the form scripts\plant-verdict.ps1 reads, `(plant <id>-<name>)`, `(plants <id>-<name>, <id>-<name>)` or
# `(no plant: <why>)`, each tag under 32 characters. The plant table is below, and docs/conformance.md's row for this file
# in the lease CLI's table points to it.
#
# THE PLANTS (rs1 to rs21; each is one edit to the lease CLI, made in a `git archive` extraction and never in a worktree;
# a plant's verdict is its tagged cases failing AND no case tagged with it passing, `[control]` proves nothing):
#   rs1-flag-takes-value        --resident is read as a flag with a value: `--resident=x` is accepted and `--resident yes`
#                               consumes `yes`.
#   rs2-twice-allowed           A second --resident is accepted.
#   rs3-flag-on-other-commands  --resident is accepted, and ignored, by get, renew, release and list.
#   rs4-pair-plan-allowed       --resident with --plan, --board or --epic is not refused.
#   rs5-pair-size-allowed       --resident with a size other than xs or m, an unknown size included, is not refused.
#   rs6-pair-field-not-resident A pair's usage error carries the field of the other flag (plan, board, epic or size).
#   rs7-pair-after-parse        A pair is checked once the whole line is read, so an unknown option or a positional after
#                               the pair is reported in its place.
#   rs8-pair-prescan            A pair is found by a scan of the whole line before it is read, so it is reported ahead of an
#                               unknown option or a positional that stands before its later flag.
#   rs9-default-size-m          --resident with no --size makes a size `m` lease, not `xs`.
#   rs10-ttl-default-8h         A resident lease's TTL defaults to 8 hours, not 24.
#   rs11-ttl-ignored            --ttl is ignored for a resident lease, whose TTL is always 24 hours.
#   rs12-doc-no-resident        create's document never carries `resident` (the record does).
#   rs13-record-no-resident     The stored record never carries `resident`, so every document read from it lacks it (create's
#                               own document, built from the request, still has it).
#   rs14-get-hides              get leaves `resident` out of its document.
#   rs15-list-hides             list leaves `resident` out of its documents.
#   rs16-renew-drops            renew drops `resident` from the record and its document.
#   rs17-release-drops          release drops `resident` from the record and its document.
#   rs18-resident-false         A lease that is not resident carries `"resident": false` in its document and record.
#   rs19-after-create-adds      renew and release add `"resident": true` to a lease that was made without it.
#   rs20-old-record-refused      A record with no `resident` member is refused by the state reader (get and list fail).
#   rs21-win-resident-not-xl    --resident with no --size on windows/amd64 asks for size `xs`, as on the other platforms,
#                               not `xl`, so the platform gives another answer than no_capacity.
#   ws7-win-message-linux-form  (conformance/lease-cli/plants/README.md) windows/amd64's unsupported_size message is the
#                               Linux form.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')

$create = 'lease-api.md#agentspace-lease-create'
$get = 'lease-api.md#agentspace-lease-get'
$list = 'lease-api.md#agentspace-lease-list'
$renew = 'lease-api.md#agentspace-lease-renew'
$release = 'lease-api.md#agentspace-lease-release'
$usage = 'lease-api.md#command-lines'
$state = 'state.md#the-lease-state-file'
$W = @('lease', 'create', '--project', 'rscase')

# The problem with a document's or record's `resident` member, or $null when it is as wanted. A resident one carries the
# member as the boolean true; any other carries no member at all, never false. Its position is never looked at.
function Get-RsMemberProblem {
  param($Doc, [bool]$Resident, [string]$What)
  if ($null -eq $Doc) { return "$What is not there" }
  if ($Resident) {
    if (-not $Doc.ContainsKey('resident')) { return "$What has no resident member" }
    if ($Doc['resident'] -isnot [bool] -or $Doc['resident'] -ne $true) { return "$What's resident member is not true" }
  } elseif ($Doc.ContainsKey('resident')) { return "$What carries a resident member, which only a resident lease has" }
  return $null
}

# A body's last word: the problem when there is one, else $true (Test-Cc reads a $null as a failure).
function Get-RsVerdict { param($Problem) if ($Problem) { return $Problem } return $true }

# A usage run: the code usage and exit 2 with the field wanted ('' for none), through the suite's error checks, and that the
# message names `--resident` when $Names, and names it before each of $Before (the other flags of a pair) when given, and
# says "takes no value" when $NoValue (lease-api.md, Messages: `Option --resident takes no value.`).
function Test-RsUsage {
  param($Lab, [string]$Name, [string[]]$Arguments, [string]$Field = '', [switch]$Names, [string[]]$Before = @(), [switch]$NoValue)
  $r = Invoke-AgentspaceCli -ConformanceHome $Lab -Arguments $Arguments
  $p = Get-ConformanceErrorProblems -Run $r -Code usage -Field $Field
  $doc = $r.ErrorJson
  if ($doc -and ($Names -or $Before.Count -gt 0 -or $NoValue)) {
    $m = [string]$doc['message']
    $at = $m.IndexOf('--resident', [StringComparison]::OrdinalIgnoreCase)
    if ($at -lt 0) { $p.Add('The message does not name --resident') }
    else { foreach ($b in $Before) { $o = $m.IndexOf($b, [StringComparison]::OrdinalIgnoreCase); if ($o -ge 0 -and $o -lt $at) { $p.Add("The message names $b before --resident") } } }
    if ($NoValue -and $m.IndexOf('takes no value', [StringComparison]::OrdinalIgnoreCase) -lt 0) { $p.Add('The message does not say that --resident takes no value') }
  }
  Complete-ConformanceCheck -Name $Name -Problems $p
}

# A create of a ready lease, resident or not: the run, its document, and Ok when it passed the success test as a ready lease.
function New-RsCreate {
  param($Lab, [string[]]$Extra, [string]$Project = 'rscase')
  $r = Invoke-CcLease -Lab $Lab -Arguments (@('create', '--project', $Project) + $Extra)
  $doc = ConvertFrom-CcJson $r.Stdout
  $ok = [bool]((Test-CcSuccess $r) -and $doc -and $doc['state'] -ceq 'ready')
  [pscustomobject]@{ Run = $r; Doc = $doc; Ok = $ok; Id = $(if ($ok) { [string]$doc['id'] } else { '' }) }
}

# The checks of one document: ready, the size and TTL wanted, and the member as wanted. Returns $true or the reason.
function Get-RsDocProblem {
  param($Made, [bool]$Resident, [string]$Size, [int]$Ttl)
  if (-not $Made.Ok) { return "The run was not a valid ready lease: $(Format-CcRun $Made.Run)" }
  $d = $Made.Doc
  if ($d['size'] -cne $Size) { return "size is '$($d['size'])', not '$Size'" }
  if ($d['ttl_seconds'] -ne $Ttl) { return "ttl_seconds is $($d['ttl_seconds']), not $Ttl" }
  $m = Get-RsMemberProblem -Doc $d -Resident $Resident -What 'The document'
  if ($m) { return $m }
  return $true
}

$lab = New-ConformanceHome
[void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A ready lease's touch or renew makes one ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
try {
  # ---- The usage errors: they need no CA, no host and no state (nothing is made) -----------------------------------------
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'

  # P1: the switch takes no value.
  Test-RsUsage $lab "$usage`: agentspace lease create --project rscase --resident=x is a usage error on field resident, exit 2, and the message names --resident and says it takes no value (plant rs1-flag-takes-value)" ($W + @('--resident=x')) -Field resident -Names -NoValue
  Test-RsUsage $lab "$usage`: agentspace lease create --project rscase --resident= (an empty value) is a usage error on field resident, exit 2, the message saying --resident takes no value, never that the value is empty (plant rs1-flag-takes-value)" ($W + @('--resident=')) -Field resident -Names -NoValue
  Test-RsUsage $lab "$usage`: agentspace lease create --project rscase --resident yes is a usage error with no field, exit 2, yes being an unexpected positional (plant rs1-flag-takes-value)" ($W + @('--resident', 'yes'))
  Test-RsUsage $lab "$usage`: agentspace lease create --project rscase --resident --resident is a usage error on field resident, exit 2, given twice (plant rs2-twice-allowed)" ($W + @('--resident', '--resident')) -Field resident -Names
  Test-RsUsage $lab "$usage`: agentspace lease create --project rscase --resident --Resident is given twice in any case, a usage error on field resident, exit 2 (plant rs2-twice-allowed)" ($W + @('--resident', '--Resident')) -Field resident -Names
  foreach ($c in @(
      @{ Line = @('lease', 'list', '--resident'); What = 'list' }
      @{ Line = @('lease', 'get', $id, '--resident'); What = 'get' }
      @{ Line = @('lease', 'renew', $id, '--resident'); What = 'renew' }
      @{ Line = @('lease', 'release', $id, '--resident'); What = 'release' })) {
    Test-RsUsage $lab "$usage`: agentspace lease $($c.What) with --resident is an unknown option, a usage error with no field, exit 2, naming --resident (plant rs3-flag-on-other-commands)" $c.Line -Names
  }

  # P2: with --plan, --board or --epic, in either order, on field resident, the message naming --resident first.
  $pairs = @(
    @{ Why = '--resident then --plan'; Line = @('--resident', '--plan', 'ok.json'); Other = '--plan' }
    @{ Why = '--plan then --resident'; Line = @('--plan', 'ok.json', '--resident'); Other = '--plan' }
    @{ Why = '--resident then --board'; Line = @('--resident', '--board', 'rscaseboard'); Other = '--board' }
    @{ Why = '--board then --resident'; Line = @('--board', 'rscaseboard', '--resident'); Other = '--board' }
    @{ Why = '--resident then --epic'; Line = @('--resident', '--epic', '12'); Other = '--epic' }
    @{ Why = '--epic then --resident'; Line = @('--epic', '12', '--resident'); Other = '--epic' }
    @{ Why = '--board and --epic, then --resident'; Line = @('--board', 'rscaseboard', '--epic', '12', '--resident'); Other = '--epic' })
  foreach ($c in $pairs) {
    Test-RsUsage $lab "$usage`: create $($c.Why) is a usage error on field resident, exit 2, the message naming --resident first (plants rs4-pair-plan-allowed, rs6-pair-field-not-resident)" ($W + $c.Line) -Field resident -Before @($c.Other)
  }
  # The pair is a usage error, so it stands before any value is read: a plan file that is not there, a TTL that is not a TTL.
  Test-RsUsage $lab "$usage`: create --resident --plan missing.json --ttl 8 is the pair, on field resident, before the plan file or the TTL is read (plants rs4-pair-plan-allowed, rs6-pair-field-not-resident)" ($W + @('--resident', '--plan', 'missing.json', '--ttl', '8')) -Field resident -Before @('--plan')

  # P3: with a size other than xs or m, an unknown size included, in either order, on field resident.
  foreach ($size in @('s', 'l', 'xl', '2xl', '4xl', 'xxl')) {
    Test-RsUsage $lab "$usage`: create --resident --size $size is a usage error on field resident, exit 2, the message naming --resident first (plants rs5-pair-size-allowed, rs6-pair-field-not-resident)" ($W + @('--resident', '--size', $size)) -Field resident -Before @('--size')
    Test-RsUsage $lab "$usage`: create --size $size --resident is a usage error on field resident, exit 2, the message naming --resident first (plants rs5-pair-size-allowed, rs6-pair-field-not-resident)" ($W + @('--size', $size, '--resident')) -Field resident -Before @('--size')
  }
  Test-RsUsage $lab "$usage`: create --resident --size xxl is the pair and never invalid_value on size, the size being read after usage (plants rs5-pair-size-allowed, rs6-pair-field-not-resident)" ($W + @('--resident', '--size', 'xxl', '--ttl', '8')) -Field resident -Before @('--size')

  # Where the pair is reported: at the later flag, as the other pairs are (test-plan-errors.ps1).
  Test-RsUsage $lab "$usage`: create --resident --size s --bogus reports the pair at --size, never the unknown option after it (plant rs7-pair-after-parse)" ($W + @('--resident', '--size', 's', '--bogus')) -Field resident -Names
  Test-RsUsage $lab "$usage`: create --resident --size s extra reports the pair at --size, never the positional after it (plant rs7-pair-after-parse)" ($W + @('--resident', '--size', 's', 'extra')) -Field resident -Names
  Test-RsUsage $lab "$usage`: create --size s --resident --bogus reports the pair at --resident, never the unknown option after it (plant rs7-pair-after-parse)" ($W + @('--size', 's', '--resident', '--bogus')) -Field resident -Names
  Test-RsUsage $lab "$usage`: create --resident --plan ok.json --bogus reports the pair at --plan, never the unknown option after it (plant rs7-pair-after-parse)" ($W + @('--resident', '--plan', 'ok.json', '--bogus')) -Field resident -Names
  Test-RsUsage $lab "$usage`: create --resident --bogus --size s reports the unknown option, which stands before the pair's later flag, with no field (plant rs8-pair-prescan)" ($W + @('--resident', '--bogus', '--size', 's'))
  Test-RsUsage $lab "$usage`: create --bogus --resident --size s reports the unknown option, which stands before the pair, with no field (plant rs8-pair-prescan)" ($W + @('--bogus', '--resident', '--size', 's'))
  Test-RsUsage $lab "$usage`: create --resident extra --size s reports the unexpected positional, which stands before the pair's later flag, with no field (plant rs8-pair-prescan)" ($W + @('--resident', 'extra', '--size', 's'))
  Test-RsUsage $lab "$usage`: create --resident --plan --size s reports --plan with no value, field plan, which stands before the pair is complete (plant rs8-pair-prescan)" ($W + @('--resident', '--plan', '--size', 's')) -Field plan
  Test-RsUsage $lab "$usage`: create --resident --size, with no size, is a size with no value, a usage error on field size (no plant: no plant of this file changes a flag that has no value)" ($W + @('--resident', '--size')) -Field size

  # ---- A resident lease on windows/amd64 (P4, D206 G4b): no CA and no host ----------------------------------------------
  # A resident lease on windows/amd64 with no --size asks for xl there, the one lease that does not get that platform's
  # smallest size, since the schemas allow a resident lease no l (D249 W3), and --size m or xs, the two the switch takes by
  # name, have no type there. From v1.13 a create for a project agentspace does not know is
  # refused: rswin, and rsplain below, have no host and are listed, for linux/amd64 alone, in one write.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'rswin', 'rsplain'
  $win = Invoke-CcLease -Lab $lab -Arguments @('create', '--project', 'rswin', '--platform', 'windows/amd64', '--resident', '--yes')
  $wd = ConvertFrom-CcJson $win.Stdout
  Test-Cc "$create`: create --resident --platform windows/amd64 --yes, with no --size, asks for xl, never that platform's smallest size, l: unsatisfiable with exactly one reason, no_capacity, the project not being approved there, size xl, exit 0, and the document carries resident true (plants rs12-doc-no-resident, rs21-win-resident-not-xl)" {
    if (-not (Test-CcSuccess $win)) { return "The run was not a valid success: $(Format-CcRun $win)" }
    if ($wd['state'] -cne 'unsatisfiable') { return "The state is '$($wd['state'])', not unsatisfiable" }
    if ($wd['size'] -cne 'xl') { return "size is '$($wd['size'])', not xl" }
    $codes = @($wd['reasons'] | ForEach-Object { [string]$_['code'] })
    if (($codes -join ',') -cne 'no_capacity') { return "The reasons' codes are '$($codes -join ',')', not no_capacity" }
    $m = Get-RsMemberProblem -Doc $wd -Resident $true -What 'The document'
    if ($m) { return $m }
    $true
  }
  Test-Cc "$state`: The stored record of that unsatisfiable resident lease carries resident true and size xl, and the state file validates (plants rs13-record-no-resident, rs21-win-resident-not-xl)" {
    if (-not $wd) { return 'There was no document, so there is no record to read' }
    $rec = Get-CcRecord $lab ([string]$wd['id'])
    if (-not $rec) { return 'The state file holds no record of the lease' }
    if ($rec['size'] -cne 'xl') { return "The record's size is '$($rec['size'])', not xl" }
    $m = Get-RsMemberProblem -Doc $rec -Resident $true -What 'The record'
    if ($m) { return $m }
    if (-not (Test-CcStateFile $lab)) { return 'The state file does not validate against its schema' }
    $true
  }
  foreach ($size in 'xs', 'm') {
    $r = Invoke-CcLease -Lab $lab -Arguments @('create', '--project', 'rswin', '--platform', 'windows/amd64', '--resident', '--size', $size)
    $d = ConvertFrom-CcJson $r.Stdout
    Test-Cc "$create`: create --resident --size $size --platform windows/amd64 is unsatisfiable with exactly one reason, unsupported_size, its message naming l, xl, 2xl and 4xl, byte for byte, exit 0, resident true (plants rs12-doc-no-resident, p16-xs-on-windows, ws1-win-column-no-l, wd3-win-size-4-vcpus, ws7-win-message-linux-form, xs5-win-column-no-4xl, xs9-win-message-old)" {
      if (-not (Test-CcSuccess $r)) { return "The run was not a valid success: $(Format-CcRun $r)" }
      if ($d['state'] -cne 'unsatisfiable') { return "The state is '$($d['state'])', not unsatisfiable" }
      if ($d['size'] -cne $size) { return "size is '$($d['size'])', not $size" }
      $reasons = @($d['reasons'])
      if ($reasons.Count -ne 1 -or $reasons[0]['code'] -cne 'unsupported_size') { return 'There is not exactly one reason, unsupported_size' }
      $want = "Size '$size' is not supported on windows/amd64, where every host has at least $script:ConformanceWindowsLeastGib GiB of memory; it takes sizes l, xl, 2xl and 4xl. Ask for one with --size l, or a larger size."
      if ($reasons[0]['message'] -cne $want) { return "The reason's message is not: $want" }
      $m = Get-RsMemberProblem -Doc $d -Resident $true -What 'The document'
      if ($m) { return $m }
      $true
    }
  }

  # ---- A plain lease and an old record, with no resident member (no CA needed) -----------------------------------------
  # Made by create, never ready: an unsupported size is unsatisfiable, which needs no host and no certificate.
  $pl = Invoke-CcLease -Lab $lab -Arguments @('create', '--project', 'rsplain', '--size', 'xxl', '--platform', 'linux/arm64')
  $pd = ConvertFrom-CcJson $pl.Stdout
  Test-Cc "$create`: A create with no --resident carries no resident member in its document, and none in its stored record, never false (plant rs18-resident-false)" {
    if (-not (Test-CcSuccess $pl)) { return "The run was not a valid success: $(Format-CcRun $pl)" }
    $m = Get-RsMemberProblem -Doc $pd -Resident $false -What 'The document'
    if ($m) { return $m }
    $rec = Get-CcRecord $lab ([string]$pd['id'])
    $m = Get-RsMemberProblem -Doc $rec -Resident $false -What 'The record'
    if ($m) { return $m }
    $true
  }
  # An old record: one written before the change, which has no member, taken from that record and made `released`.
  $s = Read-CcState $lab
  $base = @($s['leases'] | Where-Object { $_['id'] -ceq [string]$pd['id'] })[0]
  $old = if ($base) { (ConvertTo-Json -InputObject $base -Compress -Depth 20) | ConvertFrom-Json -AsHashtable -DateKind String } else { $null }
  $oldId = '00000000-0000-4000-8000-0000000000e1'
  $oldRun = $null; $oldList = $null; $recBefore = $null; $recAfter = $null
  if ($old) {
    $old['id'] = $oldId; $old['state'] = 'released'; $old['released_at'] = '2026-11-18T10:30:00Z'; $old.Remove('reasons'); $old.Remove('resident')
    Add-CcRecord $lab $old
    $recBefore = ConvertTo-CcCanonical (Get-CcRecord $lab $oldId)
    $oldRun = Invoke-CcLease -Lab $lab -Arguments @('get', $oldId)
    $oldList = Invoke-CcLease -Lab $lab -Arguments @('list', '--all')
    $recAfter = ConvertTo-CcCanonical (Get-CcRecord $lab $oldId)
  }
  Test-Cc "$state`: An old record with no resident member validates against the state schema unchanged, and get reads it: exit 0, its own ID, no resident member in the document (plant rs20-old-record-refused)" {
    if (-not $old) { return 'The plain lease made no record to take the old one from' }
    if (-not (Test-CcStateFile $lab)) { return 'The state file with an old record does not validate against its schema' }
    if (-not (Test-CcSuccess $oldRun)) { return "get of the old record was not a valid success: $(Format-CcRun $oldRun)" }
    $d = ConvertFrom-CcJson $oldRun.Stdout
    if ($d['id'] -cne $oldId) { return 'get answered another lease' }
    if ($d['state'] -cne 'released') { return "The state is '$($d['state'])', not released" }
    $m = Get-RsMemberProblem -Doc $d -Resident $false -What 'The document'
    if ($m) { return $m }
    $true
  }
  Test-Cc "$list`: list holds the old record, with no resident member, and lists the plain lease the same way (plants rs18-resident-false, rs20-old-record-refused)" {
    if (-not $old) { return 'The plain lease made no record to take the old one from' }
    if (-not (Test-CcSuccess $oldList -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $oldList)" }
    $d = ConvertFrom-CcJson $oldList.Stdout
    foreach ($want in @($oldId, [string]$pd['id'])) {
      $e = @($d['leases'] | Where-Object { $_['id'] -ceq $want })
      if ($e.Count -ne 1) { return "list holds $($e.Count) documents of a lease that it MUST hold once" }
      $m = Get-RsMemberProblem -Doc $e[0] -Resident $false -What 'A listed document'
      if ($m) { return $m }
    }
    $true
  }
  Test-Cc "$state`: get and list leave an old record byte for byte as it was, and add no resident member to it (no plant: get and list write nothing under any plant of this file)" {
    if (-not $old) { return 'The plain lease made no record to take the old one from' }
    if ($recBefore -cne $recAfter) { return 'The old record changed when it was read' }
    $true
  }

  # ---- Resident leases, ready: they need the throwaway CA and a ready host ------------------------------------------------
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$create, $get, $list, $renew and $release of a resident lease" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  } else {
    [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project 'rscase')
    # A plain lease first: the live lease that holds the host at m, so that an xs lease is placed on it at once (driver.md,
    # "On a ready host") instead of waiting for the host to be made smaller. It is also the lease that is not resident.
    $plain = New-RsCreate $lab @('--platform', 'linux/arm64', '--size', 'm')
    Test-Cc "$create`: A create with no --resident is ready, size m, ttl_seconds 28800, and carries no resident member in its document, never false (plant rs18-resident-false)" {
      Get-RsDocProblem $plain $false 'm' 28800
    }
    Test-Cc "$state`: The plain lease's stored record carries no resident member (plant rs18-resident-false)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease to read the record of' }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $plain.Id) -Resident $false -What 'The record')
    }

    $res = New-RsCreate $lab @('--resident', '--yes')
    Test-Cc "$create`: create --resident --yes, with no --size and no --ttl, is ready, size xs, ttl_seconds 86400, and the document carries resident true (plants rs9-default-size-m, rs10-ttl-default-8h, rs12-doc-no-resident)" {
      Get-RsDocProblem $res $true 'xs' 86400
    }
    Test-Cc "$state`: That lease's stored record carries resident true, size xs and ttl_seconds 86400 (plants rs9-default-size-m, rs10-ttl-default-8h, rs13-record-no-resident)" {
      if (-not $res.Ok) { return 'There was no ready resident lease to read the record of' }
      $rec = Get-CcRecord $lab $res.Id
      if (-not $rec) { return 'The state file holds no record of the lease' }
      if ($rec['size'] -cne 'xs') { return "The record's size is '$($rec['size'])', not xs" }
      if ($rec['ttl_seconds'] -ne 86400) { return "The record's ttl_seconds is $($rec['ttl_seconds']), not 86400" }
      $m = Get-RsMemberProblem -Doc $rec -Resident $true -What 'The record'
      if ($m) { return $m }
      if (-not (Test-CcStateFile $lab)) { return 'The state file does not validate against its schema' }
      $true
    }
    $resM = New-RsCreate $lab @('--resident', '--size', 'm', '--platform', 'linux/arm64')
    Test-Cc "$create`: create --resident --size m is ready, size m, ttl_seconds 86400, and the document carries resident true (plants rs10-ttl-default-8h, rs12-doc-no-resident)" {
      Get-RsDocProblem $resM $true 'm' 86400
    }
    Test-Cc "$state`: The size m resident lease's stored record carries resident true (plant rs13-record-no-resident)" {
      if (-not $resM.Ok) { return 'There was no ready resident lease to read the record of' }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $resM.Id) -Resident $true -What 'The record')
    }
    $resXs = New-RsCreate $lab @('--size', 'xs', '--resident', '--platform', 'linux/arm64')
    Test-Cc "$create`: create --size xs --resident (the size named, the flag last) is ready, size xs, ttl_seconds 86400, resident true (plants rs10-ttl-default-8h, rs12-doc-no-resident)" {
      Get-RsDocProblem $resXs $true 'xs' 86400
    }
    $res90 = New-RsCreate $lab @('--resident', '--ttl', '90m', '--platform', 'linux/arm64', '--size', 'xs')
    Test-Cc "$create`: create --resident --ttl 90m is ready, ttl_seconds 5400, size xs, resident true (plants rs11-ttl-ignored, rs12-doc-no-resident)" {
      Get-RsDocProblem $res90 $true 'xs' 5400
    }
    $res1 = New-RsCreate $lab @('--ttl', '1m', '--resident', '--platform', 'linux/arm64', '--size', 'xs')
    Test-Cc "$create`: create --ttl 1m --resident, the lower end of the range, is ready, ttl_seconds 60, resident true (plants rs11-ttl-ignored, rs12-doc-no-resident)" {
      Get-RsDocProblem $res1 $true 'xs' 60
    }
    $res24 = New-RsCreate $lab @('--resident', '--ttl', '24h', '--platform', 'linux/arm64', '--size', 'xs')
    Test-Cc "$create`: create --resident --ttl 24h, the upper end of the range, is ready, ttl_seconds 86400, resident true (plant rs12-doc-no-resident)" {
      Get-RsDocProblem $res24 $true 'xs' 86400
    }
    $over = Invoke-CcLease -Lab $lab -Arguments @('create', '--project', 'rscase', '--resident', '--ttl', '25h')
    Test-Cc "$create`: create --resident --ttl 25h is out_of_range on field ttl, exit 2, as for any lease, and makes no record (no plant: the TTL's range is checked before the resident default)" {
      if (-not (Test-CcFailure $over -Exit 2 -Code 'out_of_range' -Members @{ field = 'ttl' })) { return "The run was not out_of_range for ttl: $(Format-CcRun $over)" }
      # The holder lease the seed added (Add-ConformanceHolderLease; D153 F1) is not one the case made, and is the only one left out.
      $holders = Get-ConformanceHolderIds -ConformanceHome $lab
      $n = @((Read-CcState $lab)['leases'] | Where-Object { $_['project'] -ceq 'rscase' -and $holders -cnotcontains [string]$_['id'] }).Count
      if ($n -ne 7) { return "The state file holds $n records of the project, not the 7 that were made" }
      $true
    }
    $plain8 = New-RsCreate $lab @('--ttl', '2h', '--platform', 'linux/arm64', '--size', 'm')
    Test-Cc "$create`: A plain create --ttl 2h is ready, ttl_seconds 7200, and carries no resident member (plants rs18-resident-false)" {
      Get-RsDocProblem $plain8 $false 'm' 7200
    }

    # get: a resident lease shows the member, a plain one does not, and a read does not change the file.
    $stateBefore = Get-CcStateCanonical $lab
    $gRes = Invoke-CcLease -Lab $lab -Arguments @('get', $res.Id)
    $gPlain = Invoke-CcLease -Lab $lab -Arguments @('get', $plain.Id)
    $stateAfter = Get-CcStateCanonical $lab
    Test-Cc "$get`: get of a resident lease prints its document with resident true, the same document create printed (plants rs13-record-no-resident, rs14-get-hides)" {
      if (-not $res.Ok) { return 'There was no ready resident lease' }
      if (-not (Test-CcSuccess $gRes)) { return "get was not a valid success: $(Format-CcRun $gRes)" }
      $d = ConvertFrom-CcJson $gRes.Stdout
      $m = Get-RsMemberProblem -Doc $d -Resident $true -What 'The document'
      if ($m) { return $m }
      if ((ConvertTo-CcCanonical $d) -cne (ConvertTo-CcCanonical $res.Doc)) { return 'get printed another document than create did' }
      $true
    }
    Test-Cc "$get`: get of a plain lease prints its document with no resident member, never false (plants rs18-resident-false)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease' }
      if (-not (Test-CcSuccess $gPlain)) { return "get was not a valid success: $(Format-CcRun $gPlain)" }
      Get-RsVerdict (Get-RsMemberProblem -Doc (ConvertFrom-CcJson $gPlain.Stdout) -Resident $false -What 'The document')
    }
    Test-Cc "$get`: get changes nothing in the state file, a resident lease's record included (no plant: a read that wrote would fail the byte-for-byte checks of the other files' cases)" {
      if ($stateBefore -cne $stateAfter) { return 'get changed the state file' }
      $true
    }

    # list: each lease's document has the member as its record does.
    $lAll = Invoke-CcLease -Lab $lab -Arguments @('list', '--project', 'rscase')
    Test-Cc "$list`: list shows resident true for each resident lease and no member for each plain one, the project's eight ready leases among them (plants rs13-record-no-resident, rs15-list-hides, rs18-resident-false)" {
      if (-not (Test-CcSuccess $lAll -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $lAll)" }
      $d = ConvertFrom-CcJson $lAll.Stdout
      $want = @(
        @{ Id = $res.Id; Res = $true }, @{ Id = $resM.Id; Res = $true }, @{ Id = $resXs.Id; Res = $true }, @{ Id = $res90.Id; Res = $true },
        @{ Id = $res1.Id; Res = $true }, @{ Id = $res24.Id; Res = $true }, @{ Id = $plain.Id; Res = $false }, @{ Id = $plain8.Id; Res = $false })
      foreach ($w in $want) {
        if (-not $w.Id) { return 'A lease the case made is missing, so list cannot be read against it' }
        $e = @($d['leases'] | Where-Object { $_['id'] -ceq $w.Id })
        if ($e.Count -ne 1) { return "list holds $($e.Count) documents of a lease that it MUST hold once" }
        $m = Get-RsMemberProblem -Doc $e[0] -Resident $w.Res -What 'A listed document'
        if ($m) { return $m }
      }
      $true
    }

    # renew keeps it: with no --ttl the lease's own ttl_seconds is used again, and then with a new TTL.
    Start-Sleep -Milliseconds 1100
    $rn = Invoke-CcLease -Lab $lab -Arguments @('renew', $res.Id)
    Test-Cc "$renew`: renew of a resident lease with no --ttl keeps resident true in its document and its record, ttl_seconds 86400 and size xs as before (plants rs13-record-no-resident, rs16-renew-drops)" {
      if (-not $res.Ok) { return 'There was no ready resident lease' }
      if (-not (Test-CcSuccess $rn)) { return "renew was not a valid success: $(Format-CcRun $rn)" }
      $d = ConvertFrom-CcJson $rn.Stdout
      if ($d['ttl_seconds'] -ne 86400) { return "ttl_seconds is $($d['ttl_seconds']), not 86400" }
      if ($d['size'] -cne 'xs') { return "size is '$($d['size'])', not xs" }
      $m = Get-RsMemberProblem -Doc $d -Resident $true -What 'The document'
      if ($m) { return $m }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $res.Id) -Resident $true -What 'The record')
    }
    Start-Sleep -Milliseconds 1100
    $rn2 = Invoke-CcLease -Lab $lab -Arguments @('renew', $res.Id, '--ttl', '2h')
    Test-Cc "$renew`: renew --ttl 2h of a resident lease keeps resident true in its document and its record, and sets ttl_seconds 7200 (plant rs16-renew-drops)" {
      if (-not $res.Ok) { return 'There was no ready resident lease' }
      if (-not (Test-CcSuccess $rn2)) { return "renew was not a valid success: $(Format-CcRun $rn2)" }
      $d = ConvertFrom-CcJson $rn2.Stdout
      if ($d['ttl_seconds'] -ne 7200) { return "ttl_seconds is $($d['ttl_seconds']), not 7200" }
      $m = Get-RsMemberProblem -Doc $d -Resident $true -What 'The document'
      if ($m) { return $m }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $res.Id) -Resident $true -What 'The record')
    }
    Start-Sleep -Milliseconds 1100
    $rnPlain = Invoke-CcLease -Lab $lab -Arguments @('renew', $plain.Id)
    Test-Cc "$renew`: renew of a plain lease adds no resident member to its document or its record, and keeps ttl_seconds 28800 (plants rs18-resident-false, rs19-after-create-adds)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease' }
      if (-not (Test-CcSuccess $rnPlain)) { return "renew was not a valid success: $(Format-CcRun $rnPlain)" }
      $d = ConvertFrom-CcJson $rnPlain.Stdout
      if ($d['ttl_seconds'] -ne 28800) { return "ttl_seconds is $($d['ttl_seconds']), not 28800" }
      $m = Get-RsMemberProblem -Doc $d -Resident $false -What 'The document'
      if ($m) { return $m }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $plain.Id) -Resident $false -What 'The record')
    }

    # release keeps it in the released record; a plain lease stays plain.
    $rlRes = Invoke-CcLease -Lab $lab -Arguments @('release', $res.Id)
    Test-Cc "$release`: release of a resident lease prints state released with resident true, and the released record keeps resident true (plants rs13-record-no-resident, rs17-release-drops)" {
      if (-not $res.Ok) { return 'There was no ready resident lease' }
      if (-not (Test-CcSuccess $rlRes)) { return "release was not a valid success: $(Format-CcRun $rlRes)" }
      $d = ConvertFrom-CcJson $rlRes.Stdout
      if ($d['state'] -cne 'released') { return "The state is '$($d['state'])', not released" }
      $m = Get-RsMemberProblem -Doc $d -Resident $true -What 'The document'
      if ($m) { return $m }
      $rec = Get-CcRecord $lab $res.Id
      if ($rec['state'] -cne 'released') { return "The record's state is '$($rec['state'])', not released" }
      Get-RsVerdict (Get-RsMemberProblem -Doc $rec -Resident $true -What 'The record')
    }
    $rlPlain = Invoke-CcLease -Lab $lab -Arguments @('release', $plain.Id)
    Test-Cc "$release`: release of a plain lease prints state released with no resident member, and its released record has none (plants rs18-resident-false, rs19-after-create-adds)" {
      if (-not $plain.Ok) { return 'There was no ready plain lease' }
      if (-not (Test-CcSuccess $rlPlain)) { return "release was not a valid success: $(Format-CcRun $rlPlain)" }
      $d = ConvertFrom-CcJson $rlPlain.Stdout
      if ($d['state'] -cne 'released') { return "The state is '$($d['state'])', not released" }
      $m = Get-RsMemberProblem -Doc $d -Resident $false -What 'The document'
      if ($m) { return $m }
      Get-RsVerdict (Get-RsMemberProblem -Doc (Get-CcRecord $lab $plain.Id) -Resident $false -What 'The record')
    }
    # After the release: get and list still show the member of a released resident lease, and none of a plain one.
    $gRel = Invoke-CcLease -Lab $lab -Arguments @('get', $res.Id)
    $lRel = Invoke-CcLease -Lab $lab -Arguments @('list', '--state', 'released')
    Test-Cc "$get`: get of the released resident lease still prints resident true (plants rs13-record-no-resident, rs14-get-hides, rs17-release-drops)" {
      if (-not $res.Ok) { return 'There was no ready resident lease' }
      if (-not (Test-CcSuccess $gRel)) { return "get was not a valid success: $(Format-CcRun $gRel)" }
      $d = ConvertFrom-CcJson $gRel.Stdout
      if ($d['state'] -cne 'released') { return "The state is '$($d['state'])', not released" }
      Get-RsVerdict (Get-RsMemberProblem -Doc $d -Resident $true -What 'The document')
    }
    Test-Cc "$list`: list --state released shows resident true for the released resident lease and no member for the released plain one (plants rs13-record-no-resident, rs15-list-hides, rs17-release-drops, rs19-after-create-adds)" {
      if (-not (Test-CcSuccess $lRel -Schema 'lease-list.output.schema.json')) { return "list was not a valid success: $(Format-CcRun $lRel)" }
      $d = ConvertFrom-CcJson $lRel.Stdout
      foreach ($w in @(@{ Id = $res.Id; Res = $true }, @{ Id = $plain.Id; Res = $false })) {
        $e = @($d['leases'] | Where-Object { $_['id'] -ceq $w.Id })
        if ($e.Count -ne 1) { return "list holds $($e.Count) documents of a lease that it MUST hold once" }
        $m = Get-RsMemberProblem -Doc $e[0] -Resident $w.Res -What 'A listed document'
        if ($m) { return $m }
      }
      $true
    }
  }
} catch {
  Write-ConformanceResult -Name 'test-resident.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  if ($lab) { Remove-ConformanceHome -ConformanceHome $lab }
}
Exit-ConformanceRun
