# Runs scripts/live/root-sample.sh on a new throwaway Linux host from the laptop, through Systems Manager's
# Run Command, which works from the first moment a host can be reached and needs no lease, key or alias
# (D209 X16, #0568). Process tool, not product (D28).
#
# RFC 2119 keywords; the capitals are load-bearing.
#
#   pwsh -NoProfile -File scripts\live\root-sample.ps1 -HostStack <stack> -Region <region> -Step start
#   pwsh -NoProfile -File scripts\live\root-sample.ps1 -HostStack <stack> -Region <region> -Step report -Out <file>
#   pwsh -NoProfile -File scripts\live\root-sample.ps1 -HostStack <stack> -Region <region> -Step stop
#
# - <stack> is the host's stack, agentspace-host-<project>, or agentspace-linux-amd64-host-<project>. The
#   host is found by the `project` tag the stack gives it, and MUST be a throwaway one.
# - `start` MUST be running before the lease that makes the host is asked. It asks every 2 seconds, for
#   -Minutes at most, first for the instance and then for the command to be taken, and ends when the host
#   says that it is sampling.
# - `start` tries again until its deadline after any failure but these: two instances with one tag, a host whose
#   bootstrap has finished, and a command that did not run as root. It says each new
#   error's code once. A code that stays there needs a look: AccessDenied means that the sign-in or the
#   profile's role refuses the command.
# - `report` MUST be taken only after the lease is `ready` and the host's provision.log says `setup done` and
#   `run done`, since the swap file and the last patch wait come before those. The last sample is what
#   counts as the end, so nothing else is run on the host until then.
# - The host MUST NOT be stopped or retired until `root-sample.sh size` has accepted its report, since the
#   samples cannot be taken again.
# - It prints no ID, ARN or address: of an error of AWS's it prints the error's code alone.
# - A command goes through the profile agentspace-run-command, as the operator's do (D195 R3), or with
#   -NoProfileForSend as the sign-in itself.
#
# Exit codes: 0, the step is done; 1, it is not, and the last line says why.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^agentspace-(linux-amd64-)?host-[a-z0-9-]+$')][string]$HostStack,
    [Parameter(Mandatory)][ValidatePattern('^[a-z]{2}(-[a-z]+)+-[0-9]$')][string]$Region,
    [Parameter(Mandatory)][ValidateSet('start', 'report', 'stop')][string]$Step,
    [string]$Out,
    [ValidateRange(1, 120)][int]$Minutes = 30,
    [switch]$NoProfileForSend
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

function Write-Step([string]$Text) { Write-Host "$((Get-Date).ToString('h:mm:sstt').ToLower()) $Text" }
# Says what start waits for, once for each change, and waits.
function Wait-Again([string]$Text) {
    if ($script:told -ne $Text) { $script:told = $Text; Write-Step $Text }
    Start-Sleep -Seconds 2
}
function Stop-Step([string]$Text) { Write-Step "root-sample: $Text"; exit 1 }

# Runs the AWS CLI. Gives its exit code, its standard output, and the code of the error it named.
function Invoke-Aws([string[]]$Words) {
    $all = & aws @Words 2>&1
    $code = $LASTEXITCODE
    $err = (@($all | Where-Object { $_ -is [System.Management.Automation.ErrorRecord] }) -join ' ')
    $text = (@($all | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] }) -join "`n")
    $name = if ($err -match 'An error occurred \((\w+)\)') { $Matches[1] } elseif ($code -ne 0) { 'no error code' } else { '' }
    [pscustomobject]@{ Exit = $code; Text = $text; Name = $name }
}

if ($Step -eq 'report' -and -not $Out) { Stop-Step 'report needs -Out <file>' }
if ($Out -and -not (Test-Path -LiteralPath (Split-Path -Parent ([IO.Path]::GetFullPath($Out, (Get-Location).Path))) -PathType Container)) { Stop-Step 'the -Out file''s folder is not there' }
if ($Out -and (Test-Path -LiteralPath $Out)) { Stop-Step 'the -Out file is there already; a report is never written over' }
$source = Join-Path $PSScriptRoot 'root-sample.sh'
$script = [IO.File]::ReadAllText($source).Replace("`r", '')
$packed = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($script))
$onHost = '/run/agentspace-root-sample.sh'
$commands = @("echo $packed | base64 -d > $onHost && bash $onHost $Step")
$paramFile = [IO.Path]::GetTempFileName()
$deadline = (Get-Date).AddMinutes($Minutes)
try {
    [IO.File]::WriteAllText($paramFile, (ConvertTo-Json -Compress -InputObject @{ commands = $commands; executionTimeout = @('120') }))
    $instance = $null
    $script:told = ''
    while ($true) {
        if ((Get-Date) -gt $deadline) { Stop-Step "gave up after $Minutes minutes; last: $script:told" }
        if (-not $instance) {
            $found = Invoke-Aws @('ec2', 'describe-instances', '--region', $Region, '--filters', "Name=tag:project,Values=$HostStack",
                'Name=instance-state-name,Values=pending,running', '--query', 'Reservations[].Instances[].InstanceId', '--output', 'text')
            if ($found.Exit -ne 0) {
                if ($Step -ne 'start') { Stop-Step "describe-instances failed: $($found.Name)" }
                Wait-Again "describe-instances failed: $($found.Name); trying again"
                continue
            }
            $ids = @($found.Text -split '\s+' | Where-Object { $_ })
            if ($ids.Count -gt 1) { Stop-Step "$($ids.Count) instances have that tag; nothing was sent" }
            if ($ids.Count -eq 0) {
                if ($Step -ne 'start') { Stop-Step 'no running instance has that tag' }
                Wait-Again 'no instance yet'
                continue
            }
            $instance = $ids[0]
        }
        $send = @('ssm', 'send-command', '--region', $Region, '--document-name', 'AWS-RunShellScript', '--instance-ids', $instance,
            '--parameters', "file://$paramFile", '--query', 'Command.CommandId', '--output', 'text')
        if (-not $NoProfileForSend) { $send += @('--profile', 'agentspace-run-command') }
        $sent = Invoke-Aws $send
        if ($sent.Exit -ne 0) {
            if ($Step -ne 'start') { Stop-Step "send-command failed: $($sent.Name)" }
            # InvalidInstanceId is AWS's answer while the host's agent has not reached it yet.
            Wait-Again "not reachable yet: $($sent.Name)"
            # Looked up again, since a stack can replace its instance.
            $instance = $null
            continue
        }
        Write-Step 'the command was taken'
        $result = $null
        $until = (Get-Date).AddSeconds(150)
        while ((Get-Date) -lt $until) {
            Start-Sleep -Seconds 1
            $asked = Invoke-Aws @('ssm', 'get-command-invocation', '--region', $Region, '--command-id', $sent.Text.Trim(),
                '--instance-id', $instance, '--output', 'json')
            if ($asked.Exit -ne 0) { continue }
            try { $result = $asked.Text | ConvertFrom-Json } catch { continue }
            if ($result.Status -notin @('Pending', 'InProgress', 'Delayed')) { break }
        }
        $status = if ($result) { $result.Status } else { 'no answer' }
        if ($status -eq 'Success') { break }
        # The host's agent can be restarted in a first boot, with the command lost; `start` is safe to send again.
        $why = if ($result) { ([string]$result.StandardErrorContent -split "`n" | Where-Object { $_ -match '^root-sample: ' } | Select-Object -First 1) } else { '' }
        # Only these two cannot pass by themselves. Any other failure in an early boot can, so start is sent again.
        if ($Step -ne 'start' -or $why -match 'bootstrap has finished|start needs root') { Stop-Step "the host answered $status. $why" }
        $detail = if ($result) { [string]$result.StatusDetails } else { '' }
        Wait-Again "the host answered $status $detail; sending again. $why"
        $instance = $null
    }
    $text = [string]$result.StandardOutputContent
    if ($Step -eq 'report') {
        if ($text -notmatch '(?m)^root-sample report 1$' -or $text -notmatch '(?m)^end_used=[0-9]+' -or $text -notmatch '(?m)^report_end=1$') { Stop-Step 'the report is not whole; nothing was written' }
        [IO.File]::WriteAllText([IO.Path]::GetFullPath($Out, (Get-Location).Path), $text.Replace("`r", ''))
        Write-Step 'the report is written'
    } else {
        Write-Step ($text.Trim() -split "`n" | Select-Object -Last 1)
    }
} finally {
    Remove-Item -LiteralPath $paramFile -Force -ErrorAction SilentlyContinue
}
exit 0
