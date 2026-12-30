# terry-idle.ps1: D122's rule, run by the architect under a Monitor. When Terry has typed nothing for
# IdleHours, every ready or pending lease is released and every running host is stopped.
#
# RFC 2119 keywords; the capitals are load-bearing.
# - "Terry's input" is a message he typed into a Claude Code session: a transcript entry whose
#   origin is human, on the laptop or on a running host (a Remote Control session there). A message
#   from another session, a task notification or a hook is not his.
# - It MUST NOT act on a guess. When a running host's transcripts cannot be read, or AWS cannot be
#   reached, it prints why and acts on nothing that pass.
# - It prints a line only when there is something to know: armed, a warning 15 minutes before it
#   acts, what it did, or why it could not check. It ends itself after WindowMinutes, before a
#   Monitor's 30-minute expiry, and says so.
# - It prints times, counts and project names only: never a lease ID, an instance ID or a path.
param(
    [double]$IdleHours = 2,
    [int]$IntervalSeconds = 300,
    [int]$WindowMinutes = 28,
    [switch]$Once,
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
$bin = Join-Path $env:USERPROFILE '.agentspace\bin'
$cli = Join-Path $bin 'agentspace.exe'
$op = Join-Path $bin 'agentspace-operator.exe'
$ssh = 'C:\Windows\System32\OpenSSH\ssh.exe'
# A look MUST NOT start a host that has stopped (D252 A10).
$env:AGENTSPACE_NO_START = '1'
$humanMark = '"origin":{"kind":"human"}'

function Write-Line([string]$Text) { [Console]::Out.WriteLine($Text); [Console]::Out.Flush() }
function Format-Time([datetime]$T) { $T.ToLocalTime().ToString('h:mmtt').ToLower() }

# The latest human entry in the laptop's transcripts changed within the last few hours.
function Get-LaptopLatest {
    $root = Join-Path $env:USERPROFILE '.claude\projects'
    $since = (Get-Date).AddHours(-($IdleHours + 1))
    $latest = $null
    foreach ($f in Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.jsonl' -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -ge $since }) {
        foreach ($m in Select-String -LiteralPath $f.FullName -SimpleMatch $humanMark -ErrorAction SilentlyContinue) {
            if ($m.Line -match '"timestamp":"([0-9T:.\-]+Z)"') {
                $t = [datetime]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
                if ($null -eq $latest -or $t -gt $latest) { $latest = $t }
            }
        }
    }
    return $latest
}

# Running hosts, from status -All: their project names.
function Get-RunningHosts {
    $o = & $op status -All 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw ('status -All exited ' + $LASTEXITCODE + ($(if ($o -match 'sign-in has expired') { ': AWS sign-in has expired' } else { '' }))) }
    $hosts = @(); $cur = $null
    foreach ($line in $o -split "`r?`n") {
        if ($line -match '^Host\s+(\S+)\s') { $cur = $Matches[1] }
        elseif ($line -match '^State\s+running' -and $cur) { $hosts += $cur }
    }
    return $hosts
}

# The latest human entry in one host's transcripts, or $null when it has none; throws when unreadable.
function Get-HostLatest([string]$Project) {
    # Every host is an ordinary project host since D128 ended the box; none has the old alias.
    $alias = 'agentspace-host.' + $Project
    $min = [int](($IdleHours + 1) * 60)
    $remote = "find ~/.claude/projects -name '*.jsonl' -mmin -$min -print0 2>/dev/null | xargs -0 -r grep -h -F '$humanMark' | grep -o '`"timestamp`":`"[^`"]*Z`"' | sort | tail -1; echo read-ok"
    $o = & $ssh -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=30 $alias $remote 2>$null | Out-String
    if ($LASTEXITCODE -ne 0 -or $o -notmatch 'read-ok') { throw ("$Project's transcripts could not be read (ssh exited $LASTEXITCODE)") }
    if ($o -match '"timestamp":"([0-9T:.\-]+Z)"') {
        return [datetime]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
    }
    return $null
}

function Invoke-Check([bool]$First) {
    try {
        $running = @(Get-RunningHosts)
        $latest = Get-LaptopLatest
        foreach ($h in $running) {
            # Each host's operator certificate lasts an hour; refresh every running host's, not one.
            $null = & $op status -Host $h 2>&1
            $t = Get-HostLatest $h
            if ($null -ne $t -and ($null -eq $latest -or $t -gt $latest)) { $latest = $t }
        }
    } catch {
        Write-Line ('IDLE CHECK FAILED, nothing done: ' + $_.Exception.Message)
        return
    }
    $now = (Get-Date).ToUniversalTime()
    $idle = if ($null -eq $latest) { [double]::PositiveInfinity } else { ($now - $latest).TotalHours }
    $lastText = if ($null -eq $latest) { 'none in the window read' } else { Format-Time $latest }
    $leases = @((& $cli lease list 2>$null | ConvertFrom-Json).leases | Where-Object { $_.state -eq 'ready' -or $_.state -eq 'pending' })
    if ($First) { Write-Line ("Armed: Terry's last input $lastText; running hosts: $($running.Count) ($($running -join ', ')); live leases: $($leases.Count); acts at $IdleHours hours idle") }
    if ($idle -lt $IdleHours) {
        if ($idle -ge ($IdleHours - 0.25) -and ($leases.Count -or $running.Count)) {
            Write-Line ("IDLE WARNING: Terry's last input $lastText; leases released and hosts stopped at " + (Format-Time $latest.AddHours($IdleHours)) + ' unless he types first')
        }
        return
    }
    if (-not $leases.Count -and -not $running.Count) { return }
    $tag = if ($DryRun) { 'IDLE (dry run, nothing done)' } else { 'IDLE' }
    Write-Line ("${tag}: Terry's last input $lastText, over $IdleHours hours; releasing $($leases.Count) lease(s) ($((@($leases | ForEach-Object project) | Sort-Object -Unique) -join ', ')) and stopping $($running.Count) host(s)")
    if ($DryRun) { return }
    $released = 0
    foreach ($l in $leases) { $null = & $cli lease release $l.id 2>&1; if ($LASTEXITCODE -eq 0) { $released++ } }
    $null = & $op down -All -Quiet 2>&1
    $downRc = $LASTEXITCODE
    Write-Line ("IDLE DONE: released $released of $($leases.Count) lease(s); down -All exited $downRc at " + (Format-Time (Get-Date).ToUniversalTime()))
}

$end = (Get-Date).AddMinutes($WindowMinutes)
Invoke-Check $true
if ($Once) { exit 0 }
while ((Get-Date).AddSeconds($IntervalSeconds) -lt $end) {
    Start-Sleep -Seconds $IntervalSeconds
    Invoke-Check $false
}
Write-Line 'IDLE WATCH window ended cleanly; re-arm'
exit 0
