#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/install.ps1's sshd_config edit (E0.12-T03-S07, #0260; D7, D95, D96; #0193's Windows
# twin; WB22), written from docs/operator.md, "sshd's settings on a Windows host" and "The tests'
# seams", and not from the script.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_INSTALL_ONLY set to sshd-config,
# AGENTSPACE_SSHD_CONFIG (the sshd_config file, beside which the CA file is agentspace_ca.pub) and
# AGENTSPACE_SSHD_TEST_PROGRAM, set together: step 9's edit runs alone, `sshd.exe -t -f <file>` is the
# program named given the temporary file's full path as its one argument, `sshd -T` is the same program
# given the one argument -T, and in place of restarting sshd the script writes `sshd-restarted` beside
# the file. The program is a .cmd stand-in made here. The staged copy of box/windows (beside which the
# CA's public key is, as sync stages it) is made in the throwaway home. The script's folder is
# -ScriptDir (default: box/windows beside this folder).
#
# The CA check (E1.10-T01-S01, #0487; D181 H2; WB34 to WB36): the staged agentspace_ca.pub MUST be one
# ssh-ed25519 key on one line, and step 9 under this seam reads it with the real
# C:\Windows\System32\OpenSSH\ssh-keygen.exe, which reads only the throwaway file. The key lines of
# these cases are fixed texts made once with ssh-keygen and pasted in, throwaways and never a real CA's;
# no case runs ssh-keygen to make a key.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptName = 'install'
$resolvedDir = Resolve-WtScriptDir $ScriptDir
$sourcePath = Join-Path $resolvedDir 'install.ps1'
$testHome = New-WtHome
$latin1 = [Text.Encoding]::Latin1

# operator.md's lines, exactly (N11), without the line endings.
$agentspaceLines = @(
  '# agentspace begin: installed by agentspace-operator sync from box/windows/sshd_config.agentspace; every sync replaces these lines (D7, D95, D96)',
  'TrustedUserCAKeys __PROGRAMDATA__/ssh/agentspace_ca.pub',
  'PubkeyAuthentication yes',
  'PasswordAuthentication no',
  'KbdInteractiveAuthentication no',
  'AllowUsers agent',
  'LoginGraceTime 30',
  'ClientAliveInterval 15',
  'ClientAliveCountMax 5',
  '# agentspace end'
)
$exemptLine = 'PerSourcePenaltyExemptList 127.0.0.1,::1'
# The CA check's fixtures (WB34 to WB36): throwaway public keys, each as `<type> <base64>` with no comment.
$caKeyLine = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJ4EDVIMVdiJH/AFdnUtmUz62wrJxo+8usczoteGAZtX'
$caKeyOtherLine = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNeFkPbD2xkaFF216AA9RQlFcwoyE64v3S+4PXL0Xpn'
$caKeyEcdsaLine = 'ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBCs62kiuD5lu5AnIt4txLP8C901ka/2OErXVhmGacO16vSY3Z5dVygOhnVrd+qDj5plGiN6ccbE97rHGYBexFDE='
$caKeyRsaLine = 'ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQC5PfqCoq0h4LPQrHIMd4S3XvqA+GuvIlmQzLObvB5D+2zjj7eQEo21yJFUgEvhkh7v0vxDhnJUxUkFUBIcsf1QoBGZWGyxy48uok2KLGPSpT75uRiJpEksGZOchGbm/O1XCOPIERfz7WzRD3knNrx3HPBT4p0FD2irVmIGE92X3fupM2HunLWJGVwvoCDoFeDb5uhEDKoD2JCBpH/c3doKeR141FfZzv95W5JvTuhSsxPCzvDyZViyoe0jD0VhVjrFnawQqe3NFhXqifCG5D/3AyyB2bDd6ZFzZ9cO8SHKRz2imjC1MVfLaSSPc9WPgI5YXDiR3pA6fk23iYH1xszX'
$caKeyBlob = $caKeyLine.Split(' ')[1]
$caRefusal = 'install.ps1: agentspace_ca.pub is not one ssh-ed25519 key on one line; run agentspace-operator sync, which sends the CA''s key alone'
$caMissing = 'install.ps1: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it'
$probeWith = "port 22`nlogingracetime 30`npersourcepenalties crash:1 authfail:1`npersourcepenaltyexemptlist 127.0.0.1,::1`nclientaliveinterval 15`n"
# The lines of Windows Server 2025's own sshd, 9.5p2, which knows no penalties, as it wrote them on a host on 2026-12-29.
$probeWithout = "port 22`nlogingracetime 30`nclientaliveinterval 15`nclientalivecountmax 5`npubkeyauthentication yes`npasswordauthentication no`nkbdinteractiveauthentication no`npersourcemaxstartups none`npersourcenetblocksize 32:128`ntrustedusercakeys __PROGRAMDATA__/ssh/agentspace_ca.pub`nallowusers agent`n"

# The oracle: what the edit MUST produce from the old bytes, written from the spec's steps 1 to 4 and 3.
# Bytes are handled as Latin-1 text so each byte is one character. Returns the new bytes, or the line
# number (from 1) of a begin line with no end line after it.
function Get-WtExpectedConfig {
  param([Parameter(Mandatory)][AllowEmptyCollection()][byte[]]$Old, [switch]$Exempt)
  $text = $latin1.GetString($Old)
  $parts = [Collections.Generic.List[string]]::new()
  $start = 0
  while ($start -lt $text.Length) {
    $nl = $text.IndexOf("`n", $start)
    if ($nl -lt 0) { $parts.Add($text.Substring($start)); break }
    $parts.Add($text.Substring($start, $nl - $start + 1))
    $start = $nl + 1
  }
  $kept = [Text.StringBuilder]::new()
  $inBlock = $false
  $beginAt = 0
  $n = 0
  foreach ($p in $parts) {
    $n++
    $body = $p
    if ($body.EndsWith("`n")) { $body = $body.Substring(0, $body.Length - 1) }
    if ($body.EndsWith("`r")) { $body = $body.Substring(0, $body.Length - 1) }
    if (-not $inBlock) {
      if ($body.StartsWith('# agentspace begin:', [StringComparison]::Ordinal)) { $inBlock = $true; $beginAt = $n; continue }
      [void]$kept.Append($p)
    } else {
      if ($body -ceq '# agentspace end') { $inBlock = $false }
    }
  }
  if ($inBlock) { return $beginAt }
  $block = [Text.StringBuilder]::new()
  foreach ($l in $agentspaceLines) {
    if ($Exempt -and $l -ceq '# agentspace end') { [void]$block.Append($exemptLine + "`r`n") }
    [void]$block.Append($l + "`r`n")
  }
  return , $latin1.GetBytes($block.ToString() + $kept.ToString())
}

function Get-WtSddl { param([string]$Path) return (Get-Acl -LiteralPath $Path).Sddl }

# A case: the staged copy of box/windows with the new CA's public key beside install.ps1, the ssh
# folder holding sshd_config and the old CA file, and the stand-in program. -NoCa leaves the CA out of
# the stage (for a case that must not get as far as the edit).
function New-WtInstall {
  param([Parameter(Mandatory)][AllowEmptyCollection()][byte[]]$Config, [string]$Probe = '', [int]$TestExit = 0, [switch]$NoCa, [string]$OldCa = "OLD-CA-KEY`n", [AllowNull()][byte[]]$CaBytes = $null)
  $dir = New-WtCase -TestHome $testHome
  $stage = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'stage')
  foreach ($f in (Get-ChildItem -LiteralPath $resolvedDir -File -Force)) {
    Copy-Item -LiteralPath $f.FullName -Destination (Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $stage $f.Name))
  }
  # What sync sends: the CA's key alone, `<type> <base64>` and one line feed (D181 H1).
  $caText = $caKeyLine + "`n"
  if (-not $NoCa -and $null -eq $CaBytes) { Write-WtText -TestHome $testHome -Path (Join-Path $stage 'agentspace_ca.pub') -Text $caText }
  if (-not $NoCa -and $null -ne $CaBytes) { Write-WtBytes -TestHome $testHome -Path (Join-Path $stage 'agentspace_ca.pub') -Bytes $CaBytes }
  $ssh = New-WtFolder -TestHome $testHome -Path (Join-Path $dir 'ssh')
  Write-WtBytes -TestHome $testHome -Path (Join-Path $ssh 'sshd_config') -Bytes $Config
  Write-WtText -TestHome $testHome -Path (Join-Path $ssh 'agentspace_ca.pub') -Text $OldCa
  $standin = New-WtSshdStandIn -TestHome $testHome -Folder (Join-Path $dir 'standin') -TestExit $TestExit -ProbeOutput $Probe
  return [pscustomobject]@{
    Dir = $dir; Stage = $stage; Script = Join-Path $stage 'install.ps1'
    Ssh = $ssh; Config = Join-Path $ssh 'sshd_config'; Ca = Join-Path $ssh 'agentspace_ca.pub'
    StageCa = Join-Path $stage 'agentspace_ca.pub'; NewCaBytes = $script:WtUtf8.GetBytes($caText)
    Standin = $standin; Calls = Join-Path (Split-Path -Parent $standin) 'calls.txt'; Copy = Join-Path (Split-Path -Parent $standin) 'test-copy.txt'
    Restarted = Join-Path $ssh 'sshd-restarted'
  }
}

function Get-WtInstallSeam {
  param($Case)
  return @{ AGENTSPACE_INSTALL_ONLY = 'sshd-config'; AGENTSPACE_SSHD_CONFIG = $Case.Config; AGENTSPACE_SSHD_TEST_PROGRAM = $Case.Standin }
}

function Invoke-WtInstall {
  param([Parameter(Mandatory)]$Case, [hashtable]$Seam = $null)
  if ($null -eq $Seam) { $Seam = Get-WtInstallSeam -Case $Case }
  return Invoke-WtScript -TestHome $testHome -ScriptPath $Case.Script -Seam $Seam
}

# A run that MUST have written the file: the expected bytes, the line, sshd restarted, exit 0.
function Assert-WtEdited {
  param($Case, $Result, [byte[]]$Old, [switch]$Exempt)
  Assert-WtEqual $Result.ExitCode 0 'Exit code'
  if ($Exempt) { $expected = Get-WtExpectedConfig -Old $Old -Exempt } else { $expected = Get-WtExpectedConfig -Old $Old }
  Assert-WtBytes -Actual (Read-WtBytes -Path $Case.Config) -Expected $expected -What 'sshd_config'
  Assert-WtStdoutLine -Result $Result -Pattern '^Installed: sshd_config holds the agentspace lines \(added\)$'
  Assert-Wt ($null -ne (Read-WtUnixLine -Path $Case.Restarted)) ("sshd MUST be restarted (sshd-restarted written beside the file). {0}" -f (Format-WtRun $Result))
}

$defaultConfig = $latin1.GetBytes("#Port 22`r`n#AddressFamily any`r`nSubsystem sftp sftp-server.exe`r`n`r`nMatch Group administrators`r`n       AuthorizedKeysFile __PROGRAMDATA__/ssh/administrators_authorized_keys`r`n")

try {
  Assert-Wt (Test-Path -LiteralPath $sourcePath -PathType Leaf) 'The script under test is missing: install.ps1'
  $realBefore = Get-WtRealMark

  # --- The lines themselves ------------------------------------------------------------------------------------
  Test-WtCase 'Lines: sshd_config.agentspace holds exactly operator.md''s lines, nothing before or after' {
    $p = Join-Path $resolvedDir 'sshd_config.agentspace'
    Assert-Wt (Test-Path -LiteralPath $p -PathType Leaf) 'sshd_config.agentspace is missing'
    $got = (Read-WtText -Path $p) -replace "`r`n", "`n"
    Assert-WtEqual $got (($agentspaceLines -join "`n") + "`n") 'The file'
  }
  Test-WtCase 'Lines: The file holds no PerSourcePenaltyExemptList line: the install adds it when sshd knows the keyword' {
    Assert-Wt (-not ((Read-WtText -Path (Join-Path $resolvedDir 'sshd_config.agentspace')) -match 'PerSourcePenaltyExemptList')) 'The file MUST NOT hold the exemption line'
  }

  # --- The edit ------------------------------------------------------------------------------------------------------
  Test-WtCase 'Edit: A file with no agentspace lines gets them at the top, each ending CR LF, and every line after byte for byte' {
    $c = New-WtInstall -Config $defaultConfig
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig
  }
  Test-WtCase 'Edit: The lines go above the first Match line, which is kept with its block' {
    $c = New-WtInstall -Config $defaultConfig
    [void](Invoke-WtInstall -Case $c)
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt ($t.IndexOf('# agentspace end') -ge 0 -and $t.IndexOf('# agentspace end') -lt $t.IndexOf('Match Group administrators')) 'The agentspace lines MUST be above the Match line'
  }
  Test-WtCase 'Edit: The file is read as bytes: LF lines, CR LF lines, a byte that is no UTF-8 and a last line with no ending are kept' {
    $old = [byte[]]([Text.Encoding]::ASCII.GetBytes("# comment lf`nPort 22`r`n# caf") + @([byte]0xE9) + [Text.Encoding]::ASCII.GetBytes("`r`n`n`n# last line with no ending"))
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
  }
  Test-WtCase 'Edit: An empty file gets the lines alone' {
    $c = New-WtInstall -Config ([byte[]]@())
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old ([byte[]]@())
  }
  Test-WtCase 'Edit: A block at the top is replaced by the new lines, and its own old lines are gone' {
    $old = $latin1.GetBytes("# agentspace begin: old`r`nAllowUsers someone`r`nLoginGraceTime 120`r`n# agentspace end`r`nPort 22`r`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt (-not $t.Contains('AllowUsers someone')) 'A line of the old block MUST be removed'
    Assert-Wt (-not $t.Contains('LoginGraceTime 120')) 'A line of the old block MUST be removed'
  }
  Test-WtCase 'Edit: A block in the middle or at the end is removed wherever it is, and the new lines go to the top' {
    $old = $latin1.GetBytes("Port 22`nSubsystem sftp x`n# agentspace begin: old`nAllowUsers someone`n# agentspace end`nMatch Group administrators`n  X yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt (-not $t.Contains('AllowUsers someone')) 'A line of the old block MUST be removed'
  }
  Test-WtCase 'Edit: A block with LF endings is found, and one with CR LF endings is found' {
    $old = $latin1.GetBytes("Port 22`r`n# agentspace begin: a`r`nA 1`r`n# agentspace end`r`n# agentspace begin: b`nB 1`n# agentspace end`nLast yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt (-not $t.Contains('A 1') -and -not $t.Contains('B 1')) 'Both old blocks MUST be removed'
  }
  Test-WtCase 'Edit: Every block is removed, not only the first' {
    $old = $latin1.GetBytes("# agentspace begin: one`nX 1`n# agentspace end`nPort 22`n# agentspace begin: two`nY 1`n# agentspace end`nLast yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-WtEqual ([regex]::Matches($t, '# agentspace begin:').Count) 1 'Begin lines in the new file'
  }
  Test-WtCase 'Edit: A block with no lines between begin and end is removed' {
    $old = $latin1.GetBytes("Port 22`n# agentspace begin: empty`n# agentspace end`nLast yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
  }
  Test-WtCase 'Edit: Lines between begin and end are removed whatever they say, including another begin line' {
    $old = $latin1.GetBytes("Port 22`n# agentspace begin: one`n# agentspace begin: nested`nZ 1`n# agentspace end`nAfter yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt ($t.Contains('After yes') -and -not $t.Contains('Z 1')) 'The nested begin line is between the two, so it goes, and the line after the first end stays'
  }
  Test-WtCase 'Edit: An end line with no begin line before it is an ordinary line and is kept' {
    $old = $latin1.GetBytes("Port 22`n# agentspace end`nLast yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-WtEqual ([regex]::Matches($t, '(?m)^# agentspace end\r?$').Count) 2 'End lines in the new file (the block''s own and the kept one)'
  }
  Test-WtCase 'Edit: A line that only holds the begin text later in the line, or after a space, is no begin line' {
    $old = $latin1.GetBytes("Port 22`n  # agentspace begin: indented`nNote # agentspace begin: not at the start`nLast yes`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
  }
  Test-WtCase 'Edit: A begin line with no end line after it fails the install, with the line''s number, and nothing is written' {
    $old = $latin1.GetBytes("Port 22`n#note`n# agentspace begin: lonely`nAllowUsers x`n")
    $c = New-WtInstall -Config $old
    $oldCa = Read-WtBytes -Path $c.Ca
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr -match "install\.ps1: line 3 of .+ starts agentspace's lines with no end line after it; the file is left as it was, so fix it by hand and run agentspace-operator sync again") ("stderr MUST give the message for line 3. {0}" -f (Format-WtRun $r))
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $old -What 'sshd_config'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $oldCa -What 'The CA file'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted'
    Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
  }
  Test-WtCase 'Edit: With one good block then a begin with no end, the second begin''s number is named' {
    $old = $latin1.GetBytes("# agentspace begin: ok`nA 1`n# agentspace end`nPort 22`n# agentspace begin: lonely`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr -match 'install\.ps1: line 5 of .+ starts agentspace''s lines with no end line after it') ("stderr MUST name line 5. {0}" -f (Format-WtRun $r))
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $old -What 'sshd_config'
  }
  Test-WtCase 'Edit: An end line with trailing text is not an end line, so the block has no end' {
    $old = $latin1.GetBytes("# agentspace begin: x`nA 1`n# agentspace end now`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr -match 'install\.ps1: line 1 of .+ starts agentspace''s lines with no end line after it') ("stderr MUST name line 1. {0}" -f (Format-WtRun $r))
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $old -What 'sshd_config'
  }
  Test-WtCase 'Edit: An unclosed begin does not touch the old CA file either' {
    $old = $latin1.GetBytes("# agentspace begin: x`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual (Read-WtText -Path $c.Ca) "OLD-CA-KEY`n" 'The CA file'
  }
  Test-WtCase 'Edit: Success prints Installed: on stdout and nothing on stderr' {
    $c = New-WtInstall -Config $defaultConfig
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
    Assert-Wt ($r.Stdout -match '(?m)^Installed: ') 'stdout MUST hold an Installed: line'
  }
  Test-WtCase 'Edit: A failure prints its install.ps1: line on stderr and not on stdout' {
    $c = New-WtInstall -Config $defaultConfig -TestExit 255
    $r = Invoke-WtInstall -Case $c
    Assert-Wt ($r.Stderr.Contains('install.ps1: ')) 'The failure line MUST be on stderr'
    Assert-Wt (-not $r.Stdout.Contains('install.ps1: ')) 'The failure line MUST NOT be on stdout'
  }

  # --- Unchanged: no write, no restart ------------------------------------------------------------------------------------
  Test-WtCase 'Unchanged: A second run finds the lines there, writes nothing, restarts nothing and says so' {
    $c = New-WtInstall -Config $defaultConfig
    $r1 = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r1 -Old $defaultConfig
    $afterFirst = Read-WtBytes -Path $c.Config
    Set-WtWritten -TestHome $testHome -Path $c.Config -WrittenUnix 1600000000
    Remove-WtFile -TestHome $testHome -Path $c.Restarted
    $r2 = Invoke-WtInstall -Case $c
    Assert-WtEqual $r2.ExitCode 0 'Exit code'
    Assert-WtStdoutLine -Result $r2 -Pattern '^Installed: sshd_config holds the agentspace lines \(already there\)$'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $afterFirst -What 'sshd_config'
    Assert-WtEqual ([DateTimeOffset]::new((Get-Item -LiteralPath $c.Config).LastWriteTimeUtc).ToUnixTimeSeconds()) 1600000000 'sshd_config last write (an unchanged file is not written)'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted when the bytes did not change'
  }
  Test-WtCase 'Unchanged: A file that already holds the new lines byte for byte is not written' {
    $already = Get-WtExpectedConfig -Old $defaultConfig
    $c = New-WtInstall -Config $already
    Set-WtWritten -TestHome $testHome -Path $c.Config -WrittenUnix 1600000000
    $r = Invoke-WtInstall -Case $c
    Assert-WtStdoutLine -Result $r -Pattern '^Installed: sshd_config holds the agentspace lines \(already there\)$'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted'
    Assert-WtEqual ([DateTimeOffset]::new((Get-Item -LiteralPath $c.Config).LastWriteTimeUtc).ToUnixTimeSeconds()) 1600000000 'sshd_config last write'
  }
  Test-WtCase 'Unchanged: Blocks whose lines differ from the new ones make a change' {
    $old = $latin1.GetBytes((($agentspaceLines | ForEach-Object { if ($_ -ceq 'LoginGraceTime 30') { 'LoginGraceTime 60' } else { $_ } }) -join "`r`n") + "`r`nPort 22`r`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
  }
  Test-WtCase 'Unchanged: Lines with LF endings instead of CR LF differ in bytes, so they are replaced and sshd restarts' {
    $old = $latin1.GetBytes((($agentspaceLines) -join "`n") + "`nPort 22`n")
    $c = New-WtInstall -Config $old
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
  }

  # --- The CA's public key --------------------------------------------------------------------------------------------------
  Test-WtCase 'CA: A run that edits the file replaces the CA file, whole, with the staged one' {
    $c = New-WtInstall -Config $defaultConfig
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $c.NewCaBytes -What 'agentspace_ca.pub'
  }
  Test-WtCase 'CA: A run that finds the lines already there still replaces the CA file, with no restart' {
    $already = Get-WtExpectedConfig -Old $defaultConfig
    $c = New-WtInstall -Config $already
    $r = Invoke-WtInstall -Case $c
    Assert-WtStdoutLine -Result $r -Pattern '\(already there\)$'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $c.NewCaBytes -What 'agentspace_ca.pub'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted for a CA change alone'
  }
  Test-WtCase 'CA: A new CA drops the old one, it never adds to it' {
    $c = New-WtInstall -Config $defaultConfig -OldCa "ssh-ed25519 THE-OLD-CA-KEY old-ca`nssh-ed25519 ANOTHER-OLD-KEY other`n"
    [void](Invoke-WtInstall -Case $c)
    $t = Read-WtText -Path $c.Ca
    Assert-Wt (-not $t.Contains('THE-OLD-CA-KEY') -and -not $t.Contains('ANOTHER-OLD-KEY')) 'The old CA keys MUST be gone'
    Assert-Wt ($t.Contains($caKeyBlob)) 'The staged CA key MUST be there'
  }
  Test-WtCase 'CA: A missing CA file beside sshd_config is made' {
    $c = New-WtInstall -Config $defaultConfig
    Remove-WtFile -TestHome $testHome -Path $c.Ca
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $c.NewCaBytes -What 'agentspace_ca.pub'
  }

  # --- The CA check (D181 H2; WB34 to WB36) -------------------------------------------------------------------------------------
  # A refused CA file: exit 1 with the one message on stderr and nothing on stdout, the CA file and sshd_config
  # as they were, sshd -t not run, and no sshd-restarted.
  function Assert-WtCaRefused {
    param($Case, $Result, [byte[]]$OldConfig, [string]$Message)
    Assert-WtEqual $Result.ExitCode 1 'Exit code'
    Assert-WtEqual $Result.Stderr.Trim() $Message 'stderr'
    Assert-WtEqual $Result.Stdout.Trim() '' 'stdout'
    Assert-WtBytes -Actual (Read-WtBytes -Path $Case.Config) -Expected $OldConfig -What 'sshd_config'
    Assert-WtEqual (Read-WtText -Path $Case.Ca) "OLD-CA-KEY`n" 'The CA file beside sshd_config'
    Assert-Wt (-not (Test-Path -LiteralPath $Case.Restarted)) 'sshd MUST NOT be restarted'
    Assert-Wt (-not (Test-Path -LiteralPath $Case.Calls)) 'sshd -t MUST NOT be run'
    Assert-WtEqual ((Get-WtNames -Path $Case.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
  }
  Test-WtCase 'WB34 CA check: The CA''s key on one line, with one line feed, is accepted and is the CA file after the install' {
    $bytes = [Text.Encoding]::ASCII.GetBytes($caKeyLine + "`n")
    $c = New-WtInstall -Config $defaultConfig -CaBytes $bytes
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig
    Assert-WtEqual $r.Stderr.Trim() '' 'stderr'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $bytes -What 'agentspace_ca.pub'
  }
  $caRefusals = @(
    @{ Name = 'two key lines'; Text = ($caKeyLine + "`n" + $caKeyOtherLine + "`n") },
    @{ Name = 'two key lines with a blank line between them'; Text = ($caKeyLine + "`n`n" + $caKeyOtherLine + "`n") },
    @{ Name = 'a second line that is no key'; Text = ($caKeyLine + "`n# a comment`n") },
    @{ Name = 'a blank line after the key'; Text = ($caKeyLine + "`n`n") },
    @{ Name = 'CR LF line endings'; Text = ($caKeyLine + "`r`n") },
    @{ Name = 'a key with no line feed'; Text = $caKeyLine },
    @{ Name = 'a comment after the key'; Text = ($caKeyLine + " agentspace-ca HOST 2026-12-17`n") },
    @{ Name = 'a blank line before the key'; Text = ("`n" + $caKeyLine + "`n") },
    @{ Name = 'a word that is not base64'; Text = "ssh-ed25519 notbase64!!`n" },
    @{ Name = 'text that is no key'; Text = "This is not a key at all`n" },
    @{ Name = 'a base64 word that is not a key'; Text = "ssh-ed25519 AAAAAAAAAAAAAAAA`n" },
    @{ Name = 'a key of another type, ecdsa'; Text = ($caKeyEcdsaLine + "`n") },
    @{ Name = 'a key of another type, rsa'; Text = ($caKeyRsaLine + "`n") },
    @{ Name = 'an rsa key named ssh-ed25519'; Text = ('ssh-ed25519 ' + $caKeyRsaLine.Split(' ')[1] + "`n") }
  )
  foreach ($refusal in $caRefusals) {
    $refusalCopy = $refusal
    Test-WtCase ("WB35 CA check: A CA file with " + $refusalCopy.Name + " is refused, and the host's files are left as they were") {
      $bytes = [Text.Encoding]::ASCII.GetBytes($refusalCopy.Text)
      $c = New-WtInstall -Config $defaultConfig -CaBytes $bytes
      $r = Invoke-WtInstall -Case $c
      Assert-WtCaRefused -Case $c -Result $r -OldConfig $defaultConfig -Message $caRefusal
      Assert-Wt (-not $r.Stderr.Contains($caKeyBlob)) 'The message MUST NOT show the file''s content'
    }
  }
  Test-WtCase 'WB36 CA check: A missing CA file and an empty one keep their own message, and the host''s files are left as they were' {
    $c = New-WtInstall -Config $defaultConfig -NoCa
    $r = Invoke-WtInstall -Case $c
    Assert-WtCaRefused -Case $c -Result $r -OldConfig $defaultConfig -Message $caMissing
    $c = New-WtInstall -Config $defaultConfig -CaBytes ([byte[]]@())
    $r = Invoke-WtInstall -Case $c
    Assert-WtCaRefused -Case $c -Result $r -OldConfig $defaultConfig -Message $caMissing
  }

  # --- sshd -t before the move, and the failed test's transaction ---------------------------------------------------------
  Test-WtCase 'Test: The program is given the temporary file''s full path as its one argument, beside sshd_config' {
    $c = New-WtInstall -Config $defaultConfig
    [void](Invoke-WtInstall -Case $c)
    $calls = @(Get-WtLines -Text (Read-WtText -Path $c.Calls) | Where-Object { $_ -notmatch '^\[-T\]' })
    Assert-WtEqual $calls.Count 1 'Calls of the program that are not -T'
    Assert-Wt ($calls[0] -match '^\[(.+)\] \[\]$') ("The program MUST be given exactly one argument: {0}" -f $calls[0])
    $arg = $Matches[1]
    Assert-Wt ([IO.Path]::IsPathRooted($arg)) 'The argument MUST be a full path'
    Assert-WtEqual (Split-Path -Parent $arg).TrimEnd('\') (Split-Path -Parent $c.Config).TrimEnd('\') 'The temporary file''s folder'
    Assert-Wt ($arg -ne $c.Config) 'The argument MUST be the temporary file, not sshd_config'
  }
  Test-WtCase 'Test: The file the program was given held the new bytes, and they are what sshd_config holds after' {
    $c = New-WtInstall -Config $defaultConfig
    [void](Invoke-WtInstall -Case $c)
    $expected = Get-WtExpectedConfig -Old $defaultConfig
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Copy) -Expected $expected -What 'The file as the sshd -t stand-in saw it'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $expected -What 'sshd_config'
  }
  Test-WtCase 'Test: After a passing test nothing but sshd_config, the CA file and sshd-restarted is left beside the file' {
    $c = New-WtInstall -Config $defaultConfig
    [void](Invoke-WtInstall -Case $c)
    Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') ((@('agentspace_ca.pub', 'sshd-restarted', 'sshd_config') | Sort-Object) -join ',') 'Files beside sshd_config'
  }
  Test-WtCase 'Test: A failing test keeps both files, removes the temporary file, restarts nothing and exits 1 with its line' {
    $c = New-WtInstall -Config $defaultConfig -TestExit 255
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr.Contains('install.ps1: sshd -t rejected the new sshd_config; the old files were kept and sshd was not restarted')) ("stderr MUST hold the line. {0}" -f (Format-WtRun $r))
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $defaultConfig -What 'sshd_config'
    Assert-WtEqual (Read-WtText -Path $c.Ca) "OLD-CA-KEY`n" 'The old CA file MUST be put back'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted'
    Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config (the temporary file MUST be removed)'
  }
  Test-WtCase 'Test: A failing test keeps the old CA file byte for byte, with several keys in it' {
    $oldCa = "ssh-ed25519 KEY-ONE one`r`nssh-ed25519 KEY-TWO two"
    $c = New-WtInstall -Config $defaultConfig -TestExit 3 -OldCa $oldCa
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Ca) -Expected $script:WtUtf8.GetBytes($oldCa) -What 'The CA file'
  }
  Test-WtCase 'Test: A failing test leaves a config that already held the lines as it was too' {
    # With one line of an older install, since a file that needs no change is not tested.
    $already = $latin1.GetBytes($latin1.GetString((Get-WtExpectedConfig -Old $defaultConfig)).Replace('LoginGraceTime 30', 'LoginGraceTime 60'))
    $c = New-WtInstall -Config $already -TestExit 255
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $already -What 'sshd_config'
  }
  Test-WtCase 'Test: The sshd_config''s own access rules are on the new file' {
    $c = New-WtInstall -Config $defaultConfig
    $acl = Get-Acl -LiteralPath $c.Config
    $acl.SetAccessRuleProtection($true, $false)
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($me, 'FullControl', 'Allow'))
    Set-Acl -LiteralPath (Assert-ConformancePath -ConformanceHome $testHome -Path $c.Config) -AclObject $acl
    $before = Get-WtSddl -Path $c.Config
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    # The access rules name accounts, so a reason says only that they differ, never what they are.
    Assert-Wt ((Get-WtSddl -Path $c.Config) -ceq $before) 'sshd_config''s access rules after the edit are not the old file''s (the temporary file MUST take the rules of sshd_config)'
  }

  # --- Step 9 as a host runs it, with no seam (#0672) ---------------------------------------------------------------------------------
  # The step's own functions, taken from the script's parse tree, over a stand-in for sshd.exe and one for Restart-Service. The
  # stand-in answers as Windows' sshd 9.5p2 did on a host on 2026-12-29, started as setup.ps1's worker starts its steps: a file
  # with a wrong word is two lines on stderr and exit 255, and -T gives the settings with exit 0. In an ssh session with no
  # terminal the same sshd says its first line and does not end, and ssh.exe did the same after both errors tried; no step runs in one.
  # The first $Refuses restarts fail, as one with an address that the host does not have did there, and the first $Dies seem to
  # come out and leave an sshd that has ended. sshd's service is in $State before them.
  function Invoke-WtRealStep {
    param([Parameter(Mandatory)]$Case, [string]$Settings = $probeWithout, [int]$Refuses = 0, [int]$Dies = 0, [string]$State = 'Running')
    $tree = [Management.Automation.Language.Parser]::ParseFile($Case.Script, [ref]$null, [ref]$null)
    $dir = New-WtFolder -TestHome $testHome -Path (Join-Path $Case.Dir 'real')
    $sshd = Join-Path $dir 'sshd.cmd'
    Write-WtText -TestHome $testHome -Path $sshd -Text (@(
        '@echo off'
        'setlocal'
        '>>"%~dp0calls.txt" echo %*'
        'if "%~1"=="-T" goto settings'
        '"%SystemRoot%\System32\findstr.exe" /b /c:"AgentspaceNoSuchWord" "%~3" >nul || exit /b 0'
        '1>&2 echo %~3: line 1: Bad configuration option: AgentspaceNoSuchWord'
        '1>&2 echo %~3: terminating, 1 bad configuration options'
        'exit /b 255'
        ':settings'
        'type "%~dp0settings.txt"'
        'exit /b 0') -join "`r`n")
    Write-WtText -TestHome $testHome -Path (Join-Path $dir 'settings.txt') -Text $Settings
    $names = 'Write-AgentspaceOut', 'Write-AgentspaceError', 'Get-AgentspaceUnixNow', 'Test-AgentspaceSameBytes', 'Copy-AgentspaceAccessRules', 'Invoke-AgentspaceSshd', 'Get-AgentspaceFingerprint', 'Test-AgentspaceCaFile', 'Write-AgentspaceWarning', 'Restart-AgentspaceSshd', 'Write-AgentspaceSshdFile', 'Move-AgentspaceSshdFile', 'Set-AgentspaceSshdCa', 'Complete-AgentspaceSshdChange', 'Install-AgentspaceSshdConfig'
    $text = @('param([string]$Config, [string]$Sshd)', '$ErrorActionPreference = ''Stop''')
    $text += foreach ($name in $names) { @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name }, $true))[0].Extent.Text }
    $text += foreach ($name in '$sshKeygenExe', '$penaltyLine') { @($tree.FindAll({ param($n) $n -is [Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ceq $name }, $true))[0].Extent.Text }
    $text += @(
      ('$script:asked = 0; $script:state = ''' + $State + '''')
      ('function Restart-Service { [Console]::Out.WriteLine(''Restart-Service '' + ($args -join '' '')); $script:asked++; if ($script:asked -le ' + $Refuses + ') { throw ''Failed to start service sshd'' }; $script:state = $(if ($script:asked -le ' + $Dies + ') { ''Stopped'' } else { ''Running'' }) }')
      'function Get-Service { [pscustomobject]@{ Status = $script:state } }'
      'function Get-CimInstance { [pscustomobject]@{ State = $script:state; ProcessId = $PID; CreationDate = (Get-Process -Id $PID).StartTime } }'
      'function Start-Sleep { param([double]$Seconds, [int]$Milliseconds) }'
      '$sshdExe = $Sshd'
      'Install-AgentspaceSshdConfig $Config '''''
      'exit 0')
    $driver = Join-Path $Case.Stage 'real-step.ps1'
    Write-WtText -TestHome $testHome -Path $driver -Text ($text -join "`r`n")
    $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override @{ POWERSHELL_TELEMETRY_OPTOUT = '1' }
    $r = Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver, $Case.Config, $sshd) -ChildEnvironment $childEnv -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
    return [pscustomobject]@{ Result = $r; Calls = @(Get-WtLines -Text (Read-WtText -Path (Join-Path $dir 'calls.txt'))) }
  }
  Test-WtCase 'Real step: A new file that sshd finds wrong ends the install with its line after sshd''s own words, and changes nothing' {
    $old = $latin1.GetBytes("AgentspaceNoSuchWord yes`r`n")
    $c = New-WtInstall -Config $old
    $run = Invoke-WtRealStep -Case $c
    Assert-WtEqual $run.Result.ExitCode 1 ('Exit code. {0}' -f (Format-WtRun $run.Result))
    Assert-Wt ($run.Result.Stderr.Contains('line 1: Bad configuration option: AgentspaceNoSuchWord')) ('What sshd says MUST be passed on. {0}' -f (Format-WtRun $run.Result))
    Assert-Wt ($run.Result.Stderr.Contains('install.ps1: sshd -t rejected the new sshd_config; the old files were kept and sshd was not restarted')) ('stderr MUST hold the line. {0}' -f (Format-WtRun $run.Result))
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $old -What 'sshd_config'
    Assert-WtEqual (Read-WtText -Path $c.Ca) "OLD-CA-KEY`n" 'The CA file'
    Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
    Assert-Wt (-not $run.Result.Stdout.Contains('Restart-Service')) 'sshd MUST NOT be restarted'
  }
  Test-WtCase 'Real step: A new file that sshd takes is put in place, sshd is restarted once, and its settings are read back as Windows'' sshd writes them' {
    $c = New-WtInstall -Config $defaultConfig
    $run = Invoke-WtRealStep -Case $c
    Assert-WtEqual "$($run.Result.ExitCode)|$($run.Result.Stderr.Trim())" '0|' 'The exit code and stderr'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected (Get-WtExpectedConfig -Old $defaultConfig) -What 'sshd_config'
    Assert-WtEqual ([regex]::Matches($run.Result.Stdout, '(?m)^Restart-Service -Name sshd -Force\r?$').Count) 1 'Restarts of sshd'
    Assert-WtEqual (@($run.Calls | ForEach-Object { ($_ -split ' ')[0] }) -join ' ') '-T -t -T' 'The questions'
  }
  Test-WtCase 'Real step [I-PUT-BACK]: An sshd that does not start with the new file, or ends right after its start, gets the old one back, byte for byte, and is started with it; the run is a failure that says whether it runs' {
    $refused = 'Failed to start service sshd'
    foreach ($row in @(@(1, 0, $refused, 'runs with them', 2), @(4, 0, $refused, 'runs with them', 5), @(7, 0, $refused, 'does not start with them either, so this host takes no ssh until that is put right', 7), @(0, 1, 'it ended right after its start', 'runs with them', 2))) {
      $c = New-WtInstall -Config $defaultConfig
      $run = Invoke-WtRealStep -Case $c -Refuses $row[0] -Dies $row[1]
      Assert-WtEqual $run.Result.ExitCode 1 ('Exit code. {0}' -f (Format-WtRun $run.Result))
      Assert-Wt ($run.Result.Stderr.Contains('install.ps1: sshd did not start with the new sshd_config (' + $row[2] + '); the old files were put back, and sshd ' + $row[3])) ('stderr MUST hold the line. {0}' -f (Format-WtRun $run.Result))
      Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $defaultConfig -What 'sshd_config'
      Assert-WtEqual (Read-WtText -Path $c.Ca) "OLD-CA-KEY`n" 'The CA file'
      Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
      Assert-WtEqual ([regex]::Matches($run.Result.Stdout, '(?m)^Restart-Service ').Count) $row[4] 'Restarts of sshd'
    }
  }
  Test-WtCase 'Real step [I-STOPPED]: Lines that are there already have a stopped sshd started, and never cost one that runs, whatever else somebody wrote into the file' {
    $already = Get-WtExpectedConfig -Old $defaultConfig
    $mistyped = Get-WtExpectedConfig -Old ([byte[]]($defaultConfig + $latin1.GetBytes("AgentspaceNoSuchWord yes`r`n")))
    foreach ($row in @(@('Running', $already, 0, 0), @('Running', $mistyped, 0, 0), @('Stopped', $already, 0, 1), @('Stopped', $already, 2, 3), @('Stopped', $already, 6, 6))) {
      $c = New-WtInstall -Config $row[1]
      $run = Invoke-WtRealStep -Case $c -State $row[0] -Refuses $row[2]
      Assert-WtEqual ([regex]::Matches($run.Result.Stdout, '(?m)^Restart-Service ').Count) $row[3] ('Restarts of sshd ({0})' -f $row[0])
      Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $row[1] -What 'sshd_config'
      if ($row[2] -eq 6) {
        Assert-Wt ($run.Result.ExitCode -eq 1 -and $run.Result.Stderr.Contains('install.ps1: sshd does not start with its sshd_config (Failed to start service sshd), so this host takes no ssh until that is put right')) ('One that does not start MUST be a failure. {0}' -f (Format-WtRun $run.Result))
        continue
      }
      $line = 'Installed: sshd_config holds the agentspace lines (already there)'
      if ($row[3]) { $line += '; sshd was stopped and was started' }
      Assert-WtEqual $run.Result.ExitCode 0 ('Exit code. {0}' -f (Format-WtRun $run.Result))
      Assert-Wt (@(Get-WtLines -Text $run.Result.Stdout) -ccontains $line) ("stdout MUST hold: {0}. {1}" -f $line, (Format-WtRun $run.Result))
    }
  }
  Test-WtCase 'Real step [I-CUT]: A run that was cut between the new file and sshd''s restart is finished by the next one, and undone when sshd does not start; the old file that it kept is only removed when sshd has read the new one since' {
    $already = Get-WtExpectedConfig -Old $defaultConfig
    $c = New-WtInstall -Config $already
    Write-WtBytes -TestHome $testHome -Path (Join-Path $c.Ssh 'sshd_config.agentspace-old') -Bytes $defaultConfig
    [IO.File]::SetLastWriteTimeUtc((Assert-ConformancePath -ConformanceHome $testHome -Path $c.Config), [DateTime]::UtcNow.AddHours(-1))
    $run = Invoke-WtRealStep -Case $c
    Assert-WtEqual "$($run.Result.ExitCode)|$($run.Result.Stdout.Contains('Restart-Service'))" '0|False' 'The exit code, and whether an sshd that has read the file was restarted'
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $already -What 'sshd_config'
    Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
    foreach ($refuses in 0, 1) {
      $c = New-WtInstall -Config $already
      # The file is newer than the sshd that runs.
      [IO.File]::SetLastWriteTimeUtc((Assert-ConformancePath -ConformanceHome $testHome -Path $c.Config), [DateTime]::UtcNow.AddHours(1))
      Write-WtBytes -TestHome $testHome -Path (Join-Path $c.Ssh 'sshd_config.agentspace-old') -Bytes $defaultConfig
      $run = Invoke-WtRealStep -Case $c -Refuses $refuses
      Assert-WtEqual $run.Result.ExitCode $refuses ('Exit code. {0}' -f (Format-WtRun $run.Result))
      Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $(if ($refuses) { $defaultConfig } else { $already }) -What 'sshd_config'
      Assert-WtEqual ((Get-WtNames -Path $c.Ssh) -join ',') 'agentspace_ca.pub,sshd_config' 'Files beside sshd_config'
      Assert-WtEqual ([regex]::Matches($run.Result.Stdout, '(?m)^Restart-Service ').Count) ($refuses + 1) 'Restarts of sshd'
      if (-not $refuses) { Assert-Wt (@(Get-WtLines -Text $run.Result.Stdout) -ccontains 'Installed: sshd_config holds the agentspace lines (already there); sshd was restarted, which an earlier run did not come to') ('The line. {0}' -f (Format-WtRun $run.Result)) }
    }
  }
  Test-WtCase 'Real step [I-ONE-STEP] (text): sshd_config and the CA''s key are replaced in one step and never emptied or deleted first, and a key that is the same is not written' {
    $c = New-WtInstall -Config (Get-WtExpectedConfig -Old $defaultConfig)
    Write-WtBytes -TestHome $testHome -Path $c.Ca -Bytes (Read-WtBytes -Path (Join-Path $c.Stage 'agentspace_ca.pub'))
    [IO.File]::SetLastWriteTimeUtc((Assert-ConformancePath -ConformanceHome $testHome -Path $c.Ca), [DateTime]::new(2020, 1, 1, 0, 0, 0, [DateTimeKind]::Utc))
    Assert-WtEqual (Invoke-WtRealStep -Case $c).Result.ExitCode 0 'Exit code'
    Assert-WtEqual ([IO.File]::GetLastWriteTimeUtc($c.Ca).Year) 2020 'The year in which the same key was written'
    $tree = [Management.Automation.Language.Parser]::ParseFile($c.Script, [ref]$null, [ref]$null)
    $step = foreach ($name in 'Install-AgentspaceSshdConfig', 'Complete-AgentspaceSshdChange', 'Set-AgentspaceSshdCa', 'Move-AgentspaceSshdFile') {
      $tree.Find({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name }.GetNewClosure(), $true).Extent.Text
    }
    $calls = @([regex]::Matches(($step -join "`n"), '(?m)^(?!\s*#).*(Move-Item|Copy-Item|WriteAllBytes)') | ForEach-Object { $_.Value.Trim() })
    Assert-WtEqual ($calls -join ' / ') '' 'Lines that delete or empty a file before it is whole'
    Assert-Wt (($step -join "`n").Contains('[IO.File]::Move($From, $To, $true)')) 'The one step'
  }
  Test-WtCase 'Recovery (text): Each full run has Windows start an sshd that ended by itself again, three times and then no more, once step 9 is done' {
    $text = [IO.File]::ReadAllText((Join-Path $resolvedDir 'install.ps1')).Replace("`r`n", "`n")
    Assert-Wt ($text.Contains("`nInstall-AgentspaceSshdConfig `$hostSshdConfig ''`nSet-AgentspaceSshdRecovery`n")) 'It MUST come right after step 9'
    Assert-Wt ($text.Contains("    & 'C:\Windows\System32\sc.exe' failure (Get-Service -Name 'sshd').Name reset= 3600 actions= restart/5000/restart/30000/restart/120000//0 | Out-Null`n")) 'The setting'
  }
  Test-WtCase 'Real step: Settings that another line overrides are a failure that names them' {
    $c = New-WtInstall -Config $defaultConfig
    $run = Invoke-WtRealStep -Case $c -Settings ($probeWithout.Replace('passwordauthentication no', 'passwordauthentication yes'))
    Assert-WtEqual $run.Result.ExitCode 1 'Exit code'
    Assert-Wt ($run.Result.Stderr -match 'install\.ps1: sshd reports ''.*passwordauthentication yes.*''; another setting overrides the agentspace lines of sshd_config') ('stderr MUST name the setting. {0}' -f (Format-WtRun $run.Result))
  }

  # --- PerSourcePenaltyExemptList (WB22) --------------------------------------------------------------------------------------
  Test-WtCase 'Penalties: With the keyword in the probe''s output the exemption line is written before the end line' {
    $c = New-WtInstall -Config $defaultConfig -Probe $probeWith
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig -Exempt
    $t = $latin1.GetString((Read-WtBytes -Path $c.Config))
    Assert-Wt ($t.Contains("$exemptLine`r`n# agentspace end`r`n")) 'The exemption line MUST be the last line before # agentspace end'
  }
  Test-WtCase 'Penalties: Without the keyword in the probe''s output no exemption line is written' {
    $c = New-WtInstall -Config $defaultConfig -Probe $probeWithout
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig
    Assert-Wt (-not ((Read-WtText -Path $c.Config).Contains('PerSourcePenaltyExemptList'))) 'No exemption line MUST be written'
  }
  Test-WtCase 'Penalties: A probe with no output at all writes no exemption line' {
    $c = New-WtInstall -Config $defaultConfig -Probe ''
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $defaultConfig
  }
  Test-WtCase 'Penalties: The probe is the program given the one argument -T' {
    $c = New-WtInstall -Config $defaultConfig -Probe $probeWith
    [void](Invoke-WtInstall -Case $c)
    $calls = @(Get-WtLines -Text (Read-WtText -Path $c.Calls))
    Assert-Wt ($calls -contains '[-T] []') ("The program MUST be run once with the one argument -T: {0}" -f ($calls -join ' '))
  }
  Test-WtCase 'Penalties: A host that gains the keyword has its lines rewritten and sshd restarted' {
    $c = New-WtInstall -Config $defaultConfig -Probe $probeWithout
    [void](Invoke-WtInstall -Case $c)
    Remove-WtFile -TestHome $testHome -Path $c.Restarted
    Write-WtText -TestHome $testHome -Path (Join-Path (Split-Path -Parent $c.Standin) 'probe-output.txt') -Text $probeWith
    $r = Invoke-WtInstall -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    $expected = Get-WtExpectedConfig -Old $defaultConfig -Exempt
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Config) -Expected $expected -What 'sshd_config'
    Assert-Wt ($null -ne (Read-WtUnixLine -Path $c.Restarted)) 'sshd MUST be restarted: the lines'' bytes changed'
  }
  Test-WtCase 'Penalties: With the keyword, a second run changes nothing and restarts nothing' {
    $c = New-WtInstall -Config $defaultConfig -Probe $probeWith
    [void](Invoke-WtInstall -Case $c)
    Remove-WtFile -TestHome $testHome -Path $c.Restarted
    $r = Invoke-WtInstall -Case $c
    Assert-WtStdoutLine -Result $r -Pattern '\(already there\)$'
    Assert-Wt (-not (Test-Path -LiteralPath $c.Restarted)) 'sshd MUST NOT be restarted'
  }
  Test-WtCase 'Penalties: An old block that held the exemption line is replaced whole, not added to' {
    $old = $latin1.GetBytes((($agentspaceLines[0..($agentspaceLines.Count - 2)] + $exemptLine + $agentspaceLines[-1]) -join "`r`n") + "`r`nPort 22`r`n")
    $c = New-WtInstall -Config $old -Probe $probeWithout
    $r = Invoke-WtInstall -Case $c
    Assert-WtEdited -Case $c -Result $r -Old $old
    Assert-Wt (-not ((Read-WtText -Path $c.Config).Contains('PerSourcePenaltyExemptList'))) 'The old exemption line MUST go when this sshd lacks the keyword'
  }

  # --- The seam is all or nothing --------------------------------------------------------------------------------------------------
  $installNames = @('AGENTSPACE_INSTALL_ONLY', 'AGENTSPACE_SSHD_CONFIG', 'AGENTSPACE_SSHD_TEST_PROGRAM')
  foreach ($subset in @(@(0), @(1), @(2), @(0, 1), @(0, 2), @(1, 2))) {
    $label = ($subset | ForEach-Object { $installNames[$_] -replace '^AGENTSPACE_', '' }) -join ' and '
    $subsetCopy = @($subset)
    Test-WtCase ("Seam: Only $label set is refused, nothing done") {
      # The stage holds no CA, so a script that ignored the seam would stop at its own CA check.
      $c = New-WtInstall -Config $defaultConfig -NoCa
      $all = Get-WtInstallSeam -Case $c
      $seam = @{ AGENTSPACE_INSTALL_ONLY = $null; AGENTSPACE_SSHD_CONFIG = $null; AGENTSPACE_SSHD_TEST_PROGRAM = $null }
      foreach ($i in $subsetCopy) { $seam[$installNames[$i]] = $all[$installNames[$i]] }
      $before = Get-WtSnapshot -Path $c.Ssh
      $r = Invoke-WtInstall -Case $c -Seam $seam
      Assert-WtSeamRefusal -Result $r -ScriptName $scriptName -Variables $installNames
      Assert-WtEqual (Get-WtSnapshot -Path $c.Ssh) $before 'The ssh folder'
      Assert-Wt (-not (Test-Path -LiteralPath $c.Calls)) 'The stand-in program MUST NOT be run'
    }
  }
  Test-WtCase 'Seam: Under it steps 1 to 8 and 10 are skipped: the install makes no folder in the home but its own stage' {
    $c = New-WtInstall -Config $defaultConfig
    $before = (Get-WtSnapshot -Path (Split-Path -Parent $testHome.StateDir)) + (Get-WtSnapshot -Path $testHome.SshDir)
    [void](Invoke-WtInstall -Case $c)
    Assert-WtEqual ((Get-WtSnapshot -Path (Split-Path -Parent $testHome.StateDir)) + (Get-WtSnapshot -Path $testHome.SshDir)) $before 'The home''s .agentspace and .ssh'
  }
  Test-WtCase 'Seam: Nothing was written outside the throwaway home (plant lk4-leak-by-child)' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
