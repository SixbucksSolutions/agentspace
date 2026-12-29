#!/usr/bin/env bash
# shellcheck disable=SC2312  # A check compares what a substitution gives; where it expects nothing, the files were made or read before.
# RFC 2119 keywords; the capitals are load-bearing.
#
# Tests scripts/live/root-sample.sh and scripts/live/root-sample.ps1 (D209 X16; #0568). Self-contained:
# everything is made under one throwaway folder, and ROOT_SAMPLE_ROOT points the sampler into it. systemctl,
# id, dumpe2fs and aws are stand-ins, so no unit is touched and AWS is never reached.
#
#   scripts/test-root-sample.sh
#
# - ROOT_SAMPLE_SCRIPT names the sampler under test, and ROOT_SAMPLE_PS1 the laptop's script, so that a
#   planted copy can be run against the same cases. A copy of the .ps1 needs its .sh beside it.
# - The cases that need pwsh say SKIP without it, and the run then exits 3, never 0.
# - It cannot show that a real host's systemd starts the unit in time, or that Run Command delivers it.
# - Only a sampler this script started is ever signalled, by its PID.
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
script=$(realpath -- "${ROOT_SAMPLE_SCRIPT:-$here/live/root-sample.sh}")
ps1=$(realpath -- "${ROOT_SAMPLE_PS1:-$here/live/root-sample.ps1}")
base=${ROOT_SAMPLE_TEST_ROOT:-$HOME/.agentspace-root-sample-tests}
mkdir -p -- "$base" || exit 2
work=$(mktemp -d -p "$base" run.XXXXXX) || exit 2
bin=$work/bin
mkdir -p "$bin"
pass=0 fail=0 skip=0
sampler_pid=""
end() {
  if [ -n "$sampler_pid" ]; then
    kill "$sampler_pid" 2>/dev/null
    wait "$sampler_pid" 2>/dev/null
  fi
  rm -rf -- "${work:?}"
}
trap end EXIT
check() { # <name> <expected> <got>
  if [ "$2" = "$3" ]; then
    pass=$((pass + 1))
    echo "PASS $1"
  else
    fail=$((fail + 1))
    echo "FAIL $1: expected '$2', got '$3'"
  fi
}

cat >"$bin/id" <<'S'
#!/bin/bash
echo 0
S
cat >"$bin/systemctl" <<'S'
#!/bin/bash
# is-active says what the file `active` in the seam's folder says; the rest is recorded and does nothing.
echo "$*" >> "$ROOT_SAMPLE_ROOT/systemctl.log"
if [ "$1" = is-active ]; then
  if [ -e "$ROOT_SAMPLE_ROOT/active" ]; then code=0 word=active; else code=3 word=inactive; fi
  if [ "$2" != --quiet ]; then echo "$word"; fi
  exit "$code"
fi
if [ "$1" = start ]; then touch "$ROOT_SAMPLE_ROOT/active" "$ROOT_SAMPLE_ROOT/started"; fi
exit 0
S
cat >"$bin/dumpe2fs" <<'S'
#!/bin/bash
printf 'Block count:              5000000\nReserved block count:     100\nBlock size:               4096\nTotal journal blocks:     16384\n'
S
chmod +x "$bin"/*
PATH="$bin:$PATH"

new_top() {
  export ROOT_SAMPLE_ROOT=$work/$1
  mkdir -p "$ROOT_SAMPLE_ROOT"/{var/lib/agentspace,usr/local/sbin,etc/systemd/system,run/agentspace}
}

# 1. A host whose bootstrap has finished is refused, and nothing is written.
new_top used
touch "$ROOT_SAMPLE_ROOT/var/lib/agentspace/bootstrapped"
bash "$script" start >"$work/out" 2>&1
check "a used host is refused" 1 $?
check "a refused start writes nothing" "" "$(find "$ROOT_SAMPLE_ROOT" -type f ! -name bootstrapped)"

# 2. A start writes the unit and waits for a sample. The stand-in starts no unit, so the unit's own
#    ExecStart line is run here, as systemd would run it.
new_top fresh
bash "$script" start >"$work/out" 2>&1 &
starter=$!
for _ in $(seq 50); do
  if [ -e "$ROOT_SAMPLE_ROOT/started" ]; then break; fi
  sleep 0.1
done
exec_line=$(sed -n 's/^ExecStart=//p' "$ROOT_SAMPLE_ROOT/etc/systemd/system/agentspace-root-sample.service")
check "the unit runs the installed copy" "$ROOT_SAMPLE_ROOT/usr/local/sbin/agentspace-root-sample run" "$exec_line"
"${exec_line% run}" run &
sampler_pid=$!
wait "$starter"
check "start waits for a sample" "0 root-sample: sampling" "$? $(tail -1 "$work/out")"
check "the unit is enabled for the next boot" 1 "$(grep -c '^enable ' "$ROOT_SAMPLE_ROOT/systemctl.log")"
bash "$script" start >"$work/out" 2>&1
check "a second start is safe" "0 root-sample: sampling" "$? $(cat "$work/out")"

touch "$ROOT_SAMPLE_ROOT/var/lib/agentspace/bootstrapped"
bash "$script" start >"$work/out" 2>&1
check "a start again after the bootstrap goes on" 0 $?
rm -f "$ROOT_SAMPLE_ROOT/var/lib/agentspace/bootstrapped"

# 3. A sample's use, room and size are df's, to within 8 MiB. Other work on this host moves both between the two
#    looks, so one sample of ten has to agree. The 16 MiB that ext4 keeps would show if avail were read as free.
data=$ROOT_SAMPLE_ROOT/var/lib/agentspace-root-sample/samples
touch "$ROOT_SAMPLE_ROOT/run/agentspace/patched"
near() {
  local d=$(($1 - $2))
  [ "${d#-}" -le 8388608 ]
}
agrees=no
for _ in 1 2 3 4 5 6 7 8 9 10; do
  n=$(wc -l <"$data")
  while [ "$(wc -l <"$data")" = "$n" ]; do sleep 0.02; done
  read -r used avail size <<<"$(df -B1 --output=used,avail,size "$ROOT_SAMPLE_ROOT" | tail -1)"
  line=$(tail -1 "$data")
  read -r _ _ _ su sa ss _ <<<"$line"
  if near "$su" "$used" && near "$sa" "$avail" && [ "$ss" = "$size" ]; then
    agrees=yes; break
  fi
done
check "a sample is what df says" yes "$agrees"
check "the patched marker is seen" 1 "${line##* }"

# 4. A write that fails does not end the sampler.
mv "$data" "$data.kept"
mkdir "$data"
sleep 3
check "a failed write does not end it" yes "$(kill -0 "$sampler_pid" 2>/dev/null && echo yes || echo no)"
rmdir "$data"
sleep 3
check "it writes again afterwards" yes "$([ -s "$data" ] && echo yes || echo no)"
kill "$sampler_pid"
wait "$sampler_pid" 2>/dev/null
sampler_pid=""
bash "$script" start >"$work/out" 2>&1
check "samples of a sampler that has died are not a new sample" "1 root-sample: the sampler wrote no sample in 10 seconds" "$? $(cat "$work/out")"

# A start that was cut off left a unit and no more: the next one finishes it.
new_top cut
touch "$ROOT_SAMPLE_ROOT/etc/systemd/system/agentspace-root-sample.service" "$ROOT_SAMPLE_ROOT/active"
bash "$script" start >"$work/out" 2>&1
check "a sampler that is active and writes nothing is no success" 1 $?
check "a start that was cut off is finished" "1 1 yes" "$(grep -c '^enable ' "$ROOT_SAMPLE_ROOT/systemctl.log") $(grep -c '^daemon-reload' "$ROOT_SAMPLE_ROOT/systemctl.log") $([ -x "$ROOT_SAMPLE_ROOT/usr/local/sbin/agentspace-root-sample" ] && echo yes || echo no)"

# 5. The report of a made-up run: a peak that has gone by the end, a restart, and a swap file.
new_top made
mkdir -p "$ROOT_SAMPLE_ROOT/var/lib/agentspace-root-sample"
# One line was cut in its first field and joined to the next, which leaves 9 fields and a sound use, and one
# was cut later.
t=$((EPOCHSECONDS - 2000))
cat >"$ROOT_SAMPLE_ROOT/var/lib/agentspace-root-sample/samples" <<S
${t:0:2}$t 60 aaaaaaaa 3000000000 17000000000 20000000000 0 0 0
$t 60 aaaaaaaa 3000000000 17000000000 20000000000 0 0 0
$((t + 1)) 61 aaaaaaaa 3000500000 16999500000 20000000000 0 0 0
$((t + 2)) 62 aaaaaaaa 7500000000 12500000000 20000000000 0 0 0
$((t + 3)) 63 aaaaaaaa 5000000000 15000000000 20000000000 0 0 0
$((t + 4)) 64 aaaaaaaa 50000000
${t:0:5}$((t + 32)) 8 bbbbbbbb 5000000000 15000000000 20000000000 0 1 0
$((t + 33)) 9 bbbbbbbb 5000000000 15000000000 20000000000 0 1 0
$((t + 34)) 10 bbbbbbbb 7147483648 12852516352 20000000000 2147483648 1 1
S
want="samples=6 bad_lines=3 boots=2 gaps_over_3s=1 gap_seconds=30 longest_gap_seconds=30 first_used=3000000000 peak_used=7500000000 peak_epoch=$((t + 2)) peak_swap=0 peak_bootstrapped=0 peak_patched=0 peak_without_swap=7500000000 largest_step=4499500000 largest_step_epoch=$((t + 2)) end_epoch=$((t + 34)) end_used=7147483648 end_avail=12852516352 end_size=20000000000 end_swap=2147483648 end_bootstrapped=1 end_patched=1 "
for tool in mawk gawk; do
  if ! real=$(command -v "$tool"); then
    echo "SKIP the report by $tool: it is not here"
    skip=$((skip + 1)); continue
  fi
  ln -sf "$real" "$bin/awk"
  timeout 20 bash "$script" report >"$work/report" 2>/dev/null
  check "the report by $tool ends" "0 report_end=1" "$? $(tail -1 "$work/report")"
  check "the report by $tool" "$want" "$(sed -n '/^samples=/,/^end_patched=/p' "$work/report" | tr '\n' ' ')"
done

# 6. The formula. A disk of 20 GiB with 1 GiB outside the root partition, a 64 MiB journal and no other
#    share of ext4's own, so that a file system of N GiB has N GiB less 1088 MiB.
made() { # <file> <peak> <end> [<key=value>]
  {
    echo 'arch=made'
    echo 'disk_bytes=21474836480'
    echo 'partition_bytes=20401094656'
    echo 'fs_blocks=4980736'
    echo 'fs_block_size=4096'
    echo 'journal_blocks=16384'
    echo "peak_used=$2"
    echo "end_used=$3"
    echo 'end_size=20333985792'
    echo "end_avail=$((20333985792 - $3))"
    echo 'sampler=active'
    echo 'end_epoch=1000'
    echo 'report_epoch=1002'
    echo 'kernel_root_bytes=1'
    echo 'kernel_deb_bytes=1'
    echo 'longest_gap_seconds=30'
    echo 'end_swap=2147483648'
    echo 'end_bootstrapped=1'
    echo 'end_patched=1'
  } >"$1"
  # The last line of a key is the one that counts.
  if [ -n "${4:-}" ]; then echo "$4" >>"$1"; fi
}
# 80% of (10 GiB less 1088 MiB) is 7677254041.6 bytes, and of (9 GiB less 1088 MiB) 6818260582.4.
answer() { bash "$script" size "$@" 2>&1 | tail -1; }
made "$work/r1" 7677254041 5000000000
check "a peak at 80% of 10 GiB" RootVolumeGiB=10 "$(answer "$work/r1")"
made "$work/r2" 7677254042 5000000000
check "a byte more takes the next size" RootVolumeGiB=11 "$(answer "$work/r2")"
made "$work/r3" 6818260582 6818260580
check "at 80% of 9 GiB" RootVolumeGiB=9 "$(answer "$work/r3")"
made "$work/r4" 5000000000 7677254040
check "the use at the end counts too" RootVolumeGiB=11 "$(answer "$work/r4")"
check "the larger of two platforms" RootVolumeGiB=11 "$(answer "$work/r3" "$work/r2")"
check "the larger of two, the other way" RootVolumeGiB=11 "$(answer "$work/r2" "$work/r3")"
made "$work/r5" 100 100
check "never under the template's minimum" RootVolumeGiB=8 "$(answer "$work/r5")"
# One more kernel on top of the end is the third reading. 5677254041 and 2000000000 are at the 10 GiB line.
made "$work/r7" 6000000000 5677254041 kernel_root_bytes=1999999999
check "one more kernel counts" RootVolumeGiB=10 "$(answer "$work/r7")"
made "$work/r7" 6000000000 5677254042 kernel_root_bytes=1999999999
check "and a byte more" RootVolumeGiB=11 "$(answer "$work/r7")"
set_by() { bash "$script" size "$1" | sed -n '1s/.*largest reading, //p'; }
check "it says the kernel set it" "the use at the end with one more kernel; longest gap 30 s" "$(set_by "$work/r7")"
check "it says the peak set it" "the highest use; longest gap 30 s" "$(set_by "$work/r1")"
# 16 MiB that is neither used nor avail comes off the room, so the same peak needs the next size.
made "$work/r8" 7677254041 5000000000 end_avail=15317208576
check "a reserve of the kernel's is taken off" RootVolumeGiB=11 "$(answer "$work/r8")"
for bad in end_swap=0 end_bootstrapped=0 end_patched=0 kernel_root_bytes=0 kernel_deb_bytes= sampler=inactive end_epoch=900; do
  made "$work/r6" 7000000000 7000000000 "$bad"
  check "a report with $bad is refused" "root-sample: $work/r6 cannot be used: ${bad%%=*}" "$(answer "$work/r6")"
done

# 7. The laptop's script, against a stand-in aws that has no instance twice, then none reachable twice.
#    Each run has a folder of its own for the stand-in's counts.
if ! command -v pwsh >/dev/null; then
  echo "SKIP the laptop's script: no pwsh here"
  skip=$((skip + 1))
else
  cat >"$bin/aws" <<'S'
#!/bin/bash
count() { local n; n=$(($(cat "$FAKE_AWS/$1" 2>/dev/null || echo 0) + 1)); echo "$n" > "$FAKE_AWS/$1"; echo "$n"; }
case "$1 $2" in
  'ec2 describe-instances')
    n=$(count describe)
    if [ "$n" -le "${FAKE_BLIP:-0}" ]; then echo 'Could not connect to the endpoint URL' >&2; exit 255; fi
    if [ "$n" -gt "${FAKE_NONE:-0}" ]; then echo i-0123456789abcdef0; fi ;;
  'ssm send-command')
    n=$(count send); echo "$*" >> "$FAKE_AWS/sent"
    if [ -n "${FAKE_REFUSAL:-}" ]; then
      echo "An error occurred ($FAKE_REFUSAL) when calling the SendCommand operation: arn:aws:iam::123456789012:x" >&2; exit 254
    fi
    if [ "$n" -le "${FAKE_THROTTLED:-0}" ]; then
      echo 'An error occurred (ThrottlingException) when calling the SendCommand operation: Rate exceeded' >&2; exit 254
    fi
    if [ "$n" -le "${FAKE_UNREACHABLE:-0}" ]; then
      echo 'An error occurred (InvalidInstanceId) when calling the SendCommand operation: Instances [[i-0123456789abcdef0]]' >&2; exit 254
    fi
    while [ $# -gt 0 ]; do if [ "$1" = --parameters ]; then cp "${2#file://}" "$FAKE_AWS/parameters"; fi; shift; done
    echo 11111111-2222-3333-4444-555555555555 ;;
  'ssm get-command-invocation')
    n=$(count asked)
    if [ "$n" = 1 ]; then echo '{"Status":"InProgress"}'
    elif [ "$n" -le "$((1 + ${FAKE_FAILED:-0}))" ]; then cat "$FAKE_FAILURE"
    else cat "$FAKE_ANSWER"; fi ;;
  *) exit 9 ;;
esac
S
  chmod +x "$bin/aws"
  laptop() { # <run's name> <arguments>...
    export FAKE_AWS=$work/$1
    mkdir -p "$FAKE_AWS"; shift
    pwsh -NoProfile -File "$ps1" -HostStack agentspace-host-made -Region us-east-2 "$@" >"$FAKE_AWS/said" 2>&1 </dev/null
  }
  export FAKE_ANSWER=$work/answer
  # shellcheck disable=SC2028  # JSON has its \n as two characters.
  echo '{"Status":"Success","StandardOutputContent":"root-sample: sampling\n"}' >"$FAKE_ANSWER"
  FAKE_NONE=2 FAKE_UNREACHABLE=2 laptop a -Step start
  check "start waits until the host can be reached" 0 $?
  check "it says that the host is sampling" 1 "$(tail -1 "$work/a/said" | grep -c 'root-sample: sampling')"
  check "it sent three times" 3 "$(cat "$work/a/send")"
  check "every send used the Run Command profile" 3 "$(grep -c -- '--profile agentspace-run-command' "$work/a/sent")"
  sent=$(sed -n 's/.*echo \([A-Za-z0-9+/=]*\) |.*/\1/p' "$work/a/parameters")
  check "the host gets the sampler, byte for byte" "$(tr -d '\r' <"$(dirname "$ps1")/root-sample.sh" | sha256sum)" "$(base64 -d <<<"$sent" 2>/dev/null | sha256sum)"
  {
    printf '{"Status":"Success","StandardOutputContent":"'
    sed ':a;N;$!ba;s/\n/\\n/g' "$work/report" | tr -d '\n'
    printf '\\n"}'
  } >"$FAKE_ANSWER"
  laptop b -Step report -Out "$work/fetched"
  check "a report is written" 0 $?
  check "and is the host's" "$(sha256sum <"$work/report")" "$(sha256sum <"$work/fetched")"
  laptop c -Step report -Out "$work/fetched"
  check "a report is never written over" 1 $?
  FAKE_REFUSAL=AccessDeniedException laptop d -Step report -Out "$work/other"
  check "a refusal ends a report" 1 $?
  check "with the error's code" 1 "$(grep -c 'send-command failed: AccessDeniedException' "$work/d/said")"
  laptop e -Step report -Out "$work/none/other"
  check "a folder that is not there is refused before AWS is asked" "1 no" "$? $([ -e "$work/e/describe" ] && echo yes || echo no)"
  # shellcheck disable=SC2028  # JSON has its \n as two characters.
  echo '{"Status":"Success","StandardOutputContent":"root-sample: sampling\n"}' >"$FAKE_ANSWER"
  FAKE_BLIP=2 laptop f -Step start
  check "start goes on after AWS fails to answer" 0 $?
  FAKE_THROTTLED=2 laptop g -Step start
  check "start goes on after AWS refuses a send" 0 $?
  check "and says the code once" 1 "$(grep -c ThrottlingException "$work/g/said")"
  export FAKE_FAILURE=$work/failure
  # shellcheck disable=SC2028  # JSON has its \n as two characters.
  failed() { echo "{\"Status\":\"Failed\",\"StatusDetails\":\"Failed\",\"StandardErrorContent\":\"root-sample: $1\\n\"}" >"$FAKE_FAILURE"; }
  failed 'systemctl daemon-reload failed'
  FAKE_FAILED=1 laptop h -Step start
  check "start goes on after the host's own failure" "0 2" "$? $(cat "$work/h/send")"
  failed "this host's bootstrap has finished, so its first provisioning is over; nothing was started"
  FAKE_FAILED=1 laptop i -Step start
  check "but not on a used host" "1 1" "$? $(cat "$work/i/send")"
  grep -v '^report_end=' "$work/report" | sed ':a;N;$!ba;s/\n/\\n/g' | tr -d '\n' >"$work/short"
  echo "{\"Status\":\"Success\",\"StandardOutputContent\":\"$(cat "$work/short")\"}" >"$FAKE_ANSWER"
  laptop j -Step report -Out "$work/cut-report"
  check "a report cut short is refused" "1 no" "$? $([ -e "$work/cut-report" ] && echo yes || echo no)"
  check "for being cut short" 1 "$(grep -c "the report is not whole" "$work/j/said")"
  check "and no ID or ARN" 0 "$(cat "$work"/[a-j]/said | grep -c 'arn:\|123456789012\|i-0\|11111111-')"
fi

echo "$pass passed, $fail failed, $skip skipped"
if [ "$fail" -gt 0 ]; then exit 1; fi
if [ "$skip" -gt 0 ]; then exit 3; fi
