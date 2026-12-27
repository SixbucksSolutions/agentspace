#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Plant tags for the cases that size a plan (E1.0-T03-S02, #0301; D131). A case that asserts the size a number of
# agents at once gets carries the tag of every plant of docs/conformance.md, "v1.0-T03-S02's cases and plants", that
# changes the size that number gets, in the form scripts\plant-verdict.ps1 reads: `(plant <id>-<name>)` or
# `(plants <id>-<name>, <id>-<name>)`, each tag under 32 characters.
#
# - The table below is written out from that document's plant tables, never computed from a program or a build: for
#   each plant, the counts of agents at once it changes are the ones its one edit moves, found by working D131's
#   figures through the edit (the footprint, the floor of `m` for 3 or more, the cap of 32). A count that no plant of
#   the table changes has no tag, and a case that has none says nothing here.
# - A tag MUST name only a plant the case fails on, so a count is added to the table only after the plant's edit is
#   worked through for it.
#
#   p1-old-footprint     D73's footprint again (half a vCPU and 2 GiB an agent, no base): s 4, m 8, l 16, xl 32, so 9 to
#                        12 get `l` and 17 to 28 get `xl`.
#   p2-no-base           BASE_MIB = 0: s 7, m 15, l 31, xl 63 at the vCPUs' base, so 13 to 15 get `m` and 29 to 31 `l`.
#   p3-edge-lt           `<` where `<=` decides a size holds the agents: 12 gets `l`, 28 gets `xl`.
#   p4-no-agent-cap      The cap of 32 removed: 33 to 60 get `xl`, and the limit, and so the message's figure, is `xl`'s 60,
#                        so every count of 33 or more fails it, and the function below answers p4 for every one.
#   p15-small-build-floor  The floor of `m` for 3 or more removed: 3 and 4 get `s`.
#
# One plant is E1.15-T02-S13's (#0575; D206 G4d), of docs/conformance.md, "v1.15-T02-S13's cases and plants":
#
#   xs1-plan-picks-4xl     The ladder's last size is `4xl`, 64 vCPUs and 256 GiB, in place of `xl`: 29 to 32 get `4xl`.

$script:PspTags = @{
  3 = @('p15-small-build-floor'); 4 = @('p15-small-build-floor')
  9 = @('p1-old-footprint'); 10 = @('p1-old-footprint'); 11 = @('p1-old-footprint'); 12 = @('p1-old-footprint', 'p3-edge-lt')
  13 = @('p2-no-base'); 14 = @('p2-no-base'); 15 = @('p2-no-base')
  17 = @('p1-old-footprint'); 18 = @('p1-old-footprint'); 19 = @('p1-old-footprint'); 20 = @('p1-old-footprint'); 21 = @('p1-old-footprint')
  22 = @('p1-old-footprint'); 23 = @('p1-old-footprint'); 24 = @('p1-old-footprint'); 25 = @('p1-old-footprint'); 26 = @('p1-old-footprint')
  27 = @('p1-old-footprint'); 28 = @('p1-old-footprint', 'p3-edge-lt')
  29 = @('p2-no-base', 'xs1-plan-picks-4xl'); 30 = @('p2-no-base', 'xs1-plan-picks-4xl'); 31 = @('p2-no-base', 'xs1-plan-picks-4xl')
  32 = @('xs1-plan-picks-4xl')
}

# The GiB of memory a plan's lease asks for by itself, by the agents at once of its busiest turn (E1.16-T02-S01, #0608;
# D217 M4, the story's pin P7), written out, never computed: D131's 4.0 + 1.0n GiB, but 16 for 3 or 4 agents, where the
# floor of `m` and not that fit picks the size. A plan of more than 32 agents has no size, and asks for none. Its plants
# are conformance/lease-cli/plants/README.md's "The v1.16 memory and plan plants".
$script:PspMemory = @{
  1 = 5; 2 = 6; 3 = 16; 4 = 16; 5 = 9; 6 = 10; 7 = 11; 8 = 12; 9 = 13; 10 = 14; 11 = 15; 12 = 16; 13 = 17; 14 = 18; 15 = 19; 16 = 20
  17 = 21; 18 = 22; 19 = 23; 20 = 24; 21 = 25; 22 = 26; 23 = 27; 24 = 28; 25 = 29; 26 = 30; 27 = 31; 28 = 32; 29 = 33; 30 = 34; 31 = 35; 32 = 36
}

# The problems with a lease's memory_gib, for a lease of a plan of $Agents agents at once and no --memory: the table's
# figure, or no member when the table has none.
function Get-PspMemoryProblems {
  param([Parameter(Mandatory)]$Doc, [Parameter(Mandatory)][int]$Agents)
  $p = [System.Collections.Generic.List[string]]::new()
  $want = $script:PspMemory[$Agents]
  if ($null -eq $want) { if ($Doc.ContainsKey('memory_gib')) { $p.Add("A lease of a plan of $Agents agents, which no size holds, has a memory_gib") } }
  elseif (-not $Doc.ContainsKey('memory_gib')) { $p.Add("The lease of a plan of $Agents agents has no memory_gib") }
  elseif (($Doc['memory_gib'] -isnot [int] -and $Doc['memory_gib'] -isnot [long]) -or $Doc['memory_gib'] -ne $want) { $p.Add("memory_gib is not $want, a plan of $Agents agents' own") }
  return , $p
}

# The tag of a case that asserts the size $Agents agents at once get, with a leading space for a name to end in, or ''
# for a count no plant changes. A name MUST NOT carry the tag of a count it does not assert.
function Get-PspTag {
  param([Parameter(Mandatory)][int]$Agents)
  $ids = @(if ($Agents -ge 33) { 'p4-no-agent-cap' } else { $script:PspTags[$Agents] })
  if ($ids.Count -eq 0 -or $null -eq $ids[0]) { return '' }
  if ($ids.Count -eq 1) { return " (plant $($ids[0]))" }
  return " (plants $($ids -join ', '))"
}
