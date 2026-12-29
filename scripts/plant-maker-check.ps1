#Requires -Version 7.2
# RFC 2119 keywords; the capitals are load-bearing.
#
# What a plant maker does to a plant's text, and what its -Check says (E1.14-T01-S02, #0523; D197 F2).
# Every maker under conformance/*/plants MUST dot-source this file, so that the counting lives once: its
# edit loop edits through Edit-PlantText, and its -Check answers with Invoke-PlantMakerCheck, which judges
# each plant through the same function. Process tool, not product (D28). It defines two functions and does
# nothing else.
#
# A definition is a table with a File, a path relative to the tree's root, and either an Old and a New or
# Edits, a list of tables that each have an Old and a New. Each Old and New, and the file's text, have every
# CRLF made LF before they are compared, so a checkout and a `git archive` extraction answer alike.
#
# The lines of a -Check, sorted by id:
#   FOUND <id> <file> <sha256>  The plant's every edit finds its text once and changes the file. The digest is of the
#                               planted file, its lines ended by LF and with no byte order mark, for the comparison
#                               with a committed patch of the same name (scripts/check-plants-apply.ps1, #0672).
#   STALE <id> <file>: <why>    It does not. <file> is `-` when there is none to name.
#   Checked: <n> plants, <f> found, <s> stale.
# A plant is stale when: an edit's text is found no times or more than once, or is empty; an edit changes
# nothing, or the edits together leave the file as it was; its file is missing, or is not a path inside the
# tree, or is outside the folder its maker keeps to; the maker's default list names it and no definition
# does; or a definition names it and the default list does not. No absolute path is printed.
# Exit codes, which the maker ends with: 0 none is stale, 1 one or more is, 2 anything else.

# Makes one plant's edits in a text, in order, each on the text the edit before it left. Returns Text, the
# text with every edit made, when Why is $null, and otherwise Why, the reason the first failing edit gives.
function Edit-PlantText {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$Text, [Parameter(Mandatory)]$Def)
  $before = $Text.Replace("`r`n", "`n")
  $after = $before
  $edits = if ($Def.Edits) { @($Def.Edits) } else { @(@{ Old = $Def.Old; New = $Def.New }) }
  foreach ($e in $edits) {
    $old = ([string]$e.Old).Replace("`r`n", "`n")
    $new = ([string]$e.New).Replace("`r`n", "`n")
    if ($old.Length -eq 0) { return @{ Text = $null; Why = 'its exact text is empty' } }
    $count = ([regex]::Matches($after, [regex]::Escape($old))).Count
    if ($count -ne 1) { return @{ Text = $null; Why = "the text to plant was found $count times, not once" } }
    $changed = $after.Replace($old, $new)
    if ($changed -ceq $after) { return @{ Text = $null; Why = 'the file did not change' } }
    $after = $changed
  }
  # Edits that undo each other plant nothing.
  if ($after -ceq $before) { return @{ Text = $null; Why = 'the file did not change' } }
  return @{ Text = $after; Why = $null }
}

# Judges every plant of one maker against the tree at Root, writing nothing and running no program. Defs is
# the maker's table of definitions by id, Listed its default list of ids, and Under, when given, the folder
# every plant's file MUST be in. Returns Lines, to print, and Code, to exit with.
function Invoke-PlantMakerCheck {
  param(
    [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][System.Collections.IDictionary]$Defs,
    [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$Listed,
    [string]$Under = ''
  )
  try {
    $utf8 = [Text.UTF8Encoding]::new($false)
    $seen = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    [string[]]$ids = @(@($Defs.Keys) + @($Listed) | ForEach-Object { [string]$_ } | Where-Object { $seen.Add($_) })
    [Array]::Sort($ids, [StringComparer]::Ordinal)
    $lines = [System.Collections.Generic.List[string]]::new()
    $found = 0
    $stale = 0
    foreach ($id in $ids) {
      $why = [System.Collections.Generic.List[string]]::new()
      $file = '-'
      $digest = ''
      if (-not $Defs.Contains($id)) {
        $why.Add('the default list names it, and no plant is defined')
      } else {
        $d = $Defs[$id]
        if ($Listed -notcontains $id) { $why.Add('the default list does not name it') }
        $named = [string]$d.File
        if ([string]::IsNullOrEmpty($named)) { $why.Add('it names no file') }
        elseif ([IO.Path]::IsPathRooted($named) -or ($named -split '[\\/]') -contains '..') { $why.Add('its file is not a path inside the tree') }
        else {
          $file = $named
          $path = Join-Path $Root $named
          if ($Under -and -not $named.StartsWith($Under, [StringComparison]::Ordinal)) { $why.Add("its file is not under $Under") }
          if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $why.Add('its file is missing') }
          else {
            $edit = Edit-PlantText -Text ([IO.File]::ReadAllText($path, $utf8)) -Def $d
            if ($edit.Why) { $why.Add($edit.Why) }
            else { $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($utf8.GetBytes($edit.Text))) }
          }
        }
      }
      if ($why.Count -eq 0) { $found++; $lines.Add("FOUND $id $file $digest") }
      else { $stale++; $lines.Add("STALE $id ${file}: $($why -join '; ')") }
    }
    $lines.Add("Checked: $($ids.Count) plants, $found found, $stale stale.")
    return @{ Lines = $lines.ToArray(); Code = $(if ($stale -eq 0) { 0 } else { 1 }) }
  } catch {
    # No message is printed: its text can hold a path.
    return @{ Lines = @('FAIL The plants could not be checked.'); Code = 2 }
  }
}
