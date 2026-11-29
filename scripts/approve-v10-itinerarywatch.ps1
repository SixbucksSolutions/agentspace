# v1.0's one write to Terry's project list (docs/state.md, "The project list"; D54, D105, D106):
# ItineraryWatch is approved as a project, on `linux/arm64` alone, so its first lease may make its
# host. Terry runs this himself, since auto mode refuses agentspace's writes to his real state. It
# prints counts and yes/no answers only, never another project's name. Process tool, not product
# (D28), on the model of scripts\approve-v012-platforms.ps1.
#
# Run: pwsh -NoProfile -File scripts\approve-v10-itinerarywatch.ps1
#
# What it does, and nothing else:
#   1. Reads <home>\.agentspace\projects.json and refuses (exit 4, nothing written) unless it is
#      version 0 with a `projects` array and no entry named `itinerarywatch`, or if
#      projects.json.before-v1.0 already exists.
#   2. Copies the file to projects.json.before-v1.0 beside it.
#   3. Appends the entry {"name":"itinerarywatch","approved":"2026-11-28"}: Terry approved the
#      project and its platform that day (D105, D106), and an entry without `platforms` approves
#      `linux/arm64` alone (D91). Every other entry is kept as it is, in its place.
#   4. Writes compact JSON plus one LF, UTF-8 without a BOM, to a temp file in the same folder, then
#      moves it over projects.json.
#   5. Reads it back and checks every other entry is unchanged and the new one is exactly as meant.
#      If a check fails it puts the saved copy back and exits 5.
#
# -HomeDir is for its test, which points it at a throwaway home; Terry runs it without.
param([string]$HomeDir = $env:USERPROFILE)
$ErrorActionPreference = 'Stop'
$dir = Join-Path $HomeDir '.agentspace'
$file = Join-Path $dir 'projects.json'
$copy = Join-Path $dir 'projects.json.before-v1.0'
$name = 'itinerarywatch'
$approved = '2026-11-28'

if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Write-Output 'Refused: projects.json does not exist. Nothing written.'; exit 4 }
$doc = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json -AsHashtable -DateKind String
$projects = @($doc.projects)
$mine = @($projects | Where-Object { $_.name -ceq $name })
if ($doc.version -ne 0 -or -not ($doc.projects -is [System.Collections.IList]) -or $mine.Count -ne 0) {
  Write-Output "Refused: version $($doc.version), projects is a list: $($doc.projects -is [System.Collections.IList]), $name entries already: $($mine.Count). Nothing written."
  exit 4
}
if (Test-Path -LiteralPath $copy) { Write-Output 'Refused: projects.json.before-v1.0 already exists. Nothing written.'; exit 4 }

$before = @($projects | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 5 })
Copy-Item -LiteralPath $file -Destination $copy

$entries = @($projects) + @([ordered]@{ name = $name; approved = $approved })
$json = ([ordered]@{ version = 0; projects = $entries } | ConvertTo-Json -Compress -Depth 6) + "`n"
$temp = Join-Path $dir ('projects.json.tmp-' + [guid]::NewGuid().ToString('N'))
[IO.File]::WriteAllText($temp, $json, [Text.UTF8Encoding]::new($false))
Move-Item -LiteralPath $temp -Destination $file -Force

$check = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json -AsHashtable -DateKind String
$after = @($check.projects)
$othersSame = (@($after | Select-Object -First $before.Count | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 5 }) -join "`n") -ceq ($before -join "`n")
$new = $after[-1]
$newRight = $after.Count -eq $before.Count + 1 -and $new.Count -eq 2 -and $new.name -ceq $name -and $new.approved -ceq $approved
$endsLf = [IO.File]::ReadAllBytes($file)[-1] -eq 10
if (-not ($othersSame -and $newRight -and $endsLf)) {
  Copy-Item -LiteralPath $copy -Destination $file -Force
  Write-Output "Check failed (others unchanged: $othersSame, $name entry right: $newRight, ends in LF: $endsLf). The saved copy was put back."
  exit 5
}
Write-Output "Done. Entries before: $($before.Count). Entries after: $($after.Count). Other entries unchanged: $othersSame. $name approved for linux/arm64 on $approved. Saved copy: projects.json.before-v1.0."
exit 0
