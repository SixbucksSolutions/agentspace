#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of the operator's `tailscale-client` command and of the refusal of a Tailscale secret on any command
# line (docs/operator.md, "tailscale-client", "Command line"; docs/state.md, "The Tailscale client", "Access rules";
# D208 S11; docs/conformance.md, "E1.15-T02-S08's cases and plants"). Card #0562 (E1.15-T02-S08). The program under test
# is the one AGENTSPACE_OPERATOR_CMD names; unset, it takes its default from conformance/defaults.ps1.
#
# What it does: it runs the operator in a throwaway home (the harness's) with made-up secrets of tailscale-common.ps1 on
# stdin or in an argument, and judges the exit code, stdout, stderr and what the home holds afterwards. The AWS CLI, ssh,
# scp and curl are tripwires. **No reason quotes what the program printed**: it names what differs, and a secret by its
# name.
#
# Cases (the IDs are this file's own, in each result's name):
#   TC1  A Tailscale secret in an argument is refused for every command and for none, whatever kind it is and wherever
#        it stands in the argument; with a GitHub token beside it, the GitHub token's line is the one printed.
#   TC2  Every other parameter is refused by name, and the help is the spec's byte for byte.
#   TC3  Nothing on stdin, and an empty line.
#   TC4  A line that is not a client's secret in form.
#   TC5  -Remove with nothing stored, with and without -Quiet.
#   TC6  A store: what is printed, the file's form, what it holds, that its blob is this Windows user's and decrypts to
#        the secret with the spec's entropy alone, and its access rules.
#   TC7  A store over one that is there, and one with AGENTSPACE_STATE_DIR set elsewhere.
#   TC8  -Quiet: a store prints nothing, and a failure still prints.
#   TC9  -Remove: it deletes the file, reads no secret, and removes a file that is not in agentspace's form too.
#   TC10 Nothing that any run printed, and no file of the home, holds one of the made-up secrets.
#   TC11 No run started the AWS CLI, ssh, scp or curl.
#
# Not shown here: the console's echo, which needs a console; that -Remove and a refusal never read stdin, since the
# harness closes stdin at once; a stdout that cannot be written to; and what a run makes of a file another Windows user
# wrote. The crates' tests show what of these can be shown.
#
# This file runs on Windows alone: the harness ends a run elsewhere with its one SKIPPED line.
#
# Run as: pwsh -NoProfile -File conformance/operator/test-tailscale-client.ps1
. (Join-Path $PSScriptRoot 'helpers.ps1')
. (Join-Path $PSScriptRoot 'tailscale-common.ps1')

$ErrorActionPreference = 'Stop'
$sec = 'operator.md#tailscale-client'
$line = 'operator.md#command-line'
$form = 'state.md#the-tailscale-client'

# ---- The texts, from docs/operator.md ----------------------------------------------------------------------------------
$argumentRefusal = 'agentspace: A Tailscale secret MUST NOT be given on the command line. tailscale-client reads it from stdin.'
$gitHubRefusal = 'agentspace: A GitHub token MUST NOT be given on the command line. github-token reads it from stdin.'
$noSecret = 'agentspace: No client''s secret was given on stdin. Nothing was stored.'
$badForm = 'agentspace: That is not a Tailscale client''s secret, which starts with tskey-client- and holds only letters, digits and hyphens. Nothing was stored.'
$prompt = (@(
    'Make an OAuth client in Tailscale''s admin console, under Trust credentials (Credential, then OAuth):',
    'https://console.tailscale.com/admin/settings/trust-credentials',
    'Under Keys, give it Write for Auth Keys alone, and the tag tag:agentspace-gpu alone.',
    'Then paste its secret here and press Enter, or pipe it to this command.'
  ) -join "`n") + "`n"
$help = (@'
Usage: agentspace-operator tailscale-client [-Remove] [-Quiet]

Stores the secret of a Tailscale OAuth client on this laptop, in
%USERPROFILE%\.agentspace\tailscale-client.json, encrypted with DPAPI for this
Windows user alone. There is one for the laptop, for every project. With it, a
new Windows GPU host joins your Tailscale network with nobody clicking, by a
key made for that host, which works once and for 10 minutes. The secret is
read from stdin, one line, never from the command line, and never reaches a
host.

  -Remove  Delete the stored client instead; nothing is read from stdin.
  -Quiet   Print nothing to stdout; failures still print.

Give the client the scope to write auth keys and the tag tag:agentspace-gpu,
each alone. Refuses a secret that does not start with tskey-client-, and one
given on the command line, by every command. The secret is never printed, and
Tailscale is not asked whether it is good.

Exit codes: 0 stored or removed, or nothing to remove; 1 failure.
'@ -replace "`r`n", "`n") + "`n"
$removed = "Removed the Tailscale client.`n"
$noneStored = "No Tailscale client is stored.`n"

# ---- The runs ----------------------------------------------------------------------------------------------------------
$script:TcRuns = [System.Collections.Generic.List[object]]::new()
function New-TcProblems { , [System.Collections.Generic.List[string]]::new() }
function Write-TcResult([string]$Name, $Problems) {
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked (Hide-TsSecrets ($Problems -join '; '))) }
}
# One run of the operator, kept for the search at the end.
function Invoke-TcRun([string[]]$Arguments, [string]$InputText = '', [hashtable]$Extra = @{}) {
  $e = @{}
  foreach ($k in $trip.Keys) { $e[$k] = $trip[$k] }
  foreach ($k in $Extra.Keys) { $e[$k] = $Extra[$k] }
  $run = Invoke-ConformanceProgram -Variable 'AGENTSPACE_OPERATOR_CMD' -ConformanceHome $h -Arguments $Arguments -InputJson $InputText -Environment $e -TimeoutSeconds 90
  $script:TcRuns.Add($run)
  $run
}
# Problems of one run: its exit code, its whole stdout and its whole stderr, byte for byte, and any secret in either.
function Add-TcRunProblems($Problems, $Run, [string]$Label, [int]$Exit, [string]$Stdout, [string]$Stderr) {
  if ($Run.TimedOut) { $Problems.Add("${Label}: it timed out") }
  elseif ($Run.ExitCode -ne $Exit) { $Problems.Add("${Label}: exit $($Run.ExitCode), not $Exit") }
  if ($Run.Stdout -cne $Stdout) { $Problems.Add("${Label}: stdout is not the expected text, of $($Stdout.Length) characters, but one of $($Run.Stdout.Length)") }
  if ($Run.Stderr -cne $Stderr) { $Problems.Add("${Label}: stderr is not the expected text, of $($Stderr.Length) characters, but one of $($Run.Stderr.Length)") }
  foreach ($n in @(@(Find-TsSecrets $Run.StdoutBytes) + @(Find-TsSecrets $Run.StderrBytes) | Sort-Object -Unique)) { $Problems.Add("${Label}: the output holds the $n") }
}
# Problems of a run that MUST have stored nothing where nothing was.
function Add-TcNothingStored($Problems, [string]$Label) {
  if (Test-Path -LiteralPath $file) { $Problems.Add("${Label}: a client was stored"); Remove-TcFile }
  if (@(Get-TsTempFiles $h).Count -gt 0) { $Problems.Add("${Label}: a temporary file was left") }
}
# So that one line that was stored wrongly does not fail the lines after it.
function Remove-TcFile { if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path $file) -Force } }

# ---- The file ------------------------------------------------------------------------------------------------------------
# Problems of a file's access rules: docs/state.md, Access rules, owner-only, its four conditions.
function Add-TcOwnerOnly($Problems, [string]$Path) {
  $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
  $type = [Security.Principal.SecurityIdentifier]
  $rules = [IO.FileSystemAclExtensions]::GetAccessControl([IO.FileInfo]::new($Path))
  if ($rules.GetOwner($type) -ne $sid) { $Problems.Add('The file''s owner is not the user') }
  if (-not $rules.AreAccessRulesProtected) { $Problems.Add('The file''s access rules are not protected from inheritance') }
  $entries = @($rules.GetAccessRules($true, $true, $type))
  if ($entries.Count -ne 1) { $Problems.Add("The file has $($entries.Count) access rules, not one"); return }
  $full = [int][Security.AccessControl.FileSystemRights]::FullControl
  if ($entries[0].AccessControlType -ne [Security.AccessControl.AccessControlType]::Allow -or $entries[0].IdentityReference -ne $sid) { $Problems.Add('The file''s one access rule does not allow the user') }
  elseif (([int]$entries[0].FileSystemRights -band $full) -ne $full) { $Problems.Add('The file''s one access rule is not full control') }
}
# What a blob decrypts to for this Windows user, or $null when it does not decrypt.
function Get-TcPlain([byte[]]$Blob, [AllowNull()][byte[]]$Entropy) {
  try { , [Security.Cryptography.ProtectedData]::Unprotect($Blob, $Entropy, [Security.Cryptography.DataProtectionScope]::CurrentUser) } catch { $null }
}
$entropy = [Text.Encoding]::UTF8.GetBytes('agentspace tailscale client')
# Problems of a stored file that MUST decrypt to a secret.
function Add-TcHoldsSecret($Problems, [string]$Secret, [string]$Label) {
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { $Problems.Add("${Label}: there is no file"); return }
  $blob = Get-TsBlob ([IO.File]::ReadAllText($file))
  if ($null -eq $blob) { $Problems.Add("${Label}: the file is not one line in agentspace's form"); return }
  $plain = Get-TcPlain $blob $entropy
  if ($null -eq $plain) { $Problems.Add("${Label}: the blob does not decrypt for this Windows user with the spec's entropy") }
  elseif ([Text.Encoding]::UTF8.GetString($plain) -cne $Secret) { $Problems.Add("${Label}: the blob decrypts to another text than the secret given") }
}

$h = New-ConformanceHome
try {
  Add-Type -AssemblyName System.Security.Cryptography.ProtectedData
  $trip = Get-OperatorTripwireEnvironment -ConformanceHome $h
  $file = Get-TsFile $h

  # ---- TC1: a secret in an argument ----
  $p = New-TcProblems
  $number = 0
  foreach ($a in @(
      @('tailscale-client', $TsClient), @('tailscale-client', '-Remove', $TsClient), @('tailscale-client', '-Quiet', $TsKey),
      @('provision', '-Host', $TsClient), @('retire', '-Host', 'agentspace', '-Confirm', $TsKey), @('desktop', '-Host', $TsKey), @('github-token', '-Project', $TsClient),
      @('status', '-All', $TsClient), @('ca', $TsKey), @('guard', $TsClient), @('bogus-command', $TsClient), @($TsClient), @($TsKey, '-h')
    )) {
    $number++
    Add-TcRunProblems $p (Invoke-TcRun $a) "Line $number" 1 '' "$argumentRefusal`n"
  }
  Add-TcNothingStored $p 'All of them'
  Write-TcResult "${line}: TC1a a client's secret or a key given as an argument is refused with exit 1, the one line and nothing echoed, for tailscale-client, for seven other commands, for an unknown one and for none, and help beside it is not given (plant ts18-no-argument-guard)" $p

  $p = New-TcProblems
  $number = 0
  foreach ($a in @(@('tailscale-client', "-Secret=$TsClient"), @('tailscale-client', "x$TsClient"), @('provision', "-Host=$TsKey"), @('status', '-Host', "`"$TsClient`""), @("note:$TsKey"))) {
    $number++
    Add-TcRunProblems $p (Invoke-TcRun $a) "Line $number" 1 '' "$argumentRefusal`n"
  }
  Write-TcResult "${line}: TC1b a secret inside an argument, after a parameter's name, a letter, a quote or a colon, is refused the same way (plants ts18-no-argument-guard, ts19-guard-at-start-only)" $p

  $p = New-TcProblems
  $gitHubToken = 'github_pat_' + 'S08MADEUPgithub' + ('x' * 24)
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', $TsClient, $gitHubToken)) 'The Tailscale secret first' 1 '' "$gitHubRefusal`n"
  Add-TcRunProblems $p (Invoke-TcRun @('github-token', '-Project', $gitHubToken, $TsClient)) 'The GitHub token first' 1 '' "$gitHubRefusal`n"
  Write-TcResult "${line}: TC1c a line that holds a Tailscale secret and a GitHub token gets the GitHub token's message, whichever comes first (no plant: the order of two refusals is no secret's safety)" $p

  # ---- TC2: the other parameters, and the help ----
  $p = New-TcProblems
  foreach ($a in @(
      @('-Host', @('-Host', 'agentspace')), @('-Platform', @('-Platform', 'windows/amd64')), @('-All', @('-All')), @('-GiB', @('-GiB', '4')), @('-Alias', @('-Alias', 'x')),
      @('-InstanceType', @('-InstanceType', 'm8a.large')), @('-Confirm', @('-Confirm', 'x')), @('-Unleased', @('-Unleased')), @('-Project', @('-Project', 'agentspace')),
      @('-Set', @('-Set', 'us-east-1')), @('-Region', @('-Region', 'us-east-1')), @('-Add', @('-Add', 'D')), @('-Grow', @('-Grow', 'D')), @('-Join', @('-Join'))
    )) {
    Add-TcRunProblems $p (Invoke-TcRun (@('tailscale-client') + $a[1]) "$TsClient`n") $a[0] 1 '' "agentspace: $($a[0]) does not apply to tailscale-client.`n"
    Add-TcNothingStored $p $a[0]
  }
  Write-TcResult "${sec}: TC2a every parameter but -Remove and -Quiet is refused by name with exit 1, and a secret piped beside it is not stored (no plant: a refused flag is no secret's safety)" $p
  $p = New-TcProblems
  foreach ($a in @(@('tailscale-client', '-h'), @('tailscale-client', '--help'), @('-Remove', 'tailscale-client', '--HELP'))) { Add-TcRunProblems $p (Invoke-TcRun $a) ($a -join ' ') 0 $help '' }
  Write-TcResult "${sec}: TC2b its help is the spec's, byte for byte, on stdout with exit 0 (no plant: a text, compared whole)" $p

  # ---- TC3: nothing on stdin ----
  $p = New-TcProblems
  foreach ($a in @(@('No input at all', ''), @('A line feed alone', "`n"), @('A carriage return and a line feed', "`r`n"), @('An empty line before a secret', "`n$TsClient`n"))) {
    Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client') $a[1]) $a[0] 1 $prompt "$noSecret`n"
    Add-TcNothingStored $p $a[0]
  }
  Write-TcResult "${sec}: TC3 with no input, or an empty first line, the four lines are printed whole, then the line that no secret was given, exit 1 and nothing stored (no plant: no fault of this story's list edits it)" $p

  # ---- TC4: a line that is not a client's secret in form ----
  $p = New-TcProblems
  $client = $script:TsPrefix + 'client-'
  foreach ($a in @(
      @('A key in place of a client''s secret', $TsKey), @('A letter before it', "x$TsClient"), @('A space before it', " $TsClient"), @('A space after it', "$TsClient "),
      @('A word after it', "$TsClient more"), @('An underscore in it', ($TsClient + '_x')), @('No ID', ($client + '-' + $TsClientRest)), @('An ID alone', ($client + $TsClientRest)),
      @('Nothing after the second hyphen', ($client + $TsClientRest + '-')), @('An ID of 65 characters', ($client + ('a' * 65) + '-' + $TsClientRest)),
      @('A last part of 129 characters', ($client + 'k1-' + $TsClientRest + ('a' * (129 - $TsClientRest.Length)))), @('Its prefix in capitals', ('TSKEY-' + $TsClient.Substring(6))), @('A quoted one', "`"$TsClient`""),
      @('A line longer than is read', ($client + 'k1-' + $TsClientRest + ('a' * 5000)))
    )) {
    Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client') ($a[1] + "`n")) $a[0] 1 $prompt "$badForm`n"
    Add-TcNothingStored $p $a[0]
  }
  Write-TcResult "${sec}: TC4 each of fourteen lines that is not a client's secret in form, a key among them, is refused with the one line, which quotes nothing of it, after the four lines, with exit 1 and nothing stored (plants ts20-form-not-checked, ts21-refusal-quotes-line)" $p

  # ---- TC5: -Remove with nothing stored ----
  $p = New-TcProblems
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Remove') "$TsClient`n") '-Remove' 0 $noneStored ''
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Remove', '-Quiet')) '-Remove -Quiet' 0 '' ''
  Add-TcNothingStored $p 'Both'
  Write-TcResult "${sec}: TC5 -Remove with no client stored says so and exits 0, stores nothing of what is piped, and prints nothing with -Quiet (no plant: TC9 shows a removal that deletes nothing)" $p

  # ---- TC6: a store ----
  $p = New-TcProblems
  $t0 = [DateTime]::UtcNow.AddSeconds(-2)
  $r = Invoke-TcRun @('tailscale-client') "$TsClient`n"
  $t1 = [DateTime]::UtcNow.AddSeconds(2)
  $days = @($t0, $t1 | ForEach-Object { $_.ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture) } | Sort-Object -Unique)
  $wants = @($days | ForEach-Object { "${prompt}Stored the Tailscale client, encrypted for this Windows user, on $_.`n" })
  $want = if ($wants -ccontains $r.Stdout) { $r.Stdout } else { $wants[0] }
  Add-TcRunProblems $p $r 'The store' 0 $want ''
  if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { $p.Add('No file was made') }
  if (@(Get-TsTempFiles $h).Count -gt 0) { $p.Add('A temporary file was left') }
  Write-TcResult "${sec}: TC6a a client's secret on stdin is stored: the four lines and the line with the day, UTC, exit 0, nothing on stderr, one file and no temporary one (no plant: no fault of this story's list stops the store)" $p

  $bytes = if (Test-Path -LiteralPath $file -PathType Leaf) { [IO.File]::ReadAllBytes($file) } else { [byte[]]@() }
  $text = [Text.Encoding]::Latin1.GetString($bytes)
  $blob = Get-TsBlob $text
  $p = New-TcProblems
  if ($null -eq $blob) { $p.Add('The file is not exactly the one line {"version":0,"stored_at":"<time>","secret_dpapi_hex":"<lowercase hex>"} and a line feed, with no byte order mark') }
  else {
    $at = [DateTime]::MinValue
    $stored = [regex]::Match($text, '"stored_at":"([^"]*)"').Groups[1].Value
    $style = [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal
    if (-not [DateTime]::TryParseExact($stored, "yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture, $style, [ref]$at)) { $p.Add('stored_at is not in the contract''s time form') }
    elseif ($at -lt $t0 -or $at -gt $t1) { $p.Add('stored_at is not the time of the store') }
    if ($blob.Length -lt 44) { $p.Add("The blob is $($blob.Length) bytes, too few for one of DPAPI's") }
    elseif (([BitConverter]::ToUInt32($blob, 40) -band 4) -ne 0) { $p.Add('The blob is for every user of this machine') }
  }
  Write-TcResult "${form}: TC6b the file is one line and a line feed, its three members in order, its time the store's, UTC, and its blob for this Windows user alone (no plant: the schema and the crates' tests hold the form)" $p

  $p = New-TcProblems
  if ($null -eq $blob) { $p.Add('There is no blob to read') }
  else {
    if (@(Find-TsSecrets $bytes).Count -gt 0) { $p.Add('The file holds the secret, plain or as hex') }
    if (@(Find-TsSecrets $blob).Count -gt 0) { $p.Add('The blob holds the secret') }
    Add-TcHoldsSecret $p $TsClient 'The store'
    if ($null -ne (Get-TcPlain $blob $null)) { $p.Add('The blob decrypts with no entropy') }
    if ($null -ne (Get-TcPlain $blob ([Text.Encoding]::UTF8.GetBytes('agentspace github token')))) { $p.Add('The blob decrypts with another entropy') }
  }
  Write-TcResult "${form}: TC6c the file and its blob hold no copy of the secret, and the blob decrypts to it for this Windows user with the entropy the spec gives, and with no other (plant ts23-plain-hex-stored)" $p

  $p = New-TcProblems
  if ($bytes.Length -eq 0) { $p.Add('There is no file') } else { Add-TcOwnerOnly $p $file }
  Write-TcResult "${form}: TC6d the file is owner-only: the user owns it, it inherits nothing, and its one access rule gives the user full control (plant ts24-inherited-rules)" $p

  # ---- TC7: a store over one that is there ----
  $p = New-TcProblems
  $r = Invoke-TcRun @('tailscale-client') "$TsClient2`r`nmore`n"
  if ($r.ExitCode -ne 0) { $p.Add("The second store: exit $($r.ExitCode), not 0") }
  Add-TcHoldsSecret $p $TsClient2 'The second store'
  if (@(Get-TsTempFiles $h).Count -gt 0) { $p.Add('A temporary file was left') }
  Write-TcResult "${sec}: TC7a a second store replaces the first, reads its first line alone and drops a carriage return before the line feed, and leaves no temporary file (plant ts36-store-keeps-old)" $p
  $p = New-TcProblems
  if (Test-Path -LiteralPath $file -PathType Leaf) { Add-TcOwnerOnly $p $file } else { $p.Add('There is no file') }
  Write-TcResult "${form}: TC7b the file that replaced another is owner-only too (plant ts24-inherited-rules)" $p
  $p = New-TcProblems
  $elsewhere = Join-Path $h.Root 'elsewhere'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $h -Path $elsewhere) | Out-Null
  $r = Invoke-TcRun @('tailscale-client') "$TsClient`n" @{ AGENTSPACE_STATE_DIR = $elsewhere }
  if ($r.ExitCode -ne 0) { $p.Add("Exit $($r.ExitCode), not 0") }
  Add-TcHoldsSecret $p $TsClient 'The store with AGENTSPACE_STATE_DIR set'
  if (@(Get-ChildItem -LiteralPath $elsewhere -Force).Count -gt 0) { $p.Add('Something was written in the folder AGENTSPACE_STATE_DIR names') }
  Write-TcResult "${form}: TC7c AGENTSPACE_STATE_DIR does not move the file (no plant: where the file is, TC6 and TC9 hold)" $p

  # ---- TC8: -Quiet ----
  $p = New-TcProblems
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Quiet') "$TsClient2`n") 'A store' 0 '' ''
  Add-TcHoldsSecret $p $TsClient2 'A quiet store'
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Quiet') "$TsKey`n") 'A key' 1 '' "$badForm`n"
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Quiet') '') 'No input' 1 '' "$noSecret`n"
  Add-TcHoldsSecret $p $TsClient2 'After two refusals'
  Write-TcResult "${sec}: TC8 with -Quiet a store prints nothing and stores, a refusal prints its one line, and a refusal leaves the client that is there (plant ts37-quiet-prints)" $p

  # ---- TC9: -Remove ----
  $p = New-TcProblems
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Remove') "$TsClient`n") 'The removal' 0 $removed ''
  if (Test-Path -LiteralPath $file) { $p.Add('The file is still there') }
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Remove')) 'The second removal' 0 $noneStored ''
  Write-TcResult "${sec}: TC9a -Remove deletes the file, says so and exits 0, and a second one says that no client is stored (plant ts22-remove-keeps-file)" $p
  $p = New-TcProblems
  Set-TsFileText $h "Not agentspace's.`n"
  Add-TcRunProblems $p (Invoke-TcRun @('tailscale-client', '-Remove', '-Quiet')) 'The quiet removal' 0 '' ''
  if (Test-Path -LiteralPath $file) { $p.Add('The file is still there'); Remove-TcFile }
  Write-TcResult "${sec}: TC9b -Remove deletes a file that is not in agentspace's form too, and prints nothing with -Quiet (plant ts22-remove-keeps-file)" $p

  # ---- TC10: nothing holds a secret ----
  $p = New-TcProblems
  $holding = @($script:TcRuns | Where-Object { @(Find-TsSecrets $_.StdoutBytes).Count -gt 0 -or @(Find-TsSecrets $_.StderrBytes).Count -gt 0 }).Count
  if ($holding -gt 0) { $p.Add("$holding of $($script:TcRuns.Count) runs printed a secret") }
  Set-Content -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $elsewhere 'planted.bin')) -Value $TsKey -NoNewline
  if (@(Find-TsFiles $h.Root).Count -lt 1) { $p.Add('The search did not find a secret that was put there for it') }
  Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $h -Path (Join-Path $elsewhere 'planted.bin')) -Force
  foreach ($found in @(Find-TsFiles $h.Root)) { $p.Add($found) }
  Write-TcResult "${sec}: TC10 no output of any run above, and no file left in the home, holds a made-up secret, plain, as UTF-16LE, as hex or as base64 (plant ts21-refusal-quotes-line)" $p

  # ---- TC11: no program was started ----
  $p = New-TcProblems
  foreach ($n in 'aws', 'ssh', 'scp', 'curl') {
    if ((Get-StandInCallCount -Log (Join-Path $h.Root "standins\$n-tripwire-calls.log")) -gt 0) { $p.Add("The $n program was started") }
  }
  Write-TcResult "${sec}: TC11 no run started the AWS CLI, ssh, scp or curl (no plant: no fault of this story's list makes a call here)" $p
} catch {
  $why = ((ConvertTo-ConformanceMasked (Hide-TsSecrets $_.Exception.Message)) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name 'test-tailscale-client.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$why at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  Remove-ConformanceHome -ConformanceHome $h
}
Exit-ConformanceRun
