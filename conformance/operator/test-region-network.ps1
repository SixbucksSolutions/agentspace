#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `region` and `network` commands (docs/operator.md, "region" and "network";
# docs/state.md, "The regions file"; D183 R3 to R5; D184 L4; docs/conformance.md, "E1.11-T01-S02's cases").
# Card #0494 (E1.11-T01-S02). The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it
# takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# What it does: it runs the operator in a throwaway home (the harness's) with a stand-in `aws` that answers
# each call from files beside it and records every call it got, and judges the exit code, stdout, stderr,
# the AWS calls in order, and what `regions.json` holds afterwards, by its parsed content and by its bytes.
# Streams (docs/operator.md, Streams): every message of the operator, `region`'s listing and every progress line
# included, goes to stderr, and stdout holds nothing. A success is exit 0, an empty stdout and no stderr line that
# starts `agentspace: `; a refusal or failure is a non-zero exit with exactly one stderr line that starts
# `agentspace: `, the last stderr line (a progress line MAY come before it where operator.md's steps print one).
# Every ID in it is made up, in AWS's shapes, with a marker (vpc-0a0a..., subnet-0b0b...). A reason names what
# differs and counts; it never quotes a program's output, a path or an ID.
#
# Cases (the IDs are this file's own, in each result's name):
#   R1   `region` with no file: exit 0, stderr `Current region: us-east-2` and `No region has a network listed.`,
#        no AWS call, no file made.
#   R2   `region` with a file: stderr `Current region: <region>` and `Network <region>: <zones>` for each region
#        with a network, in region order, the zones' names joined by `, `, exactly; no ID, no AWS call, the file
#        unchanged.
#   R3   `region -Set us-east-1` with no file writes the file, exactly (two-space JSON, UTF-8 with no BOM, one
#        LF), and prints `The current region is now us-east-1.` and `us-east-1 has no network listed; network
#        -Region us-east-1 makes one.` on stderr; `region` then lists it. With a file that lists a network of
#        us-east-1 it keeps every network and prints the first line alone. No AWS call.
#   R4   `region -Set` with a name the pattern refuses (US-EAST-1, us-east, useast1, us-east-1a, empty) exits
#        non-zero with one `agentspace: ` line on stderr, writes nothing and makes no AWS call.
#   R5   `network -Region us-east-1`, with five zones (us-east-1a to d and 1f, answered in no order), makes
#        the four AWS calls in order (the zones' read, the existence check's read of the stack, the deploy, the
#        read of the stack's outputs), each with `--region us-east-1` right after the operation, the deploy
#        with all six slots, Zone1 to Zone5 in name order and `Zone6=` empty, one argument each; it prints its
#        two progress lines on stderr (`Making agentspace's network in <region>, in <n> zones: <zones>.`,
#        `Recorded the network of <region>: <n> zones, <zones>.`) and nothing on stdout; the template file named
#        to the deploy existed then and is gone after; `regions.json` is written exactly, current us-east-2 (no
#        file before). The stand-in's deploy prints nothing, so a success's stderr is those two lines.
#   R6   `network -Region us-east-1` with a file keeps `current` and the other network, and sorts the networks.
#   R7   `network` is refused, with no AWS call and the file unchanged, for a region whose network the file
#        already lists, and for a name the pattern refuses.
#   R8   Seven available zones, on a create, are refused after two calls (the zones, the existence check) with
#        no deploy and operator.md's line (a); six are taken, one in each slot (b).
#   R9   Zero available zones are refused after the one read of the zones, with no deploy.
#   R10  A describe-stacks answer missing a SubnetN output fails non-zero, and writes nothing.
#   R11  A sign-in failure on describe-availability-zones gives docs/operator.md's exact sign-in line.
#   R12  The existence check (the architect's ruling B): a describe-stacks failure holding `does not exist`, in
#        any case, means no stack and deploys (a); any other failure of that read fails with no deploy (b).
#   R12c A stack in REVIEW_IN_PROGRESS (no resources yet) deploys as on the create path: four calls in order,
#        the record written, exit 0.
#   R13  ROLLBACK_COMPLETE fails before the deploy with the one `agentspace: ` line docs/operator.md's network
#        step 3 gives, naming the delete-stack command for that region and the network command to run again,
#        and writes nothing.
#   R14  A status ending `_IN_PROGRESS` (CREATE_IN_PROGRESS a, UPDATE_IN_PROGRESS b) fails before the deploy
#        with operator.md's one line naming the status, and writes nothing.
#   R15  Any other complete status (UPDATE_COMPLETE) deploys, as an update, and records the network. The
#        stand-in's answer to the existence check holds `Stacks[0].Parameters`, the stack's six slots and a
#        VpcCidr that is no slot's, as an update's does.
#   R15d A second complete status, UPDATE_ROLLBACK_COMPLETE, deploys as an update: four calls, record written.
#   R15b, R15c  A status no path takes (DELETE_FAILED, UPDATE_ROLLBACK_FAILED) fails before the deploy with one
#        `agentspace: ` line that names the status and never `delete-stack`, and writes nothing.
#   R16  Writers keep each other's members (the architect's ruling A): the stand-in, on the deploy call,
#        rewrites regions.json with another `current` and another region's network; after `network` the file
#        holds that `current`, that network, the old one and the new one, sorted.
#   R17  No line any run printed, on stdout or stderr, holds `vpc-` or `subnet-` followed by hex.
#   R18 to R22  An update keeps each zone in its slot (the architect's stable-slot ruling; operator.md, network,
#        step 3), the stack's slots being the existence check's `Stacks[0].Parameters`: the same zones in slots
#        that are not in name order keep them (R18); a newly offered zone takes the lowest empty slot, after the
#        zones held (R19) or in a gap (R20); a zone no longer offered keeps its slot in the deploy and its subnet
#        in the record (R21); a new zone with all six slots held fails before the deploy, naming it, after two
#        calls, with nothing written and no folder made (R22).
#
# Each case's tag is in the form scripts\plant-verdict.ps1 reads, `(no plant: <why>)`: no plant is made for
# these cases yet.
#
# WHAT WAS SHOWN, AND HOW. This file runs on Windows alone: the harness ends a run elsewhere with its one
# SKIPPED line. Its judgments were shown on the EC2 host, on linux/arm64, in a scratch driver that stands in for
# the harness's functions (a throwaway home, the process runner, the result line) and runs this file's own stand-in
# `aws` script as written, in two ways.
# 1. Against a scratch fake of the operator, a small pwsh program. The first round's fake was written from the
#    tasking's summary of the spec, not from docs/operator.md, and was wrong in two places that the summary did
#    not settle: it printed `region`'s listing on stdout, and it printed no progress line. The review found that
#    12 of the file's 28 results then failed against the Rust operator. The fake and the file were corrected
#    from docs/operator.md's `region` and `network` sections as they stand at 37d2572 (the streams, the progress
#    lines, the six slots, the update's reading of Stacks[0].Parameters), and the file's results are judged
#    against the spec's streams.
# 2. Against the Rust operator itself, built from an extraction of 37d2572 with `cargo build -p agentspace-operator`,
#    run in place of the fake by the same driver: all 35 results passed.
# The fake passed all 35 results. Then each of these loosened fakes, one at a time, failed the results named and
# no others, each for the reason its row says:
#   region-prints-id: `region` prints the VPC's ID beside the zones.
#       Fails R2, R17.
#   region-writes: `region` with no file makes the file.
#       Fails R1.
#   set-writes-networks: `region -Set` drops the networks it MUST keep.
#       Fails R3b.
#   set-accepts-az-name: the name us-east-1a is taken for a region.
#       Fails R4a, R4b, R7b.
#   refusal-writes: a refusal writes regions.json.
#       Fails R4a, R7b.
#   no-region-flag: the AWS calls carry no `--region`.
#       Fails R5a, R6, R8b, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   zones-unsorted: the zones are placed in the order the CLI answered them.
#       Fails R5a, R6, R12a, R12c, R16.
#   output-json-on-deploy: the deploy carries `--output json`.
#       Fails R5a, R6, R8b, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   template-left-behind: the template file is not deleted.
#       Fails R5b.
#   current-reset: `current` is set to the region of the new network.
#       Fails R5c, R6, R8b, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   networks-unsorted: the new network is appended, not sorted in.
#       Fails R6, R16.
#   network-overwrites: a listed region's network is made again.
#       Fails R7a.
#   seven-zones-taken: there is no limit of six zones on a create.
#       Fails R8a.
#   zero-zones-taken: zero zones are not refused.
#       Fails R9.
#   missing-output-written: a missing Subnet3 writes the network with fewer subnets.
#       Fails R10a, R10b.
#   no-signin-line: the CLI's own text is printed, not the sign-in line.
#       Fails R11.
#   bom-and-crlf: the file has a BOM and CRLF.
#       Fails R3a, R3b, R5c, R6, R8b, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   no-existence-check: there is no read of the stack before the deploy (the calls are three, not four).
#       Fails R5a, R5c, R6, R8a, R8b, R10a, R10b, R12a, R12b, R12c, R13, R14a, R14b, R15, R15d, R15b, R15c,
#       R16, R18, R19, R20, R21, R22.
#   any-error-creates: a describe-stacks failure of any text means no stack.
#       Fails R12b.
#   case-sensitive-missing: `does not exist` is matched in lower case alone.
#       Fails R12a.
#   rollback-deploys: a ROLLBACK_COMPLETE stack is deployed over.
#       Fails R13.
#   rollback-no-delete: its failure names neither the delete-stack command nor the retry.
#       Fails R13.
#   inprogress-deploys: an _IN_PROGRESS stack is deployed over.
#       Fails R14a, R14b.
#   inprogress-no-status: its failure does not name the status.
#       Fails R14a, R14b.
#   other-status-deploys: DELETE_FAILED and UPDATE_ROLLBACK_FAILED are deployed over.
#       Fails R15b, R15c.
#   other-status-deletes: the failure for them names delete-stack.
#       Fails R15b, R15c.
#   rollback-wrong-line: the failure is another sentence, though it names both commands.
#       Fails R13.
#   update-refused: a stack in a complete status is refused, not updated.
#       Fails R15, R15d, R18, R19, R20, R21, R22.
#   review-refused: REVIEW_IN_PROGRESS is treated as in progress and refused.
#       Fails R12c.
#   only-update-complete: only UPDATE_COMPLETE (and CREATE_COMPLETE) is updated; UPDATE_ROLLBACK_COMPLETE is refused.
#       Fails R15d.
#   stale-write: the file is written from what it held at the start, not re-read.
#       Fails R16.
#   listing-on-stdout: `region`'s listing is printed on stdout, not stderr.
#       Fails R1, R2, R3a.
#   five-slots-deploy: the deploy passes only the slots that hold a zone, not all six (Zone6= is missing).
#       Fails R5a, R6, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   slots-by-name: an update puts the zones in the slots again in name order, moving a zone the stack holds.
#       Fails R18, R19, R22.
#   new-zone-last-slot: a newly offered zone takes the highest empty slot, not the lowest.
#       Fails R19, R20.
#   gone-zone-dropped: a zone no longer offered is emptied from its slot in the deploy and left out of the record.
#       Fails R21.
#   gone-zone-unrecorded: a zone no longer offered keeps its slot in the deploy but is left out of the record.
#       Fails R21.
#   full-slots-deploys: a new zone with no empty slot is skipped, and the deploy goes on.
#       Fails R22.
#   no-progress: the two progress lines are not printed.
#       Fails R5a, R18, R19, R20, R21.
#   progress-on-stdout: the progress lines and the `region -Set` lines are printed on stdout.
#       Fails R3a, R3b, R5a, R6, R8b, R12a, R12c, R15, R15d, R16, R18, R19, R20, R21.
#   error-not-last: a line follows the `agentspace: ` line on stderr.
#       Fails R4a, R4b, R7a, R7b, R8a, R9, R10a, R10b, R12b, R13, R14a, R14b, R15b, R15c, R22.
# 3. The shared-log fault (the Windows runner, PR #309 at 51e74d7: the file stopped at R5a, "Conversion from JSON
#    failed ... line 394"). New-OperatorStandIn's `.cmd` appends a plain line (`ec2 describe-...`) to
#    `aws-calls.log` ahead of its body, and the file's own stand-in appended JSON arrays to the same name, which
#    the call reader then parsed line by line. The scratch driver's stand-in wrapper had no such line, so rounds
#    1 to 4 never saw it. The wrapper was made faithful (a shell line appending `"$1 $2"` to
#    `<Name>-calls.log` beside it), and the file at 51e74d7, unchanged, then failed the same way on EC2: R1 to R4b
#    passed and R5a stopped with the same JSON conversion error at line 394. With the stand-in's log renamed, all
#    35 results pass again against the Rust operator at 51e74d7. The call count of every "no AWS call" case reads
#    the larger of the two logs, so a call the wrapper saw counts even if the stand-in's did not.
# Not shown that way, and why: the Windows `.cmd` wrapper of the stand-in and the quoting of an argument that
# holds `=` or `,` through cmd.exe (the scratch driver's wrapper is a shell file), the harness's own functions
# (the driver stands in for them), and R7a's refusal writing: a refusal that rewrites the same bytes cannot be
# seen from the file's bytes. `slots-by-name` is not shown failing R20 and R21, since in those two the name order
# and the held slots give the same slots.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-region-network.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#network'
$noPlant = '(no plant: none made yet)'

$deadlineSeconds = 120
$rollbackLine = "agentspace: Stack 'agentspace-network' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-1 --stack-name agentspace-network', then run 'agentspace-operator network -Region us-east-1' again."
$signIn = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry."

# The stand-in `aws`: one pwsh script, started by the .cmd of New-OperatorStandIn. That .cmd, as every stand-in's
# does (helpers.ps1), first appends one plain line, its first two arguments, to `aws-calls.log` beside it; this script
# MUST NOT share that file, so it logs each call to its own `aws-standin-calls.log` as one line
# holding the JSON array of its arguments, answers from ans\<service>-<operation>.out, .err and .code, and, for
# `cloudformation deploy`, logs the template file's path and whether the file existed at that moment. It answers
# the nth call of a key from its own files, and a call MAY rewrite a file meanwhile (below). It never reads
# stdin and starts no program.
$awsStandInScript = @'
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$argv = [string[]]$args
[IO.File]::AppendAllText((Join-Path $dir 'aws-standin-calls.log'), ((ConvertTo-Json -InputObject $argv -Compress) + "`n"))
$k = [string]$argv[0] + '-' + [string]$argv[1]
if ($k -ceq 'cloudformation-deploy') {
  $i = [Array]::IndexOf($argv, '--template-file')
  if ($i -ge 0 -and ($i + 1) -lt $argv.Count) {
    $t = [string]$argv[$i + 1]
    [IO.File]::AppendAllText((Join-Path $dir 'aws-templates.log'), ($t + "`t" + [string](Test-Path -LiteralPath $t -PathType Leaf) + "`n"))
  }
}
# The nth call of a key (1, 2, ...) is answered from ans\<key>.<n>.out, .err and .code when any of the three
# exists, else from ans\<key>.*. A call of a key MAY also rewrite a file as another writer would meanwhile: the
# path in ans\<key>.writeto is given the bytes of ans\<key>.writefrom.
$cf = Join-Path $dir "ans\$k.count"
$n = 1
if (Test-Path -LiteralPath $cf) { $n = [int]([IO.File]::ReadAllText($cf).Trim()) + 1 }
[IO.File]::WriteAllText($cf, [string]$n)
$base = "ans\$k"
foreach ($x in @('out', 'err', 'code')) { if (Test-Path -LiteralPath (Join-Path $dir "ans\$k.$n.$x")) { $base = "ans\$k.$n" } }
$wt = Join-Path $dir "ans\$k.writeto"
$wf = Join-Path $dir "ans\$k.writefrom"
if ((Test-Path -LiteralPath $wt) -and (Test-Path -LiteralPath $wf)) { [IO.File]::WriteAllBytes(([IO.File]::ReadAllText($wt).Trim()), [IO.File]::ReadAllBytes($wf)) }
$out = Join-Path $dir "$base.out"
$err = Join-Path $dir "$base.err"
$code = Join-Path $dir "$base.code"
if (Test-Path -LiteralPath $out) { [Console]::Out.Write([IO.File]::ReadAllText($out)); [Console]::Out.Flush() }
if (Test-Path -LiteralPath $err) { [Console]::Error.Write([IO.File]::ReadAllText($err)); [Console]::Error.Flush() }
if (Test-Path -LiteralPath $code) { exit ([int]([IO.File]::ReadAllText($code).Trim())) }
exit 0
'@

$script:RnRuns = [System.Collections.Generic.List[object]]::new()
$utf8 = [Text.UTF8Encoding]::new($false)

# ---- The judging functions: they take what a run gave and return problems, and print nothing ----

# The non-blank lines of a text, with CRLF made LF.
function Get-RnLines([string]$Text) {
  return , @(($Text -replace "`r`n", "`n") -split "`n" | Where-Object { $_.Trim() -ne '' })
}

# The number of places a text holds `vpc-` or `subnet-` followed by hex (an ID's shape: 8 or more).
function Get-RnIdHits([string]$Text) {
  if (-not $Text) { return 0 }
  return ([regex]::Matches($Text, '(?i)\b(vpc|subnet)-[0-9a-f]{8,}')).Count
}

# The regions.json text of a current region and networks, as the operator writes it (D183 R3): two-space JSON,
# members version, current, networks; a network's members region, vpc, subnets; a subnet's zone, subnet; one LF.
# $Networks: an array of @{ Region; Vpc; Subnets = @(@{ Zone; Subnet }, ...) }, in the order to write.
function Get-RnText([string]$Current, [object[]]$Networks) {
  $l = [System.Collections.Generic.List[string]]::new()
  $l.Add('{')
  $l.Add('  "version": 0,')
  $l.Add('  "current": "' + $Current + '",')
  if (@($Networks).Count -eq 0) {
    $l.Add('  "networks": []')
  } else {
    $l.Add('  "networks": [')
    $n = @($Networks)
    for ($i = 0; $i -lt $n.Count; $i++) {
      $net = $n[$i]
      $l.Add('    {')
      $l.Add('      "region": "' + $net.Region + '",')
      $l.Add('      "vpc": "' + $net.Vpc + '",')
      $l.Add('      "subnets": [')
      $s = @($net.Subnets)
      for ($j = 0; $j -lt $s.Count; $j++) {
        $l.Add('        {')
        $l.Add('          "zone": "' + $s[$j].Zone + '",')
        $l.Add('          "subnet": "' + $s[$j].Subnet + '"')
        $l.Add('        }' + $(if ($j -lt $s.Count - 1) { ',' } else { '' }))
      }
      $l.Add('      ]')
      $l.Add('    }' + $(if ($i -lt $n.Count - 1) { ',' } else { '' }))
    }
    $l.Add('  ]')
  }
  $l.Add('}')
  return (($l -join "`n") + "`n")
}

# What a parsed regions document comes to, as one text: the version, the current region, and each network in the
# order it is in, by region, VPC, and each zone with its subnet. Two documents with the same content in the same
# order give the same text; a reason built from a mismatch names that it differs, never the text.
function Get-RnSummary($Doc) {
  if ($null -eq $Doc -or -not ($Doc -is [System.Collections.IDictionary])) { return 'not an object' }
  $parts = [System.Collections.Generic.List[string]]::new()
  $parts.Add("version=$($Doc['version'])")
  $parts.Add("current=$($Doc['current'])")
  foreach ($net in @($Doc['networks'])) {
    if ($null -eq $net) { continue }
    $subs = @(@($net['subnets']) | ForEach-Object { "$($_['zone'])=$($_['subnet'])" })
    $parts.Add("net:$($net['region'])|$($net['vpc'])|" + ($subs -join ','))
  }
  return ($parts -join ';')
}
function Get-RnExpectedSummary([string]$Current, [object[]]$Networks) {
  $parts = [System.Collections.Generic.List[string]]::new()
  $parts.Add('version=0')
  $parts.Add("current=$Current")
  foreach ($net in @($Networks)) {
    $subs = @(@($net.Subnets) | ForEach-Object { "$($_.Zone)=$($_.Subnet)" })
    $parts.Add("net:$($net.Region)|$($net.Vpc)|" + ($subs -join ','))
  }
  return ($parts -join ';')
}

# Problems of the file's bytes against the expected current region and networks: the content, then the form.
# $Bytes null or empty stands for no file.
function Get-RnFileProblems {
  param([byte[]]$Bytes, [string]$Current, [object[]]$Networks, [string]$Label)
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not $Bytes -or $Bytes.Length -eq 0) { $p.Add("${Label}: regions.json is missing or empty"); return , $p }
  $hasBom = ($Bytes.Length -ge 3 -and $Bytes[0] -eq 0xEF -and $Bytes[1] -eq 0xBB -and $Bytes[2] -eq 0xBF)
  $text = [Text.Encoding]::UTF8.GetString($Bytes)
  if ($hasBom) { $p.Add("${Label}: the file begins with a byte order mark"); $text = $text.TrimStart([char]0xFEFF) }
  $doc = $null
  try { $doc = $text | ConvertFrom-Json -AsHashtable -DateKind String -ErrorAction Stop } catch { $doc = $null }
  if ($null -eq $doc) { $p.Add("${Label}: the file is not JSON"); return , $p }
  if ((Get-RnSummary $doc) -cne (Get-RnExpectedSummary $Current $Networks)) {
    $p.Add("${Label}: the content differs from the expected (the version, the current region, or the networks, their order, their zones or their IDs)")
  }
  # The form: the two-space layout, member order, one LF at the end, no CR.
  if ($text.Contains("`r")) { $p.Add("${Label}: the file holds a carriage return") }
  if ($text -cne (Get-RnText $Current $Networks) -and -not $text.Contains("`r") -and -not $hasBom) {
    $lead = @(($text -split "`n") | Where-Object { $_ -match '^\s' } | Where-Object { $_ -notmatch '^( {2})+\S' })
    if ($text.Contains("`t") -or $lead.Count -gt 0) { $p.Add("${Label}: the file is not indented by two spaces ($($lead.Count) lines are not)") }
    elseif (-not $text.EndsWith("`n") -or $text.EndsWith("`n`n")) { $p.Add("${Label}: the file does not end in exactly one LF") }
    elseif ((Get-RnSummary $doc) -ceq (Get-RnExpectedSummary $Current $Networks)) { $p.Add("${Label}: the content is right but the bytes are not the two-space form with the members in their order") }
  } elseif ($text -cne (Get-RnText $Current $Networks)) {
    if (-not $text.EndsWith("`n") -or $text.EndsWith("`n`n")) { $p.Add("${Label}: the file does not end in exactly one LF") }
  }
  return , $p
}

# A refusal: not timed out, exit non-zero, and exactly one stderr line that starts `agentspace: `, which is the
# last non-blank line of stderr. Progress lines before it are allowed where docs/operator.md's steps print them
# (`network` prints its "Making" line before a failure of step 4 or 5).
function Add-RnRefusalProblems {
  param($Problems, $Run, [string]$Label)
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out"); return }
  if ($Run.ExitCode -eq 0) { $Problems.Add("${Label}: it exited 0") }
  $lines = Get-RnLines $Run.Stderr
  $own = @($lines | Where-Object { $_.StartsWith('agentspace: ', [StringComparison]::Ordinal) })
  if ($own.Count -ne 1) { $Problems.Add("${Label}: stderr has $($own.Count) lines starting agentspace: , not 1") }
  elseif ($lines[$lines.Count - 1] -cne $own[0]) { $Problems.Add("${Label}: the agentspace: line is not the last line of stderr") }
}

# The last non-blank line of a run's stderr ('' when there is none).
function Get-RnLastLine($Run) {
  $lines = Get-RnLines $Run.Stderr
  if ($lines.Count -eq 0) { return '' }
  return $lines[$lines.Count - 1]
}

# A success: not timed out, exit 0, stdout empty, and no stderr line that starts `agentspace: ` (docs/operator.md,
# Streams: the operator's messages, progress lines and a listing included, go to stderr; a failure's line is
# the `agentspace: ` one).
function Add-RnSuccessProblems {
  param($Problems, $Run, [string]$Label)
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out") }
  elseif ($Run.ExitCode -ne 0) { $Problems.Add("${Label}: exit $($Run.ExitCode), not 0") }
  if ((Get-RnLines $Run.Stdout).Count -gt 0) { $Problems.Add("${Label}: stdout is not empty ($((Get-RnLines $Run.Stdout).Count) lines)") }
  $own = @((Get-RnLines $Run.Stderr) | Where-Object { $_.StartsWith('agentspace: ', [StringComparison]::Ordinal) })
  if ($own.Count -gt 0) { $Problems.Add("${Label}: stderr has $($own.Count) lines starting agentspace: ") }
}

# The stderr lines of `network`'s success, which are its two progress lines (docs/operator.md, network, steps 3
# and 6) and nothing else, since the stand-in's deploy prints nothing: `Making agentspace's network in <region>,
# in <n> zones: <zones>.` and `Recorded the network of <region>: <n> zones, <zones>.`, each with the zones the
# slots hold in the order of their names. The text between the count and the period is judged as zone names in
# order, since the docs fix no separator for these two lines.
function Add-RnProgressProblems {
  param($Problems, $Run, [string]$Region, [string[]]$Zones, [string]$Label)
  $lines = Get-RnLines $Run.Stderr
  if ($lines.Count -ne 2) { $Problems.Add("${Label}: stderr has $($lines.Count) lines, not the two progress lines"); return }
  $n = @($Zones).Count
  $want = @(
    @{ Head = "Making agentspace's network in ${Region}, in $n zones: "; Name = 'The first progress line' }
    @{ Head = "Recorded the network of ${Region}: $n zones, "; Name = 'The second progress line' })
  for ($i = 0; $i -lt 2; $i++) {
    $line = $lines[$i]
    if (-not $line.StartsWith($want[$i].Head, [StringComparison]::Ordinal) -or -not $line.EndsWith('.', [StringComparison]::Ordinal)) { $Problems.Add("${Label}: $($want[$i].Name) is not operator.md's text"); continue }
    $tail = $line.Substring($want[$i].Head.Length, $line.Length - $want[$i].Head.Length - 1)
    $found = @([regex]::Matches($tail, '[a-z]{2}(?:-[a-z]+)+-[0-9]{1,2}[a-z]') | ForEach-Object { $_.Value })
    if (($found -join ',') -cne (@($Zones) -join ',') -or $tail -cnotmatch '^[a-z0-9, -]+$') { $Problems.Add("${Label}: $($want[$i].Name) does not name the zones, in name order") }
  }
}

# The calls logged, as an array of string arrays, in order.
function Get-RnCallList([string]$Log) {
  if (-not (Test-Path -LiteralPath $Log -PathType Leaf)) { return , @() }
  $out = [System.Collections.Generic.List[object]]::new()
  foreach ($line in @(Get-Content -LiteralPath $Log | Where-Object { $_.Trim() -ne '' })) {
    $out.Add([string[]]@(ConvertFrom-Json -InputObject $line))
  }
  return , $out.ToArray()
}

# The six slots a list of zones fills in order, the rest empty (a list of six or more is returned as given).
function Get-RnSlots([string[]]$Zones) {
  $s = [string[]]::new(6)
  for ($i = 0; $i -lt 6; $i++) { $s[$i] = if ($i -lt @($Zones).Count) { [string]@($Zones)[$i] } else { '' } }
  return , $s
}

# The four calls `network` makes for a region and its zone slots, as arguments; the template path is a $null slot.
# The second is the existence check's read of the stack (docs/operator.md, network, step 3). The deploy passes all
# six slots, Zone1= to Zone6=, one argument each, an empty slot as `ZoneK=` (step 4).
function Get-RnExpectedCalls([string]$Region, [string[]]$Zones) {
  $slots = Get-RnSlots $Zones
  $overrides = for ($i = 0; $i -lt 6; $i++) { "Zone$($i + 1)=$($slots[$i])" }
  return , @(
    , @('ec2', 'describe-availability-zones', '--region', $Region, '--output', 'json', '--filters', 'Name=state,Values=available', 'Name=zone-type,Values=availability-zone')
    , @('cloudformation', 'describe-stacks', '--region', $Region, '--output', 'json', '--stack-name', 'agentspace-network')
    , (@('cloudformation', 'deploy', '--region', $Region, '--stack-name', 'agentspace-network', '--template-file', $null, '--no-fail-on-empty-changeset', '--tags', 'project=agentspace-network', '--parameter-overrides') + @($overrides))
    , @('cloudformation', 'describe-stacks', '--region', $Region, '--output', 'json', '--stack-name', 'agentspace-network')
  )
}

# Problems of the calls against the expected, by position and count only. The template argument is checked by
# its name's ending, here, and by its existence and removal by the caller.
function Get-RnCallProblems {
  param([object[]]$Calls, [object[]]$Expected, [string]$Label)
  $p = [System.Collections.Generic.List[string]]::new()
  if (@($Calls).Count -ne @($Expected).Count) { $p.Add("${Label}: $(@($Calls).Count) AWS calls, not $(@($Expected).Count)") }
  $n = [Math]::Min(@($Calls).Count, @($Expected).Count)
  for ($c = 0; $c -lt $n; $c++) {
    $got = [string[]]$Calls[$c]
    $want = $Expected[$c]
    if ($got.Count -ne $want.Count) { $p.Add("${Label}: call $($c + 1) has $($got.Count) arguments, not $($want.Count)"); continue }
    for ($a = 0; $a -lt $want.Count; $a++) {
      if ($null -eq $want[$a]) {
        if ($got[$a] -cnotmatch '(^|[\\/])agentspace-network\.yaml$') { $p.Add("${Label}: call $($c + 1), argument $($a + 1) is not a path ending in agentspace-network.yaml") }
      } elseif ($got[$a] -cne $want[$a]) { $p.Add("${Label}: call $($c + 1), argument $($a + 1) differs") ; break }
    }
  }
  return , $p
}

# Problems of calls that MUST be the read of the zones, then at most the existence check's read of the stack,
# and no deploy; $Exact, when given, is the number of calls there MUST be.
function Get-RnNoDeployProblems {
  param([object[]]$Calls, [string]$Label, [int]$Exact = -1)
  $p = [System.Collections.Generic.List[string]]::new()
  $c = @($Calls)
  if ($c.Count -lt 1 -or $c.Count -gt 2) { $p.Add("${Label}: $($c.Count) AWS calls, not 1 or 2"); return , $p }
  if ($Exact -ge 0 -and $c.Count -ne $Exact) { $p.Add("${Label}: $($c.Count) AWS calls, not $Exact") }
  if (([string[]]$c[0])[1] -cne 'describe-availability-zones') { $p.Add("${Label}: the first call was not describe-availability-zones") }
  if ($c.Count -eq 2 -and ([string[]]$c[1])[1] -cne 'describe-stacks') { $p.Add("${Label}: the second call was not describe-stacks") }
  foreach ($x in $c) { if (([string[]]$x)[1] -ceq 'deploy') { $p.Add("${Label}: a deploy was made") } }
  return , $p
}

function Write-RnResult {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
}

# ---- The made-up data ----

$vpcOne = 'vpc-0a0a0a0a0a0a0a0a0'
$vpcTwo = 'vpc-0c0c0c0c0c0c0c0c0'
function Get-RnSubnetId([string]$Prefix, [int]$N) { "subnet-$Prefix$N" }
# The network of us-east-1 the stand-in's stack answers, for the zones in name order; and a seeded us-east-2 one.
function New-RnNetwork([string]$Region, [string]$Vpc, [string[]]$Zones, [string]$Prefix) {
  $subs = for ($i = 0; $i -lt $Zones.Count; $i++) { @{ Zone = $Zones[$i]; Subnet = (Get-RnSubnetId $Prefix ($i + 1)) } }
  return @{ Region = $Region; Vpc = $Vpc; Subnets = @($subs) }
}
# The network of a region recorded from six zone slots: one subnet for each slot that holds a zone, sorted by zone
# name; a slot's subnet is the one the stand-in's stack outputs name for that slot (SubnetN, N the slot).
function New-RnSlotNetwork([string]$Region, [string]$Vpc, [string[]]$Slots, [string]$Prefix) {
  $subs = for ($i = 0; $i -lt 6; $i++) { if ($Slots[$i] -ne '') { @{ Zone = $Slots[$i]; Subnet = (Get-RnSubnetId $Prefix ($i + 1)) } } }
  $sorted = @($subs | Sort-Object { $_.Zone } -CaseSensitive)
  return @{ Region = $Region; Vpc = $Vpc; Subnets = $sorted }
}
$east1Zones = @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d', 'us-east-1f')
$east1Answered = @('us-east-1f', 'us-east-1a', 'us-east-1c', 'us-east-1b', 'us-east-1d')   # in no order
$east2Zones = @('us-east-2a', 'us-east-2b', 'us-east-2c')
$east1Net = New-RnNetwork 'us-east-1' $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
$east2Net = New-RnNetwork 'us-east-2' $vpcTwo $east2Zones '0d0d0d0d0d0d0d0d'

$h = New-ConformanceHome
try {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD'
  $gate = Test-AwsUnreachable -ConformanceHome $h
  $gateName = "${sec}: The AWS gate: aws sts get-caller-identity fails under the harness's environment"
  if (-not $gate.Unreachable) {
    Write-ConformanceResult -Name $gateName -Status SKIPPED -Reason $gate.Reason
  } elseif (-not $program) {
    Write-ConformanceResult -Name $gateName -Status FAIL -Reason 'Neither AGENTSPACE_OPERATOR_CMD nor its default names a program'
  } else {
    # ---- The throwaway home: the stand-in aws and the tripwires ----
    $pwshPath = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    $aws = New-OperatorStandIn -ConformanceHome $h -Name 'aws' -Body @(
      ('"' + $pwshPath + '" -NoProfile -File "%~dp0aws-standin.ps1" %*'),
      'exit /b %ERRORLEVEL%')
    $standins = Split-Path -Parent $aws
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $standins 'aws-standin.ps1')), $awsStandInScript)
    $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
    $env0 = @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_SSH_CMD = $trip['AGENTSPACE_SSH_CMD']; AGENTSPACE_SCP_CMD = $trip['AGENTSPACE_SCP_CMD'] }
    $ansDir = Join-Path $standins 'ans'
    $callsLog = Join-Path $standins 'aws-standin-calls.log'
    $wrapperLog = Join-Path $standins 'aws-calls.log'
    $templatesLog = Join-Path $standins 'aws-templates.log'
    $stateDir = Join-Path $h.UserProfile '.agentspace'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $stateDir) | Out-Null
    $regionsFile = Join-Path $stateDir 'regions.json'

    function Reset-Rn {
      foreach ($f in @($callsLog, $wrapperLog, $templatesLog)) {
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $f) -Force }
      }
      if (Test-Path -LiteralPath $ansDir) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $ansDir) -Recurse -Force }
      New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $ansDir) | Out-Null
      foreach ($f in @(Get-ChildItem -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $stateDir) -Force -Name -Filter 'regions.json*' -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $stateDir $f)) -Force
      }
    }
    # What is not given is written empty, so that nothing is left of an earlier answer. An exit code stays until another is given.
    function Set-RnAnswer([string]$Key, [string]$Out = '', [string]$Err = '', $Code = $null) {
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.out")), $Out)
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.err")), $Err)
      if ($null -ne $Code) { [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir "$Key.code")), [string]$Code) }
    }
    # describe-availability-zones: the zones as the CLI answers them, each available.
    function Set-RnZones([string[]]$Zones) {
      $items = @($Zones | ForEach-Object { [ordered]@{ State = 'available'; OptInStatus = 'opt-in-not-required'; ZoneType = 'availability-zone'; ZoneName = $_; RegionName = ($_ -replace '[a-z]$', '') } })
      $json = ([ordered]@{ AvailabilityZones = $items } | ConvertTo-Json -Depth 6) + "`n"
      Set-RnAnswer 'ec2-describe-availability-zones' -Out $json -Code 0
    }
    # describe-stacks: the stack's Outputs, VpcId and, for each slot that holds a zone, Zone<N> and Subnet<N>, in
    # reverse order, minus the keys in $Drop. $Zones fill the slots in order unless $Slots (six entries, empty for an
    # empty slot) is given; $Prefix makes the subnet IDs, the slot's number in each.
    # The existence check's read, the stack's first describe-stacks, is answered as $Existing says: 'missing' (the CLI's
    # error, exit 254, text holding "does not exist"), or a StackStatus, answered with the stack's outputs and, but
    # for REVIEW_IN_PROGRESS, its Parameters: the slots it holds now, $Held (six entries; default, the slots the
    # outputs name), and a VpcCidr that is no slot's (operator.md: its value is not read past its shape).
    function Set-RnStack([string]$Vpc, [string[]]$Zones, [string]$Prefix, [string[]]$Drop = @(), [string]$Existing = 'missing', [string[]]$Slots = $null, [string[]]$Held = $null) {
      if ($null -eq $Slots) { $Slots = Get-RnSlots $Zones }
      if ($null -eq $Held) { $Held = $Slots }
      $outs = [System.Collections.Generic.List[object]]::new()
      $outs.Add([ordered]@{ OutputKey = 'VpcId'; OutputValue = $Vpc })
      for ($i = 0; $i -lt 6; $i++) {
        if ($Slots[$i] -eq '') { continue }
        $outs.Add([ordered]@{ OutputKey = "Zone$($i + 1)"; OutputValue = $Slots[$i] })
        $outs.Add([ordered]@{ OutputKey = "Subnet$($i + 1)"; OutputValue = (Get-RnSubnetId $Prefix ($i + 1)) })
      }
      $kept = @($outs | Where-Object { $Drop -cnotcontains $_.OutputKey })
      [array]::Reverse($kept)
      $doc = [ordered]@{ Stacks = @([ordered]@{ StackName = 'agentspace-network'; StackStatus = 'CREATE_COMPLETE'; Outputs = $kept }) }
      Set-RnAnswer 'cloudformation-describe-stacks.2' -Out (($doc | ConvertTo-Json -Depth 8) + "`n") -Code 0
      if ($Existing -ceq 'missing') {
        Set-RnAnswer 'cloudformation-describe-stacks.1' -Err "`nAn error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-network does not exist`n" -Code 254
      } else {
        $stack = [ordered]@{ StackName = 'agentspace-network'; StackStatus = $Existing; Outputs = $kept }
        if ($Existing -cne 'REVIEW_IN_PROGRESS') {
          $params = [System.Collections.Generic.List[object]]::new()
          $params.Add([ordered]@{ ParameterKey = 'VpcCidr'; ParameterValue = '10.0.0.0/16' })
          for ($i = 0; $i -lt 6; $i++) { $params.Add([ordered]@{ ParameterKey = "Zone$($i + 1)"; ParameterValue = $Held[$i] }) }
          $stack['Parameters'] = $params.ToArray()
        }
        $preDoc = [ordered]@{ Stacks = @($stack) }
        Set-RnAnswer 'cloudformation-describe-stacks.1' -Out (($preDoc | ConvertTo-Json -Depth 8) + "`n") -Code 0
      }
    }
    # The deploy's answer is exit 0 with no output: its output is passed through (operator.md, Streams), and a silent
    # one leaves a success's stdout and stderr to the operator's own messages.
    function Set-RnDeploy { Set-RnAnswer 'cloudformation-deploy' -Code 0 }
    function Write-RnSeed([string]$Text) {
      [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $regionsFile), $utf8.GetBytes($Text))
    }
    function Get-RnBytes {
      if (Test-Path -LiteralPath $regionsFile -PathType Leaf) { return , [IO.File]::ReadAllBytes($regionsFile) }
      return , ([byte[]]@())
    }
    function Test-RnSame([byte[]]$A, [byte[]]$B) { [Convert]::ToBase64String($A) -ceq [Convert]::ToBase64String($B) }
    function Get-RnStateNames {
      @(Get-ChildItem -LiteralPath $stateDir -Force -Name -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch '\.lock$' } | Sort-Object)
    }
    function Invoke-Rn([string[]]$Arguments) {
      $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments $Arguments -Environment $env0 -TimeoutSeconds $deadlineSeconds
      $script:RnRuns.Add($r)
      return $r
    }
    # The calls made, by key `<service>-<operation>`.
    function Get-RnCalls { return , (Get-RnCallList $callsLog) }
    # The calls made, by the larger of the two logs: the stand-in's own and the .cmd wrapper's plain lines, so a call
    # either one saw counts, and none is seen only when both logs are empty or absent.
    function Get-RnCallCount {
      $wrapped = 0
      if (Test-Path -LiteralPath $wrapperLog -PathType Leaf) { $wrapped = @(Get-Content -LiteralPath $wrapperLog | Where-Object { $_.Trim() -ne '' }).Count }
      return [Math]::Max(@((Get-RnCallList $callsLog)).Count, $wrapped)
    }

    $seedTwo = Get-RnText 'us-east-2' @($east2Net)

    # ---- R1: region with no file ----
    Reset-Rn
    $p = [System.Collections.Generic.List[string]]::new()
    $names = Get-RnStateNames
    $r = Invoke-Rn @('region')
    Add-RnSuccessProblems $p $r 'region'
    # The listing is on stderr (operator.md, region): the current region, then that no region has a network.
    if ((Get-RnLines $r.Stderr) -join "`n" -cne ("Current region: us-east-2`nNo region has a network listed.")) { $p.Add("Stderr is not the two lines operator.md gives for no file ($((Get-RnLines $r.Stderr).Count) lines)") }
    if ((Get-RnCallCount) -ne 0) { $p.Add("It made $(Get-RnCallCount) AWS calls, not 0") }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('It made regions.json') }
    elseif ((@($names) -join ',') -cne (@(Get-RnStateNames) -join ',')) { $p.Add('The state folder changed') }
    Write-RnResult "${sec}: R1 region with no file shows the current region us-east-2 and no network, makes no AWS call and no file $noPlant" $p

    # ---- R2: region with a file: the zones by name, no ID, the file unchanged ----
    Reset-Rn
    $both = Get-RnText 'us-east-2' @($east1Net, $east2Net)
    Write-RnSeed $both
    $before = Get-RnBytes
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('region')
    Add-RnSuccessProblems $p $r 'region'
    # operator.md, region: `Current region: <region>`, then `Network <region>: <zones>` for each region with a network,
    # in the order of the regions' names, the zones' names in order joined by `, `; all on stderr.
    $wantListing = "Current region: us-east-2`nNetwork us-east-1: $($east1Zones -join ', ')`nNetwork us-east-2: $($east2Zones -join ', ')"
    if ((Get-RnLines $r.Stderr) -join "`n" -cne $wantListing) { $p.Add("Stderr is not the listing operator.md gives: the current region and each network's zones by name ($((Get-RnLines $r.Stderr).Count) lines)") }
    if ((Get-RnIdHits ($r.Stdout + "`n" + $r.Stderr)) -gt 0) { $p.Add("The output holds $(Get-RnIdHits ($r.Stdout + "`n" + $r.Stderr)) IDs") }
    if ((Get-RnCallCount) -ne 0) { $p.Add("It made $(Get-RnCallCount) AWS calls, not 0") }
    if (-not (Test-RnSame $before (Get-RnBytes))) { $p.Add('regions.json changed') }
    Write-RnResult "${sec}: R2 region with a file shows the current region and each network's zones by name, no ID, makes no AWS call and leaves the file $noPlant" $p

    # ---- R3: region -Set ----
    Reset-Rn
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('region', '-Set', 'us-east-1')
    Add-RnSuccessProblems $p $r 'Set, no file'
    if ((Get-RnLines $r.Stderr) -join "`n" -cne "The current region is now us-east-1.`nus-east-1 has no network listed; network -Region us-east-1 makes one.") { $p.Add('Set, no file: stderr is not the two progress lines operator.md gives') }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-1' @() 'Set, no file')) { $p.Add($q) }
    $r2 = Invoke-Rn @('region')
    Add-RnSuccessProblems $p $r2 'region after the set'
    if ((Get-RnLines $r2.Stderr) -join "`n" -cne "Current region: us-east-1`nNo region has a network listed.") { $p.Add('region after the set does not list the current region us-east-1 and no network, as operator.md gives') }
    if ((Get-RnCallCount) -ne 0) { $p.Add("The two runs made $(Get-RnCallCount) AWS calls, not 0") }
    Write-RnResult "${sec}: R3a region -Set us-east-1 with no file writes the file exactly, and region then shows it, with no AWS call $noPlant" $p

    Reset-Rn
    Write-RnSeed $both
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('region', '-Set', 'us-east-1')
    Add-RnSuccessProblems $p $r 'Set, with a file'
    if ((Get-RnLines $r.Stderr) -join "`n" -cne 'The current region is now us-east-1.') { $p.Add('Set, with a file: stderr is not the one progress line operator.md gives, the region having a network listed') }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-1' @($east1Net, $east2Net) 'Set, with a file')) { $p.Add($q) }
    if ((Get-RnCallCount) -ne 0) { $p.Add("It made $(Get-RnCallCount) AWS calls, not 0") }
    Write-RnResult "${sec}: R3b region -Set with a file changes current alone and keeps every network and its order $noPlant" $p

    # ---- R4: the names the pattern refuses ----
    $bad = @('US-EAST-1', 'us-east', 'useast1', 'us-east-1a', '')
    foreach ($withFile in @($false, $true)) {
      Reset-Rn
      if ($withFile) { Write-RnSeed $seedTwo }
      $before = Get-RnBytes
      $names = Get-RnStateNames
      $p = [System.Collections.Generic.List[string]]::new()
      $number = 0
      foreach ($name in $bad) {
        $number++
        $r = Invoke-Rn @('region', '-Set', $name)
        Add-RnRefusalProblems $p $r "Name $number"
      }
      if ((Get-RnCallCount) -ne 0) { $p.Add("The runs made $(Get-RnCallCount) AWS calls, not 0") }
      if (-not (Test-RnSame $before (Get-RnBytes))) { $p.Add('regions.json changed or was made') }
      if ((@($names) -join ',') -cne (@(Get-RnStateNames) -join ',')) { $p.Add('The state folder changed') }
      $which = if ($withFile) { 'with a file, which stays as it was' } else { 'with no file, and none is made' }
      $tag = if ($withFile) { 'R4b' } else { 'R4a' }
      Write-RnResult "${sec}: $tag region -Set refuses US-EAST-1, us-east, useast1, us-east-1a and an empty name, each with exit non-zero and one agentspace: line on stderr, $which, and no AWS call $noPlant" $p
    }

    # ---- R5: network -Region us-east-1, with no file ----
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'network'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'network')) { $p.Add($q) }
    Add-RnProgressProblems $p $r 'us-east-1' $east1Zones 'network'
    Write-RnResult "${sec}: R5a network -Region us-east-1 makes its four AWS calls in order, each with --region us-east-1 right after the operation, and the deploy with all six slots, Zone1 to Zone5 in name order and Zone6 empty, and prints its two progress lines on stderr $noPlant" $p

    $p = [System.Collections.Generic.List[string]]::new()
    $seen = @(if (Test-Path -LiteralPath $templatesLog) { Get-Content -LiteralPath $templatesLog | Where-Object { $_.Trim() -ne '' } })
    if ($seen.Count -ne 1) { $p.Add("The deploy named $($seen.Count) template files, not 1") }
    else {
      $cols = $seen[0] -split "`t"
      if ($cols[1] -cne 'True') { $p.Add('The template file did not exist when the deploy ran') }
      if (Test-Path -LiteralPath $cols[0] -PathType Leaf) { $p.Add('The template file is still there after the command ended') }
    }
    Write-RnResult "${sec}: R5b The template file the deploy names existed when it ran and is gone after the command ends $noPlant" $p

    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @($east1Net) 'network')) { $p.Add($q) }
    Write-RnResult "${sec}: R5c network writes the stack's network into regions.json exactly: current us-east-2, one network with a subnet a zone in name order $noPlant" $p

    # ---- R6: network with a file: current and the other network are kept, networks sorted ----
    Reset-Rn
    Write-RnSeed (Get-RnText 'us-west-2' @($east2Net))
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'network'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'network')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-west-2' @($east1Net, $east2Net) 'network')) { $p.Add($q) }
    Write-RnResult "${sec}: R6 network with a file keeps current (us-west-2) and the other network, and sorts the networks by region $noPlant" $p

    # ---- R7: network refused ----
    Reset-Rn
    Write-RnSeed (Get-RnText 'us-east-2' @($east1Net, $east2Net))
    $before = Get-RnBytes
    $p = [System.Collections.Generic.List[string]]::new()
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'A listed region'
    $r = Invoke-Rn @('network', '-Region', 'us-east-2')
    Add-RnRefusalProblems $p $r 'The current region, listed'
    if ((Get-RnCallCount) -ne 0) { $p.Add("The runs made $(Get-RnCallCount) AWS calls, not 0") }
    if (-not (Test-RnSame $before (Get-RnBytes))) { $p.Add('regions.json changed') }
    Write-RnResult "${sec}: R7a network for a region whose network the file already lists is refused with one agentspace: line, no AWS call and the file unchanged $noPlant" $p

    Reset-Rn
    $p = [System.Collections.Generic.List[string]]::new()
    $number = 0
    foreach ($name in @('US-EAST-1', 'us-east', 'us-east-1a', 'useast1')) {
      $number++
      Add-RnRefusalProblems $p (Invoke-Rn @('network', '-Region', $name)) "Name $number"
    }
    if ((Get-RnCallCount) -ne 0) { $p.Add("The runs made $(Get-RnCallCount) AWS calls, not 0") }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R7b network with a region name the pattern refuses is refused with one agentspace: line, no AWS call and no file $noPlant" $p

    # ---- R8: more than six zones ----
    Reset-Rn
    $seven = @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d', 'us-east-1e', 'us-east-1f', 'us-east-1g')
    Set-RnZones $seven
    Set-RnDeploy
    Set-RnStack $vpcOne $seven '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'Seven zones'
    foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) 'Seven zones' -Exact 2)) { $p.Add($q) }
    if ((Get-RnLastLine $r) -cne "agentspace: us-east-1 has 7 available zones, more than the 6 agentspace's network holds, so no network was made.") { $p.Add('Seven zones: the stderr line is not the one operator.md gives for more than six zones') }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R8a Seven available zones, on a create, are refused after the read of the zones and the existence check's read of the stack, with no deploy and no file $noPlant" $p

    Reset-Rn
    $six = $seven[0..5]
    Set-RnZones $six
    Set-RnDeploy
    Set-RnStack $vpcOne $six '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'Six zones'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $six) 'Six zones')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @((New-RnNetwork 'us-east-1' $vpcOne $six '0b0b0b0b0b0b0b0b')) 'Six zones')) { $p.Add($q) }
    Write-RnResult "${sec}: R8b Six available zones are taken, one in each of Zone1 to Zone6, with a subnet each $noPlant" $p

    # ---- R9: zero zones ----
    Reset-Rn
    Set-RnZones @()
    Set-RnDeploy
    Set-RnStack $vpcOne @() '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'No zones'
    foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) 'No zones' -Exact 1)) { $p.Add($q) }
    if ((Get-RnLastLine $r) -cne 'agentspace: us-east-1 has no available zone, so no network was made.') { $p.Add('No zones: the stderr line is not the one operator.md gives for no available zone') }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R9 No available zone is refused after the one read of the zones, with no deploy and no file $noPlant" $p

    # ---- R10: a describe-stacks answer missing an output ----
    foreach ($withFile in @($false, $true)) {
      Reset-Rn
      if ($withFile) { Write-RnSeed $seedTwo }
      $before = Get-RnBytes
      Set-RnZones $east1Answered
      Set-RnDeploy
      Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Drop @('Subnet3')
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Invoke-Rn @('network', '-Region', 'us-east-1')
      Add-RnRefusalProblems $p $r 'A missing Subnet3'
      if ((Get-RnCallCount) -ne 4) { $p.Add("It made $(Get-RnCallCount) AWS calls, not 4") }
      if (-not (Test-RnSame $before (Get-RnBytes))) { $p.Add($(if ($withFile) { 'regions.json changed' } else { 'regions.json was made' })) }
      $which = if ($withFile) { 'a file stays as it was' } else { 'no file is made' }
      $tag = if ($withFile) { 'R10b' } else { 'R10a' }
      Write-RnResult "${sec}: $tag A describe-stacks answer missing the output Subnet3 fails with exit non-zero and one agentspace: line, and $which $noPlant" $p
    }

    # ---- R11: the sign-in failure ----
    Reset-Rn
    Set-RnAnswer 'ec2-describe-availability-zones' -Err "Unable to locate credentials. You can configure credentials by running `"aws login`".`n" -Code 255
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    if ($r.TimedOut) { $p.Add('It timed out') }
    elseif ($r.ExitCode -eq 0) { $p.Add('It exited 0') }
    $lines = Get-RnLines $r.Stderr
    if ($lines.Count -ne 1 -or $lines[0] -cne $signIn) { $p.Add("Stderr is not the one sign-in line of operator.md ($($lines.Count) lines)") }
    if ((Get-RnCallCount) -ne 1) { $p.Add("It made $(Get-RnCallCount) AWS calls, not 1") }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R11 A sign-in failure on describe-availability-zones gives operator.md's exact sign-in line, exit non-zero, after the one call and with no file $noPlant" $p

    # ---- R12: the existence check (the architect's ruling B): a missing stack is made, and only that error ----
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    Set-RnAnswer 'cloudformation-describe-stacks.1' -Err "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-network Does Not Exist`n" -Code 254
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'network'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'network')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @($east1Net) 'network')) { $p.Add($q) }
    Write-RnResult "${sec}: R12a A describe-stacks failure whose text holds does not exist, in any case, means no stack: network deploys and records it $noPlant" $p

    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    Set-RnAnswer 'cloudformation-describe-stacks.1' -Err "An error occurred (AccessDenied) when calling the DescribeStacks operation: User is not authorized to perform cloudformation:DescribeStacks`n" -Code 254
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'Another describe-stacks failure'
    foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) 'Another describe-stacks failure' -Exact 2)) { $p.Add($q) }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R12b A describe-stacks failure whose text does not hold does not exist fails with one agentspace: line, with no deploy and no file $noPlant" $p

    # ---- R12c: REVIEW_IN_PROGRESS is no stack, so the deploy creates it ----
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing 'REVIEW_IN_PROGRESS'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'REVIEW_IN_PROGRESS'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'REVIEW_IN_PROGRESS')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @($east1Net) 'REVIEW_IN_PROGRESS')) { $p.Add($q) }
    Write-RnResult "${sec}: R12c A stack in REVIEW_IN_PROGRESS, which holds no resources, is deployed as on the create path: the four calls in order, the network recorded, exit 0 $noPlant" $p

    # ---- R13: ROLLBACK_COMPLETE fails before the deploy, naming the delete and the retry ----
    # The line is docs/operator.md's network step 3 as it stood when this was written, for region us-east-1.
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing 'ROLLBACK_COMPLETE'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'ROLLBACK_COMPLETE'
    foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) 'ROLLBACK_COMPLETE' -Exact 2)) { $p.Add($q) }
    if (-not $r.Stderr.Contains('aws cloudformation delete-stack --region us-east-1 --stack-name agentspace-network')) { $p.Add('Stderr does not name the delete-stack command with the region and the stack') }
    if (-not $r.Stderr.Contains('agentspace-operator network -Region us-east-1')) { $p.Add('Stderr does not name the network command to run again') }
    if ((Get-RnLastLine $r) -cne $rollbackLine) { $p.Add('The stderr line is not the one operator.md gives for ROLLBACK_COMPLETE') }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    Write-RnResult "${sec}: R13 A stack in ROLLBACK_COMPLETE fails before the deploy with one agentspace: line naming the delete-stack command for that region and the network command to run again, and writes nothing $noPlant" $p

    # ---- R14: an _IN_PROGRESS status fails before the deploy, naming the status ----
    foreach ($status in @('CREATE_IN_PROGRESS', 'UPDATE_IN_PROGRESS')) {
      Reset-Rn
      Set-RnZones $east1Answered
      Set-RnDeploy
      Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing $status
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Invoke-Rn @('network', '-Region', 'us-east-1')
      Add-RnRefusalProblems $p $r $status
      foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) $status -Exact 2)) { $p.Add($q) }
      if (-not $r.Stderr.Contains($status)) { $p.Add('Stderr does not name the status') }
      if ((Get-RnLastLine $r) -cne "agentspace: Stack 'agentspace-network' is $status; try again once that operation has finished.") { $p.Add('The stderr line is not the one operator.md gives for an _IN_PROGRESS status') }
      if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
      $tag = if ($status -ceq 'CREATE_IN_PROGRESS') { 'R14a' } else { 'R14b' }
      Write-RnResult "${sec}: $tag A stack in $status fails before the deploy with one agentspace: line naming the status, and writes nothing $noPlant" $p
    }

    # ---- R15: any other status deploys, as an update ----
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing 'UPDATE_COMPLETE'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'UPDATE_COMPLETE'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'UPDATE_COMPLETE')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @($east1Net) 'UPDATE_COMPLETE')) { $p.Add($q) }
    Write-RnResult "${sec}: R15 A stack in UPDATE_COMPLETE is deployed over, as an update, and its network recorded, with the four calls in order $noPlant" $p

    # ---- R15d: UPDATE_ROLLBACK_COMPLETE is a second complete status ----
    Reset-Rn
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing 'UPDATE_ROLLBACK_COMPLETE'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'UPDATE_ROLLBACK_COMPLETE'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'UPDATE_ROLLBACK_COMPLETE')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @($east1Net) 'UPDATE_ROLLBACK_COMPLETE')) { $p.Add($q) }
    Write-RnResult "${sec}: R15d A stack in UPDATE_ROLLBACK_COMPLETE, a second complete status, is deployed over, as an update, and its network recorded, with the four calls in order $noPlant" $p

    # ---- R15b: a status no path takes fails, naming the status and never the delete ----
    foreach ($status in @('DELETE_FAILED', 'UPDATE_ROLLBACK_FAILED')) {
      Reset-Rn
      Set-RnZones $east1Answered
      Set-RnDeploy
      Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b' -Existing $status
      $p = [System.Collections.Generic.List[string]]::new()
      $r = Invoke-Rn @('network', '-Region', 'us-east-1')
      Add-RnRefusalProblems $p $r $status
      foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) $status -Exact 2)) { $p.Add($q) }
      if (-not $r.Stderr.Contains($status)) { $p.Add('Stderr does not name the status') }
      if ($r.Stderr.Contains('delete-stack')) { $p.Add('Stderr names delete-stack') }
      if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
      $tag = if ($status -ceq 'DELETE_FAILED') { 'R15b' } else { 'R15c' }
      Write-RnResult "${sec}: $tag A stack in $status fails before the deploy with one agentspace: line that names the status and not delete-stack, and writes nothing $noPlant" $p
    }

    # ---- R16: writers keep each other's members (the architect's ruling A) ----
    Reset-Rn
    $vpcThree = 'vpc-0e0e0e0e0e0e0e0e0'
    $euNet = New-RnNetwork 'eu-west-1' $vpcThree @('eu-west-1a', 'eu-west-1b') '0f0f0f0f0f0f0f0f'
    Write-RnSeed $seedTwo
    # While the deploy runs, another writer makes us-west-2 current and records a network of eu-west-1.
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir 'cloudformation-deploy.writefrom')), $utf8.GetBytes((Get-RnText 'us-west-2' @($east2Net, $euNet))))
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $ansDir 'cloudformation-deploy.writeto')), $regionsFile)
    Set-RnZones $east1Answered
    Set-RnDeploy
    Set-RnStack $vpcOne $east1Zones '0b0b0b0b0b0b0b0b'
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnSuccessProblems $p $r 'network'
    foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $east1Zones) 'network')) { $p.Add($q) }
    foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-west-2' @($euNet, $east1Net, $east2Net) 'network')) { $p.Add($q) }
    Write-RnResult "${sec}: R16 A current and a network another writer wrote while the deploy ran are kept: the file holds that current, that network, the old one and the new one, sorted $noPlant" $p

    # ---- R18 to R22: an update keeps each zone in its slot (the architect's stable-slot ruling, operator.md, network, step 3) ----
    # The stack holds its slots as $Held says (the existence check's Stacks[0].Parameters), the region offers $Offered,
    # and the stack's outputs, read after the deploy, name the slots the deploy passed ($Expect, six entries).
    function Invoke-RnSlotUpdate([string[]]$Offered, [string[]]$Held, [string[]]$Expect, [string]$Label, $P) {
      Reset-Rn
      Set-RnZones $Offered
      Set-RnDeploy
      Set-RnStack $vpcOne @() '0b0b0b0b0b0b0b0b' -Existing 'UPDATE_COMPLETE' -Slots $Expect -Held $Held
      $r = Invoke-Rn @('network', '-Region', 'us-east-1')
      Add-RnSuccessProblems $P $r $Label
      foreach ($q in (Get-RnCallProblems (Get-RnCalls) (Get-RnExpectedCalls 'us-east-1' $Expect) $Label)) { $P.Add($q) }
      $held2 = @($Expect | Where-Object { $_ -ne '' } | Sort-Object -CaseSensitive)
      Add-RnProgressProblems $P $r 'us-east-1' $held2 $Label
      foreach ($q in (Get-RnFileProblems (Get-RnBytes) 'us-east-2' @((New-RnSlotNetwork 'us-east-1' $vpcOne $Expect '0b0b0b0b0b0b0b0b')) $Label)) { $P.Add($q) }
    }

    # R18: a stable update. The stack holds us-east-1b, 1a and 1d in slots 1 to 3, an order no sort of the names
    # gives, and the region offers the same three: each keeps its slot, and the deploy passes the same six.
    $p = [System.Collections.Generic.List[string]]::new()
    $slotsStable = @('us-east-1b', 'us-east-1a', 'us-east-1d', '', '', '')
    Invoke-RnSlotUpdate @('us-east-1a', 'us-east-1b', 'us-east-1d') $slotsStable $slotsStable 'Stable update' $p
    Write-RnResult "${sec}: R18 An update with the same zones keeps every zone in the slot the stack holds, even where the slots are not in name order: the deploy passes the same six slots and the record names each zone's own subnet $noPlant" $p

    # R19: a new zone appended. The stack holds 1a, 1b and 1d in slots 1 to 3, and the region now offers 1c too.
    $p = [System.Collections.Generic.List[string]]::new()
    $held3 = @('us-east-1a', 'us-east-1b', 'us-east-1d', '', '', '')
    Invoke-RnSlotUpdate @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d') $held3 @('us-east-1a', 'us-east-1b', 'us-east-1d', 'us-east-1c', '', '') 'New zone appended' $p
    Write-RnResult "${sec}: R19 A newly offered zone goes in the lowest empty slot, after the zones already placed whatever its name: us-east-1c in slot 4, the others where they were $noPlant" $p

    # R20: a gap is filled, lowest first. Slot 2 is empty (a zone was removed from the stack by a person).
    $p = [System.Collections.Generic.List[string]]::new()
    $heldGap = @('us-east-1a', '', 'us-east-1d', '', '', '')
    Invoke-RnSlotUpdate @('us-east-1a', 'us-east-1c', 'us-east-1d') $heldGap @('us-east-1a', 'us-east-1c', 'us-east-1d', '', '', '') 'Gap filled' $p
    Write-RnResult "${sec}: R20 A newly offered zone takes the lowest empty slot, here slot 2 between two held zones $noPlant" $p

    # R21: a zone gone. The stack holds 1a to 1d, and the region no longer offers 1d: it keeps slot 4, and its subnet stays recorded.
    $p = [System.Collections.Generic.List[string]]::new()
    $held4 = @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d', '', '')
    Invoke-RnSlotUpdate @('us-east-1a', 'us-east-1b', 'us-east-1c') $held4 $held4 'Zone gone' $p
    Write-RnResult "${sec}: R21 A zone the region no longer offers keeps its slot in the deploy and its subnet in the record: us-east-1d stays in slot 4, and the progress lines count it $noPlant" $p

    # R22: six slots taken and a new zone: the stack holds 1a to 1f, the region offers 1a to 1e and a new 1g.
    Reset-Rn
    $held6 = @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d', 'us-east-1e', 'us-east-1f')
    Set-RnZones @('us-east-1a', 'us-east-1b', 'us-east-1c', 'us-east-1d', 'us-east-1e', 'us-east-1g')
    Set-RnDeploy
    Set-RnStack $vpcOne @() '0b0b0b0b0b0b0b0b' -Existing 'UPDATE_COMPLETE' -Slots $held6 -Held $held6
    $namesBefore = Get-RnStateNames
    $p = [System.Collections.Generic.List[string]]::new()
    $r = Invoke-Rn @('network', '-Region', 'us-east-1')
    Add-RnRefusalProblems $p $r 'Six slots taken'
    foreach ($q in (Get-RnNoDeployProblems (Get-RnCalls) 'Six slots taken' -Exact 2)) { $p.Add($q) }
    if ((Get-RnLastLine $r) -cne 'agentspace: The network stack in us-east-1 has no empty zone slot for us-east-1g, a zone us-east-1 now offers; network changes nothing. Bring it to Terry.') { $p.Add('Six slots taken: the stderr line is not the one operator.md gives for a new zone with no empty slot') }
    if (Test-Path -LiteralPath $regionsFile) { $p.Add('regions.json was made') }
    if ((@($namesBefore) -join ',') -cne (@(Get-RnStateNames) -join ',')) { $p.Add('The state folder changed') }
    Write-RnResult "${sec}: R22 With all six slots held and a new zone offered, network fails before the deploy naming the zone, with the one agentspace: line operator.md gives, after two AWS calls, with nothing written and no folder made $noPlant" $p

    # ---- R17: no ID in any printed line ----
    $p = [System.Collections.Generic.List[string]]::new()
    $hits = 0; $runs = 0
    foreach ($run in $script:RnRuns) {
      if ((Get-RnIdHits ($run.Stdout + "`n" + $run.Stderr)) -gt 0) { $runs++; $hits += (Get-RnIdHits ($run.Stdout + "`n" + $run.Stderr)) }
    }
    if ($hits -gt 0) { $p.Add("$runs of $($script:RnRuns.Count) runs printed $hits IDs") }
    Write-RnResult "${sec}: R17 No line of stdout or stderr of any run holds vpc- or subnet- followed by hex $noPlant" $p
  }
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-region-network.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
