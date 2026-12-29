#!/usr/bin/env bash
# shellcheck disable=SC2312  # A case compares what a substitution gives, so a command that fails there fails the case.
# RFC 2119 keywords; the capitals are load-bearing.
#
# Tests scripts/heavy-gate.sh (D139 E5; #0358). Self-contained: every case uses a gate folder and an
# --out folder of its own under one throwaway folder, made on the root filesystem. The real gate
# folder MUST NOT be used, and this script never sets or reads it: HEAVY_GATE_DIR is always a
# throwaway one.
#
#   scripts/test-heavy-gate.sh
#
# - HEAVY_GATE_SCRIPT names the script under test (default: heavy-gate.sh beside this file), so a
#   planted copy can be run against the same cases.
# - HEAVY_GATE_OLD_SCRIPT, when set, names a real older copy of the gate, with three slots whatever
#   the size, for case 15 (an executable file). Without it, case 15 uses a short stand-in that
#   follows the older copy's lock protocol.
# - Every case names the host's size with HEAVY_GATE_TEST_CORES and HEAVY_GATE_TEST_MEM_KIB (an `m`
#   host, three slots, unless it chooses another), so the cases pass on any host. Case 16 alone
#   reads the real size.
# - HEAVY_GATE_TEST_ROOT is the folder the throwaway folder is made in (default
#   $HOME/.agentspace-gate-tests). It MUST NOT be under /tmp, a 1.9 GB tmpfs on the host. Its disk MUST have the
#   5 GiB free that the gate asks for at each run (MIN_FREE_KIB there): with less, this script says so and ends with 2
#   before any case.
# - Each case prints PASS or FAIL with a one-line reason; the exit code is nonzero when any fails.
# - The gate runs each command under `agentspace-touch --` when that is on PATH (D156 T2). Every case
#   puts a stand-in first on PATH, a script that records its arguments in $TOUCH_RECORD and runs the
#   command, and never uses the real program or its proof file. Case 8 shows the stand-in is used
#   and its exit code kept; case 9 runs with no agentspace-touch on PATH.
# - Timing cases wait on marker files, with sleeps of about a second, never on tight timing.
# - Every case's runs are released and ended before the next case starts, whether it passed or not.
#   Only this script's own background jobs, and the commands they ran, are ever signalled.

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
GATE=$(realpath -- "${HEAVY_GATE_SCRIPT:-$HERE/heavy-gate.sh}")
TEST_ROOT=${HEAVY_GATE_TEST_ROOT:-$HOME/.agentspace-gate-tests}
case "$(realpath -m -- "$TEST_ROOT")" in
  /tmp | /tmp/*)
    echo 'Test root MUST NOT be under /tmp.' >&2; exit 2
    ;;
esac
mkdir -p -- "$TEST_ROOT" || exit 2
FREE_KIB=$(df --output=avail -k -- "$TEST_ROOT" | tail -n 1 | tr -d ' ')
if ! [[ "$FREE_KIB" =~ ^[0-9]+$ ]]; then
  printf 'The free space on the disk of %s cannot be read, so no case was run.\n' "$TEST_ROOT" >&2
  exit 2
fi
if [ "$FREE_KIB" -lt $((5 * 1048576)) ]; then
  printf 'The disk of %s has %s MiB free, and the gate asks for 5120, so no case was run. HEAVY_GATE_TEST_ROOT names a folder on another disk.\n' \
    "$TEST_ROOT" "$((FREE_KIB / 1024))" >&2
  exit 2
fi
ROOT=$(mktemp -d -p "$TEST_ROOT" gate-test.XXXXXX) || exit 2
STANDIN_DIR=$ROOT/standin-bin
mkdir -p -- "$STANDIN_DIR"
cat >"$STANDIN_DIR/agentspace-touch" <<'STANDIN'
#!/usr/bin/env bash
# The test's stand-in: records its arguments, one per line, then runs the command it was given.
[ -n "${TOUCH_RECORD:-}" ] && printf '%s\n' "$@" >"$TOUCH_RECORD"
[ "$1" = -- ] || exit 2
shift
exec "$@"
STANDIN
chmod 755 "$STANDIN_DIR/agentspace-touch"
PATH="$STANDIN_DIR:$PATH"
unset HEAVY_GATE_DIR CARGO_TARGET_DIR CARGO_PROFILE_DEV_DEBUG CARGO_PROFILE_TEST_DEBUG HEAVY_GATE_HOLD_UNIT_SECONDS
unset HEAVY_GATE_TEST_CORES HEAVY_GATE_TEST_MEM_KIB

LABELS=()
FAILED=0
PASSED=0

# The background jobs of this shell that have not ended, a stopped one included.
live_jobs() {
  jobs -pr
  jobs -ps
}

# Ends every job still running. All are stopped first, so that no waiting gate takes the slot of one
# killed before it. Then the commands still running: each removes its pid file when it ends by
# itself, so a file left names a command that a killed gate orphaned.
kill_left() {
  local p live
  live=$(live_jobs)
  for p in $live; do kill -STOP "$p" 2>/dev/null; done
  for p in $live; do kill -KILL "$p" 2>/dev/null; done
  { wait; } 2>/dev/null
  for p in "$ROOT"/*/mark/*.cmdpid; do
    [ -e "$p" ] && kill -KILL "$(cat -- "$p")" 2>/dev/null
    rm -f -- "$p"
  done
}

cleanup() {
  kill_left
  rm -rf -- "$ROOT"
}
trap cleanup EXIT

# Releases every run of the case, waits up to 30 seconds for all of them and their commands to end,
# and kills what is left.
drain() {
  local l p n=300
  for l in "${LABELS[@]}"; do touch "$CASE_DIR/mark/$l.release"; done
  for p in $(live_jobs); do kill -CONT "$p" 2>/dev/null; done
  while [ -n "$(live_jobs)$(compgen -G "$ROOT/*/mark/*.cmdpid")" ] && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  kill_left
  LABELS=()
}

pass() {
  PASSED=$((PASSED + 1))
  printf 'PASS %s: %s\n' "$1" "$2"
}
fail() {
  FAILED=$((FAILED + 1))
  printf 'FAIL %s: %s\n' "$1" "$2"
}

# Waits up to $2 seconds for file $1 to exist.
wait_for() {
  local f=$1 n=$(($2 * 10))
  while [ ! -e "$f" ] && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  [ -e "$f" ]
}

# Waits up to $2 seconds for process $1 to end.
wait_gone() {
  local n=$(($2 * 10))
  while kill -0 "$1" 2>/dev/null && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  ! kill -0 "$1" 2>/dev/null
}

# Sets the host's size for the runs that follow: cores, then MemTotal in KiB.
size() {
  export HEAVY_GATE_TEST_CORES=$1 HEAVY_GATE_TEST_MEM_KIB=$2
}

# A case of its own: drains what the one before left, makes its folders, and takes an `m` host.
new_case() {
  [ -z "${CASE_DIR:-}" ] || drain
  CASE_DIR=$ROOT/$1
  mkdir -p -- "$CASE_DIR/out" "$CASE_DIR/mark"
  export HEAVY_GATE_DIR=$CASE_DIR/gate
  size 4 16008508
}

# A foreground run of the gate that cannot hang the tests: 124 when it did not end in 30 seconds.
gate_now() {
  timeout -k 5 30 "$GATE" "$@"
}

# True when slot $1's lock is held by another process. The probe takes a free one only for an
# instant, and a waiting gate tries again.
slot_locked() {
  [ -e "$HEAVY_GATE_DIR/slot-$1.lock" ] && ! flock -n -x "$HEAVY_GATE_DIR/slot-$1.lock" true
}

# Starts a gate run in the background whose command writes mark/<label>.started (with its pid in
# <label>.cmdpid), then waits for mark/<label>.release when $3 is "hold", and ends. Its pid is in
# LAST_PID. $1 is the label, $2 the slots (1, 2 or alone). RUN_GATE, when set, is the gate to run. The
# command writes mark/<label>.ended and removes its .cmdpid as it ends.
start_run() {
  local label=$1 slots=$2 mode=$3 secs=${4:-0}
  local m=$CASE_DIR/mark
  local -a how=(--slots "$slots")
  [ "$slots" != alone ] || how=(--alone)
  LABELS+=("$label")
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  "${RUN_GATE:-$GATE}" --out "$CASE_DIR/out" --name "${label}-run" "${how[@]}" -- bash -c '
    m=$1 label=$2 mode=$3 secs=$4
    echo $$ > "$m/$label.cmdpid"
    date +%s.%N > "$m/$label.started"
    if [ "$mode" = hold ]; then
      while [ ! -e "$m/$label.release" ]; do sleep 0.1; done
    else
      sleep "$secs"
    fi
    date +%s.%N > "$m/$label.ended"
    rm -f "$m/$label.cmdpid"
  ' _ "$m" "$label" "$mode" "$secs" >"$CASE_DIR/$label.gate.out" 2>&1 &
  LAST_PID=$!
}

case1() {
  local c='Case 1' i
  new_case case1
  local m=$CASE_DIR/mark
  for i in 101 102 103; do start_run "$i" 1 hold; done
  for i in 101 102 103; do
    wait_for "$m/$i.started" 15 || {
      fail "$c" "Run $i did not start while fewer than three slots were taken."
      return
    }
  done
  start_run 104 1 hold
  local fourth=$LAST_PID
  sleep 2
  if [ -e "$m/104.started" ]; then
    fail "$c" 'A fourth run started while three runs held the slots.'
    touch "$m"/10{1,2,3,4}.release
    return
  fi
  touch "$m/101.release"
  if wait_for "$m/104.started" 15; then
    pass "$c" 'Three runs held the three slots at once, and the fourth started only after one ended.'
  else
    fail "$c" 'The fourth run did not start after a slot was freed.'
  fi
  touch "$m"/10{1,2,3,4}.release
  wait "$fourth" 2>/dev/null
}

case2() {
  local c='Case 2' i
  new_case case2
  local m=$CASE_DIR/mark
  for i in 201 202 203; do start_run "$i" 1 hold; done
  for i in 201 202 203; do
    wait_for "$m/$i.started" 15 || {
      fail "$c" "Holder $i did not start."
      return
    }
  done
  start_run 210 2 run 1
  local w=$LAST_PID
  sleep 1
  local streamers=()
  for i in 221 222 223 224; do
    start_run "$i" 1 run 1
    streamers+=("$LAST_PID")
    sleep 0.3
  done
  sleep 1
  touch "$m/201.release" "$m/202.release"
  if ! wait_for "$m/210.started" 20; then
    fail "$c" 'The run of two slots never started.'
    touch "$m/203.release"
    return
  fi
  touch "$m/203.release"
  wait "$w" "${streamers[@]}" 2>/dev/null
  local wt first='' late=''
  wt=$(cat "$m/210.started")
  for i in 221 222 223 224; do
    if [ ! -e "$m/$i.started" ]; then
      late="$late $i(never)"; continue
    fi
    if awk -v a="$(cat "$m/$i.started")" -v b="$wt" 'BEGIN { exit !(a < b) }'; then first="$first $i"; fi
  done
  if [ -n "$late" ]; then
    fail "$c" "A run of one never started:$late."
  elif [ -n "$first" ]; then
    fail "$c" "Runs of one started before the run of two:$first."
  else
    pass "$c" 'The run of two slots started before four later runs of one slot, and all of them ran.'
  fi
}

case3() {
  local c='Case 3' i
  new_case case3
  local m=$CASE_DIR/mark
  start_run 301 1 hold
  local victim=$LAST_PID
  for i in 302 303; do start_run "$i" 1 hold; done
  for i in 301 302 303; do
    wait_for "$m/$i.started" 15 || {
      fail "$c" "Holder $i did not start."
      return
    }
  done
  start_run 304 1 hold
  sleep 1.5
  if [ -e "$m/304.started" ]; then
    fail "$c" 'A fourth run started before any holder died.'
    touch "$m"/30{1,2,3,4}.release
    return
  fi
  kill -KILL "$victim"
  { wait "$victim"; } 2>/dev/null
  if wait_for "$m/304.started" 15; then
    pass "$c" 'The slot of a gate killed with SIGKILL was taken by the waiting run, with no clean-up.'
  else
    fail "$c" 'The waiting run did not start after a holder was killed with SIGKILL.'
  fi
  touch "$m"/30{1,2,3,4}.release
}

case4() {
  local c='Case 4' o
  new_case case4
  o=$CASE_DIR/out
  "$GATE" --out "$o" --name 401-form -- bash -c "
    [ -e '$o/401-form.start' ] && echo start-present || echo start-missing
    [ -e '$o/401-form.exit' ] && echo exit-present || echo exit-absent
    echo to-err >&2" >"$CASE_DIR/gate.out" 2>&1
  local rc=$? why=''
  [ "$rc" -eq 0 ] || why="$why exit code $rc;"
  [ "$(cat "$o/401-form.out" 2>/dev/null)" = $'start-present\nexit-absent' ] || why="$why .out is not what the command wrote, or .start or .exit was out of order;"
  [ "$(cat "$o/401-form.err" 2>/dev/null)" = to-err ] || why="$why .err is not the command's stderr;"
  grep -Eq '^start_utc=[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$' "$o/401-form.start" 2>/dev/null || why="$why .start has no ISO 8601 start_utc;"
  grep -Eq '^start_local=[0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)$' "$o/401-form.start" 2>/dev/null || why="$why .start has no h:mm:ssam start_local;"
  local lines
  lines=$(wc -l <"$o/401-form.exit" 2>/dev/null)
  [ "$lines" = 3 ] || why="$why .exit has $lines lines, not 3;"
  [ "$(sed -n 1p "$o/401-form.exit" 2>/dev/null)" = exit=0 ] || why="$why line 1 of .exit is not exit=0;"
  sed -n 2p "$o/401-form.exit" 2>/dev/null | grep -Eq '^end_utc=[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$' || why="$why line 2 of .exit is not end_utc= ISO 8601;"
  sed -n 3p "$o/401-form.exit" 2>/dev/null | grep -Eq '^end_local=[0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)$' || why="$why line 3 of .exit is not end_local= h:mm:ssam;"
  [ ! "$o/401-form.exit" -ot "$o/401-form.out" ] && [ ! "$o/401-form.exit" -ot "$o/401-form.err" ] || why="$why .exit is older than .out or .err;"
  grep -Eq '^Heavy-gate: 1 slot taken for 401-form at [0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)\.$' "$CASE_DIR/gate.out" || why="$why the taken line is missing or malformed;"
  grep -Eq '^Heavy-gate: 1 slot freed at [0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)\.$' "$CASE_DIR/gate.out" || why="$why the freed line is missing or malformed;"
  if [ -z "$why" ]; then
    pass "$c" 'The .start, .out, .err and .exit files have the wrapper form, .exit last, and both lines carry h:mm:ssam.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case5() {
  local c='Case 5' o why='' rc
  new_case case5
  o=$CASE_DIR/out
  local m=$CASE_DIR/mark
  "$GATE" --out "$o" --name 501-dup -- bash -c "echo first > '$m/first'" >/dev/null 2>&1
  "$GATE" --out "$o" --name 501-dup -- bash -c "echo second > '$m/second'" >/dev/null 2>"$CASE_DIR/dup.err"
  rc=$?
  [ "$rc" -eq 2 ] || why="$why a used name exited $rc, not 2;"
  [ -s "$CASE_DIR/dup.err" ] || why="$why a used name gave no message;"
  [ ! -e "$m/second" ] || why="$why a used name still ran its command;"
  { [ -f "$o/501-dup.out" ] && [ ! -s "$o/501-dup.out" ]; } || why="$why a used name changed .out;"
  # A name with only an .exit file is used too.
  : >"$o/502-partial.exit"
  "$GATE" --out "$o" --name 502-partial -- bash -c "echo x > '$m/partial'" >/dev/null 2>&1
  rc=$?
  { [ "$rc" -eq 2 ] && [ ! -e "$m/partial" ]; } || why="$why a name with only .exit was not refused (exit $rc);"
  local t
  for t in "/tmp/heavy-gate-test-$$/out" "/tmp/../tmp/heavy-gate-test-$$/out" "$CASE_DIR/tmplink/out"; do
    [ "$t" = "$CASE_DIR/tmplink/out" ] && ln -s /tmp "$CASE_DIR/tmplink"
    "$GATE" --out "$t" --name 503-tmp -- bash -c "echo x > '$m/tmp'" >/dev/null 2>"$CASE_DIR/tmp.err"
    rc=$?
    { [ "$rc" -eq 2 ] && [ ! -e "$m/tmp" ] && [ -s "$CASE_DIR/tmp.err" ]; } || why="$why --out $(basename "$(dirname "$t")")/.. under /tmp was not refused (exit $rc);"
  done
  [ ! -e "/tmp/heavy-gate-test-$$" ] || why="$why a folder was made under /tmp;"
  for t in /tmp/heavy-gate-target "/tmp/../tmp/heavy-gate-target" "$CASE_DIR/tmplink/target"; do
    CARGO_TARGET_DIR=$t "$GATE" --out "$o" --name "504-$RANDOM" -- bash -c "echo x > '$m/target'" >/dev/null 2>"$CASE_DIR/target.err"
    rc=$?
    { [ "$rc" -eq 2 ] && [ ! -e "$m/target" ] && [ -s "$CASE_DIR/target.err" ]; } || why="$why a CARGO_TARGET_DIR under /tmp was not refused (exit $rc);"
  done
  CARGO_TARGET_DIR=$CASE_DIR/target "$GATE" --out "$o" --name 505-ok -- bash -c 'exit 0' >/dev/null 2>&1 ||
    why="$why a CARGO_TARGET_DIR on the root filesystem was refused;"
  if [ -z "$why" ]; then
    pass "$c" 'A used name, an --out under /tmp (also through .. and a symlink) and a CARGO_TARGET_DIR under /tmp were refused, nothing ran.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case6() {
  local c='Case 6' o why='' rc
  new_case case6
  o=$CASE_DIR/out
  "$GATE" --out "$o" --name 601-seven -- bash -c 'exit 7' >/dev/null 2>&1
  rc=$?
  [ "$rc" -eq 7 ] || why="$why the exit code was $rc, not 7;"
  [ "$(sed -n 1p "$o/601-seven.exit")" = exit=7 ] || why="$why .exit did not say exit=7;"
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  "$GATE" --out "$o" --name 602-env -- bash -c 'echo "$CARGO_PROFILE_DEV_DEBUG $CARGO_PROFILE_TEST_DEBUG"' >/dev/null 2>&1
  [ "$(cat "$o/602-env.out")" = '0 0' ] || why="$why the debug defaults were '$(cat "$o/602-env.out")', not '0 0';"
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  CARGO_PROFILE_DEV_DEBUG=1 CARGO_PROFILE_TEST_DEBUG=2 "$GATE" --out "$o" --name 603-env -- bash -c 'echo "$CARGO_PROFILE_DEV_DEBUG $CARGO_PROFILE_TEST_DEBUG"' >/dev/null 2>&1
  [ "$(cat "$o/603-env.out")" = '1 2' ] || why="$why the caller's debug values were not kept ('$(cat "$o/603-env.out")');"
  # A hold exits 0 after its time, and holds its slots meanwhile.
  local t0 t1
  t0=$(date +%s)
  HEAVY_GATE_HOLD_UNIT_SECONDS=2 "$GATE" --hold-minutes 2 --slots 2 >"$CASE_DIR/hold.out" 2>&1
  rc=$?
  t1=$(date +%s)
  [ "$rc" -eq 0 ] || why="$why a hold exited $rc, not 0;"
  [ $((t1 - t0)) -ge 3 ] || why="$why a hold of 2 units of 2 seconds ended after $((t1 - t0)) seconds;"
  grep -Eq '^Heavy-gate: 2 slots taken for hold of 2 minutes at [0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)\.$' "$CASE_DIR/hold.out" || why="$why the hold's taken line is malformed;"
  grep -Eq '^Heavy-gate: 2 slots freed at [0-9]{1,2}:[0-9]{2}:[0-9]{2}(am|pm)\.$' "$CASE_DIR/hold.out" || why="$why the hold's freed line is malformed;"
  HEAVY_GATE_HOLD_UNIT_SECONDS=4 "$GATE" --hold-minutes 1 --slots 2 >/dev/null 2>&1 &
  local h=$!
  sleep 1
  local h0 h1
  h0=$(date +%s.%N)
  "$GATE" --out "$o" --name 604-after-hold --slots 2 -- bash -c 'date +%s.%N' >/dev/null 2>&1
  h1=$(cat "$o/604-after-hold.out")
  wait "$h" 2>/dev/null
  awk -v a="$h1" -v b="$h0" 'BEGIN { exit !(a - b >= 1.5) }' || why="$why a run of two slots was not held back by a hold of two slots;"
  if [ -z "$why" ]; then
    pass "$c" 'The exit code passed through, a hold exited 0 and held its slots, and the debug defaults were set unless the caller set them.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case7() {
  local c='Case 7' why='' rc
  new_case case7
  local o=$CASE_DIR/out a
  # A wrong gate that accepts a hold here ends it at once.
  local -x HEAVY_GATE_HOLD_UNIT_SECONDS=1
  local -a bad=(
    ''
    '--bogus'
    '--out x'
    '--out x --name 701-a'
    '--out x --name 701-a --slots 3 -- true'
    '--out x --name 701-a --slots 0 -- true'
    '--alone'
    '--alone --slots 1'
    '--alone --slots 1 --out x --name 701-a -- true'
    '--out x --name 701-a --slots 2 --alone -- true'
    '--alone --slots 3 --out x --name 701-a -- true'
    '--alone --slots 1 --hold-minutes 1'
    '--out x --name bad -- true'
    '--out x --name 7-a -- true'
    '--hold-minutes 0'
    '--hold-minutes abc'
    '--hold-minutes 241'
    '--hold-minutes 1 --out x --name 701-a -- true'
    '--hold-minutes 1 -- true'
  )
  for a in "${bad[@]}"; do
    # shellcheck disable=SC2086  # Each entry is a list of arguments, split into words on purpose.
    (cd "$CASE_DIR" && gate_now $a >/dev/null 2>"$CASE_DIR/usage.err")
    rc=$?
    { [ "$rc" -eq 2 ] && [ -s "$CASE_DIR/usage.err" ]; } || why="$why '$a' exited $rc;"
  done
  [ ! -e "$CASE_DIR/x" ] || why="$why a usage error made a folder;"
  [ -z "$(ls "$o")" ] || why="$why a usage error left files;"
  if [ -z "$why" ]; then
    pass "$c" 'Every usage error exited 2 with a message on stderr, and none made a file.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case8() {
  local c='Case 8' o why='' rc code
  new_case case8
  o=$CASE_DIR/out
  for code in 0 7; do
    export TOUCH_RECORD=$CASE_DIR/record-$code
    "$GATE" --out "$o" --name "80$code-wrapped" -- bash -c "echo to-out; echo to-err >&2; exit $code" >"$CASE_DIR/gate-$code.out" 2>&1
    rc=$?
    [ "$rc" -eq "$code" ] || why="$why exit code $rc, not $code;"
    [ "$(sed -n 1p "$TOUCH_RECORD" 2>/dev/null)" = -- ] || why="$why the run did not go through agentspace-touch -- (code $code);"
    [ "$(sed -n 2p "$TOUCH_RECORD" 2>/dev/null)" = bash ] || why="$why the command did not follow the -- (code $code);"
    [ "$(cat "$o/80$code-wrapped.out" 2>/dev/null)" = to-out ] || why="$why .out is not the command's stdout (code $code);"
    [ "$(cat "$o/80$code-wrapped.err" 2>/dev/null)" = to-err ] || why="$why .err is not the command's stderr alone (code $code);"
    [ "$(sed -n 1p "$o/80$code-wrapped.exit" 2>/dev/null)" = "exit=$code" ] || why="$why .exit does not say exit=$code;"
  done
  unset TOUCH_RECORD
  # A hold is not wrapped: nothing is recorded.
  export TOUCH_RECORD=$CASE_DIR/record-hold
  HEAVY_GATE_HOLD_UNIT_SECONDS=1 "$GATE" --hold-minutes 1 >/dev/null 2>&1
  [ ! -e "$TOUCH_RECORD" ] || why="$why a hold went through agentspace-touch;"
  unset TOUCH_RECORD
  if [ -z "$why" ]; then
    pass "$c" 'A run went through agentspace-touch --, its exit code (0 and 7) and streams were kept, and a hold was not wrapped.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case9() {
  local c='Case 9' o why='' rc
  new_case case9
  o=$CASE_DIR/out
  local want='Heavy-gate: agentspace-touch is not on PATH; this run ran without proof stamps.'
  local bare=/usr/bin:/bin
  if PATH=$bare command -v agentspace-touch >/dev/null 2>&1; then
    fail "$c" 'agentspace-touch is on /usr/bin:/bin, so a run without it cannot be shown here.'
    return
  fi
  PATH=$bare "$GATE" --out "$o" --name 901-bare -- bash -c 'echo to-out; echo to-err >&2; exit 5' >"$CASE_DIR/gate.out" 2>&1
  rc=$?
  [ "$rc" -eq 5 ] || why="$why exit code $rc, not 5 (a run MUST NOT fail for want of the program);"
  [ "$(sed -n 1p "$o/901-bare.err" 2>/dev/null)" = "$want" ] || why="$why the first line of .err is not the fallback line;"
  [ "$(sed -n 2p "$o/901-bare.err" 2>/dev/null)" = to-err ] || why="$why the command's stderr does not follow it;"
  [ "$(wc -l <"$o/901-bare.err" 2>/dev/null)" = 2 ] || why="$why .err does not hold exactly 2 lines;"
  [ "$(cat "$o/901-bare.out" 2>/dev/null)" = to-out ] || why="$why .out is not the command's stdout;"
  [ "$(sed -n 1p "$o/901-bare.exit" 2>/dev/null)" = exit=5 ] || why="$why .exit does not say exit=5;"
  # With the program on PATH the line is not written.
  "$GATE" --out "$o" --name 902-wrapped -- bash -c 'echo to-err >&2' >/dev/null 2>&1
  [ "$(cat "$o/902-wrapped.err" 2>/dev/null)" = to-err ] || why="$why the line was written though the program was on PATH;"
  if [ -z "$why" ]; then
    pass "$c" 'With no agentspace-touch on PATH the run passed with its own exit code and .err began with the one fallback line.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

# One size's count, shown twice over: --alone's taken line and the slots it holds, then $4 runs at
# once with one more waiting. $1 names the size, $2 its cores, $3 its MemTotal in KiB. It adds what
# is wrong to `why`, the caller's.
count_size() {
  local name=$1 cores=$2 kib=$3 count=$4 alone i label rc held started=0
  alone=$((count > 3 ? count : 3))
  new_case "case10-$name"
  size "$cores" "$kib"
  local m=$CASE_DIR/mark
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  gate_now --out "$CASE_DIR/out" --name 100-alone --alone -- bash -c '
    n=0
    for f in "$1"/slot-*.lock; do flock -n -x "$f" true || n=$((n + 1)); done
    echo "$n"' _ "$HEAVY_GATE_DIR" >"$CASE_DIR/alone.out" 2>&1
  rc=$?
  [ "$rc" -eq 0 ] || why="$why $name: --alone exited $rc;"
  grep -Eq "^Heavy-gate: $alone slots taken for 100-alone at " "$CASE_DIR/alone.out" ||
    why="$why $name: --alone's taken line does not say $alone slots;"
  held=$(cat "$CASE_DIR/out/100-alone.out" 2>/dev/null)
  [ "$held" = "$alone" ] || why="$why $name: --alone held ${held:-no} slots, not $alone;"
  for ((i = 1; i <= count; i++)); do start_run "$((100 + i))" 1 hold; done
  for ((i = 1; i <= count; i++)); do
    wait_for "$m/$((100 + i)).started" 15 || break
    started=$i
  done
  if [ "$started" -ne "$count" ]; then
    why="$why $name: $count runs did not all start at once;"
    return
  fi
  label=$((101 + count))
  start_run "$label" 1 hold
  sleep 1.5
  if [ -e "$m/$label.started" ]; then
    why="$why $name: a run started beside $count others, which should be every slot;"
    return
  fi
  touch "$m/101.release"
  wait_for "$m/$label.started" 15 || why="$why $name: the waiting run did not start when a slot was freed;"
}

case10() {
  local c='Case 10' why='' rc v var
  count_size xs 2 3900000 1
  count_size s 2 7900000 1
  count_size m 4 16008508 3
  count_size l 8 32200000 5
  count_size xl 16 64606112 9
  count_size 2xl 32 129501008 12
  # The memory limit binds, and then the cap of 12.
  count_size cores-32-m-memory 32 16008508 3
  count_size cores-64 64 260000000 12
  new_case case10-values
  local m=$CASE_DIR/mark
  for var in HEAVY_GATE_TEST_CORES HEAVY_GATE_TEST_MEM_KIB; do
    for v in '' 0 abc 1.5 -4; do
      (
        export "$var=$v"
        gate_now --out "$CASE_DIR/out" --name 190-value -- bash -c "echo x > '$m/value'" >/dev/null 2>"$CASE_DIR/value.err"
      )
      rc=$?
      { [ "$rc" -eq 2 ] && grep -q "$var" "$CASE_DIR/value.err"; } || why="$why $var='$v' exited $rc, not 2 with its name;"
    done
  done
  # A real size that cannot be read is a failure of the gate, never a guess.
  mkdir -p -- "$CASE_DIR/bin"
  for v in 'exit 1' 'echo undefined'; do
    printf '#!/bin/bash\n%s\n' "$v" >"$CASE_DIR/bin/getconf"
    chmod 755 "$CASE_DIR/bin/getconf"
    (
      unset HEAVY_GATE_TEST_CORES
      PATH=$CASE_DIR/bin:$PATH gate_now --out "$CASE_DIR/out" --name 191-unread -- bash -c "echo x > '$m/value'" >/dev/null 2>"$CASE_DIR/unread.err"
    )
    rc=$?
    { [ "$rc" -eq 125 ] && grep -q 'size cannot be read' "$CASE_DIR/unread.err"; } ||
      why="$why a getconf that did '$v' gave exit $rc, not 125;"
  done
  { [ ! -e "$m/value" ] && [ -z "$(ls "$CASE_DIR/out")" ]; } || why="$why a refused size ran its command or left files;"
  if [ -z "$why" ]; then
    pass "$c" 'The counts were 1, 1, 3, 5, 9 and 12 from xs to 2xl, memory and the cap of 12 bound, --alone held 3 to 12 slots, and a bad size was refused.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case11() {
  local c='Case 11' why='' h
  new_case case11
  local m=$CASE_DIR/mark
  start_run 111 1 hold
  wait_for "$m/111.started" 15 || {
    fail "$c" 'The first run did not start.'
    return
  }
  start_run 112 alone hold
  sleep 1.5
  [ ! -e "$m/112.started" ] || {
    fail "$c" '--alone started while another run held a slot.'
    return
  }
  touch "$m/111.release"
  wait_for "$m/112.started" 15 || {
    fail "$c" '--alone did not start once every slot was free.'
    return
  }
  grep -Eq '^Heavy-gate: 3 slots taken for 112-run at ' "$CASE_DIR/112.gate.out" || why="$why --alone's taken line does not say 3 slots;"
  start_run 113 1 hold
  sleep 1.5
  [ ! -e "$m/113.started" ] || why="$why a run of one slot started while --alone ran;"
  touch "$m/112.release"
  wait_for "$m/113.started" 15 || why="$why the run of one did not start after --alone ended;"
  touch "$m/113.release"
  wait_for "$m/113.ended" 15 || why="$why the run of one did not end;"
  # A hold takes every slot too.
  HEAVY_GATE_HOLD_UNIT_SECONDS=6 "$GATE" --hold-minutes 1 --alone >"$CASE_DIR/hold.out" 2>&1 &
  h=$!
  local n=100
  while ! grep -q 'taken for hold' "$CASE_DIR/hold.out" && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  grep -Eq '^Heavy-gate: 3 slots taken for hold of 1 minutes at ' "$CASE_DIR/hold.out" || why="$why the hold with --alone did not take 3 slots;"
  start_run 114 1 hold
  sleep 1.5
  [ ! -e "$m/114.started" ] || why="$why a run started during a hold with --alone;"
  wait_for "$m/114.started" 20 || why="$why the run did not start after the hold ended;"
  wait_gone "$h" 10 || why="$why the hold did not end;"
  touch "$m/114.release"
  # A process that a command leaves behind holds none of the slots: the next --alone starts though it
  # still runs.
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  gate_now --out "$CASE_DIR/out" --name 115-leaves --alone -- bash -c 'sleep 60 & echo $! >"$1"' _ "$m/left.cmdpid" >/dev/null 2>&1 ||
    why="$why the --alone run that leaves a process behind failed;"
  gate_now --out "$CASE_DIR/out" --name 116-after --alone -- true >/dev/null 2>&1 ||
    why="$why a process that an --alone command left behind kept a slot;"
  kill -0 "$(cat -- "$m/left.cmdpid")" 2>/dev/null || why="$why the process left behind had ended, so nothing was shown;"
  kill -KILL "$(cat -- "$m/left.cmdpid")" 2>/dev/null
  rm -f -- "$m/left.cmdpid"
  if [ -z "$why" ]; then
    pass "$c" '--alone waited for the one slot in use, then held all three until it ended, as a run and as a hold, and a process its command left behind kept none.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case12() {
  local c='Case 12' i n=150 alone
  new_case case12
  local m=$CASE_DIR/mark
  start_run 121 1 hold
  start_run 122 1 hold
  for i in 121 122; do
    wait_for "$m/$i.started" 15 || {
      fail "$c" "Holder $i did not start."
      return
    }
  done
  start_run 123 alone run 1
  alone=$LAST_PID
  while ! slot_locked 3 && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  slot_locked 3 || {
    fail "$c" '--alone never took the free slot.'
    return
  }
  # The waiting --alone is stopped, so it cannot win a race for the slot freed next: only its hold
  # on the queue can keep a later run out.
  kill -STOP "$alone"
  start_run 124 1 run 1
  sleep 1
  touch "$m/121.release"
  sleep 1.5
  local jumped=0
  [ ! -e "$m/124.started" ] || jumped=1
  kill -CONT "$alone"
  [ "$jumped" = 0 ] || {
    fail "$c" 'A run that came after a waiting --alone took the slot freed for it.'
    return
  }
  for i in 125 126 127; do
    start_run "$i" 1 run 1
    sleep 0.3
  done
  sleep 1
  touch "$m/122.release"
  wait_for "$m/123.ended" 20 || {
    fail "$c" 'The run with --alone never ran.'
    return
  }
  local early='' late=''
  for i in 124 125 126 127; do
    if ! wait_for "$m/$i.ended" 20; then
      late="$late $i"; continue
    fi
    if awk -v a="$(cat "$m/$i.started")" -v b="$(cat "$m/123.ended")" 'BEGIN { exit !(a < b) }'; then early="$early $i"; fi
  done
  if [ -n "$late" ]; then
    fail "$c" "A run of one never ran:$late."
  elif [ -n "$early" ]; then
    fail "$c" "Runs of one started before --alone had ended:$early."
  else
    pass "$c" '--alone was not starved: four runs of one slot that came after it all started after it ended.'
  fi
}

case13() {
  local c='Case 13' why=''
  new_case case13
  size 2 7900000
  local m=$CASE_DIR/mark
  local line='Heavy-gate: this host has 1 slot, so --slots 2 takes 1.'
  start_run 131 2 hold
  wait_for "$m/131.started" 15 || {
    fail "$c" 'A run with --slots 2 did not start on a host with one slot.'
    return
  }
  grep -Fxq -- "$line" "$CASE_DIR/131.gate.out" || why="$why the line that says it takes 1 is missing;"
  grep -Eq '^Heavy-gate: 1 slot taken for 131-run at ' "$CASE_DIR/131.gate.out" || why="$why the taken line does not say 1 slot;"
  [ ! -e "$HEAVY_GATE_DIR/slot-2.lock" ] || why="$why a second slot was tried;"
  start_run 132 1 hold
  sleep 1.5
  [ ! -e "$m/132.started" ] || why="$why a second run started beside it;"
  touch "$m/131.release"
  wait_for "$m/132.started" 15 || why="$why the second run did not start after it ended;"
  local n=100
  while ! grep -q 'freed' "$CASE_DIR/131.gate.out" && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  grep -Eq '^Heavy-gate: 1 slot freed at ' "$CASE_DIR/131.gate.out" || why="$why the freed line does not say 1 slot;"
  touch "$m/132.release"
  wait_for "$m/132.ended" 15 || why="$why the second run did not end;"
  HEAVY_GATE_HOLD_UNIT_SECONDS=1 gate_now --hold-minutes 1 --slots 2 >"$CASE_DIR/hold.out" 2>&1 || why="$why a hold with --slots 2 failed;"
  { grep -Fxq -- "$line" "$CASE_DIR/hold.out" && grep -q '^Heavy-gate: 1 slot taken for hold ' "$CASE_DIR/hold.out"; } ||
    why="$why a hold with --slots 2 did not say that it takes 1;"
  size 4 16008508
  gate_now --out "$CASE_DIR/out" --name 133-m --slots 2 -- true >"$CASE_DIR/m.out" 2>&1 || why="$why --slots 2 failed on an m host;"
  { grep -q '^Heavy-gate: 2 slots taken for 133-m ' "$CASE_DIR/m.out" && ! grep -q 'this host has' "$CASE_DIR/m.out"; } ||
    why="$why on an m host --slots 2 did not simply take 2;"
  if [ -z "$why" ]; then
    pass "$c" 'On a host with one slot --slots 2 said it takes 1 and held it, as a run and as a hold.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case14() {
  local c='Case 14' why='' rc o t
  new_case case14
  size 2 7900000
  local m=$CASE_DIR/mark
  o=$(realpath -- "$CASE_DIR/out")
  mkdir -p -- "$CASE_DIR/cargo-target" "$CASE_DIR/bin"
  t=$(realpath -- "$CASE_DIR/cargo-target")
  # The stand-in df knows only the two folders, and fails for any other path. Each folder's answer is
  # read at every call: a figure in KiB, `fail` for a df that fails, or anything else it then prints.
  cat >"$CASE_DIR/bin/df" <<'STANDIN'
#!/bin/bash
[ "$#" -eq 4 ] && [ "$1" = --output=avail ] && [ "$2" = -k ] && [ "$3" = -- ] || exit 1
printf '%s\n' "$4" >>"$DF_STATE/asked"
case "$4" in
  "$DF_OUT_DIR") f=$DF_STATE/out ;;
  "$DF_TARGET_DIR") f=$DF_STATE/target ;;
  *) exit 1 ;;
esac
a=$(cat "$f")
[ "$a" != fail ] || exit 1
printf '    Avail\n%s\n' "$a"
STANDIN
  chmod 755 "$CASE_DIR/bin/df"
  mkdir -p -- "$CASE_DIR/df"
  local -x PATH="$CASE_DIR/bin:$PATH" DF_STATE=$CASE_DIR/df DF_OUT_DIR=$o DF_TARGET_DIR=$t
  local enough=5242880 short=5242879 big=100000000
  local low_out='Heavy-gate: the disk of --out has 4.9 GiB free, and a run needs 5.0 GiB.'
  local low_target='Heavy-gate: the disk of CARGO_TARGET_DIR has 4.9 GiB free, and a run needs 5.0 GiB.'
  # A run that MUST be refused: $1 names it, $2 is the message wanted on stderr, $3 its --out.
  refused() {
    local what=$1 want=$2 dir=${3:-$o} got
    rm -f -- "$m/ran"
    gate_now --out "$dir" --name 141-low -- bash -c "echo x > '$m/ran'" >"$CASE_DIR/low.out" 2>"$CASE_DIR/low.err"
    got=$?
    [ "$got" -eq 125 ] || why="$why $what exited $got, not 125;"
    [ "$(cat "$CASE_DIR/low.err")" = "$want" ] || why="$why $what did not give the message;"
    [ ! -e "$m/ran" ] || why="$why $what ran its command;"
    [ -z "$(compgen -G "$o/141-low.*")" ] || why="$why $what left a file;"
  }
  # A run that MUST go on, under the same name, which a refusal leaves free.
  allowed() {
    local got
    gate_now --out "${2:-$o}" --name 141-low -- true >"$CASE_DIR/ok.out" 2>&1
    got=$?
    [ "$got" -eq 0 ] || why="$why $1 exited $got, not 0;"
    rm -f -- "${2:-$o}"/141-low.*
  }
  echo "$short" >"$DF_STATE/out"
  refused '1 KiB under 5 GiB on --out' "$low_out"
  echo "$enough" >"$DF_STATE/out"
  allowed 'exactly 5 GiB on --out'
  # A folder not made yet is judged by its nearest parent, and a refusal does not make it.
  echo "$short" >"$DF_STATE/out"
  refused 'a low disk under a folder not made yet' "$low_out" "$o/new/deeper"
  [ ! -e "$o/new" ] || why="$why a refusal made the --out folder;"
  echo "$big" >"$DF_STATE/out"
  echo "$short" >"$DF_STATE/target"
  : >"$DF_STATE/asked"
  CARGO_TARGET_DIR=$t refused 'a low disk for CARGO_TARGET_DIR' "$low_target"
  grep -Fxq -- "$t" "$DF_STATE/asked" || why="$why df was not asked about CARGO_TARGET_DIR;"
  echo "$enough" >"$DF_STATE/target"
  CARGO_TARGET_DIR=$t allowed 'exactly 5 GiB for CARGO_TARGET_DIR'
  # A df that fails, or says no figure, refuses.
  local a
  for a in fail 'no figure'; do
    echo "$a" >"$DF_STATE/out"
    refused "a df answering '$a' for --out" 'Heavy-gate: the free space on the disk of --out cannot be read, so the run is refused.'
  done
  echo "$big" >"$DF_STATE/out"
  echo fail >"$DF_STATE/target"
  CARGO_TARGET_DIR=$t refused 'a df failing for CARGO_TARGET_DIR' 'Heavy-gate: the free space on the disk of CARGO_TARGET_DIR cannot be read, so the run is refused.'
  # A hold is not checked.
  echo "$short" >"$DF_STATE/out"
  echo "$short" >"$DF_STATE/target"
  CARGO_TARGET_DIR=$t HEAVY_GATE_HOLD_UNIT_SECONDS=1 gate_now --hold-minutes 1 >/dev/null 2>&1
  rc=$?
  [ "$rc" -eq 0 ] || why="$why a hold on a low disk exited $rc, not 0;"
  # With the one slot taken, a low disk is refused at once, without the wait.
  echo "$big" >"$DF_STATE/out"
  start_run 142 1 hold
  wait_for "$m/142.started" 15 || {
    fail "$c" 'The holder did not start.'
    return
  }
  echo "$short" >"$DF_STATE/out"
  refused 'a low disk while every slot was taken' "$low_out"
  # A disk that fills while the run waits is refused once the slot is held.
  echo "$big" >"$DF_STATE/out"
  : >"$DF_STATE/asked"
  start_run 143 1 run
  local waiter=$LAST_PID n=100
  while [ ! -s "$DF_STATE/asked" ] && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  sleep 1
  [ ! -e "$m/143.started" ] || why="$why the second run did not wait for the slot;"
  echo 1000000 >"$DF_STATE/out"
  touch "$m/142.release"
  if wait_gone "$waiter" 20; then
    wait "$waiter"
    rc=$?
    [ "$rc" -eq 125 ] || why="$why a disk that filled during the wait gave exit $rc, not 125;"
  else
    why="$why the waiting run never ended;"
  fi
  [ ! -e "$m/143.started" ] || why="$why a disk that filled during the wait did not stop the command;"
  grep -Fxq 'Heavy-gate: the disk of --out has 0.9 GiB free, and a run needs 5.0 GiB.' "$CASE_DIR/143.gate.out" ||
    why="$why the refusal after the wait did not give the message;"
  grep -q '^Heavy-gate: 1 slot taken for 143-run at ' "$CASE_DIR/143.gate.out" || why="$why the refusal after the wait has no taken line;"
  grep -q '^Heavy-gate: 1 slot freed at ' "$CASE_DIR/143.gate.out" || why="$why the refusal after the wait has no freed line;"
  [ -z "$(compgen -G "$o/143-run.*")" ] || why="$why the refusal after the wait left a file;"
  flock -n -x "$HEAVY_GATE_DIR/slot-1.lock" true || why="$why the slot was not freed;"
  # The same for the disk of CARGO_TARGET_DIR alone, --out's having room throughout.
  echo "$big" >"$DF_STATE/out"
  echo "$big" >"$DF_STATE/target"
  start_run 144 1 hold
  wait_for "$m/144.started" 15 || {
    fail "$c" 'The second holder did not start.'
    return
  }
  : >"$DF_STATE/asked"
  CARGO_TARGET_DIR=$t start_run 145 1 run
  waiter=$LAST_PID n=100
  while ! grep -Fxq -- "$t" "$DF_STATE/asked" && [ "$n" -gt 0 ]; do
    sleep 0.1
    n=$((n - 1))
  done
  sleep 1
  echo "$short" >"$DF_STATE/target"
  touch "$m/144.release"
  wait_gone "$waiter" 20 || why="$why the run waiting with a CARGO_TARGET_DIR never ended;"
  [ ! -e "$m/145.started" ] || why="$why a CARGO_TARGET_DIR disk that filled during the wait did not stop the command;"
  grep -Fxq -- "$low_target" "$CASE_DIR/145.gate.out" || why="$why the refusal of CARGO_TARGET_DIR after the wait did not give the message;"
  unset -f refused allowed
  if [ -z "$why" ]; then
    pass "$c" 'Under 5 GiB, or a df that fails, on either folder was refused with the figure before and after the wait; 5 GiB passed, and a hold was not checked.'
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case15() {
  local c='Case 15' why='' old=${HEAVY_GATE_OLD_SCRIPT:-} kind='the real older copy' i m
  if [ -z "$old" ]; then
    kind="a stand-in with the older copy's lock protocol"
    old=$STANDIN_DIR/old-heavy-gate
    cat >"$old" <<'STANDIN'
#!/bin/bash
# The test's stand-in for an older copy of the gate: three slots whatever the size.
out='' name='' slots=1
while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) out=$2; shift 2 ;;
    --name) name=$2; shift 2 ;;
    --slots) slots=$2; shift 2 ;;
    --) shift; break ;;
    *) exit 2 ;;
  esac
done
held=() fds=()
mkdir -p -- "$HEAVY_GATE_DIR"
exec {q}>>"$HEAVY_GATE_DIR/queue.lock"
flock -x "$q"
while [ "${#held[@]}" -lt "$slots" ]; do
  for i in 1 2 3; do
    [[ " ${held[*]} " == *" $i "* ]] && continue
    exec {fd}>>"$HEAVY_GATE_DIR/slot-$i.lock"
    if flock -n -x "$fd"; then
      held+=("$i")
      fds+=("$fd")
      [ "${#held[@]}" -eq "$slots" ] && break
    else
      exec {fd}>&-
    fi
  done
  [ "${#held[@]}" -lt "$slots" ] && sleep 0.2
done
exec {q}>&-
(
  for fd in "${fds[@]}"; do exec {fd}>&-; done
  exec "$@"
) >"$out/$name.out" 2>&1
STANDIN
    chmod 755 "$old"
  else
    old=$(realpath -- "$old")
  fi
  [ -x "$old" ] || {
    fail "$c" 'HEAVY_GATE_OLD_SCRIPT does not name an executable file.'
    return
  }

  new_case case15-alone-first
  size 32 129501008
  m=$CASE_DIR/mark
  start_run 151 alone hold
  wait_for "$m/151.started" 15 || {
    fail "$c" 'The new --alone did not start.'
    return
  }
  RUN_GATE=$old start_run 152 1 hold
  sleep 1.5
  [ ! -e "$m/152.started" ] || why="$why on 2xl an old run started beside a new --alone;"
  touch "$m/151.release"
  wait_for "$m/152.started" 15 || why="$why on 2xl the old run did not start after the new --alone ended;"

  new_case case15-old-first
  size 32 129501008
  m=$CASE_DIR/mark
  RUN_GATE=$old start_run 153 1 hold
  wait_for "$m/153.started" 15 || {
    fail "$c" 'The old run did not start.'
    return
  }
  start_run 154 alone hold
  sleep 1.5
  [ ! -e "$m/154.started" ] || why="$why on 2xl a new --alone started beside an old run;"
  touch "$m/153.release"
  wait_for "$m/154.started" 15 || why="$why on 2xl the new --alone did not start after the old run ended;"

  new_case case15-three-new
  size 32 129501008
  m=$CASE_DIR/mark
  for i in 155 156 157; do start_run "$i" 1 hold; done
  for i in 155 156 157; do
    wait_for "$m/$i.started" 15 || {
      fail "$c" "New run $i did not start."
      return
    }
  done
  RUN_GATE=$old start_run 158 1 hold
  sleep 1.5
  [ ! -e "$m/158.started" ] || why="$why on 2xl an old run started while three new runs ran;"
  touch "$m/155.release"
  wait_for "$m/158.started" 15 || why="$why on 2xl the old run did not take the slot of a new run that ended;"

  new_case case15-s
  size 2 7900000
  m=$CASE_DIR/mark
  start_run 161 alone hold
  wait_for "$m/161.started" 15 || {
    fail "$c" 'The new --alone did not start on an s host.'
    return
  }
  RUN_GATE=$old start_run 162 1 hold
  sleep 1.5
  [ ! -e "$m/162.started" ] || why="$why on s an old run started beside a new --alone;"
  touch "$m/161.release"
  wait_for "$m/162.started" 15 || why="$why on s the old run did not start after the new --alone ended;"

  if [ -z "$why" ]; then
    pass "$c" "Beside $kind, --alone and old runs kept each other out on 2xl and s, and three new runs held all an old one looks at."
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

case16() {
  local c='Case 16' why='' rc cores kib gib count alone
  new_case case16
  unset HEAVY_GATE_TEST_CORES HEAVY_GATE_TEST_MEM_KIB
  cores=$(getconf _NPROCESSORS_ONLN)
  kib=$(awk '$1 == "MemTotal:" { print $2 }' /proc/meminfo)
  gib=$(awk -v k="$kib" 'BEGIN { printf "%.2f", k / 1048576 }')
  # D197 H1, computed here without the gate's code.
  count=$(awk -v c="$cores" -v k="$kib" 'BEGIN {
    n = int(c / 2) + 1; m = int(k / (5 * 1048576))
    if (m < n) n = m
    if (n < 1) n = 1
    if (n > 12) n = 12
    print n }')
  alone=$((count > 3 ? count : 3))
  # OMP_NUM_THREADS changes what nproc says, and MUST NOT change the gate's count.
  OMP_NUM_THREADS=1 gate_now --out "$CASE_DIR/out" --name 160-real --alone -- true >"$CASE_DIR/gate.out" 2>&1
  rc=$?
  [ "$rc" -eq 0 ] || why="$why --alone exited $rc;"
  grep -Eq "^Heavy-gate: $alone slots taken for 160-real at " "$CASE_DIR/gate.out" ||
    why="$why the taken line does not say $alone slots: $(grep -o '^Heavy-gate: [0-9]* slots* taken' "$CASE_DIR/gate.out");"
  if [ -z "$why" ]; then
    pass "$c" "This host has $cores cores and $gib GiB, so H1 gives $count slots, and --alone took $alone."
  else
    why=${why# }
    fail "$c" "${why^}"
  fi
}

printf 'Testing %s\n' "$GATE"
case1
case2
case3
case4
case5
case6
case7
case8
case9
case10
case11
case12
case13
case14
case15
case16
drain
printf '%s passed, %s failed.\n' "$PASSED" "$FAILED"
[ "$FAILED" -eq 0 ]
