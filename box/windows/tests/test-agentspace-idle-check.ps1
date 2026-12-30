#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Tests box/windows/agentspace-idle-check.ps1 (E0.12-T03-S07, #0260; D57, D78, D96; E1.05-T01-S02, #0431;
# D153 F10 to F15, D156 T8), written from docs/operator.md, "The idle check on a Windows host" and "The
# tests' seams", and not from the script. This file holds the proof stop (a fixed 60 minutes; the newest of
# the proof file's time, a Claude transcript line and this boot's start), the sessions (D78's worker rules,
# conhost.exe passed over, which hold the horizon stop off and no longer the proof stop), the settings file,
# the state files and the seam's refusals. The horizon's rules and #0192's four cases' Windows twins are
# test-agentspace-idle-horizon.ps1's. D11's rule, its IDLE_MINUTES limit and its CPU reading are retired
# (D153 F14, D156 T8), and so are the cases that tested them.
#
# Seams (operator.md, The tests' seams): AGENTSPACE_IDLE_STATE, AGENTSPACE_IDLE_CONF and
# AGENTSPACE_IDLE_FACTS, set together. The facts file names the proof file (alive_file) and the projects
# folder (projects). The clock is the real one, so each case sets its times relative to its own run, and a
# boundary case sits 20 seconds on one side of 60 minutes. Nothing here starts shutdown, a service or a
# task: the script writes `poweroff` in the state folder instead. The script's folder is -ScriptDir
# (default: box/windows beside this folder), so a plant proof can point it at a copy. A case that needs the
# Windows host itself says so in its name; none here does.
param([string]$ScriptDir = '', [string]$Only = '')

. (Join-Path $PSScriptRoot 'windows-test-common.ps1')
$global:WtOnly = $Only

$scriptName = 'agentspace-idle-check'
$scriptPath = Join-Path (Resolve-WtScriptDir $ScriptDir) ($scriptName + '.ps1')
$testHome = New-WtHome

function Get-WtOffLine { param([int]$Minutes) return ('No proof of life for {0} min (limit 60); powering off' -f $Minutes) }
function Get-WtHeldLine { param([int]$Minutes) return ('Proof of life {0} min ago (limit 60)' -f $Minutes) }

try {
  Assert-WtScriptExists -Path $scriptPath
  $realBefore = Get-WtRealMark

  # --- The proof stop: a fixed 60 minutes (D153 F14; D156 T8) ------------------------------------------------
  Test-WtCase 'F14 [W-WINDOW]: A host 61 minutes past its newest proof, the boot, powers off, with its line' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (61 * 60 + 20)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtOffLine 61)) + '$')
  }
  Test-WtCase 'F14 [W-WINDOW]: 60 minutes, 20 seconds over, is enough to power off' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (60 * 60 + 20)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtOffLine 60)) + '$')
  }
  Test-WtCase 'F14 [W-WINDOW]: 59 minutes, 20 seconds is not enough to power off, with its line' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (59 * 60 + 20)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 59)) + '$')
  }
  Test-WtCase 'F14: The proof stop writes nothing to stderr and exits 0' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtEqual $r.Stderr '' 'stderr'
  }

  # --- The proof file (F12) -------------------------------------------------------------------------------------
  Test-WtCase 'F12: A proof file stamped 10 minutes ago holds a host whose boot is 3 hours old' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo (10 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 10)) + '$')
  }
  Test-WtCase 'F12 [W-ALIVE-READ]: A proof file stamped 61 minutes ago is no proof past the boot''s, and the host powers off' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo (61 * 60 + 20)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtOffLine 61)) + '$')
  }
  Test-WtCase 'F12 [W-ALIVE-READ]: The newest of the proof file and the boot is the proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (40 * 60)
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo (3 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 3)) + '$')
  }
  Test-WtCase 'F12: Only the proof file''s time counts, never its content' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    $line = '{{"type":"assistant","timestamp":"{0}"}}' -f (Format-WtIso -Unix ($c.Now - 5 * 60))
    Write-WtText -TestHome $testHome -Path $c.Alive -Text ($line + "`n") -WrittenUnix ($c.Now - 2 * 3600)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern '^No proof of life for 12\d min \(limit 60\); powering off$'
  }
  Test-WtCase 'F12: A proof file with no content is proof by its time' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Write-WtText -TestHome $testHome -Path $c.Alive -Text '' -WrittenUnix ($c.Now - 20 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 20)) + '$')
  }
  Test-WtCase 'F12: A proof file more than 5 minutes ahead of the clock is no proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Write-WtText -TestHome $testHome -Path $c.Alive -Text "x`n" -WrittenUnix ($c.Now + 20 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F12: A proof file up to 5 minutes ahead of the clock counts as now' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Write-WtText -TestHome $testHome -Path $c.Alive -Text "x`n" -WrittenUnix ($c.Now + 3 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 0)) + '$')
  }
  Test-WtCase 'F12: A folder at the proof file''s path is no proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    [void](New-WtFolder -TestHome $testHome -Path $c.Alive)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F12: The check does not write the proof file' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo (65 * 60)
    $bytes = Read-WtBytes -Path $c.Alive
    $mtime = (Get-Item -LiteralPath $c.Alive).LastWriteTimeUtc
    [void](Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath)
    Assert-WtBytes -Actual (Read-WtBytes -Path $c.Alive) -Expected $bytes -What 'The proof file'
    Assert-Wt ((Get-Item -LiteralPath $c.Alive).LastWriteTimeUtc -eq $mtime) 'The proof file MUST NOT be touched by the check'
  }

  # --- The transcripts (F11) ----------------------------------------------------------------------------------------
  Test-WtCase 'F11 [W-TRANSCRIPT]: A transcript line 10 minutes old holds a host with an old boot and an old proof file' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo (2 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now - 10 * 60)) -FileAgoSeconds 60
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life 1[01] min ago \(limit 60\)$'
  }
  Test-WtCase 'F11 [W-TRANSCRIPT]: A transcript line 61 minutes old is not enough' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now - 61 * 60 - 20)) -FileAgoSeconds (61 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F11: A subagent''s transcript counts, in a folder below the session''s' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'proj\s1\subagents\agent-a1.jsonl' -LineUnix @(($c.Now - 7 * 60)) -FileAgoSeconds 30
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life [67] min ago \(limit 60\)$'
  }
  Test-WtCase 'F11: A line of any origin counts: a user line, a tool result, an unknown type' {
    foreach ($type in @('user', 'tool_result', 'system', 'no-such-type')) {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
      $raw = '{{"type":"{0}","timestamp":"{1}","origin":"human"}}' -f $type, (Format-WtIso -Unix ($c.Now - 4 * 60))
      Add-WtTranscript -TestHome $testHome -Case $c -RawLines @($raw) -FileAgoSeconds 20
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
      Assert-WtNotPoweredOff -Case $c -Result $r
    }
  }
  Test-WtCase 'F11: The newest line of several, in several files, is the proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'proj\a.jsonl' -LineUnix @(($c.Now - 50 * 60), ($c.Now - 30 * 60), ($c.Now - 40 * 60)) -FileAgoSeconds 100
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'other\b.jsonl' -LineUnix @(($c.Now - 20 * 60)) -FileAgoSeconds 100
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life 2[01] min ago \(limit 60\)$'
  }
  Test-WtCase 'F11: A transcript file written more than 65 minutes ago is not read, whatever its lines say' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now - 5 * 60)) -FileAgoSeconds (70 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  # Windows brings a folder's listing up to date when a file's writer closes it, so while an agent holds its
  # transcript open the listing's time may be old, and the file's own is not (#0553). Plant: W-LISTTIME.
  Test-WtCase 'F11 [W-LISTTIME]: A transcript 3 hours old in the listing, held open by a writer that has just added a line, holds the host' {
    # Now and then the listing gives the new time at once: 2 of 21 runs on test hosts. A program that opened and closed the
    # new file at that moment is the likely cause, not a proven one. Then there is nothing to show, and it is made anew.
    $r = $null
    for ($try = 0; $null -eq $r -and $try -lt 10; $try++) {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
      Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now - 3 * 3600)) -FileAgoSeconds (3 * 3600)
      $path = Join-Path $c.Projects 'proj\s1.jsonl'
      $writer = [IO.FileStream]::new($path, [IO.FileMode]::Append, [IO.FileAccess]::Write, ([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
      try {
        $bytes = [Text.Encoding]::ASCII.GetBytes(('{{"type":"assistant","timestamp":"{0}","message":"x"}}' -f (Format-WtIso -Unix $c.Now)) + "`n")
        $writer.Write($bytes, 0, $bytes.Length)
        # Handed to Windows and not forced to the disk, as a program writes: Flush($true) would bring the listing up to date.
        $writer.Flush()
        $listed = @(Get-ChildItem -LiteralPath $c.Projects -Recurse -File -Filter '*.jsonl')[0].LastWriteTimeUtc
        if (([DateTime]::UtcNow - $listed).TotalMinutes -gt 65) { $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath }
      } finally {
        $writer.Dispose()
      }
    }
    Assert-Wt ($null -ne $r) 'This case shows nothing here: the listing gave the new time in 10 tries'
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life [01] min ago \(limit 60\)$'
  }
  # No file on this machine makes the read of its time fail on demand, so this case is by text alone.
  Test-WtCase 'D122 (text) [W-TIMETRY]: A transcript whose time cannot be read is one that cannot be read: the call is inside the try that says so' {
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$null, [ref]$null)
    $calls = @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Extent.Text -ceq '[IO.File]::GetLastWriteTimeUtc($file.FullName)' }, $true))
    Assert-WtEqual $calls.Count 1 'Reads of a transcript''s own time'
    $node = $calls[0]
    while ($null -ne $node -and $node -isnot [System.Management.Automation.Language.TryStatementAst]) { $node = $node.Parent }
    Assert-Wt ($null -ne $node) 'The read of the time MUST be inside a try'
    Assert-Wt ($node.CatchClauses.Count -eq 1 -and $node.CatchClauses[0].Extent.Text.Contains('Unreadable = ')) 'Its catch MUST say that the transcript could not be read'
  }
  Test-WtCase 'F11: A line more than 5 minutes ahead of the clock is no proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now + 30 * 60)) -FileAgoSeconds 10
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F11: A line up to 5 minutes ahead of the clock counts as now' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Add-WtTranscript -TestHome $testHome -Case $c -LineUnix @(($c.Now + 3 * 60)) -FileAgoSeconds 10
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 0)) + '$')
  }
  Test-WtCase 'F11: A timestamp with no fraction, and one with nine digits of fraction, both read' {
    foreach ($fraction in @('', '.123456789')) {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
      $raw = '{{"timestamp":"{0}"}}' -f (Format-WtIso -Unix ($c.Now - 6 * 60) -Fraction $fraction)
      Add-WtTranscript -TestHome $testHome -Case $c -RawLines @($raw) -FileAgoSeconds 20
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
      Assert-WtNotPoweredOff -Case $c -Result $r
    }
  }
  Test-WtCase 'F11: A time that is not a UTC timestamp, a file that is not .jsonl and a "timestamp" in a value are no proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    $t = [DateTimeOffset]::FromUnixTimeSeconds($c.Now - 3 * 60).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss", [Globalization.CultureInfo]::InvariantCulture)
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'proj\a.jsonl' -RawLines @(('{{"timestamp":"{0}"}}' -f $t), ('{{"timestamp":"{0}+00:00"}}' -f $t), ('{{"timestamp": {0}}}' -f ($c.Now - 120))) -FileAgoSeconds 20
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'proj\b.json' -LineUnix @(($c.Now - 120)) -FileAgoSeconds 20
    Add-WtTranscript -TestHome $testHome -Case $c -Relative 'proj\c.txt' -LineUnix @(($c.Now - 120)) -FileAgoSeconds 20
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F11: A projects folder with no transcript, and a missing one, are no proof and no error' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.Stderr '' 'A missing projects folder: stderr'
    $c2 = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c2 -Seconds (3 * 3600)
    [void](New-WtFolder -TestHome $testHome -Path (Join-Path $c2.Projects 'proj'))
    $r2 = Invoke-WtIdle -TestHome $testHome -Case $c2 -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c2 -Result $r2
    Assert-WtEqual $r2.Stderr '' 'An empty projects folder: stderr'
  }
  Test-WtCase 'D122: A projects path that is not a folder is unreadable: proof now, one line on stderr, no power-off' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (3 * 3600)
    Write-WtText -TestHome $testHome -Path $c.Projects -Text "not a folder`n"
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 0)) + '$')
    $lines = @(Get-WtLines -Text $r.Stderr)
    Assert-WtEqual $lines.Count 1 'stderr lines'
    Assert-Wt ($lines[0] -match '^Proof unreadable: ') ("The line MUST start 'Proof unreadable: ': {0}" -f $r.Stderr)
    # Each check that counts it writes the line (the architect, D156 T-rulings, 2026-12-11), so a second one in a row does too.
    # On a host the line also goes to idle.log; under the seam no log is written (the Output case below).
    $r2 = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r2
    $lines2 = @(Get-WtLines -Text $r2.Stderr)
    Assert-WtEqual $lines2.Count 1 'The second check: stderr lines'
    Assert-Wt ($lines2[0] -match '^Proof unreadable: ') ("The second check's line MUST start 'Proof unreadable: ': {0}" -f $r2.Stderr)
  }

  # --- This boot's start (F11) --------------------------------------------------------------------------------------
  Test-WtCase 'F11 [W-BOOT]: A host just started is not powered off before 60 minutes, with no other proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ boot = $c.Now - 30 * 60 }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 0)) + '$')
  }
  Test-WtCase 'F11 [W-BOOT]: With no last-active the first run records the boot''s start as now and does not power off' {
    $c = New-WtIdle -TestHome $testHome
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    $la = Join-Path $c.State 'last-active'
    Assert-Wt (Test-Path -LiteralPath $la -PathType Leaf) 'last-active MUST be written by the first run of a boot'
    $t = [long]((Read-WtText -Path $la).Trim())
    Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'The boot''s start MUST be the first run''s time'
  }
  Test-WtCase 'F11 [W-BOOT]: The boot''s start, kept in last-active, is 60 minutes old at the next check and the host powers off' {
    $c = New-WtIdle -TestHome $testHome
    $r1 = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r1
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ boot = $c.Now - 20000 }
    Set-WtLastActive -TestHome $testHome -Case $c -SecondsAgo (61 * 60 + 20)
    $r2 = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r2
  }
  Test-WtCase 'F11: A last-active last written before this boot is missing, not 120 idle minutes' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ boot = $c.Now - 3600 }
    Set-WtLastActive -TestHome $testHome -Case $c -SecondsAgo (120 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 0)) + '$')
  }
  Test-WtCase 'F11: A last-active written after this boot is read (the control for the old one)' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ boot = $c.Now - 9000 }
    Set-WtLastActive -TestHome $testHome -Case $c -SecondsAgo (120 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'F11: A last-active that is not digits is made again as now' {
    $c = New-WtIdle -TestHome $testHome
    Write-WtText -TestHome $testHome -Path (Join-Path $c.State 'last-active') -Text "abc`n" -WrittenUnix ($c.Now - 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    $t = [long]((Read-WtText -Path (Join-Path $c.State 'last-active')).Trim())
    Assert-Wt ([math]::Abs($t - (Get-WtUnixNow)) -lt 300) 'last-active MUST be made again'
  }
  Test-WtCase 'F11: A run that holds the host leaves the boot''s start as it was' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (50 * 60)
    $la = Join-Path $c.State 'last-active'
    $before = Read-WtBytes -Path $la
    [void](Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath)
    Assert-WtBytes -Actual (Read-WtBytes -Path $la) -Expected $before -What 'last-active'
  }

  # --- A session and CPU work no longer hold the proof stop (D156 T8) ---------------------------------------------------
  Test-WtCase 'T8 [W-SESSION]: An established SSH connection no longer holds the proof stop' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ ssh_connections = 1 }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtOffLine 70)) + '$')
    Assert-WtNoStdoutLine -Result $r -Pattern '^Active: SSH session'
  }
  Test-WtCase 'T8 [W-SESSION]: A worker holding a connection to sshd no longer holds the proof stop' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ workers = @(@{ sshd_connection = $true; children = @() }) }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtNoStdoutLine -Result $r -Pattern '^Active: Session Manager'
  }
  Test-WtCase 'T8 [W-SESSION]: A worker with a shell child no longer holds the proof stop' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ workers = @(@{ sshd_connection = $false; children = @('cmd.exe') }) }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'T8: A worker whose only child is conhost.exe, and bare workers, are no session and no proof' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ workers = @(@{ sshd_connection = $false; children = @('conhost.exe') }, @{ sshd_connection = $false; children = @() }) }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'T8 [W-PATCH]: A patch run under way holds the proof stop off, with its line' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ patch_running = $true }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtStdoutLine -Result $r -Pattern '^Active: Patching$'
  }
  Test-WtCase 'T8: A patch run is named before an SSH session and a Session Manager one' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ ssh_connections = 3; patch_running = $true; workers = @(@{ sshd_connection = $true; children = @() }) }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtStdoutLine -Result $r -Pattern '^Active: Patching$'
    Assert-WtNoStdoutLine -Result $r -Pattern '^Active: (SSH|Session)'
  }
  Test-WtCase 'T8: The facts file need not name a CPU counter, and one it names is not read' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ cpu_busy_ticks = 99999999999999 }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtNoStdoutLine -Result $r -Pattern '^Active: CPU'
    $names = @(Get-WtNames -Path $c.State)
    Assert-Wt ($names -notcontains 'busy') 'The check MUST NOT write busy'
  }

  # --- The settings file (T8): the window is fixed; only the grace is read ---------------------------------------------------
  Test-WtCase 'T8 [W-READ]: An IDLE_MINUTES from a host synced before T8 moves the window neither way' {
    foreach ($value in @('1', '480')) {
      $c = New-WtIdle -TestHome $testHome -Conf ("IDLE_MINUTES={0}`nBUSY_CPU_SECONDS=1`nHORIZON_GRACE_MINUTES=15`n" -f $value)
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (59 * 60 + 20)
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
      Assert-WtNotPoweredOff -Case $c -Result $r
      Assert-WtStdoutLine -Result $r -Pattern ('^' + [regex]::Escape((Get-WtHeldLine 59)) + '$')
      $c2 = New-WtIdle -TestHome $testHome -Conf ("IDLE_MINUTES={0}`nBUSY_CPU_SECONDS=1`nHORIZON_GRACE_MINUTES=15`n" -f $value)
      Set-WtBootedAgo -TestHome $testHome -Case $c2 -Seconds (60 * 60 + 20)
      $r2 = Invoke-WtIdle -TestHome $testHome -Case $c2 -ScriptPath $scriptPath
      Assert-WtPoweredOff -Case $c2 -Result $r2
    }
  }
  Test-WtCase 'T8: A missing settings file gives the same fixed window, and the check writes no error' {
    $c = New-WtIdle -TestHome $testHome -NoConf
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (61 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.Stderr '' 'stderr'
  }
  Test-WtCase 'Settings: The file is read as text and never run' {
    $c = New-WtIdle -TestHome $testHome
    $marker = Join-Path $c.Dir 'ran.txt'
    $conf = "& { Set-Content -LiteralPath '$marker' -Value ran }`n" +
      "Set-Content -LiteralPath '$marker' -Value ran`n" +
      "HORIZON_GRACE_MINUTES=`$(Set-Content -LiteralPath '$marker' -Value ran)`n" +
      "IDLE_MINUTES=30`n"
    Write-WtText -TestHome $testHome -Path $c.ConfPath -Text $conf
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-Wt (-not (Test-Path -LiteralPath $marker)) 'The settings file MUST NOT be run: a command in it ran'
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'T8 [W-CONF]: The repository''s idle.conf holds HORIZON_GRACE_MINUTES alone, and the check runs on it' {
    $conf = Join-Path (Split-Path -Parent $scriptPath) 'idle.conf'
    $lines = @((Read-WtText -Path $conf) -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_ -ne '' -and -not $_.StartsWith('#') })
    Assert-WtEqual ($lines -join ',') 'HORIZON_GRACE_MINUTES=15' 'idle.conf settings'
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (61 * 60)
    $seam = @{ AGENTSPACE_IDLE_STATE = $c.State; AGENTSPACE_IDLE_CONF = $conf; AGENTSPACE_IDLE_FACTS = $c.FactsPath }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath -Seam $seam
    Assert-WtPoweredOff -Case $c -Result $r
  }

  # --- The state files -----------------------------------------------------------------------------------
  Test-WtCase 'State: The check writes nothing to the horizon file' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtHorizon -TestHome $testHome -Case $c -Text ("{0}`n" -f ($c.Now + 3600))
    $path = Join-Path $c.State 'lease-horizon'
    $bytes = Read-WtBytes -Path $path
    $mtime = (Get-Item -LiteralPath $path).LastWriteTimeUtc
    [void](Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath)
    Assert-WtBytes -Actual (Read-WtBytes -Path $path) -Expected $bytes -What 'lease-horizon'
    Assert-Wt ((Get-Item -LiteralPath $path).LastWriteTimeUtc -eq $mtime) 'lease-horizon MUST NOT be rewritten'
  }

  # --- Streams and the log ---------------------------------------------------------------------------------
  Test-WtCase 'Output: A run decides once and prints one line to stdout' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (10 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtEqual $r.ExitCode 0 'Exit code'
    $lines = @(Get-WtLines -Text $r.Stdout)
    Assert-WtEqual $lines.Count 1 'Stdout lines'
  }
  Test-WtCase 'Output: A power-off is not an error: the check exits 0' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.ExitCode 0 'Exit code'
  }
  Test-WtCase 'Output: The poweroff stand-in is one Unix time and one LF' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    [void](Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath)
    $t = Read-WtUnixLine -Path (Join-Path $c.State 'poweroff')
    Assert-Wt ($null -ne $t) 'poweroff MUST be written'
  }
  # Pin P13 of v0.12-T03: on a host the check writes idle.log, and under its seam it writes none.
  Test-WtCase 'Output: Under the seam no idle.log is written, after a power-off or a held run: the state folder holds its own files alone' {
    foreach ($minutes in @(70, 10)) {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds ($minutes * 60)
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
      Assert-WtEqual $r.ExitCode 0 'Exit code'
      $logs = @(Get-ChildItem -LiteralPath $c.Dir -Recurse -Force -Name | Where-Object { $_ -match '(?i)(^|\\)idle\.log' })
      Assert-Wt ($logs.Count -eq 0) ("No idle.log MAY be written under the seam: {0}" -f ($logs -join ', '))
      $want = if ($minutes -eq 70) { 'last-active,poweroff' } else { 'last-active' }
      Assert-WtEqual ((Get-WtNames -Path $c.State) -join ',') $want 'The state folder'
    }
  }

  # --- The seam is all or nothing -----------------------------------------------------------------------------
  $idleNames = @('AGENTSPACE_IDLE_STATE', 'AGENTSPACE_IDLE_CONF', 'AGENTSPACE_IDLE_FACTS')
  foreach ($subset in @(@(0), @(1), @(2), @(0, 1), @(0, 2), @(1, 2))) {
    $label = ($subset | ForEach-Object { $idleNames[$_] -replace '^AGENTSPACE_IDLE_', '' }) -join ' and '
    $subsetCopy = @($subset)
    Test-WtCase ("Seam: Only $label set is refused, nothing done") {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (90 * 60)
      $all = @{ AGENTSPACE_IDLE_STATE = $c.State; AGENTSPACE_IDLE_CONF = $c.ConfPath; AGENTSPACE_IDLE_FACTS = $c.FactsPath }
      $seam = @{ AGENTSPACE_IDLE_STATE = $null; AGENTSPACE_IDLE_CONF = $null; AGENTSPACE_IDLE_FACTS = $null }
      foreach ($i in $subsetCopy) { $seam[$idleNames[$i]] = $all[$idleNames[$i]] }
      $before = Get-WtSnapshot -Path $c.Dir
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath -Seam $seam
      Assert-WtSeamRefusal -Result $r -ScriptName $scriptName -Variables $idleNames
      Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder (state, settings, facts)'
    }
  }
  Test-WtCase 'Seam: A facts file that is missing is refused, nothing done' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (90 * 60)
    Remove-WtFile -TestHome $testHome -Path $c.FactsPath
    $before = Get-WtSnapshot -Path $c.Dir
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr.Contains("$scriptName`: ") -and $r.Stderr.Contains(" cannot be read as the test's facts; nothing was done")) ("stderr MUST say the facts cannot be read: {0}" -f $r.Stderr)
    Assert-Wt ($r.Stderr.Contains('facts.json')) 'The message MUST name the facts file'
    Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder'
  }
  Test-WtCase 'Seam: A facts file that is not valid JSON is refused, nothing done' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (90 * 60)
    Write-WtText -TestHome $testHome -Path $c.FactsPath -Text '{ "boot": 12, '
    $before = Get-WtSnapshot -Path $c.Dir
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtEqual $r.ExitCode 1 'Exit code'
    Assert-Wt ($r.Stderr.Contains("$scriptName`: ") -and $r.Stderr.Contains(" cannot be read as the test's facts; nothing was done")) ("stderr MUST say the facts cannot be read: {0}" -f $r.Stderr)
    Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder'
  }
  foreach ($member in @('alive_file', 'projects')) {
    $memberCopy = $member
    Test-WtCase ("Seam: A facts file with no $member is refused, nothing done") {
      $c = New-WtIdle -TestHome $testHome
      Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (90 * 60)
      $facts = [ordered]@{}
      foreach ($k in $c.Facts.Keys) { if ($k -ne $memberCopy) { $facts[$k] = $c.Facts[$k] } }
      Write-WtJson -TestHome $testHome -Path $c.FactsPath -Object $facts
      $before = Get-WtSnapshot -Path $c.Dir
      $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
      Assert-WtEqual $r.ExitCode 1 'Exit code'
      Assert-Wt ($r.Stderr.Contains(" cannot be read as the test's facts; nothing was done")) ("stderr MUST say the facts cannot be read: {0}" -f $r.Stderr)
      Assert-WtEqual (Get-WtSnapshot -Path $c.Dir) $before 'The case folder'
    }
  }

  # --- A look that fails is no answer (D122; #0667) ------------------------------------------------------
  # The host's own looks, each cmdlet a stand-in where the case gives one.
  function Invoke-WtLook { param([Parameter(Mandatory)][string]$Call, [hashtable]$StandIn = @{}) Invoke-WtHostLook -ScriptPath $scriptPath -Names 'Get-AgentspaceAnswer', 'Get-AgentspaceSessions', 'Test-AgentspacePatching', 'Get-AgentspaceProjectsPath' -Call $Call -StandIn $StandIn }
  $none = $script:WtLookNone
  $broken = $script:WtLookFails
  Test-WtCase 'D122: Windows'' own word that there is none counts as none: no connection, no process, no task and no registry entry of that name' {
    foreach ($question in 'Get-NetTCPConnection -State Established -LocalPort 1 -ErrorAction Stop', 'Get-Process -Name agentspace-test-none -ErrorAction Stop',
      'Get-ScheduledTask -TaskPath ''\agentspace-test-none\'' -TaskName none -ErrorAction Stop', 'Get-ItemProperty -LiteralPath HKCU:\Software\agentspace-test-none -Name none -ErrorAction Stop') {
      Assert-WtEqual @(Invoke-WtLook -Call "Get-AgentspaceAnswer { $question }").Count 0 "The answer to: $question"
    }
  }
  Test-WtCase 'D122: A cmdlet that is not there is no answer, though Windows gives its error the same category' {
    $said = try { [void](Invoke-WtLook -Call 'Get-AgentspaceAnswer { Get-AgentspaceTestNone -ErrorAction Stop }'); 'an answer' } catch { [string]$_.CategoryInfo.Category }
    Assert-WtEqual $said 'ObjectNotFound' 'What came of it'
  }
  Test-WtCase 'D122: With no connection and no worker, the sessions are none and nothing is unreadable' {
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = $none; 'Get-Process' = $none }
    Assert-WtEqual "$($s.Ssh)|$($s.Workers.Count)|$($s.Unreadable -join ',')" '0|0|' 'SSH connections, workers and failed looks'
  }
  Test-WtCase 'D122 [W-FAILEDLOOK]: A look at the SSH connections that fails is unreadable and not none' {
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = $broken; 'Get-Process' = $none }
    Assert-WtEqual ($s.Unreadable -join ',') 'the SSH sessions could not be listed' 'The failed looks'
  }
  Test-WtCase 'D122: Each look at the Session Manager workers that fails is unreadable, and what the others found stays' {
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = $none; 'Get-Process' = $broken }
    Assert-WtEqual ($s.Unreadable -join ',') 'the Session Manager workers could not be listed' 'With no list of the workers'
    $worker = '[pscustomobject]@{ Id = 4 }'
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = "if (`$LocalPort) { $none } else { $broken }"; 'Get-Process' = $worker; 'Get-CimInstance' = $broken }
    Assert-WtEqual ($s.Unreadable -join ',') 'the Session Manager sessions could not be listed,a Session Manager worker''s programs could not be listed' 'With a worker that cannot be looked at'
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = "if (`$LocalPort) { $none } else { [pscustomobject]@{ RemoteAddress = '::1' } }"; 'Get-Process' = $worker; 'Get-CimInstance' = "[pscustomobject]@{ Name = 'conhost.exe' }" }
    Assert-WtEqual "$($s.Unreadable -join ',')|$($s.Workers.Count)|$($s.Workers[0].ToSshd)|$($s.Workers[0].Children -join ',')" '|1|True|conhost.exe' 'A worker that can be'
    # A process that is older than the worker had another parent of that number, whose number Windows gave again (#0672).
    $worker = "[pscustomobject]@{ Id = 4; StartTime = [datetime]'2026-01-02' }"
    $two = "[pscustomobject]@{ Name = 'old.exe'; CreationDate = [datetime]'2026-01-01' }; [pscustomobject]@{ Name = 'conhost.exe'; CreationDate = [datetime]'2026-01-03' }"
    $s = Invoke-WtLook -Call 'Get-AgentspaceSessions' -StandIn @{ 'Get-NetTCPConnection' = $none; 'Get-Process' = $worker; 'Get-CimInstance' = $two }
    Assert-WtEqual ($s.Workers[0].Children -join ',') 'conhost.exe' 'A worker with the number that an older process has for its parent'
  }
  Test-WtCase 'D122: A patch task that is not registered does not run, and one that cannot be read is an error' {
    Assert-WtEqual (Invoke-WtLook -Call 'Test-AgentspacePatching' -StandIn @{ 'Get-ScheduledTask' = $none }) $false 'With no task'
    Assert-WtEqual (Invoke-WtLook -Call 'Test-AgentspacePatching' -StandIn @{ 'Get-ScheduledTask' = '[pscustomobject]@{ State = ''Running'' }' }) $true 'With one that runs'
    $said = try { [void](Invoke-WtLook -Call 'Test-AgentspacePatching' -StandIn @{ 'Get-ScheduledTask' = $broken }); 'an answer' } catch { 'an error' }
    Assert-WtEqual $said 'an error' 'With one that cannot be read'
  }
  Test-WtCase 'D122 [W-NOPROFILE]: A user whose profile entry names no folder has none, and only a question that fails is an error' {
    $path = { param($item) try { Invoke-WtLook -Call 'Get-AgentspaceProjectsPath' -StandIn @{ 'New-Object' = '[pscustomobject]@{} | Add-Member ScriptMethod Translate { [pscustomobject]@{ Value = ''S-1-5-21-1'' } } -PassThru'; 'Get-Item' = $item } } catch { 'an error' } }
    $entry = '[pscustomobject]@{ ProfileImagePath = VALUE } | Add-Member ScriptMethod GetValue { param($Name) $this.$Name } -PassThru'
    Assert-Wt ($null -eq (& $path $entry.Replace('VALUE', '$null'))) 'An entry with no folder MUST be none'
    Assert-Wt ($null -eq (& $path $none)) 'No entry MUST be none'
    Assert-WtEqual (& $path $entry.Replace('VALUE', '''C:\one''')) 'C:\one\.claude\projects' 'An entry with one'
    Assert-WtEqual (& $path $broken) 'an error' 'When the question fails'
    # Windows' own key, which has no such value.
    Assert-Wt ($null -eq (Get-Item -LiteralPath 'HKCU:\Software' -ErrorAction Stop).GetValue('agentspace-test-none')) 'A value that is not there MUST be none'
  }
  Test-WtCase 'D122 [W-FAILEDSESSION]: Past the horizon plus the grace, a look at the sessions that failed holds the host, and stderr says which' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtAlive -TestHome $testHome -Case $c -SecondsAgo 0
    Set-WtHorizon -TestHome $testHome -Case $c -Text ("{0}`n" -f ($c.Now - 25 * 60))
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ sessions_unreadable = @('the SSH sessions could not be listed') }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.Stderr.Trim() 'Sessions unreadable: the SSH sessions could not be listed' 'stderr'
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life 0 min ago \(limit 60\)$'
  }
  Test-WtCase 'D122: Sessions that cannot be looked at do not hold the proof stop, as a session does not' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ sessions_unreadable = @('the SSH sessions could not be listed') }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtPoweredOff -Case $c -Result $r
  }
  Test-WtCase 'D122 [W-FAILEDPATCH]: A patch task that cannot be read holds both stops, as a patch run does, and stderr says so' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtHorizon -TestHome $testHome -Case $c -Text ("{0}`n" -f ($c.Now - 25 * 60))
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ patch_unreadable = 'the patch task could not be read' }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.Stderr.Trim() 'Patch run unreadable: the patch task could not be read' 'stderr'
    Assert-WtStdoutLine -Result $r -Pattern '^Active: Patching$'
  }
  Test-WtCase 'D122 [W-FAILEDPROOF]: A profile folder that cannot be read is proof now, and stderr says so' {
    $c = New-WtIdle -TestHome $testHome
    Set-WtBootedAgo -TestHome $testHome -Case $c -Seconds (70 * 60)
    Set-WtIdleFacts -TestHome $testHome -Case $c -Change @{ proof_unreadable = 'the login user''s profile folder could not be read' }
    $r = Invoke-WtIdle -TestHome $testHome -Case $c -ScriptPath $scriptPath
    Assert-WtNotPoweredOff -Case $c -Result $r
    Assert-WtEqual $r.Stderr.Trim() 'Proof unreadable: the login user''s profile folder could not be read' 'stderr'
    Assert-WtStdoutLine -Result $r -Pattern '^Proof of life 0 min ago \(limit 60\)$'
  }

  Test-WtCase 'Seam: Nothing was written outside the throwaway home (plant lk2-leak-caught)' { Assert-WtRealMarkUnchanged -Before $realBefore }
} finally {
  Remove-ConformanceHome -ConformanceHome $testHome
}

Exit-ConformanceRun
