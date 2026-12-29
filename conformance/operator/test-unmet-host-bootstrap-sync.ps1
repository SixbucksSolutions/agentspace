#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `bootstrap` and of `sync -Host` (docs/operator.md, "bootstrap", "sync",
# "How the operator reaches a host", "The operator's folder, one per command", "Which checks show it"), run through
# the test seam. Card #0156 (E0.07-T04-S02), and #0652 (E1.19-T02-S01), which gave both the two connections of a
# set-up. `sync -All` is in test-unmet-host-bootstrap-sync-all.ps1.
#
# EXPECTED TO FAIL AGAINST A BUILD BEFORE #0652, which copies box/system to a staging folder and runs the bootstrap
# over ssh. A build of #0652 MUST pass every result line.
#
# What it does: each case makes its own throwaway home (the harness's, with a throwaway CA) holding a host registry
# with swimcoach's host and one other host, both with an instance ID, and the stand-ins of
# conformance/operator/host-provision-common.ps1: an `aws` that reports a running instance launched long ago, an `ssh`
# that records its arguments and its standard input and answers a set-up's connections, an `scp` and a `go` that record
# their arguments. `go` is found through a PATH of the check's own, so no case starts the real `go`. A sync builds the
# localswim CLI only when C:\Projects\localswim exists, and the `go` stand-in runs with that folder as its working
# folder, so a case that shows the build MUST report SKIPPED, naming the folder, when the folder is absent. That is one
# Test-Path -PathType Container on it; no case lists, reads or writes anything in it.
#
#   1. `bootstrap -Host <project>`: one connection, whose archive names the step `bootstrap` alone, no copy and no
#      build, the host's stderr passed through, `Bootstrapped: <id>`, a failed step and a lost connection, `-Quiet`, and
#      the CA checked first.
#   2. `sync -Host <project>` with a CLAUDE.md, a localswim receipt and a `go`: the set-up's connection with the steps of
#      a sync, the localswim connection, the push; the archive's own files; the step that fails; the folder removed.
#   3. A Windows host: each connection is one `scp` and one ssh in the encoded form, and the archive is flat.
# What a lost connection and each line of the host's give is in test-unmet-host-provision-failures.ps1.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every AWS
# credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing, if
# it does not. A failure reason never quotes the program's output. `ssh-keygen` has no seam (operator.md, Q30): the real
# `ssh-keygen.exe` makes the operator's key and certificate against the throwaway CA. What the seam cannot reach, a real
# key exchange, a real `go build` and sshd's trust of the CA, is for a live check.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-bootstrap-sync.ps1
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'
$bs = 'operator.md#bootstrap'
$sy = 'operator.md#sync'
$alias = 'agentspace-host.agentspace'
$winAlias = 'agentspace-host.agentspace.windows-amd64'
$win = 'windows/amd64'
$skipLine = 'Skipping the localswim CLI: Go or C:\Projects\localswim is missing on the laptop.'

function Initialize-Setup($H, $S, [hashtable]$Scenario = @{}) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @((New-HpRecord 'agentspace' 'ready' $script:HpHostId '2026-01-01T00:00:00Z')))
  Set-BootstrapScenario $H $S $Scenario
}
function Initialize-WinSetup($H, $S, [hashtable]$Scenario = @{}) {
  $record = '{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"ready","instance_id":"' + $script:HpHostId + '","instance_type":"m8a.4xlarge","last_attempt_at":"2026-01-01T00:00:00Z"}'
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @($record))
  Set-BootstrapScenario $H $S (@{ zone = $script:HpWindowsZone } + $Scenario)
}
function Set-BootstrapScenario($H, $S, [hashtable]$Scenario) {
  $sc = @{ aws = @{ 'ec2 describe-instances' = @((New-HpDescribe)) } }
  foreach ($k in $Scenario.Keys) { $sc[$k] = $Scenario[$k] }
  Set-HpScenario -H $H -S $S -Scenario $sc
}
$winEnv = @{ AGENTSPACE_TIMEZONE = $script:HpWindowsZone }
# The count of each word of a sequence, for a run whose connections are open at once, so that no order is asked of
# those that overlap.
function Add-CountProblems($P, $Calls, [string[]]$Want) {
  $got = @(Get-HpSequence $Calls | Sort-Object)
  $exp = @($Want | Sort-Object)
  if (($got -join ',') -cne ($exp -join ',')) { $P.Add("The calls are not those of $($Want -join ','): they are $(ConvertTo-HpMasked ((Get-HpSequence $Calls) -join ','))") }
}
function Add-BeforeProblem($P, $Calls, [string]$First, [string]$Then) {
  $seq = @(Get-HpSequence $Calls)
  $a = [Array]::IndexOf($seq, $First); $b = [Array]::IndexOf($seq, $Then)
  if ($a -lt 0 -or $b -lt 0 -or $a -gt $b) { $P.Add("$First did not come before $Then") }
}
$dsc = 'aws ec2 describe-instances'

# ---- 1. bootstrap -Host <project> -----------------------------------------------------------------------------
Invoke-HpInHome -Name "${bs}: bootstrap -Host" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-Setup $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind bootstrap); err = "host-err`n" }) }
  # A laptop that could build the board program and push its token, so that a bootstrap which did either would show it.
  New-HpFakeLocalswim -H $h | Out-Null
  $hostsBefore = Get-HpFileBytes (Get-HpHostsFile $h)
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace') -WithGo
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stdout -cne '') { $p.Add('Stdout is not empty: the host''s protocol lines are the program''s to read') }
  if ($lines -cnotcontains 'host-err') { $p.Add('The host''s own stderr did not pass through') }
  $iReady = [Array]::IndexOf($lines, "Ready: $($script:HpHostId)")
  $iDone = [Array]::IndexOf($lines, "Bootstrapped: $($script:HpHostId)")
  if (-not (0 -le $iReady -and $iReady -lt $iDone)) { $p.Add('stderr does not hold Ready: <id> and then Bootstrapped: <id>') }
  Write-HpProblems "${bs}: bootstrap -Host starts the host, takes its set-up and prints Bootstrapped: <id>: exit 0, nothing on stdout, the host's stderr passed through (plant ya1-bootstrap-no-line)" $p

  $p = New-HpProblems
  Add-CountProblems $p $calls @($dsc, $dsc, 'ssh:setup')
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $alias)) { $p.Add($m) }
  Write-HpProblems "${bs}: bootstrap makes the one set-up connection, ssh -o ClearAllForwardings=yes -o ConnectTimeout=120 agentspace-host.<project> <command>, and no copy, no build, no localswim connection and no push (W2, W3; plants ya2-bootstrap-builds, ya3-bootstrap-pushes)" $p

  $p = New-HpProblems
  $bytes = @(Get-HpSentBytes $s $calls)
  if ($bytes.Count -ge 1) { foreach ($m in (Get-HpArchiveProblems -H $h -Bytes $bytes[0] -ClaudeMd $null -Kind bootstrap)) { $p.Add($m) } } else { $p.Add('No set-up connection was made') }
  Write-HpProblems "${bs}: the connection's bytes are the archive with the step bootstrap alone and the repository's own scripts and files (W1, W2; plant ya4-bootstrap-all-steps)" $p

  $p = New-HpProblems
  $aws = @($calls | Where-Object { $_['kind'] -eq 'aws' })
  if (@($aws | Where-Object { (Get-HpCallName $_) -ne $dsc }).Count -gt 0) { $p.Add('bootstrap made an AWS call other than the start and wait''s') }
  if (@($aws | Where-Object { $_['a'] -notcontains $script:HpHostId }).Count -gt 0) { $p.Add('An AWS call does not name the host''s instance') }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpHostsFile $h)) $hostsBefore)) { $p.Add('The registry was written: bootstrap writes no record') }
  foreach ($f in 'id_ed25519', 'id_ed25519-cert.pub') { if (-not (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') $f) -PathType Leaf)) { $p.Add("hosts\agentspace\$f was not made") } }
  if (-not (Test-Path -LiteralPath (Get-HpAliasFile $h $alias) -PathType Leaf)) { $p.Add('The host''s operator alias was not written') }
  if (@(Get-HpOperatorFolders $h).Count -ne 0) { $p.Add('A folder under operator\ was left after the command ended') }
  Write-HpProblems "${bs}: bootstrap starts the host with its own instance ID and nothing else from AWS, writes no record, and makes the operator's key, certificate and alias for the host" $p

  Set-BootstrapScenario $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind bootstrap -FailAt 'bootstrap' -Why 'it ended with exit code 7') }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace')
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  $last = if ($lines.Count) { $lines[-1] } else { '' }
  if (-not ($last.StartsWith('agentspace: ') -and $last -match '(?i)bootstrap' -and $last.Contains("'bootstrap'") -and $last.Contains('it ended with exit code 7'))) { $p.Add('The last line of stderr does not say that the bootstrap failed at its step ''bootstrap'', with the host''s reason') }
  if ($lines | Where-Object { $_ -like 'Bootstrapped:*' }) { $p.Add('Bootstrapped was printed') }
  Write-HpProblems "${bs}: a step that fails fails bootstrap with exit 1, a message that names the step and the reason, and no Bootstrapped line (W8, W9; plant ya5-bootstrap-exit-0)" $p

  Set-BootstrapScenario $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind bootstrap -Upto 'bootstrap'); code = 255 }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace') -Timeout 600
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  if (@(Get-HpSetupCalls $calls).Count -ne 4) { $p.Add("There were $(@(Get-HpSetupCalls $calls).Count) connections, not 4") }
  if ($lines | Where-Object { $_ -like 'Bootstrapped:*' }) { $p.Add('Bootstrapped was printed') }
  Write-HpProblems "${bs}: a connection that is lost every time is made 4 times and then fails bootstrap, exit 1 (W9; plant ya6-bootstrap-one-try)" $p

  Set-BootstrapScenario $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind bootstrap); err = "host-err`n" }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace', '-Quiet')
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ($r.Stderr -match 'Bootstrapped:|Ready:') { $p.Add('-Quiet left a progress message') }
  if ((Get-HpLines $r.Stderr) -cnotcontains 'host-err') { $p.Add('-Quiet suppressed the host''s own stderr') }
  Write-HpProblems "${bs}: -Quiet prints no progress line and still passes the host's stderr through" $p
}

# ---- 1b. The CA check comes first ------------------------------------------------------------------------------------
Invoke-HpInHome -Name "${bs}: the CA is checked first" -Body {
  param($h, $s)
  Initialize-Setup $h $s
  Remove-HpPath -H $h -Path (Join-Path $h.UserProfile '.agentspace\ca')
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  if (@($calls | Where-Object { $_['kind'] -in 'ssh', 'scp' }).Count -ne 0) { $p.Add('An ssh or scp was started with no CA') }
  if ($lines.Count -eq 0 -or $lines[-1] -notmatch '^agentspace: .+agentspace_ca does not exist; run ca\.$') { $p.Add('The last line of stderr is not the CA check''s own message: agentspace: <key> does not exist; run ca.') }
  if (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') 'id_ed25519')) { $p.Add('A key was made before the CA was checked') }
  Write-HpProblems "${bs}: the CA is checked before the operator's key is made, so a missing CA fails with ca's message before any ssh (How the operator reaches a host)" $p
}

# ---- 1c. bootstrap of a Windows host ---------------------------------------------------------------------------------
Invoke-HpInHome -Name "${bs}: bootstrap of a windows/amd64 host" -Body {
  param($h, $s)
  Initialize-WinSetup $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Platform $win -Kind bootstrap) }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('bootstrap', '-Host', 'agentspace', '-Platform', $win) -Extra $winEnv
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  if ((Get-HpLines $r.Stderr) -cnotcontains "Bootstrapped: $($script:HpHostId)") { $p.Add('Bootstrapped: <id> was not printed') }
  Add-CountProblems $p $calls @($dsc, $dsc, 'scp:setup', 'ssh:setup')
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $winAlias -Platform $win)) { $p.Add($m) }
  $bytes = @(Get-HpSentBytes $s $calls -Platform $win)
  if ($bytes.Count -ge 1) { foreach ($m in (Get-HpArchiveProblems -H $h -Bytes $bytes[0] -ClaudeMd $null -Platform $win -Kind bootstrap)) { $p.Add($m) } }
  Write-HpProblems "${bs}: bootstrap of a windows/amd64 host is one scp of the archive and one ssh in the encoded form, the archive flat with the steps of a bootstrap (W2, W4; plants ya7-windows-on-stdin, ya8-windows-bootstrap-rules)" $p
}

# ---- 2. sync -Host <project> ----------------------------------------------------------------------------------------
Invoke-HpInHome -Name "${sy}: sync -Host of a linux host" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-Setup $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind sync); err = "host-err`n" }) }
  New-HpClaudeMd $h
  New-HpFakeLocalswim -H $h | Out-Null
  $hostsBefore = Get-HpFileBytes (Get-HpHostsFile $h)
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace') -WithGo
  $calls = @(Get-HpCalls $s)
  $lines = Get-HpLines $r.Stderr

  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-CountProblems $p $calls @($dsc, $dsc, 'ssh:setup', 'go', 'ssh:localswim', 'ssh:push')
  Add-BeforeProblem $p $calls 'ssh:setup' 'ssh:push'
  Add-BeforeProblem $p $calls 'go' 'ssh:localswim'
  if (@($calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'] -ccontains 'ssm' }).Count -ne 0) { $p.Add('sync made a Session Manager call: the patch wait is in the host''s script') }
  Write-HpProblems "${sy}: sync -Host starts the host, then sends the set-up's connection and the localswim CLI's and pushes the token, with no staging folder, no scp and no Session Manager call (W2, W9; plant ya10-sync-no-localswim)" $p

  $p = New-HpProblems
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $alias)) { $p.Add($m) }
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $alias -Class localswim)) { $p.Add($m) }
  $push = @($calls | Where-Object { $_['class'] -eq 'push' })
  if ($push.Count -eq 1 -and (@($push[0]['a'])[0..4] -join ' ') -cne "-o ClearAllForwardings=yes -o BatchMode=yes $alias") { $p.Add('The push''s ssh is not -o ClearAllForwardings=yes -o BatchMode=yes <alias> <command>') }
  $bytes = @(Get-HpSentBytes $s $calls)
  if ($bytes.Count -ge 1) { foreach ($m in (Get-HpArchiveProblems -H $h -Bytes $bytes[0] -ClaudeMd "A made-up instruction file.`n" -Kind sync)) { $p.Add($m) } }
  Write-HpProblems "${sy}: every ssh of sync names the host's alias, and the archive holds the steps install, patch, swap and rules with the repository's own files and the laptop's CLAUDE.md (W1 to W3; plants ya11-sync-all-steps, ya12-sync-no-rules)" $p

  $p = New-HpProblems
  $goCall = @($calls | Where-Object { $_['kind'] -eq 'go' }) | Select-Object -First 1
  if ($goCall) {
    $out = $goCall['a'][([Array]::IndexOf($goCall['a'], '-o') + 1)]
    if ((@($goCall['a']) -join ' ') -cne "build -trimpath -ldflags=-s -w -o $out ./cmd/localswim") { $p.Add('The build is not exactly go build -trimpath -ldflags=-s -w -o <out> ./cmd/localswim') }
    if ($goCall['goenv']['GOOS'] -cne 'linux' -or $goCall['goenv']['GOARCH'] -cne 'arm64' -or $goCall['goenv']['CGO_ENABLED'] -cne '0') { $p.Add('The build is not run with GOOS=linux, GOARCH=arm64 and CGO_ENABLED=0') }
    if ($null -eq (Get-HpOperatorHex $h $out)) { $p.Add('The build is not under %USERPROFILE%\.agentspace\operator\<32 lowercase hex>\') }
  } else { $p.Add('go was not started') }
  $cli = @(Get-HpSentBytes $s $calls -Class localswim)
  if ($cli.Count -ge 1) {
    try {
      $m = [IO.MemoryStream]::new()
      $g = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new([byte[]]$cli[0]), [IO.Compression.CompressionMode]::Decompress)
      try { $g.CopyTo($m) } finally { $g.Dispose() }
      if ([Text.Encoding]::ASCII.GetString($m.ToArray()) -cne 'fake localswim build') { $p.Add('The localswim connection''s input is not the gzip''d file the build wrote') }
    } catch { $p.Add('The localswim connection''s input is not gzip''d') }
  } else { $p.Add('No connection was given the CLI gzip''d') }
  if (@(Get-HpOperatorFolders $h).Count -ne 0) { $p.Add('A folder under operator\ was left after the command ended') }
  Write-HpProblems "${sy}: sync builds the localswim CLI as go build -trimpath -ldflags=-s -w -o <out> ./cmd/localswim for linux/arm64 in one operator\<hex>\ folder, sends it gzip'd, and removes the folder (plant ya13-localswim-not-gzipped)" $p

  $p = New-HpProblems
  if ($lines -cnotcontains 'host-err') { $p.Add('The host''s own stderr did not pass through') }
  foreach ($want in "Ready: $($script:HpHostId)", 'Building the localswim CLI for linux/arm64...', 'Installed the localswim CLI.', 'Sending the localswim Bot token to the instance...') { if ($lines -cnotcontains $want) { $p.Add("stderr has no line '$want'") } }
  if (@($calls | Where-Object { $_['kind'] -eq 'aws' -and $_['a'] -notcontains $script:HpHostId }).Count -gt 0) { $p.Add('An AWS call does not name this host''s instance') }
  foreach ($f in 'id_ed25519', 'id_ed25519-cert.pub') { if (-not (Test-Path -LiteralPath (Join-Path (Get-HpHostFolder $h 'agentspace') $f) -PathType Leaf)) { $p.Add("hosts\agentspace\$f was not made") } }
  if (-not (Test-Path -LiteralPath (Get-HpAliasFile $h $alias) -PathType Leaf)) { $p.Add('The host''s operator alias was not written') }
  if (-not (Test-HpSameBytes (Get-HpFileBytes (Get-HpHostsFile $h)) $hostsBefore)) { $p.Add('The registry was written: sync writes no record') }
  Write-HpProblems "${sy}: sync prints its progress lines, names only this host's instance to AWS, makes the operator's key, certificate and alias for the host, and writes no record" $p
}

# ---- 2b. A sync with nothing to build, and one whose step fails ------------------------------------------------------
Invoke-HpInHome -Name "${sy}: sync without go, and a failed step" -Body {
  param($h, $s)
  Initialize-Setup $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind sync) }) }
  New-HpFakeLocalswim -H $h | Out-Null
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-CountProblems $p $calls @($dsc, $dsc, 'ssh:setup', 'ssh:push')
  if ((Get-HpLines $r.Stderr) -cnotcontains $skipLine) { $p.Add('The skip line of the localswim CLI is not printed') }
  Write-HpProblems "${sy}: with no go the localswim connection is not made, the skip line is printed once, and sync exits 0 (W9; plant ya10-sync-no-localswim)" $p

  Set-BootstrapScenario $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Kind sync -FailAt 'swap' -Why 'it ended with exit code 5') }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace')
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  $last = if ($lines.Count) { $lines[-1] } else { '' }
  if (-not ($last.StartsWith('agentspace: ') -and $last -match '(?i)\bsync\b' -and $last.Contains("'swap'") -and $last.Contains('it ended with exit code 5'))) { $p.Add('The last line of stderr does not say that the sync failed at its step ''swap'', with the host''s reason') }
  Write-HpProblems "${sy}: a step that fails fails sync with exit 1 and a message that says sync, the step and the reason (W8, W9; plant ya14-sync-said-setup)" $p
}

# ---- 2b2. A host that no connection reaches --------------------------------------------------------------------------
foreach ($verb in 'sync', 'bootstrap') {
  Invoke-HpInHome -Name "${sy}: $verb of a host that ssh cannot reach" -Body {
    param($h, $s)
    Initialize-Setup $h $s @{ setup = @(@{ lines = @(); code = 255 }) }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $r = Invoke-HpOperator -H $h -S $s -Arguments @($verb, '-Host', 'agentspace') -Timeout 900
    $took = [int]$watch.Elapsed.TotalSeconds
    $lines = Get-HpLines $r.Stderr
    $p = New-HpProblems
    Add-HpRunProblems $p $r 1
    $count = @(Get-HpSetupCalls @(Get-HpCalls $s)).Count
    if ($count -ne 2) { $p.Add("There were $count connections, not 2") }
    $last = if ($lines.Count) { $lines[-1] } else { '' }
    if (-not ($last.Contains("at its step 'connect': the host said nothing, and the last connection ended with exit code 255."))) { $p.Add('The last line of stderr does not say that the host said nothing') }
    if ($took -gt 90) { $p.Add("It took $took seconds, more than 90") }
    Write-Output "INFO ${verb} of a host that ssh cannot reach ended after $took seconds"
    Write-HpProblems "${sy}: $verb of a host that gives no connection a line ends at the second one, exit 1, within 90 seconds (plant ya25-unheard-ten-minutes)" $p
  }
}

# ---- 2c. A lost run whose steps overlap -----------------------------------------------------------------------------
Invoke-HpInHome -Name "${sy}: a windows/amd64 sync that is lost with two steps at work" -Body {
  param($h, $s)
  Initialize-WinSetup $h $s @{ setup = @(@{ lines = @('begun 1', 'step node', 'step gh'); code = 255 }) }
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace', '-Platform', $win) -Extra $winEnv -Timeout 600
  $lines = Get-HpLines $r.Stderr
  $p = New-HpProblems
  Add-HpRunProblems $p $r 1
  $last = if ($lines.Count) { $lines[-1] } else { '' }
  if (-not ($last.StartsWith('agentspace: ') -and $last.Contains("at its steps 'node' and 'gh'"))) { $p.Add('The last line of stderr does not name both steps that were at work, as at its steps ''node'' and ''gh''') }
  Write-HpProblems "${sy}: a run whose connections are all lost while two steps are at work names both (W8; plant ya24-last-step-alone)" $p
}

# ---- 3. sync of a Windows host ---------------------------------------------------------------------------------------
Invoke-HpInHome -Name "${sy}: sync of a windows/amd64 host" -NeedsLocalswim -Body {
  param($h, $s)
  Initialize-WinSetup $h $s @{ setup = @(@{ lines = @(Get-HpSetupLines -Platform $win -Kind sync) }) }
  New-HpClaudeMd $h
  New-HpFakeLocalswim -H $h | Out-Null
  $r = Invoke-HpOperator -H $h -S $s -Arguments @('sync', '-Host', 'agentspace', '-Platform', $win) -WithGo -Extra $winEnv
  $calls = @(Get-HpCalls $s)
  $p = New-HpProblems
  Add-HpRunProblems $p $r 0
  Add-CountProblems $p $calls @($dsc, $dsc, 'scp:setup', 'ssh:setup', 'go', 'scp:localswim', 'ssh:localswim', 'ssh:push')
  Add-BeforeProblem $p $calls 'scp:setup' 'ssh:setup'
  Add-BeforeProblem $p $calls 'scp:localswim' 'ssh:localswim'
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $winAlias -Platform $win)) { $p.Add($m) }
  foreach ($m in (Get-HpConnectionProblems -S $s -Calls $calls -Alias $winAlias -Platform $win -Class localswim)) { $p.Add($m) }
  $bytes = @(Get-HpSentBytes $s $calls -Platform $win)
  if ($bytes.Count -ge 1) { foreach ($m in (Get-HpArchiveProblems -H $h -Bytes $bytes[0] -ClaudeMd "A made-up instruction file.`n" -Platform $win -Kind sync)) { $p.Add($m) } }
  $goCall = @($calls | Where-Object { $_['kind'] -eq 'go' }) | Select-Object -First 1
  if ($goCall -and ($goCall['goenv']['GOOS'] -cne 'windows' -or $goCall['goenv']['GOARCH'] -cne 'amd64')) { $p.Add('The build is not for windows/amd64') }
  if (@(Get-HpOperatorFolders $h).Count -ne 0) { $p.Add('A folder under operator\ was left after the command ended') }
  Write-HpProblems "${sy}: sync of a windows/amd64 host is one scp and one ssh for each connection, the archive flat with the steps of a sync, the localswim CLI built for windows/amd64 (W2, W4, W10; plant ya7-windows-on-stdin)" $p
}

Exit-ConformanceRun
