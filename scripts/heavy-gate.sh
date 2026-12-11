#!/usr/bin/env bash
# RFC 2119 keywords; the capitals are load-bearing.
#
# The host's heavy-run gate (D139 E5; architect.md, "Checking that it still works"), the Linux
# counterpart of scripts\heavy-gate.ps1. Every heavy run on agentspace's EC2 host (a suite or
# workspace build, a loaded run) MUST go through it, the architect's merge checks included.
#
#   scripts/heavy-gate.sh --out <folder> --name <nnn-what> [--slots 1|2] -- <command...>
#   scripts/heavy-gate.sh --hold-minutes <n> [--slots 1|2]
#
# - Three slots, each a lock file held with flock(1), in one folder outside any worktree:
#   $HEAVY_GATE_DIR, else $HOME/.agentspace-gate. A run takes --slots of them (1 by default; 2 for a
#   load window) and holds them until it ends. The tests MUST point HEAVY_GATE_DIR at a throwaway
#   folder and MUST NOT use the real one.
# - Fair: queue.lock is held only while a run takes its slots, so waiters take slots in turn, and a
#   run that needs two is not starved by runs that need one (v0.10-T02, as the PowerShell gate).
# - A slot whose holder died is free: flock releases with the process (SIGKILL included), so no
#   clean-up is needed. The gate process alone holds the lock descriptors. The command runs as its
#   child with every lock descriptor closed, so a command, or a process it leaves behind, never keeps
#   a slot alive. The cost: when the gate is killed with SIGKILL, which cannot be trapped, its slot
#   is free while its command may still run. SIGTERM, SIGINT and SIGHUP are forwarded to the
#   command, and the gate then ends normally, with the command's exit code.
# - A run writes <Out>/<Name>.start first, then the command's stdout and stderr to <Name>.out and
#   <Name>.err, and <Name>.exit last (through a rename, so a waiter never reads half of it):
#   `exit=<code>`, `end_utc=<ISO 8601>` and `end_local=<h:mm:ssam>`, the form scripts\live\wrap.ps1
#   writes. A waiter MUST wait on .exit, never on the command. A name that already has any of the
#   four files is refused, and nothing runs. The name MUST be nnn-what: three digits, then letters,
#   digits, dots, underscores or dashes. A name whose files are all gone is free again, and nothing
#   here reads a missing .start or .exit as a run (D147 E4): a waiter's loop MUST be bounded, and
#   at its bound MUST report the .exit as missing, and the .start too if it is gone, never a run
#   still going.
# - --hold-minutes holds the slots for that long, or until this process is stopped, and runs
#   nothing: for a run made elsewhere that MUST be counted. HEAVY_GATE_HOLD_UNIT_SECONDS (60 by
#   default) is the length of a "minute"; only the tests set it.
# - Each run MUST build in a folder of its own on the root filesystem, from its own `git archive`
#   extraction. The gate refuses an --out, and a CARGO_TARGET_DIR, under /tmp (a 1.9 GB tmpfs on the
#   host, where one debug build of the workspace's tests took 9.3 GB) or on any tmpfs, after
#   resolving symlinks and "..". It sets CARGO_PROFILE_DEV_DEBUG=0 and CARGO_PROFILE_TEST_DEBUG=0
#   for the command unless the caller has set them (an empty value counts as set).
# - A run MUST be proof of life for its host's lease (D156 T2; D153 F11): when `agentspace-touch` is
#   on PATH, the command runs as `agentspace-touch -- <command...>`, which stamps the proof file now
#   and every 5 minutes until the command ends, and exits with the command's exit code. When it is
#   not on PATH, the run goes on without it, and the gate writes one line, `Heavy-gate:
#   agentspace-touch is not on PATH; this run ran without proof stamps.`, as the first line of the
#   run's .err. A run MUST NOT fail for want of the program. A hold is not wrapped.
# - Prints one line when the slots are taken and one when they are freed, each with the local time
#   (h:mm:ssam, the system's zone, read when printed), and exits with the run's exit code, or 0 after
#   a hold. A usage error exits 2 with a message on stderr. A failure of the gate itself, such as a
#   gate folder that cannot be made, exits 125.

SLOTS_TOTAL=3
GATE_DIR=${HEAVY_GATE_DIR:-$HOME/.agentspace-gate}
HOLD_UNIT=${HEAVY_GATE_HOLD_UNIT_SECONDS:-60}

HELD_SLOTS=()
HELD_FDS=()
QUEUE_FD=''
CHILD=''
BASE=''

usage_error() {
  printf 'Heavy-gate: %s\n' "$1" >&2
  printf 'Usage: heavy-gate.sh --out <folder> --name <nnn-what> [--slots 1|2] -- <command...>\n' >&2
  printf '       heavy-gate.sh --hold-minutes <n> [--slots 1|2]\n' >&2
  exit 2
}

gate_time() { date '+%-I:%M:%S%P'; }

# True when the path, once resolved, is under /tmp or on a tmpfs.
under_tmp() {
  local p t probe
  p=$(realpath -m -- "$1") || return 0
  for t in /tmp "$(realpath -m /tmp)"; do
    case "$p" in "$t" | "$t"/*) return 0 ;; esac
  done
  probe=$p
  while [ ! -e "$probe" ]; do probe=$(dirname -- "$probe"); done
  [ "$(stat -f -c %T -- "$probe" 2>/dev/null)" = tmpfs ]
}

# Closes every lock descriptor; the command's subshell runs it before exec.
close_held_fds() {
  local fd
  for fd in "${HELD_FDS[@]}"; do eval "exec ${fd}>&-"; done
  if [ -n "$QUEUE_FD" ]; then eval "exec ${QUEUE_FD}>&-"; fi
}

# Takes slot $1 when it is free. The descriptor is this process's own open file description, so the
# lock is the process's, and it goes with the process.
try_slot() {
  local i=$1 fd
  # A slot file that cannot be opened is a broken gate, not a busy slot: waiting on it could wait
  # forever, so the gate fails instead. The group's redirection keeps bash's own message, which
  # names the path, out of the output.
  if ! { exec {fd}>>"$GATE_DIR/slot-$i.lock"; } 2>/dev/null; then
    echo "Heavy-gate: slot $i's lock file cannot be opened." >&2
    exit 125
  fi
  if flock -n -x "$fd"; then
    HELD_SLOTS+=("$i")
    HELD_FDS+=("$fd")
    return 0
  fi
  eval "exec ${fd}>&-"
  return 1
}

slot_held() {
  local s
  for s in "${HELD_SLOTS[@]}"; do [ "$s" = "$1" ] && return 0; done
  return 1
}

acquire_slots() {
  local want=$1 i
  exec {QUEUE_FD}>>"$GATE_DIR/queue.lock" || exit 125
  flock -x "$QUEUE_FD"
  while [ "${#HELD_SLOTS[@]}" -lt "$want" ]; do
    for ((i = 1; i <= SLOTS_TOTAL; i++)); do
      slot_held "$i" && continue
      try_slot "$i" || continue
      [ "${#HELD_SLOTS[@]}" -eq "$want" ] && break
    done
    [ "${#HELD_SLOTS[@]}" -lt "$want" ] && sleep 0.2
  done
  eval "exec ${QUEUE_FD}>&-"
  QUEUE_FD=''
}

release_slots() {
  local fd
  for fd in "${HELD_FDS[@]}"; do eval "exec ${fd}>&-"; done
  HELD_FDS=()
}

# shellcheck disable=SC2329  # Invoked by the trap in run_child.
on_signal() {
  if [ -n "$CHILD" ]; then kill -TERM "$CHILD" 2>/dev/null; fi
}

# Runs one command as a child with the lock descriptors closed; its exit code is left in RC.
RC=0
WRAP=0
run_child() {
  local out=$1 err=$2
  shift 2
  (
    close_held_fds
    if [ "$WRAP" = 1 ]; then
      if command -v agentspace-touch >/dev/null 2>&1; then
        exec agentspace-touch -- "$@"
      fi
      echo 'Heavy-gate: agentspace-touch is not on PATH; this run ran without proof stamps.' >&2
    fi
    exec "$@"
  ) </dev/null >"$out" 2>"$err" &
  CHILD=$!
  trap on_signal TERM INT HUP
  while :; do
    wait "$CHILD"
    RC=$?
    kill -0 "$CHILD" 2>/dev/null || break
  done
  trap - TERM INT HUP
}

# Main.
OUT=''
NAME=''
SLOTS=1
HOLD=''
while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) [ "$#" -ge 2 ] || usage_error '--out needs a folder.'; OUT=$2; shift 2 ;;
    --name) [ "$#" -ge 2 ] || usage_error '--name needs a name.'; NAME=$2; shift 2 ;;
    --slots) [ "$#" -ge 2 ] || usage_error '--slots needs 1 or 2.'; SLOTS=$2; shift 2 ;;
    --hold-minutes) [ "$#" -ge 2 ] || usage_error '--hold-minutes needs a number.'; HOLD=$2; shift 2 ;;
    --) shift; break ;;
    *) usage_error "Unknown argument: $1" ;;
  esac
done

case "$SLOTS" in 1 | 2) ;; *) usage_error '--slots MUST be 1 or 2.' ;; esac
case "$HOLD_UNIT" in '' | *[!0-9]* | 0) usage_error 'HEAVY_GATE_HOLD_UNIT_SECONDS MUST be a positive whole number.' ;; esac

if [ -n "$HOLD" ]; then
  case "$HOLD" in '' | *[!0-9]*) usage_error '--hold-minutes MUST be a whole number from 1 to 240.' ;; esac
  { [ "$HOLD" -ge 1 ] && [ "$HOLD" -le 240 ]; } || usage_error '--hold-minutes MUST be from 1 to 240.'
  { [ -z "$OUT" ] && [ -z "$NAME" ] && [ "$#" -eq 0 ]; } || usage_error 'A hold takes no --out, --name or command.'
else
  [ -n "$OUT" ] && [ -n "$NAME" ] && [ "$#" -gt 0 ] ||
    usage_error 'Give --out, --name and a command after -- for a run, or --hold-minutes for a hold.'
  [[ "$NAME" =~ ^[0-9]{3}[A-Za-z0-9._-]*$ ]] ||
    usage_error 'The name MUST start with three digits, then letters, digits, dots, underscores or dashes.'
  if under_tmp "$OUT"; then
    usage_error 'The --out folder MUST NOT be under /tmp or on a tmpfs; use a folder on the root filesystem.'
  fi
  BASE="$(realpath -m -- "$OUT")/$NAME"
  for suffix in .start .out .err .exit; do
    [ -e "$BASE$suffix" ] && usage_error "Name $NAME already has a $suffix file; pick another name."
  done
fi
if [ -n "${CARGO_TARGET_DIR:-}" ] && under_tmp "$CARGO_TARGET_DIR"; then
  usage_error 'CARGO_TARGET_DIR MUST NOT be under /tmp or on a tmpfs; use a folder on the root filesystem.'
fi

{ mkdir -p -- "$GATE_DIR" && chmod 700 -- "$GATE_DIR"; } || { echo 'Heavy-gate: the gate folder cannot be made.' >&2; exit 125; }
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG-0}"
export CARGO_PROFILE_TEST_DEBUG="${CARGO_PROFILE_TEST_DEBUG-0}"

acquire_slots "$SLOTS"
if [ "$SLOTS" -eq 1 ]; then slot_word=slot; else slot_word=slots; fi
if [ -n "$HOLD" ]; then label="hold of $HOLD minutes"; else label=$NAME; fi
printf 'Heavy-gate: %s %s taken for %s at %s.\n' "$SLOTS" "$slot_word" "$label" "$(gate_time)"

if [ -n "$HOLD" ]; then
  run_child /dev/null /dev/null sleep "$((HOLD * HOLD_UNIT))"
  RC=0
else
  if ! mkdir -p -- "$(dirname -- "$BASE")"; then
    release_slots
    printf 'Heavy-gate: %s %s freed at %s.\n' "$SLOTS" "$slot_word" "$(gate_time)"
    echo 'Heavy-gate: the --out folder cannot be made.' >&2
    exit 125
  fi
  if ! (
    set -C
    printf 'start_utc=%s\nstart_local=%s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$(gate_time)" >"$BASE.start"
  ) 2>/dev/null; then
    release_slots
    printf 'Heavy-gate: %s %s freed at %s.\n' "$SLOTS" "$slot_word" "$(gate_time)"
    if [ -e "$BASE.start" ]; then
      usage_error "Name $NAME already has a .start file; pick another name."
    fi
    echo 'Heavy-gate: the .start file cannot be written.' >&2
    exit 125
  fi
  WRAP=1
  run_child "$BASE.out" "$BASE.err" "$@"
  WRAP=0
  printf 'exit=%s\nend_utc=%s\nend_local=%s\n' "$RC" "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$(gate_time)" >"$BASE.exit.tmp"
  mv -f -- "$BASE.exit.tmp" "$BASE.exit"
fi

release_slots
printf 'Heavy-gate: %s %s freed at %s.\n' "$SLOTS" "$slot_word" "$(gate_time)"
exit "$RC"
