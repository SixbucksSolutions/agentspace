#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# The harness for the lease CLI's conformance checks (D34; docs/conformance.md). Every check in this
# folder dot-sources it, and it is the only code that starts the program under test.
#
# - The program under test is named by an environment variable (AGENTSPACE_CMD for the lease CLI,
#   AGENTSPACE_OPERATOR_CMD for the operator). A variable that is unset or empty takes its default
#   from conformance/defaults.ps1, and nowhere else: the install folder's program, found from the
#   real profile folder and never from the USERPROFILE variable, which the harness points into a
#   throwaway home. The harness and the checks MUST NOT name a program any other way.
# - Every program the harness starts runs as a separate process, with USERPROFILE, HOME,
#   LOCALAPPDATA, APPDATA, AGENTSPACE_STATE_DIR and AGENTSPACE_SSH_DIR pointed into a throwaway home
#   under $env:TEMP, and with the AWS variables arranged so that a mistaken run cannot reach AWS or
#   the real token. A
#   check MUST NOT read or write the real %USERPROFILE%\.agentspace, the real ~/.ssh or the real CA.
# - Nothing here loads a program's code.
#
# Interface, pinned for every story that builds on it (docs/conformance.md, "Running the suite"):
#   New-ConformanceHome, Invoke-AgentspaceCli, Test-ConformanceSchema, Write-ConformanceResult,
#   Remove-ConformanceHome and Exit-ConformanceRun, plus Invoke-ConformanceProgram, which runs any
#   program a conformance variable names, Assert-ConformancePath, which every write and delete a check
#   makes MUST call as the path of that very call, and Assert-ConformanceHomeRoot, which guards the
#   home's own creation and removal (E0.06-T04-S01, #0110). E0.07-T04-S01 (#0155) adds
#   Add-ConformanceReadyHost, which seeds a home's host registry, and Get-ConformanceTripwireStarts,
#   and gives every lease CLI run a default AGENTSPACE_PROVISION_CMD (below). E1.4-T04-S03 (#0411; D147
#   E3) adds New-ConformanceHomeRoot, which makes a home's root and its owner lock after the run's sweep,
#   Invoke-ConformanceHomeSweep, and Test-ConformanceHomeLockFile, which a check that reads every file of
#   a home uses to skip the lock its run holds open. E1.05-T01-S01 (#0429; D153 F1, D156 T4) adds
#   Add-ConformanceHolderLease, the live `ready` lease that Add-ConformanceReadyHost now seeds beside a
#   `ready` host unless -NoHolder, and Get-ConformanceHolderIds, which finds it. E1.07-T01-S02 (#0455; D165
#   R4a) adds Get-ConformanceCannotRun and Assert-ConformanceCanRun, which end a run on a host where the
#   harness cannot run with one result line: SKIPPED and exit 2 off Windows, FAIL and exit 1 otherwise.
#   E1.12-T01-S01 (#0502; D187, D188) adds Get-ConformanceDefaultAws, New-ConformanceAwsStandIn,
#   Get-ConformanceAwsStandInCalls, Get-ConformanceAwsStandInChildPath, Get-ConformanceMissingAws and
#   Get-ConformanceAwsMistakes, and gives every lease CLI run a default AGENTSPACE_AWS_CMD (below).
#   E1.20-T01-S08 (#0685; D249 W5) has Invoke-ConformanceProgram take the line that says how a `create` was read off
#   stderr (below). E1.23-T01-S03 (#0722, D260 P5) adds --host where the CLI takes it, except for
#   help and cases of a missing project or host. A direct start MUST use Get-ConformanceLeaseArguments too.
#
# THE READING LINE (lease-api.md, Output; D249 W5). From v1.20 a `lease create` whose values are valid writes one line to
# stderr first. So that every check of stderr keeps its meaning, Invoke-ConformanceProgram, for a `lease create` of the
# lease CLI alone, takes that line off the front of stderr when stderr's FIRST line has the line's exact form, with no
# question, and gives it as Reading, without its line feed, or '' when there is none. Stderr, StderrBytes and ErrorJson are
# then what follows it, and RawStderr is the whole of it. It takes one line at the most, so an extra line, a second reading
# line, or a reading line that is not the first still fails the check that reads stderr. test-request-reading.ps1 checks
# the line itself. A route that starts the lease CLI without Invoke-ConformanceProgram sees the whole of stderr.
#
#   E1.15-T02-S14 (#0585; D210 Y4) has those stand-ins take the call that names a lease's host too, with an answer of its
#   own (New-ConformanceAwsStandIn -NameAnswer), and has Add-ConformanceReadyHost give each record an instance ID.
#
# The provisioning-run tripwire (E0.07-T04-S01, D48, D54; docs/driver.md, "Conformance cases for
# v0.07", pin P12). Under D48 a lease CLI that places a lease for a project whose host is not ready can
# start a provisioning run, and a run's default program is agentspace-operator.exe beside the CLI, which
# in target\dist is the real operator, against the real AWS. So every lease CLI run the harness starts
# (AGENTSPACE_CMD, through Invoke-AgentspaceCli or Invoke-ConformanceProgram) gets
# AGENTSPACE_PROVISION_CMD set to a tripwire in the home, a .cmd that records its start beside itself
# and exits 1 at once, unless the check names another value through -Environment. A check that
# reaches a run on purpose MUST name its own stand-in. The tripwire is not given to the operator, the
# ProxyCommand or the keeper, which never start a run, so that no other suite's view of its
# environment changes. Remove-ConformanceHome reports FAIL when the tripwire was ever started, because
# a check then reached a run it had not named a stand-in for.
#
# The ssh tripwire (E1.08-T01-S02, #0469; D172 K7, D171 G4). From v1.08 `agentspace lease touch` and `renew` of a
# ready lease on a Linux platform, and from v1.15 on windows/amd64 too (D206 W4a), make one ssh connection to the
# lease's host, so a check that runs either of them MUST NOT reach Terry's real ssh configuration. So every lease CLI
# run the harness starts also gets
# AGENTSPACE_SSH_CMD set to a second tripwire in the home, tripwire\ssh-tripwire.cmd, a .cmd that appends one line to
# ssh-tripwire-started.txt beside itself and exits 1, unless the check names another value through -Environment
# (a stand-in of its own, an empty value, or $null to remove the variable). Remove-ConformanceHome reports FAIL by
# count when it was ever started. The provisioning tripwire's behavior, name and count are as they were.
# - A check whose home runs a touch or a renew that succeeds, and whose ssh the CLI is MEANT to start, opts in with
#   one line after New-ConformanceHome: Enable-ConformanceQuietSsh. It makes a quiet stand-in in the home, ssh-quiet.cmd,
#   which records each call (Get-ConformanceSshStandInCalls: whether AGENTSPACE_NESTED and AGENTSPACE_NO_PROOF were
#   defined, never a value, and the raw %* line) and exits 0, and it is the home's default ssh from then on. The
#   default is read from the home's root, so a home object copied into another runspace needs no extra member.
# - A check that needs a stand-in with another behavior makes it with New-ConformanceSshStandIn, and names it through
#   -Environment @{ AGENTSPACE_SSH_CMD = <its path> }.
# - The tripwires and the stand-ins are given to the lease CLI alone, as the provisioning tripwire is, so no other
#   suite's view of its environment changes (the operator lane, the keeper lane, the schemas lane and box\windows\tests
#   load this file too, and none of them runs the lease CLI through Invoke-ConformanceProgram).
#
# The AWS stand-in (E1.12-T01-S01, #0502; D187, D188). From v1.12 `create`, `renew`, `touch` and every `--wait` check the
# caller's sign-in: one `aws sts get-caller-identity --region <region> --output json`, started as AGENTSPACE_AWS_CMD
# names it. From v1.15 (#0585; D210 Y4) a `create` whose lease is `ready` then names the lease's host with one more call:
# `aws ec2 create-tags --region <region> --output json --resources <instance> --tags`, and one argument for each tag.
# A home's AWS files name nothing, so without a stand-in each such command would fail with sign_in_expired,
# and an unset variable would start the real AWS CLI. So every lease CLI run the harness starts also gets
# AGENTSPACE_AWS_CMD set to a third program in the home, tripwire\aws-default.cmd, which answers the first call with a
# made-up document, the second with nothing, and each with exit 0.
# - A check MAY name another value through -Environment, and MUST NOT name an empty value or $null (this throws),
#   since either would start the real AWS CLI.
# - Every AWS stand-in this file makes takes only the two calls above, and records one line a start: its arguments, and
#   never a variable or a value of one. Any other call is a mistake: it is recorded, the stand-in exits 1, and
#   Remove-ConformanceHome reports FAIL by count.
# - The naming call is taken only in its whole form: `--tags` is followed by `Key=Name,Value=agentspace - project: ...` and
#   `Key=agentspace,Value=true`, or by the second alone, each one argument, and by nothing else. A tag that came apart at
#   its `=`, `,` or spaces, which cmd.exe does to one that is not quoted, is a mistake. The rest of the name is a check's
#   to compare, with what console-name-common.ps1 says the name is.
# - No file in the home holds the stand-in's account ID as one text, so a check can search a whole home for it.
# - A stand-in with another answer is made with New-ConformanceAwsStandIn, and read with Get-ConformanceAwsStandInCalls.
# - A route that starts the lease CLI without Invoke-ConformanceProgram MUST give it Get-ConformanceDefaultAws itself, or
#   a stand-in of its own, when the command it runs checks the sign-in.

$script:ConformanceRepo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:ConformanceSchemas = Join-Path $script:ConformanceRepo 'schemas'
$script:ConformanceDefaultsFile = Join-Path $script:ConformanceRepo 'conformance\defaults.ps1'
$global:ConformanceCounts = @{ PASS = 0; FAIL = 0; SKIPPED = 0 }

# The suite's one mask, ConvertTo-ConformanceMasked: every reason that quotes captured text MUST pass it
# through the mask first (conformance\mask-common.ps1; docs/conformance.md, "The shared mask"; #0243).
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'mask-common.ps1')

# Variables that make a child process reach AWS or the real token: removed from every child.
$script:ConformanceAwsRemoved = 'AWS_PROFILE', 'AWS_DEFAULT_PROFILE', 'AWS_ACCESS_KEY_ID', 'AWS_SECRET_ACCESS_KEY', 'AWS_SESSION_TOKEN',
  'AWS_CONTAINER_CREDENTIALS_FULL_URI', 'AWS_CONTAINER_CREDENTIALS_RELATIVE_URI'

# Returns the full path of the program a conformance variable names, or $null when neither the
# variable nor its default names one. A set variable always wins.
function Get-ConformanceProgram {
  param([Parameter(Mandatory)][string]$Variable)
  $set = [Environment]::GetEnvironmentVariable($Variable)
  if (-not [string]::IsNullOrEmpty($set)) { return $set }
  if (-not (Test-Path -LiteralPath $script:ConformanceDefaultsFile -PathType Leaf)) { return $null }
  $defaults = & $script:ConformanceDefaultsFile
  if ($defaults -isnot [hashtable] -or -not $defaults.ContainsKey($Variable)) { return $null }
  return [IO.Path]::GetFullPath([string]$defaults[$Variable])
}

# Builds the environment every child process gets, as a dictionary of name to value (a $null value
# removes the variable). $Override MAY replace or remove any entry, for a check that needs to.
function Get-ConformanceChildEnvironment {
  param([Parameter(Mandatory)]$ConformanceHome, [hashtable]$Override = @{})
  $env2 = [ordered]@{}
  # A variable of agentspace's own that the caller's shell happens to hold MUST NOT reach a child.
  foreach ($name in [Environment]::GetEnvironmentVariables().Keys) {
    if ($name -like 'AGENTSPACE_*') { $env2[$name] = $null }
  }
  # A PowerShell 7 session's module path breaks a Windows PowerShell 5.1 child, which the prototype's
  # operator ran under; it is still cleared, so no program under test inherits the suite's own.
  $env2['PSModulePath'] = $null
  foreach ($name in $script:ConformanceAwsRemoved) { $env2[$name] = $null }
  $env2['USERPROFILE'] = $ConformanceHome.UserProfile
  $env2['HOME'] = $ConformanceHome.UserProfile
  # The operator reads the localswim receipt, and so the token, under LOCALAPPDATA (docs/state.md), so
  # both of these MUST point into the home too.
  $env2['LOCALAPPDATA'] = Join-Path $ConformanceHome.UserProfile 'AppData\Local'
  $env2['APPDATA'] = Join-Path $ConformanceHome.UserProfile 'AppData\Roaming'
  $env2['AGENTSPACE_STATE_DIR'] = $ConformanceHome.StateDir
  $env2['AGENTSPACE_SSH_DIR'] = $ConformanceHome.SshDir
  # Files that do not exist, so the AWS CLI finds no profile even if something starts it.
  $env2['AWS_CONFIG_FILE'] = Join-Path $ConformanceHome.UserProfile 'no-aws\config'
  $env2['AWS_SHARED_CREDENTIALS_FILE'] = Join-Path $ConformanceHome.UserProfile 'no-aws\credentials'
  # No instance-metadata credentials either, so no credential source is left.
  $env2['AWS_EC2_METADATA_DISABLED'] = 'true'
  # PowerShell's telemetry off, for every pwsh that a program under test, a stand-in or a case starts (#0635). In a
  # profile with no telemetry.uuid, as a throwaway home's is at first, a start with telemetry on takes the mutex
  # CreateUniqueUserId, which all of the Windows session shares. The start that makes the mutex takes it twice and gives
  # it back once, so it keeps it until it ends. The start that waited for it then gets it by an error, keeps it in its
  # turn and writes no telemetry.uuid. So a start can wait, with the processor idle, for the end of a pwsh it knows
  # nothing of, and one that waits for a child pwsh of its own can wait for ever.
  $env2['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
  # A harmless way to reach the lease's host, so that a ready lease needs nothing outside the home.
  $env2['AGENTSPACE_PROXY_COMMAND'] = "$env:ComSpec /d /c exit 1"
  # An override MUST NOT lead a child out of the home: it cannot replace the variables that name the
  # profile, and a state or ssh folder it names MUST be under the home's root. A refusal throws, and
  # the check that asked reports FAIL.
  $profileNames = 'USERPROFILE', 'HOME', 'LOCALAPPDATA', 'APPDATA'
  $root = [IO.Path]::GetFullPath([string]$ConformanceHome.Root).TrimEnd('\') + '\'
  foreach ($key in $Override.Keys) {
    if ($profileNames -contains $key) { throw "The override of $key is refused: it would lead a child out of the throwaway home." }
    if (($key -in 'AGENTSPACE_STATE_DIR', 'AGENTSPACE_SSH_DIR') -and -not [string]::IsNullOrEmpty([string]$Override[$key])) {
      $full = [IO.Path]::GetFullPath([string]$Override[$key])
      if (-not ($full + '\').StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) { throw "The override of $key is refused: the path is not under the throwaway home." }
    }
    $env2[$key] = $Override[$key]
  }
  return $env2
}

# The provisioning-run tripwire's place: a folder in the home's root, outside the profile, so that no
# file map of .agentspace or .ssh sees it. Both paths are derived from the root, so a home object that
# was copied into another runspace needs no extra member.
function Get-ConformanceTripwirePath {
  param([Parameter(Mandatory)]$ConformanceHome)
  Join-Path ([string]$ConformanceHome.Root) 'tripwire\provision-tripwire.cmd'
}

# Makes the tripwire if it is not there: a .cmd that appends one line to tripwire-started.txt beside
# itself and exits 1 at once. It prints nothing, reads nothing and records no environment. Called by
# New-ConformanceHome while it is the only code running, so that a check's parallel runspaces only ever
# find it. The write is checked at the call.
function Initialize-ConformanceTripwire {
  param([Parameter(Mandatory)]$ConformanceHome)
  $path = Get-ConformanceTripwirePath -ConformanceHome $ConformanceHome
  if (Test-Path -LiteralPath $path -PathType Leaf) { return $path }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path (Split-Path -Parent $path)) | Out-Null
  $text = "@echo off`r`n" +
    "rem A conformance check reached a provisioning run without naming its own stand-in.`r`n" +
    "echo started>>`"%~dp0tripwire-started.txt`"`r`n" +
    "exit /b 1`r`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.Encoding]::ASCII.GetBytes($text))
  return $path
}

# The lines of a file that another program may be writing now, such as a stand-in's record of its calls, and none when it is
# not there. [IO.File]::ReadAllLines fails while somebody has it open to write (#0672). A last line with no end is still being
# written, and is not there yet. A caller that needs an array wraps it in @().
function Read-ConformanceLines {
  param([Parameter(Mandatory)][string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return }
  $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
  try { $text = [IO.StreamReader]::new($stream).ReadToEnd() } finally { $stream.Dispose() }
  $lines = $text -split "\r?\n"
  $lines | Select-Object -First ($lines.Count - 1)
}

# How many times the tripwire has been started in this home. A check that means to show that a run was
# not started MAY use it, and Remove-ConformanceHome reports any start as a FAIL.
function Get-ConformanceTripwireStarts {
  param([Parameter(Mandatory)]$ConformanceHome)
  $marker = Join-Path (Split-Path -Parent (Get-ConformanceTripwirePath -ConformanceHome $ConformanceHome)) 'tripwire-started.txt'
  if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { return 0 }
  return @(Read-ConformanceLines $marker | Where-Object { $_ -ne '' }).Count
}

# The ssh tripwire's place, beside the provisioning tripwire and derived from the home's root alike.
function Get-ConformanceSshTripwirePath {
  param([Parameter(Mandatory)]$ConformanceHome)
  Join-Path ([string]$ConformanceHome.Root) 'tripwire\ssh-tripwire.cmd'
}

# Makes the ssh tripwire if it is not there: a .cmd that appends one line to ssh-tripwire-started.txt beside itself
# and exits 1 at once. It prints nothing and records no argument or variable. Called by New-ConformanceHome while it
# is the only code running, as Initialize-ConformanceTripwire is.
function Initialize-ConformanceSshTripwire {
  param([Parameter(Mandatory)]$ConformanceHome)
  $path = Get-ConformanceSshTripwirePath -ConformanceHome $ConformanceHome
  if (Test-Path -LiteralPath $path -PathType Leaf) { return $path }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path (Split-Path -Parent $path)) | Out-Null
  $text = "@echo off`r`n" +
    "rem A conformance check reached an ssh connection without naming its own stand-in.`r`n" +
    "echo started>>`"%~dp0ssh-tripwire-started.txt`"`r`n" +
    "exit /b 1`r`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.Encoding]::ASCII.GetBytes($text))
  return $path
}

# How many times the ssh tripwire has been started in this home. Remove-ConformanceHome reports any start as a FAIL.
function Get-ConformanceSshTripwireStarts {
  param([Parameter(Mandatory)]$ConformanceHome)
  $marker = Join-Path (Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $ConformanceHome)) 'ssh-tripwire-started.txt'
  if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { return 0 }
  return @(Read-ConformanceLines $marker | Where-Object { $_ -ne '' }).Count
}

# The name the quiet default ssh stand-in has, and so the file whose presence makes it the home's default.
$script:ConformanceQuietSshName = 'quiet'

# Makes an ssh stand-in in the home's tripwire folder, tripwire\ssh-<Name>.cmd, and returns its full path. Each call
# of it appends one line to ssh-<Name>-calls.txt beside it, BEFORE the body runs: two characters, y or n for whether
# AGENTSPACE_NESTED was defined and whether AGENTSPACE_NO_PROOF was (never a value), one space, and the raw %* of the
# call. The raw %* is recorded, never %1 or %2, because cmd.exe splits an argument at an equals sign. $Body holds the
# .cmd lines that run after the record; with none the stand-in exits 0. A name is letters, digits and hyphens.
# A raw %* that holds a cmd metacharacter would be mangled by the echo, which no argument of an ssh call holds.
function New-ConformanceSshStandIn {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Name, [string[]]$Body = @('exit /b 0'))
  if ($Name -cnotmatch '\A[A-Za-z0-9-]+\z') { throw 'Refusing an ssh stand-in name that is not letters, digits and hyphens.' }
  $dir = Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $ConformanceHome)
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $dir) | Out-Null
  $path = Join-Path $dir "ssh-$Name.cmd"
  $lines = @(
    '@echo off',
    'setlocal DisableDelayedExpansion',
    'set "AsN=n"',
    'set "AsP=n"',
    'if defined AGENTSPACE_NESTED set "AsN=y"',
    'if defined AGENTSPACE_NO_PROOF set "AsP=y"',
    ">>`"%~dp0ssh-$Name-calls.txt`" echo(%AsN%%AsP% %*") + @($Body)
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.Encoding]::ASCII.GetBytes((($lines -join "`r`n") + "`r`n")))
  return (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path)
}

# The calls a stand-in of New-ConformanceSshStandIn recorded, in order, each as Nested (true when AGENTSPACE_NESTED was
# defined), NoProof (the same for AGENTSPACE_NO_PROOF) and Arguments (the raw %* line). An empty array when it never
# ran. A line that is not of the recorded shape is read as Nested and NoProof true and its text whole, so it fails a
# check that wants both false, never passes one. The array comes back whole (return , ...), so a caller assigns it as it is
# and MUST NOT wrap the call in @(): that makes an array of one array, whose Count is 1 even when no call was recorded.
function Get-ConformanceSshStandInCalls {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Name)
  $log = Join-Path (Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $ConformanceHome)) "ssh-$Name-calls.txt"
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return , @() }
  $calls = [System.Collections.Generic.List[object]]::new()
  foreach ($line in Read-ConformanceLines $log) {
    if ($line -eq '') { continue }
    $m = [regex]::Match($line, '\A([yn])([yn]) (.*)\z')
    if ($m.Success) { $calls.Add([pscustomobject]@{ Nested = ($m.Groups[1].Value -ceq 'y'); NoProof = ($m.Groups[2].Value -ceq 'y'); Arguments = $m.Groups[3].Value }) }
    else { $calls.Add([pscustomobject]@{ Nested = $true; NoProof = $true; Arguments = $line }) }
  }
  return , @($calls)
}

# Opts the home in: makes the quiet ssh stand-in (New-ConformanceSshStandIn, name quiet, exits 0), which makes it the
# home's default AGENTSPACE_SSH_CMD for every lease CLI run from then on, unless a check names another value. Returns
# its path. A check calls it once, right after New-ConformanceHome, and reads its calls with Get-ConformanceQuietSshCalls.
function Enable-ConformanceQuietSsh {
  param([Parameter(Mandatory)]$ConformanceHome)
  return (New-ConformanceSshStandIn -ConformanceHome $ConformanceHome -Name $script:ConformanceQuietSshName)
}

# The calls the quiet stand-in recorded (Get-ConformanceSshStandInCalls). Like it, it returns the array whole, so a caller
# assigns it as it is ($calls = Get-ConformanceQuietSshCalls ...) and MUST NOT wrap the call in @(): that makes an array of one
# array, whose Count is 1 even when no call was recorded.
function Get-ConformanceQuietSshCalls {
  param([Parameter(Mandatory)]$ConformanceHome)
  $calls = Get-ConformanceSshStandInCalls -ConformanceHome $ConformanceHome -Name $script:ConformanceQuietSshName
  return , $calls
}

# The ssh a lease CLI run of this home gets by default: the quiet stand-in when the home opted in (its file is in the
# home's tripwire folder), and otherwise the ssh tripwire, made now when it is not there.
function Get-ConformanceDefaultSsh {
  param([Parameter(Mandatory)]$ConformanceHome)
  $quiet = Join-Path (Split-Path -Parent (Get-ConformanceSshTripwirePath -ConformanceHome $ConformanceHome)) "ssh-$($script:ConformanceQuietSshName).cmd"
  if (Test-Path -LiteralPath $quiet -PathType Leaf) { return (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $quiet) }
  return (Initialize-ConformanceSshTripwire -ConformanceHome $ConformanceHome)
}

# --- The AWS stand-in (see the header) ---------------------------------------------------------------------------

# The name of the stand-in every lease CLI run gets unless the check names another value.
$script:ConformanceDefaultAwsName = 'default'

# The account ID the stand-ins answer with, as the three pieces their files hold, so that the whole ID is in no file of
# a home and a check can search the home for it.
$script:ConformanceAwsAccountPieces = @('1111', '2222', '3333')

# The made-up instance ID of every host record these checks seed `ready`, of the form state.md gives. A `ready` lease's
# host is named by its record's instance ID (D210 Y4), and a record with none makes the create warn on stderr.
$script:ConformanceInstanceId = 'i-1234567890abcdef0'

# The stand-ins' answers other than `works`, by name: the line each writes to stderr and its exit code. The texts are the
# AWS CLI's. The first three are an expired or missing sign-in (lease-api.md, "The sign-in check"; driver.md,
# check_sign_in), and none of the others is one: the last four hold the word `expired` in a text that names a
# certificate or says `Signature expired`, in two letter cases.
$script:ConformanceAwsFailures = [ordered]@{
  'session-expired'   = @{ Exit = 255; Text = 'Your session has expired. Please reauthenticate using ''aws login''.' }
  'token-expired'     = @{ Exit = 254; Text = 'An error occurred (ExpiredToken) when calling the GetCallerIdentity operation: The security token included in the request is expired' }
  'no-credentials'    = @{ Exit = 253; Text = 'Unable to locate credentials. You can configure credentials by running "aws login".' }
  'access-denied'     = @{ Exit = 254; Text = 'An error occurred (AccessDenied) when calling the GetCallerIdentity operation: User is not authorized to perform: sts:GetCallerIdentity' }
  'connection'        = @{ Exit = 255; Text = 'Could not connect to the endpoint URL: "https://sts.us-east-2.amazonaws.com/"' }
  'certificate'       = @{ Exit = 255; Text = 'SSL validation failed for https://sts.us-east-2.amazonaws.com/ [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: certificate has expired (_ssl.c:1006)' }
  'certificate-upper' = @{ Exit = 255; Text = 'SSL VALIDATION FAILED: CERTIFICATE VERIFY FAILED: CERTIFICATE HAS EXPIRED' }
  'signature'         = @{ Exit = 254; Text = 'An error occurred (SignatureDoesNotMatch) when calling the GetCallerIdentity operation: Signature expired: 20261222T120000Z is now earlier than 20261222T121500Z' }
  'signature-upper'   = @{ Exit = 254; Text = 'AN ERROR OCCURRED (SIGNATUREDOESNOTMATCH): SIGNATURE EXPIRED: 20261222T120000Z IS NOW EARLIER THAN 20261222T121500Z' }
}

# The stand-ins' answers other than `works` and `hang` to the call that names a lease's host, in the same form. A refusal
# names an instance and an account, as AWS's own does, so that a check can see that neither reaches the command's output;
# the account is in the stand-in's three pieces.
$script:ConformanceAwsNameFailures = [ordered]@{
  'refused' = @{ Exit = 254; Text = "An error occurred (UnauthorizedOperation) when calling the CreateTags operation: User arn:aws:iam::%AsA%%AsB%%AsC%:user/stand-in is not authorized to tag instance/$($script:ConformanceInstanceId)" }
  'expired' = @{ Exit = 255; Text = 'Your session has expired. Please reauthenticate using ''aws login''.' }
}

# The folder the AWS stand-ins and their records are in: the tripwires' folder, outside the profile.
function Get-ConformanceAwsDir {
  param([Parameter(Mandatory)]$ConformanceHome)
  Split-Path -Parent (Get-ConformanceTripwirePath -ConformanceHome $ConformanceHome)
}

# Makes an AWS stand-in in the home, tripwire\aws-<Name>.cmd, and returns its full path. Each start appends the raw %* of
# the call to aws-<Name>-calls.txt beside it, so the file holds the calls in their order. A call that is neither
# `sts get-caller-identity --region <one value> --output json` nor the naming call in the header's form appends one line to
# aws-unexpected.txt and exits 1. To the first it answers:
# - `works`: a made-up caller identity on stdout, exit 0;
# - a name of $script:ConformanceAwsFailures: that line on stderr and that exit code;
# - `hang`: it starts a pwsh child that writes its process ID and start time to the file
#   Get-ConformanceAwsStandInChildPath names, sleeps 600 seconds, and answers nothing.
# With -WorksFirst N the first N starts answer `works`, and only those after them answer -Answer. The starts are counted
# one after another, so a stand-in with -WorksFirst MUST NOT be shared by commands that run at once.
# -BeforeAnswer is PowerShell text that a pwsh child runs, its output dropped, each time before -Answer is given, for a
# check that changes the home while the command waits on the stand-in.
# The naming call has an answer of its own, -NameAnswer, and takes nothing from -Answer, -WorksFirst or -BeforeAnswer:
# - `works`: nothing, exit 0;
# - a name of $script:ConformanceAwsNameFailures: that line on stderr and that exit code;
# - `hang`: as above, its child's file being Get-ConformanceAwsStandInChildPath's for the name `<Name>-naming`.
#
# How cmd.exe hands the naming call to the script. The program starts the script as `cmd.exe /e:ON /v:OFF /d /c ""<script>"
# <arguments>"` (Rust's std::process::Command), and an argument with any character but a letter, a digit and #$*+-./:?@\_
# is put in double quotes. So the two tags are in quotes and the rest are bare, and %* holds:
#   ec2 create-tags --region <r> --output json --resources <i> --tags "Key=Name,Value=agentspace - ..." "Key=agentspace,Value=true"
# cmd.exe splits a script's arguments at spaces, tabs, `,`, `;` and `=` outside quotes, so each tag is one argument, and
# after nine shifts %~1 and %~2 are the tags without their quotes. Unquoted, %~1 would be `Key`. `shift` leaves %* as it is.
# **It MUST be `shift /1`**: a plain `shift` moves %0 too, and %~dp0, which finds this script's own files, would then be the
# current folder.
# A name is letters, digits and hyphens.
function New-ConformanceAwsStandIn {
  param(
    [Parameter(Mandatory)]$ConformanceHome,
    [Parameter(Mandatory)][string]$Name,
    [string]$Answer = 'works',
    [ValidateRange(0, 9)][int]$WorksFirst = 0,
    [string]$BeforeAnswer = '',
    [string]$NameAnswer = 'works',
    [ValidatePattern('\A[a-z0-9-]+\.[a-z0-9-]+\z')][string]$MachineType
  )
  if ($Name -cnotmatch '\A[A-Za-z0-9-]+\z') { throw 'Refusing an AWS stand-in name that is not letters, digits and hyphens.' }
  if ($Answer -cne 'works' -and $Answer -cne 'hang' -and -not $script:ConformanceAwsFailures.Contains($Answer)) { throw "There is no AWS stand-in answer '$Answer'." }
  if ($NameAnswer -cne 'works' -and $NameAnswer -cne 'hang' -and -not $script:ConformanceAwsNameFailures.Contains($NameAnswer)) { throw "There is no AWS stand-in answer '$NameAnswer' to the naming call." }
  $dir = Get-ConformanceAwsDir -ConformanceHome $ConformanceHome
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $dir) | Out-Null
  $pwshExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  $utf8 = [Text.UTF8Encoding]::new($false)
  $lines = [System.Collections.Generic.List[string]]::new()
  $lines.Add('@echo off')
  $lines.Add('setlocal DisableDelayedExpansion')
  $lines.Add('if "%~1"=="ec2" if "%~2"=="describe-volumes" (echo {"Volumes":[]} & exit /b 0)')
  $lines.Add('if "%~1"=="ec2" if "%~2"=="describe-snapshots" (echo {"Snapshots":[]} & exit /b 0)')
  # The observation has its own answer and leaves the sign-in and naming counters alone (D261 G11).
  $lines.Add('if "%~1 %~2"=="ec2 describe-instances" goto machine')
  $lines.Add(">>`"%~dp0aws-$Name-calls.txt`" echo(%*")
  $lines.Add('if "%~1"=="ec2" goto naming')
  $lines.Add('if not "%~1"=="sts" goto mistake')
  $lines.Add('if not "%~2"=="get-caller-identity" goto mistake')
  $lines.Add('if not "%~3"=="--region" goto mistake')
  $lines.Add('if "%~4"=="" goto mistake')
  $lines.Add('if not "%~5"=="--output" goto mistake')
  $lines.Add('if not "%~6"=="json" goto mistake')
  $lines.Add('if not "%~7"=="" goto mistake')
  for ($n = 1; $n -le $WorksFirst; $n++) {
    $lines.Add("if exist `"%~dp0aws-$Name-seen-$n.txt`" goto after$n")
    $lines.Add(">`"%~dp0aws-$Name-seen-$n.txt`" echo seen")
    $lines.Add('goto works')
    $lines.Add(":after$n")
  }
  if ($BeforeAnswer) {
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path (Join-Path $dir "aws-$Name-before.ps1")), $utf8.GetBytes($BeforeAnswer + "`n"))
    $lines.Add("`"$pwshExe`" -NoProfile -NonInteractive -File `"%~dp0aws-$Name-before.ps1`" >nul 2>&1")
  }
  if ($Answer -ceq 'works') {
    $lines.Add('goto works')
  } elseif ($Answer -ceq 'hang') {
    foreach ($line in (Get-ConformanceAwsHangLines -ConformanceHome $ConformanceHome -Name $Name)) { $lines.Add($line) }
  } else {
    $failure = $script:ConformanceAwsFailures[$Answer]
    $lines.Add(">&2 echo($($failure.Text)")
    $lines.Add("exit /b $($failure.Exit)")
  }
  $a, $b, $c = $script:ConformanceAwsAccountPieces
  $pieces = @("set `"AsA=$a`"", "set `"AsB=$b`"", "set `"AsC=$c`"")
  $lines.Add(':works')
  foreach ($line in $pieces) { $lines.Add($line) }
  $lines.Add('echo({"UserId": "AIDASTANDIN", "Account": "%AsA%%AsB%%AsC%", "Arn": "arn:aws:iam::%AsA%%AsB%%AsC%:user/stand-in"}')
  $lines.Add('exit /b 0')
  # The naming call: its first nine arguments, then one or two tags, whole, and nothing more.
  $prefix = 'Key=Name,Value=agentspace - project: '
  $mark = 'Key=agentspace,Value=true'
  $lines.Add(':naming')
  $lines.Add('if not "%~2"=="create-tags" goto mistake')
  $lines.Add('if not "%~3"=="--region" goto mistake')
  $lines.Add('if "%~4"=="" goto mistake')
  $lines.Add('if not "%~5"=="--output" goto mistake')
  $lines.Add('if not "%~6"=="json" goto mistake')
  $lines.Add('if not "%~7"=="--resources" goto mistake')
  $lines.Add('if "%~8"=="" goto mistake')
  $lines.Add('if not "%~9"=="--tags" goto mistake')
  for ($n = 1; $n -le 9; $n++) { $lines.Add('shift /1') }
  $lines.Add("if `"%~1`"==`"$mark`" goto lasttag")
  $lines.Add('set "AsT=%~1"')
  $lines.Add('if not defined AsT goto mistake')
  $lines.Add("if not `"%AsT:~0,$($prefix.Length)%`"==`"$prefix`" goto mistake")
  $lines.Add('shift /1')
  $lines.Add("if not `"%~1`"==`"$mark`" goto mistake")
  $lines.Add(':lasttag')
  $lines.Add('if not "%~2"=="" goto mistake')
  if ($NameAnswer -ceq 'works') {
    $lines.Add('exit /b 0')
  } elseif ($NameAnswer -ceq 'hang') {
    foreach ($line in (Get-ConformanceAwsHangLines -ConformanceHome $ConformanceHome -Name "$Name-naming")) { $lines.Add($line) }
  } else {
    $failure = $script:ConformanceAwsNameFailures[$NameAnswer]
    foreach ($line in $pieces) { $lines.Add($line) }
    $lines.Add(">&2 echo($($failure.Text)")
    $lines.Add("exit /b $($failure.Exit)")
  }
  $lines.Add(':machine')
  $lines.Add('if not "%~3 %~5 %~6 %~7"=="--region --output json --instance-ids" goto mistake')
  $lines.Add('if "%~8"=="" goto mistake')
  $lines.Add('if not "%~9"=="" goto mistake')
  if ($MachineType) { $lines.Add("set `"AS_FIXTURE_TYPE=$MachineType`"") }
  $lines.Add('if not defined AS_FIXTURE_TYPE set "AS_FIXTURE_TYPE=m9g.xlarge"')
  $lines.Add('echo {"Reservations":[{"Instances":[{"InstanceId":"%~8","State":{"Name":"running"},"InstanceType":"%AS_FIXTURE_TYPE%"}]}]}')
  $lines.Add('exit /b 0')
  $lines.Add(':mistake')
  $lines.Add(">>`"%~dp0aws-unexpected.txt`" echo($Name")
  $lines.Add('exit /b 1')
  $path = Join-Path $dir "aws-$Name.cmd"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.Encoding]::ASCII.GetBytes((($lines -join "`r`n") + "`r`n")))
  return (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path)
}

# The lines of a stand-in that answers nothing, for New-ConformanceAwsStandIn: a pwsh child, whose script this writes, says
# in aws-<Name>-child.txt who it is and sleeps 600 seconds.
function Get-ConformanceAwsHangLines {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Name)
  $dir = Get-ConformanceAwsDir -ConformanceHome $ConformanceHome
  $child = @(
    '$self = Get-Process -Id $PID',
    "[IO.File]::WriteAllText((Join-Path `$PSScriptRoot 'aws-$Name-child.txt'), (`"`$PID `" + `$self.StartTime.ToFileTimeUtc()))",
    'Start-Sleep -Seconds 600') -join "`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path (Join-Path $dir "aws-$Name-child.ps1")), [Text.UTF8Encoding]::new($false).GetBytes($child + "`n"))
  $pwshExe = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
  "`"$pwshExe`" -NoProfile -NonInteractive -File `"%~dp0aws-$Name-child.ps1`""
  'exit /b 255'
}

# The calls an AWS stand-in recorded, in order, each as its arguments in one line, with the quotes around an argument
# that holds no space taken off. An empty array when it never ran. The array comes back whole (return , ...), so a
# caller assigns it as it is and MUST NOT wrap the call in @().
function Get-ConformanceAwsStandInCalls {
  param([Parameter(Mandatory)]$ConformanceHome, [string]$Name = $script:ConformanceDefaultAwsName)
  $log = Join-Path (Get-ConformanceAwsDir -ConformanceHome $ConformanceHome) "aws-$Name-calls.txt"
  if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return , @() }
  $calls = @(Read-ConformanceLines $log | Where-Object { $_ -ne '' } | ForEach-Object { ($_ -creplace '(?<=\A| )"([^" ]+)"(?= |\z)', '$1').TrimEnd() })
  return , $calls
}

# Where a `hang` stand-in's child writes its process ID and start time, as a file time, one space between them.
function Get-ConformanceAwsStandInChildPath {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Name)
  Join-Path (Get-ConformanceAwsDir -ConformanceHome $ConformanceHome) "aws-$Name-child.txt"
}

# How many starts of any AWS stand-in of this home were neither the sign-in check's call nor the naming call.
function Get-ConformanceAwsMistakes {
  param([Parameter(Mandatory)]$ConformanceHome)
  $marker = Join-Path (Get-ConformanceAwsDir -ConformanceHome $ConformanceHome) 'aws-unexpected.txt'
  if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { return 0 }
  return @(Read-ConformanceLines $marker | Where-Object { $_ -ne '' }).Count
}

# A path in the home that names no program, for a check of an AWS CLI that cannot be run. Nothing is made there.
function Get-ConformanceMissingAws {
  param([Parameter(Mandatory)]$ConformanceHome)
  Join-Path (Get-ConformanceAwsDir -ConformanceHome $ConformanceHome) 'no-such-aws.exe'
}

# The AWS stand-in a lease CLI run of this home gets by default, made now when it is not there.
function Get-ConformanceDefaultAws {
  param([Parameter(Mandatory)]$ConformanceHome)
  $path = Join-Path (Get-ConformanceAwsDir -ConformanceHome $ConformanceHome) "aws-$($script:ConformanceDefaultAwsName).cmd"
  if (Test-Path -LiteralPath $path -PathType Leaf) { return (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path) }
  return (New-ConformanceAwsStandIn -ConformanceHome $ConformanceHome -Name $script:ConformanceDefaultAwsName)
}

# Starts a program as a separate process, captures its output as bytes, and returns the result.
# stdin is always redirected: it carries $InputText when given, and is closed at once otherwise, so
# a program that reads it never waits for a terminal.
function Start-ConformanceProcess {
  param(
    [Parameter(Mandatory)][string]$FilePath,
    [string[]]$Arguments = @(),
    [Parameter(Mandatory)][System.Collections.IDictionary]$ChildEnvironment,
    [string]$InputText,
    [int]$TimeoutSeconds = 180,
    [string]$WorkingDirectory
  )
  $utf8 = [Text.UTF8Encoding]::new($false)
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = $FilePath
  foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  if ($WorkingDirectory) { $psi.WorkingDirectory = $WorkingDirectory }
  foreach ($name in $ChildEnvironment.Keys) {
    if ($null -eq $ChildEnvironment[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$ChildEnvironment[$name] }
  }
  try {
    $p = [Diagnostics.Process]::Start($psi)
  } catch {
    return [pscustomobject]@{
      ExitCode = -1; Stdout = ''; Stderr = (ConvertTo-ConformanceMasked "Could not start the program: $($_.Exception.Message)")
      StdoutBytes = [byte[]]@(); StderrBytes = [byte[]]@(); TimedOut = $false
      StartTimeUtc = $null; ExitTimeUtc = $null
    }
  }
  # The process's own start and exit times, as file times (Int64, the form ToFileTimeUtc gives), each read in
  # its own try: $null when the read fails, and on a timeout, whose exit is this call's own kill and no
  # program's. A check that needs the moment the program exited reads ExitTimeUtc, not the return of this call
  # (D147 E1, #0409).
  $startTimeUtc = $null
  try { $startTimeUtc = [long]$p.StartTime.ToFileTimeUtc() } catch { $startTimeUtc = $null }
  $out = [IO.MemoryStream]::new()
  $err = [IO.MemoryStream]::new()
  $t1 = $p.StandardOutput.BaseStream.CopyToAsync($out)
  $t2 = $p.StandardError.BaseStream.CopyToAsync($err)
  try {
    if ($PSBoundParameters.ContainsKey('InputText') -and $InputText) {
      $bytes = $utf8.GetBytes($InputText)
      $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
    }
    $p.StandardInput.Close()
  } catch { }
  $timedOut = $false
  if (-not $p.WaitForExit($TimeoutSeconds * 1000)) {
    # Only the process this call started, and its children.
    $timedOut = $true
    try { $p.Kill($true) } catch { }
    [void]$p.WaitForExit(10000)
  }
  [void]$t1.Wait(10000)
  [void]$t2.Wait(10000)
  $outBytes = $out.ToArray()
  $errBytes = $err.ToArray()
  $exitTimeUtc = $null
  if (-not $timedOut) {
    try { $exitTimeUtc = [long]$p.ExitTime.ToFileTimeUtc() } catch { $exitTimeUtc = $null }
  } else {
    $startTimeUtc = $null
  }
  [pscustomobject]@{
    ExitCode = if ($timedOut) { -1 } else { $p.ExitCode }
    Stdout = $utf8.GetString($outBytes)
    Stderr = $utf8.GetString($errBytes)
    StdoutBytes = $outBytes
    StderrBytes = $errBytes
    TimedOut = $timedOut
    StartTimeUtc = $startTimeUtc
    ExitTimeUtc = $exitTimeUtc
  }
}

# Parses a JSON document into hashtables and arrays, keeping every time as a string, or returns $null.
function ConvertFrom-ConformanceJson {
  param([string]$Text)
  if ([string]::IsNullOrWhiteSpace($Text)) { return $null }
  try { return ($Text | ConvertFrom-Json -AsHashtable -DateKind String -Depth 50 -ErrorAction Stop) } catch { return $null }
}

# The form of the line a `create` writes first, which says how it read the request, with its line feed and no question
# (lease-api.md, Output; D249 W5). A check that means the line byte for byte compares Reading or RawStderr itself.
$script:ConformanceReadingForm = '\A(That request is parsed as CPU: (?:[0-9]+|unknown), mem: (?:[0-9]+ GiB|unknown), OS: [^,\r\n]*, arch: [^,\r\n]*, GPU: (?:none|l4|l40s)\.' +
  '(?: Host [a-z0-9-]{3,30} of [a-z0-9-]{1,32} is (?:there already|new, and is made for this lease)\.)?' +
  '(?: Fast scratch at (?:S:|/data/fast-scratch) is empty at every start of the host\.|' +
  ' This GPU machine has its own NVMe disk at no extra cost\. Add --ephemeral-local-nvme to use it\.)?)\n'

# Adds Reading and RawStderr to a run's result, and takes the reading line off Stderr and StderrBytes when $Create says
# that the run was a `lease create` and stderr's first line is that line (see the header, "THE READING LINE").
function Split-ConformanceReading {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][bool]$Create)
  $raw = [string]$Run.Stderr
  $reading = ''
  if ($Create) {
    $m = [regex]::Match($raw, $script:ConformanceReadingForm)
    if ($m.Success) {
      $reading = $m.Groups[1].Value
      $taken = [Text.UTF8Encoding]::new($false).GetByteCount($m.Value)
      $rest = [byte[]]::new($Run.StderrBytes.Length - $taken)
      [Array]::Copy([byte[]]$Run.StderrBytes, $taken, $rest, 0, $rest.Length)
      $Run.Stderr = $raw.Substring($m.Length)
      $Run.StderrBytes = $rest
    }
  }
  $Run | Add-Member -NotePropertyName Reading -NotePropertyValue $reading
  $Run | Add-Member -NotePropertyName RawStderr -NotePropertyValue $raw
}

# D260 P5. A lane can run against the installed programs or the build it names. Ask each CLI once in
# this runspace, with the same isolation as the create. A failed probe MUST NOT select the older syntax.
$script:ConformanceHostFlag = [System.Collections.Generic.Dictionary[string,bool]]::new([StringComparer]::Ordinal)
function Test-ConformanceHostFlag {
  param([Parameter(Mandatory)]$ConformanceHome)
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
  if (-not $program) { throw 'No CLI was found for the lease create help.' }
  if (-not $script:ConformanceHostFlag.ContainsKey($program)) {
    $help = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $ConformanceHome -Arguments @('lease', 'create', '--help') -TimeoutSeconds 30
    if ($help.TimedOut -or $help.ExitCode -ne 0 -or -not $help.Stdout.Contains('--project <')) {
      throw "The help of lease create could not be read (exit $($help.ExitCode))."
    }
    $script:ConformanceHostFlag[$program] = $help.Stdout -cmatch '(?<!\S)--host(?=\s|$)'
  }
  return $script:ConformanceHostFlag[$program]
}

# D259 H5, including the platform spellings the CLI accepts. A test of an unsupported platform
# needs a separate name, so it never asks for an existing host on another platform.
function Get-ConformanceHostName {
  param([AllowEmptyString()][string]$Platform = 'linux/arm64')
  switch -Regex ($Platform.Trim()) {
    '\Alinux/(?:aarch64|arm64)(?:/v8)?\z' { return 'architect' }
    '\Alinux/(?:amd64|x86[-_]64)\z' { return 'architect-amd64' }
    '\Awindows/(?:amd64|x86[-_]64)\z' { return 'gpu-desktop' }
    default { return 'unsupported-platform' }
  }
}

# Several fixtures use the same made-up ID on different hosts. Select the machine by the request.
# Only a syntactically valid type from this case's throwaway registry can enter the batch script.
function Get-ConformanceMachineType($ConformanceHome, [string[]]$Arguments) {
  $fields = @{ platform = 'linux/arm64' }
  for ($i = 2; $i -lt $Arguments.Count; $i++) {
    if ($Arguments[$i] -match '^--(project|platform|host)=(.*)$') { $fields[$Matches[1]] = $Matches[2].Trim() }
    elseif ($Arguments[$i] -match '^--(project|platform|host)$' -and $i + 1 -lt $Arguments.Count) { $fields[$Matches[1]] = $Arguments[++$i].Trim() }
  }
  $file = Assert-ConformancePath -ConformanceHome $ConformanceHome -Path (Join-Path $ConformanceHome.UserProfile '.agentspace\hosts.json')
  try {
    $doc = ConvertFrom-Json -AsHashtable -DateKind String -InputObject ([IO.File]::ReadAllText($file)) -ErrorAction Stop
    foreach ($r in $doc['hosts']) {
      $platform = $r['platform'] ?? 'linux/arm64'
      $name = $r['host'] ?? (Get-ConformanceHostName $platform)
      if ($r['project'] -ne $fields['project'] -or ($fields['host'] -and $name -ne $fields['host'])) { continue }
      if ($r['instance_type'] -cmatch '\A[a-z0-9-]+\.[a-z0-9-]+\z') { return $r['instance_type'] }
    }
  } catch {
    # A deliberately broken registry belongs to the command's refusal cases.
  }
  return 'm9g.xlarge'
}

# Returns the whole line, including lease create. A help request MUST keep the line as given.
# The usage, plan and compatibility cases without --project omit --host on purpose. They check
# that the missing project or an earlier usage error wins. With a project, a test of a missing
# host MUST pass -OmitHost.
function Get-ConformanceLeaseArguments {
  param(
    [Parameter(Mandatory)]$ConformanceHome,
    [string[]]$Arguments = @(),
    [switch]$OmitHost
  )
  if ($OmitHost -or $Arguments.Count -lt 3 -or $Arguments[0] -ine 'lease' -or $Arguments[1] -ine 'create' -or
      ($Arguments -imatch '\A(?:-h\z|--help\z|--host(?:=|\z))') -or -not ($Arguments -imatch '\A--project(?:=|\z)')) {
    return , $Arguments
  }
  if (-not (Test-ConformanceHostFlag -ConformanceHome $ConformanceHome)) { return , $Arguments }
  $platform = 'linux/arm64'
  for ($i = 2; $i -lt $Arguments.Count; $i++) {
    if ($Arguments[$i] -ieq '--platform' -and $i + 1 -lt $Arguments.Count) { $platform = $Arguments[$i + 1]; break }
    if ($Arguments[$i] -imatch '\A--platform=(.*)\z') { $platform = $Matches[1]; break }
  }
  # Insert before the options, preserving even a trailing flag whose missing value the case checks.
  return , ([string[]]@($Arguments[0], $Arguments[1], '--host', (Get-ConformanceHostName $platform)) + $Arguments[2..($Arguments.Count - 1)])
}

# Runs the program a conformance variable names, as a separate process inside a throwaway home.
# Returns ExitCode, Stdout, Stderr, Json (stdout parsed, or $null), ErrorJson (stderr parsed, or
# $null), StdoutBytes, StderrBytes, TimedOut, Reading and RawStderr (see the header, "THE READING LINE").
function Invoke-ConformanceProgram {
  param(
    [Parameter(Mandatory)][string]$Variable,
    [Parameter(Mandatory)]$ConformanceHome,
    [string[]]$Arguments = @(),
    [string]$InputJson,
    [hashtable]$Environment = @{},
    [int]$TimeoutSeconds = 180,
    [switch]$OmitHost
  )
  $program = Get-ConformanceProgram -Variable $Variable
  if (-not $program) {
    return [pscustomobject]@{
      ExitCode = -1; Stdout = ''; Stderr = "Neither $Variable nor its default names a program."
      StdoutBytes = [byte[]]@(); StderrBytes = [byte[]]@(); TimedOut = $false; Json = $null; ErrorJson = $null
      Reading = ''; RawStderr = "Neither $Variable nor its default names a program."
    }
  }
  # The lease CLI, and only it, gets the provisioning-run tripwire and the ssh's default (the ssh tripwire, or the
  # home's quiet stand-in) unless the check names another value (a stand-in of its own, an empty value, or $null to
  # remove the variable). It also gets the AWS stand-in's default, which a check MAY replace with another program's
  # path, and MUST NOT empty or remove, since either would start the real AWS CLI.
  $runEnvironment = @{}
  if ($Variable -ceq 'AGENTSPACE_CMD') {
    $runEnvironment['AGENTSPACE_PROVISION_CMD'] = Initialize-ConformanceTripwire -ConformanceHome $ConformanceHome
    # The ssh a touch or a renew makes (D172 K7): the home's quiet stand-in when it opted in, else the ssh tripwire.
    $runEnvironment['AGENTSPACE_SSH_CMD'] = Get-ConformanceDefaultSsh -ConformanceHome $ConformanceHome
    # The sign-in check's `aws` (D188): the stand-in that answers it.
    if ($Environment.ContainsKey('AGENTSPACE_AWS_CMD') -and [string]::IsNullOrWhiteSpace([string]$Environment['AGENTSPACE_AWS_CMD'])) {
      throw 'An empty AGENTSPACE_AWS_CMD for the lease CLI is refused: it would start the real AWS CLI.'
    }
    $runEnvironment['AGENTSPACE_AWS_CMD'] = Get-ConformanceDefaultAws -ConformanceHome $ConformanceHome
  }
  foreach ($key in $Environment.Keys) { $runEnvironment[$key] = $Environment[$key] }
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $ConformanceHome -Override $runEnvironment
  if ($Variable -ceq 'AGENTSPACE_CMD') {
    $Arguments = Get-ConformanceLeaseArguments -ConformanceHome $ConformanceHome -Arguments $Arguments -OmitHost:$OmitHost
    if ($Arguments.Count -ge 2 -and $Arguments[1] -ieq 'create') {
      $childEnv['AS_FIXTURE_TYPE'] = Get-ConformanceMachineType $ConformanceHome $Arguments
    }
  }
  $splat = @{ FilePath = $program; Arguments = $Arguments; ChildEnvironment = $childEnv; TimeoutSeconds = $TimeoutSeconds }
  if ($PSBoundParameters.ContainsKey('InputJson')) { $splat['InputText'] = $InputJson }
  $r = Start-ConformanceProcess @splat
  $create = $Variable -ceq 'AGENTSPACE_CMD' -and $Arguments.Count -ge 2 -and $Arguments[0] -ieq 'lease' -and $Arguments[1] -ieq 'create'
  Split-ConformanceReading -Run $r -Create $create
  $r | Add-Member -NotePropertyName Json -NotePropertyValue (ConvertFrom-ConformanceJson $r.Stdout)
  $r | Add-Member -NotePropertyName ErrorJson -NotePropertyValue (ConvertFrom-ConformanceJson $r.Stderr)
  return $r
}

# Throws when a path holds a dollar sign or a percent sign, which is an unexpanded variable in either
# shell ($H in PowerShell, %USERPROFILE% in cmd): such a path once made PowerShell take a folder inside
# the checkout as USERPROFILE (D141 A13, #0369). The harness builds every home from $env:TEMP and never
# makes a path with either character, so a legitimate path never holds one. The message names the fault
# and prints the path only through the mask, never unmasked.
function Assert-ConformanceNoVariableCharacter {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Path, [Parameter(Mandatory)][string]$What)
  if ($Path.Contains('$') -or $Path.Contains('%')) {
    throw ('Refusing ' + $What + ' that holds a dollar sign or a percent sign, an unexpanded variable: ' + (ConvertTo-ConformanceMasked $Path))
  }
}

# Checks a home's root before the home exists, and again when it is removed: returns the root's full
# path, or throws unless it is a folder named agentspace-conformance-<something> directly under
# $env:TEMP and, when it already exists, not a reparse point (a junction or a symbolic link), because
# a create or a delete through one could reach outside the temp folder. This is the one check that
# does not go through Assert-ConformancePath, because Assert-ConformancePath measures a path against
# a home's root, and this check is what makes that root safe to measure against. New-ConformanceHome
# creates the root, and Remove-ConformanceHome deletes it, only through this check at the call.
function Assert-ConformanceHomeRoot {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Root)
  if ([string]::IsNullOrWhiteSpace($Root)) { throw 'Refusing an empty path: it is not a conformance home under the temp folder.' }
  Assert-ConformanceNoVariableCharacter -Path $Root -What 'a conformance home'
  Assert-ConformanceNoVariableCharacter -Path ([string]$env:TEMP) -What 'a temp folder'
  $full = [IO.Path]::GetFullPath($Root).TrimEnd('\')
  $temp = [IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')
  if ((Split-Path -Parent $full) -ne $temp -or (Split-Path -Leaf $full) -notlike 'agentspace-conformance-*') {
    throw "Refusing a folder that is not a conformance home under the temp folder: $(ConvertTo-ConformanceMasked $full)"
  }
  $item = Get-Item -LiteralPath $full -Force -ErrorAction SilentlyContinue
  if ($null -ne $item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
    throw "Refusing a conformance home that is a junction or symbolic link: $(ConvertTo-ConformanceMasked $full)"
  }
  return $full
}

# The owner lock and the sweep (E1.4-T04-S03, #0411, carrying #0403; D147 E3; docs/conformance.md, "The
# owner lock and the sweep").
# - Every conformance home a run makes holds a lock file, $script:ConformanceHomeLockName in the home's root,
#   made by New-ConformanceHomeRoot right after the root, before anything else is written in the home. It is
#   created and opened in one call (FileMode CreateNew, FileShare None), so no moment exists when the file is
#   there and another process can open it, and it stays open for the run's whole life. Windows closes a killed
#   process's handles, so a killed run's lock can be opened; a live run's cannot. The handle is not
#   inheritable, so no child of the run holds it.
# - The open locks are kept per process, in AppDomain data, so every runspace and every dot-sourced copy of
#   the harness in the process sees the same ones.
# - The sweep (Invoke-ConformanceHomeSweep) looks only directly under $env:TEMP, and only at folders whose
#   names match one of the two exact forms below, anchored and case-sensitive. It removes a folder only when it
#   opens that folder's lock file exclusively, and holds it while it removes the folder's contents; then it
#   releases the lock and removes the lock file and the folder. A folder with no lock file is left and counted,
#   whatever its age. A name or an age removes nothing (D144 C10 holds). A junction or symbolic link at the
#   folder or inside it is never followed: the folder is left and counted as refused. A lock that cannot be
#   opened is left, counted as held. A removal that fails partway leaves the rest, the lock file included, and
#   is counted. The sweep never fails the run that runs it.
# - A run's home makers (New-ConformanceHome, New-WtHome in box\windows\tests, and the keeper suite's
#   Initialize-KeeperRun) sweep once per process, at the first home they make, before it is made
#   (Invoke-ConformanceRunSweep), and print one count line then, only when a count is not zero.
# - When a run makes a home's root and cannot make its lock, it prints one fixed FAIL line and stops, and the
#   folder it made goes by that run's own removal, on its own path (New-ConformanceHome's and New-WtHome's
#   removal through Remove-ConformanceHome, and the keeper suite's Remove-KeeperRunHome), with the same checks
#   and retries as any end-of-run removal: that is D144 C10's end-of-run cleanup, never a sweep. The roots a
#   process made are kept per process, as the locks are (Test-ConformanceHomeMade), so a removal on that path
#   takes only a root its own run made. Only a run killed between making the root and making the lock leaves a
#   lock-less folder, and the sweep leaves and counts that.
# - A root is recorded as made only once its New-Item, which MUST carry -ErrorAction Stop, has returned without an
#   error. When a folder of the root's name already exists (another run's home, under a name that collided), the
#   New-Item throws whatever the caller's $ErrorActionPreference: the run prints its own fixed FAIL line and
#   stops, the folder is never recorded as this run's, and no removal of this run's takes it or its lock.
$script:ConformanceHomeLockName = 'agentspace-conformance.lock'
$script:ConformanceHomeForms = @('\Aagentspace-conformance-[0-9a-f]{12}\z', '\Aagentspace-conformance-keeper-[0-9a-f]{32}\z')

# The process's open owner locks, by the home root's full path, without regard to case.
function Get-ConformanceHomeLocks {
  $domain = [AppDomain]::CurrentDomain
  $locks = $domain.GetData('AgentspaceConformanceHomeLocks')
  if ($null -eq $locks) {
    $locks = [System.Collections.Concurrent.ConcurrentDictionary[string, object]]::new([StringComparer]::OrdinalIgnoreCase)
    $domain.SetData('AgentspaceConformanceHomeLocks', $locks)
  }
  return , $locks
}

# The home roots this process made, by full path, without regard to case: New-ConformanceHomeRoot adds a root
# the moment its folder is made, before its lock. A run's own removal of a root whose lock could not be made
# takes it only when it is here, so it never takes a folder another run made under the same name.
function Get-ConformanceHomesMade {
  $domain = [AppDomain]::CurrentDomain
  $made = $domain.GetData('AgentspaceConformanceHomesMade')
  if ($null -eq $made) {
    $made = [System.Collections.Concurrent.ConcurrentDictionary[string, bool]]::new([StringComparer]::OrdinalIgnoreCase)
    $domain.SetData('AgentspaceConformanceHomesMade', $made)
  }
  return , $made
}

# True when this process made the home root that is given (New-ConformanceHomeRoot).
function Test-ConformanceHomeMade {
  param([Parameter(Mandatory)][string]$Root)
  return (Get-ConformanceHomesMade).ContainsKey([IO.Path]::GetFullPath($Root).TrimEnd('\'))
}

# True when a folder's name is a conformance home's exact form: the harness's (agentspace-conformance-<12 hex>)
# or the keeper suite's (agentspace-conformance-keeper-<32 hex>), lower-case hex, matched case-sensitively.
function Test-ConformanceHomeForm {
  param([AllowEmptyString()][string]$Name)
  foreach ($form in $script:ConformanceHomeForms) { if ($Name -cmatch $form) { return $true } }
  return $false
}

# True when a path is a conformance home's owner lock: the lock's file name, directly in a folder whose name is
# a home's exact form. A check that reads or hashes every file of a home skips it, since the run holds it open.
function Test-ConformanceHomeLockFile {
  param([AllowEmptyString()][string]$Path)
  if ([string]::IsNullOrEmpty($Path)) { return $false }
  $full = [IO.Path]::GetFullPath($Path).TrimEnd('\')
  return ((Split-Path -Leaf $full) -ceq $script:ConformanceHomeLockName) -and (Test-ConformanceHomeForm (Split-Path -Leaf (Split-Path -Parent $full)))
}

# True when this process holds the owner lock of the home whose root is given.
function Test-ConformanceHomeLocked {
  param([Parameter(Mandatory)][string]$Root)
  return (Get-ConformanceHomeLocks).ContainsKey([IO.Path]::GetFullPath($Root).TrimEnd('\'))
}

# Releases this process's owner lock of a home, and returns true when it held one. The lock file stays.
function Unlock-ConformanceHome {
  param([Parameter(Mandatory)][string]$Root)
  $stream = $null
  if (-not (Get-ConformanceHomeLocks).TryRemove([IO.Path]::GetFullPath($Root).TrimEnd('\'), [ref]$stream)) { return $false }
  try { $stream.Dispose() } catch { }
  return $true
}

# Makes a home's root, directly under $env:TEMP, and its owner lock, the first thing in it, and returns the
# root's full path. The run's sweep runs first, once per process (Invoke-ConformanceRunSweep). The root is
# made through Assert-ConformanceHomeRoot at the call, and the lock through Assert-ConformancePath at the call.
# The root is recorded as this process's (Test-ConformanceHomeMade) only once its New-Item has returned without an
# error, and never otherwise. That New-Item MUST carry -ErrorAction Stop, and it sits in a try whose flag is set
# only on the line after it: a folder that already exists by the root's name (another run's home, under a name
# that collided) makes the New-Item throw whatever the caller's $ErrorActionPreference, so it is never recorded,
# and no caller's removal, which takes only a recorded root, ever takes it. That case prints its own fixed FAIL
# line, counts it, and throws, and removes nothing. When the lock cannot be made, it prints one fixed FAIL line,
# counts it, and throws, and it removes nothing itself: its caller's own removal takes the folder it made
# (New-ConformanceHome, New-WtHome, Remove-KeeperRunHome; D147 E3).
function New-ConformanceHomeRoot {
  param([Parameter(Mandatory)][string]$Root)
  Invoke-ConformanceRunSweep
  $full = Assert-ConformanceHomeRoot -Root $Root
  $created = $false
  try {
    New-Item -ItemType Directory -Path (Assert-ConformanceHomeRoot -Root $full) -ErrorAction Stop | Out-Null
    $created = $true
  } catch { $created = $false }
  if (-not $created) {
    Write-Host 'FAIL New-ConformanceHomeRoot: The home''s root could not be made, or a folder of its name already exists, so the run stops and removes nothing'
    $global:ConformanceCounts['FAIL']++
    throw 'The conformance home''s root could not be made.'
    # A caller whose $ErrorActionPreference is SilentlyContinue or Ignore, with no try around the call, has its
    # throw ignored and goes on to the next statement: this return keeps the root unrecorded even then.
    return
  }
  $made = Get-ConformanceHomesMade
  $made[$full] = $true
  $owner = [pscustomobject]@{ Root = $full }
  $stream = $null
  try {
    $stream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $owner -Path (Join-Path $full $script:ConformanceHomeLockName)), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  } catch { $stream = $null }
  if ($null -eq $stream) {
    Write-Host 'FAIL New-ConformanceHomeRoot: The home''s owner lock could not be made, so the run stops; its own cleanup will remove the folder it made'
    $global:ConformanceCounts['FAIL']++
    throw 'The conformance home''s owner lock could not be made.'
  }
  $locks = Get-ConformanceHomeLocks
  $locks[$full] = $stream
  return $full
}

# Removes everything in a home's root but its owner lock, one top-level item at a time, each through
# Assert-ConformancePath at the call, while the run still holds the lock, so that no sweep can take the home
# while its owner removes it. An item that cannot be removed is left for the caller's own removal and its
# retries.
function Clear-ConformanceHomeContent {
  param([Parameter(Mandatory)][string]$Root)
  $owner = [pscustomobject]@{ Root = $Root }
  foreach ($item in @(Get-ChildItem -LiteralPath $Root -Force -ErrorAction SilentlyContinue)) {
    if ($item.Name -ceq $script:ConformanceHomeLockName) { continue }
    try { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $owner -Path $item.FullName) -Recurse -Force -ErrorAction Stop } catch { }
  }
}

# Every file and folder in a home but its owner lock, deepest first, each as Path and IsFolder, found without
# following a junction or a symbolic link: Refused is true, and Entries is empty, when the walk met one anywhere
# in the home. It enters only folders that are not reparse points, and reads names and attributes only.
function Get-ConformanceSweepEntries {
  param([Parameter(Mandatory)][string]$Root)
  $entries = [System.Collections.Generic.List[object]]::new()
  $folders = [System.Collections.Generic.Queue[string]]::new()
  $folders.Enqueue($Root)
  while ($folders.Count -gt 0) {
    $folder = $folders.Dequeue()
    foreach ($item in [IO.DirectoryInfo]::new($folder).EnumerateFileSystemInfos()) {
      if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { return [pscustomobject]@{ Refused = $true; Entries = @() } }
      if ($folder -eq $Root -and $item.Name -ceq $script:ConformanceHomeLockName) { continue }
      $isFolder = ($item.Attributes -band [IO.FileAttributes]::Directory) -ne 0
      $entries.Add([pscustomobject]@{ Path = $item.FullName; IsFolder = $isFolder })
      if ($isFolder) { $folders.Enqueue($item.FullName) }
    }
  }
  # A path is longer than its folder's, so the longest first puts every entry before the folder that holds it.
  return [pscustomobject]@{ Refused = $false; Entries = @($entries | Sort-Object -Property { $_.Path.Length } -Descending) }
}

# The sweep's look at one folder whose name is a home's exact form: returns what it did, Removed, NoLock, Held,
# Refused, Partial or Gone (the folder went before it was looked at, which is not counted). It never throws.
function Remove-ConformanceLeakedHome {
  param([Parameter(Mandatory)][string]$Root)
  $full = $null
  try { $full = Assert-ConformanceHomeRoot -Root $Root } catch { return 'Refused' }
  $owner = [pscustomobject]@{ Root = $full }
  $lockPath = Join-Path $full $script:ConformanceHomeLockName
  $stream = $null
  try {
    $stream = [IO.FileStream]::new((Assert-ConformancePath -ConformanceHome $owner -Path $lockPath), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
  } catch {
    $e = $_.Exception
    while ($e -is [Management.Automation.MethodInvocationException] -and $null -ne $e.InnerException) { $e = $e.InnerException }
    if ($e -is [IO.FileNotFoundException]) { return 'NoLock' }
    if ($e -is [IO.DirectoryNotFoundException]) { return 'Gone' }
    if ($e -is [Management.Automation.RuntimeException] -and $e.Message -like 'Refusing*') { return 'Refused' }
    return 'Held'
  }
  try {
    $walk = Get-ConformanceSweepEntries -Root $full
    if ($walk.Refused) { return 'Refused' }
    foreach ($entry in $walk.Entries) {
      # A folder is empty by now, and is deleted alone, never with what is in it; a file goes with -Force, which
      # clears a read-only attribute. Each path is checked at the call, so a reparse point made since the walk
      # is refused, and the removal stops there.
      if ($entry.IsFolder) {
        [IO.Directory]::Delete((Assert-ConformancePath -ConformanceHome $owner -Path $entry.Path), $false)
      } else {
        Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $owner -Path $entry.Path) -Force -ErrorAction Stop
      }
    }
  } catch {
    return 'Partial'
  } finally {
    $stream.Dispose()
  }
  try {
    Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $owner -Path $lockPath) -Force -ErrorAction Stop
    [IO.Directory]::Delete((Assert-ConformanceHomeRoot -Root $full), $false)
  } catch {
    return 'Partial'
  }
  return 'Removed'
}

# Sweeps the conformance homes directly under $env:TEMP (see above) and returns the counts: Removed, NoLock,
# Held, Refused and Partial. It prints nothing. It throws only when $env:TEMP cannot be listed or holds a
# dollar sign or a percent sign.
function Invoke-ConformanceHomeSweep {
  Assert-ConformanceNoVariableCharacter -Path ([string]$env:TEMP) -What 'a temp folder'
  $temp = [IO.Path]::GetFullPath([string]$env:TEMP).TrimEnd('\')
  $counts = [ordered]@{ Removed = 0; NoLock = 0; Held = 0; Refused = 0; Partial = 0 }
  $names = @(foreach ($folder in [IO.DirectoryInfo]::new($temp).EnumerateDirectories('agentspace-conformance-*')) { if (Test-ConformanceHomeForm $folder.Name) { $folder.Name } })
  foreach ($name in $names) {
    $outcome = Remove-ConformanceLeakedHome -Root (Join-Path $temp $name)
    if ($counts.Contains($outcome)) { $counts[$outcome]++ }
  }
  return [pscustomobject]$counts
}

# The sweep's one line, or $null when every count is zero. It holds counts only, never a path.
function Format-ConformanceSweepLine {
  param([Parameter(Mandatory)]$Counts)
  if ($Counts.Removed + $Counts.NoLock + $Counts.Held + $Counts.Refused + $Counts.Partial -eq 0) { return $null }
  return "Sweep: removed $($Counts.Removed) leaked home(s); left $($Counts.NoLock) without a lock, $($Counts.Held) held, $($Counts.Refused) refused and $($Counts.Partial) not fully removed."
}

# The run's sweep: the first call in a process sweeps and prints the count line when a count is not zero, and
# every later call does nothing. A sweep that stops on an error prints one fixed line and fails nothing.
function Invoke-ConformanceRunSweep {
  $domain = [AppDomain]::CurrentDomain
  if ($null -ne $domain.GetData('AgentspaceConformanceSwept')) { return }
  $domain.SetData('AgentspaceConformanceSwept', $true)
  $line = $null
  try { $line = Format-ConformanceSweepLine -Counts (Invoke-ConformanceHomeSweep) } catch { $line = 'Sweep: The sweep of leaked homes stopped early, and removed nothing more.' }
  if ($line) { Write-Host $line }
}

# Makes a throwaway home: a folder under $env:TEMP that holds a fresh USERPROFILE (with .agentspace
# and .ssh) and a throwaway CA made by the operator's ca under it. Returns Root, UserProfile,
# StateDir, SshDir, CaReady and CaReason. When no CA can be made, CaReady is false and CaReason says
# why; the home is still usable by a check that needs no CA, and the real CA is never used instead.
# Every create and the one delete here is checked at the call: the root's by Assert-ConformanceHomeRoot,
# and every folder under it by Assert-ConformancePath, once the root exists. The root and its owner lock are
# New-ConformanceHomeRoot's, which runs the run's sweep first (D147 E3).
function New-ConformanceHome {
  # A host where the harness cannot run ends the run here with its one line, before anything is made (#0455).
  Assert-ConformanceCanRun
  # A temp folder that holds a dollar sign or a percent sign is refused before anything is made (D141 A13).
  Assert-ConformanceNoVariableCharacter -Path ([string]$env:TEMP) -What 'a temp folder'
  $root = Join-Path $env:TEMP ('agentspace-conformance-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
  $userProfile = Join-Path $root 'home'
  $h = [pscustomobject]@{
    Root = $root
    UserProfile = $userProfile
    StateDir = Join-Path $userProfile '.agentspace\state'
    SshDir = Join-Path $userProfile '.ssh'
    CaReady = $false
    CaReason = ''
  }
  # The root and its owner lock, after the run's sweep (D147 E3). It is made before the try below, whose cleanup
  # never takes a folder this run did not make. When the root was made and its lock could not be,
  # New-ConformanceHomeRoot has printed its FAIL line and thrown: the run stops, and the folder this run made goes
  # by this run's own removal (Remove-ConformanceHome, its checks and its retries), D144 C10's end-of-run cleanup
  # and never a sweep, before the throw goes on. A root this run did not make is never removed here.
  try {
    [void](New-ConformanceHomeRoot -Root $root)
  } catch {
    if (Test-ConformanceHomeMade -Root $root) { try { Remove-ConformanceHome -ConformanceHome $h } catch { } }
    throw
  }
  try {
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $userProfile '.agentspace')) | Out-Null
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $h.SshDir) | Out-Null
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $userProfile 'AppData\Local')) | Out-Null
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $userProfile 'AppData\Roaming')) | Out-Null
    # The provisioning-run tripwire, made here while nothing else runs (see the header).
    [void](Initialize-ConformanceTripwire -ConformanceHome $h)
    [void](Initialize-ConformanceSshTripwire -ConformanceHome $h)
    [void](Get-ConformanceDefaultAws -ConformanceHome $h)
    $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments @('ca', '-Quiet') -TimeoutSeconds 120
  } catch {
    # The caller never gets the object, so it could not remove the folder: this MUST. The check that
    # guards the create guards this delete too, so a root it refused is never deleted. The owner lock is
    # released first, since the run holds it open.
    try {
      [void](Unlock-ConformanceHome -Root $root)
      if (Test-Path -LiteralPath (Assert-ConformanceHomeRoot -Root $root)) { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root $root) -Recurse -Force -ErrorAction SilentlyContinue }
    } catch { }
    throw
  }
  $caPrivate = Join-Path $userProfile '.agentspace\ca\agentspace_ca'
  $caPublic = Join-Path $userProfile '.agentspace\ca\agentspace_ca.pub'
  if ($r.ExitCode -ne 0) {
    # The operator's own words can name the user and the computer, so only the exit code is kept.
    $h.CaReason = "The operator's ca exited with code $($r.ExitCode)$(if ($r.TimedOut) { ' (timed out)' })"
  } elseif (-not ((Test-Path -LiteralPath $caPrivate -PathType Leaf) -and (Test-Path -LiteralPath $caPublic -PathType Leaf))) {
    $h.CaReason = "The operator's ca exited 0 but made no CA under the home"
  } else {
    $h.CaReady = $true
  }
  return $h
}

# Deletes the home's root, and only it. Refuses a path that is not a folder this harness makes
# directly under $env:TEMP, or that is a junction or a symbolic link (Assert-ConformanceHomeRoot),
# and checks it again at each delete. The home's owner lock, when this run holds it, is held while the
# home is emptied and released before the root goes.
function Remove-ConformanceHome {
  param([Parameter(Mandatory)]$ConformanceHome)
  $root = Assert-ConformanceHomeRoot -Root ([string]$ConformanceHome.Root)
  # A start of the provisioning-run tripwire means a check reached a run it had named no stand-in for.
  # It is counted and reported by number alone: the tripwire records no argument or variable.
  $starts = Get-ConformanceTripwireStarts -ConformanceHome $ConformanceHome
  if ($starts -gt 0) {
    Write-ConformanceResult -Name 'Remove-ConformanceHome: No provisioning run was started without a stand-in' -Status FAIL `
      -Reason "A program started the provisioning-run tripwire $starts time(s): a check reached a run without naming its own AGENTSPACE_PROVISION_CMD stand-in"
  }
  # The same for the ssh tripwire (D172 K7): a start means a touch or a renew reached an ssh the check had named no
  # stand-in for, so it could have reached Terry's real ssh configuration. Counted and reported by number alone.
  $sshStarts = Get-ConformanceSshTripwireStarts -ConformanceHome $ConformanceHome
  if ($sshStarts -gt 0) {
    Write-ConformanceResult -Name 'Remove-ConformanceHome: No ssh was started without a stand-in' -Status FAIL `
      -Reason "A program started the ssh tripwire $sshStarts time(s): a check reached an ssh connection without naming its own AGENTSPACE_SSH_CMD stand-in"
  }
  # And an AWS stand-in asked for anything but the sign-in check's call and the naming call (D188, D210). Counted and
  # reported by number alone.
  $awsMistakes = Get-ConformanceAwsMistakes -ConformanceHome $ConformanceHome
  if ($awsMistakes -gt 0) {
    Write-ConformanceResult -Name 'Remove-ConformanceHome: The AWS stand-in was asked only for the sign-in check and a host''s name' -Status FAIL `
      -Reason "An AWS stand-in was started $awsMistakes time(s) with a call that is neither 'sts get-caller-identity --region <region> --output json' nor the ec2 create-tags call that names a host"
  }
  # A home this run locked is emptied while the lock is held, so no sweep takes it meanwhile, and the lock is
  # then released for the removal below (D147 E3). A home with no lock of this run's, one whose lock could not be
  # made among them, is removed as before.
  if (Test-ConformanceHomeLocked -Root $root) {
    Clear-ConformanceHomeContent -Root $root
    [void](Unlock-ConformanceHome -Root $root)
  }
  for ($try = 0; $try -lt 5 -and (Test-Path -LiteralPath $root); $try++) {
    try { Remove-Item -LiteralPath (Assert-ConformanceHomeRoot -Root ([string]$ConformanceHome.Root)) -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 300 }
  }
  if (Test-Path -LiteralPath $root) { Write-Host "FAIL Remove-ConformanceHome: The throwaway home could not be removed: $(ConvertTo-ConformanceMasked $root)"; $global:ConformanceCounts['FAIL']++ }
}

# Resolves a path and returns it in full, or throws unless it is the home's root or under it, or when
# the root or the path holds a dollar sign or a percent sign (Assert-ConformanceNoVariableCharacter). It also
# throws when the root itself, or any folder or file that exists between the root and the path, is a
# reparse point (a junction or a symbolic link), because a write or a delete through one could reach
# outside the home. The program under test is untrusted (docs/conformance.md), so every delete and
# every write a check makes MUST go through this first, and a path built from the program's output (a
# lease ID, a host alias) MUST be checked here after its document has passed its schema.
function Assert-ConformancePath {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][AllowEmptyString()][string]$Path)
  if ([string]::IsNullOrWhiteSpace($Path)) { throw 'Refusing an empty path: it is not under the throwaway home.' }
  Assert-ConformanceNoVariableCharacter -Path ([string]$ConformanceHome.Root) -What 'a throwaway home'
  Assert-ConformanceNoVariableCharacter -Path $Path -What 'a path'
  $root = [IO.Path]::GetFullPath([string]$ConformanceHome.Root).TrimEnd('\')
  $full = [IO.Path]::GetFullPath($Path).TrimEnd('\')
  if (-not ($full -eq $root -or $full.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase))) {
    throw "Refusing a path that is not under the throwaway home: $(ConvertTo-ConformanceMasked $full)"
  }
  $reparse = [IO.FileAttributes]::ReparsePoint
  $step = $root
  $rest = if ($full.Length -gt $root.Length) { $full.Substring($root.Length + 1) } else { '' }
  $parts = @('') + @($rest -split '\\' | Where-Object { $_ -ne '' })
  foreach ($part in $parts) {
    if ($part -ne '') { $step = $step + '\' + $part }
    $item = Get-Item -LiteralPath $step -Force -ErrorAction SilentlyContinue
    if ($null -eq $item) { break }
    if (($item.Attributes -band $reparse) -ne 0) { throw "Refusing a path through a junction or symbolic link: $(ConvertTo-ConformanceMasked $step)" }
  }
  return $full
}

# Seeds the home's host registry (docs/state.md, "The host registry") so that a lease CLI case that
# places a lease for a project gets `ready` as before D54. A home with no projects.json answers
# `unsatisfiable` with `no_capacity` for a supported create of every project, swimcoach included
# (a missing hosts.json reads as a registry with no records, D128), so a case that expects `ready`
# for project P needs a host record for P in state `ready`. Place reads a ready record's `project`,
# `stack`, `state` and, from v0.09, `instance_type`, and makes no AWS call.
# From v1.15 (#0585; D210 Y4) a create that answers `ready` then names the host by its record's
# `instance_id`, and warns on stderr when the record has none, so each record added carries the made-up
# $script:ConformanceInstanceId; -NoInstanceId leaves it out, for a case about such a record.
# It never touches projects.json: a seeded record is not a project list entry.
#
# - Each name is normalized as the contract normalizes a project (trimmed, lower case) and MUST match
#   the contract's pattern, or this throws, since it is the check's mistake and not the program's.
# - Swimcoach is a project like any other (D128): its record is `agentspace-host-swimcoach`. A project
#   that already has a record keeps it as it is, whatever its state, so a case that seeded a
#   `creating` record of its own is never undone.
# - When nothing is added the file is not written. When it is, the whole document is written as
#   state.md says (compact JSON, UTF-8 with no byte order mark, one LF), and checked against
#   schemas/state/hosts.state.schema.json before it is written. An existing file that is not valid is
#   never repaired: this throws.
# - The write is checked at the call (Assert-ConformancePath). The path is %USERPROFILE%\.agentspace\
#   hosts.json of the HOME, which AGENTSPACE_STATE_DIR does not move.
# - Each record it adds carries `"instance_type": "m9g.xlarge"` (state.md, "The instance type"), as a v0.09
#   deploy writes it, between instance_id and last_attempt_at; -NoInstanceType leaves it out, for a case
#   about a record with no type; a record read back is kept as it is.
# - From v1.05 (D153 F1; D156 T4) a `ready` record alone no longer answers a project's first lease `ready`:
#   with no other live `ready` lease of the project on the platform, place answers `pending` and starts a
#   run. So every project named here, whether its record was added or kept, also gets the holder lease of
#   Add-ConformanceHolderLease (below), in the lease state file of -StateDir (the home's StateDir when it is
#   not given), unless -NoHolder: the old cases keep "the host is running, so a lease is ready at once".
#   A case about F1 itself passes -NoHolder.
# Returns the names it added, as an array (empty when none).
function Add-ConformanceReadyHost {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string[]]$Project, [switch]$NoInstanceType, [switch]$NoInstanceId, [switch]$NoHolder, [string]$StateDir)
  $dir = Join-Path $ConformanceHome.UserProfile '.agentspace'
  $path = Join-Path $dir 'hosts.json'
  $records = [System.Collections.Generic.List[object]]::new()
  if (Test-Path -LiteralPath $path -PathType Leaf) {
    $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))
    $doc = ConvertFrom-ConformanceJson $text
    if ($null -eq $doc -or -not (Test-ConformanceSchema -Json $text -Schema 'state/hosts.state.schema.json')) { throw 'Refusing to seed a hosts.json that is not valid.' }
    # Each record is kept as it was read, its members written in the order of state.md's table.
    foreach ($r in $doc['hosts']) {
      $rec = [ordered]@{}
      foreach ($m in 'project', 'stack', 'state', 'instance_id', 'instance_type', 'last_attempt_at') { if ($r.ContainsKey($m)) { $rec[$m] = $r[$m] } }
      $records.Add($rec)
    }
  }
  $added = [System.Collections.Generic.List[string]]::new()
  foreach ($name in $Project) {
    $p = $name.Trim().ToLowerInvariant()
    if ($p -cnotmatch '\A[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?\z') { throw "Refusing to seed a host for a project that is not a normalized project name: '$p'." }
    if (@($records | Where-Object { $_['project'] -ceq $p }).Count -gt 0) { continue }
    $rec = [ordered]@{ project = $p; stack = "agentspace-host-$p"; state = 'ready' }
    if (-not $NoInstanceId) { $rec['instance_id'] = $script:ConformanceInstanceId }
    if (-not $NoInstanceType) { $rec['instance_type'] = 'm9g.xlarge' }
    $records.Add($rec)
    $added.Add($p)
  }
  if ($added.Count -gt 0) {
    $json = ConvertTo-Json -InputObject ([ordered]@{ version = 0; hosts = @($records) }) -Compress -Depth 10
    if (-not (Test-ConformanceSchema -Json $json -Schema 'state/hosts.state.schema.json')) { throw 'The seeded hosts.json does not validate against its schema.' }
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $dir) | Out-Null
    [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.UTF8Encoding]::new($false).GetBytes($json + "`n"))
  }
  # The holder (D153 F1, D156 T4), for each project named whose record is `ready`, added or kept; a record of another
  # state is never `ready`'s place, so it gets none.
  if (-not $NoHolder) {
    foreach ($name in $Project) {
      $p = $name.Trim().ToLowerInvariant()
      if (@($records | Where-Object { $_['project'] -ceq $p -and $_['state'] -ceq 'ready' }).Count -gt 0) {
        [void](Add-ConformanceHolderLease -ConformanceHome $ConformanceHome -Project $p -StateDir $StateDir)
      }
    }
  }
  return , @($added)
}

# The holder lease (D153 F1; D156 T4; the architect's ruling for E1.05-T01-S01's lane, option (a)). From v1.05 a
# project's first lease on a `ready` host answers `pending` and starts a run, because `ready` now means the host
# takes SSH, and only another live `ready` lease of the project on the platform says it is running. So a case that
# was written for "a `ready` host answers `ready` at once" needs such a lease beside its host record: this is it.
# - It is one record, written into the lease state file of -StateDir (the home's StateDir when not given; pass the
#   AGENTSPACE_STATE_DIR the case's CLI reads, or the home's .agentspace folder for a CLI with it unset or empty):
#   state `ready`, its own random lowercase UUIDv4 ID, the project and -Platform (linux/arm64 by default) given,
#   that platform's default profile and user, size m, an `expires_at` 6 hours ahead, and `driver`
#   `conformance-holder`, a name no driver has.
# - That driver name is the point: driver.md, "On a `ready` host", counts a live `ready` lease of any driver as
#   holding the host, so F1 is met; the stable alias chooses only the EC2 driver's leases
#   (crates/agentspace-driver-ec2/src/stable.rs, is_ec2_lease), so no create, renew or release ever copies its
#   alias, and it has no files at all (no key, certificate or alias); and no case asks any command to renew or
#   release it.
# - It is added only when the file holds no live `ready` record of the project on the platform, of any driver, so a
#   second seed of the same project adds nothing. The whole file is checked against its schema before it is
#   written, and the write is checked at the call (Assert-ConformancePath).
# - A case that counts records, lists leases or sweeps every record finds the holder by Get-ConformanceHolderIds.
# Returns the holder's ID, or $null when none was added.
$script:ConformanceHolderDriver = 'conformance-holder'
function Add-ConformanceHolderLease {
  param([Parameter(Mandatory)]$ConformanceHome, [Parameter(Mandatory)][string]$Project, [string]$Platform = 'linux/arm64', [string]$StateDir)
  if (-not $StateDir) { $StateDir = $ConformanceHome.StateDir }
  $p = $Project.Trim().ToLowerInvariant()
  if ($p -cnotmatch '\A[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?\z') { throw "Refusing a holder lease for a project that is not a normalized project name: '$p'." }
  $path = Join-Path $StateDir 'leases.json'
  $now = [DateTime]::UtcNow
  $leases = [System.Collections.Generic.List[object]]::new()
  if (Test-Path -LiteralPath $path -PathType Leaf) {
    $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))
    $doc = ConvertFrom-ConformanceJson $text
    if ($null -eq $doc -or -not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema 'state/leases.state.schema.json')) { throw 'Refusing to add a holder lease to a lease state file that is not valid.' }
    foreach ($r in @($doc['leases'])) { if ($null -ne $r) { $leases.Add($r) } }
  }
  foreach ($r in $leases) {
    $platformOf = $(if ($r.ContainsKey('platform')) { [string]$r['platform'] } else { 'linux/arm64' })
    if ($r['project'] -ceq $p -and $platformOf -ceq $Platform -and $r['state'] -ceq 'ready') {
      $live = $true
      if ($r.ContainsKey('expires_at')) {
        $at = [DateTime]::MinValue
        if ([DateTime]::TryParseExact([string]$r['expires_at'], "yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal, [ref]$at)) { $live = $at -gt $now }
      }
      if ($live) { return $null }
    }
  }
  $id = [guid]::NewGuid().ToString('D').ToLowerInvariant()
  $fmt = "yyyy-MM-dd'T'HH:mm:ss'Z'"
  $holder = [ordered]@{
    id = $id; project = $p; state = 'ready'; platform = $Platform
    profile = $(if ($Platform -ceq 'windows/amd64') { 'agent-windows' } else { 'agent-linux' })
    size = 'm'; ttl_seconds = 21600
    created_at = $now.ToString($fmt, [Globalization.CultureInfo]::InvariantCulture)
    expires_at = $now.AddSeconds(21600).ToString($fmt, [Globalization.CultureInfo]::InvariantCulture)
    ssh = [ordered]@{ host_alias = "agentspace-$p-$($id.Substring(0, 8))"; user = $(if ($Platform -ceq 'windows/amd64') { 'agent' } else { 'ubuntu' }) }
    driver = $script:ConformanceHolderDriver
  }
  $leases.Add($holder)
  $json = ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = @($leases) }) -Compress -Depth 50
  if (-not (Test-ConformanceSchema -Json $json -Schema 'state/leases.state.schema.json')) { throw 'The lease state file with the holder lease does not validate against its schema.' }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $StateDir) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.UTF8Encoding]::new($false).GetBytes($json + "`n"))
  return $id
}

# The IDs of the holder leases (Add-ConformanceHolderLease) in the lease state file of -StateDir (the home's StateDir
# when not given), in the file's order; empty when there is no file or no holder. A case that counts records or lists
# leases leaves these out, and no more.
function Get-ConformanceHolderIds {
  param([Parameter(Mandatory)]$ConformanceHome, [string]$StateDir)
  if (-not $StateDir) { $StateDir = $ConformanceHome.StateDir }
  $path = Join-Path $StateDir 'leases.json'
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return , @() }
  $doc = ConvertFrom-ConformanceJson ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false)))
  if ($doc -isnot [hashtable]) { return , @() }
  return , @(@($doc['leases']) | Where-Object { $null -ne $_ -and $_['driver'] -ceq $script:ConformanceHolderDriver } | ForEach-Object { [string]$_['id'] })
}

# Removes the holder leases (Add-ConformanceHolderLease) from the lease state file of -StateDir (the home's StateDir
# when not given), and nothing else, for a case that needs them only while it makes its own `ready` leases and then
# counts, lists or rewrites every record. The file is checked against its schema before it is written, and the write
# is checked at the call. Returns the number removed; a missing file, or one with no holder, is not written.
function Remove-ConformanceHolderLeases {
  param([Parameter(Mandatory)]$ConformanceHome, [string]$StateDir)
  if (-not $StateDir) { $StateDir = $ConformanceHome.StateDir }
  $path = Join-Path $StateDir 'leases.json'
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return 0 }
  $doc = ConvertFrom-ConformanceJson ([IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false)))
  if ($doc -isnot [hashtable]) { throw 'Refusing to remove holder leases from a lease state file that is not a JSON document.' }
  $all = @(@($doc['leases']) | Where-Object { $null -ne $_ })
  $keep = @($all | Where-Object { $_['driver'] -cne $script:ConformanceHolderDriver })
  if ($keep.Count -eq $all.Count) { return 0 }
  $json = ConvertTo-Json -InputObject ([ordered]@{ version = 0; leases = $keep }) -Compress -Depth 50
  if (-not (Test-ConformanceSchema -Json $json -Schema 'state/leases.state.schema.json')) { throw 'The lease state file without its holder leases does not validate against its schema.' }
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path), [Text.UTF8Encoding]::new($false).GetBytes($json + "`n"))
  return ($all.Count - $keep.Count)
}

# Removes the home's host registry, so that it reads as a registry with no records again (docs/state.md,
# "The host registry": a missing hosts.json, D128). For a check that needs a ready host only while it makes
# its ready leases, and then needs the registry as an unseeded home has it: a `get` of a `pending` lease
# whose project has a ready host starts a provisioning run (D48), which such a check is not about. It
# deletes hosts.json and nothing else, checked at the call, and never hosts.lock.
function Clear-ConformanceHosts {
  param([Parameter(Mandatory)]$ConformanceHome)
  $path = Join-Path $ConformanceHome.UserProfile '.agentspace\hosts.json'
  if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $ConformanceHome -Path $path) -Force }
}

# Runs the lease CLI inside a throwaway home, adding the host as Get-ConformanceLeaseArguments says.
# Returns ExitCode, Stdout, Stderr, Json and ErrorJson (see Invoke-ConformanceProgram).
function Invoke-AgentspaceCli {
  param(
    [Parameter(Mandatory)]$ConformanceHome,
    [string[]]$Arguments = @(),
    [string]$InputJson,
    [hashtable]$Environment = @{},
    [switch]$OmitHost
  )
  $splat = @{ Variable = 'AGENTSPACE_CMD'; ConformanceHome = $ConformanceHome; Arguments = $Arguments; Environment = $Environment; OmitHost = $OmitHost }
  if ($PSBoundParameters.ContainsKey('InputJson')) { $splat['InputJson'] = $InputJson }
  Invoke-ConformanceProgram @splat
}

# True when the JSON document validates against the schema, a file name under schemas/ (a folder
# is allowed: state/leases.state.schema.json). False when it does not, or is not JSON at all.
function Test-ConformanceSchema {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Json, [Parameter(Mandatory)][string]$Schema)
  $file = Join-Path $script:ConformanceSchemas $Schema
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "The schema $Schema is not under schemas/." }
  if ([string]::IsNullOrWhiteSpace($Json)) { return $false }
  try { return [bool](Test-Json -Json $Json -SchemaFile $file -ErrorAction Stop) } catch { return $false }
}

# Prints one result line: PASS <name>, FAIL <name>: <reason> or SKIPPED <name>: <reason>, and counts it.
# A run with any SKIPPED is incomplete, never passed (Exit-ConformanceRun).
function Write-ConformanceResult {
  param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][ValidateSet('PASS', 'FAIL', 'SKIPPED')][string]$Status,
    [string]$Reason = ''
  )
  $oneLine = { param($t) ($t -replace "`r", '\r' -replace "`n", '\n') }
  $global:ConformanceCounts[$Status]++
  if ($Status -ne 'PASS' -and -not $Reason) { $Reason = 'No reason given' }
  if ($Status -eq 'PASS') { Write-Host "PASS $(& $oneLine $Name)" }
  else { Write-Host "${Status} $(& $oneLine $Name): $(& $oneLine $Reason)" }
}

# Prints the summary line and exits: 0 when every result was PASS, 1 when any was FAIL, 2 when none
# failed but any was SKIPPED. A run that counted no result at all exits 1, with a FAIL line saying
# that no check ran, so that a script that never reached its checks cannot pass.
function Exit-ConformanceRun {
  $c = $global:ConformanceCounts
  if ($c['PASS'] + $c['FAIL'] + $c['SKIPPED'] -eq 0) { Write-ConformanceResult -Name 'The run counted a result' -Status FAIL -Reason 'No check ran' }
  Write-Host "$($c['PASS']) passed, $($c['FAIL']) failed, $($c['SKIPPED']) skipped"
  if ($c['FAIL'] -gt 0) { exit 1 }
  if ($c['SKIPPED'] -gt 0) { exit 2 }
  exit 0
}

# Whether the harness can run here (E1.07-T01-S02, #0455; D165 R4 and R4a; docs/conformance.md, "The harness").
# Returns $null when it can. Otherwise it returns Status, Name and Reason, the one result line to print:
# - A host that is not Windows is SKIPPED, whatever else is true: the harness and the programs it runs are
#   Windows-only (a home's tripwire is a .cmd, its paths are joined and split on '\', and the operator lane reads
#   its processes through CIM), so a run elsewhere is incomplete and never passed. The reason names the host's
#   platform and architecture as .NET reports them, and no path.
# - Any other reason it cannot run is a FAIL: today, TEMP unset, empty or only whitespace, since every home is
#   made under it. A TEMP that names a folder that is not there is not checked here: test-home-path-refusal.ps1
#   plants such a TEMP, one that holds a dollar sign, and New-ConformanceHome's own refusal of it MUST be the one
#   it meets.
# The platform and TEMP are parameters, so a case can ask both answers on any host (test-exit-codes.ps1). Both
# are mandatory, so no call reads a TEMP it did not pass; -Temp takes $null or an empty string, as an unset TEMP.
function Get-ConformanceCannotRun {
  param([Parameter(Mandatory)][bool]$IsWindowsHost, [Parameter(Mandatory)][AllowNull()][AllowEmptyString()][string]$Temp)
  $name = 'conformance.md#the-harness: The harness can run on this host'
  if (-not $IsWindowsHost) {
    $os = if ($IsLinux) { 'Linux' } elseif ($IsMacOS) { 'macOS' } elseif ($IsWindows) { 'Windows' } else { 'an unknown system' }
    $arch = [string][Runtime.InteropServices.RuntimeInformation]::OSArchitecture
    return [pscustomobject]@{
      Status = 'SKIPPED'; Name = $name
      Reason = "The harness runs only on Windows, and this host is $os on $arch, so this run is incomplete"
    }
  }
  if ([string]::IsNullOrWhiteSpace($Temp)) {
    return [pscustomobject]@{
      Status = 'FAIL'; Name = $name
      Reason = 'TEMP is unset, empty or only whitespace, so the harness could not make a throwaway home under it'
    }
  }
  return $null
}

# Returns when the harness can run here (Get-ConformanceCannotRun). Otherwise prints the one result line through
# Write-ConformanceResult and ends the run through Exit-ConformanceRun: exit 2 for a host that is not Windows, and
# exit 1 for any other reason. It is not called when this file is dot-sourced, since the keeper suite and the
# schemas lane load this file too and keep their own answers: New-ConformanceHome calls it first, so does the
# operator lane's Invoke-HostFile, and so does each lease CLI or operator file whose own code would reach
# something Windows-only, or TEMP, before either of those. -IsWindowsHost and -Temp default to this host's
# $IsWindows and TEMP.
function Assert-ConformanceCanRun {
  param([bool]$IsWindowsHost = $IsWindows, [AllowNull()][AllowEmptyString()][string]$Temp = $env:TEMP)
  $cannot = Get-ConformanceCannotRun -IsWindowsHost $IsWindowsHost -Temp $Temp
  if ($null -eq $cannot) { return }
  Write-ConformanceResult -Name $cannot.Name -Status $cannot.Status -Reason $cannot.Reason
  Exit-ConformanceRun
}
