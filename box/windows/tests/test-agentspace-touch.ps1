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
# test's own) and cmd.exe, both by full path.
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
  Test-WtCase 'Usage: Every other shape is exit 2 with a usage line on stderr, nothing on stdout and no stamp' {
    foreach ($shape in @(@('x'), @('--'), @('-h'), @('true'), @('a', '--', 'b'))) {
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
  Test-WtCase 'Command [T-NOLOOP]: With a 1-second interval a 4-second command sees the proof file''s time advance at least twice' {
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

  Test-WtCase 'Seam: Nothing was written outside the throwaway home' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
