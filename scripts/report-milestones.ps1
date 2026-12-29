#Requires -Version 7.5
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Reports agentspace's milestones to Terry's swimcoach, following
# C:\Projects\swimcoach\docs\agents\swimcoach-reporting.md. Each milestone in milestones.json is a
# set of board cards; its lanes are counted from the agentspace localswim board.
#
#   pwsh -NoProfile -File scripts\report-milestones.ps1          # report once, then exit
#   pwsh -NoProfile -File scripts\report-milestones.ps1 -Watch   # keep reporting
#   pwsh -NoProfile -File scripts\report-milestones.ps1 -DryRun  # print what would be sent
#
# With -Watch it polls the board every minute and reports a milestone when its lanes changed and 5
# minutes have passed since its last report, or when 10 minutes have passed regardless. It exits on
# a swimcoach authentication or config failure (exit 5 or 6), which is Terry's to fix.
#
# From #0297 every pass also writes <state folder>\milestones\agentspace.json, a verbatim copy of
# milestones.json as the pass read it, which the keeper's idle backstop reads for running turns
# (D130; docs/state.md, "The milestones copies"; docs/keeper.md, "The threshold"). It is written
# before the board is read, so a pass with no board still writes it. A copy that cannot be written
# is said on this script's output and MUST NOT stop the reporter. -DryRun writes no copy, as it
# saves no state.
#
# The test seams (D134, pin P9), for scripts\test-report-milestones.ps1. Each, when unset or empty,
# keeps the value below:
#   AGENTSPACE_REPORTER_CONFIG     The milestones.json to read, in place of scripts\milestones.json.
#   AGENTSPACE_REPORTER_LOCALSWIM  The localswim program to run. While it is set, the board
#                                  watcher's env.ps1 MUST NOT be loaded and no credential is set.
#   AGENTSPACE_REPORTER_SWIMCOACH  The swimcoach program to run.
param([switch]$Watch, [switch]$DryRun)

$ErrorActionPreference = 'Stop'
$Board = 'c74ddc68-9c3a-4434-8435-563c596d3229'
$LocalswimSeam = -not [string]::IsNullOrEmpty($env:AGENTSPACE_REPORTER_LOCALSWIM)
$Localswim = if ($LocalswimSeam) { $env:AGENTSPACE_REPORTER_LOCALSWIM } else { 'C:\Projects\localswim\localswim.exe' }
$Swimcoach = if ([string]::IsNullOrEmpty($env:AGENTSPACE_REPORTER_SWIMCOACH)) { 'C:\Projects\swimcoach\bin\swimcoach.cmd' } else { $env:AGENTSPACE_REPORTER_SWIMCOACH }
$Config = if ([string]::IsNullOrEmpty($env:AGENTSPACE_REPORTER_CONFIG)) { Join-Path $PSScriptRoot 'milestones.json' } else { $env:AGENTSPACE_REPORTER_CONFIG }

function Get-Cards {
  # Terry's board credential is set only for the real localswim, never for a stand-in (P9).
  if (-not $LocalswimSeam) {
    . C:\Projects\claude-localswim-watcher\lib\env.ps1
    Set-LocalswimEnv
  }
  try { $b = & $Localswim board get --view lanes $Board 2>$null | ConvertFrom-Json -Depth 20 }
  catch { $b = $null }
  finally { if (-not $LocalswimSeam) { Clear-LocalswimEnv } }
  # The board can be unreachable for a moment, such as just after the laptop starts. A pass with no
  # board MUST NOT end a watching reporter: it reports nothing and tries again at the next poll.
  if (-not $b -or -not $b.lanes) { throw [System.IO.IOException]::new('the board could not be read') }
  $keys = @{}
  foreach ($l in $b.lanes) { $keys[$l.id] = $l.key }
  foreach ($c in $b.cards) { [pscustomobject]@{ Ticket = [int]$c.ticket; Lane = $keys[$c.lane_id]; Title = $c.title } }
}

function New-Report($m, $cards, [double]$active) {
  $mine = @($cards | Where-Object { $m.tickets -contains $_.Ticket })
  $count = { param($k) @($mine | Where-Object { $_.Lane -eq $k }).Count }
  $report = [ordered]@{
    agent        = 'claude'
    project      = 'agentspace'
    milestone    = $m.name
    active_hours = [Math]::Min([Math]::Max([Math]::Round($active, 2), 0), 168)
    cap_hours    = $m.cap_hours
    lanes        = [ordered]@{
      ready_for_work   = & $count 'ready_for_work'
      in_progress      = & $count 'in_progress'
      needs_terry      = & $count 'needs_terry_action'
      ready_for_review = & $count 'ready_for_review'
      completed        = & $count 'completed'
    }
  }
  $waiting = @($mine | Where-Object { $_.Lane -eq 'needs_terry_action' } | Sort-Object Ticket)
  if ($waiting) {
    $label = ($waiting[0].Title -split ':')[0]
    $more = if ($waiting.Count -gt 1) { " and $($waiting.Count - 1) more" } else { '' }
    $report.needs_me = "$label$more on the agentspace board waits on you; see its card."
  }
  $report
}

function Send-Report($report) {
  $json = $report | ConvertTo-Json -Depth 5 -Compress
  $out = if ($DryRun) { $json | & $Swimcoach report --dry-run --file - 2>&1 | Out-String }
         else { $json | & $Swimcoach report --file - 2>&1 | Out-String }
  [pscustomobject]@{ Code = $LASTEXITCODE; Out = $out.Trim() }
}

# Per milestone, kept across runs under the profile, never AppData (D21):
# - when it was last reported, and its lanes then, so a restart never reports again inside
#   swimcoach's 5-minute limit;
# - its active hours, and when they were last counted. The clock runs only while at least one of
#   the milestone's cards is In Progress (Terry, 2026-11-17); a card waiting on Terry sits in
#   Needs Terry, which pauses it. Each poll adds at most 2 minutes, so time this script was not
#   running is never counted;
# - the start its active hours count from, as milestones.json's text (#0326; D134, pins P5 to P7).
#   A pass that reads another start for the milestone MUST set its active hours to 0 and record the
#   new start, so a turn restarted under the same name never carries the first run's total. An
#   entry with no recorded start, as every entry before #0326's install, MUST keep its active hours
#   and record the start the pass reads. Starts MUST be compared as exact text, never as dates.
# The state file is <state folder>\swimcoach-last.json, the state folder being the keeper's:
# AGENTSPACE_STATE_DIR when it is set and not empty, else %USERPROFILE%\.agentspace (D134, P8 as the
# architect changed it for #0326).
function Get-StateFolder {
  if (-not [string]::IsNullOrWhiteSpace($env:AGENTSPACE_STATE_DIR)) { return $env:AGENTSPACE_STATE_DIR }
  if ([string]::IsNullOrWhiteSpace($env:USERPROFILE)) { return $null }
  Join-Path $env:USERPROFILE '.agentspace'
}
$StateFolder = Get-StateFolder
if (-not $StateFolder) { throw 'Neither AGENTSPACE_STATE_DIR nor USERPROFILE is set, so there is no state folder.' }
$StateFile = Join-Path $StateFolder 'swimcoach-last.json'
$state = @{}
# -DateKind String keeps every time as the text it was written as (P7): a DateTime round trip loses the Z.
if (Test-Path $StateFile) { $state = Get-Content $StateFile -Raw | ConvertFrom-Json -AsHashtable -DateKind String }
function Save-State {
  New-Item -ItemType Directory -Force (Split-Path $StateFile) | Out-Null
  $state | ConvertTo-Json -Compress | Set-Content -NoNewline $StateFile
}
# The laptop's clock time, h:mmam, in the zone the system has now. .NET caches the local zone for the
# life of a process, so a reporter started before Terry's laptop changed zone would otherwise print
# the old zone's times (found 2026-11-22, Pacific to Mountain); the cache MUST be cleared each time.
function Get-ClockStamp {
  [TimeZoneInfo]::ClearCachedData()
  (Get-Date).ToString('h:mmtt', [Globalization.CultureInfo]::InvariantCulture).ToLowerInvariant()
}
function Get-Time($v) { if ($v -is [DateTime]) { $v.ToUniversalTime() } else { ([DateTimeOffset]::Parse("$v")).UtcDateTime } }

# Writes $Bytes, milestones.json as this pass read it, to <state folder>\milestones\agentspace.json,
# replacing it atomically: a temporary file agentspace.json.<hex>.tmp in the same folder, then one
# rename over the copy (docs/state.md, "The milestones copies" and "Replacing a file"). The state
# folder is the keeper's: AGENTSPACE_STATE_DIR when it is set and not empty, else
# %USERPROFILE%\.agentspace. A rename the keeper's read holds up is tried again every 50 ms for up
# to 5 seconds. Returns $null when the copy was written, else the reason, which names no path; it
# never throws.
function Write-MilestonesCopy([byte[]]$Bytes) {
  $tmp = $null
  try {
    $stateDir = Get-StateFolder
    if (-not $stateDir) { return 'USERPROFILE is not set, so there is no state folder.' }
    $folder = [IO.Path]::GetFullPath((Join-Path $stateDir 'milestones'))
    [void][IO.Directory]::CreateDirectory($folder)
    $copy = Join-Path $folder 'agentspace.json'
    $tmp = Join-Path $folder ('agentspace.json.' + [Guid]::NewGuid().ToString('N') + '.tmp')
    [IO.File]::WriteAllBytes($tmp, $Bytes)
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while ($true) {
      try { [IO.File]::Move($tmp, $copy, $true); $tmp = $null; return $null }
      catch [System.IO.IOException] {
        # Sharing (32) and lock (33) violations are a reader holding the file; anything else fails at once.
        # PowerShell wraps a .NET method's exception; the Windows error is the innermost one's.
        $code = $_.Exception.GetBaseException().HResult -band 0xFFFF
        if (($code -ne 32 -and $code -ne 33) -or [DateTime]::UtcNow -ge $deadline) { throw }
        Start-Sleep -Milliseconds 50
      }
      catch [System.UnauthorizedAccessException] {
        if ([DateTime]::UtcNow -ge $deadline) { throw }
        Start-Sleep -Milliseconds 50
      }
    }
  }
  catch {
    $code = $_.Exception.GetBaseException().HResult -band 0xFFFF
    return "Windows error $code."
  }
  finally {
    if ($tmp) { try { [IO.File]::Delete($tmp) } catch { } }
  }
}

while ($true) {
  # One read of milestones.json serves the pass and the keeper's copy, so the copy is exactly what
  # this pass reported from.
  $configBytes = [IO.File]::ReadAllBytes($Config)
  if (-not $DryRun) {
    $why = Write-MilestonesCopy $configBytes
    if ($why) { Write-Output "$(Get-ClockStamp) The milestones copy for the keeper could not be written: $why" }
  }
  # -DateKind String keeps each start as milestones.json's text (P7).
  $milestones = ([Text.Encoding]::UTF8.GetString($configBytes).TrimStart([char]0xFEFF) | ConvertFrom-Json -DateKind String).milestones
  try { $cards = @(Get-Cards) }
  catch [System.IO.IOException] {
    $stamp = Get-ClockStamp
    Write-Output "$stamp The board could not be read; no report this pass."
    if (-not $Watch) { exit 1 }
    Start-Sleep -Seconds 60
    continue
  }
  $now = [DateTime]::UtcNow
  foreach ($m in $milestones) {
    $st = $state[$m.name]
    if (-not $st) { $st = @{}; $state[$m.name] = $st }
    $startText = [string]$m.start
    if ($null -eq $st.start) {
      # No recorded start: the total is kept, and the start recorded (P6).
      $st.start = $startText
    }
    elseif (-not [string]::Equals([string]$st.start, $startText, [StringComparison]::Ordinal)) {
      # Another start: the milestone was restarted, so its total starts again at 0 (P5).
      $st.active = 0.0
      $st.start = $startText
    }
    if ($null -eq $st.active) {
      # First run for this milestone: start from the wall-clock time since it began.
      $st.active = [Math]::Max(([DateTime]::UtcNow - (Get-Time $m.start)).TotalHours, 0)
    }
    $inProgress = @($cards | Where-Object { $m.tickets -contains $_.Ticket -and $_.Lane -eq 'in_progress' }).Count
    if ($st.polled -and $inProgress -gt 0) {
      $dt = [Math]::Min(($now - (Get-Time $st.polled)).TotalMinutes, 2)
      if ($dt -gt 0) { $st.active = [double]$st.active + $dt / 60 }
    }
    if (-not $DryRun) { $st.polled = $now.ToString('o'); Save-State }

    $report = New-Report $m $cards ([double]$st.active)
    $lanes = $report.lanes | ConvertTo-Json -Compress
    $age = if ($st.at) { ($now - (Get-Time $st.at)).TotalMinutes } else { [double]::MaxValue }
    $changed = $st.lanes -ne $lanes
    if (-not ($age -ge 10 -or ($changed -and $age -ge 5))) { continue }
    $r = Send-Report $report
    $stamp = Get-ClockStamp
    switch ($r.Code) {
      0 {
        if (-not $DryRun) { $st.at = $now.ToString('o'); $st.lanes = $lanes; Save-State }
        Write-Host "$stamp $($m.name): $($r.Out)"
      }
      { $_ -in 5, 6 } { Write-Output "$stamp $($m.name): swimcoach exit $($r.Code), Terry's to fix: $($r.Out)"; exit $r.Code }
      default { if (-not $DryRun) { $st.at = $now.ToString('o'); Save-State }; Write-Output "$stamp $($m.name): swimcoach exit $($r.Code): $($r.Out)" }
    }
  }
  if (-not $Watch) { break }
  Start-Sleep -Seconds 60
}
