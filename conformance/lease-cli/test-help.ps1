#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check (D34): help at every level of the lease CLI, and --help in odd positions.
# It runs the program AGENTSPACE_CMD names, as a separate process, in a throwaway home, and compares
# its stdout with the help blocks that docs/lease-api.md gives, read at run time.
# It never reads or writes the real ~/.ssh or %USERPROFILE%\.agentspace, and loads no prototype code.
# Run: pwsh -NoProfile -File conformance/lease-cli/test-help.ps1
# Exits 0 when every check passed, 1 when any failed, 2 when none failed but any was skipped.
#
# Each check of `lease create`'s help carries the tag of plant p13-help-no-xs (docs/conformance.md, "v1.0-T03-S02's cases
# and plants"), the help's --size row and closing paragraph put back to the sizes without xs: the help block of the doc
# is compared with the program's, so any change of the program's create help fails it. From #0573 the same checks carry
# ws8-help-no-windows (conformance/lease-cli/plants/README.md), which puts the old --resident row back, and from #0574
# cs9-help-no-class, which leaves the --class rows out. #0574 (D206 G4c) changes the usage lines, the --size row and the
# closing paragraph, and adds the --class rows. From #0586 they carry lb9-help-no-label too, which leaves the --label rows
# out; #0586 (D210 Y9) adds those rows and [--label <text>] in the last usage line. #0606 (D217) adds a usage line for
# --memory and --disk, their rows after --class's, and a closing line that says neither can be met yet; no md plant
# of #0606 edits the help. #0608 (D217 M1 to M4) serves memory: the --size row gives each Linux size's memory as its C type's and
# names --memory, and the --memory row gives its default, the most of each size and what a plan asks. #0609 (D217 K3, K4) serves
# disks: the --disk row says when the lease is ready and that a disk outlives it, and the closing line is gone. #0625 (D230 X3;
# D234 P3) takes the speed out of the last usage line's --disk and out of the --disk row, which says that a disk has a size
# alone; plant md28 puts v1.16's help back. #0664 (D248) adds --for and words the --label rows anew, for a ticket with a word
# behind it: the last usage line becomes two, and the --for rows stand right before --label's, so the create help carries
# fr15-help-no-for too, which leaves the --for rows out.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')

$h = $null
try {
  $h = New-ConformanceHome
  $blocks = Get-ConformanceHelpBlocks
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'

  # The eight levels, each asked in both spellings (lease-api.md#command-lines: -h and --help); touch is from v1.05 (#0432).
  $levels = [ordered]@{
    'agentspace'               = @()
    'agentspace lease'         = @('lease')
    'agentspace lease create'  = @('lease', 'create')
    'agentspace lease get'     = @('lease', 'get')
    'agentspace lease renew'   = @('lease', 'renew')
    'agentspace lease touch'   = @('lease', 'touch')
    'agentspace lease release' = @('lease', 'release')
    'agentspace lease list'    = @('lease', 'list')
  }
  foreach ($level in $levels.Keys) {
    $anchor = $level -replace ' ', '-'
    foreach ($flag in '--help', '-h') {
      $line = @($levels[$level]) + $flag
      Test-ConformanceHelpRun -ConformanceHome $h -Level $level -Blocks $blocks -Arguments $line `
        -Name "lease-api.md#${anchor}: $(Format-ConformanceLine $line) prints the help block of the doc, exit 0$(if ($level -ceq 'agentspace lease create') { ' (plants p13-help-no-xs, ws8-help-no-windows, cs9-help-no-class, lb9-help-no-label, md28-help-offers-speed, fr15-help-no-for)' })"
    }
  }

  # --help in any position, and in any case (lease-api.md#command-lines, "Which error is reported", rule 1).
  $odd = @(
    @{ Line = @('lease', 'create', '--ttl', '--help'); Level = 'agentspace lease create'; Why = 'in a flag value position' }
    @{ Line = @('lease', 'create', '--ttl', '-H'); Level = 'agentspace lease create'; Why = 'as -H in a flag value position' }
    @{ Line = @('LEASE', 'CREATE', '-H'); Level = 'agentspace lease create'; Why = 'with the command and the flag in capitals' }
    @{ Line = @('lease', 'create', '--help', '--ttl', '99d'); Level = 'agentspace lease create'; Why = 'before a bad value, which is never checked' }
    @{ Line = @('lease', 'create', '--bogus', '--project', '-h'); Level = 'agentspace lease create'; Why = 'after an unknown option and a flag with no value' }
    @{ Line = @('lease', 'create', '--project', 'x', '--project', 'y', '--help'); Level = 'agentspace lease create'; Why = 'after a flag given twice' }
    @{ Line = @('lease', 'renew', $id, '--ttl', '-H'); Level = 'agentspace lease renew'; Why = 'as -H after the ID and --ttl' }
    @{ Line = @('lease', 'get', $id, $id, '--help'); Level = 'agentspace lease get'; Why = 'after an unexpected second ID' }
    @{ Line = @('lease', 'list', '--state', 'ready', '--state', '--HELP'); Level = 'agentspace lease list'; Why = 'as --HELP in a flag value position' }
    @{ Line = @('Lease', '--bogus', '--Help'); Level = 'agentspace lease'; Why = 'after an unknown option, at the lease level' }
    @{ Line = @('--help', 'lease'); Level = 'agentspace'; Why = 'before the command, which prints the top level' }
    @{ Line = @('--help', 'frob'); Level = 'agentspace'; Why = 'before an unknown command' }
    @{ Line = @('lease', '--help', 'frob'); Level = 'agentspace lease'; Why = 'before an unknown subcommand' }
    @{ Line = @('--bogus', '--help'); Level = 'agentspace'; Why = 'after an unknown option, at the top level' }
  )
  foreach ($case in $odd) {
    Test-ConformanceHelpRun -ConformanceHome $h -Level $case.Level -Blocks $blocks -Arguments $case.Line `
      -Name "lease-api.md#command-lines: $(Format-ConformanceLine $case.Line) prints the help of '$($case.Level)', $($case.Why)$(if ($case.Level -ceq 'agentspace lease create') { ' (plants p13-help-no-xs, ws8-help-no-windows, cs9-help-no-class, lb9-help-no-label, md28-help-offers-speed, fr15-help-no-for)' })"
  }

  # --help= is a value, never a request for help (lease-api.md#command-lines: a flag's value).
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--project', 'x', '--ttl=--help')
  $p = Get-ConformanceErrorProblems -Run $r -Code invalid_value -Field ttl
  Complete-ConformanceCheck -Name "lease-api.md#command-lines: $(Format-ConformanceLine @('lease', 'create', '--project', 'x', '--ttl=--help')) takes --help as the value, so the TTL is refused" -Problems $p
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--project', 'x', '--ttl=-h')
  $p = Get-ConformanceErrorProblems -Run $r -Code invalid_value -Field ttl
  Complete-ConformanceCheck -Name "lease-api.md#command-lines: $(Format-ConformanceLine @('lease', 'create', '--project', 'x', '--ttl=-h')) takes -h as the value, so the TTL is refused" -Problems $p
  # create's help holds the two parts that changed in v0.12 and that D131 did not touch, byte for byte, written out here from
  # lease-api.md's "Three parts of this help changed in v0.12" (D93; pin P24) and not read from the doc, so that a doc and a
  # program that drifted together would still be caught. Each part is its lines, joined with a line feed.
  $v012Parts = @(
    @('  --platform <os/arch>  Default linux/arm64. Also accepts aarch64 for arm64,', '                        and x86_64 for amd64.'),
    @('  --profile <name>      Default agent-linux, or agent-windows on windows/amd64.', '                        Accepts name or name@version.')
  )
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--help')
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($part in $v012Parts) {
    $want = ($part -join "`n") + "`n"
    if (-not ([string]$r.Stdout).Contains($want)) { $p.Add("The help lacks this part, byte for byte: $(ConvertTo-ConformanceMasked ($part[0]))") }
  }
  foreach ($old in 'Default linux/arm64. Also accepts aarch64 for arm64.', 'Default agent-linux. Accepts name or name@version.') {
    if (([string]$r.Stdout).Contains($old)) { $p.Add("The help still holds the part v0.12 replaced: $old") }
  }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds the two parts v0.12 changed and D131 did not, written out byte for byte" -Problems $p

  # D131's two parts of create's help, written out from lease-api.md's help block for lease create and the architect's ruling
  # R3, byte for byte, one check for each: the --size row, which names xs and says it is for linux only, and the closing
  # paragraph's first three lines, which say on which platforms xs can be met. The --size row's old words, "with 4 GiB of
  # memory for each", are false for xs, and the old closing lines and row are kept here as history, to be absent. The
  # --plan row of the architect's ruling R7 is the third part: its old second line, "subagents. Picks the smallest size
  # that holds its busiest turn.", is false from D131's floor of m for 3 or more agents, and is kept here as history too.
  # From #0573 (D206 G4b) all three say what windows/amd64 takes, xl and 2xl alone, and the sizes' default there; the
  # words that v1.15's first turn wrote for them are history too, to be absent. From #0574 (D206 G4c) the --size row says
  # class c's default and memory, four lines, and the closing paragraph says where a class is met; #0573's three lines of
  # the --size row are history, to be absent.
  # From v1.2 the closing paragraph begins 'In v3 only', for contract v3 (D138 R3, ruled for #0352; lease-api.md, Changes
  # from v2), and v1.0's 'In v2 only these can be met:' is history, to be absent. From v1.13 the --size row is three lines
  # and both name 2xl (D193 X7), so D131's words for them are history too, to be absent. From #0575 (D206 G4d) the
  # --size row is five lines, and the parts and rows name 4xl; the 2xl-only lines are history too, to be absent. From
  # #0594 (D206 G4f) the --size row says that a size is a minimum, with windows/amd64's memory at each, and the closing
  # paragraph names class r; #0574's and #0575's lines for a class are history too, to be absent. From #0608 (D217 M1) the
  # --size row's memory on Linux is the C types', and it ends naming --memory, not a class; the lines before are history. From
  # #0685 (D249) the --size row says that the default is the smallest size, windows/amd64's sizes begin at l, and the
  # usage lines name --yes, --force and --quiet; v1.19's words are history.
  $d131Parts = [ordered]@{
    'the --size row, which names xs and says it is for linux only' = @('  --size <size>         Default the smallest: xs, or l on windows/amd64, xl with --gpu', '                        and 2xl with --class c. One of xs, s, m, l, xl, 2xl or 4xl: at', '                        least 2, 2, 4, 8, 16, 32 or 64 vCPUs and 4, 4, 8, 16, 32, 64 or', '                        128 GiB. windows/amd64 takes l, xl, 2xl and 4xl alone, with at', '                        least 32, 64, 64 or 128 GiB. A size is a minimum; --memory asks', '                        for more memory.')
    'the --plan row of ruling R7, which says a plan of 3 or more agents gets at least m' = @('  --plan <file>         Size the lease for a plan: a JSON file of turns, stories and', '                        subagents. Picks the smallest size that holds its busiest turn,', '                        and at least m from 3 agents, or l on windows/amd64. Not with', '                        --size.')
    'the closing paragraph, which says xs is met on linux/arm64 and linux/amd64' = @('In v3 only these can be met: linux/arm64 and linux/amd64 with agent-linux, at', 'the sizes xs, s, m, l, xl, 2xl and 4xl, and windows/amd64 with agent-windows, at', 'l, xl, 2xl and 4xl, since every Windows host has at least 32 GiB of memory.', 'A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.', 'A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and m and', 'r at l, xl, 2xl and 4xl.', 'Any other well-formed value gives an unsatisfiable lease, never a substitute.', 'So does a plan whose busiest turn, or the turn --turn names, no size holds.')
  }
  foreach ($key in $d131Parts.Keys) {
    $part = $d131Parts[$key]
    $want = ($part -join "`n") + "`n"
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not ([string]$r.Stdout).Contains($want)) { $p.Add("The help lacks this part, byte for byte: $(ConvertTo-ConformanceMasked ($part[0]))") }
    Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds D131's $key, written out byte for byte$(if ($key -match 'R7') { ' (no plant: p13 puts back the --size row and the closing paragraph, never the --plan row, so p13 leaves this check passing)' } else { ' (plant p13-help-no-xs)' })" -Problems $p
  }
  $p = [System.Collections.Generic.List[string]]::new()
  # #0586's old last usage line, `[--ttl <duration>] [--resident] [--wait]` alone, is the last one again from #0664, so it is not
  # in this list.
  foreach ($old in 'One of s, m, l or xl: at least 2, 4, 8 or 16 vCPUs,', 'with 4 GiB of memory for each.', 'In v2 only linux/arm64, agent-linux and the sizes s, m, l and xl can be met.', 'windows/amd64 with agent-windows, and the sizes s, m, l and xl on each.', 'One of xs, s, m, l or xl:', 'the sizes s, m, l and xl on each, and xs', 'Default m. One of xs, s, m, l, xl or 2xl', 'and size m or larger.', 'at m, l, xl and 2xl.', 'Default m, or xl on windows/amd64 or with --gpu. One of xs, s,', 'm, l, xl or 2xl: at least 2, 2, 4, 8, 16 or 32 vCPUs and 4, 8,', '16, 32, 64 or 128 GiB. windows/amd64 takes xl and 2xl alone.', '[--gpu <model>] [--turn <name>] [--ttl <duration>]', 'Size xs by default, or m. TTL 24h by default.', "                        subagents. Picks the smallest size that holds its busiest turn.`n", 'In v2 only these can be met:', 'One of xs, s, m, l, xl or 2xl:', '16 or 32 vCPUs and 4, 8, 16, 32, 64 or 128 GiB,', 'windows/amd64 takes xl and 2xl alone.', 'and size xl or 2xl.', 'and c needs size 2xl.', 'the sizes xs, s, m, l, xl and 2xl,', 'and 2xl, since every Windows host', 'at xl and 2xl.', 'c at 2xl, and m at xl and 2xl.', 'or with --class c 64 GiB at 2xl and 128 GiB at 4xl.', 'windows/amd64 takes xl, 2xl and 4xl alone.', 'A class, c or m, is met', 'm, the default, has 4 GiB', '4, 8, 16, 32 or 64 vCPUs and 4, 8, 16, 32, 64, 128 or 256 GiB.', 'A size is a minimum; a class asks for more memory.', 'No lease that asks for memory or a disk can be met', 'Not with --class. This build does not serve it yet', '[,iops=<n>][,mbps=<n>]', 'iops is 3000 to 80000', 'at most 500 for each GiB', 'a quarter of iops', "`n                               [--label <text>] [--ttl <duration>]", 'kept as #0553, or a keyword of up to 40', 'security_test. Unquoted, a shell reads', 'Default m, or xl on windows/amd64 or with --gpu, or 2xl with', 'at least 64, 64', 'every Windows host has at least 64 GiB', 'or xl on windows/amd64. Not with', 'm, 64, 128 or 256 at xl, 2xl or 4xl', 'r at xl, 2xl and 4xl.', "`nxl, 2xl and 4xl, since") {
    if (([string]$r.Stdout).Contains($old)) { $p.Add("The help still holds a line that an earlier release replaced: $old") }
  }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds none of the size lines that v0.09 to v1.12 wrote, nor v1.0's 'In v2 only these can be met:', which contract v3 replaced, nor v1.16's speeds of a disk, nor v1.15's usage line and rows of --label (plants p13-help-no-xs, ws8-help-no-windows, md28-help-offers-speed)" -Problems $p

  # v1.15's parts of create's help (#0544; lease-api.md's help block for lease create), written out here and not read
  # from the doc: the usage lines, which from #0574 name [--gpu <model> | --class <class>] and from #0586 [--label <text>], and
  # the --gpu rows, which follow the --size rows with no other option between.
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--help')
  $p = [System.Collections.Generic.List[string]]::new()
  $gpuRows = (@('  --gpu <model>         A GPU for the lease: l4 or l40s. Needs --platform windows/amd64', '                        and size xl, 2xl or 4xl. Not with --plan, --board, --epic or', '                        --resident.') -join "`n") + "`n"
  $usageLines = (@('Usage: agentspace lease create --project <name> [--platform <os/arch>] [--profile <name>]', '                               [--size <size> | --plan <file> | --board <id> --epic <ticket>]', '                               [--gpu <model> | --class <class>] [--turn <name>]', '                               [--memory <GiB>] [--disk <name>:<GiB>]... [--fast-scratch]', '                               [--for <project>] [--label <text>]', '                               [--ttl <duration>] [--resident] [--wait]', '                               [--yes | --force] [--quiet]') -join "`n") + "`n"
  $text = [string]$r.Stdout
  if (Test-ConformanceHostFlag -ConformanceHome $h) {
    $usageLines = $usageLines.Replace('--project <name> ', "--project <name> --host <name>`n                               ")
    if ($text -cnotmatch '(?m)^  --project <name> [^\n]+\n  --host <name> +Required\.') { $p.Add('The required --host row does not follow --project') }
  }
  if (-not $text.StartsWith($usageLines, [StringComparison]::Ordinal)) { $p.Add('The help does not start with the usage lines, byte for byte') }
  $atSize = $text.IndexOf("`n  --size <size> ", [StringComparison]::Ordinal)
  $atGpu = $text.IndexOf("`n" + $gpuRows, [StringComparison]::Ordinal)
  if ($atGpu -lt 0) { $p.Add('The help lacks the --gpu rows, byte for byte') }
  elseif ($atSize -lt 0 -or $atGpu -lt $atSize -or $text.Substring($atSize + 3, $atGpu - $atSize - 3) -match "`n  -") { $p.Add('The --gpu rows do not follow the --size rows') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds v1.15's usage lines and --gpu rows, written out byte for byte (plant md28-help-offers-speed)" -Problems $p

  # The --class rows of #0574, as #0594 words them (D206 G4c, G4f; lease-api.md's help block for lease create), written out here and not read from the
  # doc: they stand directly after the --gpu rows.
  $classRows = (@('  --class <class>       The memory the lease asks for, at the least: c, 64 GiB at 2xl or', '                        128 at 4xl; m, 32, 64, 128 or 256 at l, xl, 2xl or 4xl; r, 64,', '                        128, 256 or 512. With none, the size''s own minimum. Needs', '                        --platform windows/amd64, and c needs size 2xl or 4xl. Not with', '                        --gpu, --plan, --board, --epic or --resident.') -join "`n") + "`n"
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not $text.Contains("`n" + $gpuRows + $classRows)) { $p.Add('The help lacks the --class rows directly after the --gpu rows, byte for byte') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds the --class rows directly after the --gpu rows, written out byte for byte (plant cs9-help-no-class)" -Problems $p

  # #0606's --memory and --disk rows (D217, D219; lease-api.md's help block for lease create), written out here and not
  # read from the doc: each flag has one row with an example, and they stand directly after the --class rows and before
  # --plan's. From #0608 the --memory row gives its default, the most of each size and what a plan asks; the --disk row's
  # words say that the lease is unsatisfiable until #0609.
  $memoryRows = (@('  --memory <GiB>        The memory the lease asks for, at the least: 1 to 65536, as in 64.', '                        With none, the size''s own minimum. The most a size can have is', '                        16 GiB at xs and s, then 32, 64, 128, 256 and 512, or half of', '                        it with an l4. A plan asks for its own, and the larger counts.', '                        Not with --class.') -join "`n") + "`n"
  $scratchRows = (@('  --fast-scratch        A fast scratch disk at /data/fast-scratch on Linux or S: on', '                        Windows. It is empty at every start of the host. Keep only', '                        files you can make again there. Its size depends on the host.') -join "`n") + "`n"
  $diskRows = (@('  --disk <name>:<GiB>   A disk for the lease, as in agentspace-git-repo:128. Repeat it', '                        for up to 4 disks. The name is two words or more, with', '                        hyphens, that say what is on it or which ticket it is for. On', '                        Windows it is a letter, D to G, as in D:128. From 32 to 512 GiB,', '                        or to 16384 on Windows. A disk has a size alone. The lease is', '                        ready only once each disk is on its host, at /data/<name> on', '                        Linux. A disk stays when the lease ends, for the next one that', '                        names it.') -join "`n") + "`n"
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($flag in '--memory', '--disk', '--fast-scratch') { if ([regex]::Matches($text, "(?m)^  $flag ").Count -ne 1) { $p.Add("The help does not have one row for $flag") } }
  if (-not $text.Contains("`n" + $classRows + $memoryRows + $diskRows + $scratchRows + '  --plan <file> ')) { $p.Add('The help lacks the --memory, --disk and --fast-scratch rows between the --class and the --plan rows, byte for byte') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help names --memory and --disk, each with an example, in rows after --class's, written out byte for byte (plant md28-help-offers-speed)" -Problems $p

  # #0586's --label rows (D210 Y9), as #0664 words them (D248; lease-api.md's help block for lease create), written out here
  # and not read from the doc: they stand after the --turn rows and directly before --ttl's, with no other option between
  # but --for, which #0664 puts right before them.
  $forRows = (@('  --for <project>       The project the lease''s host is for, which its host''s name in the', '                        console shows in place of --project. For a throwaway host, whose', '                        own project is a name made up for it. It is not looked up.') -join "`n") + "`n"
  $labelRows = (@('  --label <text>        What the lease is for, which its host''s name in the console shows:', '                        a ticket, as in 0553, kept as #0553, alone or with a word behind', '                        it, as in 0553-tests, or a keyword of up to 40 letters, digits,', '                        ''.'', ''_'' and ''-'' that starts with a letter, as in security_test.', '                        Unquoted, a shell reads #0553 as a comment.') -join "`n") + "`n"
  $p = [System.Collections.Generic.List[string]]::new()
  $atTurn = $text.IndexOf("`n  --turn <name> ", [StringComparison]::Ordinal)
  $atLabel = $text.IndexOf("`n" + $labelRows + '  --ttl <duration> ', [StringComparison]::Ordinal)
  if ($atLabel -lt 0) { $p.Add('The help lacks the --label rows directly before the --ttl rows, byte for byte') }
  elseif ($atTurn -lt 0 -or $atLabel -lt $atTurn -or ($text.Substring($atTurn + 3, $atLabel - $atTurn - 2).Replace("`n" + $forRows, "`n")) -match "`n  -") { $p.Add('The --label rows do not follow the --turn rows') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds the --label rows between the --turn and the --ttl rows, written out byte for byte (plant lb9-help-no-label)" -Problems $p

  # #0664's --for rows (D248), directly before --label's.
  $p = [System.Collections.Generic.List[string]]::new()
  if ([regex]::Matches($text, '(?m)^  --for ').Count -ne 1) { $p.Add('The help does not have one row for --for') }
  if (-not $text.Contains("`n" + $forRows + '  --label <text> ')) { $p.Add('The help lacks the --for rows directly before the --label row, byte for byte') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds the --for rows directly before the --label rows, written out byte for byte (plants fr15-help-no-for, lb9-help-no-label)" -Problems $p

  # #0573's rows of --resident, which say that on windows/amd64 it is xl and takes no --size (lease-api.md's help block
  # for lease create; D206 G4b), written out here and not read from the doc.
  $p = [System.Collections.Generic.List[string]]::new()
  $residentRows = (@('  --resident            A long-lived lease, such as an architect''s between turns.', '                        Size xs by default, or m. On windows/amd64 it is xl: give no', '                        --size. TTL 24h by default.', '                        Not with --plan, --board or --epic.') -join "`n") + "`n"
  if (-not ([string]$r.Stdout).Contains($residentRows)) { $p.Add('The help lacks the --resident rows, byte for byte') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help says that a resident lease on windows/amd64 is xl and takes no --size, written out byte for byte (plant ws8-help-no-windows)" -Problems $p

  # v1.20's parts of create's help (#0685; D249 W5, W6, W9; lease-api.md's help block for lease create), written out here
  # and not read from the doc: what it says of a request, and the rows of the three switches, after --wait's and before
  # --help's.
  $p = [System.Collections.Generic.List[string]]::new()
  $firstLines = (@('Requests a lease for one agent of a project, and prints it as JSON.', 'Says on stderr how it parsed the request, before it does anything else.', 'With no --platform, or no --size and no plan, it then asks whether to go on. Where nobody', 'can answer it makes no lease and says so: name what you need, or give --yes.', 'Check the lease''s state before connecting: ready, pending or unsatisfiable.') -join "`n") + "`n"
  if (-not $text.Contains("`n`n" + $firstLines)) { $p.Add('The help lacks the lines that say how create reads a request, byte for byte') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help says that it says how it parsed a request, asks, and makes no lease where nobody can answer, written out byte for byte (plant rq23-help-no-reading)" -Problems $p
  $p = [System.Collections.Generic.List[string]]::new()
  $switchRows = (@('  -y, --yes             Take the request as it is parsed, and ask nothing. What is taken', '                        for a size or a platform left out MAY change with any version.', '  -f, --force           The same as --yes.', '  -q, --quiet           Leave out the line that says how the request was parsed. It is no', '                        yes: a line with no --platform or no --size needs one beside it.', '  -h, --help            Print this help and exit') -join "`n") + "`n"
  $atWait = $text.IndexOf("`n  --wait ", [StringComparison]::Ordinal)
  $atSwitches = $text.IndexOf("`n" + $switchRows, [StringComparison]::Ordinal)
  if ($atSwitches -lt 0) { $p.Add('The help lacks the rows of -y, -f and -q directly before --help''s, byte for byte') }
  elseif ($atWait -lt 0 -or $atSwitches -lt $atWait -or $text.Substring($atWait + 3, $atSwitches - $atWait - 3) -match "`n  -") { $p.Add('The rows of -y, -f and -q do not follow --wait''s') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: create's help holds the rows of -y, --yes, -f, --force, -q and --quiet after --wait's, written out byte for byte (plant rq23-help-no-reading)" -Problems $p

  # v1.12's one help line that changed (#0502; lease-api.md, "Changes in v1.12"): exit code 1's line in the help of
  # agentspace lease, written out here and not read from the doc.
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', '--help')
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not ([string]$r.Stdout).Contains("`n  1  Internal error, or your AWS sign-in has expired or is missing`n")) { $p.Add('The help lacks the line of exit code 1, byte for byte') }
  if (([string]$r.Stdout).Contains("`n  1  Internal error`n")) { $p.Add('The help still holds the line v1.12 replaced') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease: The help of agentspace lease says exit code 1 is an internal error or a sign-in that has expired or is missing, written out byte for byte (no plant: none of v1.12's plants edits the help)" -Problems $p

  # v1.13's one help line that changed (#0515; lease-api.md, "Changes in v1.13, within v3"): exit code 3's line in the
  # same help, written out here and not read from the doc.
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not ([string]$r.Stdout).Contains("`n  3  No lease has that ID, or the project is not known to agentspace`n")) { $p.Add('The help lacks the line of exit code 3, byte for byte') }
  if (([string]$r.Stdout).Contains("`n  3  No lease has that ID`n")) { $p.Add('The help still holds the line v1.13 replaced') }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease: The help of agentspace lease says exit code 3 is an ID no lease has or a project agentspace does not know, written out byte for byte (no plant: none of v1.13's plants edits the help)" -Problems $p
} catch {
  Write-ConformanceResult -Name 'test-help.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  if ($h) { Remove-ConformanceHome -ConformanceHome $h }
}
Exit-ConformanceRun
