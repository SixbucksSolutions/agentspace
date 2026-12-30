# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of what the lease CLI says of a pending lease whose host's refused note names why its setup failed
# (E1.14-T02-S03, #0532; D197 W1 to W5 and its rulings; docs/lease-api.md, Output; docs/driver.md, check_setup;
# docs/state.md, A host's folder). `get`, `get --wait` and `create --wait` write at most one warning line, as the
# command ends, for how things stand then. The document, the state and the exit code do not change.
#
# What it shows: a note of every word, older than the host record's last_attempt_at and written since it, with its
# exact line, and that only a refusal of the current try, of a command or of a stack, ends a wait. A note of `not-listed`, `not-approved` or
# `unreadable` warns and ends none. `get` and `get --wait` are run for every word. `create --wait` is run for
# `refused`, `stack-refused`, `bootstrap` and `not-listed` alone, a refusal, a step and a thing only a person can put right, since
# `create --wait` waits through the same code. A plain `create` says nothing.
#
# From #0558 (E1.15-T02-S06; D206 W7) a note MAY say `no-capacity`, with the type that AWS had no host of and the zones
# tried: with one zone, three and none, each with its line of the last try and of an earlier one. Such a note ends no
# wait. `create --wait` is run for the one-zone note alone. A build before #0558 reads such a note as of no cause and
# fails every result that expects its line. Their plants are in docs/conformance.md, "E1.15-T02-S06's cases and
# plants".
#
# From #0542 (E1.16-T01-S02; D215 R2) a note MAY say `stack-refused`, for a stack that AWS refused or a role that could
# not be taken. It has two lines of its own, of the last try and of an earlier one, and the first ends a wait at once,
# as a `refused` note's does. A build before #0542 reads such a note as of no cause and fails every result of it that
# expects a line. Their plants are in docs/conformance.md, "E1.16-T01-S02's cases and plants".
#
# The exact lines are Get-ScWarning's (lease-setup-common.ps1). test-setup-cause.ps1 holds the other cases of the
# story, and test-run-refused-note.ps1 those of a refusal. A build before #0532 fails every result that expects a line
# other than a refusal's. A build of the story MUST pass every result line. The plants are in docs/conformance.md,
# "E1.14-T02-S03's cases and plants".
#
# Timing. A wait polls every 5 seconds and ends at its first poll past its bound, so a bound of 3 seconds lets it run to
# its second poll, and one of 6 seconds to its third.
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No check starts a real
# run: every command here is given AGENTSPACE_PROVISION_CMD naming a stand-in under the home that records what it is
# given and makes no host. Every write calls Assert-ConformancePath. A failure reason never quotes a value a stand-in
# captured, and every printed path is masked.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-setup-cause-notes.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.
# Time: about 6 minutes.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'lease-setup-common.ps1')

# The notes of no capacity (#0558). The types are not the lease's own, so that a line shows the note's type was read.
$script:ScFullOne = 'no-capacity m9g.4xlarge us-east-2b'
$script:ScFullThree = 'no-capacity m9g.2xlarge us-east-2c,us-east-2a,us-east-2b'
$script:ScFullNone = 'no-capacity g6.4xlarge'
$script:ScCreateWords = 'refused', 'stack-refused', 'bootstrap', 'not-listed', $script:ScFullOne
$getSec = 'lease-api.md#agentspace-lease-get'

# The plants a result MUST fail under, as the end of its name, or nothing. wl6 fails every result that expects a
# line, and the plain gets alone carry its tag.
function Get-ScNoteTag([string]$Word, [string]$Kind, [string]$Command) {
  $plants = @()
  if ($Word -clike 'no-capacity *') {
    $plants += 'nc23-no-capacity-unread'
    if ($Word -ceq $script:ScFullThree) { $plants += 'nc24-zones-joined-wrong' }
    if ($Word -ceq $script:ScFullNone) { $plants += 'nc25-no-zone-unread' }
    if ($Kind -ceq 'old') { $plants += 'nc27-old-read-as-last', 'wl4-old-note-silent' }
    elseif ($Command -cne 'get') { $plants += 'nc26-no-capacity-ends-wait' }
    if ($Command -ceq 'get') { $plants += 'wl6-line-written-twice' }
    return " (plant$(if ($plants.Count -gt 1) { 's' }) $($plants -join ', '))"
  }
  if ($Word -ceq 'stack-refused') {
    $plants += 'sr12-note-unread'
    if ($Kind -ceq 'old') { $plants += 'sr14-old-read-as-last' }
    else {
      $plants += 'sr13-line-as-step'
      if ($Command -cne 'get') { $plants += 'sr11-wait-goes-on' }
    }
  }
  if ($Kind -ceq 'old') { $plants += 'wl4-old-note-silent' }
  elseif ($Command -cne 'get' -and $Word -cin 'log', 'record', 'deploy', 'start', 'sync', 'bootstrap', 'gpu', 'place') { $plants += 'wl1-step-note-ends-wait' }
  elseif ($Command -cne 'get' -and $Word -cin 'not-listed', 'not-approved', 'unreadable') { $plants += 'wl7-listed-note-ends-wait' }
  if ($Command -ceq 'get') { $plants += 'wl6-line-written-twice' }
  if (-not $plants) { return '' }
  " (plant$(if ($plants.Count -gt 1) { 's' }) $($plants -join ', '))"
}

# ---- A note of each word -------------------------------------------------------------------------------------------
# One home a word. No run is due for the 4 minutes a home's cases take, so nothing starts and the note stands as it was
# written. From #0679 (D252 A1) a try is due 1 minute after one whose note says no-capacity, so those three homes hold
# the host's run lock for their whole run. A wait that MUST NOT end is let run to a second poll, and one whose note names what a check also finds to a
# third, since two polls in a row of the check's own answer end a wait.
foreach ($word in 'refused', 'stack-refused', 'not-listed', 'not-approved', 'unreadable', 'log', 'record', 'deploy', 'start', 'sync', 'bootstrap', 'gpu', 'place', $script:ScFullOne, $script:ScFullThree, $script:ScFullNone) {
  Use-PvLab -Name "A note of '$word' ($getSec; D197 W1 to W5): With a pending lease on a ready host and no run due," -Body {
    param($lab)
    $lease = Initialize-RrHome -Lab $lab
    # A try is due 1 minute after one that found no room (D252 A1), and these cases take longer than that. The
    # host's run lock is held, so that no run starts and the record's last_attempt_at stays as the note is timed by.
    if ($word -clike 'no-capacity *') { [void](Open-PvLock -Lab $lab -Path (Get-LpProvisionLock -Lab $lab -Project $script:RrProject -Platform $script:RrArm)) }
    $standIn = New-PvStandIn -Lab $lab -Name 'tripwire'
    $results = [ordered]@{}
    $base = Invoke-RrGet $lab $lease['id'] $standIn
    $noNote = Get-RrProblems -Run $base -Id $lease['id']
    foreach ($age in @(@{ Say = 'older than last_attempt_at'; Ago = 600; Kind = 'old' }, @{ Say = 'written since last_attempt_at'; Ago = 30; Kind = 'note' })) {
      Set-ScNote $lab $word $age.Ago
      $key = "$($age.Kind):$word"
      $ends = $key -cin 'note:refused', 'note:stack-refused'
      $bound = if ($ends) { $script:RrLong } elseif ($age.Kind -ceq 'note' -and $word -cin 'not-listed', 'not-approved', 'unreadable') { $script:RrShort } else { 3 }
      $atLeast = if ($ends) { 0 } elseif ($bound -eq 3) { 4 } else { $bound }
      $under = if ($ends) { 25 } else { 40 }
      $how = if ($ends) { "ends at once, far before its bound of $bound seconds," } else { "runs to its bound of $bound seconds" }

      foreach ($wait in $false, $true) {
        $before = Get-LpSnapshot $lab
        $run = Invoke-RrGet $lab $lease['id'] $standIn -Wait:$wait -Bound $bound
        $p = Get-RrProblems -Run $run -Id $lease['id'] -Line 'get' -Key $key
        if ($run.Stdout -cne $base.Stdout) { $p.Add('Stdout is not that of the get with no note') }
        if ($wait) { Add-RrSeconds $p $run $atLeast $under }
        foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 0 -NewFiles 0)) { $p.Add($x) }
        if (-not $wait -and $age.Kind -ceq 'old') { foreach ($x in $noNote) { $p.Add("The get with no note: $x") } }
        $command = if ($wait) { "get --wait $how and prints" } else { 'get prints' }
        $tag = Get-ScNoteTag $word $age.Kind $(if ($wait) { 'get --wait' } else { 'get' })
        $results["with the note $($age.Say), $command the lease pending, exit 0, with the one line of '$key'$tag"] = $p
      }

      if ($word -cin $script:ScCreateWords) {
        $before = Get-LpSnapshot $lab
        $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--wait', '--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn -EnvVars @{ AGENTSPACE_WAIT_SECONDS = [string]$bound }
        $p = Get-RrProblems -Run $run -Line 'create' -Key $key
        Add-RrSeconds $p $run $atLeast $under
        foreach ($x in (Get-LpChangeProblems -Before $before -After (Get-LpSnapshot $lab) -NewRecords 1 -NewFiles 0 -RegistryChanges)) { $p.Add($x) }
        $tag = Get-ScNoteTag $word $age.Kind 'create --wait'
        $results["with the note $($age.Say), create --wait $how and prints its new lease pending, exit 0, with create's one line of '$key'$tag"] = $p
      }
    }
    if ($word -ceq 'bootstrap') {
      $run = Invoke-LpCreate -Lab $lab -Project $script:RrProject -Extra @('--platform', 'linux/arm64', '--size', 'm') -StandIn $standIn
      $results['with the note written since last_attempt_at, a plain create says nothing'] = Get-RrProblems -Run $run
    }
    return $results
  }
}

Exit-ConformanceRun
