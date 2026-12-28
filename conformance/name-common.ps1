#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# How the suite looks for a user's or a computer's name in a text (E1.18-T01-S02, #0630;
# docs/conformance.md, "The shared mask"). Two rules, one for a check and one for a mask, since a mistake
# costs each something else: a check that finds too much fails a sound message, and a mask that finds too
# little prints a real name.
#   Test-ConformanceNameIn           True when a text holds a name as a word of its own. Checks use it.
#   Get-ConformanceNameMaskPattern   The regex that finds every occurrence a mask hides. Masks use it.
#
# It defines these two functions, runs nothing, and sets no variable in the caller's scope.
# conformance\mask-common.ps1 dot-sources it, so every file that loads the harness has both functions, and
# scripts\live\mask.ps1 dot-sources it too. The two MUST travel together: where the live mask is copied to
# another machine, this file MUST be copied with it.

# True when $Name occurs in $Text, in any case, with no letter and no digit directly beside it. `_`, `-`, `.`,
# `\` and `/` are neither, so a folder of a path is found. Every occurrence is looked at: "agentspace for agent"
# holds `agent`. An empty or missing name is never in a text, and there is no minimum length.
# agentspace's two profiles, agent-linux and agent-windows, are words of its own that its messages name, so a name
# that stands only inside one of them is not found: it says nothing of the user `agent`. A name that is itself a
# profile's is found as any other. The Rust tests' name_is_in (crates/agentspace-cli/tests/common/name_in.rs) is the
# same rule.
function Test-ConformanceNameIn {
  param([string]$Text, [string]$Name)
  if ([string]::IsNullOrEmpty($Text) -or [string]::IsNullOrEmpty($Name)) { return $false }
  $alone = { param($Word) '(?<![\p{L}\p{Nd}])' + [regex]::Escape($Word) + '(?![\p{L}\p{Nd}])' }
  # A profile's name that holds the name is taken out, as a whole word, before the name is looked for.
  foreach ($profileName in 'agent-linux', 'agent-windows') {
    if ($profileName -ne $Name -and [regex]::IsMatch($profileName, (& $alone $Name), 'IgnoreCase')) { $Text = [regex]::Replace($Text, (& $alone $profileName), ' ', 'IgnoreCase') }
  }
  return [regex]::IsMatch($Text, (& $alone $Name), 'IgnoreCase')
}

# The regex text, to be used with IgnoreCase, of what a mask hides for $Name: every occurrence, in any case,
# whatever is beside it, but for one that lies wholly inside a word of the list below. A name that is itself
# such a word is hidden everywhere. The exception is a negative lookahead at the name's start, with one
# alternative for each place where the name occurs in the word: the letters before it behind, the rest ahead. So
# an occurrence that is left takes no text, and one that overlaps it is still hidden. An empty name matches
# nothing.
function Get-ConformanceNameMaskPattern {
  param([string]$Name)
  if ([string]::IsNullOrEmpty($Name)) { return '(?!)' }
  # The words a name may lie in and be left. The list is short on purpose: each word added to it hides less of a
  # real name, so a word MUST NOT be added to make an output easier to read.
  $words = @('agentspace')
  $inside = [System.Collections.Generic.List[string]]::new()
  foreach ($word in $words) {
    if ($word -eq $Name) { continue }
    for ($at = $word.IndexOf($Name, [StringComparison]::OrdinalIgnoreCase); $at -ge 0; $at = $word.IndexOf($Name, $at + 1, [StringComparison]::OrdinalIgnoreCase)) {
      $before = if ($at -gt 0) { '(?<=' + [regex]::Escape($word.Substring(0, $at)) + ')' } else { '' }
      $inside.Add($before + [regex]::Escape($word.Substring($at)))
    }
  }
  $left = if ($inside.Count -gt 0) { '(?!' + ($inside -join '|') + ')' } else { '' }
  return $left + [regex]::Escape($Name)
}
