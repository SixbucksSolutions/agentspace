#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `deploy`, `bootstrap`, `sync`, `up` and `grow` on `windows/amd64`: W23 to
# W27 of docs/conformance.md, "The operator's Windows cases" (docs/operator.md, "deploy", "bootstrap", "sync",
# "What up waits for", "The set-up over two connections", "grow", "The platform seam", "Windows hosts", "The remote command on
# Windows"; D44, D94, D96, D97). Card #0262 (E0.12-T04-S02), from #0253's plan.
#
#   W23  `deploy` for a stack that does not exist reads the image parameter once, then passes the stack
#        `agentspace-windows-amd64-host-<project>`, `HostName`, `ImageId`, `RootVolumeGiB=100`, `HostOs=windows`
#        and `InstanceType=m8a.4xlarge` last (the given type with `-InstanceType`), each one argument; for a
#        stack that exists, no read and no parameter; a `stack-parameters.json` naming `HostOs` is refused; no
#        line the operator prints holds the image ID.
#   W24  `bootstrap` sends the archive with the bootstrap's steps by one scp and runs it by one ssh in the encoded
#        form of at most 8,191 characters, with an empty stdin and no second connection; a step that fails and an
#        archive the host refuses fail it by name.
#   W25  `sync` builds the localswim CLI for windows/amd64, sends box\windows, the CA's public key and CLAUDE.md
#        with the sync's steps over one connection and the built CLI over a second, and pushes. `sync -All` builds
#        once for each platform present and sends each host its own platform's files. A step that fails passes the
#        host's lines on as they are, with no CLIXML, and a patch run that failed is one warning (#0556, #0652).
#   W26  `up`'s patch check sends the PowerShell document, its parameters one JSON argument, the command naming
#        PowerShell 7 by its full path; the answers and the phase message; a Linux host is sent the shell document.
#   W27  `grow` on a Windows host: the same AWS calls with the host's own volume (100 GiB for a new one), its
#        online step an encoded remote command that names no `growpart` or `resize2fs`, and the shared refusals.
#
# EXPECTED TO FAIL AGAINST v0.11's OPERATOR, which has no -Platform and refuses a registry record holding
# `platform`: every case reports a FAIL there, each by its own assertion. A v0.12 build MUST pass every result.
#
# What it does: it runs the operator in a throwaway home with stand-ins for `aws`, `ssh`, `scp` and `go` that log
# every call (conformance/operator/host-commands-common.ps1 and windows-common.ps1), a host registry that the case
# writes, and the home's throwaway CA. No stand-in is a Windows host: a case reads the arguments the operator
# passes and the files it writes, and never what a host does with them. `sync`'s build runs only when
# C:\Projects\localswim exists (docs/operator.md, sync, step 7), so a case that shows the build reports SKIPPED,
# naming the folder, when it is absent. That is one Test-Path -PathType Container on it; no case lists, reads or
# writes anything in it, and the `go` stand-in does not build.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every instance and image ID is made up, the token is a made-up one that the ssh stand-in looks for
# and never prints, and a failure reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-windows-deploy-sync.ps1
. (Join-Path $PSScriptRoot 'windows-common.ps1')

$ErrorActionPreference = 'Stop'

Invoke-HostFile -FileName 'test-unmet-windows-deploy-sync.ps1' -Push -Body {
  param($fx)
  # A Windows host's connection is one scp of the bytes, then one ssh that reads the copy (docs/operator.md, "The
  # set-up over two connections"). The copy is removed from this laptop once it is made, so the scp stand-in keeps one.
  $copyKept = 'if ($a.Count -ge 2 -and $a[$a.Count - 1] -cmatch '':\.agentspace-(setup|localswim)-[a-z0-9]{10}\.(tgz|gz)$'') { Copy-Item -LiteralPath $a[$a.Count - 2] -Destination (Join-Path $dir (($a[$a.Count - 1] -split '':'')[-1])) }'
  $script:WnScpScript = $script:WnScpScript.Replace('$up = $env:USERPROFILE', "$copyKept`n`$up = `$env:USERPROFILE")
  [void](Initialize-WnStandIns)

  Set-WnTokenNeedle $fx.Token
  $project = 'example'
  $wn = 'windows/amd64'
  $idW = $script:WnIdWin; $idL = $script:WnIdAmd
  $stackW = Get-WnStack $project $wn
  $aliasW = Get-WnAlias $project $wn
  $image = $script:WnImage
  $patchCheck = "& 'C:\Program Files\PowerShell\7\pwsh.exe' -NoProfile -NonInteractive -File C:\ProgramData\agentspace\agentspace-patch-check.ps1"
  $logHint = "cat C:/ProgramData/agentspace/patch.log"
  $withGo = @{ AGENTSPACE_TIMEZONE = 'Mountain Standard Time' }
  $noPush = @{ AGENTSPACE_NESTED = '1' }
  $recentLaunch = { Format-WnAwsTime ((Get-WnNow).AddMinutes(-2)) }
  # One Windows host that is ready, running and launched long ago, and swimcoach's host.
  $seedWin = {
    Remove-WnLeases
    Set-HostsRecords @((New-BoxRecord), (New-WnRecord -Project $project -Platform $wn -State 'ready' -InstanceId $script:WnIdWin))
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdWin -Type (Get-WnType $wn) -Size 100) (Get-HealthyAnswers -Id $script:IdBox) (Get-QuietStack $stackW))
  }

  # ============ W23: deploy passes the Windows image and type at creation alone ============
  $s23 = 'operator.md#deploy'
  $ca = ([IO.File]::ReadAllText((Join-Path $fx.CaDir 'agentspace_ca.pub')).Trim() -split '\s+')[0..1] -join ' '
  $key = $fx.PubKey
  $sub = "SubnetId=$($fx.SubnetValue)"; $vpc = "VpcId=$($fx.VpcValue)"
  $createOverrides = @("SshPublicKey=$key", $sub, $vpc, "HostName=$stackW", "CaPublicKey=$ca", "ImageId=$image", 'RootVolumeGiB=100', 'HostOs=windows')
  $deploying = "Deploying stack '$stackW' in us-east-2..."
  $noInstanceId = "agentspace: Stack '$stackW' has no InstanceId output."
  $creatingBytes = Get-HostsBytes @((New-BoxRecord), (New-WnRecord -Project $project -Platform $wn -State 'creating' -LastAttempt '2026-01-01T00:00:00Z'))
  # A Windows host whose record exists, and whose stack is answered by $Steps (its existence check, then step 5's read).
  function Set-WnStackCase($Steps, [hashtable]$More = @{}) {
    Set-HostsFile $creatingBytes
    Set-AwsScenario (Merge-Scenario @{ "cloudformation describe-stacks $stackW" = @($Steps) } $More)
  }
  $noOutput = New-Step (New-StackDoc -StackName $stackW)
  $noImageInOutput = { param($run) foreach ($t in @($run.Stdout, $run.Stderr)) { if ($t.Contains($image)) { 'A line the operator printed holds the image ID' } } }
  Test-HostCase "${s23}: W23 deploy -Host <project> -Platform windows/amd64 for a stack that does not exist reads the image parameter once, then passes the stack, HostName, ImageId, RootVolumeGiB=100, HostOs=windows and InstanceType=m8a.4xlarge last, each one argument (plants wt1-win-new-host-xlarge, wd1-win-root-64, wd2-win-root-default)" @('deploy', '-Host', $project, '-Platform', $wn) @{
    Exit = 1; Stderr = (Join-Lines @((Get-NoSharedLine), $deploying, $noInstanceId))
    Calls = @((Get-CallStack $stackW), (Get-WnCallGetParameter $script:WnImageParameter), (Get-CallShared), (Get-WnDeployCall $stackW ($createOverrides + 'InstanceType=m8a.4xlarge')), (Get-CallStack $stackW))
    Check = { param($run, $started) & $noImageInOutput $run } } -Setup {
    Set-WnStackCase @((New-Step '' (Get-WnDoesNotExist $stackW) 254), $noOutput) @{ 'ssm get-parameter' = @(Get-WnImageAnswer $image) }
  }
  Test-HostCase "${s23}: W23 deploy -Host <project> -Platform windows/amd64 -InstanceType <type> of a new stack passes InstanceType=<type> last in place of the platform's type (plants wd1-win-root-64, wd2-win-root-default)" @('deploy', '-Host', $project, '-Platform', $wn, '-InstanceType', 'm8a.8xlarge') @{
    Exit = 1
    Calls = @((Get-CallStack $stackW), (Get-WnCallGetParameter $script:WnImageParameter), (Get-CallShared), (Get-WnDeployCall $stackW ($createOverrides + 'InstanceType=m8a.8xlarge')), (Get-CallStack $stackW))
    Check = { param($run, $started) & $noImageInOutput $run } } -Setup {
    Set-WnStackCase @((New-Step '' (Get-WnDoesNotExist $stackW) 254), $noOutput) @{ 'ssm get-parameter' = @(Get-WnImageAnswer $image) }
  }
  foreach ($status in 'CREATE_COMPLETE', 'UPDATE_COMPLETE') {
    $st = $status
    Test-HostCase "${s23}: W23 deploy -Host <project> -Platform windows/amd64 for a stack in $st reads no image parameter and passes no ImageId, RootVolumeGiB or HostOs: no parameter at all, every parameter's previous value (plant ds03-update-default)" @('deploy', '-Host', $project, '-Platform', $wn) @{
      Exit = 1; Stderr = (Join-Lines @($deploying, $noInstanceId))
      Calls = @((Get-CallStack $stackW), (Get-WnDeployCall $stackW), (Get-CallStack $stackW))
      Check = { param($run, $started) & $noImageInOutput $run } } -Setup {
      Set-WnStackCase @((New-Step (New-StackDoc -StackName $stackW -Status $st)))
    }
  }
  Test-HostCase "${s23}: W23 a malformed image answer fails deploy before any call that changes anything, with the message that holds no part of the answer" @('deploy', '-Host', $project, '-Platform', $wn) @{
    Exit = 1; Stderr = "agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.`n"
    Calls = @((Get-CallStack $stackW), (Get-WnCallGetParameter $script:WnImageParameter))
    Check = { param($run, $started)
      & $noImageInOutput $run
      if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $creatingBytes)) { 'hosts.json was changed' } } } -Setup {
    Set-WnStackCase @((New-Step '' (Get-WnDoesNotExist $stackW) 254), $noOutput) @{ 'ssm get-parameter' = @(Get-WnImageAnswer 'not-an-image') }
  }
  $paramsWith = { param([string]$Members) '{"version":0,"parameters":{' + $Members + '}}' }
  $hostOsMembers = '"SubnetId":"' + $fx.SubnetValue + '","VpcId":"' + $fx.VpcValue + '","HostOs":"windows"'
  $badMember = {
    param($run, [string]$Member)
    $m = [regex]::Match($run.Stderr.TrimEnd("`n"), '^agentspace: (.+) is not a valid stack parameters file: (.+)\.$')
    if (-not $m.Success) { return 'Stderr is not agentspace: <path> is not a valid stack parameters file: <reason>.' }
    if (-not $m.Groups[2].Value.Contains($Member)) { "The reason does not name $Member" }
    if ($m.Groups[2].Value.Contains("`n")) { 'The reason holds a line break' }
  }
  Test-HostCase "${s23}: W23 a stack parameters file that names HostOs is refused for a new Windows host's stack, before any call that changes anything" @('deploy', '-Host', $project, '-Platform', $wn) @{
    Exit = 1; Calls = @(Get-CallStack $stackW)
    Check = { param($run, $started)
      & $badMember $run 'HostOs'
      if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $creatingBytes)) { 'hosts.json was changed' } } } -Setup {
    Set-WnStackCase @((New-Step '' (Get-WnDoesNotExist $stackW) 254))
    Set-ParamsFile (& $paramsWith $hostOsMembers)
  }

  # ============ W24 and W25: bootstrap and sync set the host up over two connections ============
  # The scp calls of one connection's bytes, `setup` or `localswim`.
  function Get-WsCopies([string]$Class) { @(Get-ScpCalls | Where-Object { [string]@($_.a)[-1] -cmatch ":\.agentspace-$Class-[a-z0-9]{10}\.(tgz|gz)`$" }) }
  # The ssh calls whose script names the copy of one connection, so the push is neither.
  function Get-WsConnections([string]$Class) { @(Get-SshCalls | Where-Object { [string](Get-WnScript (Get-WnRemote $_)) -cmatch "\.agentspace-$Class-[a-z0-9]{10}" }) }
  # The bytes the copy of an scp call held.
  function Get-WsBytes($Copy) {
    $file = Join-Path $fx.Standins (([string]@($Copy.a)[-1] -split ':')[-1])
    if (Test-Path -LiteralPath $file -PathType Leaf) { , [IO.File]::ReadAllBytes($file) } else { $null }
  }
  # What is wrong with the connections of one class: one scp with the options of every connection and then one ssh
  # in the encoded form, which names the copy, with an empty stdin, after the scp.
  function Get-WsConnectionProblems([string]$Class) {
    $copies = @(Get-WsCopies $Class); $ssh = @(Get-WsConnections $Class)
    if ($copies.Count -ne 1 -or $ssh.Count -ne 1) { return "There were $($copies.Count) scp and $($ssh.Count) ssh calls of the $Class connection, not 1 and 1" }
    $ext = if ($Class -ceq 'setup') { 'tgz' } else { 'gz' }
    $ca = @($copies[0].a)
    if ($ca.Count -ne 7 -or ($ca[0..4] -join ' ') -cne '-o ClearAllForwardings=yes -o ConnectTimeout=120 -q') { "The $Class scp is not -o ClearAllForwardings=yes -o ConnectTimeout=120 -q <file> <alias>:<name>" ; return }
    if ($ca[6] -cnotmatch "\A$([regex]::Escape($aliasW)):\.agentspace-$Class-(?<s>[a-z0-9]{10})\.$ext`$") { "The $Class scp does not copy to <alias>:.agentspace-$Class-<10 characters>.$ext"; return }
    $stamp = $Matches.s
    $l = $copies[0].locals[0]
    if ($null -eq $l -or -not $l.exists -or $l.path -cnotmatch "\\\.agentspace\\operator\\[0-9a-f]{32}\\\.agentspace-$Class-$stamp\.$ext`$") { "The $Class copy is not sent from the command's own operator\<hex>\ folder" }
    $a = @($ssh[0].a)
    if ($a.Count -ne 6 -or ($a[0..3] -join ' ') -cne '-o ClearAllForwardings=yes -o ConnectTimeout=120' -or $a[4] -cne $aliasW) { "The $Class ssh is not -o ClearAllForwardings=yes -o ConnectTimeout=120 <alias> <remote command>"; return }
    $cmd = Get-WnRemote $ssh[0]
    foreach ($m in (Get-WnEncodedProblems $cmd "The $Class ssh")) { $m }
    foreach ($m in (Get-WnLeakProblems $cmd "The $Class ssh")) { $m }
    if (-not (Get-WnScript $cmd).Contains(".agentspace-$Class-$stamp")) { "The $Class ssh does not name the copy that was made" }
    $in = Get-FileBytesOrNull (Join-Path $fx.Standins "ssh-stdin-$($ssh[0].n).bin")
    if ($null -eq $in -or $in.Length -ne 0) { "The $Class ssh's stdin was not empty and closed" }
    if ([long]$copies[0].t -ge [long]$ssh[0].t) { "The $Class copy did not come before its ssh" }
    if ($ssh[0].tokenArg -or $ssh[0].tokenEnv -or $ssh[0].tokenFile) { "The token was within reach of the $Class ssh" }
  }
  # The entries of a gzip'd tar, by name in its order, or $null when the bytes are no gzip'd tar.
  function Read-WsArchive([AllowNull()][byte[]]$Bytes) {
    if ($null -eq $Bytes) { return $null }
    try {
      $plain = [IO.MemoryStream]::new()
      $gz = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new($Bytes), [IO.Compression.CompressionMode]::Decompress)
      try { $gz.CopyTo($plain) } finally { $gz.Dispose() }
      $plain.Position = 0
      $tar = [System.Formats.Tar.TarReader]::new($plain)
      $entries = [ordered]@{}
      try {
        while ($null -ne ($e = $tar.GetNextEntry($true))) {
          $m = [IO.MemoryStream]::new()
          if ($null -ne $e.DataStream) { $e.DataStream.CopyTo($m) }
          $entries[$e.Name] = $m.ToArray()
        }
      } finally { $tar.Dispose() }
      $entries
    } catch { return $null }
  }
  # What is wrong with the archive of a Windows host: manifest.json and `steps` first, the steps of the kind of run,
  # then box\windows' files but tests\, the CA's public key line and CLAUDE.md, all at the top, each the
  # repository's own.
  function Get-WsArchiveProblems([string[]]$Steps, [switch]$ClaudeMd) {
    $entries = Read-WsArchive (Get-WsBytes @(Get-WsCopies 'setup')[0])
    if ($null -eq $entries) { return 'The first connection''s copy is not a gzip''d tar' }
    $names = @($entries.Keys)
    if ($names.Count -lt 3 -or $names[0] -cne 'manifest.json' -or $names[1] -cne 'steps') { return 'The archive does not start with manifest.json and steps' }
    $line = [Text.Encoding]::UTF8.GetString($entries['steps'])
    if ($line -cnotmatch '\A[a-z0-9-]+( [a-z0-9-]+)*\n\z' -or (@($line.TrimEnd("`n") -split ' ' | Sort-Object) -join ' ') -cne (@($Steps | Sort-Object) -join ' ')) { "The steps of the archive are not $($Steps -join ' ')" }
    $files = @(Get-ChildItem -LiteralPath (Join-Path $script:WnRepo 'box\windows') -File -Force | ForEach-Object { $_.Name })
    $want = @($files) + 'agentspace_ca.pub' + $(if ($ClaudeMd) { 'CLAUDE.md' })
    if ((@($names | Select-Object -Skip 2 | Sort-Object) -join ' ') -cne (@($want | Sort-Object) -join ' ')) { 'The archive''s other entries are not the files of box\windows but tests\, agentspace_ca.pub and CLAUDE.md, at the top' }
    foreach ($f in $files) {
      if ($entries.Contains($f) -and [BitConverter]::ToString([Security.Cryptography.SHA256]::HashData([byte[]]$entries[$f])).Replace('-', '').ToLowerInvariant() -cne (Get-WnRepoFileSha "box\windows\$f")) { "The archive's $f is not the repository's"; break }
    }
  }

  $s24 = 'operator.md#bootstrap'
  $bootstrap = @('bootstrap', '-Host', $project, '-Platform', $wn)
  $bootstrapSteps = @('powershell-7', 'git', 'uv', 'claude-code', 'node', 'gh', 'tools')
  Test-HostCase "${s24}: W24 bootstrap -Host <project> -Platform windows/amd64 sends the archive with the bootstrap's steps by one scp, runs it by one ssh in the encoded form with an empty stdin, makes no second connection and no push, and prints Bootstrapped: <id> (plant yb-bootstrap-takes-sync-steps)" $bootstrap @{
    Exit = 0; StderrLines = @('Running the toolchain bootstrap on the instance...', "Bootstrapped: $idW"); Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
    Check = { param($run, $started)
      $ssh = @(Get-SshCalls); $scp = @(Get-ScpCalls)
      if ($scp.Count -ne 1 -or $ssh.Count -ne 1) { return "There were $($scp.Count) scp and $($ssh.Count) ssh calls, not 1 and 1" }
      Get-WsConnectionProblems 'setup'
      Get-WsArchiveProblems -Steps $bootstrapSteps } } -Setup $seedWin
  $stepFailed = "agentspace-setup: begun 1`nagentspace-setup: step node`nagentspace-setup: failed node 3 it ended with exit code 100`n"
  Test-HostCase "${s24}: W24 a step that fails on the host fails bootstrap with its name, its reason and the output file, exit 1, and no Bootstrapped line" $bootstrap @{
    Exit = 1; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'; StderrNot = @('Bootstrapped:')
    StderrLines = @("agentspace: The bootstrap of the host failed at its step 'node': it ended with exit code 100. Its output is in C:\ProgramData\agentspace\setup\output on the host.") } -Setup {
    & $seedWin
    Set-ProgramAnswer -Program ssh -Out $stepFailed -Code 1
  }
  Test-HostCase "${s24}: W24 an archive that the host refuses fails bootstrap at its step unpack, with no output file named" $bootstrap @{
    Exit = 1; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'; StderrNot = @('Bootstrapped:', 'setup\output')
    StderrLines = @("agentspace: The bootstrap of the host failed at its step 'unpack': the archive has no manifest.") } -Setup {
    & $seedWin
    Set-ProgramAnswer -Program ssh -Out "agentspace-setup: failed unpack 0 the archive has no manifest`n" -Code 1
  }

  # ============ W25: sync builds the localswim CLI for windows/amd64 and sends box\windows ============
  $s25 = 'operator.md#sync'
  $localswimFolder = 'C:\Projects\localswim'
  $syncSetup = { & $seedWin; Set-WnClaudeMd }
  $syncSteps = @('powershell-7', 'install', 'cloudwatch', 'tools', 'patch', 'rules')
  $building = 'Building the localswim CLI for windows/amd64...'
  if (-not (Test-WnLocalswimFolder)) {
    Write-ConformanceResult -Name "${s25}: W25 sync -Host <project> -Platform windows/amd64 builds and sends over two connections" -Status SKIPPED -Reason "The folder $localswimFolder does not exist on this machine, so sync builds nothing and a case that shows the build cannot run"
    Write-ConformanceResult -Name "${s25}: W25 sync -All over a Linux host and a Windows host builds once for each platform" -Status SKIPPED -Reason "The folder $localswimFolder does not exist on this machine, so sync builds nothing and a case that shows the build cannot run"
  } else {
    Test-HostCase "${s25}: W25 sync -Host <project> -Platform windows/amd64 prints the Windows build line, runs go build with GOOS=windows, GOARCH=amd64 and CGO_ENABLED=0, sends box\windows with the sync's steps, the CA's key and CLAUDE.md over one connection and the built CLI gzip'd over a second, pushes, and sends Run Command nothing (plants yb-sync-takes-bootstrap-steps, yb-windows-no-claude-md)" @('sync', '-Host', $project, '-Platform', $wn) @{
      Exit = 0
      StderrLines = @('Syncing the host...', 'Syncing the host: install...', 'Syncing the host: patch...', 'Sending the localswim Bot token to the instance...')
      StderrNot = @('Set up:', 'Patched:', 'Copying box/'); Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
      Check = { param($run, $started)
        foreach ($line in $building, 'Installed the localswim CLI.') { if (@($run.Stderr -split "`n" | Where-Object { $_ -ceq $line }).Count -ne 1) { "The line '$line' was not printed once" } }
        $ssh = @(Get-SshCalls); $scp = @(Get-ScpCalls)
        if ($scp.Count -ne 2 -or $ssh.Count -ne 3) { return "There were $($scp.Count) scp and $($ssh.Count) ssh calls, not 2 and 3 (two connections and the push)" }
        Get-WsConnectionProblems 'setup'
        Get-WsConnectionProblems 'localswim'
        Get-WsArchiveProblems -Steps $syncSteps -ClaudeMd
        $push = @($ssh | Where-Object { $_.a -contains 'BatchMode=yes' })
        if ($push.Count -ne 1) { 'There is not one push' }
        elseif (@(Get-WsConnections 'setup').Count -eq 1 -and [long]$push[0].t -le [long]@(Get-WsConnections 'setup')[0].t) { 'The push did not come after the first connection' }
        if (@(Get-WnSends).Count -ne 0) { 'sync sent a Run Command; the patch run is waited for on the host' }
        $go = @(Get-WnGoCalls)
        if ($go.Count -ne 1) { return "go was started $($go.Count) times, not once" }
        $ga = @($go[0].a)
        if ($ga.Count -ne 6 -or $ga[0] -cne 'build' -or $ga[1] -cne '-trimpath' -or $ga[2] -cne '-ldflags=-s -w' -or $ga[3] -cne '-o' -or $ga[5] -cne './cmd/localswim') { 'The build is not exactly go build -trimpath -ldflags=-s -w -o <out> ./cmd/localswim' }
        elseif ($ga[4] -cnotmatch '\\\.agentspace\\operator\\[0-9a-f]{32}\\localswim-windows-amd64\.exe$') { 'The build''s output is not localswim-windows-amd64.exe in the command''s own folder' }
        if ($go[0].goenv.GOOS -cne 'windows' -or $go[0].goenv.GOARCH -cne 'amd64' -or $go[0].goenv.CGO_ENABLED -cne '0') { 'The build is not run with GOOS=windows, GOARCH=amd64 and CGO_ENABLED=0' }
        $sent = Get-WsBytes @(Get-WsCopies 'localswim')[0]
        $text = ''
        try { $gz = [IO.Compression.GZipStream]::new([IO.MemoryStream]::new([byte[]]$sent), [IO.Compression.CompressionMode]::Decompress); $m = [IO.MemoryStream]::new(); $gz.CopyTo($m); $gz.Dispose(); $text = [Text.Encoding]::UTF8.GetString($m.ToArray()) } catch { }
        if ($text -cne 'fake localswim build') { 'The second copy is not the built file, gzip''d' }
        if ((Test-Path -LiteralPath $fx.OperatorDir) -and @(Get-ChildItem -LiteralPath $fx.OperatorDir -Force | Where-Object { $_.Name -cmatch '^[0-9a-f]{32}$' }).Count -gt 0) { 'A folder was left under operator\' } } } -Setup $syncSetup -Environment $withGo
    # sync -All over swimcoach's host, a Linux host and a Windows host.
    Test-HostCase "${s25}: W25 sync -All over a Linux host and a Windows host builds once for each platform present, sends each Linux host its archive on stdin and the Windows host its own by scp, each with its platform's files (plant yb-archive-for-one-platform)" @('sync', '-All') @{
      Exit = 0; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
      Check = { param($run, $started)
        $built = @(Get-WnGoCalls | ForEach-Object { "$($_.goenv.GOOS)/$($_.goenv.GOARCH)" } | Sort-Object)
        if (($built -join ',') -cne 'linux/arm64,windows/amd64') { 'go was not run once for each platform present, linux/arm64 and windows/amd64' }
        foreach ($line in 'Building the localswim CLI for linux/arm64...', $building) {
          if (@($run.Stderr -split "`n" | Where-Object { $_ -ceq $line }).Count -ne 1) { "The line '$line' was not printed once" }
        }
        $scp = @(Get-ScpCalls)
        if ($scp.Count -ne 2) { return "There were $($scp.Count) scp calls, not the Windows host's two" }
        Get-WsConnectionProblems 'setup'
        Get-WsArchiveProblems -Steps $syncSteps -ClaudeMd
        $linux = 0
        foreach ($c in @(Get-SshCalls | Where-Object { $_.a -notcontains 'BatchMode=yes' })) {
          if (@($c.a)[-2] -cnotmatch '^agentspace-host\.(example|swimcoach)$' -or [string]@($c.a)[-1] -cnotmatch 'agentspace-setup') { continue }
          $entries = Read-WsArchive (Get-FileBytesOrNull (Join-Path $fx.Standins "ssh-stdin-$($c.n).bin"))
          if ($null -eq $entries) { continue }
          $linux++
          if (-not $entries.Contains('setup.sh') -or -not $entries.Contains('system/install.sh') -or $entries.Contains('setup.ps1')) { 'A Linux host was not sent setup.sh and system/' }
        }
        if ($linux -ne 2) { "$linux archives went to the Linux hosts on stdin, not 2" }
        $hostLines = @($run.Stderr -split "`n" | Where-Object { $_ -cmatch '^Host      ' })
        if ($hostLines.Count -ne 3 -or $hostLines[2] -cne "Host      $(Get-WnHostName $project $wn) ($stackW), ready") { 'The Host lines are not swimcoach''s host, the arm64 host and the Windows host, in the file''s order' }
      } } -Setup {
      Remove-WnLeases
      Set-HostsRecords @((New-BoxRecord), (New-WnRecord -Project $project -State 'ready' -InstanceId $script:WnIdArm), (New-WnRecord -Project $project -Platform $wn -State 'ready' -InstanceId $script:WnIdWin))
      Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdWin -Type (Get-WnType $wn)) (Get-HealthyAnswers -Id $script:WnIdArm) (Get-HealthyAnswers -Id $script:IdBox))
      Set-WnClaudeMd
    } -Environment $withGo
  }

  # The host's own lines reach sync's stderr as they are, and what sync adds is one line (#0556).
  $installLine = 'A made-up line that the install wrote itself.'
  $installError = 'A made-up error of the install, in the install''s own words.'
  $healthy = @('begun 1', 'step install', 'failed install 3 it ended with exit code 1')
  Test-HostCase "${s25}: W25 a Windows sync whose install fails exits 1, passes the install's own lines on as they are, with no CLIXML, and ends with one line that names the step and the output file" @('sync', '-Host', $project, '-Platform', $wn) @{
    Exit = 1; StderrNot = @('CLIXML', '<Objs'); Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'
    StderrLines = @($installLine, $installError, "agentspace: The sync of the host failed at its step 'install': it ended with exit code 1. Its output is in C:\ProgramData\agentspace\setup\output on the host.") } -Setup {
    & $syncSetup
    Set-ProgramAnswer -Program ssh -Out (($healthy | ForEach-Object { "agentspace-setup: $_`n" }) -join '') -Err "$installLine`n$installError`n" -Code 1 -SetupOnly
  } -Environment $noPush
  $patchFailed = @('begun 1', 'step install', 'done install 1', 'step patch', 'patch-failed', 'done patch 1', 'finished 2')
  Test-HostCase "${s25}: W25 a patch run that failed on a Windows host is one warning that names cat C:/ProgramData/agentspace/patch.log, and sync goes on and exits 0 (plant yb-patch-warning-names-journalctl)" @('sync', '-Host', $project, '-Platform', $wn) @{
    Exit = 0; Calls = 'any'; SshCalls = 'any'; ScpCalls = 'any'; StderrNot = @('journalctl')
    StderrLines = @("agentspace: The patch run on $idW failed; sync goes on without it. Check: ssh $aliasW $logHint")
    Check = { param($run, $started) if (@(Get-WnSends).Count -ne 0) { 'sync sent a Run Command' } } } -Setup {
    & $syncSetup
    Set-ProgramAnswer -Program ssh -Out (($patchFailed | ForEach-Object { "agentspace-setup: $_`n" }) -join '') -Code 0 -SetupOnly
  } -Environment $noPush

  # ============ W26: up's patch check uses the PowerShell document ============
  $s26 = 'operator.md#what-up-waits-for'
  $phase = 'Patching Windows (Windows Update, restart if an update needs one)...'
  $answer = { param([string]$Word) New-Step ('{"Status":"Success","StandardOutputContent":"' + $Word + '\n"}') }
  $sendsProblems = {
    param([string]$Comment, [int]$Count)
    $sends = @(Get-WnSends)
    if ($sends.Count -ne $Count) { "There were $($sends.Count) patch checks, not $Count" }
    $i = 0
    foreach ($c in $sends) {
      $i++
      foreach ($m in (Get-WnSendProblems $c "Check $i" $Comment)) { $m }
      if ((Get-WnSendCommand $c) -cne $patchCheck) { "Check $i's command is not PowerShell 7 by its full path running agentspace-patch-check.ps1" }
    }
  }
  $recentWin = {
    Remove-WnLeases
    Set-HostsRecords @((New-BoxRecord), (New-WnRecord -Project $project -Platform $wn -State 'ready' -InstanceId $script:WnIdWin))
  }
  Test-HostCase "${s26}: W26 up's patch check names AWS-RunPowerShellScript and passes the command as one JSON argument, {commands: [one string]}, naming pwsh.exe by its full path; a pending answer prints the Windows phase message, then patched ends the wait" @('up', '-Host', $project, '-Platform', $wn) @{
    Exit = 0; StderrLines = @($phase, "Ready: $idW"); StderrNot = @('Patching Ubuntu'); Calls = 'any'
    Check = { param($run, $started) & $sendsProblems 'agentspace up: patch check' 2 } } -Setup {
    & $recentWin
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdWin -Type (Get-WnType $wn)) @{
        "ec2 describe-instances $script:WnIdWin" = @(New-Step (New-InstanceDoc -Id $script:WnIdWin -Type (Get-WnType $wn) -Launch (& $recentLaunch)))
        'ssm get-command-invocation' = @((& $answer 'pending'), (& $answer 'patched'))
      })
  } -Environment $noPush
  foreach ($word in 'patched', 'failed', 'unknown') {
    $w = $word
    Test-HostCase "${s26}: W26 up reads a '$w' answer as ready: its wait ends with no phase message, and one check was sent" @('up', '-Host', $project, '-Platform', $wn) @{
      Exit = 0; Stderr = "Ready: $idW`n"; Calls = 'any'
      Check = { param($run, $started) & $sendsProblems 'agentspace up: patch check' 1 } } -Setup {
      & $recentWin
      Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdWin -Type (Get-WnType $wn)) @{
          "ec2 describe-instances $script:WnIdWin" = @(New-Step (New-InstanceDoc -Id $script:WnIdWin -Type (Get-WnType $wn) -Launch (& $recentLaunch)))
          'ssm get-command-invocation' = @(& $answer $w)
        })
    } -Environment $noPush
  }
  Test-HostCase "${s26}: W26 up reads an invocation that ended with no output as ready" @('up', '-Host', $project, '-Platform', $wn) @{
    Exit = 0; Stderr = "Ready: $idW`n"; Calls = 'any'
    Check = { param($run, $started) & $sendsProblems 'agentspace up: patch check' 1 } } -Setup {
    & $recentWin
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdWin -Type (Get-WnType $wn)) @{
        "ec2 describe-instances $script:WnIdWin" = @(New-Step (New-InstanceDoc -Id $script:WnIdWin -Type (Get-WnType $wn) -Launch (& $recentLaunch)))
        'ssm get-command-invocation' = @(New-Step '{"Status":"Success"}')
      })
  } -Environment $noPush
  Test-HostCase "${s26}: W26 up of a linux/amd64 host sends the shell document, AWS-RunShellScript with commands=, and never the PowerShell one" @('up', '-Host', $project, '-Platform', 'linux/amd64') @{
    Exit = 0; Stderr = "Ready: $idL`n"; Calls = 'any'
    Check = { param($run, $started)
      $sends = @(Get-WnSends)
      if ($sends.Count -ne 1) { return "There were $($sends.Count) patch checks, not 1" }
      if ((Get-WnFlag $sends[0] '--document-name') -cne 'AWS-RunShellScript') { 'A Linux host was not sent AWS-RunShellScript' }
      if (-not (Get-WnFlag $sends[0] '--parameters').StartsWith('commands=')) { 'A Linux host''s check is not passed as commands=' }
      if (@($sends[0].a | Where-Object { $_ -match 'PowerShell' }).Count -gt 0) { 'A Linux host''s check names the PowerShell document or PowerShell' } } } -Setup {
    Remove-WnLeases
    Set-HostsRecords @((New-BoxRecord), (New-WnRecord -Project $project -Platform 'linux/amd64' -State 'ready' -InstanceId $script:WnIdAmd))
    Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $script:WnIdAmd -Type (Get-WnType 'linux/amd64')) @{
        "ec2 describe-instances $script:WnIdAmd" = @(New-Step (New-InstanceDoc -Id $script:WnIdAmd -Type (Get-WnType 'linux/amd64') -Launch (& $recentLaunch)))
      })
  } -Environment $noPush
  # ============ W27: grow on a Windows host ============
  $s27 = 'operator.md#grow'
  $growMsg = { param([string]$Id, [long]$From, [long]$To) "Growing $(Get-VolumeOf $Id) from $From to $To GiB (AWS allows four changes of a volume in 24 hours, each once the one before has completed)..." }
  $growCalls = @((Get-CallDescribe $idW), (Get-CallStack $stackW), (Get-CallVolumes $idW), (Get-CallModify $idW 104))
  Test-HostCase "${s27}: W27 grow -Host <project> -Platform windows/amd64 -GiB 4 of a running host makes the host's own AWS calls on its 100 GiB volume, waits 10 seconds, then sends one encoded remote command through the alias that names neither growpart nor resize2fs" @('grow', '-Host', $project, '-Platform', $wn, '-GiB', '4') @{
    Exit = 0; StderrLines = @((& $growMsg $idW 100 104), 'Growing the filesystem online...'); Calls = $growCalls; SshCalls = 'any'
    Check = { param($run, $started)
      $ssh = @(Get-SshCalls)
      if ($ssh.Count -ne 1) { return "There were $($ssh.Count) ssh calls, not 1" }
      $a = @($ssh[0].a)
      if ($a.Count -ne 4 -or $a[0] -cne '-o' -or $a[1] -cne 'ClearAllForwardings=yes' -or $a[2] -cne $aliasW) { 'The ssh is not -o ClearAllForwardings=yes <alias> <remote command>' }
      $cmd = Get-WnRemote $ssh[0]
      foreach ($m in (Get-WnEncodedProblems $cmd 'The ssh')) { $m }
      foreach ($m in (Get-WnLeakProblems $cmd 'The ssh')) { $m }
      # operator.md, "grow on a Windows host", names no cmdlet or program for the extension (it says "Extend the `C:`
      # partition"), so the case checks the one thing the spec rules out for it, the Linux tools.
      $script1 = Get-WnScript $cmd
      if ($null -ne $script1) {
        if ($script1 -match '(?i)growpart|resize2fs') { 'The script grows the disk the Linux way: it names growpart or resize2fs' }
      }
      $aws = @(Get-AwsCalls)
      if ($aws.Count -eq 4 -and (([long]$ssh[0].t - [long]$aws[3].t) / 1e7) -lt 9) { 'The ssh started less than 10 seconds after the volume change' }
      foreach ($m in (Get-SignProblems (Get-WnHostName $project $wn))) { $m } } } -Setup {
    & $seedWin
  }
  Test-HostCase "${s27}: W27 grow of a stopped Windows host changes its volume, prints the next-boot line, and starts no ssh" @('grow', '-Host', $project, '-Platform', $wn, '-GiB', '4') @{
    Exit = 0; Stderr = (Join-Lines @((& $growMsg $idW 100 104), 'The filesystem grows on its own at next boot.')); Calls = $growCalls } -Setup {
    Remove-WnLeases
    Set-HostsRecords @((New-BoxRecord), (New-WnRecord -Project $project -Platform $wn -State 'ready' -InstanceId $script:WnIdWin))
    Set-AwsScenario ((Get-HealthyAnswers -Id $script:WnIdWin -State 'stopped' -Type (Get-WnType $wn) -Size 100) + (Get-QuietStack $stackW))
  }
  Test-HostCase "${s27}: W27 an ssh that exits 255 fails grow with the online-growth failure, the volume change standing" @('grow', '-Host', $project, '-Platform', $wn, '-GiB', '4') @{
    Exit = 1; StderrLines = @((& $growMsg $idW 100 104), 'Growing the filesystem online...', 'agentspace: Growing the filesystem online failed; the volume is already 104 GiB, and the filesystem grows on its own at next boot.'); Calls = $growCalls; SshCalls = 'any' } -Setup {
    & $seedWin
    Set-ProgramAnswer -Program ssh -Code 255
  }
  foreach ($gib in '0', '-1') {
    $g = $gib
    Test-HostCase "${s27}: W27 grow -Host <project> -Platform windows/amd64 -GiB $g is refused before any call, as for every host, and writes nothing" @('grow', '-Host', $project, '-Platform', $wn, '-GiB', $g) @{
      Exit = 1; Stderr = "agentspace: -GiB MUST be 1 or more for grow, not '$g'.`n"; Calls = @()
      Check = { param($run, $started) foreach ($m in (Get-NothingSignedProblems)) { $m } } } -Setup { & $seedWin }
  }
}

Exit-ConformanceRun
