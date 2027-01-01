#!/bin/sh
# The Unix stand-in for the AWS CLI that tests/common/aws_stand_in.rs describes. It is committed, and
# executable, so that no test writes the file it starts: each stand-in is a symbolic link to it, in a
# folder of its own, and `$0` is that link, so it records beside the link. It MUST NOT record a
# variable, by its name or by its value.
d=$(dirname "$0")
echo started >>"$d/starts.txt"
: >"$d/args.txt"
for a in "$@"; do printf '%s\n' "$a" >>"$d/args.txt"; done
if [ -f "$d/inventory.json" ]; then
  cat "$d/inventory.json"
  exit 0
fi
echo '{"UserId":"AIDAEXAMPLE","Account":"111122223333"}'
[ -f "$d/say.txt" ] && cat "$d/say.txt" >&2
verb='exit'
number=97
[ -f "$d/mode.txt" ] && read -r verb number <"$d/mode.txt"
case $verb in
  hang)
    echo $$ >"$d/pid.txt"
    exec sleep 30
    ;;
  linger)
    sleep 8 &
    echo $! >"$d/pid.txt"
    ;;
esac
exit "$number"
