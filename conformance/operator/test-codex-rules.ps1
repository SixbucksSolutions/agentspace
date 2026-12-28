#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of `sync`'s step that brings Codex's rules up to date on a Linux host, row 6a of docs/operator.md's
# table (D197 R1 to R3): E1.14-T02-S01 (#0530). It is run through the test seam, in throwaway homes, with the stand-ins
# of host-provision-common.ps1.
#
# EXPECTED TO FAIL AGAINST THE OPERATOR INSTALLED BEFORE #0530, which makes no such call. A build that holds the story
# MUST pass every result line.
#
# What row 6a is: one `ssh -o ClearAllForwardings=yes <alias> /usr/local/bin/agentspace-codex-rules 2>/dev/null`, right
# after row 6 and before row 7, with a CLAUDE.md on the laptop or without one, in every `sync` of a Linux host. It prints
# no progress line and never fails `sync`: exit 3 gives one warning, any other non-zero exit another, and every later
# call is still made. A windows/amd64 host has no such step (D97).
#
# Cases, with every plant each one fails under, `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`:
#   1. The call's arguments, its place after the CLAUDE.md copy, and no line about it (cr1).
#   2. Its place before the localswim build and its copy, with a `go` (cr1). SKIPPED with no localswim checkout.
#   3. A laptop with no CLAUDE.md still makes the call (cr1, cr4).
#   4. The call alone exits 1, 3 and 255: exactly the one warning, exit 0, every later call made (cr1, cr2; for 3, cr3).
#   5. The same with -Quiet, for exits 1 and 3: no warning (cr1, cr2).
#   6. A provisioning run of a linux/arm64 host, which is set up over two connections and runs no `sync` (#0647): the
#      laptop makes no ssh of row 6a, the host script's own rules step having run the program, and that step's warning
#      is logged once as `setup warning reason=...`, not printed by the laptop (the host's own output, on stderr,
#      says it), the host recorded ready (tw14, tw16, tw19). The host script's step itself is
#      box/tests/test_agentspace_setup.py's.
#   7. A windows/amd64 host's sync makes no such call (cr5).
#
# The plants are conformance\operator\plants\patches\cr1.patch to cr5.patch, and for case 6 tw14.patch, tw16.patch and
# tw19.patch (the README there).
#
# NOT COVERED, with its reason: an ssh that cannot be started on this call alone. AGENTSPACE_SSH_CMD names one program
# for the whole run, so a stand-in cannot make one call of it fail to start; the crate's tests show it. What the program
# on the host writes is box/tests/test_agentspace_codex_rules.py's.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing, if it
# does not. Every program the operator can start is a stand-in. Every instance ID is made up, and a failure reason never
# quotes a program's output.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-codex-rules.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$sy = 'operator.md#sync'
$pv = 'operator.md#provision'
$alias = 'agentspace-host.agentspace'
$hostId = $script:HpHostId
$rulesCommand = '/usr/local/bin/agentspace-codex-rules 2>/dev/null'
$foreignWarning = 'agentspace: ~/.codex/AGENTS.md on the instance is not agentspace''s, so it was left alone and Codex does not get the global rules there.'
$failedWarning = "agentspace: Codex's rules on the instance could not be brought up to date; sync goes on without them. Check: ssh $alias agentspace-codex-rules"
$claudeLine = 'Copying ~/.claude/CLAUDE.md to the instance...'
$tokenLine = 'Sending the localswim Bot token to the instance...'

# The ssh and scp calls of a `sync` of a host that answers the patch wait at once, with a CLAUDE.md, a localswim receipt
# and no `go`: rows 1 to 4, 5, 6, 6a and 9.
$linuxRows = @('ssh:sync', 'scp', 'scp', 'ssh:sync', 'ssh:sync', 'scp', 'ssh:sync', 'ssh:push')

function Initialize-CodexHome {
  param($H, $S, [object[]]$Rules = @(), [switch]$NoClaudeMd)
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $hostId '2026-01-01T00:00:00Z')))
  if (-not $NoClaudeMd) { New-HpClaudeMd $H }
  New-HpFakeLocalswim -H $H | Out-Null
  Set-HpScenario -H $H -S $S -Scenario @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) }; rules = @($Rules) }
}
# The ssh and scp calls alone, and `go`, in order, an ssh as ssh:<class>.
function Get-CodexRows($Calls) { @(Get-HpSequence @($Calls | Where-Object { $_['kind'] -in 'ssh', 'scp', 'go' })) }
function Add-RowProblems($P, $Calls, [string[]]$Want) {
  $got = @(Get-CodexRows $Calls)
  if (($got -join ',') -ceq ($Want -join ',')) { return }
  $P.Add("The ssh, scp and go calls are not $($Want -join ','): they are $(if ($got.Count) { $got -join ',' } else { 'none' })")
}
# The calls of row 6a: an ssh whose arguments hold the program's name.
function Get-RulesCalls($Calls) { @($Calls | Where-Object { $_['kind'] -eq 'ssh' -and (@($_['a']) -join ' ').Contains('agentspace-codex-rules') }) }
function Add-RulesCallProblems($P, $S, $Calls, [int]$Want = 1) {
  $got = @(Get-RulesCalls $Calls)
  if ($got.Count -ne $Want) { $P.Add("Row 6a's ssh was started $($got.Count) times, not $Want"); return }
  $wantArgs = @('-o', 'ClearAllForwardings=yes', $alias, $rulesCommand)
  foreach ($c in $got) {
    if ((@($c['a']) -join [char]0) -cne ($wantArgs -join [char]0)) { $P.Add("Row 6a's ssh is not -o ClearAllForwardings=yes $alias $rulesCommand, four arguments") }
    $in = Get-HpStdin $S $c['n']
    if ($null -ne $in -and $in.Length -ne 0) { $P.Add('Row 6a''s ssh was given bytes on its stdin') }
  }
}
# The lines of stderr that are a message of agentspace's own: a successful sync prints none.
function Get-OwnLines($Lines) { @($Lines | Where-Object { $_.StartsWith('agentspace: ', [StringComparison]::Ordinal) }) }

# ---- 1. The call ----
Invoke-HpInHome -Name "${sy}: row 6a, the call" -Body {
  param($h, $s)
  Initialize-CodexHome $h $s
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-RulesCallProblems $p $s $calls
  Add-RowProblems $p $calls $linuxRows
  if (@($lines | Where-Object { $_ -match '(?i)codex' }).Count -ne 0) { $p.Add('Stderr holds a line about Codex: row 6a that succeeds prints none') }
  if (@(Get-OwnLines $lines).Count -ne 0) { $p.Add('A sync that succeeds printed a warning') }
  Write-HpProblems "${sy}: a Linux host's sync runs agentspace-codex-rules once over ssh, with exactly row 6a's arguments, after the CLAUDE.md copy and before the push, and prints no line about it (plant cr1-no-rules-step)" $p
}

# ---- 2. Its place before the build ----
Invoke-HpInHome -Name "${sy}: row 6a comes before the build" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-CodexHome $h $s
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace') -WithGo
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-RulesCallProblems $p $s $calls
  Add-RowProblems $p $calls @('ssh:sync', 'scp', 'scp', 'ssh:sync', 'ssh:sync', 'scp', 'ssh:sync', 'go', 'scp', 'ssh:sync', 'ssh:push')
  Write-HpProblems "${sy}: row 6a comes right after the CLAUDE.md copy and before the localswim CLI is built, copied and installed (plant cr1-no-rules-step)" $p
}

# ---- 3. No CLAUDE.md ----
Invoke-HpInHome -Name "${sy}: row 6a with no CLAUDE.md" -Body {
  param($h, $s)
  Initialize-CodexHome $h $s -NoClaudeMd
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-RulesCallProblems $p $s $calls
  Add-RowProblems $p $calls @('ssh:sync', 'scp', 'scp', 'ssh:sync', 'ssh:sync', 'ssh:push')
  Write-HpProblems "${sy}: a laptop with no CLAUDE.md copies none and still runs row 6a, after the install and before the push (plants cr1-no-rules-step, cr4-only-with-claude-md)" $p
}

# ---- 4 and 5. The call fails ----
# Row 6a is the fourth ssh of a sync whose laptop has a CLAUDE.md, the push aside: rows 1, 4, 5 and 6a.
function Test-RulesExit([int]$Code, [string]$Warning, [string]$Tags, [switch]$Quiet) {
  $how = if ($Quiet) { 'with -Quiet' } else { 'warned' }
  Invoke-HpInHome -Name "${sy}: row 6a exits $Code, $how" -Body {
    param($h, $s)
    Initialize-CodexHome $h $s -Rules @(@{ kind = 'ssh'; class = 'sync'; nth = 4; code = $Code })
    $arguments = @('sync', '-Host', 'agentspace')
    if ($Quiet) { $arguments += '-Quiet' }
    $r = Invoke-HpOperator -H $h -S $s -Arguments $arguments
    $calls = @(Get-HpCalls $s)
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 0
    Add-RulesCallProblems $p $s $calls
    Add-RowProblems $p $calls $linuxRows
    $own = @(Get-OwnLines $lines)
    if ($Quiet) {
      if ($own.Count -ne 0 -or @($lines | Where-Object { $_ -match '(?i)codex' }).Count -ne 0) { $p.Add('-Quiet did not withhold the warning') }
      Write-HpProblems "${sy}: with -Quiet a row 6a that exits $Code prints no warning, sync exits 0 and every later call is made $Tags" $p
      return
    }
    if ($own.Count -ne 1 -or $own[0] -cne $Warning) { $p.Add("Stderr does not hold exactly the one warning of this exit ($($own.Count) lines start agentspace:)") }
    else {
      $at = [Array]::IndexOf($lines, $Warning)
      $iMd = [Array]::IndexOf($lines, $claudeLine)
      $iToken = [Array]::IndexOf($lines, $tokenLine)
      if (-not (0 -le $iMd -and $iMd -lt $at -and $at -lt $iToken)) { $p.Add('The warning does not come between the CLAUDE.md copy''s line and the token push''s') }
    }
    Write-HpProblems "${sy}: a row 6a that exits $Code gives exactly its one warning, sync exits 0 and every later call is made $Tags" $p
  }
}
Test-RulesExit 1 $failedWarning '(plants cr1-no-rules-step, cr2-rules-fail-sync)'
Test-RulesExit 255 $failedWarning '(plants cr1-no-rules-step, cr2-rules-fail-sync)'
Test-RulesExit 3 $foreignWarning '(plants cr1-no-rules-step, cr2-rules-fail-sync, cr3-foreign-as-failed)'
Test-RulesExit 1 $failedWarning '(plants cr1-no-rules-step, cr2-rules-fail-sync)' -Quiet
Test-RulesExit 3 $foreignWarning '(plants cr1-no-rules-step, cr2-rules-fail-sync)' -Quiet

# ---- 6. A provisioning run ----
# A linux host's set-up runs the program in its own rules step, and gives what came of it as a warning line.
$setupRulesWarning = 'Codex''s rules on the instance could not be brought up to date; the set-up goes on without them.'
Invoke-HpInHome -Name "${pv}: a set-up whose rules step warns" -Body {
  param($h, $s)
  Initialize-HpHome -H $h
  New-HpClaudeMd $h
  New-HpFakeLocalswim -H $h | Out-Null
  $aws = Get-HpHostAws -Project 'agentspace' -Id $hostId
  Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = $aws; setup = @(@{ lines = @(Get-HpSetupLines -Warn @{ rules = @($setupRulesWarning) }) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $log = Read-HpLog $h 'agentspace'
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-RulesCallProblems $p $s $calls -Want 0
  $shape = $script:HpRunHead.Replace('setup part name=rules', 'setup warning,setup part name=rules') + ',place done placed=0,run done'
  if ((Get-HpLogShape $log) -cne $shape) { $p.Add("The log's lines are not: $shape") }
  $sw = @($log.Lines | Where-Object { $_.Step -ceq 'setup' -and $_.Outcome -ceq 'warning' })
  if ($sw.Count -ne 1 -or $sw[0].Rest -cne " reason=$setupRulesWarning") { $p.Add('There is not one setup warning line whose reason is the host''s warning') }
  if (@($lines | Where-Object { $_.Contains($setupRulesWarning) }).Count -ne 0) { $p.Add('The laptop printed the warning of the host''s line, which the run only logs') }
  $rec = Get-HpRecord $h 'agentspace'
  if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['instance_id'] -cne $hostId) { $p.Add('The host is not recorded ready with its instance ID') }
  Write-HpProblems "${pv}: a linux host's provisioning run makes no ssh of row 6a, logs the warning of the set-up's rules step once as setup warning reason=<it> and does not print that line itself, and records the host ready, exit 0 (plants tw14-resync-kept, tw16-lines-printed, tw19-warning-dropped)" $p
}

# ---- 7. A Windows host ----
Invoke-HpInHome -Name "${sy}: a windows/amd64 host" -Body {
  param($h, $s)
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"ready","instance_id":"' + $hostId + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  New-HpClaudeMd $h
  Set-HpScenario -H $h -S $s -Scenario @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) } }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace', '-Platform', 'windows/amd64')
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if (@(Get-RulesCalls $calls).Count -ne 0) { $p.Add('An ssh of a windows/amd64 host names agentspace-codex-rules') }
  Add-RowProblems $p $calls @('ssh:sync', 'scp', 'scp', 'ssh:sync', 'ssh:sync', 'scp')
  Write-HpProblems "${sy}: a windows/amd64 host's sync makes no call of row 6a: its ssh and scp calls are rows 1 to 6 alone, with no localswim receipt and no go (plant cr5-rules-on-windows)" $p
}

Exit-ConformanceRun
