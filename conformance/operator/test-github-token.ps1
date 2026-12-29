#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `github-token` command (docs/operator.md, "github-token"; docs/state.md,
# "A project's GitHub token"; D181 G3, G4 and G7; D182 L4; docs/conformance.md, "v1.10-T01-S04's cases and plants").
# Card #0490 (E1.10-T01-S04). The program under test is the one AGENTSPACE_OPERATOR_CMD names; unset, it
# takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# What it does: it runs the operator in a throwaway home (the harness's), with a project list this file
# writes, and a made-up token on stdin or in an argument, and judges the exit code, stdout, stderr, what the
# home holds afterwards and what the one file a stored token makes holds. It never reads the program's output
# into a reason: a reason names what differs and counts, and the planted token is never printed.
#
# Cases (the IDs are this file's own, in each result's name):
#   G1   A token in an argument is refused for `github-token`, for another command, and for no command, with
#        the one line on stderr, nothing on stdout and nothing echoed, in the forms `-Project <token>`,
#        `-Project=<token>`, a bare word and a classic prefix (ghp_).
#   G2   `github-token` with no -Project, `-Project` given to `ca` and `-Remove` given to `ca` are refused.
#   G3   A project the list does not name is refused; a project with no repository is refused, even with a
#        token piped, and nothing is stored.
#   G4   With no text on stdin the prompt is printed whole and exactly, then the no-token line, exit 1.
#   G5   A near token (a prefix before it, a space or a hyphen after it, a classic prefix, none at all) is
#        refused with the shape line, the prompt on stdout, nothing echoed and nothing stored.
#   G6   `-Remove` with nothing stored says so, exit 0.
#   G7   A token on stdin is stored: the prompt and the success line, exit 0, one file under the github
#        folder; the file holds no copy of the token, nor its blob, as UTF-8 or UTF-16LE (the blob is the
#        hex of the file's `token_dpapi_hex`, decoded), and its blob is not machine scope.
#   G8   `-Remove` after the store says it removed the token, the file is gone, and a second `-Remove` says
#        none is stored.
#   G9   Nothing the run printed, and no file the home holds, holds the planted token.
#   G10  The command starts no AWS CLI, ssh or scp program.
# Not shown here, since the program has no command that reads a stored token back: a token stored under
# another Windows user or a changed file not reading, the machine-scope check, the entropy, the access rules
# and the debug text. The crate's tests show them (crates/agentspace-state/tests/github_token.rs).
# Not shown here either: that a refusal of the command line, the project list or `-Remove` never reads stdin,
# since the harness closes stdin at once; crates/agentspace-operator/tests/github_token.rs holds it open.
#
# Each case carries its plant tag in the form scripts\plant-verdict.ps1 reads, `(plant <id>-<name>)`,
# `(plants <id>-<name>, <id>-<name>)` or `(no plant: <why>)`, each tag under 32 characters. The plants are
# one edit under crates\ each; their table is in docs/conformance.md, "v1.10-T01-S04's cases and plants":
#   gt1-arg-token       The refusal of a token on the command line is removed.
#   gt2-no-prefix       A text without github_pat_ is taken for a token.
#   gt3-no-repository   The check for a repository in the project list is removed.
#   gt4-remove-keeps    -Remove says it removed the token and deletes nothing.
#   gt9-echo-input      The refusal of a bad shape echoes the text it was given.
#   gt10-plain-file     The stored hex is of the plaintext, not of the encrypted blob.
# gt5 to gt8 and gt11 have no result here.
#
# This file runs on Windows alone: the harness ends a run elsewhere with its one SKIPPED line.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-github-token.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#github-token'

# The marker every made-up token holds. A token is built as github_pat_ and the marker and a suffix.
$core = '11S04TESTMARKER'
function Get-GtToken([string]$Suffix) { 'github_pat_' + $core + $Suffix + ('x' * 24) }

$script:GtRuns = [System.Collections.Generic.List[object]]::new()

# One run of the program, kept for the final search.
function Invoke-GtRun {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][hashtable]$Trip, [Parameter(Mandatory)][string[]]$Arguments, [string]$InputText = '')
  $run = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $Lab -Arguments $Arguments -InputJson $InputText -Environment $Trip -TimeoutSeconds 90
  $script:GtRuns.Add($run)
  return $run
}

# Text with CRLF made LF.
function Get-GtText([string]$Text) { $Text -replace "`r`n", "`n" }

# Whether bytes hold the needle as UTF-8 or as UTF-16LE. Latin-1 maps a byte to a character, so a search of
# the characters is a search of the bytes.
function Test-GtHolds {
  param([byte[]]$Bytes, [string]$Needle)
  if (-not $Bytes -or $Bytes.Length -eq 0) { return $false }
  $text = [Text.Encoding]::Latin1.GetString($Bytes)
  foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
    if ($text.Contains([Text.Encoding]::Latin1.GetString($encoding.GetBytes($Needle)))) { return $true }
  }
  return $false
}

# The prompt of the command for a project and its repository, as operator.md prints it.
function Get-GtPrompt([string]$Project, [string]$Owner, [string]$Name) {
  $lines = @(
    "Make a fine-grained GitHub token for $Owner/$Name at:",
    "https://github.com/settings/personal-access-tokens/new?name=$Project&description=agentspace+hosts+of+$Project&target_name=$Owner&expires_in=366&contents=write&pull_requests=write&issues=write&workflows=write&statuses=read&metadata=read",
    "Under `"Repository access`", choose `"Only select repositories`" and pick $Owner/${Name}: the link cannot pick it.",
    'Then paste the token here and press Enter, or pipe it to this command.'
  )
  return (($lines -join "`n") + "`n")
}

# Adds a problem for each way a run is not the refusal meant: exit 1, the given stdout, and the one line.
function Add-GtRefusalProblems {
  param($Problems, $Run, [string]$Message, [string]$Stdout = '', [string]$Label)
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out") }
  elseif ($Run.ExitCode -ne 1) { $Problems.Add("${Label}: exit $($Run.ExitCode), not 1") }
  if ((Get-GtText $Run.Stdout) -cne $Stdout) { $Problems.Add("${Label}: stdout is not the expected text") }
  if ((Get-GtText $Run.Stderr) -cne ($Message + "`n")) { $Problems.Add("${Label}: stderr is not the one line expected") }
  if ((Test-GtHolds $Run.StdoutBytes $core) -or (Test-GtHolds $Run.StderrBytes $core)) { $Problems.Add("${Label}: the output holds the planted token") }
}

function Write-GtResult {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][AllowEmptyCollection()][System.Collections.Generic.List[string]]$Problems)
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
}

$argumentRefusal = 'agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.'
$noToken = 'agentspace: No token was given on stdin. Nothing was stored.'
$badShape = 'agentspace: That is not a fine-grained GitHub token, which starts with github_pat_ and holds only letters, digits and underscores. Nothing was stored.'

$h = New-ConformanceHome
try {
  $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
  $stateDir = Join-Path $h.UserProfile '.agentspace'
  $githubDir = Join-Path $stateDir 'github'
  $projectsPath = Join-Path $stateDir 'projects.json'
  $list = '{"version":0,"projects":[{"name":"demo","approved":"2026-12-17","repository":"example-owner/demo-repo"},{"name":"shape","approved":"2026-12-17","repository":"example-owner/shape-repo"},{"name":"form","approved":"2026-12-17","repository":"example-owner/form-repo"},{"name":"norepo","approved":"2026-12-17"}]}' + "`n"
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $h -Path $projectsPath), [Text.UTF8Encoding]::new($false).GetBytes($list))

  $token = Get-GtToken 'A'

  # ---- G1: a token in an argument is refused, whatever the command ----
  $p = [System.Collections.Generic.List[string]]::new()
  $classic = 'ghp_' + $core + 'abcdefghijklmnopqrstuvwxyz'
  $lines = @(
    @('github-token', '-Project', $token),
    @('github-token', '-Project', $token, '-Remove'),
    @('github-token', $token),
    @('github-token', "-Project=$token"),
    @('github-token', '-Project', "x$token"),
    @('status', '-Host', $token),
    @('status', '-Host', 'demo', $token),
    @($token),
    @("-Project=$token"),
    @('bogus-command', $token),
    @('github-token', '-Project', $classic),
    @($classic)
  )
  $number = 0
  foreach ($line in $lines) {
    $number++
    $r = Invoke-GtRun $h $trip $line
    Add-GtRefusalProblems $p $r $argumentRefusal '' "Line $number"
  }
  if (Test-Path -LiteralPath $githubDir) { $p.Add('A github folder was made') }
  Write-GtResult "${sec}: G1 A token given as an argument is refused with exit 1, the one line and nothing echoed, for github-token, for another command and for none (plant gt1-arg-token)" $p

  # ---- G2: what github-token needs, and what -Project and -Remove apply to ----
  $p = [System.Collections.Generic.List[string]]::new()
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token')) 'agentspace: github-token needs -Project <project>.' '' 'No -Project'
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('ca', '-Project', 'demo')) 'agentspace: -Project does not apply to ca.' '' '-Project to ca'
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('ca', '-Remove')) 'agentspace: -Remove does not apply to ca.' '' '-Remove to ca'
  Write-GtResult "${sec}: G2 github-token without -Project, and -Project or -Remove given to ca, are each refused with exit 1 and their own line (no plant: no plant of this story edits these checks)" $p

  # ---- G3: the project list ----
  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'ghost') ($token + "`n")
  Add-GtRefusalProblems $p $r 'agentspace: Project ghost is not in the project list.' '' 'A project not listed'
  Write-GtResult "${sec}: G3a A project the list does not name is refused with exit 1 and its own line, though a token is piped (no plant: no plant removes the listing check)" $p

  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'norepo') ($token + "`n")
  Add-GtRefusalProblems $p $r 'agentspace: Project norepo has no repository in the project list. Add "repository": "<owner>/<name>" to its entry first.' '' 'A project with no repository'
  if (Test-Path -LiteralPath (Join-Path $githubDir 'norepo.json')) { $p.Add('A token was stored for a project with no repository') }
  Write-GtResult "${sec}: G3b A project with no repository is refused with exit 1 and its own line, though a token is piped, and nothing is stored (plant gt3-no-repository)" $p

  # ---- G4: the prompt, and no token on stdin ----
  $demoPrompt = Get-GtPrompt 'demo' 'example-owner' 'demo-repo'
  $p = [System.Collections.Generic.List[string]]::new()
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token', '-Project', 'demo') '') $noToken $demoPrompt 'An empty stdin'
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token', '-Project', 'demo') "`n") $noToken $demoPrompt 'A line feed alone'
  Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token', '-Project', 'demo') "`r`n") $noToken $demoPrompt 'A carriage return and a line feed'
  Write-GtResult "${sec}: G4 With nothing on stdin the prompt is printed whole, naming the repository and the link, then the no-token line, exit 1 and nothing stored (no plant: no plant edits the prompt)" $p

  # ---- G5: near tokens are refused, not echoed and not stored ----
  $shapePrompt = Get-GtPrompt 'shape' 'example-owner' 'shape-repo'
  $p = [System.Collections.Generic.List[string]]::new()
  $prefixed = @{ 'A prefix before the token' = "x$token"; 'A classic prefix' = $classic; 'No prefix' = "${core}noprefix1234"; 'A prefix alone' = 'github_pat_' }
  foreach ($label in $prefixed.Keys) {
    Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token', '-Project', 'shape') ($prefixed[$label] + "`n")) $badShape $shapePrompt $label
  }
  if (Test-Path -LiteralPath (Join-Path $githubDir 'shape.json')) { $p.Add('A text with no prefix was stored') }
  Write-GtResult "${sec}: G5a A text that does not start with github_pat_, and a bare prefix, are each refused with the shape line, the prompt on stdout, nothing echoed and nothing stored (plants gt2-no-prefix, gt9-echo-input)" $p

  $p = [System.Collections.Generic.List[string]]::new()
  $formPrompt = Get-GtPrompt 'form' 'example-owner' 'form-repo'
  $spoiled = @{ 'Text after the token' = "$token trailing"; 'A hyphen after the token' = "$token-more"; 'A word' = 'not-a-token' }
  foreach ($label in $spoiled.Keys) {
    Add-GtRefusalProblems $p (Invoke-GtRun $h $trip @('github-token', '-Project', 'form') ($spoiled[$label] + "`r`n")) $badShape $formPrompt $label
  }
  if (Test-Path -LiteralPath (Join-Path $githubDir 'form.json')) { $p.Add('A text that is not a token was stored') }
  Write-GtResult "${sec}: G5b A prefixed text with a space or a hyphen in it, and a word, are each refused with the shape line, nothing echoed and nothing stored (plant gt9-echo-input)" $p

  # ---- G6: -Remove with nothing stored ----
  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'demo', '-Remove')
  if ($r.TimedOut) { $p.Add('It timed out') }
  elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  if ((Get-GtText $r.Stdout) -cne "No GitHub token is stored for demo.`n") { $p.Add('Stdout is not the none-stored line') }
  if ($r.Stderr.Trim().Length -gt 0) { $p.Add('Stderr is not empty') }
  if (Test-Path -LiteralPath $githubDir) { $p.Add('A github folder was made') }
  Write-GtResult "${sec}: G6 -Remove with no token stored says so, exits 0 and makes nothing (no plant: a plant that reports a removal and deletes nothing is shown by G8)" $p

  # ---- G7: a token on stdin is stored, encrypted ----
  $demoFile = Join-Path $githubDir 'demo.json'
  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'demo') ($token + "`n")
  if ($r.TimedOut) { $p.Add('It timed out') }
  elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  $text = Get-GtText $r.Stdout
  if (-not $text.StartsWith($demoPrompt, [StringComparison]::Ordinal)) { $p.Add('Stdout does not start with the prompt') }
  else {
    $rest = $text.Substring($demoPrompt.Length)
    if ($rest -cnotmatch '^Stored the GitHub token of demo, encrypted for this Windows user, on \d{4}-\d{2}-\d{2}\.\n$') { $p.Add('The line after the prompt is not the success line') }
  }
  if ($r.Stderr.Trim().Length -gt 0) { $p.Add('Stderr is not empty') }
  if (-not (Test-Path -LiteralPath $demoFile -PathType Leaf)) { $p.Add('No file was made for the project') }
  Write-GtResult "${sec}: G7a A token on stdin is stored: the prompt and the success line, exit 0, and one file for the project (no plant: no plant stops the store)" $p

  $p = [System.Collections.Generic.List[string]]::new()
  if (Test-Path -LiteralPath $demoFile -PathType Leaf) {
    $bytes = [IO.File]::ReadAllBytes($demoFile)
    if (Test-GtHolds $bytes $core) { $p.Add('The file holds the planted token') }
    $doc = ConvertFrom-ConformanceJson ([Text.Encoding]::UTF8.GetString($bytes))
    $hex = if ($doc -and $doc.ContainsKey('token_dpapi_hex')) { [string]$doc['token_dpapi_hex'] } else { '' }
    if ($hex -cnotmatch '^([0-9a-f]{2})+$') { $p.Add('The file has no blob of lowercase hex') }
    else {
      $blob = [Convert]::FromHexString($hex)
      if (Test-GtHolds $blob $core) { $p.Add('The blob holds the planted token') }
    }
  } else { $p.Add('There is no file to read') }
  Write-GtResult "${sec}: G7b The stored file and its decoded blob hold no copy of the token, as UTF-8 or as UTF-16LE (plant gt10-plain-file)" $p

  $p = [System.Collections.Generic.List[string]]::new()
  if (Test-Path -LiteralPath $demoFile -PathType Leaf) {
    $doc = ConvertFrom-ConformanceJson ([IO.File]::ReadAllText($demoFile))
    $hex = if ($doc -and $doc.ContainsKey('token_dpapi_hex')) { [string]$doc['token_dpapi_hex'] } else { '' }
    if ($hex -cmatch '^([0-9a-f]{2}){44,}$') {
      $blob = [Convert]::FromHexString($hex)
      $flags = [BitConverter]::ToUInt32($blob, 40)
      if (($flags -band 4) -ne 0) { $p.Add('The blob is machine scope') }
    } else { $p.Add('The file has no blob of 44 bytes or more') }
  } else { $p.Add('There is no file to read') }
  Write-GtResult "${sec}: G7c The stored blob is for this Windows user alone, not the machine (no plant: the reader's check of the flag is gt6, which the crate's tests show)" $p

  # ---- G8: -Remove after a store ----
  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'demo', '-Remove')
  if ($r.TimedOut) { $p.Add('It timed out') }
  elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  if ((Get-GtText $r.Stdout) -cne "Removed the GitHub token of demo.`n") { $p.Add('Stdout is not the removed line') }
  if ($r.Stderr.Trim().Length -gt 0) { $p.Add('Stderr is not empty') }
  if (Test-Path -LiteralPath $demoFile) { $p.Add('The file is still there') }
  Write-GtResult "${sec}: G8a -Remove after a store says it removed the token, exits 0 and deletes the file (plant gt4-remove-keeps)" $p

  $p = [System.Collections.Generic.List[string]]::new()
  $r = Invoke-GtRun $h $trip @('github-token', '-Project', 'demo', '-Remove')
  if ($r.TimedOut) { $p.Add('It timed out') }
  elseif ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  if ((Get-GtText $r.Stdout) -cne "No GitHub token is stored for demo.`n") { $p.Add('Stdout is not the none-stored line') }
  Write-GtResult "${sec}: G8b A second -Remove says that no token is stored (plant gt4-remove-keeps)" $p

  # ---- G9: nothing holds the planted token ----
  $p = [System.Collections.Generic.List[string]]::new()
  $holding = 0
  foreach ($run in $script:GtRuns) {
    if ((Test-GtHolds $run.StdoutBytes $core) -or (Test-GtHolds $run.StderrBytes $core)) { $holding++ }
  }
  if ($holding -gt 0) { $p.Add("$holding of $($script:GtRuns.Count) runs printed the planted token") }
  $heldBy = 0
  foreach ($file in @(Get-ChildItem -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $h.UserProfile) -Recurse -File -Force -ErrorAction SilentlyContinue)) {
    $content = $null
    try { $content = [IO.File]::ReadAllBytes($file.FullName) }
    catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
    catch { throw 'A file of the home could not be read, so nothing shows what it holds' }
    if (Test-GtHolds $content $core) { $heldBy++ }
  }
  if ($heldBy -gt 0) { $p.Add("$heldBy files of the home hold the planted token") }
  Write-GtResult "${sec}: G9 No output of any run, and no file the home holds, holds the planted token, as UTF-8 or as UTF-16LE (plants gt1-arg-token, gt9-echo-input)" $p

  # ---- G10: no AWS, ssh or scp ----
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($n in 'aws', 'ssh', 'scp') {
    $log = Join-Path $h.Root "standins\$n-tripwire-calls.log"
    if ((Get-StandInCallCount -Log $log) -gt 0) { $p.Add("github-token started the $n program") }
  }
  Write-GtResult "${sec}: G10 github-token starts no AWS CLI, ssh or scp (no plant: no plant makes a call)" $p
} catch {
  $why = ((ConvertTo-ConformanceMasked $_.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-github-token.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
