#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.0-T00-S02, card #0284; D118, #0281): a project's stable alias, kept by the lease
# CLI's `create`, `renew` and `release`. It enforces docs/state.md, "A project's stable alias" (its name, the owner mark
# of the architect's rulings P1 and S-MARK, the choice of the lease it copies, its exact bytes, its writers, and
# a failed write), docs/lease-api.md, "Output" and "The credential", and the order of "Creation, in order", "Renewal"
# and "Release, and what it leaves". D259 puts the connection name first, then D194's number when known,
# then the stable file name. An unreadable project list keeps the number the file carries.
# The provisioning run's `place_pending` is in
# conformance/operator/test-stable-alias-place.ps1.
#
# Each case names, in its name, the plant of the dev lead's table it is meant to fail on, as (plant plNN-name), or
# says (no plant) when it guards a rule the table has no plant for:
#   pl01-create     create of a ready lease writes no stable alias
#   pl03-renew      renew does not rewrite the stable alias
#   pl04-repoint    release of the pointed-at lease, with another ready, leaves it pointing at the released one
#   pl05-remove     release of the last ready lease leaves the stable file in place
#   pl06-platform   the name ignores the platform, so two platforms of one project share one file
#   pl07-arm64-name the linux/arm64 name carries a platform suffix
#   pl08-by-created the choice takes the newest created_at before the latest expires_at
#   pl09-tie        the third tie-break takes the least lease ID
#   pl10-expired    a stored-ready lease past its expires_at is chosen
#   pl11-fails-command  a failed write makes the lease command fail
#   pl12-no-warning a failed write prints no stderr warning
#   pl13-mark       the owner mark is written in another form than S-MARK's
#   pl14-copy       the copy changes another line than the first two
#   pl15-file-first a file where <ssh folder> or agentspace.d has to be does not fail the write at step 2 first (P12): it is
#                   met only later, under another reason (the copy's, say), or not reported at all
#   nn1-no-new-name       the Host line is the stable name alone, always
#   nn2-number-from-zero  every number is one too low, so the first platform is 000
#   nn3-unlisted-is-001   a platform that has no place in the project list gets 001
#   nn4-unreadable-drops  a list that cannot be read writes the connection and file names, though the file carries a number
#   nn5-old-name-dropped  the Host line is the new name alone
#   nn6-loose-number      a list that cannot be read takes a number from a Host line of another form than the writer's
# nn3 also fails other cases that compare a stable alias's bytes in a home with no project list. Its tag is on the cases
# written for a platform with no number, on the Host line of the first real lease, and on the cases that no other plant
# fails.
# A case MUST carry a plant's tag only when it fails on that plant, and a run of each plant MUST show every case tagged with it failing and none
# passing (#0285). A case no plant of this table breaks says (no plant: and the rule, and why no plant breaks it).
#
# Where the stable alias's write can be reached with such a file (P12, "whether or not a lease was chosen"):
# - `renew` reaches it. Its own steps use the lease folder alone, and it then writes the stable alias for the lease's platform,
#   the renewed lease being ready and so always the one chosen (state.md, "Renewal", step 9). A file at agentspace.d is made
#   after a real create; a file at <ssh folder> is AGENTSPACE_SSH_DIR pointed at a file, which `renew` reads for the stable
#   alias alone (state.md, S-RENEW-SSH). Both are the "lease chosen" shape.
# - `create` does not: it fails first, at its step 5 or 6, with no record and so no write (state.md, "Creation, in order").
# - `release` does not either, so the "no lease chosen" shape is not reachable from a lease command: state.md, "Release, and what
#   it leaves", step 1, says "So does a file where `<ssh folder>` or its `agentspace.d` has to be: it is never read as a missing
#   alias file, and `release` fails with `internal` and deletes nothing". The cases below assert that instead (no plant: they
#   pass on a build with no stable alias at all, and guard the release's own failure).
#
# How it works:
# - Real leases (the flow of 'stab', 'duo', 'swimcoach' and 'blk' below) are made by the program's own `create`, `renew`
#   and `release`, with the default transport, so that the ProxyCommand line of a lease's alias file names that lease's
#   own alias (state.md, "The alias file"): a copy that renamed it would show. No AGENTSPACE_PROXY_COMMAND is set.
#   conformance runs the built CLI, whose only driver is `ec2`, so every ready lease counts (S-DRIVER).
# - The choices that need an exact order of expiry, creation and ID (the tie-breaks, an expired lease, the platforms
#   of one project) are made with seeded lease records and hand-written lease alias files, and triggered by
#   `release` of a `released` record of the same project and platform, which writes the stable alias for that pair and
#   changes nothing else (state.md, "Release, and what it leaves", step 2; S-RELEASE). A failed copy is made the same way.
# - Two homes hold no project list, so their stable aliases carry no number. The new name's cases have a
#   third home, whose project list they write. Its ssh cases run the real ssh client against a stable alias alone
#   (-F), with a ProxyCommand that is a batch file of the case's own, which records its argument and exits.
# - The expected bytes are made from the chosen lease's alias file as it is on disk, with its first two lines replaced
#   (lease-stable-common.ps1), never from a program's output.
# - The checker functions are proven first on planted values ("The checker" cases), so that no pass below is believed
#   from a checker that cannot fail.
# - Every write and delete a check makes calls Assert-ConformancePath at the call. The throwaway home holds all of it.
#   Nothing connects to another machine, no AWS call is made and no host is started.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-stable-alias-lease-commands.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 2 minutes (not measured with the new name's cases).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-stable-common.ps1')
# The checker's cases below run before any home is made, so the harness's check of whether it can run here comes
# first, and a host where it cannot gets the one line alone (#0455; D165 R4a): off Windows, SKIPPED and exit 2.
Assert-ConformanceCanRun

$sec = 'state.md#a-projects-stable-alias'
$utf8 = [Text.UTF8Encoding]::new($false)
$arm = 'linux/arm64'
$win = 'windows/amd64'

# --- Helpers of this check -------------------------------------------------------------------------------------------

# A lease CLI command with the default transport: AGENTSPACE_PROXY_COMMAND is removed, so a lease's alias names its own
# alias in its ProxyCommand line.
function Invoke-SaLease {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [hashtable]$EnvVars = @{})
  $e = @{ AGENTSPACE_PROXY_COMMAND = $null }
  foreach ($k in @($EnvVars.Keys)) { $e[$k] = $EnvVars[$k] }
  Invoke-CcLease -Lab $Lab -Arguments $Arguments -EnvVars $e
}

# A ready create: Run, Doc (the document, only when it passed the schema and is ready), Ok (it did, with exit 0 and
# nothing on stderr), Id and Alias (empty when not Ok).
function New-SaReady {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project, [string]$Platform = 'linux/arm64', [string]$Ttl = '60m')
  $run = Invoke-SaLease -Lab $Lab -Arguments @('create', '--project', $Project, '--platform', $Platform, '--ttl', $Ttl, '--size', $(if ($Platform -ceq $win) { 'xl' } else { 'm' }))
  $doc = ConvertFrom-CcJson $run.Stdout
  $ok = [bool]((Test-CcSuccess $run) -and $doc -and $doc['state'] -ceq 'ready')
  [pscustomobject]@{ Run = $run; Doc = $(if ($ok) { $doc } else { $null }); Ok = $ok; Id = $(if ($ok) { [string]$doc['id'] } else { '' }); Alias = $(if ($ok) { [string]$doc['ssh']['host_alias'] } else { '' }) }
}

# True when a warning holds a drive-letter path, the home's root as it is, or the user name as a word of its own
# (name-common.ps1).
function Test-SaPathOrName {
  param([string]$Text, [string]$Root)
  return ($Text -match '[A-Za-z]:[\\/]' -or $Text.Contains($Root) -or (Test-ConformanceNameIn -Text $Text -Name $env:USERNAME))
}

# A run that need not be silent: the problems with its stdout alone (exit 0, one compact lease document that validates, in
# the state asked for). A command whose stable alias failed still gives exactly this (D118).
function Get-SaStdoutProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$State)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.ExitCode -ne 0) { $p.Add("Exit $($Run.ExitCode), not 0") }
  if (-not (Test-ConformanceOneLine $Run.Stdout)) { $p.Add('Stdout is not one line ending in one line feed') }
  elseif (-not (Test-ConformanceJsonCompact $Run.Stdout.TrimEnd("`n"))) { $p.Add('Stdout is not compact JSON') }
  if ($Run.Json -isnot [hashtable]) { $p.Add('Stdout is not a JSON document') }
  elseif (-not (Test-ConformanceSchema -Json $Run.Stdout.TrimEnd("`n") -Schema 'lease.output.schema.json')) { $p.Add('Stdout does not validate against lease.output.schema.json') }
  elseif ($Run.Json['state'] -cne $State) { $p.Add("The lease is not $State") }
  return , $p
}

# Writes a hosts.json: swimcoach's ordinary record (typed, ready; D128) and the records given, validated against its
# schema, through the home.
function Set-SaHosts {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Records)
  $swimcoach = '{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":"' + $script:ConformanceInstanceId + '","instance_type":"m9g.xlarge"}'
  $text = '{"version":0,"hosts":[' + ((@($swimcoach) + $Records) -join ',') + ']}' + "`n"
  if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema 'state/hosts.state.schema.json')) { throw 'The check wrote a hosts.json that does not validate against its schema.' }
  Write-PvText -Lab $Lab -Path (Get-PvHostsPath $Lab) -Text $text
}

# Removes a file, a folder or a link at a path, checked at the call. A link (a junction) is removed itself, never its target.
function Remove-SaAt {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Path)
  # The path itself can be a link, which Assert-ConformancePath refuses to pass through, so its folder is checked and the
  # name is joined to it.
  $full = Join-Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Split-Path -Parent $Path)) (Split-Path -Leaf $Path)
  $item = Get-Item -LiteralPath $full -Force -ErrorAction SilentlyContinue
  if ($null -eq $item) { return }
  if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or $item.PSIsContainer) { [IO.Directory]::Delete($full) }
  else { [IO.File]::Delete($full) }
}

# Removes a folder with everything in it, checked at the call, only ever inside the check's own throwaway root. A link
# (a junction) inside it is not followed: Remove-Item -Recurse on a link removes the link.
function Remove-SaTree {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Path)
  $full = Join-Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Split-Path -Parent $Path)) (Split-Path -Leaf $Path)
  if (Test-Path -LiteralPath $full) { Remove-Item -LiteralPath $full -Recurse -Force }
}

# Every path under a folder, relative to it, sorted: what a failed write MUST leave as it was.
function Get-SaTreeNames([string]$Dir) {
  if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return @() }
  $base = [IO.Path]::GetFullPath($Dir).TrimEnd('\') + '\'
  @(Get-ChildItem -LiteralPath $Dir -Recurse -Force | ForEach-Object { $_.FullName.Substring($base.Length) } | Sort-Object { $_ } -CaseSensitive)
}

function Write-SaFile {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][byte[]]$Bytes)
  $full = Assert-ConformancePath -ConformanceHome $Lab -Path $Path
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Split-Path -Parent $full)) | Out-Null
  [IO.File]::WriteAllBytes($full, $Bytes)
}

# The temporary files of an atomic write: none is left in the ssh folder or in agentspace.d.
function Get-SaTempFiles($Lab) {
  @(Get-CcFileNames $Lab.SshDir | Where-Object { $_ -like '*agentspace-tmp*' }) + @(Get-CcFileNames (Get-SaAliasDir $Lab) | Where-Object { $_ -like '*agentspace-tmp*' })
}

# The lines the ProxyCommand stand-in has written, one for each start: none when it never ran.
function Get-SaStartLines([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return @() }
  @([IO.File]::ReadAllLines($Path) | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}

# One connection by a name, with the real ssh client given only the config file, in a child with the home's
# environment. TimedOut, and New: the lines the stand-in wrote during the run. A name the file does not match, as under
# a plant, has no ProxyCommand: HostName and Port then send ssh to a closed port of this machine, never to a name server
# or the network. The stand-in's ProxyCommand uses neither.
function Invoke-SaSsh {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Config, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Starts)
  $before = @(Get-SaStartLines $Starts).Count
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $Lab -Override @{ SHELL = $null }
  $r = Start-ConformanceProcess -FilePath (Get-CcTool 'ssh') -Arguments @('-F', $Config, '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=20', '-o', 'HostName=127.0.0.1', '-o', 'Port=1', $Name, 'true') -ChildEnvironment $childEnv -TimeoutSeconds 60
  [pscustomobject]@{ TimedOut = $r.TimedOut; New = @(Get-SaStartLines $Starts | Select-Object -Skip $before) }
}

# The problem with one such connection, or $true: ssh ends by itself and starts the stand-in once, with the lease's own alias.
function Get-SaSshVerdict($Result, [string]$LeaseAlias) {
  if ($Result.TimedOut) { return 'ssh did not end within 60 seconds.' }
  if ($Result.New.Count -ne 1) { return "The ProxyCommand stand-in was started $($Result.New.Count) times, not once." }
  if ($Result.New[0] -cne $LeaseAlias) { return 'The ProxyCommand stand-in was not given the lease''s own alias.' }
  return $true
}

# The lines of `ssh -G` that decide how a connection is made.
function Get-SaSshGLines([string]$Config, [string]$Name) {
  @(Get-CcSshG $Config $Name | Where-Object { $_ -cmatch '\A(user|identityfile|hostkeyalias|proxycommand|remoteforward) ' })
}

# --- Seeded records and lease alias files ----------------------------------------------------------------------------

function New-SaId([int]$N) { '{0:x8}-0000-4000-8000-{1:x12}' -f $N, $N }
function New-SaTime([double]$Seconds) { ConvertTo-CcTime ([DateTime]::UtcNow.AddSeconds($Seconds)) }

# A stored lease record of the EC2 driver (or of no driver, with -NoDriver), ready or released.
function New-SaRecord {
  param(
    [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Project, [string]$Platform = 'linux/arm64',
    [ValidateSet('ready', 'released')][string]$State = 'ready', [string]$CreatedAt, [string]$ExpiresAt, [switch]$NoDriver
  )
  $isWin = $Platform -like 'windows/*'
  $r = [ordered]@{
    id = $Id; project = $Project; state = $State; platform = $Platform; profile = $(if ($isWin) { 'agent-windows' } else { 'agent-linux' })
    size = 'm'; ttl_seconds = 3600; created_at = $CreatedAt
  }
  if ($State -ceq 'ready') {
    $r['expires_at'] = $ExpiresAt
    $r['ssh'] = [ordered]@{ host_alias = "agentspace-$Project-$($Id.Substring(0, 8))"; user = $(if ($isWin) { 'agent' } else { 'ubuntu' }) }
  } else { $r['released_at'] = (New-SaTime -30) }
  if (-not $NoDriver) { $r['driver'] = 'ec2' }
  return $r
}

# Writes the lease state file with the records, and throws when it does not validate against its schema.
function Set-SaLeases {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Records)
  Write-CcState $Lab ([ordered]@{ version = 0; leases = @($Records) })
  if (-not (Test-CcStateFile $Lab)) { throw 'The check wrote a lease state file that does not validate against its schema.' }
}

# The text of a lease alias file a check seeds: the lease's owner mark, the Host line, and the rest, which holds a line
# that names the lease's alias so that a copy of it is told from a copy of another lease's.
function Get-SaLeaseAliasText {
  param([Parameter(Mandatory)]$Record, [string]$Rest)
  $alias = [string]$Record['ssh']['host_alias']
  if (-not $PSBoundParameters.ContainsKey('Rest')) { $Rest = "  User $($Record['ssh']['user'])`n  ProxyCommand seeded-proxy $alias`n" }
  return "# agentspace lease $($Record['id']); seeded by a conformance check`nHost $alias`n$Rest"
}

function Write-SaLeaseAlias {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Record, [string]$Text)
  if (-not $PSBoundParameters.ContainsKey('Text')) { $Text = Get-SaLeaseAliasText -Record $Record }
  Write-SaFile -Lab $Lab -Path (Get-CcAliasPath $Lab ([string]$Record['ssh']['host_alias'])) -Bytes $utf8.GetBytes($Text)
}

# A case starts from nothing: an empty ssh folder and the records given (with the lease alias file of each ready one
# unless -NoAliasFiles), plus a `released` record of the project and platform that triggers a write. Returns the trigger's ID.
function Initialize-SaSeed {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][AllowEmptyCollection()]$Records, [Parameter(Mandatory)][string]$Project, [string]$Platform = 'linux/arm64', [string[]]$NoAliasFor = @())
  Reset-CcSshDir $Lab
  $trigger = New-SaRecord -Id (New-SaId 0x7a7a7a) -Project $Project -Platform $Platform -State released -CreatedAt (New-SaTime -7200)
  Set-SaLeases -Lab $Lab -Records (@($Records) + @($trigger))
  foreach ($r in $Records) { if ($r['state'] -ceq 'ready' -and $NoAliasFor -cnotcontains $r['id']) { Write-SaLeaseAlias -Lab $Lab -Record $r } }
  return [string]$trigger['id']
}

# --- The checker, proven on planted values -----------------------------------------------------------------------------
# Before any pass is believed, each check function of lease-stable-common.ps1 is shown to fail on a planted value and to
# pass on the right one. These run on every build.

$srcPlanted = $utf8.GetBytes("# agentspace lease 00000000-0000-4000-8000-000000000001; c`nHost agentspace-p-00000001`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last")
$goodPlanted = $utf8.GetBytes((Get-SaMarkLine -Project 'p' -Platform $arm) + "`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last")
Test-Cc "The checker: The bytes check passes a stable alias made as the spec makes it, CR LF line endings and a missing final line feed kept" {
  $q = Get-SaBytesProblems -Source $srcPlanted -Actual $goodPlanted -Project 'p' -Platform $arm
  if ($q.Count -ne 0) { return "It reported: $($q -join '; ')." }
  $true
}
foreach ($plant in @(
    @{ Name = 'the platform written with a dash in the mark'; Text = "# agentspace project alias p linux-arm64; $($script:SaMarkComment)`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last" },
    @{ Name = 'a mark with another comment'; Text = "# agentspace project alias p linux/arm64; another comment`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last" },
    @{ Name = 'the lease''s own first line'; Text = "# agentspace lease 00000000-0000-4000-8000-000000000001; c`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last" },
    @{ Name = 'the lease''s own Host line'; Text = "$(Get-SaMarkLine -Project 'p' -Platform $arm)`nHost agentspace-p-00000001`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last" },
    @{ Name = 'a ProxyCommand that names the stable alias'; Text = "$(Get-SaMarkLine -Project 'p' -Platform $arm)`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-project.p`r`n  Last" },
    @{ Name = 'line endings changed to LF'; Text = "$(Get-SaMarkLine -Project 'p' -Platform $arm)`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`n  ProxyCommand x agentspace-p-00000001`n  Last" },
    @{ Name = 'a final line feed added'; Text = "$(Get-SaMarkLine -Project 'p' -Platform $arm)`nHost p-architect.p.project.agentspace agentspace-project.p`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last`n" })) {
  $planted = $utf8.GetBytes($plant.Text)
  Test-Cc "The checker: The bytes check fails a planted copy with $($plant.Name)" {
    if ((Get-SaBytesProblems -Source $srcPlanted -Actual $planted -Project 'p' -Platform $arm).Count -eq 0) { return 'It reported nothing.' }
    $true
  }
}
Test-Cc "The checker: The bytes check fails when there is no stable alias at all" {
  if ((Get-SaBytesProblems -Source $srcPlanted -Actual $null -Project 'p' -Platform $arm).Count -eq 0) { return 'It reported nothing.' }
  $true
}
Test-Cc "The checker: The names are agentspace-project.<project> for linux/arm64 (swimcoach's is agentspace-project.swimcoach) and agentspace-project.<project>.<os>-<arch> for another platform" {
  if ((Get-SaStableName -Project 'swimcoach' -Platform $arm) -cne 'agentspace-project.swimcoach') { return 'swimcoach''s name is wrong.' }
  if ((Get-SaStableName -Project 'agentspace' -Platform $win) -cne 'agentspace-project.agentspace.windows-amd64') { return 'The windows/amd64 name is wrong.' }
  if ((Get-SaStableName -Project 'p' -Platform 'linux/amd64') -cne 'agentspace-project.p.linux-amd64') { return 'The linux/amd64 name is wrong.' }
  $true
}
Test-Cc "The checker: The owner mark shape accepts the mark of its project and platform" {
  $sibling = "# agentspace project alias p.linux-arm64.build linux/arm64; $($script:SaMarkComment)"
  if (-not (Test-SaMarkLine -Line $sibling -Project 'p' -Platform $arm -Hostname build)) { return 'It rejected a named host.' }
  if (Test-SaMarkLine -Line $sibling -Project 'p' -Platform $arm) { return 'It accepted a sibling for the original.' }
  if (Get-SaNameProblem -Name 'agentspace-project.p.linux-arm64.build' -Line $sibling) { return 'It rejected the full name.' }
  if (-not (Get-SaNameProblem -Name 'agentspace-project.p.linux-arm64.preview' -Line $sibling)) { return 'It accepted another host''s file.' }
  if (-not (Test-SaMarkLine -Line (Get-SaMarkLine -Project 'p-1' -Platform $win) -Project 'p-1' -Platform $win)) { return 'It rejected a right mark.' }
  $true
}
foreach ($plant in @(
    @{ Name = 'another project'; Line = (Get-SaMarkLine -Project 'q' -Platform $arm) },
    @{ Name = 'another platform'; Line = (Get-SaMarkLine -Project 'p' -Platform $win) },
    @{ Name = 'the platform with a dash'; Line = "# agentspace project alias p linux-arm64; $($script:SaMarkComment)" },
    @{ Name = 'a lease''s owner mark'; Line = '# agentspace lease 00000000-0000-4000-8000-000000000001; c' },
    @{ Name = 'a host''s owner mark'; Line = '# agentspace host p; c' },
    @{ Name = 'a trailing space'; Line = ((Get-SaMarkLine -Project 'p' -Platform $arm) + ' ') },
    @{ Name = 'no semicolon'; Line = "# agentspace project alias p linux/arm64 $($script:SaMarkComment)" })) {
  Test-Cc "The checker: The owner mark shape rejects a mark naming $($plant.Name)" {
    if (Test-SaMarkLine -Line $plant.Line -Project 'p' -Platform $arm) { return 'It accepted a planted mark.' }
    $true
  }
}
Test-Cc "The checker: The stable set check passes exactly the names expected, each by its mark, and fails an extra, a missing and a misnamed one" {
  $good = @{ 'agentspace-project.p' = (Get-SaMarkLine -Project 'p' -Platform $arm) }
  if ((Get-SaStableSetProblems -Stable $good -Expected @('agentspace-project.p')).Count -ne 0) { return 'It rejected the right set.' }
  if ((Get-SaStableSetProblems -Stable $good -Expected @()).Count -eq 0) { return 'It passed an extra file.' }
  if ((Get-SaStableSetProblems -Stable @{} -Expected @('agentspace-project.p')).Count -eq 0) { return 'It passed a missing file.' }
  if ((Get-SaStableSetProblems -Stable @{ 'agentspace-project.q' = (Get-SaMarkLine -Project 'p' -Platform $arm) } -Expected @('agentspace-project.q')).Count -eq 0) { return 'It passed a name that its mark does not give.' }
  if ((Get-SaStableSetProblems -Stable @{ 'agentspace-project.p' = 'a person''s own file' } -Expected @('agentspace-project.p')).Count -eq 0) { return 'It passed a file with no owner mark.' }
  $true
}

$goodWarn = Get-SaWarning -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhyDirFile
Test-Cc "The checker: The warning check passes the one line of S-WARN with the reason asked for, for each of the two folder reasons" {
  if ((Get-SaWarningProblems -StderrBytes $utf8.GetBytes($goodWarn) -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhyDirFile).Count -ne 0) { return 'It rejected the folder for host aliases'' line.' }
  $ssh = Get-SaWarning -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhySshFile
  if ((Get-SaWarningProblems -StderrBytes $utf8.GetBytes($ssh) -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhySshFile).Count -ne 0) { return 'It rejected the OpenSSH client folder''s line.' }
  $true
}
foreach ($plant in @(
    @{ Name = 'the OpenSSH client folder''s reason where the folder for host aliases''s is meant'; Text = (Get-SaWarning -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhySshFile) },
    @{ Name = 'the copy''s reason, as a build that checks the folders last gives'; Text = (Get-SaWarning -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhyCopy) },
    @{ Name = 'the not-a-file reason'; Text = (Get-SaWarning -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhyNotFile) },
    @{ Name = 'another lease command'; Text = (Get-SaWarning -Sub release -Project 'p' -Platform $arm -Why $script:SaWhyDirFile) },
    @{ Name = 'another project'; Text = (Get-SaWarning -Sub renew -Project 'q' -Platform $arm -Why $script:SaWhyDirFile) },
    @{ Name = 'another platform'; Text = (Get-SaWarning -Sub renew -Project 'p' -Platform $win -Why $script:SaWhyDirFile) },
    @{ Name = 'two lines'; Text = ($goodWarn + $goodWarn) },
    @{ Name = 'no final line feed'; Text = $goodWarn.TrimEnd("`n") },
    @{ Name = 'a carriage return before the line feed'; Text = ($goodWarn.TrimEnd("`n") + "`r`n") },
    @{ Name = 'a second blank line'; Text = ($goodWarn + "`n") },
    @{ Name = 'a word added'; Text = ($goodWarn.Replace('could not be', 'could really not be')) },
    @{ Name = 'nothing at all'; Text = '' })) {
  Test-Cc "The checker: The warning check fails stderr with $($plant.Name)" {
    if ((Get-SaWarningProblems -StderrBytes $utf8.GetBytes($plant.Text) -Sub renew -Project 'p' -Platform $arm -Why $script:SaWhyDirFile).Count -eq 0) { return 'It reported nothing.' }
    $true
  }
}
Test-Cc "The checker: The two folder reasons differ from each other and from the three others a file system gives, so a case for one cannot pass on the other" {
  $all = @($script:SaWhySshFile, $script:SaWhyDirFile, $script:SaWhyCopy, $script:SaWhyForeign, $script:SaWhyNotFile)
  if (@($all | Select-Object -Unique).Count -ne $all.Count) { return 'Two reasons are the same words.' }
  $true
}
Test-Cc "The checker: The warning's check of names finds a planted user name alone, in another case and as a folder of a path, and not inside agentspace" {
  $savedName = $env:USERNAME
  try {
    $env:USERNAME = 'agent'  # For these calls alone.
    foreach ($text in 'held by agent.', 'held by AGENT', 'held in ~\Users\Agent\x') {
      if (-not (Test-SaPathOrName -Text $text -Root 'conformance-planted-root')) { return 'It missed the planted user name.' }
    }
    if (Test-SaPathOrName -Text 'agentspace could not write the stable alias' -Root 'conformance-planted-root') { return 'It found the planted name inside agentspace.' }
  } finally { $env:USERNAME = $savedName }
  $true
}

Test-Cc "The checker: The numbered name is host-<nnn>.<project>.project.agentspace, the number in at least three digits, zero padded" {
  foreach ($pair in @(@(1, 'host-001'), @(2, 'host-002'), @(12, 'host-012'), @(999, 'host-999'), @(1000, 'host-1000'))) {
    if ((Get-SaNumberedName -Project 'p' -Number $pair[0]) -cne "$($pair[1]).p.project.agentspace") { return "The name of the number $($pair[0]) is wrong." }
  }
  $true
}
Test-Cc "The checker: The Host line starts with the connection name, then the numbered name if known, then the file name" {
  if ((Get-SaHostLine -Project 'p' -Platform $arm -Hostname build -Number 1) -cne 'Host p-build.p.project.agentspace agentspace-project.p.linux-arm64.build') { return 'The named host line is wrong.' }
  if ((Get-SaHostLine -Project 'p' -Platform $arm -Number 1) -cne 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p') { return 'The line with the number 1 is wrong.' }
  if ((Get-SaHostLine -Project 'p' -Platform $win -Number 2) -cne 'Host p-gpu-desktop.p.project.agentspace host-002.p.project.agentspace agentspace-project.p.windows-amd64') { return 'The windows/amd64 line is wrong.' }
  if ((Get-SaHostLine -Project 'p' -Platform $arm) -cne 'Host p-architect.p.project.agentspace agentspace-project.p') { return 'The line with no number is wrong.' }
  $true
}
function New-SaPlantedCopy([string]$HostLine) {
  , $utf8.GetBytes((Get-SaMarkLine -Project 'p' -Platform $arm) + "`n$HostLine`n  User u`r`n  ProxyCommand x agentspace-p-00000001`r`n  Last")
}
foreach ($right in @(
    @{ Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p' },
    @{ Number = 1000; Line = 'Host p-architect.p.project.agentspace host-1000.p.project.agentspace agentspace-project.p' },
    @{ Number = 0; Line = 'Host p-architect.p.project.agentspace agentspace-project.p' })) {
  Test-Cc "The checker: The bytes check passes the right Host line for the number $($right.Number), 0 being none" {
    $q = Get-SaBytesProblems -Source $srcPlanted -Actual (New-SaPlantedCopy $right.Line) -Project 'p' -Platform $arm -Number $right.Number
    if ($q.Count -ne 0) { return "It reported: $($q -join '; ')." }
    $true
  }
}
foreach ($wrong in @(
    @{ Name = 'the two names swapped'; Number = 1; Line = 'Host p-architect.p.project.agentspace agentspace-project.p host-001.p.project.agentspace' },
    @{ Name = 'a missing file name'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace' },
    @{ Name = 'a missing numbered name'; Number = 1; Line = 'Host p-architect.p.project.agentspace agentspace-project.p' },
    @{ Name = 'a number where none is expected'; Number = 0; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p' },
    @{ Name = 'a missing connection name'; Number = 0; Line = 'Host agentspace-project.p' },
    @{ Name = 'host-1'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-1.p.project.agentspace agentspace-project.p' },
    @{ Name = 'host-0001'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-0001.p.project.agentspace agentspace-project.p' },
    @{ Name = 'host-000'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-000.p.project.agentspace agentspace-project.p' },
    @{ Name = 'another number'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-002.p.project.agentspace agentspace-project.p' },
    @{ Name = 'another project in the new name'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.q.project.agentspace agentspace-project.p' },
    @{ Name = 'another project in the stable name'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.q' },
    @{ Name = 'two spaces'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace  agentspace-project.p' },
    @{ Name = 'a trailing space'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p ' },
    @{ Name = 'a carriage return before the line feed'; Number = 1; Line = "Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p`r" },
    @{ Name = 'a fourth name'; Number = 1; Line = 'Host p-architect.p.project.agentspace host-001.p.project.agentspace agentspace-project.p p' })) {
  Test-Cc "The checker: The bytes check fails a Host line with $($wrong.Name)" {
    if ((Get-SaBytesProblems -Source $srcPlanted -Actual (New-SaPlantedCopy $wrong.Line) -Project 'p' -Platform $arm -Number $wrong.Number).Count -eq 0) { return 'It reported nothing.' }
    $true
  }
}

# --- The real flows -------------------------------------------------------------------------------------------------

$lab = $null
$lab2 = $null
$lab3 = $null
try {
  $lab = New-ConformanceHome
  [void](Enable-ConformanceQuietSsh -ConformanceHome $lab)  # A ready lease's touch or renew makes one ssh (D171 G4); the quiet stand-in is this home's ssh (D172 K7)
  if (-not $lab.CaReady) {
    Write-ConformanceResult -Name "$sec`: A project's stable alias" -Status SKIPPED -Reason "No throwaway CA could be made: $($lab.CaReason)"
  }
  else {
    Set-SaHosts -Lab $lab -Records @(
      (New-LpHostRecord -Project 'stab' -InstanceType 'm9g.xlarge'), (New-LpHostRecord -Project 'duo' -InstanceType 'm9g.xlarge'),
      (New-LpHostRecord -Project 'duo' -Platform $win -InstanceType $script:LpPlatform[$win].Type[$script:LpPlatform[$win].Named]),
      (New-LpHostRecord -Project 'blk' -InstanceType 'm9g.xlarge'), (New-LpHostRecord -Project 'fil' -InstanceType 'm9g.xlarge'), (New-LpHostRecord -Project 'filb' -InstanceType 'm9g.xlarge'))
    # From v1.05 a ready record answers a first lease pending (D153 F1, D156 T4): the harness's holder lease holds each host
    # this lab creates on. Its driver is not the EC2 driver's, so the stable alias never chooses it, and it has no files.
    foreach ($hold in @(@('stab', $arm), @('duo', $arm), @('duo', $win), @('swimcoach', $arm), @('blk', $arm), @('fil', $arm), @('filb', $arm))) {
      [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project $hold[0] -Platform $hold[1])
    }
    $adir = Get-SaAliasDir $lab

    # ---- create, renew and release of one project's leases ('stab') -----------------------------------------------
    $stabPath = Get-SaStablePath -Lab $lab -Project 'stab' -Platform $arm
    $c1 = New-SaReady $lab 'stab' $arm '60m'
    $c1key = if ($c1.Ok) { (Join-Path (Get-CcLeaseDir $lab $c1.Id) 'id_ed25519').Replace('\', '/').Replace('%', '%%') } else { '' }
    $c1bytes = Get-SaBytes $stabPath
    Test-Cc "$sec`: A ready create of the first lease succeeds with exit 0, one document and nothing on stderr (no plant: the stable alias changes no output)" {
      if ($c1.Ok) { $true } else { "The create gave $(Format-CcRun $c1.Run)" }
    }
    Test-Cc "$sec`: A ready create writes the stable alias, a file agentspace-project.<project> in agentspace.d (plant pl01-create)" {
      if (-not $c1.Ok) { return 'There was no lease.' }
      if (-not (Test-Path -LiteralPath $stabPath -PathType Leaf)) { return 'There is no stable alias file.' }
      $true
    }
    Test-Cc "$sec`: Its first line is exactly the owner mark, the project and the platform as the record stores it, a semicolon and the fixed comment (plant pl13-mark)" {
      if ($null -eq $c1bytes) { return 'There is no stable alias file.' }
      if ((Split-SaBytes $c1bytes).First -cne (Get-SaMarkLine -Project 'stab' -Platform $arm)) { return 'The first line is not the owner mark.' }
      $true
    }
    Test-Cc "$sec`: Its first line matches the owner mark's shape, naming this project and this platform (plant pl13-mark)" {
      if ($null -eq $c1bytes) { return 'There is no stable alias file.' }
      if (-not (Test-SaMarkLine -Line (Split-SaBytes $c1bytes).First -Project 'stab' -Platform $arm)) { return 'The first line is not this stable alias''s owner mark.' }
      $true
    }
    Test-Cc "$sec`: Its Host line is Host and the connection and file names, agentspace-project.<project> for linux/arm64, for a project that no project list names (plants pl07-arm64-name, nn3-unlisted-is-001)" {
      if ($null -eq $c1bytes) { return 'There is no stable alias file.' }
      if ((Split-SaBytes $c1bytes).Second -cne 'Host stab-architect.stab.project.agentspace agentspace-project.stab') { return 'The second line lacks the expected connection and file names.' }
      $true
    }
    Test-Cc "$sec`: Every byte after the second line is the lease's alias file's, its ProxyCommand line still naming the lease's own alias (plant pl14-copy)" {
      if (-not $c1.Ok) { return 'There was no lease.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $text = $utf8.GetString($c1bytes)
      if ($text -cnotmatch "(?m)^  ProxyCommand .+ $([regex]::Escape($c1.Alias))\r?$") { return 'The ProxyCommand line does not end with the lease''s own alias.' }
      $true
    }
    $g1 = if ($c1.Ok -and $null -ne $c1bytes) { (Get-CcSshG $stabPath 'agentspace-project.stab') -join "`n" } else { '' }
    Test-Cc "$sec`: ssh reads the stable alias as the lease's host: its user (no plant: pl14 changes only the ProxyCommand line, and no plant of the table changes the User line)" {
      if (-not $g1) { return 'There is no stable alias to read.' }
      if ($g1 -cnotmatch "(?m)^user $([regex]::Escape([string]$c1.Doc['ssh']['user']))\s*`$") { return 'The user is not the lease''s.' }
      $true
    }
    Test-Cc "$sec`: ssh reads the stable alias as the lease's host: its key (no plant: pl14 changes only the ProxyCommand line, and no plant of the table changes the IdentityFile line)" {
      if (-not $g1) { return 'There is no stable alias to read.' }
      if ($g1 -inotmatch "(?m)^identityfile .*$([regex]::Escape($c1key))\s*$") { return 'The identity file is not the lease''s key.' }
      $true
    }
    Test-Cc "$sec`: ssh reads the stable alias as the lease's host: its ProxyCommand names the lease's own alias, never the stable name (plant pl14-copy)" {
      if (-not $g1) { return 'There is no stable alias to read.' }
      if ($g1 -cnotmatch "(?m)^proxycommand .+ $([regex]::Escape($c1.Alias))\s*`$") { return 'ssh -G does not show a ProxyCommand ending with the lease''s alias.' }
      $true
    }
    Test-Cc "$sec`: agentspace.d holds the lease's alias file and the stable alias, and no other file; no temporary file is left (no plant: P11 b, the exact listing)" {
      if (-not $c1.Ok) { return 'There was no lease.' }
      $q = Get-SaListingProblems -Lab $lab -LeaseAliases @($c1.Alias) -StableNames @('agentspace-project.stab')
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ((Get-SaTempFiles $lab).Count -gt 0) { return 'A temporary file is left.' }
      $true
    }
    Test-Cc "$sec`: The lease's document and record are the contract's: the document and the state file validate against their schemas, so the lease gains no member (no plant)" {
      if (-not $c1.Ok) { return 'There was no lease.' }
      if (-not (Test-CcStateFile $lab)) { return 'The state file does not validate against its schema.' }
      $rec = Get-CcRecord $lab $c1.Id
      if ($null -eq $rec) { return 'There is no stored record.' }
      # The record holds the driver's name and, from v1.05, touched_at, and the document holds neither (lease-api.md, "Fields"; docs/state.md,
      # "What a recorded touch adds": touched_at is one more member, as driver is, and no output prints it); no other member differs. create
      # writes touched_at as its created_at, the same string, and no command has run on this lease since its create.
      $docKeys = @($c1.Doc.Keys)
      $recKeys = @($rec.Keys)
      if (@($recKeys | Where-Object { $docKeys -cnotcontains $_ -and $_ -cne 'driver' -and $_ -cne 'touched_at' }).Count -gt 0) { return 'The stored record holds a member that is neither the document''s, the driver nor touched_at.' }
      if (-not $rec.ContainsKey('touched_at') -or $rec['touched_at'] -isnot [string] -or $rec['touched_at'] -cne $rec['created_at']) { return 'The stored record''s touched_at is not its created_at, as create writes it.' }
      if (@($docKeys | Where-Object { $recKeys -cnotcontains $_ }).Count -gt 0) { return 'The document holds a member the stored record does not.' }
      $true
    }

    # A second lease that expires later takes the stable alias; a third that expires earlier but was made last does not.
    $c2 = New-SaReady $lab 'stab' $arm '120m'
    Test-Cc "$sec`: A second ready create that expires later moves the stable alias to its lease, a copy of its alias file (plant pl01-create)" {
      if (-not ($c1.Ok -and $c2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: Two leases of one project and platform have one stable alias between them: agentspace.d holds their two alias files and one stable file (plant pl07-arm64-name)" {
      if (-not ($c1.Ok -and $c2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaListingProblems -Lab $lab -LeaseAliases @($c1.Alias, $c2.Alias) -StableNames @('agentspace-project.stab')
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # The third lease is made in a later second than the second, which created_at, kept to the second, tells apart: made in the
    # same second, a build that chooses by the newest created_at first would still tie and go on to expires_at (plant pl08-by-created).
    Start-Sleep -Milliseconds 1200
    $c3 = New-SaReady $lab 'stab' $arm '30m'
    Test-Cc "$sec`: The choice is the latest expires_at, not the newest created_at: a third lease made last that expires first leaves the stable alias on the second (plant pl08-by-created)" {
      if (-not ($c2.Ok -and $c3.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $r1 = if ($c1.Ok) { Invoke-SaLease $lab @('renew', $c1.Id, '--ttl', '240m') } else { $null }
    Test-Cc "$sec`: A renew succeeds with exit 0, one document and nothing on stderr, as it does without a stable alias (no plant: the stable alias changes no output)" {
      if ($null -eq $r1) { return 'There was no lease to renew.' }
      if (Test-CcSuccess $r1) { $true } else { "The renew gave $(Format-CcRun $r1)" }
    }
    Test-Cc "$sec`: A renew to a later expiry than the others rewrites the stable alias to its lease (plant pl03-renew)" {
      if ($null -eq $r1 -or -not (Test-CcSuccess $r1)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # The stable alias must be on the renewed lease before this renew, or its moving back shows nothing: a build whose renew
    # does not rewrite it leaves it on the second lease all along (plant pl03-renew).
    $r2before = if ($c1.Ok) { Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c1.Id } else { $null }
    $r2pointed = ($null -ne $r2before -and $r2before.Count -eq 0)
    $r2 = if ($c1.Ok) { Invoke-SaLease $lab @('renew', $c1.Id, '--ttl', '5m') } else { $null }
    Test-Cc "$sec`: A renew to an earlier expiry moves the stable alias back to the lease that now expires last (plant pl03-renew)" {
      if (-not $r2pointed) { return 'Setup: the stable alias did not point at the renewed lease before this renew, so its moving back shows nothing.' }
      if ($null -eq $r2 -or -not (Test-CcSuccess $r2)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $r3 = if ($c1.Ok) { Invoke-SaLease $lab @('renew', $c1.Id, '--ttl', '240m') } else { $null }
    Test-Cc "$sec`: A renew back to a later expiry than the others points the stable alias at its lease again, the setup of the release below (plant pl03-renew)" {
      if ($null -eq $r3 -or -not (Test-CcSuccess $r3)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $rel1 = if ($c1.Ok) { Invoke-SaLease $lab @('release', $c1.Id) } else { $null }
    Test-Cc "$sec`: A release of the lease the stable alias points at, with others ready, succeeds with exit 0, one document and nothing on stderr (no plant)" {
      if ($null -eq $rel1) { return 'There was no lease to release.' }
      if (-not (Test-CcSuccess $rel1)) { return "The release gave $(Format-CcRun $rel1)" }
      $true
    }
    Test-Cc "$sec`: A release of the lease the stable alias points at, with another ready, repoints it to the ready lease that expires last, and no byte of it names the released lease (plant pl04-repoint)" {
      if (-not $c2.Ok -or $null -eq $rel1) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString((Get-SaBytes $stabPath)).Contains($c1.Alias)) { return 'The stable alias still names the released lease.' }
      $true
    }
    $rel2 = if ($c2.Ok) { Invoke-SaLease $lab @('release', $c2.Id) } else { $null }
    Test-Cc "$sec`: A release of the pointed-at lease again repoints the stable alias to the one lease left ready (plant pl04-repoint)" {
      if ($null -eq $rel2 -or -not (Test-CcSuccess $rel2)) { return 'The release did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c3.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $thereBefore = Test-Path -LiteralPath $stabPath -PathType Leaf
    $rel3 = if ($c3.Ok) { Invoke-SaLease $lab @('release', $c3.Id) } else { $null }
    Test-Cc "$sec`: A release of the last ready lease of the project and platform removes the stable alias that was there (plant pl05-remove)" {
      if (-not $thereBefore) { return 'Setup: there was no stable alias before the release, so its absence afterwards shows nothing.' }
      if ($null -eq $rel3 -or -not (Test-CcSuccess $rel3)) { return 'The release did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId ''
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: With no lease left, agentspace.d holds no file at all (plant pl05-remove)" {
      if (-not $thereBefore) { return 'Setup: there was no stable alias before the release, so its absence afterwards shows nothing.' }
      if ($null -eq $rel3) { return 'There was no lease to release.' }
      $left = @(Get-CcFileNames $adir)
      if ($left.Count -ne 0) { return "agentspace.d holds $($left.Count) files." }
      $true
    }

    # ---- No other command writes it (S-RETIRE; D118): get and list leave it as it is, and a renew repairs it -----
    $c4 = New-SaReady $lab 'stab' $arm '60m'
    $c4there = Test-Path -LiteralPath $stabPath -PathType Leaf
    if ($c4.Ok) { Remove-SaAt -Lab $lab -Path $stabPath }
    $gx = if ($c4.Ok) { Invoke-SaLease $lab @('get', $c4.Id) } else { $null }
    $lx = if ($c4.Ok) { Invoke-SaLease $lab @('list') } else { $null }
    Test-Cc "$sec`: get and list never write the stable alias, nor remove it: with the file deleted by a person, they leave it absent (no plant: only the four writers write it)" {
      if (-not $c4.Ok -or $null -eq $gx -or $null -eq $lx) { return 'Setup: the lease or the commands are missing.' }
      if (-not $c4there) { return 'Setup: the create wrote no stable alias for a person to delete, so its absence afterwards shows nothing.' }
      if (-not (Test-CcSuccess $gx) -or -not (Test-CcSuccess $lx 'lease-list.output.schema.json')) { return 'Setup: get or list did not succeed.' }
      if (Test-Path -LiteralPath $stabPath) { return 'A stable alias was written by get or list.' }
      $true
    }
    $r4 = if ($c4.Ok) { Invoke-SaLease $lab @('renew', $c4.Id) } else { $null }
    Test-Cc "$sec`: The next renew repairs a stable alias that was deleted: it writes it again, a copy of the lease's alias file (plant pl03-renew)" {
      if ($null -eq $r4 -or -not (Test-CcSuccess $r4)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'stab' -Platform $arm -LeaseId $c4.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    if ($c4.Ok) { [void](Invoke-SaLease $lab @('release', $c4.Id)) }

    # ---- Two platforms of one project: two files ('duo') ------------------------------------------------------------
    $duoWin = Get-SaStablePath -Lab $lab -Project 'duo' -Platform $win
    $d1 = New-SaReady $lab 'duo' $arm '60m'
    $d2 = New-SaReady $lab 'duo' $win '60m'
    Test-Cc "$sec`: A project with a ready lease on each of two platforms has two stable aliases, agentspace-project.<project> and agentspace-project.<project>.windows-amd64, and no other file (plants pl06-platform, pl07-arm64-name)" {
      if (-not ($d1.Ok -and $d2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaListingProblems -Lab $lab -LeaseAliases @($d1.Alias, $d2.Alias) -StableNames @('agentspace-project.duo', 'agentspace-project.duo.windows-amd64')
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: The linux/arm64 stable alias is a copy of the linux/arm64 lease's alias file, marked linux/arm64 (plant pl06-platform)" {
      if (-not ($d1.Ok -and $d2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'duo' -Platform $arm -LeaseId $d1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: The windows/amd64 stable alias is a copy of the windows/amd64 lease's alias file, marked windows/amd64, its Host line agentspace-project.<project>.windows-amd64 (plant pl06-platform)" {
      if (-not ($d1.Ok -and $d2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'duo' -Platform $win -LeaseId $d2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $winThere = Test-Path -LiteralPath $duoWin -PathType Leaf
    $drel = if ($d2.Ok) { Invoke-SaLease $lab @('release', $d2.Id) } else { $null }
    Test-Cc "$sec`: A release of the last windows/amd64 lease removes that platform's stable alias alone (plants pl05-remove, pl06-platform)" {
      if (-not $winThere) { return 'Setup: there was no windows/amd64 stable alias before the release, so its absence afterwards shows nothing.' }
      if ($null -eq $drel -or -not (Test-CcSuccess $drel)) { return 'The release did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'duo' -Platform $win -LeaseId ''
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: The linux/arm64 stable alias of the same project is left as it was by that release (plant pl06-platform)" {
      if (-not $d1.Ok) { return 'The lease was not made.' }
      if (-not $winThere) { return 'Setup: there was no windows/amd64 stable alias before the release, so leaving the linux/arm64 one as it was shows nothing.' }
      if ($null -eq $drel -or -not (Test-CcSuccess $drel)) { return 'The release did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'duo' -Platform $arm -LeaseId $d1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    if ($d1.Ok) { [void](Invoke-SaLease $lab @('release', $d1.Id)) }

    # ---- swimcoach, an ordinary host (D128) ---------------------------------------------------------------------
    $scPath = Get-SaStablePath -Lab $lab -Project 'swimcoach' -Platform $arm
    $b1 = New-SaReady $lab 'swimcoach' $arm '60m'
    Test-Cc "$sec`: swimcoach's stable alias is agentspace-project.swimcoach, with no platform in its name, marked swimcoach linux/arm64 (plant pl07-arm64-name)" {
      if (-not $b1.Ok) { return 'The lease was not made.' }
      if (-not (Test-Path -LiteralPath $scPath -PathType Leaf)) { return 'There is no agentspace-project.swimcoach.' }
      if (-not (Test-SaMarkLine -Line (Split-SaBytes (Get-SaBytes $scPath)).First -Project 'swimcoach' -Platform $arm)) { return 'Its first line is not the owner mark of swimcoach on linux/arm64.' }
      $true
    }
    Test-Cc "$sec`: swimcoach's stable alias is a copy of its lease's alias file, with its first two lines replaced and the host's own key lines kept (plant pl14-copy)" {
      if (-not $b1.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab -Project 'swimcoach' -Platform $arm -LeaseId $b1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString((Get-SaBytes $scPath)) -cnotmatch '(?m)^  HostKeyAlias agentspace-host\.swimcoach\r?$') { return 'The host''s HostKeyAlias line is not kept.' }
      $true
    }
    if ($b1.Ok) { [void](Invoke-SaLease $lab @('release', $b1.Id)) }

    # ---- A failed write fails no lease command, and says so on stderr ('blk') ------------------------------------------
    $blkPath = Get-SaStablePath -Lab $lab -Project 'blk' -Platform $arm
    $person = $utf8.GetBytes("# my own alias for this project`nHost agentspace-project.blk`n  User me`n")
    Write-SaFile -Lab $lab -Path $blkPath -Bytes $person
    $w1run = Invoke-SaLease $lab @('create', '--project', 'blk', '--platform', $arm, '--ttl', '60m', '--size', 'm')
    $w1doc = $w1run.Json
    $w1id = if ($w1doc -is [hashtable]) { [string]$w1doc['id'] } else { '' }
    $wantCreate = Get-SaWarning -Sub create -Project 'blk' -Platform $arm -Why $script:SaWhyForeign
    Test-Cc "$sec`: A create whose stable alias cannot be written (a person's file is at its place) still exits 0 with one valid ready lease on stdout (plant pl11-fails-command)" {
      $q = Get-SaStdoutProblems -Run $w1run -State 'ready'
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: The lease that create printed is stored ready, with its alias file, as it is without the failure (plant pl11-fails-command)" {
      if (-not $w1id -or $w1id -cnotmatch '\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z') { return 'There was no lease ID.' }
      $rec = Get-CcRecord $lab $w1id
      if ($null -eq $rec -or $rec['state'] -cne 'ready') { return 'The lease is not stored ready.' }
      if (-not (Test-Path -LiteralPath (Get-CcAliasPath $lab ([string]$w1doc['ssh']['host_alias'])) -PathType Leaf)) { return 'The lease has no alias file.' }
      $true
    }
    Test-Cc "$sec`: A failed write of the stable alias prints exactly one warning line to stderr, the words of S-WARN with the foreign file's reason, and nothing else (plant pl12-no-warning)" {
      $got = $utf8.GetString($w1run.StderrBytes)
      if ($got -cne $wantCreate) { return "Stderr is $($w1run.StderrBytes.Length) bytes, not the one line." }
      $true
    }
    Test-Cc "$sec`: The warning names no path, no user name, no lease ID and no lease alias (plant pl12-no-warning)" {
      $got = $utf8.GetString($w1run.StderrBytes)
      if (-not $got) { return 'There was no warning.' }
      if (Test-SaPathOrName -Text $got -Root $lab.Root) { return 'The warning holds a path or the user name.' }
      if ($w1id -and ($got.Contains($w1id) -or $got.Contains([string]$w1doc['ssh']['host_alias']))) { return 'The warning names the lease.' }
      $true
    }
    Test-Cc "$sec`: A person's file at the stable alias's place is left byte for byte as it was, never replaced or removed (no plant: state.md, step 2 of a write)" {
      if (-not (Test-SaBytesEqual (Get-SaBytes $blkPath) $person)) { return 'The file changed or is gone.' }
      $true
    }
    $w2run = if ($w1id) { Invoke-SaLease $lab @('renew', $w1id) } else { $null }
    Test-Cc "$sec`: A renew whose stable alias cannot be written exits 0 with one valid ready lease, and exactly the warning line, named renew (plants pl11-fails-command, pl12-no-warning)" {
      if ($null -eq $w2run) { return 'There was no lease.' }
      $q = Get-SaStdoutProblems -Run $w2run -State 'ready'
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString($w2run.StderrBytes) -cne (Get-SaWarning -Sub renew -Project 'blk' -Platform $arm -Why $script:SaWhyForeign)) { return 'Stderr is not the one warning line.' }
      $true
    }
    Remove-SaAt -Lab $lab -Path $blkPath
    $w3run = if ($w1id) { Invoke-SaLease $lab @('renew', $w1id) } else { $null }
    Test-Cc "$sec`: Once the person moves the file, the next renew repairs the stable alias, silently: a copy of the lease's alias file, nothing on stderr (plant pl03-renew)" {
      if ($null -eq $w3run -or -not (Test-CcSuccess $w3run)) { return "The renew gave $(Format-CcRun $w3run)" }
      $q = Get-SaCopyProblems -Lab $lab -Project 'blk' -Platform $arm -LeaseId $w1id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # A folder at its place.
    Remove-SaAt -Lab $lab -Path $blkPath
    New-Item -ItemType Directory -Path (Assert-ConformancePath -ConformanceHome $lab -Path $blkPath) | Out-Null
    $w4run = if ($w1id) { Invoke-SaLease $lab @('renew', $w1id) } else { $null }
    Test-Cc "$sec`: A folder at the stable alias's place fails the write, which is reported as a thing that is not a file, and the renew still succeeds (plants pl11-fails-command, pl12-no-warning)" {
      if ($null -eq $w4run) { return 'There was no lease.' }
      $q = Get-SaStdoutProblems -Run $w4run -State 'ready'
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString($w4run.StderrBytes) -cne (Get-SaWarning -Sub renew -Project 'blk' -Platform $arm -Why $script:SaWhyNotFile)) { return 'Stderr is not the one warning line.' }
      $true
    }
    Test-Cc "$sec`: The folder is never replaced or removed: it is still a folder, and empty (no plant: state.md, step 2 of a write)" {
      if (-not (Test-Path -LiteralPath $blkPath -PathType Container)) { return 'The folder is gone or is not a folder.' }
      if (@(Get-ChildItem -LiteralPath $blkPath -Force).Count -ne 0) { return 'The folder was written into.' }
      $true
    }
    # A link at its place: a junction to a folder inside the throwaway home.
    Remove-SaAt -Lab $lab -Path $blkPath
    $jtarget = Join-Path $lab.Root 'jtarget'
    New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $jtarget) | Out-Null
    $junction = $false
    try { New-Item -ItemType Junction -Path (Assert-ConformancePath -ConformanceHome $lab -Path $blkPath) -Target (Assert-ConformancePath -ConformanceHome $lab -Path $jtarget) | Out-Null; $junction = $true } catch { }
    if ($junction) {
      $w5run = if ($w1id) { Invoke-SaLease $lab @('renew', $w1id) } else { $null }
      Test-Cc "$sec`: A link (a junction) at the stable alias's place fails the write as a thing that is not a file, and the renew still succeeds (plants pl11-fails-command, pl12-no-warning)" {
        if ($null -eq $w5run) { return 'There was no lease.' }
        $q = Get-SaStdoutProblems -Run $w5run -State 'ready'
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        if ($utf8.GetString($w5run.StderrBytes) -cne (Get-SaWarning -Sub renew -Project 'blk' -Platform $arm -Why $script:SaWhyNotFile)) { return 'Stderr is not the one warning line.' }
        $true
      }
      Test-Cc "$sec`: The link is never followed, replaced or removed: it is still a link, and its target is empty (no plant: state.md, step 2 of a write)" {
        $item = Get-Item -LiteralPath $blkPath -Force -ErrorAction SilentlyContinue
        if ($null -eq $item -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) { return 'The link is gone or is not a link.' }
        if (@(Get-ChildItem -LiteralPath $jtarget -Force).Count -ne 0) { return 'The link was followed and its target written into.' }
        $true
      }
    }
    else {
      Write-ConformanceResult -Name "$sec`: A link (a junction) at the stable alias's place fails the write as a thing that is not a file" -Status SKIPPED -Reason 'No junction could be made in the throwaway home.'
    }
    if ($junction) { Remove-SaAt -Lab $lab -Path $blkPath }
    # A release, which has no lease left to point at, MUST NOT remove a person's file either.
    Write-SaFile -Lab $lab -Path $blkPath -Bytes $person
    $w6run = if ($w1id) { Invoke-SaLease $lab @('release', $w1id) } else { $null }
    Test-Cc "$sec`: A release that cannot update the stable alias exits 0 with the released lease on stdout, and exactly the warning line, named release (plants pl11-fails-command, pl12-no-warning)" {
      if ($null -eq $w6run) { return 'There was no lease.' }
      $q = Get-SaStdoutProblems -Run $w6run -State 'released'
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString($w6run.StderrBytes) -cne (Get-SaWarning -Sub release -Project 'blk' -Platform $arm -Why $script:SaWhyForeign)) { return 'Stderr is not the one warning line.' }
      $true
    }
    Test-Cc "$sec`: A person's file at the stable alias's place is not removed by the release of the last lease either (no plant: state.md, steps 2 and 3 of a write)" {
      if (-not (Test-SaBytesEqual (Get-SaBytes $blkPath) $person)) { return 'The file changed or is gone.' }
      $true
    }
    Test-Cc "$sec`: A failed write leaves no temporary file behind (no plant: state.md, a write is atomic)" {
      if ((Get-SaTempFiles $lab).Count -gt 0) { return 'A temporary file is left.' }
      $true
    }

    # ---- A file where <ssh folder> or agentspace.d has to be: the write fails first (P12; 'fil' and 'filb', one project each, so the second create does not point at the first's lease, whose alias file the reset removed) ---------------------------
    # A real create makes the lease; then a person's file takes the place of agentspace.d, or AGENTSPACE_SSH_DIR names a file,
    # and a renew writes the stable alias for the renewed lease, which is chosen. The write MUST fail at step 2, with the
    # folder's own reason, before the copy that would fail under the copy's reason (the alias file is not there).
    $filFile = $utf8.GetBytes("a person's file, where a folder has to be`n")
    foreach ($shape in @(
        @{ Project = 'fil'; Where = 'agentspace.d'; Why = $script:SaWhyDirFile; Reason = 'the folder for host aliases is a file'; InSsh = $true },
        @{ Project = 'filb'; Where = '<ssh folder>'; Why = $script:SaWhySshFile; Reason = 'the OpenSSH client folder is a file'; InSsh = $false })) {
      Reset-CcSshDir $lab
      $fl = New-SaReady $lab $shape.Project $arm '60m'
      $flEnv = @{}
      if ($shape.InSsh) {
        Remove-SaTree -Lab $lab -Path $adir
        $flAt = $adir
      } else {
        $flAt = Join-Path $lab.Root 'ssh-is-a-file'
        $flEnv['AGENTSPACE_SSH_DIR'] = $flAt
      }
      Write-SaFile -Lab $lab -Path $flAt -Bytes $filFile
      $flBefore = @(Get-CcFileNames $lab.Root) + @(Get-SaTreeNames $lab.SshDir)
      $flRun = if ($fl.Ok) { Invoke-SaLease $lab @('renew', $fl.Id, '--ttl', '120m') $flEnv } else { $null }
      Test-Cc "$sec`: With a file where $($shape.Where) has to be, a renew still exits 0 with the renewed lease's one valid document, as it does without the failure, and the stored record is that document's (plant pl11-fails-command; it also passes on a build with no stable alias, and guards the result P12 says is unchanged)" {
        if (-not $fl.Ok) { return 'The lease was not made.' }
        $q = Get-SaStdoutProblems -Run $flRun -State 'ready'
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        $rec = Get-CcRecord $lab $fl.Id
        if ($null -eq $rec -or $rec['state'] -cne 'ready' -or $rec['expires_at'] -cne $flRun.Json['expires_at']) { return 'The stored record is not the renewed lease the document shows.' }
        $true
      }
      Test-Cc "$sec`: With a file where $($shape.Where) has to be, a renew writes exactly one warning line to stderr, S-WARN's, with the reason `"$($shape.Reason)`", whether or not the lease it would copy has an alias file (plant pl15-file-first)" {
        if (-not $fl.Ok) { return 'The lease was not made.' }
        $q = Get-SaWarningProblems -StderrBytes $flRun.StderrBytes -Sub renew -Project $shape.Project -Platform $arm -Why $shape.Why
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        $true
      }
      Test-Cc "$sec`: With a file where $($shape.Where) has to be, that file is left byte for byte as it was, never replaced, removed or turned into a folder (no plant: state.md, step 2 of a write says nothing is changed; it also passes on a build with no stable alias)" {
        if (-not $fl.Ok) { return 'The lease was not made.' }
        if (-not (Test-Path -LiteralPath $flAt -PathType Leaf)) { return 'It is no longer a file.' }
        if (-not (Test-SaBytesEqual (Get-SaBytes $flAt) $filFile)) { return 'The file changed.' }
        $true
      }
      Test-Cc "$sec`: With a file where $($shape.Where) has to be, a renew makes nothing else: no stable alias, no temporary file, nothing new beside it or in the lab's own ssh folder (no plant: state.md, step 2 of a write says nothing is changed; it also passes on a build with no stable alias)" {
        if (-not $fl.Ok) { return 'The lease was not made.' }
        $after = @(Get-CcFileNames $lab.Root) + @(Get-SaTreeNames $lab.SshDir)
        if (($after -join '|') -cne ($flBefore -join '|')) { return 'The files under the throwaway home changed.' }
        if ((Get-SaTempFiles $lab).Count -gt 0) { return 'A temporary file is left.' }
        $true
      }
    }

    # ---- Seeded choices, triggered by a release of a released record --------------------------------------------------
    $lab2 = New-ConformanceHome
    function Invoke-SaTrigger {
      param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id)
      Invoke-SaLease $Lab @('release', $Id)
    }
    $T0 = 7200   # seconds a seeded lease was made before now

    # S1: the latest expires_at wins over the newest created_at.
    $A = New-SaRecord -Id (New-SaId 0x101) -Project 'tie' -CreatedAt (New-SaTime (-$T0)) -ExpiresAt (New-SaTime 7200)
    $B = New-SaRecord -Id (New-SaId 0x102) -Project 'tie' -CreatedAt (New-SaTime -300) -ExpiresAt (New-SaTime 3600)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($A, $B) -Project 'tie'
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: Of two ready leases, the one that expires last is chosen though the other was made later (plant pl08-by-created)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'tie' -Platform $arm -LeaseId $A.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S2: equal expires_at, the newest created_at wins.
    $exp = New-SaTime 5400
    $A = New-SaRecord -Id (New-SaId 0x201) -Project 'tie' -CreatedAt (New-SaTime -600) -ExpiresAt $exp
    $B = New-SaRecord -Id (New-SaId 0x202) -Project 'tie' -CreatedAt (New-SaTime -900) -ExpiresAt $exp
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($B, $A) -Project 'tie'
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: Of two ready leases that expire at the same second, the one with the newest created_at is chosen, whatever their order in the state file (plant nn3-unlisted-is-001) (D118's second tie-break has no plant of its own)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'tie' -Platform $arm -LeaseId $A.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S3: equal expires_at and created_at, the greatest ID wins, in either order in the file.
    $exp = New-SaTime 5400
    $crt = New-SaTime -600
    foreach ($order in 'the lesser ID first', 'the greater ID first') {
      $lo = New-SaRecord -Id (New-SaId 0x301) -Project 'tie' -CreatedAt $crt -ExpiresAt $exp
      $hi = New-SaRecord -Id (New-SaId 0x302) -Project 'tie' -CreatedAt $crt -ExpiresAt $exp
      $records = if ($order -like '*lesser*') { @($lo, $hi) } else { @($hi, $lo) }
      $trig = Initialize-SaSeed -Lab $lab2 -Records $records -Project 'tie'
      $run = Invoke-SaTrigger $lab2 $trig
      Test-Cc "$sec`: Of two ready leases with the same expires_at and created_at, the one whose ID is the greatest is chosen, with $order in the state file (plant pl09-tie)" {
        if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
        $q = Get-SaCopyProblems -Lab $lab2 -Project 'tie' -Platform $arm -LeaseId $hi.id
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        $true
      }
    }

    # S4: a lease stored ready past its expires_at is not chosen; with none left, a stable alias that was there goes.
    $E1 = New-SaRecord -Id (New-SaId 0x401) -Project 'exp' -CreatedAt (New-SaTime -9000) -ExpiresAt (New-SaTime -60)
    $E2 = New-SaRecord -Id (New-SaId 0x402) -Project 'exp' -CreatedAt (New-SaTime -8000) -ExpiresAt (New-SaTime -30)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($E1, $E2) -Project 'exp'
    $stalePath = Get-SaStablePath -Lab $lab2 -Project 'exp' -Platform $arm
    $stale = (Get-SaMarkLine -Project 'exp' -Platform $arm) + "`nHost agentspace-project.exp`n  User stale`n"
    Write-SaFile -Lab $lab2 -Path $stalePath -Bytes $utf8.GetBytes($stale)
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: When every lease stored ready is past its expires_at, none is chosen and the stable alias that was there is removed (plant pl10-expired)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'exp' -Platform $arm -LeaseId ''
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # With one expired lease whose expiry is the latest and one live: the live one is chosen. The expired one cannot have the
    # later expiry, so the check is that it is skipped when it is the only one of its project and platform with an alias file.
    $E3 = New-SaRecord -Id (New-SaId 0x403) -Project 'exp' -CreatedAt (New-SaTime -9000) -ExpiresAt (New-SaTime -60)
    $L3 = New-SaRecord -Id (New-SaId 0x404) -Project 'exp' -CreatedAt (New-SaTime -8000) -ExpiresAt (New-SaTime 600)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($E3, $L3) -Project 'exp'
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: A lease past its expires_at is passed over for one that has not expired (plant nn3-unlisted-is-001) (the choice itself has no plant here, since a live lease always expires after an expired one, so a build that chooses expired leases still picks the live one; pl10 is caught by the case above)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'exp' -Platform $arm -LeaseId $L3.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S5: another project's lease and another platform's lease of the project are never chosen.
    $XA = New-SaRecord -Id (New-SaId 0x501) -Project 'iso' -Platform $arm -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
    $XW = New-SaRecord -Id (New-SaId 0x502) -Project 'iso' -Platform $win -CreatedAt (New-SaTime -500) -ExpiresAt (New-SaTime 7000)
    $YA = New-SaRecord -Id (New-SaId 0x503) -Project 'other' -Platform $arm -CreatedAt (New-SaTime -400) -ExpiresAt (New-SaTime 9000)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($XA, $XW, $YA) -Project 'iso'
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: The choice is among the project's leases on the platform alone: a later-expiring lease of another platform or of another project is not chosen (plant nn3-unlisted-is-001) (no plant of the table makes the choice ignore the platform, and pl06 changes the name alone, which the arm64 name here does not use)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'iso' -Platform $arm -LeaseId $XA.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: A write for one project and platform makes no other stable alias: only agentspace-project.<project> is in agentspace.d beside the lease aliases (plant pl07-arm64-name)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaListingProblems -Lab $lab2 -LeaseAliases @([string]$XA.ssh.host_alias, [string]$XW.ssh.host_alias, [string]$YA.ssh.host_alias) -StableNames @('agentspace-project.iso')
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $trigW = Initialize-SaSeed -Lab $lab2 -Records @($XA, $XW, $YA) -Project 'iso' -Platform $win
    $run = Invoke-SaTrigger $lab2 $trigW
    Test-Cc "$sec`: The windows/amd64 stable alias is agentspace-project.<project>.windows-amd64, a copy of the windows/amd64 lease, whichever other leases expire later (plant pl06-platform)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'iso' -Platform $win -LeaseId $XW.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S6: a stored ready record with no driver is the v0 default driver's, and counts.
    $ND = New-SaRecord -Id (New-SaId 0x601) -Project 'nodrv' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 7000) -NoDriver
    $WD = New-SaRecord -Id (New-SaId 0x602) -Project 'nodrv' -CreatedAt (New-SaTime -500) -ExpiresAt (New-SaTime 3600)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($ND, $WD) -Project 'nodrv'
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: A lease stored ready with no driver counts as a lease of the EC2 driver, and is chosen when it expires last (plant nn3-unlisted-is-001) (S-DRIVER has no plant of its own)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'nodrv' -Platform $arm -LeaseId $ND.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S7: line endings and a missing final line feed are kept byte for byte.
    $CR = New-SaRecord -Id (New-SaId 0x701) -Project 'crlf' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
    $trig = Initialize-SaSeed -Lab $lab2 -Records @($CR) -Project 'crlf'
    Write-SaLeaseAlias -Lab $lab2 -Record $CR -Text (Get-SaLeaseAliasText -Record $CR -Rest "  User ubuntu`r`n  ProxyCommand seeded-proxy $($CR.ssh.host_alias)`r`n`t# a tab, and no final line ending")
    $run = Invoke-SaTrigger $lab2 $trig
    Test-Cc "$sec`: Every byte after the second line is kept: CR LF line endings, a tab and a missing final line feed (plant pl14-copy)" {
      if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
      $q = Get-SaCopyProblems -Lab $lab2 -Project 'crlf' -Platform $arm -LeaseId $CR.id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # S8: the lease's alias file cannot be copied: the stable alias stays as it was, and the command says so.
    $stalePrev = (Get-SaMarkLine -Project 'cp' -Platform $arm) + "`nHost agentspace-project.cp`n  User earlier`n"
    $copyCases = @(
      @{ Name = 'is missing'; Mutate = { param($lab, $rec) } ; NoAlias = $true },
      @{ Name = 'does not have the Host line second'; Mutate = { param($lab, $rec) Write-SaLeaseAlias -Lab $lab -Record $rec -Text "# agentspace lease $($rec['id']); seeded`n  User ubuntu`nHost $($rec['ssh']['host_alias'])`n" }; NoAlias = $false },
      @{ Name = 'has another lease''s owner mark'; Mutate = { param($lab, $rec) Write-SaLeaseAlias -Lab $lab -Record $rec -Text "# agentspace lease $(New-SaId 0x888); seeded`nHost $($rec['ssh']['host_alias'])`n  User ubuntu`n" }; NoAlias = $false })
    foreach ($cc in $copyCases) {
      $CP = New-SaRecord -Id (New-SaId 0x801) -Project 'cp' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
      $trig = Initialize-SaSeed -Lab $lab2 -Records @($CP) -Project 'cp' -NoAliasFor $(if ($cc.NoAlias) { @($CP['id']) } else { @() })
      & $cc.Mutate $lab2 $CP
      $cpPath = Get-SaStablePath -Lab $lab2 -Project 'cp' -Platform $arm
      Write-SaFile -Lab $lab2 -Path $cpPath -Bytes $utf8.GetBytes($stalePrev)
      $run = Invoke-SaTrigger $lab2 $trig
      Test-Cc "$sec`: When the alias file of the lease it would point at $($cc.Name), the release still exits 0 with the released lease and prints exactly the warning line with the copy reason (plants pl11-fails-command, pl12-no-warning)" {
        $q = Get-SaStdoutProblems -Run $run -State 'released'
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        if ($utf8.GetString($run.StderrBytes) -cne (Get-SaWarning -Sub release -Project 'cp' -Platform $arm -Why $script:SaWhyCopy)) { return 'Stderr is not the one warning line.' }
        $true
      }
      Test-Cc "$sec`: When the alias file of the lease it would point at $($cc.Name), the stable alias stays as it was, byte for byte (no plant: state.md, a failed write changes nothing)" {
        if (-not (Test-SaBytesEqual (Get-SaBytes $cpPath) $utf8.GetBytes($stalePrev))) { return 'The stable alias changed or is gone.' }
        $true
      }
    }

    # S9: a file at its place that is not this stable alias's, by its first line.
    $foreignCases = @(
      @{ Name = 'another project''s stable alias mark'; Text = "$(Get-SaMarkLine -Project 'someoneelse' -Platform $arm)`nHost x`n" },
      @{ Name = 'the same project''s stable alias mark for another platform'; Text = "$(Get-SaMarkLine -Project 'fg' -Platform $win)`nHost x`n" },
      @{ Name = 'a lease''s owner mark'; Text = "# agentspace lease $(New-SaId 0x999); a lease's file`nHost x`n" },
      @{ Name = 'a host''s owner mark'; Text = "# agentspace host fg; a host's file`nHost x`n" },
      @{ Name = 'no owner mark'; Text = "Host agentspace-project.fg`n  User me`n" })
    foreach ($fc in $foreignCases) {
      $FG = New-SaRecord -Id (New-SaId 0x901) -Project 'fg' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
      $trig = Initialize-SaSeed -Lab $lab2 -Records @($FG) -Project 'fg'
      $fgPath = Get-SaStablePath -Lab $lab2 -Project 'fg' -Platform $arm
      $fgBytes = $utf8.GetBytes($fc.Text)
      Write-SaFile -Lab $lab2 -Path $fgPath -Bytes $fgBytes
      $run = Invoke-SaTrigger $lab2 $trig
      Test-Cc "$sec`: A file at the stable alias's place whose first line is $($fc.Name) fails the write: the release still exits 0 and prints exactly the warning line with the foreign-file reason (plants pl11-fails-command, pl12-no-warning)" {
        $q = Get-SaStdoutProblems -Run $run -State 'released'
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        if ($utf8.GetString($run.StderrBytes) -cne (Get-SaWarning -Sub release -Project 'fg' -Platform $arm -Why $script:SaWhyForeign)) { return 'Stderr is not the one warning line.' }
        $true
      }
      Test-Cc "$sec`: A file at the stable alias's place whose first line is $($fc.Name) is left as it was, byte for byte (no plant: state.md, step 2 of a write)" {
        if (-not (Test-SaBytesEqual (Get-SaBytes $fgPath) $fgBytes)) { return 'The file changed or is gone.' }
        $true
      }
    }

    # S10: a file where <ssh folder> or agentspace.d has to be, and no lease ready to point at (P12, "whether or not a lease was
    # chosen"). No lease command reaches the stable alias's write in this shape: a release of a released record fails first, at
    # its own step 1 (state.md, "Release, and what it leaves": "So does a file where `<ssh folder>` or its `agentspace.d` has to
    # be: it is never read as a missing alias file, and `release` fails with `internal` and deletes nothing"). That is asserted.
    foreach ($shape in @(
        @{ Where = 'agentspace.d'; InSsh = $true },
        @{ Where = '<ssh folder>'; InSsh = $false })) {
      $trig = Initialize-SaSeed -Lab $lab2 -Records @() -Project 'fil'
      $nlEnv = @{}
      if ($shape.InSsh) { $nlAt = Get-SaAliasDir $lab2 }
      else { $nlAt = Join-Path $lab2.Root 'ssh-is-a-file'; $nlEnv['AGENTSPACE_SSH_DIR'] = $nlAt }
      Write-SaFile -Lab $lab2 -Path $nlAt -Bytes $filFile
      $nlState = Get-CcStateCanonical $lab2
      $nlBefore = @(Get-CcFileNames $lab2.Root) + @(Get-SaTreeNames $lab2.SshDir)
      $run = Invoke-SaLease $lab2 @('release', $trig) $nlEnv
      Test-Cc "$sec`: With a file where $($shape.Where) has to be and no lease ready, a release of a released lease fails with internal, as its own step 1 says, so the stable alias's write is not reached (no plant: state.md, Release step 1; it also passes on a build with no stable alias)" {
        if (-not (Test-CcFailure $run 1 'internal')) { return "Not the expected failure: $(Format-CcRun $run)" }
        $true
      }
      Test-Cc "$sec`: With a file where $($shape.Where) has to be and no lease ready, that file, the record and every other file are left as they were by the failed release (no plant: state.md, Release step 1; it also passes on a build with no stable alias)" {
        if (-not (Test-Path -LiteralPath $nlAt -PathType Leaf) -or -not (Test-SaBytesEqual (Get-SaBytes $nlAt) $filFile)) { return 'The file changed or is gone.' }
        if ((Get-CcStateCanonical $lab2) -cne $nlState) { return 'The lease state file changed.' }
        $after = @(Get-CcFileNames $lab2.Root) + @(Get-SaTreeNames $lab2.SshDir)
        if (($after -join '|') -cne ($nlBefore -join '|')) { return 'The files under the throwaway home changed.' }
        $true
      }
    }
    # ---- The new name, host-<nnn>.<project>.project.agentspace (D194) ------------------------------------------------
    # A third home. Its project list is written once the case for a home with none is done. 'num' is listed with no
    # platforms, 'two' with linux/arm64 then windows/amd64, 'wino' with windows/amd64 alone, 'bad' with linux/amd64 then
    # linux/arm64, and 'nol' and 'unl' are in no list.
    $lab3 = New-ConformanceHome
    [void](Enable-ConformanceQuietSsh -ConformanceHome $lab3)
    Set-SaHosts -Lab $lab3 -Records @(
      (New-LpHostRecord -Project 'nol' -InstanceType 'm9g.xlarge'), (New-LpHostRecord -Project 'unl' -InstanceType 'm9g.xlarge'),
      (New-LpHostRecord -Project 'num' -InstanceType 'm9g.xlarge'), (New-LpHostRecord -Project 'two' -InstanceType 'm9g.xlarge'),
      (New-LpHostRecord -Project 'two' -Platform $win -InstanceType $script:LpPlatform[$win].Type[$script:LpPlatform[$win].Named]),
      (New-LpHostRecord -Project 'wino' -InstanceType 'm9g.xlarge'),
      (New-LpHostRecord -Project 'wino' -Platform $win -InstanceType $script:LpPlatform[$win].Type[$script:LpPlatform[$win].Named]),
      (New-LpHostRecord -Project 'bad' -InstanceType 'm9g.xlarge'))
    foreach ($hold in @(@('nol', $arm), @('unl', $arm), @('num', $arm), @('two', $arm), @('two', $win), @('wino', $arm), @('wino', $win), @('bad', $arm))) {
      [void](Add-ConformanceHolderLease -ConformanceHome $lab3 -Project $hold[0] -Platform $hold[1])
    }
    $listPath = Get-PvProjectsPath $lab3

    # No project list at all.
    $m1 = New-SaReady $lab3 'nol' $arm '60m'
    Test-Cc "$sec`: With no projects.json, a ready create writes the connection and file names on the Host line, every other byte as the lease's alias file has it (plant nn3-unlisted-is-001)" {
      if (Test-Path -LiteralPath $listPath) { return 'Setup: there is a projects.json.' }
      if (-not $m1.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'nol' -Platform $arm -LeaseId $m1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    $listed = @(
      (New-LpProjectEntry -Name 'num'),
      (New-LpProjectEntry -Name 'two' -Platforms @(@{ platform = $arm; approved = '2026-11-20' }, @{ platform = $win; approved = '2026-11-26' })),
      (New-LpProjectEntry -Name 'wino' -Platforms @(@{ platform = $win; approved = '2026-11-26' })),
      (New-LpProjectEntry -Name 'bad' -Platforms @(@{ platform = 'linux/amd64'; approved = '2026-11-26' }, @{ platform = $arm; approved = '2026-11-20' })))
    Set-LpProjects -Lab $lab3 -Entries $listed
    Reset-CcSshDir $lab3
    $u1 = New-SaReady $lab3 'unl' $arm '60m'
    Test-Cc "$sec`: A project that the list does not name has no number: its Host line is the connection and file names, though it has a host and a lease (plant nn3-unlisted-is-001)" {
      if (-not $u1.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'unl' -Platform $arm -LeaseId $u1.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # A listed project with no `platforms`: linux/arm64 alone, so 001.
    Reset-CcSshDir $lab3
    $numPath = Get-SaStablePath -Lab $lab3 -Project 'num' -Platform $arm
    $n1 = New-SaReady $lab3 'num' $arm '60m'
    Test-Cc "$sec`: For a listed project with no platforms, a ready create writes Host <project>-architect.<project>.project.agentspace host-001.<project>.project.agentspace agentspace-project.<project>, every other byte as the lease's alias file has it (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $n1.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'num' -Platform $arm -LeaseId $n1.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $n2 = New-SaReady $lab3 'num' $arm '120m'
    $n1r = if ($n1.Ok) { Invoke-SaLease $lab3 @('renew', $n1.Id, '--ttl', '240m') } else { $null }
    Test-Cc "$sec`: A renew that moves the stable alias to the renewed lease keeps host-001 and the stable name (plants pl03-renew, nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $n2.Ok -or $null -eq $n1r -or -not (Test-CcSuccess $n1r)) { return 'Setup: the second lease or the renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'num' -Platform $arm -LeaseId $n1.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $n1rel = if ($n1.Ok) { Invoke-SaLease $lab3 @('release', $n1.Id) } else { $null }
    Test-Cc "$sec`: A release of the lease the stable alias points at repoints it to the other ready lease, keeping host-001 and the stable name (plants pl04-repoint, nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $n2.Ok -or $null -eq $n1rel -or -not (Test-CcSuccess $n1rel)) { return 'Setup: the second lease or the release did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'num' -Platform $arm -LeaseId $n2.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: ssh -G reads the connection, numbered and file names alike: the same user, identity file, HostKeyAlias, ProxyCommand and two RemoteForward lines, the lease's own (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $n2.Ok -or -not (Test-Path -LiteralPath $numPath -PathType Leaf)) { return 'There is no stable alias to read.' }
      $key = (Join-Path (Get-CcLeaseDir $lab3 $n2.Id) 'id_ed25519').Replace('\', '/').Replace('%', '%%')
      $byNew = Get-SaSshGLines $numPath 'num-architect.num.project.agentspace'
      $byNumber = Get-SaSshGLines $numPath (Get-SaNumberedName -Project 'num' -Number 1)
      $byOld = Get-SaSshGLines $numPath 'agentspace-project.num'
      foreach ($side in @(@{ Name = 'new name'; Lines = $byNew }, @{ Name = 'number'; Lines = $byNumber }, @{ Name = 'stable name'; Lines = $byOld })) {
        $lines = @($side.Lines)
        if (@($lines -cmatch "\Auser $([regex]::Escape([string]$n2.Doc['ssh']['user']))\s*\z").Count -ne 1) { return "By the $($side.Name), the user is not the lease's." }
        if (@($lines -imatch "\Aidentityfile .*$([regex]::Escape($key))\s*\z").Count -ne 1) { return "By the $($side.Name), the identity file is not the lease's key." }
        if (@($lines -cmatch '\Ahostkeyalias agentspace-host\.num\s*\z').Count -ne 1) { return "By the $($side.Name), the HostKeyAlias is not the host's." }
        if (@($lines -cmatch "\Aproxycommand .+ $([regex]::Escape($n2.Alias))\s*\z").Count -ne 1) { return "By the $($side.Name), the ProxyCommand does not end with the lease's own alias." }
        if (@($lines -cmatch '\Aremoteforward ').Count -ne 2) { return "By the $($side.Name), there are not two RemoteForward lines." }
      }
      if ((@($byNew) -join "`n") -cne (@($byNumber) -join "`n")) { return 'The numbered name differs.' }
      if ((@($byNew) -join "`n") -cne (@($byOld) -join "`n")) { return 'The two names do not give the same lines.' }
      $true
    }

    # A file in the form an earlier build wrote, the stable name alone, written by hand in place of the current one.
    $oldSetup = $false
    if ($n2.Ok) {
      $src = Get-SaLeaseAliasBytes -Lab $lab3 -Record (Get-CcRecord $lab3 $n2.Id)
      if ($null -ne $src) {
        $oldBytes = [byte[]]($utf8.GetBytes((Get-SaMarkLine -Project 'num' -Platform $arm) + "`n" + 'Host agentspace-project.num' + "`n") + (Split-SaBytes $src).Rest)
        Write-SaFile -Lab $lab3 -Path $numPath -Bytes $oldBytes
        $oldSetup = Test-SaBytesEqual (Get-SaBytes $numPath) $oldBytes
      }
    }
    $n2r = if ($n2.Ok) { Invoke-SaLease $lab3 @('renew', $n2.Id) } else { $null }
    Test-Cc "$sec`: A stable alias in the earlier form, the stable name alone, is written in the new form by the next renew (plants pl03-renew, nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $oldSetup) { return 'Setup: the earlier form was not written.' }
      if ($null -eq $n2r -or -not (Test-CcSuccess $n2r)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'num' -Platform $arm -LeaseId $n2.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: After that renew, agentspace.d holds the lease's alias file and the one stable alias under its unchanged file name, and no temporary file is left (no plant: the file keeps its name, and no plant of the table adds a file)" {
      if (-not $oldSetup -or $null -eq $n2r -or -not (Test-CcSuccess $n2r)) { return 'Setup: the earlier form or the renew is missing.' }
      $q = Get-SaListingProblems -Lab $lab3 -LeaseAliases @($n2.Alias) -StableNames @('agentspace-project.num')
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ((Get-SaTempFiles $lab3).Count -gt 0) { return 'A temporary file is left.' }
      $true
    }

    # A failed write of a listed project's stable alias: the warning names the file, as before.
    $numPerson = $utf8.GetBytes("# my own alias for this project`nHost agentspace-project.num`n  User me`n")
    Write-SaFile -Lab $lab3 -Path $numPath -Bytes $numPerson
    $nw = if ($n2.Ok) { Invoke-SaLease $lab3 @('renew', $n2.Id) } else { $null }
    Test-Cc "$sec`: A failed write for a listed project warns of agentspace-project.<project>, the file a person has to move, and leaves that file as it was (plants pl11-fails-command, pl12-no-warning)" {
      if ($null -eq $nw) { return 'There was no lease.' }
      $q = Get-SaStdoutProblems -Run $nw -State 'ready'
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      if ($utf8.GetString($nw.StderrBytes) -cne (Get-SaWarning -Sub renew -Project 'num' -Platform $arm -Why $script:SaWhyForeign)) { return 'Stderr is not the one warning line.' }
      if (-not (Test-SaBytesEqual (Get-SaBytes $numPath) $numPerson)) { return 'The person''s file changed or is gone.' }
      $true
    }

    # Two platforms in the list's order.
    Reset-CcSshDir $lab3
    $t1 = New-SaReady $lab3 'two' $arm '60m'
    $t2 = New-SaReady $lab3 'two' $win '60m'
    Test-Cc "$sec`: Of a list of linux/arm64 then windows/amd64, the linux/arm64 stable alias has host-001 (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not ($t1.Ok -and $t2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'two' -Platform $arm -LeaseId $t1.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: Of a list of linux/arm64 then windows/amd64, the windows/amd64 stable alias, its own file, has host-002 before its stable name (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not ($t1.Ok -and $t2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'two' -Platform $win -LeaseId $t2.Id -Number 2
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # A list that leaves linux/arm64 out.
    Reset-CcSshDir $lab3
    $w1 = New-SaReady $lab3 'wino' $win '60m'
    $w2 = New-SaReady $lab3 'wino' $arm '60m'
    Test-Cc "$sec`: Of a list of windows/amd64 alone, windows/amd64 is the first and has host-001 (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not $w1.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'wino' -Platform $win -LeaseId $w1.Id -Number 1
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Test-Cc "$sec`: A ready linux/arm64 lease of a project whose list leaves linux/arm64 out has no number: the connection and file names (plant nn3-unlisted-is-001)" {
      if (-not $w2.Ok) { return 'The lease was not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'wino' -Platform $arm -LeaseId $w2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # A list that cannot be used: the number the file carries is kept. 'bad' is second in its list, so its number, 002,
    # differs from the one a default would give.
    Reset-CcSshDir $lab3
    $b1 = New-SaReady $lab3 'bad' $arm '60m'
    $b2 = New-SaReady $lab3 'bad' $arm '120m'
    Test-Cc "$sec`: A platform listed second has host-002, linux/arm64 included (plants nn1-no-new-name, nn2-number-from-zero, nn5-old-name-dropped)" {
      if (-not ($b1.Ok -and $b2.Ok)) { return 'The leases were not made.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $b2.Id -Number 2
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # Version 1 makes the list not valid (state.md, "The project list"). Read leniently it would give 001.
    $notValid = '{"version":1,"projects":[{"name":"bad","approved":"2026-11-20"}]}' + "`n"
    $notValidProven = -not (Test-ConformanceSchema -Json $notValid.TrimEnd("`n") -Schema 'state/projects.state.schema.json')
    Write-PvText -Lab $lab3 -Path $listPath -Text $notValid
    $br = if ($b1.Ok) { Invoke-SaLease $lab3 @('renew', $b1.Id, '--ttl', '240m') } else { $null }
    Test-Cc "$sec`: With a projects.json that is not valid, a renew exits 0 with nothing on stderr and keeps the number its own file carries (plants pl03-renew, nn1-no-new-name, nn2-number-from-zero, nn4-unreadable-drops, nn5-old-name-dropped)" {
      if (-not $notValidProven) { return 'Setup: the list written validates against its schema.' }
      if (-not $b2.Ok -or $null -eq $br) { return 'The leases were not made.' }
      if (-not (Test-CcSuccess $br)) { return "The renew gave $(Format-CcRun $br)" }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $b1.Id -Number 2
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    $brel = if ($b1.Ok) { Invoke-SaLease $lab3 @('release', $b1.Id) } else { $null }
    Test-Cc "$sec`: With a projects.json that is not valid, a release that repoints the stable alias exits 0 with nothing on stderr and keeps the number (plants pl04-repoint, nn1-no-new-name, nn2-number-from-zero, nn4-unreadable-drops, nn5-old-name-dropped)" {
      if (-not $notValidProven) { return 'Setup: the list written validates against its schema.' }
      if (-not $b2.Ok -or $null -eq $brel) { return 'The leases were not made.' }
      if (-not (Test-CcSuccess $brel)) { return "The release gave $(Format-CcRun $brel)" }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $b2.Id -Number 2
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    # A list that cannot be read: a valid one, which would give 001, held open by this check with no sharing.
    Set-LpProjects -Lab $lab3 -Entries @((New-LpProjectEntry -Name 'bad'))
    $bl = $null
    if ($b2.Ok) {
      $held = [IO.File]::Open((Assert-ConformancePath -ConformanceHome $lab3 -Path $listPath), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
      try { $bl = Invoke-SaLease $lab3 @('renew', $b2.Id) } finally { $held.Dispose() }
    }
    Test-Cc "$sec`: With a projects.json that cannot be read, a renew exits 0 with nothing on stderr and keeps the number its own file carries (plants nn1-no-new-name, nn2-number-from-zero, nn4-unreadable-drops, nn5-old-name-dropped)" {
      if ($null -eq $bl) { return 'There was no lease.' }
      if (-not (Test-CcSuccess $bl)) { return "The renew gave $(Format-CcRun $bl)" }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $b2.Id -Number 2
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }
    Write-PvText -Lab $lab3 -Path $listPath -Text $notValid
    $badPath = Get-SaStablePath -Lab $lab3 -Project 'bad' -Platform $arm
    Write-SaFile -Lab $lab3 -Path $badPath -Bytes $utf8.GetBytes((Get-SaMarkLine -Project 'bad' -Platform $arm) + "`n" + (Get-SaHostLine -Project 'bad' -Platform $arm) + "`n  User earlier`n")
    $bo = if ($b2.Ok) { Invoke-SaLease $lab3 @('renew', $b2.Id) } else { $null }
    Test-Cc "$sec`: With a list that is not valid, a file that carries no number is rewritten with the connection and file names, and no number is made up (plant pl03-renew)" {
      if ($null -eq $bo -or -not (Test-CcSuccess $bo)) { return 'The renew did not succeed.' }
      $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $b2.Id
      if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
      $true
    }

    # The number is read only from a Host line of exactly the writer's form, in a file with this alias's owner mark.
    # Each file is written by hand, the list is not valid, and a release of a released record writes the stable alias.
    $exact = 'plants nn1-no-new-name, nn4-unreadable-drops, nn5-old-name-dropped'
    $loose = 'plant nn6-loose-number'
    $forms = @(
      @{ Name = 'host-012 in the writer''s form keeps 12'; Number = 12; Tags = $exact; Line = 'Host host-012.bad.project.agentspace agentspace-project.bad' },
      @{ Name = 'host-1000 in the writer''s form keeps 1000'; Number = 1000; Tags = $exact; Line = 'Host host-1000.bad.project.agentspace agentspace-project.bad' },
      @{ Name = 'host-7, not padded, gives no number'; Number = 0; Tags = $loose; Line = 'Host host-7.bad.project.agentspace agentspace-project.bad' },
      @{ Name = 'host-0007, padded too far, gives no number'; Number = 0; Tags = $loose; Line = 'Host host-0007.bad.project.agentspace agentspace-project.bad' },
      @{ Name = 'the new name alone gives no number'; Number = 0; Tags = 'plants nn5-old-name-dropped, nn6-loose-number'; Line = 'Host host-007.bad.project.agentspace' },
      @{ Name = 'the two names swapped give no number'; Number = 0; Tags = $loose; Line = 'Host agentspace-project.bad host-007.bad.project.agentspace' },
      @{ Name = 'another project''s new name gives no number'; Number = 0; Tags = $loose; Line = 'Host host-007.other.project.agentspace agentspace-project.bad' },
      @{ Name = 'two spaces between the names give no number'; Number = 0; Tags = $loose; Line = 'Host host-007.bad.project.agentspace  agentspace-project.bad' },
      @{ Name = 'a trailing space gives no number'; Number = 0; Tags = $loose; Line = 'Host host-007.bad.project.agentspace agentspace-project.bad ' },
      @{ Name = 'a CR before the LF gives no number'; Number = 0; Tags = $loose; Line = "Host host-007.bad.project.agentspace agentspace-project.bad`r" })
    foreach ($form in $forms) {
      $fr = New-SaRecord -Id (New-SaId 0xa01) -Project 'bad' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
      $trig = Initialize-SaSeed -Lab $lab3 -Records @($fr) -Project 'bad'
      Write-SaFile -Lab $lab3 -Path $badPath -Bytes $utf8.GetBytes((Get-SaMarkLine -Project 'bad' -Platform $arm) + "`n" + $form.Line + "`n  User earlier`n")
      $run = Invoke-SaTrigger $lab3 $trig
      Test-Cc "$sec`: With a list that is not valid, a Host line with $($form.Name) ($($form.Tags))" {
        if (-not $notValidProven) { return 'Setup: the list written validates against its schema.' }
        if (-not (Test-CcSuccess $run)) { return "The release gave $(Format-CcRun $run)" }
        $q = Get-SaCopyProblems -Lab $lab3 -Project 'bad' -Platform $arm -LeaseId $fr.id -Number $form.Number
        if ($q.Count -gt 0) { return ($q -join '; ') + '.' }
        $true
      }
    }

    # One connection by each name, last, since its seeded records replace the lease state file. The seeded lease's
    # ProxyCommand is a batch file of this case's own, run as the alias files run a .cmd program; it appends its
    # argument to a file, writes nothing to stdout and exits.
    Set-LpProjects -Lab $lab3 -Entries $listed
    $cn = New-SaRecord -Id (New-SaId 0xb01) -Project 'num' -CreatedAt (New-SaTime -600) -ExpiresAt (New-SaTime 3600)
    $trig = Initialize-SaSeed -Lab $lab3 -Records @($cn) -Project 'num'
    $cnAlias = [string]$cn['ssh']['host_alias']
    $proxyDir = Join-Path $lab3.Root 'proxy'
    $standin = Join-Path $proxyDir 'standin.cmd'
    $starts = Join-Path $proxyDir 'proxy-starts.txt'
    # The redirection comes first, so that an alias that ends in a digit is not read as a handle number.
    Write-SaFile -Lab $lab3 -Path $standin -Bytes $utf8.GetBytes("@echo off`r`n>>`"%~dp0proxy-starts.txt`" echo %1`r`n")
    $noKey = (Join-Path $proxyDir 'no-key').Replace('\', '/')
    $knownHosts = (Join-Path $proxyDir 'known_hosts').Replace('\', '/')
    $rest = "  User ubuntu`n  IdentityFile `"$noKey`"`n  IdentitiesOnly yes`n  UserKnownHostsFile `"$knownHosts`"`n  StrictHostKeyChecking yes`n  ProxyCommand $(Join-Path $env:SystemRoot 'System32\cmd.exe') /d /c `"$standin`" $cnAlias`n"
    Write-SaLeaseAlias -Lab $lab3 -Record $cn -Text (Get-SaLeaseAliasText -Record $cn -Rest $rest)
    $cnRun = Invoke-SaTrigger $lab3 $trig
    $cnPath = Get-SaStablePath -Lab $lab3 -Project 'num' -Platform $arm
    $cnSetup = [bool]((Test-CcSuccess $cnRun) -and (Test-Path -LiteralPath $cnPath -PathType Leaf))
    $byNewRun = if ($cnSetup) { Invoke-SaSsh -Lab $lab3 -Config $cnPath -Name (Get-SaNumberedName -Project 'num' -Number 1) -Starts $starts } else { $null }
    Test-Cc "$sec`: The real ssh client, given only the stable alias, run by the numbered name host-001.<project>.project.agentspace starts the ProxyCommand once, with the lease's own alias (plants nn1-no-new-name, nn2-number-from-zero)" {
      if ($null -eq $byNewRun) { return 'Setup: the release did not write the stable alias.' }
      Get-SaSshVerdict $byNewRun $cnAlias
    }
    $byOldRun = if ($cnSetup) { Invoke-SaSsh -Lab $lab3 -Config $cnPath -Name 'agentspace-project.num' -Starts $starts } else { $null }
    Test-Cc "$sec`: The real ssh client, given only the stable alias, run by the stable name agentspace-project.<project> starts the ProxyCommand once, with the lease's own alias (plant nn5-old-name-dropped)" {
      if ($null -eq $byOldRun) { return 'Setup: the release did not write the stable alias.' }
      Get-SaSshVerdict $byOldRun $cnAlias
    }
  }
}
catch {
  Write-ConformanceResult -Name 'No unexpected error in test-stable-alias-lease-commands' -Status FAIL -Reason ("It threw: " + ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '\s+', ' ') + " at line $($_.InvocationInfo.ScriptLineNumber)")
}
finally {
  if ($lab3) { Remove-ConformanceHome -ConformanceHome $lab3 }
  if ($lab2) { Remove-ConformanceHome -ConformanceHome $lab2 }
  if ($lab) { Remove-ConformanceHome -ConformanceHome $lab }
}
Exit-ConformanceRun
