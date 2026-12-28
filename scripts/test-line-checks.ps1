#Requires -Version 7
using namespace System.Management.Automation.Language
# Test of the checks that count a program's lines, and a search for the calls that would count them all as one
# (E1.18-T01-S05, #0633; #0597). Process tool, not product (D28).
# RFC 2119 keywords; the capitals are load-bearing.
#
# Run: pwsh -NoProfile -File scripts/test-line-checks.ps1 [-Root <folder>] [-Work <folder>]
#   -Root     The tree that is read, the checkout of this script by default. It MAY be an extraction of another
#             commit.
#   -Work     A folder that MUST NOT exist yet: the test makes it, writes its planted files in it, and removes it
#             at the end, and also its parent when the test made that too and it is then empty (the `target` folder
#             of an extraction). `target/line-checks-test` of the checkout by default. A folder that exists is
#             never touched: the test prints one `FAIL setup` line and exits 1.
# It runs on Windows and on Linux. It starts no program: it parses files, and runs only the functions it takes out of
# the three checks' files and its own forms below.
#
# The fault it looks for: a function that ends in `, $lines` gives its lines as ONE object, so that a caller's
# `$x = f` keeps a list of one line a list. Where the call stands bare in a pipeline, in `@( )` or in `foreach`, the
# lines are not walked: the next command gets them all at once, and a count of what it lets through is 0 or 1
# whatever the lines hold. Such a check can pass on a missing line and on one that stands twice.
#   - Such a call MUST stand in parentheses where its lines are walked, piped or counted: `(f) | Where-Object ...`,
#     `foreach ($x in (f))`, `(f).Count`, or be assigned first.
#
# The cases, named by the first word of each:
#   check   The three checks #0597 mended, taken out of their files by the parser, each on a stderr that holds its
#           line once, not at all, twice, alone and with nothing else, and on an empty one. The mask they quote with
#           is a stand-in that changes nothing.
#   form    Each form of a use, run here to show how many lines it sees, and searched as a planted file: the search
#           MUST name each form that loses lines, and none that does not.
#   place   How the search finds the function a call means: by the files that are dot-sourced, and otherwise by name.
#   tree    The search over conformance, box/windows and scripts of the tree: one `FAIL` line for each wrong use, or
#           one `PASS` line with the numbers of functions and uses it looked at.
#
# What the search does not see: a call through a variable or a script block (`& $body`), a function whose lines are
# taken out of it by another command first, and a call whose result a script block gives on.
# It prints `PASS <case>` or `FAIL <case>: <why>`, then a count line, and exits 0 when every case passed and 1
# otherwise. It MUST NOT print a full path, an exception message or any value on an error path.
param(
  [string]$Root = (Split-Path -Parent $PSScriptRoot),
  [string]$Work
)
$ErrorActionPreference = 'Stop'

$checkout = Split-Path -Parent $PSScriptRoot
if (-not $Work) { $Work = Join-Path $checkout 'target/line-checks-test' }
$workFull = [IO.Path]::GetFullPath($Work)
$rootFull = [IO.Path]::GetFullPath($Root)
$utf8 = [Text.UTF8Encoding]::new($false)

$script:passed = 0
$script:failed = 0
function Write-Report([string]$Name, [bool]$Ok, [string]$Why) {
  if ($Ok) { $script:passed++; Write-Output "PASS $Name" }
  else { $script:failed++; Write-Output "FAIL ${Name}: $Why" }
}

# ---- The search -------------------------------------------------------------------------------------------------
# A function's name without its scope prefix. The tables below read names without regard to case, as PowerShell does.
function Get-PlainName([string]$Name) { $Name -replace '^(?:script|global|local|private):', '' }

# Where the value of a pipeline goes, climbing out of the statements around it: `value` is a use that gets the
# object itself, `lines` one that takes it for its lines and gets them all as one, and `output` the output of the
# function, the script block or the file around it.
function Get-ValueUse([Ast]$Pipeline) {
  $child = $Pipeline
  $node = $Pipeline.Parent
  $inLoop = $false
  while ($null -ne $node) {
    if ($node -is [AssignmentStatementAst]) { return $(if ($inLoop) { 'lines', 'given by each turn of a loop' } else { 'value', 'assigned' }) }
    if ($node -is [ParenExpressionAst]) { return 'value', 'in parentheses' }
    if ($node -is [ArrayExpressionAst]) { return 'lines', 'in @( )' }
    if ($node -is [SubExpressionAst]) {
      # One object out of `$( )` is given as it is; with a second statement beside it, each stands as one.
      return $(if ($inLoop -or $node.SubExpression.Statements.Count -gt 1) { 'lines', 'in $( ) beside others' } else { 'value', 'alone in $( )' })
    }
    if ($node -is [HashtableAst]) { return 'value', 'a member' }
    if ($node -is [ForEachStatementAst]) {
      if ($node.Condition -eq $child) { return 'lines', 'walked by foreach' }
      $inLoop = $true
    }
    elseif ($node -is [SwitchStatementAst]) { if ($node.Condition -eq $child) { return 'lines', 'walked by switch' } }
    elseif ($node -is [LoopStatementAst]) { $inLoop = $true }
    elseif ($node -is [IfStatementAst]) { if (@($node.Clauses | Where-Object { $_.Item1 -eq $child }).Count -gt 0) { return 'value', 'a condition' } }
    elseif ($node -is [ScriptBlockAst]) {
      if ($node.Parent -is [FunctionDefinitionAst]) { return $(if ($inLoop) { 'output', 'of a loop' } else { 'output', 'of a function' }) }
      return 'output', $(if ($null -eq $node.Parent) { 'of the file' } else { 'of a script block' })
    }
    $child = $node
    $node = $node.Parent
  }
  return 'output', 'of the file'
}

# True for a command that gives what it is given as one object: `Write-Output -NoEnumerate` and its like.
function Test-NoEnumerate([CommandAst]$Command) {
  @($Command.CommandElements | Where-Object { $_ -is [CommandParameterAst] -and $_.ParameterName.Length -ge 3 -and 'NoEnumerate'.StartsWith($_.ParameterName, [StringComparison]::OrdinalIgnoreCase) }).Count -gt 0
}

# The search over a tree. It returns the functions that give their result as one object, how many uses of them it
# looked at, and each wrong one. A name is looked for in the file of the call, then in the files that one
# dot-sources, then in those of the files that dot-source it, and last in the whole tree, since a test MAY take a
# function out of another file by the parser. When the first place that has the name holds it more than once, each is
# asked, and one that gives one object is enough.
function Find-WrongUses([string]$Tree) {
  $files = [ordered]@{}
  $unparsed = [Collections.Generic.List[string]]::new()
  foreach ($d in 'conformance', 'box/windows', 'scripts') {
    $folder = Join-Path $Tree $d
    if (-not (Test-Path -LiteralPath $folder -PathType Container)) { continue }
    foreach ($f in @(Get-ChildItem -LiteralPath $folder -Recurse -File | Where-Object { $_.Extension -in '.ps1', '.psm1' } | Sort-Object FullName)) {
      $tokens = $null
      $errors = $null
      $ast = [Parser]::ParseFile($f.FullName, [ref]$tokens, [ref]$errors)
      $short = [IO.Path]::GetRelativePath($Tree, $f.FullName).Replace('\', '/')
      if ($errors.Count -gt 0) { $unparsed.Add($short); continue }
      $files[$f.FullName] = [pscustomobject]@{ Short = $short; Dir = $f.DirectoryName; Defs = @{}; Commands = [Collections.Generic.List[object]]::new(); Commas = [Collections.Generic.List[object]]::new(); Sources = [Collections.Generic.List[string]]::new(); Reach = $null }
      $entry = $files[$f.FullName]
      $texts = [Collections.Generic.List[object]]::new()
      foreach ($n in $ast.FindAll({ $args[0] -is [FunctionDefinitionAst] -or $args[0] -is [CommandAst] -or $args[0] -is [ArrayLiteralAst] -or $args[0] -is [StringConstantExpressionAst] }, $true)) {
        if ($n -is [FunctionDefinitionAst]) {
          $key = Get-PlainName $n.Name
          if (-not $entry.Defs.ContainsKey($key)) { $entry.Defs[$key] = [Collections.Generic.List[object]]::new() }
          $entry.Defs[$key].Add([pscustomobject]@{ Name = $n.Name; File = $short; Line = $n.Extent.StartLineNumber; Ast = $n; Whole = $false })
        }
        elseif ($n -is [CommandAst]) { $entry.Commands.Add($n) }
        elseif ($n -is [ArrayLiteralAst]) { if ($n.Elements.Count -eq 1 -and $n.Parent -is [CommandExpressionAst]) { $entry.Commas.Add($n) } }
        elseif ($n.Value -match '\.ps1$') { $texts.Add($n) }
      }
      # A file that is dot-sourced is named by a text ending in .ps1 in the command, or, when the command is a
      # variable, in what that variable is given in this file.
      foreach ($c in $entry.Commands) {
        if ($c.InvocationOperator -ne [TokenKind]::Dot) { continue }
        $named = @($texts | Where-Object { $_.Extent.StartOffset -ge $c.Extent.StartOffset -and $_.Extent.EndOffset -le $c.Extent.EndOffset })
        if ($named.Count -eq 0 -and $c.CommandElements[0] -is [VariableExpressionAst]) {
          $variable = $c.CommandElements[0].VariablePath.UserPath
          $named = @($texts | Where-Object {
              $up = $_.Parent
              while ($null -ne $up -and $up -isnot [AssignmentStatementAst]) { $up = $up.Parent }
              $null -ne $up -and $up.Left.Extent.Text -ieq "`$$variable"
            })
        }
        foreach ($t in $named) {
          $rest = $t.Value.Replace('\', '/').TrimStart('/')
          foreach ($base in $f.DirectoryName, (Split-Path -Parent $f.DirectoryName), $Tree) {
            $path = [IO.Path]::GetFullPath((Join-Path $base $rest))
            if (Test-Path -LiteralPath $path -PathType Leaf) { $entry.Sources.Add($path); break }
          }
        }
      }
    }
  }

  # Every file each file reaches by dot-sourcing, itself first.
  foreach ($k in $files.Keys) {
    $seen = [Collections.Generic.List[string]]::new()
    $seen.Add($k)
    for ($i = 0; $i -lt $seen.Count; $i++) { foreach ($s in $files[$seen[$i]].Sources) { if ($files.Contains($s) -and -not $seen.Contains($s)) { $seen.Add($s) } } }
    $files[$k].Reach = $seen
  }
  $everyDef = @{}
  foreach ($e in $files.Values) { foreach ($k in $e.Defs.Keys) { if (-not $everyDef.ContainsKey($k)) { $everyDef[$k] = [Collections.Generic.List[object]]::new() }; $everyDef[$k].AddRange($e.Defs[$k]) } }
  $resolved = @{}
  $resolve = {
    param([string]$File, [string]$Name)
    $key = Get-PlainName $Name
    if (-not $everyDef.ContainsKey($key)) { return }
    if ($resolved.ContainsKey("$File|$key")) { return $resolved["$File|$key"] }
    $found = $null
    if ($files[$File].Defs.ContainsKey($key)) { $found = @($files[$File].Defs[$key]) }
    if (-not $found) { $found = @(foreach ($r in $files[$File].Reach) { if ($files[$r].Defs.ContainsKey($key)) { $files[$r].Defs[$key] } }) }
    if (-not $found) { $found = @(foreach ($e in $files.Values) { if ($e.Reach.Contains($File)) { foreach ($r in $e.Reach) { if ($files[$r].Defs.ContainsKey($key)) { $files[$r].Defs[$key] } } } }) }
    if (-not $found) { $found = @($everyDef[$key]) }
    $resolved["$File|$key"] = $found
    $found
  }

  # The functions that give one object: by `, x` or a -NoEnumerate command as their own output, outside a loop, and
  # then those whose own output is a bare call of one, until no more are found.
  $ownerOf = {
    param([Ast]$Node, $Entry)
    $up = $Node.Parent
    while ($null -ne $up -and $up -isnot [FunctionDefinitionAst]) { $up = $up.Parent }
    $Entry.Defs[(Get-PlainName $up.Name)] | Where-Object { $_.Ast -eq $up }
  }
  $passes = [Collections.Generic.List[object]]::new()
  foreach ($file in $files.Keys) {
    $e = $files[$file]
    foreach ($a in $e.Commas) {
      $line = $a.Parent.Parent
      if ($line -isnot [PipelineAst] -or $line.PipelineElements.Count -ne 1) { continue }
      if ((@(Get-ValueUse $line) -join ' ') -ceq 'output of a function') { (& $ownerOf $a $e).Whole = $true }
    }
    foreach ($c in $e.Commands) {
      if ($c.Parent.PipelineElements[-1] -ne $c) { continue }
      if ((@(Get-ValueUse $c.Parent) -join ' ') -cne 'output of a function') { continue }
      if (Test-NoEnumerate $c) { (& $ownerOf $c $e).Whole = $true }
      elseif ($c.Parent.PipelineElements.Count -eq 1 -and $c.GetCommandName()) { $passes.Add(@{ Command = $c; File = $file; Entry = $e }) }
    }
  }
  do {
    $more = $false
    foreach ($p in $passes) {
      $owner = & $ownerOf $p.Command $p.Entry
      if ($owner.Whole) { continue }
      if (@(& $resolve $p.File $p.Command.GetCommandName() | Where-Object { $_.Whole }).Count -gt 0) { $owner.Whole = $true; $more = $true }
    }
  } while ($more)

  $uses = 0
  $kinds = @{}
  $wrong = [Collections.Generic.List[string]]::new()
  foreach ($file in $files.Keys) {
    foreach ($c in $files[$file].Commands) {
      $name = $c.GetCommandName()
      if (-not $name) { continue }
      if (-not (Test-NoEnumerate $c) -and @(& $resolve $file $name | Where-Object { $_.Whole }).Count -eq 0) { continue }
      $uses++
      if ($c.Parent.PipelineElements[-1] -ne $c) {
        $next = $c.Parent.PipelineElements[$c.Parent.PipelineElements.IndexOf($c) + 1]
        $use = if ($next -is [CommandAst] -and $next.GetCommandName() -ieq 'Out-Null') { 'value', 'thrown away' } else { 'lines', 'piped with no parentheses' }
      }
      else { $use = @(Get-ValueUse $c.Parent) }
      $kinds["$($use[0]): $($use[1])"] = 1 + $kinds["$($use[0]): $($use[1])"]
      if ($use[0] -ceq 'lines') { $wrong.Add("$($files[$file].Short):$($c.Extent.StartLineNumber): $name is $($use[1])") }
    }
  }
  $functions = @(foreach ($e in $files.Values) { foreach ($d in $e.Defs.Values) { foreach ($x in $d) { if ($x.Whole) { "$($x.File):$($x.Line): $($x.Name)" } } } })
  [pscustomobject]@{ Files = $files.Count; Unparsed = $unparsed; Functions = $functions; Uses = $uses; Kinds = $kinds; Wrong = $wrong }
}

# ---- The three checks ----------------------------------------------------------------------------------------------
# The text of one function of a file of the tree, by the parser; none when the file or the function is not there.
function Get-FunctionText([string]$File, [string]$Name) {
  $path = Join-Path $rootFull $File
  if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return }
  $tokens = $null
  $errors = $null
  $ast = [Parser]::ParseFile($path, [ref]$tokens, [ref]$errors)
  $ast.FindAll({ $args[0] -is [FunctionDefinitionAst] }, $true) | Where-Object { $_.Name -ceq $Name } | Select-Object -First 1 | ForEach-Object { $_.Extent.Text }
}
# The problems one check adds for one stderr. The functions are the files' own, defined for this call alone.
function Get-CheckProblems([string[]]$Texts, [scriptblock]$Call, [string]$Stderr) {
  function ConvertTo-HpMasked($Text) { $Text }
  foreach ($t in $Texts) { . ([scriptblock]::Create($t)) }
  $problems = [Collections.Generic.List[string]]::new()
  try { & $Call $problems ([pscustomobject]@{ Stderr = $Stderr }) } catch { return 'an error and no' }
  $problems.Count
}
function Test-LineCheck($C) {
  $texts = @(foreach ($n in $C.Needs.Keys) { Get-FunctionText $C.Needs[$n] $n })
  if ($texts.Count -ne $C.Needs.Count) { Write-Report "check $($C.Name)" $false 'the check, or a function it calls, is not in its file'; return }
  $one = 'Checking the setup of the host...'
  $two = 'agentspace: 1 of 2 hosts failed.'
  $line = $C.Line
  $cases = [ordered]@{
    'its line once, beside two others'        = @{ Want = 0; Err = "$one`n$line`n$two`n" }
    'its line once, the last of three'        = @{ Want = 0; Err = "$one`n$two`n$line`n" }
    'its line alone'                          = @{ Want = 0; Err = "$line`n" }
    'its line alone, with no line feed'       = @{ Want = 0; Err = $line }
    'its line missing among two others'       = @{ Want = 1; Err = "$one`n$two`n" }
    'its line missing, one other alone'       = @{ Want = 1; Err = "$one`n" }
    'its line twice, beside two others'       = @{ Want = 1; Err = "$one`n$line`n$two`n$line`n" }
    'its line twice and no other'             = @{ Want = 1; Err = "$line`n$line`n" }
    'an empty stderr'                         = @{ Want = 1; Err = '' }
    $C.Odd.Say                                = @{ Want = $C.Odd.Want; Err = "$one`n$($C.Odd.Line)`n$two`n" }
  }
  foreach ($k in $cases.Keys) {
    $n = Get-CheckProblems $texts $C.Call $cases[$k].Err
    Write-Report "check $($C.Name): $k" ($n -eq $cases[$k].Want) "it added $n problems, not $($cases[$k].Want)"
  }
}
$common = 'conformance/operator/host-provision-common.ps1'
$setup = 'conformance/operator/gpu-setup-common.ps1'
$lineChecks = @(
  @{
    Name = 'Add-GsStderrProblem'; Needs = [ordered]@{ 'Get-HpLines' = $common; 'Format-GsText' = $setup; 'Add-GsStderrProblem' = $setup }
    Line = 'agentspace: The setup failed.'; Call = { param($P, $Run) Add-GsStderrProblem $P $Run 'agentspace: The setup failed.' }
    Odd = @{ Say = 'a line that only holds its text'; Want = 1; Line = 'agentspace: The setup failed. Again.' }
  }
  @{
    Name = 'Add-GsStderrStartProblem'; Needs = [ordered]@{ 'Get-HpLines' = $common; 'Format-GsText' = $setup; 'Add-GsStderrStartProblem' = $setup }
    Line = 'agentspace: The setup failed (timed out).'; Call = { param($P, $Run) Add-GsStderrStartProblem $P $Run 'agentspace: The setup failed (' 'the setup failed' }
    Odd = @{ Say = 'a line with its text after others'; Want = 1; Line = 'Then agentspace: The setup failed (timed out).' }
  }
  @{
    Name = 'Add-RsPrintedOnceProblem'; Needs = [ordered]@{ 'Get-HpLines' = $common; 'Add-RsPrintedOnceProblem' = 'conformance/operator/test-unmet-host-provision-refused.ps1' }
    Line = 'The role could not be taken: Made up'; Call = { param($P, $Run) Add-RsPrintedOnceProblem $P $Run 'The role could not be taken: Made up' }
    Odd = @{ Say = 'its text once, inside a longer line'; Want = 0; Line = 'agentspace: The role could not be taken: Made up, twice' }
  }
)

# ---- The forms ---------------------------------------------------------------------------------------------------
# Each sets $n to the number of lines it sees. Get-Rows gives 3 lines as one object; the default Want is 3, all of
# them. Wrong is how many uses the search MUST name, 0 when the form sees every line.
$rows = "function Get-Rows { , @('a', 'b', 'c') }"
$forms = [ordered]@{
  'f | ...'                              = @{ Wrong = 1; Sees = 1; Text = '$n = @(Get-Rows | Where-Object { $true }).Count' }
  '@(f)'                                 = @{ Wrong = 1; Sees = 1; Text = '$n = @(Get-Rows).Count' }
  '$x = @(f)'                            = @{ Wrong = 1; Sees = 1; Text = '$x = @(Get-Rows); $n = $x.Count' }
  '@(f; f)'                              = @{ Wrong = 2; Sees = 2; Text = '$n = @(Get-Rows; Get-Rows).Count' }
  '@(if ... { f })'                      = @{ Wrong = 1; Sees = 1; Text = '$n = @(if ($true) { Get-Rows }).Count' }
  'foreach ($x in f)'                    = @{ Wrong = 1; Sees = 1; Text = '$n = 0; foreach ($x in Get-Rows) { $n++ }' }
  'foreach ($x in @(f))'                 = @{ Wrong = 1; Sees = 1; Text = '$n = 0; foreach ($x in @(Get-Rows)) { $n++ }' }
  'switch (f)'                           = @{ Wrong = 1; Sees = 1; Text = '$n = 0; switch (Get-Rows) { default { $n++ } }' }
  '$(f; f)'                              = @{ Wrong = 2; Sees = 2; Text = '$n = $(Get-Rows; Get-Rows).Count' }
  '$x = foreach (...) { f }'             = @{ Wrong = 1; Sees = 2; Text = '$x = foreach ($i in 1, 2) { Get-Rows }; $n = $x.Count' }
  '$x = while (...) { f }'               = @{ Wrong = 1; Sees = 2; Text = '$i = 0; $x = while ($i -lt 2) { $i++; Get-Rows }; $n = $x.Count' }
  'a function that passes on one that passes f on' = @{ Wrong = 1; Sees = 1; Text = 'function Get-Last { Get-More }; function Get-More { Get-Rows }; $n = @(Get-Last).Count' }
  'a function that passes f on, piped'   = @{ Wrong = 1; Sees = 1; Text = 'function Get-More { Get-Rows }; $n = @(Get-More | Where-Object { $true }).Count' }
  'a function that returns f, in @( )'   = @{ Wrong = 1; Sees = 1; Text = 'function Get-More { return Get-Rows }; $n = @(Get-More).Count' }
  'return , x'                           = @{ Wrong = 1; Sees = 1; Text = 'function Get-Two { return , @(1, 2) }; $n = @(Get-Two).Count' }
  ', x in one branch'                    = @{ Wrong = 1; Sees = 1; Text = 'function Get-Two($a) { if ($a) { return @() } else { try { , @(1, 2) } catch { } } }; $n = @(Get-Two).Count' }
  'Write-Output -NoEnumerate'            = @{ Wrong = 1; Sees = 1; Text = 'function Get-Two { Write-Output -NoEnumerate @(1, 2) }; $n = @(Get-Two).Count' }
  'Write-Output -NoEnumerate, piped'     = @{ Wrong = 1; Sees = 1; Text = '$n = @(Write-Output -NoEnumerate @(1, 2) | Where-Object { $true }).Count' }
  'a function named with a scope'        = @{ Wrong = 1; Sees = 1; Text = 'function script:Get-Two { , @(1, 2) }; $n = @(Get-Two).Count' }
  'a call in another case'               = @{ Wrong = 1; Sees = 1; Text = '$n = @(GET-ROWS).Count' }
  '(f) | ...'                            = @{ Wrong = 0; Sees = 3; Text = '$n = @((Get-Rows) | Where-Object { $true }).Count' }
  'foreach ($x in (f))'                  = @{ Wrong = 0; Sees = 3; Text = '$n = 0; foreach ($x in (Get-Rows)) { $n++ }' }
  'switch ((f))'                         = @{ Wrong = 0; Sees = 3; Text = '$n = 0; switch ((Get-Rows)) { default { $n++ } }' }
  '$x = f'                               = @{ Wrong = 0; Sees = 3; Text = '$x = Get-Rows; $n = $x.Count' }
  '$x = f, then walked'                  = @{ Wrong = 0; Sees = 3; Text = '$x = Get-Rows; $n = 0; foreach ($y in $x) { $n++ }' }
  '$x = if ... { f }'                    = @{ Wrong = 0; Sees = 3; Text = '$x = if ($true) { Get-Rows }; $n = $x.Count' }
  '$x = $(f)'                            = @{ Wrong = 0; Sees = 3; Text = '$x = $(Get-Rows); $n = $x.Count' }
  '$(f) | ...'                           = @{ Wrong = 0; Sees = 3; Text = '$n = @($(Get-Rows) | Where-Object { $true }).Count' }
  'foreach ($x in $(f))'                 = @{ Wrong = 0; Sees = 3; Text = '$n = 0; foreach ($x in $(Get-Rows)) { $n++ }' }
  '$x += f'                              = @{ Wrong = 0; Sees = 3; Text = '$x = @(); $x += Get-Rows; $n = $x.Count' }
  '(f).Count'                            = @{ Wrong = 0; Sees = 3; Text = '$n = (Get-Rows).Count' }
  '@((f))'                               = @{ Wrong = 0; Sees = 3; Text = '$n = @((Get-Rows)).Count' }
  '@{ a = f }'                           = @{ Wrong = 0; Sees = 3; Text = '$x = @{ a = Get-Rows }; $n = $x.a.Count' }
  '"$(f)"'                               = @{ Wrong = 0; Sees = 3; Text = '$n = ("$(Get-Rows)" -split " ").Count' }
  'f | Out-Null'                         = @{ Wrong = 0; Sees = 3; Text = 'Get-Rows | Out-Null; $n = 3' }
  'a function that gives (f), piped'     = @{ Wrong = 0; Sees = 3; Text = 'function Get-More { (Get-Rows) }; $n = @(Get-More | Where-Object { $true }).Count' }
  'a function that gives its lines'      = @{ Wrong = 0; Sees = 3; Text = 'function Get-Plain { @(1, 2, 3) }; $n = @(Get-Plain | Where-Object { $true }).Count' }
  'a function that gives , x in a loop'  = @{ Wrong = 0; Sees = 2; Text = 'function Get-Each { foreach ($i in 1, 2) { , @($i, 0, 0) } }; $n = @(Get-Each).Count' }
  ', x that is no output of a function'  = @{ Wrong = 0; Sees = 3; Text = 'function Get-Plain { $x = , @(1, 2); $x + 3, 4 }; $n = @(Get-Plain).Count' }
  'the call in a comment and a string'   = @{ Wrong = 0; Sees = 3; Text = '$n = 3 # @(Get-Rows).Count' + "`n" + '$x = ''Get-Rows | Where-Object'''  }
}
function Add-PlantedFile([string]$Tree, [string]$File, [string]$Text) {
  $path = Join-Path (Join-Path $workFull $Tree) $File
  [void](New-Item -ItemType Directory -Path (Split-Path -Parent $path) -Force -ErrorAction Stop)
  [IO.File]::WriteAllText($path, $Text, $utf8)
}
# Judges the search over one planted tree: exactly these wrong uses, each `<file>:<line>: `, in order.
function Test-Search([string]$Name, [string]$Tree, [string[]]$Want) {
  $found = Find-WrongUses (Join-Path $workFull $Tree)
  $got = @($found.Wrong | ForEach-Object { ($_ -split ': ')[0] })
  Write-Report $Name (($got -join ' ') -ceq ($Want -join ' ')) "the search named '$($got -join ' ')', not '$($Want -join ' ')'"
}

if (Test-Path -LiteralPath $workFull) {
  Write-Output 'FAIL setup: the work folder exists already, and the test never touches a folder it did not make.'
  exit 1
}
$phase = 'setup'
# The work folder's parent, such as an extraction's `target`: removed at the end only when this test made it.
$parentFull = Split-Path -Parent $workFull
$parentExisted = Test-Path -LiteralPath $parentFull
try {
  [void](New-Item -ItemType Directory -Path $workFull -ErrorAction Stop)

  $phase = 'check'
  foreach ($c in $lineChecks) { Test-LineCheck $c }

  $phase = 'form'
  $i = 0
  foreach ($k in $forms.Keys) {
    $f = $forms[$k]
    $n = & ([scriptblock]::Create("$rows`n$($f.Text)`n`$n"))
    Write-Report "form $k, run: it sees $($f.Sees)" ($n -eq $f.Sees) "it saw $n"
    $i++
    Add-PlantedFile "form-$i" 'conformance/a.ps1' "$rows`n$($f.Text)`n"
    Test-Search "form $k, searched: $(if ($f.Wrong) { "named $($f.Wrong) time(s)" } else { 'not named' })" "form-$i" @(@('conformance/a.ps1:2') * $f.Wrong)
  }

  $phase = 'place'
  $plain = "function Get-Rows { @('a', 'b', 'c') }"
  $use = '$n = @(Get-Rows).Count'
  Add-PlantedFile 'sourced' 'conformance/x/common.ps1' $rows
  Add-PlantedFile 'sourced' 'conformance/x/a.ps1' ". (Join-Path `$PSScriptRoot 'common.ps1')`n$use"
  Add-PlantedFile 'sourced' 'conformance/x/b.ps1' ". (Join-Path (Split-Path -Parent `$PSScriptRoot) 'y\plain.ps1')`n$use"
  Add-PlantedFile 'sourced' 'conformance/y/plain.ps1' $plain
  Test-Search 'place a function of the file that is dot-sourced, and not one of the same name elsewhere' 'sourced' @('conformance/x/a.ps1:2')
  Add-PlantedFile 'chain' 'box/windows/first.ps1' $plain
  Add-PlantedFile 'chain' 'box/windows/second.ps1' ". (Join-Path `$PSScriptRoot 'first.ps1')"
  Add-PlantedFile 'chain' 'box/windows/tests/a.ps1' "`$path = Join-Path `$PSScriptRoot '..\second.ps1'`n. `$path`n$use"
  Add-PlantedFile 'chain' 'scripts/rows.ps1' $rows
  Test-Search 'place a function two files away, the first named by a variable, and not one elsewhere' 'chain' @()
  Add-PlantedFile 'above' 'conformance/main.ps1' ". (Join-Path `$PSScriptRoot 'rows.ps1')`n. (Join-Path `$PSScriptRoot 'part.ps1')"
  Add-PlantedFile 'above' 'conformance/rows.ps1' $plain
  Add-PlantedFile 'above' 'conformance/part.ps1' $use
  Add-PlantedFile 'above' 'scripts/rows.ps1' $rows
  Test-Search 'place a function by the file that dot-sources the caller, and not one elsewhere' 'above' @()
  Add-PlantedFile 'own' 'conformance/a.ps1' ". (Join-Path `$PSScriptRoot 'b.ps1')`n$plain`n$use"
  Add-PlantedFile 'own' 'conformance/b.ps1' $rows
  Test-Search 'place a function of the caller''s own file, before one it dot-sources' 'own' @()
  Add-PlantedFile 'taken' 'box/windows/a.ps1' $rows
  Add-PlantedFile 'taken' 'box/windows/tests/t.ps1' $use
  Test-Search 'place a function in no file that is reached, by its name' 'taken' @('box/windows/tests/t.ps1:1')
  Add-PlantedFile 'broken' 'scripts/a.ps1' 'function Get-Rows {'
  Write-Report 'place a file that does not parse is told' ((Find-WrongUses (Join-Path $workFull 'broken')).Unparsed.Count -eq 1) 'it was not'

  $phase = 'tree'
  $found = Find-WrongUses $rootFull
  foreach ($u in $found.Unparsed) { Write-Report "tree $u" $false 'it does not parse, so it was not searched' }
  foreach ($w in $found.Wrong) { Write-Report "tree $(($w -split ': ')[0])" $false (($w -split ': ', 2)[1] + ', so its lines are taken as one') }
  Write-Report 'tree the search sees Get-HpLines of host-provision-common.ps1' (@($found.Functions | Where-Object { $_ -clike 'conformance/operator/host-provision-common.ps1:*: Get-HpLines' }).Count -eq 1) 'it does not, so it proves nothing'
  if ($found.Wrong.Count -eq 0 -and $found.Unparsed.Count -eq 0) {
    Write-Report "tree no wrong use: $($found.Files) files, $($found.Functions.Count) functions that give one object, $($found.Uses) uses of them" ($found.Uses -gt 0) 'no use was looked at'
  }
}
catch {
  $script:failed++
  Write-Output "FAIL ${phase}: the test could not go on."
}
finally {
  try {
    if (Test-Path -LiteralPath $workFull) { Remove-Item -LiteralPath $workFull -Recurse -Force -ErrorAction Stop }
    if (-not $parentExisted -and (Test-Path -LiteralPath $parentFull) -and @(Get-ChildItem -LiteralPath $parentFull -Force).Count -eq 0) {
      Remove-Item -LiteralPath $parentFull -Force -ErrorAction Stop
    }
  }
  catch {
    $script:failed++
    Write-Output 'FAIL cleanup: the work folder could not be removed.'
  }
}

Write-Output "$($script:passed) passed, $($script:failed) failed"
if ($script:failed -gt 0) { exit 1 }
exit 0
