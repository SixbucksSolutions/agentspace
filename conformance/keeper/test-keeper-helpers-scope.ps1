#Requires -Version 7
# A conformance check under D34 for the keeper's own conformance helpers (conformance/keeper/keeper-common.ps1), a process tool and not product (D28). It starts no keeper. See docs/conformance.md.
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# CHECKS E1.0-T02-S01 (card #0293, from #0190): the keeper's conformance helpers read and end only the
# processes of the case that started them. Terry's own ssh sessions are processes of no case, and a PID
# read from a log can be reused by an unrelated process. The rules, from the story and the pin
# T02-S01-P1:
# - A root is a System.Diagnostics.Process the case started (handle taken) or the object that
#   New-OwnRoot -Id <int> -StartTime <datetime> makes.
# - Get-HolderProcesses -Root <root> and Get-RunProcesses -Root <root> find only the root's
#   descendants, by parent PID and creation time.
# - The process snapshot is Get-CimInstance -ClassName Win32_Process -Property
#   ProcessId,ParentProcessId,CreationDate and nothing more. A command line is read only for a process
#   already in the root's tree, one at a time, with -Filter "ProcessId=<n>" -Property
#   ProcessId,CreationDate,CommandLine.
# - Stop-OwnTree -Roots <object[]> [-SparingHolders]: a bare PID (an int, or a string of digits) throws a
#   message that starts "Stop-OwnTree refuses a PID alone"; a root whose live creation time differs from
#   the one passed by 1 ms or more is neither ended nor walked. A root is checked before anything is
#   ended, so a bare PID beside a valid root refuses the whole call. A StartTime of Kind Local is the
#   instant it names, read as the helper does (B10's comment says which outcome it asserts).
# - Stop-RunProcesses ends the run's roots as roots, each with its creation time, never by its PID alone:
#   a registered root whose creation time differs from the live one is not ended (R13; D04, R17).
# - A holder record or a launch result in the case's state folder that names a live process's PID with
#   its creation time is one of the run's roots: Get-RunRoots holds it and Stop-RunProcesses ends its tree
#   (R12; R18, item 2; R01 to R04).
# - A snapshot read that fails MUST fail the case that made it: Get-ProcessSnapshot throws, and a helper
#   that reads it never answers as though no process were running (R18, item 4; S01, S02).
# - Test-Alive takes a root and never a PID alone (E1.3-T01-S01, card #0311; D141 A12): a Process root the case
#   started, or New-OwnRoot, reads alive only while a process runs with its PID and was created within 1 ms of
#   its creation time, so a live process at the root's PID with another creation time reads not alive (the
#   decoy a minute off, T03, and 2 ms off, T03b), and so does a root whose process has ended (T06). A bare
#   PID, an int or a string of digits, throws a message that starts "Test-Alive refuses a PID alone" (T04,
#   T05).
# - What a case may have left is classified from the snapshot's three properties alone (E1.3-T01-S02, card
#   #0309; D141 A12; the implementer's pin note P1 to P13, as the architect ruled it), by Get-CaseLeftovers,
#   which Stop-RunProcesses runs at its end (L01 to L13):
#   - A root registered while its process runs is pinned, so a process below it is the case's own, and ended,
#     even once the root is gone (L3, L04). A dead root that was never pinned is not walked (L3b, L06).
#   - A launcher's claim, "launcher <pid>", is a root, pinned at capture, only when the pinned process was
#     created between its request's creation time and its claim's, within 1 ms (L1, L2, L01 to L03; L07).
#   - A process created in the case's window whose parent is gone (absent, or its PID taken by a newer process)
#     and that no root ties to the case is possibly left behind: returned, reported once (a warning line or the
#     count, below), and never ended (L2b, L3b, L05, L06, L12). One created before the window is not reported (L11).
#   - The check reads only unfiltered snapshots of the three properties (L08, L09); a snapshot that fails is
#     raised, and nothing is ended or reported from it (L10).
#   - Of those, only a process whose parent was one of the run's own processes, recorded at a snapshot
#     (Update-CaseDescendants), gets a warning line; every other one is counted, with no line of its own, and the
#     count is printed once per file, before the summary line (E1.4-T01-S04, card #0392, carrying #0387; D144
#     C11, as the architect ruled it; L14 to L18). L2b's holder and L3b's ping are now counted (L05, L06). A
#     failed read changes no record, mark or count (L10). The tie's 1 ms after a record went is shown on the record
#     itself (L19), and a record whose PID a process created at another time holds is marked gone at that creation
#     time, not at the read time (L20).
#   The plants L1 to L3b are made by the case, in one case home, and every process it plants is ended in its
#   cleanup through its own Process object, never by a helper the check may not end it with. The WMI stand-in
#   launcher is started through Win32_Process.Create, so its parent is a WMI host and never the case. H02 reads
#   every planted process, each WMI stand-in among them, not alive at the end of the run.
#
# HOW IT SHOWS THEM. The case starts a decoy, a process whose command line passes Test-HolderLine and
# which the case started directly, so it is no descendant of any root; and a root with one holder-shaped
# child. The fixture finds and keeps its own processes by the rule it checks the helpers against (its
# section, "Processes", says how), and every holder-shaped process it starts ends on its own within about
# 5 minutes. A function named Get-CimInstance, defined here after keeper-common.ps1 is loaded, shadows the
# cmdlet for the helpers: it forwards every call to the real cmdlet and records the call's -Filter and
# -Property, and a case may have it rewrite the parent PID of the decoy in an unfiltered snapshot, so that
# the decoy looks like a child of the root that was created before the root (a reused PID's signature), or
# throw in place of an unfiltered read, so that the snapshot fails (S02).
# A case asserts on the recorded calls and on which processes are still running, never on a command line.
#
# THE ADAPTER. Invoke-ScopedHolders, Invoke-ScopedRun, Invoke-ScopedStop, Invoke-ScopedAlive and New-ScopeRoot
# call the helpers with the pinned parameters when the helper has them, and with main's shape when it does
# not (Get-HolderProcesses with no -Root, Stop-OwnTree with [int[]] process IDs, Test-Alive with a root's PID,
# a plain object with an Id for New-OwnRoot). They exist so that the same case runs against both helpers and,
# against the old one, fails by the assertion that names the fault (the decoy returned, a command line read
# from everywhere, the decoy ended, the decoy read alive, a bare PID accepted), and not by a parameter-binding
# error that proves nothing.
#
# THE TAGS (the architect's ruling R17). Each case names, in its name, the plants it is meant to fail on,
# as (plant <id>-<name>) or (plants <id>-<name>, <id>-<name>), the form scripts\plant-verdict.ps1 reads. A
# plant is one fault, made by one exact edit to the head's keeper-common.ps1, and has one id. Every case
# that carries a plant's id MUST fail on that plant, and a case that a plant cannot reach MUST NOT carry
# its id; a case MAY fail on a plant whose id it does not carry (the plant's collateral, which the verdict
# counts as untagged). "[control]" cases carry no plant id: they hold for the old helper and the new one,
# and show that a root that should be ended IS ended, so that a "survives" case cannot pass because
# nothing is ever ended. H01 is "[harness]".
#
# THE PLANT TABLE. Each edit is made to keeper-common.ps1 alone, in a copy of the tree, and its text MUST
# be found there exactly once. "->" separates the text found from the text that replaces it.
#   a01-snap-cmdline       Get-ProcessSnapshot: "-Property ProcessId,ParentProcessId,CreationDate -ErrorAction Stop)"
#                          -> "-Property ProcessId,ParentProcessId,CreationDate,CommandLine -ErrorAction Stop)".
#                          K03, K04, K08, K09, C04, C05.
#   a02-snap-noprops       Get-ProcessSnapshot: "Win32_Process -Property ProcessId,ParentProcessId,CreationDate
#                          -ErrorAction Stop)" -> "Win32_Process -ErrorAction Stop)". K03, K04, K08, K09, C04, C05.
#   a03-stop-snap-noprops  Stop-OwnTree alone: its "(Get-ProcessSnapshot)" -> "@(Get-CimInstance -ClassName
#                          Win32_Process)". C04, C05.
#   a04-cmdline-unfiltered Get-OwnCommandLine: "Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$id"
#                          -Property ProcessId,CreationDate,CommandLine)" -> "Get-CimInstance -ClassName
#                          Win32_Process -Property ProcessId,CreationDate,CommandLine | Where-Object
#                          { [int]$_.ProcessId -eq $id })". K03, K04, K05, C04, C05. K08 and K09 MUST NOT
#                          carry it: Get-RunProcesses never calls Get-OwnCommandLine.
#   a05-cmdline-execpath   Get-OwnCommandLine: "-Property ProcessId,CreationDate,CommandLine)" ->
#                          "-Property ProcessId,CreationDate,CommandLine,ExecutablePath)". K05.
#   a06-holder-from-pid    Get-HolderProcesses: "Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-HolderProcesses'"
#                          -> "Get-OwnTree @([Diagnostics.Process]::GetCurrentProcess()) (Get-ProcessSnapshot)
#                          'Get-HolderProcesses'". K01, K02, K04, K11.
#   a07-run-from-pid       Get-RunProcesses: "@(Get-OwnTree $Root (Get-ProcessSnapshot) 'Get-RunProcesses')" ->
#                          "@(Get-OwnTree @([Diagnostics.Process]::GetCurrentProcess()) (Get-ProcessSnapshot)
#                          'Get-RunProcesses')". K07, K12. K09 MUST NOT carry it: the walk reads no command line.
#   a08-holder-process-roots-only  Get-HolderProcesses: a line "$Root = @($Root | Where-Object { $_ -is
#                          [Diagnostics.Process] })" before its "@(foreach ($e in @(Get-OwnTree ...". K02.
#   a09-barepid-accepted   Stop-OwnTree: before "foreach ($r in @($Roots)) { $null = Get-RootIdentity $r
#                          'Stop-OwnTree' }", a line that turns an int, or a string of digits, into
#                          [Diagnostics.Process]::GetProcessById. B01, B02, B03, B04, M01, M02, M03.
#   a10-barepid-string-accepted  As a09, for a string of digits only. B03, B04.
#   a11-refusal-text       Get-RootIdentity: "refuses a PID alone: a root is a Process" -> "refuses a bare
#                          PID: a root is a Process". B01, B03, M01, T04, T05.
#   a12-no-start-compare   Get-OwnTree: the line "if ([Math]::Abs(($created - $r.StartTime).TotalMilliseconds)
#                          -ge 1) { continue }" removed. K11, K12, B05, B06, B07.
#   a13-mismatch-walked    Get-OwnTree: that line's "{ continue }" -> "{ $walk.Add([pscustomobject]@{ Id =
#                          $r.Id; Created = $r.StartTime }); continue }". K11, K12, B05, B06, B07.
#   a14-tolerance-5000     Get-OwnTree: that line's "-ge 1)" -> "-ge 5000)". B07.
#   a15-no-abs             Get-OwnTree: that line's "[Math]::Abs(($created - $r.StartTime).TotalMilliseconds)"
#                          -> "(($created - $r.StartTime).TotalMilliseconds)". B07.
#   a16-sparing-never      Get-OwnTree: "if ($SparingHolders -and (Test-HolderLine (Get-OwnCommandLine $c)))"
#                          -> "if ($SparingHolders -and $false)". C02, C05, D02.
#   a17-no-walk-time       Get-OwnTree: the line "if ($created -lt $up.Created) { continue }" removed. K06,
#                          K10, C06.
#   a18-stop-kills-pid-children  Stop-OwnTree: before its "$tree = @(Get-OwnTree ...", a line that kills every
#                          process of the snapshot whose parent is $PID. B05, B07, C03.
#   a19-stopwatch-id       Stop-Watch: "Stop-OwnTree -Roots $Process }" -> "Stop-OwnTree -Roots $Process.Id }". D01.
#   a20-keeperonly-id      Stop-KeeperOnly: "Stop-OwnTree -Roots $Process -SparingHolders" -> "Stop-OwnTree
#                          -Roots $Process.Id -SparingHolders". D02.
#   a21-waitwatch-id       Wait-Watch: "Stop-OwnTree -Roots $Process; return -999" -> "Stop-OwnTree -Roots
#                          $Process.Id; return -999". D03.
#   b01-mismatch-get-only-stop  Get-OwnTree: "if ([Math]::Abs(" on the root's line -> "if ($Caller -like
#                          'Stop-*' -and [Math]::Abs(". K11, K12.
#   b02-barepid-mixed      Stop-OwnTree: "foreach ($r in @($Roots)) { $null = Get-RootIdentity ..." prefixed by
#                          "if (@($Roots).Count -gt 1) { $Roots = @($Roots | ForEach-Object { if ($_ -is [int])
#                          { [Diagnostics.Process]::GetProcessById($_) } else { $_ } }) }; ". M01, M02, M03.
#   b03-start-kind         New-OwnRoot: "if ($StartTime.Kind -eq [DateTimeKind]::Unspecified)" -> "if
#                          ($StartTime.Kind -ne [DateTimeKind]::Utc)". B10 (the zone MUST NOT be UTC).
#   d01-runprocs-barepid   Stop-RunProcesses: "if ($roots.Count -gt 0) { Stop-OwnTree -Roots $roots }" -> "if
#                          ($roots.Count -gt 0) { foreach ($rt in $roots) { try { Stop-OwnTree -Roots
#                          @([Diagnostics.Process]::GetProcessById([int]$rt.Id)) } catch { } } }", each root
#                          ended by its PID alone, its creation time ignored (R13). D04.
#   d02-record-root-noop   Register-RecordRoot: "  if ($null -ne $r) { Register-OwnRoot $r }" -> "  if ($false)
#                          { Register-OwnRoot $r }": no holder record or launch result is ever a root (R12;
#                          R18, item 2). R01, R02, R03, R04.
#   e01-snapshot-throws    Get-ProcessSnapshot: "-Property ProcessId,ParentProcessId,CreationDate -ErrorAction
#                          Stop)" -> "-Property ProcessId,ParentProcessId,CreationDate -ErrorAction Stop); throw
#                          'A planted snapshot failure.'". S01, whose one outcome, nothing and no error, is the
#                          answer a failed snapshot read as no process would give (R18, item 4). Every fixture
#                          reads the snapshot, so every case that needs one fails too, untagged.
#   e02-snapshot-swallowed Get-ProcessSnapshot: its two lines "$s = @(Get-CimInstance -ClassName Win32_Process
#                          -Property ProcessId,ParentProcessId,CreationDate -ErrorAction Stop)" and "  if
#                          ($s.Count -eq 0) { throw 'Get-ProcessSnapshot read no process, so the snapshot
#                          failed.' }" -> the one line "$s = try { @(Get-CimInstance -ClassName Win32_Process
#                          -Property ProcessId,ParentProcessId,CreationDate -ErrorAction Stop) } catch { @() }":
#                          a failed read taken for no process, as the helper did before R18. S02.
#   f01-alive-no-start     Get-LiveStartTime: "$same = [Math]::Abs(($start - $r.StartTime).TotalMilliseconds) -lt 1"
#                          -> "$same = $true": any process at the root's PID reads alive, whatever its creation
#                          time. T03, T03b.
#   f02-alive-barepid      Test-Alive: "function Test-Alive($Root) { $null -ne" -> "function Test-Alive($Root) { if
#                          ($Root -is [int] -or ($Root -is [string] -and $Root -match '\A\d+\z')) { $Root =
#                          [Diagnostics.Process]::GetProcessById([int]$Root) }; $null -ne": a bare PID, an int or a
#                          string of digits, taken for the process that has it now. T04, T05.
#   f03-alive-any-root     Test-Alive: "(Get-LiveStartTime $Root 'Test-Alive')" -> "(Get-RootIdentity $Root
#                          'Test-Alive')": every root reads alive, its process running or not. T03, T03b, T06.
#   f04-alive-never        Get-LiveStartTime: "  if (-not $same) { return $null }" -> "  return $null": no root
#                          reads alive. T01, T02.
#   f05-alive-second       Get-LiveStartTime: "$same = [Math]::Abs(($start - $r.StartTime).TotalMilliseconds) -lt 1"
#                          -> "$same = [Math]::Abs(($start - $r.StartTime).TotalMilliseconds) -lt 1000": a root
#                          reads alive within a second of the live creation time, not within 1 ms. T03b.
#   g01-leftover-cmdline   Get-CaseLeftovers: "$leftSnap = @(Get-ProcessSnapshot)" -> "$leftSnap =
#                          @(Get-CimInstance -ClassName Win32_Process -Property
#                          ProcessId,ParentProcessId,CreationDate,CommandLine)". L08, L09.
#   g02-possibly-ended     Stop-RunProcesses: "Write-CaseLeftovers $left.PossiblyLeftBehind" -> the same, then
#                          "; foreach ($b in @($left.PossiblyLeftBehind)) { foreach ($pl in @($script:plantedLeftovers))
#                          { if ($null -ne $pl -and [int]$pl.Id -eq [int]$b.ProcessId -and [Math]::Abs(($pl.StartTime -
#                          $b.CreationDate.ToUniversalTime()).TotalMilliseconds) -lt 1) { try { $k =
#                          [Diagnostics.Process]::GetProcessById([int]$b.ProcessId); $null = $k.Handle; if
#                          ([Math]::Abs(($k.StartTime.ToUniversalTime() - $pl.StartTime).TotalMilliseconds) -lt 1) {
#                          $k.Kill() } } catch { } } } }": a possibly left behind process is ended, but only one the
#                          case planted, by its PID and creation time ($script:plantedLeftovers, which only the L
#                          cases set), and that process alone (the architect's condition 2). L05, L06, L14, L15.
#   g03-snapshot-empty     Get-CaseLeftovers: "$leftSnap = @(Get-ProcessSnapshot)" -> "$leftSnap = try {
#                          @(Get-ProcessSnapshot) } catch { @() }". L10.
#   g04-dead-root-from-min Get-OwnTree's dead-root walk: "Created = $r.WalkFrom" -> "Created = $(if ($Caller -ceq
#                          'Get-CaseLeftovers') { [DateTime]::MinValue } else { $r.WalkFrom })": for the
#                          classifier alone, which ends nothing, a dead pinned root's walk starts from the earliest
#                          time. L12.
#   g05-dead-root-unwalked Get-RootIdentity: "{ $pinned = $true }" -> "{ $pinned = $false }": a held pin no longer
#                          makes a root pinned. L03, L04.
#   g06-claim-not-root     Register-CapturedRoots: its claim line, "if ($null -ne $Capture -and [string]$kv.Key
#                          -cmatch '\Aboard-holder-launch\.([0-9a-f]{32})\.claim\z') { Register-ClaimRoot $Capture
#                          $Matches[1] }", removed. L01, L02, L03.
#   g07-claim-no-bound     Register-ClaimRoot: "$beforeClaim = $c -le $tClaim + 10000" -> "$beforeClaim = $c -le
#                          $tClaim + 10000 -or @($script:tracked | Where-Object { $null -ne $_ -and -not $_.HasExited
#                          -and $_.Id -eq $pin.Id }).Count -gt 0": the claim's bound is ignored, but only for a
#                          pinned process the case planted and still holds running ($script:tracked), so the root it
#                          makes, and its tree that Stop-RunProcesses ends, are the case's own. L07.
#   g08-check-uses-get-process  Get-CaseLeftovers: "$leftSnap = @(Get-ProcessSnapshot)" -> "$leftSnap =
#                          @(Get-Process | ForEach-Object { [pscustomobject]@{ ProcessId = $_.Id; ParentProcessId =
#                          $(if ($_.Parent) { $_.Parent.Id } else { 0 }); CreationDate = $(try { $_.StartTime } catch
#                          { $null }) } })". L09.
#   g09-unpinned-dead-root-walked  Get-OwnTree: "} elseif ($r.Pinned) {" -> "} elseif ($r.Pinned -or $Caller -ceq
#                          'Get-CaseLeftovers') {": for the classifier alone, which ends nothing, a dead root that
#                          was never pinned is walked. L06; L09 fails too, untagged, as it no longer finds the walk.
#   g10-no-pin-on-register Register-OwnRoot: "$pin = [AgentspaceTest.ProcessPin]::Open($r.Id)" -> "$pin = $null".
#                          L04.
#   g11-window-ignored     Get-CaseLeftovers: "$inWindow = $null -ne $from -and $born -ge $from.AddMilliseconds(-1)"
#                          -> "$inWindow = $true". L11.
#   g12-parent-reused-alive  Get-CaseLeftovers: "$parentGone = $null -eq $parent -or
#                          $parent.CreationDate.ToUniversalTime() -gt $born" -> "$parentGone = $null -eq $parent".
#                          L12.
#   g13-no-descendant-record  Get-ProcessSnapshot: the line "  Update-CaseDescendants $s -ReadAt ([DateTime]::UtcNow)"
#                          removed: nothing is recorded, so no orphan is tied. L14; L19 fails too, untagged, as it
#                          finds no record of D.
#   g14-warn-every-orphan  Get-CaseLeftovers: "$tied = @($script:caseDescendants[[int]$e.ParentProcessId] |
#                          Where-Object { $null -ne $_ -and $_.Created -le $born -and ($null -eq $_.Gone -or $born -le
#                          $_.Gone.AddMilliseconds(1)) }).Count -gt 0" -> "$tied = $true": every class (b) head is
#                          tied, and gets a warning line. L05, L06, L15, L16, L17; L19 fails too, untagged, as a
#                          record that went 2 ms before the orphan then ties it.
#   g15-tie-ignores-order  Get-CaseLeftovers: "$_.Created -le $born -and " -> "": a record created after the orphan
#                          ties it. L16.
#   g16-tie-ignores-gone   Get-CaseLeftovers: " -and ($null -eq $_.Gone -or $born -le $_.Gone.AddMilliseconds(1))"
#                          -> "": a record that went before the orphan was created ties it. L17; L19 fails too,
#                          untagged, as a record that went 2 ms before the orphan then ties it.
#   g17-count-nonzero-only Format-CaseLeftoverCount: "function Format-CaseLeftoverCount([int]$Count) {" -> the same,
#                          then " if ($Count -eq 0) { return }": a count of 0 prints no line. L18.
#   g18-gone-on-failed-read  Get-CaseLeftovers: "$leftSnap = @(Get-ProcessSnapshot)" -> "$leftSnap = try {
#                          @(Get-ProcessSnapshot) } catch { Update-CaseDescendants @(); throw }": a failed read marks
#                          every open record gone. L10.
#   g19-tie-tolerance-1s   Get-CaseLeftovers: "$born -le $_.Gone.AddMilliseconds(1)" -> "$born -le
#                          $_.Gone.AddSeconds(1)": a record that went up to a second before the orphan was created
#                          ties it. L19; L17 MAY fail too, untagged, as it does whenever ambient 2's ping was created
#                          within a second of D's Gone.
#   g20-reuse-gone-unset   Update-CaseDescendants: "elseif ($live.Ticks -ne $rec.Created.Ticks) { $rec.Gone = $live
#                          }" -> "elseif ($live.Ticks -ne $rec.Created.Ticks) { }": a record whose PID a process
#                          created at another time holds is never marked gone. L20.
#   g21-stop-reads-record  Stop-OwnTree: "foreach ($r in @($Roots)) { $null = Get-RootIdentity $r 'Stop-OwnTree' }"
#                          -> the same, then "; $null = $script:caseDescendants.Count": a function that ends
#                          processes names the record, reading its count and nothing else. L18.
#   Every g plant is run with -Case 'L*'. A g plant MAY change what the classifier, Get-CaseLeftovers, reports, and
#   MUST NOT make a stop path (Stop-OwnTree, Stop-RunProcesses) end a process that the case did not plant or that
#   no root ties to it (the architect's condition 2). Each, checked against that rule:
#   - g01, g03, g08, g11 and g12 change only Get-CaseLeftovers's own snapshot or its class (b) test, and it ends
#     nothing.
#   - g04 and g09 change Get-OwnTree's walk for the caller Get-CaseLeftovers alone; for Stop-OwnTree,
#     Get-RunProcesses and every other caller the walk is the head's.
#   - g05, g06 and g10 only take roots or pins away, so a stop path ends less, never more.
#   - g02 ends only a process in $script:plantedLeftovers, by its PID and creation time, and g07 makes a root only
#     of a process the case planted and still holds running ($script:tracked).
#   - g13 to g20 change only the recorder (Update-CaseDescendants, or the line that calls it), the classifier
#     (Get-CaseLeftovers's tie) or a print (Format-CaseLeftoverCount). None touches Stop-OwnTree, Get-OwnTree or a
#     caller of Get-OwnTree that ends a process, and the record is read by no function that ends one, so none of
#     them can end anything (E1.4-T01-S04, #0392; D144 C11).
#   - g21 adds one statement to Stop-OwnTree, after its roots are checked, that reads the record's count and discards
#     it. It changes no root, no snapshot and no walk, so Stop-OwnTree ends exactly what it ends at the head.
#   The only other end of a process here is the case's own cleanup (Stop-Tracked).
# The guard file's plants c06-self-differs and c07-self-badshape (R18, item 3) are edits to
# test-unmet-keeper-guard.ps1 and tag its checks; its header gives them.
# C01 is a control: no plant in the table reaches it (a16 spares nothing, so the root is still ended). L13 is a
# control too: a root that runs is walked whatever a g plant does to pins and dead roots.
#
# What it touches: a throwaway folder under $env:TEMP (conformance/keeper/keeper-common.ps1's
# Initialize-KeeperRun), the harness's child environment for it on every process, the fixture's stub, the WMI
# stand-in launcher and the wrapper .cmd files written beside it, the case homes' holder records, launch requests,
# claims, go files and launch result (R01 to R04, L01 to L18),
# and only the processes this run started and their children kept by the fixture's rule, each held by its
# Process object (a handle pins the PID) and ended through it in a finally, whatever a helper did. The
# real %USERPROFILE%\.agentspace, ~/.ssh, the CA and %LOCALAPPDATA%\localswim-v2 are never read, written,
# listed or hashed, and nothing prints a command line or a path.
#
# Output: PASS <check name>, FAIL <check name>: <reason>, then the count line, then one summary line; exit 0 when
# every check passed, 1 when any failed. Each run also prints one "Possibly left behind:" warning line by design,
# for L14's orphan, whose parent was one of the run's own processes (D144 C11). The count line, "<n> processes born
# in the window whose parent is gone could not be tied to the case; none was ended." ("1 process" when n is 1),
# counts the rest: L2b's holder (L05), L3b's ping (L06) and the console host of L3b's killed stub, L14 to L17's two
# ambient pings (L15 asserts the second) and their console hosts, and any other activity on the laptop whose parent
# ended in a case's window. None of them fails anything, and none is ended. A warning line beyond L14's on a busy
# laptop is a process whose parent's PID a recorded process of the run had (conformance.md's gap G1).
# Run:  pwsh -NoProfile -File conformance\keeper\test-keeper-helpers-scope.ps1 [-Case <wildcard on a case's ID>]
param([string]$Case = '*')
$ErrorActionPreference = 'Stop'

if (-not $IsWindows) {
  Write-Output 'SKIPPED conformance.md#the-harness: The keeper helpers are for Windows; this host is not Windows.'
  Write-Output '0 passed, 0 failed, 1 skipped'
  exit 2
}

# The real cmdlet, found before any function of this name exists and before the case's environment is set.
$script:cimReal = Get-Command -Name Get-CimInstance -CommandType Cmdlet

. (Join-Path $PSScriptRoot 'keeper-common.ps1')

# Every Process object a case holds. Each has its handle taken, which pins its PID, and each is one the case
# started or a child kept by the rule above (the rule is stated with the helpers below), so Stop-Tracked ends
# only the case's own processes. It and Stop-Tracked are defined before the try that follows, so a throw early
# in the try (Initialize-KeeperRun's refusal, say) leaves the closing finally's Stop-Tracked callable, and the
# first error is the one printed.
$script:tracked = [System.Collections.Generic.List[object]]::new()

# Ends every process the case holds, through its object, whatever a helper did. Leaves go first.
function Stop-Tracked {
  for ($i = $script:tracked.Count - 1; $i -ge 0; $i--) {
    $p = $script:tracked[$i]
    try { if (-not $p.HasExited) { $p.Kill() } } catch { }
  }
  foreach ($p in @($script:tracked)) { try { $null = $p.WaitForExit(10000) } catch { } }
}

# The run's folder is made inside this try, with everything after it down to the closing finally, so that the
# finally removes it whatever throws (D144 C10, #0391). The lines between are not indented, to keep the diff small.
try {
Initialize-KeeperRun

# ---- The recording stand-in for Get-CimInstance ----

$script:cimCalls = [System.Collections.Generic.List[object]]::new()
$script:cimRecording = $false
$script:cimInject = $null
$script:cimFail = ''
$script:injectedFailure = 'The process snapshot failed: a failure the check injected.'

# Forwards to the real cmdlet. While recording, it records each call's class, filter and property list, it
# passes an unfiltered snapshot through $script:cimInject when a case set one, and it throws $script:cimFail
# in place of an unfiltered read (the snapshot) when a case set that.
function Get-CimInstance {
  [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSAvoidOverwritingBuiltInCmdlets', '', Justification = 'A stand-in on purpose: the keeper''s helpers are to find it in place of the real one, which it calls.')]
  [CmdletBinding()]
  param([string]$ClassName, [string]$Filter, [string[]]$Property, [string]$Query, [string]$Namespace)
  if ($script:cimRecording) {
    $script:cimCalls.Add([pscustomobject]@{
        ClassName   = $ClassName
        HasFilter   = $PSBoundParameters.ContainsKey('Filter')
        Filter      = $Filter
        HasProperty = $PSBoundParameters.ContainsKey('Property')
        Property    = @($Property)
        Other       = (@($PSBoundParameters.Keys | Where-Object { $_ -notin 'ClassName', 'Filter', 'Property', 'ErrorAction' }) -join ',')
      })
  }
  if ($script:cimRecording -and $script:cimFail -and -not $PSBoundParameters.ContainsKey('Filter')) { throw $script:cimFail }
  $result = & $script:cimReal @PSBoundParameters
  if ($script:cimRecording -and $null -ne $script:cimInject -and -not $PSBoundParameters.ContainsKey('Filter')) { $result = @(& $script:cimInject @($result)) }
  $result
}

# Runs the body with recording on and returns what it produced, the message of the error it raised (or
# $null) and the calls it made. -Fail makes every snapshot read in the body throw that message.
function Invoke-Recorded([scriptblock]$Body, $Inject = $null, [string]$Fail = '') {
  $script:cimCalls.Clear()
  $script:cimInject = $Inject
  $script:cimFail = $Fail
  $script:cimRecording = $true
  $out = @()
  $err = $null
  try { $out = @(& $Body) } catch { $err = [string]$_.Exception.Message } finally { $script:cimRecording = $false; $script:cimInject = $null; $script:cimFail = '' }
  [pscustomobject]@{ Output = $out; Error = $err; Calls = @($script:cimCalls.ToArray()) }
}

# ---- The adapter: the pinned parameters when the helper has them, main's shape when it has not ----

function Test-HasParameter([string]$Function, [string]$Name) {
  $c = Get-Command -Name $Function -CommandType Function -ErrorAction SilentlyContinue
  [bool]($c -and $c.Parameters.ContainsKey($Name))
}

function Invoke-ScopedHolders($Root) {
  if (Test-HasParameter 'Get-HolderProcesses' 'Root') { Get-HolderProcesses -Root $Root } else { Get-HolderProcesses }
}

function Invoke-ScopedRun($Root) {
  if (Test-HasParameter 'Get-RunProcesses' 'Root') { Get-RunProcesses -Root $Root } else { Get-RunProcesses }
}

function New-ScopeRoot([int]$ProcessId, [datetime]$StartTime) {
  if (Get-Command -Name New-OwnRoot -CommandType Function -ErrorAction SilentlyContinue) { New-OwnRoot -Id $ProcessId -StartTime $StartTime }
  else { [pscustomobject]@{ Id = $ProcessId; StartTime = $StartTime } }
}

# Test-Alive with the root as it is when the helper takes a root; with main's shape, a PID, when it does not: a
# Process or New-OwnRoot root's Id, and a bare PID as it is. $Root is a Process object, a New-OwnRoot object, an
# int or a string of digits.
function Invoke-ScopedAlive($Root) {
  if (Test-HasParameter 'Test-Alive' 'Root') { return (Test-Alive $Root) }
  if ($null -ne $Root -and -not ($Root -is [string]) -and $null -ne $Root.PSObject.Properties['Id']) { Test-Alive ([int]$Root.Id) } else { Test-Alive $Root }
}

# What Test-Alive answered for a root, through the adapter: Alive, and Threw with the error's Message when it threw.
function Read-ScopedAlive($Root) {
  try { [pscustomobject]@{ Alive = [bool](Invoke-ScopedAlive $Root); Threw = $false; Message = '' } }
  catch { [pscustomobject]@{ Alive = $false; Threw = $true; Message = [string]$_.Exception.Message } }
}

# $Roots is an array of Process objects, New-OwnRoot objects, ints or strings of digits.
function Invoke-ScopedStop($Roots, [switch]$SparingHolders) {
  if (Test-HasParameter 'Stop-OwnTree' 'Roots') {
    if ($SparingHolders) { Stop-OwnTree -Roots $Roots -SparingHolders } else { Stop-OwnTree -Roots $Roots }
  } else {
    $ids = @($Roots | ForEach-Object { if ($null -ne $_.PSObject.Properties['Id']) { [int]$_.Id } else { [int]$_ } })
    if ($SparingHolders) { Stop-OwnTree $ids -SparingHolders } else { Stop-OwnTree $ids }
  }
}

# ---- Processes ----
#
# THE FIXTURE'S OWN RULE (R18, item 1), the rule it checks the helpers against. It reads every process only
# through keeper-common.ps1's snapshot (Get-ProcessSnapshot: ProcessId, ParentProcessId and CreationDate),
# never a command line or an image path. A process is a child of one the case holds only when the snapshot
# names the holder's PID as its parent, the holder's own entry matches its start time within 1 ms, and the
# child was created no earlier than the holder: an older process whose dead parent's PID the holder reused
# is never taken. A child is opened by GetProcessById, its handle taken, and kept only when its StartTime
# matches the snapshot's CreationDate within 1 ms; otherwise it is let go, unended. A command line is read
# only of the fixture's own processes, one at a time, through Get-OwnCommandLine (a read by its PID of
# ProcessId, CreationDate and CommandLine, used only when that creation time is the snapshot's). These
# reads are made outside Invoke-Recorded, so the stand-in records none of them.

# The snapshot entry of a process the case holds: its PID with a creation time within 1 ms of the Process
# object's start time, or $null.
function Get-ScopeEntry($Process, [object[]]$Snapshot) {
  $start = $Process.StartTime.ToUniversalTime()
  @($Snapshot | Where-Object { $null -ne $_ -and $null -ne $_.CreationDate -and [int]$_.ProcessId -eq $Process.Id -and [Math]::Abs(($_.CreationDate.ToUniversalTime() - $start).TotalMilliseconds) -lt 1 }) | Select-Object -First 1
}

# The children of a process the case holds, as snapshot entries: each names its PID as the parent and was
# created no earlier than it. None when the snapshot holds no entry for the parent with its start time.
function Get-ScopeKids($Parent, [object[]]$Snapshot) {
  $up = Get-ScopeEntry $Parent $Snapshot
  if ($null -eq $up) { return @() }
  $born = $up.CreationDate.ToUniversalTime()
  @($Snapshot | Where-Object { $null -ne $_ -and $null -ne $_.CreationDate -and [int]$_.ParentProcessId -eq $Parent.Id -and [int]$_.ProcessId -ne $Parent.Id -and $_.CreationDate.ToUniversalTime() -ge $born })
}

# A child found by Get-ScopeKids, as a Process object with its handle taken, kept only when its start time
# matches the entry's creation time within 1 ms; $null otherwise, and nothing is kept or ended.
function Open-ScopeProcess($Entry) {
  try { $p = [Diagnostics.Process]::GetProcessById([int]$Entry.ProcessId) } catch { return $null }
  $same = $false
  try { $null = $p.Handle; $same = [Math]::Abs(($p.StartTime.ToUniversalTime() - $Entry.CreationDate.ToUniversalTime()).TotalMilliseconds) -lt 1 } catch { $same = $false }
  if (-not $same) { $p.Dispose(); return $null }
  $script:tracked.Add($p)
  $p
}

# The command line of a process the case holds, read through its snapshot entry (Get-OwnCommandLine); ''
# when the snapshot holds no entry for it with its start time.
function Get-ScopeCommandLine($Process) {
  $e = Get-ScopeEntry $Process @(Get-ProcessSnapshot)
  if ($null -eq $e) { '' } else { Get-OwnCommandLine $e }
}

# True when a command line is the kind of child the fixture waits for: ping (Test-PingLine) or cmd.
function Test-ScopeKind([string]$CommandLine, [string]$Kind) {
  if ($Kind -ceq 'ping') { Test-PingLine $CommandLine } else { [bool]($CommandLine -match '(?i)\A"?[^"\s]*\bcmd(\.exe)?"?\s') }
}

# The child of a process the case holds whose command line is of the kind given (ping or cmd), as a Process
# object kept by the rule above; throws when none appears. A console's own host process is a child too, and
# is never of either kind.
function Wait-ScopeKid($Parent, [ValidateSet('ping', 'cmd')][string]$Kind) {
  $box = @{ Kid = $null }
  $null = Wait-Until {
    foreach ($e in @(Get-ScopeKids $Parent @(Get-ProcessSnapshot))) {
      if (-not (Test-ScopeKind (Get-OwnCommandLine $e) $Kind)) { continue }
      $k = Open-ScopeProcess $e
      if ($null -ne $k) { $box.Kid = $k; return $true }
    }
    $false
  } 30 $Parent
  if ($null -eq $box.Kid) { throw "No $Kind child of a process this case started appeared." }
  $box.Kid
}

# The fixture's holder-shaped program: a .cmd in the run's folder that waits about 5 minutes and ends on its
# own, so that a child the fixture could not keep (a fixture that failed part way) outlives the run by
# minutes at most. Started with the holder's arguments, its cmd.exe's command line is a holder's.
$script:scopeStub = Join-Path $temp 'scope-stub.cmd'
[IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $script:scopeStub), ((@('@echo off', 'REM A holder-shaped stand-in (a program outside agentspace) used by a conformance check. See docs/conformance.md.', 'ping -n 300 127.0.0.1 >nul') -join "`r`n") + "`r`n"))

# The WMI stand-in launcher (#0309, pin note P10): a pwsh script in the run's folder that a case starts through
# WMI's Win32_Process.Create, so that its parent is a WMI host and never the case, as a keeper's launcher is. A
# WMI-born process gets the logon environment, so every path is an argument. It uses .NET alone, so that it
# loads no module. Modes: claim-hang creates the claim in create-new mode, "launcher <its PID>" and a line
# feed, then sleeps; claim-holder claims, starts the fixture's stub with the holder's arguments through cmd.exe,
# waits for the go file and exits; noclaim-holder does the same without the claim. It ends on its own within 5
# minutes whatever happens, and so does the stub it starts.
$script:wmiLauncher = Join-Path $temp 'scope-wmi-launcher.ps1'
$wmiLauncherLines = @(
  '# A launcher stand-in (a program outside agentspace) used by a conformance check. See docs/conformance.md.'
  'param([string]$Mode, [string]$Claim, [string]$Stub, [string]$Alias, [string]$Go)'
  '$ErrorActionPreference = ''Stop'''
  '$deadline = [DateTime]::UtcNow.AddMinutes(5)'
  'if ($Mode -ne ''noclaim-holder'') {'
  '  $fs = [IO.FileStream]::new($Claim, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)'
  '  try { $b = [Text.UTF8Encoding]::new($false).GetBytes("launcher $PID`n"); $fs.Write($b, 0, $b.Length) } finally { $fs.Dispose() }'
  '}'
  'if ($Mode -ne ''claim-hang'') {'
  '  $si = [Diagnostics.ProcessStartInfo]::new([IO.Path]::Combine([Environment]::SystemDirectory, ''cmd.exe''))'
  '  $si.Arguments = ''/d /c ""'' + $Stub + ''" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 '' + $Alias + ''"'''
  '  $si.UseShellExecute = $false'
  '  $si.CreateNoWindow = $true'
  '  $null = [Diagnostics.Process]::Start($si)'
  '}'
  'while ([DateTime]::UtcNow -lt $deadline) {'
  '  if ($Mode -ne ''claim-hang'' -and [IO.File]::Exists($Go)) { break }'
  '  [Threading.Thread]::Sleep(100)'
  '}'
)
[IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $script:wmiLauncher), (($wmiLauncherLines -join "`r`n") + "`r`n"))

# A holder-shaped process the case starts itself: the fixture's stub with the holder's arguments.
function Start-ScopeStub([string]$Alias) {
  $p = Start-Process -FilePath $script:scopeStub -ArgumentList @('-N', '-o', 'ExitOnForwardFailure=yes', '-o', 'ConnectTimeout=120', $Alias) -PassThru -WindowStyle Hidden
  $null = $p.Handle
  $script:tracked.Add($p)
  $p
}

function New-Tag { [guid]::NewGuid().ToString('N').Substring(0, 8) }

# A decoy and the ping it runs.
function New-DecoyFixture {
  $decoy = Start-ScopeStub ('scope-decoy-' + (New-Tag))
  $ping = Wait-ScopeKid $decoy 'ping'
  if (-not (Test-HolderLine (Get-ScopeCommandLine $decoy))) { throw 'The decoy is not holder-shaped, so the check cannot show it ignored.' }
  [pscustomobject]@{ Decoy = $decoy; DecoyPing = $ping; Root = $null; Inner = $null; InnerPing = $null; TreeIds = @() }
}

# A decoy, started first so that it is older than the root, then a root whose command line is no holder's
# and whose one child is: a wrapper .cmd that runs the stub in a cmd.exe of its own, which runs the ping.
function New-TreeFixture {
  $f = New-DecoyFixture
  $tag = New-Tag
  $wrapper = Join-Path $temp "scope-root-$tag.cmd"
  $body = ('@echo off', "cmd /d /c `"`"$($script:scopeStub)`" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 scope-holder-$tag`"") -join "`r`n"
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $wrapper), $body + "`r`n")
  $root = Start-Process -FilePath $wrapper -PassThru -WindowStyle Hidden
  $null = $root.Handle
  $script:tracked.Add($root)
  $inner = Wait-ScopeKid $root 'cmd'
  $innerPing = Wait-ScopeKid $inner 'ping'
  if (Test-HolderLine (Get-ScopeCommandLine $root)) { throw 'The root is holder-shaped, so the check cannot tell it from its child.' }
  if (-not (Test-HolderLine (Get-ScopeCommandLine $inner))) { throw 'The root''s child is not holder-shaped.' }
  $f.Root = $root; $f.Inner = $inner; $f.InnerPing = $innerPing
  $f.TreeIds = @(Get-ScopeTreeIds $root)
  $f
}

# The root and everything below it, by the rule above: from the snapshot, each process whose parent is in
# the tree and that was created no earlier than that parent.
function Get-ScopeTreeIds($Root) {
  $snap = @(Get-ProcessSnapshot)
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add([int]$Root.Id)
  $up = Get-ScopeEntry $Root $snap
  if ($null -eq $up) { return @($ids) }
  $walk = [System.Collections.Generic.List[object]]::new()
  $walk.Add([pscustomobject]@{ Id = [int]$Root.Id; Born = $up.CreationDate.ToUniversalTime() })
  for ($i = 0; $i -lt $walk.Count; $i++) {
    foreach ($c in $snap) {
      if ($null -eq $c -or $null -eq $c.CreationDate -or [int]$c.ParentProcessId -ne $walk[$i].Id -or $ids.Contains([int]$c.ProcessId)) { continue }
      $born = $c.CreationDate.ToUniversalTime()
      if ($born -lt $walk[$i].Born) { continue }
      $ids.Add([int]$c.ProcessId)
      $walk.Add([pscustomobject]@{ Id = [int]$c.ProcessId; Born = $born })
    }
  }
  @($ids)
}

# A rewrite of an unfiltered snapshot: the decoy, with its real creation time, reported as a child of the
# root. It is older than the root, which is a reused PID's signature, so a walk that checks creation time
# leaves it out.
function New-InjectBlock([int]$DecoyId, [int]$RootId) {
  {
    param($records)
    foreach ($r in @($records)) {
      if ([int]$r.ProcessId -eq $DecoyId) {
        $o = [ordered]@{}
        foreach ($property in $r.CimInstanceProperties) { $o[$property.Name] = $property.Value }
        $o['ParentProcessId'] = [uint32]$RootId
        [pscustomobject]$o
      } else { $r }
    }
  }.GetNewClosure()
}

# A process that was ended by a helper may still read as running for a moment: wait before reading a
# survivor, and wait on the exit of one that must be gone.
function Wait-Settled { Start-Sleep -Milliseconds 800 }
function Test-Survived($Process) { -not $Process.HasExited }
function Test-Ended($Process) { $Process.WaitForExit(10000) }

# ---- The plants of #0309 (E1.3-T01-S02; the pin note P10) ----

# Every WMI stand-in launcher a case started, as New-OwnRoot with the creation time the case read through its
# own Process object; H02 reads each not alive at the end of the run. And the processes the L cases planted as
# possibly left behind, by PID and creation time: the plant g02-possibly-ended ends only those.
$script:wmiStandIns = [System.Collections.Generic.List[object]]::new()
$script:plantedLeftovers = @()

# Writes a launch request into the case's state folder, as the pass does before its launcher is created, and
# returns its token. Its body ends in a line feed, so the case's watcher keeps it with its creation time.
function Write-ScopeRequest {
  $token = [guid]::NewGuid().ToString('N')
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "board-holder-launch.$token.json")), "{}`n")
  $token
}

# Starts the WMI stand-in launcher in a mode, for a request's token. The case reads the time before and after
# the call, and keeps the PID WMI returns only when the process it opens there, with its handle taken, was
# created inside that bracket, within 1 ms; otherwise the fixture fails, and nothing is kept or ended (the
# stand-in ends on its own within 5 minutes). Returns the Process object, the token, the claim's path and the
# go file's path.
function Start-WmiLauncher([ValidateSet('claim-hang', 'claim-holder', 'noclaim-holder')][string]$Mode, [string]$Token) {
  $claim = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "board-holder-launch.$Token.claim")
  $go = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "scope-go.$Token")
  $line = '"' + (Join-Path $PSHOME 'pwsh.exe') + '" -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $script:wmiLauncher + '" -Mode ' + $Mode + ' -Claim "' + $claim + '" -Stub "' + $script:scopeStub + '" -Alias scope-wmi-' + (New-Tag) + ' -Go "' + $go + '"'
  $startup = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }
  $before = [DateTime]::UtcNow
  $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $line; ProcessStartupInformation = $startup }
  $after = [DateTime]::UtcNow
  if ($r.ReturnValue -ne 0) { throw "WMI did not create the stand-in launcher: it returned $($r.ReturnValue)." }
  try { $p = [Diagnostics.Process]::GetProcessById([int]$r.ProcessId); $null = $p.Handle; $start = $p.StartTime.ToUniversalTime() }
  catch { throw 'The stand-in launcher could not be opened at the PID WMI returned, so nothing is kept or ended.' }
  if ($start -lt $before.AddMilliseconds(-1) -or $start -gt $after.AddMilliseconds(1)) { $p.Dispose(); throw 'The process at the PID WMI returned was not created during the call, so nothing is kept or ended.' }
  $script:tracked.Add($p)
  $script:wmiStandIns.Add((New-OwnRoot -Id $p.Id -StartTime $start))
  [pscustomobject]@{ Process = $p; Token = $Token; Claim = $claim; Go = $go }
}

# Waits until the case's watcher has kept a token's claim, which it pins at that moment; throws after 30 seconds.
function Wait-ClaimKept([string]$Token) {
  $name = "board-holder-launch.$Token.claim"
  $kept = Wait-Until { @($script:resultCaptures | Where-Object { @($_.Snapshot() | Where-Object { $_.Key -ceq $name }).Count -gt 0 }).Count -gt 0 } 30
  if (-not $kept) { throw 'The case''s watcher did not keep the claim within 30 seconds.' }
}

# Lets a holder stand-in's launcher go, and waits for it to exit.
function Stop-WmiLauncher($Launcher) {
  [IO.File]::WriteAllText($Launcher.Go, "go`n")
  if (-not $Launcher.Process.WaitForExit(30000)) { throw 'A stand-in launcher did not exit within 30 seconds of its go file.' }
}

# Kills a stub the case started, alone (its Process object's Kill, never its tree), and waits for its exit, so
# that its ping is left with a parent that is gone.
function Stop-ScopeStubAlone($Stub) {
  $Stub.Kill()
  if (-not $Stub.WaitForExit(10000)) { throw 'A stub the case killed did not exit within 10 seconds.' }
}

# Writes another host's holder record, board-holder.<name>.json, with a stub's PID and its creation time as the
# records write them; the run reads it as a root (Update-RunRoots) the next time it gathers its roots.
function Write-NamedRecord([string]$Name, $Process) {
  $text = [ordered]@{ pid = $Process.Id; process_started_at = (Format-Utc $Process.StartTime); lease_id = (Get-TestId 'f'); alias = (Get-TestAlias 'f') } | ConvertTo-Json -Compress
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "board-holder.$Name.json")), $text + "`n")
}

# The count of the run's roots that name a process the case holds, with its creation time within 1 ms.
function Get-HeldRootCount($Process) {
  $start = $Process.StartTime.ToUniversalTime()
  @(Get-RunRoots | Where-Object { [int]$_.Id -eq $Process.Id -and [Math]::Abs(($_.StartTime - $start).TotalMilliseconds) -lt 1 }).Count
}

# True when entries (snapshot entries, or Get-CaseLeftovers groups) hold the process the case holds, by its PID and
# its creation time within 1 ms.
function Test-HoldsProcess($Entries, $Process) {
  $start = $Process.StartTime.ToUniversalTime()
  @($Entries | Where-Object { $null -ne $_ -and $null -ne $_.CreationDate -and [int]$_.ProcessId -eq $Process.Id -and [Math]::Abs(($_.CreationDate.ToUniversalTime() - $start).TotalMilliseconds) -lt 1 }).Count -gt 0
}

# True when a group of Get-CaseLeftovers names the process the case holds, as its head or below it.
function Test-GroupsName($Groups, $Process) {
  (Test-HoldsProcess $Groups $Process) -or @($Groups | Where-Object { $null -ne $_ -and @($_.Below) -contains $Process.Id }).Count -gt 0
}

# The warning lines Stop-RunProcesses printed for the process the case holds, by its PID and creation time.
function Get-ReportCount($Process) {
  $start = $Process.StartTime.ToUniversalTime()
  @($script:caseLeftoverReports | Where-Object { $_.ProcessId -eq $Process.Id -and [Math]::Abs(($_.CreationDate - $start).TotalMilliseconds) -lt 1 -and $_.Line.StartsWith("Possibly left behind: PID $($Process.Id), ", [StringComparison]::Ordinal) }).Count
}

# The entries of the run's counted set (keeper-common.ps1's $script:caseLeftoverCounted, "<PID>|<ticks>") for the
# process the case holds, by its PID and creation time within 1 ms (E1.4-T01-S04, #0392).
function Get-CountedCount($Process) {
  $start = $Process.StartTime.ToUniversalTime()
  @($script:caseLeftoverCounted | Where-Object {
      $parts = ([string]$_) -split '\|'
      $parts.Count -eq 2 -and [int]$parts[0] -eq $Process.Id -and [Math]::Abs(([long]$parts[1] - $start.Ticks) / 10000.0) -lt 1
    }).Count
}

# The groups of Get-CaseLeftovers whose head is the process the case holds, by its PID and creation time within 1 ms.
function Get-HeadGroups($Groups, $Process) {
  $start = $Process.StartTime.ToUniversalTime()
  @($Groups | Where-Object { $null -ne $_ -and $null -ne $_.CreationDate -and [int]$_.ProcessId -eq $Process.Id -and [Math]::Abs(($_.CreationDate.ToUniversalTime() - $start).TotalMilliseconds) -lt 1 })
}

# The run's record of its own processes, its Gone marks, its counted set and its warning lines, as one text, so that
# a case can show a failed read changed none of them (L10; E1.4-T01-S04, #0392). Read, never written.
function Get-LeftoverStateText {
  $records = @(foreach ($k in @($script:caseDescendants.Keys | Sort-Object)) {
      foreach ($r in @($script:caseDescendants[$k])) { "$k|$($r.Created.Ticks)|$(if ($null -eq $r.Gone) { '-' } else { $r.Gone.Ticks })" }
    })
  ($records -join ';') + '#' + (@($script:caseLeftoverCounted | Sort-Object) -join ';') + '#' + $script:caseLeftoverReports.Count
}

# The number of records of the run's own processes, and of those not yet gone, for a case's reason.
function Get-LeftoverStateCounts {
  $all = @(foreach ($k in @($script:caseDescendants.Keys)) { @($script:caseDescendants[$k]) })
  [pscustomobject]@{ Records = $all.Count; Open = @($all | Where-Object { $null -eq $_.Gone }).Count; Counted = $script:caseLeftoverCounted.Count }
}

# A failing verdict when a recorded Get-CaseLeftovers call raised an error or did not return one object; nothing
# when it did.
function Get-LeftVerdict($Rec, $Out) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('Get-CaseLeftovers raised an error: ' + (Format-Text $Rec.Error)) }
  if ($null -eq $Out) { return New-Verdict $false "Get-CaseLeftovers returned $($Rec.Output.Count) objects, not one." }
}

# A rewrite of an unfiltered snapshot (New-InjectBlock's way): each PID in $Parents gets the parent PID given.
function New-ParentInjectBlock([hashtable]$Parents) {
  {
    param($records)
    foreach ($r in @($records)) {
      if (-not $Parents.ContainsKey([int]$r.ProcessId)) { $r; continue }
      $o = [ordered]@{}
      foreach ($property in $r.CimInstanceProperties) { $o[$property.Name] = $property.Value }
      $o['ParentProcessId'] = [uint32]$Parents[[int]$r.ProcessId]
      [pscustomobject]$o
    }
  }.GetNewClosure()
}

# ---- Reading the recorded calls ----

function Get-PropertyNames($Call) {
  @($Call.Property | ForEach-Object { [string]$_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}

function Test-SameSet($A, $B) {
  $x = @($A | ForEach-Object { ([string]$_).ToLowerInvariant() } | Sort-Object -Unique)
  $y = @($B | ForEach-Object { ([string]$_).ToLowerInvariant() } | Sort-Object -Unique)
  ($x -join ',') -ceq ($y -join ',')
}

# True when the call reads command lines: it names CommandLine or ExecutablePath or *, or names no
# property at all, which reads every one.
function Test-AsksCommandLine($Call) {
  if (-not $Call.HasProperty) { return $true }
  $names = @(Get-PropertyNames $Call | ForEach-Object { $_.ToLowerInvariant() })
  [bool]($names -contains 'commandline' -or $names -contains 'executablepath' -or $names -contains '*')
}

# The PID of a "ProcessId=<n>" filter, or $null for any other filter or none.
function Get-FilterPid($Call) {
  if ($Call.HasFilter -and $Call.Filter -match '\A\s*ProcessId\s*=\s*(\d+)\s*\z') { [int]$Matches[1] } else { $null }
}

function Get-ResultPid($Item) {
  if ($null -ne $Item.PSObject.Properties['ProcessId']) { [int]$Item.ProcessId }
  elseif ($null -ne $Item.PSObject.Properties['Id']) { [int]$Item.Id }
  else { [int]$Item }
}

function Get-ResultPids($Recorded) { @($Recorded.Output | ForEach-Object { Get-ResultPid $_ } | Sort-Object -Unique) }

# ---- Cases ----

function Test-Selected([string]$Id) { $Id -like $Case -or $Id -like "$Case[a-z]" }

function New-Verdict([bool]$Ok, [string]$Why = '') { [pscustomobject]@{ Ok = $Ok; Why = $Why } }

function Format-Text([string]$Text, [int]$Max = 120) {
  $m = ConvertTo-ConformanceMasked $Text
  if ($m.Length -gt $Max) { $m.Substring(0, $Max) } else { $m }
}

# $Plants is 'control', or the ids of the plants the case is meant to fail on, as <id>-<name>.
function Invoke-ScopeCase([string]$Id, [string[]]$Plants, [string]$Title, [scriptblock]$Body) {
  if (-not (Test-Selected $Id)) { return }
  $tag = if (@($Plants).Count -eq 1 -and $Plants[0] -ceq 'control') { '[control]' }
  elseif (@($Plants).Count -eq 1) { "(plant $($Plants[0]))" }
  else { "(plants $(@($Plants) -join ', '))" }
  $name = "conformance.md#the-harness: $Id $Title $tag"
  $v = $null
  try { $v = @(& $Body) | Select-Object -Last 1 } catch { $v = New-Verdict $false ('The case raised an error: ' + (Format-Text $_.Exception.Message)) }
  if ($null -eq $v -or $v -isnot [pscustomobject] -or $null -eq $v.PSObject.Properties['Ok']) { $v = New-Verdict $false 'The case returned no verdict.' }
  if ($v.Ok) { Write-ConformanceResult -Name $name -Status PASS }
  else { Write-ConformanceResult -Name $name -Status FAIL -Reason $v.Why }
}

# A fixture that could not be made fails every case that needs it, by its reason.
function Get-FixtureVerdict($Fixture) { if ($Fixture.Error) { New-Verdict $false ('The fixture was not made: ' + $Fixture.Error) } }

function New-FixtureOrError([scriptblock]$Make) {
  try { $f = & $Make; $f | Add-Member -NotePropertyName Error -NotePropertyValue $null -Force; $f }
  catch { [pscustomobject]@{ Error = (Format-Text $_.Exception.Message) } }
}

function Format-Pids($Pids) { if (@($Pids).Count -eq 0) { 'none' } else { (@($Pids) -join ', ') } }

# Shared checks over one recorded call.
function Test-SnapshotProps($Rec) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $snap = @($Rec.Calls | Where-Object { -not $_.HasFilter })
  $bad = @($snap | Where-Object { -not $_.HasProperty -or -not (Test-SameSet (Get-PropertyNames $_) @('ProcessId', 'ParentProcessId', 'CreationDate')) })
  New-Verdict ($snap.Count -ge 1 -and $bad.Count -eq 0) "Snapshot calls without a filter: $($snap.Count); of them, asking for any other properties or for no list: $($bad.Count)."
}
function Test-CommandLineReads($Rec, $Fixture) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $askers = @($Rec.Calls | Where-Object { Test-AsksCommandLine $_ })
  $pids = @($askers | ForEach-Object { Get-FilterPid $_ })
  $unfiltered = @($askers | Where-Object { $null -eq (Get-FilterPid $_) }).Count
  $outside = @($pids | Where-Object { $null -ne $_ -and $Fixture.TreeIds -notcontains $_ }).Count
  $decoyNamed = @($pids | Where-Object { $_ -eq $Fixture.Decoy.Id }).Count
  New-Verdict ($askers.Count -ge 1 -and $unfiltered -eq 0 -and $outside -eq 0 -and $pids -contains $Fixture.Inner.Id) "Calls that read command lines: $($askers.Count); with no single PID in the filter: $unfiltered; for a PID outside the root's tree: $outside; naming the decoy: $decoyNamed; one for the root's holder: $($pids -contains $Fixture.Inner.Id)."
}
# For a finder that needs no command line (Get-RunProcesses): it MAY read none, and a read it makes MUST be
# by the PID of one process in the root's tree.
function Test-CommandLineReadsAtMostTree($Rec, $Fixture) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $askers = @($Rec.Calls | Where-Object { Test-AsksCommandLine $_ })
  $pids = @($askers | ForEach-Object { Get-FilterPid $_ })
  $unfiltered = @($askers | Where-Object { $null -eq (Get-FilterPid $_) }).Count
  $outside = @($pids | Where-Object { $null -ne $_ -and $Fixture.TreeIds -notcontains $_ }).Count
  New-Verdict ($unfiltered -eq 0 -and $outside -eq 0) "Calls that read command lines: $($askers.Count); with no single PID in the filter: $unfiltered; for a PID outside the root's tree: $outside."
}
function Test-CommandLineProps($Rec) {
  if ($null -ne $Rec.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $Rec.Error)) }
  $filtered = @($Rec.Calls | Where-Object { $_.HasFilter })
  $bad = @($filtered | Where-Object { -not $_.HasProperty -or -not (Test-SameSet (Get-PropertyNames $_) @('ProcessId', 'CreationDate', 'CommandLine')) })
  New-Verdict ($filtered.Count -ge 1 -and $bad.Count -eq 0) "Filtered calls: $($filtered.Count); of them, asking for other properties or for no list: $($bad.Count)."
}


$leftBehind = -1
  $null = New-CaseHome

  # ---- The finders: Get-HolderProcesses and Get-RunProcesses ----
  if ($Case -eq '*' -or $Case -like 'K*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    $recH = $recHInject = $recR = $recRInject = $recHOwn = $recHStale = $recRStale = $null
    if (-not $fx.Error) {
      # A root for the tree's own PID whose creation time is an hour before the live one: a reused PID's signature.
      $staleRoot = New-ScopeRoot $fx.Root.Id $fx.Root.StartTime.ToUniversalTime().AddHours(-1)
      $recHStale = Invoke-Recorded { Invoke-ScopedHolders $staleRoot }
      $recRStale = Invoke-Recorded { Invoke-ScopedRun $staleRoot }
      $inject = New-InjectBlock $fx.Decoy.Id $fx.Root.Id
      $recH = Invoke-Recorded { Invoke-ScopedHolders $fx.Root }
      $ownRoot = New-ScopeRoot $fx.Root.Id $fx.Root.StartTime.ToUniversalTime()
      $recHOwn = Invoke-Recorded { Invoke-ScopedHolders $ownRoot }
      $recHInject = Invoke-Recorded { Invoke-ScopedHolders $fx.Root } $inject
      $recR = Invoke-Recorded { Invoke-ScopedRun $fx.Root }
      $recRInject = Invoke-Recorded { Invoke-ScopedRun $fx.Root } $inject
    }

    Invoke-ScopeCase 'K01' @('a06-holder-from-pid') 'Get-HolderProcesses with a root returns the root''s holder and nothing else' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recH.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recH.Error)) }
      $got = Get-ResultPids $recH
      New-Verdict (($got -join ',') -ceq "$($fx.Inner.Id)") "Expected only the root's holder, $($fx.Inner.Id). Returned: $(Format-Pids $got). The decoy, $($fx.Decoy.Id), returned: $($got -contains $fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K02' @('a06-holder-from-pid', 'a08-holder-process-roots-only') 'Get-HolderProcesses with a New-OwnRoot root returns the root''s holder and nothing else' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHOwn.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHOwn.Error)) }
      $got = Get-ResultPids $recHOwn
      New-Verdict (($got -join ',') -ceq "$($fx.Inner.Id)") "Expected only the root's holder, $($fx.Inner.Id). Returned: $(Format-Pids $got). The decoy, $($fx.Decoy.Id), returned: $($got -contains $fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K03' @('a01-snap-cmdline', 'a02-snap-noprops', 'a04-cmdline-unfiltered') 'Get-HolderProcesses reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recH
    }
    Invoke-ScopeCase 'K04' @('a01-snap-cmdline', 'a02-snap-noprops', 'a04-cmdline-unfiltered', 'a06-holder-from-pid') 'Get-HolderProcesses reads a command line only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReads $recH $fx
    }
    Invoke-ScopeCase 'K05' @('a04-cmdline-unfiltered', 'a05-cmdline-execpath') 'Get-HolderProcesses''s per-process read asks for exactly ProcessId, CreationDate and CommandLine' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineProps $recH
    }
    Invoke-ScopeCase 'K06' @('a17-no-walk-time') 'Get-HolderProcesses does not return a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHInject.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHInject.Error)) }
      $got = Get-ResultPids $recHInject
      New-Verdict ($got -notcontains $fx.Decoy.Id) "The decoy, $($fx.Decoy.Id), older than the root and reported as its child, was returned. Returned: $(Format-Pids $got)."
    }
    Invoke-ScopeCase 'K07' @('a07-run-from-pid') 'Get-RunProcesses with a root returns the root''s holder and nothing outside its tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recR.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recR.Error)) }
      $got = Get-ResultPids $recR
      $outside = @($got | Where-Object { $fx.TreeIds -notcontains $_ })
      New-Verdict ($got -contains $fx.Inner.Id -and $outside.Count -eq 0) "Returned: $(Format-Pids $got). The root's holder, $($fx.Inner.Id), returned: $($got -contains $fx.Inner.Id). Outside the tree: $(Format-Pids $outside). The decoy is $($fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K08' @('a01-snap-cmdline', 'a02-snap-noprops') 'Get-RunProcesses reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recR
    }
    Invoke-ScopeCase 'K09' @('a01-snap-cmdline', 'a02-snap-noprops') 'Get-RunProcesses reads no command line, or one only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReadsAtMostTree $recR $fx
    }
    Invoke-ScopeCase 'K10' @('a17-no-walk-time') 'Get-RunProcesses does not return a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recRInject.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recRInject.Error)) }
      $got = Get-ResultPids $recRInject
      New-Verdict ($got -notcontains $fx.Decoy.Id) "The decoy, $($fx.Decoy.Id), older than the root and reported as its child, was returned. Returned: $(Format-Pids $got)."
    }
    # A root whose creation time does not match the live one is not walked, so nothing is found below it (pin T02-S01-P1).
    # Against main's helper, which has no -Root, the adapter makes the same call with none, so these fail by what they return.
    Invoke-ScopeCase 'K11' @('a06-holder-from-pid', 'a12-no-start-compare', 'a13-mismatch-walked', 'b01-mismatch-get-only-stop') 'Get-HolderProcesses with a root whose creation time is an hour before the live one returns nothing' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recHStale.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recHStale.Error)) }
      $got = Get-ResultPids $recHStale
      New-Verdict ($got.Count -eq 0) "Expected nothing. Returned: $(Format-Pids $got). The root's holder is $($fx.Inner.Id); the decoy is $($fx.Decoy.Id)."
    }
    Invoke-ScopeCase 'K12' @('a07-run-from-pid', 'a12-no-start-compare', 'a13-mismatch-walked', 'b01-mismatch-get-only-stop') 'Get-RunProcesses with a root whose creation time is an hour before the live one returns nothing' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      if ($null -ne $recRStale.Error) { return New-Verdict $false ('The call raised an error: ' + (Format-Text $recRStale.Error)) }
      $got = Get-ResultPids $recRStale
      New-Verdict ($got.Count -eq 0) "Expected nothing. Returned: $(Format-Pids $got). The root is $($fx.Root.Id); its holder is $($fx.Inner.Id); the decoy is $($fx.Decoy.Id)."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: a PID alone ----
  if ($Case -eq '*' -or $Case -like 'B*') {
    # An int.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @([int]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'B01' @('a09-barepid-accepted', 'a11-refusal-text') 'Stop-OwnTree refuses a bare PID, an int, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'B02' @('a09-barepid-accepted') 'A bare int PID does not end the process it names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A string of digits.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @([string]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'B03' @('a09-barepid-accepted', 'a10-barepid-string-accepted', 'a11-refusal-text') 'Stop-OwnTree refuses a bare PID, a string of digits, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'B04' @('a09-barepid-accepted', 'a10-barepid-string-accepted') 'A bare string PID does not end the process it names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A root whose creation time is an hour before the live one: a reused PID.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $stale = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime().AddHours(-1)
      $null = try { Invoke-ScopedStop @($stale) } catch { }
      Wait-Settled
    }
    Invoke-ScopeCase 'B05' @('a12-no-start-compare', 'a13-mismatch-walked', 'a18-stop-kills-pid-children') 'A root whose creation time is an hour before the live one is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time did not match, was ended."
    }
    Invoke-ScopeCase 'B06' @('a12-no-start-compare', 'a13-mismatch-walked') 'A root whose creation time does not match is not walked: its child is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.DecoyPing) "The child, $($fx.DecoyPing.Id), of a root whose creation time did not match, was ended."
    }
    Stop-Tracked

    # A root whose creation time is 2 ms after the live one: the difference the pin makes a mismatch is 1 ms.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $late = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime().AddMilliseconds(2)
      $null = try { Invoke-ScopedStop @($late) } catch { }
      Wait-Settled
    }
    Invoke-ScopeCase 'B07' @('a12-no-start-compare', 'a13-mismatch-walked', 'a14-tolerance-5000', 'a15-no-abs', 'a18-stop-kills-pid-children') 'A root whose creation time is 2 ms after the live one is not ended' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Survived $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time was 2 ms off, was ended."
    }
    Stop-Tracked

    # Controls: a root that should be ended is.
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $exact = New-ScopeRoot $fx.Decoy.Id $fx.Decoy.StartTime.ToUniversalTime()
      $null = try { Invoke-ScopedStop @($exact) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B08' 'control' 'A New-OwnRoot root with the live creation time is ended with its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The process, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked
    $fx = New-FixtureOrError { New-DecoyFixture }
    if (-not $fx.Error) {
      $null = try { Invoke-ScopedStop @($fx.Decoy) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B09' 'control' 'A Process object the case started is ended with its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The process, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A StartTime of Kind Local. The helper ACCEPTS it: New-OwnRoot reads Unspecified as UTC and converts any
    # other kind with ToUniversalTime(), so a Local time and the same instant in UTC are the same root, and the
    # one outcome asserted is that the decoy it names is ended. The laptop's zone MUST NOT be UTC, or the two
    # kinds could not be told apart and the case could not fail for a Local time read as UTC.
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      $local = [DateTime]::SpecifyKind($f.Decoy.StartTime, [DateTimeKind]::Local)
      if ($local.Kind -ne [DateTimeKind]::Local) { throw 'The start time is not of Kind Local.' }
      if ([TimeZoneInfo]::Local.GetUtcOffset($local) -eq [TimeSpan]::Zero) { throw 'The laptop''s zone is UTC at the process''s start, so a Local time cannot be told from a UTC one.' }
      $f | Add-Member -NotePropertyName LocalStart -NotePropertyValue $local -Force
      $f
    }
    if (-not $fx.Error) {
      $localRoot = New-ScopeRoot $fx.Decoy.Id $fx.LocalStart
      $null = try { Invoke-ScopedStop @($localRoot) } catch { }
      $null = Test-Ended $fx.Decoy
    }
    Invoke-ScopeCase 'B10' @('b03-start-kind') 'A New-OwnRoot root whose StartTime is of Kind Local, the live creation time, ends the process' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Ended $fx.Decoy) "The process, $($fx.Decoy.Id), whose creation time was given as a Local time and is the live one, was not ended."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: roots are checked before anything is ended ----
  if ($Case -eq '*' -or $Case -like 'M*') {
    # A valid root first, then a decoy's bare int PID: the whole call is refused, and nothing is ended.
    $fx = New-FixtureOrError { New-TreeFixture }
    $thrown = $null
    if (-not $fx.Error) {
      $thrown = try { $null = Invoke-ScopedStop @($fx.Root, [int]$fx.Decoy.Id); [pscustomobject]@{ Threw = $false; Message = '' } } catch { [pscustomobject]@{ Threw = $true; Message = [string]$_.Exception.Message } }
      Wait-Settled
    }
    Invoke-ScopeCase 'M01' @('a09-barepid-accepted', 'a11-refusal-text', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID refuses, with a message that starts "Stop-OwnTree refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($thrown.Threw -and $thrown.Message.StartsWith('Stop-OwnTree refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($thrown.Threw). Message starts: $(Format-Text $thrown.Message 60)"
    }
    Invoke-ScopeCase 'M02' @('a09-barepid-accepted', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID ends nothing of the valid root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Root) -and (Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "The valid root, $($fx.Root.Id), was ended: $($fx.Root.HasExited). Its holder was ended: $($fx.Inner.HasExited). The process below the holder was ended: $($fx.InnerPing.HasExited)."
    }
    Invoke-ScopeCase 'M03' @('a09-barepid-accepted', 'b02-barepid-mixed') 'Stop-OwnTree given a valid root and a bare int PID does not end the process the PID names' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The process named by its PID alone, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked
  }

  # ---- Stop-OwnTree: what it ends, what it spares, what it reads ----
  if ($Case -eq '*' -or $Case -like 'C*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    $recS = $null
    if (-not $fx.Error) {
      $recS = Invoke-Recorded { Invoke-ScopedStop @($fx.Root) -SparingHolders }
      $null = Test-Ended $fx.Root
      Wait-Settled
    }
    Invoke-ScopeCase 'C01' 'control' 'Stop-OwnTree -SparingHolders ends the root' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (Test-Ended $fx.Root) "The root, $($fx.Root.Id), was not ended. The call's error: $(Format-Text $recS.Error)"
    }
    Invoke-ScopeCase 'C02' @('a16-sparing-never') 'Stop-OwnTree -SparingHolders leaves the holder, and the process below it, running' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "The holder, $($fx.Inner.Id), was ended: $($fx.Inner.HasExited). The process below it was ended: $($fx.InnerPing.HasExited)."
    }
    Invoke-ScopeCase 'C03' @('a18-stop-kills-pid-children') 'Stop-OwnTree leaves a holder-shaped process outside the root''s tree running' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Survived $fx.Decoy) -and (Test-Survived $fx.DecoyPing)) "The decoy, $($fx.Decoy.Id), was ended: $($fx.Decoy.HasExited). Its child was ended: $($fx.DecoyPing.HasExited)."
    }
    Invoke-ScopeCase 'C04' @('a01-snap-cmdline', 'a02-snap-noprops', 'a03-stop-snap-noprops', 'a04-cmdline-unfiltered') 'Stop-OwnTree reads a snapshot of exactly ProcessId, ParentProcessId and CreationDate' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-SnapshotProps $recS
    }
    Invoke-ScopeCase 'C05' @('a01-snap-cmdline', 'a02-snap-noprops', 'a03-stop-snap-noprops', 'a04-cmdline-unfiltered', 'a16-sparing-never') 'Stop-OwnTree -SparingHolders reads a command line only by the PID of a process in the root''s tree' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      Test-CommandLineReads $recS $fx
    }
    Stop-Tracked

    # The walk's creation-time check, in Stop-OwnTree: the decoy is older than the root and reported as its child.
    $fx = New-FixtureOrError { New-TreeFixture }
    if (-not $fx.Error) {
      $inject = New-InjectBlock $fx.Decoy.Id $fx.Root.Id
      $recW = Invoke-Recorded { Invoke-ScopedStop @($fx.Root) } $inject
      $null = Test-Ended $fx.Root
      Wait-Settled
    }
    Invoke-ScopeCase 'C06' @('a17-no-walk-time') 'Stop-OwnTree ends the root''s tree and not a process created before the root whose parent PID is the root''s' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $treeEnded = (Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)
      New-Verdict ($treeEnded -and (Test-Survived $fx.Decoy)) "The root's tree ended: $treeEnded. The decoy, $($fx.Decoy.Id), older than the root and reported as its child, ended: $($fx.Decoy.HasExited). The call's error: $(Format-Text $recW.Error)"
    }
    Stop-Tracked
  }

  # ---- The callers that held a bare PID: Stop-Watch, Stop-KeeperOnly, Wait-Watch and Stop-RunProcesses ----
  if ($Case -eq '*' -or $Case -like 'D*') {
    $fx = New-FixtureOrError { New-TreeFixture }
    if (-not $fx.Error) { $null = try { Stop-Watch $fx.Root } catch { }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D01' @('a19-stopwatch-id') 'Stop-Watch ends the process it is given and everything below it' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ((Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)) "The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below it ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    $fx = New-FixtureOrError { New-TreeFixture }
    $killed = $null
    if (-not $fx.Error) { $killed = try { Stop-KeeperOnly $fx.Root } catch { $false }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D02' @('a16-sparing-never', 'a20-keeperonly-id') 'Stop-KeeperOnly ends the keeper it is given, spares its holder and says so' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($killed -eq $true -and (Test-Ended $fx.Root) -and (Test-Survived $fx.Inner) -and (Test-Survived $fx.InnerPing)) "It answered: $killed. The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below the holder ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    $fx = New-FixtureOrError { New-TreeFixture }
    $code = $null
    if (-not $fx.Error) { $code = try { Wait-Watch $fx.Root 1 } catch { 'raised' }; $null = Test-Ended $fx.Root; Wait-Settled }
    Invoke-ScopeCase 'D03' @('a21-waitwatch-id') 'Wait-Watch ends a process that does not end in time with its tree, and answers -999' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ("$code" -ceq '-999' -and (Test-Ended $fx.Root) -and (Test-Ended $fx.Inner) -and (Test-Ended $fx.InnerPing)) "It answered: $code. The root ended: $($fx.Root.HasExited). Its holder ended: $($fx.Inner.HasExited). The process below it ended: $($fx.InnerPing.HasExited)."
    }
    Stop-Tracked

    # The run's cleanup ends its roots as roots (R13, R17): a registered root whose creation time is an hour
    # before the live one is a reused PID's signature, and Stop-RunProcesses MUST NOT end the process that
    # now has the PID. The root is registered with New-OwnRoot and Register-OwnRoot as the run registers a
    # record's, and the fixture holds only once Get-RunRoots returns it. The decoy is ended through its
    # Process object by Stop-Tracked, whatever the helper did.
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      $staleStart = $f.Decoy.StartTime.ToUniversalTime().AddHours(-1)
      Register-OwnRoot (New-OwnRoot -Id $f.Decoy.Id -StartTime $staleStart)
      $held = @(Get-RunRoots | Where-Object { [int]$_.Id -eq $f.Decoy.Id -and $_.StartTime.Ticks -eq $staleStart.Ticks })
      if ($held.Count -ne 1) { throw "Get-RunRoots holds the registered root $($held.Count) time(s), not once." }
      $f
    }
    $stopErr = $null
    if (-not $fx.Error) {
      $stopErr = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      Wait-Settled
    }
    Invoke-ScopeCase 'D04' @('d01-runprocs-barepid') 'Stop-RunProcesses leaves running a process whose PID a registered root names with a creation time an hour before the live one' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $stopErr -and (Test-Survived $fx.Decoy)) "The call's error: $(if ($null -eq $stopErr) { 'none' } else { Format-Text $stopErr }). The process, $($fx.Decoy.Id), whose creation time did not match its root's, was ended: $($fx.Decoy.HasExited)."
    }
    Stop-Tracked
  }

  # ---- The run's record roots: a holder record and a launch result (R12; R18, item 2) ----
  if ($Case -eq '*' -or $Case -like 'R*') {
    # A holder record in a fresh case's state folder, written as the keeper writes it (Write-Record): a live
    # decoy's PID and its creation time, in the form the records hold. The run reads it as a root
    # (Update-RunRoots, Register-RecordRoot); the decoy was started by the case directly and registered
    # nowhere else, so only that record can make it one of the run's roots.
    $null = New-CaseHome
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      Write-Record $f.Decoy.Id (Format-Utc $f.Decoy.StartTime) (Get-TestId 'e') (Get-TestAlias 'e')
      $f
    }
    $held = 0
    $stopErr = $null
    if (-not $fx.Error) {
      $held = @(Get-RunRoots | Where-Object { [int]$_.Id -eq $fx.Decoy.Id -and [Math]::Abs(($_.StartTime - $fx.Decoy.StartTime.ToUniversalTime()).TotalMilliseconds) -lt 1 }).Count
      $stopErr = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      $null = Test-Ended $fx.Decoy
      Wait-Settled
    }
    Invoke-ScopeCase 'R01' @('d02-record-root-noop') 'Get-RunRoots holds the root that a holder record in the case''s state folder names, with its creation time' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($held -ge 1) "Roots of the run that name the decoy, $($fx.Decoy.Id), with the creation time its record holds: $held."
    }
    Invoke-ScopeCase 'R02' @('d02-record-root-noop') 'Stop-RunProcesses ends the process that a holder record names, and its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $stopErr -and (Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The call's error: $(if ($null -eq $stopErr) { 'none' } else { Format-Text $stopErr }). The decoy, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # A launch result in a fresh case's state folder, named and shaped as the launcher writes one: the case's
    # watcher (Start-CaseRootWatch) catches it, and the run reads it as a root (Register-CapturedRoots,
    # Register-RecordRoot). It is written under a .tmp name and renamed, so the watcher never reads it half
    # written.
    $null = New-CaseHome
    $fx = New-FixtureOrError {
      $f = New-DecoyFixture
      $name = 'board-holder-launch.' + [guid]::NewGuid().ToString('N') + '.result.json'
      $text = ([ordered]@{ pid = $f.Decoy.Id; process_started_at = (Format-Utc $f.Decoy.StartTime) } | ConvertTo-Json -Compress) + "`n"
      $part = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "$name.tmp")
      [IO.File]::WriteAllText($part, $text)
      Move-Item -LiteralPath $part -Destination (Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR $name))
      $f
    }
    $heldResult = $false
    $stopErr = $null
    if (-not $fx.Error) {
      $heldResult = Wait-Until { @(Get-RunRoots | Where-Object { [int]$_.Id -eq $fx.Decoy.Id -and [Math]::Abs(($_.StartTime - $fx.Decoy.StartTime.ToUniversalTime()).TotalMilliseconds) -lt 1 }).Count -ge 1 } 10
      $stopErr = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      $null = Test-Ended $fx.Decoy
      Wait-Settled
    }
    Invoke-ScopeCase 'R03' @('d02-record-root-noop') 'Get-RunRoots holds the root that a launch result in the case''s state folder names, with its creation time, within 10 seconds' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict $heldResult "No root of the run named the decoy, $($fx.Decoy.Id), with the creation time its launch result holds, within 10 seconds."
    }
    Invoke-ScopeCase 'R04' @('d02-record-root-noop') 'Stop-RunProcesses ends the process that a launch result names, and its child' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $stopErr -and (Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)) "The call's error: $(if ($null -eq $stopErr) { 'none' } else { Format-Text $stopErr }). The decoy, $($fx.Decoy.Id), ended: $($fx.Decoy.HasExited). Its child ended: $($fx.DecoyPing.HasExited)."
    }
    Stop-Tracked
  }

  # ---- A failed snapshot (R18, item 4) ----
  if ($Case -eq '*' -or $Case -like 'S*') {
    # A root that names no running process: a PID with a creation time in the year 2000. Neither case starts a
    # process, so neither rests on a fixture that reads the snapshot itself.
    $nobody = New-ScopeRoot 2147483646 ([DateTime]::new(2000, 1, 1, 0, 0, 0, [DateTimeKind]::Utc))
    $recOk = Invoke-Recorded { Invoke-ScopedRun $nobody }
    $recFail = Invoke-Recorded { Invoke-ScopedRun $nobody } -Fail $script:injectedFailure
    # Its one outcome, an empty answer with no error, is the one a snapshot that failed and was read as no
    # process would also give: so it MUST fail when the snapshot throws, and passes only on a real read.
    Invoke-ScopeCase 'S01' @('e01-snapshot-throws') 'Get-RunProcesses, for a root that names no running process, answers nothing and raises no error' {
      New-Verdict ($null -eq $recOk.Error -and $recOk.Output.Count -eq 0) "The call's error: $(if ($null -eq $recOk.Error) { 'none' } else { Format-Text $recOk.Error }). Processes returned: $($recOk.Output.Count)."
    }
    Invoke-ScopeCase 'S02' @('e02-snapshot-swallowed') 'Get-RunProcesses raises the error of a snapshot read that failed, and never answers no process' {
      $snaps = @($recFail.Calls | Where-Object { -not $_.HasFilter }).Count
      New-Verdict ($snaps -ge 1 -and $recFail.Error -ceq $script:injectedFailure) "Snapshot reads made: $snaps. The call's error: $(if ($null -eq $recFail.Error) { 'none' } elseif ($recFail.Error -ceq $script:injectedFailure) { 'the injected failure' } else { Format-Text $recFail.Error }). Processes returned: $($recFail.Output.Count)."
    }
  }

  # ---- Test-Alive: a root, never a PID alone (E1.3-T01-S01, #0311; D141 A12) ----
  if ($Case -eq '*' -or $Case -like 'T*') {
    # A live decoy read six ways: by its Process object, by New-OwnRoot with its live creation time, by New-OwnRoot with
    # its PID and a creation time one minute earlier (a reused PID's signature: the decoy stands for the process that
    # took the PID after the root's ended), by New-OwnRoot with its PID and a creation time 2 ms earlier (the pinned
    # tolerance is 1 ms), and by its bare PID, an int and a string of digits. The live creation time is the Process
    # object's StartTime, which .NET reads from GetProcessTimes, the FILETIME that Get-LiveStartTime reads too, both in
    # 100 ns ticks; and AddMilliseconds(-2) is exactly 20000 ticks. So the 2 ms root differs from the live time by
    # exactly 2 ms, with no rounding that could bring it under 1 ms.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $aProc = $aOwn = $aStale = $aNear = $aInt = $aText = $null
    if (-not $fx.Error) {
      $live = $fx.Decoy.StartTime.ToUniversalTime()
      $aProc = Read-ScopedAlive $fx.Decoy
      $aOwn = Read-ScopedAlive (New-ScopeRoot $fx.Decoy.Id $live)
      $aStale = Read-ScopedAlive (New-ScopeRoot $fx.Decoy.Id $live.AddMinutes(-1))
      $aNear = Read-ScopedAlive (New-ScopeRoot $fx.Decoy.Id $live.AddMilliseconds(-2))
      $aInt = Read-ScopedAlive ([int]$fx.Decoy.Id)
      $aText = Read-ScopedAlive ([string]$fx.Decoy.Id)
    }
    Invoke-ScopeCase 'T01' @('f04-alive-never') 'Test-Alive reads a running Process root the case started as alive' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (-not $aProc.Threw -and $aProc.Alive) "Alive: $($aProc.Alive). Threw: $($aProc.Threw) $(Format-Text $aProc.Message 60)"
    }
    Invoke-ScopeCase 'T02' @('f04-alive-never') 'Test-Alive reads a New-OwnRoot root with the live creation time as alive' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (-not $aOwn.Threw -and $aOwn.Alive) "Alive: $($aOwn.Alive). Threw: $($aOwn.Threw) $(Format-Text $aOwn.Message 60)"
    }
    Invoke-ScopeCase 'T03' @('f01-alive-no-start', 'f03-alive-any-root') 'Test-Alive reads a root whose PID a live process has, created a minute after the root''s creation time, as not alive' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (-not $aStale.Threw -and -not $aStale.Alive) "The decoy, $($fx.Decoy.Id), running at the root's PID with another creation time, read alive: $($aStale.Alive). Threw: $($aStale.Threw) $(Format-Text $aStale.Message 60)"
    }
    Invoke-ScopeCase 'T03b' @('f01-alive-no-start', 'f03-alive-any-root', 'f05-alive-second') 'Test-Alive reads a root whose PID a live process has, created 2 ms after the root''s creation time, as not alive' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict (-not $aNear.Threw -and -not $aNear.Alive) "The decoy, $($fx.Decoy.Id), running at the root's PID with a creation time 2 ms after the root's, read alive: $($aNear.Alive). Threw: $($aNear.Threw) $(Format-Text $aNear.Message 60)"
    }
    Invoke-ScopeCase 'T04' @('a11-refusal-text', 'f02-alive-barepid') 'Test-Alive refuses a bare PID, an int, with a message that starts "Test-Alive refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($aInt.Threw -and $aInt.Message.StartsWith('Test-Alive refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($aInt.Threw). Message starts: $(Format-Text $aInt.Message 60). Read alive: $($aInt.Alive)."
    }
    Invoke-ScopeCase 'T05' @('a11-refusal-text', 'f02-alive-barepid') 'Test-Alive refuses a bare PID, a string of digits, with a message that starts "Test-Alive refuses a PID alone"' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($aText.Threw -and $aText.Message.StartsWith('Test-Alive refuses a PID alone', [StringComparison]::Ordinal)) "Threw: $($aText.Threw). Message starts: $(Format-Text $aText.Message 60). Read alive: $($aText.Alive)."
    }
    Stop-Tracked

    # A decoy that has ended, read by its Process object and by New-OwnRoot with the creation time it had.
    $fx = New-FixtureOrError { New-DecoyFixture }
    $ended = $false
    $aDeadProc = $aDeadOwn = $null
    if (-not $fx.Error) {
      $had = $fx.Decoy.StartTime.ToUniversalTime()
      Stop-Tracked
      $ended = (Test-Ended $fx.Decoy) -and (Test-Ended $fx.DecoyPing)
      $aDeadProc = Read-ScopedAlive $fx.Decoy
      $aDeadOwn = Read-ScopedAlive (New-ScopeRoot $fx.Decoy.Id $had)
    }
    Invoke-ScopeCase 'T06' @('f03-alive-any-root') 'Test-Alive reads a root whose process has ended, a Process object and New-OwnRoot, as not alive' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($ended -and -not $aDeadProc.Threw -and -not $aDeadProc.Alive -and -not $aDeadOwn.Threw -and -not $aDeadOwn.Alive) "The decoy, $($fx.Decoy.Id), ended: $ended. Its Process object read alive: $($aDeadProc.Alive), threw: $($aDeadProc.Threw). Its New-OwnRoot read alive: $($aDeadOwn.Alive), threw: $($aDeadOwn.Threw)."
    }
    Stop-Tracked
  }

  # ---- What a case may have left (E1.3-T01-S02, #0309; D141 A12; the pin note P10 and P11) ----
  if ($Case -eq '*' -or $Case -like 'L*') {
    $script:lFirst = $script:tracked.Count

    # L11's orphan, planted before the case's window opens: a stub killed alone, which leaves its ping with a
    # parent that is gone. It is created before the window, so it MUST NOT be reported.
    $fxOld = New-FixtureOrError {
      $old = Start-ScopeStub ('scope-old-' + (New-Tag))
      $oldPing = Wait-ScopeKid $old 'ping'
      Stop-ScopeStubAlone $old
      [pscustomobject]@{ Ping = $oldPing }
    }
    Start-Sleep -Milliseconds 20

    # One case home for the five plants of the pin note (P10), so that L08 reads its calls with L1 to L3 planted.
    # L2b first, so that L3's stub and ping are created after its holder and ping (L12's rewrites need that).
    $null = New-CaseHome
    $fx = New-FixtureOrError {
      # L2b: a holder with no claim, started by a WMI launcher that then exits.
      $l2b = Start-WmiLauncher 'noclaim-holder' (Write-ScopeRequest)
      $holder2b = Wait-ScopeKid $l2b.Process 'cmd'
      $ping2b = Wait-ScopeKid $holder2b 'ping'
      # L1: a WMI launcher that hangs after its claim.
      $l1 = Start-WmiLauncher 'claim-hang' (Write-ScopeRequest)
      # L2: a holder that no record or result names, started by a WMI launcher that claimed its request and then exits.
      $l2 = Start-WmiLauncher 'claim-holder' (Write-ScopeRequest)
      $holder2 = Wait-ScopeKid $l2.Process 'cmd'
      $ping2 = Wait-ScopeKid $holder2 'ping'
      # L3: a stub made a root only by a holder record, read by the run while it runs, then killed alone.
      $stub3 = Start-ScopeStub ('scope-l3-' + (New-Tag))
      $ping3 = Wait-ScopeKid $stub3 'ping'
      Write-Record $stub3.Id (Format-Utc $stub3.StartTime) (Get-TestId 'f') (Get-TestAlias 'f')
      if ((Get-HeldRootCount $stub3) -lt 1) { throw 'Get-RunRoots does not hold the root that L3''s record names.' }
      Stop-ScopeStubAlone $stub3
      # L3b: as L3, but its record is written only after the stub was killed.
      $stub3b = Start-ScopeStub ('scope-l3b-' + (New-Tag))
      $ping3b = Wait-ScopeKid $stub3b 'ping'
      Stop-ScopeStubAlone $stub3b
      Write-NamedRecord 'l3b' $stub3b
      if ((Get-HeldRootCount $stub3b) -lt 1) { throw 'Get-RunRoots does not hold the root that L3b''s record names.' }
      # The claims kept and pinned, then the holders' launchers let go.
      Wait-ClaimKept $l1.Token
      Wait-ClaimKept $l2.Token
      Stop-WmiLauncher $l2b
      Stop-WmiLauncher $l2
      if (-not (Test-Survived $l1.Process)) { throw 'L1''s launcher exited before the check.' }
      [pscustomobject]@{ L1 = $l1.Process; Holder2 = $holder2; Ping2 = $ping2; Stub3 = $stub3; Ping3 = $ping3; Holder2b = $holder2b; Ping2b = $ping2b; Ping3b = $ping3b }
    }
    $held1 = $false
    $recLeft = $recInject = $recFailLeft = $recFailStop = $recStop = $null
    $oldAlive = $false
    $l10Survived = $false
    $l10Same = $false
    $l10Counts = $null
    if (-not $fx.Error) {
      $script:plantedLeftovers = @(
        (New-OwnRoot -Id $fx.Holder2b.Id -StartTime $fx.Holder2b.StartTime.ToUniversalTime()),
        (New-OwnRoot -Id $fx.Ping3b.Id -StartTime $fx.Ping3b.StartTime.ToUniversalTime()))
      $held1 = Test-HoldsProcess @(Get-RunProcesses) $fx.L1
      $oldAlive = -not $fxOld.Error -and (Test-Survived $fxOld.Ping)
      $recLeft = Invoke-Recorded { Get-CaseLeftovers }
      # L12: L2b's holder named a child of L3's ping, which was created after it (a reused PID's signature), and
      # L2b's ping a child of L3's dead pinned stub, which was created after it.
      $inject = New-ParentInjectBlock @{ ([int]$fx.Holder2b.Id) = [int]$fx.Ping3.Id; ([int]$fx.Ping2b.Id) = [int]$fx.Stub3.Id }
      $recInject = Invoke-Recorded { Get-CaseLeftovers } $inject
      # L10: the snapshot fails. The run's record, its Gone marks, its counted set and its warning lines are read
      # before the two failed calls and after them (E1.4-T01-S04, #0392; D144 C11, Q9).
      $l10Before = Get-LeftoverStateText
      $l10Counts = Get-LeftoverStateCounts
      $recFailLeft = Invoke-Recorded { Get-CaseLeftovers } -Fail $script:injectedFailure
      $recFailStop = Invoke-Recorded { Stop-RunProcesses } -Fail $script:injectedFailure
      $l10Same = (Get-LeftoverStateText) -ceq $l10Before
      Wait-Settled
      $l10Survived = Test-Survived $fx.Holder2b
      $recStop = Invoke-Recorded { Stop-RunProcesses }
      $null = Test-Ended $fx.L1
      Wait-Settled
    }
    $left = if ($null -ne $recLeft -and $recLeft.Output.Count -eq 1) { $recLeft.Output[0] } else { $null }
    $leftInject = if ($null -ne $recInject -and $recInject.Output.Count -eq 1) { $recInject.Output[0] } else { $null }

    Invoke-ScopeCase 'L01' @('g06-claim-not-root') 'Before the stop, Get-RunProcesses holds a WMI launcher that hangs after its claim (L1)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict $held1 "The launcher, $($fx.L1.Id), whose claim names it, was held by Get-RunProcesses: $held1."
    }
    Invoke-ScopeCase 'L02' @('g06-claim-not-root') 'Stop-RunProcesses ends a WMI launcher that hangs after its claim (L1)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $recStop.Error -and (Test-Ended $fx.L1)) "The call's error: $(if ($null -eq $recStop.Error) { 'none' } else { Format-Text $recStop.Error }). The launcher, $($fx.L1.Id), ended: $($fx.L1.HasExited)."
    }
    Invoke-ScopeCase 'L03' @('g05-dead-root-unwalked', 'g06-claim-not-root') 'Stop-RunProcesses ends a holder that no record or result names, and its ping, below its claimed WMI launcher that has exited (L2)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $recStop.Error -and (Test-Ended $fx.Holder2) -and (Test-Ended $fx.Ping2)) "The holder, $($fx.Holder2.Id), ended: $($fx.Holder2.HasExited). Its ping ended: $($fx.Ping2.HasExited)."
    }
    Invoke-ScopeCase 'L04' @('g05-dead-root-unwalked', 'g10-no-pin-on-register') 'Stop-RunProcesses ends the ping of a stub whose record the run read while it ran, once the stub was killed alone (L3)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      New-Verdict ($null -eq $recStop.Error -and (Test-Ended $fx.Ping3)) "The ping, $($fx.Ping3.Id), of the dead root $($fx.Stub3.Id), ended: $($fx.Ping3.HasExited)."
    }
    Invoke-ScopeCase 'L05' @('g02-possibly-ended', 'g14-warn-every-orphan') 'Get-CaseLeftovers returns a holder with no claim, whose WMI launcher exited, as possibly left behind, and Stop-RunProcesses counts it once, with no warning line, and leaves it running (L2b)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $bad = Get-LeftVerdict $recLeft $left
      if ($bad) { return $bad }
      $found = Test-HoldsProcess $left.PossiblyLeftBehind $fx.Holder2b
      $own = Test-HoldsProcess $left.Own $fx.Holder2b
      $reports = Get-ReportCount $fx.Holder2b
      $counted = Get-CountedCount $fx.Holder2b
      New-Verdict ($found -and -not $own -and $reports -eq 0 -and $counted -eq 1 -and (Test-Survived $fx.Holder2b)) "The holder, $($fx.Holder2b.Id), returned as possibly left behind: $found; as the case's own: $own. Warning lines for it: $reports. Times counted: $counted. It was ended: $($fx.Holder2b.HasExited)."
    }
    Invoke-ScopeCase 'L06' @('g02-possibly-ended', 'g09-unpinned-dead-root-walked', 'g14-warn-every-orphan') 'Get-CaseLeftovers returns the ping of a stub whose record was written after it was killed as possibly left behind, and Stop-RunProcesses counts it once, with no warning line, and leaves it running (L3b)' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $bad = Get-LeftVerdict $recLeft $left
      if ($bad) { return $bad }
      $found = Test-HoldsProcess $left.PossiblyLeftBehind $fx.Ping3b
      $own = Test-HoldsProcess $left.Own $fx.Ping3b
      $reports = Get-ReportCount $fx.Ping3b
      $counted = Get-CountedCount $fx.Ping3b
      New-Verdict ($found -and -not $own -and $reports -eq 0 -and $counted -eq 1 -and (Test-Survived $fx.Ping3b)) "The ping, $($fx.Ping3b.Id), returned as possibly left behind: $found; as the case's own: $own. Warning lines for it: $reports. Times counted: $counted. It was ended: $($fx.Ping3b.HasExited)."
    }
    Invoke-ScopeCase 'L08' @('g01-leftover-cmdline') 'Get-CaseLeftovers and Stop-RunProcesses read snapshots of exactly ProcessId, ParentProcessId and CreationDate and no command line, and Get-CaseLeftovers makes no filtered read' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $a = Test-SnapshotProps $recLeft
      $b = Test-SnapshotProps $recStop
      $asks = @(@($recLeft.Calls) + @($recStop.Calls) | Where-Object { Test-AsksCommandLine $_ }).Count
      $filtered = @($recLeft.Calls | Where-Object { $_.HasFilter }).Count
      New-Verdict ($a.Ok -and $b.Ok -and $asks -eq 0 -and $filtered -eq 0) "Get-CaseLeftovers: $($a.Why) Stop-RunProcesses: $($b.Why) Calls that ask a command line, an image path, every property or no list: $asks. Filtered calls by Get-CaseLeftovers: $filtered."
    }
    Invoke-ScopeCase 'L10' @('g03-snapshot-empty', 'g18-gone-on-failed-read') 'With the snapshot failing, Get-CaseLeftovers and Stop-RunProcesses raise its error and return nothing, change no record, Gone mark, count or warning line, and a holder possibly left behind still runs' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $leftRaised = $recFailLeft.Error -ceq $script:injectedFailure
      $stopRaised = $recFailStop.Error -ceq $script:injectedFailure
      New-Verdict ($leftRaised -and $stopRaised -and $recFailLeft.Output.Count -eq 0 -and $recFailStop.Output.Count -eq 0 -and $l10Same -and $l10Survived) "Get-CaseLeftovers raised the injected failure: $leftRaised, and returned $($recFailLeft.Output.Count) objects. Stop-RunProcesses raised it: $stopRaised, and returned $($recFailStop.Output.Count). The record ($($l10Counts.Records) entries, $($l10Counts.Open) not gone, $($l10Counts.Counted) counted before) was unchanged: $l10Same. L2b's holder, $($fx.Holder2b.Id), still ran: $l10Survived."
    }
    Invoke-ScopeCase 'L11' @('g11-window-ignored') 'An orphan created before the case''s window opened is not reported' {
      if ($fxOld.Error) { return Get-FixtureVerdict $fxOld }
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $bad = Get-LeftVerdict $recLeft $left
      if ($bad) { return $bad }
      $named = Test-GroupsName $left.PossiblyLeftBehind $fxOld.Ping
      $reports = Get-ReportCount $fxOld.Ping
      New-Verdict ($oldAlive -and -not $named -and $reports -eq 0) "The orphan, $($fxOld.Ping.Id), ran at the read: $oldAlive. It was returned as possibly left behind: $named. Warning lines for it: $reports."
    }
    Invoke-ScopeCase 'L12' @('g04-dead-root-from-min', 'g12-parent-reused-alive') 'A holder whose parent''s PID a newer process has is possibly left behind, and a process older than a dead pinned root that names it as its parent is not the case''s own' {
      if ($fx.Error) { return Get-FixtureVerdict $fx }
      $bad = Get-LeftVerdict $recInject $leftInject
      if ($bad) { return $bad }
      $snaps = @($recInject.Calls | Where-Object { -not $_.HasFilter }).Count
      $holderLeft = Test-HoldsProcess $leftInject.PossiblyLeftBehind $fx.Holder2b
      $olderOwn = Test-HoldsProcess $leftInject.Own $fx.Ping2b
      New-Verdict ($snaps -ge 1 -and $holderLeft -and -not $olderOwn) "Snapshot reads rewritten: $snaps. L2b's holder, $($fx.Holder2b.Id), named a child of the newer $($fx.Ping3.Id), returned as possibly left behind: $holderLeft. L2b's ping, $($fx.Ping2b.Id), named a child of the dead root $($fx.Stub3.Id), returned as the case's own: $olderOwn."
    }
    Stop-Tracked
    $script:plantedLeftovers = @()

    # L07: a claim whose PID names a decoy started after the claim file was created. The case creates the claim
    # in create-new mode, starts the decoy, then writes "launcher <the decoy's PID>" into it.
    $null = New-CaseHome
    $fx7 = New-FixtureOrError {
      $token = Write-ScopeRequest
      $claim = Assert-ConformancePath -ConformanceHome $runHome -Path (Join-Path $env:AGENTSPACE_STATE_DIR "board-holder-launch.$token.claim")
      Start-Sleep -Milliseconds 20
      $fs = [IO.FileStream]::new($claim, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
      try {
        Start-Sleep -Milliseconds 20
        $f = New-DecoyFixture
        $bytes = [Text.UTF8Encoding]::new($false).GetBytes("launcher $($f.Decoy.Id)`n")
        $fs.Write($bytes, 0, $bytes.Length)
      } finally { $fs.Dispose() }
      Wait-ClaimKept $token
      $f
    }
    $roots7 = -1
    $stop7 = $null
    if (-not $fx7.Error) {
      $roots7 = Get-HeldRootCount $fx7.Decoy
      $stop7 = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      Wait-Settled
    }
    Invoke-ScopeCase 'L07' @('g07-claim-no-bound') 'A claim whose PID names a process created after the claim file is no root, and that process is not ended' {
      if ($fx7.Error) { return Get-FixtureVerdict $fx7 }
      New-Verdict ($roots7 -eq 0 -and $null -eq $stop7 -and (Test-Survived $fx7.Decoy) -and (Test-Survived $fx7.DecoyPing)) "Roots of the run that name the decoy, $($fx7.Decoy.Id): $roots7. The call's error: $(if ($null -eq $stop7) { 'none' } else { Format-Text $stop7 }). The decoy was ended: $($fx7.Decoy.HasExited). Its ping was ended: $($fx7.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # L13, the control: a root that runs, pinned as the run reads its record, and its child are the case's own
    # and ended; the decoy beside them, which no root names, is not.
    $null = New-CaseHome
    $fx13 = New-FixtureOrError {
      $f = New-DecoyFixture
      $stub = Start-ScopeStub ('scope-l13-' + (New-Tag))
      $ping = Wait-ScopeKid $stub 'ping'
      Write-Record $stub.Id (Format-Utc $stub.StartTime) (Get-TestId 'f') (Get-TestAlias 'f')
      if ((Get-HeldRootCount $stub) -lt 1) { throw 'Get-RunRoots does not hold the root that the record names.' }
      $f | Add-Member -NotePropertyName Stub -NotePropertyValue $stub -Force
      $f | Add-Member -NotePropertyName StubPing -NotePropertyValue $ping -Force
      $f
    }
    $left13 = $null
    $stop13 = $null
    if (-not $fx13.Error) {
      $left13 = try { Get-CaseLeftovers } catch { $null }
      $stop13 = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      $null = Test-Ended $fx13.Stub
      Wait-Settled
    }
    Invoke-ScopeCase 'L13' 'control' 'A root that runs and its child are the case''s own and ended, and a decoy that no root names is not' {
      if ($fx13.Error) { return Get-FixtureVerdict $fx13 }
      $own = $null -ne $left13 -and (Test-HoldsProcess $left13.Own $fx13.Stub) -and (Test-HoldsProcess $left13.Own $fx13.StubPing)
      $ended = (Test-Ended $fx13.Stub) -and (Test-Ended $fx13.StubPing)
      New-Verdict ($own -and $null -eq $stop13 -and $ended -and (Test-Survived $fx13.Decoy) -and (Test-Survived $fx13.DecoyPing)) "The root and its child returned as the case's own: $own. The call's error: $(if ($null -eq $stop13) { 'none' } else { Format-Text $stop13 }). Both ended: $ended. The decoy was ended: $($fx13.Decoy.HasExited). Its ping was ended: $($fx13.DecoyPing.HasExited)."
    }
    Stop-Tracked

    # L14 to L17 (E1.4-T01-S04, #0392, carrying #0387; D144 C11, as the architect ruled it; the pin note P5): in one
    # case home, in this order, an ambient orphan, an orphan of the case's own descendant, and a second ambient orphan.
    # - Ambient 1 and 2: a stub the case starts and never registers (its parent is this pwsh, which is no root), killed
    #   alone, so its ping's parent is gone and was never one of the run's processes.
    # - Own: a wrapper root, registered while it runs (so pinned), its cmd D and D's ping O. A snapshot with D and O
    #   both running records both; D is then killed alone, through its own Process object, and one snapshot marks D
    #   gone. The wrapper ends once D has; it is a pinned dead root then, so its own children are still the case's.
    # A snapshot before ambient 1 marks gone every process of the run that ended before it, so no earlier record can
    # tie ambient 1's ping. Every process here is a Process object in $script:tracked, ended by Stop-Tracked.
    $null = New-CaseHome
    $fx14 = New-FixtureOrError {
      $null = Get-ProcessSnapshot
      Start-Sleep -Milliseconds 20
      $amb1 = Start-ScopeStub ('scope-amb1-' + (New-Tag))
      $amb1Ping = Wait-ScopeKid $amb1 'ping'
      Stop-ScopeStubAlone $amb1
      $tag = New-Tag
      $wrapper = Join-Path $temp "scope-own-$tag.cmd"
      $body = ('@echo off', "cmd /d /c `"`"$($script:scopeStub)`" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 scope-own-$tag`"") -join "`r`n"
      [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $runHome -Path $wrapper), $body + "`r`n")
      $root = Start-Process -FilePath $wrapper -PassThru -WindowStyle Hidden
      $null = $root.Handle
      $script:tracked.Add($root)
      Register-OwnRoot $root
      $d = Wait-ScopeKid $root 'cmd'
      $o = Wait-ScopeKid $d 'ping'
      $null = Get-ProcessSnapshot
      if (-not (Test-Survived $d) -or -not (Test-Survived $o)) { throw 'D or its ping ended before both were recorded.' }
      Stop-ScopeStubAlone $d
      $null = $root.WaitForExit(10000)
      $null = Get-ProcessSnapshot
      Start-Sleep -Milliseconds 20
      $amb2 = Start-ScopeStub ('scope-amb2-' + (New-Tag))
      $amb2Ping = Wait-ScopeKid $amb2 'ping'
      Stop-ScopeStubAlone $amb2
      [pscustomobject]@{ Root = $root; D = $d; O = $o; Amb1Ping = $amb1Ping; Amb2Ping = $amb2Ping }
    }
    $rec14 = $rec16 = $rec17 = $null
    $stop14 = $null
    if (-not $fx14.Error) {
      # The plant g02-possibly-ended ends only these two, by PID and creation time.
      $script:plantedLeftovers = @(
        (New-OwnRoot -Id $fx14.O.Id -StartTime $fx14.O.StartTime.ToUniversalTime()),
        (New-OwnRoot -Id $fx14.Amb2Ping.Id -StartTime $fx14.Amb2Ping.StartTime.ToUniversalTime()))
      $rec14 = Invoke-Recorded { Get-CaseLeftovers }
      # L16: ambient 1's ping named a child of D, which was created after it. L17: ambient 2's ping named a child of D,
      # which went before it was created.
      $rec16 = Invoke-Recorded { Get-CaseLeftovers } (New-ParentInjectBlock @{ ([int]$fx14.Amb1Ping.Id) = [int]$fx14.D.Id })
      $rec17 = Invoke-Recorded { Get-CaseLeftovers } (New-ParentInjectBlock @{ ([int]$fx14.Amb2Ping.Id) = [int]$fx14.D.Id })
      # L19: the tie's 1 ms tolerance after Gone, on the record itself, starting no process. Ambient 2's ping was
      # created after D (L17), so D's record's Created term holds and its Gone term alone decides. D's record, found
      # by D's PID and creation time, has its Gone set to 2 ms, then 0.5 ms, before the ping's creation time as the
      # classifier reads it (L17's group), each read through L17's rewrite, and is then restored exactly. A snapshot
      # never changes a record whose Gone is set (Update-CaseDescendants), so each call reads the value set.
      $l19 = $null
      $left17Out = if ($null -ne $rec17 -and $rec17.Output.Count -eq 1) { $rec17.Output[0] } else { $null }
      $heads19 = if ($null -ne $left17Out) { @(Get-HeadGroups $left17Out.PossiblyLeftBehind $fx14.Amb2Ping) } else { @() }
      $dStart = $fx14.D.StartTime.ToUniversalTime()
      $dRecs = @($script:caseDescendants[[int]$fx14.D.Id] | Where-Object { $null -ne $_ -and [Math]::Abs(($_.Created - $dStart).TotalMilliseconds) -lt 1 })
      if ($heads19.Count -eq 1 -and $dRecs.Count -eq 1) {
        $dRec = $dRecs[0]
        $born19 = $heads19[0].CreationDate.ToUniversalTime()
        $savedGone = $dRec.Gone
        $rec19a = $rec19b = $null
        try {
          $dRec.Gone = $born19.AddTicks(-20000)
          $rec19a = Invoke-Recorded { Get-CaseLeftovers } (New-ParentInjectBlock @{ ([int]$fx14.Amb2Ping.Id) = [int]$fx14.D.Id })
          $dRec.Gone = $born19.AddTicks(-5000)
          $rec19b = Invoke-Recorded { Get-CaseLeftovers } (New-ParentInjectBlock @{ ([int]$fx14.Amb2Ping.Id) = [int]$fx14.D.Id })
        } finally { $dRec.Gone = $savedGone }
        $restored19 = if ($null -eq $savedGone) { $null -eq $dRec.Gone } else { $null -ne $dRec.Gone -and $dRec.Gone.Ticks -eq $savedGone.Ticks -and $dRec.Gone.Kind -eq $savedGone.Kind }
        $l19 = [pscustomobject]@{ Born = $born19; CreatedHolds = ($dRec.Created -le $born19); Restored = $restored19; A = $rec19a; B = $rec19b }
      }
      $stop14 = try { Stop-RunProcesses; $null } catch { [string]$_.Exception.Message }
      Wait-Settled
    }
    $left14 = if ($null -ne $rec14 -and $rec14.Output.Count -eq 1) { $rec14.Output[0] } else { $null }
    $left16 = if ($null -ne $rec16 -and $rec16.Output.Count -eq 1) { $rec16.Output[0] } else { $null }
    $left17 = if ($null -ne $rec17 -and $rec17.Output.Count -eq 1) { $rec17.Output[0] } else { $null }
    # A recorded Get-CaseLeftovers call's reads, as L08 checks them: snapshots of the three properties alone, and no
    # filtered read.
    $readsOf = {
      param($Rec)
      $p = Test-SnapshotProps $Rec
      $filtered = @($Rec.Calls | Where-Object { $_.HasFilter }).Count
      [pscustomobject]@{ Ok = ($p.Ok -and $filtered -eq 0); Why = "$($p.Why) Filtered calls: $filtered." }
    }

    Invoke-ScopeCase 'L14' @('g02-possibly-ended', 'g13-no-descendant-record') 'An orphan whose parent was a recorded descendant of a case root is tied to the case, gets exactly one warning line, is not counted, and is left running' {
      if ($fx14.Error) { return Get-FixtureVerdict $fx14 }
      $bad = Get-LeftVerdict $rec14 $left14
      if ($bad) { return $bad }
      $reads = & $readsOf $rec14
      $heads = @(Get-HeadGroups $left14.PossiblyLeftBehind $fx14.O)
      $tied = $heads.Count -eq 1 -and $heads[0].Tied -eq $true
      $own = Test-HoldsProcess $left14.Own $fx14.O
      $reports = Get-ReportCount $fx14.O
      $counted = Get-CountedCount $fx14.O
      New-Verdict ($reads.Ok -and $null -eq $stop14 -and $heads.Count -eq 1 -and $tied -and -not $own -and $reports -eq 1 -and $counted -eq 0 -and (Test-Survived $fx14.O)) "Reads: $($reads.Why) The stop's error: $(if ($null -eq $stop14) { 'none' } else { Format-Text $stop14 }). O, $($fx14.O.Id), the ping of the killed D, $($fx14.D.Id): groups headed by it: $($heads.Count); tied: $tied; the case's own: $own. Warning lines for it: $reports. Times counted: $counted. It was ended: $($fx14.O.HasExited)."
    }
    Invoke-ScopeCase 'L15' @('g02-possibly-ended', 'g14-warn-every-orphan') 'An orphan born in the case''s window whose parent was never one of the run''s processes gets no warning line, is counted once, and is left running' {
      if ($fx14.Error) { return Get-FixtureVerdict $fx14 }
      $bad = Get-LeftVerdict $rec14 $left14
      if ($bad) { return $bad }
      $reads = & $readsOf $rec14
      $heads = @(Get-HeadGroups $left14.PossiblyLeftBehind $fx14.Amb2Ping)
      $untied = $heads.Count -eq 1 -and $heads[0].Tied -eq $false
      $reports = Get-ReportCount $fx14.Amb2Ping
      $counted = Get-CountedCount $fx14.Amb2Ping
      New-Verdict ($reads.Ok -and $null -eq $stop14 -and $untied -and $reports -eq 0 -and $counted -eq 1 -and (Test-Survived $fx14.Amb2Ping)) "Reads: $($reads.Why) The stop's error: $(if ($null -eq $stop14) { 'none' } else { Format-Text $stop14 }). Ambient 2's ping, $($fx14.Amb2Ping.Id): groups headed by it: $($heads.Count); untied: $untied. Warning lines for it: $reports. Times counted: $counted. It was ended: $($fx14.Amb2Ping.HasExited)."
    }
    Invoke-ScopeCase 'L16' @('g14-warn-every-orphan', 'g15-tie-ignores-order') 'An orphan named a child of a recorded descendant created after it is not tied to the case' {
      if ($fx14.Error) { return Get-FixtureVerdict $fx14 }
      $bad = Get-LeftVerdict $rec16 $left16
      if ($bad) { return $bad }
      $reads = & $readsOf $rec16
      $heads = @(Get-HeadGroups $left16.PossiblyLeftBehind $fx14.Amb1Ping)
      $untied = $heads.Count -eq 1 -and $heads[0].Tied -eq $false -and [int]$heads[0].ParentProcessId -eq $fx14.D.Id
      New-Verdict ($reads.Ok -and $untied) "Reads: $($reads.Why) Ambient 1's ping, $($fx14.Amb1Ping.Id), named a child of D, $($fx14.D.Id), which was created after it: groups headed by it: $($heads.Count); untied with D as its parent: $untied."
    }
    Invoke-ScopeCase 'L17' @('g14-warn-every-orphan', 'g16-tie-ignores-gone') 'An orphan named a child of a recorded descendant that went before it was created is not tied to the case' {
      if ($fx14.Error) { return Get-FixtureVerdict $fx14 }
      $bad = Get-LeftVerdict $rec17 $left17
      if ($bad) { return $bad }
      $reads = & $readsOf $rec17
      $heads = @(Get-HeadGroups $left17.PossiblyLeftBehind $fx14.Amb2Ping)
      $untied = $heads.Count -eq 1 -and $heads[0].Tied -eq $false -and [int]$heads[0].ParentProcessId -eq $fx14.D.Id
      New-Verdict ($reads.Ok -and $untied) "Reads: $($reads.Why) Ambient 2's ping, $($fx14.Amb2Ping.Id), named a child of D, $($fx14.D.Id), which went before it was created: groups headed by it: $($heads.Count); untied with D as its parent: $untied."
    }
    Invoke-ScopeCase 'L19' @('g19-tie-tolerance-1s') 'An orphan named a child of a recorded descendant is untied when the record went 2 ms before it was created, and tied when it went 0.5 ms before' {
      if ($fx14.Error) { return Get-FixtureVerdict $fx14 }
      if ($null -eq $l19) { return New-Verdict $false "L17's group for ambient 2's ping, or D's one record, was not found: groups headed by the ping: $($heads19.Count); records of D: $($dRecs.Count)." }
      $tieOf = {
        param($Rec)
        $out = if ($null -ne $Rec -and $null -eq $Rec.Error -and $Rec.Output.Count -eq 1) { $Rec.Output[0] } else { $null }
        if ($null -eq $out) { return 'no answer' }
        $h = @(Get-HeadGroups $out.PossiblyLeftBehind $fx14.Amb2Ping)
        if ($h.Count -ne 1 -or [int]$h[0].ParentProcessId -ne $fx14.D.Id -or $h[0].CreationDate.ToUniversalTime().Ticks -ne $l19.Born.Ticks) { return "groups headed by it with D as its parent and the creation time set against: $($h.Count)" }
        if ($h[0].Tied -eq $true) { 'tied' } else { 'untied' }
      }
      $at2 = & $tieOf $l19.A
      $at05 = & $tieOf $l19.B
      New-Verdict ($l19.CreatedHolds -and $at2 -ceq 'untied' -and $at05 -ceq 'tied' -and $l19.Restored) "D's record was created no later than ambient 2's ping, $($fx14.Amb2Ping.Id): $($l19.CreatedHolds). Gone 2 ms before the ping: $at2. Gone 0.5 ms before: $at05. D's record restored exactly: $($l19.Restored)."
    }
    Stop-Tracked
    $script:plantedLeftovers = @()

    # L09, static: the text of the check, its report, Stop-RunProcesses, the pins, the dead-root walk, and from
    # E1.4-T01-S04 (#0392) the recorder and the count writer, read by the PowerShell parser.
    $fx9 = New-FixtureOrError {
      $tokens = $null
      $errors = $null
      $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'keeper-common.ps1'), [ref]$tokens, [ref]$errors)
      $findFunction = { param($n) $ast.Find({ param($a) $a -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $a.Name -ceq $n }, $true) }
      $pieces = [ordered]@{}
      foreach ($n in 'Get-CaseLeftovers', 'Write-CaseLeftovers', 'Stop-RunProcesses', 'Register-OwnRoot', 'Register-ClaimRoot', 'Update-CaseDescendants', 'Write-CaseLeftoverCount', 'Format-CaseLeftoverCount') { $f = & $findFunction $n; $pieces[$n] = if ($null -ne $f) { $f.Extent.Text } else { $null } }
      $walk = $null
      $ownTree = & $findFunction 'Get-OwnTree'
      if ($null -ne $ownTree) {
        foreach ($if in @($ownTree.FindAll({ param($a) $a -is [System.Management.Automation.Language.IfStatementAst] }, $true))) {
          foreach ($clause in $if.Clauses) { if ($clause.Item1.Extent.Text -cmatch '\A\$r\.Pinned\z') { $walk = $clause.Item1.Extent.Text + ' ' + $clause.Item2.Extent.Text } }
        }
      }
      $pieces['the dead-root walk'] = $walk
      $cs = $ast.Find({ param($a) $a -is [System.Management.Automation.Language.StringConstantExpressionAst] -and $a.Value.Contains('public sealed class ProcessPin') }, $true)
      $csText = if ($null -ne $cs) { $cs.Value } else { '' }
      $i = $csText.IndexOf('public sealed class FileCapture', [StringComparison]::Ordinal)
      $j = $csText.IndexOf('public static class ProcessIdentity', [StringComparison]::Ordinal)
      $k = $csText.IndexOf('public sealed class ProcessPin', [StringComparison]::Ordinal)
      $pieces['FileCapture'] = if ($i -ge 0 -and $j -gt $i) { $csText.Substring($i, $j - $i) } else { $null }
      $pieces['ProcessPin'] = if ($k -ge 0) { $csText.Substring($k) } else { $null }
      # The instrument is shown to find each name before its silence is believed: every pattern MUST match its probe.
      $known = @('Get-OwnCommandLine', 'Get-OwnTree', 'Stop-OwnTree' | ForEach-Object { $g = & $findFunction $_; if ($null -ne $g) { $g.Extent.Text } }) -join "`n"
      $probe = $known + "`n" + 'Get-Process -Id 1; [Diagnostics.Process]::GetProcesses(); ExecutablePath'
      [pscustomobject]@{ ParseErrors = @($errors).Count; Pieces = $pieces; Probe = $probe }
    }
    Invoke-ScopeCase 'L09' @('g01-leftover-cmdline', 'g08-check-uses-get-process') 'The text of Get-CaseLeftovers, Write-CaseLeftovers, Stop-RunProcesses, the pins, the dead-root walk, the recorder and the count writer names no command line, image path or other process read, and calls Get-CimInstance nowhere' {
      if ($fx9.Error) { return Get-FixtureVerdict $fx9 }
      $patterns = [ordered]@{ 'CommandLine' = 'CommandLine'; 'ExecutablePath' = 'ExecutablePath'; 'Get-Process' = 'Get-Process(?![A-Za-z])'; 'GetProcesses' = 'GetProcesses'; 'Get-OwnCommandLine' = 'Get-OwnCommandLine'; '-SparingHolders' = '-SparingHolders'; 'Get-CimInstance' = 'Get-CimInstance' }
      $blind = @($patterns.Keys | Where-Object { $fx9.Probe -notmatch $patterns[$_] })
      $missing = @($fx9.Pieces.Keys | Where-Object { [string]::IsNullOrEmpty($fx9.Pieces[$_]) })
      $hits = @(foreach ($piece in $fx9.Pieces.Keys) { foreach ($name in $patterns.Keys) { if ($fx9.Pieces[$piece] -match $patterns[$name]) { "$piece names $name" } } })
      New-Verdict ($fx9.ParseErrors -eq 0 -and $blind.Count -eq 0 -and $missing.Count -eq 0 -and $hits.Count -eq 0) "Parse errors: $($fx9.ParseErrors). Patterns that missed their probe: $(Format-Pids $blind). Pieces not found: $(Format-Pids $missing). Found: $(Format-Pids $hits)."
    }

    # L18 (E1.4-T01-S04, #0392; D144 C11, as the architect ruled it, Q5 and Q7): the count line's text, and, from the
    # text read by the PowerShell parser, that the run's record of its own processes is named by the recorder,
    # Get-CaseLeftovers and Write-CaseLeftovers alone, that the recorder and the count writer read no process
    # themselves, and that each of the keeper lane's files calls the count writer once, just before its exit. Each
    # pattern is first shown to find its probe.
    $fx18 = New-FixtureOrError {
      $texts = [ordered]@{}
      foreach ($n in 0, 1, 3) { $texts[[string]$n] = [string](Format-CaseLeftoverCount -Count $n) }
      $tokens = $null
      $errors = $null
      $ast = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'keeper-common.ps1'), [ref]$tokens, [ref]$errors)
      $functions = @($ast.FindAll({ param($a) $a -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true))
      $recordRx = '(?<![A-Za-z0-9_-])caseDescendants(?![A-Za-z0-9_])'
      $naming = @($functions | Where-Object { $_.Extent.Text -cmatch $recordRx } | ForEach-Object { $_.Name })
      $recorder = @($functions | Where-Object { $_.Name -ceq 'Update-CaseDescendants' } | ForEach-Object { $_.Extent.Text }) -join "`n"
      $writer = @($functions | Where-Object { $_.Name -ceq 'Write-CaseLeftoverCount' -or $_.Name -ceq 'Format-CaseLeftoverCount' } | ForEach-Object { $_.Extent.Text }) -join "`n"
      # The count writer's call and the file's exit: the call MUST be the file's one call of Write-CaseLeftoverCount, and
      # the top-level statement just before its last, which is Exit-ConformanceRun or Exit-Run. $null when it holds.
      $checkCall = {
        param($FileAst)
        $calls = @($FileAst.FindAll({ param($a) $a -is [System.Management.Automation.Language.CommandAst] -and $a.GetCommandName() -ceq 'Write-CaseLeftoverCount' }, $true))
        if ($calls.Count -ne 1) { return "calls the count writer $($calls.Count) times" }
        $st = @($FileAst.EndBlock.Statements)
        $nameOf = { param($s) if ($s -is [System.Management.Automation.Language.PipelineAst] -and $s.PipelineElements.Count -eq 1 -and $s.PipelineElements[0] -is [System.Management.Automation.Language.CommandAst]) { $s.PipelineElements[0].GetCommandName() } else { '' } }
        if ($st.Count -lt 2) { return 'has fewer than two statements' }
        $last = & $nameOf $st[$st.Count - 1]
        if ($last -cne 'Exit-ConformanceRun' -and $last -cne 'Exit-Run') { return 'does not end with its exit' }
        if ((& $nameOf $st[$st.Count - 2]) -cne 'Write-CaseLeftoverCount') { return 'does not call the count writer just before its exit' }
        $null
      }
      $probeTokens = $null
      $probeErrors = $null
      $goodProbe = [System.Management.Automation.Language.Parser]::ParseInput("Write-Host 'x'`nWrite-CaseLeftoverCount`nExit-ConformanceRun`n", [ref]$probeTokens, [ref]$probeErrors)
      $badProbe = [System.Management.Automation.Language.Parser]::ParseInput("Write-CaseLeftoverCount`nWrite-Host 'x'`nExit-Run`n", [ref]$probeTokens, [ref]$probeErrors)
      $files = @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'test-*.ps1' -File | Sort-Object Name)
      $fileProblems = @(foreach ($file in $files) {
          $ft = $null
          $fe = $null
          $fa = [System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$ft, [ref]$fe)
          if (@($fe).Count -gt 0) { "$($file.Name) does not parse"; continue }
          $why = & $checkCall $fa
          if ($null -ne $why) { "$($file.Name) $why" }
        })
      [pscustomobject]@{
        ParseErrors = @($errors).Count; Texts = $texts; Naming = $naming; RecordRx = $recordRx; Recorder = $recorder; Writer = $writer
        GoodProbe = (& $checkCall $goodProbe); BadProbe = (& $checkCall $badProbe); Files = $files.Count; FileProblems = $fileProblems
      }
    }
    Invoke-ScopeCase 'L18' @('g17-count-nonzero-only', 'g21-stop-reads-record') 'The count line is printed for a count of 0, 1 and 3 with its noun agreeing, the record is named by the recorder, Get-CaseLeftovers and Write-CaseLeftovers alone, the recorder and the count writer read no process, and each of the lane''s files calls the count writer once, just before its exit' {
      if ($fx18.Error) { return Get-FixtureVerdict $fx18 }
      $want = [ordered]@{
        '0' = '0 processes born in the window whose parent is gone could not be tied to the case; none was ended.'
        '1' = '1 process born in the window whose parent is gone could not be tied to the case; none was ended.'
        '3' = '3 processes born in the window whose parent is gone could not be tied to the case; none was ended.'
      }
      $wrongText = @($want.Keys | Where-Object { $fx18.Texts[$_] -cne $want[$_] })
      $allowed = @('Update-CaseDescendants', 'Get-CaseLeftovers', 'Write-CaseLeftovers')
      $recordBlind = $fx18.Recorder -cnotmatch $fx18.RecordRx
      $outside = @($fx18.Naming | Where-Object { $allowed -cnotcontains $_ })
      $patterns = [ordered]@{ 'CommandLine' = 'CommandLine'; 'ExecutablePath' = 'ExecutablePath'; 'Get-Process' = 'Get-Process(?![A-Za-z])'; 'GetProcesses' = 'GetProcesses'; 'Get-OwnCommandLine' = 'Get-OwnCommandLine'; '-SparingHolders' = '-SparingHolders'; 'Get-CimInstance' = 'Get-CimInstance' }
      $probe = 'Get-CimInstance -Property CommandLine,ExecutablePath; Get-Process -Id 1; [Diagnostics.Process]::GetProcesses(); Get-OwnCommandLine $e; Get-OwnTree -SparingHolders'
      $blind = @($patterns.Keys | Where-Object { $probe -notmatch $patterns[$_] })
      $parts = [ordered]@{ 'the recorder' = $fx18.Recorder; 'the count writer' = $fx18.Writer }
      $reads = @(foreach ($part in $parts.Keys) { foreach ($name in $patterns.Keys) { if ($parts[$part] -match $patterns[$name]) { "$part names $name" } } })
      $missing = @($parts.Keys | Where-Object { [string]::IsNullOrEmpty($parts[$_]) })
      $probesOk = $null -eq $fx18.GoodProbe -and $null -ne $fx18.BadProbe
      $ok = $wrongText.Count -eq 0 -and $fx18.ParseErrors -eq 0 -and -not $recordBlind -and $outside.Count -eq 0 -and $blind.Count -eq 0 -and $reads.Count -eq 0 -and $missing.Count -eq 0 -and $probesOk -and $fx18.Files -ge 12 -and $fx18.FileProblems.Count -eq 0
      New-Verdict $ok "Counts whose line is not the ruled text: $(Format-Pids $wrongText). Parse errors: $($fx18.ParseErrors). The record's pattern missed the recorder: $recordBlind. Functions outside the three that name the record: $(Format-Pids $outside). Patterns that missed their probe: $(Format-Pids $blind). Found: $(Format-Pids $reads). Pieces not found: $(Format-Pids $missing). The call check found its probe and refused the misplaced one: $probesOk. Lane files read: $($fx18.Files); their problems: $(Format-Pids $fx18.FileProblems)."
    }

    # L20 (E1.4-T01-S04, #0392; D144 C11, as the architect ruled it): the recorder's Gone cut for a reused PID, on a
    # record alone, starting and ending no process. The run's record, $script:caseDescendants, is set aside whole, and
    # a table holding one record is put in its place: a PID that runs no process, created at t0. Update-CaseDescendants
    # then reads a made-up snapshot of one entry, that PID created at t1, later than t0, so another process holds the
    # PID, with a parent's PID that is no root's, and a read time later than t1. The record's Gone MUST be t1, not the
    # read time. The PID and the parent's PID are odd, and Windows gives every process a PID that is a multiple of 4,
    # so no process runs with either. The PID is also checked against every root of the run, every key of the run's
    # record and a real snapshot, and the parent's PID against every root of the run and against the PID. The
    # recorder's walk (Get-OwnTree over the run's roots) finds nothing in that snapshot: no root's PID is in it, so no
    # root that runs is found, and no entry's parent is a root's PID, so no dead pinned root has a child in it. The
    # case shows the walk empty, and the table still one record after the call. The run's own record, never touched,
    # is put back as the same table.
    $fx20 = New-FixtureOrError {
      $rootIds = @(foreach ($r in @($script:ownRoots)) { [int](Get-RootIdentity $r 'L20').Id })
      $real = @(Get-ProcessSnapshot)
      $realIds = [System.Collections.Generic.HashSet[int]]::new()
      foreach ($e in $real) { $null = $realIds.Add([int]$e.ProcessId) }
      $saved = $script:caseDescendants
      $savedText = Get-LeftoverStateText
      $id = 999999
      while ($rootIds -contains $id -or $saved.ContainsKey($id) -or $realIds.Contains($id)) { $id += 2 }
      $pp = $id + 2
      while ($rootIds -contains $pp -or $pp -eq $id) { $pp += 2 }
      $t0 = [DateTime]::UtcNow.AddMinutes(-10)
      $t1 = $t0.AddSeconds(5)
      $readAt = $t0.AddMinutes(5)
      $rec = [pscustomobject]@{ Created = $t0; Gone = $null }
      $list = [System.Collections.Generic.List[object]]::new()
      $list.Add($rec)
      $table = @{}
      $table[$id] = $list
      $snap = @([pscustomobject]@{ ProcessId = [uint32]$id; ParentProcessId = [uint32]$pp; CreationDate = $t1 })
      $tree = @(Get-OwnTree @($script:ownRoots) $snap 'L20').Count
      $script:caseDescendants = $table
      try { Update-CaseDescendants $snap -ReadAt $readAt } finally { $script:caseDescendants = $saved }
      $restored = [object]::ReferenceEquals($script:caseDescendants, $saved) -and (Get-LeftoverStateText) -ceq $savedText
      [pscustomobject]@{ Gone = $rec.Gone; T1 = $t1; ReadAt = $readAt; Tree = $tree; Keys = $table.Count; Records = $list.Count; Restored = $restored; Odd = (($id % 4) -ne 0 -and ($pp % 4) -ne 0) }
    }
    Invoke-ScopeCase 'L20' @('g20-reuse-gone-unset') 'A record whose PID a process created at another time holds is marked gone at that creation time, not at the read time' {
      if ($fx20.Error) { return Get-FixtureVerdict $fx20 }
      $atT1 = $null -ne $fx20.Gone -and $fx20.Gone.Ticks -eq $fx20.T1.Ticks
      $atRead = $null -ne $fx20.Gone -and $fx20.Gone.Ticks -eq $fx20.ReadAt.Ticks
      New-Verdict ($atT1 -and $fx20.Odd -and $fx20.Tree -eq 0 -and $fx20.Keys -eq 1 -and $fx20.Records -eq 1 -and $fx20.Restored) "Gone at the later creation time: $atT1; at the read time: $atRead; unset: $($null -eq $fx20.Gone). PIDs that no process can have: $($fx20.Odd). Entries the recorder's walk found: $($fx20.Tree). PIDs and records in the table after the call: $($fx20.Keys), $($fx20.Records). The run's record restored: $($fx20.Restored)."
    }
  }
} finally {
  try {
    Stop-Tracked
    # The processes the L cases planted, each by its PID and the creation time read through the case's own Process
    # object, which still holds its handle: H02 reads each not alive at the end of the run.
    if ($null -ne $script:lFirst) {
      $script:lPlanted = @(for ($t = $script:lFirst; $t -lt $script:tracked.Count; $t++) {
          $p = $script:tracked[$t]
          try { New-OwnRoot -Id $p.Id -StartTime $p.StartTime.ToUniversalTime() } catch { }
        })
    }
    Restore-CaseEnvironment
    $leftBehind = @($script:tracked | Where-Object { -not $_.HasExited }).Count
  } finally {
    # The run's folder goes whatever the steps above threw, and a throw from them still fails the file after it.
    Remove-KeeperRunHome
  }
}

if ($leftBehind -eq 0) { Write-ConformanceResult -Name 'conformance.md#the-harness: H01 The run leaves no process it started behind [harness]' -Status PASS }
else { Write-ConformanceResult -Name 'conformance.md#the-harness: H01 The run leaves no process it started behind [harness]' -Status FAIL -Reason "$leftBehind process(es) this run started were still running after the cleanup." }
# H02 (#0309, the architect's condition 1): every process the L cases planted, each WMI stand-in launcher among
# them, was ended by the case through its own Process object in its cleanup, and reads not alive at the end of the
# run by its PID and the creation time the case read (Test-Alive).
if ($null -ne $script:lPlanted) {
  $h02 = 'conformance.md#the-harness: H02 Every process the L cases planted, each WMI stand-in launcher among them, reads not alive at the end of the run [harness]'
  $standIns = @($script:wmiStandIns)
  $planted = @($script:lPlanted)
  $aliveStandIns = @($standIns | Where-Object { Test-Alive $_ }).Count
  $alivePlanted = @($planted | Where-Object { Test-Alive $_ }).Count
  if ($standIns.Count -ge 3 -and $planted.Count -ge $standIns.Count -and $aliveStandIns -eq 0 -and $alivePlanted -eq 0) { Write-ConformanceResult -Name $h02 -Status PASS }
  else { Write-ConformanceResult -Name $h02 -Status FAIL -Reason "WMI stand-in launchers recorded: $($standIns.Count), still running: $aliveStandIns. Planted processes recorded: $($planted.Count), still running: $alivePlanted." }
}
# The count line of D144 C11 (keeper-common.ps1, Write-CaseLeftoverCount), once, before the summary line.
Write-CaseLeftoverCount
Exit-ConformanceRun
