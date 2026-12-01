#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check that the seven commands that took the box when no -Host was given now refuse, and of
# what follows from there being no box: a missing registry reads as no records, -Host swimcoach is an
# ordinary host unless the registry holds the legacy record of the box, and the ordinary host has
# swimcoach's own stack, alias, folder and stamp (docs/operator.md, "Command line", "Which host a command
# acts on", "The host registry as the operator uses it"; docs/state.md, "The host registry", rule 3,
# "A missing file"; D128). Card #0306 (E1.0-T04-S01), against pins P2 and P4 and the architect's ruling
# R2 on them. Its plants are in docs/conformance.md, "v1.0-T04-S01's cases and plants"; a case name ends
# in `(plant <id>-<name>)` when it MUST fail on that plant, and scripts\plant-verdict.ps1 reads the tag.
#
# What it does: it runs the operator inside a throwaway home with stand-ins for `aws`, `ssh` and `scp`
# that log every call (conformance/operator/host-commands-common.ps1), and checks for each case the
# message on stderr exactly, the exit code, an empty stdout, the calls that reached the stand-ins, and
# that nothing was written for a host. A usage refusal reads no file and starts no program.
#
# Cases:
#   R1   Each of deploy, up, sync, bootstrap, down, status and grow, given no -Host, is refused with its
#        own message, exit 1, nothing else on stderr or stdout, no AWS CLI, ssh or scp call, no file
#        written, whatever the registry holds (the legacy record of the box and a host; no registry; a
#        registry that is not valid, which it never reads); with -Quiet or its other flags it is refused
#        the same.
#   R1b  The check comes after every other command-line check, so each of them keeps its message when
#        no -Host is given: -InstanceType's form and its absence of deploy, -Alias's two checks, -GiB 0,
#        -Platform's need of -Host, the host checks one to five, and help.
#   R3   -All on a missing registry and on an empty one acts on no host: exit 0, nothing printed, no AWS
#        call, and no registry made.
#   R1c  -Host swimcoach with no record, whatever the registry holds, is the no-host message, writing
#        nothing.
#   R4   Swimcoach's ordinary record is a host like any other: up -Host swimcoach pushes over
#        agentspace-host.swimcoach, with the stamp in its own folder, after signing for it; the
#        alias, key and certificate are the host's own.
#   R2b  The legacy record, stack agentbox, still makes -Host swimcoach the box: the alias agentspace, no
#        signing, the stamp at the root.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and
# removes every AWS credential. Before any program that can reach AWS starts, the check confirms under
# the same environment that `aws sts get-caller-identity` fails for every AWS CLI the operator can run,
# and reports SKIPPED, running nothing, if it does not. Every instance ID is made up, and a failure
# reason never quotes the program's output.
#
# The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from
# conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# Run as: pwsh -NoProfile -File conformance/operator/test-unmet-host-required.ps1
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')

$ErrorActionPreference = 'Stop'
$zone = 'America/New_York'
$noHost = { param([string]$P) "agentspace: Project '$P' has no host; provision -Host $P makes one." }
# The seven messages, P4 of #0306, with `<project>` written as the page writes it.
$needs = [ordered]@{
  deploy    = 'agentspace: deploy needs -Host <project>.'
  up        = 'agentspace: up needs -Host <project>.'
  sync      = 'agentspace: sync needs -Host <project> or -All.'
  bootstrap = 'agentspace: bootstrap needs -Host <project>.'
  down      = 'agentspace: down needs -Host <project> or -All.'
  status    = 'agentspace: status needs -Host <project> or -All.'
  grow      = 'agentspace: grow needs -Host <project>.'
}
$m1 = 'agentspace: -Host does not apply to ca.'
$m2 = 'agentspace: -All applies to status, down and sync alone.'
$m3 = 'agentspace: -Host and -All cannot be given together.'
$m4 = 'agentspace: provision needs -Host <project>.'
$m5 = 'agentspace: -InstanceType applies to deploy alone.'
$aliasOnly = 'agentspace: -Alias applies to up alone.'
$aliasForm = "agentspace: -Alias MUST be an SSH host alias of letters, digits, '.', '_' and '-' that does not start with '-'."
$typeMsg = { param([string]$A) "agentspace: -InstanceType MUST be an EC2 instance type such as m9g.xlarge, not '$A'." }
$platformNeedsHost = 'agentspace: -Platform needs -Host <project>.'

Invoke-HostFile -FileName 'test-unmet-host-required.ps1' -Push -Body {
  param($fx)
  $idBox = $script:IdBox; $idA = $script:IdA; $idNew = $script:IdNew
  $legacyAndHost = { Set-HostsRecords @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $script:IdA)) }
  $legacyAndHostBytes = Get-HostsBytes @((New-BoxRecord), (New-HostRecord -Project 'agentspace' -InstanceId $idA))
  $invalidRegistry = { Set-HostsFile ([Text.Encoding]::UTF8.GetBytes('not json {')) }
  $noRegistry = { Remove-HomePath $fx.HostsFile }
  # A refusal: exit 1, the message alone on stderr, nothing on stdout, no AWS CLI, ssh or scp call, and
  # nothing written: the registry as it was, no host folder, alias, key or certificate, no operator folder.
  function Test-Needs([string]$Name, [string[]]$Arguments, [string]$Message, [scriptblock]$Setup, $WantBytes) {
    Test-HostCase $Name $Arguments @{
      Exit = 1; Stderr = "$Message`n"; Calls = @()
      Check = {
        param($run, $started)
        $p = [System.Collections.Generic.List[string]]::new()
        if ($null -eq $WantBytes) { if (Test-Path -LiteralPath $fx.HostsFile) { $p.Add('A hosts.json was made') } }
        elseif (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) $WantBytes)) { $p.Add('hosts.json was changed') }
        foreach ($m in (Get-NothingSignedProblems)) { $p.Add($m) }
        if (Test-Path -LiteralPath $fx.OperatorDir) { $p.Add('An operator folder was made') }
        $p
      } } -Setup $Setup
  }

  # ============ R1: no -Host, so no box ============
  $r1 = 'operator.md#command-line: no -Host'
  foreach ($cmd in $needs.Keys) {
    Test-Needs "${r1}: $cmd with no -Host is refused with its own message, whatever the registry holds, and starts and writes nothing (plant R1-no-box-default)" @($cmd) $needs[$cmd] $legacyAndHost $legacyAndHostBytes
  }
  foreach ($cmd in $needs.Keys) {
    Test-Needs "${r1}: $cmd with no -Host reads no file: with a registry that is not valid it is refused with the same message (plant R1-no-box-default)" @($cmd) $needs[$cmd] $invalidRegistry ([Text.Encoding]::UTF8.GetBytes('not json {'))
  }
  foreach ($cmd in $needs.Keys) {
    Test-Needs "${r1}: $cmd with no -Host and no registry is refused, and no registry is made (plant R1-no-box-default)" @($cmd) $needs[$cmd] $noRegistry $null
  }
  foreach ($case in @(
      @('down -Quiet', @('down', '-Quiet'), 'down'),
      @('status -Quiet', @('status', '-Quiet'), 'status'),
      @('sync -Quiet', @('sync', '-Quiet'), 'sync'),
      @('bootstrap -Quiet', @('bootstrap', '-Quiet'), 'bootstrap'),
      @('deploy -Quiet', @('deploy', '-Quiet'), 'deploy'),
      @('up -Quiet', @('up', '-Quiet'), 'up'),
      @('up -Alias lease-1', @('up', '-Alias', 'lease-1'), 'up'),
      @('deploy -InstanceType m9g.2xlarge', @('deploy', '-InstanceType', 'm9g.2xlarge'), 'deploy'),
      @('grow -GiB 4', @('grow', '-GiB', '4'), 'grow'),
      @('-Quiet before the command: -Quiet status', @('-Quiet', 'status'), 'status'),
      @('the command in capitals: DOWN', @('DOWN'), 'down')
    )) {
    Test-Needs "${r1}: $($case[0]) is refused with the command's message (plant R1-no-box-default)" ([string[]]$case[1]) $needs[$case[2]] $legacyAndHost $legacyAndHostBytes
  }

  # ============ R1b: the check comes last of the command-line checks ============
  $r1b = 'operator.md#command-line: the check for -Host comes after the others'
  $keep = @(
    @('status -InstanceType m9g.xlarge keeps check 5', @('status', '-InstanceType', 'm9g.xlarge'), $m5),
    @('down -InstanceType m9g.xlarge keeps check 5', @('down', '-InstanceType', 'm9g.xlarge'), $m5),
    @('deploy -InstanceType bad keeps the form check', @('deploy', '-InstanceType', 'bad'), (& $typeMsg 'bad')),
    @('status -Alias x keeps -Alias applies to up alone', @('status', '-Alias', 'x'), $aliasOnly),
    @('up -Alias bad! keeps -Alias is a host alias form', @('up', '-Alias', 'bad!'), $aliasForm),
    @('grow -GiB 0 keeps its own refusal', @('grow', '-GiB', '0'), "agentspace: -GiB MUST be 1 or more for grow, not '0'."),
    @('grow -GiB -1 keeps its own refusal', @('grow', '-GiB', '-1'), "agentspace: -GiB MUST be 1 or more for grow, not '-1'."),
    @('status -Platform linux/amd64 keeps -Platform needs -Host', @('status', '-Platform', 'linux/amd64'), $platformNeedsHost),
    @('down -Platform windows/amd64 keeps -Platform needs -Host', @('down', '-Platform', 'windows/amd64'), $platformNeedsHost),
    @('status -Host and -All together keep check 3', @('status', '-Host', 'agentspace', '-All'), $m3),
    @('deploy -All keeps check 2', @('deploy', '-All'), $m2),
    @('up -All keeps check 2', @('up', '-All'), $m2),
    @('grow -All keeps check 2', @('grow', '-All'), $m2),
    @('provision keeps its own message', @('provision'), $m4),
    @('ca -Host x keeps check 1', @('ca', '-Host', 'x'), $m1)
  )
  foreach ($case in $keep) {
    # Only a line with neither -Host nor -All, and that is not provision's (whose message is the check's own), is changed by moving the check.
    # A value's form (-InstanceType bad) is refused while the values are read, before every check the plant moves, so the plant cannot change it.
    $formCheck = @($case[1]) -ccontains 'bad'
    $moves = (@($case[1]) -notcontains '-Host') -and (@($case[1]) -notcontains '-All') -and ($case[1][0] -cne 'provision') -and -not $formCheck
    $tag = if ($moves) { ' (plant R1b-check-moved-first)' }
    elseif ($formCheck) { ' (no plant: a value''s form is refused while the values are read, before every check R1b moves)' }
    else { '' }
    Test-Needs "${r1b}: $($case[0]), though no -Host is given$tag" ([string[]]$case[1]) $case[2] $legacyAndHost $legacyAndHostBytes
  }
  # Help is asked first, so a command with no -Host and --help prints its help and exits 0.
  Test-HostCase "${r1b}: help comes before the check: status --help prints status's help with no -Host" @('status', '--help') @{
    Exit = 0; Calls = @(); StdoutAny = $true
    Check = { param($run, $started) if (-not $run.Stdout.StartsWith('Usage: agentspace-operator status ')) { 'Stdout is not the status help' } } } -Setup $legacyAndHost

  # ============ R3: -All on no records acts on no host ============
  $r3 = 'operator.md#status'
  # status also reports the lease state file, which a home with no state does not hold: that line is all it prints.
  $leasesMissing = "agentspace: The lease state file $(Join-Path $fx.H.StateDir 'leases.json') cannot be read: the file does not exist."
  foreach ($cmd in 'status', 'down', 'sync') {
    $expectedErr = if ($cmd -eq 'status') { Join-Lines @($leasesMissing) } else { '' }
    Test-HostCase "${r3}: $cmd -All with no registry acts on no host: exit 0, nothing printed, no AWS call, and no registry is made (plant R3-missing-file-is-empty)" @($cmd, '-All') @{
      Exit = 0; Stderr = $expectedErr; Calls = @()
      Check = { param($run, $started)
        if (Test-Path -LiteralPath $fx.HostsFile) { 'A hosts.json was made' }
        foreach ($m in (Get-NothingSignedProblems)) { $m } } } -Setup $noRegistry
    Test-HostCase "${r3}: $cmd -All with a registry of no records acts on no host: exit 0, nothing printed, no AWS call" @($cmd, '-All') @{
      Exit = 0; Stderr = $expectedErr; Calls = @()
      Check = { param($run, $started)
        if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes @()))) { 'hosts.json was changed' } } } -Setup { Set-HostsRecords @() }
  }

  # ============ R1c: -Host swimcoach is a project like any other ============
  $r1c = 'operator.md#from-the-command-line: -Host swimcoach'
  foreach ($cmd in $needs.Keys) {
    Test-HostCase "${r1c}: $cmd -Host swimcoach with no record of swimcoach refuses with the no-host message, makes no call and writes nothing" @($cmd, '-Host', 'swimcoach') @{
      Exit = 1; Stderr = ((& $noHost 'swimcoach') + "`n"); Calls = @()
      Check = { param($run, $started)
        if (-not (Test-SameBytes (Get-FileBytesOrNull $fx.HostsFile) (Get-HostsBytes @((New-HostRecord -Project 'agentspace' -InstanceId $script:IdA))))) { 'hosts.json was changed' }
        foreach ($m in (Get-NothingSignedProblems)) { $m } } } -Setup { Set-HostsRecords @((New-HostRecord -Project 'agentspace' -InstanceId $script:IdA)) }
  }

  # ============ R4: swimcoach's ordinary record is a host like any other ============
  $r4 = 'operator.md#up'
  $ordinary = { Set-HostsRecords @((New-HostRecord -Project 'swimcoach' -Stack 'agentspace-host-swimcoach' -InstanceId $script:IdA)); Set-AwsScenario (Get-HealthyAnswers -Id $script:IdA) }
  $content = "LOCALSWIM_URL=$($fx.BaseUrl)`nLOCALSWIM_TOKEN=$($fx.Token)`n"
  $env1 = @{ AGENTSPACE_TIMEZONE = $zone }
  function Get-StampOf([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    try { $d = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($Path)) -ErrorAction Stop } catch { return '<not JSON>' }
    if ($null -eq $d -or $null -eq $d.stamp) { return '<no stamp>' }
    [string]$d.stamp
  }
  function Get-WantStamp([string]$Id) { (Get-Sha256Hex ($Id + "`n" + $zone + "`n" + $content)).ToUpperInvariant() }
  Test-HostCase "${r4}: up -Host swimcoach of swimcoach's ordinary record pushes over agentspace-host.swimcoach, after the key, the certificate and the alias were written, with the stamp in hosts\swimcoach (plant R5-alias-agentspace)" @('up', '-Host', 'swimcoach') @{
    Exit = 0; StderrLines = @("Ready: $idA"); Calls = @((Get-CallDescribe $idA), (Get-CallDescribe $idA))
    SshCalls = @(, @('-o', 'ClearAllForwardings=yes', '-o', 'BatchMode=yes', 'agentspace-host.swimcoach', 're:.'))
    Check = { param($run, $started)
      Get-SignProblems 'swimcoach'
      $ssh = @(Get-SshCalls)
      if ($ssh.Count -eq 1 -and (@($ssh[0].aliases) -cnotcontains 'agentspace-host.swimcoach' -or @($ssh[0].certs) -cnotcontains 'swimcoach')) { 'The push started before swimcoach''s own alias and certificate were written' }
      if ((Get-StampOf (Get-HostFiles 'swimcoach').Stamp) -cne (Get-WantStamp $script:IdA)) { 'The host''s stamp is not the SHA-256 of its instance ID, the zone and the content, in uppercase hex' }
      if (Test-Path -LiteralPath (Join-Path $fx.Agentspace 'localswim-pushed.json')) { 'A stamp was written at the root, where the legacy box''s is' }
      if (@(Get-ChildItem -LiteralPath $fx.AliasDir -Name -ErrorAction SilentlyContinue) -ccontains 'agentspace') { 'An alias named agentspace was written' }
    } } -Setup $ordinary -Environment $env1
  Test-HostCase "${r4}: up -Host swimcoach -Alias lease-1.test pushes over the alias given, with swimcoach's own stamp" @('up', '-Host', 'swimcoach', '-Alias', 'lease-1.test') @{
    Exit = 0; Calls = @((Get-CallDescribe $idA), (Get-CallDescribe $idA))
    SshCalls = @(, @('-o', 'ClearAllForwardings=yes', '-o', 'BatchMode=yes', 'lease-1.test', 're:.'))
    Check = { param($run, $started)
      Get-SignProblems 'swimcoach'
      if ((Get-StampOf (Get-HostFiles 'swimcoach').Stamp) -cne (Get-WantStamp $script:IdA)) { 'The host''s stamp is not its own' } } } -Setup $ordinary -Environment $env1
  Test-HostCase "${r4}: status -Host swimcoach of the ordinary record reports its instance and signs for it" @('status', '-Host', 'swimcoach') @{
    Exit = 0; Stderr = (Get-StatusLines $idA); Calls = @((Get-CallDescribe $idA), (Get-CallVolumes $idA), (Get-CallSsm $idA))
    Check = { param($run, $started) Get-SignProblems 'swimcoach' } } -Setup $ordinary
  Test-HostCase "${r4}: deploy -Host swimcoach of a stack that does not exist makes agentspace-host-swimcoach, never agentbox" @('deploy', '-Host', 'swimcoach') @{
    Exit = 1; Calls = 'any'
    Check = { param($run, $started)
      $calls = @(Get-AwsCalls)
      if ($calls.Count -lt 1 -or $calls[0].Text -cne (Get-CallStack 'agentspace-host-swimcoach')) { 'The first call is not the existence check of agentspace-host-swimcoach' }
      if (@($calls | Where-Object { $_.Text -match 'agentbox' }).Count -gt 0) { 'A call names agentbox' } } } -Setup {
    Set-HostsRecords @((New-HostRecord -Project 'swimcoach' -Stack 'agentspace-host-swimcoach'))
    Set-AwsScenario @{ 'cloudformation describe-stacks agentspace-host-swimcoach' = @(New-Step '' 'An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist' 254) }
  }

  # ============ R2b: the legacy record keeps the box ============
  $r2b = 'operator.md#up'
  Test-HostCase "${r2b}: up -Host swimcoach of the legacy record pushes over the alias agentspace with the box's stamp at the root, and signs nothing (plant R2b-legacy-read)" @('up', '-Host', 'swimcoach') @{
    Exit = 0; Calls = @((Get-CallDescribe $idBox), (Get-CallDescribe $idBox))
    SshCalls = @(, @('-o', 'ClearAllForwardings=yes', '-o', 'BatchMode=yes', 'agentspace', 're:.'))
    Check = { param($run, $started)
      if ((Get-StampOf (Join-Path $fx.Agentspace 'localswim-pushed.json')) -cne (Get-WantStamp $script:IdBox)) { 'The legacy box''s stamp is not the expected one' }
      foreach ($m in (Get-NothingSignedProblems)) { $m } } } -Setup {
    Set-HostsRecords @((New-BoxRecord))
    Set-AwsScenario (Get-HealthyAnswers -Id $script:IdBox)
  } -Environment $env1
}
Exit-ConformanceRun
