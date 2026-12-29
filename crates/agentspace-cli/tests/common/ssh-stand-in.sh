#!/bin/sh
# The Unix stand-in for ssh that tests/common/ssh_stand_in.rs describes. It is committed, and
# executable, so that no test writes the file it starts: each stand-in is a symbolic link to it, in
# a folder of its own, and `$0` is that link, so it records beside the link. It MUST NOT record a
# variable's value, only whether one is defined.
d=$(dirname "$0")
echo started >>"$d/starts.txt"
: >"$d/args.txt"
for a in "$@"; do printf '%s\n' "$a" >>"$d/args.txt"; done
: >"$d/defined.txt"
[ -n "${AGENTSPACE_NESTED+x}" ] && echo AGENTSPACE_NESTED >>"$d/defined.txt"
[ -n "${AGENTSPACE_NO_PROOF+x}" ] && echo AGENTSPACE_NO_PROOF >>"$d/defined.txt"
[ -n "${AGENTSPACE_NO_START+x}" ] && echo AGENTSPACE_NO_START >>"$d/defined.txt"
[ -n "${STAND_IN_POSIX_FD_STATE+x}" ] && echo STAND_IN_POSIX_FD_STATE >>"$d/defined.txt"
echo STAND-IN-STDOUT
echo STAND-IN-STDERR >&2
verb='exit'
number=97
[ -f "$d/mode.txt" ] && read -r verb number <"$d/mode.txt"
case $verb in
  hold)
    echo waiting >"$d/waiting.txt"
    n=0
    while [ ! -f "$d/go.txt" ]; do
      n=$((n + 1))
      [ "$n" -ge 600 ] && exit 98
      sleep 0.05
    done
    exit 0
    ;;
  hang)
    echo $$ >"$d/pid.txt"
    exec sleep 20
    ;;
esac
exit "$number"
