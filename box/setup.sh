#!/bin/bash
# Sets a Linux host up, brings it up to date or gives it its tools, in one go: the install, the wait for this
# boot's patch run, the bootstrap, the swap file and Codex's rules (D244 B3, D245 P2 and P3; #0647, #0652).
# RFC 2119 keywords; the capitals are load-bearing.
#
#   setup.sh start <folder> <login>          As root, by the first connection of a set-up, a sync or a bootstrap.
#   setup.sh run <folder> <number> <login>   As root, inside agentspace-setup.service alone.
#
# <folder> is the unpacked archive in /run/.agentspace-setup.<10 characters>, made and checked by
# root (D265 H24). The remote command passes the invoking user that sudo identified as <login>.
#
# The archive's file `steps` names the steps to run: one line, one space between two names. Those alone are
# run, in the order this script has them. One that is missing, empty or not in that form, that names a step
# twice, or one that this script does not know, is `failed unpack 0 <why>` before any step.
#
# `start` prints lines that begin `agentspace-setup: ` on stdout and no other; HostSetup in
# crates/agentspace-operator-api/src/platform.rs gives their form and the exit codes: 0 after `finished`,
# 1 after `failed`, 4 after `lost`. Everything else goes to stderr. Wrong arguments exit 2.
#
# - The work does not hang on the connection. `start` hands it to one systemd unit, and then only follows
#   what that writes. So a connection that ends never stops apt half way, and two runs never overlap.
# - A `start` that finds the unit running with the same archive follows it from its first line. With
#   another archive it says `waiting` once, waits until that run has ended, then starts its own.
# - No program here MAY be sent a signal by this script. systemd ends a unit that has run for 90 minutes,
#   so a step that hangs holds no later run for longer, and that step is then said to have failed.
# - A patch run that failed is started once more. An install that left a warning is run once more in the step
#   `swap`, but only in a run that has the step `bootstrap` too: a `sync` runs its install once (#0647, #0652).
# - A warning of this script's own is in `output` as well, since the laptop prints that and no `warning` line.
# - The state is root's, in /run/agentspace-setup, which a restart of the host empties:
#   `archive`, the SHA-256 of the running archive's manifest; `events`, the lines without their prefix;
#   `output`, what the steps print; `lock`, held while a `start` looks and starts. Each run makes the first
#   three anew, so a follower that has them open reads its own run's lines and never another's.
# - The unit removes its folder before its last line, or as it ends. A `start` that begins a run removes the
#   archive folders in /run that are more than 2 hours old, and no younger one: another connection may still
#   unpack its archive there, or wait with it.
# - Each step can be run again. No `set -e`: every status that matters is tested where it arises.
#
# AGENTSPACE_SETUP_ROOT is for box/tests alone (D63): a folder put before each of this script's own
# absolute paths. A unit, script or file that sync installs or runs MUST NOT set it. Every program but
# bash is found on PATH, so that box/tests can put a stand-in first.
# The steps and the traps call functions by their names, which shellcheck does not follow.
# shellcheck disable=SC2329
set -u

root=${AGENTSPACE_SETUP_ROOT:-}
state=$root/run/agentspace-setup
patched=$root/run/agentspace/patched
# Why the patch run ended without patching, in one line for a person, when it left one (agentspace-patch).
patch_why=$root/run/agentspace/patch-why
warnings=$root/var/lib/agentspace/install-warnings
environment=$root/etc/environment
locale=$root/etc/default/locale
uptime=$root/proc/uptime
codex_rules=$root/usr/local/bin/agentspace-codex-rules
unit=agentspace-setup.service
patch_unit=agentspace-patch.service
patch_limit=1800
# The seconds a run may take. The patch run may take 30 minutes of them, and apt waits for its lock.
run_limit=5400

# Why the archive's steps were refused, or a failed step's own words, when it has some.
why=""

usage() {
  echo "setup.sh: Usage: setup.sh start <folder> <login>, or setup.sh run <folder> <number> <login>" >&2
  exit 2
}

# An unpacked archive's folder, and nothing else, by its name and its kind.
is_folder() {
  [[ ${1%/*} == "$root/run" && ${1##*/} =~ ^\.agentspace-setup\.[A-Za-z0-9]{10}$ ]] && [ -d "$1" ] && [ ! -L "$1" ]
}

remove_folder() {
  if is_folder "$1"; then rm -rf -- "$1"; fi
}

# The blocks available to a user on the boot disk exclude the reserve for root (D253 T8).
# A failed read proves nothing. Even one free block leaves the low-space path of D253 T14 open.
disk_full() {
  local free
  free=$(stat -f -c '%a %S' "${root:-/}" 2>/dev/null) || return 1
  [[ $free =~ ^0\ [1-9][0-9]*$ ]]
}

# Whether nothing was put into the folder for more than 2 hours.
# shellcheck disable=SC2312  # A find that fails prints nothing, and the folder is then kept.
is_old() { [ -n "$(find "$1" -maxdepth 0 -mmin +120 2>/dev/null)" ]; }

# The seconds since the host started, which no change of its clock moves.
uptime_seconds() {
  local up=""
  { read -r up _ <"$uptime"; } 2>/dev/null
  up=${up%%.*}
  if [[ ! $up =~ ^[0-9]+$ ]]; then up=$SECONDS; fi
  printf '%s' "$up"
}

# Every step there is, in the order they are run.
known_steps=(install patch bootstrap swap rules)
# The run's own steps, in the same order.
steps=()

# Sets `steps` from the file `steps` of the archive's folder $1. Otherwise it returns 1, and `why` says why.
read_steps() {
  local text="" name asked=" "
  local form=$'^[a-z0-9-]+( [a-z0-9-]+)*\n$'
  steps=()
  if [ ! -f "$1/steps" ]; then
    why="the archive has no steps"
    return 1
  fi
  # It reads to the end of the file, which is no error here.
  { IFS= read -r -d '' text <"$1/steps"; } 2>/dev/null
  if [[ ! $text =~ $form ]]; then
    why="the archive's steps are not one line of names"
    return 1
  fi
  for name in $text; do
    if [[ " ${known_steps[*]} " != *" $name "* ]]; then
      why="the step '$name' is not one this host knows"
      return 1
    fi
    if [[ $asked == *" $name "* ]]; then
      why="the step '$name' is named twice"
      return 1
    fi
    asked+="$name "
  done
  for name in "${known_steps[@]}"; do
    if [[ $asked == *" $name "* ]]; then steps+=("$name"); fi
  done
}

# Whether the run has the step $1.
has_step() { [[ " ${steps[*]} " == *" $1 "* ]]; }

# ---- start: the follower ----

# The folder `start` still has to remove. It is empty from the moment a unit may have it.
owned=""

say() { printf 'agentspace-setup: %s\n' "$1" || exit 1; }
refuse() {
  say "failed unpack 0 $1"
  exit 1
}
end_start() {
  if [ -n "$owned" ]; then remove_folder "$owned"; fi
}

# Whether the unit runs: 0 when it does, 1 when it does not, 2 when systemd did not say.
under_way() {
  local now
  now=$(systemctl show --property=ActiveState --value "$unit" 2>/dev/null) || now=""
  case $now in
    active | activating | reloading | refreshing | deactivating) return 0 ;;
    inactive | failed) return 1 ;;
    *) return 2 ;;
  esac
}

# Opens the run's two files, which stay this run's own, whatever a later run makes under their names.
open_run() { { exec 3<"$state/events" 4<"$state/output"; } 2>/dev/null; }

# Copies the run's lines to stdout and its output to stderr until its last line, and exits by that line.
# Each pass asks whether the run is under way before it reads, so a run that has ended is read once more.
# The output is copied before each line, so what a step printed comes ahead of that step's last line.
follow() {
  local line part="" ended unsaid=0
  while :; do
    ended=no
    if [ ! "$state/events" -ef /dev/fd/3 ]; then
      ended=yes
    else
      under_way
      case $? in
        0) unsaid=0 ;;
        1) ended=yes ;;
        *) unsaid=$((unsaid + 1)) ;;
      esac
      if [ "$unsaid" -ge 20 ]; then ended=yes; fi
    fi
    cat <&4 >&2
    # A line with no line feed yet is kept, and passed on only when the rest of it is there.
    while line="" && IFS= read -r line <&3; do
      line=$part$line
      part=""
      cat <&4 >&2
      say "$line"
      case $line in
        "finished "*) exit 0 ;;
        "failed "*) exit 1 ;;
      esac
    done
    part=$part$line
    if [ "$ended" = yes ]; then
      say lost
      exit 4
    fi
    sleep 0.5
  done
}

# Starts the unit for <folder>, whose archive is <archive>, with the lock held and no run under way.
# Returns 0 when it runs, and 1 when the unit of a run that has just ended is still there.
begin() {
  local folder=$1 archive=$2 other number said rc=0 now
  for other in "${folder%/*}"/.agentspace-setup.*; do
    if [ "$other" != "$folder" ] && is_folder "$other" && is_old "$other"; then remove_folder "$other"; fi
  done
  if ! { rm -f -- "$state/archive" "$state/events" "$state/output" && : >"$state/events" &&
    : >"$state/output" && printf '%s\n' "$archive" >"$state/archive"; } 2>/dev/null || ! open_run; then
    refuse "the set-up's files in /run/agentspace-setup could not be written"
  fi
  # The microseconds of the clock: digits, and new for each run, also after a restart.
  number=${EPOCHREALTIME//[!0-9]/}
  owned=""
  # What an ssh command has and a unit does not by default: SIGPIPE ends a program, and a program that
  # runs out of memory does not take the whole unit with it.
  said=$(systemd-run --quiet --collect --unit="$unit" --property=Type=exec \
    --property=IgnoreSIGPIPE=no --property=OOMPolicy=continue --property=RuntimeMaxSec="$run_limit" \
    --setenv=HOME="${HOME:-/root}" --setenv=PATH="$PATH" \
    /bin/bash "$folder/setup.sh" run "$folder" "$number" "$login" 2>&1 </dev/null 3<&- 4<&- 9>&-) || rc=$?
  if [ "$rc" -eq 0 ]; then return 0; fi
  under_way
  now=$?
  if [ "$now" -eq 0 ]; then return 0; fi
  # Only a unit that surely does not run leaves its folder to this script.
  if [ "$now" -eq 1 ]; then owned=$folder; fi
  case $said in
    *"already loaded"* | *"already exists"*) if [ "$now" -eq 1 ]; then return 1; fi ;;
  esac
  printf '%s\n' "$said" >&2
  # systemd starts nothing while the host shuts down, as it does for the patch run's restart. That is no
  # failure of the set-up's, and the run connects again.
  # shellcheck disable=SC2312  # is-system-running exits non-zero for every state but running: its word is asked.
  if [ "$(systemctl is-system-running 2>/dev/null)" = stopping ]; then
    say lost
    exit 4
  fi
  refuse "systemd-run exited $rc"
}

start() {
  local folder=$1 archive theirs last tries=0 waited=0 told=no
  is_folder "$folder" || usage
  owned=$folder
  trap end_start EXIT
  trap 'exit 1' HUP INT TERM PIPE
  umask 077
  archive=$(sha256sum <"$folder/manifest.json") || archive=""
  archive=${archive%% *}
  if [[ ! $archive =~ ^[0-9a-f]{64}$ ]]; then refuse "the archive's manifest could not be read"; fi
  read_steps "$folder" || refuse "$why"
  if disk_full; then refuse "disk-full 0"; fi
  if ! { mkdir -p -- "$state" && [ ! -L "$state" ] && chmod 0700 -- "$state" &&
    exec 9>"$state/lock"; } 2>/dev/null; then
    refuse "the folder /run/agentspace-setup could not be made"
  fi
  while :; do
    flock -w 120 9 || refuse "another connection holds the set-up's lock"
    under_way
    case $? in
      0)
        tries=0
        theirs=""
        { read -r theirs <"$state/archive"; } 2>/dev/null
        last=$(tail -n 1 -- "$state/events" 2>/dev/null) || last=""
        # A run that has said `failed` is over, though its unit may still be ending: it is waited for.
        if [ "$theirs" = "$archive" ] && [[ $last != "failed "* ]] && open_run; then
          flock -u 9
          remove_folder "$folder"
          owned=""
          follow
        fi
        if [ "$told" = no ]; then
          say waiting
          told=yes
        fi
        ;;
      1)
        if begin "$folder" "$archive"; then
          flock -u 9
          follow
        fi
        tries=$((tries + 1))
        ;;
      *) tries=$((tries + 1)) ;;
    esac
    flock -u 9
    if [ "$tries" -ge 30 ]; then refuse "systemd did not say that no other set-up is under way"; fi
    # Said again each 10 seconds, so that a wait whose connection has ended ends too.
    if [ $((waited % 10)) -eq 0 ]; then
      echo "setup.sh: Waiting for another set-up of this host to end" >&2 || exit 1
    fi
    waited=$((waited + 1))
    sleep 1
  done
}

# ---- run: inside the unit ----

folder=""
warnings_sent=0
warnings_unread=no
# The step under way, and when the run and that step were started.
step=""
run_from=0
step_from=0

# One line for the follower, in one write. A run that cannot say what it does ends, and is `lost`.
event() { printf '%s\n' "$1" >>"$state/events" || exit 1; }

# The run's last line. The folder goes first, so nothing is left to do once it is said.
last_event() {
  remove_folder "$folder"
  event "$1"
}

# A warning of a step's own: in the output, for a person who watches, and as a line of the run.
warned() {
  echo "setup.sh: warning: $1" >&2
  event "warning $1"
}

# Sends the warnings install.sh wrote that were not sent yet, each without the words it starts with.
send_warnings() {
  local all=() line n=0
  if [ ! -f "$warnings" ] || ! { mapfile -t all <"$warnings"; } 2>/dev/null; then
    if [ "$warnings_unread" = no ]; then
      warned "The install's warnings could not be read back from the host."
    fi
    warnings_unread=yes
    return 0
  fi
  for line in "${all[@]}"; do
    if [[ $line != "install.sh: warning: "* ]]; then continue; fi
    n=$((n + 1))
    if [ "$n" -le "$warnings_sent" ]; then continue; fi
    line=${line#install.sh: warning: }
    line=${line//[[:cntrl:]]/ }
    event "warning ${line:0:2000}"
  done
  warnings_sent=$n
}

# Prints a file's last value for the name $2, as pam_env reads it: up to the first #, with no blanks at
# its ends and no quotes around it.
value_of() {
  local line found=""
  while IFS= read -r line || [ -n "$line" ]; do
    line=${line%%#*}
    if [[ $line =~ ^[[:space:]]*(export[[:space:]]+)?"$2"=(.*)$ ]]; then
      found=${BASH_REMATCH[2]}
      found=${found%"${found##*[![:space:]]}"}
      if [[ $found =~ ^\"(.*)\"$ || $found =~ ^\'(.*)\'$ ]]; then found=${BASH_REMATCH[1]}; fi
    fi
  done <"$1"
  printf '%s' "$found"
}

# Sets as_login to the command that runs a program as an ssh command of the login user runs: the user's
# own environment and nothing of the unit's, umask 0002, in the home folder.
as_login=()
read_login() {
  local entry uid home="" shell="" path lang
  entry=$(getent passwd "$login") || entry=""
  IFS=: read -r _ _ uid _ _ home shell <<<"$entry"
  if [[ ! $uid =~ ^[1-9][0-9]*$ ]] || [ -z "$home" ]; then
    why="the login user's home could not be read"
    return 1
  fi
  path=$({ value_of "$environment" PATH; } 2>/dev/null)
  if [ -z "$path" ]; then
    why="/etc/environment gives no PATH"
    return 1
  fi
  lang=$({ value_of "$locale" LANG; } 2>/dev/null)
  as_login=(runuser -u "$login" -- env -i "HOME=$home" "USER=$login" "LOGNAME=$login"
    "SHELL=${shell:-/bin/bash}" "PATH=$path")
  if [ -n "$lang" ]; then as_login+=("LANG=$lang"); fi
  as_login+=(/bin/bash -c 'umask 0002 && cd && unset OLDPWD && exec "$@"' agentspace-setup)
}

step_install() { /bin/bash "$folder/system/install.sh" --no-swap; }

# This boot's patch run, by the platform row's own question (PATCH_QUESTION in
# crates/agentspace-platforms/src/lib.rs): the marker ends the wait; a failed run ends it unless systemd
# has a start of it waiting; all else is a run still to come. One that failed is started once more.
step_patch() {
  local from jobs said again=no
  from=$(uptime_seconds)
  while :; do
    if [ -e "$patched" ]; then return 0; fi
    if systemctl is-failed --quiet "$patch_unit"; then
      jobs=$(systemctl list-jobs --no-legend "$patch_unit")
      if ! grep -qw -e start -e restart <<<"$jobs"; then
        if [ "$again" = no ] && systemctl start --no-block "$patch_unit"; then
          again=yes
          sleep 1
          continue
        fi
        said=""
        { IFS= read -r said <"$patch_why"; } 2>/dev/null
        if [ -n "$said" ]; then
          said=${said//[[:cntrl:]]/ }
          warned "${said:0:2000}"
        fi
        event patch-failed
        return 0
      fi
    fi
    # shellcheck disable=SC2312  # uptime_seconds always prints a number.
    if [ $(($(uptime_seconds) - from)) -ge "$patch_limit" ]; then
      why="this boot's patch run did not finish within 30 minutes; see journalctl -u agentspace-patch"
      return 1
    fi
    sleep 1
  done
}

step_bootstrap() {
  local own=$folder/runtime rc=0
  read_login || return 1
  # ~/.config holds the board's token later, so it is the user's alone: uv would make it for all to read.
  # What an ssh session has under /run/user, fnm among others, goes to a folder that ends with the archive's.
  # Only the runtime folder belongs to the login. It can traverse the archive and read the bootstrap,
  # but cannot replace a verified script. The remaining files keep the unpacker's private modes.
  if [ -e "$own" ] || [ -L "$own" ] || ! install -d -m 0700 -o "$login" -- "$own" ||
    ! chmod 0644 -- "$folder/bootstrap.sh" || ! chmod 0711 -- "$folder"; then
    why="the bootstrap's runtime folder could not be prepared"
    return 1
  fi
  "${as_login[@]}" /bin/bash -c 'mkdir -m 0700 ~/.config 2>/dev/null || [ -d ~/.config ]' || rc=$?
  if [ "$rc" -ne 0 ]; then
    why="the login user's folders could not be made (exit code $rc)"
    return 1
  fi
  "${as_login[@]}" /usr/bin/env "XDG_RUNTIME_DIR=$own" /bin/bash "$folder/bootstrap.sh"
}

step_swap() {
  local rc=0
  # What the install could only warn of, such as a download that failed, is tried once more in a set-up, and not
  # in a `sync`, which a person runs again. Not on a host whose patch run failed, since the install would start
  # that a third time.
  if has_step bootstrap && [ "$warnings_sent" -gt 0 ] && [ -e "$patched" ]; then
    /bin/bash "$folder/system/install.sh" --no-swap || rc=$?
    warnings_sent=0
    if [ "$rc" -ne 0 ]; then warned "The install's second try ended with exit code $rc."; fi
  fi
  /bin/bash "$folder/system/install.sh" --swap-only
}

step_rules() {
  local rc=0 bytes free available
  read_login || return 1
  if [ -f "$folder/CLAUDE.md" ]; then
    # Check before opening a working file for truncation. The write MUST still follow an existing link.
    if ! bytes=$(stat -c %s -- "$folder/CLAUDE.md") || [[ ! $bytes =~ ^[0-9]+$ ]]; then
      why="the size of CLAUDE.md could not be read"
      return 1
    fi
    free=$(stat -f -c '%a %S' "${root:-/}" 2>/dev/null) || free=""
    if [[ $free =~ ^([0-9]+)\ ([1-9][0-9]*)$ ]]; then
      available=$((BASH_REMATCH[1] * BASH_REMATCH[2]))
      if ((available < bytes)); then
        why="disk-full $((available / 1048576))"
        return 1
      fi
    fi
    # Reserve the blocks before writing, even if another writer filled the disk since the check.
    # Opening once keeps a link's target and the reservation together. Trim the old tail only on success.
    # shellcheck disable=SC2016  # The login shell expands its own argument.
    "${as_login[@]}" /bin/bash -c '
      mkdir -p -- ~/.claude && exec 3<>~/.claude/CLAUDE.md || exit 1
      if [ "$1" -gt 0 ]; then fallocate --keep-size -l "$1" /proc/self/fd/3 || exit 1; fi
      cat >&3 && truncate -s "$1" /proc/self/fd/3
    ' agentspace-setup "$bytes" \
      <"$folder/CLAUDE.md" || rc=$?
    if [ "$rc" -ne 0 ]; then
      why="CLAUDE.md could not be copied to ~/.claude/CLAUDE.md (exit code $rc)"
      return 1
    fi
  fi
  "${as_login[@]}" "$codex_rules" 2>/dev/null || rc=$?
  # shellcheck disable=SC2088  # The ~ is in a message for a person.
  case $rc in
    0) ;;
    3) warned "~/.codex/AGENTS.md on the instance is not agentspace's, so it was left alone and Codex does not get the global rules there." ;;
    *) warned "Codex's rules on the instance could not be brought up to date; the set-up goes on without them." ;;
  esac
  # A bootstrap has brought Codex, so its settings are judged by starting it. The install before it could not.
  if has_step bootstrap; then
    /bin/bash "$folder/system/install.sh" --codex-only || warned "Codex's settings could not be checked."
  fi
  return 0
}

run_step() {
  local name=$1 from rc=0 seconds
  why=""
  from=$(uptime_seconds)
  step=$name
  step_from=$from
  event "step $name"
  echo "== The set-up's step $name"
  if disk_full; then
    last_event "failed $name 0 disk-full 0"
    exit 1
  fi
  "step_$name" || rc=$?
  seconds=$(($(uptime_seconds) - from))
  if [ "$rc" -ne 0 ]; then
    if disk_full; then why="disk-full 0"; fi
    last_event "failed $name $seconds ${why:-it ended with exit code $rc}"
    exit 1
  fi
  case $name in install | swap | rules) send_warnings ;; esac
  event "done $name $seconds"
}

# A run that is stopped says nothing, so the follower says `lost`, and the laptop starts another. One that
# systemd stops for its time has failed: another would hang where it did.
stopped() {
  local now
  now=$(uptime_seconds)
  if [ -n "$step" ] && [ $((now - run_from)) -ge $((run_limit - 5)) ]; then
    last_event "failed $step $((now - step_from)) it did not end before the set-up's limit of $((run_limit / 60)) minutes"
  fi
  exit 143
}

run() {
  local number=$2 from name
  folder=$1
  if ! is_folder "$folder" || [[ ! $number =~ ^[0-9]{1,20}$ ]]; then usage; fi
  trap 'remove_folder "$folder"' EXIT
  # A stop of the unit reaches the step's programs too.
  trap stopped HUP INT TERM
  umask 022
  cd / || exit 1
  exec </dev/null >>"$state/output" 2>&1 || exit 1
  from=$(uptime_seconds)
  run_from=$from
  event "begun $number"
  if ! read_steps "$folder"; then
    last_event "failed unpack 0 $why"
    exit 1
  fi
  for name in "${steps[@]}"; do run_step "$name"; done
  # shellcheck disable=SC2312  # uptime_seconds always prints a number.
  last_event "finished $(($(uptime_seconds) - from))"
}

main() {
  login=${!#}
  [[ $login =~ ^[a-z_][a-z0-9_-]*$ && $login != root ]] || usage
  case ${1:-} in
    start) if [ $# -eq 3 ]; then start "$2"; fi ;;
    run)
      if [ $# -eq 4 ]; then
        run "$2" "$3"
        exit 0
      fi
      ;;
  esac
  usage
}

# It never returns, so bash reads no more of this file, whose folder is gone by then.
main "$@"
