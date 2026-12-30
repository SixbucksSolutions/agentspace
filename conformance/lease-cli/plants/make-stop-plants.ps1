#Requires -Version 7
# Makes the stop plants sp1 to sp17 and su1 to su14 (conformance/lease-cli/plants/README.md, "The v1.05 stop plants"):
# the plants of the last release's stop and of `down -Unleased` (E1.05-T02-S01, #0430; D153 F3, D158 U1 to U7). The
# sp plants are in the EC2 driver, and the su plants in the operator. Process tool, not product (D28). A plant is a test
# asset and MUST NOT be applied to a build that ships.
#
# RFC 2119 keywords; the capitals are load-bearing.
#
# Usage: pwsh -NoProfile -File conformance\lease-cli\plants\make-stop-plants.ps1 -Out <folder>
#          [-Ref <commit>] [-Plants sp1,su3,...]
#   -Out     A folder outside every worktree and outside %TEMP% and /tmp. Each plant's tree is extracted to
#            <Out>\planted-<id>, the plant's one edit is made in it, and its patch is written to
#            <Out>\patches\<id>.patch.
#   -Ref     The commit whose tree is planted; HEAD by default.
#   -Plants  The plants to make; every one by default.
#   -Check   Make nothing: say for every definition whether its text is still found, reading the tree this
#            script stands in (scripts/plant-maker-check.ps1, which gives the lines and the exit codes). It
#            takes no other parameter, needs no -Out and runs neither git nor tar.
#
# Each plant is one exact edit under crates\: its text MUST be found exactly once in its file, and the file's hash
# MUST change, or the script stops (a plant that changes nothing would read as a pass). A plant whose exact text is
# empty stops the script before any tree is extracted, naming the plant. It prints one line per plant, naming the
# plant and its file relative to the tree, and no other path. It runs under pwsh 7 on Windows or Linux, with git and
# tar on PATH.
[CmdletBinding(DefaultParameterSetName = 'Make')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Make')][string]$Out,
  [Parameter(ParameterSetName = 'Make')][string]$Ref = 'HEAD',
  [Parameter(ParameterSetName = 'Make')][string[]]$Plants = @('sp1', 'sp2', 'sp3', 'sp4', 'sp5', 'sp6', 'sp7', 'sp8', 'sp9', 'sp10', 'sp11', 'sp12', 'sp13', 'sp14', 'sp15', 'sp16', 'sp17', 'sp18', 'su1', 'su2', 'su3', 'su4', 'su5', 'su6', 'su7', 'su8', 'su9', 'su10', 'su11', 'su12', 'su13', 'su14'),
  [Parameter(Mandatory, ParameterSetName = 'Check')][switch]$Check
)
$ErrorActionPreference = 'Stop'
# Under -Check, a failure of the script is exit 2, with no path (its text can hold one).
trap { if ($Check) { Write-Output 'FAIL The plants could not be checked.'; exit 2 } else { break } }
$repo = (Resolve-Path (Join-Path (Join-Path (Join-Path $PSScriptRoot '..') '..') '..')).Path
$utf8 = [Text.UTF8Encoding]::new($false)
. (Join-Path $repo 'scripts/plant-maker-check.ps1')

# Each plant: the file, its exact text and its replacement (line feeds only; a checkout's carriage returns are
# dropped from both before the edit), and the fault it makes, as the README's table gives it. Written against the
# commit that builds the behavior, E1.05-T02-S01's own; su1, su2, su6, su7 and su14 were written again against
# E1.08-T02-S04's (#0478), which moved `down -Unleased` out of dispatch_command, and make the same faults. su2 and su4
# to su7 were written again for E1.20-T01-S04's (#0681; D252 A9), whose end of a run shares that code, with the same faults.
# su9 was written again for E1.20-T01-S11, and makes the same fault.
# sp12 and sp16 were written again against 56c7b754's code (E1.14-T02-S03, #0532), and make the same faults.
$defs = [ordered]@{
  sp1 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) != Some(false) {
'@
    New = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) != Some(false) || true {
'@
    Fault = 'The last release never asks the stop'
  }
  sp2 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) != Some(false) {
'@
    New = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()).is_none() {
'@
    Fault = 'The stop is asked with another live lease of the project on the platform left'
  }
  sp3 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) != Some(false) {
'@
    New = @'
    if !key.is_valid() || live_lease_remains(ctx, &key, now()) == Some(true) {
'@
    Fault = 'The stop is asked when the lease state file cannot be read'
  }
  sp4 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
            .any(|l| hosts::lease_on_host(l, key) && is_live(l, at)),
'@
    New = @'
            .any(|l| l.project == key.project && is_live(l, at)),
'@
    Fault = 'A live lease of the project on another platform holds the stop back'
  }
  sp5 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
            .any(|l| hosts::lease_on_host(l, key) && is_live(l, at)),
'@
    New = @'
            .any(|l| l.platform == key.platform && is_live(l, at)),
'@
    Fault = 'A live lease of another project on the platform holds the stop back'
  }
  sp6 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
            .any(|l| hosts::lease_on_host(l, key) && is_live(l, at)),
'@
    New = @'
            .any(|l| hosts::lease_on_host(l, key) && (is_live(l, at) || l.state == "ready")),
'@
    Fault = 'An expired ready lease holds the stop back'
  }
  sp7 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !matches!(state, Some(HostState::Ready | HostState::Failed)) {
'@
    New = @'
    if state.is_none() {
'@
    Fault = 'The stop is asked for a host whose record is creating'
  }
  sp8 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    let mut args = crate::host::host_args("down", key);
'@
    New = @'
    let mut args = vec!["down".to_string(), "-Host".to_string(), key.operator_host(), "-Platform".to_string(), key.platform.clone()];
'@
    Fault = 'The stop names -Platform on linux/arm64 too'
  }
  sp9 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    let mut args = crate::host::host_args("down", key);
'@
    New = @'
    let mut args = vec!["down".to_string(), "-Host".to_string(), key.operator_host()];
'@
    Fault = 'The stop never names -Platform'
  }
  sp10 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    args.extend(["-Unleased".to_string(), "-Quiet".to_string()]);
'@
    New = @'
    args.extend(["-Unleased".to_string()]);
'@
    Fault = 'The stop leaves out -Quiet'
  }
  sp11 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    args.extend(["-Unleased".to_string(), "-Quiet".to_string()]);
'@
    New = @'
    args.extend(["-Quiet".to_string()]);
'@
    Fault = 'The stop leaves out -Unleased'
  }
  sp12 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !start_run(ctx, &key, run, detach, STOP_START_BOUND).begun() {
        return false;
    }
'@
    New = @'
    start_run(ctx, &key, run, detach, STOP_START_BOUND);
'@
    Fault = 'The stop''s log line is written when the start was not begun'
  }
  sp13 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
            "stop asked project={} platform={}{host}",
'@
    New = @'
            "stop requested project={} platform={}{host}",
'@
    Fault = 'The stop''s log line is not walk.rs''s form'
  }
  sp14 = @{
    File = 'crates/agentspace-driver-ec2/src/lib.rs'
    Old = @'
        ops::release(ctx, lease, &self.walk).inspect_err(|f| stop::log_failed(ctx, lease, f))?;
        stop::ask_after_release(ctx, lease, &self.detach);
        Ok(())
'@
    New = @'
        let released =
            ops::release(ctx, lease, &self.walk).inspect_err(|f| stop::log_failed(ctx, lease, f));
        stop::ask_after_release(ctx, lease, &self.detach);
        released
'@
    Fault = 'A release step that failed still asks the stop'
  }
  sp15 = @{
    File = 'crates/agentspace-driver-ec2/src/lib.rs'
    Old = @'
        stop::ask_after_release(ctx, lease, &self.detach);
        Ok(())
'@
    New = @'
        Ok(())
'@
    Fault = 'The release asks no stop'
  }
  sp16 = @{
    File = 'crates/agentspace-driver-ec2/src/host.rs'
    Old = @'
        Ok(false) => Due::Yes,
        Ok(true) => Due::No,
'@
    New = @'
        Ok(false) | Ok(true) => Due::Yes,
'@
    Fault = 'A run is started while the host''s provision.lock is held'
  }
  sp17 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    let Ok(run) = operator_command(ctx, stop_args(&key)) else {
        return false;
    };
'@
    New = @'
    let Ok(run) = crate::host::operator_command(ctx, vec!["provision".to_string(), "-Host".to_string(), key.project.clone()]) else {
        return false;
    };
'@
    Fault = 'The stop starts the provisioning run''s own arguments, not down''s'
  }
  sp18 = @{
    File = 'crates/agentspace-driver-ec2/src/stop.rs'
    Old = @'
    if !matches!(state, Some(HostState::Ready | HostState::Failed)) {
'@
    New = @'
    if !matches!(state, Some(HostState::Ready)) {
'@
    Fault = 'No stop is asked for a host whose record is failed'
  }
  su1 = @{
    File = 'crates/agentspace-operator/src/commands.rs'
    Old = @'
    if request.command == Command::Down && request.unleased {
'@
    New = @'
    if request.command == Command::Down && request.unleased && false {
'@
    Fault = '-Unleased is read and ignored: down stops as plain down does'
  }
  su2 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
            say_why(&why);
            return Ok(End::NotMade(why));
'@
    New = @'
            let _ = why;
            return stop_saying_first(parts, &host, None).map(|()| End::Accepted);
'@
    Fault = 'A held provision.lock stops the host all the same'
  }
  su3 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    if live > 0 {
'@
    New = @'
    if live > 1000 {
'@
    Fault = 'A live lease of the project on the platform stops nothing no more'
  }
  su4 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    drop(lease_lock);

    // Step 4
'@
    New = @'
    let _held_across_aws = &lease_lock;

    // Step 4
'@
    Fault = 'The lease state lock is held across the call to AWS'
  }
  su5 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    let run_lock = match
'@
    New = @'
    let run_lock = String::new();
    let _ = match
'@
    Fault = 'The provision.lock is let go at once, not held until AWS has answered'
  }
  su6 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    stop_saying_first(parts, &host, first)?;
'@
    New = @'
    stop_saying_first(parts, &host, first)?;
    crate::commands::sign(parts, &host)?;
'@
    Fault = 'The stop writes an alias and signs a certificate after it'
  }
  su7 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
        say_why(&why);
        return Ok(End::Live(why));
'@
    New = @'
        parts.say.progress(&nothing(&why), None);
        return Ok(End::Live(why));
'@
    Fault = 'The line of a stop not made is hidden by -Quiet'
  }
  su8 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    let live = view.live(key);
'@
    New = @'
    let live = view.live(&agentspace_hosts::HostKey::linux_arm64(key.project.clone()));
'@
    Fault = 'The live lease is judged on linux/arm64, whatever the host''s platform'
  }
  su9 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
        agentspace_state::is_there(&state_dir.join("leases.json")),
        Ok(false)

'@
    New = @'
        agentspace_state::is_there(&state_dir.join("leases.json")),
        Err(_)

'@
    Fault = 'A missing lease state file is not checked before the lock, so its lock and folder are made'
  }
  su10 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    let view = status::read_leases(&state_dir, now)
        .map_err(|reason| fail(status::unreadable_message(&state_dir, &reason)))?;
    let live = view.live(key);
'@
    New = @'
    let live = status::read_leases(&state_dir, now).map_or(0, |view| view.live(key));
'@
    Fault = 'A lease state file that cannot be read is read as no leases'
  }
  su11 = @{
    File = 'crates/agentspace-operator/src/cli.rs'
    Old = @'
    if unleased && all {
'@
    New = @'
    if unleased && all && command == Command::Up {
'@
    Fault = '-Unleased is accepted with -All'
  }
  su12 = @{
    File = 'crates/agentspace-operator/src/cli.rs'
    Old = @'
    if unleased && command != Command::Down {
'@
    New = @'
    if unleased && command != Command::Down && false {
'@
    Fault = '-Unleased is accepted by every command'
  }
  su13 = @{
    File = 'crates/agentspace-operator/src/cli.rs'
    Old = @'
    if unleased && host.is_none() {
'@
    New = @'
    if unleased && host.is_none() && false {
'@
    Fault = '-Unleased is accepted without -Host'
  }
  su14 = @{
    File = 'crates/agentspace-operator/src/unleased.rs'
    Old = @'
    let host = resolve(&read_registry(home)?, key)?;
'@
    New = @'
    let Ok(host) = resolve(&read_registry(home)?, key) else {
        return Ok(End::Accepted);
    };
'@
    Fault = '-Unleased of a host with no record succeeds and says nothing'
  }
}

if ($Check) {
  # $Plants is the default list here: -Plants cannot be given with -Check.
  $result = Invoke-PlantMakerCheck -Root $repo -Defs $defs -Listed $Plants -Under 'crates/'
  $result.Lines
  exit $result.Code
}

$asked = @($Plants | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($pl in $asked) {
  if (-not $defs.Contains($pl)) { throw "No plant is named $pl." }
  $d = $defs[$pl]
  if ((-not $d.Edits -and [string]::IsNullOrEmpty($d.Old)) -or [string]::IsNullOrEmpty($d.File)) { throw "$pl`: its exact text is empty ($($d.Fault))." }
  if (-not $d.File.StartsWith('crates/', [StringComparison]::Ordinal)) { throw "$pl`: its file is not under crates/." }
}

New-Item -ItemType Directory -Force (Join-Path $Out 'patches') | Out-Null
foreach ($pl in $asked) {
  $d = $defs[$pl]
  $tree = Join-Path $Out "planted-$pl"
  if (Test-Path $tree) { Remove-Item $tree -Recurse -Force }
  New-Item -ItemType Directory -Force $tree | Out-Null
  $tarFile = Join-Path $Out "tree-$pl.tar"
  git -C $repo archive --format=tar --output=$tarFile $Ref
  if ($LASTEXITCODE -ne 0) { throw "$pl`: the tree of $Ref could not be archived." }
  tar -x -f $tarFile -C $tree
  if ($LASTEXITCODE -ne 0) { throw "$pl`: the tree of $Ref could not be extracted." }
  Remove-Item -LiteralPath $tarFile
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
  [IO.File]::WriteAllText((Join-Path (Join-Path $Out 'patches') "$pl.patch"), $patch + "`n", $utf8)
  "$pl`: planted, $rel"
}
exit 0
