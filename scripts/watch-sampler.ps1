param([string]$Run)
# Liveness of one sampler run and the host's root disk; ends itself at 28 minutes.
$end = (Get-Date).AddMinutes(28)
$op = Join-Path $env:USERPROFILE '.agentspace\bin\agentspace-operator.exe'
$ssh = 'C:\Windows\System32\OpenSSH\ssh.exe'
$a = 'agentspace-host.itinerarywatch'
# A look MUST NOT start a host that has stopped (D252 A10).
$env:AGENTSPACE_NO_START = '1'
$last = -1; $i = 0
while ((Get-Date) -lt $end) {
    if ($i % 10 -eq 0) { $null = & $op status -Host itinerarywatch 2>&1 }
    $i++
    $o = & $ssh -o BatchMode=yes -o ClearAllForwardings=yes -o ConnectTimeout=20 $a 'agentspace-sample status; df --output=pcent / | tail -1' 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { 'SAMPLER CHECK FAILED: ssh exit ' + $LASTEXITCODE }
    elseif ($o -notmatch "Run: $Run") { 'SAMPLER NOT RUNNING' }
    else {
        if ($o -match 'Samples so far: (\d+)') {
            $n = [int]$Matches[1]
            if ($n -le $last) { "SAMPLER STALLED at $n samples" }
            $last = $n
        }
        if ($o -match '(\d+)%\s*$') { $p = [int]$Matches[1]; if ($p -ge 80) { "ROOT DISK at $p% used" } }
    }
    [Console]::Out.Flush()
    Start-Sleep -Seconds 60
}
'SAMPLER WATCH window ended cleanly after 28 minutes; re-arm'
