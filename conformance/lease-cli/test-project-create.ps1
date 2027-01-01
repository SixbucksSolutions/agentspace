#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# `agentspace project create` (E1.13-T01-S06, #0510; D191 P1 to P7), from docs/lease-api.md, "Command lines",
# "Output", "Repository", "agentspace project", "agentspace project create" and "Exit codes and errors", with
# docs/state.md, "The project list" and "A project's GitHub token" (D31). It adds a project to the projects that may
# have a host made, has its GitHub token stored, and prints the entry. It makes no host and needs no sign-in.
#
# - It drives the program that AGENTSPACE_CMD names, as a separate process, in a throwaway home. Every case has a
#   home of its own. A run is started by the harness, or, where standard input is held open or two runs overlap, by
#   this file with the harness's own child environment and its tripwires (Start-PcProcess).
# - The run is never at a console here: every run's standard streams are redirected. The run at a real console is
#   test-project-create-console.ps1's.
# - The AWS CLI and a provisioning run are always stand-ins. No case reaches AWS or makes a host.
# - Every token is made up. No case prints a token or a run's output that could hold one: a reason says yes or no,
#   and is redacted.
#
# Plants. Each case, or each result of a case, names the plant it fails on, or says why it has none:
# - pc1-ignores-platform: --platform is ignored, and the project gets linux/arm64.
# - pc2-repeat-rewrites: a repeat rewrites the entry, dated today, and says created true.
# - pc3-differs-accepted: a repeat that differs from its entry is accepted.
# - pc4-first-owner: with two owners, the first is taken.
# - pc5-invalid-list-empty: a list that is not valid is read as empty and written over.
# - pc6-no-lock: the host registry's lock is not taken.
# - pc7-always-console: the command takes itself to be at a console always, and so starts the operator beside it.
# - pc8-token-on-stderr: a stored token is written to stderr.
# - pc9-drops-members: adding an entry drops the other entries' platforms and repository.
# - pc10-no-owner-added: a project is added though no owner can be found.
# - pc11-writes-in-place: the old list is emptied before it is replaced, so a write that fails loses it.
# - pc12-refused-but-changed: a repeat that differs is refused, but its entry is dated today all the same.
# - pc13-sorts-platforms: the platforms are written sorted by name, not in the order given.
#
# The cases:
#   PC1 to PC3    A first project, a second whose owner comes from the list, and a list a person wrote.
#   PC4, PC5      --platform: each platform and alias, and each refusal.
#   PC6, PC7      The name and the repository: normalized forms, and every refusal of the command line.
#   PC8, PC9      A repeat that agrees, and one that differs.
#   PC10, PC11    No one owner, and a list that cannot be read.
#   PC12, PC13    The host registry's lock: held past 30 seconds, and let go in time.
#   PC14          No console: nothing is read, nothing is started, and the run ends.
#   PC15, PC16    A token already stored, and one that cannot be used.
#   PC17, PC18    No AWS call and no provisioning run, and a `lease create` that adds nothing to the list.
#   PC19, PC20    The help of the three levels, and two runs at once.
#   PC23          A list that cannot be written. PC21 and PC22 are test-project-create-console.ps1's.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
Assert-ConformanceCanRun

# The made-up token, and the marker a search looks for.
$script:PcCore = '11S06CASEMARKER'
$script:PcToken = 'github_pat_' + $script:PcCore + ('x' * 24)

# --- Helpers: text, problems and runs ------------------------------------------------------------------------------

function New-PcProblems { return , [System.Collections.Generic.List[string]]::new() }

# Text with every token and the marker taken out, then masked, for a reason.
function Get-PcRedacted {
  param([AllowNull()][AllowEmptyString()][string]$Text)
  $t = ([string]$Text) -replace 'github_pat_[A-Za-z0-9_]*', '<token>'
  return (ConvertTo-ConformanceMasked ($t.Replace($script:PcCore, '<token>')))
}

function Get-PcToday { [DateTime]::UtcNow.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture) }

# Runs `agentspace project <Arguments>` through the harness, and adds Seconds.
function Invoke-PcProject {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments, [hashtable]$EnvVars = @{}, [int]$TimeoutSeconds = 90)
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $r = Invoke-ConformanceProgram -Variable 'AGENTSPACE_CMD' -ConformanceHome $Lab -Arguments (@('project') + $Arguments) -Environment $EnvVars -TimeoutSeconds $TimeoutSeconds
  $r | Add-Member -NotePropertyName Seconds -NotePropertyValue $sw.Elapsed.TotalSeconds
  return $r
}

# Starts `agentspace project <Arguments>` and returns at once, for a run whose standard input this file holds open, or
# one that overlaps another. The child's environment is the harness's, with the tripwires and the AWS stand-in the
# harness gives every lease CLI run. The caller MUST end it with Wait-PcProcess.
function Start-PcProcess {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments)
  $override = @{
    AGENTSPACE_PROVISION_CMD = Initialize-ConformanceTripwire -ConformanceHome $Lab
    AGENTSPACE_SSH_CMD       = Get-ConformanceDefaultSsh -ConformanceHome $Lab
    AGENTSPACE_AWS_CMD       = Get-ConformanceDefaultAws -ConformanceHome $Lab
  }
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $Lab -Override $override
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
  foreach ($a in (@('project') + $Arguments)) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($name in $childEnv.Keys) {
    if ($null -eq $childEnv[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$childEnv[$name] }
  }
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $p = [Diagnostics.Process]::Start($psi)
  $out = [IO.MemoryStream]::new()
  $err = [IO.MemoryStream]::new()
  return [pscustomobject]@{
    Process = $p; Watch = $sw; Out = $out; Err = $err
    OutCopy = $p.StandardOutput.BaseStream.CopyToAsync($out)
    ErrCopy = $p.StandardError.BaseStream.CopyToAsync($err)
  }
}

# Waits, bounded, for a run of Start-PcProcess to end, and returns it in the harness's form. At the bound it ends that
# process and its children, and nothing else.
function Wait-PcProcess {
  param([Parameter(Mandatory)]$Started, [Parameter(Mandatory)][int]$TimeoutSeconds)
  $p = $Started.Process
  $timedOut = -not $p.WaitForExit($TimeoutSeconds * 1000)
  $seconds = $Started.Watch.Elapsed.TotalSeconds
  if ($timedOut) {
    try { $p.Kill($true) } catch { }
    [void]$p.WaitForExit(10000)
  }
  try { $p.StandardInput.Close() } catch { }
  [void]$Started.OutCopy.Wait(10000)
  [void]$Started.ErrCopy.Wait(10000)
  $utf8 = [Text.UTF8Encoding]::new($false)
  $outBytes = $Started.Out.ToArray()
  $errBytes = $Started.Err.ToArray()
  $stdout = $utf8.GetString($outBytes)
  $stderr = $utf8.GetString($errBytes)
  return [pscustomobject]@{
    ExitCode = $(if ($timedOut) { -1 } else { $p.ExitCode }); Stdout = $stdout; Stderr = $stderr
    StdoutBytes = $outBytes; StderrBytes = $errBytes; TimedOut = $timedOut; Seconds = $seconds
    Json = (ConvertFrom-ConformanceJson $stdout); ErrorJson = (ConvertFrom-ConformanceJson $stderr)
  }
}

# Whether the operator is beside the program under test, where `project create` looks for it. Its file is not opened.
function Test-PcOperatorBeside {
  $program = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
  if (-not $program) { return $false }
  return (Test-Path -LiteralPath (Join-Path (Split-Path -Parent ([IO.Path]::GetFullPath($program))) 'agentspace-operator.exe') -PathType Leaf)
}

# --- Helpers: the lines and messages the contract pins -------------------------------------------------------------

# The one stderr line of a success whose token is missing (lease-api.md, "agentspace project create").
function Get-PcMissingLine {
  param([Parameter(Mandatory)][string]$Name, [switch]$CannotBeUsed)
  $why = if ($CannotBeUsed) { 'cannot be used' } else { 'is not stored' }
  return "agentspace project create: The GitHub token of $Name $why. A lease works without it; gh and git over https on the project's hosts wait for it. To store it, a person runs this at a console: agentspace-operator github-token -Project $Name`n"
}

# The one stderr line of a success whose entry has no repository.
function Get-PcNoRepositoryLine {
  param([Parameter(Mandatory)][string]$Name)
  return "agentspace project create: Project $Name has no repository on the project list, so no GitHub token can be stored for it. Agentspace's keeper adds one.`n"
}

$script:PcSeeHelp = "Run 'agentspace project create --help'."
$script:PcNoOwner = "Option --repository is needed, as <owner>/<name>: no listed project has a repository to take the owner from. Nothing was changed. $($script:PcSeeHelp)"
$script:PcTwoOwners = "Option --repository is needed, as <owner>/<name>: the listed projects' repositories have more than one owner. Nothing was changed. $($script:PcSeeHelp)"

function Get-PcNotProjectMessage { param([AllowEmptyString()][string]$Value) "Project '$Value' is not a project name. Use 1 to 32 letters, digits and '-', starting and ending with a letter or digit." }
function Get-PcNotPlatformMessage { param([string]$Value) "Platform '$Value' is not an os/arch pair. Give one as in 'linux/arm64'." }
function Get-PcNoSuchPlatformMessage { param([string]$Value) "Platform '$Value' is not one agentspace has. Use linux/arm64, linux/amd64 or windows/amd64." }
function Get-PcNotRepositoryMessage { param([string]$Value) "Repository '$Value' is not a GitHub repository. Give it as <owner>/<name>, as in 'example/demo'." }
function Get-PcPlatformDiffersMessage {
  param([string]$Name, [string[]]$Platforms)
  "Project '$Name' is already listed, for $($Platforms -join ', '), and --platform differs. Nothing was changed; agentspace's keeper changes an entry."
}
# $Listed is the entry's repository, or empty for an entry with none.
function Get-PcRepositoryDiffersMessage {
  param([string]$Name, [AllowEmptyString()][string]$Listed, [string]$Value)
  $with = if ($Listed) { "with repository '$Listed', not '$Value'" } else { 'with no repository' }
  "Project '$Name' is already listed, $with. Nothing was changed; agentspace's keeper changes an entry."
}

# --- Helpers: assertions on a run ----------------------------------------------------------------------------------

# The problems with a run that MUST have succeeded: exit 0, one compact document and one line feed on stdout, valid
# against its schema, each member as given, and stderr exactly $Stderr. -Platforms is compared as a set, and as a
# sequence under -InOrder. An empty -Repository means the document MUST NOT have one. Nothing of the output is quoted
# unredacted.
function Get-PcSuccessProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][bool]$Created,
    [string[]]$Platforms = @('linux/arm64'), [AllowEmptyString()][string]$Repository = '',
    [ValidateSet('stored', 'missing')][string]$Token = 'missing', [AllowEmptyString()][string]$Stderr = '', [switch]$InOrder)
  $p = New-PcProblems
  if ($Run.TimedOut) { $p.Add('The command did not end within its limit') }
  if ($Run.ExitCode -ne 0) {
    $code = if ($Run.ErrorJson -is [hashtable]) { "$($Run.ErrorJson['code']), field '$($Run.ErrorJson['field'])'" } else { 'no error document' }
    $p.Add("Exit $($Run.ExitCode), not 0 ($(Get-PcRedacted $code))")
  }
  if (([string]$Run.Stdout + [string]$Run.Stderr).Contains($script:PcCore)) { $p.Add('The output holds the token') }
  if (-not (Test-ConformanceOneLine $Run.Stdout)) { $p.Add('Stdout is not one line ending in one line feed') }
  elseif (-not (Test-ConformanceJsonCompact $Run.Stdout.TrimEnd("`n"))) { $p.Add('Stdout is not compact JSON') }
  if (Get-ConformanceHasBom $Run.StdoutBytes) { $p.Add('Stdout starts with a byte order mark') }
  $doc = $Run.Json
  if ($doc -isnot [hashtable]) { $p.Add('Stdout is not a JSON document') }
  else {
    if (-not (Test-ConformanceSchema -Json $Run.Stdout.TrimEnd("`n") -Schema 'project-create.output.schema.json')) { $p.Add('The document does not validate against project-create.output.schema.json') }
    if ($doc['name'] -cne $Name) { $p.Add("name is '$(Get-PcRedacted $doc['name'])', not '$Name'") }
    if ($doc['created'] -isnot [bool] -or $doc['created'] -ne $Created) { $p.Add("created is not $($Created.ToString().ToLowerInvariant())") }
    $got = @($doc['platforms'] | ForEach-Object { [string]$_ })
    $want = @($Platforms)
    if (-not $InOrder) { $got = @($got | Sort-Object); $want = @($want | Sort-Object) }
    if (($got -join ', ') -cne ($want -join ', ')) { $p.Add("platforms is [$(Get-PcRedacted ($got -join ', '))], not [$($want -join ', ')]") }
    if ($Repository) { if ($doc['repository'] -cne $Repository) { $p.Add("repository is '$(Get-PcRedacted $doc['repository'])', not '$Repository'") } }
    elseif ($doc.ContainsKey('repository')) { $p.Add('The document has a repository, and the entry has none') }
    if ($doc['github_token'] -cne $Token) { $p.Add("github_token is '$(Get-PcRedacted $doc['github_token'])', not '$Token'") }
  }
  if ([string]$Run.Stderr -cne $Stderr) {
    if (-not $Stderr) { $p.Add("Stderr is not empty: it holds $($Run.StderrBytes.Length) bytes") }
    else { $p.Add("Stderr is not the one line the contract gives: '$((Get-PcRedacted $Run.Stderr).Trim())'") }
  }
  return , $p
}

# The problems with a run that MUST have failed: the harness's error test, and the message word for word.
function Get-PcErrorProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Code, [string]$Field = '', [Parameter(Mandatory)][string]$Message)
  $p = Get-ConformanceErrorProblems -Run $Run -Code $Code -Field $Field
  if ($Run.TimedOut) { $p.Add('The command did not end within its limit') }
  if (-not $Field -and $Run.ErrorJson -is [hashtable] -and $Run.ErrorJson.ContainsKey('field')) { $p.Add("A field '$(Get-PcRedacted $Run.ErrorJson['field'])' where there is none") }
  if ($Run.ErrorJson -is [hashtable] -and $Run.ErrorJson['message'] -cne $Message) {
    $p.Add("The message is not the one the spec gives: '$(Get-PcRedacted $Run.ErrorJson['message'])'")
  }
  return , $p
}

# --- Helpers: the project list -------------------------------------------------------------------------------------

function Get-PcListHash { param([Parameter(Mandatory)]$Lab) Get-CcFileHash (Get-PvProjectsPath $Lab) }

# The list's text: compact, one line feed, the entries in the order given.
function New-PcListText {
  param([string[]]$Entries = @())
  return '{"version":0,"projects":[' + (@($Entries) -join ',') + ']}' + "`n"
}

# The list as a person MAY write it: a byte order mark, indented, CRLF line ends. A rewrite of it changes its bytes.
function New-PcPersonListBytes {
  param([string[]]$Entries = @())
  $text = "{`r`n  `"version`": 0,`r`n  `"projects`": [`r`n    " + (@($Entries) -join ",`r`n    ") + "`r`n  ]`r`n}`r`n"
  return , ([byte[]](@(0xEF, 0xBB, 0xBF) + [Text.UTF8Encoding]::new($false).GetBytes($text)))
}

function Set-PcList {
  param([Parameter(Mandatory)]$Lab, [string[]]$Entries = @(), [switch]$PersonWritten)
  if (-not $PersonWritten) { Write-PvText -Lab $Lab -Path (Get-PvProjectsPath $Lab) -Text (New-PcListText -Entries $Entries); return }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $Lab -Path (Get-PvAgentspaceDir $Lab)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $Lab -Path (Get-PvProjectsPath $Lab)), (New-PcPersonListBytes -Entries $Entries))
}

# The list as parsed, or $null when there is no file or it is not JSON.
function Get-PcList {
  param([Parameter(Mandatory)]$Lab)
  $path = Get-PvProjectsPath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
  return (ConvertFrom-ConformanceJson (([Text.UTF8Encoding]::new($false).GetString([IO.File]::ReadAllBytes($path))).TrimStart([char]0xFEFF)))
}

# The problems with the list as a file the command wrote: compact, one line feed, no byte order mark, valid against
# its schema, and no name twice (state.md, "The project list").
function Get-PcListFormProblems {
  param([Parameter(Mandatory)]$Lab)
  $p = New-PcProblems
  $path = Get-PvProjectsPath $Lab
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $p.Add('There is no projects.json'); return , $p }
  $bytes = [IO.File]::ReadAllBytes($path)
  if (Get-ConformanceHasBom $bytes) { $p.Add('projects.json starts with a byte order mark') }
  $text = [Text.UTF8Encoding]::new($false).GetString($bytes).TrimStart([char]0xFEFF)
  if (-not (Test-ConformanceOneLine $text)) { $p.Add('projects.json is not one line ending in one line feed') }
  elseif (-not (Test-ConformanceJsonCompact $text.TrimEnd("`n"))) { $p.Add('projects.json is not compact JSON') }
  if (-not (Test-ConformanceSchema -Json $text.TrimEnd("`n") -Schema 'state/projects.state.schema.json')) { $p.Add('projects.json does not validate against projects.state.schema.json') }
  $doc = Get-PcList -Lab $Lab
  if ($doc -is [hashtable]) {
    $names = @($doc['projects'] | Where-Object { $null -ne $_ } | ForEach-Object { [string]$_['name'] })
    if (@($names | Sort-Object -Unique).Count -ne $names.Count) { $p.Add('Two entries of projects.json share a name') }
  }
  return , $p
}

# The entries of a parsed list that have the name.
function Get-PcEntries {
  param([AllowNull()]$Doc, [Parameter(Mandatory)][string]$Name)
  if ($Doc -isnot [hashtable]) { return , @() }
  return , @(@($Doc['projects']) | Where-Object { $null -ne $_ -and $_['name'] -ceq $Name })
}

# The platforms an entry approves: its `platforms` in its order, or linux/arm64 alone without the member.
function Get-PcEntryPlatforms {
  param([Parameter(Mandatory)]$Entry)
  if (-not $Entry.ContainsKey('platforms')) { return , @('linux/arm64') }
  return , @(@($Entry['platforms']) | ForEach-Object { [string]$_['platform'] })
}

# The problems with the one entry this run added: the list's form, the name once, the date or dates of the run, the
# repository, and the platforms. With -NoPlatformsMember it MUST have no `platforms`, as linux/arm64 by default.
function Get-PcNewEntryProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Name, [string[]]$Platforms = @('linux/arm64'),
    [Parameter(Mandatory)][string]$Repository, [Parameter(Mandatory)][string[]]$Dates, [switch]$NoPlatformsMember)
  $p = Get-PcListFormProblems -Lab $Lab
  $entries = Get-PcEntries -Doc (Get-PcList -Lab $Lab) -Name $Name
  if ($entries.Count -ne 1) { $p.Add("The list holds $($entries.Count) entries of $Name, not 1"); return , $p }
  $entry = $entries[0]
  if ($Dates -cnotcontains [string]$entry['approved']) { $p.Add("The entry's approved is '$($entry['approved'])', not today's date in UTC") }
  if ($entry['disks_end'] -isnot [bool] -or -not $entry['disks_end']) { $p.Add('The new entry does not end data disks with the lease') }
  if ($entry['repository'] -cne $Repository) { $p.Add("The entry's repository is '$(Get-PcRedacted $entry['repository'])', not '$Repository'") }
  $got = @((Get-PcEntryPlatforms -Entry $entry) | Sort-Object)
  if (($got -join ', ') -cne (@($Platforms | Sort-Object) -join ', ')) { $p.Add("The entry approves [$($got -join ', ')], not [$(@($Platforms | Sort-Object) -join ', ')]") }
  if ($NoPlatformsMember -and $entry.ContainsKey('platforms')) { $p.Add('The entry has a platforms member, though none was asked for') }
  if ($entry.ContainsKey('platforms')) {
    foreach ($a in @($entry['platforms'])) { if ($Dates -cnotcontains [string]$a['approved']) { $p.Add("The approval of $($a['platform']) is not dated today in UTC") } }
  }
  return , $p
}

# The problems with the other entries after an entry was added: each as it was, member for member, in the order they
# were in, and one more entry after them.
function Get-PcOthersProblems {
  param([Parameter(Mandatory)]$Before, [AllowNull()]$After)
  $p = New-PcProblems
  if ($After -isnot [hashtable]) { $p.Add('The list cannot be read after the run'); return , $p }
  $was = @($Before['projects'])
  if (@($After['projects']).Count -ne $was.Count + 1) { $p.Add("The list holds $(@($After['projects']).Count) entries, not $($was.Count + 1)") }
  foreach ($e in $was) {
    $now = Get-PcEntries -Doc $After -Name ([string]$e['name'])
    if ($now.Count -ne 1) { $p.Add("The entry $($e['name']) is there $($now.Count) times") }
    elseif ((ConvertTo-CcCanonical $now[0]) -cne (ConvertTo-CcCanonical $e)) { $p.Add("The entry $($e['name']) is not as it was") }
  }
  $order = @(@($After['projects']) | Select-Object -First $was.Count | ForEach-Object { [string]$_['name'] }) -join ','
  if ($order -cne (@($was | ForEach-Object { [string]$_['name'] }) -join ',')) { $p.Add('The new entry is not last, or the others are not in the order they were in') }
  return , $p
}

# --- Helpers: the home ---------------------------------------------------------------------------------------------

# Every file and folder of the home's .agentspace and .ssh, by relative path with '/', each file by its SHA-256.
function Get-PcMap {
  param([Parameter(Mandatory)]$Lab)
  $map = @{}
  foreach ($base in '.agentspace', '.ssh') {
    $root = Assert-ConformancePath -ConformanceHome $Lab -Path (Join-Path $Lab.UserProfile $base)
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { continue }
    foreach ($item in @(Get-ChildItem -LiteralPath $root -Recurse -Force)) {
      $rel = ($base + $item.FullName.Substring($root.Length)) -replace '\\', '/'
      if ($item.PSIsContainer) { $map[$rel] = 'folder'; continue }
      try { $map[$rel] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes($item.FullName))) }
      catch { $map[$rel] = 'unreadable' }
    }
  }
  return $map
}

# What differs between two maps, as "added <path>", "removed <path>" and "changed <path>".
function Get-PcMapChanges {
  param([Parameter(Mandatory)]$Before, [Parameter(Mandatory)]$After)
  return , @(
    @($After.Keys | Where-Object { -not $Before.ContainsKey($_) } | ForEach-Object { "added $_" })
    @($Before.Keys | Where-Object { -not $After.ContainsKey($_) } | ForEach-Object { "removed $_" })
    @($Before.Keys | Where-Object { $After.ContainsKey($_) -and $After[$_] -cne $Before[$_] } | ForEach-Object { "changed $_" }) | Sort-Object)
}

# Whether bytes hold the marker, as UTF-8 or UTF-16LE.
function Test-PcHoldsMarker {
  param([AllowNull()][byte[]]$Bytes)
  if (-not $Bytes -or $Bytes.Length -eq 0) { return $false }
  $latin = [Text.Encoding]::Latin1
  $text = $latin.GetString($Bytes)
  foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
    if ($text.Contains($latin.GetString($encoding.GetBytes($script:PcCore)))) { return $true }
  }
  return $false
}

# The number of files under the home's root that hold the marker. The run's own lock file is skipped.
function Get-PcMarkerFiles {
  param([Parameter(Mandatory)]$Lab)
  $holding = 0
  foreach ($file in @(Get-ChildItem -LiteralPath (Assert-ConformancePath -ConformanceHome $Lab -Path $Lab.Root) -Recurse -Force -File)) {
    if (Test-ConformanceHomeLockFile -Path $file.FullName) { continue }
    try { $bytes = [IO.File]::ReadAllBytes($file.FullName) }
    catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
    catch { throw 'A file of the home could not be read, so nothing shows what it holds' }
    if (Test-PcHoldsMarker -Bytes $bytes) { $holding++ }
  }
  return $holding
}

# Stores the made-up token of a listed project with the operator, as a person pipes it. A throw ends the case.
function Save-PcToken {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string]$Project)
  $run = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $Lab -Arguments @('github-token', '-Project', $Project) `
    -InputJson ($script:PcToken + "`n") -Environment @{ AGENTSPACE_AWS_CMD = (Get-ConformanceDefaultAws -ConformanceHome $Lab) } -TimeoutSeconds 90
  $file = Join-Path $Lab.UserProfile ".agentspace\github\$Project.json"
  if ($run.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Setup: the operator stored no token (exit $($run.ExitCode))" }
  return $file
}

# Runs one refused line against the home, and returns the problems with its refusal, with a list that MUST be as it
# was before, absent included.
function Get-PcRefusalProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Arguments,
    [Parameter(Mandatory)][string]$Code, [string]$Field = '', [Parameter(Mandatory)][string]$Message)
  $before = Get-PcListHash -Lab $Lab
  $r = Invoke-PcProject -Lab $Lab -Arguments $Arguments
  $p = Get-PcErrorProblems -Run $r -Code $Code -Field $Field -Message $Message
  if ((Get-PcListHash -Lab $Lab) -cne $before) { $p.Add($(if ($before -ceq 'absent') { 'A projects.json was made' } else { 'projects.json changed' })) }
  return , $p
}

# A list whose one owner is Example-Owner, as the first entry that has a repository spells it. It holds an entry with
# no repository before that one, an owner that differs only in case, and entries with and without platforms.
$script:PcOwnerEntries = @(
  '{"name":"gamma","approved":"2026-11-22"}'
  '{"name":"alpha","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-26"}],"repository":"Example-Owner/alpha"}'
  '{"name":"beta","approved":"2026-11-21","repository":"example-owner/Beta.repo"}'
  '{"name":"delta","approved":"2026-11-23","platforms":[{"platform":"windows/amd64","approved":"2026-11-26"}]}'
)

# The list the repeat cases use: two owners, an entry with two platforms, one with no platforms member and one with no
# repository, each dated on an earlier day.
$script:PcRepeatEntries = @(
  '{"name":"demo","approved":"2026-11-20","platforms":[{"platform":"linux/arm64","approved":"2026-11-20"},{"platform":"linux/amd64","approved":"2026-11-26"}],"repository":"Example-Owner/demo"}'
  '{"name":"other","approved":"2026-11-21","repository":"another-owner/other"}'
  '{"name":"old","approved":"2026-11-22","repository":"Example-Owner/old"}'
  '{"name":"bare","approved":"2026-11-23"}'
)

# --- PC1 to PC3: a project is added --------------------------------------------------------------------------------

$sec = 'lease-api.md#agentspace-project-create'

Use-PvLab -NoCa -Name "PC1 ($sec; state.md#the-project-list): A first project with no projects.json is added for linux/arm64, dated today, with a missing token and the one stderr line, and nothing else is written but the lock (no plant: no plant edits a first add with no --platform and a --repository)" -Body {
  param($lab)
  $before = Get-PcMap -Lab $lab
  $first = Get-PcToday
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo', '--repository', 'example/demo')
  $dates = @($first, (Get-PcToday))
  $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $true -Repository 'example/demo' -Stderr (Get-PcMissingLine -Name 'demo')
  foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name 'demo' -Repository 'example/demo' -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
  $doc = Get-PcList -Lab $lab
  if ($doc -is [hashtable] -and @($doc['projects']).Count -ne 1) { $p.Add("The list holds $(@($doc['projects']).Count) entries, not 1") }
  $extra = @((Get-PcMapChanges -Before $before -After (Get-PcMap -Lab $lab)) | Where-Object { $_ -cnotin 'added .agentspace/projects.json', 'added .agentspace/hosts.lock' })
  if ($extra.Count -gt 0) { $p.Add("The run made other changes, a temporary file among them or not: $(Get-PcRedacted ($extra -join ', '))") }
  if ((Get-ConformanceAwsStandInCalls -ConformanceHome $lab).Count -ne 0) { $p.Add('The AWS CLI was started') }
  return , $p
}

Use-PvLab -NoCa -Name "PC2 ($sec; lease-api.md#repository): A second project with no --repository takes the one owner of the list, differing only in case counted once and spelled as the first entry that has a repository spells it, and every other entry is as it was (plant pc9-drops-members)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries
  $was = Get-PcList -Lab $lab
  $first = Get-PcToday
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo')
  $dates = @($first, (Get-PcToday))
  $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $true -Repository 'Example-Owner/demo' -Stderr (Get-PcMissingLine -Name 'demo')
  foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name 'demo' -Repository 'Example-Owner/demo' -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
  foreach ($x in (Get-PcOthersProblems -Before $was -After (Get-PcList -Lab $lab))) { $p.Add($x) }
  return , $p
}

Use-PvLab -NoCa -Name "PC3 (state.md#the-project-list; $sec): A list a person wrote, with a byte order mark, indented and with CRLF line ends, is read, and written back compact with the new entry and every other as it was (plant pc9-drops-members)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries -PersonWritten
  $was = Get-PcList -Lab $lab
  $first = Get-PcToday
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo')
  $dates = @($first, (Get-PcToday))
  $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $true -Repository 'Example-Owner/demo' -Stderr (Get-PcMissingLine -Name 'demo')
  foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name 'demo' -Repository 'Example-Owner/demo' -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
  foreach ($x in (Get-PcOthersProblems -Before $was -After (Get-PcList -Lab $lab))) { $p.Add($x) }
  return , $p
}

# --- PC4 and PC5: --platform ---------------------------------------------------------------------------------------

Use-PvLab -NoCa -Name "PC4 (lease-api.md#platform; $sec; D191 P3): A new project" -Body {
  param($lab)
  $same = '(no plant: pc1 gives linux/arm64 here too)'
  $pc1 = '(plant pc1-ignores-platform)'
  $pc1and13 = '(plants pc1-ignores-platform, pc13-sorts-platforms)'
  $arms = @(
    @{ Flags = @('--platform', 'linux/arm64'); Want = @('linux/arm64'); Tag = $same }
    @{ Flags = @('--platform', 'linux/aarch64'); Want = @('linux/arm64'); Tag = $same }
    @{ Flags = @('--platform', ' Linux/AARCH64/v8 '); Want = @('linux/arm64'); Tag = $same }
    @{ Flags = @('--platform', 'linux/amd64'); Want = @('linux/amd64'); Tag = $pc1 }
    @{ Flags = @('--platform', 'windows/amd64'); Want = @('windows/amd64'); Tag = $pc1 }
    @{ Flags = @('--platform', 'linux/x86_64'); Want = @('linux/amd64'); Tag = $pc1 }
    @{ Flags = @('--platform=Windows/X86-64'); Want = @('windows/amd64'); Tag = $pc1 }
    @{ Flags = @('--platform', 'linux/amd64', '--platform', 'windows/amd64', '--PLATFORM=linux/arm64'); Want = @('linux/amd64', 'windows/amd64', 'linux/arm64'); Tag = $pc1and13 }
    @{ Flags = @('--platform', 'linux/amd64', '--platform', 'linux/x86_64'); Want = @('linux/amd64'); Tag = $pc1 }
  )
  $results = [ordered]@{}
  $n = 0
  foreach ($arm in $arms) {
    $n++
    $name = "plat$n"
    $first = Get-PcToday
    $r = Invoke-PcProject -Lab $lab -Arguments (@('create', $name, '--repository', "example/$name") + $arm.Flags)
    $dates = @($first, (Get-PcToday))
    $p = Get-PcSuccessProblems -Run $r -Name $name -Created $true -Platforms $arm.Want -Repository "example/$name" -Stderr (Get-PcMissingLine -Name $name)
    foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name $name -Platforms $arm.Want -Repository "example/$name" -Dates $dates)) { $p.Add($x) }
    $entries = Get-PcEntries -Doc (Get-PcList -Lab $lab) -Name $name
    if ($entries.Count -eq 1 -and $r.Json -is [hashtable]) {
      $inEntry = (Get-PcEntryPlatforms -Entry $entries[0]) -join ', '
      if ($inEntry -cne ($arm.Want -join ', ')) { $p.Add("The entry's platforms are not in the order given: [$inEntry]") }
      if ((@($r.Json['platforms']) -join ', ') -cne $inEntry) { $p.Add("The document's platforms are not in the entry's order") }
    }
    $results["given $($arm.Flags -join ' ') approves $($arm.Want -join ', ') $($arm.Tag)"] = $p
  }
  return $results
}

Use-PvLab -NoCa -Name "PC5 (lease-api.md#platform; $sec; lease-api.md#messages): A --platform that is refused is invalid_value for platform with the pinned message, and makes no projects.json:" -Body {
  param($lab)
  $results = [ordered]@{}
  $arms = @(
    @{ Flags = @('--platform', 'windows/arm64'); Message = (Get-PcNoSuchPlatformMessage 'windows/arm64') }
    @{ Flags = @('--platform', 'linux/amd64/v3'); Message = (Get-PcNoSuchPlatformMessage 'linux/amd64/v3') }
    @{ Flags = @('--platform', 'darwin/arm64'); Message = (Get-PcNoSuchPlatformMessage 'darwin/arm64') }
    @{ Flags = @('--platform', 'linux'); Message = (Get-PcNotPlatformMessage 'linux') }
    @{ Flags = @('--platform', 'linux/'); Message = (Get-PcNotPlatformMessage 'linux/') }
    @{ Flags = @('--platform', 'linux_amd64'); Message = (Get-PcNotPlatformMessage 'linux_amd64') }
    @{ Flags = @('--platform', 'linux/amd64', '--platform', 'windows/arm64', '--platform', 'bogus'); Message = (Get-PcNoSuchPlatformMessage 'windows/arm64') }
    @{ Flags = @('--platform', 'bogus', '--platform', 'windows/arm64'); Message = (Get-PcNotPlatformMessage 'bogus') }
  )
  foreach ($arm in $arms) {
    $results["$($arm.Flags -join ' ') (no plant: pc1 still checks a value)"] = Get-PcRefusalProblems -Lab $lab -Arguments (@('create', 'demo', '--repository', 'example/demo') + $arm.Flags) `
      -Code invalid_value -Field platform -Message $arm.Message
  }
  return $results
}

# --- PC6 and PC7: the name, the repository and the command line ----------------------------------------------------

Use-PvLab -NoCa -Name "PC6 (lease-api.md#project; lease-api.md#repository; lease-api.md#command-lines): A name and a repository in their accepted forms:" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries
  $long = 'a' * 32
  $arms = @(
    @{ Key = 'a name in capitals with whitespace around it is lowercased and trimmed, and so is the repository taken from it'; Line = @('create', "  DeMo-2`t"); Name = 'demo-2'; Repository = 'Example-Owner/demo-2' }
    @{ Key = 'a repository with whitespace around it is trimmed, and its case is kept'; Line = @('create', 'demo-3', '--repository', '  Another-Owner/Demo.Repo_1  '); Name = 'demo-3'; Repository = 'Another-Owner/Demo.Repo_1' }
    @{ Key = 'a name of 32 characters is taken'; Line = @('create', $long, '--repository=example/long'); Name = $long; Repository = 'example/long' }
    @{ Key = 'the name may stand after the flags, and the command and flags in any case'; Line = @('Create', '--REPOSITORY', 'example/after', 'demo-4'); Name = 'demo-4'; Repository = 'example/after' }
  )
  $results = [ordered]@{}
  foreach ($arm in $arms) {
    $first = Get-PcToday
    $r = Invoke-PcProject -Lab $lab -Arguments $arm.Line
    $dates = @($first, (Get-PcToday))
    $p = Get-PcSuccessProblems -Run $r -Name $arm.Name -Created $true -Repository $arm.Repository -Stderr (Get-PcMissingLine -Name $arm.Name)
    foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name $arm.Name -Repository $arm.Repository -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
    $results["$($arm.Key) (no plant: no plant edits these forms)"] = $p
  }
  return $results
}

Use-PvLab -NoCa -Name "PC7 (lease-api.md#command-lines; $sec; lease-api.md#messages): A line that is refused fails with its code, field and message, exit 2, and makes no projects.json:" -Body {
  param($lab)
  $see = $script:PcSeeHelp
  $repo = @('--repository', 'example/demo')
  $arms = [System.Collections.Generic.List[object]]::new()
  foreach ($bad in 'bad_name', 'bad.name', 'demo-', ('a' * 33), '') {
    $arms.Add(@{ Key = "the name '$bad'"; Line = @('create', $bad) + $repo; Code = 'invalid_value'; Field = 'project'; Message = (Get-PcNotProjectMessage $bad) })
  }
  $arms.Add(@{ Key = 'no name'; Line = @('create'); Code = 'usage'; Field = 'project'; Message = "No project name given. $see" })
  $arms.Add(@{ Key = 'flags and no name'; Line = @('create', '--platform', 'linux/arm64') + $repo; Code = 'usage'; Field = 'project'; Message = "No project name given. $see" })
  $arms.Add(@{ Key = 'a second positional argument'; Line = @('create', 'demo', 'other'); Code = 'usage'; Field = ''; Message = "Unexpected argument 'other' for agentspace project create. $see" })
  $arms.Add(@{ Key = '--project'; Line = @('create', 'demo', '--project', 'demo'); Code = 'usage'; Field = ''; Message = "Unknown option '--project' for agentspace project create. $see" })
  $arms.Add(@{ Key = '--repository twice'; Line = @('create', 'demo') + $repo + $repo; Code = 'usage'; Field = 'repository'; Message = 'Option --repository is given twice. Give it once.' })
  foreach ($flag in 'repository', 'platform') {
    $arms.Add(@{ Key = "--$flag= with no value"; Line = @('create', 'demo', "--$flag="); Code = 'usage'; Field = $flag; Message = "Option --$flag has an empty value. $see" })
    $arms.Add(@{ Key = "--$flag last"; Line = @('create', 'demo', "--$flag"); Code = 'usage'; Field = $flag; Message = "Option --$flag needs a value. $see" })
  }
  foreach ($bad in 'nope', 'a/b/c', '-owner/x', 'owner-/x', 'example/..', 'example/.', (('a' * 40) + '/x'), 'example/has space') {
    $arms.Add(@{ Key = "the repository '$bad'"; Line = @('create', 'demo', "--repository=$bad"); Code = 'invalid_value'; Field = 'repository'; Message = (Get-PcNotRepositoryMessage $bad) })
  }
  $arms.Add(@{ Key = 'a bad name before a bad platform and a bad repository'; Line = @('create', 'bad_name', '--repository', 'nope', '--platform', 'bogus'); Code = 'invalid_value'; Field = 'project'; Message = (Get-PcNotProjectMessage 'bad_name') })
  $arms.Add(@{ Key = 'a bad platform before a bad repository'; Line = @('create', 'demo', '--repository', 'nope', '--platform', 'windows/arm64'); Code = 'invalid_value'; Field = 'platform'; Message = (Get-PcNoSuchPlatformMessage 'windows/arm64') })
  $arms.Add(@{ Key = 'agentspace project with no subcommand'; Line = @(); Code = 'usage'; Field = ''; Message = "No subcommand given. Run 'agentspace project --help' for the subcommands." })
  $arms.Add(@{ Key = 'agentspace project with an unknown subcommand'; Line = @('frob'); Code = 'usage'; Field = ''; Message = "Unknown subcommand 'frob'. Run 'agentspace project --help' for the subcommands." })
  $results = [ordered]@{}
  foreach ($arm in $arms) {
    $results["$($arm.Key) (no plant: no plant edits the command line)"] = Get-PcRefusalProblems -Lab $lab -Arguments $arm.Line -Code $arm.Code -Field $arm.Field -Message $arm.Message
  }
  return $results
}

# --- PC8 and PC9: a repeat -----------------------------------------------------------------------------------------

Use-PvLab -NoCa -Name "PC8 ($sec; D191 P5): A repeat that agrees with its entry succeeds with created false, though the list has two owners, and leaves projects.json byte for byte:" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcRepeatEntries -PersonWritten
  $hash = Get-PcListHash -Lab $lab
  $both = @('linux/arm64', 'linux/amd64')
  $arms = @(
    @{ Key = 'with the name alone'; Line = @('create', 'demo'); Name = 'demo'; Platforms = $both; Repository = 'Example-Owner/demo' }
    @{ Key = 'with the name in capitals and whitespace'; Line = @('create', ' DEMO '); Name = 'demo'; Platforms = $both; Repository = 'Example-Owner/demo' }
    @{ Key = 'with its platforms in another order and other spellings'; Line = @('create', 'demo', '--platform', 'Linux/x86_64', '--platform', 'linux/aarch64'); Name = 'demo'; Platforms = $both; Repository = 'Example-Owner/demo' }
    @{ Key = 'with its repository in another case'; Line = @('create', 'demo', '--repository', 'example-owner/DEMO'); Name = 'demo'; Platforms = $both; Repository = 'Example-Owner/demo' }
    @{ Key = 'with --platform linux/arm64 of an entry with no platforms member'; Line = @('create', 'old', '--platform', 'linux/arm64'); Name = 'old'; Platforms = @('linux/arm64'); Repository = 'Example-Owner/old' }
    @{ Key = 'of an entry with no repository, whose line says so'; Line = @('create', 'bare'); Name = 'bare'; Platforms = @('linux/arm64'); Repository = '' }
  )
  $results = [ordered]@{}
  foreach ($arm in $arms) {
    $line = if ($arm.Repository) { Get-PcMissingLine -Name $arm.Name } else { Get-PcNoRepositoryLine -Name $arm.Name }
    $r = Invoke-PcProject -Lab $lab -Arguments $arm.Line
    $p = Get-PcSuccessProblems -Run $r -Name $arm.Name -Created $false -Platforms $arm.Platforms -Repository $arm.Repository -Stderr $line -InOrder
    if ((Get-PcListHash -Lab $lab) -cne $hash) { $p.Add('projects.json changed') }
    $results["$($arm.Key) (plant pc2-repeat-rewrites)"] = $p
  }
  return $results
}

Use-PvLab -NoCa -Name "PC9 ($sec; D191 P5; lease-api.md#messages): A repeat that differs from its entry is invalid_value, exit 2, with the pinned message, and leaves projects.json byte for byte:" -Body {
  param($lab)
  $both = @('linux/arm64', 'linux/amd64')
  $platformMessage = Get-PcPlatformDiffersMessage -Name 'demo' -Platforms $both
  $other = 'example-owner/other'
  $arms = @(
    @{ Key = 'with fewer platforms'; Line = @('create', 'demo', '--platform', 'linux/arm64'); Field = 'platform'; Message = $platformMessage }
    @{ Key = 'with another platform'; Line = @('create', 'demo', '--platform', 'windows/amd64'); Field = 'platform'; Message = $platformMessage }
    @{ Key = 'with one platform more'; Line = @('create', 'demo', '--platform', 'linux/arm64', '--platform', 'linux/amd64', '--platform', 'windows/amd64'); Field = 'platform'; Message = $platformMessage }
    @{ Key = 'with another repository'; Line = @('create', 'demo', '--repository', $other); Field = 'repository'; Message = (Get-PcRepositoryDiffersMessage -Name 'demo' -Listed 'Example-Owner/demo' -Value $other) }
    @{ Key = 'with both, the repository first on the line, where platform is named'; Line = @('create', 'demo', '--repository', $other, '--platform', 'windows/amd64'); Field = 'platform'; Message = $platformMessage }
    @{ Key = 'with another platform than an entry with no platforms member'; Line = @('create', 'old', '--platform', 'linux/amd64'); Field = 'platform'; Message = (Get-PcPlatformDiffersMessage -Name 'old' -Platforms @('linux/arm64')) }
    @{ Key = 'with a repository for an entry with none'; Line = @('create', 'bare', '--repository', 'example-owner/bare'); Field = 'repository'; Message = (Get-PcRepositoryDiffersMessage -Name 'bare' -Listed '' -Value 'example-owner/bare') }
  )
  $results = [ordered]@{}
  foreach ($arm in $arms) {
    # Seeded anew for each refusal, so that an entry an earlier one redated cannot hide this one's write.
    Set-PcList -Lab $lab -Entries $script:PcRepeatEntries -PersonWritten
    $results["$($arm.Key) (plants pc3-differs-accepted, pc12-refused-but-changed)"] = Get-PcRefusalProblems -Lab $lab -Arguments $arm.Line -Code invalid_value -Field $arm.Field -Message $arm.Message
  }
  return $results
}

# --- PC10 and PC11: no owner, and a list that cannot be read -------------------------------------------------------

Use-PvLab -NoCa -Name "PC10 ($sec; D191 P4; lease-api.md#messages): With no --repository and no one owner, it is usage for repository, exit 2, with the pinned message, and the list is as it was:" -Body {
  param($lab)
  $results = [ordered]@{}
  $results['with no projects.json, which stays absent (plant pc10-no-owner-added)'] = Get-PcRefusalProblems -Lab $lab -Arguments @('create', 'demo') -Code usage -Field repository -Message $script:PcNoOwner
  Set-PcList -Lab $lab -Entries @()
  $results['with a list of no entries (plant pc10-no-owner-added)'] = Get-PcRefusalProblems -Lab $lab -Arguments @('create', 'demo') -Code usage -Field repository -Message $script:PcNoOwner
  Set-PcList -Lab $lab -Entries @('{"name":"gamma","approved":"2026-11-22"}', '{"name":"bare","approved":"2026-11-23"}')
  $results['with entries none of which has a repository (plant pc10-no-owner-added)'] = Get-PcRefusalProblems -Lab $lab -Arguments @('create', 'demo') -Code usage -Field repository -Message $script:PcNoOwner
  Set-PcList -Lab $lab -Entries @('{"name":"alpha","approved":"2026-11-20","repository":"example-one/alpha"}', '{"name":"beta","approved":"2026-11-21","repository":"example-two/beta"}')
  $results['with two owners (plant pc4-first-owner)'] = Get-PcRefusalProblems -Lab $lab -Arguments @('create', 'demo') -Code usage -Field repository -Message $script:PcTwoOwners
  return $results
}

Use-PvLab -NoCa -Name "PC11 (state.md#the-project-list; $sec; lease-api.md#messages): A list that cannot be read is internal, exit 1, with no path in the message, and is left as it was:" -Body {
  param($lab)
  $path = Get-PvProjectsPath $lab
  $pc5 = '(plant pc5-invalid-list-empty)'
  $one = '{"name":"alpha","approved":"2026-11-20","repository":"example/alpha"}'
  $arms = @(
    @{ Key = "a file that is not JSON $pc5"; Text = "not a project list`n" }
    @{ Key = "a list of another version $pc5"; Text = '{"version":1,"projects":[' + $one + ']}' + "`n" }
    @{ Key = "two entries of one name $pc5"; Text = New-PcListText -Entries @($one, $one.Replace('2026-11-20', '2026-11-21')) }
    @{ Key = "a member given twice $pc5"; Text = New-PcListText -Entries @('{"name":"alpha","approved":"2026-11-20","approved":"2026-11-20"}') }
  )
  $pattern = '\Aagentspace project create failed: The project list could not be read: [^\r\n]+\. Nothing was changed\.\z'
  $results = [ordered]@{}
  $check = {
    $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo', '--repository', 'example/demo')
    $p = Get-PvInternalProblems -Run $r
    if ($r.ErrorJson -is [hashtable] -and [string]$r.ErrorJson['message'] -cnotmatch $pattern) {
      $p.Add("The message is not the one the spec gives: '$(Get-PcRedacted $r.ErrorJson['message'])'")
    }
    return , $p
  }
  foreach ($arm in $arms) {
    Write-PvText -Lab $lab -Path $path -Text $arm.Text
    $hash = Get-PcListHash -Lab $lab
    $p = & $check
    if ((Get-PcListHash -Lab $lab) -cne $hash) { $p.Add('projects.json changed') }
    $results[$arm.Key] = $p
  }
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $lab -Path $path) -Force
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $path) | Out-Null
  $p = & $check
  if (-not (Test-Path -LiteralPath $path -PathType Container)) { $p.Add('The folder at projects.json is gone') }
  elseif (@(Get-ChildItem -LiteralPath $path -Force).Count -ne 0) { $p.Add('Something was written into the folder at projects.json') }
  $results['a folder at its path (no plant: pc5 reads a file that is not valid as empty, and this is a read that fails)'] = $p
  return $results
}

# --- PC23: a list that cannot be written -----------------------------------------------------------------------------

# The list is held open for reading with no delete share, so it can be read and written in place, and cannot be
# replaced (state.md, "Replacing a file").
Use-PvLab -NoCa -Name "PC23 ($sec; state.md#replacing-a-file; lease-api.md#messages): A list that cannot be replaced is internal, exit 1, with no path in the message, and is left byte for byte (plant pc11-writes-in-place)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries
  $path = Assert-ConformancePath -ConformanceHome $lab -Path (Get-PvProjectsPath $lab)
  $hash = Get-PcListHash -Lab $lab
  $held = [IO.FileStream]::new($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
  try { $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo') }
  finally { $held.Dispose() }
  $p = Get-PvInternalProblems -Run $r
  $pattern = '\Aagentspace project create failed: The project list could not be written: [^\r\n]+\. Nothing was changed\.\z'
  if ($r.ErrorJson -is [hashtable] -and [string]$r.ErrorJson['message'] -cnotmatch $pattern) {
    $p.Add("The message is not the one the spec gives: '$(Get-PcRedacted $r.ErrorJson['message'])'")
  }
  if ((Get-PcListHash -Lab $lab) -cne $hash) { $p.Add('projects.json changed') }
  if (@(Get-ChildItem -LiteralPath (Get-PvAgentspaceDir $lab) -Force | Where-Object { $_.Name -clike 'projects.json.*' }).Count -ne 0) { $p.Add('A temporary file was left') }
  return , $p
}

# --- PC12 and PC13: the host registry's lock ------------------------------------------------------------------------

Use-PvLab -NoCa -Name "PC12 (state.md#the-host-registry-lock; $sec): With the host registry's lock held, it is internal after 30 seconds with the pinned message, and the list is as it was (plant pc6-no-lock)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries
  $hash = Get-PcListHash -Lab $lab
  $lock = Open-PvLock -Lab $lab -Path (Get-PvHostsLockPath $lab)
  try { $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo') -TimeoutSeconds 90 }
  finally { $lock.Dispose() }
  $message = 'agentspace project create failed: The project list is busy: another agentspace command held it for 30 seconds. Nothing was changed; try again.'
  $p = Get-PcErrorProblems -Run $r -Code internal -Message $message
  if ($r.Seconds -lt 29 -or $r.Seconds -gt 75) { $p.Add("The command took $([int]$r.Seconds) seconds, not about 30") }
  if ((Get-PcListHash -Lab $lab) -cne $hash) { $p.Add('projects.json changed') }
  return , $p
}

Use-PvLab -NoCa -Name "PC13 (state.md#the-host-registry-lock; $sec): With the lock held and let go after 8 seconds, it waits and then adds the project (plant pc6-no-lock)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries $script:PcOwnerEntries
  $lock = Open-PvLock -Lab $lab -Path (Get-PvHostsLockPath $lab)
  $job = Start-PvLockRelease -Stream $lock -AfterSeconds 8
  try {
    $first = Get-PcToday
    $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo') -TimeoutSeconds 90
    $dates = @($first, (Get-PcToday))
  } finally {
    [void](Wait-Job -Job $job -Timeout 30)
    Remove-Job -Job $job -Force
    $lock.Dispose()
  }
  $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $true -Repository 'Example-Owner/demo' -Stderr (Get-PcMissingLine -Name 'demo')
  if ($r.Seconds -lt 6) { $p.Add("The command ended after $([int]$r.Seconds) seconds, while the lock was still held") }
  foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name 'demo' -Repository 'Example-Owner/demo' -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
  return , $p
}

# --- PC14 to PC16: the token ----------------------------------------------------------------------------------------

$pc14 = "PC14 (lease-api.md#the-program; $sec; D191 P6): With no console, a token waiting on a standard input held open is not read: the command ends while that input is still open, starts no operator, says missing, and the token is in no output and no file (plant pc7-always-console)"
if (-not (Test-PcOperatorBeside)) {
  Write-ConformanceResult -Name $pc14 -Status SKIPPED -Reason 'agentspace-operator.exe is not beside the program under test, so a command that started it could not be seen'
} else {
  Use-PvLab -NoCa -Name $pc14 -Body {
    param($lab)
    $first = Get-PcToday
    $run = Start-PcProcess -Lab $lab -Arguments @('create', 'demo', '--repository', 'example/demo')
    $sent = $false
    try {
      $bytes = [Text.UTF8Encoding]::new($false).GetBytes($script:PcToken + "`n")
      $run.Process.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
      $run.Process.StandardInput.BaseStream.Flush()
      $sent = $true
    } catch { }
    $r = Wait-PcProcess -Started $run -TimeoutSeconds 60
    $dates = @($first, (Get-PcToday))
    $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $true -Repository 'example/demo' -Stderr (Get-PcMissingLine -Name 'demo')
    foreach ($x in (Get-PcNewEntryProblems -Lab $lab -Name 'demo' -Repository 'example/demo' -Dates $dates -NoPlatformsMember)) { $p.Add($x) }
    if (Test-Path -LiteralPath (Join-Path $lab.UserProfile '.agentspace\github')) { $p.Add('A github folder was made, so a token was read') }
    $holding = Get-PcMarkerFiles -Lab $lab
    if ($holding -ne 0) { $p.Add("$holding file(s) of the home hold the token") }
    if (-not $sent) { $p.Add('Not shown: the token could not be put on the standard input') }
    return , $p
  }
}

Use-PvLab -NoCa -Name "PC15 ($sec; state.md#a-projects-github-token): A token already stored is said to be stored, with an empty stderr, its file byte for byte, and the token in no output and no other file:" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries @('{"name":"demo","approved":"2026-11-20","repository":"example/demo"}')
  $file = Save-PcToken -Lab $lab -Project 'demo'
  $hash = Get-CcFileHash $file
  $results = [ordered]@{}
  $judge = {
    param($Run, [bool]$Created)
    $p = Get-PcSuccessProblems -Run $Run -Name 'demo' -Created $Created -Repository 'example/demo' -Token 'stored' -Stderr ''
    if ((Get-CcFileHash $file) -cne $hash) { $p.Add('The token file changed') }
    $holding = Get-PcMarkerFiles -Lab $lab
    if ($holding -ne 0) { $p.Add("$holding file(s) of the home hold the token in the clear") }
    return , $p
  }
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo')
  $results['on a repeat (plant pc8-token-on-stderr)'] = & $judge $r $false
  Set-PcList -Lab $lab -Entries @('{"name":"other","approved":"2026-11-21","repository":"example/other"}')
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo')
  $results['when the project is added again (plant pc8-token-on-stderr)'] = & $judge $r $true
  return $results
}

Use-PvLab -NoCa -Name "PC16 ($sec; state.md#a-projects-github-token): A token file that cannot be used is missing, its line says cannot be used, and the file is as it was (no plant: pc8 writes only a token it can read)" -Body {
  param($lab)
  Set-PcList -Lab $lab -Entries @('{"name":"demo","approved":"2026-11-20","repository":"example/demo"}')
  # The operator makes the folder and the file with their own access rules, and the file's bytes are then spoiled in
  # place, so that its content is the one fault.
  $file = Save-PcToken -Lab $lab -Project 'demo'
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $lab -Path $file), [Text.Encoding]::ASCII.GetBytes("not a token file`n"))
  $hash = Get-CcFileHash $file
  $r = Invoke-PcProject -Lab $lab -Arguments @('create', 'demo')
  $p = Get-PcSuccessProblems -Run $r -Name 'demo' -Created $false -Repository 'example/demo' -Stderr (Get-PcMissingLine -Name 'demo' -CannotBeUsed)
  if ((Get-CcFileHash $file) -cne $hash) { $p.Add('The token file changed') }
  return , $p
}

# --- PC17 and PC18: what the command does not reach, and what adds no project ----------------------------------------

Use-PvLab -NoCa -Name "PC17 ($sec; lease-api.md#the-sign-in-check): Added, repeated and refused, it starts no AWS CLI and no provisioning run (no plant: no plant of this story makes a call)" -Body {
  param($lab)
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'pc' -Answer 'session-expired'
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $e = @{ AGENTSPACE_AWS_CMD = $aws; AGENTSPACE_PROVISION_CMD = $standIn.Path }
  $p = New-PcProblems
  $lines = @(
    @{ Line = @('create', 'demo', '--repository', 'example/demo'); Exit = 0 }
    @{ Line = @('create', 'demo'); Exit = 0 }
    @{ Line = @('create', 'demo', '--platform', 'windows/arm64'); Exit = 2 }
    @{ Line = @('create', 'demo', '--platform', 'linux/amd64'); Exit = 2 }
  )
  foreach ($line in $lines) {
    $r = Invoke-PcProject -Lab $lab -Arguments $line.Line -EnvVars $e
    if ($r.ExitCode -ne $line.Exit) { $p.Add("'project $($line.Line -join ' ')' exited $($r.ExitCode), not $($line.Exit)") }
  }
  $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $lab -Name 'pc'
  if ($calls.Count -ne 0) { $p.Add("The AWS CLI was started $($calls.Count) time(s)") }
  foreach ($x in (Get-PvNoStartProblems -StandIn $standIn)) { $p.Add($x) }
  return , $p
}

Use-PvLab -NoCa -Name "PC18 ($sec; D191 P2): A lease create for a project that is not on the list adds nothing to it:" -Body {
  param($lab)
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $results = [ordered]@{}
  foreach ($arm in @(@{ Key = 'with no projects.json'; Entries = $null }, @{ Key = 'with a list of other projects'; Entries = $script:PcOwnerEntries })) {
    if ($null -ne $arm.Entries) { Set-PcList -Lab $lab -Entries $arm.Entries -PersonWritten }
    $hash = Get-PcListHash -Lab $lab
    # Its exit code, document and state are not this story's, so none of them is asserted.
    $r = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', 'ghost', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
    $p = New-PcProblems
    if ($r.TimedOut -or ($r.Stdout.Length + $r.Stderr.Length) -eq 0) { $p.Add('lease create did not run to an answer') }
    if ((Get-PcListHash -Lab $lab) -cne $hash) { $p.Add('projects.json changed') }
    $results["$($arm.Key) (no plant: no plant makes lease create add a project)"] = $p
  }
  return $results
}

# --- PC19: help ------------------------------------------------------------------------------------------------------

# The help blocks of docs/lease-api.md for the three levels this story changes, each as the text --help MUST print.
function Get-PcHelpBlocks {
  $doc = Join-Path (Join-Path $script:ConformanceRepo 'docs') 'lease-api.md'
  $lines = ([IO.File]::ReadAllText($doc) -replace "`r`n", "`n") -split "`n"
  $blocks = @{}
  $level = $null
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -cmatch '\A#{2,4} ') { $level = if ($lines[$i] -cmatch '\A### (agentspace(?: project(?: create)?)?)\z') { $Matches[1] } else { $null }; continue }
    if ($lines[$i] -ceq '**Help:**' -and $level) {
      $j = $i + 1
      while ($j -lt $lines.Count -and $lines[$j] -cne '```') { $j++ }
      $sb = [Text.StringBuilder]::new()
      for ($k = $j + 1; $k -lt $lines.Count -and $lines[$k] -cne '```'; $k++) { [void]$sb.Append($lines[$k]).Append("`n") }
      $blocks[$level] = $sb.ToString()
      $level = $null
    }
  }
  return $blocks
}

Use-PvLab -NoCa -Name "PC19 (lease-api.md#agentspace; lease-api.md#agentspace-project; $sec; lease-api.md#command-lines): Help is byte for byte the doc's block, exit 0, with an empty stderr and nothing done:" -Body {
  param($lab)
  $blocks = Get-PcHelpBlocks
  $cases = @(
    @{ Line = @('--help'); Level = 'agentspace' }
    @{ Line = @('-h'); Level = 'agentspace' }
    @{ Line = @('--help', 'project'); Level = 'agentspace' }
    @{ Line = @('project', '--help'); Level = 'agentspace project' }
    @{ Line = @('project', '-h'); Level = 'agentspace project' }
    @{ Line = @('project', '--help', 'frob'); Level = 'agentspace project' }
    @{ Line = @('project', 'create', '--help'); Level = 'agentspace project create' }
    @{ Line = @('project', 'create', '-h'); Level = 'agentspace project create' }
    # Keys of an ordered dictionary ignore case, so no two lines here may differ only in case.
    @{ Line = @('PROJECT', 'CREATE', 'Demo', '-H'); Level = 'agentspace project create' }
    @{ Line = @('project', 'create', 'demo', '--help'); Level = 'agentspace project create' }
    @{ Line = @('project', 'create', 'demo', '--repository', '-h'); Level = 'agentspace project create' }
  )
  $results = [ordered]@{}
  foreach ($case in $cases) {
    $r = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments $case.Line
    $p = New-PcProblems
    if (-not $blocks[$case.Level]) { $p.Add("docs/lease-api.md has no help block for '$($case.Level)'") }
    else {
      $want = [Text.UTF8Encoding]::new($false).GetBytes($blocks[$case.Level])
      if ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
      if ($r.StderrBytes.Length -ne 0) { $p.Add("Stderr holds $($r.StderrBytes.Length) bytes") }
      if (-not [Linq.Enumerable]::SequenceEqual([byte[]]$r.StdoutBytes, [byte[]]$want)) { $p.Add("Stdout is $($r.StdoutBytes.Length) bytes and not the doc's $($want.Length)") }
    }
    if ((Get-PcListHash -Lab $lab) -cne 'absent') { $p.Add('A projects.json was made') }
    $results["$(Format-ConformanceLine $case.Line) prints the help of '$($case.Level)' (no plant: no plant edits the help)"] = $p
  }
  return $results
}

# --- PC20: two at once ------------------------------------------------------------------------------------------------

Use-PvLab -NoCa -Name "PC20 (state.md#the-host-registry-lock; $sec): Two project creates of different names started at once are both listed after, five times over, each entry keeping its repository (plant pc9-drops-members)" -Body {
  param($lab)
  $p = New-PcProblems
  $names = [System.Collections.Generic.List[string]]::new()
  foreach ($round in 1..5) {
    $pair = @("left$round", "right$round")
    $runs = @(foreach ($name in $pair) { Start-PcProcess -Lab $lab -Arguments @('create', $name, '--repository', "example/$name") })
    foreach ($run in $runs) { try { $run.Process.StandardInput.Close() } catch { } }
    for ($i = 0; $i -lt 2; $i++) {
      $r = Wait-PcProcess -Started $runs[$i] -TimeoutSeconds 60
      foreach ($x in (Get-PcSuccessProblems -Run $r -Name $pair[$i] -Created $true -Repository "example/$($pair[$i])" -Stderr (Get-PcMissingLine -Name $pair[$i]))) { $p.Add("$($pair[$i]): $x") }
      $names.Add($pair[$i])
    }
    $doc = Get-PcList -Lab $lab
    foreach ($name in $names) {
      $entries = Get-PcEntries -Doc $doc -Name $name
      if ($entries.Count -ne 1) { $p.Add("After round $round the list holds $($entries.Count) entries of $name") }
      elseif ($entries[0]['repository'] -cne "example/$name") { $p.Add("After round $round the entry $name has lost its repository") }
    }
    if ($p.Count -gt 0) { break }
  }
  foreach ($x in (Get-PcListFormProblems -Lab $lab)) { $p.Add($x) }
  return , $p
}

Exit-ConformanceRun
