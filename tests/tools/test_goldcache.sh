#!/bin/sh
# Self-test of goldcache.sh (the golden cache, tests/README.md "Golden cache") on a temporary cache and a fake golden:
# the key of fixed inputs (pinned, so a change to the manifest's lines or to its hash shows as a re-key), `key` and
# `get` agreeing on it, a miss stored by `put`, a hit's log line naming the entry's render time, `report`'s counts
# against the run's `start` line, and `key` writing nothing.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
GC="sh $HERE/goldcache.sh"
T=$(mktemp -d)
trap 'chmod -R u+w "$T"; rm -rf "$T"' EXIT
fails=0
fail () { echo "test_goldcache.sh: FAIL $*"; fails=$((fails + 1)); }
expect () {  # expect <what> <expected> <actual>
  if [ "$2" != "$3" ]; then fail "$1: expected '$2', got '$3'"; fi
}

export PDLANG_IMAGE=img:1 SR=48000 FRAMES=64
cache=$T/cache tree=$T/tests g=$T/build/golden/libpd
mkdir -p "$cache" "$tree/oracle" "$tree/patches/fam" "$g"
printf 'oracle\n' > "$tree/oracle/render.c"
printf '#N canvas 0 0 100 100 12;\n' > "$tree/patches/fam/px.pd"
roots=".=$tree"
golden=$g/px.out
inputs="$tree/patches/fam/px.pd $tree/oracle/render.c"
# The first 16 hex characters of the sha256 of the manifest lines below (`dir libpd` ... `file patches/fam/px.pd <sha>`).
pinned=a7798628f92e1fca

# A miss: `key` says so, writes nothing, and its key is the pinned one.
# shellcheck disable=SC2086
out=$($GC key "$cache" "$roots" - "$golden" $inputs)
expect "key on a miss" "$golden key $pinned (not in the cache)" "$(echo "$out" | head -n 1)"
expect "key's manifest" "  dir libpd|  image img:1|  hvcc -|  sr 48000|  frames 64|  file oracle/render.c $(sha256sum < "$tree/oracle/render.c" | cut -d' ' -f1)|  file patches/fam/px.pd $(sha256sum < "$tree/patches/fam/px.pd" | cut -d' ' -f1)" \
  "$(echo "$out" | tail -n +2 | paste -sd'|')"
expect "key writes nothing" "" "$(find "$g" "$cache" -mindepth 1)"
if $GC key "$cache" "$roots" - "$golden" "$tree/absent.pd" > /dev/null 2>&1; then
  fail "key on an input that does not exist printed a key"
fi

# get + put on the miss: the same key, the entry stored, `rendered` logged.
log=$T/build/goldcache.log
$GC start "$log"
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$golden" $inputs
expect "get's key" "key $pinned" "$(tail -n 1 "$g/px.gcman")"
[ ! -e "$g/px.gchit" ] || fail "get on a miss marked a hit"
printf 'audio' > "$golden"
: > "$g/px.trace"
$GC put "$cache" "$golden" "$log"
[ -f "$cache/$pinned/px.out" ] || fail "put stored no entry $pinned"
[ -L "$golden" ] || fail "put left the golden unlinked"
grep -q '^key ' "$cache/$pinned/MANIFEST" && fail "the entry's MANIFEST holds the key line"
expect "put's line on a miss" "rendered $golden" "$(tail -n 1 "$log")"

# The entry rendered long ago: `key` and a hit's log line name that time, and `report` counts it as rendered before
# the run began.
touch -d '2020-01-02 03:04:05 UTC' "$cache/$pinned/MANIFEST"
# shellcheck disable=SC2086
out=$($GC key "$cache" "$roots" - "$golden" $inputs)
expect "key on a hit" "$golden key $pinned (in the cache, rendered 2020-01-02T03:04:05Z)" "$(echo "$out" | head -n 1)"
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$golden" $inputs
[ -e "$g/px.gchit" ] || fail "get on a stored key marked no hit"
$GC put "$cache" "$golden" "$log"
expect "put's line on a hit" "cache $golden (rendered 2020-01-02T03:04:05Z)" "$(tail -n 1 "$log")"
expect "report" "golden: 1 rendered, 1 from cache (1 rendered before this run began, the newest 2020-01-02T03:04:05Z)" \
  "$($GC report "$log")"

# report: a hit stored after the start (by another run), a log with no start line, no log.
printf 'start 2020-01-01T00:00:00Z\ncache a (rendered 2019-05-05T00:00:00Z)\ncache b (rendered 2020-01-01T00:00:01Z)\n' > "$T/l2"
expect "report, a hit after the start" "golden: 0 rendered, 2 from cache (1 rendered before this run began, the newest 2020-01-01T00:00:01Z)" \
  "$($GC report "$T/l2")"
printf 'rendered a\ncache b (rendered 2019-05-05T00:00:00Z)\n' > "$T/l3"
expect "report, no start line" "golden: 1 rendered, 1 from cache (the newest rendered 2019-05-05T00:00:00Z)" "$($GC report "$T/l3")"
printf 'start 2020-01-01T00:00:00Z\nrendered a\n' > "$T/l4"
expect "report, no hit" "golden: 1 rendered, 0 from cache" "$($GC report "$T/l4")"
expect "report, no log" "golden: 0 rendered, 0 from cache" "$($GC report "$T/none")"

# A one-file entry (hvcc's fma facts, <patch>.fma) beside a golden of the same stem: its own key (the `kind` line),
# its get and put touching only its own file, its hit linked, and prune keeping the entry a given .fma links to.
h=$T/build/golden/hvcc
mkdir -p "$h"
hout=$h/px.out fma=$h/px.fma
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$hout" $inputs
printf 'hvcc audio' > "$hout"
: > "$h/px.trace"
$GC put "$cache" "$hout" "$log"
# shellcheck disable=SC2086
okey=$($GC key "$cache" "$roots" - "$hout" $inputs | sed -n '1s/.* key \([0-9a-f]*\) .*/\1/p')
# shellcheck disable=SC2086
out=$($GC key "$cache" "$roots" - "$fma" $inputs)
fkey=$(echo "$out" | sed -n '1s/.* key \([0-9a-f]*\) .*/\1/p')
expect "fma key on a miss" "$fma key $fkey (not in the cache)" "$(echo "$out" | head -n 1)"
expect "fma manifest's kind line" "  kind fma" "$(echo "$out" | sed -n 3p)"
[ "$fkey" != "$okey" ] || fail "the fma facts share the golden's key $okey"
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$fma" $inputs
[ -e "$hout" ] && [ -e "$h/px.trace" ] || fail "get of px.fma removed the golden px.out's files"
[ -f "$fma.gcman" ] && [ ! -e "$fma.gchit" ] || fail "get of px.fma on a miss: no px.fma.gcman, or a hit marked"
printf 'fma_calls 1\n' > "$fma"
$GC put "$cache" "$fma" "$log"
expect "fma entry's files" "MANIFEST px.fma" "$(ls "$cache/$fkey" | paste -sd' ')"
[ -L "$fma" ] || fail "put left px.fma unlinked"
expect "put's line on an fma miss" "rendered $fma" "$(tail -n 1 "$log")"
rm -f "$fma"
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$fma" $inputs
[ -L "$fma" ] && [ -e "$fma.gchit" ] || fail "get of px.fma on a hit: no link, or no hit marked"
expect "fma hit's content" "fma_calls 1" "$(cat "$fma")"
[ -e "$hout" ] || fail "a hit of px.fma removed px.out"
$GC put "$cache" "$fma" "$log"
# shellcheck disable=SC2086
$GC get "$cache" "$roots" - "$hout" $inputs
[ -e "$fma" ] || fail "get of px.out removed px.fma"
touch -d '2020-01-02 03:04:05 UTC' "$cache/$fkey"
$GC prune "$cache" 1 "$fma" > /dev/null
[ -d "$cache/$fkey" ] || fail "prune removed the entry a given px.fma links to"

if [ "$fails" -ne 0 ]; then echo "test_goldcache.sh: $fails failed"; exit 1; fi
echo "test_goldcache: PASS (the pinned key, key / get / put on a miss and a hit, a hit's render time, report against the start, a one-file fma entry beside a golden)"
