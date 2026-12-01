# The plants S1 to S9 of scripts\retire-v10-box-record.ps1 (E1.0-T04-S01, #0306), read by make-plants.ps1.
# RFC 2119 keywords in these comments; the capitals are load-bearing. A plant is a test asset and MUST NOT
# be applied to the script Terry runs. Each is one exact edit (line feeds only), found once in the script.
@{
  S1  = @{
    Old = @'
  if (Test-Path -LiteralPath $hostsCopy) { return 'hosts.json.before-box already exists' }
  if (Test-Path -LiteralPath $projectsCopy) { return 'projects.json.before-box already exists' }
'@
    New = @'
  # S1: no check of the saved copies.
'@
  }
  S2  = @{
    Old = @'
    $plannedHostsText = $hostsText.Substring(0, $from) + $hostsText.Substring($to)
'@
    New = @'
    $plannedHostsText = '{"version":0,"hosts":[' + (@(for ($i = 0; $i -lt $records.Count; $i++) { if ($i -ne $boxIndex) { $records[$i].Text } }) -join ',') + ']}' + "`n"
'@
  }
  S2b = @{
    Old = @'
      $plannedProjects = ConvertTo-FileBytes ($projectsText.Substring(0, $at) + $insert + $projectsText.Substring($at)) $list.Text.Bom
'@
    New = @'
      $plannedProjects = ConvertTo-FileBytes ('{"version":0,"projects":[' + ((@($entries | ForEach-Object { $_.Text }) + $entryText) -join ',') + ']}' + "`n") $false
'@
  }
  S3  = @{
    Old = @'
    $adding = $present.Count -eq 0
'@
    New = @'
    $adding = $false
'@
  }
  S4  = @{
    Old = @'
    $adding = $present.Count -eq 0
'@
    New = @'
    $adding = $true
'@
  }
  S5  = @{
    Old = @'
    Write-OverFile $hostsFile $plannedHosts
'@
    New = @'
    Write-OverFile $hostsFile $plannedHosts
    [IO.File]::AppendAllText((Join-Path (Join-Path $env:USERPROFILE '.ssh') 'known_hosts'), "planted`n")
'@
  }
  S6  = @{
    Old = @'
      $backHosts = Restore-File $hostsFile $hostsOriginal
      $backProjects = Restore-File $projectsFile $projectsOriginal
      Write-Output "Check failed (hosts.json as planned
'@
    New = @'
      $backHosts = $false
      $backProjects = $false
      Write-Output "Check failed (hosts.json as planned
'@
  }
  S7  = @{
    Old = @'
  if (-not (Test-Path -LiteralPath $projectsFile -PathType Leaf)) { return 'projects.json is missing or is not a file' }
'@
    New = @'
  if (-not (Test-Path -LiteralPath $projectsFile -PathType Leaf)) { [IO.File]::WriteAllText($projectsFile, '{"version":0,"projects":[]}' + "`n") }
'@
  }
  S8  = @{
    Old = @'
      Write-Output "$hostPart Project entries before:
'@
    New = @'
      Write-Output "$hostPart Project $($entries[0].Name) entries before:
'@
  }
  S9  = @{
    Old = @'
    if (Test-Path -LiteralPath $provisionLock) {
'@
    New = @'
    if ($false -and (Test-Path -LiteralPath $provisionLock)) {
'@
  }
}
