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
# Each create help comparison covers the whole block. Separate checks below keep the key rows
# independent of both the program and the API reference, including the changes made by the plants.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')

$h = $null
try {
  $h = New-ConformanceHome
  $blocks = Get-ConformanceHelpBlocks
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'

  # Each level in both spellings (lease-api.md#command-lines).
  $levels = [ordered]@{
    'agentspace'               = @()
    'agentspace lease'         = @('lease')
    'agentspace lease create'  = @('lease', 'create')
    'agentspace lease get'     = @('lease', 'get')
    'agentspace lease renew'   = @('lease', 'renew')
    'agentspace lease touch'   = @('lease', 'touch')
    'agentspace lease release' = @('lease', 'release')
    'agentspace lease resize'   = @('lease', 'resize')
    'agentspace lease list'     = @('lease', 'list')
    'agentspace project'        = @('project')
    'agentspace project create' = @('project', 'create')
    'agentspace project limits' = @('project', 'limits')
    'agentspace project disks'  = @('project', 'disks')
    'agentspace project show'   = @('project', 'show')
    'agentspace copy'           = @('copy')
    'agentspace copy make'      = @('copy', 'make')
    'agentspace copy list'      = @('copy', 'list')
    'agentspace copy delete'    = @('copy', 'delete')
    'agentspace ssh'            = @('ssh')
  }
  foreach ($level in $levels.Keys) {
    $anchor = $level -replace ' ', '-'
    foreach ($flag in '--help', '-h') {
      $line = @($levels[$level]) + $flag
      Test-ConformanceHelpRun -ConformanceHome $h -Level $level -Blocks $blocks -Arguments $line `
        -Name "lease-api.md#${anchor}: $(Format-ConformanceLine $line) prints the help block of the doc, exit 0$(if ($level -ceq 'agentspace lease create') { ' (plants p13-help-no-xs, ws8-help-no-windows, cs9-help-no-class, lb9-help-no-label, md28-help-offers-speed, fr15-help-no-for, rq23-help-no-reading)' })"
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
      -Name "lease-api.md#command-lines: $(Format-ConformanceLine $case.Line) prints the help of '$($case.Level)', $($case.Why)$(if ($case.Level -ceq 'agentspace lease create') { ' (plants p13-help-no-xs, ws8-help-no-windows, cs9-help-no-class, lb9-help-no-label, md28-help-offers-speed, fr15-help-no-for, rq23-help-no-reading)' })"
  }

  # --help= is a value, never a request for help (lease-api.md#command-lines: a flag's value).
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--project', 'x', '--ttl=--help')
  $p = Get-ConformanceErrorProblems -Run $r -Code invalid_value -Field ttl
  Complete-ConformanceCheck -Name "lease-api.md#command-lines: $(Format-ConformanceLine @('lease', 'create', '--project', 'x', '--ttl=--help')) takes --help as the value, so the TTL is refused" -Problems $p
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--project', 'x', '--ttl=-h')
  $p = Get-ConformanceErrorProblems -Run $r -Code invalid_value -Field ttl
  Complete-ConformanceCheck -Name "lease-api.md#command-lines: $(Format-ConformanceLine @('lease', 'create', '--project', 'x', '--ttl=-h')) takes -h as the value, so the TTL is refused" -Problems $p
  # A matching change of program and doc MUST still preserve the options and limits below.
  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', 'create', '--help')
  $text = [string]$r.Stdout
  $sections = [ordered]@{
    'Platform and profile' = @(
      (@(
        '  --platform <os/arch>  Default linux/arm64. Also linux/amd64 or windows/amd64.'
        '                        Also aarch64 or arm64/v8 for arm64 and x86_64 or'
        '                        x86-64 for amd64.'
      ) -join "`n")
      (@(
        '  --profile <name>      Default agent-linux on Linux, agent-windows on Windows.'
        '                        Accepts name or name@version, a positive version.'
        '                        Names take 1 to 64 letters, digits or interior hyphens.'
        '                        Only the defaults without a version can be met.'
      ) -join "`n")
    )
    'Size and memory by platform (plant p13-help-no-xs)' = @(
      (@(
        '  --size <size>         Minimum allocation. A plan can take its place.'
        '  --memory <GiB>        Minimum whole GiB, 1 to 65536, without a unit.'
        '                        Cannot be combined with --class.'
      ) -join "`n")
      (@(
        '  Size                  xs     s     m     l    xl    2xl    4xl'
        '  vCPUs                  2     2     4     8    16     32     64'
        '  Linux GiB              4     4     8    16    32     64    128'
        '  Windows GiB            -     -     -    32    64     64    128'
        '  Maximum GiB           16    16    32    64   128    256    512'
      ) -join "`n")
    )
    'Smallest sizes (plant p13-help-no-xs)' = @(
      (@(
        '  The default is xs on Linux and l on Windows, xl with a GPU or a Windows'
        '  resident lease, and 2xl with class c. CPU, memory and disk figures are'
      ) -join "`n")
    )
    'Plan and floor' = @(
      (@(
        '  --plan <file>         JSON turns, stories and subagents, up to 262144 bytes.'
        '                        A host sends its local file. A plan excludes --size,'
        '                        --gpu, --class and --resident.'
      ) -join "`n")
      (@(
        '  A plan counts agents at once including the lead. Up to 2 gives s, 3 to 12'
        '  gives m, 13 to 28 gives l and 29 to 32 gives xl, with at least l on Windows.'
        '  More gives plan_too_large. Only --size selects 2xl or 4xl. A plan also'
        '  asks for 4 GiB plus 1 per agent, raised to 16 GiB for 3 or 4 agents.'
        '  The larger of that figure and --memory counts.'
      ) -join "`n")
    )
    'Usage and GPU' = @(
      (@(
        'Usage: agentspace lease create [--project <name>] --host <name> [options]'
      ) -join "`n")
      (@(
        '  --gpu <model>         One l4 or l40s. At xl, 2xl and 4xl, l4 has 64, 128'
        '                        and 256 GiB. The l40s has 128, 256 and 512 GiB. A lease'
        '                        needing a GPU MUST name it each time. Excludes'
        '                        --class, plans and --resident.'
      ) -join "`n")
      (@(
        'A GPU, l4 or l40s, is met on windows/amd64 alone, at xl, 2xl and 4xl.'
      ) -join "`n")
    )
    'Class limits (plant cs9-help-no-class)' = @(
      (@(
        '  --class <class>       A memory minimum of 2 (c), 4 (m) or 8 (r) GiB per'
        '                        vCPU. Excludes --memory, --gpu, plans and --resident.'
      ) -join "`n")
      (@(
        'A class, c, m or r, is met on windows/amd64 alone: c at 2xl and 4xl, and'
        'm and r at l, xl, 2xl and 4xl. See agentspace guide windows.'
      ) -join "`n")
    )
    'Disks, copies and scratch (plant md28-help-offers-speed)' = @(
      (@(
        '  --disk <name>:<GiB>   One disk per flag, up to four distinct disks per host.'
        '                        Linux takes 32 to 512 GiB at /data/<name>. Windows'
        '                        takes D to G and 32 to 16384 GiB, as in D:128.'
        '                        There MUST be no space after the colon.'
        '    --disk <name>:from=<id>'
        '    --disk <name>:<GiB>,from=<id>'
        '                        Start a new disk from a completed copy at its own'
        '                        size or larger. Unknown and other projects'' copies'
        '                        both give invalid_value for disk, exit 2.'
        '                        See agentspace copy list --help.'
      ) -join "`n")
      (@(
        '  --ephemeral-local-nvme Local NVMe for disposable builds and caches. Takes no'
        '                        value. Works on all platforms with plans, resident'
        '                        leases, data disks, memory and Windows GPU hosts.'
      ) -join "`n")
    )
    'Label (plant lb9-help-no-label)' = @(
      (@(
        '  --label <text>        An agent SHOULD name its ticket or give one keyword.'
        '                        A ticket has 1 to 6 digits and MAY have a suffix,'
        '                        as in 0123-tests. Digits alone SHOULD be used for'
        '                        #0123 since an unquoted hash starts a shell comment.'
        '                        A keyword has 1 to 40 ASCII letters, digits, dots,'
        '                        underscores or hyphens, starting with a letter.'
      ) -join "`n")
    )
    'Purpose (plant fr15-help-no-for)' = @(
      (@(
        '  --for <project>       A throwaway host SHOULD name the project it serves.'
        '                        Same syntax as --project. Display only, no lookup.'
      ) -join "`n")
    )
    'Resident sizes (plant ws8-help-no-windows)' = @(
      (@(
        '  --resident            A long-lived session, default 24h. Linux takes xs'
        '                        for a session that builds nothing, or m. On Windows'
        '                        the caller MUST omit --size and give --yes for xl.'
        '                        Excludes plans, --gpu and --class. Proof of life'
        '                        still applies.'
      ) -join "`n")
    )
    'Reading and consent (plant rq23-help-no-reading)' = @(
      (@(
        '  A request SHOULD name the platform and size or plan. Defaults MAY change.'
        '  A caller that needs a particular machine MUST name what it needs.'
        '  Omitting either requires consent, even for --resident. An unattended'
        '  caller MUST supply both or give --yes. A console can wait forever for'
        '  consent. Without a console or consent the command exits 2.'
      ) -join "`n")
      (@(
        '  Stderr reports the parsed request and, when known, whether the host is'
        '  new or existing. A script reading an error as JSON MUST take the last'
        '  stderr line or use --quiet. Early errors can appear alone.'
      ) -join "`n")
    )
    'Switches (plant rq23-help-no-reading)' = @(
      (@(
        '  --wait                Poll for up to 30 minutes as lease get does.'
        '  -y, --yes             Accept omitted values without a prompt.'
        '  -f, --force           Same as --yes.'
        '  -q, --quiet           Omit the request summary. Errors and prompts remain.'
        '  -h, --help            Print this help and exit'
      ) -join "`n")
    )
  }
  foreach ($key in $sections.Keys) {
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($part in $sections[$key]) {
      if (-not ("`n" + $text).Contains("`n$part`n")) { $p.Add("Missing or changed lines in $key") }
    }
    Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: $key, byte for byte" -Problems $p
  }
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($old in 'Default m.', 'with 4 GiB of memory for each.', 'In v2 only', 'iops=', 'mbps=', 'size m or larger', 'In v3 only') {
    if ($text.Contains($old)) { $p.Add("Obsolete sizing or disk option in help: $old") }
  }
  Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease-create: No obsolete sizes or disk speeds (plant md28-help-offers-speed)" -Problems $p

  $r = Invoke-AgentspaceCli -ConformanceHome $h -Arguments @('lease', '--help')
  foreach ($line in '  1  Internal failure or sign_in_expired', '  3  Unknown lease or project, forbidden request or resize over a limit') {
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not ([string]$r.Stdout).Contains("`n$line`n")) { $p.Add("Missing lease exit code line: $line") }
    Complete-ConformanceCheck -Name "lease-api.md#agentspace-lease: Exit code line $line" -Problems $p
  }
} catch {
  Write-ConformanceResult -Name 'test-help.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  if ($h) { Remove-ConformanceHome -ConformanceHome $h }
}
Exit-ConformanceRun
