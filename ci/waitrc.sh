#!/bin/sh
# Wait for the `.rc` file of a detached run and report its exit code.
#
#   ci/waitrc.sh <log>.rc [seconds]
#
# A run too long for one tool call is started as
#   nohup sh -c '<cmd>; echo $? > <log>.rc' > <log> 2>&1 &
# and this waits until `<log>.rc` exists, polling every 2 s, for at most `seconds` (default 1500,
# below the 30-minute tool limit). Once the file exists it prints its content (the command's exit
# code) and exits with that code.
#
# Exit codes: the awaited command's own code; 3 on timeout (the run may still be going: run
# this again to keep waiting, as with `gate`); 2 on a usage error or an `.rc` file that does not
# hold an exit code.

usage () {
  echo "usage: ci/waitrc.sh <log>.rc [seconds]" >&2
  exit 2
}

[ $# -ge 1 ] && [ $# -le 2 ] || usage
rc_file=$1
limit=${2:-1500}
case $limit in
  '' | *[!0-9]*) usage ;;
esac

waited=0
# `-s`: the shell creates the file before `echo` writes the code, so an empty file is not yet an answer.
while [ ! -s "$rc_file" ]; do
  if [ "$waited" -ge "$limit" ]; then
    echo "waitrc: $rc_file not there after $limit s (run again to keep waiting)" >&2
    exit 3
  fi
  step=2
  [ $((limit - waited)) -lt $step ] && step=$((limit - waited))
  sleep "$step"
  waited=$((waited + step))
done

code=$(cat "$rc_file")
case $code in
  '' | *[!0-9]*)
    echo "waitrc: $rc_file does not hold an exit code: '$code'" >&2
    exit 2
    ;;
esac
echo "$code"
exit "$code"
