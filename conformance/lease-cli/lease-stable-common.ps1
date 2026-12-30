#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Helpers for the conformance checks of a project's stable alias (E1.0-T00-S02, card #0284; D118;
# docs/state.md, "A project's stable alias"). A check dot-sources harness.ps1 and lease-check-support.ps1
# first, and this file after them. Every function here is prefixed Sa, and none is named like a PowerShell
# alias.
#
# - Every expectation below is taken from docs/state.md, "A project's stable alias", never from a build:
#   the name, the owner mark of the architect's rulings P1 and S-MARK, the choice of the lease it copies
#   (D118; S-TIE, S-EXPIRED, S-DRIVER) and the bytes (a copy of that lease's alias file with its first two
#   lines replaced). From D259 the Host line starts with the connection name.
#   Original hosts keep their number when known. The file name comes last.
# - It starts no program and writes nothing. Where a check writes a file, the check calls
#   Assert-ConformancePath at the call.
# - A reader never quotes a file's bytes in a problem: a problem names the rule it saw broken.
# - The checker functions are proven on planted values by test-stable-alias-lease-commands.ps1 (its
#   "The checker" cases), before any pass of a real run is believed.

# The fixed words of the owner mark's comment (S-MARK), and the shapes a project and a platform take.
$script:SaMarkComment = "written by agentspace; it follows the project's ready lease that expires last, and MUST NOT be edited"
$script:SaProjectShape = '[a-z0-9](?:[a-z0-9-]{0,30}[a-z0-9])?'
$script:SaPlatformShape = '[a-z0-9]+/[a-z0-9]+'
$script:SaStablePrefix = 'agentspace-project.'

# A lease without a hostname names the original host on its platform (D259 H5).
function Get-SaOriginalHost([string]$Platform) {
  switch ($Platform) {
    'linux/amd64' { return 'architect-amd64' }
    'windows/amd64' { return 'gpu-desktop' }
    default { return 'architect' }
  }
}

# The stable alias's name, which is its file's name and the last name of its Host line:
# agentspace-project.<project> for linux/arm64, and agentspace-project.<project>.<os>-<arch> for any other platform
# (state.md, "A project's stable alias").
function Get-SaStableName {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [string]$Hostname = '')
  if ($Hostname -and $Hostname -cne (Get-SaOriginalHost $Platform)) { return "agentspace-project.$Project.$($Platform -replace '/', '-').$Hostname" }
  if ($Platform -ceq 'linux/arm64') { return "agentspace-project.$Project" }
  return "agentspace-project.$Project.$($Platform -replace '/', '-')"
}

# The numbered name (D194): host-<nnn>.<project>.project.agentspace, <nnn> the platform's place in the project's entry of
# the project list, from 1, in at least three digits, zero padded. A file of this alias is not named by it.
function Get-SaNumberedName {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][ValidateRange(1, 99999)][int]$Number)
  return ('host-{0:D3}.{1}.project.agentspace' -f $Number, $Project)
}

# The original hosts of these cases keep their numbered names when known (D259 H4 to H6).
function Get-SaHostLine {
  param(
    [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform,
    [ValidateRange(0, 99999)][int]$Number = 0, [string]$Hostname = ''
  )
  $stable = Get-SaStableName -Project $Project -Platform $Platform -Hostname $Hostname
  $original = Get-SaOriginalHost $Platform
  if (-not $Hostname) { $Hostname = $original }
  $names = @("Host", "$Project-$Hostname.$Project.project.agentspace")
  if ($Hostname -ceq $original -and $Number -gt 0) { $names += Get-SaNumberedName -Project $Project -Number $Number }
  return ($names + $stable) -join ' '
}

# The owner mark, exactly (P1, S-MARK): the platform as the record stores it, with its slash, for every platform.
function Get-SaMarkLine {
  param([Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [string]$Hostname = '')
  $owner = $Project
  if ($Hostname -and $Hostname -cne (Get-SaOriginalHost $Platform)) { $owner += ".$($Platform -replace '/', '-').$Hostname" }
  return "# agentspace project alias $owner $Platform; $($script:SaMarkComment)"
}

# The project and the platform an owner mark names, by shape, or $null when the line is not one.
function Get-SaMarkNames {
  param([AllowNull()][string]$Line)
  $m = [regex]::Match($Line, "\A# agentspace project alias ($($script:SaProjectShape))(?:\.([a-z0-9]+-[a-z0-9]+)\.([a-z0-9][a-z0-9-]{1,28}[a-z0-9]))? ($($script:SaPlatformShape)); (.+)\z")
  if (-not $m.Success) { return $null }
  if ($m.Groups[5].Value -cne $script:SaMarkComment) { return $null }
  $platform = $m.Groups[4].Value
  $hostname = $m.Groups[3].Value
  if ($hostname) {
    if ($hostname.Contains('--') -or $hostname -ceq (Get-SaOriginalHost $platform) -or $m.Groups[2].Value -cne ($platform -replace '/', '-')) { return $null }
  } else { $hostname = Get-SaOriginalHost $platform }
  return [pscustomobject]@{ Project = $m.Groups[1].Value; Platform = $platform; Hostname = $hostname }
}

# True when the line is the owner mark of the project's stable alias on the platform, matched by its shape.
function Test-SaMarkLine {
  param([AllowNull()][string]$Line, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [string]$Hostname = '')
  if (-not $Hostname) { $Hostname = Get-SaOriginalHost $Platform }
  $n = Get-SaMarkNames $Line
  return ($null -ne $n -and $n.Project -ceq $Project -and $n.Platform -ceq $Platform -and $n.Hostname -ceq $Hostname)
}

function Get-SaAliasDir($Lab) { Join-Path $Lab.SshDir 'agentspace.d' }

# The stable alias's path, checked at the call. The name is built from a project and a platform the check
# itself names.
function Get-SaStablePath {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [string]$Hostname = '')
  $path = Join-Path (Get-SaAliasDir $Lab) (Get-SaStableName -Project $Project -Platform $Platform -Hostname $Hostname)
  [void](Assert-ConformancePath -ConformanceHome $Lab -Path $path)
  return $path
}

# The bytes of a file, or $null when it is not a regular file.
function Get-SaBytes([string]$Path) {
  if (Test-Path -LiteralPath $Path -PathType Leaf) { , [IO.File]::ReadAllBytes($Path) } else { $null }
}

# Splits bytes at their first two line feeds: the first line, the second line (each without its LF, as text) and
# the rest as bytes. Lines is the number of line feeds found, up to 2.
function Split-SaBytes {
  param([Parameter(Mandatory)][AllowEmptyCollection()][byte[]]$Bytes)
  $i1 = [Array]::IndexOf($Bytes, [byte]10)
  $i2 = if ($i1 -ge 0) { [Array]::IndexOf($Bytes, [byte]10, $i1 + 1) } else { -1 }
  $utf8 = [Text.UTF8Encoding]::new($false)
  $lines = 0
  $first = $null; $second = $null; $rest = [byte[]]@()
  if ($i1 -ge 0) { $lines = 1; $first = $utf8.GetString($Bytes, 0, $i1) }
  if ($i2 -ge 0) {
    $lines = 2; $second = $utf8.GetString($Bytes, $i1 + 1, $i2 - $i1 - 1)
    $rest = if ($i2 + 1 -lt $Bytes.Length) { [byte[]]$Bytes[($i2 + 1)..($Bytes.Length - 1)] } else { [byte[]]@() }
  }
  return [pscustomobject]@{ Lines = $lines; First = $first; Second = $second; Rest = $rest }
}

function Test-SaBytesEqual([byte[]]$A, [byte[]]$B) {
  if ($null -eq $A -or $null -eq $B) { return ($null -eq $A -and $null -eq $B) }
  return [Linq.Enumerable]::SequenceEqual($A, $B)
}

# The problems with a stable alias's bytes against the bytes of the lease alias file it copies (state.md, "A
# project's stable alias", "Its bytes, exactly"; D194): its first line is the owner mark, its second line is the
# Host line of Get-SaHostLine for $Number (0, the default, for a platform with no number), compared byte for byte,
# and every byte after the second line is the source's. $Source is the lease's alias file.
# A source that does not have a `Host ` second line is the check's own setup mistake, so it is reported first.
function Get-SaBytesProblems {
  param(
    [Parameter(Mandatory)][byte[]]$Source, [AllowNull()][byte[]]$Actual,
    [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [int]$Number = 0, [string]$Hostname = ''
  )
  $p = [System.Collections.Generic.List[string]]::new()
  $src = Split-SaBytes $Source
  if ($src.Lines -lt 2 -or $src.Second -cnotlike 'Host *') { $p.Add('Setup: the lease alias file to copy does not have a Host line second'); return , $p }
  if ($null -eq $Actual) { $p.Add('There is no stable alias file'); return , $p }
  $act = Split-SaBytes $Actual
  if ($act.Lines -lt 2) { $p.Add('The stable alias has fewer than two lines'); return , $p }
  if ($act.First -cne (Get-SaMarkLine -Project $Project -Platform $Platform -Hostname $Hostname)) { $p.Add('The first line is not the owner mark') }
  if (-not [string]::Equals($act.Second, (Get-SaHostLine -Project $Project -Platform $Platform -Number $Number -Hostname $Hostname), [StringComparison]::Ordinal)) {
    if ($Number -eq 0) { $p.Add('The connection and file names are not the expected pair') }
    else { $p.Add("The second line is not Host, the connection name, the numbered name ($Number) and the file name") }
  }
  if (-not (Test-SaBytesEqual $act.Rest $src.Rest)) { $p.Add('The bytes after the second line are not the lease alias file''s') }
  return , $p
}

# The stored record of a lease by ID, or $null.
function Get-SaRecord {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Id)
  return (Get-CcRecord $Lab $Id)
}

# The alias file of a stored ready record, as bytes ($null when it is missing). The alias is the record's own, and it
# passes through Get-CcAliasPath, which refuses one that does not match the alias pattern.
function Get-SaLeaseAliasBytes {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Record)
  if ($null -eq $Record -or $null -eq $Record['ssh']) { return $null }
  return (Get-SaBytes (Get-CcAliasPath $Lab ([string]$Record['ssh']['host_alias'])))
}

# The ID of the lease the stable alias of a project on a platform MUST point at, from the lease state file as it is now
# (D118; S-TIE, S-EXPIRED, S-DRIVER): of the records of the project and the platform, stored ready, not past their
# expires_at, and of the EC2 driver (or of none, the v0 default), the one with the latest expires_at, then the newest
# created_at, then the greatest ID compared byte by byte. An empty string when there is none.
function Get-SaChosenId {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [DateTime]$Now = [DateTime]::UtcNow, [string]$Hostname = '')
  if (-not $Hostname) { $Hostname = Get-SaOriginalHost $Platform }
  $state = Read-CcState $Lab
  if ($null -eq $state) { return '' }
  $best = $null
  foreach ($r in @($state['leases'])) {
    if ($r['project'] -cne $Project -or $r['state'] -cne 'ready') { continue }
    $plat = if ($r.ContainsKey('platform')) { [string]$r['platform'] } else { 'linux/arm64' }
    if ($plat -cne $Platform) { continue }
    $actualHost = if ($r.ContainsKey('host')) { $r['host'] } else { Get-SaOriginalHost $plat }
    if ($actualHost -cne $Hostname) { continue }
    if ($r.ContainsKey('driver') -and $r['driver'] -cne 'ec2') { continue }
    $exp = ConvertFrom-CcTime ([string]$r['expires_at'])
    if ($exp -le $Now) { continue }
    $crt = ConvertFrom-CcTime ([string]$r['created_at'])
    if ($null -eq $best) { $best = [pscustomobject]@{ Id = [string]$r['id']; Exp = $exp; Crt = $crt }; continue }
    $c = $exp.CompareTo($best.Exp)
    if ($c -eq 0) { $c = $crt.CompareTo($best.Crt) }
    if ($c -eq 0) { $c = [string]::CompareOrdinal([string]$r['id'], $best.Id) }
    if ($c -gt 0) { $best = [pscustomobject]@{ Id = [string]$r['id']; Exp = $exp; Crt = $crt } }
  }
  if ($null -eq $best) { return '' }
  return $best.Id
}

# The problems with the stable alias of a project on a platform, which MUST be a copy of the alias file of the lease
# $LeaseId (by Get-SaBytesProblems, with the platform's number $Number, 0 for none). When $LeaseId is empty, the stable
# alias MUST NOT exist.
function Get-SaCopyProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [string]$LeaseId, [int]$Number = 0, [string]$Hostname = '')
  $path = Get-SaStablePath -Lab $Lab -Project $Project -Platform $Platform -Hostname $Hostname
  $actual = Get-SaBytes $path
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not $LeaseId) {
    if (Test-Path -LiteralPath $path) { $p.Add('There is something at the stable alias''s place, and no lease is left to point at') }
    return , $p
  }
  $rec = Get-SaRecord -Lab $Lab -Id $LeaseId
  if ($null -eq $rec) { $p.Add('Setup: the lease to point at has no record'); return , $p }
  $src = Get-SaLeaseAliasBytes -Lab $Lab -Record $rec
  if ($null -eq $src) { $p.Add('Setup: the lease to point at has no alias file'); return , $p }
  foreach ($x in (Get-SaBytesProblems -Source $src -Actual $actual -Project $Project -Platform $Platform -Number $Number -Hostname $Hostname)) { $p.Add($x) }
  return , $p
}

# --- The listing of agentspace.d, for a check that counts it (P11 b) ---------------------------------------------

# What agentspace.d holds: the names of everything that is not a stable alias by name (Others), and for each name
# that starts agentspace-project. its first line (Stable; $null when it is not a regular file).
function Get-SaDirState {
  param([Parameter(Mandatory)]$Lab)
  $dir = Get-SaAliasDir $Lab
  $others = [System.Collections.Generic.List[string]]::new()
  $stable = @{}
  foreach ($n in (Get-CcFileNames $dir)) {
    if ($n.StartsWith($script:SaStablePrefix, [StringComparison]::Ordinal)) {
      $path = Join-Path $dir $n
      if (Test-Path -LiteralPath $path -PathType Leaf) {
        $b = Get-SaBytes $path
        $stable[$n] = (Split-SaBytes $b).First
      } else { $stable[$n] = $null }
    } else { $others.Add($n) }
  }
  return [pscustomobject]@{ Others = @($others); Stable = $stable }
}

# The problem with a stable alias of that name whose first line is $Line, or $null: the first line MUST be an owner
# mark by shape, and the name MUST be the one that mark's project and platform give.
function Get-SaNameProblem {
  param([Parameter(Mandatory)][string]$Name, [AllowNull()][string]$Line)
  $n = Get-SaMarkNames $Line
  if ($null -eq $n) { return "The file $($script:SaStablePrefix)... has no stable alias owner mark first" }
  if ($Name -cne (Get-SaStableName -Project $n.Project -Platform $n.Platform -Hostname $n.Hostname)) { return 'A stable alias''s name is not the one its owner mark gives' }
  return $null
}

# The problems with the stable names a listing holds, against the names expected: exactly those, each by its owner
# mark. $Expected is an array of names.
function Get-SaStableSetProblems {
  param([Parameter(Mandatory)]$Stable, [AllowEmptyCollection()][string[]]$Expected = @())
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($n in @($Stable.Keys)) {
    if ($Expected -cnotcontains $n) { $p.Add("There is an extra file $($script:SaStablePrefix)... that no ready lease needs") }
    else { $why = Get-SaNameProblem -Name $n -Line $Stable[$n]; if ($why) { $p.Add($why) } }
  }
  foreach ($n in $Expected) { if (-not $Stable.ContainsKey($n)) { $p.Add('A stable alias that a ready lease needs is missing') } }
  return , $p
}

# The problems with a whole listing of agentspace.d: the lease alias files given and the stable aliases given
# (names), and no other file (P11 b). $LeaseAliases are names; $StableNames are stable alias names. $State is a
# listing read earlier by Get-SaDirState, for a check that took its snapshot before it asserts.
function Get-SaListingProblems {
  param([Parameter(Mandatory)]$Lab, [AllowEmptyCollection()][string[]]$LeaseAliases = @(), [AllowEmptyCollection()][string[]]$StableNames = @(), $State)
  $s = if ($null -ne $State) { $State } else { Get-SaDirState $Lab }
  $p = [System.Collections.Generic.List[string]]::new()
  $want = @($LeaseAliases | Sort-Object { $_ } -CaseSensitive)
  $got = @($s.Others | Sort-Object { $_ } -CaseSensitive)
  if (($got -join '|') -cne ($want -join '|')) { $p.Add("agentspace.d holds $($got.Count) files that are not stable aliases, and $($want.Count) lease aliases were expected, or their names differ") }
  foreach ($x in (Get-SaStableSetProblems -Stable $s.Stable -Expected $StableNames)) { $p.Add($x) }
  return , $p
}

# The stable names a snapshot expects after a command (the snapshots of lease-platform-common.ps1 and
# test-unmet-sizes-place.ps1): those it held before, and one for each host of a record the command
# added ready. A record's text is the canonical JSON the snapshot keeps.
function Get-SaSnapshotStableProblems {
  param([Parameter(Mandatory)]$Before, [Parameter(Mandatory)]$After)
  $expected = [System.Collections.Generic.List[string]]::new()
  foreach ($n in @($Before.Stable.Keys)) { $expected.Add($n) }
  foreach ($id in @($After.Records.Keys)) {
    if ($Before.Records.ContainsKey($id)) { continue }
    $r = ConvertFrom-CcJson $After.Records[$id]
    if ($r -isnot [hashtable] -or $r['state'] -cne 'ready') { continue }
    $plat = if ($r.ContainsKey('platform')) { [string]$r['platform'] } else { 'linux/arm64' }
    $name = Get-SaStableName -Project ([string]$r['project']) -Platform $plat -Hostname ([string]$r['host'])
    if ($expected -cnotcontains $name) { $expected.Add($name) }
  }
  return (Get-SaStableSetProblems -Stable $After.Stable -Expected @($expected))
}

# --- The warning a failed write gives on stderr (S-WARN; state.md, "A project's stable alias", "A failed write fails no
# lease command") --------------------------------------------------------------------------------------------------

# The <why> words a file system can make on its own, in agentspace's own words (the table of seven in state.md).
$script:SaWhyCopy = 'the host alias file of the lease it would point at could not be copied'
$script:SaWhyForeign = 'a file at its place is not agentspace''s, so a person has to move it'
$script:SaWhyNotFile = 'something at its place is not a file, so a person has to move it'
# P12 (the architect's ruling for v1.0-T00b): a file where <ssh folder> or agentspace.d has to be fails the write first,
# each with its own reason (state.md, "A write, for one host, in order", step 2, and the table of seven).
$script:SaWhySshFile = 'the OpenSSH client folder is a file, not a folder'
$script:SaWhyDirFile = 'the folder for host aliases is a file, not a folder'

# The one line, exactly, with its one line feed. $Sub is create, renew or release.
function Get-SaWarning {
  param([Parameter(Mandatory)][ValidateSet('create', 'renew', 'release')][string]$Sub, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$Why)
  return "agentspace lease ${Sub}: warning: The stable host alias $(Get-SaStableName -Project $Project -Platform $Platform) could not be updated: $Why. The next create, renew or release of this host's leases updates it.`n"
}

# The parts of a warning line, by its shape (S-WARN): the lease command, the stable name and the reason, or
# $null when the text is not one line of that shape ending in exactly one line feed. A reader of a failed check can then say
# which reason a build gave, without quoting the line.
function Get-SaWarningParts {
  param([AllowNull()][string]$Text)
  $m = [regex]::Match($Text, "\Aagentspace lease (create|renew|release): warning: The stable host alias (agentspace-project\.[^\s:]+) could not be updated: ([^`n]+)\. The next create, renew or release of this host's leases updates it\.`n\z")
  if (-not $m.Success) { return $null }
  return [pscustomobject]@{ Sub = $m.Groups[1].Value; Name = $m.Groups[2].Value; Why = $m.Groups[3].Value }
}

# The problems with the stderr bytes of a lease command that MUST have written exactly the warning of S-WARN, for the
# reason $Why (and nothing else): no problem names the line's bytes.
function Get-SaWarningProblems {
  param([AllowNull()][byte[]]$StderrBytes, [Parameter(Mandatory)][ValidateSet('create', 'renew', 'release')][string]$Sub, [Parameter(Mandatory)][string]$Project, [Parameter(Mandatory)][string]$Platform, [Parameter(Mandatory)][string]$Why)
  $p = [System.Collections.Generic.List[string]]::new()
  $text = if ($null -eq $StderrBytes) { '' } else { [Text.UTF8Encoding]::new($false).GetString($StderrBytes) }
  if ($text.Length -eq 0) { $p.Add('There is no warning on stderr'); return , $p }
  $parts = Get-SaWarningParts $text
  if ($null -eq $parts) { $p.Add('Stderr is not exactly one warning line of the shape of S-WARN, ending in one line feed'); return , $p }
  if ($parts.Sub -cne $Sub) { $p.Add('The warning names another lease command') }
  if ($parts.Name -cne (Get-SaStableName -Project $Project -Platform $Platform)) { $p.Add('The warning names another stable alias') }
  if ($parts.Why -cne $Why) { $p.Add('The warning gives another reason than the one the spec gives for this case') }
  if ($p.Count -eq 0 -and $text -cne (Get-SaWarning -Sub $Sub -Project $Project -Platform $Platform -Why $Why)) { $p.Add('The warning is not the exact line of S-WARN') }
  return , $p
}
