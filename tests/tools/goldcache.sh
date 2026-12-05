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
# mounts (EXDEV). The entry's files are read-only, so a render never writes through a link.
#
#   goldcache.sh get <cache> <roots> <hvcc hash | -> <golden.out> <file>...
#       The key of the golden from its inputs, written with its manifest to <golden>.gcman. The golden's old files
#       are removed (make remakes it). On a hit their links are made, the entry's time is refreshed (its last use,
#       golden-prune) and <golden>.gchit marks the hit: the recipe's render lines are skipped.
#   goldcache.sh put <cache> <golden.out> <log>
#       After the recipe: on a hit, one line `cache <golden>` in <log>. Otherwise the rendered files and the manifest
#       are written into a temporary folder in the cache and renamed to <key> in one step; when <key> exists already
#       (another run stored it first) the copy is dropped. The golden's files then link to the entry, and the line is
#       `rendered <golden>`.
#   goldcache.sh report <log>
#       The line `golden: <n> rendered, <m> from cache`.
#   goldcache.sh prune <cache> <days> <golden.out>...
#       Removes each entry no given golden links to whose last use is older than <days> days, and each temporary
#       folder older than a day.
set -eu

SUFFIXES="out trace info"

files_of () {  # the golden's files: <stem>.<suffix> for each suffix
  for s in $SUFFIXES; do echo "$1.$s"; done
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

case "${1:-}" in
  get)
    cache=$2 roots=$3 hvcc=$4 golden=$5
    shift 5
    stem=${golden%.out}
    dir=$(basename "$(dirname "$golden")")
    {
      echo "dir $dir"
      echo "image ${PDLANG_IMAGE:--}"
      echo "hvcc $hvcc"
      echo "sr ${SR:?}"
      echo "frames ${FRAMES:?}"
      for f in "$@"; do
        h=$(sha256sum < "$f" | cut -d' ' -f1)
        echo "file $(name_of "$roots" "$f") $h"
      done | LC_ALL=C sort
    } > "$stem.gcman"
    key=$(sha256sum < "$stem.gcman" | cut -c1-16)
    echo "key $key" >> "$stem.gcman"
    rm -f "$stem.gchit" $(files_of "$stem")
    if [ -f "$cache/$key/$(basename "$golden")" ]; then
      for f in "$cache/$key"/*; do
        if [ "$(basename "$f")" != MANIFEST ]; then ln -s "$f" "$(dirname "$golden")/$(basename "$f")"; fi
      done
      touch "$cache/$key"
      : > "$stem.gchit"
    fi ;;
  put)
    cache=$2 golden=$3 log=$4
    stem=${golden%.out}
    if [ -e "$stem.gchit" ]; then
      rm -f "$stem.gchit" "$stem.gcman"
      echo "cache $golden" >> "$log"
      exit 0
    fi
    key=$(sed -n 's/^key //p' "$stem.gcman")
    [ -n "$key" ] || { echo "goldcache.sh: $stem.gcman: no key" >&2; exit 1; }
    tmp=$(mktemp -d "$cache/.tmp-$key-XXXXXX")
    for f in $(files_of "$stem"); do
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
    r=0 c=0
    if [ -f "$log" ]; then
      r=$(grep -c '^rendered ' "$log" || true)
      c=$(grep -c '^cache ' "$log" || true)
    fi
    echo "golden: $r rendered, $c from cache" ;;
  prune)
    cache=$2 days=$3
    shift 3
    used=$(mktemp)
    for g in "$@"; do
      for f in $(files_of "${g%.out}"); do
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
    echo "usage: goldcache.sh get|put|report|prune ..." >&2
    exit 2 ;;
esac
