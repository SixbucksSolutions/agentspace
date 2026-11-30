# Notifies when agentspace's swimcoach reporter (report-milestones.ps1 -Watch) is not running;
# ends itself at 28 minutes, for the keeper to re-arm under the Monitor tool. swimcoach's
# reporting rules, rule 5: a reporter exit MUST reach the keeper as a notification.
$end = (Get-Date).AddMinutes(28)
while ((Get-Date) -lt $end) {
    $p = Get-CimInstance Win32_Process -Filter "Name='pwsh.exe'" |
        Where-Object { $_.CommandLine -match 'agentspace\\scripts\\report-milestones\.ps1' }
    if (-not $p) {
        'REPORTER NOT RUNNING: agentspace report-milestones.ps1 -Watch has exited; restart it'
        [Console]::Out.Flush()
        exit 1
    }
    Start-Sleep -Seconds 30
}
'REPORTER WATCH window ended cleanly after 28 minutes; re-arm'
