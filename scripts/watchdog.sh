#!/bin/bash
# shellcheck disable=SC2312  # date does not fail, and a stat that fails counts as 0.
# The architect's 10-minute watchdog on a dev lead, for a host without PowerShell (AGENTS.md,
# "The architect's watchdog on a dev lead"; handoff-v1.0-architect.md, Running T01, step 4).
# Usage, under the Monitor tool: scripts/watchdog.sh <stamp file>. Reset: touch the stamp on every
# status from the dev lead. Fires once when the stamp is 600 s old, again only after a reset, and
# ends itself after 28 minutes so a Monitor expiry never kills it mid-read; re-arm then.
S="$1"
end=$(($(date +%s) + 1680))
fired=0
[ -f "$S" ] || {
  echo "Watchdog: stamp file missing, not armed"; exit 1
}
echo "Watchdog armed at $(date +%-I:%M%P)"
while [ "$(date +%s)" -lt "$end" ]; do
  age=$(($(date +%s) - $(stat -c %Y "$S" 2>/dev/null || echo 0)))
  if [ "$age" -ge 600 ] && [ "$fired" -eq 0 ]; then
    echo "Watchdog FIRED: no dev lead status for ${age}s ($(date +%-I:%M%P))"
    fired=1
  fi
  [ "$age" -lt 600 ] && fired=0
  sleep 20
done
echo "Watchdog window ended at $(date +%-I:%M%P); re-arm"
