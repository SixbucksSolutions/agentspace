#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check of how the suite looks for a user's or a computer's name (E1.18-T01-S02, #0630;
# docs/conformance.md, "The shared mask"): conformance/name-common.ps1's two rules, and the two masks that use
# the second one.
#   The check rule, Test-ConformanceNameIn: a name is in a text when it stands there with no letter and no digit
#   beside it. The user `agent` MUST NOT be found in "agentspace", and MUST be found as a word and as a folder.
#   The mask rule, Get-ConformanceNameMaskPattern: every occurrence of a name is hidden, whatever is beside it,
#   but for one inside the word agentspace. A mask MUST NOT hide less of a real name than it did before #0630.
# Each rule has one table of rows, a text and what the rule MUST answer. The table is run against:
#   - The rule itself, one result a row.
#   - For the mask rule, the suite's mask (mask-common.ps1, through the harness) in a child pwsh whose user,
#     profile and computer are made up, and the live mask (scripts/live/mask.ps1) in a child, given the names by
#     -Literals. The live mask is a process tool, which a conformance file MUST NOT depend on: it is the subject
#     here, loaded in a child alone, and no reason of this file passes through it.
#   - Loosened copies of the rule, which this file holds. Each MUST fail the table, or the table shows nothing.
# "Hides less than before" is computed, over many made-up names and texts: every occurrence that the rule before
# #0630 hid (the escaped name, IgnoreCase) MUST be hidden by the new one, unless it lies inside agentspace.
# Each mask copied to another folder without name-common.ps1, or with one that lacks the rule, MUST NOT load,
# whatever the caller's $ErrorActionPreference is, and the live one MUST name the missing file and no path.
#
# Every name and text here is made up. A name is planted in a child's environment alone, never in this process's,
# and this file ends no process but a child of its own that outlives its time limit, through the object it holds
# (Start-ConformanceProcess). It writes only in one folder of its own in the temp folder, removed at the end. It
# runs no program under test and makes no home, so it is platform-neutral and runs on linux/arm64 as on Windows.
#
# The plants (conformance/lease-cli/plants/patches/nw1.patch to nw4.patch; plants/README.md): nw1, the check looks
# anywhere; nw2, the mask hides whole words alone; nw3, the mask hides agentspace too; nw4, each mask goes on
# without name-common.ps1. Each result names the plants it fails on.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-name-as-a-word.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
# Off Windows this file runs without TEMP, so the harness's own check is asked on Windows alone.
if ($IsWindows) { Assert-ConformanceCanRun }

$sec = 'conformance.md#the-shared-mask'
$nw1 = 'nw1-check-looks-anywhere'
$nw2 = 'nw2-mask-whole-words-alone'
$nw3 = 'nw3-mask-hides-agentspace'
$nw4 = 'nw4-mask-goes-on'

# One result, with its plants' tag, or why it has none.
function Write-NameResult([string]$What, [string[]]$Plants, [string]$NoPlant, [string]$Problem) {
  $tag = if ($Plants.Count -eq 1) { "(plant $($Plants[0]))" } elseif ($Plants.Count -gt 1) { "(plants $($Plants -join ', '))" } else { "(no plant: $NoPlant)" }
  if ($Problem) { Write-ConformanceResult -Name "${sec}: $What $tag" -Status FAIL -Reason $Problem }
  else { Write-ConformanceResult -Name "${sec}: $What $tag" -Status PASS }
}

# The check rule's table: what the row shows, the text, the name, and whether the name is in it.
$checkRows = @(
  , @('a name alone', 'agent', 'agent', $true)
  , @('a name in capitals', 'It belongs to AGENT here', 'agent', $true)
  , @('a real-looking name in another case', 'It belongs to planteduser99 here', 'PlantedUser99', $true)
  , @('a name at the start', 'agent could not write', 'agent', $true)
  , @('a name at the end', 'It belongs to agent', 'agent', $true)
  , @('a name in quotes', "The user 'agent' has it", 'agent', $true)
  , @('a name before a full stop', 'It belongs to agent.', 'agent', $true)
  , @('a name between underscores', 'x_agent_y', 'agent', $true)
  , @('a name between hyphens', 'x-agent-y', 'agent', $true)
  , @('a folder of a Windows path', 'C:\Users\agent\.agentspace\leases', 'agent', $true)
  , @('a folder of a Unix path', '/home/agent/.agentspace', 'agent', $true)
  , @('a name after agentspace', 'agentspace for agent', 'agent', $true)
  , @('a name after three words that hold it', 'agentspace agents xagent agent', 'agent', $true)
  , @('a name that holds a full stop', 'It belongs to planted.user, it says', 'planted.user', $true)
  , @('a computer name with a hyphen', 'agent@PLANTED-PC7', 'planted-pc7', $true)
  , @('a name of two letters', 'The user al has it', 'al', $true)
  , @('a name beside a profile of agentspace', 'agent-linux for agent', 'agent', $true)
  , @('a name with a profile of agentspace joined to it', 'agent-linux-agent', 'agent', $true)
  , @('a name that is a profile of agentspace', 'It belongs to Agent-Linux', 'agent-linux', $true)
  , @('a name that holds a profile of agentspace', 'It belongs to agent-linux-7', 'agent-linux-7', $true)
  , @('a name with a hyphen that is no profile', 'It is agent-laptop', 'agent', $true)
  , @('a name after letters outside ASCII', "$([char]0x130)$([char]0x130) agent", 'agent', $true)
  , @('agent in agentspace', 'agentspace', 'agent', $false)
  , @('agent in Agentspace', 'Agentspace cannot do that', 'agent', $false)
  , @('agent in a variable of agentspace', 'AGENTSPACE_STATE_DIR', 'agent', $false)
  , @('agent in the folder .agentspace', 'C:\Users\someone\.agentspace\leases', 'agent', $false)
  , @('agent in the profiles of agentspace', "Profile 'agent-windows' is not supported; agentspace supports Agent-Linux", 'agent', $false)
  , @('agent in agents', 'two agents', 'agent', $false)
  , @('agent before a digit', 'agent7', 'agent', $false)
  , @('agent after a digit', '7agent', 'agent', $false)
  , @('agent after a letter', 'xagent', 'agent', $false)
  , @('agent after a letter outside ASCII', "$([char]0xE9)agent", 'agent', $false)
  , @('agent before a letter outside ASCII', "agent$([char]0xE9)", 'agent', $false)
  , @('a name whose full stop is another character', 'plantedxuser', 'planted.user', $false)
  , @('a name that is not there', 'nothing of the kind', 'agent', $false)
  , @('an empty name', 'agentspace', '', $false)
  , @('a missing name', 'agentspace', $null, $false)
  , @('an empty text', '', 'agent', $false)
  , @('a missing text', $null, 'agent', $false)
)
# A row's plants: a name inside another word is what a check that looks anywhere finds.
$checkInside = 'agent in agentspace', 'agent in Agentspace', 'agent in a variable of agentspace', 'agent in the folder .agentspace', 'agent in the profiles of agentspace', 'agent in agents',
  'agent before a digit', 'agent after a digit', 'agent after a letter', 'agent after a letter outside ASCII', 'agent before a letter outside ASCII'

# The mask rule's table: what the row shows, the name, the text, the text masked, and the plants it fails on.
$hidden = '<literal>'
$maskRows = @(
  , @('a name alone', 'agent', 'agent', $hidden, @())
  , @('a name in capitals', 'agent', 'for AGENT here', "for $hidden here", @())
  , @('a folder of a path', 'agent', 'C:\Users\agent\x', "C:\Users\$hidden\x", @())
  , @('a letter after the name', 'agent', 'agentx', "${hidden}x", @($nw2))
  , @('a letter before the name', 'agent', 'xagent', "x$hidden", @($nw2))
  , @('an s after the name', 'agent', 'agents', "${hidden}s", @($nw2))
  , @('a digit after the name', 'agent', 'agent7', "${hidden}7", @($nw2))
  , @('most of agentspace and no more', 'agent', 'agentspac', "${hidden}spac", @($nw2))
  , @('the name after agentspace, with nothing between', 'agent', 'agentspaceagent', "agentspace$hidden", @($nw2, $nw3))
  , @('the name before agentspace, with nothing between', 'agent', 'agentagentspace', "${hidden}agentspace", @($nw2, $nw3))
  , @('agentspace', 'agent', 'agentspace', 'agentspace', @($nw3))
  , @('Agentspace in an error', 'agent', 'AgentspaceError', 'AgentspaceError', @($nw3))
  , @('AGENTSPACE in a variable', 'agent', 'AGENTSPACE_CMD', 'AGENTSPACE_CMD', @($nw3))
  , @('a host of agentspace', 'agent', 'agentspace-host-x', 'agentspace-host-x', @($nw3))
  , @('agentspace after an underscore', 'agent', 'my_agentspace', 'my_agentspace', @($nw3))
  , @('agentspace for the name', 'agent', 'agentspace for agent', "agentspace for $hidden", @($nw3))
  , @('a real-looking name in another word', 'PlantedUser99', 'xplanteduser99y', "x${hidden}y", @($nw2))
  , @('a real-looking name in the name of a host', 'PlantedUser99', 'agentspace-PlantedUser99s-host', "agentspace-${hidden}s-host", @($nw2))
)
# Rows of the rule itself alone: a child is given its names by its environment, and these need others.
$maskRuleRows = @(
  , @('a name from the end of agentspace', 'space', 'agentspace spaces', "agentspace ${hidden}s", @($nw2, $nw3))
  , @('a name from the middle of agentspace', 'gents', 'agentspace gentsy', "agentspace ${hidden}y", @($nw2, $nw3))
  , @('a name that is in agentspace twice', 'e', 'agentspace me', "agentspace m$hidden", @($nw2, $nw3))
  , @('a name that is agentspace', 'AgentSpace', 'my agentspace, agentspaces', "my $hidden, ${hidden}s", @($nw2))
  , @('a name that holds agentspace', 'agentspacer', 'agentspacers', "${hidden}s", @($nw2))
  , @('a name that holds a full stop', 'planted.user', 'xplanted.user plantedxuser', "x$hidden plantedxuser", @($nw2))
  , @('an empty name', '', 'agentspace for agent', 'agentspace for agent', @())
)

# The indexes of a table's rows that an implementation answers wrongly. The implementation takes a text and a name.
function Get-WrongCheckRows([scriptblock]$Rule) {
  @(for ($i = 0; $i -lt $checkRows.Count; $i++) { if ([bool](& $Rule $checkRows[$i][1] $checkRows[$i][2]) -ne $checkRows[$i][3]) { $i } })
}
function Get-WrongMaskRows([object[]]$Rows, [scriptblock]$Mask) {
  @(for ($i = 0; $i -lt $Rows.Count; $i++) { if ([string](& $Mask $Rows[$i][2] $Rows[$i][1]) -cne $Rows[$i][3]) { $i } })
}

# What a wrong row answers, for a reason. The names and the texts are this file's own.
function Format-Rows([object[]]$Rows, [int[]]$Wrong) { 'Wrong for: ' + (($Wrong | ForEach-Object { $Rows[$_][0] }) -join '; ') }

# A mask made of a rule that gives the pattern of a name.
function New-PatternMask([scriptblock]$Pattern) {
  { param($Text, $Name) [regex]::Replace([string]$Text, [string](& $Pattern $Name), $hidden, 'IgnoreCase') }.GetNewClosure()
}

# How many of a made-up set of occurrences that the rule before #0630 hid are looked at, and how many of them a
# pattern leaves showing, in whole or in part, though they do not lie inside agentspace.
function Measure-HiddenLess([scriptblock]$Pattern) {
  $names = 'agent', 'space', 'gent', 'ace', 'a', 'e', 'agentspace', 'agents', 'PlantedUser99', 'planted.user', 'PLANTED-PC7', 'PLANTE~1'
  $beside = '', ' ', 'x', '7', "$([char]0xE9)", '_', '-', '\', 'agent', 'AGENT', 'space', 'agentspace', 'Agentspace', 'agentspac'
  $seen = 0
  $less = 0
  foreach ($name in $names) {
    $was = [regex]::new([regex]::Escape($name), 'IgnoreCase')
    $now = [regex]::new([string](& $Pattern $name), 'IgnoreCase')
    foreach ($before in $beside) {
      foreach ($after in $beside + $name) {
        foreach ($text in "$before$name$after", "$before$($name.ToUpperInvariant())$after") {
          $covered = [bool[]]::new($text.Length)
          foreach ($m in $now.Matches($text)) { for ($i = $m.Index; $i -lt $m.Index + $m.Length; $i++) { $covered[$i] = $true } }
          $words = @([regex]::Matches($text, 'agentspace', 'IgnoreCase'))
          foreach ($m in $was.Matches($text)) {
            $inside = $name -ne 'agentspace' -and @($words | Where-Object { $m.Index -ge $_.Index -and $m.Index + $m.Length -le $_.Index + $_.Length }).Count -gt 0
            if ($inside) { continue }
            $seen++
            for ($i = $m.Index; $i -lt $m.Index + $m.Length; $i++) { if (-not $covered[$i]) { $less++; break } }
          }
        }
      }
    }
  }
  [pscustomobject]@{ Seen = $seen; Less = $less }
}

# The pwsh that runs this file, so that every child runs the same one.
$pwsh = [Environment]::ProcessPath
$base = Join-Path $(if ($IsWindows) { $env:TEMP } else { [IO.Path]::GetTempPath() }) ('agentspace-conformance-name-' + [guid]::NewGuid().ToString('N').Substring(0, 12))

# This file's own folder, checked before it is made and again before it is removed.
function Get-NameBase {
  if ($IsWindows) { return Assert-ConformanceHomeRoot -Root $base }
  if ((Split-Path -Leaf $base) -notmatch '\Aagentspace-conformance-name-[0-9a-f]{12}\z') { throw 'Refusing a folder that is not this file''s own.' }
  $base
}

# Runs a script of this file's in a child, with a made-up user, profile and computer. The child's profile is a
# folder of this file's own, so nothing the child writes there reaches a real one. The folder's name is not the
# user's, so that a mask that forgets one of the two still shows it.
$folderName = 'PlantedFolder42'
function Invoke-NameChild([string]$ScriptFile, [string[]]$ScriptArgs, [string]$User, [string]$Computer) {
  $fake = Join-Path $base $folderName
  $fakeTemp = Join-Path $fake 'Temp'
  New-Item -ItemType Directory -Force -Path $fakeTemp | Out-Null
  # Telemetry off: a pwsh's first start in a new profile takes a mutex that the whole
  # Windows session shares, and two such starts at one moment can wait for each other (#0635).
  $childEnv = [ordered]@{ USERNAME = $User; COMPUTERNAME = $Computer; USERPROFILE = $fake; HOME = $fake; TEMP = $fakeTemp; TMP = $fakeTemp; POWERSHELL_TELEMETRY_OPTOUT = '1' }
  Start-ConformanceProcess -FilePath $pwsh -Arguments (@('-NoProfile', '-NonInteractive', '-File', $ScriptFile) + $ScriptArgs) -ChildEnvironment $childEnv -TimeoutSeconds 120
}

# A mask in a child: gives it the rows' texts and returns the texts masked, or $null when the child gave none.
function Get-ChildMasked([string]$ScriptFile, [string]$MaskFile, [object[]]$Rows, [string]$User, [string]$Computer) {
  $rowsFile = Join-Path $base 'rows.json'
  [IO.File]::WriteAllText($rowsFile, (ConvertTo-Json -Compress -InputObject @($Rows | ForEach-Object { [ordered]@{ name = $_[1]; text = $_[2] } })))
  $r = Invoke-NameChild $ScriptFile @($MaskFile, $rowsFile) $User $Computer
  if ($r.TimedOut -or $r.ExitCode -ne 0) { return $null }
  $got = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ -like 'MASKED|*' } | ForEach-Object { $_.Substring(7) })
  if ($got.Count -ne $Rows.Count) { return $null }
  return , $got
}

# What is wrong with a child's masked rows, or '' when nothing is.
function Get-ChildProblem([object[]]$Rows, $Got) {
  if ($null -eq $Got) { return 'The child gave no masked row for each row' }
  $wrong = @(for ($i = 0; $i -lt $Rows.Count; $i++) { if ($Got[$i] -cne $Rows[$i][3]) { $i } })
  if ($wrong.Count -gt 0) { return Format-Rows $Rows $wrong }
  ''
}

$suiteChild = @'
param([string]$MaskFile, [string]$RowsFile)
$ErrorActionPreference = 'Stop'
. $MaskFile
foreach ($row in @(Get-Content -Raw -LiteralPath $RowsFile | ConvertFrom-Json)) { Write-Output ('MASKED|' + (ConvertTo-ConformanceMasked $row.text)) }
'@
$liveChild = @'
param([string]$MaskFile, [string]$RowsFile)
$ErrorActionPreference = 'Stop'
. $MaskFile
foreach ($row in @(Get-Content -Raw -LiteralPath $RowsFile | ConvertFrom-Json)) { Write-Output ('MASKED|' + (ConvertTo-LiveMasked -Text $row.text -Profiles @() -Literals @($row.name))) }
'@
# Each mask with the names its own process has, and none given to it.
$ownChild = @'
param([string]$MaskFile, [string]$Function)
$ErrorActionPreference = 'Stop'
. $MaskFile
Write-Output ('MASKED|' + (& $Function -Text 'for xplanteduser99x on PLANTED-PC7, in xPlantedFolder42x of agentspace'))
'@
$scopeChild = @'
param([string]$MaskFile, [string]$RowsFile)
$ErrorActionPreference = 'Stop'
$had = $null
$had = @(Get-Variable -Scope Script | ForEach-Object Name)
. $MaskFile
foreach ($v in @(Get-Variable -Scope Script | ForEach-Object Name)) { if ($had -notcontains $v) { Write-Output "SET|$v" } }
Write-Output 'LOADED'
'@
$caughtChild = @'
param([string]$MaskFile)
try { . $MaskFile; Write-Output 'LOADED' } catch { Write-Output ('THROWN|' + ($_.Exception.Message -replace '\s+', ' ')) }
'@
$silentChild = @'
param([string]$MaskFile)
$ErrorActionPreference = 'SilentlyContinue'
. $MaskFile
Write-Output 'LOADED'
'@

try {
  # The check rule.
  $wrong = Get-WrongCheckRows { param($Text, $Name) Test-ConformanceNameIn -Text $Text -Name $Name }
  for ($i = 0; $i -lt $checkRows.Count; $i++) {
    $row = $checkRows[$i]
    $plants = @(if ($checkInside -ccontains $row[0]) { $nw1 })
    $why = if ($row[3]) { 'a check that finds too much finds it too' } else { 'nothing there to find' }
    Write-NameResult "The check $(if ($row[3]) { 'finds' } else { 'does not find' }) $($row[0])" $plants $why $(if ($wrong -contains $i) { 'The check gave the other answer' })
  }
  $loose = [ordered]@{
    'looks anywhere'                      = { param($Text, $Name) $Text -and $Name -and ([string]$Text).IndexOf([string]$Name, [StringComparison]::OrdinalIgnoreCase) -ge 0 }
    'allows a letter or a digit before'   = { param($Text, $Name) $Text -and $Name -and [regex]::IsMatch($Text, [regex]::Escape($Name) + '(?![\p{L}\p{Nd}])', 'IgnoreCase') }
    'allows a letter or a digit after'    = { param($Text, $Name) $Text -and $Name -and [regex]::IsMatch($Text, '(?<![\p{L}\p{Nd}])' + [regex]::Escape($Name), 'IgnoreCase') }
    'knows the letters of ASCII alone'    = { param($Text, $Name) $Text -and $Name -and [regex]::IsMatch($Text, '(?<![A-Za-z0-9])' + [regex]::Escape($Name) + '(?![A-Za-z0-9])', 'IgnoreCase') }
    'finds a name in a profile of agentspace' = { param($Text, $Name) $Text -and $Name -and [regex]::IsMatch($Text, '(?<![\p{L}\p{Nd}])' + [regex]::Escape($Name) + '(?![\p{L}\p{Nd}])', 'IgnoreCase') }
    'takes a hyphen for a letter'         = { param($Text, $Name) $Text -and $Name -and [regex]::IsMatch($Text, '(?<![\p{L}\p{Nd}-])' + [regex]::Escape($Name) + '(?![\p{L}\p{Nd}-])', 'IgnoreCase') }
    'looks at the first occurrence alone' = { param($Text, $Name) $m = [regex]::Match([string]$Text, [regex]::Escape([string]$Name), 'IgnoreCase'); $Name -and $m.Success -and [regex]::new('\G(?<![\p{L}\p{Nd}])' + [regex]::Escape($Name) + '(?![\p{L}\p{Nd}])', 'IgnoreCase').IsMatch($Text, $m.Index) }
  }
  foreach ($copy in $loose.Keys) {
    $n = @(Get-WrongCheckRows $loose[$copy]).Count
    Write-NameResult "The table fails a check that $copy" @() 'the loosened copy is in this file' $(if ($n -eq 0) { 'The loosened copy gave every row''s answer' })
  }

  # The mask rule.
  $newMask = New-PatternMask { param($Name) Get-ConformanceNameMaskPattern -Name $Name }
  $allRows = $maskRows + $maskRuleRows
  $wrong = Get-WrongMaskRows $allRows $newMask
  for ($i = 0; $i -lt $allRows.Count; $i++) {
    Write-NameResult "The mask rule gives its answer for $($allRows[$i][0])" $allRows[$i][4] 'both a tighter and a looser mask give it too' $(if ($wrong -contains $i) { 'The rule hid another part of the text' })
  }
  $wholeWords = { param($Name) if ($Name) { '(?<![\p{L}\p{Nd}])' + [regex]::Escape($Name) + '(?![\p{L}\p{Nd}])' } else { '(?!)' } }
  $before = { param($Name) if ($Name) { [regex]::Escape($Name) } else { '(?!)' } }
  foreach ($copy in @(@('hides whole words alone', $wholeWords), @('hides agentspace too, as the rule before #0630 did', $before))) {
    $n = @(Get-WrongMaskRows $allRows (New-PatternMask $copy[1])).Count
    Write-NameResult "The table fails a mask that $($copy[0])" @() 'the loosened copy is in this file' $(if ($n -eq 0) { 'The loosened copy gave every row''s answer' })
  }
  $new = Measure-HiddenLess { param($Name) Get-ConformanceNameMaskPattern -Name $Name }
  Write-NameResult 'The mask rule hides every occurrence that the rule before #0630 hid, but for one inside agentspace' @($nw2) '' $(if ($new.Seen -lt 1000) { "Only $($new.Seen) occurrences were looked at" } elseif ($new.Less -gt 0) { "$($new.Less) of $($new.Seen) occurrences are not wholly hidden" })
  $words = Measure-HiddenLess $wholeWords
  Write-NameResult 'That comparison fails a mask that hides whole words alone' @() 'the loosened copy is in this file' $(if ($words.Less -eq 0) { 'It called no occurrence less hidden' })

  # The two masks, each in a child.
  New-Item -ItemType Directory -Path (Get-NameBase) | Out-Null
  $repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
  $live = Join-Path $repo 'scripts/live/mask.ps1'
  $files = @{}
  foreach ($s in @(@('suite', $suiteChild), @('live', $liveChild), @('scope', $scopeChild), @('own', $ownChild), @('caught', $caughtChild), @('silent', $silentChild))) {
    $files[$s[0]] = Join-Path $base "child-$($s[0]).ps1"
    [IO.File]::WriteAllText($files[$s[0]], $s[1])
  }
  $harness = Join-Path $PSScriptRoot 'harness.ps1'
  $agentRows = @($maskRows | Where-Object { $_[1] -ceq 'agent' })
  Write-NameResult 'The suite''s mask gives every row''s answer for a user named agent' @($nw2, $nw3) '' (Get-ChildProblem $agentRows (Get-ChildMasked $files['suite'] $harness $agentRows 'agent' 'PLANTED-PC7'))
  Write-NameResult 'The suite''s mask gives every row''s answer for a computer named agent and a real-looking user' @($nw2, $nw3) '' (Get-ChildProblem $maskRows (Get-ChildMasked $files['suite'] $harness $maskRows 'PlantedUser99' 'agent'))
  Write-NameResult 'The live mask gives every row''s answer for names given by -Literals' @($nw2, $nw3) '' (Get-ChildProblem $maskRows (Get-ChildMasked $files['live'] $live $maskRows 'PlantedUser99' 'PLANTED-PC7'))

  foreach ($m in @(@('suite''s', $harness, 'ConvertTo-ConformanceMasked'), @('live', $live, 'ConvertTo-LiveMasked'))) {
    $r = Invoke-NameChild $files['own'] @($m[1], $m[2]) 'PlantedUser99' 'PLANTED-PC7'
    $said = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ -like 'MASKED|*' }) -join ' '
    Write-NameResult "The $($m[0]) mask hides the user, the computer and the profile's folder that its own process has" @($nw2) '' $(if ($said -cne "MASKED|for x${hidden}x on $hidden, in x${hidden}x of agentspace") { 'It left one of the three, or hid more' })
  }

  $r = Invoke-NameChild $files['scope'] @($live) 'PlantedUser99' 'PLANTED-PC7'
  $lines = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ })
  $other = @($lines | Where-Object { $_ -like 'SET|*' -and $_ -notlike 'SET|LiveMask*' } | ForEach-Object { $_.Substring(4) })
  Write-NameResult 'Loading the live mask sets no variable but its own LiveMask names' @() 'no plant sets one' $(if ($lines -notcontains 'LOADED') { "The child did not load it, exit $($r.ExitCode)" } elseif ($other.Count -gt 0) { "It set $($other -join ', ')" })

  # The live mask copied without its other file, and with it.
  $alone = Join-Path $base 'alone'
  $flat = Join-Path $base 'flat'
  $cut = Join-Path $base 'cut'
  New-Item -ItemType Directory -Path $alone, $flat, $cut | Out-Null
  $suite = Join-Path $repo 'conformance/mask-common.ps1'
  foreach ($to in $alone, $cut) { Copy-Item -LiteralPath $suite -Destination (Join-Path $to 'mask-common.ps1') }
  Copy-Item -LiteralPath $live -Destination (Join-Path $cut 'mask.ps1')
  [IO.File]::WriteAllText((Join-Path $cut 'name-common.ps1'), "# A copy that was cut short.`n")
  Copy-Item -LiteralPath $live -Destination (Join-Path $alone 'mask.ps1')
  Copy-Item -LiteralPath $live -Destination (Join-Path $flat 'mask.ps1')
  Copy-Item -LiteralPath (Join-Path $repo 'conformance/name-common.ps1') -Destination (Join-Path $flat 'name-common.ps1')
  $r = Invoke-NameChild $files['caught'] @((Join-Path $alone 'mask.ps1')) 'PlantedUser99' 'PLANTED-PC7'
  $said = @(($r.Stdout -replace "`r", '') -split "`n" | Where-Object { $_ }) -join ' '
  $problem = if ($said -notlike 'THROWN|*') { 'It loaded, or the child said nothing' } elseif (-not $said.Contains('name-common.ps1')) { 'What it threw does not name the missing file' } elseif ($said -match '[\\/]') { 'What it threw holds a path' }
  Write-NameResult 'The live mask copied alone throws, naming the missing file and no path' @($nw4) '' $problem
  foreach ($m in @(@('live', 'mask.ps1'), @('suite''s', 'mask-common.ps1'))) {
    foreach ($place in @(@('alone', $alone), @('with a name-common.ps1 that lacks the rule', $cut))) {
      $r = Invoke-NameChild $files['silent'] @((Join-Path $place[1] $m[1])) 'PlantedUser99' 'PLANTED-PC7'
      Write-NameResult "The $($m[0]) mask copied $($place[0]) ends a caller that carries on after errors" @($nw4) '' $(if ($r.TimedOut -or $r.ExitCode -ne 1 -or $r.Stdout.Contains('LOADED')) { "The caller went on, or did not end with 1: exit $($r.ExitCode)" })
    }
  }
  Write-NameResult 'The live mask copied with name-common.ps1 beside it gives every row''s answer' @($nw2, $nw3) '' (Get-ChildProblem $maskRows (Get-ChildMasked $files['live'] (Join-Path $flat 'mask.ps1') $maskRows 'PlantedUser99' 'PLANTED-PC7'))
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name "${sec}: test-name-as-a-word.ps1 ran to its end without an unexpected error" -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  # Only the folder this file made, and never through a link: Directory.Delete removes a link and not what it names.
  try { if (Test-Path -LiteralPath $base) { [IO.Directory]::Delete((Get-NameBase), $true) } } catch { }
}
if (Test-Path -LiteralPath $base) { Write-ConformanceResult -Name "${sec}: This file's own folder is removed" -Status FAIL -Reason 'It could not be removed' }
Exit-ConformanceRun
