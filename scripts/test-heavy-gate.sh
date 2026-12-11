#!/usr/bin/env bash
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
# - HEAVY_GATE_TEST_ROOT is the folder the throwaway folder is made in (default
#   $HOME/.agentspace-gate-tests). It MUST NOT be under /tmp, a 1.9 GB tmpfs on the host.
# - Each case prints PASS or FAIL with a one-line reason; the exit code is nonzero when any fails.
# - The gate runs each command under `agentspace-touch --` when that is on PATH (D156 T2). Every case
#   puts a stand-in first on PATH, a script that records its arguments in $TOUCH_RECORD and runs the
#   command, and never uses the real program or its proof file. Case 8 shows the stand-in is used
#   and its exit code kept; case 9 runs with no agentspace-touch on PATH.
# - Timing cases wait on marker files, with sleeps of about a second, never on tight timing.

HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
GATE=$(realpath -- "${HEAVY_GATE_SCRIPT:-$HERE/heavy-gate.sh}")
TEST_ROOT=${HEAVY_GATE_TEST_ROOT:-$HOME/.agentspace-gate-tests}
case "$(realpath -m -- "$TEST_ROOT")" in
  /tmp | /tmp/*) echo 'Test root MUST NOT be under /tmp.' >&2; exit 2 ;;
esac
mkdir -p -- "$TEST_ROOT" || exit 2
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

PIDS=()
FAILED=0
PASSED=0

cleanup() {
  local p
  for p in "${PIDS[@]}"; do kill -KILL "$p" 2>/dev/null; done
  # Commands that were orphaned by a killed gate wrote their pids in marker files.
  for p in "$ROOT"/*/mark/*.cmdpid; do
    [ -e "$p" ] && kill -KILL "$(cat -- "$p")" 2>/dev/null
  done
  rm -rf -- "$ROOT"
}
trap cleanup EXIT

pass() { PASSED=$((PASSED + 1)); printf 'PASS %s: %s\n' "$1" "$2"; }
fail() { FAILED=$((FAILED + 1)); printf 'FAIL %s: %s\n' "$1" "$2"; }

# Waits up to $2 seconds for file $1 to exist.
wait_for() {
  local f=$1 n=$(($2 * 10))
  while [ ! -e "$f" ] && [ "$n" -gt 0 ]; do sleep 0.1; n=$((n - 1)); done
  [ -e "$f" ]
}

# Waits up to $2 seconds for process $1 to end.
wait_gone() {
  local n=$(($2 * 10))
  while kill -0 "$1" 2>/dev/null && [ "$n" -gt 0 ]; do sleep 0.1; n=$((n - 1)); done
  ! kill -0 "$1" 2>/dev/null
}

new_case() {
  CASE_DIR=$ROOT/$1
  mkdir -p -- "$CASE_DIR/out" "$CASE_DIR/mark"
  export HEAVY_GATE_DIR=$CASE_DIR/gate
}

# Starts a gate run in the background whose command writes mark/<label>.started (with its pid in
# <label>.cmdpid), then waits for mark/<label>.release when $3 is "hold", and ends. Its pid is in
# LAST_PID. $1 is the label, $2 the slots.
start_run() {
  local label=$1 slots=$2 mode=$3 secs=${4:-0}
  local m=$CASE_DIR/mark
  # shellcheck disable=SC2016  # The command's script is meant to expand in its own shell.
  "$GATE" --out "$CASE_DIR/out" --name "${label}-run" --slots "$slots" -- bash -c '
    m=$1 label=$2 mode=$3 secs=$4
    echo $$ > "$m/$label.cmdpid"
    date +%s.%N > "$m/$label.started"
    if [ "$mode" = hold ]; then
      while [ ! -e "$m/$label.release" ]; do sleep 0.1; done
    else
      sleep "$secs"
    fi
  ' _ "$m" "$label" "$mode" "$secs" >"$CASE_DIR/$label.gate.out" 2>&1 &
  LAST_PID=$!
  PIDS+=("$LAST_PID")
}

case1() {
  local c='Case 1' i
  new_case case1
  local m=$CASE_DIR/mark
  for i in 101 102 103; do start_run "$i" 1 hold; done
  for i in 101 102 103; do
    wait_for "$m/$i.started" 15 || { fail "$c" "Run $i did not start while fewer than three slots were taken."; return; }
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
  for i in 201 202 203; do wait_for "$m/$i.started" 15 || { fail "$c" "Holder $i did not start."; return; }; done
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
    if [ ! -e "$m/$i.started" ]; then late="$late $i(never)"; continue; fi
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
  start_run 301 1 hold; local victim=$LAST_PID
  for i in 302 303; do start_run "$i" 1 hold; done
  for i in 301 302 303; do wait_for "$m/$i.started" 15 || { fail "$c" "Holder $i did not start."; return; }; done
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
  [ "$(cat "$o/501-dup.out")" = '' ] || why="$why a used name changed .out;"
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
  PIDS+=("$h")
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
  local -a bad=(
    ''
    '--bogus'
    '--out x'
    '--out x --name 701-a'
    '--out x --name 701-a --slots 3 -- true'
    '--out x --name 701-a --slots 0 -- true'
    '--out x --name bad -- true'
    '--out x --name 7-a -- true'
    '--hold-minutes 0'
    '--hold-minutes abc'
    '--hold-minutes 241'
    '--hold-minutes 1 --out x --name 701-a -- true'
    '--hold-minutes 1 -- true'
  )
  for a in "${bad[@]}"; do
    # shellcheck disable=SC2086
    (cd "$CASE_DIR" && "$GATE" $a >/dev/null 2>"$CASE_DIR/usage.err")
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
printf '%s passed, %s failed.\n' "$PASSED" "$FAILED"
[ "$FAILED" -eq 0 ]
