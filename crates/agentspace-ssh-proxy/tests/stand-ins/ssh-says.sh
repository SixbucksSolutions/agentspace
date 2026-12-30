#!/bin/sh
# A stand-in ssh for gate.rs's test of the token push: it says one variable and its arguments, and reads its stdin to the end.
cat >/dev/null
echo "AGENTSPACE_NO_START=${AGENTSPACE_NO_START-}"
echo "$*"
