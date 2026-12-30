#Requires -Version 7
# Rebuilds the stable alias plants pl01 to pl15 (conformance/lease-cli/plants/README.md), and p17, the
# lease-cli's R7.1 plant of E1.3-T03-S01 (#0375), whose tag is p17-size-all-platforms and whose cases
# and row are in docs/conformance.md's plan-size plant table. Process
# tool, not product (D28). A plant is a test asset and MUST NOT be applied to a build that ships.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\lease-cli\plants\make-plants.ps1 -Out <folder>
#          [-Ref <commit>] [-Plants pl01,pl03,...]
#   -Out     A folder outside every worktree and outside %TEMP%. Each plant's tree is extracted to
#            <Out>\planted-<plNN>, the plant's one edit is made in it, and its patch is written to
#            <Out>\patches\<plNN>.patch.
#   -Ref     The commit whose tree is planted; HEAD by default. The patches beside this script were
#            made against f1f3858, and those of the lines #0519 changed were made again for it.
#   -Plants  The plants to make; pl01 to pl15 and p17 by default.
#   -Check   Make nothing: say for every definition whether its text is still found, reading the tree this
#            script stands in (scripts/plant-maker-check.ps1, which gives the lines and the exit codes). It
#            takes no other parameter, needs no -Out and runs neither git nor tar.
#
# Each plant is one exact edit: its text MUST be found exactly once in its file, and the file's hash
# MUST change, or the script stops (a plant that changes nothing would read as a pass). It prints one
# line per plant, naming the plant and its file relative to the tree, and no other path.
[CmdletBinding(DefaultParameterSetName = 'Make')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Make')][string]$Out,
  [Parameter(ParameterSetName = 'Make')][string]$Ref = 'HEAD',
  [Parameter(ParameterSetName = 'Make')][string[]]$Plants = @('pl01', 'pl02', 'pl03', 'pl04', 'pl05', 'pl06', 'pl07', 'pl08', 'pl09', 'pl10', 'pl11', 'pl12', 'pl13', 'pl14', 'pl15', 'p17'),
  [Parameter(Mandatory, ParameterSetName = 'Check')][switch]$Check
)
$ErrorActionPreference = 'Stop'
# Under -Check, a failure of the script is exit 2, with no path (its text can hold one).
trap { if ($Check) { Write-Output 'FAIL The plants could not be checked.'; exit 2 } else { break } }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
. (Join-Path $repo 'scripts/plant-maker-check.ps1')
$stable = 'crates/agentspace-alias/src/stable.rs'
$renew = 'crates/agentspace-cli/src/commands/renew.rs'

# Each plant: the file, the exact text (line feeds only) and its replacement.
$defs = @{
  pl01 = @{ File = 'crates/agentspace-cli/src/commands/create.rs'; Old = "    if ready && let Some(record) = next.leases.last() {`n        keep_stable("; New = "    if false && ready && let Some(record) = next.leases.last() {`n        keep_stable(" }
  pl02 = @{ File = 'crates/agentspace-driver-ec2/src/pending.rs'; Old = "                            &file.leases,`n                            key,"; New = "                            &[],`n                            key," }
  pl03 = @{ File = $renew; Old = "            keep_stable(`n                Sub::Renew,`n                paths.home(),`n                ssh_dir.as_deref(),`n                &next.leases,`n                &next.leases[index],`n                now,`n            );`n"; New = "            let _ = (&ssh_dir, &next.leases, index, now);`n" }
  pl04 = @{ File = 'crates/agentspace-cli/src/commands/release.rs'; Old = "                Some(&ctx.ssh_dir),`n                &next.leases,"; New = "                Some(&ctx.ssh_dir),`n                &file.leases," }
  pl05 = @{ File = $stable; Old = "At::Mine(_) => match delete(&path, mine) {"; New = "At::Mine(_) => match delete(&path.join(name), mine).map(|_| Deleted::Done) {" }
  pl06 = @{ File = $stable; Old = "    if platform == NAMELESS_PLATFORM {`n        format!(`"agentspace-project.{project}`")"; New = "    if platform == NAMELESS_PLATFORM || true {`n        format!(`"agentspace-project.{project}`")" }
  pl07 = @{ File = $stable; Old = "    if platform == NAMELESS_PLATFORM {`n        format!(`"agentspace-project.{project}`")"; New = "    if platform == `"no-such-platform`" {`n        format!(`"agentspace-project.{project}`")" }
  pl08 = @{ File = $stable; Old = "            a.expires_at`n                .cmp(&b.expires_at)`n                .then(a.created_at.cmp(&b.created_at))"; New = "            a.created_at`n                .cmp(&b.created_at)`n                .then(a.expires_at.cmp(&b.expires_at))" }
  pl09 = @{ File = $stable; Old = ".then(a.id.as_bytes().cmp(b.id.as_bytes()))"; New = ".then(b.id.as_bytes().cmp(a.id.as_bytes()))" }
  pl10 = @{ File = $stable; Old = "        .filter(|l| l.expires_at.is_some_and(|at| now < at))`n"; New = "        .filter(|l| l.expires_at.is_some_and(|at| now < at || true))`n" }
  pl11 = @{ File = 'crates/agentspace-cli/src/commands/support.rs'; Old = "        crate::run::warn(agentspace_alias::stable_warning(sub.name(), &key, why));`n    }`n}`n`n/// A lease's host alias"; New = "        crate::run::warn(agentspace_alias::stable_warning(sub.name(), &key, why));`n        std::process::exit(1);`n    }`n}`n`n/// A lease's host alias" }
  pl12 = @{ File = 'crates/agentspace-cli/src/commands/support.rs'; Old = "        crate::run::warn(agentspace_alias::stable_warning("; New = "        drop(agentspace_alias::stable_warning(" }
  pl13 = @{ File = $stable; Old = "format!(`"{MARK_PREFIX}{project} {platform}; {STABLE_ALIAS_COMMENT}`")"; New = "format!(`"{MARK_PREFIX}{project} {}; {STABLE_ALIAS_COMMENT}`", platform.replace('/', `"-`"))" }
  pl14 = @{ File = $stable; Old = "    out.extend_from_slice(tail);`n"; New = "    out.extend_from_slice(String::from_utf8_lossy(tail).replace(alias, name).as_bytes());`n" }
  pl15 = @{ File = $stable; Old = "    if exists_and_not_a_folder(ssh_dir) {`n        return Err(StableWhy::SshDirIsFile);`n    }`n    if exists_and_not_a_folder(&alias_dir(ssh_dir)) {"; New = "    if false && exists_and_not_a_folder(ssh_dir) {`n        return Err(StableWhy::SshDirIsFile);`n    }`n    if false && exists_and_not_a_folder(&alias_dir(ssh_dir)) {" }
  p17 = @{ File = 'crates/agentspace-driver-ec2/src/reasons.rs'; Old = "        (None, None, None) => (!PLATFORMS`n            .iter()`n            .any(|p| instance_type_on(p.name, size).is_some()))"; New = "        (None, None, None) => (!PLATFORMS`n            .iter()`n            .all(|p| (p.name == `"windows/amd64`" && size != `"xs`") || instance_type_on(p.name, size).is_some()))" }
}

if ($Check) {
  # $Plants is the default list here: -Plants cannot be given with -Check.
  $result = Invoke-PlantMakerCheck -Root $repo -Defs $defs -Listed $Plants
  $result.Lines
  exit $result.Code
}

New-Item -ItemType Directory -Force (Join-Path $Out 'patches') | Out-Null
foreach ($pl in @($Plants | ForEach-Object { $_ -split ',' })) {
  $d = $defs[$pl]
  if (-not $d) { throw "No plant is named $pl." }
  $tree = Join-Path $Out "planted-$pl"
  if (Test-Path $tree) { Remove-Item $tree -Recurse -Force }
  New-Item -ItemType Directory -Force $tree | Out-Null
  git -C $repo archive $Ref | tar -x -C $tree
  if ($LASTEXITCODE -ne 0) { throw "$pl`: the tree of $Ref could not be extracted." }
  $path = Join-Path $tree $d.File
  $before = [IO.File]::ReadAllText($path, $utf8) -replace "`r`n", "`n"
  $hashBefore = (Get-FileHash $path).Hash
  $edit = Edit-PlantText -Text $before -Def $d
  if ($edit.Why) { throw "$pl`: $($edit.Why)." }
  $after = $edit.Text
  [IO.File]::WriteAllText($path, $after, $utf8)
  if ((Get-FileHash $path).Hash -eq $hashBefore) { throw "$pl`: the file did not change." }
  # The patch, relative to the tree root, from the unplanted text and the planted file.
  $orig = Join-Path $Out "original-$pl"
  [IO.File]::WriteAllText($orig, $before, $utf8)
  $raw = git diff --no-index --no-color $orig $path
  Remove-Item $orig
  $rel = $d.File
  $patch = ($raw | ForEach-Object {
      if ($_ -match '^diff --git ') { "diff --git a/$rel b/$rel" }
      elseif ($_ -match '^--- ') { "--- a/$rel" }
      elseif ($_ -match '^\+\+\+ ') { "+++ b/$rel" }
      else { $_ } }) -join "`n"
  [IO.File]::WriteAllText((Join-Path $Out "patches\$pl.patch"), $patch + "`n", $utf8)
  "$pl`: planted, $rel"
}
exit 0
