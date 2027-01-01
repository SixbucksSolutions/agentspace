#!/bin/sh
# The AWS stand-in for tests/copies.rs. Each answer is local to the operation and region.
set -eu
d=${0%/*}
[ "$3" = --region ] || exit 96
printf '%s %s\n' "$2" "$4" >>"$d/calls-$2-$4"
case $2 in
  get-caller-identity)
    if [ -f "$d/expired" ]; then
      echo ExpiredToken >&2
      exit 1
    fi
    ;;
  describe-snapshots)
    for arg; do
      if [ "$arg" = "Name=tag-key,Values=agentspace-kept" ]; then
        echo '{"Snapshots":[]}'
        exit 0
      fi
    done
    [ ! -f "$d/fail-read" ] || exit 1
    printf '%s\n' "$@" >"$d/lookup-$4"
    ;;
  create-snapshot | delete-snapshot)
    if [ "$2" = create-snapshot ]; then
      [ "${AWS_MAX_ATTEMPTS:-}" = 1 ] || exit 97
      cat "$d/listed.json" >"$d/describe-snapshots-$4.json"
    fi
    printf '%s\n' "$@" >"$d/mutation"
    if [ -f "$d/ssh/starts.txt" ]; then
      : >"$d/after-ssh"
    fi
    ;;
esac
if [ -f "$d/$2-$4.json" ]; then
  cat "$d/$2-$4.json"
else
  cat "$d/$2.json"
fi
