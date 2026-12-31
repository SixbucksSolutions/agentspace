#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.16-T01-S06, #0606; D217 K1, K2, D219; from E1.17-T01-S02, #0625; D230 X2 to X4,
# D234 P3): a lease asks for its disks, `agentspace lease create --disk <name>:<GiB>`, up to four times. It drives the
# program AGENTSPACE_CMD names, only through the harness, as a separate process, in a throwaway home. It reads the files
# docs/state.md names in that home alone. Every expectation is taken from the story's contract and docs/lease-api.md,
# never from a program's output. --memory's cases are test-memory.ps1's, with those of a ready lease whose record holds
# both members and of a lease with neither flag; the help's are test-help.ps1's.
#
# - A Linux disk is named by a slug of at least two words, a Windows disk by a letter from D to G. The platform's OS
#   part decides which.
# - 32 to 512 GiB with a name, 32 to 16384 with a letter.
# - A disk has a size alone: `iops` or `mbps` after the GiB is refused, before anything else about the text is judged.
# - A lease made with it holds `disks`, in the order given, each with `name` and `gib` alone, after `memory_gib` and
#   before `label` and `ttl_seconds`.
# - A record of before v1.17 may hold `iops` and `mbps` too. It is read, listed and printed with them.
# - From #0609 (E1.16-T02-S02; D217 K3) a lease that asks for a disk is never `ready` at once: it is `pending` on a
#   host that another lease holds too, with a provisioning run started when one is due, and it keeps no other lease
#   of that host `pending`. Place never answers `unsupported_disk`: only a run, which reads the host's disks, does
#   (conformance/operator/test-lease-disks.ps1).
# - --memory beside a disk is judged first (#0608; D217 M2, M3): past the most the size has it is `unsupported_memory`, and
#   more than a held host has it is `no_capacity`, whatever the disk.
#
# The results, each DK<n> in the order printed:
#   The usage errors of --disk, a fifth one among them.
#   A speed, refused on each platform whatever else is wrong with the text, and the texts that hold no speed.
#   Every other refusal of a value, its message byte for byte, the order of a disk's checks, a name given twice, the order
#     in which bad values are reported, and that no refused line made a record.
#   Every accepted form and each edge, on each platform, and every other flag beside it: document, record and list, the
#     lease pending, and that nothing was issued.
#   The reasons of a platform, a profile, a size and memory beside it, none of the disk's, and a plan no size holds.
#   get, list and release of such a lease, a record of before v1.17 that holds speeds, and a state file whose record names
#     one disk twice.
#   The provisioning run such a lease starts, on a held host and on one that none holds, and what it keeps from other
#     leases.
#
# Plants (docs/conformance.md, "v1.16-T01-S06's cases and plants" and "E1.17-T01-S02's cases and plants";
# conformance/lease-cli/plants/README.md): each result names the plants it certainly fails on, and not every one, or says
# why it has none. md1 to md4 and md20 are the value rules, md7 one name twice, md8 a fifth disk, md13 the document without
# disks. md17 is what follows the GiB skipped, md22 the label read before the disks, md23 a name on windows/arm64, md24 the
# read of a record that names one disk twice, md25 a speed dropped and not refused, md26 a speed refused only after a good
# name, md27 a stored disk that loses its speeds.
#
# SAFETY. memory-disk-common.ps1's header.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-disk.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped.

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path $PSScriptRoot 'memory-disk-common.ps1')
Assert-ConformanceCanRun

$script:MdPrefix = 'DK'
$values = 'lease-api.md#values'
$needsValue = "Option --disk needs a value. $script:MdHelp"
$emptyValue = "Option --disk has an empty value. $script:MdHelp"
$tooMany = 'Option --disk is given more than 4 times. A lease asks for at most 4 disks.'

# --- The messages, byte for byte; $Given is the value as a message quotes it --------------------------------------------

function Get-DkForm { param([string]$Given) "Disk '$Given' is not a disk. Give <name>:<GiB>, as in 'agentspace-git-repo:128'." }
function Get-DkFormWin { param([string]$Given) "Disk '$Given' is not a disk. Give <letter>:<GiB>, as in 'D:128'." }
function Get-DkSpeed { param([string]$Given, [string]$Example = 'agentspace-git-repo:128') "Disk '$Given' asks for a speed, and a disk has a size alone. Leave out what comes after the GiB, as in '$Example'." }
function Get-DkLetterOnLinux { param([string]$Given) "Disk '$Given' is named by a letter, which is for Windows alone. Name it for what is on it or for its ticket, as in 'agentspace-git-repo' or '9876-scratch-storage'." }
function Get-DkNoName { param([string]$Given) "Disk '$Given' has no useful name. Use at least two words of lowercase letters and digits with single hyphens between them, 3 to 40 characters in all, that say what is on it or which ticket it is for, as in 'agentspace-git-repo' or '9876-scratch-storage'." }
function Get-DkNotLetter { param([string]$Given) "Disk '$Given' is not named by a letter from D to G, which every disk on Windows is, as in 'D:128'." }
function Get-DkSize { param([string]$Given, [int]$Max = 512) "Disk '$Given' has no size that agentspace takes. Give a whole number of GiB from 32 to $Max." }
function Get-DkTwice { param([string]$Name) "Disk '$Name' is given twice. Give each disk once." }

# `--disk v` for each value.
function ConvertTo-DkFlags {
  param([Parameter(Mandatory)][AllowEmptyString()][string[]]$Value)
  $out = [System.Collections.Generic.List[string]]::new()
  foreach ($v in $Value) { $out.Add('--disk'); $out.Add($v) }
  return $out.ToArray()
}

# A refusal of a disk value: invalid_value on field disk, with $Message, on $Platform.
function Test-DkRefused {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Value, [Parameter(Mandatory)][string]$Message, [Parameter(Mandatory)][string]$Why, [Parameter(Mandatory)][string]$Plant, [string]$Platform = 'linux/arm64', [string]$Shown = '')
  $line = @('create', '--project', 'mdheld') + $(if ($Platform -cne 'linux/arm64') { @('--platform', $Platform) } else { @() })
  $show = if ($Shown) { $Shown } else { $Value }
  $id = Get-MdId
  Test-MdError "$id ($values): $(Format-ConformanceLine (@('lease') + $line + @('--disk', $show))) is invalid_value on field disk, exit 2: $Why ($Plant)" ($line + @('--disk', $Value)) -Code invalid_value -Field disk -Message $Message
}

# One accepted create that asks for disks: pending unless -Codes gives the reasons it is unsatisfiable for, and the
# member as given. $Disk is one `name|gib` for each, as ConvertTo-MdDisksJson takes it.
function Test-DkTaken {
  param(
    [Parameter(Mandatory)][string]$Say, [Parameter(Mandatory)][AllowEmptyString()][string[]]$Extra, [Parameter(Mandatory)][string[]]$Disk, [Parameter(Mandatory)][string]$Plants,
    [string]$Platform = 'linux/arm64', [string]$Size = 'm', [string]$Project = 'mdheld', [string[]]$Codes = @(), [string[]]$Messages = @(), [string]$Memory = '', [switch]$Label, [switch]$Aws, [hashtable]$Set = @{}
  )
  $id = Get-MdId
  $line = @('lease', 'create', '--project', $Project) + $(if ($Platform -cne 'linux/arm64') { @('--platform', $Platform) } else { @() }) + $Extra
  $p = Get-MdTakenProblems -Extra $Extra -Memory $Memory -Disks (ConvertTo-MdDisksJson -Disk $Disk) -Project $Project -Platform $Platform -Size $Size -Codes $Codes -Messages $Messages -Label:$Label -Aws:$Aws -Env $Set
  Complete-ConformanceCheck -Name "$id ($script:MdCreate; $script:MdFields): $(Format-ConformanceLine $line) $Say ($Plants)" -Problems $p
}

$lab = $null
$savedCwd = [Environment]::CurrentDirectory
try {
  $lab = New-ConformanceHome
  $script:MdLab = $lab
  $script:MdStandIn = New-PvStandIn -Lab $lab -Name 'disk'
  $work = Join-Path $lab.Root 'plans'
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $work) | Out-Null
  [Environment]::CurrentDirectory = (Assert-ConformancePath -ConformanceHome $lab -Path $work)
  $planText = '{"name":"md-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  $bigStories = @(1..32 | ForEach-Object { '{"name":"s' + $_ + '","subagents":[{"name":"a","model":"Opus","effort":"high"}]}' }) -join ','
  $bigText = '{"name":"md-big","turns":[{"name":"T1","stories":[' + $bigStories + ']}]}'
  foreach ($pl in @(@{ F = 'ok.json'; T = $planText }, @{ F = 'big.json'; T = $bigText })) {
    if (-not (Test-ConformanceSchema -Json $pl.T -Schema 'plan.input.schema.json')) { throw 'The case wrote a plan that does not validate against its schema.' }
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $work $pl.F)), $pl.T, [Text.UTF8Encoding]::new($false))
  }
  # mdheld has a held host on each platform; mdother is listed and has no host.
  Initialize-MdHeld -Lab $lab
  # The disk grammar cases include a full 16384 GiB Windows disk beside the Linux disks.
  Set-LpProjects -Lab $lab -Entries @(
    (New-LpProjectEntry -Name 'mdother' -Platforms @(@{ platform = 'linux/amd64'; approved = '2026-11-20' })),
    '{"name":"mdheld","approved":"2026-11-20","most_disk_gib":32768}')

  $W = @('create', '--project', 'mdheld')
  $leaseId = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $none = '(no plant: no md plant changes what this line is refused for)'
  $stateAtStart = Get-CcStateCanonical $lab
  $four = @('a-repo:64', 'b-repo:64', 'c-repo:64', 'd-repo:64')

  # ===== Usage errors =====

  foreach ($c in @(
      @{ Line = @('--disk'); M = $needsValue; Say = 'the flag stands last, with no value' }
      @{ Line = @('--disk', '--wait'); M = $needsValue; Say = 'the next argument starts with --, so the flag has no value' }
      @{ Line = @('--disk='); M = $emptyValue; Say = 'the value is empty' }
      @{ Line = @('--disk', ''); M = $emptyValue; Say = 'the value is empty, given as an argument of its own' }
      @{ Line = @('--disk', 'a-repo:64', '--disk='); M = $emptyValue; Say = 'the second is empty' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)): $($c.Say): a usage error on field disk, exit 2, byte for byte $none" ($W + $c.Line) -Field disk -Message $c.M
  }
  foreach ($c in @(
      @{ Line = @((ConvertTo-DkFlags $four) + @('--disk', 'e-repo:64')); Say = 'a fifth one' }
      @{ Line = @((ConvertTo-DkFlags $four) + @('--DISK=e-repo:64')); Say = 'a fifth one in capitals, in the = form' }
      @{ Line = @((ConvertTo-DkFlags $four) + @('--disk', 'a-repo:64')); Say = 'a fifth that names a disk again, which a usage error comes before' }
      @{ Line = @((ConvertTo-DkFlags @('D:1', 'x', 'y', 'z')) + @('--disk', 'data:1')); Say = 'five bad ones, which a usage error comes before' }
      @{ Line = @((ConvertTo-DkFlags $four) + @('--disk', 'e-repo:64', '--disk', 'f-repo:64')); Say = 'six of them' }
      @{ Line = @((ConvertTo-DkFlags $four) + @('--disk', 'e-repo:64', '--memory', '8', '--class', 'm')); Say = 'before the pair of --class and --memory, which comes later on the line' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): $(Format-ConformanceLine (@('lease') + $W + $c.Line)): $($c.Say): a usage error on field disk, exit 2, byte for byte (plant md8-fifth-disk-taken)" ($W + $c.Line) -Field disk -Message $tooMany
  }
  foreach ($c in @(
      @{ Line = @('get', $leaseId); Sub = 'get' }
      @{ Line = @('renew', $leaseId); Sub = 'renew' }
      @{ Line = @('release', $leaseId); Sub = 'release' }
      @{ Line = @('touch', $leaseId); Sub = 'touch' }
      @{ Line = @('list'); Sub = 'list' })) {
    Test-MdError "$(Get-MdId) ($script:MdUsage): agentspace lease $($c.Sub) --disk a-repo:64 is an unknown option, a usage error with no field, exit 2, byte for byte $none" ($c.Line + @('--disk', 'a-repo:64')) `
      -Message "Unknown option '--disk' for agentspace lease $($c.Sub). Run 'agentspace lease $($c.Sub) --help'."
  }
  Test-MdError "$(Get-MdId) ($script:MdUsage): agentspace project create --disk a-repo:64 is an unknown option, a usage error with no field, exit 2, byte for byte $none" @('project', 'create', '--disk', 'a-repo:64') -Whole `
    -Message "Unknown option '--disk' for agentspace project create. Run 'agentspace project create --help'."
  Test-MdError "$(Get-MdId) ($script:MdUsage): create --disk x --bogus reports the unknown option, a usage error coming before any bad value $none" ($W + @('--disk', 'x', '--bogus')) -Message "Unknown option '--bogus' for agentspace lease create. $script:MdHelp"

  # ===== Refusals: a speed (D230 X3; D234 P3) =====

  # A part after the GiB whose key is iops or mbps is refused first of all, so md25, which drops it, fails each of these.
  # md26 judges the name before it, so it fails those whose name or form is bad.
  $dropped = 'plant md25-speed-ignored'
  $after = 'plants md25-speed-ignored, md26-speed-after-name'
  foreach ($c in @(
      @{ V = 'agentspace-git-repo:128,iops=16000'; Why = 'iops' }
      @{ V = 'agentspace-git-repo:128,mbps=1000'; Why = 'mbps' }
      @{ V = 'agentspace-git-repo:128,iops=16000,mbps=1000'; Why = 'both' }
      @{ V = 'agentspace-git-repo:128,mbps=125,iops=3000'; Why = 'both, mbps first, at the figures a disk is made at' }
      @{ V = 'agentspace-git-repo:128,IOPS=3000'; Why = 'iops in capitals' }
      @{ V = 'agentspace-git-repo:128,Mbps=200'; Why = 'mbps in two cases' }
      @{ V = 'agentspace-git-repo:128,iops='; Why = 'a key with no value' }
      @{ V = 'agentspace-git-repo:128,mbps'; Why = 'a key with no equals sign' }
      @{ V = 'agentspace-git-repo:128,iops=abc'; Why = 'a value that is no number' }
      @{ V = 'agentspace-git-repo:128,iops=1=2'; Why = 'a value with an equals sign' }
      @{ V = 'agentspace-git-repo:128, iops=3000'; Why = 'a space before the key' }
      @{ V = 'agentspace-git-repo:128,iops =3000'; Why = 'a space before the equals sign' }
      @{ V = 'agentspace-git-repo:128, mbps '; Why = 'spaces round a key with no value' }
      @{ V = 'agentspace-git-repo:128,iops=3000,iops=3000'; Why = 'iops twice' }
      @{ V = 'agentspace-git-repo:128,foo=1,mbps=200'; Why = 'a speed after an unknown key' }
      @{ V = 'agentspace-git-repo:128,,iops=3000'; Why = 'a speed after an empty part' }
      @{ V = 'agentspace-git-repo:128,iops=3000,'; Why = 'a trailing comma after the speed' }
      @{ V = '  agentspace-git-repo:128,iops=3000 '; Why = 'spaces round the whole value, which is quoted as given' })) {
    Test-DkRefused -Value $c.V -Message (Get-DkSpeed $c.V) -Why "a speed is refused, $($c.Why)" -Plant $dropped
  }
  foreach ($c in @(
      @{ V = 'data-disk:128,iops=3000'; Why = 'beside a name that says nothing' }
      @{ V = 'agentspace:128,mbps=200'; Why = 'beside a name of one word' }
      @{ V = 'D:128,iops=1'; Why = 'beside a letter, which is for Windows alone' }
      @{ V = ':128,iops=3000'; Why = 'beside an empty name' }
      @{ V = 'agentspace-git-repo :128,iops=3000'; Why = 'beside a space before the colon' }
      @{ V = 'agentspace-git-repo:128:1,iops=3000'; Why = 'beside a second colon'; P = $dropped })) {
    Test-DkRefused -Value $c.V -Message (Get-DkSpeed $c.V) -Why "a speed comes first, $($c.Why)" -Plant $(if ($c.ContainsKey('P')) { $c.P } else { $after })
  }
  foreach ($c in @(
      @{ V = 'agentspace-git-repo:31,mbps=200'; Why = 'beside a GiB that is too small' }
      @{ V = 'agentspace-git-repo:513,iops=3000'; Why = 'beside a GiB that is too large' }
      @{ V = 'agentspace-git-repo:abc,iops=3000'; Why = 'beside a GiB that is no number' }
      @{ V = 'agentspace-git-repo:,iops=3000'; Why = 'beside an empty GiB' })) {
    Test-DkRefused -Value $c.V -Message (Get-DkSpeed $c.V) -Why "a speed comes first, $($c.Why)" -Plant $dropped
  }
  foreach ($c in @(
      @{ V = 'D:128,iops=16000'; Why = 'iops'; P = $dropped }
      @{ V = 'D:128,mbps=1000'; Why = 'mbps'; P = $dropped }
      @{ V = 'd:128,IOPS=3000,MBPS=125'; Why = 'both in capitals'; P = $dropped }
      @{ V = 'D:128,mbps'; Why = 'a key with no value'; P = $dropped }
      @{ V = 'D:128, iops=3000'; Why = 'a space before the key'; P = $dropped }
      @{ V = 'D:31,iops=3000'; Why = 'beside a GiB that is too small'; P = $dropped }
      @{ V = 'C:128,iops=3000'; Why = 'beside a letter no disk has'; P = $after }
      @{ V = 'agentspace-git-repo:128,iops=3000'; Why = 'beside a name, which Windows takes none of'; P = $after })) {
    Test-DkRefused -Value $c.V -Message (Get-DkSpeed $c.V 'D:128') -Why "a speed is refused with Windows' example, $($c.Why)" -Plant $c.P -Platform 'windows/amd64'
  }
  Test-DkRefused -Value 'D:128,iops=3000' -Message (Get-DkSpeed 'D:128,iops=3000' 'D:128') -Why 'a speed is refused with Windows'' example on windows/arm64, whose OS is windows' -Plant 'plants md23-windows-arm64-name, md25-speed-ignored' -Platform 'windows/arm64'
  Test-DkRefused -Value 'a-repo:64,iops=3000' -Message (Get-DkSpeed 'a-repo:64,iops=3000') -Why 'a speed is refused on linux/amd64' -Plant $dropped -Platform 'linux/amd64'
  Test-DkRefused -Value 'a-repo:64,mbps=200' -Message (Get-DkSpeed 'a-repo:64,mbps=200') -Why 'a speed is refused on a platform that is not supported and whose OS is not windows' -Plant $dropped -Platform 'darwin/arm64'

  # What holds no speed: a key that is not iops or mbps, or a text where none stands after the first colon.
  foreach ($c in @(
      @{ V = 'agentspace-git-repo,iops=3000'; Why = 'no colon, so nothing comes after one' }
      @{ V = 'agentspace-git-repo:128,iopss=3000'; Why = 'a key that only starts as iops does' }
      @{ V = 'agentspace-git-repo:128,foo=iops'; Why = 'iops as the value of another key' }
      @{ V = 'agentspace-git-repo:128,iops:3000'; Why = 'a colon where the equals sign stands, so the whole part is the key' })) {
    Test-DkRefused -Value $c.V -Message (Get-DkForm $c.V) -Why "no speed, the form: $($c.Why)" -Plant 'plant md17-comma-part-skipped'
  }
  Test-DkRefused -Value 'agentspace-git-repo:iops=3000' -Message (Get-DkSize 'agentspace-git-repo:iops=3000') -Why 'what stands first after the colon is the GiB, not a speed' -Plant 'plants md4-linux-disk-16384, md20-disk-under-32'

  # ===== Refusals: the form =====

  $form = 'no plant: no md plant changes this part of the form'
  $skipped = 'plant md17-comma-part-skipped'
  foreach ($c in @(
      @{ V = 'agentspace-git-repo'; Why = 'no colon and no size' }
      @{ V = 'agentspace-git-repo 128'; Why = 'a space where the colon stands' }
      @{ V = ':128'; Why = 'an empty name' }
      @{ V = 'agentspace-git-repo :128'; Why = 'a space before the colon' }
      @{ V = 'agentspace-git-repo: 128'; Why = 'a space after the colon' }
      @{ V = 'agentspace-git-repo:128:1'; Why = 'a second colon' }
      @{ V = 'agentspace-git-repo::128'; Why = 'two colons together' }
      @{ V = 'agentspace-git-repo:128 ,x'; Why = 'a space before a comma' }
      @{ V = "agentspace-git-repo:1`n28"; Q = 'agentspace-git-repo:1\u000a28'; Why = 'a line feed inside, quoted as an escape' }
      @{ V = 'agentspace-git-repo:128,'; Why = 'a trailing comma'; P = $skipped }
      @{ V = 'agentspace-git-repo:128,,'; Why = 'two empty parts'; P = $skipped }
      @{ V = 'agentspace-git-repo:128,foo=1'; Why = 'an unknown key'; P = $skipped }
      @{ V = 'agentspace-git-repo:128,size=1'; Why = 'another unknown key'; P = $skipped }
      @{ V = 'agentspace-git-repo:128,=3000'; Why = 'an equals sign with no key'; P = $skipped }
      @{ V = 'agentspace-git-repo:1,000'; Why = 'a comma in the number'; P = $skipped }
      @{ V = 'a-repo:64,b-repo:64'; Why = 'two disks in one value'; P = $skipped })) {
    $quoted = if ($c.ContainsKey('Q')) { $c.Q } else { $c.V }
    Test-DkRefused -Value $c.V -Message (Get-DkForm $quoted) -Why $c.Why -Plant $(if ($c.ContainsKey('P')) { $c.P } else { $form })
  }
  foreach ($c in @(
      @{ V = 'D'; Why = 'no colon and no size' }
      @{ V = 'D 128'; Why = 'a space where the colon stands' }
      @{ V = 'D: 128'; Why = 'a space after the colon' }
      @{ V = 'D:128:1'; Why = 'a second colon' }
      @{ V = 'D:128,'; Why = 'a trailing comma'; P = $skipped }
      @{ V = 'D:128,size=1'; Why = 'an unknown key'; P = $skipped })) {
    Test-DkRefused -Value $c.V -Message (Get-DkFormWin $c.V) -Why "$($c.Why), with Windows' form" -Plant $(if ($c.ContainsKey('P')) { $c.P } else { $form }) -Platform 'windows/amd64'
  }
  # An empty GiB has the form, and is no whole number, so its message is the size's own.
  Test-DkRefused -Value 'agentspace-git-repo:' -Message (Get-DkSize 'agentspace-git-repo:') -Why 'an empty number, refused as the size and not as the form' -Plant 'plants md4-linux-disk-16384, md20-disk-under-32'
  Test-DkRefused -Value 'D:' -Message (Get-DkSize 'D:' 16384) -Why 'an empty number with a letter' -Plant 'plant md20-disk-under-32' -Platform 'windows/amd64'

  # ===== Refusals: the name, on Linux and on Windows =====

  $letter = 'plant md1-letter-as-name'
  foreach ($v in 'D:128', 'd:128', 'a:128', 'z:64', 'D:999999') {
    Test-DkRefused -Value $v -Message (Get-DkLetterOnLinux $v) -Why 'one letter, which is Windows'' alone, and is read before the size' -Plant $letter
  }
  Test-DkRefused -Value 'D:128' -Message (Get-DkLetterOnLinux 'D:128') -Why 'a letter on linux/amd64' -Plant $letter -Platform 'linux/amd64'

  $useless = 'plant md2-empty-words-taken'
  $otherName = 'no plant: no md plant changes this rule of a name'
  # The fourteen words that say nothing, each in a name of two of them or of digits beside one.
  foreach ($c in @(
      @{ V = 'data-disk:128'; P = $useless }, @{ V = 'disks-drive:128'; P = $useless }, @{ V = 'drives-ebs:128'; P = $useless }, @{ V = 'extra-mount:128'; P = $useless },
      @{ V = 'new-storage:128'; P = $useless }, @{ V = 'vol-volume:128'; P = $useless }, @{ V = 'volumes-ssd:128'; P = $useless }, @{ V = 'DATA-DISK:128'; P = $useless },
      @{ V = 'new-volume:128'; P = $useless }, @{ V = 'disk-2:128'; P = $useless }, @{ V = '9876-data:128'; P = $useless }, @{ V = '9876-storage:128'; P = $useless },
      @{ V = 'data-d:128'; P = $useless }, @{ V = 'a-b:128'; P = $useless }, @{ V = '1234-5678:128'; P = $useless }, @{ V = 'data-disk-2-new:128'; P = $useless },
      @{ V = 'ab:128'; P = $otherName; Why = 'one word' }, @{ V = 'agentspace:128'; P = $otherName; Why = 'one word' }, @{ V = '1:128'; P = $otherName; Why = 'a digit, which is no letter' },
      @{ V = '9876:128'; P = $otherName; Why = 'a ticket alone' }, @{ V = '-ab-cd:128'; P = $otherName; Why = 'a hyphen first' }, @{ V = 'ab-cd-:128'; P = $otherName; Why = 'a hyphen last' },
      @{ V = 'ab--cd:128'; P = $otherName; Why = 'two hyphens together' }, @{ V = 'ab_cd:128'; P = $otherName; Why = 'an underscore' }, @{ V = 'ab.cd:128'; P = $otherName; Why = 'a point' },
      @{ V = 'ab/cd:128'; P = $otherName; Why = 'a slash' }, @{ V = 'DD:128'; P = $otherName; Why = 'two letters, which is one word' },
      @{ V = ('ab-' + ('c' * 38) + ':128'); P = $otherName; Why = '41 characters' },
      @{ V = ' ab:128 '; P = $otherName; Why = 'one word, quoted as given with its spaces' })) {
    $why = if ($c.ContainsKey('Why')) { $c.Why } else { 'every word of the name says nothing' }
    Test-DkRefused -Value $c.V -Message (Get-DkNoName $c.V) -Why $why -Plant $c.P
  }
  $v = "caf$([char]0xE9)-repo:128"
  Test-DkRefused -Value $v -Shown 'caf<U+00E9>-repo:128' -Message (Get-DkNoName $v) -Why 'a letter that is not ASCII' -Plant $otherName

  $winLetter = 'no plant: no md plant changes which letters are refused here'
  foreach ($c in @(
      @{ V = 'H:128'; P = 'plant md3-windows-letter-h' }, @{ V = 'h:128'; P = 'plant md3-windows-letter-h' },
      @{ V = 'C:128'; P = $winLetter }, @{ V = 'A:128'; P = $winLetter }, @{ V = 'Z:128'; P = $winLetter }, @{ V = 'DD:128'; P = $winLetter },
      @{ V = '1:128'; P = $winLetter }, @{ V = 'agentspace-git-repo:128'; P = $winLetter }, @{ V = 'C:999999'; P = $winLetter })) {
    Test-DkRefused -Value $c.V -Message (Get-DkNotLetter $c.V) -Why 'not a letter from D to G' -Plant $c.P -Platform 'windows/amd64'
  }

  # ===== Refusals: the size =====

  $big = 'plants md4-linux-disk-16384'
  # Every Linux size refusal names the largest size, so md4, which raises it, fails each of them. A size that is no
  # number is refused as one under 32, so md20 fails it.
  foreach ($c in @(
      @{ S = '31'; P = "$big, md20-disk-under-32" }, @{ S = '0'; P = "$big, md20-disk-under-32" }, @{ S = '513'; P = $big }, @{ S = '1000'; P = $big }, @{ S = '16384'; P = $big },
      @{ S = '-128'; P = "$big, md20-disk-under-32" }, @{ S = '+128'; P = "$big, md20-disk-under-32" }, @{ S = '128.5'; P = "$big, md20-disk-under-32" }, @{ S = '128GiB'; P = "$big, md20-disk-under-32" }, @{ S = 'abc'; P = "$big, md20-disk-under-32" },
      @{ S = '99999999999999999999'; P = $big })) {
    $v = "agentspace-git-repo:$($c.S)"
    Test-DkRefused -Value $v -Message (Get-DkSize $v) -Why 'a size that agentspace does not take with a name' -Plant $c.P
  }
  foreach ($s in '31', '16385', '0', '1TiB') {
    $v = "D:$s"
    $plant = if ($s -ceq '16385') { 'no plant: md4 and md20 leave the largest Windows size' } else { 'plant md20-disk-under-32' }
    Test-DkRefused -Value $v -Message (Get-DkSize $v 16384) -Why 'a size that agentspace does not take with a letter' -Plant $plant -Platform 'windows/amd64'
  }

  # ===== The order of one disk's checks: a speed, the form, the name, the size =====

  foreach ($c in @(
      @{ V = 'D:abc,'; M = (Get-DkForm 'D:abc,'); Say = 'the form before the name'; P = 'plant md17-comma-part-skipped' }
      @{ V = 'D:abc'; M = (Get-DkLetterOnLinux 'D:abc'); Say = 'the name before the size'; P = 'plant md1-letter-as-name' }
      @{ V = 'data-disk:1'; M = (Get-DkNoName 'data-disk:1'); Say = 'the name before the size'; P = 'plant md2-empty-words-taken' }
      @{ V = 'D:abc,iops=1'; M = (Get-DkSpeed 'D:abc,iops=1'); Say = 'the speed before the name and the size'; P = 'plants md25-speed-ignored, md26-speed-after-name' })) {
    Test-DkRefused -Value $c.V -Message $c.M -Why "of several faults it reports $($c.Say)" -Plant $c.P
  }

  # ===== A name given twice =====

  $twice = '(plant md7-twice-taken)'
  foreach ($c in @(
      @{ V = @('a-repo:64', 'a-repo:64'); N = 'a-repo'; Say = 'the same value' }
      @{ V = @('a-repo:64', 'a-repo:128'); N = 'a-repo'; Say = 'another size' }
      @{ V = @('Ab-Cd:64', 'AB-CD:64'); N = 'ab-cd'; Say = 'one name in two cases, named in the normal form' }
      @{ V = @('a-repo:64', 'b-repo:64', 'A-REPO:64'); N = 'a-repo'; Say = 'not next to each other' }
      @{ V = @('a-repo:64', 'b-repo:64', 'c-repo:64', 'c-repo:64'); N = 'c-repo'; Say = 'the last two of four' }
      @{ V = @('D:64', 'd:128'); N = 'D'; Say = 'one letter in two cases'; Platform = 'windows/amd64' })) {
    $platform = if ($c.ContainsKey('Platform')) { $c.Platform } else { 'linux/arm64' }
    $line = $W + $(if ($platform -cne 'linux/arm64') { @('--platform', $platform) } else { @() }) + (ConvertTo-DkFlags $c.V)
    Test-MdError "$(Get-MdId) ($values): $(Format-ConformanceLine (@('lease') + $line)) is invalid_value on field disk, exit 2: $($c.Say) $twice" $line -Code invalid_value -Field disk -Message (Get-DkTwice $c.N)
  }

  # ===== The order of the values =====

  foreach ($c in @(
      @{ Line = @('create', '--disk', 'x', '--project', 'a_b'); F = 'project'; Say = 'reports the project' }
      @{ Line = ($W + @('--disk', 'x', '--platform', 'linux')); F = 'platform'; Say = 'reports the platform, which decides what a disk is' }
      @{ Line = ($W + @('--disk', 'x', '--size', 'toolarge9')); F = 'size'; Say = 'reports the size' }
      @{ Line = ($W + @('--disk', 'x', '--gpu', 'a100')); F = 'gpu'; Say = 'reports the GPU' }
      @{ Line = ($W + @('--disk', 'x', '--memory', '0')); F = 'memory'; Say = 'reports the memory, which is read before any disk'; P = 'plant md15-memory-zero' }
      @{ Line = ($W + @('--label', '#', '--disk', 'x')); F = 'disk'; Say = 'reports the disk, which is read before the label'; P = 'plant md22-label-before-memory' }
      @{ Line = ($W + @('--ttl', '8', '--disk', 'x')); F = 'disk'; Say = 'reports the disk, which is read before the TTL' }
      @{ Line = ($W + (ConvertTo-DkFlags @('a-repo:64', 'D:128'))); F = 'disk'; M = (Get-DkLetterOnLinux 'D:128'); Say = 'reports the second disk when the first is good'; P = 'plant md1-letter-as-name' }
      @{ Line = ($W + (ConvertTo-DkFlags @('data-disk:64', 'D:128'))); F = 'disk'; M = (Get-DkNoName 'data-disk:64'); Say = 'reports the first bad disk in line order'; P = 'plant md2-empty-words-taken' }
      @{ Line = ($W + (ConvertTo-DkFlags @('a-repo:64', 'data-disk:64,iops=3000'))); F = 'disk'; M = (Get-DkSpeed 'data-disk:64,iops=3000'); Say = 'reports the speed of the second disk when the first is good'; P = 'plants md25-speed-ignored, md26-speed-after-name' }
      @{ Line = ($W + (ConvertTo-DkFlags @('data-disk:64', 'a-repo:64,iops=3000'))); F = 'disk'; M = (Get-DkNoName 'data-disk:64'); Say = 'reports the first bad disk in line order, a name before a later disk''s speed'; P = 'plant md2-empty-words-taken' }
      @{ Line = ($W + (ConvertTo-DkFlags @('a-repo:64', 'a-repo:64,mbps=200'))); F = 'disk'; M = (Get-DkSpeed 'a-repo:64,mbps=200'); Say = 'reports a speed before a name given twice'; P = 'plant md25-speed-ignored' }
      @{ Line = ($W + @('--memory', '0', '--disk', 'a-repo:64,iops=3000')); F = 'memory'; Say = 'reports the memory, which is read before a disk''s speed'; P = 'plant md15-memory-zero' }
      @{ Line = ($W + @('--label', '#', '--disk', 'a-repo:64,iops=3000')); F = 'disk'; M = (Get-DkSpeed 'a-repo:64,iops=3000'); Say = 'reports a speed before the label'; P = 'plants md22-label-before-memory, md25-speed-ignored' }
      @{ Line = ($W + (ConvertTo-DkFlags @('a-repo:64', 'b-repo:1', 'a-repo:64'))); F = 'disk'; M = (Get-DkSize 'b-repo:1'); Say = 'reports a bad disk before a name given twice'; P = 'plants md4-linux-disk-16384, md20-disk-under-32' }
      @{ Line = ($W + @('--label', '#') + (ConvertTo-DkFlags @('a-repo:64', 'a-repo:64'))); F = 'disk'; M = (Get-DkTwice 'a-repo'); Say = 'reports a name given twice before the label'; P = 'plants md7-twice-taken, md22-label-before-memory' }
      @{ Line = ($W + @('--ttl', '8') + (ConvertTo-DkFlags @('a-repo:64', 'a-repo:64'))); F = 'disk'; M = (Get-DkTwice 'a-repo'); Say = 'reports a name given twice before the TTL'; P = 'plant md7-twice-taken' })) {
    $plant = if ($c.ContainsKey('P')) { $c.P } else { 'no plant: no md plant changes this order' }
    $message = if ($c.ContainsKey('M')) { $c.M } else { '' }
    Test-MdError "$(Get-MdId) (lease-api.md#exit-codes-and-errors): $(Format-ConformanceLine (@('lease') + $c.Line)) $($c.Say) ($plant)" $c.Line -Code invalid_value -Field $c.F -Message $message
  }

  $recorded = Get-CcStateCanonical $lab
  Test-Cc "$(Get-MdId) ($script:MdState): None of the usage errors and bad values above made a lease record (plants md2-empty-words-taken, md17-comma-part-skipped, md25-speed-ignored)" {
    if ($recorded -cne $stateAtStart) { return 'The lease state file changed after lines that were all refused' }
    $true
  }

  # ===== Every accepted form =====

  $taken = 'plant md13-doc-no-disks'
  Test-DkTaken -Say 'keeps one disk as given, with name and gib alone, in the document, the record and the list, pending on a host another lease holds, and issues nothing' -Extra @('--disk', 'agentspace-git-repo:128') -Disk @('agentspace-git-repo|128') -Plants $taken -Aws
  Test-DkTaken -Say 'trims the whole value and drops leading zeros' -Extra @('--disk', "  agentspace-git-repo:0128`t") -Disk @('agentspace-git-repo|128') -Plants $taken
  Test-DkTaken -Say 'keeps a name given in capitals in lower case' -Extra @('--disk', 'AgentSpace-Git-REPO:64') -Disk @('agentspace-git-repo|64') -Plants $taken
  Test-DkTaken -Say 'takes the = form, in any case of the flag' -Extra @('--DISK=agentspace-git-repo:64') -Disk @('agentspace-git-repo|64') -Plants $taken

  # Names that say something, each on its own lease. The words iops and mbps in a name are no speed.
  foreach ($name in '9876-scratch-storage', '9876-scratch', 'agentspace-data', 'disk-images', 'data-new-repo', 'x-ab', 'ab-cd', 'iops-mbps', ('ab-' + ('c' * 37))) {
    Test-DkTaken -Say 'takes a name that says something' -Extra @('--disk', "$($name):64") -Disk @("$name|64") -Plants $taken
  }

  # Each edge of the size.
  foreach ($c in @(
      @{ V = 'a-repo:32'; D = 'a-repo|32'; Say = 'the smallest Linux disk' }
      @{ V = 'a-repo:512'; D = 'a-repo|512'; Say = 'the largest Linux disk' })) {
    Test-DkTaken -Say "takes $($c.Say)" -Extra @('--disk', $c.V) -Disk @($c.D) -Plants $taken
  }

  # ===== The other platforms =====

  Test-DkTaken -Say 'takes a name on linux/amd64' -Extra @('--disk', '9876-scratch-storage:256') -Disk @('9876-scratch-storage|256') -Platform 'linux/amd64' -Plants $taken -Aws
  foreach ($c in @(
      @{ V = 'D:128'; D = 'D|128' }, @{ V = 'd:128'; D = 'D|128' }, @{ V = 'E:32'; D = 'E|32' }, @{ V = 'f:513'; D = 'F|513' },
      @{ V = 'G:16384'; D = 'G|16384' }, @{ V = 'g:1000'; D = 'G|1000' })) {
    Test-DkTaken -Say 'takes a letter, kept in upper case, at a size a Windows disk may be' -Extra @('--disk', $c.V) -Disk @($c.D) -Platform 'windows/amd64' -Size 'xl' -Plants $taken
  }

  # ===== Two to four disks, and each reason of its own wording =====

  Test-DkTaken -Say 'keeps two disks in the order given' -Extra (ConvertTo-DkFlags @('b-repo:64', 'a-repo:128')) -Disk @('b-repo|64', 'a-repo|128') -Plants $taken -Aws
  Test-DkTaken -Say 'keeps three disks in the order given' -Extra (ConvertTo-DkFlags @('c-repo:64', 'a-repo:64', 'b-repo:64')) -Disk @('c-repo|64', 'a-repo|64', 'b-repo|64') -Plants $taken
  Test-DkTaken -Say 'keeps four disks, the most, in the order given' -Extra (ConvertTo-DkFlags @('d-repo:64', 'c-repo:65', 'b-repo:66', 'a-repo:67')) -Disk @('d-repo|64', 'c-repo|65', 'b-repo|66', 'a-repo|67') -Plants $taken
  Test-DkTaken -Say 'keeps the four letters' -Extra (ConvertTo-DkFlags @('g:32', 'f:32', 'e:32', 'd:32')) -Disk @('G|32', 'F|32', 'E|32', 'D|32') -Platform 'windows/amd64' -Size 'xl' -Plants $taken

  # ===== Beside the other flags =====

  $mem = 'plants md10-no-unsupported-memory, md12-doc-no-memory, md13-doc-no-disks'
  $held = 'plants md12-doc-no-memory, md13-doc-no-disks'
  # A lease of memory and a disk (D217 M2, K3): the held m host has 8 GiB.
  Test-DkTaken -Say 'takes --memory, memory_gib and then disks, pending on a held host that has the memory' -Extra @('--disk', 'a-repo:64', '--memory', '8') -Disk @('a-repo|64') -Memory '8' -Plants $held -Aws
  Test-DkTaken -Say 'is no_capacity for the memory on a held host with less, before any disk is thought of' -Extra @('--disk', 'a-repo:64', '--memory', '32') -Disk @('a-repo|64') -Memory '32' -Codes @('no_capacity') -Messages @((Get-MdMemoryHeld '32' 'm')) -Plants $held
  Test-DkTaken -Say 'has the memory''s reason alone, the memory past m' -Extra @('--disk', 'a-repo:64', '--memory', '64') -Disk @('a-repo|64') -Memory '64' -Codes @('unsupported_memory') -Messages @((Get-MdMemoryLarger -Gib '64' -Size 'm' -Most 32 -Enough 'l')) -Plants $mem -Aws
  Test-DkTaken -Say 'takes --class, disks right after class' -Extra @('--class', 'm', '--disk', 'D:128') -Disk @('D|128') -Platform 'windows/amd64' -Size 'xl' -Plants $taken
  Test-DkTaken -Say 'takes --gpu and --memory, gpu, memory_gib and disks, no_capacity on a held host with no GPU' -Extra @('--gpu', 'l4', '--memory', '64', '--disk', 'D:128') -Disk @('D|128') -Memory '64' -Platform 'windows/amd64' -Size 'xl' -Codes @('no_capacity') -Messages @('No capacity can be found for project ''mdheld'' at size ''xl'' with GPU ''l4'': host ''gpu-desktop'' is serving other leases without that GPU. Release them first.') -Plants $held
  Test-DkTaken -Say 'takes --resident, disks right after resident' -Extra @('--resident', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Size 'xs' -Plants $taken
  Test-DkTaken -Say 'takes --plan, memory_gib, the plan''s own, after sized_for and then disks' -Extra @('--plan', 'ok.json', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Memory '6' -Size 's' -Plants $held
  Test-DkTaken -Say 'takes --label, disks before label' -Extra @('--label', '#0553', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Label -Plants $taken
  Test-DkTaken -Say 'takes --memory and --label, memory_gib, disks, label' -Extra @('--disk', 'a-repo:64', '--label', 'architect', '--memory', '8') -Disk @('a-repo|64') -Memory '8' -Label -Plants $held
  Test-DkTaken -Say 'takes --size, --ttl and --wait, and prints the lease pending once the wait''s bound has passed' -Extra @('--size', 's', '--ttl', '2h', '--wait', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Size 's' -Plants $taken -Set @{ AGENTSPACE_WAIT_SECONDS = '3' }
  Test-DkTaken -Say 'is no_capacity on a held host smaller than its size, as a lease with no disk is, and keeps disks' -Extra @('--size', 'l', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Size 'l' -Codes @('no_capacity') -Messages @((Get-LpSmallerMessage 'mdheld' 'l')) -Plants $taken

  # ===== With the other reasons, none of them the disk's =====

  Test-DkTaken -Say 'lists unsupported_size alone, with no reason of the disk''s' -Extra @('--size', 'xxl', '--disk', 'a-repo:64') -Disk @('a-repo|64') -Size 'xxl' -Codes @('unsupported_size') -Messages @((Get-LpSizeMessage 'xxl')) -Plants $taken
  Test-DkTaken -Say 'lists the four reasons of a platform, a profile, a size and memory, with no reason of the disk''s' -Extra (@('--profile', 'agent-linux@1', '--size', 'xxl', '--memory', '513') + (ConvertTo-DkFlags @('a-repo:64'))) -Disk @('a-repo|64') -Memory '513' -Project 'mdother' -Platform 'darwin/arm64' -Size 'xxl' `
    -Codes @('unsupported_platform', 'unsupported_profile', 'unsupported_size', 'unsupported_memory') -Messages @((Get-LpPlatformMessage 'darwin/arm64'), (Get-LpProfileMessage 'agent-linux@1' 'darwin/arm64'), (Get-LpSizeMessage 'xxl'), (Get-MdMemoryAny -Gib '513' -Max 512)) -Plants 'plants md10-no-unsupported-memory, md12-doc-no-memory, md13-doc-no-disks'
  Test-DkTaken -Say 'takes a letter on windows/arm64, whose OS is windows, and lists the platform''s reason alone' -Extra @('--disk', 'e:1000') -Disk @('E|1000') -Project 'mdother' -Platform 'windows/arm64' `
    -Codes @('unsupported_platform') -Messages @((Get-LpPlatformMessage 'windows/arm64')) -Plants 'plants md13-doc-no-disks, md23-windows-arm64-name'
  Test-DkTaken -Say 'takes a name on a platform that is not supported and whose OS is not windows' -Extra @('--disk', 'a-repo:64') -Disk @('a-repo|64') -Project 'mdother' -Platform 'darwin/arm64' `
    -Codes @('unsupported_platform') -Messages @((Get-LpPlatformMessage 'darwin/arm64')) -Plants $taken

  $id = Get-MdId
  $r = Invoke-MdLease -Arguments ($W + @('--plan', 'big.json', '--platform', 'linux/arm64') + (ConvertTo-DkFlags @('b-repo:64', 'a-repo:64')))
  $p = Get-PvUnsatisfiableDocProblems -Run $r -Project 'mdheld' -Codes @('plan_too_large')
  if ($r.Json -is [hashtable] -and @($r.Json['reasons']).Count -ne 1) { $p.Add('There is not exactly one reason') }
  foreach ($x in (Get-MdBothProblems -Lab $lab -Run $r -Disks (ConvertTo-MdDisksJson -Disk @('b-repo|64', 'a-repo|64')))) { $p.Add($x) }
  Complete-ConformanceCheck -Name "$id (lease-api.md#fields): create --plan with a plan no size holds and two disks answers plan_too_large alone, and keeps disks right after sized_for (plant md13-doc-no-disks)" -Problems $p

  # ===== get, list and release of such a lease =====

  $kept = ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|128', '9876-scratch|64')
  $made = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line ($W + (ConvertTo-DkFlags @('agentspace-git-repo:128', '9876-scratch:64'))))
  $madeId = if ($made.Json -is [hashtable] -and $made.Json.ContainsKey('id')) { [string]$made.Json['id'] } else { '' }
  foreach ($verb in 'get', 'list', 'release') {
    $id = Get-MdId
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not $madeId) { $p.Add('There was no lease') }
    else {
      $line = if ($verb -ceq 'list') { @('list', '--project', 'mdheld') } else { @($verb, $madeId) }
      $r = Invoke-MdLease -Arguments $line
      $schema = if ($verb -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
      foreach ($x in (Get-ConformanceSuccessProblems -Run $r -Schema $schema)) { $p.Add($x) }
      foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $madeId -Disks $kept -What "What $verb printed")) { $p.Add($x) }
      foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $madeId -Disks $kept)) { $p.Add($x) }
      if ($verb -ceq 'get' -and $r.Json -is [hashtable] -and (ConvertTo-CcCanonical $r.Json) -cne (ConvertTo-CcCanonical $made.Json)) { $p.Add("get printed another document than create did") }
      if ($verb -ceq 'release' -and $r.Json -is [hashtable] -and $r.Json['state'] -cne 'released') { $p.Add("The released lease's state is $($r.Json['state'])") }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-$($verb)): lease $verb of a pending lease made with two disks keeps them, with name and gib alone, in what it prints and in the record (plant md13-doc-no-disks)" -Problems $p
  }

  # ===== A record of before v1.17, which holds speeds (D230 X4; state.md) =====

  # No create writes iops or mbps, so they are put into the record of a pending lease by hand, where the schema of the
  # state file allows them: the first disk gets both and the second iops alone, as a v1.16 lease could be asked.
  $asked = ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|128', '9876-scratch|64')
  $old = ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|128|16000|1000', '9876-scratch|64|3000')
  function New-DkSeeded {
    $r = Invoke-MdLease -Arguments (Add-ConformanceNamed -Line ($W + (ConvertTo-DkFlags @('agentspace-git-repo:128', '9876-scratch:64'))))
    if ($r.Json -isnot [hashtable] -or -not $r.Json.ContainsKey('id')) { return '' }
    $id = [string]$r.Json['id']
    $path = Get-CcStatePath $script:MdLab
    $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))
    $at = $text.IndexOf('"id":"' + $id + '"', [StringComparison]::Ordinal)
    if ($at -lt 0) { return '' }
    $disks = $text.IndexOf('"disks":' + $asked, $at, [StringComparison]::Ordinal)
    if ($disks -lt 0) { return '' }
    $with = $text.Remove($disks, ('"disks":' + $asked).Length).Insert($disks, '"disks":' + $old)
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $script:MdLab -Path $path), $with, [Text.UTF8Encoding]::new($false))
    if (-not (Test-CcStateFile $script:MdLab)) { throw 'The case wrote a lease state file that does not validate against its schema.' }
    return $id
  }
  foreach ($verb in 'get', 'list', 'release') {
    $seed = New-DkSeeded
    $id = Get-MdId
    $p = [System.Collections.Generic.List[string]]::new()
    if (-not $seed) { $p.Add('There was no lease to give the speeds to') }
    else {
      $line = if ($verb -ceq 'list') { @('list', '--project', 'mdheld') } else { @($verb, $seed) }
      $r = Invoke-MdLease -Arguments $line
      $schema = if ($verb -ceq 'list') { 'lease-list.output.schema.json' } else { 'lease.output.schema.json' }
      foreach ($x in (Get-ConformanceSuccessProblems -Run $r -Schema $schema)) { $p.Add($x) }
      foreach ($x in (Get-MdMemberProblems -Text $r.Stdout -Id $seed -Disks $old -What "What $verb printed")) { $p.Add($x) }
      foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $seed -Disks $old)) { $p.Add($x) }
      if ($verb -ceq 'release' -and $r.Json -is [hashtable] -and $r.Json['state'] -cne 'released') { $p.Add("The released lease's state is $($r.Json['state'])") }
    }
    Complete-ConformanceCheck -Name "$id (lease-api.md#agentspace-lease-$($verb); $script:MdState): lease $verb of a lease recorded before v1.17 with iops and mbps reads them, and prints and keeps them as they were (plants md13-doc-no-disks, md27-old-record-loses-figures)" -Problems $p
  }
  $seed = New-DkSeeded
  $id = Get-MdId
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not $seed) { $p.Add('There was no lease to give the speeds to') }
  else {
    $new = Invoke-MdLease -Arguments ($W + @('--disk', 'agentspace-git-repo:128', '--platform', 'linux/arm64', '--size', 'm'))
    foreach ($x in (Get-MdPendingProblems -Run $new -Project 'mdheld')) { $p.Add($x) }
    foreach ($x in (Get-MdBothProblems -Lab $lab -Run $new -Disks (ConvertTo-MdDisksJson -Disk @('agentspace-git-repo|128')))) { $p.Add($x) }
    foreach ($x in (Get-MdRecordProblems -Lab $lab -Id $seed -Disks $old)) { $p.Add("The older lease: $x") }
  }
  Complete-ConformanceCheck -Name "$id ($script:MdState): A create beside a lease recorded before v1.17 writes that record's iops and mbps as they were, and gives its own disk neither, though it asks for the same name (plants md13-doc-no-disks, md27-old-record-loses-figures)" -Problems $p

  # ===== A state file whose record names one disk twice (state.md) =====

  $id = Get-MdId
  $p = [System.Collections.Generic.List[string]]::new()
  $path = Get-CcStatePath $lab
  $text = [IO.File]::ReadAllText($path, [Text.UTF8Encoding]::new($false))
  # The first disk of the first record that has two is written twice, whatever figures it holds.
  $first = [regex]::Match($text, '"disks":\[(\{"name":"agentspace-git-repo"[^}]*\}),\{')
  if (-not $first.Success) { $p.Add('The case found no record with that disk and another') }
  else {
    $bad = $text.Remove($first.Index, $first.Length).Insert($first.Index, '"disks":[' + $first.Groups[1].Value + ',' + $first.Groups[1].Value + ',{')
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path $path), $bad, [Text.UTF8Encoding]::new($false))
    $r = Invoke-MdLease -Arguments @('list')
    foreach ($x in (Get-ConformanceErrorProblems -Run $r -Code internal)) { $p.Add($x) }
    [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path $path), $text, [Text.UTF8Encoding]::new($false))
  }
  Complete-ConformanceCheck -Name "$id ($script:MdState): A lease state file whose record names one disk twice is not valid, so list fails with internal (plant md24-file-disk-twice)" -Problems $p

  # ===== The run a disk lease starts, and what it keeps from other leases (#0609; driver.md, rows 1 and 8) =====

  # A project of a held host and one of a host that no lease holds, each with no last_attempt_at, so that a run is due.
  Set-ConformanceListedElsewhere -ConformanceHome $lab -Name 'mdother'
  [void](Set-LpHosts -Lab $lab -Records @(
      (New-LpHostRecord -Project 'mdrun' -InstanceType $script:LpPlatform['linux/arm64'].Type['m']),
      (New-LpHostRecord -Project 'mdfree' -InstanceType $script:LpPlatform['linux/arm64'].Type['m'])))
  [void](Add-ConformanceHolderLease -ConformanceHome $lab -Project 'mdrun' -Platform 'linux/arm64')
  foreach ($c in @(
      @{ Project = 'mdrun'; Say = 'on a host another lease holds'; Then = 'ready'; ThenSay = 'ready at once, since the disk lease keeps no lease of a held host waiting' },
      @{ Project = 'mdfree'; Say = 'on a host that no lease holds'; Then = 'pending'; ThenSay = 'pending, as with any pending lease that a run would place' })) {
    $runs = New-PvStandIn -Lab $lab -Name "run-$($c.Project)"
    $id = Get-MdId
    $r = Invoke-MdLease -Arguments @('create', '--project', $c.Project, '--disk', 'agentspace-git-repo:64', '--platform', 'linux/arm64', '--size', 'm') -Set @{ AGENTSPACE_PROVISION_CMD = $runs.Path }
    $p = Get-MdPendingProblems -Run $r -Project $c.Project
    foreach ($x in (Get-PvStartedOnceProblems -StandIn $runs -Project $c.Project)) { $p.Add($x) }
    Complete-ConformanceCheck -Name "$id ($script:MdCreate): create --disk $($c.Say) is pending, never ready at once, and starts one provisioning run of the host (no plant: none made for place's answer)" -Problems $p
    $id = Get-MdId
    $started = @(Get-PvStartedLines $runs).Count
    $r = Invoke-MdLease -Arguments @('create', '--project', $c.Project, '--platform', 'linux/arm64', '--size', 'm') -Set @{ AGENTSPACE_PROVISION_CMD = $runs.Path }
    $p = if ($c.Then -ceq 'pending') { Get-MdPendingProblems -Run $r -Project $c.Project } else { Get-ConformanceSuccessProblems -Run $r }
    if ($c.Then -ceq 'ready' -and ($r.Json -isnot [hashtable] -or $r.Json['state'] -cne 'ready')) { $p.Add("The lease's state is not ready") }
    if (@(Get-PvStartedLines $runs).Count -ne $started) { $p.Add('A second provisioning run was started') }
    Complete-ConformanceCheck -Name "$id ($script:MdCreate): after it, a create with no disk $($c.Say) is $($c.ThenSay) (no plant: none made for row 1)" -Problems $p
    Clear-PvCleanup
  }
} catch {
  Write-ConformanceResult -Name 'test-disk.ps1: The check ran to its end without an unexpected error' -Status FAIL -Reason "$(ConvertTo-ConformanceMasked $_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"
} finally {
  [Environment]::CurrentDirectory = $savedCwd
  if ($lab) {
    try { Clear-PvCleanup } catch { }
    Remove-ConformanceHome -ConformanceHome $lab
  }
}

Exit-ConformanceRun
