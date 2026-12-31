#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-touch.ps1 (E1.05-T01-S02, #0431; D153 F11, F12; D156 T9), written from
# docs/operator.md, "The proof of life" and "The tests' seams", and not from the script: the Windows twin
# of box/tests/test_agentspace_touch.py. The program stamps the proof file's last write time, alone or
# around a command given after `--`, and prints nothing of its own on stdout.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_ALIVE_FILE, the proof file, and
# AGENTSPACE_TOUCH_SECONDS, the seconds between stamps (a value that is not 1 to 6 digits, or is 0, is
# 300). They are for these tests alone (D63). The script's folder is -ScriptDir (default: box/windows
# beside this folder), so a plant proof can point it at a copy. The commands run under it are pwsh (this
# test's own) and cmd.exe, by full path in the cases by -File.
#
# Two ways of calling it (E1.15-T02-S07, #0559). "By -File" is `pwsh -NoProfile -File <path> ...`, as the Git
# Bash shim calls it. "By name" is a call from inside a running PowerShell, which the cases make from a driver
# script of their own, under PowerShell 7 and under Windows PowerShell 5.1: the program's name, its file's name
# and `& <path>`. PowerShell takes an unquoted `--` away from such a call, so the two differ.
#
# No process is ended but by the object of one that a case started, or by the ID such a process noted of itself
# and of its parent. A label in brackets names the plant that fails the case
# (conformance/operator/plants/README.md, "The v1.15 proof of life plants").
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptName = 'agentspace-touch'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome
$cmdExe = Join-Path $env:SystemRoot 'System32\cmd.exe'

# A case: the proof file's path (not made until a case makes it) and a folder for the case's records.
function New-WtTouch {
  param([switch]$WithFile, [long]$AgoSeconds = 3600)
  $dir = New-WtCase -TestHome $testHome
  $c = [pscustomobject]@{ Dir = $dir; Alive = Join-Path $dir 'alive'; Record = Join-Path $dir 'record.txt'; Old = (Get-WtUnixNow) - $AgoSeconds }
  if ($WithFile) { Write-WtText -TestHome $testHome -Path $c.Alive -Text "proof`n" -WrittenUnix $c.Old }
  return $c
}

function Get-WtAliveUnix {
  param([Parameter(Mandatory)]$Case)
  return [DateTimeOffset]::new((Get-Item -LiteralPath $Case.Alive).LastWriteTimeUtc).ToUnixTimeSeconds()
}

function Invoke-WtTouch {
  param([Parameter(Mandatory)]$Case, [string[]]$Arguments = @(), [hashtable]$Extra = @{})
  $seam = @{ AGENTSPACE_ALIVE_FILE = $Case.Alive; AGENTSPACE_TOUCH_SECONDS = $null }
  foreach ($k in $Extra.Keys) { $seam[$k] = $Extra[$k] }
  return Invoke-WtScript -TestHome $testHome -ScriptPath $scriptPath -Seam $seam -Arguments $Arguments
}

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # --- The plain form ---------------------------------------------------------------------------------------------
  Test-WtCase 'Plain [T-NOSTAMP]: It sets the proof file''s last write time to now, exits 0, and prints nothing' {
    $c = New-WtTouch -WithFile
    $r = Invoke-WtTouch -Case $c
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-WtEqual $r.Stderr '' 'stderr'
    Assert-Wt ([math]::Abs((Get-WtAliveUnix -Case $c) - (Get-WtUnixNow)) -lt 60) 'The proof file MUST have a last write time of now'
  }
  Test-WtCase 'Plain: The content of the proof file is never read or written' {
    $c = New-WtTouch -WithFile
    [void](Invoke-WtTouch -Case $c)
    Assert-WtEqual (Read-WtText -Path $c.Alive) "proof`n" 'The proof file''s content'
  }
  Test-WtCase 'Plain: A missing proof file is exit 1 with one line on stderr, nothing on stdout, and no file made' {
    $c = New-WtTouch
    $r = Invoke-WtTouch -Case $c
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
    Assert-Wt (@(Get-WtLines -Text $r.Stderr)[0].StartsWith('agentspace-touch: ')) ("The line MUST start 'agentspace-touch: ': {0}" -f $r.Stderr)
    Assert-Wt (-not (Test-Path -LiteralPath $c.Alive)) 'The program MUST NOT make the proof file'
  }
  Test-WtCase 'Help: Quiet jobs, examples and exits, without a stamp' {
    foreach ($flag in '-h', '--help') {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtTouch -Case $c -Arguments @($flag)
      Assert-WtEqual $r.ExitCode 0 'Help exit'
      Assert-WtEqual $r.Stderr '' 'Help stderr'
      Assert-WtEqual (Get-WtAliveUnix -Case $c) $c.Old 'Proof time after help'
      foreach ($phrase in 'proof of life', '5 minutes', 'agentspace-touch -- pwsh', '127') {
        Assert-Wt ($r.Stdout.Contains($phrase)) ("Missing help text for {0}" -f $phrase)
      }
      foreach ($line in Get-WtLines -Text $r.Stdout) { Assert-Wt ($line.Length -le 80) 'Help line too long' }
    }
  }
  Test-WtCase 'Usage: Every other shape is exit 2 with a usage line on stderr, nothing on stdout and no stamp' {
    foreach ($shape in @(@('x'), @('--'), @('-h', 'x'), @('true'), @('a', '--', 'b'), @('--words', 'x'), @('--words'))) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtTouch -Case $c -Arguments $shape
      Assert-WtEqual $r.ExitCode 2 ("Exit code for '{0}'" -f ($shape -join ' '))
      Assert-WtEqual $r.Stdout '' 'stdout'
      Assert-Wt ($r.Stderr.StartsWith('Usage: agentspace-touch')) ("stderr MUST start 'Usage: agentspace-touch': {0}" -f $r.Stderr)
      Assert-WtEqual (Get-WtAliveUnix -Case $c) $c.Old 'The proof file''s time after a usage error'
    }
  }

  # --- The command form -------------------------------------------------------------------------------------------
  Test-WtCase 'Command [T-EXIT]: The command''s exit code is the program''s' {
    foreach ($code in @(0, 3, 17, 255)) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtTouch -Case $c -Arguments @('--', $cmdExe, '/c', "exit $code")
      Assert-WtEqual $r.ExitCode $code 'Exit code'
      Assert-WtEqual $r.Stdout '' 'stdout'
    }
  }
  Test-WtCase 'Command: The first stamp is made before the command ends' {
    $c = New-WtTouch -WithFile
    $r = Invoke-WtTouch -Case $c -Arguments @('--', $cmdExe, '/c', 'exit 0')
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-Wt ([math]::Abs((Get-WtAliveUnix -Case $c) - (Get-WtUnixNow)) -lt 60) 'The proof file MUST have a last write time of now'
  }
  Test-WtCase 'Command [T-STDOUT]: Stdout holds only the command''s output, and stderr only its errors' {
    $c = New-WtTouch -WithFile
    $r = Invoke-WtTouch -Case $c -Arguments @('--', $cmdExe, '/c', 'echo to-out& 1>&2 echo to-err& exit 4')
    Assert-WtEqual $r.ExitCode 4 'Exit code'
    Assert-WtEqual (($r.Stdout -split "`r?`n" | Where-Object { $_ -ne '' }) -join '|') 'to-out' 'stdout'
    Assert-WtEqual (($r.Stderr -split "`r?`n" | Where-Object { $_ -ne '' }) -join '|') 'to-err' 'stderr'
  }
  Test-WtCase 'Command: A command that cannot be found is exit 127 with a line on stderr and nothing on stdout' {
    $c = New-WtTouch -WithFile
    $r = Invoke-WtTouch -Case $c -Arguments @('--', 'agentspace-no-such-command-1')
    Assert-WtEqual $r.ExitCode 127 'Exit code'
    Assert-WtEqual $r.Stdout '' 'stdout'
    Assert-Wt ($r.Stderr.Trim() -ne '') 'stderr MUST name the failure'
  }
  Test-WtCase 'Command [T-NOLOOP]: With a 1-second interval a 4-second command sees the proof file''s time advance at least twice (plant at8-loop-never-stamps)' {
    $c = New-WtTouch -WithFile
    $inner = '$f = ''' + $c.Alive + '''; $o = ''' + $c.Record + '''; 1..8 | ForEach-Object { Start-Sleep -Milliseconds 500; (Get-Item -LiteralPath $f).LastWriteTimeUtc.Ticks | Add-Content -LiteralPath $o }'
    $r = Invoke-WtTouch -Case $c -Arguments @('--', $script:WtPwsh, '-NoProfile', '-NonInteractive', '-Command', $inner) -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    $seen = @(Get-WtLines -Text (Read-WtText -Path $c.Record) | Select-Object -Unique)
    Assert-Wt ($seen.Count -ge 3) ("The first stamp and at least two more MUST show: {0} distinct times" -f $seen.Count)
  }
  Test-WtCase 'Command: With the default interval a 2-second command sees one time throughout (the control)' {
    $c = New-WtTouch -WithFile
    $inner = '$f = ''' + $c.Alive + '''; $o = ''' + $c.Record + '''; 1..4 | ForEach-Object { Start-Sleep -Milliseconds 500; (Get-Item -LiteralPath $f).LastWriteTimeUtc.Ticks | Add-Content -LiteralPath $o }'
    $r = Invoke-WtTouch -Case $c -Arguments @('--', $script:WtPwsh, '-NoProfile', '-NonInteractive', '-Command', $inner)
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    $seen = @(Get-WtLines -Text (Read-WtText -Path $c.Record) | Select-Object -Unique)
    Assert-WtEqual $seen.Count 1 'Distinct times seen'
  }
  Test-WtCase 'Command: An interval that is not 1 to 6 digits, or is 0, is 300' {
    foreach ($value in @('abc', '0', '1234567', '-1', '1.5')) {
      $c = New-WtTouch -WithFile
      $inner = '$f = ''' + $c.Alive + '''; $o = ''' + $c.Record + '''; 1..3 | ForEach-Object { Start-Sleep -Milliseconds 500; (Get-Item -LiteralPath $f).LastWriteTimeUtc.Ticks | Add-Content -LiteralPath $o }'
      $r = Invoke-WtTouch -Case $c -Arguments @('--', $script:WtPwsh, '-NoProfile', '-NonInteractive', '-Command', $inner) -Extra @{ AGENTSPACE_TOUCH_SECONDS = $value }
      Assert-WtEqual $r.ExitCode 0 'Exit code'
      $seen = @(Get-WtLines -Text (Read-WtText -Path $c.Record) | Select-Object -Unique)
      Assert-WtEqual $seen.Count 1 ("Distinct times seen with AGENTSPACE_TOUCH_SECONDS={0}" -f $value)
    }
  }
  Test-WtCase 'Command: A proof file that cannot be stamped warns once, and changes neither the exit code nor the command' {
    $c = New-WtTouch
    $r = Invoke-WtTouch -Case $c -Arguments @('--', $cmdExe, '/c', 'echo ran& exit 5')
    Assert-WtEqual $r.ExitCode 5 'Exit code'
    Assert-Wt ($r.Stdout -match '(?m)^ran\s*$') ("The command MUST still run: {0}" -f $r.Stdout)
    Assert-WtEqual @(Get-WtLines -Text $r.Stderr).Count 1 'stderr lines'
  }

  # --- By name, and what both ways share (E1.15-T02-S07, #0559) ------------------------------------------------------
  $engines = @(
    [pscustomobject]@{ Name = 'PowerShell 7'; Path = $script:WtPwsh; Seven = $true },
    [pscustomobject]@{ Name = 'Windows PowerShell 5.1'; Path = (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'); Seven = $false }
  )

  # The command under the program. It reads its own command line, since PowerShell splits some arguments in $args.
  $probe = Join-Path $testHome.Root 'probe.ps1'
  Write-WtText -TestHome $testHome -Path $probe -Text @'
$raw = [Environment]::GetCommandLineArgs()
$at = [Array]::IndexOf($raw, '-File') + 2
$mode = $raw[$at]
$record = $raw[$at + 1]
$more = @($raw | Select-Object -Skip ($at + 2))
function Add-Line([string]$Text) { [IO.File]::AppendAllText($record, $Text + "`n") }
switch ($mode) {
  # Each argument, in base64 so that an empty one and one with a space show as they are.
  'args' { foreach ($a in $more) { Add-Line ('a:' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($a))) }; Add-Line 'end' }
  # The proof file's time as this command finds it.
  'seen' { Add-Line ([string][DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($more[0])).ToUnixTimeSeconds()) }
  'stdin' { $to = [IO.File]::Create($record); [Console]::OpenStandardInput().CopyTo($to); $to.Dispose() }
  'stamps' { 1..8 | ForEach-Object { Start-Sleep -Milliseconds 500; Add-Line ([string][IO.File]::GetLastWriteTimeUtc($more[0]).Ticks) } }
  # Notes its own ID and its parent's, the program's, and ends once the release file is there, or after 90 seconds.
  'hold' {
    [IO.File]::WriteAllText($record + '.part', ('{0} {1}' -f $PID, (Get-Process -Id $PID).Parent.Id))
    [IO.File]::Move($record + '.part', $record)
    for ($i = 0; $i -lt 900 -and -not (Test-Path -LiteralPath $more[0]); $i++) { Start-Sleep -Milliseconds 100 }
  }
}
exit 0
'@

  # A string as a PowerShell literal, for a driver's text.
  function ConvertTo-WtLiteral([string]$Text) { return "'" + $Text.Replace("'", "''") + "'" }

  # The probe as a driver types it, up to its mode, and as an argument list.
  $probeTyped = '{0} -NoProfile -NonInteractive -ExecutionPolicy Bypass -File {1}' -f (ConvertTo-WtLiteral $script:WtPwsh), (ConvertTo-WtLiteral $probe)
  $probeList = @($script:WtPwsh, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $probe)

  # A driver's file and its child environment. The folders of $First come first on the PATH.
  function New-WtDriver {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)][string]$Text, [hashtable]$Extra = @{}, [string[]]$First = @())
    $driver = Join-Path $Case.Dir 'driver.ps1'
    $head = '$ProgressPreference = ''SilentlyContinue''' + "`r`n" +
      '$record = ' + (ConvertTo-WtLiteral $Case.Record) + "`r`n" +
      '$alive = ' + (ConvertTo-WtLiteral $Case.Alive) + "`r`n" +
      'function Add-Record([string]$Text) { [IO.File]::AppendAllText($record, $Text + "`n") }' + "`r`n" +
      'function Get-Alive { return [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($alive)).ToUnixTimeSeconds() }' + "`r`n" +
      'function Set-AliveOld { [IO.File]::SetLastWriteTimeUtc($alive, [DateTimeOffset]::FromUnixTimeSeconds(' + $Case.Old + ').UtcDateTime) }' + "`r`n"
    Write-WtText -TestHome $testHome -Path $driver -Text ($head + $Text + "`r`n")
    $path = (@($First) + @((Split-Path -Parent $scriptPath), $testHome.GuardBin, $env:PATH)) -join [IO.Path]::PathSeparator
    $seam = @{ AGENTSPACE_ALIVE_FILE = $Case.Alive; AGENTSPACE_TOUCH_SECONDS = $null; POWERSHELL_TELEMETRY_OPTOUT = '1'; PATH = $path }
    foreach ($k in $Extra.Keys) { $seam[$k] = $Extra[$k] }
    return [pscustomobject]@{
      Arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $driver)
      Environment = Get-ConformanceChildEnvironment -ConformanceHome $testHome -Override $seam
    }
  }

  # Runs a driver to its end.
  function Invoke-WtByName {
    param([Parameter(Mandatory)]$Case, [Parameter(Mandatory)]$Engine, [Parameter(Mandatory)][string]$Text, [hashtable]$Extra = @{}, [string[]]$First = @())
    $d = New-WtDriver -Case $Case -Text $Text -Extra $Extra -First $First
    return Start-ConformanceProcess -FilePath $Engine.Path -Arguments $d.Arguments -ChildEnvironment $d.Environment -TimeoutSeconds 120 -WorkingDirectory $testHome.UserProfile
  }

  function Get-WtRecord([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return '' }
    return (@(Get-WtLines -Text (Read-WtText -Path $Path)) | ForEach-Object { $_.TrimStart([char]0xFEFF).TrimEnd() }) -join '|'
  }

  # The driver printed nothing: what the program or its command printed to the console shows here.
  function Assert-WtSilent($Result) {
    Assert-WtEqual $Result.ExitCode 0 ("The driver's exit code. {0}" -f (Format-WtRun $Result))
    Assert-WtEqual $Result.Stdout.Trim() '' 'Nothing MAY reach the caller''s own stdout'
    Assert-WtEqual $Result.Stderr.Trim() '' 'Nothing MAY reach the caller''s own stderr'
  }

  # The list the probe recorded is $Expected, argument for argument.
  function Assert-WtArguments {
    param([Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Expected)
    Assert-Wt (Test-Path -LiteralPath $Path -PathType Leaf) 'The command never ran, or recorded nothing'
    $lines = @(Get-WtLines -Text (Read-WtText -Path $Path))
    Assert-Wt ($lines.Count -gt 0 -and $lines[-1] -ceq 'end') 'The record of the arguments is not whole'
    $got = @($lines | Select-Object -SkipLast 1 | ForEach-Object { [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($_.Substring(2))) })
    $shown = '[' + ($got -join '] [') + ']'
    Assert-Wt ($got.Count -eq $Expected.Count) ('Expected {0} arguments, got {1}: {2}' -f $Expected.Count, $got.Count, $shown)
    for ($i = 0; $i -lt $Expected.Count; $i++) { Assert-Wt ($got[$i] -ceq $Expected[$i]) ('Argument {0} is not the one given: {1}' -f ($i + 1), $shown) }
  }

  Test-WtCase 'Arguments, the control: The probe records a wrong list as it is, and the check refuses it (no plant: it tests this file''s own helper)' {
    $c = New-WtTouch
    $r = Start-ConformanceProcess -FilePath $script:WtPwsh -Arguments (@($probeList | Select-Object -Skip 1) + @('args', $c.Record, 'a', 'b', '')) -ChildEnvironment (Get-ConformanceChildEnvironment -ConformanceHome $testHome) -TimeoutSeconds 60 -WorkingDirectory $testHome.UserProfile
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    Assert-WtArguments -Path $c.Record -Expected @('a', 'b', '')
    foreach ($wrong in @(@('a b', ''), @('a', 'b'), @('a', 'B', ''), @('b', 'a', ''))) {
      $refused = $false
      try { Assert-WtArguments -Path $c.Record -Expected $wrong } catch { $refused = $true }
      Assert-Wt $refused ('The check MUST refuse the list [{0}]' -f ($wrong -join '] ['))
    }
  }

  # The arguments of point 2 of the contract, as they reach the command.
  $whole = @('a b', '--', '', 'q "x" y', 'c:\d e\', 'a,b', '-p:Configuration=Release', 'tail')

  Test-WtCase 'Arguments, by -File: Each one reaches the command whole, -name:value as one word (plant at2-file-words-args)' {
    $c = New-WtTouch -WithFile
    $r = Invoke-WtTouch -Case $c -Arguments (@('--') + $probeList + @('args', $c.Record) + $whole)
    Assert-WtEqual $r.ExitCode 0 ("Exit code. {0}" -f (Format-WtRun $r))
    Assert-WtArguments -Path $c.Record -Expected $whole
  }

  foreach ($engine in $engines) {
    $by = 'by name, ' + $engine.Name

    Test-WtCase ("Command, {0}: Each of the three forms runs it, and its exit code is whole in LASTEXITCODE, 0, 3 and 255 (plant at1-by-name-dashes)" -f $by) {
      $c = New-WtTouch -WithFile
      $text = @(
        'Add-Record (''source '' + (Get-Command agentspace-touch).Source)'
        '$global:LASTEXITCODE = 99; agentspace-touch -- cmd.exe /c ''exit 0''; Add-Record "$LASTEXITCODE"'
        '$global:LASTEXITCODE = 99; agentspace-touch.ps1 -- cmd.exe /c ''exit 3''; Add-Record "$LASTEXITCODE"'
        ('$global:LASTEXITCODE = 99; & {0} -- cmd.exe /c ''exit 255''; Add-Record "$LASTEXITCODE"' -f (ConvertTo-WtLiteral $scriptPath))
      ) -join "`r`n"
      $r = Invoke-WtByName -Case $c -Engine $engine -Text $text
      Assert-WtSilent $r
      $lines = @((Get-WtRecord $c.Record) -split '\|')
      Assert-Wt ($lines[0] -ieq ('source ' + $scriptPath)) 'The name MUST be the program under test'
      Assert-WtEqual (@($lines | Select-Object -Skip 1) -join ' ') '0 3 255' 'The exit codes'
    }
    Test-WtCase ("Command, {0}: An exit code over 255 is whole, 3010 (plant at1-by-name-dashes)" -f $by) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtByName -Case $c -Engine $engine -Text '$global:LASTEXITCODE = 99; agentspace-touch -- cmd.exe /c ''exit 3010''; Add-Record "$LASTEXITCODE"'
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '3010' 'The exit code'
    }
    Test-WtCase ("Command, {0}: The proof file is stamped before the command looks at it (plant at1-by-name-dashes)" -f $by) {
      $c = New-WtTouch -WithFile
      $seen = Join-Path $c.Dir 'seen.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('agentspace-touch -- {0} seen {1} $alive' -f $probeTyped, (ConvertTo-WtLiteral $seen))
      Assert-WtSilent $r
      $at = Get-WtRecord $seen
      Assert-Wt ($at -match '^\d+$' -and [math]::Abs([long]$at - (Get-WtUnixNow)) -lt 90) ('The command MUST find the file stamped: {0}' -f $at)
    }
    Test-WtCase ("Arguments, {0}: Each one reaches the command whole, a,b as one word and -name:value quoted (plants at1-by-name-dashes, at7-list-not-joined)" -f $by) {
      $c = New-WtTouch -WithFile
      $rec = Join-Path $c.Dir 'args.txt'
      $typed = '''a b'' -- '''' ''q "x" y'' ''c:\d e\'' a,b ''-p:Configuration=Release'' tail'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('agentspace-touch -- {0} args {1} {2}' -f $probeTyped, (ConvertTo-WtLiteral $rec), $typed)
      Assert-WtSilent $r
      Assert-WtArguments -Path $rec -Expected $whole
    }
    Test-WtCase ("Words, {0}: A -- in quotes works as before (no plant: the quoted form is unchanged by the fix)" -f $by) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtByName -Case $c -Engine $engine -Text '$global:LASTEXITCODE = 99; agentspace-touch ''--'' cmd.exe /c ''exit 7''; Add-Record "$LASTEXITCODE"'
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '7' 'The exit code'
    }
    Test-WtCase ("Command, {0}: One that cannot be started for the length of its words is 127, whatever the last code was (plants at1-by-name-dashes, at10-last-code-kept)" -f $by) {
      $c = New-WtTouch -WithFile
      $rec = Join-Path $c.Dir 'args.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('$global:LASTEXITCODE = 0; agentspace-touch -- {0} args {1} (''x'' * 110000); Add-Record "$LASTEXITCODE"' -f $probeTyped, (ConvertTo-WtLiteral $rec))
      Assert-WtEqual (Get-WtRecord $c.Record) '127' ("The exit code. {0}" -f ((Format-WtRun $r) -replace '(?s)^(.{200}).*', '$1'))
      Assert-Wt ($r.Stderr.Trim() -ne '') 'stderr MUST say that it was not started'
      Assert-Wt (-not (Test-Path -LiteralPath $rec)) 'The command MUST NOT have run'
    }
    Test-WtCase ("Arguments, {0}: A list given with @ is passed word by word, a -- in it too (plant at1-by-name-dashes)" -f $by) {
      $c = New-WtTouch -WithFile
      $rec = Join-Path $c.Dir 'args.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('$list = ''build'', ''--'', ''-p:x=y''; agentspace-touch -- {0} args {1} @list' -f $probeTyped, (ConvertTo-WtLiteral $rec))
      Assert-WtSilent $r
      Assert-WtArguments -Path $rec -Expected @('build', '--', '-p:x=y')
    }
    Test-WtCase ("Words, {0}: With no -- the first word is the command (plant at1-by-name-dashes)" -f $by) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtByName -Case $c -Engine $engine -Text '$global:LASTEXITCODE = 99; agentspace-touch cmd.exe /c ''exit 8''; Add-Record "$LASTEXITCODE"'
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '8' 'The exit code'
    }
    Test-WtCase ("Plain, {0}: No argument stamps, exits 0 and prints nothing, in each of the three forms (no plant: the fix leaves this form as it was)" -f $by) {
      $c = New-WtTouch -WithFile
      $text = @(
        'foreach ($form in ''name'', ''file'', ''path'') {'
        '  Set-AliveOld; $global:LASTEXITCODE = 99'
        ('  if ($form -eq ''name'') {{ agentspace-touch }} elseif ($form -eq ''file'') {{ agentspace-touch.ps1 }} else {{ & {0} }}' -f (ConvertTo-WtLiteral $scriptPath))
        ('  Add-Record (''{{0}} {{1}}'' -f $LASTEXITCODE, ((Get-Alive) -gt {0} + 1800))' -f $c.Old)
        '}'
      ) -join "`r`n"
      $r = Invoke-WtByName -Case $c -Engine $engine -Text $text
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '0 True|0 True|0 True' 'Exit code and stamp of each form'
    }
    Test-WtCase ("Usage, {0}: Help and mistaken options run no command and never stamp (plant at5-dash-word-runs)" -f $by) {
      $c = New-WtTouch -WithFile
      # A command of each mistyped name, on the PATH: it says when it has run.
      $decoys = New-WtFolder -TestHome $testHome -Path (Join-Path $c.Dir 'decoys')
      foreach ($name in '-help', '--help', '-x') { Write-WtText -TestHome $testHome -Path (Join-Path $decoys ($name + '.cmd')) -Text "@echo off`r`n>>`"%~dp0ran.txt`" echo ran`r`n" }
      $ran = ConvertTo-WtLiteral (Join-Path $decoys 'ran.txt')
      $text = @(
        # The control: with -- in quotes each name is a command, and the decoys do run.
        'agentspace-touch ''--'' ''-help''; agentspace-touch ''--'' ''--help''; agentspace-touch ''--'' ''-x'''
        ('Add-Record (''control '' + @([IO.File]::ReadAllLines({0})).Count); [IO.File]::Delete({0}); Set-AliveOld' -f $ran)
        '$global:LASTEXITCODE = 99; agentspace-touch -help; Add-Record "$LASTEXITCODE"'
        '$global:LASTEXITCODE = 99; $got = agentspace-touch --help; Add-Record "$LASTEXITCODE $([bool]($got -like ''*proof of life*''))"'
        '$global:LASTEXITCODE = 99; agentspace-touch --help extra; Add-Record "$LASTEXITCODE"'
        '$global:LASTEXITCODE = 99; agentspace-touch -help cmd.exe /c ''exit 0''; Add-Record "$LASTEXITCODE"'
        '$global:LASTEXITCODE = 99; agentspace-touch -- -x; Add-Record "$LASTEXITCODE"'
        ('Add-Record (''ran '' + (Test-Path -LiteralPath {0}))' -f $ran)
        'Add-Record (''alive '' + (Get-Alive))'
      ) -join "`r`n"
      $r = Invoke-WtByName -Case $c -Engine $engine -Text $text -First @($decoys)
      Assert-WtEqual (Get-WtRecord $c.Record) ('control 3|2|0 True|2|2|2|ran False|alive ' + $c.Old) ("The control, the help and four usage errors, no command and no stamp. {0}" -f (Format-WtRun $r))
      Assert-WtEqual $r.Stdout.Trim() '' 'stdout'
      $errors = @(Get-WtLines -Text $r.Stderr)
      Assert-WtEqual $errors.Count 4 ('stderr lines: {0}' -f $r.Stderr)
      foreach ($line in $errors) { Assert-Wt ($line.StartsWith('Usage: agentspace-touch')) ('Each MUST be the usage line: {0}' -f $line) }
    }

    Test-WtCase ("Output, {0}: The command's output goes into a variable (plants at1-by-name-dashes, at3-in-caller-process)" -f $by) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtByName -Case $c -Engine $engine -Text '$got = agentspace-touch -- cmd.exe /c ''echo to-var''; Add-Record (''got '' + (@($got) -join ''+'').Trim()); Add-Record "$LASTEXITCODE"'
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) 'got to-var|0' 'The variable and the exit code'
    }
    Test-WtCase ("Output, {0}: The command's output goes down a pipeline (plants at1-by-name-dashes, at3-in-caller-process)" -f $by) {
      $c = New-WtTouch -WithFile
      $r = Invoke-WtByName -Case $c -Engine $engine -Text 'agentspace-touch -- cmd.exe /c ''echo to-pipe'' | ForEach-Object { Add-Record (''got '' + "$_".Trim()) }'
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) 'got to-pipe' 'What came down the pipeline'
    }
    Test-WtCase ("Output, {0}: The command's output goes into a file by > (plants at1-by-name-dashes, at3-in-caller-process)" -f $by) {
      $c = New-WtTouch -WithFile
      $out = Join-Path $c.Dir 'out.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('agentspace-touch -- cmd.exe /c ''echo to-file'' > {0}' -f (ConvertTo-WtLiteral $out))
      Assert-WtSilent $r
      Assert-Wt (Test-Path -LiteralPath $out -PathType Leaf) 'The file is missing'
      # Windows PowerShell 5.1 writes UTF-16 with a mark, which ReadAllText reads.
      Assert-WtEqual ([IO.File]::ReadAllText($out)).Trim() 'to-file' 'The file''s text'
    }
    Test-WtCase ("Output, {0}: The command's errors go into a file by 2>, and its exit code stays (plants at1-by-name-dashes, at3-in-caller-process)" -f $by) {
      $c = New-WtTouch -WithFile
      $err = Join-Path $c.Dir 'err.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('$global:LASTEXITCODE = 99; agentspace-touch -- cmd.exe /c ''echo to-err 1>&2& exit 4'' 2> {0}; Add-Record "$LASTEXITCODE"' -f (ConvertTo-WtLiteral $err))
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '4' 'The exit code'
      Assert-Wt ((Test-Path -LiteralPath $err -PathType Leaf) -and [IO.File]::ReadAllText($err).Contains('to-err')) 'The file MUST hold the command''s error line'
    }
    Test-WtCase ("Input, {0}: What is piped in reaches the command (plants at1-by-name-dashes, at3-in-caller-process, at6-piped-input-dropped)" -f $by) {
      $c = New-WtTouch -WithFile
      $got = Join-Path $c.Dir 'stdin.txt'
      $r = Invoke-WtByName -Case $c -Engine $engine -Text ('''one'', ''two'' | agentspace-touch -- {0} stdin {1}; Add-Record "$LASTEXITCODE"' -f $probeTyped, (ConvertTo-WtLiteral $got))
      Assert-WtSilent $r
      Assert-WtEqual (Get-WtRecord $c.Record) '0' 'The exit code'
      Assert-WtEqual (Get-WtRecord $got) 'one|two' 'What the command read'
    }
    Test-WtCase ("Command, {0}: It stamps every interval while the command runs, and not after (plants at1-by-name-dashes, at8-loop-never-stamps)" -f $by) {
      $c = New-WtTouch -WithFile
      $ticks = Join-Path $c.Dir 'ticks.txt'
      $text = @(
        ('agentspace-touch -- {0} stamps {1} $alive' -f $probeTyped, (ConvertTo-WtLiteral $ticks))
        'Set-AliveOld; Start-Sleep -Milliseconds 2500; Add-Record (''after '' + (Get-Alive))'
      ) -join "`r`n"
      $r = Invoke-WtByName -Case $c -Engine $engine -Text $text -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
      Assert-WtSilent $r
      $seen = @((Get-WtRecord $ticks) -split '\|' | Where-Object { $_ -ne '' } | Select-Object -Unique)
      Assert-Wt ($seen.Count -ge 3) ('The first stamp and at least two more MUST show: {0} distinct times' -f $seen.Count)
      Assert-WtEqual (Get-WtRecord $c.Record) ('after ' + $c.Old) 'No stamp MAY come once the command has ended'
    }
  }

  # --- The stamping lasts exactly as long as the command does, by name and by -File alike ---------------------------
  # Each case holds a command under the program from a shell of its own, the calling shell, with a 1-second
  # interval. The command notes its ID and its parent's, the program's process, and ends when told to.
  function Start-WtHeld {
    param([Parameter(Mandatory)]$Engine, [switch]$ByFile)
    $c = New-WtTouch -WithFile
    # A copy of the program in the case's own folder: its path names this case's processes and no others.
    $copy = Assert-ConformancePath -ConformanceHome $testHome -Path (Join-Path $c.Dir 'agentspace-touch.ps1')
    Copy-Item -LiteralPath $scriptPath -Destination $copy
    $note = Join-Path $c.Dir 'note.txt'
    $release = Join-Path $c.Dir 'release'
    $command = '-- {0} hold {1} {2}' -f $probeTyped, (ConvertTo-WtLiteral $note), (ConvertTo-WtLiteral $release)
    $text = if ($ByFile) { '& {0} -NoProfile -NonInteractive -ExecutionPolicy Bypass -File {1} {2}' -f (ConvertTo-WtLiteral $script:WtPwsh), (ConvertTo-WtLiteral $copy), $command }
    else { '& {0} {1}' -f (ConvertTo-WtLiteral $copy), $command }
    $d = New-WtDriver -Case $c -Text $text -Extra @{ AGENTSPACE_TOUCH_SECONDS = '1' }
    $info = [Diagnostics.ProcessStartInfo]::new($Engine.Path)
    foreach ($a in $d.Arguments) { $info.ArgumentList.Add($a) }
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.WorkingDirectory = $testHome.UserProfile
    foreach ($k in $d.Environment.Keys) { if ($null -eq $d.Environment[$k]) { [void]$info.Environment.Remove($k) } else { $info.Environment[$k] = [string]$d.Environment[$k] } }
    $shell = [Diagnostics.Process]::Start($info)
    $h = [pscustomobject]@{ Case = $c; Copy = $copy; Release = $release; Shell = $shell; Command = $null; Program = $null }
    try {
      $shell.StandardInput.Close()
      # Read and never waited for: the program and the command hold these pipes after a killed shell.
      $null = $shell.StandardOutput.ReadToEndAsync()
      $errors = $shell.StandardError.ReadToEndAsync()
      for ($i = 0; $i -lt 900 -and -not (Test-Path -LiteralPath $note); $i++) {
        if ($shell.HasExited) { throw ('The command never started: {0}' -f $(if ($errors.Wait(5000)) { $errors.Result.Trim() } else { '(no text)' })) }
        Start-Sleep -Milliseconds 100
      }
      Assert-Wt (Test-Path -LiteralPath $note) 'The command never started'
      $ids = @((Read-WtText -Path $note) -split ' ')
      $h.Command = [Diagnostics.Process]::GetProcessById([int]$ids[0]); $null = $h.Command.Handle
      $h.Program = [Diagnostics.Process]::GetProcessById([int]$ids[1]); $null = $h.Program.Handle
    } catch {
      Stop-WtHeld $h
      throw
    }
    return $h
  }

  # Ends what a case started, the command first by its release file, then by the objects held of each.
  function Stop-WtHeld($Held) {
    Write-WtText -TestHome $testHome -Path $Held.Release -Text ''
    foreach ($p in @($Held.Command, $Held.Program, $Held.Shell)) {
      if ($null -eq $p -or $p.WaitForExit(3000)) { continue }
      try { $p.Kill() } catch { }
      [void]$p.WaitForExit(10000)
    }
  }

  # The processes that run this case's copy of the program, found by their command lines.
  function Get-WtProgramCount($Held) {
    return @(Get-Process -Name pwsh, powershell -ErrorAction SilentlyContinue | Where-Object { $line = $_.CommandLine; $line -and $line.IndexOf($Held.Copy, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count
  }

  # Sets the proof file old and waits for a stamp.
  function Wait-WtStamp($Held) {
    Set-WtWritten -TestHome $testHome -Path $Held.Case.Alive -WrittenUnix $Held.Case.Old
    for ($i = 0; $i -lt 80; $i++) {
      if ((Get-WtAliveUnix -Case $Held.Case) -ne $Held.Case.Old) { return $true }
      Start-Sleep -Milliseconds 100
    }
    return $false
  }

  # Sets the proof file old and looks again after more than two intervals.
  function Assert-WtNoMoreStamps($Held) {
    Set-WtWritten -TestHome $testHome -Path $Held.Case.Alive -WrittenUnix $Held.Case.Old
    Start-Sleep -Milliseconds 2500
    Assert-WtEqual (Get-WtAliveUnix -Case $Held.Case) $Held.Case.Old 'No stamp MAY come once the command has ended'
  }

  $forms = @()
  foreach ($engine in $engines) {
    # The plant that ends the stamping with the caller reads the parent in a way Windows PowerShell 5.1 has not.
    $forms += [pscustomobject]@{ Name = 'by name, ' + $engine.Name; Engine = $engine; ByFile = $false; Caller = $(if ($engine.Seven) { ', at9-ends-with-caller' } else { '' }); Dashes = ', at1-by-name-dashes'; InCaller = ', at3-in-caller-process' }
  }
  $forms += [pscustomobject]@{ Name = 'by -File'; Engine = $engines[0]; ByFile = $true; Caller = ', at9-ends-with-caller'; Dashes = ''; InCaller = '' }

  foreach ($form in $forms) {
    Test-WtCase ("Lasts, {0}: The calling shell killed, the stamps go on until the command ends, and no process of the program is left (plants at4-stamps-after-end, at8-loop-never-stamps{1}{2}{3})" -f $form.Name, $form.Dashes, $form.InCaller, $form.Caller) {
      $h = Start-WtHeld -Engine $form.Engine -ByFile:$form.ByFile
      try {
        Assert-Wt (Wait-WtStamp $h) 'It MUST be stamping while the command runs'
        $h.Shell.Kill()
        Assert-Wt $h.Shell.WaitForExit(10000) 'The calling shell was not ended'
        # A program that ends with its shell has had two intervals to do so.
        Start-Sleep -Seconds 2
        Assert-Wt (Wait-WtStamp $h) 'The stamps MUST go on after the calling shell is killed'
        Assert-Wt (-not $h.Command.HasExited) 'The command MUST still run'
        Assert-Wt ((Get-WtProgramCount $h) -ge 1) 'The control: the program''s process is found by its command line'
        Write-WtText -TestHome $testHome -Path $h.Release -Text ''
        Assert-Wt $h.Command.WaitForExit(20000) 'The command MUST end by itself'
        Assert-Wt $h.Program.WaitForExit(20000) 'The program MUST end after its command'
        Assert-WtEqual (Get-WtProgramCount $h) 0 'Processes of the program left'
        Assert-WtNoMoreStamps $h
      } finally { Stop-WtHeld $h }
    }
    Test-WtCase ("Lasts, {0}: The command killed, the stamps stop and no process of the program is left (plants at4-stamps-after-end, at8-loop-never-stamps{1})" -f $form.Name, $form.Dashes) {
      $h = Start-WtHeld -Engine $form.Engine -ByFile:$form.ByFile
      try {
        Assert-Wt (Wait-WtStamp $h) 'It MUST be stamping while the command runs'
        # The control, when the command's parent is a process of the program's own and not the calling shell.
        if ($h.Program.Id -ne $h.Shell.Id) { Assert-Wt ((Get-WtProgramCount $h) -ge 1) 'The control: the program''s process is found by its command line' }
        $h.Command.Kill()
        Assert-Wt $h.Command.WaitForExit(10000) 'The command was not ended'
        Assert-Wt $h.Program.WaitForExit(20000) 'The program MUST end after its command was killed'
        Assert-Wt $h.Shell.WaitForExit(30000) 'The call MUST return to the calling shell'
        Assert-WtEqual (Get-WtProgramCount $h) 0 'Processes of the program left'
        Assert-WtNoMoreStamps $h
      } finally { Stop-WtHeld $h }
    }
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
