#!/bin/sh
# goldcache.sh: the shared golden cache (tests/rules.mk, GOLDEN_CACHE; tests/README.md "Golden cache"). An entry is
# <cache>/<key>/, the files of one golden (<patch>.out, .trace, .info when the render writes one) and a MANIFEST, the
# inputs the key is the sha256 of (its first 16 hex characters): the golden's folder name (its qualifiers or host
# block), the CI image tag ($PDLANG_IMAGE, which fixes libpd and the image's compilers), the hash of hvcc's files (an
# hvcc golden; `-` for the others), SR, FRAMES and the sha256 of each file of the rule's prerequisites ($^), named
# relative to the first of the roots that holds it (relative paths, a golden's native golden for an emcc one, as they
# are), so every checkout and session computes the same key. The roots are `<label>=<folder>` items, `:`-separated
# (rules.mk GC_ROOTS: tests/ first, labelled `.`, then the suite's location variables'): a file under a `.` folder is
# named by its relative path, one under another by `<label>/<relative path>`, any other by its path as given.
# A golden in the run's golden folder is a symbolic link to its entry's file: the cache
# is mounted at the same path on the host and in the CI container, and a hard link cannot cross the container's bind
# mounts (EXDEV). The entry's files are read-only, so a render never writes through a link. An entry's render time
# is its MANIFEST's modification time (written once, when the entry is stored; a hit refreshes only the folder's),
# printed in UTC as `YYYY-MM-DDTHH:MM:SSZ`; it is not an input of the key.
# A golden argument not ending in `.out` (hvcc's fma facts, golden/hvcc/<patch>.fma) is a one-file entry: that file
# alone, its stem (`.gcman`, `.gchit`) the whole path, and a manifest line `kind <suffix>` after the `dir` line, so it
# never shares a key with a golden.
#
#   goldcache.sh start <log>
#       Begins a run's log: <log> holds one line, `start <UTC time>`.
#   goldcache.sh get <cache> <roots> <hvcc hash | -> <golden.out> <file>...
#       The key of the golden from its inputs, written with its manifest to <golden>.gcman. The golden's old files
#       are removed (make remakes it). On a hit their links are made, the entry's time is refreshed (its last use,
#       golden-prune) and <golden>.gchit marks the hit: the recipe's render lines are skipped.
#   goldcache.sh key <cache> <roots> <hvcc hash | -> <golden.out> <file>...
#       get's key and manifest of the golden, printed and nothing written: a line `<golden> key <key> (in the cache,
#       rendered <UTC time>)` or `<golden> key <key> (not in the cache)`, then each manifest line indented.
#   goldcache.sh put <cache> <golden.out> <log>
#       After the recipe: on a hit, one line `cache <golden> (rendered <UTC time>)` in <log>, the entry's render
#       time. Otherwise the rendered files and the manifest are written into a temporary folder in the cache and
#       renamed to <key> in one step; when <key> exists already (another run stored it first) the copy is dropped.
#       The golden's files then link to the entry, and the line is `rendered <golden>`.
#   goldcache.sh report <log>
#       The line `golden: <n> rendered, <m> from cache`, followed, when <m> is not 0, by how many of the hits were
#       rendered before the run's `start` line and the newest hit's render time:
#       `golden: <n> rendered, <m> from cache (<b> rendered before this run began, the newest <UTC time>)`; a hit
#       rendered after the start was stored by another run during this one. A log with no `start` line gives only
#       `(the newest rendered <UTC time>)`.
#   goldcache.sh prune <cache> <days> <golden.out>...
#       Removes each entry no given golden links to whose last use is older than <days> days, and each temporary
#       folder older than a day.
set -eu

SUFFIXES="out trace info"

files_of () {  # files_of <golden>: <stem>.<suffix> for each suffix of a `.out` golden, any other file alone
  case $1 in
    *.out) for s in $SUFFIXES; do echo "${1%.out}.$s"; done ;;
    *) echo "$1" ;;
  esac
}

name_of () {  # name_of <roots> <file>: the file's name in a key, relative to the first root that holds it
  rest=$1
  while [ -n "$rest" ]; do
    item=${rest%%:*}
    case $rest in *:*) rest=${rest#*:} ;; *) rest= ;; esac
    label=${item%%=*} dir=${item#*=}
    case $2 in
      "$dir"/*)
        if [ "$label" = . ]; then echo "${2#"$dir"/}"; else echo "$label/${2#"$dir"/}"; fi
        return ;;
    esac
  done
  echo "$2"
}

manifest () {  # manifest <roots> <hvcc hash | -> <golden.out> <file>...: the key's inputs, one per line
  roots=$1 hvcc=$2 golden=$3
  shift 3
  for f in "$@"; do
    [ -f "$f" ] || { echo "goldcache.sh: $golden: its input $f does not exist" >&2; return 1; }
  done
  echo "dir $(basename "$(dirname "$golden")")"
  case $golden in *.out) ;; *) echo "kind ${golden##*.}" ;; esac
  echo "image ${PDLANG_IMAGE:--}"
  echo "hvcc $hvcc"
  echo "sr ${SR:?}"
  echo "frames ${FRAMES:?}"
  for f in "$@"; do
    h=$(sha256sum < "$f" | cut -d' ' -f1)
    echo "file $(name_of "$roots" "$f") $h"
  done | LC_ALL=C sort
}

utc_now () {
  date -u +%Y-%m-%dT%H:%M:%SZ
}

rendered_at () {  # rendered_at <entry>: the entry's render time, its MANIFEST's modification time, in UTC
  if [ -f "$1/MANIFEST" ]; then date -u -r "$1/MANIFEST" +%Y-%m-%dT%H:%M:%SZ; else echo unknown; fi
}

case "${1:-}" in
  start)
    echo "start $(utc_now)" > "$2" ;;
  get)
    cache=$2 golden=$5
    stem=${golden%.out}
    shift 2
    manifest "$@" > "$stem.gcman"
    key=$(sha256sum < "$stem.gcman" | cut -c1-16)
    echo "key $key" >> "$stem.gcman"
    rm -f "$stem.gchit" $(files_of "$golden")
    if [ -f "$cache/$key/$(basename "$golden")" ]; then
      for f in "$cache/$key"/*; do
        if [ "$(basename "$f")" != MANIFEST ]; then ln -s "$f" "$(dirname "$golden")/$(basename "$f")"; fi
      done
      touch "$cache/$key"
      : > "$stem.gchit"
    fi ;;
  key)
    cache=$2 golden=$5
    shift 2
    man=$(manifest "$@")
    key=$(printf '%s\n' "$man" | sha256sum | cut -c1-16)
    if [ -f "$cache/$key/$(basename "$golden")" ]; then
      echo "$golden key $key (in the cache, rendered $(rendered_at "$cache/$key"))"
    else
      echo "$golden key $key (not in the cache)"
    fi
    printf '%s\n' "$man" | sed 's/^/  /' ;;
  put)
    cache=$2 golden=$3 log=$4
    stem=${golden%.out}
    if [ -e "$stem.gchit" ]; then
      key=$(sed -n 's/^key //p' "$stem.gcman")
      rm -f "$stem.gchit" "$stem.gcman"
      echo "cache $golden (rendered $(rendered_at "$cache/$key"))" >> "$log"
      exit 0
    fi
    key=$(sed -n 's/^key //p' "$stem.gcman")
    [ -n "$key" ] || { echo "goldcache.sh: $stem.gcman: no key" >&2; exit 1; }
    tmp=$(mktemp -d "$cache/.tmp-$key-XXXXXX")
    for f in $(files_of "$golden"); do
      if [ -e "$f" ]; then cp "$f" "$tmp/"; fi
    done
    sed '/^key /d' "$stem.gcman" > "$tmp/MANIFEST"
    chmod a-w "$tmp"/*
    chmod 755 "$tmp"
    if ! mv -T "$tmp" "$cache/$key" 2> /dev/null; then
      chmod -R u+w "$tmp"
      rm -rf "$tmp"
    fi
    for f in "$cache/$key"/*; do
      if [ "$(basename "$f")" != MANIFEST ]; then ln -sfn "$f" "$(dirname "$golden")/$(basename "$f")"; fi
    done
    rm -f "$stem.gcman"
    echo "rendered $golden" >> "$log"
    ;;
  report)
    log=$2
    if [ -f "$log" ]; then
      # A time in the log is `YYYY-MM-DDTHH:MM:SSZ`, so its order as a string is its order in time.
      awk '
        $1 == "start" { start = $2 }
        $1 == "rendered" { r++ }
        $1 == "cache" {
          c++
          t = $NF; sub(/\)$/, "", t)
          if (t ~ /^[0-9]/) {
            if (t > newest) newest = t
            if (start != "" && t < start) before++
          }
        }
        END {
          line = sprintf("golden: %d rendered, %d from cache", r, c)
          if (c > 0 && newest != "") {
            if (start != "") line = line sprintf(" (%d rendered before this run began, the newest %s)", before, newest)
            else line = line " (the newest rendered " newest ")"
          }
          print line
        }' "$log"
    else
      echo "golden: 0 rendered, 0 from cache"
    fi ;;
  prune)
    cache=$2 days=$3
    shift 3
    used=$(mktemp)
    for g in "$@"; do
      for f in $(files_of "$g"); do
        if [ -L "$f" ]; then basename "$(dirname "$(readlink "$f")")"; fi
      done
    done | LC_ALL=C sort -u > "$used"
    n=0
    for e in $(find "$cache" -mindepth 1 -maxdepth 1 -type d -name '[0-9a-f]*' -mtime +"$days"); do
      if ! grep -qx "$(basename "$e")" "$used"; then
        chmod -R u+w "$e"
        rm -rf "$e"
        n=$((n + 1))
      fi
    done
    for e in $(find "$cache" -mindepth 1 -maxdepth 1 -type d -name '.tmp-*' -mtime +1); do
      chmod -R u+w "$e"
      rm -rf "$e"
    done
    rm -f "$used"
    echo "golden-prune: $n entries removed, $(find "$cache" -mindepth 1 -maxdepth 1 -type d -name '[0-9a-f]*' | wc -l) kept" ;;
  *)
    echo "usage: goldcache.sh start|get|key|put|report|prune ..." >&2
    exit 2 ;;
esac
