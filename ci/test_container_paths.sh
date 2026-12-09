#!/usr/bin/env bash
# Self-test of ci/container.sh's path spelling rule, with a fake docker (no image, no daemon):
#   * a CARGO_TARGET_DIR spelt through a symlink the other way from SCRATCH_DIR (either direction) is accepted and
#     forwarded re-spelt under SCRATCH_DIR's spelling, so a hand run and the gates build into one target by one path;
#   * the scratch and the worktree are mounted at every spelling (as given, physical, and under the symlinked
#     prefix of $HOME), so a path written either way exists inside the container;
#   * a CARGO_TARGET_DIR under no mount still exits 2 before docker, naming the mounts;
#   * the default target dir is SCRATCH_DIR's own, unchanged;
#   * an unset PDLANG_GOLDEN_CACHE is noted on stderr, a set one mounted and passed in without the note;
#   * the golden cache and PDLANG_CARGO_CACHE are mounted at every spelling, as the scratch is;
#   * a command argument naming an absolute path under no mount is noted, once per argument, and the command run.
# The layout is a temporary directory `T` with `real/` and `link -> real`, a symlinked worktree `wl` -> the
# repository root, and a fake `docker` that prints its argv one per line.
# Usage: bash ci/test_container_paths.sh   (exit 0 iff every case passes)
set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_PHYS="$(cd "$HERE/.." && pwd -P)"
T="$(mktemp -d)"
T="$(cd "$T" && pwd -P)"
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/real/s" "$T/real/h" "$T/hvcc" "$T/other"
ln -s "$T/real" "$T/link"
ln -s "$ROOT_PHYS" "$T/wl"
printf '%s\n' '#!/bin/sh' \
  'case "$1" in' \
  '  image) echo sha256:fake; exit 0 ;;' \
  '  run) shift; for a in "$@"; do printf "%s\n" "$a"; done; exit 0 ;;' \
  'esac' \
  'exit 1' > "$T/docker"
chmod +x "$T/docker"

fails=0
fail () { echo "FAIL: $*"; fails=$((fails + 1)); }

# run_case NAME CWD SCRIPT HOME SCRATCH TARGET: run SCRIPT `run true` from CWD with a clean environment; its
# stdout (the fake docker's argv) in $T/NAME.out, stderr in $T/NAME.err, exit code in $rc. TARGET '-' leaves
# CARGO_TARGET_DIR unset. A 7th argument NAME=VALUE is set in that environment too. The command run is the
# array CMD (default `true`).
CMD=(true)
run_case () {
  local name="$1" cwd="$2" script="$3" home="$4" scratch="$5" target="$6"
  local tenv=()
  [ "$target" = - ] || tenv=("CARGO_TARGET_DIR=$target")
  [ -z "${7:-}" ] || tenv+=("$7")
  (cd "$cwd" && env -i PATH="$PATH" HOME="$home" PWD="$cwd" DOCKER="$T/docker" SCRATCH_DIR="$scratch" \
     PDLANG_HVCC_SRC="$T/hvcc" PDLANG_REFCACHE=off ${tenv[@]+"${tenv[@]}"} \
     bash "$script" run "${CMD[@]}") >"$T/$name.out" 2> "$T/$name.err" < /dev/null
  rc=$?
}

# has NAME LINE: the fake docker's argv for case NAME holds LINE as one argument.
has () { grep -qxF -- "$2" "$T/$1.out"; }

expect () {
  local name="$1" want_rc="$2"; shift 2
  [ "$rc" -eq "$want_rc" ] || { fail "$name: exit $rc, want $want_rc ($(head -c 400 "$T/$name.err"))"; return; }
  local line
  for line in "$@"; do
    has "$name" "$line" || fail "$name: docker argv lacks '$line'"
  done
}

CS="$ROOT_PHYS/ci/container.sh"

# 1. SCRATCH_DIR by the link, CARGO_TARGET_DIR by the physical path: re-spelt under the link, both mounted.
run_case link-scratch "$ROOT_PHYS" "$CS" "$T/link/h" "$T/link/s" "$T/real/s/t_x"
expect link-scratch 0 "CARGO_TARGET_DIR=$T/link/s/t_x" "$T/link/s:$T/link/s" "$T/link/s:$T/real/s"
grep -q "is $T/link/s/t_x by the mount's spelling" "$T/link-scratch.err" || fail "link-scratch: no re-spelling note"

# 2. The reverse: SCRATCH_DIR physical, CARGO_TARGET_DIR by the link; the link spelling is mounted because $HOME
#    is spelt through it.
run_case real-scratch "$ROOT_PHYS" "$CS" "$T/link/h" "$T/real/s" "$T/link/s/t_x"
expect real-scratch 0 "CARGO_TARGET_DIR=$T/real/s/t_x" "$T/real/s:$T/real/s" "$T/real/s:$T/link/s"

# 3. A target under the given spelling is forwarded as written, with no note.
run_case same-spelling "$ROOT_PHYS" "$CS" "$T/real/h" "$T/link/s" "$T/link/s/t_y"
expect same-spelling 0 "CARGO_TARGET_DIR=$T/link/s/t_y"
grep -q "mount's spelling" "$T/same-spelling.err" && fail "same-spelling: a re-spelling note for a path already spelt as the mount"

# 4. A target under no mount: exit 2, naming the mounts, docker never run.
run_case outside "$ROOT_PHYS" "$CS" "$T/real/h" "$T/link/s" "$T/other/t"
expect outside 2
grep -q "is under neither of the container's read-write mounts" "$T/outside.err" || fail "outside: no refusal text"
[ -s "$T/outside.out" ] && fail "outside: docker ran"

# 5. No CARGO_TARGET_DIR: the scratch default, as SCRATCH_DIR spells it.
run_case default "$ROOT_PHYS" "$CS" "$T/real/h" "$T/link/s" -
expect default 0 "CARGO_TARGET_DIR=$T/link/s/pdlang_cargo_target"

# 6. The worktree through a symlink (the script run as $T/wl/ci/container.sh from $T/wl): mounted at both
#    spellings, the container's -w is the caller's spelling, a target under the physical worktree is re-spelt.
run_case worktree "$T/wl" "$T/wl/ci/container.sh" "$T/real/h" "$T/real/s" "$ROOT_PHYS/t_w"
expect worktree 0 "$T/wl:$T/wl" "$T/wl:$ROOT_PHYS" "$T/wl" "CARGO_TARGET_DIR=$T/wl/t_w"

# 7. The golden cache: unset (case 5's run), a note naming it; set, mounted at its path and passed in, no note.
grep -q "note: golden cache PDLANG_GOLDEN_CACHE unset, not mounted" "$T/default.err" || fail "default: no golden cache note"
run_case gcache "$ROOT_PHYS" "$CS" "$T/real/h" "$T/link/s" - "PDLANG_GOLDEN_CACHE=$T/real/g"
expect gcache 0 "$T/real/g:$T/real/g" "PDLANG_GOLDEN_CACHE=$T/real/g"
grep -q "PDLANG_GOLDEN_CACHE unset" "$T/gcache.err" && fail "gcache: an unset note with the cache set"

# 9. The golden cache and the cargo cache, each spelt through the link: mounted at both spellings (as the scratch
#    is), so a golden's link or a target path written the other way resolves inside.
mkdir -p "$T/real/g2" "$T/real/cc"
run_case gcache-link "$ROOT_PHYS" "$CS" "$T/link/h" "$T/link/s" - "PDLANG_GOLDEN_CACHE=$T/link/g2"
expect gcache-link 0 "$T/link/g2:$T/link/g2" "$T/link/g2:$T/real/g2" "PDLANG_GOLDEN_CACHE=$T/link/g2"
run_case ccache-link "$ROOT_PHYS" "$CS" "$T/link/h" "$T/link/s" "$T/link/s/t_c" "PDLANG_CARGO_CACHE=$T/link/cc"
expect ccache-link 0 "$T/link/cc:$T/link/cc" "$T/link/cc:$T/real/cc"

# 8. Command arguments naming a path the container lacks: one note each (bare, `--opt=`, `NAME=`), the command
#    still run; paths under a mount (either spelling of the scratch, the worktree), the
#    image's own directories and relative or non-path words get none.
CMD=(env "OUT=$T/other/o" sh -c 'echo x' "$T/other/a" "--out=$T/other/b" "$T/link/s/x" "--in=$T/real/s/y"
     "$ROOT_PHYS/ci" /opt/llvm/bin/lldb /usr/bin/env rel/path -x)
run_case unmounted "$ROOT_PHYS" "$CS" "$T/link/h" "$T/link/s" -
CMD=(true)
expect unmounted 0 "$T/other/a" "--out=$T/other/b"
for w in "OUT=$T/other/o" "$T/other/a" "--out=$T/other/b"; do
  grep -qxF "ci/container.sh: note: $w: not under a mounted path; the container does not see it" "$T/unmounted.err" \
    || fail "unmounted: no note for '$w'"
done
n="$(grep -c 'not under a mounted path' "$T/unmounted.err")"
[ "$n" -eq 3 ] || fail "unmounted: $n notes, want 3 ($(grep 'not under a mounted path' "$T/unmounted.err"))"
grep -q 'not under a mounted path' "$T/default.err" && fail "default: an unmounted-path note with no path argument"

if [ "$fails" -ne 0 ]; then
  echo "ci/test_container_paths.sh: $fails failure(s)"
  exit 1
fi
echo "ci/test_container_paths.sh: PASS (9 cases)"
