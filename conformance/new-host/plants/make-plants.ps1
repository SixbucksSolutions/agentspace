#Requires -Version 7
# Rebuilds the plants of E1.0-T05-S02 (#0303; D132), ds01 to ds12: a new host's root, the update
# that passes no RootVolumeGiB, the swap step's wait for the bootstrap's marker, the marker itself, and
# provision's resync (conformance/new-host/plants/README.md). And those of E1.15-T02-S10 (#0568; D209
# X16), js01 to js06: the step that keeps the systemd journal to 200 MiB. Process tool, not product
# (D28). A plant is a test asset and MUST NOT be applied to a build that ships, nor to a worktree.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\new-host\plants\make-plants.ps1 -Out <folder>
#          [-Ref <commit>] [-FromWorktree] [-Plants ds01,ds04]
#   -Out           A folder outside every worktree and outside %TEMP%. Each plant's file is extracted to
#                  <Out>\planted-<id>\<path>, the plant's edits are made in it, and its patch is
#                  written to <Out>\patches\<id>.patch.
#   -Ref           The commit whose tree is planted; HEAD by default.
#   -FromWorktree  Read each plant's file from the checkout's working tree instead of a commit, for the
#                  writer's own check before the work is committed. Nothing in the checkout is written.
#   -Plants        The plants to make; all of them by default.
#   -Check         Make nothing: say for every definition whether its text is still found, reading the tree
#                  this script stands in (scripts/plant-maker-check.ps1, which gives the lines and the exit
#                  codes). It takes no other parameter, needs no -Out and runs neither git nor tar.
#
# Each plant is one fault in one file, made by one exact edit, or by the two its Edits list when the
# fault is a line moved (ds05, ds06, ds09): each edit's text MUST be found exactly once in its file, and
# each MUST change it, or the script stops (a plant that changes nothing would read as a pass). It
# prints one line per plant, naming it and its file relative to the tree, and no other path.
[CmdletBinding(DefaultParameterSetName = 'Make')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Make')][string]$Out,
  [Parameter(ParameterSetName = 'Make')][string]$Ref = 'HEAD',
  [Parameter(ParameterSetName = 'Make')][switch]$FromWorktree,
  [Parameter(ParameterSetName = 'Make')][string[]]$Plants = @('ds01', 'ds02', 'ds03', 'ds04', 'ds05', 'ds06', 'ds07', 'ds08', 'ds09', 'ds10', 'ds11', 'ds12', 'js01', 'js02', 'js03', 'js04', 'js05', 'js06'),
  [Parameter(Mandatory, ParameterSetName = 'Check')][switch]$Check
)
$ErrorActionPreference = 'Stop'
# Under -Check, a failure of the script is exit 2, with no path (its text can hold one).
trap { if ($Check) { Write-Output 'FAIL The plants could not be checked.'; exit 2 } else { break } }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
. (Join-Path $repo 'scripts/plant-maker-check.ps1')
$yaml = 'infra/agentspace.yaml'
$install = 'box/system/install.sh'
$boot = 'box/bootstrap.sh'

# The swap step's gate, as P3 pins it, and the lines it is moved before by ds05 and ds06.
$gate = "    # D132: nothing is made or replaced before the toolchain bootstrap has finished.`n    if [ ! -f `"`$swap_marker`" ]; then`n      swap_warn `"the toolchain bootstrap has not finished on this host (no `$swap_marker_name), so nothing was made`"`n      return 1`n    fi`n"
$gateTop = "  # D132: nothing is made or replaced before the toolchain bootstrap has finished.`n  if [ ! -f `"`$swap_marker`" ]; then`n    swap_warn `"the toolchain bootstrap has not finished on this host (no `$swap_marker_name), so nothing was made`"`n    return 1`n  fi`n"
$alreadyThere ="  if [ `"`$listed`" = yes ] && [ `"`$present`" = yes ] && [ `"`$size`" = `"`$swap_bytes`" ]; then`n"
$diskRule = "    # The small-root-disk rule: made only when the root filesystem stays at or under 80% used.`n"
$marker = "sudo install -D -m 0644 /dev/null /var/lib/agentspace/bootstrapped`n"
$rust = "echo `"== Rust (rustup for this user; stable, rustfmt, clippy)`"`n"
$journalConf = 'box/system/60-agentspace-journal.conf'

# The journal step's write and rename, and the in-place write js06 puts in their place (#0568).
$journalWrite = @'
  install -D -m 0644 "$staged" "$new" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" >/dev/null 2>&1 || true
    journal_warn "$journal_conf_name could not be written (install exited $rc); the host is usable, and the next sync tries again"
    return 1
  fi
  # -T: a folder at the destination is refused, never written into.
  mv -fT -- "$new" "$journal_conf" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    rm -f -- "$new" >/dev/null 2>&1 || true
    journal_warn "$journal_conf_name could not be replaced (mv exited $rc); the host is usable, and the next sync tries again"
    return 1
  fi
'@
$journalInPlace = @'
  install -D -m 0644 "$staged" "$journal_conf" </dev/null >/dev/null 2>&1 || rc=$?
  if [ "$rc" -ne 0 ]; then
    journal_warn "$journal_conf_name could not be written (install exited $rc); the host is usable, and the next sync tries again"
    return 1
  fi
'@

# Each plant: the file, the exact text (line feeds only) and its replacement.
$defs = [ordered]@{
  # ds01: the template's default root is 8 again.
  ds01 = @{ File = $yaml; Old = "    Default: 12`n    MinValue: 8`n"; New = "    Default: 8`n    MinValue: 8`n" }
  # ds02: the template's minimum root is the default, 12, which would refuse every grown host's update.
  ds02 = @{ File = $yaml; Old = "    Default: 12`n    MinValue: 8`n"; New = "    Default: 12`n    MinValue: 12`n" }
  # ds03: an update passes RootVolumeGiB=20 too, which would replace the instance.
  ds03 = @{ File = 'crates/agentspace-sync/src/deploy.rs'; Old = "            let overrides = instance_type.map(|t| vec![format!(`"InstanceType={t}`")]);`n"; New = "            let overrides = Some(`n                std::iter::once(`"RootVolumeGiB=20`".to_string())`n                    .chain(instance_type.map(|t| format!(`"InstanceType={t}`")))`n                    .collect(),`n            );`n" }
  # ds04: the swap step's wait for the marker is removed.
  ds04 = @{ File = $install; Old = $gate; New = '' }
  # ds05: the wait comes before the already-there check, so a host as pinned is warned too.
  ds05 = @{ File = $install; Edits = @(@{ Old = $gate; New = '' }, @{ Old = $alreadyThere; New = $gateTop + $alreadyThere }) }
  # ds06: the wait comes after the unlisted file's rm, just before df.
  ds06 = @{ File = $install; Edits = @(@{ Old = $gate; New = '' }, @{ Old = $diskRule; New = $gate + $diskRule }) }
  # ds07: the wait's warning goes to stdout.
  ds07 = @{ File = $install; Old = "so nothing was made`"`n      return 1"; New = "so nothing was made`" 2>&1`n      return 1" }
  # ds08: the marker is tested with -e, so a folder of its name counts.
  ds08 = @{ File = $install; Old = "    if [ ! -f `"`$swap_marker`" ]; then"; New = "    if [ ! -e `"`$swap_marker`" ]; then" }
  # ds09: the bootstrap writes the marker before Rust, its longest step.
  ds09 = @{ File = $boot; Edits = @(@{ Old = $marker; New = '' }, @{ Old = $rust; New = $marker + $rust }) }
  # ds10: the bootstrap writes the marker at another path.
  ds10 = @{ File = $boot; Old = $marker; New = "sudo install -D -m 0644 /dev/null /var/lib/agentspace/bootstrap-done`n" }
  # ds11: the bootstrap writes the marker without sudo, which the login user cannot.
  ds11 = @{ File = $boot; Old = $marker; New = "install -D -m 0644 /dev/null /var/lib/agentspace/bootstrapped`n" }
  # ds12: provision runs no resync. From E1.2-T03-S01 (#0350; D138 S1, ruled a third time) the resync
  # is its Quieted, its install warnings' hook (the copy's path, the line and unread callbacks and the
  # InstallWatch over them) and log_resync_end's call of sync_key_watching, and all are removed.
  # ds12 keeps `resynced` defined (false) since v1.06's fingerprint reads it (D162 Q2).
  ds12 = @{ File = 'crates/agentspace-sync/src/provision.rs'; Old = "    let quieted = Quieted { say, log: &log };`n    let copy = install_warnings_copy(&home, key);`n    let line = |line: &[u8]| log_install_warning(&log, line);`n    let unread = || log_unread_warnings(&log);`n    let watch = crate::syncing::InstallWatch {`n        copy: &copy,`n        line: &line,`n        unread: &unread,`n    };`n    let resynced = log_resync_end(`n        &log,`n        crate::syncing::sync_key_watching(`n            ctx,`n            ca_env,`n            key,`n            &quieted,`n            aws,`n            remote,`n            seams,`n            Some(&watch),`n        ),`n    );`n"; New = "    let resynced = false;`n" }
  # js01: the drop-in lets the journal take 2 GiB.
  js01 = @{ File = $journalConf; Old = "SystemMaxUse=200M`n"; New = "SystemMaxUse=2G`n" }
  # js02: journald is not restarted, so the running one never takes the limit.
  js02 = @{ File = $install; Old = "  timeout -k 10 60 systemctl restart systemd-journald.service </dev/null >/dev/null 2>&1 || rc=`$?`n"; New = '' }
  # js03: the oldest entries are never deleted.
  js03 = @{ File = $install; Old = "  timeout -k 10 60 journalctl --rotate --vacuum-size=200M </dev/null >/dev/null 2>&1 || rc=`$?`n"; New = '' }
  # js04: the already-there branch is never taken, so every run writes, restarts and vacuums.
  js04 = @{ File = $install; Old = "  if [ `"`$mode`" = 644 ] && [ -f `"`$journal_conf`" ]"; New = "  if false && [ `"`$mode`" = 644 ] && [ -f `"`$journal_conf`" ]" }
  # js05: the step's failure ends install.sh.
  js05 = @{ File = $install; Old = "journal_step() { install_journal || true; }`n"; New = "journal_step() { install_journal; }`n" }
  # js06: the file is written in place, not to .agentspace-new and renamed over the old.
  js06 = @{ File = $install; Old = $journalWrite + "`n"; New = $journalInPlace + "`n" }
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
  New-Item -ItemType Directory -Force (Join-Path $tree (Split-Path -Parent $d.File)) | Out-Null
  $path = Join-Path $tree $d.File
  if ($FromWorktree) { Copy-Item -LiteralPath (Join-Path $repo $d.File) -Destination $path }
  else {
    $raw = git -C $repo show "${Ref}:$($d.File)"
    if ($LASTEXITCODE -ne 0) { throw "$pl`: $($d.File) is not in $Ref." }
    [IO.File]::WriteAllText($path, ($raw -join "`n") + "`n", $utf8)
  }
  $before = [IO.File]::ReadAllText($path, $utf8) -replace "`r`n", "`n"
  $edit = Edit-PlantText -Text $before -Def $d
  if ($edit.Why) { throw "$pl`: $($edit.Why)." }
  $after = $edit.Text
  $orig = Join-Path $Out "original-$pl"
  [IO.File]::WriteAllText($orig, $before, $utf8)
  [IO.File]::WriteAllText($path, $after, $utf8)
  $diff = git diff --no-index --no-color $orig $path
  Remove-Item $orig
  $rel = $d.File
  $patch = ($diff | ForEach-Object {
      if ($_ -match '^diff --git ') { "diff --git a/$rel b/$rel" }
      elseif ($_ -match '^--- ') { "--- a/$rel" }
      elseif ($_ -match '^\+\+\+ ') { "+++ b/$rel" }
      else { $_ } }) -join "`n"
  [IO.File]::WriteAllText((Join-Path $Out "patches\$pl.patch"), $patch + "`n", $utf8)
  "$pl`: planted, $rel"
}
exit 0
